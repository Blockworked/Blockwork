use std::cell::RefCell;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use enigo::{Enigo, Keyboard, Mouse, Settings};
use tracing::{info, warn};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VIRTUAL_KEY, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_DELETE, VK_DOWN, VK_END,
    VK_ESCAPE, VK_F1, VK_F10, VK_F11, VK_F12, VK_F13, VK_F14, VK_F15, VK_F16, VK_F17, VK_F18,
    VK_F19, VK_F20, VK_F21, VK_F22, VK_F23, VK_F24, VK_HOME, VK_INSERT, VK_LCONTROL, VK_LEFT,
    VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_NEXT, VK_NUMLOCK, VK_NUMPAD0, VK_NUMPAD1, VK_NUMPAD2,
    VK_NUMPAD3, VK_NUMPAD4, VK_NUMPAD5, VK_NUMPAD6, VK_NUMPAD7, VK_NUMPAD8, VK_NUMPAD9, VK_PAUSE,
    VK_PRIOR, VK_RCONTROL, VK_RETURN, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SCROLL, VK_SHIFT,
    VK_SNAPSHOT, VK_SPACE, VK_TAB, VK_UP, VK_VOLUME_DOWN, VK_VOLUME_MUTE, VK_VOLUME_UP,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, EVENT_SYSTEM_DESKTOPSWITCH, GetForegroundWindow, IsIconic, IsWindow,
    IsWindowVisible, KBDLLHOOKSTRUCT, MSLLHOOKSTRUCT, SetForegroundWindow, SetWindowsHookExW,
    WH_KEYBOARD_LL, WH_MOUSE_LL, WINEVENT_OUTOFCONTEXT, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP,
    WM_MBUTTONDOWN, WM_MBUTTONUP, WM_MOUSEHWHEEL, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN,
    WM_RBUTTONUP, WM_SYSKEYDOWN, WM_XBUTTONDOWN, WM_XBUTTONUP,
};

use crate::input::types::{Axis, Direction, MacroButton, MacroKey};
use crate::macros::backend::{CaptureDecision, CaptureEvent, CaptureTimestamp, InputBackend};

// ── Globals ───────────────────────────────────────────────────────────────────

static CALLBACK: OnceLock<
    Mutex<Box<dyn FnMut(CaptureEvent, CaptureTimestamp) -> CaptureDecision + Send + 'static>>,
> = OnceLock::new();

/// State shared by the keyboard/mouse/desktop-switch hook procedures. Plain
/// thread-local `RefCell`, not `Mutex`/atomics: all three callbacks run only
/// on the `winapi-hook` thread that installed them, so there's no race to
/// guard against.
///
/// (`HOTKEY_FOREGROUND_HWND` below stays an atomic because a different
/// thread - macro playback - does read it.)
struct HookThreadState {
    /// VK codes currently held down, indexed directly (0..256) rather than
    /// hashed. Needed because `KBDLLHOOKSTRUCT` carries no repeat flag of its
    /// own - that's only synthesized later, downstream of where this hook runs.
    key_held: [bool; 256],
    /// VK codes whose key-down was swallowed, so the matching key-up is
    /// swallowed too rather than reaching the focused window unpaired.
    key_suppressed: [bool; 256],
    /// Last absolute cursor position, used to turn `WM_MOUSEMOVE`'s absolute
    /// coords into relative deltas. `None` until the first move (a sentinel
    /// value would overflow on the first subtraction).
    last_cursor: Option<(i32, i32)>,
    /// Wheel movement not yet reported, (horizontal, vertical), in
    /// `WHEEL_DELTA` (120) units per notch. Touchpads and free-spinning
    /// wheels send fractions of a notch, which add up here.
    wheel_rest: (i32, i32),
}

impl Default for HookThreadState {
    fn default() -> Self {
        Self {
            key_held: [false; 256],
            key_suppressed: [false; 256],
            last_cursor: None,
            wheel_rest: (0, 0),
        }
    }
}

/// Pixel `offset` of `size` as SendInput's 0-65535 absolute units. Windows
/// turns them back into pixels by truncating `units * size / 65536`, so
/// round up to land on the pixel itself.
fn normalize(offset: i32, size: i32) -> i32 {
    let offset = offset.clamp(0, size - 1) as i64;
    ((offset * 65536 + size as i64 - 1) / size as i64).min(65535) as i32
}

