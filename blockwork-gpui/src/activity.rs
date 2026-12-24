//! ActivityPanel.qml's status strip and log: the open macro's latest run
//! event, its recent errors, and the entries the log lists.

use blockwork_client::catalog::CATALOG;
use blockwork_client::i18n::{forms, translate};
use blockwork_client::run_log::{Entry, Level, RunEvent};
use serde_json::Value;

mod panel;
pub(crate) use panel::Panel;

pub const STRIP: f32 = 30.0;
pub const PANEL: f32 = 220.0;

/// The panel's state, kept across renders.
#[derive(Debug, Clone, Copy, Default)]
pub struct Ui {
    pub expanded: bool,
    pub all_macros: bool,
    /// The Run trace tab is shown.
    pub trace: bool,
}

/// Only the first paused strand supplies values. Count other waiters without copying them.
pub fn waiting<'a>(strands: &'a Value, macro_id: &str) -> (Option<&'a Value>, usize) {
    let mut matching = strands
        .as_array()
        .into_iter()
        .flatten()
        .filter(|s| s["macro_id"] == macro_id);
    let first = matching.next();
    (first, usize::from(first.is_some()) + matching.count())
}

/// Whether a completed trace (`{documentId, failures}`) is this macro's.
pub fn has_trace(trace: &Value, macro_id: &str) -> bool {
    !macro_id.is_empty() && trace["documentId"] == macro_id
}

/// A trace's rows by failure: each caller, then the failed block.
pub fn trace_rows(trace: &Value) -> Vec<Vec<String>> {
    trace["failures"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|failure| {
            let mut ids: Vec<String> = failure["callers"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|id| id.as_str().map(str::to_owned))
                .collect();
            ids.push(failure["blockId"].as_str().unwrap_or_default().to_owned());
            ids
        })
        .collect()
}

/// EditorPage's `traceBlockLabel`: a call's definition, or the block's help
/// title; empty once the block is gone.
pub fn trace_label(record: &Value, id: &str, locale: &str) -> String {
    let Some(instruction) = crate::editor::find_instruction(record, id) else {
        return String::new();
    };
    let kind = instruction["type"].as_str().unwrap_or_default();
    if kind == "CallBlock" || kind == "BranchCallBlock" {
        let definition = record["block_defs"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|d| d["id"] == instruction["block_id"]);
        if let Some(definition) = definition {
            return definition["pieces"]
                .as_array()
                .into_iter()
                .flatten()
                .map(|p| match p["kind"].as_str() {
                    Some("Label" | "Button") => p["text"].as_str().unwrap_or_default().to_owned(),
                    _ => format!("({})", p["name"].as_str().unwrap_or_default()),
                })
                .collect::<Vec<_>>()
                .join(" ");
        }
    }
    if let Some(title) = CATALOG.titles.get(kind) {
        return translate(locale, "BlockHelp", &title.source).to_owned();
    }
    let mut words = String::new();
    let mut prev: Option<char> = None;
    for c in kind.chars() {
        if c.is_ascii_uppercase()
            && prev.is_some_and(|p| p.is_ascii_lowercase() || p.is_ascii_digit())
        {
            words.push(' ');
        }
        words.push(c);
        prev = Some(c);
    }
    let words = words.to_lowercase();
    let mut chars = words.chars();
    chars
        .next()
        .map_or(String::new(), |c| c.to_uppercase().chain(chars).collect())
}

/// Compute once per daemon snapshot. Drag frames only need the clock and this strip.
#[derive(Default)]
pub struct Summary {
    pub latest: Option<Entry>,
    pub running_since: Option<i64>,
    pub recent_errors: usize,
}

