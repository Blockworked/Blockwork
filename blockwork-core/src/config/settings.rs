use crate::hotkey_types::HotkeyBinding;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;
use tracing::warn;

/// `load_settings` runs on every run a host starts, so the parsed file is
/// cached by mtime: an unchanged file costs one `stat()`.
static SETTINGS_CACHE: OnceLock<Mutex<Option<(SystemTime, AppSettings)>>> = OnceLock::new();

fn settings_cache() -> &'static Mutex<Option<(SystemTime, AppSettings)>> {
    SETTINGS_CACHE.get_or_init(|| Mutex::new(None))
}

/// Drops bindings that no longer parse (e.g. the retired `ToggleLoop`) instead
/// of failing the whole settings file.
fn lenient_bindings<'de, D>(d: D) -> Result<Option<Vec<HotkeyBinding>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let raw: Option<Vec<serde_json::Value>> = Option::deserialize(d)?;
    Ok(raw.map(|v| {
        v.into_iter()
            .filter_map(|b| serde_json::from_value(b).ok())
            .collect()
    }))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum UpdateChannel {
    Stable,
    Nightly,
}

impl UpdateChannel {
    pub fn download_url(self) -> &'static str {
        match self {
            Self::Stable => "https://blockworked.com/download",
            Self::Nightly => "https://canary.blockworked.com/download/",
        }
    }
}

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct AppSettings {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub update_channel: Option<UpdateChannel>,
    pub ipc_port: Option<u16>,
    pub ipc_auto_start: Option<bool>,
    #[serde(default, deserialize_with = "lenient_bindings")]
    pub global_hotkeys: Option<Vec<HotkeyBinding>>,
    pub selected_macro_id: Option<String>,
    /// Runtime-only playback speed override applied on top of each macro's
    /// own `speed_multiplier`. Persisted like the rest of `AppSettings`, but
    /// conceptually a session knob rather than a macro property.
    pub global_speed_multiplier: Option<f64>,
    /// When true, closing the main window hides it to the system tray
    /// instead of exiting the app.
    pub close_to_tray: Option<bool>,
    /// Launch the daemon in the background at login.
    pub start_at_startup: Option<bool>,
    /// Installed startup entry format; old entries are upgraded once.
    pub startup_entry_version: Option<u32>,
    pub controller_input_enabled: Option<bool>,
    pub controller_deadzone: Option<f64>,
    pub virtual_gamepad_enabled: Option<bool>,
    pub ui_automation_enabled: Option<bool>,
    /// False while the first-run welcome screen is still pending.
    pub onboarding_done: Option<bool>,
    /// Block palette layout: rail, chips, accordion, flyout or tiles.
    pub palette_layout: Option<String>,
    /// When true, recorded mouse movement is captured as relative deltas;
    /// when false, as absolute positions. Only relevant when
    /// `record_mouse_movement` is also true.
    pub record_mouse_relative: Option<bool>,
    /// Whether mouse movement is captured into recordings at all.
    pub record_mouse_movement: Option<bool>,
    /// Touchscreen contacts become touch paths in recordings (Linux).
    #[serde(default)]
    pub record_touch: Option<bool>,
    /// Physical controller input becomes virtual controller blocks.
    #[serde(default)]
    pub record_controller: Option<bool>,
    /// Stopping a recording opens a review before blocks are inserted;
    /// on unless turned off.
    #[serde(default)]
    pub review_recordings: Option<bool>,
    /// Set once the emergency stop default was added to saved bindings.
    pub emergency_stop_seeded: Option<bool>,
    /// The local webhook server for `WhenWebhook` triggers; off by default.
    #[serde(default)]
    pub webhook_enabled: Option<bool>,
    #[serde(default)]
    pub webhook_port: Option<u16>,
    /// Requests must carry this, so other programs can't fire macros blindly.
    #[serde(default)]
    pub webhook_token: Option<String>,
    /// The browser bridge the Blockwork extension connects to; off by default.
    #[serde(default)]
    pub browser_enabled: Option<bool>,
    #[serde(default)]
    pub browser_port: Option<u16>,
    /// The extension and Blockwork each prove they know this before talking.
    #[serde(default)]
    pub browser_key: Option<String>,
    /// Set once a browser has paired; the Browser palette category stays shown after.
    #[serde(default)]
    pub browser_unlocked: Option<bool>,
    /// Talk to community.canary.blockworked.com, the in-development Community site.
    #[serde(default)]
    pub community_canary: Option<bool>,
    /// Block library index addresses. The built-in one is always used, saved or not.
    #[serde(default)]
    pub block_library_sources: Option<Vec<String>>,
    /// UI language code like "de"; `None` or empty follows the system.
    #[serde(default)]
    pub language: Option<String>,
    /// Multiplies every UI animation's duration: 0 turns animations off,
    /// 1 (the default) is normal, higher is slower.
    #[serde(default)]
    pub animation_speed: Option<f64>,
    /// Seconds the Record button counts down before recording starts; 0
    /// starts at once. `None` means the default of 3.
    #[serde(default)]
    pub recording_countdown_secs: Option<u8>,
    /// How times show: "12h" (with AM/PM), "24h", or `None`/empty to follow
    /// the system locale. Saved times are always 24-hour.
    #[serde(default)]
    pub clock_format: Option<String>,
    /// "light", "dark", or None to follow the system appearance.
    #[serde(default)]
    pub color_scheme: Option<String>,
    /// Agent channel opt-in for `blockwork-agent` (CLI/MCP). Persisted so a
    /// tray daemon picks it up on handshake without a restart.
    #[serde(default)]
    pub agent_enabled: Option<bool>,
    /// Input synthesis gate for agents. Separate from `agent_enabled`,
    /// default off.
    #[serde(default)]
    pub agent_input_allowed: Option<bool>,
}

