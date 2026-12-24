//! Paced controller output for one Run within: its thread sends the whole pad.

use super::pad::Pad;
use crate::detect::bounded::WindowEvidence;
use crate::input::focus_guard::{FocusGuard, FocusState};
use crate::input::gamepad::GamepadState;
use crate::input::virtual_gamepad::{Lease, NeutralStatus};
use crate::macros::backend::InputBackend;
use crate::run_log::Source;
use std::sync::{
    Arc, Mutex, MutexGuard,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};

const OUTPUT_PERIOD: Duration = Duration::from_nanos(1_000_000_000 / 60);
const MAX_AGE: Duration = Duration::from_millis(250);
const POLL: Duration = Duration::from_millis(5);
const RESET_GRACE: Duration = Duration::from_millis(100);
pub(super) const NO_OBSERVATION: &str =
    "The controller has no fresh observation: run Observe window before this block";
static RUNNING: AtomicBool = AtomicBool::new(false);

struct WorkerSlot;

impl Drop for WorkerSlot {
    fn drop(&mut self) {
        RUNNING.store(false, Ordering::Release);
    }
}

/// A panic elsewhere must not keep the controller from being let go.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// A picture of the window and how long it may drive the controller.
pub(super) struct Observed {
    evidence: WindowEvidence,
    pub(super) valid_until: Instant,
}

impl Observed {
    pub(super) fn new(evidence: WindowEvidence) -> Self {
        let valid_until = evidence.fresh_until.min(evidence.captured + MAX_AGE);
        Self {
            evidence,
            valid_until,
        }
    }

    fn validate(&self, now: Instant) -> Result<(), String> {
        self.evidence.validate()?;
        if now >= self.valid_until {
            return Err("Controller observation expired".into());
        }
        Ok(())
    }
}

enum Phase {
    /// Holds, steering and pulses share the pad.
    Shared,
    /// A pulse on its own has the whole controller.
    Alone {
        state: GamepadState,
        until: Instant,
        issued: bool,
    },
    AwaitingObservation {
        ended: Instant,
    },
}

/// What the strand wants sent, and the newest picture it is based on.
struct Output {
    observed: Arc<Observed>,
    pad: Pad,
    phase: Phase,
}

impl Output {
    fn validate(&self, now: Instant) -> Result<(), String> {
        match self.phase {
            Phase::Shared => self.observed.validate(now),
            Phase::Alone { until, .. } if now >= until + RESET_GRACE => {
                Err("Controller cue ended without neutral acknowledgement".into())
            }
            _ => self.observed.evidence.validate(),
        }
    }

    /// The state to send now, or how long until there is one.
    fn next(&self, now: Instant, tick: Instant, deadline: Instant) -> Result<Frame, Duration> {
        let (state, expires, shown) = match &self.phase {
            Phase::Shared if now >= tick || self.pad.due(now) => (
                self.pad.at(now),
                self.observed.valid_until,
                Shown::Pad {
                    mark: self.pad.mark(),
                    read: now,
                },
            ),
            Phase::Shared => {
                let next = self.pad.next_end().map_or(tick, |end| end.min(tick));
                return Err(next.saturating_duration_since(now));
            }
            Phase::Alone {
                state,
                until,
                issued: false,
            } => (state.clone(), *until, Shown::Press),
            Phase::Alone { until, .. } if now >= *until => {
                (GamepadState::default(), deadline, Shown::Release)
            }
            Phase::Alone { until, .. } => return Err(*until - now),
            Phase::AwaitingObservation { .. } => return Err(POLL),
        };
        Ok(Frame {
            state,
            expires,
            observed: Arc::clone(&self.observed),
            shown,
        })
    }

    /// Whether `frame` is still what the strand wants while its write waits.
    fn wants(&self, frame: &Frame) -> bool {
        match (&frame.shown, &self.phase) {
            (Shown::Pad { .. }, Phase::Shared) => self.pad.at(Instant::now()) == frame.state,
            (Shown::Press | Shown::Release, Phase::Alone { .. }) => true,
            _ => false,
        }
    }

