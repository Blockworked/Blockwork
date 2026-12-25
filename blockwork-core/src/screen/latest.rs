//! Shared latest-frame capture of one resolved window.

use super::{Rect, Shot, capture_resolved};
use crate::window::WindowRef;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

static NEXT_SOURCE: AtomicU64 = AtomicU64::new(1);
const CANCEL_POLL: Duration = Duration::from_millis(5);
const SHUTDOWN_WAIT: Duration = Duration::from_millis(25);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameKey {
    pub source: u64,
    pub generation: u64,
    pub sequence: u64,
}

#[derive(Debug, Clone, Copy, Default)]
pub struct Watermark {
    pub after: Option<FrameKey>,
    pub after_time: Option<Instant>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameGeometry {
    pub window: Rect,
    pub crop: Rect,
    pub scale: f64,
    pub image_size: (u32, u32),
}

impl FrameGeometry {
    /// Screen rectangle to window-local fractions, with Y pointing down.
    pub fn normalize(&self, rect: Rect) -> Rect {
        Rect {
            x: (rect.x - self.window.x) / self.window.width,
            y: (rect.y - self.window.y) / self.window.height,
            width: rect.width / self.window.width,
            height: rect.height / self.window.height,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct FrameMeta {
    pub key: FrameKey,
    pub started: Instant,
    pub finished: Instant,
    pub geometry: FrameGeometry,
}

pub struct CapturedFrame {
    pub meta: FrameMeta,
    /// The backend capture timestamp may differ from compositor presentation time.
    pub shot: Shot,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FrameError {
    Cancelled,
    Deadline,
    Changed,
    Closed,
    Unavailable(String),
}

#[derive(Debug, Clone, Copy)]
pub struct CaptureOptions {
    pub interval: Duration,
    /// Window-relative logical pixels.
    pub region: Option<Rect>,
    pub max_pixels: u64,
}

impl Default for CaptureOptions {
    fn default() -> Self {
        Self {
            interval: Duration::from_millis(100),
            region: None,
            max_pixels: 1920 * 1080,
        }
    }
}

#[derive(Default)]
struct State {
    generation: u64,
    sequence: u64,
    latest: Option<Arc<CapturedFrame>>,
    error: Option<String>,
    closed: bool,
    done: bool,
}

struct Shared {
    source: u64,
    state: Mutex<State>,
    changed: Condvar,
}

impl Shared {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|p| p.into_inner())
    }

    fn check(&self, state: &State, after: Option<FrameKey>) -> Result<(), FrameError> {
        if state.closed {
            return Err(FrameError::Closed);
        }
        if after.is_some_and(|key| key.source != self.source || key.generation != state.generation)
        {
            return Err(FrameError::Changed);
        }
        if let Some(error) = &state.error {
            return Err(FrameError::Unavailable(error.clone()));
        }
        Ok(())
    }
}

struct Subscribers {
    shared: Arc<Shared>,
}

impl Drop for Subscribers {
    fn drop(&mut self) {
        let shared = &self.shared;
        let mut state = shared.state();
        state.closed = true;
        state.latest = None;
        shared.changed.notify_all();
        let (state, _) = shared
            .changed
            .wait_timeout_while(state, SHUTDOWN_WAIT, |state| !state.done)
            .unwrap_or_else(|p| p.into_inner());
        if !state.done {
            tracing::warn!(
                source = shared.source,
                "Frame capture did not stop before shutdown"
            );
        }
    }
}

struct Producer(Arc<Shared>);

impl Drop for Producer {
    fn drop(&mut self) {
        let mut state = self.0.state();
        state.closed = true;
        state.done = true;
        state.latest = None;
        self.0.changed.notify_all();
    }
}

/// Clones share one producer and a single buffered frame. Dropping the last clone closes capture.
#[derive(Clone)]
pub struct LatestFrames(Arc<Subscribers>);

pub(crate) struct FrameReader(Arc<Shared>);

impl LatestFrames {
    pub fn for_window(window: WindowRef, options: CaptureOptions) -> std::io::Result<Self> {
        Self::start(options, move || capture_resolved(&window, false))
    }

    /// The callback captures one stable source and returns its logical bounds and pixels.
    pub fn start(
        options: CaptureOptions,
        capture: impl FnMut() -> Result<(Rect, Shot), String> + Send + 'static,
    ) -> std::io::Result<Self> {
        if options.interval.is_zero() || options.max_pixels == 0 {
            return Err(std::io::Error::new(
                std::io::ErrorKind::InvalidInput,
                "Frame interval and pixel budget must be positive",
            ));
        }
        let shared = Arc::new(Shared {
            source: NEXT_SOURCE.fetch_add(1, Ordering::Relaxed),
            state: Mutex::new(State {
                generation: 1,
                ..State::default()
            }),
            changed: Condvar::new(),
        });
        let producer = shared.clone();
        std::thread::Builder::new()
            .name("latest-frames".into())
            .spawn(move || produce(Producer(producer), options, capture))?;
        Ok(Self(Arc::new(Subscribers { shared })))
    }

    fn shared(&self) -> &Shared {
        &self.0.shared
    }

    pub(crate) fn reader(&self) -> FrameReader {
        FrameReader(self.0.shared.clone())
    }

    pub fn latest(&self, max_age: Duration) -> Result<Option<Arc<CapturedFrame>>, FrameError> {
        let shared = self.shared();
        let state = shared.state();
        shared.check(&state, None)?;
        Ok(select(&state, Watermark::default(), max_age))
    }

    /// Recheck a result before using it after inference or before renewing input.
    pub fn validate(&self, key: FrameKey) -> Result<(), FrameError> {
        self.reader().validate(key)
    }

    pub fn wait(
        &self,
        watermark: Watermark,
        max_age: Duration,
        deadline: Instant,
        cancelled: impl Fn() -> bool,
    ) -> Result<Arc<CapturedFrame>, FrameError> {
        self.reader().wait(watermark, max_age, deadline, cancelled)
    }
}

impl FrameReader {
    pub(crate) fn validate(&self, key: FrameKey) -> Result<(), FrameError> {
        let state = self.0.state();
        self.0.check(&state, Some(key))?;
        if key.sequence == 0 || key.sequence > state.sequence {
            return Err(FrameError::Changed);
        }
        Ok(())
    }

    pub(crate) fn wait(
        &self,
        watermark: Watermark,
        max_age: Duration,
        deadline: Instant,
        cancelled: impl Fn() -> bool,
    ) -> Result<Arc<CapturedFrame>, FrameError> {
        let shared = &self.0;
        loop {
            if cancelled() {
                return Err(FrameError::Cancelled);
            }
            let state = shared.state();
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(FrameError::Deadline);
            }
            shared.check(&state, watermark.after)?;
            if let Some(frame) = select(&state, watermark, max_age) {
                return Ok(frame);
            }
            drop(
                shared
                    .changed
                    .wait_timeout(state, remaining.min(CANCEL_POLL)),
            );
        }
    }
}

fn select(state: &State, watermark: Watermark, max_age: Duration) -> Option<Arc<CapturedFrame>> {
    let frame = state.latest.as_ref()?;
    let newer = watermark
        .after
        .is_none_or(|after| frame.meta.key.sequence > after.sequence);
    let past_barrier = watermark
        .after_time
        .is_none_or(|after| frame.meta.started > after && frame.shot.captured > after);
    (newer && past_barrier && frame.shot.captured.elapsed() <= max_age).then(|| frame.clone())
}

fn prepare(
    window: Rect,
    mut shot: Shot,
    options: CaptureOptions,
) -> Result<(FrameGeometry, Shot), String> {
    if !valid_rect(window) || !shot.scale.is_finite() || shot.scale <= 0.0 {
        return Err("Invalid window geometry".into());
    }
    if let Some(region) = options.region {
        if !valid_rect(region)
            || region.x < 0.0
            || region.y < 0.0
            || region.x + region.width > window.width
            || region.y + region.height > window.height
        {
            return Err("Capture region is outside the window".into());
        }
        shot = shot.crop(Rect {
            x: window.x + region.x,
            y: window.y + region.y,
            ..region
        })?;
    }
    let image_size = (shot.image.width, shot.image.height);
    let pixels = u64::from(image_size.0) * u64::from(image_size.1);
    let crop = Rect {
        x: shot.origin.0,
        y: shot.origin.1,
        width: f64::from(image_size.0) / shot.scale,
        height: f64::from(image_size.1) / shot.scale,
    };
    if !valid_rect(crop) || pixels > options.max_pixels {
        return Err("Captured image is empty or exceeds its pixel budget".into());
    }
    Ok((
        FrameGeometry {
            window,
            crop,
            scale: shot.scale,
            image_size,
        },
        shot,
    ))
}

fn valid_rect(rect: Rect) -> bool {
    [rect.x, rect.y, rect.width, rect.height]
        .into_iter()
        .all(f64::is_finite)
        && rect.width > 0.0
        && rect.height > 0.0
}

fn produce(
    producer: Producer,
    options: CaptureOptions,
    mut capture: impl FnMut() -> Result<(Rect, Shot), String>,
) {
    let shared = &producer.0;
    loop {
        if shared.state().closed {
            return;
        }
        let started = Instant::now();
        let sample = capture();
        let finished = Instant::now();
        let sample = sample.and_then(|(window, shot)| prepare(window, shot, options));
        let mut state = shared.state();
        if state.closed {
            return;
        }
        match sample {
            Ok((geometry, shot)) => {
                if state
                    .latest
                    .as_ref()
                    .is_some_and(|frame| frame.meta.geometry != geometry)
                {
                    state.generation += 1;
                }
                state.sequence += 1;
                state.latest = Some(Arc::new(CapturedFrame {
                    meta: FrameMeta {
                        key: FrameKey {
                            source: shared.source,
                            generation: state.generation,
                            sequence: state.sequence,
                        },
                        started,
                        finished,
                        geometry,
                    },
                    shot,
                }));
                state.error = None;
            }
            Err(error) => {
                if state.error.is_none() {
                    state.generation += 1;
                }
                state.latest = None;
                state.error = Some(error);
            }
        }
        shared.changed.notify_all();
        let pause = options.interval.saturating_sub(started.elapsed());
        drop(
            shared
                .changed
                .wait_timeout_while(state, pause, |state| !state.closed),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screen::Image;
    use std::sync::mpsc;

    const LIMIT: Duration = Duration::from_secs(1);
    const WINDOW: Rect = Rect {
        x: -100.0,
        y: -40.0,
        width: 80.0,
        height: 40.0,
    };
    type Input = Result<(Rect, u32), String>;

    fn replay(options: CaptureOptions) -> (LatestFrames, mpsc::Sender<Input>, mpsc::Receiver<()>) {
        let (supply, samples) = mpsc::channel::<Input>();
        let (start, requests) = mpsc::channel();
        let frames = LatestFrames::start(options, move || {
            let _ = start.send(());
            let (window, scale) = samples.recv().map_err(|_| "replay closed".to_string())??;
            Ok((
                window,
                Shot {
                    image: Image::new(window.width as u32 * scale, window.height as u32 * scale),
                    origin: (window.x, window.y),
                    scale: f64::from(scale),
                    captured: Instant::now(),
                },
            ))
        })
        .unwrap();
        (frames, supply, requests)
    }

    #[test]
    fn capture_started_before_barrier_cannot_satisfy_it_even_if_completed_after() {
        let (frames, supply, requests) = replay(CaptureOptions::default());
        requests.recv_timeout(LIMIT).unwrap();
        let barrier = Instant::now();
        supply.send(Ok((WINDOW, 1))).unwrap();
        let first = frames
            .wait(Watermark::default(), LIMIT, Instant::now() + LIMIT, || {
                false
            })
            .unwrap();
        assert!(first.shot.captured > barrier);
        let watermark = Watermark {
            after: None,
            after_time: Some(barrier),
        };
        assert_eq!(
            frames
                .wait(
                    watermark,
                    LIMIT,
                    Instant::now() + Duration::from_millis(20),
                    || false
                )
                .err(),
            Some(FrameError::Deadline)
        );
        assert!(frames.latest(Duration::ZERO).unwrap().is_none());
        requests.recv_timeout(LIMIT).unwrap();
        supply.send(Ok((WINDOW, 1))).unwrap();
        let next = frames
            .wait(watermark, LIMIT, Instant::now() + LIMIT, || false)
            .unwrap();
        assert!(next.meta.started > barrier);
        assert!(next.meta.key.sequence > first.meta.key.sequence);
        let other_reader = frames.clone();
        assert!(Arc::ptr_eq(
            &next,
            &other_reader.latest(LIMIT).unwrap().unwrap()
        ));
    }

    #[test]
    fn capture_error_and_scale_change_invalidate_older_generations() {
        let (frames, supply, requests) = replay(CaptureOptions {
            interval: Duration::from_millis(1),
            ..CaptureOptions::default()
        });
        let deadline = Instant::now() + LIMIT;
        supply.send(Ok((WINDOW, 1))).unwrap();
        let first = frames
            .wait(Watermark::default(), LIMIT, deadline, || false)
            .unwrap();
        requests.recv_timeout(LIMIT).unwrap();
        supply.send(Ok((WINDOW, 2))).unwrap();
        assert_eq!(
            frames
                .wait(
                    Watermark {
                        after: Some(first.meta.key),
                        after_time: None
                    },
                    LIMIT,
                    deadline,
                    || false
                )
                .err(),
            Some(FrameError::Changed)
        );
        let second = frames.latest(LIMIT).unwrap().unwrap();
        assert_eq!(second.meta.geometry.scale, 2.0);
        assert_ne!(second.meta.key.generation, first.meta.key.generation);
        supply.send(Err("window disappeared".into())).unwrap();
        assert_eq!(
            frames
                .wait(
                    Watermark {
                        after: Some(second.meta.key),
                        after_time: None
                    },
                    LIMIT,
                    deadline,
                    || false
                )
                .err(),
            Some(FrameError::Changed)
        );
        assert_eq!(
            frames.latest(LIMIT).err(),
            Some(FrameError::Unavailable("window disappeared".into()))
        );
        supply.send(Ok((WINDOW, 2))).unwrap();
        while frames.latest(LIMIT).is_err() {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert_eq!(frames.validate(second.meta.key), Err(FrameError::Changed));
    }

    #[test]
    fn cancelled_wait_and_last_subscriber_drop_are_bounded_during_capture() {
        let (frames, supply, requests) = replay(CaptureOptions::default());
        let reader = frames.reader();
        requests.recv_timeout(LIMIT).unwrap();
        let started = Instant::now();
        assert_eq!(
            frames
                .wait(Watermark::default(), LIMIT, started + LIMIT, || started
                    .elapsed()
                    >= CANCEL_POLL)
                .err(),
            Some(FrameError::Cancelled)
        );
        drop(frames);
        // The capture never finishes, so a slow machine still tells bounded from hung.
        assert!(started.elapsed() < LIMIT);
        assert_eq!(
            reader
                .wait(Watermark::default(), LIMIT, Instant::now() + LIMIT, || {
                    false
                })
                .err(),
            Some(FrameError::Closed)
        );
        drop(supply);
    }
}
