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

#[test]
fn capture_region_survives_reopening_and_crops_frames() {
    let root = TempProject::new();
    let mut project = Project::create(&root.0, vec!["target".into()]).unwrap();
    let region = Some(Rect {
        x: 2.0,
        y: 2.0,
        width: 2.0,
        height: 2.0,
    });
    project.set_capture_region(region).unwrap();
    let mut project = Project::open(&root.0).unwrap();
    assert_eq!(project.capture_region(), region);

    let source = Fixture::default();
    let window = window("selected");
    let shot = source.capture(&window.window_ref()).unwrap();
    let larger = Rect {
        width: 8.0,
        ..region.unwrap()
    };
    assert!(crop_capture(source.capture(&window.window_ref()).unwrap(), Some(larger)).is_err());
    let shot = crop_capture(shot, project.capture_region()).unwrap();
    assert_eq!(shot.origin, (-78.0, 14.0));
    assert_eq!(shot.scale, 1.5);
    assert_eq!(
        (shot.image.width, shot.image.height, shot.image.pixel(0, 0)),
        (3, 3, [0, 0, 0])
    );
    let sample = Sample::new(session(0), &shot, Utc::now(), false);
    project
        .save_example(sample, &shot.image.to_png().unwrap())
        .unwrap();
    assert!(
        project
            .set_capture_region(None)
            .unwrap_err()
            .contains("already has captures")
    );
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

fn session(index: i64) -> Session {
    Session {
        id: format!("session-{index}"),
        armed_at: chrono::DateTime::from_timestamp(1_800_000_000 + index * 60, 0).unwrap(),
        window: window(&format!("window-{index}")),
    }
}

fn frame(width: u32, height: u32, shade: u8) -> Shot {
    let mut image = Image::new(width, height);
    image.rgba[0] = shade;
    Shot {
        image,
        origin: (4.0, 8.0),
        scale: 2.0,
        captured: Instant::now(),
    }
}

/// Saves one example and reviews it with `boxes`.
fn add(
    project: &mut Project,
    session: &Session,
    shade: u8,
    negative: bool,
    review: Review,
    boxes: Vec<BoxLabel>,
) -> String {
    let shot = frame(40, 20, shade);
    let sample = Sample::new(session.clone(), &shot, session.armed_at, negative);
    let id = sample.id.clone();
    project
        .save_example(sample, &shot.image.to_png().unwrap())
        .unwrap();
    project.review(&id, review, boxes).unwrap();
    id
}

fn door() -> BoxLabel {
    BoxLabel {
        label: "door".into(),
        x: 10,
        y: 5,
        width: 20,
        height: 10,
    }
}

fn tree(root: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let mut files = std::collections::BTreeMap::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
            } else {
                files.insert(
                    path.strip_prefix(root).unwrap().to_path_buf(),
                    fs::read(&path).unwrap(),
                );
            }
        }
    }
    files
}