    fn sent(&mut self, frame: &Frame) {
        let now = Instant::now();
        match (&frame.shown, &mut self.phase) {
            (Shown::Pad { mark, read }, Phase::Shared) => self.pad.sent(*mark, *read, now),
            (Shown::Press, Phase::Alone { issued, .. }) => *issued = true,
            (Shown::Release, phase) => *phase = Phase::AwaitingObservation { ended: now },
            _ => {}
        }
    }
}

struct Frame {
    state: GamepadState,
    expires: Instant,
    observed: Arc<Observed>,
    shown: Shown,
}

enum Shown {
    Pad { mark: u64, read: Instant },
    Press,
    Release,
}

struct Stop {
    error: Option<String>,
    at: Instant,
}

struct Scope {
    deadline: Instant,
    output: Mutex<Output>,
    stop: Mutex<Option<Stop>>,
    interrupted: Box<dyn Fn() -> Option<&'static str> + Send + Sync>,
}

impl Scope {
    fn stop(&self, error: Option<String>) {
        lock(&self.stop).get_or_insert_with(|| Stop {
            error,
            at: Instant::now(),
        });
    }

    fn stopped(&self) -> bool {
        lock(&self.stop).is_some()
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
        let output = lock(&self.output);
        let error = self
            .interruption(now)
            .or_else(|| focus.failure())
            .or_else(|| output.validate(now).err());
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
    /// A picture a hold or pulse used, which steering may still act on.
    unsteered: Option<Arc<Observed>>,
}

/// Ends the session if its thread dies, so the strand can't run on unheard.
struct WorkerEnd(Arc<Scope>);

impl Drop for WorkerEnd {
    fn drop(&mut self) {
        self.0.stop(Some(
            "Controller output stopped unexpectedly: run the macro again".into(),
        ));
    }
}

impl Session {
    pub(super) fn start(
        backend: Arc<Mutex<dyn InputBackend>>,
        source: Arc<Source>,
        deadline: Instant,
        pad: Pad,
        observed: Arc<Observed>,
        check_focus: impl Fn() -> Result<(), String> + Send + 'static,
        interrupted: impl Fn() -> Option<&'static str> + Send + Sync + 'static,
    ) -> Result<Self, String> {
        observed.validate(Instant::now())?;
        RUNNING
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .map_err(|_| "The previous controller steering worker is still finishing")?;
        let slot = WorkerSlot;
        let focus = FocusGuard::arm(check_focus, deadline.min(observed.valid_until), || {
            interrupted().is_some()
        })?;
        let scope = Arc::new(Scope {
            deadline,
            output: Mutex::new(Output {
                observed: Arc::clone(&observed),
                pad,
                phase: Phase::Shared,
            }),
            stop: Mutex::new(None),
            interrupted: Box::new(interrupted),
        });
        let worker_scope = Arc::clone(&scope);
        let worker_source = Arc::clone(&source);
        let (reply, result) = mpsc::sync_channel(1);
        std::thread::Builder::new()
            .name("gamepad-steering".into())
            .spawn(move || {
                let _end = WorkerEnd(Arc::clone(&worker_scope));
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
            unsteered: Some(observed),
        })
    }

    /// Applies a hold or pulse. A fresh picture renews the session, and
    /// steering may still use it; without one the current picture must hold.
    pub(super) fn change(
        &mut self,
        fresh: Option<Arc<Observed>>,
        change: impl FnOnce(&mut Pad),
    ) -> Result<(), String> {
        if fresh.is_some() {
            self.unsteered.clone_from(&fresh);
        }
        self.apply(fresh, change)
    }

    /// Applies steering, which needs a picture of its own.
    pub(super) fn steer(
        &mut self,
        fresh: Option<Arc<Observed>>,
        change: impl FnOnce(&mut Pad, Instant),
    ) -> Result<(), String> {
        let observed = self.spend(fresh)?;
        let until = observed.valid_until;
        self.apply(Some(observed), |pad| change(pad, until))
    }

    fn spend(&mut self, fresh: Option<Arc<Observed>>) -> Result<Arc<Observed>, String> {
        let kept = self.unsteered.take();
        fresh.or(kept).ok_or_else(|| NO_OBSERVATION.into())
    }

    /// Steering used the picture, or a new Observe window made it too old.
    pub(super) fn forget_observation(&mut self) {
        self.unsteered = None;
    }

