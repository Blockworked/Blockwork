use std::collections::HashSet;
use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};

use enigo::{Coordinate as EnigoCoordinate, Enigo, Mouse, Settings};
use evdev::{
    AbsoluteAxisCode, AttributeSet, EventType, InputEvent, KeyCode, PropType, RelativeAxisCode,
    uinput::VirtualDevice,
};
use tracing::warn;

use crate::input::types::{Axis, Direction, MacroButton, MacroKey};
use crate::macros::backend::{
    CaptureDecision, CaptureEvent, CaptureTimestamp, InputBackend, cursor_track, wayland_display,
};

use super::evdev_mapping::{
    char_to_evdev, evdev_button_from_code, evdev_key_to_macro_key, macro_button_to_evdev,
    macro_key_to_evdev,
};

static VIRTUAL_DEVICE: OnceLock<Mutex<VirtualDevice>> = OnceLock::new();
/// One libei connection per process, shared by absolute playback and the
/// pointer driver below, so the portal only asks once.
static LIBEI: OnceLock<Mutex<LibeiState>> = OnceLock::new();
static LIBEI_AVAILABLE: AtomicBool = AtomicBool::new(false);
/// Latched when a driven move fails, so a broken portal session degrades to
/// plain re-emitted motion instead of a frozen cursor.
static DRIVE_FAILED: AtomicBool = AtomicBool::new(false);

/// Keys the desktop currently sees down because their press was re-emitted.
static PASSED_DOWN: Mutex<Vec<u16>> = Mutex::new(Vec::new());

const MODIFIERS: [KeyCode; 8] = [
    KeyCode::KEY_LEFTCTRL,
    KeyCode::KEY_RIGHTCTRL,
    KeyCode::KEY_LEFTSHIFT,
    KeyCode::KEY_RIGHTSHIFT,
    KeyCode::KEY_LEFTALT,
    KeyCode::KEY_RIGHTALT,
    KeyCode::KEY_LEFTMETA,
    KeyCode::KEY_RIGHTMETA,
];

/// See `super::release_held_keys`. The physical release still gets
/// re-emitted later; the kernel drops a release for a key that isn't down.
pub(super) fn release_held_keys(keys: &[MacroKey]) {
    let extra: Vec<u16> = keys
        .iter()
        .filter_map(macro_key_to_evdev)
        .map(|(code, _)| code.0)
        .collect();
    let release = |c: &u16| MODIFIERS.iter().any(|m| m.0 == *c) || extra.contains(c);
    let held: Vec<u16> = match PASSED_DOWN.lock() {
        Ok(mut down) => {
            let held = down.iter().copied().filter(release).collect();
            down.retain(|c| !release(c));
            held
        }
        Err(_) => return,
    };
    for code in held {
        if let Err(e) = emit_key(KeyCode(code), false) {
            warn!("Failed to release held modifier {code}: {e}");
        }
    }
}

pub(super) fn libei_available() -> bool {
    LIBEI_AVAILABLE.load(Ordering::Relaxed)
}

fn syn_event() -> InputEvent {
    InputEvent::new(EventType::SYNCHRONIZATION.0, 0, 0)
}

fn get_or_init_virtual_device() -> Result<&'static Mutex<VirtualDevice>, io::Error> {
    if let Some(vd) = VIRTUAL_DEVICE.get() {
        return Ok(vd);
    }
    let vd = build_virtual_device()?;
    // Ignore error if another thread initialized it first.
    let _ = VIRTUAL_DEVICE.set(Mutex::new(vd));
    VIRTUAL_DEVICE
        .get()
        .ok_or_else(|| io::Error::other("virtual device init race"))
}

fn build_virtual_device() -> io::Result<VirtualDevice> {
    let mut keys = AttributeSet::<KeyCode>::new();
    for k in [
        KeyCode::KEY_A,
        KeyCode::KEY_B,
        KeyCode::KEY_C,
        KeyCode::KEY_D,
        KeyCode::KEY_E,
        KeyCode::KEY_F,
        KeyCode::KEY_G,
        KeyCode::KEY_H,
        KeyCode::KEY_I,
        KeyCode::KEY_J,
        KeyCode::KEY_K,
        KeyCode::KEY_L,
        KeyCode::KEY_M,
        KeyCode::KEY_N,
        KeyCode::KEY_O,
        KeyCode::KEY_P,
        KeyCode::KEY_Q,
        KeyCode::KEY_R,
        KeyCode::KEY_S,
        KeyCode::KEY_T,
        KeyCode::KEY_U,
        KeyCode::KEY_V,
        KeyCode::KEY_W,
        KeyCode::KEY_X,
        KeyCode::KEY_Y,
        KeyCode::KEY_Z,
        KeyCode::KEY_1,
        KeyCode::KEY_2,
        KeyCode::KEY_3,
        KeyCode::KEY_4,
        KeyCode::KEY_5,
        KeyCode::KEY_6,
        KeyCode::KEY_7,
        KeyCode::KEY_8,
        KeyCode::KEY_9,
        KeyCode::KEY_0,
        KeyCode::KEY_MINUS,
        KeyCode::KEY_EQUAL,
        KeyCode::KEY_LEFTBRACE,
        KeyCode::KEY_RIGHTBRACE,
        KeyCode::KEY_BACKSLASH,
        KeyCode::KEY_SEMICOLON,
        KeyCode::KEY_APOSTROPHE,
        KeyCode::KEY_GRAVE,
        KeyCode::KEY_COMMA,
        KeyCode::KEY_DOT,
        KeyCode::KEY_SLASH,
        KeyCode::KEY_ENTER,
        KeyCode::KEY_BACKSPACE,
        KeyCode::KEY_TAB,
        KeyCode::KEY_SPACE,
        KeyCode::KEY_ESC,
        KeyCode::KEY_DELETE,
        KeyCode::KEY_INSERT,
        KeyCode::KEY_HOME,
        KeyCode::KEY_END,
        KeyCode::KEY_PAGEUP,
        KeyCode::KEY_PAGEDOWN,
        KeyCode::KEY_UP,
        KeyCode::KEY_DOWN,
        KeyCode::KEY_LEFT,
        KeyCode::KEY_RIGHT,
        KeyCode::KEY_LEFTSHIFT,
        KeyCode::KEY_RIGHTSHIFT,
        KeyCode::KEY_LEFTCTRL,
        KeyCode::KEY_RIGHTCTRL,
        KeyCode::KEY_LEFTALT,
        KeyCode::KEY_RIGHTALT,
        KeyCode::KEY_LEFTMETA,
        KeyCode::KEY_RIGHTMETA,
        KeyCode::KEY_CAPSLOCK,
        KeyCode::KEY_NUMLOCK,
        KeyCode::KEY_SCROLLLOCK,
        KeyCode::KEY_PAUSE,
        KeyCode::KEY_SYSRQ,
        KeyCode::KEY_F1,
        KeyCode::KEY_F2,
        KeyCode::KEY_F3,
        KeyCode::KEY_F4,
        KeyCode::KEY_F5,
        KeyCode::KEY_F6,
        KeyCode::KEY_F7,
        KeyCode::KEY_F8,
        KeyCode::KEY_F9,
        KeyCode::KEY_F10,
        KeyCode::KEY_F11,
        KeyCode::KEY_F12,
        KeyCode::KEY_F13,
        KeyCode::KEY_F14,
        KeyCode::KEY_F15,
        KeyCode::KEY_F16,
        KeyCode::KEY_F17,
        KeyCode::KEY_F18,
        KeyCode::KEY_F19,
        KeyCode::KEY_F20,
        KeyCode::KEY_F21,
        KeyCode::KEY_F22,
        KeyCode::KEY_F23,
        KeyCode::KEY_F24,
        // Tapped by remaps to keep a lone Meta release from opening a launcher.
        KeyCode::KEY_UNKNOWN,
        KeyCode::KEY_KP0,
        KeyCode::KEY_KP1,
        KeyCode::KEY_KP2,
        KeyCode::KEY_KP3,
        KeyCode::KEY_KP4,
        KeyCode::KEY_KP5,
        KeyCode::KEY_KP6,
        KeyCode::KEY_KP7,
        KeyCode::KEY_KP8,
        KeyCode::KEY_KP9,
        KeyCode::KEY_KPPLUS,
        KeyCode::KEY_KPMINUS,
        KeyCode::KEY_KPASTERISK,
        KeyCode::KEY_KPSLASH,
        KeyCode::KEY_KPDOT,
        KeyCode::KEY_KPENTER,
        KeyCode::KEY_VOLUMEDOWN,
        KeyCode::KEY_MUTE,
        KeyCode::KEY_VOLUMEUP,
        KeyCode::KEY_SELECT,
        KeyCode::BTN_LEFT,
        KeyCode::BTN_RIGHT,
        KeyCode::BTN_MIDDLE,
        KeyCode::BTN_BACK,
        KeyCode::BTN_FORWARD,
    ] {
        keys.insert(k);
    }

    let mut rel_axes = AttributeSet::<RelativeAxisCode>::new();
    for ax in [
        RelativeAxisCode::REL_X,
        RelativeAxisCode::REL_Y,
        RelativeAxisCode::REL_WHEEL,
        RelativeAxisCode::REL_HWHEEL,
    ] {
        rel_axes.insert(ax);
    }

    VirtualDevice::builder()?
        .name("macros-input")
        .with_keys(&keys)?
        .with_relative_axes(&rel_axes)?
        .build()
}

