//! DetectorTrainerPage.qml drawn in GPUI: the project list, the capture
//! sidebar, the review queue and the picture with its boxes.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    path::PathBuf,
    rc::Rc,
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};

use blockstitch_gpui::controls::ControlEvent;
use blockstitch_gpui::label::{Elide, StitchLabel};
use blockstitch_gpui::list_scroll::ListScroll;
use blockstitch_view::popups::MenuItem;
use gpui::{
    AnyElement, Bounds, Context, CursorStyle, FocusHandle, FontWeight, KeyDownEvent, MouseButton,
    MouseDownEvent, MouseMoveEvent, MouseUpEvent, ObjectFit, Pixels, StyledImage, Task, Window,
    canvas, div, img, point, prelude::*, px,
};
use serde_json::{Value, json};

use crate::Shell;
use crate::trainer::{BoxAction, Dialog, Out, Ui};
use crate::trainer_dialogs::OpenDialog;
use crate::widgets::{Widget, Widgets, button};

/// Main.qml shows the trainer for `page == "DetectorTrainer"`.
pub fn open(state: &Value) -> bool {
    state["page"] == "DetectorTrainer" && state["onboarding_done"] != false
}

/// What the page keeps while it shows; dropped when it closes, as Qt's Loader does.
pub struct Page {
    pub ui: Ui,
    pub widgets: Widgets,
    pub dialog_widgets: Widgets,
    pub dialog: Option<OpenDialog>,
    pub focus: FocusHandle,
    examples_scroll: gpui::ScrollHandle,
    last_selection: String,
    pub log_scroll: gpui::ScrollHandle,
    /// Where the picture's box was painted.
    picture: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Where the region preview was painted, and where its drag began.
    pub region: Rc<Cell<Option<Bounds<Pixels>>>>,
    pub region_start: Option<(f64, f64)>,
    /// Row menu buttons, by project path.
    row_anchors: Rc<RefCell<HashMap<String, Bounds<Pixels>>>>,
    /// A dialog `BLOCKWORK_GPUI_OPEN` asks for once the project loads.
    pending_dialog: Option<String>,
    /// The training dialog's progress bar.
    pub progress: Option<gpui::Entity<blockstitch_gpui::progress::StitchProgress>>,
    _poll: Task<()>,
}

/// `BLOCKWORK_GPUI_OPEN=trainer_dialog:<name>` opens its dialog once per run.
static STARTUP_DIALOG_USED: AtomicBool = AtomicBool::new(false);

/// The picture's painted box inside a `(w, h)` area within a 1 px border:
/// PreserveAspectFit 2 px in from the outer edge, centred.
pub fn fit(area: (f64, f64), image: (f64, f64)) -> (f64, f64, f64, f64) {
    let (aw, ah) = ((area.0 - 2.0).max(0.0), (area.1 - 2.0).max(0.0));
    if image.0 <= 0.0 || image.1 <= 0.0 {
        return (1.0, 1.0, 0.0, 0.0);
    }
    let scale = (aw / image.0).min(ah / image.1);
    let (w, h) = (image.0 * scale, image.1 * scale);
    (1.0 + (aw - w) / 2.0, 1.0 + (ah - h) / 2.0, w, h)
}

fn sample_image(row: &Value) -> gpui::Resource {
    PathBuf::from(row["image_path"].as_str().unwrap_or_default()).into()
}

fn f(v: &Value, k: &str) -> f64 {
    v[k].as_f64().unwrap_or(0.0)
}

impl Shell {
    /// Creates or drops the page's state as the trainer opens and closes.
    pub(crate) fn sync_trainer(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !open(&self.state_json) {
            self.trainer = None;
            return;
        }
        if self.trainer.is_none() {
            let poll = cx.spawn(async move |shell, cx| {
                loop {
                    cx.background_executor()
                        .timer(Duration::from_millis(350))
                        .await;
                    let alive = shell.update(cx, |shell, cx| {
                        if let Some(page) = &mut shell.trainer
                            && page.ui.wants_poll()
                        {
                            page.ui.poll_training();
                            shell.trainer_flush(cx);
                        }
                    });
                    if alive.is_err() {
                        break;
                    }
                }
            });
            let pending_dialog = std::env::var("BLOCKWORK_GPUI_OPEN")
                .ok()
                .and_then(|v| v.strip_prefix("trainer_dialog:").map(str::to_owned))
                .filter(|_| !STARTUP_DIALOG_USED.swap(true, Ordering::Relaxed));
            let focus = cx.focus_handle();
            window.focus(&focus, cx);
            self.trainer = Some(Page {
                ui: Ui::new(self.locale()),
                widgets: Widgets::new(self.kit.clone()),
                dialog_widgets: Widgets::new(self.kit.clone()),
                dialog: None,
                focus,
                examples_scroll: gpui::ScrollHandle::new(),
                last_selection: String::new(),
                log_scroll: gpui::ScrollHandle::new(),
                picture: Rc::default(),
                region: Rc::default(),
                region_start: None,
                row_anchors: Rc::default(),
                pending_dialog,
                progress: None,
                _poll: poll,
            });
        }
        let locale = self.locale().to_owned();
        let revision = self.state_json["detector_trainer"]["revision"]
            .as_u64()
            .unwrap_or(0);
        let page = self.trainer.as_mut().unwrap();
        if page.widgets.kit.dark != self.kit.dark {
            page.widgets = Widgets::new(self.kit.clone());
            page.dialog_widgets = Widgets::new(self.kit.clone());
            page.dialog = None;
        }
        page.ui.locale = locale;
        page.ui.sync(revision);
        if let Some(name) = page.pending_dialog.clone()
            && page.ui.request.is_none()
            && (name == "new_project" || page.ui.project.is_some())
        {
            page.pending_dialog = None;
            match name.as_str() {
                "new_project" => page.ui.dialog = Some(Dialog::NewProject),
                "train" => page.ui.open_training(),
                "model_test" => page.ui.open_model_test(),
                "rename_label" => page.ui.open_rename_label(),
                "remove_training" => page.ui.dialog = Some(Dialog::RemoveTraining),
                _ => {}
            }
        }
        self.trainer_flush(cx);
    }

    /// Sends what the page queued.
    pub(crate) fn trainer_flush(&mut self, cx: &mut Context<Self>) {
        let Some(page) = &mut self.trainer else {
            return;
        };
        let out = std::mem::take(&mut page.ui.outbox);
        for item in out {
            match item {
                Out::Call(command, args) => {
                    let key = self.send(&command, args, None, cx);
                    if let Some(page) = &mut self.trainer {
                        page.ui.request_key = key;
                    }
                }
                Out::Status => {
                    let key = self.send("detector_training_status", json!({}), None, cx);
                    if let Some(page) = &mut self.trainer {
                        page.ui.status_key = key;
                    }
                }
            }
        }
    }