/// Whole notches in `rest + delta`, keeping the remainder in `rest`.
fn wheel_notches(rest: &mut i32, delta: i16) -> i32 {
    // A reversal drops what was left over the other way.
    if (*rest > 0 && delta < 0) || (*rest < 0 && delta > 0) {
        *rest = 0;
    }
    *rest += delta as i32;
    let notches = *rest / 120;
    *rest -= notches * 120;
    notches
}

thread_local! {
    static HOOK_STATE: RefCell<HookThreadState> = RefCell::new(HookThreadState::default());
}

// Foreground window (HWND as isize) at the moment a hotkey fires.
static HOTKEY_FOREGROUND_HWND: AtomicUsize = AtomicUsize::new(0);

/// Called when a hotkey combo matches, to snapshot the window a
/// hotkey-triggered macro should be typed back into.
pub fn note_hotkey_matched() {
    HOTKEY_FOREGROUND_HWND.store(unsafe { GetForegroundWindow() } as usize, Ordering::Relaxed);
}

// ── Key mapping ───────────────────────────────────────────────────────────────

/// Maps this app's `MacroKey` to an `enigo::Key`. `enigo::Key::Other(u32)` is
/// a raw VK code, used for keys with no named equivalent.
fn macro_key_to_enigo_key(key: &MacroKey) -> enigo::Key {
    use enigo::Key;
    match key {
        MacroKey::Return => Key::Return,
        MacroKey::Backspace => Key::Backspace,
        MacroKey::Tab => Key::Tab,
        MacroKey::Space => Key::Space,
        MacroKey::Escape => Key::Escape,
        MacroKey::Delete => Key::Delete,
        MacroKey::Insert => Key::Insert,
        MacroKey::Home => Key::Home,
        MacroKey::End => Key::End,
        MacroKey::PageUp => Key::PageUp,
        MacroKey::PageDown => Key::PageDown,
        MacroKey::UpArrow => Key::UpArrow,
        MacroKey::DownArrow => Key::DownArrow,
        MacroKey::LeftArrow => Key::LeftArrow,
        MacroKey::RightArrow => Key::RightArrow,
        MacroKey::Shift => Key::Shift,
        MacroKey::LShift => Key::LShift,
        MacroKey::RShift => Key::RShift,
        MacroKey::Control => Key::Control,
        MacroKey::LControl => Key::LControl,
        MacroKey::RControl => Key::RControl,
        MacroKey::Alt | MacroKey::Option | MacroKey::LMenu => Key::Alt,
        MacroKey::AltGr => Key::Other(VK_RMENU as u32),
        MacroKey::Meta => Key::Meta,
        MacroKey::CapsLock => Key::CapsLock,
        MacroKey::NumLock => Key::Numlock,
        MacroKey::ScrollLock => Key::Scroll,
        MacroKey::Pause => Key::Pause,
        MacroKey::PrintScr => Key::PrintScr,
        MacroKey::F1 => Key::F1,
        MacroKey::F2 => Key::F2,
        MacroKey::F3 => Key::F3,
        MacroKey::F4 => Key::F4,
        MacroKey::F5 => Key::F5,
        MacroKey::F6 => Key::F6,
        MacroKey::F7 => Key::F7,
        MacroKey::F8 => Key::F8,
        MacroKey::F9 => Key::F9,
        MacroKey::F10 => Key::F10,
        MacroKey::F11 => Key::F11,
        MacroKey::F12 => Key::F12,
        MacroKey::F13 => Key::F13,
        MacroKey::F14 => Key::F14,
        MacroKey::F15 => Key::F15,
        MacroKey::F16 => Key::F16,
        MacroKey::F17 => Key::F17,
        MacroKey::F18 => Key::F18,
        MacroKey::F19 => Key::F19,
        MacroKey::F20 => Key::F20,
        MacroKey::F21 => Key::F21,
        MacroKey::F22 => Key::F22,
        MacroKey::F23 => Key::F23,
        MacroKey::F24 => Key::F24,
        MacroKey::Numpad0 => Key::Numpad0,
        MacroKey::Numpad1 => Key::Numpad1,
        MacroKey::Numpad2 => Key::Numpad2,
        MacroKey::Numpad3 => Key::Numpad3,
        MacroKey::Numpad4 => Key::Numpad4,
        MacroKey::Numpad5 => Key::Numpad5,
        MacroKey::Numpad6 => Key::Numpad6,
        MacroKey::Numpad7 => Key::Numpad7,
        MacroKey::Numpad8 => Key::Numpad8,
        MacroKey::Numpad9 => Key::Numpad9,
        MacroKey::Add => Key::Add,
        MacroKey::Subtract => Key::Subtract,
        MacroKey::Multiply => Key::Multiply,
        MacroKey::Divide => Key::Divide,
        MacroKey::Decimal => Key::Decimal,
        MacroKey::VolumeDown => Key::VolumeDown,
        MacroKey::VolumeMute => Key::VolumeMute,
        MacroKey::VolumeUp => Key::VolumeUp,
        MacroKey::Select => Key::Other(0x29),
        MacroKey::Unicode(c) => Key::Unicode(*c),
        MacroKey::Other(n) => Key::Other(*n),
    }
}

