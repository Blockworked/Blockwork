//! Plain-text names for trigger headers, for the run log's "Trigger fired" line.

use super::{InstructionKind, KeyGestureKind};
use crate::input::schedule::{TimeSchedule, Weekday};
use crate::input::types::{Direction, MacroButton};
use crate::input::value::Value;

/// A literal as written, quoted when it's text; a variable by name; anything
/// else as "(reporter)".
fn show(value: &Value) -> String {
    match value {
        Value::Text { value } => format!("\"{value}\""),
        Value::Number { value } => value.to_string(),
        Value::Var { name } => name.clone(),
        _ => "(reporter)".to_string(),
    }
}

/// `show`, but text unquoted: times and schedules read better bare.
fn bare(value: &Value) -> String {
    match value {
        Value::Text { value } => value.clone(),
        v => show(v),
    }
}

/// Which Copilot-chord part a combo piece names: 0 Shift, 1 Meta, 2 F23.
fn copilot_part(piece: &str) -> Option<u8> {
    let name = piece
        .strip_suffix('+')
        .unwrap_or(piece)
        .trim()
        .to_ascii_lowercase();
    match name.as_str() {
        "shift" | "leftshift" | "rightshift" => Some(0),
        "meta" | "super" | "metaleft" | "metaright" | "windows" => Some(1),
        "f23" => Some(2),
        _ => None,
    }
}

/// A key combo as the key chips show it: one-letter keys in capitals, so "r"
/// and "R" read as the same key. A spelled-out Copilot chord
/// (Shift+Meta+F23, however it was saved) reads as `Copilot`.
fn key_combo(value: &Value) -> String {
    let Value::Text { value } = value else {
        return show(value);
    };
    let pieces: Vec<&str> = value.split_inclusive('+').collect();
    let mut copilot: [Option<usize>; 3] = [None, None, None];
    for (i, piece) in pieces.iter().enumerate() {
        if let Some(which) = copilot_part(piece)
            && copilot[usize::from(which)].is_none()
        {
            copilot[usize::from(which)] = Some(i);
        }
    }
    let chord: Vec<usize> = copilot.into_iter().flatten().collect();
    let mut shown: Vec<String> = Vec::new();
    let mut collapsed = false;
    for (i, piece) in pieces.iter().enumerate() {
        if chord.len() == 3 && chord.contains(&i) {
            if !collapsed {
                // Keep the separator only when another piece follows.
                let more = pieces
                    .iter()
                    .enumerate()
                    .skip(i + 1)
                    .any(|(j, _)| !chord.contains(&j));
                shown.push(if more {
                    "Copilot+".to_string()
                } else {
                    "Copilot".to_string()
                });
                collapsed = true;
            }
            continue;
        }
        let key = piece
            .strip_suffix('+')
            .filter(|k| !k.is_empty())
            .unwrap_or(piece);
        shown.push(if key.chars().count() == 1 {
            piece.to_uppercase()
        } else {
            piece.to_string()
        });
    }
    format!("\"{}\"", shown.concat())
}

fn weekday(day: Weekday) -> &'static str {
    match day {
        Weekday::Sunday => "Sunday",
        Weekday::Monday => "Monday",
        Weekday::Tuesday => "Tuesday",
        Weekday::Wednesday => "Wednesday",
        Weekday::Thursday => "Thursday",
        Weekday::Friday => "Friday",
        Weekday::Saturday => "Saturday",
    }
}

fn button(b: &MacroButton) -> String {
    match b {
        MacroButton::Left => "left button".into(),
        MacroButton::Right => "right button".into(),
        MacroButton::Middle => "middle button".into(),
        MacroButton::Back => "back button".into(),
        MacroButton::Forward => "forward button".into(),
        MacroButton::ScrollUp => "scroll up".into(),
        MacroButton::ScrollDown => "scroll down".into(),
        MacroButton::ScrollLeft => "scroll left".into(),
        MacroButton::ScrollRight => "scroll right".into(),
        MacroButton::Other(n) => format!("button {n}"),
    }
}

