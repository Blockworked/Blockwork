//! How pick slots read on a block (`BlockCatalog.display`), and keeping
//! those labels out of what goes back to the daemon.

use blockwork_client::{
    catalog::{CATALOG, Condition},
    i18n::translate,
    state::AppEntryDto,
};
use serde_json::Value;

/// What the labels depend on besides the slot's text.
pub struct Labels<'a> {
    pub locale: &'a str,
    pub clock_12h: bool,
    pub apps: &'a [AppEntryDto],
}

impl Labels<'_> {
    fn tr(&self, context: &str, source: &'static str) -> String {
        translate(self.locale, context, source).to_owned()
    }

    /// `BlockCatalog.display`.
    pub fn display(&self, source: &str, text: &str) -> String {
        match source {
            "windowApp" => self.app(text, |app| &app.window),
            "runningApp" => self.app(text, |app| &app.process),
            "nativeUi" => self.native_ui(text),
            "controller" if text.is_empty() => self.tr("BlockCatalog", "Any single controller"),
            "touchPaths" => self.tr("BlockCatalog", "Edit paths"),
            "time" => match parse_time(text) {
                Some((h, m)) => self.clock(h, m),
                None if text.trim().is_empty() => self.tr("Schedules", "set time"),
                None => text.into(),
            },
            "dateTime" => match parse_date_time(text) {
                Some((y, mo, d, h, mi)) => format!("{y}-{mo:02}-{d:02} {}", self.clock(h, mi)),
                None if text.trim().is_empty() => self.tr("Schedules", "set date and time"),
                None => text.into(),
            },
            "schedule" if text.trim().is_empty() => self.tr("Schedules", "set schedule"),
            "schedule" => self
                .describe(text.trim())
                .unwrap_or_else(|| text.trim().into()),
            _ => text.into(),
        }
    }

    /// `EditorPage.appLabel`.
    fn app(&self, text: &str, field: impl Fn(&AppEntryDto) -> &String) -> String {
        let text = text.trim();
        if text.is_empty() {
            return self.tr("EditorPage", "Choose app...");
        }
        let lower = text.to_lowercase();
        self.apps
            .iter()
            .find(|app| field(app).to_lowercase() == lower)
            .map_or_else(|| text.into(), |app| app.name.clone())
    }

    /// `BlockCatalog.nativeUiLabel`.
    fn native_ui(&self, text: &str) -> String {
        let mut selector = serde_json::Map::new();
        match serde_json::from_str::<Value>(text) {
            Ok(Value::Object(map)) => selector = map,
            Ok(_) => {}
            Err(_) => {
                for part in text.split(';') {
                    if let Some((k, v)) = part.split_once('=').filter(|(k, _)| !k.is_empty()) {
                        selector.insert(k.trim().into(), v.trim().into());
                    }
                }
            }
        }
        let get = |key: &str| {
            selector
                .get(key)
                .and_then(Value::as_str)
                .filter(|v| !v.is_empty())
        };
        let cut = |s: String| {
            if s.chars().count() > 90 {
                format!("{}\u{2026}", s.chars().take(90).collect::<String>())
            } else {
                s
            }
        };
        let Some(what) = get("name").or(get("id")).or(get("role")) else {
            return if text.is_empty() {
                self.tr("BlockCatalog", "Choose element")
            } else {
                cut(text.into())
            };
        };
        let focused = self.tr("BlockCatalog", "focused window");
        let at = get("app").or(get("window")).unwrap_or(&focused);
        cut(format!("{what} \u{b7} {at}"))
    }

    /// `Schedules.clock`.
    pub fn clock(&self, hour: u32, minute: u32) -> String {
        let h = hour % 24;
        if !self.clock_12h {
            return format!("{h:02}:{minute:02}");
        }
        let twelve = if h % 12 == 0 { 12 } else { h % 12 };
        format!("{twelve}:{minute:02} {}", if h < 12 { "AM" } else { "PM" })
    }

    pub(crate) fn weekday_short(&self, day: u32) -> String {
        const DAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
        self.tr("Schedules", DAYS[day as usize % 7])
    }

    pub(crate) fn month(&self, month: u32) -> String {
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
        self.tr("Schedules", MONTHS[(month as usize + 11) % 12])
    }

    fn days_label(&self, days: &[u32]) -> String {
        let key = days
            .iter()
            .map(u32::to_string)
            .collect::<Vec<_>>()
            .join(",");
        match key.as_str() {
            _ if days.len() == 7 => String::new(),
            "1,2,3,4,5" => self.tr("Schedules", "weekdays"),
            "0,6" => self.tr("Schedules", "weekends"),
            _ => days
                .iter()
                .map(|d| self.weekday_short(*d))
                .collect::<Vec<_>>()
                .join(", "),
        }
    }

    fn with_days(&self, text: String, days: &[u32]) -> String {
        let d = self.days_label(days);
        if d.is_empty() {
            text
        } else {
            arg(&arg(&self.tr("Schedules", "%1, %2"), &text), &d)
        }
    }

    /// `Schedules.describe`: the schedule in words, if it is usual enough.
    pub(crate) fn describe(&self, text: &str) -> Option<String> {
        let c = Cron::parse(text)?;
        let [m, h, dom, mon, dow] = [0, 1, 2, 3, 4].map(|i| c.parts[i].as_str());
        let tr = |s| self.tr("Schedules", s);
        let number = |p: &str| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit());
        if dom == "*" && mon == "*" {
            let (minute_step, hour_step, hours) = (step_of(m), step_of(h), range_of(h));
            if minute_step > 0 && (h == "*" || hours.is_some()) {
                let mut base = if minute_step == 1 {
                    tr("every minute")
                } else {
                    tr("every %n minutes").replace("%n", &minute_step.to_string())
                };
                if let Some((lo, hi)) = hours {
                    base = arg(
                        &arg(&arg(&tr("%1 between %2 and %3"), &base), &self.clock(lo, 0)),
                        &self.clock(hi + 1, 0),
                    );
                }
                return Some(self.with_days(base, &c.weekday));
            }
            if number(m) && (hour_step > 0 || hours.is_some()) {
                let minute: u32 = m.parse().ok()?;
                let base = if hour_step == 1 {
                    if minute == 0 {
                        tr("every hour")
                    } else {
                        arg(&tr("every hour at :%1"), &format!("{minute:02}"))
                    }
                } else if hour_step > 0 {
                    let text = if minute == 0 {
                        tr("every %n hours")
                    } else {
                        arg(&tr("every %n hours at :%1"), &format!("{minute:02}"))
                    };
                    text.replace("%n", &hour_step.to_string())
                } else {
                    let (lo, hi) = hours?;
                    arg(
                        &arg(&tr("every hour from %1 to %2"), &self.clock(lo, minute)),
                        &self.clock(hi, minute),
                    )
                };
                return Some(self.with_days(base, &c.weekday));
            }
            let plain = !(m.to_owned() + h).contains(['*', '/', '-']);
            if c.minute.len() * c.hour.len() <= 4 && plain {
                let mut times = vec![];
                for hh in &c.hour {
                    for mm in &c.minute {
                        times.push(self.clock(*hh, *mm));
                    }
                }
                let at = times.join(", ");
                let d = self.days_label(&c.weekday);
                return Some(if d.is_empty() {
                    arg(&tr("every day at %1"), &at)
                } else {
                    arg(&arg(&tr("%1 at %2"), &d), &at)
                });
            }
            return None;
        }
        if number(m) && number(h) && dow == "*" {
            let at = self.clock(h.parse().ok()?, m.parse().ok()?);
            if number(dom) && mon == "*" {
                return Some(arg(&arg(&tr("day %1 of every month at %2"), dom), &at));
            }
            if number(dom) && c.month.len() == 1 && !mon.contains([',', '*', '/', '-']) {
                let text = arg(&tr("every %1 %2 at %3"), &self.month(c.month[0]));
                return Some(arg(&arg(&text, dom), &at));
            }
        }
        None
    }
}

