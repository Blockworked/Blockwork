//! Author the pixel fixture route as a serialized Blockwork macro.

use blockwork_core::input::gamepad::GamepadStick;
use blockwork_core::input::value::{Evaluated, Op, Value};
use blockwork_core::macros::{Instruction, InstructionKind as K, Macro, StopScope, VariableDef};

pub(super) const WINDOW_TITLE: &str = "reactive-route-fixture";

fn var(name: &str) -> Value {
    Value::Var { name: name.into() }
}

fn op(operator: Op, left: Value, right: Value) -> Value {
    Value::op(operator, vec![left, right])
}

fn field(name: &str, record: Value) -> Value {
    op(Op::from_name("RecordField"), Value::text(name), record)
}

fn item(index: f64) -> Value {
    op(
        Op::from_name("StructuredListItem"),
        Value::number(index),
        var("detections"),
    )
}

fn set(name: &str, value: Value) -> K {
    K::SetVariable(name.into(), value)
}

fn number(name: &str, value: f64) -> K {
    set(name, Value::number(value))
}

fn equals(name: &str, value: f64) -> Value {
    op(Op::Eq, var(name), Value::number(value))
}

fn abs(value: Value) -> Value {
    op(Op::Math, Value::text("Abs"), value)
}

fn instructions(kinds: Vec<K>) -> Vec<Instruction> {
    kinds.into_iter().map(Instruction::new).collect()
}

fn when(condition: Value, body: Vec<K>) -> K {
    K::If {
        condition,
        body: instructions(body).into(),
    }
}

fn either(condition: Value, yes: Vec<K>, no: Vec<K>) -> K {
    K::IfElse {
        condition,
        then_body: instructions(yes).into(),
        else_body: instructions(no).into(),
    }
}

fn terminal(status: &str) -> Vec<K> {
    vec![
        set("outcome", Value::text(status)),
        K::Stop {
            scope: StopScope::ThisStrand,
        },
    ]
}

fn pulse(stick: GamepadStick, x: Value, y: Value) -> K {
    K::GamepadStickPulse {
        stick,
        x,
        y,
        duration: Value::number(60.0),
        guard_observation: true,
        mode: Default::default(),
    }
}

fn center(bounds: &str) -> Value {
    op(
        Op::Add,
        field("x", var(bounds)),
        op(Op::Mul, field("width", var(bounds)), Value::number(0.5)),
    )
}