fn to_enigo_dir(dir: Direction) -> enigo::Direction {
    match dir {
        Direction::Press => enigo::Direction::Press,
        Direction::Release => enigo::Direction::Release,
        Direction::Click => enigo::Direction::Click,
    }
}

// ── InputBackend impl ─────────────────────────────────────────────────────────

pub struct WinApiBackend {
    enigo: Enigo,
}

impl WinApiBackend {
    pub fn new() -> Result<Self, String> {
        let settings = Settings {
            // Raw MOUSEEVENTF_MOVE deltas (subject to OS pointer speed and
            // acceleration) instead of enigo's default of converting relative
            // moves to absolute.
            windows_subject_to_mouse_speed_and_acceleration_level: true,
            // The previous implementation never auto-released held keys on
            // drop; modifier cleanup is handled explicitly in
            // `prepare_for_macro_execution`.
            release_keys_when_dropped: false,
            ..Default::default()
        };
        let enigo = Enigo::new(&settings).map_err(|e| e.to_string())?;
        Ok(Self { enigo })
    }
}

impl InputBackend for WinApiBackend {
    fn touch_reset_handle(&self) -> Option<super::ResetHandle> {
        Some(Arc::new(crate::input::native_touch::cancel))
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
        let key = macro_key_to_enigo_key(&key);
        self.enigo
            .key(key, to_enigo_dir(dir))
            .map_err(|e| e.to_string())
    }

    fn raw_keycode(&mut self, keycode: u16, dir: Direction) -> Result<(), String> {
        self.enigo
            .key(enigo::Key::Other(keycode as u32), to_enigo_dir(dir))
            .map_err(|e| e.to_string())
    }

    fn button(&mut self, button: MacroButton, dir: Direction) -> Result<(), String> {
        use enigo::{Axis as EAxis, Button as EButton};
        let is_scroll = matches!(
            button,
            MacroButton::ScrollUp
                | MacroButton::ScrollDown
                | MacroButton::ScrollLeft
                | MacroButton::ScrollRight
        );
        // Hold the button briefly: games that poll button state miss a
        // press and release delivered in one SendInput batch.
        if matches!(dir, Direction::Click) && !is_scroll {
            self.button(button.clone(), Direction::Press)?;
            std::thread::sleep(super::CLICK_HOLD);
            return self.button(button, Direction::Release);
        }
        let dir = to_enigo_dir(dir);
        match button {
            // enigo's vertical scroll sign is inverted relative to the wheel
            // delta; negate so "ScrollUp" scrolls up.
            MacroButton::ScrollUp => self.enigo.scroll(-1, EAxis::Vertical),
            MacroButton::ScrollDown => self.enigo.scroll(1, EAxis::Vertical),
            MacroButton::ScrollLeft => self.enigo.scroll(-1, EAxis::Horizontal),
            MacroButton::ScrollRight => self.enigo.scroll(1, EAxis::Horizontal),
            MacroButton::Left => self.enigo.button(EButton::Left, dir),
            MacroButton::Right => self.enigo.button(EButton::Right, dir),
            MacroButton::Middle => self.enigo.button(EButton::Middle, dir),
            MacroButton::Back => self.enigo.button(EButton::Back, dir),
            MacroButton::Forward => self.enigo.button(EButton::Forward, dir),
            MacroButton::Other(_) => Ok(()),
        }
        .map_err(|e| e.to_string())
    }

    fn move_mouse_rel(&mut self, dx: i32, dy: i32) -> Result<(), String> {
        self.enigo
            .move_mouse(dx, dy, enigo::Coordinate::Rel)
            .map_err(|e| e.to_string())
    }

