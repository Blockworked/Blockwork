//! Native YOLO training through a private Python environment.
//!
//! The first setup creates a venv under the config folder and installs
//! Ultralytics there, so the user's own Python packages never change.

use crate::{detector_trainer::TrainingTest, trainer_replay::Report};
use blockwork_core::config::config_root;
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    fs,
    io::Read,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{Mutex, MutexGuard},
    thread,
    time::Duration,
};

const LOG_LIMIT: usize = 200;
const MARKER: &str = ".blockwork-ultralytics";

#[derive(Clone, Serialize)]
pub(crate) struct JobView {
    stage: String,
    message: String,
    detail: Option<String>,
    progress: Option<f64>,
    running: bool,
    done: bool,
    cancelled: bool,
    error: Option<String>,
    project: Option<PathBuf>,
    model: Option<PathBuf>,
    report: Option<Report>,
    installed_model: Option<String>,
    test_error: Option<String>,
    completion_error: Option<String>,
    log: Vec<String>,
}

#[derive(Default)]
struct Job {
    stage: String,
    message: String,
    detail: Option<String>,
    progress: Option<f64>,
    running: bool,
    done: bool,
    cancelled: bool,
    error: Option<String>,
    project: Option<PathBuf>,
    result: Option<TrainingResult>,
    child: Option<Child>,
    last_epoch: Option<u32>,
    log: Vec<String>,
}

struct TrainingResult {
    model: PathBuf,
    report: Option<Report>,
    installed_model: Option<String>,
    test_error: Option<String>,
    completion_error: Option<String>,
}

impl Job {
    fn view(&self) -> JobView {
        let start = self.log.len().saturating_sub(120);
        JobView {
            stage: self.stage.clone(),
            message: self.message.clone(),
            detail: self.detail.clone(),
            progress: self.progress,
            running: self.running,
            done: self.done,
            cancelled: self.cancelled,
            error: self.error.clone(),
            project: self.project.clone(),
            model: self.result.as_ref().map(|result| result.model.clone()),
            report: self
                .result
                .as_ref()
                .and_then(|result| result.report.clone()),
            installed_model: self
                .result
                .as_ref()
                .and_then(|result| result.installed_model.clone()),
            test_error: self
                .result
                .as_ref()
                .and_then(|result| result.test_error.clone()),
            completion_error: self
                .result
                .as_ref()
                .and_then(|result| result.completion_error.clone()),
            log: self.log[start..].to_vec(),
        }
    }
}

static JOB: Mutex<Option<Job>> = Mutex::new(None);

fn job_lock() -> MutexGuard<'static, Option<Job>> {
    JOB.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn training_root() -> Result<PathBuf, String> {
    Ok(config_root()?.join("detector-training"))
}

fn venv_dir() -> Result<PathBuf, String> {
    Ok(training_root()?.join("venv"))
}

fn venv_bin(venv: &Path, name: &str) -> PathBuf {
    if cfg!(windows) {
        venv.join("Scripts").join(format!("{name}.exe"))
    } else {
        venv.join("bin").join(name)
    }
}

fn venv_python(venv: &Path) -> PathBuf {
    venv_bin(venv, "python")
}

pub(crate) fn status() -> Result<Value, String> {
    let venv = venv_dir()?;
    let installed = venv.is_dir();
    let job = job_lock().as_ref().map(Job::view);
    Ok(json!({
        "ready": venv.join(MARKER).is_file() && venv_python(&venv).is_file(),
        "installed": installed,
        "venv": venv,
        "job": job,
    }))
}

pub(crate) fn cancel() {
    if let Some(job) = job_lock()
        .as_mut()
        .filter(|job| job.running && job.stage != "install")
    {
        job.cancelled = true;
        job.message = "Stopping...".into();
        if let Some(child) = job.child.as_mut() {
            let _ = child.kill();
        }
    }
}

pub(crate) fn setup() -> Result<(), String> {
    start("venv", "Preparing training...", None)?;
    thread::spawn(|| finish(install().map(|()| None)));
    Ok(())
}

pub(crate) fn running() -> bool {
    job_lock().as_ref().is_some_and(|job| job.running)
}

