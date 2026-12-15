//! MacroFiles.qml's flows: import with its review and bundles.

use std::{collections::HashMap, path::PathBuf};

use blockstitch_gpui::controls::ControlEvent;
use blockstitch_gpui::list_scroll::ListScroll;
use blockwork_client::i18n::translate;
use gpui::{Context, PathPromptOptions, Window, div, prelude::*, px};
use serde_json::{Value, json};

use crate::dialogs::Kind;
use crate::widgets::Widget;
use crate::{Pending, Shell, frame};

/// Where save dialogs start: Documents, or home.
fn documents() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let documents = home.join("Documents");
    if documents.is_dir() { documents } else { home }
}

/// What the exported folder holds: its own Blockwork, or the installed one.
pub fn runnable_text(locale: &str, made: Option<&Value>) -> String {
    let made = made.cloned().unwrap_or_default();
    let text = if made["portable"] == true {
        "Open %1 to run the macro without the editor. The folder has its own copy of Blockwork, so it also works on a computer without Blockwork."
    } else {
        "Open %1 to run the macro without the editor. It uses the Blockwork installed on this computer."
    };
    translate(locale, "MacroFiles", text)
        .replace("%1", made["launcher"].as_str().unwrap_or_default())
}

/// MacroFiles.capabilityLabel.
pub(crate) fn capability_label(locale: &str, cap: &Value) -> String {
    let t = |s| translate(locale, "MacroFiles", s).to_owned();
    match cap["kind"].as_str().unwrap_or_default() {
        "commands" => t("Runs commands and opens or closes apps"),
        "secrets" => t("Reads your saved secrets"),
        "network" => t("Goes online"),
        "browser" => t("Controls your web browser (clicks, types and reads pages)"),
        "files_write" => t("Writes to files"),
        "files_read" => t("Reads files and folders"),
        "input" => t("Presses keys, clicks and moves the mouse"),
        "clipboard" => t("Reads or changes the clipboard"),
        "windows" => t("Reads or controls other apps and windows"),
        "triggers" => {
            t("Starts on its own (schedules, keys, typing, apps, idle, windows, files and more)")
        }
        "screen" => t("Reads the screen (colors, images and text)"),
        "macros" => t("Runs or stops your other macros"),
        "globals" => t("Reads or changes global variables"),
        _ => cap["label"].as_str().unwrap_or_default().to_owned(),
    }
}

fn setting_label(locale: &str, setting: &Value) -> String {
    let t = |s| translate(locale, "MacroFiles", s).to_owned();
    match setting["key"].as_str().unwrap_or_default() {
        "always_listen" => t("Always listen for events, even when a different macro is selected"),
        "catch_up_missed" => {
            t("Run schedules it missed while Blockwork was closed or the computer slept")
        }
        _ => setting["label"].as_str().unwrap_or_default().to_owned(),
    }
}

