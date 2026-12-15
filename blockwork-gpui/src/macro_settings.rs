//! MacroSettingsEditor.qml's rules: what each control sends and shows.

use blockstitch_gpui::controls::ControlEvent;
use blockstitch_gpui::list_scroll::ListScroll;
use blockwork_client::i18n::translate;
use gpui::{AnyElement, Context, CursorStyle, FontWeight, Window, div, prelude::*, px};
use serde_json::{Value, json};

use crate::display::parse_time;
use crate::widgets::{Widget, button};
use crate::{Shell, dialogs};

/// The guarded abilities, as EditorPage.qml lists them.
pub const ABILITIES: [(&str, &str); 11] = [
    ("commands", "Run commands and open or close apps"),
    ("network", "Go online"),
    ("files_write", "Write to files"),
    ("secrets", "Read your saved secrets"),
    ("screen", "Read the screen"),
    ("files_read", "Read files and folders"),
    ("input", "Press keys and move the mouse"),
    ("clipboard", "Read the clipboard"),
    ("macros", "Run or stop your other macros"),
    ("globals", "Read or change global variables"),
    ("browser", "Control your web browser"),
];

pub const POWER: [(&str, &str); 3] = [
    ("Any", "Battery or AC power"),
    ("PluggedIn", "AC power only"),
    ("OnBattery", "Battery only"),
];

pub const DAYS: [(&str, &str); 7] = [
    ("Su", "Sunday"),
    ("Mo", "Monday"),
    ("Tu", "Tuesday"),
    ("We", "Wednesday"),
    ("Th", "Thursday"),
    ("Fr", "Friday"),
    ("Sa", "Saturday"),
];

/// What a condition control changes; the rest keep their saved values.
#[derive(Debug, Default)]
pub struct Change {
    pub window: Option<String>,
    pub power: Option<String>,
    pub days: Option<u64>,
    pub range: Option<(String, String)>,
}

/// `saveConditions`: every condition goes in one `set_macro_conditions`.
pub fn conditions(settings: &Value, change: Change) -> (&'static str, Value) {
    let text = |key: &str| settings[key].as_str().unwrap_or_default().to_owned();
    let (from, until) = change
        .range
        .unwrap_or_else(|| (text("active_from"), text("active_until")));
    (
        "set_macro_conditions",
        json!({
            "onlyInWindow": change.window.unwrap_or_else(|| text("only_in_window")),
            "power": change.power.unwrap_or_else(|| {
                let power = text("power");
                if POWER.iter().any(|(v, _)| *v == power) { power } else { "Any".into() }
            }),
            "activeFrom": from,
            "activeUntil": until,
            "activeDays": change.days.unwrap_or_else(|| settings["active_days"].as_u64().unwrap_or(0)),
        }),
    )
}

/// The day mask after clicking day `index`, or `None` when it would clear
/// every day. All seven days save as 0.
pub fn toggle_day(days: u64, index: usize) -> Option<u64> {
    let next = (if days == 0 { 0x7f } else { days }) ^ (1 << index);
    match next {
        0 => None,
        0x7f => Some(0),
        n => Some(n),
    }
}

pub fn day_selected(days: u64, index: usize) -> bool {
    days == 0 || days & (1 << index) != 0
}

/// A typed time as it saves ("09:30"), or `None` when it doesn't read.
pub fn stamp(text: &str) -> Option<String> {
    parse_time(text).map(|(h, m)| format!("{h:02}:{m:02}"))
}

/// A whole-number field: Qt's IntValidator keeps it in `0..=top`.
pub fn count(text: &str, top: u64) -> Option<u64> {
    text.trim().parse::<u64>().ok().filter(|n| *n <= top)
}

pub fn has_range(settings: &Value) -> bool {
    ["active_from", "active_until"]
        .iter()
        .any(|k| settings[*k].as_str().is_some_and(|s| !s.is_empty()))
}

