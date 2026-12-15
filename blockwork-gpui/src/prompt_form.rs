//! A macro form's state as PromptWindow.qml keeps it: values typed so far,
//! live patches from the daemon, and the reply lines the Qt prompt prints.

use std::collections::HashMap;

use serde::Deserialize;
use serde_json::{Map, Value, json};

/// One form part (blockwork-core's `prompt::Control`).
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Node {
    pub id: String,
    pub kind: String,
    pub label: String,
    pub name: String,
    pub value: Value,
    pub options: Vec<String>,
    pub data: String,
    pub close: bool,
    pub size: String,
    pub icon: String,
    pub tone: String,
    pub variant: String,
    pub style: String,
    pub children: Vec<Node>,
    pub columns: Option<u32>,
}

/// The request the daemon writes on stdin (blockwork-core's `prompt::Request`).
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Request {
    pub kind: String,
    pub title: String,
    pub message: String,
    pub default: String,
    pub options: Vec<String>,
    pub subject: String,
    pub ability: String,
    pub language: String,
    pub animation_speed: Option<f64>,
    pub x: Option<f64>,
    pub y: Option<f64>,
    pub duration_ms: Option<f64>,
    pub controls: Vec<Node>,
    pub live: bool,
    pub inline_buttons: bool,
    pub width: Option<f64>,
    pub height: Option<f64>,
    /// The window designer's preview: Browse stays off.
    pub preview: bool,
}

impl Request {
    pub fn parse(text: &str) -> Self {
        serde_json::from_str(text.trim()).unwrap_or_default()
    }

    /// `request.kind || "message"`.
    pub fn kind(&self) -> &str {
        if self.kind.is_empty() {
            "message"
        } else {
            &self.kind
        }
    }
}

// --- WindowSizing.qml ---

/// A part's size hint split into its width and height specs.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Axes {
    pub w: String,
    pub h: String,
}

/// "w:fill h:fill", "w:30%", "w:220", "w:auto h:120"; a bare token is the
/// width and "fill" alone fills both ways.
pub fn specs(text: &str) -> Axes {
    let mut out = Axes::default();
    for token in text.trim().to_lowercase().split_whitespace() {
        if let Some(at) = token.find(':').filter(|&at| at > 0) {
            let (axis, spec) = (&token[..at], &token[at + 1..]);
            match axis {
                "w" => out.w = spec.into(),
                "h" => out.h = spec.into(),
                "both" => {
                    out.w = spec.into();
                    out.h = spec.into();
                }
                _ => {}
            }
        } else if token == "fill" {
            out.w = "fill".into();
            out.h = "fill".into();
        } else {
            out.w = token.into();
        }
    }
    out
}

/// JavaScript's `parseFloat`: the longest number at the start, else NaN.
pub fn parse_float(text: &str) -> f64 {
    let s = text.trim_start();
    let b = s.as_bytes();
    let mut i = 0;
    if i < b.len() && (b[i] == b'+' || b[i] == b'-') {
        i += 1;
    }
    if s[i..].starts_with("Infinity") {
        return if b.first() == Some(&b'-') {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        };
    }
    let digits = |i: &mut usize| {
        let start = *i;
        while *i < b.len() && b[*i].is_ascii_digit() {
            *i += 1;
        }
        *i > start
    };
    let whole = digits(&mut i);
    let mut end = i;
    let mut fraction = false;
    if i < b.len() && b[i] == b'.' {
        let mut j = i + 1;
        fraction = digits(&mut j);
        if whole || fraction {
            end = j;
            i = j;
        }
    }
    if !whole && !fraction {
        return f64::NAN;
    }
    if i < b.len() && (b[i] == b'e' || b[i] == b'E') {
        let mut j = i + 1;
        if j < b.len() && (b[j] == b'+' || b[j] == b'-') {
            j += 1;
        }
        if digits(&mut j) {
            end = j;
        }
    }
    s[..end].parse().unwrap_or(f64::NAN)
}

/// "30%" is 30, else -1.
pub fn percent(spec: &str) -> f64 {
    if !spec.ends_with('%') {
        return -1.0;
    }
    let value = parse_float(spec);
    if value.is_finite() {
        value.clamp(0.0, 100.0)
    } else {
        -1.0
    }
}

/// "220" or "220px" is 220, else -1.
pub fn pixels(spec: &str) -> f64 {
    let number = spec.strip_suffix("px").unwrap_or(spec);
    let mut parts = number.splitn(2, '.');
    let whole = parts.next().unwrap_or_default();
    let ok = !whole.is_empty()
        && whole.bytes().all(|c| c.is_ascii_digit())
        && parts
            .next()
            .is_none_or(|f| !f.is_empty() && f.bytes().all(|c| c.is_ascii_digit()));
    if !ok {
        return -1.0;
    }
    let value = parse_float(spec);
    if value.is_finite() { value } else { -1.0 }
}

