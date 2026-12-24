//! Authored route and guarded hazard response for the relay.

use super::TITLE;
use super::graphics::Sign;
use super::sustained::Schedule;
use blockwork_core::input::value::{Evaluated, Op, Value};
use blockwork_core::macros::{Instruction, InstructionKind as K, Macro, VariableDef};

pub(super) const OUTCOME: &str = "arrival verified";
pub(super) const BYPASS: &str = "bypass selected";
pub(super) const RESPONSE: &str = "response confirmed";
const PULSED: &str = "response attempted";
const OBSERVATION: &str = "observation";
const WAYPOINT: &str = "waypoint";
const LABEL: &str = "observed sign";
const DOCK_SEEN: &str = "dock acknowledged";
pub(super) const OBSERVED_LOG: &str = "Relay frame ";
pub(super) const OBSERVE_FAILURE_LOG: &str = "Relay observation unavailable ";
pub(super) const DOCK_LOG: &str = "Relay delivery ";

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
        body: instructions(body).into(),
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
        sticks: Default::default(),
    }
}

fn log_fields(prefix: &str, fields: Vec<Value>) -> K {
    let line = fields
        .into_iter()
        .reduce(|line, field| op(Op::Join, vec![line, Value::text("|"), field]))
        .expect("fixture logs at least one field");
    K::Log(op(Op::Join, vec![Value::text(prefix), line]))
}

pub(super) fn single_delivery(detector: &str) -> Macro {
    document(detector, None)
}

pub(super) fn sustained_delivery(detector: &str, schedule: Schedule) -> Macro {
    document(detector, Some(schedule))
}

pub(super) fn observe_sign(detector: Value, label: Value, confidence: Value, variable: &str) -> K {
    K::ObserveWindow {
        pattern: Value::text(TITLE),
        by: "Exact".into(),
        detector,
        label,
        confidence,
        timeout: number(225.0),
        max_age: number(225.0),
        max_detector_side: Some(number(256.0)),
        max_rate: None,
        variable: variable.into(),
        region: String::new(),
    }
}

fn document(detector: &str, schedule: Option<Schedule>) -> Macro {
    let sustained = schedule.is_some();
    let detections = field(var(OBSERVATION), "detections");
    let length = op(
        Op::from_name("StructuredListLength"),
        vec![detections.clone()],
    );
    let first = op(
        Op::from_name("StructuredListItem"),
        vec![number(1.0), detections],
    );
    let mut route = vec![observe_sign(
        Value::text(detector),
        Value::text(""),
        number(50.0),
        OBSERVATION,
    )];
    if sustained {
        let observation_field = |name| field(var(OBSERVATION), name);
        route.push(K::IfElse {
            condition: op(
                Op::Eq,
                vec![observation_field("status"), Value::text("ready")],
            ),
            then_body: instructions(vec![log_fields(
                OBSERVED_LOG,
                vec![
                    observation_field("source"),
                    observation_field("generation"),
                    observation_field("frameId"),
                    observation_field("frameAgeMs"),
                ],
            )])
            .into(),
            else_body: instructions(vec![
                log_fields(OBSERVE_FAILURE_LOG, vec![observation_field("status")]),
                K::ContinueLoop,
            ])
            .into(),
        });
    }
    route.push(K::IfElse {
        condition: op(Op::Gt, vec![length, number(0.0)]),
        then_body: instructions(vec![K::SetVariable(LABEL.into(), field(first, "label"))]).into(),
        else_body: instructions(vec![K::SetVariable(LABEL.into(), Value::text(""))]).into(),
    });
    let dock = if sustained {
        vec![
            steer(0.0, 0.0),
            when(
                eq(DOCK_SEEN, number(0.0)),
                vec![
                    K::ChangeVariable(OUTCOME.into(), number(1.0)),
                    log_fields(DOCK_LOG, vec![var(OUTCOME), var(BYPASS), var(RESPONSE)]),
                    set(DOCK_SEEN, 1.0),
                    set(PULSED, 0.0),
                    set(BYPASS, 0.0),
                    set(RESPONSE, 0.0),
                    set(WAYPOINT, 0.0),
                ],
            ),
            K::ContinueLoop,
        ]
    } else {
        vec![set(OUTCOME, 1.0), K::EscapeLoop]
    };
    route.push(when_sign(Sign::Docked, dock));
    if sustained {
        route.push(set(DOCK_SEEN, 0.0));
    }
    route.extend([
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
                            mode: Default::default(),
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
    ]);
    let mut doc = Macro::new(
        if sustained {
            "Relay multi-delivery shift"
        } else {
            "Relay platform delivery"
        }
        .into(),
        String::new(),
        instructions(vec![K::RunWithin {
            duration: number(schedule.map_or(8000.0, |run| run.limit().as_secs_f64() * 1000.0)),
            body: instructions(vec![K::Repeat {
                count: number(schedule.map_or(85.0, |run| run.limit().as_secs_f64() * 10.0)),
                body: instructions(route).into(),
            }])
            .into(),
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
    .chain(sustained.then_some(DOCK_SEEN))
    .map(|name| VariableDef {
        name: name.into(),
        value: Evaluated::Number(0.0),
    })
    .collect();
    doc
}
