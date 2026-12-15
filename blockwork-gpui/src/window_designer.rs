//! WindowDesigner.qml and WindowDesignerOutline.qml: edits a show window or
//! form window block's parts as an outline, a live preview and a property
//! column, then sends the whole block back with `edit_instruction`.

use std::collections::HashSet;

use blockstitch_gpui::controls::ControlEvent;
use blockstitch_view::{
    controls::Control, popups::MenuItem, snap::Step, value_drag::InstructionAt,
};
use gpui::{
    AnyElement, Context, CursorStyle, FontWeight, MouseButton, Window, div, prelude::*, px,
    relative, uniform_list,
};
use serde_json::{Value, json};

use crate::editor::{instruction_at, instruction_body};
use crate::form_view::{FormView, PreviewPick};
use crate::page_controls::{button, check, combo, field};
use crate::pages::{Page, Ui, Wait, tr};
use crate::prompt_form::Node as FormNode;
use crate::{Shell, frame};

/// One component on the palette of parts.
#[derive(Debug, Clone, PartialEq)]
pub struct Part {
    pub name: &'static str,
    pub ty: &'static str,
    pub layout: &'static str,
    pub display: &'static str,
    pub input: &'static str,
    pub icon: &'static str,
    pub group: &'static str,
}

const fn part(
    name: &'static str,
    ty: &'static str,
    kind: (&'static str, &'static str, &'static str),
    icon: &'static str,
    group: &'static str,
) -> Part {
    Part {
        name,
        ty,
        layout: kind.0,
        display: kind.1,
        input: kind.2,
        icon,
        group,
    }
}

const L: &str = "Layout";
const D: &str = "Display";
const I: &str = "Input";
const A: &str = "Actions";

/// `parts`, in the designer's order.
pub const PARTS: &[Part] = &[
    part(
        "Column",
        "WindowLayout",
        ("column", "", ""),
        "panel-left",
        L,
    ),
    part("Row", "WindowLayout", ("row", "", ""), "panel-bottom", L),
    part("Grid", "WindowLayout", ("grid", "", ""), "layout-grid", L),
    part("Scroll area", "WindowLayout", ("scroll", "", ""), "list", L),
    part("Group", "WindowLayout", ("group", "", ""), "folder", L),
    part("Spacer", "WindowLayout", ("spacer", "", ""), "minus", L),
    part(
        "Tabs",
        "WindowLayout",
        ("tabs", "", ""),
        "layout-panel-top",
        L,
    ),
    part(
        "Split panes",
        "WindowLayout",
        ("split", "", ""),
        "columns-2",
        L,
    ),
    part("Heading", "WindowDisplay", ("", "heading", ""), "type", D),
    part(
        "Subheading",
        "WindowDisplay",
        ("", "subheading", ""),
        "heading-2",
        D,
    ),
    part("Text", "WindowDisplay", ("", "body", ""), "file-text", D),
    part("Caption", "WindowDisplay", ("", "caption", ""), "info", D),
    part("Divider", "WindowDisplay", ("", "divider", ""), "minus", D),
    part("Icon", "WindowDisplay", ("", "icon", ""), "star", D),
    part(
        "Table",
        "WindowDisplay",
        ("", "table", ""),
        "layout-grid",
        D,
    ),
    part(
        "Progress bar",
        "WindowDisplay",
        ("", "progress", ""),
        "gauge",
        D,
    ),
    part(
        "Bar chart",
        "WindowDisplay",
        ("", "chart", ""),
        "sliders-horizontal",
        D,
    ),
    part("Image", "WindowDisplay", ("", "image", ""), "image", D),
    part("Label", "WindowNote", ("", "", ""), "file-text", D),
    part(
        "Text box",
        "WindowTextBox",
        ("", "", ""),
        "text-cursor-input",
        I,
    ),
    part(
        "Checkbox",
        "WindowCheckbox",
        ("", "", ""),
        "circle-check",
        I,
    ),
    part("Drop-down", "WindowChoice", ("", "", ""), "chevron-down", I),
    part(
        "Slider",
        "WindowInput",
        ("", "", "slider"),
        "sliders-horizontal",
        I,
    ),
    part(
        "Multiline text",
        "WindowInput",
        ("", "", "multiline"),
        "file-text",
        I,
    ),
    part(
        "Selectable list",
        "WindowInput",
        ("", "", "list"),
        "list",
        I,
    ),
    part(
        "Selectable table",
        "WindowInput",
        ("", "", "table"),
        "table",
        I,
    ),
    part(
        "File picker",
        "WindowInput",
        ("", "", "file"),
        "folder-open",
        I,
    ),
    part(
        "Folder picker",
        "WindowInput",
        ("", "", "folder"),
        "folder",
        I,
    ),
    part(
        "Button",
        "WindowButton",
        ("", "", ""),
        "square-mouse-pointer",
        A,
    ),
    part(
        "When edited",
        "WindowOnChange",
        ("", "", ""),
        "refresh-cw",
        A,
    ),
];

/// The only part a tabs layout takes.
const TAB: Part = part(
    "Tab",
    "WindowLayout",
    ("group", "", ""),
    "layout-panel-top",
    L,
);

/// One outline row: a component and where it sits.
#[derive(Debug, Clone, PartialEq)]
pub struct Row {
    pub block: Value,
    pub path: Vec<usize>,
    pub siblings: usize,
}

pub fn text_value(t: &str) -> Value {
    json!({"kind": "Text", "value": t})
}

fn s<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key].as_str().unwrap_or_default()
}

pub fn is_container(block: &Value) -> bool {
    block["type"] == "WindowLayout" && block["layout"] != "spacer"
}

/// Layouts that draw a label header, so icon and frame have somewhere to go.
pub fn framed(block: &Value) -> bool {
    block["type"] == "WindowLayout"
        && ["column", "row", "grid", "group"].contains(&s(block, "layout"))
}

pub fn part_for(block: &Value) -> Option<&'static Part> {
    PARTS.iter().find(|p| {
        p.ty == s(block, "type")
            && p.layout == s(block, "layout")
            && p.display == s(block, "display")
            && p.input == s(block, "input")
    })
}

pub fn part_name(locale: &str, block: &Value) -> String {
    part_for(block).map_or_else(
        || s(block, "type").to_owned(),
        |p| tr(locale, "WindowDesigner", p.name),
    )
}

/// `displayValue`: literal text, else a variable's name, else `fallback`.
pub fn display_value(value: &Value, fallback: Option<&str>) -> String {
    match value {
        Value::String(s) => s.clone(),
        v if v["kind"] == "Text" || v["kind"] == "Number" => plain(&v["value"]),
        v => fallback.map_or_else(
            || {
                if v["kind"] == "Var" {
                    s(v, "name").to_owned()
                } else {
                    String::new()
                }
            },
            str::to_owned,
        ),
    }
}

fn plain(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Number(n) => match n.as_f64() {
            Some(f) if f.fract() == 0.0 && f.abs() < 1e15 => format!("{}", f as i64),
            _ => n.to_string(),
        },
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

pub fn component_name(locale: &str, block: &Value) -> String {
    let label = if block.get("label").is_some_and(|l| !l.is_null()) {
        &block["label"]
    } else {
        &block["text"]
    };
    let name = display_value(label, None);
    if name.is_empty() {
        part_name(locale, block)
    } else {
        name
    }
}

/// Every component under `body`, depth first, skipping collapsed bodies.
pub fn outline(body: &Value, path: &[usize], collapsed: &HashSet<String>) -> Vec<Row> {
    let Some(items) = body.as_array() else {
        return Vec::new();
    };
    let mut out = vec![];
    for (i, block) in items.iter().enumerate() {
        let mut next = path.to_vec();
        next.push(i);
        out.push(Row {
            block: block.clone(),
            path: next.clone(),
            siblings: items.len(),
        });
        if is_container(block) && !collapsed.contains(s(block, "id")) {
            out.extend(outline(&block["body"], &next, collapsed));
        }
    }
    out
}

pub fn at<'a>(window: &'a Value, path: &[usize]) -> &'a Value {
    path.iter().fold(window, |parent, &i| &parent["body"][i])
}

pub fn at_mut<'a>(window: &'a mut Value, path: &[usize]) -> &'a mut Value {
    path.iter()
        .fold(window, |parent, &i| &mut parent["body"][i])
}

/// Where a component can move to: the window or another container, not
/// itself, its own parent or anything inside it.
pub fn destinations(
    locale: &str,
    rows: &[Row],
    source: &Row,
) -> Vec<(String, String, String, usize)> {
    let parent = &source.path[..source.path.len() - 1];
    let mut out = vec![];
    if !parent.is_empty() {
        out.push((
            String::new(),
            tr(locale, "WindowDesigner", "Window"),
            "app-window".to_owned(),
            0,
        ));
    }
    for row in rows {
        if !is_container(&row.block) || row.path == parent {
            continue;
        }
        if row.path.len() >= source.path.len() && row.path[..source.path.len()] == source.path[..] {
            continue;
        }
        if row.block["layout"] == "tabs" && source.block["layout"] != "group" {
            continue;
        }
        out.push((
            s(&row.block, "id").to_owned(),
            component_name(locale, &row.block),
            part_for(&row.block).map_or("folder", |p| p.icon).to_owned(),
            row.path.len(),
        ));
    }
    out
}

