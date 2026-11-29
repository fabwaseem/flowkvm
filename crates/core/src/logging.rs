//! Logging: `tracing` with a non-blocking rolling file writer (the writer thread does the disk
//! I/O, never the input path). Set `FLOWKVM_LOG_STDERR=1` to also log to stderr.

use std::path::Path;
use std::sync::OnceLock;
use tracing_subscriber::{fmt, layer::SubscriberExt, reload, util::SubscriberInitExt, EnvFilter};

static RELOAD: OnceLock<reload::Handle<EnvFilter, tracing_subscriber::Registry>> = OnceLock::new();

fn filter(level: &str) -> EnvFilter {
    let level = match level.to_ascii_lowercase().as_str() {
        l @ ("error" | "warn" | "info" | "debug" | "trace") => l.to_string(),
        _ => "info".into(),
    };
    EnvFilter::new(format!(
        "warn,flowkvm={level},flowkvm_core={level},flowkvm_networking={level}"
    ))
}

/// Initialise global logging once. Returns the guard that flushes the file writer on drop.
pub fn init(home: &Path, level: &str) -> Option<tracing_appender::non_blocking::WorkerGuard> {
    if RELOAD.get().is_some() {
        return None;
    }
    let dir = home.join("logs");
    let _ = std::fs::create_dir_all(&dir);
    let appender = tracing_appender::rolling::daily(dir, "flowkvm.log");
    let (nb, guard) = tracing_appender::non_blocking(appender);
    let (filter_layer, handle) = reload::Layer::new(filter(level));
    let stderr = std::env::var_os("FLOWKVM_LOG_STDERR")
        .map(|_| fmt::layer().with_writer(std::io::stderr).with_target(false));
    let ok = tracing_subscriber::registry()
        .with(filter_layer)
        .with(fmt::layer().with_writer(nb).with_ansi(false))
        .with(stderr)
        .try_init()
        .is_ok();
    if ok {
        let _ = RELOAD.set(handle);
        Some(guard)
    } else {
        None
    }
}

pub fn set_level(level: &str) -> Result<(), String> {
    match RELOAD.get() {
        Some(h) => h.reload(filter(level)).map_err(|e| e.to_string()),
        None => Ok(()),
    }
}