/// "2*" is 2, else -1.
pub fn weight(spec: &str) -> f64 {
    if !spec.ends_with('*') {
        return -1.0;
    }
    let value = parse_float(spec);
    if value.is_finite() && value > 0.0 {
        value
    } else {
        -1.0
    }
}

// --- JavaScript conversions ---

/// `String(n)` for a JavaScript number.
pub fn js_number(n: f64) -> String {
    if n.is_nan() {
        "NaN".into()
    } else if n.is_infinite() {
        if n > 0.0 { "Infinity" } else { "-Infinity" }.into()
    } else if n == n.trunc() && n.abs() < 1e21 {
        format!("{}", n as i128)
    } else {
        format!("{n}")
    }
}

/// `String(value)`.
pub fn js_string(value: &Value) -> String {
    match value {
        Value::Null => "null".into(),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => js_number(n.as_f64().unwrap_or(f64::NAN)),
        Value::String(s) => s.clone(),
        Value::Array(items) => items
            .iter()
            .map(|v| match v {
                Value::Null => String::new(),
                v => js_string(v),
            })
            .collect::<Vec<_>>()
            .join(","),
        Value::Object(_) => "[object Object]".into(),
    }
}

/// `String(value ?? "")`.
pub fn text_of(value: &Value) -> String {
    if value.is_null() {
        String::new()
    } else {
        js_string(value)
    }
}

/// `Number(text)`: blank is 0, junk is NaN.
pub fn js_to_number(text: &str) -> f64 {
    let t = text.trim();
    if t.is_empty() {
        return 0.0;
    }
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return i64::from_str_radix(hex, 16).map_or(f64::NAN, |v| v as f64);
    }
    match t {
        "Infinity" | "+Infinity" => return f64::INFINITY,
        "-Infinity" => return f64::NEG_INFINITY,
        _ => {}
    }
    let plain = t
        .bytes()
        .all(|c| c.is_ascii_digit() || matches!(c, b'.' | b'e' | b'E' | b'+' | b'-'));
    if !plain {
        return f64::NAN;
    }
    t.parse().unwrap_or(f64::NAN)
}

/// `Number(value)` for a JSON value.
pub fn value_number(value: &Value) -> f64 {
    match value {
        Value::Null => 0.0,
        Value::Bool(b) => f64::from(u8::from(*b)),
        Value::Number(n) => n.as_f64().unwrap_or(f64::NAN),
        Value::String(s) => js_to_number(s),
        Value::Array(a) if a.is_empty() => 0.0,
        Value::Array(a) if a.len() == 1 => value_number(&a[0]),
        _ => f64::NAN,
    }
}

/// `===` between two values the form holds.
pub fn strict_eq(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Null, Value::Null) => true,
        (Value::Bool(x), Value::Bool(y)) => x == y,
        (Value::Number(x), Value::Number(y)) => x.as_f64() == y.as_f64(),
        (Value::String(x), Value::String(y)) => x == y,
        _ => false,
    }
}

/// A number as JSON the way JSON.stringify writes it: whole numbers bare.
pub fn number(n: f64) -> Value {
    if n == n.trunc() && n.abs() < 9.0e15 {
        json!(n as i64)
    } else {
        json!(n)
    }
}

/// What Qt's prompt prints for `value`: JSON.stringify read back by
/// serde_json, so whole numbers lose their ".0" and keys come sorted.
pub fn canonical(value: &Value) -> Value {
    match value {
        Value::Number(n) => match n.as_f64() {
            Some(f) if n.is_f64() => number(f),
            _ => value.clone(),
        },
        Value::Array(items) => Value::Array(items.iter().map(canonical).collect()),
        Value::Object(map) => {
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            let mut out = Map::new();
            for key in keys {
                out.insert(key.clone(), canonical(&map[key]));
            }
            Value::Object(out)
        }
        _ => value.clone(),
    }
}

/// A plain dialog's answer line (`PromptBridge.finish`).
pub fn finish_line(answer: &str, text: &str) -> String {
    json!({"answer": answer, "text": text}).to_string()
}

/// A form's reply line (`PromptBridge.sendValues`).
pub fn values_line(answer: &str, text: &str, values: &Value) -> String {
    let values = match canonical(values) {
        Value::Object(map) => Value::Object(map),
        _ => json!({}),
    };
    canonical(&json!({"answer": answer, "text": text, "values": values})).to_string()
}

/// Whether a reply line ends the prompt (anything but a click or change).
pub fn is_final(line: &str) -> bool {
    let answer = serde_json::from_str::<Value>(line)
        .ok()
        .and_then(|v| v["answer"].as_str().map(str::to_owned))
        .unwrap_or_default();
    !matches!(answer.as_str(), "click" | "change")
}

// --- MacroFormControl.qml data ---

/// A list's entry: a plain string, or `{label, value, subtitle, icon}`.
#[derive(Debug, Clone, PartialEq)]
pub struct ListItem {
    pub label: String,
    pub value: String,
    pub subtitle: String,
    pub icon: String,
}

