//! Telemetry init: a JSON (or pretty) stdout subscriber matching the
//! substrate log contract, plus an optional OTLP trace exporter.

use std::io::{self, IsTerminal as _};

use opentelemetry::trace::TracerProvider as _;
use opentelemetry_otlp::WithExportConfig as _;
use opentelemetry_sdk::Resource;
use opentelemetry_sdk::trace::SdkTracerProvider;
use tracing::Subscriber;
use tracing_subscriber::Layer;
use tracing_subscriber::layer::SubscriberExt;
use tracing_subscriber::registry::LookupSpan;
use tracing_subscriber::util::SubscriberInitExt;

use crate::log_fields::{JsonContract, SpanFieldLayer, StaticFields};
use crate::nonblocking::{DEFAULT_CAPACITY, NonBlockingWriter};

/// Configuration for [`init_telemetry`].
pub struct TelemetryConfig {
    /// Logical app name stamped on every log record (e.g. `"escurel"`).
    pub app: String,
    /// Deployment environment: `"nonprod" | "prod" | "dev"`.
    pub env: String,
    /// Build version string.
    pub version: String,
    /// OTLP/gRPC endpoint. `None` → traces are a no-op (dev/laptop).
    pub otlp_endpoint: Option<String>,
    /// `true` → JSON logs (production); `false` → pretty logs (dev).
    pub json_logs: bool,
}

/// Errors raised while installing telemetry.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// A global subscriber was already installed in this process.
    #[error("a global tracing subscriber is already installed: {0}")]
    AlreadyInstalled(String),
    /// The OTLP exporter could not be built.
    #[error("failed to build OTLP exporter: {0}")]
    Otlp(String),
}

/// Dropped on shutdown to flush the OTLP exporter. Holding `None` for
/// the provider means traces were a no-op.
pub struct TelemetryGuard {
    provider: Option<SdkTracerProvider>,
    /// The stdout log writer: flushed on drop so the last lines of a graceful stop are not lost.
    logs: Option<NonBlockingWriter>,
}

impl TelemetryGuard {
    /// Whether an OTLP exporter is active (false in the no-op case).
    pub fn has_otlp(&self) -> bool {
        self.provider.is_some()
    }
}

impl Drop for TelemetryGuard {
    fn drop(&mut self) {
        if let Some(logs) = self.logs.take() {
            logs.flush_within(std::time::Duration::from_secs(1));
        }
        if let Some(provider) = self.provider.take() {
            // Best-effort flush; shutdown errors are not actionable here.
            let _ = provider.shutdown();
        }
    }
}

/// Build the JSON log layer matching the substrate contract, writing to
/// `writer`. Exposed for tests so they can install a scoped subscriber
/// with an in-memory `MakeWriter` and exercise the real formatter.
///
/// The returned layer also captures span fields (e.g. `request_id`) so
/// they are flattened onto child event records.
pub fn json_log_layer<S, W>(cfg: &TelemetryConfig, writer: W) -> Box<dyn Layer<S> + Send + Sync>
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    W: for<'a> tracing_subscriber::fmt::MakeWriter<'a> + Send + Sync + 'static,
{
    let statics = StaticFields {
        app: cfg.app.clone(),
        env: cfg.env.clone(),
        version: cfg.version.clone(),
    };
    let fmt_layer = tracing_subscriber::fmt::layer()
        .with_writer(writer)
        .event_format(JsonContract { statics });

    // SpanFieldLayer must run so span fields are stashed for the
    // formatter to hoist onto records.
    Box::new(SpanFieldLayer.and_then(fmt_layer))
}

/// Build the human-readable (non-JSON) log layer writing to `writer`, with
/// ANSI styling explicitly controlled by `ansi`.
///
/// Exposed for tests (mirroring [`json_log_layer`]) and shared with
/// [`init_telemetry`] so the production path and tests exercise the same
/// formatter configuration.
pub fn pretty_log_layer<S, W>(writer: W, ansi: bool) -> Box<dyn Layer<S> + Send + Sync>
where
    S: Subscriber + for<'a> LookupSpan<'a>,
    W: for<'a> tracing_subscriber::fmt::MakeWriter<'a> + Send + Sync + 'static,
{
    let fmt_layer = tracing_subscriber::fmt::layer()
        .with_ansi(ansi)
        .with_writer(writer);
    Box::new(fmt_layer)
}