/// The designer's state while it is open.
#[derive(Debug, Default)]
pub struct Designer {
    pub strand: String,
    pub path: Vec<Step>,
    pub original: Value,
    pub draft: Value,
    pub macro_id: String,
    pub selected: String,
    // The active field may disappear with the inspector before blur fires.
    pending_field: Option<(String, String)>,
    pub error: String,
    pub saving: bool,
    pub collapsed: HashSet<String>,
    /// The component picker, when open: true picks a destination.
    pub picker: Option<bool>,
    pub search: String,
    choice: usize,
    choice_scroll: gpui::ScrollHandle,
    /// The picker's search takes the keyboard on its next render.
    pub focus_search: bool,
    /// BlockIconPopup, when open: the selection's icon and the search.
    pub icon_picker: Option<String>,
    pub icon_search: String,
    /// The outline's keyboard focus, made on its first render.
    pub tree_focus: Option<gpui::FocusHandle>,
    /// The outline's scroll, and the selection it last brought into view.
    pub tree_scroll: gpui::ScrollHandle,
    pub revealed: Option<String>,
    pub preview: Option<PreviewView>,
}

/// The preview's form renderer and its part presses.
pub struct PreviewView {
    pub view: gpui::Entity<FormView>,
    _pick: gpui::Subscription,
}

impl std::fmt::Debug for PreviewView {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("PreviewView")
    }
}

impl Designer {
    pub fn rows(&self) -> Vec<Row> {
        outline(&self.draft["body"], &[], &HashSet::new())
    }

    // Looking up the active component should not clone the entire outline.
    fn component(&self, id: &str) -> Option<Row> {
        fn find(body: &Value, id: &str, path: &mut Vec<usize>) -> Option<Row> {
            let items = body.as_array()?;
            for (i, block) in items.iter().enumerate() {
                path.push(i);
                if block["id"] == id {
                    return Some(Row {
                        block: block.clone(),
                        path: path.clone(),
                        siblings: items.len(),
                    });
                }
                if is_container(block)
                    && let Some(row) = find(&block["body"], id, path)
                {
                    return Some(row);
                }
                path.pop();
            }
            None
        }
        if id.is_empty() {
            return None;
        }
        find(&self.draft["body"], id, &mut vec![])
    }

    pub fn selected_row(&self) -> Option<Row> {
        self.component(&self.selected)
    }

    fn reveal_selection(&mut self) {
        if let Some(row) = self.selected_row() {
            for depth in 1..row.path.len() {
                let parent = at(&self.draft, &row.path[..depth]);
                self.collapsed.remove(s(parent, "id"));
            }
        }
        self.revealed = None;
    }

    fn selection_path(&self) -> Vec<String> {
        self.selected_row().map_or_else(Vec::new, |r| {
            (1..=r.path.len())
                .map(|n| s(at(&self.draft, &r.path[..n]), "id").to_owned())
                .collect()
        })
    }

    fn toggle_picker(&mut self, moving: bool) {
        self.picker = (self.picker != Some(moving)).then_some(moving);
        self.focus_search = self.picker.is_some();
        self.search.clear();
        self.reset_choice();
    }

    fn close_picker(&mut self, window: &mut Window, cx: &mut gpui::App) {
        self.picker = None;
        self.search.clear();
        if let Some(focus) = &self.tree_focus {
            window.focus(focus, cx);
        }
    }

    fn reset_choice(&mut self) {
        self.choice = 0;
        self.choice_scroll.scroll_to_top_of_item(0);
    }

    fn step_choice(&mut self, step: isize, count: usize) {
        self.choice = self
            .choice
            .saturating_add_signed(step)
            .min(count.saturating_sub(1));
        if count > 0 {
            self.choice_scroll.scroll_to_item(self.choice);
        }
    }

    /// The outline's rows: the window, then the shown components.
    pub fn entries(&self) -> Vec<Row> {
        std::iter::once(Row {
            block: self.draft.clone(),
            path: vec![],
            siblings: 1,
        })
        .chain(outline(&self.draft["body"], &[], &self.collapsed))
        .collect()
    }

    fn selected_index(&self, entries: &[Row]) -> Option<usize> {
        entries.iter().position(|r| {
            let id = if r.path.is_empty() {
                ""
            } else {
                s(&r.block, "id")
            };
            id == self.selected
        })
    }

    fn select(&mut self, entries: &[Row], index: usize) {
        if let Some(row) = entries.get(index) {
            self.selected = if row.path.is_empty() {
                String::new()
            } else {
                s(&row.block, "id").to_owned()
            };
        }
    }

    /// `toggle`: folds a container, taking the selection along if it was inside.
    pub fn toggle(&mut self, id: &str) {
        if self.collapsed.remove(id) {
            return;
        }
        self.collapsed.insert(id.to_owned());
        let folded = self.component(id).map(|r| r.path);
        if let (Some(folded), Some(sel)) = (folded, self.selected_row())
            && sel.path.len() > folded.len()
            && sel.path[..folded.len()] == folded[..]
        {
            self.selected = id.to_owned();
        }
    }

    /// The outline's `Keys.onPressed`; false when the key isn't one it takes.
    pub fn key(&mut self, key: &str, control: bool) -> bool {
        let entries = self.entries();
        let Some(index) = self.selected_index(&entries) else {
            return false;
        };
        let row = &entries[index];
        let container = !row.path.is_empty() && is_container(&row.block);
        let id = s(&row.block, "id").to_owned();
        match key {
            "up" | "down" => {
                let step = if key == "up" { -1 } else { 1 };
                if control {
                    self.reposition(step);
                } else if let Some(i) = index.checked_add_signed(step as isize) {
                    self.select(&entries, i);
                }
            }
            "left" => {
                if container && !self.collapsed.contains(&id) {
                    self.toggle(&id);
                } else if row.path.len() > 1 {
                    let parent = at(&self.draft, &row.path[..row.path.len() - 1]);
                    self.selected = s(parent, "id").to_owned();
                } else if !row.path.is_empty() {
                    self.selected.clear();
                }
            }
            "right" => {
                if row.path.is_empty() {
                    self.select(&entries, 1);
                } else if container {
                    if self.collapsed.contains(&id) {
                        self.toggle(&id);
                    } else if row.block["body"].as_array().is_some_and(|b| !b.is_empty()) {
                        self.select(&entries, index + 1);
                    }
                }
            }
            "delete" => self.reposition(0),
            _ => return false,
        }
        true
    }

    /// The selected component, or the window itself.
    pub fn block(&self) -> Value {
        self.selected_row()
            .map_or_else(|| self.draft.clone(), |r| r.block)
    }

    pub fn add_parent_path(&self) -> Vec<usize> {
        match self.selected_row() {
            Some(r) if is_container(&r.block) => r.path,
            Some(r) => r.path[..r.path.len() - 1].to_vec(),
            None => vec![],
        }
    }

    pub fn add_choices(&self) -> Vec<Part> {
        if at(&self.draft, &self.add_parent_path())["layout"] == "tabs" {
            vec![TAB]
        } else {
            PARTS.to_vec()
        }
    }

    pub fn set_field(&mut self, key: &str, value: Value) {
        let path = self.selected_row().map(|r| r.path).unwrap_or_default();
        let target = at_mut(&mut self.draft, &path);
        if target[key] != value {
            target[key] = value;
        }
    }

    fn flush_field(&mut self) {
        if let Some((key, text)) = self.pending_field.take() {
            self.finish_field(&key, &text);
        }
    }

    fn field_owner(key: &str) -> Option<(&str, &str)> {
        key.strip_prefix("field:")?.rsplit_once(':')
    }

    // A blur may arrive after selection changed, or after binding a variable.
    fn finish_field(&mut self, key: &str, text: &str) {
        let Some((id, name)) = Self::field_owner(key) else {
            return;
        };
        let target = if id.is_empty() {
            &mut self.draft
        } else {
            let Some(row) = self.component(id) else {
                return;
            };
            at_mut(&mut self.draft, &row.path)
        };
        let value = &target[name];
        if value.is_string() {
            target[name] = text.into();
        } else if value["kind"] == "Text" || value["kind"] == "Number" {
            if ["width", "height", "columns"].contains(&name) {
                if let Ok(n) = text.trim().parse::<f64>()
                    && n.is_finite()
                {
                    target[name] = json!({"kind": "Number", "value": n});
                }
            } else {
                target[name] = text_value(text);
            }
        }
    }

    /// `add`: a fresh `prefab` after the selection, or inside it when it holds parts.
    pub fn add(&mut self, part: &Part, prefab: Value, locale: &str) {
        let inserting_into = self.selected_row().is_some_and(|r| is_container(&r.block));
        let parent_path = self.add_parent_path();
        let index = match self.selected_row() {
            Some(r) if !inserting_into => r.path[r.path.len() - 1] + 1,
            _ => at(&self.draft, &parent_path)["body"]
                .as_array()
                .map_or(0, Vec::len),
        };
        let parent = at_mut(&mut self.draft, &parent_path);
        if parent["layout"] == "tabs" && part.layout != "group" {
            return;
        }
        let mut child = prefab;
        child["type"] = part.ty.into();
        child["id"] = blockstitch_core::graph::new_id().into();
        for (key, value) in [
            ("layout", part.layout),
            ("display", part.display),
            ("input", part.input),
        ] {
            if !value.is_empty() {
                child[key] = value.into();
            }
        }
        if !part.display.is_empty() || !part.input.is_empty() || child["layout"] == "group" {
            child["label"] = text_value(&tr(locale, "WindowDesigner", part.name));
        }
        let id = s(&child, "id").to_owned();
        if !parent["body"].is_array() {
            parent["body"] = json!([]);
        }
        let body = parent["body"].as_array_mut().unwrap();
        body.insert(index.min(body.len()), child);
        self.selected = id;
        self.reveal_selection();
    }

