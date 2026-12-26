//! Errors: try, retry, limits and the run log.

use super::*;

fn run_within(ms: f64, body: Vec<Instruction>) -> Instruction {
    Instruction::new(InstructionKind::RunWithin {
        duration: Value::number(ms),
        body: body.into(),
    })
}

#[test]
fn a_nested_scope_cannot_extend_its_parent_or_catch_the_expired_scope() {
    let vars = empty_vars();
    let started = Instant::now();
    run_instructions(
        vec![Instruction::new(InstructionKind::TryCatch {
            body: vec![run_within(
                80.0,
                vec![
                    Instruction::new(InstructionKind::TryCatch {
                        body: vec![run_within(
                            5000.0,
                            vec![
                                Instruction::new(InstructionKind::Wait(Value::number(2000.0))),
                                set("late", Value::number(1.0)),
                            ],
                        )]
                        .into(),
                        catch_body: vec![set("caught inside", Value::number(1.0))].into(),
                    }),
                    set("also late", Value::number(1.0)),
                ],
            )]
            .into(),
            catch_body: vec![set("caught outside", Value::number(1.0))].into(),
        })]
        .into(),
        noop_emulator(),
        None,
        2.0,
        vars.clone(),
    );
    assert!(started.elapsed() < Duration::from_millis(350));
    let vars = vars.lock().unwrap();
    assert_eq!(vars.get("caught outside"), Some(&Evaluated::Number(1.0)));
    assert!(!vars.contains_key("caught inside"));
    assert!(!vars.contains_key("late"));
    assert!(!vars.contains_key("also late"));
}

#[test]
fn a_parent_with_time_remaining_can_handle_a_shorter_child_timeout() {
    let vars = empty_vars();
    run_instructions(
        vec![run_within(
            700.0,
            vec![
                Instruction::new(InstructionKind::TryCatch {
                    body: vec![run_within(
                        35.0,
                        vec![Instruction::new(InstructionKind::Forever {
                            body: vec![].into(),
                        })],
                    )]
                    .into(),
                    catch_body: vec![set("caught inside parent", Value::number(1.0))].into(),
                }),
                set("parent resumed", Value::number(1.0)),
            ],
        )]
        .into(),
        noop_emulator(),
        None,
        1.0,
        vars.clone(),
    );
    let vars = vars.lock().unwrap();
    assert_eq!(
        vars.get("caught inside parent"),
        Some(&Evaluated::Number(1.0))
    );
    assert_eq!(vars.get("parent resumed"), Some(&Evaluated::Number(1.0)));
}

#[test]
fn cancelling_a_timed_scope_ends_the_strand_without_running_a_timeout_handler() {
    let vars = empty_vars();
    let running = Arc::new(Mutex::new(true));
    let flag = running.clone();
    let stopper = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(20));
        *flag.lock().unwrap() = false;
    });
    let started = Instant::now();
    run_instructions(
        vec![
            Instruction::new(InstructionKind::TryCatch {
                body: vec![run_within(
                    1000.0,
                    vec![Instruction::new(InstructionKind::Wait(Value::number(
                        5000.0,
                    )))],
                )]
                .into(),
                catch_body: vec![set("caught", Value::number(1.0))].into(),
            }),
            set("after scope", Value::number(1.0)),
        ]
        .into(),
        noop_emulator(),
        Some(running),
        1.0,
        vars.clone(),
    );
    stopper.join().unwrap();
    assert!(started.elapsed() < Duration::from_millis(400));
    let vars = vars.lock().unwrap();
    assert!(!vars.contains_key("caught"));
    assert!(!vars.contains_key("after scope"));
}

#[test]
fn try_catch_runs_catch_body_with_the_error_message() {
    crate::input::value::register_blockwork_operators();
    let vars = empty_vars();
    run_instructions(
        vec![Instruction::new(InstructionKind::TryCatch {
            body: vec![
                set("a", Value::number(1.0)),
                Instruction::new(InstructionKind::ThrowError(Value::text("boom"))),
                set("a", Value::number(2.0)),
            ]
            .into(),
            catch_body: vec![set("e", Value::op(Op::from_name("LastError"), vec![]))].into(),
        })]
        .into(),
        noop_emulator(),
        None,
        1.0,
        Arc::clone(&vars),
    );
    let vars = vars.lock().unwrap();
    assert_eq!(vars.get("a"), Some(&Evaluated::Number(1.0)));
    assert_eq!(vars.get("e"), Some(&Evaluated::Text("boom".into())));
}