    /// enigo maps absolute moves onto the primary monitor, which rounds
    /// points on monitors left of or above it off by a pixel. This maps them
    /// onto the whole virtual desktop instead.
    fn move_mouse_abs(&mut self, x: i32, y: i32) -> Result<(), String> {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
            INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_ABSOLUTE, MOUSEEVENTF_MOVE,
            MOUSEEVENTF_VIRTUALDESK, MOUSEINPUT, SendInput,
        };
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
            SM_YVIRTUALSCREEN,
        };
        // SAFETY: plain metrics queries.
        let (vx, vy, vw, vh) = unsafe {
            (
                GetSystemMetrics(SM_XVIRTUALSCREEN),
                GetSystemMetrics(SM_YVIRTUALSCREEN),
                GetSystemMetrics(SM_CXVIRTUALSCREEN),
                GetSystemMetrics(SM_CYVIRTUALSCREEN),
            )
        };
        if vw < 2 || vh < 2 {
            return self
                .enigo
                .move_mouse(x, y, enigo::Coordinate::Abs)
                .map_err(|e| e.to_string());
        }
        let input = INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx: normalize(x - vx, vw),
                    dy: normalize(y - vy, vh),
                    mouseData: 0,
                    dwFlags: MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        // SAFETY: one INPUT, its size passed alongside.
        if unsafe { SendInput(1, &input, std::mem::size_of::<INPUT>() as i32) } != 1 {
            return Err(
                "Windows blocked the mouse move (is a program running as administrator focused?)"
                    .into(),
            );
        }
        Ok(())
    }

    fn scroll(&mut self, amount: i32, axis: Axis) -> Result<(), String> {
        // enigo negates vertical internally before sending MOUSEEVENTF_WHEEL;
        // negate here too so `amount` keeps this trait's convention
        // (positive = up). Horizontal passes through unchanged.
        let (length, axis) = match axis {
            Axis::Vertical => (-amount, enigo::Axis::Vertical),
            Axis::Horizontal => (amount, enigo::Axis::Horizontal),
        };
        self.enigo.scroll(length, axis).map_err(|e| e.to_string())
    }

    fn text(&mut self, s: &str) -> Result<(), String> {
        super::type_chars(s, |c| {
            let mut buf = [0; 4];
            self.enigo
                .text(c.encode_utf8(&mut buf))
                .map_err(|e| e.to_string())
        })
    }

    fn cursor_pos(&self) -> Option<(i32, i32)> {
        self.enigo.location().ok()
    }
}

// ── Capture ───────────────────────────────────────────────────────────────────

pub(super) fn start_capture_thread(
    callback: Box<dyn FnMut(CaptureEvent, CaptureTimestamp) -> CaptureDecision + Send + 'static>,
) {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        CALLBACK
            .set(Mutex::new(callback))
            .unwrap_or_else(|_| warn!("Capture callback already set"));

        std::thread::Builder::new()
            .name("winapi-hook".into())
            .spawn(|| unsafe {
                use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
                use windows_sys::Win32::UI::WindowsAndMessaging::{
                    DispatchMessageW, GetMessageW, MSG, TranslateMessage,
                };

                crate::macros::priority::raise_current_thread_priority();

                let hinstance = GetModuleHandleW(std::ptr::null());
                let kb_hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(keyboard_proc), hinstance, 0);
                let ms_hook = SetWindowsHookExW(WH_MOUSE_LL, Some(mouse_proc), hinstance, 0);
                // Fires on any switch to/from a secure desktop (UAC prompt,
                // Ctrl+Alt+Del, lock screen), where the keyboard hook misses
                // key-ups and held-modifier state would wedge.
                let ds_hook = SetWinEventHook(
                    EVENT_SYSTEM_DESKTOPSWITCH,
                    EVENT_SYSTEM_DESKTOPSWITCH,
                    std::ptr::null_mut(),
                    Some(desktop_switch_event_proc),
                    0,
                    0,
                    WINEVENT_OUTOFCONTEXT,
                );

                // Only the long-lived daemon should install these hooks. A
                // second owner would install a competing hook whose queue is
                // never drained. Exactly one of these lines should appear.
                if kb_hook.is_null() || ms_hook.is_null() || ds_hook.is_null() {
                    warn!(
                        pid = std::process::id(),
                        keyboard_hook = !kb_hook.is_null(),
                        mouse_hook = !ms_hook.is_null(),
                        desktop_switch_hook = !ds_hook.is_null(),
                        "Some input hooks failed to install; hotkeys and recording will be degraded"
                    );
                } else {
                    info!(pid = std::process::id(), "Input hooks installed");
                }
                // Surfaced in the UI like a failed evdev grab (Linux) or
                // refused event tap (macOS). Keyed on the two hooks that
                // carry input - without them there's no recording or hotkeys.
                crate::recording::set_grab_failed(kb_hook.is_null() || ms_hook.is_null());

                // This loop only pumps the queue - hooks deliver via
                // callbacks from inside GetMessageW, and hotkeys are matched
                // in `keyboard_proc`, not dispatched as messages.
                let mut msg: MSG = std::mem::zeroed();
                while GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) != 0 {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            })
            .ok();
    });
}