/// Decide whether the non-JSON stdout formatter should emit ANSI escape codes.
///
/// Disabled when:
/// - `NO_COLOR` is set and non-empty (<https://no-color.org/>),
/// - stdout is not an interactive terminal (e.g. redirected to `server.log` or piped),
/// - running on Windows unless a modern VT-capable terminal (`WT_SESSION` or
///   `TERM_PROGRAM`) is present, avoiding raw escape garbage in `conhost.exe`.
fn should_use_ansi(
    is_windows: bool,
    stdout_is_tty: bool,
    no_color: Option<&str>,
    wt_session: Option<&str>,
    term_program: Option<&str>,
) -> bool {
    if no_color.is_some_and(|v| !v.is_empty()) {
        return false;
    }
    if !stdout_is_tty {
        return false;
    }
    if is_windows {
        let has_wt = wt_session.is_some_and(|v| !v.is_empty());
        let has_term_program = term_program.is_some_and(|v| !v.is_empty());
        return has_wt || has_term_program;
    }
    true
}

fn stdout_supports_ansi() -> bool {
    should_use_ansi(
        cfg!(windows),
        io::stdout().is_terminal(),
        std::env::var("NO_COLOR").ok().as_deref(),
        std::env::var("WT_SESSION").ok().as_deref(),
        std::env::var("TERM_PROGRAM").ok().as_deref(),
    )
}

/// The level filter [`init_telemetry`] installs: the `RUST_LOG` directives
/// when set (and parseable), else `info`. Previously NO filter was
/// installed — every process embedding the gateway (a demo, an
/// application's test harness) was flooded with hyper/reqwest TRACE
/// lines, and `RUST_LOG` was silently ignored.
/// `info`, except the CRDT library, which logs one INFO line per document it touches: a migration of
/// a 20,000-page tenant otherwise buries every line that matters.
const DEFAULT_FILTER: &str = "info,loro_internal=warn";

fn env_filter(rust_log: Option<&str>) -> tracing_subscriber::EnvFilter {
    match rust_log {
        Some(v) if !v.trim().is_empty() => tracing_subscriber::EnvFilter::try_new(v)
            .unwrap_or_else(|_| tracing_subscriber::EnvFilter::new(DEFAULT_FILTER)),
        _ => tracing_subscriber::EnvFilter::new(DEFAULT_FILTER),
    }
}

/// Build the global subscriber and install it. Returns a guard that
/// flushes the OTLP exporter (if any) on drop.
///
/// The subscriber is filtered by [`env_filter`] (`RUST_LOG`, default
/// `info`). This installs a **process-global** subscriber and may be
/// called at most once per process. Tests that need the formatter in
/// isolation use [`json_log_layer`] with `with_default` instead.
pub fn init_telemetry(cfg: TelemetryConfig) -> Result<TelemetryGuard, Error> {
    let statics = StaticFields {
        app: cfg.app.clone(),
        env: cfg.env.clone(),
        version: cfg.version.clone(),
    };

    // Optional OTLP trace pipeline.
    let (otel_layer, provider) = match &cfg.otlp_endpoint {
        Some(endpoint) => {
            let exporter = opentelemetry_otlp::SpanExporter::builder()
                .with_tonic()
                .with_endpoint(endpoint.clone())
                .build()
                .map_err(|e| Error::Otlp(e.to_string()))?;
            let resource = Resource::builder()
                .with_service_name(cfg.app.clone())
                .build();
            let provider = SdkTracerProvider::builder()
                .with_batch_exporter(exporter)
                .with_resource(resource)
                .build();
            let tracer = provider.tracer(cfg.app.clone());
            let layer = tracing_opentelemetry::layer().with_tracer(tracer);
            (Some(layer), Some(provider))
        }
        None => (None, None),
    };

    let registry = tracing_subscriber::registry()
        .with(env_filter(std::env::var("RUST_LOG").ok().as_deref()))
        .with(SpanFieldLayer)
        .with(otel_layer);

    // Logs go to stdout (the substrate contract) through a bounded queue and one writer thread, so a
    // log consumer that stops reading can never stall the gateway (see `nonblocking`).
    let logs = NonBlockingWriter::new(io::stdout(), DEFAULT_CAPACITY, drop_notice(&statics));

    let install = if cfg.json_logs {
        let fmt_layer = tracing_subscriber::fmt::layer()
            .with_writer(logs.clone())
            .event_format(JsonContract { statics });
        registry.with(fmt_layer).try_init()
    } else {
        let fmt_layer = pretty_log_layer(logs.clone(), stdout_supports_ansi());
        registry.with(fmt_layer).try_init()
    };

    install.map_err(|e| Error::AlreadyInstalled(e.to_string()))?;

    Ok(TelemetryGuard {
        provider,
        logs: Some(logs),
    })
}

