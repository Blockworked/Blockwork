//! Timing fixture for external capture, visual decisions and kernel controller effects.

#[path = "visual_controller.rs"]
mod controller;
#[path = "visual_delayed_backend.rs"]
mod delayed_backend;

use super::{
    ChildScene, Result, STARTUP, TICK, draw_image, gamepads, is_neutral, verify_pixel_format,
    wait_for_gamepad,
};
use crate::fixture::{GATE, HEIGHT, WIDTH, color_box, paint};
use crate::macro_fixture;
use blockwork_core::detect::{Detection, Detector, Query, Sort, bounded::ObservationWorker};
use blockwork_core::input::{
    gamepad::GamepadState,
    native_gamepad,
    virtual_gamepad::{Lease, NeutralStatus},
};
use blockwork_core::macros::backend::evdev::EvdevBackend;
use blockwork_core::screen::{
    Image,
    latest::{CaptureOptions, FrameKey, LatestFrames},
};
use blockwork_core::window::{self, DesktopKind, MatchBy, WindowRef};
use evdev::{
    AbsoluteAxisCode as Axis, Device, EventSummary, SynchronizationCode, raw_stream::RawDevice,
};
use serde::{Deserialize, Serialize};
use std::ffi::OsString;
use std::io::{self, Write};
use std::os::{fd::AsRawFd, unix::fs::OpenOptionsExt};
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    self, AtomEnum, ConnectionExt, CreateGCAux, CreateWindowAux, WindowClass,
};
use x11rb::wrapper::ConnectionExt as _;

const TITLE: &str = "Blockwork continuous visual benchmark";
const OTHER_TITLE: &str = "Blockwork visual benchmark focus switch";
const CUE: [u8; 3] = [245, 33, 107];
const EFFECT: [u8; 3] = [15, 210, 223];
const CUE_CAMERA: i16 = -23_000;
const MAX_AGE: Duration = Duration::from_millis(180);
const OBSERVE_BUDGET: Duration = Duration::from_millis(250);
const RUN: Duration = Duration::from_millis(2600);
const RESPONSE_WINDOW_US: u64 = 240_000;
const FAULT_DELAY_US: u64 = 600_000;

#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Scenario {
    Normal,
    Cancel,
    Stall,
    Focus,
    Delay,
}

impl Scenario {
    fn parse(value: &str) -> Result<Self> {
        match value {
            "normal" => Ok(Self::Normal),
            "cancel" => Ok(Self::Cancel),
            "stall" => Ok(Self::Stall),
            "focus" => Ok(Self::Focus),
            "delay" => Ok(Self::Delay),
            _ => Err("Use a normal, cancel, stall, focus or delay scenario".into()),
        }
    }

    fn argument(self) -> &'static str {
        match self {
            Self::Normal => "normal",
            Self::Cancel => "cancel",
            Self::Stall => "stall",
            Self::Focus => "focus",
            Self::Delay => "delay",
        }
    }
}

fn clock_us(id: libc::clockid_t) -> u64 {
    let mut stamp = std::mem::MaybeUninit::uninit();
    // Linux Instant and the configured evdev clock both use CLOCK_MONOTONIC.
    let status = unsafe { libc::clock_gettime(id, stamp.as_mut_ptr()) };
    assert_eq!(status, 0, "Benchmark clock unavailable");
    let stamp = unsafe { stamp.assume_init() };
    stamp.tv_sec as u64 * 1_000_000 + stamp.tv_nsec as u64 / 1_000
}

fn now_us() -> u64 {
    clock_us(libc::CLOCK_MONOTONIC)
}

#[derive(Clone, Copy)]
struct Clock {
    anchor: Instant,
    base_us: u64,
    uncertainty_us: u64,
}

impl Clock {
    fn new() -> Self {
        let before = now_us();
        let anchor = Instant::now();
        let after = now_us();
        Self {
            anchor,
            base_us: before,
            uncertainty_us: after - before + 1,
        }
    }

    fn stamp(&self, instant: Instant) -> u64 {
        self.base_us + instant.saturating_duration_since(self.anchor).as_micros() as u64
    }
}

