//! The editor's block and data dialogs: the schedule picker, the app
//! selector, launch options, signals, and the data and name dialogs. They
//! share one `dialogs::Kind::Block` and route their controls as `bd:<page>:`.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use blockstitch_gpui::canvas::CanvasEvent;
use blockstitch_gpui::controls::{ControlEvent, Kit};
use blockstitch_gpui::palette::PaletteEvent;
use blockstitch_view::controls::Control;
use blockstitch_view::popups::Dialog;
use blockwork_client::i18n::translate;
use gpui::{
    AnyElement, Bounds, Context, FontWeight, Image, Pixels, Subscription, Window, div, prelude::*,
    px,
};
use serde_json::{Value, json};

use crate::app_selector::{Selector, Target};
use crate::data_dialogs::{
    BUTTON, DataKind, DataName, FIELD, NameKind, Names, RenameSignal, SetValue, names, names_height,
};
use crate::device_pickers::{BlockAt, Hint, Models, Usb, UsbTarget};
use crate::dialog_controls::PageControls;
use crate::launch_options::Options;
use crate::schedule::Picker;
use crate::{Pending, Shell, dialogs};

#[derive(Debug, Clone, PartialEq)]
pub enum BlockDialog {
    Schedule(Picker),
    Apps(Selector),
    Launch(Options),
    Signals { error: String },
    RenameSignal(RenameSignal),
    DataName(DataName),
    Names(Names),
    SetValue(SetValue),
    Controller(crate::device_pickers::Controllers),
    Usb(crate::device_pickers::Usb),
    Model(crate::device_pickers::Models),
    NativeUi(crate::device_pickers::NativeUi),
}

/// A daemon reply one of these dialogs waits for.
#[derive(Debug, Clone, PartialEq)]
pub enum Wait {
    Apps,
    Signals,
    DataName,
    RenameSignal,
    NameCreated(String),
    SetValue(String),
    Preview(String),
    /// The device pickers' lists, by the dialog's serial.
    Controllers(u64),
    UsbDevices(u64),
    Models,
    /// A downloaded or imported model, used once it's in.
    ModelInstalled(String),
    NativeApps(u64),
    NativeNodes(u64),
}

/// What the dialogs keep between renders, outside the dialog's own state.
#[derive(Default)]
pub struct Ui {
    pub controls: Option<PageControls>,
    /// A field to give the keyboard (and select) once it has painted.
    pub focus: Option<String>,
    pub select: bool,
    /// Where the schedule picker's time button last painted.
    pub anchor: Rc<Cell<Option<Bounds<Pixels>>>>,
    /// Decoded app icons by `data:` URI.
    pub icons: HashMap<String, Option<Arc<Image>>>,
    pub apps_generation: u64,
    /// The window's size, for the dialog's frame.
    pub window_size: (f64, f64),
    /// A time slot's popup, while it shows.
    pub time: Option<crate::time_picker::SlotTime>,
    subscriptions: Vec<Subscription>,
}

/// `FontMetrics.height` of the app font.
pub fn line(kit: &Kit, size: f64, weight: u16) -> f64 {
    // Qt spaces wrapped 11 px lines a pixel further apart than the font height.
    let leading = if size == 11.0 { 1.0 } else { 0.0 };
    kit.painter().measure.line_height(size, weight) + leading
}

/// A word-wrapping Text's height at `width`.
pub fn wrapped_height(kit: &Kit, text: &str, size: f64, width: f64) -> f64 {
    kit.painter().measure.wrapped(text, size, 400, width).1
}

/// A Text: `color` is a theme name or a `#rrggbb` color.
pub fn label(kit: &Kit, text: String, size: f64, weight: u16, color: &str) -> gpui::Div {
    let color = if color.starts_with('#') {
        gpui::Rgba::try_from(color)
            .map(Into::into)
            .unwrap_or_else(|_| kit.c("text"))
    } else {
        kit.c(color)
    };
    div()
        .text_size(px(size as f32))
        .line_height(px(line(kit, size, weight) as f32))
        .font_weight(FontWeight(f32::from(weight)))
        .text_color(color)
        .child(text)
}

