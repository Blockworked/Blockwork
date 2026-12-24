//! Score an authored visual cue against render and kernel timestamps.

use super::authored_controller::{Controls, Frame, capture_frames};
use super::{
    ChildScene, DesktopKind, Device, EvdevBackend, Fixture, MatchBy, Result, STARTUP, Scenario,
    TICK, WINDOW_TITLE, gamepads, is_neutral, macro_fixture, native_gamepad, wait_for_gamepad,
    window,
};
use blockwork_core::input::{
    gamepad::GamepadButton,
    value::{Evaluated, Op, Value},
};
use blockwork_core::macros::{Instruction, InstructionKind as K, Macro, VariableDef};
use serde::Serialize;
use std::io::Write;
use std::process::Command;
use std::sync::{Arc, Mutex};
use std::time::{Instant, SystemTime, UNIX_EPOCH};

const OBSERVATION: &str = "observation";
const QUALIFIED: &str = "cue qualified";
const COMPLETED: &str = "completed";

#[derive(Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Case {
    Response,
    Late,
    Cancelled,
}

fn document(detector: &str, case: Case) -> Macro {
    let observe = |max_age| K::ObserveWindow {
        pattern: Value::text(WINDOW_TITLE),
        by: "Exact".into(),
        detector: Value::text(detector),
        label: Value::text(""),
        confidence: Value::number(50.0),
        timeout: Value::number(220.0),
        max_age: Value::number(max_age),
        max_detector_side: Some(Value::number(80.0)),
        max_rate: None,
        variable: OBSERVATION.into(),
        region: String::new(),
    };
    let steer = |right| K::GamepadSteer {
        left_x: Value::number(0.0),
        left_y: Value::number(0.5),
        right_x: Value::number(right),
        right_y: Value::number(0.0),
        sticks: Default::default(),
    };
    let var = |name: &str| Value::Var { name: name.into() };
    let field =
        |name, value| Value::op(Op::from_name("RecordField"), vec![Value::text(name), value]);
    let detections = field("detections", var(OBSERVATION));
    let count = Value::op(
        Op::from_name("StructuredListLength"),
        vec![detections.clone()],
    );
    let item = |index| {
        Value::op(
            Op::from_name("StructuredListItem"),
            vec![Value::number(index), detections.clone()],
        )
    };
    let eq = |left, right| Value::op(Op::Eq, vec![left, right]);
    let list = |kinds: Vec<_>| kinds.into_iter().map(Instruction::new).collect();
    let when = |condition, body| K::If {
        condition,
        body: list(body),
    };
    let set = |name: &str| K::SetVariable(name.into(), Value::number(1.0));
    let mut response = vec![set(QUALIFIED)];
    if case == Case::Late {
        response.push(K::Wait(Value::number(110.0)));
    }
    response.extend([
        K::GamepadButtonPulse {
            button: GamepadButton::South,
            duration: Value::number(90.0),
            guard_observation: true,
            mode: Default::default(),
            release: false,
        },
        K::EscapeLoop,
    ]);
    let body = list(vec![
        observe(240.0),
        steer(0.5),
        K::Repeat {
            count: Value::number(4.0),
            body: list(vec![
                observe(if case == Case::Late { 85.0 } else { 230.0 }),
                when(
                    eq(count, Value::number(2.0)),
                    vec![when(
                        eq(field("label", item(2.0)), Value::text("cue")),
                        response,
                    )],
                ),
            ]),
        },
        observe(230.0),
        when(
            eq(field("label", item(1.0)), Value::text("gate")),
            vec![steer(-0.5), K::Wait(Value::number(35.0)), set(COMPLETED)],
        ),
    ]);
    let mut doc = Macro::new(
        "Authored timed cue".into(),
        String::new(),
        list(vec![K::RunWithin {
            duration: Value::number(1600.0),
            body,
        }])
        .into(),
    );
    doc.variables = [OBSERVATION, QUALIFIED, COMPLETED]
        .into_iter()
        .map(|name| VariableDef {
            name: name.into(),
            value: Evaluated::Number(0.0),
        })
        .collect();
    doc
}

#[derive(Serialize)]
struct Report {
    case: Case,
    cue_render_us: u128,
    cancel_us: Option<u128>,
    qualified: bool,
    completed: bool,
    kernel_neutral: bool,
    trace: Vec<Frame>,
    log: Vec<String>,
    passed: bool,
}

pub(super) fn run() -> Result<()> {
    if window::desktop_kind() != Some(DesktopKind::Kde)
        || std::env::var_os("BLOCKWORK_ISOLATED_VISUAL_BENCHMARK").is_none()
    {
        return Err("Run the authored cue check with scripts/visual-benchmark.sh".into());
    }
    let _config = macro_fixture::prepare()?;
    let existing = gamepads();
    native_gamepad::prepare()?;
    let path = wait_for_gamepad(&existing)?;
    let mut pad = Device::open(path)?;
    pad.grab()?;
    pad.set_nonblocking(true)?;

    let reports = [Case::Response, Case::Late, Case::Cancelled]
        .into_iter()
        .map(|case| exercise(case, &mut pad))
        .collect::<Result<Vec<_>>>()?;
    println!("{}", serde_json::to_string_pretty(&reports)?);
    if reports.iter().all(|report| report.passed) {
        Ok(())
    } else {
        Err("Authored timed cue acceptance failed".into())
    }
}