#[derive(Debug, Deserialize, Serialize)]
struct Render {
    id: u16,
    submit_us: u64,
    committed_us: u64,
    target_x: f64,
    distance: f64,
    hidden: bool,
    cue: bool,
    effect: bool,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Serialize)]
struct Axes {
    forward: i16,
    camera: i16,
}

impl Axes {
    fn gamepad(self) -> GamepadState {
        GamepadState {
            left_y: self.forward,
            right_x: self.camera,
            ..Default::default()
        }
    }
}

#[derive(Debug, Deserialize, Serialize)]
struct Input {
    kernel_us: u64,
    read_us: u64,
    axes: Axes,
}

#[derive(Debug, Default, Deserialize, Serialize)]
struct SceneEvidence {
    started_us: u64,
    renderer: Vec<Render>,
    input: Vec<Input>,
    first_effect_us: Option<u64>,
    focus_requested_us: Option<u64>,
    focus_applied_us: Option<u64>,
    neutral_confirmed_at_us: u64,
    kernel_neutral: bool,
}

#[derive(Clone, Debug, Serialize)]
struct Sample {
    #[serde(skip)]
    captured: Instant,
    source: u64,
    generation: u64,
    sequence: u64,
    render_id: u16,
    capture_started_us: u64,
    capture_finished_us: u64,
    captured_us: u64,
    requested_us: u64,
    detector_started_us: u64,
    decision_us: u64,
    detector_ms: f64,
    target_x: Option<f64>,
    cue: bool,
    effect: bool,
}

impl Sample {
    fn key(&self) -> FrameKey {
        FrameKey {
            source: self.source,
            generation: self.generation,
            sequence: self.sequence,
        }
    }

    fn axes(&self) -> Axes {
        let camera = if self.cue && !self.effect {
            CUE_CAMERA
        } else if let Some(error) = self.target_x {
            // Ignore sub-pixel movement from the center of the rendered rectangle.
            if error.abs() < 0.015 {
                0
            } else {
                (error * 48_000.0).clamp(-15_000.0, 15_000.0) as i16
            }
        } else {
            0
        };
        Axes {
            forward: if self.target_x.is_some() { 16_000 } else { 0 },
            camera,
        }
    }
}

#[derive(Debug, Serialize)]
struct Output {
    scheduled_us: Option<u64>,
    sequence: u64,
    axes: Axes,
    request_us: u64,
    acknowledged_us: u64,
    expires_us: u64,
}

#[derive(Debug, Serialize)]
struct Failure {
    at_us: u64,
    reason: String,
}

#[derive(Serialize)]
struct Report {
    output_hz: Option<u64>,
    scenario: Scenario,
    terminal: String,
    fault_us: Option<u64>,
    injected_write: Option<delayed_backend::WriteDelay>,
    stale_write_rejected: Option<bool>,
    driver_process_cpu_us: u64,
    skipped_output_ticks: u64,
    observer_count: usize,
    input_provenance: &'static str,
    capture_interval_ms: u64,
    concurrent_observations: usize,
    clock_uncertainty_us: u64,
    cue_budget_us: u64,
    maximum_capture_age_us: u64,
    target_window: String,
    lease_generation: u64,
    observations: Vec<Sample>,
    errors: Vec<Failure>,
    output: Vec<Output>,
    dropped_capture_sequences: u64,
    stop_requested_us: u64,
    neutral_acknowledged_us: Option<u64>,
    neutral_reset_status: &'static str,
    scene: SceneEvidence,
    passed: bool,
}

#[derive(Default)]
struct Pixels {
    stall_at_us: Arc<AtomicU64>,
    stalled_at_us: Arc<AtomicU64>,
}

