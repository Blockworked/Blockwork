//! Controller pulses through the runner with a fake desktop and controller.

use blockwork_core::input::{
    gamepad::{GamepadButton, GamepadState, GamepadStick},
    types::{Axis, Direction, MacroButton, MacroKey},
    value::{Evaluated, Value},
};
use blockwork_core::macros::{
    Instruction, InstructionKind,
    backend::{GamepadWriteGuard, InputBackend},
    runner,
};
use blockwork_core::screen::{self, FrameSource, Image, Shot};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::{
    Arc, Mutex, OnceLock,
    atomic::{AtomicBool, AtomicU32, Ordering},
};
use std::time::{Duration, Instant};

#[path = "controller_session/mod.rs"]
mod session;

/// The virtual controller and the settings folder are the process's own.
static SERIAL: Mutex<()> = Mutex::new(());

/// Turns the virtual controller on in a settings folder of the tests' own.
fn enable_controller() -> std::path::PathBuf {
    use blockwork_core::config::{set_config_dir_override, update_settings};
    // The override only takes effect once per process.
    static CONFIG: OnceLock<std::path::PathBuf> = OnceLock::new();
    let config = CONFIG.get_or_init(|| {
        let config =
            std::env::temp_dir().join(format!("blockwork-pulse-test-{}", uuid::Uuid::new_v4()));
        set_config_dir_override(config.clone());
        config
    });
    update_settings(|settings| settings.virtual_gamepad_enabled = Some(true));
    config.clone()
}

struct Window {
    focused: Arc<AtomicBool>,
    width: Arc<AtomicU32>,
}
impl FrameSource for Window {
    fn shot(&self) -> Result<Shot, String> {
        Ok(Shot {
            image: Image::new(self.width.load(Ordering::Acquire), 16),
            origin: (0.0, 0.0),
            scale: 1.0,
            captured: Instant::now(),
        })
    }

    fn focused(&self) -> Result<bool, String> {
        Ok(self.focused.load(Ordering::Acquire))
    }
}

struct Pad {
    states: Arc<Mutex<Vec<GamepadState>>>,
    /// Called with each pressed state before it is recorded.
    before: Option<Box<dyn Fn() -> Result<(), String> + Send>>,
    on_apply: Option<Box<dyn FnOnce() + Send>>,
    stall_before_submission: bool,
    delay_preparation: Option<Duration>,
    delay_response: Option<Duration>,
}

impl Pad {
    fn new(states: &Arc<Mutex<Vec<GamepadState>>>) -> Self {
        Self {
            states: states.clone(),
            before: None,
            on_apply: None,
            stall_before_submission: false,
            delay_preparation: None,
            delay_response: None,
        }
    }
}