/// Windows silently uninstalls a low-level hook whose procedure exceeds
/// `LowLevelHooksTimeout` (~300ms default) - no error, just hotkeys and
/// recording quietly dying. Every hook routes through here so approaching
/// that budget (set to a third of it, as a warning margin) shows up in the
/// log; if it ever fires, move the callback onto a dispatch thread the way
/// the evdev backend already does.
const HOOK_BUDGET_WARN: std::time::Duration = std::time::Duration::from_millis(100);

/// Runs the shared capture callback, timed against the hook budget above.
fn dispatch(event: CaptureEvent) -> CaptureDecision {
    let started = std::time::Instant::now();
    let decision = CALLBACK
        .get()
        .and_then(|cb| cb.lock().ok())
        .map(|mut cb| cb(event, CaptureTimestamp::Now))
        .unwrap_or(CaptureDecision::Passthrough);
    let elapsed = started.elapsed();
    if elapsed >= HOOK_BUDGET_WARN {
        warn!(
            elapsed_ms = elapsed.as_millis(),
            "Capture callback approached the low-level hook timeout; past \
             LowLevelHooksTimeout Windows unhooks us silently and input stops \
             being seen at all"
        );
    }
    decision
}

/// A key held across a desktop switch (UAC prompt, Ctrl+Alt+Del, lock
/// screen) has its key-up delivered to the secure desktop, invisible to our
/// hook - so every tracker is cleared here to avoid wedging on the missed
/// key-up. Safe: the user isn't mid-combo across a switch, and anything
/// still held re-registers on its next press.
unsafe extern "system" fn desktop_switch_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    _hwnd: HWND,
    _id_object: i32,
    _id_child: i32,
    _thread: u32,
    _time: u32,
) {
    if event == EVENT_SYSTEM_DESKTOPSWITCH {
        crate::recording::reset_held_mods();
        HOOK_STATE.with_borrow_mut(|s| {
            s.key_held = [false; 256];
            s.key_suppressed = [false; 256];
        });
    }
}

unsafe extern "system" fn keyboard_proc(n_code: i32, w_param: usize, l_param: isize) -> isize {
    use windows_sys::Win32::UI::WindowsAndMessaging::HC_ACTION;
    if n_code == HC_ACTION as i32 {
        let kb = unsafe { &*(l_param as *const KBDLLHOOKSTRUCT) };
        // 0x10 = LLKHF_INJECTED: skip events injected by SendInput so macro
        // playback doesn't feed back into the recording system.
        if kb.flags & 0x10 != 0 {
            return unsafe { CallNextHookEx(std::ptr::null_mut(), n_code, w_param, l_param) };
        }
        let pressed = w_param == WM_KEYDOWN as usize || w_param == WM_SYSKEYDOWN as usize;
        let vk = kb.vkCode as usize;
        if vk >= 256 {
            // Documented range is 1..=254, but this hook sees whatever any
            // process injects, so guard the array index rather than trust that.
            return unsafe { CallNextHookEx(std::ptr::null_mut(), n_code, w_param, l_param) };
        }

        // Hotkey matching and recording capture happen in the shared
        // callback. This hook's extra jobs: telling auto-repeat apart from a
        // real press, and keeping key-up suppression paired with its key-down.
        let is_repeat = pressed
            && HOOK_STATE.with_borrow_mut(|s| {
                // Already held means this key-down is a repeat, not a fresh press.
                std::mem::replace(&mut s.key_held[vk], true)
            });
        if !pressed {
            HOOK_STATE.with_borrow_mut(|s| s.key_held[vk] = false);
        }
        if is_repeat {
            // Repeats of a suppressed key keep being swallowed, so a held
            // combo only fires its action once. Other repeats still reach
            // the focused window and just aren't re-reported to the callback.
            return if HOOK_STATE.with_borrow(|s| s.key_suppressed[vk]) {
                1
            } else {
                unsafe { CallNextHookEx(std::ptr::null_mut(), n_code, w_param, l_param) }
            };
        }

        if let Some(macro_key) = vk_to_macro_key(vk as u16) {
            let event = if pressed {
                CaptureEvent::KeyPress(macro_key)
            } else {
                CaptureEvent::KeyRelease(macro_key)
            };
            let cb_suppress = matches!(dispatch(event), CaptureDecision::Suppress);

            let suppress = HOOK_STATE.with_borrow_mut(|s| {
                if pressed {
                    s.key_suppressed[vk] = cb_suppress;
                    cb_suppress
                } else {
                    // A key-up whose key-down was swallowed is swallowed too,
                    // regardless of the callback's answer - otherwise the
                    // focused window sees an unpaired release.
                    std::mem::replace(&mut s.key_suppressed[vk], false) || cb_suppress
                }
            });
            if suppress {
                return 1;
            }
        }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), n_code, w_param, l_param) }
}