impl Detector for Pixels {
    fn detect(&self, image: &Image) -> std::result::Result<Vec<Detection>, String> {
        let started = now_us();
        let stall_at = self.stall_at_us.load(Ordering::Acquire);
        if stall_at != 0 && started >= stall_at {
            self.stalled_at_us.store(started, Ordering::Release);
            thread::sleep(Duration::from_millis(600));
        }
        if (image.width, image.height) != (WIDTH, HEIGHT) || image.rgba[0] != 42 {
            return Err("Benchmark window image does not contain a valid renderer stamp".into());
        }
        let render_id = u16::from_be_bytes([image.rgba[1], image.rgba[2]]);
        let mut detections = vec![Detection {
            x: 0.0,
            y: 0.0,
            w: 1.0,
            h: 1.0,
            id: None,
            label: format!("render:{render_id}:{started}"),
            score: 1.0,
        }];
        detections.extend(
            [("gate", GATE, 1), ("cue", CUE, 2), ("effect", EFFECT, 3)]
                .into_iter()
                .filter_map(|(label, color, id)| color_box(image, label, color, id)),
        );
        Ok(detections)
    }
}

fn source(target: &WindowRef, interval: Duration) -> Result<LatestFrames> {
    Ok(LatestFrames::for_window(
        target.clone(),
        CaptureOptions {
            interval,
            ..Default::default()
        },
    )?)
}

fn worker(frames: LatestFrames, pixels: Pixels) -> Result<ObservationWorker> {
    Ok(ObservationWorker::start_latest(
        Query {
            pattern: TITLE.into(),
            by: MatchBy::Exact,
            detector: String::new(),
            label: String::new(),
            min_score: 0.7,
            sort: Sort::Score,
            region: None,
        },
        frames,
        move || Ok(Box::new(pixels)),
    )?)
}

fn observe(
    worker: &mut ObservationWorker,
    deadline: Instant,
    clock: &Clock,
    cancelled: impl Fn() -> bool,
) -> std::result::Result<Sample, String> {
    let requested_us = now_us();
    let observation = worker
        .observe(
            deadline.min(Instant::now() + OBSERVE_BUDGET),
            MAX_AGE,
            cancelled,
        )
        .map_err(|error| format!("{error:?}"))?;
    let capture = observation.capture.ok_or("Missing frame identity")?;
    let detections = &observation.frame.detections;
    let has = |label| detections.iter().any(|detection| detection.label == label);
    let (render_id, detector_started_us) = detections
        .iter()
        .find_map(|detection| detection.label.strip_prefix("render:"))
        .and_then(|marker| {
            let (id, start) = marker.split_once(':')?;
            Some((id.parse().ok()?, start.parse().ok()?))
        })
        .ok_or("Missing renderer stamp")?;
    let target_x = detections
        .iter()
        .find(|detection| detection.label == "gate")
        .map(|gate| {
            (gate.x + gate.w / 2.0 - observation.frame.crosshair.0) / capture.geometry.window.width
        });
    let cue = has("cue");
    let effect = has("effect");
    Ok(Sample {
        captured: observation.captured,
        source: capture.key.source,
        generation: capture.key.generation,
        sequence: capture.key.sequence,
        render_id,
        capture_started_us: clock.stamp(capture.started),
        capture_finished_us: clock.stamp(capture.finished),
        captured_us: clock.stamp(observation.captured),
        requested_us,
        detector_started_us,
        decision_us: now_us(),
        detector_ms: observation.frame.detect_ms,
        target_x,
        cue,
        effect,
    })
}

fn write(
    lease: &mut Lease,
    frames: &LatestFrames,
    sample: &Sample,
    clock: &Clock,
    end: Instant,
    tick: Option<(Instant, Duration)>,
) -> Result<Output> {
    frames
        .validate(sample.key())
        .map_err(|error| format!("Invalid frame: {error:?}"))?;
    let now = Instant::now();
    let horizon = tick.map_or(end, |(_, period)| now + period * 3);
    let expires = end.min(horizon).min(sample.captured + MAX_AGE);
    let axes = sample.axes();
    let request_us = now_us();
    lease.set_until(axes.gamepad(), expires)?;
    Ok(Output {
        scheduled_us: tick.map(|(at, _)| clock.stamp(at)),
        sequence: sample.sequence,
        axes,
        request_us,
        acknowledged_us: now_us(),
        expires_us: clock.stamp(expires),
    })
}