/// Delete the private environment. Projects and trained models are separate,
/// so this only removes downloaded packages.
pub(crate) fn remove() -> Result<u64, String> {
    let mut job = job_lock();
    if job.as_ref().is_some_and(|job| job.running) {
        return Err("Stop training before removing its files.".into());
    }
    let root = training_root()?;
    let bytes = if root.is_dir() {
        let bytes = directory_size(&root);
        fs::remove_dir_all(&root)
            .map_err(|error| format!("Couldn't remove the training files. {error}"))?;
        bytes
    } else {
        0
    };
    // The latest model result is kept for the project even after cleanup.
    if job.as_ref().is_some_and(|job| job.result.is_none()) {
        *job = None;
    }
    Ok(bytes)
}

fn directory_size(path: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(path) else {
        return 0;
    };
    entries
        .filter_map(Result::ok)
        .map(|entry| {
            let Ok(kind) = entry.file_type() else {
                return 0;
            };
            if kind.is_dir() {
                directory_size(&entry.path())
            } else {
                entry.metadata().map(|meta| meta.len()).unwrap_or(0)
            }
        })
        .sum()
}

pub(crate) fn train(
    project: PathBuf,
    base: String,
    epochs: u32,
    image_size: u32,
    export: impl FnOnce() -> Result<(PathBuf, TrainingTest), String> + Send + 'static,
) -> Result<(), String> {
    let venv = venv_dir()?;
    if !venv.join(MARKER).is_file() {
        return Err("Set up training before starting it.".into());
    }
    if !(1..=500).contains(&epochs) {
        return Err("Set epochs between 1 and 500.".into());
    }
    if !(128..=1280).contains(&image_size) || !image_size.is_multiple_of(32) {
        return Err("Choose an image size between 128 and 1280.".into());
    }
    if !["yolov8n.pt", "yolov8s.pt", "yolov8m.pt"].contains(&base.as_str()) {
        return Err("Choose a supported base model.".into());
    }
    start("dataset", "Exporting approved examples...", Some(project))?;
    thread::spawn(move || {
        finish(export().and_then(|(dataset, test)| {
            let model = train_job(&dataset, &base, epochs, image_size)?;
            Ok(Some(complete_training(model, &test)?))
        }));
    });
    Ok(())
}

fn install() -> Result<(), String> {
    let venv = venv_dir()?;
    let python = venv_python(&venv);
    if !python.is_file() {
        set_stage("venv", "Creating the Python environment...")?;
        let system = system_python()?;
        let mut command = Command::new(&system[0]);
        command.args(&system[1..]).arg("-m").arg("venv").arg(&venv);
        run(command, "Python")?;
    }
    set_stage("pip", "Preparing pip...")?;
    let pip = pip_command(&python, &["-m", "pip", "install", "--upgrade", "pip"]);
    run(pip, "pip")?;
    set_stage(
        "packages",
        "Downloading PyTorch and Ultralytics. The first setup is about 1 GB.",
    )?;
    let mut install = pip_command(
        &python,
        &[
            "-m",
            "pip",
            "install",
            "--progress-bar",
            "on",
            "ultralytics",
            "onnx",
            "onnxslim",
        ],
    );
    install
        .env("PYTHONUNBUFFERED", "1")
        .env("PIP_PROGRESS_BAR", "on")
        .env("NO_COLOR", "1");
    run(install, "pip")?;
    fs::write(venv.join(MARKER), b"ok").map_err(|e| format!("Couldn't finish setup. {e}"))?;
    Ok(())
}