impl Shell {
    pub(crate) fn macro_settings_control(
        &mut self,
        control: &str,
        event: &ControlEvent,
        cx: &mut Context<Self>,
    ) {
        let key = format!("ms:{control}");
        let settings = self.record["settings"].clone();
        let text = || self.dialog_widgets.text(&key, cx).unwrap_or_default();
        let finished = matches!(
            event,
            ControlEvent::Accepted | ControlEvent::EditingFinished
        );
        let send = match (control, event) {
            ("title", _) if finished => Some(("set_title", json!({"title": text()}))),
            ("speed", ControlEvent::Moved(v)) => {
                Some(("set_macro_speed_multiplier", json!({"multiplier": v})))
            }
            ("speed_text", _) if finished => text()
                .trim()
                .parse::<f64>()
                .ok()
                .map(|v| ("set_macro_speed_multiplier", json!({"multiplier": v}))),
            ("max_run", _) if finished => {
                count(&text(), 86_400).map(|n| ("set_macro_max_run_secs", json!({"seconds": n})))
            }
            ("loops", _) if finished => count(&text(), 2_000_000_000)
                .map(|n| ("set_macro_max_loop_iterations", json!({"iterations": n}))),
            ("listen", ControlEvent::Toggled(on)) => {
                Some(("set_macro_always_listen", json!({"enabled": on})))
            }
            ("catch_up", ControlEvent::Toggled(on)) => {
                Some(("set_macro_catch_up", json!({"enabled": on})))
            }
            ("restricted", ControlEvent::Toggled(on)) => {
                Some(("set_macro_restricted", json!({"restricted": on})))
            }
            ("window", _) if finished => Some(conditions(
                &settings,
                Change {
                    window: Some(text()),
                    ..Default::default()
                },
            )),
            ("power", ControlEvent::Selected(i)) => POWER.get(*i).map(|(value, _)| {
                conditions(
                    &settings,
                    Change {
                        power: Some((*value).into()),
                        ..Default::default()
                    },
                )
            }),
            ("time_mode", ControlEvent::Selected(i)) => {
                let saved = |k: &str, or: &str| {
                    Some(
                        settings[k]
                            .as_str()
                            .filter(|s| !s.is_empty())
                            .unwrap_or(or)
                            .to_owned(),
                    )
                };
                let range = if *i == 0 {
                    (String::new(), String::new())
                } else {
                    (
                        saved("active_from", "09:00").unwrap(),
                        saved("active_until", "17:00").unwrap(),
                    )
                };
                Some(conditions(
                    &settings,
                    Change {
                        range: Some(range),
                        ..Default::default()
                    },
                ))
            }
            ("start" | "end", _) if finished => stamp(&text()).map(|at| {
                let saved = |k: &str, or: &str| {
                    settings[k]
                        .as_str()
                        .filter(|s| !s.is_empty())
                        .unwrap_or(or)
                        .to_owned()
                };
                let range = if control == "start" {
                    (at, saved("active_until", "17:00"))
                } else {
                    (saved("active_from", "09:00"), at)
                };
                conditions(
                    &settings,
                    Change {
                        range: Some(range),
                        ..Default::default()
                    },
                )
            }),
            (_, ControlEvent::Clicked) if control.starts_with("day:") => control[4..]
                .parse::<usize>()
                .ok()
                .and_then(|i| toggle_day(settings["active_days"].as_u64().unwrap_or(0), i))
                .map(|days| {
                    conditions(
                        &settings,
                        Change {
                            days: Some(days),
                            ..Default::default()
                        },
                    )
                }),
            (_, ControlEvent::Toggled(on)) if control.starts_with("ability:") => Some((
                "set_macro_permission",
                json!({"kind": &control[8..], "allowed": on}),
            )),
            _ => return,
        };
        match send {
            Some((command, args)) => self.request(command, args, cx),
            // Nothing sent: show the saved value again.
            None => self.dialog_widgets.reset(&key),
        }
        cx.notify();
    }

    pub(crate) fn macro_settings_body(
        &mut self,
        body: gpui::Div,
        tab: usize,
        width: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |s: &str| translate(&locale, "EditorPage", s).to_owned();
        let record = self.record.clone();
        let settings = record["settings"].clone();
        let permissions = self.state_json["permissions"].clone();
        let labels = self.labels();
        let clock =
            |at: &str| parse_time(at).map_or_else(|| at.to_owned(), |(h, m)| labels.clock(h, m));
        let (from, until) = (
            clock(
                settings["active_from"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("09:00"),
            ),
            clock(
                settings["active_until"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .unwrap_or("17:00"),
            ),
        );
        // The column leaves room for the scroll bar; forms go one column when narrow.
        let inner = width - 16.0;
        let two = inner >= 440.0;
        let field_w = if two { inner - 141.0 } else { inner };
        let dim = |text: String| {
            div()
                .w_full()
                .text_size(px(12.0))
                .text_color(kit.c("textDim"))
                .child(text)
        };
        let heading = |text: String| {
            div()
                .text_size(px(14.0))
                .font_weight(FontWeight::SEMIBOLD)
                .child(text)
        };
        let divider = || div().w_full().h(px(1.0)).bg(kit.c("borderSoft"));
        let form_row = |label: String, control: AnyElement| {
            let label = div()
                .text_size(px(13.0))
                .text_color(kit.c("textDim"))
                .child(label);
            let row = div().w_full().flex().gap(px(if two { 16.0 } else { 6.0 }));
            if two {
                row.items_center()
                    .child(label.w(px(125.0)).flex_none())
                    .child(control)
            } else {
                row.flex_col().child(label).child(control)
            }
        };
        let field = |text: String, placeholder: String, width: f64| Widget::Field {
            text,
            placeholder,
            width,
        };
        let number = |key: &str| settings[key].as_u64().unwrap_or(0).to_string();
        let mut w = |key: &str, widget: Widget, shell: &mut Self, cx: &mut Context<Self>| {
            shell.dialog_widget(&format!("ms:{key}"), widget, window, cx)
        };

        let mut tabs = div()
            .w_full()
            .flex()
            .flex_none()
            .p(px(2.0))
            .gap(px(2.0))
            .rounded(px(7.0))
            .bg(kit.c("panelRaised"));
        for (i, name) in ["General", "Triggers", "Permissions"].iter().enumerate() {
            let on = i == tab;
            let mut item = div()
                .id(("ms-tab", i))
                .flex_1()
                .h(px(32.0))
                .flex()
                .items_center()
                .justify_center()
                .rounded(px(6.0))
                .border_1()
                .text_size(px(13.0))
                .child(t(name));
            item = if on {
                item.bg(kit.c("field"))
                    .border_color(kit.c("border"))
                    .text_color(kit.c("text"))
                    .font_weight(FontWeight::SEMIBOLD)
            } else {
                item.border_color(gpui::transparent_black())
                    .text_color(kit.c("textDim"))
                    .hover(|s| s.bg(kit.c("hover")))
                    .cursor(CursorStyle::PointingHand)
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        if let Some(dialogs::Kind::MacroSettings { tab }) =
                            shell.dialog.as_mut().map(|d| &mut d.kind)
                        {
                            *tab = i;
                        }
                        cx.notify();
                    }))
            };
            tabs = tabs.child(item);
        }