fn array(raw: &str) -> Vec<Value> {
    match serde_json::from_str::<Value>(raw) {
        Ok(Value::Array(items)) => items,
        _ => vec![],
    }
}

/// `JSON.parse(String(value))` as an array, for a part whose value is data.
fn value_array(value: &Value) -> Vec<Value> {
    array(&js_string(value))
}

pub fn list_items(raw: &str) -> Vec<ListItem> {
    let field = |entry: &Value, a: &str, b: &str| {
        let v = &entry[a];
        let v = if v.is_null() { &entry[b] } else { v };
        text_of(v)
    };
    array(raw)
        .iter()
        .map(|entry| match entry {
            Value::String(s) => ListItem {
                label: s.clone(),
                value: s.clone(),
                subtitle: String::new(),
                icon: String::new(),
            },
            e => ListItem {
                label: field(e, "label", "value"),
                value: field(e, "value", "label"),
                subtitle: field(e, "subtitle", "detail"),
                icon: text_of(&e["icon"]),
            },
        })
        .filter(|item| !item.label.is_empty() || !item.value.is_empty())
        .collect()
}

fn rows_of(items: Vec<Value>) -> Vec<Vec<String>> {
    items
        .into_iter()
        .filter_map(|row| match row {
            Value::Array(cells) => Some(cells.iter().map(text_of).collect()),
            _ => None,
        })
        .collect()
}

/// A table's rows from its raw JSON; the first row is the header.
pub fn table_rows(raw: &str) -> Vec<Vec<String>> {
    rows_of(array(raw))
}

/// A display table's rows from its value.
pub fn value_rows(value: &Value) -> Vec<Vec<String>> {
    rows_of(value_array(value))
}

/// A chart's bars: finite numbers only, at most 120.
pub fn chart_numbers(value: &Value) -> Vec<f64> {
    value_array(value)
        .iter()
        .filter_map(|v| match v {
            Value::Number(n) => n.as_f64().filter(|f| f.is_finite()),
            _ => None,
        })
        .take(120)
        .collect()
}

/// `localeCompare(b, undefined, {numeric: true, sensitivity: "base"})`.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    use std::cmp::Ordering;
    let fold = |s: &str| -> Vec<char> { s.chars().flat_map(char::to_lowercase).collect() };
    let (a, b) = (fold(a), fold(b));
    let (mut i, mut j) = (0, 0);
    while i < a.len() && j < b.len() {
        if a[i].is_ascii_digit() && b[j].is_ascii_digit() {
            let (si, sj) = (i, j);
            while i < a.len() && a[i].is_ascii_digit() {
                i += 1;
            }
            while j < b.len() && b[j].is_ascii_digit() {
                j += 1;
            }
            let x: String = a[si..i].iter().collect();
            let y: String = b[sj..j].iter().collect();
            let (x, y) = (x.trim_start_matches('0'), y.trim_start_matches('0'));
            let order = x.len().cmp(&y.len()).then_with(|| x.cmp(y));
            if order != Ordering::Equal {
                return order;
            }
        } else {
            let order = a[i].cmp(&b[j]);
            if order != Ordering::Equal {
                return order;
            }
            i += 1;
            j += 1;
        }
    }
    (a.len() - i).cmp(&(b.len() - j))
}

/// MacroFormTable's body rows in `sort` order: (column, ascending).
pub fn sorted_body(rows: &[Vec<String>], sort: Option<(usize, bool)>) -> Vec<Vec<String>> {
    let mut body: Vec<Vec<String>> = rows.iter().skip(1).cloned().collect();
    if let Some((column, ascending)) = sort {
        body.sort_by(|a, b| {
            let x = a.get(column).map(String::as_str).unwrap_or_default();
            let y = b.get(column).map(String::as_str).unwrap_or_default();
            let (nx, ny) = (js_to_number(x), js_to_number(y));
            let numbers =
                !x.trim().is_empty() && !y.trim().is_empty() && nx.is_finite() && ny.is_finite();
            let order = if numbers {
                nx.partial_cmp(&ny).unwrap_or(std::cmp::Ordering::Equal)
            } else {
                natural_cmp(x, y)
            };
            if ascending { order } else { order.reverse() }
        });
    }
    body
}

/// Clicking a header: the same column flips, another sorts ascending.
pub fn next_sort(sort: Option<(usize, bool)>, column: usize) -> Option<(usize, bool)> {
    match sort {
        Some((c, ascending)) if c == column => Some((c, !ascending)),
        _ => Some((column, true)),
    }
}

/// Whether a selectable table's `selected` value picks `row`.
pub fn row_selected(selected: &str, header: &[String], row: &[String]) -> bool {
    if selected.is_empty() {
        return false;
    }
    match serde_json::from_str::<Value>(selected) {
        Ok(Value::Array(picked)) => {
            picked.len() == row.len()
                && picked
                    .iter()
                    .zip(row)
                    .all(|(p, r)| matches!(p, Value::String(s) if s == r))
        }
        Ok(Value::Object(picked)) => header.iter().enumerate().all(|(i, key)| {
            text_of(picked.get(key).unwrap_or(&Value::Null))
                == row.get(i).cloned().unwrap_or_default()
        }),
        _ => false,
    }
}

