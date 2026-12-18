//! Call fixtures: how a custom block call binds its inputs and returns,
//! pinned before any of it moves into blockstitch. Branch scope is pinned
//! in `custom_blocks.rs` (`custom_block_runs_the_callback_supplied_to_its_branch`,
//! `value_call_runs_its_supplied_branch`); Blockloom pins the same cases.

use super::*;
use crate::input::value::Op;

fn op(op: Op, args: Vec<Value>) -> Value {
    Value::Op {
        op,
        args,
        saved: Box::new(Value::number(0.0)),
    }
}

fn param(name: &str) -> Value {
    Value::Param { name: name.into() }
}

fn call(block_id: &str, args: Vec<Value>) -> Value {
    Value::Call {
        block_id: block_id.into(),
        args,
        branches: vec![],
        saved: Box::new(Value::number(0.0)),
    }
}

fn reporter(id: &str, inputs: &[&str], value: Value) -> (Strand, BlockDef) {
    let body = Strand {
        id: format!("{id}_body"),
        x: 0,
        y: 0,
        instructions: vec![
            Instruction::new(InstructionKind::BlockHeader(id.into())),
            Instruction::new(InstructionKind::Return(value)),
        ]
        .into(),
    };
    let pieces = inputs
        .iter()
        .enumerate()
        .map(|(i, name)| BlockPiece::Input {
            component: false,
            id: format!("p{i}"),
            name: (*name).into(),
            value_type: InputValueType::Any,
            default_value: None,
            multiline: false,
            ui: None,
        })
        .collect();
    let def = BlockDef {
        id: id.into(),
        pieces,
        shape: BlockShape::ReturnsValue,
        color: default_block_color(),
        icon: String::new(),
        identifier: String::new(),
        description: String::new(),
    };
    (body, def)
}

/// Runs `x0`, `x1`, ... = each of `values` against the fixture blocks, and
/// answers the variables plus the run log's errors.
fn run_calls(macro_id: &str, values: Vec<Value>) -> (Vec<Option<Evaluated>>, Vec<String>) {
    let fact = op(
        Op::Mul,
        vec![
            param("n"),
            call(
                "fact",
                vec![op(Op::Sub, vec![param("n"), Value::number(1.0)])],
            ),
        ],
    );
    let blocks = [
        reporter(
            "double",
            &["n"],
            op(Op::Mul, vec![param("n"), Value::number(2.0)]),
        ),
        reporter(
            "add2",
            &["n", "m"],
            op(Op::Add, vec![param("n"), param("m")]),
        ),
        reporter(
            "join3",
            &["a", "b", "c"],
            op(
                Op::Join,
                vec![op(Op::Join, vec![param("a"), param("b")]), param("c")],
            ),
        ),
        // fact(n): an If returning 1 goes in front of this below.
        reporter("fact", &["n"], fact),
    ];
    let mut strands = vec![Strand {
        id: "caller".into(),
        x: 0,
        y: 0,
        instructions: std::iter::once(Instruction::new(InstructionKind::WhenRan))
            .chain(values.into_iter().enumerate().map(|(i, value)| {
                Instruction::new(InstructionKind::SetVariable(format!("x{i}"), value))
            }))
            .collect(),
    }];
    let mut block_defs = Vec::new();
    for (mut body, def) in blocks {
        if def.id == "fact" {
            body.instructions.insert(
                1,
                Instruction::new(InstructionKind::If {
                    condition: op(Op::Lte, vec![param("n"), Value::number(1.0)]),
                    body: vec![Instruction::new(InstructionKind::Return(Value::number(
                        1.0,
                    )))]
                    .into(),
                }),
            );
        }
        strands.push(body);
        block_defs.push(def);
    }
    run_call_fixture(macro_id, strands, block_defs)
}

