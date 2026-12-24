//! Monitor window focus off the controller watchdog and input threads.

use blockstitch_core::execution::Deadline;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(20);
const MAX_AGE: Duration = Duration::from_millis(100);
static PROBE_RUNNING: AtomicBool = AtomicBool::new(false);

struct ProbeSlot;

impl Drop for ProbeSlot {
    fn drop(&mut self) {
        PROBE_RUNNING.store(false, Ordering::Release);
    }
}

#[derive(Clone)]
pub(crate) struct FocusState(Arc<Mutex<Sample>>);

enum Sample {
    Pending,
    Focused(Instant),
    Revoked(String),
}

impl FocusState {
    fn state(&self) -> std::sync::MutexGuard<'_, Sample> {
        self.0.lock().unwrap_or_else(|p| p.into_inner())
    }

    /// A stale reply revokes controller output even if the compositor call never returns.
    pub(crate) fn failure(&self) -> Option<String> {
        let mut sample = self.state();
        if matches!(&*sample, Sample::Focused(at) if at.elapsed() >= MAX_AGE) {
            *sample = Sample::Revoked("Observed window focus check went stale".into());
        }
        match &*sample {
            Sample::Revoked(error) => Some(error.clone()),
            _ => None,
        }
    }
}

pub(crate) struct FocusGuard {
    pub(crate) state: FocusState,
    stop: mpsc::Sender<()>,
}

impl FocusGuard {
    pub(crate) fn arm(
        check: impl Fn() -> Result<(), String> + Send + 'static,
        deadline: Instant,
        cancelled: impl Fn() -> bool,
    ) -> Result<Self, String> {
        let deadline = deadline.min(Instant::now() + MAX_AGE);
        let budget = Deadline::at(deadline);
        let admission_error = "Could not confirm observed window focus in time";
        budget
            .check(Instant::now(), cancelled())
            .map_err(|_| admission_error)?;
        PROBE_RUNNING
            .compare_exchange(false, true, Ordering::Acquire, Ordering::Relaxed)
            .map_err(|_| "The previous window focus check is still finishing")?;
        let slot = ProbeSlot;
        let state = FocusState(Arc::new(Mutex::new(Sample::Pending)));
        let worker_state = state.clone();
        let (stop, wake) = mpsc::channel();
        std::thread::Builder::new()
            .name("gamepad-focus".into())
            .spawn(move || {
                let _slot = slot;
                loop {
                    let started = Instant::now();
                    let result = check();
                    {
                        let mut previous = worker_state.state();
                        if matches!(*previous, Sample::Revoked(_)) {
                            break;
                        }
                        match result {
                            Ok(()) if started.elapsed() < MAX_AGE => {
                                *previous = Sample::Focused(started)
                            }
                            Ok(()) => {
                                *previous = Sample::Revoked(
                                    "Observed window focus check went stale".into(),
                                );
                                break;
                            }
                            Err(error) => {
                                *previous = Sample::Revoked(error);
                                break;
                            }
                        }
                    }
                    if !matches!(
                        wake.recv_timeout(POLL),
                        Err(mpsc::RecvTimeoutError::Timeout)
                    ) {
                        break;
                    }
                }
            })
            .map_err(|error| format!("Couldn't start window focus check: {error}"))?;
        let guard = Self { state, stop };
        loop {
            let now = Instant::now();
            budget
                .check(now, cancelled())
                .map_err(|_| admission_error)?;
            if let Some(error) = guard.state.failure() {
                return Err(error);
            }
            if matches!(*guard.state.state(), Sample::Focused(_)) {
                return Ok(guard);
            }
            std::thread::sleep(
                Duration::from_millis(5).min(deadline.saturating_duration_since(now)),
            );
        }
    }
}

impl Drop for FocusGuard {
    fn drop(&mut self) {
        let _ = self.stop.send(());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stalled_focus_probe_revokes_the_pulse_and_a_late_reply_cannot_restore_it() {
        // Controller sessions share the one probe.
        let _serial = crate::input::virtual_gamepad::tests::SERIAL
            .lock()
            .unwrap_or_else(|p| p.into_inner());
        let first = AtomicBool::new(true);
        let (release, blocked) = mpsc::channel();
        let guard = FocusGuard::arm(
            move || {
                if !first.swap(false, Ordering::AcqRel) {
                    let _ = blocked.recv_timeout(Duration::from_secs(1));
                }
                Ok(())
            },
            Instant::now() + Duration::from_secs(1),
            || false,
        )
        .unwrap();
        assert!(guard.state.failure().is_none());
        let deadline = Instant::now() + Duration::from_secs(1);
        let failure = loop {
            assert!(Instant::now() < deadline, "Focus evidence did not expire");
            if let Some(error) = guard.state.failure() {
                break error;
            }
            std::thread::sleep(Duration::from_millis(2));
        };
        assert_eq!(failure, "Observed window focus check went stale");
        let busy = FocusGuard::arm(|| Ok(()), Instant::now() + Duration::from_secs(1), || false);
        assert_eq!(
            busy.err().as_deref(),
            Some("The previous window focus check is still finishing")
        );
        release.send(()).unwrap();
        while PROBE_RUNNING.load(Ordering::Acquire) {
            assert!(Instant::now() < deadline, "Focus probe did not exit");
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(guard.state.failure().as_deref(), Some(failure.as_str()));
    }
}