/// The `BLOCKWORK_GPUI_OPEN` values these dialogs answer to.
pub fn opens(action: &str) -> bool {
    let name = action.split_once(':').map_or(action, |(name, _)| name);
    matches!(
        name,
        "schedule"
            | "time"
            | "date_time"
            | "app_selector"
            | "launch_options"
            | "signals"
            | "rename_signal"
            | "variable"
            | "list"
            | "dict"
            | "rename_variable"
            | "globals"
            | "signal_picker"
            | "set_value"
            | "controller"
            | "usb"
            | "model"
            | "native_ui"
    )
}

/// The first top-level block of `ty`: its strand, path and instruction.
fn first_block(record: &Value, ty: &str) -> Option<(String, Value, Value)> {
    for strand in record["strands"].as_array()? {
        for (i, ins) in strand["instructions"].as_array()?.iter().enumerate() {
            if ins["type"] == ty {
                return Some((
                    strand["id"].as_str()?.to_owned(),
                    json!([{"index": i}]),
                    ins.clone(),
                ));
            }
        }
    }
    None
}

/// The dialog's frame. Without a kit the content height waits for `refresh_block_dialog`.
pub fn spec(
    d: &BlockDialog,
    locale: &str,
    state: &Value,
    (ww, wh): (f64, f64),
    kit: Option<&Kit>,
) -> Dialog {
    let app = |s| translate(locale, "AppDialog", s).to_owned();
    let tr = |context: &str, s: &str| translate(locale, context, s).to_owned();
    let ok_cancel = |ok: String| vec![(ok, true), (app("Cancel"), false)];
    let width = |preferred: f64| dialogs::width(preferred, ww);
    let inner = |preferred: f64| width(preferred) - 44.0;
    let lines =
        |text: &str, size: f64, w: f64| kit.map_or(17.0, |k| wrapped_height(k, text, size, w));
    let l13 = kit.map_or(17.0, |k| line(k, 13.0, 400));
    let error = |e: &str, w: f64| if e.is_empty() { 0.0 } else { lines(e, 13.0, w) };
    let cancel = || vec![(app("Cancel"), false)];
    let device = |preferred: f64| {
        kit.map_or(0.0, |k| {
            crate::device_pickers::content_height(d, k, locale, inner(preferred), wh)
        })
    };
    let (title, preferred, height, buttons) = match d {
        BlockDialog::Controller(_) => (
            tr("ControllerPickerDialog", "Choose a controller"),
            620.0,
            crate::device_pickers::fixed_content(520.0, wh),
            cancel(),
        ),
        // The 460 px column fits: Qt's 444 px dialog cut it off.
        BlockDialog::Usb(_) => (
            tr("UsbDeviceDialog", "Choose a USB device"),
            504.0,
            device(504.0),
            cancel(),
        ),
        BlockDialog::Model(_) => (
            tr("DetectionModelDialog", "Choose a detection model"),
            504.0,
            device(504.0),
            cancel(),
        ),
        BlockDialog::NativeUi(_) => (
            tr("NativeUiPickerDialog", "Find a native UI element"),
            760.0,
            crate::device_pickers::fixed_content(620.0, wh),
            cancel(),
        ),
        BlockDialog::Schedule(p) => (
            tr("SchedulePicker", "Schedule"),
            514.0,
            kit.map_or(0.0, |k| crate::schedule::content_height(p, k, inner(514.0))),
            ok_cancel(tr("SchedulePicker", "Use schedule")),
        ),
        // 620 tall at most, with no footer.
        BlockDialog::Apps(s) => (
            tr("AppSelectorDialog", s.title()),
            640.0,
            (620.0f64.min(wh - 32.0) - 58.0 - 4.0 - 22.0).max(0.0),
            vec![],
        ),
        BlockDialog::Launch(o) => (
            tr("LaunchOptionsDialog", "Launch options"),
            444.0,
            kit.map_or(0.0, |k| {
                crate::launch_options::content_height(o, k, locale, inner(444.0))
            }),
            ok_cancel(tr("LaunchOptionsDialog", "Save")),
        ),
        BlockDialog::Signals { error: e } => {
            let n = names(NameKind::Signal, state).len() as f64;
            let list = (n * BUTTON + 6.0 * (n - 1.0).max(0.0)).min(300.0);
            let mut parts = vec![
                lines(
                    &tr(
                        "SignalsDialog",
                        "Named signals in this macro. Expressions can also send and receive names outside this list.",
                    ),
                    13.0,
                    inner(444.0),
                ),
                if list > 0.0 { list } else { l13 },
            ];
            if !e.is_empty() {
                parts.push(error(e, inner(444.0)));
            }
            parts.push(BUTTON);
            (
                tr("SignalsDialog", "Signals"),
                444.0,
                parts.iter().sum::<f64>() + 10.0 * (parts.len() - 1) as f64,
                vec![(app("Close"), false)],
            )
        }
        BlockDialog::RenameSignal(r) => {
            let note = lines(
                &tr(
                    "RenameSignalDialog",
                    "Updates named blocks in this macro. Expressions keep their contents.",
                ),
                13.0,
                inner(444.0),
            );
            let mut parts = vec![l13, FIELD, note];
            if !r.error.is_empty() {
                parts.push(error(&r.error, inner(444.0)));
            }
            (
                tr("RenameSignalDialog", "Rename signal"),
                444.0,
                parts.iter().sum::<f64>() + 12.0 * (parts.len() - 1) as f64,
                vec![
                    (tr("RenameSignalDialog", "Cancel"), false),
                    (tr("RenameSignalDialog", "Rename"), true),
                ],
            )
        }
        BlockDialog::DataName(n) => (
            tr("DataNameDialog", n.title()),
            444.0,
            l13 + 8.0
                + FIELD
                + if n.error.is_empty() {
                    0.0
                } else {
                    8.0 + error(&n.error, 340.0)
                },
            ok_cancel(app("OK")),
        ),
        BlockDialog::SetValue(v) => (
            tr("EditorPage", "Set Value"),
            444.0,
            l13 + 8.0
                + FIELD
                + if v.error.is_empty() {
                    0.0
                } else {
                    8.0 + error(&v.error, 340.0)
                },
            ok_cancel(app("OK")),
        ),
        // The footer is drawn in the content: 6 above it, 64 tall, less the 22 under content.
        BlockDialog::Names(n) => {
            let (context, title) = n.title();
            let all = names(n.kind, state);
            (
                tr(context, title),
                444.0,
                names_height(n, &all, error(&n.error, inner(444.0)), l13) + 6.0 + 64.0 - 22.0,
                vec![],
            )
        }
    };
    Dialog {
        title,
        show_close: true,
        width: width(preferred),
        content_height: height,
        buttons,
    }
}

