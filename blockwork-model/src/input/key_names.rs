use crate::input::types::MacroKey;

pub fn string_to_key(key_str: &str) -> Result<MacroKey, &'static str> {
    match key_str {
        "F1" => Ok(MacroKey::F1),
        "F2" => Ok(MacroKey::F2),
        "F3" => Ok(MacroKey::F3),
        "F4" => Ok(MacroKey::F4),
        "F5" => Ok(MacroKey::F5),
        "F6" => Ok(MacroKey::F6),
        "F7" => Ok(MacroKey::F7),
        "F8" => Ok(MacroKey::F8),
        "F9" => Ok(MacroKey::F9),
        "F10" => Ok(MacroKey::F10),
        "F11" => Ok(MacroKey::F11),
        "F12" => Ok(MacroKey::F12),
        "F13" => Ok(MacroKey::F13),
        "F14" => Ok(MacroKey::F14),
        "F15" => Ok(MacroKey::F15),
        "F16" => Ok(MacroKey::F16),
        "F17" => Ok(MacroKey::F17),
        "F18" => Ok(MacroKey::F18),
        "F19" => Ok(MacroKey::F19),
        "F20" => Ok(MacroKey::F20),
        "F21" => Ok(MacroKey::F21),
        "F22" => Ok(MacroKey::F22),
        "F23" => Ok(MacroKey::F23),
        "F24" => Ok(MacroKey::F24),
        "Escape" => Ok(MacroKey::Escape),
        "Space" => Ok(MacroKey::Space),
        "Enter" => Ok(MacroKey::Return),
        "Tab" => Ok(MacroKey::Tab),
        "Backspace" => Ok(MacroKey::Backspace),
        "CapsLock" => Ok(MacroKey::CapsLock),
        "Shift" | "LeftShift" => Ok(MacroKey::LShift),
        "Control" => Ok(MacroKey::Control),
        "Alt" => Ok(MacroKey::Alt),
        "Meta" | "Super" => Ok(MacroKey::Meta),
        "LeftArrow" => Ok(MacroKey::LeftArrow),
        "RightArrow" => Ok(MacroKey::RightArrow),
        "UpArrow" => Ok(MacroKey::UpArrow),
        "DownArrow" => Ok(MacroKey::DownArrow),
        "Insert" => Ok(MacroKey::Insert),
        "Delete" => Ok(MacroKey::Delete),
        "Home" => Ok(MacroKey::Home),
        "End" => Ok(MacroKey::End),
        "PageUp" => Ok(MacroKey::PageUp),
        "PageDown" => Ok(MacroKey::PageDown),
        "NumLock" | "Numlock" => Ok(MacroKey::NumLock),
        "ScrollLock" => Ok(MacroKey::ScrollLock),
        "Pause" => Ok(MacroKey::Pause),
        "PrintScr" | "PrintScreen" => Ok(MacroKey::PrintScr),
        "LMenu" => Ok(MacroKey::LMenu),
        "RightShift" => Ok(MacroKey::RShift),
        "LeftControl" => Ok(MacroKey::LControl),
        "RightControl" => Ok(MacroKey::RControl),
        "LeftAlt" | "Option" => Ok(MacroKey::Option),
        "RightAlt" => Ok(MacroKey::AltGr),
        "VolumeDown" => Ok(MacroKey::VolumeDown),
        "VolumeMute" => Ok(MacroKey::VolumeMute),
        "VolumeUp" => Ok(MacroKey::VolumeUp),
        "Select" => Ok(MacroKey::Select),
        _ => {
            if key_str.len() == 1 {
                Ok(MacroKey::Unicode(key_str.chars().next().unwrap()))
            } else {
                Err("Unknown key string")
            }
        }
    }
}