#[tokio::test]
async fn export_splits_examples_by_time_and_repeats_exactly() {
    let root = TempProject::new();
    let folder = root.0.join("project");
    fs::create_dir(&folder).unwrap();
    let mut project = Project::create(&folder, vec!["target".into(), "door".into()]).unwrap();
    let mut positives = Vec::new();
    for index in (0..5).rev() {
        let session = session(index);
        positives.push(add(
            &mut project,
            &session,
            index as u8,
            false,
            Review::Reviewed,
            vec![door()],
        ));
        add(&mut project, &session, 100, true, Review::Reviewed, vec![]);
    }
    let queued = add(&mut project, &session(0), 7, false, Review::Queued, vec![]);
    let discarded = add(
        &mut project,
        &session(1),
        7,
        false,
        Review::Discarded,
        vec![],
    );
    add(&mut project, &session(9), 7, false, Review::Queued, vec![]);

    let backend = Backend::for_tests(root.0.join("config"));
    backend.state.lock().unwrap().trainer.project = Some(project);
    let out = root.0.join("dataset");
    fs::create_dir(&out).unwrap();
    let summary = call(&backend, "detector_export_dataset", json!({ "path": out })).await;
    // Ten reviewed examples: the newest one is test, the one before it val.
    assert_eq!(summary["images"], json!([8, 1, 1]));
    assert_eq!(
        (summary["negatives"].clone(), summary["boxes"].clone()),
        (json!(5), json!(5))
    );

    let data = call(&backend, "detector_project", json!({})).await;
    let splits = data["splits"].as_object().unwrap();
    assert_eq!(splits.len(), 10);
    assert_eq!(
        splits.values().filter(|split| **split == "train").count(),
        8
    );
    assert_eq!(splits.values().filter(|split| **split == "val").count(), 1);
    assert_eq!(splits.values().filter(|split| **split == "test").count(), 1);
    assert!(splits.get(&queued).is_none());
    assert!(splits.get(&discarded).is_none());

    let first = tree(&out);
    assert_eq!(first.len(), 10 * 2 + 2);
    let manifest: Value = serde_json::from_slice(&first[Path::new("export.json")]).unwrap();
    for record in manifest["samples"].as_array().unwrap() {
        let id = record["id"].as_str().unwrap();
        let split = record["split"].as_str().unwrap();
        assert_eq!(splits[id], split);
        assert!(first.contains_key(&PathBuf::from(format!("images/{split}/{id}.png"))));
        assert_ne!(id, queued);
        assert_ne!(id, discarded);
    }
    let positive = &positives[0];
    let positive_split = splits[positive.as_str()].as_str().unwrap();
    assert_eq!(
        first[&PathBuf::from(format!("labels/{positive_split}/{positive}.txt"))],
        b"1 0.500000 0.500000 0.500000 0.500000\n"
    );
    let negatives = manifest["samples"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["negative"] == true)
        .map(|r| {
            let path = format!(
                "labels/{}/{}.txt",
                r["split"].as_str().unwrap(),
                r["id"].as_str().unwrap()
            );
            first[&PathBuf::from(path)].len()
        })
        .collect::<Vec<_>>();
    assert_eq!(negatives, [0; 5]);
    let saved = data["samples"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == positive.as_str())
        .unwrap();
    assert_eq!(
        first[&PathBuf::from(format!("images/{positive_split}/{positive}.png"))],
        fs::read(saved["image_path"].as_str().unwrap()).unwrap()
    );
    let yaml = String::from_utf8(first[Path::new("data.yaml")].clone()).unwrap();
    assert!(yaml.contains("train: images/train\nval: images/val\ntest: images/test\nnc: 2\nnames:\n  0: \"target\"\n  1: \"door\"\n"));
    assert!(yaml.contains(&format!(
        "path: {:?}",
        fs::canonicalize(&out).unwrap().to_str().unwrap()
    )));

    let refused = backend
        .dispatch("detector_export_dataset", json!({ "path": out }))
        .await
        .unwrap_err();
    assert!(refused.contains("choose an empty folder"));
    assert_eq!(tree(&out), first);
    for entry in fs::read_dir(&out).unwrap() {
        let path = entry.unwrap().path();
        let _ = fs::remove_dir_all(&path).or_else(|_| fs::remove_file(&path));
    }
    call(&backend, "detector_export_dataset", json!({ "path": out })).await;
    assert_eq!(tree(&out), first);

    // The newest example becomes test; splits are keyed by example, not session.
    let mut reopened = Project::open(&folder).unwrap();
    let newest = add(
        &mut reopened,
        &session(5),
        5,
        false,
        Review::Reviewed,
        vec![door()],
    );
    backend.state.lock().unwrap().trainer.project = Some(reopened);
    let later = root.0.join("later");
    fs::create_dir(&later).unwrap();
    call(
        &backend,
        "detector_export_dataset",
        json!({ "path": later }),
    )
    .await;
    let data = call(&backend, "detector_project", json!({})).await;
    let splits = data["splits"].as_object().unwrap();
    let sample_ids: Vec<&str> = data["samples"]
        .as_array()
        .unwrap()
        .iter()
        .map(|sample| sample["id"].as_str().unwrap())
        .collect();
    assert_eq!(splits.len(), 11);
    assert!(splits.keys().all(|id| sample_ids.contains(&id.as_str())));
    assert!(splits.get("session-0").is_none());
    assert_eq!(splits[&newest], "test");
}

