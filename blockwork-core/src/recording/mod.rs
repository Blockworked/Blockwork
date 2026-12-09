use crate::hotkey_types::{HotkeyAction, HotkeyBinding};
use crate::input::types::{Axis, Coordinate, Direction, InputToken, MacroButton, MacroKey};
use crate::input::value::Value;
use crate::macros::backend::{self, CaptureDecision, CaptureEvent, CaptureTimestamp};
use crate::macros::{Instruction, InstructionKind};
use std::collections::{HashSet, VecDeque};
use std::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, RwLock};
use std::time::{Duration, Instant, SystemTime};
use tokio::sync::mpsc::{self, UnboundedReceiver, UnboundedSender};

mod controller;
pub mod key_rules;
pub mod review;
pub mod touch;

pub static RECORDING_ACTIVE: AtomicBool = AtomicBool::new(false);
/// Touchscreen contacts are read without a grab and recorded as touch paths.
pub static RECORD_TOUCH: AtomicBool = AtomicBool::new(false);
/// Physical controller changes are recorded as virtual controller blocks.
pub static RECORD_CONTROLLER: AtomicBool = AtomicBool::new(false);
/// Spans (a touch gesture still down) replay as one block, so input that
/// lands inside one replays right after it, without a wait of its own.
static OPEN_SPANS: AtomicU32 = AtomicU32::new(0);
/// Whether mouse movement is captured into the recording at all. Off by
/// default - most recordings care about clicks/keys, and movement floods
/// the instruction list with a token per pixel of travel.
pub static RECORD_MOUSE_MOVEMENT: AtomicBool = AtomicBool::new(false);
pub static RECORD_MOUSE_RELATIVE: AtomicBool = AtomicBool::new(false);
static GRAB_FAILED: AtomicBool = AtomicBool::new(false);

/// Modifier keys currently held physically; used to match hotkey combos.
/// Backends must not feed their own injected events into this, or a macro
/// holding Ctrl down would change which combo the next keypress matches.
static HELD_MODS: AtomicU8 = AtomicU8::new(0);

static HELD_MODIFIER_KEYS: OnceLock<Mutex<HeldModifiers>> = OnceLock::new();

#[derive(Default)]
struct HeldModifiers(HashSet<MacroKey>);

impl HeldModifiers {
    fn update(&mut self, key: &MacroKey, pressed: bool) -> u8 {
        let key = match key {
            MacroKey::Shift => MacroKey::LShift,
            MacroKey::Control => MacroKey::LControl,
            MacroKey::Option => MacroKey::Alt,
            key => key.clone(),
        };
        if key.is_modifier() {
            if pressed {
                self.0.insert(key);
            } else {
                self.0.remove(&key);
            }
        }
        self.0.iter().fold(0, |bits, key| bits | key.modifier_bit())
    }
}

