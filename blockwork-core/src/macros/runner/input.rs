//! The input blocks: typing, keys, mouse buttons, moves and scrolls.

use super::controller::{NO_OBSERVATION, Observed, Session};
use super::pad::{Control, Pad};
use super::*;
use crate::input::gamepad::{GamepadPulseMode, GamepadState, GamepadSteerSticks, GamepadStick};

/// In a combo, plain Shift means the left one.
fn normalize_modifier_key(key: MacroKey) -> MacroKey {
    match key {
        MacroKey::Shift => MacroKey::LShift,
        _ => key,
    }
}

fn shift_is_pressed(keys: &[MacroKey]) -> bool {
    keys.iter()
        .any(|k| matches!(k, MacroKey::Shift | MacroKey::LShift | MacroKey::RShift))
}

/// Waits between typed characters, scaled by playback speed. Returns true if
/// the run was stopped.
fn wait_for_typing(ctx: &mut ExecCtx, ms: f64) -> bool {
    let actual = (ms / ctx.speed_multiplier).max(0.0);
    if host_clock::enabled() {
        ctx.host_time_ms += actual;
        let flag = ctx.stop_flag.clone();
        let should_stop = move || flag.as_ref().is_some_and(stop_requested);
        return !host_clock::wait_until(ctx.host_time_ms, &should_stop);
    }
    sleep_unless_stopped(ctx, ms)
}

