//! Own the direct Linux player until the OS has collected it.

use super::{Playback, imp};
use std::io;
use std::path::Path;
use std::process::{Child, ExitStatus};
use std::time::Duration;

const POLL: Duration = Duration::from_millis(10);

trait Player {
    fn status(&mut self) -> io::Result<Option<ExitStatus>>;
    fn terminate(&mut self) -> io::Result<()>;
}

impl Player for Child {
    fn status(&mut self) -> io::Result<Option<ExitStatus>> {
        self.try_wait()
    }

    fn terminate(&mut self) -> io::Result<()> {
        self.kill()
    }
}

pub(super) fn play(path: &Path, stopped: impl Fn() -> bool) -> Result<Playback, String> {
    let path = path.to_string_lossy();
    play_with(&path, stopped, |name| imp::command(name, &path).spawn())
}

fn play_with<P: Player>(
    path: &str,
    stopped: impl Fn() -> bool,
    mut spawn: impl FnMut(&str) -> io::Result<P>,
) -> Result<Playback, String> {
    for name in imp::PLAYERS {
        if stopped() {
            return Ok(Playback::Cancelled);
        }
        if let Ok(child) = spawn(name) {
            return wait_for_player(name, path, child, stopped);
        }
    }
    if stopped() {
        Ok(Playback::Cancelled)
    } else {
        Err(imp::NO_PLAYER.into())
    }
}

fn wait_for_player(
    name: &str,
    path: &str,
    mut child: impl Player,
    stopped: impl Fn() -> bool,
) -> Result<Playback, String> {
    let mut cancelled = false;
    let mut sent = false;
    let mut failure = None;
    loop {
        // Collect an exited child before considering a signal. Stop wins a tie.
        let status = child.status();
        cancelled |= stopped();
        match status {
            Ok(Some(status)) => {
                return if cancelled {
                    Ok(Playback::Cancelled)
                } else if let Some(error) = failure {
                    Err(error)
                } else if status.success() {
                    Ok(Playback::Complete)
                } else {
                    Err(format!("{name} couldn't play {path}"))
                };
            }
            Ok(None) if cancelled && !sent => {
                sent = true;
                if let Err(err) = child.terminate() {
                    tracing::warn!("Couldn't stop {name}, waiting for it to exit: {err}");
                }
            }
            Ok(None) => {}
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => {
                // Without a waitable child the PID could already belong to someone else.
                if err.raw_os_error() == Some(libc::ECHILD) {
                    tracing::warn!("Lost the exit status of {name}: {err}");
                    return if cancelled {
                        Ok(Playback::Cancelled)
                    } else {
                        Err(format!("Couldn't wait for {name}: {err}"))
                    };
                }
                if failure.is_none() {
                    tracing::warn!("Couldn't check {name}, cleanup still pending: {err}");
                    failure = Some(format!("Couldn't wait for {name}: {err}"));
                }
            }
        }
        std::thread::sleep(POLL);
    }
}

#[cfg(test)]
mod tests;