/// A bundle's file name, as `saveBundle` cleans it.
pub fn bundle_file(name: &str) -> String {
    let name = if name.is_empty() { "macros" } else { name };
    let clean: String = name
        .chars()
        .map(|c| if r#"\/:*?"<>|"#.contains(c) { '_' } else { c })
        .collect();
    format!("{clean}.blockwork")
}

/// Qt's `%n` plural for English and languages with one form.
fn count_text(text: String, n: u64) -> String {
    let text = text.replace("%n", &n.to_string());
    if n == 1 {
        text.replace("(s)", "")
    } else {
        text.replace("(s)", "s")
    }
}

/// Show the new selection immediately and ignore replies for older selections.
fn bundle_request(kind: &mut Kind, pending: &mut HashMap<String, Pending>) -> Option<Value> {
    let Kind::Bundle {
        selected, included, ..
    } = kind
    else {
        return None;
    };
    pending.retain(|_, p| !matches!(p, Pending::BundleIds));
    included.clone_from(selected);
    (!selected.is_empty()).then(|| json!({"macroIds": selected}))
}

impl Shell {
    pub(crate) fn import_macro(&mut self, cx: &mut Context<Self>) {
        let prompt = translate(self.locale(), "MacroFiles", "Import a macro").to_owned();
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(prompt.into()),
        });
        cx.spawn(async move |shell, cx| {
            if let Ok(Ok(Some(paths))) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = shell.update(cx, |shell, cx| {
                    let path = path.to_string_lossy().into_owned();
                    shell.request("import_macro", json!({"path": path}), cx);
                });
            }
        })
        .detach();
    }

    /// Opens or closes the review as the daemon stages and settles an import.
    pub(crate) fn sync_import_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let staged = !self.state_json["import_review"].is_null();
        let open = matches!(
            self.dialog.as_ref().map(|d| &d.kind),
            Some(Kind::ImportReview { .. })
        );
        if staged && !open {
            let keep = vec![];
            let allow = vec![];
            self.open_dialog(Kind::ImportReview { keep, allow }, window, cx);
        } else if !staged && open {
            self.close_dialog(cx);
        }
    }

    pub(crate) fn open_bundle(
        &mut self,
        ids: Vec<String>,
        name: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.library = None;
        self.open_dialog(
            Kind::Bundle {
                name,
                selected: ids.clone(),
                included: ids,
            },
            window,
            cx,
        );
        self.ask_bundle_ids(cx);
    }

    /// `bundle_macro_ids`: the selection plus the macros it runs.
    fn ask_bundle_ids(&mut self, cx: &mut Context<Self>) {
        let Some(dialog) = self.dialog.as_mut() else {
            return;
        };
        let Some(args) = bundle_request(&mut dialog.kind, &mut self.pending) else {
            return;
        };
        let key = self.send("bundle_macro_ids", args, None, cx);
        self.pending.insert(key, Pending::BundleIds);
    }

    /// MacroFiles.exportRunnable: a folder with the macro and a launcher.
    pub(crate) fn export_runnable(&mut self, id: String, cx: &mut Context<Self>) {
        let prompt = translate(
            self.locale(),
            "MacroFiles",
            "Choose where to put the runnable macro",
        )
        .to_owned();
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(prompt.into()),
        });
        cx.spawn(async move |shell, cx| {
            if let Ok(Ok(Some(paths))) = picked.await
                && let Some(folder) = paths.into_iter().next()
            {
                let _ = shell.update(cx, |shell, cx| {
                    let folder = folder.to_string_lossy().into_owned();
                    let args = json!({"macroId": id, "folder": folder});
                    let key = shell.send("export_runnable", args, None, cx);
                    shell.pending.insert(key, Pending::RunnableExported);
                });
            }
        })
        .detach();
    }

    pub(crate) fn save_bundle(&mut self, ids: Vec<String>, name: String, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_new_path(&documents(), Some(&bundle_file(&name)));
        cx.spawn(async move |shell, cx| {
            if let Ok(Ok(Some(path))) = picked.await {
                let _ = shell.update(cx, |shell, cx| {
                    let path = path.to_string_lossy().into_owned();
                    let args = json!({"macroIds": ids, "name": name, "path": path});
                    let key = shell.send("export_bundle", args, None, cx);
                    shell.pending.insert(key, Pending::BundleExported);
                });
            }
        })
        .detach();
    }

    /// Replies for these flows; false when `pending` is not one of them.
    pub(crate) fn files_reply(
        &mut self,
        pending: &Pending,
        data: Option<Value>,
        error: Option<String>,
        window: Option<&mut Window>,
        cx: &mut Context<Self>,
    ) -> bool {
        match pending {
            Pending::BundleIds => {
                if let (Some(Kind::Bundle { included, .. }), Some(ids)) = (
                    self.dialog.as_mut().map(|d| &mut d.kind),
                    data.as_ref().and_then(|d| d.as_array()),
                ) {
                    *included = ids
                        .iter()
                        .filter_map(|id| id.as_str().map(str::to_owned))
                        .collect();
                }
                if let Some(error) = error {
                    self.status = Some(error);
                }
            }
            Pending::BundleExported => {
                let locale = self.locale().to_owned();
                let t = |s| translate(&locale, "MacroFiles", s).to_owned();
                let (title, text) = match error {
                    Some(error) => (t("Something went wrong"), error),
                    None => {
                        let count = data.as_ref().and_then(Value::as_u64).unwrap_or(0);
                        let text = t("Exported %n macro(s), including any macros they run.");
                        (t("Bundle exported"), count_text(text, count))
                    }
                };
                if let Some(window) = window {
                    self.open_dialog(Kind::Message { title, text }, window, cx);
                } else {
                    self.status = Some(text);
                }
            }
            Pending::RunnableExported => {
                let locale = self.locale().to_owned();
                let t = |s| translate(&locale, "MacroFiles", s).to_owned();
                let (title, text) = match error {
                    Some(error) => (t("Something went wrong"), error),
                    None => (
                        t("Runnable macro exported"),
                        runnable_text(&locale, data.as_ref()),
                    ),
                };
                if let Some(window) = window {
                    self.open_dialog(Kind::Message { title, text }, window, cx);
                } else {
                    self.status = Some(text);
                }
            }
            _ => return false,
        }
        cx.notify();
        true
    }

    pub(crate) fn files_control(
        &mut self,
        control: &str,
        event: &ControlEvent,
        cx: &mut Context<Self>,
    ) {
        let kind = self.dialog.as_mut().map(|d| &mut d.kind);
        match (kind, control, event) {
            (Some(Kind::ImportReview { allow, .. }), _, ControlEvent::Toggled(on))
                if control.starts_with("allow:") =>
            {
                let ability = control["allow:".len()..].to_owned();
                allow.retain(|a| *a != ability);
                if *on {
                    allow.push(ability);
                }
            }
            (Some(Kind::ImportReview { keep, .. }), _, ControlEvent::Toggled(on))
                if control.starts_with("keep:") =>
            {
                let key = control["keep:".len()..].to_owned();
                keep.retain(|(k, _)| *k != key);
                keep.push((key, *on));
            }
            (Some(Kind::Bundle { selected, .. }), _, ControlEvent::Toggled(on))
                if control.starts_with("bundle:") =>
            {
                let id = control["bundle:".len()..].to_owned();
                // Macros the selection runs stay in, as Qt disables their boxes.
                if !*on && !selected.contains(&id) {
                    self.dialog_widgets.reset(&format!("files:{control}"));
                    cx.notify();
                    return;
                }
                selected.retain(|s| *s != id);
                if *on {
                    selected.push(id);
                }
                self.ask_bundle_ids(cx);
            }
            _ => return,
        }
        cx.notify();
    }

    pub(crate) fn files_body(
        &mut self,
        body: gpui::Div,
        kind: Kind,
        _width: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |context: &str, s: &str| translate(&locale, context, s).to_owned();
        let text = |s: String| div().w_full().text_size(px(13.0)).child(s);
        let dim = |s: String| {
            div()
                .w_full()
                .text_size(px(12.0))
                .text_color(kit.c("textDim"))
                .child(s)
        };
        let mut w = |key: &str, widget: Widget, shell: &mut Self, cx: &mut Context<Self>| {
            shell.dialog_widget(&format!("files:{key}"), widget, window, cx)
        };
        match kind {
            Kind::ImportReview { keep, allow } => {
                let review = self.state_json["import_review"].clone();
                let list = |key: &str| review[key].as_array().cloned().unwrap_or_default();
                let (names, caps, notes, settings) = (
                    list("macros"),
                    list("capabilities"),
                    list("notes"),
                    list("custom_settings"),
                );
                let many = names.len() > 1;
                let mut column = div().w_full().flex().flex_col().gap(px(10.0));
                if many {
                    let joined = names
                        .iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(", ");
                    let line = count_text(
                        t("MacroFiles", "This bundle has %n macro(s): %1."),
                        names.len() as u64,
                    );
                    column = column.child(text(line.replace("%1", &joined)));
                }
                column = column.child(text(match (caps.is_empty(), many) {
                    (false, true) => t("MacroFiles", "These macros can:"),
                    (false, false) => t("MacroFiles", "This macro can:"),
                    (true, true) => t(
                        "MacroFiles",
                        "These macros only use blocks that stay inside Blockwork, like waits and variables.",
                    ),
                    (true, false) => t(
                        "MacroFiles",
                        "This macro only uses blocks that stay inside Blockwork, like waits and variables.",
                    ),
                }));
                for cap in &caps {
                    let risky = cap["risky"] == true;
                    let kind = cap["kind"].as_str().unwrap_or_default().to_owned();
                    let mut row = div()
                        .w_full()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .text_size(px(13.0))
                        .child(frame::icon(
                            &kit,
                            if risky { "triangle-alert" } else { "check" },
                            16.0,
                            if risky { "warning" } else { "textDim" },
                        ))
                        .child(
                            div()
                                .min_w_0()
                                .text_color(kit.c(if risky { "warning" } else { "text" }))
                                .child(capability_label(&locale, cap)),
                        );
                    if cap["guarded"] == true {
                        row = row.child(w(
                            &format!("allow:{kind}"),
                            Widget::Check {
                                text: t("MacroFiles", "allow without asking"),
                                checked: allow.contains(&kind),
                                enabled: true,
                            },
                            self,
                            cx,
                        ));
                    }
                    column = column.child(row);
                }
                if caps.iter().any(|c| c["risky"] == true) {
                    column = column.child(dim(t(
                        "MacroFiles",
                        "Only import macros that run commands, go online, write files or read secrets from people you trust. You can change permissions later in Macro settings.",
                    )));
                }
                if !notes.is_empty() {
                    column = column.child(text(t(
                        "MacroFiles",
                        "Made with an older Blockwork, so it was updated:",
                    )));
                    for note in notes.iter().filter_map(Value::as_str) {
                        column = column.child(dim(format!("\u{2022} {note}")));
                    }
                }
                if !settings.is_empty() {
                    column = column.child(text(t(
                        "MacroFiles",
                        "It also comes with these settings. Untick any you don't want:",
                    )));
                    for setting in &settings {
                        let key = setting["key"].as_str().unwrap_or_default().to_owned();
                        let checked = keep
                            .iter()
                            .find(|(k, _)| *k == key)
                            .map_or(setting["enabled"] == true, |(_, on)| *on);
                        column = column.child(w(
                            &format!("keep:{key}"),
                            Widget::Check {
                                text: setting_label(&locale, setting),
                                checked,
                                enabled: true,
                            },
                            self,
                            cx,
                        ));
                    }
                }
                body.child(
                    div()
                        .id("import-review")
                        .flex_1()
                        .min_h_0()
                        .list_scroll_y(window, cx)
                        .child(column),
                )
            }
            Kind::Bundle {
                selected, included, ..
            } => {
                let mut column = div().w_full().flex().flex_col().child(dim(t(
                    "MacroFiles",
                    "Macros used by your selection are included automatically.",
                )));
                let library = self
                    .state
                    .as_ref()
                    .map(|s| s.library.clone())
                    .unwrap_or_default();
                for entry in library {
                    let dependency = included.contains(&entry.id) && !selected.contains(&entry.id);
                    // A control's tab stop is set when created.
                    let key = if dependency { "dependency" } else { "bundle" };
                    let check = w(
                        &format!("{key}:{}", entry.id),
                        Widget::Check {
                            text: entry.name,
                            checked: included.contains(&entry.id),
                            enabled: !dependency,
                        },
                        self,
                        cx,
                    );
                    column = column.child(
                        div()
                            .h(px(28.0))
                            .flex()
                            .items_center()
                            .when(dependency, |d| d.opacity(0.6))
                            .child(check),
                    );
                }
                body.child(
                    div()
                        .id("bundle")
                        .flex_1()
                        .min_h_0()
                        .list_scroll_y(window, cx)
                        .child(column),
                )
            }
            Kind::Message { text: message, .. } => body.child(text(message)),
            _ => body,
        }
    }
}

