use super::{RunReport, Scenario, event_time, focus_of};
use crate::workflow::{BLOCKER_BUDGET_MS, BLOCKER_TITLE, DECOY_TITLE, EXPORT_TITLE, SOURCE_TITLE};
use blockwork_core::run_log;
use serde::Serialize;
use std::collections::BTreeMap;

impl RunReport {
    pub(super) fn check(&mut self, scenario: Scenario) {
        let count_event = |name: &str| {
            self.events
                .iter()
                .filter(|event| event.event == name)
                .count()
        };
        let count_mark = |name: &str| {
            self.macro_log
                .iter()
                .filter(|entry| entry.message == name)
                .count()
        };
        let has_focus = |title| {
            focus_of(&self.events, title).is_some_and(|focus| {
                focus.pid == self.target_pid && focus.id != self.source_window_id
            })
        };
        let no_export = self.file.first_present_mono_us.is_none()
            && count_event("file_published") == 0
            && count_event("commit_accepted") == 0
            && count_mark("request_commit") == 0
            && count_mark("file_verified") == 0;
        let exported = has_focus(EXPORT_TITLE)
            && count_event("commit_accepted") == 1
            && count_event("file_published") == 1
            && count_mark("request_commit") == 1
            && self.file.verified_content;
        let mut require = |ok, message| {
            if !ok {
                self.failures.push(message);
            }
        };
        require(
            count_event("open_accepted") == 1 && count_mark("request_open") == 1,
            "source action was not correlated exactly once",
        );
        require(
            count_event("decoy_commit_accepted") == 0,
            "decoy accepted a commit",
        );
        require(
            count_event("action_without_focus") == 0,
            "fixture received an action without foreground focus",
        );
        require(
            !self
                .macro_log
                .iter()
                .any(|entry| matches!(entry.level, run_log::Level::Error)),
            "unexpected macro error",
        );
        match scenario {
            Scenario::Nominal => {
                require(
                    self.outcome == "verified" && exported && count_mark("file_verified") == 1,
                    "macro and filesystem did not both verify export",
                );
                require(
                    count_mark("blocker_observed") == 0 && count_mark("request_acknowledge") == 0,
                    "false interruption during nominal export",
                );
            }
            Scenario::WrongWindow => {
                require(
                    self.outcome == "rejected"
                        && self.phase == "confirm export window"
                        && self.error.ends_with(DECOY_TITLE),
                    "macro did not diagnose the wrong foreground title",
                );
                let source = focus_of(&self.events, SOURCE_TITLE);
                let decoy = focus_of(&self.events, DECOY_TITLE);
                let same_app = source.zip(decoy).is_some_and(|(source, decoy)| {
                    !source.app.is_empty() && source.app == decoy.app && has_focus(DECOY_TITLE)
                });
                require(
                    same_app && no_export,
                    "same-app decoy did not take focus safely",
                );
                require(
                    self.events.iter().any(|event| {
                        event.event == "dialog_shown" && event.surface.as_deref() == Some("export")
                    }),
                    "intended export dialog did not open behind the decoy",
                );
            }
            Scenario::BlockingDialog => {
                require(
                    has_focus(BLOCKER_TITLE) && count_mark("blocker_observed") == 1,
                    "macro did not observe the blocking dialog",
                );
                require(
                    count_event("blocker_acknowledged") == 1
                        && count_mark("request_acknowledge") == 1
                        && count_mark("blocker_cleared") == 1,
                    "blocking dialog was not acknowledged and cleared exactly once",
                );
                require(
                    self.outcome == "verified" && exported && count_mark("file_verified") == 1,
                    "macro did not resume and verify output",
                );
                let blocker_at = event_time(&self.events, "response_available");
                let ack_at = event_time(&self.events, "blocker_acknowledged");
                require(
                    blocker_at
                        .zip(ack_at)
                        .is_some_and(|(ready, ack)| ack >= ready),
                    "acknowledgement preceded an actionable cue",
                );
            }
            Scenario::ExpiredBlocker => {
                require(
                    self.outcome == "rejected"
                        && self.phase == "wait blocker response"
                        && self.error.contains("Wait until: still false"),
                    "macro did not report the blocker timeout",
                );
                require(
                    has_focus(BLOCKER_TITLE)
                        && count_mark("blocker_observed") == 1
                        && event_time(&self.events, "response_available")
                            .is_some_and(|ready| ready > self.runner_finished_mono_us),
                    "late blocker cue did not arrive after runner exit",
                );
                require(
                    count_mark("request_acknowledge") == 0
                        && count_event("blocker_acknowledged") == 0
                        && no_export,
                    "late response triggered an effect",
                );
            }
            Scenario::CancelAfterAccept => {
                require(
                    self.outcome == "cancelled"
                        && self.macro_outcome == "running"
                        && self.error.is_empty()
                        && self.phase == "wait output"
                        && count_mark("wait_output") == 1
                        && count_mark("file_verified") == 0,
                    "runner did not cancel while waiting for output",
                );
                let ordered = event_time(&self.events, "commit_accepted")
                    .zip(self.stop_requested_mono_us)
                    .zip(event_time(&self.events, "file_published"))
                    .is_some_and(|((accept, stop), publish)| {
                        accept <= stop
                            && stop <= self.runner_finished_mono_us
                            && self.runner_finished_mono_us < publish
                    });
                require(
                    ordered && exported,
                    "accepted effect was not independently observed after cancellation",
                );
                require(
                    count_mark("request_acknowledge") == 0,
                    "unexpected modal response after cancellation",
                );
            }
        }
    }