impl InstructionKind {
    /// What a trigger header reads as, like `when key "F8" is pressed`.
    /// `None` for blocks that aren't watcher triggers.
    pub fn trigger_label(&self) -> Option<String> {
        use InstructionKind as K;
        Some(match self {
            K::WhenGamepadButton {
                controller,
                button,
                pressed,
            } => format!(
                "when controller {} button {button:?} is {}",
                show(controller),
                if *pressed { "pressed" } else { "released" }
            ),
            K::WhenGamepadConnection {
                controller,
                connected,
            } => format!(
                "when controller {} {}",
                show(controller),
                if *connected {
                    "connects"
                } else {
                    "disconnects"
                }
            ),
            K::WhenGamepadAxis {
                controller, axis, ..
            } => format!(
                "when controller {} axis {axis:?} crosses its threshold",
                show(controller)
            ),
            K::WhenNativeUiChanged { selector, property } => format!(
                "when native element {} {property:?} changes",
                show(selector)
            ),
            K::WhenSystemStarts => "when system starts".into(),
            K::WhenBatteryDischargedTo(v) => format!("when battery drops to {}%", show(v)),
            K::WhenBatteryChargedTo(v) => format!("when battery charges to {}%", show(v)),
            K::WhenTime(schedule, time) => {
                let when = match schedule {
                    TimeSchedule::Daily => "every day".to_string(),
                    TimeSchedule::Weekly { weekday: d } => format!("every {}", weekday(*d)),
                    TimeSchedule::Monthly { day } => format!("every month on day {day}"),
                    TimeSchedule::Yearly { month, day } => format!("every year on {month}/{day}"),
                };
                format!("{when} at {}", bare(time))
            }
            K::WhenPowerPluggedIn => "when power is plugged in".into(),
            K::WhenPowerUnplugged => "when power is unplugged".into(),
            K::WhenClipboardChanged => "when clipboard changes".into(),
            K::WhenKey {
                key,
                direction,
                gesture,
                ..
            } => {
                let dir = match (gesture.as_ref().map(|g| g.kind), direction) {
                    (Some(KeyGestureKind::Double), _) => "pressed twice",
                    (Some(KeyGestureKind::Hold), _) => "held",
                    (None, Direction::Release) => "released",
                    (None, _) => "pressed",
                };
                format!("when key {} is {dir}", key_combo(key))
            }
            K::RemapKey { from, to, .. } => {
                format!("remap key {} to {}", key_combo(from), key_combo(to))
            }
            K::WhenWindow {
                pattern,
                by,
                focused,
            } => {
                format!(
                    "when {} {} is {}",
                    if by == "App" { "app" } else { "window" },
                    show(pattern),
                    if *focused { "focused" } else { "unfocused" }
                )
            }
            K::WhenFileChanged(path) => format!("when file {} changes", show(path)),
            K::WhenTyped { text, .. } => format!("when I type {}", show(text)),
            K::WhenApp { pattern, started } => format!(
                "when app {} {}",
                show(pattern),
                if *started { "starts" } else { "exits" }
            ),
            K::WhenIdle(minutes) => format!("when idle for {} minutes", show(minutes)),
            K::WhenTrayItem(label) => format!("when tray item {} is clicked", show(label)),
            K::WhenScreenLock { locked } => format!(
                "when screen is {}",
                if *locked { "locked" } else { "unlocked" }
            ),
            K::WhenCron(expr) => format!("on schedule {}", bare(expr)),
            K::WhenNetwork { connected } => format!(
                "when network {}",
                if *connected {
                    "connects"
                } else {
                    "disconnects"
                }
            ),
            K::WhenUsb { pattern, connected } => {
                let device = match pattern {
                    Value::Text { value } if value.trim().is_empty() => {
                        "any USB device".to_string()
                    }
                    p => format!("USB device {}", show(p)),
                };
                format!(
                    "when {device} is {}",
                    if *connected {
                        "plugged in"
                    } else {
                        "unplugged"
                    }
                )
            }
            K::WhenMouseButton {
                button: b,
                pressed,
                modifiers,
                ..
            } => {
                let with = match modifiers {
                    Some(Value::Text { value }) if value.trim().is_empty() => String::new(),
                    Some(m) => format!(" with {}", show(m)),
                    None => String::new(),
                };
                format!(
                    "when {} is {}{with}",
                    button(b),
                    if *pressed { "pressed" } else { "released" }
                )
            }
            K::WhenAt(at) => format!("once at {}", bare(at)),
            K::WhenSignal(name) => format!("when I receive {}", show(&name.value)),
            K::WhenWebhook { path, .. } => format!("when webhook {} is called", show(path)),
            _ => return None,
        })
    }
}

