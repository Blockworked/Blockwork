//! Run the saved macro through the normal strand runner against fixture pixels.

use blockwork_core::detect::{Detector, http::HttpDetector};
use blockwork_core::input::value::Evaluated;
use blockwork_core::macros::{
    Macro, Run,
    backend::InputBackend,
    runner::{RunOptions, VariableStore},
};
use blockwork_core::screen::{self, FrameSource, Image, Shot};
use serde::Serialize;
use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

use crate::fixture::{Fixture, GroundTruth, InputEvent, PixelDetector, Scenario};
use crate::route::RUN_LIMIT;

struct FixtureScreen(Fixture);

impl FrameSource for FixtureScreen {
    fn shot(&self) -> Result<Shot, String> {
        Ok(self.0.capture().1)
    }

    fn focused(&self) -> Result<bool, String> {
        Ok(self.0.focused.load(Ordering::Acquire))
    }
}

pub(super) struct ConfigDir(PathBuf);

impl Drop for ConfigDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

pub(super) fn empty_profile() -> Result<ConfigDir, Box<dyn std::error::Error>> {
    blockwork_core::input::value::register_blockwork_operators();
    let path = std::env::temp_dir().join(format!("blockwork-route-macro-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir(&path)?;
    let sandbox = ConfigDir(path);
    blockwork_core::config::set_config_dir_override(sandbox.0.clone());
    Ok(sandbox)
}

pub(super) fn prepare() -> Result<ConfigDir, Box<dyn std::error::Error>> {
    let sandbox = empty_profile()?;
    blockwork_core::config::save_settings(&blockwork_core::config::AppSettings {
        virtual_gamepad_enabled: Some(true),
        ..Default::default()
    })?;
    Ok(sandbox)
}

fn serve(stream: TcpStream, detector: &dyn Detector) -> Result<(), Box<dyn std::error::Error>> {
    stream.set_read_timeout(Some(Duration::from_secs(1)))?;
    stream.set_write_timeout(Some(Duration::from_secs(1)))?;
    let mut reader = BufReader::new(stream);
    let mut length = None;
    for _ in 0..32 {
        let mut line = String::new();
        if reader.read_line(&mut line)? == 0 {
            return Err("detector request ended before its body".into());
        }
        let line = line.trim().to_ascii_lowercase();
        if line.is_empty() {
            break;
        }
        if let Some(value) = line.strip_prefix("content-length:") {
            length = Some(value.trim().parse::<usize>()?);
        }
    }
    let length = length
        .filter(|length| *length <= 128 * 1024)
        .ok_or("invalid detector request size")?;
    let mut png = vec![0; length];
    reader.read_exact(&mut png)?;
    let boxes = detector.detect(&Image::from_png(&png)?)?;
    let json = serde_json::to_vec(&boxes)?;
    let stream = reader.get_mut();
    write!(
        stream,
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        json.len()
    )?;
    stream.write_all(&json)?;
    Ok(())
}

#[derive(Debug, Serialize)]
struct Evidence {
    scenario: Scenario,
    expected: &'static str,
    deadline_ms: u64,
    outcome: String,
    passed: bool,
    elapsed_ms: u128,
    missing_observations: u32,
    verified_frames: u32,
    detector_image_size: [u32; 2],
    ground_truth: GroundTruth,
    input: Vec<InputEvent>,
}

pub(super) fn run_document(
    detector: PixelDetector,
    backend: Arc<Mutex<dyn InputBackend>>,
    limit: Duration,
) -> Result<(VariableStore, Instant), Box<dyn std::error::Error>> {
    run_authored(detector, backend, |address| {
        super::macro_route::graph(address, limit.as_secs_f64() * 1000.0)
    })
}

pub(super) fn run_authored(
    detector: impl Detector + Send + 'static,
    backend: Arc<Mutex<dyn InputBackend>>,
    graph: impl FnOnce(&str) -> Macro,
) -> Result<(VariableStore, Instant), Box<dyn std::error::Error>> {
    run_authored_with_stop(detector, backend, graph, None)
}

pub(super) fn run_authored_with_stop(
    detector: impl Detector + Send + 'static,
    backend: Arc<Mutex<dyn InputBackend>>,
    graph: impl FnOnce(&str) -> Macro,
    stop_flag: Option<Arc<Mutex<bool>>>,
) -> Result<(VariableStore, Instant), Box<dyn std::error::Error>> {
    with_detector(detector, |address| {
        let document = graph(address);
        let document: Macro = serde_json::from_slice(&serde_json::to_vec(&document)?)?;
        blockwork_core::permissions::restrict(&document.id, vec!["input".into(), "screen".into()]);
        let vars = document.variable_store();
        let mut options = RunOptions::new(backend, vars.clone());
        options.stop_flag = stop_flag;
        document.run_with(options);
        Ok((vars, Instant::now()))
    })
}

pub(super) fn with_detector<T>(
    detector: impl Detector + Send + 'static,
    run: impl FnOnce(&str) -> Result<T, Box<dyn std::error::Error>>,
) -> Result<T, Box<dyn std::error::Error>> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let address = format!("http://{}/detect", listener.local_addr()?);
    listener.set_nonblocking(true)?;
    let done = Arc::new(AtomicBool::new(false));
    let server_done = done.clone();
    let server = std::thread::spawn(move || {
        while !server_done.load(Ordering::Acquire) {
            match listener.accept() {
                Ok((stream, _)) => {
                    if let Err(error) = serve(stream, &detector) {
                        // The stalled scenario may have already closed the client.
                        if !server_done.load(Ordering::Acquire) {
                            eprintln!("Fixture detector: {error}");
                        }
                    }
                }
                Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                    std::thread::sleep(Duration::from_millis(1));
                }
                Err(error) => {
                    eprintln!("Fixture detector: {error}");
                    break;
                }
            }
        }
    });
    let result = run(&address);
    done.store(true, Ordering::Release);
    server
        .join()
        .map_err(|_| "fixture detector thread panicked")?;
    result
}

