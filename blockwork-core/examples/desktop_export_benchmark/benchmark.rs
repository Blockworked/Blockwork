mod atspi_evidence;
mod evidence;
mod guarded;
mod restart;

use crate::workflow::*;
use blockwork_core::accessibility::{self, Query};
use blockwork_core::config;
use blockwork_core::input::value::{self, Evaluated};
use blockwork_core::macros::Run;
use blockwork_core::macros::backend::UnavailableBackend;
use blockwork_core::macros::runner::{RunOptions, VariableStore};
use blockwork_core::run_log;
use blockwork_core::window::{self, MatchBy};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const POLL: Duration = Duration::from_millis(5);
const STARTUP: Duration = Duration::from_secs(5);
const LIMIT: Duration = Duration::from_secs(8);
const SETTLE: Duration = Duration::from_millis(120);

#[derive(Clone, Copy, PartialEq, Eq)]
enum Scenario {
    Nominal,
    WrongWindow,
    ReplacedWindow,
    ProbeReplacedWindow,
    BlockingDialog,
    ExpiredBlocker,
    CancelAfterAccept,
    GuardedNominal,
    GuardedReplacement,
    GuardedAbsent,
    GuardedExpired,
    GuardedLate,
    GuardedUnobserved,
}

impl Scenario {
    const ALL: [Self; 13] = [
        Self::Nominal,
        Self::WrongWindow,
        Self::ReplacedWindow,
        Self::ProbeReplacedWindow,
        Self::BlockingDialog,
        Self::ExpiredBlocker,
        Self::CancelAfterAccept,
        Self::GuardedNominal,
        Self::GuardedReplacement,
        Self::GuardedAbsent,
        Self::GuardedExpired,
        Self::GuardedLate,
        Self::GuardedUnobserved,
    ];

    fn route(self) -> CommitRoute {
        match self {
            Self::ReplacedWindow => CommitRoute::AfterReplacement,
            Self::ProbeReplacedWindow => CommitRoute::ProbeOriginal,
            Self::GuardedReplacement => CommitRoute::GuardedAfterReplacement,
            Self::GuardedExpired => CommitRoute::GuardedExpired,
            Self::GuardedNominal
            | Self::GuardedAbsent
            | Self::GuardedLate
            | Self::GuardedUnobserved => CommitRoute::Guarded,
            _ => CommitRoute::Ordinary,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Nominal => "nominal",
            Self::WrongWindow => "wrong_window",
            Self::ReplacedWindow => "replaced_window",
            Self::ProbeReplacedWindow => "probe_replaced_window",
            Self::BlockingDialog => "blocking_dialog",
            Self::ExpiredBlocker => "expired_blocker",
            Self::CancelAfterAccept => "cancel_after_accept",
            Self::GuardedNominal => "guarded_nominal",
            Self::GuardedReplacement => "guarded_replacement",
            Self::GuardedAbsent => "guarded_absent",
            Self::GuardedExpired => "guarded_expired",
            Self::GuardedLate => "guarded_late",
            Self::GuardedUnobserved => "guarded_unobserved",
        }
    }
}

#[derive(Serialize)]
struct WindowFocus {
    id: String,
    app: String,
    title: String,
    kwin_unix_ms: i64,
    pid: u32,
}

#[derive(Serialize)]
struct TargetEvent {
    received_mono_us: i64,
    event: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    surface: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    focus: Option<WindowFocus>,
}

fn events(path: &Path) -> Result<Vec<TargetEvent>> {
    let raw = fs::read_to_string(path)?;
    raw.split_inclusive('\n')
        .filter_map(|line| line.strip_suffix('\n'))
        .map(|line| {
            let fields: Vec<_> = line.split('\t').collect();
            match fields.as_slice() {
                [us, "kwin_focus", id, app, title, time, pid] => Ok(TargetEvent {
                    received_mono_us: us.parse()?,
                    event: "kwin_focus".into(),
                    surface: None,
                    focus: Some(WindowFocus {
                        id: (*id).into(),
                        app: (*app).into(),
                        title: (*title).into(),
                        kwin_unix_ms: time.parse()?,
                        pid: pid.parse()?,
                    }),
                }),
                [us, event, surface] => Ok(TargetEvent {
                    received_mono_us: us.parse()?,
                    event: (*event).into(),
                    surface: Some((*surface).into()),
                    focus: None,
                }),
                _ => Err(format!("Invalid target event {line:?}").into()),
            }
        })
        .collect()
}

