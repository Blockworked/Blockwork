//! Draws a macro form as MacroFormLayout.qml, MacroFormControl.qml and
//! MacroFormTable.qml do, from `form_layout`'s boxes. Emits each reply line
//! the Qt prompt would print. The window designer's preview can embed it.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use accesskit::ActionData;
use blockstitch_gpui::controls::{Bare, ControlEvent, Kit, StitchControl};
use blockstitch_gpui::list_scroll::ListScroll;
use blockstitch_gpui::progress::{Look, StitchProgress};
use blockstitch_view::controls::{Button, Check, Combo, Control, Field};
use blockstitch_view::measure::TextMeasure;
use gpui::{
    AccessibleAction, AnyElement, Context, Div, Entity, EventEmitter, Focusable, FontWeight, Image,
    ImageFormat, MouseButton, MouseDownEvent, MouseMoveEvent, ObjectFit, PathPromptOptions,
    ScrollHandle, Stateful, Window, canvas, div, img, point, prelude::*, px,
};
use serde_json::{Value, json};

use crate::form_layout::{self as layout, Metrics};
use crate::frame;
use crate::page_controls::Controls;
use crate::prompt_form::{self as model, Form, Node};

/// Measures with the Stitch kit, the same way the controls size themselves.
pub struct KitMetrics<'a>(pub &'a Kit);

impl Metrics for KitMetrics<'_> {
    fn text(&self, text: &str, size: f64, weight: u16) -> (f64, f64) {
        let (w, _) = self.0.measure.text(text, size, weight);
        (w, line(self.0, size, weight))
    }
    fn wrapped(&self, text: &str, size: f64, weight: u16, width: f64) -> f64 {
        let lines = self.0.measure.wrap(text, size, weight, width).len() + 1;
        let breaks = text.matches('\n').count();
        (lines + breaks) as f64 * line(self.0, size, weight)
    }
    fn button(&self, text: &str, icon: &str) -> (f64, f64) {
        self.0
            .painter()
            .implicit_size(&Control::Button(button(text, icon)))
    }
    fn check(&self, text: &str) -> (f64, f64) {
        self.0.painter().implicit_size(&Control::Check(Check {
            text: text.into(),
            enabled: true,
            ..Default::default()
        }))
    }
    fn field(&self) -> (f64, f64) {
        self.0.painter().implicit_size(&Control::Field(Field {
            enabled: true,
            ..Default::default()
        }))
    }
    fn combo(&self, options: &[String]) -> (f64, f64) {
        self.0.painter().implicit_size(&Control::Combo(Combo {
            model: options.to_vec(),
            enabled: true,
            ..Default::default()
        }))
    }
}

/// Qt's line height for a font: its ascent plus descent, whole pixels.
pub fn line(kit: &Kit, size: f64, weight: u16) -> f64 {
    kit.measure.line_height(size, weight).ceil()
}

pub fn button(text: &str, icon: &str) -> Button {
    Button {
        text: text.into(),
        icon_name: icon.into(),
        enabled: true,
        ..Default::default()
    }
}

/// Plain text as a QML `Text` with `wrapMode: Text.Wrap`.
pub fn text(kit: &Kit, value: String, size: f64, weight: u16, color: &str) -> gpui::Div {
    div()
        .text_size(px(size as f32))
        .line_height(px(line(kit, size, weight) as f32))
        .font_weight(FontWeight(f32::from(weight)))
        .text_color(kit.c(color))
        .child(value)
}

/// A reply line, for the host to print.
pub struct FormLine(pub String);

impl EventEmitter<FormLine> for FormView {}

/// A part pressed in the window designer's preview, by ID.
pub struct PreviewPick(pub String);

impl EventEmitter<PreviewPick> for FormView {}

/// A scroll bar thumb drag: where it started and how far one pixel scrolls.
struct BarDrag {
    key: String,
    start_y: f64,
    start_offset: f64,
    ratio: f64,
}

/// A thumb's top and height on a track `h` tall.
fn thumb(h: f64, max: f64, offset: f64) -> (f64, f64) {
    let size = (h * h / (h + max)).max(24.0).min(h);
    let top = if max > 0.0 {
        (offset / max).clamp(0.0, 1.0) * (h - size)
    } else {
        0.0
    };
    (top, size)
}

struct SplitDrag {
    path: String,
    handle: usize,
    start: f64,
    widths: Vec<f64>,
}

pub struct FormView {
    pub form: Form,
    pub kit: Rc<Kit>,
    controls: Controls,
    sorts: HashMap<String, Option<(usize, bool)>>,
    splits: HashMap<String, Vec<f64>>,
    drag: Option<SplitDrag>,
    /// The slider being dragged, and each slider's left edge and width.
    slider_drag: Option<String>,
    slider_bounds: Rc<std::cell::RefCell<HashMap<String, (f64, f64)>>>,
    hovered: Option<String>,
    areas: HashMap<String, (Entity<StitchControl>, gpui::Subscription)>,
    /// Each progress part's bar, so a new value eases in.
    bars: HashMap<String, Entity<StitchProgress>>,
    images: HashMap<String, Arc<Image>>,
    scrolls: HashMap<String, ScrollHandle>,
    bar_drag: Option<BarDrag>,
    /// Scroll areas under the pointer: Qt's bar shows while hovered.
    bar_hover: std::collections::HashSet<String>,
    /// The designer preview's width and height base, when this is one.
    pub preview_size: Option<(f64, f64)>,
    /// `selectionPath`: IDs from the outermost part down to the selected one.
    pub selection: Vec<String>,
}

fn key(path: &[usize]) -> String {
    path.iter()
        .map(usize::to_string)
        .collect::<Vec<_>>()
        .join(".")
}

fn parse_key(key: &str) -> Vec<usize> {
    key.split('.').filter_map(|p| p.parse().ok()).collect()
}

#[derive(Clone, Copy)]
enum SliderEdit {
    Step(f64),
    Set(f64),
}

impl SliderEdit {
    fn key(key: &str) -> Option<Self> {
        match key {
            "left" | "down" => Some(Self::Step(-1.0)),
            "right" | "up" => Some(Self::Step(1.0)),
            "home" => Some(Self::Set(0.0)),
            "end" => Some(Self::Set(100.0)),
            _ => None,
        }
    }

    fn action(action: AccessibleAction, data: Option<&ActionData>) -> Option<Self> {
        match (action, data) {
            (AccessibleAction::Increment, _) => Some(Self::Step(1.0)),
            (AccessibleAction::Decrement, _) => Some(Self::Step(-1.0)),
            (AccessibleAction::SetValue, Some(ActionData::NumericValue(value)))
                if value.is_finite() =>
            {
                Some(Self::Set(*value))
            }
            _ => None,
        }
    }

