//! AppSelectorDialog.qml: a searchable grid of installed apps, for the Open
//! app and Close app blocks and app name slots.

use std::sync::Arc;

use blockstitch_gpui::controls::ControlEvent;
use blockstitch_view::controls::Control;
use blockwork_client::i18n::translate;
use gpui::{Context, CursorStyle, Image, ImageFormat, Window, div, img, prelude::*, px};
use serde_json::{Value, json};

use crate::Shell;
use crate::block_dialogs::{BlockDialog, label};
use crate::data_dialogs::{BUTTON, FIELD};
use crate::dialog_controls::{button, field};

const COLUMNS: usize = 4;
const TILE: f64 = 104.0;
const GAP: f64 = 8.0;

/// Where a picked app goes.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// An Open app or Close app block: its command, name and icon.
    Block {
        strand: String,
        path: Value,
        id: String,
    },
    /// A value slot naming an app by what its windows report ("window") or
    /// its running program ("process"). The canvas has no pick event for slots yet.
    #[allow(dead_code)]
    Slot { location: Value, kind: String },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Selector {
    pub target: Target,
    /// "Choose an App to Close" for a Close app block.
    pub closing: bool,
    /// Offers the search text itself, for slots that match part of a name.
    pub allow_typed: bool,
    pub query: String,
    pub apps: Vec<Value>,
    pub loading: bool,
    pub error: String,
    pub timed_out: bool,
}

impl Selector {
    pub fn new(target: Target, closing: bool) -> Self {
        let allow_typed = matches!(target, Target::Slot { .. });
        Selector {
            target,
            closing,
            allow_typed,
            query: String::new(),
            apps: vec![],
            loading: true,
            error: String::new(),
            timed_out: false,
        }
    }

    pub fn title(&self) -> &'static str {
        if self.closing {
            "Choose an App to Close"
        } else {
            "Choose an App"
        }
    }

    /// The apps whose name, window or process contains the search text.
    pub fn filtered(&self) -> Vec<&Value> {
        let q = self.query.trim().to_lowercase();
        self.apps
            .iter()
            .filter(|a| {
                q.is_empty()
                    || ["name", "window", "process"].iter().any(|k| {
                        a[*k]
                            .as_str()
                            .unwrap_or_default()
                            .to_lowercase()
                            .contains(&q)
                    })
            })
            .collect()
    }

    /// `applyPickedApp`: what choosing `app` sends, given the block as it is now.
    /// A typed name (`{typed}`) only fills a slot.
    pub fn apply(&self, app: &Value, current: Option<&Value>) -> Option<(&'static str, Value)> {
        match &self.target {
            Target::Slot { location, kind } => {
                let text = app["typed"].as_str().map(str::to_owned).unwrap_or_else(|| {
                    // An older background service sends no window or process names.
                    [kind.as_str(), "name"]
                        .iter()
                        .find_map(|k| app[*k].as_str().filter(|s| !s.is_empty()))
                        .unwrap_or_default()
                        .to_owned()
                });
                Some((
                    "put_value",
                    json!({"location": location, "value": {"kind": "Text", "value": text}}),
                ))
            }
            Target::Block { strand, path, .. } => {
                if !app["typed"].is_null() {
                    return None;
                }
                let mut updated = current?.clone();
                updated["command"] = app["command"].clone();
                updated["name"] = app["name"].clone();
                updated["icon"] = match app["icon"].as_str().filter(|s| !s.is_empty()) {
                    Some(icon) => icon.into(),
                    None => {
                        let command = app["command"].as_str().unwrap_or_default();
                        let native = blockwork_client::native_icon::app_icon(command, 64);
                        if native.is_empty() {
                            Value::Null
                        } else {
                            native.into()
                        }
                    }
                };
                Some((
                    "edit_instruction",
                    json!({"strandId": strand, "path": path, "instruction": updated}),
                ))
            }
        }
    }
}

