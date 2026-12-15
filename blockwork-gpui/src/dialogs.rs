//! The editor page's dialogs the G6 flows need: new macro, delete macro,
//! move to folder, start from a template and recording settings. Each maps
//! onto StitchDialog's spec and the daemon command its accept sends.

use blockstitch_view::popups::Dialog;
use blockwork_client::i18n::translate;
use serde_json::{Value, json};

#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    NewMacro,
    /// A library row's macro; `None` is the open one.
    DeleteMacro {
        id: Option<String>,
        name: String,
    },
    MoveToFolder {
        id: String,
        name: String,
        folder: String,
    },
    Template,
    RecordingSettings,
    ImageFile(crate::image_file::Picker),
    TouchPaths(std::rc::Rc<crate::touch_paths::Editor>),
    RecordingReview(crate::recording_review::Review),
    /// An import waiting for review (`import_review` in the state).
    ImportReview {
        /// Settings the user unticked or ticked, by key.
        keep: Vec<(String, bool)>,
        /// Guarded abilities allowed without asking.
        allow: Vec<String>,
    },
    /// Picks the macros for a bundle; `included` adds the macros they run.
    Bundle {
        name: String,
        selected: Vec<String>,
        included: Vec<String>,
    },
    Message {
        title: String,
        text: String,
    },
    /// The open macro's settings, on tab 0 General, 1 Triggers or 2 Permissions.
    MacroSettings {
        tab: usize,
    },
    /// Settings' language list; `selected` is the row picked so far.
    Language {
        selected: String,
    },
    Diagnostics {
        report: Option<String>,
        error: String,
    },
    /// Settings' secret dialog; `editing` names the secret being changed.
    Secret {
        editing: String,
    },
    /// Installs or rebuilds the KWin background input plugin.
    KwinPlugin {
        plugin: Value,
        build: bool,
        busy: bool,
        outcome: String,
        failed: bool,
    },
    /// The schedule, app, launch, signal and data dialogs (`block_dialogs`).
    Block(crate::block_dialogs::BlockDialog),
}

/// One row of the language dialog: code, name and percent translated
/// (negative for System default).
#[derive(Debug, Clone, PartialEq)]
pub struct Language {
    pub id: String,
    pub text: String,
    pub percent: f64,
}

/// The languages matching `query`, System default always first.
pub fn languages(locale: &str, query: &str) -> Vec<Language> {
    let mut rows: Vec<Language> = blockwork_client::i18n::language_details()
        .into_iter()
        .map(|d| Language {
            text: crate::settings::language_name(&d.id),
            percent: if d.total > 0 {
                100.0 * d.translated as f64 / d.total as f64
            } else {
                0.0
            },
            id: d.id,
        })
        .collect();
    rows.sort_by_key(|r| crate::settings::name_order(&r.text));
    let q = query.trim().to_lowercase();
    rows.retain(|r| r.text.to_lowercase().contains(&q) || r.id.to_lowercase().contains(&q));
    rows.insert(
        0,
        Language {
            id: String::new(),
            text: tr(locale, "SettingsPage", "System default"),
            percent: -1.0,
        },
    );
    rows
}

fn tr(locale: &str, context: &str, source: &str) -> String {
    translate(locale, context, source).to_owned()
}

/// StitchDialog's width in a window `ww` wide, as `preferredWidth` caps it.
pub fn width(preferred: f64, ww: f64) -> f64 {
    preferred.min((ww - 32.0).max(0.0))
}

/// How tall the template grid is for `count` cards.
pub fn template_height(count: usize, wide: bool) -> f64 {
    let rows = if wide { count.div_ceil(2) } else { count };
    (rows as f64 * 102.0 - 10.0).max(0.0)
}

