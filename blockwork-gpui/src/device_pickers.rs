//! ControllerPickerDialog, UsbDeviceDialog, DetectionModelDialog and
//! NativeUiPickerDialog: the pickers that list what the daemon finds and
//! write the choice into a slot or a block.

use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use blockstitch_gpui::controls::{ControlEvent, Kit};
use blockstitch_gpui::list_scroll::ListScroll;
use blockstitch_view::controls::{Button, Control};
use blockwork_client::i18n::translate;
use gpui::{Context, PathPromptOptions, Window, div, prelude::*, px};
use serde_json::{Value, json};

use crate::Shell;
use crate::block_dialogs::{BlockDialog, Wait, label, line, wrapped_height};
use crate::data_dialogs::{BUTTON, FIELD};
use crate::dialog_controls::{button, field};
use crate::page_controls::combo;
use crate::screen_picker::Request;

/// A dialog's height is `min(preferred, window height - 32)`; this is its
/// content's share with a one-line title and a footer.
pub fn fixed_content(preferred: f64, wh: f64) -> f64 {
    (preferred.min(wh - 32.0) - 58.0 - 4.0 - 6.0 - 64.0).max(0.0)
}

/// BlockCatalog's `defaultDetector`.
const DEFAULT_DETECTOR: &str = "http://127.0.0.1:8765/detect";

/// A number as JavaScript prints it: no `.0` on whole numbers.
fn js_number(v: &Value) -> String {
    match v.as_f64() {
        Some(f) if f.fract() == 0.0 => format!("{}", f as i64),
        Some(f) => f.to_string(),
        None => s(v).to_owned(),
    }
}

fn text_value(text: &str) -> Value {
    json!({"kind": "Text", "value": text})
}

