//! The data and name dialogs: DataNameDialog.qml (make or rename a
//! variable, list or dict), the Set Value dialog, SignalsDialog.qml,
//! RenameSignalDialog.qml and NamePicker.qml (signals and globals).

use blockstitch_gpui::controls::ControlEvent;
use blockstitch_gpui::list_scroll::ListScroll;
use blockstitch_view::controls::{Button, Control};
use blockwork_client::i18n::translate;
use gpui::{Context, CursorStyle, Window, div, prelude::*, px};
use serde_json::{Value, json};

use crate::Shell;
use crate::block_dialogs::{BlockDialog, Wait, label, line, wrapped_height};
use crate::dialog_controls::{button, field};

/// A text field's height.
pub const FIELD: f64 = 34.0;
/// A StitchButton's height.
pub const BUTTON: f64 = 38.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DataKind {
    Variable,
    List,
    Dict,
}

impl DataKind {
    pub fn noun(self) -> &'static str {
        match self {
            DataKind::Variable => "variable",
            DataKind::List => "list",
            DataKind::Dict => "dict",
        }
    }
}

/// DataNameDialog: `rename` is the name being renamed, empty to make one.
#[derive(Debug, Clone, PartialEq)]
pub struct DataName {
    pub kind: DataKind,
    pub rename: String,
    pub error: String,
    pub busy: bool,
}

impl DataName {
    pub fn title(&self) -> &'static str {
        match (self.rename.is_empty(), self.kind) {
            (false, DataKind::Dict) => "Rename Dict",
            (false, DataKind::List) => "Rename List",
            (false, DataKind::Variable) => "Rename Variable",
            (true, DataKind::Dict) => "Make a Dict",
            (true, DataKind::List) => "Make a List",
            (true, DataKind::Variable) => "Make a Variable",
        }
    }

    /// What OK does with `text`: an error to show, a command, or nothing (a
    /// rename to the same name just closes).
    pub fn accept(&self, text: &str) -> Result<Option<(String, Value)>, &'static str> {
        let name = text.trim();
        if name.is_empty() {
            return Err(match self.kind {
                DataKind::Dict => "Enter a dict name.",
                DataKind::List => "Enter a list name.",
                DataKind::Variable => "Enter a variable name.",
            });
        }
        if self.rename == name {
            return Ok(None);
        }
        let noun = self.kind.noun();
        Ok(Some(if self.rename.is_empty() {
            (format!("create_{noun}"), json!({"name": name}))
        } else {
            (
                format!("rename_{noun}"),
                json!({"oldName": self.rename, "newName": name}),
            )
        }))
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct RenameSignal {
    pub target: String,
    pub macro_id: String,
    pub text: String,
    pub busy: bool,
    pub error: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameKind {
    Signal,
    Global,
}

/// NamePicker.qml for signals (EditorPage's signalPicker) or globals (GlobalPicker).
#[derive(Debug, Clone, PartialEq)]
pub struct Names {
    pub kind: NameKind,
    /// Where a chosen name goes: `put_value`'s location, or nowhere.
    pub location: Option<Value>,
    /// A signal block whose name (or expression switch) a choice sets.
    pub block: Option<SignalBlock>,
    pub selected: String,
    pub query: String,
    pub creating: bool,
    pub new_name: String,
    pub busy: bool,
    pub error: String,
}

impl Names {
    pub fn new(kind: NameKind, selected: &str) -> Self {
        Names {
            kind,
            location: None,
            block: None,
            selected: selected.into(),
            query: String::new(),
            creating: false,
            new_name: String::new(),
            busy: false,
            error: String::new(),
        }
    }

    fn context(&self) -> &'static str {
        match self.kind {
            NameKind::Signal => "EditorPage",
            NameKind::Global => "GlobalPicker",
        }
    }

    pub fn title(&self) -> (&'static str, &'static str) {
        let title = match (self.kind, self.creating) {
            (NameKind::Signal, false) => "Choose a signal",
            (NameKind::Signal, true) => "New signal",
            (NameKind::Global, false) => "Choose a global",
            (NameKind::Global, true) => "New global",
        };
        (self.context(), title)
    }

    pub fn create_command(&self) -> &'static str {
        match self.kind {
            NameKind::Signal => "create_signal",
            NameKind::Global => "create_global",
        }
    }

    /// Signal names match case-insensitively, as `caseInsensitive` does.
    fn normalize(&self, name: &str) -> String {
        match self.kind {
            NameKind::Signal => name.to_lowercase(),
            NameKind::Global => name.to_owned(),
        }
    }

    pub fn exists(&self, names: &[String]) -> bool {
        let wanted = self.normalize(self.new_name.trim());
        names.iter().any(|n| self.normalize(n) == wanted)
    }

    pub fn matches(&self, names: &[String]) -> Vec<String> {
        let q = self.query.to_lowercase();
        names
            .iter()
            .filter(|n| n.to_lowercase().contains(&q))
            .cloned()
            .collect()
    }

    /// What picking `name` sends.
    pub fn used(&self, name: &str) -> Option<(&'static str, Value)> {
        let location = self.location.as_ref()?;
        Some((
            "put_value",
            json!({"location": location, "value": {"kind": "Text", "value": name}}),
        ))
    }
}

