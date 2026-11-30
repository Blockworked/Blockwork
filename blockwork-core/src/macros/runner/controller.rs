//! Paced controller output for one bounded strand scope.

use crate::detect::bounded::WindowEvidence;
use crate::input::focus_guard::{FocusGuard, FocusState};
use crate::input::gamepad::GamepadState;
use crate::input::virtual_gamepad::{Lease, NeutralStatus};
use crate::macros::backend::InputBackend;
use crate::run_log::Source;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};

const OUTPUT_PERIOD: Duration = Duration::from_nanos(1_000_000_000 / 60);
const MAX_AGE: Duration = Duration::from_millis(250);
const POLL: Duration = Duration::from_millis(5);
const RESET_GRACE: Duration = Duration::from_millis(100);
static RUNNING: AtomicBool = AtomicBool::new(false);

struct WorkerSlot;

impl Drop for WorkerSlot {
    fn drop(&mut self) {
        RUNNING.store(false, Ordering::Release);
    }
}

struct Command {
    state: GamepadState,
    evidence: WindowEvidence,
    valid_until: Instant,
}

impl Command {
    fn new(state: GamepadState, evidence: WindowEvidence) -> Self {
        let valid_until = evidence.fresh_until.min(evidence.captured + MAX_AGE);
        Self {
            state,
            evidence,
            valid_until,
        }
    }

    fn validate(&self, now: Instant) -> Result<(), String> {
        self.evidence.validate()?;
        if now >= self.valid_until {
            return Err("Controller steering observation expired".into());
        }
        Ok(())
    }
}

struct Stop {
    error: Option<String>,
    at: Instant,
}

struct Scope {
    deadline: Instant,
    latest: Mutex<Arc<Command>>,
    stop: Mutex<Option<Stop>>,
    interrupted: Box<dyn Fn() -> Option<&'static str> + Send + Sync>,
}

impl Scope {
    fn stop(&self, error: Option<String>) {
        self.stop.lock().unwrap().get_or_insert_with(|| Stop {
            error,
            at: Instant::now(),
        });
    }

    fn stopped(&self) -> bool {
        self.stop.lock().unwrap().is_some()
    }

    fn latest(&self) -> Arc<Command> {
        self.latest.lock().unwrap().clone()
    }

    fn interruption(&self, now: Instant) -> Option<String> {
        (self.interrupted)()
            .or_else(|| (now >= self.deadline).then_some("Run deadline exceeded"))
            .map(str::to_owned)
    }

    fn check(&self, focus: &FocusState) -> bool {
        if self.stopped() {
            return true;
        }
        let now = Instant::now();
        let error = self
            .interruption(now)
            .or_else(|| focus.failure())
            .or_else(|| self.latest().validate(now).err());
        if let Some(error) = error {
            self.stop(Some(error));
        }
        self.stopped()
    }
}

pub(super) struct Session {
    scope: Arc<Scope>,
    result: mpsc::Receiver<Result<(), String>>,
    source: Arc<Source>,
}

impl Session {
    pub(super) fn start(
        backend: Arc<Mutex<dyn InputBackend>>,
        source: Arc<Source>,
        deadline: Instant,
        state: GamepadState,
        evidence: WindowEvidence,
        check_focus: impl Fn() -> Result<(), String> + Send + 'static,
        interrupted: impl Fn() -> Option<&'static str> + Send + Sync + 'static,
    ) -> Result<Self, String> {
        let command = Command::new(state, evidence);
        command.validate(Instant::now())?;
        RUNNING
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .map_err(|_| "The previous controller steering worker is still finishing")?;
        let slot = WorkerSlot;
        let focus = FocusGuard::arm(check_focus, deadline.min(command.valid_until), || {
            interrupted().is_some()
        })?;
        let scope = Arc::new(Scope {
            deadline,
            latest: Mutex::new(Arc::new(command)),
            stop: Mutex::new(None),
            interrupted: Box::new(interrupted),
        });
        let worker_scope = Arc::clone(&scope);
        let worker_source = Arc::clone(&source);
        let (reply, result) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("gamepad-steering".into())
            .spawn(move || {
                let outcome = run(backend, &worker_scope, &worker_source, &focus.state);
                drop(focus);
                drop(slot);
                let _ = reply.send(outcome);
            })
            .map_err(|error| format!("Couldn't start controller steering: {error}"))?;
        Ok(Self {
            scope,
            result,
            source,
        })
    }

    pub(super) fn update(
        &self,
        state: GamepadState,
        evidence: WindowEvidence,
    ) -> Result<(), String> {
        let command = Command::new(state, evidence);
        let result = self.check_update(&command);
        if let Err(error) = result {
            self.scope.stop(Some(error.clone()));
            return Err(error);
        }
        *self.scope.latest.lock().unwrap() = Arc::new(command);
        Ok(())
    }

