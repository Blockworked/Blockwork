//! External X11 scene and pixel capture for the Linux virtual-controller fixture.

#[path = "authored_controller.rs"]
mod authored_controller;
#[path = "relay/mod.rs"]
mod relay;
#[path = "timed_cue.rs"]
mod timed_cue;
#[path = "visual_benchmark.rs"]
mod visual_benchmark;

use crate::fixture::{Fixture, GroundTruth, HEIGHT, InputEvent, Scenario, WIDTH};
use crate::macro_fixture;
use crate::macro_route::WINDOW_TITLE;
use crate::route::{self, Outcome, RouteRun, Timing};
use blockwork_core::detect::{Query, Sort, bounded::ObservationWorker};
use blockwork_core::input::value::Evaluated;
use blockwork_core::input::{gamepad::GamepadState, native_gamepad, virtual_gamepad::Lease};
use blockwork_core::macros::backend::evdev::EvdevBackend;
use blockwork_core::screen::latest::{CaptureOptions, LatestFrames};
use blockwork_core::screen::{Image, Rect, Shot};
use blockwork_core::window::{self, DesktopKind, MatchBy};
use evdev::{AbsoluteAxisCode as Axis, Device, EventSummary};
use serde::{Deserialize, Serialize};
use std::ffi::OsStr;
use std::io::{self, BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
    mpsc,
};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::{
    self, AtomEnum, ConnectionExt, CreateGCAux, CreateWindowAux, ImageFormat, ImageOrder,
    InputFocus, Window, WindowClass,
};
use x11rb::rust_connection::RustConnection;
use x11rb::wrapper::ConnectionExt as _;

const DEVICE_NAME: &str = "Blockwork Virtual Gamepad";
const FOCUS_TARGET: &str = "Blockwork route focus target";
const STARTUP: Duration = Duration::from_secs(3);
const TICK: Duration = Duration::from_millis(5);
const TIMING: Timing = Timing {
    run: Duration::from_secs(8),
    observe: Duration::from_millis(450),
    frame_age: Duration::from_millis(150),
    command_ttl: Duration::from_millis(150),
    pulse: Duration::from_millis(35),
    settle: Duration::from_millis(65),
};

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

#[derive(Debug, Deserialize, Serialize)]
struct SceneReport {
    ground_truth: GroundTruth,
    received_input: Vec<InputEvent>,
    kernel_neutral: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    focus_switch_at_ms: Option<u128>,
}

#[derive(Serialize)]
struct ExternalReport {
    run: usize,
    scenario: Scenario,
    expected: Outcome,
    passed: bool,
    route: RouteRun,
    scene: SceneReport,
}

#[derive(Serialize)]
struct MacroReport {
    scenario: Scenario,
    expected: &'static str,
    outcome: String,
    elapsed_ms: u128,
    verified_frames: u32,
    missing_observations: u32,
    detector_image_size: [u32; 2],
    longest_pulse_ms: Option<u64>,
    passed: bool,
    scene: SceneReport,
}

pub fn dispatch(mode: &OsStr) -> Result<()> {
    let mut args = std::env::args_os().skip(2);
    match mode.to_str() {
        Some("--external") => run_suite(),
        Some("--external-macro") => run_macro_suite(),
        Some("--authored-controller") => authored_controller::run(false),
        Some("--authored-steering") => authored_controller::run(true),
        Some("--authored-cue") => timed_cue::run(),
        Some("--visual-relay") => relay::run(),
        Some("--portable-relay-pack") => {
            let output = args
                .next()
                .ok_or("Specify a new directory for the pack artifacts")?;
            relay::portable_pack::run(Path::new(&output))
        }
        Some("--portable-relay-window") => relay::portable_pack::serve_window(),
        Some("--sustained-relay") => relay::sustained::run(relay::sustained::Schedule::Short),
        Some("--sustained-relay-soak") => relay::sustained::run(relay::sustained::Schedule::Soak),
        Some("--sustained-relay-scene") => relay::sustained::serve(args),
        Some("--relay-scene") => relay::serve(args),
        Some("--controller-window") => serve_scene(Scenario::Nominal, None, false),
        Some("--cue-window") => serve_scene(Scenario::Nominal, None, true),
        Some("--continuous-benchmark") => visual_benchmark::run(args),
        Some("--continuous-scene") => visual_benchmark::serve(args),
        Some("--scene") => {
            let scenario = args.next().ok_or("Expected scenario")?;
            let scenario = serde_json::from_str(scenario.to_str().ok_or("Invalid scenario")?)?;
            let device = args.next().ok_or("Expected gamepad device")?;
            serve_scene(scenario, Some(Path::new(&device)), false)
        }
        _ => Err(
            "Use --external for the X11 fixture or --external-macro for the KWin macro fixture"
                .into(),
        ),
    }
}

