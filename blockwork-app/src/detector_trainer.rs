//! Captures a selected window for preview and hotkey-triggered training examples.

use crate::{
    AppHandle,
    state::{AppState, Page, SharedState, emit_state_updated},
    trainer_dataset,
    trainer_project::{BoxLabel, Project, Review, Sample, Session, Split},
    trainer_replay::{self, Case, Report},
    trainer_training,
};
use blockwork_core::{
    detect::{Detector, models, onnx::OnnxDetector},
    hotkey_types::{HotkeyAction, key_names_match},
    recording,
    screen::{self, Rect, Shot},
    window::{self, CaptureWindow, CaptureWindowState, WindowRef},
};
use chrono::Utc;
use serde::Serialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering},
    },
    time::Instant,
};
use uuid::Uuid;

trait Source: Send + Sync {
    fn list(&self) -> Result<Vec<CaptureWindow>, String>;
    fn state(&self, window: &WindowRef) -> Result<CaptureWindowState, String>;
    fn capture(&self, window: &WindowRef) -> Result<Shot, String>;
    fn notify(&self, message: &str);
}

struct DesktopSource;

fn is_blockwork(app: &str) -> bool {
    let app = app.to_ascii_lowercase();
    app == "blockwork" || app.starts_with("com.blockworked.blockwork")
}

impl Source for DesktopSource {
    fn list(&self) -> Result<Vec<CaptureWindow>, String> {
        // Capturing Blockwork itself just records the trainer.
        let mut windows = window::list_capture_windows()?;
        windows.retain(|w| !is_blockwork(&w.app));
        Ok(windows)
    }

    fn state(&self, window: &WindowRef) -> Result<CaptureWindowState, String> {
        window::capture_window_state(window)
    }

    fn capture(&self, window: &WindowRef) -> Result<Shot, String> {
        screen::capture_window_only(window)
    }

    fn notify(&self, message: &str) {
        if let Err(error) = blockwork_core::notify::show("Detector trainer", message) {
            tracing::debug!(%error, "Could not show trainer notification");
        }
    }
}

/// Where models load from and install to. A trait so tests use a fixture folder.
trait Models: Send + Sync {
    fn dir(&self) -> Result<PathBuf, String>;
    fn load(&self, path: &Path) -> Result<(Box<dyn Detector + Send>, Vec<String>), String>;
}

struct InstalledModels;

impl Models for InstalledModels {
    fn dir(&self) -> Result<PathBuf, String> {
        models::models_dir()
    }

    fn load(&self, path: &Path) -> Result<(Box<dyn Detector + Send>, Vec<String>), String> {
        let detector = OnnxDetector::load(path)?;
        let labels = detector.labels().to_vec();
        Ok((Box::new(detector), labels))
    }
}

#[derive(Clone)]
struct Armed {
    generation: u64,
    session: Session,
    region: Option<Rect>,
}

#[derive(Clone, Serialize)]
struct Feedback {
    ok: bool,
    message: String,
}

pub(crate) struct Trainer {
    arm_epoch: u64,
    source: Arc<dyn Source>,
    models: Arc<dyn Models>,
    candidates: Vec<CaptureWindow>,
    project: Option<Project>,
    /// Bumped whenever another project opens, so slow jobs can tell.
    project_epoch: u64,
    armed: Option<Armed>,
    pending: bool,
    /// An export or replay is running.
    busy: bool,
    replay: Option<Report>,
    revision: u64,
    feedback: Option<Feedback>,
}

impl Default for Trainer {
    fn default() -> Self {
        Self {
            arm_epoch: 0,
            source: Arc::new(DesktopSource),
            models: Arc::new(InstalledModels),
            candidates: Vec::new(),
            project: None,
            project_epoch: 0,
            armed: None,
            pending: false,
            busy: false,
            replay: None,
            revision: 0,
            feedback: None,
        }
    }
}

#[derive(Clone, Serialize)]
pub(crate) struct TrainerState {
    armed: Option<CaptureWindow>,
    pending: bool,
    busy: bool,
    revision: u64,
    feedback: Option<Feedback>,
}

impl Trainer {
    pub(crate) fn state(&self) -> TrainerState {
        TrainerState {
            armed: self
                .armed
                .as_ref()
                .map(|armed| armed.session.window.clone()),
            pending: self.pending,
            busy: self.busy,
            revision: self.revision,
            feedback: self.feedback.clone(),
        }
    }

