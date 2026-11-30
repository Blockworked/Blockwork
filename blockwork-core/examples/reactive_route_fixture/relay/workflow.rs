//! Authored route and guarded hazard response for the relay.

use super::TITLE;
use super::graphics::Sign;
use blockwork_core::input::value::{Evaluated, Op, Value};
use blockwork_core::macros::{Instruction, InstructionKind as K, Macro, VariableDef};

pub(super) const OUTCOME: &str = "arrival verified";
pub(super) const BYPASS: &str = "bypass selected";
pub(super) const RESPONSE: &str = "response confirmed";
const PULSED: &str = "response attempted";
const OBSERVATION: &str = "observation";
const WAYPOINT: &str = "waypoint";
const LABEL: &str = "observed sign";

fn instructions(kinds: Vec<K>) -> Vec<Instruction> {
    kinds.into_iter().map(Instruction::new).collect()
}

fn number(value: f64) -> Value {
    Value::number(value)
}

fn var(name: &str) -> Value {
    Value::Var { name: name.into() }
}

fn op(operator: Op, args: Vec<Value>) -> Value {
    Value::op(operator, args)
}

fn field(record: Value, name: &str) -> Value {
    op(
        Op::from_name("RecordField"),
        vec![Value::text(name), record],
    )
}

fn eq(name: &str, value: Value) -> Value {
    op(Op::Eq, vec![var(name), value])
}

fn set(name: &str, value: f64) -> K {
    K::SetVariable(name.into(), number(value))
}

fn when(condition: Value, body: Vec<K>) -> K {
    K::If {
        condition,
        body: instructions(body),
    }
}

fn when_sign(sign: Sign, body: Vec<K>) -> K {
    when(eq(LABEL, Value::text(sign.label())), body)
}

fn steer(travel: f64, lift: f64) -> K {
    K::GamepadSteer {
        left_x: number(0.0),
        left_y: number(0.0),
        right_x: number(lift),
        right_y: number(travel),
    }
}

pub(super) fn document(detector: &str) -> Macro {
    let detections = field(var(OBSERVATION), "detections");
    let length = op(
        Op::from_name("StructuredListLength"),
        vec![detections.clone()],
    );
    let first = op(
        Op::from_name("StructuredListItem"),
        vec![number(1.0), detections],
    );
    let route = vec![
        K::ObserveWindow {
            pattern: Value::text(TITLE),
            by: "Exact".into(),
            detector: Value::text(detector),
            label: Value::text(""),
            confidence: number(50.0),
            timeout: number(225.0),
            max_age: number(225.0),
            max_detector_side: Some(number(256.0)),
            variable: OBSERVATION.into(),
            region: String::new(),
        },
        K::IfElse {
            condition: op(Op::Gt, vec![length, number(0.0)]),
            then_body: instructions(vec![K::SetVariable(LABEL.into(), field(first, "label"))]),
            else_body: instructions(vec![K::SetVariable(LABEL.into(), Value::text(""))]),
        },
        when_sign(Sign::Docked, vec![set(OUTCOME, 1.0), K::EscapeLoop]),
        when_sign(
            Sign::Iris,
            vec![
                when(
                    eq(PULSED, number(0.0)),
                    vec![
                        K::GamepadTriggerPulse {
                            left: true,
                            amount: number(0.75),
                            duration: number(90.0),
                            guard_observation: true,
                        },
                        set(PULSED, 1.0),
                    ],
                ),
                K::ContinueLoop,
            ],
        ),
        when_sign(Sign::Shield, vec![set(RESPONSE, 1.0)]),
        when(
            eq(PULSED, number(1.0)),
            vec![when(eq(RESPONSE, number(0.0)), vec![K::ContinueLoop])],
        ),
        when(eq(LABEL, Value::text("")), vec![K::ContinueLoop]),
        when_sign(Sign::Barrier, vec![set(BYPASS, 1.0)]),
        when_sign(
            Sign::Junction,
            vec![when(
                eq(BYPASS, number(1.0)),
                vec![when(eq(WAYPOINT, number(0.0)), vec![set(WAYPOINT, 1.0)])],
            )],
        ),
        when_sign(
            Sign::Raised,
            vec![when(eq(WAYPOINT, number(1.0)), vec![set(WAYPOINT, 2.0)])],
        ),
        when_sign(
            Sign::FarEnd,
            vec![when(eq(WAYPOINT, number(2.0)), vec![set(WAYPOINT, 3.0)])],
        ),
        when(eq(WAYPOINT, number(0.0)), vec![steer(0.65, 0.0)]),
        when(eq(WAYPOINT, number(1.0)), vec![steer(0.0, 0.55)]),
        when(eq(WAYPOINT, number(2.0)), vec![steer(0.65, 0.0)]),
        when(eq(WAYPOINT, number(3.0)), vec![steer(0.0, -0.55)]),
    ];
    let mut doc = Macro::new(
        "Relay platform delivery".into(),
        String::new(),
        instructions(vec![K::RunWithin {
            duration: number(8000.0),
            body: instructions(vec![K::Repeat {
                count: number(85.0),
                body: instructions(route),
            }]),
        }]),
    );
    doc.variables = [
        OUTCOME,
        BYPASS,
        RESPONSE,
        OBSERVATION,
        PULSED,
        WAYPOINT,
        LABEL,
    ]
    .into_iter()
    .map(|name| VariableDef {
        name: name.into(),
        value: Evaluated::Number(0.0),
    })
    .collect();
    doc
}
