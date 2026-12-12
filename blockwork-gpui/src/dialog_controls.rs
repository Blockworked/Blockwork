//! Keyed Stitch controls built from any `Control` spec, for pages whose
//! controls need more than `widgets::Widget` covers (font sizes, monospace,
//! fixed sizes). Like `Widgets`, each key keeps one control across renders.

use std::collections::{HashMap, HashSet};
use std::rc::Rc;

use blockstitch_gpui::controls::{EditAction, Kit, StitchControl};
use blockstitch_view::controls::{Button, Control, Field};
use gpui::{
    AnyElement, App, Context, Entity, FocusHandle, Focusable, Subscription, Window, prelude::*,
};

use crate::widgets::Handler;

struct Entry {
    control: Entity<StitchControl>,
    /// The spec and size shown last, as debug text: `Control` has no `PartialEq`.
    shown: String,
    _events: Subscription,
}

pub struct PageControls {
    pub kit: Rc<Kit>,
    entries: HashMap<String, Entry>,
    used: HashSet<String>,
}

impl PageControls {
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

    pub fn begin(&mut self) {
        self.used.clear();
    }

    /// Drops controls the last render did not ask for.
    pub fn end(&mut self) {
        let used = &self.used;
        self.entries.retain(|key, _| used.contains(key));
    }

    pub fn text(&self, key: &str, cx: &App) -> Option<String> {
        self.entries.get(key)?.control.read(cx).text()
    }

    /// Replaces a field's text, as assigning `text` in QML does.
    pub fn set_text(&self, key: &str, text: &str, cx: &mut App) {
        if let Some(entry) = self.entries.get(key) {
            entry.control.update(cx, |c, cx| c.set_text(text, cx));
        }
    }

    pub fn select_all(&self, key: &str, cx: &mut App) {
        if let Some(entry) = self.entries.get(key) {
            entry
                .control
                .update(cx, |c, cx| c.edit(EditAction::SelectAll, cx));
        }
    }

    pub fn focus_handle(&self, key: &str, cx: &App) -> Option<FocusHandle> {
        Some(self.entries.get(key)?.control.read(cx).focus_handle(cx))
    }

    /// The control for `key`, showing `control` at `size` (else its own).
    /// A field keeps what was typed unless `control`'s text changes.
    pub fn get<T: 'static>(
        &mut self,
        key: &str,
        control: Control,
        size: Option<(f64, f64)>,
        on: Handler<T>,
        window: &mut Window,
        cx: &mut Context<T>,
    ) -> AnyElement {
        self.used.insert(key.to_owned());
        let shown = format!("{control:?}{size:?}");
        if !self.entries.contains_key(key) {
            let kit = self.kit.clone();
            let spec = control.clone();
            let entity = cx.new(|cx| {
                let mut c = StitchControl::new(spec, kit, window, cx);
                c.size = size.map(|(w, h)| (w, if h > 0.0 { h } else { c.implicit_size().1 }));
                c
            });
            let name = key.to_owned();
            let events = cx.subscribe_in(&entity, window, move |this, _, event, window, cx| {
                on(this, &name, event, window, cx)
            });
            self.entries.insert(
                key.to_owned(),
                Entry {
                    control: entity,
                    shown,
                    _events: events,
                },
            );
        } else {
            let entry = self.entries.get_mut(key).unwrap();
            if entry.shown != shown {
                entry.control.update(cx, |c, cx| {
                    match (&mut c.control, control) {
                        (Control::Field(old), Control::Field(new)) => {
                            let retyped = old.text != new.text;
                            let text = new.text.clone();
                            *old = new;
                            if retyped {
                                c.set_text(&text, cx);
                            }
                        }
                        (old, new) => *old = new,
                    }
                    c.size = size.map(|(w, h)| (w, if h > 0.0 { h } else { c.implicit_size().1 }));
                    cx.notify();
                });
                entry.shown = shown;
            }
        }
        self.entries[key].control.clone().into_any_element()
    }
}

/// A StitchButton with `text` and an optional Lucide `icon`.
pub fn button(text: impl Into<String>, icon: &str) -> Button {
    Button {
        text: text.into(),
        icon_name: icon.into(),
        enabled: true,
        ..Default::default()
    }
}

/// A StitchTextField.
pub fn field(text: impl Into<String>, placeholder: impl Into<String>) -> Field {
    Field {
        text: text.into(),
        placeholder_text: placeholder.into(),
        enabled: true,
        ..Default::default()
    }
}
