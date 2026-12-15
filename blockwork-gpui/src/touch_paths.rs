//! Edit a TouchSequence against its saved block, not the canvas's "Edit paths" label.
#[cfg(test)]
mod tests;
mod view;
use crate::{Shell, dialogs::Kind, editor::instruction_at, header};
use blockstitch_gpui::controls::ControlEvent;
use blockstitch_view::{snap::Step, value_drag::InstructionAt};
use blockwork_client::{
    daemon::Reply,
    i18n::translate,
    touch::{MAX_CONTACTS, MAX_DURATION_MS, MAX_FRAMES, TouchContact, TouchSequence},
};
use gpui::{Context, ScrollStrategy, UniformListScrollHandle, Window};
use serde_json::{Value, json};
use std::{collections::HashMap, rc::Rc};

#[derive(Clone, Debug, PartialEq)]
enum Pending {
    Validate(String, String),
    Write(String),
}

#[derive(Debug, PartialEq)]
enum Outcome {
    Close,
    Edit(Value),
    Retry,
}

#[derive(Clone, Debug, Default)]
struct List(UniformListScrollHandle);

impl PartialEq for List {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0.0, &other.0.0)
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Editor {
    macro_id: String,
    block_id: String,
    strand: String,
    path: Vec<Step>,
    original: Value,
    normalized: bool,
    sequence: TouchSequence,
    selected: usize,
    revision: usize,
    // Only the selected frame owns fields. Don't drop a partially typed number.
    drafts: HashMap<String, String>,
    list: List,
    error: Option<String>,
    pending: Option<Pending>,
}

fn tr(locale: &str, text: &'static str) -> String {
    translate(locale, "TouchPathsDialog", text).into()
}

fn number(key: &str, text: &str, normalized: bool) -> Option<i32> {
    let n = text.trim().parse::<f64>().ok().filter(|n| n.is_finite())?;
    if key == "time" {
        return (n.fract() == 0. && (0.0..=f64::from(MAX_DURATION_MS)).contains(&n))
            .then_some(n as i32);
    }
    let scaled = n * if normalized { 10_000. } else { 1. };
    (scaled.abs() <= f64::from(i32::MAX)).then_some((scaled + 0.5).floor() as i32)
}

impl Editor {
    fn open(record: &Value, at: &InstructionAt, locale: &str) -> Result<Self, String> {
        let stale = || tr(locale, "The block changed. Reopen its touch paths.");
        let block = instruction_at(record, &at.strand, &at.path).ok_or_else(stale)?;
        if block["type"] != "TouchSequence" || block["id"] != at.instruction["id"] {
            return Err(stale());
        }
        let original = &block["sequence"];
        let Some(text) = original["value"]
            .as_str()
            .filter(|_| original["kind"] == "Text")
        else {
            return Err(tr(
                locale,
                "These paths cannot be edited here. The paths input must contain saved contact frames.",
            ));
        };
        Ok(Self {
            macro_id: record["id"].as_str().ok_or_else(stale)?.into(),
            block_id: block["id"].as_str().ok_or_else(stale)?.into(),
            strand: at.strand.clone(),
            path: at.path.clone(),
            sequence: TouchSequence::parse(text)?,
            original: original.clone(),
            normalized: block["normalized"] == true,
            selected: 0,
            revision: 0,
            drafts: Default::default(),
            list: Default::default(),
            pending: None,
            error: None,
        })
    }

    pub fn busy(&self) -> bool {
        self.pending.is_some()
    }

    pub fn valid(&self) -> bool {
        self.drafts
            .iter()
            .all(|(key, text)| number(key, text, self.normalized).is_some())
    }

    fn change(&mut self, key: &str, text: &str) {
        if self.busy() {
            return;
        }
        self.drafts.insert(key.into(), text.into());
        self.error = None;
        let Some(n) = number(key, text, self.normalized) else {
            return;
        };
        let frame = &mut self.sequence.frames[self.selected];
        if key == "time" {
            frame.at_ms = n as u32;
        } else if let Some((axis, id)) = key.split_once(':')
            && let Ok(id) = id.parse::<u8>()
            && let Some(p) = frame.contacts.iter_mut().find(|p| p.id == id)
        {
            match axis {
                "x" => p.x = n,
                "y" => p.y = n,
                _ => {}
            }
        }
    }

    fn select(&mut self, index: usize) {
        if self.busy() || !self.valid() || index >= self.sequence.frames.len() {
            return;
        }
        self.selected = index;
        self.drafts.clear();
        self.revision += 1;
        self.list.0.scroll_to_item(index, ScrollStrategy::Nearest);
    }

    fn action(&mut self, key: &str) {
        if !self.valid() || self.busy() {
            return;
        }
        let frames = &mut self.sequence.frames;
        let i = self.selected;
        let last = frames.len() - 1;
        self.error = None;
        match key {
            "append" if frames.len() < MAX_FRAMES => {
                let mut copy = frames[last - 1].clone();
                if copy.at_ms > MAX_DURATION_MS - 101 {
                    self.error =
                        Some("Shorten the last frame to leave 101 ms for another frame.".into());
                    return;
                }
                copy.at_ms += 100;
                frames[last].at_ms = copy.at_ms + 1;
                frames.insert(last, copy);
                self.select(last);
            }
            "delete" if frames.len() > 2 && i < last => {
                if i == 0 && frames[1].contacts.is_empty() {
                    self.error = Some(
                        "Add a finger to the next frame before removing the first frame.".into(),
                    );
                    return;
                }
                frames.remove(i);
                frames[0].at_ms = 0;
                self.select(i);
            }
            "add" if i < last => {
                let points = &mut frames[i].contacts;
                let Some(id) =
                    (0..MAX_CONTACTS as u8).find(|id| !points.iter().any(|p| p.id == *id))
                else {
                    return;
                };
                let center = if self.normalized { 500_000 } else { 500 };
                points.push(TouchContact {
                    id,
                    x: center,
                    y: center,
                });
                self.select(i);
            }
            _ if key.starts_with("remove:") && (i != 0 || frames[i].contacts.len() > 1) => {
                let Ok(id) = key[7..].parse::<u8>() else {
                    return;
                };
                frames[i].contacts.retain(|p| p.id != id);
                self.select(i);
            }
            _ => {}
        }
    }

