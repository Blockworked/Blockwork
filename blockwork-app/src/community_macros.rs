//! Browsing Community macros and verifying the exact release before import.
use blockwork_core::config::persistence::{ImportFile, parse_import_value};
use blockwork_core::input::value::Value as BlockValue;
use blockwork_core::macros::{InstructionKind, MacroSettings, migrate};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};

const PATH: &str = "/api/catalog/v1/macros";
const MAX_MACRO_BYTES: u64 = 256 * 1024;

#[derive(Deserialize, Serialize, PartialEq)]
#[serde(tag = "kind", rename_all = "snake_case")]
enum PreviewBlock {
    WhenRan,
    Wait { milliseconds: f64 },
    Log { message: String },
}

#[derive(Deserialize)]
pub(crate) struct Release {
    kind: String,
    slug: String,
    version: String,
    sha256: String,
    byte_length: u64,
    metadata: Metadata,
}

#[derive(Deserialize)]
struct Metadata {
    name: String,
    description: String,
    format_version: u64,
    triggers: Vec<String>,
    preview: Vec<Vec<PreviewBlock>>,
    permissions: Vec<String>,
    dependencies: Vec<String>,
}

fn safe_identity(slug: &str, version: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 64
        && slug.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
        && version.split('.').count() == 3
        && version.split('.').all(|part| {
            !part.is_empty()
                && part.len() <= 6
                && (part == "0" || !part.starts_with('0'))
                && part.bytes().all(|c| c.is_ascii_digit())
        })
}

pub(crate) fn browse(query: String, page: u32) -> Result<Value, String> {
    let query: String = query.chars().take(100).collect();
    let query = super::community::percent_encode(&query);
    super::community::call("GET", &format!("{PATH}?q={query}&page={page}"), None, false)
}

pub(crate) fn detail(slug: &str) -> Result<Value, String> {
    if !safe_identity(slug, "0.0.0") {
        return Err(
            "This macro listing name isn't valid: pick the macro from the Community list again"
                .into(),
        );
    }
    super::community::call("GET", &format!("{PATH}/{slug}"), None, false)
}

pub(crate) fn version(slug: &str, version: &str) -> Result<Value, String> {
    if !safe_identity(slug, version) {
        return Err(
            "This macro version isn't valid: pick a version from the macro's listing".into(),
        );
    }
    super::community::call(
        "GET",
        &format!("{PATH}/{slug}/versions/{version}"),
        None,
        false,
    )
}

pub(crate) fn fetch_import(release: Release) -> Result<ImportFile, String> {
    if release.kind != "macro"
        || !safe_identity(&release.slug, &release.version)
        || release.byte_length == 0
        || release.byte_length > MAX_MACRO_BYTES
        || release.sha256.len() != 64
        || !release
            .sha256
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    {
        return Err("This macro release isn't valid: open the macro's listing again".into());
    }
    let url = format!(
        "{}{PATH}/{}/versions/{}/download",
        super::community::site(),
        release.slug,
        release.version
    );
    let (status, bytes) = blockwork_core::http::send(
        "GET",
        &url,
        &[("Accept", "application/octet-stream")],
        None,
        MAX_MACRO_BYTES,
    )
    .map_err(|_| "Couldn't download the macro: check your connection and try again".to_string())?;
    if status != 200 {
        return Err(
            "This macro version is unavailable: pick another version or try again later".into(),
        );
    }
    verify_import(&release, &bytes)
}

