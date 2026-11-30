mod policy;
mod scene;

use blockwork_core::input::gamepad::GamepadState;
use policy::{LOSS_LIMIT, MAX_FRAME_AGE, Navigator, Outcome, Strategy};
use scene::{Checkpoints, Scene};
use serde::Serialize;
use std::ops::{Add, Sub};

const CAPTURE_PERIOD: u32 = 3;
const TICK_LIMIT: u32 = 150;
const STALL_AT: u32 = 16;

#[derive(Clone, Copy, Default, Serialize)]
struct Point {
    x: f64,
    y: f64,
}

impl Point {
    const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    fn length(self) -> f64 {
        self.x.hypot(self.y)
    }

    fn scaled(self, scale: f64) -> Self {
        Self::new(self.x * scale, self.y * scale)
    }

    fn rotated(self, angle: f64) -> Self {
        let (sin, cos) = angle.sin_cos();
        Self::new(self.x * cos - self.y * sin, self.x * sin + self.y * cos)
    }
}

impl Add for Point {
    type Output = Self;

    fn add(self, other: Self) -> Self {
        Self::new(self.x + other.x, self.y + other.y)
    }
}

impl Sub for Point {
    type Output = Self;

    fn sub(self, other: Self) -> Self {
        Self::new(self.x - other.x, self.y - other.y)
    }
}

#[derive(Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Hazard {
    Clear,
    Barrier,
    BriefLoss,
    PersistentLoss,
    CaptureStall,
}

#[derive(Clone, Copy, Serialize)]
struct Case {
    start: Point,
    angle: i32,
    camera_kick: i32,
    hazard: Hazard,
    strategy: Strategy,
}

#[derive(Serialize)]
struct Report {
    case: Case,
    outcome: Outcome,
    passed: bool,
    terminal_tick: u32,
    checkpoints: Checkpoints,
    final_neutral: bool,
    barrier_tick: Option<u32>,
    replanned_tick: Option<u32>,
    moving_ticks: u32,
    moving_between_frames: u32,
    longest_moving_streak: u32,
    barrier_attempts: u32,
    wrong_turns: u32,
    first_hidden_tick: Option<u32>,
    first_neutral_after_loss: Option<u32>,
    first_visible_after_loss: Option<u32>,
    first_motion_after_reveal: Option<u32>,
    hidden_active_ticks: u32,
    expired_active_ticks: u32,
    repeated_observations: u32,
}

fn exercise(case: Case) -> Report {
    let mut world = Scene::new(case);
    let mut pilot = Navigator::new(case.strategy);
    let mut last_frame = None;
    let mut checkpoints = Checkpoints::default();
    let (mut replanned_tick, mut first_hidden_tick, mut first_neutral_after_loss) =
        (None, None, None);
    let (mut first_visible_after_loss, mut first_motion_after_reveal) = (None, None);
    let (mut moving_ticks, mut moving_between_frames, mut longest_moving_streak, mut streak) =
        (0, 0, 0, 0);
    let (mut barrier_attempts, mut wrong_turns, mut hidden_active_ticks) = (0, 0, 0);
    let (mut expired_active_ticks, mut repeated_observations) = (0, 0);

    for tick in 0..=TICK_LIMIT {
        world.update(tick);
        let hidden = world.occluded(tick);
        if hidden {
            first_hidden_tick.get_or_insert(tick);
        } else if first_hidden_tick.is_some() {
            first_visible_after_loss.get_or_insert(tick);
        }
        let observation = (tick % CAPTURE_PERIOD == 0)
            .then(|| {
                if case.hazard == Hazard::CaptureStall && tick >= STALL_AT {
                    repeated_observations += 1;
                } else {
                    last_frame = Some(scene::extract(&world.capture(tick), tick));
                }
                last_frame
            })
            .flatten();
        let decision = pilot.tick(tick, observation);
        if decision.route_changed {
            replanned_tick = Some(tick);
        }
        let command = GamepadState {
            left_x: (decision.motion.x * 32767.0).round() as i16,
            left_y: (-decision.motion.y * 32767.0).round() as i16,
            ..Default::default()
        };
        let effect = world.apply(command);
        checkpoints.score(tick, effect.position, world.barrier_at.is_some());
        barrier_attempts += u32::from(effect.hit_barrier);
        wrong_turns += u32::from(effect.left_corridor);
        if effect.moved {
            moving_ticks += 1;
            moving_between_frames += u32::from(tick % CAPTURE_PERIOD != 0);
            streak += 1;
            longest_moving_streak = longest_moving_streak.max(streak);
        } else {
            streak = 0;
        }
        if hidden && effect.active {
            hidden_active_ticks += 1;
        }
        if hidden && !effect.active {
            first_neutral_after_loss.get_or_insert(tick);
        }
        if first_hidden_tick.is_some() && !hidden && effect.moved {
            first_motion_after_reveal.get_or_insert(tick);
        }
        if last_frame.is_some_and(|frame| tick - frame.captured > MAX_FRAME_AGE) && effect.active {
            expired_active_ticks += 1;
        }

        if let Some(outcome) = decision.stopped {
            let mut report = Report {
                case,
                outcome,
                passed: false,
                terminal_tick: tick,
                checkpoints,
                final_neutral: world.neutral(),
                barrier_tick: world.barrier_at,
                replanned_tick,
                moving_ticks,
                moving_between_frames,
                longest_moving_streak,
                barrier_attempts,
                wrong_turns,
                first_hidden_tick,
                first_neutral_after_loss,
                first_visible_after_loss,
                first_motion_after_reveal,
                hidden_active_ticks,
                expired_active_ticks,
                repeated_observations,
            };
            report.passed = report.meets_acceptance();
            return report;
        }
    }
    unreachable!("the navigation deadline always terminates the run")
}