/// Runs one input token. `Some(flow)` ends the strand with it; `None` goes
/// on to the next block.
pub(super) fn run_token(
    token: &InputToken,
    ins: &Instruction,
    ctx: &mut ExecCtx,
    depth: u32,
) -> Result<Option<Flow>, String> {
    match token {
        InputToken::Text(token) => {
            let text = match ctx.resolve(&token.text, depth).and_then(|v| v.eval_text()) {
                Ok(t) => t,
                Err(e) => {
                    soft_fail(ctx, &ins.id, "Type text", e)?;
                    return Ok(None);
                }
            };
            let speed = match &token.speed {
                Some(speed) => {
                    let ms = match ctx
                        .resolve(&speed.value, depth)
                        .and_then(|v| v.eval_number())
                    {
                        Ok(ms) => ms.max(0.0),
                        Err(e) => {
                            soft_fail(ctx, &ins.id, "Type text", e)?;
                            return Ok(None);
                        }
                    };
                    Some(speed.per_character_ms(ms, text.chars().count()))
                }
                None => None,
            };
            if let Some(delay_ms) = speed {
                for c in text.chars() {
                    let mut em = match ctx.emulator.lock() {
                        Ok(guard) => guard,
                        Err(err) => {
                            warn!("Failed to lock emulator mutex: {}", err);
                            return Ok(Some(Flow::Normal));
                        }
                    };
                    let mut buf = [0; 4];
                    let letter = c.encode_utf8(&mut buf);
                    if let Err(err) = em.text(letter) {
                        warn!("Failed to type text '{}': {}", letter, err);
                    }
                    drop(em);
                    if delay_ms > 0.0 && wait_for_typing(ctx, delay_ms) {
                        return Ok(Some(Flow::Normal));
                    }
                }
                return Ok(None);
            }
            let mut em = match ctx.emulator.lock() {
                Ok(guard) => guard,
                Err(err) => {
                    warn!("Failed to lock emulator mutex: {}", err);
                    return Ok(Some(Flow::Normal));
                }
            };
            if let Err(err) = em.text(&text) {
                warn!("Failed to type text '{}': {}", text, err);
            }
        }
        InputToken::Key(key, direction) => {
            let text = match ctx.resolve(key, depth).and_then(|v| v.eval_text()) {
                Ok(t) => t,
                Err(e) => {
                    soft_fail(ctx, &ins.id, "Key", e)?;
                    return Ok(None);
                }
            };
            let mut keys: Vec<MacroKey> = crate::input::key_names::parse_key_combo(&text)
                .into_iter()
                .map(normalize_modifier_key)
                .collect();
            // In a combo, `Control+A` means the A key; Shift is
            // added only when the combo names it.
            if keys.len() > 1 {
                for key in &mut keys {
                    if let MacroKey::Unicode(c) = key {
                        *c = c.to_ascii_lowercase();
                    }
                }
            }
            if keys.is_empty() {
                soft_fail(ctx, &ins.id, "Key", format!("no key in '{text}'"))?;
                return Ok(None);
            }
            let mut em = match ctx.emulator.lock() {
                Ok(guard) => guard,
                Err(err) => {
                    warn!("Failed to lock emulator mutex: {}", err);
                    return Ok(Some(Flow::Normal));
                }
            };
            // Press in order, release in reverse, like a typed chord.
            let press = !matches!(direction, Direction::Release);
            let release = !matches!(direction, Direction::Press);
            let mut errors = Vec::new();
            let mut emit = |key: &MacroKey, dir: Direction, pressed_keys: &mut Vec<MacroKey>| {
                let key_for_event = match (key, &dir) {
                    (MacroKey::Unicode(c), Direction::Click)
                        if shift_is_pressed(pressed_keys) && c.is_ascii_lowercase() =>
                    {
                        MacroKey::Unicode(c.to_ascii_uppercase())
                    }
                    _ => key.clone(),
                };
                match em.key(key_for_event, dir.clone()) {
                    Ok(()) => match dir {
                        Direction::Press => {
                            if !pressed_keys.contains(key) {
                                pressed_keys.push(key.clone());
                            }
                        }
                        Direction::Release => pressed_keys.retain(|k| k != key),
                        Direction::Click => {}
                    },
                    Err(err) => errors.push(format!("{key:?} ({dir:?}): {err}")),
                }
            };
            if keys.len() == 1 {
                emit(&keys[0], direction.clone(), ctx.pressed_keys);
            } else {
                if press {
                    for key in &keys {
                        emit(key, Direction::Press, ctx.pressed_keys);
                    }
                }
                if release {
                    for key in keys.iter().rev() {
                        emit(key, Direction::Release, ctx.pressed_keys);
                    }
                }
            }
            // Finish the release sequence before reporting a failed
            // key; Try/Catch may leave this block immediately.
            drop(em);
            if !errors.is_empty() {
                soft_fail(ctx, &ins.id, "Key", errors.join("; "))?;
            }
        }
        InputToken::Raw(keycode, direction) => {
            let mut em = match ctx.emulator.lock() {
                Ok(guard) => guard,
                Err(err) => {
                    warn!("Failed to lock emulator mutex: {}", err);
                    return Ok(Some(Flow::Normal));
                }
            };
            if let Err(err) = em.raw_keycode(*keycode, direction.clone()) {
                warn!("Failed to emit raw keycode {}: {}", keycode, err);
            }
        }
        InputToken::Button(button, direction) => {
            let mut em = match ctx.emulator.lock() {
                Ok(guard) => guard,
                Err(err) => {
                    warn!("Failed to lock emulator mutex: {}", err);
                    return Ok(Some(Flow::Normal));
                }
            };
            match em.button(button.clone(), direction.clone()) {
                Ok(()) => match direction {
                    Direction::Press => {
                        if !ctx.pressed_buttons.contains(button) {
                            ctx.pressed_buttons.push(button.clone());
                        }
                    }
                    Direction::Release => ctx.pressed_buttons.retain(|b| b != button),
                    // Press+release in one call - nothing left held.
                    Direction::Click => {}
                },
                Err(err) => {
                    warn!(
                        "Failed to click button {:?} ({:?}): {}",
                        button, direction, err
                    );
                }
            }
        }
        InputToken::MoveMouse(x, y, coordinate) => {
            let x = match ctx.resolve(x, depth).and_then(|v| v.eval_number()) {
                Ok(v) => v.round() as i32,
                Err(e) => {
                    soft_fail(ctx, &ins.id, "Move mouse", e)?;
                    return Ok(None);
                }
            };
            let y = match ctx.resolve(y, depth).and_then(|v| v.eval_number()) {
                Ok(v) => v.round() as i32,
                Err(e) => {
                    soft_fail(ctx, &ins.id, "Move mouse", e)?;
                    return Ok(None);
                }
            };
            let mut em = match ctx.emulator.lock() {
                Ok(guard) => guard,
                Err(err) => {
                    warn!("Failed to lock emulator mutex: {}", err);
                    return Ok(Some(Flow::Normal));
                }
            };
            let result = match coordinate {
                Coordinate::Rel => em.move_mouse_rel(x, y),
                Coordinate::Abs => crate::screen::origin().and_then(|(ox, oy)| {
                    em.move_mouse_abs(x + ox.round() as i32, y + oy.round() as i32)
                }),
            };
            if let Err(err) = result {
                warn!("Failed to move mouse ({}, {}): {}", x, y, err);
            }
        }
        InputToken::Scroll(amount, axis) => {
            let amount = match ctx.resolve(amount, depth).and_then(|v| v.eval_number()) {
                Ok(v) => v.round() as i32,
                Err(e) => {
                    soft_fail(ctx, &ins.id, "Scroll", e)?;
                    return Ok(None);
                }
            };
            let mut em = match ctx.emulator.lock() {
                Ok(guard) => guard,
                Err(err) => {
                    warn!("Failed to lock emulator mutex: {}", err);
                    return Ok(Some(Flow::Normal));
                }
            };
            if let Err(err) = em.scroll(amount, axis.clone()) {
                warn!("Failed to scroll by {}: {}", amount, err);
            }
        }
    }
    Ok(None)
}