pub fn summary(entries: &[Entry], macro_id: &str) -> Summary {
    let mut summary = Summary::default();
    let mut latest = None;
    for entry in entries.iter().filter(|e| e.macro_id == macro_id) {
        latest = Some(entry);
        match entry.event {
            Some(RunEvent::Started) => summary.running_since = Some(entry.time_ms),
            Some(RunEvent::Ended) => summary.running_since = None,
            _ => {}
        }
        if matches!(entry.event, Some(RunEvent::Started | RunEvent::Fired)) {
            summary.recent_errors = 0;
        } else if entry.level == Level::Error {
            summary.recent_errors += 1;
        }
    }
    summary.latest = latest.cloned();
    summary
}

impl Ui {
    pub fn log_rows<'a>(
        self,
        entries: &'a [Entry],
        macro_id: &'a str,
    ) -> impl Iterator<Item = (usize, &'a Entry)> {
        let shown = if self.expanded && !self.trace {
            entries
        } else {
            &[]
        };
        shown
            .iter()
            .enumerate()
            .filter(move |(_, e)| self.all_macros || e.macro_id == macro_id)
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
    let Some(latest) = &summary.latest else {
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
    let error = summary
        .latest
        .as_ref()
        .is_some_and(|e| e.level == Level::Error);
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
    fn debugger_borrows_the_first_waiter_of_the_current_macro_only() {
        let paused = serde_json::json!([
            {"macro_id": "other", "block_id": "wrong"},
            {"macro_id": "m", "block_id": "first", "variables": [["lives", 3]]},
            {"macro_id": "m", "block_id": "second"}
        ]);
        let (first, count) = waiting(&paused, "m");
        assert_eq!(count, 2);
        assert!(std::ptr::eq(first.unwrap(), &paused[1]));
        assert_eq!(waiting(&paused, "missing"), (None, 0));
        assert_eq!(waiting(&Value::Null, "m"), (None, 0));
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
    fn drag_frames_skip_hidden_log_rows_and_keep_the_strip_current() {
        let mut entries: Vec<_> = (0..300)
            .map(|seq| entry(seq, 0, Level::Info, None, "row"))
            .collect();
        entries[0].macro_id = "other".into();
        entries[297].event = Some(RunEvent::Started);
        entries[298].event = Some(RunEvent::Fired);
        entries[299].level = Level::Error;
        let summary = summary(&entries, "m");
        assert_eq!(summary.latest.as_ref().unwrap().seq, 299);
        assert_eq!(summary.recent_errors, 1);
        assert_eq!(status_text("", &summary, 1_000), "Running - 0:01");
        let mut ui = Ui::default();
        for _ in 0..120 {
            assert_eq!(ui.log_rows(&entries, "m").count(), 0);
            let all = Ui {
                all_macros: true,
                ..ui
            };
            assert_eq!(all.log_rows(&entries, "m").count(), 0);
        }
        ui.expanded = true;
        assert_eq!(ui.log_rows(&entries, "m").count(), 299);
        ui.all_macros = true;
        assert_eq!(ui.log_rows(&entries, "m").count(), 300);
        ui.trace = true;
        assert_eq!(ui.log_rows(&entries, "m").count(), 0);
    }

    #[test]
    fn traces_list_callers_then_the_failure() {
        let trace = serde_json::json!({"documentId": "m", "failures": [
            {"callers": ["call"], "blockId": "wait"}
        ]});
        assert!(
            has_trace(&trace, "m") && !has_trace(&trace, "other") && !has_trace(&Value::Null, "")
        );
        assert_eq!(
            trace_rows(&trace),
            [vec!["call".to_owned(), "wait".to_owned()]]
        );
        let record = serde_json::json!({
            "strands": [{"id": "main", "instructions": [
                {"id": "call", "type": "CallBlock", "block_id": "d"},
                {"id": "wait", "type": "WaitForKey"}
            ]}],
            "block_defs": [{"id": "d", "pieces": [
                {"kind": "Label", "text": "jump"}, {"kind": "Input", "name": "height"}
            ]}]
        });
        assert_eq!(trace_label(&record, "call", ""), "jump (height)");
        assert!(!trace_label(&record, "wait", "").is_empty());
        assert_eq!(trace_label(&record, "gone", ""), "");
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