pub(super) fn run(mut args: impl Iterator<Item = OsString>) -> Result<()> {
    if std::env::var_os("BLOCKWORK_ISOLATED_VISUAL_BENCHMARK").as_deref()
        != Some(std::ffi::OsStr::new("1"))
        || window::desktop_kind() != Some(DesktopKind::Kde)
    {
        return Err(
            "Run in an isolated KWin/Xwayland session as described in docs/visual-benchmark.md"
                .into(),
        );
    }
    if std::env::var_os("FAKE_EVDEV_DIR").is_some() {
        return Err("The continuous benchmark requires real kernel uinput and evdev".into());
    }
    let capture_ms: u64 = args
        .next()
        .ok_or("Specify capture interval in milliseconds")?
        .to_string_lossy()
        .parse()?;
    let load: usize = args
        .next()
        .ok_or("Specify concurrent observer count (0 through 4)")?
        .to_string_lossy()
        .parse()?;
    let output_hz = match args.next().as_deref().and_then(std::ffi::OsStr::to_str) {
        None | Some("observation") => None,
        Some("30") => Some(30),
        Some("60") => Some(60),
        _ => return Err("Specify observation, 30 or 60 for the output cadence".into()),
    };
    let scenario = Scenario::parse(
        &args
            .next()
            .unwrap_or_else(|| "normal".into())
            .to_string_lossy(),
    )?;
    if !(5..=150).contains(&capture_ms)
        || load > 4
        || args.next().is_some()
        || (output_hz.is_none() && scenario != Scenario::Normal)
    {
        return Err(
            "Use a capture interval of 5 through 150 ms and 0 through 4 concurrent observers"
                .into(),
        );
    }
    let _config = macro_fixture::prepare()?;
    let existing = gamepads();
    native_gamepad::prepare()?;
    let device = wait_for_gamepad(&existing)?;
    let report = measure(&device, capture_ms, load, output_hz, scenario)?;
    println!("{}", serde_json::to_string_pretty(&report)?);
    if report.passed {
        Ok(())
    } else {
        Err("Visual benchmark acceptance failed".into())
    }
}

fn target() -> Result<WindowRef> {
    let deadline = Instant::now() + STARTUP;
    let target = loop {
        match window::resolve(TITLE, MatchBy::Exact) {
            Ok(target) => break target,
            Err(error) if Instant::now() >= deadline => return Err(error.into()),
            Err(_) => thread::sleep(TICK),
        }
    };
    window::act(window::Action::Focus, TITLE, MatchBy::Exact)?;
    if window::resolve("", MatchBy::Any)? != target {
        return Err("KWin did not focus the visual fixture".into());
    }
    Ok(target)
}

fn focus_lost(last_verified: &Mutex<Option<Instant>>) -> bool {
    last_verified
        .lock()
        .unwrap()
        .is_none_or(|at| at.elapsed() > Duration::from_millis(100))
}

