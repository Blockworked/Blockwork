//! ElementPickerOverlay.qml: outlines and names the window or element under
//! the pointer on every monitor. The daemon answers in screen coordinates.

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
    AnyElement, Context, CursorStyle, Entity, EventEmitter, FocusHandle, Focusable, FontWeight,
    KeyDownEvent, MouseButton, MouseDownEvent, MouseMoveEvent, Render, Subscription, Window, div,
    prelude::*, px,
};
use serde_json::{Value, json};

use crate::overlay_window::{Mapping, Rect, Target};
use crate::page_controls::Controls;
use crate::pages::tr;

/// The overlay's own windows, which the daemon skips when hit testing.
pub const TITLE: &str = "Blockwork element picker";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Element,
    Window,
    Inspect,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ElementEvent {
    /// Ask the daemon `command`; answer with [`ElementPick::answer`].
    Ask {
        command: &'static str,
        args: Value,
        ticket: u64,
        pick: bool,
    },
    Picked(Value),
    Inspected(Result<Value, String>),
    Canceled,
    SearchInstead,
    TurnOnAutomation,
}

fn text(v: &Value) -> &str {
    v.as_str().unwrap_or_default()
}

/// The tag's first line for `hit`.
pub fn describe(locale: &str, window_mode: bool, hit: &Value) -> String {
    let t = |s| tr(locale, "ElementPickerOverlay", s);
    if hit.is_null() {
        return String::new();
    }
    let or = |a: &str, b: &str| {
        if a.is_empty() {
            b.to_owned()
        } else {
            a.to_owned()
        }
    };
    if window_mode {
        return or(
            &or(text(&hit["title"]), text(&hit["app"])),
            &t("Untitled window"),
        );
    }
    if hit["window_only"] == true {
        return or(text(&hit["window"]), text(&hit["app"]));
    }
    if hit["role"] == "password text" {
        return t("Password field");
    }
    let role = or(text(&hit["role"]), &t("element"));
    or(text(&hit["name"]), &t("Unnamed %1").replace("%1", &role))
}

/// The tag's second line for `hit`.
pub fn detail(locale: &str, window_mode: bool, hit: &Value) -> String {
    let t = |s| tr(locale, "ElementPickerOverlay", s);
    if hit.is_null() {
        return String::new();
    }
    if window_mode {
        let (title, app) = (text(&hit["title"]), text(&hit["app"]));
        return if !title.is_empty() && title != app {
            app.to_owned()
        } else {
            String::new()
        };
    }
    if hit["window_only"] == true {
        return t("This window doesn't describe its controls to Blockwork");
    }
    if hit["role"] == "password text" {
        return t("Password fields can't be picked or read");
    }
    let (app, win, role) = (text(&hit["app"]), text(&hit["window"]), text(&hit["role"]));
    let place = if !win.is_empty() && win != app {
        format!("{app} \u{b7} {win}")
    } else {
        app.to_owned()
    };
    let role = if role.is_empty() {
        String::new()
    } else {
        format!("{role} \u{b7} ")
    };
    let disabled = if hit["enabled"] == true {
        String::new()
    } else {
        format!(" \u{b7} {}", t("disabled"))
    };
    format!("{role}{place}{disabled}")
}

/// A hit's screen box in overlay coordinates.
pub fn local_box(mapping: &Mapping, hit: &Value) -> Option<Rect> {
    let n = |k: &str| hit[k].as_f64();
    let (x, y) = mapping.to_local(n("x")?, n("y")?);
    Some((
        x,
        y,
        n("width")? / mapping.factor,
        n("height")? / mapping.factor,
    ))
}

/// Whether `b` shows at all on an overlay `size`.
pub fn box_here(b: Rect, size: (f64, f64)) -> bool {
    b.0 < size.0 && b.1 < size.1 && b.0 + b.2 > 0.0 && b.1 + b.3 > 0.0
}

/// Where the tag `tag` big goes beside box `b` in an overlay `size`.
pub fn tag_at(b: Rect, tag: (f64, f64), size: (f64, f64)) -> (f64, f64) {
    let x = b.0.min(size.0 - tag.0 - 8.0).max(8.0);
    let below = b.1 + b.3 + 8.0;
    let y = if below + tag.1 + 8.0 < size.1 {
        below
    } else {
        (b.1 - tag.1 - 8.0).max(8.0)
    };
    (x, y)
}

