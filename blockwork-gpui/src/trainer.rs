//! DetectorTrainerPage.qml's view logic: the project list, the review queue
//! with its undo history, box drawing and the training job, without drawing.
//! Daemon calls go out through `outbox`; the shell sends them.

use std::rc::Rc;

use blockwork_client::i18n::translate;
use serde_json::{Value, json};

/// What the page asks the shell to send.
#[derive(Debug, Clone, PartialEq)]
pub enum Out {
    /// `root.call`: one at a time, its reply comes back to `reply`.
    Call(String, Value),
    /// `detector_training_status`, polled beside other calls.
    Status,
}

/// A dialog the page shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Dialog {
    /// The capture region picker over a preview `{image, width, height}`.
    Region {
        preview: Value,
        /// x, y, width, height in window pixels.
        selection: (f64, f64, f64, f64),
    },
    RenameProject(Value),
    RenameLabel,
    DeleteProject(Value),
    Train,
    RemoveTraining,
    NewProject,
    ModelTest,
}

/// One review step for undo and redo.
#[derive(Debug, Clone, PartialEq)]
pub struct Entry {
    pub id: String,
    pub before: (String, Vec<Value>),
    pub after: (String, Vec<Value>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BoxAction {
    Draw,
    Move,
    Resize { right: bool, bottom: bool },
}

#[derive(Debug, Clone, Copy)]
pub struct BoxDrag {
    pub action: BoxAction,
    pub start: (f64, f64),
    pub at: (f64, f64),
}

/// The base models and image sizes the training dialog offers.
pub const BASES: [(&str, &str); 3] = [
    ("Nano (fastest)", "yolov8n.pt"),
    ("Small", "yolov8s.pt"),
    ("Medium", "yolov8m.pt"),
];
pub const SIZES: [u32; 3] = [320, 480, 640];

#[derive(Debug, Clone)]
pub struct Ui {
    pub locale: String,
    pub project: Option<Rc<Value>>,
    pub windows: Vec<Value>,
    pub window_index: Option<usize>,
    pub sample_id: String,
    pub boxes: Vec<Value>,
    pub selected_box: Option<usize>,
    pub label_index: usize,
    pub error_text: String,
    pub notice: String,
    pub installed_models: Option<Vec<String>>,
    pub model: String,
    /// Only a manual test can be installed through `detector_install_model`.
    pub replay: Option<Rc<Value>>,
    training_report: Option<Rc<Value>>,
    pub request: Option<String>,
    /// The key the current call's reply comes back under.
    pub request_key: String,
    pending_review: Option<(String, String)>,
    loaded_revision: Option<u64>,
    pub project_entries: Vec<Value>,
    pub projects_folder: String,
    pub projects_loaded: bool,
    pub menu_target: Option<Value>,
    pub training: Option<Rc<Value>>,
    pub training_polling: bool,
    pub status_key: String,
    pub train_notice: String,
    pub train_error: String,
    pub undo: Vec<Entry>,
    pub redo: Vec<Entry>,
    pending_restore: Option<(Entry, bool)>,
    reveal_id: String,
    /// "queued", "reviewed" or "discarded".
    pub filter: String,
    /// 0 newest first, 1 examples first, 2 negatives first.
    pub review_order: usize,
    /// The training dialog shows settings instead of the last result.
    pub configuring: bool,
    pub dialog: Option<Dialog>,
    /// Dialog fields, as typed.
    pub epochs: String,
    pub base: usize,
    pub image_size: usize,
    pub min_score: String,
    pub model_name: String,
    pub labels_text: String,
    pub rename_text: String,
    pub label_from: String,
    pub label_text: String,
    /// A box being dragged on the picture: start and end in painted pixels.
    pub drag: Option<BoxDrag>,
    pub outbox: Vec<Out>,
}

fn arg(text: String, values: &[String]) -> String {
    let mut out = text;
    for (i, value) in values.iter().enumerate() {
        out = out.replacen(&format!("%{}", i + 1), value, 1);
    }
    out
}

fn str_of(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

fn len(value: &Value) -> usize {
    value.as_array().map_or(0, Vec::len)
}

impl Ui {
    pub fn new(locale: &str) -> Self {
        let mut ui = Ui {
            locale: locale.to_owned(),
            project: None,
            windows: vec![],
            window_index: None,
            sample_id: String::new(),
            boxes: vec![],
            selected_box: None,
            label_index: 0,
            error_text: String::new(),
            notice: String::new(),
            installed_models: None,
            model: String::new(),
            replay: None,
            training_report: None,
            request: None,
            request_key: String::new(),
            pending_review: None,
            loaded_revision: None,
            project_entries: vec![],
            projects_folder: String::new(),
            projects_loaded: false,
            menu_target: None,
            training: None,
            training_polling: false,
            status_key: String::new(),
            train_notice: String::new(),
            train_error: String::new(),
            undo: vec![],
            redo: vec![],
            pending_restore: None,
            reveal_id: String::new(),
            filter: "queued".into(),
            review_order: 0,
            configuring: false,
            dialog: None,
            epochs: "50".into(),
            base: 0,
            image_size: 0,
            min_score: "0.25".into(),
            model_name: String::new(),
            labels_text: String::new(),
            rename_text: String::new(),
            label_from: String::new(),
            label_text: String::new(),
            drag: None,
            outbox: vec![],
        };
        // Component.onCompleted.
        ui.poll_training();
        ui
    }

    pub fn tr(&self, source: &'static str) -> String {
        translate(&self.locale, "DetectorTrainerPage", source).to_owned()
    }

    pub fn trf(&self, source: &'static str, values: &[String]) -> String {
        arg(self.tr(source), values)
    }

    // --- Derived lists ---

    pub fn all_samples(&self) -> &[Value] {
        self.project
            .as_ref()
            .and_then(|p| p["samples"].as_array())
            .map_or(&[], Vec::as_slice)
    }

    pub fn labels(&self) -> Vec<String> {
        self.project
            .as_ref()
            .and_then(|p| p["labels"].as_array())
            .map(|l| l.iter().map(str_of).collect())
            .unwrap_or_default()
    }

    pub fn count(&self, review: &str) -> usize {
        self.all_samples()
            .iter()
            .filter(|row| row["review"] == review)
            .count()
    }

    /// The examples the list shows, in the chosen order.
    pub fn shown(&self) -> Vec<&Value> {
        let mut rows: Vec<_> = self
            .all_samples()
            .iter()
            .filter(|row| row["review"] == self.filter.as_str())
            .collect();
        if self.review_order != 0 {
            let negative_first = self.review_order == 2;
            rows.sort_by_key(|row| (row["intended_negative"] == true) != negative_first);
        }
        rows
    }

    pub fn shown_index(&self) -> Option<usize> {
        self.shown()
            .iter()
            .position(|row| row["id"] == self.sample_id.as_str())
    }

    pub fn sample(&self) -> Option<&Value> {
        self.all_samples()
            .iter()
            .find(|row| row["id"] == self.sample_id.as_str())
    }

    pub fn replay_result(&self) -> Option<Value> {
        self.replay
            .as_ref()
            .or(self.training_report.as_ref())
            .and_then(|r| {
                r["samples"]
                    .as_array()?
                    .iter()
                    .find(|row| row["id"] == self.sample_id.as_str())
                    .cloned()
            })
    }

    pub fn training_running(&self) -> bool {
        self.training
            .as_ref()
            .is_some_and(|t| t["job"]["running"] == true)
    }

    // --- Texts ---

    pub fn next_step_text(&self) -> String {
        let queued = self.count("queued");
        if queued == 1 {
            return self
                .tr("1 example left to review. Approve it with the object boxed, or discard it.");
        }
        if queued > 1 {
            return self.trf(
                "%1 examples left to review. Approve the ones with the object boxed, discard the rest.",
                &[queued.to_string()],
            );
        }
        let reviewed = self.count("reviewed");
        if reviewed == 0 {
            return self.tr("Approve examples with a box around each object, or negatives without boxes, to build the dataset.");
        }
        if reviewed < 3 {
            return self.trf("Approve at least three examples so the dataset can have training, validation and test images. You have %1.", &[reviewed.to_string()]);
        }
        self.tr("Train a detector from your approved examples. Blockwork tests it before installing it.")
    }

    pub fn project_title(&self, row: &Value) -> String {
        [&row["title"], &row["name"]]
            .iter()
            .find_map(|v| v.as_str().filter(|s| !s.is_empty()).map(str::to_owned))
            .unwrap_or_else(|| self.tr("Detector project"))
    }

    pub fn project_status(&self, row: &Value) -> String {
        if let Some(error) = row["error"].as_str() {
            return error.to_owned();
        }
        let samples = row["samples"].as_u64().unwrap_or(0);
        let reviewed = row["reviewed"].as_u64().unwrap_or(0).to_string();
        match samples {
            0 => self.tr("No examples yet"),
            1 => self.trf("1 example, %1 approved", &[reviewed]),
            n => self.trf("%1 examples, %2 approved", &[n.to_string(), reviewed]),
        }
    }

    pub fn project_where(&self, row: &Value) -> String {
        let path = str_of(&row["path"]);
        let folder = &self.projects_folder;
        let direct = format!("{folder}/{}", str_of(&row["name"]));
        if !folder.is_empty() && path.starts_with(&format!("{folder}/")) && path != direct {
            path
        } else {
            String::new()
        }
    }

    /// "Edited <date>" and where the project lives, if outside the folder.
    pub fn project_meta(&self, row: &Value) -> String {
        let when = row["modified"]
            .as_i64()
            .and_then(chrono::DateTime::from_timestamp_millis)
            .map(|at| {
                let at = at.with_timezone(&chrono::Local);
                self.trf("Edited %1", &[short_date_time(&at)])
            })
            .unwrap_or_default();
        [when, self.project_where(row)]
            .into_iter()
            .filter(|p| !p.is_empty())
            .collect::<Vec<_>>()
            .join("   ")
    }

    pub fn window_label(&self, window: &Value) -> String {
        let title = window["title"]
            .as_str()
            .filter(|t| !t.is_empty())
            .map(str::to_owned)
            .unwrap_or_else(|| self.tr("Untitled"));
        match window["app"].as_str() {
            Some(app) if !app.is_empty() && app != title => {
                self.trf("%1 - %2", &[title, app.to_owned()])
            }
            _ => title,
        }
    }

    pub fn sample_status(&self, row: &Value) -> String {
        self.tr(match row["review"].as_str() {
            Some("reviewed") => "Reviewed",
            Some("discarded") => "Discarded",
            _ if row["intended_negative"] == true => "Queued negative",
            _ => "Queued example",
        })
    }

    pub fn sample_title(&self, row: &Value) -> String {
        let boxes = len(&row["boxes"]);
        let kind = if row["intended_negative"] == true {
            self.tr("Negative")
        } else if boxes == 1 {
            self.tr("1 box")
        } else if boxes > 1 {
            self.trf("%1 boxes", &[boxes.to_string()])
        } else {
            self.tr("Example")
        };
        let time = row["captured_at"]
            .as_str()
            .and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok())
            .map(|at| short_time(&at.with_timezone(&chrono::Local)))
            .unwrap_or_default();
        if time.is_empty() {
            kind
        } else {
            self.trf("%1, %2", &[kind, time])
        }
    }

    pub fn percent(&self, share: &Value) -> String {
        match share.as_f64() {
            Some(v) => self.trf("%1%", &[(v * 100.0).round().to_string()]),
            None => self.tr("none"),
        }
    }

    pub fn replay_summary(&self, report: &Value) -> String {
        let n = |k: &str| report[k].as_f64().unwrap_or(0.0).round().to_string();
        self.trf(
            "%1 hits, %2 misses and %3 false detections on %4 test examples. Recall %5, precision %6. Median %7 ms, slowest %8 ms.",
            &[
                n("hits"),
                n("misses"),
                n("false_detections"),
                len(&report["samples"]).to_string(),
                self.percent(&report["recall"]),
                self.percent(&report["precision"]),
                n("median_ms"),
                n("slowest_ms"),
            ],
        )
    }

    pub fn shortcut(state: &Value, action: &str) -> String {
        state["hotkey_bindings"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|b| b["action"]["type"] == action)
            .map(|b| str_of(&b["combo_display"]))
            .unwrap_or_default()
    }

    pub fn is_binding(state: &Value, action: &str) -> bool {
        state["combo_capture"]["action"]["type"] == action
    }

    /// The line under Start capturing.
    pub fn capture_hint(&self, state: &Value) -> String {
        let trainer = &state["detector_trainer"];
        if trainer["pending"] == true {
            return self.tr("Capturing...");
        }
        if let Some(message) = trainer["feedback"]["message"]
            .as_str()
            .filter(|m| !m.is_empty())
        {
            return message.to_owned();
        }
        let shortcut = Self::shortcut(state, "CaptureExample");
        let armed = &trainer["armed"];
        if !armed.is_null() {
            let name = armed["title"]
                .as_str()
                .filter(|t| !t.is_empty())
                .or(armed["app"].as_str())
                .unwrap_or_default()
                .to_owned();
            return self.trf(
                "Switch to %1 and press %2 when the object is on screen.",
                &[name, shortcut],
            );
        }
        if self.windows.is_empty() && self.request.as_deref() != Some("detector_windows") {
            return self
                .tr("No other windows are open. Open the app you want to capture, then refresh.");
        }
        if shortcut.is_empty() {
            self.tr("Set a Capture example shortcut to start.")
        } else {
            String::new()
        }
    }

    /// The hint beside Discard and Approve.
    pub fn review_hint(&self) -> String {
        let negative = self
            .sample()
            .is_some_and(|s| s["intended_negative"] == true);
        self.tr(if negative {
            "Negative example: approve it if the object isn't anywhere in the picture."
        } else if self.boxes.is_empty() {
            "Draw a box around each object to approve this example."
        } else if self.selected_box.is_some() {
            "Backspace removes the selected box."
        } else {
            "Enter approves, X discards, arrow keys move between examples."
        })
    }

    pub fn empty_list_text(&self) -> String {
        self.tr(match self.filter.as_str() {
            "queued" if self.all_samples().is_empty() => {
                "No captures yet. Start capturing, then press your shortcut."
            }
            "queued" => "All caught up. Export the dataset to train a model.",
            "reviewed" => "Nothing approved yet.",
            _ => "Nothing discarded.",
        })
    }

    // --- Calls ---

    pub fn call(&mut self, command: &str, args: Value) {
        if self.request.is_some() {
            return;
        }
        // A revision refresh can follow the export or replay reply in the same frame.
        if command != "detector_project" {
            self.error_text.clear();
            self.notice.clear();
        }
        self.request = Some(command.to_owned());
        self.outbox.push(Out::Call(command.to_owned(), args));
    }

    /// `loadProject`, run whenever the trainer's revision may have moved.
    pub fn sync(&mut self, revision: u64) {
        if self.request.is_some() || self.loaded_revision == Some(revision) {
            return;
        }
        self.loaded_revision = Some(revision);
        self.call("detector_project", json!({}));
    }

    pub fn poll_training(&mut self) {
        if self.training_polling {
            return;
        }
        self.training_polling = true;
        self.outbox.push(Out::Status);
    }

    /// The trainingPoll timer's condition.
    pub fn wants_poll(&self) -> bool {
        self.training_running() || (self.dialog == Some(Dialog::Train) && self.awaiting_status())
    }

    pub fn open_project(&mut self, row: &Value) {
        if self.request.is_some() || !row["error"].is_null() {
            return;
        }
        self.open_folder(row["path"].as_str(), None);
    }

    /// The daemon creates a project when given labels, otherwise it opens the folder.
    pub fn open_folder(&mut self, path: Option<&str>, labels: Option<Vec<String>>) {
        if self.request.is_some() || labels.as_ref().is_some_and(Vec::is_empty) {
            return;
        }
        let mut args = json!({});
        if let Some(path) = path {
            args["path"] = json!(path);
        }
        if let Some(labels) = labels {
            args["labels"] = json!(labels);
        } else if path.is_none() {
            return;
        }
        self.dialog = None;
        self.call("detector_open_project", args);
    }

    pub fn open_projects_folder(&mut self) {
        self.call("detector_open_projects_folder", json!({}));
    }

    pub fn select_sample(&mut self, row: Option<&Value>) {
        self.drag = None;
        self.sample_id = row.map(|r| str_of(&r["id"])).unwrap_or_default();
        self.boxes = row
            .and_then(|r| r["boxes"].as_array().cloned())
            .unwrap_or_default();
        self.selected_box = None;
    }

    pub fn set_review_order(&mut self, order: usize) {
        self.review_order = order;
        self.select_first();
    }

    pub fn select_id(&mut self, id: &str) {
        if id == self.sample_id {
            return;
        }
        if let Some(row) = self
            .all_samples()
            .iter()
            .find(|row| row["id"] == id)
            .cloned()
        {
            self.select_sample(Some(&row));
        }
    }

    pub fn select_first(&mut self) {
        let first = self.shown().into_iter().next().cloned();
        self.select_sample(first.as_ref());
    }

    pub fn step(&mut self, delta: isize) {
        let shown = self.shown();
        if shown.is_empty() {
            return;
        }
        let at = match shown
            .iter()
            .position(|row| row["id"] == self.sample_id.as_str())
        {
            None => 0,
            Some(i) => (i as isize + delta).clamp(0, shown.len() as isize - 1) as usize,
        };
        if shown[at]["id"] != self.sample_id.as_str() {
            let row = shown[at].clone();
            self.select_sample(Some(&row));
        }
    }

    pub fn show_filter(&mut self, review: &str) {
        self.filter = review.to_owned();
        if self.sample().is_none_or(|s| s["review"] != review) {
            self.select_first();
        }
    }

    pub fn can_approve(&self, picture_ready: bool) -> bool {
        self.request.is_none() && self.drag.is_none() && self.sample().is_some() && picture_ready
    }

    pub fn can_undo(&self) -> bool {
        self.request.is_none() && !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        self.request.is_none() && !self.redo.is_empty()
    }

    pub fn review(&mut self, status: &str) {
        if self.request.is_some() || self.drag.is_some() {
            return;
        }
        let Some(sample) = self.sample() else {
            return;
        };
        if status == "reviewed" && sample["intended_negative"] != true && self.boxes.is_empty() {
            self.error_text =
                self.tr("Draw a box around the object before approving this example.");
            return;
        }
        self.undo.push(Entry {
            id: self.sample_id.clone(),
            before: (
                str_of(&sample["review"]),
                sample["boxes"].as_array().cloned().unwrap_or_default(),
            ),
            after: (status.to_owned(), self.boxes.clone()),
        });
        self.pending_review = Some((self.sample_id.clone(), status.to_owned()));
        let args = json!({"sampleId": self.sample_id, "review": status, "boxes": self.boxes});
        self.call("detector_review_sample", args);
    }

    fn restore(&mut self, entry: Entry, undo: bool) {
        if self.request.is_some() {
            return;
        }
        let (review, boxes) = if undo {
            entry.before.clone()
        } else {
            entry.after.clone()
        };
        let args = json!({"sampleId": entry.id, "review": review, "boxes": boxes});
        self.pending_restore = Some((entry, undo));
        self.call("detector_review_sample", args);
    }

    pub fn undo_review(&mut self) {
        if self.can_undo() {
            let entry = self.undo.last().unwrap().clone();
            self.restore(entry, true);
        }
    }

    pub fn redo_review(&mut self) {
        if self.can_redo() {
            let entry = self.redo.last().unwrap().clone();
            self.restore(entry, false);
        }
    }

    pub fn remove_selected_box(&mut self) {
        self.drag = None;
        if let Some(i) = self.selected_box.take()
            && i < self.boxes.len()
        {
            self.boxes.remove(i);
        }
    }

    pub fn begin_drag(&mut self, action: BoxAction, start: (f64, f64)) {
        self.drag = Some(BoxDrag {
            action,
            start,
            at: start,
        });
    }

    // Keep the original annotation intact until release, even when the picture is scaled.
    pub fn box_preview(&self, painted: (f64, f64)) -> Option<Value> {
        let BoxDrag { action, start, at } = self.drag?;
        if action == BoxAction::Draw || painted.0 <= 0. || painted.1 <= 0. {
            return None;
        }
        let sample = self.sample()?;
        let mut value = self.boxes.get(self.selected_box?)?.clone();
        for (pos, size, pixels, delta, end) in [
            (
                "x",
                "width",
                painted.0,
                at.0 - start.0,
                matches!(action, BoxAction::Resize { right: true, .. }),
            ),
            (
                "y",
                "height",
                painted.1,
                at.1 - start.1,
                matches!(action, BoxAction::Resize { bottom: true, .. }),
            ),
        ] {
            let max = sample[size].as_i64()?;
            let origin = value[pos].as_i64()?;
            let length = value[size].as_i64()?;
            if length <= 0 || length > max || origin < 0 || origin > max - length {
                return None;
            }
            let offset = (delta * max as f64 / pixels).round() as i64;
            if action == BoxAction::Move {
                value[pos] = json!((origin + offset).clamp(0, max - length));
            } else if end {
                value[size] = json!((length + offset).clamp(1, max - origin));
            } else {
                let next = (origin + offset).clamp(0, origin + length - 1);
                value[pos] = json!(next);
                value[size] = json!(origin + length - next);
            }
        }
        Some(value)
    }

    pub fn finish_drag(&mut self, at: (f64, f64), painted: (f64, f64)) {
        let Some(drag) = &mut self.drag else { return };
        drag.at = at;
        let (x, y) = drag.start;
        let (dx, dy) = ((at.0 - x).abs(), (at.1 - y).abs());
        if drag.action == BoxAction::Draw {
            if dx >= 3. && dy >= 3. {
                self.add_box((x, y, at.0, at.1), painted);
            } else {
                self.pick_box(at, painted);
            }
        } else if drag.action == BoxAction::Move && dx < 1. && dy < 1. {
            self.pick_box(at, painted);
        } else if let Some(value) = self.box_preview(painted)
            && let Some(i) = self.selected_box
        {
            self.boxes[i] = value;
        }
        self.drag = None;
    }

    /// Adds a box dragged from (x1, y1) to (x2, y2) on a picture painted
    /// `painted` big.
    pub fn add_box(&mut self, (x1, y1, x2, y2): (f64, f64, f64, f64), painted: (f64, f64)) {
        let labels = self.labels();
        let (Some(sample), Some(label)) = (self.sample(), labels.get(self.label_index)) else {
            return;
        };
        let (sw, sh) = (
            sample["width"].as_f64().unwrap_or(0.0),
            sample["height"].as_f64().unwrap_or(0.0),
        );
        if painted.0 <= 0.0 || painted.1 <= 0.0 {
            return;
        }
        let (scale_x, scale_y) = (sw / painted.0, sh / painted.1);
        let left = (x1.min(x2) * scale_x).floor().max(0.0);
        let top = (y1.min(y2) * scale_y).floor().max(0.0);
        let right = (x1.max(x2) * scale_x).ceil().min(sw);
        let bottom = (y1.max(y2) * scale_y).ceil().min(sh);
        if right <= left || bottom <= top {
            return;
        }
        self.error_text.clear();
        self.boxes.push(json!({
            "label": label, "x": left as u32, "y": top as u32,
            "width": (right - left) as u32, "height": (bottom - top) as u32,
        }));
        self.selected_box = Some(self.boxes.len() - 1);
    }

    /// A click without a drag picks the topmost box under it.
    pub fn pick_box(&mut self, (x, y): (f64, f64), painted: (f64, f64)) {
        let Some(sample) = self.sample() else {
            return;
        };
        let x = x * sample["width"].as_f64().unwrap_or(0.0) / painted.0;
        let y = y * sample["height"].as_f64().unwrap_or(0.0) / painted.1;
        let f = |b: &Value, k: &str| b[k].as_f64().unwrap_or(0.0);
        self.selected_box = self.boxes.iter().rposition(|b| {
            x >= f(b, "x")
                && x < f(b, "x") + f(b, "width")
                && y >= f(b, "y")
                && y < f(b, "y") + f(b, "height")
        });
    }

    pub fn choose_model(&mut self, model: String) {
        self.model = model;
        self.replay = None;
        self.training_report = None;
        self.model_name.clear();
        self.notice.clear();
        self.error_text.clear();
    }

    pub fn review_training_results(&mut self) {
        self.choose_model(self.job()["model"].as_str().unwrap_or_default().to_owned());
        self.training_report = Some(self.job()["report"].clone().into());
        self.show_replay_examples();
    }

    pub fn open_model_test(&mut self) {
        if self.installed_models.is_none() {
            self.call("list_models", json!({}));
        }
        self.dialog = Some(Dialog::ModelTest);
    }

    pub fn open_training(&mut self) {
        self.dialog = Some(Dialog::Train);
        self.train_notice.clear();
        self.train_error.clear();
        self.poll_training();
    }

    pub fn show_replay_examples(&mut self) {
        let rows = self
            .replay
            .as_ref()
            .or(self.training_report.as_ref())
            .and_then(|r| r["samples"].as_array())
            .map_or(&[][..], Vec::as_slice);
        let first = rows
            .iter()
            .find(|row| len(&row["misses"]) > 0 || len(&row["false_detections"]) > 0)
            .or(rows.first())
            .cloned();
        self.filter = "reviewed".into();
        let row = first.and_then(|first| {
            self.all_samples()
                .iter()
                .find(|sample| sample["id"] == first["id"])
                .cloned()
        });
        if let Some(row) = row {
            self.select_sample(Some(&row));
        }
    }

    pub fn open_rename_label(&mut self) {
        let labels = self.labels();
        let label = labels.get(self.label_index).cloned().unwrap_or_default();
        let index = labels.iter().position(|l| *l == label).unwrap_or(0);
        self.label_from = labels.get(index).cloned().unwrap_or_default();
        self.label_text = self.label_from.clone();
        self.dialog = Some(Dialog::RenameLabel);
    }

    /// labelRename.valid
    pub fn label_rename_valid(&self) -> bool {
        let target = self.label_text.trim();
        !target.is_empty()
            && target != self.label_from
            && !self
                .labels()
                .iter()
                .any(|l| *l != self.label_from && l == target)
    }

    /// newProject.labels
    pub fn new_labels(&self) -> Vec<String> {
        self.labels_text
            .split(',')
            .map(|l| l.trim().to_owned())
            .filter(|l| !l.is_empty())
            .collect()
    }

    pub fn epochs_valid(&self) -> bool {
        self.epochs
            .trim()
            .parse::<u32>()
            .is_ok_and(|n| (1..=500).contains(&n))
    }

    /// DoubleValidator { bottom: 0; top: 1; decimals: 2 }
    pub fn min_score_valid(&self) -> bool {
        let text = self.min_score.trim();
        let decimals = text.split_once('.').map_or(0, |(_, d)| d.len());
        decimals <= 2 && text.parse::<f64>().is_ok_and(|v| (0.0..=1.0).contains(&v))
    }

    // --- The training dialog's state ---

    pub fn job(&self) -> &Value {
        self.training.as_ref().map_or(&Value::Null, |t| &t["job"])
    }
    pub fn train_busy(&self) -> bool {
        self.job()["running"] == true
    }
    pub fn train_ready(&self) -> bool {
        self.training.as_ref().is_some_and(|t| t["ready"] == true)
    }
    pub fn train_installed(&self) -> bool {
        self.training
            .as_ref()
            .is_some_and(|t| t["installed"] == true)
    }
    pub fn awaiting_status(&self) -> bool {
        self.training.is_none() && self.train_error.is_empty()
    }
    pub fn same_project(&self) -> bool {
        let job = self.job();
        let project = job["project"].as_str().unwrap_or_default();
        project.is_empty()
            || self
                .project
                .as_ref()
                .is_some_and(|p| p["path"].as_str() == Some(project))
    }
    pub fn train_finished(&self) -> bool {
        let job = self.job();
        self.same_project()
            && job["done"] == true
            && job["model"].as_str().is_some_and(|m| !m.is_empty())
            && !self.configuring
    }
    pub fn train_stopped(&self) -> bool {
        self.same_project()
            && self.job()["cancelled"] == true
            && !self.train_busy()
            && !self.configuring
    }
    pub fn train_failed(&self) -> bool {
        let job = self.job();
        self.same_project()
            && !self.train_busy()
            && job["error"].as_str().is_some_and(|e| !e.is_empty())
            && job["cancelled"] != true
            && !self.configuring
    }
    pub fn train_working(&self) -> bool {
        self.train_busy()
            || self.awaiting_status()
            || matches!(
                self.request.as_deref(),
                Some("detector_train_model" | "detector_training_setup")
            )
    }
    pub fn train_title(&self) -> String {
        self.tr(if self.train_working() {
            "Detector training"
        } else if self.train_finished() {
            "Training results"
        } else if self.train_ready() {
            "Train a detector model"
        } else {
            "Set up detector training"
        })
    }

    pub fn start_training(&mut self) {
        self.configuring = false;
        self.train_error.clear();
        let args = json!({
            "base": BASES[self.base].1,
            "epochs": self.epochs.trim().parse::<u32>().unwrap_or(50),
            "imageSize": SIZES[self.image_size],
        });
        self.call("detector_train_model", args);
    }

    // --- Replies ---

    /// The training status poll's reply.
    pub fn status_reply(&mut self, data: Option<Value>, error: Option<String>) {
        self.training_polling = false;
        if let Some(error) = error {
            self.train_error = error;
            return;
        }
        let status = data.unwrap_or_default();
        if let Some(installed) = status["job"]["installed_model"].as_str()
            && let Some(models) = &mut self.installed_models
            && !models.iter().any(|m| m == installed)
        {
            models.push(installed.to_owned());
            models.sort();
        }
        self.training = (!status.is_null()).then(|| Rc::new(status));
    }

    /// A `root.call` reply.
    pub fn reply(&mut self, data: Option<Value>, error: Option<String>) {
        let Some(command) = self.request.take() else {
            return;
        };
        if let Some(error) = error {
            if command == "detector_replay" {
                self.replay = None;
            }
            if command == "detector_windows" {
                self.windows.clear();
                self.window_index = None;
            }
            if self.pending_review.take().is_some() {
                self.undo.pop();
            }
            self.pending_restore = None;
            self.error_text = error.clone();
            if command.starts_with("detector_training_")
                || command == "detector_train_model"
                || command == "detector_show_dataset_folder"
            {
                self.train_error = error;
            }
            return;
        }
        let reply = data.unwrap_or_default();
        match command.as_str() {
            "detector_project" => self.project_reply(reply),
            "detector_projects" => {
                self.projects_folder = str_of(&reply["folder"]);
                self.project_entries = reply["projects"].as_array().cloned().unwrap_or_default();
                self.projects_loaded = true;
            }
            "detector_review_sample" => self.review_reply(),
            "detector_export_dataset" => {
                let images = |i: usize| reply["images"][i].to_string();
                self.notice = self.trf(
                    "Exported %1 training, %2 validation and %3 test images to %4.",
                    &[images(0), images(1), images(2), str_of(&reply["folder"])],
                );
            }
            "list_models" => {
                self.installed_models = Some(
                    reply
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter(|row| row["installed"] == true)
                        .map(|row| str_of(&row["id"]))
                        .collect(),
                );
            }
            "detector_replay" => {
                self.training_report = None;
                self.replay = Some(Rc::new(reply));
            }
            "detector_install_model" => {
                let name = str_of(&reply);
                self.notice = self.trf(
                    "Installed as %1. Pick it in the Observe window block's model list.",
                    &[name.clone()],
                );
                let models = self.installed_models.get_or_insert_default();
                models.push(name);
                models.sort();
            }
            "detector_rename_label" => self.reveal_id = self.sample_id.clone(),
            "detector_rename_project" | "detector_delete_project" => {
                self.call("detector_projects", json!({}))
            }
            "detector_training_remove" => {
                self.train_notice = match reply.as_f64().filter(|b| *b > 0.0) {
                    Some(bytes) => self.trf(
                        "Removed the training files and freed %1.",
                        &[format_bytes(bytes)],
                    ),
                    None => self.tr("Training files were already removed."),
                };
            }
            "detector_preview_window" => self.open_region(reply),
            "detector_windows" => {
                self.windows = reply.as_array().cloned().unwrap_or_default();
                self.window_index = (!self.windows.is_empty()).then_some(0);
            }
            _ => {}
        }
        if matches!(
            command.as_str(),
            "detector_training_setup"
                | "detector_training_cancel"
                | "detector_train_model"
                | "detector_training_remove"
        ) {
            self.train_error.clear();
            self.poll_training();
        }
    }

    fn project_reply(&mut self, reply: Value) {
        let before = self
            .project
            .as_ref()
            .map(|p| p["path"].clone())
            .unwrap_or_default();
        let after = reply["path"].clone();
        let changed = before != after;
        if changed {
            self.replay = None;
            self.training_report = None;
            self.model_name.clear();
            self.windows.clear();
            self.window_index = None;
            self.reveal_id.clear();
            self.configuring = false;
            self.undo.clear();
            self.redo.clear();
        }
        self.project = (!reply.is_null()).then(|| Rc::new(reply));
        if self.label_index >= self.labels().len() {
            self.label_index = 0;
        }
        if changed {
            self.filter = if self.count("queued") > 0 || self.all_samples().is_empty() {
                "queued"
            } else if self.count("reviewed") > 0 {
                "reviewed"
            } else {
                "discarded"
            }
            .into();
            self.select_first();
        } else if self.sample().is_none() {
            self.select_first();
        }
        if !self.reveal_id.is_empty() {
            let id = std::mem::take(&mut self.reveal_id);
            if let Some(row) = self
                .all_samples()
                .iter()
                .find(|s| s["id"] == id.as_str())
                .cloned()
            {
                self.filter = str_of(&row["review"]);
                self.select_sample(Some(&row));
            }
        }
        // Fetch the dashboard only when visible. Reviews must not rescan every project.
        if self.project.is_none() {
            self.call("detector_projects", json!({}));
        } else if changed {
            self.call("detector_windows", json!({}));
        }
    }

    fn review_reply(&mut self) {
        if let Some((entry, undo)) = self.pending_restore.take() {
            if undo {
                self.undo.pop();
                self.filter = entry.before.0.clone();
                self.reveal_id = entry.id.clone();
                self.redo.push(entry);
            } else {
                self.redo.pop();
                self.filter = entry.after.0.clone();
                self.reveal_id = entry.id.clone();
                self.undo.push(entry);
            }
            return;
        }
        let Some((id, status)) = self.pending_review.take() else {
            return;
        };
        self.redo.clear();
        if id == self.sample_id && status != self.filter {
            let shown = self.shown();
            let at = shown.iter().position(|row| row["id"] == id.as_str());
            let rest: Vec<_> = shown
                .into_iter()
                .filter(|row| row["id"] != id.as_str())
                .collect();
            if rest.is_empty() {
                self.select_sample(None);
            } else {
                let i = at.unwrap_or(0).min(rest.len() - 1);
                let row = rest[i].clone();
                self.select_sample(Some(&row));
            }
        }
    }

    fn open_region(&mut self, preview: Value) {
        let current = self
            .project
            .as_ref()
            .map(|p| p["capture_region"].clone())
            .unwrap_or_default();
        let f = |k: &str| current[k].as_f64().unwrap_or(0.0);
        let mut selection = (f("x"), f("y"), f("width"), f("height"));
        let (pw, ph) = (
            preview["width"].as_f64().unwrap_or(0.0),
            preview["height"].as_f64().unwrap_or(0.0),
        );
        if selection.0 + selection.2 > pw || selection.1 + selection.3 > ph {
            selection = (0.0, 0.0, 0.0, 0.0);
        }
        self.dialog = Some(Dialog::Region { preview, selection });
    }
}

/// The region picker's selection dragged from `start` to `at`, both in
/// window pixels, kept inside a `frame` big window.
pub fn region_drag(start: (f64, f64), at: (f64, f64), frame: (f64, f64)) -> (f64, f64, f64, f64) {
    let x = at.0.clamp(0.0, frame.0);
    let y = at.1.clamp(0.0, frame.1);
    let left = start.0.min(x).floor();
    let top = start.1.min(y).floor();
    let right = start.0.max(x).ceil().min(frame.0);
    let bottom = start.1.max(y).ceil().min(frame.1);
    (left, top, right - left, bottom - top)
}

pub fn format_bytes(bytes: f64) -> String {
    if bytes <= 0.0 {
        return String::new();
    }
    let units = ["B", "KB", "MB", "GB"];
    let (mut size, mut unit) = (bytes, 0);
    while size >= 1024.0 && unit < units.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    if size >= 100.0 {
        format!("{size:.0} {}", units[unit])
    } else {
        format!("{size:.1} {}", units[unit])
    }
}

/// What Qt's `formatTime(date, Locale.ShortFormat)` prints: the enum reads
/// as `Qt.ISODate`, so a local `HH:mm:ss`.
pub fn short_time(at: &chrono::DateTime<chrono::Local>) -> String {
    at.format("%H:%M:%S").to_string()
}

/// `formatDateTime(date, Locale.ShortFormat)`, likewise ISO without an offset.
pub fn short_date_time(at: &chrono::DateTime<chrono::Local>) -> String {
    at.format("%Y-%m-%dT%H:%M:%S").to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(id: &str, review: &str, negative: bool) -> Value {
        json!({
            "id": id, "review": review, "intended_negative": negative,
            "boxes": [], "width": 800, "height": 600, "image_path": "/x.png",
        })
    }

    /// A page with a project open and its calls answered.
    fn page(samples: Vec<Value>) -> Ui {
        let mut ui = Ui::new("");
        ui.outbox.clear();
        ui.training_polling = false;
        ui.sync(1);
        assert_eq!(ui.outbox, [Out::Call("detector_project".into(), json!({}))]);
        ui.outbox.clear();
        ui.reply(
            Some(json!({"path": "/p", "labels": ["door", "sign"], "samples": samples})),
            None,
        );
        assert_eq!(ui.request.as_deref(), Some("detector_windows"));
        ui.reply(Some(json!([{"id":"1","title":"Editor"}])), None);
        ui.projects_folder = "/f".into();
        ui.outbox.clear();
        ui
    }

    #[test]
    fn dashboard_creates_opens_and_closes_projects() {
        let mut ui = Ui::new("");
        ui.sync(0);
        ui.reply(Some(Value::Null), None);
        assert_eq!(ui.request.as_deref(), Some("detector_projects"));
        ui.reply(Some(json!({"folder": "/projects", "projects": []})), None);
        ui.outbox.clear();
        ui.dialog = Some(Dialog::NewProject);
        ui.labels_text = " , ".into();
        ui.open_folder(None, Some(ui.new_labels()));
        assert!(ui.outbox.is_empty());
        assert_eq!(ui.dialog, Some(Dialog::NewProject));

        ui.labels_text = " gate, sign ".into();
        ui.open_folder(None, Some(ui.new_labels()));
        assert_eq!(
            ui.outbox.pop(),
            Some(Out::Call(
                "detector_open_project".into(),
                json!({"labels":["gate", "sign"]})
            ))
        );
        assert!(ui.dialog.is_none());
        // The daemon can publish its new revision before acknowledging the command.
        ui.sync(1);
        assert!(ui.outbox.is_empty());
        ui.reply(None, None);
        ui.sync(1);
        assert_eq!(ui.request.as_deref(), Some("detector_project"));
        ui.reply(
            Some(json!({"path":"/projects/test", "labels":["gate", "sign"], "samples":[]})),
            None,
        );
        assert_eq!(ui.request.as_deref(), Some("detector_windows"));
        ui.reply(Some(json!([{"id":"win"}])), None);
        assert_eq!(ui.window_index, Some(0));

        ui.call("detector_close_project", json!({}));
        ui.reply(None, None);
        ui.sync(2);
        ui.reply(None, None);
        assert!(ui.project.is_none() && ui.windows.is_empty());
        assert_eq!(ui.request.as_deref(), Some("detector_projects"));
        ui.reply(
            Some(json!({"folder":"/projects","projects":[{"path":"/projects/test"}]})),
            None,
        );
        ui.open_project(&ui.project_entries[0].clone());
        assert_eq!(
            ui.outbox.pop(),
            Some(Out::Call(
                "detector_open_project".into(),
                json!({"path":"/projects/test"})
            ))
        );
        ui.reply(None, None);
        ui.open_folder(Some("/custom"), Some(ui.new_labels()));
        assert_eq!(
            ui.outbox.pop(),
            Some(Out::Call(
                "detector_open_project".into(),
                json!({"path":"/custom","labels":["gate","sign"]})
            ))
        );
    }

    #[test]
    fn capture_and_split_updates_keep_annotations_and_feedback() {
        let example = sample("a", "queued", false);
        let mut ui = page(vec![example.clone()]);
        assert!(!ui.can_approve(false));
        ui.label_index = 1;
        ui.add_box((70.0, 33.0, -5.0, 4.0), (400.0, 300.0));
        let project = json!({"path":"/p", "labels":["door","sign"],
            "samples":[sample("b", "queued", true), example]});
        ui.sync(2);
        ui.reply(Some(project.clone()), None);
        assert_eq!(ui.sample_id, "a");
        assert_eq!(
            ui.boxes,
            [json!({"label":"sign","x":0,"y":8,"width":140,"height":58})]
        );
        assert!(ui.request.is_none());
        assert_eq!(ui.window_index, Some(0));
        ui.begin_drag(BoxAction::Draw, (2., 3.));
        ui.select_id("b");
        assert!(ui.drag.is_none() && ui.boxes.is_empty());
        ui.call("detector_export_dataset", json!({}));
        ui.reply(
            Some(json!({"images":[10,1,1], "folder":"/p/dataset"})),
            None,
        );
        ui.sync(3);
        ui.reply(Some(project), None);
        assert!(ui.notice.contains("/p/dataset"));
        assert!(ui.request.is_none());
    }

    #[test]
    fn training_and_manual_test_reports_are_distinct() {
        let mut ui = page(vec![
            sample("one", "reviewed", false),
            sample("two", "reviewed", true),
        ]);
        let report =
            json!({"samples":[{"id":"one","hits":[{}]}, {"id":"two","false_detections":[{}]}]});
        ui.status_reply(
            Some(
                json!({"ready":true, "job":{"project":"/p", "model":"/m.onnx",
            "done":true, "report":report}}),
            ),
            None,
        );
        ui.review_training_results();
        assert_eq!(ui.sample_id, "two");
        assert_eq!(ui.replay_result().unwrap()["id"], "two");
        assert!(ui.replay.is_none());
        ui.open_model_test();
        assert_eq!(ui.request.as_deref(), Some("list_models"));
        ui.reply(
            Some(json!([{"id":"a","installed":true},{"id":"b","installed":false}])),
            None,
        );
        assert_eq!(ui.installed_models.as_ref().unwrap(), &["a"]);
        ui.call("detector_replay", json!({"model":ui.model,"minScore":0.25}));
        ui.reply(Some(report), None);
        assert!(ui.replay.is_some());
        ui.choose_model("a".into());
        assert!(ui.replay.is_none() && ui.replay_result().is_none());
        ui.call("detector_replay", json!({"model":"a","minScore":0.25}));
        ui.reply(None, Some("Missing test split".into()));
        ui.sync(2);
        assert_eq!(ui.error_text, "Missing test split");
    }

    #[test]
    fn opening_polls_training_once() {
        let mut ui = Ui::new("");
        assert_eq!(ui.outbox, [Out::Status]);
        ui.poll_training();
        assert_eq!(ui.outbox.len(), 1);
        ui.status_reply(Some(json!({"ready": true, "job": null})), None);
        assert!(ui.train_ready());
        assert!(!ui.training_polling);
    }

    #[test]
    fn a_new_project_opens_on_its_queue() {
        let ui = page(vec![
            sample("a", "reviewed", false),
            sample("b", "queued", false),
        ]);
        assert_eq!(ui.filter, "queued");
        assert_eq!(ui.sample_id, "b");
        let ui = page(vec![sample("a", "reviewed", false)]);
        assert_eq!(ui.filter, "reviewed");
        let ui = page(vec![sample("a", "discarded", false)]);
        assert_eq!(ui.filter, "discarded");
    }

    #[test]
    fn approving_needs_a_box_unless_negative() {
        let mut ui = page(vec![
            sample("a", "queued", false),
            sample("n", "queued", true),
        ]);
        ui.review("reviewed");
        assert!(ui.error_text.starts_with("Draw a box"));
        assert!(ui.outbox.is_empty());
        ui.add_box((10.0, 10.0, 60.0, 40.0), (400.0, 300.0));
        assert_eq!(
            ui.boxes,
            [json!({"label": "door", "x": 20, "y": 20, "width": 100, "height": 60})]
        );
        assert_eq!(ui.selected_box, Some(0));
        ui.review("reviewed");
        assert_eq!(
            ui.outbox,
            [Out::Call(
                "detector_review_sample".into(),
                json!({"sampleId": "a", "review": "reviewed", "boxes": ui.boxes}),
            )]
        );
        assert_eq!(ui.undo.len(), 1);
        // The reply moves on to the next queued example.
        ui.reply(Some(Value::Null), None);
        assert_eq!(ui.sample_id, "n");
    }

    #[test]
    fn a_failed_review_drops_its_undo_entry() {
        let mut ui = page(vec![sample("a", "queued", true)]);
        ui.review("discarded");
        assert_eq!(ui.undo.len(), 1);
        ui.reply(None, Some("nope".into()));
        assert!(ui.undo.is_empty());
        assert_eq!(ui.error_text, "nope");
    }

    #[test]
    fn undo_and_redo_restore_and_reveal() {
        let mut ui = page(vec![
            sample("a", "queued", true),
            sample("b", "queued", true),
        ]);
        ui.review("discarded");
        ui.reply(Some(Value::Null), None);
        ui.outbox.clear();
        ui.undo_review();
        assert_eq!(
            ui.outbox,
            [Out::Call(
                "detector_review_sample".into(),
                json!({"sampleId": "a", "review": "queued", "boxes": []}),
            )]
        );
        ui.reply(Some(Value::Null), None);
        assert!(ui.undo.is_empty());
        assert_eq!(ui.redo.len(), 1);
        assert_eq!(ui.filter, "queued");
        // The next project reply shows the restored example.
        ui.sync(2);
        ui.reply(
            Some(json!({"path": "/p", "labels": ["door"], "samples": [sample("a", "queued", true), sample("b", "queued", true)]})),
            None,
        );
        assert_eq!(ui.sample_id, "a");
        assert!(ui.request.is_none());
        ui.redo_review();
        ui.reply(Some(Value::Null), None);
        assert_eq!(ui.undo.len(), 1);
        assert_eq!(ui.filter, "discarded");
    }

    #[test]
    fn review_order_puts_examples_or_negatives_first() {
        let mut ui = page(vec![
            sample("n1", "queued", true),
            sample("e1", "queued", false),
            sample("n2", "queued", true),
        ]);
        let ids = |ui: &Ui| {
            ui.shown()
                .iter()
                .map(|r| r["id"].as_str().unwrap().to_owned())
                .collect::<Vec<_>>()
        };
        assert_eq!(ids(&ui), ["n1", "e1", "n2"]);
        ui.set_review_order(1);
        assert_eq!(ids(&ui), ["e1", "n1", "n2"]);
        assert_eq!(ui.sample_id, "e1");
        ui.set_review_order(2);
        assert_eq!(ids(&ui), ["n1", "n2", "e1"]);
        ui.step(1);
        assert_eq!(ui.sample_id, "n2");
        ui.step(5);
        assert_eq!(ui.sample_id, "e1");
    }

    #[test]
    fn clicks_pick_the_topmost_box() {
        let mut ui = page(vec![sample("a", "queued", false)]);
        ui.add_box((0.0, 0.0, 100.0, 100.0), (400.0, 300.0));
        ui.add_box((50.0, 50.0, 150.0, 150.0), (400.0, 300.0));
        ui.pick_box((60.0, 60.0), (400.0, 300.0));
        assert_eq!(ui.selected_box, Some(1));
        ui.pick_box((10.0, 10.0), (400.0, 300.0));
        assert_eq!(ui.selected_box, Some(0));
        ui.remove_selected_box();
        assert_eq!(ui.boxes.len(), 1);
        ui.pick_box((390.0, 290.0), (400.0, 300.0));
        assert_eq!(ui.selected_box, None);
        // Too small to be a box.
        ui.add_box((5.0, 5.0, 5.0, 40.0), (400.0, 300.0));
        assert_eq!(ui.boxes.len(), 1);
    }

    #[test]
    fn annotations_preview_move_cancel_and_save_in_source_pixels() {
        let mut ui = page(vec![sample("a", "queued", false)]);
        let size = (400., 300.);
        ui.begin_drag(BoxAction::Draw, (20., 12.));
        ui.finish_drag((60., 32.), size);
        let original = ui.boxes.clone();
        ui.begin_drag(BoxAction::Move, (38., 22.));
        ui.drag.as_mut().unwrap().at = (50., 22.);
        assert!(!ui.can_approve(true));
        assert_eq!(ui.box_preview(size).unwrap()["x"], 64);
        assert_eq!(ui.boxes, original);
        ui.drag = None;
        ui.finish_drag((50., 22.), size);
        assert_eq!(ui.boxes, original);
        ui.begin_drag(BoxAction::Move, (38., 22.));
        ui.finish_drag((490., -80.), size);
        let expected = json!({"label":"door", "x":720, "y":0, "width":80, "height":40});
        assert_eq!(ui.boxes, [expected.clone()]);
        ui.step(1);
        ui.select_id("a");
        assert_eq!(ui.selected_box, Some(0));
        ui.review("reviewed");
        assert_eq!(
            ui.outbox,
            [Out::Call(
                "detector_review_sample".into(),
                json!({"sampleId":"a","review":"reviewed","boxes":[expected]})
            )]
        );
    }

    #[test]
    fn resizing_stops_at_the_picture_and_cannot_invert_an_annotation() {
        let mut ui = page(vec![
            sample("a", "queued", false),
            sample("b", "queued", false),
        ]);
        let size = (400., 300.);
        ui.add_box((10., 15., 90., 100.), size);
        ui.begin_drag(
            BoxAction::Resize {
                right: true,
                bottom: false,
            },
            (90., 15.),
        );
        ui.finish_drag((501., -40.), size);
        assert_eq!(
            ui.boxes,
            [json!({"label":"door","x":20,"y":0,"width":780,"height":200})]
        );
        ui.begin_drag(
            BoxAction::Resize {
                right: false,
                bottom: true,
            },
            (10., 100.),
        );
        ui.finish_drag((421., -10.), size);
        assert_eq!(
            ui.boxes,
            [json!({"label":"door","x":799,"y":0,"width":1,"height":1})]
        );
        ui.begin_drag(BoxAction::Move, (399., 0.));
        ui.step(1);
        ui.finish_drag((25., 30.), size);
        assert!(ui.drag.is_none() && ui.boxes.is_empty());
    }

    #[test]
    fn texts_read_as_in_qt() {
        let ui = page(vec![
            sample("a", "queued", false),
            sample("b", "queued", false),
        ]);
        assert!(
            ui.next_step_text()
                .starts_with("2 examples left to review.")
        );
        let row =
            json!({"title": "", "name": "proj", "samples": 3, "reviewed": 1, "path": "/f/x/proj"});
        assert_eq!(ui.project_title(&row), "proj");
        assert_eq!(ui.project_status(&row), "3 examples, 1 approved");
        assert_eq!(ui.project_where(&row), "/f/x/proj");
        assert_eq!(
            ui.project_where(&json!({"name": "proj", "path": "/f/proj"})),
            ""
        );
        assert_eq!(
            ui.window_label(&json!({"title": "Doc", "app": "Kate"})),
            "Doc - Kate"
        );
        assert_eq!(
            ui.window_label(&json!({"title": "", "app": ""})),
            "Untitled"
        );
        let report = json!({
            "hits": 3, "misses": 1, "false_detections": 0, "samples": [{}, {}],
            "recall": 0.75, "precision": null, "median_ms": 12.4, "slowest_ms": 20.6,
        });
        assert_eq!(
            ui.replay_summary(&report),
            "3 hits, 1 misses and 0 false detections on 2 test examples. Recall 75%, precision none. Median 12 ms, slowest 21 ms."
        );
        assert_eq!(format_bytes(1536.0), "1.5 KB");
        assert_eq!(format_bytes(200.0 * 1024.0 * 1024.0), "200 MB");
    }

    #[test]
    fn dialog_fields_validate_like_qt() {
        let mut ui = page(vec![]);
        ui.epochs = "0".into();
        assert!(!ui.epochs_valid());
        ui.epochs = "500".into();
        assert!(ui.epochs_valid());
        ui.min_score = "0.255".into();
        assert!(!ui.min_score_valid());
        ui.min_score = "1".into();
        assert!(ui.min_score_valid());
        ui.open_rename_label();
        assert_eq!(ui.label_from, "door");
        assert!(!ui.label_rename_valid());
        ui.label_text = "sign".into();
        assert!(!ui.label_rename_valid());
        ui.label_text = " gate ".into();
        assert!(ui.label_rename_valid());
        ui.labels_text = " exit sign, , door ".into();
        assert_eq!(ui.new_labels(), ["exit sign", "door"]);
    }

    #[test]
    fn region_drags_stay_inside_the_frame() {
        assert_eq!(
            region_drag((10.4, 20.6), (5.0, 50.2), (100.0, 40.0)),
            (5.0, 20.0, 6.0, 20.0)
        );
        assert_eq!(
            region_drag((90.0, 0.0), (500.0, 10.0), (100.0, 40.0)),
            (90.0, 0.0, 10.0, 10.0)
        );
    }

    #[test]
    fn the_training_dialog_follows_the_job() {
        let mut ui = page(vec![]);
        assert!(ui.awaiting_status());
        assert!(ui.train_working());
        ui.status_reply(
            Some(json!({"ready": false, "installed": false, "job": null})),
            None,
        );
        assert_eq!(ui.train_title(), "Set up detector training");
        ui.status_reply(
            Some(json!({"ready": true, "job": {"running": true, "project": "/p"}})),
            None,
        );
        assert!(ui.training_running());
        assert_eq!(ui.train_title(), "Detector training");
        ui.status_reply(
            Some(
                json!({"ready": true, "job": {"done": true, "model": "/m.onnx", "project": "/p"}}),
            ),
            None,
        );
        assert!(ui.train_finished());
        ui.configuring = true;
        assert_eq!(ui.train_title(), "Train a detector model");
        ui.start_training();
        assert_eq!(
            ui.outbox,
            [Out::Call(
                "detector_train_model".into(),
                json!({"base": "yolov8n.pt", "epochs": 50, "imageSize": 320}),
            )]
        );
    }
}
