//! Review a staged recording before the daemon inserts it into the target strand.
use crate::{
    Shell,
    activity::plural,
    dialogs::Kind,
    widgets::{Widget, button},
};
use blockstitch_gpui::controls::ControlEvent;
use blockstitch_gpui::list_scroll::ListScroll;
use blockwork_client::i18n::translate;
use gpui::{Context, Div, Window, div, prelude::*, px, uniform_list};
use serde_json::{Value, json};

const CTX: &str = "RecordingReviewDialog";
// Summary count, check box label and the corresponding daemon option.
const SOURCES: [(&str, &str, &str); 6] = [
    ("keys", "Keys", "keepKeys"),
    ("buttons", "Mouse buttons", "keepButtons"),
    ("scrolls", "Scrolling", "keepScrolls"),
    ("movements", "Mouse movement", "keepMovement"),
    ("touch", "Touch", "keepTouch"),
    ("controller", "Controller", "keepController"),
];

#[derive(Clone, Debug, PartialEq)]
pub struct Review {
    keep: [bool; SOURCES.len()],
    timing: bool,
    trim: bool,
    cap: bool,
    seconds: String,
    release: bool,
    pending: Option<String>,
    error: Option<String>,
}

impl Review {
    fn new(data: &Value) -> Self {
        Self {
            keep: [true; SOURCES.len()],
            timing: true,
            trim: data["summary"]["leading_wait_ms"]
                .as_f64()
                .unwrap_or_default()
                >= 1000.,
            cap: false,
            seconds: "5".into(),
            release: true,
            pending: None,
            error: None,
        }
    }

    fn limit(&self) -> Option<u32> {
        self.seconds
            .trim()
            .parse()
            .ok()
            .filter(|s| (1..=600).contains(s))
    }

    pub fn enabled(&self, index: usize) -> bool {
        self.pending.is_none()
            && match index {
                0 => !self.timing || !self.cap || self.limit().is_some(),
                1 => true,
                _ => false,
            }
    }

    pub fn control(&mut self, key: &str, event: &ControlEvent) {
        if self.pending.is_some() {
            return;
        }
        match (key, event) {
            ("timing", ControlEvent::Toggled(on)) => self.timing = *on,
            ("trim", ControlEvent::Toggled(on)) => self.trim = *on,
            ("release", ControlEvent::Toggled(on)) => self.release = *on,
            ("cap", ControlEvent::Toggled(on)) => self.cap = *on,
            ("seconds", ControlEvent::Edited(s)) => self.seconds = s.clone(),
            ("less" | "more", ControlEvent::Clicked) => {
                let change = if key == "more" { 1 } else { -1 };
                self.seconds = (self.limit().unwrap_or(5) as i32 + change)
                    .clamp(1, 600)
                    .to_string();
            }
            (_, ControlEvent::Toggled(on)) => {
                if let Some(i) = SOURCES.iter().position(|(count, _, _)| *count == key) {
                    self.keep[i] = *on;
                }
            }
            _ => {}
        }
    }

    fn command(&self, index: usize) -> Option<(&'static str, Value)> {
        if !self.enabled(index) {
            return None;
        }
        if index == 1 {
            return Some(("discard_recording_review", json!({})));
        }
        let max_wait = if self.timing && self.cap {
            self.limit()? * 1000
        } else {
            0
        };
        let mut options = json!({
            "keepWaits": self.timing,
            "trimLeadingWait": self.trim,
            "maxWaitMs": max_wait,
            "releaseHeld": self.release,
        });
        for ((_, _, key), keep) in SOURCES.iter().zip(self.keep) {
            options[*key] = Value::Bool(keep);
        }
        Some(("apply_recording_review", json!({"options": options})))
    }

    fn reply(&mut self, key: &str, error: Option<&str>) -> bool {
        if self.pending.as_deref() != Some(key) {
            return false;
        }
        // A successful submission stays locked until the daemon clears its staged data.
        if let Some(error) = error {
            self.error = Some(error.to_owned());
            self.pending = None;
        }
        true
    }
}

fn seconds(ms: f64) -> String {
    format!("{:.1}", (ms / 100.).round() / 10.)
}

