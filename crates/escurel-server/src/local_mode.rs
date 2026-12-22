//! Cross-platform multi-workspace local mode (`ESCUREL_MODE=local`).
//!
//! Provides:
//! - OS-local config/data directories for macOS, Windows, and Linux (strictly
//!   keeping `escurel.duckdb`, WALs, lockfiles, and bearer tokens out of any
//!   synced OneDrive / Google Drive folder);
//! - `ESCUREL_MODE=server|local` and `ESCUREL_LOG_FORMAT=auto|pretty|json`;
//! - Local shared bearer token (`0600` file, constant-time verification when
//!   OIDC is unset);
//! - Single-instance advisory `server.lock` storing `{pid, url, workspaces, started_at}`;
//! - Multi-workspace HTTP/WS router (`/w/<name>/mcp`, `/w/<name>/readyz`,
//!   `/w/<name>/ingest/upload`, `/w/<name>/ingest`, `/w/<name>/blob/*`,
//!   `/w/<name>/ws`, plus root default-workspace aliases and loopback `POST /shutdown`).

use std::collections::{BTreeMap, HashSet};
use std::fs::File;
use std::io::Read as _;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::extract::rejection::JsonRejection;
use axum::extract::{
    ConnectInfo, DefaultBodyLimit, Path as AxumPath, RawQuery, State, WebSocketUpgrade,
};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use escurel_index::embedding_space::EmbeddingSpaceOutcome;
pub use escurel_local::{
    DEFAULT_LOCAL_LISTEN_HTTP, LocalBearerToken, LocalInstanceLock, ServerLockInfo, TargetOs,
    paths_overlap,
};
use escurel_local::{EnvLookup, LockError, TokenError, WorkspaceLayout};
use escurel_obs::{Metrics, TelemetryGuard};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::{RwLock, oneshot, watch};
use tokio::task::JoinHandle;
use tower_http::cors::CorsLayer;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

use crate::config::{ConfigError, EmbeddingProvider, EnvSource, EscurelConfig, RebuildIndexOnBoot};
use crate::health::{PeerSyncStatus, ReadinessProbe, ReadinessReport, WatchError, WatchStatus};
use crate::mcp::{IngestRequest, IngestUploadRequest, JsonRpcRequest};
use crate::server::{
    AppState, EVICT_SWEEP_INTERVAL, ServerConfig, ServerError, ServerHandle, build_app_state,
    healthz, install_telemetry_with_format, openapi_json, spawn_metrics, version,
};
use crate::session::DEFAULT_IDLE_TTL;

/// Default BM25 FTS refresh cadence (seconds) when `ESCUREL_MODE=local`.
pub const DEFAULT_LOCAL_FTS_REFRESH_SECS: u64 = 2;

/// Default chunk count threshold above which switching embedding models in
/// `ESCUREL_MODE=local` requires `--confirm-reembed` (or `confirm_reembed = true`).
pub const DEFAULT_REEMBED_CONFIRM_THRESHOLD: u64 = 100;

/// Maximum number of `.corrupt.*` DuckDB quarantine backups retained per workspace.
const MAX_CORRUPT_BACKUPS_PER_WORKSPACE: usize = 3;

/// Notice recorded when a corrupted local `escurel.duckdb` is automatically
/// quarantined and rebuilt from canonical `markdown/` + `blobs/`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct CorruptionRecoveryNotice {
    pub notice: String,
    pub quarantined_db: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub quarantined_wal: Option<String>,
    pub recovered_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmedReembedNotice {
    pub workspace: String,
    pub old_model: String,
    pub new_model: String,
    pub chunk_count: u64,
}

/// Typed summary returned by [`preflight_local_workspaces`] after `server.lock`
/// is held by the booting local instance.
#[derive(Debug, Clone, Default)]
pub struct PreflightReport {
    pub recovery_notices: BTreeMap<String, CorruptionRecoveryNotice>,
    pub reembed_notices: Vec<ConfirmedReembedNotice>,
}

impl From<TokenError> for ConfigError {
    fn from(err: TokenError) -> Self {
        match err {
            TokenError::Io { path, source } => ConfigError::ReadFile {
                path: path.display().to_string(),
                source,
            },
            TokenError::Empty { path } => ConfigError::InvalidValue {
                var: "ESCUREL_LOCAL_TOKEN_FILE",
                value: path.display().to_string(),
                reason: "local bearer token file must not be empty",
            },
            TokenError::Symlink { path } => ConfigError::InvalidValue {
                var: "ESCUREL_LOCAL_TOKEN_FILE",
                value: path.display().to_string(),
                reason: "local bearer token path must not be a symlink",
            },
            TokenError::InsecureFilePermissions { path, mode } => ConfigError::InvalidValue {
                var: "ESCUREL_LOCAL_TOKEN_FILE",
                value: format!("{} (mode {mode:04o})", path.display()),
                reason: "local bearer token file must have 0600 permissions (no group/other access) on Unix",
            },
            TokenError::InsecureParentPermissions { path, mode } => ConfigError::InvalidValue {
                var: "ESCUREL_LOCAL_TOKEN_FILE",
                value: format!("{} (mode {mode:04o})", path.display()),
                reason: "local bearer token parent directory must not be group/world-writable on Unix",
            },
        }
    }
}

impl From<LockError> for ConfigError {
    fn from(err: LockError) -> Self {
        match err {
            LockError::CreateDir { path, source } => ConfigError::DataDir {
                path: path.display().to_string(),
                source,
            },
            LockError::Io { path, source } => ConfigError::ReadFile {
                path: path.display().to_string(),
                source,
            },
            LockError::Parse { path, source } => ConfigError::InvalidValue {
                var: "ESCUREL_SERVER_DATA_DIR",
                value: format!("{}: {source}", path.display()),
                reason: "invalid server.lock metadata",
            },
            LockError::Held { path, detail } => ConfigError::LocalLockHeld {
                path: path.display().to_string(),
                detail,
            },
        }
    }
}

struct EnvSourceLookup<'a>(&'a dyn EnvSource);

impl EnvLookup for EnvSourceLookup<'_> {
    fn get_env(&self, key: &str) -> Option<String> {
        self.0.get(key)
    }
}

fn is_duckdb_lock_error(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    lower.contains("conflicting lock is held") || lower.contains("could not set lock on file")
}

fn is_non_corrupt_fatal_error(lower: &str) -> bool {
    lower.contains("permission denied")
        || lower.contains("eacces")
        || lower.contains("eperm")
        || lower.contains("operation not permitted")
        || lower.contains("read-only")
        || lower.contains("readonly")
        || lower.contains("no space left")
        || lower.contains("enospc")
        || lower.contains("disk full")
        || lower.contains("out of space")
        || lower.contains("storage version")
        || lower.contains("version")
        || lower.contains("incompatible")
        || lower.contains("newer")
        || lower.contains("older")
        || lower.contains("cannot read database written by")
        || lower.contains("extension")
}

fn is_verified_open_corruption_error(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    if is_non_corrupt_fatal_error(&lower) {
        return false;
    }
    lower.contains("corrupt")
        || lower.contains("checksum")
        || lower.contains("malformed")
        || lower.contains("not a valid duckdb")
        || lower.contains("file is not a duckdb")
        || lower.contains("invalid header")
        || lower.contains("bad magic")
        || lower.contains("truncated")
        || lower.contains("unexpected end of file")
        || lower.contains("unexpected eof")
        || lower.contains("block id")
        || lower.contains("out of bounds")
        || lower.contains("database disk image is malformed")
}

