use crate::state::{AppEntryDto, StateDto};
use blockwork_core::macros::trace::ActiveBlock;
use blockwork_protocol::{ClientMessage, DaemonMessage, DaemonMessageKind, encode};
use serde::{Deserialize, de::DeserializeOwned};
use serde_json::{Value, value::RawValue};
use std::io;
use std::marker::PhantomData;
use std::sync::mpsc;
use std::time::{Duration, Instant};
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt, BufReader};

const SPAWN_TIMEOUT: Duration = Duration::from_secs(10);
const DAEMON_ARG: &str = "--daemon";

pub enum Request {
    Invoke {
        command: String,
        args: Value,
    },
    FetchApps,
    /// Sample-evaluates a value block; answered by [`Event::Preview`] with the same `key`.
    Preview {
        key: String,
        value: Value,
    },
    /// Runs a command and answers with [`Event::Reply`] tagged with `key`.
    Call {
        key: String,
        command: String,
        args: Value,
    },
}

/// A wire snapshot exposed as JSON to Qt and decoded on demand by Rust hosts.
pub struct Payload<T> {
    raw: Box<RawValue>,
    data: PhantomData<T>,
}

impl<T: DeserializeOwned> Payload<T> {
    fn new(raw: Box<RawValue>) -> Self {
        Self {
            raw,
            data: PhantomData,
        }
    }

    fn from_value(value: Value) -> Self {
        Self::new(serde_json::value::to_raw_value(&value).expect("JSON value serializes"))
    }

    pub fn json(&self) -> &str {
        self.raw.get()
    }

    pub fn decode(&self) -> serde_json::Result<T> {
        serde_json::from_str(self.json())
    }
}

pub struct Reply {
    pub key: String,
    /// Absent when the request was rejected locally before being sent.
    pub data: Option<Value>,
    pub error: Option<String>,
}

impl Reply {
    pub fn decode<'a, T: Deserialize<'a>>(&'a self) -> serde_json::Result<T> {
        T::deserialize(self.data.as_ref().unwrap_or(&Value::Null))
    }
}

pub enum Event {
    Connected,
    State(Payload<StateDto>),
    Error(String),
    Focus,
    Quit,
    Apps(Payload<Vec<AppEntryDto>>),
    AppsError(String),
    Preview {
        key: String,
        text: String,
        error: bool,
    },
    Trace(Payload<Vec<ActiveBlock>>),
    Reply(Reply),
}

/// Wakes the UI thread to read new events.
pub type Wake = std::sync::Arc<dyn Fn() + Send + Sync>;

/// Sends events to the UI and wakes it.
pub struct EventSink {
    tx: mpsc::Sender<Event>,
    wake: Wake,
}

impl EventSink {
    pub fn new(tx: mpsc::Sender<Event>, wake: Wake) -> Self {
        Self { tx, wake }
    }

    pub fn send(&self, event: Event) -> Result<(), mpsc::SendError<Event>> {
        let sent = self.tx.send(event);
        (self.wake)();
        sent
    }
}

pub fn spawn(requests: tokio::sync::mpsc::UnboundedReceiver<Request>, events: EventSink) {
    std::thread::Builder::new()
        .name("blockwork-client-ipc".into())
        .spawn(move || {
            let runtime = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .expect("failed to start UI IPC runtime");
            let result = runtime.block_on(async {
                let connection = connect_or_spawn(false).await?;
                run(connection, requests, &events).await
            });
            if let Err(error) = result {
                let _ = events.send(Event::Error(error.to_string()));
                let _ = events.send(Event::Quit);
            }
        })
        .expect("failed to start UI IPC thread");
}