// ── Emission ──────────────────────────────────────────────────────────────────

fn emit_key(key: KeyCode, pressed: bool) -> Result<(), String> {
    let vd = get_or_init_virtual_device().map_err(|e| e.to_string())?;
    let mut vd = vd.lock().unwrap();
    vd.emit(&[
        InputEvent::new(EventType::KEY.0, key.0, if pressed { 1 } else { 0 }),
        syn_event(),
    ])
    .map_err(|e| e.to_string())
}

fn emit_key_click(key: KeyCode, needs_shift: bool) -> Result<(), String> {
    let vd = get_or_init_virtual_device().map_err(|e| e.to_string())?;
    let mut vd = vd.lock().unwrap();
    let mut down = PASSED_DOWN.lock().unwrap();
    let events = key_click_events(key, needs_shift, down.contains(&key.0));
    vd.emit(&events).map_err(|e| e.to_string())?;
    down.retain(|code| *code != key.0);
    Ok(())
}

/// A button press and release in one evdev frame leaves libinput's button
/// mask unchanged, so the click is lost. Send them as two frames, held apart.
fn emit_button_click(button: KeyCode) -> Result<(), String> {
    let vd = get_or_init_virtual_device().map_err(|e| e.to_string())?;
    {
        let mut vd = vd.lock().unwrap();
        let held = PASSED_DOWN.lock().unwrap().contains(&button.0);
        vd.emit(&button_press_events(button, held))
            .map_err(|e| e.to_string())?;
    }
    std::thread::sleep(super::CLICK_HOLD);
    let mut vd = vd.lock().unwrap();
    vd.emit(&[InputEvent::new(EventType::KEY.0, button.0, 0), syn_event()])
        .map_err(|e| e.to_string())?;
    PASSED_DOWN.lock().unwrap().retain(|code| *code != button.0);
    Ok(())
}

/// The press half of a click, ending a physically held press first.
fn button_press_events(button: KeyCode, was_held: bool) -> Vec<InputEvent> {
    let mut events = Vec::with_capacity(4);
    if was_held {
        events.push(InputEvent::new(EventType::KEY.0, button.0, 0));
        events.push(syn_event());
    }
    events.push(InputEvent::new(EventType::KEY.0, button.0, 1));
    events.push(syn_event());
    events
}

fn key_click_events(key: KeyCode, needs_shift: bool, was_held: bool) -> Vec<InputEvent> {
    let mut events: Vec<InputEvent> = Vec::with_capacity(8);
    if was_held {
        // A second press of a held key is ignored by the input stack.
        // End the physical press before typing the same key again.
        events.push(InputEvent::new(EventType::KEY.0, key.0, 0));
        events.push(syn_event());
    }
    if needs_shift {
        events.push(InputEvent::new(
            EventType::KEY.0,
            KeyCode::KEY_LEFTSHIFT.0,
            1,
        ));
    }
    events.push(InputEvent::new(EventType::KEY.0, key.0, 1));
    events.push(InputEvent::new(EventType::KEY.0, key.0, 0));
    if needs_shift {
        events.push(InputEvent::new(
            EventType::KEY.0,
            KeyCode::KEY_LEFTSHIFT.0,
            0,
        ));
    }
    events.push(syn_event());
    events
}

pub struct EvdevBackend {
    /// Names of the keys and buttons this backend pressed and hasn't released,
    /// so a stuck input is visible instead of guessed at.
    held_keys: Vec<String>,
    held_buttons: Vec<String>,
}

impl Default for EvdevBackend {
    fn default() -> Self {
        EvdevBackend {
            held_keys: Vec::new(),
            held_buttons: Vec::new(),
        }
    }
}

impl EvdevBackend {
    fn note_key(&mut self, key: &MacroKey, held: bool) {
        let name = crate::input::key_names::key_name(key);
        self.held_keys.retain(|k| *k != name);
        if held {
            self.held_keys.push(name);
        }
    }

    fn note_button(&mut self, button: &MacroButton, held: bool) {
        let name = format!("{button:?}");
        self.held_buttons.retain(|b| *b != name);
        if held {
            self.held_buttons.push(name);
        }
    }
}