#[tokio::test]
async fn export_needs_three_reviewed_examples() {
    let root = TempProject::new();
    let mut project = Project::create(&root.0, vec!["door".into()]).unwrap();
    add(
        &mut project,
        &session(0),
        1,
        false,
        Review::Reviewed,
        vec![door()],
    );
    add(
        &mut project,
        &session(1),
        2,
        false,
        Review::Reviewed,
        vec![door()],
    );
    let backend = Backend::for_tests(root.0.join("config"));
    backend.state.lock().unwrap().trainer.project = Some(project);
    let out = root.0.join("dataset");
    fs::create_dir(&out).unwrap();
    let error = backend
        .dispatch("detector_export_dataset", json!({ "path": out }))
        .await
        .unwrap_err();
    assert!(error.contains("at least three examples"), "{error}");
    assert_eq!(fs::read_dir(&out).unwrap().count(), 0);
    assert!(!backend.state.lock().unwrap().trainer.busy);
}

/// A tiny YOLO-shaped ONNX file: a constant `[1, 5, 2]` output for a 32 px
/// input labelled `door`. On a 40x20 frame anchor 0 lands exactly on [`door`].
fn fixture_onnx(path: &Path) {
    fs::write(path, crate::test_models::yolo_onnx(&["door"])).unwrap();
}

struct Stub;

impl blockwork_core::detect::Detector for Stub {
    fn detect(&self, image: &Image) -> Result<Vec<blockwork_core::detect::Detection>, String> {
        let found = |label: &str, x, y, w, h| blockwork_core::detect::Detection {
            x,
            y,
            w,
            h,
            label: label.into(),
            score: 0.9,
            id: None,
        };
        // Shade 10 and 11 hold a door; every frame has an off-project cat.
        let mut boxes = vec![found("cat", 0.0, 0.0, 4.0, 4.0)];
        if matches!(image.pixel(0, 0)[0], 10 | 11) {
            boxes.push(found("DOOR", 11.0, 5.0, 20.0, 10.0));
        }
        Ok(boxes)
    }
}

/// Model files saying `stub` load as [`Stub`]; anything else through the real loader.
struct FixtureModels(PathBuf);

impl Models for FixtureModels {
    fn dir(&self) -> Result<PathBuf, String> {
        Ok(self.0.clone())
    }

    fn load(
        &self,
        path: &Path,
    ) -> Result<
        (
            Box<dyn blockwork_core::detect::Detector + Send>,
            Vec<String>,
        ),
        String,
    > {
        if fs::read(path).map_err(|e| e.to_string())? == b"stub" {
            return Ok((Box::new(Stub), vec!["door".into(), "cat".into()]));
        }
        InstalledModels.load(path)
    }
}