/// Qt's `QString::arg`: fills the lowest `%N` marker.
fn arg(text: &str, value: &str) -> String {
    let lowest = (1..=9).find(|n| text.contains(&format!("%{n}")));
    match lowest {
        Some(n) => text.replacen(&format!("%{n}"), value, 1),
        None => text.into(),
    }
}

pub(crate) fn step_of(part: &str) -> u32 {
    if part == "*" {
        return 1;
    }
    part.strip_prefix("*/")
        .and_then(|n| n.parse().ok())
        .unwrap_or(0)
}

pub(crate) fn range_of(part: &str) -> Option<(u32, u32)> {
    let (a, b) = part.split_once('-')?;
    Some((a.parse().ok()?, b.parse().ok()?))
}

/// `Schedules.parseCron`.
pub(crate) struct Cron {
    pub parts: Vec<String>,
    pub minute: Vec<u32>,
    pub hour: Vec<u32>,
    pub day: Vec<u32>,
    pub month: Vec<u32>,
    pub weekday: Vec<u32>,
}

impl Cron {
    pub(crate) fn parse(text: &str) -> Option<Self> {
        const MONTHS: [&str; 12] = [
            "jan", "feb", "mar", "apr", "may", "jun", "jul", "aug", "sep", "oct", "nov", "dec",
        ];
        const DAYS: [&str; 7] = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];
        let expanded = match text.to_lowercase().as_str() {
            "@yearly" | "@annually" => "0 0 1 1 *".into(),
            "@monthly" => "0 0 1 * *".into(),
            "@weekly" => "0 0 * * 0".into(),
            "@daily" | "@midnight" => "0 0 * * *".into(),
            "@hourly" => "0 * * * *".into(),
            _ => text.to_owned(),
        };
        let parts: Vec<String> = expanded.split_whitespace().map(str::to_owned).collect();
        if parts.len() != 5 {
            return None;
        }
        let minute = field(&parts[0], 0, 59, &[])?;
        let hour = field(&parts[1], 0, 23, &[])?;
        let day = field(&parts[2], 1, 31, &[])?;
        let month = field(&parts[3], 1, 12, &MONTHS)?;
        let mut weekday: Vec<u32> = field(&parts[4], 0, 7, &DAYS)?
            .into_iter()
            .map(|d| d % 7)
            .collect();
        weekday.sort_unstable();
        weekday.dedup();
        Some(Self {
            parts,
            minute,
            hour,
            day,
            month,
            weekday,
        })
    }
}