#[test]
fn failing_block_is_caught_inside_try_and_skipped_outside() {
    let vars = empty_vars();
    run_instructions(
        vec![
            set("y", bad_number()),
            set("after_skip", Value::number(1.0)),
            Instruction::new(InstructionKind::TryCatch {
                body: vec![
                    set("y", bad_number()),
                    set("after_error", Value::number(1.0)),
                ]
                .into(),
                catch_body: vec![set("caught", Value::number(1.0))].into(),
            }),
        ]
        .into(),
        noop_emulator(),
        None,
        1.0,
        Arc::clone(&vars),
    );
    let vars = vars.lock().unwrap();
    assert_eq!(vars.get("after_skip"), Some(&Evaluated::Number(1.0)));
    assert_eq!(vars.get("after_error"), None);
    assert_eq!(vars.get("caught"), Some(&Evaluated::Number(1.0)));
}

#[test]
fn retry_runs_the_body_again_until_attempts_run_out() {
    let vars = empty_vars();
    run_instructions(
        vec![
            Instruction::new(InstructionKind::TryCatch {
                body: vec![Instruction::new(InstructionKind::Retry {
                    count: Value::number(3.0),
                    delay: Value::number(0.0),
                    body: vec![
                        bump("tries"),
                        Instruction::new(InstructionKind::ThrowError(Value::text("nope"))),
                    ]
                    .into(),
                })]
                .into(),
                catch_body: vec![set("caught", Value::number(1.0))].into(),
            }),
            Instruction::new(InstructionKind::Retry {
                count: Value::number(5.0),
                delay: Value::number(0.0),
                body: vec![bump("ok")].into(),
            }),
        ]
        .into(),
        noop_emulator(),
        None,
        1.0,
        Arc::clone(&vars),
    );
    let vars = vars.lock().unwrap();
    assert_eq!(vars.get("tries"), Some(&Evaluated::Number(3.0)));
    assert_eq!(
        vars.get("caught"),
        Some(&Evaluated::Number(1.0)),
        "giving up is an error a try catches"
    );
    assert_eq!(
        vars.get("ok"),
        Some(&Evaluated::Number(1.0)),
        "a body that works runs once"
    );
}

#[test]
fn loop_limit_stops_a_runaway_loop() {
    let vars = empty_vars();
    run_fired_strand(
        crate::run_log::Source::default(),
        vec![
            Instruction::new(InstructionKind::Forever {
                body: vec![bump("n")].into(),
            }),
            set("after", Value::number(1.0)),
        ]
        .into(),
        noop_emulator(),
        None,
        1.0,
        Arc::clone(&vars),
        Arc::new(Mutex::new(HashMap::new())),
        Default::default(),
        Arc::new(HashMap::new()),
        10,
    );
    let vars = vars.lock().unwrap();
    assert_eq!(vars.get("n"), Some(&Evaluated::Number(10.0)));
    assert_eq!(
        vars.get("after"),
        Some(&Evaluated::Number(1.0)),
        "outside a try the strand carries on"
    );
}

#[test]
fn wait_until_returns_when_true_and_fails_after_its_timeout() {
    let vars = empty_vars();
    let started = Instant::now();
    let gt = |a: Value, b: Value| Value::op(Op::from_name("Gt"), vec![a, b]);
    run_instructions(
        vec![
            Instruction::new(InstructionKind::WaitUntil {
                condition: gt(Value::number(2.0), Value::number(1.0)),
                timeout: None,
                error_timeout: Some(Value::number(0.0)),
            }),
            Instruction::new(InstructionKind::TryCatch {
                body: vec![
                    Instruction::new(InstructionKind::WaitUntil {
                        condition: gt(Value::number(1.0), Value::number(2.0)),
                        timeout: None,
                        error_timeout: Some(Value::number(150.0)),
                    }),
                    set("missed", Value::number(1.0)),
                ]
                .into(),
                catch_body: vec![set("timed_out", Value::number(1.0))].into(),
            }),
        ]
        .into(),
        noop_emulator(),
        None,
        1.0,
        Arc::clone(&vars),
    );
    let vars = vars.lock().unwrap();
    assert_eq!(vars.get("timed_out"), Some(&Evaluated::Number(1.0)));
    assert_eq!(vars.get("missed"), None);
    let elapsed = started.elapsed();
    assert!(
        elapsed >= Duration::from_millis(150) && elapsed < Duration::from_secs(2),
        "{elapsed:?}"
    );
}

