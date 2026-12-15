//! Keyboard handling that must not assume a US layout.

use crate::{Shell, frame};
use gpui::{Context, Div, KeyDownEvent, KeyUpEvent, Modifiers, Window, div, prelude::*, px};
use serde_json::{Value, json};

/// Main.qml's modifier bits for a captured combo. GPUI drops Shift from a
/// keystroke whose key is a digit or symbol (AZERTY's Shift+1 arrives as a
/// bare "1") while Qt keeps it, so take Shift from the keys actually held.
pub fn combo_modifiers(keystroke: &Modifiers, held: &Modifiers) -> u8 {
    let mut m = *keystroke;
    m.shift |= held.shift;
    crate::settings::modifier_bits(&m)
}

fn capture_code(key: &str) -> String {
    match key {
        "`" => "Backquote".into(),
        "numpadenter" => "NumpadEnter".into(),
        _ => crate::settings::web_code(key).unwrap_or_default(),
    }
}

type Pair = (String, String);

/// The daemon consumes DOM (code, key) pairs in press order.
#[derive(Default)]
pub(crate) struct Capture {
    keys: Vec<Pair>,
    held: Vec<String>,
    submitted: bool,
}

const MODIFIERS: [(u8, &str); 4] = [(1, "Control"), (2, "Shift"), (4, "Alt"), (8, "Meta")];

impl Capture {
    fn down(&mut self, key: &str, character: Option<&str>, bits: u8) {
        self.press_modifiers(bits);
        if self.submitted {
            return;
        }
        let code = capture_code(key);
        let text = character
            .filter(|s| s.chars().count() == 1 && !s.starts_with(char::is_control))
            .or_else(|| (key.chars().count() == 1).then_some(key));
        if code.is_empty() && text.is_none() {
            return;
        }
        self.press(&code, text.unwrap_or(&code));
    }

    fn press(&mut self, code: &str, key: &str) {
        if self.submitted {
            return;
        }
        if !self.keys.iter().any(|(c, k)| c == code && k == key) {
            self.keys.push((code.to_owned(), key.to_owned()));
        }
        if !self.held.iter().any(|c| c == code) {
            self.held.push(code.into());
        }
    }

    fn press_modifiers(&mut self, bits: u8) {
        for (mask, code) in MODIFIERS {
            if bits & mask != 0 {
                self.press(code, code);
            }
        }
    }

    fn modifiers(&mut self, bits: u8) -> Option<Vec<Pair>> {
        self.press_modifiers(bits);
        for (mask, code) in MODIFIERS {
            if bits & mask == 0
                && let Some(keys) = self.release(code)
            {
                return Some(keys);
            }
        }
        None
    }

    fn release(&mut self, code: &str) -> Option<Vec<Pair>> {
        if self.submitted {
            return None;
        }
        let index = self.held.iter().position(|held| held == code)?;
        self.held.remove(index);
        // Copilot's F23 releases before Shift and Meta. Another key can still join it.
        if !self.held.is_empty() && self.keys.iter().any(|(c, _)| c == "F23") {
            return None;
        }
        self.submitted = true;
        Some(self.keys.clone())
    }

    fn preview(&self) -> String {
        let mut names: Vec<_> = self
            .keys
            .iter()
            .map(|(code, key)| match code.as_str() {
                "Control" => "Ctrl".into(),
                "Meta" => {
                    if cfg!(windows) {
                        "Windows".into()
                    } else {
                        "Super".into()
                    }
                }
                _ if key.chars().count() == 1 => key.to_uppercase(),
                _ => key.clone(),
            })
            .collect();
        if names.is_empty() {
            return String::new();
        }
        let chord = ["Shift", "Meta", "F23"]
            .map(|name| self.keys.iter().position(|(code, _)| code == name));
        if let [Some(a), Some(b), Some(c)] = chord {
            let mut indexes = [a, b, c];
            indexes.sort_unstable();
            names.remove(indexes[2]);
            names.remove(indexes[1]);
            names[indexes[0]] = "Copilot".into();
        }
        let mut shown = names.join(" + ");
        if !self.submitted {
            shown.push_str(" +");
        }
        shown
    }
}

// A standalone capture edits the sidebar's default until the editor closes.
pub(crate) fn sidebar_key(old: &Value, state: &mut Value) -> bool {
    let captured = state["standalone_key"].as_str();
    let clear = captured.is_some() && old["standalone_key"] != state["standalone_key"];
    let key = captured
        .or_else(|| old["sidebar_key"].as_str())
        .unwrap_or("a");
    state["sidebar_key"] = key.into();
    clear
}

