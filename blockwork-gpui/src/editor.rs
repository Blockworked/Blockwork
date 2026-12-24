use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::sync::LazyLock;

use blockstitch_gpui::canvas::{CanvasEvent, CanvasTip, Document, TrashEdit};
use blockstitch_view::{
    collections::CollectionEdit,
    comments::NoteEdit,
    drag::{Branch, Edit},
    menus::{HostItem, Sent},
    palette::{Config, DICT_OPERATORS, LIST_OPERATORS, Palette, SectionSpec},
    palette_drag::PaletteEdit,
    rows::{Registry, Resolver},
    snap::Step,
    value_drag::{Location, ValueEdit, field_value as slot_value, value_argument},
};
use blockwork_client::{
    catalog::{CATALOG, Condition, field_value},
    i18n::translate,
};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::display::{self, Labels};

pub fn document(record: &Value) -> serde_json::Result<Document> {
    Ok(Document {
        strands: array(record, "strands")?,
        comments: array(record, "comments")?,
        floating: array(record, "floating_values")?,
        variables: array(record, "variables")?,
        lists: entries(&record["lists"])
            .filter_map(|list| list["name"].as_str().map(str::to_owned))
            .collect(),
        definitions: array(record, "block_defs")?,
        ..Default::default()
    })
}

fn array<T: serde::de::DeserializeOwned>(record: &Value, key: &str) -> serde_json::Result<Vec<T>> {
    let value = &record[key];
    if value.is_null() {
        Ok(Vec::new())
    } else {
        Vec::<T>::deserialize(value)
    }
}

