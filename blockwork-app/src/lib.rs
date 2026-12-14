//! Blockwork's backend: every piece of app state and every command the editor
//! UI can issue, with no dependency on a UI toolkit. It runs inside
//! `blockwork-daemon`, which outlives the UI so hotkeys, recording and
//! scheduled macros keep working while the Qt window is closed. The UI
//! reaches it through [`Backend::dispatch`] over the daemon's
//! local socket (see `blockwork-protocol`).

pub mod autostart;
pub(crate) mod block_library;
pub(crate) mod browser_bridge;
pub(crate) mod commands;
pub(crate) mod community;
mod community_macros;
mod community_models;
mod detector_trainer;
pub(crate) mod diagnostics;
mod dispatch;
pub(crate) mod installed_apps;
pub(crate) mod macro_runs;
pub(crate) mod macros_thread;
pub(crate) mod razer;
pub(crate) mod scheduled_run;
pub(crate) mod screen_pick;
pub(crate) mod state;
pub(crate) mod templates;
#[cfg(test)]
mod test_models;
mod trainer_dataset;
mod trainer_project;
mod trainer_replay;
mod trainer_training;
pub(crate) mod watch;
#[cfg(test)]
mod web_parity;
pub(crate) mod webhook;

/// For the daemon, which draws macro dialogs.
pub use blockwork_core::prompt;

/// The UI language from Settings, like "de"; empty follows the system.
pub fn ui_language() -> String {
    blockwork_core::config::load_settings()
        .language
        .unwrap_or_default()
}

/// The slowest animation speed Settings offers.
pub(crate) const MAX_ANIMATION_SPEED: f64 = 3.0;

/// The UI animation duration multiplier from Settings: 0 is instant, 1 normal.
pub fn animation_speed() -> f64 {
    let speed = blockwork_core::config::load_settings()
        .animation_speed
        .unwrap_or(1.0);
    if speed.is_finite() {
        speed.clamp(0.0, MAX_ANIMATION_SPEED)
    } else {
        1.0
    }
}

/// The longest recording countdown Recording settings offers, in seconds.
pub(crate) const MAX_RECORDING_COUNTDOWN: u8 = 10;

/// Seconds the Record button counts down before recording starts.
pub(crate) fn recording_countdown_secs() -> u8 {
    blockwork_core::config::load_settings()
        .recording_countdown_secs
        .unwrap_or(3)
        .min(MAX_RECORDING_COUNTDOWN)
}

use crate::state::{AppState, History, Page, RecordingPhase, SharedState, UpdateCheckState};
use blockwork_core::config::MacroFiles;
use blockwork_core::macros::runner::make_backend_or_unavailable;
use blockwork_core::macros::thread_pool::ThreadPool;
use blockwork_core::recording::QueueSignal;
use blockwork_core::{config, recording};
use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex};
use tokio::sync::broadcast;

pub use blockwork_core::config::{Interface, flush_saves, migrate_legacy_app_id};
pub use blockwork_core::run_log;
pub use watch::tray::TrayItem;

/// Something the backend tells whoever is hosting it.
#[derive(Clone, Debug)]
pub enum Event {
    /// The full `StateDto`, already serialized to JSON, after any change.
    State(Arc<str>),
    /// "Close to tray" was toggled, so the host should show/hide its tray icon.
    CloseToTray(bool),
    /// The tray menu items live macros add (`WhenTrayItem` strands) changed.
    TrayItems(Vec<TrayItem>),
    /// `{active, marks}`: the blocks running strands are on right now
    /// (`trace::snapshot`) and each macro's canvas marks.
    Trace(serde_json::Value),
    /// The app should shut down entirely (e.g. an update was just applied).
    Quit,
}

/// Cheap, cloneable handle commands and background threads use to publish
/// [`Event`]s to daemon subscribers.
#[derive(Clone)]
pub struct AppHandle {
    events: broadcast::Sender<Event>,
}

impl AppHandle {
    pub(crate) fn emit_state<T: serde::Serialize>(&self, dto: &T) {
        match serde_json::to_string(dto) {
            Ok(json) => self.send(Event::State(json.into())),
            Err(e) => tracing::warn!("Failed to serialize state: {e}"),
        }
    }

    pub(crate) fn send(&self, event: Event) {
        // No subscribers (no UI connected yet) is fine: the next one to
        // connect asks for a fresh snapshot anyway.
        let _ = self.events.send(event);
    }
}