fn train_job(dataset: &Path, base: &str, epochs: u32, image_size: u32) -> Result<PathBuf, String> {
    let venv = venv_dir()?;
    let yolo = venv_bin(&venv, "yolo");
    let runs = dataset.join("runs");
    let run_name = format!("train-{}", uuid::Uuid::new_v4());
    set_stage("train", "Training the model...")?;
    let mut command = Command::new(&yolo);
    command
        .current_dir(dataset)
        .arg("detect")
        .arg("train")
        .arg(format!("data={}", dataset.join("data.yaml").display()))
        .arg(format!("model={base}"))
        .arg(format!("imgsz={image_size}"))
        .arg(format!("epochs={epochs}"))
        .arg(format!("project={}", runs.display()))
        .arg(format!("name={run_name}"));
    run(command, "Training")?;
    let best = runs.join(run_name).join("weights").join("best.pt");
    if !best.is_file() {
        return Err("Training finished without best.pt: check the log below.".into());
    }
    set_stage("export", "Exporting the ONNX model...")?;
    let onnx = best.with_extension("onnx");
    let mut export = Command::new(&yolo);
    export
        .current_dir(dataset)
        .arg("export")
        .arg(format!("model={}", best.display()))
        .arg("format=onnx")
        .arg(format!("imgsz={image_size}"))
        .arg("simplify=True");
    run(export, "ONNX export")?;
    if !onnx.is_file() {
        return Err("The export finished without best.onnx: check the log below.".into());
    }
    Ok(onnx)
}

fn complete_training(model: PathBuf, test: &TrainingTest) -> Result<TrainingResult, String> {
    set_stage("test", "Testing the model on held-out examples...")?;
    let (report, test_error) = match test.evaluate(&model) {
        Ok(report) => (Some(report), None),
        Err(error) => (None, Some(error)),
    };
    set_stage("install", "Installing the model in Blockwork...")?;
    let (installed_model, completion_error) = match test.install(&model, report.as_ref()) {
        Ok(name) => (Some(name), None),
        Err(error) => (None, Some(error)),
    };
    Ok(TrainingResult {
        model,
        report,
        installed_model,
        test_error,
        completion_error,
    })
}

/// pip hides its bar when stdout is a pipe. On Linux `script` gives it a
/// terminal, so the download percentage reaches the setup screen.
fn pip_command(python: &Path, args: &[&str]) -> Command {
    #[cfg(target_os = "linux")]
    {
        let has_script = Command::new("script")
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status()
            .is_ok_and(|status| status.success());
        if has_script {
            let mut command = Command::new("script");
            command
                .args(["-q", "-e", "-c"])
                .arg(shell_command(python, args))
                .arg("/dev/null");
            return command;
        }
    }
    let mut command = Command::new(python);
    command.args(args);
    command
}

#[cfg(target_os = "linux")]
fn shell_command(program: &Path, args: &[&str]) -> String {
    let mut parts = vec![shell_quote(&program.to_string_lossy())];
    parts.extend(args.iter().map(|arg| shell_quote(arg)));
    parts.join(" ")
}

#[cfg(target_os = "linux")]
fn shell_quote(value: &str) -> String {
    format!("'{}'", value.replace('\'', "'\\''"))
}

fn system_python() -> Result<Vec<String>, String> {
    let candidates: &[&[&str]] = if cfg!(windows) {
        &[&["py", "-3"], &["python"]]
    } else {
        &[&["python3"], &["python"]]
    };
    for candidate in candidates {
        let status = Command::new(candidate[0])
            .args(&candidate[1..])
            .arg("--version")
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
        if status.is_ok_and(|status| status.success()) {
            return Ok(candidate.iter().map(|part| part.to_string()).collect());
        }
    }
    Err("Install Python 3 and try again: Blockwork could not find python3 or python.".into())
}

fn run(mut command: Command, label: &str) -> Result<(), String> {
    command.stdout(Stdio::piped()).stderr(Stdio::piped());
    let mut child = command
        .spawn()
        .map_err(|e| format!("Couldn't start {label}. {e}"))?;
    if let Some(stdout) = child.stdout.take() {
        spawn_reader(stdout);
    }
    if let Some(stderr) = child.stderr.take() {
        spawn_reader(stderr);
    }
    if let Some(job) = job_lock().as_mut() {
        job.child = Some(child);
    } else {
        return Err("Training stopped.".into());
    }
    loop {
        thread::sleep(Duration::from_millis(120));
        let mut guard = job_lock();
        let Some(job) = guard.as_mut() else {
            return Err("Training stopped.".into());
        };
        if job.cancelled {
            if let Some(child) = job.child.as_mut() {
                let _ = child.kill();
                let _ = child.wait();
            }
            job.child = None;
            return Err("Training was stopped.".into());
        }
        let status = job
            .child
            .as_mut()
            .and_then(|child| child.try_wait().ok())
            .flatten();
        if let Some(status) = status {
            job.child = None;
            return if status.success() {
                Ok(())
            } else {
                Err(format!("{label} exited with {status}."))
            };
        }
    }
}