fn field(text: &str, min: u32, max: u32, names: &[&str]) -> Option<Vec<u32>> {
    let value = |part: &str| -> Option<u32> {
        if let Some(i) = names.iter().position(|n| *n == part.to_lowercase()) {
            return Some(i as u32 + min);
        }
        let n: u32 = part
            .bytes()
            .all(|b| b.is_ascii_digit())
            .then(|| part.parse().ok())??;
        (min..=max).contains(&n).then_some(n)
    };
    let mut out = vec![];
    for item in text.split(',') {
        let (range, step) = match item.split_once('/') {
            Some((range, step)) => (range, Some(step)),
            None => (item, None),
        };
        let by: u32 = step.map_or(Some(1), |s| s.parse().ok())?;
        if by < 1 || range.is_empty() {
            return None;
        }
        let (lo, hi) = if range == "*" {
            (min, max)
        } else if let Some((a, b)) = range.split_once('-').filter(|(a, _)| !a.is_empty()) {
            (value(a)?, value(b)?)
        } else {
            let lo = value(range)?;
            (lo, if step.is_none() { lo } else { max })
        };
        if lo > hi {
            return None;
        }
        out.extend((lo..=hi).step_by(by as usize));
    }
    out.sort_unstable();
    out.dedup();
    Some(out)
}

/// `Schedules.parseTime`: "09:30", "9", "9:30 pm" as 24-hour (hour, minute).
pub fn parse_time(text: &str) -> Option<(u32, u32)> {
    let mut t = text.trim().to_lowercase();
    let mut pm = None;
    for (suffix, is_pm) in [("a.m.", false), ("p.m.", true), ("am", false), ("pm", true)] {
        if let Some(rest) = t.strip_suffix(suffix) {
            t = rest.trim().to_owned();
            pm = Some(is_pm);
            break;
        }
    }
    let parts: Vec<&str> = t.split([':', '.']).collect();
    let digits = |p: &str, n: usize| {
        (!p.is_empty() && p.len() <= n && p.bytes().all(|b| b.is_ascii_digit()))
            .then(|| p.parse::<u32>().ok())
            .flatten()
    };
    if parts.len() > 3 {
        return None;
    }
    let mut hour = digits(parts[0], 2)?;
    let minute = parts.get(1).map_or(Some(0), |p| digits(p, 2))?;
    let second = parts.get(2).map_or(Some(0), |p| digits(p, 2))?;
    if minute > 59 || second > 59 {
        return None;
    }
    match pm {
        None if hour > 23 => return None,
        None => {}
        Some(_) if !(1..=12).contains(&hour) => return None,
        Some(pm) => hour = hour % 12 + if pm { 12 } else { 0 },
    }
    Some((hour, minute))
}