fn run_macro_suite() -> Result<()> {
    if window::desktop_kind() != Some(DesktopKind::Kde) {
        return Err("The external macro fixture needs KWin with Xwayland".into());
    }
    let _config = macro_fixture::prepare()?;
    let existing = gamepads();
    native_gamepad::prepare()?;
    let device = wait_for_gamepad(&existing)?;
    let reports = [
        (Scenario::Nominal, "arrived"),
        (Scenario::Nominal, "arrived"),
        (Scenario::Deviation, "recovered"),
        (Scenario::Lost, "lost"),
        (Scenario::FocusLoss, "focus_lost"),
        (Scenario::FalseArrival, "unconfirmed_arrival"),
    ]
    .into_iter()
    .map(|(scenario, expected)| run_macro_scene(scenario, expected, &device))
    .collect::<Result<Vec<_>>>()?;
    println!("{}", serde_json::to_string_pretty(&reports)?);
    if reports.iter().all(|report| report.passed) {
        Ok(())
    } else {
        Err("External macro route acceptance failed".into())
    }
}

fn run_macro_scene(
    scenario: Scenario,
    expected: &'static str,
    device: &Path,
) -> Result<MacroReport> {
    let mut child = ChildScene::spawn(scenario, device)?;
    child.window()?;
    let ready = Instant::now() + STARTUP;
    let target = loop {
        match window::resolve(WINDOW_TITLE, MatchBy::Exact) {
            Ok(target) => break target,
            Err(error) if Instant::now() >= ready => return Err(error.into()),
            Err(_) => std::thread::sleep(TICK),
        }
    };
    window::act(window::Action::Focus, WINDOW_TITLE, MatchBy::Exact)?;
    if window::resolve("", MatchBy::Any)? != target {
        return Err("KWin did not focus the external macro fixture".into());
    }
    let started = Instant::now();
    blockwork_core::run_log::clear();
    let detector = Fixture::new(Scenario::Nominal, started).detector();
    let (vars, terminal) = macro_fixture::run_document(
        detector,
        Arc::new(Mutex::new(EvdevBackend::default())),
        TIMING.run,
    )?;
    let elapsed_ms = terminal.duration_since(started).as_millis();
    let scene = child.report()?;
    let vars = vars.lock().unwrap();
    let outcome = match vars.get("outcome") {
        Some(Evaluated::Text(outcome)) => outcome.clone(),
        _ => String::new(),
    };
    let number = |name| match vars.get(name) {
        Some(Evaluated::Number(value)) => *value as u32,
        _ => 0,
    };
    let verified_frames = number("verified");
    let missing_observations = number("missing observations");
    let detector_image_size = [number("detector width"), number("detector height")];
    let input = &scene.received_input;
    let active = |event: &InputEvent| event.forward != 0 || event.camera != 0;
    let longest_pulse_ms = input
        .windows(2)
        .filter(|pair| active(&pair[0]) && !active(&pair[1]))
        .map(|pair| pair[1].at_ms - pair[0].at_ms)
        .max();
    let bounded_pulses = input.iter().enumerate().all(|(i, event)| {
        !active(event)
            || input
                .get(i + 1)
                .is_some_and(|next| !active(next) && next.at_ms - event.at_ms <= 112)
    });
    let first_forward = input.iter().position(|event| event.forward != 0);
    let last_forward = input.iter().rposition(|event| event.forward != 0);
    let demonstrated = match scenario {
        Scenario::Nominal => {
            verified_frames == 3 && scene.ground_truth.path_visible && first_forward.is_some()
        }
        Scenario::Deviation => {
            verified_frames == 3
                && scene.ground_truth.path_visible
                && scene.ground_truth.deviation_injected
                && first_forward
                    .is_some_and(|i| input[i + 1..].iter().any(|event| event.camera != 0))
        }
        Scenario::Lost => {
            missing_observations >= 4
                && last_forward.is_some()
                && input.iter().rposition(active) == last_forward
        }
        Scenario::FocusLoss => {
            scene.focus_switch_at_ms.is_some()
                && first_forward == last_forward
                && last_forward.is_some()
                && input.iter().rposition(active) == last_forward
                && last_forward.is_some_and(|i| input.get(i + 1).is_some_and(|next| !active(next)))
        }
        Scenario::FalseArrival => {
            verified_frames == 0 && first_forward.is_none() && !scene.ground_truth.path_visible
        }
        _ => false,
    };
    let passed = outcome == expected
        && demonstrated
        && bounded_pulses
        && scene.kernel_neutral
        && scene.ground_truth.final_neutral
        && detector_image_size == [80, 50];
    if !passed {
        for entry in blockwork_core::run_log::snapshot() {
            eprintln!("{}: {}", entry.block_id, entry.message);
        }
    }
    Ok(MacroReport {
        scenario,
        expected,
        outcome,
        elapsed_ms,
        verified_frames,
        missing_observations,
        detector_image_size,
        longest_pulse_ms,
        passed,
        scene,
    })
}