unsafe extern "system" fn mouse_proc(n_code: i32, w_param: usize, l_param: isize) -> isize {
    use windows_sys::Win32::UI::WindowsAndMessaging::HC_ACTION;
    if n_code == HC_ACTION as i32 {
        let ms = unsafe { &*(l_param as *const MSLLHOOKSTRUCT) };

        // Updated even for injected events below, so the next real move's
        // delta is measured from wherever playback left the cursor.
        let last = HOOK_STATE.with_borrow_mut(|s| s.last_cursor.replace((ms.pt.x, ms.pt.y)));

        // 0x01 = LLMHF_INJECTED: skip SendInput events so macro playback
        // doesn't feed back into the recording system.
        if ms.flags & 0x01 != 0 {
            return unsafe { CallNextHookEx(std::ptr::null_mut(), n_code, w_param, l_param) };
        }

        // `mouseData`'s high word is the X-button index for WM_XBUTTON*, and
        // the wheel delta (a multiple of WHEEL_DELTA = 120) for the wheels.
        let high_word = (ms.mouseData >> 16) as i16;
        let capture_ev: Option<CaptureEvent> = match w_param as u32 {
            // `None` means no position has been seen yet, so this event only
            // establishes the origin - there's no delta to report.
            WM_MOUSEMOVE => last.and_then(|(lx, ly)| {
                let (dx, dy) = (ms.pt.x - lx, ms.pt.y - ly);
                (dx != 0 || dy != 0).then_some(CaptureEvent::MouseMoveRel(dx, dy))
            }),
            WM_LBUTTONDOWN => Some(CaptureEvent::ButtonPress(MacroButton::Left)),
            WM_LBUTTONUP => Some(CaptureEvent::ButtonRelease(MacroButton::Left)),
            WM_RBUTTONDOWN => Some(CaptureEvent::ButtonPress(MacroButton::Right)),
            WM_RBUTTONUP => Some(CaptureEvent::ButtonRelease(MacroButton::Right)),
            WM_MBUTTONDOWN => Some(CaptureEvent::ButtonPress(MacroButton::Middle)),
            WM_MBUTTONUP => Some(CaptureEvent::ButtonRelease(MacroButton::Middle)),
            WM_XBUTTONDOWN => xbutton(high_word).map(CaptureEvent::ButtonPress),
            WM_XBUTTONUP => xbutton(high_word).map(CaptureEvent::ButtonRelease),
            WM_MOUSEWHEEL => {
                let notches =
                    HOOK_STATE.with_borrow_mut(|s| wheel_notches(&mut s.wheel_rest.1, high_word));
                (notches != 0).then_some(CaptureEvent::Scroll(0, notches))
            }
            WM_MOUSEHWHEEL => {
                let notches =
                    HOOK_STATE.with_borrow_mut(|s| wheel_notches(&mut s.wheel_rest.0, high_word));
                (notches != 0).then_some(CaptureEvent::Scroll(notches, 0))
            }
            _ => None,
        };

        if let Some(ev) = capture_ev {
            if matches!(dispatch(ev), CaptureDecision::Suppress) {
                return 1;
            }
        }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), n_code, w_param, l_param) }
}