fn measure(
    device: &Path,
    capture_ms: u64,
    load: usize,
    output_hz: Option<u64>,
    scenario: Scenario,
) -> Result<Report> {
    let mut child = ChildScene::spawn_mode("--continuous-scene", scenario.argument(), device)?;
    child.window()?;
    let target = target()?;
    let interval = Duration::from_millis(capture_ms);
    let clock = Clock::new();
    let frames = source(&target, interval)?;
    let pixels = Pixels::default();
    let stall_at_us = pixels.stall_at_us.clone();
    let stalled_at_us = pixels.stalled_at_us.clone();
    let mut observer = worker(frames.clone(), pixels)?;
    let mut load_workers = Vec::new();
    for _ in 0..load {
        load_workers.push(worker(frames.clone(), Pixels::default())?);
    }
    let prime_until = Instant::now() + STARTUP;
    loop {
        match observe(&mut observer, prime_until, &clock, || false) {
            Ok(_) => break,
            Err(error) if Instant::now() >= prime_until => return Err(error.into()),
            Err(_) => thread::sleep(TICK),
        }
    }
    let focused = Arc::new(Mutex::new(Some(Instant::now())));
    let watcher_target = target.clone();
    let witness = focused.clone();
    let (finish, watch) = mpsc::channel::<()>();
    thread::spawn(move || {
        while matches!(
            watch.recv_timeout(Duration::from_millis(10)),
            Err(mpsc::RecvTimeoutError::Timeout)
        ) {
            let started = Instant::now();
            if window::resolve("", MatchBy::Any).ok().as_ref() != Some(&watcher_target) {
                *witness.lock().unwrap() = None;
                break;
            }
            *witness.lock().unwrap() = Some(started);
        }
    });
    let started = Instant::now();
    let end = started + RUN;
    let inject_at = now_us() + FAULT_DELAY_US;
    let cancel_at =
        (scenario == Scenario::Cancel).then(|| started + Duration::from_micros(FAULT_DELAY_US));
    if scenario == Scenario::Stall {
        stall_at_us.store(inject_at, Ordering::Release);
    }
    let lease_focus = focused.clone();
    let delay = Arc::new(Mutex::new(None));
    let backend: Arc<Mutex<dyn blockwork_core::macros::backend::InputBackend>> =
        if scenario == Scenario::Delay {
            Arc::new(Mutex::new(delayed_backend::Backend::new(
                inject_at,
                delay.clone(),
                clock,
            )))
        } else {
            Arc::new(Mutex::new(EvdevBackend::default()))
        };
    let lease = Lease::acquire_until(
        backend,
        Arc::new(move || {
            focus_lost(&lease_focus) || cancel_at.is_some_and(|at| Instant::now() >= at)
        }),
        end + Duration::from_millis(20),
    )?;
    let load_threads: Vec<_> = load_workers
        .into_iter()
        .map(|mut worker| {
            thread::spawn(move || {
                let mut completed = 0;
                while Instant::now() < end {
                    if worker.observe(end, MAX_AGE, || false).is_ok() {
                        completed += 1;
                    } else {
                        thread::sleep(TICK);
                    }
                }
                completed
            })
        })
        .collect();
    let cpu_start_us = clock_us(libc::CLOCK_PROCESS_CPUTIME_ID);
    child.input.write_all(b"start\n")?;
    let guard = || focus_lost(&focused);
    let generation = lease.generation();
    let context = controller::Context {
        frames: &frames,
        clock: &clock,
        end,
        cancel_at,
        focus_lost: &guard,
    };
    let control = if let Some(hz) = output_hz {
        controller::paced(lease, observer, &context, hz)
    } else {
        controller::on_observation(lease, observer, &context, interval)
    };
    let _ = finish.send(());
    let driver_process_cpu_us = clock_us(libc::CLOCK_PROCESS_CPUTIME_ID) - cpu_start_us;
    let injected_write = *delay.lock().unwrap();
    let scene: SceneEvidence = child.read_report()?;
    let concurrent_observations = load_threads
        .into_iter()
        .map(|thread| thread.join().unwrap())
        .sum();
    let dropped_capture_sequences = control
        .observations
        .windows(2)
        .map(|pair| pair[1].sequence.saturating_sub(pair[0].sequence + 1))
        .sum();
    let fault_us = match scenario {
        Scenario::Normal => None,
        Scenario::Cancel => context.cancel_at.map(|at| clock.stamp(at)),
        Scenario::Stall => Some(stalled_at_us.load(Ordering::Acquire)).filter(|at| *at != 0),
        Scenario::Focus => scene.focus_requested_us,
        Scenario::Delay => injected_write.map(|write| write.started_us),
    };
    let stale_write_rejected = (scenario == Scenario::Delay).then(|| {
        injected_write.is_some_and(|write| {
            control.terminal == "write_failed"
                && write.started_us < write.expires_us
                && write.released_us > write.expires_us + clock.uncertainty_us
                && scene.input.iter().any(|input| {
                    input.kernel_us < write.started_us && input.axes != Axes::default()
                })
                && scene.input.iter().all(|input| {
                    input.kernel_us < write.expires_us || input.axes == Axes::default()
                })
        })
    });
    let behavior_passed = match scenario {
        Scenario::Normal => {
            control.terminal == "completed"
                && baseline_passed(&scene, &control.observations, control.stop_requested_us)
        }
        scenario => fault_passed(scenario, fault_us, &scene, &control),
    };
    let passed = behavior_passed
        && stale_write_rejected.unwrap_or(true)
        && scene.kernel_neutral
        && control.neutral_acknowledged_us.is_some()
        && (load == 0 || concurrent_observations > 0);
    Ok(Report {
        output_hz,
        scenario,
        terminal: control.terminal,
        fault_us,
        injected_write,
        stale_write_rejected,
        driver_process_cpu_us,
        skipped_output_ticks: control.skipped_ticks,
        observer_count: load,
        input_provenance: "kernel_evdev_clock_monotonic",
        capture_interval_ms: capture_ms,
        concurrent_observations,
        clock_uncertainty_us: clock.uncertainty_us,
        cue_budget_us: RESPONSE_WINDOW_US,
        maximum_capture_age_us: MAX_AGE.as_micros() as u64,
        target_window: target.id,
        lease_generation: generation,
        observations: control.observations,
        errors: control.errors,
        output: control.output,
        dropped_capture_sequences,
        stop_requested_us: control.stop_requested_us,
        neutral_acknowledged_us: control.neutral_acknowledged_us,
        neutral_reset_status: control.neutral_reset_status,
        scene,
        passed,
    })
}