fn is_verified_query_corruption_error(msg: &str) -> bool {
    if is_verified_open_corruption_error(msg) {
        return true;
    }
    let lower = msg.to_ascii_lowercase();
    if is_non_corrupt_fatal_error(&lower) {
        return false;
    }
    lower.contains("does not exist") || lower.contains("catalog error")
}

#[derive(Debug, PartialEq, Eq)]
enum DuckdbInspection {
    Healthy {
        stored_model: Option<String>,
        chunk_count: u64,
    },
    Corrupt(String),
}

fn fail_closed_db_error(db_path: &Path, detail: String, reason: &'static str) -> ConfigError {
    ConfigError::InvalidValue {
        var: "ESCUREL_SERVER_DATA_DIR",
        value: format!("{}: {detail}", db_path.display()),
        reason,
    }
}

fn inspect_workspace_duckdb(db_path: &Path) -> Result<DuckdbInspection, ConfigError> {
    let meta = std::fs::metadata(db_path).map_err(|source| ConfigError::ReadFile {
        path: db_path.display().to_string(),
        source,
    })?;
    if meta.len() == 0 {
        return Ok(DuckdbInspection::Corrupt(
            "escurel.duckdb is 0 bytes (truncated)".to_owned(),
        ));
    }

    // Open read-only BEFORE invoking DuckDB so EACCES always fails closed and
    // inspecting a damaged DB never triggers WAL-replay mutation before quarantine.
    let mut header_file = File::open(db_path).map_err(|source| ConfigError::ReadFile {
        path: db_path.display().to_string(),
        source,
    })?;
    let mut header = [0u8; 16];
    let n = header_file
        .read(&mut header)
        .map_err(|source| ConfigError::ReadFile {
            path: db_path.display().to_string(),
            source,
        })?;
    drop(header_file);
    if n < 12 || &header[8..12] != b"DUCK" {
        return Ok(DuckdbInspection::Corrupt(
            "escurel.duckdb header is missing DUCK magic bytes".to_owned(),
        ));
    }

    let flags = escurel_index::Migrator::connection_config()?
        .access_mode(duckdb::AccessMode::ReadOnly)
        .map_err(escurel_index::schema::MigrationError::from)?;
    let conn = match duckdb::Connection::open_with_flags(db_path, flags) {
        Ok(c) => c,
        Err(e) => {
            let msg = e.to_string();
            if is_duckdb_lock_error(&msg) {
                return Err(ConfigError::LocalLockHeld {
                    path: db_path.display().to_string(),
                    detail: msg,
                });
            }
            if is_verified_open_corruption_error(&msg) {
                return Ok(DuckdbInspection::Corrupt(msg));
            }
            return Err(fail_closed_db_error(
                db_path,
                msg,
                "failed to open local escurel.duckdb (non-corruption error; refusing auto-quarantine)",
            ));
        }
    };

    if let Err(e) = escurel_index::Migrator::load_extensions(&conn) {
        return Err(fail_closed_db_error(
            db_path,
            e.to_string(),
            "failed to load DuckDB extensions; refusing auto-quarantine",
        ));
    }

    if let Err(e) = conn.query_row("SELECT count(*) FROM pages", [], |r| r.get::<_, i64>(0)) {
        let msg = e.to_string();
        if is_duckdb_lock_error(&msg) {
            return Err(ConfigError::LocalLockHeld {
                path: db_path.display().to_string(),
                detail: msg,
            });
        }
        if is_verified_query_corruption_error(&msg) {
            return Ok(DuckdbInspection::Corrupt(msg));
        }
        return Err(fail_closed_db_error(
            db_path,
            msg,
            "failed to inspect local escurel.duckdb pages table; refusing auto-quarantine",
        ));
    }

    let chunk_count: i64 = match conn.query_row("SELECT count(*) FROM blocks", [], |r| r.get(0)) {
        Ok(n) => n,
        Err(e) => {
            let msg = e.to_string();
            if is_duckdb_lock_error(&msg) {
                return Err(ConfigError::LocalLockHeld {
                    path: db_path.display().to_string(),
                    detail: msg,
                });
            }
            if is_verified_query_corruption_error(&msg) {
                return Ok(DuckdbInspection::Corrupt(msg));
            }
            return Err(fail_closed_db_error(
                db_path,
                msg,
                "failed to inspect local escurel.duckdb blocks table; refusing auto-quarantine",
            ));
        }
    };

    let stored_model: Option<String> = conn
        .query_row("SELECT model_id FROM embedding_space LIMIT 1", [], |r| {
            r.get(0)
        })
        .ok();

    drop(conn);
    Ok(DuckdbInspection::Healthy {
        stored_model,
        chunk_count: u64::try_from(chunk_count).unwrap_or(0),
    })
}

fn parse_corrupt_stem_sort_key(stem_name: &str) -> (u64, u64) {
    let rest = stem_name
        .strip_prefix("escurel.duckdb.corrupt.")
        .unwrap_or("");
    let mut parts = rest.split('.');
    let ts = parts
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    let seq = parts
        .next()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0);
    (ts, seq)
}

fn prune_old_corrupt_backups(ws_dir: &Path, keep: usize) {
    let Ok(rd) = std::fs::read_dir(ws_dir) else {
        return;
    };
    let mut stems: HashSet<String> = HashSet::new();
    for entry in rd.flatten() {
        let Ok(name) = entry.file_name().into_string() else {
            continue;
        };
        if name.starts_with("escurel.duckdb.corrupt.") {
            let stem = name.strip_suffix(".wal").unwrap_or(&name).to_owned();
            stems.insert(stem);
        }
    }
    if stems.len() <= keep {
        return;
    }
    let mut sorted: Vec<String> = stems.into_iter().collect();
    sorted.sort_by(|a, b| {
        parse_corrupt_stem_sort_key(a)
            .cmp(&parse_corrupt_stem_sort_key(b))
            .then_with(|| a.cmp(b))
    });
    let drop_count = sorted.len() - keep;
    for old_stem in sorted.into_iter().take(drop_count) {
        let _ = std::fs::remove_file(ws_dir.join(&old_stem));
        let _ = std::fs::remove_file(ws_dir.join(format!("{old_stem}.wal")));
    }
}

fn unique_corrupt_stem(ws_dir: &Path, unix_ts: u64) -> PathBuf {
    let base = ws_dir.join(format!("escurel.duckdb.corrupt.{unix_ts}"));
    if !base.exists()
        && !ws_dir
            .join(format!("escurel.duckdb.corrupt.{unix_ts}.wal"))
            .exists()
    {
        return base;
    }
    for seq in 1..10_000 {
        let cand = ws_dir.join(format!("escurel.duckdb.corrupt.{unix_ts}.{seq}"));
        let cand_wal = ws_dir.join(format!("escurel.duckdb.corrupt.{unix_ts}.{seq}.wal"));
        if !cand.exists() && !cand_wal.exists() {
            return cand;
        }
    }
    base
}

