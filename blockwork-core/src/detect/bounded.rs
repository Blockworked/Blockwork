use super::{Detector, Frame, Query, Screen, WindowCapture, detect_shot, detector_for, sort};
use crate::screen::latest::{
    CaptureOptions, FrameError, FrameMeta, FrameReader, LatestFrames, Watermark,
};
use crate::screen::{Rect, Shot};
use blockstitch_core::execution::{Deadline, Interrupted};
use blockstitch_core::value::StructuredValue;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TryRecvError};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const CANCEL_POLL: Duration = Duration::from_millis(5);
const MAX_WINDOW_SESSIONS: usize = 4;
static WINDOW_SESSIONS: Mutex<usize> = Mutex::new(0);

struct WindowSession;

impl Drop for WindowSession {
    fn drop(&mut self) {
        *WINDOW_SESSIONS.lock().unwrap_or_else(|p| p.into_inner()) -= 1;
    }
}

#[derive(Debug, PartialEq, Eq)]
pub enum ObserveError {
    Cancelled,
    Deadline,
    Busy,
    Unavailable,
    StaleFrame,
    SourceChanged,
    Provider(String),
}

impl ObserveError {
    pub fn status(&self) -> &'static str {
        match self {
            Self::Cancelled => "cancelled",
            Self::Deadline => "deadline",
            Self::Busy => "busy",
            Self::Unavailable => "unavailable",
            Self::StaleFrame => "staleFrame",
            Self::SourceChanged => "sourceChanged",
            Self::Provider(_) => "providerError",
        }
    }

    pub fn record(&self) -> StructuredValue {
        let mut fields = std::collections::BTreeMap::from([
            ("schema".into(), json!("blockwork.observation.v1")),
            ("status".into(), json!(self.status())),
            ("detections".into(), json!([])),
        ]);
        if let Self::Provider(reason) = self {
            fields.insert("reason".into(), json!(reason));
        }
        StructuredValue::Record(fields)
    }
}

impl From<String> for ObserveError {
    fn from(error: String) -> Self {
        Self::Provider(error)
    }
}

impl From<FrameError> for ObserveError {
    fn from(error: FrameError) -> Self {
        match error {
            FrameError::Cancelled => Self::Cancelled,
            FrameError::Deadline => Self::Deadline,
            FrameError::Changed => Self::SourceChanged,
            FrameError::Closed => Self::Unavailable,
            FrameError::Unavailable(reason) => Self::Provider(reason),
        }
    }
}

#[derive(Debug)]
pub struct Observation {
    pub sequence: u64,
    pub captured: Instant,
    pub frame: Frame,
    pub capture: Option<FrameMeta>,
    pub detector_image_size: (u32, u32),
}

impl Observation {
    pub fn record(&self) -> StructuredValue {
        let detections: Vec<_> = self
            .frame
            .detections
            .iter()
            .map(|detection| {
                let mut record = detection.observation();
                if let Some(capture) = self.capture {
                    let rect = capture.geometry.normalize(Rect {
                        x: detection.x,
                        y: detection.y,
                        width: detection.w,
                        height: detection.h,
                    });
                    record.insert("normalizedBounds".into(), json!(rect));
                }
                Value::Object(record)
            })
            .collect();
        let mut fields = std::collections::BTreeMap::from_iter(
            [
                ("status", json!("ready")),
                ("sequence", json!(self.sequence)),
                (
                    "frameAgeMs",
                    json!(self.captured.elapsed().as_secs_f64() * 1000.0),
                ),
                ("captureMs", json!(self.frame.capture_ms)),
                ("detectMs", json!(self.frame.detect_ms)),
                ("detectorImage", json!({"width": self.detector_image_size.0, "height": self.detector_image_size.1})),
                ("detections", json!(detections)),
            ]
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value)),
        );
        if let Some(capture) = self.capture {
            fields.extend([
                ("schema".into(), json!("blockwork.observation.v1")),
                ("source".into(), json!(capture.key.source.to_string())),
                (
                    "generation".into(),
                    json!(capture.key.generation.to_string()),
                ),
                ("frameId".into(), json!(capture.key.sequence.to_string())),
                ("window".into(), json!(capture.geometry.window)),
                ("captureRegion".into(), json!(capture.geometry.crop)),
                ("captureScale".into(), json!(capture.geometry.scale)),
            ]);
        }
        StructuredValue::Record(fields)
    }
}