fn row_text(locale: &str, row: &Value) -> String {
    let detail = row["detail"].as_str().unwrap_or_default();
    let direction = row["direction"].as_str().unwrap_or_default();
    let label = match (row["source"].as_str().unwrap_or_default(), direction) {
        ("wait", _) => "Wait %1 ms",
        ("key", "press") => "Press key %1",
        ("key", "release") => "Release key %1",
        ("key", _) => "Type %1",
        ("button", "press") => "Press mouse %1",
        ("button", "release") => "Release mouse %1",
        ("button", _) => "Click mouse %1",
        ("scroll", _) => "Scroll %1",
        ("movement", _) => "Move mouse to %1",
        ("controller", "press") => "Press controller %1",
        ("controller", "release") => "Release controller %1",
        ("controller", _) if detail == "reset" => "Reset controller",
        ("controller", _) => "Controller %1",
        ("touch", _) => {
            if let Some((count, ms)) = detail.split_once('|')
                && let Ok(n) = count.parse()
            {
                return plural(locale, CTX, "Touch with %n finger(s) for %1 ms", n)
                    .replace("%1", ms);
            }
            "Touch paths"
        }
        _ => return detail.into(),
    };
    translate(locale, CTX, label).replace("%1", detail)
}

// Fresh snapshots can add rows to the current review. Only create choices once.
#[derive(Debug, PartialEq)]
enum Update {
    Open(Review),
    Close,
    Keep,
}

fn update(open: Option<&Kind>, data: &Value) -> Update {
    match (open, data.is_object()) {
        (None, true) => Update::Open(Review::new(data)),
        (Some(Kind::RecordingReview(_)), false) => Update::Close,
        _ => Update::Keep,
    }
}

// The review DTO carries the macro's name, not its ID. Don't guess between duplicates.
fn target_to_open(state: &Value) -> Option<&str> {
    let name = state["recording_review"]["macro_name"]
        .as_str()
        .filter(|s| !s.is_empty())?;
    let mut matches = state["library"]
        .as_array()?
        .iter()
        .filter(|entry| entry["name"] == name);
    let id = matches.next()?["id"].as_str()?;
    (matches.next().is_none() && state["current_macro"]["id"] != id).then_some(id)
}

impl Shell {
    pub(super) fn recording_control(
        &mut self,
        key: &str,
        event: &ControlEvent,
        cx: &mut Context<Self>,
    ) {
        let Some(Kind::RecordingReview(review)) = self.dialog.as_mut().map(|d| &mut d.kind) else {
            return;
        };
        if key == "open" && *event == ControlEvent::Clicked && review.pending.is_none() {
            if let Some(id) = target_to_open(&self.state_json).map(str::to_owned) {
                review.error = None;
                self.open_macro(&id, cx);
            }
            return;
        }
        review.control(key, event);
        cx.notify();
    }

    pub(super) fn sync_recording_review(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let data = &self.state_json["recording_review"];
        match update(self.dialog.as_ref().map(|d| &d.kind), data) {
            Update::Open(review) => self.open_dialog(Kind::RecordingReview(review), window, cx),
            Update::Close => self.close_dialog(cx),
            Update::Keep => {}
        }
    }

    pub(super) fn finish_recording_review(
        &mut self,
        review: &Review,
        index: usize,
        cx: &mut Context<Self>,
    ) {
        let Some((command, args)) = review.command(index) else {
            return;
        };
        let key = self.send(command, args, None, cx);
        if let Some(Kind::RecordingReview(review)) = self.dialog.as_mut().map(|d| &mut d.kind) {
            if self.requests.is_closed() {
                review.error = self.status.clone();
            } else {
                review.pending = Some(key);
                review.error = None;
            }
        }
    }

    pub(super) fn recording_reply(
        &mut self,
        key: &str,
        error: Option<&str>,
        cx: &mut Context<Self>,
    ) -> bool {
        if let Some(Kind::RecordingReview(review)) = self.dialog.as_mut().map(|d| &mut d.kind)
            && review.reply(key, error)
        {
            cx.notify();
            return true;
        }
        false
    }

