use super::{Point, TICK_LIMIT};
use serde::Serialize;
use std::collections::VecDeque;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Landmark {
    Junction,
    Straight,
    UpperWest,
    UpperMiddle,
    UpperEast,
    Goal,
}

impl Landmark {
    pub(super) const ALL: [Self; 6] = [
        Self::Junction,
        Self::Straight,
        Self::UpperWest,
        Self::UpperMiddle,
        Self::UpperEast,
        Self::Goal,
    ];
}

use Landmark::*;

const EDGES: [(Landmark, Landmark); 6] = [
    (Junction, Straight),
    (Straight, Goal),
    (Junction, UpperWest),
    (UpperWest, UpperMiddle),
    (UpperMiddle, UpperEast),
    (UpperEast, Goal),
];
const GUARDED_EDGE: (Landmark, Landmark) = (Junction, Straight);
pub(super) const MAX_FRAME_AGE: u32 = 5;
pub(super) const LOSS_LIMIT: u32 = 18;
const LANDMARK_RADIUS: f64 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Strategy {
    GoalOnly,
    FixedRoute,
    Replan,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Outcome {
    Arrived,
    CueLost,
    ObservationExpired,
    Deadline,
}

#[derive(Clone, Copy)]
pub(super) struct Estimate {
    pub(super) captured: u32,
    pub(super) landmarks: [Option<Point>; Landmark::ALL.len()],
    pub(super) guarded_edge_closed: bool,
}

impl Estimate {
    fn locate(self, target: Landmark) -> Option<Point> {
        self.landmarks[target as usize]
    }
}

#[derive(Clone, Copy, Default)]
pub(super) struct Decision {
    pub(super) motion: Point,
    pub(super) stopped: Option<Outcome>,
    pub(super) route_changed: bool,
}

impl Decision {
    fn stop(outcome: Outcome) -> Self {
        Self {
            stopped: Some(outcome),
            ..Self::default()
        }
    }
}

pub(super) struct Navigator {
    strategy: Strategy,
    anchor: Option<Landmark>,
    target: Landmark,
    latest: Option<Estimate>,
    unavailable_since: Option<u32>,
    guarded_edge_closed: bool,
}

impl Navigator {
    pub(super) fn new(strategy: Strategy) -> Self {
        Self {
            strategy,
            anchor: None,
            target: if strategy == Strategy::GoalOnly {
                Goal
            } else {
                Junction
            },
            latest: None,
            unavailable_since: None,
            guarded_edge_closed: false,
        }
    }

    pub(super) fn tick(&mut self, now: u32, incoming: Option<Estimate>) -> Decision {
        if now == TICK_LIMIT {
            return Decision::stop(Outcome::Deadline);
        }

        let mut route_changed = false;
        if let Some(frame) = incoming.filter(|frame| {
            frame.captured <= now
                && now - frame.captured <= MAX_FRAME_AGE
                && self
                    .latest
                    .is_none_or(|last| last.captured < frame.captured)
        }) {
            self.latest = Some(frame);
            if self.strategy == Strategy::Replan
                && frame.guarded_edge_closed
                && !self.guarded_edge_closed
            {
                self.guarded_edge_closed = true;
                if self.anchor == Some(Junction) && self.target == Straight {
                    // Reacquire the junction before committing to the detour.
                    self.target = Junction;
                    route_changed = true;
                }
            }
            // Only a newly accepted frame can confirm a waypoint.
            if frame
                .locate(self.target)
                .is_some_and(|offset| offset.length() <= LANDMARK_RADIUS)
            {
                if self.target == Goal {
                    return Decision::stop(Outcome::Arrived);
                }
                self.anchor = Some(self.target);
                self.target = next_landmark(self.target, self.guarded_edge_closed)
                    .expect("fixture graph has a route to the goal");
            }
        }

        let fresh = self
            .latest
            .filter(|frame| now - frame.captured <= MAX_FRAME_AGE);
        let Some(offset) = fresh.and_then(|frame| frame.locate(self.target)) else {
            let since = *self.unavailable_since.get_or_insert(now);
            if now - since >= LOSS_LIMIT {
                return Decision::stop(if fresh.is_some() {
                    Outcome::CueLost
                } else {
                    Outcome::ObservationExpired
                });
            }
            return Decision {
                route_changed,
                ..Decision::default()
            };
        };
        self.unavailable_since = None;
        Decision {
            motion: offset.scaled(1.0 / offset.length().max(5.0)),
            route_changed,
            ..Decision::default()
        }
    }
}

fn next_landmark(from: Landmark, guarded_edge_closed: bool) -> Option<Landmark> {
    let mut queue = VecDeque::from([(from, None)]);
    let mut visited = [false; Landmark::ALL.len()];
    visited[from as usize] = true;
    while let Some((node, first)) = queue.pop_front() {
        if node == Goal {
            return first;
        }
        for (parent, child) in EDGES {
            if parent == node
                && !visited[child as usize]
                && !(guarded_edge_closed && (parent, child) == GUARDED_EDGE)
            {
                visited[child as usize] = true;
                queue.push_back((child, first.or(Some(child))));
            }
        }
    }
    None
}
