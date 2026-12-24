//! Image matching.

use super::*;

/// A frame in place of the desktop, with a chosen age and a red patch at
/// (20, 10) when `patch` is set.
struct ProbeFrame {
    age: std::time::Duration,
    patch: bool,
}

impl crate::screen::FrameSource for ProbeFrame {
    fn shot(&self) -> Result<crate::screen::Shot, String> {
        let mut image = crate::screen::Image::new(40, 30);
        if self.patch {
            for y in 10..14 {
                for x in 20..24 {
                    let i = ((y * image.width + x) * 4) as usize;
                    image.rgba[i..i + 4].copy_from_slice(&[255, 0, 0, 255]);
                }
            }
        }
        Ok(crate::screen::Shot {
            image,
            origin: (0.0, 0.0),
            scale: 1.0,
            captured: std::time::Instant::now() - self.age,
        })
    }
}

/// The red patch as a template, as a macro stores it.
fn patch_needle() -> String {
    use base64::Engine as _;
    let mut image = crate::screen::Image::new(4, 4);
    for pixel in image.rgba.chunks_mut(4) {
        pixel.copy_from_slice(&[255, 0, 0, 255]);
    }
    let png = image.to_png().unwrap();
    format!(
        "data:image/png;base64,{}",
        base64::engine::general_purpose::STANDARD.encode(png)
    )
}

fn wait_for_patch(block_id: &str) -> Instruction {
    let mut wait = Instruction::new(InstructionKind::WaitForImage {
        image: patch_needle(),
        tolerance: Some(Value::number(0.0)),
        appear: true,
        // Failing, not giving up quietly: the timeout is the thing under test.
        timeout: None,
        region: None,
        error_timeout: Some(Value::number(200.0)),
    });
    wait.id = block_id.to_string();
    wait
}

fn probe_run(instruction: Instruction) {
    run_instructions_with_lists(
        vec![instruction],
        noop_emulator(),
        None,
        1.0,
        Default::default(),
        Default::default(),
    );
}

fn probe_log(block_id: &str) -> Vec<String> {
    crate::run_log::snapshot()
        .into_iter()
        .filter(|e| e.block_id == block_id)
        .map(|e| e.message)
        .collect()
}

#[test]
fn a_stale_frame_is_refused_instead_of_matched() {
    // The frame still shows the image, but nothing has captured the screen
    // for long enough that a match would be a lie.
    crate::screen::set_frame_source(Some(std::sync::Arc::new(ProbeFrame {
        age: crate::screen::MAX_FRAME_AGE + std::time::Duration::from_secs(5),
        patch: true,
    })));
    probe_run(wait_for_patch("stale-probe"));
    crate::screen::set_frame_source(None);

    let log = probe_log("stale-probe");
    assert!(
        log.iter().any(|m| m.contains("old")),
        "the stale frame is reported: {log:?}"
    );
    assert!(
        !log.iter().any(|m| m.contains("didn't appear")),
        "and not as a plain timeout: {log:?}"
    );
}

#[test]
fn a_wait_times_out_when_the_frame_never_shows_the_image() {
    crate::screen::set_frame_source(Some(std::sync::Arc::new(ProbeFrame {
        age: std::time::Duration::ZERO,
        patch: false,
    })));
    probe_run(wait_for_patch("timeout-probe"));
    crate::screen::set_frame_source(None);

    let log = probe_log("timeout-probe");
    assert!(
        log.iter().any(|m| m.contains("didn't appear")),
        "a fresh frame without the image is a timeout: {log:?}"
    );
}

