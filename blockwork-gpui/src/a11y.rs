//! Accessibility roles and names for the shell's Stitch controls, through
//! GPUI's AccessKit tree: the GPUI side of Qt's `Accessible.role` and
//! `Accessible.name`. StitchControl draws itself without a node, so each one
//! is wrapped in a node that names it and takes the screen reader's actions.

use gpui::{AccessibleAction, AnyElement, Role, SharedString, Toggled, div, prelude::*};

use crate::widgets::Widget;

/// What a control exposes: its role, name and state.
#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    pub role: Role,
    pub name: String,
    pub toggled: Option<bool>,
    pub value: Option<String>,
    /// A slider's value, minimum, maximum and step.
    pub range: Option<(f64, f64, f64, f64)>,
}

/// StitchButton's `Accessible.name`: its text, else its tooltip. Icon-only
/// buttons the caller didn't name fall back to a name for the icon.
pub fn node(widget: &Widget, name: Option<&str>) -> Node {
    // Visible text wins for buttons and switches; fields prefer the row's name.
    let named = |own: &str| {
        if own.is_empty() {
            name.unwrap_or_default().to_owned()
        } else {
            own.to_owned()
        }
    };
    let labelled = |hint: &str| match name.filter(|n| !n.is_empty()) {
        Some(name) => name.to_owned(),
        None => hint.to_owned(),
    };
    let mut node = Node {
        role: Role::Button,
        name: String::new(),
        toggled: None,
        value: None,
        range: None,
    };
    match widget {
        Widget::Button(b) => {
            node.name = named(&b.text);
            if node.name.is_empty() {
                node.name = icon_name(&b.icon).to_owned();
            }
        }
        Widget::Switch {
            name: own, checked, ..
        } => {
            node.role = Role::Switch;
            node.name = named(own);
            node.toggled = Some(*checked);
        }
        Widget::Check { text, checked } => {
            node.role = Role::CheckBox;
            node.name = named(text);
            node.toggled = Some(*checked);
        }
        Widget::Combo {
            labels, current, ..
        } => {
            node.role = Role::ComboBox;
            node.name = named("");
            node.value = labels.get(*current).cloned();
        }
        Widget::Choose {
            labels,
            current,
            placeholder,
            ..
        } => {
            node.role = Role::ComboBox;
            node.name = named("");
            node.value = Some(
                current
                    .and_then(|i| labels.get(i).cloned())
                    .unwrap_or_else(|| placeholder.clone()),
            );
        }
        Widget::Slider {
            value,
            from,
            to,
            step,
            ..
        } => {
            node.role = Role::Slider;
            node.name = named("");
            node.range = Some((*value, *from, *to, *step));
        }
        Widget::Field {
            text, placeholder, ..
        } => {
            node.role = Role::TextInput;
            node.name = labelled(placeholder);
            node.value = Some(text.clone());
        }
        Widget::Masked {
            text,
            placeholder,
            password,
            ..
        } => {
            node.role = if *password {
                Role::PasswordInput
            } else {
                Role::TextInput
            };
            node.name = labelled(placeholder);
            // Never hand a secret to the accessibility bus.
            node.value = (!password).then(|| text.clone());
        }
    }
    node
}

/// EditorPage.qml's tooltip for a header button, the name Qt reads out.
pub fn header_name(key: &str, sidebar_collapsed: bool, phase: &str) -> Option<&'static str> {
    Some(match key {
        "sidebar" if sidebar_collapsed => "Show sidebar",
        "sidebar" => "Hide sidebar",
        "macro_menu" => "Macro actions",
        "run" => "Run macro",
        "record" => match phase {
            "Countdown" => "Cancel recording",
            "Active" => "Stop recording",
            _ => "Record keys and clicks into this macro",
        },
        "recording_settings" => "Recording settings",
        "undo" => "Undo",
        "redo" => "Redo",
        "save_macro" => "Save macro",
        "edit_menu" => "Undo, redo and save",
        "open_settings" => "Settings",
        _ => return None,
    })
}

/// Names for the icon-only buttons nobody named, after Qt's tooltips.
pub fn icon_name(icon: &str) -> &'static str {
    match icon {
        "panel-left" => "Hide sidebar",
        "ellipsis" => "More actions",
        "play" => "Run macro",
        "square" => "Stop",
        "circle" => "Record",
        "chevron-down" => "More options",
        "undo" => "Undo",
        "redo" => "Redo",
        "save" => "Save macro",
        "settings" => "Settings",
        "x" => "Close",
        "plus" => "Add",
        "trash" | "trash-2" => "Delete",
        "pencil" => "Rename",
        "copy" => "Copy",
        "search" => "Search",
        "arrow-left" | "chevron-left" => "Back",
        "refresh-cw" | "rotate-ccw" => "Reset to default",
        "folder" | "folder-open" => "Choose a folder",
        "external-link" => "Open on the website",
        "flag" => "Report",
        "eye" => "Show",
        "eye-off" => "Hide",
        _ => "",
    }
}

/// Wraps a drawn control in its accessibility node. `act` runs a screen
/// reader's click; the wrapper adds no pointer handling of its own.
pub fn wrap(
    key: &str,
    node: Node,
    control: AnyElement,
    act: impl Fn(&mut gpui::Window, &mut gpui::App) + 'static,
) -> AnyElement {
    let mut el = div()
        .id(SharedString::from(format!("a11y:{key}")))
        .flex()
        .flex_none()
        .role(node.role)
        .accessibility_id(SharedString::from(key.to_owned()))
        .on_a11y_action(AccessibleAction::Click, move |_, window, cx| {
            act(window, cx)
        });
    if !node.name.is_empty() {
        el = el.aria_label(node.name);
    }
    if let Some(on) = node.toggled {
        el = el.aria_toggled(if on { Toggled::True } else { Toggled::False });
    }
    if let Some(value) = node.value {
        el = el.aria_value(value);
    }
    if let Some((value, from, to, step)) = node.range {
        el = el
            .aria_numeric_value(value)
            .aria_min_numeric_value(from)
            .aria_max_numeric_value(to)
            .aria_numeric_value_step(step);
    }
    el.child(control).into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::button;

    #[test]
    fn icon_buttons_take_the_given_name_then_the_icon() {
        let icon = Widget::Button(button("").icon("undo"));
        assert_eq!(node(&icon, None).name, "Undo");
        assert_eq!(
            node(&icon, Some("Undo the last edit")).name,
            "Undo the last edit"
        );
        let text = Widget::Button(button("Run").icon("play"));
        assert_eq!(node(&text, Some("Run macro")).name, "Run");
    }

    #[test]
    fn switches_and_fields_expose_state() {
        let switch = Widget::Switch {
            name: "Close to tray".into(),
            checked: true,
            enabled: true,
        };
        let n = node(&switch, None);
        assert_eq!((n.role, n.toggled), (Role::Switch, Some(true)));
        let secret = Widget::Masked {
            text: "hunter2".into(),
            placeholder: String::new(),
            width: 100.0,
            password: true,
            read_only: false,
        };
        let n = node(&secret, Some("Token"));
        assert_eq!(
            (n.role, n.value, n.name.as_str()),
            (Role::PasswordInput, None, "Token")
        );
    }

    #[test]
    fn rows_name_their_combo() {
        let combo = Widget::Combo {
            labels: vec!["Light".into(), "Dark".into()],
            current: 1,
            enabled: true,
            width: 210.0,
        };
        let n = node(&combo, Some("Theme"));
        assert_eq!(
            (n.name.as_str(), n.value.as_deref()),
            ("Theme", Some("Dark"))
        );
    }
}