    /// `reposition`: up (-1), down (1), or out of the window (0).
    pub fn reposition(&mut self, offset: i64) {
        let Some(row) = self.selected_row() else {
            return;
        };
        let index = row.path[row.path.len() - 1] as i64;
        let target = index + offset;
        let body = at_mut(&mut self.draft, &row.path[..row.path.len() - 1])["body"]
            .as_array_mut()
            .unwrap();
        if offset != 0 && (target < 0 || target >= body.len() as i64) {
            return;
        }
        let item = body.remove(index as usize);
        if offset != 0 {
            body.insert(target as usize, item);
            self.revealed = None;
        } else {
            self.selected.clear();
        }
    }

    /// `moveInto`: the selection to the end of container `id` ("" the window).
    pub fn move_into(&mut self, id: &str, locale: &str) {
        let Some(row) = self.selected_row() else {
            return;
        };
        let rows = self.rows();
        if !destinations(locale, &rows, &row).iter().any(|d| d.0 == id) {
            return;
        }
        let item = at_mut(&mut self.draft, &row.path[..row.path.len() - 1])["body"]
            .as_array_mut()
            .unwrap()
            .remove(row.path[row.path.len() - 1]);
        let dest = if id.is_empty() {
            vec![]
        } else {
            match self.component(id) {
                Some(r) => r.path,
                None => return,
            }
        };
        let parent = at_mut(&mut self.draft, &dest);
        if !parent["body"].is_array() {
            parent["body"] = json!([]);
        }
        parent["body"].as_array_mut().unwrap().push(item);
        self.reveal_selection();
    }
}

/// `iconKey`: a standalone icon display keeps its glyph in `data`.
pub fn icon_key(block: &Value) -> &'static str {
    if block["type"] == "WindowDisplay" && block["display"] == "icon" {
        "data"
    } else {
        "icon"
    }
}

/// BlockIconPopup's `shown`: icons whose name holds the search.
pub fn shown_icons(search: &str) -> Vec<&'static str> {
    let q = search.trim().to_lowercase();
    blockstitch_view::icons::Icons::names()
        .into_iter()
        .filter(|n| n.contains(q.as_str()))
        .collect()
}

/// The fields the property column offers for `block`, as `fields` filters them.
pub fn fields(block: &Value) -> Vec<(&'static str, &'static str)> {
    const ALL: [(&str, &str); 12] = [
        ("label", "Label"),
        ("title", "Window title"),
        ("text", "Text"),
        ("window", "Window ID"),
        ("width", "Width"),
        ("height", "Height"),
        ("key", "Component ID"),
        ("columns", "Grid columns"),
        ("data", "Data"),
        ("options", "List options"),
        ("size", "Size"),
        ("icon", "Icon"),
    ];
    let ty = s(block, "type");
    let display = s(block, "display");
    ALL.into_iter()
        .filter(|(key, _)| block.get(*key).is_some())
        .filter(|(key, _)| *key != "columns" || block["layout"] == "grid")
        .filter(|(key, _)| *key != "data" || (display != "heading" && display != "divider"))
        .filter(|(key, _)| {
            *key != "options" || block["input"] == "list" || block["input"] == "table"
        })
        .filter(|(key, _)| {
            *key != "size"
                || [
                    "WindowLayout",
                    "WindowDisplay",
                    "WindowInput",
                    "WindowTextBox",
                    "WindowCheckbox",
                    "WindowChoice",
                    "WindowButton",
                ]
                .contains(&ty)
        })
        .filter(|(key, _)| {
            *key != "icon"
                || framed(block)
                || (ty == "WindowDisplay" && display != "divider" && display != "icon")
                || ["WindowInput", "WindowButton"].contains(&ty)
        })
        .collect()
}

/// The preview's parts, as `previewControls` makes them for MacroFormLayout.
pub fn preview(body: &Value, lists: &Value) -> Vec<FormNode> {
    body.as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| preview_node(item, lists))
        .collect()
}