#[test]
fn detection_reporters_read_saved_text_items_and_survive_variable_reads() {
    use crate::input::value::{Op, register_blockwork_operators};
    use blockstitch_core::value::StructuredValue;
    use serde_json::json;

    register_blockwork_operators();
    let legacy = r#"{"x":120.0,"y":60.0,"w":32.0,"h":64.0,"label":"player","score":0.9,"id":7}"#;
    let other = r#"{"x":50,"y":70,"w":40,"h":15,"label":"door","score":0.5}"#;
    let list: crate::macros::ListDef = serde_json::from_value(json!({
        "name": "detections",
        "items": [{"kind": "Text", "value": legacy}, {"kind": "Text", "value": other}],
    }))
    .unwrap();
    let variables: VariableStore = Arc::new(Mutex::new(HashMap::new()));
    let lists: ListStore = Arc::new(Mutex::new(HashMap::from([(list.name, list.items)])));
    let detection = |field| {
        Value::op(
            Op::from_name("Detection"),
            vec![
                Value::text(field),
                Value::op(
                    Op::from_name("ListItem"),
                    vec![Value::number(1.0), Value::text("detections")],
                ),
            ],
        )
    };
    let records = Value::op(
        Op::from_name("DetectionRecords"),
        vec![Value::op(
            Op::from_name("ListAsJson"),
            vec![Value::text("detections")],
        )],
    );
    run_instructions_with_lists(
        vec![
            Instruction::new(InstructionKind::SetVariable(
                "record".into(),
                detection("record"),
            )),
            Instruction::new(InstructionKind::SetVariable(
                "copy".into(),
                Value::Var {
                    name: "record".into(),
                },
            )),
            Instruction::new(InstructionKind::SetVariable("records".into(), records)),
            Instruction::new(InstructionKind::SetVariable(
                "score".into(),
                detection("score"),
            )),
        ],
        noop_emulator(),
        None,
        1.0,
        variables.clone(),
        lists.clone(),
    );

    let variables = variables.lock().unwrap();
    let expected = json!({
        "label": "player",
        "confidence": 0.9,
        "bounds": {"x": 120.0, "y": 60.0, "width": 32.0, "height": 64.0},
        "source": {"coordinates": "screen"},
        "id": 7,
    });
    let record =
        Evaluated::Structured(serde_json::from_value::<StructuredValue>(expected.clone()).unwrap());
    assert_eq!(variables.get("record"), Some(&record));
    assert_eq!(variables.get("copy"), Some(&record));
    assert_eq!(variables.get("score"), Some(&Evaluated::Number(90.0)));
    assert_eq!(
        variables.get("records"),
        Some(&Evaluated::Structured(StructuredValue::List(vec![
            expected,
            json!({
                "label": "door",
                "confidence": 0.5,
                "bounds": {"x": 50.0, "y": 70.0, "width": 40.0, "height": 15.0},
                "source": {"coordinates": "screen"},
            }),
        ]))),
    );
    assert_eq!(
        lists.lock().unwrap()["detections"],
        vec![ListItem::Text(legacy.into()), ListItem::Text(other.into())]
    );
}

#[test]
fn image_matches_are_picked_by_number_or_by_nearness() {
    use crate::screen::ScreenMatch;
    // Reading order: two on the top row, one below; the middle one looks best.
    let matches = [
        ScreenMatch {
            x: 100.0,
            y: 50.0,
            diff: 4.0,
        },
        ScreenMatch {
            x: 400.0,
            y: 50.0,
            diff: 1.0,
        },
        ScreenMatch {
            x: 100.0,
            y: 300.0,
            diff: 1.0,
        },
    ];
    let x_of = |target| pick_match(&matches, target).unwrap().map(|m| (m.x, m.y));
    assert_eq!(
        x_of(MatchTarget::Best),
        Some((400.0, 50.0)),
        "ties go to reading order"
    );
    assert_eq!(x_of(MatchTarget::Nth(1.0)), Some((100.0, 50.0)));
    assert_eq!(x_of(MatchTarget::Nth(3.0)), Some((100.0, 300.0)));
    assert_eq!(
        x_of(MatchTarget::Nth(-1.0)),
        Some((100.0, 300.0)),
        "negative counts from the end"
    );
    assert_eq!(x_of(MatchTarget::Nth(-3.0)), Some((100.0, 50.0)));
    assert_eq!(x_of(MatchTarget::Nth(4.0)), None);
    assert_eq!(x_of(MatchTarget::Nth(-4.0)), None);
    assert!(pick_match(&matches, MatchTarget::Nth(0.0)).is_err());
    assert_eq!(x_of(MatchTarget::Near(120.0, 260.0)), Some((100.0, 300.0)));
    assert_eq!(x_of(MatchTarget::Near(390.0, 0.0)), Some((400.0, 50.0)));
    assert_eq!(pick_match(&[], MatchTarget::Near(0.0, 0.0)).unwrap(), None);
}

