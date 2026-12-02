//! Agent virtual controller: the same lease the gamepad blocks use, held by
//! the daemon between calls. Emergency stop, turning the virtual controller
//! off, or `gamepad_reset` puts it back to neutral.

use super::agent::{arbiter, bad_args, blocking, err, guard_focus, input_gate, opt_bool, opt_str};
use crate::state::SharedState;
use blockwork_core::input::gamepad::{GamepadButton, GamepadState, GamepadStick};
use blockwork_core::input::virtual_gamepad::{Lease, NeutralStatus};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

static PAD: Mutex<Option<Lease>> = Mutex::new(None);
static CANCEL: AtomicBool = AtomicBool::new(false);
/// Longest a single call may hold a control before letting go.
const MAX_HOLD_MS: u64 = 10_000;
/// How long a click holds the button, like the gamepad block's click.
const CLICK_MS: u64 = 50;

/// Drops the agent's controller back to neutral (emergency stop calls this).
pub(crate) fn release() {
    take_lease();
}

fn take_lease() -> Option<Lease> {
    CANCEL.store(true, Ordering::Release);
    PAD.lock().unwrap_or_else(|p| p.into_inner()).take()
}

fn parse_button(name: &str) -> Result<GamepadButton, String> {
    let key: String = name
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_ascii_lowercase();
    blockwork_core::input::gamepad::BUTTONS
        .iter()
        .copied()
        .find(|b| format!("{b:?}").to_ascii_lowercase() == key)
        .ok_or_else(|| {
            bad_args(format!(
                "unknown controller button '{name}': use one of {:?}",
                blockwork_core::input::gamepad::BUTTONS
            ))
        })
}

fn parse_side(args: &Value, name: &str) -> Result<bool, String> {
    match opt_str(args, name).to_ascii_lowercase().as_str() {
        "left" => Ok(true),
        "right" => Ok(false),
        other => Err(bad_args(format!(
            "'{name}' is '{other}': use left or right"
        ))),
    }
}

fn number(args: &Value, name: &str, min: f64, max: f64) -> Result<f64, String> {
    let v = args
        .get(name)
        .and_then(|v| v.as_f64())
        .ok_or_else(|| bad_args(format!("missing '{name}'")))?;
    if !v.is_finite() || v < min || v > max {
        return Err(bad_args(format!("'{name}' must be {min} to {max}")));
    }
    Ok(v)
}

fn hold_ms(args: &Value) -> u64 {
    args.get("hold_ms")
        .and_then(|v| v.as_u64())
        .unwrap_or(0)
        .min(MAX_HOLD_MS)
}

/// Applies `change` to the held state, taking the lease on first use.
fn apply(
    state: &SharedState,
    expected: Option<u64>,
    change: impl FnOnce(&mut GamepadState) + Send + 'static,
) -> Result<(GamepadState, u64), String> {
    let mut pad = PAD.lock().map_err(|e| e.to_string())?;
    if let Some(expected) = expected
        && !pad
            .as_ref()
            .is_some_and(|lease| lease.generation() == expected && lease.is_active())
    {
        return Err(err("CANCELLED", "The original controller hold ended"));
    }
    if pad.as_ref().is_some_and(|lease| !lease.is_active()) {
        *pad = None;
    }
    if pad.is_none() {
        let em = {
            let s = state.lock().map_err(|e| e.to_string())?;
            if !s.virtual_gamepad_enabled {
                return Err(err(
                    "FORBIDDEN",
                    "Virtual controller output is off: turn it on in Settings",
                ));
            }
            s.emulator.as_ref().map(Arc::clone)
        }
        .ok_or_else(|| err("UNSUPPORTED", "no input backend on this machine"))?;
        CANCEL.store(false, Ordering::Release);
        let watched = state.clone();
        let cancelled = Arc::new(move || {
            CANCEL.load(Ordering::Acquire)
                || watched
                    .lock()
                    .map(|s| !s.virtual_gamepad_enabled || s.triggers_paused)
                    .unwrap_or(true)
        });
        *pad = Some(Lease::acquire(em, cancelled).map_err(|e| err("BUSY", e))?);
    }
    let lease = pad.as_mut().expect("lease taken above");
    let mut next = lease.state().clone();
    change(&mut next);
    lease.set(next.clone())?;
    Ok((next, lease.generation()))
}

/// What the agent's controller is holding, without taking or changing its lease.
pub(crate) fn snapshot() -> Value {
    let pad = PAD.lock().unwrap_or_else(|p| p.into_inner());
    match pad.as_ref() {
        Some(lease) if lease.is_active() => receipt(lease.state()),
        _ => Value::Null,
    }
}

fn receipt(pad: &GamepadState) -> Value {
    json!({
        "buttons": pad.buttons.iter().map(|b| format!("{b:?}")).collect::<Vec<_>>(),
        "left_stick": [pad.left_x as f64 / 32767.0, pad.left_y as f64 / 32767.0],
        "right_stick": [pad.right_x as f64 / 32767.0, pad.right_y as f64 / 32767.0],
        "left_trigger": pad.left_trigger as f64 / 1023.0,
        "right_trigger": pad.right_trigger as f64 / 1023.0,
    })
}

type RestoreGamepadState = Box<dyn FnOnce(&mut GamepadState) + Send + 'static>;

