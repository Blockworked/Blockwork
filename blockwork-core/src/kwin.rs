//! KWin (KDE Plasma) over D-Bus: a shared session connection, plus short
//! KWin scripts for window state kdotool doesn't expose.

use crate::backoff::Backoff;
use std::process::Output;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;
use zbus::blocking::Connection;

const PATH: &str = "/com/blockworked/Blockwork/KWin";
const INTERFACE: &str = "com.blockworked.Blockwork.KWin";
const NO_REPLY: &str = "KWin didn't answer the script";

/// Where scripts send their answer, via `callDBus`.
struct Listener(Sender<(String, String)>);

#[zbus::interface(name = "com.blockworked.Blockwork.KWin")]
impl Listener {
    fn reply(&self, token: String, text: String) {
        let _ = self.0.send((token, text));
    }
}

struct Bus {
    connection: Connection,
    replies: Mutex<Receiver<(String, String)>>,
}

fn bus() -> Result<&'static Bus, String> {
    static BUS: OnceLock<Result<Bus, String>> = OnceLock::new();
    BUS.get_or_init(|| {
        // Receive script replies even while the caller waits on the script lock.
        let runtime = crate::dbus::handle().ok_or("couldn't start the D-Bus runtime")?;
        let _runtime = runtime.enter();
        let connection = Connection::session().map_err(|e| format!("no session bus: {e}"))?;
        let (tx, rx) = channel();
        connection
            .object_server()
            .at(PATH, Listener(tx))
            .map_err(|e| e.to_string())?;
        Ok(Bus {
            connection,
            replies: Mutex::new(rx),
        })
    })
    .as_ref()
    .map_err(Clone::clone)
}

/// The session bus, shared so each call skips the connection handshake.
pub fn connection() -> Result<&'static Connection, String> {
    bus().map(|b| &b.connection)
}

/// Set when a script went unanswered (not KWin, or an older one), so calls
/// fail fast for a while instead of waiting out the timeout each time. A
/// KWin that was only restarting gets used again once the wait is over.
static NO_SCRIPTS: Backoff = Backoff::new(Duration::from_secs(30));

// KWin can reuse a D-Bus script path while another script is still loaded.
static SCRIPT_LOCK: Mutex<()> = Mutex::new(());

pub(crate) fn kdotool(args: &[&str]) -> std::io::Result<Output> {
    let _guard = SCRIPT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    crate::flatpak::host_command("kdotool").args(args).output()
}

/// Runs a KWin script and returns the text it passes to `reply(text)`.
pub fn script(body: &str) -> Result<String, String> {
    call_script(body, false)
}

/// A read-only script can be repeated if KWin accepted the call but didn't answer.
pub(crate) fn query(body: &str) -> Result<String, String> {
    call_script(body, true)
}

fn call_script(body: &str, read_only: bool) -> Result<String, String> {
    let _guard = SCRIPT_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    if NO_SCRIPTS.waiting() {
        return Err("KWin scripts aren't available".into());
    }
    let bus = bus()?;
    let replies = bus.replies.lock().unwrap_or_else(|e| e.into_inner());
    while replies.try_recv().is_ok() {}
    let sender = bus
        .connection
        .unique_name()
        .ok_or("no D-Bus name")?
        .to_string();
    // Under the user's cache dir, so KWin can read it from a Flatpak too.
    let dir = dirs::cache_dir()
        .ok_or("no cache directory")?
        .join("blockwork");
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    let mut attempt = 0;
    let result = loop {
        let token = uuid::Uuid::new_v4().simple().to_string();
        let source = format!(
            "function reply(text) {{ callDBus({}, {}, {}, \"Reply\", {}, String(text)); }}\n{body}\n",
            js_string(&sender),
            js_string(PATH),
            js_string(INTERFACE),
            js_string(&token)
        );
        let file = dir.join(format!("kwin-{token}.js"));
        std::fs::write(&file, source).map_err(|e| e.to_string())?;
        let plugin = format!("blockwork-{token}");
        let result = run(bus, &file, &plugin, &token, &replies);
        unload(bus, &plugin);
        let _ = std::fs::remove_file(&file);
        // An external kdotool can still remove the path before run reaches KWin.
        let retry = read_only
            && result.as_ref().is_err_and(|err| {
                script_path_disappeared(err)
                    || matches!(err, zbus::Error::Failure(reason) if reason == NO_REPLY)
            });
        if attempt == 2 || !retry {
            break result;
        }
        attempt += 1;
        std::thread::sleep(Duration::from_millis(10));
    };
    match result {
        Ok(reply) => {
            NO_SCRIPTS.succeeded();
            Ok(reply)
        }
        Err(error) => {
            if !script_path_disappeared(&error) {
                NO_SCRIPTS.failed();
            }
            Err(format!("couldn't run a KWin script: {error}"))
        }
    }
}

fn unload(bus: &Bus, plugin: &str) {
    let call = |method| {
        bus.connection.call_method(
            Some("org.kde.KWin"),
            "/Scripting",
            Some("org.kde.kwin.Scripting"),
            method,
            &(plugin,),
        )
    };
    if call("unloadScript").is_err() {
        return;
    }
    // KWin deletes the script after replying. Wait before releasing its slot.
    for _ in 0..5 {
        let loaded = call("isScriptLoaded")
            .and_then(|reply| reply.body().deserialize::<bool>())
            .unwrap_or(false);
        if !loaded {
            break;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn script_path_disappeared(error: &zbus::Error) -> bool {
    matches!(error, zbus::Error::MethodError(name, Some(message), _)
        if name.as_str() == "org.freedesktop.DBus.Error.UnknownObject"
            && message.contains("/Scripting/Script"))
}

fn run(
    bus: &Bus,
    file: &std::path::Path,
    plugin: &str,
    token: &str,
    replies: &Receiver<(String, String)>,
) -> Result<String, zbus::Error> {
    let id: i32 = bus
        .connection
        .call_method(
            Some("org.kde.KWin"),
            "/Scripting",
            Some("org.kde.kwin.Scripting"),
            "loadScript",
            &(file.to_string_lossy().as_ref(), plugin),
        )?
        .body()
        .deserialize()?;
    if id < 0 {
        return Err(zbus::Error::Failure("KWin wouldn't load the script".into()));
    }
    bus.connection.call_method(
        Some("org.kde.KWin"),
        format!("/Scripting/Script{id}").as_str(),
        Some("org.kde.kwin.Script"),
        "run",
        &(),
    )?;
    loop {
        match replies.recv_timeout(Duration::from_secs(1)) {
            Ok((t, text)) if t == token => return Ok(text),
            Ok(_) => continue,
            Err(_) => return Err(zbus::Error::Failure(NO_REPLY.into())),
        }
    }
}

/// A JS string literal (JSON's is valid JS).
pub fn js_string(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    #[test]
    fn connects_from_plain_threads() {
        // Panicked here when the daemon's tray switched zbus to Tokio.
        std::thread::spawn(|| {
            let _ = super::connection();
        })
        .join()
        .unwrap();
    }
}
