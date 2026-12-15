//! Keyed Stitch controls for the G7 pages, taking any control spec (read-only
//! and multiline fields too). Each key keeps one control across renders.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use blockstitch_gpui::controls::{ControlEvent, Kit, StitchControl};
use blockstitch_view::controls::{Button, Check, Combo, Control, Field};
use gpui::{AnyElement, App, Context, Entity, Focusable, Subscription, Window, prelude::*};

pub type Handler<T> = fn(&mut T, &str, &ControlEvent, &mut Window, &mut Context<T>);

struct Entry {
    control: Entity<StitchControl>,
    shown: Option<(Control, (Option<f64>, Option<f64>))>,
    _events: Subscription,
}

pub struct Controls {
    pub kit: Rc<Kit>,
    entries: HashMap<String, Entry>,
    used: HashSet<String>,
}

/// A button with `text` and Lucide `icon`.
pub fn button(text: impl Into<String>, icon: &str) -> Button {
    Button {
        text: text.into(),
        icon_name: icon.into(),
        enabled: true,
        ..Default::default()
    }
}

pub fn check(text: impl Into<String>, checked: bool) -> Control {
    Control::Check(Check {
        text: text.into(),
        checked,
        enabled: true,
        ..Default::default()
    })
}

pub fn combo(model: Vec<String>, current: usize, enabled: bool) -> Control {
    Control::Combo(Combo {
        model,
        current_index: current,
        enabled,
        ..Default::default()
    })
}

pub fn field(text: impl Into<String>, placeholder: impl Into<String>) -> Field {
    Field {
        text: text.into(),
        placeholder_text: placeholder.into(),
        enabled: true,
        ..Default::default()
    }
}

/// Specs compare by their JSON-ish debug text, since Control has no PartialEq.
fn same(a: &Control, b: &Control) -> bool {
    format!("{a:?}") == format!("{b:?}")
}

impl Controls {
    pub fn new(kit: Rc<Kit>) -> Self {
        Self {
            kit,
            entries: HashMap::new(),
            used: HashSet::new(),
        }
    }

    /// Sets the hover tooltip (Qt's `ToolTip.text`) of the control shown as `key`.
    pub fn tip(&self, key: &str, text: Option<String>, cx: &mut App) {
        if let Some(entry) = self.entries.get(key)
            && entry.control.read(cx).tooltip != text
        {
            entry.control.update(cx, |c, cx| c.set_tooltip(text, cx));
        }
    }

    pub fn label(&self, key: &str, name: &str, cx: &mut App) {
        if let Some(entry) = self.entries.get(key) {
            let name = (!name.is_empty()).then_some(name);
            if entry.control.read(cx).accessible_name.as_deref() != name {
                entry.control.update(cx, |c, cx| {
                    c.set_accessible_name(name.map(str::to_owned), cx)
                });
            }
        }
    }

    pub fn begin(&mut self) {
        self.used.clear();
    }

    /// Drops controls the last render didn't ask for.
    pub fn end(&mut self) {
        let used = &self.used;
        self.entries.retain(|key, _| used.contains(key));
    }

    /// A field's text as typed.
    pub fn text(&self, key: &str, cx: &gpui::App) -> Option<String> {
        self.entries.get(key)?.control.read(cx).text()
    }

    /// Sets a field's text, as assigning `text` in QML does.
    pub fn set_text(&mut self, key: &str, text: &str, cx: &mut gpui::App) {
        if let Some(entry) = self.entries.get(key) {
            entry.control.update(cx, |c, cx| c.set_text(text, cx));
        }
    }

    pub fn focus(&self, key: &str, window: &mut Window, cx: &mut gpui::App) {
        if let Some(entry) = self.entries.get(key) {
            let handle = entry.control.read(cx).focus_handle(cx);
            window.focus(&handle, cx);
        }
    }

    /// Paints the control again from its spec on the next render.
    pub fn reset(&mut self, key: &str) {
        if let Some(entry) = self.entries.get_mut(key) {
            entry.shown = None;
        }
    }

    /// The control under `key`, made or updated to show `spec`; `size`
    /// overrides its implicit width and height.
    pub fn get<T: 'static>(
        &mut self,
        key: &str,
        spec: Control,
        size: (Option<f64>, Option<f64>),
        on: Handler<T>,
        window: &mut Window,
        cx: &mut Context<T>,
    ) -> AnyElement {
        self.used.insert(key.to_owned());
        if !self.entries.contains_key(key) {
            let kit = self.kit.clone();
            let first = spec.clone();
            let control = cx.new(|cx| StitchControl::new(first, kit, window, cx));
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
        let changed = entry
            .shown
            .as_ref()
            .is_none_or(|(old, was)| !same(old, &spec) || *was != size);
        if changed {
            let text_changed = match (&entry.shown, &spec) {
                (Some((Control::Field(old), _)), Control::Field(new)) => old.text != new.text,
                _ => true,
            };
            let shown = spec.clone();
            entry.control.update(cx, |c, cx| {
                let text = match &spec {
                    Control::Field(f) => Some(f.text.clone()),
                    _ => None,
                };
                // A field keeps what was typed unless its text changes.
                let typed = c.text();
                c.control = spec;
                if let Some(text) = text {
                    if text_changed {
                        c.set_text(&text, cx);
                    } else if let Some(typed) = typed {
                        c.set_text(&typed, cx);
                    }
                }
                let (w, h) = c.implicit_size();
                c.size = (size != (None, None)).then(|| (size.0.unwrap_or(w), size.1.unwrap_or(h)));
                cx.notify();
            });
            entry.shown = Some((shown, size));
        }
        entry.control.clone().into_any_element()
    }
}
