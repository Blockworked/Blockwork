//! Keyboard handling that must not assume a US layout.

use gpui::Modifiers;

/// Main.qml's modifier bits for a captured combo. GPUI drops Shift from a
/// keystroke whose key is a digit or symbol (AZERTY's Shift+1 arrives as a
/// bare "1") while Qt keeps it, so take Shift from the keys actually held.
pub fn combo_modifiers(keystroke: &Modifiers, held: &Modifiers) -> u8 {
    let mut m = *keystroke;
    m.shift |= held.shift;
    crate::settings::modifier_bits(&m)
}

#[cfg(test)]
mod tests {
    use super::*;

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