impl InputBackend for Pad {
    fn ensure_gamepad_support(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn gamepad_state(&mut self, state: &GamepadState) -> Result<(), String> {
        if state != &GamepadState::default()
            && let Some(before) = &self.before
        {
            before()?;
        }
        self.states.lock().unwrap().push(state.clone());
        if state != &GamepadState::default()
            && let Some(on_apply) = self.on_apply.take()
        {
            on_apply();
        }
        Ok(())
    }

    fn gamepad_state_guarded(
        &mut self,
        state: &GamepadState,
        guard: &GamepadWriteGuard<'_>,
    ) -> Result<(), String> {
        if let Some(delay) = self.delay_preparation.take() {
            std::thread::sleep(delay);
        }
        if state.buttons.contains(&GamepadButton::South)
            && let Some(delay) = self.delay_response.take()
        {
            std::thread::sleep(delay);
        }
        if self.stall_before_submission {
            let deadline = guard.expires_at().expect("a pulse must have an expiry");
            std::thread::sleep(
                deadline.saturating_duration_since(Instant::now()) + Duration::from_millis(1),
            );
        }
        let _submission = guard.authorize()?;
        self.gamepad_state(state)
    }

    fn key(&mut self, _: MacroKey, _: Direction) -> Result<(), String> {
        unreachable!()
    }

    fn raw_keycode(&mut self, _: u16, _: Direction) -> Result<(), String> {
        unreachable!()
    }

    fn button(&mut self, _: MacroButton, _: Direction) -> Result<(), String> {
        unreachable!()
    }

    fn move_mouse_rel(&mut self, _: i32, _: i32) -> Result<(), String> {
        unreachable!()
    }

    fn move_mouse_abs(&mut self, _: i32, _: i32) -> Result<(), String> {
        unreachable!()
    }

    fn scroll(&mut self, _: i32, _: Axis) -> Result<(), String> {
        unreachable!()
    }

    fn text(&mut self, _: &str) -> Result<(), String> {
        unreachable!()
    }

    fn cursor_pos(&self) -> Option<(i32, i32)> {
        None
    }
}

fn observe(detector: &str, max_age: f64) -> InstructionKind {
    InstructionKind::ObserveWindow {
        pattern: Value::text("test window"),
        by: "Title".into(),
        detector: Value::text(detector),
        label: Value::text(""),
        confidence: Value::number(50.0),
        timeout: Value::number(750.0),
        max_age: Value::number(max_age),
        max_detector_side: None,
        max_rate: None,
        variable: "observation".into(),
        region: String::new(),
    }
}

fn button(duration: f64) -> InstructionKind {
    InstructionKind::GamepadButtonPulse {
        button: GamepadButton::South,
        duration: Value::number(duration),
        guard_observation: true,
        mode: Default::default(),
        release: false,
    }
}

fn trigger(duration: f64) -> InstructionKind {
    InstructionKind::GamepadTriggerPulse {
        left: true,
        amount: Value::number(0.5),
        duration: Value::number(duration),
        guard_observation: true,
        mode: Default::default(),
    }
}

fn run(
    pad: Pad,
    body: Vec<InstructionKind>,
    budget: Option<f64>,
    stop: Option<Arc<Mutex<bool>>>,
) -> bool {
    let vars = Arc::new(Mutex::new(Default::default()));
    let mut body: Vec<_> = body.into_iter().map(Instruction::new).collect();
    body.push(Instruction::new(InstructionKind::SetVariable(
        "after".into(),
        Value::number(1.0),
    )));
    if let Some(budget) = budget {
        body = vec![Instruction::new(InstructionKind::RunWithin {
            duration: Value::number(budget),
            body: body.into(),
        })];
    }
    runner::run_instructions(
        body.into(),
        Arc::new(Mutex::new(pad)),
        stop,
        1.0,
        vars.clone(),
    );
    vars.lock().unwrap().get("after") == Some(&Evaluated::Number(1.0))
}

fn detector(requests: usize) -> String {
    detector_with_stall(requests, None)
}

fn detector_with_stall(requests: usize, stall: Option<usize>) -> String {
    detector_replies(requests, move |index| {
        if stall == Some(index) {
            std::thread::sleep(Duration::from_millis(400));
        }
        "[]".into()
    })
}

/// A detector on this computer that answers each request with `reply`.
fn detector_replies(requests: usize, reply: impl Fn(usize) -> String + Send + 'static) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for (index, stream) in listener.incoming().take(requests).enumerate() {
            let mut stream = BufReader::new(stream.unwrap());
            stream
                .get_mut()
                .set_read_timeout(Some(Duration::from_secs(1)))
                .unwrap();
            let mut body_len = 0;
            loop {
                let mut line = String::new();
                assert_ne!(stream.read_line(&mut line).unwrap(), 0);
                if line == "\r\n" {
                    break;
                }
                if let Some((key, value)) = line.split_once(':')
                    && key.eq_ignore_ascii_case("content-length")
                {
                    body_len = value.trim().parse().unwrap();
                }
            }
            stream.read_exact(&mut vec![0; body_len]).unwrap();
            let body = reply(index);
            let _ = write!(
                stream.get_mut(),
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len(),
            );
        }
    });
    url
}

