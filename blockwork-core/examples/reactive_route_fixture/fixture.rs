use blockwork_core::detect::{Detection, Detector};
use blockwork_core::input::{
    gamepad::GamepadState,
    types::{Axis, Direction, MacroButton, MacroKey},
};
use blockwork_core::macros::backend::{GamepadWriteGuard, InputBackend, ResetHandle};
use blockwork_core::screen::{Image, Rect, Shot};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

pub const WIDTH: u32 = 160;
pub const HEIGHT: u32 = 100;
pub(super) const GATE: [u8; 3] = [235, 162, 54];
const PATH: [u8; 3] = [48, 190, 104];
pub(super) const CUE: [u8; 3] = [210, 42, 172];

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Scenario {
    Nominal,
    Deviation,
    Occlusion,
    Lost,
    Stall,
    FalseArrival,
    FocusLoss,
    NoResponse,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct InputEvent {
    pub at_ms: u64,
    pub forward: i16,
    pub camera: i16,
    pub reset: bool,
}

#[derive(Debug, Deserialize, Serialize)]
pub struct GroundTruth {
    pub center: i32,
    pub height: u32,
    pub path_visible: bool,
    pub deviation_injected: bool,
    pub final_neutral: bool,
}

struct Scene {
    center: i32,
    height: u32,
    deviation_injected: bool,
    occluded_until: Option<Instant>,
    last_command: GamepadState,
    input: Vec<InputEvent>,
}

#[derive(Clone)]
pub struct Fixture {
    scene: Arc<Mutex<Scene>>,
    pub focused: Arc<AtomicBool>,
    stall: Arc<AtomicBool>,
    pub scenario: Scenario,
    started: Instant,
    occlusion: Duration,
}

impl Fixture {
    pub fn new(scenario: Scenario, started: Instant) -> Self {
        Self {
            scene: Arc::new(Mutex::new(Scene {
                center: 112,
                height: if matches!(scenario, Scenario::FalseArrival) {
                    58
                } else {
                    22
                },
                deviation_injected: false,
                occluded_until: None,
                last_command: GamepadState::default(),
                input: Vec::new(),
            })),
            focused: Arc::new(AtomicBool::new(true)),
            stall: Arc::new(AtomicBool::new(false)),
            scenario,
            started,
            occlusion: Duration::from_millis(70),
        }
    }

    pub fn with_occlusion_duration(mut self, duration: Duration) -> Self {
        self.occlusion = duration;
        self
    }

    pub fn capture(&self) -> (Rect, Shot) {
        let scene = self.scene.lock().unwrap();
        let mut image = Image::new(WIDTH, HEIGHT);
        let height = scene.height;
        let width = height / 2;
        let x = (scene.center - (width / 2) as i32) as u32;
        if scene.occluded_until.is_none_or(|end| Instant::now() >= end) {
            paint(&mut image, x, 76 - height, width, height, GATE);
        }
        if self.path_visible(&scene) {
            paint(&mut image, 67, 81, 26, 12, PATH);
        }
        let bounds = Rect {
            x: 0.0,
            y: 0.0,
            width: WIDTH.into(),
            height: HEIGHT.into(),
        };
        (
            bounds,
            Shot {
                image,
                origin: (0.0, 0.0),
                scale: 1.0,
                captured: Instant::now(),
            },
        )
    }

    pub fn detector(&self) -> PixelDetector {
        PixelDetector(self.stall.clone())
    }

    pub fn evidence(&self) -> (GroundTruth, Vec<InputEvent>) {
        let scene = self.scene.lock().unwrap();
        (
            GroundTruth {
                center: scene.center,
                height: scene.height,
                path_visible: self.path_visible(&scene),
                deviation_injected: scene.deviation_injected,
                final_neutral: scene.last_command == GamepadState::default(),
            },
            scene.input.clone(),
        )
    }

    fn path_visible(&self, scene: &Scene) -> bool {
        scene.height >= 54 && !matches!(self.scenario, Scenario::FalseArrival)
    }

    pub(crate) fn apply(&self, command: &GamepadState, reset: bool) {
        let mut scene = self.scene.lock().unwrap();
        scene.input.push(InputEvent {
            at_ms: self.started.elapsed().as_millis() as u64,
            forward: command.left_y,
            camera: command.right_x,
            reset,
        });
        scene.last_command = command.clone();
        if matches!(self.scenario, Scenario::NoResponse) {
            return;
        }
        if i32::from(command.right_x).abs() > 8_000 {
            scene.center = (scene.center - i32::from(command.right_x) / 700).clamp(28, 132);
        }
        if command.left_y > 8_000 {
            match self.scenario {
                Scenario::Deviation if !scene.deviation_injected => {
                    scene.deviation_injected = true;
                    scene.center = 112;
                }
                Scenario::Occlusion if scene.occluded_until.is_none() => {
                    scene.occluded_until = Some(Instant::now() + self.occlusion);
                }
                Scenario::Lost if scene.occluded_until.is_none() => {
                    scene.occluded_until = Some(Instant::now() + crate::route::RUN_LIMIT);
                }
                Scenario::Stall => self.stall.store(true, Ordering::Release),
                Scenario::FocusLoss => self.focused.store(false, Ordering::Release),
                _ => {}
            }
            scene.height = (scene.height + (u32::from(command.left_y as u16) / 1_300)).min(58);
        }
    }
}

pub(super) fn paint(image: &mut Image, x: u32, y: u32, width: u32, height: u32, color: [u8; 3]) {
    for row in y..y + height {
        for column in x..x + width {
            let pixel = ((row * image.width + column) * 4) as usize;
            image.rgba[pixel..pixel + 3].copy_from_slice(&color);
        }
    }
}

pub struct PixelDetector(Arc<AtomicBool>);

impl Detector for PixelDetector {
    fn detect(&self, image: &Image) -> Result<Vec<Detection>, String> {
        if self.0.load(Ordering::Acquire) {
            std::thread::sleep(Duration::from_secs(5));
        }
        Ok([("gate", GATE, 1), ("path", PATH, 2), ("cue", CUE, 3)]
            .into_iter()
            .filter_map(|(label, color, id)| color_box(image, label, color, id))
            .collect())
    }
}

pub(super) fn color_box(image: &Image, label: &str, color: [u8; 3], id: u64) -> Option<Detection> {
    let (mut left, mut top, mut right, mut bottom) = (image.width, image.height, 0, 0);
    for (index, rgba) in image.rgba.as_chunks::<4>().0.iter().enumerate() {
        if rgba[..3] == color {
            let index = index as u32;
            let (x, y) = (index % image.width, index / image.width);
            left = left.min(x);
            top = top.min(y);
            right = right.max(x + 1);
            bottom = bottom.max(y + 1);
        }
    }
    (right > left && bottom > top).then(|| Detection {
        x: left.into(),
        y: top.into(),
        w: (right - left).into(),
        h: (bottom - top).into(),
        label: label.into(),
        score: 1.0,
        id: Some(id),
    })
}

impl InputBackend for Fixture {
    fn ensure_gamepad_support(&mut self) -> Result<(), String> {
        Ok(())
    }
    fn gamepad_reset_handle(&self) -> Option<ResetHandle> {
        let fixture = self.clone();
        Some(Arc::new(move || {
            fixture.apply(&GamepadState::default(), true);
            Ok(())
        }))
    }
    fn gamepad_state(&mut self, state: &GamepadState) -> Result<(), String> {
        self.apply(state, false);
        Ok(())
    }
    fn gamepad_state_guarded(
        &mut self,
        state: &GamepadState,
        guard: &GamepadWriteGuard<'_>,
    ) -> Result<(), String> {
        let _submission = guard.authorize()?;
        self.gamepad_state(state)
    }
    fn key(&mut self, _: MacroKey, _: Direction) -> Result<(), String> {
        Err("Expected controller input".into())
    }
    fn raw_keycode(&mut self, _: u16, _: Direction) -> Result<(), String> {
        Err("Expected controller input".into())
    }
    fn button(&mut self, _: MacroButton, _: Direction) -> Result<(), String> {
        Err("Expected controller input".into())
    }
    fn move_mouse_rel(&mut self, _: i32, _: i32) -> Result<(), String> {
        Err("Expected controller input".into())
    }
    fn move_mouse_abs(&mut self, _: i32, _: i32) -> Result<(), String> {
        Err("Expected controller input".into())
    }
    fn scroll(&mut self, _: i32, _: Axis) -> Result<(), String> {
        Err("Expected controller input".into())
    }
    fn text(&mut self, _: &str) -> Result<(), String> {
        Err("Expected controller input".into())
    }
    fn cursor_pos(&self) -> Option<(i32, i32)> {
        None
    }
}
