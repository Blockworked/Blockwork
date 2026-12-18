//! A pinned reading from the screen picker, with a copy button per row.

use std::rc::Rc;

use blockstitch_gpui::{
    FONT_FAMILY,
    controls::{ControlEvent, Kit},
};
use blockstitch_view::controls::Control;
use gpui::{
    Bounds, ClipboardItem, Context, Render, TitlebarOptions, WeakEntity, Window, WindowBounds,
    WindowDecorations, WindowOptions, div, prelude::*, px, size,
};
use serde_json::Value;

use crate::Shell;
use crate::page_controls::{Controls, button};
use crate::pages::tr;
use crate::screen_picker::Request;

pub const TITLE: &str = "Blockwork inspector";
const WIDTH: f32 = 380.0;
const EMPTY_HEIGHT: f32 = 32.0 + 38.0;

pub struct Inspector {
    shell: WeakEntity<Shell>,
    kit: Rc<Kit>,
    locale: String,
    reading: Option<Value>,
    error: String,
    controls: Controls,
}

fn rounded(v: &Value) -> String {
    format!("{}", v.as_f64().unwrap_or(0.0).round() as i64)
}

fn text(v: &Value) -> String {
    v.as_str().unwrap_or_default().to_owned()
}

/// The rows InspectorWindow shows for `reading`, empty values left out.
pub fn rows(locale: &str, reading: &Value) -> Vec<(String, String)> {
    let t = |s| tr(locale, "InspectorWindow", s);
    if reading.is_null() {
        return vec![];
    }
    let note = |part: &str| {
        reading["notes"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|n| n[0] == part)
            .map(|n| text(&n[1]))
            .unwrap_or_default()
    };
    let w = &reading["window"];
    let e = &reading["element"];
    let has_w = w.is_object();
    let element = e.is_object() && e["window_only"] != true;
    let on = |cond: bool, v: String| if cond { v } else { String::new() };
    let out = vec![
        (
            t("Mouse on screen"),
            format!("{}, {}", rounded(&reading["x"]), rounded(&reading["y"])),
        ),
        (
            t("Window"),
            if has_w {
                text(&w["title"])
            } else {
                Some(note("window"))
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| t("None"))
            },
        ),
        (t("App"), on(has_w, text(&w["app"]))),
        (
            t("Process ID"),
            on(
                has_w && w["pid"].as_u64().is_some_and(|p| p > 0),
                w["pid"].to_string(),
            ),
        ),
        (
            t("Mouse in window"),
            on(
                has_w,
                format!("{}, {}", rounded(&w["mouse_x"]), rounded(&w["mouse_y"])),
            ),
        ),
        (
            t("Window position"),
            on(has_w, format!("{}, {}", rounded(&w["x"]), rounded(&w["y"]))),
        ),
        (
            t("Window size"),
            on(
                has_w,
                format!("{} \u{d7} {}", rounded(&w["width"]), rounded(&w["height"])),
            ),
        ),
        (
            t("Color"),
            Some(text(&reading["color"]))
                .filter(|c| !c.is_empty())
                .unwrap_or_else(|| note("color")),
        ),
        (
            t("Element"),
            if element {
                Some(text(&e["name"]))
                    .filter(|n| !n.is_empty())
                    .unwrap_or_else(|| t("Unnamed %1").replace("%1", &text(&e["role"])))
            } else {
                note("element")
            },
        ),
        (t("Element role"), on(element, text(&e["role"]))),
    ];
    out.into_iter().filter(|(_, v)| !v.is_empty()).collect()
}

impl Inspector {
    pub fn reading(&mut self, result: Result<Value, String>, cx: &mut Context<Self>) {
        match result {
            Ok(data) => {
                self.error.clear();
                self.reading = Some(data);
            }
            Err(error) => self.error = error,
        }
        cx.notify();
    }

    fn control(
        this: &mut Self,
        key: &str,
        event: &ControlEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if *event != ControlEvent::Clicked {
            return;
        }
        if key == "pick" {
            let _ = this.shell.update(cx, |shell, cx| {
                shell.start_pick(Request::Inspect, window, cx)
            });
            return;
        }
        let Some(i) = key
            .strip_prefix("copy:")
            .and_then(|i| i.parse::<usize>().ok())
        else {
            return;
        };
        let rows = rows(&this.locale, this.reading.as_ref().unwrap_or(&Value::Null));
        if let Some((_, value)) = rows.get(i) {
            cx.write_to_clipboard(ClipboardItem::new_string(value.clone()));
        }
    }

    fn height(&self) -> f32 {
        let rows = rows(&self.locale, self.reading.as_ref().unwrap_or(&Value::Null)).len() as f32;
        let error = if self.error.is_empty() {
            0.0
        } else {
            8.0 + 16.0
        };
        // Picker, then 26 px rows, 8 apart, inside 16 px margins.
        EMPTY_HEIGHT + error + rows * (26.0 + 8.0)
    }
}