impl EvdevBackend {
    pub fn new() -> Result<Self, io::Error> {
        get_or_init_virtual_device()?;
        Ok(Self::default())
    }
}

fn libei() -> &'static Mutex<LibeiState> {
    LIBEI.get_or_init(|| Mutex::new(LibeiState::Unrequested))
}

/// Moves the cursor through libei and pins the tracked position to it, the
/// one moment Wayland knows it exactly.
fn move_mouse_abs_libei(x: i32, y: i32) -> Result<(), String> {
    let mut state = libei().lock().map_err(|err| err.to_string())?;
    ensure_libei(&mut state)?
        .move_mouse(x, y, EnigoCoordinate::Abs)
        .map_err(|err| err.to_string())?;
    cursor_track::set_exact(f64::from(x), f64::from(y));
    Ok(())
}

fn click_mouse_abs_portal(
    mouse: &mut impl Mouse,
    x: i32,
    y: i32,
    button: MacroButton,
) -> Result<(), String> {
    let button = match button {
        MacroButton::Left => enigo::Button::Left,
        MacroButton::Right => enigo::Button::Right,
        MacroButton::Middle => enigo::Button::Middle,
        MacroButton::Back => enigo::Button::Back,
        MacroButton::Forward => enigo::Button::Forward,
        MacroButton::ScrollUp => enigo::Button::ScrollUp,
        MacroButton::ScrollDown => enigo::Button::ScrollDown,
        MacroButton::ScrollLeft => enigo::Button::ScrollLeft,
        MacroButton::ScrollRight => enigo::Button::ScrollRight,
        MacroButton::Other(code) => {
            return Err(format!("no portal mapping for mouse button {code}"));
        }
    };
    mouse
        .move_mouse(x, y, EnigoCoordinate::Abs)
        .map_err(|err| err.to_string())?;
    cursor_track::set_exact(f64::from(x), f64::from(y));
    if matches!(
        button,
        enigo::Button::ScrollUp
            | enigo::Button::ScrollDown
            | enigo::Button::ScrollLeft
            | enigo::Button::ScrollRight
    ) {
        return mouse
            .button(button, enigo::Direction::Click)
            .map_err(|err| err.to_string());
    }
    mouse
        .button(button, enigo::Direction::Press)
        .map_err(|err| err.to_string())?;
    std::thread::sleep(super::CLICK_HOLD);
    mouse
        .button(button, enigo::Direction::Release)
        .map_err(|err| err.to_string())
}

/// Opens the libei connection (and so the portal permission dialog) if it
/// hasn't been opened yet.
fn request_libei() -> Result<(), String> {
    let mut state = libei().lock().map_err(|err| err.to_string())?;
    ensure_libei(&mut state).map(|_| ())
}

fn ensure_libei(state: &mut LibeiState) -> Result<&mut Enigo, String> {
    if matches!(state, LibeiState::Unrequested) {
        *state = match create_libei() {
            Ok(libei) => {
                LIBEI_AVAILABLE.store(true, Ordering::Relaxed);
                LibeiState::Available(libei)
            }
            Err(err) => {
                warn!("libei is unavailable: {}", err);
                LIBEI_AVAILABLE.store(false, Ordering::Relaxed);
                LibeiState::Unavailable
            }
        };
    }
    match state {
        LibeiState::Available(libei) => Ok(libei),
        LibeiState::Unrequested | LibeiState::Unavailable => {
            Err("Absolute mouse movement isn't available.".to_string())
        }
    }
}

/// Pins the cursor to a known position so absolute recording starts from an
/// exact origin rather than an integrated guess. Returns where it landed.
pub(super) fn anchor_absolute_cursor() -> Option<(i32, i32)> {
    DRIVE_FAILED.store(false, Ordering::Relaxed);
    // Already exact, so don't jog the cursor. Still open libei: the driver
    // is about to need it.
    if cursor_track::is_exact()
        && request_libei().is_ok()
        && let Some((x, y)) = cursor_track::position()
    {
        return Some((round(x), round(y)));
    }
    let (x, y) = cursor_track::anchor_target()?;
    let (x, y) = (round(x), round(y));
    match move_mouse_abs_libei(x, y) {
        Ok(()) => Some((x, y)),
        Err(err) => {
            warn!("could not pin the cursor for absolute recording: {}", err);
            None
        }
    }
}

fn round(v: f64) -> i32 {
    v.round() as i32
}

/// Absolute recording drives the cursor through libei rather than re-emitting
/// raw deltas, so it records what it commanded. Targets coalesce: libei is
/// slower per update than a mouse reports.
#[derive(Default)]
struct PointerDrive {
    target: Mutex<Option<(i32, i32)>>,
    posted: Condvar,
}

fn pointer_drive() -> &'static PointerDrive {
    static DRIVE: OnceLock<PointerDrive> = OnceLock::new();
    static THREAD: OnceLock<()> = OnceLock::new();
    let drive = DRIVE.get_or_init(PointerDrive::default);
    THREAD.get_or_init(|| {
        std::thread::Builder::new()
            .name("libei-pointer".into())
            .spawn(move || drive_pointer(drive))
            .ok();
    });
    drive
}

fn drive_pointer(drive: &'static PointerDrive) {
    loop {
        let target = {
            let Ok(mut target) = drive.target.lock() else {
                return;
            };
            while target.is_none() {
                let Ok(next) = drive.posted.wait(target) else {
                    return;
                };
                target = next;
            }
            target.take()
        };
        let Some((x, y)) = target else { continue };
        if let Err(err) = move_mouse_abs_libei(x, y) {
            warn!("absolute recording could not move the cursor: {}", err);
            DRIVE_FAILED.store(true, Ordering::Relaxed);
        }
    }
}

/// Hands the cursor to the driver while absolute recording owns it. True
/// means the raw event was consumed and must not also be re-emitted.
fn drive_to(x: f64, y: f64) -> bool {
    if !driving() {
        return false;
    }
    let drive = pointer_drive();
    let Ok(mut target) = drive.target.lock() else {
        return false;
    };
    *target = Some((round(x), round(y)));
    drive.posted.notify_one();
    true
}

fn driving() -> bool {
    crate::recording::RECORDING_ACTIVE.load(Ordering::Relaxed)
        && crate::recording::RECORD_MOUSE_MOVEMENT.load(Ordering::Relaxed)
        && !crate::recording::RECORD_MOUSE_RELATIVE.load(Ordering::Relaxed)
        && !DRIVE_FAILED.load(Ordering::Relaxed)
        && libei_available()
        && wayland_display::is_wayland_session()
}

fn create_libei() -> Result<Enigo, String> {
    // The portal implementation lives outside this process and enigo's
    // libei setup currently unwraps a few portal replies. Treat a rejected
    // or unavailable portal as an input failure, never a daemon crash.
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        Enigo::new(&Settings::default())
    }))
    .map_err(|_| "Absolute mouse movement isn't available.".to_string())?
    .map_err(|err| err.to_string())
}

