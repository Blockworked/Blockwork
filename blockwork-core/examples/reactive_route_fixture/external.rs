//! External X11 scene and pixel capture for the Linux virtual-controller fixture.

use crate::fixture::{Fixture, GroundTruth, HEIGHT, InputEvent, Scenario, WIDTH};
use crate::route::{self, Outcome, RouteRun, Timing};
use blockwork_core::detect::{Query, Sort, bounded::ObservationWorker};
use blockwork_core::input::{gamepad::GamepadState, native_gamepad, virtual_gamepad::Lease};
use blockwork_core::macros::backend::evdev::EvdevBackend;
use blockwork_core::screen::latest::{CaptureOptions, LatestFrames};
use blockwork_core::screen::{Image, Rect, Shot};
use blockwork_core::window::MatchBy;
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

pub fn dispatch(mode: &OsStr) -> Result<()> {
    let mut args = std::env::args_os().skip(2);
    match mode.to_str() {
        Some("--external") => run_suite(),
        Some("--scene") => {
            let scenario = args.next().ok_or("Expected scenario")?;
            let scenario = serde_json::from_str(scenario.to_str().ok_or("Invalid scenario")?)?;
            let device = args.next().ok_or("Expected gamepad device")?;
            serve_scene(scenario, Path::new(&device))
        }
        _ => Err("Use --external for the X11 and evdev fixture".into()),
    }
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
        let report = run_scene(index + 1, scenario, expected, &device)?;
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
        let mut child = Command::new(std::env::current_exe()?)
            .args(["--scene", &serde_json::to_string(&scenario)?])
            .arg(device)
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
    let window: Window = child.output.recv_timeout(STARTUP)?.parse()?;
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
    child.input.write_all(b"report\n")?;
    let scene: SceneReport = serde_json::from_str(&child.output.recv_timeout(STARTUP)?)?;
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

fn serve_scene(scenario: Scenario, path: &Path) -> Result<()> {
    let fixture = Fixture::new(scenario, Instant::now());
    let (connection, screen) = x11rb::connect(None)?;
    verify_pixel_format(&connection, screen)?;
    let root = &connection.setup().roots[screen];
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
            b"Blockwork route fixture",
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
    let mut gamepad = Device::open(path)?;
    gamepad.grab()?;
    gamepad.set_nonblocking(true)?;
    let (request, report) = mpsc::channel();
    std::thread::spawn(move || {
        let mut line = String::new();
        let _ = io::stdin().read_line(&mut line);
        let _ = request.send(());
    });
    draw(&connection, &fixture, window, gc, root.root_depth)?;
    println!("{window}");
    io::stdout().flush()?;
    let mut pad = GamepadState::default();
    loop {
        update_scene(&fixture, &mut gamepad, &mut pad)?;
        draw(&connection, &fixture, window, gc, root.root_depth)?;
        if !matches!(
            report.recv_timeout(TICK),
            Err(mpsc::RecvTimeoutError::Timeout)
        ) {
            update_scene(&fixture, &mut gamepad, &mut pad)?;
            let (ground_truth, received_input) = fixture.evidence();
            let axes = gamepad.get_abs_state()?;
            let kernel_neutral = [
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
                && gamepad.get_key_state()?.iter().next().is_none();
            println!(
                "{}",
                serde_json::to_string(&SceneReport {
                    ground_truth,
                    received_input,
                    kernel_neutral
                })?
            );
            return Ok(());
        }
    }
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
    let mut data = shot.image.rgba;
    for pixel in data.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        pixel[3] = 0;
    }
    connection
        .put_image(
            ImageFormat::Z_PIXMAP,
            window,
            gc,
            WIDTH as u16,
            HEIGHT as u16,
            0,
            0,
            0,
            depth,
            &data,
        )?
        .check()?;
    Ok(())
}