fn quarantine_corrupt_duckdb(
    ws_name: &str,
    ws_dir: &Path,
    db_path: &Path,
    wal_path: &Path,
    reason: &str,
) -> Result<CorruptionRecoveryNotice, ConfigError> {
    let unix_ts = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    let quarantine_db = unique_corrupt_stem(ws_dir, unix_ts);
    std::fs::rename(db_path, &quarantine_db).map_err(|source| ConfigError::ReadFile {
        path: db_path.display().to_string(),
        source,
    })?;

    let quarantined_wal = if wal_path.exists() {
        let wal_target = PathBuf::from(format!("{}.wal", quarantine_db.display()));
        std::fs::rename(wal_path, &wal_target).map_err(|source| ConfigError::ReadFile {
            path: wal_path.display().to_string(),
            source,
        })?;
        Some(wal_target.display().to_string())
    } else {
        None
    };

    prune_old_corrupt_backups(ws_dir, MAX_CORRUPT_BACKUPS_PER_WORKSPACE);

    tracing::warn!(
        target: "escurel",
        workspace = %ws_name,
        quarantined_db = %quarantine_db.display(),
        quarantined_wal = ?quarantined_wal,
        reason = %reason,
        "rebuilt_from_corruption: quarantined corrupted local DuckDB and rebuilding cleanly from canonical markdown/ and blobs/"
    );

    Ok(CorruptionRecoveryNotice {
        notice: "rebuilt_from_corruption".to_owned(),
        quarantined_db: quarantine_db.display().to_string(),
        quarantined_wal,
        recovered_at: chrono::Utc::now().to_rfc3339(),
    })
}

fn configured_nonzero_model_id(config: &EscurelConfig) -> Option<String> {
    let custom = config
        .embedding_model
        .as_deref()
        .map(str::trim)
        .filter(|m| !m.is_empty());
    match config.embedding_provider {
        EmbeddingProvider::Zero => None,
        EmbeddingProvider::Gemini => {
            let has_key = config
                .gemini_api_key
                .as_deref()
                .is_some_and(|k| !k.is_empty());
            has_key.then(|| custom.unwrap_or("gemini-embedding-001").to_owned())
        }
        EmbeddingProvider::OpenAi => Some(format!(
            "openai:{}",
            custom.unwrap_or("text-embedding-3-small")
        )),
        EmbeddingProvider::OpenRouter => Some(format!(
            "openrouter:{}",
            custom.unwrap_or("openai/text-embedding-3-small")
        )),
        EmbeddingProvider::Alibaba => {
            Some(format!("alibaba:{}", custom.unwrap_or("text-embedding-v4")))
        }
        EmbeddingProvider::OpenAiCompatible => custom.map(|model| {
            let host = config
                .embedding_openai_base_url
                .as_deref()
                .and_then(|u| reqwest::Url::parse(u.trim()).ok())
                .and_then(|u| u.host_str().map(str::to_owned))
                .unwrap_or_default();
            format!("openai-compatible@{host}:{model}")
        }),
        EmbeddingProvider::EmbeddingGemma => {
            Some(custom.unwrap_or("BAAI/bge-base-en-v1.5").to_owned())
        }
    }
}

/// Preflight check executed strictly in `ESCUREL_MODE=local` AFTER
/// [`LocalInstanceLock::acquire`] and before opening workspace DuckDB indexes:
/// 1. Self-healing: if an existing `<workspace>/escurel.duckdb` fails to open
///    due to verified corruption (0-byte, bad magic header, or corrupt pages),
///    quarantines it (and any `.wal`) to `escurel.duckdb.corrupt.<unix_ts>`
///    (capped at 3 per workspace) so `SingleFileStore` rebuilds cleanly from
///    canonical `markdown/` and `blobs/`. Permission, ENOSPC, extension, and
///    version errors fail closed without modifying `escurel.duckdb`.
/// 2. Re-embed cost guard: if an existing healthy DuckDB's stored embedding model
///    differs from the configured non-zero provider/model AND its chunk count
///    exceeds `[embedding] reembed_confirm_threshold` (default `100`), refuses
///    boot (even under `RebuildIndexOnBoot::Always`) unless `--confirm-reembed`
///    or `[embedding] confirm_reembed = true` is set.
pub fn preflight_local_workspaces(
    config: &EscurelConfig,
    config_path: Option<&Path>,
    cli_confirm_reembed: bool,
) -> Result<PreflightReport, ConfigError> {
    if config.mode != ServerMode::Local {
        return Ok(PreflightReport::default());
    }

    let parsed_toml = match config_path {
        Some(path) if path.exists() => {
            let raw = std::fs::read_to_string(path).map_err(|source| ConfigError::ReadFile {
                path: path.display().to_string(),
                source,
            })?;
            escurel_local::LocalConfig::from_toml_str(&raw).map_err(|source| {
                ConfigError::ParseToml {
                    path: path.display().to_string(),
                    source,
                }
            })?
        }
        _ => escurel_local::LocalConfig::default(),
    };
    let threshold = parsed_toml
        .embedding
        .reembed_confirm_threshold
        .unwrap_or(DEFAULT_REEMBED_CONFIRM_THRESHOLD);
    let confirm_reembed =
        cli_confirm_reembed || parsed_toml.embedding.confirm_reembed.unwrap_or(false);
    let target_model = configured_nonzero_model_id(config);

    let mut report = PreflightReport::default();

    for ws in &config.workspaces {
        let layout = WorkspaceLayout::new(&config.data_dir, &ws.name);
        let ws_dir = layout.ws_dir();
        let db_path = layout.db_path();
        let wal_path = layout.wal_path();

        if !db_path.exists() {
            if config.rebuild_index_on_boot == RebuildIndexOnBoot::IfMissing && wal_path.exists() {
                let unix_ts = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
                let stem = unique_corrupt_stem(&ws_dir, unix_ts);
                let wal_target = PathBuf::from(format!("{}.wal", stem.display()));
                let _ = std::fs::rename(&wal_path, &wal_target);
                prune_old_corrupt_backups(&ws_dir, MAX_CORRUPT_BACKUPS_PER_WORKSPACE);
            }
            continue;
        }

        match inspect_workspace_duckdb(&db_path)? {
            DuckdbInspection::Corrupt(reason) => {
                if config.rebuild_index_on_boot == RebuildIndexOnBoot::IfMissing {
                    let notice =
                        quarantine_corrupt_duckdb(&ws.name, &ws_dir, &db_path, &wal_path, &reason)?;
                    report.recovery_notices.insert(ws.name.clone(), notice);
                }
            }
            DuckdbInspection::Healthy {
                stored_model,
                chunk_count,
            } => {
                let Some(new_model) = target_model.as_deref() else {
                    continue;
                };
                let old_model = stored_model.as_deref().unwrap_or("unknown");
                // `zero` is no paid space to lose: the vectors are placeholders a
                // boot without a working key left, and embedding them is what
                // fixing the key is for.
                if old_model == new_model || old_model == "zero" || chunk_count <= threshold {
                    continue;
                }
                if !confirm_reembed {
                    return Err(ConfigError::InvalidValue {
                        var: "ESCUREL_EMBEDDING_MODEL",
                        value: format!(
                            "workspace `{}` stored model `{old_model}` differs from configured `{new_model}` across {chunk_count} chunks (threshold {threshold})",
                            ws.name
                        ),
                        reason: "paid re-embedding blocked by cost guard; run `escurel up --confirm-reembed` (or `escurel-server --local --confirm-reembed`), or set `confirm_reembed = true` under `[embedding]` in config.toml",
                    });
                }
                tracing::info!(
                    target: "escurel",
                    workspace = %ws.name,
                    old_model = %old_model,
                    new_model = %new_model,
                    chunk_count,
                    "confirmed re-embedding permitted for workspace"
                );
                report.reembed_notices.push(ConfirmedReembedNotice {
                    workspace: ws.name.clone(),
                    old_model: old_model.to_owned(),
                    new_model: new_model.to_owned(),
                    chunk_count,
                });
            }
        }
    }

    Ok(report)
}