/// The signal block `pickSignal` was asked from.
#[derive(Debug, Clone, PartialEq)]
pub struct SignalBlock {
    pub macro_id: String,
    pub strand: String,
    pub path: Value,
    pub id: String,
}

impl SignalBlock {
    /// EditorPage's `pickSignal` choice: an expression, or a plain name.
    pub fn edit(&self, current: &Value, name: &str, expression: bool) -> (&'static str, Value) {
        let mut updated = current.clone();
        updated["expression"] = expression.into();
        if !expression {
            updated["name"] = json!({"kind": "Text", "value": name});
        }
        (
            "edit_instruction",
            json!({"strandId": self.strand, "path": self.path, "instruction": updated}),
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct SetValue {
    pub target: String,
    pub error: String,
}

/// The names a picker offers: the macro's signals or the shared globals.
pub fn names(kind: NameKind, state: &Value) -> Vec<String> {
    match kind {
        NameKind::Signal => state["current_macro"]["signals"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|s| s.as_str().map(str::to_owned))
            .collect(),
        NameKind::Global => state["globals"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|g| g["name"].as_str().map(str::to_owned))
            .collect(),
    }
}

/// NamePicker's column, without its footer.
pub fn names_height(names_dialog: &Names, all: &[String], error_h: f64, line13: f64) -> f64 {
    let mut parts = vec![];
    if names_dialog.creating {
        parts.push(line13);
        parts.push(FIELD);
        if names_dialog.exists(all) {
            parts.push(line13);
        }
    } else {
        parts.push(line13);
        parts.push(FIELD);
        let n = names_dialog.matches(all).len() as f64;
        let list = (n * 36.0 + 2.0 * (n - 1.0).max(0.0)).min(240.0);
        if list > 0.0 {
            parts.push(list);
        } else {
            parts.push(line13);
        }
    }
    if error_h > 0.0 {
        parts.push(error_h);
    }
    parts.iter().sum::<f64>() + 12.0 * (parts.len() - 1) as f64
}

impl Shell {
    pub(crate) fn data_control(
        &mut self,
        page: &str,
        control: &str,
        event: &ControlEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match (page, control, event) {
            ("data" | "value", "name", ControlEvent::Accepted) => self.finish_block_dialog(0, cx),
            ("rsig", "name", ControlEvent::Edited(text)) => {
                if let Some(BlockDialog::RenameSignal(d)) = self.block_dialog_mut() {
                    d.text = text.clone();
                }
                self.refresh_block_dialog(cx);
            }
            ("rsig", "name", ControlEvent::Accepted) => self.finish_block_dialog(1, cx),
            ("signals", "new", ControlEvent::Clicked) => {
                let mut names = Names::new(NameKind::Signal, "");
                names.creating = true;
                self.replace_block_dialog(BlockDialog::Names(names), window, cx);
            }
            ("signals", _, ControlEvent::Clicked) => {
                if let Some(name) = control.strip_prefix("rename:") {
                    let d = RenameSignal {
                        target: name.into(),
                        macro_id: self.record["id"].as_str().unwrap_or_default().into(),
                        text: name.into(),
                        busy: false,
                        error: String::new(),
                    };
                    self.replace_block_dialog(BlockDialog::RenameSignal(d), window, cx);
                } else if let Some(name) = control.strip_prefix("delete:") {
                    self.block_call("delete_signal", json!({"name": name}), Wait::Signals, cx);
                }
            }
            ("names", "search", ControlEvent::Edited(text)) => {
                if let Some(BlockDialog::Names(d)) = self.block_dialog_mut() {
                    d.query = text.clone();
                }
                self.refresh_block_dialog(cx);
            }
            ("names", "search", ControlEvent::Accepted) => {
                if let Some(BlockDialog::Names(d)) = self.block_dialog().cloned() {
                    let matches = d.matches(&names(d.kind, &self.state_json));
                    if let [only] = matches.as_slice() {
                        self.use_name(only.clone(), false, cx);
                    }
                }
            }
            ("names", "name", ControlEvent::Edited(text)) => {
                if let Some(BlockDialog::Names(d)) = self.block_dialog_mut() {
                    d.new_name = text.clone();
                }
                self.refresh_block_dialog(cx);
            }
            ("names", "name", ControlEvent::Accepted)
            | ("names", "create", ControlEvent::Clicked) => self.create_name(cx),
            ("names", "new", ControlEvent::Clicked) => {
                if let Some(BlockDialog::Names(d)) = self.block_dialog_mut() {
                    d.creating = true;
                    d.new_name = d.query.trim().into();
                    d.error.clear();
                }
                self.block.focus = Some("bd:names:name".into());
                self.refresh_block_dialog(cx);
            }
            ("names", "expression", ControlEvent::Clicked) => {
                let selected = match self.block_dialog() {
                    Some(BlockDialog::Names(d)) => d.selected.clone(),
                    _ => String::new(),
                };
                self.use_name(selected, true, cx);
            }
            ("names", "cancel", ControlEvent::Clicked) => self.close_dialog(cx),
            ("names", _, ControlEvent::Clicked) => {
                if let Some(name) = control.strip_prefix("use:") {
                    self.use_name(name.to_owned(), false, cx);
                }
            }
            _ => {}
        }
    }

    fn use_name(&mut self, name: String, expression: bool, cx: &mut Context<Self>) {
        let used = match self.block_dialog() {
            Some(BlockDialog::Names(d)) => match &d.block {
                // The block as it is now, in the same macro.
                Some(b) => (self.record["id"] == b.macro_id)
                    .then(|| crate::editor::find_instruction(&self.record["strands"], &b.id))
                    .flatten()
                    .map(|current| b.edit(current, &name, expression)),
                None if expression => None,
                None => d.used(&name),
            },
            _ => None,
        };
        self.close_dialog(cx);
        if let Some((command, args)) = used {
            self.request(command, args, cx);
        }
    }

    fn create_name(&mut self, cx: &mut Context<Self>) {
        let Some(BlockDialog::Names(d)) = self.block_dialog().cloned() else {
            return;
        };
        let name = d.new_name.trim().to_owned();
        if name.is_empty() || d.exists(&names(d.kind, &self.state_json)) || d.busy {
            return;
        }
        if let Some(BlockDialog::Names(d)) = self.block_dialog_mut() {
            d.busy = true;
            d.error.clear();
        }
        self.block_call(
            d.create_command(),
            json!({"name": name}),
            Wait::NameCreated(name),
            cx,
        );
    }

    /// Daemon replies the data dialogs wait for.
    pub(crate) fn data_reply(
        &mut self,
        wait: Wait,
        data: Option<Value>,
        error: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match (wait, self.block_dialog_mut()) {
            (Wait::Signals, Some(BlockDialog::Signals { error: e })) => {
                *e = error.unwrap_or_default()
            }
            (Wait::DataName, Some(BlockDialog::DataName(d))) => match error {
                Some(error) => {
                    d.busy = false;
                    d.error = error;
                }
                None => self.close_dialog(cx),
            },
            (Wait::RenameSignal, Some(BlockDialog::RenameSignal(d))) => match error {
                Some(error) => {
                    d.busy = false;
                    d.error = error;
                }
                // Signals opened it, and shows again.
                None => self.replace_block_dialog(
                    BlockDialog::Signals {
                        error: String::new(),
                    },
                    window,
                    cx,
                ),
            },
            (Wait::NameCreated(name), Some(BlockDialog::Names(d))) => match error {
                Some(error) => {
                    d.busy = false;
                    d.error = error;
                }
                None if d.kind == NameKind::Signal && d.location.is_none() && d.block.is_none() => {
                    self.replace_block_dialog(
                        BlockDialog::Signals {
                            error: String::new(),
                        },
                        window,
                        cx,
                    )
                }
                None => self.use_name(name, false, cx),
            },
            (Wait::SetValue(target), Some(BlockDialog::SetValue(d))) => match error {
                Some(error) if d.target == target => d.error = error,
                _ => self.close_dialog(cx),
            },
            (Wait::Preview(target), Some(BlockDialog::SetValue(d))) if d.target == target => {
                let empty = self
                    .block
                    .controls
                    .as_ref()
                    .and_then(|c| c.text("bd:value:name", cx))
                    .is_none_or(|t| t.is_empty());
                if error.is_none() && empty {
                    let text = match data.unwrap_or_default() {
                        Value::String(s) => s,
                        Value::Number(n) => n.to_string(),
                        Value::Null => String::new(),
                        other => other.to_string(),
                    };
                    if let Some(c) = &self.block.controls {
                        c.set_text("bd:value:name", &text, cx);
                        c.select_all("bd:value:name", cx);
                    }
                }
            }
            _ => {}
        }
        self.refresh_block_dialog(cx);
    }

    /// OK, Rename or Close on a data dialog.
    pub(crate) fn finish_data(&mut self, index: usize, cx: &mut Context<Self>) {
        let text = |shell: &Shell, key: &str| {
            shell
                .block
                .controls
                .as_ref()
                .and_then(|c| c.text(key, cx))
                .unwrap_or_default()
        };
        match self.block_dialog().cloned() {
            Some(BlockDialog::DataName(d)) if index == 0 => {
                if d.busy {
                    return;
                }
                match d.accept(&text(self, "bd:data:name")) {
                    Err(message) => {
                        let message =
                            translate(self.locale(), "DataNameDialog", message).to_owned();
                        if let Some(BlockDialog::DataName(d)) = self.block_dialog_mut() {
                            d.error = message;
                        }
                        self.refresh_block_dialog(cx);
                    }
                    Ok(None) => self.close_dialog(cx),
                    Ok(Some((command, args))) => {
                        if let Some(BlockDialog::DataName(d)) = self.block_dialog_mut() {
                            d.busy = true;
                        }
                        self.block_call(&command, args, Wait::DataName, cx);
                    }
                }
            }
            Some(BlockDialog::RenameSignal(d)) if index == 1 => {
                let name = d.text.trim().to_owned();
                if d.busy || name.is_empty() || self.record["id"] != d.macro_id.as_str() {
                    return;
                }
                if let Some(BlockDialog::RenameSignal(d)) = self.block_dialog_mut() {
                    d.busy = true;
                }
                self.block_call(
                    "rename_signal",
                    json!({"oldName": d.target, "newName": name}),
                    Wait::RenameSignal,
                    cx,
                );
                self.refresh_block_dialog(cx);
            }
            Some(BlockDialog::SetValue(d)) if index == 0 => {
                let value = text(self, "bd:value:name");
                self.block_call(
                    "set_variable_value",
                    json!({"name": d.target, "value": value}),
                    Wait::SetValue(d.target.clone()),
                    cx,
                );
            }
            _ => self.close_dialog(cx),
        }
    }

    pub(crate) fn data_body(
        &mut self,
        dialog: BlockDialog,
        width: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |context: &str, s: &str| translate(&locale, context, s).to_owned();
        let body = div().flex().flex_col();
        match dialog {
            BlockDialog::DataName(d) => {
                let (heading, placeholder) = match d.kind {
                    DataKind::Dict => ("Dict name", "prices"),
                    DataKind::List => ("List name", "items"),
                    DataKind::Variable => ("Variable name", "score"),
                };
                let name = self.block_control_widget(
                    "bd:data:name",
                    Control::Field(field(d.rename.clone(), t("DataNameDialog", placeholder))),
                    Some((340.0, FIELD)),
                    window,
                    cx,
                );
                let mut column = div()
                    .w(px(340.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(label(&kit, t("DataNameDialog", heading), 13.0, 400, "text"))
                    .child(name);
                if !d.error.is_empty() {
                    column = column.child(label(&kit, d.error, 13.0, 400, "text"));
                }
                body.child(column)
            }
            BlockDialog::SetValue(d) => {
                let value = self.block_control_widget(
                    "bd:value:name",
                    Control::Field(field("", t("EditorPage", "0"))),
                    Some((340.0, FIELD)),
                    window,
                    cx,
                );
                let mut column = div()
                    .w(px(340.0))
                    .flex()
                    .flex_col()
                    .gap(px(8.0))
                    .child(label(
                        &kit,
                        t("EditorPage", "Value of %1").replace("%1", &d.target),
                        13.0,
                        400,
                        "text",
                    ))
                    .child(value);
                if !d.error.is_empty() {
                    column = column.child(label(&kit, d.error, 13.0, 400, "text"));
                }
                body.child(column)
            }
            BlockDialog::RenameSignal(d) => {
                let name = self.block_control_widget(
                    "bd:rsig:name",
                    Control::Field(blockstitch_view::controls::Field {
                        enabled: !d.busy,
                        ..field(d.target.clone(), "")
                    }),
                    Some((width, FIELD)),
                    window,
                    cx,
                );
                let mut column = body
                    .gap(px(12.0))
                    .child(label(
                        &kit,
                        t("RenameSignalDialog", "Name"),
                        13.0,
                        400,
                        "text",
                    ))
                    .child(name)
                    .child(label(
                        &kit,
                        t(
                            "RenameSignalDialog",
                            "Updates named blocks in this macro. Expressions keep their contents.",
                        ),
                        13.0,
                        400,
                        "textDim",
                    ));
                if !d.error.is_empty() {
                    column = column.child(label(&kit, d.error, 13.0, 400, "danger"));
                }
                column
            }
            BlockDialog::Signals { error } => {
                let signals = names(NameKind::Signal, &self.state_json);
                let mut rows = div().w(px(380.0)).flex().flex_col().gap(px(6.0));
                for name in &signals {
                    let rename = self.block_control_widget(
                        &format!("bd:signals:rename:{name}"),
                        Control::Button(button(t("SignalsDialog", "Rename"), "")),
                        None,
                        window,
                        cx,
                    );
                    let delete = self.block_control_widget(
                        &format!("bd:signals:delete:{name}"),
                        Control::Button(button(t("SignalsDialog", "Delete"), "")),
                        None,
                        window,
                        cx,
                    );
                    rows = rows.child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(6.0))
                            .child(div().flex_1().min_w_0().overflow_hidden().child(label(
                                &kit,
                                name.clone(),
                                13.0,
                                400,
                                "text",
                            )))
                            .child(rename)
                            .child(delete),
                    );
                }
                let n = signals.len() as f64;
                let list_h = (n * BUTTON + 6.0 * (n - 1.0).max(0.0)).min(300.0);
                let new = self.block_control_widget(
                    "bd:signals:new",
                    Control::Button(button(t("SignalsDialog", "New signal…"), "plus")),
                    None,
                    window,
                    cx,
                );
                let mut column = body.gap(px(10.0)).child(label(
                    &kit,
                    t(
                        "SignalsDialog",
                        "Named signals in this macro. Expressions can also send and receive names outside this list.",
                    ),
                    13.0,
                    400,
                    "textDim",
                ));
                if list_h > 0.0 {
                    column = column.child(
                        div()
                            .id("signal_rows")
                            .h(px(list_h as f32))
                            .list_scroll_y(window, cx)
                            .child(rows),
                    );
                } else {
                    column = column.child(label(
                        &kit,
                        t("SignalsDialog", "No named signals yet."),
                        13.0,
                        400,
                        "textDim",
                    ));
                }
                if !error.is_empty() {
                    column = column.child(label(&kit, error, 13.0, 400, "danger"));
                }
                column.child(div().flex().child(new))
            }
            BlockDialog::Names(d) => self.names_body(d, width, window, cx),
            _ => body,
        }
    }

    fn names_body(
        &mut self,
        d: Names,
        width: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |context: &str, s: &str| translate(&locale, context, s).to_owned();
        let all = names(d.kind, &self.state_json);
        let mut column = div().flex().flex_col().gap(px(12.0));
        if d.creating {
            let name = self.block_control_widget(
                "bd:names:name",
                Control::Field(blockstitch_view::controls::Field {
                    enabled: !d.busy,
                    ..field(d.query.trim().to_owned(), "")
                }),
                Some((width, FIELD)),
                window,
                cx,
            );
            column = column
                .child(label(&kit, t("NamePicker", "Name"), 13.0, 400, "text"))
                .child(name);
            if d.exists(&all) {
                column = column.child(label(
                    &kit,
                    t("NamePicker", "This name already exists."),
                    13.0,
                    400,
                    "warning",
                ));
            }
        } else {
            let scope = match d.kind {
                NameKind::Signal => t("EditorPage", "In this macro"),
                NameKind::Global => t("GlobalPicker", "Shared by all macros"),
            };
            let search = self.block_control_widget(
                "bd:names:search",
                Control::Field(field("", t("NamePicker", "Search names"))),
                Some((width, FIELD)),
                window,
                cx,
            );
            column = column
                .child(label(&kit, scope, 13.0, 400, "textDim"))
                .child(search);
            let matches = d.matches(&all);
            if matches.is_empty() {
                column = column.child(label(
                    &kit,
                    if all.is_empty() {
                        t("NamePicker", "No saved names yet.")
                    } else {
                        t("NamePicker", "No matching names.")
                    },
                    13.0,
                    400,
                    "textDim",
                ));
            } else {
                let n = matches.len() as f64;
                let mut list = div().flex().flex_col().gap(px(2.0));
                for (i, name) in matches.into_iter().enumerate() {
                    let current = name == d.selected;
                    let chosen = name.clone();
                    list = list.child(
                        div()
                            .id(("name", i))
                            .h(px(36.0))
                            .px(px(10.0))
                            .rounded(px(5.0))
                            .flex()
                            .items_center()
                            .cursor(CursorStyle::PointingHand)
                            .when(current, |s| s.bg(kit.c("field")))
                            .hover(|s| s.bg(kit.c("panelRaised")))
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .child(label(&kit, name, 13.0, 400, "text")),
                            )
                            .when(current, |s| {
                                s.child(crate::frame::icon(&kit, "check", 14.0, "accent"))
                            })
                            .on_click(cx.listener(move |shell, _, _, cx| {
                                shell.use_name(chosen.clone(), false, cx)
                            })),
                    );
                }
                let h = (n * 36.0 + 2.0 * (n - 1.0)).min(240.0);
                column = column.child(
                    div()
                        .id("names")
                        .h(px(h as f32))
                        .list_scroll_y(window, cx)
                        .child(list),
                );
            }
        }
        if !d.error.is_empty() {
            column = column.child(label(&kit, d.error.clone(), 13.0, 400, "danger"));
        }
        // NamePicker's own footer: New and Use expression on the left.
        let mut footer = div()
            .h(px(BUTTON as f32))
            .flex()
            .items_center()
            .gap(px(8.0));
        if !d.creating {
            let new_text = match d.kind {
                NameKind::Signal => t("EditorPage", "New signal…"),
                NameKind::Global => t("GlobalPicker", "New global…"),
            };
            footer = footer.child(self.block_control_widget(
                "bd:names:new",
                Control::Button(Button {
                    flat: true,
                    ..button(new_text, "plus")
                }),
                None,
                window,
                cx,
            ));
            if d.kind == NameKind::Signal {
                footer = footer.child(self.block_control_widget(
                    "bd:names:expression",
                    Control::Button(Button {
                        flat: true,
                        ..button(t("NamePicker", "Use expression"), "")
                    }),
                    None,
                    window,
                    cx,
                ));
            }
        }
        footer = footer
            .child(div().flex_1())
            .child(self.block_control_widget(
                "bd:names:cancel",
                Control::Button(Button {
                    enabled: !d.busy,
                    ..button(t("NamePicker", "Cancel"), "")
                }),
                None,
                window,
                cx,
            ));
        if d.creating {
            let ok = !d.new_name.trim().is_empty() && !d.exists(&all) && !d.busy;
            footer = footer.child(self.block_control_widget(
                "bd:names:create",
                Control::Button(Button {
                    primary: true,
                    enabled: ok,
                    ..button(t("NamePicker", "Create"), "")
                }),
                None,
                window,
                cx,
            ));
        }
        let error_h = if d.error.is_empty() {
            0.0
        } else {
            wrapped_height(&kit, &d.error, 13.0, width)
        };
        let column_h = names_height(&d, &all, error_h, line(&kit, 13.0, 400));
        // The footer sits where Qt's does: 6 below the content, 8 padding.
        div()
            .flex()
            .flex_col()
            .child(div().h(px(column_h as f32)).child(column))
            .child(div().h(px(14.0)))
            .child(footer.mr(px(-4.0)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn data_names_send_the_qml_commands() {
        let make = DataName {
            kind: DataKind::List,
            rename: String::new(),
            error: String::new(),
            busy: false,
        };
        assert_eq!(make.title(), "Make a List");
        assert_eq!(make.accept("  "), Err("Enter a list name."));
        assert_eq!(
            make.accept(" items "),
            Ok(Some(("create_list".into(), json!({"name": "items"}))))
        );
        let rename = DataName {
            kind: DataKind::Variable,
            rename: "score".into(),
            ..make
        };
        assert_eq!(rename.title(), "Rename Variable");
        assert_eq!(rename.accept("score"), Ok(None));
        assert_eq!(
            rename.accept("points"),
            Ok(Some((
                "rename_variable".into(),
                json!({"oldName": "score", "newName": "points"})
            )))
        );
    }

    #[test]
    fn name_pickers_filter_and_check_names() {
        let state = json!({
            "current_macro": {"signals": ["done", "Ready"]},
            "globals": [{"name": "total"}],
        });
        let signals = names(NameKind::Signal, &state);
        assert_eq!(signals, ["done", "Ready"]);
        assert_eq!(names(NameKind::Global, &state), ["total"]);
        let mut picker = Names::new(NameKind::Signal, "Ready");
        picker.query = "rea".into();
        assert_eq!(picker.matches(&signals), ["Ready"]);
        picker.new_name = "ready".into();
        assert!(picker.exists(&signals));
        let mut global = Names::new(NameKind::Global, "");
        global.new_name = "Total".into();
        assert!(!global.exists(&["total".into()]));
        assert_eq!(global.create_command(), "create_global");
        assert_eq!(global.used("x"), None);
        global.location = Some(json!({"strand_id": "s"}));
        assert_eq!(global.used("x").unwrap().1["value"]["value"], "x");
        // Scope, search, two rows.
        picker.query.clear();
        assert_eq!(names_height(&picker, &signals, 0.0, 17.0), 149.0);
        assert_eq!(names_height(&global, &[], 0.0, 17.0), 92.0);
    }
}
