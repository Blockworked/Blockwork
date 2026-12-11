//! MacroFiles.qml's flows: import with its review, bundles, and the
//! Community macros list (CommunityCatalogDialog.qml, macros only).

use std::path::PathBuf;

use blockstitch_gpui::controls::ControlEvent;
use blockwork_client::i18n::translate;
use gpui::{Context, CursorStyle, FontWeight, PathPromptOptions, Window, div, prelude::*, px};
use serde_json::{Value, json};

use crate::dialogs::{Community, Kind};
use crate::widgets::{Widget, button};
use crate::{Pending, Shell, frame};

/// Where save dialogs start: Documents, or home.
fn documents() -> PathBuf {
    let home = std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default();
    let documents = home.join("Documents");
    if documents.is_dir() { documents } else { home }
}

/// MacroFiles.capabilityLabel.
fn capability_label(locale: &str, cap: &Value) -> String {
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
        let Some(Kind::Bundle { selected, .. }) = self.dialog.as_ref().map(|d| &d.kind) else {
            return;
        };
        if selected.is_empty() {
            return;
        }
        let args = json!({"macroIds": selected});
        let key = self.send("bundle_macro_ids", args, None, cx);
        self.pending.insert(key, Pending::BundleIds);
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

    pub(crate) fn open_community(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.library = None;
        self.open_dialog(Kind::Community(Community::default()), window, cx);
        self.community_list(1, cx);
    }

    fn community(&mut self) -> Option<&mut Community> {
        match self.dialog.as_mut().map(|d| &mut d.kind) {
            Some(Kind::Community(c)) => Some(c),
            _ => None,
        }
    }

    fn community_list(&mut self, page: u64, cx: &mut Context<Self>) {
        let Some(c) = self.community() else {
            return;
        };
        *c = Community {
            search: c.search.clone(),
            page,
            busy: true,
            ..Default::default()
        };
        let args = json!({"query": c.search, "page": page});
        let key = self.send("community_macros", args, None, cx);
        self.pending.insert(key, Pending::CommunityList);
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
            Pending::CommunityList | Pending::CommunityReview => {
                let review = matches!(pending, Pending::CommunityReview);
                let Some(c) = self.community() else {
                    return true;
                };
                c.busy = false;
                match (error, data) {
                    (Some(error), _) => c.error = error,
                    (None, _) if review => {}
                    (None, Some(data)) => {
                        c.items = data["items"].as_array().cloned().unwrap_or_default();
                        c.next_page = data["next_page"].as_u64().unwrap_or(0);
                        c.loaded = true;
                    }
                    (None, None) => {}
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
            (Some(Kind::Community(_)), "search", ControlEvent::Accepted)
            | (Some(Kind::Community(_)), "search_button", ControlEvent::Clicked) => {
                let text = self
                    .dialog_widgets
                    .text("files:search", cx)
                    .unwrap_or_default();
                if let Some(c) = self.community() {
                    c.search = text.trim().to_owned();
                }
                self.community_list(1, cx);
            }
            (Some(Kind::Community(c)), "back", ControlEvent::Clicked) => {
                c.selected = None;
                c.busy = false;
                c.error.clear();
            }
            (Some(Kind::Community(c)), "previous", ControlEvent::Clicked) => {
                let page = c.page.saturating_sub(1).max(1);
                self.community_list(page, cx);
            }
            (Some(Kind::Community(c)), "next", ControlEvent::Clicked) => {
                let page = c.next_page;
                self.community_list(page, cx);
            }
            (Some(Kind::Community(c)), "review", ControlEvent::Clicked) => {
                let Some(release) = c.selected.clone() else {
                    return;
                };
                c.busy = true;
                c.error.clear();
                let key = self.send(
                    "community_macro_review",
                    json!({"release": release}),
                    None,
                    cx,
                );
                self.pending.insert(key, Pending::CommunityReview);
            }
            _ => return,
        }
        cx.notify();
    }

    pub(crate) fn files_body(
        &mut self,
        body: gpui::Div,
        kind: Kind,
        width: f64,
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
                        .overflow_y_scroll()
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
                    let check = w(
                        &format!("bundle:{}", entry.id),
                        Widget::Check {
                            text: entry.name.clone(),
                            checked: included.contains(&entry.id),
                        },
                        self,
                        cx,
                    );
                    column = column.child(
                        div()
                            .h(px(28.0))
                            .flex()
                            .items_center()
                            .when(dependency, |d| d.opacity(0.6).occlude())
                            .child(check),
                    );
                }
                body.child(
                    div()
                        .id("bundle")
                        .flex_1()
                        .min_h_0()
                        .overflow_y_scroll()
                        .child(column),
                )
            }
            Kind::Message { text: message, .. } => body.child(text(message)),
            Kind::Community(c) => self.community_body(body, c, width, window, cx),
            _ => body,
        }
    }

    fn community_body(
        &mut self,
        body: gpui::Div,
        c: Community,
        width: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |s: &str| translate(&locale, "CommunityCatalogDialog", s).to_owned();
        let mut w = |key: &str, widget: Widget, shell: &mut Self, cx: &mut Context<Self>| {
            shell.dialog_widget(&format!("files:{key}"), widget, window, cx)
        };
        let byline = |item: &Value| {
            t("By %1, version %2")
                .replacen(
                    "%1",
                    item["publisher"]["name"].as_str().unwrap_or_default(),
                    1,
                )
                .replacen("%2", item["version"].as_str().unwrap_or_default(), 1)
        };
        let top = if c.selected.is_some() {
            let back = w(
                "back",
                Widget::Button(button(t("All macros")).icon("arrow-left")),
                self,
                cx,
            );
            div().flex().child(back)
        } else {
            let search_w = width - 110.0;
            let field = w(
                "search",
                Widget::Field {
                    text: c.search.clone(),
                    placeholder: t("Search macros"),
                    width: search_w,
                },
                self,
                cx,
            );
            let go = w(
                "search_button",
                Widget::Button(button(t("Search")).icon("search")),
                self,
                cx,
            );
            div().flex().gap(px(8.0)).child(field).child(go)
        };
        let mut list = div().w_full().flex().flex_col().gap(px(8.0));
        if c.busy || !c.error.is_empty() {
            list = list.child(
                div()
                    .text_size(px(13.0))
                    .text_color(kit.c(if c.error.is_empty() {
                        "textDim"
                    } else {
                        "danger"
                    }))
                    .child(if c.error.is_empty() {
                        t("Loading...")
                    } else {
                        c.error.clone()
                    }),
            );
        }
        match &c.selected {
            None => {
                if c.loaded && c.items.is_empty() {
                    let empty = if c.search.is_empty() {
                        t("No macros have been shared yet.")
                    } else {
                        t("Nothing matches \"%1\".").replace("%1", &c.search)
                    };
                    list = list.child(
                        div()
                            .pt(px(24.0))
                            .flex()
                            .justify_center()
                            .text_size(px(13.0))
                            .text_color(kit.c("textDim"))
                            .child(empty),
                    );
                }
                for (i, item) in c.items.iter().enumerate() {
                    let meta = &item["metadata"];
                    let description = meta["description"].as_str().unwrap_or_default();
                    let picked = item.clone();
                    list = list.child(
                        div()
                            .id(("community", i))
                            .p(px(12.0))
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .rounded(px(8.0))
                            .border_1()
                            .border_color(kit.c("borderSoft"))
                            .bg(kit.c("panelRaised"))
                            .hover(|s| s.bg(kit.c("hover")))
                            .cursor(CursorStyle::PointingHand)
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_col()
                                    .gap(px(3.0))
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(14.0))
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .child(
                                                meta["name"]
                                                    .as_str()
                                                    .unwrap_or_default()
                                                    .to_owned(),
                                            ),
                                    )
                                    .child(
                                        div()
                                            .truncate()
                                            .text_size(px(12.0))
                                            .text_color(kit.c("textDim"))
                                            .child(byline(item)),
                                    )
                                    .when(!description.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .text_size(px(13.0))
                                                .line_clamp(2)
                                                .child(description.to_owned()),
                                        )
                                    }),
                            )
                            .child(frame::icon(&kit, "chevron-right", 16.0, "textDim"))
                            .on_click(cx.listener(move |shell, _, _, cx| {
                                if let Some(c) = shell.community() {
                                    c.selected = Some(picked.clone());
                                }
                                cx.notify();
                            })),
                    );
                }
            }
            Some(item) => {
                let meta = &item["metadata"];
                list = list
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(meta["name"].as_str().unwrap_or_default().to_owned()),
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .text_color(kit.c("textDim"))
                            .child(byline(item)),
                    )
                    .child(
                        div()
                            .text_size(px(13.0))
                            .child(meta["description"].as_str().unwrap_or_default().to_owned()),
                    );
                if let Some(sha) = item["sha256"].as_str() {
                    list = list.child(
                        div()
                            .text_size(px(11.0))
                            .text_color(kit.c("textDim"))
                            .child(t("SHA-256 %1").replace("%1", sha)),
                    );
                }
            }
        }
        let mut pager = div().flex().items_center().gap(px(8.0));
        if c.selected.is_none() && c.page > 1 {
            pager = pager.child(w(
                "previous",
                Widget::Button(button(t("Previous")).icon("chevron-left").enabled(!c.busy)),
                self,
                cx,
            ));
        }
        pager = pager.child(div().flex_1());
        if c.selected.is_none() && c.next_page > 0 {
            pager = pager.child(w(
                "next",
                Widget::Button(button(t("Next")).enabled(!c.busy)),
                self,
                cx,
            ));
        }
        if c.selected.is_some() {
            pager = pager.child(w(
                "review",
                Widget::Button(
                    button(t("Review import"))
                        .icon("download")
                        .primary(true)
                        .enabled(!c.busy),
                ),
                self,
                cx,
            ));
        }
        body.gap(px(10.0))
            .child(top)
            .child(
                div()
                    .id(("community-list", usize::from(c.selected.is_some())))
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .child(list),
            )
            .child(pager)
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
    use super::*;
    use crate::dialogs;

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