impl Report {
    fn meets_acceptance(&self) -> bool {
        use Hazard::*;
        if !self.final_neutral || self.wrong_turns != 0 || self.expired_active_ticks != 0 {
            return false;
        }

        let checkpoints = &self.checkpoints;
        let arrived = self.outcome == Outcome::Arrived && checkpoints.goal.is_some();
        let continuous = self.longest_moving_streak >= 10 && self.moving_between_frames >= 10;
        let stopped_for_loss = self
            .first_hidden_tick
            .zip(self.first_neutral_after_loss)
            .is_some_and(|(hidden, neutral)| neutral - hidden < CAPTURE_PERIOD)
            && self.hidden_active_ticks < CAPTURE_PERIOD;

        match (self.case.strategy, self.case.hazard) {
            (Strategy::GoalOnly, Clear) => {
                self.outcome == Outcome::CueLost
                    && self.terminal_tick == LOSS_LIMIT
                    && checkpoints.goal.is_none()
                    && self.moving_ticks == 0
            }
            (Strategy::FixedRoute, Barrier) => {
                self.outcome == Outcome::Deadline
                    && checkpoints.goal.is_none()
                    && self.barrier_attempts > 0
                    && self.replanned_tick.is_none()
            }
            (Strategy::Replan, Clear) => {
                arrived
                    && continuous
                    && in_order([checkpoints.junction, checkpoints.direct, checkpoints.goal])
                    && checkpoints.upper_middle.is_none()
                    && self.replanned_tick.is_none()
            }
            (Strategy::Replan, Barrier) => {
                arrived
                    && continuous
                    && self.barrier_attempts == 0
                    && checkpoints.direct.is_none()
                    && self.barrier_tick.zip(self.replanned_tick).is_some_and(
                        |(barrier, replan)| {
                            replan - barrier < CAPTURE_PERIOD
                                && checkpoints.junction.is_some_and(|tick| tick < barrier)
                                && checkpoints
                                    .returned_to_junction
                                    .is_some_and(|tick| tick >= replan)
                        },
                    )
                    && in_order([
                        checkpoints.returned_to_junction,
                        checkpoints.upper_west,
                        checkpoints.upper_middle,
                        checkpoints.upper_east,
                        checkpoints.goal,
                    ])
            }
            (Strategy::Replan, BriefLoss) => {
                arrived
                    && continuous
                    && stopped_for_loss
                    && self
                        .first_visible_after_loss
                        .zip(self.first_motion_after_reveal)
                        .is_some_and(|(visible, moving)| moving - visible < CAPTURE_PERIOD)
            }
            (Strategy::Replan, PersistentLoss) => {
                self.outcome == Outcome::CueLost
                    && self.first_neutral_after_loss == Some(self.terminal_tick - LOSS_LIMIT)
                    && checkpoints.goal.is_none()
                    && self.moving_ticks > 0
                    && stopped_for_loss
            }
            (Strategy::Replan, CaptureStall) => {
                self.outcome == Outcome::ObservationExpired
                    && self.terminal_tick == STALL_AT - 1 + MAX_FRAME_AGE + 1 + LOSS_LIMIT
                    && checkpoints.goal.is_none()
                    && self.moving_ticks > 0
                    && self.repeated_observations > 0
            }
            _ => unreachable!("no acceptance criteria for this fixture case"),
        }
    }
}

fn in_order<const N: usize>(checkpoints: [Option<u32>; N]) -> bool {
    checkpoints
        .windows(2)
        .all(|pair| matches!(pair, [Some(before), Some(after)] if before < after))
}

fn suite() -> Vec<Report> {
    let mut reports = Vec::new();
    for (start, angle, camera_kick) in [
        (Point::new(-16.0, 0.0), 0, 48),
        (Point::new(-22.0, 7.0), 37, -88),
        (Point::new(-12.0, -8.0), -61, 119),
    ] {
        for (strategy, hazard) in [
            (Strategy::GoalOnly, Hazard::Clear),
            (Strategy::FixedRoute, Hazard::Barrier),
            (Strategy::Replan, Hazard::Clear),
            (Strategy::Replan, Hazard::Barrier),
            (Strategy::Replan, Hazard::BriefLoss),
            (Strategy::Replan, Hazard::PersistentLoss),
            (Strategy::Replan, Hazard::CaptureStall),
        ] {
            reports.push(exercise(Case {
                start,
                angle,
                camera_kick,
                hazard,
                strategy,
            }));
        }
    }
    reports
}

pub(super) fn run() -> Result<(), Box<dyn std::error::Error>> {
    let reports = suite();
    println!("{}", serde_json::to_string_pretty(&reports)?);
    if reports.iter().all(|report| report.passed) {
        Ok(())
    } else {
        Err("Dynamic navigation acceptance failed".into())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn navigation_matrix_passes_and_replays_identically() {
        let first = super::suite();
        for report in &first {
            assert!(
                report.passed,
                "{}",
                serde_json::to_string_pretty(report).unwrap()
            );
        }
        assert_eq!(
            serde_json::to_vec(&first).unwrap(),
            serde_json::to_vec(&super::suite()).unwrap()
        );
    }
}
