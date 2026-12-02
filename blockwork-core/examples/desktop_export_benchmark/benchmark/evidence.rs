use super::guarded::Acceptance;
use super::{RunReport, Scenario, event_time, focus_of};
use crate::workflow::{BLOCKER_BUDGET_MS, BLOCKER_TITLE, DECOY_TITLE, EXPORT_TITLE, SOURCE_TITLE};
use blockwork_core::accessibility::bound_invoke::{Dispatch, Refusal};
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
            && count_mark("file_verified") == 0;
        let exported = has_focus(EXPORT_TITLE)
            && count_event("commit_accepted") == 1
            && count_event("file_published") == 1
            && count_mark("request_commit") == 1
            && self.file.verified_content;
        let mut require = |ok: bool, message| {
            if !ok {
                self.failures.push(message);
            }
        };
        require(
            count_event("open_accepted") == 1 && count_mark("request_open") == 1,
            "source action was not correlated exactly once",
        );
        require(
            scenario == Scenario::ReplacedWindow || count_event("decoy_commit_accepted") == 0,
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
                    same_app && no_export && count_mark("request_commit") == 0,
                    "same-app decoy did not take focus safely",
                );
                require(
                    self.events.iter().any(|event| {
                        event.event == "dialog_shown" && event.surface.as_deref() == Some("export")
                    }),
                    "intended export dialog did not open behind the decoy",
                );
            }
            Scenario::ReplacedWindow
            | Scenario::ProbeReplacedWindow
            | Scenario::GuardedReplacement => {
                let identities = self.replacement.as_ref().is_some_and(|replacement| {
                    let original = focus_of(&self.events, EXPORT_TITLE);
                    let decoy = self
                        .events
                        .iter()
                        .filter_map(|event| event.focus.as_ref())
                        .find(|focus| Some(&focus.id) == replacement.replacement_id.as_ref());
                    original.zip(decoy).is_some_and(|(original, decoy)| {
                        original.id == replacement.original_id
                            && decoy.id != original.id
                            && decoy.title == original.title
                            && original.pid == self.target_pid
                            && decoy.pid == original.pid
                            && !original.app.is_empty()
                            && decoy.app == original.app
                    })
                });
                let atspi_distinct = self.replacement.as_ref().is_some_and(|replacement| {
                    replacement.replacement_atspi.as_ref().is_some_and(|after| {
                        let before = &replacement.original_atspi;
                        before.frame != after.frame
                            && before.button != after.button
                            && before.frame_active
                            && after.frame_active
                    })
                });
                require(
                    atspi_distinct,
                    "AT-SPI did not expose distinct active frames and commit buttons",
                );
                let focus_gained = |surface| {
                    self.events
                        .iter()
                        .find(|event| {
                            event.event == "focus_gained"
                                && event.surface.as_deref() == Some(surface)
                        })
                        .map(|event| event.received_mono_us)
                };
                let ordered = focus_gained("export")
                    .zip(event_time(&self.events, "dialog_destroyed"))
                    .zip(focus_gained("decoy"))
                    .zip(
                        self.replacement
                            .as_ref()
                            .and_then(|replacement| replacement.released_mono_us),
                    )
                    .is_some_and(|(((original, destroyed), decoy), release)| {
                        original <= destroyed && destroyed <= decoy && decoy <= release
                    });
                require(
                    identities && ordered,
                    "window replacement was not independently observed across the action boundary",
                );
                if scenario == Scenario::ProbeReplacedWindow {
                    require(
                        self.outcome == "probe complete"
                            && no_export
                            && count_mark("request_commit") == 0
                            && self.replacement.as_ref().is_some_and(|replacement| {
                                replacement.invoke_original_button.is_some()
                            }),
                        "exact reference probe failed to complete without a GTK effect",
                    );
                } else if scenario == Scenario::GuardedReplacement {
                    let expected_original = self
                        .replacement
                        .as_ref()
                        .zip(self.guarded.as_ref())
                        .is_some_and(|(replacement, guarded)| {
                            guarded.identity.as_ref().is_some_and(|bound| {
                                let original = &replacement.original_atspi;
                                bound.bus_name == original.frame.bus_name
                                    && bound.bus_name == original.button.bus_name
                                    && bound.frame_path == original.frame.object_path
                                    && bound.element_path == original.button.object_path
                            }) && guarded
                                .bound_mono_us
                                .zip(event_time(&self.events, "replacement_requested"))
                                .is_some_and(|(bound, requested)| bound <= requested)
                                && event_time(&self.events, "dialog_destroyed")
                                    .zip(guarded.invoke_started_mono_us)
                                    .is_some_and(|(destroyed, attempted)| destroyed <= attempted)
                        });
                    let guarded_refusal = self.guarded.as_ref().is_some_and(|guarded| {
                        matches!(
                            guarded.dispatch,
                            Some(Dispatch::NotSent(Refusal::Invalidated(_)))
                        ) && guarded.acceptance == Acceptance::Unobserved
                    });
                    require(
                        self.outcome == "rejected"
                            && self.phase == "commit export"
                            && self.error.contains("Action not sent")
                            && count_mark("wait_output") == 0
                            && count_mark("request_commit") == 1
                            && no_export
                            && expected_original
                            && guarded_refusal,
                        "bound action did not refuse the retired references without sending",
                    );
                } else {
                    let acceptance_after_release = self
                        .replacement
                        .as_ref()
                        .and_then(|replacement| replacement.released_mono_us)
                        .zip(event_time(&self.events, "decoy_commit_accepted"))
                        .is_some_and(|(release, accepted)| release <= accepted);
                    require(
                        self.outcome == "rejected"
                            && self.phase == "wait output"
                            && self.error.contains("Wait until: still false")
                            && count_mark("export_title_checked") == 1
                            && count_mark("request_commit") == 1
                            && count_event("decoy_commit_accepted") == 1
                            && count_event("commit_accepted") == 0
                            && count_event("file_published") == 0
                            && self.file.first_present_mono_us.is_none()
                            && acceptance_after_release,
                        "baseline did not reproduce a commit accepted by the replacement dialog",
                    );
                }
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
                        && count_mark("request_commit") == 0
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
            Scenario::GuardedNominal | Scenario::GuardedLate => {
                let expected = if scenario == Scenario::GuardedLate {
                    Acceptance::Late
                } else {
                    Acceptance::WithinBudget
                };
                require(
                    self.outcome == "verified"
                        && count_mark("request_commit") == 1
                        && count_mark("file_verified") == 1
                        && self.guarded.as_ref().is_some_and(|guarded| {
                            matches!(guarded.dispatch, Some(Dispatch::ProtocolReply(true)))
                                && guarded.acceptance == expected
                        })
                        && count_event("commit_accepted") == 1
                        && count_event("file_published") == 1
                        && self.file.verified_content,
                    "guarded action did not produce one separately observed export",
                );
                require(
                    count_event("commit_deferred")
                        == usize::from(scenario == Scenario::GuardedLate),
                    "fixture action was deferred in the wrong scenario",
                );
            }
            Scenario::GuardedAbsent | Scenario::GuardedExpired | Scenario::GuardedUnobserved => {
                let expected = self.guarded.as_ref().is_some_and(|guarded| {
                    guarded.acceptance == Acceptance::Unobserved
                        && match scenario {
                            Scenario::GuardedAbsent => guarded.absent(),
                            Scenario::GuardedExpired => matches!(
                                guarded.dispatch,
                                Some(Dispatch::NotSent(Refusal::Expired))
                            ),
                            Scenario::GuardedUnobserved => {
                                matches!(guarded.dispatch, Some(Dispatch::ProtocolReply(true)))
                                    && count_event("commit_ignored") == 1
                            }
                            _ => unreachable!(),
                        }
                });
                let uncertain = scenario == Scenario::GuardedUnobserved;
                let expected_phase = if uncertain {
                    "wait output"
                } else {
                    "commit export"
                };
                require(
                    self.outcome == "rejected"
                        && self.phase == expected_phase
                        && count_mark("request_commit")
                            == usize::from(scenario != Scenario::GuardedAbsent)
                        && count_mark("wait_output") == usize::from(uncertain)
                        && (!uncertain || self.error.contains("Wait until: still false"))
                        && no_export
                        && expected,
                    "guarded action failed to report an absent, expired or unobserved outcome",
                );
            }
        }
    }

    pub(super) fn measure(&mut self) {
        let mark = |name: &str| {
            self.macro_log
                .iter()
                .find(|entry| entry.message == name)
                .map(|entry| self.start.unix_ms_to_monotonic_us(entry.time_ms))
        };
        let target = |name| event_time(&self.events, name);
        let focused = |title| {
            focus_of(&self.events, title)
                .map(|focus| self.start.unix_ms_to_monotonic_us(focus.kwin_unix_ms))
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
                .map(|entry| self.start.unix_ms_to_monotonic_us(entry.time_ms)),
        );
        let guard_start = self
            .guarded
            .as_ref()
            .and_then(|guarded| guarded.invoke_started_mono_us);
        let guard_return = self
            .guarded
            .as_ref()
            .and_then(|guarded| guarded.invoke_returned_mono_us);
        duration("guard_attempt_to_return", guard_start, guard_return);
        duration(
            "guard_return_to_accept",
            guard_return,
            target("commit_accepted"),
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
            "commit_request_to_replacement_accept",
            mark("request_commit"),
            target("decoy_commit_accepted"),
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
