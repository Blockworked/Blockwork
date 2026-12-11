//! SchedulePicker.qml: builds an "on schedule" block's cron expression from
//! plain choices, and TimePicker.qml's clock for its time buttons.

use blockstitch_gpui::controls::ControlEvent;
use blockstitch_view::controls::{Button, Check, Combo, Control, Field};
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, Timelike};
use gpui::{
    AnyElement, Bounds, Context, CursorStyle, FontWeight, Pixels, Window, anchored, canvas,
    deferred, div, point, prelude::*, px,
};
use serde_json::{Value, json};

use crate::Shell;
use crate::block_dialogs::{BlockDialog, label, line};
use crate::display::{Cron, Labels, range_of, step_of};
use crate::frame;
use crate::dialog_controls::button;

pub const MINUTE_STEPS: [u32; 11] = [1, 2, 3, 4, 5, 6, 10, 12, 15, 20, 30];
pub const HOUR_STEPS: [u32; 7] = [1, 2, 3, 4, 6, 8, 12];
const WEEKDAY_KEYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];
/// Mon to Fri, Sunday first like cron.
const WORKDAYS: [bool; 7] = [false, true, true, true, true, true, false];
/// The panes' shared height, so switching modes keeps the dialog's size.
const PANE: f64 = 196.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Repeat,
    Daily,
    Monthly,
    Custom,
}

pub const MODES: [(Mode, &str); 4] = [
    (Mode::Repeat, "Repeat"),
    (Mode::Daily, "At a time"),
    (Mode::Monthly, "Monthly"),
    (Mode::Custom, "Custom"),
];

/// The open time picker: the hour and minute shown so far.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Clock {
    pub hour: u32,
    pub minute: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Picker {
    /// The slot the expression goes to (`edit_value_field`'s location).
    pub location: Value,
    pub mode: Mode,
    pub every: u32,
    pub hours: bool,
    pub windowed: bool,
    pub from_hour: u32,
    pub to_hour: u32,
    pub hour: u32,
    pub minute: u32,
    pub month_day: u32,
    pub days: [bool; 7],
    pub custom: String,
    pub show_help: bool,
    pub clock: Option<Clock>,
}

fn number(part: &str) -> bool {
    !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit())
}

impl Picker {
    /// `openWith`: reads `text` into the choices; what they can't show opens as cron text.
    pub fn open_with(location: Value, text: &str) -> Self {
        let t = text.trim();
        let mut p = Picker {
            location,
            mode: Mode::Custom,
            every: 15,
            hours: false,
            windowed: false,
            from_hour: 9,
            to_hour: 17,
            hour: 9,
            minute: 0,
            month_day: 1,
            days: WORKDAYS,
            custom: t.to_owned(),
            show_help: false,
            clock: None,
        };
        if t.is_empty() {
            p.mode = Mode::Daily;
            return p;
        }
        let Some(c) = Cron::parse(t) else {
            return p;
        };
        let [m, h, dom, mon, dow] = [0, 1, 2, 3, 4].map(|i| c.parts[i].as_str());
        let day_set = [0, 1, 2, 3, 4, 5, 6].map(|d| c.weekday.contains(&d));
        let range = range_of(h);
        if dom == "*" && mon == "*" {
            let (minute_step, hour_step) = (step_of(m), step_of(h));
            if minute_step > 0
                && MINUTE_STEPS.contains(&minute_step)
                && (h == "*" || range.is_some_and(|r| r.1 < 23))
            {
                p.mode = Mode::Repeat;
                p.hours = false;
                p.every = minute_step;
                p.days = day_set;
                p.windowed = range.is_some();
                if let Some((lo, hi)) = range {
                    p.from_hour = lo;
                    p.to_hour = hi + 1;
                }
            } else if m == "0" && hour_step > 0 && HOUR_STEPS.contains(&hour_step) {
                p.mode = Mode::Repeat;
                p.hours = true;
                p.every = hour_step;
                p.windowed = false;
                p.days = day_set;
            } else if let Some((lo, hi)) = range.filter(|r| m == "0" && r.1 < 23) {
                p.mode = Mode::Repeat;
                p.hours = true;
                p.every = 1;
                p.windowed = true;
                p.from_hour = lo;
                p.to_hour = hi + 1;
                p.days = day_set;
            } else if number(m) && number(h) {
                p.mode = Mode::Daily;
                p.hour = h.parse().unwrap_or(9);
                p.minute = m.parse().unwrap_or(0);
                p.days = day_set;
            }
        } else if number(m) && number(h) && number(dom) && mon == "*" && dow == "*" {
            p.mode = Mode::Monthly;
            p.hour = h.parse().unwrap_or(9);
            p.minute = m.parse().unwrap_or(0);
            p.month_day = dom.parse().unwrap_or(1);
        }
        p
    }

