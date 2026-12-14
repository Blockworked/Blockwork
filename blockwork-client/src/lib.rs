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
pub use blockwork_core::run_log;
