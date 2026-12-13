//! Error and crash output, the same as the Qt app's: tracing's formatter on
//! stderr with `log` records (GPUI, wgpu) forwarded into it. A panic prints
//! Rust's default message to stderr, as in Qt.

pub fn install() {
    // Same formatter and filter as blockwork-qt, on stderr: a prompt's stdout
    // carries its replies to the daemon.
    let _ = tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .try_init();
    // try_init already bridges `log` with default features; this is a no-op then.
    let _ = tracing_log::LogTracer::init();
}
