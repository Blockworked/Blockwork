//! Blockwork's palette and renderer-independent block vocabulary.

use serde::Deserialize;
use serde_json::Value;
use std::{collections::BTreeMap, sync::LazyLock};

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Catalog {
    pub palette_sections: Vec<Section>,
    pub list_instruction_types: Vec<String>,
    pub dict_instruction_types: Vec<String>,
    pub strand_mark: Value,
    pub operators: BTreeMap<String, Value>,
    pub rows: BTreeMap<String, Value>,
    pub icons: BTreeMap<String, String>,
    pub variable_fields: BTreeMap<String, Vec<String>>,
    pub prefabs: BTreeMap<String, Value>,
    pub help: BTreeMap<String, Message>,
    pub titles: BTreeMap<String, Message>,
}

#[derive(Debug, Deserialize)]
pub struct Section {
    pub category: String,
    pub title: Message,
    pub items: Vec<String>,
    #[serde(flatten)]
    pub properties: BTreeMap<String, Value>,
}

#[derive(Debug, Deserialize)]
pub struct Message {
    #[serde(rename = "$tr")]
    pub source: String,
}

pub static CATALOG: LazyLock<Catalog> = LazyLock::new(|| {
    let source = include_str!("../../../blockwork-qt/qml/BlockCatalogData.js");
    let (_, data) = source
        .split_once("var data = ")
        .expect("catalog declaration");
    serde_json::Deserializer::from_str(data)
        .into_iter()
        .next()
        .expect("catalog object")
        .expect("valid catalog data")
});

/// Option sources whose entries depend on the open document or settings.
#[derive(Clone, Copy, Debug, Deserialize, Eq, PartialEq)]
#[serde(rename_all = "snake_case")]
pub enum OptionSource {
    Variables,
    Globals,
    Secrets,
    Lists,
    Dicts,
}

#[derive(Debug, Deserialize)]
#[serde(untagged, deny_unknown_fields)]
pub enum Condition {
    All { all: Vec<Self> },
    Any { any: Vec<Self> },
    Not { not: Box<Self> },
    Instruction { instruction: bool },
    Equal { field: String, eq: Value },
    Greater { field: String, gt: f64 },
    Nonblank { field: String, nonblank: bool },
    Truthy { field: String, truthy: bool },
    State { state: String, truthy: bool },
}

impl Condition {
    pub fn matches(&self, instruction: &Value, state: &Value) -> bool {
        match self {
            Self::All { all } => all.iter().all(|rule| rule.matches(instruction, state)),
            Self::Any { any } => any.iter().any(|rule| rule.matches(instruction, state)),
            Self::Not { not } => !not.matches(instruction, state),
            Self::Instruction {
                instruction: expected,
            } => truthy(instruction) == *expected,
            Self::Equal { field, eq } => field_value(instruction, field) == Some(eq),
            Self::Greater { field, gt } => field_value(instruction, field)
                .and_then(number)
                .is_some_and(|value| value > *gt),
            Self::Nonblank { field, nonblank } => {
                field_value(instruction, field)
                    .and_then(Value::as_str)
                    .is_some_and(|text| !text.trim().is_empty())
                    == *nonblank
            }
            Self::Truthy {
                field,
                truthy: expected,
            } => field_value(instruction, field).is_some_and(truthy) == *expected,
            Self::State {
                state: key,
                truthy: expected,
            } => field_value(state, key).is_some_and(truthy) == *expected,
        }
    }
}

pub fn field_value<'a>(record: &'a Value, path: &str) -> Option<&'a Value> {
    path.split('.')
        .try_fold(record, |value, key| value.get(key))
}

fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.trim().parse().ok())
}

fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(value) => *value,
        Value::Number(value) => value.as_f64().is_some_and(|value| value != 0.0),
        Value::String(value) => !value.is_empty(),
        Value::Array(_) | Value::Object(_) => true,
    }
}
