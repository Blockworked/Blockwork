//! Navigation, hotkey bindings, the IPC server, tray, appearance and updates.

use super::*;
use blockwork_core::config::{AppSettings, UpdateChannel};

/// Saves one setting and publishes the new state: `apply` updates the app's
/// own copy (if it keeps one), `save` the settings file.
fn save_setting(
    state: &SharedState,
    app: &AppHandle,
    apply: impl FnOnce(&mut crate::state::AppState),
    save: impl FnOnce(&mut AppSettings),
) -> Result<(), String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;
    apply(&mut s);
    config::update_settings(save);
    emit_state_updated(app, &s);
    Ok(())
}

pub(crate) fn open_settings(state: &SharedState, app: &AppHandle) -> Result<(), String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;
    s.trainer.disarm();
    s.page = Page::Settings;
    s.hotkey_bindings = config::load_hotkey_bindings();
    s.combo_capture = None;
    s.pending_macro_hotkey = None;
    emit_state_updated(app, &s);
    Ok(())
}

pub(crate) fn close_settings(state: &SharedState, app: &AppHandle) -> Result<(), String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;
    s.page = Page::Main;
    s.combo_capture = None;
    s.pending_macro_hotkey = None;
    emit_state_updated(app, &s);
    Ok(())
}

// ─── Hotkey bindings ───────────────────────────────────────────────────────

pub(crate) fn start_combo_capture(
    state: &SharedState,
    app: &AppHandle,
    action: HotkeyActionDto,
) -> Result<(), String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;
    s.combo_capture = Some(ComboCapture::Named(dto_to_hotkey_action(&action)));
    emit_state_updated(app, &s);
    Ok(())
}

pub(crate) fn start_binding_combo_capture(
    state: &SharedState,
    app: &AppHandle,
    index: usize,
) -> Result<(), String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;
    if index < s.hotkey_bindings.len() {
        s.combo_capture = Some(ComboCapture::Binding(index));
    }
    emit_state_updated(app, &s);
    Ok(())
}

pub(crate) fn start_pending_combo_capture(
    state: &SharedState,
    app: &AppHandle,
) -> Result<(), String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;
    s.combo_capture = Some(ComboCapture::Pending);
    emit_state_updated(app, &s);
    Ok(())
}

pub(crate) fn combo_capture_event(
    state: &SharedState,
    app: &AppHandle,
    code: String,
    modifiers: u8,
) -> Result<(), String> {
    let key_name = match blockwork_core::key_mapping::web_code_to_rdev_name(&code) {
        Some(n) => n,
        None => return Ok(()),
    };
    apply_combo_capture(
        state,
        app,
        KeyCombo {
            modifiers,
            key: key_name,
        },
    )
}

/// Writes a captured hotkey combo to the binding being set. The UI capture
/// calls this when a non-modifier is pressed; the key-capture watcher
/// (`watch::key_capture`) calls it when a modifier-only tap (a lone Super)
/// is released, which the UI filter excludes by design. Whichever lands
/// first takes the capture; the other no-ops.
pub(crate) fn apply_combo_capture(
    state: &SharedState,
    app: &AppHandle,
    combo: KeyCombo,
) -> Result<(), String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;

    match s.combo_capture.take() {
        Some(ComboCapture::Named(action)) => {
            // StopRecording must never require a combo: modifier keys held
            // while it fires would themselves have already been captured as
            // macro steps before the trigger key arrives. A modifier-only
            // tap from the key-capture watcher is refused outright (the
            // capture still ends, the previous binding stays): a modifier
            // as the stop key would end recordings on any Shift press.
            let is_modifier_only =
                blockwork_core::hotkey_types::modifier_bit_for_key_name(&combo.key) != 0;
            if !(matches!(action, HotkeyAction::StopRecording) && is_modifier_only) {
                let combo = if matches!(action, HotkeyAction::StopRecording) {
                    KeyCombo {
                        modifiers: 0,
                        ..combo
                    }
                } else {
                    combo
                };
                if let Some(existing) = s.hotkey_bindings.iter_mut().find(|b| b.action == action) {
                    existing.combo = combo;
                } else {
                    s.hotkey_bindings.push(HotkeyBinding { action, combo });
                }
                save_hotkey_bindings_impl(&mut s);
            }
        }
        Some(ComboCapture::Binding(index)) => {
            let stop_refused = s.hotkey_bindings.get(index).is_some_and(|existing| {
                matches!(existing.action, HotkeyAction::StopRecording)
                    && blockwork_core::hotkey_types::modifier_bit_for_key_name(&combo.key) != 0
            });
            if !stop_refused && let Some(existing) = s.hotkey_bindings.get_mut(index) {
                existing.combo = combo;
                save_hotkey_bindings_impl(&mut s);
            }
        }
        Some(ComboCapture::Pending) => {
            let entry = s.pending_macro_hotkey.get_or_insert((None, None));
            entry.1 = Some(combo);
        }
        None => {}
    }
    emit_state_updated(app, &s);
    Ok(())
}