    /// Takes a daemon reply the page waits for; false when it isn't one.
    pub(crate) fn trainer_reply(
        &mut self,
        key: &str,
        data: Option<Value>,
        error: Option<String>,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(page) = &mut self.trainer else {
            return false;
        };
        if !page.ui.status_key.is_empty() && page.ui.status_key == key {
            page.ui.status_key.clear();
            if let Some(status) = &data
                && status["job"]["running"] == true
                && status["job"]["log"] != page.ui.job()["log"]
            {
                page.log_scroll.scroll_to_bottom();
            }
            page.ui.status_reply(data, error);
        } else if page.ui.request.is_some() && page.ui.request_key == key {
            let region = page.ui.request.as_deref() == Some("detector_preview_window");
            page.ui.reply(data, error);
            if region {
                page.region_start = None;
                page.region.set(None);
            }
        } else {
            return false;
        }
        self.trainer_flush(cx);
        cx.notify();
        true
    }

    /// Runs `f` on the page's state, then sends what it queued.
    pub(crate) fn with_trainer(&mut self, cx: &mut Context<Self>, f: impl FnOnce(&mut Ui)) {
        if let Some(page) = &mut self.trainer {
            f(&mut page.ui);
            self.trainer_flush(cx);
            cx.notify();
        }
    }

    fn trainer_widget(
        &mut self,
        key: &str,
        widget: Widget,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // DetectorTrainerPage's tooltips on its icon buttons.
        let tip = match key {
            "refresh" => Some("Refresh windows"),
            "undo" => Some("Undo the last review"),
            "redo" => Some("Redo the last review"),
            "clear_region" => Some("Capture the whole window"),
            "open_folder" => Some("Open the projects folder"),
            _ if key.starts_with("shortcut:") => Some("Change shortcut"),
            _ => None,
        };
        let name = match key {
            "menu" => Some("Project"),
            "open_folder" => Some("Open projects folder"),
            "order" => Some("Review order"),
            "window" => Some("Choose a window"),
            "undo" => Some("Undo review"),
            "redo" => Some("Redo review"),
            "prev" => Some("Previous"),
            "next" => Some("Next"),
            _ if key.starts_with("row_menu:") => Some("Project actions"),
            _ => None,
        };
        match &mut self.trainer {
            Some(page) => {
                if let Some(name) = name {
                    page.widgets.name(key, page.ui.tr(name));
                }
                if let Some(tip) = tip {
                    let tip = page.ui.tr(tip);
                    page.widgets.tip(key, tip);
                }
                page.widgets
                    .get(key, widget, Self::trainer_control, window, cx)
            }
            None => div().into_any_element(),
        }
    }

    fn trainer_control(
        &mut self,
        key: &str,
        event: &ControlEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(page) = &self.trainer else {
            return;
        };
        let state = self.state_json.clone();
        let window_id = |ui: &Ui| {
            ui.window_index
                .and_then(|i| ui.windows.get(i))
                .map(|w| w["id"].clone())
        };
        if let ControlEvent::Selected(i) = event {
            let i = *i;
            match key {
                "window" => self.with_trainer(cx, |ui| ui.window_index = Some(i)),
                "order" => self.with_trainer(cx, |ui| ui.set_review_order(i)),
                _ => {}
            }
            return;
        }
        if *event != ControlEvent::Clicked {
            return;
        }
        // The clicked control may disappear as soon as the daemon replies.
        window.focus(&page.focus, cx);
        if let Some(i) = key.strip_prefix("row_open:") {
            let row = page
                .ui
                .project_entries
                .get(i.parse().unwrap_or(usize::MAX))
                .cloned();
            if let Some(row) = row {
                self.with_trainer(cx, |ui| ui.open_project(&row));
            }
            return;
        }
        if let Some(i) = key.strip_prefix("row_menu:") {
            let row = page
                .ui
                .project_entries
                .get(i.parse().unwrap_or(usize::MAX))
                .cloned();
            if let Some(row) = row {
                return self.trainer_row_menu(row, window, cx);
            }
            return;
        }
        if let Some(i) = key.strip_prefix("label:") {
            let i = i.parse().unwrap_or(0);
            return self.with_trainer(cx, |ui| ui.label_index = i);
        }
        if let Some(action) = key.strip_prefix("shortcut:") {
            let action = action.to_owned();
            return self.request(
                "start_combo_capture",
                json!({"action": {"type": action}}),
                cx,
            );
        }
        match key {
            "back" => self.request("close_detector_trainer", json!({}), cx),
            "test" => self.with_trainer(cx, Ui::open_model_test),
            "export" | "export2" => {
                self.with_trainer(cx, |ui| ui.call("detector_export_dataset", json!({})))
            }
            "menu" => self.trainer_project_menu(window, cx),
            "open_project" => self.trainer_pick_folder(None, cx),
            "new_project" => self.with_trainer(cx, |ui| {
                ui.labels_text.clear();
                ui.dialog = Some(Dialog::NewProject);
            }),
            "open_folder" => self.with_trainer(cx, Ui::open_projects_folder),
            "review" => self.with_trainer(cx, |ui| {
                ui.show_filter("queued");
                ui.select_first();
            }),
            "train" => self.with_trainer(cx, Ui::open_training),
            "refresh" => self.with_trainer(cx, |ui| ui.call("detector_windows", json!({}))),
            "pick_region" => self.with_trainer(cx, |ui| {
                if let Some(id) = window_id(ui) {
                    ui.call("detector_preview_window", json!({"windowId": id}));
                }
            }),
            "clear_region" => self.with_trainer(cx, |ui| {
                ui.call("detector_set_capture_region", json!({"region": null}))
            }),
            "arm" => {
                if !state["detector_trainer"]["armed"].is_null() {
                    self.request("detector_disarm", json!({}), cx);
                } else {
                    self.with_trainer(cx, |ui| {
                        if let Some(id) = window_id(ui) {
                            ui.call("detector_arm", json!({"windowId": id}));
                        }
                    });
                }
            }
            "undo" => self.with_trainer(cx, Ui::undo_review),
            "redo" => self.with_trainer(cx, Ui::redo_review),
            "prev" => self.with_trainer(cx, |ui| ui.step(-1)),
            "next" => self.with_trainer(cx, |ui| ui.step(1)),
            "remove_box" => self.with_trainer(cx, Ui::remove_selected_box),
            "discard" => self.with_trainer(cx, |ui| ui.review("discarded")),
            "approve" => self.with_trainer(cx, |ui| ui.review("reviewed")),
            _ => {}
        }
    }

