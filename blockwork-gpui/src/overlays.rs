//! The shell's G8 overlays: the recording overlay over the canvas, and the
//! screen and element pickers (`screen_picker`).

use gpui::{AnyElement, Context, Entity, prelude::*};

use crate::Shell;
use crate::recording_overlay::{Props, RecordingOverlay};

#[derive(Default)]
pub struct Overlays {
    recording: Option<Entity<RecordingOverlay>>,
    /// `BLOCKWORK_GPUI_OPEN=recording:countdown|active`: shows the overlay
    /// without recording, for captures.
    preview: Option<Props>,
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

impl Shell {
    /// Opens what `BLOCKWORK_GPUI_OPEN` names among the overlays; false otherwise.
    pub(crate) fn overlay_startup(&mut self, action: &str, cx: &mut Context<Self>) -> bool {
        match action.split_once(':') {
            Some(("recording", phase)) => {
                self.overlays.preview = preview(phase);
                cx.notify();
                true
            }
            _ => false,
        }
    }

    /// EditorPage's RecordingOverlay, over the canvas and palette.
    pub(crate) fn recording_overlay(&mut self, cx: &mut Context<Self>) -> Option<AnyElement> {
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
