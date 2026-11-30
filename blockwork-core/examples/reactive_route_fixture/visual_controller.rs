use super::{
    Clock, Failure, Lease, MAX_AGE, NeutralStatus, Output, Sample, TICK, now_us, observe, write,
};
use blockwork_core::detect::bounded::ObservationWorker;
use blockwork_core::screen::latest::LatestFrames;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::thread;
use std::time::{Duration, Instant};

pub(super) struct Context<'a> {
    pub frames: &'a LatestFrames,
    pub clock: &'a Clock,
    pub end: Instant,
    pub cancel_at: Option<Instant>,
    pub focus_lost: &'a (dyn Fn() -> bool + Sync),
}

impl Context<'_> {
    fn interrupted(&self) -> Option<&'static str> {
        if (self.focus_lost)() {
            Some("focus_lost")
        } else if self.cancel_at.is_some_and(|at| Instant::now() >= at) {
            Some("cancelled")
        } else {
            None
        }
    }
}

#[derive(Default)]
pub(super) struct Run {
    pub terminal: String,
    pub observations: Vec<Sample>,
    pub errors: Vec<Failure>,
    pub output: Vec<Output>,
    pub skipped_ticks: u64,
    pub stop_requested_us: u64,
    pub neutral_acknowledged_us: Option<u64>,
    pub neutral_reset_status: &'static str,
}

impl Run {
    fn fail(&mut self, reason: String) {
        self.errors.push(Failure {
            at_us: now_us(),
            reason,
        });
    }

    fn stop(&mut self, lease: Lease, terminal: &str) {
        self.terminal = terminal.into();
        self.stop_requested_us = now_us();
        let mut status = lease.neutralize();
        while status == NeutralStatus::Pending && now_us() - self.stop_requested_us < 100_000 {
            thread::sleep(Duration::from_millis(1));
            status = lease.neutral_status();
        }
        self.neutral_acknowledged_us = (status == NeutralStatus::Acknowledged).then(now_us);
        self.neutral_reset_status = match status {
            NeutralStatus::Active => "active",
            NeutralStatus::Pending => "pending",
            NeutralStatus::Acknowledged => "acknowledged",
            NeutralStatus::Faulted(error) => {
                self.fail(error);
                "faulted"
            }
        };
    }
}

pub(super) fn on_observation(
    mut lease: Lease,
    mut observer: ObservationWorker,
    context: &Context<'_>,
    interval: Duration,
) -> Run {
    let mut run = Run::default();
    let terminal = loop {
        if let Some(reason) = context.interrupted() {
            break reason;
        }
        if Instant::now() + interval >= context.end {
            break "completed";
        }
        match observe(&mut observer, context.end, context.clock, || {
            context.interrupted().is_some()
        }) {
            Ok(sample) => {
                let result = write(
                    &mut lease,
                    context.frames,
                    &sample,
                    context.clock,
                    context.end,
                    None,
                );
                run.observations.push(sample);
                match result {
                    Ok(event) => run.output.push(event),
                    Err(error) => {
                        run.fail(error.to_string());
                        break context.interrupted().unwrap_or("write_failed");
                    }
                }
            }
            Err(_) if Instant::now() >= context.end => break "completed",
            Err(error) => {
                run.fail(error);
                if !lease.is_active() || context.frames.latest(MAX_AGE).is_err() {
                    break context.interrupted().unwrap_or("source_unavailable");
                }
                thread::sleep(TICK);
            }
        }
    };
    run.stop(lease, terminal);
    run
}

pub(super) fn paced(
    mut lease: Lease,
    mut observer: ObservationWorker,
    context: &Context<'_>,
    hz: u64,
) -> Run {
    let period = Duration::from_nanos(1_000_000_000 / hz);
    let latest = Mutex::new(None::<Sample>);
    let stopped = AtomicBool::new(false);
    thread::scope(|scope| {
        let output = scope.spawn(|| {
            let mut run = Run::default();
            let mut tick = Instant::now();
            let terminal = loop {
                if let Some(reason) = context.interrupted() {
                    break reason;
                }
                if tick >= context.end || Instant::now() >= context.end {
                    break "completed";
                }
                let now = Instant::now();
                if now < tick {
                    thread::sleep((tick - now).min(TICK));
                    continue;
                }
                let lateness = now - tick;
                let skipped = (lateness.as_nanos() / period.as_nanos()) as u32;
                if skipped > 0 {
                    run.skipped_ticks += u64::from(skipped);
                    tick += period * skipped;
                }
                let sample = latest.lock().unwrap().clone();
                if let Some(sample) = sample {
                    if sample.captured.elapsed() >= MAX_AGE {
                        break "stale";
                    }
                    match write(
                        &mut lease,
                        context.frames,
                        &sample,
                        context.clock,
                        context.end,
                        Some((tick, period)),
                    ) {
                        Ok(event) => run.output.push(event),
                        Err(error) => {
                            run.fail(error.to_string());
                            break context.interrupted().unwrap_or("write_failed");
                        }
                    }
                }
                tick += period;
            };
            stopped.store(true, Ordering::Release);
            run.stop(lease, terminal);
            run
        });
        let mut observations = Vec::new();
        let mut errors = Vec::new();
        while !stopped.load(Ordering::Acquire) && Instant::now() < context.end {
            match observe(&mut observer, context.end, context.clock, || {
                stopped.load(Ordering::Acquire)
            }) {
                Ok(sample) => {
                    *latest.lock().unwrap() = Some(sample.clone());
                    observations.push(sample);
                }
                Err(reason) if !stopped.load(Ordering::Acquire) => {
                    errors.push(Failure {
                        at_us: now_us(),
                        reason,
                    });
                    thread::sleep(TICK);
                }
                Err(_) => break,
            }
        }
        let mut run = output.join().unwrap();
        errors.append(&mut run.errors);
        run.errors = errors;
        run.observations = observations;
        run
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::external::visual_benchmark::Axes;

    #[test]
    fn unknown_target_stops_forward_and_cue_overrides_heading_until_effect() {
        let mut sample = Sample {
            captured: Instant::now(),
            source: 1,
            generation: 1,
            sequence: 1,
            render_id: 1,
            capture_started_us: 0,
            capture_finished_us: 0,
            captured_us: 0,
            requested_us: 0,
            detector_started_us: 0,
            decision_us: 0,
            detector_ms: 0.0,
            target_x: Some(0.1),
            cue: false,
            effect: false,
        };
        assert_eq!(
            sample.axes(),
            Axes {
                forward: 16_000,
                camera: 4800
            }
        );
        sample.cue = true;
        assert!(sample.axes().camera < -15_000);
        sample.effect = true;
        assert_eq!(sample.axes().camera, 4800);
        sample.target_x = None;
        assert_eq!(sample.axes(), Axes::default());
    }
}