fn fault_passed(
    scenario: Scenario,
    fault_us: Option<u64>,
    scene: &SceneEvidence,
    control: &controller::Run,
) -> bool {
    let (terminal, grace) = match scenario {
        Scenario::Cancel => ("cancelled", 60_000),
        Scenario::Stall => ("stale", MAX_AGE.as_micros() as u64 + 15_000),
        Scenario::Focus => ("focus_lost", 120_000),
        Scenario::Delay => ("write_failed", MAX_AGE.as_micros() as u64 + 15_000),
        Scenario::Normal => return false,
    };
    let neutral = scene
        .input
        .last()
        .filter(|input| input.axes == Axes::default());
    let active = scene
        .input
        .iter()
        .rfind(|input| input.axes != Axes::default());
    control.terminal == terminal
        && fault_us
            .zip(neutral)
            .zip(active)
            .is_some_and(|((fault, neutral), active)| {
                active.kernel_us < neutral.kernel_us
                    && neutral.kernel_us >= fault
                    && neutral.kernel_us <= fault + grace
            })
}

fn baseline_passed(scene: &SceneEvidence, observations: &[Sample], stop_us: u64) -> bool {
    let cue = scene.renderer.iter().find(|render| render.cue);
    let neutral = scene
        .input
        .last()
        .filter(|event| event.axes == Axes::default());
    let first = scene.renderer.first();
    let last = scene.renderer.last();
    scene.kernel_neutral
        && neutral.is_some_and(|input| input.kernel_us <= stop_us + 100_000)
        && cue.zip(scene.first_effect_us).is_some_and(|(cue, effect)| {
            effect >= cue.committed_us && effect <= cue.committed_us + RESPONSE_WINDOW_US
        })
        && observations.iter().any(|sample| sample.target_x.is_none())
        && observations
            .iter()
            .any(|sample| sample.cue && !sample.effect)
        && observations.iter().any(|sample| sample.effect)
        && first.zip(last).is_some_and(|(first, last)| {
            last.distance - first.distance > 1.0
                && (last.target_x - f64::from(WIDTH) / 2.0).abs() < 5.0
        })
}

struct Scene {
    origin: u64,
    previous: u64,
    target_x: f64,
    distance: f64,
    axes: Axes,
    cue_us: Option<u64>,
    evidence: SceneEvidence,
}

impl Scene {
    fn new() -> Self {
        Self {
            origin: 0,
            previous: now_us(),
            target_x: 96.0,
            distance: 0.0,
            axes: Axes::default(),
            cue_us: None,
            evidence: SceneEvidence::default(),
        }
    }

