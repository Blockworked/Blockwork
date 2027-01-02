//! EditorPage's PNG file action on Find, Click and Wait for Image.
use std::rc::Rc;

use blockstitch_gpui::controls::ControlEvent;
use blockstitch_gpui::list_scroll::ListScroll;
use blockstitch_view::{snap::Step, value_drag::InstructionAt};
use blockwork_client::daemon::Reply;
use gpui::{Context, Div, PathPromptOptions, Window, div, prelude::*, px};
use serde_json::{Value, json};

use crate::{
    Shell,
    dialogs::Kind,
    editor::instruction_at,
    widgets::{Widget, button},
};

#[derive(Clone, Debug, PartialEq)]
enum Pending {
    Load(String),
    Edit(String),
}

#[derive(Debug, PartialEq)]
enum Outcome {
    Edit(Value),
    Error(String),
    Close,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Picker {
    macro_id: String,
    strand: String,
    path: Vec<Step>,
    block_id: String,
    block_type: String,
    original: Rc<Value>,
    file: String,
    pending: Option<Pending>,
    error: Option<String>,
}

impl Picker {
    fn new(record: &Value, at: &InstructionAt) -> Option<Self> {
        let block = instruction_at(record, &at.strand, &at.path)?;
        if block["id"] != at.instruction["id"]
            || !matches!(
                block["type"].as_str()?,
                "FindImage" | "ClickImage" | "WaitForImage"
            )
        {
            return None;
        }
        Some(Self {
            macro_id: record["id"].as_str()?.into(),
            strand: at.strand.clone(),
            path: at.path.clone(),
            block_id: block["id"].as_str()?.into(),
            block_type: block["type"].as_str()?.into(),
            original: Rc::new(block["image"].clone()),
            file: String::new(),
            pending: None,
            error: None,
        })
    }

    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    fn load(&self, file: &str) -> Option<Value> {
        let path = file.trim();
        (!self.busy() && !path.is_empty()).then(|| json!({"path":path}))
    }

    fn edit(&self, record: &Value, image: &str) -> Option<Value> {
        let block = instruction_at(record, &self.strand, &self.path)?;
        if record["id"] != self.macro_id
            || block["id"] != self.block_id
            || block["type"] != self.block_type
            || block["image"] != *self.original
        {
            return None;
        }
        // Keep changes to search fields made while the image was loading.
        let mut updated = block.clone();
        updated["image"] = image.into();
        Some(json!({"strandId": self.strand, "path":self.path, "instruction":updated}))
    }

    fn reply(&mut self, reply: &Reply, record: &Value) -> Option<Outcome> {
        let (key, loading) = match self.pending.as_ref()? {
            Pending::Load(key) => (key, true),
            Pending::Edit(key) => (key, false),
        };
        if reply.key != *key {
            return None;
        }
        self.pending = None;
        if let Some(error) = &reply.error {
            return Some(Outcome::Error(error.clone()));
        }
        if !loading {
            return Some(Outcome::Close);
        }
        let Some(image) = reply.data.as_ref().and_then(Value::as_str).filter(|s| {
            s.strip_prefix("data:image/png;base64,")
                .is_some_and(|bytes| !bytes.is_empty())
        }) else {
            return Some(Outcome::Error(
                "The file did not return a PNG image.".into(),
            ));
        };
        Some(
            self.edit(record, image)
                .map(Outcome::Edit)
                .unwrap_or_else(|| {
                    Outcome::Error("The image block changed. Reopen it to choose a file.".into())
                }),
        )
    }
}

impl Shell {
    pub(super) fn open_image_file(
        &mut self,
        at: &InstructionAt,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(picker) = Picker::new(&self.record, at) {
            self.open_dialog(Kind::ImageFile(picker), window, cx);
        }
    }

    fn send_image_command(
        &mut self,
        command: &'static str,
        args: Value,
        stage: fn(String) -> Pending,
        cx: &mut Context<Self>,
    ) {
        let key = self.send(command, args, None, cx);
        if let Some(Kind::ImageFile(picker)) = self.dialog.as_mut().map(|d| &mut d.kind) {
            if self.requests.is_closed() {
                picker.error = self.status.clone();
            } else {
                picker.error = None;
                picker.pending = Some(stage(key));
            }
        }
    }