        let mut column = div().w(px(inner as f32)).flex().flex_col().gap(px(16.0));
        match tab {
            0 => {
                let title = w(
                    "title",
                    field(
                        record["name"].as_str().unwrap_or_default().into(),
                        String::new(),
                        field_w,
                    ),
                    self,
                    cx,
                );
                let speed = record["speed_multiplier"]
                    .as_f64()
                    .unwrap_or(1.0)
                    .clamp(0.1, 10.0);
                let slider = w(
                    "speed",
                    Widget::Slider {
                        value: speed,
                        from: 0.1,
                        to: 10.0,
                        step: 0.0,
                        ticks: false,
                        width: (inner - 76.0 - 10.0 - 10.0 - 12.0).max(80.0),
                    },
                    self,
                    cx,
                );
                let speed_text = w(
                    "speed_text",
                    field(format!("{speed:.2}"), String::new(), 76.0),
                    self,
                    cx,
                );
                let max_run = w(
                    "max_run",
                    field(number("max_run_secs"), String::new(), 90.0),
                    self,
                    cx,
                );
                let loops = w(
                    "loops",
                    field(number("max_loop_iterations"), String::new(), 90.0),
                    self,
                    cx,
                );
                let unit = |field: AnyElement, unit: String| {
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .child(field)
                        .child(
                            div()
                                .text_size(px(13.0))
                                .text_color(kit.c("textDim"))
                                .child(unit),
                        )
                        .into_any_element()
                };
                column = column
                    .child(form_row(t("Title"), title))
                    .child(divider())
                    .child(heading(t("Playback")))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(6.0))
                            .child(dim(t("Speed")))
                            .child(
                                div()
                                    .flex()
                                    .items_center()
                                    .gap(px(10.0))
                                    .child(slider)
                                    .child(speed_text)
                                    .child(div().text_color(kit.c("textDim")).child("\u{d7}")),
                            ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(12.0))
                            .child(form_row(t("Time limit"), unit(max_run, t("seconds"))))
                            .child(form_row(t("Loop limit"), unit(loops, t("repeats")))),
                    )
                    .child(dim(t(
                        "Limits stop a run or loop after the amount above. Set either to 0 for no limit.",
                    )));
            }
            1 => {
                let listen = w(
                    "listen",
                    Widget::Switch {
                        name: t("Listen for triggers"),
                        checked: settings["always_listen"] == true,
                        enabled: true,
                    },
                    self,
                    cx,
                );
                let only = w(
                    "window",
                    field(
                        settings["only_in_window"]
                            .as_str()
                            .unwrap_or_default()
                            .into(),
                        t("Any window"),
                        field_w,
                    ),
                    self,
                    cx,
                );
                let power = settings["power"].as_str().unwrap_or_default();
                let power = w(
                    "power",
                    Widget::Combo {
                        labels: POWER.iter().map(|(_, l)| t(l)).collect(),
                        current: POWER.iter().position(|(v, _)| *v == power).unwrap_or(0),
                        enabled: true,
                        width: field_w,
                    },
                    self,
                    cx,
                );
                let ranged = has_range(&settings);
                let mode = w(
                    "time_mode",
                    Widget::Combo {
                        labels: vec![t("Any time"), t("Time range")],
                        current: usize::from(ranged),
                        enabled: true,
                        width: field_w,
                    },
                    self,
                    cx,
                );
                let mut time = div().flex().flex_col().gap(px(8.0)).child(mode);
                if ranged {
                    let start = w("start", field(from, String::new(), 110.0), self, cx);
                    let end = w("end", field(until, String::new(), 110.0), self, cx);
                    time = time.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(8.0))
                            .child(start)
                            .child(
                                div()
                                    .text_size(px(13.0))
                                    .text_color(kit.c("textDim"))
                                    .child(t("to")),
                            )
                            .child(end),
                    );
                }
                let days = settings["active_days"].as_u64().unwrap_or(0);
                let mut day_row = div().flex().gap(px(3.0));
                for (i, (short, _)) in DAYS.iter().enumerate() {
                    let on = day_selected(days, i);
                    day_row = day_row.child(w(
                        &format!("day:{i}"),
                        Widget::Button(button(t(short)).primary(on).size(Some(31.0), 32.0)),
                        self,
                        cx,
                    ));
                }
                let catch_up = w(
                    "catch_up",
                    Widget::Switch {
                        name: t("Catch up on missed schedules"),
                        checked: settings["catch_up_missed"] == true,
                        enabled: true,
                    },
                    self,
                    cx,
                );
                column = column
                    .gap(px(12.0))
                    .child(div().flex().flex_col().gap(px(4.0)).child(listen).child(dim(t(
                        "Keep this macro's triggers active while Blockwork is open.",
                    ))))
                    .child(divider())
                    .child(heading(t("Conditions")))
                    .child(dim(t(
                        "Triggers and hotkeys only start this macro when all of these hold. The Run button ignores them.",
                    )))
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .gap(px(12.0))
                            .child(form_row(t("Focused window"), only))
                            .child(form_row(t("Power source"), power))
                            .child(form_row(t("Time of day"), time.into_any_element()))
                            .child(form_row(t("Days"), day_row.into_any_element())),
                    )
                    .child(divider())
                    .child(div().flex().flex_col().gap(px(4.0)).child(catch_up).child(dim(t(
                        "Runs a schedule or \"once at\" trigger once if its time passed while Blockwork was closed or the computer was asleep (up to a week back).",
                    ))));
            }
            _ => {
                let restricted = !permissions.is_null();
                let switch = w(
                    "restricted",
                    Widget::Switch {
                        name: t("Ask before risky actions"),
                        checked: restricted,
                        enabled: true,
                    },
                    self,
                    cx,
                );
                column = column.gap(px(12.0)).child(switch).child(dim(if restricted {
                    t("Ticked abilities are allowed. The rest show a dialog the first time the macro tries them.")
                } else {
                    t("This macro may do anything its blocks say. Imported macros ask first until you allow them.")
                }));
                if restricted {
                    let allowed: Vec<&str> = permissions
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .collect();
                    for (kind, label) in ABILITIES {
                        let check = w(
                            &format!("ability:{kind}"),
                            Widget::Check {
                                text: t(label),
                                checked: allowed.contains(&kind),
                                enabled: true,
                            },
                            self,
                            cx,
                        );
                        column = column.child(check);
                    }
                }
            }
        }
        body.gap(px(16.0)).child(tabs).child(
            div()
                .id(("macro-settings", tab))
                .flex_1()
                .min_h_0()
                .list_scroll_y_with_scale(
                    window,
                    cx,
                    self.state
                        .as_ref()
                        .map_or(1.0, |state| state.animation_speed),
                )
                .child(column),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conditions_keep_what_did_not_change() {
        let settings = json!({"only_in_window": "kate", "power": "OnBattery",
            "active_from": "08:00", "active_until": "", "active_days": 62});
        let (command, args) = conditions(
            &settings,
            Change {
                days: Some(0),
                ..Default::default()
            },
        );
        assert_eq!(command, "set_macro_conditions");
        assert_eq!(
            args,
            json!({"onlyInWindow": "kate", "power": "OnBattery", "activeFrom": "08:00",
                "activeUntil": "", "activeDays": 0})
        );
        let (_, args) = conditions(&json!({}), Change::default());
        assert_eq!(args["power"], "Any");
    }

    #[test]
    fn days_and_times_follow_the_qml() {
        assert_eq!(toggle_day(0, 0), Some(0x7e));
        assert_eq!(toggle_day(0x7e, 0), Some(0));
        assert_eq!(toggle_day(1, 0), None);
        assert!(day_selected(0, 3) && !day_selected(2, 0));
        assert_eq!(stamp("9:05 pm").as_deref(), Some("21:05"));
        assert_eq!(stamp("later"), None);
        assert_eq!(count("12", 86400), Some(12));
        assert_eq!(count("-1", 86400), None);
    }
}