/// The value a selectable table writes for a clicked row: an object keyed
/// by the header, in header order, as JSON.stringify writes it.
pub fn picked_row(header: &[String], row: &[String]) -> String {
    let mut keys: Vec<&String> = vec![];
    let mut values: HashMap<&String, String> = HashMap::new();
    for (i, key) in header.iter().enumerate() {
        if !values.contains_key(key) {
            keys.push(key);
        }
        values.insert(key, row.get(i).cloned().unwrap_or_default());
    }
    let parts: Vec<String> = keys
        .iter()
        .map(|k| format!("{}:{}", json!(k), json!(values[k])))
        .collect();
    format!("{{{}}}", parts.join(","))
}

/// An image part's picture, when its value is a PNG, JPEG or WebP data URL.
pub fn image_data(value: &Value) -> Option<(&'static str, Vec<u8>)> {
    let text = value.as_str()?;
    let rest = text.strip_prefix("data:image/")?;
    let (format, data) = rest.split_once(";base64,")?;
    let format = match format {
        "png" => "png",
        "jpeg" => "jpeg",
        "webp" => "webp",
        _ => return None,
    };
    if data.is_empty()
        || !data
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'+' | b'/' | b'=' | b'\r' | b'\n'))
    {
        return None;
    }
    Some((format, base64(data)?))
}

fn base64(text: &str) -> Option<Vec<u8>> {
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let (mut acc, mut bits) = (0u32, 0);
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            b'=' | b'\r' | b'\n' => continue,
            _ => return None,
        };
        acc = (acc << 6) | u32::from(v);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
        }
    }
    Some(out)
}

// --- PromptWindow.qml's form state ---

/// Values, live patches and pending edits of one open form.
#[derive(Debug, Default)]
pub struct Form {
    pub request: Request,
    /// `formValues`, in the order names were first set.
    values: Vec<(String, Value)>,
    /// `formUpdates`: per part ID, the properties the daemon set.
    updates: HashMap<String, Map<String, Value>>,
    /// `pendingEdits`: per part ID, an edit's sequence number and value.
    pending: HashMap<String, (u64, Value)>,
    /// The designer's sample input belongs to the component, even without a binding.
    preview_input: HashMap<String, Value>,
    sequence: u64,
    /// `formSize` and `formTitle` from patches.
    pub size: Option<(f64, f64)>,
    pub title: Option<String>,
    pub answered: bool,
    /// Each tabs part's current page (a child index), by part ID.
    pub tabs: HashMap<String, usize>,
}

static EMPTY: std::sync::LazyLock<Map<String, Value>> = std::sync::LazyLock::new(Map::new);

impl Form {
    pub fn new(request: Request) -> Self {
        let values = request
            .controls
            .iter()
            .filter(|c| !c.name.is_empty())
            .map(|c| (c.name.clone(), c.value.clone()))
            .collect::<Vec<_>>();
        let mut form = Form {
            request,
            ..Form::default()
        };
        for (name, value) in values {
            form.put(name, value);
        }
        form
    }

    fn put(&mut self, name: String, value: Value) {
        match self.values.iter_mut().find(|(n, _)| *n == name) {
            Some(slot) => slot.1 = value,
            None => self.values.push((name, value)),
        }
    }

    fn values_json(&self) -> Value {
        if self.request.live {
            return json!({});
        }
        Value::Object(self.values.iter().cloned().collect())
    }

    /// `properties(node)`: what the daemon last set on this part.
    pub fn properties(&self, node: &Node) -> &Map<String, Value> {
        if node.id.is_empty() {
            return &EMPTY;
        }
        self.updates.get(&node.id).unwrap_or(&EMPTY)
    }

    fn property(&self, node: &Node, key: &str) -> Option<&Value> {
        self.properties(node).get(key).filter(|v| !v.is_null())
    }

    /// `properties.<key> ?? node.<key>` as text.
    pub fn text(&self, node: &Node, key: &str) -> String {
        if let Some(v) = self.property(node, key) {
            return js_string(v);
        }
        match key {
            "label" => node.label.clone(),
            "icon" => node.icon.clone(),
            "tone" => node.tone.clone(),
            "size" => node.size.clone(),
            "data" => node.data.clone(),
            _ => String::new(),
        }
    }

    pub fn label(&self, node: &Node) -> String {
        self.text(node, "label")
    }

    pub fn axes(&self, node: &Node) -> Axes {
        specs(&self.text(node, "size"))
    }

    /// A choice's options: `properties.options ?? node.options`.
    pub fn options(&self, node: &Node) -> Vec<String> {
        match self.property(node, "options") {
            Some(Value::Array(items)) => items.iter().map(js_string).collect(),
            Some(_) => vec![],
            None => node.options.clone(),
        }
    }

    pub fn visible(&self, node: &Node) -> bool {
        self.flag(node, "visible")
    }