#[test]
fn wait_limits_continue_or_end_the_strand_and_can_be_caught() {
    let wait = |timeout: Option<f64>, error_timeout: Option<f64>| {
        Instruction::new(InstructionKind::WaitUntil {
            condition: Value::op(
                Op::from_name("Gt"),
                vec![Value::number(0.0), Value::number(1.0)],
            ),
            timeout: timeout.map(Value::number),
            error_timeout: error_timeout.map(Value::number),
        })
    };
    // A normal deadline continues even inside try; an error deadline stops the strand.
    let vars = empty_vars();
    run_instructions(
        vec![
            Instruction::new(InstructionKind::TryCatch {
                body: vec![wait(Some(1.0), None), set("continued", Value::number(1.0))].into(),
                catch_body: vec![set("caught", Value::number(1.0))].into(),
            }),
            wait(None, Some(1.0)),
            set("after_error", Value::number(1.0)),
        ]
        .into(),
        noop_emulator(),
        None,
        1.0,
        Arc::clone(&vars),
    );
    let vars = vars.lock().unwrap();
    assert_eq!(vars.get("continued"), Some(&Evaluated::Number(1.0)));
    assert_eq!(vars.get("caught"), None);
    assert_eq!(vars.get("after_error"), None);
    drop(vars);

    // Both deadlines start together. The earlier wins, with errors winning a tie.
    for (timeout, error_timeout, caught) in
        [(1.0, 1000.0, false), (1000.0, 1.0, true), (1.0, 1.0, true)]
    {
        let vars = empty_vars();
        run_instructions(
            vec![Instruction::new(InstructionKind::TryCatch {
                body: vec![
                    wait(Some(timeout), Some(error_timeout)),
                    set("continued", Value::number(1.0)),
                ]
                .into(),
                catch_body: vec![set("caught", Value::number(1.0))].into(),
            })]
            .into(),
            noop_emulator(),
            None,
            1.0,
            Arc::clone(&vars),
        );
        let vars = vars.lock().unwrap();
        assert_eq!(vars.contains_key("caught"), caught);
        assert_eq!(vars.contains_key("continued"), !caught);
    }
}

#[test]
fn uncaught_throw_ends_the_strand() {
    let vars = empty_vars();
    run_instructions(
        vec![
            Instruction::new(InstructionKind::ThrowError(Value::text("stop here"))),
            set("after", Value::number(1.0)),
        ]
        .into(),
        noop_emulator(),
        None,
        1.0,
        Arc::clone(&vars),
    );
    assert_eq!(vars.lock().unwrap().get("after"), None);
}

#[test]
fn run_log_errors_name_the_failing_block() {
    let _log = crate::run_log::TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let throw = Instruction::new(InstructionKind::ThrowError(Value::text("boom")));
    let source = crate::run_log::Source::for_macro("blame-test", "Blame");
    run_fired_strand(
        source,
        vec![
            Instruction::new(InstructionKind::Log(Value::text("hi"))),
            throw.clone(),
        ]
        .into(),
        noop_emulator(),
        None,
        1.0,
        empty_vars(),
        Arc::new(Mutex::new(HashMap::new())),
        Default::default(),
        Arc::new(HashMap::new()),
        0,
    );
    let errors: Vec<_> = crate::run_log::snapshot()
        .into_iter()
        .filter(|e| e.macro_id == "blame-test" && e.level == crate::run_log::Level::Error)
        .collect();
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0].block_id, throw.id);
    assert_eq!(errors[0].message, "boom");
}

