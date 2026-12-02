use super::*;
use crate::Backend;
use blockwork_core::{
    input::types::MacroKey,
    macros::backend::{CaptureDecision, CaptureEvent, CaptureTimestamp},
    recording::QueueSignal,
    screen::Image,
};
use std::{
    fs,
    path::PathBuf,
    sync::{Mutex, mpsc},
    time::Duration,
};
use tokio::sync::mpsc::UnboundedReceiver;

struct TempProject(PathBuf);

impl TempProject {
    fn new() -> Self {
        let path = std::env::temp_dir().join(format!("blockwork-trainer-{}", Uuid::new_v4()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for TempProject {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[derive(Default)]
struct Fixture {
    available: Mutex<Vec<CaptureWindow>>,
    focused: Mutex<String>,
    captured: Mutex<Vec<String>>,
    notifications: Mutex<Vec<String>>,
    gate: Mutex<Option<(mpsc::Sender<()>, mpsc::Receiver<()>)>>,
}

impl Source for Fixture {
    fn list(&self) -> Result<Vec<CaptureWindow>, String> {
        Ok(self.available.lock().unwrap().clone())
    }

    fn state(&self, window: &WindowRef) -> Result<CaptureWindowState, String> {
        Ok(
            if !self
                .available
                .lock()
                .unwrap()
                .iter()
                .any(|w| w.id == window.id)
            {
                CaptureWindowState::Missing
            } else if *self.focused.lock().unwrap() == window.id {
                CaptureWindowState::Focused
            } else {
                CaptureWindowState::Unfocused
            },
        )
    }

    fn capture(&self, window: &WindowRef) -> Result<Shot, String> {
        self.captured.lock().unwrap().push(window.id.clone());
        if let Some((started, release)) = self.gate.lock().unwrap().take() {
            started.send(()).unwrap();
            release.recv_timeout(Duration::from_secs(3)).unwrap();
        }
        let mut image = Image::new(8, 6);
        image.rgba[0] = 241;
        Ok(Shot {
            image,
            origin: (-80.0, 12.0),
            scale: 1.5,
            captured: Instant::now(),
        })
    }

    fn notify(&self, message: &str) {
        self.notifications.lock().unwrap().push(message.into());
    }
}

fn window(id: &str) -> CaptureWindow {
    CaptureWindow {
        id: id.into(),
        title: "Same title".into(),
        app: "Fixture".into(),
        bounds: Default::default(),
    }
}

async fn call(backend: &Backend, command: &str, args: Value) -> Value {
    backend.dispatch(command, args).await.unwrap()
}

fn fire(
    callback: &mut impl FnMut(CaptureEvent, CaptureTimestamp) -> CaptureDecision,
    key: MacroKey,
) -> CaptureDecision {
    let decision = callback(CaptureEvent::KeyPress(key.clone()), CaptureTimestamp::Now);
    callback(CaptureEvent::KeyRelease(key), CaptureTimestamp::Now);
    decision
}

async fn next_capture(queue: &mut UnboundedReceiver<QueueSignal>) -> (bool, u64, Instant) {
    let signal = tokio::time::timeout(Duration::from_secs(2), queue.recv())
        .await
        .unwrap()
        .unwrap();
    let QueueSignal::TrainerCapture {
        negative,
        generation,
        pressed,
    } = signal
    else {
        panic!("expected a trainer capture from the native shortcut callback");
    };
    (negative, generation, pressed)
}

fn dispatch_capture(
    backend: &Backend,
    signal: (bool, u64, Instant),
) -> Option<tokio::task::JoinHandle<()>> {
    handle_shortcut(&backend.state, &backend.app, signal.0, signal.1, signal.2)
}

#[tokio::test]
async fn shortcuts_save_only_the_armed_window_and_reopen_reviewed_project() {
    let root = TempProject::new();
    let config = root.0.join("config");
    let project_folder = root.0.join("project #1");
    fs::create_dir(&project_folder).unwrap();
    let fixture = Arc::new(Fixture::default());
    *fixture.available.lock().unwrap() = vec![window("selected"), window("other")];
    *fixture.focused.lock().unwrap() = "selected".into();
    let backend = Backend::for_tests(config);
    backend.state.lock().unwrap().trainer.source = fixture.clone();

    call(&backend, "open_detector_trainer", json!({})).await;
    call(
        &backend,
        "detector_open_project",
        json!({ "path": project_folder, "labels": ["target"] }),
    )
    .await;
    let candidates = call(&backend, "detector_windows", json!({})).await;
    assert_eq!(candidates[0]["title"], candidates[1]["title"]);
    assert_eq!(candidates[0]["id"], "selected");
    assert!(
        backend
            .dispatch("detector_arm", json!({ "windowId": "selected" }))
            .await
            .is_err()
    );

    for (type_name, button) in [("CaptureExample", "F8"), ("CaptureNegative", "F9")] {
        call(
            &backend,
            "start_combo_capture",
            json!({ "action": { "type": type_name } }),
        )
        .await;
        call(
            &backend,
            "combo_capture_event",
            json!({ "code": button, "modifiers": 0 }),
        )
        .await;
    }

    let mut input = recording::build_capture_callback();
    let mut queue = recording::take_queue_receiver();
    assert!(matches!(
        fire(&mut input, MacroKey::F8),
        CaptureDecision::Passthrough
    ));
    assert!(queue.try_recv().is_err());
    call(&backend, "detector_arm", json!({ "windowId": "selected" })).await;

    assert!(matches!(
        fire(&mut input, MacroKey::F8),
        CaptureDecision::Suppress
    ));
    dispatch_capture(&backend, next_capture(&mut queue).await)
        .unwrap()
        .await
        .unwrap();
    let data = call(&backend, "detector_project", json!({})).await;
    let sample = &data["samples"][0];
    assert_eq!(sample["scale"], 1.5);
    assert_eq!(sample["origin"], json!([-80.0, 12.0]));
    assert_eq!(sample["session"]["window"]["id"], "selected");
    assert!(sample["session"]["armed_at"].is_string());
    assert!(sample["captured_at"].is_string());
    assert_eq!(sample["review"], "queued");
    assert_eq!(sample["boxes"], json!([]));
    let image = fs::read(sample["image_path"].as_str().unwrap()).unwrap();
    assert_eq!(Image::from_png(&image).unwrap().pixel(0, 0), [241, 0, 0]);

    *fixture.focused.lock().unwrap() = "other".into();
    fire(&mut input, MacroKey::F8);
    dispatch_capture(&backend, next_capture(&mut queue).await)
        .unwrap()
        .await
        .unwrap();
    assert_eq!(*fixture.captured.lock().unwrap(), ["selected"]);
    assert!(
        fixture
            .notifications
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .contains("front")
    );

    *fixture.focused.lock().unwrap() = "selected".into();
    fire(&mut input, MacroKey::F9);
    dispatch_capture(&backend, next_capture(&mut queue).await)
        .unwrap()
        .await
        .unwrap();
    let data = call(&backend, "detector_project", json!({})).await;
    let negative = &data["samples"][0];
    assert_eq!(negative["intended_negative"], true);
    assert_eq!(negative["review"], "queued");
    assert_eq!(negative["session"]["id"], sample["session"]["id"]);

    let sample_id = sample["id"].as_str().unwrap();
    let boxes = json!([{ "label": "target", "x": 2, "y": 1, "width": 6, "height": 5 }]);
    assert!(
        backend
            .dispatch(
                "detector_review_sample",
                json!({
                    "sampleId": sample_id, "review": "reviewed", "boxes": []
                })
            )
            .await
            .is_err()
    );
    assert!(
        backend
            .dispatch(
                "detector_review_sample",
                json!({
                    "sampleId": sample_id, "review": "reviewed",
                    "boxes": [{ "label": "target", "x": 3, "y": 1, "width": 6, "height": 5 }]
                })
            )
            .await
            .is_err()
    );
    call(
        &backend,
        "detector_review_sample",
        json!({
            "sampleId": sample_id, "review": "reviewed", "boxes": boxes
        }),
    )
    .await;

    *fixture.available.lock().unwrap() = vec![window("replacement")];
    *fixture.focused.lock().unwrap() = "replacement".into();
    fire(&mut input, MacroKey::F8);
    let old_signal = next_capture(&mut queue).await;
    dispatch_capture(&backend, old_signal)
        .unwrap()
        .await
        .unwrap();
    assert_eq!(fixture.captured.lock().unwrap().len(), 2);
    assert!(backend.state.lock().unwrap().trainer.armed.is_none());
    assert!(
        fixture
            .notifications
            .lock()
            .unwrap()
            .last()
            .unwrap()
            .contains("arm again")
    );

    call(&backend, "detector_windows", json!({})).await;
    call(
        &backend,
        "detector_arm",
        json!({ "windowId": "replacement" }),
    )
    .await;
    assert!(dispatch_capture(&backend, old_signal).is_none());
    let (started, waiting) = mpsc::channel();
    let (release, paused) = mpsc::channel();
    *fixture.gate.lock().unwrap() = Some((started, paused));
    fire(&mut input, MacroKey::F8);
    let capture = dispatch_capture(&backend, next_capture(&mut queue).await).unwrap();
    waiting.recv_timeout(Duration::from_secs(2)).unwrap();
    call(&backend, "detector_disarm", json!({})).await;
    release.send(()).unwrap();
    capture.await.unwrap();
    assert!(matches!(
        fire(&mut input, MacroKey::F8),
        CaptureDecision::Passthrough
    ));

    let reopened = Backend::for_tests(root.0.join("config"));
    call(
        &reopened,
        "detector_open_project",
        json!({ "path": project_folder }),
    )
    .await;
    let data = call(&reopened, "detector_project", json!({})).await;
    let samples = data["samples"].as_array().unwrap();
    assert_eq!(samples.len(), 2);
    assert_eq!(data["labels"], json!(["target"]));
    assert_eq!(samples[1]["id"], sample_id);
    assert_eq!(samples[1]["boxes"], boxes);
    assert_eq!(samples[1]["review"], "reviewed");
    assert_eq!(samples[0]["review"], "queued");
    assert!(reopened.state.lock().unwrap().trainer.armed.is_none());
}
