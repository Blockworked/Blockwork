//! Exports reviewed examples as a YOLO dataset, split by capture session.

use crate::trainer_project::{Project, Review, Split};
use serde::Serialize;
use serde_json::json;
use std::{
    fs,
    path::{Path, PathBuf},
};

/// One exported image and its label lines.
struct Entry {
    id: String,
    split: Split,
    image: PathBuf,
    labels: String,
    record: serde_json::Value,
}

/// What to write, snapshotted under the state lock so copying runs outside it.
pub(crate) struct Plan {
    labels: Vec<String>,
    entries: Vec<Entry>,
    sessions: Vec<serde_json::Value>,
}

#[derive(Debug, Serialize, PartialEq)]
pub(crate) struct Summary {
    pub(crate) folder: PathBuf,
    /// Images per split, in train, val, test order.
    pub(crate) images: [usize; 3],
    pub(crate) sessions: [usize; 3],
    pub(crate) negatives: usize,
    pub(crate) boxes: usize,
}

/// Reviewed examples only. Call [`Project::assign_splits`] first.
pub(crate) fn plan(project: &Project) -> Result<Plan, String> {
    let labels = project.labels();
    let mut entries = Vec::new();
    let mut sessions = Vec::new();
    for sample in project
        .samples()
        .iter()
        .filter(|s| s.review == Review::Reviewed)
    {
        let split = project
            .split_of(&sample.session.id)
            .ok_or("Some sessions have no split yet. Export again.")?;
        let (w, h) = (f64::from(sample.width), f64::from(sample.height));
        let mut lines = String::new();
        for b in &sample.boxes {
            let class = labels
                .iter()
                .position(|l| *l == b.label)
                .ok_or("An example uses a label the project doesn't have. Fix its boxes.")?;
            lines += &format!(
                "{class} {:.6} {:.6} {:.6} {:.6}\n",
                (f64::from(b.x) + f64::from(b.width) / 2.0) / w,
                (f64::from(b.y) + f64::from(b.height) / 2.0) / h,
                f64::from(b.width) / w,
                f64::from(b.height) / h,
            );
        }
        if !sessions
            .iter()
            .any(|s: &serde_json::Value| s["id"] == sample.session.id)
        {
            sessions.push(json!({
                "id": sample.session.id,
                "split": split,
                "app": sample.session.window.app,
                "armed_at": sample.session.armed_at,
            }));
        }
        entries.push(Entry {
            id: sample.id.clone(),
            split,
            image: project.image_path(sample),
            labels: lines,
            record: json!({
                "id": sample.id,
                "split": split,
                "session": sample.session.id,
                "captured_at": sample.captured_at,
                "negative": sample.boxes.is_empty(),
                "boxes": sample.boxes.len(),
                "width": sample.width,
                "height": sample.height,
                "scale": sample.scale,
                "origin": sample.origin,
            }),
        });
    }
    entries.sort_by(|a, b| a.split.cmp(&b.split).then(a.id.cmp(&b.id)));
    sessions.sort_by(|a, b| {
        a["split"]
            .as_str()
            .cmp(&b["split"].as_str())
            .then(a["id"].as_str().cmp(&b["id"].as_str()))
    });
    for split in Split::ALL {
        if !entries.iter().any(|e| e.split == split) {
            return Err(format!(
                "The {} split has no reviewed examples: review examples from at least three capture sessions (disarm and arm again to start a new session).",
                split.name()
            ));
        }
    }
    Ok(Plan {
        labels: labels.to_vec(),
        entries,
        sessions,
    })
}

const OUTPUTS: [&str; 4] = ["images", "labels", "data.yaml", "export.json"];

/// Writes the plan into `folder`, which must be empty. Removes what it wrote on failure.
pub(crate) fn write(plan: &Plan, folder: &Path) -> Result<Summary, String> {
    let folder = fs::canonicalize(folder).map_err(|e| format!("Couldn't open the folder. {e}"))?;
    let empty = fs::read_dir(&folder)
        .map_err(|e| format!("Couldn't open the folder. {e}"))?
        .next()
        .is_none();
    if !empty {
        return Err("The folder isn't empty: choose an empty folder for the dataset.".into());
    }
    let result = write_into(plan, &folder);
    if result.is_err() {
        for name in OUTPUTS {
            let path = folder.join(name);
            let _ = fs::remove_dir_all(&path).or_else(|_| fs::remove_file(&path));
        }
    }
    result
}

/// Writes over Blockwork's own export, keeping unrelated files (training
/// runs) in the folder.
pub(crate) fn rewrite(plan: &Plan, folder: &Path) -> Result<Summary, String> {
    fs::create_dir_all(folder).map_err(|e| format!("Couldn't create {}. {e}", folder.display()))?;
    for name in OUTPUTS {
        let path = folder.join(name);
        let _ = fs::remove_dir_all(&path).or_else(|_| fs::remove_file(&path));
    }
    write_into(plan, folder)
}

fn write_into(plan: &Plan, folder: &Path) -> Result<Summary, String> {
    let save = |path: &Path, bytes: &[u8]| {
        fs::write(path, bytes).map_err(|e| format!("Couldn't write {}. {e}", path.display()))
    };
    for kind in ["images", "labels"] {
        for split in Split::ALL {
            let dir = folder.join(kind).join(split.name());
            fs::create_dir_all(&dir)
                .map_err(|e| format!("Couldn't create {}. {e}", dir.display()))?;
        }
    }
    let mut summary = Summary {
        folder: folder.to_path_buf(),
        images: [0; 3],
        sessions: [0; 3],
        negatives: 0,
        boxes: 0,
    };
    for entry in &plan.entries {
        let split = entry.split.name();
        let image = folder
            .join("images")
            .join(split)
            .join(format!("{}.png", entry.id));
        fs::copy(&entry.image, &image)
            .map_err(|e| format!("Couldn't copy {}. {e}", entry.image.display()))?;
        let labels = folder
            .join("labels")
            .join(split)
            .join(format!("{}.txt", entry.id));
        save(&labels, entry.labels.as_bytes())?;
        summary.images[entry.split as usize] += 1;
        summary.boxes += entry.labels.lines().count();
        summary.negatives += usize::from(entry.labels.is_empty());
    }
    for session in &plan.sessions {
        if let Some(split) = Split::ALL
            .into_iter()
            .find(|s| session["split"] == s.name())
        {
            summary.sessions[split as usize] += 1;
        }
    }
    let quote = |text: &str| serde_json::to_string(text).unwrap_or_default();
    let mut yaml = format!(
        "# Exported by Blockwork's detector trainer. Each capture session is in one split only.\n\
         # Train: yolo detect train data=data.yaml model=yolov8n.pt imgsz=640\n\
         path: {}\ntrain: images/train\nval: images/val\ntest: images/test\nnc: {}\nnames:\n",
        quote(&folder.to_string_lossy()),
        plan.labels.len()
    );
    for (i, label) in plan.labels.iter().enumerate() {
        yaml += &format!("  {i}: {}\n", quote(label));
    }
    save(&folder.join("data.yaml"), yaml.as_bytes())?;
    let records: Vec<_> = plan.entries.iter().map(|e| &e.record).collect();
    let manifest = json!({
        "format": 1,
        "labels": plan.labels,
        "sessions": plan.sessions,
        "samples": records,
    });
    let bytes = serde_json::to_vec_pretty(&manifest).map_err(|e| e.to_string())?;
    save(&folder.join("export.json"), &bytes)?;
    Ok(summary)
}
