//! What EditorPage.qml's toolbar shows: its collapse tiers, the macro and
//! edit menus and the Record button's label.

use blockstitch_view::popups::MenuItem;
use blockwork_client::i18n::translate;
use serde_json::Value;

/// Collapse stages: 1 Record icon-only, 2 Run icon-only, 3 undo/redo/save in a menu.
pub fn tier(width: f64) -> u8 {
    if width < 700.0 {
        3
    } else if width < 780.0 {
        2
    } else if width < 860.0 {
        1
    } else {
        0
    }
}

/// The library button's width in a toolbar `width` wide.
pub fn library_width(width: f64) -> f64 {
    (width * 0.2).clamp(110.0, 240.0)
}

/// A menu row and the command or dialog it stands for.
#[derive(Debug, Clone)]
pub struct Row {
    pub action: &'static str,
    pub item: MenuItem,
}

fn row(locale: &str, action: &'static str, icon: &str, text: &'static str, enabled: bool) -> Row {
    Row {
        action,
        item: MenuItem {
            text: translate(locale, "EditorPage", text).to_owned(),
            icon_name: icon.into(),
            enabled,
            ..Default::default()
        },
    }
}

fn danger(mut r: Row) -> Row {
    r.item.danger = true;
    r
}

/// Menu actions that go straight to the daemon without arguments.
pub fn menu_command(action: &str) -> Option<&str> {
    match action {
        "trainer" => Some("open_detector_trainer"),
        "undo" | "redo" | "save_macro" | "clear_breakpoints" | "emergency_stop" => Some(action),
        _ => None,
    }
}

/// The macro actions menu, in EditorPage's order.
pub fn macro_menu(locale: &str, state: &Value) -> Vec<Row> {
    let has_macro = !state["current_macro"].is_null();
    let breakpoints = state["breakpoints"]
        .as_array()
        .is_some_and(|b| !b.is_empty());
    vec![
        row(locale, "trainer", "crosshair", "Detector trainer…", true),
        row(
            locale,
            "macro_settings",
            "sliders",
            "Macro settings",
            has_macro,
        ),
        row(locale, "signals", "navigation", "Signals…", has_macro),
        row(locale, "globals", "variable", "Globals…", true),
        row(locale, "new_macro", "plus", "New macro", true),
        row(locale, "template", "sparkles", "New from template...", true),
        row(
            locale,
            "duplicate_macro",
            "copy",
            "Duplicate macro",
            has_macro,
        ),
        row(locale, "export_macro", "upload", "Export...", has_macro),
        row(
            locale,
            "export_runnable",
            "play",
            "Export as runnable…",
            has_macro,
        ),
        row(locale, "inspector", "crosshair", "Inspector…", true),
        row(
            locale,
            "clear_breakpoints",
            "circle-dot",
            "Clear breakpoints",
            breakpoints,
        ),
        danger(row(
            locale,
            "emergency_stop",
            "octagon",
            "Emergency stop",
            true,
        )),
        danger(row(
            locale,
            "remove_macro",
            "trash",
            "Delete macro",
            has_macro,
        )),
    ]
}

/// Undo, redo and save, for the narrowest toolbar.
pub fn edit_menu(locale: &str, state: &Value) -> Vec<Row> {
    vec![
        row(locale, "undo", "undo", "Undo", state["can_undo"] == true),
        row(locale, "redo", "redo", "Redo", state["can_redo"] == true),
        row(
            locale,
            "save_macro",
            "save",
            "Save macro",
            !state["current_macro"].is_null(),
        ),
    ]
}

/// The debugger bar's tooltips.
pub fn tooltip(key: &str) -> Option<&'static str> {
    Some(match key {
        "pause" => "Pause before the next block (F8)",
        "resume" => "Run on until the next breakpoint (F8)",
        "step" => "Run one block, then pause again (F10)",
        _ => return None,
    })
}