/// The run log line for a fired trigger.
pub fn fired_message(trigger: Option<&InstructionKind>) -> String {
    match trigger.and_then(InstructionKind::trigger_label) {
        Some(label) => format!("Trigger fired: {label}"),
        None => "Trigger fired".to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_the_trigger() {
        let key = InstructionKind::when_key(Value::text("F8"), Direction::Press);
        assert_eq!(
            fired_message(Some(&key)),
            "Trigger fired: when key \"F8\" is pressed"
        );
        let time = InstructionKind::WhenTime(
            TimeSchedule::Weekly {
                weekday: Weekday::Monday,
            },
            Value::text("09:30"),
        );
        assert_eq!(time.trigger_label().unwrap(), "every Monday at 09:30");
        let usb = InstructionKind::WhenUsb {
            pattern: Value::text(""),
            connected: false,
        };
        assert_eq!(
            usb.trigger_label().unwrap(),
            "when any USB device is unplugged"
        );
        assert_eq!(
            InstructionKind::WhenIdle(Value::number(5.0))
                .trigger_label()
                .unwrap(),
            "when idle for 5 minutes"
        );
        assert_eq!(fired_message(None), "Trigger fired");
        let r = InstructionKind::when_key(Value::text("r"), Direction::Release);
        assert_eq!(r.trigger_label().unwrap(), "when key \"R\" is released");
        let combo = InstructionKind::when_key(Value::text("Control++"), Direction::Press);
        assert_eq!(
            combo.trigger_label().unwrap(),
            "when key \"Control++\" is pressed"
        );
        let combo = InstructionKind::when_key(Value::text("Control+Alt+o"), Direction::Press);
        assert_eq!(
            combo.trigger_label().unwrap(),
            "when key \"Control+Alt+O\" is pressed"
        );
        // A saved-out Copilot chord reads as the one key, with or without
        // another key held with it.
        let remap = InstructionKind::RemapKey {
            from: Value::text("LeftShift+Meta+F23"),
            to: Value::text("Escape"),
            only_when: None,
        };
        assert_eq!(
            remap.trigger_label().unwrap(),
            "remap key \"Copilot\" to \"Escape\""
        );
        let chord = InstructionKind::when_key(Value::text("Shift+Meta+F23+a"), Direction::Press);
        assert_eq!(
            chord.trigger_label().unwrap(),
            "when key \"Copilot+A\" is pressed"
        );
        let partial = InstructionKind::when_key(Value::text("Meta+F23"), Direction::Press);
        assert_eq!(
            partial.trigger_label().unwrap(),
            "when key \"Meta+F23\" is pressed"
        );
        assert_eq!(InstructionKind::WhenRan.trigger_label(), None);
        let double = InstructionKind::WhenKey {
            key: Value::text("Escape"),
            direction: Direction::Press,
            block: false,
            extra_keys: false,
            gesture: Some(super::super::KeyGesture {
                kind: KeyGestureKind::Double,
                ms: Value::number(400.0),
            }),
            only_when: None,
        };
        assert_eq!(
            double.trigger_label().unwrap(),
            "when key \"Escape\" is pressed twice"
        );
    }
}
