//! The detector trainer's dialogs: capture region, rename and delete a
//! project, rename a label, new project, test a model and training.

use std::sync::Arc;

use blockstitch_gpui::list_scroll::ListScroll;
use blockstitch_gpui::progress::StitchProgress;
use blockstitch_gpui::{
    controls::{ControlEvent, EditAction},
    popups::{DialogEvent, StitchDialog},
};
use blockstitch_view::{
    measure::{NORMAL, TextMeasure},
    popups::Dialog as Spec,
};
use gpui::{
    AnyElement, Context, Entity, Focusable, FontWeight, Image, ImageFormat, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ObjectFit, PathPromptOptions, Render,
    StyledImage, Subscription, WeakEntity, Window, canvas, div, img, prelude::*, px,
};
use serde_json::{Value, json};

use crate::trainer::{BASES, Dialog, SIZES, Ui, region_drag};
use crate::widgets::{Widget, button};
use crate::{Shell, dialogs, frame};

/// The open StitchDialog and what it was made for.
pub struct OpenDialog {
    kind: std::mem::Discriminant<Dialog>,
    buttons: Vec<(String, bool)>,
    pub view: Entity<StitchDialog>,
    /// The decoded region preview, by its data URI's length.
    image: Option<(usize, Arc<Image>)>,
    _events: Subscription,
}

/// Draws the trainer dialog's content from the shell.
struct Body {
    shell: WeakEntity<Shell>,
}

impl Render for Body {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.shell
            .update(cx, |shell, cx| shell.trainer_dialog_body(window, cx))
            .unwrap_or_else(|_| div().into_any_element())
    }
}

