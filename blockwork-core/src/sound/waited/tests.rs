use super::*;
use std::cell::{Cell, RefCell};
use std::os::unix::process::ExitStatusExt;

struct Voice<'a> {
    log: &'a RefCell<Vec<&'static str>>,
    polls: std::vec::IntoIter<io::Result<Option<ExitStatus>>>,
    deny_stop: bool,
}

impl Player for Voice<'_> {
    fn status(&mut self) -> io::Result<Option<ExitStatus>> {
        let status = self.polls.next().expect("polled after exit");
        self.log.borrow_mut().push(match status {
            Ok(Some(_)) => "reaped",
            Ok(None) => "running",
            Err(_) => "unknown",
        });
        status
    }

    fn terminate(&mut self) -> io::Result<()> {
        self.log.borrow_mut().push("stop");
        if self.deny_stop {
            Err(io::ErrorKind::PermissionDenied.into())
        } else {
            Ok(())
        }
    }
}

fn exit(code: i32) -> io::Result<Option<ExitStatus>> {
    Ok(Some(ExitStatus::from_raw(code << 8)))
}

#[test]
fn stop_before_launch_or_during_failed_launch_skips_fallback() {
    for stop_after in 0..=imp::PLAYERS.len() {
        let attempts = Cell::new(0);
        let result = play_with::<Voice>(
            "cue.wav",
            || attempts.get() == stop_after,
            |_| {
                attempts.set(attempts.get() + 1);
                Err(io::ErrorKind::NotFound.into())
            },
        );
        assert_eq!(result, Ok(Playback::Cancelled));
        assert_eq!(attempts.get(), stop_after);
    }
}

#[test]
fn stop_during_spawn_retains_the_voice_even_when_termination_fails() {
    for deny_stop in [false, true] {
        let log = RefCell::default();
        let stopped = Cell::new(false);
        let result = play_with(
            "cue.wav",
            || stopped.get(),
            |name| {
                assert_eq!(name, "pw-play");
                stopped.set(true);
                Ok(Voice {
                    log: &log,
                    polls: vec![Ok(None), Ok(None), exit(1)].into_iter(),
                    deny_stop,
                })
            },
        );
        assert_eq!(result, Ok(Playback::Cancelled));
        assert_eq!(*log.borrow(), ["running", "stop", "running", "reaped"]);
    }
}

#[test]
fn stop_and_exit_in_one_poll_only_reap() {
    for code in [0, 1] {
        let log = RefCell::new(Vec::new());
        let result = play_with(
            "cue.wav",
            || !log.borrow().is_empty(),
            |_| {
                Ok(Voice {
                    log: &log,
                    polls: vec![exit(code)].into_iter(),
                    deny_stop: false,
                })
            },
        );
        assert_eq!(result, Ok(Playback::Cancelled));
        assert_eq!(*log.borrow(), ["reaped"]);
    }
}

#[test]
fn only_launch_errors_try_the_next_player() {
    for code in [None, Some(0), Some(1)] {
        let mut attempts = Vec::new();
        let log = RefCell::default();
        let result = play_with(
            "cue.wav",
            || false,
            |name| {
                attempts.push(name.to_string());
                match (name, code) {
                    ("paplay", Some(code)) => Ok(Voice {
                        log: &log,
                        polls: vec![exit(code)].into_iter(),
                        deny_stop: false,
                    }),
                    _ => Err(io::ErrorKind::NotFound.into()),
                }
            },
        );
        if code.is_none() {
            assert_eq!(attempts, imp::PLAYERS);
            assert_eq!(result, Err(imp::NO_PLAYER.into()));
        } else {
            assert_eq!(attempts, ["pw-play", "paplay"]);
            assert_eq!(*log.borrow(), ["reaped"]);
            if code == Some(0) {
                assert_eq!(result, Ok(Playback::Complete));
            } else {
                assert_eq!(result, Err("paplay couldn't play cue.wav".into()));
            }
        }
    }
}

#[test]
fn unknown_status_keeps_cleanup_owned_without_signalling_an_unconfirmed_pid() {
    let log = RefCell::new(Vec::new());
    let result = play_with(
        "cue.wav",
        || !log.borrow().is_empty(),
        |_| {
            Ok(Voice {
                log: &log,
                polls: vec![Err(io::Error::other("probe failed")), exit(0)].into_iter(),
                deny_stop: false,
            })
        },
    );
    assert_eq!(result, Ok(Playback::Cancelled));
    assert_eq!(*log.borrow(), ["unknown", "reaped"]);
}

#[test]
fn losing_child_status_is_an_error_and_never_signals_a_reused_pid() {
    let log = RefCell::default();
    let result = play_with(
        "cue.wav",
        || false,
        |_| {
            Ok(Voice {
                log: &log,
                polls: vec![Err(io::Error::from_raw_os_error(libc::ECHILD))].into_iter(),
                deny_stop: false,
            })
        },
    );
    assert!(result.unwrap_err().contains("Couldn't wait for pw-play"));
    assert_eq!(*log.borrow(), ["unknown"]);
}