    fn serialize(&self) -> Result<String, String> {
        self.sequence.validate()?;
        serde_json::to_string(&self.sequence).map_err(|e| e.to_string())
    }

    fn edit(
        &self,
        record: &Value,
        recording: bool,
        sequence: &str,
        locale: &str,
    ) -> Result<Value, String> {
        if record["id"] != self.macro_id {
            return Err(tr(locale, "The macro changed. Reopen its touch paths."));
        }
        if recording {
            return Err(tr(locale, "Stop recording before changing these paths."));
        }
        let Some(current) = instruction_at(record, &self.strand, &self.path).filter(|block| {
            block["type"] == "TouchSequence"
                && block["id"] == self.block_id
                && block["sequence"] == self.original
                && (block["normalized"] == true) == self.normalized
        }) else {
            return Err(tr(locale, "The block changed. Reopen its touch paths."));
        };
        let mut next = current.clone();
        next["sequence"] = json!({"kind":"Text","value":sequence});
        Ok(json!({"strandId":self.strand,"path":self.path,"instruction":next}))
    }
    fn reply(
        &mut self,
        reply: &Reply,
        record: &Value,
        recording: bool,
        locale: &str,
    ) -> Option<Outcome> {
        let pending = self.pending.as_ref()?;
        let (Pending::Validate(key, _) | Pending::Write(key)) = pending;
        if key != &reply.key {
            return None;
        }
        let result = match (pending, &reply.error) {
            (_, Some(message)) => Err(message.clone()),
            (Pending::Validate(_, sequence), None) => self
                .edit(record, recording, sequence, locale)
                .map(Outcome::Edit),
            (Pending::Write(_), None) => Ok(Outcome::Close),
        };
        self.pending = None;
        self.error = None;
        Some(result.unwrap_or_else(|error| {
            self.error = Some(error);
            Outcome::Retry
        }))
    }
}

impl Shell {
    pub(super) fn open_touch_paths(
        &mut self,
        at: &InstructionAt,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let dialog = match Editor::open(&self.record, at, self.locale()) {
            Ok(editor) => Kind::TouchPaths(Rc::new(editor)),
            Err(text) => Kind::Message {
                title: tr(self.locale(), "Touch paths"),
                text,
            },
        };
        self.open_dialog(dialog, window, cx);
    }

    fn touch_mut(&mut self) -> Option<&mut Editor> {
        let Kind::TouchPaths(editor) = &mut self.dialog.as_mut()?.kind else {
            return None;
        };
        Some(Rc::make_mut(editor))
    }

    pub(super) fn touch_control(
        &mut self,
        key: &str,
        event: &ControlEvent,
        cx: &mut Context<Self>,
    ) {
        let Some((revision, field)) = key.split_once(':') else {
            return;
        };
        let Some(paths) = self.touch_mut() else {
            return;
        };
        if revision.parse::<usize>() != Ok(paths.revision) || paths.busy() {
            return;
        }
        match event {
            ControlEvent::Edited(text) => paths.change(field, text),
            ControlEvent::Clicked => paths.action(field),
            _ => return,
        }
        cx.notify();
    }

    pub(super) fn apply_touch(&mut self, cx: &mut Context<Self>) {
        let Some(paths) = self.touch_mut() else {
            return;
        };
        if paths.busy() || !paths.valid() {
            return;
        }
        let sequence = match paths.serialize() {
            Ok(sequence) => sequence,
            Err(e) => {
                paths.error = Some(e);
                cx.notify();
                return;
            }
        };
        let key = self.send(
            "validate_touch_paths",
            json!({"sequence":sequence}),
            None,
            cx,
        );
        self.wait_touch(Pending::Validate(key, sequence), cx);
    }

    fn wait_touch(&mut self, pending: Pending, cx: &mut Context<Self>) {
        let failed = self.requests.is_closed();
        let error = self.status.clone();
        if let Some(editor) = self.touch_mut() {
            editor.pending = (!failed).then_some(pending);
            editor.error = if failed { error } else { None };
        }
        cx.notify();
    }

    pub(super) fn touch_reply(&mut self, reply: &Reply, cx: &mut Context<Self>) -> bool {
        let Some(Kind::TouchPaths(paths)) = self.dialog.as_mut().map(|d| &mut d.kind) else {
            return false;
        };
        match Rc::make_mut(paths).reply(
            reply,
            &self.record,
            header::recording_busy(&self.state_json),
            self.state_json["language"].as_str().unwrap_or_default(),
        ) {
            None => return false,
            Some(Outcome::Close) => self.close_dialog(cx),
            Some(Outcome::Retry) => cx.notify(),
            Some(Outcome::Edit(args)) => {
                let key = self.send("edit_instruction", args, None, cx);
                self.wait_touch(Pending::Write(key), cx);
            }
        }
        true
    }
}
