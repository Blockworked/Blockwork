//! Holds, steering and pulses sharing one controller inside Run within.

use super::*;
use InstructionKind as K;
use blockwork_core::input::{
    gamepad::{GamepadPulseMode as Mode, GamepadSteerSticks as Sticks},
    value::Op,
};
use blockwork_core::macros::debug;
use std::sync::MutexGuard;

const ZL: u16 = 1023;

type States = Arc<Mutex<Vec<GamepadState>>>;

/// A focused window, an enabled virtual controller and the states it was sent.
struct Bench {
    states: States,
    focused: Arc<AtomicBool>,
    width: Arc<AtomicU32>,
    config: std::path::PathBuf,
    _serial: MutexGuard<'static, ()>,
}

impl Bench {
    fn new() -> Self {
        let serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
        let config = enable_controller();
        let focused = Arc::new(AtomicBool::new(true));
        let width = Arc::new(AtomicU32::new(16));
        screen::set_frame_source(Some(Arc::new(Window {
            focused: focused.clone(),
            width: width.clone(),
        })));
        Self {
            states: Arc::default(),
            focused,
            width,
            config,
            _serial: serial,
        }
    }

    fn pad(&self) -> Pad {
        Pad::new(&self.states)
    }

    fn play(&self, body: Vec<K>) -> bool {
        run(self.pad(), body, Some(2000.0), None)
    }