fn entries(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn visible_cards(value: &Value) -> impl Iterator<Item = &Value> {
    entries(value).filter(|v| v["editor_visible"] == true)
}

pub fn shown_document(record: &Value, labels: &Labels) -> serde_json::Result<(Document, bool)> {
    let mut doc = document(record)?;
    // The block library's read-only preview uses the bare document.
    doc.list_editors = visible_cards(&record["lists"])
        .map(Deserialize::deserialize)
        .collect::<Result<_, _>>()?;
    doc.dict_editors = visible_cards(&record["dicts"])
        .map(Deserialize::deserialize)
        .collect::<Result<_, _>>()?;
    let mut wants_apps = false;
    for value in doc
        .strands
        .iter_mut()
        .chain(&mut doc.definitions)
        .chain(doc.floating.iter_mut().map(|f| &mut f.value))
    {
        wants_apps |= display::show(value, labels);
    }
    Ok((doc, wants_apps))
}

/// Replacing the document interrupts text entry and pending drags.
pub fn document_changed(before: &Value, after: &Value) -> bool {
    fn list_names(record: &Value) -> impl Iterator<Item = &str> {
        entries(&record["lists"]).filter_map(|v| v["name"].as_str())
    }
    [
        "strands",
        "comments",
        "floating_values",
        "variables",
        "block_defs",
    ]
    .iter()
    .any(|key| before[*key] != after[*key])
        || !list_names(before).eq(list_names(after))
        || ["lists", "dicts"]
            .iter()
            .any(|key| !visible_cards(&before[*key]).eq(visible_cards(&after[*key])))
}

fn browser_shown(state: &Value) -> bool {
    state["browser"]["unlocked"] == true || state["macro_uses_browser"] == true
}

fn collection_rows(value: &Value) -> impl Iterator<Item = (&Value, bool)> {
    entries(value).map(|v| (&v["name"], v["editor_visible"] == true))
}

fn pack_variables(record: &Value) -> impl Iterator<Item = &str> {
    entries(&record["pack_data"])
        .flat_map(|pack| entries(&pack["variables"]))
        .filter_map(|var| var["name"].as_str())
}

/// Pack variables stay on the canvas, but only user variables belong in the palette.
pub fn user_variables(record: &Value) -> Vec<String> {
    let reserved: HashSet<_> = pack_variables(record).collect();
    let names: Vec<_> = entries(&record["variables"])
        .filter_map(Value::as_str)
        .filter(|name| !reserved.contains(name))
        .map(str::to_owned)
        .collect();
    blockstitch_view::palette::sorted_names(&names)
}

/// Ignore block movement and collection contents. Only the checkbox and name reach the sidebar.
pub fn palette_changed(old: &Value, new: &Value) -> bool {
    let (before, after) = (&old["current_macro"], &new["current_macro"]);
    browser_shown(old) != browser_shown(new)
        || old["macro_names"] != new["macro_names"]
        || old["clock_format"] != new["clock_format"]
        || old["sidebar_key"] != new["sidebar_key"]
        || ["variables", "block_defs", "signals", "name"]
            .iter()
            .any(|key| before[*key] != after[*key])
        || !pack_variables(before).eq(pack_variables(after))
        || ["lists", "dicts"]
            .iter()
            .any(|key| !collection_rows(&before[*key]).eq(collection_rows(&after[*key])))
}

/// EditorPage's `blockMenu()` rows for one block: Run strand only on a
/// strand's top block (not a definition's header), and the recording target.
pub fn block_menu(
    locale: &str,
    instruction: &Value,
    strand: &str,
    path: &[Step],
    target: &str,
) -> Vec<HostItem> {
    let t = |s| translate(locale, "EditorPage", s).to_owned();
    let item = |id: &str, icon: &str, text: String| HostItem {
        id: id.into(),
        icon: icon.into(),
        text,
        danger: false,
    };
    let mut rows = vec![];
    if path.len() == 1
        && path[0].index == 0
        && instruction.is_object()
        && instruction["type"] != "BlockHeader"
    {
        rows.push(item("run_strand", "play", t("Run strand")));
    }
    rows.push(item("breakpoint", "circle-dot", t("Toggle breakpoint")));
    let target = if target == strand {
        t("Recording Target (current)")
    } else {
        t("Set Recording Target")
    };
    rows.push(item("recording_target", "target", target));
    rows
}

/// The canvas tooltips in Qt's words, through the catalog: the contexts
/// are the blockstitch QML files that show them.
pub fn tooltip_provider(locale: String) -> blockstitch_gpui::canvas::TooltipProvider {
    Rc::new(move |tip: &CanvasTip, english: Option<&str>| {
        let t = |context: &str, s: &str| translate(&locale, context, s).to_owned();
        Some(match tip {
            CanvasTip::Breakpoint { .. } => t("InstructionBlock", english?),
            CanvasTip::KeyCapture => t("KeycapLeaf", english?),
            CanvasTip::AddComponent => t("BlockPiece", english?),
            CanvasTip::RemoveComponent { label } => {
                t("BlockPiece", "Remove %1").replace("%1", label)
            }
            CanvasTip::Expand { multiline: true } => t("BoxLeaf", english?),
            CanvasTip::Expand { multiline: false } => t("TextLeaf", english?),
            // Marker messages, the strand badge and pick tips come translated.
            _ => english?.to_owned(),
        })
    })
}

/// App state keys that catalog rows test with `state:` conditions.
static STATE_KEYS: LazyLock<Vec<String>> = LazyLock::new(|| {
    fn walk(value: &Value, out: &mut Vec<String>) {
        match value {
            Value::Object(map) => {
                if let Some(key) = map.get("state").and_then(Value::as_str)
                    && map.contains_key("truthy")
                    && !out.iter().any(|k| k == key)
                {
                    out.push(key.to_owned());
                }
                map.values().for_each(|v| walk(v, out));
            }
            Value::Array(items) => items.iter().for_each(|v| walk(v, out)),
            _ => {}
        }
    }
    let mut keys = vec![];
    CATALOG.rows.values().for_each(|row| walk(row, &mut keys));
    keys
});

/// The part of the app state catalog rows read, so a change to it can
/// lay the canvas out again.
pub fn condition_state(state: &Value, variables: &[String]) -> Value {
    let mut conditions = Value::Object(
        STATE_KEYS
            .iter()
            .map(|key| (key.clone(), state[key].clone()))
            .collect(),
    );
    if let Some(first) = variables.first() {
        conditions["firstVariable"] = first.as_str().into();
    }
    conditions
}

/// The canvas resolves rows against `app`, which the shell keeps current.
pub fn registry(
    locale: &str,
    globals: &[String],
    secrets: &[String],
    app: Rc<RefCell<Value>>,
) -> Registry {
    let mut registry = Registry::default();
    // Rows with parts that follow the instruction register as they look on an
    // empty one, for the palette, and resolve per block on the canvas.
    let dynamic: HashSet<String> = CATALOG
        .rows
        .iter()
        .filter(|(_, row)| follows_instruction(row))
        .map(|(name, _)| name.clone())
        .collect();
    registry.register_rows(
        CATALOG
            .rows
            .iter()
            .filter_map(|(name, row)| {
                let mut row = row.clone();
                if dynamic.contains(name) {
                    resolve(&mut row, &json!({}), &app.borrow(), locale);
                }
                materialize(&mut row, locale, globals, secrets);
                match serde_json::from_value(row) {
                    Ok(row) => Some((name.clone(), row)),
                    Err(error) => {
                        eprintln!("Blockwork catalog row {name}: {error}");
                        None
                    }
                }
            })
            .collect::<HashMap<_, _>>(),
    );
    let (own_locale, own_globals, own_secrets) =
        (locale.to_owned(), globals.to_vec(), secrets.to_vec());
    registry.resolver = Some(Resolver(Rc::new(move |ty, instruction| {
        if !dynamic.contains(ty) {
            return None;
        }
        let mut row = CATALOG.rows.get(ty)?.clone();
        resolve(&mut row, instruction, &app.borrow(), &own_locale);
        materialize(&mut row, &own_locale, &own_globals, &own_secrets);
        serde_json::from_value(row).ok()
    })));
    registry.register_operators(
        CATALOG
            .operators
            .iter()
            .filter_map(|(name, operator)| {
                let mut operator = operator.clone();
                materialize(&mut operator, locale, globals, secrets);
                match serde_json::from_value(operator) {
                    Ok(operator) => Some((name.clone(), operator)),
                    Err(error) => {
                        eprintln!("Blockwork catalog operator {name}: {error}");
                        None
                    }
                }
            })
            .collect(),
    );
    registry.icons.extend(CATALOG.icons.clone());
    registry
        .variable_fields
        .extend(CATALOG.variable_fields.clone());
    registry
}

/// What `BlockCatalog.defaultValue` fills a prefab's `$default` slots from.
fn default_value(
    source: &str,
    record: &Value,
    state: &Value,
    first_variable: &str,
) -> Option<Value> {
    let first = |list: &Value, key: Option<&str>| {
        list.as_array()?.iter().find_map(|v| {
            match key {
                Some(key) => v[key].as_str(),
                None => v.as_str(),
            }
            .map(str::to_owned)
        })
    };
    Some(match source {
        "firstVariable" => first_variable.into(),
        "firstList" => first(&record["lists"], Some("name"))
            .unwrap_or_default()
            .into(),
        "firstDict" => first(&record["dicts"], Some("name"))
            .unwrap_or_default()
            .into(),
        "firstGlobal" => first(&state["globals"], Some("name"))
            .unwrap_or_default()
            .into(),
        "firstSignal" => first(&record["signals"], None)
            .unwrap_or_else(|| "go".into())
            .into(),
        "sidebarKey" => state["sidebar_key"].as_str().unwrap_or("a").into(),
        "otherMacro" => state["macro_names"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .find(|n| !n.is_empty() && Some(*n) != record["name"].as_str())
            .unwrap_or_default()
            .into(),
        _ => return None,
    })
}

/// Replaces `$default` and `$month` slots the palette's prefabs hold.
fn fill_defaults(value: &mut Value, record: &Value, state: &Value, first_variable: &str) {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    if let Some(filled) = value["$default"]
        .as_str()
        .and_then(|source| default_value(source, record, state, first_variable))
    {
        *value = filled;
    } else if let Some(month) = value["$month"].as_u64().filter(|m| (1..=12).contains(m)) {
        *value = MONTHS[month as usize - 1].into();
    } else if let Some(values) = value.as_array_mut() {
        values
            .iter_mut()
            .for_each(|v| fill_defaults(v, record, state, first_variable));
    } else if let Some(entries) = value.as_object_mut() {
        entries
            .values_mut()
            .for_each(|v| fill_defaults(v, record, state, first_variable));
    }
}

/// The app categories EditorPage.qml gives the palette.
fn app_categories(locale: &str, browser: bool) -> Vec<blockstitch_view::palette::Category> {
    let t = |s| translate(locale, "EditorPage", s).to_owned();
    let category = |id: &str, name: &'static str, icon: &str, after: Option<&str>| {
        blockstitch_view::palette::Category {
            id: id.into(),
            name: t(name),
            icon: icon.into(),
            after: after.map(str::to_owned),
        }
    };
    let mut out = vec![
        category("input", "Input", "keyboard", Some("events")),
        category("system", "System", "settings", None),
        category("screen", "Screen", "monitor", None),
    ];
    if browser {
        out.push(category("browser", "Browser", "panels-top-left", None));
    }
    out
}

pub fn palette_config(
    registry: &Registry,
    record: &Value,
    state: &Value,
    labels: &Labels,
    variables: &[String],
) -> Config {
    let locale = labels.locale;
    // Browser blocks stay out until a browser paired once, unless the macro uses them.
    let browser = browser_shown(state);
    let collections = |key: &str| {
        collection_rows(&record[key])
            .map(|(name, visible)| json!({"name":name, "editor_visible":visible}))
            .collect()
    };
    let first_variable = variables
        .first()
        .map_or(blockstitch_view::layout::DEFAULT_VARIABLE, String::as_str);
    let mut prefabs: HashMap<String, Value> = CATALOG
        .prefabs
        .iter()
        .filter_map(|(name, prefab)| {
            // Only offer rows the canvas can render and prefabs with resolved defaults.
            if registry.row(name).is_none() {
                return None;
            }
            let mut prefab = prefab.clone();
            fill_defaults(&mut prefab, record, state, first_variable);
            materialize(&mut prefab, locale, &[], &[]);
            if has_directive(&prefab) {
                return None;
            }
            prefab["type"] = name.clone().into();
            display::show(&mut prefab, labels);
            Some((name.clone(), prefab))
        })
        .collect();
    // Shared blocks use the first list and sorted variable. Avoid re-sorting every name per block.
    let lists: Vec<Value> = collections("lists");
    let defaults = Config {
        variables: variables.first().cloned().into_iter().collect(),
        lists: lists.first().cloned().into_iter().collect(),
        ..Default::default()
    };
    let shared = Palette {
        config: &defaults,
        registry,
    };
    for name in CATALOG.palette_sections.iter().flat_map(|s| &s.items) {
        if !CATALOG.prefabs.contains_key(name)
            && (registry.row(name).is_some() || registry.is_control_block(name))
        {
            prefabs.insert(name.clone(), shared.prefab(name));
        }
    }
    let sections: Vec<SectionSpec> = CATALOG
        .palette_sections
        .iter()
        .filter(|section| browser || section.category != "browser")
        .filter_map(|section| {
            let items: Vec<_> = section
                .items
                .iter()
                .filter(|name| {
                    prefabs.contains_key(*name)
                        || name.starts_with('@')
                        || LIST_OPERATORS
                            .iter()
                            .chain(DICT_OPERATORS)
                            .any(|(op, _, _)| op == name)
                })
                .cloned()
                .collect();
            (!items.is_empty()).then(|| SectionSpec {
                category: section.category.clone(),
                title: translate(locale, "BlockCatalog", &section.title.source).to_owned(),
                action: section
                    .properties
                    .get("action")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned(),
                action_text: section
                    .properties
                    .get("actionText")
                    .and_then(|v| v["$tr"].as_str())
                    .map(|s| translate(locale, "BlockCatalog", s).to_owned())
                    .unwrap_or_default(),
                items,
            })
        })
        .collect();
    Config {
        instruction_types: sections
            .iter()
            .flat_map(|section| &section.items)
            .filter(|name| prefabs.contains_key(*name))
            .cloned()
            .collect(),
        sections,
        sections_list_blocks: true,
        list_instruction_types: CATALOG.list_instruction_types.clone(),
        dict_instruction_types: CATALOG.dict_instruction_types.clone(),
        dicts_enabled: true,
        block_library_enabled: true,
        offer_set_variable_value: true,
        app_categories: app_categories(locale, browser),
        accordion_category: "input".into(),
        variables: variables.to_vec(),
        lists,
        dicts: collections("dicts"),
        block_definitions: array(record, "block_defs").unwrap_or_default(),
        prefabs,
        ..Default::default()
    }
}

/// `Schedules.monthName`.
fn month_name(locale: &str, month: u64) -> String {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    MONTHS
        .get(month.wrapping_sub(1) as usize)
        .map_or(String::new(), |m| translate(locale, "Schedules", m).into())
}

fn has_directive(value: &Value) -> bool {
    match value {
        Value::Object(entries) => entries
            .iter()
            .any(|(key, value)| key.starts_with('$') || has_directive(value)),
        Value::Array(values) => values.iter().any(has_directive),
        _ => false,
    }
}

fn materialize(value: &mut Value, locale: &str, globals: &[String], secrets: &[String]) {
    if let Some(source) = value["$tr"].as_str() {
        *value = translate(locale, "BlockCatalog", source).into();
    } else if let Some(source) = value["$options"].as_str() {
        *value = match source {
            "variables" => "variables".into(),
            "globals" => json!(choices(globals)),
            "secrets" => json!(choices(secrets)),
            _ => json!([]),
        };
    } else if let Some(month) = value["$month"].as_u64() {
        *value = month_name(locale, month).into();
    } else if let Some(fresh) = value.get_mut("$fresh") {
        *value = fresh.take();
        materialize(value, locale, globals, secrets);
    } else if let Some(values) = value.as_array_mut() {
        for value in values {
            materialize(value, locale, globals, secrets);
        }
    } else if let Some(entries) = value.as_object_mut() {
        for value in entries.values_mut() {
            materialize(value, locale, globals, secrets);
        }
    }
}

/// Whether a catalog value has parts that follow the instruction
/// (`BlockCatalog.qml`'s function-valued properties).
fn follows_instruction(value: &Value) -> bool {
    match value {
        Value::Object(map) => {
            [
                "when",
                "$textIf",
                "$conditional",
                "$textSource",
                "$default",
                "$field",
                "decode",
                "image",
            ]
            .iter()
            .any(|key| map.contains_key(*key))
                || map
                    .get("arg")
                    .is_some_and(|arg| arg.get("$field").is_some())
                || map.values().any(follows_instruction)
        }
        Value::Array(items) => items.iter().any(follows_instruction),
        _ => false,
    }
}

/// Resolves what follows `instruction` in a catalog value, as
/// `BlockCatalog.qml` does: hidden pieces go, texts and choices settle.
fn resolve(value: &mut Value, instruction: &Value, state: &Value, locale: &str) {
    let holds = |rule: &Value| {
        serde_json::from_value::<Condition>(rule.clone())
            .is_ok_and(|rule| rule.matches(instruction, state))
    };
    match value {
        Value::Array(items) => {
            items.retain(|item| item.get("when").is_none_or(holds));
            for item in items {
                if let Some(entries) = item.as_object_mut() {
                    entries.remove("when");
                }
                resolve(item, instruction, state, locale);
            }
        }
        Value::Object(entries) => {
            if entries.get("$default").and_then(Value::as_str) == Some("firstVariable") {
                // Optional components such as Find Image's match count are created on demand.
                *value = state["firstVariable"]
                    .as_str()
                    .unwrap_or(blockstitch_view::layout::DEFAULT_VARIABLE)
                    .into();
            } else if let Some(rule) = entries.get("$textIf") {
                let set = holds(&json!({"field": rule["field"], "truthy": true}));
                *value =
                    row_text(&rule[if set { "yes" } else { "no" }], instruction, locale).into();
            } else if let Some(rule) = entries.get("$conditional") {
                let pick = if holds(&rule["condition"]) {
                    "yes"
                } else {
                    "no"
                };
                *value = rule[pick].clone();
                resolve(value, instruction, state, locale);
            } else if entries.get("$textSource").and_then(Value::as_str) == Some("launchSummary") {
                *value = launch_summary(instruction, locale).into();
            } else if entries.contains_key("$field") || entries.contains_key("arg") {
                *value = row_text(value, instruction, locale).into();
            } else if entries.contains_key("decode") {
                settle_codec(entries, instruction);
                entries.remove("encode");
                entries.remove("decode");
                for entry in entries.values_mut() {
                    resolve(entry, instruction, state, locale);
                }
            } else {
                for entry in entries.values_mut() {
                    resolve(entry, instruction, state, locale);
                }
            }
        }
        _ => {}
    }
}

/// `BlockCatalog.qml`'s `convert`: what a `$codec` rule makes of a value.
fn convert(rule: &Value, value: &Value, instruction: &Value) -> Value {
    let rule = rule["$codec"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or_default();
    let arg = |i: usize| rule.get(i).cloned().unwrap_or(Value::Null);
    let schedule = match &instruction["schedule"] {
        Value::Object(_) => instruction["schedule"].clone(),
        _ => json!({"kind": "Daily"}),
    };
    match rule.first().and_then(Value::as_str).unwrap_or_default() {
        "is" => (*value == arg(1)).into(),
        "boolean" => arg(if js_truthy(value) { 1 } else { 2 }),
        "default" if js_truthy(value) => value.clone(),
        "default" => arg(1),
        "number" => text_of(value)
            .trim()
            .parse::<f64>()
            .ok()
            .and_then(|n| {
                if n.fract() == 0.0 {
                    Some(json!(n as i64))
                } else {
                    serde_json::Number::from_f64(n).map(Value::Number)
                }
            })
            .unwrap_or(Value::Null),
        "string" => text_of(value).into(),
        "scheduleRead" if !js_truthy(value) => arg(2),
        "scheduleRead" => {
            let key = arg(1);
            let key = key.as_str().unwrap_or_default();
            if key == "month" || key == "day" {
                text_of(&value[key]).into()
            } else {
                value[key].clone()
            }
        }
        "scheduleWrite" => {
            let key = arg(1);
            let key = key.as_str().unwrap_or_default();
            let mut out = schedule;
            out[key] = if key == "weekday" {
                value.clone()
            } else {
                text_of(value)
                    .trim()
                    .parse::<i64>()
                    .map_or(Value::Null, Value::from)
            };
            out
        }
        "scheduleKind" => match value.as_str().unwrap_or_default() {
            "Weekly" => json!({"kind": "Weekly",
                "weekday": schedule.get("weekday").filter(|d| js_truthy(d)).cloned().unwrap_or("Monday".into())}),
            "Monthly" => json!({"kind": "Monthly",
                "day": schedule.get("day").filter(|d| js_truthy(d)).cloned().unwrap_or(1.into())}),
            "Yearly" => json!({"kind": "Yearly",
                "month": schedule.get("month").filter(|d| js_truthy(d)).cloned().unwrap_or(1.into()),
                "day": schedule.get("day").filter(|d| js_truthy(d)).cloned().unwrap_or(1.into())}),
            _ => json!({"kind": "Daily"}),
        },
        _ => Value::Null,
    }
}

fn js_truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// JavaScript's `String(v)` for scalars; objects read as nothing.
fn text_of(value: &Value) -> String {
    match value {
        Value::Object(_) | Value::Array(_) => String::new(),
        other => blockstitch_view::layout::value_text(other),
    }
}

/// What a codec dropdown's option stores, as the canvas compares it. An
/// option that stores a record gets a tag of its own, as only its label shows.
fn stored_tag(piece: &Value, option: &Value, instruction: &Value) -> String {
    let Some(rule) = piece.get("encode") else {
        return text_of(&option["value"]);
    };
    let encoded = convert(rule, &option["value"], instruction);
    if encoded.is_object() {
        format!("{}:{}", rule["$codec"], text_of(&option["value"]))
    } else {
        text_of(&encoded)
    }
}

/// Lets the canvas show a codec dropdown's label (`decode`): options match
/// the stored value, and a stored value with no text shows its label.
fn settle_codec(piece: &mut serde_json::Map<String, Value>, instruction: &Value) {
    let spec = Value::Object(piece.clone());
    let key = spec["key"].as_str().unwrap_or_default();
    let raw = &instruction[key];
    let decoded = text_of(&convert(&spec["decode"], raw, instruction));
    let Some(options) = piece.get_mut("options").and_then(Value::as_array_mut) else {
        return;
    };
    let label = options
        .iter()
        .find(|option| text_of(&option["value"]) == decoded)
        .map(|option| option["label"].clone());
    for option in options.iter_mut() {
        option["value"] = stored_tag(&spec, option, instruction).into();
    }
    if let Some(label) = label {
        piece.insert("placeholder".into(), label);
    }
}

/// Turns a codec dropdown's chosen text back into what the daemon stores
/// (`encode`), reading the rest of the block from `before`.
pub fn encode_choices(instruction: &mut Value, before: &Value) {
    let Some(row) = instruction["type"]
        .as_str()
        .and_then(|ty| CATALOG.rows.get(ty))
    else {
        return;
    };
    let mut pieces = vec![];
    collect_codecs(row, &mut pieces);
    for piece in pieces {
        let key = piece["key"].as_str().unwrap_or_default();
        let Some(chosen) = instruction[key].as_str().map(str::to_owned) else {
            continue;
        };
        let option = piece["options"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|option| stored_tag(piece, option, before) == chosen);
        if let (Some(option), Some(rule)) = (option, piece.get("encode")) {
            instruction[key] = convert(rule, &option["value"], before);
        }
    }
}

fn collect_codecs<'a>(value: &'a Value, out: &mut Vec<&'a Value>) {
    match value {
        Value::Object(map) => {
            if map.contains_key("encode") && map.contains_key("key") {
                out.push(value);
            }
            map.values().for_each(|v| collect_codecs(v, out));
        }
        Value::Array(items) => items.iter().for_each(|v| collect_codecs(v, out)),
        _ => {}
    }
}

/// `BlockCatalog.qml`'s rowText and translated.
fn row_text(spec: &Value, instruction: &Value, locale: &str) -> String {
    let field = |path: &Value| {
        field_value(instruction, path.as_str().unwrap_or_default()).map_or(String::new(), |v| {
            v.as_str().map_or_else(|| v.to_string(), str::to_owned)
        })
    };
    if let Some(text) = spec.as_str() {
        return text.into();
    }
    if let Some(path) = spec.get("$field") {
        return field(path);
    }
    let Some(source) = spec["$tr"].as_str() else {
        return String::new();
    };
    let mut text = translate(locale, "BlockCatalog", source).to_owned();
    if let Some(arg) = spec.get("arg") {
        let arg = match arg.get("$field") {
            Some(path) => field(path),
            None => arg.as_str().map_or_else(|| arg.to_string(), str::to_owned),
        };
        text = text.replacen("%1", &arg, 1);
    }
    if spec["uppercase"].as_bool() == Some(true) {
        text = text.to_uppercase();
    }
    text
}

/// What a launch block shows for its options (`launchSummary`).
fn launch_summary(instruction: &Value, locale: &str) -> String {
    let launch = &instruction["launch"];
    if launch.is_null() {
        return String::new();
    }
    let args = launch["args"].as_str().unwrap_or_default().trim();
    if !args.is_empty() {
        return if args.chars().count() > 28 {
            format!("{}\u{2026}", args.chars().take(27).collect::<String>())
        } else {
            args.into()
        };
    }
    let custom = launch["working_dir"]
        .as_str()
        .is_some_and(|dir| !dir.is_empty())
        || launch["env"].as_array().is_some_and(|env| !env.is_empty());
    if custom {
        translate(locale, "BlockCatalog", "custom").into()
    } else {
        String::new()
    }
}

fn choices(names: &[String]) -> Vec<Value> {
    names
        .iter()
        .map(|name| json!({"value":name,"label":name}))
        .collect()
}

/// A palette entry as the daemon stores it.
fn dropped(instruction: &Value, labels: &Labels) -> Value {
    let mut instruction = instruction.clone();
    let before = instruction["type"]
        .as_str()
        .and_then(|ty| CATALOG.prefabs.get(ty))
        .unwrap_or(&Value::Null);
    encode_choices(&mut instruction, before);
    display::restore(&mut instruction, before, labels);
    instruction
}

// Follow the same slots as InstructionKind::body. A matching id elsewhere
// in the macro is unsafe because edit_instruction replaces the block by path.
pub(crate) fn instruction_body(block: &Value, slot: usize) -> Option<&Value> {
    match (block["type"].as_str().unwrap_or_default(), slot) {
        ("CallBlock", slot) => block["branches"].get(slot),
        ("IfElse", 0) => block.get("then_body"),
        ("IfElse", 1) => block.get("else_body"),
        ("TryCatch", 1) => block.get("catch_body"),
        (_, 0) => block.get("body"),
        _ => None,
    }
}

pub(crate) fn instruction_at<'a>(
    record: &'a Value,
    strand: &str,
    path: &[Step],
) -> Option<&'a Value> {
    let (last, parents) = path.split_last()?;
    let mut body = strand_blocks(record, strand)?;
    for step in parents {
        body = instruction_body(body.get(step.index)?, step.slot?)?;
    }
    body.get(last.index)
}