async fn run(
    connection: impl AsyncRead + AsyncWrite + Unpin,
    mut requests: tokio::sync::mpsc::UnboundedReceiver<Request>,
    events: &EventSink,
) -> io::Result<()> {
    let (reader, mut writer) = tokio::io::split(connection);
    let mut reader = BufReader::new(reader);
    writer
        .write_all(encode(&ClientMessage::Hello).as_bytes())
        .await?;

    let line = tokio::time::timeout(
        blockwork_protocol::HANDSHAKE_TIMEOUT,
        blockwork_protocol::read_line(&mut reader),
    )
    .await??
    .ok_or_else(|| io::Error::other("daemon closed during handshake"))?;
    let hello: DaemonMessage = serde_json::from_str(&line).map_err(io::Error::other)?;
    if hello.kind != DaemonMessageKind::Hello || hello.accepted != Some(true) {
        return Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "another Blockwork window is already open",
        ));
    }
    let _ = events.send(Event::Connected);
    let mut next_id = 1_u64;
    let mut pending_apps_id: Option<u64> = None;
    let mut pending_previews: std::collections::HashMap<u64, String> = Default::default();
    let mut pending_calls: std::collections::HashMap<u64, String> = Default::default();

    loop {
        tokio::select! {
            request = requests.recv() => {
                let Some(request) = request else { return Ok(()) };
                match request {
                    Request::Invoke { command, args } => {
                        let line = encode(&ClientMessage::Call { id: next_id, cmd: command, args });
                        next_id = next_id.wrapping_add(1);
                        if line.len() > blockwork_protocol::MAX_MESSAGE_BYTES {
                            let _ = events.send(Event::Error("command is too large".into()));
                            continue;
                        }
                        writer.write_all(line.as_bytes()).await?;
                    }
                    Request::Preview { key, value } => {
                        let id = next_id;
                        next_id = next_id.wrapping_add(1);
                        let line = encode(&ClientMessage::Call {
                            id,
                            cmd: "preview_value".to_owned(),
                            args: serde_json::json!({ "value": value }),
                        });
                        if line.len() > blockwork_protocol::MAX_MESSAGE_BYTES {
                            let _ = events.send(Event::Preview { key, text: "too large".into(), error: true });
                            continue;
                        }
                        pending_previews.insert(id, key);
                        writer.write_all(line.as_bytes()).await?;
                    }
                    Request::Call { key, command, args } => {
                        let id = next_id;
                        next_id = next_id.wrapping_add(1);
                        let line = encode(&ClientMessage::Call { id, cmd: command, args });
                        if line.len() > blockwork_protocol::MAX_MESSAGE_BYTES {
                            let _ = events.send(Event::Reply(Reply { key, data: None, error: Some("command is too large".into()) }));
                            continue;
                        }
                        pending_calls.insert(id, key);
                        writer.write_all(line.as_bytes()).await?;
                    }
                    Request::FetchApps => {
                        let id = next_id;
                        next_id = next_id.wrapping_add(1);
                        let line = encode(&ClientMessage::Call {
                            id,
                            cmd: "list_installed_apps".to_owned(),
                            args: serde_json::Value::Object(Default::default()),
                        });
                        if line.len() > blockwork_protocol::MAX_MESSAGE_BYTES {
                            let _ = events.send(Event::AppsError("command is too large".into()));
                            continue;
                        }
                        pending_apps_id = Some(id);
                        eprintln!("[blockwork-client] requesting installed apps (id {id})");
                        writer.write_all(line.as_bytes()).await?;
                    }
                }
            }
            line = blockwork_protocol::read_line(&mut reader) => {
                let Some(line) = line? else { return Err(io::Error::other("daemon disconnected")) };
                let message: DaemonMessage = match serde_json::from_str(&line) {
                    Ok(message) => message,
                    Err(error) => {
                        let _ = events.send(Event::Error(format!("invalid daemon message: {error}")));
                        continue;
                    }
                };
                match message.kind {
                    DaemonMessageKind::State => {
                        if let Some(payload) = message.payload {
                            let _ = events.send(Event::State(Payload::new(payload.to_owned())));
                        }
                    }
                    DaemonMessageKind::Reply => {
                        if let Some(key) = message.id.and_then(|id| pending_calls.remove(&id)) {
                            let _ = events.send(Event::Reply(Reply {
                                key, data: Some(message.data.unwrap_or(Value::Null)), error: message.error,
                            }));
                        } else if let Some(key) = message.id.and_then(|id| pending_previews.remove(&id)) {
                            let event = match (message.error, message.data) {
                                (Some(error), _) => Event::Preview { key, text: error, error: true },
                                (None, Some(Value::String(text))) => Event::Preview { key, text, error: false },
                                (None, Some(other)) => Event::Preview { key, text: other.to_string(), error: false },
                                (None, None) => Event::Preview { key, text: String::new(), error: false },
                            };
                            let _ = events.send(event);
                        } else if pending_apps_id.is_some_and(|pending| message.id == Some(pending)) {
                            pending_apps_id = None;
                            if let Some(error) = message.error {
                                eprintln!("[blockwork-client] installed apps request failed: {error}");
                                let _ = events.send(Event::AppsError(error));
                            } else if let Some(data) = message.data {
                                let payload = Payload::from_value(data);
                                eprintln!("[blockwork-client] installed apps reply: {} bytes", payload.json().len());
                                let _ = events.send(Event::Apps(payload));
                            } else {
                                eprintln!("[blockwork-client] installed apps reply had no data");
                                let _ = events.send(Event::Apps(Payload::from_value(Value::Array(vec![]))));
                            }
                        } else if let Some(error) = message.error {
                            let _ = events.send(Event::Error(error));
                        }
                    }
                    DaemonMessageKind::Focus => { let _ = events.send(Event::Focus); }
                    DaemonMessageKind::Trace => {
                        let data = message.data.unwrap_or_else(|| Value::Array(vec![]));
                        let _ = events.send(Event::Trace(Payload::from_value(data)));
                    }
                    DaemonMessageKind::Quit => { let _ = events.send(Event::Quit); return Ok(()); }
                    DaemonMessageKind::Hello => {}
                }
            }
        }
    }
}

