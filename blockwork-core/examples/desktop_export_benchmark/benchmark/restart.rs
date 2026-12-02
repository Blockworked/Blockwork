use super::{
    FileObservation, LIMIT, POLL, Result, SETTLE, Target, TargetEvent, event_time, events,
    monotonic_us, text_var,
};
use crate::workflow::{self, CommitRoute, OUTPUT_FILE, SOURCE_FILE, WAIT_MS};
use blockwork_core::accessibility::bound_invoke::{Dispatch, Refusal};
use blockwork_core::config;
use blockwork_core::macros::backend::UnavailableBackend;
use blockwork_core::macros::runner::RunOptions;
use blockwork_core::macros::{Macro, Run};
use blockwork_core::run_log;
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Write};
use std::os::unix::process::ExitStatusExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Instant;

const CHECKPOINT: &str = "progress.json";
const INITIAL_MACRO: &str = "workflow.json";
const RECOVERY_MACRO: &str = "reconcile.json";
const RETRY_MACRO: &str = "retry.json";
const DISPATCH_TRACE: &str = "interrupted-run-log.json";
const RECOVERY_REPORT: &str = "recovery.json";
const RESTART_LAG_LIMIT_US: i64 = 5_000_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct PendingEffect {
    workflow_id: String,
    recovery_id: String,
    expected_source: String,
    issued_mono_us: i64,
    attempt: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "state")]
enum Checkpoint {
    Pending {
        effect: PendingEffect,
    },
    RefusedBeforeDispatch {
        effect: PendingEffect,
        retry_id: String,
    },
    Verified {
        effect: PendingEffect,
    },
}

fn write_checkpoint(dir: &Path, checkpoint: &Checkpoint) -> Result<()> {
    let temp = dir.join("progress.tmp");
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&temp)?;
    file.write_all(&serde_json::to_vec_pretty(checkpoint)?)?;
    file.sync_all()?;
    fs::rename(temp, dir.join(CHECKPOINT))?;
    File::open(dir)?.sync_all()?;
    Ok(())
}

fn load_checkpoint(dir: &Path) -> Result<Checkpoint> {
    Ok(serde_json::from_slice(&fs::read(dir.join(CHECKPOINT))?)?)
}

fn start_macro(
    document: Macro,
    permissions: Vec<String>,
) -> (
    blockwork_core::macros::runner::VariableStore,
    thread::JoinHandle<()>,
) {
    blockwork_core::permissions::restrict(&document.id, permissions);
    let vars = document.variable_store();
    let options = RunOptions::new(
        Arc::new(Mutex::new(UnavailableBackend::default())),
        vars.clone(),
    );
    (vars, thread::spawn(move || document.run_with(options)))
}

fn action_permissions() -> Vec<String> {
    vec![
        "ui_automation".into(),
        "files_read".into(),
        "windows".into(),
    ]
}

fn write_trace(dir: &Path, log: &[run_log::Entry]) -> Result<()> {
    let trace = dir.join(DISPATCH_TRACE);
    let temp = trace.with_extension("tmp");
    fs::write(&temp, serde_json::to_vec_pretty(log)?)?;
    fs::rename(&temp, trace)?;
    Ok(())
}

