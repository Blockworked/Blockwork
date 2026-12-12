//! ScreenOverlay.qml: a see-through layer over every monitor to click a point
//! or drag out a region on the live screen. Reports screen coordinates (the
//! space the daemon's capture and mouse blocks use).

use std::{rc::Rc, time::Duration};

use blockstitch_gpui::{
    FONT_FAMILY,
    controls::{ControlEvent, Kit},
};
use blockstitch_view::{
    controls::{Button, Control},
    measure::TextMeasure,
};
use gpui::{
    AnyElement, Context, CursorStyle, EventEmitter, FocusHandle, Focusable, KeyDownEvent,
    MouseButton, MouseDownEvent, MouseMoveEvent, MouseUpEvent, Render, Subscription, Window, div,
    prelude::*, px,
};

use crate::overlay_window::{Mapping, Rect, Target};
use crate::page_controls::Controls;
use crate::pages::tr;

/// The drag (or click) on one overlay, in that overlay's coordinates.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Selection {
    pub screen: Option<usize>,
    pub selecting: bool,
    pub has_selection: bool,
    /// Only a dragged region counts (capturing an image).
    pub require_region: bool,
    pub rect: Rect,
    anchor: (f64, f64),
}

impl Selection {
    pub fn press(&mut self, screen: usize, x: f64, y: f64) {
        self.anchor = (x, y);
        self.screen = Some(screen);
        self.has_selection = false;
        self.selecting = true;
        self.rect = (x, y, 0.0, 0.0);
    }

    /// Follows the pointer, kept inside the overlay `size` it started on.
    pub fn drag(&mut self, screen: usize, x: f64, y: f64, size: (f64, f64)) {
        if !self.selecting || self.screen != Some(screen) {
            return;
        }
        let (x, y) = (x.clamp(0.0, size.0), y.clamp(0.0, size.1));
        let (ax, ay) = self.anchor;
        self.rect = (ax.min(x), ay.min(y), (x - ax).abs(), (y - ay).abs());
    }

    /// Ends a drag; a click where a point is enough picks it, returned here.
    pub fn release(&mut self) -> Option<(usize, (f64, f64))> {
        if !self.selecting {
            return None;
        }
        self.selecting = false;
        if self.rect.2 >= 3.0 && self.rect.3 >= 3.0 {
            self.has_selection = true;
            None
        } else if !self.require_region {
            self.screen.map(|s| (s, self.anchor))
        } else {
            None
        }
    }

    /// The selection shown on overlay `screen`, if any.
    pub fn on(&self, screen: usize) -> Option<Rect> {
        (self.screen == Some(screen) && (self.selecting || self.has_selection)).then_some(self.rect)
    }
}

/// A local box as the screen rectangle the pick reports.
pub fn to_screen(mapping: &Mapping, (x, y, w, h): Rect) -> Rect {
    let (sx, sy) = mapping.to_screen(x, y);
    (sx, sy, w * mapping.factor, h * mapping.factor)
}

/// The four dimmed bands around `hole` in an overlay `size`.
pub fn shades(size: (f64, f64), hole: Option<Rect>) -> [Rect; 4] {
    let (w, h) = size;
    let (hx, hy, hw, hh) = hole.unwrap_or_default();
    [
        (0.0, 0.0, w, hy),
        (0.0, hy + hh, w, h - hy - hh),
        (0.0, hy, hx, hh),
        (hx + hw, hy, w - hx - hw, hh),
    ]
}

#[derive(Debug, Clone, PartialEq)]
pub enum PickEvent {
    Picked(Rect),
    Canceled,
}

/// What every monitor's overlay shares.
pub struct ScreenPick {
    pub selection: Selection,
    pub hint: String,
    pub locale: String,
    pub kit: Rc<Kit>,
    /// The pick is made: overlays draw nothing for a moment before they
    /// close, so a compositor's close effect animates an empty window.
    pub clearing: bool,
    mappings: Vec<Mapping>,
}

impl EventEmitter<PickEvent> for ScreenPick {}

impl ScreenPick {
    pub fn new(require_region: bool, hint: String, locale: String, kit: Rc<Kit>) -> Self {
        Self {
            selection: Selection {
                require_region,
                ..Default::default()
            },
            hint,
            locale,
            kit,
            clearing: false,
            mappings: vec![],
        }
    }

    fn mapping(&self, screen: usize) -> Mapping {
        self.mappings.get(screen).copied().unwrap_or_default()
    }

    fn set_mapping(&mut self, screen: usize, mapping: Mapping) {
        if self.mappings.len() <= screen {
            self.mappings.resize(screen + 1, Mapping::default());
        }
        self.mappings[screen] = mapping;
    }

    fn finish(&mut self, screen: usize, rect: Rect, cx: &mut Context<Self>) {
        if self.clearing {
            return;
        }
        let pick = to_screen(&self.mapping(screen), rect);
        self.clearing = true;
        cx.notify();
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(150))
                .await;
            let _ = this.update(cx, |_, cx| cx.emit(PickEvent::Picked(pick)));
        })
        .detach();
    }

    pub fn accept(&mut self, cx: &mut Context<Self>) {
        if let (true, Some(screen)) = (self.selection.has_selection, self.selection.screen) {
            self.finish(screen, self.selection.rect, cx);
        }
    }

    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        if !self.clearing {
            cx.emit(PickEvent::Canceled);
        }
    }
}

