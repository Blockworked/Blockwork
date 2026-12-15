//! EditorPage's `pickHandler`: a canvas picker slot opens the schedule, time,
//! app, name, controller, USB or screen picker, which writes the choice back
//! to the slot.

use blockstitch_gpui::canvas::PickRequest;
use gpui::{Context, Window};
use serde_json::{Value, json};

use crate::Shell;
use crate::app_selector::{Selector, Target};
use crate::block_dialogs::BlockDialog;
use crate::data_dialogs::{NameKind, Names, SignalBlock};
use crate::device_pickers::{Usb, UsbTarget};
use crate::schedule::Picker;
use crate::screen_picker::Request;

/// What a slot's value opens a picker at (`value.value`).
pub fn slot_text(value: &Value) -> String {
    match &value["value"] {
        Value::String(s) => s.clone(),
        Value::Number(n) => n.to_string(),
        _ => String::new(),
    }
}

/// A slot's request, for the pickers that take one; None for dialogs.
pub fn screen_request(request: &PickRequest) -> Option<Request> {
    let location = serde_json::to_value(&request.location).unwrap_or_default();
    Some(match request.action.as_str() {
        "pickScreenPoint" | "pickScreenRegion" => Request::Value {
            location,
            value: request.value.clone(),
            point: request.action == "pickScreenPoint",
        },
        "pickNativeUi" => Request::Element { location },
        "pickWindow" => {
            let at = request.instruction.as_ref();
            Request::Window {
                strand: at.map(|a| a.strand.clone()).unwrap_or_default(),
                path: at
                    .map(|a| serde_json::to_value(&a.path).unwrap_or_default())
                    .unwrap_or_default(),
                instruction: at.map(|a| a.instruction.clone()).unwrap_or_default(),
                location: Some(location),
            }
        }
        _ => return None,
    })
}

impl Shell {
    pub(crate) fn pick_slot(
        &mut self,
        request: &PickRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if request.action == "touchPathsValue"
            && let Some(at) = &request.instruction
        {
            return self.open_touch_paths(at, window, cx);
        }
        if let Some(pick) = screen_request(request) {
            return self.queue_pick(pick, cx);
        }
        let location = serde_json::to_value(&request.location).unwrap_or_default();
        let text = slot_text(&request.value);
        let named = if request.value["kind"] == "Text" {
            text.as_str()
        } else {
            ""
        };
        let app = |kind: &str| {
            BlockDialog::Apps(Selector::new(
                Target::Slot {
                    location: location.clone(),
                    kind: kind.into(),
                },
                false,
            ))
        };
        let d = match request.action.as_str() {
            "pickTime" | "pickDateTime" => {
                return self.open_slot_time(
                    location,
                    &text,
                    request.action == "pickDateTime",
                    request.anchor,
                    window,
                    cx,
                );
            }
            "pickSchedule" => {
                // The canvas shows a description. The picker needs the saved cron expression.
                let expression = request
                    .instruction
                    .as_ref()
                    .and_then(|at| {
                        crate::editor::find_instruction(
                            &self.record["strands"],
                            at.instruction["id"].as_str()?,
                        )
                    })
                    .map(|instruction| slot_text(&instruction["expression"]))
                    .unwrap_or(text);
                BlockDialog::Schedule(Picker::open_with(location, &expression))
            }
            "pickController" => return self.open_controllers(location, window, cx),
            "pickUsb" => BlockDialog::Usb(Usb::new(UsbTarget::Slot(location), &request.value)),
            "pickWindowApp" => app("window"),
            "pickRunningApp" => app("process"),
            "pickGlobal" => {
                let mut names = Names::new(NameKind::Global, named);
                names.location = Some(location);
                BlockDialog::Names(names)
            }
            "pickSignal" => {
                let Some(at) = &request.instruction else {
                    return;
                };
                let mut names = Names::new(NameKind::Signal, named);
                names.block = Some(SignalBlock {
                    macro_id: self.record["id"].as_str().unwrap_or_default().into(),
                    strand: at.strand.clone(),
                    path: serde_json::to_value(&at.path).unwrap_or(json!([])),
                    id: at.instruction["id"].as_str().unwrap_or_default().into(),
                });
                BlockDialog::Names(names)
            }
            _ => return,
        };
        self.open_block_dialog(d, window, cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use blockstitch_view::value_drag::{InstructionAt, Location};

    fn request(action: &str, value: Value) -> PickRequest {
        PickRequest {
            action: action.into(),
            location: Location::Field {
                strand_id: "s".into(),
                index: vec![],
                field_id: "Value".into(),
                path: vec![0],
            },
            value,
            kind: "Text".into(),
            instruction: Some(InstructionAt {
                strand: "s".into(),
                path: vec![],
                instruction: json!({"id": "b"}),
            }),
            anchor: (1.0, 2.0, 3.0, 4.0),
        }
    }

    #[test]
    fn slots_ask_the_qt_pickers() {
        assert_eq!(slot_text(&json!({"kind": "Number", "value": 5})), "5");
        assert_eq!(slot_text(&json!({"kind": "Text", "value": "a"})), "a");
        let point = screen_request(&request("pickScreenPoint", json!({"kind": "Op"}))).unwrap();
        assert!(matches!(point, Request::Value { point: true, .. }));
        let region = screen_request(&request("pickScreenRegion", json!({}))).unwrap();
        assert!(matches!(region, Request::Value { point: false, .. }));
        match screen_request(&request("pickWindow", json!({}))).unwrap() {
            Request::Window { location, .. } => {
                assert_eq!(location.unwrap()["field_id"], "Value")
            }
            other => panic!("{other:?}"),
        }
        assert!(matches!(
            screen_request(&request("pickNativeUi", json!({}))),
            Some(Request::Element { .. })
        ));
        assert!(screen_request(&request("pickTime", json!({}))).is_none());
        let block = SignalBlock {
            macro_id: "m".into(),
            strand: "s".into(),
            path: json!([{"index": 1}]),
            id: "b".into(),
        };
        let (command, args) = block.edit(&json!({"id": "b", "expression": true}), "go", false);
        assert_eq!(command, "edit_instruction");
        assert_eq!(args["instruction"]["expression"], false);
        assert_eq!(args["instruction"]["name"]["value"], "go");
        let (_, args) = block.edit(&json!({"id": "b"}), "", true);
        assert!(args["instruction"]["name"].is_null());
    }
}
