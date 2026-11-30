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
            return Err("Controller observation expired".into());
        }
        Ok(())
    }
}

enum Selection {
    Steering(Arc<Command>),
    Response { cue: Arc<Command>, issued: bool },
    AwaitingObservation { cue: Arc<Command>, ended: Instant },
}

impl Selection {
    fn command(&self) -> &Arc<Command> {
        match self {
            Self::Steering(command) => command,
            Self::Response { cue, .. } | Self::AwaitingObservation { cue, .. } => cue,
        }
    }

    fn validate(&self, now: Instant) -> Result<(), String> {
        match self {
            Self::Steering(command) => command.validate(now),
            Self::Response { cue, .. } if now >= cue.valid_until + RESET_GRACE => {
                Err("Controller cue ended without neutral acknowledgement".into())
            }
            _ => self.command().evidence.validate(),
        }
    }
}

struct Stop {
    error: Option<String>,
    at: Instant,
}

struct Scope {
    deadline: Instant,
    selection: Mutex<Selection>,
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
        let selection = self.selection.lock().unwrap();
        let error = self
            .interruption(now)
            .or_else(|| focus.failure())
            .or_else(|| selection.validate(now).err());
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
            selection: Mutex::new(Selection::Steering(Arc::new(command))),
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
        let mut selection = self.scope.selection.lock().unwrap();
        let command = Command::new(state, evidence);
        let result = self.admit(&selection, &command);
        if let Err(error) = result {
            self.scope.stop(Some(error.clone()));
            return Err(error);
        }
        *selection = Selection::Steering(Arc::new(command));
        Ok(())
    }

    pub(super) fn respond(
        &self,
        state: GamepadState,
        evidence: WindowEvidence,
        duration: Duration,
    ) -> Result<(), String> {
        let cue = {
            let mut selection = self.scope.selection.lock().unwrap();
            if !matches!(*selection, Selection::Steering(_)) {
                return Err("Observe the window and steer before responding to another cue".into());
            }
            let mut cue = Command::new(state, evidence);
            cue.valid_until = cue
                .valid_until
                .min(Instant::now() + duration)
                .min(self.scope.deadline);
            self.admit(&selection, &cue)?;
            let cue = Arc::new(cue);
            *selection = Selection::Response {
                cue: Arc::clone(&cue),
                issued: false,
            };
            cue
        };
        loop {
            if let Some(error) = self
                .failure()
                .or_else(|| self.scope.interruption(Instant::now()))
            {
                return Err(error);
            }
            if matches!(
                &*self.scope.selection.lock().unwrap(),
                Selection::AwaitingObservation { cue: ended, .. } if Arc::ptr_eq(ended, &cue)
            ) {
                return Ok(());
            }
            std::thread::sleep(POLL);
        }
    }

    fn admit(&self, selection: &Selection, command: &Command) -> Result<(), String> {
        if let Some(stop) = self.scope.stop.lock().unwrap().as_ref() {
            return Err(stop
                .error
                .clone()
                .unwrap_or_else(|| "Controller steering ended".into()));
        }
        let now = Instant::now();
        if let Some(error) = self.scope.interruption(now) {
            return Err(error);
        }
        selection.validate(now)?;
        command.validate(now)?;
        let previous = selection.command();
        let next = command.evidence.key;
        let previous_key = previous.evidence.key;
        if (next.source, next.generation) != (previous_key.source, previous_key.generation) {
            return Err("Observed window capture changed".into());
        }
        if next.sequence <= previous_key.sequence {
            return Err("Observe the window again before sending a controller command".into());
        }
        if let Selection::AwaitingObservation { ended, .. } = selection
            && command.evidence.captured < *ended
        {
            return Err(
                "Observe the window after the cue response ends before resuming steering".into(),
            );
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
        let selected = {
            let selection = scope.selection.lock().unwrap();
            match &*selection {
                Selection::Steering(command) if now >= tick => Ok((Arc::clone(command), false)),
                Selection::Steering(_) => Err(tick - now),
                Selection::Response { cue, issued: false } if now >= cue.valid_until => {
                    scope.stop(Some(
                        "Controller cue expired before native submission".into(),
                    ));
                    break;
                }
                Selection::Response { cue, issued: false } => Ok((Arc::clone(cue), false)),
                Selection::Response { cue, issued: true } if now >= cue.valid_until => {
                    Ok((Arc::clone(cue), true))
                }
                Selection::Response { cue, .. } => Err(cue.valid_until - now),
                Selection::AwaitingObservation { .. } => Err(POLL),
            }
        };
        let (command, release) = match selected {
            Ok(output) => output,
            Err(wait) => {
                std::thread::sleep(POLL.min(wait));
                continue;
            }
        };
        let state = if release {
            GamepadState::default()
        } else {
            command.state.clone()
        };
        let expiry = if release {
            scope.deadline
        } else {
            command.valid_until
        };
        match lease.set_session_command(state, expiry, || {
            Arc::ptr_eq(&command, scope.selection.lock().unwrap().command())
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
        {
            let mut selection = scope.selection.lock().unwrap();
            if let Selection::Response { cue, issued } = &mut *selection
                && Arc::ptr_eq(&command, cue)
            {
                if release {
                    *selection = Selection::AwaitingObservation {
                        cue: Arc::clone(&command),
                        ended: Instant::now(),
                    };
                } else {
                    *issued = true;
                }
            }
        }
        let key = command.evidence.key;
        tracing::debug!(
            macro_id = source.macro_id,
            lease = lease.generation(),
            source = key.source,
            generation = key.generation,
            frame = key.sequence,
            state = ?lease.state(),
            age_ms = command.evidence.captured.elapsed().as_secs_f64() * 1000.0,
            tick_late_ms = now.saturating_duration_since(tick).as_secs_f64() * 1000.0,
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
