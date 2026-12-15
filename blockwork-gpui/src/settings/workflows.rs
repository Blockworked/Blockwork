//! Settings controls and the actions they offer as daemon snapshots change.

use super::*;
use crate::widgets::ButtonSpec;

fn control<'a>(page: &'a [Section], key: &str) -> Option<&'a Widget> {
    page.iter().flat_map(|s| &s.blocks).find_map(|block| {
        let pieces = match block {
            Block::Row { pieces, .. }
            | Block::Item { pieces, .. }
            | Block::Pieces(pieces)
            | Block::Confirm { pieces, .. } => pieces,
            _ => return None,
        };
        pieces.iter().find_map(|piece| match piece {
            Piece::Control(k, widget) if k == key => Some(widget),
            _ => None,
        })
    })
}

fn button_spec<'a>(page: &'a [Section], key: &str) -> &'a ButtonSpec {
    let Some(Widget::Button(spec)) = control(page, key) else {
        panic!("missing button {key}")
    };
    spec
}

#[test]
fn capture_then_add_uses_the_displayed_macro() {
    let ui = Ui {
        tab: Tab::Hotkeys,
        capture_preview: "Ctrl +".into(),
        ..Default::default()
    };
    let mut state = json!({"macro_names":["First","Second"]});
    let page = sections(&state, &ui);
    assert!(matches!(
        control(&page, "pending_macro"),
        Some(Widget::Choose {
            current: Some(0),
            ..
        })
    ));
    assert!(button_spec(&page, "add_shortcut").disabled);
    assert!(action("add_shortcut", Input::Click, &state, &ui).is_empty());
    assert_eq!(
        action("pending_combo", Input::Click, &state, &ui),
        [Effect::Send("start_pending_combo_capture", json!({}))]
    );

    state["pending_macro_hotkey"] = json!({"macro_index":null, "combo_display":"Ctrl + J"});
    let page = sections(&state, &ui);
    assert_eq!(button_spec(&page, "pending_combo").text, "Ctrl + J");
    assert!(!button_spec(&page, "add_shortcut").disabled);
    assert_eq!(
        action("add_shortcut", Input::Click, &state, &ui),
        [
            Effect::Send("set_pending_macro_idx", json!({"index":0})),
            Effect::Send("add_macro_hotkey", json!({})),
        ]
    );

    // Recapturing must not commit the old combo, even though the daemon still has it.
    state["combo_capture"] = json!({"kind":"Pending"});
    let page = sections(&state, &ui);
    assert_eq!(button_spec(&page, "pending_combo").text, "Ctrl +");
    assert!(button_spec(&page, "add_shortcut").disabled);
    assert!(action("add_shortcut", Input::Click, &state, &ui).is_empty());
    state["combo_capture"] = Value::Null;
    assert_eq!(
        action("pending_macro", Input::Pick(1), &state, &ui),
        [Effect::Send("set_pending_macro_idx", json!({"index":1}))]
    );
    state["pending_macro_hotkey"]["macro_index"] = json!(1);
    assert_eq!(
        action("add_shortcut", Input::Click, &state, &ui),
        [Effect::Send("add_macro_hotkey", json!({}))]
    );
}

#[test]
fn removed_macro_does_not_redirect_a_shortcut_to_the_first_entry() {
    let ui = Ui {
        tab: Tab::Hotkeys,
        ..Default::default()
    };
    let mut state = json!({"macro_names":["First"], "pending_macro_hotkey":{"macro_index":1,"combo_display":"F9"}});
    let page = sections(&state, &ui);
    assert!(matches!(
        control(&page, "pending_macro"),
        Some(Widget::Choose { current: None, .. })
    ));
    assert!(button_spec(&page, "add_shortcut").disabled);
    assert!(action("add_shortcut", Input::Click, &state, &ui).is_empty());
    state["macro_names"] = json!([]);
    assert!(button_spec(&sections(&state, &ui), "pending_combo").disabled);
    assert!(action("pending_combo", Input::Click, &state, &ui).is_empty());
}

