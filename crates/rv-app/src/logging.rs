//! Process tracing with redacted output, bridged to [`AppLogger`] for frontend rows.

use std::io::{self, Write};
use std::sync::OnceLock;

use rv_core::{FrontendLogEntry, FrontendLogLevel};
use rv_secrets::{AppLogger, redact_sensitive_text};
use tracing_subscriber::fmt::MakeWriter;

/// Install a global fmt subscriber once. Later calls are ignored.
///
/// Every formatted record is redacted before it reaches stderr, so a token
/// that leaks into a span field does not land in the terminal.
pub fn init_tracing() {
    static INSTALLED: OnceLock<()> = OnceLock::new();
    if INSTALLED.get().is_some() {
        return;
    }
    if tracing_subscriber::fmt()
        .with_max_level(env_level())
        .with_writer(RedactingStderr)
        .try_init()
        .is_ok()
    {
        let _ = INSTALLED.set(());
    }
}

fn env_level() -> tracing::Level {
    match std::env::var("RUST_LOG")
        .ok()
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
    {
        Some("trace") => tracing::Level::TRACE,
        Some("debug") => tracing::Level::DEBUG,
        Some("warn") => tracing::Level::WARN,
        Some("error") => tracing::Level::ERROR,
        _ => tracing::Level::INFO,
    }
}

/// Write a frontend log row and mirror a redacted copy onto the tracing bus.
pub(crate) fn write_frontend_log(
    logger: &AppLogger,
    entry: &FrontendLogEntry,
) -> Result<(), rv_secrets::DiagnosticsError> {
    logger.write_now(entry)?;
    let message = redact_sensitive_text(&entry.message);
    let source = redact_sensitive_text(&entry.source);
    match entry.level {
        FrontendLogLevel::Info => tracing::info!(%source, "{message}"),
        FrontendLogLevel::Warn => tracing::warn!(%source, "{message}"),
        FrontendLogLevel::Error => tracing::error!(%source, "{message}"),
    }
    Ok(())
}

#[derive(Clone, Copy)]
struct RedactingStderr;

struct RedactingBuffer(Vec<u8>);

impl<'a> MakeWriter<'a> for RedactingStderr {
    type Writer = RedactingBuffer;

    fn make_writer(&'a self) -> Self::Writer {
        RedactingBuffer(Vec::new())
    }
}

impl Write for RedactingBuffer {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        if self.0.is_empty() {
            return Ok(());
        }
        let text = String::from_utf8_lossy(&self.0);
        let redacted = redact_sensitive_text(&text);
        let mut stderr = io::stderr().lock();
        stderr.write_all(redacted.as_bytes())?;
        stderr.flush()?;
        self.0.clear();
        Ok(())
    }
}

impl Drop for RedactingBuffer {
    fn drop(&mut self) {
        let _ = self.flush();
    }
}
