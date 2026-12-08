//! Local detector project storage and image-space annotations.

use blockwork_core::{
    screen::{Rect, Shot},
    window::CaptureWindow,
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    collections::BTreeMap,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};
use uuid::Uuid;

const MANIFEST: &str = "detector-project.json";
const SAMPLES: &str = "detector-samples";
const IMAGE: &str = "frame.png";
const METADATA: &str = "sample.json";
const RECENT: &str = ".recent-projects.json";
const RECENT_LIMIT: usize = 24;
const FORMAT_VERSION: u32 = 1;

#[derive(Clone, Serialize, Deserialize)]
struct Manifest {
    version: u32,
    /// Shown in the project list; defaults to the labels for older projects.
    #[serde(default)]
    name: String,
    labels: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    capture_region: Option<Rect>,
    /// Each reviewed example's split, from the last export.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    splits: BTreeMap<String, Split>,
}

fn valid_capture_region(r: Rect) -> bool {
    r.x.is_finite()
        && r.y.is_finite()
        && r.width.is_finite()
        && r.height.is_finite()
        && r.x >= 0.0
        && r.y >= 0.0
        && r.width >= 1.0
        && r.height >= 1.0
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Split {
    Train,
    Val,
    Test,
}

impl Split {
    pub(crate) const ALL: [Split; 3] = [Split::Train, Split::Val, Split::Test];

    pub(crate) fn name(self) -> &'static str {
        match self {
            Split::Train => "train",
            Split::Val => "val",
            Split::Test => "test",
        }
    }

    /// The newest examples become test, the ones before them validation.
    /// Returns counts for train and val; the rest go to test.
    fn counts(total: usize) -> (usize, usize) {
        if total < 3 {
            return (total, 0);
        }
        let tenth = ((total as f64 * 0.1).round() as usize).max(1);
        let test = tenth.min(total - 2);
        let val = tenth.min(total - test - 1);
        (total - test - val, val)
    }
}

pub(crate) struct Project {
    root: PathBuf,
    manifest: Manifest,
    samples: Vec<Sample>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Session {
    pub(crate) id: String,
    pub(crate) armed_at: DateTime<Utc>,
    pub(crate) window: CaptureWindow,
}

#[derive(Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Review {
    Queued,
    Reviewed,
    Discarded,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct BoxLabel {
    pub(crate) label: String,
    pub(crate) x: u32,
    pub(crate) y: u32,
    pub(crate) width: u32,
    pub(crate) height: u32,
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct Sample {
    pub(crate) id: String,
    pub(crate) session: Session,
    pub(crate) captured_at: DateTime<Utc>,
    pub(crate) origin: (f64, f64),
    pub(crate) scale: f64,
    pub(crate) width: u32,
    pub(crate) height: u32,
    pub(crate) intended_negative: bool,
    pub(crate) review: Review,
    pub(crate) boxes: Vec<BoxLabel>,
}

#[derive(Serialize)]
pub(crate) struct View<'a> {
    path: &'a Path,
    /// Where training exports the dataset when no folder is chosen.
    dataset_folder: PathBuf,
    labels: &'a [String],
    capture_region: Option<Rect>,
    splits: &'a BTreeMap<String, Split>,
    samples: Vec<SampleView<'a>>,
}

#[derive(Serialize)]
struct SampleView<'a> {
    #[serde(flatten)]
    sample: &'a Sample,
    image_path: PathBuf,
}

/// One row of the trainer's project list.
#[derive(Serialize)]
pub(crate) struct Summary {
    pub(crate) path: PathBuf,
    pub(crate) name: String,
    pub(crate) title: String,
    pub(crate) labels: Vec<String>,
    pub(crate) samples: usize,
    pub(crate) reviewed: usize,
    /// Manifest change time in Unix milliseconds, so the list can sort and
    /// show when a project was last worked on.
    pub(crate) modified: Option<u64>,
    pub(crate) error: Option<String>,
}

#[derive(Default, Serialize, Deserialize)]
struct Recent {
    #[serde(default)]
    paths: Vec<PathBuf>,
}

