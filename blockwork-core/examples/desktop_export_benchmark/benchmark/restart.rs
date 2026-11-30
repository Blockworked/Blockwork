use super::{
    FileObservation, LIMIT, POLL, Result, SETTLE, Target, TargetEvent, event_time, events,
    monotonic_us, text_var,
};
use crate::workflow::{self, CommitRoute, OUTPUT_FILE, SOURCE_FILE, WAIT_MS};
use blockwork_core::accessibility::bound_invoke::Dispatch;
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
const DISPATCH_TRACE: &str = "interrupted-run-log.json";
const RECOVERY_REPORT: &str = "recovery.json";
const RESTART_LAG_LIMIT_US: i64 = 5_000_000;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct PendingEffect {
    workflow_id: String,
    recovery_id: String,
    expected_source: String,
    issued_mono_us: i64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", tag = "state")]
enum Checkpoint {
    Pending { effect: PendingEffect },
    Verified { effect: PendingEffect },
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

fn dispatch(dir: &Path) -> Result<()> {
    if dir.join(CHECKPOINT).try_exists()? || dir.join(OUTPUT_FILE).try_exists()? {
        return Err("Dispatch requires a fresh case directory and an absent export".into());
    }
    let document = config::read_macro_file(&dir.join(INITIAL_MACRO))?;
    let recovery = config::read_macro_file(&dir.join(RECOVERY_MACRO))?;
    let expected_source = fs::read_to_string(dir.join(SOURCE_FILE))?;
    File::open(dir.join(SOURCE_FILE))?.sync_all()?;
    let pending = Checkpoint::Pending {
        effect: PendingEffect {
            workflow_id: document.id.clone(),
            recovery_id: recovery.id,
            expected_source,
            issued_mono_us: monotonic_us(),
        },
    };
    write_checkpoint(dir, &pending)?;
    let (_, runner) = start_macro(
        document,
        vec![
            "ui_automation".into(),
            "files_read".into(),
            "windows".into(),
        ],
    );
    let mut captured = false;
    while !runner.is_finished() {
        let log = run_log::snapshot();
        if !captured
            && log
                .iter()
                .any(|entry| entry.message == "before_export_checkpoint")
        {
            let trace = dir.join(DISPATCH_TRACE);
            fs::write(
                trace.with_extension("tmp"),
                serde_json::to_vec_pretty(&log)?,
            )?;
            fs::rename(trace.with_extension("tmp"), trace)?;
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
    log_messages: Vec<String>,
}

fn recover(dir: &Path) -> Result<()> {
    let started_mono_us = monotonic_us();
    let Checkpoint::Pending { effect } = load_checkpoint(dir)? else {
        return Err("Recovery requires the pending export checkpoint".into());
    };
    let document = config::read_macro_file(&dir.join(RECOVERY_MACRO))?;
    if document.id != effect.recovery_id
        || fs::read(dir.join(SOURCE_FILE))? != effect.expected_source.as_bytes()
    {
        return Err("Recovery workflow or source does not match the checkpoint".into());
    }
    let (vars, runner) = start_macro(document, vec!["files_read".into()]);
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
        Some("dispatch") => dispatch(&dir),
        Some("recover") => recover(&dir),
        _ => Err("Invalid restart action".into()),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Case {
    Verified,
    Unknown,
    StaleOutput,
}

impl Case {
    const ALL: [Self; 3] = [Self::Verified, Self::Unknown, Self::StaleOutput];

    fn name(self) -> &'static str {
        match self {
            Self::Verified => "restart_verified",
            Self::Unknown => "restart_unknown",
            Self::StaleOutput => "restart_stale_output",
        }
    }

    fn boundary(self) -> &'static str {
        match self {
            Self::Verified => "commit_accepted",
            Self::Unknown | Self::StaleOutput => "commit_ignored",
        }
    }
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
    }
    let entries: Vec<Diagnostic> = serde_json::from_slice(&raw)?;
    let details = entries
        .iter()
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

fn exercise(binary: &Path, dir: &Path, case: Case) -> Result<Report> {
    fs::create_dir(dir)?;
    let source = format!("Fixture report {}\nstatus=ready\n", uuid::Uuid::new_v4());
    fs::write(dir.join(SOURCE_FILE), &source)?;
    config::write_macro_file(
        &dir.join(INITIAL_MACRO),
        &workflow::document(dir, CommitRoute::RestartDispatch),
    )?;
    config::write_macro_file(&dir.join(RECOVERY_MACRO), &workflow::reconciliation(dir))?;
    let event_path = dir.join("target-events.tsv");
    let output_path = dir.join(OUTPUT_FILE);
    let mut target = Target::spawn(binary, case.name(), dir)?;
    let source_window_id = target.await_source(&event_path)?;
    let target_pid = target.0.id();
    let mut first = spawn_worker(dir, "dispatch")?;
    let dispatch_pid = first.0.id();
    let mut file = FileObservation::default();
    let deadline = Instant::now() + LIMIT;
    let dispatch = loop {
        target.check_alive()?;
        first.check_alive()?;
        file.poll(&output_path)?;
        if events(&event_path)?
            .iter()
            .any(|event| event.event == case.boundary())
            && let Some(dispatch) = dispatch_evidence(dir)?
        {
            break dispatch;
        }
        if Instant::now() >= deadline {
            return Err("Did not observe the interruption boundary within the case limit".into());
        }
        thread::sleep(POLL);
    };
    let initial_checkpoint = load_checkpoint(dir)?;
    first.0.kill()?;
    let exit = first.0.wait()?;
    let interrupted_mono_us = monotonic_us();
    file.poll(&output_path)?;
    let output_before_restart = file.first_present_mono_us.is_some();
    if case == Case::StaleOutput {
        fs::write(
            &output_path,
            "Export from a different workflow generation\n",
        )?;
    }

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
    let mut check = |condition, message| {
        if !condition {
            failures.push(message);
        }
    };
    let count = |name| trace.iter().filter(|event| event.event == name).count();
    check(
        exit.signal() == Some(libc::SIGKILL)
            && dispatch_pid != recovery_pid
            && recovery.pid == recovery_pid,
        "A different runner process must recover after SIGKILL",
    );
    check(
        matches!(dispatch, Dispatch::ProtocolReply(true)) && count(case.boundary()) == 1,
        "Expected one true reply and one matching GTK event",
    );
    let Checkpoint::Pending { effect } = &initial_checkpoint else {
        return Err("The initial checkpoint was already resolved".into());
    };
    check(
        event_time(&trace, case.boundary()).is_some_and(|received| {
            effect.issued_mono_us <= received && received <= interrupted_mono_us
        }) && interrupted_mono_us <= recovery.started_mono_us
            && !output_before_restart,
        "Interruption must follow the GTK boundary and finish before output and recovery",
    );
    check(
        recovery.started_mono_us - interrupted_mono_us <= RESTART_LAG_LIMIT_US,
        "The recovery worker must start within five seconds of interruption",
    );
    check(
        count("open_accepted") == 1
            && count("action_without_focus") == 0
            && count("decoy_commit_accepted") == 0
            && !recovery
                .log_messages
                .iter()
                .any(|message| message == "request_commit"),
        "Recovery must not reopen the dialog or request another action",
    );
    check(
        recovery.workflow_id == effect.workflow_id && effect.expected_source == source,
        "Recovery must use the same pending workflow and expected source",
    );
    if case == Case::Verified {
        check(
            count("commit_accepted") == 1
                && count("file_published") == 1
                && event_time(&trace, "file_published")
                    .is_some_and(|published| published > recovery.started_mono_us)
                && file.verified_content
                && recovery.independently_matched
                && recovery.decision == Decision::VerifiedOutput
                && recovery.macro_outcome == "verified"
                && final_checkpoint
                    == Checkpoint::Verified {
                        effect: effect.clone(),
                    },
            "Recovery must verify the post-restart publication and resolve exactly one accepted Commit",
        );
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
        if case == Case::Unknown {
            check(
                file.first_present_mono_us.is_none()
                    && recovery.finished_mono_us - recovery.started_mono_us
                        >= WAIT_MS as i64 * 1000,
                "The absent output control must observe the complete recovery wait",
            );
        } else {
            check(
                file.first_present_mono_us.is_some()
                    && recovery.macro_error == "Export does not match the source",
                "The stale output control must reject bytes from a different operation",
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
