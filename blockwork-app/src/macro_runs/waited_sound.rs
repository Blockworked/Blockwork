//! Exercise the named run and stop commands with an in-memory keyboard.

use super::*;
use blockwork_core::input::types::{Axis, Direction, InputToken, MacroButton, MacroKey};
use blockwork_core::input::value::Value;
use blockwork_core::macros::backend::InputBackend;
use blockwork_core::macros::{Instruction, InstructionKind as K, Macro};
use std::fs;
use std::path::Path;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

struct Keyboard(Arc<Mutex<Vec<(Direction, u128)>>>);

fn now() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_micros()
}

impl InputBackend for Keyboard {
    fn key(&mut self, key: MacroKey, dir: Direction) -> Result<(), String> {
        assert_eq!(key, MacroKey::Control);
        self.0.lock().unwrap().push((dir, now()));
        Ok(())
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

fn cue(name: &str, file: &str, wait: bool) -> Macro {
    let mut code = vec![];
    if name == "A" {
        code.push(Instruction::new(K::Token(InputToken::Key(
            Value::text("Control"),
            Direction::Press,
        ))));
    }
    let log = |message| Instruction::new(K::Log(Value::text(message)));
    let play = Instruction::new(K::PlaySound {
        path: Value::text(file),
        wait,
    });
    code.push(Instruction::new(K::TryCatch {
        body: vec![Instruction::new(K::Retry {
            count: Value::number(2.0),
            delay: Value::number(1.0),
            body: vec![log("attempt"), play].into(),
        })]
        .into(),
        catch_body: vec![log("caught")].into(),
    }));
    code.push(log("advanced"));
    Macro::new(name.into(), String::new(), code)
}

fn until(mut ready: impl FnMut() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(13);
    while !ready() {
        assert!(Instant::now() < deadline, "fixture timed out");
        std::thread::sleep(Duration::from_millis(1));
    }
}

fn voices() -> Vec<u32> {
    fs::read_to_string("voices")
        .unwrap_or_default()
        .lines()
        .map(|s| s.parse().unwrap())
        .collect()
}

fn live(pid: u32) -> bool {
    Path::new(&format!("/proc/{pid}")).exists()
}

#[test]
fn same_file() {
    fixture_player("same", "exec /bin/sleep 1", 3);
}

#[test]
fn nonzero_exit_reaches_retry_and_catch() {
    fixture_player("error", "exit 42", 2);
}

// Keep PATH and app settings local to the test process.
fn fixture_player(mode: &str, command: &str, attempts: usize) {
    use std::os::unix::fs::PermissionsExt;
    if blockwork_core::flatpak::is_flatpak() {
        return;
    }
    let dir = std::env::temp_dir().join(format!("waited-sound-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&dir).unwrap();
    let player = dir.join("pw-play");
    fs::write(&player, format!("#!/bin/sh\necho $$ >>voices\n{command}\n")).unwrap();
    fs::set_permissions(&player, fs::Permissions::from_mode(0o700)).unwrap();
    fs::write(dir.join("a.wav"), []).unwrap();
    let status = std::process::Command::new(std::env::current_exe().unwrap())
        .args([
            "--exact",
            "--ignored",
            "macro_runs::waited_sound::private_output",
        ])
        .current_dir(&dir)
        .env_clear()
        .env("PATH", &dir)
        .env("HOME", &dir)
        .env("BLOCKWORK_AUDIO_FIXTURE", mode)
        .status()
        .unwrap();
    let voices = fs::read_to_string(dir.join("voices"));
    fs::remove_dir_all(dir).unwrap();
    assert!(status.success());
    assert_eq!(voices.unwrap().lines().count(), attempts);
}

#[test]
#[ignore = "run with scripts/test-waited-sound.py or the same_file test"]
fn private_output() {
    let mode = std::env::var("BLOCKWORK_AUDIO_FIXTURE").unwrap();
    let dir = std::env::current_dir().unwrap();
    assert_eq!(std::env::var_os("PATH").unwrap(), dir);
    assert!(!blockwork_core::flatpak::is_flatpak());
    let same = mode == "same";
    let other = same || mode == "overlap";
    let error = mode == "error";
    let stop_a = !error && mode != "short";
    let backend = crate::Backend::for_tests(dir.join("settings"));
    let keys = Arc::new(Mutex::new(Vec::new()));
    let a = cue("A", "a.wav", true);
    let b = cue("B", if same { "a.wav" } else { "b.wav" }, true);
    let d = cue("D", if same { "a.wav" } else { "d.wav" }, false);
    {
        let mut state = backend.state.lock().unwrap();
        state.emulator = Some(Arc::new(Mutex::new(Keyboard(keys.clone()))));
        state.macros_list = vec![a.clone(), b.clone(), d.clone()];
    }
    let start = now();
    run_named(&backend.state, &backend.app, "A").unwrap();
    if other {
        if same {
            until(|| voices().len() == 1);
        }
        run_named(&backend.state, &backend.app, "B").unwrap();
        if same {
            until(|| voices().len() == 2);
        }
        run_named(&backend.state, &backend.app, "D").unwrap();
        if same {
            until(|| voices().len() == 3);
        }
        until(|| !running(&d.id));
    }
    if !same && stop_a {
        until(|| Path::new("stop").exists());
    }
    let stop = now();
    if stop_a {
        assert_eq!(stop_named(&backend.state, "A").unwrap(), 1);
        let _ = stop_named(&backend.state, "A").unwrap();
    }
    until(|| !running(&a.id));
    let ended = now();
    if other {
        assert!(running(&b.id));
        if same {
            let pids = voices();
            assert_eq!(pids.len(), 3);
            assert!(!live(pids[0]));
            assert!(live(pids[1]) && live(pids[2]));
            until(|| pids.iter().all(|&p| !live(p)));
        }
        until(|| !running(&b.id));
    }
    // Ended precedes variable persistence. Join while the test still owns the backend.
    let workers = std::mem::take(&mut backend.state.lock().unwrap().thread_pool);
    drop(workers);
    let log = run_log::snapshot();
    for m in [&a, &b, &d] {
        if m.id != a.id && !other {
            continue;
        }
        let entries: Vec<_> = log.iter().filter(|entry| entry.macro_id == m.id).collect();
        let count = |text| entries.iter().filter(|entry| entry.message == text).count();
        assert_eq!(count("advanced"), usize::from(m.id != a.id || !stop_a));
        assert_eq!(count("attempt"), if error { 2 } else { 1 });
        assert_eq!(count("caught"), usize::from(error));
        assert!(entries.iter().all(|e| e.level != run_log::Level::Error
            && (error
                || (!e.message.starts_with("Handled error")
                    && !e.message.starts_with("Attempt ")))));
        assert!(
            entries
                .iter()
                .any(|e| e.event == Some(run_log::RunEvent::Ended))
        );
    }
    let events = keys.lock().unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0].0, Direction::Press);
    assert_eq!(events[1].0, Direction::Release);
    assert!(events[1].1 <= ended);
    if stop_a {
        assert!(events[1].1 >= stop);
    }
    // Include zombies. Dropping a Child without collecting it must fail this test.
    for task in fs::read_dir("/proc/self/task").unwrap().flatten() {
        if let Ok(children) = fs::read_to_string(task.path().join("children")) {
            assert!(children.trim().is_empty(), "uncollected player: {children}");
        }
    }
    println!("TIMING {start} {stop} {} {ended}", events[1].1);
}
