//! One strand owns the virtual controller; cancellation can revoke that ownership.
use crate::input::focus_guard::FocusState;
use crate::input::gamepad::GamepadState;
use crate::macros::backend::{GamepadWriteGuard, InputBackend, ResetHandle};
use blockstitch_core::execution::Deadline;
use std::cell::Cell;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, AtomicU64, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(10);
const WRITE_WAIT: Duration = Duration::from_millis(250);

static OWNER: Mutex<Owner> = Mutex::new(Owner::Free);
static NEXT: AtomicU64 = AtomicU64::new(1);
static PULSE_RUNNING: AtomicBool = AtomicBool::new(false);
const PULSE_RESET_GRACE: Duration = Duration::from_millis(100);

struct PulseWorker;

impl Drop for PulseWorker {
    fn drop(&mut self) {
        PULSE_RUNNING.store(false, Ordering::Release);
    }
}

enum Owner {
    Free,
    Reserved(u64),
    Faulted(Arc<Control>),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NeutralStatus {
    Active,
    Pending,
    /// The backend acknowledged the reset.
    Acknowledged,
    Faulted(String),
}

struct LeaseState {
    neutral: NeutralStatus,
    expires: Deadline<Instant>,
}

impl LeaseState {
    fn expired(&self, now: Instant) -> bool {
        self.expires.check(now, false).is_err()
    }
}

struct Control {
    id: u64,
    backend: Arc<Mutex<dyn InputBackend>>,
    reset: Option<ResetHandle>,
    state: Mutex<LeaseState>,
    submission: Mutex<()>,
}

pub struct Lease {
    control: Arc<Control>,
    state: GamepadState,
    cancelled: Arc<dyn Fn() -> bool + Send + Sync>,
    deadline: Deadline<Instant>,
}

impl Control {
    fn state(&self) -> std::sync::MutexGuard<'_, LeaseState> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn reset_if(self: &Arc<Self>, condition: impl FnOnce(&LeaseState) -> bool) -> NeutralStatus {
        {
            let mut state = self.state();
            if !condition(&state) {
                return state.neutral.clone();
            }
            state.neutral = NeutralStatus::Pending;
        }
        tracing::debug!(lease = self.id, "Virtual controller reset requested");
        // Reset waits for native submission. A revoked command still preparing cannot submit.
        let _submission = self.submission.lock().unwrap_or_else(|p| p.into_inner());
        let result = match &self.reset {
            Some(reset) => reset(),
            None => self
                .backend
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .reset_gamepad(),
        };
        let mut owner = OWNER.lock().unwrap_or_else(|p| p.into_inner());
        let mut state = self.state();
        match result {
            Ok(()) => {
                tracing::debug!(lease = self.id, "Virtual controller reset acknowledged");
                state.neutral = NeutralStatus::Acknowledged;
                *owner = Owner::Free;
            }
            Err(error) => {
                tracing::warn!(lease = self.id, "Virtual controller reset failed: {error}");
                state.neutral = NeutralStatus::Faulted(error);
                *owner = Owner::Faulted(self.clone());
            }
        }
        state.neutral.clone()
    }

    fn neutralize(self: &Arc<Self>) -> NeutralStatus {
        self.reset_if(|state| state.neutral == NeutralStatus::Active)
    }
}

enum WriteAttempt {
    Waiting,
    Superseded,
    Written,
}

impl Lease {
    pub fn acquire(
        backend: Arc<Mutex<dyn InputBackend>>,
        cancelled: Arc<dyn Fn() -> bool + Send + Sync>,
    ) -> Result<Self, String> {
        Self::acquire_inner(backend, cancelled, Deadline::unbounded())
    }

    pub fn acquire_until(
        backend: Arc<Mutex<dyn InputBackend>>,
        cancelled: Arc<dyn Fn() -> bool + Send + Sync>,
        deadline: Instant,
    ) -> Result<Self, String> {
        Self::acquire_inner(backend, cancelled, Deadline::at(deadline))
    }