/// Every macro in a library folder, for "Export folder as bundle".
pub fn folder_ids(state: &Value, folder: &str) -> Vec<String> {
    state["library"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|e| e["folder"] == folder)
        .filter_map(|e| e["id"].as_str().map(str::to_owned))
        .collect()
}

#[cfg(test)]
mod tests {

    #[test]
    fn runnable_message_names_the_launcher() {
        let made = json!({"portable": true, "launcher": "run.sh"});
        assert!(runnable_text("en", Some(&made)).starts_with("Open run.sh to run"));
        assert!(runnable_text("en", None).ends_with("installed on this computer."));
    }

    use super::*;
    use crate::dialogs;

    #[test]
    fn changing_bundle_selection_drops_old_dependencies_and_replies() {
        let mut dialog = Kind::Bundle {
            name: "Work".into(),
            selected: vec!["new".into()],
            included: vec!["old".into(), "dependency".into()],
        };
        let mut pending = HashMap::from([
            ("old".into(), Pending::BundleIds),
            ("export".into(), Pending::BundleExported),
        ]);
        assert_eq!(
            bundle_request(&mut dialog, &mut pending),
            Some(json!({"macroIds":["new"]}))
        );
        assert!(!pending.contains_key("old"));
        assert!(pending.contains_key("export"));
        assert!(dialogs::button_enabled(&dialog, 0, ""));
        let Kind::Bundle {
            selected, included, ..
        } = &mut dialog
        else {
            unreachable!()
        };
        assert_eq!(included.as_slice(), ["new"]);
        selected.clear();
        pending.insert("new".into(), Pending::BundleIds);
        assert!(bundle_request(&mut dialog, &mut pending).is_none());
        assert!(!pending.contains_key("new"));
        assert!(matches!(&dialog, Kind::Bundle { included, .. } if included.is_empty()));
        assert!(!dialogs::button_enabled(&dialog, 0, ""));
        assert!(dialogs::button_enabled(&dialog, 1, ""));
    }

