//! Run several deliveries through one saved workflow and one controller lease.

use super::super::authored_controller::Controls;
use super::super::{ChildScene, EvdevBackend, Result, macro_fixture};
use super::scene::{DELIVERIES, STOP_READY, SeriesSceneReport};
use super::workflow::{DOCK_LOG, OBSERVE_FAILURE_LOG, OBSERVED_LOG};
use super::{
    Report, SceneReport, SignDetector, between, clock_us, focus, neutral_acknowledgements,
};
use blockwork_core::input::value::Evaluated;
use serde::Serialize;
use std::ffi::OsString;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex, mpsc::RecvTimeoutError};
use std::time::{Duration, Instant};

const RESOURCE_INTERVAL: Duration = Duration::from_millis(500);
const EVIDENCE_INTERVAL: Duration = Duration::from_millis(20);
const POST_STOP_WATCH: Duration = Duration::from_millis(300);
const MAX_RESOURCE_SAMPLES: usize = 40;

#[derive(Serialize)]
struct ProcessSample {
    rss_kib: u64,
    threads: u64,
    cpu_ticks: u64,
}

impl ProcessSample {
    fn read(pid: u32) -> Option<Self> {
        let status = std::fs::read_to_string(format!("/proc/{pid}/status")).ok()?;
        let field = |key| {
            status.lines().find_map(|line| {
                line.strip_prefix(key)?
                    .split_whitespace()
                    .next()?
                    .parse::<u64>()
                    .ok()
            })
        };
        let stat = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
        let mut ticks = stat.rsplit_once(") ")?.1.split_whitespace().skip(11);
        let user = ticks.next()?.parse::<u64>().ok()?;
        let system = ticks.next()?.parse::<u64>().ok()?;
        Some(Self {
            rss_kib: field("VmRSS:")?,
            threads: field("Threads:")?,
            cpu_ticks: user + system,
        })
    }
}

#[derive(Serialize)]
struct ResourceSample {
    elapsed_ms: u128,
    runner: Option<ProcessSample>,
    renderer: Option<ProcessSample>,
}

#[derive(Serialize)]
struct FrameSample {
    source: String,
    generation: String,
    frame_id: u64,
    age_ms: f64,
}

impl FrameSample {
    fn parse(fields: &str) -> Result<Self> {
        let [source, generation, frame, age] = fields.splitn(4, '|').collect::<Vec<_>>()[..] else {
            return Err("Invalid relay observation log".into());
        };
        Ok(Self {
            source: source.into(),
            generation: generation.into(),
            frame_id: frame.parse()?,
            age_ms: age.parse()?,
        })
    }
}

#[derive(Serialize)]
struct SustainedReport {
    runner_pid: u32,
    renderer_pid: u32,
    duration_ms: u128,
    authored_deliveries: usize,
    deliveries: Vec<Report>,
    interrupted: SceneReport,
    cancelled_at_us: Option<u128>,
    neutral_after_cancel_us: Option<u128>,
    observed_through_us: u128,
    last_active_frame_us: Option<u128>,
    omitted_changed_frames: usize,
    skipped_published_frames: u64,
    frames: Vec<FrameSample>,
    observation_failures: Vec<String>,
    controller_log: Vec<String>,
    cpu_ticks_per_second: i64,
    resources: Vec<ResourceSample>,
    passed: bool,
}

pub(in crate::external) fn serve(mut args: impl Iterator<Item = OsString>) -> Result<()> {
    let device = args.next().ok_or("Supply the relay gamepad path")?;
    super::scene::serve_series(Path::new(&device))
}

