//! Native YOLO training through a private Python environment.
//!
//! The first setup creates a venv under the config folder and installs
//! Ultralytics there, so the user's own Python packages never change.

use blockwork_core::config::config_root;
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read},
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
    progress: Option<f64>,
    running: bool,
    done: bool,
    cancelled: bool,
    error: Option<String>,
    model: Option<PathBuf>,
    log: Vec<String>,
}

#[derive(Default)]
struct Job {
    stage: String,
    message: String,
    progress: Option<f64>,
    running: bool,
    done: bool,
    cancelled: bool,
    error: Option<String>,
    model: Option<PathBuf>,
    child: Option<Child>,
    log: Vec<String>,
}

impl Job {
    fn view(&self) -> JobView {
        let start = self.log.len().saturating_sub(120);
        JobView {
            stage: self.stage.clone(),
            message: self.message.clone(),
            progress: self.progress,
            running: self.running,
            done: self.done,
            cancelled: self.cancelled,
            error: self.error.clone(),
            model: self.model.clone(),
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
    let job = job_lock().as_ref().map(Job::view);
    Ok(json!({
        "ready": venv.join(MARKER).is_file() && venv_python(&venv).is_file(),
        "venv": venv,
        "job": job,
    }))
}

pub(crate) fn cancel() {
    if let Some(job) = job_lock().as_mut().filter(|job| job.running) {
        job.cancelled = true;
        job.message = "Stopping...".into();
        if let Some(child) = job.child.as_mut() {
            let _ = child.kill();
        }
    }
}

pub(crate) fn setup() -> Result<(), String> {
    start("venv", "Preparing training...")?;
    thread::spawn(|| finish(install()));
    Ok(())
}

pub(crate) fn train(
    dataset: &Path,
    base: &str,
    epochs: u32,
    image_size: u32,
) -> Result<(), String> {
    let venv = venv_dir()?;
    if !venv.join(MARKER).is_file() {
        return Err("Set up training before starting it.".into());
    }
    if !dataset.join("data.yaml").is_file() {
        return Err(
            "Choose the folder Blockwork exported the dataset to (it has data.yaml).".into(),
        );
    }
    if !(1..=500).contains(&epochs) {
        return Err("Set epochs between 1 and 500.".into());
    }
    if !(128..=1280).contains(&image_size) || !image_size.is_multiple_of(32) {
        return Err("Choose an image size between 128 and 1280.".into());
    }
    if !["yolov8n.pt", "yolov8s.pt", "yolov8m.pt"].contains(&base) {
        return Err("Choose a supported base model.".into());
    }
    let dataset = dataset.to_path_buf();
    let base = base.to_owned();
    start("train", "Starting training...")?;
    thread::spawn(move || finish(train_job(&dataset, &base, epochs, image_size)));
    Ok(())
}

fn install() -> Result<Option<PathBuf>, String> {
    let venv = venv_dir()?;
    let python = venv_python(&venv);
    if !python.is_file() {
        set_stage("venv", "Creating the Python environment...");
        let system = system_python()?;
        let mut command = Command::new(&system[0]);
        command.args(&system[1..]).arg("-m").arg("venv").arg(&venv);
        run(command, "Python")?;
    }
    set_stage(
        "pip",
        "Installing Ultralytics and PyTorch. The first setup downloads about 1 GB.",
    );
    let mut pip = Command::new(&python);
    pip.args(["-m", "pip", "install", "--upgrade", "pip"]);
    run(pip, "pip")?;
    let mut install = Command::new(&python);
    install.args(["-m", "pip", "install", "ultralytics", "onnx", "onnxslim"]);
    run(install, "pip")?;
    fs::write(venv.join(MARKER), b"ok").map_err(|e| format!("Couldn't finish setup. {e}"))?;
    Ok(None)
}

fn train_job(
    dataset: &Path,
    base: &str,
    epochs: u32,
    image_size: u32,
) -> Result<Option<PathBuf>, String> {
    let venv = venv_dir()?;
    let yolo = venv_bin(&venv, "yolo");
    let runs = dataset.join("runs");
    set_stage("train", "Training the model...");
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
        .arg("name=train")
        .arg("exist_ok=True");
    run(command, "Training")?;
    let best = runs.join("train").join("weights").join("best.pt");
    if !best.is_file() {
        return Err("Training finished without best.pt: check the log below.".into());
    }
    set_stage("export", "Exporting the ONNX model...");
    let mut export = Command::new(&yolo);
    export
        .current_dir(dataset)
        .arg("export")
        .arg(format!("model={}", best.display()))
        .arg("format=onnx")
        .arg(format!("imgsz={image_size}"))
        .arg("simplify=True");
    run(export, "ONNX export")?;
    let onnx = best.with_extension("onnx");
    if !onnx.is_file() {
        return Err("The export finished without best.onnx: check the log below.".into());
    }
    Ok(Some(onnx))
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

fn spawn_reader<R: Read + Send + 'static>(reader: R) {
    thread::spawn(move || {
        for line in BufReader::new(reader).lines() {
            let Ok(line) = line else { break };
            let line = line.trim();
            if !line.is_empty() {
                push_log(line);
            }
        }
    });
}

fn push_log(line: &str) {
    let mut guard = job_lock();
    let Some(job) = guard.as_mut() else { return };
    let line: String = line.chars().take(300).collect();
    if let Some(progress) = epoch_progress(&line) {
        job.progress = Some(progress);
    }
    job.message = line.clone();
    job.log.push(line);
    if job.log.len() > LOG_LIMIT {
        let extra = job.log.len() - LOG_LIMIT;
        job.log.drain(..extra);
    }
}

fn set_stage(stage: &str, message: &str) {
    if let Some(job) = job_lock().as_mut() {
        job.stage = stage.to_owned();
        job.message = message.to_owned();
        job.progress = None;
    }
}

fn start(stage: &str, message: &str) -> Result<(), String> {
    let mut guard = job_lock();
    if guard.as_ref().is_some_and(|job| job.running) {
        return Err("Training is already running.".into());
    }
    *guard = Some(Job {
        stage: stage.to_owned(),
        message: message.to_owned(),
        running: true,
        log: Vec::new(),
        ..Job::default()
    });
    Ok(())
}

fn finish(result: Result<Option<PathBuf>, String>) {
    let mut guard = job_lock();
    let Some(job) = guard.as_mut() else { return };
    job.running = false;
    job.done = true;
    job.child = None;
    match result {
        Ok(model) => {
            job.stage = "done".into();
            job.progress = Some(1.0);
            job.model = model;
            job.message = "Training finished.".into();
        }
        Err(error) => {
            job.error = Some(error.clone());
            job.message = if job.cancelled {
                "Training stopped.".into()
            } else {
                error
            };
        }
    }
}

/// A tqdm line such as `1/100` is the epoch counter.
fn epoch_progress(line: &str) -> Option<f64> {
    let (done, total) = line.split_whitespace().next()?.split_once('/')?;
    let done: f64 = done.parse().ok()?;
    let total: f64 = total.parse().ok()?;
    if total <= 0.0 || done > total {
        return None;
    }
    Some(done / total)
}

#[cfg(test)]
mod tests {
    use super::epoch_progress;

    #[test]
    fn epoch_progress_reads_tqdm_counters() {
        let value = epoch_progress("3/100      0.123      0.456").unwrap();
        assert!((value - 0.03).abs() < 1e-9);
        assert_eq!(epoch_progress("runs/detect/train"), None);
        assert_eq!(epoch_progress(""), None);
    }
}