    pub(crate) fn disarm(&mut self) {
        self.arm_epoch += 1;
        recording::set_trainer_capture_generation(0);
        self.armed = None;
        self.pending = false;
    }

    fn generation_is_current(&self, generation: u64) -> bool {
        self.armed
            .as_ref()
            .is_some_and(|armed| armed.generation == generation)
    }

    fn arm(&mut self, window: CaptureWindow) {
        let region = self.project.as_ref().and_then(Project::capture_region);
        static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);
        let generation = NEXT_GENERATION.fetch_add(1, Ordering::Relaxed);
        self.armed = Some(Armed {
            generation,
            region,
            session: Session {
                id: Uuid::new_v4().to_string(),
                armed_at: Utc::now(),
                window,
            },
        });
        self.feedback = None;
        recording::set_trainer_capture_generation(generation);
    }

    fn set_project(&mut self, project: Project) {
        self.disarm();
        self.project = Some(project);
        self.project_epoch += 1;
        self.replay = None;
        self.revision += 1;
        self.feedback = None;
    }

    fn close_project(&mut self) {
        self.disarm();
        if self.project.take().is_some() {
            self.project_epoch += 1;
            self.replay = None;
            self.revision += 1;
            self.feedback = None;
        }
    }
}

pub(crate) fn navigate(state: &SharedState, app: &AppHandle, open: bool) -> Result<(), String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;
    if open {
        s.page = Page::DetectorTrainer;
    } else {
        s.trainer.disarm();
        s.page = Page::Main;
    }
    emit_state_updated(app, &s);
    Ok(())
}

pub(crate) fn disarm(state: &SharedState, app: &AppHandle) {
    if let Ok(mut s) = state.lock() {
        let changed = s.trainer.armed.is_some();
        s.trainer.disarm();
        if changed {
            emit_state_updated(app, &s);
        }
    }
}

pub(crate) fn project(state: &SharedState) -> Result<Value, String> {
    let s = state.lock().map_err(|e| e.to_string())?;
    serde_json::to_value(s.trainer.project.as_ref().map(Project::view)).map_err(|e| e.to_string())
}

/// The trainer dashboard: the default folder and every saved project.
pub(crate) fn projects() -> Result<Value, String> {
    let folder = Project::folder()?;
    let projects = Project::summaries()?;
    Ok(json!({ "folder": folder, "projects": projects }))
}

/// Opens the default projects folder in the system file manager.
pub(crate) fn open_projects_folder() -> Result<(), String> {
    let folder = Project::folder()?;
    fs::create_dir_all(&folder)
        .map_err(|e| format!("Couldn't create the detector projects folder. {e}"))?;
    open_in_file_manager(&folder)
}

/// Opens one project's folder in the system file manager.
pub(crate) fn show_project_folder(path: &Path) -> Result<(), String> {
    open_in_file_manager(path)
}

/// Opens the folder training exports datasets to.
pub(crate) fn show_dataset_folder(state: &SharedState) -> Result<(), String> {
    let s = state.lock().map_err(|e| e.to_string())?;
    let project = s
        .trainer
        .project
        .as_ref()
        .ok_or("Open a detector project first.")?;
    let folder = project.dataset_folder();
    fs::create_dir_all(&folder).map_err(|e| format!("Couldn't create the dataset folder. {e}"))?;
    open_in_file_manager(&folder)
}

fn open_in_file_manager(folder: &Path) -> Result<(), String> {
    let mut command = if cfg!(target_os = "windows") {
        let mut command = std::process::Command::new("explorer");
        command.arg(folder);
        command
    } else if cfg!(target_os = "macos") {
        let mut command = std::process::Command::new("open");
        command.arg(folder);
        command
    } else {
        let mut command = std::process::Command::new("xdg-open");
        command.arg(folder);
        command
    };
    command
        .spawn()
        .map_err(|e| format!("Couldn't open the folder. {e}"))?;
    Ok(())
}

pub(crate) fn rename_project(path: &Path, name: &str) -> Result<(), String> {
    Project::rename(path, name)
}

pub(crate) fn delete_project(path: &Path) -> Result<(), String> {
    Project::delete(path)
}

/// Returns to the project list without deleting anything.
pub(crate) fn close_project(state: &SharedState, app: &AppHandle) -> Result<(), String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;
    s.trainer.close_project();
    emit_state_updated(app, &s);
    Ok(())
}

