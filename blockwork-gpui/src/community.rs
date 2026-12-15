//! CommunityCatalogDialog.qml: browses Community macros (imported through
//! the import review) or detection models, with version picking.

use blockstitch_gpui::controls::ControlEvent;
use blockstitch_gpui::list_scroll::ListScroll;
use blockstitch_view::controls::Control;
use gpui::{AnyElement, Context, CursorStyle, FontWeight, Window, div, prelude::*, px, relative};
use serde_json::{Value, json};

use crate::device_pickers::BlockAt;
use crate::page_controls::{button, combo, field};
use crate::pages::{Page, Ui as PageUi, Wait as PageWait, tr};
use crate::{Shell, frame};

/// A reply the page waits for, by request serial.
pub enum Reply {
    List(u64),
    Detail(u64),
    Version(u64),
    Act(u64),
}

#[derive(Debug, Default)]
pub struct State {
    /// Detection models instead of macros.
    pub models: bool,
    pub items: Vec<Value>,
    pub selected: Option<Value>,
    pub versions: Vec<String>,
    pub error: String,
    pub busy: bool,
    pub downloading: bool,
    serial: u64,
    pub page: u64,
    pub next_page: u64,
    pub search: String,
    pub loaded: bool,
    /// The detect block an installed model goes into.
    pub use_model: Option<BlockAt>,
}

/// Kept in `Pages`.
pub type Ui = State;

/// Kept in `Pages::waits`.
pub type Wait = Reply;

/// `blockLabel`: a preview block's words.
pub fn block_label(locale: &str, block: &Value) -> String {
    let t = |s| tr(locale, "CommunityCatalogDialog", s);
    match block["kind"].as_str().unwrap_or_default() {
        "when_ran" => t("WHEN RUN"),
        "wait" => t("Wait %1 ms").replace("%1", &plain(&block["milliseconds"])),
        "log" => t("Log %1").replace("%1", &plain(&block["message"])),
        _ => String::new(),
    }
}

fn plain(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => match n.as_f64() {
            Some(f) if f.fract() == 0.0 => format!("{}", f as i64),
            _ => n.to_string(),
        },
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// `size`: a download's size in KB or MB.
pub fn size_text(locale: &str, bytes: u64) -> String {
    let t = |s| tr(locale, "CommunityCatalogDialog", s);
    if bytes >= 1024 * 1024 {
        t("%1 MB").replace("%1", &format!("{:.1}", bytes as f64 / (1024.0 * 1024.0)))
    } else {
        t("%1 KB").replace(
            "%1",
            &((bytes as f64 / 1024.0).round() as u64).max(1).to_string(),
        )
    }
}

fn byline(locale: &str, item: &Value) -> String {
    tr(locale, "CommunityCatalogDialog", "By %1, version %2")
        .replacen(
            "%1",
            item["publisher"]["name"].as_str().unwrap_or_default(),
            1,
        )
        .replacen("%2", item["version"].as_str().unwrap_or_default(), 1)
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .into_iter()
        .flatten()
        .filter_map(|s| s.as_str().map(str::to_owned))
        .collect()
}

impl State {
    fn base(&self) -> &'static str {
        if self.models {
            "community_model"
        } else {
            "community_macro"
        }
    }
}

impl Shell {
    /// `browseCommunity`: the Community macros page.
    pub(crate) fn open_community(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.library = None;
        if self.page_is_open(&Page::Community) {
            self.close_page(&Page::Community, cx);
        }
        self.pages.community = State::default();
        self.push_page(Page::Community, window, cx);
        self.community_list(1, cx);
    }

    /// DetectionModelDialog's Browse Community models: installing one uses it.
    pub(crate) fn open_community_models(
        &mut self,
        block: BlockAt,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.library = None;
        if self.page_is_open(&Page::Community) {
            self.close_page(&Page::Community, cx);
        }
        self.pages.community = State {
            models: true,
            use_model: Some(block),
            ..State::default()
        };
        self.push_page(Page::Community, window, cx);
        self.community_list(1, cx);
    }

    pub(crate) fn community_title(&self) -> String {
        let t = |s| tr(self.locale(), "CommunityCatalogDialog", s);
        if self.pages.community.models {
            t("Community models")
        } else {
            t("Community macros")
        }
    }

    /// The column: top row, status, the scroll view and the pager.
    pub(crate) fn community_height(&self, wh: f64) -> f64 {
        let c = &self.pages.community;
        let status = c.busy || !c.error.is_empty();
        let pager =
            (c.selected.is_none() && (c.page > 1 || c.next_page > 0)) || c.selected.is_some();
        let mut h = 38.0 + 10.0 + scroll_height(wh) + 10.0;
        if status {
            h += 18.0 + 10.0;
        }
        if pager {
            h += 38.0;
        }
        h
    }