/// The dialog's frame: title, width, content height and footer buttons.
pub fn spec(kind: &Kind, locale: &str, state: &Value, window: (f64, f64)) -> Dialog {
    let (ww, wh) = window;
    let app = |s| tr(locale, "AppDialog", s);
    let ok_cancel = |ok: String| vec![(ok, true), (app("Cancel"), false)];
    let (title, preferred, content_height, buttons) = match kind {
        Kind::Block(d) => return crate::block_dialogs::spec(d, locale, state, window, None),
        // A 260 px dialog: header 58, padding 4 and 6, footer 64.
        Kind::NewMacro => (
            tr(locale, "NewMacroDialog", "New macro"),
            560.0,
            128.0,
            ok_cancel(tr(locale, "NewMacroDialog", "Create")),
        ),
        Kind::DeleteMacro { .. } => (
            tr(locale, "EditorPage", "Delete macro?"),
            444.0,
            18.0,
            vec![(app("Yes"), true), (app("Cancel"), false)],
        ),
        Kind::MoveToFolder { .. } => {
            let folders = folders(state).len();
            (
                tr(locale, "LibraryPanel", "Move to folder"),
                444.0,
                if folders > 0 { 124.0 } else { 90.0 },
                ok_cancel(app("OK")),
            )
        }
        Kind::Template => {
            let w = width(604.0, ww);
            let count = state["templates"].as_array().map_or(0, Vec::len);
            let h = template_height(count, w - 44.0 > 520.0);
            (
                tr(locale, "EditorPage", "Start from a template"),
                604.0,
                h.min(wh - 32.0 - 58.0 - 4.0 - 6.0 - 64.0).max(0.0),
                vec![(app("Cancel"), false)],
            )
        }
        Kind::RecordingReview(_) => (
            tr(locale, "RecordingReviewDialog", "Review recording"),
            544.0,
            (wh - 164.0).clamp(0., 480.),
            vec![
                (tr(locale, "RecordingReviewDialog", "Insert blocks"), true),
                (tr(locale, "RecordingReviewDialog", "Discard"), false),
            ],
        ),
        Kind::TouchPaths(_) => (
            tr(locale, "TouchPathsDialog", "Touch paths"),
            800.,
            (wh - 164.).clamp(0., 518.),
            ok_cancel(tr(locale, "TouchPathsDialog", "Apply")),
        ),
        Kind::ImageFile(_) => (
            tr(locale, "EditorPage", "Use an image file"),
            512.,
            120.,
            ok_cancel(app("OK")),
        ),
        Kind::RecordingSettings => (
            tr(locale, "RecordingSettingsDialog", "Recording settings"),
            444.0,
            recording_height(state),
            vec![(app("Close"), false)],
        ),
        Kind::ImportReview { .. } => (
            match state["import_review"]["name"].as_str() {
                Some(name) => tr(locale, "MacroFiles", "Import \"%1\"?").replace("%1", name),
                None => tr(locale, "MacroFiles", "Import macro"),
            },
            504.0,
            review_height(&state["import_review"]).min(wh - 32.0 - 58.0 - 4.0 - 6.0 - 64.0),
            ok_cancel(tr(locale, "MacroFiles", "Import")),
        ),
        Kind::Bundle { .. } => {
            let count = state["library"].as_array().map_or(0, Vec::len) as f64;
            (
                tr(locale, "MacroFiles", "Choose macros to export"),
                504.0,
                (24.0 + 28.0 * count).min(400.0),
                ok_cancel(tr(locale, "MacroFiles", "Save bundle...")),
            )
        }
        Kind::Message { title, text } => (
            title.clone(),
            444.0,
            18.0 * (text.chars().count() as f64 / 56.0).ceil().max(1.0),
            vec![(app("OK"), true)],
        ),
        // 660 px tall at most, less the frame.
        Kind::MacroSettings { .. } => (
            tr(locale, "EditorPage", "Macro settings"),
            560.0,
            (660.0f64.min(wh - 32.0) - 58.0 - 4.0 - 6.0 - 64.0).max(0.0),
            vec![(app("Close"), false)],
        ),
        // 620 px tall at most, less the frame.
        Kind::Language { .. } => (
            tr(locale, "SettingsPage", "Choose language"),
            560.0,
            (620.0f64.min(wh - 32.0) - 58.0 - 4.0 - 6.0 - 64.0).max(0.0),
            ok_cancel(app("OK")),
        ),
        Kind::Diagnostics { .. } => (
            tr(locale, "InputDiagnosticsDialog", "Input diagnostics"),
            444.0,
            32.0 + 10.0 + 300.0 + 10.0 + 38.0,
            vec![(app("Close"), false)],
        ),
        // Two labels and two fields, 8 apart.
        Kind::Secret { editing } => (
            if editing.is_empty() {
                tr(locale, "SettingsPage", "Add a secret")
            } else {
                tr(locale, "SettingsPage", "Change \"%1\"").replace("%1", editing)
            },
            424.0,
            124.0,
            ok_cancel(app("OK")),
        ),
        Kind::KwinPlugin { .. } => (
            tr(locale, "KwinPluginDialog", "Background input plugin"),
            444.0,
            220.0,
            vec![(app("Close"), false)],
        ),
    };
    Dialog {
        title,
        show_close: !matches!(kind, Kind::RecordingReview(_)),
        width: width(preferred, ww),
        content_height,
        buttons,
    }
}