fn s(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

/// Tells one open dialog's timers and replies from a later one's.
fn next_serial() -> u64 {
    static SERIAL: AtomicU64 = AtomicU64::new(1);
    SERIAL.fetch_add(1, Ordering::Relaxed)
}

/// A block a dialog writes into: its strand, path and id.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct BlockAt {
    pub strand: String,
    pub path: Value,
    pub id: String,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Controllers {
    pub location: Value,
    pub macro_id: String,
    pub list: Vec<Value>,
    pub error: String,
    pub busy: bool,
    pub serial: u64,
}

impl Controllers {
    pub fn new(location: Value, macro_id: &str) -> Self {
        Self {
            location,
            macro_id: macro_id.into(),
            list: vec![],
            error: String::new(),
            busy: true,
            serial: next_serial(),
        }
    }

    /// Two connected controllers with one profile can't be told apart.
    pub fn ambiguous(&self, profile: &str) -> bool {
        self.list.iter().filter(|c| c["profile"] == profile).count() > 1
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum UsbTarget {
    /// A reporter's slot: `edit_value_field`.
    Slot(Value),
    /// A trigger's pattern: `edit_instruction`.
    Block(BlockAt),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Usb {
    pub target: UsbTarget,
    /// What the block matches now, if it's plain text.
    pub current: String,
    pub devices: Vec<Value>,
    pub error: String,
    pub loaded: bool,
    pub serial: u64,
}

/// A device's name holds the pattern, or its ids are it.
pub fn usb_matches(device: &Value, pattern: &str) -> bool {
    let p = pattern.to_lowercase();
    s(&device["name"]).to_lowercase().contains(&p) || s(&device["ids"]).contains(&p)
}

impl Usb {
    pub fn new(target: UsbTarget, pattern: &Value) -> Self {
        let current = if pattern["kind"] == "Text" {
            s(&pattern["value"]).trim().to_owned()
        } else {
            String::new()
        };
        Self {
            target,
            current,
            devices: vec![],
            error: String::new(),
            loaded: false,
            serial: next_serial(),
        }
    }

    pub fn current_plugged_in(&self) -> bool {
        self.current.is_empty() || self.devices.iter().any(|d| usb_matches(d, &self.current))
    }

    /// What using `pattern` sends; `current` is the trigger block as it is now.
    pub fn write(&self, pattern: &str, current: Option<&Value>) -> Option<(&'static str, Value)> {
        match &self.target {
            UsbTarget::Slot(location) => Some((
                "edit_value_field",
                json!({"location": location, "text": pattern}),
            )),
            UsbTarget::Block(at) => {
                let mut updated = current?.clone();
                updated["pattern"] = text_value(pattern);
                Some((
                    "edit_instruction",
                    json!({"strandId": at.strand, "path": at.path, "instruction": updated}),
                ))
            }
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Models {
    pub block: BlockAt,
    /// The block has its own search region.
    pub has_region: bool,
    pub list: Vec<Value>,
    pub busy: bool,
    pub error: String,
}

impl Models {
    pub fn new(block: BlockAt, instruction: &Value) -> Self {
        Self {
            block,
            has_region: !s(&instruction["region"]).is_empty(),
            list: vec![],
            busy: false,
            error: String::new(),
        }
    }

    /// `setBlockDetector`: the model, and its training region if the block has none.
    pub fn write(&self, id: &str, current: &Value) -> (&'static str, Value) {
        let region = self
            .list
            .iter()
            .find(|m| m["id"] == id)
            .map(|m| s(&m["capture_region"]))
            .unwrap_or_default();
        set_detector(&self.block, current, id, region)
    }
}

pub fn set_detector(
    at: &BlockAt,
    current: &Value,
    id: &str,
    region: &str,
) -> (&'static str, Value) {
    let mut updated = current.clone();
    updated["detector"] = text_value(id);
    if !region.is_empty() && s(&updated["region"]).is_empty() {
        updated["region"] = region.into();
    }
    (
        "edit_instruction",
        json!({"strandId": at.strand, "path": at.path, "instruction": updated}),
    )
}

/// A canned reply for a picker's daemon call, for captures:
/// `BLOCKWORK_GPUI_DEVICES` names a JSON object of `{command: {data} or {error}}`.
pub fn fixture(command: &str) -> Option<Value> {
    let path = std::env::var_os("BLOCKWORK_GPUI_DEVICES")?;
    let all: Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
    all.get(command).cloned()
}

#[derive(Debug, Clone, PartialEq)]
pub struct NativeUi {
    pub location: Value,
    pub macro_id: String,
    pub apps: Vec<String>,
    pub app: Option<usize>,
    pub nodes: Vec<Value>,
    pub error: String,
    pub notice: String,
    pub busy: bool,
    pub searched: bool,
    pub serial: u64,
    /// An app to search once the list arrives.
    pub wanted: Option<String>,
    /// The name filter it opened with.
    pub seed: String,
}

/// What the screen pick hands the list: `{app, name, notice}`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Hint {
    pub app: String,
    pub name: String,
    pub notice: String,
}

impl NativeUi {
    pub fn new(location: Value, macro_id: &str, hint: Option<Hint>) -> Self {
        let hint = hint.unwrap_or_default();
        Self {
            location,
            macro_id: macro_id.into(),
            apps: vec![],
            app: None,
            nodes: vec![],
            error: String::new(),
            notice: hint.notice,
            busy: true,
            searched: false,
            serial: next_serial(),
            wanted: Some(hint.app).filter(|a| !a.is_empty()),
            seed: hint.name,
        }
    }

    /// The `native_ui_inspect` selector for the chosen app and `name`.
    pub fn selector(&self, name: &str) -> Option<String> {
        let app = self.apps.get(self.app?)?;
        Some(json!({"scope": "App", "app": app, "name": name.trim()}).to_string())
    }

    /// The app list arrived: pick the wanted app, if listed. True to search it.
    pub fn take_apps(&mut self, apps: Vec<String>) -> bool {
        self.apps = apps;
        self.app = None;
        let Some(wanted) = self.wanted.take() else {
            return false;
        };
        self.app = self.apps.iter().position(|a| *a == wanted);
        self.app.is_some()
    }
}

/// A node's three lines: its name, where it is and its selector text.
pub fn node_lines(locale: &str, node: &Value) -> (String, String, String) {
    let t = |s| translate(locale, "NativeUiPickerDialog", s);
    let role = s(&node["role"]);
    let name = match s(&node["name"]) {
        "" => t("Unnamed %1").replace("%1", if role.is_empty() { t("element") } else { role }),
        name => name.to_owned(),
    };
    let mut place = role.to_owned();
    if !s(&node["window"]).is_empty() {
        place = format!("{place} \u{b7} {}", s(&node["window"]));
    }
    if node["enabled"] != true {
        place = format!("{place} \u{b7} {}", t("disabled"));
    }
    (name, place, s(&node["text"]).to_owned())
}

/// The macro changed or a recording runs: why a slot can't be written.
fn write_problem(
    shell: &Shell,
    macro_id: &str,
    changed: &'static str,
    context: &str,
) -> Option<String> {
    if shell.record["id"] != macro_id {
        return Some(translate(shell.locale(), context, changed).to_owned());
    }
    if crate::header::recording_busy(&shell.state_json) {
        return Some(
            translate(
                shell.locale(),
                context,
                "Stop recording before changing this input.",
            )
            .to_owned(),
        );
    }
    None
}

/// The open dialog's content height, given a kit to measure with.
pub fn content_height(d: &BlockDialog, kit: &Kit, locale: &str, width: f64, wh: f64) -> f64 {
    let wrapped = |context: &str, text: &str, size: f64| {
        wrapped_height(kit, translate(locale, context, text), size, width)
    };
    let sum =
        |parts: &[f64], gap: f64| parts.iter().sum::<f64>() + gap * (parts.len().max(1) - 1) as f64;
    match d {
        BlockDialog::Controller(_) => fixed_content(520.0, wh),
        BlockDialog::NativeUi(_) => fixed_content(620.0, wh),
        BlockDialog::Usb(u) => {
            let t = "UsbDeviceDialog";
            let l12 = line(kit, 12.0, 400);
            let mut parts = vec![wrapped(
                t,
                "Pick a device that's plugged in. The block matches it by its vendor:product id, so it keeps working on any USB port.",
                12.0,
            )];
            if !u.current.is_empty() && u.loaded && !u.current_plugged_in() {
                parts.push(56.0);
            }
            if !u.loaded {
                parts.push(l12);
            }
            if !u.error.is_empty() {
                parts.push(wrapped_height(kit, &u.error, 12.0, width));
            }
            if u.loaded && u.error.is_empty() && u.devices.is_empty() {
                parts.push(wrapped(
                    t,
                    "No USB devices are plugged in. Plug one in and it shows up here.",
                    12.0,
                ));
            }
            if !u.devices.is_empty() {
                parts.push(usb_list_height(u.devices.len()));
            }
            // The custom row is as tall as its Use button.
            parts.extend([BUTTON, l12, BUTTON]);
            sum(&parts, 10.0)
        }
        BlockDialog::Model(m) => {
            let t = "DetectionModelDialog";
            let l12 = line(kit, 12.0, 400);
            let mut parts = vec![wrapped(
                t,
                "Models run inside Blockwork. Pick one, add your own .onnx file, or point the block at a detector running on this computer.",
                12.0,
            )];
            parts.extend(m.list.iter().map(|_| 56.0));
            if m.busy {
                parts.push(l12);
            }
            if !m.error.is_empty() {
                parts.push(wrapped_height(kit, &m.error, 12.0, width));
            }
            // The custom row is as tall as its Use button.
            parts.extend([BUTTON, l12, BUTTON]);
            sum(&parts, 10.0)
        }
        _ => 0.0,
    }
}

fn usb_list_height(n: usize) -> f64 {
    let n = n as f64;
    (n * 56.0 + 8.0 * (n - 1.0).max(0.0)).min(300.0)
}

impl Shell {
    pub(crate) fn open_controllers(
        &mut self,
        location: Value,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let macro_id = s(&self.record["id"]).to_owned();
        self.open_block_dialog(
            BlockDialog::Controller(Controllers::new(location, &macro_id)),
            window,
            cx,
        );
    }

    pub(crate) fn open_native_ui(
        &mut self,
        location: Value,
        hint: Option<Hint>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let macro_id = s(&self.record["id"]).to_owned();
        self.open_block_dialog(
            BlockDialog::NativeUi(NativeUi::new(location, &macro_id, hint)),
            window,
            cx,
        );
    }

    /// The daemon calls a picker makes as it opens.
    pub(crate) fn start_device_picker(&mut self, d: &BlockDialog, cx: &mut Context<Self>) {
        match d {
            BlockDialog::Controller(c) => self.block_call(
                "list_game_controllers",
                json!({}),
                Wait::Controllers(c.serial),
                cx,
            ),
            BlockDialog::Usb(u) => {
                self.block_call(
                    "list_usb_devices",
                    json!({}),
                    Wait::UsbDevices(u.serial),
                    cx,
                );
                self.poll_usb(u.serial, cx);
            }
            BlockDialog::Model(_) => self.block_call("list_models", json!({}), Wait::Models, cx),
            BlockDialog::NativeUi(n) => self.block_call(
                "native_ui_applications",
                json!({}),
                Wait::NativeApps(n.serial),
                cx,
            ),
            _ => {}
        }
    }

    /// Devices come and go while the USB list is open, so ask again every 2 s.
    fn poll_usb(&mut self, serial: u64, cx: &mut Context<Self>) {
        cx.spawn(async move |shell, cx| {
            loop {
                cx.background_executor().timer(Duration::from_secs(2)).await;
                let open = shell.update(cx, |shell, cx| {
                    let open = matches!(shell.block_dialog(), Some(BlockDialog::Usb(u)) if u.serial == serial);
                    if open {
                        shell.block_call("list_usb_devices", json!({}), Wait::UsbDevices(serial), cx);
                    }
                    open
                });
                if !matches!(open, Ok(true)) {
                    break;
                }
            }
        })
        .detach();
    }

    /// Replies to the calls above; false for waits that aren't theirs.
    pub(crate) fn device_reply(
        &mut self,
        wait: &Wait,
        data: Option<Value>,
        error: Option<String>,
        cx: &mut Context<Self>,
    ) -> bool {
        let list = |data: &Option<Value>| {
            data.as_ref()
                .and_then(Value::as_array)
                .cloned()
                .unwrap_or_default()
        };
        match (wait, self.block_dialog_mut()) {
            (Wait::Controllers(serial), Some(BlockDialog::Controller(c)))
                if c.serial == *serial =>
            {
                c.busy = false;
                c.list = list(&data);
                c.error = error.unwrap_or_default();
            }
            (Wait::UsbDevices(serial), Some(BlockDialog::Usb(u))) if u.serial == *serial => {
                u.loaded = true;
                match error {
                    None => {
                        u.devices = list(&data);
                        u.error.clear();
                    }
                    Some(error) => {
                        u.devices.clear();
                        u.error = error;
                    }
                }
            }
            (Wait::Models, Some(BlockDialog::Model(m))) => match error {
                None => m.list = list(&data),
                Some(error) => m.error = error,
            },
            (Wait::ModelInstalled(id), Some(BlockDialog::Model(m))) => {
                m.busy = false;
                let id = data
                    .as_ref()
                    .and_then(Value::as_str)
                    .map_or(id.clone(), str::to_owned);
                match error {
                    None if !id.is_empty() => self.use_model(&id, cx),
                    error => m.error = error.unwrap_or_default(),
                }
            }
            (Wait::NativeApps(serial), Some(BlockDialog::NativeUi(n))) if n.serial == *serial => {
                n.busy = false;
                n.error = error.unwrap_or_default();
                let apps = list(&data)
                    .iter()
                    .filter_map(|a| a.as_str().map(str::to_owned))
                    .collect();
                if n.take_apps(apps) {
                    self.inspect_native(cx);
                }
            }
            (Wait::NativeNodes(serial), Some(BlockDialog::NativeUi(n))) if n.serial == *serial => {
                n.busy = false;
                n.searched = true;
                n.nodes = list(&data);
                n.error = error.unwrap_or_default();
            }
            (
                Wait::Controllers(_)
                | Wait::UsbDevices(_)
                | Wait::Models
                | Wait::ModelInstalled(_)
                | Wait::NativeApps(_)
                | Wait::NativeNodes(_),
                _,
            ) => {}
            _ => return false,
        }
        true
    }

    /// `inspect`: the chosen app's elements matching the name filter.
    fn inspect_native(&mut self, cx: &mut Context<Self>) {
        let filter = self
            .block
            .controls
            .as_ref()
            .and_then(|c| c.text("bd:native:filter", cx));
        let Some(BlockDialog::NativeUi(n)) = self.block_dialog_mut() else {
            return;
        };
        let filter = filter.unwrap_or_else(|| n.seed.clone());
        let Some(selector) = n.selector(&filter) else {
            return;
        };
        n.serial = next_serial();
        n.busy = true;
        n.nodes.clear();
        n.error.clear();
        let serial = n.serial;
        self.block_call(
            "native_ui_inspect",
            json!({"selector": selector}),
            Wait::NativeNodes(serial),
            cx,
        );
    }

    fn use_model(&mut self, id: &str, cx: &mut Context<Self>) {
        let Some(BlockDialog::Model(m)) = self.block_dialog().cloned() else {
            return;
        };
        if let Some(current) = crate::editor::find_instruction(&self.record["strands"], &m.block.id)
        {
            let (command, args) = m.write(id, current);
            self.request(command, args, cx);
        }
        self.close_dialog(cx);
    }

    fn use_usb(&mut self, pattern: &str, cx: &mut Context<Self>) {
        let Some(BlockDialog::Usb(u)) = self.block_dialog().cloned() else {
            return;
        };
        let current = match &u.target {
            UsbTarget::Block(at) => {
                crate::editor::find_instruction(&self.record["strands"], &at.id)
            }
            UsbTarget::Slot(_) => None,
        };
        if let Some((command, args)) = u.write(pattern, current) {
            self.request(command, args, cx);
        }
        self.close_dialog(cx);
    }

    /// Writes a selector or profile into a slot, or says why it can't.
    fn put_slot_text(
        &mut self,
        location: &Value,
        text: &str,
        macro_id: &str,
        context: &'static str,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let changed = match context {
            "ControllerPickerDialog" => "The macro changed. Reopen the controller picker.",
            _ => "The macro changed. Pick the element again.",
        };
        if let Some(problem) = write_problem(self, macro_id, changed, context) {
            return Err(problem);
        }
        self.request(
            "put_value",
            json!({"location": location, "value": text_value(text)}),
            cx,
        );
        Ok(())
    }

    pub(crate) fn device_control(
        &mut self,
        page: &str,
        control: &str,
        event: &ControlEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let clicked = *event == ControlEvent::Clicked;
        match (page, control) {
            ("ctrl", "refresh") if clicked => {
                if let Some(BlockDialog::Controller(c)) = self.block_dialog_mut() {
                    c.serial = next_serial();
                    c.busy = true;
                    let serial = c.serial;
                    self.block_call(
                        "list_game_controllers",
                        json!({}),
                        Wait::Controllers(serial),
                        cx,
                    );
                }
            }
            ("ctrl", choice) if clicked => {
                let Some(BlockDialog::Controller(c)) = self.block_dialog().cloned() else {
                    return;
                };
                let profile = match choice.strip_prefix("use:") {
                    Some(i) => match i.parse::<usize>().ok().and_then(|i| c.list.get(i)) {
                        Some(row) => s(&row["profile"]).to_owned(),
                        None => return,
                    },
                    None if choice == "any" => String::new(),
                    None => return,
                };
                match self.put_slot_text(
                    &c.location,
                    &profile,
                    &c.macro_id,
                    "ControllerPickerDialog",
                    cx,
                ) {
                    Ok(()) => self.close_dialog(cx),
                    Err(problem) => {
                        if let Some(BlockDialog::Controller(c)) = self.block_dialog_mut() {
                            c.error = problem;
                        }
                    }
                }
            }
            ("usb", "refresh") if clicked => {
                if let Some(BlockDialog::Usb(u)) = self.block_dialog() {
                    let serial = u.serial;
                    self.block_call("list_usb_devices", json!({}), Wait::UsbDevices(serial), cx);
                }
            }
            ("usb", "any") if clicked => self.use_usb("", cx),
            ("usb", "keep") if clicked => self.close_dialog(cx),
            ("usb", "custom") | ("usb", "use_custom") => {
                if matches!(event, ControlEvent::Edited(_)) {
                    return self.refresh_block_dialog(cx);
                }
                if clicked || *event == ControlEvent::Accepted {
                    let text = self.block_text("bd:usb:custom", cx);
                    if !text.trim().is_empty() {
                        self.use_usb(text.trim(), cx);
                    }
                }
            }
            ("usb", choice) if clicked => {
                let Some(BlockDialog::Usb(u)) = self.block_dialog().cloned() else {
                    return;
                };
                if let Some(device) = choice
                    .strip_prefix("use:")
                    .and_then(|i| i.parse::<usize>().ok())
                    .and_then(|i| u.devices.get(i))
                {
                    self.use_usb(s(&device["ids"]), cx);
                }
            }
            ("model", "community") if clicked => {
                let Some(BlockDialog::Model(m)) = self.block_dialog().cloned() else {
                    return;
                };
                self.close_dialog(cx);
                self.open_community_models(m.block, window, cx);
            }
            ("model", "file") if clicked => self.add_model_file(cx),
            ("model", "local") | ("model", "use_local") => {
                if matches!(event, ControlEvent::Edited(_)) {
                    return;
                }
                if clicked || *event == ControlEvent::Accepted {
                    let text = self.block_text("bd:model:local", cx);
                    if !text.trim().is_empty() {
                        self.use_model(text.trim(), cx);
                    }
                }
            }
            ("model", choice) if clicked => {
                let Some(BlockDialog::Model(m)) = self.block_dialog().cloned() else {
                    return;
                };
                let Some(row) = choice
                    .strip_prefix("use:")
                    .and_then(|i| i.parse::<usize>().ok())
                    .and_then(|i| m.list.get(i))
                else {
                    return;
                };
                let id = s(&row["id"]).to_owned();
                if row["installed"] == true {
                    self.use_model(&id, cx);
                } else if let Some(BlockDialog::Model(m)) = self.block_dialog_mut() {
                    m.busy = true;
                    m.error.clear();
                    self.block_call(
                        "download_model",
                        json!({"id": id}),
                        Wait::ModelInstalled(id.clone()),
                        cx,
                    );
                }
            }
            ("native", "app") => {
                if let ControlEvent::Selected(i) = event {
                    if let Some(BlockDialog::NativeUi(n)) = self.block_dialog_mut() {
                        n.app = Some(*i);
                    }
                    self.inspect_native(cx);
                }
            }
            ("native", "filter") if *event == ControlEvent::Accepted => self.inspect_native(cx),
            ("native", "refresh") if clicked => {
                if let Some(BlockDialog::NativeUi(n)) = self.block_dialog_mut() {
                    n.serial = next_serial();
                    n.busy = true;
                    let serial = n.serial;
                    self.block_call(
                        "native_ui_applications",
                        json!({}),
                        Wait::NativeApps(serial),
                        cx,
                    );
                }
            }
            ("native", "screen") if clicked => {
                let Some(BlockDialog::NativeUi(n)) = self.block_dialog().cloned() else {
                    return;
                };
                self.close_dialog(cx);
                self.queue_pick(
                    Request::Element {
                        location: n.location,
                    },
                    cx,
                );
            }
            ("native", choice) if clicked => {
                let Some(BlockDialog::NativeUi(n)) = self.block_dialog().cloned() else {
                    return;
                };
                let Some(node) = choice
                    .strip_prefix("use:")
                    .and_then(|i| i.parse::<usize>().ok())
                    .and_then(|i| n.nodes.get(i))
                else {
                    return;
                };
                match self.put_slot_text(
                    &n.location,
                    s(&node["text"]),
                    &n.macro_id,
                    "NativeUiPickerDialog",
                    cx,
                ) {
                    Ok(()) => self.close_dialog(cx),
                    Err(problem) => {
                        if let Some(BlockDialog::NativeUi(n)) = self.block_dialog_mut() {
                            n.error = problem;
                        }
                    }
                }
            }
            _ => return,
        }
        self.refresh_block_dialog(cx);
    }

    fn block_text(&self, key: &str, cx: &Context<Self>) -> String {
        self.block
            .controls
            .as_ref()
            .and_then(|c| c.text(key, cx))
            .unwrap_or_default()
    }

    /// Add a .onnx file...: imports it, then uses it.
    fn add_model_file(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some(
                translate(
                    self.locale(),
                    "DetectionModelDialog",
                    "Add a detection model",
                )
                .into(),
            ),
        });
        cx.spawn(async move |shell, cx| {
            if let Ok(Ok(Some(paths))) = picked.await
                && let Some(path) = paths.first()
            {
                let path = path.to_string_lossy().into_owned();
                let _ = shell.update(cx, |shell, cx| {
                    if let Some(BlockDialog::Model(m)) = shell.block_dialog_mut() {
                        m.error.clear();
                        shell.block_call(
                            "import_model",
                            json!({"path": path}),
                            Wait::ModelInstalled(String::new()),
                            cx,
                        );
                    }
                });
            }
        })
        .detach();
    }

    pub(crate) fn device_body(
        &mut self,
        d: BlockDialog,
        width: f64,
        height: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        match d {
            BlockDialog::Controller(c) => self.controllers_body(c, width, height, window, cx),
            BlockDialog::Usb(u) => self.usb_body(u, width, window, cx),
            BlockDialog::Model(m) => self.models_body(m, width, window, cx),
            BlockDialog::NativeUi(n) => self.native_body(n, width, height, window, cx),
            _ => div(),
        }
    }

    fn btn(
        &mut self,
        key: &str,
        b: Button,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::AnyElement {
        self.block_control_widget(key, Control::Button(b), None, window, cx)
    }

    fn controllers_body(
        &mut self,
        c: Controllers,
        width: f64,
        height: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |s: &str| translate(&locale, "ControllerPickerDialog", s).to_owned();
        let refresh = Button {
            enabled: !c.busy,
            ..button(t("Refresh"), "")
        };
        let refresh = self.btn("bd:ctrl:refresh", refresh, window, cx);
        let any = self.btn(
            "bd:ctrl:any",
            button(t("Any single controller"), ""),
            window,
            cx,
        );
        let mut list = div().flex().flex_col().gap(px(8.0));
        for (i, row) in c.list.iter().enumerate() {
            let profile = s(&row["profile"]);
            let ambiguous = c.ambiguous(profile);
            let choose = Button {
                enabled: !ambiguous,
                ..button(t("Choose"), "")
            };
            let choose = self.btn(&format!("bd:ctrl:use:{i}"), choose, window, cx);
            let (detail, tone) = if ambiguous {
                (t("Identical profiles connected; unplug one."), "warning")
            } else {
                (profile.to_owned(), "textDim")
            };
            list = list.child(
                card(&kit, "border")
                    .h(px(76.0))
                    .child(
                        // Qt's ColumnLayout default spacing.
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(5.0))
                            .child(elided(&kit, s(&row["name"]).to_owned(), 13.0, 700, "text"))
                            .child(elided(&kit, detail, 13.0, 400, tone)),
                    )
                    .child(choose),
            );
        }
        let mut column = div()
            .w(px(width as f32))
            .h(px(height as f32))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(label(&kit, t("Enable Controller input in Settings first. Profiles stay stable across reconnects; identical connected profiles cannot be distinguished safely."), 13.0, 400, "textDim"))
            .child(div().flex().gap(px(5.0)).child(refresh).child(any))
            .child(div().id("controllers").flex_1().min_h_0().list_scroll_y(window, cx).child(list));
        if !c.busy && c.list.is_empty() && c.error.is_empty() {
            column = column.child(label(
                &kit,
                t("No controllers connected."),
                13.0,
                400,
                "textDim",
            ));
        }
        if !c.error.is_empty() {
            column = column.child(label(&kit, c.error, 13.0, 400, "danger"));
        }
        column
    }

    fn usb_body(
        &mut self,
        u: Usb,
        width: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |s: &str| translate(&locale, "UsbDeviceDialog", s).to_owned();
        let note = |text: String, tone: &str| label(&kit, text, 12.0, 400, tone);
        let mut column = div()
            .w(px(width as f32))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(note(t("Pick a device that's plugged in. The block matches it by its vendor:product id, so it keeps working on any USB port."), "textDim"));
        if !u.current.is_empty() && u.loaded && !u.current_plugged_in() {
            let keep = self.btn("bd:usb:keep", button(t("Keep"), ""), window, cx);
            column = column.child(
                card(&kit, "warning")
                    .h(px(56.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(elided(&kit, u.current.clone(), 13.0, 600, "text"))
                            .child(label(
                                &kit,
                                t("Chosen now, but not plugged in"),
                                11.0,
                                400,
                                "warning",
                            )),
                    )
                    .child(keep),
            );
        }
        if !u.loaded {
            column = column.child(note(t("Looking for USB devices..."), "textDim"));
        }
        if !u.error.is_empty() {
            column = column.child(note(u.error.clone(), "danger"));
        }
        if u.loaded && u.error.is_empty() && u.devices.is_empty() {
            column = column.child(note(
                t("No USB devices are plugged in. Plug one in and it shows up here."),
                "textDim",
            ));
        }
        if !u.devices.is_empty() {
            let mut list = div().flex().flex_col().gap(px(8.0));
            for (i, device) in u.devices.iter().enumerate() {
                let chosen = !u.current.is_empty() && usb_matches(device, &u.current);
                let ids = s(&device["ids"]);
                let detail = match s(&device["maker"]) {
                    "" => t("id %1").replace("%1", ids),
                    maker => t("%1 \u{b7} id %2").replace("%1", maker).replace("%2", ids),
                };
                let use_it = self.btn(
                    &format!("bd:usb:use:{i}"),
                    button(if chosen { t("Chosen") } else { t("Use") }, ""),
                    window,
                    cx,
                );
                list = list.child(
                    card(&kit, if chosen { "accent" } else { "border" })
                        .h(px(56.0))
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .flex()
                                .flex_col()
                                .gap(px(2.0))
                                .child(elided(
                                    &kit,
                                    s(&device["name"]).to_owned(),
                                    13.0,
                                    600,
                                    "text",
                                ))
                                .child(elided(&kit, detail, 11.0, 400, "textDim")),
                        )
                        .child(use_it),
                );
            }
            column = column.child(
                div()
                    .id("usb-devices")
                    .h(px(usb_list_height(u.devices.len()) as f32))
                    .list_scroll_y(window, cx)
                    .child(list),
            );
        }
        let any = Button {
            enabled: !u.current.is_empty(),
            ..button(t("Any USB device"), "")
        };
        let any = self.btn("bd:usb:any", any, window, cx);
        let refresh = self.btn(
            "bd:usb:refresh",
            button(t("Refresh"), "refresh-cw"),
            window,
            cx,
        );
        column = column
            .child(
                div()
                    .h(px(BUTTON as f32))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .child(any)
                    .child(div().flex_1())
                    .child(refresh),
            )
            .child(label(
                &kit,
                t("Or part of a device's name or id"),
                12.0,
                400,
                "text",
            ));
        let typed = !self.block_text("bd:usb:custom", cx).trim().is_empty();
        let use_custom = Button {
            enabled: typed,
            ..button(t("Use"), "")
        };
        let use_w = kit
            .painter()
            .implicit_size(&Control::Button(use_custom.clone()))
            .0;
        let use_custom = self.btn("bd:usb:use_custom", use_custom, window, cx);
        let custom = self.block_control_widget(
            "bd:usb:custom",
            Control::Field(field("", "046d:c52b")),
            Some((width - 8.0 - use_w, FIELD)),
            window,
            cx,
        );
        column.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(custom)
                .child(use_custom),
        )
    }

    fn models_body(
        &mut self,
        m: Models,
        width: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |s: &str| translate(&locale, "DetectionModelDialog", s).to_owned();
        let mut column = div()
            .w(px(width as f32))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .child(label(&kit, t("Models run inside Blockwork. Pick one, add your own .onnx file, or point the block at a detector running on this computer."), 12.0, 400, "textDim"));
        for (i, model) in m.list.iter().enumerate() {
            let installed = model["installed"] == true;
            let downloadable = model["downloadable"] == true;
            let text = if installed {
                t("Use")
            } else if downloadable {
                t("Download %1 MB").replace("%1", &js_number(&model["megabytes"]))
            } else {
                t("Not published yet")
            };
            let act = Button {
                enabled: !m.busy && (installed || downloadable),
                ..button(text, "")
            };
            let act = self.btn(&format!("bd:model:use:{i}"), act, window, cx);
            let about = s(&model["about"]);
            let about = if !s(&model["capture_region"]).is_empty() && !m.has_region {
                t("%1 \u{b7} Uses its training region").replace("%1", about)
            } else {
                about.to_owned()
            };
            column = column.child(
                card(&kit, "border")
                    .h(px(56.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .flex()
                            .flex_col()
                            .gap(px(2.0))
                            .child(elided(&kit, s(&model["id"]).to_owned(), 13.0, 600, "text"))
                            .child(elided(&kit, about, 11.0, 400, "textDim")),
                    )
                    .child(act),
            );
        }
        if m.busy {
            column = column.child(label(&kit, t("Downloading..."), 12.0, 400, "textDim"));
        }
        // Qt shows this over the picker in its own box; here it stays beside the list.
        if !m.error.is_empty() {
            column = column.child(label(&kit, m.error.clone(), 12.0, 400, "danger"));
        }
        let community = Button {
            enabled: !m.busy,
            ..button(t("Browse Community models"), "globe")
        };
        let community = self.btn("bd:model:community", community, window, cx);
        let file = Button {
            enabled: !m.busy,
            ..button(t("Add a .onnx file..."), "folder-open")
        };
        let file = self.btn("bd:model:file", file, window, cx);
        column = column
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap(px(8.0))
                    .child(community)
                    .child(file),
            )
            .child(label(
                &kit,
                t("Or a detector on this computer"),
                12.0,
                400,
                "text",
            ));
        let typed = !self.block_text("bd:model:local", cx).trim().is_empty();
        let use_local = Button {
            enabled: typed,
            ..button(t("Use"), "")
        };
        let use_w = kit
            .painter()
            .implicit_size(&Control::Button(use_local.clone()))
            .0;
        let use_local = self.btn("bd:model:use_local", use_local, window, cx);
        let placeholder = DEFAULT_DETECTOR;
        let local = self.block_control_widget(
            "bd:model:local",
            Control::Field(field("", placeholder)),
            Some((width - 8.0 - use_w, FIELD)),
            window,
            cx,
        );
        column.child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(local)
                .child(use_local),
        )
    }

    fn native_body(
        &mut self,
        n: NativeUi,
        width: f64,
        height: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |s: &str| translate(&locale, "NativeUiPickerDialog", s).to_owned();
        let mut column = div()
            .w(px(width as f32))
            .h(px(height as f32))
            .flex()
            .flex_col()
            .gap(px(10.0));
        if !n.notice.is_empty() {
            column = column.child(label(&kit, n.notice.clone(), 13.0, 400, "warning"));
        }
        let refresh = Button {
            enabled: !n.busy,
            ..button(t("Refresh"), "refresh-cw")
        };
        let refresh_w = kit
            .painter()
            .implicit_size(&Control::Button(refresh.clone()))
            .0;
        let refresh = self.btn("bd:native:refresh", refresh, window, cx);
        let screen = button(t("Pick on screen"), "scan");
        let screen_w = kit
            .painter()
            .implicit_size(&Control::Button(screen.clone()))
            .0;
        let screen = self.btn("bd:native:screen", screen, window, cx);
        let mut apps = combo(n.apps.clone(), n.app.unwrap_or(usize::MAX), !n.busy);
        if let Control::Combo(c) = &mut apps {
            c.placeholder_text = t("Choose an app");
        }
        let apps = self.block_control_widget(
            "bd:native:app",
            apps,
            Some((width - refresh_w - screen_w - 10.0, BUTTON)),
            window,
            cx,
        );
        let filter = Control::Field(blockstitch_view::controls::Field {
            enabled: n.app.is_some(),
            ..field(n.seed.clone(), t("Filter by name, then press Enter"))
        });
        let filter =
            self.block_control_widget("bd:native:filter", filter, Some((width, FIELD)), window, cx);
        column = column
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .child(apps)
                    .child(refresh)
                    .child(screen),
            )
            .child(filter);
        let mut list = div().flex().flex_col().gap(px(6.0));
        for (i, node) in n.nodes.iter().enumerate() {
            let unique = node["matches"] == 1;
            let (name, place, text) = node_lines(&locale, node);
            let use_it = Button {
                primary: unique,
                ..button(t("Use"), "")
            };
            let use_it = self.btn(&format!("bd:native:use:{i}"), use_it, window, cx);
            let mut lines = div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .gap(px(3.0))
                .child(elided(&kit, name, 13.0, 700, "text"))
                .child(elided(&kit, place, 13.0, 400, "textDim"))
                .child(
                    elided(&kit, text, 11.0, 400, "textDim")
                        .font_family(blockstitch_gpui::label::mono_family()),
                );
            if !unique {
                lines = lines.child(label(
                    &kit,
                    t("%1 elements look the same as this one, so a block can't tell them apart.")
                        .replace("%1", &node["matches"].to_string()),
                    13.0,
                    400,
                    "warning",
                ));
            }
            list = list.child(card(&kit, "border").child(lines).child(use_it));
        }
        column = column.child(
            div()
                .id("native-nodes")
                .flex_1()
                .min_h_0()
                .list_scroll_y(window, cx)
                .child(list),
        );
        let dim = |text: String| label(&kit, text, 13.0, 400, "textDim");
        if n.nodes.len() >= 100 {
            column = column.child(label(&kit, t("Showing the first 100 matches. Narrow the name filter for more specific results."), 13.0, 400, "warning"));
        }
        if n.busy {
            column = column.child(dim(t("Searching…")));
        }
        if !n.busy && n.searched && n.nodes.is_empty() && n.error.is_empty() {
            column = column.child(dim(t("No matching elements.")));
        }
        if !n.busy && n.app.is_none() && n.error.is_empty() {
            column = column.child(dim(t(
                "Choose the app the element is in. Password fields are never listed.",
            )));
        }
        if !n.error.is_empty() {
            column = column.child(label(&kit, n.error.clone(), 13.0, 400, "danger"));
        }
        column
    }
}