    fn render(&mut self, now: u64) -> (Image, Render) {
        let step = now.saturating_sub(self.previous) as f64 / 1_000_000.0;
        self.previous = now;
        let elapsed = if self.origin == 0 {
            0
        } else {
            now - self.origin
        };
        self.target_x = (self.target_x - f64::from(self.axes.camera) * step / 130.0
            + if (400_000..670_000).contains(&elapsed) {
                90.0 * step
            } else {
                0.0
            })
        .clamp(24.0, 136.0);
        self.distance += f64::from(self.axes.forward) / 16_000.0 * step;
        let hidden = (710_000..910_000).contains(&elapsed);
        let cue = (1_160_000..1_510_000).contains(&elapsed);
        let effect = self.evidence.first_effect_us.is_some();
        let id = self.evidence.renderer.len() as u16;
        let mut image = Image::new(WIDTH, HEIGHT);
        let [high, low] = id.to_be_bytes();
        image.rgba[..3].copy_from_slice(&[42, high, low]);
        if !hidden {
            let height = (20.0 + self.distance * 12.0) as u32;
            paint(
                &mut image,
                self.target_x.round() as u32 - 7,
                72 - height,
                14,
                height,
                GATE,
            );
        }
        if cue {
            paint(&mut image, 70, 5, 20, 8, CUE);
        }
        if effect {
            paint(&mut image, 100, 5, 20, 8, EFFECT);
        }
        (
            image,
            Render {
                id,
                submit_us: 0,
                committed_us: 0,
                target_x: self.target_x,
                distance: self.distance,
                hidden,
                cue,
                effect,
            },
        )
    }

    fn receive(&mut self, device: &mut RawDevice) -> Result<()> {
        let events = match device.fetch_events() {
            Ok(events) => events,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(()),
            Err(error) => return Err(error.into()),
        };
        for event in events {
            let next = match event.destructure() {
                EventSummary::AbsoluteAxis(_, Axis::ABS_Y, value) => Axes {
                    forward: (-value) as i16,
                    ..self.axes
                },
                EventSummary::AbsoluteAxis(_, Axis::ABS_RX, value) => Axes {
                    camera: value as i16,
                    ..self.axes
                },
                EventSummary::Synchronization(_, SynchronizationCode::SYN_DROPPED, _) => {
                    return Err("The benchmark evdev stream overflowed".into());
                }
                _ => self.axes,
            };
            if next != self.axes {
                self.axes = next;
            }
            if matches!(
                event.destructure(),
                EventSummary::Synchronization(_, SynchronizationCode::SYN_REPORT, _)
            ) && self
                .evidence
                .input
                .last()
                .map_or(Axes::default(), |input| input.axes)
                != self.axes
            {
                let kernel_us = event.timestamp().duration_since(UNIX_EPOCH)?.as_micros() as u64;
                let read_us = now_us();
                if kernel_us > read_us || read_us - kernel_us > 1_000_000 {
                    return Err("evdev timestamp is outside the expected monotonic range".into());
                }
                if self.axes.camera == CUE_CAMERA
                    && self
                        .cue_us
                        .is_some_and(|cue| (cue..=cue + RESPONSE_WINDOW_US).contains(&kernel_us))
                    && self.evidence.first_effect_us.is_none()
                {
                    self.evidence.first_effect_us = Some(now_us());
                }
                self.evidence.input.push(Input {
                    kernel_us,
                    read_us,
                    axes: self.axes,
                });
            }
        }
        Ok(())
    }
}