    fn acquire_inner(
        backend: Arc<Mutex<dyn InputBackend>>,
        cancelled: Arc<dyn Fn() -> bool + Send + Sync>,
        deadline: Deadline<Instant>,
    ) -> Result<Self, String> {
        if deadline.check(Instant::now(), cancelled()).is_err() {
            return Err("Virtual controller run was cancelled or expired".into());
        }
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        {
            let mut owner = OWNER.lock().map_err(|e| e.to_string())?;
            match &*owner {
                Owner::Free => *owner = Owner::Reserved(id),
                Owner::Reserved(_) => {
                    return Err("Another strand owns the virtual controller".into());
                }
                Owner::Faulted(_) => {
                    return Err(
                        "Virtual controller neutral is unconfirmed: retry the controller reset"
                            .into(),
                    );
                }
            }
        }
        let prepare = || {
            let mut backend = if let Some(limit) = deadline.limit() {
                loop {
                    let now = Instant::now();
                    if deadline.check(now, cancelled()).is_err() {
                        return Err("Virtual controller run was cancelled or expired".into());
                    }
                    match backend.try_lock() {
                        Ok(backend) => break backend,
                        Err(std::sync::TryLockError::WouldBlock) => {
                            std::thread::sleep(POLL.min(limit.saturating_duration_since(now)));
                        }
                        Err(error) => return Err(error.to_string()),
                    }
                }
            } else {
                backend.lock().map_err(|e| e.to_string())?
            };
            if deadline.limit().is_some() && deadline.check(Instant::now(), cancelled()).is_err() {
                return Err("Virtual controller run was cancelled or expired".into());
            }
            backend.ensure_gamepad_support()?;
            Ok::<_, String>(backend.gamepad_reset_handle())
        };
        let reset = match prepare() {
            Ok(reset) => reset,
            Err(error) => {
                let mut owner = OWNER.lock().unwrap_or_else(|p| p.into_inner());
                if matches!(*owner, Owner::Reserved(current) if current == id) {
                    *owner = Owner::Free;
                }
                return Err(error);
            }
        };
        let control = Arc::new(Control {
            id,
            backend,
            reset,
            state: Mutex::new(LeaseState {
                neutral: NeutralStatus::Active,
                expires: deadline,
            }),
            submission: Mutex::new(()),
        });
        if deadline.check(Instant::now(), cancelled()).is_err() {
            control.neutralize();
            return Err("Virtual controller run was cancelled or expired".into());
        }
        let watch = Arc::clone(&control);
        let watch_cancelled = Arc::clone(&cancelled);
        if let Err(error) = std::thread::Builder::new()
            .name("gamepad-safety".into())
            .spawn(move || {
                loop {
                    if watch.state().neutral != NeutralStatus::Active {
                        break;
                    }
                    let cancelled = watch_cancelled();
                    let status = watch.reset_if(|state| {
                        state.neutral == NeutralStatus::Active
                            && (cancelled || state.expired(Instant::now()))
                    });
                    if status != NeutralStatus::Active {
                        break;
                    }
                    std::thread::sleep(POLL);
                }
            })
        {
            control.neutralize();
            return Err(format!("Couldn't start controller safety monitor: {error}"));
        }
        Ok(Self {
            control,
            state: GamepadState::default(),
            cancelled,
            deadline,
        })
    }

    pub fn generation(&self) -> u64 {
        self.control.id
    }

    pub fn neutral_status(&self) -> NeutralStatus {
        self.control.state().neutral.clone()
    }

    pub fn neutralize(&self) -> NeutralStatus {
        self.control.neutralize()
    }

    /// Retry a failed reset on the backend that reported the failure.
    pub fn recover_faulted() -> Option<NeutralStatus> {
        let control = {
            let owner = OWNER.lock().unwrap_or_else(|p| p.into_inner());
            match &*owner {
                Owner::Faulted(control) => Arc::clone(control),
                _ => return None,
            }
        };
        Some(control.reset_if(|state| matches!(state.neutral, NeutralStatus::Faulted(_))))
    }

    pub fn is_active(&self) -> bool {
        let state = self.control.state();
        state.neutral == NeutralStatus::Active && !state.expired(Instant::now())
    }

    pub fn state(&self) -> &GamepadState {
        &self.state
    }

    pub fn set(&mut self, state: GamepadState) -> Result<(), String> {
        self.set_inner(state, self.deadline, None, || true)
            .map(|_| ())
    }

    /// Renew a command up to the earlier of its expiry and the run deadline.
    pub fn set_until(&mut self, state: GamepadState, expires: Instant) -> Result<(), String> {
        self.set_inner(
            state,
            self.deadline.within(Deadline::at(expires)),
            None,
            || true,
        )
        .map(|_| ())
    }