fn update_held_modifier(key: &MacroKey, pressed: bool) {
    if !key.is_modifier() {
        return;
    }
    let mut held = HELD_MODIFIER_KEYS
        .get_or_init(|| Mutex::new(HeldModifiers::default()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    HELD_MODS.store(held.update(key, pressed), Ordering::Relaxed);
}

/// Clears tracked modifier state. Needed on Windows, where a modifier released
/// while a secure desktop (UAC, Ctrl+Alt+Del, lock screen) is in front never
/// reaches the hook, leaving a phantom bit that would block future combos.
// Only Windows has an event to hang this off; evdev holds devices open across
// the equivalent transitions and never loses key-ups.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn reset_held_mods() {
    key_rules::reset_held();
    let mut held = HELD_MODIFIER_KEYS
        .get_or_init(|| Mutex::new(HeldModifiers::default()))
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    held.0.clear();
    HELD_MODS.store(0, Ordering::Relaxed);
}

pub fn grab_failed() -> bool {
    GRAB_FAILED.load(Ordering::Relaxed)
}

pub fn set_grab_failed(v: bool) {
    GRAB_FAILED.store(v, Ordering::Relaxed);
}

/// A signal pushed from the synchronous capture callback to the GUI's async
/// subscription, over an unbounded channel so the GUI reacts immediately.
pub enum QueueSignal {
    Hotkey(HotkeyAction),
    TrainerCapture {
        negative: bool,
        generation: u64,
        pressed: Instant,
    },
    Stop,
}

static RECORDING_QUEUE: OnceLock<Mutex<VecDeque<Instruction>>> = OnceLock::new();
// Anchors for whichever `CaptureTimestamp` variant the backend produces
// (evdev: Hardware; Windows/macOS: Now), measuring against the backend's own clock.
static BASELINE_NOW: OnceLock<Mutex<Option<Instant>>> = OnceLock::new();
static BASELINE_HW: OnceLock<Mutex<Option<SystemTime>>> = OnceLock::new();
static LAST_ELAPSED: OnceLock<Mutex<Option<Duration>>> = OnceLock::new();
// Movement is sampled to retain a smooth path without replaying every raw
// pointer event.
static LAST_RECORDED_MOUSE_MOVE: OnceLock<Mutex<Option<Duration>>> = OnceLock::new();
static LAST_MOUSE_POS: OnceLock<Mutex<Option<(f64, f64)>>> = OnceLock::new();
// libei pauses after each pointer update while it services the portal. Do not
// duplicate that time in a recorded wait.
#[cfg(target_os = "linux")]
const MOUSE_PLAYBACK_OVERHEAD: Duration = Duration::from_millis(10);
#[cfg(not(target_os = "linux"))]
const MOUSE_PLAYBACK_OVERHEAD: Duration = Duration::ZERO;
// Offset added to hardware-timestamped elapsed so the first event reflects
// the gap since recording-start, instead of collapsing to zero.
static HW_ELAPSED_OFFSET: OnceLock<Mutex<Duration>> = OnceLock::new();

/// Set while the UI is capturing a new combo, so existing bindings don't fire.
static HOTKEYS_SUSPENDED: AtomicBool = AtomicBool::new(false);

/// A physical key press or release, as seen by the capture callback.
#[derive(Debug, Clone)]
pub struct KeyEvent {
    pub key: MacroKey,
    pub pressed: bool,
}

static KEY_SUBSCRIBERS: OnceLock<Mutex<Vec<std::sync::mpsc::Sender<KeyEvent>>>> = OnceLock::new();

/// Receives every key event the capture callback sees, for `WhenKey` watching.
pub fn subscribe_key_events() -> std::sync::mpsc::Receiver<KeyEvent> {
    let (tx, rx) = std::sync::mpsc::channel();
    if let Ok(mut subs) = KEY_SUBSCRIBERS
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
    {
        subs.push(tx);
    }
    rx
}

fn broadcast_key_event(key: &MacroKey, pressed: bool) {
    let Some(subs) = KEY_SUBSCRIBERS.get() else {
        return;
    };
    if let Ok(mut subs) = subs.lock() {
        subs.retain(|tx| {
            tx.send(KeyEvent {
                key: key.clone(),
                pressed,
            })
            .is_ok()
        });
    }
}

/// A physical mouse button press or release (scrolls arrive as presses of
/// the scroll "buttons"), with the modifier bits held at the time.
#[derive(Debug, Clone)]
pub struct ButtonEvent {
    pub button: MacroButton,
    pub pressed: bool,
    pub modifiers: u8,
}

static BUTTON_SUBSCRIBERS: OnceLock<Mutex<Vec<std::sync::mpsc::Sender<ButtonEvent>>>> =
    OnceLock::new();

/// Receives every mouse button event the capture callback sees, for `WhenMouseButton`.
pub fn subscribe_button_events() -> std::sync::mpsc::Receiver<ButtonEvent> {
    let (tx, rx) = std::sync::mpsc::channel();
    if let Ok(mut subs) = BUTTON_SUBSCRIBERS
        .get_or_init(|| Mutex::new(Vec::new()))
        .lock()
    {
        subs.push(tx);
    }
    rx
}

fn broadcast_button_event(event: &CaptureEvent) {
    let Some(subs) = BUTTON_SUBSCRIBERS.get() else {
        return;
    };
    let (button, pressed) = match event {
        CaptureEvent::ButtonPress(b) => (b.clone(), true),
        CaptureEvent::ButtonRelease(b) => (b.clone(), false),
        CaptureEvent::Scroll(_, v) if *v != 0 => (
            if *v > 0 {
                MacroButton::ScrollUp
            } else {
                MacroButton::ScrollDown
            },
            true,
        ),
        CaptureEvent::Scroll(h, _) if *h != 0 => (
            if *h > 0 {
                MacroButton::ScrollRight
            } else {
                MacroButton::ScrollLeft
            },
            true,
        ),
        _ => return,
    };
    let modifiers = HELD_MODS.load(Ordering::Relaxed);
    if let Ok(mut subs) = subs.lock() {
        subs.retain(|tx| {
            tx.send(ButtonEvent {
                button: button.clone(),
                pressed,
                modifiers,
            })
            .is_ok()
        });
    }
}

// When the capture started, and the last input since then in ms after it.
static CAPTURE_EPOCH: OnceLock<Instant> = OnceLock::new();
static LAST_INPUT_MS: AtomicU64 = AtomicU64::new(0);
static CLICKS: AtomicU64 = AtomicU64::new(0);

fn note_input(event: &CaptureEvent) {
    let epoch = CAPTURE_EPOCH.get_or_init(Instant::now);
    LAST_INPUT_MS.store(epoch.elapsed().as_millis() as u64, Ordering::Relaxed);
    if matches!(event, CaptureEvent::ButtonPress(_)) {
        CLICKS.fetch_add(1, Ordering::Relaxed);
    }
}

/// Time since the last physical key or mouse input, or `None` when the
/// capture can't see input.
pub fn time_since_input() -> Option<Duration> {
    let epoch = CAPTURE_EPOCH.get()?;
    if grab_failed() {
        return None;
    }
    Some(
        epoch
            .elapsed()
            .saturating_sub(Duration::from_millis(LAST_INPUT_MS.load(Ordering::Relaxed))),
    )
}

/// Counts physical mouse clicks, so text tracking can tell the caret moved.
pub fn click_count() -> u64 {
    CLICKS.load(Ordering::Relaxed)
}

static HOTKEY_TABLE: OnceLock<RwLock<Vec<HotkeyBinding>>> = OnceLock::new();

/// Armed when a `StartRecordingImmediate` combo is pressed, so recording waits
/// until every key in the combo releases - otherwise those key-ups get recorded.
struct PendingRecordStart {
    mods_mask: u8,
    trigger_key: MacroKey,
    trigger_released: bool,
}
static PENDING_RECORD_START: OnceLock<Mutex<Option<PendingRecordStart>>> = OnceLock::new();

/// Called when a `StartRecordingImmediate` combo is pressed, from the hotkey
/// detection in `start_grab_thread`'s capture callback.
pub fn arm_pending_record_start(mods_mask: u8, trigger_key: MacroKey) {
    if let Ok(mut g) = PENDING_RECORD_START.get_or_init(|| Mutex::new(None)).lock() {
        *g = Some(PendingRecordStart {
            mods_mask,
            trigger_key,
            trigger_released: false,
        });
    }
}

/// Like `arm_pending_record_start`, for a modifier-only tap that fired on
/// its release: the trigger key is already up, so only the combo's other
/// modifiers (if any) still have to release before recording starts.
fn arm_pending_record_start_released(mods_mask: u8, trigger_key: MacroKey) {
    arm_pending_record_start(mods_mask, trigger_key.clone());
    if let Ok(mut g) = PENDING_RECORD_START.get_or_init(|| Mutex::new(None)).lock()
        && let Some(pending) = g.as_mut()
        && pending.trigger_key == trigger_key
    {
        pending.trigger_released = true;
    }
}

/// Called on every KeyRelease (all platforms) to check whether an armed
/// `StartRecordingImmediate` combo has now been fully released.
fn check_pending_record_start(key: &MacroKey, held_mods: u8) {
    let cell = PENDING_RECORD_START.get_or_init(|| Mutex::new(None));
    let Ok(mut guard) = cell.lock() else { return };
    let Some(pending) = guard.as_mut() else {
        return;
    };
    if key == &pending.trigger_key {
        pending.trigger_released = true;
    }
    if pending.trigger_released && (held_mods & pending.mods_mask) == 0 {
        push_queue_signal(QueueSignal::Hotkey(HotkeyAction::StartRecordingImmediate));
        *guard = None;
    }
}

type QueueChannel = (
    UnboundedSender<QueueSignal>,
    Mutex<Option<UnboundedReceiver<QueueSignal>>>,
);

fn queue_channel() -> &'static QueueChannel {
    static CHANNEL: OnceLock<QueueChannel> = OnceLock::new();
    CHANNEL.get_or_init(|| {
        let (tx, rx) = mpsc::unbounded_channel();
        (tx, Mutex::new(Some(rx)))
    })
}