fn spawn_reader<R: Read + Send + 'static>(mut reader: R) {
    thread::spawn(move || {
        let mut pending = Vec::new();
        let mut chunk = [0_u8; 4096];
        loop {
            match reader.read(&mut chunk) {
                Ok(0) | Err(_) => break,
                Ok(read) => {
                    pending.extend_from_slice(&chunk[..read]);
                    split_lines(&mut pending);
                }
            }
        }
        if !pending.is_empty() {
            push_log(&String::from_utf8_lossy(&pending));
        }
    });
}

/// pip redraws progress with carriage returns, so split on both endings.
fn split_lines(pending: &mut Vec<u8>) {
    while let Some(position) = pending
        .iter()
        .position(|byte| *byte == b'\n' || *byte == b'\r')
    {
        let line: Vec<u8> = pending.drain(..=position).collect();
        let text = String::from_utf8_lossy(&line[..line.len() - 1]);
        let text = strip_ansi(text.trim());
        if !text.is_empty() {
            push_log(&text);
        }
    }
}

fn push_log(line: &str) {
    let mut guard = job_lock();
    let Some(job) = guard.as_mut() else { return };
    let line: String = line.chars().take(300).collect();
    match job.stage.as_str() {
        "pip" | "packages" => {
            if line.starts_with("Downloading ") {
                job.message = download_label(&line);
                job.detail = download_size(&line);
            }
            if let Some(progress) = percent_progress(&line).or_else(|| download_progress(&line)) {
                job.progress = Some(progress);
            }
            if let Some(detail) = download_detail(&line) {
                job.detail = Some(detail);
            }
            // Progress redraws would flood the log; keep only real messages.
            if is_progress_line(&line) {
                return;
            }
        }
        "train" => {
            if let Some((progress, detail, epoch)) = epoch_detail(&line) {
                job.progress = Some(progress);
                job.detail = Some(detail.clone());
                // One log line per epoch, not one per batch.
                if job.last_epoch != Some(epoch) {
                    job.last_epoch = Some(epoch);
                    job.log.push(detail);
                    if job.log.len() > LOG_LIMIT {
                        let extra = job.log.len() - LOG_LIMIT;
                        job.log.drain(..extra);
                    }
                }
                return;
            }
        }
        _ => {}
    }
    job.log.push(line);
    if job.log.len() > LOG_LIMIT {
        let extra = job.log.len() - LOG_LIMIT;
        job.log.drain(..extra);
    }
}

fn set_stage(stage: &str, message: &str) -> Result<(), String> {
    if let Some(job) = job_lock().as_mut() {
        if job.cancelled {
            return Err("Training was stopped.".into());
        }
        job.stage = stage.to_owned();
        job.message = message.to_owned();
        job.detail = None;
        job.progress = None;
        job.last_epoch = None;
    }
    Ok(())
}

fn start(stage: &str, message: &str, project: Option<PathBuf>) -> Result<(), String> {
    let mut guard = job_lock();
    if guard.as_ref().is_some_and(|job| job.running) {
        return Err("Training is already running.".into());
    }
    *guard = Some(Job {
        stage: stage.to_owned(),
        message: message.to_owned(),
        running: true,
        project,
        log: Vec::new(),
        ..Job::default()
    });
    Ok(())
}

fn finish(result: Result<Option<TrainingResult>, String>) {
    let mut guard = job_lock();
    let Some(job) = guard.as_mut() else { return };
    job.running = false;
    job.done = true;
    job.child = None;
    if job.cancelled {
        job.message = "Training stopped.".into();
        return;
    }
    match result {
        Ok(result) => {
            job.stage = "done".into();
            job.progress = Some(1.0);
            job.detail = None;
            job.result = result;
            job.message = if job.result.is_some() {
                "Training finished.".into()
            } else {
                "Training is ready to use.".into()
            };
        }
        Err(error) => {
            job.error = Some(error.clone());
            job.message = error;
        }
    }
}