/// Bytes of a `data:...;base64,` URI.
pub fn data_uri_bytes(uri: &str) -> Option<Vec<u8>> {
    let (_, data) = uri.split_once("base64,")?;
    let mut out = Vec::with_capacity(data.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0u32);
    for c in data.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' | b'-' => 62,
            b'/' | b'_' => 63,
            b'=' | b'\n' | b'\r' => continue,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

/// The training dialog's footer row: buttons 38 high, 10 under the body.
const TRAIN_FOOTER: f64 = 48.0;

impl Shell {
    fn wrapped_height(&self, text: &str, size: f64, width: f64) -> f64 {
        if text.is_empty() {
            return 0.0;
        }
        self.kit.measure.wrapped(text, size, NORMAL, width).1
    }

    pub(crate) fn button_width(&self, spec: crate::widgets::ButtonSpec) -> f64 {
        let b = blockstitch_view::controls::Button {
            text: spec.text,
            icon_name: spec.icon,
            enabled: true,
            ..Default::default()
        };
        self.kit
            .painter()
            .implicit_size(&blockstitch_view::controls::Control::Button(b))
            .0
    }

    /// Title, width, content height and footer buttons for `dialog`.
    fn trainer_dialog_spec(&self, ui: &Ui, dialog: &Dialog, window: (f64, f64)) -> Spec {
        let (ww, wh) = window;
        let app = |s| blockwork_client::i18n::translate(&ui.locale, "AppDialog", s).to_owned();
        let ok_cancel = |ok: String| vec![(ok, true), (app("Cancel"), false)];
        let (title, preferred, buttons) = match dialog {
            Dialog::Region { .. } => (
                ui.tr("Capture region"),
                688.0,
                ok_cancel(ui.tr("Use region")),
            ),
            Dialog::RenameProject(_) => (
                ui.tr("Rename detector project"),
                424.0,
                ok_cancel(ui.tr("Rename")),
            ),
            Dialog::RenameLabel => (ui.tr("Rename label"), 424.0, ok_cancel(ui.tr("Rename"))),
            Dialog::DeleteProject(_) => (
                ui.tr("Delete detector project?"),
                424.0,
                ok_cancel(ui.tr("Delete")),
            ),
            Dialog::Train => (ui.train_title(), 520.0, vec![]),
            Dialog::RemoveTraining => (
                ui.tr("Remove training files?"),
                444.0,
                vec![(ui.tr("Remove"), false), (app("Cancel"), false)],
            ),
            Dialog::NewProject => (
                ui.tr("New detector project"),
                424.0,
                ok_cancel(ui.tr("Create project")),
            ),
            Dialog::ModelTest => (ui.tr("Test a model"), 520.0, vec![(app("Close"), false)]),
        };
        let width = dialogs::width(preferred, ww);
        let inner = width - 44.0;
        let dim = |s: &'static str, size: f64| self.wrapped_height(&ui.tr(s), size, inner);
        let content_height = match dialog {
            Dialog::Region { .. } => {
                dim("Drag around the part of the window where the object appears.", 13.0)
                    + 10.0
                    + (wh - 180.0).clamp(80.0, 360.0)
            }
            Dialog::RenameProject(_) => {
                dim("Pick a short name so the project is easy to spot in the list.", 13.0) + 8.0 + 34.0
            }
            Dialog::RenameLabel => {
                dim("Boxes using this label change too. The project keeps its examples.", 13.0)
                    + 8.0
                    + 34.0
                    + 8.0
                    + 34.0
            }
            Dialog::DeleteProject(row) => self.wrapped_height(
                &ui.trf(
                    "Delete %1 and its examples? This cannot be undone, but other files in the folder stay.",
                    &[ui.project_title(row)],
                ),
                14.0,
                inner,
            ),
            Dialog::RemoveTraining => dim("This removes the Python packages Blockwork downloaded for training. You can set up training again when you need it.", 13.0),
            Dialog::NewProject => {
                let folder = self.new_project_folder_text(ui);
                let choose = self.button_width(button(ui.tr("Choose folder...")).icon("folder-open"));
                dim("What should the detector find? Name each kind of object, separated by commas.", 13.0)
                    + 8.0
                    + 34.0
                    + 8.0
                    + self.wrapped_height(&folder, 12.0, inner - choose - 5.0).max(38.0)
            }
            Dialog::ModelTest => {
                let mut parts = vec![
                    dim("Runs a model over the approved examples in the test split and counts what it finds, misses and gets wrong.", 13.0),
                    38.0,
                    38.0,
                ];
                if let Some(replay) = &ui.replay {
                    parts.push(self.wrapped_height(&ui.replay_summary(replay), 13.0, inner));
                    parts.push(38.0);
                    parts.push(38.0);
                }
                let message = if ui.error_text.is_empty() { &ui.notice } else { &ui.error_text };
                if !message.is_empty() {
                    parts.push(self.wrapped_height(message, 13.0, inner));
                }
                parts.iter().sum::<f64>() + 10.0 * (parts.len() - 1) as f64
            }
            Dialog::Train => {
                let body = self.train_body_height(ui, inner);
                body.min((wh - 146.0).max(120.0)) + TRAIN_FOOTER
            }
        };
        Spec {
            title,
            show_close: true,
            width,
            content_height,
            buttons,
        }
    }

    fn new_project_folder_text(&self, ui: &Ui) -> String {
        if ui.projects_folder.is_empty() {
            ui.tr("Saved in Blockwork’s detector projects folder.")
        } else {
            ui.trf("Saved in %1", &[ui.projects_folder.clone()])
        }
    }

    /// The training dialog's column, as tall as its visible parts.
    fn train_body_height(&self, ui: &Ui, inner: f64) -> f64 {
        let job = ui.job();
        let mut parts: Vec<f64> = vec![];
        let (working, ready, finished) =
            (ui.train_working(), ui.train_ready(), ui.train_finished());
        let error = self.train_error_text(ui);
        if !ui.train_busy() && !error.is_empty() {
            parts.push(self.wrapped_height(&error, 13.0, inner));
        }
        if !working && !ready && !finished {
            parts.push(
                self.wrapped_height(&ui.tr("Blockwork needs Python 3 to train detectors on this computer."), 13.0, inner)
                    + 8.0
                    + self.wrapped_height(&ui.tr("Setup downloads about 1 GB, including PyTorch and Ultralytics, into Blockwork’s own Python environment. The first run with each base model also downloads its weights."), 13.0, inner),
            );
        }
        if !working && ready && !finished {
            let row = |title: &'static str, detail: &'static str, control: f64| {
                let text = self.wrapped_height(&ui.tr(title), 13.0, inner)
                    + 3.0
                    + self.wrapped_height(&ui.tr(detail), 12.0, inner - 12.0 - control);
                text.max(34.0)
            };
            let note = if ui.count("reviewed") < 3 {
                "Approve at least three examples to start training."
            } else {
                "Blockwork installs the trained model and shows how it performed on held-out examples."
            };
            let rows = [
                32.0,
                1.0,
                row(
                    "Base model",
                    "YOLOv8 starts from pretrained weights and learns your project’s labels. Larger models can be more accurate and take longer to train and run.",
                    154.0,
                ),
                1.0,
                row(
                    "Epochs",
                    "One epoch is one pass through all training images. Start with 50. Too many passes can make the model worse on new images.",
                    90.0,
                ),
                1.0,
                row(
                    "Image size",
                    "Larger images preserve more detail for small objects and take longer to process.",
                    90.0,
                ),
                self.wrapped_height(&ui.tr(note), 12.0, inner),
            ];
            parts.push(rows.iter().sum::<f64>() + 10.0 * (rows.len() - 1) as f64);
        }
        if working {
            let message = if ui.train_busy() {
                job["message"].as_str().unwrap_or_default().to_owned()
            } else {
                ui.tr("Checking training status…")
            };
            let mut h = self.wrapped_height(&message, 13.0, inner).max(16.0) + 8.0 + 6.0;
            if let Some(detail) = job["detail"]
                .as_str()
                .filter(|d| ui.train_busy() && !d.is_empty())
            {
                h += 8.0 + self.wrapped_height(detail, 12.0, inner);
            }
            parts.push(h);
        }
        if (ui.train_busy() || ui.train_failed())
            && job["log"].as_array().is_some_and(|l| !l.is_empty())
        {
            parts.push(118.0);
        }
        if finished {
            let mut h =
                20.0 + 8.0 + self.wrapped_height(&self.train_installed_text(ui), 13.0, inner);
            if let Some(test) = job["test_error"].as_str().filter(|e| !e.is_empty()) {
                h += 8.0
                    + self.wrapped_height(
                        &ui.trf("The test couldn’t finish. %1", &[test.to_owned()]),
                        13.0,
                        inner,
                    );
            }
            if job["report"].is_object() {
                h += 8.0
                    + 1.0
                    + 8.0
                    + self.wrapped_height(&ui.replay_summary(&job["report"]), 13.0, inner);
            }
            parts.push(h + 8.0 + 38.0);
        }
        if ui.configuring
            && ui.same_project()
            && job["model"].as_str().is_some_and(|m| !m.is_empty())
            && !working
        {
            parts.push(32.0);
        }
        if ui.train_installed() && !working && !finished {
            parts.push(32.0);
        }
        if !ui.train_notice.is_empty() {
            parts.push(self.wrapped_height(&ui.train_notice, 12.0, inner));
        }
        parts.iter().sum::<f64>() + 12.0 * parts.len().saturating_sub(1) as f64
    }

    fn train_error_text(&self, ui: &Ui) -> String {
        if !ui.train_error.is_empty() {
            ui.train_error.clone()
        } else if ui.train_stopped() {
            ui.tr("Training stopped.")
        } else if ui.train_failed() {
            ui.job()["error"].as_str().unwrap_or_default().to_owned()
        } else {
            String::new()
        }
    }

    fn train_installed_text(&self, ui: &Ui) -> String {
        let job = ui.job();
        match job["installed_model"].as_str().filter(|n| !n.is_empty()) {
            Some(name) => ui.trf(
                "Choose %1 in the Observe window block’s model list.",
                &[name.to_owned()],
            ),
            None => ui.trf(
                "Blockwork couldn’t install the exported model. %1",
                &[job["completion_error"]
                    .as_str()
                    .unwrap_or_default()
                    .to_owned()],
            ),
        }
    }

    /// Opens, updates or closes the StitchDialog for the page's dialog.
    pub(crate) fn trainer_dialog(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let viewport = window.viewport_size();
        let size = (
            f64::from(f32::from(viewport.width)),
            f64::from(f32::from(viewport.height)),
        );
        let page = self.trainer.as_ref()?;
        let Some(dialog) = page.ui.dialog.clone() else {
            if let Some(page) = &mut self.trainer
                && page.dialog.take().is_some()
            {
                window.focus(&page.focus, cx);
            }
            return None;
        };
        let ui = page.ui.clone();
        let spec = self.trainer_dialog_spec(&ui, &dialog, size);
        let kind = std::mem::discriminant(&dialog);
        let fresh = page
            .dialog
            .as_ref()
            .is_none_or(|open| open.kind != kind || open.buttons != spec.buttons);
        if fresh {
            let same_kind = page.dialog.as_ref().is_some_and(|open| open.kind == kind);
            let shell = cx.entity().downgrade();
            let body = cx.new(|_| Body { shell });
            let kit = self.kit.clone();
            let buttons = spec.buttons.clone();
            // Removing files or a project paints its button in danger.
            let danger = matches!(dialog, Dialog::RemoveTraining | Dialog::DeleteProject(_));
            let view = cx.new(|cx| {
                let mut d = StitchDialog::new(kit, spec.clone(), body.into(), window, cx);
                d.set_button_danger(0, danger, cx);
                d
            });
            let events = cx.subscribe_in(
                &view,
                window,
                |shell, _, event: &DialogEvent, window, cx| match event {
                    DialogEvent::Button(i) => shell.trainer_dialog_button(*i, window, cx),
                    DialogEvent::Rejected => shell.trainer_close_dialog(cx),
                },
            );
            let page = self.trainer.as_mut()?;
            if !same_kind {
                page.dialog_widgets = crate::widgets::Widgets::new(self.kit.clone());
            }
            page.dialog = Some(OpenDialog {
                kind,
                buttons,
                view: view.clone(),
                image: None,
                _events: events,
            });
            // onOpened: the first field takes the keyboard (the label one selected).
            let focus = match dialog {
                Dialog::RenameProject(_) => Some(("d:rename", false)),
                Dialog::RenameLabel => Some(("d:label_field", true)),
                Dialog::NewProject => Some(("d:labels", false)),
                _ => None,
            };
            if let Some((key, select)) = focus.filter(|_| !same_kind) {
                let _ = self.trainer_dialog_body(window, cx);
                let field = self
                    .trainer
                    .as_ref()
                    .and_then(|p| p.dialog_widgets.control(key));
                if let Some(field) = field {
                    if select {
                        field.update(cx, |f, cx| f.edit(EditAction::SelectAll, cx));
                    }
                    let handle = field.read(cx).focus_handle(cx);
                    view.update(cx, |d, _| d.focus_on_open(handle));
                }
            }
        } else if let Some(open) = &page.dialog {
            let changed = {
                let d = &open.view.read(cx).spec;
                d.title != spec.title
                    || d.width != spec.width
                    || d.content_height != spec.content_height
            };
            if changed {
                open.view.update(cx, |d, cx| {
                    d.spec.title = spec.title.clone();
                    d.spec.width = spec.width;
                    d.spec.content_height = spec.content_height;
                    cx.notify();
                });
            }
        }
        let enabled = match &dialog {
            Dialog::Region { selection, .. } => selection.2 >= 1.0 && selection.3 >= 1.0,
            Dialog::RenameProject(_) => !ui.rename_text.trim().is_empty(),
            Dialog::RenameLabel => ui.label_rename_valid(),
            Dialog::NewProject => !ui.new_labels().is_empty(),
            _ => true,
        };
        // AppDialog keeps its dim inside the frame, clear of the shadow.
        let (dim_margin, dim_radius) = frame::dim_inset(window);
        let page = self.trainer.as_mut()?;
        let open = page.dialog.as_mut()?;
        open.view.update(cx, |d, cx| {
            d.dim_margin = dim_margin;
            d.dim_radius = dim_radius;
            d.set_button_enabled(0, enabled, cx);
        });
        if let Dialog::Region { preview, .. } = &dialog {
            let uri = preview["image"].as_str().unwrap_or_default();
            if open.image.as_ref().is_none_or(|(n, _)| *n != uri.len()) {
                open.image = data_uri_bytes(uri).map(|bytes| {
                    let format = if uri.starts_with("data:image/jpeg") {
                        ImageFormat::Jpeg
                    } else {
                        ImageFormat::Png
                    };
                    (uri.len(), Arc::new(Image::from_bytes(format, bytes)))
                });
            }
        }
        Some(open.view.clone().into_any_element())
    }

    fn trainer_close_dialog(&mut self, cx: &mut Context<Self>) {
        self.with_trainer(cx, |ui| {
            // The removal prompt sits over the training dialog.
            ui.dialog = if ui.dialog == Some(Dialog::RemoveTraining) {
                Some(Dialog::Train)
            } else {
                None
            };
        });
    }

    fn trainer_dialog_button(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let Some(page) = &self.trainer else {
            return;
        };
        let Some(dialog) = page.ui.dialog.clone() else {
            return;
        };
        if index != 0 || dialog == Dialog::ModelTest {
            return self.trainer_close_dialog(cx);
        }
        self.trainer_accept(dialog, window, cx);
    }

    fn trainer_accept(&mut self, dialog: Dialog, _: &mut Window, cx: &mut Context<Self>) {
        self.with_trainer(cx, |ui| match dialog {
            Dialog::Region {
                selection: (x, y, w, h),
                ..
            } => {
                if w >= 1.0 && h >= 1.0 {
                    ui.dialog = None;
                    ui.call(
                        "detector_set_capture_region",
                        json!({"region": {"x": x, "y": y, "width": w, "height": h}}),
                    );
                }
            }
            Dialog::RenameProject(row) => {
                let name = ui.rename_text.trim().to_owned();
                if !name.is_empty() {
                    ui.dialog = None;
                    ui.call(
                        "detector_rename_project",
                        json!({"path": row["path"], "name": name}),
                    );
                }
            }
            Dialog::RenameLabel => {
                if ui.label_rename_valid() {
                    ui.dialog = None;
                    let to = ui.label_text.trim().to_owned();
                    let from = ui.label_from.clone();
                    ui.call("detector_rename_label", json!({"from": from, "to": to}));
                }
            }
            Dialog::DeleteProject(row) => {
                ui.dialog = None;
                ui.call("detector_delete_project", json!({"path": row["path"]}));
            }
            Dialog::RemoveTraining => {
                ui.dialog = Some(Dialog::Train);
                ui.train_notice.clear();
                ui.call("detector_training_remove", json!({}));
            }
            Dialog::NewProject => {
                ui.open_folder(None, Some(ui.new_labels()));
            }
            Dialog::Train | Dialog::ModelTest => {}
        });
    }

    fn trainer_dialog_widget(
        &mut self,
        key: &str,
        widget: Widget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        match &mut self.trainer {
            Some(page) => {
                let name = match key {
                    "d:base" => Some("Base model"),
                    "d:epochs" => Some("Epochs"),
                    "d:size" => Some("Image size"),
                    "d:min_score" => Some("Minimum score"),
                    "d:model" => Some("Choose a model"),
                    _ => None,
                };
                if let Some(name) = name {
                    page.dialog_widgets.name(key, page.ui.tr(name));
                }
                page.dialog_widgets
                    .get(key, widget, Self::trainer_dialog_control, window, cx)
            }
            None => div().into_any_element(),
        }
    }

    fn trainer_dialog_control(
        &mut self,
        key: &str,
        event: &ControlEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(page) = &mut self.trainer else {
            return;
        };
        let ui = &mut page.ui;
        if let ControlEvent::Edited(text) = event {
            let text = text.clone();
            match key {
                "d:rename" => ui.rename_text = text,
                "d:label_field" => ui.label_text = text,
                "d:labels" => ui.labels_text = text,
                "d:min_score" => ui.min_score = text,
                "d:model_name" => ui.model_name = text,
                "d:epochs" => ui.epochs = text,
                _ => {}
            }
            cx.notify();
            return;
        }
        if *event == ControlEvent::Accepted {
            let accept = match key {
                "d:rename" => !ui.rename_text.trim().is_empty(),
                "d:label_field" => ui.label_rename_valid(),
                "d:labels" => !ui.new_labels().is_empty(),
                _ => false,
            };
            if accept && let Some(dialog) = ui.dialog.clone() {
                self.trainer_accept(dialog, window, cx);
            }
            return;
        }
        if let ControlEvent::Selected(i) = event {
            let i = *i;
            match key {
                "d:label_pick" => {
                    if let Some(label) = ui.labels().get(i).cloned() {
                        ui.label_from = label.clone();
                        ui.label_text = label;
                        page.dialog_widgets.reset("d:label_field");
                    }
                }
                "d:model" => {
                    if let Some(model) = ui.installed_models.as_ref().and_then(|m| m.get(i)) {
                        ui.choose_model(model.clone());
                    }
                }
                "d:base" => ui.base = i.min(BASES.len() - 1),
                "d:size" => ui.image_size = i.min(SIZES.len() - 1),
                _ => {}
            }
            cx.notify();
            return;
        }
        if *event != ControlEvent::Clicked {
            return;
        }
        match key {
            "d:choose_folder" => {
                let labels = ui.new_labels();
                self.trainer_pick_folder(Some(labels), cx);
            }
            "d:model_file" => {
                let picked = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: Some(ui.tr("Choose a detection model").into()),
                });
                cx.spawn(async move |shell, cx| {
                    if let Ok(Ok(Some(paths))) = picked.await
                        && let Some(path) = paths.into_iter().next()
                    {
                        let _ = shell.update(cx, |shell, cx| {
                            shell.with_trainer(cx, |ui| {
                                ui.choose_model(path.to_string_lossy().into_owned())
                            })
                        });
                    }
                })
                .detach();
            }
            _ => self.with_trainer(cx, |ui| match key {
                "d:run_test" => {
                    let score = ui.min_score.trim().parse::<f64>().unwrap_or(0.25);
                    let model = ui.model.clone();
                    ui.call(
                        "detector_replay",
                        json!({"model": model, "minScore": score}),
                    );
                }
                "d:install" => {
                    let name = ui.model_name.trim().to_owned();
                    ui.call("detector_install_model", json!({"name": name}));
                }
                "d:show_results" => {
                    ui.show_replay_examples();
                    ui.dialog = None;
                }
                "d:show_dataset" => {
                    if ui.request.is_none() {
                        ui.call("detector_show_dataset_folder", json!({}));
                    }
                }
                "d:test_again" => {
                    ui.choose_model(ui.job()["model"].as_str().unwrap_or_default().to_owned());
                    ui.open_model_test();
                }
                "d:review_examples" => {
                    ui.review_training_results();
                    ui.dialog = None;
                }
                "d:train_again" => ui.configuring = true,
                "d:last_result" => ui.configuring = false,
                "d:remove_training" => ui.dialog = Some(Dialog::RemoveTraining),
                "d:stop" => ui.call("detector_training_cancel", json!({})),
                "d:close" => {
                    if ui.train_finished() {
                        ui.configuring = true;
                    }
                    ui.dialog = None;
                }
                "d:setup" => {
                    ui.configuring = false;
                    ui.train_error.clear();
                    ui.call("detector_training_setup", json!({}));
                }
                "d:start" => ui.start_training(),
                _ => {}
            }),
        }
    }

    /// The open dialog's content.
    pub(crate) fn trainer_dialog_body(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(page) = &mut self.trainer else {
            return div().into_any_element();
        };
        let (Some(dialog), Some(open)) = (page.ui.dialog.clone(), &page.dialog) else {
            return div().into_any_element();
        };
        let width = f64::from(open.view.read(cx).spec.width) - 44.0;
        let content_height = open.view.read(cx).spec.content_height;
        let image = open.image.clone();
        page.dialog_widgets.begin();
        let ui = page.ui.clone();
        let kit = self.kit.clone();
        let dim = |text: String, size: f32| {
            div()
                .w_full()
                .text_size(px(size))
                .text_color(kit.c("textDim"))
                .child(text)
        };
        let body = div().w_full().flex().flex_col().text_color(kit.c("text"));
        let body = match dialog {
            Dialog::Region { preview, selection } => {
                let area = self.trainer.as_ref().unwrap().region.clone();
                let height = content_height - 10.0
                    - self.wrapped_height(
                        &ui.tr("Drag around the part of the window where the object appears."),
                        13.0,
                        width,
                    );
                body.gap(px(10.0))
                    .child(dim(ui.tr("Drag around the part of the window where the object appears."), 13.0))
                    .child(self.region_picker(&preview, selection, image, area, (width, height), cx))
            }
            Dialog::RenameProject(_) => {
                let field = self.trainer_dialog_widget(
                    "d:rename",
                    Widget::Field {
                        text: ui.rename_text.clone(),
                        placeholder: ui.tr("Exit signs"),
                        width,
                    },
                    window,
                    cx,
                );
                body.gap(px(8.0))
                    .child(dim(ui.tr("Pick a short name so the project is easy to spot in the list."), 13.0))
                    .child(field)
            }
            Dialog::RenameLabel => {
                let labels = ui.labels();
                let current = labels.iter().position(|l| *l == ui.label_from).unwrap_or(0);
                let picker = self.trainer_dialog_widget(
                    "d:label_pick",
                    Widget::Combo {
                        enabled: labels.len() > 1,
                        labels,
                        current,
                        width,
                    },
                    window,
                    cx,
                );
                let field = self.trainer_dialog_widget(
                    "d:label_field",
                    Widget::Field {
                        text: ui.label_text.clone(),
                        placeholder: ui.tr("Door"),
                        width,
                    },
                    window,
                    cx,
                );
                body.gap(px(8.0))
                    .child(dim(ui.tr("Boxes using this label change too. The project keeps its examples."), 13.0))
                    .child(picker)
                    .child(field)
            }
            Dialog::DeleteProject(row) => body.text_size(px(14.0)).child(ui.trf(
                "Delete %1 and its examples? This cannot be undone, but other files in the folder stay.",
                &[ui.project_title(&row)],
            )),
            Dialog::RemoveTraining => body.child(ui.tr("This removes the Python packages Blockwork downloaded for training. You can set up training again when you need it.")),
            Dialog::NewProject => {
                let field = self.trainer_dialog_widget(
                    "d:labels",
                    Widget::Field {
                        text: ui.labels_text.clone(),
                        placeholder: ui.tr("Exit sign, door"),
                        width,
                    },
                    window,
                    cx,
                );
                let choose = self.trainer_dialog_widget(
                    "d:choose_folder",
                    Widget::Button(
                        button(ui.tr("Choose folder..."))
                            .icon("folder-open")
                            .enabled(!ui.new_labels().is_empty()),
                    ),
                    window,
                    cx,
                );
                body.gap(px(8.0))
                    .child(dim(ui.tr("What should the detector find? Name each kind of object, separated by commas."), 13.0))
                    .child(field)
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(5.0))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .text_size(px(12.0))
                                    .text_color(kit.c("textDim"))
                                    .child(self.new_project_folder_text(&ui)),
                            )
                            .child(choose),
                    )
            }
            Dialog::ModelTest => self.model_test_body(&ui, body, width, window, cx),
            Dialog::Train => self.train_body(&ui, body, content_height, window, cx),
        };
        if let Some(page) = &mut self.trainer {
            page.dialog_widgets.end();
        }
        body.into_any_element()
    }

    fn region_picker(
        &self,
        preview: &Value,
        selection: (f64, f64, f64, f64),
        image: Option<(usize, Arc<Image>)>,
        area: std::rc::Rc<std::cell::Cell<Option<gpui::Bounds<gpui::Pixels>>>>,
        (width, height): (f64, f64),
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kit = &self.kit;
        let frame_size = (
            preview["width"].as_f64().unwrap_or(1.0).max(1.0),
            preview["height"].as_f64().unwrap_or(1.0).max(1.0),
        );
        // PreserveAspectFit inside the preview's box, centred.
        let scale = (width / frame_size.0).min(height / frame_size.1);
        let (pw, ph) = (frame_size.0 * scale, frame_size.1 * scale);
        let (left, top) = ((width - pw) / 2.0, (height - ph) / 2.0);
        let cell = area.clone();
        let to_frame = move |p: gpui::Point<gpui::Pixels>| {
            let b = cell.get().unwrap_or_default();
            (
                f64::from(p.x - b.origin.x) / scale,
                f64::from(p.y - b.origin.y) / scale,
            )
        };
        let mut picture = div()
            .absolute()
            .left(px(left as f32))
            .top(px(top as f32))
            .w(px(pw as f32))
            .h(px(ph as f32))
            .cursor(gpui::CursorStyle::Crosshair)
            .child(
                canvas(move |b, _, _| area.set(Some(b)), |_, _, _, _| {})
                    .absolute()
                    .size_full(),
            );
        if let Some((_, image)) = image {
            picture = picture.child(img(image).size_full().object_fit(ObjectFit::Fill));
        }
        if selection.2 >= 1.0 && selection.3 >= 1.0 {
            picture = picture.child(
                div()
                    .absolute()
                    .left(px((selection.0 * scale) as f32))
                    .top(px((selection.1 * scale) as f32))
                    .w(px((selection.2 * scale) as f32))
                    .h(px((selection.3 * scale) as f32))
                    .border_2()
                    .border_color(kit.c("accent")),
            );
        }
        let set = move |shell: &mut Shell, at: Option<(f64, f64)>, cx: &mut Context<Shell>| {
            let Some(page) = &mut shell.trainer else {
                return;
            };
            let start = page.region_start;
            if let Some(Dialog::Region { selection, .. }) = &mut page.ui.dialog {
                *selection = match (start, at) {
                    (Some(start), Some(at)) => region_drag(start, at, frame_size),
                    _ => (0.0, 0.0, 0.0, 0.0),
                };
            }
            cx.notify();
        };
        let (down, moved) = (to_frame.clone(), to_frame.clone());
        let picture = picture
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |shell, e: &MouseDownEvent, _, cx| {
                    if let Some(page) = &mut shell.trainer {
                        page.region_start = Some(down(e.position));
                    }
                    set(shell, None, cx);
                }),
            )
            .on_mouse_move(cx.listener(move |shell, e: &MouseMoveEvent, _, cx| {
                if e.pressed_button == Some(MouseButton::Left)
                    && shell
                        .trainer
                        .as_ref()
                        .is_some_and(|p| p.region_start.is_some())
                {
                    set(shell, Some(moved(e.position)), cx);
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |shell, e: &MouseUpEvent, _, cx| {
                    let at = to_frame(e.position);
                    let start = shell.trainer.as_ref().and_then(|p| p.region_start);
                    let moved = start.is_some_and(|s| {
                        ((at.0 - s.0) * scale).abs() >= 3.0 && ((at.1 - s.1) * scale).abs() >= 3.0
                    });
                    set(shell, moved.then_some(at), cx);
                    if let Some(page) = &mut shell.trainer {
                        page.region_start = None;
                    }
                }),
            );
        div()
            .relative()
            .w(px(width as f32))
            .h(px(height as f32))
            .child(picture)
            .into_any_element()
    }

    fn model_test_body(
        &mut self,
        ui: &Ui,
        body: gpui::Div,
        width: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let kit = self.kit.clone();
        let state = self.state_json.clone();
        let busy = state["detector_trainer"]["busy"] == true;
        let free = ui.request.is_none() && !busy;
        let models = ui.installed_models.clone().unwrap_or_default();
        let file = button(ui.tr("File...")).icon("folder-open");
        let file_width = self.button_width(file.clone());
        let shown_model = if ui.model.is_empty() {
            ui.tr("Choose a model")
        } else {
            ui.model
                .rsplit(['/', '\\'])
                .next()
                .unwrap_or_default()
                .to_owned()
        };
        let current = models.iter().position(|m| *m == ui.model);
        let picker = self.trainer_dialog_widget(
            "d:model",
            Widget::Choose {
                labels: models.clone(),
                current,
                placeholder: shown_model,
                enabled: free && !models.is_empty(),
                width: (width - file_width - 5.0).max(100.0),
            },
            window,
            cx,
        );
        let file = self.trainer_dialog_widget(
            "d:model_file",
            Widget::Button(file.enabled(free)),
            window,
            cx,
        );
        let score = self.trainer_dialog_widget(
            "d:min_score",
            Widget::Field {
                text: ui.min_score.clone(),
                placeholder: String::new(),
                width: 72.0,
            },
            window,
            cx,
        );
        let testing = busy && ui.request.as_deref() == Some("detector_replay");
        let run = self.trainer_dialog_widget(
            "d:run_test",
            Widget::Button(
                button(ui.tr(if testing { "Testing..." } else { "Run test" }))
                    .icon("play")
                    .primary(true)
                    .enabled(!ui.model.is_empty() && ui.min_score_valid() && free),
            ),
            window,
            cx,
        );
        let mut body = body
            .gap(px(10.0))
            .child(
                div()
                    .text_color(kit.c("textDim"))
                    .child(ui.tr("Runs a model over the approved examples in the test split and counts what it finds, misses and gets wrong.")),
            )
            .child(div().flex().items_center().gap(px(5.0)).child(picker).child(file))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .child(ui.tr("Minimum score"))
                    .child(score)
                    .child(div().flex_1())
                    .child(run),
            );
        if let Some(replay) = &ui.replay {
            let install = button(ui.tr("Install model")).icon("download");
            let install_width = self.button_width(install.clone());
            let name = self.trainer_dialog_widget(
                "d:model_name",
                Widget::Field {
                    text: ui.model_name.clone(),
                    placeholder: ui.tr("Model name"),
                    width: width - install_width - 5.0,
                },
                window,
                cx,
            );
            let install = self.trainer_dialog_widget(
                "d:install",
                Widget::Button(install.enabled(!ui.model_name.trim().is_empty() && free)),
                window,
                cx,
            );
            let show = self.trainer_dialog_widget(
                "d:show_results",
                Widget::Button(button(ui.tr("Show results on the examples")).icon("eye")),
                window,
                cx,
            );
            body = body
                .child(div().child(ui.replay_summary(replay)))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(5.0))
                        .child(name)
                        .child(install),
                )
                .child(div().flex().child(show));
        }
        let message = if ui.error_text.is_empty() {
            &ui.notice
        } else {
            &ui.error_text
        };
        if !message.is_empty() {
            body = body.child(
                div()
                    .text_color(kit.c(if ui.error_text.is_empty() {
                        "running"
                    } else {
                        "danger"
                    }))
                    .child(message.clone()),
            );
        }
        body
    }

    fn train_body(
        &mut self,
        ui: &Ui,
        body: gpui::Div,
        content_height: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let kit = self.kit.clone();
        let job = ui.job();
        let (working, ready, finished) =
            (ui.train_working(), ui.train_ready(), ui.train_finished());
        let polling = ui.request.is_some() || ui.training_polling;
        let mut column = div()
            .id("trainer-training")
            .w_full()
            .h(px((content_height - TRAIN_FOOTER) as f32))
            .list_scroll_y(window, cx)
            .flex()
            .flex_col()
            .gap(px(12.0));
        let error = self.train_error_text(ui);
        if !ui.train_busy() && !error.is_empty() {
            let tone = if ui.train_stopped() && ui.train_error.is_empty() {
                "textDim"
            } else {
                "danger"
            };
            column = column.child(div().text_color(kit.c(tone)).child(error));
        }
        if !working && !ready && !finished {
            column = column.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(ui.tr("Blockwork needs Python 3 to train detectors on this computer."))
                    .child(div().text_color(kit.c("textDim")).child(ui.tr("Setup downloads about 1 GB, including PyTorch and Ultralytics, into Blockwork’s own Python environment. The first run with each base model also downloads its weights."))),
            );
        }
        if !working && ready && !finished {
            let reviewed = ui.count("reviewed");
            let show = self.trainer_dialog_widget(
                "d:show_dataset",
                Widget::Button(
                    button(ui.tr("Show dataset folder"))
                        .icon("folder-open")
                        .flat()
                        .size(None, 32.0)
                        .enabled(!polling),
                ),
                window,
                cx,
            );
            let base = self.trainer_dialog_widget(
                "d:base",
                Widget::Combo {
                    labels: BASES.iter().map(|(l, _)| ui.tr(l)).collect(),
                    current: ui.base,
                    enabled: true,
                    width: 154.0,
                },
                window,
                cx,
            );
            let epochs = self.trainer_dialog_widget(
                "d:epochs",
                Widget::Field {
                    text: ui.epochs.clone(),
                    placeholder: String::new(),
                    width: 90.0,
                },
                window,
                cx,
            );
            let size = self.trainer_dialog_widget(
                "d:size",
                Widget::Combo {
                    labels: SIZES
                        .iter()
                        .map(|s| ui.trf("%1 px", &[s.to_string()]))
                        .collect(),
                    current: ui.image_size,
                    enabled: true,
                    width: 90.0,
                },
                window,
                cx,
            );
            let rule = || div().h(px(1.0)).w_full().bg(kit.c("borderSoft"));
            let row = |title: String, detail: String, control: AnyElement| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .child(title)
                            .child(
                                div()
                                    .text_size(px(12.0))
                                    .text_color(kit.c("textDim"))
                                    .child(detail),
                            ),
                    )
                    .child(control)
            };
            column = column.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(div().flex_1().child(if reviewed == 1 {
                                ui.tr("1 approved example")
                            } else {
                                ui.trf("%1 approved examples", &[reviewed.to_string()])
                            }))
                            .child(show),
                    )
                    .child(rule())
                    .child(row(ui.tr("Base model"), ui.tr("YOLOv8 starts from pretrained weights and learns your project’s labels. Larger models can be more accurate and take longer to train and run."), base))
                    .child(rule())
                    .child(row(ui.tr("Epochs"), ui.tr("One epoch is one pass through all training images. Start with 50. Too many passes can make the model worse on new images."), epochs))
                    .child(rule())
                    .child(row(ui.tr("Image size"), ui.tr("Larger images preserve more detail for small objects and take longer to process."), size))
                    .child(div().text_size(px(12.0)).text_color(kit.c("textDim")).child(ui.tr(if reviewed < 3 {
                        "Approve at least three examples to start training."
                    } else {
                        "Blockwork installs the trained model and shows how it performed on held-out examples."
                    }))),
            );
        }
        if working {
            let message = if ui.train_busy() {
                job["message"].as_str().unwrap_or_default().to_owned()
            } else {
                ui.tr("Checking training status…")
            };
            let progress = job["progress"].as_f64().filter(|p| *p >= 0.0);
            let viewport = window.viewport_size();
            let width = dialogs::width(520.0, f64::from(f32::from(viewport.width))) - 44.0;
            let scale = self.state_json["animation_speed"].as_f64().unwrap_or(1.0);
            let kit_now = kit.clone();
            let bar = self.trainer.as_mut().map(|page| {
                let bar = page.progress.get_or_insert_with(|| {
                    cx.new(|_| StitchProgress::new(kit_now, progress, width))
                });
                bar.update(cx, |bar, cx| {
                    bar.size = (width, 6.0);
                    bar.duration_scale = scale;
                    bar.set_value(progress, cx);
                });
                bar.clone()
            });
            let detail = job["detail"]
                .as_str()
                .filter(|_| ui.train_busy())
                .unwrap_or_default();
            column = column.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(message)
                    .children(bar)
                    .when(!detail.is_empty(), |d| {
                        d.child(
                            div()
                                .text_size(px(12.0))
                                .text_color(kit.c("textDim"))
                                .child(detail.to_owned()),
                        )
                    }),
            );
        }
        if !working && let Some(page) = self.trainer.as_mut() {
            page.progress = None;
        }
        let log: Vec<String> = job["log"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|l| l.as_str().map(str::to_owned))
            .collect();
        if (ui.train_busy() || ui.train_failed()) && !log.is_empty() {
            column = column.child(
                div()
                    .id("trainer-training-log")
                    .tracked_list_scroll(
                        window,
                        cx,
                        1.,
                        Some(self.trainer.as_ref().unwrap().log_scroll.clone()),
                    )
                    .h(px(118.0))
                    .flex_none()
                    .p(px(6.0))
                    .rounded(px(6.0))
                    .bg(kit.c("field"))
                    .border_1()
                    .border_color(kit.c("borderSoft"))
                    .font_family(blockstitch_gpui::label::mono_family())
                    .text_size(px(11.0))
                    .children(log.into_iter().map(|line| div().child(line))),
            );
        }
        if finished {
            let installed = job["installed_model"]
                .as_str()
                .unwrap_or_default()
                .to_owned();
            let test = self.trainer_dialog_widget(
                "d:test_again",
                Widget::Button(button(ui.tr("Test again"))),
                window,
                cx,
            );
            let mut buttons = div().flex().flex_wrap().gap(px(8.0)).child(test);
            let report = &job["report"];
            if report.is_object() {
                buttons = buttons.child(self.trainer_dialog_widget(
                    "d:review_examples",
                    Widget::Button(button(ui.tr("Review test examples"))),
                    window,
                    cx,
                ));
            }
            if ready {
                buttons = buttons.child(self.trainer_dialog_widget(
                    "d:train_again",
                    Widget::Button(button(ui.tr("Train another")).flat()),
                    window,
                    cx,
                ));
            }
            let mut result = div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(8.0))
                        .when(!installed.is_empty(), |d| {
                            d.child(frame::icon(&kit, "check", 16.0, "running"))
                        })
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(if installed.is_empty() {
                                    ui.tr("Model exported")
                                } else {
                                    ui.trf("Installed %1", &[installed.clone()])
                                }),
                        ),
                )
                .child(
                    div()
                        .text_color(kit.c("textDim"))
                        .child(self.train_installed_text(ui)),
                );
            if let Some(error) = job["test_error"].as_str().filter(|e| !e.is_empty()) {
                result = result.child(
                    div()
                        .text_color(kit.c("textDim"))
                        .child(ui.trf("The test couldn’t finish. %1", &[error.to_owned()])),
                );
            }
            if report.is_object() {
                result = result
                    .child(div().h(px(1.0)).w_full().bg(kit.c("borderSoft")))
                    .child(div().child(ui.replay_summary(report)));
            }
            column = column.child(result.child(buttons));
        }
        if ui.configuring
            && ui.same_project()
            && job["model"].as_str().is_some_and(|m| !m.is_empty())
            && !working
        {
            column = column.child(
                div().flex().child(
                    self.trainer_dialog_widget(
                        "d:last_result",
                        Widget::Button(
                            button(ui.tr("Last training result"))
                                .flat()
                                .size(None, 32.0),
                        ),
                        window,
                        cx,
                    ),
                ),
            );
        }
        if ui.train_installed() && !working && !finished {
            column = column.child(
                div().flex().child(
                    self.trainer_dialog_widget(
                        "d:remove_training",
                        Widget::Button(
                            button(ui.tr("Remove training files…"))
                                .flat()
                                .size(None, 32.0)
                                .enabled(!polling),
                        ),
                        window,
                        cx,
                    ),
                ),
            );
        }
        if !ui.train_notice.is_empty() {
            column = column.child(
                div()
                    .text_size(px(12.0))
                    .text_color(kit.c("textDim"))
                    .child(ui.train_notice.clone()),
            );
        }

        // The footer: Stop, Close or Done, then set up or start.
        let mut footer = div()
            .h(px(TRAIN_FOOTER as f32))
            .pt(px(10.0))
            .flex()
            .justify_end()
            .gap(px(8.0));
        if ui.train_busy() && job["stage"] != "install" {
            footer = footer.child(
                self.trainer_dialog_widget(
                    "d:stop",
                    Widget::Button(
                        button(ui.tr("Stop"))
                            .danger()
                            .enabled(ui.request.is_none() && job["cancelled"] != true),
                    ),
                    window,
                    cx,
                ),
            );
        }
        footer = footer.child(
            self.trainer_dialog_widget(
                "d:close",
                Widget::Button(
                    button(ui.tr(if finished {
                        "Done"
                    } else if ui.train_busy() {
                        "Run in background"
                    } else {
                        "Close"
                    }))
                    .primary(finished),
                ),
                window,
                cx,
            ),
        );
        if !ready && !working && !finished {
            footer = footer.child(
                self.trainer_dialog_widget(
                    "d:setup",
                    Widget::Button(
                        button(ui.tr("Set up training"))
                            .primary(true)
                            .enabled(!polling),
                    ),
                    window,
                    cx,
                ),
            );
        }
        if ready && !working && !finished {
            footer = footer.child(
                self.trainer_dialog_widget(
                    "d:start",
                    Widget::Button(
                        button(ui.tr("Start training"))
                            .primary(true)
                            .enabled(ui.count("reviewed") >= 3 && ui.epochs_valid() && !polling),
                    ),
                    window,
                    cx,
                ),
            );
        }
        body.child(column).child(footer)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_uris_decode() {
        assert_eq!(
            data_uri_bytes("data:image/png;base64,aGVsbG8=").unwrap(),
            b"hello"
        );
        assert_eq!(
            data_uri_bytes("data:image/png;base64,AAEC").unwrap(),
            [0, 1, 2]
        );
        assert!(data_uri_bytes("plain").is_none());
    }
}