pub fn push_queue_signal(signal: QueueSignal) {
    let _ = queue_channel().0.send(signal);
}

/// Takes the receiver end of the queue channel. Must be called exactly once
/// (by the GUI subscription that owns dispatching these signals as messages).
pub fn take_queue_receiver() -> UnboundedReceiver<QueueSignal> {
    queue_channel()
        .1
        .lock()
        .ok()
        .and_then(|mut g| g.take())
        .expect("queue receiver already taken")
}

pub fn get_last_mouse_pos() -> Option<(f64, f64)> {
    LAST_MOUSE_POS
        .get_or_init(|| Mutex::new(None))
        .lock()
        .ok()
        .and_then(|g| *g)
}

pub fn set_last_mouse_pos(x: f64, y: f64) {
    if let Ok(mut g) = LAST_MOUSE_POS.get_or_init(|| Mutex::new(None)).lock() {
        *g = Some((x, y));
    }
}

pub fn get_recording_queue() -> &'static Mutex<VecDeque<Instruction>> {
    RECORDING_QUEUE.get_or_init(|| Mutex::new(VecDeque::new()))
}

static TRAINER_GENERATION: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

/// Zero disables trainer shortcuts without suppressing the configured keys.
pub fn set_trainer_capture_generation(generation: u64) {
    TRAINER_GENERATION.store(generation, Ordering::Release);
}

pub fn set_hotkeys_suspended(suspended: bool) {
    HOTKEYS_SUSPENDED.store(suspended, Ordering::Relaxed);
    if suspended {
        // A tap pressed before suspension must not fire on its release
        // while a picker owns the keys.
        if let Ok(mut tap) = modifier_tap().lock() {
            tap.clear();
        }
    }
}

pub fn update_hotkey_table(bindings: Vec<HotkeyBinding>) {
    // Matching happens in start_grab_thread's capture callback rather than via
    // OS-level hotkey registration, since StopRecording must only fire while recording.
    if let Ok(mut tap) = modifier_tap().lock() {
        tap.clear();
    }
    let table = HOTKEY_TABLE.get_or_init(|| RwLock::new(vec![]));
    if let Ok(mut t) = table.write() {
        *t = bindings;
    }
}

/// Anchors both clocks to the moment recording actually starts, rather than
/// lazily to the first event - so the gap before the first captured input
/// becomes a leading `Wait` instead of being dropped.
pub fn reset_timing() {
    if let Ok(mut t) = BASELINE_NOW.get_or_init(|| Mutex::new(None)).lock() {
        *t = Some(Instant::now());
    }
    if let Ok(mut t) = BASELINE_HW.get_or_init(|| Mutex::new(None)).lock() {
        // Reset to None so elapsed_since_session_start lazily sets the baseline from
        // the first Hardware event. Setting it directly with SystemTime::now() breaks
        // macOS, whose mach_absolute_time clock isn't comparable to Unix time.
        *t = None;
    }
    if let Ok(mut t) = LAST_ELAPSED.get_or_init(|| Mutex::new(None)).lock() {
        *t = Some(Duration::ZERO);
    }
    if let Ok(mut t) = LAST_RECORDED_MOUSE_MOVE
        .get_or_init(|| Mutex::new(None))
        .lock()
    {
        *t = None;
    }
    if let Ok(mut p) = LAST_MOUSE_POS.get_or_init(|| Mutex::new(None)).lock() {
        *p = None;
    }
    if let Ok(mut o) = HW_ELAPSED_OFFSET
        .get_or_init(|| Mutex::new(Duration::ZERO))
        .lock()
    {
        *o = Duration::ZERO;
    }
    OPEN_SPANS.store(0, Ordering::Relaxed);
    if let Ok(mut samples) = sample_times().lock() {
        samples.clear();
    }
}

/// Starts the optional sources (touchscreens, controllers) for a recording
/// that has just become active. Each stops by itself when it ends.
pub fn start_sources() {
    if RECORD_TOUCH.load(Ordering::Relaxed) {
        touch::start();
    }
    if RECORD_CONTROLLER.load(Ordering::Relaxed) {
        controller::start();
    }
}

/// Closes what the sources still hold open (a finger still down, controller
/// buttons still held) so the recording never ends mid-gesture.
pub fn finish_sources() {
    touch::finish_open();
    controller::finish();
}

/// Waits are left out while a span is open: playback can't start this input
/// before the span's block finishes anyway.
fn waits_allowed() -> bool {
    OPEN_SPANS.load(Ordering::Relaxed) == 0
}

/// Elapsed recording time for an event stamped with `Instant` by its source.
fn elapsed_at(at: Instant) -> Duration {
    let baseline = BASELINE_NOW.get_or_init(|| Mutex::new(None));
    let Ok(mut baseline) = baseline.lock() else {
        return Duration::ZERO;
    };
    let start = *baseline.get_or_insert(at);
    at.saturating_duration_since(start)
}

/// Sampled controls whose last value replaces an earlier one inside one
/// sample interval, like mouse movement.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum SampleKey {
    LeftStick,
    RightStick,
    LeftTrigger,
    RightTrigger,
}

fn sample_key(kind: &InstructionKind) -> Option<SampleKey> {
    use crate::input::gamepad::GamepadStick;
    match kind {
        InstructionKind::GamepadStick { stick, .. } => Some(match stick {
            GamepadStick::Left => SampleKey::LeftStick,
            GamepadStick::Right => SampleKey::RightStick,
        }),
        InstructionKind::GamepadTrigger { left: true, .. } => Some(SampleKey::LeftTrigger),
        InstructionKind::GamepadTrigger { left: false, .. } => Some(SampleKey::RightTrigger),
        _ => None,
    }
}

fn sample_times() -> &'static Mutex<std::collections::HashMap<SampleKey, Duration>> {
    static TIMES: OnceLock<Mutex<std::collections::HashMap<SampleKey, Duration>>> = OnceLock::new();
    TIMES.get_or_init(|| Mutex::new(std::collections::HashMap::new()))
}

const SAMPLE_INTERVAL: Duration = Duration::from_millis(16);

/// Queues an instruction from a source other than the input hook, on the
/// same timeline: a wait for the gap since the last recorded input, then the
/// instruction. Returns its id, or `None` when nothing is recording.
fn record_at(instr: Instruction, elapsed: Duration) -> Option<String> {
    if !RECORDING_ACTIVE.load(Ordering::Relaxed) {
        return None;
    }
    queue_at(instr, elapsed)
}