/// Native contact sequences are preflighted in full before the first event.
pub(super) fn run_extended(ins: &Instruction, ctx: &mut ExecCtx, depth: u32) -> Result<(), String> {
    if is_gamepad_hold(&ins.kind) {
        return run_gamepad(ins, ctx, depth);
    }
    if host_clock::enabled() {
        return Err("Native touch is not supported by the synchronous host clock".into());
    }
    use crate::input::touch::{Gesture, TouchGestureKind as G, TouchSequence};
    let number = |ctx: &mut ExecCtx, v: &Value| ctx.resolve(v, depth)?.eval_number();
    let (sequence, normalized, monitor) = match &ins.kind {
        InstructionKind::TouchGesture {
            gesture,
            fingers,
            x,
            y,
            end_x,
            end_y,
            duration,
            span,
            amount,
            normalized,
            monitor,
        } => {
            let x = number(ctx, x)?;
            let y = number(ctx, y)?;
            let factor = if *normalized { 10000.0 } else { 1.0 };
            let sequence = Gesture {
                kind: *gesture,
                fingers: *fingers,
                x: x * factor,
                y: y * factor,
                end_x: if *gesture == G::Swipe {
                    number(ctx, end_x)? * factor
                } else {
                    x * factor
                },
                end_y: if *gesture == G::Swipe {
                    number(ctx, end_y)? * factor
                } else {
                    y * factor
                },
                duration_ms: number(ctx, duration)?,
                span: if *fingers > 1 || matches!(gesture, G::Pinch | G::Rotate) {
                    number(ctx, span)? * factor
                } else {
                    0.0
                },
                amount: if matches!(gesture, G::Pinch | G::Rotate) {
                    number(ctx, amount)?
                } else {
                    1.0
                },
            }
            .sequence()?;
            (sequence, *normalized, *monitor)
        }
        InstructionKind::TouchSequence {
            sequence,
            normalized,
            monitor,
        } => (
            TouchSequence::parse(&ctx.resolve(sequence, depth)?.eval_text()?)?,
            *normalized,
            *monitor,
        ),
        _ => return Ok(()),
    };
    let monitors = crate::screen::monitors();
    let bounds = *monitors
        .get(monitor as usize)
        .ok_or("Touch target monitor isn't available")?;
    let sequence = crate::input::touch_playback::map_to_screen(&sequence, normalized, bounds)?;
    let flag = ctx.stop_flag.clone();
    let macro_id = ctx.source.macro_id.clone();
    let mut geometry_checked = Instant::now();
    crate::input::touch_playback::play(
        &sequence,
        Arc::clone(&ctx.emulator),
        ctx.speed_multiplier,
        || {
            if flag.as_ref().is_some_and(stop_requested)
                || crate::macros::debug::is_paused(&macro_id)
            {
                return true;
            }
            if geometry_checked.elapsed() > Duration::from_millis(250) {
                geometry_checked = Instant::now();
                return crate::screen::monitors()
                    .get(monitor as usize)
                    .is_none_or(|now| {
                        now.x != bounds.x
                            || now.y != bounds.y
                            || now.width != bounds.width
                            || now.height != bounds.height
                    });
            }
            false
        },
    )
}

/// The blocks that keep a control as they set it.
pub(super) fn is_gamepad_hold(kind: &InstructionKind) -> bool {
    matches!(
        kind,
        InstructionKind::GamepadButton { .. }
            | InstructionKind::GamepadStick { .. }
            | InstructionKind::GamepadTrigger { .. }
            | InstructionKind::ResetGamepad
    )
}

