use serde::{Deserialize, Serialize};

pub const MOD_CTRL: u8 = 1;
pub const MOD_SHIFT: u8 = 2;
pub const MOD_ALT: u8 = 4;
pub const MOD_META: u8 = 8;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct KeyCombo {
    pub modifiers: u8,
    pub key: String,
}

/// The modifier bit a stored key name stands for, or 0 for a plain key. A
/// modifier-only combo stores the modifier as its key (`Meta` with key
/// `MetaLeft`), so this is how those are recognized.
pub fn modifier_bit_for_key_name(name: &str) -> u8 {
    match name {
        "LeftControl" | "RightControl" | "Control" => MOD_CTRL,
        "LeftShift" | "RightShift" | "Shift" => MOD_SHIFT,
        "Alt" | "AltGr" | "Option" | "LeftAlt" | "RightAlt" | "LMenu" => MOD_ALT,
        "MetaLeft" | "MetaRight" | "Meta" | "Super" => MOD_META,
        _ => 0,
    }
}

impl KeyCombo {
    pub fn format(&self) -> String {
        // The Copilot key's chord reads as the one key it is.
        if self.modifiers == MOD_SHIFT | MOD_META && self.key == "F23" {
            return "Copilot".to_string();
        }
        // A modifier-only combo's key names one of its own modifiers
        // (`MetaLeft` with MOD_META): the key part already says it, so the
        // matching modifier label is not repeated.
        let key_bit = modifier_bit_for_key_name(&self.key);
        let mut parts: Vec<String> = vec![];
        if self.modifiers & MOD_CTRL != 0 && key_bit != MOD_CTRL {
            parts.push("Ctrl".to_string());
        }
        if self.modifiers & MOD_SHIFT != 0 && key_bit != MOD_SHIFT {
            parts.push("Shift".to_string());
        }
        if self.modifiers & MOD_ALT != 0 && key_bit != MOD_ALT {
            parts.push("Alt".to_string());
        }
        if self.modifiers & MOD_META != 0 && key_bit != MOD_META {
            parts.push("Meta".to_string());
        }
        parts.push(rdev_key_name_to_display(&self.key));
        parts.join("+")
    }
}

fn rdev_key_name_to_display(name: &str) -> String {
    if let Some(letter) = name.strip_prefix("Key")
        && letter.len() == 1
    {
        return letter.to_uppercase();
    }
    if let Some(digit) = name.strip_prefix("Num") {
        return digit.to_string();
    }
    match name {
        "LeftArrow" => "Left",
        "RightArrow" => "Right",
        "UpArrow" => "Up",
        "DownArrow" => "Down",
        "Return" => "Enter",
        "BackSlash" => "\\",
        "BackQuote" => "`",
        "SemiColon" => ";",
        "Quote" => "'",
        "LeftBracket" => "[",
        "RightBracket" => "]",
        "MetaLeft" | "MetaRight" | "Meta" | "Super" => "Meta",
        "LeftControl" | "RightControl" | "Control" => "Ctrl",
        "LeftShift" | "RightShift" | "Shift" => "Shift",
        "Alt" | "AltGr" | "Option" | "LMenu" => "Alt",
        other => other,
    }
    .to_string()
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum HotkeyAction {
    RunMacro,
    StopLoop,
    /// Kill switch: stops every run and pauses triggers until resumed.
    EmergencyStop,
    NextMacro,
    PrevMacro,
    RunSpecificMacro(String),
    StartRecordingImmediate,
    StopRecording,
    Undo,
    Redo,
    CaptureExample,
    CaptureNegative,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HotkeyBinding {
    pub action: HotkeyAction,
    pub combo: KeyCombo,
}

/// Compare stored hotkey names using the physical keyboard translation of the
/// current OS. Mac PC keyboards report PrintScreen/ScrollLock/Pause as F13–F15.
pub fn key_names_match(configured: &str, captured: &str) -> bool {
    #[cfg(target_os = "macos")]
    fn canonical(name: &str) -> &str {
        match name {
            "PrintScreen" | "PrintScr" => "F13",
            "ScrollLock" => "F14",
            "Pause" => "F15",
            other => other,
        }
    }
    #[cfg(not(target_os = "macos"))]
    fn canonical(name: &str) -> &str {
        name
    }
    canonical(configured) == canonical(captured)
}

#[cfg(test)]
mod keyboard_alias_tests {
    use super::{
        KeyCombo, MOD_ALT, MOD_CTRL, MOD_META, MOD_SHIFT, key_names_match,
        modifier_bit_for_key_name,
    };

    #[test]
    fn lone_modifier_combos_name_themselves_once() {
        let meta = KeyCombo {
            modifiers: MOD_META,
            key: "MetaLeft".into(),
        };
        assert_eq!(meta.format(), "Meta");
        let ctrl_shift = KeyCombo {
            modifiers: MOD_CTRL | MOD_SHIFT,
            key: "LeftShift".into(),
        };
        assert_eq!(ctrl_shift.format(), "Ctrl+Shift");
        let plain = KeyCombo {
            modifiers: MOD_META,
            key: "KeyT".into(),
        };
        assert_eq!(plain.format(), "Meta+T");
        let copilot = KeyCombo {
            modifiers: MOD_SHIFT | MOD_META,
            key: "F23".into(),
        };
        assert_eq!(copilot.format(), "Copilot");
        // Any other modifier with F23 is an ordinary combo.
        let meta_f23 = KeyCombo {
            modifiers: MOD_META,
            key: "F23".into(),
        };
        assert_eq!(meta_f23.format(), "Meta+F23");
        assert_eq!(modifier_bit_for_key_name("MetaLeft"), MOD_META);
        assert_eq!(modifier_bit_for_key_name("AltGr"), MOD_ALT);
        assert_eq!(modifier_bit_for_key_name("KeyT"), 0);
        // Generic (side-less) stored names display like the sided ones.
        let generic = KeyCombo {
            modifiers: MOD_CTRL,
            key: "Control".into(),
        };
        assert_eq!(generic.format(), "Ctrl");
        let generic_meta = KeyCombo {
            modifiers: MOD_META,
            key: "Super".into(),
        };
        assert_eq!(generic_meta.format(), "Meta");
        let altgr = KeyCombo {
            modifiers: MOD_ALT,
            key: "AltGr".into(),
        };
        assert_eq!(altgr.format(), "Alt");
    }

    #[test]
    fn pc_key_hotkeys_follow_the_platform_keyboard_translation() {
        for (pc, native) in [
            ("PrintScreen", "F13"),
            ("ScrollLock", "F14"),
            ("Pause", "F15"),
        ] {
            assert!(key_names_match(pc, pc));
            assert_eq!(key_names_match(pc, native), cfg!(target_os = "macos"));
            assert_eq!(key_names_match(native, pc), cfg!(target_os = "macos"));
        }
        assert!(!key_names_match("F13", "F14"));
        assert!(!key_names_match("F20", "F21"));
    }
}