#[test]
fn trained_detector_installs_with_low_precision_and_gets_a_unique_model_name() {
    let root = TempProject::new();
    let folder = root.0.join("project");
    fs::create_dir_all(&folder).unwrap();
    let mut project = Project::create(&folder, vec!["door".into()]).unwrap();
    // The newest two examples make up the held-out tenth.
    for index in 0..19 {
        add(
            &mut project,
            &session(index),
            10,
            false,
            Review::Reviewed,
            vec![door()],
        );
    }
    add(
        &mut project,
        &session(19),
        100,
        true,
        Review::Reviewed,
        vec![],
    );
    project.assign_splits().unwrap();

    let models = root.0.join("models");
    let test = TrainingTest {
        cases: test_cases(&project).unwrap(),
        labels: project.labels().to_vec(),
        name: "Front doors".into(),
        region: Some(Rect {
            x: 16.0,
            y: 20.0,
            width: 320.0,
            height: 200.0,
        }),
        models: Arc::new(FixtureModels(models.clone())),
    };
    let failing = root.0.join("fixture.onnx");
    fixture_onnx(&failing);
    let report = test.evaluate(&failing).unwrap();
    assert_eq!(report.samples.len(), 2);
    assert!(!report.passed);
    fs::create_dir(&models).unwrap();
    fs::write(models.join("Front doors.onnx"), b"original").unwrap();
    assert_eq!(
        test.install(&failing, Some(&report)).unwrap(),
        "Front doors 2"
    );
    assert_eq!(
        fs::read(models.join("Front doors.onnx")).unwrap(),
        b"original"
    );
    assert_eq!(
        fs::read(models.join("Front doors 2.onnx")).unwrap(),
        fs::read(&failing).unwrap()
    );
    let about: Value =
        serde_json::from_slice(&fs::read(models.join("Front doors 2.json")).unwrap()).unwrap();
    assert_eq!(about["replay"]["precision"], json!(report.precision));

    // A test that couldn't finish still allows installing a loadable model.
    assert_eq!(test.install(&failing, None).unwrap(), "Front doors 3");
    let about: Value =
        serde_json::from_slice(&fs::read(models.join("Front doors 3.json")).unwrap()).unwrap();
    assert!(about["replay"].is_null());
    assert_eq!(about["capture_region"], json!(test.region));
}