impl Shell {
    pub(crate) fn block_dialog(&self) -> Option<&BlockDialog> {
        match &self.dialog.as_ref()?.kind {
            dialogs::Kind::Block(d) => Some(d),
            _ => None,
        }
    }

    pub(crate) fn block_dialog_mut(&mut self) -> Option<&mut BlockDialog> {
        match &mut self.dialog.as_mut()?.kind {
            dialogs::Kind::Block(d) => Some(d),
            _ => None,
        }
    }

    /// Sends `command`; its reply comes back to `block_reply` as `wait`.
    pub(crate) fn block_call(
        &mut self,
        command: &str,
        args: Value,
        wait: Wait,
        cx: &mut Context<Self>,
    ) {
        if let Some(reply) = crate::device_pickers::fixture(command) {
            // Answer a picker from the capture fixture, after this frame like a daemon reply.
            cx.spawn(async move |shell, cx| {
                shell.update(cx, |shell, cx| {
                    let (data, error) = (
                        Some(reply["data"].clone()),
                        reply["error"].as_str().map(str::to_owned),
                    );
                    shell.device_reply(&wait, data, error, cx);
                    shell.refresh_block_dialog(cx);
                })
            })
            .detach();
            return;
        }
        let key = self.send(command, args, None, cx);
        self.pending.insert(key, Pending::Block(wait));
    }

    pub(crate) fn block_reply(
        &mut self,
        wait: Wait,
        data: Option<Value>,
        error: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if wait == Wait::Apps {
            self.apps_reply(data, error);
        } else if !self.device_reply(&wait, data.clone(), error.clone(), cx) {
            self.data_reply(wait, data, error, window, cx);
        }
        self.refresh_block_dialog(cx);
    }