/// A strand's blocks, or those of the reporter branch `strand` names.
fn strand_blocks<'a>(record: &'a Value, strand: &str) -> Option<&'a Value> {
    thread_local! {
        static ROWS: Registry = registry("en", &[], &[], Rc::default());
    }
    let by_id = |key: &str, id: &str| entries(&record[key]).find(|v| v["id"] == id);
    let Some(Branch { location, slot }) = Branch::parse(strand) else {
        return Some(&by_id("strands", strand)?["instructions"]);
    };
    let value = match &location {
        Location::Floating { floating_id, .. } => &by_id("floating_values", floating_id)?["value"],
        Location::Field {
            strand_id,
            index,
            field_id,
            ..
        } => {
            let block = instruction_at(record, strand_id, index)?;
            ROWS.with(|rows| slot_value(rows, block, field_id))?
        }
    };
    value_argument(value, location.path())?["branches"].get(slot)
}

/// Finds an instruction by id anywhere in a macro, reporters' branches too.
pub fn find_instruction<'a>(record: &'a Value, id: &str) -> Option<&'a Value> {
    fn blocks<'a>(list: &'a Value, id: &str) -> Option<&'a Value> {
        list.as_array()?.iter().find_map(|item| {
            if item["id"] == id {
                return Some(item);
            }
            inside(item, id)
        })
    }
    fn inside<'a>(value: &'a Value, id: &str) -> Option<&'a Value> {
        match value {
            Value::Array(items) => items.iter().find_map(|v| inside(v, id)),
            Value::Object(map) => map.iter().find_map(|(key, v)| match key.as_str() {
                "body" | "then_body" | "else_body" | "catch_body" if v.is_array() => blocks(v, id),
                "branches" => entries(v).find_map(|branch| blocks(branch, id)),
                _ => inside(v, id),
            }),
            _ => None,
        }
    }
    entries(&record["strands"])
        .find_map(|strand| blocks(&strand["instructions"], id))
        .or_else(|| entries(&record["floating_values"]).find_map(|f| inside(&f["value"], id)))
}