#[derive(Clone, Copy)]
pub struct ObservationOptions {
    pub max_age: Duration,
    /// The longest input edge in pixels. Zero sends the captured image as-is.
    pub max_detector_side: u32,
}

struct SampledFrame {
    captured: Instant,
    frame: Frame,
    capture: Option<FrameMeta>,
    detector_image_size: (u32, u32),
}

type Sample = Result<SampledFrame, ObserveError>;

enum Source {
    OneShot(Box<dyn WindowCapture + Send>),
    Latest(FrameReader),
}

struct Request {
    deadline: Instant,
    options: ObservationOptions,
    after: Option<Instant>,
    watermark: Watermark,
    abandoned: Arc<AtomicBool>,
    reply: SyncSender<Sample>,
}

impl Request {
    fn check(&self) -> Result<(), ObserveError> {
        check_budget(self.deadline, self.abandoned.load(Ordering::Acquire))
    }

    fn check_frame(&self, captured: Instant) -> Result<(), ObserveError> {
        if captured.elapsed() > self.options.max_age
            || self.after.is_some_and(|after| captured <= after)
        {
            return Err(ObserveError::StaleFrame);
        }
        Ok(())
    }

    fn sample(&self, query: &Query, source: &Source, detector: &dyn Detector) -> Sample {
        self.check()?;
        let capture = match source {
            Source::OneShot(capture) => capture,
            Source::Latest(latest) => {
                let shot =
                    latest.wait(self.watermark, self.options.max_age, self.deadline, || {
                        self.abandoned.load(Ordering::Acquire)
                    })?;
                let capture_ms = shot
                    .meta
                    .finished
                    .duration_since(shot.meta.started)
                    .as_secs_f64()
                    * 1000.0;
                let (mut frame, detector_image_size) = self.detect(
                    query,
                    &shot.shot,
                    shot.meta.geometry.window,
                    capture_ms,
                    detector,
                )?;
                frame.detections.retain(|detection| {
                    [
                        detection.x,
                        detection.y,
                        detection.w,
                        detection.h,
                        detection.score,
                    ]
                    .into_iter()
                    .all(f64::is_finite)
                        && detection.w > 0.0
                        && detection.h > 0.0
                });
                latest.validate(shot.meta.key)?;
                return Ok(SampledFrame {
                    captured: shot.shot.captured,
                    frame,
                    capture: Some(shot.meta),
                    detector_image_size,
                });
            }
        };
        let started = Instant::now();
        let shot = capture
            .capture_window(&query.pattern, query.by)
            .map_err(ObserveError::Provider)?;
        let capture_ms = started.elapsed().as_secs_f64() * 1000.0;
        if self
            .watermark
            .after_time
            .is_some_and(|after| started <= after || shot.captured <= after)
        {
            return Err(ObserveError::StaleFrame);
        }
        let window = Rect {
            x: shot.origin.0,
            y: shot.origin.1,
            width: f64::from(shot.image.width) / shot.scale,
            height: f64::from(shot.image.height) / shot.scale,
        };
        let (frame, detector_image_size) =
            self.detect(query, &shot, window, capture_ms, detector)?;
        Ok(SampledFrame {
            captured: shot.captured,
            frame,
            capture: None,
            detector_image_size,
        })
    }

