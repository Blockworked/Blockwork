use super::{Detector, Frame, Query, Screen, WindowCapture, detect_shot, detector_for, sort};
use crate::screen::latest::{
    CaptureOptions, FrameError, FrameMeta, FrameReader, LatestFrames, Watermark,
};
use crate::screen::{Rect, Shot};
use blockstitch_core::execution::{Deadline, Interrupted};
use blockstitch_core::value::StructuredValue;
use serde_json::{Value, json};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender};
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

/// Where one observation's time went. Capture and detector times are in `Frame`.
#[derive(Debug, Clone, Copy)]
pub struct Timing {
    /// The picture shows the window no earlier than this.
    pub capture_started: Instant,
    /// How long the picture waited for the detector.
    pub queued: Duration,
    /// How long the finished result waited for the macro.
    pub held: Duration,
    /// Time between this picture and the previous observation's.
    pub interval: Option<Duration>,
    /// Pictures taken since the previous observation and never looked at.
    pub skipped: u64,
}

#[derive(Debug)]
pub struct Observation {
    pub sequence: u64,
    pub captured: Instant,
    pub frame: Frame,
    pub capture: Option<FrameMeta>,
    pub detector_image_size: (u32, u32),
    pub timing: Timing,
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
                ("queueMs", json!(milliseconds(self.timing.queued))),
                ("holdMs", json!(milliseconds(self.timing.held))),
                (
                    "delayMs",
                    json!(milliseconds(self.timing.capture_started.elapsed())),
                ),
                ("skippedFrames", json!(self.timing.skipped)),
                ("detectorImage", json!({"width": self.detector_image_size.0, "height": self.detector_image_size.1})),
                ("detections", json!(detections)),
            ]
            .into_iter()
            .map(|(key, value)| (key.to_owned(), value)),
        );
        if let Some(interval) = self.timing.interval {
            fields.insert("intervalMs".into(), json!(milliseconds(interval)));
        }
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
        // Only models that give answers add these, so box records stay as they were.
        if let Some(answers) = &self.frame.answers {
            fields.insert("answers".into(), json!(answers));
            fields.insert("capturedAtMs".into(), json!(unix_ms(self.captured)));
        }
        StructuredValue::Record(fields)
    }
}

/// When `at` was, in milliseconds since 1970.
fn unix_ms(at: Instant) -> f64 {
    let since_1970 = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default();
    (since_1970.saturating_sub(at.elapsed()).as_secs_f64() * 1000.0).round()
}

#[derive(Clone, Copy, PartialEq)]
pub struct ObservationOptions {
    pub max_age: Duration,
    /// The longest input edge in pixels. Zero sends the captured image as-is.
    pub max_detector_side: u32,
    /// The least time between two looks. With one, a window worker takes
    /// pictures on demand and prepares the next look while the caller uses
    /// this one. `None` keeps the capture source's own interval.
    pub period: Option<Duration>,
}

fn milliseconds(time: Duration) -> f64 {
    time.as_secs_f64() * 1000.0
}

/// A running estimate of a stage or gap: falls at once and rises slowly, so
/// work timed by it errs toward starting early.
fn quicker(estimate: Option<Duration>, sample: Duration) -> Duration {
    estimate.map_or(sample, |old| sample.min((old * 3 + sample) / 4))
}

struct SampledFrame {
    capture_started: Instant,
    captured: Instant,
    queued: Duration,
    ready: Instant,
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
    signals: Arc<Signals>,
    /// Set for a look made ahead of the caller: when to pick its picture.
    not_before: Option<Instant>,
    /// Set while looks overlap: how long the caller takes between them.
    overlap: Option<Duration>,
    reply: SyncSender<Sample>,
}

#[derive(Default)]
struct Signals {
    abandoned: AtomicBool,
    /// The caller is waiting now, so a look made ahead stops pacing itself.
    asked: AtomicBool,
}