    pub fn enabled(&self, node: &Node) -> bool {
        self.flag(node, "enabled")
    }

    fn flag(&self, node: &Node, key: &str) -> bool {
        match self.property(node, key) {
            Some(Value::Bool(b)) => *b,
            Some(v) => {
                !matches!(v, Value::Number(n) if n.as_f64() == Some(0.0))
                    && !matches!(v, Value::String(s) if s.is_empty())
            }
            None => true,
        }
    }

    /// `controlValue(node)`.
    pub fn value(&self, node: &Node) -> Value {
        if self.request.preview {
            return self
                .preview_input
                .get(&node.id)
                .unwrap_or(&node.value)
                .clone();
        }
        if !node.id.is_empty()
            && let Some((_, value)) = self.pending.get(&node.id)
        {
            return value.clone();
        }
        if !self.request.live
            && !node.name.is_empty()
            && let Some((_, value)) = self.values.iter().find(|(n, _)| *n == node.name)
        {
            return value.clone();
        }
        self.property(node, "value")
            .cloned()
            .unwrap_or_else(|| node.value.clone())
    }

    /// `setFormValue(node, value)`: a live form reports the change at once.
    pub fn set_value(&mut self, node: &Node, value: Value) -> Option<String> {
        if self.request.preview {
            if !node.id.is_empty() {
                self.preview_input.insert(node.id.clone(), value);
            }
            return None;
        }
        if node.name.is_empty() || strict_eq(&self.value(node), &value) {
            return None;
        }
        if !self.request.live {
            self.put(node.name.clone(), value);
            return None;
        }
        self.sequence += 1;
        if !node.id.is_empty() {
            self.pending
                .insert(node.id.clone(), (self.sequence, value.clone()));
        }
        let mut values = Map::new();
        values.insert(node.name.clone(), value);
        Some(values_line(
            "change",
            &self.sequence.to_string(),
            &Value::Object(values),
        ))
    }

    /// A choice shown for the first time takes its current option (non-live only).
    pub fn choice_shown(&mut self, node: &Node) -> Option<String> {
        if self.request.live {
            return None;
        }
        let options = self.options(node);
        let current = text_of(&self.value(node));
        let index = options.iter().position(|o| *o == current).unwrap_or(0);
        let option = options.get(index)?.clone();
        self.set_value(node, json!(option))
    }

    /// `click(control)`: a closing button answers, others report a click.
    pub fn click(&mut self, node: &Node) -> Option<String> {
        if self.request.preview {
            return None;
        }
        let id = if node.id.is_empty() {
            node.label.clone()
        } else {
            node.id.clone()
        };
        if node.close {
            self.answer("ok", &id)
        } else {
            Some(values_line("click", &id, &self.values_json()))
        }
    }

    /// `answer(button, text)`, once.
    pub fn answer(&mut self, button: &str, text: &str) -> Option<String> {
        if self.answered {
            return None;
        }
        self.answered = true;
        Some(values_line(button, text, &self.values_json()))
    }

    /// `applyFormUpdates(patches)`; a patch that closes the window answers.
    pub fn apply(&mut self, patches: &[Value]) -> Option<String> {
        let tabs = self.tab_pages();
        let line = self.apply_patches(patches);
        self.keep_tabs(tabs);
        line
    }

    /// A tab can move without changing the IDs along the selection path.
    pub fn set_preview(&mut self, controls: Vec<Node>, selection: &[String]) {
        fn reveal(nodes: &[Node], ids: &[String], tabs: &mut HashMap<String, usize>) {
            for node in nodes {
                if node.kind == "tabs"
                    && let Some(i) = node.children.iter().position(|c| ids.contains(&c.id))
                {
                    tabs.insert(node.id.clone(), i);
                }
                reveal(&node.children, ids, tabs);
            }
        }
        reveal(&controls, selection, &mut self.tabs);
        self.request.controls = controls;
    }

    /// Each tabs part's ID, current page and shown pages (child indices).
    fn tab_pages(&self) -> Vec<(String, Option<usize>, Vec<usize>)> {
        fn walk(form: &Form, nodes: &[Node], out: &mut Vec<(String, Option<usize>, Vec<usize>)>) {
            for node in nodes {
                if node.kind == "tabs" && !node.id.is_empty() {
                    let shown = (0..node.children.len())
                        .filter(|&i| form.visible(&node.children[i]))
                        .collect();
                    let current = crate::form_layout::current_tab(form, node);
                    out.push((node.id.clone(), current, shown));
                }
                walk(form, &node.children, out);
            }
        }
        let mut out = vec![];
        walk(self, &self.request.controls, &mut out);
        out
    }

    /// TabBar's `syncPages`: the current page stays while shown, else the
    /// page now in its place (the last one past the end).
    fn keep_tabs(&mut self, before: Vec<(String, Option<usize>, Vec<usize>)>) {
        let after = self.tab_pages();
        for ((id, current, shown), (_, _, now)) in before.into_iter().zip(after) {
            if shown == now || now.is_empty() {
                continue;
            }
            let page = match current.filter(|c| now.contains(c)) {
                Some(c) => c,
                None => {
                    let slot = current.and_then(|c| shown.iter().position(|&i| i == c));
                    now[slot.unwrap_or(0).min(now.len() - 1)]
                }
            };
            self.tabs.insert(id, page);
        }
    }