/// The recording phase: "Idle", "Countdown" or "Active".
pub fn phase(state: &Value) -> &str {
    state["recording_phase"]["phase"].as_str().unwrap_or("Idle")
}

/// Counting down or recording: the canvas stays locked for both.
pub fn recording_busy(state: &Value) -> bool {
    matches!(phase(state), "Countdown" | "Active")
}

pub fn recording_label(locale: &str, state: &Value) -> String {
    let t = |s| translate(locale, "EditorPage", s).to_owned();
    match phase(state) {
        "Countdown" => t("Cancel (%1)").replace(
            "%1",
            &state["recording_phase"]["countdown"]
                .as_u64()
                .unwrap_or(0)
                .to_string(),
        ),
        "Active" => t("Stop"),
        _ => t("Record"),
    }
}

/// The record button's glyph: a stop square, a cancel cross or a dot.
pub fn recording_icon(state: &Value) -> &'static str {
    match phase(state) {
        "Active" => "square",
        "Countdown" => "x",
        _ => "circle",
    }
}

/// Wide enough for the longest label, so the toolbar doesn't shift as the
/// countdown ticks: text, glyph, spacing and padding.
pub fn record_width(widest_label: f64) -> f64 {
    widest_label.ceil() + 16.0 + 8.0 + 24.0
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn tiers_follow_the_qt_toolbar() {
        assert_eq!(tier(1220.0), 0);
        assert_eq!(tier(860.0), 0);
        assert_eq!(tier(859.0), 1);
        assert_eq!(tier(780.0), 1);
        assert_eq!(tier(779.0), 2);
        assert_eq!(tier(700.0), 2);
        assert_eq!(tier(699.0), 3);
        assert_eq!(library_width(1220.0), 240.0);
        assert_eq!(library_width(600.0), 120.0);
        assert_eq!(library_width(400.0), 110.0);
    }

    #[test]
    fn menus_enable_what_the_state_allows() {
        let empty = json!({"current_macro": null, "breakpoints": []});
        let enabled = |rows: Vec<Row>| {
            rows.into_iter()
                .filter(|r| r.item.enabled)
                .map(|r| r.action)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            enabled(macro_menu("", &empty)),
            [
                "trainer",
                "globals",
                "new_macro",
                "template",
                "inspector",
                "emergency_stop"
            ]
        );
        let open = json!({"current_macro": {"id": "a"}, "breakpoints": ["b"], "can_undo": true});
        assert_eq!(enabled(macro_menu("", &open)).len(), 13);
        assert_eq!(enabled(edit_menu("", &open)), ["undo", "save_macro"]);
        let rows = macro_menu("", &open);
        assert!(rows.iter().filter(|r| r.item.danger).count() == 2);
        assert_eq!(rows[1].item.text, "Macro settings");
    }

    #[test]
    fn trainer_menu_opens_the_page_even_without_a_macro() {
        for current in [json!(null), json!({"id": "a"})] {
            let rows = macro_menu("", &json!({"current_macro": current}));
            let trainer = rows
                .iter()
                .find(|row| row.item.text == "Detector trainer…")
                .unwrap();
            assert!(trainer.item.enabled);
            assert_eq!(menu_command(trainer.action), Some("open_detector_trainer"));
        }
    }

    #[test]
    fn record_button_follows_the_phase() {
        let idle = json!({"recording_phase": {"phase": "Idle"}});
        let counting = json!({"recording_phase": {"phase": "Countdown", "countdown": 3}});
        let active = json!({"recording_phase": {"phase": "Active"}});
        assert_eq!(recording_label("", &idle), "Record");
        assert_eq!(recording_label("", &counting), "Cancel (3)");
        assert_eq!(recording_label("", &active), "Stop");
        assert_eq!(recording_icon(&counting), "x");
        assert!(recording_busy(&counting) && recording_busy(&active) && !recording_busy(&idle));
        assert_eq!(record_width(60.2), 109.0);
    }
}