pub(crate) mod async_runtime {
    use std::future::Future;
    use std::sync::OnceLock;

    static HANDLE: OnceLock<tokio::runtime::Handle> = OnceLock::new();

    pub(crate) fn init(handle: tokio::runtime::Handle) {
        let _ = HANDLE.set(handle);
    }

    /// Spawns onto the backend's runtime from any thread - hotkey, watcher
    /// and macro threads are plain `std::thread`s outside any tokio context.
    pub(crate) fn spawn<F>(future: F) -> tokio::task::JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        HANDLE
            .get()
            .expect("async_runtime::init was not called")
            .spawn(future)
    }
}

/// The running backend. Cloning shares the same state.
#[derive(Clone)]
pub struct Backend {
    state: SharedState,
    app: AppHandle,
}

/// The editor's state before any macro loads, from saved settings. The
/// emulator and session facts come in so tests can build one without a
/// desktop.
fn initial_state(
    settings: &config::AppSettings,
    emulator: Option<Arc<Mutex<dyn blockwork_core::macros::backend::InputBackend>>>,
    absolute_mouse_position_available: bool,
    wayland_session: bool,
) -> AppState {
    AppState {
        macro_selected: None,
        current_macro: None,
        macros_list: vec![],
        macro_strs: vec![],
        emulator,
        variable_values: Arc::new(Mutex::new(HashMap::new())),
        list_values: Arc::new(Mutex::new(HashMap::new())),
        dict_values: Arc::new(Mutex::new(HashMap::new())),
        thread_pool: ThreadPool::new(),
        is_looping: Arc::new(Mutex::new(false)),
        global_speed_multiplier: settings.global_speed_multiplier.unwrap_or(1.0),
        ipc_server: None,
        ipc_shutdown_tx: None,
        ipc_active_port: None,
        ipc_auto_start: settings.ipc_auto_start.unwrap_or(false),
        close_to_tray: settings.close_to_tray.unwrap_or(false),
        start_at_startup: settings.start_at_startup.unwrap_or(false),
        controller_input_enabled: settings.controller_input_enabled.unwrap_or(false),
        controller_deadzone: settings
            .controller_deadzone
            .filter(|n| n.is_finite() && (0.0..=0.95).contains(n))
            .unwrap_or(0.12),
        virtual_gamepad_enabled: settings.virtual_gamepad_enabled.unwrap_or(false),
        ui_automation_enabled: settings.ui_automation_enabled.unwrap_or(false),
        onboarding_done: settings.onboarding_done.unwrap_or(true),
        palette_layout: settings
            .palette_layout
            .clone()
            .unwrap_or_else(|| "rail".into()),
        key_capture: None,
        pending_standalone_key: None,
        history: History::new(blockwork_core::macros::UNDO_LIMIT),
        recording_phase: RecordingPhase::Idle,
        recording_countdown_generation: 0,
        // Linux absolute recording needs libei, both to replay absolute
        // moves and to place the cursor while recording.
        // Keep a saved absolute preference for a future supported session,
        // but force this one to record relative movement instead.
        record_mouse_relative: if absolute_mouse_position_available {
            settings.record_mouse_relative.unwrap_or(true)
        } else {
            true
        },
        record_mouse_movement: settings.record_mouse_movement.unwrap_or(false),
        record_touch: settings.record_touch.unwrap_or(false),
        record_controller: settings.record_controller.unwrap_or(false),
        review_recordings: settings.review_recordings.unwrap_or(true),
        recording_review: None,
        absolute_mouse_position_available,
        wayland_session,
        page: Page::Main,
        trainer: Default::default(),
        combo_capture: None,
        hotkey_bindings: vec![],
        pending_macro_hotkey: None,
        invalid_field_buffers: HashMap::new(),
        ipc_port_text: settings.ipc_port.unwrap_or(47821).to_string(),
        ipc_port_invalid: false,
        update_channel: settings
            .update_channel
            .unwrap_or_else(blockwork_core::updater::installed_channel),
        supports_self_update: blockwork_core::updater::supports_self_update(),
        update_check_state: UpdateCheckState::Idle,
        pending_import: None,
        pending_pack: None,
        triggers_paused: false,
        agent_histories: HashMap::new(),
        doc_revisions: HashMap::new(),
        agent_enabled: settings.agent_enabled.unwrap_or(false),
        agent_input_allowed: settings.agent_input_allowed.unwrap_or(false),
    }
}