    pub(crate) fn open_block_dialog(
        &mut self,
        d: BlockDialog,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let viewport = window.viewport_size();
        self.block.window_size = (
            f64::from(f32::from(viewport.width)),
            f64::from(f32::from(viewport.height)),
        );
        self.open_dialog(dialogs::Kind::Block(d.clone()), window, cx);
        self.block.controls = Some(PageControls::new(self.kit.clone()));
        self.block.anchor.set(None);
        // A rename starts with the old name selected.
        self.block.select = match &d {
            BlockDialog::RenameSignal(_) => true,
            BlockDialog::DataName(n) => !n.rename.is_empty(),
            _ => false,
        };
        self.block.focus = match &d {
            BlockDialog::Schedule(p) if p.mode == crate::schedule::Mode::Custom => {
                Some("bd:sched:custom")
            }
            BlockDialog::Schedule(_) | BlockDialog::Signals { .. } => None,
            BlockDialog::Apps(_) => Some("bd:apps:search"),
            BlockDialog::Launch(_) => Some("bd:launch:args"),
            BlockDialog::RenameSignal(_) => Some("bd:rsig:name"),
            BlockDialog::DataName(_) => Some("bd:data:name"),
            BlockDialog::SetValue(_) => Some("bd:value:name"),
            BlockDialog::Names(n) if n.creating => Some("bd:names:name"),
            BlockDialog::Names(_) => Some("bd:names:search"),
            BlockDialog::Controller(_)
            | BlockDialog::Usb(_)
            | BlockDialog::Model(_)
            | BlockDialog::NativeUi(_) => None,
        }
        .map(str::to_owned);
        match &d {
            BlockDialog::Apps(_) => self.refresh_apps(cx),
            // Starts from what the variable holds now.
            BlockDialog::SetValue(v) => self.block_call(
                "preview_value",
                json!({"value": {"kind": "Var", "name": v.target}}),
                Wait::Preview(v.target.clone()),
                cx,
            ),
            other => self.start_device_picker(other, cx),
        }
        self.refresh_block_dialog(cx);
    }

    /// Opens another of these dialogs in place of the open one.
    pub(crate) fn replace_block_dialog(
        &mut self,
        d: BlockDialog,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.close_dialog(cx);
        self.open_block_dialog(d, window, cx);
    }

    /// Brings the open dialog's frame in line with its state: content
    /// height, title and which footer buttons work.
    pub(crate) fn refresh_block_dialog(&mut self, cx: &mut Context<Self>) {
        let Some(d) = self.block_dialog().cloned() else {
            return;
        };
        let Some(open) = &self.dialog else {
            return;
        };
        let size = self.block.window_size;
        let fresh = spec(&d, self.locale(), &self.state_json, size, Some(&self.kit));
        let enabled: Vec<(usize, bool)> = match &d {
            BlockDialog::Schedule(p) => vec![(0, p.valid(crate::schedule::now()))],
            BlockDialog::RenameSignal(r) => {
                vec![(0, !r.busy), (1, !r.busy && !r.text.trim().is_empty())]
            }
            BlockDialog::DataName(n) => vec![(0, !n.busy)],
            _ => vec![],
        };
        open.view.update(cx, |v, cx| {
            v.spec.title = fresh.title;
            v.spec.content_height = fresh.content_height;
            for (i, on) in enabled {
                v.set_button_enabled(i, on, cx);
            }
            cx.notify();
        });
        cx.notify();
    }

    /// A footer button on one of these dialogs.
    pub(crate) fn finish_block_dialog(&mut self, index: usize, cx: &mut Context<Self>) {
        match self.block_dialog().cloned() {
            Some(BlockDialog::Schedule(p)) => {
                if index == 0 {
                    match p.accept(crate::schedule::now()) {
                        Some((command, args)) => self.request(command, args, cx),
                        None => return,
                    }
                }
                self.close_dialog(cx);
            }
            Some(BlockDialog::Launch(_)) => self.finish_launch(index, cx),
            Some(
                BlockDialog::DataName(_) | BlockDialog::RenameSignal(_) | BlockDialog::SetValue(_),
            ) => self.finish_data(index, cx),
            _ => self.close_dialog(cx),
        }
    }