#[test]
fn timed_pulses_observe_then_apply_and_release_each_control() {
    let _serial = SERIAL.lock().unwrap_or_else(|p| p.into_inner());
    let config = enable_controller();
    let focused = Arc::new(AtomicBool::new(true));
    let width = Arc::new(AtomicU32::new(16));
    screen::set_frame_source(Some(Arc::new(Window {
        focused: focused.clone(),
        width: width.clone(),
    })));
    let states = Arc::new(Mutex::new(Vec::new()));
    let pad = || Pad::new(&states);
    let url = detector(9);
    let observation = || observe(&url, 1000.0);
    let neutral = GamepadState::default();
    let pressed = GamepadState {
        buttons: [GamepadButton::South].into(),
        ..neutral.clone()
    };
    let half_trigger = GamepadState {
        left_trigger: 512,
        ..neutral.clone()
    };
    let stick = InstructionKind::GamepadStickPulse {
        stick: GamepadStick::Right,
        x: Value::number(0.5),
        y: Value::number(-0.25),
        duration: Value::number(50.0),
        guard_observation: true,
        mode: Default::default(),
    };

    assert!(
        run(
            pad(),
            vec![
                observation(),
                button(50.0),
                observation(),
                trigger(50.0),
                observation(),
                stick,
            ],
            Some(1500.0),
            None,
        ),
        "{:#?}",
        blockwork_core::run_log::snapshot(),
    );
    assert_eq!(
        *states.lock().unwrap(),
        [
            pressed.clone(),
            neutral.clone(),
            half_trigger.clone(),
            neutral.clone(),
            GamepadState {
                right_x: 16384,
                right_y: -8192,
                ..neutral.clone()
            },
            neutral.clone(),
        ]
    );

    states.lock().unwrap().clear();
    assert!(!run(
        pad(),
        vec![observation(), button(50.0), trigger(50.0)],
        Some(1500.0),
        None,
    ));
    assert_eq!(*states.lock().unwrap(), [pressed.clone(), neutral.clone()]);

    states.lock().unwrap().clear();
    assert!(!run(
        pad(),
        vec![
            observe(&url, 100.0),
            InstructionKind::Wait(Value::number(150.0)),
            trigger(50.0),
        ],
        Some(1500.0),
        None,
    ));
    assert!(states.lock().unwrap().is_empty());

    let focus = focused.clone();
    let lose_focus = Pad {
        on_apply: Some(Box::new(move || focus.store(false, Ordering::Release))),
        ..pad()
    };
    assert!(!run(
        lose_focus,
        vec![observation(), trigger(500.0), button(50.0)],
        Some(1500.0),
        None,
    ));
    assert_eq!(
        *states.lock().unwrap(),
        [half_trigger.clone(), neutral.clone()]
    );

    states.lock().unwrap().clear();
    focused.store(true, Ordering::Release);
    let stop = Arc::new(Mutex::new(true));
    let stop_on_press = stop.clone();
    let cancel = Pad {
        on_apply: Some(Box::new(move || *stop_on_press.lock().unwrap() = false)),
        ..pad()
    };
    assert!(!run(
        cancel,
        vec![observation(), button(500.0), trigger(50.0)],
        Some(1500.0),
        Some(stop),
    ));
    assert_eq!(*states.lock().unwrap(), [pressed.clone(), neutral.clone()]);

    states.lock().unwrap().clear();
    assert!(!run(
        pad(),
        vec![observation(), trigger(900.0), button(50.0)],
        Some(250.0),
        None,
    ));
    let wait_until = Instant::now() + Duration::from_secs(1);
    loop {
        if states.lock().unwrap().len() == 2 {
            break;
        }
        assert!(
            Instant::now() < wait_until,
            "the expired scope never reset the pad"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        *states.lock().unwrap(),
        [half_trigger.clone(), neutral.clone()]
    );

    states.lock().unwrap().clear();
    assert!(!run(
        Pad {
            stall_before_submission: true,
            ..pad()
        },
        vec![observation(), button(80.0), trigger(50.0)],
        Some(1500.0),
        None,
    ));
    assert_eq!(
        states.lock().unwrap().as_slice(),
        std::slice::from_ref(&neutral)
    );

    // The keep-held blocks still combine states in their strand's lease.
    states.lock().unwrap().clear();
    let press = || InstructionKind::GamepadButton {
        button: GamepadButton::South,
        direction: Direction::Press,
    };
    let hold = || InstructionKind::GamepadTrigger {
        left: true,
        amount: Value::number(0.5),
    };
    for legacy in [press(), hold()] {
        assert!(!run(pad(), vec![legacy], Some(1000.0), None));
        assert!(states.lock().unwrap().is_empty());
    }
    assert!(run(pad(), vec![press(), hold()], None, None,));
    assert_eq!(
        *states.lock().unwrap(),
        [
            pressed.clone(),
            GamepadState {
                buttons: pressed.buttons,
                ..half_trigger
            },
            neutral,
        ]
    );

    steering_lifecycle(focused, width);
    screen::set_frame_source(None);
    std::fs::remove_dir_all(config).unwrap();
}

fn steering_lifecycle(focused: Arc<AtomicBool>, width: Arc<AtomicU32>) {
    let states = Arc::new(Mutex::new(Vec::new()));
    let pad = || Pad::new(&states);
    let url = detector(12);
    let observation = || observe(&url, 500.0);
    let steer = |right| InstructionKind::GamepadSteer {
        left_x: Value::number(0.0),
        left_y: Value::number(-0.5),
        right_x: Value::number(right),
        right_y: Value::number(0.0),
        sticks: Default::default(),
    };
    let wait = |ms| InstructionKind::Wait(Value::number(ms));

    assert!(!run(pad(), vec![steer(0.5)], None, None));
    assert!(states.lock().unwrap().is_empty());
    assert!(run(
        pad(),
        vec![
            observation(),
            steer(0.5),
            wait(50.0),
            observation(),
            steer(-0.5),
            wait(40.0),
            observation(),
            steer(0.25),
            wait(50.0),
        ],
        Some(1000.0),
        None,
    ));
    let compact = |states: &[GamepadState]| {
        let mut changes = states.to_vec();
        changes.dedup();
        changes
    };
    let state = |right_x| GamepadState {
        left_y: -16384,
        right_x,
        ..GamepadState::default()
    };
    {
        let trace = std::mem::take(&mut *states.lock().unwrap());
        assert!(trace.len() > 9, "expected output between observations");
        assert_eq!(
            compact(&trace),
            [
                state(16384),
                state(-16384),
                state(8192),
                GamepadState::default()
            ],
        );
        println!("steering ticks: {}", trace.len() - 1);
    }

    assert!(run(
        Pad {
            delay_preparation: Some(Duration::from_millis(170)),
            ..pad()
        },
        vec![
            observation(),
            steer(0.5),
            observation(),
            steer(-0.5),
            wait(125.0)
        ],
        Some(1000.0),
        None,
    ));
    assert_eq!(
        compact(&std::mem::take(&mut *states.lock().unwrap())),
        [state(-16384), GamepadState::default()],
        "superseded steering reached submission",
    );

    let cue_url = detector(9);
    let cue_observation = || observe(&cue_url, 500.0);
    let neutral = GamepadState::default();
    let steering = state(16384);
    let resumed = state(-16384);
    let pulse = GamepadState {
        left_trigger: 512,
        ..neutral.clone()
    };
    assert!(run(
        pad(),
        vec![
            cue_observation(),
            steer(0.5),
            wait(30.0),
            cue_observation(),
            trigger(65.0),
            cue_observation(),
            steer(-0.5),
            wait(35.0),
        ],
        Some(1000.0),
        None,
    ));
    assert_eq!(
        compact(&std::mem::take(&mut *states.lock().unwrap())),
        [
            steering.clone(),
            pulse.clone(),
            neutral.clone(),
            resumed,
            neutral.clone()
        ],
    );
    assert!(run(
        Pad {
            delay_preparation: Some(Duration::from_millis(135)),
            ..pad()
        },
        vec![
            cue_observation(),
            steer(0.5),
            cue_observation(),
            trigger(185.0),
        ],
        Some(1000.0),
        None,
    ));
    assert_eq!(
        compact(&std::mem::take(&mut *states.lock().unwrap())),
        [pulse.clone(), neutral.clone()],
        "Steering superseded by the cue reached native submission",
    );
    assert!(!run(
        pad(),
        vec![
            cue_observation(),
            steer(0.5),
            wait(30.0),
            cue_observation(),
            trigger(50.0),
            steer(-0.5),
        ],
        Some(1000.0),
        None,
    ));
    assert_eq!(
        compact(&std::mem::take(&mut *states.lock().unwrap())),
        [steering.clone(), pulse, neutral.clone()],
        "Steering resumed without a new observation",
    );
    assert!(!run(
        Pad {
            delay_response: Some(Duration::from_millis(90)),
            ..pad()
        },
        vec![
            cue_observation(),
            steer(0.5),
            wait(30.0),
            cue_observation(),
            button(35.0),
            cue_observation(),
            steer(-0.5),
        ],
        Some(1000.0),
        None,
    ));
    assert_eq!(
        compact(&std::mem::take(&mut *states.lock().unwrap())),
        [steering, neutral],
        "The expired cue reached submission or restored steering",
    );

    let loses_focus = focused.clone();
    let geometry_changes = width.clone();
    for (on_apply, expected) in [
        (
            Box::new(move || loses_focus.store(false, Ordering::Release))
                as Box<dyn FnOnce() + Send>,
            "Observed window lost focus",
        ),
        (
            Box::new(move || geometry_changes.store(20, Ordering::Release)),
            "Observed window capture changed",
        ),
        (
            Box::new(|| blockwork_core::macros::debug::pause("")),
            "Controller steering paused",
        ),
    ] {
        blockwork_core::run_log::clear();
        assert!(!run(
            Pad {
                on_apply: Some(on_apply),
                ..pad()
            },
            vec![observation(), steer(0.5), wait(450.0)],
            Some(1000.0),
            None,
        ));
        blockwork_core::macros::debug::resume("");
        assert_eq!(
            compact(&std::mem::take(&mut *states.lock().unwrap())),
            [state(16384), GamepadState::default()],
        );
        let entries = blockwork_core::run_log::snapshot();
        let cleanup = entries
            .iter()
            .find(|entry| {
                entry.message.contains(expected) && entry.message.contains("acknowledged neutral")
            })
            .unwrap_or_else(|| panic!("Missing neutral for {expected}: {entries:?}"));
        println!("{}", cleanup.message);
        focused.store(true, Ordering::Release);
        width.store(16, Ordering::Release);
    }

    let stop = Arc::new(Mutex::new(true));
    let cancel = stop.clone();
    assert!(!run(
        Pad {
            on_apply: Some(Box::new(move || *cancel.lock().unwrap() = false)),
            ..pad()
        },
        vec![observation(), steer(0.5), wait(450.0)],
        Some(1000.0),
        Some(stop),
    ));
    assert_eq!(
        compact(&std::mem::take(&mut *states.lock().unwrap())),
        [state(16384), GamepadState::default()],
    );

    let stalled = detector_with_stall(2, Some(1));
    assert!(!run(
        pad(),
        vec![
            observe(&stalled, 150.0),
            steer(0.5),
            observe(&stalled, 150.0),
            steer(-0.5)
        ],
        Some(1000.0),
        None,
    ));
    assert_eq!(
        compact(&std::mem::take(&mut *states.lock().unwrap())),
        [state(16384), GamepadState::default()],
    );
    assert!(!run(
        Pad {
            stall_before_submission: true,
            ..pad()
        },
        vec![observation(), steer(0.5), wait(450.0)],
        Some(1000.0),
        None,
    ));
    assert_eq!(
        std::mem::take(&mut *states.lock().unwrap()),
        [GamepadState::default()],
        "log: {:?}",
        blockwork_core::run_log::snapshot(),
    );

    assert!(!run(
        pad(),
        vec![observation(), steer(0.5), wait(450.0)],
        Some(240.0),
        None,
    ));
    let until = Instant::now() + Duration::from_secs(1);
    while states.lock().unwrap().last() != Some(&GamepadState::default()) {
        assert!(
            Instant::now() < until,
            "expired controller scope did not neutralize"
        );
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(
        compact(&states.lock().unwrap()),
        [state(16384), GamepadState::default()]
    );
}