fn dispatch(dir: &Path, expect_refusal: bool) -> Result<()> {
    if dir.join(CHECKPOINT).try_exists()? || dir.join(OUTPUT_FILE).try_exists()? {
        return Err("Dispatch requires a fresh case directory and an absent export".into());
    }
    let document = config::read_macro_file(&dir.join(INITIAL_MACRO))?;
    let recovery = config::read_macro_file(&dir.join(RECOVERY_MACRO))?;
    let expected_source = fs::read_to_string(dir.join(SOURCE_FILE))?;
    File::open(dir.join(SOURCE_FILE))?.sync_all()?;
    let effect = PendingEffect {
        workflow_id: document.id.clone(),
        recovery_id: recovery.id,
        expected_source,
        issued_mono_us: monotonic_us(),
        attempt: 1,
    };
    let pending = Checkpoint::Pending {
        effect: effect.clone(),
    };
    write_checkpoint(dir, &pending)?;
    let (vars, runner) = start_macro(document, action_permissions());
    if expect_refusal {
        runner.join().map_err(|_| "Dispatch runner panicked")?;
        write_trace(dir, &run_log::snapshot())?;
        if text_var(&vars, "outcome") != "rejected"
            || !matches!(
                dispatch_evidence(dir)?,
                Some(Dispatch::NotSent(Refusal::Expired))
            )
        {
            return Err("Expected a completed runner with explicit pre-dispatch expiry".into());
        }
        let retry = config::read_macro_file(&dir.join(RETRY_MACRO))?;
        return write_checkpoint(
            dir,
            &Checkpoint::RefusedBeforeDispatch {
                effect,
                retry_id: retry.id,
            },
        );
    }
    let mut captured = false;
    while !runner.is_finished() {
        let log = run_log::snapshot();
        if !captured
            && log
                .iter()
                .any(|entry| entry.message == "before_export_checkpoint")
        {
            write_trace(dir, &log)?;
            captured = true;
        }
        thread::sleep(POLL);
    }
    runner.join().map_err(|_| "Dispatch runner panicked")?;
    Err("The initial macro exited before the driver interrupted it".into())
}

#[derive(Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Decision {
    VerifiedOutput,
    Unknown,
}

#[derive(Serialize, Deserialize)]
struct Recovery {
    pid: u32,
    workflow_id: String,
    started_mono_us: i64,
    finished_mono_us: i64,
    decision: Decision,
    macro_outcome: String,
    macro_error: String,
    independently_matched: bool,
    retry_authorized: bool,
    log_messages: Vec<String>,
}

fn recover(dir: &Path) -> Result<()> {
    let started_mono_us = monotonic_us();
    let (mut effect, document, permissions, retry_authorized) = match load_checkpoint(dir)? {
        Checkpoint::Pending { effect } => {
            let document = config::read_macro_file(&dir.join(RECOVERY_MACRO))?;
            if document.id != effect.recovery_id {
                return Err("Recovery workflow does not match the checkpoint".into());
            }
            (effect, document, vec!["files_read".into()], false)
        }
        Checkpoint::RefusedBeforeDispatch { effect, retry_id } => {
            let document = config::read_macro_file(&dir.join(RETRY_MACRO))?;
            if document.id != retry_id
                || effect.attempt != 1
                || dir.join(OUTPUT_FILE).try_exists()?
            {
                return Err(
                    "Retry must match the recorded workflow, attempt and absent output".into(),
                );
            }
            (effect, document, action_permissions(), true)
        }
        Checkpoint::Verified { .. } => {
            return Err("The export checkpoint is already verified".into());
        }
    };
    if fs::read(dir.join(SOURCE_FILE))? != effect.expected_source.as_bytes() {
        return Err("Source does not match the checkpoint".into());
    }
    if retry_authorized {
        effect.attempt = 2;
        effect.issued_mono_us = monotonic_us();
        write_checkpoint(
            dir,
            &Checkpoint::Pending {
                effect: effect.clone(),
            },
        )?;
    }
    let (vars, runner) = start_macro(document, permissions);
    runner.join().map_err(|_| "Recovery runner panicked")?;
    let macro_outcome = text_var(&vars, "outcome");
    let independently_matched = match fs::read(dir.join(OUTPUT_FILE)) {
        Ok(bytes) => bytes == effect.expected_source.as_bytes(),
        Err(error) if error.kind() == ErrorKind::NotFound => false,
        Err(error) => return Err(error.into()),
    };
    let decision = if macro_outcome == "verified" && independently_matched {
        write_checkpoint(
            dir,
            &Checkpoint::Verified {
                effect: effect.clone(),
            },
        )?;
        Decision::VerifiedOutput
    } else {
        Decision::Unknown
    };
    let report = Recovery {
        pid: std::process::id(),
        workflow_id: effect.workflow_id,
        started_mono_us,
        finished_mono_us: monotonic_us(),
        decision,
        macro_outcome,
        macro_error: text_var(&vars, "error"),
        independently_matched,
        retry_authorized,
        log_messages: run_log::snapshot()
            .into_iter()
            .map(|entry| entry.message)
            .collect(),
    };
    fs::write(
        dir.join(RECOVERY_REPORT),
        serde_json::to_vec_pretty(&report)?,
    )?;
    Ok(())
}