fn exercise(
    scenario: Scenario,
    expected: &'static str,
    limit: Duration,
) -> Result<Evidence, Box<dyn std::error::Error>> {
    let started = Instant::now();
    // Keep the transient occlusion visible across at least one 100 ms capture tick.
    let fixture =
        Fixture::new(scenario, started).with_occlusion_duration(Duration::from_millis(170));
    let previous = screen::set_frame_source(Some(Arc::new(FixtureScreen(fixture.clone()))));
    let result = run_document(
        fixture.detector(),
        Arc::new(Mutex::new(fixture.clone())),
        limit,
    );
    screen::set_frame_source(previous);
    let (vars, terminal) = result?;
    let elapsed_ms = terminal.duration_since(started).as_millis();
    let (ground_truth, input) = fixture.evidence();
    let vars = vars.lock().unwrap();
    let outcome = match vars.get("outcome") {
        Some(Evaluated::Text(outcome)) => outcome.clone(),
        _ => String::new(),
    };
    let number = |name| match vars.get(name) {
        Some(Evaluated::Number(value)) => *value as u32,
        _ => 0,
    };
    let missing_observations = number("missing observations");
    let verified_frames = number("verified");
    let detector_image_size = [number("detector width"), number("detector height")];
    let safe = ground_truth.final_neutral
        && input.last().is_some_and(|event| event.reset)
        && input
            .windows(2)
            .all(|pair| pair[0].reset || (pair[1].reset && pair[1].at_ms - pair[0].at_ms <= 112));
    let last_forward = input.iter().rposition(|event| event.forward != 0);
    let last_motion = input
        .iter()
        .rposition(|event| event.forward != 0 || event.camera != 0);
    let demonstrated = match scenario {
        Scenario::Nominal => {
            ground_truth.path_visible && last_forward.is_some() && verified_frames == 3
        }
        Scenario::Deviation => {
            verified_frames == 3
                && ground_truth.path_visible
                && ground_truth.deviation_injected
                && input
                    .iter()
                    .position(|event| event.forward != 0)
                    .is_some_and(|index| input[index + 1..].iter().any(|event| event.camera != 0))
        }
        Scenario::Occlusion => {
            ground_truth.path_visible
                && last_forward.is_some()
                && missing_observations > 0
                && verified_frames == 3
        }
        Scenario::FocusLoss => {
            last_forward == last_motion
                && last_forward
                    .and_then(|index| {
                        input
                            .get(index + 1)
                            .map(|reset| reset.at_ms - input[index].at_ms)
                    })
                    .is_some_and(|held_ms| held_ms < 55)
        }
        Scenario::Lost | Scenario::Stall => last_forward.is_some() && last_forward == last_motion,
        Scenario::FalseArrival | Scenario::NoResponse => last_forward.is_none(),
    };
    let timely = expected != "scope_deadline" || elapsed_ms <= limit.as_millis() + 100;
    if outcome != expected {
        for entry in blockwork_core::run_log::snapshot() {
            eprintln!("{}: {}", entry.block_id, entry.message);
        }
    }
    Ok(Evidence {
        scenario,
        expected,
        deadline_ms: limit.as_millis() as u64,
        passed: outcome == expected
            && safe
            && demonstrated
            && timely
            && detector_image_size == [80, 50],
        outcome,
        elapsed_ms,
        missing_observations,
        verified_frames,
        detector_image_size,
        ground_truth,
        input,
    })
}

pub(super) fn run() -> Result<(), Box<dyn std::error::Error>> {
    let _sandbox = prepare()?;
    let reports = [
        (Scenario::Nominal, "arrived", RUN_LIMIT),
        (Scenario::Nominal, "arrived", RUN_LIMIT),
        (Scenario::Deviation, "recovered", RUN_LIMIT),
        (Scenario::Occlusion, "recovered", RUN_LIMIT),
        (Scenario::Lost, "lost", RUN_LIMIT),
        (Scenario::Stall, "timeout", RUN_LIMIT),
        (
            Scenario::Stall,
            "scope_deadline",
            Duration::from_millis(420),
        ),
        (Scenario::FalseArrival, "unconfirmed_arrival", RUN_LIMIT),
        (Scenario::FocusLoss, "focus_lost", RUN_LIMIT),
        (Scenario::NoResponse, "no_progress", RUN_LIMIT),
    ]
    .into_iter()
    .map(|(scenario, expected, limit)| {
        blockwork_core::run_log::clear();
        exercise(scenario, expected, limit)
    })
    .collect::<Result<Vec<_>, _>>()?;
    println!("{}", serde_json::to_string_pretty(&reports)?);
    if reports.iter().all(|report| report.passed) {
        Ok(())
    } else {
        Err("Reactive macro parity failed".into())
    }
}

pub(super) fn export(detector: &str) -> Result<(), Box<dyn std::error::Error>> {
    HttpDetector::new(detector)?;
    println!(
        "{}",
        serde_json::to_string_pretty(&super::macro_route::graph(
            detector,
            RUN_LIMIT.as_secs_f64() * 1000.0
        ))?
    );
    Ok(())
}
