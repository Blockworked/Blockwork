//! RecordingOverlay.qml: covers the canvas while a recording counts down or
//! runs. The canvas stays visible behind it but takes no input; a card says
//! what is happening, where the recorded blocks go and how to stop.

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use blockstitch_gpui::{
    FONT_FAMILY,
    controls::{ControlEvent, Kit},
};
use blockstitch_view::{
    controls::{Button, Control},
    measure::TextMeasure,
    motion::out_cubic,
};
use gpui::{
    AnyElement, Context, FontFeatures, FontWeight, HighlightStyle, Render, StyledText, WeakEntity,
    Window, div, prelude::*, px,
};
use serde_json::{Value, json};

use crate::Shell;
use crate::page_controls::Controls;
use crate::pages::tr;

/// What the overlay shows, read from the daemon's state.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Props {
    pub recording: bool,
    /// Seconds left before recording starts; 0 when not counting down.
    pub countdown: u64,
    pub mouse_movement: bool,
    /// The Stop Recording hotkey, or "" when none is set.
    pub shortcut: String,
    /// Motion.durationScale: 0 turns animation off.
    pub duration_scale: f64,
}

impl Props {
    pub fn from_state(state: &Value) -> Self {
        let phase = crate::header::phase(state);
        Self {
            recording: phase == "Active",
            countdown: if phase == "Countdown" {
                state["recording_phase"]["countdown"].as_u64().unwrap_or(0)
            } else {
                0
            },
            mouse_movement: state["record_mouse_movement"] == true,
            shortcut: stop_shortcut(state),
            duration_scale: state["animation_speed"].as_f64().unwrap_or(1.0),
        }
    }

    pub fn active(&self) -> bool {
        self.recording || self.countdown > 0
    }
}

/// EditorPage.stopRecordingShortcut: the Stop Recording hotkey as Settings shows it.
pub fn stop_shortcut(state: &Value) -> String {
    state["hotkey_bindings"]
        .as_array()
        .into_iter()
        .flatten()
        .find(|b| b["action"]["type"] == "StopRecording")
        .and_then(|b| b["combo_display"].as_str())
        .unwrap_or_default()
        .to_owned()
}

/// "1:05" from 65 seconds.
pub fn clock(secs: u64) -> String {
    format!("{}:{:02}", secs / 60, secs % 60)
}

/// The pulsing ring's scale and opacity `ms` into its 1.4 s loop: 1.1 s
/// growing from 1 to 2.2 and fading from 0.45, then a 0.3 s pause.
pub fn pulse(ms: u128) -> (f64, f64) {
    let t = (ms % 1400) as f64;
    if t >= 1100.0 {
        return (2.2, 0.0);
    }
    let p = out_cubic(t / 1100.0);
    (1.0 + 1.2 * p, 0.45 * (1.0 - p))
}

pub struct RecordingOverlay {
    shell: WeakEntity<Shell>,
    kit: Rc<Kit>,
    locale: String,
    props: Props,
    controls: Controls,
    /// When `active` last changed, for the 170 ms fade.
    changed: Instant,
    started: Instant,
    /// A capture preview: the clock stays at 0:00.
    pub frozen: bool,
}