/// Every image pick against the real screen, for `$BW_LIVE_IMAGE` (a PNG
/// on screen more than once) near `$BW_LIVE_NEAR` (`x,y`); run by hand
/// with `--ignored`.
#[test]
#[ignore]
fn live_image_picks() {
    struct Moves(Arc<Mutex<Vec<(i32, i32)>>>);
    impl InputBackend for Moves {
        fn key(&mut self, _: MacroKey, _: Direction) -> Result<(), String> {
            Ok(())
        }
        fn raw_keycode(&mut self, _: u16, _: Direction) -> Result<(), String> {
            Ok(())
        }
        fn button(&mut self, _: MacroButton, _: Direction) -> Result<(), String> {
            Ok(())
        }
        fn move_mouse_rel(&mut self, _: i32, _: i32) -> Result<(), String> {
            Ok(())
        }
        fn move_mouse_abs(&mut self, x: i32, y: i32) -> Result<(), String> {
            self.0.lock().unwrap().push((x, y));
            Ok(())
        }
        fn scroll(&mut self, _: i32, _: Axis) -> Result<(), String> {
            Ok(())
        }
        fn text(&mut self, _: &str) -> Result<(), String> {
            Ok(())
        }
        fn cursor_pos(&self) -> Option<(i32, i32)> {
            None
        }
    }
    let image = std::env::var("BW_LIVE_IMAGE").expect("set BW_LIVE_IMAGE to a PNG");
    let near = std::env::var("BW_LIVE_NEAR").unwrap_or_else(|_| "0,0".into());
    let (nx, ny) = near
        .split_once(',')
        .map(|(x, y)| (x.parse().unwrap(), y.parse().unwrap()))
        .unwrap();
    let picks = [
        ("best", None, 1.0),
        ("match 1", Some(ImagePick::Nth), 1.0),
        ("match 2", Some(ImagePick::Nth), 2.0),
        ("match -1", Some(ImagePick::Nth), -1.0),
        ("nearest mouse", Some(ImagePick::NearMouse), 1.0),
        ("nearest point", Some(ImagePick::NearPoint), 1.0),
    ];
    for (name, mode, index) in picks {
        let pick = mode.map(|mode| ImageMatch {
            mode,
            index: Value::number(index),
            near_x: Value::number(nx),
            near_y: Value::number(ny),
        });
        let vars = empty_vars();
        let moves = Arc::new(Mutex::new(Vec::new()));
        let search = |kind| Instruction::new(kind);
        run_instructions(
            vec![
                search(InstructionKind::FindImage {
                    image: image.clone(),
                    tolerance: Some(Value::number(10.0)),
                    x_variable: "x".into(),
                    y_variable: "y".into(),
                    pick: pick.clone(),
                    region: None,
                    count_variable: Some("count".into()),
                }),
                search(InstructionKind::ClickImage {
                    image: image.clone(),
                    tolerance: Some(Value::number(10.0)),
                    button: MacroButton::Left,
                    pick,
                    region: None,
                }),
            ]
            .into(),
            Arc::new(Mutex::new(Moves(Arc::clone(&moves)))),
            None,
            1.0,
            Arc::clone(&vars),
        );
        let vars = vars.lock().unwrap();
        eprintln!(
            "{name}: x {:?} y {:?} count {:?}, click at {:?}",
            vars.get("x"),
            vars.get("y"),
            vars.get("count"),
            moves.lock().unwrap()
        );
    }
}

#[test]
fn image_blocks_without_an_image_fail_softly() {
    let vars = empty_vars();
    run_instructions(
        vec![
            Instruction::new(InstructionKind::FindImage {
                image: String::new(),
                tolerance: Some(Value::number(5.0)),
                x_variable: "x".into(),
                y_variable: "y".into(),
                pick: None,
                region: None,
                count_variable: None,
            }),
            set("after", Value::number(1.0)),
        ]
        .into(),
        noop_emulator(),
        None,
        1.0,
        Arc::clone(&vars),
    );
    let vars = vars.lock().unwrap();
    assert_eq!(vars.get("x"), None);
    assert_eq!(vars.get("after"), Some(&Evaluated::Number(1.0)));
}