/// `Schedules.parseDateTime`.
pub fn parse_date_time(text: &str) -> Option<(u32, u32, u32, u32, u32)> {
    let text = text.trim();
    let (date, time) = match text.split_once([' ', 'T']) {
        Some((date, time)) => (date, Some(time)),
        None => (text, None),
    };
    let sep = if date.contains('-') { '-' } else { '/' };
    let mut d = date.split(sep);
    let num = |p: Option<&str>, n: usize| {
        p.filter(|p| !p.is_empty() && p.len() <= n && p.bytes().all(|b| b.is_ascii_digit()))?
            .parse::<u32>()
            .ok()
    };
    let (year, month, day) = (
        num(d.next().filter(|y| y.len() == 4), 4)?,
        num(d.next(), 2)?,
        num(d.next(), 2)?,
    );
    if d.next().is_some() {
        return None;
    }
    let (hour, minute) = match time {
        None => (0, 0),
        Some(time) => {
            let mut t = time.split(':');
            let (h, m) = (num(t.next(), 2)?, num(t.next(), 2)?);
            if let Some(s) = t.next() {
                (num(Some(s), 2)? <= 59).then_some(())?;
            }
            (h, m)
        }
    };
    let leap = (year % 4 == 0 && year % 100 != 0) || year % 400 == 0;
    let days = [
        31,
        if leap { 29 } else { 28 },
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ];
    let valid = (1..=12).contains(&month)
        && (1..=days[month as usize - 1]).contains(&day)
        && hour <= 23
        && minute <= 59;
    valid.then_some((year, month, day, hour, minute))
}

/// Whether the system locale reads times on a 12-hour clock, for
/// Settings' "follow the system" clock.
pub fn system_12h() -> bool {
    let locale = ["LC_ALL", "LC_TIME", "LANG"]
        .iter()
        .find_map(|key| std::env::var(key).ok().filter(|v| !v.is_empty()))
        .unwrap_or_default();
    let tag = locale.split(['.', '@']).next().unwrap_or_default();
    matches!(
        tag,
        "en_US" | "en_CA" | "en_AU" | "en_NZ" | "en_PH" | "en_IN" | "es_US" | "hi_IN" | "ar_EG"
    )
}