impl RecordingOverlay {
    pub fn new(shell: WeakEntity<Shell>, kit: Rc<Kit>, cx: &mut Context<Self>) -> Self {
        // The elapsed clock ticks every 250 ms while recording.
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(250))
                    .await;
                let alive = this.update(cx, |this: &mut Self, cx| {
                    if this.props.recording {
                        cx.notify();
                    }
                });
                if alive.is_err() {
                    break;
                }
            }
        })
        .detach();
        Self {
            shell,
            controls: Controls::new(kit.clone()),
            kit,
            locale: String::new(),
            props: Props::default(),
            changed: Instant::now() - Duration::from_secs(1),
            started: Instant::now(),
            frozen: false,
        }
    }

    pub fn set(&mut self, kit: &Rc<Kit>, locale: &str, props: Props, cx: &mut Context<Self>) {
        if !Rc::ptr_eq(kit, &self.kit) {
            self.kit = kit.clone();
            self.controls = Controls::new(kit.clone());
        }
        self.locale = locale.to_owned();
        if props == self.props {
            return;
        }
        if props.active() != self.props.active() {
            self.changed = Instant::now();
        }
        if props.recording != self.props.recording {
            self.started = Instant::now();
        }
        self.props = props;
        cx.notify();
    }

    /// The overlay's opacity now, and whether it is still fading.
    fn opacity(&self) -> (f32, bool) {
        let duration = 170.0 * self.props.duration_scale;
        let t = self.changed.elapsed().as_secs_f64() * 1000.0;
        let p = if duration > 0.0 {
            (t / duration).min(1.0)
        } else {
            1.0
        };
        let shown = if self.props.active() { p } else { 1.0 - p };
        (shown as f32, p < 1.0)
    }

    pub fn visible(&self) -> bool {
        self.props.active() || self.opacity().1
    }

    fn control(
        this: &mut Self,
        key: &str,
        event: &ControlEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if key == "stop" && *event == ControlEvent::Clicked {
            let _ = this.shell.update(cx, |shell, cx| {
                shell.request("stop_recording", json!({}), cx)
            });
        }
    }

    fn t(&self, source: &str) -> String {
        tr(&self.locale, "RecordingOverlay", source)
    }

    fn dot(&self, window: &mut Window) -> AnyElement {
        let kit = &self.kit;
        let mut dot = div().relative().size(px(14.0)).flex_none();
        if self.props.duration_scale > 0.0 {
            let (scale, opacity) = pulse(self.started.elapsed().as_millis());
            let d = 14.0 * scale as f32;
            dot = dot.child(
                div()
                    .absolute()
                    .left(px(7.0 - d / 2.0))
                    .top(px(7.0 - d / 2.0))
                    .size(px(d))
                    .rounded(px(d / 2.0))
                    .bg(kit.c("danger").opacity(opacity as f32)),
            );
            window.request_animation_frame();
        }
        dot.child(
            div()
                .absolute()
                .left(px(1.0))
                .top(px(1.0))
                .size(px(12.0))
                .rounded(px(6.0))
                .bg(kit.c("danger")),
        )
        .into_any_element()
    }

    fn tnum() -> FontFeatures {
        FontFeatures(std::sync::Arc::new(vec![("tnum".into(), 1)]))
    }
}