/// The X-button a `WM_XBUTTON*` message refers to. Anything beyond the two
/// Windows defines is left alone rather than guessed at.
fn xbutton(index: i16) -> Option<MacroButton> {
    match index {
        1 => Some(MacroButton::Back),
        2 => Some(MacroButton::Forward),
        _ => None,
    }
}

pub(crate) fn vk_to_macro_key(vk: VIRTUAL_KEY) -> Option<MacroKey> {
    Some(match vk {
        VK_RETURN => MacroKey::Return,
        VK_BACK => MacroKey::Backspace,
        VK_TAB => MacroKey::Tab,
        VK_SPACE => MacroKey::Space,
        VK_ESCAPE => MacroKey::Escape,
        VK_DELETE => MacroKey::Delete,
        VK_INSERT => MacroKey::Insert,
        VK_HOME => MacroKey::Home,
        VK_END => MacroKey::End,
        VK_PRIOR => MacroKey::PageUp,
        VK_NEXT => MacroKey::PageDown,
        VK_UP => MacroKey::UpArrow,
        VK_DOWN => MacroKey::DownArrow,
        VK_LEFT => MacroKey::LeftArrow,
        VK_RIGHT => MacroKey::RightArrow,
        VK_LSHIFT => MacroKey::LShift,
        VK_RSHIFT => MacroKey::RShift,
        VK_LCONTROL => MacroKey::LControl,
        VK_RCONTROL => MacroKey::RControl,
        VK_LMENU => MacroKey::Alt,
        VK_RMENU => MacroKey::AltGr,
        VK_LWIN => MacroKey::Meta,
        VK_RWIN => MacroKey::Meta,
        // Low-level hooks report the side-specific VK, so these generic ones
        // are rare - but they're mapped anyway since the hotkey matcher
        // derives held modifiers from `MacroKey::modifier_bit`, and
        // `Other(vk)` has no modifier bit.
        VK_SHIFT => MacroKey::Shift,
        VK_CONTROL => MacroKey::Control,
        VK_MENU => MacroKey::Alt,
        VK_CAPITAL => MacroKey::CapsLock,
        VK_NUMLOCK => MacroKey::NumLock,
        VK_SCROLL => MacroKey::ScrollLock,
        VK_PAUSE => MacroKey::Pause,
        VK_SNAPSHOT => MacroKey::PrintScr,
        VK_F1 => MacroKey::F1,
        0x71 => MacroKey::F2,
        0x72 => MacroKey::F3,
        0x73 => MacroKey::F4,
        0x74 => MacroKey::F5,
        0x75 => MacroKey::F6,
        0x76 => MacroKey::F7,
        0x77 => MacroKey::F8,
        0x78 => MacroKey::F9,
        VK_F10 => MacroKey::F10,
        VK_F11 => MacroKey::F11,
        VK_F12 => MacroKey::F12,
        VK_F13 => MacroKey::F13,
        VK_F14 => MacroKey::F14,
        VK_F15 => MacroKey::F15,
        VK_F16 => MacroKey::F16,
        VK_F17 => MacroKey::F17,
        VK_F18 => MacroKey::F18,
        VK_F19 => MacroKey::F19,
        VK_F20 => MacroKey::F20,
        VK_F21 => MacroKey::F21,
        VK_F22 => MacroKey::F22,
        // The Copilot key reports as Shift+Meta+F23, so the hook has to
        // name F23 for a Copilot rule to take it.
        VK_F23 => MacroKey::F23,
        VK_F24 => MacroKey::F24,
        VK_NUMPAD0 => MacroKey::Numpad0,
        VK_NUMPAD1 => MacroKey::Numpad1,
        VK_NUMPAD2 => MacroKey::Numpad2,
        VK_NUMPAD3 => MacroKey::Numpad3,
        VK_NUMPAD4 => MacroKey::Numpad4,
        VK_NUMPAD5 => MacroKey::Numpad5,
        VK_NUMPAD6 => MacroKey::Numpad6,
        VK_NUMPAD7 => MacroKey::Numpad7,
        VK_NUMPAD8 => MacroKey::Numpad8,
        VK_NUMPAD9 => MacroKey::Numpad9,
        VK_VOLUME_DOWN => MacroKey::VolumeDown,
        VK_VOLUME_MUTE => MacroKey::VolumeMute,
        VK_VOLUME_UP => MacroKey::VolumeUp,
        code @ 0x41..=0x5A => MacroKey::Unicode((code as u8 - 0x41 + b'a') as char),
        code @ 0x30..=0x39 => MacroKey::Unicode((code as u8 - 0x30 + b'0') as char),
        _ => MacroKey::Other(vk as u32),
    })
}

