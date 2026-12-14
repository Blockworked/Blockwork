//! Sends pointer and key events through KWin's fake input protocol, for
//! parity captures in a headless `kwin_wayland --virtual` session only.
//! Needs KWIN_WAYLAND_NO_PERMISSION_CHECKS=1. Steps, run in order:
//!   move X Y | click [X Y] | right [X Y] | down | up | key CODE | press CODE |
//!   release CODE | text TEXT | wait MS
//! `press` and `release` hold a key for chords, e.g. `press 29 key 44 release 29`.

use std::{thread::sleep, time::Duration};

use wayland_client::{
    Connection, Dispatch, QueueHandle,
    protocol::wl_registry::{self, WlRegistry},
};
use wayland_protocols_plasma::fake_input::client::org_kde_kwin_fake_input::OrgKdeKwinFakeInput as Fake;

const BTN_LEFT: u32 = 0x110;
const BTN_RIGHT: u32 = 0x111;

#[derive(Default)]
struct State {
    fake: Option<Fake>,
}

impl Dispatch<WlRegistry, ()> for State {
    fn event(
        state: &mut Self,
        registry: &WlRegistry,
        event: wl_registry::Event,
        _: &(),
        _: &Connection,
        qh: &QueueHandle<Self>,
    ) {
        if let wl_registry::Event::Global {
            name,
            interface,
            version,
        } = event
            && interface == "org_kde_kwin_fake_input"
        {
            state.fake = Some(registry.bind(name, version.min(4), qh, ()));
        }
    }
}

impl Dispatch<Fake, ()> for State {
    fn event(
        _: &mut Self,
        _: &Fake,
        _: <Fake as wayland_client::Proxy>::Event,
        _: &(),
        _: &Connection,
        _: &QueueHandle<Self>,
    ) {
    }
}

/// Evdev key codes for the characters `text` types (US layout).
fn key_for(c: char) -> Option<(u32, bool)> {
    const ROW: &str = "1234567890";
    const LETTERS: &str = "qwertyuiopasdfghjklzxcvbnm";
    const CODES: [u32; 26] = [
        16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 30, 31, 32, 33, 34, 35, 36, 37, 38, 44, 45, 46, 47,
        48, 49, 50,
    ];
    if let Some(i) = ROW.find(c) {
        return Some((2 + i as u32, false));
    }
    if let Some(i) = LETTERS.find(c.to_ascii_lowercase()) {
        return Some((CODES[i], c.is_ascii_uppercase()));
    }
    match c {
        ' ' => Some((57, false)),
        '*' => Some((9, true)),
        '-' => Some((12, false)),
        '.' => Some((52, false)),
        ',' => Some((51, false)),
        '/' => Some((53, false)),
        _ => None,
    }
}

fn main() {
    let conn = Connection::connect_to_env().expect("no Wayland display");
    let mut queue = conn.new_event_queue();
    let qh = queue.handle();
    conn.display().get_registry(&qh, ());
    let mut state = State::default();
    queue.roundtrip(&mut state).expect("roundtrip");
    let fake = state
        .fake
        .clone()
        .expect("the compositor has no fake input");
    fake.authenticate("parity".into(), "parity captures".into());
    let flush = |queue: &mut wayland_client::EventQueue<State>, state: &mut State| {
        queue.roundtrip(state).expect("roundtrip");
        sleep(Duration::from_millis(60));
    };
    let args: Vec<String> = std::env::args().skip(1).collect();
    // KWin adds a virtual device on authentication. Sending a dead key in
    // the same batch can start composition on a keyboard GPUI then replaces
    // on seat.capabilities. A roundtrip syncs KWin, not the other clients,
    // so give them time to bind the new keyboard and receive its keymap.
    queue
        .roundtrip(&mut state)
        .expect("authenticate fake input");
    sleep(Duration::from_millis(500));
    let mut i = 0;
    let num = |i: usize| -> f64 { args[i].parse().expect("a number") };
    while i < args.len() {
        match args[i].as_str() {
            "move" => {
                fake.pointer_motion_absolute(num(i + 1), num(i + 2));
                i += 3;
            }
            step @ ("click" | "right") => {
                if args.get(i + 1).is_some_and(|a| a.parse::<f64>().is_ok()) {
                    fake.pointer_motion_absolute(num(i + 1), num(i + 2));
                    flush(&mut queue, &mut state);
                    i += 2;
                }
                let button = if step == "click" { BTN_LEFT } else { BTN_RIGHT };
                fake.button(button, 1);
                flush(&mut queue, &mut state);
                fake.button(button, 0);
                i += 1;
            }
            // A held left button, for drags.
            step @ ("down" | "up") => {
                fake.button(BTN_LEFT, u32::from(step == "down"));
                i += 1;
            }
            "key" => {
                let code: u32 = args[i + 1].parse().expect("a key code");
                fake.keyboard_key(code, 1);
                flush(&mut queue, &mut state);
                fake.keyboard_key(code, 0);
                i += 2;
            }
            step @ ("press" | "release") => {
                let code: u32 = args[i + 1].parse().expect("a key code");
                fake.keyboard_key(code, u32::from(step == "press"));
                i += 2;
            }
            "text" => {
                for c in args[i + 1].chars() {
                    let (code, shift) = key_for(c).unwrap_or_else(|| panic!("cannot type {c:?}"));
                    if shift {
                        fake.keyboard_key(42, 1);
                    }
                    fake.keyboard_key(code, 1);
                    flush(&mut queue, &mut state);
                    fake.keyboard_key(code, 0);
                    if shift {
                        fake.keyboard_key(42, 0);
                    }
                    flush(&mut queue, &mut state);
                }
                i += 2;
            }
            "wait" => {
                sleep(Duration::from_millis(num(i + 1) as u64));
                i += 2;
            }
            other => panic!("unknown step {other}"),
        }
        flush(&mut queue, &mut state);
    }
}