/// Connects to the daemon, starting it first if needed. `background` starts
/// it like a login autostart, so it stays up with no window open.
pub async fn connect_or_spawn(background: bool) -> io::Result<blockwork_protocol::Connection> {
    match blockwork_protocol::connect().await {
        Ok(connection) => Ok(connection),
        Err(error)
            if matches!(
                error.kind(),
                io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
            ) =>
        {
            spawn_daemon(background)?;
            let deadline = Instant::now() + SPAWN_TIMEOUT;
            loop {
                match blockwork_protocol::connect().await {
                    Ok(connection) => return Ok(connection),
                    Err(error) if Instant::now() >= deadline => return Err(error),
                    Err(error)
                        if !matches!(
                            error.kind(),
                            io::ErrorKind::NotFound | io::ErrorKind::ConnectionRefused
                        ) =>
                    {
                        return Err(error);
                    }
                    Err(_) => tokio::time::sleep(Duration::from_millis(50)).await,
                }
            }
        }
        Err(error) => Err(error),
    }
}

fn daemon_exe() -> io::Result<std::path::PathBuf> {
    Ok(std::env::current_exe()?
        .with_file_name(format!("blockwork-daemon{}", std::env::consts::EXE_SUFFIX)))
}

fn spawn_daemon(background: bool) -> io::Result<()> {
    let ui_exe = std::env::current_exe()?;
    let appimage = std::env::var_os("APPIMAGE");
    let daemon_exe = daemon_exe()?;
    let mut command = match &appimage {
        Some(appimage) => {
            let mut command = std::process::Command::new(appimage);
            command.arg(DAEMON_ARG);
            command
        }
        None => std::process::Command::new(&daemon_exe),
    };
    if background {
        // Started from the command line: keep its logs out of the terminal.
        command
            .arg("--background")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null());
    }
    command
        .env(
            "BLOCKWORK_UI_EXE",
            std::env::var_os("BLOCKWORK_UI_EXE")
                .or(appimage)
                .unwrap_or_else(|| ui_exe.into_os_string()),
        )
        .stdin(std::process::Stdio::null());

    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        unsafe {
            command.pre_exec(|| {
                libc::setsid();
                Ok(())
            });
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        command.creation_flags(0x0000_0008 | 0x0000_0200);
    }
    let mut child = command.spawn().map_err(|error| {
        io::Error::new(
            error.kind(),
            format!("failed to start {}: {error}", daemon_exe.display()),
        )
    })?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[tokio::test]
    async fn daemon_events_keep_reply_keys_and_wire_payloads() {
        let (ui, daemon) = tokio::io::duplex(8192);
        let (requests, request_rx) = tokio::sync::mpsc::unbounded_channel();
        let (events, event_rx) = mpsc::channel();
        let sink = EventSink::new(events, std::sync::Arc::new(|| {}));
        let server = async {
            let mut daemon = BufReader::new(daemon);
            let hello = blockwork_protocol::read_line(&mut daemon)
                .await
                .unwrap()
                .unwrap();
            assert!(matches!(
                serde_json::from_str(&hello).unwrap(),
                ClientMessage::Hello
            ));
            daemon
                .write_all(encode(&DaemonMessage::hello(true)).as_bytes())
                .await
                .unwrap();
            for data in [
                json!([{"name":"Editor","command":"editor","window":"Editor","process":"editor","icon":null}]),
                json!("preview text"),
                json!({"count":3}),
            ] {
                let line = blockwork_protocol::read_line(&mut daemon)
                    .await
                    .unwrap()
                    .unwrap();
                let ClientMessage::Call { id, .. } = serde_json::from_str(&line).unwrap() else {
                    panic!("expected a call");
                };
                let reply = json!({"type":"reply","id":id,"data":data});
                daemon.write_all(encode(&reply).as_bytes()).await.unwrap();
            }
            daemon.write_all(b"{\"type\":\"quit\"}\n").await.unwrap();
        };
        requests.send(Request::FetchApps).unwrap();
        requests
            .send(Request::Preview {
                key: "paint".into(),
                value: Value::Null,
            })
            .unwrap();
        requests
            .send(Request::Call {
                key: "count".into(),
                command: "count".into(),
                args: Value::Null,
            })
            .unwrap();
        let (result, ()) = tokio::time::timeout(Duration::from_secs(2), async {
            tokio::join!(run(ui, request_rx, &sink), server)
        })
        .await
        .unwrap();
        result.unwrap();
        assert!(matches!(event_rx.try_recv().unwrap(), Event::Connected));
        let Event::Apps(apps) = event_rx.try_recv().unwrap() else {
            panic!("expected apps")
        };
        assert_eq!(apps.decode().unwrap()[0].command, "editor");
        let Event::Preview { key, text, error } = event_rx.try_recv().unwrap() else {
            panic!("expected preview")
        };
        assert_eq!(
            (key.as_str(), text.as_str(), error),
            ("paint", "preview text", false)
        );
        let Event::Reply(reply) = event_rx.try_recv().unwrap() else {
            panic!("expected reply")
        };
        assert_eq!(reply.key, "count");
        assert_eq!(reply.decode::<Value>().unwrap(), json!({"count":3}));
        assert!(matches!(event_rx.try_recv().unwrap(), Event::Quit));
    }
}