impl Shell {
    pub(super) fn capturing_key(&self) -> bool {
        self.state_json["key_capture"].is_object()
            && self.dialog.is_none()
            && self.state_json["page"] != "Settings"
            && self.state_json["page"] != "DetectorTrainer"
    }

    pub(super) fn capture_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.capturing_key() {
            return;
        }
        window.prevent_default();
        cx.stop_propagation();
        if !event.is_held {
            let stroke = &event.keystroke;
            let bits = combo_modifiers(&stroke.modifiers, &window.modifiers());
            self.key_capture
                .down(&stroke.key, stroke.key_char.as_deref(), bits);
            cx.notify();
        }
    }

    pub(super) fn capture_up(
        &mut self,
        event: &KeyUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if !self.capturing_key() {
            return;
        }
        window.prevent_default();
        cx.stop_propagation();
        let code = capture_code(&event.keystroke.key);
        if let Some(keys) = self.key_capture.release(&code) {
            self.request("key_capture_event", json!({"keys":keys}), cx);
        }
    }

    pub(super) fn capture_modifiers(&mut self, modifiers: &Modifiers, cx: &mut Context<Self>) {
        if let Some(keys) = self
            .key_capture
            .modifiers(crate::settings::modifier_bits(modifiers))
        {
            self.request("key_capture_event", json!({"keys":keys}), cx);
        }
        cx.notify();
    }

    pub(super) fn key_capture_hint(&self) -> Option<Div> {
        if !self.capturing_key() {
            return None;
        }
        let mut text = self.key_capture.preview();
        if text.is_empty() {
            text = self.tr("KeycapLeaf", "Press keys...");
        }
        let kit = &self.kit;
        Some(
            div()
                .absolute()
                .top(px(12.))
                .right(px(12.))
                .px(px(12.))
                .h(px(34.))
                .flex()
                .items_center()
                .gap(px(8.))
                .rounded(px(8.))
                .bg(kit.c("panelRaised"))
                .border_1()
                .border_color(kit.c("accent"))
                .shadow_sm()
                .text_color(kit.c("text"))
                .child(frame::icon(kit, "keyboard", 16., "accent"))
                .child(text),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn captures_once_in_press_order_including_ctrl_letters_and_function_keys() {
        let mut capture = Capture::default();
        assert_eq!(capture.modifiers(4), None);
        assert_eq!(capture.modifiers(5), None);
        capture.down("o", Some("\u{f}"), 5);
        capture.down("o", Some("\u{f}"), 5);
        assert_eq!(capture.preview(), "Alt + Ctrl + O +");
        assert_eq!(capture.release("KeyX"), None);
        assert_eq!(
            json!(capture.release("KeyO")),
            json!([["Alt", "Alt"], ["Control", "Control"], ["KeyO", "o"]])
        );
        assert_eq!(capture.modifiers(0), None);
        let mut capture = Capture::default();
        capture.down("f8", None, 0);
        assert_eq!(json!(capture.release("F8")), json!([["F8", "F8"]]));
    }

    #[test]
    fn modifier_taps_non_ascii_input_and_escape_reach_the_capture() {
        let mut capture = Capture::default();
        capture.modifiers(2);
        assert_eq!(json!(capture.modifiers(0)), json!([["Shift", "Shift"]]));
        for (key, code, shown) in [
            ("é", "", "é"),
            ("escape", "Escape", "Escape"),
            ("left", "ArrowLeft", "ArrowLeft"),
        ] {
            let mut capture = Capture::default();
            capture.down(key, None, 0);
            assert_eq!(json!(capture.release(code)), json!([[code, shown]]));
        }
    }

    #[test]
    fn copilot_waits_for_the_complete_chord() {
        let mut capture = Capture::default();
        capture.down("f23", None, 10);
        assert_eq!(capture.release("F23"), None);
        capture.down("a", None, 10);
        assert_eq!(capture.preview(), "Copilot + A +");
        assert_eq!(capture.release("KeyA"), None);
        assert_eq!(
            json!(capture.modifiers(0)),
            json!([
                ["Shift", "Shift"],
                ["Meta", "Meta"],
                ["F23", "F23"],
                ["KeyA", "a"]
            ])
        );
    }

    #[test]
    fn azerty_shift_digit_keeps_shift() {
        // GPUI's keystroke for Shift+& on fr: key "1", shift cleared.
        let keystroke = Modifiers::default();
        let held = Modifiers {
            shift: true,
            ..Default::default()
        };
        assert_eq!(combo_modifiers(&keystroke, &held), 2);
    }

    #[test]
    fn ctrl_letter_is_unchanged() {
        let ctrl = Modifiers {
            control: true,
            ..Default::default()
        };
        assert_eq!(combo_modifiers(&ctrl, &ctrl), 1);
    }
}