fn summarize(path: &Path) -> Summary {
    let root = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let name = root
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let manifest_path = root.join(MANIFEST);
    let modified = fs::metadata(&manifest_path)
        .and_then(|metadata| metadata.modified())
        .ok()
        .and_then(|time| time.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|since| since.as_millis() as u64);
    let invalid = |error: String| Summary {
        path: root.clone(),
        name: name.clone(),
        title: name.clone(),
        labels: Vec::new(),
        samples: 0,
        reviewed: 0,
        modified,
        error: Some(error),
    };
    let manifest: Manifest = match read_json::<Manifest>(&manifest_path) {
        Ok(manifest) if manifest.version == FORMAT_VERSION && valid_labels(&manifest.labels) => {
            manifest
        }
        Ok(_) => {
            return invalid(
                "This detector project has an unsupported format or invalid labels.".into(),
            );
        }
        Err(error) => return invalid(error),
    };
    let mut samples = 0;
    let mut reviewed = 0;
    if let Ok(entries) = fs::read_dir(root.join(SAMPLES)) {
        for entry in entries.flatten() {
            if !entry
                .file_name()
                .to_str()
                .is_some_and(|id| Uuid::parse_str(id).is_ok())
            {
                continue;
            }
            samples += 1;
            if read_json::<Sample>(&entry.path().join(METADATA))
                .is_ok_and(|sample| sample.review == Review::Reviewed)
            {
                reviewed += 1;
            }
        }
    }
    let title = if !manifest.name.trim().is_empty() {
        manifest.name.trim().to_owned()
    } else if !manifest.labels.is_empty() {
        manifest.labels.join(", ")
    } else {
        name.clone()
    };
    Summary {
        path: root,
        name,
        title,
        labels: manifest.labels,
        samples,
        reviewed,
        modified,
        error: None,
    }
}

fn read_json<T: DeserializeOwned>(path: &Path) -> Result<T, String> {
    let bytes = fs::read(path).map_err(|e| format!("Couldn't read {}. {e}", path.display()))?;
    serde_json::from_slice(&bytes).map_err(|e| format!("Couldn't read {}. {e}", path.display()))
}

fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let result = (|| {
        let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
        file.write_all(bytes)?;
        file.sync_all()
    })();
    result.map_err(|e: std::io::Error| format!("Couldn't save {}. {e}", path.display()))
}

fn write_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(value).map_err(|e| e.to_string())?;
    let temp = path.with_file_name(format!(".{}.tmp", Uuid::new_v4()));
    let result = write_new(&temp, &bytes).and_then(|()| {
        fs::rename(&temp, path).map_err(|e| format!("Couldn't save {}. {e}", path.display()))
    });
    if result.is_err() {
        let _ = fs::remove_file(&temp);
    }
    result
}

fn valid_labels(labels: &[String]) -> bool {
    !labels.is_empty()
        && labels.iter().enumerate().all(|(i, label)| {
            !label.is_empty()
                && !label.chars().any(char::is_control)
                && !labels[..i].contains(label)
        })
}

impl Project {
    /// Where projects made without an explicit folder are saved.
    pub(crate) fn folder() -> Result<PathBuf, String> {
        Ok(blockwork_core::config::config_root()?.join("detector-projects"))
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    pub(crate) fn name(&self) -> &str {
        &self.manifest.name
    }

    /// Blockwork's own dataset folder for this project. Training always
    /// exports here unless the user picks another folder.
    pub(crate) fn dataset_folder(&self) -> PathBuf {
        let name = self
            .root
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "dataset".into());
        let base = blockwork_core::config::config_root().unwrap_or_else(|_| {
            self.root
                .parent()
                .map(Path::to_path_buf)
                .unwrap_or_else(|| self.root.clone())
        });
        base.join("detector-datasets").join(name)
    }

    pub(crate) fn create_in_default_folder(labels: Vec<String>) -> Result<Self, String> {
        let parent = Self::folder()?;
        fs::create_dir_all(&parent)
            .map_err(|e| format!("Couldn't create the detector projects folder. {e}"))?;
        let path = parent.join(format!("project-{}", Uuid::new_v4()));
        fs::create_dir(&path)
            .map_err(|e| format!("Couldn't create the detector project folder. {e}"))?;
        Self::create(&path, labels).inspect_err(|_| {
            let _ = fs::remove_dir(&path);
        })
    }

    /// Keeps a project in the recent list so the dashboard can find it again
    /// even when it was saved outside the default folder. Best effort: a
    /// failed write never stops the project from opening.
    pub(crate) fn remember(root: &Path) {
        let _ = Self::remember_inner(root);
    }

    fn remember_inner(root: &Path) -> Result<(), String> {
        let folder = Self::folder()?;
        fs::create_dir_all(&folder)
            .map_err(|e| format!("Couldn't create the detector projects folder. {e}"))?;
        let file = folder.join(RECENT);
        let mut recent: Recent = fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let path = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        recent.paths.retain(|known| known != &path);
        recent.paths.insert(0, path);
        recent.paths.truncate(RECENT_LIMIT);
        write_json(&file, &recent)
    }