pub(crate) fn cancel_combo_capture(state: &SharedState, app: &AppHandle) -> Result<(), String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;
    s.combo_capture = None;
    emit_state_updated(app, &s);
    Ok(())
}

pub(crate) fn set_pending_macro_idx(
    state: &SharedState,
    app: &AppHandle,
    index: Option<usize>,
) -> Result<(), String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;
    let entry = s.pending_macro_hotkey.get_or_insert((None, None));
    entry.0 = index;
    emit_state_updated(app, &s);
    Ok(())
}

pub(crate) fn add_macro_hotkey(state: &SharedState, app: &AppHandle) -> Result<(), String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;
    if let Some((Some(idx), Some(combo))) = s.pending_macro_hotkey.take() {
        let macros = config::get_macros_from_config();
        if let Some(mac) = macros.get(idx) {
            let binding = HotkeyBinding {
                action: HotkeyAction::RunSpecificMacro(mac.id.clone()),
                combo,
            };
            s.hotkey_bindings.push(binding);
            save_hotkey_bindings_impl(&mut s);
        }
    }
    emit_state_updated(app, &s);
    Ok(())
}

pub(crate) fn remove_hotkey_binding(
    state: &SharedState,
    app: &AppHandle,
    index: usize,
) -> Result<(), String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;
    if index < s.hotkey_bindings.len() {
        s.hotkey_bindings.remove(index);
        save_hotkey_bindings_impl(&mut s);
    }
    emit_state_updated(app, &s);
    Ok(())
}

pub(crate) fn clear_named_hotkey(
    state: &SharedState,
    app: &AppHandle,
    action: HotkeyActionDto,
) -> Result<(), String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;
    let action = dto_to_hotkey_action(&action);
    s.hotkey_bindings.retain(|b| b.action != action);
    save_hotkey_bindings_impl(&mut s);
    emit_state_updated(app, &s);
    Ok(())
}

pub(crate) fn reset_hotkey_to_default(
    state: &SharedState,
    app: &AppHandle,
    action: HotkeyActionDto,
) -> Result<(), String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;
    let action = dto_to_hotkey_action(&action);
    if let Some(default_combo) = config::default_combo_for_action(&action) {
        if let Some(existing) = s.hotkey_bindings.iter_mut().find(|b| b.action == action) {
            existing.combo = default_combo;
        } else {
            s.hotkey_bindings.push(HotkeyBinding {
                action,
                combo: default_combo,
            });
        }
        save_hotkey_bindings_impl(&mut s);
    }
    emit_state_updated(app, &s);
    Ok(())
}

pub(super) fn save_hotkey_bindings_impl(s: &mut crate::state::AppState) {
    config::save_hotkey_bindings(&s.hotkey_bindings);
    recording::update_hotkey_table(s.hotkey_bindings.clone());
}

// ─── IPC server ────────────────────────────────────────────────────────────