/// The import review's column at 460 px: 18 a line, 24 a row, spacing 10.
fn review_height(review: &Value) -> f64 {
    let len = |key: &str| review[key].as_array().map_or(0, Vec::len);
    let caps = review["capabilities"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let mut parts = vec![18.0];
    if len("macros") > 1 {
        parts.push(18.0);
    }
    parts.extend(caps.iter().map(|_| 24.0));
    if caps.iter().any(|c| c["risky"] == true) {
        parts.push(32.0);
    }
    if len("notes") > 0 {
        parts.push(24.0);
        parts.extend((0..len("notes")).map(|_| 18.0));
    }
    if len("custom_settings") > 0 {
        parts.push(24.0);
        parts.extend((0..len("custom_settings")).map(|_| 28.0));
    }
    parts.iter().sum::<f64>() + 10.0 * (parts.len() - 1) as f64
}

/// RecordingSettingsDialog's column: switches 24 high, notes 16, spacing 14.
fn recording_height(state: &Value) -> f64 {
    let mut parts = vec![24.0, 24.0, 16.0];
    if state["touch_recording_supported"] == true {
        parts.push(24.0);
    }
    parts.push(24.0);
    if state["controller_input_enabled"] != true {
        parts.push(16.0);
    }
    parts.push(24.0);
    parts.push(1.0);
    // Countdown title, note, slider row.
    parts.push(18.0 + 6.0 + 16.0 + 6.0 + 32.0);
    parts.iter().sum::<f64>() + 14.0 * (parts.len() - 1) as f64
}

/// Every folder in the library, sorted.
pub fn folders(state: &Value) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for e in state["library"].as_array().into_iter().flatten() {
        if let Some(f) = e["folder"].as_str().filter(|f| !f.is_empty())
            && !out.iter().any(|o| o == f)
        {
            out.push(f.to_owned());
        }
    }
    out.sort_by_key(|f| f.to_lowercase());
    out
}

/// The command footer button `index` sends, with `text` the dialog's field.
pub fn accept(kind: &Kind, index: usize, text: &str) -> Option<(&'static str, Value)> {
    if index != 0 {
        return None;
    }
    match kind {
        Kind::NewMacro => {
            let title = text.trim();
            (!title.is_empty()).then(|| {
                (
                    "new_macro",
                    json!({
                        "title": title, "speedMultiplier": 1, "maxRunSecs": 0,
                        "maxLoopIterations": 0, "alwaysListen": false, "catchUpMissed": false,
                        "onlyInWindow": "", "power": "Any", "activeFrom": "", "activeUntil": "",
                        "activeDays": 0, "permissions": null
                    }),
                )
            })
        }
        Kind::DeleteMacro { id: Some(id), .. } => Some(("delete_macro", json!({"id": id}))),
        Kind::DeleteMacro { id: None, .. } => Some(("remove_macro", json!({}))),
        Kind::MoveToFolder { id, .. } => {
            Some(("set_macro_folder", json!({"id": id, "folder": text})))
        }
        Kind::Language { selected } => Some(("set_language", json!({"language": selected}))),
        Kind::ImportReview { keep, allow } => Some((
            "confirm_import_macro",
            json!({
                "keepSettings": keep
                    .iter()
                    .map(|(k, v)| (k.clone(), Value::Bool(*v)))
                    .collect::<serde_json::Map<_, _>>(),
                "allow": allow,
            }),
        )),
        Kind::Template
        | Kind::Secret { .. }
        | Kind::RecordingSettings
        | Kind::TouchPaths(_)
        | Kind::ImageFile(_)
        | Kind::RecordingReview(_)
        | Kind::MacroSettings { .. }
        | Kind::Bundle { .. }
        | Kind::Message { .. }
        | Kind::Diagnostics { .. }
        | Kind::KwinPlugin { .. }
        | Kind::Block(_) => None,
    }
}

