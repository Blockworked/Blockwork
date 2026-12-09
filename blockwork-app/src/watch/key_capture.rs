//! Feeds the UI's key captures from the global capture hook, for the taps
//! Qt's window events lose on Windows.
//!
//! Both capture pickers in `Main.qml` listen to key events in Blockwork's
//! own window. A lone Windows-key tap is the one gesture whose release
//! never arrives there: releasing Super opens the Start menu, which takes
//! the release (and activation) instead. The press stays in the editor
//! picker's held list, so the next key tapped commits as `Meta+<key>`
//! instead of the tap selecting `Meta` alone; the Settings picker never
//! commits it at all, because it only fires on a non-modifier press.
//!
//! The capture hook sees every physical press and release regardless of
//! focus (`recording::subscribe_key_events`), so this watcher mirrors a
//! modifier-only tap — press, then release, with no other key in between —
//! into whichever capture is running. Anything involving a non-modifier
//! stays with the UI capture, which reads the user's keyboard layout for
//! letters and punctuation; this watcher never commits those. The one
//! exception is the Copilot key's tap (Shift+Meta+F23): F23 carries no
//! layout, and its Meta is the release Qt may never hear, so the watcher
//! mirrors that chord too.

use crate::AppHandle;
use crate::commands::{apply_combo_capture, apply_key_capture_combo};
use crate::state::SharedState;
use blockwork_core::hotkey_types::KeyCombo;
use blockwork_core::input::key_names::match_key;
use blockwork_core::input::types::MacroKey;
use blockwork_core::recording::{self, KeyEvent};
use std::sync::mpsc::RecvError;

pub(crate) fn start(shared_state: SharedState, app: AppHandle) {
    let rx = recording::subscribe_key_events();
    if let Err(e) = std::thread::Builder::new()
        .name("key-capture-watch".into())
        .spawn(move || run(shared_state, app, rx))
    {
        tracing::warn!("key capture watcher thread failed to start: {e}");
    }
}

/// Which UI capture is running, if any. The editor's key picker takes
/// precedence, as it does in `Main.qml`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mode {
    None,
    Key,
    Combo,
}

fn run(shared_state: SharedState, app: AppHandle, rx: std::sync::mpsc::Receiver<KeyEvent>) {
    let mut acc = Accumulator::default();
    let mut mode = Mode::None;
    loop {
        let event = match rx.recv() {
            Ok(event) => event,
            Err(RecvError) => return,
        };
        let current = match shared_state.lock() {
            Ok(s) => {
                if s.key_capture.is_some() {
                    Mode::Key
                } else if s.combo_capture.is_some() {
                    Mode::Combo
                } else {
                    Mode::None
                }
            }
            Err(_) => continue,
        };
        if current != mode {
            acc.clear();
            mode = current;
        }
        if mode == Mode::None {
            continue;
        }
        if event.pressed {
            acc.press(&event.key);
        } else if let Some(keys) = acc.release(&event.key) {
            match mode {
                Mode::Key => {
                    let normalized: Vec<MacroKey> = keys.iter().map(match_key).collect();
                    if let Err(e) = apply_key_capture_combo(&shared_state, &app, normalized) {
                        tracing::warn!("key capture (hook): couldn't apply combo: {e}");
                    }
                }
                Mode::Combo => {
                    if let Some(combo) = modifier_only_combo(&keys)
                        && let Err(e) = apply_combo_capture(&shared_state, &app, combo)
                    {
                        tracing::warn!("combo capture (hook): couldn't apply combo: {e}");
                    }
                }
                Mode::None => {}
            }
        }
    }
}

/// Whether `keys` are exactly the Copilot key's chord: Shift and Meta held
/// down by the key itself, then F23.
fn is_copilot_chord(keys: &[MacroKey]) -> bool {
    keys.len() == 3 && has_copilot_chord(keys)
}

/// Whether `keys` include the Copilot key's chord, with anything else held
/// too (the key itself, then A, say).
fn has_copilot_chord(keys: &[MacroKey]) -> bool {
    [MacroKey::Shift, MacroKey::Meta, MacroKey::F23]
        .iter()
        .all(|want| keys.iter().any(|k| match_key(k) == match_key(want)))
}

