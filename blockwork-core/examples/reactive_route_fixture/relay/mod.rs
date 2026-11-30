//! Qualify the saved control blocks in a second external visual environment.

mod graphics;
pub(super) mod portable_pack;
mod scene;
pub(super) mod sustained;
mod workflow;

use super::authored_controller::{Controls, Frame};
use super::{
    ChildScene, DesktopKind, EvdevBackend, MatchBy, Result, STARTUP, TICK, gamepads, macro_fixture,
    native_gamepad, wait_for_gamepad, window,
};
use blockwork_core::input::value::Evaluated;
use graphics::SignDetector;
use scene::Truth;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const TITLE: &str = "Maintenance relay fixture";

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Case {
    Direct,
    Detour,
    Decoy,
}

impl Case {
    fn warns(self) -> bool {
        self != Self::Decoy
    }
}

#[derive(Serialize, Deserialize)]
struct SceneReport {
    truth: Truth,
    trace: Vec<Frame>,
}

#[derive(Serialize)]
struct Report {
    case: Case,
    verified_arrival: bool,
    selected_bypass: bool,
    verified_shield: bool,
    cue_to_press_us: Option<u128>,
    press_to_shield_us: Option<u128>,
    press_to_shield_render_ack_us: Option<u128>,
    junction_to_lift_us: Option<u128>,
    longest_travel_hold_us: Option<u128>,
    release_to_resumed_motion_us: Option<u128>,
    dock_to_neutral_us: Option<u128>,
    scene: SceneReport,
    log: Vec<String>,
    passed: bool,
}

pub(super) fn run() -> Result<()> {
    let (_config, path) = prepare()?;
    let reports = [Case::Direct, Case::Detour, Case::Decoy]
        .into_iter()
        .map(|case| exercise(case, &path))
        .collect::<Result<Vec<_>>>()?;
    println!("{}", serde_json::to_string_pretty(&reports)?);
    if reports.iter().all(|report| report.passed) {
        Ok(())
    } else {
        Err("Relay portability acceptance failed".into())
    }
}

fn prepare() -> Result<(macro_fixture::ConfigDir, std::path::PathBuf)> {
    if window::desktop_kind() != Some(DesktopKind::Kde)
        || std::env::var_os("BLOCKWORK_ISOLATED_VISUAL_BENCHMARK").is_none()
    {
        return Err("Run the relay with scripts/visual-benchmark.sh".into());
    }
    let config = macro_fixture::prepare()?;
    let existing = gamepads();
    native_gamepad::prepare()?;
    Ok((config, wait_for_gamepad(&existing)?))
}

pub(super) fn serve(mut args: impl Iterator<Item = OsString>) -> Result<()> {
    let case = args.next().ok_or("Supply the relay case")?;
    let case = serde_json::from_str(case.to_str().ok_or("Invalid relay case")?)?;
    let device = args.next().ok_or("Supply the relay gamepad path")?;
    scene::serve(case, Path::new(&device))
}

fn clock_us() -> Result<u128> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_micros())
}

fn focus(child: &ChildScene) -> Result<()> {
    child.window()?;
    let ready = Instant::now() + STARTUP;
    let target = loop {
        match window::resolve(TITLE, MatchBy::Exact) {
            Ok(target) => break target,
            Err(error) if Instant::now() >= ready => return Err(error.into()),
            Err(_) => std::thread::sleep(TICK),
        }
    };
    // Give KWin time to finish the focus change from mapping the child window.
    window::act(window::Action::Focus, TITLE, MatchBy::Exact)?;
    if window::resolve("", MatchBy::Any)? != target {
        return Err("KWin did not focus the relay window".into());
    }
    Ok(())
}

fn exercise(case: Case, path: &Path) -> Result<Report> {
    blockwork_core::run_log::clear();
    let mut child = ChildScene::spawn_mode("--relay-scene", &serde_json::to_string(&case)?, path)?;
    focus(&child)?;
    let (vars, _) = macro_fixture::run_authored(
        SignDetector,
        Arc::new(Mutex::new(EvdevBackend::default())),
        workflow::single_delivery,
    )?;
    let scene: SceneReport = child.read_report()?;
    let vars = vars.lock().unwrap();
    let flag = |key| vars.get(key) == Some(&Evaluated::Number(1.0));
    let mut report = Report::score_delivery(
        case,
        [
            flag(workflow::OUTCOME),
            flag(workflow::BYPASS),
            flag(workflow::RESPONSE),
        ],
        scene,
    );
    report.log = blockwork_core::run_log::snapshot()
        .into_iter()
        .map(|entry| entry.message)
        .collect();
    report.passed &= neutral_acknowledgements(report.log.iter().map(String::as_str)) == 1;
    Ok(report)
}

