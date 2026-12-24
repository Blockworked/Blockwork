//! Verify authored controller effects against kernel evdev in private KWin.

use super::{
    ChildScene, DesktopKind, Device, EvdevBackend, EventSummary, Fixture, MatchBy, Result, STARTUP,
    Scenario, TICK, WINDOW_TITLE, gamepads, is_neutral, macro_fixture, native_gamepad,
    wait_for_gamepad, window,
};
use blockwork_core::input::{
    gamepad::{GamepadButton, GamepadStick},
    value::{Evaluated, Value},
};
use blockwork_core::macros::{Instruction, InstructionKind as K, Macro, VariableDef};
use evdev::{AbsoluteAxisCode, KeyCode, SynchronizationCode};
use serde::{Deserialize, Serialize};
use std::io;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Instant, UNIX_EPOCH};

const COMPLETED: &str = "completed";
const OBSERVATION: &str = "observation";

fn document(detector: &str, steering: bool) -> Macro {
    let observe = || K::ObserveWindow {
        pattern: Value::text(WINDOW_TITLE),
        by: "Exact".into(),
        detector: Value::text(detector),
        label: Value::text(""),
        confidence: Value::number(50.0),
        timeout: Value::number(750.0),
        max_age: Value::number(750.0),
        max_detector_side: Some(Value::number(80.0)),
        max_rate: None,
        variable: OBSERVATION.into(),
        region: String::new(),
    };
    let duration = Value::number(150.0);
    let mut body = if steering {
        [0.5, -0.5, 0.25]
            .into_iter()
            .flat_map(|right| {
                [
                    observe(),
                    K::GamepadSteer {
                        left_x: Value::number(0.0),
                        left_y: Value::number(0.5),
                        right_x: Value::number(right),
                        right_y: Value::number(0.0),
                        sticks: Default::default(),
                    },
                    K::Wait(Value::number(50.0)),
                ]
            })
            .collect()
    } else {
        vec![
            observe(),
            K::GamepadButtonPulse {
                button: GamepadButton::South,
                duration: duration.clone(),
                guard_observation: true,
                mode: Default::default(),
                release: false,
            },
            observe(),
            K::GamepadTriggerPulse {
                left: true,
                amount: Value::number(0.5),
                duration: duration.clone(),
                guard_observation: true,
                mode: Default::default(),
            },
            observe(),
            K::GamepadStickPulse {
                stick: GamepadStick::Right,
                x: Value::number(0.5),
                y: Value::number(-0.25),
                duration,
                guard_observation: true,
                mode: Default::default(),
            },
        ]
    };
    body.push(K::SetVariable(COMPLETED.into(), Value::number(1.0)));
    let mut doc = Macro::new(
        "Authored controller".into(),
        String::new(),
        vec![Instruction::new(K::RunWithin {
            duration: Value::number(4000.0),
            body: body.into_iter().map(Instruction::new).collect(),
        })],
    );
    doc.variables = [COMPLETED, OBSERVATION]
        .into_iter()
        .map(|name| VariableDef {
            name: name.into(),
            value: Evaluated::Number(0.0),
        })
        .collect();
    doc
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct Controls {
    pub(super) south: i32,
    pub(super) left_trigger: i32,
    pub(super) left_y: i32,
    pub(super) right_x: i32,
    pub(super) right_y: i32,
}

#[derive(Serialize, Deserialize)]
pub(super) struct Frame {
    pub(super) timestamp_us: u128,
    pub(super) controls: Controls,
}

pub(super) fn capture_frames(gamepad: &mut Device, current: &mut Controls) -> Result<Vec<Frame>> {
    let mut frames = Vec::new();
    let events = match gamepad.fetch_events() {
        Ok(events) => events,
        Err(error) if error.kind() == io::ErrorKind::WouldBlock => return Ok(frames),
        Err(error) => return Err(error.into()),
    };
    for event in events {
        match event.destructure() {
            EventSummary::Key(_, KeyCode::BTN_SOUTH, value) => current.south = value,
            EventSummary::AbsoluteAxis(_, AbsoluteAxisCode::ABS_Z, value) => {
                current.left_trigger = value;
            }
            EventSummary::AbsoluteAxis(_, AbsoluteAxisCode::ABS_Y, value) => current.left_y = value,
            EventSummary::AbsoluteAxis(_, AbsoluteAxisCode::ABS_RX, value) => {
                current.right_x = value
            }
            EventSummary::AbsoluteAxis(_, AbsoluteAxisCode::ABS_RY, value) => {
                current.right_y = value
            }
            EventSummary::Synchronization(_, SynchronizationCode::SYN_REPORT, _) => {
                frames.push(Frame {
                    timestamp_us: event.timestamp().duration_since(UNIX_EPOCH)?.as_micros(),
                    controls: *current,
                });
            }
            _ => {}
        }
    }
    Ok(frames)
}

#[derive(Serialize)]
struct Report {
    completed: bool,
    kernel_neutral: bool,
    frames: Vec<Controls>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    steering_trace: Vec<Frame>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    cleanup: Vec<String>,
    passed: bool,
}

pub(super) fn run(steering: bool) -> Result<()> {
    if window::desktop_kind() != Some(DesktopKind::Kde)
        || std::env::var_os("BLOCKWORK_ISOLATED_VISUAL_BENCHMARK").is_none()
    {
        return Err("Run the authored controller check with scripts/visual-benchmark.sh".into());
    }
    let _config = macro_fixture::prepare()?;
    let existing = gamepads();
    native_gamepad::prepare()?;
    let path = wait_for_gamepad(&existing)?;
    let mut gamepad = Device::open(&path)?;
    gamepad.grab()?;
    gamepad.set_nonblocking(true)?;

    let child =
        ChildScene::start(Command::new(std::env::current_exe()?).arg("--controller-window"))?;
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
        return Err("KWin did not focus the authored controller fixture".into());
    }
    let detector = Fixture::new(Scenario::Nominal, Instant::now()).detector();
    let (vars, _) = macro_fixture::run_authored(
        detector,
        Arc::new(Mutex::new(EvdevBackend::default())),
        |address| document(address, steering),
    )?;
    let completed = vars.lock().unwrap().get(COMPLETED) == Some(&Evaluated::Number(1.0));
    // Read the queued key events before the kernel key-state query discards them.
    let trace = capture_frames(&mut gamepad, &mut Controls::default())?;
    let kernel_neutral = is_neutral(&gamepad)?;
    let neutral = Controls::default();
    let expected_pulses = [
        Controls {
            south: 1,
            ..neutral
        },
        neutral,
        Controls {
            left_trigger: 512,
            ..neutral
        },
        neutral,
        Controls {
            right_x: 16384,
            right_y: 8192,
            ..neutral
        },
        neutral,
    ];
    let expected_steering = [
        Controls {
            left_y: -16384,
            right_x: 16384,
            ..neutral
        },
        Controls {
            left_y: -16384,
            right_x: -16384,
            ..neutral
        },
        Controls {
            left_y: -16384,
            right_x: 8192,
            ..neutral
        },
        neutral,
    ];
    let mut frames = trace.iter().map(|frame| frame.controls).collect::<Vec<_>>();
    let mut cleanup = Vec::new();
    let matched = if steering {
        frames.dedup();
        cleanup.extend(
            blockwork_core::run_log::snapshot()
                .into_iter()
                .filter(|entry| entry.message.contains("acknowledged neutral"))
                .map(|entry| entry.message),
        );
        frames == expected_steering && cleanup.len() == 1
    } else {
        frames == expected_pulses
    };
    let report = Report {
        completed,
        kernel_neutral,
        frames,
        steering_trace: if steering { trace } else { Vec::new() },
        cleanup,
        passed: completed && kernel_neutral && matched,
    };
    println!("{}", serde_json::to_string_pretty(&report)?);
    if !report.passed {
        for entry in blockwork_core::run_log::snapshot() {
            eprintln!("{}: {}", entry.block_id, entry.message);
        }
        return Err("Authored controller kernel frames did not match expected effects".into());
    }
    Ok(())
}