/// Sets a control, then (for a hold) sleeps and undoes it.
async fn change_and_maybe_restore(
    state: &SharedState,
    hold: u64,
    set: impl FnOnce(&mut GamepadState) + Send + 'static,
    restore: Option<RestoreGamepadState>,
) -> Result<Value, String> {
    let shared = state.clone();
    let (mut pad, generation) = blocking(move || apply(&shared, None, set)).await?;
    if let Some(restore) = restore {
        tokio::time::sleep(Duration::from_millis(hold)).await;
        let shared = state.clone();
        (pad, _) = blocking(move || apply(&shared, Some(generation), restore)).await?;
    }
    Ok(json!({"ok": true, "pad": receipt(&pad)}))
}

async fn gates(state: &SharedState, args: &Value) -> Result<(), String> {
    input_gate(state)?;
    arbiter(state, opt_bool(args, "force"))?;
    guard_focus(&opt_str(args, "expect")).await
}

pub(crate) async fn dispatch(state: &SharedState, cmd: &str, args: Value) -> Result<Value, String> {
    match cmd {
        "agent_gamepad_button" => {
            let button = parse_button(&opt_str(&args, "button"))?;
            let action = opt_str(&args, "action").to_ascii_lowercase();
            gates(state, &args).await?;
            match action.as_str() {
                "press" | "down" => {
                    change_and_maybe_restore(
                        state,
                        0,
                        move |p| {
                            p.buttons.insert(button);
                        },
                        None,
                    )
                    .await
                }
                "release" | "up" => {
                    change_and_maybe_restore(
                        state,
                        0,
                        move |p| {
                            p.buttons.remove(&button);
                        },
                        None,
                    )
                    .await
                }
                "" | "click" | "tap" => {
                    let hold = hold_ms(&args).max(CLICK_MS);
                    change_and_maybe_restore(
                        state,
                        hold,
                        move |p| {
                            p.buttons.insert(button);
                        },
                        Some(Box::new(move |p| {
                            p.buttons.remove(&button);
                        })),
                    )
                    .await
                }
                other => Err(bad_args(format!(
                    "unknown action '{other}': use click, press or release"
                ))),
            }
        }
        "agent_gamepad_stick" => {
            let left = parse_side(&args, "stick")?;
            let x = (number(&args, "x", -1.0, 1.0)? * 32767.0).round() as i16;
            let y = (number(&args, "y", -1.0, 1.0)? * 32767.0).round() as i16;
            let hold = hold_ms(&args);
            gates(state, &args).await?;
            let stick = if left {
                GamepadStick::Left
            } else {
                GamepadStick::Right
            };
            let set_stick = move |p: &mut GamepadState, x: i16, y: i16| match stick {
                GamepadStick::Left => (p.left_x, p.left_y) = (x, y),
                GamepadStick::Right => (p.right_x, p.right_y) = (x, y),
            };
            let restore: Option<RestoreGamepadState> =
                (hold > 0).then(|| Box::new(move |p: &mut GamepadState| set_stick(p, 0, 0)) as _);
            change_and_maybe_restore(state, hold, move |p| set_stick(p, x, y), restore).await
        }
        "agent_gamepad_trigger" => {
            let left = parse_side(&args, "trigger")?;
            let amount = (number(&args, "amount", 0.0, 1.0)? * 1023.0).round() as u16;
            let hold = hold_ms(&args);
            gates(state, &args).await?;
            let set_trigger = move |p: &mut GamepadState, v: u16| {
                if left {
                    p.left_trigger = v;
                } else {
                    p.right_trigger = v;
                }
            };
            let restore: Option<RestoreGamepadState> =
                (hold > 0).then(|| Box::new(move |p: &mut GamepadState| set_trigger(p, 0)) as _);
            change_and_maybe_restore(state, hold, move |p| set_trigger(p, amount), restore).await
        }
        "agent_gamepad_reset" => {
            input_gate(state)?;
            blocking(|| {
                let status = match take_lease() {
                    Some(lease) => match lease.neutralize() {
                        NeutralStatus::Faulted(_) => Lease::recover_faulted(),
                        status => Some(status),
                    },
                    None => Lease::recover_faulted(),
                };
                let neutral = match status {
                    Some(NeutralStatus::Acknowledged) => "backend_acknowledged",
                    Some(NeutralStatus::Faulted(error)) => return Err(err("UNAVAILABLE", error)),
                    Some(NeutralStatus::Active | NeutralStatus::Pending) => {
                        return Err(err("BUSY", "Controller reset is pending"));
                    }
                    None => "no_agent_lease",
                };
                Ok(json!({"ok": true, "pad": receipt(&GamepadState::default()), "neutral": neutral}))
            })
            .await
        }
        _ => Err(bad_args(format!("unknown agent command '{cmd}'"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buttons_and_values_parse_strictly() {
        assert_eq!(parse_button("south").unwrap(), GamepadButton::South);
        assert_eq!(parse_button("DPad_Up").unwrap(), GamepadButton::DPadUp);
        assert!(parse_button("a").is_err());
        assert!(parse_side(&json!({"stick": "Left"}), "stick").unwrap());
        assert!(parse_side(&json!({}), "stick").is_err());
        assert!(number(&json!({"x": 1.5}), "x", -1.0, 1.0).is_err());
        assert_eq!(number(&json!({"x": -1}), "x", -1.0, 1.0).unwrap(), -1.0);
        assert_eq!(hold_ms(&json!({"hold_ms": 99_999})), MAX_HOLD_MS);
    }
}