fn event_time(events: &[TargetEvent], name: &str) -> Option<i64> {
    events
        .iter()
        .find(|event| event.event == name)
        .map(|event| event.received_mono_us)
}

fn focus_of<'a>(events: &'a [TargetEvent], title: &str) -> Option<&'a WindowFocus> {
    events
        .iter()
        .filter_map(|event| event.focus.as_ref())
        .find(|focus| focus.title == title)
}

// The field widths vary by platform.
#[allow(clippy::unnecessary_cast)]
fn clock_us(clock: libc::clockid_t) -> i64 {
    let mut time = libc::timespec {
        tv_sec: 0,
        tv_nsec: 0,
    };
    assert_eq!(unsafe { libc::clock_gettime(clock, &mut time) }, 0);
    time.tv_sec as i64 * 1_000_000 + time.tv_nsec as i64 / 1000
}

fn monotonic_us() -> i64 {
    clock_us(libc::CLOCK_MONOTONIC)
}

#[derive(Clone, Copy, Serialize)]
struct ClockAnchor {
    unix_us: i64,
    mono_us: i64,
    sample_width_us: i64,
}

impl ClockAnchor {
    fn now() -> Self {
        let before = monotonic_us();
        let unix_us = clock_us(libc::CLOCK_REALTIME);
        let after = monotonic_us();
        Self {
            unix_us,
            mono_us: (before + after) / 2,
            sample_width_us: after - before,
        }
    }

    fn unix_ms_to_monotonic_us(self, time: i64) -> i64 {
        self.mono_us + time * 1000 - self.unix_us
    }

    fn uncertainty_us(self, end: Self) -> i64 {
        let drift = (self.unix_us - self.mono_us) - (end.unix_us - end.mono_us);
        1000 + self.sample_width_us.max(end.sample_width_us) + drift.abs()
    }
}

struct Target(Child);

impl Drop for Target {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Target {
    fn spawn(binary: &Path, scenario: &str, case_dir: &Path) -> Result<Self> {
        let stderr = fs::File::create(case_dir.join("target-stderr.log"))?;
        Ok(Self(
            Command::new(binary)
                .arg(case_dir)
                .arg(scenario)
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(stderr)
                .spawn()?,
        ))
    }

    fn check_alive(&mut self) -> Result<()> {
        if let Some(status) = self.0.try_wait()? {
            return Err(
                format!("Fixture target exited early ({status}); see target-stderr.log").into(),
            );
        }
        Ok(())
    }

    fn await_source(&mut self, path: &Path) -> Result<String> {
        let selector = selector(SOURCE_TITLE, "Open export");
        let deadline = Instant::now() + STARTUP;
        loop {
            self.check_alive()?;
            if let Ok(events) = events(path)
                && let Some(focus) = focus_of(&events, SOURCE_TITLE)
                && focus.pid == self.0.id()
                && accessibility::query(&selector, Query::Enabled) == Ok(Evaluated::Bool(true))
            {
                let resolved = window::resolve(SOURCE_TITLE, MatchBy::Exact)?;
                let active = window::resolve("", MatchBy::Any)?;
                if resolved == active && active.id == focus.id {
                    return Ok(active.id);
                }
                return Err(format!(
                    "Fixture source identity mismatch: expected {}, KWin sampled {}, active {}",
                    resolved.id, focus.id, active.id
                )
                .into());
            }
            if Instant::now() >= deadline {
                return Err(format!(
                    "KWin/AT-SPI never exposed a focused fixture source; applications: {:?}; source query: {:?}",
                    accessibility::applications(),
                    accessibility::query(&selector, Query::Enabled),
                ).into());
            }
            std::thread::sleep(Duration::from_millis(40));
        }
    }
}

#[derive(Serialize)]
struct Replacement {
    original_id: String,
    replacement_id: Option<String>,
    released_mono_us: Option<i64>,
    original_atspi: atspi_evidence::Sample,
    replacement_atspi: Option<atspi_evidence::Sample>,
    original_frame_after_replacement: Option<String>,
    original_button_after_replacement: Option<String>,
    invoke_original_button: Option<std::result::Result<bool, String>>,
}

impl Replacement {
    fn start(trace: &[TargetEvent], probe: &atspi_evidence::Probe) -> Result<Self> {
        let original =
            focus_of(trace, EXPORT_TITLE).ok_or("KWin has not seen the export dialog")?;
        let active = window::resolve("", MatchBy::Any)?;
        if active.id != original.id {
            return Err("Original export dialog was not active at the boundary".into());
        }
        let original_atspi = probe.sample()?;
        let result = Command::new("gdbus")
            .args([
                "call",
                "--timeout",
                "2",
                "--session",
                "--dest",
                "org.blockwork.ExportFixture",
                "--object-path",
                "/ExportFixture",
                "--method",
                "org.blockwork.ExportFixture.Replace",
            ])
            .output()?;
        if !result.status.success() {
            return Err(format!(
                "Fixture could not replace export dialog: {}",
                String::from_utf8_lossy(&result.stderr)
            )
            .into());
        }
        Ok(Self {
            original_id: active.id,
            replacement_id: None,
            released_mono_us: None,
            original_atspi,
            replacement_atspi: None,
            original_frame_after_replacement: None,
            original_button_after_replacement: None,
            invoke_original_button: None,
        })
    }