fn exercise(case: Case, pad: &mut Device) -> Result<Report> {
    blockwork_core::run_log::clear();
    let mut child = ChildScene::start(Command::new(std::env::current_exe()?).arg("--cue-window"))?;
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
        return Err("KWin did not focus the timed cue window".into());
    }

    let stop = Arc::new(Mutex::new(true));
    let mut current = Controls::default();
    let mut trace = Vec::new();
    let mut cue_render_us = 0;
    let mut cancel_us = None;
    let vars = std::thread::scope(|scope| -> Result<_> {
        let run_stop = stop.clone();
        let worker = scope.spawn(move || {
            macro_fixture::run_authored_with_stop(
                Fixture::new(Scenario::Nominal, Instant::now()).detector(),
                Arc::new(Mutex::new(EvdevBackend::default())),
                |detector| document(detector, case),
                Some(run_stop),
            )
            .map(|(vars, _)| vars)
            .map_err(|error| error.to_string())
        });
        while !worker.is_finished() {
            for frame in capture_frames(pad, &mut current)? {
                if cue_render_us == 0 && frame.controls.left_y == -16384 {
                    child.input.write_all(b"show cue\n")?;
                    cue_render_us = child.output.recv_timeout(STARTUP)?.parse()?;
                }
                if case == Case::Cancelled && cancel_us.is_none() && frame.controls.south == 1 {
                    cancel_us = Some(SystemTime::now().duration_since(UNIX_EPOCH)?.as_micros());
                    *stop.lock().unwrap() = false;
                }
                trace.push(frame);
            }
            std::thread::sleep(TICK);
        }
        trace.extend(capture_frames(pad, &mut current)?);
        Ok(worker.join().map_err(|_| "Timed cue runner panicked")??)
    })?;
    trace.dedup_by_key(|frame| frame.controls);
    let kernel_neutral = is_neutral(pad)?;
    let vars = vars.lock().unwrap();
    let qualified = vars.get(QUALIFIED) == Some(&Evaluated::Number(1.0));
    let completed = vars.get(COMPLETED) == Some(&Evaluated::Number(1.0));
    let log = blockwork_core::run_log::snapshot()
        .into_iter()
        .map(|entry| entry.message)
        .collect::<Vec<_>>();
    let passed = qualified
        && kernel_neutral
        && score(case, cue_render_us, cancel_us, completed, &trace, &log);
    Ok(Report {
        case,
        cue_render_us,
        cancel_us,
        qualified,
        completed,
        kernel_neutral,
        trace,
        log,
        passed,
    })
}

fn score(
    case: Case,
    cue_us: u128,
    cancel_us: Option<u128>,
    completed: bool,
    trace: &[Frame],
    log: &[String],
) -> bool {
    let neutral = Controls::default();
    let steering = Controls {
        left_y: -16384,
        right_x: 16384,
        ..neutral
    };
    let resumed = Controls {
        right_x: -16384,
        ..steering
    };
    let pulse = Controls {
        south: 1,
        ..neutral
    };
    let delay = |later: u128, earlier: u128, max: u128| {
        later
            .checked_sub(earlier)
            .is_some_and(|elapsed| elapsed <= max)
    };
    let expected: &[Controls] = match case {
        Case::Response => &[steering, pulse, neutral, resumed, neutral],
        Case::Late => &[steering, neutral],
        Case::Cancelled => &[steering, pulse, neutral],
    };
    if !trace
        .iter()
        .map(|frame| frame.controls)
        .eq(expected.iter().copied())
        || cue_us <= trace[0].timestamp_us
        || !log
            .iter()
            .any(|entry| entry.contains("acknowledged neutral"))
    {
        return false;
    }
    if case == Case::Late {
        return !completed
            && log
                .iter()
                .any(|entry| entry.contains("observation expired"));
    }
    let pressed = trace[1].timestamp_us;
    let released = trace[2].timestamp_us;
    delay(pressed, cue_us, 150_000)
        && delay(released, pressed, 115_000)
        && match case {
            Case::Response => {
                completed && released - pressed >= 50_000 && trace[3].timestamp_us > released
            }
            Case::Cancelled => {
                !completed
                    && cancel_us.is_some_and(|cancelled| delay(released, cancelled, 65_000))
                    && log
                        .iter()
                        .any(|entry| entry.contains("steering was cancelled"))
            }
            Case::Late => unreachable!(),
        }
}