pub(crate) fn set_ipc_port_text(
    state: &SharedState,
    app: &AppHandle,
    text: String,
) -> Result<(), String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;
    match text.trim().parse::<u16>() {
        Ok(port) => {
            s.ipc_port_invalid = false;
            config::update_settings(|settings| settings.ipc_port = Some(port));
        }
        Err(_) => {
            s.ipc_port_invalid = true;
        }
    }
    s.ipc_port_text = text;
    emit_state_updated(app, &s);
    Ok(())
}

pub(crate) async fn start_ipc_server(state: &SharedState, app: &AppHandle) -> Result<(), String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;
    if s.ipc_server.is_none()
        && let Ok(port) = s.ipc_port_text.trim().parse::<u16>()
    {
        let (tx, rx) = tokio::sync::watch::channel(false);
        s.ipc_server = Some(crate::async_runtime::spawn(
            blockwork_core::ipc::run_server(port, rx),
        ));
        s.ipc_shutdown_tx = Some(tx);
        s.ipc_active_port = Some(port);
    }
    emit_state_updated(app, &s);
    Ok(())
}

pub(crate) fn stop_ipc_server(state: &SharedState, app: &AppHandle) -> Result<(), String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;
    if let Some(tx) = s.ipc_shutdown_tx.take() {
        let _ = tx.send(true);
    }
    if let Some(handle) = s.ipc_server.take() {
        handle.abort();
    }
    s.ipc_active_port = None;
    emit_state_updated(app, &s);
    Ok(())
}

pub(crate) fn set_ipc_auto_start(
    state: &SharedState,
    app: &AppHandle,
    enabled: bool,
) -> Result<(), String> {
    save_setting(
        state,
        app,
        |s| s.ipc_auto_start = enabled,
        |settings| settings.ipc_auto_start = Some(enabled),
    )
}

// ─── System tray ────────────────────────────────────────────────────────────

pub(crate) fn set_close_to_tray(
    state: &SharedState,
    app: &AppHandle,
    enabled: bool,
) -> Result<(), String> {
    app.send(crate::Event::CloseToTray(enabled));
    save_setting(
        state,
        app,
        |s| s.close_to_tray = enabled,
        |settings| settings.close_to_tray = Some(enabled),
    )
}

pub(super) const PALETTE_LAYOUTS: [&str; 5] = ["rail", "chips", "accordion", "flyout", "tiles"];

pub(crate) fn set_palette_layout(
    state: &SharedState,
    app: &AppHandle,
    layout: String,
) -> Result<(), String> {
    if !PALETTE_LAYOUTS.contains(&layout.as_str()) {
        return Err(format!("Unknown palette layout: {layout}"));
    }
    save_setting(
        state,
        app,
        |s| s.palette_layout = layout.clone(),
        |settings| settings.palette_layout = Some(layout.clone()),
    )
}

/// The UI language, like "de"; empty follows the system.
pub(crate) fn set_language(
    state: &SharedState,
    app: &AppHandle,
    language: String,
) -> Result<(), String> {
    let language = language.trim().to_string();
    if !language.is_empty()
        && !language
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
    {
        return Err(format!("Unknown language: {language}"));
    }
    save_setting(
        state,
        app,
        |_| {},
        |settings| settings.language = (!language.is_empty()).then_some(language),
    )
}

/// How times show: "12h", "24h", or empty to follow the system locale.
pub(crate) fn set_clock_format(
    state: &SharedState,
    app: &AppHandle,
    format: String,
) -> Result<(), String> {
    if !matches!(format.as_str(), "" | "12h" | "24h") {
        return Err(format!("Unknown clock format: {format}"));
    }
    save_setting(
        state,
        app,
        |_| {},
        |settings| settings.clock_format = (!format.is_empty()).then_some(format),
    )
}

