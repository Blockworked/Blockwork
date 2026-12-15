//! Toolkit-independent data and daemon connection for Blockwork editors.

#[cfg(feature = "desktop")]
pub mod daemon;
#[cfg(feature = "desktop")]
pub mod i18n;
#[cfg(feature = "desktop")]
pub mod native_icon;
pub mod state;
#[cfg(feature = "desktop")]
pub use blockwork_core::config::Interface;
pub use blockwork_core::frontend::catalog;
pub use blockwork_core::http;
pub use blockwork_core::input::touch;
pub use blockwork_core::run_log;

/// Returns the appearance preference before the daemon sends its first snapshot.
#[cfg(feature = "desktop")]
pub fn saved_color_scheme() -> String {
    blockwork_core::config::load_settings()
        .color_scheme
        .unwrap_or_default()
}