/// [`record_at`] without the active check, for closing what a source still
/// holds after the stop key already ended the recording.
fn queue_at(instr: Instruction, elapsed: Duration) -> Option<String> {
    let last_elapsed = LAST_ELAPSED.get_or_init(|| Mutex::new(None));
    let mut last = last_elapsed.lock().ok()?;
    let mut q = get_recording_queue().lock().ok()?;
    let id = instr.id.clone();
    let key = sample_key(&instr.kind);
    if let Some(key) = key {
        let mut samples = sample_times().lock().ok()?;
        let recent = samples
            .get(&key)
            .is_some_and(|at| elapsed.saturating_sub(*at) < SAMPLE_INTERVAL);
        if recent
            && let Some(back) = q.back_mut()
            && sample_key(&back.kind) == Some(key)
        {
            back.kind = instr.kind;
            *last = Some(elapsed.max(last.unwrap_or_default()));
            return Some(back.id.clone());
        }
        samples.insert(key, elapsed);
    }
    if let Some(prev) = *last
        && waits_allowed()
    {
        let ms = elapsed.saturating_sub(prev).as_secs_f64() * 1000.0;
        if ms > 0.0 {
            q.push_back(Instruction::new(InstructionKind::Wait(Value::number(ms))));
        }
    }
    *last = Some(elapsed.max(last.unwrap_or_default()));
    q.push_back(instr);
    Some(id)
}

/// Opens a span: `placeholder` holds its place in the timeline from `start`
/// until [`close_span`] gives it its final instruction.
fn open_span(placeholder: Instruction, start: Duration) -> Option<String> {
    let id = record_at(placeholder, start)?;
    OPEN_SPANS.fetch_add(1, Ordering::Relaxed);
    Some(id)
}

/// Replaces the span's placeholder (or removes it when `kind` is `None`).
/// Whatever comes next waits from the span's end, since the block it became
/// takes `length` to play.
fn close_span(id: &str, kind: Option<InstructionKind>, start: Duration, length: Duration) {
    // Atomic::try_update is newer than the workspace's minimum Rust version.
    #[allow(deprecated)]
    let _ = OPEN_SPANS.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_sub(1));
    if let Ok(mut q) = get_recording_queue().lock()
        && let Some(index) = q.iter().position(|i| i.id == id)
    {
        match kind {
            Some(kind) => q[index].kind = kind,
            None => {
                q.remove(index);
            }
        }
    }
    if let Ok(mut last) = LAST_ELAPSED.get_or_init(|| Mutex::new(None)).lock() {
        *last = Some(last.unwrap_or_default().max(start + length));
    }
}

/// Elapsed time since the session's first event, on whichever clock `ts` uses.
/// Negative deltas (clock steps, or out-of-order evdev device messages) clamp
/// to zero rather than corrupting the recording.
fn elapsed_since_session_start(ts: CaptureTimestamp) -> Duration {
    match ts {
        CaptureTimestamp::Now => {
            let now = Instant::now();
            let baseline = BASELINE_NOW.get_or_init(|| Mutex::new(None));
            let mut baseline = match baseline.lock() {
                Ok(g) => g,
                Err(_) => return Duration::ZERO,
            };
            let start = *baseline.get_or_insert(now);
            now.saturating_duration_since(start)
        }
        CaptureTimestamp::Hardware(now) => {
            let baseline = BASELINE_HW.get_or_init(|| Mutex::new(None));
            let mut baseline = match baseline.lock() {
                Ok(g) => g,
                Err(_) => return Duration::ZERO,
            };
            if let Some(start) = *baseline {
                let raw = now.duration_since(start).unwrap_or(Duration::ZERO);
                if let Ok(off) = HW_ELAPSED_OFFSET
                    .get_or_init(|| Mutex::new(Duration::ZERO))
                    .lock()
                {
                    raw + *off
                } else {
                    raw
                }
            } else {
                // Lazily initialise the hardware baseline on first event, using the
                // pre-anchored Instant-based elapsed as the offset for that gap.
                *baseline = Some(now);
                drop(baseline);
                let instant_elapsed = elapsed_since_session_start(CaptureTimestamp::Now);
                if let Ok(mut off) = HW_ELAPSED_OFFSET
                    .get_or_init(|| Mutex::new(Duration::ZERO))
                    .lock()
                {
                    *off = instant_elapsed;
                }
                instant_elapsed
            }
        }
    }
}

/// Whether a binding may fire through the ordinary hotkey paths (as opposed
/// to StopRecording, which only fires while recording, and trainer captures,
/// which need a live trainer generation).
fn hotkey_binding_active(binding: &HotkeyBinding, trainer_generation: u64) -> bool {
    !matches!(binding.action, HotkeyAction::StopRecording)
        && !(matches!(
            binding.action,
            HotkeyAction::CaptureExample | HotkeyAction::CaptureNegative
        ) && trainer_generation == 0)
}

fn check_hotkey(mods: u8, key_name: &str, trainer_generation: u64) -> Option<HotkeyAction> {
    if HOTKEYS_SUSPENDED.load(Ordering::Relaxed) {
        return None;
    }
    let table = HOTKEY_TABLE.get_or_init(|| RwLock::new(vec![]));
    if let Ok(bindings) = table.try_read() {
        for binding in bindings.iter() {
            // StopRecording is handled directly in start_grab_thread's
            // RECORDING_ACTIVE branch; skip it here or its unmodified key would
            // be swallowed system-wide whenever the app is running.
            if !hotkey_binding_active(binding, trainer_generation) {
                continue;
            }
            if binding.combo.modifiers == mods
                && crate::hotkey_types::key_names_match(&binding.combo.key, key_name)
            {
                return Some(binding.action.clone());
            }
        }
    }
    None
}

/// The action a modifier-only binding asks for at these held modifier bits:
/// the binding's key names one of the modifiers it requires, so whichever
/// modifier completes the set matches it, in any press order. Which side of
/// the keyboard the key is on is deliberately ignored: capture canonicalizes
/// sides (a right-Ctrl tap is stored as `LeftControl`), and the backends
/// don't report which side Meta is on at all. Pure, so the matching rules can
/// be tested without a hook.
fn modifier_only_action(
    bindings: &[HotkeyBinding],
    mods: u8,
    trainer_generation: u64,
) -> Option<HotkeyAction> {
    if HOTKEYS_SUSPENDED.load(Ordering::Relaxed) || mods == 0 {
        return None;
    }
    bindings
        .iter()
        .find(|binding| {
            hotkey_binding_active(binding, trainer_generation)
                && binding.combo.modifiers == mods
                && crate::hotkey_types::modifier_bit_for_key_name(&binding.combo.key) != 0
        })
        .map(|binding| binding.action.clone())
}

