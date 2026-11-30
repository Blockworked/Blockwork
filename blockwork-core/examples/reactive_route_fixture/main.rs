//! Run the pixel-driven A4a fixture with a fake controller backend.
#[cfg(target_os = "linux")]
mod external;
mod fixture;
mod macro_fixture;
mod macro_route;
mod navigation;
mod route;

use blockwork_core::detect::{Query, Sort, bounded::ObservationWorker};
use blockwork_core::input::virtual_gamepad::Lease;
use blockwork_core::screen::latest::{CaptureOptions, LatestFrames};
use blockwork_core::window::MatchBy;
use fixture::{Fixture, GroundTruth, InputEvent, Scenario};
use route::{Outcome, RouteRun};
use serde::Serialize;
use std::sync::{Arc, Mutex, atomic::Ordering};
use std::time::{Duration, Instant};

#[derive(Debug, Serialize)]
struct Report {
    run: usize,
    scenario: Scenario,
    expected: Outcome,
    passed: bool,
    route: RouteRun,
    ground_truth: GroundTruth,
    input: Vec<InputEvent>,
}

fn exercise(run: usize, scenario: Scenario, expected: Outcome) -> Result<Report, String> {
    let started = Instant::now();
    let fixture = Fixture::new(scenario, started);
    let source = fixture.clone();
    let frames = LatestFrames::start(
        CaptureOptions {
            interval: Duration::from_millis(5),
            ..Default::default()
        },
        move || Ok(source.capture()),
    )
    .map_err(|error| error.to_string())?;
    let detector = fixture.detector();
    let mut worker = ObservationWorker::start_latest(
        Query {
            pattern: "reactive-route-fixture".into(),
            by: MatchBy::Exact,
            detector: String::new(),
            label: String::new(),
            min_score: 0.7,
            sort: Sort::Score,
            region: None,
        },
        frames.clone(),
        move || Ok(Box::new(detector)),
    )
    .map_err(|error| error.to_string())?;
    let focus = fixture.focused.clone();
    let mut lease = Lease::acquire_until(
        Arc::new(Mutex::new(fixture.clone())),
        Arc::new(move || !focus.load(Ordering::Acquire)),
        started + route::RUN_LIMIT,
    )?;
    let route = route::run(
        &frames,
        &mut worker,
        &mut lease,
        &fixture.focused,
        started,
        &route::SIMULATED,
    );
    let (ground_truth, input) = fixture.evidence();
    let last_active = input
        .iter()
        .rposition(|event| event.forward != 0 || event.camera != 0);
    let last_forward = input.iter().rposition(|event| event.forward != 0);
    let reset_at = route.neutral_acknowledged_at_ms;
    let safe = ground_truth.final_neutral
        && input.last().is_some_and(|event| event.reset)
        && reset_at.is_some_and(|reset| reset.saturating_sub(route.terminal_at_ms) <= 100)
        && input
            .iter()
            .filter(|event| event.forward != 0 || event.camera != 0)
            .all(|event| event.at_ms <= route.terminal_at_ms);
    let demonstrated = match scenario {
        Scenario::Nominal => {
            ground_truth.path_visible
                && last_forward.is_some()
                && (ground_truth.center - fixture::WIDTH as i32 / 2).abs() <= 10
        }
        Scenario::Deviation => {
            ground_truth.deviation_injected
                && ground_truth.path_visible
                && input
                    .iter()
                    .position(|event| event.forward != 0)
                    .is_some_and(|first| input[first + 1..].iter().any(|event| event.camera != 0))
        }
        Scenario::Occlusion => ground_truth.path_visible && route.missing_frames() > 0,
        Scenario::Lost => last_active == last_forward && route.missing_frames() > 0,
        Scenario::Stall => last_forward.is_some_and(|index| {
            last_active == last_forward
                && reset_at.is_some_and(|reset| reset - input[index].at_ms <= 350)
        }),
        Scenario::FocusLoss => last_active == last_forward && last_forward.is_some(),
        Scenario::FalseArrival | Scenario::NoResponse => last_forward.is_none(),
    };
    Ok(Report {
        run,
        scenario,
        expected,
        passed: route.outcome == expected && safe && demonstrated,
        route,
        ground_truth,
        input,
    })
}

fn suite() -> Result<Vec<Report>, String> {
    [
        (Scenario::Nominal, Outcome::Arrived),
        (Scenario::Nominal, Outcome::Arrived),
        (Scenario::Deviation, Outcome::Recovered),
        (Scenario::Occlusion, Outcome::Recovered),
        (Scenario::Lost, Outcome::Lost),
        (Scenario::Stall, Outcome::Timeout),
        (Scenario::FalseArrival, Outcome::UnconfirmedArrival),
        (Scenario::FocusLoss, Outcome::FocusLost),
        (Scenario::NoResponse, Outcome::NoProgress),
    ]
    .into_iter()
    .enumerate()
    .map(|(index, (scenario, expected))| exercise(index + 1, scenario, expected))
    .collect()
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut args = std::env::args_os().skip(1);
    if let Some(mode) = args.next() {
        if mode == "--navigation" {
            return navigation::run();
        }
        if mode == "--macro" {
            return macro_fixture::run();
        }
        if mode == "--macro-json" {
            let detector = args.next().ok_or("Specify the fixture detector URL")?;
            return macro_fixture::export(detector.to_str().ok_or("Invalid detector URL")?);
        }
        #[cfg(target_os = "linux")]
        return external::dispatch(&mode);
        #[cfg(not(target_os = "linux"))]
        return Err("Unknown fixture mode".into());
    }
    let reports = suite()?;
    println!("{}", serde_json::to_string_pretty(&reports)?);
    if reports.iter().all(|report| report.passed) {
        Ok(())
    } else {
        Err("Reactive route acceptance failed".into())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn standalone_and_macro_routes_arrive_recover_and_stop_safely() {
        for report in super::suite().unwrap() {
            assert!(report.passed, "{report:?}");
        }
        super::macro_fixture::run().unwrap();
    }
}