#[test]
fn observation_failure_replaces_an_older_result_with_a_readable_status() {
    for (timeout, side) in [(0.0, None), (750.0, Some(-1.0)), (750.0, Some(7.5))] {
        let vars = empty_vars();
        run_instructions(
            vec![
                set("observation", Value::text("old result")),
                Instruction::new(InstructionKind::ObserveWindow {
                    pattern: Value::text("fixture"),
                    by: "Title".into(),
                    detector: Value::text("unused"),
                    label: Value::text("gate"),
                    confidence: Value::number(50.0),
                    timeout: Value::number(timeout),
                    max_age: Value::number(250.0),
                    max_detector_side: side.map(Value::number),
                    max_rate: None,
                    variable: "observation".into(),
                    region: String::new(),
                }),
                set(
                    "status",
                    Value::op(
                        Op::from_name("RecordField"),
                        vec![
                            Value::text("status"),
                            Value::Var {
                                name: "observation".into(),
                            },
                        ],
                    ),
                ),
            ]
            .into(),
            noop_emulator(),
            None,
            1.0,
            Arc::clone(&vars),
        );
        let vars = vars.lock().unwrap();
        assert_eq!(
            vars.get("status"),
            Some(&Evaluated::Text("providerError".into()))
        );
        let Some(Evaluated::Structured(blockstitch_core::value::StructuredValue::Record(record))) =
            vars.get("observation")
        else {
            panic!("expected a failure record");
        };
        let expected = if side.is_some() {
            "Detector image side"
        } else {
            "Observation times"
        };
        assert!(record["reason"].as_str().unwrap().starts_with(expected));
    }
}

/// Runs `looks` observations with `between` after each, against a window and a
/// local detector that take 30 ms each. Returns the time taken and last record.
fn timed_looks(
    looks: f64,
    max_rate: Option<f64>,
    between: Vec<Instruction>,
) -> (
    Duration,
    std::collections::BTreeMap<String, serde_json::Value>,
) {
    use std::io::{BufRead, BufReader, Read, Write};

    const STAGE: Duration = Duration::from_millis(30);
    struct SlowWindow;
    impl crate::screen::FrameSource for SlowWindow {
        fn shot(&self) -> Result<crate::screen::Shot, String> {
            std::thread::sleep(STAGE);
            Ok(crate::screen::Shot {
                image: crate::screen::Image::new(16, 16),
                origin: (0.0, 0.0),
                scale: 1.0,
                captured: Instant::now(),
            })
        }
    }
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    // Ends with the test process.
    std::thread::spawn(move || {
        for stream in listener.incoming() {
            let mut stream = BufReader::new(stream.unwrap());
            let mut length = 0;
            loop {
                let mut line = String::new();
                if stream.read_line(&mut line).unwrap_or(0) == 0 || line == "\r\n" {
                    break;
                }
                if let Some((key, value)) = line.split_once(':')
                    && key.eq_ignore_ascii_case("content-length")
                {
                    length = value.trim().parse().unwrap();
                }
            }
            let _ = stream.read_exact(&mut vec![0; length]);
            std::thread::sleep(STAGE);
            let _ = stream.get_mut().write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]",
            );
        }
    });
    let mut body = vec![Instruction::new(InstructionKind::ObserveWindow {
        pattern: Value::text("fixture"),
        by: "Title".into(),
        detector: Value::text(url),
        label: Value::text(""),
        confidence: Value::number(50.0),
        timeout: Value::number(2000.0),
        max_age: Value::number(1000.0),
        max_detector_side: None,
        max_rate: max_rate.map(Value::number),
        variable: "observation".into(),
        region: String::new(),
    })];
    body.extend(between);
    let vars = empty_vars();
    let previous = crate::screen::set_frame_source(Some(Arc::new(SlowWindow)));
    let started = Instant::now();
    run_instructions(
        vec![Instruction::new(InstructionKind::RunWithin {
            duration: Value::number(60_000.0),
            body: vec![Instruction::new(InstructionKind::Repeat {
                count: Value::number(looks),
                body: body.into(),
            })]
            .into(),
        })]
        .into(),
        noop_emulator(),
        None,
        1.0,
        Arc::clone(&vars),
    );
    let elapsed = started.elapsed();
    crate::screen::set_frame_source(previous);
    let Some(Evaluated::Structured(blockstitch_core::value::StructuredValue::Record(record))) =
        vars.lock().unwrap().remove("observation")
    else {
        panic!("expected an observation");
    };
    assert_eq!(record["status"], "ready", "{record:?}");
    (elapsed, record)
}

