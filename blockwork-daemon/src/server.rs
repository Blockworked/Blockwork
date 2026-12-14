//! Serves UI connections on the daemon socket.

use crate::MainThreadEvent;
use blockwork_app::{Backend, Event, Interface};
use blockwork_protocol::{ClientMessage, DaemonMessage, Listener, encode};
use serde_json::value::RawValue;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use tao::event_loop::EventLoopProxy;
use tokio::io::{AsyncWriteExt, BufReader};
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::mpsc;

/// The currently connected UI, if any. Only one editor window is allowed at a
/// time - a second launch just brings the existing one to the front.
pub(crate) struct Clients {
    ui: Mutex<Option<(u64, mpsc::Sender<String>)>>,
}

impl Default for Clients {
    fn default() -> Self {
        Self {
            ui: Mutex::new(None),
        }
    }
}

impl Clients {
    /// Closes only the editor process. The daemon keeps running in the tray.
    pub(crate) fn close_ui(&self) -> bool {
        let ui = self.ui.lock().unwrap();
        match ui.as_ref() {
            Some((_, tx)) => tx.try_send(encode(&DaemonMessage::quit())).is_ok(),
            None => false,
        }
    }

    /// Asks the connected UI to come to the front. Returns `false` if no UI is
    /// connected.
    pub(crate) fn focus_ui(&self) -> bool {
        let ui = self.ui.lock().unwrap();
        match ui.as_ref() {
            Some((_, tx)) => tx.try_send(encode(&DaemonMessage::focus())).is_ok(),
            None => false,
        }
    }
}

pub(crate) async fn serve(
    listener: std::sync::Arc<Listener>,
    backend: Backend,
    clients: std::sync::Arc<Clients>,
    proxy: EventLoopProxy<MainThreadEvent>,
) {
    static NEXT_ID: AtomicU64 = AtomicU64::new(1);
    let slots = std::sync::Arc::new(tokio::sync::Semaphore::new(32));
    loop {
        match listener.accept().await {
            Ok(connection) => {
                let Ok(permit) = slots.clone().try_acquire_owned() else {
                    continue;
                };
                let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
                let backend = backend.clone();
                let clients = std::sync::Arc::clone(&clients);
                let proxy = proxy.clone();
                tokio::spawn(async move {
                    let _permit = permit;
                    let editor_closed = handle_connection(id, connection, &backend, &clients).await;
                    if editor_closed {
                        tracing::info!("UI disconnected");
                        if !backend.close_to_tray() && !crate::BACKGROUND.load(Ordering::Relaxed) {
                            let _ = proxy.send_event(MainThreadEvent::Quit);
                        }
                    }
                });
            }
            Err(e) => {
                tracing::warn!("Failed to accept a UI connection: {e}");
                tokio::time::sleep(std::time::Duration::from_millis(100)).await;
            }
        }
    }
}