impl Render for RecordingOverlay {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (opacity, fading) = self.opacity();
        if fading {
            window.request_animation_frame();
        }
        if !self.visible() {
            return div().into_any_element();
        }
        let kit = self.kit.clone();
        let props = self.props.clone();
        self.controls.begin();
        let line = |size: f64, weight: u16| px(kit.measure.line_height(size, weight) as f32);
        // Qt's proportional lineHeight adds the extra space under each line.
        let natural = kit.measure.line_height(14.0, 400) as f32;
        let (body, lead) = (natural * 1.15, natural * 0.15 / 2.0);
        let mut content = div().flex().flex_col().gap(px(16.0));
        if !props.recording {
            content = content.child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(4.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .line_height(line(13.0, 400))
                            .text_color(kit.c("textDim"))
                            .child(self.t("Recording starts in")),
                    )
                    .child(
                        div()
                            .text_size(px(56.0))
                            .line_height(line(56.0, 700))
                            .font_weight(FontWeight::BOLD)
                            .font_features(Self::tnum())
                            .child(props.countdown.to_string()),
                    )
                    .child(
                        div()
                            .text_size(px(14.0))
                            .line_height(line(14.0, 400))
                            .child(self.t("Switch to the app you want to record.")),
                    ),
            );
        } else {
            let elapsed = if self.frozen {
                0
            } else {
                self.started.elapsed().as_secs()
            };
            content = content.child(
                div()
                    .h(px(28.0))
                    // Qt's Text box centres 2 px higher than GPUI's line box.
                    .relative()
                    .top(px(-2.0))
                    .flex()
                    .items_center()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(px(10.0))
                            .child(self.dot(window))
                            .child(
                                div()
                                    .text_size(px(18.0))
                                    .font_weight(FontWeight::BOLD)
                                    .child(self.t("Recording")),
                            ),
                    )
                    .child(
                        div()
                            .text_size(px(15.0))
                            .text_color(kit.c("textDim"))
                            .font_features(Self::tnum())
                            .child(clock(elapsed)),
                    ),
            );
            let what = if props.mouse_movement {
                "Your keys, clicks and mouse movement are being recorded. When you stop, they're added as blocks to the end of the recording target (the strand with the red dot)."
            } else {
                "Your keys and clicks are being recorded. When you stop, they're added as blocks to the end of the recording target (the strand with the red dot)."
            };
            content = content.child(
                div()
                    .text_size(px(14.0))
                    .line_height(px(body))
                    .mt(px(-lead))
                    .mb(px(lead))
                    .child(self.t(what)),
            );
            if !props.shortcut.is_empty() {
                let template = self.t("Press %1 in any app to stop.");
                let at = template.find("%1").unwrap_or(template.len());
                let text = template.replacen("%1", &props.shortcut, 1);
                let bold = HighlightStyle {
                    color: Some(kit.c("text")),
                    font_weight: Some(FontWeight::BOLD),
                    ..Default::default()
                };
                content = content.child(
                    div()
                        .text_size(px(13.0))
                        .line_height(line(13.0, 400))
                        // Qt's rich text line is 2 px taller than plain text.
                        .mb(px(2.0))
                        .text_color(kit.c("textDim"))
                        .child(
                            StyledText::new(text)
                                .with_highlights([(at..at + props.shortcut.len(), bold)]),
                        ),
                );
            }
        }
        let stop = self.controls.get(
            "stop",
            Control::Button(Button {
                text: self.t(if props.recording {
                    "Stop recording"
                } else {
                    "Cancel"
                }),
                icon_name: if props.recording { "square" } else { "x" }.into(),
                icon_filled: props.recording,
                danger: props.recording,
                enabled: true,
                implicit_height: Some(34.0),
                ..Default::default()
            }),
            (None, Some(34.0)),
            Self::control,
            window,
            cx,
        );
        content = content
            .child(div().h(px(1.0)).bg(kit.c("borderSoft")))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(12.0))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_size(px(12.0))
                            .line_height(line(12.0, 400))
                            .text_color(kit.c("textDim"))
                            .child(self.t("Editing is paused while recording.")),
                    )
                    .child(stop),
            );
        self.controls.end();
        let card = div()
            .w(px(420.0))
            .max_w(gpui::relative(1.0))
            .mx(px(24.0))
            .p(px(24.0))
            .rounded(px(12.0))
            .bg(kit.c("panel"))
            .border_1()
            .border_color(kit.c(if props.recording {
                "dangerBorder"
            } else {
                "borderSoft"
            }))
            .child(content);
        div()
            .id("recording-overlay")
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .opacity(opacity)
            .font_family(FONT_FAMILY)
            .text_color(kit.c("text"))
            .bg(blockstitch_gpui::color("#c41a1b1d", 1.0))
            // Swallow clicks, drags and wheel turns so nothing behind can be edited.
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .child(card)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn props_follow_the_recording_phase() {
        let state = json!({
            "recording_phase": {"phase": "Countdown", "countdown": 3},
            "record_mouse_movement": true,
            "animation_speed": 0.0,
            "hotkey_bindings": [
                {"action": {"type": "RunMacro"}, "combo_display": "F6"},
                {"action": {"type": "StopRecording"}, "combo_display": "Ctrl+F9"}
            ]
        });
        let props = Props::from_state(&state);
        assert_eq!(
            props,
            Props {
                recording: false,
                countdown: 3,
                mouse_movement: true,
                shortcut: "Ctrl+F9".into(),
                duration_scale: 0.0,
            }
        );
        assert!(props.active());
        let idle = Props::from_state(&json!({"recording_phase": {"phase": "Idle"}}));
        assert!(!idle.active() && idle.shortcut.is_empty());
        let active = Props::from_state(&json!({"recording_phase": {"phase": "Active"}}));
        assert!(active.recording && active.countdown == 0);
    }

    #[test]
    fn clock_and_pulse() {
        assert_eq!(clock(5), "0:05");
        assert_eq!(clock(65), "1:05");
        assert_eq!(pulse(0), (1.0, 0.45));
        let (scale, opacity) = pulse(1099);
        assert!(scale > 2.19 && opacity < 0.01);
        assert_eq!(pulse(1200), (2.2, 0.0));
        assert_eq!(pulse(1400), (1.0, 0.45));
    }
}