    pub(crate) fn community_closed(&mut self) {
        let c = &mut self.pages.community;
        c.serial += 1;
        c.busy = false;
        c.downloading = false;
    }

    /// `request`: a newer request makes older replies stale.
    fn community_request(
        &mut self,
        command: String,
        args: Value,
        make: fn(u64) -> Reply,
        cx: &mut Context<Self>,
    ) {
        let c = &mut self.pages.community;
        c.serial += 1;
        c.error.clear();
        c.busy = true;
        let serial = c.serial;
        self.page_call(&command, args, PageWait::Community(make(serial)), cx);
    }

    fn community_list(&mut self, page: u64, cx: &mut Context<Self>) {
        let c = &mut self.pages.community;
        c.selected = None;
        c.versions.clear();
        c.items.clear();
        c.next_page = 0;
        c.page = page;
        c.loaded = false;
        let command = format!("{}s", c.base());
        let args = json!({"query": c.search, "page": page});
        self.community_request(command, args, Reply::List, cx);
    }

    fn community_preview(&mut self, item: Value, cx: &mut Context<Self>) {
        let c = &mut self.pages.community;
        c.versions = item["version"]
            .as_str()
            .map(str::to_owned)
            .into_iter()
            .collect();
        let command = format!("{}_detail", c.base());
        let args = json!({"slug": item["slug"]});
        c.selected = Some(item);
        self.community_request(command, args, Reply::Detail, cx);
    }

    /// `pickVersion`: the listing of another release.
    fn community_pick_version(&mut self, version: String, cx: &mut Context<Self>) {
        let c = &self.pages.community;
        let Some(selected) = &c.selected else { return };
        if selected["version"] == version.as_str() {
            return;
        }
        let command = format!("{}_version", c.base());
        let args = json!({"slug": selected["slug"], "version": version});
        self.community_request(command, args, Reply::Version, cx);
    }

    fn community_act(&mut self, cx: &mut Context<Self>) {
        let c = &mut self.pages.community;
        let Some(release) = c.selected.clone() else {
            return;
        };
        c.downloading = true;
        let command = if c.models {
            "community_model_install"
        } else {
            "community_macro_review"
        };
        self.community_request(command.into(), json!({"release": release}), Reply::Act, cx);
    }

    pub(crate) fn community_reply(
        &mut self,
        reply: Reply,
        data: Option<Value>,
        error: Option<String>,
        cx: &mut Context<Self>,
    ) {
        let c = &mut self.pages.community;
        let serial = match reply {
            Reply::List(s) | Reply::Detail(s) | Reply::Version(s) | Reply::Act(s) => s,
        };
        if serial != c.serial {
            return;
        }
        c.busy = false;
        if let Some(error) = error {
            // The site's "doesn't offer this yet" answer shows here too.
            c.downloading = false;
            c.error = error;
            return;
        }
        let data = data.unwrap_or_default();
        match reply {
            Reply::List(_) => {
                c.items = data["items"].as_array().cloned().unwrap_or_default();
                c.next_page = data["next_page"].as_u64().unwrap_or(0);
                c.loaded = true;
            }
            Reply::Detail(_) => c.versions = strings(&data["versions"]),
            Reply::Version(_) => c.selected = Some(data),
            Reply::Act(_) => {
                c.downloading = false;
                let target = c.use_model.take().filter(|_| c.models);
                self.close_page(&Page::Community, cx);
                if let (Some(at), Some(id)) = (target, data.as_str())
                    && let Some(current) =
                        crate::editor::find_instruction(&self.record["strands"], &at.id)
                {
                    let (command, args) = crate::device_pickers::set_detector(&at, current, id, "");
                    self.request(command, args, cx);
                }
            }
        }
    }

    pub(crate) fn community_control(
        &mut self,
        id: u64,
        key: &str,
        event: &ControlEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match (key, event) {
            ("search", ControlEvent::Accepted) | ("search_button", ControlEvent::Clicked) => {
                let text = self.page_text(id, "search", cx);
                self.pages.community.search = text.trim().to_owned();
                self.community_list(1, cx);
            }
            ("back", ControlEvent::Clicked) => {
                let c = &mut self.pages.community;
                c.serial += 1;
                c.selected = None;
                c.busy = false;
                c.error.clear();
            }
            ("previous", ControlEvent::Clicked) => {
                let page = self.pages.community.page.saturating_sub(1).max(1);
                self.community_list(page, cx);
            }
            ("next", ControlEvent::Clicked) => {
                let page = self.pages.community.next_page;
                self.community_list(page, cx);
            }
            ("version", ControlEvent::Selected(i)) => {
                if let Some(v) = self.pages.community.versions.get(*i).cloned() {
                    self.community_pick_version(v, cx);
                }
            }
            ("act", ControlEvent::Clicked) => self.community_act(cx),
            _ => {}
        }
    }