pub(super) fn worker(mut args: impl Iterator<Item = OsString>) -> Result<()> {
    let action = args.next().ok_or("Expected restart action")?;
    let dir = PathBuf::from(args.next().ok_or("Expected restart case directory")?);
    match action.to_str() {
        Some("dispatch") => dispatch(&dir, false),
        Some("refuse") => dispatch(&dir, true),
        Some("recover") => recover(&dir),
        _ => Err("Invalid restart action".into()),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Case {
    Verified,
    Unknown,
    StaleOutput,
    PreDispatchRefusal,
    AppReplacement,
}

impl Case {
    const ALL: [Self; 5] = [
        Self::Verified,
        Self::Unknown,
        Self::StaleOutput,
        Self::PreDispatchRefusal,
        Self::AppReplacement,
    ];

    fn name(self) -> &'static str {
        match self {
            Self::Verified => "restart_verified",
            Self::Unknown => "restart_unknown",
            Self::StaleOutput => "restart_stale_output",
            Self::PreDispatchRefusal => "restart_refused_retry",
            Self::AppReplacement => "restart_app_replaced",
        }
    }

    fn boundary(self) -> Option<&'static str> {
        match self {
            Self::Verified | Self::AppReplacement => Some("commit_accepted"),
            Self::Unknown | Self::StaleOutput => Some("commit_ignored"),
            Self::PreDispatchRefusal => None,
        }
    }
}

#[derive(Serialize)]
struct ReplacedTarget {
    replacement_pid: u32,
    replacement_window_id: String,
    replacement_ready_mono_us: i64,
    original_stopped_mono_us: i64,
    original_events: Vec<TargetEvent>,
}

#[derive(Serialize)]
struct Report {
    case: &'static str,
    target_pid: u32,
    source_window_id: String,
    dispatch_pid: u32,
    dispatch_exit_signal: Option<i32>,
    dispatch: Dispatch,
    interrupted_mono_us: i64,
    observed_through_mono_us: i64,
    output_wait_budget_ms: u64,
    restart_lag_limit_us: i64,
    initial_checkpoint: Checkpoint,
    final_checkpoint: Checkpoint,
    recovery: Recovery,
    file: FileObservation,
    events: Vec<TargetEvent>,
    replacement: Option<ReplacedTarget>,
    failures: Vec<&'static str>,
}

fn spawn_worker(dir: &Path, action: &str) -> Result<Target> {
    Ok(Target(
        Command::new(std::env::current_exe()?)
            .arg("--restart-worker")
            .arg(action)
            .arg(dir)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(File::create(dir.join(format!("{action}-stderr.log")))?)
            .spawn()?,
    ))
}

