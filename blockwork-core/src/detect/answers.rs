//! Models that answer questions about a picture instead of finding boxes:
//! the description such a model carries, the picture it is given, and the
//! named answers read from its outputs. Model-free, so it's tested without a
//! runtime. The format is documented in docs/model-answers.md.

use crate::screen::Image;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

/// The ONNX metadata key that holds the description.
pub const METADATA_KEY: &str = "blockwork.model";
/// The only description version so far.
pub const FORMAT: &str = "blockwork.model.v1";

// Bounds for a description someone else wrote.
const MAX_TEXT: usize = 256 * 1024;
const MAX_SIDE: usize = 2048;
const MAX_OUTPUTS: usize = 32;
const MAX_PARTS: usize = 16;
const MAX_LABELS: usize = 1024;
const MAX_AXIS: usize = 512;
const MAX_POINTS: usize = 4096;
const MAX_PEAKS: usize = 16;
const MAX_NAME: usize = 64;
const MAX_START: usize = 1 << 24;
const MAX_MAGNITUDE: f64 = 1e12;

/// Certainty an answer needs when the description sets no limit.
const DEFAULT_MIN_CERTAINTY: f64 = 0.5;
/// Fields every answer has, so a value can't be named after one.
const RESERVED: [&str; 7] = [
    "status",
    "certainty",
    "unit",
    "value",
    "peaks",
    "probability",
    "probabilities",
];

pub type Answers = Map<String, Value>;

