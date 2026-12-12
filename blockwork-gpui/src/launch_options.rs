//! LaunchOptionsDialog.qml: the Open app block's arguments, working folder
//! and environment, saved with one `edit_instruction`.

use blockstitch_gpui::controls::ControlEvent;
use blockstitch_view::controls::{Button, Control};
use blockwork_client::i18n::translate;
use gpui::{Context, PathPromptOptions, Window, div, prelude::*, px};
use serde_json::{Value, json};

use crate::Shell;
use crate::block_dialogs::{BlockDialog, label, wrapped_height};
use crate::data_dialogs::{BUTTON, FIELD};
use crate::dialog_controls::{button, field};

#[derive(Debug, Clone, PartialEq)]
pub struct EnvRow {
    /// Keeps a row's fields when an earlier row is removed.
    pub id: u32,
    pub name: String,
    pub value: String,
    /// The text the row opened with.
    pub seed: (String, String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Options {
    pub strand: String,
    pub path: Value,
    /// The block's id, to find it again when saving.
    pub id: String,
    pub args: String,
    pub dir: String,
    /// The texts the fields opened with.
    pub seed: (String, String),
    pub env: Vec<EnvRow>,
    pub next_id: u32,
}

impl Options {
    /// `openFor`: the block's launch settings as they are saved.
    pub fn open_for(strand: &str, path: Value, instruction: &Value) -> Self {
        let launch = &instruction["launch"];
        let text = |v: &Value| v.as_str().unwrap_or_default().to_owned();
        let env: Vec<EnvRow> = launch["env"]
            .as_array()
            .into_iter()
            .flatten()
            .enumerate()
            .map(|(i, v)| EnvRow {
                id: i as u32,
                name: text(&v["name"]),
                value: text(&v["value"]),
                seed: (text(&v["name"]), text(&v["value"])),
            })
            .collect();
        Options {
            strand: strand.into(),
            path,
            id: text(&instruction["id"]),
            args: text(&launch["args"]),
            dir: text(&launch["working_dir"]),
            seed: (text(&launch["args"]), text(&launch["working_dir"])),
            next_id: env.len() as u32,
            env,
        }
    }

    pub fn add_row(&mut self) {
        self.env.push(EnvRow {
            id: self.next_id,
            name: String::new(),
            value: String::new(),
            seed: Default::default(),
        });
        self.next_id += 1;
    }

    /// What Save sends: the block as it is now, with the new launch settings.
    pub fn accept(&self, current: &Value) -> (&'static str, Value) {
        let env: Vec<Value> = self
            .env
            .iter()
            .filter(|r| !r.name.trim().is_empty())
            .map(|r| json!({"name": r.name.trim(), "value": r.value}))
            .collect();
        let mut updated = current.clone();
        updated["launch"] =
            json!({"args": self.args.trim(), "working_dir": self.dir.trim(), "env": env});
        (
            "edit_instruction",
            json!({"strandId": self.strand, "path": self.path, "instruction": updated}),
        )
    }
}

/// The column's height at `width`, the dialog's content width.
pub fn content_height(
    o: &Options,
    kit: &blockstitch_gpui::controls::Kit,
    locale: &str,
    width: f64,
) -> f64 {
    let t = |s| translate(locale, "LaunchOptionsDialog", s);
    let heading = crate::block_dialogs::line(kit, 13.0, 600);
    let note = |s| wrapped_height(kit, t(s), 11.0, width);
    let mut parts = vec![
        heading,
        FIELD,
        note(
            "Added after the app's own command, the way you'd type them in a terminal. Put quotes around an argument with spaces.",
        ),
        4.0,
        heading,
        BUTTON,
        note("The folder the app starts in. ~ means your home folder."),
        4.0,
        heading,
    ];
    if o.env.is_empty() {
        parts.push(note("None. These are set for this app only."));
    }
    parts.extend(o.env.iter().map(|_| BUTTON));
    parts.push(BUTTON);
    parts.iter().sum::<f64>() + 8.0 * (parts.len() - 1) as f64
}

impl Shell {
    fn launch_mut(&mut self) -> Option<&mut Options> {
        match self.block_dialog_mut()? {
            BlockDialog::Launch(o) => Some(o),
            _ => None,
        }
    }

    pub(crate) fn launch_control(
        &mut self,
        control: &str,
        event: &ControlEvent,
        cx: &mut Context<Self>,
    ) {
        let edited = match event {
            ControlEvent::Edited(text) => Some(text.clone()),
            _ => None,
        };
        let Some(o) = self.launch_mut() else {
            return;
        };
        match (control, edited) {
            ("args", Some(text)) => o.args = text,
            ("dir", Some(text)) => o.dir = text,
            ("add", None) if *event == ControlEvent::Clicked => o.add_row(),
            ("browse", None) if *event == ControlEvent::Clicked => return self.browse_folder(cx),
            (_, Some(text)) => {
                let (part, id) = control.split_once(':').unwrap_or_default();
                if let Some(row) = o.env.iter_mut().find(|r| r.id.to_string() == id) {
                    if part == "name" {
                        row.name = text;
                    } else {
                        row.value = text;
                    }
                }
                return;
            }
            (_, None) if *event == ControlEvent::Clicked => {
                if let Some(id) = control.strip_prefix("remove:") {
                    o.env.retain(|r| r.id.to_string() != id);
                }
            }
            _ => return,
        }
        self.refresh_block_dialog(cx);
    }

    /// Browse...: a folder picker starting in the home folder.
    fn browse_folder(&mut self, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some(
                translate(
                    self.locale(),
                    "LaunchOptionsDialog",
                    "Choose a working folder",
                )
                .into(),
            ),
        });
        cx.spawn(async move |shell, cx| {
            if let Ok(Ok(Some(paths))) = picked.await
                && let Some(path) = paths.first()
            {
                let text = path.to_string_lossy().into_owned();
                let _ = shell.update(cx, |shell, cx| {
                    if let Some(o) = shell.launch_mut() {
                        o.dir = text.clone();
                    }
                    if let Some(c) = &shell.block.controls {
                        c.set_text("bd:launch:dir", &text, cx);
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }

    /// Save: the block's launch settings, if the block is still there.
    pub(crate) fn finish_launch(&mut self, index: usize, cx: &mut Context<Self>) {
        if let (0, Some(BlockDialog::Launch(o))) = (index, self.block_dialog().cloned())
            && let Some(current) =
                crate::editor::find_instruction(&self.record["strands"], &o.id).cloned()
        {
            let (command, args) = o.accept(&current);
            self.request(command, args, cx);
        }
        self.close_dialog(cx);
    }

    pub(crate) fn launch_body(
        &mut self,
        o: Options,
        width: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui::Div {
        // The rows fill the dialog: Qt's fixed 440 px column ran past its edge.
        let col_w = width;
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |s: &str| translate(&locale, "LaunchOptionsDialog", s).to_owned();
        let heading = |text: String| label(&kit, text, 13.0, 600, "text");
        let note = |text: String| label(&kit, text, 11.0, 400, "textDim");
        let args = self.block_control_widget(
            "bd:launch:args",
            Control::Field(field(o.seed.0.clone(), "--incognito")),
            Some((col_w, FIELD)),
            window,
            cx,
        );
        let browse = Control::Button(button(t("Browse..."), "folder-open"));
        let browse_w = kit.painter().implicit_size(&browse).0;
        let browse = self.block_control_widget("bd:launch:browse", browse, None, window, cx);
        let dir = self.block_control_widget(
            "bd:launch:dir",
            Control::Field(field(o.seed.1.clone(), t("Leave empty to use the default"))),
            Some((col_w - 8.0 - browse_w, FIELD)),
            window,
            cx,
        );
        let mut column = div()
            .w(px(col_w as f32))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(heading(t("Arguments")))
            .child(args)
            .child(note(t(
                "Added after the app's own command, the way you'd type them in a terminal. Put quotes around an argument with spaces.",
            )))
            .child(div().h(px(4.0)))
            .child(heading(t("Working folder")))
            .child(div().flex().items_center().gap(px(8.0)).child(dir).child(browse))
            .child(note(if cfg!(target_os = "macos") {
                t("macOS always starts apps in their own folder, so this is only used on Windows and Linux.")
            } else {
                t("The folder the app starts in. ~ means your home folder.")
            }))
            .child(div().h(px(4.0)))
            .child(heading(t("Environment variables")));
        if o.env.is_empty() {
            column = column.child(note(t("None. These are set for this app only.")));
        }
        for row in &o.env {
            let remove = Control::Button(Button {
                implicit_width: Some(32.0),
                ..button("", "x")
            });
            let remove = self.block_control_widget(
                &format!("bd:launch:remove:{}", row.id),
                remove,
                None,
                window,
                cx,
            );
            // 150, " = ", the rest, the 32 px remove button, 6 apart.
            let equals = kit.painter().measure.advance("=", 13.0, 400);
            let value_w = col_w - 150.0 - 32.0 - equals - 18.0;
            let name = self.block_control_widget(
                &format!("bd:launch:name:{}", row.id),
                Control::Field(field(row.seed.0.clone(), t("NAME"))),
                Some((150.0, FIELD)),
                window,
                cx,
            );
            let value = self.block_control_widget(
                &format!("bd:launch:value:{}", row.id),
                Control::Field(field(row.seed.1.clone(), t("value"))),
                Some((value_w, FIELD)),
                window,
                cx,
            );
            column = column.child(
                div()
                    .h(px(BUTTON as f32))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .child(name)
                    .child(label(&kit, "=".into(), 13.0, 400, "textDim"))
                    .child(value)
                    .child(remove),
            );
        }
        let add = self.block_control_widget(
            "bd:launch:add",
            Control::Button(button(t("Add variable"), "plus")),
            None,
            window,
            cx,
        );
        column = column.child(div().flex().child(add));
        div().child(column)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn save_sends_the_trimmed_launch_settings() {
        let block = json!({"id": "open", "type": "OpenApp", "command": "code",
            "launch": {"args": "--new-window", "working_dir": "~/src", "env": [{"name": "LANG", "value": "C"}]}});
        let mut o = Options::open_for("main", json!([{"index": 1}]), &block);
        assert_eq!((o.args.as_str(), o.dir.as_str()), ("--new-window", "~/src"));
        assert_eq!(o.env.len(), 1);
        o.args = " -n ".into();
        o.add_row();
        o.env[1].name = " PATH ".into();
        o.env[1].value = " /bin".into();
        o.add_row();
        let (command, args) = o.accept(&block);
        assert_eq!(command, "edit_instruction");
        assert_eq!(args["strandId"], "main");
        assert_eq!(args["path"], json!([{"index": 1}]));
        assert_eq!(args["instruction"]["command"], "code");
        assert_eq!(
            args["instruction"]["launch"],
            json!({"args": "-n", "working_dir": "~/src", "env": [
                {"name": "LANG", "value": "C"}, {"name": "PATH", "value": " /bin"}]})
        );
        let bare = Options::open_for("s", json!([]), &json!({"id": "x", "type": "OpenApp"}));
        assert!(bare.env.is_empty() && bare.args.is_empty());
    }
}
