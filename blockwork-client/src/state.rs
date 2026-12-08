//! The snapshot and other typed data sent to an editor by the daemon.

use blockwork_core::{
    config::UpdateChannel,
    frontend::{InvalidFieldDto, KeyCaptureDto, MacroDto},
    window::CaptureWindow,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// A stopped recording waiting on its review; rows list the first
/// [`blockwork_core::recording::review::PREVIEW_ROWS`] blocks.
#[derive(Serialize, Deserialize, Clone)]
pub struct RecordingReviewDto {
    pub macro_name: String,
    pub summary: blockwork_core::recording::review::Summary,
    pub rows: Vec<blockwork_core::recording::review::Row>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct StateDto {
    pub macro_names: Vec<String>,
    pub macro_selected: Option<usize>,
    pub current_macro: Option<MacroDto>,
    pub global_speed_multiplier: f64,
    pub is_looping: bool,
    pub ipc_active_port: Option<u16>,
    pub ipc_auto_start: bool,
    pub close_to_tray: bool,
    pub start_at_startup: bool,
    pub controller_input_enabled: bool,
    pub controller_deadzone: f64,
    pub virtual_gamepad_enabled: bool,
    pub ui_automation_enabled: bool,
    pub agent_enabled: bool,
    pub agent_input_allowed: bool,

    pub onboarding_done: bool,
    pub palette_layout: String,
    pub key_capture: Option<KeyCaptureDto>,
    pub standalone_key: Option<String>,
    pub can_undo: bool,
    pub can_redo: bool,
    pub recording_phase: RecordingPhaseDto,
    pub recording_countdown_secs: u8,
    pub record_mouse_relative: bool,
    pub record_mouse_movement: bool,
    pub record_touch: bool,
    pub record_controller: bool,
    pub review_recordings: bool,
    /// Whether this platform can record touchscreen contacts at all.
    pub touch_recording_supported: bool,
    pub recording_review: Option<RecordingReviewDto>,
    pub absolute_mouse_position_available: bool,
    pub wayland_session: bool,
    pub page: String,
    pub detector_trainer: TrainerState,
    pub combo_capture: Option<ComboCaptureDto>,
    pub hotkey_bindings: Vec<HotkeyBindingDto>,
    pub named_hotkey_defaults: Vec<NamedHotkeyDefaultDto>,
    pub pending_macro_hotkey: Option<PendingMacroHotkeyDto>,
    pub invalid_field_buffers: Vec<InvalidFieldDto>,
    pub ipc_port_text: String,
    pub ipc_port_invalid: bool,
    pub emulator_available: bool,
    pub grab_available: bool,
    pub razer_permission_warning: bool,
    pub update_channel: UpdateChannel,
    pub update_download_url: String,
    pub supports_self_update: bool,
    pub update_check_state: UpdateCheckStateDto,
    pub triggers_paused: bool,
    pub run_log: Vec<blockwork_core::run_log::Entry>,
    pub import_review: Option<ImportReviewDto>,
    pub globals: Vec<GlobalDto>,
    pub templates: Vec<TemplateDto>,
    /// Names only; values stay in the keyring.
    pub secret_names: Vec<String>,
    /// Every macro, for the library.
    pub library: Vec<LibraryEntryDto>,
    /// Block ids with a breakpoint in the open macro.
    pub breakpoints: Vec<String>,
    /// Ids of macros paused by the debugger.
    pub paused_macros: Vec<String>,
    /// Strands waiting at a breakpoint or step, with their variables.
    pub paused_strands: Vec<blockwork_core::macros::debug::PausedStrand>,
    /// What the open macro may do without asking; `None` when it's trusted.
    pub permissions: Option<Vec<String>>,
    pub webhook: WebhookDto,
    pub browser: blockwork_core::browser::Status,
    /// Whether the open macro has Browser blocks.
    pub macro_uses_browser: bool,
    pub block_library: LibraryDto,
    pub pack_review: Option<PackReviewDto>,
    pub community: CommunityDto,
    /// UI language code; empty follows the system.
    pub language: String,
    /// UI animation duration multiplier; 0 is instant, 1 normal.
    pub animation_speed: f64,
    /// "12h", "24h", or empty to follow the system locale.
    pub clock_format: String,
    /// "light", "dark", or empty to follow the system appearance.
    pub color_scheme: String,
}

/// One macro as the library lists it.
#[derive(Serialize, Deserialize, Clone)]
pub struct LibraryEntryDto {
    pub id: String,
    pub name: String,
    pub folder: String,
    pub always_listen: bool,
    /// Whether it has trigger strands (anything but When Ran and custom blocks).
    pub has_triggers: bool,
    /// Asks before risky abilities (see `blockwork_core::permissions`).
    pub restricted: bool,
}

/// A global variable as the settings page lists it.
#[derive(Serialize, Deserialize, Clone)]
pub struct GlobalDto {
    pub name: String,
    pub value: String,
}

/// One non-default `MacroSettings` field an import wants confirmed - see
/// `commands::non_default_macro_settings`.
#[derive(Serialize, Deserialize, Clone)]
pub struct CustomMacroSettingDto {
    pub key: String,
    pub label: String,
    pub enabled: bool,
}

/// One thing an imported macro can do - see `commands::macro_capabilities`.
#[derive(Serialize, Deserialize, Clone)]
pub struct CapabilityDto {
    pub kind: String,
    pub label: String,
    /// Runs commands, goes online or writes files.
    pub risky: bool,
    /// Asks first unless allowed (see `blockwork_core::permissions::GUARDED`).
    pub guarded: bool,
}

/// What the user reviews before the staged `pending_import` macro is added.
#[derive(Serialize, Deserialize, Clone)]
pub struct ImportReviewDto {
    pub name: String,
    /// Every macro in a bundle; one name for a single macro.
    pub macros: Vec<String>,
    /// What upgrading older macros changed.
    pub notes: Vec<String>,
    pub capabilities: Vec<CapabilityDto>,
    pub custom_settings: Vec<CustomMacroSettingDto>,
}

/// One entry in the "Open App" picker's list - see `installed_apps`.
/// `command` is the ready-to-launch string an `InstructionKind::OpenApp` stores
/// as-is; `icon`, when present, is a `data:` URI.
#[derive(Serialize, Deserialize, Clone)]
pub struct AppEntryDto {
    pub name: String,
    pub command: String,
    pub icon: Option<String>,
    pub window: String,
    pub process: String,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct RecordingPhaseDto {
    pub phase: String,
    pub countdown: Option<u8>,
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(tag = "type")]
pub enum HotkeyActionDto {
    RunMacro,
    StopLoop,
    EmergencyStop,
    NextMacro,
    PrevMacro,
    StartRecordingImmediate,
    StopRecording,
    Undo,
    Redo,
    CaptureExample,
    CaptureNegative,
    RunSpecificMacro { macro_id: String },
}

#[derive(Serialize, Deserialize, Clone)]
pub struct HotkeyBindingDto {
    pub binding_index: usize,
    pub action: HotkeyActionDto,
    pub combo_display: String,
    pub macro_name: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct NamedHotkeyDefaultDto {
    pub action: HotkeyActionDto,
    pub combo_display: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct ComboCaptureDto {
    pub kind: String,
    pub action: Option<HotkeyActionDto>,
    pub binding_index: Option<usize>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct PendingMacroHotkeyDto {
    pub macro_index: Option<usize>,
    pub combo_display: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct UpdateCheckStateDto {
    pub state: String,
    pub version: Option<String>,
    pub error: Option<String>,
}

/// One library source as Settings lists it.
#[derive(Serialize, Deserialize, Clone)]
pub struct SourceDto {
    pub url: String,
    pub name: String,
    pub error: String,
    pub packs: usize,
    /// The built-in library, which can't be removed.
    pub builtin: bool,
}

/// One pack the library offers.
#[derive(Serialize, Deserialize, Clone)]
pub struct PackDto {
    /// `source` and `id` together; what `review_block_pack` takes.
    pub key: String,
    pub id: String,
    pub name: String,
    pub description: String,
    pub author: String,
    pub version: String,
    pub blocks: Vec<String>,
    pub source: String,
    /// Published by the Blockworked team; shows a verified badge.
    pub official: bool,
    /// The version the open macro has, or empty.
    pub installed: String,
    /// Installed, but the library has a different file.
    pub update: bool,
    pub available: bool,
    pub sha256: String,
    /// What its blocks can do, as the library lists it.
    pub capabilities: Vec<CapabilityDto>,
    /// Milliseconds since 1970, or 0 when the library doesn't say.
    pub updated: u64,
    pub created: u64,
    pub comments: u64,
    /// From the community site, which has comments and older versions.
    pub community: bool,
    /// The pack's page on the site, or empty.
    pub page: String,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct LibraryDto {
    pub loaded: bool,
    pub loading: bool,
    pub sources: Vec<SourceDto>,
    pub packs: Vec<PackDto>,
    /// The key of the pack being downloaded.
    pub fetching: String,
    pub error: String,
}

/// What the user reviews before a pack's blocks join the open macro.
#[derive(Serialize, Deserialize, Clone)]
pub struct PackReviewDto {
    pub name: String,
    pub description: String,
    pub author: String,
    pub version: String,
    /// Where it came from: a library's name, or the file.
    pub source: String,
    /// Checked against the hash its library lists.
    pub verified: bool,
    pub blocks: Vec<String>,
    /// Blocks the macro already has, which this replaces.
    pub replaces: Vec<String>,
    pub capabilities: Vec<CapabilityDto>,
    pub notes: Vec<String>,
    pub macro_name: String,
}

#[derive(Serialize, Deserialize, Clone, Default, Debug, PartialEq)]
pub struct UserDto {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub avatar: String,
    /// Public id, as in /authors/<id>.
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub page: String,
    #[serde(default)]
    pub official: bool,
    #[serde(default)]
    pub banned: bool,
}

/// One piece of background work the UI waits on: signing in, posting a
/// comment, publishing.
#[derive(Serialize, Deserialize, Clone, Default)]
pub struct TaskDto {
    pub running: bool,
    pub error: String,
    /// What finished, for a confirmation.
    pub message: String,
    /// Counts finishes, so the UI can tell one from the next.
    pub done: u64,
}

#[derive(Serialize, Deserialize, Clone, Default)]
pub struct CommunityDto {
    pub site: String,
    pub canary: bool,
    pub signed_in: bool,
    pub user: UserDto,
    /// The page the browser was sent to, while a sign-in waits.
    pub sign_in_url: String,
    pub revision: u64,
    pub tasks: BTreeMap<String, TaskDto>,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct WebhookDto {
    pub enabled: bool,
    pub port: u16,
    /// Set when the port couldn't be opened.
    pub error: String,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct TemplateDto {
    pub id: String,
    pub name: String,
    pub description: String,
    pub icon: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Feedback {
    pub ok: bool,
    pub message: String,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct TrainerState {
    pub armed: Option<CaptureWindow>,
    pub pending: bool,
    pub busy: bool,
    pub revision: u64,
    pub feedback: Option<Feedback>,
}