/// Empty follows the system appearance.
pub(crate) fn set_color_scheme(
    state: &SharedState,
    app: &AppHandle,
    scheme: String,
) -> Result<(), String> {
    if !matches!(scheme.as_str(), "" | "light" | "dark") {
        return Err(format!("Unknown color scheme: {scheme}"));
    }
    save_setting(
        state,
        app,
        |_| {},
        |settings| settings.color_scheme = (!scheme.is_empty()).then_some(scheme),
    )
}

/// How long UI animations take, as a duration multiplier: 0 is instant, 1 normal.
pub(crate) fn set_animation_speed(
    state: &SharedState,
    app: &AppHandle,
    speed: f64,
) -> Result<(), String> {
    if !speed.is_finite() || !(0.0..=crate::MAX_ANIMATION_SPEED).contains(&speed) {
        return Err(format!("Animation speed out of range: {speed}"));
    }
    save_setting(
        state,
        app,
        |_| {},
        |settings| settings.animation_speed = Some(speed),
    )
}

pub(crate) fn set_start_at_startup(
    state: &SharedState,
    app: &AppHandle,
    enabled: bool,
) -> Result<(), String> {
    crate::autostart::set_enabled(enabled)?;
    save_setting(
        state,
        app,
        |s| s.start_at_startup = enabled,
        |settings| {
            settings.start_at_startup = Some(enabled);
            settings.startup_entry_version = Some(1);
        },
    )
}

pub(crate) fn set_onboarding_done(
    state: &SharedState,
    app: &AppHandle,
    done: bool,
) -> Result<(), String> {
    save_setting(
        state,
        app,
        |s| {
            s.onboarding_done = done;
            if !done {
                s.page = Page::Main;
            }
        },
        |settings| settings.onboarding_done = Some(done),
    )
}

pub(crate) fn set_update_channel(
    state: &SharedState,
    app: &AppHandle,
    channel: UpdateChannel,
    confirmed: bool,
) -> Result<(), String> {
    {
        let mut s = state.lock().map_err(|e| e.to_string())?;
        if channel == s.update_channel {
            return Ok(());
        }
        if channel == UpdateChannel::Nightly && !confirmed {
            return Err("Confirm the macro format warning before switching to Canary".into());
        }
        if matches!(
            s.update_check_state,
            UpdateCheckState::Checking | UpdateCheckState::Applying
        ) {
            return Err("Wait for the current update operation to finish".into());
        }
        let mut settings = config::load_settings();
        settings.update_channel = Some(channel);
        config::save_settings(&settings)?;
        s.update_channel = channel;
        s.update_check_state = UpdateCheckState::Idle;
        emit_state_updated(app, &s);
    }
    // The canary Community site follows the channel and keeps its own sign-in.
    crate::community::channel_changed(state, app)?;
    start_update_check(state, app, true)
}

pub(crate) fn check_for_updates(state: &SharedState, app: &AppHandle) -> Result<(), String> {
    start_update_check(state, app, false)
}

#[cfg(any(windows, target_os = "macos"))]
pub(crate) fn check_for_updates_on_startup(
    state: &SharedState,
    app: &AppHandle,
) -> Result<(), String> {
    start_update_check(state, app, true)
}

fn start_update_check(state: &SharedState, app: &AppHandle, only_idle: bool) -> Result<(), String> {
    let channel = {
        let mut s = state.lock().map_err(|e| e.to_string())?;
        if !s.supports_self_update
            || (only_idle && s.update_check_state != UpdateCheckState::Idle)
            || matches!(
                s.update_check_state,
                UpdateCheckState::Checking | UpdateCheckState::Applying
            )
        {
            return Ok(());
        }
        s.update_check_state = UpdateCheckState::Checking;
        emit_state_updated(app, &s);
        s.update_channel
    };
    let state = Arc::clone(state);
    let app = app.clone();
    crate::async_runtime::spawn(async move {
        let result =
            tokio::task::spawn_blocking(move || blockwork_core::updater::check_for_update(channel))
                .await
                .unwrap_or_else(|e| Err(e.to_string()));
        if let Ok(mut s) = state.lock() {
            s.update_check_state = match result {
                Ok(Some(update)) => UpdateCheckState::UpdateAvailable(update),
                Ok(None) => UpdateCheckState::UpToDate,
                Err(e) => UpdateCheckState::Error(e),
            };
            emit_state_updated(&app, &s);
        }
    });
    Ok(())
}