    pub(crate) fn block_control_widget(
        &mut self,
        key: &str,
        control: Control,
        size: Option<(f64, f64)>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let stale = self
            .block
            .controls
            .as_ref()
            .is_none_or(|c| !Rc::ptr_eq(&c.kit, &self.kit));
        if stale {
            self.block.controls = Some(PageControls::new(self.kit.clone()));
        }
        self.block.controls.as_mut().unwrap().get(
            key,
            control,
            size,
            Self::block_control,
            window,
            cx,
        )
    }

    /// Every `bd:` control's events.
    fn block_control(
        &mut self,
        key: &str,
        event: &ControlEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((page, control)) = key.strip_prefix("bd:").and_then(|k| k.split_once(':')) else {
            return;
        };
        match page {
            "sched" => self.schedule_control(control, event, cx),
            "time" => self.time_control(control, event, cx),
            "apps" => self.apps_control(control, event, cx),
            "launch" => self.launch_control(control, event, cx),
            "ctrl" | "usb" | "model" | "native" => {
                self.device_control(page, control, event, window, cx)
            }
            _ => self.data_control(page, control, event, window, cx),
        }
        cx.notify();
    }

    /// The open dialog's content.
    pub(crate) fn block_dialog_body(
        &mut self,
        d: BlockDialog,
        width: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let viewport = window.viewport_size();
        self.block.window_size = (
            f64::from(f32::from(viewport.width)),
            f64::from(f32::from(viewport.height)),
        );
        if let Some(c) = &mut self.block.controls {
            c.begin();
        }
        let height = self
            .dialog
            .as_ref()
            .map_or(0.0, |o| o.view.read(cx).spec.content_height);
        let body = match d {
            BlockDialog::Schedule(p) => self.schedule_body(p, width, window, cx),
            BlockDialog::Apps(s) => self.apps_body(s, width, height, window, cx),
            BlockDialog::Launch(o) => self.launch_body(o, width, window, cx),
            d @ (BlockDialog::Controller(_)
            | BlockDialog::Usb(_)
            | BlockDialog::Model(_)
            | BlockDialog::NativeUi(_)) => self.device_body(d, width, height, window, cx),
            other => self.data_body(other, width, window, cx),
        };
        if let Some(c) = &mut self.block.controls {
            c.end();
        }
        // Give the dialog's field the keyboard once it exists (`forceActiveFocus`).
        if let Some(key) = self.block.focus.clone()
            && let Some(handle) = self
                .block
                .controls
                .as_ref()
                .and_then(|c| c.focus_handle(&key, cx))
        {
            self.block.focus = None;
            let select = std::mem::take(&mut self.block.select);
            let shell = cx.entity().downgrade();
            window.defer(cx, move |window, cx| {
                window.focus(&handle, cx);
                if select {
                    let _ = shell.update(cx, |shell, cx| {
                        if let Some(c) = &shell.block.controls {
                            c.select_all(&key, cx);
                        }
                    });
                }
            });
        }
        body
    }

    /// The macro menu's Signals and Globals.
    pub(crate) fn block_menu_action(
        &mut self,
        action: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let d = match action {
            "signals" => BlockDialog::Signals {
                error: String::new(),
            },
            _ => BlockDialog::Names(Names::new(NameKind::Global, "")),
        };
        self.open_block_dialog(d, window, cx);
    }