pub fn key_to_string(key: &MacroKey) -> Result<&'static str, &'static str> {
    match key {
        MacroKey::F1 => Ok("F1"),
        MacroKey::F2 => Ok("F2"),
        MacroKey::F3 => Ok("F3"),
        MacroKey::F4 => Ok("F4"),
        MacroKey::F5 => Ok("F5"),
        MacroKey::F6 => Ok("F6"),
        MacroKey::F7 => Ok("F7"),
        MacroKey::F8 => Ok("F8"),
        MacroKey::F9 => Ok("F9"),
        MacroKey::F10 => Ok("F10"),
        MacroKey::F11 => Ok("F11"),
        MacroKey::F12 => Ok("F12"),
        MacroKey::F13 => Ok("F13"),
        MacroKey::F14 => Ok("F14"),
        MacroKey::F15 => Ok("F15"),
        MacroKey::F16 => Ok("F16"),
        MacroKey::F17 => Ok("F17"),
        MacroKey::F18 => Ok("F18"),
        MacroKey::F19 => Ok("F19"),
        MacroKey::F20 => Ok("F20"),
        MacroKey::F21 => Ok("F21"),
        MacroKey::F22 => Ok("F22"),
        MacroKey::F23 => Ok("F23"),
        MacroKey::F24 => Ok("F24"),
        MacroKey::Escape => Ok("Escape"),
        MacroKey::Space => Ok("Space"),
        MacroKey::Return => Ok("Enter"),
        MacroKey::Tab => Ok("Tab"),
        MacroKey::Backspace => Ok("Backspace"),
        MacroKey::CapsLock => Ok("CapsLock"),
        MacroKey::Shift => Ok("LeftShift"),
        MacroKey::LShift => Ok("LeftShift"),
        MacroKey::RShift => Ok("RightShift"),
        MacroKey::Control => Ok("Control"),
        MacroKey::LControl => Ok("LeftControl"),
        MacroKey::RControl => Ok("RightControl"),
        MacroKey::Alt => Ok("Alt"),
        MacroKey::AltGr => Ok("AltGr"),
        MacroKey::Option => Ok("LeftAlt"),
        MacroKey::Meta => Ok("Meta"),
        MacroKey::LeftArrow => Ok("LeftArrow"),
        MacroKey::RightArrow => Ok("RightArrow"),
        MacroKey::UpArrow => Ok("UpArrow"),
        MacroKey::DownArrow => Ok("DownArrow"),
        MacroKey::Insert => Ok("Insert"),
        MacroKey::Delete => Ok("Delete"),
        MacroKey::Home => Ok("Home"),
        MacroKey::End => Ok("End"),
        MacroKey::PageUp => Ok("PageUp"),
        MacroKey::PageDown => Ok("PageDown"),
        MacroKey::NumLock => Ok("NumLock"),
        MacroKey::ScrollLock => Ok("ScrollLock"),
        MacroKey::Pause => Ok("Pause"),
        MacroKey::PrintScr => Ok("PrintScr"),
        MacroKey::LMenu => Ok("LMenu"),
        MacroKey::VolumeDown => Ok("VolumeDown"),
        MacroKey::VolumeMute => Ok("VolumeMute"),
        MacroKey::VolumeUp => Ok("VolumeUp"),
        MacroKey::Select => Ok("Select"),
        MacroKey::Unicode(c) => {
            // Leak a one-character string for display purposes.
            let s = c.to_string();
            Ok(Box::leak(s.into_boxed_str()))
        }
        _ => Err("Unknown key"),
    }
}

/// Display/storage name for any key, including ones `key_to_string` can't name.
pub fn key_name(key: &MacroKey) -> String {
    match key {
        MacroKey::Other(n) => format!("Other:{n}"),
        _ => key_to_string(key).unwrap_or("Unknown").to_string(),
    }
}

/// Parses one combo part, accepting everything `key_name` produces.
pub fn parse_key_name(name: &str) -> Option<MacroKey> {
    if let Some(n) = name.strip_prefix("Other:") {
        return n.parse().ok().map(MacroKey::Other);
    }
    string_to_key(name.trim()).ok()
}