pub(super) fn is_gamepad_pulse(kind: &InstructionKind) -> bool {
    matches!(
        kind,
        InstructionKind::GamepadButtonPulse { .. }
            | InstructionKind::GamepadStickPulse { .. }
            | InstructionKind::GamepadTriggerPulse { .. }
    )
}

/// Runs a controller block whose failure ends the strand: steering, pulses,
/// and holds inside Run within. `None` for any other block.
pub(super) fn run_strict_gamepad(
    kind: &InstructionKind,
    ctx: &mut ExecCtx,
    depth: u32,
) -> Option<Result<(), String>> {
    type Run = fn(&InstructionKind, &mut ExecCtx, u32) -> Result<(), String>;
    let (name, run): (_, Run) = if matches!(kind, InstructionKind::GamepadSteer { .. }) {
        ("steering", run_gamepad_steer)
    } else if is_gamepad_pulse(kind) {
        ("pulse", run_gamepad_pulse)
    } else if ctx.deadline.limit().is_some() && is_gamepad_hold(kind) {
        ("hold", run_session_hold)
    } else {
        return None;
    };
    let result = match &ctx.input_unavailable {
        Some(reason) => Err(reason.clone()),
        None => run(kind, ctx, depth),
    };
    Some(result.map_err(|error| format!("Controller {name}: {error}")))
}

/// Whether a block only changes the pad steering shares, without a wait. Like
/// steering, it leaves a picture taken meanwhile good enough to use.
pub(super) fn shares_steering(kind: &InstructionKind, in_run_within: bool) -> bool {
    match kind {
        InstructionKind::GamepadButtonPulse { mode, .. }
        | InstructionKind::GamepadStickPulse { mode, .. }
        | InstructionKind::GamepadTriggerPulse { mode, .. } => *mode != GamepadPulseMode::Alone,
        _ => in_run_within && is_gamepad_hold(kind),
    }
}

fn run_gamepad_pulse(kind: &InstructionKind, ctx: &mut ExecCtx, depth: u32) -> Result<(), String> {
    require_controller_clock()?;
    if ctx.gamepad.as_ref().is_some_and(|lease| lease.is_active()) {
        return Err(
            "A controller pulse needs its own lease; end held controller input first".into(),
        );
    }
    let (control, duration, guard_observation, mode) = match kind {
        InstructionKind::GamepadButtonPulse {
            button,
            duration,
            guard_observation,
            mode,
            release,
        } => (
            Control::Button(*button, !release),
            duration,
            *guard_observation,
            *mode,
        ),
        InstructionKind::GamepadStickPulse {
            stick,
            x,
            y,
            duration,
            guard_observation,
            mode,
        } => {
            let (x, y) = stick_position(ctx, depth, x, y)?;
            (
                Control::Stick(*stick, x, y),
                duration,
                *guard_observation,
                *mode,
            )
        }
        InstructionKind::GamepadTriggerPulse {
            left,
            amount,
            duration,
            guard_observation,
            mode,
        } => {
            let amount = trigger_amount(ctx, depth, amount)?;
            (
                Control::Trigger {
                    left: *left,
                    amount,
                },
                duration,
                *guard_observation,
                *mode,
            )
        }
        _ => unreachable!("only controller pulse blocks use bounded controller output"),
    };
    let duration =
        Duration::from_secs_f64(controller_number(ctx, depth, duration, 1.0, 1000.0)? / 1000.0);
    if mode != GamepadPulseMode::Alone {
        return change_pad(ctx, |pad| {
            pad.pulse(control, mode == GamepadPulseMode::Urgent, duration)
        });
    }
    if matches!(control, Control::Button(_, false)) {
        return Err(
            "A pulse on its own holds nothing to let go of: set it to run with other input".into(),
        );
    }
    let mut state = GamepadState::default();
    control.apply(&mut state);
    if ctx.controller.is_some() {
        if !guard_observation {
            return Err("Enable Observed window focused to pulse during steering".into());
        }
        let (fresh, _) = take_observation(ctx).unzip();
        let session = ctx.controller.as_mut().unwrap();
        return session.respond(state, fresh, duration);
    }
    let (focus, observed_until) = if guard_observation {
        let (_, worker) = ctx
            .observation
            .as_mut()
            .ok_or("Observe the window before pulsing the controller")?;
        let (fresh_until, check) = worker.focus_check()?;
        let stop = &ctx.stop_flag;
        let budget = ctx
            .deadline
            .within(Deadline::at(fresh_until))
            .limit()
            .unwrap();
        let guard = crate::input::focus_guard::FocusGuard::arm(check, budget, || {
            stop.as_ref().is_some_and(stop_requested)
        })?;
        (Some(guard), Deadline::at(fresh_until))
    } else {
        (None, Deadline::unbounded())
    };
    let cancelled = || {
        ctx.stop_flag.as_ref().is_some_and(stop_requested)
            || crate::macros::debug::is_paused(&ctx.source.macro_id)
            || !crate::config::load_settings()
                .virtual_gamepad_enabled
                .unwrap_or(false)
    };
    crate::input::virtual_gamepad::pulse(
        Arc::clone(&ctx.emulator),
        state,
        observed_until
            .within(Deadline::at(Instant::now() + duration))
            .limit()
            .unwrap(),
        ctx.deadline,
        focus.as_ref().map(|guard| &guard.state),
        cancelled,
    )
}