    /// Opens what a `BLOCKWORK_GPUI_OPEN` value names, on the open macro's
    /// first matching block. `schedule:<cron>` starts from that expression.
    pub(crate) fn startup_block(
        &mut self,
        action: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (name, arg) = action.split_once(':').unwrap_or((action, ""));
        let record = self.record.clone();
        let data = |kind, rename: &str| {
            BlockDialog::DataName(DataName {
                kind,
                rename: rename.into(),
                error: String::new(),
                busy: false,
            })
        };
        let d = match name {
            // A slot's popup, for captures: it writes nowhere.
            "time" | "date_time" => {
                return self.open_slot_time(
                    Value::Null,
                    arg,
                    name == "date_time",
                    (240.0, 160.0, 90.0, 24.0),
                    window,
                    cx,
                );
            }
            "schedule" => {
                let Some((strand, path, ins)) = first_block(&record, "WhenCron") else {
                    return;
                };
                let text = if arg.is_empty() {
                    ins["expression"]["value"].as_str().unwrap_or_default()
                } else {
                    arg
                };
                let location = json!({
                    "kind": "Field", "strand_id": strand, "index": path,
                    "field_id": "CronExpression", "path": [],
                });
                BlockDialog::Schedule(Picker::open_with(location, text))
            }
            "app_selector" | "launch_options" => {
                let Some((strand, path, ins)) = first_block(&record, "OpenApp") else {
                    return;
                };
                if name == "launch_options" {
                    BlockDialog::Launch(Options::open_for(&strand, path, &ins))
                } else {
                    let id = ins["id"].as_str().unwrap_or_default().to_owned();
                    BlockDialog::Apps(Selector::new(Target::Block { strand, path, id }, false))
                }
            }
            "signals" | "globals" => return self.block_menu_action(name, window, cx),
            "rename_signal" => BlockDialog::RenameSignal(RenameSignal {
                target: arg.to_owned(),
                macro_id: record["id"].as_str().unwrap_or_default().into(),
                text: arg.to_owned(),
                busy: false,
                error: String::new(),
            }),
            "variable" => data(DataKind::Variable, ""),
            "list" => data(DataKind::List, ""),
            "dict" => data(DataKind::Dict, ""),
            "rename_variable" => data(DataKind::Variable, arg),
            "signal_picker" => BlockDialog::Names(Names::new(NameKind::Signal, arg)),
            "set_value" => BlockDialog::SetValue(SetValue {
                target: arg.to_owned(),
                error: String::new(),
            }),
            "controller" | "native_ui" | "usb" => {
                let location = json!({"kind": "Field", "strand_id": "", "index": [], "field_id": "Value", "path": []});
                match name {
                    "controller" => return self.open_controllers(location, window, cx),
                    "native_ui" => {
                        let hint = Some(Hint {
                            app: arg.to_owned(),
                            ..Hint::default()
                        });
                        return self.open_native_ui(location, hint, window, cx);
                    }
                    _ => BlockDialog::Usb(Usb::new(
                        UsbTarget::Slot(location),
                        &json!({"kind": "Text", "value": arg}),
                    )),
                }
            }
            "model" => {
                let (strand, path, ins) = first_block(&record, "DetectObjectsInWindow")
                    .unwrap_or_else(|| (String::new(), json!([]), json!({})));
                let id = ins["id"].as_str().unwrap_or_default().to_owned();
                BlockDialog::Model(Models::new(BlockAt { strand, path, id }, &ins))
            }
            _ => return,
        };
        self.open_block_dialog(d, window, cx);
    }