pub(crate) fn open_project(
    state: &SharedState,
    app: &AppHandle,
    path: Option<&Path>,
    labels: Option<Vec<String>>,
) -> Result<(), String> {
    let project = match (path, labels) {
        (Some(path), Some(labels)) => Project::create(path, labels)?,
        (Some(path), None) => Project::open(path)?,
        (None, Some(labels)) => Project::create_in_default_folder(labels)?,
        (None, None) => return Err("Choose a detector project folder to open.".into()),
    };
    Project::remember(project.root());
    let mut s = state.lock().map_err(|e| e.to_string())?;
    s.trainer.set_project(project);
    emit_state_updated(app, &s);
    Ok(())
}

pub(crate) fn list_windows(state: &SharedState) -> Result<Value, String> {
    let source = {
        let s = state.lock().map_err(|e| e.to_string())?;
        Arc::clone(&s.trainer.source)
    };
    let candidates = source.list();
    let mut s = state.lock().map_err(|e| e.to_string())?;
    s.trainer.candidates.clear();
    s.trainer.candidates = candidates?;
    Ok(json!(s.trainer.candidates))
}

pub(crate) fn preview_window(state: &SharedState, id: &str) -> Result<Value, String> {
    let (window, source, epoch) = {
        let s = state.lock().map_err(|e| e.to_string())?;
        if s.page != Page::DetectorTrainer
            || s.trainer.project.is_none()
            || s.trainer.armed.is_some()
        {
            return Err(
                "Open a detector project and stop capturing before previewing a window.".into(),
            );
        }
        let window = s
            .trainer
            .candidates
            .iter()
            .find(|window| window.id == id)
            .ok_or("Refresh the window list and select a window.")?;
        (
            window.window_ref(),
            Arc::clone(&s.trainer.source),
            s.trainer.arm_epoch,
        )
    };
    let shot = source.capture(&window)?;
    let preview = json!({
        "image": shot.image.downscale(960).to_data_uri()?,
        "width": f64::from(shot.image.width) / shot.scale,
        "height": f64::from(shot.image.height) / shot.scale,
    });
    let s = state.lock().map_err(|e| e.to_string())?;
    if s.trainer.arm_epoch != epoch {
        return Err("The capture setup changed. Preview the window again.".into());
    }
    Ok(preview)
}

pub(crate) fn set_capture_region(
    state: &SharedState,
    app: &AppHandle,
    region: Option<Rect>,
) -> Result<(), String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;
    if s.page != Page::DetectorTrainer || s.trainer.armed.is_some() || s.trainer.busy {
        return Err(
            "Stop capturing and wait for the current job before changing the capture region."
                .into(),
        );
    }
    open_project_mut(&mut s.trainer)?.set_capture_region(region)?;
    s.trainer.arm_epoch += 1;
    s.trainer.revision += 1;
    emit_state_updated(app, &s);
    Ok(())
}

fn crop_capture(shot: Shot, region: Option<Rect>) -> Result<Shot, String> {
    let Some(region) = region else {
        return Ok(shot);
    };
    let width = f64::from(shot.image.width) / shot.scale;
    let height = f64::from(shot.image.height) / shot.scale;
    if region.x + region.width > width + 1e-6 || region.y + region.height > height + 1e-6 {
        return Err(
            "The capture region no longer fits. Restore the window size and try again.".into(),
        );
    }
    shot.crop(Rect {
        x: shot.origin.0 + region.x,
        y: shot.origin.1 + region.y,
        ..region
    })
}

fn check_arm(s: &AppState) -> Result<(), String> {
    if s.page != Page::DetectorTrainer || s.trainer.project.is_none() {
        return Err("Open a detector project before arming capture.".into());
    }
    if s.triggers_paused {
        return Err("Resume triggers before arming capture.".into());
    }
    if recording::grab_failed() {
        return Err("Global hotkeys are unavailable. Check Blockwork's input permissions.".into());
    }
    if s.trainer.armed.is_some() {
        return Err("Disarm the current window before choosing another.".into());
    }
    for (action, name) in [
        (HotkeyAction::CaptureExample, "Capture example"),
        (HotkeyAction::CaptureNegative, "Capture negative"),
    ] {
        let Some(index) = s
            .hotkey_bindings
            .iter()
            .position(|binding| binding.action == action)
        else {
            if action == HotkeyAction::CaptureExample {
                return Err("Assign a Capture example shortcut before arming.".into());
            }
            continue;
        };
        let combo = &s.hotkey_bindings[index].combo;
        if s.hotkey_bindings[..index].iter().any(|binding| {
            binding.action != HotkeyAction::StopRecording
                && binding.combo.modifiers == combo.modifiers
                && key_names_match(&binding.combo.key, &combo.key)
        }) {
            return Err(format!(
                "The {name} shortcut is already in use. Assign a different shortcut."
            ));
        }
    }
    Ok(())
}

