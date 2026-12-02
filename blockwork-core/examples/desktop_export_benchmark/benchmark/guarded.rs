use super::{ClockAnchor, Result, TargetEvent, event_time};
use blockwork_core::accessibility::bound_invoke::{Dispatch, Refusal};
use blockwork_core::run_log;
use serde::{Deserialize, Serialize};

const ACCEPTANCE_BUDGET_US: i64 = 150_000;

#[derive(Deserialize, Serialize)]
pub(super) struct BoundIdentity {
    pub(super) bus_name: String,
    pub(super) frame_path: String,
    pub(super) element_path: String,
}

#[derive(PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Acceptance {
    WithinBudget,
    Late,
    Unobserved,
}

#[derive(Serialize)]
pub(super) struct GuardReport {
    pub(super) identity: Option<BoundIdentity>,
    pub(super) bound_mono_us: Option<i64>,
    bind_refusal: Option<Refusal>,
    pub(super) dispatch: Option<Dispatch>,
    pub(super) invoke_started_mono_us: Option<i64>,
    pub(super) invoke_returned_mono_us: Option<i64>,
    acceptance_budget_us: i64,
    pub(super) acceptance: Acceptance,
    acceptance_mono_us: Option<i64>,
    observed_through_mono_us: i64,
}

impl GuardReport {
    pub(super) fn from_log(
        log: &[run_log::Entry],
        events: &[TargetEvent],
        clock: ClockAnchor,
        observed_through_mono_us: i64,
    ) -> Result<Self> {
        let sample = |prefix| {
            log.iter()
                .filter(|entry| !entry.block_id.is_empty())
                .find_map(|entry| {
                    entry
                        .message
                        .strip_prefix(prefix)
                        .map(|detail| (detail, clock.unix_ms_to_monotonic_us(entry.time_ms)))
                })
        };
        let (identity, bound_mono_us) = match sample("Native button bound: ") {
            Some((detail, at)) => (Some(serde_json::from_str(detail)?), Some(at)),
            None => (None, None),
        };
        let bind_refusal = sample("Native button bind refused: ")
            .map(|(detail, _)| serde_json::from_str(detail))
            .transpose()?;
        let (dispatch, invoke_returned_mono_us) = match sample("Native button dispatch: ") {
            Some((detail, at)) => (Some(serde_json::from_str(detail)?), Some(at)),
            None => (None, None),
        };
        let acceptance_mono_us = event_time(events, "commit_accepted");
        let acceptance = match acceptance_mono_us.zip(invoke_returned_mono_us) {
            Some((accepted, returned)) if accepted > returned + ACCEPTANCE_BUDGET_US => {
                Acceptance::Late
            }
            Some(_) => Acceptance::WithinBudget,
            None => Acceptance::Unobserved,
        };
        Ok(Self {
            identity,
            bound_mono_us,
            bind_refusal,
            dispatch,
            invoke_started_mono_us: sample("Invoking bound native button").map(|(_, at)| at),
            invoke_returned_mono_us,
            acceptance_budget_us: ACCEPTANCE_BUDGET_US,
            acceptance,
            acceptance_mono_us,
            observed_through_mono_us,
        })
    }

    pub(super) fn absent(&self) -> bool {
        matches!(self.bind_refusal, Some(Refusal::Absent)) && self.dispatch.is_none()
    }
}