fn run_gamepad_steer(kind: &InstructionKind, ctx: &mut ExecCtx, depth: u32) -> Result<(), String> {
    require_controller_clock()?;
    let InstructionKind::GamepadSteer {
        left_x,
        left_y,
        right_x,
        right_y,
        sticks,
    } = kind
    else {
        unreachable!()
    };
    let mut steered = Vec::with_capacity(2);
    if *sticks != GamepadSteerSticks::Right {
        steered.push((
            GamepadStick::Left,
            stick_position(ctx, depth, left_x, left_y)?,
        ));
    }
    if *sticks != GamepadSteerSticks::Left {
        steered.push((
            GamepadStick::Right,
            stick_position(ctx, depth, right_x, right_y)?,
        ));
    }
    let steer = |pad: &mut Pad, until| {
        for (stick, position) in steered {
            pad.steer(stick, position, until);
        }
    };
    let fresh = take_observation(ctx);
    if let Some(session) = &mut ctx.controller {
        return session.steer(fresh.map(|(observed, _)| observed), steer);
    }
    let (observed, focus) = fresh.ok_or(NO_OBSERVATION)?;
    let mut pad = Pad::default();
    steer(&mut pad, observed.valid_until);
    start_session(ctx, pad, observed, focus)?;
    if let Some(session) = &mut ctx.controller {
        session.forget_observation();
    }
    Ok(())
}

/// The last Observe window's picture, if no block has taken it yet.
fn take_observation(
    ctx: &mut ExecCtx,
) -> Option<(
    Arc<Observed>,
    impl Fn() -> Result<(), String> + Send + 'static,
)> {
    let (_, observer) = ctx.observation.as_mut()?;
    let (evidence, focus) = observer.take_window_evidence().ok()?;
    Some((Arc::new(Observed::new(evidence)), focus))
}

/// Applies a hold or pulse to the Run within's controller session, starting
/// one if there is something to send.
fn change_pad(ctx: &mut ExecCtx, change: impl FnOnce(&mut Pad)) -> Result<(), String> {
    let fresh = take_observation(ctx);
    if let Some(session) = &mut ctx.controller {
        return session.change(fresh.map(|(observed, _)| observed), change);
    }
    let mut pad = Pad::default();
    change(&mut pad);
    if pad == Pad::default() {
        return Ok(());
    }
    let (observed, focus) = fresh.ok_or(NO_OBSERVATION)?;
    start_session(ctx, pad, observed, focus)
}

fn start_session(
    ctx: &mut ExecCtx,
    pad: Pad,
    observed: Arc<Observed>,
    focus: impl Fn() -> Result<(), String> + Send + 'static,
) -> Result<(), String> {
    let deadline = ctx.deadline.limit().ok_or(
        "The controller can only combine input for a set time: put this inside Run within",
    )?;
    let stop = ctx.stop_flag.clone();
    let macro_id = ctx.source.macro_id.clone();
    ctx.controller = Some(Session::start(
        Arc::clone(&ctx.emulator),
        Arc::clone(&ctx.source),
        deadline,
        pad,
        observed,
        focus,
        move || {
            if stop.as_ref().is_some_and(stop_requested) {
                Some("Controller steering was cancelled")
            } else if crate::macros::debug::is_paused(&macro_id) {
                Some("Controller steering paused")
            } else if !crate::config::load_settings()
                .virtual_gamepad_enabled
                .unwrap_or(false)
            {
                Some("Virtual controller is disabled")
            } else {
                None
            }
        },
    )?);
    Ok(())
}