/// The hover outline easing to its new box (Motion.quick, OutCubic).
#[derive(Debug, Clone, Copy)]
struct Tween {
    from: Rect,
    to: Rect,
    at: Instant,
}

impl Tween {
    fn now(&self, duration: f64) -> (Rect, bool) {
        let t = self.at.elapsed().as_secs_f64() * 1000.0;
        if duration <= 0.0 || t >= duration {
            return (self.to, false);
        }
        let p = out_cubic(t / duration);
        let mix = |a: f64, b: f64| a + (b - a) * p;
        (
            (
                mix(self.from.0, self.to.0),
                mix(self.from.1, self.to.1),
                mix(self.from.2, self.to.2),
                mix(self.from.3, self.to.3),
            ),
            true,
        )
    }
}

/// What every monitor's overlay shares.
pub struct ElementPick {
    pub mode: Mode,
    /// Settings > Access > Native UI automation is off; the bar offers it.
    pub automation_off: bool,
    pub hover: Value,
    pub message: String,
    pub picking: bool,
    pub locale: String,
    pub kit: Rc<Kit>,
    pub duration_scale: f64,
    ticket: u64,
    pending: Option<(f64, f64)>,
    asking: bool,
}

impl EventEmitter<ElementEvent> for ElementPick {}

impl ElementPick {
    pub fn new(
        mode: Mode,
        automation_off: bool,
        locale: String,
        kit: Rc<Kit>,
        duration_scale: f64,
    ) -> Self {
        Self {
            mode,
            automation_off,
            hover: Value::Null,
            message: String::new(),
            picking: false,
            locale,
            kit,
            duration_scale,
            ticket: 0,
            pending: None,
            asking: false,
        }
    }

    fn t(&self, source: &str) -> String {
        tr(&self.locale, "ElementPickerOverlay", source)
    }

    /// Hover lookups: one at a time, always for the latest point.
    pub fn look_at(&mut self, point: (f64, f64), cx: &mut Context<Self>) {
        if self.automation_off || self.picking {
            return;
        }
        self.pending = Some(point);
        if !self.asking {
            self.ask_next(cx);
        }
    }

    fn ask_next(&mut self, cx: &mut Context<Self>) {
        if self.picking {
            return;
        }
        let Some((x, y)) = self.pending.take() else {
            return;
        };
        self.asking = true;
        self.ticket += 1;
        cx.emit(ElementEvent::Ask {
            command: if self.mode != Mode::Element {
                "window_at"
            } else {
                "native_ui_element_at"
            },
            args: json!({"x": x, "y": y, "ignore": TITLE}),
            ticket: self.ticket,
            pick: false,
        });
    }

    pub fn pick_at(&mut self, (x, y): (f64, f64), cx: &mut Context<Self>) {
        if self.picking || self.automation_off {
            return;
        }
        self.picking = true;
        self.message.clear();
        self.ticket += 1;
        let ask = ElementEvent::Ask {
            command: match self.mode {
                Mode::Inspect => "inspect_at",
                Mode::Window => "window_at",
                Mode::Element => "native_ui_pick",
            },
            args: json!({"x": x, "y": y, "ignore": TITLE}),
            ticket: self.ticket,
            pick: true,
        };
        if self.mode == Mode::Inspect {
            // Give every overlay time to draw a clear frame before sampling the pixel.
            cx.spawn(async move |this, cx| {
                cx.background_executor()
                    .timer(Duration::from_millis(150))
                    .await;
                let _ = this.update(cx, |_, cx| cx.emit(ask));
            })
            .detach();
        } else {
            cx.emit(ask);
        }
        cx.notify();
    }

