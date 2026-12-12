//! Shows macro dialogs by starting `blockwork --prompt`, which reads the
//! request on stdin and prints the answer, so they work with the editor closed.
//! A window prints a line per button click before its answer.

use blockwork_app::prompt::{Reply, Request, Updates};
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::{Arc, mpsc};
use std::time::Duration;

pub(crate) fn install() {
    blockwork_app::prompt::set_live_handler(Arc::new(show));
}

/// The program that shows dialogs: `BLOCKWORK_PROMPT_EXE`, else the GPUI
/// frontend next to the daemon when `BLOCKWORK_PROMPT_UI=gpui` or when it is
/// the only one installed, else the Qt app.
fn prompt_program() -> Option<PathBuf> {
    let gpui = std::env::current_exe()
        .ok()
        .map(|exe| exe.with_file_name(format!("blockwork-gpui{}", std::env::consts::EXE_SUFFIX)));
    choose_program(
        std::env::var_os("BLOCKWORK_PROMPT_EXE").map(PathBuf::from),
        std::env::var("BLOCKWORK_PROMPT_UI").ok().as_deref(),
        crate::server::ui_program(),
        gpui,
        |path| path.is_file(),
    )
}

fn choose_program(
    exe: Option<PathBuf>,
    ui: Option<&str>,
    qt: Option<PathBuf>,
    gpui: Option<PathBuf>,
    exists: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    if let Some(exe) = exe.filter(|exe| !exe.as_os_str().is_empty()) {
        return Some(exe);
    }
    if ui == Some("gpui") {
        return gpui.or(qt);
    }
    match (qt, gpui) {
        (Some(qt), Some(gpui)) if !exists(&qt) && exists(&gpui) => Some(gpui),
        (qt, gpui) => qt.or(gpui),
    }
}

fn show(
    request: &Request,
    stopped: &dyn Fn() -> bool,
    on_event: &dyn Fn(&Reply),
    updates: &Updates<'_>,
) -> Result<Reply, String> {
    let program = prompt_program().ok_or("can't find the Blockwork window program")?;
    let mut child = Command::new(&program)
        .arg("--prompt")
        .env(
            "BLOCKWORK_PROMPT_PARENT_PID",
            std::process::id().to_string(),
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|e| format!("couldn't open the dialog: {e}"))?;
    let mut request = request.clone();
    request.language = blockwork_app::ui_language();
    request.animation_speed = Some(blockwork_app::animation_speed());
    let live = request.live;
    let (commands, pending) = mpsc::sync_channel::<serde_json::Value>(1);
    if let Some(mut stdin) = child.stdin.take() {
        std::thread::spawn(move || {
            if writeln!(stdin, "{}", serde_json::json!(request)).is_ok() && live {
                for patch in pending {
                    if writeln!(stdin, "{patch}").is_err() {
                        break;
                    }
                }
            }
        });
    }
    let (tx, rx) = mpsc::channel();
    if let Some(stdout) = child.stdout.take() {
        std::thread::spawn(move || {
            for line in std::io::BufReader::new(stdout).lines() {
                let Ok(line) = line else { break };
                if let Ok(reply) = serde_json::from_str::<Reply>(line.trim()) {
                    let _ = tx.send(reply);
                }
            }
        });
    }
    let mut unsent = None;
    let mut last_poll = std::time::Instant::now();
    loop {
        if stopped() {
            let _ = child.kill();
            let _ = child.wait();
            return Err("stopped".into());
        }
        match rx.recv_timeout(Duration::from_millis(25)) {
            Ok(reply) if matches!(reply.answer.as_str(), "click" | "change") => on_event(&reply),
            Ok(reply) => {
                drop(commands);
                let _ = child.wait();
                return Ok(reply);
            }
            Err(mpsc::RecvTimeoutError::Disconnected) => {
                let _ = child.wait();
                return Err("the dialog closed without an answer".into());
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
        }
        if !live || last_poll.elapsed() < Duration::from_millis(40) {
            continue;
        }
        last_poll = std::time::Instant::now();
        if let Some(patch) = unsent.take().or_else(updates)
            && let Err(mpsc::TrySendError::Full(patch)) = commands.try_send(patch)
        {
            unsent = Some(patch);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dialogs_use_qt_unless_told_or_it_is_missing() {
        let qt = Some(PathBuf::from("/b/blockwork"));
        let gpui = Some(PathBuf::from("/b/blockwork-gpui"));
        let all = |_: &Path| true;
        let pick = |exe: Option<&str>, ui, exists: &dyn Fn(&Path) -> bool| {
            choose_program(exe.map(PathBuf::from), ui, qt.clone(), gpui.clone(), exists)
        };
        assert_eq!(pick(None, None, &all), qt);
        assert_eq!(pick(None, Some("qt"), &all), qt);
        assert_eq!(pick(None, Some("gpui"), &all), gpui);
        assert_eq!(pick(Some("/x/p"), Some("gpui"), &all), Some("/x/p".into()));
        assert_eq!(pick(Some(""), None, &all), qt);
        let only_gpui = |p: &Path| p.ends_with("blockwork-gpui");
        assert_eq!(pick(None, None, &only_gpui), gpui);
        assert_eq!(pick(None, None, &|_: &Path| false), qt);
    }
}