impl Request {
    fn check(&self) -> Result<(), ObserveError> {
        check_budget(self.deadline, self.abandoned())
    }

    fn abandoned(&self) -> bool {
        self.signals.abandoned.load(Ordering::Acquire)
    }

    fn pace(&self) -> Result<(), ObserveError> {
        while let Some(wait) = self
            .not_before
            .and_then(|at| at.checked_duration_since(Instant::now()))
            .filter(|wait| !wait.is_zero())
        {
            self.check()?;
            if self.signals.asked.load(Ordering::Acquire) {
                break;
            }
            std::thread::sleep(wait.min(CANCEL_POLL));
        }
        Ok(())
    }

    fn check_frame(&self, captured: Instant) -> Result<(), ObserveError> {
        if captured.elapsed() > self.options.max_age
            || self.after.is_some_and(|after| captured <= after)
        {
            return Err(ObserveError::StaleFrame);
        }
        Ok(())
    }

    fn sample(
        &self,
        query: &Query,
        source: &Source,
        detector: &dyn Detector,
        detect_time: &mut Option<Duration>,
    ) -> Sample {
        self.check()?;
        let capture = match source {
            Source::OneShot(capture) => capture,
            Source::Latest(latest) => {
                self.pace()?;
                let shot = latest.wait(
                    self.watermark,
                    self.options.max_age,
                    self.deadline,
                    self.options.period,
                    || self.abandoned(),
                )?;
                let picked = Instant::now();
                if let (Some(period), Some(gap)) = (self.options.period, self.overlap) {
                    // Time the next picture to be ready as the detector frees
                    // up: sooner makes it old, later leaves the detector idle.
                    let free = picked + detect_time.unwrap_or_default().max(gap);
                    let start = free.checked_sub(latest.capture_time()).unwrap_or(picked);
                    latest.want(start, period);
                }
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
                *detect_time = Some(quicker(*detect_time, picked.elapsed()));
                return Ok(SampledFrame {
                    capture_started: shot.meta.started,
                    captured: shot.shot.captured,
                    queued: picked.duration_since(shot.meta.finished),
                    ready: Instant::now(),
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
            capture_started: started,
            captured: shot.captured,
            queued: Duration::ZERO,
            ready: Instant::now(),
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
        let mut answers = None;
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
            let result = detector.look(image, self.deadline);
            self.check()?;
            let seen = result.map_err(ObserveError::from)?;
            answers = seen.answers;
            let mut detections = seen.detections;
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
        frame.answers = answers;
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
    ahead: Option<Ahead>,
    /// Whether the caller moved the capture barrier since its last look.
    barrier_moved: bool,
    /// Whether the last look failed; the next one then keeps the slow pace.
    failed: bool,
    /// When the last look was handed over, and how long callers take to ask
    /// for the next one.
    returned: Option<Instant>,
    gap: Option<Duration>,
    stats: Stats,
    last_capture: Option<Instant>,
    last_started: Option<Instant>,
    sequence: u64,
    latest: Option<LatestFrames>,
    watermark: Watermark,
    focus_source: Option<Arc<OnceLock<FocusSource>>>,
    focus_sample: Option<(FrameMeta, Instant)>,
}

/// A look started before the caller asked for it.
struct Ahead {
    result: Receiver<Sample>,
    signals: Arc<Signals>,
    options: ObservationOptions,
}

/// Totals for the log line a worker leaves when it ends.
#[derive(Default)]
struct Stats {
    first: Option<Instant>,
    last: Option<Instant>,
    looks: u32,
    skipped: u64,
    capture_ms: f64,
    queue_ms: f64,
    detect_ms: f64,
    hold_ms: f64,
    delay_ms: f64,
    worst_delay_ms: f64,
}

impl Stats {
    fn add(&mut self, observation: &Observation) {
        let now = Instant::now();
        let timing = &observation.timing;
        let delay = milliseconds(now.duration_since(timing.capture_started));
        self.first.get_or_insert(now);
        self.last = Some(now);
        self.looks += 1;
        self.skipped += timing.skipped;
        self.capture_ms += observation.frame.capture_ms;
        self.queue_ms += milliseconds(timing.queued);
        self.detect_ms += observation.frame.detect_ms;
        self.hold_ms += milliseconds(timing.held);
        self.delay_ms += delay;
        self.worst_delay_ms = self.worst_delay_ms.max(delay);
    }

    fn report(&self) {
        let (Some(first), Some(last)) = (self.first, self.last) else {
            return;
        };
        let seconds = last.duration_since(first).as_secs_f64();
        if self.looks < 2 || seconds <= 0.0 {
            return;
        }
        let looks = f64::from(self.looks);
        tracing::info!(
            "Observed a window for {seconds:.1} s at {:.1} looks/s: {:.0} ms behind on average, {:.0} ms at worst (capture {:.1}, queue {:.1}, detector {:.1}, hold {:.1} ms), {} pictures skipped",
            f64::from(self.looks - 1) / seconds,
            self.delay_ms / looks,
            self.worst_delay_ms,
            self.capture_ms / looks,
            self.queue_ms / looks,
            self.detect_ms / looks,
            self.hold_ms / looks,
            self.skipped,
        );
    }
}

impl Drop for ObservationWorker {
    fn drop(&mut self) {
        self.cancel_ahead();
        self.stats.report();
    }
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
                let mut detect_time = None;
                while let Ok(request) = incoming.recv() {
                    let result = match &detector {
                        Ok(detector) => {
                            request.sample(&query, &source, &**detector, &mut detect_time)
                        }
                        Err(error) => Err(ObserveError::Provider(error.clone())),
                    };
                    let _ = request.reply.send(result);
                }
            })?;
        Ok(Self {
            requests,
            abandoned_reply: None,
            ahead: None,
            barrier_moved: false,
            failed: false,
            returned: None,
            gap: None,
            stats: Stats::default(),
            last_capture: None,
            last_started: None,
            sequence: 0,
            latest,
            watermark: Watermark::default(),
            focus_source: None,
            focus_sample: None,
        })
    }

    /// Advance the capture barrier after a controller action and any settle interval.
    /// The last successful frame's source generation still applies. A look made
    /// ahead shows an older picture, so it's dropped.
    pub fn set_capture_barrier(&mut self, barrier: Instant) {
        self.barrier_moved = true;
        self.cancel_ahead();
        self.watermark.after_time = Some(
            self.watermark
                .after_time
                .map_or(barrier, |old| old.max(barrier)),
        );
    }

    /// Drops a look made ahead. The worker finishes a detector run it started.
    pub(crate) fn cancel_ahead(&mut self) {
        if let Some(ahead) = self.ahead.take() {
            ahead.signals.abandoned.store(true, Ordering::Release);
            self.abandoned_reply = Some(ahead.result);
        }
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
                period: None,
            },
            cancelled,
        )
    }