/// A list row: the raised panel with a border, 10 px in.
fn card(kit: &Kit, border: &str) -> gpui::Div {
    div()
        .w_full()
        .flex_none()
        .rounded(px(6.0))
        .bg(kit.c("panelRaised"))
        .border_1()
        .border_color(kit.c(border))
        // Qt's 10 px margin counts from the outer edge, border included.
        .p(px(9.0))
        .flex()
        .items_center()
        .gap(px(10.0))
}

/// One line, cut short with an ellipsis.
fn elided(kit: &Kit, text: String, size: f64, weight: u16, tone: &str) -> gpui::Div {
    label(kit, text, size, weight, tone)
        .w_full()
        .overflow_hidden()
        .whitespace_nowrap()
        .text_ellipsis()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn controllers_with_one_profile_are_ambiguous() {
        let mut c = Controllers::new(json!({}), "m");
        c.list = vec![
            json!({"name": "Pad", "profile": "a"}),
            json!({"name": "Pad", "profile": "a"}),
            json!({"name": "Stick", "profile": "b"}),
        ];
        assert!(c.ambiguous("a"));
        assert!(!c.ambiguous("b"));
        assert!(c.busy);
    }

    #[test]
    fn usb_matches_names_and_ids() {
        let device = json!({"name": "Logitech Receiver", "ids": "046d:c52b", "maker": "Logitech"});
        assert!(usb_matches(&device, "receiver"));
        assert!(usb_matches(&device, "046d:c52b"));
        assert!(!usb_matches(&device, "1234"));
        let mut u = Usb::new(
            UsbTarget::Slot(json!({"field_id": "Value"})),
            &json!({"kind": "Text", "value": " 1234:5678 "}),
        );
        assert_eq!(u.current, "1234:5678");
        assert!(!u.current_plugged_in());
        u.devices = vec![json!({"name": "Thing", "ids": "1234:5678"})];
        assert!(u.current_plugged_in());
        let (command, args) = u.write("046d:c52b", None).unwrap();
        assert_eq!(command, "edit_value_field");
        assert_eq!(args["text"], "046d:c52b");
        assert_eq!(args["location"]["field_id"], "Value");
        let any = Usb::new(UsbTarget::Slot(json!({})), &json!({"kind": "Op"}));
        assert!(any.current.is_empty() && any.current_plugged_in());
    }

    #[test]
    fn usb_triggers_take_a_text_pattern() {
        let at = BlockAt {
            strand: "s".into(),
            path: json!([{"index": 0}]),
            id: "w".into(),
        };
        let block =
            json!({"id": "w", "type": "WhenUsb", "pattern": {"kind": "Text", "value": "old"}});
        let u = Usb::new(UsbTarget::Block(at), &block["pattern"]);
        assert_eq!(u.current, "old");
        assert!(u.write("x", None).is_none());
        let (command, args) = u.write("046d:c52b", Some(&block)).unwrap();
        assert_eq!(command, "edit_instruction");
        assert_eq!(args["strandId"], "s");
        assert_eq!(
            args["instruction"]["pattern"],
            json!({"kind": "Text", "value": "046d:c52b"})
        );
        assert_eq!(args["instruction"]["type"], "WhenUsb");
    }

    #[test]
    fn models_bring_their_training_region() {
        let at = BlockAt {
            strand: "s".into(),
            path: json!([]),
            id: "d".into(),
        };
        let block = json!({"id": "d", "type": "DetectObject", "region": ""});
        let mut m = Models::new(at.clone(), &block);
        assert!(!m.has_region);
        m.list = vec![
            json!({"id": "mc", "capture_region": "0,0,320,320"}),
            json!({"id": "plain"}),
        ];
        let (_, args) = m.write("mc", &block);
        assert_eq!(
            args["instruction"]["detector"],
            json!({"kind": "Text", "value": "mc"})
        );
        assert_eq!(args["instruction"]["region"], "0,0,320,320");
        let (_, args) = m.write("plain", &block);
        assert_eq!(args["instruction"]["region"], "");
        let own = json!({"id": "d", "region": "1,2,3,4"});
        assert!(Models::new(at.clone(), &own).has_region);
        let (_, args) = m.write("mc", &own);
        assert_eq!(args["instruction"]["region"], "1,2,3,4");
        let (_, args) = set_detector(&at, &block, "http://localhost:8000", "");
        assert_eq!(
            args["instruction"]["detector"]["value"],
            "http://localhost:8000"
        );
    }

    #[test]
    fn native_list_searches_the_hinted_app() {
        let hint = Hint {
            app: "Kate".into(),
            name: "Save".into(),
            notice: "3 alike".into(),
        };
        let mut n = NativeUi::new(json!({}), "m", Some(hint));
        assert_eq!((n.seed.as_str(), n.notice.as_str()), ("Save", "3 alike"));
        assert!(n.selector("x").is_none());
        assert!(n.take_apps(vec!["Dolphin".into(), "Kate".into()]));
        assert_eq!(n.app, Some(1));
        let selector: Value = serde_json::from_str(&n.selector(" Save ").unwrap()).unwrap();
        assert_eq!(
            selector,
            json!({"scope": "App", "app": "Kate", "name": "Save"})
        );
        // Only once: a refresh starts with no app chosen.
        assert!(!n.take_apps(vec!["Kate".into()]));
        assert_eq!(n.app, None);
        let mut missing = NativeUi::new(
            json!({}),
            "m",
            Some(Hint {
                app: "Gone".into(),
                ..Hint::default()
            }),
        );
        assert!(!missing.take_apps(vec!["Kate".into()]));
        assert!(!NativeUi::new(json!({}), "m", None).take_apps(vec!["Kate".into()]));
    }

    #[test]
    fn node_rows_follow_the_qml() {
        let node = json!({"name": "", "role": "push button", "window": "Doc", "enabled": false, "text": "{}", "matches": 1});
        let (name, place, text) = node_lines("", &node);
        assert_eq!(name, "Unnamed push button");
        assert_eq!(place, "push button \u{b7} Doc \u{b7} disabled");
        assert_eq!(text, "{}");
        let (name, place, _) = node_lines("", &json!({"name": "OK", "role": "", "enabled": true}));
        assert_eq!((name.as_str(), place.as_str()), ("OK", ""));
        assert_eq!(
            node_lines("", &json!({"enabled": true})).0,
            "Unnamed element"
        );
    }

    #[test]
    fn fixed_dialogs_fill_the_window_less_their_chrome() {
        assert_eq!(fixed_content(520.0, 900.0), 520.0 - 132.0);
        assert_eq!(fixed_content(620.0, 500.0), 468.0 - 132.0);
        assert_eq!(usb_list_height(1), 56.0);
        assert_eq!(usb_list_height(3), 184.0);
        assert_eq!(usb_list_height(9), 300.0);
    }
}