    /// Opens these dialogs from the palette and the canvas's block buttons.
    pub(crate) fn watch_block_dialogs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.editor.clone() else {
            return;
        };
        let palette = editor.read(cx).palette.clone();
        let from_canvas = cx.subscribe_in(
            &editor,
            window,
            |shell, _, event: &CanvasEvent, window, cx| {
                if let CanvasEvent::PickRequested(request) = event {
                    shell.pick_slot(request, window, cx);
                } else if let CanvasEvent::PieceActionRequested { action, at } = event {
                    if action == "touchPaths" {
                        return shell.open_touch_paths(at, window, cx);
                    }
                    if action == "loadImage" {
                        return shell.open_image_file(at, window, cx);
                    }
                    let path = serde_json::to_value(&at.path).unwrap_or_default();
                    let id = at.instruction["id"].as_str().unwrap_or_default().to_owned();
                    let current = crate::editor::find_instruction(&shell.record["strands"], &id)
                        .cloned()
                        .unwrap_or_else(|| at.instruction.clone());
                    let d = match action.as_str() {
                        "pickApp" => BlockDialog::Apps(Selector::new(
                            Target::Block {
                                strand: at.strand.clone(),
                                path,
                                id,
                            },
                            current["type"] == "CloseApp",
                        )),
                        "launchOptions" => {
                            BlockDialog::Launch(Options::open_for(&at.strand, path, &current))
                        }
                        "pickUsb" => BlockDialog::Usb(Usb::new(
                            UsbTarget::Block(BlockAt {
                                strand: at.strand.clone(),
                                path,
                                id,
                            }),
                            &current["pattern"],
                        )),
                        "pickModel" => BlockDialog::Model(Models::new(
                            BlockAt {
                                strand: at.strand.clone(),
                                path,
                                id,
                            },
                            &current,
                        )),
                        _ => return,
                    };
                    shell.open_block_dialog(d, window, cx);
                }
            },
        );
        let from_palette = cx.subscribe_in(
            &palette,
            window,
            |shell, palette, event: &PaletteEvent, window, cx| {
                let data = |kind, rename: &str| {
                    BlockDialog::DataName(DataName {
                        kind,
                        rename: rename.into(),
                        error: String::new(),
                        busy: false,
                    })
                };
                let d = match event {
                    PaletteEvent::KeyCaptureRequested => {
                        return shell.request("start_standalone_key_capture", json!({}), cx);
                    }
                    PaletteEvent::Action(action) => match action.as_str() {
                        "makeVariable" => data(DataKind::Variable, ""),
                        "makeList" => data(DataKind::List, ""),
                        "makeDict" => data(DataKind::Dict, ""),
                        "makeGlobal" => {
                            let mut names = Names::new(NameKind::Global, "");
                            names.creating = true;
                            BlockDialog::Names(names)
                        }
                        _ => return,
                    },
                    PaletteEvent::CollectionShown {
                        noun,
                        name,
                        visible,
                    } => {
                        if let Some((command, args)) = crate::editor::toggle_collection(
                            &shell.record,
                            noun,
                            name,
                            *visible,
                            palette.read(cx).state.width,
                        ) {
                            shell.request(command, args, cx);
                        }
                        return;
                    }
                    PaletteEvent::RenameVariableRequested(name) => data(DataKind::Variable, name),
                    PaletteEvent::SetVariableValueRequested(name) => {
                        BlockDialog::SetValue(SetValue {
                            target: name.clone(),
                            error: String::new(),
                        })
                    }
                    PaletteEvent::DeleteVariableRequested(name) => {
                        return shell.request("delete_variable", json!({"name": name}), cx);
                    }
                    _ => return,
                };
                shell.open_block_dialog(d, window, cx);
            },
        );
        self.block.subscriptions = vec![from_canvas, from_palette];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_names_and_frames() {
        assert!(opens("schedule:*/5 * * * *"));
        assert!(opens("signals"));
        assert!(!opens("library"));
        let record = json!({"strands": [
            {"id": "a", "instructions": [{"id": "s", "type": "WhenRan"}, {"id": "o", "type": "OpenApp"}]}
        ]});
        let (strand, path, ins) = first_block(&record, "OpenApp").unwrap();
        assert_eq!((strand.as_str(), ins["id"].as_str()), ("a", Some("o")));
        assert_eq!(path, json!([{"index": 1}]));
        let state = json!({"current_macro": {"signals": ["done", "ready"]}});
        let signals = spec(
            &BlockDialog::Signals {
                error: String::new(),
            },
            "",
            &state,
            (1256.0, 886.0),
            None,
        );
        // An intro line (estimated without a kit), two rows and New signal, 10 apart.
        assert_eq!(signals.content_height, 17.0 + 82.0 + 38.0 + 20.0);
        let data = spec(
            &BlockDialog::DataName(DataName {
                kind: DataKind::Variable,
                rename: String::new(),
                error: String::new(),
                busy: false,
            }),
            "",
            &state,
            (1256.0, 886.0),
            None,
        );
        assert_eq!(
            (data.title.as_str(), data.width, data.content_height),
            ("Make a Variable", 444.0, 59.0)
        );
        let apps = spec(
            &BlockDialog::Apps(Selector::new(
                Target::Slot {
                    location: json!({}),
                    kind: "window".into(),
                },
                false,
            )),
            "",
            &state,
            (1256.0, 886.0),
            None,
        );
        assert_eq!((apps.width, apps.content_height), (640.0, 536.0));
    }
}