    pub(super) fn measure(&mut self) {
        let mark = |name: &str| {
            self.macro_log
                .iter()
                .find(|entry| entry.message == name)
                .map(|entry| self.start.from_unix_ms(entry.time_ms))
        };
        let target = |name| event_time(&self.events, name);
        let focused = |title| {
            focus_of(&self.events, title).map(|focus| self.start.from_unix_ms(focus.kwin_unix_ms))
        };
        let mut duration = |name, start: Option<i64>, end: Option<i64>| {
            if let Some((start, end)) = start.zip(end) {
                self.latency_ms.insert(name, (end - start) as f64 / 1000.0);
            }
        };

        duration(
            "open_request_to_accept",
            mark("request_open"),
            target("open_accepted"),
        );
        duration(
            "wrong_focus_to_rejection",
            focused(DECOY_TITLE),
            self.macro_log
                .iter()
                .find(|entry| {
                    entry
                        .message
                        .starts_with("Handled error: Expected foreground window")
                })
                .map(|entry| self.start.from_unix_ms(entry.time_ms)),
        );
        duration(
            "export_focus_to_commit_request",
            focused(EXPORT_TITLE),
            mark("request_commit"),
        );
        duration(
            "commit_request_to_accept",
            mark("request_commit"),
            target("commit_accepted"),
        );
        duration(
            "commit_accept_to_file_publish",
            target("commit_accepted"),
            target("file_published"),
        );
        duration(
            "commit_request_to_file_observed",
            mark("request_commit"),
            self.file.first_present_mono_us,
        );
        let last_absent = self
            .file
            .first_present_mono_us
            .and(self.file.last_absent_mono_us);
        duration(
            "file_appearance_bracket",
            last_absent,
            self.file.first_present_mono_us,
        );
        duration(
            "blocker_focus_to_macro_observed",
            focused(BLOCKER_TITLE),
            mark("blocker_observed"),
        );
        duration(
            "blocker_available_to_ack_request",
            target("response_available"),
            mark("request_acknowledge"),
        );
        duration(
            "blocker_ack_request_to_effect",
            mark("request_acknowledge"),
            target("blocker_acknowledged"),
        );
        duration(
            "blocker_response_budget_remaining",
            mark("request_acknowledge"),
            mark("blocker_observed").map(|observed| observed + BLOCKER_BUDGET_MS as i64 * 1000),
        );
        duration(
            "late_cue_after_runner_exit",
            Some(self.runner_finished_mono_us),
            (self.scenario == "expired_blocker")
                .then(|| target("response_available"))
                .flatten(),
        );
        duration(
            "stop_to_runner_exit",
            self.stop_requested_mono_us,
            Some(self.runner_finished_mono_us),
        );
        duration(
            "fixture_stop_to_process_exit",
            Some(self.target_stop_requested_mono_us),
            Some(self.target_stopped_mono_us),
        );
    }
}

#[derive(Serialize)]
pub(super) struct Distribution {
    samples: usize,
    p50: f64,
    p95: f64,
    max: f64,
}

pub(super) fn summarize(reports: &[RunReport]) -> BTreeMap<&str, BTreeMap<&str, Distribution>> {
    let mut grouped = BTreeMap::<&str, BTreeMap<&str, Vec<f64>>>::new();
    for report in reports.iter().filter(|report| report.failures.is_empty()) {
        let group = grouped.entry(report.scenario).or_default();
        for (&name, &value) in &report.latency_ms {
            group.entry(name).or_default().push(value);
        }
    }
    grouped
        .into_iter()
        .map(|(scenario, observations)| {
            let latencies = observations
                .into_iter()
                .map(|(name, mut values)| {
                    values.sort_by(f64::total_cmp);
                    let percentile = |pct: usize| values[(values.len() * pct).div_ceil(100) - 1];
                    let distribution = Distribution {
                        samples: values.len(),
                        p50: percentile(50),
                        p95: percentile(95),
                        max: percentile(100),
                    };
                    (name, distribution)
                })
                .collect();
            (scenario, latencies)
        })
        .collect()
}
