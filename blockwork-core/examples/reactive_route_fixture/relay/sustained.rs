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
use std::collections::{BTreeMap, VecDeque};
use std::ffi::OsString;
use std::path::Path;
use std::process::Command;
use std::sync::{Arc, Mutex, mpsc::RecvTimeoutError};
use std::time::{Duration, Instant};

const LOG_INTERVAL: Duration = Duration::from_millis(500);
const EVIDENCE_INTERVAL: Duration = Duration::from_millis(20);
const POST_STOP_WATCH: Duration = Duration::from_millis(300);
const MAX_RESOURCE_SAMPLES: usize = 40;
const EDGE_FRAMES: usize = 8;
const MAX_CONTROLLER_LOG: usize = 16;

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub(in crate::external) enum Schedule {
    Short,
    Soak,
}

impl Schedule {
    fn name(self) -> &'static str {
        match self {
            Self::Short => "short",
            Self::Soak => "soak",
        }
    }

    pub(super) fn deliveries(self) -> usize {
        match self {
            Self::Short => DELIVERIES.len(),
            Self::Soak => DELIVERIES.len() * 15,
        }
    }

    pub(super) fn limit(self) -> Duration {
        Duration::from_secs(match self {
            Self::Short => 18,
            Self::Soak => 165,
        })
    }

    fn minimum(self) -> Duration {
        match self {
            Self::Short => Duration::ZERO,
            Self::Soak => Duration::from_secs(120),
        }
    }

    fn resource_interval(self) -> Duration {
        match self {
            Self::Short => Duration::from_millis(500),
            Self::Soak => Duration::from_secs(5),
        }
    }
}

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

struct LogEvidence {
    cursor: u64,
    omitted_entries: u64,
    accepted: u64,
    skipped: u64,
    same_stream: bool,
    max_age_ms: f64,
    first: Vec<FrameSample>,
    recent: VecDeque<FrameSample>,
    unavailable: BTreeMap<String, u64>,
    verified: Vec<[bool; 3]>,
    controller_log: Vec<String>,
}

impl LogEvidence {
    fn new() -> Self {
        Self {
            cursor: blockwork_core::run_log::revision(),
            omitted_entries: 0,
            accepted: 0,
            skipped: 0,
            same_stream: true,
            max_age_ms: 0.0,
            first: Vec::new(),
            recent: VecDeque::new(),
            unavailable: BTreeMap::new(),
            verified: Vec::new(),
            controller_log: Vec::new(),
        }
    }

    fn collect(&mut self, schedule: Schedule) -> Result<()> {
        for entry in blockwork_core::run_log::snapshot() {
            if entry.seq <= self.cursor {
                continue;
            }
            self.omitted_entries += entry.seq - self.cursor - 1;
            self.cursor = entry.seq;
            if let Some(fields) = entry.message.strip_prefix(OBSERVED_LOG) {
                let frame = FrameSample::parse(fields)?;
                if let Some(previous) = self.recent.back().or_else(|| self.first.last()) {
                    self.same_stream &= previous.source == frame.source
                        && previous.generation == frame.generation
                        && previous.frame_id < frame.frame_id;
                    self.skipped += frame
                        .frame_id
                        .saturating_sub(previous.frame_id)
                        .saturating_sub(1);
                }
                self.accepted += 1;
                self.max_age_ms = self.max_age_ms.max(frame.age_ms);
                let head_limit = match schedule {
                    Schedule::Short => 180,
                    Schedule::Soak => EDGE_FRAMES,
                };
                if self.first.len() < head_limit {
                    self.first.push(frame);
                } else {
                    if self.recent.len() == EDGE_FRAMES {
                        self.recent.pop_front();
                    }
                    self.recent.push_back(frame);
                }
            } else if let Some(status) = entry.message.strip_prefix(OBSERVE_FAILURE_LOG) {
                *self.unavailable.entry(status.into()).or_default() += 1;
            } else if let Some(line) = entry.message.strip_prefix(DOCK_LOG) {
                if self.verified.len() <= schedule.deliveries() {
                    let expected = (self.verified.len() + 1).to_string();
                    let mut fields = line.split('|');
                    self.verified.push([
                        fields.next() == Some(expected.as_str()),
                        fields.next() == Some("1"),
                        fields.next() == Some("1"),
                    ]);
                }
            } else if entry.message.contains("Controller steering") {
                if self.controller_log.len() == MAX_CONTROLLER_LOG {
                    return Err("Controller log reached its evidence limit".into());
                }
                self.controller_log.push(entry.message);
            }
        }
        Ok(())
    }
}

#[derive(Serialize)]
struct SustainedReport {
    schedule: Schedule,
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
    accepted_observations: u64,
    stale_observations: u64,
    skipped_published_frames: u64,
    oldest_accepted_ms: f64,
    omitted_run_log_entries: u64,
    frames: Vec<FrameSample>,
    observation_failures: BTreeMap<String, u64>,
    controller_log: Vec<String>,
    cpu_ticks_per_second: i64,
    resources: Vec<ResourceSample>,
    passed: bool,
}