pub(super) fn graph(detector: &str, deadline_ms: f64) -> Macro {
    let mut miss = vec![
        number("verified", 0.0),
        number("acquired", 0.0),
        number("pending motion", 0.0),
        K::ChangeVariable("lost frames".into(), Value::number(1.0)),
        K::ChangeVariable("missing observations".into(), Value::number(1.0)),
        when(
            op(Op::Gt, var("forward pulses"), Value::number(0.0)),
            vec![number("recovered", 1.0)],
        ),
        when(
            op(Op::Gte, var("lost frames"), Value::number(4.0)),
            terminal("lost"),
        ),
    ];
    miss.push(K::ContinueLoop);

    let camera = vec![
        number("verified", 0.0),
        when(
            op(Op::Gt, var("forward pulses"), Value::number(0.0)),
            vec![number("recovered", 1.0)],
        ),
        set("previous heading", var("heading")),
        number("pending motion", 1.0),
        either(
            op(Op::Gt, var("heading"), Value::number(0.0)),
            vec![pulse(
                GamepadStick::Right,
                Value::number(12000.0 / 32767.0),
                Value::number(0.0),
            )],
            vec![pulse(
                GamepadStick::Right,
                Value::number(-12000.0 / 32767.0),
                Value::number(0.0),
            )],
        ),
        K::ContinueLoop,
    ];
    let forward = vec![
        number("verified", 0.0),
        number("unconfirmed frames", 0.0),
        set("previous height", var("gate height")),
        number("pending motion", 2.0),
        K::ChangeVariable("forward pulses".into(), Value::number(1.0)),
        either(
            op(Op::Lt, var("gate height"), Value::number(0.40)),
            vec![pulse(
                GamepadStick::Left,
                Value::number(0.0),
                Value::number(15500.0 / 32767.0),
            )],
            vec![pulse(
                GamepadStick::Left,
                Value::number(0.0),
                Value::number(11500.0 / 32767.0),
            )],
        ),
        K::ContinueLoop,
    ];

    let body = vec![
        K::ObserveWindow {
            pattern: Value::text(WINDOW_TITLE),
            by: "Exact".into(),
            detector: Value::text(detector),
            label: Value::text(""),
            confidence: Value::number(70.0),
            timeout: Value::number(220.0),
            max_age: Value::number(85.0),
            max_detector_side: Some(Value::number(80.0)),
            max_rate: None,
            variable: "observation".into(),
            region: String::new(),
        },
        set("status", field("status", var("observation"))),
        when(
            op(Op::Eq, var("status"), Value::text("deadline")),
            terminal("timeout"),
        ),
        when(
            op(Op::Neq, var("status"), Value::text("ready")),
            terminal("invalid_source"),
        ),
        set("detector input", field("detectorImage", var("observation"))),
        set("detector width", field("width", var("detector input"))),
        set("detector height", field("height", var("detector input"))),
        set("detections", field("detections", var("observation"))),
        set(
            "count",
            Value::op(
                Op::from_name("StructuredListLength"),
                vec![var("detections")],
            ),
        ),
        when(equals("count", 0.0), miss.clone()),
        set("gate", item(1.0)),
        when(
            op(Op::Neq, field("label", var("gate")), Value::text("gate")),
            miss,
        ),
        number("lost frames", 0.0),
        set("gate bounds", field("normalizedBounds", var("gate"))),
        set(
            "heading",
            op(Op::Sub, center("gate bounds"), Value::number(0.5)),
        ),
        set("gate height", field("height", var("gate bounds"))),
        when(
            equals("acquired", 0.0),
            vec![number("acquired", 1.0), K::ContinueLoop],
        ),
        // Motion must change the next fresh frame in the expected direction.
        when(
            equals("pending motion", 1.0),
            vec![when(
                op(
                    Op::Gte,
                    abs(var("heading")),
                    op(Op::Sub, abs(var("previous heading")), Value::number(0.025)),
                ),
                terminal("no_progress"),
            )],
        ),
        when(
            equals("pending motion", 2.0),
            vec![when(
                op(
                    Op::Lt,
                    var("gate height"),
                    op(Op::Add, var("previous height"), Value::number(0.02)),
                ),
                terminal("no_progress"),
            )],
        ),
        number("pending motion", 0.0),
        when(op(Op::Gt, abs(var("heading")), Value::number(0.07)), camera),
        when(op(Op::Lt, var("gate height"), Value::number(0.54)), forward),
        // A large gate must be corroborated by a clear path in three fresh frames.
        number("clear path", 0.0),
        when(
            op(Op::Gt, var("count"), Value::number(1.0)),
            vec![
                set("path", item(2.0)),
                when(
                    op(Op::Eq, field("label", var("path")), Value::text("path")),
                    vec![
                        set("path bounds", field("normalizedBounds", var("path"))),
                        when(
                            op(
                                Op::And,
                                op(
                                    Op::Lte,
                                    abs(op(Op::Sub, center("path bounds"), Value::number(0.5))),
                                    Value::number(0.07),
                                ),
                                op(Op::Gt, field("y", var("path bounds")), Value::number(0.75)),
                            ),
                            vec![number("clear path", 1.0)],
                        ),
                    ],
                ),
            ],
        ),
        when(
            equals("clear path", 0.0),
            vec![
                number("verified", 0.0),
                K::ChangeVariable("unconfirmed frames".into(), Value::number(1.0)),
                when(
                    op(Op::Gte, var("unconfirmed frames"), Value::number(3.0)),
                    terminal("unconfirmed_arrival"),
                ),
                K::ContinueLoop,
            ],
        ),
        number("unconfirmed frames", 0.0),
        K::ChangeVariable("verified".into(), Value::number(1.0)),
        when(
            equals("verified", 3.0),
            vec![either(
                equals("recovered", 1.0),
                terminal("recovered"),
                terminal("arrived"),
            )],
        ),
    ];
    let counters = [
        "acquired",
        "pending motion",
        "lost frames",
        "missing observations",
        "recovered",
        "forward pulses",
        "verified",
        "unconfirmed frames",
    ];
    let mut route = vec![set("outcome", Value::text("running"))];
    route.extend(counters.into_iter().map(|name| number(name, 0.0)));
    route.push(K::Repeat {
        count: Value::number(36.0),
        body: instructions(body).into(),
    });
    route.extend(terminal("timeout"));
    let mut document = Macro::new(
        "Reactive pixel route fixture".into(),
        "Follow a fixture gate using fresh observations and controller pulses.".into(),
        instructions(vec![K::TryCatch {
            body: instructions(vec![K::RunWithin {
                duration: Value::number(deadline_ms),
                body: instructions(route).into(),
            }])
            .into(),
            catch_body: instructions(vec![
                set("route error", Value::op(Op::from_name("LastError"), vec![])),
                either(
                    op(
                        Op::Eq,
                        var("route error"),
                        Value::text("Run within: deadline exceeded"),
                    ),
                    terminal("scope_deadline"),
                    vec![either(
                        op(
                            Op::Eq,
                            var("route error"),
                            Value::text("Controller pulse: Observed window lost focus"),
                        ),
                        terminal("focus_lost"),
                        terminal("unsafe_input"),
                    )],
                ),
            ])
            .into(),
        }]),
    );
    document.variables = counters
        .into_iter()
        .chain([
            "outcome",
            "observation",
            "status",
            "detections",
            "detector input",
            "detector width",
            "detector height",
            "count",
            "gate",
            "gate bounds",
            "heading",
            "gate height",
            "previous heading",
            "previous height",
            "clear path",
            "path",
            "path bounds",
            "route error",
        ])
        .map(|name| VariableDef {
            name: name.into(),
            value: Evaluated::Number(0.0),
        })
        .collect();
    document
}