/// Joins keys into a combo string such as `Control+Alt+O`. The Copilot
/// key's Shift+Meta+F23 collapses to the one part `Copilot`, wherever it
/// sits: `Copilot+A` for that chord with A held too. `parse_key_combo`
/// expands it back to the three keys.
pub fn format_key_combo(keys: &[MacroKey]) -> String {
    let folded: Vec<MacroKey> = keys.iter().map(match_key).collect();
    let copilot: Option<Vec<usize>> = [MacroKey::Shift, MacroKey::Meta, MacroKey::F23]
        .iter()
        .map(|want| folded.iter().position(|k| k == want))
        .collect();
    let mut names: Vec<String> = Vec::new();
    let mut collapsed = false;
    for (i, key) in keys.iter().enumerate() {
        if copilot.as_ref().is_some_and(|at| at.contains(&i)) {
            if !collapsed {
                names.push(COPILOT.to_string());
                collapsed = true;
            }
            continue;
        }
        names.push(key_name(key));
    }
    names.join("+")
}

/// Splits a combo string on `+`. A `+` with nothing before it is the key
/// itself, so `Control++` is Control and the plus key. Unknown parts are dropped.
pub fn parse_key_combo(text: &str) -> Vec<MacroKey> {
    let mut parts: Vec<String> = Vec::new();
    let mut current = String::new();
    for c in text.chars() {
        if c == '+' && !current.is_empty() {
            parts.push(std::mem::take(&mut current));
        } else {
            current.push(c);
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }
    expand_aliases(parts)
        .iter()
        .filter_map(|p| parse_key_name(p))
        .collect()
}

/// The Copilot key on Windows laptops is really Shift+Meta+F23.
pub const COPILOT: &str = "Copilot";
const COPILOT_KEYS: [&str; 3] = ["Shift", "Meta", "F23"];

/// Combo parts with key names that stand for several keys spelled out.
fn expand_aliases(parts: Vec<String>) -> Vec<String> {
    parts
        .into_iter()
        .flat_map(|p| {
            if p.trim().eq_ignore_ascii_case(COPILOT) {
                COPILOT_KEYS.iter().map(|k| k.to_string()).collect()
            } else {
                vec![p]
            }
        })
        .collect()
}

/// A key no app uses, tapped so a Meta release on its own doesn't open the
/// start menu (Windows: an unassigned virtual key) or launcher (Linux:
/// KEY_UNKNOWN). macOS has no such menu.
pub const MENU_MASK_KEY: Option<MacroKey> = if cfg!(windows) {
    Some(MacroKey::Other(0xE8))
} else if cfg!(target_os = "linux") {
    Some(MacroKey::Other(240))
} else {
    None
};

/// For the Copilot key's combo, the modifiers it holds down before its F23,
/// which a rule taking the key also has to take back; empty otherwise.
pub fn copilot_modifiers(combo: &[ComboKey]) -> Vec<ComboKey> {
    let is = |key: MacroKey| combo.iter().any(|c| c.key == match_key(&key));
    if combo.len() != 3 || !is(MacroKey::Shift) || !is(MacroKey::Meta) || !is(MacroKey::F23) {
        return Vec::new();
    }
    combo
        .iter()
        .filter(|c| c.key != MacroKey::F23)
        .cloned()
        .collect()
}

/// Folds left/right and case variants together so a physical key event
/// compares equal to a key named in a combo.
pub fn match_key(key: &MacroKey) -> MacroKey {
    match key {
        MacroKey::LShift | MacroKey::RShift => MacroKey::Shift,
        MacroKey::LControl | MacroKey::RControl => MacroKey::Control,
        MacroKey::AltGr | MacroKey::Option | MacroKey::LMenu => MacroKey::Alt,
        #[cfg(target_os = "macos")]
        MacroKey::PrintScr => MacroKey::F13,
        #[cfg(target_os = "macos")]
        MacroKey::ScrollLock => MacroKey::F14,
        #[cfg(target_os = "macos")]
        MacroKey::Pause => MacroKey::F15,
        MacroKey::Unicode(c) => MacroKey::Unicode(c.to_ascii_lowercase()),
        other => other.clone(),
    }
}

/// The keys to press, in order, for a combo like `Control+C`: plain Shift is
/// the left one, and letters in a combo are the bare key (Shift is only
/// added when the combo names it). Released in reverse order.
pub fn keys_to_press(text: &str) -> Vec<MacroKey> {
    let mut keys: Vec<MacroKey> = parse_key_combo(text)
        .into_iter()
        .map(|key| match key {
            MacroKey::Shift => MacroKey::LShift,
            key => key,
        })
        .collect();
    if keys.len() > 1 {
        for key in &mut keys {
            if let MacroKey::Unicode(c) = key {
                *c = c.to_ascii_lowercase();
            }
        }
    }
    keys
}

/// Which side of the keyboard a modifier is on, when a combo names one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

/// One key of a trigger's combo. `side` is set when the combo names a left
/// or right modifier (`RightControl`, `LeftShift`), which then only matches
/// that physical key; a plain `Control` matches either.
#[derive(Debug, Clone, PartialEq)]
pub struct ComboKey {
    pub key: MacroKey,
    pub side: Option<Side>,
}

/// The side a physical key reports, for modifiers that have two.
fn physical_side(key: &MacroKey) -> Option<Side> {
    match key {
        MacroKey::LShift | MacroKey::LControl | MacroKey::LMenu | MacroKey::Option => {
            Some(Side::Left)
        }
        MacroKey::RShift | MacroKey::RControl | MacroKey::AltGr => Some(Side::Right),
        _ => None,
    }
}

/// Parses a trigger's combo like `parse_key_combo`, keeping which side a
/// modifier named `Left...` or `Right...` is on.
pub fn parse_trigger_combo(text: &str) -> Vec<ComboKey> {
    let mut parts: Vec<String> = Vec::new();
    let mut current = String::new();
    for c in text.chars() {
        if c == '+' && !current.is_empty() {
            parts.push(std::mem::take(&mut current));
        } else {
            current.push(c);
        }
    }
    if !current.is_empty() {
        parts.push(current);
    }
    expand_aliases(parts)
        .iter()
        .filter_map(|part| {
            let key = parse_key_name(part)?;
            let name = part.trim();
            let side = if !key.is_modifier() {
                None
            } else if name.starts_with("Left") || name == "LMenu" || name == "Option" {
                // "Shift" is saved as LShift too, so only the spelled-out
                // name picks a side.
                Some(Side::Left)
            } else if name.starts_with("Right") || name == "AltGr" {
                Some(Side::Right)
            } else {
                None
            };
            Some(ComboKey {
                key: match_key(&key),
                side,
            })
        })
        .collect()
}

impl ComboKey {
    /// Whether a physical key, as the capture callback reports it, is this one.
    pub fn matches(&self, physical: &MacroKey) -> bool {
        match_key(physical) == self.key
            && self
                .side
                .is_none_or(|side| physical_side(physical) == Some(side))
    }
}

/// Whether the physical keys `held` make up `combo`: every combo key is
/// held, and unless `extra_keys` allows more, nothing else is.
pub fn combo_held(combo: &[ComboKey], held: &[MacroKey], extra_keys: bool) -> bool {
    !combo.is_empty()
        && combo.iter().all(|c| held.iter().any(|h| c.matches(h)))
        && (extra_keys || held.iter().all(|h| combo.iter().any(|c| c.matches(h))))
}

#[cfg(test)]
mod combo_tests {
    use super::*;

    #[test]
    fn combo_round_trips() {
        let keys = parse_key_combo("Control+Alt+o+s");
        assert_eq!(
            keys,
            vec![
                MacroKey::Control,
                MacroKey::Alt,
                MacroKey::Unicode('o'),
                MacroKey::Unicode('s')
            ]
        );
        assert_eq!(format_key_combo(&keys), "Control+Alt+o+s");
    }

    #[test]
    fn menu_alias_matches_the_alt_modifier_emitted_by_backends() {
        let keys = parse_key_combo("LMenu+a");
        assert_eq!(match_key(&keys[0]), MacroKey::Alt);
        assert_eq!(keys[0].modifier_bit(), crate::hotkey_types::MOD_ALT);
        assert!(keys[0].is_modifier());
        assert_ne!(match_key(&keys[0]), match_key(&MacroKey::Meta));
    }

    #[test]
    fn extended_function_keys_keep_hotkey_and_stop_recording_names() {
        for number in 13..=24 {
            let name = format!("F{number}");
            let key = parse_key_name(&name).unwrap();
            assert_eq!(key.hotkey_name().as_deref(), Some(name.as_str()));
        }
    }

    #[test]
    fn pc_key_triggers_use_native_aliases_on_mac() {
        for (pc, native) in [
            (MacroKey::PrintScr, MacroKey::F13),
            (MacroKey::ScrollLock, MacroKey::F14),
            (MacroKey::Pause, MacroKey::F15),
        ] {
            assert_eq!(
                match_key(&pc) == match_key(&native),
                cfg!(target_os = "macos")
            );
        }
        assert_eq!(parse_key_name("PrintScreen"), Some(MacroKey::PrintScr));
    }

    #[test]
    fn a_captured_copilot_chord_formats_as_copilot() {
        let chord = [MacroKey::LShift, MacroKey::Meta, MacroKey::F23];
        assert_eq!(format_key_combo(&chord), "Copilot");
        // Either Shift, and the chord with another key held, collapses too,
        // and the result parses back to the same keys.
        let with_a = [
            MacroKey::RShift,
            MacroKey::Meta,
            MacroKey::F23,
            MacroKey::Unicode('a'),
        ];
        assert_eq!(format_key_combo(&with_a), "Copilot+a");
        assert_eq!(
            parse_key_combo(&format_key_combo(&with_a)),
            vec![
                MacroKey::LShift,
                MacroKey::Meta,
                MacroKey::F23,
                MacroKey::Unicode('a')
            ]
        );
        // Missing any one of the three is an ordinary combo.
        assert_eq!(
            format_key_combo(&[MacroKey::Meta, MacroKey::F23]),
            "Meta+F23"
        );
        assert_eq!(
            format_key_combo(&[MacroKey::LShift, MacroKey::F23]),
            "LeftShift+F23"
        );
    }

    #[test]
    fn copilot_is_shift_meta_f23() {
        assert_eq!(
            parse_key_combo("Copilot"),
            vec![MacroKey::LShift, MacroKey::Meta, MacroKey::F23]
        );
        assert_eq!(copilot_modifiers(&parse_trigger_combo("copilot")).len(), 2);
        assert_eq!(
            copilot_modifiers(&parse_trigger_combo("Shift+Meta+F23")).len(),
            2
        );
        assert!(copilot_modifiers(&parse_trigger_combo("Meta+F23")).is_empty());
        assert!(copilot_modifiers(&parse_trigger_combo("Control+Shift+Meta+F23")).is_empty());
    }

    #[test]
    fn a_sided_modifier_only_matches_that_side() {
        let right = parse_trigger_combo("RightControl+k");
        let k = MacroKey::Unicode('k');
        assert!(combo_held(&right, &[MacroKey::RControl, k.clone()], false));
        assert!(!combo_held(&right, &[MacroKey::LControl, k.clone()], false));
        let either = parse_trigger_combo("Control+k");
        assert!(combo_held(&either, &[MacroKey::LControl, k.clone()], false));
        assert!(combo_held(&either, &[MacroKey::RControl, k.clone()], false));
        let shift = parse_trigger_combo("Shift+k");
        assert!(combo_held(&shift, &[MacroKey::RShift, k.clone()], false));
        let left_shift = parse_trigger_combo("LeftShift+k");
        assert!(!combo_held(&left_shift, &[MacroKey::RShift, k], false));
    }

    #[test]
    fn extra_keys_may_be_held_only_when_allowed() {
        let combo = parse_trigger_combo("Control+k");
        let held = [MacroKey::LControl, MacroKey::LShift, MacroKey::Unicode('K')];
        assert!(!combo_held(&combo, &held, false));
        assert!(combo_held(&combo, &held, true));
        assert!(
            !combo_held(&combo, &[MacroKey::LControl], true),
            "k missing"
        );
    }

    #[test]
    fn plus_key_is_literal() {
        assert_eq!(parse_key_combo("+"), vec![MacroKey::Unicode('+')]);
        assert_eq!(
            parse_key_combo("Control++"),
            vec![MacroKey::Control, MacroKey::Unicode('+')]
        );
    }
}
