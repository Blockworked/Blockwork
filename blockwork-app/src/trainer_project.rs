//! Local detector project storage and image-space annotations.

use blockwork_core::{screen::Shot, window::CaptureWindow};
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
const FORMAT_VERSION: u32 = 1;

#[derive(Serialize, Deserialize)]
struct Manifest {
    version: u32,
    labels: Vec<String>,
    /// Each capture session's split, fixed once assigned so test sessions never move.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    splits: BTreeMap<String, Split>,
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

    /// The first three sessions seed test, val and train; later ones go
    /// where the 60/20/20 share is furthest behind.
    fn next(counts: [usize; 3]) -> Split {
        for split in [Split::Test, Split::Val, Split::Train] {
            if counts[split as usize] == 0 {
                return split;
            }
        }
        let total = counts.iter().sum::<usize>() as f64 + 1.0;
        let shares = [0.6, 0.2, 0.2];
        let deficit = |s: Split| shares[s as usize] * total - counts[s as usize] as f64;
        Split::ALL.into_iter().fold(Split::Train, |best, s| {
            if deficit(s) > deficit(best) + 1e-9 {
                s
            } else {
                best
            }
        })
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
    labels: &'a [String],
    splits: &'a BTreeMap<String, Split>,
    samples: Vec<SampleView<'a>>,
}

#[derive(Serialize)]
struct SampleView<'a> {
    #[serde(flatten)]
    sample: &'a Sample,
    image_path: PathBuf,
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
    pub(crate) fn create_in_default_folder(labels: Vec<String>) -> Result<Self, String> {
        let parent = blockwork_core::config::config_root()?.join("detector-projects");
        fs::create_dir_all(&parent)
            .map_err(|e| format!("Couldn't create the detector projects folder. {e}"))?;
        let path = parent.join(format!("project-{}", Uuid::new_v4()));
        fs::create_dir(&path)
            .map_err(|e| format!("Couldn't create the detector project folder. {e}"))?;
        Self::create(&path, labels).inspect_err(|_| {
            let _ = fs::remove_dir(&path);
        })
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
            labels,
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
            labels: &self.manifest.labels,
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

    pub(crate) fn split_of(&self, session: &str) -> Option<Split> {
        self.manifest.splits.get(session).copied()
    }

    /// Gives every session with reviewed examples a split, in capture order,
    /// and saves new assignments. Earlier assignments never change.
    pub(crate) fn assign_splits(&mut self) -> Result<(), String> {
        let mut sessions: Vec<&Session> = self
            .samples
            .iter()
            .filter(|s| s.review == Review::Reviewed)
            .map(|s| &s.session)
            .filter(|s| !self.manifest.splits.contains_key(&s.id))
            .collect();
        sessions.sort_by(|a, b| a.armed_at.cmp(&b.armed_at).then(a.id.cmp(&b.id)));
        sessions.dedup_by(|a, b| a.id == b.id);
        if sessions.is_empty() {
            return Ok(());
        }
        let mut splits = self.manifest.splits.clone();
        for session in sessions {
            let mut counts = [0; 3];
            for split in splits.values() {
                counts[*split as usize] += 1;
            }
            splits.insert(session.id.clone(), Split::next(counts));
        }
        let manifest = Manifest {
            version: FORMAT_VERSION,
            labels: self.manifest.labels.clone(),
            splits,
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