pub(crate) fn arm(state: &SharedState, app: &AppHandle, id: &str) -> Result<(), String> {
    let (window, source, arm_epoch) = {
        let s = state.lock().map_err(|e| e.to_string())?;
        check_arm(&s)?;
        let window = s
            .trainer
            .candidates
            .iter()
            .find(|window| window.id == id)
            .ok_or("Refresh the window list and select a window.")?;
        (
            window.clone(),
            Arc::clone(&s.trainer.source),
            s.trainer.arm_epoch,
        )
    };
    if source.state(&window.window_ref())? == CaptureWindowState::Missing {
        return Err("The selected window closed. Refresh the list and select a window.".into());
    }
    let mut s = state.lock().map_err(|e| e.to_string())?;
    check_arm(&s)?;
    if arm_epoch != s.trainer.arm_epoch {
        return Err("The capture setup changed. Select a window again.".into());
    }
    s.trainer.arm(window);
    emit_state_updated(app, &s);
    Ok(())
}

pub(crate) fn rename_label(
    state: &SharedState,
    app: &AppHandle,
    from: &str,
    to: &str,
) -> Result<(), String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;
    let project = s
        .trainer
        .project
        .as_mut()
        .ok_or("Open a detector project first.")?;
    project.rename_label(from, to)?;
    s.trainer.revision += 1;
    emit_state_updated(app, &s);
    Ok(())
}

pub(crate) fn review_sample(
    state: &SharedState,
    app: &AppHandle,
    id: &str,
    review: Review,
    boxes: Vec<BoxLabel>,
) -> Result<(), String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;
    let project = s
        .trainer
        .project
        .as_mut()
        .ok_or("Open a detector project first.")?;
    project.review(id, review, boxes)?;
    s.trainer.revision += 1;
    emit_state_updated(app, &s);
    Ok(())
}

/// Marks the trainer busy for one slow job and clears it however the job ends.
fn run_job<T>(
    state: &SharedState,
    app: &AppHandle,
    start: impl FnOnce(&mut Trainer) -> Result<T, String>,
) -> Result<(T, u64), String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;
    if s.trainer.busy {
        return Err("Wait for the current export or replay to finish.".into());
    }
    // Splits may have been assigned even when the job can't start.
    let job = start(&mut s.trainer).inspect_err(|_| emit_state_updated(app, &s))?;
    s.trainer.busy = true;
    emit_state_updated(app, &s);
    Ok((job, s.trainer.project_epoch))
}

fn finish_job(state: &SharedState, app: &AppHandle) {
    if let Ok(mut s) = state.lock() {
        s.trainer.busy = false;
        emit_state_updated(app, &s);
    }
}

fn open_project_mut(trainer: &mut Trainer) -> Result<&mut Project, String> {
    trainer
        .project
        .as_mut()
        .ok_or_else(|| "Open a detector project first.".into())
}

/// Export reviewed examples. Without a folder this writes to the project's
/// own dataset folder and replaces the previous export.
pub(crate) fn export_dataset(
    state: &SharedState,
    app: &AppHandle,
    requested: Option<PathBuf>,
) -> Result<Value, String> {
    let ((plan, folder, replace), _) = run_job(state, app, |trainer| {
        let project = open_project_mut(trainer)?;
        project.assign_splits()?;
        let plan = trainer_dataset::plan(project)?;
        let (folder, replace) = match requested {
            Some(folder) => {
                let replace = folder == project.dataset_folder();
                (folder, replace)
            }
            None => (project.dataset_folder(), true),
        };
        if replace && trainer_training::running() {
            return Err(
                "Wait for training to finish before exporting to the project dataset.".into(),
            );
        }
        trainer.revision += 1;
        Ok((plan, folder, replace))
    })?;
    let result = if replace {
        trainer_dataset::rewrite(&plan, &folder)
    } else {
        trainer_dataset::write(&plan, &folder)
    };
    finish_job(state, app);
    serde_json::to_value(result?).map_err(|e| e.to_string())
}