#[test]
fn invalid_and_unchanged_ports_do_not_restart_services() {
    let mut ui = Ui {
        tab: Tab::Integrations,
        ..Default::default()
    };
    for (key, field, command, hide) in [
        ("webhook", "webhook_port", "set_webhook", Effect::HideToken),
        (
            "browser",
            "browser_port",
            "set_browser_bridge",
            Effect::HideKey,
        ),
    ] {
        let state = json!({(key): {"enabled":true,"port":9100}});
        for text in ["", "0", "-1", "65536", "oops", "9100"] {
            assert_eq!(
                action(field, Input::Finished(text.into()), &state, &ui),
                [Effect::ClearField(field)]
            );
        }
        let page = sections(&state, &ui);
        assert!(
            matches!(control(&page, field), Some(Widget::Field { text, .. }) if text == "9100")
        );
        assert_eq!(
            action(field, Input::Finished(" 65535 ".into()), &state, &ui),
            [Effect::Send(command, json!({"enabled":true,"port":65535}))]
        );
        ui.fields.insert(field.into(), "65535".into());
        assert_eq!(
            action(key, Input::Toggle(false), &state, &ui),
            [
                Effect::ClearField(field),
                hide,
                Effect::Send(command, json!({"enabled":false,"port":65535})),
            ]
        );
        ui.fields.insert(field.into(), "0".into());
        assert_eq!(
            action(key, Input::Toggle(true), &state, &ui),
            [Effect::ClearField(field), Effect::Reset]
        );
    }
}

#[test]
fn webhook_example_expands_without_fetching_or_revealing_a_token() {
    let mut ui = Ui {
        tab: Tab::Integrations,
        ..Default::default()
    };
    let state = json!({"webhook":{"enabled":true,"port":9100}});
    let page = sections(&state, &ui);
    assert_eq!(button_spec(&page, "example_toggle").icon, "chevron-right");
    assert!(control(&page, "example_copy").is_none());
    assert!(action("example_toggle", Input::Click, &state, &ui).is_empty());
    let page = sections(&state, &ui);
    assert_eq!(button_spec(&page, "example_toggle").icon, "chevron-down");
    assert_eq!(button_spec(&page, "example_copy").text, "Copy");
    let has_example = |page: &[Section], token: &str| {
        page[0]
            .blocks
            .iter()
            .any(|b| matches!(b, Block::Note(text) if text == &webhook_example(token, 9100)))
    };
    assert!(has_example(&page, "<token>"));
    assert_eq!(
        action("example_copy", Input::Click, &state, &ui),
        [Effect::Call("webhook_token", json!({}), Reply::CopyExample)]
    );
    assert!(ui.token.is_none());
    ui.token = Some("shown".into());
    assert!(has_example(&sections(&state, &ui), "shown"));
    action("example_toggle", Input::Click, &state, &ui);
    assert!(!has_example(&sections(&state, &ui), "shown"));
    assert!(control(&sections(&json!({}), &ui), "example_toggle").is_none());
}

#[test]
fn returning_to_editor_settings_shows_the_url_add_will_use() {
    let mut ui = Ui {
        tab: Tab::Editor,
        ..Default::default()
    };
    let draft = " https://example.org/library.json ";
    ui.fields.insert("library_source".into(), draft.into());
    let page = sections(&json!({}), &ui);
    assert!(
        matches!(control(&page, "library_source"), Some(Widget::Field { text, .. }) if text == draft)
    );
    assert!(!button_spec(&page, "library_add").disabled);
}

#[cfg(target_os = "linux")]
#[test]
fn plugin_actions_wrap_and_open_the_selected_install_mode() {
    let mut ui = Ui {
        tab: Tab::Access,
        ..Default::default()
    };
    for (state, installed, label) in [
        ("missing", "", "Install plugin"),
        ("relogin", "6.5", "Update plugin"),
    ] {
        let plugin = json!({"state":state, "installed_for":installed, "kwin":"6.5"});
        ui.background = Some(json!({"plugin":plugin, "ready":false}));
        let page = sections(&json!({}), &ui);
        let Block::Pieces(actions) = &page[0].blocks[1] else {
            panic!("plugin actions need a wrapping row")
        };
        assert_eq!(button_spec(&page, "kwin_install").text, label);
        assert_eq!(
            control(&page, "kwin_remove").is_some(),
            !installed.is_empty()
        );
        assert_eq!(control(&page, "kwin_build").is_some(), state == "relogin");
        for (key, build) in [("kwin_install", false), ("kwin_build", true)] {
            if build && state != "relogin" {
                continue;
            }
            assert!(
                actions
                    .iter()
                    .any(|p| matches!(p, Piece::Control(k, _) if k == key))
            );
            assert_eq!(
                action(key, Input::Click, &json!({}), &ui),
                [Effect::Dialog(crate::dialogs::Kind::KwinPlugin {
                    plugin: plugin.clone(),
                    build,
                    busy: false,
                    outcome: String::new(),
                    failed: false,
                })]
            );
        }
    }
}