/// Restore the selected document and the live stores used by both execution
/// and reporter previews. Lists must be restored alongside variables, even
/// when a background/CLI run happens before the editor ever opens.
fn restore_loaded_macros(
    s: &mut AppState,
    macros: Vec<blockwork_core::macros::Macro>,
    selected: Option<&str>,
) {
    s.macro_strs = macros.iter().map(|mac| mac.name.clone()).collect();
    s.macro_selected = selected.and_then(|id| macros.iter().position(|mac| mac.id == id));
    s.current_macro = s.macro_selected.map(|index| macros[index].clone());
    s.macros_list = macros;
    commands::sync_variable_values(s);
    commands::sync_list_values(s);
}

impl Backend {
    pub fn save_interface(&self, interface: Interface) -> Result<(), String> {
        let _state = self.state.lock().map_err(|e| e.to_string())?;
        let mut settings = config::load_settings();
        settings.interface = interface;
        config::save_settings(&settings)
    }

    /// A backend with default settings, no input emulator and no background
    /// services, keeping its config under `dir`. For tests only.
    #[cfg(any(test, feature = "test-support"))]
    pub fn for_tests(dir: std::path::PathBuf) -> Backend {
        config::set_config_dir_override(dir);
        blockwork_core::init();
        let state = initial_state(&config::AppSettings::default(), None, true, false);
        let (events, _) = broadcast::channel(16);
        Backend {
            state: Arc::new(Mutex::new(state)),
            app: AppHandle { events },
        }
    }

