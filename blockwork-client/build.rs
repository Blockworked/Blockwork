use serde::Deserialize;
use std::{collections::BTreeMap, path::Path};

// The Qt build's completeness counts, so both frontends show the same percentages.
#[path = "../blockwork-qt/build_support/translations.rs"]
mod translation_catalogs;

#[derive(Deserialize)]
struct Catalog {
    #[serde(rename = "context", default)]
    contexts: Vec<Context>,
}

#[derive(Deserialize)]
struct Context {
    name: String,
    #[serde(rename = "message", default)]
    messages: Vec<Message>,
}

#[derive(Deserialize)]
struct Message {
    source: String,
    #[serde(default)]
    comment: String,
    translation: Option<Translation>,
}

#[derive(Deserialize)]
struct Translation {
    #[serde(rename = "@type", default)]
    status: String,
    #[serde(rename = "$text", default)]
    text: String,
    #[serde(rename = "numerusform", default)]
    forms: Vec<String>,
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let source = Path::new("../blockwork-qt/i18n");
    println!("cargo:rerun-if-changed={}", source.display());
    if std::env::var_os("CARGO_FEATURE_DESKTOP").is_none() {
        return Ok(());
    }
    let mut catalogs = BTreeMap::new();
    for entry in source.read_dir()? {
        let path = entry?.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("ts") {
            continue;
        }
        let Some(locale) = path
            .file_stem()
            .and_then(|name| name.to_str())
            .and_then(|name| name.strip_prefix("qml_"))
        else {
            continue;
        };
        let catalog: Catalog = quick_xml::de::from_str(&std::fs::read_to_string(&path)?)
            .map_err(|error| format!("{}: {error}", path.display()))?;
        let mut messages = BTreeMap::new();
        for ctx in catalog.contexts {
            let mut translated = BTreeMap::new();
            for message in ctx.messages {
                let Some(translation) = message.translation else {
                    continue;
                };
                if matches!(translation.status.as_str(), "obsolete" | "vanished") {
                    continue;
                }
                let forms = if translation.forms.is_empty() {
                    vec![translation.text]
                } else {
                    translation.forms
                };
                if forms.iter().any(|form| form.trim().is_empty()) {
                    continue;
                }
                translated
                    .entry(message.source)
                    .or_insert_with(BTreeMap::new)
                    .insert(message.comment, forms);
            }
            messages.insert(ctx.name, translated);
        }
        catalogs.insert(locale.to_owned(), messages);
    }
    let out_dir = std::path::PathBuf::from(std::env::var_os("OUT_DIR").unwrap());
    std::fs::write(
        out_dir.join("languages.json"),
        translation_catalogs::metadata(source).to_string(),
    )?;
    let output = out_dir.join("translations.json");
    serde_json::to_writer(
        std::io::BufWriter::new(std::fs::File::create(output)?),
        &catalogs,
    )?;
    Ok(())
}