    fn check_update(&self, command: &Command) -> Result<(), String> {
        if let Some(stop) = self.scope.stop.lock().unwrap().as_ref() {
            return Err(stop
                .error
                .clone()
                .unwrap_or_else(|| "Controller steering ended".into()));
        }
        let now = Instant::now();
        let latest = self.scope.latest();
        latest.validate(now)?;
        command.validate(now)?;
        let previous = latest.evidence.key;
        let next = command.evidence.key;
        if (next.source, next.generation) != (previous.source, previous.generation) {
            return Err("Observed window capture changed".into());
        }
        if next.sequence <= previous.sequence {
            return Err("Observe the window again before updating controller steering".into());
        }
        Ok(())
    }

    pub(super) fn failure(&self) -> Option<String> {
        self.scope.stop.lock().unwrap().as_ref()?.error.clone()
    }

    pub(super) fn finish(self) -> Result<(), String> {
        self.scope.stop(self.scope.interruption(Instant::now()));
        let wait = RESET_GRACE.min(
            self.scope
                .deadline
                .saturating_duration_since(Instant::now()),
        );
        match self.result.recv_timeout(wait) {
            Ok(outcome) => outcome,
            Err(mpsc::RecvTimeoutError::Timeout) => {
                crate::run_log::info(
                    &self.source,
                    "Controller steering ended with neutral pending",
                );
                Err("Controller steering ended without neutral acknowledgement".into())
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                Err("Controller steering worker ended unexpectedly".into())
            }
        }
    }
}

impl Drop for Session {
    fn drop(&mut self) {
        self.scope.stop(None);
    }
}

fn run(
    backend: Arc<Mutex<dyn InputBackend>>,
    scope: &Arc<Scope>,
    source: &Source,
    focus: &FocusState,
) -> Result<(), String> {
    let worker_scope = Arc::clone(scope);
    let worker_focus = focus.clone();
    let cancelled = Arc::new(move || worker_scope.check(&worker_focus));
    let mut lease = match Lease::acquire_until(backend, cancelled, scope.deadline) {
        Ok(lease) => lease,
        Err(error) => {
            scope.stop(Some(error));
            return outcome(scope);
        }
    };
    let mut tick = Instant::now();
    while !scope.check(focus) {
        let now = Instant::now();
        if now < tick {
            std::thread::sleep((tick - now).min(POLL));
            continue;
        }
        let command = scope.latest();
        let expiry = command.valid_until.min(scope.deadline);
        match lease.set_until_current(command.state.clone(), expiry, || {
            Arc::ptr_eq(&command, &scope.latest())
        }) {
            Ok(true) => {}
            Ok(false) => continue,
            Err(error) => {
                if !scope.check(focus) {
                    scope.stop(Some(error));
                }
                break;
            }
        }
        let key = command.evidence.key;
        tracing::debug!(
            macro_id = source.macro_id,
            lease = lease.generation(),
            source = key.source,
            generation = key.generation,
            frame = key.sequence,
            state = ?command.state,
            age_ms = command.evidence.captured.elapsed().as_secs_f64() * 1000.0,
            tick_late_ms = (now - tick).as_secs_f64() * 1000.0,
            "Controller steering write acknowledged"
        );
        tick += OUTPUT_PERIOD;
        if tick <= Instant::now() {
            tick = Instant::now() + OUTPUT_PERIOD;
        }
    }
    let mut neutral = lease.neutralize();
    while neutral == NeutralStatus::Pending {
        std::thread::sleep(POLL);
        neutral = lease.neutral_status();
    }
    let stop = scope.stop.lock().unwrap();
    let ended = stop.as_ref().unwrap();
    let cleanup_ms = ended.at.elapsed().as_secs_f64() * 1000.0;
    let reason = ended.error.as_deref().unwrap_or("scope exited");
    match neutral {
        NeutralStatus::Acknowledged => {
            crate::run_log::info(
                source,
                format!(
                    "Controller steering ended ({reason}). Backend acknowledged neutral after {cleanup_ms:.1} ms"
                ),
            );
        }
        NeutralStatus::Faulted(error) => {
            crate::run_log::error(
                source,
                format!(
                    "Controller steering ended ({reason}). Neutral failed after {cleanup_ms:.1} ms: {error}"
                ),
            );
            return Err(format!("Controller neutral failed: {error}"));
        }
        _ => return Err("Controller steering neutral is unconfirmed".into()),
    }
    drop(stop);
    outcome(scope)
}

fn outcome(scope: &Scope) -> Result<(), String> {
    scope
        .stop
        .lock()
        .unwrap()
        .as_ref()
        .unwrap()
        .error
        .clone()
        .map_or(Ok(()), Err)
}