impl Render for Inspector {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kit = self.kit.clone();
        let wanted = self.height();
        // KWin can discard a resize while the inspector is still minimized.
        if window.is_visible() && (f32::from(window.viewport_size().height) - wanted).abs() > 0.5 {
            window.resize(size(px(WIDTH), px(wanted)));
            window.request_animation_frame();
        }
        let rows = rows(&self.locale, self.reading.as_ref().unwrap_or(&Value::Null));
        let color_name = tr(&self.locale, "InspectorWindow", "Color");
        self.controls.begin();
        let t = |s| tr(&self.locale, "InspectorWindow", s);
        let (label, hint) = if self.reading.is_some() {
            (t("Pick again"), t("Pinned"))
        } else {
            (t("Pick"), t("Select a point on screen to inspect."))
        };
        let mut spec = button(label, "crosshair");
        spec.primary = true;
        let pick = self.controls.get(
            "pick",
            Control::Button(spec),
            (None, None),
            Self::control,
            window,
            cx,
        );
        let mut column = div().p(px(16.0)).flex().flex_col().gap(px(8.0)).child(
            div().flex().items_center().gap(px(10.0)).child(pick).child(
                div()
                    .text_size(px(12.0))
                    .text_color(kit.c("textDim"))
                    .child(hint),
            ),
        );
        if !self.error.is_empty() {
            column = column.child(div().text_color(kit.c("danger")).child(self.error.clone()));
        }
        for (i, (name, value)) in rows.into_iter().enumerate() {
            let swatch = (name == color_name && value.starts_with('#')).then(|| {
                div()
                    .size(px(14.0))
                    .flex_none()
                    .rounded(px(3.0))
                    .border_1()
                    .border_color(kit.c("border"))
                    .bg(blockstitch_gpui::color(&value, 1.0))
            });
            let copy = self.controls.get(
                &format!("copy:{i}"),
                Control::Button(button("", "copy")),
                (Some(30.0), Some(26.0)),
                Self::control,
                window,
                cx,
            );
            column = column.child(
                div()
                    .h(px(26.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .text_size(px(12.0))
                    .child(
                        div()
                            .w(px(120.0))
                            .flex_none()
                            .text_color(kit.c("textDim"))
                            .child(name),
                    )
                    .children(swatch)
                    .child(div().flex_1().min_w_0().truncate().child(value))
                    .child(copy),
            );
        }
        self.controls.end();
        div()
            .size_full()
            .bg(kit.c("panel"))
            .text_color(kit.c("text"))
            .text_size(px(13.0))
            .font_family(FONT_FAMILY)
            .line_height(px(16.0))
            .child(column)
    }
}

impl Shell {
    /// "Inspector…": shows the inspector window, or raises it.
    pub(crate) fn open_inspector(&mut self, cx: &mut Context<Self>) {
        if let Some(handle) = self.pages.inspector
            && handle
                .update(cx, |_, window, _| window.activate_window())
                .is_ok()
        {
            return;
        }
        let shell = cx.entity().downgrade();
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let title = TITLE;
        let bounds = Bounds::centered(None, size(px(WIDTH), px(EMPTY_HEIGHT)), cx);
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(320.0), px(EMPTY_HEIGHT))),
                app_id: Some("com.blockworked.Blockwork.GPUI".into()),
                titlebar: Some(TitlebarOptions {
                    title: Some(title.into()),
                    ..Default::default()
                }),
                window_decorations: Some(WindowDecorations::Server),
                ..Default::default()
            },
            move |window, cx| {
                cx.new(|cx| {
                    cx.observe_window_visibility(window, |_: &mut Inspector, _, _, cx| cx.notify())
                        .detach();
                    Inspector {
                        shell,
                        controls: Controls::new(kit.clone()),
                        kit,
                        locale,
                        reading: None,
                        error: String::new(),
                    }
                })
            },
        );
        cx.spawn(async move |shell, cx| {
            if let Ok(handle) = opened.await {
                let _ = shell.update(cx, |shell, _| shell.pages.inspector = Some(handle));
            }
        })
        .detach();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn rows_follow_the_qml() {
        assert!(rows("", &Value::Null).is_empty());
        let none = rows(
            "",
            &json!({"x": 10.4, "y": 20.6, "notes": [["color", "Can't read the screen"]]}),
        );
        assert_eq!(none[0], ("Mouse on screen".into(), "10, 21".into()));
        assert_eq!(none[1], ("Window".into(), "None".into()));
        assert_eq!(none[2], ("Color".into(), "Can't read the screen".into()));
        let full = rows(
            "",
            &json!({"x": 5, "y": 6, "color": "#ff0000",
                "window": {"title": "Notes", "app": "kate", "pid": 42, "mouse_x": 1, "mouse_y": 2,
                    "x": 3, "y": 4, "width": 640, "height": 480},
                "element": {"name": "", "role": "push button", "window_only": false}}),
        );
        let names: Vec<_> = full.iter().map(|r| r.0.as_str()).collect();
        assert_eq!(
            names,
            [
                "Mouse on screen",
                "Window",
                "App",
                "Process ID",
                "Mouse in window",
                "Window position",
                "Window size",
                "Color",
                "Element",
                "Element role"
            ]
        );
        assert_eq!(full[6].1, "640 \u{d7} 480");
        assert_eq!(full[8].1, "Unnamed push button");
    }
}