/// A tqdm line such as `1/100` is the epoch counter. Validation runs use
/// `1/1`, so ignore those to keep the bar on the training epochs.
fn epoch_detail(line: &str) -> Option<(f64, String, u32)> {
    let cleaned = strip_bars(line);
    let (done, total) = cleaned.split_whitespace().next()?.split_once('/')?;
    let done: f64 = done.trim().parse().ok()?;
    let total: f64 = total.parse().ok()?;
    if total <= 1.0 || done > total {
        return None;
    }
    Some((
        done / total,
        format!("Epoch {} of {}", done as u32, total as u32),
        done as u32,
    ))
}

/// pip prints `45%` or `45.0%` in its progress bar.
fn percent_progress(line: &str) -> Option<f64> {
    for token in line.split_whitespace() {
        for part in token.split('|') {
            let Some(value) = part.strip_suffix('%') else {
                continue;
            };
            let Ok(percent) = value.parse::<f64>() else {
                continue;
            };
            if (0.0..=100.0).contains(&percent) {
                return Some(percent / 100.0);
            }
        }
    }
    None
}

/// Turn `300.5M/800.0M 25.0MB/s` into `300.5M of 800.0M, 25.0MB/s`.
fn download_detail(line: &str) -> Option<String> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    for (index, token) in tokens.iter().enumerate() {
        let Some((done, total)) = token.split_once('/') else {
            continue;
        };
        if size_number(done).is_none() || size_number(total).is_none() {
            continue;
        }
        let unit = tokens
            .get(index + 1)
            .map(|token| token.trim_end_matches(','))
            .filter(|token| is_size_unit(token));
        let mut detail = match unit {
            Some(unit) => format!("{done} {unit} of {total} {unit}"),
            None => format!("{done} of {total}"),
        };
        if let Some(speed) = speed_label(&tokens) {
            detail.push_str(&format!(", {speed}"));
        }
        return Some(detail);
    }
    None
}

/// A downloaded/total pair from the bar, for example `5.5/15.7 MB`.
fn download_progress(line: &str) -> Option<f64> {
    let tokens: Vec<&str> = line.split_whitespace().collect();
    for (index, token) in tokens.iter().enumerate() {
        let Some((done, total)) = token.split_once('/') else {
            continue;
        };
        let (Some(done), Some(total)) = (size_number(done), size_number(total)) else {
            continue;
        };
        if total <= 0.0 || done > total * 1.01 {
            continue;
        }
        // Require a size unit so ratios from other output are ignored.
        let unit = tokens
            .get(index + 1)
            .map(|token| token.trim_end_matches(','));
        if !unit.is_some_and(is_size_unit) {
            continue;
        }
        return Some((done / total).clamp(0.0, 1.0));
    }
    None
}

/// Rich splits `18.6 MB/s` into two tokens; the legacy bar does not.
fn speed_label(tokens: &[&str]) -> Option<String> {
    for (index, token) in tokens.iter().enumerate() {
        let token = token.trim_end_matches([']', ',']);
        if !token.ends_with("B/s") {
            continue;
        }
        if token.chars().any(|character| character.is_ascii_digit()) {
            return Some(token.to_owned());
        }
        if index > 0 {
            let previous = tokens[index - 1].trim_end_matches(',');
            if previous.chars().any(|character| character.is_ascii_digit()) {
                return Some(format!("{previous} {token}"));
            }
        }
    }
    None
}

fn is_size_unit(token: &str) -> bool {
    matches!(token, "B" | "KB" | "MB" | "GB" | "TB")
}

/// Parse `300.5M` or `15.7` (bytes only need the ratio).
fn size_number(text: &str) -> Option<f64> {
    let (number, scale) = match text.chars().last()? {
        'K' | 'k' => (&text[..text.len() - 1], 1e3),
        'M' | 'm' => (&text[..text.len() - 1], 1e6),
        'G' | 'g' => (&text[..text.len() - 1], 1e9),
        'T' | 't' => (&text[..text.len() - 1], 1e12),
        _ => (text, 1.0),
    };
    number.parse::<f64>().ok().map(|value| value * scale)
}