/// Pick slots with a `$display`, by instruction type: `(key, source, when)`.
fn picks(ty: &str) -> Vec<(&'static str, &'static str, Option<&'static Value>)> {
    fn walk(
        value: &'static Value,
        out: &mut Vec<(&'static str, &'static str, Option<&'static Value>)>,
    ) {
        match value {
            Value::Object(map) => {
                let source = map
                    .get("pick")
                    .and_then(|pick| pick["display"]["$display"].as_str());
                if let (Some(source), Some(key)) = (source, map.get("key").and_then(Value::as_str))
                    && map.get("index").is_none()
                {
                    out.push((key, source, map.get("when")));
                }
                map.values().for_each(|v| walk(v, out));
            }
            Value::Array(items) => items.iter().for_each(|v| walk(v, out)),
            _ => {}
        }
    }
    let mut out = vec![];
    if let Some(row) = CATALOG.rows.get(ty) {
        walk(row, &mut out);
    }
    out
}

fn visible(when: Option<&Value>, instruction: &Value) -> bool {
    when.is_none_or(|rule| {
        serde_json::from_value::<Condition>(rule.clone())
            .is_ok_and(|rule| rule.matches(instruction, &Value::Null))
    })
}

/// A literal's text, for the slots that hold one.
fn literal(slot: &Value) -> Option<String> {
    matches!(slot["kind"].as_str(), Some("Text" | "Number"))
        .then(|| slot.get("value").map(blockstitch_view::layout::value_text))
        .flatten()
}

/// A copy of `value` with every pick slot's literal shown as its label.
pub fn shown(value: &Value, labels: &Labels) -> Value {
    let mut value = value.clone();
    show(&mut value, labels);
    value
}

fn show(value: &mut Value, labels: &Labels) {
    match value {
        Value::Object(map) => {
            if let Some(ty) = map.get("type").and_then(Value::as_str).map(str::to_owned) {
                let instruction = Value::Object(map.clone());
                for (key, source, when) in picks(&ty) {
                    if !visible(when, &instruction) {
                        continue;
                    }
                    if let Some(text) = map.get(key).and_then(literal) {
                        map[key]["value"] = labels.display(source, &text).into();
                    }
                }
            }
            map.values_mut().for_each(|v| show(v, labels));
        }
        Value::Array(items) => items.iter_mut().for_each(|v| show(v, labels)),
        _ => {}
    }
}

/// Puts back the stored literal of each pick slot that still shows the
/// label `before` would have shown.
pub fn restore(instruction: &mut Value, before: &Value, labels: &Labels) {
    let Some(ty) = instruction["type"].as_str().map(str::to_owned) else {
        return;
    };
    for (key, source, when) in picks(&ty) {
        if !visible(when, before) {
            continue;
        }
        let (Some(was), Some(now)) = (literal(&before[key]), literal(&instruction[key])) else {
            continue;
        };
        if now == labels.display(source, &was) {
            instruction[key] = before[key].clone();
        }
    }
}

/// Whether a document names an app the installed list could label.
pub fn wants_apps(record: &Value) -> bool {
    fn walk(value: &Value) -> bool {
        match value {
            Value::Object(map) => {
                let ty = map.get("type").and_then(Value::as_str).unwrap_or_default();
                let instruction = Value::Object(map.clone());
                picks(ty).iter().any(|(key, source, when)| {
                    matches!(*source, "windowApp" | "runningApp")
                        && visible(*when, &instruction)
                        && map
                            .get(*key)
                            .and_then(literal)
                            .is_some_and(|t| !t.trim().is_empty())
                }) || map.values().any(walk)
            }
            Value::Array(items) => items.iter().any(walk),
            _ => false,
        }
    }
    walk(record)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn labels(clock_12h: bool) -> Labels<'static> {
        Labels {
            locale: "en",
            clock_12h,
            apps: &[],
        }
    }

    #[test]
    fn picks_read_as_in_qt() {
        let l = labels(true);
        assert_eq!(l.display("controller", ""), "Any single controller");
        assert_eq!(l.display("controller", "Pad 1"), "Pad 1");
        assert_eq!(l.display("time", "09:00"), "9:00 AM");
        assert_eq!(labels(false).display("time", "21:05"), "21:05");
        assert_eq!(
            l.display("dateTime", "2026-12-24 18:00"),
            "2026-12-24 6:00 PM"
        );
        assert_eq!(l.display("windowApp", ""), "Choose app...");
        assert_eq!(
            l.display("nativeUi", r#"{"name":"OK","app":"kate"}"#),
            "OK \u{b7} kate"
        );
        assert_eq!(
            l.display("schedule", "0 9 * * mon-fri"),
            "weekdays at 9:00 AM"
        );
        assert_eq!(l.display("schedule", "*/15 * * * *"), "every 15 minutes");
        assert_eq!(l.display("schedule", "0 */2 * * *"), "every 2 hours");
        assert_eq!(
            l.display("schedule", "30 8 1 * *"),
            "day 1 of every month at 8:30 AM"
        );
        assert_eq!(l.display("schedule", "nonsense"), "nonsense");
    }

    #[test]
    fn shown_labels_go_back_as_stored_literals() {
        let l = labels(true);
        let before = json!({"type": "WhenGamepadButton", "id": "b",
            "controller": {"kind": "Text", "value": ""}, "pressed": true});
        let mut edited = shown(&before, &l);
        assert_eq!(edited["controller"]["value"], "Any single controller");
        edited["pressed"] = false.into();
        restore(&mut edited, &before, &l);
        assert_eq!(edited["controller"], json!({"kind": "Text", "value": ""}));
        assert_eq!(edited["pressed"], false);
        // A slot showing its own pick (WhenWindow by App) only.
        let window = json!({"type": "WhenWindow", "by": "Title",
            "pattern": {"kind": "Text", "value": ""}});
        assert_eq!(shown(&window, &l), window);
    }
}