/// Decodes standard base64, as `data:` URIs carry it.
pub fn base64(text: &str) -> Option<Vec<u8>> {
    let value = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' | b'-' => Some(62),
        b'/' | b'_' => Some(63),
        _ => None,
    };
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for c in text
        .bytes()
        .filter(|c| !c.is_ascii_whitespace() && *c != b'=')
    {
        acc = (acc << 6) | u32::from(value(c)?);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// A `data:` URI's image, for GPUI to paint.
pub fn data_image(uri: &str) -> Option<Arc<Image>> {
    let (head, data) = uri.strip_prefix("data:")?.split_once(',')?;
    let format = match head.split(';').next()? {
        "image/png" => ImageFormat::Png,
        "image/svg+xml" => ImageFormat::Svg,
        "image/jpeg" => ImageFormat::Jpeg,
        "image/gif" => ImageFormat::Gif,
        "image/webp" => ImageFormat::Webp,
        "image/bmp" => ImageFormat::Bmp,
        _ => return None,
    };
    let bytes = if head.ends_with(";base64") {
        base64(data)?
    } else {
        data.as_bytes().to_vec()
    };
    Some(Arc::new(Image::from_bytes(format, bytes)))
}

/// The installed apps a preview shows instead of the daemon's
/// (`BLOCKWORK_GPUI_APPS`, a JSON list like `list_installed_apps` returns).
pub fn fixture() -> Option<Vec<Value>> {
    let path = std::env::var_os("BLOCKWORK_GPUI_APPS")?;
    serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()
}

impl Shell {
    fn selector_mut(&mut self) -> Option<&mut Selector> {
        match self.block_dialog_mut()? {
            BlockDialog::Apps(s) => Some(s),
            _ => None,
        }
    }

    /// `refreshApps`: asks the daemon for the installed apps, giving up after 15 s.
    pub(crate) fn refresh_apps(&mut self, cx: &mut Context<Self>) {
        if let Some(apps) = fixture() {
            if let Some(s) = self.selector_mut() {
                s.apps = apps;
                s.loading = false;
            }
            return;
        }
        if let Some(s) = self.selector_mut() {
            s.loading = true;
            s.timed_out = false;
            s.error.clear();
        }
        self.block_call(
            "list_installed_apps",
            json!({}),
            crate::block_dialogs::Wait::Apps,
            cx,
        );
        self.block.apps_generation += 1;
        let generation = self.block.apps_generation;
        cx.spawn(async move |shell, cx| {
            cx.background_executor()
                .timer(std::time::Duration::from_secs(15))
                .await;
            let _ = shell.update(cx, |shell, cx| {
                if shell.block.apps_generation == generation
                    && let Some(s) = shell.selector_mut()
                    && s.loading
                {
                    s.timed_out = true;
                    cx.notify();
                }
            });
        })
        .detach();
    }

    pub(crate) fn apps_reply(&mut self, data: Option<Value>, error: Option<String>) {
        if let Some(s) = self.selector_mut() {
            s.loading = false;
            match error {
                Some(error) => s.error = error,
                None => s.apps = data.and_then(|d| d.as_array().cloned()).unwrap_or_default(),
            }
        }
    }

    pub(crate) fn choose_app(&mut self, app: Value, cx: &mut Context<Self>) {
        let Some(s) = self.selector_mut().cloned() else {
            return;
        };
        let current = match &s.target {
            Target::Block { id, .. } => {
                crate::editor::find_instruction(&self.record["strands"], id).cloned()
            }
            Target::Slot { .. } => None,
        };
        self.close_dialog(cx);
        if let Some((command, args)) = s.apply(&app, current.as_ref()) {
            self.request(command, args, cx);
        }
    }

    pub(crate) fn apps_control(
        &mut self,
        control: &str,
        event: &ControlEvent,
        cx: &mut Context<Self>,
    ) {
        match (control, event) {
            ("search", ControlEvent::Edited(text)) => {
                if let Some(s) = self.selector_mut() {
                    s.query = text.clone();
                }
                cx.notify();
            }
            ("typed", ControlEvent::Clicked) => {
                let typed = self
                    .selector_mut()
                    .map(|s| s.query.trim().to_owned())
                    .unwrap_or_default();
                self.choose_app(json!({"typed": typed}), cx);
            }
            ("retry", ControlEvent::Clicked) => self.refresh_apps(cx),
            ("cancel", ControlEvent::Clicked) => self.close_dialog(cx),
            _ => {}
        }
    }

    pub(crate) fn apps_body(
        &mut self,
        s: Selector,
        width: f64,
        height: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |s: &str| translate(&locale, "AppSelectorDialog", s).to_owned();
        let search = self.block_control_widget(
            "bd:apps:search",
            Control::Field(field("", t("Search apps..."))),
            Some((width, FIELD)),
            window,
            cx,
        );
        let filtered = s.filtered();
        let mut column = div()
            .h(px(height as f32))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(search);
        if s.loading {
            column = column.child(label(
                &kit,
                t("Loading installed apps..."),
                13.0,
                400,
                "textDim",
            ));
        }
        if !s.loading && !s.error.is_empty() {
            column = column.child(label(&kit, s.error.clone(), 12.0, 400, "danger"));
        }
        if s.timed_out && s.loading {
            column = column.child(label(
                &kit,
                t("Taking longer than expected - the background service may be busy. Check the console for [blockwork-qt] lines, then retry."),
                12.0,
                400,
                "warning",
            ));
        }
        if !s.loading && s.error.is_empty() && filtered.is_empty() {
            column = column.child(label(&kit, t("No apps found."), 13.0, 400, "textDim"));
        }
        let tile_w = ((width - (COLUMNS - 1) as f64 * GAP) / COLUMNS as f64).max(1.0);
        let mut grid = div()
            .w(px(width as f32))
            .flex()
            .flex_wrap()
            .gap(px(GAP as f32));
        for (i, app) in filtered.into_iter().enumerate() {
            let icon = app["icon"]
                .as_str()
                .filter(|s| !s.is_empty())
                .and_then(|uri| {
                    self.block
                        .icons
                        .entry(uri.to_owned())
                        .or_insert_with(|| data_image(uri))
                        .clone()
                });
            let picture = match icon {
                Some(image) => img(image).size(px(32.0)).flex_none().into_any_element(),
                None => crate::frame::icon(&kit, "app-window", 28.0, "textDim"),
            };
            let chosen = app.clone();
            grid = grid.child(
                div()
                    .id(("app", i))
                    .w(px(tile_w as f32))
                    .h(px(TILE as f32))
                    .rounded(px(6.0))
                    .border_1()
                    .bg(kit.c("panelRaised"))
                    .border_color(kit.c("border"))
                    .hover(|h| h.bg(kit.c("hover")).border_color(kit.c("accent")))
                    .cursor(CursorStyle::PointingHand)
                    .flex()
                    .flex_col()
                    .items_center()
                    .justify_center()
                    .gap(px(6.0))
                    .px(px(8.0))
                    .child(picture)
                    .child(div().w_full().text_center().line_clamp(2).child(label(
                        &kit,
                        app["name"].as_str().unwrap_or_default().to_owned(),
                        12.0,
                        400,
                        "text",
                    )))
                    .on_click(
                        cx.listener(move |shell, _, _, cx| shell.choose_app(chosen.clone(), cx)),
                    ),
            );
        }
        column = column.child(
            div()
                .id("apps")
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .child(grid),
        );
        let mut row = div()
            .h(px(BUTTON as f32))
            .flex()
            .items_center()
            .gap(px(5.0));
        if s.allow_typed && !s.query.trim().is_empty() {
            let typed = t("Use \u{201c}%1\u{201d}").replace("%1", s.query.trim());
            row = row.child(self.block_control_widget(
                "bd:apps:typed",
                Control::Button(button(typed, "")),
                None,
                window,
                cx,
            ));
        }
        row = row.child(div().flex_1());
        if s.timed_out || !s.error.is_empty() {
            row = row.child(self.block_control_widget(
                "bd:apps:retry",
                Control::Button(button(t("Retry"), "")),
                None,
                window,
                cx,
            ));
        }
        row = row.child(self.block_control_widget(
            "bd:apps:cancel",
            Control::Button(button(t("Cancel"), "")),
            None,
            window,
            cx,
        ));
        column.child(row)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn apps() -> Vec<Value> {
        vec![
            json!({"name": "Code", "command": "code", "icon": null, "window": "Code", "process": "code"}),
            json!({"name": "Firefox", "command": "firefox", "icon": "data:image/png;base64,AA==", "window": "Mozilla Firefox", "process": "firefox-bin"}),
        ]
    }

    #[test]
    fn search_matches_names_windows_and_processes() {
        let mut s = Selector::new(
            Target::Slot {
                location: json!({}),
                kind: "window".into(),
            },
            false,
        );
        s.apps = apps();
        assert!(s.allow_typed);
        s.query = "mozilla".into();
        assert_eq!(s.filtered().len(), 1);
        s.query = " BIN ".into();
        assert_eq!(s.filtered()[0]["name"], "Firefox");
        s.query.clear();
        assert_eq!(s.filtered().len(), 2);
    }

    #[test]
    fn picking_sends_the_qml_commands() {
        let slot = Selector::new(
            Target::Slot {
                location: json!({"strand_id": "s"}),
                kind: "process".into(),
            },
            false,
        );
        let (command, args) = slot.apply(&apps()[1], None).unwrap();
        assert_eq!(command, "put_value");
        assert_eq!(
            args["value"],
            json!({"kind": "Text", "value": "firefox-bin"})
        );
        let (_, args) = slot.apply(&json!({"typed": "fire"}), None).unwrap();
        assert_eq!(args["value"]["value"], "fire");
        let block = Selector::new(
            Target::Block {
                strand: "main".into(),
                path: json!([{"index": 1}]),
                id: "open".into(),
            },
            true,
        );
        assert_eq!(block.title(), "Choose an App to Close");
        let current = json!({"id": "open", "type": "CloseApp", "command": "", "name": ""});
        let (command, args) = block.apply(&apps()[1], Some(&current)).unwrap();
        assert_eq!(command, "edit_instruction");
        assert_eq!(args["instruction"]["command"], "firefox");
        assert_eq!(args["instruction"]["icon"], "data:image/png;base64,AA==");
        assert!(
            block
                .apply(&json!({"typed": "x"}), Some(&current))
                .is_none()
        );
        assert!(block.apply(&apps()[0], None).is_none());
    }

    #[test]
    fn base64_decodes_data_uris() {
        assert_eq!(base64("aGVsbG8=").unwrap(), b"hello");
        assert_eq!(base64("aGk").unwrap(), b"hi");
        assert!(base64("a*b").is_none());
        assert!(data_image("data:image/png;base64,iVBORw0KGgo=").is_some());
        assert!(data_image("file:///x.png").is_none());
    }
}