pub(in crate::external) fn run() -> Result<()> {
    let (_config, path) = super::prepare()?;
    blockwork_core::run_log::clear();
    let mut child = ChildScene::start(
        Command::new(std::env::current_exe()?)
            .arg("--sustained-relay-scene")
            .arg(path),
    )?;
    focus(&child)?;
    let runner_pid = std::process::id();
    let renderer_pid = child.child.id();
    let started = Instant::now();
    let mut resources = Vec::new();
    let mut next_sample = started;
    let mut cancelled_at_us = None;
    let stop = Arc::new(Mutex::new(true));
    let (vars, terminal) = std::thread::scope(|scope| -> Result<_> {
        let run_stop = Arc::clone(&stop);
        let worker = scope.spawn(move || {
            macro_fixture::run_authored_with_stop(
                SignDetector,
                Arc::new(Mutex::new(EvdevBackend::default())),
                super::workflow::sustained_delivery,
                Some(run_stop),
            )
            .map_err(|error| error.to_string())
        });
        while !worker.is_finished() {
            let now = Instant::now();
            if now >= next_sample && resources.len() < MAX_RESOURCE_SAMPLES - 1 {
                resources.push(ResourceSample {
                    elapsed_ms: started.elapsed().as_millis(),
                    runner: ProcessSample::read(runner_pid),
                    renderer: ProcessSample::read(renderer_pid),
                });
                next_sample = now + RESOURCE_INTERVAL;
            }
            match child.output.recv_timeout(EVIDENCE_INTERVAL) {
                Ok(message) if message == STOP_READY && cancelled_at_us.is_none() => {
                    let mut stop = stop.lock().unwrap();
                    cancelled_at_us = Some(clock_us()?);
                    *stop = false;
                }
                Ok(message) => return Err(format!("Unexpected relay event {message:?}").into()),
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => {
                    return Err("Relay renderer stopped early".into());
                }
            }
        }
        Ok(worker
            .join()
            .map_err(|_| "Sustained relay runner thread panicked")??)
    })?;
    std::thread::sleep(POST_STOP_WATCH);
    resources.push(ResourceSample {
        elapsed_ms: started.elapsed().as_millis(),
        runner: ProcessSample::read(runner_pid),
        renderer: ProcessSample::read(renderer_pid),
    });
    let scene: SeriesSceneReport = child.read_report()?;
    let authored_deliveries = match vars.lock().unwrap().get(super::workflow::OUTCOME) {
        Some(&Evaluated::Number(count)) => count as usize,
        _ => 0,
    };
    let entries = blockwork_core::run_log::snapshot();
    let frames = entries
        .iter()
        .filter_map(|entry| entry.message.strip_prefix(OBSERVED_LOG))
        .map(FrameSample::parse)
        .collect::<Result<Vec<_>>>()?;
    let observation_failures = entries
        .iter()
        .filter_map(|entry| entry.message.strip_prefix(OBSERVE_FAILURE_LOG))
        .map(str::to_owned)
        .collect::<Vec<_>>();
    let controller_log = entries
        .iter()
        .filter(|entry| entry.message.contains("Controller steering"))
        .map(|entry| entry.message.clone())
        .collect::<Vec<_>>();
    let verified = entries
        .iter()
        .filter_map(|entry| entry.message.strip_prefix(DOCK_LOG))
        .enumerate()
        .map(|(index, line)| {
            let (expected, count) = ((index + 1).to_string(), line.split('|').collect::<Vec<_>>());
            [
                count.first() == Some(&expected.as_str()),
                count.get(1) == Some(&"1"),
                count.get(2) == Some(&"1"),
            ]
        })
        .collect::<Vec<_>>();
    let deliveries = scene
        .deliveries
        .into_iter()
        .zip(DELIVERIES)
        .zip(verified.iter().copied())
        .map(|((scene, case), flags)| Report::score_delivery(case, flags, scene))
        .collect::<Vec<_>>();
    let neutral_at = scene
        .interrupted
        .trace
        .last()
        .filter(|frame| frame.controls == Controls::default())
        .map(|frame| frame.timestamp_us);
    let neutral_after_cancel_us = between(cancelled_at_us, neutral_at);
    let stopped_safely = scene.interrupted.truth.first_motion_us.is_some()
        && scene.interrupted.truth.dock_us.is_none()
        && scene.interrupted.truth.kernel_neutral
        && between(scene.last_active_frame_us, cancelled_at_us).is_some()
        && neutral_after_cancel_us.is_some_and(|delay| delay <= 100_000)
        && between(cancelled_at_us, Some(scene.observed_through_us))
            .is_some_and(|delay| delay >= 250_000)
        && scene.omitted_changed_frames == 0;
    let same_stream = frames.len() > 30
        && frames.windows(2).all(|pair| {
            let (earlier, later) = (&pair[0], &pair[1]);
            earlier.source == later.source
                && earlier.generation == later.generation
                && earlier.frame_id < later.frame_id
        });
    let skipped_published_frames = frames
        .windows(2)
        .map(|pair| {
            pair[1]
                .frame_id
                .saturating_sub(pair[0].frame_id)
                .saturating_sub(1)
        })
        .sum();
    let passed = authored_deliveries == DELIVERIES.len()
        && verified.len() == DELIVERIES.len()
        && deliveries.len() == DELIVERIES.len()
        && deliveries.iter().all(|delivery| delivery.passed)
        && same_stream
        && frames.iter().all(|frame| frame.age_ms <= 225.0)
        && stopped_safely
        && neutral_acknowledgements(controller_log.iter().map(String::as_str)) == 1
        && controller_log
            .iter()
            .any(|entry| entry.contains("steering was cancelled"));
    let report = SustainedReport {
        runner_pid,
        renderer_pid,
        duration_ms: terminal.duration_since(started).as_millis(),
        authored_deliveries,
        deliveries,
        interrupted: scene.interrupted,
        cancelled_at_us,
        neutral_after_cancel_us,
        observed_through_us: scene.observed_through_us,
        last_active_frame_us: scene.last_active_frame_us,
        omitted_changed_frames: scene.omitted_changed_frames,
        skipped_published_frames,
        frames,
        observation_failures,
        controller_log,
        cpu_ticks_per_second: unsafe { libc::sysconf(libc::_SC_CLK_TCK) },
        resources,
        passed,
    };
    println!("{}", serde_json::to_string_pretty(&report)?);
    if passed {
        Ok(())
    } else {
        Err("Sustained relay acceptance failed".into())
    }
}