    /// The daemon's reply to an [`ElementEvent::Ask`].
    pub fn answer(
        &mut self,
        ticket: u64,
        pick: bool,
        data: Option<Value>,
        error: Option<String>,
        cx: &mut Context<Self>,
    ) {
        if pick {
            if !self.picking {
                return;
            }
            if self.mode == Mode::Inspect {
                let result = match error {
                    Some(error) => Err(error),
                    None => data
                        .filter(Value::is_object)
                        .ok_or_else(|| self.t("Couldn't read this point. Pick again.")),
                };
                cx.emit(ElementEvent::Inspected(result));
                return;
            }
            self.picking = false;
            let data = data.unwrap_or_default();
            if let Some(error) = error {
                self.message = error;
            } else if data.is_null() {
                self.message = self.t(if self.mode == Mode::Window {
                    "There's no window there. Point at an app window."
                } else {
                    "There's no app window there. Point at a control in another app."
                });
            } else if self.mode == Mode::Window && text(&data["title"]).trim().is_empty() {
                self.message = self.t("This window has no available title. Choose another window.");
            } else {
                cx.emit(ElementEvent::Picked(data));
            }
            cx.notify();
            return;
        }
        self.asking = false;
        if !self.picking && ticket == self.ticket {
            match error {
                Some(error) => {
                    self.message = error;
                    self.hover = Value::Null;
                }
                None => {
                    self.message.clear();
                    self.hover = data.unwrap_or_default();
                }
            }
        }
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(30))
                .await;
            let _ = this.update(cx, |this, cx| {
                if !this.asking {
                    this.ask_next(cx);
                }
            });
        })
        .detach();
    }
}

/// One monitor's overlay window.
pub struct ElementView {
    model: Entity<ElementPick>,
    target: Target,
    controls: Controls,
    focus: FocusHandle,
    focused: bool,
    tween: Option<Tween>,
    _observe: Subscription,
}

impl ElementView {
    pub fn new(model: Entity<ElementPick>, target: Target, cx: &mut Context<Self>) -> Self {
        let observe = cx.observe(&model, |_, _, cx| cx.notify());
        let kit = model.read(cx).kit.clone();
        Self {
            model,
            target,
            controls: Controls::new(kit),
            focus: cx.focus_handle(),
            focused: false,
            tween: None,
            _observe: observe,
        }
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
        this.model
            .update(cx, |m, cx| match key.split(':').next().unwrap_or("") {
                "on" => {
                    m.automation_off = false;
                    m.message.clear();
                    cx.emit(ElementEvent::TurnOnAutomation);
                    cx.notify();
                }
                "list" => cx.emit(ElementEvent::SearchInstead),
                "cancel" => cx.emit(ElementEvent::Canceled),
                _ => {}
            });
    }

    fn bar(
        &mut self,
        panel: Rect,
        i: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let m = self.model.read(cx);
        let kit = m.kit.clone();
        let (off, window_mode, message) =
            (m.automation_off, m.mode != Mode::Element, m.message.clone());
        let prompt = m.t(if off {
            "Picking elements needs native UI automation, which is off"
        } else if m.mode == Mode::Inspect {
            "Click a point to inspect it. Press Esc to cancel."
        } else if window_mode {
            "Click the window you want to use"
        } else if m.picking {
            "Reading the app\u{2026}"
        } else {
            "Click a button, field or slider in another app"
        });
        let labels = (m.t("Turn on"), m.t("Search a list"), m.t("Cancel"));
        let mut row = div()
            .flex()
            .items_center()
            .justify_center()
            .gap(px(10.0))
            .child(crate::frame::icon(&kit, "scan", 16.0, "accent"))
            .child(div().text_size(px(13.0)).child(prompt));
        let mut button = |this: &mut Self, key: &str, spec: Button| {
            this.controls.get(
                &format!("{key}:{i}"),
                Control::Button(Button {
                    enabled: true,
                    ..spec
                }),
                (None, None),
                Self::control,
                window,
                cx,
            )
        };
        if off {
            row = row.child(button(
                self,
                "on",
                Button {
                    text: labels.0,
                    primary: true,
                    ..Default::default()
                },
            ));
        }
        if !window_mode {
            row = row.child(button(
                self,
                "list",
                Button {
                    text: labels.1,
                    icon_name: "list".into(),
                    ..Default::default()
                },
            ));
        }
        row = row.child(button(
            self,
            "cancel",
            Button {
                text: labels.2,
                ..Default::default()
            },
        ));
        let mut column = div()
            .flex()
            .flex_col()
            .items_center()
            .gap(px(6.0))
            .child(row);
        if !message.is_empty() {
            column = column.child(
                div()
                    .max_w(px(560.0))
                    .text_size(px(12.0))
                    .text_color(kit.c("danger"))
                    .child(message),
            );
        }
        div()
            .absolute()
            .left(px(panel.0 as f32))
            .top(px(panel.1 as f32 + 16.0))
            .w(px(panel.2 as f32))
            .flex()
            .justify_center()
            .child(
                div()
                    .id(("element-bar", i))
                    .max_w(px(panel.2 as f32 - 32.0))
                    .px(px(12.0))
                    .py(px(8.0))
                    .rounded(px(10.0))
                    .bg(kit.c("panel").alpha(0.96))
                    .border_1()
                    .border_color(kit.c("border"))
                    // Keep the pointer's hover and clicks from reaching the screen under the bar.
                    .occlude()
                    .child(column),
            )
            .into_any_element()
    }
}