// One per backend, so the size doesn't matter.
#[allow(clippy::large_enum_variant)]
enum LibeiState {
    Unrequested,
    Available(Enigo),
    Unavailable,
}

impl InputBackend for EvdevBackend {
    fn gamepad_reset_handle(&self) -> Option<super::ResetHandle> {
        Some(Arc::new(crate::input::native_gamepad::reset))
    }
    fn touch_reset_handle(&self) -> Option<super::ResetHandle> {
        Some(Arc::new(crate::input::native_touch::cancel))
    }
    fn ensure_gamepad_support(&mut self) -> Result<(), String> {
        crate::input::native_gamepad::prepare()
    }
    fn gamepad_state(&mut self, state: &crate::input::gamepad::GamepadState) -> Result<(), String> {
        crate::input::native_gamepad::state(state)
    }
    fn gamepad_state_guarded(
        &mut self,
        state: &crate::input::gamepad::GamepadState,
        guard: &super::GamepadWriteGuard<'_>,
    ) -> Result<(), String> {
        crate::input::native_gamepad::state_guarded(state, guard)
    }
    fn reset_gamepad(&mut self) -> Result<(), String> {
        crate::input::native_gamepad::reset()
    }
    fn ensure_touch_support(&mut self) -> Result<(), String> {
        crate::input::native_touch::prepare()
    }
    fn touch_frame(
        &mut self,
        contacts: &[crate::input::touch::TouchContact],
    ) -> Result<(), String> {
        crate::input::native_touch::frame(contacts)
    }
    fn cancel_touch(&mut self) -> Result<(), String> {
        crate::input::native_touch::cancel()
    }
    fn key(&mut self, key: MacroKey, dir: Direction) -> Result<(), String> {
        let (evdev_key, needs_shift) =
            macro_key_to_evdev(&key).ok_or_else(|| format!("no evdev mapping for {:?}", key))?;
        match dir {
            Direction::Press => {
                if needs_shift {
                    emit_key(KeyCode::KEY_LEFTSHIFT, true)?;
                    self.note_key(&MacroKey::LShift, true);
                }
                self.note_key(&key, true);
                emit_key(evdev_key, true)
            }
            Direction::Release => {
                self.note_key(&key, false);
                let r = emit_key(evdev_key, false);
                if needs_shift {
                    self.note_key(&MacroKey::LShift, false);
                    emit_key(KeyCode::KEY_LEFTSHIFT, false)?;
                }
                r
            }
            Direction::Click => emit_key_click(evdev_key, needs_shift),
        }
    }

    fn raw_keycode(&mut self, keycode: u16, dir: Direction) -> Result<(), String> {
        let key = KeyCode(keycode);
        let name = format!("code:{keycode}");
        match dir {
            Direction::Press => {
                self.held_keys.retain(|k| *k != name);
                self.held_keys.push(name);
                emit_key(key, true)
            }
            Direction::Release => {
                self.held_keys.retain(|k| *k != name);
                emit_key(key, false)
            }
            Direction::Click => emit_key_click(key, false),
        }
    }

    fn held(&self) -> crate::macros::backend::HeldInput {
        crate::macros::backend::HeldInput {
            supported: true,
            keys: self.held_keys.clone(),
            buttons: self.held_buttons.clone(),
        }
    }

    fn button(&mut self, button: MacroButton, dir: Direction) -> Result<(), String> {
        // Scroll variants become REL_WHEEL / REL_HWHEEL
        let (rel_axis, amount): (Option<RelativeAxisCode>, i32) = match button {
            MacroButton::ScrollUp => (Some(RelativeAxisCode::REL_WHEEL), 1),
            MacroButton::ScrollDown => (Some(RelativeAxisCode::REL_WHEEL), -1),
            MacroButton::ScrollLeft => (Some(RelativeAxisCode::REL_HWHEEL), -1),
            MacroButton::ScrollRight => (Some(RelativeAxisCode::REL_HWHEEL), 1),
            _ => (None, 0),
        };
        if let Some(axis) = rel_axis {
            let vd = get_or_init_virtual_device().map_err(|e| e.to_string())?;
            let mut vd = vd.lock().unwrap();
            return vd
                .emit(&[
                    InputEvent::new(EventType::RELATIVE.0, axis.0, amount),
                    syn_event(),
                ])
                .map_err(|e| e.to_string());
        }

        let evdev_btn = macro_button_to_evdev(&button)
            .ok_or_else(|| format!("no evdev mapping for {:?}", button))?;
        match dir {
            Direction::Press => {
                self.note_button(&button, true);
                emit_key(evdev_btn, true)
            }
            Direction::Release => {
                self.note_button(&button, false);
                emit_key(evdev_btn, false)
            }
            Direction::Click => emit_button_click(evdev_btn),
        }
    }

    fn move_mouse_rel(&mut self, dx: i32, dy: i32) -> Result<(), String> {
        cursor_track::apply_device_delta(dx, dy);
        let vd = get_or_init_virtual_device().map_err(|e| e.to_string())?;
        let mut vd = vd.lock().unwrap();
        vd.emit(&[
            InputEvent::new(EventType::RELATIVE.0, RelativeAxisCode::REL_X.0, dx),
            InputEvent::new(EventType::RELATIVE.0, RelativeAxisCode::REL_Y.0, dy),
            syn_event(),
        ])
        .map_err(|e| e.to_string())
    }

    fn move_mouse_abs(&mut self, x: i32, y: i32) -> Result<(), String> {
        if let Err(err) = move_mouse_abs_libei(x, y) {
            if wayland_display::is_wayland_session() {
                return Err(format!("Absolute mouse movement failed: {err}"));
            }
            warn!(
                "libei is unavailable, falling back to relative motion: {}",
                err
            );
        } else {
            return Ok(());
        }

        // X11 only: a virtual uinput mouse has no absolute axis, so hitting an
        // exact pixel means querying the cursor and emitting the delta.
        let (cur_x, cur_y) = self.cursor_pos().unwrap_or((0, 0));
        let dx = x - cur_x;
        let dy = y - cur_y;
        self.move_mouse_rel(dx, dy)
    }

    fn click_mouse_abs(&mut self, x: i32, y: i32, button: MacroButton) -> Result<(), String> {
        if !wayland_display::is_wayland_session() {
            self.move_mouse_abs(x, y)?;
            return self.button(button, Direction::Click);
        }

        // Use one portal connection so the click cannot overtake the move.
        let mut state = libei().lock().map_err(|err| err.to_string())?;
        click_mouse_abs_portal(ensure_libei(&mut state)?, x, y, button)
    }

