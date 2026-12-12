//! Error and crash output, the same as the Qt app's: tracing's formatter on
//! stderr with `log` records (GPUI, wgpu) forwarded into it. A panic prints
//! Rust's default message to stderr, as in Qt.

pub fn install() {
    // Same subscriber and filter as blockwork-qt, so both logs read alike.
    let _ = tracing_subscriber::fmt().try_init();
    // try_init already bridges `log` with default features; this is a no-op then.
    let _ = tracing_log::LogTracer::init();
}