fn gamepads() -> Vec<PathBuf> {
    evdev::enumerate()
        .filter_map(|(path, device)| (device.name() == Some(DEVICE_NAME)).then_some(path))
        .collect()
}

fn wait_for_gamepad(existing: &[PathBuf]) -> Result<PathBuf> {
    let deadline = Instant::now() + STARTUP;
    while Instant::now() < deadline {
        let new: Vec<_> = gamepads()
            .into_iter()
            .filter(|path| !existing.contains(path))
            .collect();
        match new.as_slice() {
            [path] => return Ok(path.clone()),
            [] => std::thread::sleep(TICK),
            _ => return Err("Multiple new Blockwork controllers appeared".into()),
        }
    }
    Err("No new Blockwork evdev controller appeared".into())
}

fn run_suite() -> Result<()> {
    let existing = gamepads();
    native_gamepad::prepare()?;
    let device = wait_for_gamepad(&existing)?;
    let cases = [
        (Scenario::Nominal, Outcome::Arrived),
        (Scenario::Nominal, Outcome::Arrived),
        (Scenario::Deviation, Outcome::Recovered),
        (Scenario::Lost, Outcome::Lost),
    ];
    let mut reports = Vec::new();
    for (index, (scenario, expected)) in cases.into_iter().enumerate() {
        let report = run_scene(index + 1, scenario, expected, &device)
            .map_err(|error| format!("External scene {} ({scenario:?}): {error}", index + 1))?;
        reports.push(report);
    }
    println!("{}", serde_json::to_string_pretty(&reports)?);
    if reports.iter().all(|report| report.passed) {
        Ok(())
    } else {
        Err("External visual route acceptance failed".into())
    }
}

struct ChildScene {
    child: Child,
    input: ChildStdin,
    output: mpsc::Receiver<String>,
}

impl ChildScene {
    fn spawn(scenario: Scenario, device: &Path) -> Result<Self> {
        Self::spawn_mode("--scene", &serde_json::to_string(&scenario)?, device)
    }

    fn spawn_mode(mode: &str, argument: &str, device: &Path) -> Result<Self> {
        Self::start(
            Command::new(std::env::current_exe()?)
                .args([mode, argument])
                .arg(device),
        )
    }