    fn days_part(&self) -> Option<String> {
        let on: Vec<usize> = (0..7).filter(|d| self.days[*d]).collect();
        match on.len() {
            0 => None,
            7 => Some("*".into()),
            _ if on == [1, 2, 3, 4, 5] => Some("mon-fri".into()),
            _ => {
                // Monday first, so weekends read "sat,sun".
                let mut on = on;
                on.sort_by_key(|d| (d + 6) % 7);
                Some(
                    on.iter()
                        .map(|d| WEEKDAY_KEYS[*d])
                        .collect::<Vec<_>>()
                        .join(","),
                )
            }
        }
    }

    pub fn no_days(&self) -> bool {
        matches!(self.mode, Mode::Repeat | Mode::Daily) && !self.days.contains(&true)
    }

    pub fn expression(&self) -> String {
        if self.mode == Mode::Custom {
            return self.custom.trim().to_owned();
        }
        let Some(days) = self.days_part().filter(|_| !self.no_days()) else {
            return String::new();
        };
        let (m, h) = (self.minute, self.hour);
        match self.mode {
            Mode::Monthly => format!("{m} {h} {} * *", self.month_day),
            Mode::Daily => format!("{m} {h} * * {days}"),
            _ => {
                let span = if self.windowed {
                    format!("{}-{}", self.from_hour, self.to_hour.saturating_sub(1))
                } else {
                    "*".into()
                };
                let every = |unit: &str| {
                    if self.every == 1 {
                        unit.to_owned()
                    } else {
                        format!("{unit}/{}", self.every)
                    }
                };
                if !self.hours {
                    format!("{} {span} * * {days}", every("*"))
                } else if self.windowed {
                    format!("0 {} * * {days}", every(&span))
                } else {
                    format!("0 {} * * {days}", every("*"))
                }
            }
        }
    }

    pub fn valid(&self, now: NaiveDateTime) -> bool {
        !next_runs(&self.expression(), 1, now).is_empty()
    }

    /// Switches mode; Custom starts from what the choices made, as clicking it does.
    pub fn set_mode(&mut self, mode: Mode, now: NaiveDateTime) {
        if mode == Mode::Custom && self.mode != Mode::Custom && self.valid(now) {
            self.custom = self.expression();
        }
        self.mode = mode;
    }

    pub fn set_unit(&mut self, hours: bool) {
        self.hours = hours;
        let steps: &[u32] = if hours { &HOUR_STEPS } else { &MINUTE_STEPS };
        if !steps.contains(&self.every) {
            self.every = steps[0];
        }
    }

    pub fn set_from(&mut self, hour: u32) {
        self.from_hour = hour;
        if self.to_hour <= hour {
            self.to_hour = hour + 1;
        }
    }

    pub fn set_to(&mut self, hour: u32) {
        self.to_hour = hour;
        if self.from_hour >= hour {
            self.from_hour = hour.saturating_sub(1);
        }
    }

    /// What Use schedule sends, when the schedule reads and runs.
    pub fn accept(&self, now: NaiveDateTime) -> Option<(&'static str, Value)> {
        self.valid(now).then(|| {
            (
                "edit_value_field",
                json!({"location": self.location, "text": self.expression()}),
            )
        })
    }
}

/// `Schedules.dayMatches`: with both day fields set, either one will do.
fn day_matches(c: &Cron, date: NaiveDate) -> bool {
    let d = c.day.contains(&date.day());
    let w = c.weekday.contains(&date.weekday().num_days_from_sunday());
    let (days, weekdays) = (!c.parts[2].starts_with('*'), !c.parts[4].starts_with('*'));
    if days && weekdays { d || w } else { d && w }
}