/// Return `true` when `listen_http` is allowed under `ESCUREL_MODE=local`.
/// Non-loopback bindings require `[server] allow_non_loopback = true` in `config.toml`.
pub(crate) fn local_listen_is_allowed(listen_http: &str, toml_allow: Option<bool>) -> bool {
    escurel_local::is_loopback_listen(listen_http) || toml_allow.unwrap_or(false)
}

/// Server execution mode (`ESCUREL_MODE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ServerMode {
    #[default]
    Server,
    Local,
}

impl ServerMode {
    /// Parse `ESCUREL_MODE` (`server` | `local`).
    pub fn parse(raw: &str) -> Result<Self, &'static str> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "server" => Ok(Self::Server),
            "local" => Ok(Self::Local),
            _ => Err("expected `server` or `local`"),
        }
    }
}

/// Log output format (`ESCUREL_LOG_FORMAT`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LogFormat {
    #[default]
    Auto,
    Pretty,
    Json,
}

impl LogFormat {
    /// Parse `ESCUREL_LOG_FORMAT` (`auto` | `pretty` | `json`).
    pub fn parse(raw: &str) -> Result<Self, &'static str> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "auto" => Ok(Self::Auto),
            "pretty" => Ok(Self::Pretty),
            "json" => Ok(Self::Json),
            _ => Err("expected `auto`, `pretty` or `json`"),
        }
    }

    /// Resolve whether structured JSON logs are emitted for the given mode.
    #[must_use]
    pub fn resolve_json_logs(self, mode: ServerMode) -> bool {
        match self {
            Self::Json => true,
            Self::Pretty => false,
            Self::Auto => mode == ServerMode::Server,
        }
    }
}

/// Fallback helper for `server::install_telemetry` when `serve()` is called
/// directly without `EscurelConfig::build`.
#[must_use]
pub fn resolve_json_logs_from_env() -> bool {
    let mode = std::env::var("ESCUREL_MODE")
        .ok()
        .and_then(|v| ServerMode::parse(&v).ok())
        .unwrap_or(ServerMode::Server);
    let format = std::env::var("ESCUREL_LOG_FORMAT")
        .ok()
        .and_then(|v| LogFormat::parse(&v).ok())
        .unwrap_or(LogFormat::Auto);
    format.resolve_json_logs(mode)
}

/// Default local `config.toml` path for the current OS.
#[must_use]
pub fn default_config_path(env: &dyn EnvSource) -> Option<PathBuf> {
    escurel_local::default_config_path(&EnvSourceLookup(env))
}

/// Default local `config.toml` path for a specific [`TargetOs`].
#[must_use]
pub fn default_config_path_for(os: TargetOs, env: &dyn EnvSource) -> Option<PathBuf> {
    escurel_local::default_config_path_for(os, &EnvSourceLookup(env))
}

/// Default OS-local data directory for `ESCUREL_MODE=local`.
#[must_use]
pub fn default_data_dir(env: &dyn EnvSource) -> PathBuf {
    escurel_local::default_data_dir(&EnvSourceLookup(env))
}

/// Default OS-local data directory for a specific [`TargetOs`].
#[must_use]
pub fn default_data_dir_for(os: TargetOs, env: &dyn EnvSource) -> PathBuf {
    escurel_local::default_data_dir_for(os, &EnvSourceLookup(env))
}

/// Expand a leading `~/` or `~\` using `HOME` / `USERPROFILE` when present.
#[must_use]
pub fn expand_tilde(raw: &str, env: &dyn EnvSource) -> PathBuf {
    escurel_local::expand_tilde(raw, &EnvSourceLookup(env))
}

/// Cloud peer sync configuration for one workspace (`[workspaces.<name>.sync]`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspacePeerConfig {
    pub provider: String,
    pub folder: String,
    pub folder_id: Option<String>,
    pub client_id: String,
    pub device_name: String,
    pub sync_secs: u64,
    pub kinds: Vec<String>,
    pub device_code_url: Option<String>,
    pub token_url: Option<String>,
    pub api_base: Option<String>,
}

/// Declared configuration for one named workspace in `[workspaces.<name>]`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceConfig {
    pub name: String,
    pub pack: Option<String>,
    pub seed_dir: Option<PathBuf>,
    pub sync_kind: Option<String>,
    pub sync_path: Option<PathBuf>,
    pub sync_debounce_ms: u64,
    pub sync_ignore: Vec<String>,
    pub peer_sync: Option<WorkspacePeerConfig>,
}

/// Shared live status for a workspace's cloud [`escurel_mirror::PeerMirror`].
pub type SharedPeerSyncStatus = Arc<RwLock<PeerSyncStatus>>;

/// Runtime inputs for spawning a workspace's background [`PeerMirror`] pull loop.
pub(crate) struct PeerSyncWorkerConfig {
    pub workspace: String,
    pub provider: String,
    pub sync_secs: u64,
    pub peer_mirror: Arc<escurel_mirror::PeerMirror>,
    pub status: SharedPeerSyncStatus,
}

/// Handle stopping a workspace's background [`PeerMirror`] pull loop on shutdown.
pub(crate) struct PeerSyncHandle {
    shutdown_tx: Option<oneshot::Sender<()>>,
    join: Option<JoinHandle<()>>,
}

impl PeerSyncHandle {
    pub(crate) async fn shutdown(mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(join) = self.join.take() {
            let _ = join.await;
        }
    }
}

fn format_epoch_ms_rfc3339(ms: Option<i64>) -> Option<String> {
    ms.and_then(chrono::DateTime::from_timestamp_millis)
        .map(|dt| dt.to_rfc3339())
}

const MAX_PEER_SYNC_ERRORS: usize = 20;

fn apply_peer_snapshot(
    guard: &mut PeerSyncStatus,
    peer: &escurel_mirror::PeerMirror,
    err_key: &str,
    err_msg: Option<String>,
) {
    let st = peer.status();
    guard.synced_pages = st.synced_pages;
    guard.conflicts = st.conflicts;
    guard.last_sync_at = format_epoch_ms_rfc3339(st.last_sync_at);
    guard.errors.retain(|e| e.path != err_key);
    if let Some(message) = err_msg {
        guard.errors.push(WatchError {
            path: err_key.to_owned(),
            message,
            at: chrono::Utc::now().to_rfc3339(),
        });
        if guard.errors.len() > MAX_PEER_SYNC_ERRORS {
            let drop_n = guard.errors.len() - MAX_PEER_SYNC_ERRORS;
            guard.errors.drain(0..drop_n);
        }
    }
}