pub(crate) fn apply_update(state: &SharedState, app: &AppHandle) -> Result<(), String> {
    #[cfg(any(windows, target_os = "macos"))]
    {
        let update = {
            let mut s = state.lock().map_err(|e| e.to_string())?;
            if !s.supports_self_update {
                return Err("This installation uses website downloads".into());
            }
            let UpdateCheckState::UpdateAvailable(update) = &s.update_check_state else {
                return Err("Check for an update before installing".into());
            };
            let update = update.clone();
            s.update_check_state = UpdateCheckState::Applying;
            emit_state_updated(app, &s);
            update
        };
        let state = Arc::clone(state);
        let app = app.clone();
        crate::async_runtime::spawn(async move {
            let result =
                tokio::task::spawn_blocking(move || blockwork_core::updater::apply_update(&update))
                    .await
                    .unwrap_or_else(|e| Err(e.to_string()));
            match result {
                Ok(_) => app.send(crate::Event::Quit),
                Err(e) => {
                    if let Ok(mut s) = state.lock() {
                        s.update_check_state = UpdateCheckState::Error(e);
                        emit_state_updated(&app, &s);
                    }
                }
            }
        });
        Ok(())
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        let _ = (state, app);
        Err("This installation uses website downloads".into())
    }
}

pub(crate) fn set_controller_input_enabled(
    state: &SharedState,
    app: &AppHandle,
    enabled: bool,
) -> Result<(), String> {
    save_setting(
        state,
        app,
        |s| s.controller_input_enabled = enabled,
        |st| st.controller_input_enabled = Some(enabled),
    )?;
    blockwork_core::input::controllers::set_enabled(enabled);
    Ok(())
}
pub(crate) fn set_controller_deadzone(
    state: &SharedState,
    app: &AppHandle,
    value: f64,
) -> Result<(), String> {
    if !value.is_finite() || !(0.0..=0.95).contains(&value) {
        return Err("Controller deadzone must be 0 to 0.95".into());
    }
    save_setting(
        state,
        app,
        |s| s.controller_deadzone = value,
        |st| st.controller_deadzone = Some(value),
    )
}
pub(crate) fn set_virtual_gamepad_enabled(
    state: &SharedState,
    app: &AppHandle,
    enabled: bool,
) -> Result<(), String> {
    save_setting(
        state,
        app,
        |s| s.virtual_gamepad_enabled = enabled,
        |st| st.virtual_gamepad_enabled = Some(enabled),
    )
}
/// Lets the agent CLI/MCP talk to the daemon at all.
pub(crate) fn set_agent_enabled(
    state: &SharedState,
    app: &AppHandle,
    enabled: bool,
) -> Result<(), String> {
    save_setting(
        state,
        app,
        |s| s.agent_enabled = enabled,
        |st| st.agent_enabled = Some(enabled),
    )
}
/// Lets the agent press keys, move the mouse and drive the virtual controller.
pub(crate) fn set_agent_input_allowed(
    state: &SharedState,
    app: &AppHandle,
    enabled: bool,
) -> Result<(), String> {
    save_setting(
        state,
        app,
        |s| s.agent_input_allowed = enabled,
        |st| st.agent_input_allowed = Some(enabled),
    )
}
pub(crate) fn set_ui_automation_enabled(
    state: &SharedState,
    app: &AppHandle,
    enabled: bool,
) -> Result<(), String> {
    save_setting(
        state,
        app,
        |s| s.ui_automation_enabled = enabled,
        |st| st.ui_automation_enabled = Some(enabled),
    )
}