    /// Renames a saved project. The folder keeps its name.
    pub(crate) fn rename(path: &Path, name: &str) -> Result<(), String> {
        let name = name.trim();
        if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
            return Err("Enter a project name up to 80 characters.".into());
        }
        let root = fs::canonicalize(path).map_err(|e| format!("Couldn't open the folder. {e}"))?;
        let manifest_path = root.join(MANIFEST);
        let mut manifest: Manifest = read_json(&manifest_path)?;
        manifest.name = name.to_owned();
        write_json(&manifest_path, &manifest)
    }

    /// Renames a label and every box that uses it.
    pub(crate) fn rename_label(&mut self, from: &str, to: &str) -> Result<(), String> {
        let to = to.trim();
        if to.is_empty() || to.chars().count() > 40 || to.chars().any(char::is_control) {
            return Err("Enter a label name up to 40 characters.".into());
        }
        let Some(index) = self.manifest.labels.iter().position(|label| label == from) else {
            return Err("That label is no longer in this project.".into());
        };
        if to == from {
            return Ok(());
        }
        if self.manifest.labels.iter().any(|label| label == to) {
            return Err("A label with that name already exists.".into());
        }
        let samples_root = self.root.join(SAMPLES);
        for sample in &mut self.samples {
            let mut updated = sample.clone();
            let mut touched = false;
            for box_label in &mut updated.boxes {
                if box_label.label == from {
                    box_label.label = to.to_owned();
                    touched = true;
                }
            }
            if touched {
                write_json(&samples_root.join(&sample.id).join(METADATA), &updated)?;
                *sample = updated;
            }
        }
        let mut labels = self.manifest.labels.clone();
        labels[index] = to.to_owned();
        let manifest = Manifest {
            labels,
            ..self.manifest.clone()
        };
        write_json(&self.root.join(MANIFEST), &manifest)?;
        self.manifest = manifest;
        Ok(())
    }

    /// Deletes the project's own files and leaves anything else in the folder.
    pub(crate) fn delete(path: &Path) -> Result<(), String> {
        let root = fs::canonicalize(path).map_err(|e| format!("Couldn't open the folder. {e}"))?;
        let manifest = root.join(MANIFEST);
        if !manifest.is_file() {
            return Err("That folder is not a detector project.".into());
        }
        let samples = root.join(SAMPLES);
        if samples.is_dir() {
            fs::remove_dir_all(&samples)
                .map_err(|e| format!("Couldn't delete the examples. {e}"))?;
        }
        fs::remove_file(&manifest).map_err(|e| format!("Couldn't delete the project file. {e}"))?;
        let _ = fs::remove_dir(&root);
        Self::forget(&root);
        Ok(())
    }

    fn forget(root: &Path) {
        let _ = Self::forget_inner(root);
    }

    fn forget_inner(root: &Path) -> Result<(), String> {
        let folder = Self::folder()?;
        let file = folder.join(RECENT);
        let Ok(bytes) = fs::read(&file) else {
            return Ok(());
        };
        let mut recent: Recent = serde_json::from_slice(&bytes).map_err(|e| e.to_string())?;
        let path = fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
        recent.paths.retain(|known| known != &path);
        write_json(&file, &recent)
    }

    /// Every saved project, newest first: the default folder plus projects
    /// opened from elsewhere.
    pub(crate) fn summaries() -> Result<Vec<Summary>, String> {
        let folder = Self::folder()?;
        fs::create_dir_all(&folder)
            .map_err(|e| format!("Couldn't create the detector projects folder. {e}"))?;
        Self::summaries_in(&folder)
    }

    pub(crate) fn summaries_in(folder: &Path) -> Result<Vec<Summary>, String> {
        let recent: Recent = fs::read(folder.join(RECENT))
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default();
        let mut roots = Vec::new();
        for entry in fs::read_dir(folder).map_err(|e| format!("Couldn't list projects. {e}"))? {
            let path = entry
                .map_err(|e| format!("Couldn't list projects. {e}"))?
                .path();
            if path.join(MANIFEST).is_file() {
                roots.push(path);
            }
        }
        for path in recent.paths {
            if path.join(MANIFEST).is_file() {
                roots.push(path);
            }
        }
        let mut seen = Vec::new();
        roots.retain(|path| {
            let key = fs::canonicalize(path).unwrap_or_else(|_| path.clone());
            if seen.contains(&key) {
                false
            } else {
                seen.push(key);
                true
            }
        });
        let mut rows: Vec<Summary> = roots.iter().map(|path| summarize(path)).collect();
        rows.sort_by(|a, b| b.modified.cmp(&a.modified).then(a.title.cmp(&b.title)));
        Ok(rows)
    }

    pub(crate) fn create(path: &Path, labels: Vec<String>) -> Result<Self, String> {
        let labels: Vec<_> = labels.into_iter().map(|s| s.trim().to_owned()).collect();
        if !valid_labels(&labels) {
            return Err("Enter at least one label. Use a different name for each label.".into());
        }
        let root = fs::canonicalize(path).map_err(|e| format!("Couldn't open the folder. {e}"))?;
        let manifest_path = root.join(MANIFEST);
        if manifest_path.exists() {
            return Err(
                "This folder already has a detector project. Open the existing project.".into(),
            );
        }
        let samples_folder = root.join(SAMPLES);
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt;
            builder.mode(0o700);
        }
        builder
            .create(&samples_folder)
            .map_err(|e| format!("Couldn't create the samples folder. {e}"))?;
        let manifest = Manifest {
            version: FORMAT_VERSION,
            name: labels.join(", "),
            labels,
            capture_region: None,
            splits: BTreeMap::new(),
        };
        if let Err(error) = write_json(&manifest_path, &manifest) {
            let _ = fs::remove_dir(&samples_folder);
            return Err(error);
        }
        Ok(Self {
            root,
            manifest,
            samples: Vec::new(),
        })
    }

    pub(crate) fn open(path: &Path) -> Result<Self, String> {
        let root = fs::canonicalize(path).map_err(|e| format!("Couldn't open the folder. {e}"))?;
        let manifest: Manifest = read_json(&root.join(MANIFEST))?;
        if manifest.version != FORMAT_VERSION || !valid_labels(&manifest.labels) {
            return Err(
                "This detector project has an unsupported format or invalid labels.".into(),
            );
        }
        if manifest
            .capture_region
            .is_some_and(|region| !valid_capture_region(region))
        {
            return Err("This detector project has an invalid capture region.".into());
        }
        let folder = root.join(SAMPLES);
        if !folder.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            return Err("The project is missing its samples folder.".into());
        }
        let mut project = Self {
            root,
            manifest,
            samples: Vec::new(),
        };
        for entry in fs::read_dir(folder).map_err(|e| format!("Couldn't list examples. {e}"))? {
            let entry = entry.map_err(|e| format!("Couldn't read the samples folder. {e}"))?;
            let name = entry.file_name();
            let Some(id) = name.to_str().filter(|id| Uuid::parse_str(id).is_ok()) else {
                continue;
            };
            let dir = entry.path();
            let image = dir.join(IMAGE);
            let sample_path = dir.join(METADATA);
            if !dir.symlink_metadata().is_ok_and(|m| m.is_dir())
                || !image.symlink_metadata().is_ok_and(|m| m.is_file())
                || !sample_path.symlink_metadata().is_ok_and(|m| m.is_file())
            {
                return Err(format!("Example {id} is missing its image or metadata."));
            }
            let sample: Sample = read_json(&sample_path)?;
            if sample.id != id || !sample.valid(&project.manifest.labels) {
                return Err(format!("Example {id} has invalid metadata."));
            }
            project.samples.push(sample);
        }
        project
            .samples
            .sort_by(|a, b| b.captured_at.cmp(&a.captured_at).then(a.id.cmp(&b.id)));
        Ok(project)
    }

    pub(crate) fn view(&self) -> View<'_> {
        View {
            path: &self.root,
            dataset_folder: self.dataset_folder(),
            labels: &self.manifest.labels,
            capture_region: self.capture_region(),
            splits: &self.manifest.splits,
            samples: self
                .samples
                .iter()
                .map(|sample| SampleView {
                    sample,
                    image_path: self.image_path(sample),
                })
                .collect(),
        }
    }

    pub(crate) fn labels(&self) -> &[String] {
        &self.manifest.labels
    }

    pub(crate) fn samples(&self) -> &[Sample] {
        &self.samples
    }

    pub(crate) fn image_path(&self, sample: &Sample) -> PathBuf {
        self.root.join(SAMPLES).join(&sample.id).join(IMAGE)
    }

    pub(crate) fn capture_region(&self) -> Option<Rect> {
        self.manifest.capture_region
    }

    pub(crate) fn set_capture_region(&mut self, region: Option<Rect>) -> Result<(), String> {
        if self.capture_region() == region {
            return Ok(());
        }
        if !self.samples.is_empty() {
            return Err("This project already has captures. Create a new project to change the capture region.".into());
        }
        if region.is_some_and(|region| !valid_capture_region(region)) {
            return Err("Draw a region inside the window preview.".into());
        }
        let manifest = Manifest {
            capture_region: region,
            ..self.manifest.clone()
        };
        write_json(&self.root.join(MANIFEST), &manifest)?;
        self.manifest = manifest;
        Ok(())
    }

    pub(crate) fn split_of(&self, sample: &Sample) -> Option<Split> {
        self.manifest.splits.get(&sample.id).copied()
    }

    /// Splits reviewed examples by capture time: the newest tenth is test,
    /// the tenth before it validation, and the rest train.
    pub(crate) fn assign_splits(&mut self) -> Result<(), String> {
        let mut reviewed: Vec<&Sample> = self
            .samples
            .iter()
            .filter(|sample| sample.review == Review::Reviewed)
            .collect();
        reviewed.sort_by(|a, b| a.captured_at.cmp(&b.captured_at).then(a.id.cmp(&b.id)));
        let (train, val) = Split::counts(reviewed.len());
        let mut splits = BTreeMap::new();
        for (index, sample) in reviewed.into_iter().enumerate() {
            let split = if index < train {
                Split::Train
            } else if index < train + val {
                Split::Val
            } else {
                Split::Test
            };
            splits.insert(sample.id.clone(), split);
        }
        if splits == self.manifest.splits {
            return Ok(());
        }
        let manifest = Manifest {
            splits,
            ..self.manifest.clone()
        };
        write_json(&self.root.join(MANIFEST), &manifest)?;
        self.manifest = manifest;
        Ok(())
    }

    pub(crate) fn save_example(&mut self, sample: Sample, png: &[u8]) -> Result<(), String> {
        if !sample.valid(&self.manifest.labels) {
            return Err("The captured frame has invalid dimensions or scale.".into());
        }
        let folder = self.root.join(SAMPLES);
        let temp = folder.join(format!(".{}", sample.id));
        let target = folder.join(&sample.id);
        fs::create_dir(&temp).map_err(|e| format!("Couldn't create the example folder. {e}"))?;
        let result = (|| {
            write_new(&temp.join(IMAGE), png)?;
            write_json(&temp.join(METADATA), &sample)?;
            fs::rename(&temp, target).map_err(|e| format!("Couldn't save the example. {e}"))
        })();
        if result.is_err() {
            let _ = fs::remove_dir_all(&temp);
        }
        result?;
        self.samples.insert(0, sample);
        Ok(())
    }

    pub(crate) fn review(
        &mut self,
        id: &str,
        review: Review,
        boxes: Vec<BoxLabel>,
    ) -> Result<(), String> {
        let current = self
            .samples
            .iter_mut()
            .find(|sample| sample.id == id)
            .ok_or("This example is no longer in the open project.")?;
        let sample = Sample {
            review,
            boxes,
            ..current.clone()
        };
        if !sample.valid(&self.manifest.labels) {
            return Err(
                "Check the box labels and placement. Add a box to approve a positive example."
                    .into(),
            );
        }
        write_json(&self.root.join(SAMPLES).join(id).join(METADATA), &sample)?;
        *current = sample;
        Ok(())
    }
}

impl Sample {
    pub(crate) fn new(
        session: Session,
        shot: &Shot,
        captured_at: DateTime<Utc>,
        negative: bool,
    ) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            session,
            captured_at,
            origin: shot.origin,
            scale: shot.scale,
            width: shot.image.width,
            height: shot.image.height,
            intended_negative: negative,
            review: Review::Queued,
            boxes: Vec::new(),
        }
    }

    fn valid(&self, labels: &[String]) -> bool {
        self.width > 0
            && self.height > 0
            && self.scale.is_finite()
            && self.scale > 0.0
            && self.origin.0.is_finite()
            && self.origin.1.is_finite()
            && (self.review != Review::Reviewed || self.intended_negative || !self.boxes.is_empty())
            && self.boxes.iter().all(|b| {
                labels.contains(&b.label)
                    && b.width > 0
                    && b.height > 0
                    && b.x
                        .checked_add(b.width)
                        .is_some_and(|right| right <= self.width)
                    && b.y
                        .checked_add(b.height)
                        .is_some_and(|bottom| bottom <= self.height)
            })
    }
}