    /// Loads settings and macros and starts every background service
    /// (input grab, hotkeys, IPC auto-start, battery/time watchers, update
    /// check). Must be called from within `runtime`'s context or with a
    /// handle to it.
    pub fn start(runtime: tokio::runtime::Handle) -> Backend {
        // Registers Blockwork's own value operators before any macro loads.
        blockwork_core::init();
        async_runtime::init(runtime);
        let (events, _) = broadcast::channel(256);
        let app = AppHandle { events };

        let settings = config::load_settings();
        if settings.start_at_startup == Some(true) && settings.startup_entry_version != Some(1) {
            match autostart::set_enabled(true) {
                Ok(()) => config::update_settings(|st| st.startup_entry_version = Some(1)),
                Err(error) => tracing::warn!("Couldn't update startup entry: {error}"),
            }
        }
        // The Linux backend defers the libei portal until an absolute move is
        // selected, so startup itself remains silent.
        // Without input emulation macros still run; their input blocks
        // report that they can't (see `UnavailableBackend`).
        let emulator = Some(make_backend_or_unavailable());
        let absolute_mouse_position_available =
            blockwork_core::macros::backend::absolute_mouse_position_available();
        let initial_state = initial_state(
            &settings,
            emulator,
            absolute_mouse_position_available,
            blockwork_core::macros::backend::is_wayland_session(),
        );

        let shared: SharedState = Arc::new(Mutex::new(initial_state));

        {
            let mut s = shared.lock().unwrap();

            // Load macros; create a default one if empty
            let macros = config::get_macros_from_config();
            if macros.is_empty() {
                // No macros and no verdict yet means a fresh install.
                if settings.onboarding_done.is_none() {
                    s.onboarding_done = false;
                    config::update_settings(|st| st.onboarding_done = Some(false));
                }
                let _ =
                    blockwork_core::macros::Macro::new("New Macro".into(), "".into(), vec![]).add();
            }
            let macros = config::get_macros_from_config();
            restore_loaded_macros(&mut s, macros, settings.selected_macro_id.as_deref());

            // macOS accessibility
            #[cfg(target_os = "macos")]
            {
                let trusted = blockwork_core::macros::backend::macos::request_accessibility();
                if !trusted {
                    recording::set_grab_failed(true);
                }
            }

            recording::start_grab_thread();
            recording::RECORD_MOUSE_RELATIVE.store(s.record_mouse_relative, Ordering::Relaxed);
            recording::RECORD_MOUSE_MOVEMENT.store(s.record_mouse_movement, Ordering::Relaxed);
            recording::RECORD_TOUCH.store(s.record_touch, Ordering::Relaxed);
            recording::RECORD_CONTROLLER.store(s.record_controller, Ordering::Relaxed);

            let bindings = config::load_hotkey_bindings();
            recording::update_hotkey_table(bindings.clone());
            s.hotkey_bindings = bindings;

            // Auto-start IPC server if configured
            if s.ipc_auto_start
                && let Ok(port) = s.ipc_port_text.trim().parse::<u16>()
            {
                let (tx, rx) = tokio::sync::watch::channel(false);
                s.ipc_server = Some(async_runtime::spawn(blockwork_core::ipc::run_server(
                    port, rx,
                )));
                s.ipc_shutdown_tx = Some(tx);
                s.ipc_active_port = Some(port);
            }
        }

        blockwork_core::macros::calls::set_host(Arc::new(macro_runs::Host {
            state: Arc::clone(&shared),
            app: app.clone(),
        }));

        // ── Background battery-event watcher (see watch/battery.rs) ──────
        watch::battery::start(Arc::clone(&shared), app.clone());

        // ── Background time-event watcher (see watch/time.rs) ────────────
        watch::time::start(Arc::clone(&shared), app.clone());

        // ── Background clipboard-event watcher (see watch/clipboard.rs) ───
        watch::clipboard::start(Arc::clone(&shared), app.clone());

        // ── Background key-event watcher (see watch/key.rs) ──────────────
        watch::key::start(Arc::clone(&shared), app.clone());
        watch::key_capture::start(Arc::clone(&shared), app.clone());
        watch::key_rules::start(Arc::clone(&shared));

        watch::window::start(Arc::clone(&shared), app.clone());

        watch::file::start(Arc::clone(&shared), app.clone());
        watch::typed::start(Arc::clone(&shared), app.clone());
        watch::system::start(Arc::clone(&shared), app.clone());
        watch::mouse::start(Arc::clone(&shared), app.clone());
        watch::controllers::start(Arc::clone(&shared), app.clone());
        watch::native_ui::start(Arc::clone(&shared), app.clone());
        webhook::start(Arc::clone(&shared), app.clone());
        browser_bridge::start(Arc::clone(&shared), app.clone());

        // Pushes run log updates to the UI, at most a few times a second.
        {
            let state = Arc::clone(&shared);
            let app = app.clone();
            let _ = std::thread::Builder::new()
                .name("run-log-watch".into())
                .spawn(move || {
                    let mut seen = blockwork_core::run_log::revision();
                    loop {
                        std::thread::sleep(std::time::Duration::from_millis(250));
                        let revision = blockwork_core::run_log::revision();
                        if revision != seen {
                            seen = revision;
                            if let Ok(s) = state.lock() {
                                state::emit_state_updated(&app, &s);
                            }
                        }
                    }
                });
        }

        // Republishes state when breakpoints, pauses or waiting strands change.
        {
            let (state, app) = (Arc::clone(&shared), app.clone());
            let _ = std::thread::Builder::new()
                .name("debug-watch".into())
                .spawn(move || {
                    use blockwork_core::macros::debug;
                    let mut seen = debug::revision();
                    loop {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                        let revision = debug::revision();
                        if revision != seen {
                            seen = revision;
                            if let Ok(s) = state.lock() {
                                state::emit_state_updated(&app, &s);
                            }
                        }
                    }
                });
        }

        // Pushes which blocks are running, for the editor's live highlight.
        {
            let app = app.clone();
            let _ = std::thread::Builder::new()
                .name("trace-watch".into())
                .spawn(move || {
                    use blockwork_core::macros::trace;
                    let (mut seen, mut sent) = (trace::revision(), Default::default());
                    loop {
                        std::thread::sleep(std::time::Duration::from_millis(100));
                        let revision = trace::revision();
                        if revision == seen {
                            continue;
                        }
                        seen = revision;
                        // Blocks running strands are on, and each macro's canvas marks.
                        let now = (trace::snapshot(), trace::canvas_marks());
                        if now != sent {
                            let trace = serde_json::json!({ "active": now.0, "marks": now.1 });
                            app.send(Event::Trace(trace));
                            sent = now;
                        }
                    }
                });
        }

        // ── QueueSignal consumer (hotkeys and the recording stop key) ────
        {
            let app = app.clone();
            let state = Arc::clone(&shared);
            async_runtime::spawn(async move {
                let mut rx = recording::take_queue_receiver();
                while let Some(signal) = rx.recv().await {
                    match signal {
                        QueueSignal::Hotkey(action) => {
                            commands::handle_hotkey_action(&state, &app, action)
                        }
                        QueueSignal::TrainerCapture {
                            negative,
                            generation,
                            pressed,
                        } => {
                            detector_trainer::handle_shortcut(
                                &state, &app, negative, generation, pressed,
                            );
                        }
                        QueueSignal::Stop => commands::stop_recording_internal(&state, &app),
                    }
                }
            });
        }

        // ── Delayed update check (Windows/macOS only) ────────────────────
        #[cfg(any(windows, target_os = "macos"))]
        {
            let state = Arc::clone(&shared);
            let app = app.clone();
            async_runtime::spawn(async move {
                tokio::time::sleep(std::time::Duration::from_secs(3)).await;
                let _ = commands::check_for_updates_on_startup(&state, &app);
            });
        }

        Backend { state: shared, app }
    }