/// Returns true when an editor closed without handing off to another editor.
async fn handle_connection(
    id: u64,
    connection: blockwork_protocol::Connection,
    backend: &Backend,
    clients: &Clients,
) -> bool {
    let (reader, mut writer) = tokio::io::split(connection);
    let mut reader = BufReader::new(reader);

    // Everything written to the socket goes through this one queue so replies
    // and pushed events never interleave mid-line.
    let (tx, mut rx) = mpsc::channel::<String>(32);
    let mut writer_task = tokio::spawn(async move {
        while let Some(line) = rx.recv().await {
            if line.len() > blockwork_protocol::MAX_MESSAGE_BYTES
                || !matches!(
                    tokio::time::timeout(
                        blockwork_protocol::WRITE_TIMEOUT,
                        writer.write_all(line.as_bytes())
                    )
                    .await,
                    Ok(Ok(()))
                )
            {
                break;
            }
        }
    });

    match tokio::time::timeout(
        blockwork_protocol::HANDSHAKE_TIMEOUT,
        blockwork_protocol::read_line(&mut reader),
    )
    .await
    {
        Ok(Ok(Some(line))) => match serde_json::from_str(&line) {
            Ok(ClientMessage::Hello) => {}
            Ok(ClientMessage::SystemStartup) => {
                crate::BACKGROUND.store(true, Ordering::Relaxed);
                backend.notify_system_startup();
                writer_task.abort();
                return false;
            }
            Ok(ClientMessage::Script) => {
                serve_script(&mut reader, backend, &tx, &mut writer_task).await;
                drop(tx);
                let _ = tokio::time::timeout(std::time::Duration::from_secs(1), writer_task).await;
                return false;
            }
            Ok(ClientMessage::Agent { client, protocol }) => {
                serve_agent(
                    &mut reader,
                    backend,
                    &tx,
                    &mut writer_task,
                    &client,
                    protocol,
                )
                .await;
                drop(tx);
                if !writer_task.is_finished() {
                    let _ =
                        tokio::time::timeout(std::time::Duration::from_secs(1), writer_task).await;
                }
                return false;
            }
            _ => {
                writer_task.abort();
                return false;
            }
        },
        _ => {
            writer_task.abort();
            return false;
        }
    }

    // Subscribe before taking the snapshot so no change can slip in between.
    let events = backend.subscribe();
    {
        let mut ui = clients.ui.lock().unwrap();
        match ui.as_ref() {
            Some((_, existing)) => {
                let _ = existing.try_send(encode(&DaemonMessage::focus()));
                let _ = tx.try_send(encode(&DaemonMessage::hello(false)));
            }
            None => *ui = Some((id, tx.clone())),
        }
    }
    if !clients
        .ui
        .lock()
        .unwrap()
        .as_ref()
        .is_some_and(|(ui_id, _)| *ui_id == id)
    {
        // Let the rejection reach the client before hanging up.
        drop(tx);
        let _ = writer_task.await;
        return false;
    }
    tracing::info!("UI connected");
    let _ = tx.try_send(encode(&DaemonMessage::hello(true)));
    send_state_snapshot(backend, &tx);
    let mut forwarder = tokio::spawn(forward_events(backend.clone(), events, tx.clone()));
    let mut replacement = None;

    loop {
        let line = tokio::select! {
            _ = &mut writer_task => break,
            _ = &mut forwarder => break,
            line = blockwork_protocol::read_line(&mut reader) => match line {
                Ok(Some(line)) => line,
                _ => break,
            },
        };
        match serde_json::from_str::<ClientMessage>(&line) {
            // Handled one at a time, in order: commands mutate the same state
            // and the UI relies on them applying in the order it sent them.
            Ok(ClientMessage::Call { id, cmd, args }) => {
                if replacement.is_some() {
                    continue;
                }
                let result = if cmd == "switch_interface" {
                    prepare_interface_switch(backend, &args).map(|program| {
                        replacement = Some(program);
                        serde_json::Value::Null
                    })
                } else {
                    backend.dispatch(&cmd, args).await
                };
                if tx
                    .try_send(encode(&DaemonMessage::reply(id, result)))
                    .is_err()
                {
                    break;
                }
                if replacement.is_some() && tx.try_send(encode(&DaemonMessage::quit())).is_err() {
                    break;
                }
            }
            Ok(
                ClientMessage::Hello
                | ClientMessage::Script
                | ClientMessage::SystemStartup
                | ClientMessage::Agent { .. },
            ) => {}
            Err(e) => tracing::warn!("Ignoring malformed message from the UI: {e}"),
        }
    }

    // The client is gone: stop writing to it and free the UI slot (which also
    // holds a sender, so the writer would otherwise never see its queue close).
    forwarder.abort();
    writer_task.abort();
    backend.disarm_detector_capture();
    let mut ui = clients.ui.lock().unwrap();
    if ui.as_ref().is_some_and(|(ui_id, _)| *ui_id == id) {
        *ui = None;
    }
    drop(ui);

    if let Some((program, previous)) = replacement {
        match launch_ui(&program) {
            Ok(()) => return false,
            Err(error) => {
                tracing::warn!(
                    "Failed to switch the interface ({}): {error}",
                    program.display()
                );
                if let Err(error) = backend.save_interface(previous) {
                    tracing::warn!("Failed to restore the interface preference: {error}");
                }
                if let Some(program) = previous.preferred_program()
                    && launch_ui(&program).is_ok()
                {
                    return false;
                }
            }
        }
    }
    true
}

fn prepare_interface_switch(
    backend: &Backend,
    args: &serde_json::Value,
) -> Result<(PathBuf, Interface), String> {
    let name = args["interface"].as_str().unwrap_or_default();
    let interface = match name {
        "qt" => Interface::Qt,
        "gpui" => Interface::Gpui,
        _ => return Err(format!("Unknown interface: {name}")),
    };
    let program = interface.program().ok_or_else(|| {
        format!("The {name} interface is missing: install a build with both interfaces")
    })?;
    let previous = Interface::saved();
    backend.save_interface(interface)?;
    Ok((program, previous))
}