    fn apply(self, form: &mut Form, path: &[usize]) -> Option<String> {
        // A live patch can disable a parent between drawing and receiving input.
        let (first, rest) = path.split_first()?;
        let mut node = form.request.controls.get(*first)?;
        for &index in rest {
            if !form.enabled(node) || !form.visible(node) {
                return None;
            }
            node = node.children.get(index)?;
        }
        if node.kind != "slider" || !form.enabled(node) || !form.visible(node) {
            return None;
        }
        let next = match self {
            Self::Step(delta) => slider_value(&form.value(node)) + delta,
            Self::Set(value) => value,
        };
        form.set_value(&node.clone(), model::number(next.round().clamp(0.0, 100.0)))
    }
}

fn slider_value(value: &Value) -> f64 {
    let v = model::value_number(value);
    if v.is_nan() { 0.0 } else { v.clamp(0.0, 100.0) }
}

impl FormView {
    pub fn new(form: Form, kit: Rc<Kit>) -> Self {
        Self {
            form,
            controls: Controls::new(kit.clone()),
            kit,
            sorts: HashMap::new(),
            splits: HashMap::new(),
            drag: None,
            slider_drag: None,
            slider_bounds: Rc::default(),
            hovered: None,
            areas: HashMap::new(),
            bars: HashMap::new(),
            images: HashMap::new(),
            scrolls: HashMap::new(),
            bar_drag: None,
            bar_hover: Default::default(),
            preview_size: None,
            selection: vec![],
        }
    }

    /// The part at `path`: indices into the controls, then into children.
    fn node(&self, path: &[usize]) -> Option<Node> {
        let (first, rest) = path.split_first()?;
        let mut node = self.form.request.controls.get(*first)?;
        for &i in rest {
            node = node.children.get(i)?;
        }
        Some(node.clone())
    }

    fn emit(&mut self, line: Option<String>, cx: &mut Context<Self>) {
        if let Some(line) = line {
            cx.emit(FormLine(line));
        }
        cx.notify();
    }