/// The line the writer emits once a log consumer that stopped reading is back: how much was lost.
fn drop_notice(statics: &StaticFields) -> crate::nonblocking::DropNotice {
    let (app, env, version) = (
        statics.app.clone(),
        statics.env.clone(),
        statics.version.clone(),
    );
    Box::new(move |n| {
        let ts = time::OffsetDateTime::now_utc()
            .format(&time::format_description::well_known::Rfc3339)
            .unwrap_or_default();
        let mut line = serde_json::json!({
            "ts": ts, "level": "warn", "app": app, "env": env, "version": version,
            "msg": "logs.dropped", "dropped": n,
            "detail": "log lines were dropped because the log consumer was not reading",
        })
        .to_string()
        .into_bytes();
        line.push(b'\n');
        line
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `EnvFilter`'s `Display` renders its directives — the stable way to
    /// assert what a filter was built from.
    #[test]
    fn env_filter_defaults_to_info_and_honours_rust_log() {
        // `loro_internal` logs at INFO for every document it touches (thousands of lines per
        // migrated tenant): quiet by default, an explicit RUST_LOG still wins.
        assert_eq!(env_filter(None).to_string(), "loro_internal=warn,info");
        assert_eq!(env_filter(Some("")).to_string(), "loro_internal=warn,info");
        assert_eq!(
            env_filter(Some("  ")).to_string(),
            "loro_internal=warn,info"
        );
        assert_eq!(env_filter(Some("debug")).to_string(), "debug");
        assert_eq!(
            env_filter(Some("info,hyper_util=warn")).to_string(),
            "hyper_util=warn,info"
        );
        // Unparseable directives fall back to `info` rather than panicking
        // at boot.
        assert_eq!(
            env_filter(Some("not==valid==")).to_string(),
            "loro_internal=warn,info"
        );
    }

    #[test]
    fn should_use_ansi_disables_for_non_tty_no_color_and_windows_conhost() {
        // Unix TTY without NO_COLOR -> enabled.
        assert!(should_use_ansi(false, true, None, None, None));
        // Empty NO_COLOR does not disable color (per no-color.org).
        assert!(should_use_ansi(false, true, Some(""), None, None));
        // Non-empty NO_COLOR disables color everywhere.
        assert!(!should_use_ansi(false, true, Some("1"), None, None));
        assert!(!should_use_ansi(
            true,
            true,
            Some("1"),
            Some("wt-123"),
            Some("vscode")
        ));
        // Non-TTY (file redirection / pipe) disables color everywhere.
        assert!(!should_use_ansi(false, false, None, None, None));
        assert!(!should_use_ansi(
            true,
            false,
            None,
            Some("wt-123"),
            Some("vscode")
        ));
        // Classic Windows conhost (no WT_SESSION / TERM_PROGRAM) -> disabled.
        assert!(!should_use_ansi(true, true, None, None, None));
        assert!(!should_use_ansi(true, true, None, Some(""), Some("")));
        // Modern Windows Terminal / VT-capable terminal -> enabled when TTY & no NO_COLOR.
        assert!(should_use_ansi(true, true, None, Some("wt-session"), None));
        assert!(should_use_ansi(true, true, None, None, Some("vscode")));
    }

    #[test]
    fn pretty_log_layer_omits_ansi_when_disabled_and_emits_when_enabled() {
        use std::sync::{Arc, Mutex};

        #[derive(Clone)]
        struct BufWriter(Arc<Mutex<Vec<u8>>>);
        impl io::Write for BufWriter {
            fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
                self.0.lock().unwrap().extend_from_slice(buf);
                Ok(buf.len())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for BufWriter {
            type Writer = BufWriter;
            fn make_writer(&'a self) -> Self::Writer {
                self.clone()
            }
        }

        let no_ansi_buf = Arc::new(Mutex::new(Vec::new()));
        let no_ansi_layer = pretty_log_layer(BufWriter(no_ansi_buf.clone()), false);
        tracing::subscriber::with_default(
            tracing_subscriber::registry().with(no_ansi_layer),
            || {
                let span = tracing::info_span!("req", workspace = "personal");
                let _g = span.enter();
                tracing::info!(tool = "update_page", "plain line");
            },
        );
        let plain = String::from_utf8(no_ansi_buf.lock().unwrap().clone()).unwrap();
        assert!(plain.contains("plain line"), "got: {plain:?}");
        assert!(
            !plain.contains("\x1b["),
            "ANSI disabled layer must emit no escape sequences, got: {plain:?}"
        );

        let ansi_buf = Arc::new(Mutex::new(Vec::new()));
        let ansi_layer = pretty_log_layer(BufWriter(ansi_buf.clone()), true);
        tracing::subscriber::with_default(tracing_subscriber::registry().with(ansi_layer), || {
            tracing::info!("colored line");
        });
        let colored = String::from_utf8(ansi_buf.lock().unwrap().clone()).unwrap();
        assert!(colored.contains("colored line"), "got: {colored:?}");
        assert!(
            colored.contains("\x1b["),
            "ANSI enabled layer should emit escape sequences, got: {colored:?}"
        );
    }
}