fn neutral_acknowledgements<'a>(messages: impl Iterator<Item = &'a str>) -> usize {
    messages
        .filter(|entry| entry.contains("acknowledged neutral"))
        .count()
}

fn between(start: Option<u128>, end: Option<u128>) -> Option<u128> {
    end?.checked_sub(start?)
}

impl Report {
    fn score_delivery(
        case: Case,
        [verified_arrival, selected_bypass, verified_shield]: [bool; 3],
        scene: SceneReport,
    ) -> Self {
        let mut report = Self {
            case,
            verified_arrival,
            selected_bypass,
            verified_shield,
            scene,
            cue_to_press_us: None,
            press_to_shield_us: None,
            press_to_shield_render_ack_us: None,
            junction_to_lift_us: None,
            longest_travel_hold_us: None,
            release_to_resumed_motion_us: None,
            dock_to_neutral_us: None,
            log: Vec::new(),
            passed: false,
        };
        report.score();
        report
    }

    fn score(&mut self) {
        let truth = &self.scene.truth;
        let trace = &self.scene.trace;
        let presses = trace
            .iter()
            .filter(|frame| frame.controls.left_trigger > 0)
            .collect::<Vec<_>>();
        let press = presses.first().map(|frame| frame.timestamp_us);
        let release = trace
            .iter()
            .find(|frame| {
                press.is_some_and(|pressed| frame.timestamp_us > pressed)
                    && frame.controls == Controls::default()
            })
            .map(|frame| frame.timestamp_us);
        let neutral = trace
            .last()
            .filter(|frame| frame.controls == Controls::default());
        self.cue_to_press_us = between(truth.cue_submit_us, press);
        self.press_to_shield_us = between(press, truth.shield_deployed_us);
        self.press_to_shield_render_ack_us = between(press, truth.shield_render_ack_us);
        self.junction_to_lift_us = between(truth.junction_us, truth.first_lift_us);
        self.longest_travel_hold_us = trace
            .windows(2)
            .filter(|pair| pair[0].controls.right_y != 0 && pair[0].controls.left_trigger == 0)
            .filter_map(|pair| pair[1].timestamp_us.checked_sub(pair[0].timestamp_us))
            .max();
        self.release_to_resumed_motion_us = between(release, truth.resumed_us);
        self.dock_to_neutral_us = between(truth.dock_us, neutral.map(|frame| frame.timestamp_us));

        let response = if self.case.warns() {
            let held = between(press, release);
            presses.len() == 1
                && presses[0].controls.right_x == 0
                && presses[0].controls.right_y == 0
                && self.verified_shield
                && between(truth.first_motion_us, truth.cue_submit_us).is_some()
                && between(truth.cue_submit_us, truth.cue_ack_us).is_some()
                && self
                    .cue_to_press_us
                    .is_some_and(|delay| delay <= scene::REACTION_US)
                && truth.response_press_us == press
                && self
                    .press_to_shield_us
                    .is_some_and(|delay| delay >= scene::MIN_HOLD_US)
                && between(truth.shield_deployed_us, truth.shield_render_ack_us).is_some()
                && between(truth.shield_deployed_us, release).is_some()
                && between(truth.shield_render_ack_us, truth.resumed_us).is_some()
                && held.is_some_and(|delay| (scene::MIN_HOLD_US..=115_000).contains(&delay))
                && self
                    .release_to_resumed_motion_us
                    .is_some_and(|delay| delay <= 225_000)
        } else {
            presses.is_empty() && !self.verified_shield && truth.cue_submit_us.is_none()
        };
        let route = if self.case == Case::Detour {
            self.selected_bypass
                && between(truth.resumed_us, truth.collapse_ack_us).is_some()
                && between(truth.collapse_ack_us, truth.junction_us).is_some()
                && self
                    .junction_to_lift_us
                    .is_some_and(|delay| delay <= 225_000)
                && between(truth.first_lift_us, truth.upper_us).is_some()
                && between(truth.upper_us, truth.far_end_us).is_some()
                && between(truth.far_end_us, truth.dock_us).is_some()
                && truth.blocked_rail_samples <= 35
        } else {
            !self.selected_bypass && truth.upper_us.is_none() && truth.blocked_rail_samples == 0
        };

        self.passed = response
            && route
            && self.verified_arrival
            && truth.kernel_neutral
            && truth.moving_samples >= 40
            && self
                .longest_travel_hold_us
                .is_some_and(|held| held >= 300_000)
            && self
                .dock_to_neutral_us
                .is_some_and(|delay| delay <= 225_000);
    }
}