pub(crate) fn train(
    state: &SharedState,
    app: &AppHandle,
    base: String,
    epochs: u32,
    image_size: u32,
) -> Result<(), String> {
    let ((plan, folder, project_path, test), _) = run_job(state, app, |trainer| {
        let models = Arc::clone(&trainer.models);
        let project = open_project_mut(trainer)?;
        project.assign_splits()?;
        let plan = trainer_dataset::plan(project)?;
        let folder = project.dataset_folder();
        let test = TrainingTest {
            cases: test_cases(project)?,
            labels: project.labels().to_vec(),
            name: project.name().to_owned(),
            region: project.capture_region(),
            models,
        };
        let path = project.root().to_path_buf();
        trainer.revision += 1;
        Ok((plan, folder, path, test))
    })?;
    let export_state = state.clone();
    let export_app = app.clone();
    let result = trainer_training::train(project_path, base, epochs, image_size, move || {
        let exported = trainer_dataset::rewrite(&plan, &folder);
        finish_job(&export_state, &export_app);
        let folder = exported?.folder;
        // Score the images from this export even if the review queue changes.
        let mut test = test;
        for case in &mut test.cases {
            case.image = folder.join("images/test").join(format!("{}.png", case.id));
        }
        Ok((folder, test))
    });
    if result.is_err() {
        finish_job(state, app);
    }
    result
}

fn test_cases(project: &Project) -> Result<Vec<Case>, String> {
    let cases: Vec<_> = project
        .samples()
        .iter()
        .filter(|s| s.review == Review::Reviewed && project.split_of(s) == Some(Split::Test))
        .map(|s| Case {
            id: s.id.clone(),
            image: project.image_path(s),
            boxes: s.boxes.clone(),
        })
        .collect();
    if cases.is_empty() {
        return Err("The test split has no reviewed examples: review the examples from your first capture session.".into());
    }
    Ok(cases)
}

pub(crate) struct TrainingTest {
    cases: Vec<Case>,
    labels: Vec<String>,
    name: String,
    region: Option<Rect>,
    models: Arc<dyn Models>,
}

impl TrainingTest {
    pub(crate) fn evaluate(&self, path: &Path) -> Result<Report, String> {
        evaluate(self.models.as_ref(), path, &self.cases, &self.labels, 0.25)
    }

    pub(crate) fn install(&self, path: &Path, report: Option<&Report>) -> Result<String, String> {
        let name: String = self
            .name
            .chars()
            .map(|c| {
                if c.is_alphanumeric() || matches!(c, ' ' | '-' | '_') {
                    c
                } else {
                    ' '
                }
            })
            .take(48)
            .collect();
        let name = name.trim();
        let name = if name.is_empty() { "Detector" } else { name };
        let dir = self.models.dir()?;
        for number in 1.. {
            let candidate = if number == 1 {
                name.to_owned()
            } else {
                format!("{name} {number}")
            };
            if reserved_model_name(&candidate)
                || dir.join(format!("{candidate}.onnx")).exists()
                || dir.join(format!("{candidate}.json")).exists()
            {
                continue;
            }
            install_model_file(self.models.as_ref(), path, report, &candidate, self.region)?;
            return Ok(candidate);
        }
        unreachable!()
    }
}

fn sha256_file(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|e| format!("Couldn't read {}. {e}", path.display()))?;
    Ok(Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect())
}

/// An installed model's id or a path to a `.onnx` file.
fn resolve_model(models: &dyn Models, name: &str) -> Result<PathBuf, String> {
    let name = name.trim();
    if name.to_ascii_lowercase().ends_with(".onnx") {
        let path = PathBuf::from(name);
        return if path.is_file() {
            Ok(path)
        } else {
            Err(format!(
                "There's no model file at {name}: choose a .onnx file."
            ))
        };
    }
    let path = models.dir()?.join(format!("{name}.onnx"));
    if valid_model_name(name) && path.is_file() {
        Ok(path)
    } else {
        Err(format!(
            "There's no installed model named {name}: pick another model or choose a .onnx file."
        ))
    }
}