/// Refresh a workspace's shared [`PeerSyncStatus`] after a push or delete operation.
pub(crate) async fn refresh_peer_sync_status(
    status: Option<&SharedPeerSyncStatus>,
    peer: &escurel_mirror::PeerMirror,
    err_key: &str,
    err_msg: Option<String>,
) {
    let Some(shared) = status else {
        return;
    };
    let mut guard = shared.write().await;
    apply_peer_snapshot(&mut guard, peer, err_key, err_msg);
}

pub(crate) fn initial_peer_sync_status(
    cfg: &WorkspacePeerConfig,
    peer: &escurel_mirror::PeerMirror,
) -> SharedPeerSyncStatus {
    let st = peer.status();
    Arc::new(RwLock::new(PeerSyncStatus {
        provider: cfg.provider.clone(),
        folder: cfg.folder.clone(),
        folder_id: cfg.folder_id.clone(),
        device_name: st.device_id,
        synced_pages: st.synced_pages,
        conflicts: st.conflicts,
        last_sync_at: format_epoch_ms_rfc3339(st.last_sync_at),
        errors: Vec::new(),
    }))
}

fn spawn_peer_sync_worker(
    cfg: PeerSyncWorkerConfig,
    indexer: escurel_index::IndexerHandle,
) -> PeerSyncHandle {
    let (shutdown_tx, mut shutdown_rx) = oneshot::channel();
    let interval_dur = Duration::from_secs(cfg.sync_secs.max(1));
    let join = tokio::spawn(async move {
        let mut tick = tokio::time::interval(interval_dur);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            let cur_indexer = indexer.current();
            let wc = crate::mirror_write::IndexerWorkingCopy::new(&cur_indexer, None)
                .with_retract_on_archived(true);
            match cfg.peer_mirror.pull_changes(&wc).await {
                Ok(report) => {
                    if !report.pulled.is_empty() || !report.removed.is_empty() {
                        let _ = cur_indexer.refresh_fts_if_stale().await;
                    }
                    let problem_msg =
                        (!report.problems.is_empty()).then(|| report.problems.join("; "));
                    refresh_peer_sync_status(
                        Some(&cfg.status),
                        &cfg.peer_mirror,
                        "pull",
                        problem_msg,
                    )
                    .await;
                }
                Err(e) => {
                    tracing::warn!(
                        workspace = %cfg.workspace,
                        provider = %cfg.provider,
                        error = %e,
                        "peer mirror pull_changes failed; next tick retries"
                    );
                    refresh_peer_sync_status(
                        Some(&cfg.status),
                        &cfg.peer_mirror,
                        "pull",
                        Some(e.to_string()),
                    )
                    .await;
                }
            }

            tokio::select! {
                biased;
                _ = &mut shutdown_rx => break,
                _ = tick.tick() => {}
            }
        }
    });
    PeerSyncHandle {
        shutdown_tx: Some(shutdown_tx),
        join: Some(join),
    }
}

/// Multi-workspace runtime configuration passed to [`serve_local`].
pub(crate) struct LocalServeConfig {
    pub listen: String,
    pub prebound_listener: Option<TcpListener>,
    pub version: String,
    pub default_workspace: String,
    pub workspaces: BTreeMap<String, ServerConfig>,
    pub watch_configs: Vec<crate::local_watch::LocalWatchConfig>,
    pub peer_sync_configs: Vec<PeerSyncWorkerConfig>,
    pub local_token: Option<Arc<LocalBearerToken>>,
    pub recovery_notices: BTreeMap<String, CorruptionRecoveryNotice>,
    pub reembed_outcomes: BTreeMap<String, EmbeddingSpaceOutcome>,
    pub fts_refresh: Option<Duration>,
    pub shutdown_drain: Duration,
    pub mcp_max_body_bytes: usize,
    pub ingest_max_body_bytes: usize,
    pub metrics_listen: Option<String>,
    pub demo_dir: Option<PathBuf>,
}

#[derive(Clone)]
struct LocalRouterState {
    workspaces: Arc<BTreeMap<String, AppState>>,
    watch_statuses: Arc<BTreeMap<String, crate::local_watch::SharedWatchStatus>>,
    peer_sync_statuses: Arc<BTreeMap<String, SharedPeerSyncStatus>>,
    recovery_notices: Arc<BTreeMap<String, CorruptionRecoveryNotice>>,
    default_workspace: String,
    version: String,
    shutdown_req_tx: Arc<watch::Sender<bool>>,
}

impl LocalRouterState {
    fn default_state(&self) -> AppState {
        self.workspaces
            .get(&self.default_workspace)
            .cloned()
            .expect("default workspace present in local router")
    }

    fn trigger_shutdown(&self) {
        let _ = self.shutdown_req_tx.send(true);
    }
}

fn workspace_not_found(workspace: &str) -> axum::response::Response {
    (
        StatusCode::NOT_FOUND,
        Json(json!({
            "error": "workspace_not_found",
            "workspace": workspace,
            "message": format!("workspace `{workspace}` is not configured on this local server"),
        })),
    )
        .into_response()
}