/// Answers a script client's calls until it hangs up. Only
/// [`blockwork_protocol::SCRIPT_COMMANDS`] are allowed.
async fn serve_script<R: tokio::io::AsyncBufRead + Unpin>(
    reader: &mut R,
    backend: &Backend,
    tx: &mpsc::Sender<String>,
    writer_task: &mut tokio::task::JoinHandle<()>,
) {
    if tx.try_send(encode(&DaemonMessage::hello(true))).is_err() {
        return;
    }
    loop {
        let line = tokio::select! {
            _ = &mut *writer_task => return,
            line = blockwork_protocol::read_line(reader) => match line {
                Ok(Some(line)) => line,
                _ => return,
            },
        };
        let Ok(ClientMessage::Call { id, cmd, args }) =
            serde_json::from_str::<ClientMessage>(&line)
        else {
            continue;
        };
        let result = if blockwork_protocol::SCRIPT_COMMANDS.contains(&cmd.as_str()) {
            backend.dispatch(&cmd, args).await
        } else {
            Err(format!("\"{cmd}\" isn't available to scripts"))
        };
        if tx
            .try_send(encode(&DaemonMessage::reply(id, result)))
            .is_err()
        {
            return;
        }
    }
}

/// Answers an agent client's calls until it hangs up. Gated on the persisted
/// `agent_enabled` setting (or `BLOCKWORK_AGENT=1` override). Only
/// [`blockwork_protocol::AGENT_COMMANDS`] are allowed; structured errors are
/// passed through as `error` strings containing the JSON object.
async fn serve_agent<R: tokio::io::AsyncBufRead + Unpin>(
    reader: &mut R,
    backend: &Backend,
    tx: &mpsc::Sender<String>,
    writer_task: &mut tokio::task::JoinHandle<()>,
    client: &str,
    protocol: u32,
) {
    use blockwork_protocol::{AGENT_PROTOCOL_MAX, AGENT_PROTOCOL_MIN};
    let enabled = std::env::var("BLOCKWORK_AGENT")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false)
        || backend.agent_enabled();
    if !enabled {
        let _ = tx.try_send(encode(&DaemonMessage::hello(false)));
        return;
    }
    if !(AGENT_PROTOCOL_MIN..=AGENT_PROTOCOL_MAX).contains(&protocol) {
        let _ = tx.try_send(encode(&DaemonMessage::hello(false)));
        return;
    }
    tracing::info!("Agent connected: {client} protocol {protocol}");
    if tx.try_send(encode(&DaemonMessage::hello(true))).is_err() {
        return;
    }
    loop {
        let line = tokio::select! {
            _ = &mut *writer_task => return,
            line = blockwork_protocol::read_line(reader) => match line {
                Ok(Some(line)) => line,
                _ => return,
            },
        };
        let Ok(ClientMessage::Call { id, cmd, args }) =
            serde_json::from_str::<ClientMessage>(&line)
        else {
            continue;
        };
        let result = if blockwork_protocol::AGENT_COMMANDS.contains(&cmd.as_str()) {
            backend.dispatch_agent(&cmd, args).await
        } else {
            Err(format!("\"{cmd}\" isn't available to agents"))
        };
        if tx
            .try_send(encode(&DaemonMessage::reply(id, result)))
            .is_err()
        {
            return;
        }
    }
}

async fn forward_events(
    backend: Backend,
    mut events: tokio::sync::broadcast::Receiver<Event>,
    tx: mpsc::Sender<String>,
) {
    loop {
        let line = match events.recv().await {
            Ok(Event::State(json)) => match RawValue::from_string(json.to_string()) {
                Ok(raw) => encode(&DaemonMessage::state(&raw)),
                Err(_) => continue,
            },
            Ok(Event::Quit) => encode(&DaemonMessage::quit()),
            Ok(Event::Trace(active)) => encode(&DaemonMessage::trace(active)),
            Ok(Event::CloseToTray(_) | Event::TrayItems(_)) => continue,
            // Fell behind: intermediate states are moot, send the latest.
            Err(RecvError::Lagged(_)) => {
                send_state_snapshot(&backend, &tx);
                continue;
            }
            Err(RecvError::Closed) => return,
        };
        if tx.try_send(line).is_err() {
            return;
        }
    }
}

