//! The trainer only requests frames in response to its armed capture hotkeys.

use crate::{
    AppHandle,
    state::{AppState, Page, SharedState, emit_state_updated},
    trainer_dataset,
    trainer_project::{BoxLabel, Project, Review, Sample, Session},
};
use blockwork_core::{
    hotkey_types::{HotkeyAction, key_names_match},
    recording,
    screen::{self, Shot},
    window::{self, CaptureWindow, CaptureWindowState, WindowRef},
};
use chrono::Utc;
use serde::Serialize;
use serde_json::{Value, json};
use std::{
    path::Path,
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

impl Source for DesktopSource {
    fn list(&self) -> Result<Vec<CaptureWindow>, String> {
        window::list_capture_windows()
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

#[derive(Clone)]
struct Armed {
    generation: u64,
    session: Session,
}

#[derive(Clone, Serialize)]
struct Feedback {
    ok: bool,
    message: String,
}

pub(crate) struct Trainer {
    arm_epoch: u64,
    source: Arc<dyn Source>,
    candidates: Vec<CaptureWindow>,
    project: Option<Project>,
    /// Bumped whenever another project opens, so slow jobs can tell.
    project_epoch: u64,
    armed: Option<Armed>,
    pending: bool,
    /// An export is running.
    busy: bool,
    revision: u64,
    feedback: Option<Feedback>,
}

impl Default for Trainer {
    fn default() -> Self {
        Self {
            arm_epoch: 0,
            source: Arc::new(DesktopSource),
            candidates: Vec::new(),
            project: None,
            project_epoch: 0,
            armed: None,
            pending: false,
            busy: false,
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
        static NEXT_GENERATION: AtomicU64 = AtomicU64::new(1);
        let generation = NEXT_GENERATION.fetch_add(1, Ordering::Relaxed);
        self.armed = Some(Armed {
            generation,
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
        self.revision += 1;
        self.feedback = None;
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

pub(crate) fn open_project(
    state: &SharedState,
    app: &AppHandle,
    path: &Path,
    labels: Option<Vec<String>>,
) -> Result<(), String> {
    let project = match labels {
        Some(labels) => Project::create(path, labels)?,
        None => Project::open(path)?,
    };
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
        return Err("Wait for the current export to finish.".into());
    }
    let job = start(&mut s.trainer)?;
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

pub(crate) fn export_dataset(
    state: &SharedState,
    app: &AppHandle,
    folder: &Path,
) -> Result<Value, String> {
    let (plan, _) = run_job(state, app, |trainer| {
        let project = open_project_mut(trainer)?;
        project.assign_splits()?;
        let plan = trainer_dataset::plan(project);
        trainer.revision += 1;
        plan
    })?;
    let result = trainer_dataset::write(&plan, folder);
    finish_job(state, app);
    serde_json::to_value(result?).map_err(|e| e.to_string())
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