    fn detect(
        &self,
        query: &Query,
        shot: &Shot,
        window: Rect,
        capture_ms: f64,
        detector: &dyn Detector,
    ) -> Result<(Frame, (u32, u32)), ObserveError> {
        self.check()?;
        let captured = shot.captured;
        self.check_frame(captured)?;
        let mut detector_image_size = (shot.image.width, shot.image.height);
        let mut frame = detect_shot(query, shot, window, capture_ms, |source| {
            self.check()?;
            self.check_frame(captured)?;
            let factor = source.downscale_factor(self.options.max_detector_side);
            let shrunk;
            let image = if factor > 1 {
                shrunk = source.downscale(self.options.max_detector_side);
                &shrunk
            } else {
                source
            };
            detector_image_size = (image.width, image.height);
            self.check()?;
            self.check_frame(captured)?;
            let result = detector.detect_until(image, self.deadline);
            self.check()?;
            let mut detections = result.map_err(ObserveError::from)?;
            if factor > 1 {
                for detection in &mut detections {
                    let x = |edge| source_edge(edge, factor, image.width, source.width);
                    let y = |edge| source_edge(edge, factor, image.height, source.height);
                    let right = x(detection.x + detection.w);
                    let bottom = y(detection.y + detection.h);
                    detection.x = x(detection.x);
                    detection.y = y(detection.y);
                    detection.w = right - detection.x;
                    detection.h = bottom - detection.y;
                }
            }
            Ok::<_, ObserveError>(detections)
        })?;
        self.check()?;
        sort(&mut frame.detections, query.sort, frame.crosshair);
        Ok((frame, detector_image_size))
    }
}

/// The last box-average bin can cover fewer source pixels than the others.
fn source_edge(value: f64, factor: u32, scaled: u32, original: u32) -> f64 {
    let last = scaled.saturating_sub(1);
    let edge = last * factor;
    if value <= f64::from(last) {
        value * f64::from(factor)
    } else {
        f64::from(edge) + (value - f64::from(last)) * f64::from(original - edge)
    }
}

fn check_budget(deadline: Instant, cancelled: bool) -> Result<(), ObserveError> {
    Deadline::at(deadline)
        .check(Instant::now(), cancelled)
        .map_err(|error| match error {
            Interrupted::Cancelled => ObserveError::Cancelled,
            Interrupted::DeadlineExceeded => ObserveError::Deadline,
        })
}

/// Opt-in worker for one query and detector. A provider that outlives a
/// request keeps this worker busy until it returns.
pub struct ObservationWorker {
    requests: SyncSender<Request>,
    abandoned_reply: Option<Receiver<Sample>>,
    last_capture: Option<Instant>,
    sequence: u64,
    latest: Option<LatestFrames>,
    watermark: Watermark,
    focus_source: Option<Arc<OnceLock<FocusSource>>>,
    focus_sample: Option<(FrameMeta, Instant)>,
}

pub(crate) struct WindowEvidence {
    frames: FrameReader,
    pub(crate) key: crate::screen::latest::FrameKey,
    pub(crate) captured: Instant,
    pub(crate) fresh_until: Instant,
}

impl WindowEvidence {
    pub(crate) fn validate(&self) -> Result<(), String> {
        self.frames
            .validate(self.key)
            .map_err(|_| "Observed window capture changed".into())
    }
}

enum FocusSource {
    Window(crate::window::WindowRef),
    Installed(Arc<dyn crate::screen::FrameSource>),
}

impl ObservationWorker {
    /// The capture thread resolves and pins the first matching window. The
    /// detector and capture threads retain admission until both have exited.
    pub(crate) fn for_latest_window(mut query: Query) -> Result<Self, ObserveError> {
        {
            let mut active = WINDOW_SESSIONS.lock().unwrap_or_else(|p| p.into_inner());
            if *active >= MAX_WINDOW_SESSIONS {
                return Err(ObserveError::Busy);
            }
            *active += 1;
        }
        let session = Arc::new(WindowSession);
        let capture_session = session.clone();
        let pattern = query.pattern.clone();
        let by = query.by;
        let focus_source = Arc::new(OnceLock::new());
        if let Some(source) = crate::screen::installed_source() {
            let _ = focus_source.set(FocusSource::Installed(source));
        }
        let capture_source = focus_source.clone();
        let options = CaptureOptions {
            region: query.region.take(),
            max_pixels: 3840 * 2160,
            ..CaptureOptions::default()
        };
        let frames = LatestFrames::start(options, move || {
            let _session = &capture_session;
            if capture_source.get().is_none() {
                let window = crate::window::resolve(&pattern, by)?;
                let _ = capture_source.set(FocusSource::Window(window));
            }
            match capture_source.get().unwrap() {
                FocusSource::Window(window) => crate::screen::capture_resolved(window, false),
                FocusSource::Installed(source) => {
                    let shot = source.shot()?;
                    let bounds = Rect {
                        x: shot.origin.0,
                        y: shot.origin.1,
                        width: f64::from(shot.image.width) / shot.scale,
                        height: f64::from(shot.image.height) / shot.scale,
                    };
                    Ok((bounds, shot))
                }
            }
        })
        .map_err(|error| ObserveError::Provider(error.to_string()))?;
        let detector = query.detector.clone();
        let mut worker = Self::launch(
            query,
            Source::Latest(frames.reader()),
            Some(frames),
            move || detector_for(&detector),
            Some(session),
        )
        .map_err(|error| ObserveError::Provider(error.to_string()))?;
        worker.focus_source = Some(focus_source);
        Ok(worker)
    }