/// The stored hotkey combo for a modifier-only tap: every held modifier's
/// bit, with the last one pressed as the key (`MetaLeft` for Super, the
/// name the matcher in `recording` looks up). A Copilot tap stores the
/// same bits with `F23` as the key.
fn modifier_only_combo(keys: &[MacroKey]) -> Option<KeyCombo> {
    let modifiers = keys.iter().fold(0, |bits, k| bits | k.modifier_bit());
    if modifiers == 0 {
        return None;
    }
    if is_copilot_chord(keys) {
        return Some(KeyCombo {
            modifiers,
            key: "F23".into(),
        });
    }
    let key = match match_key(keys.last()?) {
        MacroKey::Meta => "MetaLeft",
        MacroKey::Control => "LeftControl",
        MacroKey::Shift => "LeftShift",
        MacroKey::Alt => "Alt",
        _ => return None,
    };
    Some(KeyCombo {
        modifiers,
        key: key.into(),
    })
}

/// Keys held now, and every key pressed since the current gesture began.
/// A gesture commits when the last held key comes up, and only if what it
/// saw was modifiers alone: the moment a letter joins (Super+T), the UI
/// capture owns the gesture and this watcher stays out of it. The Copilot
/// key's chord is the exception: F23 taps out while Shift and Meta stay
/// held, so committing on its release would end the gesture before a key
/// pressed after Copilot (Copilot+A) can join it. A gesture whose keys
/// include the chord commits whole, at its end.
#[derive(Default)]
struct Accumulator {
    held: Vec<MacroKey>,
    seen: Vec<MacroKey>,
}

impl Accumulator {
    fn clear(&mut self) {
        self.held.clear();
        self.seen.clear();
    }

    fn press(&mut self, key: &MacroKey) {
        for list in [&mut self.held, &mut self.seen] {
            if !list.iter().any(|k| match_key(k) == match_key(key)) {
                list.push(key.clone());
            }
        }
    }