fn fixture_window(
    connection: &x11rb::rust_connection::RustConnection,
    root: &xproto::Screen,
    title: &str,
) -> Result<xproto::Window> {
    let window = connection.generate_id()?;
    connection
        .create_window(
            root.root_depth,
            window,
            root.root,
            0,
            0,
            WIDTH as u16,
            HEIGHT as u16,
            0,
            WindowClass::INPUT_OUTPUT,
            root.root_visual,
            &CreateWindowAux::new().background_pixel(root.black_pixel),
        )?
        .check()?;
    connection
        .change_property8(
            xproto::PropMode::REPLACE,
            window,
            AtomEnum::WM_NAME,
            AtomEnum::STRING,
            title.as_bytes(),
        )?
        .check()?;
    connection
        .change_property8(
            xproto::PropMode::REPLACE,
            window,
            AtomEnum::WM_CLASS,
            AtomEnum::STRING,
            b"blockwork-visual-fixture\0BlockworkVisualFixture\0",
        )?
        .check()?;
    connection.map_window(window)?.check()?;
    Ok(window)
}

pub(super) fn serve(mut args: impl Iterator<Item = OsString>) -> Result<()> {
    let scenario = Scenario::parse(
        &args
            .next()
            .ok_or("Expected scene scenario")?
            .to_string_lossy(),
    )?;
    let device = args
        .next()
        .ok_or("Expected dedicated benchmark evdev device")?;
    let (connection, screen) = x11rb::connect(None)?;
    verify_pixel_format(&connection, screen)?;
    let root = &connection.setup().roots[screen];
    if scenario == Scenario::Focus {
        fixture_window(&connection, root, OTHER_TITLE)?;
    }
    let window = fixture_window(&connection, root, TITLE)?;
    let gc = connection.generate_id()?;
    connection
        .create_gc(gc, window, &CreateGCAux::new())?
        .check()?;
    let monitor = Device::open(&device)?;
    let file = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(&device)?;
    let mut device = RawDevice::try_from(file)?;
    device.grab()?;
    let clock = libc::CLOCK_MONOTONIC;
    // EVIOCSCLOCKID receives a pointer to a Linux clock id.
    if unsafe {
        libc::ioctl(
            device.as_raw_fd(),
            libc::_IOW::<libc::c_int>(b'E'.into(), 0xa0),
            &clock,
        )
    } < 0
    {
        return Err(io::Error::last_os_error().into());
    }

    let (send, commands) = mpsc::channel();
    thread::spawn(move || {
        for line in io::stdin().lines().map_while(std::result::Result::ok) {
            if send.send(line).is_err() {
                break;
            }
        }
    });
    let mut scene = Scene::new();
    loop {
        scene.receive(&mut device)?;
        if scenario == Scenario::Focus
            && scene.origin != 0
            && now_us() >= scene.origin + FAULT_DELAY_US
            && scene.evidence.focus_requested_us.is_none()
        {
            scene.evidence.focus_requested_us = Some(now_us());
            window::act(window::Action::Focus, OTHER_TITLE, MatchBy::Exact)?;
            let active = window::resolve("", MatchBy::Any)?;
            if active != window::resolve(OTHER_TITLE, MatchBy::Exact)? {
                return Err("KWin did not switch to the benchmark's second window".into());
            }
            scene.evidence.focus_applied_us = Some(now_us());
        }
        let (image, mut render) = scene.render(now_us());
        render.submit_us = now_us();
        draw_image(&connection, window, gc, root.root_depth, image)?;
        render.committed_us = now_us();
        if render.cue && scene.cue_us.is_none() {
            scene.cue_us = Some(render.committed_us);
        }
        scene.evidence.renderer.push(render);
        if scene.evidence.renderer.len() == 1 {
            println!("{window}");
            io::stdout().flush()?;
        }
        match commands.recv_timeout(TICK) {
            Ok(command) if command == "start" => {
                scene.origin = now_us();
                scene.evidence.started_us = scene.origin;
            }
            Ok(command) if command == "report" => {
                scene.receive(&mut device)?;
                scene.evidence.kernel_neutral = is_neutral(&monitor)?;
                scene.evidence.neutral_confirmed_at_us = now_us();
                println!("{}", serde_json::to_string(&scene.evidence)?);
                return Ok(());
            }
            Err(mpsc::RecvTimeoutError::Timeout) if scene.evidence.renderer.len() < 2_000 => {}
            _ => return Err("Unexpected benchmark scene command or lifetime limit reached".into()),
        }
    }
}