/// The secret dialog's OK: `set_secret` once both a name and a value are in.
pub fn secret(name: &str, value: &str) -> Option<(&'static str, Value)> {
    let name = name.trim();
    (!name.is_empty() && !value.is_empty())
        .then(|| ("set_secret", json!({"name": name, "value": value})))
}

/// Footer buttons drawn in `danger`: deleting a macro can't be undone.
pub fn danger_buttons(kind: &Kind) -> Vec<usize> {
    match kind {
        Kind::DeleteMacro { .. } => vec![0],
        _ => vec![],
    }
}

/// Whether the dialog is busy: no close button, and Escape or a press
/// outside does nothing (`closePolicy: busy ? NoAutoClose : CloseOnEscape`).
pub fn busy(kind: &Kind) -> bool {
    match kind {
        // Only an explicit insert or discard can resolve a staged recording.
        Kind::RecordingReview(_) => true,
        Kind::TouchPaths(paths) => paths.busy(),
        Kind::ImageFile(picker) => picker.busy(),
        Kind::KwinPlugin { busy, .. } => *busy,
        _ => false,
    }
}

/// Whether footer button `index` can be pressed, with `text` the field:
/// Create waits for a title, and a busy dialog has no Close.
pub fn button_enabled(kind: &Kind, index: usize, text: &str) -> bool {
    match kind {
        Kind::NewMacro => index != 0 || !text.trim().is_empty(),
        Kind::RecordingReview(review) => review.enabled(index),
        Kind::TouchPaths(paths) => !paths.busy() && (index != 0 || paths.valid()),
        Kind::ImageFile(picker) => !picker.busy() && (index != 0 || !text.trim().is_empty()),
        Kind::Bundle { selected, .. } => index != 0 || !selected.is_empty(),
        _ => !busy(kind),
    }
}

/// The field that takes the keyboard when the dialog opens, and whether
/// its text starts selected.
pub fn focus_field(kind: &Kind) -> Option<(&'static str, bool)> {
    match kind {
        Kind::NewMacro | Kind::ImageFile(_) => Some(("dialog:field", false)),
        Kind::MoveToFolder { .. } => Some(("dialog:field", true)),
        Kind::Secret { editing } if editing.is_empty() => Some(("dialog:secret_name", false)),
        Kind::Secret { .. } => Some(("dialog:field", false)),
        _ => None,
    }
}

/// Whether footer button `index` closes the dialog. A new macro needs a title.
pub fn closes(kind: &Kind, index: usize, text: &str) -> bool {
    !matches!(kind, Kind::RecordingReview(_))
        && !(matches!(kind, Kind::ImageFile(_) | Kind::TouchPaths(_)) && (busy(kind) || index == 0))
        && !(index == 0 && *kind == Kind::NewMacro && text.trim().is_empty())
}

