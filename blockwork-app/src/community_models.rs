//! Browsing Community detection models and installing an exact, verified version.
use blockwork_core::detect::models;
use blockwork_core::detect::onnx::OnnxDetector;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::fs;
use std::path::Path;
use uuid::Uuid;

const PATH: &str = "/api/catalog/v1/models";
const MAX_MODEL_BYTES: u64 = 64 * 1024 * 1024;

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
    labels: Vec<String>,
    input_size: u32,
}

fn safe_slug(slug: &str) -> bool {
    !slug.is_empty()
        && slug.len() <= 64
        && slug.split('-').all(|part| {
            !part.is_empty()
                && part
                    .bytes()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
        })
}

fn safe_version(version: &str) -> bool {
    version.split('.').count() == 3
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
    if !safe_slug(slug) {
        return Err(
            "This model listing name isn't valid: pick the model from the Community list again"
                .into(),
        );
    }
    super::community::call("GET", &format!("{PATH}/{slug}"), None, false)
}

pub(crate) fn version(slug: &str, version: &str) -> Result<Value, String> {
    if !safe_slug(slug) || !safe_version(version) {
        return Err(
            "This model version isn't valid: pick a version from the model's listing".into(),
        );
    }
    super::community::call(
        "GET",
        &format!("{PATH}/{slug}/versions/{version}"),
        None,
        false,
    )
}

fn check_release(release: &Release) -> Result<(), String> {
    let hex = release.sha256.len() == 64
        && release
            .sha256
            .bytes()
            .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c));
    if release.kind != "model"
        || !safe_slug(&release.slug)
        || !safe_version(&release.version)
        || release.byte_length == 0
        || release.byte_length > MAX_MODEL_BYTES
        || !hex
        || release.metadata.labels.is_empty()
    {
        return Err("This model release isn't valid: open the model's listing again".into());
    }
    Ok(())
}

/// Downloads the exact release and installs it as `<slug>` in the models folder.
pub(crate) fn install(release: Release) -> Result<Value, String> {
    check_release(&release)?;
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
        MAX_MODEL_BYTES,
    )
    .map_err(|_| "Couldn't download the model: check your connection and try again".to_string())?;
    if status != 200 {
        return Err(
            "This model version is unavailable: pick another version or try again later".into(),
        );
    }
    install_bytes(&models::models_dir()?, &release, &bytes)
}

fn install_bytes(dir: &Path, release: &Release, bytes: &[u8]) -> Result<Value, String> {
    check_release(release)?;
    if bytes.len() as u64 != release.byte_length
        || format!("{:x}", Sha256::digest(bytes)) != release.sha256
    {
        return Err("The downloaded model failed its checksum: try the download again".into());
    }
    if models::KNOWN.iter().any(|k| k.id == release.slug) {
        return Err(format!(
            "{} is a built-in model's name: install it from the model list instead",
            release.slug
        ));
    }
    fs::create_dir_all(dir).map_err(|e| format!("Couldn't create {}: {e}", dir.display()))?;
    let temp = dir.join(format!(".{}.onnx.part", Uuid::new_v4()));
    let result = (|| {
        fs::write(&temp, bytes).map_err(|e| format!("Couldn't save the model: {e}"))?;
        // Refuse a file Blockwork can't run, or one that finds other things than its listing says.
        let detector = OnnxDetector::load(&temp).map_err(|_| {
            "This model doesn't load in Blockwork: report it on the Community site".to_string()
        })?;
        OnnxDetector::forget(&temp);
        let found = detector.labels();
        if !found.is_empty() && found != release.metadata.labels.as_slice() {
            return Err(
                "The model's labels don't match its Community listing: report it on the Community site"
                    .to_string(),
            );
        }
        let dest = dir.join(format!("{}.onnx", release.slug));
        let about = json!({
            "source": "Blockwork Community",
            "about": if release.metadata.description.is_empty() {
                release.metadata.name.clone()
            } else {
                release.metadata.description.clone()
            },
            "name": release.metadata.name,
            "slug": release.slug,
            "version": release.version,
            "sha256": release.sha256,
            "labels": release.metadata.labels,
            "input_size": release.metadata.input_size,
        });
        let about = serde_json::to_vec_pretty(&about).map_err(|e| e.to_string())?;
        fs::write(dir.join(format!("{}.json", release.slug)), about)
            .map_err(|e| format!("Couldn't save the model details: {e}"))?;
        fs::rename(&temp, &dest).map_err(|e| format!("Couldn't save the model: {e}"))?;
        OnnxDetector::forget(&dest);
        Ok(json!(release.slug))
    })();
    let _ = fs::remove_file(&temp);
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(std::path::PathBuf);
    impl TempDir {
        fn new() -> Self {
            let dir = std::env::temp_dir().join(format!("bw-models-{}", Uuid::new_v4()));
            fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }
        fn path(&self) -> &Path {
            &self.0
        }
    }
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn release(bytes: &[u8], labels: &[&str]) -> Release {
        Release {
            kind: "model".into(),
            slug: "front-doors".into(),
            version: "1.0.0".into(),
            sha256: format!("{:x}", Sha256::digest(bytes)),
            byte_length: bytes.len() as u64,
            metadata: Metadata {
                name: "Front doors".into(),
                description: "Finds doors".into(),
                labels: labels.iter().map(|l| l.to_string()).collect(),
                input_size: 32,
            },
        }
    }

    #[test]
    fn refuses_bad_checksums_and_files_that_dont_load() {
        let dir = TempDir::new();
        let bytes = b"\x08\x07not really a model".to_vec();
        let mut bad = release(&bytes, &["door"]);
        bad.sha256 = "0".repeat(64);
        assert!(
            install_bytes(dir.path(), &bad, &bytes)
                .unwrap_err()
                .contains("checksum")
        );
        let error = install_bytes(dir.path(), &release(&bytes, &["door"]), &bytes).unwrap_err();
        assert!(error.contains("doesn't load"), "{error}");
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
        let mut other = release(&bytes, &["door"]);
        other.kind = "macro".into();
        assert!(install_bytes(dir.path(), &other, &bytes).is_err());
    }

    #[test]
    fn installs_a_verified_model_with_its_details() {
        let dir = TempDir::new();
        let bytes = crate::test_models::yolo_onnx(&["door", "exit sign"]);
        let error =
            install_bytes(dir.path(), &release(&bytes, &["door", "chest"]), &bytes).unwrap_err();
        assert!(error.contains("labels don't match"), "{error}");
        let id =
            install_bytes(dir.path(), &release(&bytes, &["door", "exit sign"]), &bytes).unwrap();
        assert_eq!(id, json!("front-doors"));
        assert_eq!(
            fs::read(dir.path().join("front-doors.onnx")).unwrap(),
            bytes
        );
        let about: Value =
            serde_json::from_slice(&fs::read(dir.path().join("front-doors.json")).unwrap())
                .unwrap();
        assert_eq!(about["version"], "1.0.0");
        assert_eq!(about["labels"], json!(["door", "exit sign"]));
        let names: Vec<_> = fs::read_dir(dir.path())
            .unwrap()
            .map(|e| e.unwrap().file_name().into_string().unwrap())
            .collect();
        assert_eq!(names.len(), 2, "{names:?}");
    }
}