    pub(crate) fn community_body(
        &mut self,
        ui: &mut PageUi,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |s: &str| tr(&locale, "CommunityCatalogDialog", s);
        let models = self.pages.community.models;
        let c = &self.pages.community;
        let (selected, items, versions) = (c.selected.clone(), c.items.clone(), c.versions.clone());
        let (busy, downloading, error) = (c.busy, c.downloading, c.error.clone());
        let (page, next_page, loaded, search) = (c.page, c.next_page, c.loaded, c.search.clone());
        let body = |text: String, size: f32| {
            div()
                .w_full()
                .text_size(px(size))
                .text_color(kit.c("textDim"))
                .child(text)
        };
        let title = |text: String| {
            div()
                .pt(px(6.0))
                .text_size(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(text)
        };

        let top = if selected.is_some() {
            let back = ui.control(
                "back",
                Control::Button(
                    button(
                        t(if models { "All models" } else { "All macros" }),
                        "arrow-left",
                    )
                    .enabled_if(!downloading),
                ),
                (None, None),
                window,
                cx,
            );
            div().h(px(38.0)).flex().items_center().child(back)
        } else {
            let go = ui.control(
                "search_button",
                Control::Button(button(t("Search"), "search")),
                (None, None),
                window,
                cx,
            );
            let go_w = self
                .kit
                .painter()
                .implicit_size(&Control::Button(button(t("Search"), "search")))
                .0;
            let placeholder = t(if models {
                "Search models and what they find"
            } else {
                "Search macros"
            });
            let query = ui.control(
                "search",
                Control::Field(field(search.clone(), placeholder)),
                (Some(ui.width - go_w - 8.0), None),
                window,
                cx,
            );
            div()
                .h(px(38.0))
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(query)
                .child(go)
        };

        let mut list = div().w_full().flex().flex_col().gap(px(8.0));
        match &selected {
            None => {
                if loaded && items.is_empty() {
                    let empty = if !search.is_empty() {
                        t("Nothing matches \"%1\".").replace("%1", &search)
                    } else if models {
                        t("No models have been shared yet.")
                    } else {
                        t("No macros have been shared yet.")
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
                for (i, item) in items.iter().enumerate() {
                    let meta = &item["metadata"];
                    let line = if models {
                        t("%1. Finds %2, %3")
                            .replacen("%1", &byline(&locale, item), 1)
                            .replacen("%2", &strings(&meta["labels"]).join(", "), 1)
                            .replacen(
                                "%3",
                                &size_text(&locale, item["byte_length"].as_u64().unwrap_or(0)),
                                1,
                            )
                    } else {
                        byline(&locale, item)
                    };
                    let description = meta["description"].as_str().unwrap_or_default().to_owned();
                    let picked = item.clone();
                    list = list.child(
                        div()
                            .id(("community-item", i))
                            .w_full()
                            // The border sits inside the 12 px margin.
                            .p(px(11.0))
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .rounded(px(6.0))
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
                                    .child(body(line, 12.0).truncate())
                                    .when(!description.is_empty(), |d| {
                                        d.child(
                                            div()
                                                .text_size(px(13.0))
                                                .line_clamp(2)
                                                .child(description),
                                        )
                                    }),
                            )
                            .child(frame::icon(&kit, "chevron-right", 16.0, "textDim"))
                            .on_click(cx.listener(move |shell, _, _, cx| {
                                shell.community_preview(picked.clone(), cx);
                                cx.notify();
                            })),
                    );
                }
            }
            Some(item) => {
                let meta = &item["metadata"];
                let version = item["version"].as_str().unwrap_or_default();
                let current = versions.iter().position(|v| v == version).unwrap_or(0);
                let picker = ui.control(
                    "version",
                    combo(versions.clone(), current, !busy && versions.len() > 1),
                    (Some(120.0), None),
                    window,
                    cx,
                );
                list = list
                    .gap(px(6.0))
                    .child(
                        div()
                            .text_size(px(18.0))
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(meta["name"].as_str().unwrap_or_default().to_owned()),
                    )
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(
                                body(
                                    t("By %1").replace(
                                        "%1",
                                        item["publisher"]["name"].as_str().unwrap_or_default(),
                                    ),
                                    13.0,
                                )
                                .flex_1(),
                            )
                            .child(body(t("Version"), 13.0).w_auto())
                            .child(picker),
                    );
                let description = meta["description"].as_str().unwrap_or_default();
                if !description.is_empty() {
                    list = list.child(div().text_size(px(13.0)).child(description.to_owned()));
                }
                if models {
                    list = list
                        .child(title(t("What it finds")))
                        .child(
                            div()
                                .text_size(px(13.0))
                                .child(strings(&meta["labels"]).join(", ")),
                        )
                        .child(title(t("Details")))
                        .child(body(
                            t("%1 px input, %2 download. Installs as \"%3\" in Blockwork's models folder.")
                                .replacen("%1", &plain(&meta["input_size"]), 1)
                                .replacen("%2", &size_text(&locale, item["byte_length"].as_u64().unwrap_or(0)), 1)
                                .replacen("%3", item["slug"].as_str().unwrap_or_default(), 1),
                            13.0,
                        ));
                } else {
                    list = list
                        .child(title(t("Trigger")))
                        .child(body(t("Runs when you choose Run in Blockwork."), 13.0))
                        .child(title(t("Blocks")));
                    for stack in meta["preview"].as_array().into_iter().flatten() {
                        let mut column = div().flex().flex_col().items_start().gap(px(2.0));
                        for (i, block) in stack.as_array().into_iter().flatten().enumerate() {
                            let hat = i == 0 && block["kind"] == "when_ran";
                            column = column.child(
                                div()
                                    .h(px(28.0))
                                    .px(px(10.0))
                                    .flex()
                                    .items_center()
                                    .rounded(px(if hat { 10.0 } else { 4.0 }))
                                    .border_1()
                                    .border_color(kit.c("border"))
                                    .bg(kit.c("block"))
                                    .text_size(px(13.0))
                                    .child(block_label(&locale, block)),
                            );
                        }
                        list = list.child(div().flex().child(column));
                    }
                    list = list.child(title(t("Permissions and setup"))).child(body(
                        t("No guarded permissions or external setup required."),
                        13.0,
                    ));
                }
                if let Some(sha) = item["sha256"].as_str().filter(|s| !s.is_empty()) {
                    list = list.child(body(t("SHA-256 %1").replace("%1", sha), 11.0));
                }
            }
        }

        let mut column = div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(10.0))
            .line_height(relative(1.33))
            .text_color(kit.c("text"))
            .child(top);
        if busy || !error.is_empty() {
            let status = if !error.is_empty() {
                error
            } else if downloading {
                t(if models {
                    "Downloading and checking the model..."
                } else {
                    "Verifying download..."
                })
            } else {
                t("Loading...")
            };
            column = column.child(
                div()
                    .w_full()
                    .text_size(px(13.0))
                    .text_color(kit.c(if c_error(self) { "danger" } else { "textDim" }))
                    .child(status),
            );
        }
        column = column.child(
            div()
                .id(("community-scroll", u64::from(selected.is_some())))
                .w_full()
                .h(px(
                    scroll_height(window.viewport_size().height.into()) as f32
                ))
                .flex_none()
                .list_scroll_y(window, cx)
                .child(list),
        );
        let mut pager = div().w_full().flex().items_center();
        let mut any = false;
        if selected.is_none() && page > 1 {
            any = true;
            pager = pager.child(ui.control(
                "previous",
                Control::Button(button(t("Previous"), "chevron-left").enabled_if(!busy)),
                (None, None),
                window,
                cx,
            ));
        }
        pager = pager.child(div().flex_1());
        if selected.is_none() && next_page > 0 {
            any = true;
            pager = pager.child(ui.control(
                "next",
                Control::Button(button(t("Next"), "").enabled_if(!busy)),
                (None, None),
                window,
                cx,
            ));
        }
        if selected.is_some() {
            any = true;
            let mut act = button(
                t(if models {
                    "Install and use"
                } else {
                    "Review import"
                }),
                "download",
            )
            .enabled_if(!busy);
            act.primary = true;
            pager = pager.child(ui.control("act", Control::Button(act), (None, None), window, cx));
        }
        if any {
            column = column.child(pager);
        }
        column.into_any_element()
    }
}

fn c_error(shell: &Shell) -> bool {
    !shell.pages.community.error.is_empty()
}

/// The list's height: `min(460, max(200, parent height - 240))`.
pub fn scroll_height(wh: f64) -> f64 {
    460f64.min((wh - 240.0).max(200.0))
}

/// Disables a button spec, as binding `enabled` does.
pub trait Enabled {
    fn enabled_if(self, on: bool) -> Self;
}

impl Enabled for blockstitch_view::controls::Button {
    fn enabled_if(mut self, on: bool) -> Self {
        self.enabled = on;
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_follow_the_qml() {
        assert_eq!(block_label("", &json!({"kind": "when_ran"})), "WHEN RUN");
        assert_eq!(
            block_label("", &json!({"kind": "wait", "milliseconds": 500.0})),
            "Wait 500 ms"
        );
        assert_eq!(
            block_label("", &json!({"kind": "log", "message": "Hi"})),
            "Log Hi"
        );
        assert_eq!(size_text("", 100), "1 KB");
        assert_eq!(size_text("", 3 * 1024 * 1024 / 2), "1.5 MB");
        assert_eq!(scroll_height(900.0), 460.0);
        assert_eq!(scroll_height(300.0), 200.0);
    }
}