/// What a footer button or the close button sends besides `accept`: an
/// import review that is not accepted is cancelled.
pub fn dismissed(kind: &Kind, index: Option<usize>) -> Option<(&'static str, Value)> {
    (matches!(kind, Kind::ImportReview { .. }) && index != Some(0))
        .then(|| ("cancel_import_macro", json!({})))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialogs_send_the_qt_commands() {
        assert_eq!(accept(&Kind::NewMacro, 0, "  "), None);
        assert!(!closes(&Kind::NewMacro, 0, ""));
        assert!(closes(&Kind::NewMacro, 1, ""));
        let (command, args) = accept(&Kind::NewMacro, 0, " Farm ").unwrap();
        assert_eq!(command, "new_macro");
        assert_eq!(args["title"], "Farm");
        assert_eq!(args["power"], "Any");
        let delete = Kind::DeleteMacro {
            id: Some("m".into()),
            name: "Farm".into(),
        };
        assert_eq!(
            accept(&delete, 0, ""),
            Some(("delete_macro", json!({"id": "m"})))
        );
        assert_eq!(accept(&delete, 1, ""), None);
        let current = Kind::DeleteMacro {
            id: None,
            name: String::new(),
        };
        assert_eq!(accept(&current, 0, "").unwrap().0, "remove_macro");
        let language = Kind::Language {
            selected: "de".into(),
        };
        assert_eq!(
            accept(&language, 0, ""),
            Some(("set_language", json!({"language": "de"})))
        );
        assert_eq!(accept(&language, 1, ""), None);
        let mv = Kind::MoveToFolder {
            id: "m".into(),
            name: "Farm".into(),
            folder: String::new(),
        };
        assert_eq!(
            accept(&mv, 0, "Work"),
            Some(("set_macro_folder", json!({"id": "m", "folder": "Work"})))
        );
    }

    #[test]
    fn secrets_and_busy_dialogs_follow_qt() {
        assert_eq!(secret(" ", "v"), None);
        assert_eq!(secret("api", ""), None);
        assert_eq!(
            secret(" api ", "v"),
            Some(("set_secret", json!({"name": "api", "value": "v"})))
        );
        let change = Kind::Secret {
            editing: "api".into(),
        };
        assert_eq!(accept(&change, 0, "v"), None);
        assert!(closes(&change, 0, ""));
        assert_eq!(focus_field(&change), Some(("dialog:field", false)));
        let add = Kind::Secret {
            editing: String::new(),
        };
        assert_eq!(focus_field(&add), Some(("dialog:secret_name", false)));
        assert_eq!(
            spec(&add, "", &json!({}), (1220.0, 850.0)).title,
            "Add a secret"
        );
        assert_eq!(
            spec(&change, "", &json!({}), (1220.0, 850.0)).title,
            "Change \"api\""
        );
        assert!(!button_enabled(&Kind::NewMacro, 0, " "));
        assert!(button_enabled(&Kind::NewMacro, 0, "Farm"));
        assert!(button_enabled(&Kind::NewMacro, 1, ""));
        let kwin = |busy| Kind::KwinPlugin {
            plugin: Value::Null,
            build: false,
            busy,
            outcome: String::new(),
            failed: false,
        };
        assert!(busy(&kwin(true)) && !busy(&kwin(false)));
        assert!(!button_enabled(&kwin(true), 0, ""));
    }

    #[test]
    fn frames_follow_the_qml_sizes() {
        let state = json!({
            "library": [{"folder": "work"}, {"folder": ""}, {"folder": "Games"}, {"folder": "work"}],
            "templates": [{}, {}, {}],
        });
        assert_eq!(folders(&state), ["Games", "work"]);
        let new = spec(&Kind::NewMacro, "", &state, (1220.0, 850.0));
        assert_eq!((new.width, new.content_height), (560.0, 128.0));
        assert_eq!(new.buttons[0], ("Create".to_owned(), true));
        assert_eq!(width(560.0, 500.0), 468.0);
        let templates = spec(&Kind::Template, "", &state, (1220.0, 850.0));
        assert_eq!(templates.content_height, 194.0);
        assert_eq!(template_height(3, false), 296.0);
        let language = spec(
            &Kind::Language {
                selected: String::new(),
            },
            "",
            &state,
            (1256.0, 886.0),
        );
        assert_eq!((language.width, language.content_height), (560.0, 488.0));
    }

    #[test]
    fn languages_filter_and_keep_system_first() {
        let all = languages("", "");
        assert_eq!(all[0].id, "");
        assert!(all[0].percent < 0.0);
        assert!(all.len() > 20);
        assert!(
            all.iter()
                .any(|l| l.id == "en" && (l.percent - 100.0).abs() < 1e-9)
        );
        let german = languages("", "deut");
        assert_eq!(german.len(), 2);
        assert_eq!(german[1].id, "de");
        assert_eq!(languages("", "pt_br")[1].id, "pt_BR");
    }
}
