//! ActivityPanel.qml's status strip and log: the open macro's latest run
//! event, its recent errors, and the entries the log lists.

use blockwork_client::i18n::{forms, translate};
use blockwork_client::run_log::{Entry, Level, RunEvent};

pub const STRIP: f32 = 30.0;
pub const PANEL: f32 = 220.0;

/// The panel's state, kept across renders.
#[derive(Debug, Clone, Copy, Default)]
pub struct Ui {
    pub expanded: bool,
    pub all_macros: bool,
}

pub struct Summary<'a> {
    pub mine: Vec<&'a Entry>,
    pub latest: Option<&'a Entry>,
    /// When the run in flight started.
    pub running_since: Option<i64>,
    /// Errors since this macro last started or fired.
    pub recent_errors: usize,
}

pub fn summary<'a>(entries: &'a [Entry], macro_id: &str) -> Summary<'a> {
    let mine: Vec<&Entry> = entries.iter().filter(|e| e.macro_id == macro_id).collect();
    let last_run = mine
        .iter()
        .rev()
        .find(|e| matches!(e.event, Some(RunEvent::Started | RunEvent::Ended)));
    let running_since = last_run
        .filter(|e| e.event == Some(RunEvent::Started))
        .map(|e| e.time_ms);
    let recent_errors = mine
        .iter()
        .rev()
        .take_while(|e| !matches!(e.event, Some(RunEvent::Started | RunEvent::Fired)))
        .filter(|e| e.level == Level::Error)
        .count();
    Summary {
        latest: mine.last().copied(),
        mine,
        running_since,
        recent_errors,
    }
}

fn tr(locale: &str, source: &str) -> String {
    translate(locale, "ActivityPanel", source).to_owned()
}

/// A `%n` message in the catalog's singular or plural form.
pub fn plural(locale: &str, context: &str, source: &str, n: usize) -> String {
    let form = forms(locale, context, source, "")
        .and_then(|forms| if n == 1 { forms.first() } else { forms.last() })
        .map_or(source, String::as_str);
    form.replace("%n", &n.to_string())
}

/// How long ago `ms` was, as the strip words it.
pub fn ago(locale: &str, now: i64, ms: i64) -> String {
    let s = ((now - ms) as f64 / 1000.0).round().max(0.0) as i64;
    let n = |source: &str, v: i64| tr(locale, source).replace("%1", &v.to_string());
    if s < 5 {
        tr(locale, "just now")
    } else if s < 60 {
        n("%1s ago", s)
    } else if s < 3600 {
        n("%1m ago", s / 60)
    } else if s < 86400 {
        n("%1h ago", s / 3600)
    } else {
        chrono_like_date(ms)
    }
}

/// "MMM d" in English month names, as Qt's C locale formats it.
fn chrono_like_date(ms: i64) -> String {
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    let days = ms.div_euclid(86_400_000);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{} {day}", MONTHS[(month - 1) as usize])
}

/// Minutes and seconds since `ms`.
pub fn elapsed(now: i64, ms: i64) -> String {
    let s = ((now - ms) / 1000).max(0);
    format!("{}:{:02}", s / 60, s % 60)
}

pub fn status_text(locale: &str, summary: &Summary, now: i64) -> String {
    if let Some(since) = summary.running_since {
        return tr(locale, "Running - %1").replace("%1", &elapsed(now, since));
    }
    let Some(latest) = summary.latest else {
        return tr(locale, "No activity yet");
    };
    let message = latest.message.split('\n').next().unwrap_or_default();
    let text = if latest.level == Level::Error {
        tr(locale, "Error: %1").replace("%1", message)
    } else {
        message.to_owned()
    };
    tr(locale, "%1 - %2")
        .replace("%1", &text)
        .replace("%2", &ago(locale, now, latest.time_ms))
}

/// The status dot's and text's tones: (dot, text).
pub fn tones(summary: &Summary) -> (&'static str, &'static str) {
    let error = summary.latest.is_some_and(|e| e.level == Level::Error);
    match () {
        _ if summary.running_since.is_some() => ("accent", "textDim"),
        _ if error => ("danger", "danger"),
        _ => ("textDim", "textDim"),
    }
}

/// "hh:mm:ss" in local time.
pub fn clock(ms: i64, offset_secs: i64) -> String {
    let s = (ms / 1000 + offset_secs).rem_euclid(86_400);
    format!("{:02}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(seq: u64, time_ms: i64, level: Level, event: Option<RunEvent>, msg: &str) -> Entry {
        Entry {
            seq,
            time_ms,
            source: "Farm".into(),
            macro_id: "m".into(),
            block_id: String::new(),
            level,
            event,
            message: msg.into(),
        }
    }

    #[test]
    fn strip_follows_the_latest_run() {
        let mut log = vec![
            entry(1, 0, Level::Info, Some(RunEvent::Started), "Started"),
            entry(2, 1_000, Level::Error, None, "Boom\nmore"),
        ];
        let s = summary(&log, "m");
        assert_eq!(s.running_since, Some(0));
        assert_eq!(status_text("", &s, 65_000), "Running - 1:05");
        assert_eq!(s.recent_errors, 1);
        assert_eq!(tones(&s), ("accent", "textDim"));
        log.push(entry(
            3,
            2_000,
            Level::Error,
            Some(RunEvent::Ended),
            "Failed",
        ));
        let s = summary(&log, "m");
        assert_eq!(s.running_since, None);
        assert_eq!(s.recent_errors, 2);
        assert_eq!(status_text("", &s, 2_000), "Error: Failed - just now");
        assert_eq!(tones(&s), ("danger", "danger"));
        assert!(summary(&log, "other").latest.is_none());
        assert_eq!(
            status_text("", &summary(&log, "other"), 0),
            "No activity yet"
        );
        assert_eq!(plural("", "ActivityPanel", "%n error(s)", 2), "2 error(s)");
    }

    #[test]
    fn times_read_like_qt() {
        assert_eq!(ago("", 70_000, 0), "1m ago");
        assert_eq!(ago("", 30_000, 0), "30s ago");
        assert_eq!(ago("", 7_300_000, 0), "2h ago");
        assert_eq!(ago("", 1_765_572_800_000, 1_765_400_000_000), "Dec 10");
        assert_eq!(clock(3_723_000, 0), "01:02:03");
        assert_eq!(clock(0, -3600), "23:00:00");
    }
}