fn dispatch_evidence(dir: &Path) -> Result<Option<Dispatch>> {
    let raw = match fs::read(dir.join(DISPATCH_TRACE)) {
        Ok(raw) => raw,
        Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    #[derive(Deserialize)]
    struct Diagnostic {
        message: String,
        block_id: String,
    }
    let entries: Vec<Diagnostic> = serde_json::from_slice(&raw)?;
    let details = entries
        .iter()
        .filter(|entry| !entry.block_id.is_empty())
        .filter_map(|entry| entry.message.strip_prefix("Native button dispatch: "))
        .collect::<Vec<_>>();
    let [detail] = details.as_slice() else {
        return Err("Expected exactly one guarded dispatch diagnostic".into());
    };
    if entries.iter().any(|entry| entry.message == "wait_output") {
        return Err("Dispatch macro reached output verification before interruption".into());
    }
    Ok(Some(serde_json::from_str(detail)?))
}

fn stop_first_runner(
    case: Case,
    dir: &Path,
    target: &mut Target,
    first: &mut Target,
    file: &mut FileObservation,
) -> Result<(Dispatch, std::process::ExitStatus)> {
    let deadline = Instant::now() + LIMIT;
    loop {
        target.check_alive()?;
        file.poll(&dir.join(OUTPUT_FILE))?;
        if let Some(boundary) = case.boundary() {
            first.check_alive()?;
            if events(&dir.join("target-events.tsv"))?
                .iter()
                .any(|event| event.event == boundary)
                && let Some(dispatch) = dispatch_evidence(dir)?
            {
                first.0.kill()?;
                return Ok((dispatch, first.0.wait()?));
            }
        } else if let Some(exit) = first.0.try_wait()? {
            if !exit.success() {
                return Err(
                    format!("Refusal worker failed ({exit}); see refuse-stderr.log").into(),
                );
            }
            let dispatch = dispatch_evidence(dir)?.ok_or("Missing refusal diagnostics")?;
            return Ok((dispatch, exit));
        }
        if Instant::now() >= deadline {
            return Err(
                "The first runner did not reach the expected boundary within the case limit".into(),
            );
        }
        thread::sleep(POLL);
    }
}

fn replace_target(binary: &Path, dir: &Path, target: Target) -> Result<(Target, ReplacedTarget)> {
    drop(target);
    let original_stopped_mono_us = monotonic_us();
    let event_path = dir.join("target-events.tsv");
    let original_path = dir.join("original-target-events.tsv");
    fs::rename(&event_path, &original_path)?;
    fs::rename(
        dir.join("target-stderr.log"),
        dir.join("original-target-stderr.log"),
    )?;
    let original_events = events(&original_path)?;
    let mut target = Target::spawn(binary, "nominal", dir)?;
    let replacement_window_id = target.await_source(&event_path)?;
    let replacement = ReplacedTarget {
        replacement_pid: target.0.id(),
        replacement_window_id,
        replacement_ready_mono_us: monotonic_us(),
        original_stopped_mono_us,
        original_events,
    };
    Ok((target, replacement))
}

fn count_events(events: &[TargetEvent], name: &str) -> usize {
    events.iter().filter(|event| event.event == name).count()
}

fn exercise(binary: &Path, dir: &Path, case: Case) -> Result<Report> {
    fs::create_dir(dir)?;
    let source = format!("Fixture report {}\nstatus=ready\n", uuid::Uuid::new_v4());
    fs::write(dir.join(SOURCE_FILE), &source)?;
    let refusal_case = case == Case::PreDispatchRefusal;
    let route = if refusal_case {
        CommitRoute::GuardedExpired
    } else {
        CommitRoute::RestartDispatch
    };
    config::write_macro_file(&dir.join(INITIAL_MACRO), &workflow::document(dir, route))?;
    if refusal_case {
        config::write_macro_file(
            &dir.join(RETRY_MACRO),
            &workflow::document(dir, CommitRoute::Guarded),
        )?;
    }
    config::write_macro_file(&dir.join(RECOVERY_MACRO), &workflow::reconciliation(dir))?;
    let event_path = dir.join("target-events.tsv");
    let output_path = dir.join(OUTPUT_FILE);
    let mut target = Target::spawn(binary, case.name(), dir)?;
    let source_window_id = target.await_source(&event_path)?;
    let target_pid = target.0.id();
    let mut first = spawn_worker(dir, if refusal_case { "refuse" } else { "dispatch" })?;
    let dispatch_pid = first.0.id();
    let mut file = FileObservation::default();
    let (dispatch, exit) = stop_first_runner(case, dir, &mut target, &mut first, &mut file)?;
    let initial_checkpoint = load_checkpoint(dir)?;
    let interrupted_mono_us = monotonic_us();
    file.poll(&output_path)?;
    let output_before_restart = file.first_present_mono_us.is_some();
    if case == Case::StaleOutput {
        fs::write(
            &output_path,
            "Export from a different workflow generation\n",
        )?;
    }

    let replacement = if matches!(case, Case::AppReplacement | Case::PreDispatchRefusal) {
        let (new_target, replacement) = replace_target(binary, dir, target)?;
        target = new_target;
        Some(replacement)
    } else {
        None
    };
    let mut recovery = spawn_worker(dir, "recover")?;
    let recovery_pid = recovery.0.id();
    let deadline = Instant::now() + LIMIT;
    let mut settle = None;
    loop {
        target.check_alive()?;
        file.poll(&output_path)?;
        if let Some(status) = recovery.0.try_wait()? {
            if !status.success() {
                return Err(
                    format!("Recovery worker failed ({status}); see recover-stderr.log").into(),
                );
            }
            if settle.get_or_insert_with(Instant::now).elapsed() >= SETTLE {
                break;
            }
        }
        if Instant::now() >= deadline {
            return Err("Recovery worker exceeded the case limit".into());
        }
        thread::sleep(POLL);
    }
    let observed_through_mono_us = monotonic_us();
    let trace = events(&event_path)?;
    if file.first_present_mono_us.is_some() {
        file.verified_content = fs::read(&output_path)? == source.as_bytes();
    }
    let recovery: Recovery = serde_json::from_slice(&fs::read(dir.join(RECOVERY_REPORT))?)?;
    let final_checkpoint = load_checkpoint(dir)?;
    let mut failures = Vec::new();
    let mut check = |condition: bool, message| {
        if !condition {
            failures.push(message);
        }
    };
    let count = |name| count_events(&trace, name);
    let original = replacement
        .as_ref()
        .map_or(trace.as_slice(), |r| &r.original_events);
    let original_count = |name| count_events(original, name);
    let effect = match &initial_checkpoint {
        Checkpoint::Pending { effect } if !refusal_case => effect,
        Checkpoint::RefusedBeforeDispatch { effect, .. } if refusal_case => effect,
        _ => {
            return Err("The initial checkpoint disagrees with the expected dispatch stage".into());
        }
    };

    check(
        dispatch_pid != recovery_pid
            && recovery.pid == recovery_pid
            && if refusal_case {
                exit.success()
            } else {
                exit.signal() == Some(libc::SIGKILL)
            },
        "Recovery must use a fresh runner after the expected first runner exit",
    );
    if let Some(replacement) = &replacement {
        check(
            replacement.replacement_pid != target_pid
                && replacement.replacement_window_id != source_window_id
                && interrupted_mono_us <= replacement.original_stopped_mono_us
                && replacement.replacement_ready_mono_us <= recovery.started_mono_us
                && original_count("file_published") == 0,
            "Expected a different ready GTK process and KWin window with no original publication",
        );
    }
    check(
        original_count("open_accepted") == 1
            && original_count("decoy_commit_accepted") == 0
            && original_count("action_without_focus") == 0
            && count("action_without_focus") == 0,
        "Each action must be accepted on the intended foreground fixture",
    );
    check(
        effect.issued_mono_us <= interrupted_mono_us
            && interrupted_mono_us <= recovery.started_mono_us
            && recovery.started_mono_us - interrupted_mono_us <= RESTART_LAG_LIMIT_US
            && !output_before_restart
            && recovery.workflow_id == effect.workflow_id
            && effect.expected_source == source
            && effect.attempt == 1,
        "Recovery must start within five seconds, with the original workflow pending and no previous export",
    );
    if let Some(boundary) = case.boundary() {
        check(
            matches!(dispatch, Dispatch::ProtocolReply(true))
                && original_count(boundary) == 1
                && event_time(original, boundary).is_some_and(|received| {
                    effect.issued_mono_us <= received && received <= interrupted_mono_us
                }),
            "Expected a true reply and one matching GTK event before interruption",
        );
    } else {
        check(
            matches!(dispatch, Dispatch::NotSent(Refusal::Expired))
                && original_count("commit_accepted") == 0
                && original_count("commit_ignored") == 0,
            "Retry requires explicit pre-dispatch refusal and zero old GTK Commit events",
        );
    }
    let recovery_commits = recovery
        .log_messages
        .iter()
        .filter(|message| *message == "request_commit")
        .count();
    check(
        recovery.retry_authorized == refusal_case && recovery_commits == usize::from(refusal_case),
        "Exactly the recorded pre-dispatch refusal may authorize one fresh Commit",
    );
    if case == Case::Verified || refusal_case {
        check(
            count("commit_accepted") == 1
                && count("file_published") == 1
                && event_time(&trace, "file_published")
                    .is_some_and(|published| published > recovery.started_mono_us)
                && file.verified_content
                && recovery.independently_matched
                && recovery.decision == Decision::VerifiedOutput
                && recovery.macro_outcome == "verified",
            "Recovery must verify publication and resolve exactly one accepted Commit",
        );
        let final_effect_valid = match &final_checkpoint {
            Checkpoint::Verified { effect: completed } if refusal_case => {
                completed.attempt == 2
                    && recovery.started_mono_us <= completed.issued_mono_us
                    && event_time(&trace, "commit_accepted")
                        .is_some_and(|accepted| completed.issued_mono_us <= accepted)
                    && completed.workflow_id == effect.workflow_id
                    && completed.expected_source == effect.expected_source
            }
            Checkpoint::Verified { effect: completed } => completed == effect,
            _ => false,
        };
        check(
            final_effect_valid,
            "Verified checkpoint must match the completed attempt",
        );
        if refusal_case {
            check(
                count("open_accepted") == 1
                    && recovery
                        .log_messages
                        .iter()
                        .filter(|message| message.starts_with("Native button bound: "))
                        .count()
                        == 1
                    && recovery
                        .log_messages
                        .iter()
                        .filter_map(|message| message.strip_prefix("Native button dispatch: "))
                        .filter_map(|message| serde_json::from_str::<Dispatch>(message).ok())
                        .any(|dispatch| matches!(dispatch, Dispatch::ProtocolReply(true))),
                "Retry must obtain a fresh binding and receive a protocol reply",
            );
        }
    } else {
        check(
            count("commit_accepted") == 0
                && count("file_published") == 0
                && !file.verified_content
                && !recovery.independently_matched
                && recovery.decision == Decision::Unknown
                && recovery.macro_outcome == "rejected"
                && final_checkpoint == initial_checkpoint,
            "Missing or mismatched output must leave the effect pending without retry",
        );
        if case == Case::StaleOutput {
            check(
                file.first_present_mono_us.is_some()
                    && recovery.macro_error == "Export does not match the source",
                "The stale output control must reject bytes from a different operation",
            );
        } else {
            check(
                file.first_present_mono_us.is_none()
                    && recovery.finished_mono_us - recovery.started_mono_us
                        >= WAIT_MS as i64 * 1000,
                "The absent output control must observe the complete recovery wait",
            );
        }
        if case == Case::AppReplacement {
            check(
                original_count("commit_accepted") == 1 && count("open_accepted") == 0,
                "The original app accepted Commit and recovery must leave the replacement untouched",
            );
        }
    }
    Ok(Report {
        case: case.name(),
        target_pid,
        source_window_id,
        dispatch_pid,
        dispatch_exit_signal: exit.signal(),
        dispatch,
        interrupted_mono_us,
        observed_through_mono_us,
        output_wait_budget_ms: WAIT_MS,
        restart_lag_limit_us: RESTART_LAG_LIMIT_US,
        initial_checkpoint,
        final_checkpoint,
        recovery,
        file,
        events: trace,
        replacement,
        failures,
    })
}

#[derive(Serialize)]
pub(super) struct Summary {
    pub(super) passed: usize,
    pub(super) total: usize,
}

pub(super) fn run(binary: &Path, artifacts: &Path, repeats: usize) -> Result<Summary> {
    let mut passed = 0;
    for iteration in 1..=repeats {
        for case in Case::ALL {
            let directory = artifacts.join(format!("{iteration:02}-{}", case.name()));
            let report = exercise(binary, &directory, case)?;
            fs::write(
                directory.join("report.json"),
                serde_json::to_vec_pretty(&report)?,
            )?;
            if report.failures.is_empty() {
                passed += 1;
                eprintln!("{iteration:02} {}: passed", case.name());
            } else {
                eprintln!(
                    "{iteration:02} {}: {}",
                    case.name(),
                    report.failures.join("; ")
                );
            }
        }
    }
    Ok(Summary {
        passed,
        total: repeats * Case::ALL.len(),
    })
}