    /// With a `period`, looks overlap once two in a row need no new capture
    /// barrier: the next picture is taken and searched while the caller works
    /// on this result. Every look still uses the newest picture there is.
    pub fn observe_with_options(
        &mut self,
        deadline: Instant,
        options: ObservationOptions,
        cancelled: impl Fn() -> bool,
    ) -> Result<Observation, ObserveError> {
        let asked = Instant::now();
        self.discard_focus_sample();
        if let Some(returned) = self.returned.take() {
            self.gap = Some(quicker(self.gap, asked.duration_since(returned)));
        }
        let overlap = !std::mem::take(&mut self.barrier_moved) && !self.failed;
        let mut paced = options;
        if self.failed {
            paced.period = None;
        }
        let looked = self.look(deadline, paced, overlap, cancelled);
        self.failed = looked.is_err();
        let observation = match looked {
            Ok(observation) => observation,
            Err(error) => {
                if options.period.is_some() {
                    // Try again on a new picture, not the one that failed.
                    let now = Instant::now();
                    self.watermark.after_time =
                        Some(self.watermark.after_time.map_or(now, |old| old.max(now)));
                }
                return Err(error);
            }
        };
        let now = Instant::now();
        self.returned = Some(now);
        if overlap && options.period.is_some() && self.latest.is_some() {
            let gap = self.gap.unwrap_or_default();
            let detect = Duration::from_secs_f64(observation.frame.detect_ms / 1000.0);
            self.ahead = self
                .request(
                    now + deadline.saturating_duration_since(asked),
                    options,
                    Some(now + gap.saturating_sub(detect)),
                    Some(gap),
                )
                .ok()
                .map(|(result, signals)| Ahead {
                    result,
                    signals,
                    options,
                });
        }
        Ok(observation)
    }