    fn scroll(&mut self, amount: i32, axis: Axis) -> Result<(), String> {
        let (rel, val) = match axis {
            Axis::Vertical => (RelativeAxisCode::REL_WHEEL, amount),
            Axis::Horizontal => (RelativeAxisCode::REL_HWHEEL, amount),
        };
        let vd = get_or_init_virtual_device().map_err(|e| e.to_string())?;
        let mut vd = vd.lock().unwrap();
        vd.emit(&[
            InputEvent::new(EventType::RELATIVE.0, rel.0, val),
            syn_event(),
        ])
        .map_err(|e| e.to_string())
    }

    fn text(&mut self, s: &str) -> Result<(), String> {
        super::type_chars(s, |c| {
            match char_to_evdev(c) {
                Some((key, needs_shift)) => emit_key_click(key, needs_shift)?,
                None => warn!("no evdev mapping for char {:?}, skipping", c),
            }
            Ok(())
        })
    }

    fn cursor_pos(&self) -> Option<(i32, i32)> {
        cursor_track::current()
    }

    fn anchor_cursor(&mut self) -> Option<(i32, i32)> {
        if wayland_display::is_wayland_session() {
            return anchor_absolute_cursor().or_else(|| self.cursor_pos());
        }
        self.cursor_pos()
    }

    fn ensure_absolute_mouse_support(&mut self) -> Result<(), String> {
        request_libei()
    }
}

// ── Capture ───────────────────────────────────────────────────────────────────

enum DeviceMsg {
    KeyPress {
        key: KeyCode,
        raw: InputEvent,
    },
    KeyRelease {
        key: KeyCode,
        raw: InputEvent,
    },
    ButtonPress {
        key: KeyCode,
        raw: InputEvent,
    },
    ButtonRelease {
        key: KeyCode,
        raw: InputEvent,
    },
    MouseMove {
        dx: i32,
        dy: i32,
        raw_x: Option<InputEvent>,
        raw_y: Option<InputEvent>,
    },
    Scroll {
        v: i32,
        h: i32,
        raw_v: Option<InputEvent>,
        raw_h: Option<InputEvent>,
    },
    OtherBatch(Vec<InputEvent>),
    /// Single-finger drag distance on a touchpad, read non-exclusively (see
    /// `spawn_touchpad_reader`) - there's no raw event to suppress or
    /// re-emit here, the physical device was never grabbed.
    TouchpadMove {
        dx: i32,
        dy: i32,
        ts: std::time::SystemTime,
    },
    TouchpadButtonPress {
        ts: std::time::SystemTime,
    },
    TouchpadButtonRelease {
        ts: std::time::SystemTime,
    },
}