fn verify_import(release: &Release, bytes: &[u8]) -> Result<ImportFile, String> {
    if bytes.len() as u64 != release.byte_length
        || format!("{:x}", Sha256::digest(bytes)) != release.sha256
    {
        return Err("The downloaded macro failed its checksum: try the download again".into());
    }
    let mismatch = || {
        "The macro file doesn't match its Community preview: report it on the Community site"
            .to_string()
    };
    let raw: Value = serde_json::from_slice(bytes).map_err(|_| mismatch())?;
    let meta = &release.metadata;
    if raw.get("blockwork_bundle").is_some()
        || raw.get("format_version").and_then(Value::as_u64) != Some(meta.format_version)
        || meta.format_version != migrate::FORMAT_VERSION
    {
        return Err("This macro uses a file format this Blockwork can't read: update Blockwork and try again".into());
    }
    let file = parse_import_value(raw).map_err(|_| mismatch())?;
    let [mac] = file.macros.as_slice() else {
        return Err(mismatch());
    };
    if !file.notes.is_empty()
        || mac.name != meta.name
        || mac.description != meta.description
        || mac.settings != MacroSettings::default()
        || mac.speed_multiplier != 1.0
        || mac.recording_target.is_some()
        || !mac.signals.is_empty()
        || !mac.floating_values.is_empty()
        || !mac.comments.is_empty()
        || !mac.variables.is_empty()
        || !mac.lists.is_empty()
        || !mac.dicts.is_empty()
        || !mac.block_defs.is_empty()
        || !meta.permissions.is_empty()
        || !meta.dependencies.is_empty()
        || !blockwork_core::capabilities::macro_capabilities(mac).is_empty()
        || meta.triggers != ["manual"]
    {
        return Err(mismatch());
    }
    let preview: Option<Vec<Vec<_>>> = mac
        .strands
        .iter()
        .map(|strand| {
            strand
                .instructions
                .iter()
                .enumerate()
                .map(|(index, block)| match (&block.kind, index) {
                    (InstructionKind::WhenRan, 0) => Some(PreviewBlock::WhenRan),
                    (InstructionKind::Wait(BlockValue::Number { value }), 1..) => {
                        Some(PreviewBlock::Wait {
                            milliseconds: *value,
                        })
                    }
                    (InstructionKind::Log(BlockValue::Text { value }), 1..) => {
                        Some(PreviewBlock::Log {
                            message: value.clone(),
                        })
                    }
                    _ => None,
                })
                .collect()
        })
        .collect();
    if preview.as_ref() != Some(&meta.preview) {
        return Err(mismatch());
    }
    Ok(file)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Backend;
    use blockwork_core::config::{self, MacroFiles};
    use serde_json::json;

    #[test]
    fn verifies_native_export_and_rejects_tampered_bytes_or_preview() {
        use blockwork_core::macros::{Instruction, Macro};
        let mac = Macro::new(
            "Fixture".into(),
            "".into(),
            vec![Instruction::new(InstructionKind::Wait(BlockValue::number(
                250.0,
            )))],
        );
        let bytes = serde_json::to_vec(&migrate::to_value(&mac).unwrap()).unwrap();
        let mut release = serde_json::from_value::<Release>(json!({
            "kind": "macro", "slug": "fixture", "version": "1.0.0",
            "sha256": format!("{:x}", Sha256::digest(&bytes)), "byte_length": bytes.len(),
            "metadata": {
                "name": "Fixture", "description": "", "format_version": migrate::FORMAT_VERSION,
                "triggers": ["manual"], "permissions": [], "dependencies": [],
                "preview": [[{"kind": "when_ran"}, {"kind": "wait", "milliseconds": 250}]]
            },
        }))
        .unwrap();
        let verified = verify_import(&release, &bytes).unwrap();
        assert_eq!(verified.macros, [mac]);
        let mut tampered = bytes.clone();
        tampered[0] = b'[';
        assert!(
            verify_import(&release, &tampered)
                .err()
                .unwrap()
                .contains("checksum")
        );
        release.metadata.preview[0][1] = PreviewBlock::Wait {
            milliseconds: 100.0,
        };
        assert!(
            verify_import(&release, &bytes)
                .err()
                .unwrap()
                .contains("preview")
        );
    }

    #[tokio::test]
    #[ignore = "requires the local Community Worker fixture"]
    async fn worker_catalog_import_reopens_an_editable_copy() {
        let site = super::super::community::site();
        assert!(site.starts_with("http://127.0.0.1:"));
        let dir = std::env::temp_dir().join(format!("community-macros-{}", uuid::Uuid::new_v4()));
        let backend = Backend::for_tests(dir.clone());

        let listed = backend
            .dispatch("community_macros", json!({"query": "First run", "page": 1}))
            .await
            .unwrap();
        assert_eq!(listed["items"][0]["version"], "1.1.0");
        let detail = backend
            .dispatch("community_macro_detail", json!({"slug": "first-run"}))
            .await
            .unwrap();
        assert_eq!(detail["versions"], json!(["1.1.0", "1.0.0"]));
        let release = backend
            .dispatch(
                "community_macro_version",
                json!({"slug": "first-run", "version": "1.0.0"}),
            )
            .await
            .unwrap();
        assert_eq!(release["metadata"]["preview"][0][3]["message"], "Finished");
        let args = json!({"release": release});
        backend
            .dispatch("community_macro_review", args.clone())
            .await
            .unwrap();
        assert!(config::get_macros_from_config().is_empty());
        let review = backend
            .state
            .lock()
            .unwrap()
            .pending_import
            .as_ref()
            .unwrap()
            .1
            .clone();
        assert_eq!(review.macros, ["First run"]);
        assert!(review.capabilities.is_empty());
        backend
            .dispatch("cancel_import_macro", Value::Null)
            .await
            .unwrap();
        assert!(config::get_macros_from_config().is_empty());

        backend
            .dispatch("community_macro_review", args.clone())
            .await
            .unwrap();
        let ids = backend
            .dispatch(
                "confirm_import_macro",
                json!({"keepSettings": {}, "allow": []}),
            )
            .await
            .unwrap();
        let id = ids[0].as_str().unwrap();
        assert_ne!(id, "community-starter");
        let mut saved = config::get_macros_from_config().pop().unwrap();
        assert_eq!(saved.id, id);
        assert_eq!(saved.name, "First run");
        assert_eq!(
            saved.strands[0].instructions[3].kind,
            InstructionKind::Log(BlockValue::text("Finished"))
        );
        saved.name = "My edited copy".into();
        saved.save().unwrap();

        backend
            .dispatch("community_macro_review", args)
            .await
            .unwrap();
        backend
            .dispatch(
                "confirm_import_macro",
                json!({"keepSettings": {}, "allow": []}),
            )
            .await
            .unwrap();
        let reopened = config::get_macros_from_config();
        assert_eq!(reopened.len(), 2);
        assert!(
            reopened
                .iter()
                .any(|mac| mac.id == id && mac.name == "My edited copy")
        );
        assert!(
            reopened
                .iter()
                .any(|mac| mac.id != id && mac.name == "First run")
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