    /// Finds a part by ID, name or label, for test hooks.
    pub fn find(&self, what: &str) -> Option<Node> {
        fn walk<'a>(nodes: &'a [Node], what: &str) -> Option<&'a Node> {
            nodes.iter().find_map(|n| {
                if n.id == what || (!n.name.is_empty() && n.name == what) || n.label == what {
                    Some(n)
                } else {
                    walk(&n.children, what)
                }
            })
        }
        walk(&self.form.request.controls, what).cloned()
    }

    pub fn set(&mut self, node: &Node, value: Value, cx: &mut Context<Self>) {
        let line = self.form.set_value(node, value);
        self.emit(line, cx);
    }

    pub fn click(&mut self, node: &Node, cx: &mut Context<Self>) {
        // Keyboard activation has no preceding preview mouse press.
        if self.form.request.preview
            && !node.id.is_empty()
            && self.selection.last() != Some(&node.id)
        {
            cx.emit(PreviewPick(node.id.clone()));
        }
        let line = self.form.click(node);
        self.emit(line, cx);
    }

    pub fn answer(&mut self, button: &str, text: &str, cx: &mut Context<Self>) {
        let line = self.form.answer(button, text);
        self.emit(line, cx);
    }

    pub fn apply(&mut self, patches: &[Value], cx: &mut Context<Self>) {
        let line = self.form.apply(patches);
        self.emit(line, cx);
    }

    fn on_control(
        this: &mut Self,
        key: &str,
        event: &ControlEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (path, part) = key.split_once(':').unwrap_or((key, ""));
        let path = parse_key(path);
        let footer = part == "footer";
        let node = if footer {
            path.first()
                .and_then(|&i| this.form.footer().get(i).map(|n| (*n).clone()))
        } else {
            this.node(&path)
        };
        let Some(node) = node else { return };
        match (node.kind.as_str(), part, event) {
            ("button", _, ControlEvent::Clicked) => this.click(&node, cx),
            ("check", _, ControlEvent::Toggled(on)) => this.set(&node, json!(on), cx),
            ("text" | "multiline" | "file" | "folder", "", ControlEvent::Edited(text)) => {
                this.set(&node, json!(text), cx)
            }
            ("choice", _, ControlEvent::Selected(i)) => {
                if let Some(option) = this.form.options(&node).get(*i).cloned() {
                    this.set(&node, json!(option), cx);
                }
            }
            ("slider", _, ControlEvent::Moved(v)) => this.set(&node, model::number(*v), cx),
            ("file" | "folder", "browse", ControlEvent::Clicked) => {
                let picked = cx.prompt_for_paths(PathPromptOptions {
                    files: node.kind == "file",
                    directories: node.kind == "folder",
                    multiple: false,
                    prompt: Some(this.form.label(&node).into()),
                });
                cx.spawn(async move |view, cx| {
                    if let Ok(Ok(Some(paths))) = picked.await
                        && let Some(path) = paths.into_iter().next()
                    {
                        let path = path.to_string_lossy().into_owned();
                        let _ = view.update(cx, |view, cx| view.set(&node, json!(path), cx));
                    }
                })
                .detach();
            }
            _ => {}
        }
    }

    /// The designer preview's parts and selection, revealing the selected tab page.
    pub fn set_preview(&mut self, controls: Vec<Node>, selection: Vec<String>) {
        if self.form.request.controls != controls || self.selection != selection {
            self.form.set_preview(controls, &selection);
            self.selection = selection;
        }
    }

    /// The preview: MacroFormLayout's grid alone, `width` wide.
    pub fn render_preview(
        &mut self,
        width: f64,
        height_base: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.controls.begin();
        let body: Vec<(Node, Vec<usize>)> = self
            .form
            .request
            .controls
            .iter()
            .enumerate()
            .map(|(i, c)| (c.clone(), vec![i]))
            .collect();
        let grid = self.grid(&body, 1, width, None, height_base, true, window, cx);
        self.controls.end();
        div()
            .on_mouse_move(cx.listener(Self::drag_split))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.drag.take().is_some()
                        | this.slider_drag.take().is_some()
                        | this.bar_drag.take().is_some()
                    {
                        cx.notify();
                    }
                }),
            )
            .child(grid)
            .into_any_element()
    }

    /// The whole form: the scrolling body and the footer, inside 20 px margins.
    pub fn render_form(
        &mut self,
        width: f64,
        height: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        self.controls.begin();
        let kit = self.kit.clone();
        let m = KitMetrics(&kit);
        let inner_w = (width - 40.0).max(0.0);
        let footer_h = layout::footer_height(&self.form, &m, inner_w);
        let avail = (height - 40.0 - if footer_h > 0.0 { footer_h + 12.0 } else { 0.0 }).max(0.0);
        let body: Vec<(Node, Vec<usize>)> = self
            .form
            .request
            .controls
            .iter()
            .enumerate()
            .filter(|(_, c)| self.form.request.inline_buttons || c.kind != "button")
            .map(|(i, c)| (c.clone(), vec![i]))
            .collect();
        let grid = self.grid(&body, 1, inner_w, Some(avail), avail, true, window, cx);
        let mut root = div()
            .relative()
            .size_full()
            .bg(kit.c("panel"))
            .on_mouse_move(cx.listener(Self::drag_split))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.drag.take().is_some()
                        | this.slider_drag.take().is_some()
                        | this.bar_drag.take().is_some()
                    {
                        cx.notify();
                    }
                }),
            )
            .child({
                let area = div().id("form-scroll").child(grid);
                at(
                    20.0,
                    20.0,
                    inner_w,
                    avail,
                    self.scrolled("form".into(), area, inner_w, avail, window, cx),
                )
            });
        if footer_h > 0.0 {
            let rows = layout::footer_rows(&self.form, &m, inner_w);
            let mut y = height - 20.0 - footer_h;
            for row in rows {
                let row_h = row.iter().map(|b| b.2).fold(0.0, f64::max);
                let mut x = width - 20.0;
                for (i, w, h) in row {
                    let node = self.form.footer()[i].clone();
                    x -= w;
                    let mut spec = button(&self.form.label(&node), &self.form.text(&node, "icon"));
                    style_button(&mut spec, &node);
                    spec.enabled = self.form.enabled(&node);
                    let el = self.controls.get(
                        &format!("{i}:footer"),
                        Control::Button(spec),
                        (Some(w), Some(h)),
                        Self::on_control,
                        window,
                        cx,
                    );
                    root = root.child(at(x, y, w, h, el));
                    x -= 8.0;
                }
                y += row_h + 8.0;
            }
        }
        self.controls.end();
        root.into_any_element()
    }

    fn drag_split(&mut self, event: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(bar) = &self.bar_drag {
            if event.pressed_button != Some(MouseButton::Left) {
                self.bar_drag = None;
                return;
            }
            if let Some(handle) = self.scrolls.get(&bar.key) {
                let max = f64::from(handle.max_offset().y);
                let dy = f64::from(event.position.y) - bar.start_y;
                let y = (bar.start_offset + dy * bar.ratio).clamp(0.0, max);
                handle.set_offset(point(handle.offset().x, px(-y as f32)));
                cx.notify();
            }
            return;
        }
        if let Some(k) = self.slider_drag.clone() {
            if event.pressed_button == Some(MouseButton::Left) {
                self.slide(&k, f64::from(f32::from(event.position.x)), cx);
            } else {
                self.slider_drag = None;
            }
            return;
        }
        let Some(drag) = &self.drag else { return };
        if event.pressed_button != Some(MouseButton::Left) {
            self.drag = None;
            return;
        }
        let dx = f64::from(f32::from(event.position.x)) - drag.start;
        let mut widths = drag.widths.clone();
        let (a, b) = (drag.handle, drag.handle + 1);
        let total = widths[a] + widths[b];
        widths[a] = (drag.widths[a] + dx).clamp(80.0, (total - 80.0).max(80.0));
        widths[b] = total - widths[a];
        self.splits.insert(drag.path.clone(), widths);
        cx.notify();
    }

    /// `area` scrolling vertically in `w` x `h`, with Qt's bar while the
    /// pointer is over an area that overflows.
    fn scrolled(
        &mut self,
        key: String,
        area: Stateful<Div>,
        w: f64,
        h: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let handle = self.scrolls.entry(key.clone()).or_default().clone();
        let max = f64::from(handle.max_offset().y);
        let offset = -f64::from(handle.offset().y);
        let pressed = self.bar_drag.as_ref().is_some_and(|b| b.key == key);
        let over = self.bar_hover.contains(&key);
        let hover_key = key.clone();
        let mut el = div()
            .id(gpui::SharedString::from(format!("bar-{key}")))
            .relative()
            .w(px(w as f32))
            .h(px(h as f32))
            .on_hover(cx.listener(move |this, on: &bool, _, cx| {
                if *on {
                    this.bar_hover.insert(hover_key.clone());
                } else {
                    this.bar_hover.remove(&hover_key);
                }
                cx.notify();
            }))
            .child(
                area.size_full()
                    .tracked_list_scroll(window, cx, 1., Some(handle.clone())),
            );
        if max > 0.5 && h > 24.0 && (over || pressed) {
            let (top, size) = thumb(h, max, offset);
            let grab = handle.clone();
            let kit = self.kit.clone();
            el = el.child(
                div()
                    .absolute()
                    .right_0()
                    .top_0()
                    .w(px(10.0))
                    .h(px(h as f32))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |this, ev: &MouseDownEvent, _, cx| {
                            cx.stop_propagation();
                            let max = f64::from(grab.max_offset().y);
                            let offset = -f64::from(grab.offset().y);
                            let (top, size) = thumb(h, max, offset);
                            let y = f64::from(ev.position.y);
                            let local = y - f64::from(grab.bounds().origin.y);
                            let ratio = max / (h - size).max(1.0);
                            // A press off the thumb centres it on the pointer first.
                            let offset = if local < top || local > top + size {
                                let to = ((local - size / 2.0) * ratio).clamp(0.0, max);
                                grab.set_offset(point(grab.offset().x, px(-to as f32)));
                                to
                            } else {
                                offset
                            };
                            this.bar_drag = Some(BarDrag {
                                key: key.clone(),
                                start_y: y,
                                start_offset: offset,
                                ratio,
                            });
                            cx.notify();
                        }),
                    )
                    .child(
                        div()
                            .absolute()
                            .right(px(2.0))
                            .top(px(top as f32))
                            .w(px(6.0))
                            .h(px(size as f32))
                            .rounded(px(3.0))
                            .bg(kit.c("textDim"))
                            .opacity(if pressed { 0.75 } else { 0.45 }),
                    ),
            );
        }
        // Layout and wheel scrolling move the handle after this render: draw again then.
        let watch = handle.clone();
        el.child(
            canvas(
                move |_, window, _| {
                    let now = (
                        f64::from(watch.max_offset().y),
                        -f64::from(watch.offset().y),
                    );
                    if (now.0 - max).abs() > 0.5 || (now.1 - offset).abs() > 0.5 {
                        window.request_animation_frame();
                    }
                },
                |_, _, _, _| {},
            )
            .absolute()
            .size_0(),
        )
    }

    /// A Basic TextArea in a ScrollView: no box, just its lines.
    #[allow(clippy::too_many_arguments)]
    fn area(
        &mut self,
        k: &str,
        value: String,
        enabled: bool,
        w: f64,
        h: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kit = self.kit.clone();
        if !self.areas.contains_key(k) {
            let spec = Control::Field(Field {
                multiline: true,
                ..field_spec(value.clone(), enabled)
            });
            let control = cx.new(|cx| {
                let mut c = StitchControl::new(spec, kit.clone(), window, cx);
                c.bare = Some(Bare {
                    size: 13.0,
                    weight: 400,
                    color: kit.painter().c("text"),
                    centred: false,
                    pad: 10.0,
                });
                c
            });
            let key = k.to_owned();
            let events = cx.subscribe_in(&control, window, move |this, _, e, window, cx| {
                Self::on_control(this, &key, e, window, cx)
            });
            self.areas.insert(k.to_owned(), (control, events));
        }
        let control = self.areas[k].0.clone();
        control.update(cx, |c, cx| {
            // The daemon's value shows unless the field is being typed in.
            if c.text().as_deref() != Some(value.as_str()) && !c.focus_handle(cx).is_focused(window)
            {
                c.set_text(&value, cx);
            }
            if let Control::Field(f) = &mut c.control {
                f.enabled = enabled;
            }
            c.size = Some((w, h));
        });
        control.into_any_element()
    }

    /// Moves a slider's handle under the mouse at window `x`, as Basic's Slider does.
    fn slide(&mut self, k: &str, x: f64, cx: &mut Context<Self>) {
        let Some((left, width)) = self.slider_bounds.borrow().get(k).copied() else {
            return;
        };
        let travel = (width - 12.0 - 28.0).max(1.0);
        let at = ((x - left - 6.0 - 14.0) / travel).clamp(0.0, 1.0);
        let line = SliderEdit::Set(at * 100.0).apply(&mut self.form, &parse_key(k));
        self.emit(line, cx);
    }

    /// The progress part's StitchProgress at `value` (0 to 1), named by its caption.
    fn bar(
        &mut self,
        k: &str,
        w: f64,
        value: f64,
        caption: String,
        cx: &mut Context<Self>,
    ) -> Entity<StitchProgress> {
        let kit = self.kit.clone();
        let scale = self.form.request.animation_speed.unwrap_or(1.0);
        let bar = self
            .bars
            .entry(k.to_owned())
            .or_insert_with(|| {
                cx.new(|_| StitchProgress::new(kit, Some(value), w).with_look(Look::FORM))
            })
            .clone();
        bar.update(cx, |b, cx| {
            b.size.0 = w;
            b.duration_scale = scale;
            b.accessible_name = Some(caption).filter(|c| !c.is_empty());
            b.set_value(Some(value), cx);
        });
        bar
    }

    /// Qt Quick Basic's Slider: a 6 px groove and a 28 px round handle.
    #[allow(clippy::too_many_arguments)]
    fn slider(
        &mut self,
        k: &str,
        caption: &str,
        w: f64,
        h: f64,
        value: f64,
        enabled: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kit = self.kit.clone();
        let at = value / 100.0;
        let groove_w = (w - 12.0).max(0.0);
        let handle_x = 6.0 + at * (groove_w - 28.0).max(0.0);
        let pressed = self.slider_drag.as_deref() == Some(k);
        let bounds = self.slider_bounds.clone();
        let key = k.to_owned();
        // Qt's fallback `midlight`, the same in both themes.
        let groove = gpui::rgb(0x2c2c2c);
        div()
            .id(gpui::SharedString::from(format!("form-slider-{k}")))
            .role(gpui::Role::Slider)
            .aria_label(caption.to_owned())
            .aria_orientation(gpui::Orientation::Horizontal)
            .aria_numeric_value(value)
            .aria_min_numeric_value(0.0)
            .aria_max_numeric_value(100.0)
            .aria_numeric_value_step(1.0)
            .relative()
            .w(px(w as f32))
            .h(px(h as f32))
            .child(
                gpui::canvas(
                    move |b, _, _| {
                        let f = |p: gpui::Pixels| f64::from(f32::from(p));
                        bounds
                            .borrow_mut()
                            .insert(key, (f(b.origin.x), f(b.size.width)));
                    },
                    |_, _, _, _| {},
                )
                .absolute()
                .size_full(),
            )
            .child(
                div()
                    .absolute()
                    .left(px(6.0))
                    .top(px(((h - 6.0) / 2.0) as f32))
                    .w(px(groove_w as f32))
                    .h(px(6.0))
                    .rounded(px(3.0))
                    .bg(groove)
                    .child(
                        div()
                            .h_full()
                            .w(px((at * groove_w) as f32))
                            .bg(kit.c("borderSoft")),
                    ),
            )
            .child(
                div()
                    .absolute()
                    .left(px(handle_x as f32))
                    .top(px(((h - 28.0) / 2.0) as f32))
                    .size(px(28.0))
                    .rounded(px(14.0))
                    .border_1()
                    .border_color(kit.c("border"))
                    .bg(kit.c(if pressed { "panelRaised" } else { "panel" })),
            )
            .when(enabled, |d| {
                let path = parse_key(k);
                let mut d = d
                    .focusable()
                    .tab_stop(true)
                    .focus_visible(|s| s.rounded(px(6.0)).border_1().border_color(kit.c("accent")))
                    .on_key_down(cx.listener(move |this, event: &gpui::KeyDownEvent, _, cx| {
                        if !event.keystroke.modifiers.modified()
                            && let Some(edit) = SliderEdit::key(&event.keystroke.key)
                        {
                            let line = edit.apply(&mut this.form, &path);
                            this.emit(line, cx);
                            cx.stop_propagation();
                        }
                    }));
                for action in [
                    AccessibleAction::Increment,
                    AccessibleAction::Decrement,
                    AccessibleAction::SetValue,
                ] {
                    let view = cx.entity().downgrade();
                    let path = parse_key(k);
                    d = d.on_a11y_action(action, move |data, _, cx| {
                        if let Some(edit) = SliderEdit::action(action, data) {
                            let _ = view.update(cx, |this, cx| {
                                let line = edit.apply(&mut this.form, &path);
                                this.emit(line, cx);
                            });
                        }
                    });
                }
                let k = k.to_owned();
                d.on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                        this.slider_drag = Some(k.clone());
                        this.slide(&k, f64::from(f32::from(e.position.x)), cx);
                    }),
                )
            })
            .into_any_element()
    }

    /// A MacroFormLayout: `nodes` with their paths in a grid.
    #[allow(clippy::too_many_arguments)]
    fn grid(
        &mut self,
        nodes: &[(Node, Vec<usize>)],
        columns: usize,
        width: f64,
        height: Option<f64>,
        height_base: f64,
        enabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kit = self.kit.clone();
        let m = KitMetrics(&kit);
        let refs: Vec<&Node> = nodes.iter().map(|(n, _)| n).collect();
        let (cells, total) =
            layout::arrange(&self.form, &refs, columns, &m, width, height, height_base);
        let mut el = div()
            .relative()
            .w(px(width as f32))
            .h(px(height.map_or(total, |h| h.max(total)) as f32));
        for cell in cells {
            let (node, path) = &nodes[cell.index];
            let on = enabled && self.form.enabled(node);
            let part = self.part(node, path, cell.w, cell.h, on, window, cx);
            el = el.child(at(cell.x, cell.y, cell.w, cell.h, part));
        }
        el.into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn part(
        &mut self,
        node: &Node,
        path: &[usize],
        w: f64,
        h: f64,
        enabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kit = self.kit.clone();
        let m = KitMetrics(&kit);
        let form = &self.form;
        let caption = form.label(node);
        let icon = form.text(node, "icon");
        let tone = model::tone_color(&form.text(node, "tone"), &node.kind);
        let k = key(path);
        let children = |node: &Node| -> Vec<(Node, Vec<usize>)> {
            node.children
                .iter()
                .enumerate()
                .map(|(i, c)| {
                    let mut p = path.to_vec();
                    p.push(i);
                    (c.clone(), p)
                })
                .collect()
        };
        let el: AnyElement = match node.kind.as_str() {
            kind if layout::is_layout(kind) => {
                let head = layout::layout_header(form, node, &m, w);
                let framed = layout::framed(node);
                let inset = if framed { 20.0 } else { 0.0 };
                let top = if head > 0.0 { head + 8.0 } else { 0.0 };
                let columns = layout::columns(form, node);
                let kids = children(node);
                let refs: Vec<&Node> = node.children.iter().collect();
                let body_h = layout::arrange(form, &refs, columns, &m, w - inset, None, 0.0).1;
                let rect_h = if form.axes(node).h == "fill" {
                    (h - top).max(body_h + inset)
                } else {
                    body_h + inset
                };
                let mut el = div().relative().size_full();
                if head > 0.0 {
                    let weight = if node.kind == "group" { 700 } else { 400 };
                    el = el.child(at(
                        0.0,
                        0.0,
                        w,
                        head,
                        div()
                            .flex()
                            .gap(px(6.0))
                            .items_center()
                            .when(!icon.is_empty(), |d| {
                                d.child(frame::icon(&kit, &icon, layout::ICON as f32, tone))
                            })
                            .when(!caption.is_empty(), |d| {
                                d.child(text(&kit, caption.clone(), 13.0, weight, tone).flex_1())
                            })
                            .into_any_element(),
                    ));
                }
                let body = self.grid(
                    &kids,
                    columns,
                    (w - inset).max(0.0),
                    Some(rect_h - inset),
                    h,
                    enabled,
                    window,
                    cx,
                );
                let rect = div()
                    .size_full()
                    .when(framed, |d| d.p(px(10.0)).rounded(px(6.0)))
                    .when(node.style == "panel", |d| d.bg(kit.c("panelRaised")))
                    .when(node.style == "card", |d| {
                        d.bg(kit.c("panel"))
                            .border_1()
                            .border_color(kit.c("border"))
                    })
                    .child(body);
                el.child(at(0.0, top, w, rect_h, rect.into_any_element()))
                    .into_any_element()
            }
            "split" => self.split(node, path, w, h, enabled, window, cx),
            "scroll" => {
                let kids = children(node);
                let body = self.grid(&kids, 1, w, None, h, enabled, window, cx);
                let area = div()
                    .id(gpui::SharedString::from(format!("scroll-{k}")))
                    .child(body);
                self.scrolled(format!("scroll-{k}"), area, w, h, window, cx)
                    .into_any_element()
            }
            "tabs" => self.tabs(node, path, w, h, enabled, window, cx),
            "spacer" => div().into_any_element(),
            "button" => {
                let mut spec = button(&caption, &icon);
                style_button(&mut spec, node);
                spec.enabled = enabled;
                self.controls.get(
                    &k,
                    Control::Button(spec),
                    (Some(w), Some(h)),
                    Self::on_control,
                    window,
                    cx,
                )
            }
            "check" => {
                let checked = form.value(node) == json!(true);
                self.controls.get(
                    &k,
                    Control::Check(Check {
                        text: caption,
                        checked,
                        enabled,
                        ..Default::default()
                    }),
                    (Some(w), Some(h)),
                    Self::on_control,
                    window,
                    cx,
                )
            }
            "note" | "heading" | "subheading" | "body" | "caption" => {
                let (size, weight) = layout::text_style(&node.kind);
                div()
                    .flex()
                    .gap(px(8.0))
                    .items_center()
                    .size_full()
                    .when(!icon.is_empty(), |d| {
                        d.child(frame::icon(&kit, &icon, layout::ICON as f32, tone))
                    })
                    .child(text(&kit, caption, size, weight, tone).flex_1().min_w_0())
                    .into_any_element()
            }
            "divider" => div()
                .w_full()
                .h(px(1.0))
                .bg(kit.c("borderSoft"))
                .into_any_element(),
            "icon" => {
                let name = model::text_of(&form.value(node));
                let name = if name.is_empty() {
                    "circle".into()
                } else {
                    name
                };
                frame::icon(&kit, &name, 20.0, tone)
            }
            _ => self.field(node, path, w, h, enabled, window, cx),
        };
        if !self.form.request.preview || node.id.is_empty() {
            return el;
        }
        // The designer outlines the selected part and selects the part pressed.
        let selected = self.selection.last() == Some(&node.id);
        let id = node.id.clone();
        div()
            .relative()
            .size_full()
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |_, _, _, cx| {
                    cx.stop_propagation();
                    cx.emit(PreviewPick(id.clone()));
                }),
            )
            .child(el)
            .when(selected, |d| {
                d.child(
                    div()
                        .absolute()
                        .left(px(-3.0))
                        .top(px(-3.0))
                        .w(px(w as f32 + 6.0))
                        .h(px(h as f32 + 6.0))
                        .rounded(px(6.0))
                        .border_1()
                        .border_color(kit.c("accent")),
                )
            })
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn field(
        &mut self,
        node: &Node,
        path: &[usize],
        w: f64,
        h: f64,
        enabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kit = self.kit.clone();
        let m = KitMetrics(&kit);
        let caption = self.form.label(node);
        let icon = self.form.text(node, "icon");
        let tone = model::tone_color(&self.form.text(node, "tone"), &node.kind);
        let head = layout::field_header(&self.form, node, &m, w);
        let top = if head > 0.0 { head + 5.0 } else { 0.0 };
        let pref = layout::field_control_height(&self.form, node, &m);
        let axes = self.form.axes(node);
        let grows = layout::tall(&node.kind) || axes.h == "fill" || model::weight(&axes.h) > 0.0;
        let ch = if grows { (h - top).max(0.0) } else { pref };
        let k = key(path);
        let value = self.form.value(node);
        let control: AnyElement = match node.kind.as_str() {
            "text" => {
                let mut f = field_spec(model::text_of(&value), enabled);
                f.placeholder_text = String::new();
                self.controls.get(
                    &k,
                    Control::Field(f),
                    (Some(w), Some(ch)),
                    Self::on_control,
                    window,
                    cx,
                )
            }
            "multiline" => self.area(&k, model::text_of(&value), enabled, w, ch, window, cx),
            "choice" => {
                let line = self.form.choice_shown(node);
                if let Some(line) = line {
                    cx.emit(FormLine(line));
                }
                let options = self.form.options(node);
                let current = model::text_of(&self.form.value(node));
                let index = options.iter().position(|o| *o == current).unwrap_or(0);
                self.controls.get(
                    &k,
                    Control::Combo(Combo {
                        model: options,
                        current_index: index,
                        enabled,
                        ..Default::default()
                    }),
                    (Some(w), None),
                    Self::on_control,
                    window,
                    cx,
                )
            }
            "slider" => self.slider(&k, &caption, w, ch, slider_value(&value), enabled, cx),
            "progress" => {
                let v = model::value_number(&value);
                let v = if v.is_nan() { 0.0 } else { v.clamp(0.0, 100.0) };
                let lh = line(&kit, 13.0, 400);
                div()
                    .flex()
                    .flex_col()
                    .gap(px(6.0))
                    .child(
                        div()
                            .flex()
                            .h(px(lh as f32))
                            .child(text(&kit, caption.clone(), 13.0, 400, tone).flex_1())
                            .child(text(&kit, format!("{}%", v.round()), 13.0, 400, "textDim")),
                    )
                    .child(self.bar(&k, w, v / 100.0, caption.clone(), cx))
                    .into_any_element()
            }
            "table" => {
                let rows = model::value_rows(&value);
                self.table(node, &k, rows, false, w, ch, window, cx)
            }
            "table-input" => {
                let rows = model::table_rows(&self.form.text(node, "data"));
                self.table(node, &k, rows, enabled, w, ch, window, cx)
            }
            "list" => self.list(node, &k, enabled, w, ch, window, cx),
            "chart" => chart(&kit, &model::chart_numbers(&value), ch),
            "file" | "folder" => {
                let (bw, bh) = m.button("Browse\u{2026}", "");
                let field_w = (w - bw - 5.0).max(0.0);
                let field = self.controls.get(
                    &k,
                    Control::Field(field_spec(model::text_of(&value), enabled)),
                    (Some(field_w), None),
                    Self::on_control,
                    window,
                    cx,
                );
                let mut browse = button(&tr_browse(&self.form), "");
                browse.enabled = enabled && !self.form.request.preview;
                let browse = self.controls.get(
                    &format!("{k}:browse"),
                    Control::Button(browse),
                    (Some(bw), Some(bh)),
                    Self::on_control,
                    window,
                    cx,
                );
                div()
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .h(px(ch as f32))
                    .child(field)
                    .child(browse)
                    .into_any_element()
            }
            "image" => match model::image_data(&value) {
                Some((format, bytes)) => {
                    let image = self
                        .images
                        .entry(k.clone())
                        .or_insert_with(|| {
                            let format = match format {
                                "png" => ImageFormat::Png,
                                "jpeg" => ImageFormat::Jpeg,
                                _ => ImageFormat::Webp,
                            };
                            Arc::new(Image::from_bytes(format, bytes))
                        })
                        .clone();
                    img(image)
                        .w(px(w as f32))
                        .h(px(ch as f32))
                        .object_fit(ObjectFit::Contain)
                        .into_any_element()
                }
                None => div().into_any_element(),
            },
            _ => div().into_any_element(),
        };
        match node.kind.as_str() {
            "choice" | "text" | "file" | "folder" => self.controls.label(&k, &caption, cx),
            "multiline" => {
                if let Some((area, _)) = self.areas.get(&k) {
                    area.update(cx, |control, cx| {
                        control.set_accessible_name(Some(caption.clone()), cx)
                    });
                }
            }
            _ => {}
        }
        let mut el = div().relative().size_full();
        if head > 0.0 {
            el = el.child(at(
                0.0,
                0.0,
                w,
                head,
                div()
                    .flex()
                    .gap(px(6.0))
                    .items_center()
                    .when(!icon.is_empty(), |d| {
                        d.child(frame::icon(&kit, &icon, layout::ICON as f32, tone))
                    })
                    .child(text(&kit, caption, 13.0, 400, tone).flex_1().min_w_0())
                    .into_any_element(),
            ));
        }
        el.child(at(0.0, top, w, ch, control)).into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn table(
        &mut self,
        node: &Node,
        k: &str,
        rows: Vec<Vec<String>>,
        selectable: bool,
        w: f64,
        h: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kit = self.kit.clone();
        let header = rows.first().cloned().unwrap_or_default();
        let sortable = node.kind == "table-input";
        let sort = self.sorts.get(k).copied().flatten();
        let body = model::sorted_body(&rows, if sortable { sort } else { None });
        let selected = model::text_of(&self.form.value(node));
        let n = header.len().max(1);
        let lh = line(&kit, 13.0, 700);
        let cells = |cells: &[String], heading: bool, row_w: f64| {
            let cell_w = ((row_w - 8.0 * (n as f64 - 1.0)) / n as f64).max(0.0);
            let mut el = div().flex().gap(px(8.0)).items_center().h_full();
            for i in 0..header.len() {
                let value = cells.get(i).cloned().unwrap_or_default();
                let arrow = heading && sortable && sort.is_some_and(|s| s.0 == i);
                el = el.child(
                    div()
                        .relative()
                        .w(px(cell_w as f32))
                        .overflow_hidden()
                        .child(
                            text(&kit, value, 13.0, if heading { 700 } else { 400 }, "text")
                                .whitespace_nowrap()
                                .text_ellipsis(),
                        )
                        .when(arrow, |d| {
                            let up = sort.is_some_and(|s| s.1);
                            d.child(
                                div()
                                    .absolute()
                                    .right_0()
                                    .top(px(((lh - 12.0) / 2.0) as f32))
                                    .child(frame::icon(
                                        &kit,
                                        if up { "chevron-up" } else { "chevron-down" },
                                        12.0,
                                        "textDim",
                                    )),
                            )
                        }),
                );
            }
            el
        };
        let mut head = div().h(px(lh as f32)).child(cells(&header, true, w));
        if sortable {
            let cell_w = ((w - 8.0 * (n as f64 - 1.0)) / n as f64).max(0.0);
            // Each header cell sorts by its column.
            let mut overlay = div()
                .absolute()
                .left_0()
                .top_0()
                .size_full()
                .flex()
                .gap(px(8.0));
            for i in 0..header.len() {
                let key = k.to_owned();
                overlay = overlay.child(
                    div()
                        .id(gpui::SharedString::from(format!("sort-{k}-{i}")))
                        .w(px(cell_w as f32))
                        .h_full()
                        .cursor_pointer()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            let next = model::next_sort(this.sorts.get(&key).copied().flatten(), i);
                            this.sorts.insert(key.clone(), next);
                            cx.notify();
                        })),
                );
            }
            head = head.relative().child(overlay);
        }
        let list_h = (h - lh - 4.0).max(0.0);
        let mut list = div()
            .id(gpui::SharedString::from(format!("table-{k}")))
            .flex()
            .flex_col();
        for (index, row) in body.iter().enumerate() {
            let highlighted = selectable && model::row_selected(&selected, &header, row);
            let node = node.clone();
            let header = header.clone();
            let picked = row.clone();
            list = list.child(
                div()
                    .id(gpui::SharedString::from(format!("row-{k}-{index}")))
                    .flex_none()
                    .h(px(layout::TABLE_ROW as f32))
                    .px(px(6.0))
                    .rounded(px(6.0))
                    .when(highlighted, |d| d.bg(kit.c("selection")))
                    .when(!highlighted && index % 2 == 0, |d| {
                        d.bg(kit.c("panelRaised"))
                    })
                    .when(selectable, |d| {
                        d.cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                let value = model::picked_row(&header, &picked);
                                this.set(&node, json!(value), cx);
                            }))
                    })
                    .child(cells(row, false, w - 12.0)),
            );
        }
        div()
            .flex()
            .flex_col()
            .gap(px(4.0))
            .child(head)
            .child(self.scrolled(format!("table-{k}"), list, w, list_h, window, cx))
            .into_any_element()
    }

    fn list(
        &mut self,
        node: &Node,
        k: &str,
        enabled: bool,
        w: f64,
        h: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kit = self.kit.clone();
        let items = model::list_items(&self.form.text(node, "data"));
        let current = model::text_of(&self.form.value(node));
        let mut list = div()
            .id(gpui::SharedString::from(format!("list-{k}")))
            .flex()
            .flex_col();
        for (index, item) in items.into_iter().enumerate() {
            let row_h = if item.subtitle.is_empty() {
                layout::LIST_ROW
            } else {
                layout::LIST_ROW_TALL
            };
            let highlighted = item.value == current;
            let node = node.clone();
            let value = item.value.clone();
            list = list.child(
                div()
                    .id(gpui::SharedString::from(format!("item-{k}-{index}")))
                    .flex_none()
                    .h(px(row_h as f32))
                    .px(px(12.0))
                    .flex()
                    .items_center()
                    .gap(px(8.0))
                    .when(highlighted, |d| d.bg(kit.c("panelRaised")))
                    .when(enabled, |d| {
                        d.active(|s| s.bg(kit.c("panelRaised"))).on_click(
                            cx.listener(move |this, _, _, cx| this.set(&node, json!(value), cx)),
                        )
                    })
                    .when(!item.icon.is_empty(), |d| {
                        d.child(frame::icon(
                            &kit,
                            &item.icon,
                            layout::ICON as f32,
                            "textDim",
                        ))
                    })
                    .child(
                        div()
                            .flex()
                            .flex_col()
                            .flex_1()
                            .min_w_0()
                            .child(
                                text(&kit, item.label.clone(), 13.0, 400, "text")
                                    .whitespace_nowrap()
                                    .text_ellipsis(),
                            )
                            .when(!item.subtitle.is_empty(), |d| {
                                d.child(
                                    text(&kit, item.subtitle.clone(), 11.0, 400, "textDim")
                                        .whitespace_nowrap()
                                        .text_ellipsis(),
                                )
                            }),
                    ),
            );
        }
        self.scrolled(format!("list-{k}"), list, w, h, window, cx)
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn tabs(
        &mut self,
        node: &Node,
        path: &[usize],
        w: f64,
        h: f64,
        enabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kit = self.kit.clone();
        let k = key(path);
        // Visible pages, by their index among the children.
        let pages: Vec<usize> = node
            .children
            .iter()
            .enumerate()
            .filter(|(_, c)| self.form.visible(c))
            .map(|(i, _)| i)
            .collect();
        let current = layout::current_tab(&self.form, node);
        let tab_key = layout::tab_key(&self.form, node);
        let n = pages.len().max(1) as f64;
        let tab_w = ((w - 6.0 - 3.0 * (n - 1.0)) / n).max(0.0);
        let mut bar = div()
            .flex()
            .gap(px(3.0))
            .p(px(3.0))
            .w(px(w as f32))
            .h(px(layout::TAB_BAR as f32))
            .rounded(px(6.0))
            .bg(kit.c("panelRaised"));
        for &i in &pages {
            let page = &node.children[i];
            let checked = current == Some(i);
            let on = enabled && self.form.enabled(page);
            let label = self.form.label(page);
            let icon = self.form.text(page, "icon");
            let id = format!("tab-{k}-{i}");
            let hovered = self.hovered.as_deref() == Some(id.as_str());
            let bright = on && (checked || hovered);
            let color = if bright { "text" } else { "textDim" };
            let key_ = tab_key.clone();
            let hover_id = id.clone();
            bar = bar.child(
                div()
                    .id(gpui::SharedString::from(id))
                    .w(px(tab_w as f32))
                    .h(px(34.0))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(if checked {
                        kit.c("border")
                    } else {
                        gpui::transparent_black()
                    })
                    .when(checked, |d| d.bg(kit.c("panel")))
                    .when(!checked && on && hovered, |d| d.bg(kit.c("hover")))
                    .flex()
                    .items_center()
                    .px(px(6.0))
                    .gap(px(6.0))
                    .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                        if *over {
                            this.hovered = Some(hover_id.clone());
                        } else if this.hovered.as_deref() == Some(hover_id.as_str()) {
                            this.hovered = None;
                        }
                        cx.notify();
                    }))
                    .when(on && !checked, |d| {
                        d.cursor_pointer()
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.form.tabs.insert(key_.clone(), i);
                                cx.notify();
                            }))
                    })
                    .when(!icon.is_empty(), |d| {
                        d.child(frame::icon(&kit, &icon, 14.0, color))
                    })
                    .child(
                        text(&kit, label, 13.0, if checked { 600 } else { 400 }, color)
                            .whitespace_nowrap()
                            .text_ellipsis(),
                    ),
            );
        }
        let page_nodes: Vec<(Node, Vec<usize>)> = match current {
            Some(i) => {
                let page = &node.children[i];
                let mut base = path.to_vec();
                base.push(i);
                if page.kind == "group" {
                    page.children
                        .iter()
                        .enumerate()
                        .map(|(j, c)| {
                            let mut p = base.clone();
                            p.push(j);
                            (c.clone(), p)
                        })
                        .collect()
                } else {
                    vec![(page.clone(), base)]
                }
            }
            None => vec![],
        };
        let page_on = enabled && current.is_some_and(|i| self.form.enabled(&node.children[i]));
        let base = (h - layout::TAB_BAR - layout::SPACING).max(0.0);
        let body = self.grid(&page_nodes, 1, w, None, base, page_on, window, cx);
        div()
            .flex()
            .flex_col()
            .gap(px(layout::SPACING as f32))
            .child(bar)
            .child(body)
            .into_any_element()
    }

    #[allow(clippy::too_many_arguments)]
    fn split(
        &mut self,
        node: &Node,
        path: &[usize],
        w: f64,
        h: f64,
        enabled: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kit = self.kit.clone();
        let k = key(path);
        let widths = match self.splits.get(&k) {
            Some(widths) if widths.len() == node.children.len() => widths.clone(),
            _ => layout::split_widths(&self.form, node, &KitMetrics(&kit), w),
        };
        let mut el = div().flex().w(px(w as f32)).h(px(h as f32));
        for (i, child) in node.children.iter().enumerate() {
            if i > 0 {
                let id = format!("handle-{k}-{i}");
                let lit = self.hovered.as_deref() == Some(id.as_str())
                    || self
                        .drag
                        .as_ref()
                        .is_some_and(|d| d.path == k && d.handle == i - 1);
                let color = if lit {
                    kit.c("accent")
                } else {
                    kit.c("border")
                };
                let (key_, hover_id, widths_) = (k.clone(), id.clone(), widths.clone());
                el = el.child(
                    div()
                        .id(gpui::SharedString::from(id))
                        .flex_none()
                        .w(px(layout::SPLIT_HANDLE as f32))
                        .h_full()
                        .flex()
                        .justify_center()
                        .cursor_col_resize()
                        .when(lit, |d| d.bg(kit.c("accent")))
                        .on_hover(cx.listener(move |this, over: &bool, _, cx| {
                            if *over {
                                this.hovered = Some(hover_id.clone());
                            } else if this.hovered.as_deref() == Some(hover_id.as_str()) {
                                this.hovered = None;
                            }
                            cx.notify();
                        }))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |this, e: &gpui::MouseDownEvent, _, cx| {
                                this.drag = Some(SplitDrag {
                                    path: key_.clone(),
                                    handle: i - 1,
                                    start: f64::from(f32::from(e.position.x)),
                                    widths: widths_.clone(),
                                });
                                cx.stop_propagation();
                                cx.notify();
                            }),
                        )
                        .child(div().w(px(2.0)).h_full().bg(color)),
                );
            }
            let mut p = path.to_vec();
            p.push(i);
            let on = enabled && self.form.enabled(child);
            let pane = if self.form.visible(child) {
                self.part(child, &p, widths[i], h, on, window, cx)
            } else {
                div().into_any_element()
            };
            el = el.child(
                div()
                    .flex_none()
                    .w(px(widths[i] as f32))
                    .h_full()
                    .overflow_hidden()
                    .child(pane),
            );
        }
        el.into_any_element()
    }
}

