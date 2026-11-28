//! Logging setup.
//!
//! * **Development** (`debug_assertions`): TRACE for our crates, INFO for
//!   dependencies; pretty coloured console + plain-text daily file.
//! * **Release**: INFO, JSON lines, daily rotation, 14 files kept.
//! * Override with `NOTEBOOK_LOG` (EnvFilter syntax), e.g.
//!   `NOTEBOOK_LOG=notebook_storage_sqlite=trace,info`.
//!
//! Privacy: callers log ids, sizes and counts — never note content (see
//! `notebook_app::redact::Redacted`).

use std::path::Path;
use tracing_appender::non_blocking::WorkerGuard;
use tracing_appender::rolling::{Builder, Rotation};
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::util::SubscriberInitExt;
use tracing_subscriber::{fmt, EnvFilter, Layer};

pub const ENV_VAR: &str = "NOTEBOOK_LOG";
const DEV_FILTER: &str = "info,ui=debug,notebook=trace,notebook_lib=trace,notebook_app=trace,notebook_domain=trace,notebook_storage_sqlite=trace,notebook_platform=trace";
const RELEASE_FILTER: &str = "info";

/// Keep the returned guard alive for the app's lifetime (it flushes on drop).
pub fn init(log_dir: &Path, dev: bool) -> Option<WorkerGuard> {
    let filter = EnvFilter::try_from_env(ENV_VAR)
        .unwrap_or_else(|_| EnvFilter::new(if dev { DEV_FILTER } else { RELEASE_FILTER }));

    let appender = Builder::new()
        .rotation(Rotation::DAILY)
        .filename_prefix("notebook")
        .filename_suffix("log")
        .max_log_files(14)
        .build(log_dir);

    let (file_layer, guard) = match appender {
        Ok(a) => {
            let (writer, guard) = tracing_appender::non_blocking(a);
            let layer = if dev {
                fmt::layer().with_writer(writer).with_ansi(false).with_target(true).with_thread_ids(true).boxed()
            } else {
                fmt::layer().json().with_writer(writer).with_current_span(true).boxed()
            };
            (Some(layer), Some(guard))
        }
        Err(e) => {
            eprintln!("notebook: file logging disabled ({e})");
            (None, None)
        }
    };
    let console = dev.then(|| fmt::layer().pretty().with_writer(std::io::stderr).boxed());

    let result = tracing_subscriber::registry().with(filter).with(file_layer).with(console).try_init();
    if let Err(e) = result {
        eprintln!("notebook: logging already initialised ({e})");
    }
    install_panic_hook();
    guard
}

/// Panics are logged (with location) before the default hook runs.
fn install_panic_hook() {
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let location = info.location().map(|l| format!("{}:{}", l.file(), l.line())).unwrap_or_default();
        tracing::error!(%location, "panic: {info}");
        default(info);
    }));
}