    fn look(
        &mut self,
        deadline: Instant,
        options: ObservationOptions,
        overlap: bool,
        cancelled: impl Fn() -> bool,
    ) -> Result<Observation, ObserveError> {
        check_budget(deadline, cancelled())?;
        if self
            .ahead
            .as_ref()
            .is_some_and(|ahead| ahead.options != options)
        {
            self.cancel_ahead();
        }
        // A detector can't be interrupted, so give a late one until the deadline.
        if let Some(result) = self.abandoned_reply.take() {
            if let (Some(latest), Some(period)) = (&self.latest, options.period) {
                latest.reader().want(Instant::now(), period);
            }
            match self.receive(result, None, deadline, &cancelled) {
                Err(ObserveError::Deadline) => return Err(ObserveError::Busy),
                Err(ObserveError::Unavailable) => return Err(ObserveError::Unavailable),
                Err(ObserveError::Cancelled) => return Err(ObserveError::Cancelled),
                _ => {}
            }
        }
        if let Some(ahead) = self.ahead.take() {
            ahead.signals.asked.store(true, Ordering::Release);
            // A failed or outdated look made ahead is simply done again.
            match self.receive(ahead.result, Some(ahead.signals), deadline, &cancelled)? {
                Ok(sample) if sample.current(options) => {
                    if let Ok(observation) = self.accept(sample, options) {
                        return Ok(observation);
                    }
                }
                _ => {}
            }
        }
        let gap = overlap.then(|| self.gap.unwrap_or_default());
        let (result, signals) = self.request(deadline, options, None, gap)?;
        let sample = self.receive(result, Some(signals), deadline, &cancelled)??;
        self.accept(sample, options)
    }

    fn request(
        &self,
        deadline: Instant,
        options: ObservationOptions,
        not_before: Option<Instant>,
        overlap: Option<Duration>,
    ) -> Result<(Receiver<Sample>, Arc<Signals>), ObserveError> {
        let (reply, result) = mpsc::sync_channel(1);
        let signals = Arc::new(Signals::default());
        self.requests
            .try_send(Request {
                deadline,
                options,
                after: self.last_capture,
                watermark: self.watermark,
                signals: signals.clone(),
                not_before,
                overlap,
                reply,
            })
            .map_err(|error| match error {
                mpsc::TrySendError::Full(_) => ObserveError::Busy,
                mpsc::TrySendError::Disconnected(_) => ObserveError::Unavailable,
            })?;
        Ok((result, signals))
    }