/// `Schedules.nextRuns`: the next `count` runs after `from`, up to five years on.
pub fn next_runs(text: &str, count: usize, from: NaiveDateTime) -> Vec<NaiveDateTime> {
    let Some(c) = Cron::parse(text.trim()) else {
        return vec![];
    };
    let mut out = vec![];
    let mut day = from.date();
    for _ in 0..366 * 5 {
        if out.len() >= count {
            break;
        }
        if c.month.contains(&day.month()) && day_matches(&c, day) {
            for h in &c.hour {
                for m in &c.minute {
                    if let Some(at) = day.and_hms_opt(*h, *m, 0)
                        && at > from
                        && out.len() < count
                    {
                        out.push(at);
                    }
                }
            }
        }
        day += Duration::days(1);
    }
    out
}

/// `Schedules.runLabel`: "today 09:30", "Tue 09:30", or the date when further off.
pub fn run_label(at: NaiveDateTime, now: NaiveDateTime, labels: &Labels) -> String {
    let days = (at.date() - now.date()).num_days();
    let time = labels.clock(at.hour(), at.minute());
    let tr = |s: &'static str| blockwork_client::i18n::translate(labels.locale, "Schedules", s);
    match days {
        0 => tr("today %1").replace("%1", &time),
        1 => tr("tomorrow %1").replace("%1", &time),
        2..=6 => format!(
            "{} {time}",
            labels.weekday_short(at.weekday().num_days_from_sunday())
        ),
        _ => format!("{} {time}", at.format("%-d %b %Y")),
    }
}

pub fn now() -> NaiveDateTime {
    chrono::Local::now().naive_local()
}

/// The summary box's height: the line it reads, the next runs and the expression.
pub fn summary_height(picker: &Picker, kit: &blockstitch_gpui::controls::Kit, width: f64) -> f64 {
    let measure = kit.painter().measure;
    let valid = picker.valid(now());
    let mut rows = vec![line(kit, 13.0, 600).max(measure.wrapped("Runs", 13.0, 600, width).1)];
    if valid {
        rows.push(line(kit, 12.0, 400));
        if picker.mode != Mode::Custom {
            rows.push(mono_line(kit));
        }
    }
    rows.iter().sum::<f64>() + 4.0 * (rows.len() - 1) as f64 + 20.0
}

fn mono_line(kit: &blockstitch_gpui::controls::Kit) -> f64 {
    let _ = kit;
    14.0
}

/// The dialog's content height: modes, the pane and the summary.
pub fn content_height(picker: &Picker, kit: &blockstitch_gpui::controls::Kit, width: f64) -> f64 {
    38.0 + 16.0 + PANE + 16.0 + summary_height(picker, kit, width - 24.0)
}

fn combo(labels: Vec<String>, current: usize, enabled: bool) -> Control {
    Control::Combo(Combo {
        model: labels,
        current_index: current,
        enabled,
        font_size: Some(13.0),
        ..Default::default()
    })
}

impl Shell {
    fn picker_mut(&mut self) -> Option<&mut Picker> {
        match self.block_dialog_mut()? {
            BlockDialog::Schedule(p) => Some(p),
            _ => None,
        }
    }