    /// On the release that ends a committable gesture, every key it saw.
    fn release(&mut self, key: &MacroKey) -> Option<Vec<MacroKey>> {
        if !self.held.iter().any(|k| match_key(k) == match_key(key)) {
            return None;
        }
        self.held.retain(|k| match_key(k) != match_key(key));
        if !self.held.is_empty() {
            return None;
        }
        let seen = std::mem::take(&mut self.seen);
        if seen.iter().all(|k| k.is_modifier()) || has_copilot_chord(&seen) {
            Some(seen)
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use blockwork_core::hotkey_types::{MOD_CTRL, MOD_META, MOD_SHIFT};

    fn tap(acc: &mut Accumulator, key: MacroKey) -> Option<Vec<MacroKey>> {
        acc.press(&key);
        acc.release(&key)
    }

    #[test]
    fn a_lone_super_tap_commits_on_its_release() {
        let mut acc = Accumulator::default();
        assert_eq!(tap(&mut acc, MacroKey::Meta), Some(vec![MacroKey::Meta]));
        // The accumulator is empty afterwards: the next key starts fresh.
        assert_eq!(tap(&mut acc, MacroKey::Meta), Some(vec![MacroKey::Meta]));
    }

    #[test]
    fn super_then_a_letter_is_the_ui_captures_gesture_not_the_watchers() {
        let mut acc = Accumulator::default();
        acc.press(&MacroKey::Meta);
        acc.press(&MacroKey::Unicode('t'));
        assert_eq!(acc.release(&MacroKey::Unicode('t')), None);
        // Super's own release afterwards must not commit a lone Meta.
        assert_eq!(acc.release(&MacroKey::Meta), None);
        // Once everything is up, a fresh lone tap commits again.
        assert_eq!(tap(&mut acc, MacroKey::Meta), Some(vec![MacroKey::Meta]));
    }

    #[test]
    fn releases_of_keys_pressed_before_the_capture_are_ignored() {
        let mut acc = Accumulator::default();
        assert_eq!(acc.release(&MacroKey::Meta), None);
        // A plain letter tap never commits here; the UI picker owns it.
        assert_eq!(tap(&mut acc, MacroKey::Unicode('t')), None);
    }

    #[test]
    fn repeats_and_the_other_side_stay_one_key() {
        let mut acc = Accumulator::default();
        acc.press(&MacroKey::LShift);
        acc.press(&MacroKey::LShift);
        acc.press(&MacroKey::RShift);
        assert_eq!(acc.release(&MacroKey::RShift), Some(vec![MacroKey::LShift]));
    }

    #[test]
    fn a_modifier_chord_tap_commits_every_modifier_pressed() {
        let mut acc = Accumulator::default();
        acc.press(&MacroKey::LControl);
        acc.press(&MacroKey::Meta);
        // The gesture commits when the last key comes up, with all of them.
        assert_eq!(acc.release(&MacroKey::Meta), None);
        assert_eq!(
            acc.release(&MacroKey::LControl),
            Some(vec![MacroKey::LControl, MacroKey::Meta])
        );
    }

    #[test]
    fn a_copilot_tap_commits_when_its_gesture_ends() {
        // The Copilot key holds Shift and Meta, then taps F23: that early
        // F23 release must not end the gesture, or a key pressed after
        // Copilot while it is still held could never join the combo.
        let mut acc = Accumulator::default();
        acc.press(&MacroKey::LShift);
        acc.press(&MacroKey::Meta);
        acc.press(&MacroKey::F23);
        assert_eq!(acc.release(&MacroKey::F23), None);
        assert_eq!(acc.release(&MacroKey::Meta), None);
        assert_eq!(
            acc.release(&MacroKey::LShift),
            Some(vec![MacroKey::LShift, MacroKey::Meta, MacroKey::F23])
        );
        // A plain F23 tap is the UI capture's, like any other non-modifier.
        assert_eq!(tap(&mut acc, MacroKey::F23), None);
    }

    #[test]
    fn a_key_pressed_after_copilot_joins_its_combo() {
        let mut acc = Accumulator::default();
        acc.press(&MacroKey::LShift);
        acc.press(&MacroKey::Meta);
        acc.press(&MacroKey::F23);
        acc.release(&MacroKey::F23);
        acc.press(&MacroKey::Unicode('a'));
        assert_eq!(acc.release(&MacroKey::Unicode('a')), None);
        assert_eq!(acc.release(&MacroKey::Meta), None);
        assert_eq!(
            acc.release(&MacroKey::LShift),
            Some(vec![
                MacroKey::LShift,
                MacroKey::Meta,
                MacroKey::F23,
                MacroKey::Unicode('a')
            ])
        );
    }

    #[test]
    fn a_copilot_combo_is_shift_meta_f23() {
        let copilot =
            modifier_only_combo(&[MacroKey::LShift, MacroKey::Meta, MacroKey::F23]).unwrap();
        assert_eq!(copilot.modifiers, MOD_SHIFT | MOD_META);
        assert_eq!(copilot.key, "F23");
        assert_eq!(copilot.format(), "Copilot");
        // Shift+Meta and another key is a chord for the UI picker, not Copilot.
        assert_eq!(
            modifier_only_combo(&[MacroKey::LShift, MacroKey::Meta, MacroKey::F24]),
            None
        );
    }

    #[test]
    fn modifier_only_combos_fold_bits_and_name_the_last_modifier() {
        let meta = modifier_only_combo(&[MacroKey::Meta]).unwrap();
        assert_eq!(meta.modifiers, MOD_META);
        assert_eq!(meta.key, "MetaLeft");
        assert_eq!(meta.format(), "Meta");

        let chord = modifier_only_combo(&[MacroKey::LControl, MacroKey::RShift]).unwrap();
        assert_eq!(chord.modifiers, MOD_CTRL | MOD_SHIFT);
        assert_eq!(chord.key, "LeftShift");
        assert_eq!(chord.format(), "Ctrl+Shift");

        assert_eq!(modifier_only_combo(&[MacroKey::Unicode('t')]), None);
    }
}