    /// The folder picker: opens a project, or creates one with `labels`.
    pub(crate) fn trainer_pick_folder(
        &mut self,
        labels: Option<Vec<String>>,
        cx: &mut Context<Self>,
    ) {
        let ui = self.trainer.as_ref().map(|p| &p.ui);
        let prompt = ui.map(|ui| {
            ui.tr(if labels.is_some() {
                "Choose where to create the detector project"
            } else {
                "Open detector project folder"
            })
        });
        let picked = cx.prompt_for_paths(gpui::PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: prompt.map(Into::into),
        });
        cx.spawn(async move |shell, cx| {
            if let Ok(Ok(Some(paths))) = picked.await
                && let Some(path) = paths.into_iter().next()
            {
                let _ = shell.update(cx, |shell, cx| {
                    shell.with_trainer(cx, |ui| {
                        ui.open_folder(Some(&path.to_string_lossy()), labels);
                    });
                });
            }
        })
        .detach();
    }

    fn trainer_project_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(page) = &self.trainer else {
            return;
        };
        if self.just_closed() {
            return;
        }
        let ui = &page.ui;
        let row = |action: &str, icon: &str, text: &'static str| {
            (
                format!("trainer:{action}"),
                MenuItem {
                    text: ui.tr(text),
                    icon_name: icon.into(),
                    ..Default::default()
                },
            )
        };
        let rows = vec![
            row("close_project", "layout-grid", "All projects"),
            row("projects_folder", "folder", "Show projects folder"),
            row("rename_label", "tag", "Rename label..."),
            (String::new(), MenuItem::separator()),
            row("new_project", "plus", "New project..."),
            row("open_project", "folder-open", "Open project..."),
        ];
        let at = self.below("trainer-menu");
        self.open_menu(at, rows, blockstitch_view::popups::MENU_WIDTH, window, cx);
        if let Some(menu) = &self.menu {
            menu.view.update(cx, |menu, _| menu.width = 200.0);
        }
    }

    fn trainer_row_menu(&mut self, row: Value, window: &mut Window, cx: &mut Context<Self>) {
        if self.just_closed() {
            return;
        }
        let Some(page) = &mut self.trainer else {
            return;
        };
        let at = page
            .row_anchors
            .borrow()
            .get(row["path"].as_str().unwrap_or_default())
            .map(|b| point(b.origin.x, b.origin.y + b.size.height + px(4.0)))
            .unwrap_or_default();
        page.ui.menu_target = Some(row);
        let ui = &page.ui;
        let item = |action: &str, icon: &str, text: &'static str| {
            (
                format!("trainer:{action}"),
                MenuItem {
                    text: ui.tr(text),
                    icon_name: icon.into(),
                    ..Default::default()
                },
            )
        };
        let rows = vec![
            item("rename_project", "pencil", "Rename..."),
            item("reveal_project", "folder", "Open file location"),
            (String::new(), MenuItem::separator()),
            item("delete_project", "trash", "Delete..."),
        ];
        self.open_menu(at, rows, blockstitch_view::popups::MENU_WIDTH, window, cx);
    }

    /// A trainer menu row's action.
    pub(crate) fn trainer_menu(
        &mut self,
        action: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(page) = &self.trainer else { return };
        window.focus(&page.focus, cx);
        match action {
            "open_project" => self.trainer_pick_folder(None, cx),
            _ => self.with_trainer(cx, |ui| match action {
                "close_project" => ui.call("detector_close_project", json!({})),
                "projects_folder" => ui.open_projects_folder(),
                "rename_label" => ui.open_rename_label(),
                "new_project" => {
                    ui.labels_text.clear();
                    ui.dialog = Some(Dialog::NewProject);
                }
                "rename_project" => {
                    if let Some(row) = ui.menu_target.clone() {
                        ui.rename_text = ui.project_title(&row);
                        ui.dialog = Some(Dialog::RenameProject(row));
                    }
                }
                "reveal_project" => {
                    if let Some(row) = ui.menu_target.clone() {
                        ui.call("detector_show_project_folder", json!({"path": row["path"]}));
                    }
                }
                "delete_project" => {
                    if let Some(row) = ui.menu_target.clone() {
                        ui.dialog = Some(Dialog::DeleteProject(row));
                    }
                }
                _ => {}
            }),
        }
    }

    /// The review keys, off while a dialog is open or a field has the keyboard.
    fn trainer_key(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if !self.state_json["combo_capture"].is_null() {
            return;
        }
        let Some(page) = &self.trainer else {
            return;
        };
        if page.ui.dialog.is_some()
            || self.dialog.is_some()
            || self.menu.is_some()
            || !page.focus.contains_focused(window, cx)
        {
            return;
        }
        let ks = &event.keystroke;
        let m = ks.modifiers;
        let control = m.control || m.platform;
        let ui = &page.ui;
        let sample = ui.sample();
        let plain = !m.modified();
        let handled = match ks.key.as_str() {
            "escape" if plain && (ui.drag.is_some() || ui.selected_box.is_some()) => {
                self.with_trainer(cx, |ui| {
                    if ui.drag.take().is_none() {
                        ui.selected_box = None;
                    }
                });
                true
            }
            _ if ui.drag.is_some() => false,
            "z" if control && !m.shift && ui.can_undo() => {
                self.with_trainer(cx, Ui::undo_review);
                true
            }
            "z" if control && m.shift && ui.can_redo() => {
                self.with_trainer(cx, Ui::redo_review);
                true
            }
            "y" if control && ui.can_redo() => {
                self.with_trainer(cx, Ui::redo_review);
                true
            }
            _ if !plain || sample.is_none() => false,
            "enter" | "a"
                if ui.can_approve(sample.is_some_and(|row| {
                    matches!(
                        window.get_asset::<gpui::ImgResourceLoader>(&sample_image(row), cx),
                        Some(Ok(_))
                    )
                })) =>
            {
                self.with_trainer(cx, |ui| ui.review("reviewed"));
                true
            }
            "x" | "delete" if ui.request.is_none() => {
                self.with_trainer(cx, |ui| ui.review("discarded"));
                true
            }
            "backspace" if ui.request.as_deref() != Some("detector_review_sample") => {
                self.with_trainer(cx, Ui::remove_selected_box);
                true
            }
            "right" | "d" => {
                self.with_trainer(cx, |ui| ui.step(1));
                true
            }
            "left" | "s" => {
                self.with_trainer(cx, |ui| ui.step(-1));
                true
            }
            digit => match digit.parse::<usize>() {
                Ok(n @ 1..=9) if n <= ui.labels().len() => {
                    self.with_trainer(cx, |ui| ui.label_index = n - 1);
                    true
                }
                _ => false,
            },
        };
        if handled {
            cx.stop_propagation();
        }
    }

    pub(crate) fn trainer_page(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let kit = self.kit.clone();
        let Some(page) = &mut self.trainer else {
            return div();
        };
        if !window.is_window_active() {
            page.ui.drag = None;
        }
        page.widgets.begin();
        let ui = page.ui.clone();
        let focus = page.focus.clone();
        let state = self.state_json.clone();
        let armed = !state["detector_trainer"]["armed"].is_null();
        let busy = state["detector_trainer"]["busy"] == true;
        let has_project = ui.project.is_some();

        let mut controls = vec![];
        let back = self.trainer_widget(
            "back",
            Widget::Button(button(ui.tr("Back")).icon("arrow-left")),
            window,
            cx,
        );
        controls.push(back);
        controls.push(
            div()
                .text_size(px(17.0))
                .font_weight(FontWeight::BOLD)
                .child(ui.tr("Detector trainer"))
                .into_any_element(),
        );
        controls.push(div().flex_1().into_any_element());
        if has_project {
            let reviewed = ui.count("reviewed");
            let test = self.trainer_widget(
                "test",
                Widget::Button(
                    button(ui.tr("Test a model"))
                        .icon("target")
                        .enabled(!busy && ui.request.is_none()),
                ),
                window,
                cx,
            );
            let export = self.trainer_widget(
                "export",
                Widget::Button(button(ui.tr("Export dataset")).icon("package").enabled(
                    ui.request.is_none() && !busy && !ui.training_running() && reviewed >= 3,
                )),
                window,
                cx,
            );
            let menu = self.trainer_widget(
                "menu",
                Widget::Button(
                    button("")
                        .icon("ellipsis")
                        .enabled(!armed && ui.request.is_none()),
                ),
                window,
                cx,
            );
            controls.push(test);
            controls.push(export);
            controls.push(self.anchor("trainer-menu", menu));
        }
        let header = self.page_header(controls, true, window);
        let body = if has_project {
            self.trainer_project(&ui, &state, window, cx)
        } else {
            self.trainer_dashboard(&ui, window, cx)
        };
        let dialog = self.trainer_dialog(window, cx);
        if let Some(page) = &mut self.trainer {
            page.widgets.end();
        }
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(kit.c("window"))
            .line_height(crate::onboarding::qt_line_height(&kit))
            .track_focus(&focus)
            .on_key_down(cx.listener(Self::trainer_key))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|shell, _: &MouseDownEvent, window, cx| {
                    if let Some(page) = &shell.trainer
                        && page.dialog.is_none()
                    {
                        let focus = page.focus.clone();
                        window.focus(&focus, cx);
                    }
                }),
            )
            .child(header)
            .child(body)
            .children(dialog)
    }

    /// The project list, shown while no project is open.
    fn trainer_dashboard(
        &mut self,
        ui: &Ui,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kit = self.kit.clone();
        let free = ui.request.is_none();
        let open = self.trainer_widget(
            "open_project",
            Widget::Button(
                button(ui.tr("Open project..."))
                    .icon("folder-open")
                    .enabled(free),
            ),
            window,
            cx,
        );
        let new = self.trainer_widget(
            "new_project",
            Widget::Button(
                button(ui.tr("New project"))
                    .icon("plus")
                    .primary(true)
                    .enabled(free),
            ),
            window,
            cx,
        );
        let folder_button = self.trainer_widget(
            "open_folder",
            Widget::Button(
                button("")
                    .icon("folder-open")
                    .size(Some(32.0), 38.0)
                    .enabled(!ui.projects_folder.is_empty() && free),
            ),
            window,
            cx,
        );
        // The column's width, for the paths elided in the middle.
        let column_w = (self.content_size(window).0 - 48.0).clamp(0.0, 640.0);
        let open_w = self.button_width(button(ui.tr("Open")));
        let meta_w = (column_w - 24.0 - 20.0 - open_w - 32.0 - 12.0).max(0.0);
        let measure = kit.painter().measure;
        let folder_w =
            (column_w - 18.0 - 20.0 - measure.advance(&ui.tr("Projects folder"), 12.0, 400) - 32.0)
                .max(0.0);
        let mut rows = vec![];
        let anchors = self.trainer.as_ref().unwrap().row_anchors.clone();
        for (i, row) in ui.project_entries.iter().enumerate() {
            let error = !row["error"].is_null();
            let open = self.trainer_widget(
                &format!("row_open:{i}"),
                Widget::Button(button(ui.tr("Open")).enabled(!error && free)),
                window,
                cx,
            );
            let menu = self.trainer_widget(
                &format!("row_menu:{i}"),
                Widget::Button(
                    button("")
                        .icon("ellipsis")
                        .size(Some(32.0), 38.0)
                        .enabled(free),
                ),
                window,
                cx,
            );
            let path = row["path"].as_str().unwrap_or_default().to_owned();
            let anchors = anchors.clone();
            let menu = div().relative().flex_none().child(menu).child(
                canvas(
                    move |bounds, _, _| {
                        anchors.borrow_mut().insert(path.clone(), bounds);
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            );
            let meta = ui.project_meta(row);
            let target = row.clone();
            let (hover, hover_border) = (kit.c("hover"), kit.c("border"));
            rows.push(
                div()
                    .id(gpui::ElementId::Name(format!("trainer-project-{i}").into()))
                    .flex_none()
                    .w_full()
                    .p(px(11.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .rounded(px(8.0))
                    .bg(kit.c("panelRaised"))
                    .border_1()
                    .border_color(kit.c("borderSoft"))
                    .when(!error, |d| {
                        d.cursor(CursorStyle::PointingHand)
                            .hover(move |s| s.bg(hover).border_color(hover_border))
                            .on_click(cx.listener(move |shell, _, _, cx| {
                                shell.with_trainer(cx, |ui| ui.open_project(&target))
                            }))
                    })
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(3.0))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(15.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(kit.c(if error { "danger" } else { "text" }))
                                    .child(ui.project_title(row)),
                            )
                            .child(
                                div()
                                    .truncate()
                                    .text_size(px(12.0))
                                    .text_color(kit.c("textDim"))
                                    .child(ui.project_status(row)),
                            )
                            .when(!meta.is_empty(), |d| {
                                d.child(
                                    StitchLabel::new(&kit, meta)
                                        .size(11.0)
                                        .tone(&kit, "textDim")
                                        .elide(Elide::Middle, meta_w),
                                )
                            }),
                    )
                    .child(open)
                    .child(menu)
                    .into_any_element(),
            );
        }
        let list = if rows.is_empty() {
            div()
                .flex_1()
                .min_h(px(96.0))
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .w_full()
                        .px(px(16.0))
                        .flex()
                        .flex_col()
                        .gap(px(6.0))
                        .text_center()
                        .child(
                            div()
                                .text_size(px(14.0))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(ui.tr(if ui.projects_loaded {
                                    "No saved projects yet."
                                } else {
                                    "Looking for saved projects..."
                                })),
                        )
                        .child(
                            div()
                                .text_size(px(12.0))
                                .text_color(kit.c("textDim"))
                                .child(ui.tr("A new project collects screenshots here. Draw a box around the object in each one, approve it, then export the dataset to train a model.")),
                        ),
                )
                .into_any_element()
        } else {
            div()
                .id("trainer-projects")
                .flex_1()
                .min_h(px(96.0))
                .list_scroll_y(window, cx)
                .flex()
                .flex_col()
                .gap(px(4.0))
                .children(rows)
                .into_any_element()
        };
        let (width, _) = self.content_size(window);
        let column = div()
            .w(px((width as f32 - 48.0).clamp(0.0, 640.0)))
            .h_full()
            .pt(px(24.0))
            .pb(px(20.0))
            .flex()
            .flex_col()
            .gap(px(12.0))
            .child(
                div()
                    .w_full()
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
                            .child(
                                div()
                                    .text_size(px(20.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(ui.tr("Detector projects")),
                            )
                            .child(div().text_color(kit.c("textDim")).child(ui.tr(
                                "Open a project to keep reviewing, or start one to teach Blockwork to spot something on screen.",
                            ))),
                    )
                    .child(open)
                    .child(new),
            )
            .child(
                div()
                    .w_full()
                    .p(px(8.0))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .rounded(px(6.0))
                    .bg(kit.c("panel"))
                    .border_1()
                    .border_color(kit.c("borderSoft"))
                    .child(
                        div()
                            .flex_none()
                            .text_size(px(12.0))
                            .text_color(kit.c("textDim"))
                            .child(ui.tr("Projects folder")),
                    )
                    .child(
                        div().flex_1().min_w_0().child(
                            StitchLabel::new(
                                &kit,
                                if ui.projects_folder.is_empty() {
                                    ui.tr("Loading...")
                                } else {
                                    ui.projects_folder.clone()
                                },
                            )
                            .size(12.0)
                            .elide(Elide::Middle, folder_w),
                        ),
                    )
                    .child(folder_button),
            )
            .when(!ui.error_text.is_empty(), |d| {
                d.child(
                    div()
                        .text_size(px(12.0))
                        .text_color(kit.c("danger"))
                        .child(ui.error_text.clone()),
                )
            })
            .child(list);
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .justify_center()
            .child(column)
            .into_any_element()
    }

    /// The open project: the next step bar, the sidebar and the picture.
    fn trainer_project(
        &mut self,
        ui: &Ui,
        state: &Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kit = self.kit.clone();
        let free = ui.request.is_none();
        let busy = state["detector_trainer"]["busy"] == true;
        let (queued, reviewed) = (ui.count("queued"), ui.count("reviewed"));
        let finished = ui.train_finished();
        let running_here = ui.same_project() && ui.training_running();

        // Next step bar.
        let mut bar = div()
            .w_full()
            .flex_none()
            .p(px(9.0))
            .flex()
            .items_center()
            .gap(px(10.0))
            .bg(kit.c("panel"))
            .border_1()
            .border_color(kit.c("borderSoft"))
            .child(div().flex_1().min_w_0().child(ui.next_step_text()));
        if queued > 0 {
            bar = bar.child(self.trainer_widget(
                "review",
                Widget::Button(button(ui.tr("Review")).icon("list-checks").enabled(free)),
                window,
                cx,
            ));
        }
        if queued == 0 && reviewed > 0 {
            bar = bar.child(
                self.trainer_widget(
                    "export2",
                    Widget::Button(
                        button(ui.tr("Export dataset"))
                            .icon("package")
                            .enabled(free && !busy && !ui.training_running() && reviewed >= 3),
                    ),
                    window,
                    cx,
                ),
            );
        }
        if finished || running_here || (queued == 0 && reviewed > 0) {
            let text = if finished {
                "Training results"
            } else if running_here {
                "View training"
            } else {
                "Train model"
            };
            bar = bar.child(
                self.trainer_widget(
                    "train",
                    Widget::Button(
                        button(ui.tr(text))
                            .icon("play")
                            .primary(true)
                            .enabled(free && !busy),
                    ),
                    window,
                    cx,
                ),
            );
        }

        let sidebar = self.trainer_sidebar(ui, state, window, cx);
        let review = self.trainer_review(ui, window, cx);
        div()
            .flex_1()
            .min_h_0()
            .w_full()
            .flex()
            .flex_col()
            .child(bar)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .flex()
                    .child(sidebar)
                    .child(review),
            )
            .into_any_element()
    }

    fn trainer_sidebar(
        &mut self,
        ui: &Ui,
        state: &Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kit = self.kit.clone();
        let free = ui.request.is_none();
        let trainer = &state["detector_trainer"];
        let armed = !trainer["armed"].is_null();
        let busy = trainer["busy"] == true;
        let inner = 300.0 - 24.0;
        let labels: Vec<String> = ui.windows.iter().map(|w| ui.window_label(w)).collect();
        let (labels, current) = if armed {
            (vec![ui.window_label(&trainer["armed"])], Some(0))
        } else {
            let current = ui.window_index.filter(|i| *i < labels.len());
            (labels, current)
        };
        let picker = self.trainer_widget(
            "window",
            Widget::Choose {
                labels,
                current,
                placeholder: ui.tr("Choose a window"),
                enabled: !armed && !ui.windows.is_empty() && free,
                width: inner - 6.0 - 40.0,
            },
            window,
            cx,
        );
        let refresh = self.trainer_widget(
            "refresh",
            Widget::Button(button("").icon("refresh-cw").enabled(!armed && free)),
            window,
            cx,
        );
        let mut column = div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .text_size(px(14.0))
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(ui.tr("Capture")),
            )
            .child(div().flex().gap(px(6.0)).child(picker).child(refresh));

        let region = ui
            .project
            .as_ref()
            .map(|p| p["capture_region"].clone())
            .unwrap_or_default();
        let no_samples = ui.all_samples().is_empty();
        if no_samples || !region.is_null() {
            let text = if region.is_null() {
                ui.tr("Whole window")
            } else {
                ui.trf(
                    "Region · %1 × %2",
                    &[
                        f(&region, "width").round().to_string(),
                        f(&region, "height").round().to_string(),
                    ],
                )
            };
            let mut row = div().flex().items_center().gap(px(5.0)).child(
                div()
                    .flex_1()
                    .text_size(px(12.0))
                    .text_color(kit.c("textDim"))
                    .child(text),
            );
            if no_samples {
                let pick = self.trainer_widget(
                    "pick_region",
                    Widget::Button(
                        button(ui.tr(if region.is_null() {
                            "Pick region"
                        } else {
                            "Edit region"
                        }))
                        .icon("square-dashed")
                        .size(None, 30.0)
                        .enabled(!armed && free && !busy && ui.window_index.is_some()),
                    ),
                    window,
                    cx,
                );
                row = row.child(pick);
                if !region.is_null() {
                    row = row.child(
                        self.trainer_widget(
                            "clear_region",
                            Widget::Button(
                                button("")
                                    .icon("x")
                                    .size(None, 30.0)
                                    .enabled(!armed && free && !busy),
                            ),
                            window,
                            cx,
                        ),
                    );
                }
            }
            column = column.child(row);
        }
        for (action, title) in [
            ("CaptureExample", "Capture example"),
            ("CaptureNegative", "Capture negative"),
        ] {
            let shortcut = Ui::shortcut(state, action);
            let text = if Ui::is_binding(state, action) {
                ui.tr("Press keys...")
            } else if shortcut.is_empty() {
                ui.tr("Set shortcut")
            } else {
                shortcut.clone()
            };
            let mut spec = button(text).size(None, 30.0).enabled(!armed && free);
            if shortcut.is_empty() {
                spec = spec.icon("keyboard");
            }
            let control = self.trainer_widget(
                &format!("shortcut:{action}"),
                Widget::Button(spec),
                window,
                cx,
            );
            column = column.child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .child(div().flex_1().child(ui.tr(title)))
                    .child(control),
            );
        }
        let can_arm = armed
            || (free
                && ui.window_index.is_some()
                && !Ui::shortcut(state, "CaptureExample").is_empty()
                && state["triggers_paused"] != true);
        let mut arm = button(ui.tr(if armed {
            "Stop capturing"
        } else {
            "Start capturing"
        }))
        .icon(if armed { "square" } else { "circle-dot" })
        .primary(!armed)
        .enabled(can_arm);
        arm.width = Some(inner);
        column = column.child(self.trainer_widget("arm", Widget::Button(arm), window, cx));
        let hint = ui.capture_hint(state);
        if !hint.is_empty() {
            let tone = if trainer["feedback"]["ok"] == false {
                "danger"
            } else {
                "textDim"
            };
            column = column.child(
                div()
                    .text_size(px(12.0))
                    .text_color(kit.c(tone))
                    .child(hint),
            );
        }
        column = column.child(
            div()
                .mt(px(4.0))
                .h(px(1.0))
                .w_full()
                .bg(kit.c("borderSoft")),
        );

        let mut tabs = div().w_full().flex();
        for (review, title) in [
            ("queued", "To review"),
            ("reviewed", "Approved"),
            ("discarded", "Discarded"),
        ] {
            let current = ui.filter == review;
            tabs = tabs.child(
                div()
                    .id(review)
                    .flex_1()
                    .h(px(34.0))
                    .flex()
                    .items_center()
                    .justify_center()
                    .relative()
                    .cursor(CursorStyle::PointingHand)
                    .text_color(kit.c(if current { "text" } else { "textDim" }))
                    .when(current, |d| d.font_weight(FontWeight::SEMIBOLD))
                    .child(ui.trf("%1 %2", &[ui.tr(title), ui.count(review).to_string()]))
                    .child(
                        div()
                            .absolute()
                            .bottom_0()
                            .left_0()
                            .w_full()
                            .h(px(2.0))
                            .bg(kit.c(if current { "accent" } else { "borderSoft" })),
                    )
                    .on_click(cx.listener(move |shell, _, _, cx| {
                        shell.with_trainer(cx, |ui| ui.show_filter(review))
                    })),
            );
        }
        column = column.child(tabs);

        let order = self.trainer_widget(
            "order",
            Widget::Combo {
                labels: vec![
                    ui.tr("Newest first"),
                    ui.tr("Examples first"),
                    ui.tr("Negatives first"),
                ],
                current: ui.review_order,
                enabled: free,
                width: inner - 6.0 - 32.0 - 6.0 - 32.0,
            },
            window,
            cx,
        );
        let undo = self.trainer_widget(
            "undo",
            Widget::Button(
                button("")
                    .icon("undo-2")
                    .size(Some(32.0), 32.0)
                    .enabled(ui.can_undo()),
            ),
            window,
            cx,
        );
        let redo = self.trainer_widget(
            "redo",
            Widget::Button(
                button("")
                    .icon("redo-2")
                    .size(Some(32.0), 32.0)
                    .enabled(ui.can_redo()),
            ),
            window,
            cx,
        );
        column = column.child(
            div()
                .flex()
                .items_center()
                .gap(px(6.0))
                .child(order)
                .child(undo)
                .child(redo),
        );

        let shown = ui.shown();
        let page = self.trainer.as_mut().unwrap();
        if page.last_selection != ui.sample_id {
            page.last_selection.clone_from(&ui.sample_id);
            if let Some(index) = shown
                .iter()
                .position(|row| row["id"] == ui.sample_id.as_str())
            {
                page.examples_scroll.scroll_to_item(index);
            }
        }
        let list = if shown.is_empty() {
            div()
                .flex_1()
                .min_h_0()
                .flex()
                .items_center()
                .justify_center()
                .px(px(12.0))
                .text_center()
                .text_color(kit.c("textDim"))
                .child(ui.empty_list_text())
                .into_any_element()
        } else {
            let mut list = div()
                .id("trainer-examples")
                .track_scroll(&page.examples_scroll)
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .gap(px(2.0));
            for row in &shown {
                let id = row["id"].as_str().unwrap_or_default().to_owned();
                let selected = id == ui.sample_id;
                let hover = kit.c("hover");
                let path = sample_image(row);
                list = list.child(
                    div()
                        .id(gpui::ElementId::Name(
                            format!("trainer-example-{id}").into(),
                        ))
                        .w_full()
                        .flex_none()
                        .h(px(60.0))
                        .p(px(6.0))
                        .flex()
                        .gap(px(10.0))
                        .rounded(px(6.0))
                        .when(selected, |d| d.bg(kit.c("selection")))
                        .when(!selected, |d| d.hover(move |s| s.bg(hover)))
                        .child(
                            div()
                                .w(px(76.0))
                                .h_full()
                                .flex_none()
                                .rounded(px(3.0))
                                .overflow_hidden()
                                .bg(kit.c("canvas"))
                                .child(
                                    img(gpui::ImageSource::Resource(path))
                                        .size_full()
                                        .rounded(px(3.0))
                                        .object_fit(ObjectFit::Cover),
                                ),
                        )
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .justify_center()
                                .gap(px(2.0))
                                .child(div().truncate().child(ui.sample_title(row)))
                                .child(
                                    div()
                                        .truncate()
                                        .text_size(px(12.0))
                                        .text_color(kit.c("textDim"))
                                        .child(ui.sample_status(row)),
                                ),
                        )
                        .on_click(cx.listener(move |shell, _, _, cx| {
                            shell.with_trainer(cx, |ui| ui.select_id(&id))
                        })),
                );
            }
            list.into_any_element()
        };
        column = column.child(list);
        div()
            .w(px(300.0))
            .flex_none()
            .h_full()
            .p(px(11.0))
            .bg(kit.c("panel"))
            .border_1()
            .border_color(kit.c("borderSoft"))
            .child(column)
            .into_any_element()
    }

    /// The selected example: its picture, boxes, labels and review buttons.
    fn trainer_review(
        &mut self,
        ui: &Ui,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kit = self.kit.clone();
        let sample = ui.sample();
        let shown = ui.shown();
        let index = ui.shown_index();
        let prev = self.trainer_widget(
            "prev",
            Widget::Button(
                button("")
                    .icon("chevron-left")
                    .enabled(index.is_some_and(|i| i > 0)),
            ),
            window,
            cx,
        );
        let next = self.trainer_widget(
            "next",
            Widget::Button(
                button("")
                    .icon("chevron-right")
                    .enabled(index.is_some_and(|i| i + 1 < shown.len())),
            ),
            window,
            cx,
        );
        let position = match (&sample, index) {
            (Some(_), Some(i)) => {
                ui.trf("%1 of %2", &[(i + 1).to_string(), shown.len().to_string()])
            }
            (Some(_), None) => ui.trf("%1 of %2", &["0".into(), shown.len().to_string()]),
            _ => String::new(),
        };
        let mut column = div()
            .flex_1()
            .min_w_0()
            .h_full()
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(div().flex_1().text_color(kit.c("textDim")).child(position))
                    .child(prev)
                    .child(next),
            );
        let message = if ui.error_text.is_empty() {
            &ui.notice
        } else {
            &ui.error_text
        };
        if !message.is_empty() && ui.dialog != Some(Dialog::ModelTest) {
            column = column.child(
                div()
                    .text_color(kit.c(if ui.error_text.is_empty() {
                        "textDim"
                    } else {
                        "danger"
                    }))
                    .child(message.clone()),
            );
        }
        let picture = sample
            .and_then(|row| window.use_asset::<gpui::ImgResourceLoader>(&sample_image(row), cx));
        let ready = matches!(picture, Some(Ok(_)));
        column = column.child(self.trainer_picture(ui, sample, picture, cx));
        if let Some(result) = ui.replay_result() {
            let n = |k: &str| result[k].as_array().map_or(0, Vec::len).to_string();
            column = column.child(
                div()
                    .text_size(px(12.0))
                    .text_color(kit.c("textDim"))
                    .child(ui.trf(
                        "Replay: %1 hits (green), %2 misses (yellow), %3 false detections (red), %4 ms.",
                        &[
                            n("hits"),
                            n("misses"),
                            n("false_detections"),
                            f(&result, "latency_ms").round().to_string(),
                        ],
                    )),
            );
        }
        if let Some(sample) = &sample {
            if sample["intended_negative"] != true {
                let mut flow = div().w_full().flex().flex_wrap().gap(px(6.0));
                for (i, label) in ui.labels().iter().enumerate() {
                    let text = if i < 9 {
                        ui.trf("%1  %2", &[(i + 1).to_string(), label.clone()])
                    } else {
                        label.clone()
                    };
                    flow = flow.child(self.trainer_widget(
                        &format!("label:{i}"),
                        Widget::Button(button(text).size(None, 30.0).primary(i == ui.label_index)),
                        window,
                        cx,
                    ));
                }
                column = column.child(flow);
            }
            let reviewing = ui.request.as_deref() == Some("detector_review_sample");
            let mut row = div().w_full().flex().items_center().gap(px(8.0)).child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(px(12.0))
                    .text_color(kit.c("textDim"))
                    .child(ui.review_hint()),
            );
            if ui.selected_box.is_some() {
                row = row.child(
                    self.trainer_widget(
                        "remove_box",
                        Widget::Button(
                            button(ui.tr("Remove box"))
                                .icon("trash")
                                .enabled(!reviewing),
                        ),
                        window,
                        cx,
                    ),
                );
            }
            row = row.child(
                self.trainer_widget(
                    "discard",
                    Widget::Button(
                        button(ui.tr("Discard"))
                            .icon("x")
                            .enabled(ui.request.is_none() && sample["review"] != "discarded"),
                    ),
                    window,
                    cx,
                ),
            );
            row = row.child(
                self.trainer_widget(
                    "approve",
                    Widget::Button(
                        button(ui.tr(if sample["review"] == "reviewed" {
                            "Save"
                        } else {
                            "Approve"
                        }))
                        .icon("check")
                        .primary(true)
                        .enabled(ui.can_approve(ready)),
                    ),
                    window,
                    cx,
                ),
            );
            column = column.child(row);
        }
        column.into_any_element()
    }

    fn trainer_picture(
        &mut self,
        ui: &Ui,
        sample: Option<&Value>,
        picture: Option<Result<std::sync::Arc<gpui::RenderImage>, gpui::ImageCacheError>>,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kit = self.kit.clone();
        let page = self.trainer.as_ref().unwrap();
        let cell = page.picture.clone();
        let bounds = cell.get();
        let mut area = div()
            .flex_1()
            .min_h_0()
            .w_full()
            .relative()
            .overflow_hidden()
            .rounded(px(6.0))
            .bg(kit.c("canvas"))
            .border_1()
            .border_color(kit.c("borderSoft"))
            .child(
                canvas(
                    move |b, window, _| {
                        if cell.get() != Some(b) {
                            cell.set(Some(b));
                            window.refresh();
                        }
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .top_0()
                .left_0()
                .size_full(),
            );
        let Some(sample) = sample else {
            return area
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .text_color(kit.c("textDim"))
                        .child(ui.tr("Pick an example from the list.")),
                )
                .into_any_element();
        };
        let Some(picture) = picture else {
            return area.into_any_element();
        };
        let Ok(image) = picture else {
            return area
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .text_color(kit.c("danger"))
                        .child(ui.tr("The example image could not be opened.")),
                )
                .into_any_element();
        };
        let Some(bounds) = bounds else {
            return area.into_any_element();
        };
        let (sw, sh) = (f(sample, "width"), f(sample, "height"));
        let (x, y, w, h) = fit(
            (f64::from(bounds.size.width), f64::from(bounds.size.height)),
            (sw, sh),
        );
        let painted = (w, h);
        let to = |v: f64, scale: f64| px((v * scale) as f32);
        let (kx, ky) = (w / sw.max(1.0), h / sh.max(1.0));
        let origin = bounds.origin + point(px(x as f32), px(y as f32));
        let local =
            move |p: gpui::Point<Pixels>| (f64::from(p.x - origin.x), f64::from(p.y - origin.y));
        let drawing = ui.request.as_deref() != Some("detector_review_sample");
        let begin = |action| {
            cx.listener(move |shell, e: &MouseDownEvent, window, cx| {
                if let Some(page) = &shell.trainer {
                    window.focus(&page.focus, cx);
                }
                shell.with_trainer(cx, |ui| ui.begin_drag(action, local(e.position)));
                cx.stop_propagation();
            })
        };
        let preview = ui.box_preview(painted);
        let mut layer = div()
            .absolute()
            .left(px(x as f32))
            .top(px(y as f32))
            .w(px(w as f32))
            .h(px(h as f32));
        for (i, b) in ui.boxes.iter().enumerate() {
            let selected = ui.selected_box == Some(i);
            let b = if selected {
                preview.as_ref().unwrap_or(b)
            } else {
                b
            };
            let accent = kit.c("accent");
            layer = layer.child(
                div()
                    .absolute()
                    .left(to(f(b, "x"), kx))
                    .top(to(f(b, "y"), ky))
                    .w(to(f(b, "width"), kx))
                    .h(to(f(b, "height"), ky))
                    .border_2()
                    .border_color(if selected { accent } else { gpui::white() })
                    .when(selected, |d| d.bg(accent.opacity(0.15)))
                    .when(selected && drawing, |d| {
                        d.cursor(if preview.is_some() {
                            CursorStyle::ClosedHand
                        } else {
                            CursorStyle::OpenHand
                        })
                        .on_mouse_down(MouseButton::Left, begin(BoxAction::Move))
                    })
                    .child(
                        div()
                            .absolute()
                            .left(px(-2.0))
                            .top(if f(b, "y") * ky < 19. {
                                px(0.)
                            } else {
                                px(-19.)
                            })
                            .h(px(17.0))
                            .px(px(4.0))
                            .flex()
                            .items_center()
                            .text_size(px(12.0))
                            .text_color(gpui::white())
                            .bg(if selected {
                                accent
                            } else {
                                blockstitch_gpui::color("#c0000000", 1.0)
                            })
                            .whitespace_nowrap()
                            .child(b["label"].as_str().unwrap_or_default().to_owned()),
                    ),
            );
        }
        if let Some(result) = ui.replay_result() {
            for (key, tone) in [
                ("hits", "running"),
                ("false_detections", "danger"),
                ("misses", "warning"),
            ] {
                for b in result[key].as_array().into_iter().flatten() {
                    layer = layer.child(
                        div()
                            .absolute()
                            .left(to(f(b, "x"), kx))
                            .top(to(f(b, "y"), ky))
                            .w(to(f(b, "width"), kx))
                            .h(to(f(b, "height"), ky))
                            .border_1()
                            .border_color(kit.c(tone)),
                    );
                }
            }
        }
        if drawing && let Some(selected) = ui.selected_box.and_then(|i| ui.boxes.get(i)) {
            let b = preview.as_ref().unwrap_or(selected);
            let width = f(b, "width") * kx;
            let height = f(b, "height") * ky;
            // Keep a draggable centre on small annotations.
            let side = 9_f64.min(width * 0.6).min(height * 0.6).max(4.);
            for (right, bottom) in [(false, false), (true, false), (false, true), (true, true)] {
                let left = f(b, "x") * kx + if right { width } else { 0. };
                let top = f(b, "y") * ky + if bottom { height } else { 0. };
                layer = layer.child(
                    div()
                        .absolute()
                        .left(px((left - side / 2.) as f32))
                        .top(px((top - side / 2.) as f32))
                        .size(px(side as f32))
                        .rounded(px(2.))
                        .border_1()
                        .border_color(gpui::white())
                        .bg(kit.c("accent"))
                        .cursor(if right == bottom {
                            CursorStyle::ResizeUpLeftDownRight
                        } else {
                            CursorStyle::ResizeUpRightDownLeft
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            begin(BoxAction::Resize { right, bottom }),
                        ),
                );
            }
        }
        if let Some(drag) = ui.drag.filter(|drag| drag.action == BoxAction::Draw) {
            let ((x1, y1), (x2, y2)) = (drag.start, drag.at);
            let (left, top) = (x1.min(x2).max(0.0), y1.min(y2).max(0.0));
            let (right, bottom) = (x1.max(x2).min(w), y1.max(y2).min(h));
            layer = layer.child(
                div()
                    .absolute()
                    .left(px(left as f32))
                    .top(px(top as f32))
                    .w(px((right - left).max(0.0) as f32))
                    .h(px((bottom - top).max(0.0) as f32))
                    .border_2()
                    .border_color(kit.c("accent")),
            );
        }
        let finish = move |shell: &mut Shell, at: (f64, f64), cx: &mut Context<Shell>| {
            if shell.trainer.as_ref().is_some_and(|p| p.ui.drag.is_some()) {
                shell.with_trainer(cx, |ui| ui.finish_drag(at, painted));
            }
        };
        layer = layer.when(drawing, |d| {
            d.cursor(CursorStyle::Crosshair)
                .on_mouse_down(MouseButton::Left, begin(BoxAction::Draw))
                .on_mouse_move(cx.listener(move |shell, e: &MouseMoveEvent, _, cx| {
                    if e.pressed_button != Some(MouseButton::Left) {
                        return;
                    }
                    let at = local(e.position);
                    if let Some(page) = &mut shell.trainer
                        && let Some(drag) = &mut page.ui.drag
                    {
                        drag.at = at;
                        cx.notify();
                    }
                }))
                .on_mouse_up(
                    MouseButton::Left,
                    cx.listener(move |shell, e: &MouseUpEvent, _, cx| {
                        finish(shell, local(e.position), cx)
                    }),
                )
                .on_mouse_up_out(
                    MouseButton::Left,
                    cx.listener(move |shell, e: &MouseUpEvent, _, cx| {
                        finish(shell, local(e.position), cx)
                    }),
                )
        });
        area = area
            .child(
                img(image)
                    .absolute()
                    .left(px(x as f32))
                    .top(px(y as f32))
                    .w(px(w as f32))
                    .h(px(h as f32))
                    .object_fit(ObjectFit::Fill),
            )
            .child(layer);
        area.into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pictures_fit_inside_the_margins() {
        assert_eq!(
            fit((402.0, 302.0), (800.0, 600.0)),
            (1.0, 1.0, 400.0, 300.0)
        );
        // Wider area: centred horizontally.
        assert_eq!(
            fit((602.0, 302.0), (800.0, 600.0)),
            (101.0, 1.0, 400.0, 300.0)
        );
        assert_eq!(fit((100.0, 100.0), (0.0, 0.0)), (1.0, 1.0, 0.0, 0.0));
    }

    #[test]
    fn the_page_follows_the_state() {
        assert!(open(
            &json!({"page": "DetectorTrainer", "onboarding_done": true})
        ));
        assert!(!open(
            &json!({"page": "DetectorTrainer", "onboarding_done": false})
        ));
        assert!(!open(&json!({"page": "Main"})));
    }
}