/// A checked description. Only [`Description::parse`] makes one.
#[derive(Debug, Clone, PartialEq)]
pub struct Description {
    pub about: String,
    pub input: Input,
    pub outputs: Vec<Output>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Wire {
    format: String,
    #[serde(default)]
    about: String,
    input: Input,
    outputs: Vec<Output>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Input {
    pub width: usize,
    pub height: usize,
    #[serde(default)]
    pub colors: Colors,
    #[serde(default)]
    pub fit: Fit,
    /// Per channel: the model gets `(color / 255 - mean) / std`.
    #[serde(default)]
    pub mean: Vec<f32>,
    #[serde(default)]
    pub std: Vec<f32>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Colors {
    #[default]
    Rgb,
    Bgr,
    Gray,
}

impl Colors {
    pub fn channels(self) -> usize {
        if self == Colors::Gray { 1 } else { 3 }
    }
}

/// How a picture of another shape fills the input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Fit {
    #[default]
    Stretch,
    /// Keeps the picture's shape, centered on black.
    Pad,
}

/// One named answer.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(try_from = "Map<String, Value>")]
pub struct Output {
    pub name: String,
    pub source: Source,
    pub min_certainty: f64,
    pub kind: Kind,
}

/// Where values sit in the model's outputs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Source {
    pub tensor: String,
    /// The first value to read. Without one the tensor must hold exactly
    /// the values the answer needs.
    pub start: Option<usize>,
}

/// The fields every kind shares; the rest belong to [`Kind`].
#[derive(Deserialize)]
struct Common {
    name: String,
    tensor: Option<String>,
    start: Option<usize>,
    min_certainty: Option<f64>,
}

const COMMON_FIELDS: [&str; 4] = ["name", "tensor", "start", "min_certainty"];

impl TryFrom<Map<String, Value>> for Output {
    type Error = String;
    fn try_from(mut fields: Map<String, Value>) -> Result<Self, String> {
        let shared: Map<String, Value> = COMMON_FIELDS
            .into_iter()
            .filter_map(|key| fields.remove_entry(key))
            .collect();
        let common: Common =
            serde_json::from_value(Value::Object(shared)).map_err(|e| e.to_string())?;
        let kind: Kind = serde_json::from_value(Value::Object(fields))
            .map_err(|e| format!("the answer {:?}: {e}", clip(&common.name)))?;
        let unrated = matches!(
            kind,
            Kind::Number { .. } | Kind::Angle { .. } if kind.certainty().is_none()
        );
        if unrated && common.min_certainty.is_some() {
            return Err(format!(
                "the answer {:?} has a min_certainty but no certainty: name the output that \
                 says how sure it is",
                clip(&common.name)
            ));
        }
        Ok(Output {
            source: Source {
                tensor: common.tensor.unwrap_or_else(|| common.name.clone()),
                start: common.start,
            },
            name: common.name,
            min_certainty: common.min_certainty.unwrap_or(DEFAULT_MIN_CERTAINTY),
            kind,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Kind {
    /// One number, or with `parts` a short vector of named numbers.
    Number {
        #[serde(default)]
        parts: Vec<String>,
        #[serde(default)]
        unit: String,
        #[serde(default)]
        certainty: Option<Certainty>,
    },
    /// A direction as a sine and a cosine, read as 0 to 360 degrees.
    Angle {
        #[serde(default)]
        certainty: Option<Certainty>,
    },
    /// One of `labels`, from a value each.
    Class {
        labels: Vec<String>,
        #[serde(default)]
        values: Scale,
    },
    /// Yes or no, from one value.
    YesNo {
        #[serde(default)]
        values: Scale,
    },
    /// The best places on a grid (`columns` and `rows`) or a list of
    /// `points`; each place's coordinates are listed.
    Heatmap {
        #[serde(default)]
        columns: Vec<f64>,
        #[serde(default)]
        rows: Vec<f64>,
        #[serde(default)]
        points: Vec<[f64; 2]>,
        #[serde(default = "xy")]
        parts: [String; 2],
        #[serde(default)]
        unit: String,
        #[serde(default)]
        values: HeatScale,
        #[serde(default = "one")]
        peaks: usize,
        /// Places this close to a peak count as the same place.
        #[serde(default)]
        near: f64,
    },
}

fn xy() -> [String; 2] {
    ["x".into(), "y".into()]
}

fn one() -> usize {
    1
}

/// What the model's raw values are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Scale {
    #[default]
    Logits,
    Probabilities,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeatScale {
    /// One answer somewhere on the map, before softmax.
    #[default]
    Logits,
    /// One answer somewhere on the map; the places add up to 1.
    Probabilities,
    /// Every place scored on its own, 0 to 1.
    Scores,
}

/// One value saying how sure a number is.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(from = "WireCertainty")]
pub struct Certainty {
    source: Source,
    values: Scale,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct WireCertainty {
    tensor: String,
    start: Option<usize>,
    #[serde(default)]
    values: Scale,
}

impl From<WireCertainty> for Certainty {
    fn from(wire: WireCertainty) -> Self {
        Certainty {
            source: Source {
                tensor: wire.tensor,
                start: wire.start,
            },
            values: wire.values,
        }
    }
}

impl Description {
    pub fn parse(text: &str) -> Result<Description, String> {
        if text.len() > MAX_TEXT {
            return Err(format!(
                "the model's description is over {} KB: shorten it",
                MAX_TEXT / 1024
            ));
        }
        let wire: Wire = serde_json::from_str(text).map_err(|e| {
            format!(
                "the model's description can't be read ({}): fix it and export the model again",
                clip(&e.to_string())
            )
        })?;
        if wire.format != FORMAT {
            return Err(format!(
                "the model's description uses the format {:?}: update Blockwork, or use {FORMAT:?}",
                clip(&wire.format)
            ));
        }
        let description = Description {
            about: wire.about.chars().filter(|c| !c.is_control()).collect(),
            input: wire.input,
            outputs: wire.outputs,
        };
        description.input.check()?;
        let outputs = &description.outputs;
        if outputs.is_empty() || outputs.len() > MAX_OUTPUTS {
            return Err(format!(
                "the model's description lists {} answers: list 1 to {MAX_OUTPUTS}",
                outputs.len()
            ));
        }
        distinct("answer", outputs.iter().map(|o| o.name.as_str()))
            .map_err(|e| format!("the model's description {e}"))?;
        for output in outputs {
            output
                .check()
                .map_err(|e| format!("the answer {:?} {e}", clip(&output.name)))?;
        }
        Ok(description)
    }

    /// What the model picker says when the author wrote nothing.
    pub fn summary(&self) -> String {
        if !self.about.trim().is_empty() {
            return self.about.trim().chars().take(200).collect();
        }
        let names: Vec<&str> = self.outputs.iter().map(|o| o.name.as_str()).collect();
        format!("Reports {}", names.join(", "))
    }

    /// Every place the answers read from, with the count they need there.
    pub fn sources(&self) -> impl Iterator<Item = (&Output, &Source, usize)> {
        self.outputs.iter().flat_map(|o| {
            let certainty = o.kind.certainty().map(|(source, _)| (o, source, 1));
            std::iter::once((o, &o.source, o.kind.count())).chain(certainty)
        })
    }

    /// Checks the model's outputs hold what the answers read. `shape_of`
    /// gives a tensor's shape by name.
    pub fn check_shapes(
        &self,
        shape_of: impl Fn(&str) -> Option<Vec<usize>>,
    ) -> Result<(), String> {
        for (output, source, count) in self.sources() {
            let name = clip(&output.name);
            let shape = shape_of(&source.tensor).ok_or_else(|| {
                format!(
                    "the answer {name:?} reads the output {:?}, which the model doesn't have: \
                     use one of the model's output names",
                    clip(&source.tensor)
                )
            })?;
            let len = shape
                .iter()
                .try_fold(1usize, |all, &side| all.checked_mul(side))
                .unwrap_or(usize::MAX);
            let fits = match source.start {
                None => len == count,
                Some(start) => start.checked_add(count).is_some_and(|end| end <= len),
            };
            if !fits {
                return Err(format!(
                    "the answer {name:?} needs {count} values from {}, but the model's output has \
                     the shape {shape:?}: correct the description or the model",
                    clip(&source.tensor)
                ));
            }
            // A turned map has the right count but the wrong places.
            if let Kind::Heatmap { columns, rows, .. } = &output.kind
                && source.start.is_none()
                && !columns.is_empty()
            {
                let sides: Vec<usize> = shape.iter().copied().filter(|&n| n != 1).collect();
                let wanted: Vec<usize> = [rows.len(), columns.len()]
                    .into_iter()
                    .filter(|&n| n != 1)
                    .collect();
                if sides.len() > 1 && sides != wanted {
                    return Err(format!(
                        "the answer {name:?} lists {} rows and {} columns, but the model's output \
                         has the shape {shape:?}: list the rows and columns in the model's order",
                        rows.len(),
                        columns.len()
                    ));
                }
            }
        }
        Ok(())
    }

    /// The answers in the model's outputs, by name. `values_of` gives a
    /// tensor's values by name.
    pub fn read<'a>(
        &self,
        values_of: impl Fn(&str) -> Option<&'a [f32]>,
    ) -> Result<Answers, String> {
        let slice = |source: &Source, count: usize| {
            let start = source.start.unwrap_or(0);
            values_of(&source.tensor)
                .and_then(|all| all.get(start..start.checked_add(count)?))
                .ok_or_else(|| {
                    format!(
                        "the model's output {:?} is shorter than its description says: \
                         correct the description or the model",
                        clip(&source.tensor)
                    )
                })
                .and_then(|values| {
                    if values.iter().all(|v| v.is_finite()) {
                        Ok(values)
                    } else {
                        Err(format!(
                            "the model's output {:?} has a value that isn't a finite number: \
                             check the model's input scaling, or export it again",
                            clip(&source.tensor)
                        ))
                    }
                })
        };
        let mut answers = Map::new();
        for output in &self.outputs {
            let values = slice(&output.source, output.kind.count())?;
            let rated = match output.kind.certainty() {
                None => None,
                Some((source, scale)) => Some(probability(slice(source, 1)?[0], scale, source)?),
            };
            answers.insert(output.name.clone(), output.answer(values, rated)?);
        }
        Ok(answers)
    }
}

impl Input {
    fn check(&self) -> Result<(), String> {
        if ![self.width, self.height]
            .iter()
            .all(|n| (1..=MAX_SIDE).contains(n))
        {
            return Err(format!(
                "the model's input is {} by {}: use 1 to {MAX_SIDE} pixels a side",
                self.width, self.height
            ));
        }
        let channels = self.colors.channels();
        for (name, list) in [("mean", &self.mean), ("std", &self.std)] {
            if !list.is_empty() && list.len() != channels {
                return Err(format!(
                    "the model's input {name} has {} values: give one for each of its {channels} \
                     colors",
                    list.len()
                ));
            }
        }
        if !self.mean.iter().all(|v| v.is_finite() && v.abs() <= 1e4)
            || !self.std.iter().all(|v| (1e-4..=1e4).contains(v))
        {
            return Err(
                "the model's input scaling is out of range: use a mean from -10000 to 10000 and a \
                 std from 0.0001 to 10000"
                    .into(),
            );
        }
        Ok(())
    }

    /// The input's length in values.
    pub fn len(&self) -> usize {
        self.colors.channels() * self.width * self.height
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// `image` scaled to the input, one color plane after another. Each input
    /// pixel is the average of the picture's pixels it covers.
    pub fn prepare(&self, image: &Image) -> Result<Vec<f32>, String> {
        let (iw, ih) = (image.width as usize, image.height as usize);
        if iw == 0 || ih == 0 || image.rgba.len() < iw * ih * 4 {
            return Err("the picture is empty: check the window and its region".into());
        }
        let (width, height) = (self.width, self.height);
        let (w, h) = match self.fit {
            Fit::Stretch => (width, height),
            Fit::Pad => {
                let scale = (width as f64 / iw as f64).min(height as f64 / ih as f64);
                let side = |n: usize, most| ((n as f64 * scale).round() as usize).clamp(1, most);
                (side(iw, width), side(ih, height))
            }
        };
        let (left, top) = ((width - w) / 2, (height - h) / 2);
        let channels = self.colors.channels();
        let scale: Vec<(f32, f32)> = (0..channels)
            .map(|c| {
                (
                    self.mean.get(c).copied().unwrap_or(0.0),
                    self.std.get(c).copied().unwrap_or(1.0),
                )
            })
            .collect();
        let mut out = Vec::with_capacity(self.len());
        for (mean, std) in &scale {
            out.resize(out.len() + width * height, -mean / std);
        }
        // Which picture columns each input column covers; at least one each.
        let spans: Vec<(usize, usize)> = (0..w)
            .map(|x| (x * iw / w, ((x + 1) * iw / w).max(x * iw / w + 1)))
            .collect();
        let mut sums = vec![[0u64; 3]; w];
        for y in 0..h {
            let (from, to) = (y * ih / h, ((y + 1) * ih / h).max(y * ih / h + 1));
            sums.fill([0; 3]);
            for row in from..to {
                let row = &image.rgba[row * iw * 4..(row + 1) * iw * 4];
                for (sum, &(a, b)) in sums.iter_mut().zip(&spans) {
                    for pixel in row[a * 4..b * 4].as_chunks::<4>().0 {
                        for (total, &color) in sum.iter_mut().zip(pixel) {
                            *total += u64::from(color);
                        }
                    }
                }
            }
            for (x, (sum, &(a, b))) in sums.iter().zip(&spans).enumerate() {
                let whole = ((b - a) * (to - from) * 255) as f32;
                let [r, g, b] = sum.map(|s| s as f32 / whole);
                let colors = match self.colors {
                    Colors::Rgb => [r, g, b],
                    Colors::Bgr => [b, g, r],
                    Colors::Gray => [0.299 * r + 0.587 * g + 0.114 * b, 0.0, 0.0],
                };
                let at = (y + top) * width + x + left;
                for (c, (mean, std)) in scale.iter().enumerate() {
                    out[c * width * height + at] = (colors[c] - mean) / std;
                }
            }
        }
        Ok(out)
    }
}

impl Kind {
    /// How many values the answer reads.
    fn count(&self) -> usize {
        match self {
            Kind::Number { parts, .. } => parts.len().max(1),
            Kind::Angle { .. } => 2,
            Kind::Class { labels, .. } => labels.len(),
            Kind::YesNo { .. } => 1,
            Kind::Heatmap {
                columns,
                rows,
                points,
                ..
            } => points.len().max(columns.len() * rows.len()),
        }
    }

    fn certainty(&self) -> Option<(&Source, Scale)> {
        match self {
            Kind::Number { certainty, .. } | Kind::Angle { certainty } => {
                certainty.as_ref().map(|c| (&c.source, c.values))
            }
            _ => None,
        }
    }
}

impl Output {
    fn check(&self) -> Result<(), String> {
        let starts = [Some(&self.source), self.kind.certainty().map(|(s, _)| s)];
        if starts
            .into_iter()
            .flatten()
            .any(|s| s.start.is_some_and(|start| start > MAX_START))
        {
            return Err(format!("starts too far in: use a start up to {MAX_START}"));
        }
        if !(0.0..=1.0).contains(&self.min_certainty) {
            return Err("has a min_certainty outside 0 to 1: use a share such as 0.7".into());
        }
        match &self.kind {
            Kind::Number { parts, unit, .. } => {
                check_unit(unit)?;
                if parts.len() > MAX_PARTS {
                    return Err(format!(
                        "has {} parts: use up to {MAX_PARTS}, or split it into more answers",
                        parts.len()
                    ));
                }
                check_parts(parts)
            }
            Kind::Angle { .. } | Kind::YesNo { .. } => Ok(()),
            Kind::Class { labels, .. } => {
                if !(2..=MAX_LABELS).contains(&labels.len()) {
                    return Err(format!(
                        "has {} labels: list 2 to {MAX_LABELS}",
                        labels.len()
                    ));
                }
                distinct("label", labels.iter().map(String::as_str))
            }
            Kind::Heatmap {
                columns,
                rows,
                points,
                parts,
                unit,
                peaks,
                near,
                ..
            } => {
                check_unit(unit)?;
                check_parts(parts)?;
                let grid = (1..=MAX_AXIS).contains(&columns.len())
                    && (1..=MAX_AXIS).contains(&rows.len())
                    && points.is_empty();
                let list = (1..=MAX_POINTS).contains(&points.len())
                    && columns.is_empty()
                    && rows.is_empty();
                if !grid && !list {
                    return Err(format!(
                        "doesn't say where its places are: list its columns and rows (up to \
                         {MAX_AXIS} each) or its points (up to {MAX_POINTS})"
                    ));
                }
                let fine = |v: &f64| v.is_finite() && v.abs() <= MAX_MAGNITUDE;
                if !columns
                    .iter()
                    .chain(rows)
                    .chain(points.iter().flatten())
                    .all(fine)
                {
                    return Err("lists a coordinate that is too large: use up to 1e12".into());
                }
                if !(1..=MAX_PEAKS).contains(peaks) {
                    return Err(format!("asks for {peaks} peaks: use 1 to {MAX_PEAKS}"));
                }
                if !(0.0..=MAX_MAGNITUDE).contains(near) {
                    return Err("has a near distance out of range: use 0 or more".into());
                }
                if *peaks > 1 && *near == 0.0 {
                    return Err(
                        "asks for several peaks without a near distance: say how close places \
                         must be to count as one"
                            .into(),
                    );
                }
                Ok(())
            }
        }
    }

    /// The answer's record. `rated` is the certainty the model gave apart
    /// from the values.
    fn answer(&self, values: &[f32], rated: Option<f64>) -> Result<Value, String> {
        let sure = |certainty: f64| certainty > 0.0 && certainty >= self.min_certainty;
        let mut out = Map::new();
        let known;
        match &self.kind {
            Kind::Number { parts, unit, .. } => {
                known = rated.is_none_or(sure);
                if let Some(rated) = rated {
                    out.insert("certainty".into(), json!(rated));
                }
                if known && parts.is_empty() {
                    out.insert("value".into(), json!(f64::from(values[0])));
                } else if known {
                    for (part, value) in parts.iter().zip(values) {
                        out.insert(part.clone(), json!(f64::from(*value)));
                    }
                }
                add_unit(&mut out, unit);
            }
            Kind::Angle { .. } => {
                let (sin, cos) = (f64::from(values[0]), f64::from(values[1]));
                // Two values near zero point nowhere.
                known = rated.is_none_or(sure) && sin.hypot(cos) >= 1e-3;
                if let Some(rated) = rated {
                    out.insert("certainty".into(), json!(rated));
                }
                if known {
                    let turn = sin.atan2(cos).to_degrees().rem_euclid(360.0);
                    // Rounding can give a full turn for a tiny negative angle.
                    let turn = if turn >= 360.0 { 0.0 } else { turn };
                    out.insert("value".into(), json!(turn));
                }
                add_unit(&mut out, "deg");
            }
            Kind::Class {
                labels,
                values: scale,
            } => {
                let shares = match scale {
                    Scale::Logits => softmax(values),
                    Scale::Probabilities => self.shares(values)?,
                };
                let (best, certainty) = highest(&shares, |_| true).unwrap_or((0, 0.0));
                known = sure(certainty);
                if known {
                    out.insert("value".into(), json!(labels[best]));
                }
                out.insert("certainty".into(), json!(certainty));
                let all: Map<String, Value> = labels
                    .iter()
                    .zip(&shares)
                    .map(|(label, share)| (label.clone(), json!(share)))
                    .collect();
                out.insert("probabilities".into(), Value::Object(all));
            }
            Kind::YesNo { values: scale } => {
                let yes = probability(values[0], *scale, &self.source)?;
                let certainty = yes.max(1.0 - yes);
                known = sure(certainty);
                if known {
                    out.insert("value".into(), json!(yes >= 0.5));
                }
                out.insert("certainty".into(), json!(certainty));
                out.insert("probability".into(), json!(yes));
            }
            Kind::Heatmap {
                columns,
                points,
                rows,
                parts,
                unit,
                values: scale,
                peaks,
                near,
            } => {
                let shares = match scale {
                    HeatScale::Logits => softmax(values),
                    HeatScale::Probabilities => self.shares(values)?,
                    HeatScale::Scores => self.unit_range(values)?,
                };
                let place = |i: usize| match points.get(i) {
                    Some(point) => *point,
                    None => [columns[i % columns.len()], rows[i / columns.len()]],
                };
                let apart = |i: usize, [x, y]: [f64; 2]| {
                    let [px, py] = place(i);
                    (px - x).hypot(py - y) > *near
                };
                let mut found: Vec<([f64; 2], f64)> = Vec::new();
                while found.len() < *peaks {
                    let free = |i: usize| found.iter().all(|(at, _)| apart(i, *at));
                    let Some((best, share)) = highest(&shares, free) else {
                        break;
                    };
                    if share <= 0.0 {
                        break;
                    }
                    let at = place(best);
                    let certainty = match scale {
                        HeatScale::Scores => share,
                        // The model spreads one answer over nearby places.
                        _ => (0..shares.len())
                            .filter(|&i| i == best || !apart(i, at))
                            .map(|i| shares[i])
                            .sum::<f64>()
                            .min(1.0),
                    };
                    found.push((at, certainty));
                }
                found.sort_by(|a, b| b.1.total_cmp(&a.1));
                let best = found.first().map_or(0.0, |peak| peak.1);
                found.retain(|peak| sure(peak.1));
                known = !found.is_empty();
                let record = |([x, y], certainty): &([f64; 2], f64)| json!({(parts[0].as_str()): x, (parts[1].as_str()): y, "certainty": certainty});
                if let Some(([x, y], _)) = found.first() {
                    out.insert(parts[0].clone(), json!(x));
                    out.insert(parts[1].clone(), json!(y));
                }
                out.insert("certainty".into(), json!(best));
                out.insert("peaks".into(), found.iter().map(record).collect());
                add_unit(&mut out, unit);
            }
        }
        out.insert(
            "status".into(),
            json!(if known { "ready" } else { "notSure" }),
        );
        Ok(Value::Object(out))
    }

    /// Values the description says are probabilities, checked.
    fn shares(&self, values: &[f32]) -> Result<Vec<f64>, String> {
        let shares = self.unit_range(values)?;
        let total: f64 = shares.iter().sum();
        if (total - 1.0).abs() > 0.05 {
            return Err(format!(
                "the probabilities for {:?} add up to {total:.3} instead of 1: describe the \
                 values as logits if the model has no softmax",
                clip(&self.name)
            ));
        }
        Ok(shares)
    }

    fn unit_range(&self, values: &[f32]) -> Result<Vec<f64>, String> {
        values
            .iter()
            .map(|&v| probability(v, Scale::Probabilities, &self.source))
            .collect()
    }
}

/// One value as a probability.
fn probability(value: f32, scale: Scale, source: &Source) -> Result<f64, String> {
    let value = f64::from(value);
    match scale {
        Scale::Logits => Ok(1.0 / (1.0 + (-value).exp())),
        // Rounding inside the model can overshoot a little.
        Scale::Probabilities if (-1e-3..=1.001).contains(&value) => Ok(value.clamp(0.0, 1.0)),
        Scale::Probabilities => Err(format!(
            "the model's output {:?} has {value} where a probability belongs: describe it as \
             logits, or export the model with its last step included",
            clip(&source.tensor)
        )),
    }
}

fn softmax(values: &[f32]) -> Vec<f64> {
    let top = values.iter().copied().fold(f32::MIN, f32::max);
    let powers: Vec<f64> = values
        .iter()
        .map(|&v| (f64::from(v) - f64::from(top)).exp())
        .collect();
    let total: f64 = powers.iter().sum();
    powers.into_iter().map(|p| p / total).collect()
}

/// The highest value among those `allowed`; the first of equals.
fn highest(values: &[f64], allowed: impl Fn(usize) -> bool) -> Option<(usize, f64)> {
    let mut best: Option<(usize, f64)> = None;
    for (i, &value) in values.iter().enumerate() {
        if best.is_none_or(|(_, top)| value > top) && allowed(i) {
            best = Some((i, value));
        }
    }
    best
}

fn add_unit(out: &mut Answers, unit: &str) {
    if !unit.is_empty() {
        out.insert("unit".into(), json!(unit));
    }
}

fn check_unit(unit: &str) -> Result<(), String> {
    if unit.chars().count() > MAX_NAME || unit.chars().any(char::is_control) {
        return Err(format!(
            "has a unit that is too long or has hidden characters: use up to {MAX_NAME} plain \
             characters"
        ));
    }
    Ok(())
}

fn check_parts(parts: &[String]) -> Result<(), String> {
    if let Some(part) = parts.iter().find(|p| RESERVED.contains(&p.as_str())) {
        return Err(format!(
            "has a part named {part:?}, which Blockwork uses itself: rename the part"
        ));
    }
    distinct("part", parts.iter().map(String::as_str))
}

/// Names must be usable as record fields and tell apart.
fn distinct<'a>(what: &str, names: impl Iterator<Item = &'a str>) -> Result<(), String> {
    let mut seen = BTreeSet::new();
    for name in names {
        let usable = !name.is_empty()
            && name.trim() == name
            && name.chars().count() <= MAX_NAME
            && !name.chars().any(char::is_control);
        if !usable {
            return Err(format!(
                "has the {what} name {:?}: use 1 to {MAX_NAME} characters without spaces at the \
                 ends",
                clip(name)
            ));
        }
        if !seen.insert(name) {
            return Err(format!(
                "has two {what}s named {name:?}: give each its own name"
            ));
        }
    }
    Ok(())
}

/// Text from a model file, short enough to show.
fn clip(text: &str) -> String {
    text.chars().take(120).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(input: Value, outputs: Value) -> Result<Description, String> {
        Description::parse(
            &json!({"format": FORMAT, "input": input, "outputs": outputs}).to_string(),
        )
    }

    fn size() -> Value {
        json!({"width": 4, "height": 2})
    }

    fn refused(input: Value, outputs: Value, why: &str) {
        let error = parse(input, outputs).unwrap_err();
        assert!(error.contains(why), "{error}");
        assert!(error.contains(": "), "no fix in: {error}");
    }

    #[test]
    fn hostile_descriptions_are_refused() {
        let speed = json!([{"name": "speed", "kind": "number"}]);
        for (text, why) in [
            ("", "can't be read"),
            ("[]", "can't be read"),
            (&"[".repeat(100_000), "can't be read"),
            (&" ".repeat(MAX_TEXT + 1), "shorten it"),
            (
                &json!({"format": "blockwork.model.v2", "input": size(), "outputs": speed})
                    .to_string(),
                "update Blockwork",
            ),
            (
                &json!({"format": FORMAT, "input": size(), "outputs": speed, "script": "x"})
                    .to_string(),
                "unknown field",
            ),
        ] {
            let error = Description::parse(text).unwrap_err();
            assert!(error.contains(why), "{error}");
            assert!(error.len() < 400, "too long to show: {}", error.len());
        }
        for (input, why) in [
            (json!({"width": 0, "height": 8}), "pixels a side"),
            (json!({"width": 8, "height": 1_000_000}), "pixels a side"),
            (json!({"width": -8, "height": 8}), "can't be read"),
            (
                json!({"width": 8, "height": 8, "std": [1, 0, 1]}),
                "out of range",
            ),
            (
                json!({"width": 8, "height": 8, "mean": [1e300, 0, 0]}),
                "out of range",
            ),
            (
                json!({"width": 8, "height": 8, "mean": [0.5]}),
                "one for each",
            ),
        ] {
            refused(input, speed.clone(), why);
        }
        let many: Vec<Value> = (0..33)
            .map(|i| json!({"name": format!("n{i}"), "kind": "number"}))
            .collect();
        let labels: Vec<String> = (0..1025).map(|i| i.to_string()).collect();
        for (outputs, why) in [
            (json!([]), "1 to 32"),
            (json!(many), "1 to 32"),
            (json!([speed[0], speed[0]]), "two answers"),
            (json!([{"name": "", "kind": "number"}]), "1 to 64"),
            (json!([{"name": "a\nb", "kind": "number"}]), "1 to 64"),
            (json!([{"name": "a", "kind": "file"}]), "unknown variant"),
            (
                json!([{"name": "a", "kind": "number", "path": "/etc"}]),
                "unknown field",
            ),
            (
                json!([{"name": "a", "kind": "number", "parts": ["status"]}]),
                "rename",
            ),
            (
                json!([{"name": "a", "kind": "number", "parts": ["x", "x"]}]),
                "two parts",
            ),
            (
                json!([{"name": "a", "kind": "number", "min_certainty": 0.5}]),
                "no certainty",
            ),
            (
                json!([{"name": "a", "kind": "yes_no", "min_certainty": 7}]),
                "0 to 1",
            ),
            (
                json!([{"name": "a", "kind": "yes_no", "start": u64::MAX}]),
                "too far",
            ),
            (
                json!([{"name": "a", "kind": "class", "labels": ["one"]}]),
                "2 to 1024",
            ),
            (
                json!([{"name": "a", "kind": "class", "labels": labels}]),
                "2 to 1024",
            ),
            (json!([{"name": "a", "kind": "heatmap"}]), "its places"),
            (
                json!([{"name": "a", "kind": "heatmap", "columns": [1], "rows": [1], "points": [[1, 1]]}]),
                "its places",
            ),
            (
                json!([{"name": "a", "kind": "heatmap", "points": [[1e300, 1]]}]),
                "too large",
            ),
            (
                json!([{"name": "a", "kind": "heatmap", "points": [[1, 1]], "peaks": 99}]),
                "1 to 16",
            ),
            (
                json!([{"name": "a", "kind": "heatmap", "points": [[1, 1]], "peaks": 2}]),
                "near",
            ),
        ] {
            refused(size(), outputs, why);
        }
    }

    #[test]
    fn the_picture_is_averaged_scaled_and_ordered_as_described() {
        let output = json!([{"name": "a", "kind": "number"}]);
        // 2 by 1 blocks of red 0 and 200 average to 100.
        let mut image = Image::new(8, 2);
        for x in 0..8 {
            image.rgba[x * 4] = if x % 2 == 0 { 200 } else { 0 };
            image.rgba[(8 + x) * 4 + 2] = 255;
        }
        let near = |a: f32, b: f32| assert!((a - b).abs() < 1e-5, "{a} isn't {b}");
        let plain = parse(size(), output.clone()).unwrap().input;
        let values = plain.prepare(&image).unwrap();
        assert_eq!(values.len(), 24);
        near(values[0], 100.0 / 255.0);
        near(values[4], 0.0);
        near(values[16 + 4], 1.0);
        let scaled = parse(
            json!({"width": 4, "height": 2, "colors": "bgr", "mean": [0.5, 0, 0], "std": [0.25, 1, 1]}),
            output.clone(),
        )
        .unwrap()
        .input
        .prepare(&image)
        .unwrap();
        near(scaled[0], -2.0);
        near(scaled[4], 2.0);
        near(scaled[16], 100.0 / 255.0);
        let gray = parse(
            json!({"width": 4, "height": 2, "colors": "gray"}),
            output.clone(),
        )
        .unwrap()
        .input
        .prepare(&image)
        .unwrap();
        assert_eq!(gray.len(), 8);
        near(gray[4], 0.114);
        // An 8 by 2 picture padded into 4 by 4 fills one row in the middle.
        let mut white = Image::new(8, 2);
        white.rgba.fill(255);
        let padded = parse(
            json!({"width": 4, "height": 4, "fit": "pad", "mean": [0.5, 0.5, 0.5]}),
            output.clone(),
        )
        .unwrap()
        .input
        .prepare(&white)
        .unwrap();
        for y in 0..4 {
            near(padded[y * 4], if y == 1 { 0.5 } else { -0.5 });
        }
        // Growing a picture repeats its pixels.
        let grown = plain.prepare(&white.crop(0, 0, 1, 1)).unwrap();
        assert!(grown.iter().all(|v| *v == 1.0));
        assert!(plain.prepare(&Image::new(0, 0)).is_err());
    }

    #[test]
    fn one_place_spread_over_neighbours_counts_as_sure() {
        let place = |near: f64| {
            let output = json!([{"name": "at", "kind": "heatmap", "values": "probabilities",
                "columns": [0, 1, 2, 9], "rows": [0], "near": near, "min_certainty": 0.8}]);
            let description = parse(size(), output).unwrap();
            let values = [0.25, 0.45, 0.25, 0.05];
            description.read(|_| Some(&values[..])).unwrap()["at"].clone()
        };
        assert_eq!(place(0.0)["status"], "notSure");
        let sure = place(1.0);
        assert_eq!(
            (&sure["status"], &sure["x"]),
            (&json!("ready"), &json!(1.0))
        );
        assert!((sure["certainty"].as_f64().unwrap() - 0.95).abs() < 1e-6);
    }
}
