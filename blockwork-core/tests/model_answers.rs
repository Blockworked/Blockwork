//! A macro reads a model's named answers through Observe window, both on its
//! own and inside a guarded loop. No screen, GPU or input is used.

use blockwork_core::input::types::{Axis, Direction, MacroButton, MacroKey};
use blockwork_core::input::value::{Evaluated, Op, Value};
use blockwork_core::macros::{Instruction, InstructionKind, backend::InputBackend, runner};
use blockwork_core::screen::{self, FrameSource, Image, Shot};
use serde_json::json;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;

#[allow(dead_code)]
#[path = "../src/detect/answer_model/tests/fixture.rs"]
mod fixture;

/// A window whose bright spot sits in one of four columns.
struct Window(Arc<AtomicU32>);

impl FrameSource for Window {
    fn shot(&self) -> Result<Shot, String> {
        let column = self.0.load(Ordering::Acquire);
        let mut image = Image::new(16, 16);
        for y in 0..4 {
            for x in column * 4..column * 4 + 4 {
                let at = (y * 16 + x) as usize * 4;
                image.rgba[at..at + 4].fill(255);
            }
        }
        Ok(Shot {
            image,
            origin: (0.0, 0.0),
            scale: 1.0,
            captured: Instant::now(),
        })
    }

    fn focused(&self) -> Result<bool, String> {
        Ok(true)
    }
}

fn field(name: &str, record: Value) -> Value {
    Value::op(
        Op::from_name("RecordField"),
        vec![Value::text(name), record],
    )
}

fn var(name: &str) -> Value {
    Value::Var { name: name.into() }
}

fn set(name: &str, value: Value) -> InstructionKind {
    InstructionKind::SetVariable(name.into(), value)
}

fn blocks(kinds: Vec<InstructionKind>) -> Vec<Instruction> {
    kinds.into_iter().map(Instruction::new).collect()
}

#[test]
fn a_macro_reads_named_answers_alone_and_inside_a_time_limit() {
    // SAFETY: the only test here, before any other thread starts. It keeps
    // the model on the CPU.
    unsafe { std::env::set_var("CUDA_VISIBLE_DEVICES", "") };
    let dir = std::env::temp_dir().join(format!("bw-model-answers-{}", uuid::Uuid::new_v4()));
    std::fs::create_dir_all(&dir).unwrap();
    blockwork_core::config::set_config_dir_override(dir.clone());
    let path = dir.join("where.onnx");
    let model = fixture::finds_bright_spot().described(json!([{
        "name": "position", "kind": "heatmap", "tensor": "map", "unit": "m",
        "columns": [-15, -5, 5, 15], "rows": [115, 105, 95, 85],
    }]));
    std::fs::write(&path, model.bytes()).unwrap();
    // Loading can outlast one observation in a slow build.
    blockwork_core::detect::detector_for(&path.display().to_string()).unwrap();

    let column = Arc::new(AtomicU32::new(0));
    screen::set_frame_source(Some(Arc::new(Window(column.clone()))));
    let read = || {
        let position = || field("position", field("answers", var("seen")));
        vec![
            InstructionKind::ObserveWindow {
                max_rate: None,
                pattern: Value::text("test window"),
                by: "Title".into(),
                detector: Value::text(path.display().to_string()),
                label: Value::text(""),
                confidence: Value::number(50.0),
                timeout: Value::number(3000.0),
                max_age: Value::number(2000.0),
                max_detector_side: None,
                variable: "seen".into(),
                region: String::new(),
            },
            set("status", field("status", position())),
            set("x", field("x", position())),
            set("certainty", field("certainty", position())),
            set("taken", field("capturedAtMs", var("seen"))),
            set("age", field("frameAgeMs", var("seen"))),
        ]
    };
    let run = |body: Vec<Instruction>| {
        let vars = Arc::new(Mutex::new(Default::default()));
        runner::run_instructions(
            body.into(),
            Arc::new(Mutex::new(NoInput)),
            None,
            1.0,
            Arc::clone(&vars),
        );
        let vars = vars.lock().unwrap();
        assert_eq!(
            vars.get("status"),
            Some(&Evaluated::Text("ready".into())),
            "{:?} {:#?}",
            vars.get("seen"),
            blockwork_core::run_log::snapshot()
        );
        let number = |name: &str| vars[name].as_number().unwrap();
        assert!(number("certainty") > 0.99);
        assert!(number("taken") > 1.7e12);
        assert!((0.0..2000.0).contains(&number("age")));
        number("x")
    };

    assert_eq!(run(blocks(read())), -15.0);
    column.store(3, Ordering::Release);
    let guarded = InstructionKind::RunWithin {
        duration: Value::number(10_000.0),
        body: blocks([read(), read()].concat()).into(),
    };
    assert_eq!(run(blocks(vec![guarded])), 15.0);

    screen::set_frame_source(None);
    let _ = std::fs::remove_dir_all(dir);
}

/// Fails the test if the macro sends any input.
struct NoInput;

impl InputBackend for NoInput {
    fn key(&mut self, _: MacroKey, _: Direction) -> Result<(), String> {
        panic!("the macro pressed a key")
    }
    fn raw_keycode(&mut self, _: u16, _: Direction) -> Result<(), String> {
        panic!("the macro pressed a key")
    }
    fn button(&mut self, _: MacroButton, _: Direction) -> Result<(), String> {
        panic!("the macro clicked")
    }
    fn move_mouse_rel(&mut self, _: i32, _: i32) -> Result<(), String> {
        panic!("the macro moved the mouse")
    }
    fn move_mouse_abs(&mut self, _: i32, _: i32) -> Result<(), String> {
        panic!("the macro moved the mouse")
    }
    fn scroll(&mut self, _: i32, _: Axis) -> Result<(), String> {
        panic!("the macro scrolled")
    }
    fn text(&mut self, _: &str) -> Result<(), String> {
        panic!("the macro typed")
    }
    fn cursor_pos(&self) -> Option<(i32, i32)> {
        None
    }
}