/// `Downloading torch-2.8.0.whl (779.9 MB)` becomes a shorter caption.
fn download_label(line: &str) -> String {
    let rest = line.strip_prefix("Downloading ").unwrap_or(line);
    match rest.split_once(" (") {
        Some((name, size)) => format!("Downloading {} ({size}", name.trim_end_matches(".whl")),
        None => format!("Downloading {rest}"),
    }
}

/// Total size from `Downloading x.whl (779.9 MB)`.
fn download_size(line: &str) -> Option<String> {
    let (_, size) = line.rsplit_once('(')?;
    let size = size.trim_end_matches(')').trim();
    (!size.is_empty()).then(|| size.to_owned())
}

fn is_progress_line(line: &str) -> bool {
    let has_bar = line.contains('━') || line.contains('█') || line.contains('|');
    // Rich writes `5.5/15.7 MB` without a percent; legacy bars use `45%|`.
    has_bar && (line.contains('%') || line.contains('/'))
}

fn strip_bars(line: &str) -> String {
    line.chars()
        .filter(|character| !matches!(character, '━' | '█' | '▌' | '▏'))
        .collect()
}

fn strip_ansi(line: &str) -> String {
    let mut cleaned = String::with_capacity(line.len());
    let mut chars = line.chars().peekable();
    while let Some(character) = chars.next() {
        if character == '\u{1b}' {
            if chars.peek() == Some(&'[') {
                chars.next();
                for next in chars.by_ref() {
                    if next.is_ascii_alphabetic() {
                        break;
                    }
                }
            }
            continue;
        }
        cleaned.push(character);
    }
    cleaned
}

#[cfg(test)]
mod tests {
    use super::{
        download_detail, download_label, download_progress, download_size, epoch_detail,
        is_progress_line, percent_progress, strip_ansi,
    };

    #[test]
    fn epoch_progress_reads_tqdm_counters() {
        let value = epoch_detail("3/100      0.123      0.456").unwrap();
        assert!((value.0 - 0.03).abs() < 1e-9);
        assert_eq!(value.2, 3);
        // Validation runs one batch; it must not reset the bar each epoch.
        assert_eq!(epoch_detail("1/1      0.123"), None);
        assert_eq!(epoch_detail("runs/detect/train"), None);
        assert_eq!(epoch_detail(""), None);
    }

    #[test]
    fn setup_progress_reads_pip_bars() {
        assert_eq!(percent_progress("  45% ━━━━━━━ 300.5/800.0 MB"), Some(0.45));
        assert_eq!(percent_progress(" 45%|████████| 300.5M/800.0M"), Some(0.45));
        assert_eq!(percent_progress("Successfully installed torch"), None);
        assert_eq!(
            download_detail("  45% ━━━━ 300.5M/800.0M 12.3MB/s eta 0:00:40"),
            Some("300.5M of 800.0M, 12.3MB/s".into())
        );
        assert_eq!(
            download_label("Downloading torch-2.8.0-cp311.whl (779.9 MB)"),
            "Downloading torch-2.8.0-cp311 (779.9 MB)"
        );
        // pip with a terminal prints bytes rather than a percentage.
        assert_eq!(
            download_detail("  5.5/15.7 MB 18.6 MB/s eta 0:00:01"),
            Some("5.5 MB of 15.7 MB, 18.6 MB/s".into())
        );
        let ratio = download_progress("  5.5/15.7 MB 18.6 MB/s").unwrap();
        assert!((ratio - 5.5 / 15.7).abs() < 1e-9);
        assert_eq!(download_progress("1/1"), None);
        assert!(is_progress_line("  45% ━━━━━━ 300.5M/800.0M 12.3MB/s"));
        assert!(is_progress_line("  ━━━━━━ 0.0/15.7 MB ? eta -:--:--"));
        assert_eq!(
            download_size("Downloading torch.whl (779.9 MB)"),
            Some("779.9 MB".into())
        );
        assert!(!is_progress_line("Successfully installed torch 100%"));
        assert_eq!(strip_ansi("\u{1b}[32mDone\u{1b}[0m"), "Done");
    }
}