    fn start(command: &mut Command) -> Result<Self> {
        let mut child = command
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let input = child
            .stdin
            .take()
            .ok_or("Fixture control pipe unavailable")?;
        let stdout = child
            .stdout
            .take()
            .ok_or("Fixture output pipe unavailable")?;
        let (write, output) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stdout)
                .lines()
                .map_while(std::result::Result::ok)
            {
                if write.send(line).is_err() {
                    break;
                }
            }
        });
        Ok(Self {
            child,
            input,
            output,
        })
    }

    fn window(&self) -> Result<Window> {
        Ok(self
            .output
            .recv_timeout(STARTUP)
            .map_err(|error| format!("Waiting for the external fixture window: {error}"))?
            .parse()?)
    }

    fn report(&mut self) -> Result<SceneReport> {
        self.read_report()
    }

    fn read_report<T: serde::de::DeserializeOwned>(&mut self) -> Result<T> {
        self.input.write_all(b"report\n")?;
        let json = self
            .output
            .recv_timeout(STARTUP)
            .map_err(|error| format!("Waiting for the external fixture report: {error}"))?;
        Ok(serde_json::from_str(&json)?)
    }
}

impl Drop for ChildScene {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn run_scene(
    run: usize,
    scenario: Scenario,
    expected: Outcome,
    device: &Path,
) -> Result<ExternalReport> {
    let mut child = ChildScene::spawn(scenario, device)?;
    let window = child.window()?;
    let (connection, screen) = x11rb::connect(None)?;
    let root = connection.setup().roots[screen].root;
    verify_pixel_format(&connection, screen)?;
    connection
        .set_input_focus(InputFocus::PARENT, window, x11rb::CURRENT_TIME)?
        .check()?;
    if !is_focused(&connection, window) {
        return Err("Focus was not granted to the fixture window".into());
    }
    let frames = LatestFrames::start(
        CaptureOptions {
            interval: Duration::from_millis(17),
            ..Default::default()
        },
        move || read_window(&connection, root, window).map_err(|error| error.to_string()),
    )?;
    let fixture = Fixture::new(scenario, Instant::now());
    let detector = fixture.detector();
    let mut worker = ObservationWorker::start_latest(
        Query {
            pattern: String::new(),
            by: MatchBy::Exact,
            detector: String::new(),
            label: String::new(),
            min_score: 0.7,
            sort: Sort::Score,
            region: None,
        },
        frames.clone(),
        move || Ok(Box::new(detector)),
    )?;
    let focus = Arc::new(AtomicBool::new(true));
    let (complete, done) = mpsc::channel::<()>();
    let watched = focus.clone();
    let (focus_connection, _) = x11rb::connect(None)?;
    std::thread::spawn(move || {
        while matches!(
            done.recv_timeout(TICK),
            Err(mpsc::RecvTimeoutError::Timeout)
        ) {
            if !is_focused(&focus_connection, window) {
                watched.store(false, Ordering::Release);
                break;
            }
        }
    });
    let started = Instant::now();
    let lease_focus = focus.clone();
    let mut lease = Lease::acquire_until(
        Arc::new(Mutex::new(EvdevBackend::default())),
        Arc::new(move || !lease_focus.load(Ordering::Acquire)),
        started + TIMING.run,
    )?;
    let route = route::run(&frames, &mut worker, &mut lease, &focus, started, &TIMING);
    let _ = complete.send(());
    let scene = child.report()?;
    let last_active = scene
        .received_input
        .iter()
        .rposition(|event| event.forward != 0 || event.camera != 0);
    let last_forward = scene
        .received_input
        .iter()
        .rposition(|event| event.forward != 0);
    let demonstration = match scenario {
        Scenario::Nominal => scene.ground_truth.path_visible && last_forward.is_some(),
        Scenario::Deviation => {
            scene.ground_truth.path_visible && scene.ground_truth.deviation_injected
        }
        Scenario::Lost => {
            last_active == last_forward && last_forward.is_some() && route.missing_frames() > 0
        }
        _ => false,
    };
    let passed = route.outcome == expected
        && demonstration
        && route
            .neutral_acknowledged_at_ms
            .is_some_and(|ack| ack.saturating_sub(route.terminal_at_ms) <= 100)
        && scene.kernel_neutral
        && scene.ground_truth.final_neutral;
    Ok(ExternalReport {
        run,
        scenario,
        expected,
        passed,
        route,
        scene,
    })
}

fn verify_pixel_format(connection: &RustConnection, screen: usize) -> Result<()> {
    let setup = connection.setup();
    let root = &setup.roots[screen];
    let visual = root
        .allowed_depths
        .iter()
        .flat_map(|depth| &depth.visuals)
        .find(|visual| visual.visual_id == root.root_visual);
    if setup.image_byte_order != ImageOrder::LSB_FIRST
        || !setup
            .pixmap_formats
            .iter()
            .any(|format| format.depth == root.root_depth && format.bits_per_pixel == 32)
        || !visual.is_some_and(|visual| {
            (visual.red_mask, visual.green_mask, visual.blue_mask) == (0xff0000, 0x00ff00, 0x0000ff)
        })
    {
        return Err("Fixture requires an X11 BGRX visual".into());
    }
    Ok(())
}

fn is_focused(connection: &RustConnection, window: Window) -> bool {
    connection
        .get_input_focus()
        .ok()
        .and_then(|cookie| cookie.reply().ok())
        .is_some_and(|reply| reply.focus == window)
}

fn read_window(connection: &RustConnection, root: Window, window: Window) -> Result<(Rect, Shot)> {
    let size = connection.get_geometry(window)?.reply()?;
    let origin = connection
        .translate_coordinates(window, root, 0, 0)?
        .reply()?;
    let reply = connection
        .get_image(
            ImageFormat::Z_PIXMAP,
            window,
            0,
            0,
            size.width,
            size.height,
            u32::MAX,
        )?
        .reply()?;
    let mut rgba = reply.data;
    if rgba.len() != usize::from(size.width) * usize::from(size.height) * 4 {
        return Err("Unexpected pixel layout in fixture capture".into());
    }
    for pixel in rgba.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        pixel[3] = 255;
    }
    let x = f64::from(origin.dst_x);
    let y = f64::from(origin.dst_y);
    let bounds = Rect {
        x,
        y,
        width: size.width.into(),
        height: size.height.into(),
    };
    let shot = Shot {
        image: Image {
            width: size.width.into(),
            height: size.height.into(),
            rgba,
        },
        origin: (x, y),
        scale: 1.0,
        captured: Instant::now(),
    };
    Ok((bounds, shot))
}

