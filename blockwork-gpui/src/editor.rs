use std::collections::HashMap;

use blockstitch_gpui::canvas::{CanvasEvent, Document};
use blockstitch_view::{drag::Edit, menus::Sent, rows::Registry, value_drag::ValueEdit};
use blockwork_client::{catalog::CATALOG, i18n::translate};
use serde_json::{Value, json};

pub fn document(record: &Value) -> serde_json::Result<Document> {
    Ok(Document {
        strands: array(record, "strands")?,
        comments: array(record, "comments")?,
        floating: array(record, "floating_values")?,
        variables: array(record, "variables")?,
        lists: array::<Value>(record, "lists")?
            .iter()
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
        serde_json::from_value(value.clone())
    }
}

pub fn registry(locale: &str, globals: &[String], secrets: &[String]) -> Registry {
    let mut registry = Registry::default();
    registry.register_rows(
        CATALOG
            .rows
            .iter()
            .filter_map(|(name, row)| {
                let mut row = row.clone();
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

fn choices(names: &[String]) -> Vec<Value> {
    names
        .iter()
        .map(|name| json!({"value":name,"label":name}))
        .collect()
}

pub fn command(event: &CanvasEvent) -> Option<(&'static str, Value)> {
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
        CanvasEvent::InstructionEdited(edit) => (
            "edit_instruction",
            json!({"strandId":edit.strand,"path":edit.path,"instruction":edit.instruction}),
        ),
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
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canvas_uses_the_shared_wait_row() {
        let registry = registry("en", &[], &[]);
        assert!(registry.row("Wait").is_some());
        assert!(registry.operator("GlobalVariable").is_some());
    }

    #[test]
    fn strand_coordinates_use_the_daemons_integer_wire_format() {
        let event = CanvasEvent::Edit(Edit::StrandMoved {
            strand: "start".into(),
            x: -12.0,
            y: 24.0,
        });
        let (command, args) = super::command(&event).unwrap();
        assert_eq!(command, "move_strand");
        assert_eq!(args, json!({"strandId":"start","x":-12,"y":24}));
        assert_eq!(args["x"].as_i64(), Some(-12));
    }
}