fn check_modifier_hotkey(mods: u8, trainer_generation: u64) -> Option<HotkeyAction> {
    let table = HOTKEY_TABLE.get_or_init(|| RwLock::new(vec![]));
    let bindings = table.try_read().ok()?;
    modifier_only_action(&bindings, mods, trainer_generation)
}

/// A modifier-only (``tap'') binding in progress: modifiers pressed and not
/// yet released, and the binding the currently held bits complete, if any.
///
/// Firing is deferred to the release that ends the tap, not the press that
/// completes the bits: on the press, a lone Super is indistinguishable from
/// the start of a Super+<key> chord (or an OS shortcut), and firing then
/// would swallow the Super that chord needs. The press therefore reaches the
/// focused app as usual; any non-modifier joining the gesture cancels the
/// candidate, and releasing a modifier with modifiers alone still down fires
/// it (swallowing that release, best-effort, so the OS doesn't also act on
/// the tap). Key repeats of a held modifier just re-press the same
/// normalized key and can't re-fire it.
#[derive(Default)]
struct ModifierTapTracker {
    /// Normalized keys of the current gesture, modifiers and others.
    keys: Vec<MacroKey>,
    /// The binding the held bits completed at the latest modifier press,
    /// with those bits. A later press recomputes it (extra modifiers can
    /// cancel it by changing the bits), a non-modifier press cancels it.
    candidate: Option<(HotkeyAction, u8)>,
}

impl ModifierTapTracker {
    fn clear(&mut self) {
        self.keys.clear();
        self.candidate = None;
    }

    fn press(&mut self, key: &MacroKey, candidate: Option<HotkeyAction>, mods: u8) {
        let key = crate::input::key_names::match_key(key);
        let is_modifier = key.is_modifier();
        if !self.keys.contains(&key) {
            self.keys.push(key);
        }
        self.candidate = if is_modifier {
            candidate.map(|action| (action, mods))
        } else {
            None
        };
    }

    /// On the release that ends a modifier-only tap, the action to fire.
    fn release(&mut self, key: &MacroKey) -> Option<(HotkeyAction, u8)> {
        let key = crate::input::key_names::match_key(key);
        let pure_modifiers = self.keys.iter().all(|k| k.is_modifier());
        if pure_modifiers && self.keys.contains(&key) {
            if let Some(candidate) = self.candidate.take() {
                self.clear();
                return Some(candidate);
            }
        }
        self.keys.retain(|k| k != &key);
        if self.keys.is_empty() {
            self.candidate = None;
        }
        None
    }
}

static MODIFIER_TAP: OnceLock<Mutex<ModifierTapTracker>> = OnceLock::new();

fn modifier_tap() -> &'static Mutex<ModifierTapTracker> {
    MODIFIER_TAP.get_or_init(|| Mutex::new(ModifierTapTracker::default()))
}

fn stop_key_of(bindings: &[HotkeyBinding]) -> Option<String> {
    bindings
        .iter()
        .find(|b| matches!(b.action, HotkeyAction::StopRecording))
        // A modifier can never be the stop key: pressing it mid-recording
        // (e.g. Shift for a capital) stopping the recording would be a trap,
        // and capture no longer offers modifier-only stop keys.
        .filter(|b| crate::hotkey_types::modifier_bit_for_key_name(&b.combo.key) == 0)
        .map(|b| b.combo.key.clone())
}

/// Looks up the configured `StopRecording` binding's key name, if any. It's
/// always combo-less (enforced at capture time), so matching only compares the key.
fn stop_recording_key() -> Option<String> {
    if HOTKEYS_SUSPENDED.load(Ordering::Relaxed) {
        return None;
    }
    let table = HOTKEY_TABLE.get_or_init(|| RwLock::new(vec![]));
    table
        .try_read()
        .ok()
        .and_then(|bindings| stop_key_of(&bindings))
}

