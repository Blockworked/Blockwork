use super::super::fixture::{color_box, paint};
use super::policy::{Estimate, Landmark};
use super::{Case, Hazard, Point};
use blockwork_core::input::gamepad::GamepadState;
use blockwork_core::screen::Image;
use serde::Serialize;

const SIZE: u32 = 113;
const CENTER: u32 = SIZE / 2;
const VISIBLE_RADIUS: f64 = 54.0;
const STEP_DISTANCE: f64 = 1.8;
const JUNCTION: Point = Point::new(0.0, 0.0);
const STRAIGHT: Point = Point::new(42.0, 0.0);
const UPPER_WEST: Point = Point::new(0.0, -35.0);
const UPPER_MIDDLE: Point = Point::new(42.0, -35.0);
const UPPER_EAST: Point = Point::new(84.0, -35.0);
const GOAL: Point = Point::new(84.0, 0.0);
const BARRIER_MARK: Point = Point::new(20.0, 0.0);
const BARRIER_COLOR: [u8; 3] = [237, 57, 57];
const COLORS: [[u8; 3]; Landmark::ALL.len()] = [
    [251, 200, 91],
    [108, 193, 255],
    [160, 95, 214],
    [232, 123, 176],
    [107, 225, 232],
    [96, 225, 105],
];

const OCCLUSION_START: u32 = 16;
const OCCLUSION_END: u32 = 31;
const CAMERA_TURN: u32 = 16;

pub(super) struct Scene {
    case: Case,
    position: Point,
    turn: f64,
    controller: GamepadState,
    pub(super) barrier_at: Option<u32>,
}

#[derive(Clone, Copy)]
pub(super) struct Effect {
    pub(super) position: Point,
    pub(super) active: bool,
    pub(super) moved: bool,
    pub(super) hit_barrier: bool,
    pub(super) left_corridor: bool,
}

impl Scene {
    pub(super) fn new(case: Case) -> Self {
        Self {
            case,
            position: case.start,
            turn: f64::from(case.angle).to_radians(),
            controller: GamepadState::default(),
            barrier_at: None,
        }
    }

    pub(super) fn update(&mut self, tick: u32) {
        if tick == CAMERA_TURN {
            self.turn += f64::from(self.case.camera_kick).to_radians();
        }
        if self.case.hazard == Hazard::Barrier
            && self.barrier_at.is_none()
            && self.position.x >= 7.0
        {
            self.barrier_at = Some(tick);
        }
    }

    pub(super) fn occluded(&self, tick: u32) -> bool {
        match self.case.hazard {
            Hazard::BriefLoss => (OCCLUSION_START..OCCLUSION_END).contains(&tick),
            Hazard::PersistentLoss => tick >= OCCLUSION_START,
            _ => false,
        }
    }

    pub(super) fn capture(&self, tick: u32) -> Image {
        let mut image = Image::new(SIZE, SIZE);
        if self.occluded(tick) {
            return image;
        }
        for (position, color) in [
            JUNCTION,
            STRAIGHT,
            UPPER_WEST,
            UPPER_MIDDLE,
            UPPER_EAST,
            GOAL,
        ]
        .into_iter()
        .zip(COLORS)
        {
            self.marker(&mut image, position, color);
        }
        if self.barrier_at.is_some() {
            self.marker(&mut image, BARRIER_MARK, BARRIER_COLOR);
        }
        image
    }

    fn marker(&self, image: &mut Image, position: Point, color: [u8; 3]) {
        let offset = (position - self.position).rotated(-self.turn);
        if offset.length() <= VISIBLE_RADIUS {
            let x = (offset.x.round() as i32 + CENTER as i32 - 2) as u32;
            let y = (offset.y.round() as i32 + CENTER as i32 - 2) as u32;
            paint(image, x, y, 5, 5, color);
        }
    }

    pub(super) fn neutral(&self) -> bool {
        self.controller == GamepadState::default()
    }

    pub(super) fn apply(&mut self, command: GamepadState) -> Effect {
        self.controller = command;
        let stick = Point::new(
            f64::from(self.controller.left_x),
            -f64::from(self.controller.left_y),
        );
        let active = stick.length() > 0.0;
        let requested = self.position + stick.rotated(self.turn).scaled(STEP_DISTANCE / 32767.0);
        let hit_barrier = self.barrier_at.is_some()
            && requested.x >= 15.0
            && requested.x <= 25.0
            && requested.y.abs() <= 11.0;
        let left_corridor = !is_walkable(requested);
        let moved = active && !hit_barrier && !left_corridor;
        if moved {
            self.position = requested;
        }
        Effect {
            position: self.position,
            active,
            moved,
            hit_barrier,
            left_corridor,
        }
    }
}

pub(super) fn extract(image: &Image, captured: u32) -> Estimate {
    let landmarks = COLORS.map(|color| {
        color_box(image, "landmark", color, 0).map(|hit| {
            Point::new(
                hit.x + (hit.w - 1.0) / 2.0 - f64::from(CENTER),
                hit.y + (hit.h - 1.0) / 2.0 - f64::from(CENTER),
            )
        })
    });
    Estimate {
        captured,
        landmarks,
        guarded_edge_closed: color_box(image, "closed edge", BARRIER_COLOR, 0).is_some(),
    }
}

fn is_walkable(point: Point) -> bool {
    // The physical corridor model and checkpoint scorer use world coordinates.
    let straight = (-32.0..=93.0).contains(&point.x) && point.y.abs() <= 11.0;
    let upper = (-11.0..=95.0).contains(&point.x) && (point.y + 35.0).abs() <= 11.0;
    let connector = (-35.0..=0.0).contains(&point.y)
        && (point.x.abs() <= 11.0 || (point.x - 84.0).abs() <= 11.0);
    straight || upper || connector
}

#[derive(Default, Serialize)]
pub(super) struct Checkpoints {
    pub(super) junction: Option<u32>,
    pub(super) direct: Option<u32>,
    pub(super) returned_to_junction: Option<u32>,
    pub(super) upper_west: Option<u32>,
    pub(super) upper_middle: Option<u32>,
    pub(super) upper_east: Option<u32>,
    pub(super) goal: Option<u32>,
}

impl Checkpoints {
    pub(super) fn score(&mut self, tick: u32, position: Point, blocked: bool) {
        let within = |mark| (position - mark).length() <= 5.0;
        if within(JUNCTION) {
            self.junction.get_or_insert(tick);
            if blocked {
                self.returned_to_junction.get_or_insert(tick);
            }
        }
        for (landmark, checkpoint) in [
            (STRAIGHT, &mut self.direct),
            (UPPER_WEST, &mut self.upper_west),
            (UPPER_MIDDLE, &mut self.upper_middle),
            (UPPER_EAST, &mut self.upper_east),
            (GOAL, &mut self.goal),
        ] {
            if within(landmark) {
                checkpoint.get_or_insert(tick);
            }
        }
    }
}