    fn ready_to_release(
        &mut self,
        trace: &[TargetEvent],
        probe: &atspi_evidence::Probe,
        route: CommitRoute,
    ) -> Result<bool> {
        if self.released_mono_us.is_some() {
            return Ok(false);
        }
        let focused = trace.iter().any(|event| {
            event.event == "focus_gained" && event.surface.as_deref() == Some("decoy")
        });
        let replacement = trace
            .iter()
            .filter_map(|event| event.focus.as_ref())
            .find(|focus| focus.title == EXPORT_TITLE && focus.id != self.original_id);
        if let (true, Some(replacement)) = (focused, replacement) {
            let active = window::resolve("", MatchBy::Any)?;
            if active.id != replacement.id {
                return Err("Replacement export dialog was not active before release".into());
            }
            self.replacement_atspi = Some(probe.sample()?);
            self.original_frame_after_replacement =
                Some(probe.stale_state(&self.original_atspi.frame)?);
            self.original_button_after_replacement =
                Some(probe.stale_state(&self.original_atspi.button)?);
            if route == CommitRoute::ProbeOriginal {
                self.invoke_original_button =
                    Some(probe.invoke_exact(&self.original_atspi.button)?);
            }
            self.replacement_id = Some(active.id);
            return Ok(true);
        }
        Ok(false)
    }
}

#[derive(Default, Serialize)]
struct FileObservation {
    last_absent_mono_us: Option<i64>,
    first_present_mono_us: Option<i64>,
    verified_content: bool,
}

impl FileObservation {
    fn poll(&mut self, path: &Path) -> Result<()> {
        if self.first_present_mono_us.is_none() {
            let before = monotonic_us();
            match fs::metadata(path) {
                Ok(info) if info.is_file() => self.first_present_mono_us = Some(monotonic_us()),
                Ok(_) => {
                    return Err(
                        format!("Expected a regular export file at {}", path.display()).into(),
                    );
                }
                Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                    self.last_absent_mono_us = Some(before);
                }
                Err(error) => return Err(error.into()),
            }
        }
        Ok(())
    }
}

#[derive(Serialize)]
struct RunReport {
    id: String,
    scenario: &'static str,
    directory: PathBuf,
    outcome: String,
    macro_outcome: String,
    phase: String,
    error: String,
    failures: Vec<&'static str>,
    source_window_id: String,
    target_pid: u32,
    start: ClockAnchor,
    end: ClockAnchor,
    clock_uncertainty_us: i64,
    stop_requested_mono_us: Option<i64>,
    runner_finished_mono_us: i64,
    target_stop_requested_mono_us: i64,
    target_stopped_mono_us: i64,
    file: FileObservation,
    replacement: Option<Replacement>,
    guarded: Option<guarded::GuardReport>,
    events: Vec<TargetEvent>,
    macro_log: Vec<run_log::Entry>,
    latency_ms: BTreeMap<&'static str, f64>,
}

fn text_var(vars: &VariableStore, name: &str) -> String {
    vars.lock()
        .unwrap()
        .get(name)
        .map(Evaluated::as_text)
        .unwrap_or_default()
}