fn preview_node(item: &Value, lists: &Value) -> Option<FormNode> {
    let label = if item.get("label").is_some_and(|l| !l.is_null()) {
        &item["label"]
    } else {
        &item["text"]
    };
    let mut node = FormNode {
        id: s(item, "id").to_owned(),
        label: display_value(label, None),
        name: s(item, "name").to_owned(),
        size: display_value(&item["size"], Some("")),
        icon: display_value(&item["icon"], Some("")),
        tone: s(item, "tone").to_owned(),
        variant: s(item, "variant").to_owned(),
        style: s(item, "style").to_owned(),
        ..Default::default()
    };
    match s(item, "type") {
        "WindowLayout" => {
            node.kind = s(item, "layout").to_owned();
            node.columns = display_value(&item["columns"], Some("2")).parse().ok();
            node.children = preview(&item["body"], lists);
        }
        "WindowDisplay" => {
            node.kind = s(item, "display").to_owned();
            let sample = match node.kind.as_str() {
                "progress" => json!(68),
                "table" => json!(r#"[["Name","Value"],["Sample",42]]"#),
                "chart" => json!("[3,7,4,8]"),
                "icon" => json!("star"),
                _ => json!(""),
            };
            let value = display_value(&item["data"], Some(""));
            node.value = if value.is_empty() {
                sample
            } else {
                json!(value)
            };
        }
        "WindowNote" => node.kind = "note".into(),
        "WindowButton" => {
            node.kind = "button".into();
            node.close = item["close"] == true;
        }
        "WindowTextBox" => {
            node.kind = "text".into();
            node.value = json!("");
        }
        "WindowCheckbox" => {
            node.kind = "check".into();
            node.value = json!(false);
        }
        "WindowChoice" => {
            node.kind = "choice".into();
            node.options = lists
                .as_array()
                .into_iter()
                .flatten()
                .find(|l| l["name"] == item["list"])
                .and_then(|l| l["items"].as_array())
                .into_iter()
                .flatten()
                .map(|i| plain(&i["value"]))
                .collect();
        }
        "WindowInput" => {
            let input = s(item, "input");
            node.value = if input == "slider" {
                json!(50)
            } else {
                json!("")
            };
            let data = display_value(&item["options"], Some("[]"));
            if input == "list" || input == "table" {
                node.kind = if input == "table" {
                    "table-input"
                } else {
                    "list"
                }
                .into();
                node.data = data;
            } else {
                node.kind = input.to_owned();
                node.options = serde_json::from_str::<Vec<Value>>(&data)
                    .unwrap_or_default()
                    .iter()
                    .filter_map(|v| v.as_str().map(str::to_owned))
                    .collect();
            }
        }
        _ => return None,
    }
    Some(node)
}

/// The first show or form window block in a macro, for captures.
pub fn first_window_block(record: &Value) -> Option<InstructionAt> {
    fn find(blocks: &Value, base: &[Step], strand: &str) -> Option<InstructionAt> {
        for (i, block) in blocks.as_array()?.iter().enumerate() {
            let mut path = base.to_vec();
            path.push(Step {
                index: i,
                slot: None,
            });
            if block["type"] == "ShowWindow" || block["type"] == "OpenFormWindow" {
                return Some(InstructionAt {
                    strand: strand.to_owned(),
                    path,
                    instruction: block.clone(),
                });
            }
            let slots = block["branches"].as_array().map_or(2, Vec::len);
            for slot in 0..slots {
                if let Some(body) = instruction_body(block, slot) {
                    let mut inner = base.to_vec();
                    inner.push(Step {
                        index: i,
                        slot: Some(slot),
                    });
                    if let Some(found) = find(body, &inner, strand) {
                        return Some(found);
                    }
                }
            }
        }
        None
    }
    record["strands"].as_array()?.iter().find_map(|strand| {
        find(
            &strand["instructions"],
            &[],
            strand["id"].as_str().unwrap_or_default(),
        )
    })
}

impl Shell {
    pub(crate) fn open_designer(
        &mut self,
        at: InstructionAt,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.pages.designer.is_some() {
            return;
        }
        let id = at.instruction["id"].as_str().unwrap_or_default().to_owned();
        // The record's own block, not the canvas's shown copy.
        let original = crate::editor::find_instruction(&self.record["strands"], &id)
            .cloned()
            .unwrap_or(at.instruction);
        self.pages.designer = Some(Designer {
            strand: at.strand,
            path: at.path,
            draft: original.clone(),
            original,
            macro_id: self.record["id"].as_str().unwrap_or_default().to_owned(),
            ..Default::default()
        });
        self.push_page(Page::Designer, window, cx);
    }

    pub(crate) fn designer_reply(&mut self, error: Option<String>, cx: &mut Context<Self>) {
        let Some(d) = self.pages.designer.as_mut() else {
            return;
        };
        d.saving = false;
        match error {
            Some(error) => d.error = error,
            None => {
                self.pages.designer = None;
                self.close_page(&Page::Designer, cx);
            }
        }
    }

    /// `save`: Apply, unless the block changed under the designer.
    fn designer_save(&mut self, cx: &mut Context<Self>) {
        let locale = self.locale().to_owned();
        let busy = crate::header::recording_busy(&self.state_json);
        let record_id = self.record["id"].as_str().unwrap_or_default().to_owned();
        let Some(d) = self.pages.designer.as_mut() else {
            return;
        };
        if d.saving {
            return;
        }
        if record_id != d.macro_id
            || busy
            || instruction_at(&self.record, &d.strand, &d.path) != Some(&d.original)
        {
            d.error = tr(
                &locale,
                "WindowDesigner",
                "The window block changed. Reopen it to continue editing.",
            );
            return;
        }
        d.flush_field();
        if d.draft == d.original {
            self.pages.designer = None;
            self.close_page(&Page::Designer, cx);
            return;
        }
        d.saving = true;
        let args = json!({"strandId": d.strand, "path": d.path, "instruction": d.draft});
        self.page_call("edit_instruction", args, Wait::Designer, cx);
    }

    fn designer_prefab(&self, ty: &str, cx: &gpui::App) -> Value {
        self.editor
            .as_ref()
            .and_then(|e| e.read(cx).palette.read(cx).config.prefabs.get(ty).cloned())
            .unwrap_or_else(|| json!({"type": ty, "body": []}))
    }

    fn designer_pick(&mut self, index: usize, window: &mut Window, cx: &mut Context<Self>) {
        let locale = self.locale().to_owned();
        let Some(moving) = self.pages.designer.as_ref().and_then(|d| d.picker) else {
            return;
        };
        if moving {
            let choices = self.designer_move_choices(&locale);
            let Some(choice) = choices.get(index) else {
                return;
            };
            self.pages
                .designer
                .as_mut()
                .unwrap()
                .move_into(&choice.0, &locale);
        } else {
            let choices = self.designer_add_choices(&locale);
            let Some(part) = choices.get(index) else {
                return;
            };
            let prefab = self.designer_prefab(part.ty, cx);
            self.pages
                .designer
                .as_mut()
                .unwrap()
                .add(part, prefab, &locale);
        }
        self.pages
            .designer
            .as_mut()
            .unwrap()
            .close_picker(window, cx);
    }

    fn designer_move_choices(&self, locale: &str) -> Vec<(String, String, String, usize)> {
        let Some(d) = &self.pages.designer else {
            return vec![];
        };
        let Some(row) = d.selected_row() else {
            return vec![];
        };
        let q = d.search.trim().to_lowercase();
        destinations(locale, &d.rows(), &row)
            .into_iter()
            .filter(|c| c.1.to_lowercase().contains(&q))
            .collect()
    }

    fn designer_add_choices(&self, locale: &str) -> Vec<Part> {
        let Some(d) = &self.pages.designer else {
            return vec![];
        };
        let q = d.search.trim().to_lowercase();
        d.add_choices()
            .into_iter()
            .filter(|p| {
                tr(locale, "WindowDesigner", p.name)
                    .to_lowercase()
                    .contains(&q)
            })
            .collect()
    }

    /// Component actions from the outline or its overflow button.
    fn designer_actions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let locale = self.locale().to_owned();
        let Some(d) = self.pages.designer.as_mut() else {
            return;
        };
        let Some(row) = d.selected_row() else { return };
        d.picker = None;
        let can_move = !destinations(&locale, &d.rows(), &row).is_empty();
        let index = row.path[row.path.len() - 1];
        let item = |icon: &str, text: &str, enabled: bool, danger: bool| MenuItem {
            text: tr(&locale, "WindowDesignerOutline", text),
            icon_name: icon.into(),
            enabled,
            danger,
            ..Default::default()
        };
        let rows = vec![
            (
                "designer:up".to_owned(),
                item("chevron-up", "Move up", index > 0, false),
            ),
            (
                "designer:down".to_owned(),
                item("chevron-down", "Move down", index + 1 < row.siblings, false),
            ),
            (
                "designer:move".to_owned(),
                item("folder-tree", "Move to another container", can_move, false),
            ),
            (String::new(), MenuItem::separator()),
            (
                "designer:remove".to_owned(),
                item("trash", "Remove", true, true),
            ),
        ];
        self.open_menu(
            window.mouse_position(),
            rows,
            blockstitch_view::popups::MENU_WIDTH,
            window,
            cx,
        );
    }

    /// A row of the actions menu.
    pub(crate) fn designer_action(&mut self, action: &str, cx: &mut Context<Self>) {
        if let Some(d) = self.pages.designer.as_mut() {
            match action {
                "up" => d.reposition(-1),
                "down" => d.reposition(1),
                "move" => d.toggle_picker(true),
                "remove" => d.reposition(0),
                _ => {}
            }
        }
        cx.notify();
    }

    pub(crate) fn designer_control(
        &mut self,
        id: u64,
        key: &str,
        event: &ControlEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let variables = self.designer_variables();
        let lists = self.designer_lists();
        match (key, event) {
            ("cancel", ControlEvent::Clicked) => {
                self.pages.designer = None;
                self.close_page(&Page::Designer, cx);
                return;
            }
            ("apply", ControlEvent::Clicked) => return self.designer_save(cx),
            ("more", ControlEvent::Clicked) => return self.designer_actions(window, cx),
            ("search", ControlEvent::Edited(text)) => {
                if let Some(d) = self.pages.designer.as_mut() {
                    d.search = text.clone();
                    d.reset_choice();
                }
                return;
            }
            ("search", ControlEvent::Accepted) => {
                if let Some(d) = self.pages.designer.as_ref() {
                    self.designer_pick(d.choice, window, cx);
                }
                return;
            }
            _ => {}
        }
        let Some(d) = self.pages.designer.as_mut() else {
            return;
        };
        match (key, event) {
            ("add" | "move", ControlEvent::Clicked) => d.toggle_picker(key == "move"),
            ("close", ControlEvent::Toggled(on)) => d.set_field("close", (*on).into()),
            ("pick_icon", ControlEvent::Clicked) => {
                let block = d.block();
                d.picker = None;
                d.icon_picker = Some(display_value(&block[icon_key(&block)], Some("")));
                d.icon_search.clear();
                d.focus_search = true;
            }
            ("icon_search", ControlEvent::Edited(text)) => d.icon_search = text.clone(),
            ("variable", ControlEvent::Selected(i)) => {
                if let Some(v) = variables.get(*i) {
                    d.set_field("name", v.clone().into());
                }
            }
            ("list", ControlEvent::Selected(i)) => {
                if let Some(v) = lists.get(*i) {
                    d.set_field("list", v.clone().into());
                }
            }
            ("look", ControlEvent::Selected(i)) => d.set_field(
                "variant",
                ["", "primary", "quiet", "danger"][(*i).min(3)].into(),
            ),
            ("tone", ControlEvent::Selected(i)) => d.set_field(
                "tone",
                ["", "muted", "accent", "success", "warning", "danger"][(*i).min(5)].into(),
            ),
            ("frame", ControlEvent::Selected(i)) => {
                d.set_field("style", ["", "card", "panel"][(*i).min(2)].into())
            }
            (_, ControlEvent::Edited(text)) if key.starts_with("field:") => {
                if d.pending_field.as_ref().is_some_and(|(old, _)| old != key) {
                    d.flush_field();
                }
                d.pending_field = Some((key.to_owned(), text.clone()));
            }
            (_, ControlEvent::EditingFinished | ControlEvent::Accepted)
                if key.starts_with("field:") =>
            {
                if d.pending_field.as_ref().is_some_and(|(old, _)| old == key) {
                    d.flush_field();
                }
            }
            (_, ControlEvent::Selected(i)) if key.starts_with("bind:") => {
                let name = key.rsplit(':').next().unwrap_or_default();
                if let Some(v) = variables.get(*i) {
                    d.set_field(name, json!({"kind": "Var", "name": v}));
                }
                let key = format!("{id}:{key}");
                if let Some(c) = self.pages.stack.iter_mut().find(|o| o.id == id) {
                    c.controls.reset(&key);
                }
            }
            (_, ControlEvent::Clicked) if key.starts_with("fixed:") => {
                let name = key.rsplit(':').next().unwrap_or_default().to_owned();
                d.set_field(&name, text_value(""));
            }
            _ => {}
        }
    }

    fn designer_variables(&self) -> Vec<String> {
        // The record lists variables as names or as {name, value}.
        self.record["variables"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str().or(v["name"].as_str()).map(str::to_owned))
            .collect()
    }

    fn designer_lists(&self) -> Vec<String> {
        self.record["lists"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|v| v["name"].as_str().map(str::to_owned))
            .collect()
    }

    pub(crate) fn designer_body(
        &mut self,
        ui: &mut Ui,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(d) = self.pages.designer.as_mut() else {
            return div().into_any_element();
        };
        if d.pending_field
            .as_ref()
            .and_then(|(key, _)| Designer::field_owner(key))
            .is_some_and(|(owner, _)| owner != d.selected)
        {
            d.flush_field();
        }
        let error = d.error.clone();
        let saving = d.saving;
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |s: &str| tr(&locale, "WindowDesigner", s);
        let footer = 12.0 + 38.0 + if error.is_empty() { 0.0 } else { 18.0 + 12.0 };
        let row_h = (ui.height - footer).max(0.0);
        let outline = self.designer_outline(ui, row_h, window, cx);
        // Outline 250 and properties 225, 14 apart: the preview takes the rest.
        let preview_w = (ui.width - 250.0 - 225.0 - 28.0).max(180.0);
        let preview = self.designer_preview(preview_w, row_h, cx);
        let inspector = self.designer_inspector(ui, window, cx);
        let mut cancel = button(t("Cancel"), "");
        cancel.enabled = !saving;
        let mut apply = button(t("Apply"), "");
        apply.primary = true;
        apply.enabled = !saving;
        let mut column = div()
            .size_full()
            .flex()
            .flex_col()
            .gap(px(12.0))
            .line_height(relative(1.25))
            .text_color(kit.c("text"))
            .child(
                div()
                    .h(px(row_h as f32))
                    .flex()
                    .gap(px(14.0))
                    .child(outline)
                    .child(preview)
                    .child(inspector),
            );
        if !error.is_empty() {
            column = column.child(
                div()
                    .text_size(px(13.0))
                    .text_color(kit.c("danger"))
                    .child(error),
            );
        }
        let column = column.child(
            div()
                .flex()
                .gap(px(8.0))
                .child(div().flex_1())
                .child(ui.control("cancel", Control::Button(cancel), (None, None), window, cx))
                .child(ui.control("apply", Control::Button(apply), (None, None), window, cx)),
        );
        let icons = self.designer_icons(ui, window, cx);
        div()
            .relative()
            .size_full()
            .child(column)
            .children(icons)
            .into_any_element()
    }

    fn designer_outline(
        &mut self,
        ui: &mut Ui,
        height: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let to = |s: &str| tr(&locale, "WindowDesignerOutline", s);
        let focus = {
            let d = self.pages.designer.as_mut().unwrap();
            d.tree_focus
                .get_or_insert_with(|| {
                    let focus = cx.focus_handle();
                    let tree = focus.clone();
                    window.defer(cx, move |window, cx| window.focus(&tree, cx));
                    focus
                })
                .clone()
        };
        let d = self.pages.designer.as_ref().unwrap();
        let selected = d.selected_row();
        let block = d.block();
        let add_parent = at(&d.draft, &d.add_parent_path()).clone();
        let target = match &selected {
            None => to("Inside Window"),
            Some(r) if is_container(&r.block) => {
                to("Inside %1").replace("%1", &component_name(&locale, &block))
            }
            Some(_) => to("After %1").replace("%1", &component_name(&locale, &block)),
        };
        let can_move = selected
            .as_ref()
            .is_some_and(|r| !destinations(&locale, &d.rows(), r).is_empty());
        let entries = d.entries();
        let (collapsed, selected_id, picker) = (d.collapsed.clone(), d.selected.clone(), d.picker);
        let width = 250.0;

        let small = |icon: &str, enabled: bool| {
            let mut b = button("", icon);
            b.flat = true;
            b.enabled = enabled;
            Control::Button(b)
        };
        let move_button = ui.control(
            "move",
            small("folder-tree", can_move),
            (Some(28.0), Some(28.0)),
            window,
            cx,
        );
        let more = ui.control(
            "more",
            small("ellipsis", selected.is_some()),
            (Some(28.0), Some(28.0)),
            window,
            cx,
        );
        ui.tip("move", to("Move to another container"), cx);
        ui.tip("more", to("Component actions"), cx);
        let add_text = if add_parent["layout"] == "tabs" {
            to("Add tab")
        } else {
            to("Add component")
        };
        let add = ui.control(
            "add",
            Control::Button(button(add_text, "plus")),
            (Some(width), Some(32.0)),
            window,
            cx,
        );

        let mut tree = div().flex().flex_col();
        for (i, row) in entries.iter().enumerate() {
            let window_row = row.path.is_empty();
            let id = if window_row {
                String::new()
            } else {
                s(&row.block, "id").to_owned()
            };
            let lit = id == selected_id;
            let container = !window_row && is_container(&row.block);
            let text = if window_row {
                to("Window")
            } else {
                component_name(&locale, &row.block)
            };
            let icon = if window_row {
                "app-window"
            } else {
                part_for(&row.block).map_or("square", |p| p.icon)
            };
            let bound = ["label", "text", "data"]
                .iter()
                .any(|k| row.block[*k]["kind"] == "Var")
                || row.block["name"].as_str().is_some_and(|n| !n.is_empty());
            let indent = 4.0 + 13.0 * (row.path.len().saturating_sub(1)).min(7) as f32;
            let (pick, toggle) = (id.clone(), id.clone());
            let disclosure = div()
                .w(px(18.0))
                .h_full()
                .flex()
                .items_center()
                .justify_center()
                .when(container, |d| {
                    d.child(frame::icon(
                        &kit,
                        if collapsed.contains(&id) {
                            "chevron-right"
                        } else {
                            "chevron-down"
                        },
                        14.0,
                        "text",
                    ))
                    .cursor(CursorStyle::PointingHand)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |shell, _, _, cx| {
                            cx.stop_propagation();
                            if let Some(d) = shell.pages.designer.as_mut() {
                                d.toggle(&toggle);
                            }
                            cx.notify();
                        }),
                    )
                });
            tree = tree.child(
                div()
                    .id(("designer-row", i))
                    .h(px(29.0))
                    .pl(px(indent))
                    .pr(px(6.0))
                    .flex()
                    .items_center()
                    .gap(px(5.0))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(if lit {
                        kit.c("accent")
                    } else {
                        gpui::transparent_black()
                    })
                    .when(lit, |d| d.bg(kit.c("selection")))
                    .when(!lit, |d| d.hover(|s| s.bg(kit.c("hover"))))
                    .child(disclosure)
                    .child(frame::icon(
                        &kit,
                        icon,
                        14.0,
                        if lit { "accent" } else { "textDim" },
                    ))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .text_size(px(13.0))
                            .when(lit || window_row, |d| d.font_weight(FontWeight::SEMIBOLD))
                            .child(text),
                    )
                    .when(bound, |d| {
                        d.child(frame::icon(&kit, "variable", 12.0, "textDim"))
                    })
                    .on_click(cx.listener(move |shell, _, window, cx| {
                        if let Some(d) = shell.pages.designer.as_mut() {
                            d.selected = pick.clone();
                            d.picker = None;
                            if let Some(focus) = &d.tree_focus {
                                window.focus(focus, cx);
                            }
                        }
                        cx.notify();
                    }))
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener({
                            let id = id.clone();
                            move |shell, _, window, cx| {
                                if id.is_empty() {
                                    return;
                                }
                                if let Some(d) = shell.pages.designer.as_mut() {
                                    d.selected = id.clone();
                                }
                                shell.designer_actions(window, cx);
                            }
                        }),
                    ),
            );
        }
        let header_h = 28.0 + 8.0 + 32.0 + 8.0 + 15.0 + 8.0;
        // A new selection (keys, a canvas reveal) scrolls into view, as
        // positionSelection does.
        let tree_scroll = {
            let d = self.pages.designer.as_mut().unwrap();
            if d.revealed.as_deref() != Some(d.selected.as_str()) {
                let index = entries.iter().position(|r| {
                    let id = if r.path.is_empty() {
                        ""
                    } else {
                        s(&r.block, "id")
                    };
                    id == d.selected
                });
                if let Some(i) = index {
                    let view = (height - header_h - 8.0).max(0.0);
                    let offset = scroll_into_view(
                        -f64::from(f32::from(d.tree_scroll.offset().y)),
                        view,
                        3.0 + 29.0 * i as f64,
                        29.0,
                    );
                    d.tree_scroll
                        .set_offset(gpui::point(px(0.0), px(-offset as f32)));
                }
                d.revealed = Some(d.selected.clone());
            }
            d.tree_scroll.clone()
        };
        let mut column = div()
            .relative()
            .w(px(width as f32))
            .flex_none()
            .flex()
            .flex_col()
            .gap(px(8.0))
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(px(4.0))
                    .child(
                        div()
                            .flex_1()
                            .text_size(px(14.0))
                            .font_weight(FontWeight::BOLD)
                            .child(to("Components")),
                    )
                    .child(move_button)
                    .child(more),
            )
            .child(add)
            .child(
                div()
                    .truncate()
                    .text_size(px(12.0))
                    .text_color(kit.c("textDim"))
                    .child(target),
            )
            .child(
                div()
                    .id("designer-tree")
                    .track_focus(&focus)
                    .on_key_down(cx.listener(|shell, ev: &gpui::KeyDownEvent, window, cx| {
                        let key = ev.keystroke.key.as_str();
                        let control = ev.keystroke.modifiers.control;
                        if key == "menu" {
                            cx.stop_propagation();
                            return shell.designer_actions(window, cx);
                        }
                        if let Some(d) = shell.pages.designer.as_mut()
                            && d.key(key, control)
                        {
                            cx.stop_propagation();
                            cx.notify();
                        }
                    }))
                    .h(px((height - header_h).max(0.0) as f32))
                    .p(px(3.0))
                    .rounded(px(6.0))
                    .border_1()
                    .border_color(kit.c("borderSoft"))
                    .bg(kit.c("field"))
                    .overflow_y_scroll()
                    .track_scroll(&tree_scroll)
                    .child(tree),
            );
        if let Some(moving) = picker {
            column = column.child(self.designer_picker(ui, moving, height, window, cx));
        }
        column.into_any_element()
    }

    /// The component picker under the Add button: a search and the choices.
    fn designer_picker(
        &mut self,
        ui: &mut Ui,
        moving: bool,
        height: f64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let to = |s: &str| tr(&locale, "WindowDesignerOutline", s);
        let d = self.pages.designer.as_ref().unwrap();
        let block = d.block();
        let label = if moving {
            to("Move %1 into").replace("%1", &component_name(&locale, &block))
        } else {
            match d.selected_row() {
                None => to("Inside Window"),
                Some(r) if is_container(&r.block) => {
                    to("Inside %1").replace("%1", &component_name(&locale, &block))
                }
                Some(_) => to("After %1").replace("%1", &component_name(&locale, &block)),
            }
        };
        let search = d.search.clone();
        let choice = d.choice;
        let scroll = d.choice_scroll.clone();
        let rows: Vec<(String, String, Option<String>, usize)> = if moving {
            self.designer_move_choices(&locale)
                .into_iter()
                .map(|c| (c.1, c.2, None, c.3))
                .collect()
        } else {
            self.designer_add_choices(&locale)
                .into_iter()
                .map(|p| {
                    (
                        tr(&locale, "WindowDesigner", p.name),
                        p.icon.to_owned(),
                        Some(tr(&locale, "WindowDesigner", p.group)),
                        0,
                    )
                })
                .collect()
        };
        let placeholder = to(if moving {
            "Find a destination\u{2026}"
        } else {
            "Find a component\u{2026}"
        });
        let field = ui.control(
            "search",
            Control::Field(field(search, placeholder)),
            (Some(290.0), None),
            window,
            cx,
        );
        if let Some(d) = self.pages.designer.as_mut()
            && std::mem::take(&mut d.focus_search)
        {
            ui.controls.focus(&format!("{}:search", ui.id), window, cx);
        }
        let count = rows.len();
        let mut list = div()
            .id("designer-choices")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(px(2.0))
            .overflow_y_scroll()
            .track_scroll(&scroll);
        let mut last_group = None;
        for (i, (name, icon, group, depth)) in rows.iter().enumerate() {
            // Keep a single scroll target per choice, including its group heading.
            let mut row = div().flex_none().flex().flex_col().gap(px(2.0));
            if group.is_some() && *group != last_group {
                row = row.child(
                    div()
                        .pl(px(6.0))
                        .text_size(px(12.0))
                        .text_color(kit.c("textDim"))
                        .child(group.clone().unwrap_or_default()),
                );
                last_group = group.clone();
            }
            list = list.child(
                row.child(
                    div()
                        .id(("designer-choice", i))
                        .h(px(30.0))
                        .pl(px(7.0 + 12.0 * (*depth).min(5) as f32))
                        .flex()
                        .items_center()
                        .gap(px(7.0))
                        .rounded(px(6.0))
                        .when(i == choice, |d| d.bg(kit.c("selection")))
                        .hover(|s| s.bg(kit.c("selection")))
                        .child(frame::icon(&kit, icon, 14.0, "textDim"))
                        .child(div().text_size(px(13.0)).truncate().child(name.clone()))
                        .on_click(cx.listener(move |shell, _, window, cx| {
                            shell.designer_pick(i, window, cx);
                            cx.notify();
                        })),
                ),
            );
        }
        if rows.is_empty() {
            list = list.child(
                div()
                    .pt(px(20.0))
                    .flex()
                    .justify_center()
                    .text_size(px(12.0))
                    .text_color(kit.c("textDim"))
                    .child(to("No matches")),
            );
        }
        let h = 130f64.max(370f64.min(height - 76.0));
        // Over the preview, as Qt's popup is.
        let popup = div()
            .absolute()
            .top(px(76.0))
            .left_0()
            .w(px(310.0))
            .h(px(h as f32))
            .p(px(10.0))
            .flex()
            .flex_col()
            .gap(px(6.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(kit.c("border"))
            .bg(kit.c("panelRaised"))
            .occlude()
            .capture_key_down(
                cx.listener(move |shell, event: &gpui::KeyDownEvent, window, cx| {
                    let Some(d) = shell.pages.designer.as_mut() else {
                        return;
                    };
                    match event.keystroke.key.as_str() {
                        "up" => d.step_choice(-1, count),
                        "down" => d.step_choice(1, count),
                        "escape" => d.close_picker(window, cx),
                        _ => return,
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(field)
            .child(
                div()
                    .truncate()
                    .text_size(px(12.0))
                    .text_color(kit.c("textDim"))
                    .child(label),
            )
            .child(list);
        gpui::deferred(popup).with_priority(2).into_any_element()
    }

    /// The preview: the real form renderer in preview mode, under the title.
    fn designer_preview(&mut self, width: f64, height: f64, cx: &mut Context<Self>) -> AnyElement {
        let kit = self.kit.clone();
        let d = self.pages.designer.as_ref().unwrap();
        let nodes = preview(&d.draft["body"], &self.record["lists"]);
        let title = display_value(&d.draft["title"], None);
        let selection = d.selection_path();
        // 14 px padding, the 1 px border and MacroFormLayout's 3 px margins.
        let inner = (width - 2.0 * 15.0 - 6.0).max(0.0);
        let base = (height - 2.0 * 15.0).max(0.0);
        let view = match d.preview.as_ref() {
            Some(p) => p.view.clone(),
            None => {
                let mut request = crate::prompt_form::Request {
                    live: true,
                    preview: true,
                    inline_buttons: true,
                    ..Default::default()
                };
                request.kind = "window".into();
                let form = crate::prompt_form::Form::new(request);
                let kit = self.kit.clone();
                let view = cx.new(|_| FormView::new(form, kit));
                let pick = cx.subscribe(&view, |shell, _, PreviewPick(id), cx| {
                    if let Some(d) = shell.pages.designer.as_mut() {
                        d.selected = id.clone();
                        d.reveal_selection();
                        d.picker = None;
                    }
                    cx.notify();
                });
                let d = self.pages.designer.as_mut().unwrap();
                d.preview = Some(PreviewView {
                    view: view.clone(),
                    _pick: pick,
                });
                view
            }
        };
        view.update(cx, |v, cx| {
            let size = Some((inner, base));
            if v.preview_size != size
                || v.form.request.controls != nodes
                || v.selection != selection
            {
                v.preview_size = size;
                v.set_preview(nodes, selection);
                cx.notify();
            }
        });
        div()
            .id("designer-preview")
            .w(px(width as f32))
            .flex_none()
            .h(px(height as f32))
            .p(px(14.0))
            .rounded(px(6.0))
            .border_1()
            .border_color(kit.c("borderSoft"))
            .bg(kit.c("panel"))
            .overflow_y_scroll()
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(px(10.0))
                    .child(
                        div()
                            .text_size(px(13.0))
                            .font_weight(FontWeight::BOLD)
                            .child(title),
                    )
                    .child(div().px(px(3.0)).child(view)),
            )
            .into_any_element()
    }

    /// BlockIconPopup over the designer: a search and a grid of Lucide icons.
    fn designer_icons(
        &mut self,
        ui: &mut Ui,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let d = self.pages.designer.as_ref()?;
        let current = d.icon_picker.clone()?;
        let search = d.icon_search.clone();
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let (w, h) = (520f64.min(ui.width), 520f64.min(ui.height));
        let inner = w - 24.0;
        let field = ui.control(
            "icon_search",
            Control::Field(field(
                search.clone(),
                tr(&locale, "BlockIconPopup", "Search icons"),
            )),
            (Some(inner), None),
            window,
            cx,
        );
        if let Some(d) = self.pages.designer.as_mut()
            && std::mem::take(&mut d.focus_search)
        {
            ui.controls
                .focus(&format!("{}:icon_search", ui.id), window, cx);
        }
        let shown = shown_icons(&search);
        let cols = (inner / 52.0).floor().max(1.0) as usize;
        let cell = (inner / cols as f64).floor();
        let rows = shown.len().div_ceil(cols);
        let empty = shown.is_empty();
        let grid = uniform_list(
            "designer-icons",
            rows,
            cx.processor(move |_, range: std::ops::Range<usize>, _, cx| {
                range
                    .map(|row| {
                        let mut line = div().h(px(52.0)).flex();
                        for name in shown.iter().skip(row * cols).take(cols) {
                            let on = current == *name;
                            let pick = (*name).to_owned();
                            let tip_kit = kit.clone();
                            let label = gpui::SharedString::from(*name);
                            line = line.child(
                                div()
                                    .id(gpui::SharedString::from(format!("icon-{name}")))
                                    .aria_label(label.clone())
                                    .tooltip(move |_, cx| {
                                        cx.new(|_| crate::widgets::TextTip {
                                            kit: tip_kit.clone(),
                                            text: label.clone(),
                                        })
                                        .into()
                                    })
                                    .w(px(cell as f32))
                                    .h(px(52.0))
                                    .p(px(3.0))
                                    .cursor(CursorStyle::PointingHand)
                                    .on_click(cx.listener(move |shell, _, _, cx| {
                                        shell.designer_set_icon(&pick, cx)
                                    }))
                                    .child(
                                        div()
                                            .size_full()
                                            .flex()
                                            .items_center()
                                            .justify_center()
                                            .rounded(px(6.0))
                                            .bg(kit.c("field"))
                                            .hover(|s| s.bg(kit.c("hover")))
                                            .when(on, |d| {
                                                d.border_2().border_color(kit.c("accent"))
                                            })
                                            .when(!on, |d| {
                                                d.border_1().border_color(kit.c("border"))
                                            })
                                            .child(frame::icon(&kit, name, 22.0, "text")),
                                    ),
                            );
                        }
                        line
                    })
                    .collect()
            }),
        )
        .w(px(inner as f32))
        .flex_1()
        .min_h_0();
        let kit = self.kit.clone();
        let panel = div()
            .id("designer-icon-popup")
            .w(px(w as f32))
            .h(px(h as f32))
            .p(px(12.0))
            .flex()
            .flex_col()
            .gap(px(10.0))
            .rounded(px(8.0))
            .border_1()
            .border_color(kit.c("border"))
            .bg(kit.c("block"))
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_key_down(cx.listener(|shell, ev: &gpui::KeyDownEvent, _, cx| {
                if ev.keystroke.key == "escape" {
                    cx.stop_propagation();
                    if let Some(d) = shell.pages.designer.as_mut() {
                        d.icon_picker = None;
                    }
                    cx.notify();
                }
            }))
            .child(field)
            .child(grid)
            .when(empty, |d| {
                d.child(
                    div()
                        .flex()
                        .justify_center()
                        .text_size(px(13.0))
                        .text_color(kit.c("textDim"))
                        .child(tr(&locale, "BlockIconPopup", "No icons match")),
                )
            });
        Some(
            div()
                .id("designer-icon-backdrop")
                .absolute()
                .inset_0()
                // The modal popup's dimmer, the dialogs' #a3101113.
                .bg(gpui::rgba(0x101113a3))
                .flex()
                .items_center()
                .justify_center()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|shell, _, _, cx| {
                        cx.stop_propagation();
                        if let Some(d) = shell.pages.designer.as_mut() {
                            d.icon_picker = None;
                        }
                        cx.notify();
                    }),
                )
                .child(panel)
                .into_any_element(),
        )
    }

    /// A picked icon goes into the selection's icon field, then the popup closes.
    fn designer_set_icon(&mut self, name: &str, cx: &mut Context<Self>) {
        if let Some(d) = self.pages.designer.as_mut() {
            let block = d.block();
            let key = icon_key(&block);
            if display_value(&block[key], Some("")) != name {
                d.set_field(key, text_value(name));
            }
            d.icon_picker = None;
        }
        cx.notify();
    }

    fn designer_inspector(
        &mut self,
        ui: &mut Ui,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let kit = self.kit.clone();
        let locale = self.locale().to_owned();
        let t = |s: &str| tr(&locale, "WindowDesigner", s);
        let variables = self.designer_variables();
        let lists = self.designer_lists();
        let d = self.pages.designer.as_ref().unwrap();
        let selected = d.selected_row().is_some();
        let block = d.block();
        let sel = d.selected.clone();
        let width = 225.0;
        let label = |text: String| div().w_full().text_size(px(13.0)).child(text);
        let dim = |text: String| {
            div()
                .w_full()
                .text_size(px(13.0))
                .text_color(kit.c("textDim"))
                .child(text)
        };
        let mut column = div().flex().flex_col().gap(px(8.0)).child(
            label(if selected {
                part_name(&locale, &block)
            } else {
                t("Window")
            })
            .font_weight(FontWeight::BOLD),
        );
        for (key, name) in fields(&block) {
            let current = &block[key];
            let literal =
                current.is_string() || current["kind"] == "Text" || current["kind"] == "Number";
            let mut editor = div().flex().flex_col().gap(px(4.0)).child(label(t(name)));
            if literal {
                let text = display_value(current, Some(""));
                editor = editor.child(ui.control(
                    &format!("field:{sel}:{key}"),
                    Control::Field(field(text, "")),
                    (Some(width), None),
                    window,
                    cx,
                ));
            } else {
                editor = editor.child(dim(if current["kind"] == "Var" {
                    s(current, "name").to_owned()
                } else {
                    t("Expression from blocks")
                }));
            }
            if ["label", "text", "data", "options"].contains(&key)
                && (literal || current["kind"] == "Var")
                && !variables.is_empty()
            {
                // Qt's displayText, drawn dim as a placeholder since nothing is picked.
                let control = ui.control(
                    &format!("bind:{sel}:{key}"),
                    combo(variables.clone(), usize::MAX, true),
                    (Some(width), None),
                    window,
                    cx,
                );
                editor = editor.child(
                    div().relative().child(control).child(
                        div()
                            .absolute()
                            .left(px(10.0))
                            .top_0()
                            .bottom_0()
                            .w(px((width - 42.0) as f32))
                            .flex()
                            .items_center()
                            .text_size(px(13.0))
                            .text_color(kit.c("textDim"))
                            .truncate()
                            .child(t("Bind to variable\u{2026}")),
                    ),
                );
            }
            if current["kind"] == "Var" {
                editor = editor.child(ui.control(
                    &format!("fixed:{sel}:{key}"),
                    Control::Button(button(t("Use a fixed value"), "")),
                    (None, None),
                    window,
                    cx,
                ));
            }
            column = column.child(editor);
        }
        let pick = |ui: &mut Ui,
                    key: &str,
                    title: &str,
                    model: Vec<String>,
                    current: Option<usize>,
                    window: &mut Window,
                    cx: &mut Context<Self>| {
            let control = ui.control(
                key,
                combo(model, current.unwrap_or(usize::MAX), true),
                (Some(width), None),
                window,
                cx,
            );
            div()
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(label(t(title)))
                .child(control)
        };
        if selected && block["name"].is_string() {
            // A name the macro doesn't have yet still shows, rather than a blank box.
            let name = s(&block, "name").to_owned();
            let mut model = variables.clone();
            if !name.is_empty() && !model.contains(&name) {
                model.push(name.clone());
            }
            let current = model.iter().position(|v| *v == name);
            column = column.child(pick(ui, "variable", "Variable", model, current, window, cx));
        }
        let ty = s(&block, "type").to_owned();
        if ty == "WindowChoice" {
            let current = lists.iter().position(|v| v == s(&block, "list"));
            column = column.child(pick(ui, "list", "List", lists.clone(), current, window, cx));
        }
        if ty == "WindowButton" {
            let model = ["auto", "primary", "quiet", "danger"]
                .map(|s| t(s))
                .to_vec();
            let current = ["", "primary", "quiet", "danger"]
                .iter()
                .position(|v| *v == s(&block, "variant"));
            column = column.child(pick(ui, "look", "Look", model, current, window, cx));
        }
        if ty == "WindowDisplay"
            && ["heading", "subheading", "body", "caption", "icon"].contains(&s(&block, "display"))
        {
            let model = ["default", "muted", "accent", "success", "warning", "danger"]
                .map(|s| t(s))
                .to_vec();
            let current = ["", "muted", "accent", "success", "warning", "danger"]
                .iter()
                .position(|v| *v == s(&block, "tone"));
            column = column.child(pick(ui, "tone", "Tone", model, current, window, cx));
        }
        if framed(&block) {
            let model = ["plain", "card", "panel"].map(|s| t(s)).to_vec();
            let current = ["", "card", "panel"]
                .iter()
                .position(|v| *v == s(&block, "style"));
            column = column.child(pick(ui, "frame", "Frame", model, current, window, cx));
        }
        if ["WindowButton", "WindowDisplay", "WindowInput"].contains(&ty.as_str()) {
            column = column.child(ui.control(
                "pick_icon",
                Control::Button(button(t("Pick icon\u{2026}"), "")),
                (Some(width), None),
                window,
                cx,
            ));
        }
        if ty == "WindowButton" {
            column = column.child(ui.control(
                "close",
                check(t("Close window on click"), block["close"] == true),
                (None, None),
                window,
                cx,
            ));
        }
        if ty == "WindowButton" || ty == "WindowOnChange" {
            let n = block["body"].as_array().map_or(0, Vec::len) as u64;
            column = column.child(dim(crate::pages::count_text(
                t("%n action block(s). Edit actions on the block canvas."),
                n,
            )));
        }
        div()
            .id("designer-inspector")
            .w(px(width as f32))
            .flex_none()
            .overflow_y_scroll()
            .child(column)
            .into_any_element()
    }
}

/// The scroll offset that shows a row at `top`, `h` tall, in a view `view`
/// tall now scrolled to `offset`; unchanged when it already shows.
pub fn scroll_into_view(offset: f64, view: f64, top: f64, h: f64) -> f64 {
    if top < offset {
        top
    } else if top + h > offset + view {
        (top + h - view).max(0.0)
    } else {
        offset
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    impl Designer {
        fn at_ids(&self) -> Vec<String> {
            self.rows()
                .iter()
                .map(|r| s(&r.block, "id").to_owned())
                .collect()
        }
    }

    fn sample() -> Value {
        json!({"id": "win", "type": "ShowWindow", "title": text_value("Settings"), "body": [
            {"id": "note", "type": "WindowNote", "text": text_value("Hello")},
            {"id": "row", "type": "WindowLayout", "layout": "row", "label": text_value(""), "key": "",
             "columns": {"kind": "Number", "value": 2}, "body": [
                {"id": "save", "type": "WindowButton", "label": text_value("Save"), "close": true, "body": []}]}]})
    }

    #[test]
    fn a_window_that_moved_is_not_the_original_edit_target() {
        let mut record = json!({"strands": [{"id": "code", "instructions": [
            {"type": "TryCatch", "body": [], "catch_body": [
                {"type": "IfElse", "then_body": [
                    {"type": "CallBlock", "branches": [[], [], [sample(), {"type":"Wait", "id":"other"}]]}
                ], "else_body": []}
            ]}
        ]}]});
        let at = first_window_block(&record).unwrap();
        assert_eq!(
            at.path.iter().map(|s| s.slot).collect::<Vec<_>>(),
            [Some(1), Some(0), Some(2), None]
        );
        assert_eq!(
            instruction_at(&record, &at.strand, &at.path),
            Some(&at.instruction)
        );
        assert_eq!(instruction_at(&record, "different", &at.path), None);
        assert_eq!(instruction_at(&record, "code", &[]), None);
        record["strands"][0]["instructions"][0]["catch_body"][0]["then_body"][0]["branches"][2]
            .as_array_mut()
            .unwrap()
            .swap(0, 1);
        assert_eq!(
            crate::editor::find_instruction(&record["strands"], "win"),
            Some(&at.instruction)
        );
        assert_ne!(
            instruction_at(&record, &at.strand, &at.path),
            Some(&at.instruction)
        );
    }

    #[test]
    fn finishing_an_edit_never_retargets_or_overwrites_a_binding() {
        let mut d = Designer {
            draft: sample(),
            selected: "row".into(),
            pending_field: Some(("field:save:label".into(), "Apply".into())),
            ..Default::default()
        };
        d.flush_field();
        assert_eq!(d.draft["body"][1]["body"][0]["label"], text_value("Apply"));
        assert_eq!(d.block()["label"], text_value(""));
        d.finish_field("field::title", "New title");
        assert_eq!(d.draft["title"], text_value("New title"));
        let bound = json!({"kind":"Var","name":"title"});
        d.set_field("label", bound.clone());
        d.finish_field("field:row:label", "stale");
        assert_eq!(d.block()["label"], bound);
        d.reposition(0);
        let after_delete = d.draft.clone();
        d.finish_field("field:row:label", "stale");
        d.finish_field("field:save:label", "stale");
        assert_eq!(d.draft, after_delete);
    }

    #[test]
    fn picker_navigation_stops_at_the_edges_and_resets_on_filter_and_mode_change() {
        let mut d = Designer::default();
        d.toggle_picker(false);
        assert_eq!(d.picker, Some(false));
        d.step_choice(-1, 3);
        assert_eq!(d.choice, 0);
        d.step_choice(1, 3);
        d.step_choice(1, 3);
        d.step_choice(1, 3);
        assert_eq!(d.choice, 2);
        d.step_choice(-1, 3);
        assert_eq!(d.choice, 1);
        d.reset_choice();
        assert_eq!(d.choice, 0);
        d.step_choice(1, 0);
        assert_eq!(d.choice, 0);
        d.search = "row".into();
        d.step_choice(1, 2);
        d.toggle_picker(true);
        assert!(d.search.is_empty());
        assert_eq!(d.choice, 0);
        assert_eq!(d.picker, Some(true));
    }

    #[test]
    fn add_move_and_preview_reveal_only_the_selected_branch() {
        let mut d = Designer {
            draft: sample(),
            selected: "row".into(),
            collapsed: HashSet::from(["row".into(), "other".into()]),
            ..Default::default()
        };
        let note = PARTS.iter().find(|p| p.ty == "WindowNote").unwrap();
        d.add(note, json!({"text": text_value("new")}), "");
        assert!(d.selected_index(&d.entries()).is_some());
        d.toggle("row");
        d.selected = "note".into();
        d.revealed = Some(d.selected.clone());
        d.move_into("row", "");
        assert_eq!(d.selected_row().unwrap().path, [0, 2]);
        assert!(d.revealed.is_none());
        assert!(d.selected_index(&d.entries()).is_some());
        d.toggle("row");
        d.selected = "save".into();
        d.reveal_selection();
        assert_eq!(d.collapsed, HashSet::from(["other".into()]));
        assert!(d.selected_index(&d.entries()).is_some());
        d.revealed = Some(d.selected.clone());
        d.reposition(1);
        assert!(d.revealed.is_none());
    }

    #[test]
    fn selection_scrolls_into_view() {
        assert_eq!(scroll_into_view(0.0, 100.0, 50.0, 29.0), 0.0);
        assert_eq!(scroll_into_view(0.0, 100.0, 90.0, 29.0), 19.0);
        assert_eq!(scroll_into_view(60.0, 100.0, 32.0, 29.0), 32.0);
    }

    #[test]
    fn the_outline_takes_qts_keys() {
        let mut d = Designer {
            draft: json!({"body": [
                {"id": "a", "type": "WindowNote"},
                {"id": "row", "type": "WindowLayout", "layout": "row", "body": [
                    {"id": "b", "type": "WindowNote"}, {"id": "c", "type": "WindowNote"}]}
            ]}),
            ..Default::default()
        };
        assert!(d.key("right", false));
        assert_eq!(d.selected, "a");
        d.key("down", false);
        d.key("right", false);
        assert_eq!(d.selected, "b");
        d.key("left", false);
        assert_eq!(d.selected, "row");
        // Left folds an open container, right opens it again.
        d.key("left", false);
        assert!(d.collapsed.contains("row"));
        d.key("right", false);
        assert!(!d.collapsed.contains("row"));
        d.selected = "b".into();
        d.key("down", true);
        assert_eq!(d.at_ids(), ["a", "row", "c", "b"]);
        d.toggle("row");
        assert_eq!(d.selected, "row");
        d.selected = "a".into();
        d.key("delete", false);
        assert_eq!(d.selected, "");
        assert!(!d.key("x", false));
    }

    #[test]
    fn icons_go_where_iconkey_says() {
        assert_eq!(
            icon_key(&json!({"type": "WindowDisplay", "display": "icon"})),
            "data"
        );
        assert_eq!(icon_key(&json!({"type": "WindowButton"})), "icon");
        let arrows = shown_icons(" Arrow ");
        assert!(arrows.contains(&"arrow-left") && arrows.iter().all(|n| n.contains("arrow")));
        assert_eq!(
            shown_icons("").len(),
            blockstitch_view::icons::Icons::count()
        );
    }

    #[test]
    fn outline_and_moves_follow_the_designer() {
        let mut d = Designer {
            draft: sample(),
            ..Default::default()
        };
        let rows = d.rows();
        assert_eq!(
            rows.iter().map(|r| r.path.clone()).collect::<Vec<_>>(),
            [vec![0], vec![1], vec![1, 0]]
        );
        d.selected = "save".into();
        let row = d.selected_row().unwrap();
        let dests = destinations("", &rows, &row);
        // The window only: its own row is its parent.
        assert_eq!(dests.iter().map(|d| d.0.as_str()).collect::<Vec<_>>(), [""]);
        d.move_into("", "");
        assert_eq!(d.draft["body"][2]["id"], "save");
        assert!(d.draft["body"][1]["body"].as_array().unwrap().is_empty());
        d.reposition(-1);
        assert_eq!(d.draft["body"][1]["id"], "save");
        d.reposition(0);
        assert_eq!(d.draft["body"].as_array().unwrap().len(), 2);
        assert!(d.selected.is_empty());
    }

    #[test]
    fn add_goes_after_the_selection_or_inside_a_container() {
        let mut d = Designer {
            draft: sample(),
            selected: "note".into(),
            ..Default::default()
        };
        let heading = PARTS.iter().find(|p| p.display == "heading").unwrap();
        d.add(
            heading,
            json!({"label": text_value("x"), "data": text_value("")}),
            "",
        );
        assert_eq!(d.draft["body"][1]["display"], "heading");
        assert_eq!(d.draft["body"][1]["label"]["value"], "Heading");
        assert_eq!(d.selected, d.draft["body"][1]["id"].as_str().unwrap());
        d.selected = "row".into();
        let button = PARTS.iter().find(|p| p.ty == "WindowButton").unwrap();
        d.add(
            button,
            json!({"label": text_value("Go"), "close": false, "body": []}),
            "",
        );
        assert_eq!(d.draft["body"][2]["body"][1]["type"], "WindowButton");
    }

    #[test]
    fn preview_follows_the_selected_tab_and_its_input_through_reordering() {
        use crate::form_layout::current_tab;
        use crate::prompt_form::{Form, Request};

        let mut d = Designer {
            draft: json!({"body": [
                {"id": "pages", "type": "WindowLayout", "layout": "tabs", "body": [
                    {"id": "first", "type": "WindowLayout", "layout": "group", "body": []},
                    {"id": "second", "type": "WindowLayout", "layout": "group", "body": [
                        {"id": "agree", "type": "WindowCheckbox", "name": ""}
                    ]}
                ]}
            ]}),
            selected: "second".into(),
            ..Default::default()
        };
        let mut form = Form::new(Request {
            preview: true,
            live: true,
            ..Default::default()
        });
        let selection = d.selection_path();
        form.set_preview(preview(&d.draft["body"], &Value::Null), &selection);
        let tabs = &form.request.controls[0];
        assert_eq!(current_tab(&form, tabs), Some(1));
        let check = tabs.children[1].children[0].clone();
        assert_eq!(form.set_value(&check, json!(true)), None);

        assert!(d.key("up", true));
        assert_eq!(d.selection_path(), selection);
        form.set_preview(preview(&d.draft["body"], &Value::Null), &d.selection_path());
        let tabs = &form.request.controls[0];
        assert_eq!(current_tab(&form, tabs), Some(0));
        let moved = &tabs.children[0].children[0];
        assert_eq!(form.value(moved), true);
        assert_eq!(moved.value, false);
    }

    #[test]
    fn bound_displays_use_samples_until_the_macro_runs() {
        let mut display = json!({"type": "WindowDisplay", "display": "icon",
            "data": {"kind": "Var", "name": "symbol"}});
        let sample = |item: &Value| preview_node(item, &Value::Null).unwrap().value;
        assert_eq!(sample(&display), "star");
        display["display"] = "progress".into();
        assert_eq!(sample(&display), 68);
        display["display"] = "chart".into();
        assert_eq!(sample(&display), "[3,7,4,8]");
        display["data"] = text_value("[4,2]");
        assert_eq!(sample(&display), "[4,2]");
    }

    #[test]
    fn literals_fields_and_previews() {
        let mut d = Designer {
            draft: sample(),
            ..Default::default()
        };
        d.finish_field("field::title", "Report");
        assert_eq!(d.draft["title"], text_value("Report"));
        d.selected = "row".into();
        d.finish_field("field:row:columns", "x");
        assert_eq!(d.draft["body"][1]["columns"]["value"], 2);
        d.finish_field("field:row:columns", "3");
        assert_eq!(d.draft["body"][1]["columns"]["value"], 3.0);
        let keys: Vec<_> = fields(&d.block()).into_iter().map(|f| f.0).collect();
        assert_eq!(keys, ["label", "key"]);
        let nodes = preview(&d.draft["body"], &json!([]));
        assert_eq!(nodes[0].kind, "note");
        assert_eq!(nodes[1].kind, "row");
        assert!(nodes[1].children[0].close);
        assert_eq!(nodes[1].columns, Some(3));
        let shown = preview(
            &json!([{"id": "t", "type": "WindowDisplay", "display": "table", "data": text_value("")},
                {"id": "l", "type": "WindowInput", "input": "list", "options": text_value("[1]")}]),
            &json!([]),
        );
        assert_eq!(shown[0].value, json!(r#"[["Name","Value"],["Sample",42]]"#));
        assert_eq!(
            (shown[1].kind.as_str(), shown[1].data.as_str()),
            ("list", "[1]")
        );
        assert_eq!(component_name("", &d.draft["body"][1]), "Row");
    }
}