    fn apply(
        &self,
        fresh: Option<Arc<Observed>>,
        change: impl FnOnce(&mut Pad),
    ) -> Result<(), String> {
        let mut output = lock(&self.scope.output);
        let mut pad = output.pad.clone();
        change(&mut pad);
        // Letting go of what isn't held needs no picture.
        if fresh.is_none() && pad == output.pad {
            return Ok(());
        }
        let admitted = match &fresh {
            Some(observed) => self.admit(&output, observed),
            None => self.admit_current(&output),
        };
        if let Err(error) = admitted {
            self.scope.stop(Some(error.clone()));
            return Err(error);
        }
        if let Some(observed) = fresh {
            output.observed = observed;
            output.phase = Phase::Shared;
        }
        output.pad = pad;
        Ok(())
    }

    /// Lets go of everything, then gives the whole controller to `state`.
    pub(super) fn respond(
        &mut self,
        state: GamepadState,
        fresh: Option<Arc<Observed>>,
        duration: Duration,
    ) -> Result<(), String> {
        let observed = self.spend(fresh)?;
        {
            let mut output = lock(&self.scope.output);
            if !matches!(output.phase, Phase::Shared) {
                return Err("Observe the window and steer before responding to another cue".into());
            }
            self.admit(&output, &observed)?;
            let now = Instant::now();
            let until = observed
                .valid_until
                .min(now + duration)
                .min(self.scope.deadline);
            output.observed = observed;
            output.pad.clear();
            output.phase = Phase::Alone {
                state,
                until,
                issued: false,
            };
        }
        loop {
            if let Some(error) = self
                .failure()
                .or_else(|| self.scope.interruption(Instant::now()))
            {
                return Err(error);
            }
            if matches!(
                lock(&self.scope.output).phase,
                Phase::AwaitingObservation { .. }
            ) {
                return Ok(());
            }
            std::thread::sleep(POLL);
        }
    }

    fn admit_running(&self, output: &Output, now: Instant) -> Result<(), String> {
        if let Some(stop) = lock(&self.scope.stop).as_ref() {
            return Err(stop
                .error
                .clone()
                .unwrap_or_else(|| "Controller steering ended".into()));
        }
        if let Some(error) = self.scope.interruption(now) {
            return Err(error);
        }
        output.validate(now)
    }

    fn admit_current(&self, output: &Output) -> Result<(), String> {
        self.admit_running(output, Instant::now())?;
        if !matches!(output.phase, Phase::Shared) {
            return Err(NO_OBSERVATION.into());
        }
        Ok(())
    }

    fn admit(&self, output: &Output, observed: &Arc<Observed>) -> Result<(), String> {
        let now = Instant::now();
        self.admit_running(output, now)?;
        observed.validate(now)?;
        let next = observed.evidence.key;
        let previous = output.observed.evidence.key;
        if (next.source, next.generation) != (previous.source, previous.generation) {
            return Err("Observed window capture changed".into());
        }
        // A hold or pulse may have used this same picture before steering.
        if !Arc::ptr_eq(observed, &output.observed) && next.sequence <= previous.sequence {
            return Err("Observe the window again before sending a controller command".into());
        }
        if let Phase::AwaitingObservation { ended } = output.phase
            && observed.evidence.captured < ended
        {
            return Err(
                "Observe the window after the cue response ends before resuming steering".into(),
            );
        }
        Ok(())
    }

