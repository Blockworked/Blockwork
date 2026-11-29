use blockwork_core::detect::bounded::{Observation, ObservationWorker, ObserveError};
use blockwork_core::input::{
    gamepad::GamepadState,
    virtual_gamepad::{Lease, NeutralStatus},
};
use blockwork_core::screen::latest::{FrameKey, LatestFrames};
use serde::Serialize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

pub const RUN_LIMIT: Duration = Duration::from_secs(4);
pub const OBSERVE_LIMIT: Duration = Duration::from_millis(220);
const FRAME_AGE: Duration = Duration::from_millis(85);
const COMMAND_TTL: Duration = Duration::from_millis(80);
const PULSE: Duration = Duration::from_millis(12);
const SETTLE: Duration = Duration::from_millis(8);
const RESET_WAIT: Duration = Duration::from_millis(100);
const RECOVERY_LIMIT: Duration = Duration::from_millis(400);
const CENTERED: f64 = 0.07;
const ARRIVAL_HEIGHT: f64 = 0.54;

pub struct Timing {
    pub run: Duration,
    pub observe: Duration,
    pub frame_age: Duration,
    pub command_ttl: Duration,
    pub pulse: Duration,
    pub settle: Duration,
}

pub const SIMULATED: Timing = Timing {
    run: RUN_LIMIT,
    observe: OBSERVE_LIMIT,
    frame_age: FRAME_AGE,
    command_ttl: COMMAND_TTL,
    pulse: PULSE,
    settle: SETTLE,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    Arrived,
    Recovered,
    Lost,
    NoProgress,
    UnconfirmedArrival,
    Timeout,
    FocusLost,
    InvalidSource,
    UnsafeInput,
    ResetFailed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Phase {
    Acquire,
    Align,
    Advance,
    Recover,
    Verify,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum Action {
    Wait,
    Camera { axis: i16 },
    Forward { axis: i16 },
    Settle,
    Arrive,
}

#[derive(Clone, Copy, Debug, Serialize)]
struct Target {
    id: u64,
    heading: f64,
    height: f64,
    confidence: f64,
}

#[derive(Clone, Copy)]
struct Sample {
    target: Option<Target>,
    clear_path: bool,
}

impl Sample {
    fn from(observation: &Observation) -> Self {
        let window = observation.capture.unwrap().geometry.window;
        let target = observation
            .frame
            .detections
            .iter()
            .find_map(|detection| {
                let id = detection.id?;
                if detection.label != "gate"
                    || detection.score < 0.7
                    || detection.x <= window.x
                    || detection.y <= window.y
                    || detection.x + detection.w >= window.x + window.width
                    || detection.y + detection.h >= window.y + window.height
                {
                    return None;
                }
                Some(Target {
                    id,
                    heading: (detection.center().0 - window.x) / window.width - 0.5,
                    height: detection.h / window.height,
                    confidence: detection.score,
                })
            })
            .filter(|target| (0.12..=0.75).contains(&target.height));
        let clear_path = observation.frame.detections.iter().any(|detection| {
            detection.label == "path"
                && detection.score >= 0.8
                && ((detection.center().0 - window.x) / window.width - 0.5).abs() <= CENTERED
                && (detection.y - window.y) / window.height > 0.75
        });
        Self { target, clear_path }
    }
}

struct Route {
    phase: Phase,
    previous: Option<Target>,
    track: Option<u64>,
    motion: Option<(Action, Target)>,
    stable: u8,
    misses: u8,
    recover_until: Option<Instant>,
    recover_pulses: u8,
    recovered: bool,
}

impl Route {
    fn new() -> Self {
        Self {
            phase: Phase::Acquire,
            previous: None,
            track: None,
            motion: None,
            stable: 0,
            misses: 0,
            recover_until: None,
            recover_pulses: 0,
            recovered: false,
        }
    }

    fn recover(&mut self, now: Instant) -> Result<(), Outcome> {
        if self.recover_until.is_some() || self.recovered {
            return Err(Outcome::NoProgress);
        }
        self.phase = Phase::Recover;
        self.recover_until = Some(now + RECOVERY_LIMIT);
        self.stable = 0;
        Ok(())
    }

    fn step(&mut self, sample: Sample, now: Instant) -> Result<Action, Outcome> {
        if self.recover_until.is_some_and(|end| now >= end) {
            return Err(Outcome::Lost);
        }
        let Some(target) = sample.target.filter(|target| {
            self.track.is_none_or(|id| id == target.id)
                && (self.track.is_some() || target.confidence >= 0.85)
        }) else {
            self.previous = None;
            self.motion = None;
            self.stable = 0;
            if self.phase == Phase::Verify {
                return Err(Outcome::UnconfirmedArrival);
            }
            if self.phase != Phase::Recover {
                self.recover(now)?;
            }
            return Ok(Action::Wait);
        };

        let static_view = self.previous.is_some_and(|previous| {
            previous.id == target.id
                && (previous.heading - target.heading).abs() < 0.02
                && (previous.height - target.height).abs() < 0.03
        });
        self.previous = Some(target);
        if let Some((action, before)) = self.motion.take() {
            let progressed = match action {
                Action::Camera { axis } => {
                    (before.heading - target.heading) * f64::from(axis.signum()) > 0.025
                }
                Action::Forward { .. } => target.height - before.height >= 0.02,
                _ => true,
            };
            if !progressed {
                if self.phase == Phase::Recover {
                    return Err(Outcome::NoProgress);
                }
                self.recover(now)?;
            }
        }
        let centered = target.heading.abs() <= CENTERED;
        let action = match self.phase {
            Phase::Acquire => {
                if static_view {
                    self.track = Some(target.id);
                    self.phase = Phase::Align;
                }
                Action::Wait
            }
            Phase::Align | Phase::Recover if !centered => {
                if self.phase == Phase::Recover {
                    self.recover_pulses += 1;
                    if self.recover_pulses > 3 {
                        return Err(Outcome::Lost);
                    }
                }
                self.stable = 0;
                Action::Camera {
                    axis: if target.heading > 0.0 {
                        12_000
                    } else {
                        -12_000
                    },
                }
            }
            Phase::Align | Phase::Recover => {
                if static_view {
                    if self.phase == Phase::Recover {
                        self.recovered = true;
                        self.recover_until = None;
                    }
                    self.track = Some(target.id);
                    self.phase = Phase::Advance;
                }
                Action::Wait
            }
            Phase::Advance if !centered => {
                self.recover(now)?;
                Action::Wait
            }
            Phase::Advance if target.height >= ARRIVAL_HEIGHT => {
                if sample.clear_path {
                    self.phase = Phase::Verify;
                    self.previous = None;
                    Action::Settle
                } else {
                    self.misses += 1;
                    if self.misses >= 3 {
                        return Err(Outcome::UnconfirmedArrival);
                    }
                    Action::Wait
                }
            }
            Phase::Advance => {
                self.misses = 0;
                Action::Forward {
                    axis: if target.height < 0.40 { 15_500 } else { 11_500 },
                }
            }
            Phase::Verify => {
                if !centered || target.height < ARRIVAL_HEIGHT || !sample.clear_path {
                    return Err(Outcome::UnconfirmedArrival);
                }
                self.stable = if static_view { self.stable + 1 } else { 1 };
                if self.stable >= 3 {
                    Action::Arrive
                } else {
                    Action::Wait
                }
            }
        };
        if matches!(action, Action::Camera { .. } | Action::Forward { .. }) {
            self.motion = Some((action, target));
        }
        Ok(action)
    }
}

#[derive(Debug, Serialize)]
pub struct Event {
    at_ms: u64,
    frame: u64,
    source: u64,
    source_generation: u64,
    frame_age_ms: u64,
    capture_ms: f64,
    detect_ms: f64,
    state_before: Phase,
    state_after: Phase,
    target: Option<Target>,
    clear_path: bool,
    action: Option<Action>,
    command_expires_at_ms: Option<u64>,
}

#[derive(Debug, Serialize)]
pub struct RouteRun {
    pub outcome: Outcome,
    pub reason_before_reset: Outcome,
    pub lease_generation: u64,
    pub terminal_at_ms: u64,
    pub neutral_acknowledged_at_ms: Option<u64>,
    pub events: Vec<Event>,
}

impl RouteRun {
    pub fn missing_frames(&self) -> usize {
        self.events
            .iter()
            .filter(|event| event.target.is_none())
            .count()
    }
}

fn ms(time: Instant, started: Instant) -> u64 {
    time.saturating_duration_since(started).as_millis() as u64
}

pub fn run(
    frames: &LatestFrames,
    worker: &mut ObservationWorker,
    lease: &mut Lease,
    focused: &AtomicBool,
    started: Instant,
    timing: &Timing,
) -> RouteRun {
    let mut route = Route::new();
    let mut events = Vec::new();
    let deadline = started + timing.run;
    let reason = (|| {
        loop {
            let observation = worker
                .observe(
                    deadline.min(Instant::now() + timing.observe),
                    timing.frame_age,
                    || !focused.load(Ordering::Acquire),
                )
                .map_err(|error| match error {
                    ObserveError::Deadline => Outcome::Timeout,
                    ObserveError::Cancelled => Outcome::FocusLost,
                    _ => Outcome::InvalidSource,
                })?;
            let sample = Sample::from(&observation);
            let frame = observation.capture.unwrap();
            let now = Instant::now();
            let before = route.phase;
            let step = route.step(sample, now);
            let expires = match step {
                Ok(Action::Camera { .. } | Action::Forward { .. }) => {
                    Some(deadline.min(now + timing.command_ttl))
                }
                _ => None,
            };
            events.push(Event {
                at_ms: ms(now, started),
                frame: frame.key.sequence,
                source: frame.key.source,
                source_generation: frame.key.generation,
                frame_age_ms: ms(now, observation.captured),
                capture_ms: observation.frame.capture_ms,
                detect_ms: observation.frame.detect_ms,
                state_before: before,
                state_after: route.phase,
                target: sample.target,
                clear_path: sample.clear_path,
                action: step.ok(),
                command_expires_at_ms: expires.map(|end| ms(end, started)),
            });
            match step? {
                Action::Wait => {}
                Action::Settle => {
                    lease
                        .set(GamepadState::default())
                        .map_err(|_| Outcome::UnsafeInput)?;
                    worker.set_capture_barrier(Instant::now() + timing.settle);
                }
                Action::Arrive => {
                    check_frame(
                        frames,
                        focused,
                        frame.key,
                        observation.captured,
                        deadline,
                        timing.frame_age,
                    )?;
                    return Ok(if route.recovered {
                        Outcome::Recovered
                    } else {
                        Outcome::Arrived
                    });
                }
                action => {
                    check_frame(
                        frames,
                        focused,
                        frame.key,
                        observation.captured,
                        deadline,
                        timing.frame_age,
                    )?;
                    let command = match action {
                        Action::Camera { axis } => GamepadState {
                            right_x: axis,
                            ..Default::default()
                        },
                        Action::Forward { axis } => GamepadState {
                            left_y: axis,
                            ..Default::default()
                        },
                        _ => unreachable!(),
                    };
                    lease
                        .set_until(command, expires.unwrap())
                        .map_err(|_| input_failure(focused))?;
                    let end = Instant::now() + timing.pulse;
                    while Instant::now() < end {
                        if !focused.load(Ordering::Acquire) {
                            return Err(Outcome::FocusLost);
                        }
                        std::thread::sleep(Duration::from_millis(1));
                    }
                    lease
                        .set(GamepadState::default())
                        .map_err(|_| input_failure(focused))?;
                    worker.set_capture_barrier(Instant::now() + timing.settle);
                }
            }
        }
    })()
    .unwrap_or_else(|error| error);
    let terminal = Instant::now();
    let mut status = lease.neutralize();
    while status == NeutralStatus::Pending && terminal.elapsed() < RESET_WAIT {
        std::thread::sleep(Duration::from_millis(1));
        status = lease.neutral_status();
    }
    let acknowledged = (status == NeutralStatus::Acknowledged).then(|| ms(Instant::now(), started));
    RouteRun {
        outcome: acknowledged.map_or(Outcome::ResetFailed, |_| reason),
        reason_before_reset: reason,
        lease_generation: lease.generation(),
        terminal_at_ms: ms(terminal, started),
        neutral_acknowledged_at_ms: acknowledged,
        events,
    }
}

fn input_failure(focused: &AtomicBool) -> Outcome {
    if focused.load(Ordering::Acquire) {
        Outcome::UnsafeInput
    } else {
        Outcome::FocusLost
    }
}

fn check_frame(
    frames: &LatestFrames,
    focused: &AtomicBool,
    key: FrameKey,
    captured: Instant,
    deadline: Instant,
    max_age: Duration,
) -> Result<(), Outcome> {
    if !focused.load(Ordering::Acquire) {
        return Err(Outcome::FocusLost);
    }
    if Instant::now() >= deadline {
        return Err(Outcome::Timeout);
    }
    if captured.elapsed() > max_age || frames.validate(key).is_err() {
        return Err(Outcome::InvalidSource);
    }
    Ok(())
}
