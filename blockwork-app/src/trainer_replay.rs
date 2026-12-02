//! Replays a detector over the held-out test split and scores it against
//! the reviewed boxes.

use crate::trainer_project::BoxLabel;
use blockwork_core::{
    detect::{Detection, Detector},
    screen::Image,
};
use serde::Serialize;
use std::{fs, path::PathBuf, time::Instant};

/// A prediction must overlap its box this much to count as a hit.
pub(crate) const MIN_IOU: f64 = 0.5;
/// Recall and precision a model needs on the test split before it can be installed.
pub(crate) const PASS_SHARE: f64 = 0.8;

/// One reviewed test example.
#[derive(Clone)]
pub(crate) struct Case {
    pub(crate) id: String,
    pub(crate) image: PathBuf,
    pub(crate) boxes: Vec<BoxLabel>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
pub(crate) struct Found {
    pub(crate) label: String,
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) width: f64,
    pub(crate) height: f64,
    pub(crate) score: f64,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct CaseResult {
    pub(crate) id: String,
    pub(crate) hits: Vec<Found>,
    pub(crate) misses: Vec<BoxLabel>,
    pub(crate) false_detections: Vec<Found>,
    pub(crate) latency_ms: f64,
}

#[derive(Clone, Debug, Serialize)]
pub(crate) struct Report {
    pub(crate) model: PathBuf,
    pub(crate) sha256: String,
    pub(crate) model_labels: Vec<String>,
    pub(crate) min_score: f64,
    pub(crate) min_iou: f64,
    pub(crate) samples: Vec<CaseResult>,
    pub(crate) hits: usize,
    pub(crate) misses: usize,
    pub(crate) false_detections: usize,
    pub(crate) precision: Option<f64>,
    pub(crate) recall: Option<f64>,
    pub(crate) median_ms: f64,
    pub(crate) slowest_ms: f64,
    pub(crate) passed: bool,
}

fn iou(a: &BoxLabel, b: &Found) -> f64 {
    let (ax2, ay2) = (
        f64::from(a.x) + f64::from(a.width),
        f64::from(a.y) + f64::from(a.height),
    );
    let w = (ax2.min(b.x + b.width) - f64::from(a.x).max(b.x)).max(0.0);
    let h = (ay2.min(b.y + b.height) - f64::from(a.y).max(b.y)).max(0.0);
    let overlap = w * h;
    let union = f64::from(a.width) * f64::from(a.height) + b.width * b.height - overlap;
    if union > 0.0 { overlap / union } else { 0.0 }
}

/// Greedy matching, most confident prediction first. Labels outside the
/// project are ignored, so a general model isn't charged for other classes.
pub(crate) fn score(
    truth: &[BoxLabel],
    found: &[Detection],
    labels: &[String],
    min_score: f64,
) -> (Vec<Found>, Vec<BoxLabel>, Vec<Found>) {
    let mut found: Vec<Found> = found
        .iter()
        .filter(|d| d.score >= min_score)
        .filter_map(|d| {
            let label = labels.iter().find(|l| l.eq_ignore_ascii_case(&d.label))?;
            Some(Found {
                label: label.clone(),
                x: d.x,
                y: d.y,
                width: d.w,
                height: d.h,
                score: d.score,
            })
        })
        .collect();
    found.sort_by(|a, b| b.score.total_cmp(&a.score));
    let mut matched = vec![false; truth.len()];
    let (mut hits, mut falses) = (Vec::new(), Vec::new());
    for prediction in found {
        let best = truth
            .iter()
            .enumerate()
            .filter(|(i, t)| !matched[*i] && t.label == prediction.label)
            .map(|(i, t)| (i, iou(t, &prediction)))
            .filter(|(_, overlap)| *overlap >= MIN_IOU)
            .max_by(|a, b| a.1.total_cmp(&b.1));
        match best {
            Some((i, _)) => {
                matched[i] = true;
                hits.push(prediction);
            }
            None => falses.push(prediction),
        }
    }
    let misses = truth
        .iter()
        .zip(&matched)
        .filter(|(_, m)| !**m)
        .map(|(t, _)| t.clone())
        .collect();
    (hits, misses, falses)
}

/// Runs `detector` on every case. Reads the images only.
pub(crate) fn run(
    cases: &[Case],
    detector: &dyn Detector,
    labels: &[String],
    min_score: f64,
) -> Result<Vec<CaseResult>, String> {
    cases
        .iter()
        .map(|case| {
            let bytes = fs::read(&case.image)
                .map_err(|e| format!("Couldn't read {}. {e}", case.image.display()))?;
            let image = Image::from_png(&bytes)?;
            let started = Instant::now();
            let found = detector.detect(&image)?;
            let latency_ms = started.elapsed().as_secs_f64() * 1000.0;
            let (hits, misses, false_detections) = score(&case.boxes, &found, labels, min_score);
            Ok(CaseResult {
                id: case.id.clone(),
                hits,
                misses,
                false_detections,
                latency_ms,
            })
        })
        .collect()
}

impl Report {
    pub(crate) fn new(
        model: PathBuf,
        sha256: String,
        model_labels: Vec<String>,
        min_score: f64,
        samples: Vec<CaseResult>,
    ) -> Report {
        let hits: usize = samples.iter().map(|s| s.hits.len()).sum();
        let misses: usize = samples.iter().map(|s| s.misses.len()).sum();
        let falses: usize = samples.iter().map(|s| s.false_detections.len()).sum();
        let share = |n: usize, d: usize| (d > 0).then_some(n as f64 / d as f64);
        let precision = share(hits, hits + falses);
        let recall = share(hits, hits + misses);
        let mut times: Vec<f64> = samples.iter().map(|s| s.latency_ms).collect();
        times.sort_by(f64::total_cmp);
        let passed =
            recall.is_some_and(|r| r >= PASS_SHARE) && precision.is_some_and(|p| p >= PASS_SHARE);
        Report {
            model,
            sha256,
            model_labels,
            min_score,
            min_iou: MIN_IOU,
            hits,
            misses,
            false_detections: falses,
            precision,
            recall,
            median_ms: times.get(times.len() / 2).copied().unwrap_or(0.0),
            slowest_ms: times.last().copied().unwrap_or(0.0),
            passed,
            samples,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn truth(label: &str, x: u32, y: u32) -> BoxLabel {
        BoxLabel {
            label: label.into(),
            x,
            y,
            width: 10,
            height: 10,
        }
    }

    fn found(label: &str, x: f64, y: f64, score: f64) -> Detection {
        Detection {
            x,
            y,
            w: 10.0,
            h: 10.0,
            label: label.into(),
            score,
            id: None,
        }
    }

    #[test]
    fn matching_uses_iou_label_and_score() {
        let labels = ["door".to_string(), "sign".to_string()];
        let truth = [
            truth("door", 0, 0),
            truth("door", 40, 0),
            truth("sign", 80, 0),
        ];
        let found = [
            // The weaker duplicate of the first door is a false detection.
            found("door", 1.0, 0.0, 0.7),
            found("Door", 0.0, 0.0, 0.9),
            // Overlaps the second door by 1/3: too little.
            found("door", 45.0, 0.0, 0.9),
            // Right place, wrong label.
            found("door", 80.0, 0.0, 0.9),
            found("sign", 80.0, 0.0, 0.1),
            found("person", 0.0, 0.0, 0.99),
        ];
        let (hits, misses, falses) = score(&truth, &found, &labels, 0.25);
        assert_eq!(hits.len(), 1);
        assert_eq!((hits[0].label.as_str(), hits[0].score), ("door", 0.9));
        assert_eq!(misses, [truth[1].clone(), truth[2].clone()]);
        assert_eq!(
            falses.iter().map(|f| f.x).collect::<Vec<_>>(),
            [45.0, 80.0, 1.0]
        );
        let (hits, misses, falses) = score(&truth[2..], &found, &labels, 0.05);
        assert_eq!((hits.len(), misses.len(), falses.len()), (1, 0, 4));
    }

    #[test]
    fn reports_pass_only_with_enough_recall_and_precision() {
        let case = |hits: usize, misses: usize, falses: usize, ms: f64| CaseResult {
            id: String::new(),
            hits: vec![
                Found {
                    label: "door".into(),
                    x: 0.0,
                    y: 0.0,
                    width: 1.0,
                    height: 1.0,
                    score: 1.0
                };
                hits
            ],
            misses: vec![truth("door", 0, 0); misses],
            false_detections: vec![
                Found {
                    label: "door".into(),
                    x: 0.0,
                    y: 0.0,
                    width: 1.0,
                    height: 1.0,
                    score: 1.0
                };
                falses
            ],
            latency_ms: ms,
        };
        let report = |cases| Report::new(PathBuf::new(), String::new(), vec![], 0.25, cases);
        let good = report(vec![
            case(4, 1, 0, 30.0),
            case(0, 0, 1, 10.0),
            case(0, 0, 0, 20.0),
        ]);
        assert_eq!((good.precision, good.recall), (Some(0.8), Some(0.8)));
        assert!(good.passed);
        assert_eq!((good.median_ms, good.slowest_ms), (20.0, 30.0));
        assert!(!report(vec![case(3, 1, 0, 1.0)]).passed);
        let empty = report(vec![case(0, 0, 0, 1.0)]);
        assert_eq!(
            (empty.precision, empty.recall, empty.passed),
            (None, None, false)
        );
    }
}
