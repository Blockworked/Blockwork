//! TimePicker.qml: the clock behind the schedule picker's time buttons, and
//! the popup a time or date-and-time slot opens beside its button, with a
//! month calendar for dates.

use blockstitch_gpui::controls::ControlEvent;
use blockstitch_view::controls::{Button, Control};
use chrono::{Datelike, Duration, NaiveDate, Timelike};
use gpui::{
    AnyElement, Context, CursorStyle, FocusHandle, KeyDownEvent, MouseButton, Window, anchored,
    div, point, prelude::*, px,
};
use serde_json::{Value, json};

use crate::Shell;
use crate::block_dialogs::label;
use crate::dialog_controls::button;
use crate::frame;
use crate::schedule::now;

/// A calendar's chosen day and the month it shows. Months count from 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Day {
    pub year: i32,
    pub month: u32,
    pub day: u32,
    pub shown_year: i32,
    pub shown_month: u32,
}

impl Day {
    /// `setDate`: out-of-range days roll over like `new Date(y, m, d)`.
    pub fn new(year: i32, month: u32, day: u32) -> Self {
        let first = NaiveDate::from_ymd_opt(year, month.clamp(1, 12), 1).unwrap_or(NaiveDate::MIN)
            + Duration::days(i64::from(day.max(1)) - 1);
        Day {
            year: first.year(),
            month: first.month(),
            day: first.day(),
            shown_year: first.year(),
            shown_month: first.month(),
        }
    }

    /// `shiftMonth`: the month shown moves, the chosen day stays.
    pub fn shift(mut self, by: i32) -> Self {
        let n = self.shown_year * 12 + self.shown_month as i32 - 1 + by;
        self.shown_year = n.div_euclid(12);
        self.shown_month = n.rem_euclid(12) as u32 + 1;
        self
    }
}

/// The open time picker: the hour and minute shown so far, and the day.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clock {
    pub hour: u32,
    pub minute: u32,
    pub date: Option<Day>,
}

/// Who a clock answers to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Owner {
    Schedule,
    Slot,
}

/// A time or date-and-time slot's popup.
pub struct SlotTime {
    /// `edit_value_field`'s location.
    pub location: Value,
    pub clock: Clock,
    /// The slot's button in window pixels.
    pub anchor: (f64, f64, f64, f64),
    pub focus: FocusHandle,
}

/// `Schedules.stamp` and `dateTimeStamp`.
pub fn stamp(clock: &Clock) -> String {
    let time = format!("{:02}:{:02}", clock.hour, clock.minute);
    match clock.date {
        Some(d) => format!("{}-{:02}-{:02} {time}", d.year, d.month, d.day),
        None => time,
    }
}

/// `openFor`: what a slot's text opens at. A time that doesn't read is 09:00;
/// a date that doesn't read is the next whole hour.
pub fn opened(text: &str, with_date: bool, at: chrono::NaiveDateTime) -> Clock {
    if !with_date {
        let (hour, minute) = crate::display::parse_time(text).unwrap_or((9, 0));
        return Clock {
            hour,
            minute,
            date: None,
        };
    }
    let (y, mo, d, h, mi) = crate::display::parse_date_time(text).unwrap_or_else(|| {
        let soon = at + Duration::hours(1);
        (soon.year() as u32, soon.month(), soon.day(), soon.hour(), 0)
    });
    Clock {
        hour: h.min(23),
        minute: mi.min(59),
        date: Some(Day::new(y as i32, mo, d)),
    }
}

/// The days in `month` of `year`.
fn month_length(year: i32, month: u32) -> u32 {
    let next = if month == 12 {
        NaiveDate::from_ymd_opt(year + 1, 1, 1)
    } else {
        NaiveDate::from_ymd_opt(year, month + 1, 1)
    };
    next.and_then(|n| n.pred_opt()).map_or(30, |d| d.day())
}

/// The popup's size, for placing it before it lays out.
fn popup_size(with_date: bool, twelve: bool) -> (f64, f64) {
    let hours = if twelve { 64.0 } else { 132.0 };
    let clock = 104.0 + 12.0 + 14.0 + 12.0 + hours + 12.0 + 14.0 + 12.0 + 64.0;
    let width = if with_date {
        248.0 + 37.0 + 262.0
    } else {
        248.0
    };
    (width + 28.0, clock + 12.0 + 32.0 + 28.0)
}