    /// The scope retains the lease and checks each command at native submission.
    pub(crate) fn set_session_command(
        &mut self,
        state: GamepadState,
        command_expiry: Instant,
        current: impl Fn() -> bool,
    ) -> Result<bool, String> {
        self.set_inner(state, self.deadline, Some(command_expiry), || {
            current() && Instant::now() < command_expiry
        })
    }

    fn set_inner(
        &mut self,
        state: GamepadState,
        expires: Deadline<Instant>,
        command_expiry: Option<Instant>,
        current: impl Fn() -> bool,
    ) -> Result<bool, String> {
        state.validate()?;
        let wait = expires.within(Deadline::at(Instant::now() + WRITE_WAIT));
        loop {
            match self.try_write(&state, expires, wait, command_expiry, &current) {
                Ok(WriteAttempt::Written) if self.is_active() && !(self.cancelled)() => {
                    self.state = state;
                    return Ok(true);
                }
                Ok(WriteAttempt::Waiting) => std::thread::sleep(Duration::from_millis(2)),
                Ok(WriteAttempt::Superseded) => return Ok(false),
                Ok(WriteAttempt::Written) => {
                    self.neutralize();
                    return Err("Virtual controller was revoked during the write".into());
                }
                Err(error) => {
                    self.neutralize();
                    return Err(error);
                }
            }
        }
    }

    fn try_write(
        &self,
        state: &GamepadState,
        expires: Deadline<Instant>,
        wait: Deadline<Instant>,
        command_expiry: Option<Instant>,
        current: &impl Fn() -> bool,
    ) -> Result<WriteAttempt, String> {
        if wait.check(Instant::now(), (self.cancelled)()).is_err() || !self.is_active() {
            return Err("Virtual controller was cancelled or its backend was busy".into());
        }
        if !current() {
            return Ok(WriteAttempt::Superseded);
        }
        let mut backend = match self.control.backend.try_lock() {
            Ok(backend) => backend,
            Err(std::sync::TryLockError::WouldBlock) => return Ok(WriteAttempt::Waiting),
            Err(error) => return Err(error.to_string()),
        };
        {
            let mut lease = self.control.state();
            let now = Instant::now();
            if lease.neutral != NeutralStatus::Active
                || lease.expired(now)
                || wait.check(now, false).is_err()
            {
                return Err("Virtual controller lease or command expired".into());
            }
            lease.expires = expires;
        }
        let superseded = Cell::new(false);
        let revoked = || {
            if (self.cancelled)() || !self.is_active() {
                return true;
            }
            superseded.set(!current());
            superseded.get()
        };
        let native_expiry = command_expiry.map_or(expires, |at| expires.within(Deadline::at(at)));
        let guard =
            GamepadWriteGuard::new(native_expiry.limit(), &revoked, &self.control.submission);
        match backend.gamepad_state_guarded(state, &guard) {
            Ok(()) => Ok(WriteAttempt::Written),
            Err(_)
                if (superseded.get() || (command_expiry.is_some() && guard.expired()))
                    && self.is_active()
                    && !(self.cancelled)() =>
            {
                Ok(WriteAttempt::Superseded)
            }
            Err(error) => Err(error),
        }
    }
}

impl Drop for Lease {
    fn drop(&mut self) {
        self.neutralize();
    }
}