fn settings_path() -> Result<PathBuf, String> {
    let mut p = super::config_root()?;
    std::fs::create_dir_all(&p).map_err(|e| format!("Failed to create config dir: {e}"))?;
    p.push("settings.json");
    Ok(p)
}

pub fn load_settings() -> AppSettings {
    let Some(path) = settings_path().ok() else {
        return AppSettings::default();
    };
    let Ok(mtime) = std::fs::metadata(&path).and_then(|m| m.modified()) else {
        return AppSettings::default();
    };

    {
        let cache = settings_cache().lock().unwrap();
        if let Some((cached_mtime, settings)) = cache.as_ref()
            && *cached_mtime == mtime
        {
            return settings.clone();
        }
    }

    let settings: AppSettings = std::fs::read_to_string(&path)
        .ok()
        .and_then(|s| serde_json::from_str(&s).ok())
        .unwrap_or_default();
    *settings_cache().lock().unwrap() = Some((mtime, settings.clone()));
    settings
}

pub fn save_settings(settings: &AppSettings) -> Result<(), String> {
    let path = settings_path()?;
    let tmp = path.with_extension("json.tmp");
    let json = serde_json::to_string_pretty(settings)
        .map_err(|e| format!("Failed to serialize settings: {e}"))?;
    std::fs::write(&tmp, json).map_err(|e| format!("Failed to write settings: {e}"))?;
    std::fs::rename(&tmp, &path).map_err(|e| format!("Failed to finalize settings: {e}"))?;
    // Same belt-and-suspenders as `Macro::save` - avoids a stale read if a
    // save and reload land within the same mtime tick.
    *settings_cache().lock().unwrap() = None;
    Ok(())
}

pub fn update_settings<F: FnOnce(&mut AppSettings)>(f: F) {
    let mut settings = load_settings();
    f(&mut settings);
    if let Err(e) = save_settings(&settings) {
        warn!("Failed to save settings: {e}");
    }
}