#[tokio::test]
async fn replay_scores_the_test_split_and_installs_regardless_of_score() {
    let root = TempProject::new();
    let folder = root.0.join("project");
    let models = root.0.join("models");
    fs::create_dir_all(&folder).unwrap();
    fs::create_dir_all(&models).unwrap();
    let mut project = Project::create(&folder, vec!["target".into(), "door".into()]).unwrap();
    // Thirty reviewed examples make the newest three the test split.
    for index in 0..9 {
        for offset in 0..3 {
            add(
                &mut project,
                &session(index),
                30 + offset,
                false,
                Review::Reviewed,
                vec![door()],
            );
        }
    }
    let test_positive = add(
        &mut project,
        &session(9),
        10,
        false,
        Review::Reviewed,
        vec![door()],
    );
    add(
        &mut project,
        &session(9),
        11,
        false,
        Review::Reviewed,
        vec![door()],
    );
    add(
        &mut project,
        &session(9),
        100,
        true,
        Review::Reviewed,
        vec![],
    );
    add(&mut project, &session(9), 12, false, Review::Queued, vec![]);
    let backend = Backend::for_tests(root.0.join("config"));
    {
        let mut s = backend.state.lock().unwrap();
        s.trainer.project = Some(project);
        s.trainer.models = Arc::new(FixtureModels(models.clone()));
    }
    fs::write(models.join("existing.onnx"), b"keep me").unwrap();
    let onnx = root.0.join("fixture.onnx");
    fixture_onnx(&onnx);
    fs::write(root.0.join("stub.onnx"), b"stub").unwrap();
    let dataset = root.0.join("dataset");
    fs::create_dir(&dataset).unwrap();
    call(
        &backend,
        "detector_export_dataset",
        json!({ "path": dataset }),
    )
    .await;
    let before = (tree(&folder), tree(&models), tree(&dataset));

    let none = backend
        .dispatch("detector_install_model", json!({ "name": "doors" }))
        .await
        .unwrap_err();
    assert!(none.contains("Replay a model"), "{none}");

    // The real loader and YOLO decoding, on a fixture model.
    let report = call(
        &backend,
        "detector_replay",
        json!({ "model": onnx, "minScore": 0.5 }),
    )
    .await;
    assert_eq!(report["model_labels"], json!(["door"]));
    assert_eq!(report["samples"].as_array().unwrap().len(), 3);
    assert_eq!(
        (
            &report["hits"],
            &report["misses"],
            &report["false_detections"]
        ),
        (&json!(2), &json!(0), &json!(1))
    );
    assert_eq!(report["passed"], false);
    let hit = report["samples"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["id"] == test_positive.as_str())
        .unwrap();
    assert_eq!(
        hit["hits"][0],
        json!({ "label": "door", "x": 10.0, "y": 5.0, "width": 20.0, "height": 10.0, "score": 0.8999999761581421 })
    );
    assert!(hit["latency_ms"].as_f64().unwrap() > 0.0);
    // A higher bar hides every box, so both doors are missed.
    let strict = call(
        &backend,
        "detector_replay",
        json!({ "model": onnx, "minScore": 0.95 }),
    )
    .await;
    assert_eq!((&strict["hits"], &strict["misses"]), (&json!(0), &json!(2)));
    assert_eq!(strict["precision"], Value::Null);
    assert_eq!(before, (tree(&folder), tree(&models), tree(&dataset)));
    let id = call(
        &backend,
        "detector_install_model",
        json!({ "name": "strict doors" }),
    )
    .await;
    assert_eq!(id, "strict doors");
    assert_eq!(
        fs::read(models.join("strict doors.onnx")).unwrap(),
        fs::read(&onnx).unwrap()
    );

    let report = call(
        &backend,
        "detector_replay",
        json!({ "model": root.0.join("stub.onnx"), "minScore": 0.25 }),
    )
    .await;
    assert_eq!(
        (
            &report["hits"],
            &report["misses"],
            &report["false_detections"]
        ),
        (&json!(2), &json!(0), &json!(0))
    );
    assert_eq!(
        (&report["recall"], &report["passed"]),
        (&json!(1.0), &json!(true))
    );
    assert_eq!((before.0, before.2), (tree(&folder), tree(&dataset)));
    assert!(!backend.state.lock().unwrap().trainer.busy);

    for (name, error) in [
        ("../doors", "letters, numbers"),
        ("doors.onnx", "letters, numbers"),
        ("mc-player-320-v1", "built-in"),
        ("existing", "already installed"),
    ] {
        let refused = backend
            .dispatch("detector_install_model", json!({ "name": name }))
            .await
            .unwrap_err();
        assert!(refused.contains(error), "{name}: {refused}");
    }
    assert_eq!(fs::read(models.join("existing.onnx")).unwrap(), b"keep me");
    let id = call(
        &backend,
        "detector_install_model",
        json!({ "name": "Front doors" }),
    )
    .await;
    assert_eq!(id, "Front doors");
    assert_eq!(fs::read(models.join("Front doors.onnx")).unwrap(), b"stub");
    let about: Value =
        serde_json::from_slice(&fs::read(models.join("Front doors.json")).unwrap()).unwrap();
    assert_eq!(about["sha256"], report["sha256"]);
    assert_eq!(about["replay"]["test_examples"], 3);
    let files: Vec<_> = fs::read_dir(&models)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    assert_eq!(files.len(), 5, "{files:?}");

    // Installed models replay by name, and a changed file can't be installed.
    let by_name = call(
        &backend,
        "detector_replay",
        json!({ "model": "Front doors", "minScore": 0.25 }),
    )
    .await;
    assert_eq!(by_name["passed"], true);
    fs::write(models.join("Front doors.onnx"), b"stub, changed").unwrap();
    let changed = backend
        .dispatch("detector_install_model", json!({ "name": "Again" }))
        .await
        .unwrap_err();
    assert!(changed.contains("replay it again"), "{changed}");
    let missing = backend
        .dispatch(
            "detector_replay",
            json!({ "model": "nope", "minScore": 0.25 }),
        )
        .await
        .unwrap_err();
    assert!(
        missing.contains("no installed model named nope"),
        "{missing}"
    );
}