pub(super) fn start_capture_thread(
    mut callback: Box<
        dyn FnMut(CaptureEvent, CaptureTimestamp) -> CaptureDecision + Send + 'static,
    >,
) {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        let vd = match get_or_init_virtual_device() {
            Ok(vd) => vd,
            Err(e) => {
                warn!("Cannot start evdev capture (no virtual device): {}", e);
                crate::recording::set_grab_failed(true);
                return;
            }
        };

        let (tx, rx) = std::sync::mpsc::sync_channel::<DeviceMsg>(256);

        // Touchpads/tablets (ABS_X without REL_X, or the BUTTONPAD property)
        // are never exclusively grabbed: our virtual device only declares
        // relative axes, so we have nothing capable of re-emitting a
        // touchpad's real ABS/multitouch protocol, and grabbing without
        // re-emitting it would just make the touchpad stop working
        // entirely. Instead they're read non-exclusively below, purely to
        // observe single-finger drags and clicks for recording/hotkeys -
        // the same non-exclusive approach the Wine bridge already uses for
        // its own reasons (see its module doc comment).
        let is_touchpad = |device: &evdev::Device| -> bool {
            let is_buttonpad = device.properties().contains(PropType::BUTTONPAD);
            let has_abs = device
                .supported_absolute_axes()
                .map(|s| s.contains(AbsoluteAxisCode::ABS_X))
                .unwrap_or(false);
            let has_rel = device
                .supported_relative_axes()
                .map(|s| s.contains(RelativeAxisCode::REL_X))
                .unwrap_or(false);
            is_buttonpad || (has_abs && !has_rel)
        };

        // Enumerate and grab exclusive (keyboard/mouse-like) devices. A device
        // with keys held is grabbed later: the release would never reach the
        // desktop, leaving the key stuck down.
        let mut grabbed: Vec<evdev::Device> = Vec::new();
        let mut deferred: Vec<evdev::Device> = Vec::new();
        for (path, mut device) in evdev::enumerate() {
            let name = device.name().unwrap_or("").to_owned();
            if name == "macros-input" || name.starts_with("Blockwork Virtual ") || is_touchpad(&device) {
                continue;
            }
            let has_keys = device
                .supported_keys()
                .map(|s| s.contains(KeyCode::KEY_A) || s.contains(KeyCode::BTN_LEFT))
                .unwrap_or(false);
            let has_rel = device
                .supported_relative_axes()
                .map(|s| s.contains(RelativeAxisCode::REL_X))
                .unwrap_or(false);
            if !has_keys && !has_rel {
                tracing::info!("evdev: skipping {:?} ({}) - no keys or relative motion", path, name);
                continue;
            }
            match try_grab(&mut device) {
                Ok(true) => {
                    tracing::info!("evdev: grabbed {:?} ({}) - keys={} rel={}", path, name, has_keys, has_rel);
                    grabbed.push(device);
                }
                Ok(false) => {
                    tracing::info!("evdev: {:?} ({}) has keys held, deferring grab", path, name);
                    deferred.push(device);
                }
                Err(e) => warn!("Failed to grab {:?} ({}): {}", path, name, e),
            }
        }

        // Enumerate touchpads separately, opened non-exclusively.
        let touchpads: Vec<_> = evdev::enumerate()
            .filter_map(|(path, device)| {
                let name = device.name().unwrap_or("").to_owned();
                if name == "macros-input" || name.starts_with("Blockwork Virtual ") || !is_touchpad(&device) {
                    return None;
                }
                tracing::info!("evdev: reading {:?} ({}) non-exclusively as a touchpad", path, name);
                Some(device)
            })
            .collect();

        if grabbed.is_empty() && deferred.is_empty() && touchpads.is_empty() {
            warn!("No input devices found; global hotkeys and recording unavailable.");
            crate::recording::set_grab_failed(true);
        } else if grabbed.is_empty() && deferred.is_empty() {
            warn!("No devices could be exclusively grabbed (only touchpads found); global hotkeys unavailable, but touchpad recording still works.");
            crate::recording::set_grab_failed(true);
        } else {
            crate::recording::set_grab_failed(false);
        }

        for device in touchpads {
            spawn_touchpad_reader(device, tx.clone());
        }

        for device in grabbed {
            spawn_reader(device, tx.clone());
        }

        for mut device in deferred {
            let tx = tx.clone();
            std::thread::Builder::new()
                .name("evdev-grab-wait".into())
                .spawn(move || {
                    loop {
                        match try_grab(&mut device) {
                            Ok(true) => break,
                            Ok(false) => std::thread::sleep(std::time::Duration::from_millis(20)),
                            Err(e) => {
                                warn!("Failed to grab deferred device: {}", e);
                                return;
                            }
                        }
                    }
                    crate::recording::set_grab_failed(false);
                    spawn_reader(device, tx);
                })
                .ok();
        }

        // Dispatch thread: single-threaded callback + re-emission.
        std::thread::Builder::new()
            .name("evdev-dispatch".into())
            .spawn(move || {
                crate::macros::priority::raise_current_thread_priority();
                let mut suppressed_keys: HashSet<u16> = HashSet::new();

                while let Ok(msg) = rx.recv() {
                    match msg {
                        DeviceMsg::KeyPress { key, raw } => {
                            let macro_key = match evdev_key_to_macro_key(key) {
                                Some(k) => k,
                                None => {
                                    reemit(vd, &[raw]);
                                    continue;
                                }
                            };
                            match callback(CaptureEvent::KeyPress(macro_key), CaptureTimestamp::Hardware(raw.timestamp())) {
                                CaptureDecision::Passthrough => {
                                    suppressed_keys.remove(&key.0);
                                    reemit(vd, &[raw]);
                                }
                                CaptureDecision::Suppress => {
                                    suppressed_keys.insert(key.0);
                                }
                            }
                        }
                        DeviceMsg::KeyRelease { key, raw } => {
                            let macro_key = match evdev_key_to_macro_key(key) {
                                Some(k) => k,
                                None => {
                                    reemit(vd, &[raw]);
                                    continue;
                                }
                            };
                            let was_suppressed = suppressed_keys.remove(&key.0);
                            match callback(CaptureEvent::KeyRelease(macro_key), CaptureTimestamp::Hardware(raw.timestamp())) {
                                CaptureDecision::Passthrough if !was_suppressed => {
                                    reemit(vd, &[raw]);
                                }
                                _ => {}
                            }
                        }
                        DeviceMsg::ButtonPress { key, raw } => {
                            let btn = match evdev_button_from_code(key.0) {
                                Some(b) => b,
                                None => {
                                    reemit(vd, &[raw]);
                                    continue;
                                }
                            };
                            match callback(CaptureEvent::ButtonPress(btn), CaptureTimestamp::Hardware(raw.timestamp())) {
                                CaptureDecision::Passthrough => reemit(vd, &[raw]),
                                CaptureDecision::Suppress => {}
                            }
                        }
                        DeviceMsg::ButtonRelease { key, raw } => {
                            let btn = match evdev_button_from_code(key.0) {
                                Some(b) => b,
                                None => {
                                    reemit(vd, &[raw]);
                                    continue;
                                }
                            };
                            match callback(CaptureEvent::ButtonRelease(btn), CaptureTimestamp::Hardware(raw.timestamp())) {
                                CaptureDecision::Passthrough => reemit(vd, &[raw]),
                                CaptureDecision::Suppress => {}
                            }
                        }
                        DeviceMsg::MouseMove { dx, dy, raw_x, raw_y } => {
                            let ts = CaptureTimestamp::Hardware(
                                raw_x.as_ref().or(raw_y.as_ref())
                                    .map(|e| e.timestamp())
                                    .unwrap_or_else(std::time::SystemTime::now),
                            );
                            // Absolute recording steers the cursor itself, so
                            // the raw motion is swallowed rather than re-emitted.
                            let driven = cursor_track::apply_device_delta(dx, dy)
                                .is_some_and(|(x, y)| drive_to(x, y));
                            match callback(CaptureEvent::MouseMoveRel(dx, dy), ts) {
                                CaptureDecision::Passthrough if !driven => {
                                    let mut events: Vec<InputEvent> = Vec::with_capacity(3);
                                    if let Some(e) = raw_x { events.push(e); }
                                    if let Some(e) = raw_y { events.push(e); }
                                    if !events.is_empty() {
                                        reemit(vd, &events);
                                    }
                                }
                                _ => {}
                            }
                        }
                        DeviceMsg::Scroll { v, h, raw_v, raw_h } => {
                            let ts = CaptureTimestamp::Hardware(
                                raw_v.as_ref().or(raw_h.as_ref())
                                    .map(|e| e.timestamp())
                                    .unwrap_or_else(std::time::SystemTime::now),
                            );
                            if v != 0 {
                                match callback(CaptureEvent::Scroll(0, v), ts) {
                                    CaptureDecision::Passthrough => {
                                        if let Some(e) = raw_v { reemit(vd, &[e]); }
                                    }
                                    CaptureDecision::Suppress => {}
                                }
                            }
                            if h != 0 {
                                match callback(CaptureEvent::Scroll(h, 0), ts) {
                                    CaptureDecision::Passthrough => {
                                        if let Some(e) = raw_h { reemit(vd, &[e]); }
                                    }
                                    CaptureDecision::Suppress => {}
                                }
                            }
                        }
                        DeviceMsg::OtherBatch(events) => {
                            reemit(vd, &events);
                        }
                        DeviceMsg::TouchpadMove { dx, dy, ts } => {
                            // Not grabbed, so the compositor moved the cursor
                            // already: track it, never drive it.
                            cursor_track::apply_device_delta(dx, dy);
                            // Never grabbed, so its real motion already
                            // reached the desktop untouched - nothing to
                            // suppress or re-emit, only observe.
                            let _ = callback(CaptureEvent::MouseMoveRel(dx, dy), CaptureTimestamp::Hardware(ts));
                        }
                        DeviceMsg::TouchpadButtonPress { ts } => {
                            let _ = callback(CaptureEvent::ButtonPress(MacroButton::Left), CaptureTimestamp::Hardware(ts));
                        }
                        DeviceMsg::TouchpadButtonRelease { ts } => {
                            let _ = callback(CaptureEvent::ButtonRelease(MacroButton::Left), CaptureTimestamp::Hardware(ts));
                        }
                    }
                }
            })
            .ok();
    });
}