/// Serve all configured workspaces on one local HTTP/WS listener.
pub(crate) async fn serve_local(
    config: LocalServeConfig,
    telemetry_guard: Option<TelemetryGuard>,
    json_logs: bool,
) -> Result<ServerHandle, ServerError> {
    let telemetry_guard =
        telemetry_guard.or_else(|| install_telemetry_with_format(&config.version, json_logs));
    let metrics_registry = Arc::new(Metrics::new());
    metrics_registry.set_up(true);

    let peer_sync_map: BTreeMap<String, PeerSyncWorkerConfig> = config
        .peer_sync_configs
        .into_iter()
        .map(|cfg| (cfg.workspace.clone(), cfg))
        .collect();

    let mut built_states = BTreeMap::new();
    for (name, ws_cfg) in &config.workspaces {
        let mut state = build_app_state(ws_cfg, Arc::clone(&metrics_registry)).await?;
        state.local_mode = true;
        state.local_token = config.local_token.clone();
        if state.verifier.is_none()
            && let Some(signer) = state.signer.as_ref()
            && let Ok(jwk) = serde_json::from_value::<escurel_auth::JwkRaw>(signer.public_jwk())
        {
            let oidc_cfg =
                escurel_auth::OidcConfig::new(signer.issuer().to_owned(), "escurel".to_owned())
                    .with_minting_identity(signer.issuer().to_owned(), signer.kid().to_owned());
            match escurel_auth::OidcVerifier::from_static_jwk(oidc_cfg, &jwk) {
                Ok(v) => state.local_verifier = Some(Arc::new(v)),
                Err(e) => tracing::warn!(
                    workspace = %name,
                    error = %e,
                    "local mode: failed to build local JWT verifier for minted run tokens"
                ),
            }
        }
        if let Some(peer_cfg) = peer_sync_map.get(name) {
            state.peer_mirror = Some(Arc::clone(&peer_cfg.peer_mirror));
            state.peer_sync_status = Some(Arc::clone(&peer_cfg.status));
        }
        built_states.insert(name.clone(), state);
    }

    let mut watch_statuses = BTreeMap::new();
    let mut watch_handles = Vec::new();
    for watch_cfg in config.watch_configs {
        if let Some(st) = built_states.get(&watch_cfg.workspace)
            && let Some(indexer) = st.indexer.clone()
        {
            let ws_name = watch_cfg.workspace.clone();
            let (status, handle) = crate::local_watch::spawn_workspace_watcher(
                watch_cfg,
                indexer,
                st.events_tx.clone(),
                st.crdt_backend.clone(),
                Arc::clone(&st.update_page_gate),
            );
            watch_statuses.insert(ws_name, status);
            watch_handles.push(handle);
        }
    }

    let mut peer_sync_statuses = BTreeMap::new();
    let mut peer_sync_handles = Vec::new();
    for (ws_name, peer_cfg) in peer_sync_map {
        if let Some(st) = built_states.get(&ws_name)
            && let Some(indexer) = st.indexer.clone()
        {
            let status = Arc::clone(&peer_cfg.status);
            let handle = spawn_peer_sync_worker(peer_cfg, indexer);
            peer_sync_statuses.insert(ws_name, status);
            peer_sync_handles.push(handle);
        }
    }

    for (ws_name, outcome) in &config.reembed_outcomes {
        match outcome {
            EmbeddingSpaceOutcome::Reembedded {
                from,
                blocks,
                chat_vectors_cleared,
            } => {
                tracing::info!(
                    target: "escurel",
                    workspace = %ws_name,
                    from = from.as_deref().unwrap_or("unrecorded"),
                    blocks,
                    chat_vectors_cleared,
                    "re-embedding completed for workspace"
                );
            }
            EmbeddingSpaceOutcome::Repaired { blocks } => {
                tracing::info!(
                    target: "escurel",
                    workspace = %ws_name,
                    blocks,
                    "repaired degraded blocks for workspace"
                );
            }
            EmbeddingSpaceOutcome::KeptWhileDegraded { recorded } => {
                tracing::warn!(
                    target: "escurel",
                    workspace = %ws_name,
                    recorded = %recorded,
                    "embedder degraded at boot; kept recorded vectors"
                );
            }
            EmbeddingSpaceOutcome::Recorded | EmbeddingSpaceOutcome::Unchanged => {}
        }
    }

    let (shutdown_req_tx, mut shutdown_req_rx) = watch::channel(false);
    let shutdown_req_rx_handle = shutdown_req_rx.clone();

    let local_state = LocalRouterState {
        workspaces: Arc::new(built_states),
        watch_statuses: Arc::new(watch_statuses),
        peer_sync_statuses: Arc::new(peer_sync_statuses),
        recovery_notices: Arc::new(config.recovery_notices),
        default_workspace: config.default_workspace.clone(),
        version: config.version.clone(),
        shutdown_req_tx: Arc::new(shutdown_req_tx),
    };

    let mut app = Router::new()
        .route("/healthz", get(healthz))
        .route("/readyz", get(local_aggregate_readyz))
        .route("/version", get(local_version))
        .route("/openapi.json", get(local_openapi_json))
        .route("/shutdown", post(local_shutdown))
        .route(
            "/mcp",
            post(default_mcp).layer(DefaultBodyLimit::max(config.mcp_max_body_bytes)),
        )
        .route("/ingest", post(default_ingest))
        .route(
            "/ingest/upload",
            post(default_ingest_upload).layer(DefaultBodyLimit::max(config.ingest_max_body_bytes)),
        )
        .route("/blob/{*page_id}", get(default_blob_get))
        .route("/ws", get(default_ws_upgrade))
        // Multi-workspace routes (mounted ONLY in ESCUREL_MODE=local).
        .route("/w/{workspace}/healthz", get(workspace_healthz))
        .route("/w/{workspace}/readyz", get(workspace_readyz))
        .route(
            "/w/{workspace}/mcp",
            post(workspace_mcp).layer(DefaultBodyLimit::max(config.mcp_max_body_bytes)),
        )
        .route("/w/{workspace}/ingest", post(workspace_ingest))
        .route(
            "/w/{workspace}/ingest/upload",
            post(workspace_ingest_upload)
                .layer(DefaultBodyLimit::max(config.ingest_max_body_bytes)),
        )
        .route("/w/{workspace}/blob/{*page_id}", get(workspace_blob_get))
        .route("/w/{workspace}/ws", get(workspace_ws_upgrade))
        .with_state(local_state.clone());

    if let Some(dir) = config.demo_dir.as_ref() {
        let index = dir.join("index.html");
        let serve_dir = ServeDir::new(dir).fallback(ServeFile::new(index));
        app = app
            .fallback_service(serve_dir)
            .layer(CorsLayer::very_permissive());
    }
    let app = app.layer(TraceLayer::new_for_http());

    let listener = match config.prebound_listener {
        Some(l) => l,
        None => TcpListener::bind(&config.listen)
            .await
            .map_err(|e| ServerError::Bind {
                addr: config.listen.clone(),
                source: e,
            })?,
    };
    let local_addr: SocketAddr = listener.local_addr().map_err(ServerError::Serve)?;

    let (tx, rx) = oneshot::channel();
    let join = tokio::spawn(async move {
        let svc = app.into_make_service_with_connect_info::<SocketAddr>();
        let serve = axum::serve(listener, svc).with_graceful_shutdown(async move {
            tokio::select! {
                _ = rx => {}
                _ = shutdown_req_rx.wait_for(|v| *v) => {}
            }
        });
        let _ = serve.await;
    });

    let (evict_shutdown_tx, mut evict_shutdown_rx) = oneshot::channel();
    let ws_states: Vec<(String, AppState)> = local_state
        .workspaces
        .iter()
        .map(|(k, v)| (k.clone(), v.clone()))
        .collect();
    let fts_every = config.fts_refresh;
    let evict_join = tokio::spawn(async move {
        let mut fts_tick = fts_every.map(|every| {
            let mut t = tokio::time::interval(every);
            t.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            t
        });
        let mut tick = tokio::time::interval(EVICT_SWEEP_INTERVAL);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut mint_tick = tokio::time::interval(Duration::from_secs(30));
        mint_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = tick.tick() => {
                    for (_, st) in &ws_states {
                        st.sessions.evict_idle(DEFAULT_IDLE_TTL).await;
                    }
                }
                _ = mint_tick.tick() => {
                    for (_, st) in &ws_states {
                        crate::mcp::sweep_expired_minted_runs(st).await;
                        crate::mcp::sweep_run_transcripts(st).await;
                    }
                }
                _ = async {
                    match fts_tick.as_mut() {
                        Some(t) => t.tick().await,
                        None => std::future::pending().await,
                    }
                } => {
                    for (name, st) in &ws_states {
                        if let Some(indexer) = st.indexer.as_ref().map(escurel_index::IndexerHandle::current) {
                            let started = std::time::Instant::now();
                            match indexer.refresh_fts_if_stale().await {
                                Ok(true) => tracing::debug!(
                                    workspace = %name,
                                    elapsed_ms = started.elapsed().as_millis() as u64,
                                    "BM25 index rebuilt: pages changed since the last build"
                                ),
                                Ok(false) => {}
                                Err(e) => tracing::warn!(
                                    workspace = %name,
                                    error = %e,
                                    "BM25 index refresh failed; the next tick retries"
                                ),
                            }
                        }
                    }
                }
                _ = &mut evict_shutdown_rx => break,
            }
        }
    });

    let (metrics_addr, metrics_shutdown_tx, metrics_join) = match config.metrics_listen.as_ref() {
        Some(addr) => {
            let (a, tx, j) = spawn_metrics(addr, local_state.default_state()).await?;
            (Some(a), Some(tx), Some(j))
        }
        None => (None, None, None),
    };

    let mut handle = ServerHandle::new(
        local_addr,
        metrics_addr,
        tx,
        metrics_shutdown_tx,
        evict_shutdown_tx,
        join,
        config.shutdown_drain,
        metrics_join,
        evict_join,
        telemetry_guard,
    );
    handle.set_watch_handles(watch_handles);
    handle.set_peer_sync_handles(peer_sync_handles);
    handle.set_shutdown_requested(shutdown_req_rx_handle);
    Ok(handle)
}