#[test]
fn a_macro_can_ask_to_look_faster_than_ten_times_a_second() {
    let logic = || vec![set("seen", Value::number(1.0))];
    let (normal, _) = timed_looks(12.0, None, logic());
    assert!(
        normal >= Duration::from_millis(1000),
        "an existing macro's loop sped up to {normal:?}"
    );
    // The best of a few runs: a busy computer only makes them slower.
    let (fast, record) = (0..5)
        .map(|_| timed_looks(24.0, Some(60.0), logic()))
        .min_by_key(|(elapsed, _)| *elapsed)
        .unwrap();
    println!(
        "12 looks took {normal:?} without a rate, 24 took {fast:?} with one: {}",
        serde_json::to_string(&record).unwrap()
    );
    assert!(fast < Duration::from_millis(1200), "24 looks took {fast:?}");
    let number = |key: &str| record[key].as_f64().unwrap();
    let parts = ["captureMs", "queueMs", "detectMs", "holdMs"];
    let sum: f64 = parts.into_iter().map(number).sum();
    assert!(number("captureMs") >= 30.0 && number("detectMs") >= 30.0);
    assert!(
        sum <= number("delayMs") + 0.1,
        "{sum} is more than {record:?}"
    );
    assert!(number("intervalMs") > 0.0 && number("skippedFrames") >= 0.0);
}

#[test]
fn a_wait_between_looks_still_gets_a_picture_taken_after_it() {
    let wait = vec![Instruction::new(InstructionKind::Wait(Value::number(1.0)))];
    let (elapsed, record) = timed_looks(10.0, Some(60.0), wait);
    // Capture and detector can't overlap when each picture has to be new.
    assert!(elapsed >= Duration::from_millis(600), "took {elapsed:?}");
    assert!(record["holdMs"].as_f64().unwrap() < 30.0);
}

#[test]
fn input_that_joins_steering_does_not_slow_the_looks() {
    use crate::input::gamepad::{GamepadButton, GamepadPulseMode};
    use crate::macros::runner::input::shares_steering;
    let tap = |mode| InstructionKind::GamepadButtonPulse {
        button: GamepadButton::North,
        duration: Value::number(50.0),
        guard_observation: false,
        mode,
        release: false,
    };
    let hold = InstructionKind::GamepadTrigger {
        left: true,
        amount: Value::number(1.0),
    };
    assert!(shares_steering(&tap(GamepadPulseMode::Together), true));
    assert!(shares_steering(&tap(GamepadPulseMode::Urgent), true));
    // A pulse on its own waits, and a hold outside Run within has no session.
    assert!(!shares_steering(&tap(GamepadPulseMode::Alone), true));
    assert!(shares_steering(&hold, true) && !shares_steering(&hold, false));
}

#[test]
fn a_rate_out_of_range_names_the_fix() {
    use crate::macros::BlockKind;
    let mut block = Instruction::new(InstructionKind::Wait(Value::number(1.0)));
    assert!(!block.kind.is_header() && !keeps_pictures(&block.kind));
    block.kind = InstructionKind::ObserveWindow {
        pattern: Value::text("fixture"),
        by: "Title".into(),
        detector: Value::text("unused"),
        label: Value::text(""),
        confidence: Value::number(50.0),
        timeout: Value::number(100.0),
        max_age: Value::number(100.0),
        max_detector_side: None,
        max_rate: Some(Value::number(500.0)),
        variable: "observation".into(),
        region: String::new(),
    };
    assert!(keeps_pictures(&block.kind));
    let vars = empty_vars();
    run_instructions(
        vec![block].into(),
        noop_emulator(),
        None,
        1.0,
        Arc::clone(&vars),
    );
    let vars = vars.lock().unwrap();
    let Some(Evaluated::Structured(blockstitch_core::value::StructuredValue::Record(record))) =
        vars.get("observation")
    else {
        panic!("expected a failure record");
    };
    assert_eq!(
        record["reason"],
        "500 looks a second is out of range: use 10 to 120"
    );
}