#[tokio::test]
async fn replay_refuses_models_without_the_project_labels() {
    let root = TempProject::new();
    let mut project = Project::create(&root.0, vec!["exit sign".into()]).unwrap();
    for index in 0..3 {
        add(
            &mut project,
            &session(index),
            10,
            true,
            Review::Reviewed,
            vec![],
        );
    }
    let backend = Backend::for_tests(root.0.join("config"));
    {
        let mut s = backend.state.lock().unwrap();
        s.trainer.project = Some(project);
        s.trainer.models = Arc::new(FixtureModels(root.0.clone()));
    }
    fs::write(root.0.join("stub.onnx"), b"stub").unwrap();
    let error = backend
        .dispatch(
            "detector_replay",
            json!({ "model": "stub", "minScore": 0.25 }),
        )
        .await
        .unwrap_err();
    assert!(error.contains("pick a model trained on them"), "{error}");
    assert!(backend.state.lock().unwrap().trainer.replay.is_none());
    assert!(!backend.state.lock().unwrap().trainer.busy);
}

#[test]
fn project_summaries_list_the_folder_and_recent_projects() {
    let root = TempProject::new();
    let folder = root.0.join("detector-projects");
    fs::create_dir(&folder).unwrap();
    let inside = folder.join("first");
    fs::create_dir(&inside).unwrap();
    Project::create(&inside, vec!["door".into()]).unwrap();
    let outside = root.0.join("outside");
    fs::create_dir(&outside).unwrap();
    Project::create(&outside, vec!["exit sign".into(), "lamp".into()]).unwrap();
    fs::write(
        folder.join(".recent-projects.json"),
        json!({ "paths": [outside] }).to_string(),
    )
    .unwrap();

    let rows = Project::summaries_in(&folder).unwrap();
    assert_eq!(rows.len(), 2);
    assert!(rows.iter().all(|row| row.error.is_none()));
    assert!(rows.iter().any(|row| row.labels == ["door"]));
    assert!(rows.iter().any(|row| row.labels == ["exit sign", "lamp"]));
    assert!(
        rows.iter()
            .any(|row| row.path == fs::canonicalize(&outside).unwrap())
    );
}

#[test]
fn project_rename_and_delete_keep_other_files() {
    let root = TempProject::new();
    let folder = root.0.join("project");
    fs::create_dir(&folder).unwrap();
    Project::create(&folder, vec!["door".into()]).unwrap();
    fs::write(folder.join("notes.txt"), "keep me").unwrap();

    Project::rename(&folder, "Front doors").unwrap();
    let rows = Project::summaries_in(&root.0).unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].title, "Front doors");
    assert_eq!(rows[0].name, "project");

    Project::delete(&folder).unwrap();
    assert!(folder.join("notes.txt").is_file());
    assert!(!folder.join("detector-project.json").exists());
    assert!(!folder.join("detector-samples").exists());
}

#[test]
fn rename_label_updates_boxes_and_the_manifest() {
    let root = TempProject::new();
    let folder = root.0.join("project");
    fs::create_dir(&folder).unwrap();
    let mut project = Project::create(&folder, vec!["door".into(), "sign".into()]).unwrap();
    let id = add(
        &mut project,
        &session(0),
        1,
        false,
        Review::Reviewed,
        vec![door()],
    );

    project.rename_label("door", "exit door").unwrap();
    assert_eq!(project.labels().join(","), "exit door,sign");
    assert_eq!(project.samples()[0].boxes[0].label, "exit door");
    assert!(project.rename_label("exit door", "sign").is_err());

    let reopened = Project::open(&folder).unwrap();
    assert_eq!(reopened.labels().join(","), "exit door,sign");
    assert_eq!(reopened.samples()[0].id, id);
    assert_eq!(reopened.samples()[0].boxes[0].label, "exit door");
}