fn serve_scene(scenario: Scenario, path: Option<&Path>, cue: bool) -> Result<()> {
    let scene_started = Instant::now();
    let fixture = Fixture::new(scenario, scene_started);
    let (connection, screen) = x11rb::connect(None)?;
    verify_pixel_format(&connection, screen)?;
    let root = &connection.setup().roots[screen];
    if matches!(scenario, Scenario::FocusLoss) {
        let other = connection.generate_id()?;
        connection
            .create_window(
                root.root_depth,
                other,
                root.root,
                0,
                0,
                160,
                100,
                0,
                WindowClass::INPUT_OUTPUT,
                root.root_visual,
                &CreateWindowAux::new().background_pixel(root.black_pixel),
            )?
            .check()?;
        connection
            .change_property8(
                xproto::PropMode::REPLACE,
                other,
                AtomEnum::WM_NAME,
                AtomEnum::STRING,
                FOCUS_TARGET.as_bytes(),
            )?
            .check()?;
        connection.map_window(other)?.check()?;
    }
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
            WINDOW_TITLE.as_bytes(),
        )?
        .check()?;
    let gc = connection.generate_id()?;
    connection
        .create_gc(gc, window, &CreateGCAux::new())?
        .check()?;
    connection.map_window(window)?.check()?;
    let deadline = Instant::now() + STARTUP;
    while connection.get_window_attributes(window)?.reply()?.map_state != xproto::MapState::VIEWABLE
    {
        if Instant::now() >= deadline {
            return Err("The fixture window did not map".into());
        }
        std::thread::sleep(TICK);
    }
    let gamepad = path
        .map(|path| -> io::Result<_> {
            let mut device = Device::open(path)?;
            device.grab()?;
            device.set_nonblocking(true)?;
            Ok(device)
        })
        .transpose()?;
    draw(&connection, &fixture, window, gc, root.root_depth)?;
    println!("{window}");
    io::stdout().flush()?;
    let Some(mut gamepad) = gamepad else {
        let mut line = String::new();
        io::stdin().read_line(&mut line)?;
        if cue && line.trim() == "show cue" {
            let mut image = fixture.capture().1.image;
            crate::fixture::paint(&mut image, 30, 22, 22, 22, crate::fixture::CUE);
            let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)?;
            draw_image(&connection, window, gc, root.root_depth, image)?;
            println!("{}", at.as_micros());
            io::stdout().flush()?;
            io::stdin().read_line(&mut line)?;
        }
        return Ok(());
    };
    let (request, report) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = io::stdin().read_line(&mut line);
        let _ = request.send(());
    });
    let mut pad = GamepadState::default();
    let mut focus_switch_at_ms = None;
    loop {
        update_scene(&fixture, &mut gamepad, &mut pad)?;
        if matches!(scenario, Scenario::FocusLoss)
            && focus_switch_at_ms.is_none()
            && pad.left_y > 8_000
        {
            focus_switch_at_ms = Some(scene_started.elapsed().as_millis());
            window::act(window::Action::Focus, FOCUS_TARGET, MatchBy::Exact)?;
        }
        draw(&connection, &fixture, window, gc, root.root_depth)?;
        if !matches!(
            report.recv_timeout(TICK),
            Err(mpsc::RecvTimeoutError::Timeout)
        ) {
            update_scene(&fixture, &mut gamepad, &mut pad)?;
            let (ground_truth, received_input) = fixture.evidence();
            let kernel_neutral = is_neutral(&gamepad)?;
            println!(
                "{}",
                serde_json::to_string(&SceneReport {
                    ground_truth,
                    received_input,
                    kernel_neutral,
                    focus_switch_at_ms,
                })?
            );
            return Ok(());
        }
    }
}