    fn apply_patches(&mut self, patches: &[Value]) -> Option<String> {
        for patch in patches {
            if let Some(controls) = patch["controls"].as_object() {
                for (id, properties) in controls {
                    let state = self.updates.entry(id.clone()).or_default();
                    if let Some(properties) = properties.as_object() {
                        for (key, value) in properties {
                            state.insert(key.clone(), value.clone());
                        }
                    }
                }
            }
            let ack = &patch["ack"];
            if truthy(ack) {
                let ack = value_number(ack);
                self.pending
                    .retain(|_, (sequence, _)| *sequence as f64 > ack);
            }
            if truthy(&patch["size"]) {
                let size = &patch["size"];
                self.size = Some((value_number(&size[0]), value_number(&size[1])));
            }
            if let Some(title) = patch.get("title") {
                self.title = title.as_str().map(str::to_owned);
            }
            if truthy(&patch["close"]) {
                return self.answer("cancel", "");
            }
        }
        None
    }

    /// The parts shown in the body: buttons go to the footer unless inline.
    pub fn body(&self) -> Vec<&Node> {
        self.request
            .controls
            .iter()
            .filter(|c| self.request.inline_buttons || c.kind != "button")
            .collect()
    }

    /// The footer's buttons, right to left as the Flow lays them out.
    pub fn footer(&self) -> Vec<&Node> {
        if self.request.inline_buttons {
            return vec![];
        }
        self.request
            .controls
            .iter()
            .filter(|c| c.kind == "button")
            .rev()
            .collect()
    }

    /// The window title: a patch's, else the request's, else "Blockwork".
    pub fn window_title(&self) -> String {
        match &self.title {
            Some(title) => title.clone(),
            None if self.request.title.is_empty() => "Blockwork".into(),
            None => self.request.title.clone(),
        }
    }
}

/// JavaScript truthiness.
pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|f| f != 0.0 && !f.is_nan()),
        Value::String(s) => !s.is_empty(),
        _ => true,
    }
}