fn run_call_fixture(
    macro_id: &str,
    strands: Vec<Strand>,
    block_defs: Vec<BlockDef>,
) -> (Vec<Option<Evaluated>>, Vec<String>) {
    let _log = crate::run_log::TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    crate::input::value::register_blockwork_operators();
    let count = strands[0].instructions.len() - 1;
    let mac = Macro {
        id: macro_id.into(),
        name: "Calls".into(),
        description: "".into(),
        graph: MacroGraph {
            strands: strands.into_iter().map(std::sync::Arc::new).collect(),
            floating_values: vec![],
            comments: vec![],
            variables: vec![],
            block_defs,
            lists: vec![],
            dicts: vec![],
        },
        signals: Vec::new(),
        recording_target: None,
        speed_multiplier: 1.0,
        settings: crate::macros::MacroSettings::default(),
    };
    let vars = empty_vars();
    mac.run(noop_emulator(), None, 1.0, Arc::clone(&vars));
    let vars = vars.lock().unwrap();
    let values = (0..count)
        .map(|i| vars.get(&format!("x{i}")).cloned())
        .collect();
    let errors = crate::run_log::snapshot()
        .into_iter()
        .filter(|e| e.macro_id == macro_id && e.level == crate::run_log::Level::Error)
        .map(|e| e.message)
        .collect();
    (values, errors)
}

#[test]
fn nested_reporter_calls_resolve_inside_out() {
    let (values, errors) = run_calls(
        "calls-nested",
        vec![
            call("double", vec![call("double", vec![Value::number(3.0)])]),
            op(
                Op::Join,
                vec![
                    call("double", vec![Value::number(1.0)]),
                    call(
                        "add2",
                        vec![call("double", vec![Value::number(2.0)]), Value::number(1.0)],
                    ),
                ],
            ),
        ],
    );
    assert_eq!(
        values,
        [
            Some(Evaluated::Number(12.0)),
            Some(Evaluated::Text("25".into()))
        ]
    );
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn a_recursive_reporter_keeps_each_calls_own_input() {
    let (values, errors) = run_calls(
        "calls-recursion",
        vec![call("fact", vec![Value::number(5.0)])],
    );
    assert_eq!(values, [Some(Evaluated::Number(120.0))]);
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn missing_and_extra_arguments() {
    let (values, errors) = run_calls(
        "calls-missing",
        vec![
            call("add2", vec![Value::number(5.0)]),
            call("add2", vec![]),
            call(
                "add2",
                vec![Value::number(1.0), Value::number(2.0), Value::number(30.0)],
            ),
        ],
    );
    // A missing input reads as 0; an extra argument is dropped. Blockloom agrees.
    assert_eq!(
        values,
        [
            Some(Evaluated::Number(5.0)),
            Some(Evaluated::Number(0.0)),
            Some(Evaluated::Number(3.0))
        ]
    );
    assert!(errors.is_empty(), "{errors:?}");
}

#[test]
fn a_failed_middle_argument() {
    let (values, errors) = run_calls(
        "calls-middle",
        vec![
            call(
                "join3",
                vec![
                    Value::text("x"),
                    op(Op::Div, vec![Value::number(1.0), Value::number(0.0)]),
                    Value::text("z"),
                ],
            ),
            Value::text("after"),
        ],
    );
    // The whole block fails and the strand carries on. Blockloom differs: it
    // binds the failed argument as 0 and reports "x0z".
    assert_eq!(values, [None, Some(Evaluated::Text("after".into()))]);
    assert_eq!(errors, ["Set variable: division by zero"]);
}

#[test]
fn command_call_is_skipped_after_a_failed_middle_argument() {
    let join_inputs = op(
        Op::Join,
        vec![op(Op::Join, vec![param("a"), param("b")]), param("c")],
    );
    let (mut body, mut def) = reporter("join_into_variable", &["a", "b", "c"], join_inputs.clone());
    def.shape = BlockShape::Normal;
    body.instructions[1] = Instruction::new(InstructionKind::SetVariable("x0".into(), join_inputs));
    let caller = Strand {
        id: "caller".into(),
        x: 0,
        y: 0,
        instructions: vec![
            Instruction::new(InstructionKind::WhenRan),
            Instruction::new(InstructionKind::CallBlock {
                block_id: def.id.clone(),
                args: vec![
                    Value::text("x"),
                    op(Op::Div, vec![Value::number(1.0), Value::number(0.0)]),
                    Value::text("z"),
                ],
                branches: vec![],
            }),
            Instruction::new(InstructionKind::SetVariable(
                "x1".into(),
                Value::text("after"),
            )),
        ]
        .into(),
    };

    let (values, errors) = run_call_fixture("command-calls-middle", vec![caller, body], vec![def]);
    assert_eq!(values, [None, Some(Evaluated::Text("after".into()))]);
    assert_eq!(errors, ["Call to 'join_into_variable': division by zero"]);
}