#[test]
fn canvas_marks_hold_where_a_strand_runs_and_what_failed() {
    let _log = crate::run_log::TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let marks = || {
        crate::macros::trace::canvas_marks()
            .remove("marks-test")
            .unwrap_or_default()
    };
    let source = crate::run_log::Source::for_macro("marks-test", "Marks");
    let run = |body: Vec<Instruction>, stop: Option<Arc<Mutex<bool>>>| {
        run_fired_strand(
            source.clone(),
            body.into(),
            noop_emulator(),
            stop,
            1.0,
            empty_vars(),
            Arc::new(Mutex::new(HashMap::new())),
            Default::default(),
            Arc::new(HashMap::new()),
            0,
        )
    };
    let wait = Instruction::new(InstructionKind::Wait(Value::number(5000.0)));
    let wait_id = wait.id.clone();
    let stop = Arc::new(Mutex::new(true));
    let running = std::thread::scope(|scope| {
        let worker_stop = Arc::clone(&stop);
        let worker = scope.spawn(|| run(vec![wait], Some(worker_stop)));
        let deadline = Instant::now() + Duration::from_secs(5);
        while marks().running_ids != [wait_id.clone()] && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
        }
        let running = marks();
        *stop.lock().unwrap() = false;
        worker.join().unwrap();
        running
    });
    assert_eq!(running.running_ids, [wait_id], "the wait is marked running");
    assert!(
        marks().running_ids.is_empty(),
        "a stopped strand is unmarked"
    );

    let throw = Instruction::new(InstructionKind::ThrowError(Value::text("boom")));
    let throw_id = throw.id.clone();
    run(vec![throw], None);
    // The mark outlives the strand that failed.
    let after = marks();
    assert!(after.running_ids.is_empty());
    assert_eq!(
        after.block_marks.get(&throw_id).map(String::as_str),
        Some("boom")
    );
    crate::run_log::run_event(&source, crate::run_log::RunEvent::Started, "again");
    assert!(
        marks().block_marks.is_empty(),
        "a new run clears old errors"
    );
}

#[test]
fn canvas_marks_show_a_strand_the_debugger_holds() {
    let marks = || {
        crate::macros::trace::canvas_marks()
            .remove("marks-pause-test")
            .unwrap_or_default()
    };
    let say = Instruction::new(InstructionKind::Log(Value::text("held")));
    let held_id = say.id.clone();
    crate::macros::debug::pause("marks-pause-test");
    let paused = std::thread::scope(|scope| {
        let worker = scope.spawn(|| {
            run_fired_strand(
                crate::run_log::Source::for_macro("marks-pause-test", "Pause"),
                vec![say].into(),
                noop_emulator(),
                None,
                1.0,
                empty_vars(),
                Arc::new(Mutex::new(HashMap::new())),
                Default::default(),
                Arc::new(HashMap::new()),
                0,
            )
        });
        let deadline = Instant::now() + Duration::from_secs(5);
        while marks().paused_ids.is_empty() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(1));
        }
        let paused = marks();
        crate::macros::debug::resume("marks-pause-test");
        worker.join().unwrap();
        paused
    });
    assert_eq!(paused.paused_ids.as_slice(), std::slice::from_ref(&held_id));
    assert_eq!(paused.running_ids, [held_id]);
    assert_eq!(marks(), Default::default(), "the strand ran on and ended");
}

#[test]
fn waited_sound_remains_outside_run_within() {
    let play = InstructionKind::PlaySound {
        path: Value::text(""),
        wait: true,
    };
    assert!(!supports_deadline(&play));
    let vars = empty_vars();
    run_instructions(
        vec![Instruction::new(InstructionKind::TryCatch {
            body: vec![Instruction::new(play)].into(),
            catch_body: vec![set("caught", Value::number(1.0))].into(),
        })]
        .into(),
        noop_emulator(),
        None,
        1.0,
        vars.clone(),
    );
    assert_eq!(
        vars.lock().unwrap().get("caught"),
        Some(&Evaluated::Number(1.0))
    );
}