/// One monitor's overlay window.
pub struct ScreenView {
    model: gpui::Entity<ScreenPick>,
    target: Target,
    controls: Controls,
    focus: FocusHandle,
    focused: bool,
    mouse: Option<(f64, f64)>,
    _observe: Subscription,
}

impl ScreenView {
    pub fn new(model: gpui::Entity<ScreenPick>, target: Target, cx: &mut Context<Self>) -> Self {
        let observe = cx.observe(&model, |_, _, cx| cx.notify());
        let kit = model.read(cx).kit.clone();
        Self {
            model,
            target,
            controls: Controls::new(kit),
            focus: cx.focus_handle(),
            focused: false,
            mouse: None,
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
        this.model.update(cx, |m, cx| match key {
            "cancel" => m.cancel(cx),
            "use" => m.accept(cx),
            _ => {}
        });
    }

    fn local(event_position: gpui::Point<gpui::Pixels>) -> (f64, f64) {
        (
            f64::from(f32::from(event_position.x)),
            f64::from(f32::from(event_position.y)),
        )
    }

    fn bar(
        &mut self,
        panel: Rect,
        i: usize,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let model = self.model.read(cx);
        let kit = model.kit.clone();
        let hint = model.hint.clone();
        let has = model.selection.has_selection;
        let t = |s| tr(&model.locale, "ScreenOverlay", s);
        let (cancel_text, use_text) = (t("Cancel"), t("Use selection"));
        let cancel = self.controls.get(
            &format!("cancel:{i}"),
            Control::Button(Button {
                text: cancel_text,
                enabled: true,
                ..Default::default()
            }),
            (None, None),
            |this, key, event, window, cx| {
                Self::control(this, key.split(':').next().unwrap_or(""), event, window, cx)
            },
            window,
            cx,
        );
        let accept = self.controls.get(
            &format!("use:{i}"),
            Control::Button(Button {
                text: use_text,
                icon_name: "check".into(),
                primary: true,
                enabled: has,
                ..Default::default()
            }),
            (None, None),
            |this, key, event, window, cx| {
                Self::control(this, key.split(':').next().unwrap_or(""), event, window, cx)
            },
            window,
            cx,
        );
        // Buttons take their own presses; elsewhere a press starts a selection.
        let own = |child: AnyElement| {
            div()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(child)
        };
        div()
            .absolute()
            .left(px(panel.0 as f32))
            .top(px(panel.1 as f32 + 16.0))
            .w(px(panel.2 as f32))
            .flex()
            .justify_center()
            .child(
                div()
                    .h(px(46.0))
                    .px(px(12.0))
                    .rounded(px(10.0))
                    .bg(kit.c("panel").alpha(0.94))
                    .border_1()
                    .border_color(kit.c("border"))
                    .flex()
                    .items_center()
                    .gap(px(10.0))
                    .child(crate::frame::icon(&kit, "crosshair", 16.0, "accent"))
                    .child(div().text_size(px(13.0)).child(hint))
                    .child(own(cancel))
                    .child(own(accept)),
            )
            .into_any_element()
    }
}

impl Focusable for ScreenView {
    fn focus_handle(&self, _: &gpui::App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for ScreenView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let index = self.target.index;
        let surface = self.target.surface(window);
        self.model
            .update(cx, |m, _| m.set_mapping(index, surface.mapping));
        if !self.focused {
            self.focused = true;
            window.focus(&self.focus, cx);
        }
        let model = self.model.read(cx);
        let kit = model.kit.clone();
        let root = div()
            .id("screen-overlay")
            .size_full()
            .relative()
            .font_family(FONT_FAMILY)
            .text_color(kit.c("text"))
            .track_focus(&self.focus)
            .cursor(CursorStyle::Crosshair)
            .on_key_down(cx.listener(
                |this, e: &KeyDownEvent, _, cx| match e.keystroke.key.as_str() {
                    "escape" => this.model.update(cx, |m, cx| m.cancel(cx)),
                    "enter" => this.model.update(cx, |m, cx| m.accept(cx)),
                    _ => {}
                },
            ))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                    let (x, y) = Self::local(e.position);
                    this.model.update(cx, |m, cx| {
                        if !m.clearing {
                            m.selection.press(index, x, y);
                            cx.notify();
                        }
                    });
                }),
            )
            .on_mouse_move(cx.listener(move |this, e: &MouseMoveEvent, window, cx| {
                let (x, y) = Self::local(e.position);
                this.mouse = Some((x, y));
                let size = this.target.surface(window).size;
                this.model.update(cx, |m, cx| {
                    m.selection.drag(index, x, y, size);
                    cx.notify();
                });
                cx.notify();
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(move |this, _: &MouseUpEvent, _, cx| {
                    this.model.update(cx, |m, cx| {
                        if let Some((screen, (x, y))) = m.selection.release() {
                            m.finish(screen, (x, y, 0.0, 0.0), cx);
                        }
                        cx.notify();
                    });
                }),
            );
        if model.clearing {
            return root.into_any_element();
        }
        let hole = model.selection.on(index);
        let selecting = model.selection.selecting;
        let shade = blockstitch_gpui::color("#66000000", 1.0);
        let mut layer = div().absolute().top_0().left_0().size_full();
        for (x, y, w, h) in shades(surface.size, hole) {
            layer = layer.child(
                div()
                    .absolute()
                    .left(px(x as f32))
                    .top(px(y as f32))
                    .w(px(w.max(0.0) as f32))
                    .h(px(h.max(0.0) as f32))
                    .bg(shade),
            );
        }
        if let Some((x, y, w, h)) = hole {
            layer = layer.child(
                div()
                    .absolute()
                    .left(px(x as f32 - 1.0))
                    .top(px(y as f32 - 1.0))
                    .w(px(w as f32 + 2.0))
                    .h(px(h as f32 + 2.0))
                    .border_2()
                    .border_color(kit.c("accent")),
            );
        }
        // Where the mouse is, in screen coordinates; the size while dragging.
        if let Some((mx, my)) = self.mouse.filter(|_| window.is_window_hovered()) {
            let mapping = surface.mapping;
            let text = match hole.filter(|_| selecting) {
                Some((_, _, w, h)) => format!(
                    "{} \u{d7} {}",
                    (w * mapping.factor).round(),
                    (h * mapping.factor).round()
                ),
                None => {
                    let (sx, sy) = mapping.to_screen(mx, my);
                    format!("{}, {}", sx.round(), sy.round())
                }
            };
            let tw = crate::overlay_window::text_width(window, &text, 12.0, false);
            let th = kit.measure.text(&text, 12.0, 400).1;
            let (w, h) = (tw + 14.0, th + 8.0);
            let x = (surface.size.0 - w - 8.0).min(mx + 18.0);
            let y = (surface.size.1 - h - 8.0).min(my + 18.0);
            layer = layer.child(
                div()
                    .absolute()
                    .left(px(x as f32))
                    .top(px(y as f32))
                    .w(px(w as f32))
                    .h(px(h as f32))
                    .rounded(px(5.0))
                    .bg(kit.c("window").alpha(0.9))
                    .border_1()
                    .border_color(kit.c("border"))
                    .flex()
                    .items_center()
                    .justify_center()
                    .text_size(px(12.0))
                    .child(text),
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
        root.child(layer).children(bars).into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay_window::Backend;

    #[test]
    fn a_drag_selects_and_a_click_picks_a_point() {
        let mut s = Selection::default();
        s.press(1, 100.0, 80.0);
        s.drag(1, 40.0, 200.0, (800.0, 600.0));
        assert_eq!(s.on(1), Some((40.0, 80.0, 60.0, 120.0)));
        assert_eq!(s.on(0), None);
        // Another monitor's moves don't change it, and it stays on its own.
        s.drag(0, 5.0, 5.0, (800.0, 600.0));
        s.drag(1, 900.0, -20.0, (800.0, 600.0));
        assert_eq!(s.rect, (100.0, 0.0, 700.0, 80.0));
        assert_eq!(s.release(), None);
        assert!(s.has_selection && !s.selecting);
        // Under 3 px is a click: a point, unless a region is required.
        s.press(0, 10.0, 10.0);
        s.drag(0, 12.0, 11.0, (800.0, 600.0));
        assert_eq!(s.release(), Some((0, (10.0, 10.0))));
        assert!(!s.has_selection);
        s.require_region = true;
        s.press(0, 10.0, 10.0);
        assert_eq!(s.release(), None);
        assert_eq!(s.release(), None);
    }

    #[test]
    fn picks_report_screen_rectangles() {
        let x11 = Mapping::new(Backend::X11, (0.0, 0.0), 2.0);
        assert_eq!(
            to_screen(&x11, (10.0, 20.0, 30.0, 40.0)),
            (20.0, 40.0, 60.0, 80.0)
        );
        let wayland = Mapping::new(Backend::Wayland, (1920.0, 0.0), 1.5);
        assert_eq!(
            to_screen(&wayland, (10.0, 20.0, 30.0, 40.0)),
            (1930.0, 20.0, 30.0, 40.0)
        );
    }

    #[test]
    fn shades_leave_the_selection_clear() {
        let bands = shades((100.0, 50.0), Some((10.0, 20.0, 30.0, 5.0)));
        assert_eq!(
            bands,
            [
                (0.0, 0.0, 100.0, 20.0),
                (0.0, 25.0, 100.0, 25.0),
                (0.0, 20.0, 10.0, 5.0),
                (40.0, 20.0, 60.0, 5.0),
            ]
        );
        let area: f64 = bands.iter().map(|b| b.2 * b.3).sum();
        assert_eq!(area, 100.0 * 50.0 - 30.0 * 5.0);
        // No selection: one band covers it all.
        assert_eq!(shades((100.0, 50.0), None)[1], (0.0, 0.0, 100.0, 50.0));
    }
}
