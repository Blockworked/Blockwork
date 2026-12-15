//! Keyed Stitch controls for the shell's pages: each key keeps one control
//! across renders, updated only when what it should show changes.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use blockstitch_gpui::controls::{ControlEvent, Kit, StitchControl};
use blockstitch_view::controls::{Button, Check, Combo, Control, Field, Slider, Switch};
use gpui::{AnyElement, Context, Entity, Render, Subscription, Window, div, prelude::*, px};

pub(crate) struct TextTip {
    pub(crate) kit: Rc<Kit>,
    pub(crate) text: gpui::SharedString,
}

impl Render for TextTip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .max_w(px(320.))
            .px(px(8.))
            .py(px(4.))
            .rounded(px(6.))
            .bg(self.kit.c("panelRaised"))
            .border_1()
            .border_color(self.kit.c("border"))
            .shadow_sm()
            .text_size(px(12.))
            .font_family(blockstitch_gpui::FONT_FAMILY)
            .text_color(self.kit.c("text"))
            .child(self.text.clone())
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ButtonSpec {
    pub text: String,
    pub icon: String,
    pub icon_filled: bool,
    pub icon_color: Option<String>,
    pub primary: bool,
    pub danger: bool,
    pub flat: bool,
    pub disabled: bool,
    pub width: Option<f64>,
    pub height: Option<f64>,
    pub font_size: Option<f64>,
}

impl ButtonSpec {
    pub fn icon(mut self, icon: &str) -> Self {
        self.icon = icon.into();
        self
    }
    pub fn primary(mut self, on: bool) -> Self {
        self.primary = on;
        self
    }
    pub fn danger(mut self) -> Self {
        self.danger = true;
        self
    }
    pub fn flat(mut self) -> Self {
        self.flat = true;
        self
    }
    pub fn enabled(mut self, on: bool) -> Self {
        self.disabled = !on;
        self
    }
    pub fn size(mut self, w: Option<f64>, h: f64) -> Self {
        self.width = w;
        self.height = Some(h);
        self
    }
    pub fn filled(mut self, color: String) -> Self {
        self.icon_filled = true;
        self.icon_color = Some(color);
        self
    }
}

/// What a keyed control shows.
#[derive(Debug, Clone, PartialEq)]
pub enum Widget {
    Button(ButtonSpec),
    Switch {
        name: String,
        checked: bool,
        enabled: bool,
    },
    Check {
        text: String,
        checked: bool,
        enabled: bool,
    },
    Combo {
        labels: Vec<String>,
        current: usize,
        enabled: bool,
        width: f64,
    },
    /// A combo that can show nothing chosen yet: `placeholder`, dimmed.
    Choose {
        labels: Vec<String>,
        current: Option<usize>,
        placeholder: String,
        enabled: bool,
        width: f64,
    },
    Slider {
        value: f64,
        from: f64,
        to: f64,
        step: f64,
        ticks: bool,
        width: f64,
    },
    Field {
        text: String,
        placeholder: String,
        width: f64,
    },
    /// A field with Qt's `readOnly` or `echoMode: TextInput.Password`.
    Masked {
        text: String,
        placeholder: String,
        width: f64,
        password: bool,
        read_only: bool,
    },
}

pub fn button(text: impl Into<String>) -> ButtonSpec {
    ButtonSpec {
        text: text.into(),
        ..Default::default()
    }
}

impl Widget {
    fn spec(&self) -> Control {
        match self.clone() {
            Widget::Button(b) => Control::Button(Button {
                text: b.text,
                icon_name: b.icon,
                icon_filled: b.icon_filled,
                icon_color: b.icon_color,
                primary: b.primary,
                danger: b.danger,
                flat: b.flat,
                enabled: !b.disabled,
                implicit_width: b.width,
                implicit_height: b.height,
                font_size: b.font_size,
                ..Default::default()
            }),
            Widget::Switch {
                name,
                checked,
                enabled,
            } => Control::Switch(Switch {
                name,
                checked,
                enabled,
                ..Default::default()
            }),
            Widget::Check {
                text,
                checked,
                enabled,
            } => Control::Check(Check {
                text,
                checked,
                enabled,
                ..Default::default()
            }),
            Widget::Combo {
                labels,
                current,
                enabled,
                ..
            } => Control::Combo(Combo {
                model: labels,
                current_index: current,
                enabled,
                ..Default::default()
            }),
            Widget::Choose {
                labels,
                current,
                placeholder,
                enabled,
                ..
            } => Control::Combo(Combo {
                model: labels,
                current_index: current.unwrap_or(usize::MAX),
                enabled,
                placeholder_text: placeholder,
                ..Default::default()
            }),
            Widget::Slider {
                value,
                from,
                to,
                step,
                ticks,
                ..
            } => Control::Slider(Slider {
                value,
                from,
                to,
                step_size: step,
                ticks,
                ..Default::default()
            }),
            Widget::Field {
                text, placeholder, ..
            } => Control::Field(Field {
                text,
                placeholder_text: placeholder,
                enabled: true,
                ..Default::default()
            }),
            Widget::Masked {
                text,
                placeholder,
                password,
                read_only,
                ..
            } => Control::Field(Field {
                text,
                placeholder_text: placeholder,
                enabled: true,
                password,
                read_only,
                ..Default::default()
            }),
        }
    }