pub fn commented(document: &Document) -> HashSet<String> {
    document
        .comments
        .iter()
        .filter_map(|c| c.attached_to.clone())
        .collect()
}

/// New cards should open clear of the overlaid sidebar.
pub fn toggle_collection(
    record: &Value,
    noun: &str,
    name: &str,
    visible: bool,
    width: f64,
) -> Option<(&'static str, Value)> {
    let (command, key) = match noun {
        "list" => ("set_list_editor_state", "lists"),
        "dict" => ("set_dict_editor_state", "dicts"),
        _ => return None,
    };
    let entry = entries(&record[key]).find(|v| v["name"] == name)?;
    let mut x = entry["editor_x"].as_i64().unwrap_or_default();
    let mut y = entry["editor_y"].as_i64().unwrap_or_default();
    if visible && (x as f64) < width {
        x = width.ceil() as i64 + 36;
        if y == 0 {
            y = 36;
        }
    }
    Some((
        command,
        json!({"name":name, "visible":visible, "x":x, "y":y}),
    ))
}

pub fn command(
    event: &CanvasEvent,
    record: &Value,
    labels: &Labels,
) -> Option<(&'static str, Value)> {
    Some(match event {
        CanvasEvent::Edit(Edit::StrandMoved { strand, x, y }) => (
            "move_strand",
            json!({"strandId":strand,"x":x.round() as i32,"y":y.round() as i32}),
        ),
        CanvasEvent::Edit(Edit::InstructionSplit { strand, path, x, y }) => (
            "split_strand",
            json!({"strandId":strand,"path":path,"x":x.round() as i32,"y":y.round() as i32}),
        ),
        CanvasEvent::Edit(Edit::StrandsMerged {
            strand,
            target,
            path,
            target_y,
        }) => (
            "merge_strand",
            json!({"draggedId":strand,"targetId":target,"path":path,"targetY":target_y.map(|y| y.round() as i32)}),
        ),
        CanvasEvent::Edit(Edit::TailMerged {
            strand,
            path,
            target,
            target_path,
            target_y,
        }) => (
            "merge_tail",
            json!({"strandId":strand,"path":path,"targetId":target,"targetPath":target_path,"targetY":target_y.map(|y| y.round() as i32)}),
        ),
        CanvasEvent::InstructionEdited(edit) => {
            let mut instruction = edit.instruction.clone();
            let before = edit.instruction["id"]
                .as_str()
                .and_then(|id| find_instruction(record, id))
                .unwrap_or(&Value::Null);
            encode_choices(&mut instruction, before);
            display::restore(&mut instruction, before, labels);
            (
                "edit_instruction",
                json!({"strandId":edit.strand,"path":edit.path,"instruction":instruction}),
            )
        }
        CanvasEvent::Value(ValueEdit::ValueEdited { location, text }) => {
            ("edit_value_field", json!({"location":location,"text":text}))
        }
        CanvasEvent::Value(ValueEdit::ValueReplaced { location, value }) => {
            ("put_value", json!({"location":location,"value":value}))
        }
        CanvasEvent::Value(ValueEdit::ValueMoveRequested {
            from,
            to,
            x,
            y,
            origin,
        }) => (
            "move_value",
            json!({"from":from,"to":to,"x":x.round() as i32,"y":y.round() as i32,"originBlockId":origin}),
        ),
        CanvasEvent::Value(ValueEdit::FloatingValueMoved { floating, x, y }) => (
            "move_floating_value",
            json!({"floatingId":floating,"x":x.round() as i32,"y":y.round() as i32}),
        ),
        CanvasEvent::Palette(PaletteEdit::InsertInstruction {
            strand_id,
            path,
            instruction,
            target_y,
            variable_to_create,
        }) => (
            "add_instruction",
            json!({"strandId":strand_id,"path":path,"instruction":dropped(instruction, labels),
                "targetY":target_y.map(|y| y.round() as i32), "variableToCreate":variable_to_create}),
        ),
        CanvasEvent::Palette(PaletteEdit::AddStrand {
            x,
            y,
            instruction,
            variable_to_create,
        }) => (
            "add_strand",
            json!({"x":x.round() as i32,"y":y.round() as i32,
                "instruction":dropped(instruction, labels),"variableToCreate":variable_to_create}),
        ),
        CanvasEvent::Palette(PaletteEdit::PutValue { location, value }) => {
            ("put_value", json!({"location":location,"value":value}))
        }
        CanvasEvent::Palette(PaletteEdit::CreateFloatingValue {
            x,
            y,
            value,
            origin_block_id,
        }) => (
            "create_floating_value",
            json!({"x":x.round() as i32,"y":y.round() as i32,
                "value":value,"originBlockId":origin_block_id}),
        ),
        CanvasEvent::Trash(TrashEdit::RemoveStrand { strand_id }) => {
            let header = record["strands"]
                .as_array()
                .into_iter()
                .flatten()
                .find(|strand| strand["id"] == *strand_id)
                .map(|strand| &strand["instructions"][0]);
            if let Some(header) = header.filter(|header| header["type"] == "BlockHeader") {
                (
                    "delete_block",
                    json!({"blockId":header["block_id"].as_str()?}),
                )
            } else {
                ("remove_strand", json!({"strandId":strand_id}))
            }
        }
        CanvasEvent::Trash(TrashEdit::RemoveInstructions {
            strand_id,
            path,
            count,
        }) => (
            "remove_instruction",
            json!({"strandId":strand_id,"path":path,"count":count}),
        ),
        CanvasEvent::Trash(TrashEdit::TakeValue { location }) => {
            ("take_value", json!({"location":location}))
        }
        CanvasEvent::Trash(TrashEdit::RemoveFloatingValue { floating_id }) => {
            ("remove_floating_value", json!({"floatingId":floating_id}))
        }
        CanvasEvent::Collection(CollectionEdit::ListItemsEdited { name, items }) => {
            ("set_list_items", json!({"name":name, "items":items}))
        }
        CanvasEvent::Collection(CollectionEdit::DictEntriesEdited { name, entries }) => {
            ("set_dict_entries", json!({"name":name, "entries":entries}))
        }
        CanvasEvent::Collection(CollectionEdit::ListEditorStateChanged {
            name,
            visible,
            x,
            y,
        }) => (
            "set_list_editor_state",
            json!({"name":name, "visible":visible, "x":x.round() as i32, "y":y.round() as i32}),
        ),
        CanvasEvent::Collection(CollectionEdit::DictEditorStateChanged {
            name,
            visible,
            x,
            y,
        }) => (
            "set_dict_editor_state",
            json!({"name":name, "visible":visible, "x":x.round() as i32, "y":y.round() as i32}),
        ),
        CanvasEvent::Note(NoteEdit::CommentMoved { comment, x, y }) => (
            "move_comment",
            json!({"commentId":comment, "x":x.round() as i32, "y":y.round() as i32}),
        ),
        CanvasEvent::Note(NoteEdit::CommentEdited { comment, text }) => (
            "edit_comment_text",
            json!({"commentId":comment, "text":text}),
        ),
        CanvasEvent::Note(NoteEdit::CommentCollapseChanged { comment, collapsed }) => (
            "set_comment_collapsed",
            json!({"commentId":comment, "collapsed":collapsed}),
        ),
        CanvasEvent::Menu(Sent::CanvasNoteRequested { x, y }) => {
            ("create_comment", json!({"x":x, "y":y, "text":""}))
        }
        CanvasEvent::Menu(Sent::CommentRemoved { comment }) => {
            ("remove_comment", json!({"commentId":comment}))
        }
        CanvasEvent::Menu(Sent::CommentForInstructionRequested { instruction }) => {
            let id = instruction["id"].as_str()?;
            match entries(&record["comments"]).find(|c| c["attached_to"] == id) {
                Some(c) if c["collapsed"] == true => (
                    "set_comment_collapsed",
                    json!({"commentId":c["id"], "collapsed":false}),
                ),
                Some(_) => return None,
                None => (
                    "create_attached_comment",
                    json!({"instructionId":id, "dx":48, "dy":18, "text":""}),
                ),
            }
        }
        CanvasEvent::Menu(Sent::InstructionDuplicated { strand, path, .. }) => (
            "duplicate_instruction",
            json!({"strandId":strand,"path":path}),
        ),
        CanvasEvent::Menu(Sent::InstructionRemoved { strand, path }) => {
            ("remove_instruction", json!({"strandId":strand,"path":path}))
        }
        CanvasEvent::Menu(Sent::FloatingValueRemoved { floating }) => {
            ("remove_floating_value", json!({"floatingId":floating}))
        }
        CanvasEvent::Menu(Sent::BlockMenuAction {
            action,
            strand,
            instruction,
            ..
        }) => match action.as_str() {
            "breakpoint" => (
                "toggle_breakpoint",
                json!({"blockId":instruction["id"].as_str()?}),
            ),
            "run_strand" => ("run_strand", json!({"strandId":strand})),
            "recording_target" => ("set_recording_target", json!({"strandId":strand})),
            _ => return None,
        },
        CanvasEvent::KeyCaptureRequested(blockstitch_view::value_drag::Location::Field {
            strand_id,
            index,
            field_id,
            path,
        }) if path.is_empty()
            && matches!(field_id.as_str(), "KeyValue" | "RemapFrom" | "RemapTo") =>
        {
            (
                "start_key_capture",
                json!({"strandId":strand_id, "path":index, "field":field_id}),
            )
        }
        CanvasEvent::KeyCaptureRequested(location) => {
            ("start_value_key_capture", json!({"location": location}))
        }
        CanvasEvent::BreakpointClicked(id) => ("toggle_breakpoint", json!({"blockId":id})),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LABELS: Labels = Labels {
        locale: "en",
        clock_12h: false,
        apps: &[],
    };

    #[test]
    fn captures_instruction_keys_remaps_and_reporter_arguments() {
        use blockstitch_view::value_drag::Location;
        for field in ["KeyValue", "RemapFrom", "RemapTo"] {
            let location = Location::Field {
                strand_id: "s".into(),
                index: vec![Step {
                    index: 2,
                    slot: None,
                }],
                field_id: field.into(),
                path: vec![],
            };
            assert_eq!(
                command(
                    &CanvasEvent::KeyCaptureRequested(location),
                    &Value::Null,
                    &LABELS
                ),
                Some((
                    "start_key_capture",
                    json!({"strandId":"s","path":[{"index":2}],"field":field})
                ))
            );
        }
        for location in [
            Location::Field {
                strand_id: "s".into(),
                index: vec![Step {
                    index: 2,
                    slot: None,
                }],
                field_id: "KeyValue".into(),
                path: vec![1],
            },
            Location::Floating {
                floating_id: "f".into(),
                path: vec![0],
            },
        ] {
            assert_eq!(
                command(
                    &CanvasEvent::KeyCaptureRequested(location.clone()),
                    &Value::Null,
                    &LABELS
                ),
                Some(("start_value_key_capture", json!({"location":location})))
            );
        }
    }

    #[test]
    fn palette_key_defaults_survive_daemon_ack_without_rebuilding_again() {
        let mut before = json!({});
        assert!(!crate::keys::sidebar_key(&Value::Null, &mut before));
        assert_eq!(before["sidebar_key"], "a");
        let mut captured = json!({"standalone_key":"Control+k"});
        assert!(crate::keys::sidebar_key(&before, &mut captured));
        assert!(palette_changed(&before, &captured));
        let mut ack = json!({"standalone_key":null});
        assert!(!crate::keys::sidebar_key(&captured, &mut ack));
        assert!(!palette_changed(&captured, &ack));
        let registry = registry("en", &[], &[], Rc::default());
        let config = palette_config(&registry, &json!({}), &ack, &LABELS, &[]);
        for kind in ["Key", "WhenKey", "WaitForKey"] {
            let instruction = &config.prefabs[kind];
            assert_eq!(
                instruction["key"],
                json!({"kind":"Text","value":"Control+k"})
            );
            assert!(
                registry
                    .row(kind)
                    .unwrap()
                    .head
                    .iter()
                    .any(|piece| matches!(
                        piece,
                        blockstitch_view::rows::Piece::Value {
                            key_capture: true,
                            ..
                        }
                    ))
            );
        }
    }

    #[test]
    fn moves_do_not_refresh_the_palette_and_metadata_does_not_cancel_drags() {
        let old = json!({"current_macro": {
            "name":"Demo", "strands":[{"id":"s","x":0}],
            "lists":[{"name":"items","editor_visible":true,"items":[]}],
            "dicts":[{"name":"prices","editor_visible":false}]
        }});
        let mut next = old.clone();
        for x in 1..=120 {
            next["current_macro"]["strands"][0]["x"] = x.into();
            assert!(document_changed(
                &old["current_macro"],
                &next["current_macro"]
            ));
            assert!(!palette_changed(&old, &next));
        }
        let mut next = old.clone();
        next["current_macro"]["recording_target_strand_id"] = "s".into();
        assert!(!document_changed(
            &old["current_macro"],
            &next["current_macro"]
        ));
        assert!(!palette_changed(&old, &next));
        next["current_macro"]["lists"][0]["items"] = json!([{"kind":"Text","value":"a"}]);
        assert!(document_changed(
            &old["current_macro"],
            &next["current_macro"]
        ));
        assert!(!palette_changed(&old, &next));
        for (path, value) in [
            ("/current_macro/lists/0/name", json!("renamed")),
            ("/current_macro/dicts/0/editor_visible", json!(true)),
        ] {
            let mut next = old.clone();
            *next.pointer_mut(path).unwrap() = value;
            assert!(palette_changed(&old, &next));
        }
        let mut next = old.clone();
        next["browser"] = json!({"unlocked":true});
        assert!(palette_changed(&old, &next));
        next["macro_uses_browser"] = true.into();
        assert!(!palette_changed(
            &next,
            &json!({"current_macro":old["current_macro"], "macro_uses_browser":true})
        ));
    }

    #[test]
    fn hidden_collection_edits_leave_canvas_drags_and_sidebar_alone() {
        let old = json!({"current_macro": {
            "lists":[{"name":"items","editor_visible":false,"items":[]}],
            "dicts":[{"name":"prices","editor_visible":false,"entries":[]}],
            "pack_data":[{"variables":[{"name":"pack","value":0}]}]
        }});
        let mut next = old.clone();
        for i in 1..=120 {
            next["current_macro"]["lists"][0]["items"] = json!([i]);
            next["current_macro"]["dicts"][0]["entries"] = json!([{"key":"tea","value":i}]);
            next["current_macro"]["pack_data"][0]["variables"][0]["value"] = i.into();
            assert!(!document_changed(
                &old["current_macro"],
                &next["current_macro"]
            ));
            assert!(!palette_changed(&old, &next));
        }
        for (path, value) in [
            ("/lists/0/name", json!("other")),
            ("/lists/0/editor_visible", json!(true)),
            ("/dicts/0/editor_visible", json!(true)),
        ] {
            let mut updated = next.clone();
            *updated["current_macro"].pointer_mut(path).unwrap() = value;
            assert!(document_changed(
                &old["current_macro"],
                &updated["current_macro"]
            ));
            assert!(palette_changed(&old, &updated));
        }
        next["current_macro"]["pack_data"][0]["variables"][0]["name"] = "replacement".into();
        assert!(palette_changed(&old, &next));
    }

    #[test]
    fn palette_defaults_exclude_pack_variables_and_drop_with_typed_values() {
        use blockstitch_view::palette_drag::Entry;
        let app = Rc::new(RefCell::new(Value::Null));
        let registry = registry("en", &[], &[], app.clone());
        let mut record = json!({
            "variables":["zebra","apple","aardvark pack"],
            "pack_data":[{"variables":[{"name":"aardvark pack"}]}],
            "lists":[{"name":"groceries"}]
        });
        for expected in ["apple", "my variable"] {
            let config = palette_config(
                &registry,
                &record,
                &Value::Null,
                &LABELS,
                &user_variables(&record),
            );
            *app.borrow_mut() = condition_state(&Value::Null, &config.variables);
            let row = registry
                .resolve("FindImage", &config.prefabs["FindImage"])
                .unwrap();
            let count = row
                .components
                .iter()
                .find(|c| c.key == "count_variable")
                .unwrap();
            assert_eq!(count.fresh, expected);
            let doc = document(&record).unwrap();
            assert_eq!(doc.variables.last().unwrap(), "aardvark pack");
            assert_eq!(config.variables.len() + 1, doc.variables.len());
            assert_eq!(config.prefabs["ChangeVariable"]["value"]["value"], 1.0);
            assert_eq!(config.prefabs["SetVariable"]["value"]["value"], 0.0);
            assert_eq!(config.prefabs["Repeat"]["count"]["value"], 10.0);
            assert_eq!(config.prefabs["AddToList"]["name"], "groceries");
            for (ty, key) in [
                ("SetVariable", "name"),
                ("ChangeVariable", "name"),
                ("HttpRequest", "variable"),
                ("FindImage", "x_variable"),
                ("FindImage", "y_variable"),
                ("AskText", "name"),
            ] {
                let spec = json!({"kind":"instruction","instruction":config.prefabs[ty]});
                let mut edit = Entry::of(&spec, "placed")
                    .unwrap()
                    .add_at(40., 60., &doc.variables);
                edit.resolve_variable_fields(&registry, &doc.variables);
                let (cmd, args) = command(&CanvasEvent::Palette(edit), &record, &LABELS).unwrap();
                assert_eq!(cmd, "add_strand");
                assert_eq!(args["instruction"]["id"], "placed");
                assert_eq!(args["instruction"][key], expected, "{ty}.{key}");
                assert_eq!(
                    args["variableToCreate"].as_str(),
                    config.variables.is_empty().then_some(expected),
                    "{ty}"
                );
            }
            record["variables"] = json!(["aardvark pack"]);
        }
    }

    #[test]
    fn data_sections_keep_their_actions_and_reporters_together() {
        use blockstitch_view::palette::ItemKind;
        let registry = registry("en", &[], &[], Rc::default());
        let config = palette_config(&registry, &Value::Null, &Value::Null, &LABELS, &[]);
        let sections = Palette {
            config: &config,
            registry: &registry,
        }
        .resolved_sections();
        for (title, action, first) in [
            ("Variables", "makeVariable", ItemKind::Variables),
            ("Lists", "makeList", ItemKind::Lists),
            ("Dicts", "makeDict", ItemKind::Dicts),
        ] {
            let mut found = sections.iter().filter(|s| s.title == title);
            let section = found.next().unwrap();
            assert!(found.next().is_none(), "duplicate {title}");
            assert_eq!(section.action, action);
            assert_eq!(section.items[0].kind, first);
            assert!(
                section
                    .items
                    .iter()
                    .any(|i| i.kind == ItemKind::Instruction)
            );
            if first != ItemKind::Variables {
                assert!(section.items.iter().any(|i| i.kind == ItemKind::Operator));
            }
        }
        let globals = sections.iter().find(|s| s.action == "makeGlobal").unwrap();
        assert_eq!(globals.action_text, "Make a Global");
    }

    #[test]
    fn nested_labels_use_the_original_conditions_and_keep_the_wire_copy() {
        let record = json!({"strands":[{"instructions":[{"type":"Repeat","body":[
            {"type":"WhenWindow","by":"App","pattern":{"kind":"Text","value":"test.exe"}},
            {"type":"WhenWindow","by":"Title","pattern":{"kind":"Text","value":"test.exe"}},
            {"type":"WhenGamepadButton","controller":{"kind":"Text","value":""}}
        ]}]}]});
        let apps = [blockwork_client::state::AppEntryDto {
            name: "Test".into(),
            command: String::new(),
            icon: None,
            window: "test.exe".into(),
            process: String::new(),
        }];
        let (doc, wants_apps) = shown_document(
            &record,
            &Labels {
                apps: &apps,
                ..LABELS
            },
        )
        .unwrap();
        assert!(wants_apps);
        let body = &doc.strands[0]["instructions"][0]["body"];
        assert_eq!(body[0]["pattern"]["value"], "Test");
        assert_eq!(body[1]["pattern"]["value"], "test.exe");
        assert_eq!(body[2]["controller"]["value"], "Any single controller");
        assert_eq!(
            record["strands"][0]["instructions"][0]["body"][0]["pattern"]["value"],
            "test.exe"
        );
    }

    #[test]
    fn collection_toggles_and_card_edits_round_trip() {
        let record = json!({
            "lists":[{"name":"large","editor_visible":false,"editor_x":0,"editor_y":0},
                     {"name":"items","editor_visible":true,"items":[{"kind":"Number","value":5}]}],
            "dicts":[{"name":"prices","editor_visible":true,"editor_x":456,"editor_y":32,
                      "entries":[{"key":"tea","value":{"kind":"Text","value":"hot"}}]}]
        });
        let registry = registry("en", &[], &[], Rc::default());
        let config = palette_config(
            &registry,
            &record,
            &Value::Null,
            &LABELS,
            &user_variables(&record),
        );
        assert_eq!(
            config.lists[1],
            json!({"name":"items","editor_visible":true})
        );
        assert_eq!(
            config.dicts[0],
            json!({"name":"prices","editor_visible":true})
        );
        assert_eq!(config.prefabs["ShowMenu"]["list"], "large");
        assert_eq!(config.prefabs["SetDictKey"]["name"], "prices");
        let (doc, _) = shown_document(&record, &LABELS).unwrap();
        assert_eq!(doc.lists, ["large", "items"]);
        assert_eq!(doc.list_editors.len(), 1);
        assert_eq!(doc.dict_editors.len(), 1);
        assert_eq!(
            toggle_collection(&record, "list", "large", true, 348.0).unwrap(),
            (
                "set_list_editor_state",
                json!({"name":"large","visible":true,"x":384,"y":36})
            )
        );
        assert_eq!(
            toggle_collection(&record, "dict", "prices", false, 348.0).unwrap(),
            (
                "set_dict_editor_state",
                json!({"name":"prices","visible":false,"x":456,"y":32})
            )
        );
        assert!(toggle_collection(&record, "dict", "large", true, 348.0).is_none());
        let send = |edit| command(&CanvasEvent::Collection(edit), &record, &LABELS).unwrap();
        assert_eq!(
            send(CollectionEdit::ListItemsEdited {
                name: "items".into(),
                items: doc.list_editors[0].items.clone()
            }),
            (
                "set_list_items",
                json!({"name":"items","items":record["lists"][1]["items"]})
            )
        );
        let entries = doc.dict_editors[0].entries.clone();
        assert_eq!(
            send(CollectionEdit::DictEntriesEdited {
                name: "prices".into(),
                entries
            }),
            (
                "set_dict_entries",
                json!({"name":"prices","entries":record["dicts"][0]["entries"]})
            )
        );
        assert_eq!(
            send(CollectionEdit::ListEditorStateChanged {
                name: "items".into(),
                visible: true,
                x: 472.7,
                y: 29.4
            }),
            (
                "set_list_editor_state",
                json!({"name":"items","visible":true,"x":473,"y":29})
            )
        );
        assert_eq!(
            send(CollectionEdit::DictEditorStateChanged {
                name: "prices".into(),
                visible: false,
                x: 461.0,
                y: 48.0
            }),
            (
                "set_dict_editor_state",
                json!({"name":"prices","visible":false,"x":461,"y":48})
            )
        );
    }

    #[test]
    fn attached_notes_reopen_without_duplicates_and_drag_in_world_coordinates() {
        let add = CanvasEvent::Menu(Sent::CommentForInstructionRequested {
            instruction: json!({"id":"i"}),
        });
        assert_eq!(
            command(&add, &Value::Null, &LABELS).unwrap(),
            (
                "create_attached_comment",
                json!({"instructionId":"i","dx":48,"dy":18,"text":""})
            )
        );
        let mut record =
            json!({"comments":[{"id":"c","attached_to":"i","collapsed":true,"x":48,"y":18}]});
        assert!(commented(&document(&record).unwrap()).contains("i"));
        assert_eq!(
            command(&add, &record, &LABELS).unwrap(),
            (
                "set_comment_collapsed",
                json!({"commentId":"c","collapsed":false})
            )
        );
        record["comments"][0]["collapsed"] = false.into();
        assert!(command(&add, &record, &LABELS).is_none());
        let event = CanvasEvent::Note(NoteEdit::CommentMoved {
            comment: "c".into(),
            x: -34.8,
            y: 82.3,
        });
        assert_eq!(
            command(&event, &record, &LABELS).unwrap(),
            ("move_comment", json!({"commentId":"c","x":-35,"y":82}))
        );
    }

    #[test]
    fn canvas_tips_read_through_the_catalog() {
        let provider = tooltip_provider("en".into());
        let remove = CanvasTip::RemoveComponent {
            label: "Shift".into(),
        };
        assert_eq!(
            provider(&remove, Some("Remove Shift")).as_deref(),
            Some("Remove Shift")
        );
        let pick = CanvasTip::Pick {
            action: "pickScreenPoint".into(),
            tip: None,
        };
        assert_eq!(provider(&pick, None), None);
        let breakpoint = CanvasTip::Breakpoint { block: "b".into() };
        let english = breakpoint.default_text(None);
        assert_eq!(provider(&breakpoint, english.as_deref()), english);
    }

    #[test]
    fn block_menu_matches_the_qt_rows() {
        let top = [Step {
            index: 0,
            slot: None,
        }];
        let second = [Step {
            index: 1,
            slot: None,
        }];
        let wait = json!({"id": "w", "type": "Wait"});
        let ids =
            |rows: Vec<HostItem>| rows.into_iter().map(|r| (r.id, r.text)).collect::<Vec<_>>();
        let rows = ids(block_menu("en", &wait, "s1", &top, "s1"));
        assert_eq!(rows[0].0, "run_strand");
        assert_eq!(rows[1].0, "breakpoint");
        assert_eq!(rows[2].1, "Recording Target (current)");
        let rows = ids(block_menu("en", &wait, "s1", &second, "s2"));
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[1].1, "Set Recording Target");
        let header = json!({"id": "h", "type": "BlockHeader"});
        assert_eq!(block_menu("en", &header, "s1", &top, "").len(), 2);
        let action = |name: &str| {
            command(
                &CanvasEvent::Menu(Sent::BlockMenuAction {
                    action: name.into(),
                    strand: "s1".into(),
                    path: top.to_vec(),
                    instruction: wait.clone(),
                }),
                &Value::Null,
                &LABELS,
            )
        };
        assert_eq!(
            action("recording_target"),
            Some(("set_recording_target", json!({"strandId": "s1"})))
        );
        assert_eq!(
            action("run_strand"),
            Some(("run_strand", json!({"strandId": "s1"})))
        );
    }

    #[test]
    fn canvas_uses_the_shared_wait_row() {
        let registry = registry("en", &[], &[], Rc::default());
        assert!(registry.row("Wait").is_some());
        assert!(registry.operator("GlobalVariable").is_some());
    }

    #[test]
    fn every_catalog_row_loads() {
        let registry = registry("en", &[], &[], Rc::default());
        let missing: Vec<_> = CATALOG
            .rows
            .keys()
            .filter(|name| registry.row(name).is_none())
            .collect();
        assert!(missing.is_empty(), "rows that failed to load: {missing:?}");
    }

    fn layout(registry: &Registry) -> blockstitch_view::layout::Context<'_> {
        use blockstitch_view::measure::TextMeasure;
        struct Fixed;
        impl TextMeasure for Fixed {
            fn text(&self, text: &str, size: f64, weight: u16) -> (f64, f64) {
                (self.advance(text, size, weight), 16.0)
            }
            fn advance(&self, text: &str, _: f64, _: u16) -> f64 {
                text.chars().count() as f64 * 7.0
            }
            fn input(&self, text: &str, size: f64, weight: u16) -> f64 {
                self.advance(text, size, weight)
            }
            fn edit(&self, text: &str, size: f64, weight: u16) -> (f64, f64) {
                (self.advance(text, size, weight), 1.0)
            }
            fn line_height(&self, _: f64, _: u16) -> f64 {
                16.0
            }
        }
        blockstitch_view::layout::Context {
            registry,
            measure: &Fixed,
            variables: &[],
            lists: &[],
            dicts: &[],
            definitions: &[],
            origin: Default::default(),
            look: None,
            trail: Default::default(),
        }
    }

    #[test]
    fn populated_image_buttons_keep_the_whole_strand_and_both_actions() {
        use blockstitch_view::layout::Kind;
        let registry = registry("en", &[], &[], Rc::default());
        let layout = layout(&registry);
        let png = "data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNk+A8AAQUBAScY42YAAAAASUVORK5CYII=";
        for ty in [
            "WaitForImage",
            "FindImage",
            "ClickImage",
            "OpenApp",
            "CloseApp",
        ] {
            let app = matches!(ty, "OpenApp" | "CloseApp");
            let mut block = json!({"id":"img","type":ty,"appear":true});
            block[if app { "icon" } else { "image" }] = png.into();
            let record = json!({"strands":[{"id":"main","x":40,"y":40,"instructions":[
                {"type":"WhenKey","id":"start","key":{"kind":"Text","value":"Control+k"},"direction":"Press"},block
            ]}]});
            let (doc, _) = shown_document(&record, &LABELS).unwrap();
            let blocks = doc.strands[0]["instructions"].as_array().unwrap();
            let node = layout
                .strand("main", 40., 40., blocks)
                .unwrap_or_else(|e| panic!("{ty}: {e:?}"));
            let mut ids = Vec::new();
            let mut actions = Vec::new();
            let mut picture = None;
            node.walk(0., 0., &mut |n, _, _| match &n.kind {
                Kind::Block { id, .. } => ids.push(id.to_owned()),
                Kind::Button {
                    action: Some(name), ..
                } => actions.push(name.to_owned()),
                Kind::Picture { source } => picture = Some(source.to_owned()),
                _ => {}
            });
            assert_eq!(ids, ["start", "img"]);
            assert_eq!(picture.as_deref(), Some(png));
            if app {
                assert!(actions.iter().any(|a| a == "pickApp"));
            } else {
                let capture = actions.iter().find(|a| *a == "captureImage").unwrap();
                let path = json!([{"index":1}]);
                let request = crate::screen_picker::Request::for_action(
                    capture,
                    "main",
                    path.clone(),
                    blocks[1].clone(),
                );
                assert_eq!(
                    request,
                    Some(crate::screen_picker::Request::Image {
                        strand: "main".into(),
                        path,
                        instruction: blocks[1].clone(),
                    })
                );
                assert!(actions.iter().any(|a| a == "loadImage"));
                assert_eq!(blocks[1]["image"], png);
            }
        }
    }

    #[test]
    fn browser_blocks_layout_in_the_all_palette() {
        use blockstitch_view::layout::Kind;
        let registry = registry("en", &[], &[], Rc::default());
        let state = json!({"browser":{"unlocked":true}});
        let config = palette_config(&registry, &json!({}), &state, &LABELS, &[]);
        let layout = layout(&registry);
        for (ty, mouths) in blockstitch_view::rows::CONTROL_BLOCKS {
            assert!(
                config.instruction_types.iter().any(|name| name == ty),
                "missing {ty}"
            );
            for key in *mouths {
                assert_eq!(config.prefabs[*ty][*key], json!([]), "{ty}.{key}");
            }
        }
        let palette = Palette {
            config: &config,
            registry: &registry,
        };
        let mut code_box = false;
        for item in palette
            .resolved_sections()
            .into_iter()
            .flat_map(|section| section.items)
        {
            if item.kind != blockstitch_view::palette::ItemKind::Instruction {
                continue;
            }
            let name = &item.name;
            let node = layout
                .block(&palette.prefab(name))
                .unwrap_or_else(|error| panic!("palette entry {name}: {error:?}"));
            if name == "BrowserScript" {
                node.walk(0.0, 0.0, &mut |child, _, _| {
                    code_box |= matches!(&child.kind, Kind::BoxLeaf { text, monospace: true, .. } if text == "document.title");
                });
            }
        }
        assert!(code_box, "missing BrowserScript code field");
    }

    #[test]
    fn rows_follow_their_instruction() {
        use blockstitch_view::rows::Piece;
        let registry = registry("en", &[], &[], Rc::default());
        let button_texts = |instruction: Value| {
            registry
                .resolve("ClickImage", &instruction)
                .unwrap()
                .head
                .iter()
                .filter_map(|piece| match piece {
                    Piece::Button { text, .. } => Some(text.clone().unwrap_or_default()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert_eq!(
            button_texts(json!({"type": "ClickImage"}))[0],
            "capture image"
        );
        assert_eq!(
            button_texts(json!({"type": "ClickImage", "image": "data:image/png;base64,"}))[0],
            ""
        );
        assert!(registry.resolve("Wait", &json!({"type": "Wait"})).is_none());
    }

    #[test]
    fn blocks_inside_reporter_branches_are_found_and_addressed() {
        let wait = |id: &str| json!({"id":id,"type":"Wait","duration":{"kind":"Number","value":1}});
        let call = |id: &str| json!({"kind":"Call","block_id":"custom","args":[],"branches":[[], [wait(id)]]});
        let mut outer = wait("outer");
        outer["duration"] = call("nested");
        let record = json!({
            "strands":[{"id":"main","instructions":[wait("first"), outer]}],
            "floating_values":[{"id":"mega","x":0,"y":0,"value":call("floating")}],
        });
        let path: Vec<Step> = serde_json::from_value(json!([{"index":0}])).unwrap();
        let strand =
            |location: Value| format!("@reporter-branch:{}", json!({"location":location,"slot":1}));
        let fields = registry("en", &[], &[], Rc::default());
        let field = fields
            .row("Wait")
            .unwrap()
            .head
            .iter()
            .find_map(|piece| match piece {
                blockstitch_view::rows::Piece::Value { field, .. } => Some(field.clone()),
                _ => None,
            })
            .unwrap();
        for (id, strand) in [
            (
                "floating",
                strand(json!({"kind":"Floating","floating_id":"mega","path":[]})),
            ),
            (
                "nested",
                strand(
                    json!({"kind":"Field","strand_id":"main","index":[{"index":1}],"field_id":field,"path":[]}),
                ),
            ),
        ] {
            assert_eq!(find_instruction(&record, id), Some(&wait(id)), "{id}");
            assert_eq!(
                instruction_at(&record, &strand, &path),
                Some(&wait(id)),
                "{strand}"
            );
        }
        assert_eq!(find_instruction(&record, "missing"), None);
    }

    #[test]
    fn wait_palette_drop_produces_a_daemon_add_strand() {
        let registry = registry("en", &[], &[], Rc::default());
        let config = palette_config(&registry, &json!({}), &json!({}), &LABELS, &[]);
        // Prefab-less events and `$default` slots are offered too.
        let start = &config.sections[0].items;
        assert_eq!(start[0], "WhenRan");
        assert!(start.iter().any(|name| name == "WhenSignal"));
        assert_eq!(config.prefabs["WhenSignal"]["name"]["value"], "go");
        assert_eq!(config.app_categories.len(), 3);
        assert!(!config.sections.iter().any(|s| s.category == "browser"));
        assert!(
            config
                .sections
                .iter()
                .any(|section| section.items.iter().any(|name| name == "Wait"))
        );
        let mut instruction = config.prefabs["Wait"].clone();
        instruction["id"] = "placed".into();
        let event = CanvasEvent::Palette(PaletteEdit::AddStrand {
            x: 40.0,
            y: -12.0,
            instruction,
            variable_to_create: None,
        });
        let (name, args) = command(&event, &Value::Null, &LABELS).unwrap();
        assert_eq!(name, "add_strand");
        assert_eq!(args["instruction"]["type"], "Wait");
        assert_eq!(args["instruction"]["duration"]["value"], 1000);
        assert_eq!(args["y"].as_i64(), Some(-12));
    }

    #[test]
    fn trashing_a_custom_header_removes_its_definition() {
        let record = json!({"strands":[{
            "id":"s1",
            "instructions":[{"id":"header","type":"BlockHeader","block_id":"definition"}]
        }]});
        let event = CanvasEvent::Trash(TrashEdit::RemoveStrand {
            strand_id: "s1".into(),
        });
        assert_eq!(
            command(&event, &record, &LABELS),
            Some(("delete_block", json!({"blockId":"definition"})))
        );
    }

    #[test]
    fn strand_coordinates_use_the_daemons_integer_wire_format() {
        let event = CanvasEvent::Edit(Edit::StrandMoved {
            strand: "start".into(),
            x: -12.0,
            y: 24.0,
        });
        let (command, args) = super::command(&event, &Value::Null, &LABELS).unwrap();
        assert_eq!(command, "move_strand");
        assert_eq!(args, json!({"strandId":"start","x":-12,"y":24}));
        assert_eq!(args["x"].as_i64(), Some(-12));
    }

    fn dropdowns(registry: &Registry, instruction: Value) -> Vec<(String, Vec<(String, String)>)> {
        use blockstitch_view::rows::{Options, Piece};
        registry
            .resolve(instruction["type"].as_str().unwrap(), &instruction)
            .unwrap()
            .head
            .into_iter()
            .filter_map(|piece| match piece {
                Piece::Dropdown {
                    options: Options::List(options),
                    placeholder,
                    ..
                } => Some((
                    placeholder.unwrap_or_default(),
                    options.into_iter().map(|c| (c.value, c.label)).collect(),
                )),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn codec_dropdowns_show_their_labels() {
        let registry = registry("en", &[], &[], Rc::default());
        let typed = dropdowns(&registry, json!({"type": "WhenTyped", "erase": true}));
        assert_eq!(
            typed[0].1,
            vec![
                ("true".into(), "erase it".into()),
                ("false".into(), "keep it".into())
            ]
        );
        // A missing field reads as its decoded default.
        let window = dropdowns(&registry, json!({"type": "WhenWindow"}));
        assert_eq!(window[0].0, "window or app");
        assert_eq!(window[1].0, "unfocused");
        let weekly =
            json!({"type": "WhenTime", "schedule": {"kind": "Weekly", "weekday": "Friday"}});
        let time = dropdowns(&registry, weekly);
        assert_eq!(time[0].0, "every week on");
        assert_eq!(time[1].0, "Friday");
    }

    #[test]
    fn codec_choices_go_back_to_what_the_daemon_stores() {
        let mut typed = json!({"type": "WhenTyped", "erase": "false"});
        encode_choices(&mut typed, &json!({}));
        assert_eq!(typed["erase"], false);
        let before =
            json!({"type": "WhenTime", "schedule": {"kind": "Yearly", "month": 2, "day": 3}});
        let registry = registry("en", &[], &[], Rc::default());
        let yearly = dropdowns(&registry, before.clone());
        assert_eq!(yearly[1].0, "February");
        let day = yearly[2].1[4].0.clone();
        let mut time = before.clone();
        time["schedule"] = day.into();
        encode_choices(&mut time, &before);
        assert_eq!(
            time["schedule"],
            json!({"kind": "Yearly", "month": 2, "day": 5})
        );
        let mut gesture = json!({"type": "TouchGesture", "fingers": "3"});
        encode_choices(&mut gesture, &json!({}));
        assert_eq!(gesture["fingers"], 3);
    }

    #[test]
    fn rows_follow_the_app_state() {
        let app = Rc::new(RefCell::new(condition_state(
            &json!({"start_at_startup": false}),
            &[],
        )));
        let registry = registry("en", &[], &[], app.clone());
        let labels = |registry: &Registry| {
            registry
                .resolve("WhenSystemStarts", &json!({"type": "WhenSystemStarts"}))
                .unwrap()
                .head
                .len()
        };
        assert_eq!(labels(&registry), 2);
        *app.borrow_mut() =
            condition_state(&json!({"start_at_startup": true, "page": "Main"}), &[]);
        assert_eq!(labels(&registry), 1);
        assert_eq!(*app.borrow(), json!({"start_at_startup": true}));
    }
}
