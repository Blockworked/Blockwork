use std::collections::HashMap;

use blockstitch_gpui::canvas::{CanvasEvent, Document, TrashEdit};
use blockstitch_view::{
    drag::Edit,
    menus::Sent,
    palette::{Config, SectionSpec},
    palette_drag::PaletteEdit,
    rows::Registry,
    value_drag::ValueEdit,
};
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

pub fn palette_config(registry: &Registry, record: &Value, locale: &str) -> Config {
    let prefabs: HashMap<String, Value> = CATALOG
        .prefabs
        .iter()
        .filter_map(|(name, prefab)| {
            // Only offer rows the canvas can render and prefabs with resolved defaults.
            if registry.row(name).is_none() {
                return None;
            }
            let mut prefab = prefab.clone();
            materialize(&mut prefab, locale, &[], &[]);
            if has_directive(&prefab) {
                return None;
            }
            prefab["type"] = name.clone().into();
            Some((name.clone(), prefab))
        })
        .collect();
    let sections: Vec<SectionSpec> = CATALOG
        .palette_sections
        .iter()
        .filter_map(|section| {
            let items: Vec<_> = section
                .items
                .iter()
                .filter(|name| prefabs.contains_key(*name))
                .cloned()
                .collect();
            (!items.is_empty()).then(|| SectionSpec {
                category: section.category.clone(),
                title: translate(locale, "BlockCatalog", &section.title.source).to_owned(),
                items,
                ..Default::default()
            })
        })
        .collect();
    Config {
        instruction_types: sections
            .iter()
            .flat_map(|section| section.items.iter().cloned())
            .collect(),
        sections,
        sections_list_blocks: true,
        variables: array(record, "variables").unwrap_or_default(),
        block_definitions: array(record, "block_defs").unwrap_or_default(),
        prefabs,
        ..Default::default()
    }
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

pub fn command(event: &CanvasEvent, record: &Value) -> Option<(&'static str, Value)> {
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
        CanvasEvent::Palette(PaletteEdit::InsertInstruction {
            strand_id,
            path,
            instruction,
            target_y,
            variable_to_create,
        }) => (
            "add_instruction",
            json!({"strandId":strand_id,"path":path,"instruction":instruction,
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
                "instruction":instruction,"variableToCreate":variable_to_create}),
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
    fn wait_palette_drop_produces_a_daemon_add_strand() {
        let registry = registry("en", &[], &[]);
        let config = palette_config(&registry, &json!({}), "en");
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
        let (name, args) = command(&event, &Value::Null).unwrap();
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
            command(&event, &record),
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
        let (command, args) = super::command(&event, &Value::Null).unwrap();
        assert_eq!(command, "move_strand");
        assert_eq!(args, json!({"strandId":"start","x":-12,"y":24}));
        assert_eq!(args["x"].as_i64(), Some(-12));
    }
}