/// A part's text colour token for its tone.
pub fn tone_color(tone: &str, kind: &str) -> &'static str {
    match tone {
        "muted" => "textDim",
        "accent" => "accent",
        "success" => "running",
        "warning" => "warning",
        "danger" => "danger",
        _ if kind == "caption" => "textDim",
        _ => "text",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(v: Value) -> Node {
        serde_json::from_value(v).unwrap()
    }

    fn live_form() -> Form {
        Form::new(Request::parse(
            &json!({
                "kind": "window", "title": "T", "message": "", "live": true,
                "controls": [
                    {"id": "c1", "kind": "text", "label": "Name", "name": "name", "value": "Ann"},
                    {"id": "c2", "kind": "check", "label": "On", "name": "on", "value": false},
                    {"id": "c3", "kind": "slider", "label": "Level", "name": "level", "value": 40.0},
                    {"id": "c4", "kind": "button", "label": "Save", "close": true},
                    {"id": "c5", "kind": "button", "label": "Apply"}
                ]
            })
            .to_string(),
        ))
    }

    #[test]
    fn size_hints_read_like_window_sizing() {
        assert_eq!(
            specs("w:fill h:fill"),
            Axes {
                w: "fill".into(),
                h: "fill".into()
            }
        );
        assert_eq!(specs("fill").h, "fill");
        assert_eq!(specs("220").w, "220");
        assert_eq!(specs("  W:30%  ").w, "30%");
        assert_eq!(specs("both:2*"), specs("w:2* h:2*"));
        assert_eq!(specs("x:5 :3").w, ":3");
        assert_eq!(percent("30%"), 30.0);
        assert_eq!(percent("130%"), 100.0);
        assert_eq!(percent("abc%"), -1.0);
        assert_eq!(percent("30"), -1.0);
        assert_eq!(pixels("220"), 220.0);
        assert_eq!(pixels("220.5px"), 220.5);
        assert_eq!(pixels("220."), -1.0);
        assert_eq!(pixels("fill"), -1.0);
        assert_eq!(pixels("-3"), -1.0);
        assert_eq!(weight("2*"), 2.0);
        assert_eq!(weight("0*"), -1.0);
        assert_eq!(weight("*"), -1.0);
        assert_eq!(parse_float("1.5.3%"), 1.5);
        assert_eq!(parse_float(".5*"), 0.5);
        assert!(parse_float("x").is_nan());
    }

    #[test]
    fn edits_in_a_live_form_report_at_once_with_a_sequence() {
        let mut form = live_form();
        let name = form.request.controls[0].clone();
        assert_eq!(form.value(&name), json!("Ann"));
        assert_eq!(form.set_value(&name, json!("Ann")), None);
        let line = form.set_value(&name, json!("Bob")).unwrap();
        assert_eq!(
            line,
            r#"{"answer":"change","text":"1","values":{"name":"Bob"}}"#
        );
        assert_eq!(form.value(&name), json!("Bob"));
        let level = form.request.controls[2].clone();
        let line = form.set_value(&level, number(55.0)).unwrap();
        assert_eq!(
            line,
            r#"{"answer":"change","text":"2","values":{"level":55}}"#
        );
        // The daemon acknowledges the first edit; its own value now shows.
        form.apply(&[json!({"ack": "1", "controls": {"c1": {"value": "Bob!"}}})]);
        assert_eq!(form.value(&name), json!("Bob!"));
        assert_eq!(form.value(&level), json!(55));
    }

    #[test]
    fn designer_input_is_local_to_each_part_and_buttons_never_answer() {
        let mut form = live_form();
        form.request.preview = true;
        let first = form.request.controls[0].clone();
        let second = Node {
            id: "other".into(),
            ..first.clone()
        };
        assert_eq!(form.set_value(&first, json!("Test")), None);
        assert_eq!(form.value(&first), "Test");
        assert_eq!(form.value(&second), "Ann");
        assert!(form.pending.is_empty());
        assert_eq!(form.sequence, 0);
        for button in form.request.controls[3..].to_vec() {
            assert_eq!(form.click(&button), None);
            assert!(!form.answered);
        }
    }

    #[test]
    fn buttons_click_or_close_like_qt() {
        let mut form = live_form();
        let apply = form.request.controls[4].clone();
        let save = form.request.controls[3].clone();
        assert_eq!(
            form.click(&apply).unwrap(),
            r#"{"answer":"click","text":"c5","values":{}}"#
        );
        assert!(!form.answered);
        assert_eq!(
            form.click(&save).unwrap(),
            r#"{"answer":"ok","text":"c4","values":{}}"#
        );
        assert!(form.answered);
        assert_eq!(form.answer("cancel", ""), None);
    }

    #[test]
    fn a_form_without_live_updates_sends_every_value() {
        let mut form = Form::new(Request::parse(
            &json!({
                "kind": "window", "title": "", "message": "",
                "controls": [
                    {"kind": "text", "label": "B", "name": "b", "value": "x"},
                    {"kind": "column", "label": "", "children": [
                        {"kind": "choice", "label": "Pick", "name": "a", "options": ["one", "two"]}
                    ]},
                    {"kind": "check", "label": "C", "name": "c"},
                    {"kind": "button", "label": "Go"}
                ]
            })
            .to_string(),
        ));
        let choice = form.request.controls[1].children[0].clone();
        // Nested values only appear once set; a shown choice takes its option.
        assert_eq!(
            form.click(&form.request.controls[3].clone()).unwrap(),
            r#"{"answer":"click","text":"Go","values":{"b":"x","c":null}}"#
        );
        assert_eq!(form.choice_shown(&choice), None);
        assert_eq!(form.value(&choice), json!("one"));
        form.set_value(&form.request.controls[2].clone(), json!(true));
        assert_eq!(
            form.answer("cancel", "").unwrap(),
            r#"{"answer":"cancel","text":"","values":{"a":"one","b":"x","c":true}}"#
        );
    }

    #[test]
    fn patches_set_properties_title_size_and_close() {
        let mut form = live_form();
        let check = form.request.controls[1].clone();
        assert!(form.visible(&check) && form.enabled(&check));
        form.apply(&[
            json!({"controls": {"c2": {"visible": false, "label": "Off"}}, "title": "New"}),
            json!({"size": [500, 300], "controls": {"c2": {"enabled": false}}}),
        ]);
        assert!(!form.visible(&check) && !form.enabled(&check));
        assert_eq!(form.label(&check), "Off");
        assert_eq!(form.window_title(), "New");
        assert_eq!(form.size, Some((500.0, 300.0)));
        let line = form.apply(&[json!({"close": true}), json!({"title": "Later"})]);
        assert_eq!(
            line.unwrap(),
            r#"{"answer":"cancel","text":"","values":{}}"#
        );
        assert_eq!(form.window_title(), "New");
    }

    #[test]
    fn footer_buttons_go_right_to_left_unless_inline() {
        let form = live_form();
        let labels: Vec<_> = form.footer().iter().map(|n| n.label.clone()).collect();
        assert_eq!(labels, ["Apply", "Save"]);
        assert_eq!(form.body().len(), 3);
        let mut inline = live_form();
        inline.request.inline_buttons = true;
        assert!(inline.footer().is_empty());
        assert_eq!(inline.body().len(), 5);
    }

    #[test]
    fn list_and_table_data_parse_like_macro_form_control() {
        let items =
            list_items(r#"["a", {"value": "v", "detail": "d", "icon": "star"}, {"label": ""}, 5]"#);
        assert_eq!(items.len(), 2);
        assert_eq!(items[1].label, "v");
        assert_eq!(items[1].subtitle, "d");
        assert_eq!(items[1].icon, "star");
        assert!(list_items("not json").is_empty());
        let rows = table_rows(r#"[["Name","Score"],["b",2],["a",10.5],"skip",[null,true]]"#);
        assert_eq!(rows.len(), 4);
        assert_eq!(rows[1], ["b", "2"]);
        assert_eq!(rows[2], ["a", "10.5"]);
        assert_eq!(rows[3], ["", "true"]);
        assert_eq!(value_rows(&json!(r#"[["h"],["x"]]"#)).len(), 2);
        assert!(value_rows(&json!(5)).is_empty());
        assert_eq!(
            chart_numbers(&json!("[1, -2, \"3\", 4.5, null]")),
            [1.0, -2.0, 4.5]
        );
    }

    #[test]
    fn tables_sort_numbers_and_text_naturally() {
        let rows: Vec<Vec<String>> = [["n", "s"], ["10", "item10"], ["9", "Item9"], ["", "item1"]]
            .iter()
            .map(|r| r.iter().map(|s| s.to_string()).collect())
            .collect();
        let by = |sort| {
            sorted_body(&rows, sort)
                .iter()
                .map(|r| r[1].clone())
                .collect::<Vec<_>>()
        };
        assert_eq!(by(None), ["item10", "Item9", "item1"]);
        assert_eq!(by(Some((1, true))), ["item1", "Item9", "item10"]);
        assert_eq!(by(Some((1, false))), ["item10", "Item9", "item1"]);
        // A blank cell compares as text, before the numbers.
        assert_eq!(by(Some((0, true))), ["item1", "Item9", "item10"]);
        assert_eq!(next_sort(None, 2), Some((2, true)));
        assert_eq!(next_sort(Some((2, true)), 2), Some((2, false)));
        assert_eq!(next_sort(Some((2, false)), 1), Some((1, true)));
    }

    #[test]
    fn a_picked_row_round_trips_through_selection() {
        let header = vec!["Name".to_string(), "Score".to_string()];
        let row = vec!["Ann".to_string(), "3".to_string()];
        let picked = picked_row(&header, &row);
        assert_eq!(picked, r#"{"Name":"Ann","Score":"3"}"#);
        assert!(row_selected(&picked, &header, &row));
        assert!(!row_selected(&picked, &header, &["Bob".into(), "3".into()]));
        assert!(row_selected(r#"["Ann","3"]"#, &header, &row));
        assert!(!row_selected("", &header, &row));
        assert!(!row_selected("junk", &header, &row));
        // Keys keep the header's order, not sorted.
        let picked = picked_row(&["b".into(), "a".into()], &["1".into()]);
        assert_eq!(picked, r#"{"b":"1","a":""}"#);
    }

    #[test]
    fn values_print_as_qt_prints_them() {
        assert_eq!(js_number(3.0), "3");
        assert_eq!(js_number(-0.0), "0");
        assert_eq!(js_number(2.5), "2.5");
        assert_eq!(js_string(&json!([1, null, "a"])), "1,,a");
        assert_eq!(text_of(&Value::Null), "");
        assert_eq!(value_number(&json!(" 42 ")), 42.0);
        assert!(value_number(&json!("4x")).is_nan());
        assert_eq!(
            values_line("ok", "c1", &json!({"z": 1.0, "a": {"y": 2.5, "b": true}})),
            r#"{"answer":"ok","text":"c1","values":{"a":{"b":true,"y":2.5},"z":1}}"#
        );
        assert_eq!(finish_line("yes", ""), r#"{"answer":"yes","text":""}"#);
        assert!(is_final(&finish_line("cancel", "")));
        assert!(!is_final(r#"{"answer":"click"}"#));
        assert!(strict_eq(&json!(1), &json!(1.0)));
        assert!(!strict_eq(&json!("1"), &json!(1)));
        assert!(!strict_eq(&json!([]), &json!([])));
    }

    #[test]
    fn images_need_a_known_data_url() {
        let png = image_data(&json!("data:image/png;base64,iVBORw0KGgo=")).unwrap();
        assert_eq!(png.0, "png");
        assert_eq!(&png.1[..4], b"\x89PNG");
        assert!(image_data(&json!("data:image/gif;base64,R0lG")).is_none());
        assert!(image_data(&json!("data:image/png;base64,a b")).is_none());
        assert!(image_data(&json!("http://x/y.png")).is_none());
    }

    #[test]
    fn missing_ids_and_null_properties_fall_back() {
        let mut form = live_form();
        let n = node(json!({"kind": "note", "label": "Hi", "tone": "muted"}));
        assert!(form.properties(&n).is_empty());
        assert_eq!(tone_color(&form.text(&n, "tone"), &n.kind), "textDim");
        form.apply(&[json!({"controls": {"c1": {"label": null}}})]);
        assert_eq!(form.label(&form.request.controls[0].clone()), "Name");
        let bad = Request::parse("{");
        assert_eq!(bad.kind(), "message");
    }
}