fn valid_model_name(name: &str) -> bool {
    (1..=64).contains(&name.chars().count())
        && !name.starts_with('.')
        && name == name.trim()
        && !name.to_ascii_lowercase().ends_with(".onnx")
        && name
            .chars()
            .all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_' | '.'))
}

pub(crate) fn replay(
    state: &SharedState,
    app: &AppHandle,
    model: &str,
    min_score: f64,
) -> Result<Value, String> {
    if !(0.0..=1.0).contains(&min_score) {
        return Err("Set the minimum score between 0 and 1.".into());
    }
    let ((cases, labels, models), epoch) = run_job(state, app, |trainer| {
        let project = open_project_mut(trainer)?;
        project.assign_splits()?;
        let cases = test_cases(project)?;
        let labels = project.labels().to_vec();
        trainer.revision += 1;
        Ok((cases, labels, Arc::clone(&trainer.models)))
    })?;
    let result = (|| {
        let path = resolve_model(models.as_ref(), model)?;
        evaluate(models.as_ref(), &path, &cases, &labels, min_score)
    })();
    let mut s = state.lock().map_err(|e| e.to_string())?;
    s.trainer.busy = false;
    let result = result.and_then(|report| {
        if s.trainer.project_epoch != epoch {
            return Err("Another project was opened during the replay.".into());
        }
        s.trainer.replay = Some(report.clone());
        serde_json::to_value(report).map_err(|e| e.to_string())
    });
    if result.is_err() {
        s.trainer.replay = None;
    }
    emit_state_updated(app, &s);
    result
}

fn evaluate(
    models: &dyn Models,
    path: &Path,
    cases: &[Case],
    labels: &[String],
    min_score: f64,
) -> Result<Report, String> {
    let sha256 = sha256_file(path)?;
    let (detector, model_labels) = models.load(path)?;
    if !model_labels.is_empty()
        && !labels
            .iter()
            .any(|l| model_labels.iter().any(|m| m.eq_ignore_ascii_case(l)))
    {
        return Err(format!(
            "The model doesn't detect any of this project's labels (it knows {}): pick a model trained on them.",
            model_labels.join(", ")
        ));
    }
    let samples = trainer_replay::run(cases, detector.as_ref(), labels, min_score)?;
    Ok(Report::new(
        path.to_path_buf(),
        sha256,
        model_labels,
        min_score,
        samples,
    ))
}

fn reserved_model_name(name: &str) -> bool {
    models::KNOWN
        .iter()
        .any(|model| model.id.eq_ignore_ascii_case(name))
}

/// Copies the last replay's model into the models folder under `name`.
pub(crate) fn install_model(state: &SharedState, name: &str) -> Result<Value, String> {
    let (report, models, region) = {
        let s = state.lock().map_err(|e| e.to_string())?;
        let report = s
            .trainer
            .replay
            .clone()
            .ok_or("Replay a model on the test split before installing it here.")?;
        (
            report,
            Arc::clone(&s.trainer.models),
            s.trainer.project.as_ref().and_then(Project::capture_region),
        )
    };
    let name = name.trim();
    install_model_file(models.as_ref(), &report.model, Some(&report), name, region)?;
    Ok(json!(name))
}

fn install_model_file(
    models: &dyn Models,
    path: &Path,
    report: Option<&Report>,
    name: &str,
    region: Option<Rect>,
) -> Result<(), String> {
    if !valid_model_name(name) {
        return Err(
            "Use up to 64 letters, numbers, spaces, dashes, dots or underscores for the model name."
                .into(),
        );
    }
    if reserved_model_name(name) {
        return Err(format!(
            "{name} is a built-in model's name: choose another name."
        ));
    }
    let bytes = fs::read(path).map_err(|e| format!("Couldn't read {}. {e}", path.display()))?;
    let digest: String = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let labels = if let Some(report) = report {
        if digest != report.sha256 {
            return Err("The model file changed after its replay: replay it again.".into());
        }
        report.model_labels.clone()
    } else {
        models.load(path)?.1
    };
    let dir = models.dir()?;
    fs::create_dir_all(&dir).map_err(|e| format!("Couldn't create {}. {e}", dir.display()))?;
    let dest = dir.join(format!("{name}.onnx"));
    let temp = dir.join(format!(".{}.part", Uuid::new_v4()));
    let about = json!({
        "source": "Blockwork detector trainer",
        "sha256": digest,
        "labels": labels,
        "capture_region": region,
        "replay": report.map(|report| json!({
            "hits": report.hits,
            "misses": report.misses,
            "false_detections": report.false_detections,
            "precision": report.precision,
            "recall": report.recall,
            "median_ms": report.median_ms,
            "min_score": report.min_score,
            "min_iou": report.min_iou,
            "test_examples": report.samples.len(),
        })),
    });
    let result = (|| {
        fs::write(&temp, &bytes).map_err(|e| format!("Couldn't save the model. {e}"))?;
        // A hard link never replaces an existing model.
        fs::hard_link(&temp, &dest).map_err(|e| {
            if e.kind() == std::io::ErrorKind::AlreadyExists {
                format!("A model named {name} is already installed: choose another name.")
            } else {
                format!("Couldn't save the model. {e}")
            }
        })?;
        let about = serde_json::to_vec_pretty(&about).map_err(|e| e.to_string())?;
        fs::write(dir.join(format!("{name}.json")), about).map_err(|e| {
            let _ = fs::remove_file(&dest);
            format!("Couldn't save the model details. {e}")
        })
    })();
    let _ = fs::remove_file(&temp);
    result
}