    #[test]
    fn bundles_follow_macro_files() {
        assert_eq!(bundle_file("Work: tools"), "Work_ tools.blockwork");
        assert_eq!(bundle_file(""), "macros.blockwork");
        let state = json!({"library": [
            {"id": "a", "folder": "Work"}, {"id": "b", "folder": ""}, {"id": "c", "folder": "Work"}
        ]});
        assert_eq!(folder_ids(&state, "Work"), ["a", "c"]);
        assert_eq!(
            count_text("Exported %n macro(s).".into(), 1),
            "Exported 1 macro."
        );
        assert_eq!(
            count_text("Exported %n macro(s).".into(), 3),
            "Exported 3 macros."
        );
    }

    #[test]
    fn unaccepted_reviews_cancel_the_import() {
        let review = Kind::ImportReview {
            keep: vec![("always_listen".into(), false)],
            allow: vec!["network".into()],
        };
        assert_eq!(
            dialogs::accept(&review, 0, ""),
            Some((
                "confirm_import_macro",
                json!({"keepSettings": {"always_listen": false}, "allow": ["network"]})
            ))
        );
        assert_eq!(dialogs::dismissed(&review, Some(0)), None);
        assert_eq!(
            dialogs::dismissed(&review, None),
            Some(("cancel_import_macro", json!({})))
        );
    }
}