fn require_controller_clock() -> Result<(), String> {
    if host_clock::enabled() {
        return Err(
            "Virtual controller output is unsupported by the synchronous host clock".into(),
        );
    }
    Ok(())
}

fn controller_number(
    ctx: &mut ExecCtx,
    depth: u32,
    value: &Value,
    min: f64,
    max: f64,
) -> Result<f64, String> {
    let value = ctx.resolve(value, depth)?.eval_number()?;
    if !value.is_finite() || value < min || value > max {
        return Err(format!("Controller value must be {min} to {max}"));
    }
    Ok(value)
}

fn stick_position(
    ctx: &mut ExecCtx,
    depth: u32,
    x: &Value,
    y: &Value,
) -> Result<(i16, i16), String> {
    Ok((
        (controller_number(ctx, depth, x, -1.0, 1.0)? * 32767.0).round() as i16,
        (controller_number(ctx, depth, y, -1.0, 1.0)? * 32767.0).round() as i16,
    ))
}

fn trigger_amount(ctx: &mut ExecCtx, depth: u32, amount: &Value) -> Result<u16, String> {
    Ok((controller_number(ctx, depth, amount, 0.0, 1.0)? * 1023.0).round() as u16)
}

/// How long a controller click stays down.
const CLICK: Duration = Duration::from_millis(50);

/// The control a hold block sets; `None` for a reset, which lets go of all.
fn held_control(
    kind: &InstructionKind,
    ctx: &mut ExecCtx,
    depth: u32,
) -> Result<Option<Control>, String> {
    Ok(match kind {
        InstructionKind::GamepadButton { button, direction } => Some(Control::Button(
            *button,
            !matches!(direction, Direction::Release),
        )),
        InstructionKind::GamepadStick { stick, x, y } => {
            let (x, y) = stick_position(ctx, depth, x, y)?;
            Some(Control::Stick(*stick, x, y))
        }
        InstructionKind::GamepadTrigger { left, amount } => Some(Control::Trigger {
            left: *left,
            amount: trigger_amount(ctx, depth, amount)?,
        }),
        _ => None,
    })
}

/// A hold block inside Run within: it joins the controller session there.
fn run_session_hold(kind: &InstructionKind, ctx: &mut ExecCtx, depth: u32) -> Result<(), String> {
    require_controller_clock()?;
    let control = held_control(kind, ctx, depth)?;
    let click = matches!(
        kind,
        InstructionKind::GamepadButton {
            direction: Direction::Click,
            ..
        }
    );
    change_pad(ctx, |pad| match control {
        Some(control) if click => pad.pulse(control, false, CLICK),
        Some(control) => pad.hold(control),
        None => pad.clear(),
    })
}

fn run_gamepad(ins: &Instruction, ctx: &mut ExecCtx, depth: u32) -> Result<(), String> {
    require_controller_clock()?;
    let control = held_control(&ins.kind, ctx, depth)?;
    let mut state = ctx
        .gamepad
        .as_ref()
        .filter(|lease| lease.is_active())
        .map(|lease| lease.state().clone())
        .unwrap_or_default();
    match control {
        Some(control) => control.apply(&mut state),
        None => state = Default::default(),
    }
    if ctx.gamepad.as_ref().is_some_and(|lease| !lease.is_active()) {
        ctx.gamepad = None;
    }
    if ctx.gamepad.is_none() {
        let flag = ctx.stop_flag.clone();
        let macro_id = ctx.source.macro_id.clone();
        ctx.gamepad = Some(crate::input::virtual_gamepad::Lease::acquire(
            Arc::clone(&ctx.emulator),
            Arc::new(move || {
                flag.as_ref().is_some_and(stop_requested)
                    || crate::macros::debug::is_paused(&macro_id)
                    || !crate::config::load_settings()
                        .virtual_gamepad_enabled
                        .unwrap_or(false)
            }),
        )?);
    }
    let lease = ctx.gamepad.as_mut().unwrap();
    lease.set(state.clone())?;
    if let InstructionKind::GamepadButton {
        button,
        direction: Direction::Click,
    } = &ins.kind
    {
        let until = Instant::now() + CLICK;
        while Instant::now() < until {
            if !lease.is_active() {
                return Err("Controller click was cancelled".into());
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        state.buttons.remove(button);
        lease.set(state)?;
    }
    Ok(())
}