    pub(super) fn load_image(&mut self, text: &str, cx: &mut Context<Self>) {
        if let Some(Kind::ImageFile(picker)) = self.dialog.as_ref().map(|d| &d.kind)
            && let Some(args) = picker.load(text)
        {
            self.send_image_command("image_from_file", args, Pending::Load, cx);
        }
    }

    pub(super) fn image_reply(&mut self, reply: &Reply, cx: &mut Context<Self>) -> bool {
        let Some(Kind::ImageFile(picker)) = self.dialog.as_mut().map(|d| &mut d.kind) else {
            return false;
        };
        match picker.reply(reply, &self.record) {
            None => return false,
            Some(Outcome::Error(error)) => {
                picker.error = Some(error);
                cx.notify();
            }
            Some(Outcome::Edit(args)) => {
                self.send_image_command("edit_instruction", args, Pending::Edit, cx)
            }
            Some(Outcome::Close) => self.close_dialog(cx),
        }
        true
    }

    pub(super) fn image_control(
        &mut self,
        key: &str,
        event: &ControlEvent,
        cx: &mut Context<Self>,
    ) {
        let Some(dialog) = &mut self.dialog else {
            return;
        };
        let Kind::ImageFile(picker) = &mut dialog.kind else {
            return;
        };
        if picker.busy() {
            return;
        }
        match (key, event) {
            ("dialog:field", ControlEvent::Edited(text)) => {
                picker.file = text.clone();
                picker.error = None;
                cx.notify();
            }
            ("dialog:field", ControlEvent::Accepted) => {
                let file = picker.file.clone();
                self.load_image(&file, cx);
            }
            ("image:browse", ControlEvent::Clicked) => {
                let view = dialog.view.entity_id();
                let picked = cx.prompt_for_paths(PathPromptOptions {
                    files: true,
                    directories: false,
                    multiple: false,
                    prompt: Some(self.tr("EditorPage", "Use an image file").into()),
                });
                cx.spawn(async move |shell, cx| {
                    let result = picked.await;
                    let _ = shell.update(cx, |shell, cx| {
                        let Some(Kind::ImageFile(picker)) = shell
                            .dialog
                            .as_mut()
                            .filter(|d| d.view.entity_id() == view)
                            .map(|d| &mut d.kind)
                        else {
                            return;
                        };
                        if picker.busy() {
                            return;
                        }
                        match result {
                            Ok(Ok(Some(paths))) if !paths.is_empty() => {
                                picker.file = paths[0].to_string_lossy().into_owned();
                                picker.error = None;
                            }
                            Ok(Err(e)) => picker.error = Some(e.to_string()),
                            _ => return,
                        }
                        cx.notify();
                    });
                })
                .detach();
            }
            _ => {}
        }
    }