fn send_state_snapshot(backend: &Backend, tx: &mpsc::Sender<String>) {
    match backend
        .state_json()
        .and_then(|json| RawValue::from_string(json).map_err(|e| e.to_string()))
    {
        Ok(raw) => {
            let _ = tx.try_send(encode(&DaemonMessage::state(&raw)));
        }
        Err(e) => tracing::warn!("Failed to snapshot state: {e}"),
    }
}

fn launch_ui(program: &Path) -> std::io::Result<()> {
    let mut child = std::process::Command::new(program).spawn()?;
    std::thread::spawn(move || child.wait());
    Ok(())
}

pub(crate) fn spawn_ui() {
    let Some(program) = Interface::saved().preferred_program() else {
        tracing::warn!("Can't tell where the Blockwork UI binary is");
        return;
    };
    if let Err(error) = launch_ui(&program) {
        tracing::warn!("Failed to launch the UI ({}): {error}", program.display());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use blockwork_protocol::DaemonMessageKind;

    #[test]
    fn tray_closes_the_ui_and_open_still_focuses() {
        let clients = Clients::default();
        assert!(!clients.close_ui());
        let (tx, mut rx) = mpsc::channel(32);
        *clients.ui.lock().unwrap() = Some((1, tx));
        assert!(clients.focus_ui());
        let line = rx.try_recv().unwrap();
        let message: DaemonMessage<'_> = serde_json::from_str(&line).unwrap();
        assert_eq!(message.kind, DaemonMessageKind::Focus);
        assert!(clients.close_ui());
        let line = rx.try_recv().unwrap();
        let message: DaemonMessage<'_> = serde_json::from_str(&line).unwrap();
        assert_eq!(message.kind, DaemonMessageKind::Quit);
        *clients.ui.lock().unwrap() = None;
        assert!(!clients.close_ui());
    }

    async fn next(reader: &mut BufReader<tokio::io::ReadHalf<tokio::io::DuplexStream>>) -> String {
        tokio::time::timeout(
            std::time::Duration::from_secs(10),
            blockwork_protocol::read_line(reader),
        )
        .await
        .expect("daemon went quiet")
        .unwrap()
        .expect("daemon hung up")
    }

    #[tokio::test]
    async fn a_ui_gets_hello_state_and_replies_in_order() {
        let dir =
            std::env::temp_dir().join(format!("blockwork-daemon-test-{}", std::process::id()));
        let backend = Backend::for_tests(dir);
        let clients = Clients::default();
        let (ours, theirs) = tokio::io::duplex(1 << 20);
        let server = handle_connection(1, Box::new(theirs), &backend, &clients);
        let client = async {
            let (reader, mut writer) = tokio::io::split(ours);
            let mut reader = BufReader::new(reader);
            writer
                .write_all(encode(&ClientMessage::Hello).as_bytes())
                .await
                .unwrap();
            let hello = next(&mut reader).await;
            let hello: DaemonMessage<'_> = serde_json::from_str(&hello).unwrap();
            assert_eq!(
                (hello.kind, hello.accepted),
                (DaemonMessageKind::Hello, Some(true))
            );
            let state = next(&mut reader).await;
            let state: DaemonMessage<'_> = serde_json::from_str(&state).unwrap();
            assert_eq!(state.kind, DaemonMessageKind::State);

            for (id, cmd) in [(1, "get_state"), (2, "no_such_command")] {
                let call = ClientMessage::Call {
                    id,
                    cmd: cmd.into(),
                    args: serde_json::Value::Null,
                };
                writer.write_all(encode(&call).as_bytes()).await.unwrap();
            }
            let mut replies = Vec::new();
            while replies.len() < 2 {
                let line = next(&mut reader).await;
                let message: DaemonMessage<'_> = serde_json::from_str(&line).unwrap();
                if message.kind == DaemonMessageKind::Reply {
                    replies.push((message.id, message.error.is_some()));
                }
            }
            assert_eq!(replies, [(Some(1), false), (Some(2), true)]);
        };
        // The client hangs up when done, which ends the server's loop.
        let (was_ui, ()) = tokio::join!(server, client);
        assert!(was_ui);
        assert!(clients.ui.lock().unwrap().is_none());
    }
}