    pub fn for_screen(query: Query) -> std::io::Result<Self> {
        let detector = query.detector.clone();
        Self::start(query, Screen, move || detector_for(&detector))
    }

    pub fn start(
        query: Query,
        capture: impl WindowCapture + Send + 'static,
        open_detector: impl FnOnce() -> Result<Box<dyn Detector>, String> + Send + 'static,
    ) -> std::io::Result<Self> {
        Self::launch(
            query,
            Source::OneShot(Box::new(capture)),
            None,
            open_detector,
            None,
        )
    }

    pub fn start_latest(
        query: Query,
        frames: LatestFrames,
        open_detector: impl FnOnce() -> Result<Box<dyn Detector>, String> + Send + 'static,
    ) -> std::io::Result<Self> {
        Self::launch(
            query,
            Source::Latest(frames.reader()),
            Some(frames),
            open_detector,
            None,
        )
    }

    fn launch(
        query: Query,
        source: Source,
        latest: Option<LatestFrames>,
        open_detector: impl FnOnce() -> Result<Box<dyn Detector>, String> + Send + 'static,
        session: Option<Arc<WindowSession>>,
    ) -> std::io::Result<Self> {
        let (requests, incoming) = mpsc::sync_channel::<Request>(1);
        std::thread::Builder::new()
            .name("bounded-observation".into())
            .spawn(move || {
                let _session = session;
                let detector = open_detector();
                while let Ok(request) = incoming.recv() {
                    let result = match &detector {
                        Ok(detector) => request.sample(&query, &source, &**detector),
                        Err(error) => Err(ObserveError::Provider(error.clone())),
                    };
                    let _ = request.reply.send(result);
                }
            })?;
        Ok(Self {
            requests,
            abandoned_reply: None,
            last_capture: None,
            sequence: 0,
            latest,
            watermark: Watermark::default(),
            focus_source: None,
            focus_sample: None,
        })
    }

    /// Advance the capture barrier after a controller action and any settle interval.
    /// The last successful frame's source generation still applies.
    pub fn set_capture_barrier(&mut self, barrier: Instant) {
        self.watermark.after_time = Some(
            self.watermark
                .after_time
                .map_or(barrier, |old| old.max(barrier)),
        );
    }

    pub(crate) fn discard_focus_sample(&mut self) {
        self.focus_sample = None;
    }

    /// Consume the most recent observation before advancing the controller.
    pub(crate) fn focus_check(
        &mut self,
    ) -> Result<(Instant, impl Fn() -> Result<(), String> + Send + 'static), String> {
        if self.focus_sample.is_none() {
            return Err("Observe the window before pulsing the controller".into());
        }
        let (evidence, check) = self.take_window_evidence()?;
        Ok((evidence.fresh_until, check))
    }