/// Builds the same capture callback `start_grab_thread()` installs on the
/// platform's native hook, for a caller that has its own event source
/// instead (e.g. the Wine bridge, which gets real input from a native
/// Linux helper process rather than from `WH_KEYBOARD_LL`/`WH_MOUSE_LL`,
/// which don't see real host input under Wine). Identical recording-queue
/// bookkeeping and cursor tracking either way - this is the one place that
/// logic lives.
pub fn build_capture_callback()
-> Box<dyn FnMut(CaptureEvent, CaptureTimestamp) -> CaptureDecision + Send + 'static> {
    CAPTURE_EPOCH.get_or_init(Instant::now);
    Box::new(move |event: CaptureEvent, ts: CaptureTimestamp| {
        note_input(&event);
        broadcast_button_event(&event);
        // A key or button a rule took on its press keeps its release.
        let paired = key_rules::observe(&event);
        match &event {
            CaptureEvent::KeyPress(key) => {
                broadcast_key_event(key, true);
                update_held_modifier(key, true);
            }
            CaptureEvent::KeyRelease(key) => {
                broadcast_key_event(key, false);
                update_held_modifier(key, false);
                check_pending_record_start(key, HELD_MODS.load(Ordering::Relaxed));
            }
            _ => {}
        }

        // Always track the cursor so absolute recording and relative playback
        // have a baseline. A real position source wins; integrating deltas is
        // the fallback for platforms that report none.
        let prev_pos = get_last_mouse_pos();
        let absolute_pos = if RECORDING_ACTIVE.load(Ordering::Relaxed)
            && !RECORD_MOUSE_RELATIVE.load(Ordering::Relaxed)
            && matches!(event, CaptureEvent::MouseMoveRel(_, _))
        {
            backend::absolute_mouse_position()
        } else {
            None
        };
        match &event {
            CaptureEvent::MouseMoveRel(dx, dy) => {
                if let Some((x, y)) = absolute_pos {
                    set_last_mouse_pos(x as f64, y as f64);
                } else if let Some((lx, ly)) = prev_pos {
                    set_last_mouse_pos(lx + *dx as f64, ly + *dy as f64);
                }
            }
            CaptureEvent::MouseMoveAbs(x, y) => {
                set_last_mouse_pos(*x, *y);
            }
            _ => {}
        }

        if RECORDING_ACTIVE.load(Ordering::Relaxed) {
            // A tap begun before recording started must not fire on a
            // release that is now being recorded.
            if let Ok(mut tap) = modifier_tap().lock() {
                tap.clear();
            }
            // The configured (combo-less) StopRecording key stops recording.
            // Escape has no special status - it's just the shipped default binding.
            if let CaptureEvent::KeyPress(key) = &event {
                let is_stop_key = key.hotkey_name().is_some_and(|name| {
                    stop_recording_key().is_some_and(|configured| {
                        crate::hotkey_types::key_names_match(&configured, &name)
                    })
                });
                if is_stop_key {
                    RECORDING_ACTIVE.store(false, Ordering::Relaxed);
                    push_queue_signal(QueueSignal::Stop);
                    return CaptureDecision::Suppress;
                }
            }

            let elapsed = elapsed_since_session_start(ts);
            let absolute_event =
                absolute_pos.map(|(x, y)| CaptureEvent::MouseMoveAbs(x as f64, y as f64));
            let event_for_instruction = absolute_event.as_ref().unwrap_or(&event);
            let instr = capture_event_to_instruction(event_for_instruction, prev_pos);
            if let Some(instr) = instr {
                let last_elapsed = LAST_ELAPSED.get_or_init(|| Mutex::new(None));
                if let Ok(mut last) = last_elapsed.lock() {
                    let prev = *last;
                    *last = Some(elapsed.max(prev.unwrap_or_default()));
                    if let Ok(mut q) = get_recording_queue().lock() {
                        let is_mouse_move = matches!(
                            event_for_instruction,
                            CaptureEvent::MouseMoveRel(_, _) | CaptureEvent::MouseMoveAbs(_, _)
                        );
                        if is_mouse_move {
                            const MOUSE_SAMPLE_INTERVAL: Duration = Duration::from_millis(16);
                            let last_mouse_move =
                                LAST_RECORDED_MOUSE_MOVE.get_or_init(|| Mutex::new(None));
                            let elapsed_since_last = last_mouse_move
                                .lock()
                                .ok()
                                .and_then(|last| last.map(|last| elapsed.saturating_sub(last)));
                            let append = elapsed_since_last
                                .is_none_or(|delta| delta >= MOUSE_SAMPLE_INTERVAL)
                                || !matches!(
                                    q.back(),
                                    Some(last)
                                        if matches!(last.kind, InstructionKind::Token(InputToken::MoveMouse(_, _, _)))
                                );
                            if append {
                                let previous_was_mouse = matches!(
                                    q.back(),
                                    Some(last)
                                        if matches!(last.kind, InstructionKind::Token(InputToken::MoveMouse(_, _, _)))
                                );
                                let wait = if previous_was_mouse {
                                    elapsed_since_last
                                } else {
                                    prev.map(|last| elapsed.saturating_sub(last))
                                };
                                if let Some(wait) = wait.filter(|_| waits_allowed()) {
                                    let wait = wait.saturating_sub(MOUSE_PLAYBACK_OVERHEAD);
                                    if !wait.is_zero() {
                                        q.push_back(Instruction::new(InstructionKind::Wait(
                                            Value::number(wait.as_secs_f64() * 1000.0),
                                        )));
                                    }
                                }
                                q.push_back(instr);
                                if let Ok(mut last) = last_mouse_move.lock() {
                                    *last = Some(elapsed);
                                }
                            } else if let Some(last) = q.back_mut().filter(|last| {
                                matches!(
                                    last.kind,
                                    InstructionKind::Token(InputToken::MoveMouse(_, _, _))
                                )
                            }) {
                                *last = instr;
                            }
                        } else {
                            if let Some(prev_elapsed) = prev.filter(|_| waits_allowed()) {
                                let elapsed_ms =
                                    elapsed.saturating_sub(prev_elapsed).as_secs_f64() * 1000.0;
                                if elapsed_ms > 0.0 {
                                    q.push_back(Instruction::new(InstructionKind::Wait(
                                        Value::number(elapsed_ms),
                                    )));
                                }
                            }
                            q.push_back(instr);
                        }
                    }
                }
            }

            return paired.unwrap_or(CaptureDecision::Passthrough);
        }

        // Hotkey detection (only when not recording), against the physical
        // keys the backend reports - no OS-level hotkey registration involved.
        // A plain key completes a binding by name, as before. A modifier
        // press only *arms* a modifier-only binding (see ModifierTapTracker):
        // it fires on its release if no other key joined the gesture.
        if let CaptureEvent::KeyPress(key) = &event {
            let mods = HELD_MODS.load(Ordering::Relaxed);
            let generation = TRAINER_GENERATION.load(Ordering::Acquire);
            if key.is_modifier() {
                let candidate = check_modifier_hotkey(mods, generation);
                if let Ok(mut tap) = modifier_tap().lock() {
                    tap.press(key, candidate, mods);
                }
            } else {
                if let Ok(mut tap) = modifier_tap().lock() {
                    tap.press(key, None, mods);
                }
                if let Some(action) = key
                    .hotkey_name()
                    .and_then(|name| check_hotkey(mods, &name, generation))
                {
                    backend::note_hotkey_matched();
                    match action {
                        HotkeyAction::CaptureExample | HotkeyAction::CaptureNegative => {
                            push_queue_signal(QueueSignal::TrainerCapture {
                                negative: action == HotkeyAction::CaptureNegative,
                                generation,
                                pressed: Instant::now(),
                            });
                        }
                        HotkeyAction::StartRecordingImmediate => {
                            arm_pending_record_start(mods, key.clone())
                        }
                        _ => push_queue_signal(QueueSignal::Hotkey(action)),
                    }
                    // Swallow the trigger so the combo doesn't also reach
                    // whatever has focus; backends suppress the key-up too.
                    return CaptureDecision::Suppress;
                }
            }
        }

        if let CaptureEvent::KeyRelease(key) = &event {
            let fired = if HOTKEYS_SUSPENDED.load(Ordering::Relaxed) {
                if let Ok(mut tap) = modifier_tap().lock() {
                    tap.clear();
                }
                None
            } else {
                modifier_tap()
                    .lock()
                    .ok()
                    .and_then(|mut tap| tap.release(key))
            };
            if let Some((action, mods)) = fired {
                backend::note_hotkey_matched();
                match action {
                    HotkeyAction::CaptureExample | HotkeyAction::CaptureNegative => {
                        push_queue_signal(QueueSignal::TrainerCapture {
                            negative: action == HotkeyAction::CaptureNegative,
                            generation: TRAINER_GENERATION.load(Ordering::Acquire),
                            pressed: Instant::now(),
                        });
                    }
                    HotkeyAction::StartRecordingImmediate => {
                        if HELD_MODS.load(Ordering::Relaxed) & mods == 0 {
                            // The whole combo is already up: start now (the
                            // pending-start check only runs on a release).
                            push_queue_signal(QueueSignal::Hotkey(
                                HotkeyAction::StartRecordingImmediate,
                            ));
                        } else {
                            arm_pending_record_start_released(mods, key.clone());
                        }
                    }
                    _ => push_queue_signal(QueueSignal::Hotkey(action)),
                }
                // Swallow the release that completed the tap, so the OS
                // doesn't also act on it (e.g. opening the Start menu for a
                // lone Super). The press already reached the focused app;
                // that is the unavoidable cost of telling a tap from a chord.
                return CaptureDecision::Suppress;
            }
        }

        if let Some(decision) = paired {
            return decision;
        }
        // While the UI captures a new combo, every key has to reach it.
        if HOTKEYS_SUSPENDED.load(Ordering::Relaxed) {
            return CaptureDecision::Passthrough;
        }
        key_rules::decide(&event, HELD_MODS.load(Ordering::Relaxed))
    })
}