    /// Agent entry point for the daemon server (allowlist checked by caller).
    pub async fn dispatch_agent(
        &self,
        cmd: &str,
        args: serde_json::Value,
    ) -> Result<serde_json::Value, String> {
        commands::agent::dispatch_agent(&self.state, &self.app, cmd, args).await
    }

    /// Receives every [`Event`] published from now on.
    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.app.events.subscribe()
    }

    /// The current `StateDto` as JSON, for a newly connected UI.
    pub fn state_json(&self) -> Result<String, String> {
        let s = self.state.lock().map_err(|e| e.to_string())?;
        serde_json::to_string(&state::build_state_dto(&s)).map_err(|e| e.to_string())
    }

    pub fn disarm_detector_capture(&self) {
        detector_trainer::disarm(&self.state, &self.app);
    }

    pub fn close_to_tray(&self) -> bool {
        self.state.lock().map(|s| s.close_to_tray).unwrap_or(false)
    }

    /// Whether the agent channel is enabled (persisted setting, re-read per
    /// handshake by the daemon server, cached here for dispatch gates).
    pub fn agent_enabled(&self) -> bool {
        let env = std::env::var("BLOCKWORK_AGENT")
            .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
            .unwrap_or(false);
        env || self.state.lock().map(|s| s.agent_enabled).unwrap_or(false)
    }

    /// Whether agents may synthesize desktop input. Separate explicit opt-in,
    /// default off.
    pub fn agent_input_allowed(&self) -> bool {
        self.state
            .lock()
            .map(|s| s.agent_enabled && s.agent_input_allowed)
            .unwrap_or(false)
    }

    /// Asks every subscriber to shut down (publishes [`Event::Quit`]).
    pub fn request_quit(&self) {
        self.app.send(Event::Quit);
    }
}

#[cfg(test)]
mod startup_tests {
    use super::*;
    use blockwork_core::input::value::Evaluated;
    use blockwork_core::macros::{ListDef, ListItem, Macro, VariableDef};

    #[test]
    fn restored_selection_has_saved_lists_and_variables_before_any_ui_selection() {
        let mut mac = Macro::new("Saved choices".into(), "".into(), vec![]);
        let id = mac.id.clone();
        mac.variables.push(VariableDef {
            name: "answer".into(),
            value: Evaluated::Text("saved".into()),
        });
        mac.lists.push(ListDef {
            name: "choices".into(),
            items: vec![
                ListItem::Text("First".into()),
                ListItem::Text("Second".into()),
            ],
            editor_visible: false,
            editor_x: 0,
            editor_y: 0,
        });
        let mut state = initial_state(&config::AppSettings::default(), None, false, false);
        restore_loaded_macros(&mut state, vec![mac], Some(&id));
        assert_eq!(
            state.variable_values.lock().unwrap().get("answer"),
            Some(&Evaluated::Text("saved".into()))
        );
        assert_eq!(
            state.list_values.lock().unwrap().get("choices"),
            Some(&vec![
                ListItem::Text("First".into()),
                ListItem::Text("Second".into())
            ])
        );
        // A missing selection must not retain the old document's live data.
        restore_loaded_macros(&mut state, vec![], Some("missing"));
        assert!(state.current_macro.is_none());
        assert!(state.variable_values.lock().unwrap().is_empty());
        assert!(state.list_values.lock().unwrap().is_empty());
    }
}