    pub(super) fn recording_review_body(
        &mut self,
        body: Div,
        review: Review,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |s| translate(&locale, CTX, s).to_owned();
        let data = &self.state_json["recording_review"];
        let summary = &data["summary"];
        let count = |key: &str| summary[key].as_u64().unwrap_or_default() as usize;
        let total = count("total");
        let held = count("unreleased");
        let leading = summary["leading_wait_ms"].as_f64().unwrap_or_default();
        let longest = summary["longest_wait_ms"].as_f64().unwrap_or_default();
        let duration = seconds(summary["duration_ms"].as_f64().unwrap_or_default());
        let title = plural(
            &locale,
            CTX,
            "%n block(s) recorded into %1, taking %2 s to play.",
            total,
        )
        .replace("%2", &duration)
        .replace("%1", data["macro_name"].as_str().unwrap_or_default());
        let rows = data["rows"].as_array().map_or(0, Vec::len);
        let counts = SOURCES.map(|(key, _, _)| count(key));
        let enabled = review.pending.is_none();
        let check = |shell: &mut Self,
                     key: &str,
                     text: String,
                     checked: bool,
                     window: &mut Window,
                     cx: &mut Context<Self>| {
            shell.dialog_widget(
                &format!("review:{key}"),
                Widget::Check {
                    text,
                    checked,
                    enabled,
                },
                window,
                cx,
            )
        };
        let mut filters = div().w_full().flex().flex_wrap().gap(px(10.));
        for (i, (key, label, _)) in SOURCES.iter().enumerate() {
            if counts[i] != 0 {
                let title = t("%1 (%2)")
                    .replace("%1", &t(label))
                    .replace("%2", &counts[i].to_string());
                filters = filters.child(check(self, key, title, review.keep[i], window, cx));
            }
        }
        let mut controls = div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(10.))
            .child(div().whitespace_normal().child(title))
            .when(counts.iter().any(|n| *n > 0), |d| d.child(filters))
            .child(div().w_full().h(px(1.)).bg(kit.c("borderSoft")))
            .child(check(
                self,
                "timing",
                t("Keep the timing between inputs"),
                review.timing,
                window,
                cx,
            ));
        if review.timing && leading > 0. {
            controls = controls.child(check(
                self,
                "trim",
                t("Skip the %1 s before the first input").replace("%1", &seconds(leading)),
                review.trim,
                window,
                cx,
            ));
        }
        if review.timing && longest > 1000. {
            let mut row = div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap(px(8.))
                .child(check(
                    self,
                    "cap",
                    t("Shorten waits longer than"),
                    review.cap,
                    window,
                    cx,
                ));
            if review.cap {
                let limit = review.limit();
                let step = |icon: &str, on: bool| {
                    Widget::Button(
                        button("")
                            .icon(icon)
                            .size(Some(26.), 26.)
                            .enabled(enabled && on),
                    )
                };
                self.dialog_widgets.name("review:seconds", t("Seconds"));
                self.dialog_widgets
                    .name("review:less", format!("-1 {}", t("seconds")));
                self.dialog_widgets
                    .name("review:more", format!("+1 {}", t("seconds")));
                row = row.child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(4.))
                        .child(self.dialog_widget(
                            "review:less",
                            step("minus", limit != Some(1)),
                            window,
                            cx,
                        ))
                        .child(self.dialog_widget(
                            "review:seconds",
                            Widget::Field {
                                text: review.seconds.clone(),
                                width: 62.,
                                placeholder: "1-600".into(),
                            },
                            window,
                            cx,
                        ))
                        .child(self.dialog_widget(
                            "review:more",
                            step("plus", limit != Some(600)),
                            window,
                            cx,
                        ))
                        .child(
                            div()
                                .text_size(px(12.))
                                .text_color(kit.c(if limit.is_none() {
                                    "danger"
                                } else {
                                    "textDim"
                                }))
                                .child(if limit.is_none() {
                                    format!("1-600 {}", t("seconds"))
                                } else {
                                    t("seconds")
                                }),
                        ),
                );
            }
            controls = controls.child(row);
        }
        if held > 0 {
            controls = controls.child(check(
                self,
                "release",
                plural(
                    &locale,
                    CTX,
                    "Release %n key(s) or button(s) still held at the end",
                    held,
                ),
                review.release,
                window,
                cx,
            ));
        }
        if let Some(error) = review.error {
            controls = controls.child(
                div()
                    .text_color(kit.c("danger"))
                    .whitespace_normal()
                    .child(error),
            );
        }
        if target_to_open(&self.state_json).is_some() {
            let open = Widget::Button(
                button(self.tr("LibraryPanel", "Open"))
                    .icon("folder-open")
                    .enabled(enabled),
            );
            controls = controls.child(self.dialog_widget("review:open", open, window, cx));
        }
        let preview = uniform_list(
            "review-recording-rows",
            rows,
            cx.processor(move |shell, range: std::ops::Range<usize>, _, _| {
                let rows = &shell.state_json["recording_review"]["rows"];
                range
                    .map(|i| {
                        let row = &rows[i];
                        div()
                            .w_full()
                            .h(px(20.))
                            .text_size(px(12.))
                            .line_height(px(20.))
                            .text_color(shell.kit.c(if row["source"] == "wait" {
                                "textDim"
                            } else {
                                "text"
                            }))
                            .truncate()
                            .child(row_text(shell.locale(), row))
                    })
                    .collect()
            }),
        )
        .size_full();
        body.gap(px(10.))
            .child(
                div()
                    .id("review-recording-options")
                    .w_full()
                    .min_h_0()
                    .list_scroll_y(window, cx)
                    .child(controls),
            )
            .child(
                div()
                    .w_full()
                    .flex_1()
                    .min_h(px(100.))
                    .p(px(6.))
                    .bg(kit.c("field"))
                    .border_1()
                    .border_color(kit.c("borderSoft"))
                    .rounded(px(6.))
                    .child(preview),
            )
            .when(rows < total, |d| {
                d.child(
                    div()
                        .flex_none()
                        .text_size(px(11.))
                        .text_color(kit.c("textDim"))
                        .child(t("Showing the first %1 blocks.").replace("%1", &rows.to_string())),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialogs;
    use blockwork_client::state::RecordingReviewDto;

    fn pending() -> Value {
        // Same recording as tst_recording_review.qml, decoded through the daemon DTO.
        let dto: RecordingReviewDto = serde_json::from_value(json!({
            "macro_name": "Recorded",
            "summary": {
                "total":6, "keys":2, "buttons":1, "scrolls":0, "movements":1, "waits":2,
                "touch":1, "controller":0, "other":0, "duration_ms":3200,
                "leading_wait_ms":2500, "longest_wait_ms":2500, "unreleased":1
            },
            "rows": [
                {"source":"wait", "direction":"", "detail":"2500"},
                {"source":"key", "direction":"press", "detail":"A"},
                {"source":"touch", "direction":"", "detail":"2|340"},
                {"source":"button", "direction":"press", "detail":"Left"}
            ]
        }))
        .unwrap();
        serde_json::to_value(dto).unwrap()
    }

    #[test]
    fn stopped_recording_opens_review_and_sends_the_selected_options() {
        let data = pending();
        let Update::Open(mut review) = update(None, &data) else {
            panic!()
        };
        let kind = Kind::RecordingReview(review.clone());
        let dialog = dialogs::spec(&kind, "", &json!({"recording_review":data}), (600., 640.));
        assert!(!dialog.show_close);
        assert_eq!(
            dialog.buttons,
            [("Insert blocks".into(), true), ("Discard".into(), false)]
        );
        assert!(dialogs::busy(&kind));
        assert!(!dialogs::closes(&kind, 1, ""));
        assert_eq!(dialogs::dismissed(&kind, None), None);
        assert_eq!(row_text("", &data["rows"][1]), "Press key A");
        assert_eq!(
            row_text("", &data["rows"][2]),
            "Touch with 2 finger(s) for 340 ms"
        );
        review.control("movements", &ControlEvent::Toggled(false));
        review.control("cap", &ControlEvent::Toggled(true));
        review.control("seconds", &ControlEvent::Edited("2".into()));
        assert_eq!(
            review.command(0),
            Some((
                "apply_recording_review",
                json!({"options": {
                    "keepKeys":true,"keepButtons":true,"keepScrolls":true,"keepMovement":false,
                    "keepTouch":true,"keepController":true,"keepWaits":true,
                    "trimLeadingWait":true,"maxWaitMs":2000,"releaseHeld":true
                }})
            ))
        );
    }

    #[test]
    fn appended_recording_preserves_choices_until_explicit_discard() {
        let mut data = pending();
        assert_eq!(update(Some(&Kind::NewMacro), &data), Update::Keep);
        let Update::Open(mut review) = update(None, &data) else {
            panic!()
        };
        review.control("keys", &ControlEvent::Toggled(false));
        let kind = Kind::RecordingReview(review.clone());
        data["summary"]["total"] = json!(9);
        assert_eq!(update(Some(&kind), &data), Update::Keep);
        assert_eq!(review.command(0).unwrap().1["options"]["keepKeys"], false);
        assert_eq!(
            review.command(1),
            Some(("discard_recording_review", json!({})))
        );
        assert_eq!(update(Some(&kind), &Value::Null), Update::Close);
        assert_eq!(update(None, &Value::Null), Update::Keep);
    }

    #[test]
    fn offers_to_reopen_the_recording_target_only_when_unambiguous() {
        let mut state = json!({
            "recording_review": pending(),
            "current_macro": {"id":"other"},
            "library":[{"name":"Recorded", "id":"original"}, {"name":"Another", "id":"other"}]
        });
        assert_eq!(target_to_open(&state), Some("original"));
        state["current_macro"]["id"] = json!("original");
        assert_eq!(target_to_open(&state), None);
        state["current_macro"] = Value::Null;
        state["library"][1]["name"] = json!("Recorded");
        assert_eq!(target_to_open(&state), None);
    }

    #[test]
    fn submission_waits_for_state_and_retries_only_after_an_error() {
        let mut review = Review::new(&pending());
        review.pending = Some("key".into());
        review.control("release", &ControlEvent::Toggled(false));
        assert!(review.release);
        assert!(!review.reply("other", Some("wrong reply")));
        assert_eq!(review.command(0), None);
        assert_eq!(review.command(1), None);
        assert!(review.reply("key", Some("Open the macro")));
        assert_eq!(review.error.as_deref(), Some("Open the macro"));
        assert!(review.enabled(0));
        review.pending = Some("second".into());
        assert!(review.reply("second", None));
        assert!(!review.enabled(0));
        assert!(!review.enabled(1));
    }

    #[test]
    fn timing_limits_and_source_filters_reach_the_daemon() {
        let mut data = pending();
        data["summary"]["leading_wait_ms"] = json!(999);
        let mut review = Review::new(&data);
        assert!(!review.trim);
        assert_eq!(seconds(2950.), "3.0");
        review.control("cap", &ControlEvent::Toggled(true));
        for input in ["", "0", "-1", "601", "1.5"] {
            review.control("seconds", &ControlEvent::Edited(input.into()));
            assert_eq!(review.command(0), None);
            assert!(review.enabled(1));
        }
        review.control("timing", &ControlEvent::Toggled(false));
        let args = review.command(0).unwrap().1;
        assert_eq!(args["options"]["keepWaits"], false);
        assert_eq!(args["options"]["maxWaitMs"], 0);
        review.control("timing", &ControlEvent::Toggled(true));
        review.control("seconds", &ControlEvent::Edited("599".into()));
        review.control("more", &ControlEvent::Clicked);
        review.control("more", &ControlEvent::Clicked);
        review.control("release", &ControlEvent::Toggled(false));
        for (key, _, _) in SOURCES {
            review.control(key, &ControlEvent::Toggled(false));
        }
        let args = review.command(0).unwrap().1;
        assert_eq!(args["options"]["maxWaitMs"], 600000);
        assert_eq!(args["options"]["releaseHeld"], false);
        for (_, _, key) in SOURCES {
            assert_eq!(args["options"][key], false);
        }
    }
}