    pub(crate) fn take_window_evidence(
        &mut self,
    ) -> Result<
        (
            WindowEvidence,
            impl Fn() -> Result<(), String> + Send + 'static,
        ),
        String,
    > {
        let (meta, fresh_until) = self
            .focus_sample
            .take()
            .ok_or("Observe the window before sending guarded controller input")?;
        let frames = self
            .latest
            .as_ref()
            .ok_or("Window capture is unavailable")?;
        let source = self
            .focus_source
            .clone()
            .ok_or("Window focus is unavailable")?;
        let evidence = WindowEvidence {
            frames: frames.reader(),
            key: meta.key,
            captured: self.last_capture.ok_or("Window capture is unavailable")?,
            fresh_until,
        };
        let focus_frames = frames.reader();
        Ok((evidence, move || {
            let changed = || "Observed window capture changed".to_string();
            focus_frames.validate(meta.key).map_err(|_| changed())?;
            let focused = match source.get().ok_or("Observed window is unavailable")? {
                FocusSource::Window(window) => crate::window::is_focused(window)?,
                FocusSource::Installed(source) => source.focused()?,
            };
            if !focused {
                return Err("Observed window lost focus".into());
            }
            focus_frames.validate(meta.key).map_err(|_| changed())
        }))
    }

    /// Accepts only frames newer than the last successful observation in this worker.
    /// Keep the cancellation check nonblocking. Recheck the deadline and frame age before input.
    pub fn observe(
        &mut self,
        deadline: Instant,
        max_age: Duration,
        cancelled: impl Fn() -> bool,
    ) -> Result<Observation, ObserveError> {
        self.observe_with_options(
            deadline,
            ObservationOptions {
                max_age,
                max_detector_side: 0,
            },
            cancelled,
        )
    }