impl Focusable for ElementView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for ElementView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let surface = self.target.surface(window);
        if !self.focused {
            self.focused = true;
            window.focus(&self.focus, cx);
        }
        let m = self.model.read(cx);
        let kit = m.kit.clone();
        let mapping = surface.mapping;
        let duration = 110.0 * m.duration_scale;
        let window_mode = m.mode != Mode::Element;
        let hover = m.hover.clone();
        let picking = m.picking;
        let locale = m.locale.clone();
        let target_box = local_box(&mapping, &hover).filter(|b| box_here(*b, surface.size));
        let shown = match (target_box, self.tween) {
            (Some(to), Some(t)) if t.to != to => {
                let (from, _) = t.now(duration);
                self.tween = Some(Tween {
                    from,
                    to,
                    at: Instant::now(),
                });
                Some(from)
            }
            (Some(_), Some(t)) => {
                let (now, moving) = t.now(duration);
                if moving {
                    window.request_animation_frame();
                }
                Some(now)
            }
            (Some(to), None) => {
                self.tween = Some(Tween {
                    from: to,
                    to,
                    at: Instant::now(),
                });
                Some(to)
            }
            (None, _) => {
                self.tween = None;
                None
            }
        };
        if self.tween.is_some_and(|t| t.now(duration).1) {
            window.request_animation_frame();
        }
        let root = div()
            .id("element-overlay")
            .size_full()
            .relative()
            .font_family(FONT_FAMILY)
            .text_color(kit.c("text"))
            .track_focus(&self.focus)
            .cursor(if picking {
                CursorStyle::Arrow
            } else {
                CursorStyle::Crosshair
            })
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, _, cx| {
                if e.keystroke.key == "escape" {
                    this.model
                        .update(cx, |_, cx| cx.emit(ElementEvent::Canceled));
                }
            }))
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, _, cx| {
                let p = mapping.to_screen(
                    f64::from(f32::from(e.position.x)),
                    f64::from(f32::from(e.position.y)),
                );
                this.model.update(cx, |m, cx| m.look_at(p, cx));
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    let p = mapping.to_screen(
                        f64::from(f32::from(e.position.x)),
                        f64::from(f32::from(e.position.y)),
                    );
                    this.model.update(cx, |m, cx| m.pick_at(p, cx));
                }),
            );
        if picking && m.mode == Mode::Inspect {
            return root;
        }
        let root = root
            // A faint veil, so it's clear the screen is being picked from.
            .child(
                div()
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full()
                    .bg(blockstitch_gpui::color("#14000000", 1.0)),
            );
        let mut layer = div().absolute().top_0().left_0().size_full();
        if let Some((x, y, w, h)) = shown {
            let window_only = hover["window_only"] == true;
            layer = layer.child(
                div()
                    .absolute()
                    .left(px(x as f32 - 2.0))
                    .top(px(y as f32 - 2.0))
                    .w(px(w as f32 + 4.0))
                    .h(px(h as f32 + 4.0))
                    .rounded(px(3.0))
                    .bg(kit.c("accent").alpha(if window_only { 0.06 } else { 0.16 }))
                    .border_2()
                    .border_color(kit.c(if window_only { "textDim" } else { "accent" })),
            );
            let name = describe(&locale, window_mode, &hover);
            let more = detail(&locale, window_mode, &hover);
            let show_more = !window_mode || !more.is_empty();
            let nw = crate::overlay_window::text_width(window, &name, 13.0, true);
            let nh = kit.measure.text(&name, 13.0, 700).1;
            let (dw, dh) = if show_more {
                (
                    crate::overlay_window::text_width(window, &more, 12.0, false),
                    kit.measure.text(&more, 12.0, 400).1,
                )
            } else {
                (0.0, 0.0)
            };
            let tw = (nw.max(dw) + 22.0).min(420.0);
            let th = nh + if show_more { 2.0 + dh } else { 0.0 } + 14.0;
            let (tx, ty) = tag_at((x, y, w, h), (tw, th), surface.size);
            let mut column = div().flex().flex_col().gap(px(2.0)).child(
                div()
                    .truncate()
                    .text_size(px(13.0))
                    .font_weight(FontWeight::BOLD)
                    .child(name),
            );
            if show_more {
                column = column.child(
                    div()
                        .truncate()
                        .text_size(px(12.0))
                        .text_color(kit.c("textDim"))
                        .child(more),
                );
            }
            layer = layer.child(
                div()
                    .absolute()
                    .left(px(tx as f32))
                    .top(px(ty as f32))
                    .w(px(tw as f32))
                    .h(px(th as f32))
                    .px(px(10.0))
                    .rounded(px(6.0))
                    .bg(kit.c("window").alpha(0.96))
                    .border_1()
                    .border_color(kit.c("border"))
                    .flex()
                    .flex_col()
                    .justify_center()
                    .child(column),
            );
        }
        self.controls.begin();
        let bars: Vec<AnyElement> = surface
            .panels
            .iter()
            .enumerate()
            .map(|(i, panel)| self.bar(*panel, i, window, cx))
            .collect();
        self.controls.end();
        root.child(layer).children(bars)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay_window::Backend;

    #[test]
    fn tags_describe_like_the_qt_overlay() {
        let button = json!({"name": "Save", "role": "push button", "app": "Kate", "window": "notes.txt", "enabled": true});
        assert_eq!(describe("", false, &button), "Save");
        assert_eq!(
            detail("", false, &button),
            "push button \u{b7} Kate \u{b7} notes.txt"
        );
        let unnamed =
            json!({"role": "slider", "app": "Mixer", "window": "Mixer", "enabled": false});
        assert_eq!(describe("", false, &unnamed), "Unnamed slider");
        assert_eq!(
            detail("", false, &unnamed),
            "slider \u{b7} Mixer \u{b7} disabled"
        );
        let password = json!({"role": "password text", "app": "Login"});
        assert_eq!(describe("", false, &password), "Password field");
        let only = json!({"window_only": true, "window": "", "app": "Game"});
        assert_eq!(describe("", false, &only), "Game");
        let win = json!({"title": "notes.txt - Kate", "app": "Kate"});
        assert_eq!(describe("", true, &win), "notes.txt - Kate");
        assert_eq!(detail("", true, &win), "Kate");
        assert_eq!(
            detail("", true, &json!({"title": "Kate", "app": "Kate"})),
            ""
        );
        assert_eq!(
            describe("", true, &json!({"title": "", "app": ""})),
            "Untitled window"
        );
    }

    #[test]
    fn boxes_and_tags_land_inside_the_overlay() {
        let x11 = Mapping::new(Backend::X11, (0.0, 0.0), 2.0);
        let hit = json!({"x": 200, "y": 100, "width": 400, "height": 60});
        let b = local_box(&x11, &hit).unwrap();
        assert_eq!(b, (100.0, 50.0, 200.0, 30.0));
        assert!(box_here(b, (800.0, 600.0)));
        assert!(!box_here((900.0, 0.0, 10.0, 10.0), (800.0, 600.0)));
        // Below the box when it fits, else above it, kept 8 px from the edges.
        assert_eq!(tag_at(b, (120.0, 40.0), (800.0, 600.0)), (100.0, 88.0));
        assert_eq!(
            tag_at((750.0, 560.0, 40.0, 20.0), (120.0, 40.0), (800.0, 600.0)),
            (672.0, 512.0)
        );
        assert_eq!(
            tag_at((-50.0, 0.0, 800.0, 590.0), (120.0, 40.0), (800.0, 600.0)),
            (8.0, 8.0)
        );
        assert_eq!(local_box(&x11, &Value::Null), None);
    }
}
