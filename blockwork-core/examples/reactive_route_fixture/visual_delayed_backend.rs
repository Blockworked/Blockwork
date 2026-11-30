//! Inject one slow in-flight call while retaining real native controller output.

use super::{GamepadState, native_gamepad, now_us};
use blockwork_core::input::types::{Axis, Direction, MacroButton, MacroKey};
use blockwork_core::macros::backend::{InputBackend, ResetHandle};
use serde::Serialize;
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Clone, Copy, Debug, Serialize)]
pub(super) struct WriteDelay {
    pub started_us: u64,
    pub released_us: u64,
    pub forward: i16,
    pub camera: i16,
}

pub(super) struct Backend {
    inject_at: u64,
    trace: Arc<Mutex<Option<WriteDelay>>>,
    last: GamepadState,
}

impl Backend {
    pub(super) fn new(inject_at: u64, trace: Arc<Mutex<Option<WriteDelay>>>) -> Self {
        Self {
            inject_at,
            trace,
            last: GamepadState::default(),
        }
    }
}

impl InputBackend for Backend {
    fn ensure_gamepad_support(&mut self) -> Result<(), String> {
        native_gamepad::prepare()
    }

    fn gamepad_reset_handle(&self) -> Option<ResetHandle> {
        Some(Arc::new(native_gamepad::reset))
    }

    fn gamepad_state(&mut self, state: &GamepadState) -> Result<(), String> {
        if now_us() >= self.inject_at && self.last != *state && state.left_y != 0 {
            self.inject_at = u64::MAX;
            let started_us = now_us();
            std::thread::sleep(Duration::from_millis(240));
            *self.trace.lock().unwrap() = Some(WriteDelay {
                started_us,
                released_us: now_us(),
                forward: state.left_y,
                camera: state.right_x,
            });
        }
        native_gamepad::state(state)?;
        self.last = state.clone();
        Ok(())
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