/// `openAt`: below the button (above it when there's no room), kept 8 px
/// inside the window.
pub fn place(anchor: (f64, f64, f64, f64), size: (f64, f64), window: (f64, f64)) -> (f64, f64) {
    let (ax, ay, _, ah) = anchor;
    let (w, h) = size;
    let x = ax.min(window.0 - w - 8.0).max(8.0);
    let below = ay + ah + 6.0;
    let y = if below + h + 8.0 <= window.1 {
        below
    } else {
        (ay - h - 6.0).max(8.0)
    };
    (x, y)
}

impl Shell {
    /// Opens the time popup for a slot, beside its button.
    pub(crate) fn open_slot_time(
        &mut self,
        location: Value,
        text: &str,
        with_date: bool,
        anchor: (f64, f64, f64, f64),
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        self.block.controls = None;
        self.block.time = Some(SlotTime {
            location,
            clock: opened(text, with_date, now()),
            anchor,
            focus,
        });
        cx.notify();
    }

    /// Changes the clock `owner` shows.
    pub(crate) fn set_clock(&mut self, owner: Owner, c: Clock, cx: &mut Context<Self>) {
        match owner {
            Owner::Schedule => self.edit_picker(cx, |p| p.clock = Some(c)),
            Owner::Slot => {
                if let Some(t) = self.block.time.as_mut() {
                    t.clock = c;
                }
                cx.notify();
            }
        }
    }

    fn close_slot_time(&mut self, accept: bool, cx: &mut Context<Self>) {
        let Some(t) = self.block.time.take() else {
            return;
        };
        if accept && !t.location.is_null() {
            self.request(
                "edit_value_field",
                json!({"location": t.location, "text": stamp(&t.clock)}),
                cx,
            );
        }
        cx.notify();
    }

    /// The slot popup's Now, Cancel and Set.
    pub(crate) fn time_control(
        &mut self,
        control: &str,
        event: &ControlEvent,
        cx: &mut Context<Self>,
    ) {
        if *event != ControlEvent::Clicked {
            return;
        }
        match control {
            "now" => {
                if let Some(t) = self.block.time.as_mut() {
                    t.clock = now_clock(t.clock);
                }
                cx.notify();
            }
            "set" => self.close_slot_time(true, cx),
            _ => self.close_slot_time(false, cx),
        }
    }