fn spawn_reader(mut device: evdev::Device, tx: std::sync::mpsc::SyncSender<DeviceMsg>) {
    std::thread::Builder::new()
        .name("evdev-reader".into())
        .spawn(move || {
            crate::macros::priority::raise_current_thread_priority();
            let mut pending_dx = 0i32;
            let mut pending_dy = 0i32;
            let mut pending_wv = 0i32;
            let mut pending_wh = 0i32;
            let mut raw_x: Option<InputEvent> = None;
            let mut raw_y: Option<InputEvent> = None;
            let mut raw_wv: Option<InputEvent> = None;
            let mut raw_wh: Option<InputEvent> = None;
            let mut other_batch: Vec<InputEvent> = Vec::new();

            loop {
                let events = match device.fetch_events() {
                    Ok(e) => e,
                    Err(e) => {
                        warn!("evdev read error: {}", e);
                        break;
                    }
                };

                for event in events {
                    match event.event_type() {
                        EventType::KEY => {
                            if !other_batch.is_empty() {
                                let _ = tx
                                    .send(DeviceMsg::OtherBatch(std::mem::take(&mut other_batch)));
                            }
                            let key = KeyCode(event.code());
                            let value = event.value();
                            if value == 2 {
                                // Autorepeat: pass through silently
                                let _ = tx.send(DeviceMsg::OtherBatch(vec![event]));
                                continue;
                            }
                            let is_btn = key.0 >= 0x100; // BTN_MISC = 0x100
                            let pressed = value == 1;
                            let msg = if is_btn {
                                if pressed {
                                    DeviceMsg::ButtonPress { key, raw: event }
                                } else {
                                    DeviceMsg::ButtonRelease { key, raw: event }
                                }
                            } else if pressed {
                                DeviceMsg::KeyPress { key, raw: event }
                            } else {
                                DeviceMsg::KeyRelease { key, raw: event }
                            };
                            let _ = tx.send(msg);
                        }
                        EventType::RELATIVE => match RelativeAxisCode(event.code()) {
                            RelativeAxisCode::REL_X => {
                                pending_dx += event.value();
                                raw_x = Some(event);
                            }
                            RelativeAxisCode::REL_Y => {
                                pending_dy += event.value();
                                raw_y = Some(event);
                            }
                            RelativeAxisCode::REL_WHEEL => {
                                pending_wv += event.value();
                                raw_wv = Some(event);
                            }
                            RelativeAxisCode::REL_HWHEEL => {
                                pending_wh += event.value();
                                raw_wh = Some(event);
                            }
                            _ => other_batch.push(event),
                        },
                        EventType::SYNCHRONIZATION => {
                            if !other_batch.is_empty() {
                                let _ = tx
                                    .send(DeviceMsg::OtherBatch(std::mem::take(&mut other_batch)));
                            }
                            if pending_dx != 0 || pending_dy != 0 {
                                let _ = tx.send(DeviceMsg::MouseMove {
                                    dx: std::mem::replace(&mut pending_dx, 0),
                                    dy: std::mem::replace(&mut pending_dy, 0),
                                    raw_x: raw_x.take(),
                                    raw_y: raw_y.take(),
                                });
                            }
                            if pending_wv != 0 || pending_wh != 0 {
                                let _ = tx.send(DeviceMsg::Scroll {
                                    v: std::mem::replace(&mut pending_wv, 0),
                                    h: std::mem::replace(&mut pending_wh, 0),
                                    raw_v: raw_wv.take(),
                                    raw_h: raw_wh.take(),
                                });
                            }
                        }
                        _ => other_batch.push(event),
                    }
                }
            }
        })
        .ok();
}

/// Grabs the device only while no key/button is down. `Ok(false)` means keys
/// are held and nothing was grabbed.
fn try_grab(device: &mut evdev::Device) -> io::Result<bool> {
    let held = |d: &evdev::Device| {
        d.get_key_state()
            .map(|s| s.iter().next().is_some())
            .unwrap_or(false)
    };
    if held(device) {
        return Ok(false);
    }
    device.grab()?;
    // A key may have gone down between the check and the grab.
    if held(device) {
        device.ungrab()?;
        return Ok(false);
    }
    Ok(true)
}

/// Reads a touchpad non-exclusively (never `.grab()`ed - see the comment
/// where this is spawned) purely to observe single-finger drags and real
/// clicks for recording/hotkeys. Two-/three-finger gestures are ignored via
/// `BTN_TOOL_DOUBLETAP`/`BTN_TOOL_TRIPLETAP` so a scroll or swipe doesn't
/// get misread as a pointer drag.
fn spawn_touchpad_reader(mut device: evdev::Device, tx: std::sync::mpsc::SyncSender<DeviceMsg>) {
    // A touchscreen's contacts are recorded as touch paths when that's on;
    // its pointer motion would only duplicate them.
    let direct = device.properties().contains(PropType::DIRECT);
    std::thread::Builder::new()
        .name("evdev-touchpad-reader".into())
        .spawn(move || {
            crate::macros::priority::raise_current_thread_priority();
            let mut x: Option<i32> = None;
            let mut y: Option<i32> = None;
            let mut last_x: Option<i32> = None;
            let mut last_y: Option<i32> = None;
            let mut finger_down = false;
            let mut multi_finger = false;
            let mut btn_left_down = false;

            loop {
                let events = match device.fetch_events() {
                    Ok(e) => e,
                    Err(e) => {
                        warn!("evdev touchpad read error: {}", e);
                        break;
                    }
                };

                let skip = direct
                    && crate::recording::RECORD_TOUCH.load(std::sync::atomic::Ordering::Relaxed)
                    && crate::recording::RECORDING_ACTIVE
                        .load(std::sync::atomic::Ordering::Relaxed);
                for event in events {
                    if skip {
                        last_x = None;
                        last_y = None;
                        continue;
                    }
                    match event.event_type() {
                        EventType::ABSOLUTE => match AbsoluteAxisCode(event.code()) {
                            AbsoluteAxisCode::ABS_X => x = Some(event.value()),
                            AbsoluteAxisCode::ABS_Y => y = Some(event.value()),
                            _ => {}
                        },
                        EventType::KEY => match KeyCode(event.code()) {
                            KeyCode::BTN_TOOL_FINGER => {
                                finger_down = event.value() != 0;
                                if finger_down {
                                    // Fresh contact: no baseline yet, so the
                                    // next SYN just records a position
                                    // rather than a (likely huge, bogus)
                                    // delta from wherever the last touch let go.
                                    last_x = None;
                                    last_y = None;
                                }
                            }
                            KeyCode::BTN_TOOL_DOUBLETAP | KeyCode::BTN_TOOL_TRIPLETAP => {
                                multi_finger = event.value() != 0;
                            }
                            KeyCode::BTN_LEFT => {
                                let pressed = event.value() != 0;
                                if pressed != btn_left_down {
                                    btn_left_down = pressed;
                                    let ts = event.timestamp();
                                    let msg = if pressed {
                                        DeviceMsg::TouchpadButtonPress { ts }
                                    } else {
                                        DeviceMsg::TouchpadButtonRelease { ts }
                                    };
                                    let _ = tx.send(msg);
                                }
                            }
                            _ => {}
                        },
                        EventType::SYNCHRONIZATION => {
                            if finger_down
                                && !multi_finger
                                && let (Some(cx), Some(cy)) = (x, y)
                            {
                                if let (Some(lx), Some(ly)) = (last_x, last_y) {
                                    let (dx, dy) = (cx - lx, cy - ly);
                                    if dx != 0 || dy != 0 {
                                        let _ = tx.send(DeviceMsg::TouchpadMove {
                                            dx,
                                            dy,
                                            ts: event.timestamp(),
                                        });
                                    }
                                }
                                last_x = Some(cx);
                                last_y = Some(cy);
                            }
                        }
                        _ => {}
                    }
                }
            }
        })
        .ok();
}