pub(crate) fn handle_shortcut(
    state: &SharedState,
    app: &AppHandle,
    negative: bool,
    generation: u64,
    pressed: Instant,
) -> Option<tokio::task::JoinHandle<()>> {
    let (armed, source) = {
        let mut s = state.lock().ok()?;
        if s.trainer.pending || s.triggers_paused || !s.trainer.generation_is_current(generation) {
            return None;
        }
        let armed = s.trainer.armed.clone()?;
        s.trainer.pending = true;
        s.trainer.feedback = None;
        emit_state_updated(app, &s);
        (armed, Arc::clone(&s.trainer.source))
    };

    let state = Arc::clone(state);
    let app = app.clone();
    Some(tokio::task::spawn_blocking(move || {
        let is_current = || {
            state
                .lock()
                .is_ok_and(|s| s.trainer.generation_is_current(generation))
        };
        if !is_current() {
            return;
        }
        let window = armed.session.window.window_ref();
        let mut lost = false;
        let capture = (|| {
            let mut check_focus = || match source.state(&window) {
                Ok(CaptureWindowState::Focused) => Ok(()),
                Ok(CaptureWindowState::Unfocused) => {
                    Err("Bring the armed window to the front and try again.".to_owned())
                }
                Ok(CaptureWindowState::Missing) | Err(_) => {
                    lost = true;
                    Err("The selected window is unavailable. Select a window and arm again.".into())
                }
            };
            check_focus()?;
            if pressed.elapsed() > screen::MAX_FRAME_AGE {
                return Err("The capture request expired. Press the shortcut again.".into());
            }
            if !is_current() {
                return Err("Capture was disarmed.".into());
            }
            let shot = source.capture(&window);
            if !is_current() {
                return Err("Capture was disarmed.".into());
            }
            check_focus()?;
            let shot = shot?;
            if shot.captured < pressed || shot.age() > screen::MAX_FRAME_AGE {
                return Err("The window returned an old frame. Press the shortcut again.".into());
            }
            let captured_at = Utc::now() - shot.age();
            let shot = crop_capture(shot, armed.region)?;
            let sample = Sample::new(armed.session, &shot, captured_at, negative);
            Ok((sample, shot.image.to_png()?))
        })();

        let (ok, message) = {
            let Ok(mut s) = state.lock() else { return };
            let trainer = &mut s.trainer;
            if !trainer.generation_is_current(generation) {
                return;
            }
            let result = capture.and_then(|(sample, png)| {
                trainer
                    .project
                    .as_mut()
                    .ok_or("The project was closed.")?
                    .save_example(sample, &png)
            });
            if lost {
                trainer.disarm();
            }
            trainer.pending = false;
            let ok = result.is_ok();
            if ok {
                trainer.revision += 1;
            }
            let message = result.err().unwrap_or_else(|| {
                if negative {
                    "Negative example queued for review."
                } else {
                    "Example queued for review."
                }
                .into()
            });
            trainer.feedback = Some(Feedback {
                ok,
                message: message.clone(),
            });
            emit_state_updated(&app, &s);
            (ok, message)
        };
        if !ok {
            tracing::debug!(%message, "Trainer could not capture an example");
        }
        source.notify(&message);
    }))
}

#[cfg(test)]
mod tests;