// ── Pre-macro focus + modifier cleanup ───────────────────────────────────────

/// True for a window that can actually be brought to the foreground right
/// now. Our own windows count too - a hotkey pressed while Blockwork itself
/// is focused should still type back into whichever of our windows had it.
fn is_usable_target(hwnd: HWND) -> bool {
    if hwnd.is_null() {
        return false;
    }
    unsafe { IsWindow(hwnd) != 0 && IsWindowVisible(hwnd) != 0 && IsIconic(hwnd) == 0 }
}

/// The window a hotkey-triggered macro should type into: whatever was
/// foreground when the hotkey fired. `None` means leave focus alone - e.g.
/// that window has since closed or been minimized.
fn macro_target_window() -> Option<HWND> {
    let stored: HWND = HOTKEY_FOREGROUND_HWND.load(Ordering::Relaxed) as HWND;
    is_usable_target(stored).then_some(stored)
}

/// Call before executing a hotkey-triggered macro: restores focus to the
/// target window and releases any held modifier keys. Takes the backend the
/// macro will play through rather than a throwaway `Enigo`, since a throwaway
/// one wouldn't have `WinApiBackend::new`'s tuned settings.
pub fn prepare_for_macro_execution(backend: &Arc<Mutex<dyn InputBackend>>) {
    if let Some(target) = macro_target_window() {
        unsafe {
            if GetForegroundWindow() != target {
                SetForegroundWindow(target);
                // Give the switch time to land before the first input goes
                // out, or the opening keystrokes are delivered to the old
                // foreground window.
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
        }
    }

    // Release any physically-held modifier keys, so a combo the user is still
    // holding from the hotkey doesn't modify everything the macro types.
    let Ok(mut backend) = backend.lock() else {
        return;
    };
    for &vk in &[
        VK_LCONTROL,
        VK_RCONTROL,
        VK_LSHIFT,
        VK_RSHIFT,
        VK_LMENU,
        VK_RMENU,
        VK_LWIN,
        VK_RWIN,
    ] {
        if unsafe { GetAsyncKeyState(vk as i32) } < 0 {
            let _ = backend.raw_keycode(vk, Direction::Release);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{normalize, vk_to_macro_key, wheel_notches};
    use crate::input::types::MacroKey;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        VK_F1, VK_F13, VK_F20, VK_F21, VK_F23, VK_F24,
    };

    #[test]
    fn extended_function_keys_report_by_name_not_as_other() {
        // F13-F24 are VK_F1+12..=VK_F1+23; the Copilot key's F23 must
        // arrive as F23, not Other(0x86), or no Copilot rule can take it.
        for (vk, want) in [
            (VK_F1, MacroKey::F1),
            (VK_F13, MacroKey::F13),
            (VK_F20, MacroKey::F20),
            (VK_F21, MacroKey::F21),
            (VK_F23, MacroKey::F23),
            (VK_F24, MacroKey::F24),
        ] {
            assert_eq!(vk_to_macro_key(vk), Some(want), "vk {vk:#x}");
        }
    }

    #[test]
    fn wheel_fractions_add_up_to_notches() {
        let mut rest = 0;
        assert_eq!(wheel_notches(&mut rest, 240), 2);
        assert_eq!(
            [30, 30, 30, 30].map(|d| wheel_notches(&mut rest, d)),
            [0, 0, 0, 1]
        );
        assert_eq!(wheel_notches(&mut rest, 90), 0);
        // Turning back starts over instead of cancelling the 90 first.
        assert_eq!(wheel_notches(&mut rest, -120), -1);
        assert_eq!(rest, 0);
    }

    #[test]
    fn absolute_moves_land_on_the_pixel() {
        // What Windows does with the units: truncate back to a pixel.
        let back = |units: i32, size: i32| (units as i64 * size as i64 / 65536) as i32;
        for size in [2, 1080, 1707, 6400] {
            for offset in 0..size {
                assert_eq!(
                    back(normalize(offset, size), size),
                    offset,
                    "{offset} of {size}"
                );
            }
        }
        assert_eq!(normalize(-5, 100), 0);
        assert_eq!(normalize(500, 100), normalize(99, 100));
    }
}