fn reemit(vd: &'static Mutex<VirtualDevice>, events: &[InputEvent]) {
    if events.is_empty() {
        return;
    }
    let mut all: Vec<InputEvent> = Vec::with_capacity(events.len() + 1);
    all.extend_from_slice(events);
    all.push(syn_event());
    if let Ok(mut vd) = vd.lock() {
        if let Err(e) = vd.emit(&all) {
            warn!("evdev re-emit error: {}", e);
            return;
        }
        // Keep held state and emission ordered against playback's key taps.
        if let Ok(mut down) = PASSED_DOWN.lock() {
            for event in events.iter().filter(|e| e.event_type() == EventType::KEY) {
                match event.value() {
                    1 if !down.contains(&event.code()) => down.push(event.code()),
                    0 => down.retain(|c| *c != event.code()),
                    _ => {}
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct PortalMouse {
        events: Vec<&'static str>,
        fail_move: bool,
        fail_click: bool,
    }

    impl Mouse for PortalMouse {
        fn move_mouse(
            &mut self,
            x: i32,
            y: i32,
            coordinate: EnigoCoordinate,
        ) -> enigo::InputResult<()> {
            assert_eq!((x, y, coordinate), (120, 240, EnigoCoordinate::Abs));
            self.events.push("move");
            if self.fail_move {
                Err(enigo::InputError::Simulate("move failed"))
            } else {
                Ok(())
            }
        }
        fn button(
            &mut self,
            button: enigo::Button,
            direction: enigo::Direction,
        ) -> enigo::InputResult<()> {
            assert_eq!(button, enigo::Button::Right);
            self.events.push(match direction {
                enigo::Direction::Press => "press",
                enigo::Direction::Release => "release",
                enigo::Direction::Click => "click",
            });
            if self.fail_click {
                Err(enigo::InputError::Simulate("click failed"))
            } else {
                Ok(())
            }
        }
        fn scroll(&mut self, _: i32, _: enigo::Axis) -> enigo::InputResult<()> {
            unreachable!()
        }
        fn main_display(&self) -> enigo::InputResult<(i32, i32)> {
            unreachable!()
        }
        fn location(&self) -> enigo::InputResult<(i32, i32)> {
            unreachable!()
        }
    }

    #[test]
    fn image_click_uses_portal_after_absolute_move() {
        let mut mouse = PortalMouse::default();
        click_mouse_abs_portal(&mut mouse, 120, 240, MacroButton::Right).unwrap();
        assert_eq!(mouse.events, ["move", "press", "release"]);
    }

    #[test]
    fn image_click_stops_if_portal_move_fails() {
        let mut mouse = PortalMouse {
            fail_move: true,
            ..Default::default()
        };
        assert!(click_mouse_abs_portal(&mut mouse, 120, 240, MacroButton::Right).is_err());
        assert_eq!(mouse.events, ["move"]);
    }

    #[test]
    fn image_click_reports_portal_click_failure() {
        let mut mouse = PortalMouse {
            fail_click: true,
            ..Default::default()
        };
        let err = click_mouse_abs_portal(&mut mouse, 120, 240, MacroButton::Right).unwrap_err();
        assert!(err.contains("click failed"));
        assert_eq!(mouse.events, ["move", "press"]);
    }

    #[test]
    fn button_press_ends_its_frame_before_the_release() {
        // libinput diffs button state per frame, so press and release can't share one.
        let events = button_press_events(KeyCode::BTN_LEFT, false);
        assert_eq!(events.len(), 2);
        assert_eq!(events[0].value(), 1);
        assert_eq!(events[1].event_type(), EventType::SYNCHRONIZATION);
        let held = button_press_events(KeyCode::BTN_LEFT, true);
        let values: Vec<i32> = held
            .iter()
            .filter(|e| e.event_type() == EventType::KEY)
            .map(|e| e.value())
            .collect();
        assert_eq!(values, [0, 1]);
    }

    #[test]
    fn text_expansion_can_retype_its_held_trigger() {
        // Model the input stack: duplicate presses and stray releases do nothing.
        let mut held = HashSet::from([KeyCode::KEY_A.0]);
        let mut text = String::from("a");
        let events = key_click_events(KeyCode::KEY_BACKSPACE, false, false)
            .into_iter()
            .chain(key_click_events(KeyCode::KEY_A, false, true))
            .chain([InputEvent::new(EventType::KEY.0, KeyCode::KEY_A.0, 0)]);
        for event in events.filter(|e| e.event_type() == EventType::KEY) {
            match event.value() {
                1 if held.insert(event.code()) => {
                    if event.code() == KeyCode::KEY_BACKSPACE.0 {
                        text.pop();
                    } else if event.code() == KeyCode::KEY_A.0 {
                        text.push('a');
                    }
                }
                0 => {
                    held.remove(&event.code());
                }
                _ => {}
            }
        }
        assert_eq!(text, "a");
        assert!(held.is_empty());
    }

    #[test]
    fn ordinary_taps_do_not_add_a_release() {
        let events = key_click_events(KeyCode::KEY_A, false, false);
        let keys: Vec<_> = events
            .iter()
            .filter(|e| e.event_type() == EventType::KEY)
            .map(|e| (e.code(), e.value()))
            .collect();
        assert_eq!(keys, [(KeyCode::KEY_A.0, 1), (KeyCode::KEY_A.0, 0)]);
    }

    #[test]
    fn held_key_is_released_before_shifted_tap() {
        let events = key_click_events(KeyCode::KEY_A, true, true);
        assert_eq!(events[0].code(), KeyCode::KEY_A.0);
        assert_eq!(events[0].value(), 0);
        assert_eq!(events[1].event_type(), EventType::SYNCHRONIZATION);
        let keys: Vec<_> = events
            .iter()
            .filter(|e| e.event_type() == EventType::KEY)
            .map(|e| (e.code(), e.value()))
            .collect();
        assert_eq!(
            keys,
            [
                (KeyCode::KEY_A.0, 0),
                (KeyCode::KEY_LEFTSHIFT.0, 1),
                (KeyCode::KEY_A.0, 1),
                (KeyCode::KEY_A.0, 0),
                (KeyCode::KEY_LEFTSHIFT.0, 0),
            ]
        );
    }
}