    /// Changes the open schedule picker, then its frame follows.
    fn edit_picker(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Picker)) {
        if let Some(p) = self.picker_mut() {
            f(p);
        }
        self.refresh_block_dialog(cx);
    }

    pub(crate) fn schedule_control(
        &mut self,
        control: &str,
        event: &ControlEvent,
        cx: &mut Context<Self>,
    ) {
        let Some(p) = self.picker_mut().cloned() else {
            return;
        };
        let steps: &[u32] = if p.hours { &HOUR_STEPS } else { &MINUTE_STEPS };
        match (control, event) {
            ("every", ControlEvent::Selected(i)) => {
                let v = steps.get(*i).copied().unwrap_or(1);
                self.edit_picker(cx, |p| p.every = v)
            }
            ("unit", ControlEvent::Selected(i)) => self.edit_picker(cx, |p| p.set_unit(*i == 1)),
            ("window", ControlEvent::Toggled(on)) => self.edit_picker(cx, |p| p.windowed = *on),
            ("from", ControlEvent::Selected(i)) => self.edit_picker(cx, |p| p.set_from(*i as u32)),
            ("to", ControlEvent::Selected(i)) => self.edit_picker(cx, |p| p.set_to(*i as u32 + 1)),
            ("month_day", ControlEvent::Selected(i)) => {
                self.edit_picker(cx, |p| p.month_day = *i as u32 + 1)
            }
            ("custom", ControlEvent::Edited(text)) => {
                let text = text.clone();
                self.edit_picker(cx, |p| p.custom = text)
            }
            ("custom", ControlEvent::Accepted) => {
                if p.valid(now()) {
                    self.finish_block_dialog(0, cx);
                }
            }
            ("help", ControlEvent::Clicked) => self.edit_picker(cx, |p| p.show_help = !p.show_help),
            ("time", ControlEvent::Clicked) => self.edit_picker(cx, |p| {
                p.clock = Some(Clock {
                    hour: p.hour,
                    minute: p.minute,
                })
            }),
            ("days_all", ControlEvent::Clicked) => self.edit_picker(cx, |p| p.days = [true; 7]),
            ("days_work", ControlEvent::Clicked) => self.edit_picker(cx, |p| p.days = WORKDAYS),
            ("days_end", ControlEvent::Clicked) => self.edit_picker(cx, |p| {
                p.days = [true, false, false, false, false, false, true]
            }),
            ("clock_now", ControlEvent::Clicked) => {
                let n = now();
                self.edit_picker(cx, |p| {
                    p.clock = Some(Clock {
                        hour: n.hour(),
                        minute: n.minute(),
                    })
                })
            }
            ("clock_cancel", ControlEvent::Clicked) => self.edit_picker(cx, |p| p.clock = None),
            ("clock_set", ControlEvent::Clicked) => self.edit_picker(cx, |p| {
                if let Some(c) = p.clock.take() {
                    p.hour = c.hour;
                    p.minute = c.minute;
                }
            }),
            _ => {}
        }
    }

    pub(crate) fn schedule_body(
        &mut self,
        picker: Picker,
        width: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let kit = self.kit.clone();
        let labels_locale = self.locale().to_owned();
        let t = |s: &str| {
            blockwork_client::i18n::translate(&labels_locale, "SchedulePicker", s).to_owned()
        };
        let moment = now();
        let valid = picker.valid(moment);
        let expression = picker.expression();
        let (summary, upcoming) = {
            let labels = self.labels();
            let summary = if valid {
                t("Runs %1").replace(
                    "%1",
                    &labels
                        .describe(&expression)
                        .unwrap_or_else(|| expression.clone()),
                )
            } else if picker.no_days() {
                t("Pick at least one day.").into()
            } else if !expression.is_empty() {
                t("Blockwork can't read that schedule, or it never runs.").into()
            } else {
                t("Type a schedule.").into()
            };
            let upcoming: Vec<String> = next_runs(&expression, 3, moment)
                .into_iter()
                .map(|at| run_label(at, moment, &labels))
                .collect();
            (summary, upcoming)
        };
        let clock_text = self.labels().clock(picker.hour, picker.minute);
        let hour_labels: Vec<String> = {
            let labels = self.labels();
            (0..25).map(|h| labels.clock(h, 0)).collect()
        };
        let measure_combo = |labels: &[String], current: usize| {
            let text = labels.get(current).map_or("", String::as_str);
            (kit.painter().measure.advance(text, 13.0, 400) + 44.0).max(64.0)
        };

        // The four modes, as separate buttons; the chosen one fills in.
        let tab_w = ((width + 8.0) / MODES.len() as f64 - 8.0).max(0.0);
        let mut modes = div().flex().gap(px(8.0));
        for (mode, text) in MODES {
            let on = picker.mode == mode;
            modes = modes.child(
                div()
                    .id(text)
                    .w(px(tab_w as f32))
                    .h(px(38.0))
                    .rounded(px(8.0))
                    .border_1()
                    .flex()
                    .items_center()
                    .justify_center()
                    .px(px(4.0))
                    .cursor(CursorStyle::PointingHand)
                    .bg(kit.c(if on { "accent" } else { "panelRaised" }))
                    .border_color(kit.c(if on { "accentHover" } else { "border" }))
                    .when(!on, |d| {
                        d.hover(|s| s.bg(kit.c("hover")).border_color(kit.c("accent")))
                    })
                    .child(label(
                        &kit,
                        t(text).into(),
                        13.0,
                        if on { 600 } else { 400 },
                        if on { "#ffffff" } else { "text" },
                    ))
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        shell.edit_picker(cx, |p| p.set_mode(mode, now()))
                    })),
            );
        }

        let phrase = |text: String, dim: bool| {
            div()
                .flex_none()
                .opacity(if dim { 0.45 } else { 1.0 })
                .child(label(&kit, text, 13.0, 400, "text"))
        };
        let row = || div().flex().items_center().gap(px(8.0));
        let mut pane = div().flex().flex_col().gap(px(16.0)).w_full();
        let anchor = self.block.anchor.clone();
        let time_button = |shell: &mut Shell, window: &mut Window, cx: &mut Context<Shell>| {
            let b = Control::Button(Button {
                implicit_height: Some(32.0),
                ..button(clock_text.clone(), "clock")
            });
            let control = shell.block_control_widget("bd:sched:time", b, None, window, cx);
            let anchor = anchor.clone();
            div().relative().flex_none().child(control).child(
                canvas(
                    move |bounds, _, _| anchor.set(Some(bounds)),
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            )
        };
        match picker.mode {
            Mode::Repeat => {
                let steps: Vec<u32> = if picker.hours {
                    HOUR_STEPS.to_vec()
                } else {
                    MINUTE_STEPS.to_vec()
                };
                let step_labels: Vec<String> = steps.iter().map(u32::to_string).collect();
                let current = steps.iter().position(|s| *s == picker.every).unwrap_or(0);
                let w = measure_combo(&step_labels, current);
                let every = self.block_control_widget(
                    "bd:sched:every",
                    combo(step_labels, current, true),
                    Some((w, 32.0)),
                    window,
                    cx,
                );
                let unit = self.block_control_widget(
                    "bd:sched:unit",
                    combo(
                        vec![t("minutes").into(), t("hours").into()],
                        usize::from(picker.hours),
                        true,
                    ),
                    Some((110.0, 32.0)),
                    window,
                    cx,
                );
                let check = self.block_control_widget(
                    "bd:sched:window",
                    Control::Check(Check {
                        text: t("Only between").into(),
                        checked: picker.windowed,
                        enabled: true,
                        ..Default::default()
                    }),
                    None,
                    window,
                    cx,
                );
                let from_labels = hour_labels[..24].to_vec();
                let from_w = measure_combo(&from_labels, picker.from_hour as usize);
                let from = self.block_control_widget(
                    "bd:sched:from",
                    combo(from_labels, picker.from_hour as usize, picker.windowed),
                    Some((from_w, 32.0)),
                    window,
                    cx,
                );
                let to_labels = hour_labels[1..].to_vec();
                let to_index = picker.to_hour.saturating_sub(1) as usize;
                let to_w = measure_combo(&to_labels, to_index);
                let to = self.block_control_widget(
                    "bd:sched:to",
                    combo(to_labels, to_index, picker.windowed),
                    Some((to_w, 32.0)),
                    window,
                    cx,
                );
                let dim = !picker.windowed;
                pane = pane.child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(12.0))
                        .child(
                            row()
                                .child(phrase(t("Every").into(), false))
                                .child(every)
                                .child(unit),
                        )
                        .child(
                            row()
                                .child(check)
                                .child(div().opacity(if dim { 0.45 } else { 1.0 }).child(from))
                                .child(phrase(t("and").into(), dim))
                                .child(div().opacity(if dim { 0.45 } else { 1.0 }).child(to)),
                        ),
                );
            }
            Mode::Daily => {
                let time = time_button(self, window, cx);
                pane = pane.child(row().child(phrase(t("At").into(), false)).child(time));
            }
            Mode::Monthly => {
                let day_labels: Vec<String> = (1..=31).map(|d: u32| d.to_string()).collect();
                let index = picker.month_day.saturating_sub(1) as usize;
                let w = measure_combo(&day_labels, index);
                let day = self.block_control_widget(
                    "bd:sched:month_day",
                    combo(day_labels, index, true),
                    Some((w, 32.0)),
                    window,
                    cx,
                );
                let time = time_button(self, window, cx);
                let mut column = div().flex().flex_col().gap(px(8.0)).child(
                    row()
                        .child(phrase(t("On day").into(), false))
                        .child(day)
                        .child(phrase(t("of every month, at").into(), false))
                        .child(time),
                );
                if picker.month_day > 28 {
                    column = column.child(label(
                        &kit,
                        t("Months without that day are skipped.").into(),
                        12.0,
                        400,
                        "textDim",
                    ));
                }
                pane = pane.child(column);
            }
            Mode::Custom => {
                let field = self.block_control_widget(
                    "bd:sched:custom",
                    Control::Field(Field {
                        mono: true,
                        ..crate::dialog_controls::field(
                            picker.custom.clone(),
                            "*/15 9-17 * * mon-fri",
                        )
                    }),
                    Some((width - 36.0, 0.0)),
                    window,
                    cx,
                );
                let help = self.block_control_widget(
                    "bd:sched:help",
                    Control::Button(Button {
                        flat: !picker.show_help,
                        implicit_width: Some(30.0),
                        implicit_height: Some(30.0),
                        ..button("", "info")
                    }),
                    None,
                    window,
                    cx,
                );
                let mut column = div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(row().gap(px(6.0)).child(field).child(help));
                if picker.show_help {
                    column = column.child(label(
                        &kit,
                        t("Cron format: minute hour day month weekday. Like '0 9 * * mon-fri' (9:00 on weekdays) or '*/15 * * * *' (every 15 minutes).").into(),
                        12.0,
                        400,
                        "textDim",
                    ));
                }
                pane = pane.child(column);
            }
        }
        if matches!(picker.mode, Mode::Repeat | Mode::Daily) {
            let day_w = ((width - 36.0) / 7.0).min(52.0);
            let mut pills = div().flex().gap(px(6.0));
            let labels = self.labels();
            for d in 0..7usize {
                let on = picker.days[d];
                pills = pills.child(
                    div()
                        .id(("day", d))
                        .w(px(day_w as f32))
                        .h(px(34.0))
                        .rounded(px(17.0))
                        .border_1()
                        .flex()
                        .items_center()
                        .justify_center()
                        .cursor(CursorStyle::PointingHand)
                        .bg(kit.c(if on { "accent" } else { "field" }))
                        .border_color(kit.c(if on { "accentHover" } else { "border" }))
                        .when(!on, |s| s.hover(|s| s.bg(kit.c("hover"))))
                        .child(label(
                            &kit,
                            labels.weekday_short(d as u32),
                            12.0,
                            if on { 600 } else { 400 },
                            if on { "#ffffff" } else { "text" },
                        ))
                        .on_click(cx.listener(move |shell, _, _, cx| {
                            shell.edit_picker(cx, |p| p.days[d] = !p.days[d])
                        })),
                );
            }
            let preset = |shell: &mut Shell,
                          key: &str,
                          text: &str,
                          window: &mut Window,
                          cx: &mut Context<Shell>| {
                shell.block_control_widget(
                    key,
                    Control::Button(Button {
                        flat: true,
                        implicit_height: Some(28.0),
                        font_size: Some(12.0),
                        ..button(t(text), "")
                    }),
                    None,
                    window,
                    cx,
                )
            };
            let presets = div()
                .flex()
                .gap(px(6.0))
                .child(preset(self, "bd:sched:days_all", "Every day", window, cx))
                .child(preset(self, "bd:sched:days_work", "Weekdays", window, cx))
                .child(preset(self, "bd:sched:days_end", "Weekends", window, cx));
            pane = pane.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(label(&kit, t("On these days").into(), 13.0, 500, "textDim"))
                    .child(pills)
                    .child(presets),
            );
        }

        // What it comes to.
        let mut summary_col = div().flex().flex_col().gap(px(4.0)).child(
            div()
                .line_height(px(line(&kit, 13.0, 600) as f32))
                .text_size(px(13.0))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(kit.c(if valid { "text" } else { "danger" }))
                .child(summary),
        );
        if !upcoming.is_empty() {
            summary_col = summary_col.child(label(
                &kit,
                t("Next: %1").replace("%1", &upcoming.join(", ")),
                12.0,
                400,
                "textDim",
            ));
        }
        if valid && picker.mode != Mode::Custom {
            summary_col = summary_col.child(
                div()
                    .text_size(px(11.0))
                    .line_height(px(mono_line(&kit) as f32))
                    .font_family("monospace")
                    .text_color(kit.c("textDim"))
                    .opacity(0.8)
                    .child(expression),
            );
        }
        let summary_box = div()
            .w_full()
            .rounded(px(8.0))
            .border_1()
            .bg(kit.c("panelRaised"))
            .border_color(kit.c(if valid { "borderSoft" } else { "danger" }))
            .px(px(12.0))
            .py(px(10.0))
            .child(summary_col);

        let mut body = div()
            .relative()
            .flex()
            .flex_col()
            .gap(px(16.0))
            .child(modes)
            .child(div().h(px(PANE as f32)).w_full().child(pane))
            .child(summary_box);
        if let Some(clock) = picker.clock {
            body = body.child(self.clock_popup(clock, window, cx));
        }
        body
    }

    /// TimePicker.qml's clock, opened below the time button that asked for it.
    fn clock_popup(
        &mut self,
        clock: Clock,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |s: &str| blockwork_client::i18n::translate(&locale, "TimePicker", s).to_owned();
        let now_b = self.block_control_widget(
            "bd:sched:clock_now",
            Control::Button(Button {
                flat: true,
                implicit_height: Some(32.0),
                ..button(t("Now"), "")
            }),
            None,
            window,
            cx,
        );
        let cancel = self.block_control_widget(
            "bd:sched:clock_cancel",
            Control::Button(Button {
                implicit_height: Some(32.0),
                ..button(t("Cancel"), "")
            }),
            None,
            window,
            cx,
        );
        let set_b = self.block_control_widget(
            "bd:sched:clock_set",
            Control::Button(Button {
                primary: true,
                implicit_height: Some(32.0),
                ..button(t("Set"), "")
            }),
            None,
            window,
            cx,
        );
        let twelve = self.labels().clock_12h;
        let at: Option<Bounds<Pixels>> = self.block.anchor.get();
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
                  cx: &mut Context<Shell>| {
                shell.edit_picker(cx, |p| p.clock = Some(c))
            }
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
        let panel = div()
            .id("clock")
            .occlude()
            .p(px(14.0))
            .rounded(px(10.0))
            .border_1()
            .bg(kit.c("panelRaised"))
            .border_color(kit.c("border"))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(header)
            .child(small(t("Hour")))
            .child(grid(hours, hour_labels, clock.hour, true))
            .child(small(t("Minute")))
            .child(grid(minutes, minute_labels, clock.minute, false))
            .child(
                div()
                    .flex()
                    .gap(px(8.0))
                    .child(now_b)
                    .child(div().flex_1())
                    .child(cancel)
                    .child(set_b),
            );
        let origin = at.map_or(point(px(0.0), px(0.0)), |b| {
            point(b.origin.x, b.origin.y + b.size.height + px(6.0))
        });
        deferred(anchored().position(origin).snap_to_window().child(panel))
            .with_priority(2)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(y: i32, mo: u32, d: u32, h: u32, m: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, mo, d)
            .unwrap()
            .and_hms_opt(h, m, 0)
            .unwrap()
    }

    #[test]
    fn choices_build_the_qml_expressions() {
        let mut p = Picker::open_with(Value::Null, "");
        assert_eq!(p.mode, Mode::Daily);
        assert_eq!(p.expression(), "0 9 * * mon-fri");
        p.days = [true, false, false, false, false, false, true];
        assert_eq!(p.expression(), "0 9 * * sat,sun");
        p.days = [false; 7];
        assert!(p.no_days());
        assert_eq!(p.expression(), "");
        p.mode = Mode::Repeat;
        p.days = [true; 7];
        assert_eq!(p.expression(), "*/15 * * * *");
        p.windowed = true;
        assert_eq!(p.expression(), "*/15 9-16 * * *");
        p.set_unit(true);
        assert_eq!(p.every, 1);
        assert_eq!(p.expression(), "0 9-16 * * *");
        p.every = 2;
        assert_eq!(p.expression(), "0 9-16/2 * * *");
        p.windowed = false;
        assert_eq!(p.expression(), "0 */2 * * *");
        p.mode = Mode::Monthly;
        p.month_day = 31;
        assert_eq!(p.expression(), "0 9 31 * *");
        p.set_from(20);
        p.set_to(20);
        assert_eq!((p.from_hour, p.to_hour), (19, 20));
    }

    #[test]
    fn open_with_reads_what_the_choices_can_show() {
        let p = Picker::open_with(Value::Null, "*/15 9-17 * * mon-fri");
        assert_eq!(
            (p.mode, p.every, p.hours, p.windowed),
            (Mode::Repeat, 15, false, true)
        );
        assert_eq!((p.from_hour, p.to_hour), (9, 18));
        assert_eq!(p.expression(), "*/15 9-17 * * mon-fri");
        let p = Picker::open_with(Value::Null, "0 */6 * * *");
        assert_eq!((p.mode, p.every, p.hours), (Mode::Repeat, 6, true));
        let p = Picker::open_with(Value::Null, "30 7 * * sat,sun");
        assert_eq!((p.mode, p.hour, p.minute), (Mode::Daily, 7, 30));
        assert_eq!(p.expression(), "30 7 * * sat,sun");
        let p = Picker::open_with(Value::Null, "5 8 14 * *");
        assert_eq!((p.mode, p.month_day), (Mode::Monthly, 14));
        let p = Picker::open_with(Value::Null, "0 0 1 1 *");
        assert_eq!(p.mode, Mode::Custom);
        assert_eq!(p.expression(), "0 0 1 1 *");
        let mut p = Picker::open_with(Value::Null, "0 9 * * mon-fri");
        p.set_mode(Mode::Custom, at(2026, 12, 11, 8, 0));
        assert_eq!(p.custom, "0 9 * * mon-fri");
    }

    #[test]
    fn next_runs_follow_cron() {
        // A Friday morning.
        let from = at(2026, 12, 11, 8, 30);
        let runs = next_runs("0 9 * * mon-fri", 3, from);
        assert_eq!(
            runs,
            [
                at(2026, 12, 11, 9, 0),
                at(2026, 12, 14, 9, 0),
                at(2026, 12, 15, 9, 0)
            ]
        );
        // Day of month or weekday, when both are set.
        let runs = next_runs("0 0 13 * fri", 2, from);
        assert_eq!(runs, [at(2026, 12, 13, 0, 0), at(2026, 12, 18, 0, 0)]);
        assert!(next_runs("0 0 31 2 *", 1, from).is_empty());
        assert!(next_runs("nope", 1, from).is_empty());
        let labels = Labels {
            locale: "",
            clock_12h: false,
            apps: &[],
        };
        assert_eq!(run_label(runs[0], from, &labels), "Sun 00:00");
        assert_eq!(
            run_label(at(2026, 12, 11, 9, 0), from, &labels),
            "today 09:00"
        );
        assert_eq!(
            run_label(at(2026, 12, 12, 9, 0), from, &labels),
            "tomorrow 09:00"
        );
        assert_eq!(
            run_label(at(2027, 1, 5, 9, 0), from, &labels),
            "5 Jan 2027 09:00"
        );
        let p = Picker::open_with(json!({"strand_id": "s"}), "0 9 * * mon-fri");
        let (command, args) = p.accept(from).unwrap();
        assert_eq!(command, "edit_value_field");
        assert_eq!(args["text"], "0 9 * * mon-fri");
        assert!(
            Picker::open_with(Value::Null, "0 0 31 2 *")
                .accept(from)
                .is_none()
        );
    }
}