/// Applies a standalone pulse and waits for backend neutral acknowledgement.
/// An unresponsive driver keeps ownership reserved after the caller times out.
pub(crate) fn pulse(
    backend: Arc<Mutex<dyn InputBackend>>,
    state: GamepadState,
    deadline: Instant,
    scope: Deadline<Instant>,
    focus: Option<&FocusState>,
    cancelled: impl Fn() -> bool,
) -> Result<(), String> {
    let deadline = scope.within(Deadline::at(deadline)).limit().unwrap();
    if Deadline::at(deadline)
        .check(Instant::now(), cancelled())
        .is_err()
    {
        return Err("Controller pulse was cancelled or expired".into());
    }
    if let Some(error) = focus.and_then(FocusState::failure) {
        return Err(error);
    }
    PULSE_RUNNING
        .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
        .map_err(|_| "The previous controller pulse is still finishing")?;
    let worker = PulseWorker;
    let stop = Arc::new(AtomicBool::new(false));
    let worker_stop = stop.clone();
    let worker_focus = focus.cloned();
    let (reply, result) = mpsc::sync_channel(1);
    std::thread::Builder::new()
        .name("gamepad-pulse".into())
        .spawn(move || {
            let outcome = run_pulse(backend, state, deadline, worker_stop, worker_focus);
            drop(worker);
            let _ = reply.send(outcome);
        })
        .map_err(|error| format!("Couldn't start controller pulse: {error}"))?;

    let mut finish = scope
        .within(Deadline::at(deadline + PULSE_RESET_GRACE))
        .limit()
        .unwrap();
    let mut revoked = false;
    loop {
        let now = Instant::now();
        if !revoked && (cancelled() || focus.and_then(FocusState::failure).is_some()) {
            stop.store(true, Ordering::Release);
            revoked = true;
            finish = finish.min(now + PULSE_RESET_GRACE);
        }
        if now >= finish {
            stop.store(true, Ordering::Release);
            return Err("Controller pulse ended without neutral acknowledgement".into());
        }
        match result.recv_timeout(POLL.min(finish.saturating_duration_since(now))) {
            Ok(Err(PulseFailure::Neutral(error))) => return Err(error),
            Ok(outcome) => {
                if let Some(error) = focus.and_then(FocusState::failure) {
                    return Err(error);
                }
                if outcome.is_ok() && revoked {
                    return Err("Controller pulse was cancelled".into());
                }
                return outcome.map_err(PulseFailure::reason);
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                return Err("Controller pulse worker ended unexpectedly".into());
            }
        }
    }
}

enum PulseFailure {
    Command(String),
    Neutral(String),
}

impl PulseFailure {
    fn reason(self) -> String {
        match self {
            Self::Command(error) | Self::Neutral(error) => error,
        }
    }
}