async fn local_shutdown(
    State(local): State<LocalRouterState>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
) -> axum::response::Response {
    if !peer.ip().is_loopback() {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({
                "error": "forbidden",
                "message": "POST /shutdown is only permitted from loopback",
            })),
        )
            .into_response();
    }
    if let Err(resp) = crate::auth_gate::authenticate(&local.default_state(), &headers).await {
        return resp;
    }
    local.trigger_shutdown();
    (StatusCode::OK, Json(json!({ "status": "shutting_down" }))).into_response()
}

async fn local_version(State(local): State<LocalRouterState>) -> impl IntoResponse {
    version(State(local.default_state())).await
}

async fn local_openapi_json(State(local): State<LocalRouterState>) -> impl IntoResponse {
    let _ = &local.version;
    openapi_json(State(local.default_state())).await
}

fn assemble_readyz_entry(
    report: ReadinessReport,
    watch: Option<WatchStatus>,
    peer_sync: Option<PeerSyncStatus>,
    recovery: Option<&CorruptionRecoveryNotice>,
) -> (bool, serde_json::Map<String, Value>) {
    // Without its embedder a local workspace still reads, writes and searches
    // by text, so it is ready: `escurel up` waits for this answer, and the
    // notices say what is missing.
    let mut up = ReadinessReport {
        embedder: true,
        ..report.clone()
    }
    .all_up();
    let mut notices = report.notices();
    let mut watch_degraded = false;
    if let Some(ref snapshot) = watch {
        if !snapshot.conflicts.is_empty() {
            notices.push("watch_conflicts");
        }
        if !snapshot.errors.is_empty() {
            notices.push("watch_errors");
        }
        if snapshot.errors.iter().any(|e| e.path == "watcher") {
            watch_degraded = true;
            notices.push("watch_degraded");
            up = false;
        }
    }
    if let Some(ref ps) = peer_sync {
        if !ps.conflicts.is_empty() {
            notices.push("peer_conflicts");
        }
        if !ps.errors.is_empty() {
            notices.push("peer_sync_errors");
        }
    }

    let mut body = serde_json::Map::new();
    body.insert("ready".to_owned(), json!(up));
    if watch_degraded {
        body.insert("watch_degraded".to_owned(), json!(true));
    }
    if let Some(recovery) = recovery {
        notices.push("rebuilt_from_corruption");
        body.insert("recovery".to_owned(), json!(recovery));
    }
    body.insert("notices".to_owned(), json!(notices));
    body.insert("components".to_owned(), json!(report));
    if let Some(w) = watch {
        body.insert("watch".to_owned(), json!(w));
    }
    if let Some(ps) = peer_sync {
        body.insert("peer_sync".to_owned(), json!(ps));
    }
    (up, body)
}

#[doc(hidden)]
pub async fn workspace_readyz_status_for_test(
    watch: Option<WatchStatus>,
    peer_sync: Option<PeerSyncStatus>,
) -> (bool, Value) {
    let report = crate::health::AlwaysReady.probe().await;
    let (up, body) = assemble_readyz_entry(report, watch, peer_sync, None);
    (up, Value::Object(body))
}

async fn build_workspace_readyz_entry(
    local: &LocalRouterState,
    name: &str,
    st: &AppState,
) -> (bool, serde_json::Map<String, Value>) {
    let report: ReadinessReport = st.readiness.probe().await;
    let watch = match local.watch_statuses.get(name) {
        Some(w) => Some(w.read().await.clone()),
        None => None,
    };
    let peer_sync = match local.peer_sync_statuses.get(name) {
        Some(ps) => Some(ps.read().await.clone()),
        None => None,
    };
    assemble_readyz_entry(report, watch, peer_sync, local.recovery_notices.get(name))
}

