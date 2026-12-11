//! InspectorWindow.qml: what is under the mouse (window, mouse position,
//! pixel color, native UI element), each row with a copy button. Pointing at
//! the inspector keeps the last reading so its buttons can be reached.

use std::{rc::Rc, time::Duration};

use blockstitch_gpui::{
    FONT_FAMILY,
    controls::{ControlEvent, Kit},
};
use blockstitch_view::controls::Control;
use gpui::{
    Bounds, ClipboardItem, Context, Render, TitlebarOptions, WeakEntity, Window, WindowBounds,
    WindowDecorations, WindowOptions, div, prelude::*, px, size,
};
use serde_json::{Value, json};

use crate::Shell;
use crate::page_controls::{Controls, button};
use crate::pages::{Wait, tr};

/// The title, which `inspect_mouse` skips so the inspector never reads itself.
pub const TITLE: &str = "Blockwork inspector";
const WIDTH: f32 = 380.0;

pub struct Inspector {
    shell: WeakEntity<Shell>,
    kit: Rc<Kit>,
    locale: String,
    reading: Option<Value>,
    error: String,
    asking: bool,
    ticks: u64,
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
    fn hint(&self, window: &Window) -> String {
        let t = |s| tr(&self.locale, "InspectorWindow", s);
        if window.is_window_hovered() {
            t("Paused while the mouse is over this window.")
        } else {
            t("Move the mouse over any window. Point here to pause and copy a value.")
        }
    }

    /// Asks for a reading, unless one is on its way or the mouse is here.
    fn refresh(&mut self, window: &Window, cx: &mut Context<Self>) {
        if self.asking || window.is_window_hovered() {
            cx.notify();
            return;
        }
        self.asking = true;
        // The color takes a screenshot, so it's read once a second.
        let color =
            self.ticks % 4 == 0 || self.reading.as_ref().is_none_or(|r| r["color"].is_null());
        self.ticks += 1;
        let args = json!({"ignore": TITLE, "color": color});
        let sent = self.shell.update(cx, |shell, cx| {
            shell.page_call("inspect_mouse", args, Wait::Inspector, cx);
        });
        if sent.is_err() {
            self.asking = false;
        }
    }

    pub fn reading(&mut self, data: Option<Value>, error: Option<String>, cx: &mut Context<Self>) {
        self.asking = false;
        if let Some(error) = error {
            self.error = error;
        } else {
            self.error.clear();
            let mut data = data.unwrap_or_default();
            // A reading without its color keeps the last one.
            if data["color"].is_null()
                && let Some(old) = self.reading.as_ref().filter(|r| !r["color"].is_null())
            {
                data["color"] = old["color"].clone();
            }
            self.reading = Some(data);
        }
        cx.notify();
    }

    fn control(
        this: &mut Self,
        key: &str,
        event: &ControlEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if *event != ControlEvent::Clicked {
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
        // Hint (two lines at 380 px), then 26 px rows, 8 apart, inside 16 px margins.
        32.0 + 30.0 + error + rows * (26.0 + 8.0)
    }
}

impl Render for Inspector {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let kit = self.kit.clone();
        let wanted = self.height();
        if (f32::from(window.viewport_size().height) - wanted).abs() > 0.5 {
            window.resize(size(px(WIDTH), px(wanted)));
        }
        let rows = rows(&self.locale, self.reading.as_ref().unwrap_or(&Value::Null));
        let color_name = tr(&self.locale, "InspectorWindow", "Color");
        self.controls.begin();
        let mut column = div().p(px(16.0)).flex().flex_col().gap(px(8.0)).child(
            div()
                .text_size(px(12.0))
                .text_color(kit.c("textDim"))
                .child(self.hint(window)),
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
        let bounds = Bounds::centered(None, size(px(WIDTH), px(62.0)), cx);
        let opened = cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(320.0), px(62.0))),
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
                    // Reads every 250 ms while the window is open.
                    cx.spawn_in(window, async move |this, cx| {
                        loop {
                            if this
                                .update_in(cx, |this: &mut Inspector, window, cx| {
                                    this.refresh(window, cx)
                                })
                                .is_err()
                            {
                                break;
                            }
                            cx.background_executor()
                                .timer(Duration::from_millis(250))
                                .await;
                        }
                    })
                    .detach();
                    Inspector {
                        shell,
                        controls: Controls::new(kit.clone()),
                        kit,
                        locale,
                        reading: None,
                        error: String::new(),
                        asking: false,
                        ticks: 0,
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
