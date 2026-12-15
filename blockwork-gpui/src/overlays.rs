//! The shell's G8 overlays: the recording overlay over the canvas, and the
//! screen and element pickers (`screen_picker`).

use gpui::{AnyElement, Context, Entity, prelude::*};
use serde_json::{Value, json};

use crate::Shell;
use crate::recording_overlay::{Props, RecordingOverlay};
use crate::screen_picker::Request;

#[derive(Default)]
pub struct Overlays {
    recording: Option<Entity<RecordingOverlay>>,
    /// `BLOCKWORK_GPUI_OPEN=recording:countdown|active`: shows the overlay
    /// without recording, for captures.
    preview: Option<Props>,
    pub picker: crate::screen_picker::Picker,
}

/// The overlay a capture preview shows.
pub fn preview(phase: &str) -> Option<Props> {
    let props = Props {
        shortcut: "Ctrl+Shift+F9".into(),
        ..Default::default()
    };
    match phase {
        "countdown" => Some(Props {
            countdown: 3,
            ..props
        }),
        "active" => Some(Props {
            recording: true,
            ..props
        }),
        _ => None,
    }
}

/// The first top-level block of type `ty`: its strand, path and instruction.
fn first_block(record: &Value, ty: &str) -> Option<(String, Value, Value)> {
    for strand in record["strands"].as_array()? {
        for (i, ins) in strand["instructions"].as_array()?.iter().enumerate() {
            if ins["type"] == ty {
                let id = strand["id"].as_str()?.to_owned();
                return Some((id, json!([{"index": i}]), ins.clone()));
            }
        }
    }
    None
}

/// `BLOCKWORK_GPUI_OPEN=pick:<what>`: a picker on the macro's first matching
/// block, as its button opens it. `image` and `region` use a FindImage block,
/// `window` a WindowAction and `element` a NativeUiAction's selector.
pub fn startup_pick(record: &Value, what: &str) -> Option<Request> {
    let (ty, action) = match what {
        "image" => ("FindImage", "captureImage"),
        "region" => ("FindImage", "pickRegion"),
        "window" => ("WindowAction", "pickWindow"),
        "element" => {
            let (strand, path, _) = first_block(record, "NativeUiAction")?;
            let location = json!({"kind": "Field", "strand_id": strand, "index": path,
                "field_id": "NativeUiSelector", "path": []});
            return Some(Request::Element { location });
        }
        _ => return None,
    };
    let (strand, path, ins) = first_block(record, ty)?;
    Request::for_action(action, &strand, path, ins)
}

impl Shell {
    /// Opens what `BLOCKWORK_GPUI_OPEN` names among the overlays; false otherwise.
    pub(crate) fn overlay_startup(&mut self, action: &str, cx: &mut Context<Self>) -> bool {
        match action.split_once(':') {
            Some(("recording", phase)) => {
                self.overlays.preview = preview(phase);
                cx.notify();
                true
            }
            Some(("pick", what)) => {
                let Some(request) = startup_pick(&self.record, what) else {
                    return false;
                };
                self.queue_pick(request, cx);
                true
            }
            _ => false,
        }
    }

    /// EditorPage's RecordingOverlay, over the canvas and palette.
    pub(crate) fn recording_overlay(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
        // Keep the fade-out, then stop the overlay clock and skip hotkey lookup on drag frames.
        if self.overlays.preview.is_none()
            && !crate::header::recording_busy(&self.state_json)
            && self
                .overlays
                .recording
                .as_ref()
                .is_none_or(|view| !view.read(cx).visible())
        {
            self.overlays.recording = None;
            return None;
        }
        let props = self
            .overlays
            .preview
            .clone()
            .unwrap_or_else(|| Props::from_state(&self.state_json));
        let frozen = self.overlays.preview.is_some();
        let shell = cx.entity().downgrade();
        let kit = self.kit.clone();
        let view = self
            .overlays
            .recording
            .get_or_insert_with(|| cx.new(|cx| RecordingOverlay::new(shell, kit.clone(), cx)))
            .clone();
        let locale = self.locale().to_owned();
        view.update(cx, |v, cx| {
            v.frozen = frozen;
            v.set(&kit, &locale, props, cx)
        });
        view.read(cx).visible().then(|| view.into_any_element())
    }
}