    /// Waits for the worker. When the caller gives up first, the reply is kept
    /// so the next look knows the worker is still busy.
    fn receive(
        &mut self,
        result: Receiver<Sample>,
        signals: Option<Arc<Signals>>,
        deadline: Instant,
        cancelled: &impl Fn() -> bool,
    ) -> Result<Sample, ObserveError> {
        loop {
            if let Err(error) = check_budget(deadline, cancelled()) {
                if let Some(signals) = signals {
                    signals.abandoned.store(true, Ordering::Release);
                }
                self.abandoned_reply = Some(result);
                return Err(error);
            }
            let wait = deadline
                .saturating_duration_since(Instant::now())
                .min(CANCEL_POLL);
            match result.recv_timeout(wait) {
                Ok(sample) => {
                    check_budget(deadline, cancelled())?;
                    return Ok(sample);
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return Err(ObserveError::Unavailable),
            }
        }
    }

    fn accept(
        &mut self,
        sample: SampledFrame,
        options: ObservationOptions,
    ) -> Result<Observation, ObserveError> {
        let SampledFrame {
            capture_started,
            captured,
            queued,
            ready,
            frame,
            capture,
            detector_image_size,
        } = sample;
        if captured.elapsed() > options.max_age {
            return Err(ObserveError::StaleFrame);
        }
        let mut skipped = 0;
        if let (Some(latest), Some(meta)) = (&self.latest, capture) {
            latest.validate(meta.key)?;
            if let Some(last) = self.watermark.after {
                skipped = meta.key.sequence.saturating_sub(last.sequence + 1);
            }
            self.watermark.after = Some(meta.key);
            self.focus_sample = captured
                .checked_add(options.max_age)
                .map(|until| (meta, until));
        }
        self.last_capture = Some(captured);
        let interval = self
            .last_started
            .replace(capture_started)
            .map(|last| capture_started.duration_since(last));
        self.sequence += 1;
        let observation = Observation {
            sequence: self.sequence,
            captured,
            frame,
            capture,
            detector_image_size,
            timing: Timing {
                capture_started,
                queued,
                held: ready.elapsed(),
                interval,
                skipped,
            },
        };
        self.stats.add(&observation);
        Ok(observation)
    }
}

impl SampledFrame {
    /// Whether a result made ahead is still worth using. Once it has waited
    /// longer than its slowest stage, a new look shows something newer.
    fn current(&self, options: ObservationOptions) -> bool {
        let slowest = self.frame.capture_ms.max(self.frame.detect_ms);
        self.captured.elapsed() <= options.max_age
            && milliseconds(self.ready.elapsed())
                <= slowest.max(milliseconds(options.period.unwrap_or_default()))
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
                    period: None,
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
            for key in [
                "frameAgeMs",
                "captureMs",
                "queueMs",
                "detectMs",
                "holdMs",
                "delayMs",
            ] {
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

    const CAPTURE: Duration = Duration::from_millis(30);
    const DETECT: Duration = Duration::from_millis(30);
    const MACRO: Duration = Duration::from_millis(5);

    /// A window that takes `capture` to grab and `detect` to search.
    struct Stages {
        worker: ObservationWorker,
        captures: Arc<AtomicUsize>,
        detections: Arc<AtomicUsize>,
    }

    fn stages(capture: Duration, detect: Duration) -> Stages {
        let captures = Arc::new(AtomicUsize::new(0));
        let detections = Arc::new(AtomicUsize::new(0));
        let (captured, detected) = (captures.clone(), detections.clone());
        let frames = LatestFrames::start(CaptureOptions::default(), move || {
            captured.fetch_add(1, Ordering::Relaxed);
            std::thread::sleep(capture);
            Ok((
                Rect {
                    x: 0.0,
                    y: 0.0,
                    width: 10.0,
                    height: 10.0,
                },
                Shot {
                    image: Image::new(10, 10),
                    origin: (0.0, 0.0),
                    scale: 1.0,
                    captured: Instant::now(),
                },
            ))
        })
        .unwrap();
        let worker = ObservationWorker::start_latest(query("gate", 0.0), frames, move || {
            Ok(Box::new(Inference(move || {
                detected.fetch_add(1, Ordering::Relaxed);
                std::thread::sleep(detect);
            })))
        })
        .unwrap();
        Stages {
            worker,
            captures,
            detections,
        }
    }

    fn at_most(rate: f64) -> ObservationOptions {
        ObservationOptions {
            max_age: MAX_AGE,
            max_detector_side: 0,
            period: Some(Duration::from_secs_f64(1.0 / rate)),
        }
    }

    impl Stages {
        fn look(&mut self, options: ObservationOptions) -> Observation {
            self.worker
                .observe_with_options(Instant::now() + MAX_AGE * 3, options, || false)
                .unwrap()
        }

        /// The best rate over `run` looks in a row, trying until `goal` is met.
        /// A busy computer only ever makes a run slower.
        fn best_rate(&mut self, options: ObservationOptions, run: u32, goal: f64) -> f64 {
            let mut best = 0.0_f64;
            for _ in 0..20 {
                let started = Instant::now();
                for _ in 0..run {
                    self.look(options);
                    std::thread::sleep(MACRO);
                }
                best = best.max(f64::from(run) / started.elapsed().as_secs_f64());
                if best >= goal {
                    break;
                }
            }
            best
        }
    }

    fn median(mut values: Vec<f64>) -> f64 {
        values.sort_by(f64::total_cmp);
        values[values.len() / 2]
    }

    #[test]
    fn overlapping_stages_look_thirty_times_a_second() {
        let mut stages = stages(CAPTURE, DETECT);
        let options = at_most(60.0);
        let rate = stages.best_rate(options, 12, 30.0);
        assert!(rate >= 30.0, "only {rate:.1} looks a second");

        let started = Instant::now();
        let looks: Vec<_> = (0..40)
            .map(|_| {
                let look = stages.look(options);
                std::thread::sleep(MACRO);
                look
            })
            .collect();
        let part = |of: fn(&Observation) -> f64| median(looks.iter().map(of).collect());
        let queue = part(|look| milliseconds(look.timing.queued));
        let hold = part(|look| milliseconds(look.timing.held));
        let detect = part(|look| look.frame.detect_ms);
        let capture = part(|look| look.frame.capture_ms);
        let skipped: u64 = looks.iter().map(|look| look.timing.skipped).sum();
        println!(
            "{:.1} looks/s: {:.1} ms behind (capture {capture:.1}, queue {queue:.1}, detector {detect:.1}, hold {hold:.1}), {skipped} of {} pictures skipped",
            40.0 / started.elapsed().as_secs_f64(),
            capture + queue + detect + hold,
            stages.captures.load(Ordering::Relaxed),
        );
        // Neither a picture nor a result waits around for a whole stage.
        assert!(queue < 15.0, "pictures waited {queue:.1} ms");
        assert!(hold < 15.0, "results waited {hold:.1} ms");
        assert!(skipped <= 10, "{skipped} pictures were wasted");
        for pair in looks.windows(2) {
            assert!(pair[1].timing.capture_started > pair[0].timing.capture_started);
        }
    }

    #[test]
    fn without_a_rate_looks_keep_the_old_pace() {
        let mut stages = stages(MACRO, MACRO);
        let options = ObservationOptions {
            period: None,
            ..at_most(60.0)
        };
        let started = Instant::now();
        for _ in 0..6 {
            stages.worker.set_capture_barrier(Instant::now());
            stages.look(options);
        }
        assert!(started.elapsed() >= Duration::from_millis(480));
        assert_eq!(stages.detections.load(Ordering::Relaxed), 6);
        let most = started.elapsed().as_millis() as usize / 100 + 2;
        assert!(stages.captures.load(Ordering::Relaxed) <= most);
    }

    #[test]
    fn a_rate_is_a_ceiling() {
        let mut stages = stages(Duration::ZERO, Duration::ZERO);
        let started = Instant::now();
        for _ in 0..11 {
            stages.look(at_most(40.0));
        }
        assert!(started.elapsed() >= Duration::from_millis(240));
        assert!(
            stages.captures.load(Ordering::Relaxed) as u128
                <= started.elapsed().as_millis() / 25 + 2
        );
    }

    #[test]
    fn a_slow_detector_always_gets_the_newest_picture() {
        let detect = Duration::from_millis(150);
        let mut stages = stages(MACRO, detect);
        let options = at_most(60.0);
        let looks: Vec<_> = (0..8).map(|_| stages.look(options)).collect();
        // Pictures are timed to the detector, so few are taken in vain.
        let captures = stages.captures.load(Ordering::Relaxed);
        assert!(captures <= 8 * 3 + 4, "{captures} pictures for 8 looks");
        let queued = median(
            looks
                .iter()
                .skip(2)
                .map(|look| milliseconds(look.timing.queued))
                .collect(),
        );
        assert!(queued < 75.0, "pictures waited {queued:.1} ms");
        assert!(
            looks
                .iter()
                .skip(1)
                .all(|look| look.timing.interval.unwrap() >= detect / 2)
        );
    }

    #[test]
    fn a_slow_source_gives_each_picture_once() {
        let mut stages = stages(Duration::from_millis(120), MACRO);
        let keys: Vec<_> = (0..5)
            .map(|_| stages.look(at_most(60.0)).capture.unwrap().key.sequence)
            .collect();
        assert!(keys.windows(2).all(|pair| pair[1] > pair[0]));
        assert!(stages.detections.load(Ordering::Relaxed) <= 6);
    }

    #[test]
    fn an_action_drops_the_look_made_ahead() {
        let mut stages = stages(CAPTURE, DETECT);
        for _ in 0..4 {
            stages.look(at_most(60.0));
        }
        assert!(stages.worker.ahead.is_some());
        let action = Instant::now();
        stages.worker.set_capture_barrier(action);
        let look = stages.look(at_most(60.0));
        assert!(look.timing.capture_started > action);
        assert!(stages.worker.ahead.is_none());
    }

    #[test]
    fn a_result_nobody_asked_for_is_looked_at_again() {
        let mut stages = stages(MACRO, MACRO);
        for _ in 0..4 {
            stages.look(at_most(60.0));
        }
        let detections = stages.detections.load(Ordering::Relaxed);
        std::thread::sleep(Duration::from_millis(400));
        // The macro went away: one look ahead at most, then nothing.
        assert!(stages.detections.load(Ordering::Relaxed) <= detections + 1);
        let asked = Instant::now();
        let look = stages.look(at_most(60.0));
        assert!(asked.duration_since(look.timing.capture_started) < Duration::from_millis(200));
        assert!(look.timing.held < Duration::from_millis(200));
    }

    #[test]
    fn a_failing_detector_is_retried_at_the_slow_pace() {
        struct Broken(Arc<AtomicUsize>);
        impl Detector for Broken {
            fn detect(&self, _: &Image) -> Result<Vec<crate::detect::Detection>, String> {
                self.0.fetch_add(1, Ordering::Relaxed);
                Err("no answer".into())
            }
        }
        let calls = Arc::new(AtomicUsize::new(0));
        let counter = calls.clone();
        let frames = LatestFrames::start(CaptureOptions::default(), || {
            Ok((
                Rect {
                    x: 0.0,
                    y: 0.0,
                    width: 10.0,
                    height: 10.0,
                },
                Shot {
                    image: Image::new(10, 10),
                    origin: (0.0, 0.0),
                    scale: 1.0,
                    captured: Instant::now(),
                },
            ))
        })
        .unwrap();
        let mut worker = ObservationWorker::start_latest(query("", 0.0), frames, move || {
            Ok(Box::new(Broken(counter)))
        })
        .unwrap();
        let started = Instant::now();
        for _ in 0..5 {
            assert_eq!(
                worker
                    .observe_with_options(Instant::now() + MAX_AGE, at_most(60.0), || false)
                    .unwrap_err(),
                ObserveError::Provider("no answer".into())
            );
        }
        assert!(started.elapsed() >= Duration::from_millis(290));
        assert_eq!(calls.load(Ordering::Relaxed), 5);
    }
}