fn exercise(binary: &Path, dir: PathBuf, scenario: Scenario) -> Result<RunReport> {
    fs::create_dir(&dir)?;
    let source = format!("Fixture report {}\nstatus=ready\n", uuid::Uuid::new_v4());
    fs::write(dir.join(SOURCE_FILE), &source)?;
    let document_path = dir.join("workflow.json");
    let route = scenario.route();
    config::write_macro_file(&document_path, &document(&dir, route))?;
    let document = config::read_macro_file(&document_path)?;

    let event_path = dir.join("target-events.tsv");
    let mut target = Target::spawn(binary, scenario.name(), &dir)?;
    let source_window_id = target.await_source(&event_path)?;
    let target_pid = target.0.id();
    let atspi_probe = matches!(
        scenario,
        Scenario::ReplacedWindow | Scenario::ProbeReplacedWindow | Scenario::GuardedReplacement
    )
    .then(atspi_evidence::Probe::new)
    .transpose()?;

    let id = document.id.clone();
    blockwork_core::permissions::restrict(
        &id,
        vec![
            "ui_automation".into(),
            "files_read".into(),
            "windows".into(),
        ],
    );
    run_log::clear();
    let vars = document.variable_store();
    let stop = Arc::new(Mutex::new(true));
    let mut options = RunOptions::new(
        Arc::new(Mutex::new(UnavailableBackend::default())),
        vars.clone(),
    );
    options.stop_flag = Some(stop.clone());

    let start = ClockAnchor::now();
    let runner = std::thread::spawn(move || {
        document.run_with(options);
        monotonic_us()
    });

    let deadline = Instant::now() + LIMIT;
    let output_path = dir.join(OUTPUT_FILE);
    let mut file = FileObservation::default();
    let mut stop_requested = None;
    let mut replacement: Option<Replacement> = None;
    let mut settled_since = None;
    loop {
        target.check_alive()?;
        file.poll(&output_path)?;
        let trace = events(&event_path)?;
        if let (Some(replacement), Some(probe)) = (&mut replacement, &atspi_probe) {
            if replacement.ready_to_release(&trace, probe, route)? {
                replacement.released_mono_us = Some(monotonic_us());
                fs::write(dir.join(BOUNDARY_RELEASE), "")?;
            }
        } else if let Some(probe) = &atspi_probe
            && run_log::snapshot()
                .iter()
                .any(|entry| entry.message == "export_title_checked")
            && focus_of(&trace, EXPORT_TITLE).is_some()
            && trace.iter().any(|event| {
                event.event == "focus_gained" && event.surface.as_deref() == Some("export")
            })
        {
            replacement = Some(Replacement::start(&trace, probe)?);
        }
        let accepted = event_time(&trace, "commit_accepted").is_some();
        if scenario == Scenario::CancelAfterAccept
            && accepted
            && stop_requested.is_none()
            && !runner.is_finished()
            && run_log::snapshot()
                .iter()
                .any(|entry| entry.message == "wait_output")
        {
            let mut flag = stop.lock().unwrap();
            stop_requested = Some(monotonic_us());
            *flag = false;
        }
        let settled = runner.is_finished()
            && match scenario {
                Scenario::ExpiredBlocker => event_time(&trace, "response_available").is_some(),
                Scenario::CancelAfterAccept | Scenario::GuardedNominal | Scenario::GuardedLate => {
                    file.first_present_mono_us.is_some()
                }
                _ => true,
            };
        if settled && settled_since.get_or_insert_with(Instant::now).elapsed() >= SETTLE {
            break;
        }
        if Instant::now() >= deadline {
            *stop.lock().unwrap() = false;
            return Err(format!(
                "Benchmark case exceeded {} seconds: {}",
                LIMIT.as_secs(),
                dir.display()
            )
            .into());
        }
        std::thread::sleep(POLL);
    }

    let runner_finished = runner.join().map_err(|_| "Benchmark runner panicked")?;
    let observed_through = monotonic_us();
    let events = events(&event_path)?;
    let target_stop_requested = monotonic_us();
    drop(target);
    let target_stopped = monotonic_us();
    let end = ClockAnchor::now();
    if file.first_present_mono_us.is_some() {
        file.verified_content = fs::read(output_path)? == source.as_bytes();
    }

    let macro_log: Vec<_> = run_log::snapshot()
        .into_iter()
        .filter(|entry| entry.macro_id == id)
        .collect();
    let guarded = match route {
        CommitRoute::Guarded
        | CommitRoute::GuardedAfterReplacement
        | CommitRoute::GuardedExpired => Some(guarded::GuardReport::from_log(
            &macro_log,
            &events,
            start,
            observed_through,
        )?),
        _ => None,
    };
    let macro_outcome = text_var(&vars, "outcome");
    let mut report = RunReport {
        id,
        scenario: scenario.name(),
        directory: dir,
        outcome: if stop_requested.is_some() {
            "cancelled".into()
        } else {
            macro_outcome.clone()
        },
        macro_outcome,
        phase: text_var(&vars, "phase"),
        error: text_var(&vars, "error"),
        failures: vec![],
        source_window_id,
        target_pid,
        start,
        end,
        clock_uncertainty_us: start.uncertainty_us(end),
        stop_requested_mono_us: stop_requested,
        runner_finished_mono_us: runner_finished,
        target_stop_requested_mono_us: target_stop_requested,
        target_stopped_mono_us: target_stopped,
        file,
        replacement,
        guarded,
        events,
        macro_log,
        latency_ms: BTreeMap::new(),
    };
    report.check(scenario);
    report.measure();
    Ok(report)
}