    fn text(&self) -> Option<&String> {
        match self {
            Widget::Field { text, .. } | Widget::Masked { text, .. } => Some(text),
            _ => None,
        }
    }

    fn width(&self) -> Option<f64> {
        match self {
            Widget::Combo { width, .. }
            | Widget::Choose { width, .. }
            | Widget::Slider { width, .. } => Some(*width),
            Widget::Field { width, .. } | Widget::Masked { width, .. } => Some(*width),
            _ => None,
        }
    }
}

struct Entry {
    control: Entity<StitchControl>,
    shown: Option<Widget>,
    _events: Subscription,
}

pub type Handler<T> = fn(&mut T, &str, &ControlEvent, &mut Window, &mut Context<T>);

pub struct Widgets {
    pub kit: Rc<Kit>,
    entries: HashMap<String, Entry>,
    used: HashSet<String>,
    /// Accessible names for controls whose own text doesn't say what they are.
    names: HashMap<String, String>,
    /// Hover tooltips (Qt's `ToolTip.text`), set for this render.
    tips: HashMap<String, String>,
}

impl Widgets {
    pub fn new(kit: Rc<Kit>) -> Self {
        Self {
            kit,
            entries: HashMap::new(),
            used: HashSet::new(),
            names: HashMap::new(),
            tips: HashMap::new(),
        }
    }

    /// Starts a render: controls not asked for again by `end` are dropped.
    pub fn begin(&mut self) {
        self.used.clear();
    }

    pub fn end(&mut self) {
        let used = &self.used;
        self.entries.retain(|key, _| used.contains(key));
        self.names.retain(|key, _| used.contains(key));
    }

    /// Shows `text` on hover over the control shown as `key`, this render.
    pub fn tip(&mut self, key: &str, text: impl Into<String>) {
        self.tips.insert(key.to_owned(), text.into());
    }

    /// Shows `widget` again on the next render, undoing what a click did to it.
    pub fn reset(&mut self, key: &str) {
        if let Some(entry) = self.entries.get_mut(key) {
            entry.shown = None;
        }
    }

    /// Names the control shown as `key` for screen readers (Qt's `Accessible.name`).
    pub fn name(&mut self, key: &str, name: impl Into<String>) {
        self.names.insert(key.to_owned(), name.into());
    }

    /// A field's current text, as typed.
    pub fn text(&self, key: &str, cx: &gpui::App) -> Option<String> {
        self.entries.get(key)?.control.read(cx).text()
    }

    /// The control shown as `key`, for its focus or text menu.
    pub fn control(&self, key: &str) -> Option<Entity<StitchControl>> {
        Some(self.entries.get(key)?.control.clone())
    }

    pub fn get<T: 'static>(
        &mut self,
        key: &str,
        widget: Widget,
        on: Handler<T>,
        window: &mut Window,
        cx: &mut Context<T>,
    ) -> AnyElement {
        self.used.insert(key.to_owned());
        if !self.entries.contains_key(key) {
            let kit = self.kit.clone();
            let spec = widget.spec();
            let control = cx.new(|cx| StitchControl::new(spec, kit, window, cx));
            let name = key.to_owned();
            let events = cx.subscribe_in(&control, window, move |this, _, event, window, cx| {
                on(this, &name, event, window, cx)
            });
            self.entries.insert(
                key.to_owned(),
                Entry {
                    control,
                    shown: None,
                    _events: events,
                },
            );
        }
        let entry = self.entries.get_mut(key).unwrap();
        if entry.shown.as_ref() != Some(&widget) {
            let spec = widget.spec();
            let width = widget.width();
            let text = widget.text().cloned();
            let field_changed = match (entry.shown.as_ref().and_then(Widget::text), &text) {
                (Some(old), Some(new)) => old != new,
                _ => true,
            };
            entry.control.update(cx, |c, cx| {
                if let Some(text) = text {
                    // Echoing an edit back into the field would reset its cursor and undo history.
                    if field_changed && c.text().as_ref() != Some(&text) {
                        c.set_text(&text, cx);
                    }
                } else {
                    c.control = spec;
                }
                c.size = width.map(|w| (w, c.implicit_size().1));
                cx.notify();
            });
            entry.shown = Some(widget.clone());
        }
        let tip = self.tips.remove(key).filter(|t| !t.is_empty());
        if entry.control.read(cx).tooltip != tip {
            let tip = tip.clone();
            entry.control.update(cx, |c, cx| c.set_tooltip(tip, cx));
        }
        // The kit puts its own node in the tree; it only needs the name.
        // A given name, else the tooltip, else (for an icon) a name for the icon.
        let given = self.names.get(key).or(tip.as_ref()).map(String::as_str);
        let node = crate::a11y::node(&widget, given);
        let name = Some(node.name).filter(|n| !n.is_empty());
        let id = Some(key.to_owned());
        let c = entry.control.read(cx);
        if c.accessible_name != name || c.accessible_id != id {
            entry.control.update(cx, |c, cx| {
                c.accessible_id = id;
                c.set_accessible_name(name, cx);
            });
        }
        entry.control.clone().into_any_element()
    }
}