    pub(super) fn failure(&self) -> Option<String> {
        lock(&self.scope.stop).as_ref()?.error.clone()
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
        let frame = {
            let output = lock(&scope.output);
            if let Phase::Alone {
                until,
                issued: false,
                ..
            } = output.phase
                && now >= until
            {
                scope.stop(Some(
                    "Controller cue expired before native submission".into(),
                ));
                break;
            }
            output.next(now, tick, scope.deadline)
        };
        let frame = match frame {
            Ok(frame) => frame,
            Err(wait) => {
                std::thread::sleep(POLL.min(wait));
                continue;
            }
        };
        match lease.set_session_command(frame.state.clone(), frame.expires, || {
            lock(&scope.output).wants(&frame)
        }) {
            Ok(true) => lock(&scope.output).sent(&frame),
            Ok(false) => continue,
            Err(error) => {
                if !scope.check(focus) {
                    scope.stop(Some(error));
                }
                break;
            }
        }
        let key = frame.observed.evidence.key;
        tracing::debug!(
            macro_id = source.macro_id,
            lease = lease.generation(),
            source = key.source,
            generation = key.generation,
            frame = key.sequence,
            state = ?lease.state(),
            age_ms = frame.observed.evidence.captured.elapsed().as_secs_f64() * 1000.0,
            tick_late_ms = now.saturating_duration_since(tick).as_secs_f64() * 1000.0,
            "Controller steering write acknowledged"
        );
        // A pulse sent between ticks leaves the pace alone.
        if now < tick {
            continue;
        }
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
    let stop = lock(&scope.stop);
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
    lock(&scope.stop)
        .as_ref()
        .unwrap()
        .error
        .clone()
        .map_or(Ok(()), Err)
}

#[cfg(test)]
mod tests {
    use super::super::pad::Control;
    use super::*;
    use crate::detect::bounded::ObservationWorker;
    use crate::detect::{Query, Sort};
    use crate::input::gamepad::{GamepadButton, GamepadStick};
    use crate::input::virtual_gamepad::tests::{Fake, SERIAL};
    use crate::screen::{FrameSource, Image, Shot, set_frame_source};
    use std::io::{Read, Write};

    struct Window;
    impl FrameSource for Window {
        fn shot(&self) -> Result<Shot, String> {
            Ok(Shot {
                image: Image::new(8, 8),
                origin: (0.0, 0.0),
                scale: 1.0,
                captured: Instant::now(),
            })
        }
        fn focused(&self) -> Result<bool, String> {
            Ok(true)
        }
    }

    /// Answers one request with no detections.
    fn detector() -> String {
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_millis(30)))
                .unwrap();
            let mut request = [0; 4096];
            while stream.read(&mut request).is_ok_and(|read| read > 0) {}
            let _ = stream.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n[]");
        });
        url
    }

    #[test]
    fn a_crashed_strand_lets_go_of_holds_and_pending_pulses() {
        let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        set_frame_source(Some(Arc::new(Window)));
        let query = Query {
            pattern: "test window".into(),
            by: crate::window::MatchBy::Title,
            detector: detector(),
            label: String::new(),
            min_score: 0.0,
            sort: Sort::Score,
            region: None,
        };
        let mut worker = ObservationWorker::for_latest_window(query).unwrap();
        let limit = Instant::now() + Duration::from_secs(1);
        worker.observe(limit, MAX_AGE, || false).unwrap();
        let (evidence, focus) = worker.take_window_evidence().unwrap();
        let observed = Arc::new(Observed::new(evidence));

        let mut pad = Pad::default();
        pad.steer(GamepadStick::Left, (0, 32767), observed.valid_until);
        pad.hold(Control::Trigger {
            left: true,
            amount: 1023,
        });
        pad.pulse(
            Control::Button(GamepadButton::North, true),
            true,
            Duration::from_secs(1),
        );
        let down = pad.at(Instant::now());
        let states = Arc::new(Mutex::new(Vec::new()));
        let backend = Fake {
            states: states.clone(),
            ..Fake::default()
        };
        let strand = std::thread::spawn({
            let states = states.clone();
            move || {
                let _session = Session::start(
                    Arc::new(Mutex::new(backend)),
                    Arc::new(Source::default()),
                    limit,
                    pad,
                    observed,
                    focus,
                    || None,
                )
                .unwrap();
                while states.lock().unwrap().is_empty() && Instant::now() < limit {
                    std::thread::sleep(Duration::from_millis(1));
                }
                panic!("the strand crashed");
            }
        });
        assert!(strand.join().is_err());
        set_frame_source(None);
        while RUNNING.load(Ordering::Acquire) {
            assert!(Instant::now() < limit, "the session outlived its strand");
            std::thread::sleep(Duration::from_millis(1));
        }
        let mut states = std::mem::take(&mut *states.lock().unwrap());
        states.dedup();
        assert_eq!(states, [down, GamepadState::default()]);
    }
}