    /// The slot popup over the page, closed by a press outside it or Escape.
    pub(crate) fn slot_time_popup(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let (clock, anchor, focus) = {
            let t = self.block.time.as_ref()?;
            (t.clock, t.anchor, t.focus.clone())
        };
        let twelve = self.labels().clock_12h;
        let viewport = window.viewport_size();
        let (x, y) = place(
            anchor,
            popup_size(clock.date.is_some(), twelve),
            (
                f64::from(f32::from(viewport.width)),
                f64::from(f32::from(viewport.height)),
            ),
        );
        let panel = self
            .clock_panel(clock, Owner::Slot, window, cx)
            .track_focus(&focus)
            .on_key_down(cx.listener(|shell, event: &KeyDownEvent, _, cx| {
                match event.keystroke.key.as_str() {
                    "escape" => shell.close_slot_time(false, cx),
                    "enter" => shell.close_slot_time(true, cx),
                    _ => return,
                }
                cx.stop_propagation();
            }));
        Some(
            div()
                .id("slot-time")
                .absolute()
                .top_0()
                .left_0()
                .size_full()
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|shell, _, _, cx| shell.close_slot_time(false, cx)),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|shell, _, _, cx| shell.close_slot_time(false, cx)),
                )
                .child(
                    anchored()
                        .position(point(px(x as f32), px(y as f32)))
                        .snap_to_window_with_margin(px(8.0))
                        .child(panel),
                )
                .into_any_element(),
        )
    }

    /// TimePicker.qml's content: the clock, the calendar beside it for a
    /// date, and Now, Cancel and Set.
    pub(crate) fn clock_panel(
        &mut self,
        clock: Clock,
        owner: Owner,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Stateful<gpui::Div> {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |s: &str| blockwork_client::i18n::translate(&locale, "TimePicker", s).to_owned();
        let key = |k: &str| match owner {
            Owner::Schedule => format!("bd:sched:clock_{k}"),
            Owner::Slot => format!("bd:time:{k}"),
        };
        let small_button = |text: String, flat: bool, primary: bool| {
            Control::Button(Button {
                flat,
                primary,
                implicit_height: Some(32.0),
                ..button(text, "")
            })
        };
        let now_b = self.block_control_widget(
            &key("now"),
            small_button(t("Now"), true, false),
            None,
            window,
            cx,
        );
        let cancel = self.block_control_widget(
            &key("cancel"),
            small_button(t("Cancel"), false, false),
            None,
            window,
            cx,
        );
        let set_b = self.block_control_widget(
            &key("set"),
            small_button(t("Set"), false, true),
            None,
            window,
            cx,
        );
        let twelve = self.labels().clock_12h;
        let pad = |n: u32| format!("{n:02}");
        let hour_label = |h: u32| {
            if twelve {
                (if h % 12 == 0 { 12 } else { h % 12 }).to_string()
            } else {
                pad(h)
            }
        };
        let set = move |c: Clock| {
            move |shell: &mut Shell,
                  _: &gpui::ClickEvent,
                  _: &mut Window,
                  cx: &mut Context<Shell>| { shell.set_clock(owner, c, cx) }
        };
        let nudge = |id: &'static str, icon: &str, c: Clock| {
            div()
                .id(id)
                .w(px(64.0))
                .h(px(22.0))
                .rounded(px(5.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor(CursorStyle::PointingHand)
                .hover(|s| s.bg(kit.c("hover")))
                .child(frame::icon(&kit, icon, 16.0, "textDim"))
                .on_click(cx.listener(set(c)))
        };
        let part = |text: String| {
            div()
                .w(px(64.0))
                .h(px(52.0))
                .rounded(px(8.0))
                .border_1()
                .bg(kit.c("field"))
                .border_color(kit.c("border"))
                .flex()
                .items_center()
                .justify_center()
                .child(label(&kit, text, 30.0, 600, "text"))
        };
        let step = |c: Clock, hour: bool, by: i32| {
            let mut c = c;
            if hour {
                c.hour = ((c.hour as i32 + by).rem_euclid(24)) as u32;
            } else {
                c.minute = ((c.minute as i32 + by).rem_euclid(60)) as u32;
            }
            c
        };
        let column = |hour: bool, text: String| {
            div()
                .flex()
                .flex_col()
                .gap(px(4.0))
                .child(nudge(
                    if hour { "hour_up" } else { "minute_up" },
                    "chevron-up",
                    step(clock, hour, 1),
                ))
                .child(part(text))
                .child(nudge(
                    if hour { "hour_down" } else { "minute_down" },
                    "chevron-down",
                    step(clock, hour, -1),
                ))
        };
        let dots = div()
            .w(px(6.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(div().size(px(6.0)).rounded_full().bg(kit.c("textDim")))
            .child(div().size(px(6.0)).rounded_full().bg(kit.c("textDim")));
        let mut header = div()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(10.0))
            .child(column(true, hour_label(clock.hour)))
            .child(dots)
            .child(column(false, pad(clock.minute)));
        if twelve {
            let mut meridiem = div().flex().flex_col().gap(px(4.0));
            for (i, text) in ["AM", "PM"].into_iter().enumerate() {
                let on = (clock.hour >= 12) == (i == 1);
                let flipped = Clock {
                    hour: (clock.hour + 12) % 24,
                    ..clock
                };
                meridiem = meridiem.child(
                    div()
                        .id(("meridiem", i))
                        .w(px(50.0))
                        .h(px(30.0))
                        .rounded(px(6.0))
                        .border_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor(CursorStyle::PointingHand)
                        .bg(kit.c(if on { "accent" } else { "field" }))
                        .border_color(kit.c(if on { "accentHover" } else { "border" }))
                        .child(label(
                            &kit,
                            text.into(),
                            13.0,
                            if on { 600 } else { 400 },
                            if on { "#ffffff" } else { "text" },
                        ))
                        .when(!on, |d| d.on_click(cx.listener(set(flipped)))),
                );
            }
            header = header.child(meridiem);
        }
        let grid = |values: Vec<u32>, labels: Vec<String>, current: u32, hour: bool| {
            let mut g = div().w(px(248.0)).flex().flex_wrap().gap(px(4.0));
            for (i, (v, text)) in values.into_iter().zip(labels).enumerate() {
                let chosen = v == current;
                let c = if hour {
                    Clock { hour: v, ..clock }
                } else {
                    Clock { minute: v, ..clock }
                };
                g = g.child(
                    div()
                        .id((if hour { "hour" } else { "minute" }, i))
                        .w(px(38.0))
                        .h(px(30.0))
                        .rounded(px(6.0))
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor(CursorStyle::PointingHand)
                        .bg(kit.c(if chosen { "accent" } else { "field" }))
                        .when(!chosen, |d| d.hover(|s| s.bg(kit.c("hover"))))
                        .child(label(
                            &kit,
                            text,
                            13.0,
                            if chosen { 600 } else { 400 },
                            if chosen { "#ffffff" } else { "text" },
                        ))
                        .on_click(cx.listener(set(c))),
                );
            }
            g
        };
        let hours: Vec<u32> = if twelve {
            (0..12)
                .map(|i| i + if clock.hour >= 12 { 12 } else { 0 })
                .collect()
        } else {
            (0..24).collect()
        };
        let hour_labels = hours.iter().map(|h| hour_label(*h)).collect();
        let minutes: Vec<u32> = (0..12).map(|i| i * 5).collect();
        let minute_labels = minutes.iter().map(|m| pad(*m)).collect();
        let small = |text: String| label(&kit, text, 11.0, 500, "textDim");
        let clock_column = div()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(header)
            .child(small(t("Hour")))
            .child(grid(hours, hour_labels, clock.hour, true))
            .child(small(t("Minute")))
            .child(grid(minutes, minute_labels, clock.minute, false));
        let top = match clock.date {
            Some(day) => div()
                .flex()
                .gap(px(18.0))
                .child(self.calendar(clock, day, owner, cx))
                .child(div().w(px(1.0)).bg(kit.c("borderSoft")))
                .child(clock_column),
            None => clock_column,
        };
        div()
            .id("clock")
            .occlude()
            .p(px(14.0))
            .rounded(px(10.0))
            .border_1()
            .bg(kit.c("panelRaised"))
            .border_color(kit.c("border"))
            .shadow_md()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(top)
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(now_b)
                    .child(div().flex_1())
                    .child(cancel)
                    .child(set_b),
            )
    }

    /// TimePicker.qml's Calendar: a month of days, today ringed, past days dimmed.
    fn calendar(&self, clock: Clock, day: Day, owner: Owner, cx: &mut Context<Self>) -> gpui::Div {
        let kit = self.kit.clone();
        let locale = self.locale();
        let s =
            |text: &str| blockwork_client::i18n::translate(locale, "Schedules", text).to_owned();
        let tp =
            |text: &str| blockwork_client::i18n::translate(locale, "TimePicker", text).to_owned();
        const MONTHS: [&str; 12] = [
            "January",
            "February",
            "March",
            "April",
            "May",
            "June",
            "July",
            "August",
            "September",
            "October",
            "November",
            "December",
        ];
        const WEEKDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
        let (cell, gap, row_h) = (34.0f32, 4.0f32, 30.0f32);
        let width = 7.0 * cell + 6.0 * gap;
        let today = now().date();
        let first = NaiveDate::from_ymd_opt(day.shown_year, day.shown_month, 1).unwrap_or(today);
        let lead = first.weekday().num_days_from_sunday();
        let length = month_length(day.shown_year, day.shown_month);
        let arrow = |by: i32| {
            let shifted = Clock {
                date: Some(day.shift(by)),
                ..clock
            };
            let name = if by > 0 {
                tp("Next month")
            } else {
                tp("Previous month")
            };
            div()
                .id(("month", (by + 1) as usize))
                .role(gpui::Role::Button)
                .aria_label(name)
                .size(px(32.0))
                .rounded(px(6.0))
                .flex()
                .items_center()
                .justify_center()
                .cursor(CursorStyle::PointingHand)
                .hover(|s| s.bg(kit.c("hover")))
                .child(frame::icon(
                    &kit,
                    if by > 0 {
                        "chevron-right"
                    } else {
                        "chevron-left"
                    },
                    16.0,
                    "textDim",
                ))
                .on_click(cx.listener(move |shell, _, _, cx| shell.set_clock(owner, shifted, cx)))
        };
        let title = format!(
            "{} {}",
            s(MONTHS[(day.shown_month as usize).saturating_sub(1) % 12]),
            day.shown_year
        );
        let head = div()
            .w(px(width))
            .h(px(32.0))
            .flex()
            .items_center()
            .justify_between()
            .child(arrow(-1))
            .child(label(&kit, title, 15.0, 600, "text"))
            .child(arrow(1));
        let mut names = div().flex().gap(px(gap));
        for d in WEEKDAYS {
            names = names.child(div().w(px(cell)).flex().justify_center().child(label(
                &kit,
                s(d),
                11.0,
                600,
                "textDim",
            )));
        }
        let mut days = div()
            .relative()
            .w(px(width))
            .h(px(6.0 * (row_h + gap) - gap));
        for i in 0..length {
            let slot = lead + i;
            let date = NaiveDate::from_ymd_opt(day.shown_year, day.shown_month, i + 1);
            let chosen =
                day.year == day.shown_year && day.month == day.shown_month && day.day == i + 1;
            let is_today = date == Some(today);
            let past = date.is_some_and(|d| d < today);
            let picked = Clock {
                date: Some(Day {
                    year: day.shown_year,
                    month: day.shown_month,
                    day: i + 1,
                    ..day
                }),
                ..clock
            };
            days = days.child(
                div()
                    .id(("day", i as usize))
                    .absolute()
                    .left(px((slot % 7) as f32 * (cell + gap)))
                    .top(px((slot / 7) as f32 * (row_h + gap)))
                    .w(px(cell))
                    .h(px(row_h))
                    .rounded(px(6.0))
                    .border_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .cursor(CursorStyle::PointingHand)
                    .bg(kit.c(if chosen { "accent" } else { "field" }))
                    .border_color(if is_today && !chosen {
                        kit.c("accent")
                    } else {
                        gpui::transparent_black()
                    })
                    .when(!chosen, |d| d.hover(|s| s.bg(kit.c("hover"))))
                    .child(label(
                        &kit,
                        (i + 1).to_string(),
                        13.0,
                        if chosen || is_today { 600 } else { 400 },
                        if chosen {
                            "#ffffff"
                        } else if past {
                            "textDim"
                        } else {
                            "text"
                        },
                    ))
                    .on_click(cx.listener(move |shell, event: &gpui::ClickEvent, _, cx| {
                        shell.set_clock(owner, picked, cx);
                        if owner == Owner::Slot && event.click_count() >= 2 {
                            shell.close_slot_time(true, cx);
                        }
                    })),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(head)
            .child(names)
            .child(days)
    }
}

/// "Now": this minute, and today for a date.
fn now_clock(c: Clock) -> Clock {
    let n = now();
    Clock {
        hour: n.hour(),
        minute: n.minute(),
        date: c.date.map(|_| Day::new(n.year(), n.month(), n.day())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: i32, mo: u32, d: u32, h: u32, m: u32) -> chrono::NaiveDateTime {
        NaiveDate::from_ymd_opt(y, mo, d)
            .unwrap()
            .and_hms_opt(h, m, 0)
            .unwrap()
    }

    #[test]
    fn slots_open_and_stamp_like_qt() {
        let now = at(2026, 12, 31, 23, 40);
        let t = opened("9:30 pm", false, now);
        assert_eq!((t.hour, t.minute, t.date), (21, 30, None));
        assert_eq!(stamp(&t), "21:30");
        assert_eq!(stamp(&opened("", false, now)), "09:00");
        // Not a date yet: the next whole hour, across the year.
        let d = opened("soon", true, now);
        assert_eq!(stamp(&d), "2027-01-01 00:00");
        let d = opened("2026-02-03 07:05", true, now);
        assert_eq!(stamp(&d), "2026-02-03 07:05");
        assert_eq!(d.date.unwrap().shift(-2).shown_month, 12);
        assert_eq!(d.date.unwrap().shift(-2).shown_year, 2025);
        assert_eq!(Day::new(2026, 2, 30).day, 2);
        assert_eq!(month_length(2028, 2), 29);
    }

    #[test]
    fn popups_open_below_or_above_the_slot() {
        assert_eq!(
            place((100.0, 50.0, 80.0, 20.0), (276.0, 400.0), (1200.0, 800.0)),
            (100.0, 76.0)
        );
        assert_eq!(
            place((1100.0, 600.0, 80.0, 20.0), (276.0, 400.0), (1200.0, 800.0)),
            (916.0, 194.0)
        );
    }
}