    pub fn observe_with_options(
        &mut self,
        deadline: Instant,
        options: ObservationOptions,
        cancelled: impl Fn() -> bool,
    ) -> Result<Observation, ObserveError> {
        self.discard_focus_sample();
        check_budget(deadline, cancelled())?;
        if let Some(reply) = &self.abandoned_reply {
            match reply.try_recv() {
                Ok(_) => self.abandoned_reply = None,
                Err(TryRecvError::Empty) => return Err(ObserveError::Busy),
                Err(TryRecvError::Disconnected) => return Err(ObserveError::Unavailable),
            }
        }

        let (reply, result) = mpsc::sync_channel(1);
        let abandoned = Arc::new(AtomicBool::new(false));
        self.requests
            .try_send(Request {
                deadline,
                options,
                after: self.last_capture,
                watermark: self.watermark,
                abandoned: abandoned.clone(),
                reply,
            })
            .map_err(|error| match error {
                mpsc::TrySendError::Full(_) => ObserveError::Busy,
                mpsc::TrySendError::Disconnected(_) => ObserveError::Unavailable,
            })?;

        loop {
            if let Err(error) = check_budget(deadline, cancelled()) {
                abandoned.store(true, Ordering::Release);
                self.abandoned_reply = Some(result);
                return Err(error);
            }
            let wait = deadline
                .saturating_duration_since(Instant::now())
                .min(CANCEL_POLL);
            match result.recv_timeout(wait) {
                Ok(sample) => {
                    check_budget(deadline, cancelled())?;
                    let SampledFrame {
                        captured,
                        frame,
                        capture,
                        detector_image_size,
                    } = sample?;
                    if captured.elapsed() > options.max_age {
                        return Err(ObserveError::StaleFrame);
                    }
                    if let (Some(latest), Some(meta)) = (&self.latest, capture) {
                        latest.validate(meta.key)?;
                        self.watermark.after = Some(meta.key);
                        self.focus_sample = captured
                            .checked_add(options.max_age)
                            .map(|until| (meta, until));
                    }
                    self.last_capture = Some(captured);
                    self.sequence += 1;
                    return Ok(Observation {
                        sequence: self.sequence,
                        captured,
                        frame,
                        capture,
                        detector_image_size,
                    });
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(ObserveError::Unavailable),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detect::tests::{FakeDetector, boxed, query};
    use crate::screen::{Image, Shot};
    use crate::window::MatchBy;
    use std::sync::atomic::AtomicUsize;

    struct Capture<F>(F);
    impl<F: Fn() -> Instant> WindowCapture for Capture<F> {
        fn capture_window(&self, _: &str, _: MatchBy) -> Result<Shot, String> {
            Ok(Shot {
                captured: (self.0)(),
                image: Image::new(10, 10),
                origin: (0.0, 0.0),
                scale: 1.0,
            })
        }
    }

    struct Inference<F>(F);
    impl<F: Fn()> Detector for Inference<F> {
        fn detect(&self, _: &Image) -> Result<Vec<crate::detect::Detection>, String> {
            (self.0)();
            Ok(vec![boxed(1.0, 2.0, 3.0, 4.0, "gate", 0.9)])
        }
    }

    const BUDGET: Duration = Duration::from_millis(250);
    const MAX_AGE: Duration = Duration::from_secs(1);

    #[test]
    fn downscaled_crop_maps_partial_bins_back_to_the_high_dpi_window() {
        struct EdgeDetector;
        impl Detector for EdgeDetector {
            fn detect(&self, image: &Image) -> Result<Vec<crate::detect::Detection>, String> {
                assert_eq!((image.width, image.height), (2, 2));
                Ok(vec![boxed(1.25, 1.5, 0.75, 0.5, "gate", 1.0)])
            }
        }

        let window = Rect {
            x: -12.0,
            y: -8.0,
            width: 3.5,
            height: 2.5,
        };
        let frames = LatestFrames::start(
            CaptureOptions {
                region: Some(Rect {
                    x: 0.5,
                    y: 0.0,
                    width: 2.5,
                    height: 2.5,
                }),
                ..Default::default()
            },
            move || {
                Ok((
                    window,
                    Shot {
                        image: Image::new(7, 5),
                        origin: (window.x, window.y),
                        scale: 2.0,
                        captured: Instant::now(),
                    },
                ))
            },
        )
        .unwrap();
        let mut worker = ObservationWorker::start_latest(query("gate", 0.0), frames, || {
            Ok(Box::new(EdgeDetector))
        })
        .unwrap();
        let observation = worker
            .observe_with_options(
                Instant::now() + BUDGET,
                ObservationOptions {
                    max_age: MAX_AGE,
                    max_detector_side: 2,
                },
                || false,
            )
            .unwrap();
        assert_eq!(observation.detector_image_size, (2, 2));
        assert_eq!(observation.capture.unwrap().geometry.image_size, (5, 5));
        let detection = &observation.frame.detections[0];
        assert_eq!(
            [detection.x, detection.y, detection.w, detection.h],
            [-9.75, -6.0, 0.75, 0.5]
        );
        let StructuredValue::Record(record) = observation.record() else {
            panic!("expected record")
        };
        assert_eq!(record["detectorImage"], json!({"width": 2, "height": 2}));
        assert_eq!(
            record["detections"][0]["normalizedBounds"],
            json!({
                "x": 2.25 / 3.5, "y": 0.8, "width": 0.75 / 3.5, "height": 0.2,
            })
        );
    }

    fn stalled_stage(stall_capture: bool) {
        let (release, blocked) = mpsc::channel();
        let entered = Arc::new(AtomicBool::new(false));
        let calls = Arc::new(AtomicUsize::new(0));
        let stall = move || {
            if !entered.swap(true, Ordering::AcqRel) {
                blocked.recv().unwrap();
            }
        };
        let counter = calls.clone();
        let (capture_stall, detect_stall) = if stall_capture {
            (Some(stall), None)
        } else {
            (None, Some(stall))
        };
        let mut worker = ObservationWorker::start(
            query("gate", 0.0),
            Capture(move || {
                if let Some(stall) = &capture_stall {
                    stall();
                }
                Instant::now()
            }),
            move || {
                Ok(Box::new(Inference(move || {
                    counter.fetch_add(1, Ordering::Relaxed);
                    if let Some(stall) = &detect_stall {
                        stall();
                    }
                })))
            },
        )
        .unwrap();

        let started = Instant::now();
        assert_eq!(
            worker
                .observe(started + BUDGET, MAX_AGE, || false)
                .unwrap_err(),
            ObserveError::Deadline
        );
        assert!(started.elapsed() < Duration::from_millis(350));
        assert_eq!(
            worker
                .observe(Instant::now() + BUDGET, MAX_AGE, || false)
                .unwrap_err(),
            ObserveError::Busy
        );
        assert_eq!(calls.load(Ordering::Relaxed), usize::from(!stall_capture));
        release.send(()).unwrap();

        let deadline = Instant::now() + MAX_AGE;
        let observation = loop {
            match worker.observe(deadline, MAX_AGE, || false) {
                Err(ObserveError::Busy) => std::thread::sleep(Duration::from_millis(1)),
                other => break other.unwrap(),
            }
        };
        assert_eq!(
            calls.load(Ordering::Relaxed),
            1 + usize::from(!stall_capture)
        );
        assert_eq!(observation.sequence, 1);
        let StructuredValue::Record(record) = observation.record() else {
            panic!("expected an observation record");
        };
        assert_eq!(record["status"], "ready");
        assert_eq!(record["detections"][0]["label"], "gate");
    }

    #[test]
    fn stalled_capture_cannot_start_inference_after_deadline() {
        stalled_stage(true);
    }

    #[test]
    fn stalled_inference_cannot_publish_late_results() {
        stalled_stage(false);
    }

    #[test]
    fn cancellation_releases_the_caller_while_capture_is_blocked() {
        let (release, blocked) = mpsc::channel();
        let entered = Arc::new(AtomicBool::new(false));
        let ready = entered.clone();
        let mut worker = ObservationWorker::start(
            query("", 0.0),
            Capture(move || {
                ready.store(true, Ordering::Release);
                blocked.recv().unwrap();
                Instant::now()
            }),
            || Ok(Box::new(FakeDetector(Vec::new()))),
        )
        .unwrap();
        let outcome = worker.observe(Instant::now() + MAX_AGE, MAX_AGE, || {
            entered.load(Ordering::Acquire)
        });
        release.send(()).unwrap();
        assert_eq!(outcome.unwrap_err(), ObserveError::Cancelled);
    }

    #[test]
    fn rejects_expired_requests_and_repeated_and_old_frames() {
        let captured = Instant::now();
        let mut worker =
            ObservationWorker::start(query("", 0.0), Capture(move || captured), || {
                Ok(Box::new(FakeDetector(Vec::new())))
            })
            .unwrap();
        assert_eq!(
            worker
                .observe(Instant::now(), MAX_AGE, || false)
                .unwrap_err(),
            ObserveError::Deadline
        );
        assert_eq!(
            worker
                .observe(Instant::now() + BUDGET, Duration::ZERO, || false)
                .unwrap_err(),
            ObserveError::StaleFrame
        );
        let ready = worker
            .observe(Instant::now() + BUDGET, MAX_AGE, || false)
            .unwrap();
        assert_eq!(ready.sequence, 1);
        assert_eq!(
            worker
                .observe(Instant::now() + BUDGET, MAX_AGE, || false)
                .unwrap_err(),
            ObserveError::StaleFrame
        );
    }

    #[test]
    fn latest_observation_keeps_window_geometry_with_a_high_dpi_crop() {
        use crate::screen::latest::CaptureOptions;

        let window = Rect {
            x: -100.0,
            y: -40.0,
            width: 80.0,
            height: 40.0,
        };
        let options = CaptureOptions {
            region: Some(Rect {
                x: 10.0,
                y: 5.0,
                width: 40.0,
                height: 20.0,
            }),
            ..CaptureOptions::default()
        };
        let frames = LatestFrames::start(options, move || {
            Ok((
                window,
                Shot {
                    image: Image::new(160, 80),
                    origin: (window.x, window.y),
                    scale: 2.0,
                    captured: Instant::now(),
                },
            ))
        })
        .unwrap();
        let mut worker = ObservationWorker::start_latest(query("gate", 0.0), frames, || {
            Ok(Box::new(FakeDetector(vec![boxed(
                20.0, 10.0, 16.0, 8.0, "gate", 0.9,
            )])))
        })
        .unwrap();
        let observation = worker
            .observe(Instant::now() + BUDGET, MAX_AGE, || false)
            .unwrap();
        let geometry = observation.capture.unwrap().geometry;
        assert_eq!(geometry.window, window);
        assert_eq!(
            geometry.crop,
            Rect {
                x: -90.0,
                y: -35.0,
                width: 40.0,
                height: 20.0
            }
        );
        assert_eq!(geometry.image_size, (80, 40));
        assert_eq!(observation.frame.crosshair, (-60.0, -20.0));
        assert_eq!(observation.frame.detections[0].x, -80.0);
        let StructuredValue::Record(record) = observation.record() else {
            panic!("expected an observation record");
        };
        assert_eq!(record["schema"], "blockwork.observation.v1");
        assert!(record["frameId"].is_string());
        assert_eq!(
            record["detections"][0]["normalizedBounds"],
            json!({
                "x": 0.25, "y": 0.25, "width": 0.1, "height": 0.1
            })
        );
        let mut value = blockstitch_core::value::Value::Structured {
            value: StructuredValue::Record(record),
        };
        let wire = serde_json::to_string(&value).unwrap();
        let mut decoded: blockstitch_core::value::Value = serde_json::from_str(&wire).unwrap();
        if let (
            blockstitch_core::value::Value::Structured {
                value: StructuredValue::Record(before),
            },
            blockstitch_core::value::Value::Structured {
                value: StructuredValue::Record(after),
            },
        ) = (&mut value, &mut decoded)
        {
            for key in ["frameAgeMs", "captureMs", "detectMs"] {
                let before = before.remove(key).unwrap().as_f64().unwrap();
                let after = after.remove(key).unwrap().as_f64().unwrap();
                assert!((before - after).abs() < 0.000_001, "changed {key}");
            }
        }
        assert_eq!(decoded, value);

        let barrier = Instant::now() + Duration::from_millis(5);
        worker.set_capture_barrier(barrier);
        let next = worker
            .observe(Instant::now() + BUDGET, MAX_AGE, || false)
            .unwrap();
        assert!(next.capture.unwrap().started > barrier);
        assert!(next.capture.unwrap().key.sequence > observation.capture.unwrap().key.sequence);
    }

    #[test]
    fn inference_started_before_a_resize_is_discarded() {
        use crate::screen::latest::CaptureOptions;

        let width = Arc::new(AtomicUsize::new(10));
        let current_width = width.clone();
        let frames = LatestFrames::start(
            CaptureOptions {
                interval: Duration::from_millis(5),
                ..CaptureOptions::default()
            },
            move || {
                let width = current_width.load(Ordering::Acquire) as u32;
                Ok((
                    Rect {
                        x: 0.0,
                        y: 0.0,
                        width: f64::from(width),
                        height: 10.0,
                    },
                    Shot {
                        image: Image::new(width, 10),
                        origin: (0.0, 0.0),
                        scale: 1.0,
                        captured: Instant::now(),
                    },
                ))
            },
        )
        .unwrap();
        let (started, inferring) = mpsc::channel();
        let (resume, blocked) = mpsc::channel();
        let mut worker =
            ObservationWorker::start_latest(query("gate", 0.0), frames.clone(), move || {
                Ok(Box::new(Inference(move || {
                    started.send(()).unwrap();
                    blocked.recv_timeout(MAX_AGE).unwrap();
                })))
            })
            .unwrap();
        let wait =
            std::thread::spawn(move || worker.observe(Instant::now() + MAX_AGE, MAX_AGE, || false));
        inferring.recv_timeout(MAX_AGE).unwrap();
        let old = frames.latest(MAX_AGE).unwrap().unwrap().meta.key;
        width.store(20, Ordering::Release);
        assert_eq!(
            frames
                .wait(
                    Watermark {
                        after: Some(old),
                        after_time: None
                    },
                    MAX_AGE,
                    Instant::now() + MAX_AGE,
                    || false,
                )
                .err(),
            Some(FrameError::Changed)
        );
        resume.send(()).unwrap();
        assert_eq!(
            wait.join().unwrap().unwrap_err(),
            ObserveError::SourceChanged
        );
    }
}