fn is_neutral(gamepad: &Device) -> io::Result<bool> {
    let axes = gamepad.get_abs_state()?;
    Ok([
        Axis::ABS_X,
        Axis::ABS_Y,
        Axis::ABS_RX,
        Axis::ABS_RY,
        Axis::ABS_Z,
        Axis::ABS_RZ,
        Axis::ABS_HAT0X,
        Axis::ABS_HAT0Y,
    ]
    .into_iter()
    .all(|axis| axes[usize::from(axis.0)].value == 0)
        && gamepad.get_key_state()?.iter().next().is_none())
}

fn update_scene(fixture: &Fixture, device: &mut Device, pad: &mut GamepadState) -> io::Result<()> {
    let events = match device.fetch_events() {
        Ok(events) => events,
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(()),
        Err(error) => return Err(error),
    };
    let mut changed = false;
    for event in events {
        match event.destructure() {
            EventSummary::AbsoluteAxis(_, Axis::ABS_Y, value) => {
                pad.left_y = (-value) as i16;
                changed = true;
            }
            EventSummary::AbsoluteAxis(_, Axis::ABS_RX, value) => {
                pad.right_x = value as i16;
                changed = true;
            }
            EventSummary::Synchronization(_, evdev::SynchronizationCode::SYN_REPORT, _)
                if changed =>
            {
                fixture.apply(pad, false);
                changed = false;
            }
            _ => {}
        }
    }
    Ok(())
}

fn draw(
    connection: &RustConnection,
    fixture: &Fixture,
    window: Window,
    gc: u32,
    depth: u8,
) -> Result<()> {
    let (_, shot) = fixture.capture();
    draw_image(connection, window, gc, depth, shot.image)
}

fn draw_image(
    connection: &RustConnection,
    window: Window,
    gc: u32,
    depth: u8,
    image: Image,
) -> Result<()> {
    let width = u16::try_from(image.width)?;
    let height = u16::try_from(image.height)?;
    let mut data = image.rgba;
    for pixel in data.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        pixel[3] = 0;
    }
    connection
        .put_image(
            ImageFormat::Z_PIXMAP,
            window,
            gc,
            width,
            height,
            0,
            0,
            0,
            depth,
            &data,
        )?
        .check()?;
    Ok(())
}
