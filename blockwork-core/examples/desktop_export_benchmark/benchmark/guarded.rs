use super::{Scenario, TargetEvent, event_time, monotonic_us};
use crate::workflow::EXPORT_TITLE;
use atspi::Role;
use blockwork_core::accessibility::bound_invoke::{BoundInvoke, Dispatch, Refusal};
use serde::Serialize;
use std::time::{Duration, Instant};

const BINDING_LIFETIME: Duration = Duration::from_millis(1200);
const ACCEPTANCE_BUDGET_US: i64 = 150_000;

pub(super) struct Binding {
    result: Result<BoundInvoke, Refusal>,
    sampled_mono_us: i64,
    expires_at: Instant,
}

pub(super) fn bind() -> Binding {
    let expires_at = Instant::now() + BINDING_LIFETIME;
    let result = BoundInvoke::bind(
        "blockwork-export-target",
        EXPORT_TITLE,
        "Commit export",
        Role::Button,
        expires_at,
    );
    Binding {
        result,
        sampled_mono_us: monotonic_us(),
        expires_at,
    }
}

#[derive(Serialize)]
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
    pub(super) bound_mono_us: i64,
    bind_refusal: Option<Refusal>,
    pub(super) dispatch: Option<Dispatch>,
    pub(super) invoke_started_mono_us: Option<i64>,
    pub(super) invoke_returned_mono_us: Option<i64>,
    acceptance_budget_us: i64,
    pub(super) acceptance: Acceptance,
    acceptance_mono_us: Option<i64>,
    observed_through_mono_us: Option<i64>,
}

impl GuardReport {
    pub(super) fn attempt(binding: Binding, scenario: Scenario) -> Self {
        let mut report = Self {
            identity: None,
            bound_mono_us: binding.sampled_mono_us,
            bind_refusal: None,
            dispatch: None,
            invoke_started_mono_us: None,
            invoke_returned_mono_us: None,
            acceptance_budget_us: ACCEPTANCE_BUDGET_US,
            acceptance: Acceptance::Unobserved,
            acceptance_mono_us: None,
            observed_through_mono_us: None,
        };
        match binding.result {
            Ok(bound) => {
                let identity = bound.identity();
                report.identity = Some(BoundIdentity {
                    bus_name: identity.bus_name.into(),
                    frame_path: identity.frame_path.into(),
                    element_path: identity.element_path.into(),
                });
                if scenario == Scenario::GuardedExpired {
                    std::thread::sleep(
                        binding.expires_at.saturating_duration_since(Instant::now()),
                    );
                }
                report.invoke_started_mono_us = Some(monotonic_us());
                report.dispatch = Some(bound.invoke(|| false));
                report.invoke_returned_mono_us = Some(monotonic_us());
            }
            Err(reason) => report.bind_refusal = Some(reason),
        }
        report
    }

    pub(super) fn absent(&self) -> bool {
        matches!(self.bind_refusal, Some(Refusal::Absent)) && self.dispatch.is_none()
    }

    pub(super) fn acceptance_deadline_elapsed(&self, observed_at: i64) -> bool {
        self.invoke_returned_mono_us
            .is_some_and(|returned| observed_at >= returned + ACCEPTANCE_BUDGET_US)
    }

    pub(super) fn observe(&mut self, events: &[TargetEvent], observed_through: i64) {
        self.observed_through_mono_us = Some(observed_through);
        self.acceptance_mono_us = event_time(events, "commit_accepted");
        self.acceptance = match self.acceptance_mono_us.zip(self.invoke_returned_mono_us) {
            Some((accepted, returned)) if accepted > returned + ACCEPTANCE_BUDGET_US => {
                Acceptance::Late
            }
            Some(_) => Acceptance::WithinBudget,
            None => Acceptance::Unobserved,
        };
    }
}