    /// Every change sent so far, once the controller is neutral again.
    fn changes(&self) -> Vec<GamepadState> {
        let limit = Instant::now() + Duration::from_secs(1);
        while self.states.lock().unwrap().last() != Some(&GamepadState::default()) {
            assert!(
                Instant::now() < limit,
                "the controller never went neutral: {:?}, log: {:#?}",
                self.states.lock().unwrap(),
                blockwork_core::run_log::snapshot(),
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        let mut changes = std::mem::take(&mut *self.states.lock().unwrap());
        changes.dedup();
        changes
    }
}

impl Drop for Bench {
    fn drop(&mut self) {
        screen::set_frame_source(None);
        let _ = std::fs::remove_dir_all(&self.config);
    }
}

fn number(value: f64) -> Value {
    Value::number(value)
}

fn wait(ms: f64) -> K {
    K::Wait(number(ms))
}

fn steer_left(x: f64, y: f64) -> K {
    K::GamepadSteer {
        left_x: number(x),
        left_y: number(y),
        right_x: number(0.0),
        right_y: number(0.0),
        sticks: Sticks::Left,
    }
}

fn hold_zl() -> K {
    K::GamepadTrigger {
        left: true,
        amount: number(1.0),
    }
}

fn press(button: GamepadButton, direction: Direction) -> K {
    K::GamepadButton { button, direction }
}

fn tap(button: GamepadButton, ms: f64, mode: Mode) -> K {
    K::GamepadButtonPulse {
        button,
        duration: number(ms),
        guard_observation: false,
        mode,
        release: false,
    }
}

fn push_left(x: f64, y: f64, ms: f64, mode: Mode) -> K {
    K::GamepadStickPulse {
        stick: GamepadStick::Left,
        x: number(x),
        y: number(y),
        duration: number(ms),
        guard_observation: false,
        mode,
    }
}

fn state(left: (i16, i16), left_trigger: u16, buttons: &[GamepadButton]) -> GamepadState {
    GamepadState {
        buttons: buttons.iter().copied().collect(),
        left_x: left.0,
        left_y: left.1,
        left_trigger,
        ..GamepadState::default()
    }
}

/// Holds ZL, keeps moving and taps the top button while a dodge takes the
/// stick, all decided by what the detector sees.
#[test]
fn a_dodge_overrides_steering_while_a_hold_and_a_tap_go_on() {
    let bench = Bench::new();
    let url = detector_replies(200, |index| {
        let label = match index {
            2 => "opening",
            3 => "danger",
            _ => "enemy",
        };
        format!(r#"[{{"x": 1, "y": 1, "w": 4, "h": 4, "label": "{label}", "score": 0.9}}]"#)
    });
    let seen = |label: &str| {
        let field = |name: &str, value| {
            Value::op(Op::from_name("RecordField"), vec![Value::text(name), value])
        };
        let first = Value::op(
            Op::from_name("StructuredListItem"),
            vec![
                number(1.0),
                field(
                    "detections",
                    Value::Var {
                        name: "observation".into(),
                    },
                ),
            ],
        );
        Value::op(Op::Eq, vec![field("label", first), Value::text(label)])
    };
    let when = |label: &str, body: Vec<K>| K::If {
        condition: seen(label),
        body: body.into_iter().map(Instruction::new).collect(),
    };
    let var = |name: &str| Value::Var { name: name.into() };
    let mut steer = steer_left(0.0, 1.0);
    let K::GamepadSteer { left_x, .. } = &mut steer else {
        unreachable!()
    };
    *left_x = var("direction");

    let tap_time = 500.0;
    let body = vec![
        K::SetVariable("direction".into(), number(0.0)),
        observe(&url, 500.0),
        steer.clone(),
        wait(40.0),
        hold_zl(),
        wait(40.0),
        K::Repeat {
            count: number(16.0),
            body: vec![
                observe(&url, 500.0),
                when(
                    "opening",
                    vec![tap(GamepadButton::North, tap_time, Mode::Together)],
                ),
                when(
                    "danger",
                    vec![
                        push_left(-1.0, 0.0, 200.0, Mode::Urgent),
                        wait(30.0),
                        tap(GamepadButton::East, 60.0, Mode::Urgent),
                        // Steering goes on under the dodge and shows after it.
                        K::SetVariable("direction".into(), number(0.5)),
                    ],
                ),
                steer,
                wait(30.0),
            ]
            .into_iter()
            .map(Instruction::new)
            .collect(),
        },
    ];
    let tapped = Arc::new(Mutex::new(Vec::new()));
    let pad = Pad {
        before: Some(Box::new({
            let tapped = tapped.clone();
            move || {
                tapped.lock().unwrap().push(Instant::now());
                Ok(())
            }
        })),
        ..bench.pad()
    };
    assert!(
        run(pad, body, Some(4000.0), None),
        "{:#?}",
        blockwork_core::run_log::snapshot()
    );

    use GamepadButton::{East, North};
    let sent = bench.states.lock().unwrap().clone();
    let (forward, dodge, after) = ((0, 32767), (-32767, 0), (16384, 32767));
    assert_eq!(
        bench.changes(),
        [
            state(forward, 0, &[]),
            state(forward, ZL, &[]),
            state(forward, ZL, &[North]),
            state(dodge, ZL, &[North]),
            state(dodge, ZL, &[North, East]),
            state(dodge, ZL, &[North]),
            state(after, ZL, &[North]),
            state(after, ZL, &[]),
            GamepadState::default(),
        ]
    );
    let held = |sent: &GamepadState| sent.buttons.contains(&North);
    let times = tapped.lock().unwrap();
    let down = times[sent.iter().position(held).unwrap()];
    let up = times[sent.iter().rposition(held).unwrap() + 1];
    let length = (up - down).as_secs_f64() * 1000.0;
    assert!(
        (tap_time - 1.0..tap_time + 100.0).contains(&length),
        "tapped for {length:.1} ms"
    );
}

#[test]
fn a_tap_is_let_go_on_time_while_the_loop_is_busy() {
    let bench = Bench::new();
    let url = detector(1);
    let times = Arc::new(Mutex::new(Vec::new()));
    let pad = Pad {
        before: Some(Box::new({
            let times = times.clone();
            move || {
                times.lock().unwrap().push(Instant::now());
                Ok(())
            }
        })),
        ..bench.pad()
    };
    assert!(run(
        pad,
        vec![
            observe(&url, 500.0),
            hold_zl(),
            wait(30.0),
            tap(GamepadButton::North, 40.0, Mode::Together),
            wait(140.0),
        ],
        Some(1000.0),
        None,
    ));
    let sent = bench.states.lock().unwrap().clone();
    assert_eq!(
        bench.changes(),
        [
            state((0, 0), ZL, &[]),
            state((0, 0), ZL, &[GamepadButton::North]),
            state((0, 0), ZL, &[]),
            GamepadState::default(),
        ]
    );
    let held = |sent: &GamepadState| !sent.buttons.is_empty();
    let times = times.lock().unwrap();
    let down = times[sent.iter().position(held).unwrap()];
    let up = times[sent.iter().rposition(held).unwrap() + 1];
    assert!(up - down >= Duration::from_millis(39));
    assert!(up - down < Duration::from_millis(100), "{:?}", up - down);
}

#[test]
fn blocks_change_only_their_own_control() {
    use GamepadButton::{North, South, West};
    let bench = Bench::new();
    let url = detector(20);
    let look = || observe(&url, 500.0);
    let right = K::GamepadStick {
        stick: GamepadStick::Right,
        x: number(0.0),
        y: number(-1.0),
    };
    assert!(bench.play(vec![
        look(),
        right,
        wait(40.0),
        steer_left(1.0, 0.0),
        wait(40.0),
        press(South, Direction::Press),
        wait(40.0),
        look(),
        steer_left(1.0, 0.0),
        // A click is a short tap here, and two taps can overlap.
        press(West, Direction::Click),
        wait(20.0),
        tap(North, 200.0, Mode::Together),
        wait(80.0),
        look(),
        steer_left(0.0, 0.0),
        wait(160.0),
        look(),
        steer_left(0.0, 0.0),
        K::GamepadButtonPulse {
            button: South,
            duration: number(40.0),
            guard_observation: false,
            mode: Mode::Together,
            release: true,
        },
        wait(80.0),
        look(),
        press(South, Direction::Release),
        wait(40.0),
        K::ResetGamepad,
        wait(40.0),
    ]));
    let with = |left_x, buttons: &[GamepadButton]| GamepadState {
        right_y: -32767,
        ..state((left_x, 0), 0, buttons)
    };
    let max = 32767;
    assert_eq!(
        bench.changes(),
        [
            with(0, &[]),
            with(max, &[]),
            with(max, &[South]),
            with(max, &[South, West]),
            with(max, &[South, West, North]),
            with(max, &[South, North]),
            with(0, &[South, North]),
            with(0, &[South]),
            with(0, &[]),
            with(0, &[South]),
            with(0, &[]),
            GamepadState::default(),
        ]
    );
}

/// Pictures taken ahead have to satisfy the session's own freshness rules.
#[test]
fn fast_looks_drive_steering_holds_and_taps_together() {
    let bench = Bench::new();
    let mut look = observe(&detector(200), 500.0);
    let K::ObserveWindow { max_rate, .. } = &mut look else {
        unreachable!()
    };
    *max_rate = Some(number(60.0));
    let finished = bench.play(vec![
        look.clone(),
        hold_zl(),
        K::Repeat {
            count: number(24.0),
            body: vec![
                look,
                steer_left(1.0, 0.0),
                tap(GamepadButton::North, 40.0, Mode::Together),
            ]
            .into_iter()
            .map(Instruction::new)
            .collect(),
        },
    ]);
    assert!(finished, "{:#?}", blockwork_core::run_log::snapshot());
    let all = state((32767, 0), ZL, &[GamepadButton::North]);
    assert!(bench.changes().contains(&all));
}

#[test]
fn steering_centers_when_only_other_blocks_keep_looking() {
    let bench = Bench::new();
    let url = detector(20);
    let mut body = vec![observe(&url, 500.0), steer_left(1.0, 0.0)];
    for _ in 0..8 {
        body.extend([observe(&url, 500.0), hold_zl(), wait(40.0)]);
    }
    assert!(bench.play(body));
    let changes = bench.changes();
    // The hold may join the first steering write.
    let changes = changes
        .strip_prefix(&[state((32767, 0), 0, &[])])
        .unwrap_or(&changes);
    assert_eq!(
        changes,
        [
            state((32767, 0), ZL, &[]),
            state((0, 0), ZL, &[]),
            GamepadState::default(),
        ]
    );
}

#[test]
fn a_pulse_on_its_own_still_takes_the_whole_controller() {
    let bench = Bench::new();
    let url = detector(20);
    let look = || observe(&url, 500.0);
    assert!(bench.play(vec![
        look(),
        steer_left(0.0, 1.0),
        wait(40.0),
        hold_zl(),
        wait(40.0),
        look(),
        button(50.0),
        look(),
        steer_left(1.0, 0.0),
        wait(40.0),
    ]));
    assert_eq!(
        bench.changes(),
        [
            state((0, 32767), 0, &[]),
            state((0, 32767), ZL, &[]),
            state((0, 0), 0, &[GamepadButton::South]),
            GamepadState::default(),
            state((32767, 0), 0, &[]),
            GamepadState::default(),
        ]
    );
}

#[test]
fn shared_input_needs_run_within_and_a_fresh_observation() {
    let bench = Bench::new();
    let url = detector(4);
    let look = || observe(&url, 500.0);
    let shared = || tap(GamepadButton::North, 40.0, Mode::Together);
    // Letting go is fine at any time.
    assert!(bench.play(vec![
        K::ResetGamepad,
        press(GamepadButton::North, Direction::Release),
    ]));
    for (budget, body, fix) in [
        (None, vec![look(), shared()], "put this inside Run within"),
        (Some(1000.0), vec![shared()], "run Observe window"),
        (Some(1000.0), vec![hold_zl()], "run Observe window"),
        (
            Some(1000.0),
            vec![look(), steer_left(1.0, 0.0), steer_left(0.0, 1.0)],
            "run Observe window",
        ),
        (
            Some(1000.0),
            vec![K::GamepadButtonPulse {
                button: GamepadButton::North,
                duration: number(40.0),
                guard_observation: false,
                mode: Mode::Alone,
                release: true,
            }],
            "set it to run with other input",
        ),
    ] {
        bench.states.lock().unwrap().clear();
        blockwork_core::run_log::clear();
        assert!(!run(bench.pad(), body, budget, None));
        let log = blockwork_core::run_log::snapshot();
        assert!(
            log.iter().any(|e| e.message.contains(fix)),
            "{fix}: {log:#?}"
        );
        let pressed = |sent: &GamepadState| !sent.buttons.is_empty() || sent.left_trigger > 0;
        assert!(!bench.states.lock().unwrap().iter().any(pressed));
    }
}

/// Runs `fault` once the hold, the steering and the tap are all down.
fn when_all_down(states: &States, fault: impl FnOnce() + Send + 'static) {
    let states = states.clone();
    std::thread::spawn(move || {
        let limit = Instant::now() + Duration::from_secs(2);
        while states.lock().unwrap().last() != Some(&all_down()) {
            if Instant::now() > limit {
                return;
            }
            std::thread::sleep(Duration::from_millis(1));
        }
        fault();
    });
}

fn all_down() -> GamepadState {
    state(
        (0, 32767),
        ZL,
        &[GamepadButton::South, GamepadButton::North],
    )
}

#[test]
fn every_way_out_lets_go_of_holds_and_pending_taps() {
    let bench = Bench::new();
    let url = detector(400);
    let look = || observe(&url, 500.0);
    let everything = || {
        vec![
            look(),
            steer_left(0.0, 1.0),
            hold_zl(),
            press(GamepadButton::South, Direction::Press),
            tap(GamepadButton::North, 1000.0, Mode::Urgent),
        ]
    };
    let keep_going = || {
        let mut body = everything();
        for _ in 0..40 {
            body.extend([look(), steer_left(0.0, 1.0), wait(20.0)]);
        }
        body
    };
    let failing = Arc::new(AtomicBool::new(false));
    let failing_pad = |failure: fn() -> Result<(), String>| Pad {
        before: Some(Box::new({
            let failing = failing.clone();
            move || {
                if failing.load(Ordering::Acquire) {
                    failure()
                } else {
                    Ok(())
                }
            }
        })),
        ..bench.pad()
    };
    let then = |last: Vec<K>| everything().into_iter().chain(last).collect::<Vec<_>>();
    let flag = Arc::new(Mutex::new(true));
    let focused = bench.focused.clone();
    let width = bench.width.clone();
    let (stop, broken) = (flag.clone(), failing.clone());
    let crash = failing.clone();
    type Fault = Box<dyn FnOnce() + Send>;
    type Case = (&'static str, Pad, Vec<K>, f64, Fault, bool);
    let cases: Vec<Case> = vec![
        (
            "stop",
            bench.pad(),
            keep_going(),
            2000.0,
            Box::new(move || *stop.lock().unwrap() = false),
            false,
        ),
        (
            "pause",
            bench.pad(),
            keep_going(),
            2000.0,
            Box::new(|| debug::pause("")),
            false,
        ),
        (
            "lost focus",
            bench.pad(),
            keep_going(),
            2000.0,
            Box::new(move || focused.store(false, Ordering::Release)),
            false,
        ),
        (
            "window changed",
            bench.pad(),
            keep_going(),
            2000.0,
            Box::new(move || width.store(20, Ordering::Release)),
            false,
        ),
        (
            "setting turned off",
            bench.pad(),
            keep_going(),
            2000.0,
            Box::new(|| {
                blockwork_core::config::update_settings(|settings| {
                    settings.virtual_gamepad_enabled = Some(false)
                });
            }),
            false,
        ),
        (
            "failed write",
            failing_pad(|| Err("device gone".into())),
            keep_going(),
            2000.0,
            Box::new(move || broken.store(true, Ordering::Release)),
            false,
        ),
        (
            "crashed output",
            failing_pad(|| panic!("the fake controller crashed")),
            keep_going(),
            2000.0,
            Box::new(move || crash.store(true, Ordering::Release)),
            false,
        ),
        (
            "deadline",
            bench.pad(),
            keep_going(),
            250.0,
            Box::new(|| {}),
            false,
        ),
        (
            "stale picture",
            bench.pad(),
            then(vec![wait(600.0)]),
            2000.0,
            Box::new(|| {}),
            false,
        ),
        (
            "error",
            bench.pad(),
            then(vec![wait(60.0), K::ThrowError(Value::text("oops"))]),
            2000.0,
            Box::new(|| {}),
            false,
        ),
        (
            "end of the scope",
            bench.pad(),
            then(vec![wait(60.0)]),
            2000.0,
            Box::new(|| {}),
            true,
        ),
    ];
    for (name, pad, body, budget, fault, finishes) in cases {
        when_all_down(&bench.states, fault);
        let finished = run(pad, body, Some(budget), Some(flag.clone()));
        assert_eq!(finished, finishes, "{name}");
        let changes = bench.changes();
        assert_eq!(
            &changes[changes.len() - 2..],
            [all_down(), GamepadState::default()],
            "{name}"
        );

        // The next run starts from an empty pad, and the old tap stays gone.
        debug::resume("");
        *flag.lock().unwrap() = true;
        failing.store(false, Ordering::Release);
        bench.focused.store(true, Ordering::Release);
        bench.width.store(16, Ordering::Release);
        blockwork_core::config::update_settings(|settings| {
            settings.virtual_gamepad_enabled = Some(true)
        });
        let limit = Instant::now() + Duration::from_secs(1);
        loop {
            blockwork_core::run_log::clear();
            if bench.play(vec![look(), steer_left(1.0, 0.0), wait(60.0)]) {
                break;
            }
            // The last run's focus check and capture may still be closing.
            assert!(
                Instant::now() < limit,
                "after {name}: {:#?}",
                blockwork_core::run_log::snapshot()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        let mut next = bench.changes();
        next.retain(|sent| sent != &GamepadState::default());
        next.dedup();
        assert_eq!(next, [state((32767, 0), 0, &[])], "after {name}");
    }
}