fn validate_environment(state: &Path) -> Result<()> {
    if std::env::var_os("XDG_RUNTIME_DIR") != Some(state.join("runtime").into_os_string())
        || std::env::var("WAYLAND_DISPLAY").as_deref() != Ok("wayland-blockwork-export")
        || std::env::var_os("DISPLAY").is_some()
    {
        return Err("Benchmark needs the private KWin session from run.sh".into());
    }
    Ok(())
}

fn initialize(state: &Path) -> Result<()> {
    config::set_config_dir_override(state.join("blockwork-config"));
    config::save_settings(&config::AppSettings {
        ui_automation_enabled: Some(true),
        ..Default::default()
    })?;
    value::register_blockwork_operators();

    Ok(())
}

pub(super) fn run() -> Result<()> {
    let mut args = std::env::args_os().skip(1);
    let state = PathBuf::from(
        std::env::var_os("BLOCKWORK_EXPORT_FIXTURE_STATE")
            .ok_or("Use scripts/desktop-export-benchmark/run.sh")?,
    );
    validate_environment(&state)?;
    let first = args.next().ok_or("Expected artifact directory")?;
    if first == "--restart-worker" {
        config::set_config_dir_override(state.join("blockwork-config"));
        value::register_blockwork_operators();
        return restart::worker(args);
    }
    let artifacts = PathBuf::from(first).canonicalize()?;
    let target = PathBuf::from(args.next().ok_or("Expected target executable")?).canonicalize()?;
    let repeats: usize = args
        .next()
        .ok_or("Expected repeat count")?
        .to_string_lossy()
        .parse()?;
    if !(1..=50).contains(&repeats) {
        return Err("Repeat count must be between 1 and 50".into());
    }
    initialize(&state)?;

    let mut reports = Vec::new();
    for iteration in 1..=repeats {
        for scenario in Scenario::ALL {
            let directory = artifacts.join(format!("{iteration:02}-{}", scenario.name()));
            let report = exercise(&target, directory, scenario)?;
            let path = report.directory.join("report.json");
            fs::write(path, serde_json::to_vec_pretty(&report)?)?;
            eprintln!(
                "{iteration:02} {}: {}",
                scenario.name(),
                if report.failures.is_empty() {
                    "passed".into()
                } else {
                    report.failures.join("; ")
                }
            );
            reports.push(report);
        }
    }
    let restart_result = restart::run(&target, &artifacts, repeats)?;
    let passed = reports
        .iter()
        .filter(|report| report.failures.is_empty())
        .count();
    let summary = serde_json::json!({
        "passed": passed + restart_result.passed,
        "total": reports.len() + restart_result.total,
        "restart": restart_result,
        "file_poll_interval_ms": POLL.as_millis(),
        "blocker_wait_budget_ms": BLOCKER_BUDGET_MS,
        "max_clock_uncertainty_us": reports.iter().map(|report| report.clock_uncertainty_us).max(),
        "distribution_ms": evidence::summarize(&reports),
    });
    fs::write(
        artifacts.join("summary.json"),
        serde_json::to_vec_pretty(&summary)?,
    )?;
    if passed != reports.len() || restart_result.passed != restart_result.total {
        return Err(format!(
            "{}/{} cases passed; see {}",
            passed + restart_result.passed,
            reports.len() + restart_result.total,
            artifacts.display()
        )
        .into());
    }
    Ok(())
}