pub(in crate::external) fn serve(mut args: impl Iterator<Item = OsString>) -> Result<()> {
    let device = args.next().ok_or("Supply the relay gamepad path")?;
    let schedule = match args.next().as_deref().and_then(|mode| mode.to_str()) {
        Some("short") => Schedule::Short,
        Some("soak") => Schedule::Soak,
        _ => return Err("Supply the relay schedule (short or soak)".into()),
    };
    super::scene::serve_series(Path::new(&device), schedule)
}

pub(in crate::external) fn run(schedule: Schedule) -> Result<()> {
    let (_config, path) = super::prepare()?;
    blockwork_core::run_log::clear();
    let mut evidence = LogEvidence::new();
    let mut child = ChildScene::start(
        Command::new(std::env::current_exe()?)
            .arg("--sustained-relay-scene")
            .arg(path)
            .arg(schedule.name()),
    )?;
    focus(&child)?;
    let runner_pid = std::process::id();
    let renderer_pid = child.child.id();
    let started = Instant::now();
    let mut resources = Vec::new();
    let mut next_sample = started;
    let mut next_log = started;
    let mut cancelled_at_us = None;
    let stop = Arc::new(Mutex::new(true));
    let (vars, terminal) = std::thread::scope(|scope| -> Result<_> {
        let run_stop = Arc::clone(&stop);
        let worker = scope.spawn(move || {
            macro_fixture::run_authored_with_stop(
                SignDetector,
                Arc::new(Mutex::new(EvdevBackend::default())),
                |detector| super::workflow::sustained_delivery(detector, schedule),
                Some(run_stop),
            )
            .map_err(|error| error.to_string())
        });
        while !worker.is_finished() {
            let now = Instant::now();
            if now >= next_log {
                if let Err(error) = evidence.collect(schedule) {
                    *stop.lock().unwrap() = false;
                    return Err(error);
                }
                next_log = now + LOG_INTERVAL;
            }
            if now >= next_sample && resources.len() < MAX_RESOURCE_SAMPLES - 1 {
                resources.push(ResourceSample {
                    elapsed_ms: started.elapsed().as_millis(),
                    runner: ProcessSample::read(runner_pid),
                    renderer: ProcessSample::read(renderer_pid),
                });
                next_sample = now + schedule.resource_interval();
            }
            match child.output.recv_timeout(EVIDENCE_INTERVAL) {
                Ok(message) if message == STOP_READY && cancelled_at_us.is_none() => {
                    let mut stop = stop.lock().unwrap();
                    cancelled_at_us = Some(clock_us()?);
                    *stop = false;
                }
                Ok(message) => {
                    *stop.lock().unwrap() = false;
                    return Err(format!("Unexpected relay event {message:?}").into());
                }
                Err(RecvTimeoutError::Timeout) => continue,
                Err(RecvTimeoutError::Disconnected) => {
                    *stop.lock().unwrap() = false;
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
    evidence.collect(schedule)?;
    let scene_delivery_count = scene.deliveries.len();
    let deliveries = scene
        .deliveries
        .into_iter()
        .zip(DELIVERIES.into_iter().cycle())
        .zip(evidence.verified.iter().copied())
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
    let duration = terminal.duration_since(started);
    let resources_complete = resources.len() >= 3
        && resources
            .iter()
            .all(|sample| sample.runner.is_some() && sample.renderer.is_some())
        && resources
            .first()
            .is_some_and(|sample| sample.elapsed_ms < 1_000)
        && resources[resources.len() - 2].elapsed_ms
            + schedule.resource_interval().as_millis()
            + EVIDENCE_INTERVAL.as_millis()
            >= duration.as_millis();
    let passed = duration >= schedule.minimum()
        && authored_deliveries == schedule.deliveries()
        && evidence.verified.len() == schedule.deliveries()
        && scene_delivery_count == schedule.deliveries()
        && deliveries.len() == schedule.deliveries()
        && deliveries.iter().all(|delivery| delivery.passed)
        && evidence.same_stream
        && evidence.accepted > 30
        && evidence.max_age_ms <= 225.0
        && evidence.omitted_entries == 0
        && resources_complete
        && stopped_safely
        && neutral_acknowledgements(evidence.controller_log.iter().map(String::as_str)) == 1
        && evidence
            .controller_log
            .iter()
            .any(|entry| entry.contains("steering was cancelled"));
    let report = SustainedReport {
        schedule,
        runner_pid,
        renderer_pid,
        duration_ms: duration.as_millis(),
        authored_deliveries,
        deliveries,
        interrupted: scene.interrupted,
        cancelled_at_us,
        neutral_after_cancel_us,
        observed_through_us: scene.observed_through_us,
        last_active_frame_us: scene.last_active_frame_us,
        omitted_changed_frames: scene.omitted_changed_frames,
        accepted_observations: evidence.accepted,
        stale_observations: evidence.unavailable.get("staleFrame").copied().unwrap_or(0),
        skipped_published_frames: evidence.skipped,
        oldest_accepted_ms: evidence.max_age_ms,
        omitted_run_log_entries: evidence.omitted_entries,
        frames: evidence.first.into_iter().chain(evidence.recent).collect(),
        observation_failures: evidence.unavailable,
        controller_log: evidence.controller_log,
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