    pub(super) fn image_body(
        &mut self,
        body: Div,
        picker: Picker,
        width: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let label = self.tr("EditorPage", "Path to a PNG image");
        let browse = self.tr("EditorPage", "Use an image file");
        self.dialog_widgets.name("dialog:field", label.clone());
        self.dialog_widgets.name("image:browse", browse.clone());
        self.dialog_widgets.tip("image:browse", browse);
        let busy = picker.busy();
        let field = self.dialog_widget(
            "dialog:field",
            Widget::Field {
                text: picker.file,
                placeholder: "~/Pictures/button.png".into(),
                width: (width - 44.).max(0.),
            },
            window,
            cx,
        );
        let open = self.dialog_widget(
            "image:browse",
            Widget::Button(
                button("")
                    .icon("folder-open")
                    .size(Some(36.), 32.)
                    .enabled(!busy),
            ),
            window,
            cx,
        );
        body.gap(px(8.))
            .child(label)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(field)
                    .child(open),
            )
            .when_some(picker.error, |d, error| {
                d.child(
                    div()
                        .id("image-error")
                        .min_h_0()
                        .list_scroll_y(window, cx)
                        .text_color(self.kit.c("danger"))
                        .text_size(px(12.))
                        .whitespace_normal()
                        .child(error),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dialogs;

    const PNG: &str = "data:image/png;base64,iVBORw0KGgo=";

    fn setup(kind: &str) -> (Value, Picker) {
        let image = json!({"type":kind, "id":"i", "image":"old", "region":"1,2,3,4"});
        let record = json!({"id":"macro","strands":[{"id":"s", "instructions":[
            {"type":"IfElse", "then_body":[], "else_body":[image]}
        ]}]});
        let at = InstructionAt {
            strand: "s".into(),
            path: vec![
                Step {
                    index: 0,
                    slot: Some(1),
                },
                Step {
                    index: 0,
                    slot: None,
                },
            ],
            instruction: image,
        };
        let picker = Picker::new(&record, &at).unwrap();
        (record, picker)
    }

    fn answer(key: &str, data: Value) -> Reply {
        Reply {
            key: key.into(),
            data: Some(data),
            error: None,
        }
    }

    #[test]
    fn image_buttons_load_a_png_then_wait_for_the_correct_edit_reply() {
        for kind in ["FindImage", "ClickImage", "WaitForImage"] {
            let (mut record, mut picker) = setup(kind);
            let dialog = Kind::ImageFile(picker.clone());
            assert_eq!(dialogs::focus_field(&dialog), Some(("dialog:field", false)));
            assert!(!dialogs::button_enabled(&dialog, 0, "  "));
            assert!(dialogs::closes(&dialog, 1, ""));
            assert_eq!(
                picker.load(" ~/test.png "),
                Some(json!({"path":"~/test.png"}))
            );
            picker.pending = Some(Pending::Load("file".into()));
            assert_eq!(picker.load("other.png"), None);
            assert_eq!(picker.reply(&answer("older", json!(PNG)), &record), None);
            assert!(picker.busy());
            record["strands"][0]["instructions"][0]["else_body"][0]["region"] = "latest".into();
            let Some(Outcome::Edit(edit)) = picker.reply(&answer("file", json!(PNG)), &record)
            else {
                panic!()
            };
            assert_eq!(
                edit,
                json!({"strandId":"s","path":[{"index":0,"slot":1},{"index":0}],
                "instruction":{"id":"i","type":kind,"image":PNG,"region":"latest"}})
            );
            picker.pending = Some(Pending::Edit("write".into()));
            assert_eq!(picker.reply(&answer("file", json!(PNG)), &record), None);
            assert_eq!(
                picker.reply(&answer("write", Value::Null), &record),
                Some(Outcome::Close)
            );
        }
    }

    #[test]
    fn stale_targets_and_changed_images_are_not_replaced() {
        let (record, picker) = setup("ClickImage");
        for key in ["type", "id", "image"] {
            let mut changed = record.clone();
            changed["strands"][0]["instructions"][0]["else_body"][0][key] = "changed".into();
            assert!(picker.edit(&changed, PNG).is_none());
        }
        let mut other = record;
        other["id"] = "other".into();
        assert!(picker.edit(&other, PNG).is_none());
    }

    #[test]
    fn missing_files_malformed_images_and_edit_errors_allow_retry() {
        let (record, mut picker) = setup("WaitForImage");
        for stage in [Pending::Load("x".into()), Pending::Edit("x".into())] {
            picker.pending = Some(stage);
            let reply = Reply {
                key: "x".into(),
                error: Some("failure".into()),
                data: None,
            };
            assert_eq!(
                picker.reply(&reply, &record),
                Some(Outcome::Error("failure".into()))
            );
            assert!(picker.load("next.png").is_some());
        }
        for bad in [
            json!(""),
            json!({"image":PNG}),
            json!("data:image/png;base64,"),
        ] {
            picker.pending = Some(Pending::Load("x".into()));
            assert!(matches!(
                picker.reply(&answer("x", bad), &record),
                Some(Outcome::Error(_))
            ));
        }
    }
}
