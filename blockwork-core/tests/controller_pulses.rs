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
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::{Duration, Instant};

struct Window(Arc<AtomicBool>);
impl FrameSource for Window {
    fn shot(&self) -> Result<Shot, String> {
        Ok(Shot {
            image: Image::new(16, 16),
            origin: (0.0, 0.0),
            scale: 1.0,
            captured: Instant::now(),
        })
    }

    fn focused(&self) -> Result<bool, String> {
        Ok(self.0.load(Ordering::Acquire))
    }
}

struct Pad {
    states: Arc<Mutex<Vec<GamepadState>>>,
    on_apply: Option<Box<dyn FnOnce() + Send>>,
    stall_before_submission: bool,
}

impl InputBackend for Pad {
    fn ensure_gamepad_support(&mut self) -> Result<(), String> {
        Ok(())
    }

    fn gamepad_state(&mut self, state: &GamepadState) -> Result<(), String> {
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
        variable: "observation".into(),
        region: String::new(),
    }
}

fn button(duration: f64) -> InstructionKind {
    InstructionKind::GamepadButtonPulse {
        button: GamepadButton::South,
        duration: Value::number(duration),
        guard_observation: true,
    }
}

fn trigger(duration: f64) -> InstructionKind {
    InstructionKind::GamepadTriggerPulse {
        left: true,
        amount: Value::number(0.5),
        duration: Value::number(duration),
        guard_observation: true,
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
            body,
        })];
    }
    runner::run_instructions(body, Arc::new(Mutex::new(pad)), stop, 1.0, vars.clone());
    vars.lock().unwrap().get("after") == Some(&Evaluated::Number(1.0))
}

fn detector(requests: usize) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for stream in listener.incoming().take(requests) {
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
            stream.get_mut().write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n[]",
            ).unwrap();
        }
    });
    url
}

#[test]
fn timed_pulses_observe_then_apply_and_release_each_control() {
    use blockwork_core::config::{set_config_dir_override, update_settings};

    let config =
        std::env::temp_dir().join(format!("blockwork-pulse-test-{}", uuid::Uuid::new_v4()));
    set_config_dir_override(config.clone());
    update_settings(|settings| settings.virtual_gamepad_enabled = Some(true));
    let focused = Arc::new(AtomicBool::new(true));
    screen::set_frame_source(Some(Arc::new(Window(focused.clone()))));
    let states = Arc::new(Mutex::new(Vec::new()));
    let pad = || Pad {
        states: states.clone(),
        on_apply: None,
        stall_before_submission: false,
    };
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
    };

    assert!(run(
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
    ));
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
    assert_eq!(*states.lock().unwrap(), [neutral.clone()]);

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

    screen::set_frame_source(None);
    std::fs::remove_dir_all(config).unwrap();
}