fn at(x: f64, y: f64, w: f64, h: f64, child: impl IntoElement) -> gpui::Div {
    div()
        .absolute()
        .left(px(x as f32))
        .top(px(y as f32))
        .w(px(w as f32))
        .h(px(h as f32))
        .child(child)
}

fn field_spec(text: String, enabled: bool) -> Field {
    Field {
        text,
        enabled,
        ..Default::default()
    }
}

/// StitchButton's look from a part's variant (`close` makes it primary).
pub fn style_button(spec: &mut Button, node: &Node) {
    spec.primary = node.variant == "primary" || (node.variant.is_empty() && node.close);
    spec.danger = node.variant == "danger";
    spec.flat = node.variant == "quiet";
}

fn tr_browse(form: &Form) -> String {
    crate::pages::tr(&form.request.language, "MacroFormControl", "Browse\u{2026}")
}

/// Bars from the lowest value (or 0) to the highest, 3 px apart.
fn chart(kit: &Kit, numbers: &[f64], h: f64) -> AnyElement {
    if numbers.is_empty() {
        return div().into_any_element();
    }
    let max = numbers.iter().fold(0.0f64, |a, &n| a.max(n));
    let min = numbers.iter().fold(0.0f64, |a, &n| a.min(n));
    let span = if max - min == 0.0 { 1.0 } else { max - min };
    let mut el = div().flex().gap(px(3.0)).size_full();
    for &n in numbers {
        let top = h * (max - n.max(0.0)) / span;
        let bar = h * n.abs() / span;
        el = el.child(
            div().flex_1().h_full().relative().child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(top as f32))
                    .h(px(bar as f32))
                    .bg(kit.c("accent")),
            ),
        );
    }
    el.into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slider_form() -> Form {
        Form::new(model::Request::parse(
            r#"{
            "kind":"window", "live":true,
            "controls":[{"id":"parent","kind":"group","children":[
                {"id":"slider","kind":"slider","name":"level","value":40}
            ]}]
        }"#,
        ))
    }

    #[test]
    fn slider_actions_and_keys_read_the_latest_value_and_report_whole_steps() {
        let mut form = slider_form();
        let path = [0, 0];
        let set = |n| {
            SliderEdit::action(
                AccessibleAction::SetValue,
                Some(&ActionData::NumericValue(n)),
            )
        };
        assert!(set(f64::NAN).is_none());
        assert!(SliderEdit::action(AccessibleAction::SetValue, None).is_none());
        assert!(SliderEdit::key("tab").is_none());
        for (i, (edit, expected)) in [
            (set(71.8), 72),
            (SliderEdit::key("right"), 73),
            (SliderEdit::action(AccessibleAction::Decrement, None), 72),
            (SliderEdit::key("home"), 0),
            (SliderEdit::action(AccessibleAction::Increment, None), 1),
            (SliderEdit::key("end"), 100),
        ]
        .into_iter()
        .enumerate()
        {
            let line = edit.unwrap().apply(&mut form, &path).unwrap();
            let reply: Value = serde_json::from_str(&line).unwrap();
            assert_eq!(
                reply,
                json!({"answer":"change","text":(i + 1).to_string(),"values":{"level":expected}})
            );
        }
        assert_eq!(set(500.0).unwrap().apply(&mut form, &path), None);
        assert_eq!(SliderEdit::key("up").unwrap().apply(&mut form, &path), None);
    }

    #[test]
    fn a_slider_cannot_change_after_a_patch_hides_or_disables_its_branch() {
        let mut form = slider_form();
        let change = SliderEdit::key("left").unwrap();
        form.apply(&[json!({"controls":{"parent":{"enabled":false}}})]);
        assert_eq!(change.apply(&mut form, &[0, 0]), None);
        form.apply(&[json!({"controls":{"parent":{"enabled":true},"slider":{"visible":false}}})]);
        assert_eq!(change.apply(&mut form, &[0, 0]), None);
        assert_eq!(change.apply(&mut form, &[0]), None);
        assert_eq!(change.apply(&mut form, &[0, 1]), None);
        form.apply(&[json!({"controls":{"slider":{"visible":true}}})]);
        assert!(change.apply(&mut form, &[0, 0]).is_some());
    }
}