async fn local_aggregate_readyz(State(local): State<LocalRouterState>) -> impl IntoResponse {
    let mut all_up = true;
    let mut workspaces = serde_json::Map::new();
    for (name, st) in local.workspaces.iter() {
        let (ws_up, entry) = build_workspace_readyz_entry(&local, name, st).await;
        if !ws_up {
            all_up = false;
        }
        workspaces.insert(name.clone(), Value::Object(entry));
    }
    let status = if all_up {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (
        status,
        Json(json!({
            "ready": all_up,
            "default_workspace": local.default_workspace,
            "workspaces": Value::Object(workspaces),
        })),
    )
}

async fn workspace_healthz(
    State(local): State<LocalRouterState>,
    AxumPath(workspace): AxumPath<String>,
) -> axum::response::Response {
    if local.workspaces.contains_key(&workspace) {
        (StatusCode::OK, "OK").into_response()
    } else {
        workspace_not_found(&workspace)
    }
}

async fn workspace_readyz(
    State(local): State<LocalRouterState>,
    AxumPath(workspace): AxumPath<String>,
) -> axum::response::Response {
    let Some(st) = local.workspaces.get(&workspace) else {
        return workspace_not_found(&workspace);
    };
    let (up, mut body) = build_workspace_readyz_entry(&local, &workspace, st).await;
    body.insert("workspace".to_owned(), json!(workspace));
    let status = if up {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (status, Json(Value::Object(body))).into_response()
}

async fn default_mcp(
    State(local): State<LocalRouterState>,
    raw_query: RawQuery,
    headers: HeaderMap,
    body: Json<JsonRpcRequest>,
) -> axum::response::Response {
    let ws = local.default_workspace.clone();
    workspace_mcp(State(local), AxumPath(ws), raw_query, headers, body).await
}

async fn workspace_mcp(
    State(local): State<LocalRouterState>,
    AxumPath(workspace): AxumPath<String>,
    raw_query: RawQuery,
    headers: HeaderMap,
    body: Json<JsonRpcRequest>,
) -> axum::response::Response {
    match local.workspaces.get(&workspace) {
        Some(st) => crate::mcp::mcp(State(st.clone()), raw_query, headers, body).await,
        None => workspace_not_found(&workspace),
    }
}

async fn default_ingest(
    State(local): State<LocalRouterState>,
    headers: HeaderMap,
    body: Result<Json<IngestRequest>, JsonRejection>,
) -> axum::response::Response {
    let ws = local.default_workspace.clone();
    workspace_ingest(State(local), AxumPath(ws), headers, body).await
}

async fn workspace_ingest(
    State(local): State<LocalRouterState>,
    AxumPath(workspace): AxumPath<String>,
    headers: HeaderMap,
    body: Result<Json<IngestRequest>, JsonRejection>,
) -> axum::response::Response {
    match local.workspaces.get(&workspace) {
        Some(st) => crate::mcp::ingest(State(st.clone()), headers, body).await,
        None => workspace_not_found(&workspace),
    }
}

async fn default_ingest_upload(
    State(local): State<LocalRouterState>,
    headers: HeaderMap,
    body: Json<IngestUploadRequest>,
) -> axum::response::Response {
    let ws = local.default_workspace.clone();
    workspace_ingest_upload(State(local), AxumPath(ws), headers, body).await
}

async fn workspace_ingest_upload(
    State(local): State<LocalRouterState>,
    AxumPath(workspace): AxumPath<String>,
    headers: HeaderMap,
    body: Json<IngestUploadRequest>,
) -> axum::response::Response {
    match local.workspaces.get(&workspace) {
        Some(st) => crate::mcp::ingest_upload(State(st.clone()), headers, body).await,
        None => workspace_not_found(&workspace),
    }
}

async fn default_blob_get(
    State(local): State<LocalRouterState>,
    AxumPath(page_id): AxumPath<String>,
    headers: HeaderMap,
) -> axum::response::Response {
    let ws = local.default_workspace.clone();
    workspace_blob_get(State(local), AxumPath((ws, page_id)), headers).await
}

async fn workspace_blob_get(
    State(local): State<LocalRouterState>,
    AxumPath((workspace, page_id)): AxumPath<(String, String)>,
    headers: HeaderMap,
) -> axum::response::Response {
    match local.workspaces.get(&workspace) {
        Some(st) => crate::mcp::blob_get(State(st.clone()), AxumPath(page_id), headers).await,
        None => workspace_not_found(&workspace),
    }
}

async fn default_ws_upgrade(
    State(local): State<LocalRouterState>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> axum::response::Response {
    let ws_name = local.default_workspace.clone();
    workspace_ws_upgrade(State(local), AxumPath(ws_name), headers, ws).await
}

async fn workspace_ws_upgrade(
    State(local): State<LocalRouterState>,
    AxumPath(workspace): AxumPath<String>,
    headers: HeaderMap,
    ws: WebSocketUpgrade,
) -> axum::response::Response {
    match local.workspaces.get(&workspace) {
        Some(st) => crate::ws::ws_upgrade(State(st.clone()), headers, ws).await,
        None => workspace_not_found(&workspace),
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn map_env(pairs: &[(&str, &str)]) -> impl EnvSource {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |k: &str| map.get(k).cloned()
    }

    #[test]
    fn os_paths_match_macos_windows_and_linux_conventions() {
        let mac_env = map_env(&[("HOME", "/Users/alice")]);
        assert_eq!(
            default_config_path_for(TargetOs::MacOs, &mac_env),
            Some(PathBuf::from("/Users/alice/.config/escurel/config.toml"))
        );
        assert_eq!(
            default_data_dir_for(TargetOs::MacOs, &mac_env),
            PathBuf::from("/Users/alice/Library/Application Support/escurel")
        );

        let win_env = map_env(&[
            ("APPDATA", r"C:\Users\bob\AppData\Roaming"),
            ("LOCALAPPDATA", r"C:\Users\bob\AppData\Local"),
        ]);
        assert_eq!(
            default_config_path_for(TargetOs::Windows, &win_env),
            Some(
                PathBuf::from(r"C:\Users\bob\AppData\Roaming")
                    .join("escurel")
                    .join("config.toml")
            )
        );
        assert_eq!(
            default_data_dir_for(TargetOs::Windows, &win_env),
            PathBuf::from(r"C:\Users\bob\AppData\Local").join("escurel")
        );

        let linux_env = map_env(&[
            ("HOME", "/home/carol"),
            ("XDG_CONFIG_HOME", "/home/carol/.xdg-cfg"),
            ("XDG_DATA_HOME", "/home/carol/.xdg-data"),
        ]);
        assert_eq!(
            default_config_path_for(TargetOs::Linux, &linux_env),
            Some(PathBuf::from("/home/carol/.xdg-cfg/escurel/config.toml"))
        );
        assert_eq!(
            default_data_dir_for(TargetOs::Linux, &linux_env),
            PathBuf::from("/home/carol/.xdg-data/escurel")
        );
    }

    #[test]
    fn log_format_resolves_per_mode() {
        assert!(LogFormat::Auto.resolve_json_logs(ServerMode::Server));
        assert!(!LogFormat::Auto.resolve_json_logs(ServerMode::Local));
        assert!(LogFormat::Json.resolve_json_logs(ServerMode::Local));
        assert!(!LogFormat::Pretty.resolve_json_logs(ServerMode::Server));
    }

    #[test]
    fn duckdb_inspection_fails_closed_on_non_corruption_errors_and_readonly() {
        // 1. Version / extension / permission / ENOSPC errors must NEVER be classified as Corrupt.
        for non_corrupt in [
            "IO Error: Cannot open file \"escurel.duckdb\": Permission denied",
            "IO Error: Could not write to file: No space left on device (ENOSPC)",
            "Serialization Error: Failed to deserialize: newer storage version 99",
            "Extension Error: Extension \"fts\" could not be loaded",
        ] {
            assert!(
                !is_verified_open_corruption_error(non_corrupt),
                "must NOT classify `{non_corrupt}` as open corruption"
            );
            assert!(
                !is_verified_query_corruption_error(non_corrupt),
                "must NOT classify `{non_corrupt}` as query corruption"
            );
        }

        // 2. Real DuckDB corruption messages ARE classified as Corrupt.
        assert!(is_verified_open_corruption_error(
            "Invalid Input Error: The file is not a valid DuckDB database file"
        ));
        assert!(is_verified_open_corruption_error(
            "Fatal Error: checksum mismatch on block id 4"
        ));

        // 3. An unreadable (0o000) file fails closed on non-root users without returning Corrupt.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let dir = tempfile::TempDir::new().unwrap();
            let db_path = dir.path().join("escurel.duckdb");
            let mut fake_duck = vec![0u8; 4096];
            fake_duck[8..12].copy_from_slice(b"DUCK");
            std::fs::write(&db_path, &fake_duck).unwrap();
            std::fs::set_permissions(&db_path, std::fs::Permissions::from_mode(0o000)).unwrap();
            let res = inspect_workspace_duckdb(&db_path);
            if File::open(&db_path).is_err() {
                assert!(
                    res.is_err(),
                    "unreadable permission error must fail closed without Corrupt"
                );
            }
            let _ = std::fs::set_permissions(&db_path, std::fs::Permissions::from_mode(0o644));
        }

        // 4. Garbage bytes lacking DUCK magic ARE Corrupt.
        let dir = tempfile::TempDir::new().unwrap();
        let bad_db = dir.path().join("bad.duckdb");
        std::fs::write(&bad_db, b"NOT-A-VALID-DUCKDB-HEADER-CORRUPT-BYTES").unwrap();
        assert!(matches!(
            inspect_workspace_duckdb(&bad_db).unwrap(),
            DuckdbInspection::Corrupt(_)
        ));
    }
}