pub fn start_grab_thread() {
    static STARTED: OnceLock<()> = OnceLock::new();
    STARTED.get_or_init(|| {
        backend::start_capture(build_capture_callback());
    });
}

/// `prev_pos` is the tracked absolute cursor position from just before this
/// event was applied (see `build_capture_callback`) - used to convert
/// between relative deltas and absolute coordinates, whichever the event
/// itself isn't already expressed in, based on `RECORD_MOUSE_RELATIVE`.
/// Mouse movement is dropped entirely unless `RECORD_MOUSE_MOVEMENT` is set.
fn key_value(key: &MacroKey) -> Value {
    Value::Text {
        value: crate::input::key_names::key_name(key),
    }
}

fn capture_event_to_instruction(
    event: &CaptureEvent,
    prev_pos: Option<(f64, f64)>,
) -> Option<Instruction> {
    Some(Instruction::new(match event {
        CaptureEvent::KeyPress(key) => {
            InstructionKind::Token(InputToken::Key(key_value(key), Direction::Press))
        }
        CaptureEvent::KeyRelease(key) => {
            InstructionKind::Token(InputToken::Key(key_value(key), Direction::Release))
        }
        CaptureEvent::ButtonPress(btn) => {
            InstructionKind::Token(InputToken::Button(btn.clone(), Direction::Press))
        }
        CaptureEvent::ButtonRelease(btn) => {
            InstructionKind::Token(InputToken::Button(btn.clone(), Direction::Release))
        }
        CaptureEvent::Scroll(h, v) => {
            if *v != 0 {
                InstructionKind::Token(InputToken::Scroll(Value::number(*v as f64), Axis::Vertical))
            } else if *h != 0 {
                InstructionKind::Token(InputToken::Scroll(
                    Value::number(*h as f64),
                    Axis::Horizontal,
                ))
            } else {
                return None;
            }
        }
        CaptureEvent::MouseMoveRel(dx, dy) => {
            if !RECORD_MOUSE_MOVEMENT.load(Ordering::Relaxed) {
                return None;
            }
            if *dx == 0 && *dy == 0 {
                return None;
            }
            if RECORD_MOUSE_RELATIVE.load(Ordering::Relaxed) {
                InstructionKind::Token(InputToken::MoveMouse(
                    Value::number(*dx as f64),
                    Value::number(*dy as f64),
                    Coordinate::Rel,
                ))
            } else {
                // Backends without an absolute event position build one by
                // walking this delta against the tracked cursor position.
                // Without a seeded baseline yet, there's nothing to add the
                // delta onto - drop rather than record a bogus position.
                let (x, y) = prev_pos?;
                InstructionKind::Token(InputToken::MoveMouse(
                    Value::number(x + *dx as f64),
                    Value::number(y + *dy as f64),
                    Coordinate::Abs,
                ))
            }
        }
        CaptureEvent::MouseMoveAbs(x, y) => {
            if !RECORD_MOUSE_MOVEMENT.load(Ordering::Relaxed) {
                return None;
            }
            if RECORD_MOUSE_RELATIVE.load(Ordering::Relaxed) {
                let (px, py) = prev_pos?;
                let (dx, dy) = (*x - px, *y - py);
                if dx == 0.0 && dy == 0.0 {
                    return None;
                }
                InstructionKind::Token(InputToken::MoveMouse(
                    Value::number(dx),
                    Value::number(dy),
                    Coordinate::Rel,
                ))
            } else {
                InstructionKind::Token(InputToken::MoveMouse(
                    Value::number(*x),
                    Value::number(*y),
                    Coordinate::Abs,
                ))
            }
        }
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hotkey_types::{MOD_CTRL, MOD_SHIFT};

    #[test]
    fn lone_modifier_bindings_match_the_held_bits() {
        use crate::hotkey_types::{HotkeyBinding, KeyCombo, MOD_META};
        set_hotkeys_suspended(false);
        let meta_tap = HotkeyBinding {
            action: HotkeyAction::RunMacro,
            combo: KeyCombo {
                modifiers: MOD_META,
                key: "MetaLeft".into(),
            },
        };
        let meta_t = HotkeyBinding {
            action: HotkeyAction::Undo,
            combo: KeyCombo {
                modifiers: MOD_META,
                key: "KeyT".into(),
            },
        };
        let bindings = vec![meta_t, meta_tap];
        // A lone Super press (only the Meta bit held) matches the tap, and
        // nothing else matches it: no bits held, extra bits, or a plain key.
        assert_eq!(
            modifier_only_action(&bindings, MOD_META, 0),
            Some(HotkeyAction::RunMacro)
        );
        assert_eq!(modifier_only_action(&bindings, 0, 0), None);
        assert_eq!(
            modifier_only_action(&bindings, MOD_META | MOD_CTRL, 0),
            None
        );
        set_hotkeys_suspended(true);
        assert_eq!(modifier_only_action(&bindings, MOD_META, 0), None);
        set_hotkeys_suspended(false);
    }

    #[test]
    fn modifier_tap_fires_on_release_not_on_press_or_chord() {
        use crate::hotkey_types::MOD_META;
        let mut tap = ModifierTapTracker::default();
        // Lone Super: press arms, release fires once with the press-time bits.
        tap.press(&MacroKey::Meta, Some(HotkeyAction::RunMacro), MOD_META);
        assert_eq!(
            tap.release(&MacroKey::Meta),
            Some((HotkeyAction::RunMacro, MOD_META))
        );
        // A release with nothing armed does not fire again.
        assert_eq!(tap.release(&MacroKey::Meta), None);

        // Super then a letter is a chord: the letter cancels the candidate,
        // neither release fires, and a fresh tap afterwards still works.
        tap.press(&MacroKey::Meta, Some(HotkeyAction::RunMacro), MOD_META);
        tap.press(&MacroKey::Unicode('t'), None, MOD_META);
        assert_eq!(tap.release(&MacroKey::Unicode('t')), None);
        assert_eq!(tap.release(&MacroKey::Meta), None);
        tap.press(&MacroKey::Meta, Some(HotkeyAction::RunMacro), MOD_META);
        assert_eq!(
            tap.release(&MacroKey::Meta),
            Some((HotkeyAction::RunMacro, MOD_META))
        );

        // An extra modifier whose bits complete no binding cancels a lone
        // candidate; releasing it does not resurrect the lone tap.
        tap.press(&MacroKey::Meta, Some(HotkeyAction::RunMacro), MOD_META);
        tap.press(&MacroKey::LControl, None, MOD_META | MOD_CTRL);
        assert_eq!(tap.release(&MacroKey::LControl), None);
        assert_eq!(tap.release(&MacroKey::Meta), None);

        // A chord tap: the press that completes the bits arms it, and the
        // first release (either modifier) fires it.
        tap.press(&MacroKey::LControl, None, MOD_CTRL);
        tap.press(
            &MacroKey::Meta,
            Some(HotkeyAction::Undo),
            MOD_CTRL | MOD_META,
        );
        assert_eq!(
            tap.release(&MacroKey::Meta),
            Some((HotkeyAction::Undo, MOD_CTRL | MOD_META))
        );
        assert_eq!(tap.release(&MacroKey::LControl), None);

        // Key repeats of a held modifier stay one press; holding a letter
        // through a Super press makes the Super release a chord release.
        tap.press(&MacroKey::Meta, Some(HotkeyAction::RunMacro), MOD_META);
        tap.press(&MacroKey::Meta, Some(HotkeyAction::RunMacro), MOD_META);
        assert_eq!(
            tap.release(&MacroKey::Meta),
            Some((HotkeyAction::RunMacro, MOD_META))
        );
        tap.press(&MacroKey::Unicode('t'), None, 0);
        tap.press(&MacroKey::Meta, Some(HotkeyAction::RunMacro), MOD_META);
        assert_eq!(tap.release(&MacroKey::Meta), None);
        assert_eq!(tap.release(&MacroKey::Unicode('t')), None);
    }

    #[test]
    fn a_modifier_stop_key_is_never_the_stop_key() {
        use crate::hotkey_types::{HotkeyBinding, KeyCombo};
        let stop = |key: &str| {
            vec![HotkeyBinding {
                action: HotkeyAction::StopRecording,
                combo: KeyCombo {
                    modifiers: 0,
                    key: key.into(),
                },
            }]
        };
        assert_eq!(stop_key_of(&stop("Escape")).unwrap(), "Escape");
        assert_eq!(stop_key_of(&stop("MetaLeft")), None);
        assert_eq!(stop_key_of(&stop("LeftShift")), None);
        assert_eq!(stop_key_of(&[]), None);
    }

    #[test]
    fn releasing_one_shift_keeps_the_other_in_hotkey_state() {
        let mut held = HeldModifiers::default();
        assert_eq!(held.update(&MacroKey::LShift, true), MOD_SHIFT);
        assert_eq!(held.update(&MacroKey::LShift, true), MOD_SHIFT);
        assert_eq!(held.update(&MacroKey::RShift, true), MOD_SHIFT);
        assert_eq!(held.update(&MacroKey::LShift, false), MOD_SHIFT);
        assert_eq!(held.update(&MacroKey::RShift, false), 0);
    }

    #[test]
    fn generic_modifier_aliases_and_independent_families_share_state() {
        let mut held = HeldModifiers::default();
        held.update(&MacroKey::Control, true);
        assert_eq!(held.update(&MacroKey::RShift, true), MOD_CTRL | MOD_SHIFT);
        assert_eq!(held.update(&MacroKey::LControl, false), MOD_SHIFT);
        assert_eq!(held.update(&MacroKey::RShift, false), 0);
    }

    #[test]
    fn touch_spans_and_other_sources_share_one_timeline() {
        use crate::input::touch::TouchContact;
        let ms = Duration::from_millis;
        let key = |name: &str| {
            Instruction::new(InstructionKind::Token(InputToken::Key(
                Value::text(name),
                Direction::Press,
            )))
        };
        reset_timing();
        get_recording_queue().lock().unwrap().clear();
        RECORDING_ACTIVE.store(true, Ordering::Relaxed);
        record_at(key("A"), ms(100));
        touch::record_frame(ms(200), vec![TouchContact { id: 0, x: 5, y: 5 }]);
        // Inside the open gesture: replays right after it, so no wait.
        record_at(key("B"), ms(250));
        touch::record_frame(ms(300), vec![]);
        record_at(key("C"), ms(400));
        // A gesture still down when recording stops is closed, not lost.
        touch::record_frame(ms(500), vec![TouchContact { id: 0, x: 5, y: 5 }]);
        finish_sources();
        RECORDING_ACTIVE.store(false, Ordering::Relaxed);
        let queue: Vec<_> = get_recording_queue().lock().unwrap().drain(..).collect();
        let shape: Vec<String> = queue
            .iter()
            .map(|i| match &i.kind {
                InstructionKind::Wait(Value::Number { value }) => format!("wait {value}"),
                InstructionKind::Token(InputToken::Key(Value::Text { value }, _)) => value.clone(),
                InstructionKind::TouchSequence { sequence, .. } => {
                    let Value::Text { value } = sequence.as_ref() else {
                        return "bad".into();
                    };
                    let parsed = crate::input::touch::TouchSequence::parse(value).unwrap();
                    format!("touch {}", parsed.frames.last().unwrap().at_ms)
                }
                other => format!("{other:?}"),
            })
            .collect();
        assert_eq!(
            shape,
            [
                "wait 100",
                "A",
                "wait 100",
                "touch 100",
                "B",
                "wait 100",
                "C",
                "wait 100",
                "touch 1"
            ]
        );
        assert!(waits_allowed());
    }
}