fn run_pulse(
    backend: Arc<Mutex<dyn InputBackend>>,
    state: GamepadState,
    deadline: Instant,
    stop: Arc<AtomicBool>,
    focus: Option<FocusState>,
) -> Result<(), PulseFailure> {
    let cancelled = Arc::new(move || {
        stop.load(Ordering::Acquire) || focus.as_ref().and_then(FocusState::failure).is_some()
    });
    let mut lease = Lease::acquire_until(backend, cancelled.clone(), deadline)
        .map_err(PulseFailure::Command)?;
    let outcome = lease.set(state);
    while outcome.is_ok() && !cancelled() && Instant::now() < deadline {
        std::thread::sleep(POLL.min(deadline.saturating_duration_since(Instant::now())));
    }
    let mut status = lease.neutralize();
    while status == NeutralStatus::Pending {
        std::thread::sleep(POLL);
        status = lease.neutral_status();
    }
    match status {
        NeutralStatus::Acknowledged => outcome.map_err(PulseFailure::Command),
        NeutralStatus::Faulted(reason) => Err(PulseFailure::Neutral(format!(
            "Controller neutral failed: {reason}"
        ))),
        _ => Err(PulseFailure::Neutral(
            "Controller neutral is unconfirmed".into(),
        )),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::input::{
        gamepad::GamepadButton,
        types::{Axis, Direction, MacroButton, MacroKey},
    };
    use std::sync::{atomic::AtomicBool, mpsc};
    pub(crate) static SERIAL: Mutex<()> = Mutex::new(());
    pub(crate) struct Stall {
        entered: mpsc::Sender<()>,
        release: mpsc::Receiver<()>,
        after_authorization: bool,
    }

    #[derive(Default)]
    pub(crate) struct Fake {
        pub(crate) states: Arc<Mutex<Vec<GamepadState>>>,
        pub(crate) fail: Arc<AtomicBool>,
        pub(crate) fail_reset: Arc<AtomicBool>,
        pub(crate) block_write: Option<Stall>,
    }
    impl InputBackend for Fake {
        fn ensure_gamepad_support(&mut self) -> Result<(), String> {
            Ok(())
        }
        fn gamepad_state(&mut self, state: &GamepadState) -> Result<(), String> {
            self.states.lock().unwrap().push(state.clone());
            if self.fail.load(Ordering::Relaxed) {
                Err("partial failure".into())
            } else {
                Ok(())
            }
        }
        fn gamepad_state_guarded(
            &mut self,
            state: &GamepadState,
            guard: &GamepadWriteGuard<'_>,
        ) -> Result<(), String> {
            let stall = self.block_write.take();
            let early_submission = if stall
                .as_ref()
                .is_some_and(|stall| stall.after_authorization)
            {
                Some(guard.authorize()?)
            } else {
                None
            };
            if let Some(stall) = stall {
                stall.entered.send(()).unwrap();
                stall.release.recv().unwrap();
            }
            let _submission = match early_submission {
                Some(submission) => submission,
                None => guard.authorize()?,
            };
            self.gamepad_state(state)
        }
        fn gamepad_reset_handle(&self) -> Option<ResetHandle> {
            let states = Arc::clone(&self.states);
            let fail = Arc::clone(&self.fail_reset);
            Some(Arc::new(move || {
                if fail.load(Ordering::Relaxed) {
                    return Err("reset write failed".into());
                }
                states.lock().unwrap().push(GamepadState::default());
                Ok(())
            }))
        }
        fn key(&mut self, _: MacroKey, _: Direction) -> Result<(), String> {
            Ok(())
        }
        fn raw_keycode(&mut self, _: u16, _: Direction) -> Result<(), String> {
            Ok(())
        }
        fn button(&mut self, _: MacroButton, _: Direction) -> Result<(), String> {
            Ok(())
        }
        fn move_mouse_rel(&mut self, _: i32, _: i32) -> Result<(), String> {
            Ok(())
        }
        fn move_mouse_abs(&mut self, _: i32, _: i32) -> Result<(), String> {
            Ok(())
        }
        fn scroll(&mut self, _: i32, _: Axis) -> Result<(), String> {
            Ok(())
        }
        fn text(&mut self, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn cursor_pos(&self) -> Option<(i32, i32)> {
            None
        }
    }
    #[test]
    fn cancellation_releases_controls_while_keyboard_backend_is_busy_and_old_drop_cannot_reset_a_new_owner()
     {
        let _serial = SERIAL.lock().unwrap();
        let states = Arc::new(Mutex::new(vec![]));
        let fail = Arc::new(AtomicBool::new(false));
        let stop = Arc::new(AtomicBool::new(false));
        let backend: Arc<Mutex<dyn InputBackend>> = Arc::new(Mutex::new(Fake {
            states: Arc::clone(&states),
            fail,
            fail_reset: Arc::default(),
            block_write: None,
        }));
        let flag = Arc::clone(&stop);
        let mut first = Lease::acquire(
            Arc::clone(&backend),
            Arc::new(move || flag.load(Ordering::Acquire)),
        )
        .unwrap();
        let mut held = GamepadState::default();
        held.buttons.insert(GamepadButton::South);
        first.set(held.clone()).unwrap();
        assert!(Lease::acquire(Arc::clone(&backend), Arc::new(|| false)).is_err());
        let keyboard = backend.lock().unwrap();
        stop.store(true, Ordering::Release);
        let deadline = Instant::now() + Duration::from_secs(1);
        while first.neutral_status() != NeutralStatus::Acknowledged {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(
            states.lock().unwrap().last().unwrap(),
            &GamepadState::default()
        );
        drop(keyboard);
        let mut next = Lease::acquire(Arc::clone(&backend), Arc::new(|| false)).unwrap();
        next.set(held.clone()).unwrap();
        drop(first);
        assert_eq!(states.lock().unwrap().last().unwrap(), &held);
        drop(next);
        assert_eq!(
            states.lock().unwrap().last().unwrap(),
            &GamepadState::default()
        );
    }
    #[test]
    fn an_injection_failure_neutralizes_immediately_and_frees_ownership() {
        let _serial = SERIAL.lock().unwrap();
        let states = Arc::new(Mutex::new(vec![]));
        let fail = Arc::new(AtomicBool::new(true));
        let backend: Arc<Mutex<dyn InputBackend>> = Arc::new(Mutex::new(Fake {
            states: Arc::clone(&states),
            fail: Arc::clone(&fail),
            fail_reset: Arc::default(),
            block_write: None,
        }));
        let mut lease = Lease::acquire(Arc::clone(&backend), Arc::new(|| false)).unwrap();
        let mut held = GamepadState::default();
        held.buttons.insert(GamepadButton::South);
        assert!(lease.set(held).is_err());
        assert!(!lease.is_active());
        assert_eq!(
            states.lock().unwrap().last().unwrap(),
            &GamepadState::default()
        );
        fail.store(false, Ordering::Release);
        let next = Lease::acquire(backend, Arc::new(|| false)).unwrap();
        drop(next);
    }

    #[test]
    fn a_pulse_cannot_report_success_before_neutral_or_overlap_a_stalled_write() {
        let _serial = SERIAL.lock().unwrap();
        let states = Arc::new(Mutex::new(vec![]));
        let (entered, in_write) = mpsc::channel();
        let (release, blocked) = mpsc::channel();
        let backend: Arc<Mutex<dyn InputBackend>> = Arc::new(Mutex::new(Fake {
            states: states.clone(),
            fail: Arc::default(),
            fail_reset: Arc::default(),
            block_write: Some(Stall {
                entered,
                release: blocked,
                after_authorization: true,
            }),
        }));
        let held = GamepadState {
            left_y: 12000,
            ..GamepadState::default()
        };
        let pulse_backend = backend.clone();
        let pulse_state = held.clone();
        let caller = std::thread::spawn(move || {
            let started = Instant::now();
            let result = pulse(
                pulse_backend,
                pulse_state,
                started + Duration::from_secs(1),
                Deadline::at(started + Duration::from_millis(150)),
                None,
                || false,
            );
            (result, started.elapsed())
        });
        in_write.recv_timeout(Duration::from_secs(1)).unwrap();
        let (result, elapsed) = caller.join().unwrap();
        assert_eq!(
            result.unwrap_err(),
            "Controller pulse ended without neutral acknowledgement"
        );
        assert!(elapsed < Duration::from_millis(350));
        assert_eq!(
            pulse(
                backend.clone(),
                held.clone(),
                Instant::now() + Duration::from_secs(1),
                Deadline::unbounded(),
                None,
                || false,
            )
            .unwrap_err(),
            "The previous controller pulse is still finishing"
        );
        release.send(()).unwrap();
        let finished = Instant::now() + Duration::from_secs(1);
        while PULSE_RUNNING.load(Ordering::Acquire) {
            assert!(Instant::now() < finished);
            std::thread::sleep(POLL);
        }
        assert_eq!(
            *states.lock().unwrap(),
            [held.clone(), GamepadState::default()]
        );
        states.lock().unwrap().clear();
        pulse(
            backend,
            held.clone(),
            Instant::now() + Duration::from_millis(150),
            Deadline::unbounded(),
            None,
            || false,
        )
        .unwrap();
        assert_eq!(*states.lock().unwrap(), [held, GamepadState::default()]);
    }

    #[test]
    fn bounded_acquisition_times_out_while_the_backend_is_locked() {
        let _serial = SERIAL.lock().unwrap();
        let states = Arc::new(Mutex::new(vec![]));
        let backend: Arc<Mutex<dyn InputBackend>> = Arc::new(Mutex::new(Fake {
            states: states.clone(),
            fail: Arc::default(),
            fail_reset: Arc::default(),
            block_write: None,
        }));
        let desktop = backend.lock().unwrap();
        let (reply, result) = mpsc::channel();
        let candidate = backend.clone();
        let worker = std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_millis(80);
            let lease = Lease::acquire_until(candidate, Arc::new(|| false), deadline);
            reply.send(lease.err()).unwrap();
        });
        let error = result.recv_timeout(Duration::from_millis(300));
        drop(desktop);
        worker.join().unwrap();
        assert_eq!(
            error.unwrap().as_deref(),
            Some("Virtual controller run was cancelled or expired")
        );
        assert!(states.lock().unwrap().is_empty());
        Lease::acquire(backend, Arc::new(|| false)).unwrap();
    }

    #[test]
    fn renewing_a_command_cannot_extend_the_run_deadline() {
        let _serial = SERIAL.lock().unwrap();
        let states = Arc::new(Mutex::new(vec![]));
        let backend: Arc<Mutex<dyn InputBackend>> = Arc::new(Mutex::new(Fake {
            states: states.clone(),
            fail: Arc::default(),
            fail_reset: Arc::default(),
            block_write: None,
        }));
        let started = Instant::now();
        let deadline = started + Duration::from_millis(180);
        let command_end = started + Duration::from_secs(2);
        let mut lease = Lease::acquire_until(backend, Arc::new(|| false), deadline).unwrap();
        let held = GamepadState {
            left_y: 12000,
            ..GamepadState::default()
        };
        lease.set_until(held.clone(), command_end).unwrap();
        assert_eq!(
            states.lock().unwrap().as_slice(),
            std::slice::from_ref(&held)
        );
        while lease.neutral_status() != NeutralStatus::Acknowledged {
            assert!(Instant::now() < deadline + Duration::from_millis(100));
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(lease.set_until(held.clone(), command_end).is_err());
        assert_eq!(
            states.lock().unwrap().as_slice(),
            &[held, GamepadState::default()]
        );
    }

    #[test]
    fn submission_checks_absolute_expiry_even_before_watchdog_revocation() {
        let submission = Mutex::new(());
        let expired = GamepadWriteGuard::new(Some(Instant::now()), &|| false, &submission);
        assert!(expired.authorize().is_err());
        let future = Instant::now() + Duration::from_secs(5);
        let revoked = GamepadWriteGuard::new(Some(future), &|| true, &submission);
        assert!(revoked.authorize().is_err());
    }

    #[test]
    fn expiry_during_preparation_resets_before_the_delayed_write_returns() {
        exercise_delayed_write(false);
    }

    #[test]
    fn expiry_cannot_recall_a_submission_and_keeps_neutral_pending() {
        exercise_delayed_write(true);
    }

    fn exercise_delayed_write(after_authorization: bool) {
        let _serial = SERIAL.lock().unwrap();
        let states = Arc::new(Mutex::new(vec![]));
        let (entered, in_write) = mpsc::channel();
        let (release, blocked) = mpsc::channel();
        let backend: Arc<Mutex<dyn InputBackend>> = Arc::new(Mutex::new(Fake {
            states: states.clone(),
            fail: Arc::default(),
            fail_reset: Arc::default(),
            block_write: Some(Stall {
                entered,
                release: blocked,
                after_authorization,
            }),
        }));
        let lease = Lease::acquire(backend.clone(), Arc::new(|| false)).unwrap();
        let control = lease.control.clone();
        let deadline = Instant::now() + Duration::from_millis(180);
        let held = GamepadState {
            left_y: 12000,
            ..GamepadState::default()
        };
        let command = held.clone();
        let writer = std::thread::spawn(move || {
            let mut lease = lease;
            assert!(lease.set_until(command, deadline).is_err());
            lease
        });
        in_write.recv_timeout(Duration::from_secs(1)).unwrap();
        let expected_during_delay = if after_authorization {
            NeutralStatus::Pending
        } else {
            NeutralStatus::Acknowledged
        };
        while control.state().neutral != expected_during_delay {
            assert!(Instant::now() < deadline + Duration::from_millis(100));
            std::thread::sleep(Duration::from_millis(2));
        }
        if after_authorization {
            assert!(Lease::acquire(backend.clone(), Arc::new(|| false)).is_err());
            assert!(states.lock().unwrap().is_empty());
        } else {
            assert_eq!(*states.lock().unwrap(), [GamepadState::default()]);
        }
        release.send(()).unwrap();
        let lease = writer.join().unwrap();
        let limit = Instant::now() + Duration::from_secs(1);
        while lease.neutral_status() != NeutralStatus::Acknowledged {
            assert!(Instant::now() < limit);
            std::thread::sleep(Duration::from_millis(2));
        }
        let expected = if after_authorization {
            vec![held, GamepadState::default()]
        } else {
            vec![GamepadState::default()]
        };
        assert_eq!(*states.lock().unwrap(), expected);
        let next = Lease::acquire(backend, Arc::new(|| false)).unwrap();
        drop(lease);
        assert_eq!(*states.lock().unwrap(), expected);
        drop(next);
    }

    #[test]
    fn a_failed_reset_blocks_new_owners_until_recovery_acknowledges_neutral() {
        let _serial = SERIAL.lock().unwrap();
        let states = Arc::new(Mutex::new(vec![]));
        let fail_reset = Arc::new(AtomicBool::new(true));
        let backend: Arc<Mutex<dyn InputBackend>> = Arc::new(Mutex::new(Fake {
            states: states.clone(),
            fail: Arc::default(),
            fail_reset: fail_reset.clone(),
            block_write: None,
        }));
        let mut lease = Lease::acquire(backend.clone(), Arc::new(|| false)).unwrap();
        let held = GamepadState {
            left_y: 12000,
            ..GamepadState::default()
        };
        lease.set(held.clone()).unwrap();
        assert_eq!(
            lease.neutralize(),
            NeutralStatus::Faulted("reset write failed".into())
        );
        drop(lease);
        assert!(Lease::acquire(backend.clone(), Arc::new(|| false)).is_err());
        assert_eq!(
            states.lock().unwrap().as_slice(),
            std::slice::from_ref(&held)
        );
        fail_reset.store(false, Ordering::Relaxed);
        assert_eq!(Lease::recover_faulted(), Some(NeutralStatus::Acknowledged));
        assert_eq!(
            states.lock().unwrap().as_slice(),
            &[held, GamepadState::default()]
        );
        drop(Lease::acquire(backend, Arc::new(|| false)).unwrap());
    }

    #[test]
    fn stalled_observation_does_not_hold_the_controller_past_the_shared_deadline() {
        use crate::detect::bounded::{ObservationWorker, ObserveError};
        use crate::detect::{Detection, Detector, Query, Sort, WindowCapture};
        use crate::screen::{Image, Shot};
        use crate::window::MatchBy;
        use std::cell::Cell;

        struct FreshFrames;
        impl WindowCapture for FreshFrames {
            fn capture_window(&self, _: &str, _: MatchBy) -> Result<Shot, String> {
                Ok(Shot {
                    image: Image::new(10, 10),
                    origin: (0.0, 0.0),
                    scale: 1.0,
                    captured: Instant::now(),
                })
            }
        }

        struct StallsAfterFirstFrame {
            started: Cell<bool>,
            release: mpsc::Receiver<()>,
        }
        impl Detector for StallsAfterFirstFrame {
            fn detect(&self, _: &Image) -> Result<Vec<Detection>, String> {
                if self.started.replace(true) {
                    let _ = self.release.recv_timeout(Duration::from_secs(5));
                }
                Ok(vec![Detection {
                    x: 4.0,
                    y: 2.0,
                    w: 2.0,
                    h: 4.0,
                    label: "gate".into(),
                    score: 0.9,
                    id: None,
                }])
            }
        }

        let _serial = SERIAL.lock().unwrap();
        let states = Arc::new(Mutex::new(vec![]));
        let backend: Arc<Mutex<dyn InputBackend>> = Arc::new(Mutex::new(Fake {
            states: states.clone(),
            fail: Arc::default(),
            fail_reset: Arc::default(),
            block_write: None,
        }));
        let query = Query {
            pattern: "fixture".into(),
            by: MatchBy::Any,
            detector: String::new(),
            label: "gate".into(),
            min_score: 0.5,
            sort: Sort::Score,
            region: None,
        };
        let (release, blocked) = mpsc::channel();
        let mut worker = ObservationWorker::start(query, FreshFrames, move || {
            Ok(Box::new(StallsAfterFirstFrame {
                started: Cell::new(false),
                release: blocked,
            }))
        })
        .unwrap();

        let budget = Duration::from_millis(250);
        let first = worker
            .observe(Instant::now() + budget, budget, || false)
            .unwrap();
        assert_eq!(first.frame.detections[0].label, "gate");
        let deadline = Instant::now() + budget;
        let mut lease = Lease::acquire_until(backend, Arc::new(|| false), deadline).unwrap();
        let held = GamepadState {
            left_y: 12000,
            ..GamepadState::default()
        };
        lease.set_until(held.clone(), deadline).unwrap();
        assert_eq!(
            worker.observe(deadline, budget, || false).unwrap_err(),
            ObserveError::Deadline
        );
        assert!(Instant::now() < deadline + Duration::from_millis(100));
        while lease.neutral_status() != NeutralStatus::Acknowledged {
            assert!(Instant::now() < deadline + Duration::from_millis(100));
            std::thread::sleep(Duration::from_millis(2));
        }
        assert!(
            lease
                .set_until(held.clone(), Instant::now() + budget)
                .is_err()
        );
        assert_eq!(
            states.lock().unwrap().as_slice(),
            &[held, GamepadState::default()]
        );
        release.send(()).unwrap();
    }
}
