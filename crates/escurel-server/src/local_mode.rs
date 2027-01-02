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
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use axum::body::Bytes;
use axum::extract::rejection::JsonRejection;
use axum::extract::{
    ConnectInfo, DefaultBodyLimit, Path as AxumPath, Query, RawQuery, State, WebSocketUpgrade,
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
use tokio::sync::{Mutex, Notify, RwLock, broadcast, oneshot, watch};
use tokio::task::JoinHandle;
use tower_http::cors::CorsLayer;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

use crate::config::{ConfigError, EmbeddingProvider, EnvSource, EscurelConfig, RebuildIndexOnBoot};
use crate::health::{
    PeerSyncStatus, ReadinessProbe, ReadinessReport, WatchError, WatchStatus,
    assemble_sync_health_report, classify_auth_state_from_error,
};
pub use crate::health::{SyncHealthReport, SyncHealthState};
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

        // Boot guard: fail closed if an unfinished sync migration journal exists
        // so the server never serves or mutates a half-migrated workspace.
        match escurel_local::read_migration_journal(&ws_dir) {
            Ok(Some(journal)) if journal.is_unfinished() => {
                return Err(ConfigError::InvalidValue {
                    var: "ESCUREL_SERVER_DATA_DIR",
                    value: format!(
                        "workspace `{}` has an unfinished sync migration at {} (phase `{}`, `{}` -> `{}`); run `escurel sync recover --workspace {} --rollback` or `escurel sync recover --workspace {} --resume`",
                        ws.name,
                        layout.sync_migration_journal_path().display(),
                        journal.phase,
                        journal.from_sync.kind,
                        journal.to_sync.kind,
                        ws.name,
                        ws.name,
                    ),
                    reason: "unfinished sync migration journal blocks server boot; recover or roll back before starting",
                });
            }
            Ok(_) => {}
            Err(err) => {
                return Err(ConfigError::InvalidValue {
                    var: "ESCUREL_SERVER_DATA_DIR",
                    value: format!(
                        "workspace `{}` has an unreadable sync migration journal ({err}); run `escurel sync recover --workspace {} --rollback` or `escurel sync recover --workspace {} --resume`",
                        ws.name, ws.name, ws.name,
                    ),
                    reason: "unreadable sync migration journal blocks server boot; recover or roll back before starting",
                });
            }
        }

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

/// Shared trigger handle used by `POST /w/{workspace}/sync/trigger` to wake
/// either `local_watch` or `PeerMirror` immediately and await a fresh pass.
#[derive(Clone)]
pub(crate) struct SyncTriggerHandle {
    notify: Arc<Notify>,
    request_seq: Arc<AtomicU64>,
    completed_seq: watch::Receiver<u64>,
}

impl SyncTriggerHandle {
    pub(crate) fn new(notify: Arc<Notify>) -> (Self, Arc<AtomicU64>, watch::Sender<u64>) {
        let request_seq = Arc::new(AtomicU64::new(0));
        let (tx, rx) = watch::channel(0u64);
        let handle = Self {
            notify,
            request_seq: Arc::clone(&request_seq),
            completed_seq: rx,
        };
        (handle, request_seq, tx)
    }

    pub(crate) async fn trigger_and_wait(&self, timeout: Duration) -> bool {
        let target = self.request_seq.fetch_add(1, Ordering::SeqCst) + 1;
        self.notify.notify_one();
        let mut rx = self.completed_seq.clone();
        if *rx.borrow_and_update() >= target {
            return true;
        }
        tokio::time::timeout(timeout, rx.wait_for(|&done| done >= target))
            .await
            .is_ok_and(|res| res.is_ok())
    }
}

/// Deduplicated `escurel:sync` push notification emitter on a workspace's `events_tx`.
pub(crate) struct SyncEventEmitter {
    workspace: String,
    events_tx: broadcast::Sender<Arc<escurel_index::EventInfo>>,
    last_emitted: Option<(SyncHealthState, usize, usize)>,
}

impl SyncEventEmitter {
    pub(crate) fn new(
        workspace: String,
        events_tx: broadcast::Sender<Arc<escurel_index::EventInfo>>,
    ) -> Self {
        Self {
            workspace,
            events_tx,
            last_emitted: None,
        }
    }

    /// Emit a lightweight `escurel:sync` system event whenever `state`,
    /// `conflict_count`, or `error_count` changes.
    pub(crate) fn maybe_emit(&mut self, health: &SyncHealthReport) -> bool {
        let key = (health.state, health.conflict_count, health.error_count);
        if self.last_emitted == Some(key) {
            return false;
        }
        self.last_emitted = Some(key);
        let ev = escurel_index::EventInfo {
            event_id: format!("sync:{}:{}", self.workspace, ulid::Ulid::new()),
            at: Some(chrono::Utc::now().to_rfc3339()),
            source: "escurel:sync".to_owned(),
            mime: "application/json".to_owned(),
            label_skill: "escurel:sync".to_owned(),
            instance_page_id: None,
            status: health.state.as_str().to_owned(),
            title: format!("Sync {}", health.state.as_str()),
            body: serde_json::to_string(health).unwrap_or_default(),
            provenance: json!({
                "workspace": self.workspace,
                "kind": health.kind,
                "state": health.state.as_str(),
                "conflict_count": health.conflict_count,
                "error_count": health.error_count,
                "synced_count": health.synced_count,
                "syncing": health.syncing,
            }),
            kind: escurel_index::EventKind::System,
            root_event_id: None,
            run_id: None,
        };
        let _ = self.events_tx.send(Arc::new(ev));
        true
    }
}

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
        if let Some(auth_err) = classify_auth_state_from_error(&message) {
            guard.auth_state = Some(auth_err.to_owned());
        }
        guard.errors.push(WatchError {
            path: err_key.to_owned(),
            message,
            at: chrono::Utc::now().to_rfc3339(),
        });
        if guard.errors.len() > MAX_PEER_SYNC_ERRORS {
            let drop_n = guard.errors.len() - MAX_PEER_SYNC_ERRORS;
            guard.errors.drain(0..drop_n);
        }
    } else if let Some(remaining_auth) = guard
        .errors
        .iter()
        .rev()
        .find_map(|e| classify_auth_state_from_error(&e.message))
    {
        guard.auth_state = Some(remaining_auth.to_owned());
    } else {
        guard.auth_state = Some("ok".to_owned());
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
        syncing: false,
        auth_state: None,
    }))
}

fn spawn_peer_sync_worker(
    cfg: PeerSyncWorkerConfig,
    indexer: escurel_index::IndexerHandle,
    sync_emitter: Arc<Mutex<SyncEventEmitter>>,
) -> (SyncTriggerHandle, PeerSyncHandle) {
    let (shutdown_tx, mut shutdown_rx) = oneshot::channel();
    let sync_notify = Arc::new(Notify::new());
    let (trigger_handle, trigger_request_seq, completed_seq_tx) =
        SyncTriggerHandle::new(Arc::clone(&sync_notify));
    let interval_dur = Duration::from_secs(cfg.sync_secs.max(1));
    let join = tokio::spawn(async move {
        let mut tick =
            tokio::time::interval_at(tokio::time::Instant::now() + interval_dur, interval_dur);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);

        loop {
            let seq_at_start = trigger_request_seq.load(Ordering::SeqCst);
            {
                let snapshot = {
                    let mut guard = cfg.status.write().await;
                    guard.syncing = true;
                    guard.clone()
                };
                let health = assemble_sync_health_report(
                    &cfg.workspace,
                    None,
                    Some(&snapshot),
                    Some(cfg.sync_secs),
                    false,
                    chrono::Utc::now(),
                );
                sync_emitter.lock().await.maybe_emit(&health);
            }

            let cur_indexer = indexer.current();
            let wc = crate::mirror_write::IndexerWorkingCopy::new(&cur_indexer, None)
                .with_retract_on_archived(true);
            let err_msg = match cfg.peer_mirror.pull_changes(&wc).await {
                Ok(report) => {
                    if !report.pulled.is_empty() || !report.removed.is_empty() {
                        let _ = cur_indexer.refresh_fts_if_stale().await;
                    }
                    (!report.problems.is_empty()).then(|| report.problems.join("; "))
                }
                Err(e) => {
                    tracing::warn!(
                        workspace = %cfg.workspace,
                        provider = %cfg.provider,
                        error = %e,
                        "peer mirror pull_changes failed; next tick retries"
                    );
                    Some(e.to_string())
                }
            };

            let post_snapshot = {
                let mut guard = cfg.status.write().await;
                guard.syncing = false;
                apply_peer_snapshot(&mut guard, &cfg.peer_mirror, "pull", err_msg);
                guard.clone()
            };
            let post_health = assemble_sync_health_report(
                &cfg.workspace,
                None,
                Some(&post_snapshot),
                Some(cfg.sync_secs),
                false,
                chrono::Utc::now(),
            );
            sync_emitter.lock().await.maybe_emit(&post_health);
            completed_seq_tx.send_modify(|cur| {
                if seq_at_start > *cur {
                    *cur = seq_at_start;
                }
            });

            loop {
                if trigger_request_seq.load(Ordering::SeqCst) > seq_at_start {
                    break;
                }
                tokio::select! {
                    biased;
                    _ = &mut shutdown_rx => return,
                    _ = sync_notify.notified() => {}
                    _ = tick.tick() => break,
                }
            }
        }
    });
    (
        trigger_handle,
        PeerSyncHandle {
            shutdown_tx: Some(shutdown_tx),
            join: Some(join),
        },
    )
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
    pub companion_tokens: Option<Arc<escurel_local::CompanionTokenVerifier>>,
    pub companion_token_store: Option<Arc<escurel_local::CompanionTokenStore>>,
    pub pairing_codes: Option<Arc<escurel_local::PairingCodeStore>>,
    /// Explicit opt-in for legacy non-PoP pairing exchange (default `false`).
    pub allow_legacy_non_pop_exchange: bool,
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
    peer_sync_secs: Arc<BTreeMap<String, u64>>,
    sync_triggers: Arc<BTreeMap<String, SyncTriggerHandle>>,
    sync_emitters: Arc<BTreeMap<String, Arc<Mutex<SyncEventEmitter>>>>,
    recovery_notices: Arc<BTreeMap<String, CorruptionRecoveryNotice>>,
    default_workspace: String,
    version: String,
    companion_token_store: Option<Arc<escurel_local::CompanionTokenStore>>,
    pairing_codes: Option<Arc<escurel_local::PairingCodeStore>>,
    allow_legacy_non_pop_exchange: bool,
    owner_keys: Option<Arc<escurel_local::OwnerKeypair>>,
    pair_exchange_sem: Arc<tokio::sync::Semaphore>,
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
        state.vfs_ingest.allow_http_in_local_mode = true;
        state.vfs_ingest.allow_cloud_vfs_in_local_mode = true;
        state.local_token = config.local_token.clone();
        state.companion_tokens = config.companion_tokens.clone();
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

    let mut sync_emitters = BTreeMap::new();
    for (ws_name, st) in &built_states {
        sync_emitters.insert(
            ws_name.clone(),
            Arc::new(Mutex::new(SyncEventEmitter::new(
                ws_name.clone(),
                st.events_tx.clone(),
            ))),
        );
    }

    let mut watch_statuses = BTreeMap::new();
    let mut watch_handles = Vec::new();
    let mut sync_triggers = BTreeMap::new();
    for watch_cfg in config.watch_configs {
        if let Some(st) = built_states.get(&watch_cfg.workspace)
            && let Some(indexer) = st.indexer.clone()
        {
            let ws_name = watch_cfg.workspace.clone();
            let emitter = Arc::clone(
                sync_emitters
                    .get(&ws_name)
                    .expect("sync emitter built for every workspace"),
            );
            let (status, trigger, handle) = crate::local_watch::spawn_workspace_watcher(
                watch_cfg,
                indexer,
                st.events_tx.clone(),
                st.crdt_backend.clone(),
                Arc::clone(&st.update_page_gate),
                emitter,
            );
            watch_statuses.insert(ws_name.clone(), status);
            sync_triggers.insert(ws_name, trigger);
            watch_handles.push(handle);
        }
    }

    let mut peer_sync_statuses = BTreeMap::new();
    let mut peer_sync_secs = BTreeMap::new();
    let mut peer_sync_handles = Vec::new();
    for (ws_name, peer_cfg) in peer_sync_map {
        if let Some(st) = built_states.get(&ws_name)
            && let Some(indexer) = st.indexer.clone()
        {
            let status = Arc::clone(&peer_cfg.status);
            let secs = peer_cfg.sync_secs;
            let emitter = Arc::clone(
                sync_emitters
                    .get(&ws_name)
                    .expect("sync emitter built for every workspace"),
            );
            let (trigger, handle) = spawn_peer_sync_worker(peer_cfg, indexer, emitter);
            peer_sync_statuses.insert(ws_name.clone(), status);
            peer_sync_secs.insert(ws_name.clone(), secs);
            sync_triggers.insert(ws_name, trigger);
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

    let owner_keys = config.companion_token_store.as_ref().and_then(|store| {
        let parent = store
            .path()
            .parent()
            .filter(|p| !p.as_os_str().is_empty())?;
        let key_path = escurel_local::default_owner_keys_path(parent);
        match escurel_local::OwnerKeypair::load_or_create(&key_path) {
            Ok(kp) => Some(Arc::new(kp)),
            Err(err) => {
                tracing::warn!(error = %err, "failed to load/create owner keys; receipts disabled");
                None
            }
        }
    });
    let local_state = LocalRouterState {
        workspaces: Arc::new(built_states),
        watch_statuses: Arc::new(watch_statuses),
        peer_sync_statuses: Arc::new(peer_sync_statuses),
        peer_sync_secs: Arc::new(peer_sync_secs),
        sync_triggers: Arc::new(sync_triggers),
        sync_emitters: Arc::new(sync_emitters),
        recovery_notices: Arc::new(config.recovery_notices),
        default_workspace: config.default_workspace.clone(),
        version: config.version.clone(),
        companion_token_store: config.companion_token_store.clone(),
        pairing_codes: config.pairing_codes.clone(),
        allow_legacy_non_pop_exchange: config.allow_legacy_non_pop_exchange,
        owner_keys,
        pair_exchange_sem: Arc::new(tokio::sync::Semaphore::new(4)),
        shutdown_req_tx: Arc::new(shutdown_req_tx),
    };

    let mut app = Router::new()
        .route("/healthz", get(healthz))
        .route("/readyz", get(local_aggregate_readyz))
        .route("/version", get(local_version))
        .route("/openapi.json", get(local_openapi_json))
        .route("/shutdown", post(local_shutdown))
        .route("/sync/trigger", post(default_sync_trigger))
        .route(
            "/mcp",
            post(default_mcp)
                .get(default_mcp_sse)
                .delete(default_mcp_delete)
                .layer(DefaultBodyLimit::max(config.mcp_max_body_bytes)),
        )
        .route("/ingest", post(default_ingest))
        .route(
            "/ingest/upload",
            post(default_ingest_upload).layer(DefaultBodyLimit::max(config.ingest_max_body_bytes)),
        )
        .route("/blob/{*page_id}", get(default_blob_get))
        .route("/ws", get(default_ws_upgrade))
        .route(
            "/pair/exchange",
            post(default_pair_exchange).layer(DefaultBodyLimit::max(4096)),
        )
        .route(
            "/pair/claim",
            post(default_pair_claim).layer(DefaultBodyLimit::max(4096)),
        )
        .route(
            "/pair/refresh",
            post(default_pair_refresh).layer(DefaultBodyLimit::max(4096)),
        )
        .route("/pair/status/{id}", get(default_pair_status))
        .route("/sync/delta", get(default_sync_delta))
        // Multi-workspace routes (mounted ONLY in ESCUREL_MODE=local).
        .route("/w/{workspace}/healthz", get(workspace_healthz))
        .route("/w/{workspace}/readyz", get(workspace_readyz))
        .route("/w/{workspace}/sync/trigger", post(workspace_sync_trigger))
        .route("/w/{workspace}/sync/delta", get(workspace_sync_delta))
        .route(
            "/w/{workspace}/pair/exchange",
            post(workspace_pair_exchange).layer(DefaultBodyLimit::max(4096)),
        )
        .route(
            "/w/{workspace}/pair/claim",
            post(workspace_pair_claim).layer(DefaultBodyLimit::max(4096)),
        )
        .route(
            "/w/{workspace}/pair/refresh",
            post(workspace_pair_refresh).layer(DefaultBodyLimit::max(4096)),
        )
        .route(
            "/w/{workspace}/pair/status/{id}",
            get(workspace_pair_status),
        )
        .route(
            "/w/{workspace}/mcp",
            post(workspace_mcp)
                .get(workspace_mcp_sse)
                .delete(workspace_mcp_delete)
                .layer(DefaultBodyLimit::max(config.mcp_max_body_bytes)),
        )
        .route("/w/{workspace}/ingest", post(workspace_ingest))
        .route(
            "/w/{workspace}/ingest/upload",
            post(workspace_ingest_upload)
                .layer(DefaultBodyLimit::max(config.ingest_max_body_bytes)),
        )
        .route("/w/{workspace}/blob/{*page_id}", get(workspace_blob_get))
        .route("/w/{workspace}/ws", get(workspace_ws_upgrade))
        .layer(axum::middleware::from_fn(
            reject_non_loopback_gateway_headers,
        ))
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

async fn reject_non_loopback_gateway_headers(
    req: axum::extract::Request,
    next: axum::middleware::Next,
) -> axum::response::Response {
    if crate::auth_gate::has_any_gateway_header(req.headers())
        && !req
            .extensions()
            .get::<ConnectInfo<SocketAddr>>()
            .is_some_and(|ci| ci.0.ip().to_canonical().is_loopback())
    {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({
                "error": "forbidden",
                "message": "gateway assertion headers are only accepted from loopback peers",
            })),
        )
            .into_response();
    }
    next.run(req).await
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
    let principal = match crate::auth_gate::authenticate(&local.default_state(), &headers).await {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    if let Err(resp) = principal.require_local_admin_http("POST /shutdown") {
        return resp;
    }
    local.trigger_shutdown();
    (StatusCode::OK, Json(json!({ "status": "shutting_down" }))).into_response()
}

#[derive(Debug, Deserialize)]
struct PairExchangeRequest {
    code: String,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    device_pubkey_b64: Option<String>,
    #[serde(default)]
    pop_timestamp_unix: Option<u64>,
    #[serde(default)]
    pop_nonce: Option<String>,
    #[serde(default)]
    pop_signature_b64: Option<String>,
}

#[derive(Debug, Deserialize)]
struct PairClaimRequest {
    code: String,
}

#[derive(Debug, Deserialize)]
struct PairRefreshRequest {
    device_id: String,
    timestamp_unix: u64,
    nonce: String,
    signature_b64: String,
}

async fn default_pair_exchange(
    State(local): State<LocalRouterState>,
    body: Result<Json<PairExchangeRequest>, JsonRejection>,
) -> axum::response::Response {
    let ws = local.default_workspace.clone();
    workspace_pair_exchange(State(local), AxumPath(ws), body).await
}

async fn default_pair_claim(
    State(local): State<LocalRouterState>,
    body: Result<Json<PairClaimRequest>, JsonRejection>,
) -> axum::response::Response {
    let ws = local.default_workspace.clone();
    workspace_pair_claim(State(local), AxumPath(ws), body).await
}

async fn workspace_pair_claim(
    State(local): State<LocalRouterState>,
    AxumPath(workspace): AxumPath<String>,
    body: Result<Json<PairClaimRequest>, JsonRejection>,
) -> axum::response::Response {
    let Some(ws_state) = local.workspaces.get(&workspace) else {
        return workspace_not_found(&workspace);
    };
    if ws_state
        .tenant_suspended
        .load(std::sync::atomic::Ordering::Relaxed)
    {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "tenant_suspended", "message": "tenant is suspended" })),
        )
            .into_response();
    }
    let Json(req) = match body {
        Ok(b) => b,
        Err(err) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "invalid_request", "message": err.to_string() })),
            )
                .into_response();
        }
    };
    let Some(pairing_codes) = local.pairing_codes.clone() else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "pairing_unavailable", "message": "pairing is not enabled" })),
        )
            .into_response();
    };
    let Ok(permit) = local.pair_exchange_sem.clone().try_acquire_owned() else {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(
                json!({ "error": "rate_limited", "message": "too many concurrent pairing claims" }),
            ),
        )
            .into_response();
    };
    let code = req.code;
    let ws_expected = workspace.clone();
    let res = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        pairing_codes.claim(
            &code,
            Some(&ws_expected),
            escurel_local::current_unix_secs(),
        )
    })
    .await;
    match res {
        Ok(Ok(snap)) => (
            StatusCode::OK,
            Json(json!({
                "state": snap.state,
                "workspace": snap.workspace,
            })),
        )
            .into_response(),
        Ok(Err(escurel_local::PairingExchangeError::WrongWorkspace { expected, actual })) => (
            StatusCode::FORBIDDEN,
            Json(json!({
                "error": "forbidden",
                "message": format!("pairing code is scoped to workspace `{actual}`, not `{expected}`"),
            })),
        )
            .into_response(),
        Ok(Err(escurel_local::PairingExchangeError::InvalidCode)) => (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "error": "pairing_code_invalid", "message": "pairing code is invalid" })),
        )
            .into_response(),
        Ok(Err(escurel_local::PairingExchangeError::Expired)) => (
            StatusCode::GONE,
            Json(json!({ "error": "pairing_code_expired", "message": "pairing code has expired" })),
        )
            .into_response(),
        Ok(Err(escurel_local::PairingExchangeError::AlreadyUsed)) => (
            StatusCode::GONE,
            Json(json!({ "error": "pairing_code_already_used", "message": "pairing code already used" })),
        )
            .into_response(),
        _ => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "pairing_claim_failed", "message": "pairing claim failed" })),
        )
            .into_response(),
    }
}

async fn default_pair_status(
    State(local): State<LocalRouterState>,
    AxumPath(id): AxumPath<String>,
    headers: HeaderMap,
) -> axum::response::Response {
    let ws = local.default_workspace.clone();
    workspace_pair_status(State(local), AxumPath((ws, id)), headers).await
}

async fn workspace_pair_status(
    State(local): State<LocalRouterState>,
    AxumPath((workspace, id)): AxumPath<(String, String)>,
    headers: HeaderMap,
) -> axum::response::Response {
    let Some(ws_state) = local.workspaces.get(&workspace) else {
        return workspace_not_found(&workspace);
    };
    let principal = match crate::auth_gate::authenticate(ws_state, &headers).await {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    if let Err(resp) = principal.require_local_admin_http("GET /pair/status") {
        return resp;
    }
    let Some(pairing_codes) = local.pairing_codes.clone() else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "pairing_unavailable" })),
        )
            .into_response();
    };
    let snap = tokio::task::spawn_blocking(move || {
        pairing_codes.status(&id, escurel_local::current_unix_secs())
    })
    .await
    .ok()
    .flatten();
    match snap {
        Some(s) => (StatusCode::OK, Json(s)).into_response(),
        None => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "not_found", "message": "pairing session not found" })),
        )
            .into_response(),
    }
}

async fn default_pair_refresh(
    State(local): State<LocalRouterState>,
    body: Result<Json<PairRefreshRequest>, JsonRejection>,
) -> axum::response::Response {
    let ws = local.default_workspace.clone();
    workspace_pair_refresh(State(local), AxumPath(ws), body).await
}

async fn workspace_pair_refresh(
    State(local): State<LocalRouterState>,
    AxumPath(workspace): AxumPath<String>,
    body: Result<Json<PairRefreshRequest>, JsonRejection>,
) -> axum::response::Response {
    let Some(ws_state) = local.workspaces.get(&workspace) else {
        return workspace_not_found(&workspace);
    };
    if ws_state
        .tenant_suspended
        .load(std::sync::atomic::Ordering::Relaxed)
    {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "tenant_suspended", "message": "tenant is suspended" })),
        )
            .into_response();
    }
    let Json(req) = match body {
        Ok(b) => b,
        Err(err) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "invalid_request", "message": err.to_string() })),
            )
                .into_response();
        }
    };
    let Some(companion_store) = local.companion_token_store.clone() else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "pairing_unavailable" })),
        )
            .into_response();
    };
    let Ok(permit) = local.pair_exchange_sem.clone().try_acquire_owned() else {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({ "error": "rate_limited", "message": "too many concurrent refreshes" })),
        )
            .into_response();
    };
    let ws_expected = workspace.clone();
    let res = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        companion_store.refresh_with_proof_at(
            &req.device_id,
            &ws_expected,
            req.timestamp_unix,
            &req.nonce,
            &req.signature_b64,
            escurel_local::SHORT_LIVED_COMPANION_TOKEN_TTL_SECS,
            escurel_local::current_unix_secs(),
        )
    })
    .await;
    match res {
        Ok(Ok((record, token))) => (
            StatusCode::OK,
            Json(json!({
                "id": record.id,
                "label": record.label,
                "workspace": record.workspace,
                "role": record.role.as_str(),
                "expires_at_unix": record.expires_at_unix,
                "token": token,
                "refresh_supported": true,
            })),
        )
            .into_response(),
        Ok(Err(err)) => {
            let msg = err.to_string();
            let lower = msg.to_ascii_lowercase();
            let status = if lower.contains("too many unexpired") {
                StatusCode::TOO_MANY_REQUESTS
            } else if lower.contains("workspace") {
                StatusCode::FORBIDDEN
            } else {
                StatusCode::UNAUTHORIZED
            };
            (
                status,
                Json(json!({ "error": "refresh_rejected", "message": msg })),
            )
                .into_response()
        }
        Err(_) => (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "refresh_failed", "message": "token refresh failed" })),
        )
            .into_response(),
    }
}

async fn workspace_pair_exchange(
    State(local): State<LocalRouterState>,
    AxumPath(workspace): AxumPath<String>,
    body: Result<Json<PairExchangeRequest>, JsonRejection>,
) -> axum::response::Response {
    let Some(ws_state) = local.workspaces.get(&workspace) else {
        return workspace_not_found(&workspace);
    };
    if ws_state
        .tenant_suspended
        .load(std::sync::atomic::Ordering::Relaxed)
    {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "tenant_suspended", "message": "tenant is suspended" })),
        )
            .into_response();
    }
    let Json(req) = match body {
        Ok(b) => b,
        Err(err) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({
                    "error": "invalid_request",
                    "message": format!("invalid pairing exchange request: {err}"),
                })),
            )
                .into_response();
        }
    };
    let (Some(pairing_codes), Some(companion_store)) = (
        local.pairing_codes.clone(),
        local.companion_token_store.clone(),
    ) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({
                "error": "pairing_unavailable",
                "message": "pairing code exchange is not enabled on this server",
            })),
        )
            .into_response();
    };
    let Ok(permit) = local.pair_exchange_sem.clone().try_acquire_owned() else {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({
                "error": "rate_limited",
                "message": "too many concurrent pairing exchanges; please retry shortly",
            })),
        )
            .into_response();
    };
    let code = req.code;
    let label = req.label;
    let has_any_pop = req.pop_timestamp_unix.is_some()
        || req.pop_nonce.is_some()
        || req.pop_signature_b64.is_some();
    let device_pop = if let Some(pk) = req.device_pubkey_b64 {
        match (req.pop_timestamp_unix, req.pop_nonce, req.pop_signature_b64) {
            (Some(ts), Some(nonce), Some(sig)) => Some((pk, ts, nonce, sig)),
            _ => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({
                        "error": "invalid_request",
                        "message": "device_pubkey_b64 requires pop_timestamp_unix, pop_nonce, and pop_signature_b64",
                    })),
                )
                    .into_response();
            }
        }
    } else if has_any_pop {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "error": "invalid_request",
                "message": "partial proof-of-possession fields require device_pubkey_b64",
            })),
        )
            .into_response();
    } else if !local.allow_legacy_non_pop_exchange {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "error": "pop_required",
                "message": "device proof-of-possession is required for pairing exchange",
            })),
        )
            .into_response();
    } else {
        None
    };
    let refresh_supported = device_pop.is_some();
    let owner_bundle = local.owner_keys.as_ref().map(|k| k.public_bundle());
    let ws_expected = workspace.clone();
    let result = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        let pop_ref = device_pop
            .as_ref()
            .map(|(pk, ts, nonce, sig)| (pk.as_str(), *ts, nonce.as_str(), sig.as_str()));
        pairing_codes.exchange_with_proof_at(
            &code,
            &companion_store,
            label.as_deref(),
            Some(&ws_expected),
            pop_ref,
            escurel_local::current_unix_secs(),
        )
    })
    .await;
    match result {
        Ok(Ok((record, token))) => {
            let mut body = json!({
                "id": record.id,
                "label": record.label,
                "workspace": record.workspace,
                "role": record.role.as_str(),
                "expires_at_unix": record.expires_at_unix,
                "token": token,
                "refresh_supported": refresh_supported,
            });
            if let Some(bundle) = owner_bundle {
                body["owner_node"] = json!(bundle.owner_node);
                body["owner_signing_pubkey_b64"] = json!(bundle.signing_public_key_b64);
                body["hpke_public_key_b64"] = json!(bundle.hpke_public_key_b64);
                body["hpke_thumbprint"] = json!(bundle.hpke_thumbprint);
            }
            (StatusCode::OK, Json(body)).into_response()
        }
        Ok(Err(escurel_local::PairingExchangeError::InvalidInput(msg))) => (
            StatusCode::UNAUTHORIZED,
            Json(json!({
                "error": "pop_invalid",
                "message": msg,
            })),
        )
            .into_response(),
        Ok(Err(escurel_local::PairingExchangeError::InvalidCode)) => (
            StatusCode::UNAUTHORIZED,
            Json(json!({
                "error": "pairing_code_invalid",
                "message": "pairing code is invalid",
            })),
        )
            .into_response(),
        Ok(Err(escurel_local::PairingExchangeError::Expired)) => (
            StatusCode::GONE,
            Json(json!({
                "error": "pairing_code_expired",
                "message": "pairing code has expired; generate a new QR code on your desktop",
            })),
        )
            .into_response(),
        Ok(Err(escurel_local::PairingExchangeError::AlreadyUsed)) => (
            StatusCode::GONE,
            Json(json!({
                "error": "pairing_code_already_used",
                "message": "pairing code has already been used; generate a new QR code on your desktop",
            })),
        )
            .into_response(),
        Ok(Err(escurel_local::PairingExchangeError::WrongWorkspace { expected, actual })) => (
            StatusCode::FORBIDDEN,
            Json(json!({
                "error": "forbidden",
                "message": format!(
                    "pairing code is scoped to workspace `{actual}`, not `{expected}`"
                ),
            })),
        )
            .into_response(),
        Ok(Err(err)) => {
            tracing::error!(error = %err, "pairing exchange failed");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "error": "pairing_exchange_failed",
                    "message": "pairing exchange failed",
                })),
            )
                .into_response()
        }
        Err(err) => {
            tracing::error!(error = %err, "pairing exchange task panicked");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "error": "pairing_exchange_failed",
                    "message": "pairing exchange failed",
                })),
            )
                .into_response()
        }
    }
}

async fn local_version(State(local): State<LocalRouterState>) -> impl IntoResponse {
    version(State(local.default_state())).await
}

async fn local_openapi_json(State(local): State<LocalRouterState>) -> impl IntoResponse {
    let _ = &local.version;
    openapi_json(State(local.default_state())).await
}

const DEFAULT_SYNC_TRIGGER_TIMEOUT_MS: u64 = 15_000;
const MIN_SYNC_TRIGGER_TIMEOUT_MS: u64 = 100;
const MAX_SYNC_TRIGGER_TIMEOUT_MS: u64 = 60_000;

#[derive(Debug, Default, Deserialize)]
struct SyncTriggerRequest {
    #[serde(default)]
    timeout_ms: Option<u64>,
}

async fn default_sync_trigger(
    State(local): State<LocalRouterState>,
    peer: ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> axum::response::Response {
    let ws = local.default_workspace.clone();
    workspace_sync_trigger(State(local), AxumPath(ws), peer, headers, body).await
}

async fn workspace_sync_trigger(
    State(local): State<LocalRouterState>,
    AxumPath(workspace): AxumPath<String>,
    ConnectInfo(peer): ConnectInfo<SocketAddr>,
    headers: HeaderMap,
    body: Bytes,
) -> axum::response::Response {
    if !peer.ip().is_loopback() {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({
                "error": "forbidden",
                "message": "POST /sync/trigger is only permitted from loopback",
            })),
        )
            .into_response();
    }
    let Some(st) = local.workspaces.get(&workspace) else {
        return workspace_not_found(&workspace);
    };
    let principal = match crate::auth_gate::authenticate(st, &headers).await {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    if let Err(resp) = principal.require_local_admin_http("POST /sync/trigger") {
        return resp;
    }

    let req: SyncTriggerRequest = if body.iter().all(u8::is_ascii_whitespace) {
        SyncTriggerRequest::default()
    } else {
        match serde_json::from_slice(&body) {
            Ok(parsed) => parsed,
            Err(err) => {
                return (
                    StatusCode::BAD_REQUEST,
                    Json(json!({
                        "error": "invalid_request",
                        "message": format!("invalid sync trigger JSON body: {err}"),
                    })),
                )
                    .into_response();
            }
        }
    };
    let timeout_ms = req
        .timeout_ms
        .unwrap_or(DEFAULT_SYNC_TRIGGER_TIMEOUT_MS)
        .clamp(MIN_SYNC_TRIGGER_TIMEOUT_MS, MAX_SYNC_TRIGGER_TIMEOUT_MS);

    let started = Instant::now();
    let (triggered, completed) = match local.sync_triggers.get(&workspace) {
        Some(handle) => {
            let done = handle
                .trigger_and_wait(Duration::from_millis(timeout_ms))
                .await;
            (true, done)
        }
        None => (false, true),
    };
    let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
    let timed_out = triggered && !completed;

    let watch = match local.watch_statuses.get(&workspace) {
        Some(w) => Some(w.read().await.clone()),
        None => None,
    };
    let peer_sync = match local.peer_sync_statuses.get(&workspace) {
        Some(ps) => Some(ps.read().await.clone()),
        None => None,
    };
    let peer_sync_secs = local.peer_sync_secs.get(&workspace).copied();
    let sync_health = assemble_sync_health_report(
        &workspace,
        watch.as_ref(),
        peer_sync.as_ref(),
        peer_sync_secs,
        false,
        chrono::Utc::now(),
    );
    if let Some(emitter) = local.sync_emitters.get(&workspace) {
        emitter.lock().await.maybe_emit(&sync_health);
    }

    let status = if timed_out {
        StatusCode::ACCEPTED
    } else {
        StatusCode::OK
    };
    (
        status,
        Json(json!({
            "workspace": workspace,
            "triggered": triggered,
            "completed": completed,
            "timed_out": timed_out,
            "duration_ms": duration_ms,
            "sync_health": sync_health,
        })),
    )
        .into_response()
}

fn assemble_readyz_entry(
    workspace: &str,
    report: ReadinessReport,
    watch: Option<WatchStatus>,
    peer_sync: Option<PeerSyncStatus>,
    peer_sync_secs: Option<u64>,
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
    let mut notices: Vec<String> = report.notices().into_iter().map(str::to_owned).collect();
    let sync_health = assemble_sync_health_report(
        workspace,
        watch.as_ref(),
        peer_sync.as_ref(),
        peer_sync_secs,
        false,
        chrono::Utc::now(),
    );
    let watch_degraded = watch
        .as_ref()
        .is_some_and(|w| w.errors.iter().any(|e| e.path == "watcher"));
    if watch_degraded {
        up = false;
    }
    for notice in &sync_health.notices {
        if !notices.iter().any(|existing| existing == notice) {
            notices.push(notice.clone());
        }
    }

    let mut body = serde_json::Map::new();
    body.insert("ready".to_owned(), json!(up));
    if watch_degraded {
        body.insert("watch_degraded".to_owned(), json!(true));
    }
    if let Some(recovery) = recovery {
        notices.push("rebuilt_from_corruption".to_owned());
        body.insert("recovery".to_owned(), json!(recovery));
    }
    body.insert("notices".to_owned(), json!(notices));
    body.insert("components".to_owned(), json!(report));
    body.insert("sync_health".to_owned(), json!(sync_health));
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
    let (up, body) = assemble_readyz_entry("test", report, watch, peer_sync, None, None);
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
    let peer_sync_secs = local.peer_sync_secs.get(name).copied();
    assemble_readyz_entry(
        name,
        report,
        watch,
        peer_sync,
        peer_sync_secs,
        local.recovery_notices.get(name),
    )
}

async fn local_aggregate_readyz(
    State(local): State<LocalRouterState>,
    headers: HeaderMap,
) -> axum::response::Response {
    let default_state = local.default_state();
    let show_details = crate::auth_gate::authenticate(&default_state, &headers)
        .await
        .is_ok_and(|p| p.is_admin());

    let mut all_up = true;
    let mut workspaces = serde_json::Map::new();
    for (name, st) in local.workspaces.iter() {
        let (ws_up, entry) = build_workspace_readyz_entry(&local, name, st).await;
        if !ws_up {
            all_up = false;
        }
        if show_details {
            workspaces.insert(name.clone(), Value::Object(entry));
        }
    }
    let status = if all_up {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    if show_details {
        (
            status,
            Json(json!({
                "ready": all_up,
                "default_workspace": local.default_workspace,
                "workspaces": Value::Object(workspaces),
            })),
        )
            .into_response()
    } else {
        (status, Json(json!({ "ready": all_up }))).into_response()
    }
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
    headers: HeaderMap,
) -> axum::response::Response {
    let Some(st) = local.workspaces.get(&workspace) else {
        return workspace_not_found(&workspace);
    };
    let show_details = crate::auth_gate::authenticate(st, &headers)
        .await
        .is_ok_and(|p| p.is_admin());
    let (up, mut body) = build_workspace_readyz_entry(&local, &workspace, st).await;
    let status = if up {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    if show_details {
        body.insert("workspace".to_owned(), json!(workspace));
        (status, Json(Value::Object(body))).into_response()
    } else {
        (status, Json(json!({ "ready": up }))).into_response()
    }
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
    let Some(st) = local.workspaces.get(&workspace) else {
        return workspace_not_found(&workspace);
    };
    let (capture_sha, caller_supplied_event_id, label_skill) = if body.0.method == "tools/call"
        && body.0.params.get("name").and_then(Value::as_str) == Some("capture_event")
    {
        let args = body.0.params.get("arguments");
        let sha = args
            .and_then(|a| a.get("body"))
            .and_then(Value::as_str)
            .map(escurel_local::fs::sha256_hex);
        let supplied_id = args
            .and_then(|a| a.get("event_id"))
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned);
        let label = args
            .and_then(|a| a.get("label_skill"))
            .and_then(Value::as_str)
            .map(str::trim)
            .map(str::to_owned);
        (sha, supplied_id, label)
    } else {
        (None, None, None)
    };
    let is_reserved_or_control = label_skill
        .as_deref()
        .is_some_and(|l| l.starts_with("escurel:"));
    let owner_keys = local.owner_keys.clone();
    let resp = crate::mcp::mcp(State(st.clone()), raw_query, headers, body).await;
    if resp.status().is_success()
        && !is_reserved_or_control
        && let (Some(keys), Some(sha)) = (owner_keys, capture_sha)
        && resp
            .headers()
            .get(axum::http::header::CONTENT_TYPE)
            .and_then(|v| v.to_str().ok())
            .is_some_and(|ct| ct.contains("application/json"))
    {
        let (mut parts, body_stream) = resp.into_parts();
        if let Ok(bytes) = axum::body::to_bytes(body_stream, 4 * 1024 * 1024).await {
            if let Ok(mut rpc_val) = serde_json::from_slice::<Value>(&bytes)
                && let Some(result_val) = rpc_val.get("result").cloned()
                && let Ok(payload) = escurel_types::call_result::unwrap_call_result(result_val)
                && let Some(evt_id) = payload
                    .get("event_id")
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            {
                // Skip receipt/conflict check on idempotent server no-op responses (`already: true`).
                let is_already = payload.get("already").and_then(Value::as_bool) == Some(true);
                if is_already {
                    return axum::response::Response::from_parts(
                        parts,
                        axum::body::Body::from(bytes),
                    );
                }
                // Fail closed (withhold receipt) when stored row or authoritative seq lookup fails.
                let (stored_body, stored_rev) = if let Some(handle) = st.indexer.as_ref() {
                    let idx = handle.current();
                    match idx.get_event(&evt_id).await {
                        Ok(Some(ev)) => {
                            let seq = idx.event_seq(&evt_id).await.ok().flatten().unwrap_or(0);
                            if seq > 0 {
                                (Some(ev.body), Some(u64::try_from(seq).unwrap_or(0)))
                            } else {
                                let max_seq = idx.max_event_seq().await.unwrap_or(0);
                                let rev =
                                    (max_seq > 0).then(|| u64::try_from(max_seq).unwrap_or(0));
                                (Some(ev.body), rev)
                            }
                        }
                        Ok(None) | Err(_) => (None, None),
                    }
                } else {
                    (None, None)
                };
                let Some(stored_text) = stored_body else {
                    return axum::response::Response::from_parts(
                        parts,
                        axum::body::Body::from(bytes),
                    );
                };
                let stored_sha = escurel_local::fs::sha256_hex(&stored_text);
                if caller_supplied_event_id.is_some() && stored_sha != sha {
                    let conflict = json!({
                        "jsonrpc": "2.0",
                        "id": rpc_val.get("id").cloned().unwrap_or(Value::Null),
                        "error": {
                            "code": -32009,
                            "message": "event_id already exists with conflicting body",
                            "data": { "code": "event_id_conflict", "event_id": evt_id }
                        }
                    });
                    parts.headers.remove(axum::http::header::CONTENT_LENGTH);
                    return axum::response::Response::from_parts(
                        parts,
                        axum::body::Body::from(serde_json::to_vec(&conflict).unwrap_or_default()),
                    );
                }
                let Some(rev) = stored_rev.filter(|&r| r > 0) else {
                    return axum::response::Response::from_parts(
                        parts,
                        axum::body::Body::from(bytes),
                    );
                };
                let receipt = keys.sign_capture_receipt(
                    &evt_id,
                    &workspace,
                    rev,
                    &stored_sha,
                    escurel_local::current_unix_secs(),
                );
                if let Some(res_obj) = rpc_val.get_mut("result").and_then(Value::as_object_mut) {
                    res_obj.insert(
                        "receipt".to_owned(),
                        serde_json::to_value(receipt).unwrap_or(Value::Null),
                    );
                }
                parts.headers.remove(axum::http::header::CONTENT_LENGTH);
                return axum::response::Response::from_parts(
                    parts,
                    axum::body::Body::from(serde_json::to_vec(&rpc_val).unwrap_or_default()),
                );
            }
            return axum::response::Response::from_parts(parts, axum::body::Body::from(bytes));
        }
        return (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(json!({ "error": "receipt_error", "message": "failed to read MCP response" })),
        )
            .into_response();
    }
    resp
}

async fn default_mcp_sse(
    State(local): State<LocalRouterState>,
    raw_query: RawQuery,
    headers: HeaderMap,
) -> axum::response::Response {
    let ws = local.default_workspace.clone();
    workspace_mcp_sse(State(local), AxumPath(ws), raw_query, headers).await
}

async fn workspace_mcp_sse(
    State(local): State<LocalRouterState>,
    AxumPath(workspace): AxumPath<String>,
    raw_query: RawQuery,
    headers: HeaderMap,
) -> axum::response::Response {
    match local.workspaces.get(&workspace) {
        Some(st) => crate::mcp::mcp_sse(State(st.clone()), raw_query, headers).await,
        None => workspace_not_found(&workspace),
    }
}

async fn default_mcp_delete(
    State(local): State<LocalRouterState>,
    headers: HeaderMap,
) -> axum::response::Response {
    let ws = local.default_workspace.clone();
    workspace_mcp_delete(State(local), AxumPath(ws), headers).await
}

async fn workspace_mcp_delete(
    State(local): State<LocalRouterState>,
    AxumPath(workspace): AxumPath<String>,
    headers: HeaderMap,
) -> axum::response::Response {
    match local.workspaces.get(&workspace) {
        Some(st) => crate::mcp::mcp_delete(State(st.clone()), headers).await,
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

#[derive(Debug, Default, Deserialize)]
struct SyncDeltaQuery {
    #[serde(default)]
    since_cursor: Option<String>,
    #[serde(default)]
    limit: Option<usize>,
}

async fn default_sync_delta(
    State(local): State<LocalRouterState>,
    headers: HeaderMap,
    query: Query<SyncDeltaQuery>,
) -> axum::response::Response {
    let ws = local.default_workspace.clone();
    workspace_sync_delta(State(local), AxumPath(ws), headers, query).await
}

/// Compute a live deterministic 64-bit ACL epoch over the workspace's `event_acl`
/// mode and every skill's visibility/owner/ACL configuration so any ACL edit
/// immediately invalidates prior delta sync cursors (`410 cursor_expired`).
async fn compute_workspace_acl_epoch(ws_state: &AppState, indexer: &escurel_index::Indexer) -> u64 {
    use sha2::{Digest as _, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(b"escurel-acl-epoch-v1\0");
    hasher.update([match ws_state.event_acl {
        crate::server::EventAclMode::Off => 0,
        crate::server::EventAclMode::Log => 1,
        crate::server::EventAclMode::Enforce => 2,
    }]);
    if let Ok(mut skills) = indexer.list_skills().await {
        skills.sort_by(|a, b| a.id.cmp(&b.id));
        for sk in skills {
            hasher.update(sk.id.as_bytes());
            hasher.update(b"\0");
            hasher.update(format!("{:?}", sk.visibility).as_bytes());
            hasher.update(b"\0");
            if let Some(ref owner) = sk.owner_field {
                hasher.update(owner.as_bytes());
            }
            hasher.update(b"\0");
            hasher.update(format!("{:?}", sk.acl).as_bytes());
            hasher.update([u8::from(sk.instance_acl_disabled)]);
            hasher.update(b"\n");
        }
    }
    let digest = hasher.finalize();
    let mut buf = [0u8; 8];
    buf.copy_from_slice(&digest[..8]);
    u64::from_be_bytes(buf).max(1)
}

async fn workspace_sync_delta(
    State(local): State<LocalRouterState>,
    AxumPath(workspace): AxumPath<String>,
    headers: HeaderMap,
    Query(query): Query<SyncDeltaQuery>,
) -> axum::response::Response {
    const MAX_DELTA_LIMIT: usize = 200;
    let Some(ws_state) = local.workspaces.get(&workspace) else {
        return workspace_not_found(&workspace);
    };
    let principal = match crate::auth_gate::authenticate(ws_state, &headers).await {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    if let Some(refused) = crate::role_gate::surface_refusal(ws_state, &principal, "/sync/delta") {
        return refused;
    }
    if ws_state
        .tenant_suspended
        .load(std::sync::atomic::Ordering::Relaxed)
        && principal.is_suspended_blocked()
    {
        return (
            StatusCode::FORBIDDEN,
            Json(json!({ "error": "tenant_suspended", "message": "tenant is suspended" })),
        )
            .into_response();
    }
    if let Some(q) = ws_state.quota.as_ref()
        && let Err(err) = q.try_consume(principal.tenant_id(), escurel_quota::Dimension::Queries)
    {
        return (
            StatusCode::TOO_MANY_REQUESTS,
            Json(json!({ "error": "rate_limited", "message": err.to_string() })),
        )
            .into_response();
    }
    let Some(handle) = ws_state.indexer.as_ref() else {
        return (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(json!({ "error": "indexer_unavailable", "message": "workspace indexer unavailable" })),
        )
            .into_response();
    };
    let indexer = handle.current();
    let acl_epoch = compute_workspace_acl_epoch(ws_state, &indexer).await;
    let limit = query.limit.unwrap_or(50).clamp(1, MAX_DELTA_LIMIT);
    let since_cursor = query
        .since_cursor
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());

    let after_seq: i64 = if let Some(ref cur) = since_cursor {
        let mut parts = cur.splitn(3, ':');
        let (Some("v1"), Some(ep_str), Some(seq_str)) = (parts.next(), parts.next(), parts.next())
        else {
            return (
                StatusCode::GONE,
                Json(json!({ "error": "cursor_expired", "message": "cursor format expired; perform snapshot resync" })),
            )
                .into_response();
        };
        let Ok(ep) = ep_str.parse::<u64>() else {
            return (
                StatusCode::GONE,
                Json(json!({ "error": "cursor_expired", "message": "cursor epoch invalid; perform snapshot resync" })),
            )
                .into_response();
        };
        if ep != acl_epoch {
            return (
                StatusCode::GONE,
                Json(json!({ "error": "cursor_expired", "message": "ACL changed since cursor; perform snapshot resync" })),
            )
                .into_response();
        }
        if seq_str == "start" || seq_str == "head" {
            0
        } else if let Ok(s) = seq_str.parse::<i64>() {
            s
        } else {
            return (
                StatusCode::GONE,
                Json(json!({ "error": "cursor_expired", "message": "cursor sequence invalid; perform snapshot resync" })),
            )
                .into_response();
        }
    } else {
        0
    };

    let batch_cap = escurel_index::EVENTS_MAX_LIMIT;
    let events = match indexer.list_inbox_since_seq(after_seq, batch_cap).await {
        Ok(list) => list,
        Err(err) => {
            tracing::error!(error = %err, workspace, "sync/delta list_inbox_since_seq failed");
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "delta_failed", "message": "failed to load delta events" })),
            )
                .into_response();
        }
    };

    let raw_len = events.len();
    let last_scanned_seq = events.last().map(|(seq, _)| *seq);
    let caller = crate::ws::WsCaller::from_principal(ws_state, &principal);
    let mut visible = Vec::with_capacity(events.len());
    for (seq, ev) in events {
        if crate::ws::event_push_allowed(ws_state, &caller, &ev).await {
            visible.push((seq, ev));
        }
    }

    let has_more = visible.len() > limit || raw_len >= batch_cap;
    let slice = &visible[..visible.len().min(limit)];
    // If more visible events remain inside this scanned batch, resume from the last
    // returned visible event's seq. Otherwise advance past ALL scanned rows (including
    // ACL-filtered rows!) so delta sync can never stall behind a filtered batch.
    let next_cursor = if visible.len() > limit {
        slice
            .last()
            .map(|(seq, _)| format!("v1:{acl_epoch}:{seq}"))
            .unwrap_or_else(|| format!("v1:{acl_epoch}:{}", last_scanned_seq.unwrap_or(after_seq)))
    } else {
        format!("v1:{acl_epoch}:{}", last_scanned_seq.unwrap_or(after_seq))
    };
    let removed_event_ids = if after_seq > 0 {
        let candidates = indexer
            .list_non_inbox_events(batch_cap)
            .await
            .unwrap_or_default();
        let mut allowed_removed = Vec::new();
        for ev in candidates {
            if crate::ws::event_push_allowed(ws_state, &caller, &ev).await {
                allowed_removed.push(ev.event_id);
            }
        }
        allowed_removed
    } else {
        Vec::new()
    };
    let event_json: Vec<Value> = slice
        .iter()
        .map(|(_, ev)| crate::mcp::event_to_json(ev))
        .collect();
    (
        StatusCode::OK,
        Json(json!({
            "workspace": workspace,
            "acl_epoch": acl_epoch,
            "events": event_json,
            "removed_event_ids": removed_event_ids,
            "next_cursor": next_cursor,
            "has_more": has_more,
        })),
    )
        .into_response()
}

async fn workspace_ingest_upload(
    State(local): State<LocalRouterState>,
    AxumPath(workspace): AxumPath<String>,
    headers: HeaderMap,
    body: Json<IngestUploadRequest>,
) -> axum::response::Response {
    let Some(st) = local.workspaces.get(&workspace) else {
        return workspace_not_found(&workspace);
    };
    let content_sha256 = body.0.content_sha256_hint();
    let owner_keys = local.owner_keys.clone();
    let resp = crate::mcp::ingest_upload(State(st.clone()), headers, body).await;
    if resp.status().is_success()
        && let (Some(keys), Some(sha)) = (owner_keys, content_sha256)
    {
        let (mut parts, body_stream) = resp.into_parts();
        let Ok(bytes) = axum::body::to_bytes(body_stream, 4 * 1024 * 1024).await else {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "receipt_error", "message": "failed to read upload response" })),
            )
                .into_response();
        };
        if let Ok(mut json_val) = serde_json::from_slice::<Value>(&bytes)
            && let Some(evt_id) = json_val.get("event_id").and_then(Value::as_str)
        {
            // Withhold receipt if authoritative monotonic sequence cannot be determined.
            let rev_opt = if let Some(handle) = st.indexer.as_ref() {
                let idx = handle.current();
                let seq = idx.event_seq(evt_id).await.ok().flatten().unwrap_or(0);
                if seq > 0 {
                    Some(u64::try_from(seq).unwrap_or(0))
                } else {
                    let max_seq = idx.max_event_seq().await.unwrap_or(0);
                    (max_seq > 0).then(|| u64::try_from(max_seq).unwrap_or(0))
                }
            } else {
                json_val.get("revision").and_then(Value::as_u64)
            };
            let Some(rev) = rev_opt.filter(|&r| r > 0) else {
                return axum::response::Response::from_parts(parts, axum::body::Body::from(bytes));
            };
            let receipt = keys.sign_capture_receipt(
                evt_id,
                &workspace,
                rev,
                &sha,
                escurel_local::current_unix_secs(),
            );
            json_val["receipt"] = serde_json::to_value(receipt).unwrap_or(Value::Null);
            parts.headers.remove(axum::http::header::CONTENT_LENGTH);
            return axum::response::Response::from_parts(
                parts,
                axum::body::Body::from(serde_json::to_vec(&json_val).unwrap_or_default()),
            );
        }
        return axum::response::Response::from_parts(parts, axum::body::Body::from(bytes));
    }
    resp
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
pub(crate) fn test_server_config(workspace: &str) -> ServerConfig {
    ServerConfig {
        write_acl: crate::WriteAclMode::Off,
        skill_write_policy: escurel_index::SkillWritePolicy::default(),
        event_acl: crate::EventAclMode::Off,
        role_tools: crate::role_gate::RoleTools::default(),
        bridge_chat_skill: escurel_types::bridge::DEFAULT_CHAT_SKILL.to_owned(),
        toolcall_detail: crate::ToolcallDetailMode::default(),
        autonomy_lint: crate::AutonomyLintMode::default(),
        egress: crate::egress::EgressPolicy::default(),
        listen: "127.0.0.1:0".to_owned(),
        version: "test".to_owned(),
        readiness: Arc::new(crate::health::AlwaysReady),
        served_tenant: Some(workspace.to_owned()),
        indexer: None,
        mirror: None,
        mirror_sync: None,
        mirror_directory: None,
        verifier: None,
        signer: None,
        bridge_mint: None,
        minted_run_sweep: None,
        quota: None,
        tenant_suspended: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        emit_edit_events: false,
        run_progress_keep: crate::mcp::DEFAULT_RUN_PROGRESS_KEEP,
        run_transcript_retention: None,
        fts_refresh: None,
        shutdown_drain: Duration::from_secs(2),
        event_claim_boot_grace: Duration::ZERO,
        tenant_store: None,
        crdt_backend: None,
        embedder_reload: None,
        embedder_factory: None,
        demo_dir: None,
        mcp_max_body_bytes: 1024 * 1024,
        mcp_tool_profile: crate::ToolProfile::default(),
        ingest_max_body_bytes: 4 * 1024 * 1024,
        vfs_ingest: crate::vfs_ingest::VfsIngestConfig::default(),
        webhook_url: None,
        webhook_secret: None,
        schedule_webhook_secret: None,
        pack_secret: None,
        operation_slug_secret: None,
        metrics_listen: None,
        reader_mode: false,
        lake: None,
        snapshot_keep: 0,
        last_published_epoch: Arc::new(std::sync::Mutex::new(None)),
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

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn peer_sync_worker_wakes_on_trigger_and_emits_sync_events() {
        use escurel_embed::{Embedder, ZeroEmbedder};
        use escurel_index::{Indexer, IndexerHandle, Migrator};
        use escurel_mirror::MirrorScope;
        use escurel_mirror::peer::{PeerMirror, PeerOptions};
        use escurel_storage::remote::fake::FakeRemoteStore;
        use escurel_storage::{FsStore, Key, LaneStore, RemoteStore};

        let dir = tempfile::TempDir::new().unwrap();
        let remote = Arc::new(FakeRemoteStore::new());
        let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(dir.path().join("lane")));
        let conn = duckdb::Connection::open(dir.path().join("escurel.duckdb")).unwrap();
        Migrator::up(&conn).unwrap();
        let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
        let indexer = Arc::new(Indexer::new(store, embedder, conn, "acme").unwrap());
        indexer
            .update_page(
                "markdown/skills/note.md",
                "---\nkind: skill\nid: note\ndescription: Note.\n---\n# note\n",
            )
            .await
            .unwrap();
        let handle_idx = IndexerHandle::fixed(Arc::clone(&indexer));

        let peer = Arc::new(
            PeerMirror::open(
                &dir.path().join("peer-state"),
                "acme",
                "macbook",
                MirrorScope::new(["note"]),
                Arc::clone(&remote) as Arc<dyn RemoteStore>,
                PeerOptions::default(),
            )
            .unwrap(),
        );
        let peer_cfg = WorkspacePeerConfig {
            provider: "onedrive".to_owned(),
            folder: "Escurel/acme".to_owned(),
            folder_id: None,
            client_id: "cid".to_owned(),
            device_name: "macbook".to_owned(),
            // Very long interval so ONLY manual trigger wakes the worker!
            sync_secs: 3600,
            kinds: vec!["note".to_owned()],
            device_code_url: None,
            token_url: None,
            api_base: None,
        };
        let status = initial_peer_sync_status(&peer_cfg, &peer);
        let (events_tx, mut events_rx) = broadcast::channel(32);
        let emitter = Arc::new(Mutex::new(SyncEventEmitter::new(
            "acme".to_owned(),
            events_tx,
        )));

        let (trigger, worker_handle) = spawn_peer_sync_worker(
            PeerSyncWorkerConfig {
                workspace: "acme".to_owned(),
                provider: "onedrive".to_owned(),
                sync_secs: 3600,
                peer_mirror: Arc::clone(&peer),
                status: Arc::clone(&status),
            },
            handle_idx,
            Arc::clone(&emitter),
        );

        // Wait for initial boot pull pass via a trigger, then push a new remote page.
        assert!(trigger.trigger_and_wait(Duration::from_secs(5)).await);

        let remote_md = "---\nkind: instance\nskill: note\nid: remote-note\ntitle: Remote\n---\n# Remote\n\nFrom cloud.\n";
        remote
            .create(
                &Key::new("acme", "note/remote-note.md").unwrap(),
                bytes::Bytes::from_static(remote_md.as_bytes()),
            )
            .await
            .unwrap();

        // Trigger immediately wakes PeerMirror without waiting 3600s!
        assert!(trigger.trigger_and_wait(Duration::from_secs(5)).await);

        let pulled = indexer
            .read_page_markdown("markdown/instances/note/remote-note.md")
            .await
            .unwrap();
        assert!(
            pulled.as_deref().is_some_and(|s| s.contains("From cloud.")),
            "expected remote page pulled on manual trigger, got {pulled:?}"
        );
        let snap = status.read().await.clone();
        assert!(!snap.syncing);
        assert_eq!(snap.auth_state.as_deref(), Some("ok"));
        assert_eq!(snap.synced_pages, 1);

        // Auth error in apply_peer_snapshot transitions auth_state -> "expired" and SyncHealthState -> AuthRequired.
        {
            let mut guard = status.write().await;
            apply_peer_snapshot(
                &mut guard,
                &peer,
                "pull",
                Some("HTTP 401 Unauthorized: token expired".to_owned()),
            );
            assert_eq!(guard.auth_state.as_deref(), Some("expired"));
            let health = assemble_sync_health_report(
                "acme",
                None,
                Some(&guard),
                Some(3600),
                false,
                chrono::Utc::now(),
            );
            assert_eq!(health.state, SyncHealthState::AuthRequired);
            assert!(emitter.lock().await.maybe_emit(&health));
            // Duplicate state/counts must NOT re-emit.
            assert!(!emitter.lock().await.maybe_emit(&health));
        }

        // Verify escurel:sync events were broadcast on events_tx including auth_required.
        let mut saw_auth_required = false;
        while let Ok(ev) = events_rx.try_recv() {
            assert_eq!(ev.label_skill, "escurel:sync");
            if ev.status == "auth_required" {
                saw_auth_required = true;
            }
        }
        assert!(
            saw_auth_required,
            "expected escurel:sync push event with status=auth_required"
        );

        worker_handle.shutdown().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn serve_local_accepts_companion_token_and_revokes_without_restart() {
        use escurel_local::{
            CompanionTokenStore, CompanionTokenVerifier, create_dir_0700,
            default_companion_tokens_path,
        };
        use tokio_tungstenite::tungstenite::client::IntoClientRequest as _;

        let dir = tempfile::TempDir::new().unwrap();
        let data_dir = dir.path().join("data");
        create_dir_0700(&data_dir).unwrap();
        let local_tok =
            Arc::new(LocalBearerToken::load_or_generate(None, &data_dir.join("token")).unwrap());
        let companion_path = default_companion_tokens_path(&data_dir);
        let store = CompanionTokenStore::new(&companion_path);
        let verifier = Arc::new(CompanionTokenVerifier::new(&companion_path));

        let ws_cfg = test_server_config("personal");
        let mut workspaces = BTreeMap::new();
        workspaces.insert("personal".to_owned(), ws_cfg);

        let handle = serve_local(
            LocalServeConfig {
                listen: "127.0.0.1:0".to_owned(),
                prebound_listener: None,
                version: "test".to_owned(),
                default_workspace: "personal".to_owned(),
                workspaces,
                watch_configs: Vec::new(),
                peer_sync_configs: Vec::new(),
                local_token: Some(local_tok),
                companion_tokens: Some(verifier),
                companion_token_store: Some(Arc::new(CompanionTokenStore::new(&companion_path))),
                pairing_codes: Some(Arc::new(escurel_local::PairingCodeStore::new(
                    escurel_local::default_pairing_codes_path(&data_dir),
                ))),
                allow_legacy_non_pop_exchange: true,
                recovery_notices: BTreeMap::new(),
                reembed_outcomes: BTreeMap::new(),
                fts_refresh: None,
                shutdown_drain: Duration::from_secs(2),
                mcp_max_body_bytes: 1024 * 1024,
                ingest_max_body_bytes: 4 * 1024 * 1024,
                metrics_listen: None,
                demo_dir: None,
            },
            None,
            false,
        )
        .await
        .unwrap();

        let base = format!("http://{}", handle.local_addr);
        let ws_base = format!("ws://{}", handle.local_addr);
        let client = reqwest::Client::new();

        // Issue a companion token AFTER server startup (zero restart!).
        let (rec, plain) = store.issue("iPhone", "personal").unwrap();

        // 1. /w/personal/mcp accepts companion token.
        let mcp_res = client
            .post(format!("{base}/w/personal/mcp"))
            .bearer_auth(&plain)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "initialize",
                "params": {}
            }))
            .send()
            .await
            .unwrap();
        assert_ne!(
            mcp_res.status(),
            reqwest::StatusCode::UNAUTHORIZED,
            "mcp should accept valid companion token"
        );

        // 2. /w/personal/ingest/upload accepts companion token (passes auth gate, even if no indexer is wired).
        let upload_res = client
            .post(format!("{base}/w/personal/ingest/upload"))
            .bearer_auth(&plain)
            .json(&json!({
                "content_type": "text/plain",
                "bytes_b64": "aGVsbG8="
            }))
            .send()
            .await
            .unwrap();
        assert!(
            upload_res.status() != reqwest::StatusCode::UNAUTHORIZED
                && upload_res.status() != reqwest::StatusCode::UNPROCESSABLE_ENTITY,
            "ingest/upload should parse and pass auth gate with valid companion token, got {}",
            upload_res.status()
        );

        // 3. /w/personal/ws accepts companion token (101 Switching Protocols).
        let mut ws_req = format!("{ws_base}/w/personal/ws")
            .into_client_request()
            .unwrap();
        ws_req
            .headers_mut()
            .insert("Authorization", format!("Bearer {plain}").parse().unwrap());
        let (mut ws_stream, ws_resp) = tokio_tungstenite::connect_async(ws_req)
            .await
            .expect("ws should accept valid companion token");
        assert_eq!(ws_resp.status().as_u16(), 101);
        let _ = ws_stream.close(None).await;

        // Revoke token WITHOUT restarting server.
        assert!(store.revoke(&rec.id).unwrap());

        // All 3 endpoints immediately return 401 Unauthorized.
        let mcp_after = client
            .post(format!("{base}/w/personal/mcp"))
            .bearer_auth(&plain)
            .json(&json!({ "jsonrpc": "2.0", "id": 2, "method": "initialize", "params": {} }))
            .send()
            .await
            .unwrap();
        assert_eq!(mcp_after.status(), reqwest::StatusCode::UNAUTHORIZED);

        let upload_after = client
            .post(format!("{base}/w/personal/ingest/upload"))
            .bearer_auth(&plain)
            .json(&json!({
                "content_type": "text/plain",
                "bytes_b64": "aGVsbG8="
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(upload_after.status(), reqwest::StatusCode::UNAUTHORIZED);

        let mut ws_req_after = format!("{ws_base}/w/personal/ws")
            .into_client_request()
            .unwrap();
        ws_req_after
            .headers_mut()
            .insert("Authorization", format!("Bearer {plain}").parse().unwrap());
        let ws_err = tokio_tungstenite::connect_async(ws_req_after)
            .await
            .unwrap_err();
        match ws_err {
            tokio_tungstenite::tungstenite::Error::Http(resp) => {
                assert_eq!(resp.status().as_u16(), 401);
            }
            other => panic!("expected HTTP 401 on revoked WS token, got {other:?}"),
        }

        handle.shutdown().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn e2e_s2_companion_denied_admin_and_s3_single_use_qr_exchange() {
        use escurel_crdt::{CrdtBackend, DuckdbCrdtBackend};
        use escurel_embed::{Embedder, ZeroEmbedder};
        use escurel_index::{Indexer, IndexerHandle, Migrator};
        use escurel_local::{
            CompanionTokenStore, CompanionTokenVerifier, PairingCodeStore, create_dir_0700,
            default_companion_tokens_path, default_pairing_codes_path,
        };
        use escurel_storage::{FsStore, LaneStore};
        use futures_util::{SinkExt as _, StreamExt as _};
        use tokio_tungstenite::tungstenite::Message as WsMessage;
        use tokio_tungstenite::tungstenite::client::IntoClientRequest as _;

        let dir = tempfile::TempDir::new().unwrap();
        let data_dir = dir.path().join("data");
        create_dir_0700(&data_dir).unwrap();
        let local_tok =
            Arc::new(LocalBearerToken::load_or_generate(None, &data_dir.join("token")).unwrap());
        let owner_plain = local_tok.expose().to_owned();
        let companion_path = default_companion_tokens_path(&data_dir);
        let companion_store = Arc::new(CompanionTokenStore::new(&companion_path));
        let verifier = Arc::new(CompanionTokenVerifier::new(&companion_path));
        let pairing_store = Arc::new(PairingCodeStore::new(default_pairing_codes_path(&data_dir)));

        // Wire a real ephemeral Indexer + DuckdbCrdtBackend with Enforce ACL modes.
        let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(dir.path().join("lane")));
        let conn = duckdb::Connection::open(dir.path().join("personal.duckdb")).unwrap();
        Migrator::up(&conn).unwrap();
        let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
        let indexer = Arc::new(Indexer::new(store, embedder, conn, "personal").unwrap());
        indexer
            .update_page(
                "markdown/skills/document.md",
                "---\nkind: skill\nid: document\ndescription: Public docs.\nacl:\n  create: [public]\n  read: [public]\n  read_events: [public]\nbackend:\n  kind: document\n  accepts: [text/plain]\n---\n# document\n",
            )
            .await
            .unwrap();
        indexer
            .update_page(
                "markdown/skills/secret_doc.md",
                "---\nkind: skill\nid: secret_doc\ndescription: Admin-only docs.\nacl:\n  create: [admin]\n  read: [admin]\n  read_events: [admin]\nbackend:\n  kind: document\n  accepts: [text/markdown]\n---\n# secret_doc\n",
            )
            .await
            .unwrap();
        indexer
            .update_page(
                "markdown/skills/note.md",
                "---\nkind: skill\nid: note\ndescription: Ordinary notes.\n---\n# note\n",
            )
            .await
            .unwrap();

        let crdt_conn = duckdb::Connection::open(dir.path().join("crdt.duckdb")).unwrap();
        Migrator::up(&crdt_conn).unwrap();
        let crdt_backend: Arc<dyn CrdtBackend> =
            Arc::new(DuckdbCrdtBackend::new(Arc::new(Mutex::new(crdt_conn))));

        let mut personal_cfg = test_server_config("personal");
        personal_cfg.indexer = Some(IndexerHandle::fixed(Arc::clone(&indexer)));
        personal_cfg.crdt_backend = Some(crdt_backend);
        personal_cfg.write_acl = crate::WriteAclMode::Enforce;
        // Intentionally leave `event_acl` at the default (`EventAclMode::Off`) to prove
        // companion devices ALWAYS enforce event ACLs even without ESCUREL_EVENT_ACL=enforce!
        personal_cfg.event_acl = crate::EventAclMode::Off;

        let mut workspaces = BTreeMap::new();
        workspaces.insert("personal".to_owned(), personal_cfg);
        workspaces.insert("work".to_owned(), test_server_config("work"));

        let handle = serve_local(
            LocalServeConfig {
                listen: "127.0.0.1:0".to_owned(),
                prebound_listener: None,
                version: "test".to_owned(),
                default_workspace: "personal".to_owned(),
                workspaces,
                watch_configs: Vec::new(),
                peer_sync_configs: Vec::new(),
                local_token: Some(local_tok),
                companion_tokens: Some(verifier),
                companion_token_store: Some(Arc::clone(&companion_store)),
                pairing_codes: Some(Arc::clone(&pairing_store)),
                allow_legacy_non_pop_exchange: true,
                recovery_notices: BTreeMap::new(),
                reembed_outcomes: BTreeMap::new(),
                fts_refresh: None,
                shutdown_drain: Duration::from_secs(2),
                mcp_max_body_bytes: 1024 * 1024,
                ingest_max_body_bytes: 4 * 1024 * 1024,
                metrics_listen: None,
                demo_dir: None,
            },
            None,
            false,
        )
        .await
        .unwrap();

        let base = format!("http://{}", handle.local_addr);
        let ws_base = format!("ws://{}", handle.local_addr);
        let client = reqwest::Client::new();

        // --- P1 #9: unauthenticated /readyz & /w/personal/readyz expose minimal { ready } only ---
        let unauth_readyz: Value = client
            .get(format!("{base}/readyz"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(unauth_readyz, json!({ "ready": true }));
        let unauth_ws_readyz: Value = client
            .get(format!("{base}/w/personal/readyz"))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(unauth_ws_readyz, json!({ "ready": true }));
        let owner_ws_readyz: Value = client
            .get(format!("{base}/w/personal/readyz"))
            .bearer_auth(&owner_plain)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(owner_ws_readyz["workspace"], "personal");

        // --- S3: single-use 120s QR pairing code exchange ---
        let (p_rec, code) = pairing_store.issue("Joachim's Phone", "personal").unwrap();

        // Wrong workspace exchange denied without consuming code.
        let wrong_ws = client
            .post(format!("{base}/w/work/pair/exchange"))
            .json(&json!({ "code": code }))
            .send()
            .await
            .unwrap();
        assert_eq!(wrong_ws.status(), reqwest::StatusCode::FORBIDDEN);

        // Invalid code denied (401).
        let invalid = client
            .post(format!("{base}/w/personal/pair/exchange"))
            .json(&json!({ "code": "0".repeat(64) }))
            .send()
            .await
            .unwrap();
        assert_eq!(invalid.status(), reqwest::StatusCode::UNAUTHORIZED);

        // Valid first exchange succeeds (200) and returns scoped expiring companion token.
        let ok = client
            .post(format!("{base}/w/personal/pair/exchange"))
            .json(&json!({ "code": code, "label": "Pixel 9" }))
            .send()
            .await
            .unwrap();
        assert_eq!(ok.status(), reqwest::StatusCode::OK);
        let ok_body: Value = ok.json().await.unwrap();
        let exchanged_token = ok_body["token"].as_str().unwrap().to_owned();
        assert_eq!(
            ok_body["id"], p_rec.id,
            "exchanged token id must match printed pairing id"
        );
        assert_eq!(ok_body["workspace"], "personal");
        assert_eq!(ok_body["role"], "device");
        assert!(ok_body["expires_at_unix"].as_u64().unwrap() > 0);

        // Reuse (photographed QR) fails cleanly with 410 Gone.
        let reuse = client
            .post(format!("{base}/w/personal/pair/exchange"))
            .json(&json!({ "code": code }))
            .send()
            .await
            .unwrap();
        assert_eq!(reuse.status(), reqwest::StatusCode::GONE);
        let reuse_body: Value = reuse.json().await.unwrap();
        assert_eq!(reuse_body["error"], "pairing_code_already_used");

        // Expired pairing code fails cleanly with 410 Gone.
        let (_exp_rec, exp_code) = pairing_store
            .issue_with_ttl_at("Expired Phone", "personal", 120, 1_000)
            .unwrap();
        let expired_exch = client
            .post(format!("{base}/w/personal/pair/exchange"))
            .json(&json!({ "code": exp_code }))
            .send()
            .await
            .unwrap();
        assert_eq!(expired_exch.status(), reqwest::StatusCode::GONE);
        let exp_body: Value = expired_exch.json().await.unwrap();
        assert_eq!(exp_body["error"], "pairing_code_expired");

        // --- S2: companion token denied admin on HTTP/MCP/ingest/WS/SSE ---
        // 1. Denied POST /shutdown (403) and POST /w/personal/sync/trigger (403).
        let shutdown_res = client
            .post(format!("{base}/shutdown"))
            .bearer_auth(&exchanged_token)
            .send()
            .await
            .unwrap();
        assert_eq!(shutdown_res.status(), reqwest::StatusCode::FORBIDDEN);

        let sync_res = client
            .post(format!("{base}/w/personal/sync/trigger"))
            .bearer_auth(&exchanged_token)
            .send()
            .await
            .unwrap();
        assert_eq!(sync_res.status(), reqwest::StatusCode::FORBIDDEN);

        // 2. Denied wrong workspace (403).
        let wrong_ws_mcp = client
            .post(format!("{base}/w/work/mcp"))
            .bearer_auth(&exchanged_token)
            .json(&json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {} }))
            .send()
            .await
            .unwrap();
        assert_eq!(wrong_ws_mcp.status(), reqwest::StatusCode::FORBIDDEN);

        // 3. Denied admin MCP tools (admin_audit, tenant_list) while hidden from tools/list.
        let list_res: Value = client
            .post(format!("{base}/w/personal/mcp"))
            .bearer_auth(&exchanged_token)
            .json(&json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let tool_names: Vec<&str> = list_res["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|t| t["name"].as_str())
            .collect();
        assert!(
            !tool_names.contains(&"purge_page"),
            "purge_page must be hidden from companion tools/list"
        );
        assert!(
            !tool_names.contains(&"admin_audit"),
            "admin_audit must be hidden from companion tools/list"
        );
        assert!(
            !tool_names.contains(&"tenant_list"),
            "tenant_list must be hidden from companion tools/list"
        );

        let admin_call: Value = client
            .post(format!("{base}/w/personal/mcp"))
            .bearer_auth(&exchanged_token)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 3,
                "method": "tools/call",
                "params": { "name": "purge_page", "arguments": { "page_id": "markdown/instances/note/x.md" } }
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(
            admin_call["error"]["data"]["code"], "admin_required",
            "expected admin_required for companion purge_page, got {admin_call}"
        );

        // Local owner bearer passes the admin gate (purge_page executes against real Indexer and returns not_found, never admin_required).
        let owner_admin_call: Value = client
            .post(format!("{base}/w/personal/mcp"))
            .bearer_auth(&owner_plain)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 30,
                "method": "tools/call",
                "params": { "name": "purge_page", "arguments": { "page_id": "markdown/instances/document/x.md" } }
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_ne!(
            owner_admin_call["error"]["data"]["code"], "admin_required",
            "local owner must pass admin gate, got {owner_admin_call}"
        );

        // 3b. Companion ALLOWED normal capture (capture_event + /ingest/upload into public `document`) and read (`list_inbox`).
        let cap_ok: Value = client
            .post(format!("{base}/w/personal/mcp"))
            .bearer_auth(&exchanged_token)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 31,
                "method": "tools/call",
                "params": {
                    "name": "capture_event",
                    "arguments": {
                        "source": "mobile",
                        "body": "Hello from paired phone",
                        "label_skill": "document"
                    }
                }
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(
            cap_ok.get("error").is_none() && cap_ok["result"]["isError"].as_bool() != Some(true),
            "companion capture_event into public skill should succeed, got {cap_ok}"
        );

        let upload_public = client
            .post(format!("{base}/w/personal/ingest/upload"))
            .bearer_auth(&exchanged_token)
            .json(&json!({
                "content_type": "text/plain",
                "content": "public companion note",
                "skill": "document",
                "title": "Phone Note"
            }))
            .send()
            .await
            .unwrap();
        let upload_public_status = upload_public.status();
        let upload_public_body = upload_public.text().await.unwrap();
        assert!(
            upload_public_status.is_success(),
            "companion ingest/upload into public `document` skill should succeed, got {upload_public_status} body={upload_public_body}"
        );

        let inbox_read: Value = client
            .post(format!("{base}/w/personal/mcp"))
            .bearer_auth(&exchanged_token)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 32,
                "method": "tools/call",
                "params": { "name": "list_inbox", "arguments": {} }
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(
            inbox_read.get("error").is_none(),
            "companion list_inbox should succeed, got {inbox_read}"
        );
        let inbox_str = inbox_read.to_string();
        assert!(
            inbox_str.contains("Hello from paired phone"),
            "companion list_inbox should see its public captured event, got {inbox_str}"
        );

        let comp_ws_readyz: Value = client
            .get(format!("{base}/w/personal/readyz"))
            .bearer_auth(&exchanged_token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(
            comp_ws_readyz,
            json!({ "ready": true }),
            "companion must only see minimal readyz, never host diagnostics/paths"
        );

        // 3c. Companion DENIED admin-only /ingest/upload (`secret_doc` create: [admin]).
        let upload_admin = client
            .post(format!("{base}/w/personal/ingest/upload"))
            .bearer_auth(&exchanged_token)
            .json(&json!({
                "content_type": "text/markdown",
                "content": "# Top Secret",
                "skill": "secret_doc",
                "title": "Admin Secret"
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(
            upload_admin.status(),
            reqwest::StatusCode::FORBIDDEN,
            "companion ingest/upload into admin-only skill must be 403"
        );

        // 3c-2. Companion DENIED server-side `source_uri` file:// fetch (P0 #3).
        let secret_file = dir.path().join("owner_secret.txt");
        std::fs::write(&secret_file, "top secret owner file").unwrap();
        let upload_uri = client
            .post(format!("{base}/w/personal/ingest/upload"))
            .bearer_auth(&exchanged_token)
            .json(&json!({
                "content_type": "text/plain",
                "source_uri": format!("file://{}", secret_file.display()),
                "skill": "document"
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(
            upload_uri.status(),
            reqwest::StatusCode::FORBIDDEN,
            "companion source_uri ingest must be rejected with 403"
        );

        // 3c-3. Companion DENIED parked upload targeting reserved `escurel:` namespace (P1 #8).
        let upload_reserved = client
            .post(format!("{base}/w/personal/ingest/upload"))
            .bearer_auth(&exchanged_token)
            .json(&json!({
                "content_type": "text/plain",
                "content": "spoofed status",
                "skill": "escurel:run-status",
                "park_in_inbox": true
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(
            upload_reserved.status(),
            reqwest::StatusCode::FORBIDDEN,
            "companion parked upload to reserved escurel: skill must be 403"
        );

        // 3d. Companion DENIED reserved system capture (`escurel:run-status`).
        let cap_sys: Value = client
            .post(format!("{base}/w/personal/mcp"))
            .bearer_auth(&exchanged_token)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 33,
                "method": "tools/call",
                "params": {
                    "name": "capture_event",
                    "arguments": {
                        "source": "mobile",
                        "kind": "system",
                        "body": "spoofed system event",
                        "label_skill": "escurel:run-status"
                    }
                }
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(
            cap_sys.get("error").is_some() || cap_sys["result"]["isError"].as_bool() == Some(true),
            "companion capture_event into reserved escurel: skill must be denied, got {cap_sys}"
        );

        // 3e. Owner creates a draft & opens a CRDT session; companion DENIED /ws attach, owner ALLOWED.
        let draft_res: Value = client
            .post(format!("{base}/w/personal/mcp"))
            .bearer_auth(&owner_plain)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 34,
                "method": "tools/call",
                "params": {
                    "name": "create_draft",
                    "arguments": {
                        "target_page_id": "markdown/instances/note/owner-draft.md",
                        "base_sha256": "",
                        "content": "---\nkind: instance\nid: owner-draft\nskill: note\ntitle: Owner Private Draft\n---\n# Private draft body\n"
                    }
                }
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let draft_payload =
            escurel_types::call_result::unwrap_call_result(draft_res["result"].clone()).unwrap();
        let draft_id = draft_payload["draft"]["draft_id"]
            .as_str()
            .unwrap_or_else(|| panic!("create_draft should return draft.draft_id, got {draft_res}"))
            .to_owned();
        // P0 #1: Single local owner CAN promote own draft (no SoD self-review regression).
        let promote_draft_res: Value = client
            .post(format!("{base}/w/personal/mcp"))
            .bearer_auth(&owner_plain)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 340,
                "method": "tools/call",
                "params": {
                    "name": "create_draft",
                    "arguments": {
                        "target_page_id": "markdown/instances/note/owner-self-promote.md",
                        "base_sha256": "",
                        "content": "---\nkind: instance\nid: owner-self-promote\nskill: note\ntitle: Self Promote\n---\n# Self promoted\n"
                    }
                }
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let self_draft_payload =
            escurel_types::call_result::unwrap_call_result(promote_draft_res["result"].clone())
                .unwrap();
        let self_draft_id = self_draft_payload["draft"]["draft_id"]
            .as_str()
            .unwrap()
            .to_owned();
        let promoted: Value = client
            .post(format!("{base}/w/personal/mcp"))
            .bearer_auth(&owner_plain)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 341,
                "method": "tools/call",
                "params": { "name": "promote_draft", "arguments": { "draft_id": self_draft_id } }
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let promoted_payload =
            escurel_types::call_result::unwrap_call_result(promoted["result"].clone()).unwrap();
        assert_eq!(
            promoted_payload["ok"], true,
            "local owner must be able to promote own draft (single-owner SoD exemption), got {promoted}"
        );
        let open_res: Value = client
            .post(format!("{base}/w/personal/mcp"))
            .bearer_auth(&owner_plain)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 35,
                "method": "tools/call",
                "params": { "name": "open_session", "arguments": { "draft_id": draft_id } }
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let open_payload =
            escurel_types::call_result::unwrap_call_result(open_res["result"].clone()).unwrap();
        let session_id = open_payload["session_id"]
            .as_str()
            .or_else(|| open_payload["session"].as_str())
            .unwrap_or_else(|| panic!("open_session should return session_id, got {open_res}"))
            .to_owned();

        // Companion tries to attach to owner's private draft over /ws -> rejected with forbidden error frame.
        let mut comp_ws_req = format!("{ws_base}/w/personal/ws")
            .into_client_request()
            .unwrap();
        comp_ws_req.headers_mut().insert(
            "Authorization",
            format!("Bearer {exchanged_token}").parse().unwrap(),
        );
        let (mut comp_ws, _) = tokio_tungstenite::connect_async(comp_ws_req)
            .await
            .expect("companion WS upgrade succeeds");
        comp_ws
            .send(WsMessage::Text(
                json!({ "type": "hello", "session": session_id }).to_string(),
            ))
            .await
            .unwrap();
        let comp_reply = tokio::time::timeout(Duration::from_secs(3), comp_ws.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let comp_frame: Value = serde_json::from_str(comp_reply.to_text().unwrap()).unwrap();
        assert_eq!(
            comp_frame["type"], "error",
            "companion must be denied owner draft attach, got {comp_frame}"
        );
        assert_eq!(comp_frame["code"], "forbidden");
        let _ = comp_ws.close(None).await;

        // Owner attaches to own draft cleanly (send `close` to observe non-error session response).
        let mut owner_ws_req = format!("{ws_base}/w/personal/ws")
            .into_client_request()
            .unwrap();
        owner_ws_req.headers_mut().insert(
            "Authorization",
            format!("Bearer {owner_plain}").parse().unwrap(),
        );
        let (mut owner_ws, _) = tokio_tungstenite::connect_async(owner_ws_req)
            .await
            .expect("owner WS upgrade succeeds");
        owner_ws
            .send(WsMessage::Text(
                json!({ "type": "hello", "session": session_id }).to_string(),
            ))
            .await
            .unwrap();
        owner_ws
            .send(WsMessage::Text(json!({ "type": "presence" }).to_string()))
            .await
            .unwrap();
        let owner_reply = tokio::time::timeout(Duration::from_secs(3), owner_ws.next())
            .await
            .unwrap()
            .unwrap()
            .unwrap();
        let owner_frame: Value = serde_json::from_str(owner_reply.to_text().unwrap()).unwrap();
        assert_ne!(
            owner_frame["type"], "error",
            "owner must attach to own draft cleanly, got {owner_frame}"
        );
        let _ = owner_ws.close(None).await;

        // 4. Denied expired companion token on HTTP /mcp, /ingest/upload, /ws, and SSE GET /mcp.
        let (_e_rec, expired_tok) = companion_store
            .issue_with_ttl_at("Old Phone", "personal", 10, 1_000)
            .unwrap();
        let exp_mcp = client
            .post(format!("{base}/w/personal/mcp"))
            .bearer_auth(&expired_tok)
            .json(&json!({ "jsonrpc": "2.0", "id": 4, "method": "initialize", "params": {} }))
            .send()
            .await
            .unwrap();
        assert_eq!(exp_mcp.status(), reqwest::StatusCode::UNAUTHORIZED);
        let exp_sse = client
            .get(format!("{base}/w/personal/mcp"))
            .bearer_auth(&expired_tok)
            .send()
            .await
            .unwrap();
        assert_eq!(exp_sse.status(), reqwest::StatusCode::UNAUTHORIZED);
        let exp_ingest = client
            .post(format!("{base}/w/personal/ingest/upload"))
            .bearer_auth(&expired_tok)
            .json(&json!({ "content_type": "text/plain", "bytes_b64": "aGVsbG8=" }))
            .send()
            .await
            .unwrap();
        assert_eq!(exp_ingest.status(), reqwest::StatusCode::UNAUTHORIZED);
        let mut exp_ws_req = format!("{ws_base}/w/personal/ws")
            .into_client_request()
            .unwrap();
        exp_ws_req.headers_mut().insert(
            "Authorization",
            format!("Bearer {expired_tok}").parse().unwrap(),
        );
        let exp_ws_err = tokio_tungstenite::connect_async(exp_ws_req)
            .await
            .unwrap_err();
        match exp_ws_err {
            tokio_tungstenite::tungstenite::Error::Http(resp) => {
                assert_eq!(resp.status().as_u16(), 401);
            }
            other => panic!("expected 401 for expired WS token, got {other:?}"),
        }

        // 5. SSE GET /w/personal/mcp filters admin-only events while delivering public events to companion.
        let mut sse_ok = client
            .get(format!("{base}/w/personal/mcp"))
            .bearer_auth(&exchanged_token)
            .send()
            .await
            .unwrap();
        assert_eq!(sse_ok.status(), reqwest::StatusCode::OK);
        // Owner captures an admin-only event (`secret_doc`, read_events: [admin]) -> companion SSE must NOT receive it.
        let owner_secret_ev: Value = client
            .post(format!("{base}/w/personal/mcp"))
            .bearer_auth(&owner_plain)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 36,
                "method": "tools/call",
                "params": {
                    "name": "capture_event",
                    "arguments": {
                        "source": "admin",
                        "body": "secret admin event",
                        "label_skill": "secret_doc"
                    }
                }
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(owner_secret_ev.get("error").is_none(), "{owner_secret_ev}");
        let no_secret_chunk =
            tokio::time::timeout(Duration::from_millis(250), sse_ok.chunk()).await;
        assert!(
            no_secret_chunk.is_err(),
            "companion SSE must NOT receive admin-only event notification, got {no_secret_chunk:?}"
        );
        // Owner captures a public event (`document`, read_events: [public]) -> companion SSE DOES receive it.
        let owner_pub_ev: Value = client
            .post(format!("{base}/w/personal/mcp"))
            .bearer_auth(&owner_plain)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 37,
                "method": "tools/call",
                "params": {
                    "name": "capture_event",
                    "arguments": {
                        "source": "desktop",
                        "body": "public desktop event",
                        "label_skill": "document"
                    }
                }
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(owner_pub_ev.get("error").is_none(), "{owner_pub_ev}");
        let pub_chunk = tokio::time::timeout(Duration::from_secs(3), sse_ok.chunk())
            .await
            .expect("companion SSE should receive public event notification")
            .unwrap()
            .expect("non-empty SSE chunk");
        let pub_text = String::from_utf8_lossy(&pub_chunk);
        assert!(
            pub_text.contains("notifications/resources/updated"),
            "expected resource update SSE event, got {pub_text}"
        );
        drop(sse_ok);

        let mut ws_ok_req = format!("{ws_base}/w/personal/ws")
            .into_client_request()
            .unwrap();
        ws_ok_req.headers_mut().insert(
            "Authorization",
            format!("Bearer {exchanged_token}").parse().unwrap(),
        );
        let (mut ws_stream, ws_resp) = tokio_tungstenite::connect_async(ws_ok_req)
            .await
            .expect("valid companion token should open WS");
        assert_eq!(ws_resp.status().as_u16(), 101);
        let _ = ws_stream.close(None).await;

        // 5b. Live-stream revocation (P0 #4): revoking the companion while WS + SSE are open
        // closes BOTH streams promptly.
        let mut live_sse = client
            .get(format!("{base}/w/personal/mcp"))
            .bearer_auth(&exchanged_token)
            .send()
            .await
            .unwrap();
        assert_eq!(live_sse.status(), reqwest::StatusCode::OK);
        let mut live_ws_req = format!("{ws_base}/w/personal/ws")
            .into_client_request()
            .unwrap();
        live_ws_req.headers_mut().insert(
            "Authorization",
            format!("Bearer {exchanged_token}").parse().unwrap(),
        );
        let (mut live_ws, _) = tokio_tungstenite::connect_async(live_ws_req).await.unwrap();
        live_ws
            .send(WsMessage::Text(
                json!({ "type": "hello", "presence_only": true }).to_string(),
            ))
            .await
            .unwrap();

        // Revoke using the exact pairing ID printed by `escurel mobile pair` (P1 #7).
        assert!(companion_store.revoke(&p_rec.id).unwrap());

        let ws_revoked = tokio::time::timeout(Duration::from_secs(2), live_ws.next())
            .await
            .expect("open WS should close or return revocation error promptly")
            .expect("WS revocation frame present")
            .unwrap();
        match ws_revoked {
            WsMessage::Text(txt) => {
                let ws_revoked_json: Value = serde_json::from_str(&txt).unwrap();
                assert_eq!(ws_revoked_json["code"], "unauthorized");
            }
            WsMessage::Close(frame) => {
                let reason = frame
                    .map(|f| f.reason.to_string())
                    .unwrap_or_default()
                    .to_ascii_lowercase();
                assert!(
                    reason.contains("revoked")
                        || reason.contains("unauthorized")
                        || reason.is_empty(),
                    "unexpected close reason: {reason:?}"
                );
            }
            other => panic!("expected unauthorized Text or Close frame, got {other:?}"),
        }

        let sse_closed = tokio::time::timeout(Duration::from_secs(2), live_sse.chunk())
            .await
            .expect("open SSE should close promptly after revocation")
            .unwrap();
        assert!(
            sse_closed.is_none(),
            "open SSE must terminate on revocation, got {sse_closed:?}"
        );

        // 6. Local owner bearer CAN shut down cleanly (200).
        let owner_shutdown = client
            .post(format!("{base}/shutdown"))
            .bearer_auth(&owner_plain)
            .send()
            .await
            .unwrap();
        assert_eq!(owner_shutdown.status(), reqwest::StatusCode::OK);
        handle.shutdown().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn phase1_key_bound_pairing_refresh_signed_receipts_and_delta_sync() {
        use base64::Engine as _;
        use escurel_embed::{Embedder, ZeroEmbedder};
        use escurel_index::{Indexer, IndexerHandle, Migrator};
        use escurel_local::{
            CompanionTokenStore, CompanionTokenVerifier, DeviceSigningKeypair, PairingCodeStore,
            SignedCaptureReceipt, create_dir_0700, current_unix_secs,
            default_companion_tokens_path, default_pairing_codes_path, fs::sha256_hex,
            verify_capture_receipt,
        };
        use escurel_storage::{FsStore, LaneStore};

        let dir = tempfile::TempDir::new().unwrap();
        let data_dir = dir.path().join("data");
        create_dir_0700(&data_dir).unwrap();
        let local_tok =
            Arc::new(LocalBearerToken::load_or_generate(None, &data_dir.join("token")).unwrap());
        let owner_plain = local_tok.expose().to_owned();

        let comp_path = default_companion_tokens_path(&data_dir);
        let companion_store = Arc::new(CompanionTokenStore::new(&comp_path));
        let verifier = Arc::new(CompanionTokenVerifier::new(&comp_path));
        let pairing_store = Arc::new(PairingCodeStore::new(default_pairing_codes_path(&data_dir)));

        let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(dir.path().join("lane")));
        let conn = duckdb::Connection::open(dir.path().join("personal.duckdb")).unwrap();
        Migrator::up(&conn).unwrap();
        let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
        let indexer = Arc::new(Indexer::new(store, embedder, conn, "personal").unwrap());
        indexer
            .update_page(
                "markdown/skills/document.md",
                "---\nkind: skill\nid: document\ndescription: Public docs.\nacl:\n  create: [public]\n  read: [public]\n  read_events: [public]\nbackend:\n  kind: document\n  accepts: [text/plain]\n---\n# document\n",
            )
            .await
            .unwrap();
        indexer
            .update_page(
                "markdown/skills/secret_doc.md",
                "---\nkind: skill\nid: secret_doc\ndescription: Admin-only docs.\nacl:\n  create: [admin]\n  read: [admin]\n  read_events: [admin]\nbackend:\n  kind: document\n  accepts: [text/markdown]\n---\n# secret_doc\n",
            )
            .await
            .unwrap();

        let mut personal_cfg = test_server_config("personal");
        personal_cfg.indexer = Some(IndexerHandle::fixed(Arc::clone(&indexer)));
        personal_cfg.write_acl = crate::WriteAclMode::Enforce;
        personal_cfg.event_acl = crate::EventAclMode::Off;

        let mut workspaces = BTreeMap::new();
        workspaces.insert("personal".to_owned(), personal_cfg);
        workspaces.insert("work".to_owned(), test_server_config("work"));

        let handle = serve_local(
            LocalServeConfig {
                listen: "127.0.0.1:0".to_owned(),
                prebound_listener: None,
                version: "test".to_owned(),
                default_workspace: "personal".to_owned(),
                workspaces,
                watch_configs: Vec::new(),
                peer_sync_configs: Vec::new(),
                local_token: Some(local_tok),
                companion_tokens: Some(verifier),
                companion_token_store: Some(Arc::clone(&companion_store)),
                pairing_codes: Some(Arc::clone(&pairing_store)),
                allow_legacy_non_pop_exchange: false,
                recovery_notices: BTreeMap::new(),
                reembed_outcomes: BTreeMap::new(),
                fts_refresh: None,
                shutdown_drain: Duration::from_secs(2),
                mcp_max_body_bytes: 1024 * 1024,
                ingest_max_body_bytes: 4 * 1024 * 1024,
                metrics_listen: None,
                demo_dir: None,
            },
            None,
            false,
        )
        .await
        .unwrap();

        let base = format!("http://{}", handle.local_addr);
        let client = reqwest::Client::new();
        let now = current_unix_secs();

        // Pair Phone A (ES256 key-bound) with 6-state claim -> status -> exchange flow.
        let (rec_a, code_a) = pairing_store.issue("Phone A", "personal").unwrap();
        let phone_a = DeviceSigningKeypair::generate();

        // Wrong-workspace claim must fail with 403 without leaking state/metadata.
        assert_eq!(
            client
                .post(format!("{base}/w/work/pair/claim"))
                .json(&json!({ "code": code_a }))
                .send()
                .await
                .unwrap()
                .status(),
            reqwest::StatusCode::FORBIDDEN
        );

        let claim_resp = client
            .post(format!("{base}/w/personal/pair/claim"))
            .json(&json!({ "code": code_a }))
            .send()
            .await
            .unwrap();
        assert_eq!(claim_resp.status(), reqwest::StatusCode::OK);
        let claim_body: Value = claim_resp.json().await.unwrap();
        assert_eq!(claim_body["state"], "scanned");
        assert!(
            claim_body.get("id").is_none(),
            "unauth claim must not expose id"
        );
        assert!(
            claim_body.get("label").is_none(),
            "unauth claim must not expose label"
        );

        // Non-PoP exchange must be rejected with 400 pop_required by default (no 90-day downgrade).
        let legacy_resp = client
            .post(format!("{base}/w/personal/pair/exchange"))
            .json(&json!({ "code": code_a }))
            .send()
            .await
            .unwrap();
        assert_eq!(legacy_resp.status(), reqwest::StatusCode::BAD_REQUEST);
        let legacy_body: Value = legacy_resp.json().await.unwrap();
        assert_eq!(legacy_body["error"], "pop_required");

        // Partial PoP fields without device_pubkey_b64 must fail 400 (never silently mint 90-day bearer).
        assert_eq!(
            client
                .post(format!("{base}/w/personal/pair/exchange"))
                .json(&json!({
                    "code": code_a,
                    "pop_signature_b64": "bad",
                }))
                .send()
                .await
                .unwrap()
                .status(),
            reqwest::StatusCode::BAD_REQUEST
        );

        // Admin-only status endpoint; companion/unauth rejected.
        assert_eq!(
            client
                .get(format!("{base}/w/personal/pair/status/{}", rec_a.id))
                .send()
                .await
                .unwrap()
                .status(),
            reqwest::StatusCode::UNAUTHORIZED
        );
        let st_body: Value = client
            .get(format!("{base}/w/personal/pair/status/{}", rec_a.id))
            .bearer_auth(&owner_plain)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(st_body["state"], "scanned");

        let sig_a = phone_a.sign_exchange_proof(&sha256_hex(&code_a), "personal", now, "ex-a1");
        let ex_a: Value = client
            .post(format!("{base}/w/personal/pair/exchange"))
            .json(&json!({
                "code": code_a,
                "label": "Phone A",
                "device_pubkey_b64": phone_a.public_key_b64(),
                "pop_timestamp_unix": now,
                "pop_nonce": "ex-a1",
                "pop_signature_b64": sig_a,
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(ex_a["refresh_supported"], true);
        let owner_signing_pubkey = ex_a["owner_signing_pubkey_b64"]
            .as_str()
            .unwrap()
            .to_owned();
        let hpke_pubkey = ex_a["hpke_public_key_b64"].as_str().unwrap();
        assert!(!hpke_pubkey.is_empty());
        assert!(!ex_a["hpke_thumbprint"].as_str().unwrap().is_empty());
        let tok_a = ex_a["token"].as_str().unwrap().to_owned();
        let id_a = ex_a["id"].as_str().unwrap().to_owned();

        // Pair Phone B (key-bound).
        let (_rec_b, code_b) = pairing_store.issue("Phone B", "personal").unwrap();
        let phone_b = DeviceSigningKeypair::generate();
        let sig_b = phone_b.sign_exchange_proof(&sha256_hex(&code_b), "personal", now, "ex-b1");
        let ex_b: Value = client
            .post(format!("{base}/w/personal/pair/exchange"))
            .json(&json!({
                "code": code_b,
                "label": "Phone B",
                "device_pubkey_b64": phone_b.public_key_b64(),
                "pop_timestamp_unix": now,
                "pop_nonce": "ex-b1",
                "pop_signature_b64": sig_b,
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let id_b = ex_b["id"].as_str().unwrap().to_owned();

        // Revoke Phone A -> Phone A refresh rejected (401), Phone B refresh succeeds (200)!
        assert!(companion_store.revoke(&id_a).unwrap());
        let rf_a = phone_a.sign_refresh_proof(&id_a, "personal", now, "rf-a1");
        assert_eq!(
            client
                .post(format!("{base}/w/personal/pair/refresh"))
                .json(&json!({
                    "device_id": id_a,
                    "timestamp_unix": now,
                    "nonce": "rf-a1",
                    "signature_b64": rf_a,
                }))
                .send()
                .await
                .unwrap()
                .status(),
            reqwest::StatusCode::UNAUTHORIZED
        );

        let rf_b = phone_b.sign_refresh_proof(&id_b, "personal", now, "rf-b1");
        let rf_b_resp = client
            .post(format!("{base}/w/personal/pair/refresh"))
            .json(&json!({
                "device_id": id_b,
                "timestamp_unix": now,
                "nonce": "rf-b1",
                "signature_b64": rf_b,
            }))
            .send()
            .await
            .unwrap();
        assert_eq!(rf_b_resp.status(), reqwest::StatusCode::OK);
        let rf_b_json: Value = rf_b_resp.json().await.unwrap();
        assert_eq!(rf_b_json["refresh_supported"], true);
        let tok_b = rf_b_json["token"].as_str().unwrap().to_owned();

        // Revoked Phone A token cannot access /sync/delta.
        assert_eq!(
            client
                .get(format!("{base}/w/personal/sync/delta"))
                .bearer_auth(&tok_a)
                .send()
                .await
                .unwrap()
                .status(),
            reqwest::StatusCode::UNAUTHORIZED
        );

        // Sync empty workspace FIRST -> verify returned cursor delivers subsequent arrivals!
        let empty_delta: Value = client
            .get(format!("{base}/w/personal/sync/delta?limit=10"))
            .bearer_auth(&tok_b)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(empty_delta["events"].as_array().unwrap().len(), 0);
        let empty_cursor = empty_delta["next_cursor"].as_str().unwrap().to_owned();
        assert!(
            empty_cursor.ends_with(":0"),
            "empty seq cursor should end with :0: {empty_cursor}"
        );

        // Phone B uploads 3 captures -> each returns a cryptographically verified signed receipt!
        let mut expected_sha = String::new();
        for i in 1..=3 {
            let raw = format!("hello offline capture {i}");
            let b64 = base64::engine::general_purpose::STANDARD.encode(raw.as_bytes());
            expected_sha = sha256_hex(&raw);
            let evt_id = format!("evt-p1-{i}");
            let resp = client
                .post(format!("{base}/w/personal/ingest/upload"))
                .bearer_auth(&tok_b)
                .json(&json!({
                    "event_id": evt_id,
                    "content_type": "text/plain",
                    "filename": format!("note-{i}.txt"),
                    "bytes_b64": b64,
                }))
                .send()
                .await
                .unwrap();
            assert!(
                resp.status().is_success(),
                "upload {i} failed: {}",
                resp.status()
            );
            let body: Value = resp.json().await.unwrap();
            let receipt: SignedCaptureReceipt =
                serde_json::from_value(body["receipt"].clone()).expect("signed receipt present");
            verify_capture_receipt(
                &receipt,
                &owner_signing_pubkey,
                &evt_id,
                "personal",
                &expected_sha,
            )
            .expect("signed owner receipt must verify");
        }
        let _ = expected_sha;

        // Poll with the empty-workspace cursor -> MUST deliver all 3 newly arrived captures!
        let after_empty: Value = client
            .get(format!(
                "{base}/w/personal/sync/delta?since_cursor={empty_cursor}&limit=10"
            ))
            .bearer_auth(&tok_b)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(
            after_empty["events"].as_array().unwrap().len(),
            3,
            "empty-workspace cursor must deliver newly arrived events instead of skipping forever"
        );

        // MCP capture_event also returns a cryptographically verified signed owner receipt.
        let mcp_cap: Value = client
            .post(format!("{base}/w/personal/mcp"))
            .bearer_auth(&tok_b)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 42,
                "method": "tools/call",
                "params": {
                    "name": "capture_event",
                    "arguments": {
                        "event_id": "evt-p1-mcp-txt",
                        "source": "mobile",
                        "mime": "text/plain",
                        "title": "Quick note",
                        "body": "mcp text receipt body",
                        "label_skill": "document"
                    }
                }
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let mcp_rcpt: SignedCaptureReceipt =
            serde_json::from_value(mcp_cap["result"]["receipt"].clone())
                .expect("MCP capture_event must return signed receipt");
        verify_capture_receipt(
            &mcp_rcpt,
            &owner_signing_pubkey,
            "evt-p1-mcp-txt",
            "personal",
            &sha256_hex("mcp text receipt body"),
        )
        .expect("MCP signed receipt must verify");

        // Conflicting duplicate event_id on MCP capture_event MUST fail with event_id_conflict
        // and NO forged receipt!
        let mcp_conflict: Value = client
            .post(format!("{base}/w/personal/mcp"))
            .bearer_auth(&tok_b)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 44,
                "method": "tools/call",
                "params": {
                    "name": "capture_event",
                    "arguments": {
                        "event_id": "evt-p1-mcp-txt",
                        "source": "mobile",
                        "mime": "text/plain",
                        "title": "Tampered",
                        "body": "DIFFERENT BODY MUST NOT BE RECEIPTED",
                        "label_skill": "document"
                    }
                }
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(mcp_conflict["error"]["data"]["code"], "event_id_conflict");
        assert!(mcp_conflict["result"].get("receipt").is_none());

        // Error MCP capture_event (isError: true, reserved namespace) must NOT receive a receipt.
        let mcp_err: Value = client
            .post(format!("{base}/w/personal/mcp"))
            .bearer_auth(&tok_b)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 43,
                "method": "tools/call",
                "params": {
                    "name": "capture_event",
                    "arguments": {
                        "source": "mobile",
                        "mime": "text/plain",
                        "body": "should fail",
                        "label_skill": "escurel:reserved"
                    }
                }
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert!(
            mcp_err.get("error").is_some() || mcp_err["result"]["isError"] == true,
            "reserved-namespace MCP capture_event must fail: {mcp_err}"
        );
        assert!(
            mcp_err["result"].get("receipt").is_none(),
            "error MCP capture_event must never attach a signed receipt"
        );

        // Owner captures an admin-only event that Phone B must NOT see in delta sync.
        indexer
            .capture_event(escurel_index::NewEvent {
                event_id: Some("evt-p1-secret".to_owned()),
                at: None,
                source: "email".to_owned(),
                mime: "text/plain".to_owned(),
                label_skill: "secret_doc".to_owned(),
                instance_page_id: None,
                title: "Private owner secret".to_owned(),
                body: "classified".to_owned(),
                provenance: Some(json!({ "captured_by": "owner" })),
                kind: escurel_index::EventKind::User,
                root_event_id: None,
                run_id: None,
            })
            .await
            .unwrap();

        // Delta sync: page 1 (limit=2), wrong workspace denied (403), invalid cursor returns 410!
        assert_eq!(
            client
                .get(format!("{base}/w/work/sync/delta"))
                .bearer_auth(&tok_b)
                .send()
                .await
                .unwrap()
                .status(),
            reqwest::StatusCode::FORBIDDEN
        );
        let d1_resp = client
            .get(format!("{base}/w/personal/sync/delta?limit=2"))
            .bearer_auth(&tok_b)
            .send()
            .await
            .unwrap();
        assert_eq!(d1_resp.status(), reqwest::StatusCode::OK);
        let d1: Value = d1_resp.json().await.unwrap();
        assert_eq!(d1["workspace"], "personal");
        let items1 = d1["events"].as_array().unwrap();
        assert_eq!(items1.len(), 2);
        assert!(items1.iter().all(|e| e["event_id"] != "evt-p1-secret"));
        let next_cursor = d1["next_cursor"].as_str().unwrap().to_owned();

        let d2: Value = client
            .get(format!(
                "{base}/w/personal/sync/delta?since_cursor={next_cursor}&limit=10"
            ))
            .bearer_auth(&tok_b)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let items2 = d2["events"].as_array().unwrap();
        assert!(
            items2.iter().all(|e| e["event_id"] != "evt-p1-secret"),
            "companion delta sync must filter admin-only events"
        );
        assert!(items2.iter().any(|e| e["event_id"] == "evt-p1-3"));

        // Newly captured events with:
        // (a) lexicographically EARLIER event_id ("0000-new") + backdated timestamp,
        // (b) interleaved upload with `at: None` ("0001-upload-no-at"),
        // (c) same-second burst where later event has smaller id ("0002-burst-b" then "0002-burst-a")
        // MUST all be delivered after d2_cursor in durable monotonic `events.seq` order!
        let d2_cursor = d2["next_cursor"].as_str().unwrap().to_owned();
        indexer
            .capture_event(escurel_index::NewEvent {
                event_id: Some("0000-new".to_owned()),
                at: Some("2020-01-01T00:00:00Z".to_owned()),
                source: "mobile".to_owned(),
                mime: "text/plain".to_owned(),
                label_skill: "document".to_owned(),
                instance_page_id: None,
                title: "Backdated test".to_owned(),
                body: "backdated timestamp earlier id".to_owned(),
                provenance: None,
                kind: escurel_index::EventKind::User,
                root_event_id: None,
                run_id: None,
            })
            .await
            .unwrap();
        indexer
            .capture_event(escurel_index::NewEvent {
                event_id: Some("0001-upload-no-at".to_owned()),
                at: None,
                source: "mobile".to_owned(),
                mime: "image/png".to_owned(),
                label_skill: "document".to_owned(),
                instance_page_id: None,
                title: "Upload without at".to_owned(),
                body: "interleaved upload".to_owned(),
                provenance: None,
                kind: escurel_index::EventKind::User,
                root_event_id: None,
                run_id: None,
            })
            .await
            .unwrap();
        indexer
            .capture_event(escurel_index::NewEvent {
                event_id: Some("0002-burst-b".to_owned()),
                at: Some("2026-12-27T10:00:00Z".to_owned()),
                source: "mobile".to_owned(),
                mime: "text/plain".to_owned(),
                label_skill: "document".to_owned(),
                instance_page_id: None,
                title: "Burst B".to_owned(),
                body: "first in same second".to_owned(),
                provenance: None,
                kind: escurel_index::EventKind::User,
                root_event_id: None,
                run_id: None,
            })
            .await
            .unwrap();
        let d3_mid: Value = client
            .get(format!(
                "{base}/w/personal/sync/delta?since_cursor={d2_cursor}&limit=10"
            ))
            .bearer_auth(&tok_b)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let d3_mid_ids: Vec<&str> = d3_mid["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|e| e["event_id"].as_str())
            .collect();
        assert_eq!(
            d3_mid_ids,
            vec!["0000-new", "0001-upload-no-at", "0002-burst-b"],
            "backdated, at:None upload, and burst-b must all be returned in seq order"
        );
        let d3_mid_cursor = d3_mid["next_cursor"].as_str().unwrap().to_owned();
        indexer
            .capture_event(escurel_index::NewEvent {
                event_id: Some("0002-burst-a".to_owned()),
                at: Some("2026-12-27T10:00:00Z".to_owned()),
                source: "mobile".to_owned(),
                mime: "text/plain".to_owned(),
                label_skill: "document".to_owned(),
                instance_page_id: None,
                title: "Burst A".to_owned(),
                body: "second in same second smaller id".to_owned(),
                provenance: None,
                kind: escurel_index::EventKind::User,
                root_event_id: None,
                run_id: None,
            })
            .await
            .unwrap();
        let d3: Value = client
            .get(format!(
                "{base}/w/personal/sync/delta?since_cursor={d3_mid_cursor}&limit=10"
            ))
            .bearer_auth(&tok_b)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let d3_ids: Vec<&str> = d3["events"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|e| e["event_id"].as_str())
            .collect();
        assert_eq!(
            d3_ids,
            vec!["0002-burst-a"],
            "same-second capture with smaller event_id must not be skipped"
        );

        // An all-ACL-filtered batch at higher seq MUST advance next_cursor (never stall!).
        let d3_cursor = d3["next_cursor"].as_str().unwrap().to_owned();
        indexer
            .capture_event(escurel_index::NewEvent {
                event_id: Some("evt-p1-secret-2".to_owned()),
                at: None,
                source: "email".to_owned(),
                mime: "text/plain".to_owned(),
                label_skill: "secret_doc".to_owned(),
                instance_page_id: None,
                title: "Hidden after cursor".to_owned(),
                body: "classified 2".to_owned(),
                provenance: Some(json!({ "captured_by": "owner" })),
                kind: escurel_index::EventKind::User,
                root_event_id: None,
                run_id: None,
            })
            .await
            .unwrap();
        let d_filtered: Value = client
            .get(format!(
                "{base}/w/personal/sync/delta?since_cursor={d3_cursor}&limit=10"
            ))
            .bearer_auth(&tok_b)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(d_filtered["events"].as_array().unwrap().len(), 0);
        let d_filtered_cursor = d_filtered["next_cursor"].as_str().unwrap().to_owned();
        assert_ne!(
            d_filtered_cursor, d3_cursor,
            "all-filtered batch must advance cursor past hidden rows"
        );

        // Dismissing a visible event propagates its ID in removed_event_ids, while
        // dismissing an admin-only event MUST NOT leak its ID to a companion.
        indexer.dismiss_event("0002-burst-a").await.unwrap();
        indexer.dismiss_event("evt-p1-secret").await.unwrap();
        let d_after_dismiss: Value = client
            .get(format!(
                "{base}/w/personal/sync/delta?since_cursor={d_filtered_cursor}&limit=10"
            ))
            .bearer_auth(&tok_b)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let removed: Vec<&str> = d_after_dismiss["removed_event_ids"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert!(
            removed.contains(&"0002-burst-a"),
            "dismissed visible event must appear in removed_event_ids: {removed:?}"
        );
        assert!(
            !removed.contains(&"evt-p1-secret"),
            "dismissed admin-only event ID must NOT leak in removed_event_ids: {removed:?}"
        );

        // Live skill ACL edit (read_events: [public] -> [admin]) changes acl_epoch and
        // immediately returns 410 cursor_expired for the old cursor!
        indexer
            .update_page(
                "markdown/skills/document.md",
                "---\nkind: skill\nid: document\ndescription: Public docs.\nacl:\n  create: [public]\n  read: [public]\n  read_events: [admin]\nbackend:\n  kind: document\n  accepts: [text/plain]\n---\n# document\n",
            )
            .await
            .unwrap();
        let acl_changed_resp = client
            .get(format!(
                "{base}/w/personal/sync/delta?since_cursor={d2_cursor}&limit=10"
            ))
            .bearer_auth(&tok_b)
            .send()
            .await
            .unwrap();
        assert_eq!(
            acl_changed_resp.status(),
            reqwest::StatusCode::GONE,
            "skill ACL change must immediately invalidate prior cursor"
        );

        // Stale / wrong-epoch cursor returns deterministic 410 CursorExpired.
        let expired_cursor = client
            .get(format!(
                "{base}/w/personal/sync/delta?since_cursor=v1:999:evt-gone"
            ))
            .bearer_auth(&tok_b)
            .send()
            .await
            .unwrap();
        assert_eq!(expired_cursor.status(), reqwest::StatusCode::GONE);
        let exp_body: Value = expired_cursor.json().await.unwrap();
        assert_eq!(exp_body["error"], "cursor_expired");

        handle.shutdown().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn phase6_three_owner_server_federation_and_dataset_export() {
        use escurel_embed::{Embedder, ZeroEmbedder};
        use escurel_index::dataset_publisher::{
            ExportFreshness, WriteReceiptRef, check_export_ryow, publish_audience_dataset,
            reopen_readonly,
        };
        use escurel_index::{Indexer, IndexerHandle, Migrator};
        use escurel_local::{
            CompanionTokenStore, CompanionTokenVerifier, create_dir_0700,
            default_companion_tokens_path,
        };
        use escurel_storage::{FsStore, LaneStore};

        async fn boot_owner(
            root: &std::path::Path,
            name: &str,
            public_title: &str,
            secret_title: &str,
        ) -> (
            ServerHandle,
            Arc<Indexer>,
            std::path::PathBuf,
            Arc<CompanionTokenStore>,
            String,
        ) {
            let dir = root.join(name);
            let data_dir = dir.join("data");
            create_dir_0700(&data_dir).unwrap();
            let local_tok = Arc::new(
                LocalBearerToken::load_or_generate(None, &data_dir.join("token")).unwrap(),
            );
            let comp_path = default_companion_tokens_path(&data_dir);
            let comp_store = Arc::new(CompanionTokenStore::new(&comp_path));
            let verifier = Arc::new(CompanionTokenVerifier::new(&comp_path));
            let (_rec, comp_plain) = comp_store
                .issue_with_ttl("federation", "personal", 3600)
                .unwrap();

            let kb_path = dir.join("kb.duckdb");
            let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(dir.join("lane")));
            let conn = duckdb::Connection::open(&kb_path).unwrap();
            Migrator::up(&conn).unwrap();
            let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
            let indexer = Arc::new(Indexer::new(store, embedder, conn, "personal").unwrap());
            indexer
                .update_page(
                    "markdown/skills/note.md",
                    "---\nkind: skill\nid: note\ndescription: Public notes\nacl:\n  read: [public]\n  read_events: [public]\n  create: [public]\nbackend:\n  kind: document\n  accepts: [text/plain]\n---\n# note\n",
                )
                .await
                .unwrap();
            indexer
                .update_page(
                    "markdown/skills/vault.md",
                    "---\nkind: skill\nid: vault\ndescription: Admin vault\nacl:\n  read: [admin]\n  read_events: [admin]\n  create: [admin]\nbackend:\n  kind: document\n  accepts: [text/plain]\n---\n# vault\n",
                )
                .await
                .unwrap();
            indexer
                .update_page(
                    "markdown/instances/note/item.md",
                    &format!(
                        "---\nkind: instance\nskill: note\nid: item\ntitle: {public_title}\n---\nShared federation keyword quarterly.\n"
                    ),
                )
                .await
                .unwrap();
            indexer
                .update_page(
                    "markdown/instances/vault/secret.md",
                    &format!(
                        "---\nkind: instance\nskill: vault\nid: secret\ntitle: {secret_title}\n---\nConfidential quarterly numbers.\n"
                    ),
                )
                .await
                .unwrap();
            indexer.refresh_fts_if_stale().await.unwrap();

            let mut cfg = test_server_config("personal");
            cfg.indexer = Some(IndexerHandle::fixed(Arc::clone(&indexer)));
            cfg.write_acl = crate::WriteAclMode::Enforce;
            cfg.event_acl = crate::EventAclMode::Enforce;
            let mut workspaces = BTreeMap::new();
            workspaces.insert("personal".to_owned(), cfg);

            let handle = serve_local(
                LocalServeConfig {
                    listen: "127.0.0.1:0".to_owned(),
                    prebound_listener: None,
                    version: "test".to_owned(),
                    default_workspace: "personal".to_owned(),
                    workspaces,
                    watch_configs: Vec::new(),
                    peer_sync_configs: Vec::new(),
                    local_token: Some(local_tok),
                    companion_tokens: Some(verifier),
                    companion_token_store: Some(Arc::clone(&comp_store)),
                    pairing_codes: None,
                    allow_legacy_non_pop_exchange: false,
                    recovery_notices: BTreeMap::new(),
                    reembed_outcomes: BTreeMap::new(),
                    fts_refresh: None,
                    shutdown_drain: Duration::from_secs(2),
                    mcp_max_body_bytes: 1024 * 1024,
                    ingest_max_body_bytes: 4 * 1024 * 1024,
                    metrics_listen: None,
                    demo_dir: None,
                },
                None,
                false,
            )
            .await
            .unwrap();
            (handle, indexer, kb_path, comp_store, comp_plain)
        }

        let tmp = tempfile::TempDir::new().unwrap();
        let (h_a, idx_a, kb_a, _store_a, tok_a) =
            boot_owner(tmp.path(), "owner-a", "OwnerA Quarterly", "SecretA").await;
        let (h_b, _idx_b, _kb_b, _store_b, tok_b) =
            boot_owner(tmp.path(), "owner-b", "OwnerB Quarterly", "SecretB").await;
        let (h_c, _idx_c, _kb_c, store_c, tok_c) =
            boot_owner(tmp.path(), "owner-c", "OwnerC Quarterly", "SecretC").await;

        // Revoke Owner C's companion token mid-flight.
        let list_c = store_c.list().unwrap();
        assert!(store_c.revoke(&list_c[0].id).unwrap());

        let client = reqwest::Client::new();
        let search_body = json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": "search", "arguments": { "q": "quarterly", "k": 10 } }
        });

        // Owner A & B return real ACL-filtered hits (`frontmatter_excerpt.title`), ZERO secrets.
        for (h, tok, pub_title, sec_title) in [
            (&h_a, &tok_a, "OwnerA Quarterly", "SecretA"),
            (&h_b, &tok_b, "OwnerB Quarterly", "SecretB"),
        ] {
            let resp: Value = client
                .post(format!("http://{}/w/personal/mcp", h.local_addr))
                .bearer_auth(tok)
                .json(&search_body)
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            let body_str = resp.to_string();
            assert!(
                body_str.contains(pub_title) && body_str.contains("frontmatter_excerpt"),
                "owner search must return public hit with frontmatter_excerpt: {body_str}"
            );
            assert!(
                !body_str.contains(sec_title),
                "owner ACL must strip admin-only hits BEFORE returning: {body_str}"
            );
        }

        // Revoked Owner C returns HTTP 401.
        let c_status = client
            .post(format!("http://{}/w/personal/mcp", h_c.local_addr))
            .bearer_auth(&tok_c)
            .json(&search_body)
            .send()
            .await
            .unwrap()
            .status();
        assert_eq!(c_status, reqwest::StatusCode::UNAUTHORIZED);

        // Publish an audience-scoped read-only analytical .duckdb dataset from Owner A
        // using its authoritative live watermark (`source_version: 0`).
        let out_db = tmp.path().join("owner_a_public_analytics.duckdb");
        let spec = escurel_index::dataset_publisher::DatasetSpec {
            dataset_id: "owner_a_q4".to_owned(),
            workspace: "personal".to_owned(),
            owner_node: "owner-a".to_owned(),
            audience_subject: "oidc:analyst@example.com".to_owned(),
            audience_groups: vec!["public".to_owned()],
            source_version: 0,
            acl_epoch: 0,
            include_skills: vec!["note".to_owned(), "vault".to_owned()],
            include_events: true,
            max_rows_per_skill: 50,
            max_events: 50,
        };
        let report = publish_audience_dataset(&idx_a, &kb_a, &out_db, &spec)
            .await
            .unwrap();
        assert_eq!(report.instance_count, 1);
        let ro = reopen_readonly(&out_db).unwrap();
        let leaked: i64 = ro
            .query_row(
                "SELECT count(*) FROM curated_instances WHERE title LIKE '%Secret%'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(leaked, 0, "dataset export must contain ZERO secret rows");
        drop(ro);

        // Capture a REAL event through Owner A's HTTP MCP endpoint and verify the real
        // server-issued SignedCaptureReceipt carries a monotonic revision > report.source_version!
        let cap_resp: Value = client
            .post(format!("http://{}/w/personal/mcp", h_a.local_addr))
            .bearer_auth(&tok_a)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 2,
                "method": "tools/call",
                "params": {
                    "name": "capture_event",
                    "arguments": {
                        "event_id": "evt-ryow-real-1",
                        "label_skill": "note",
                        "source": "mobile",
                        "title": "RYOW test",
                        "body": "Must lag prior export"
                    }
                }
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        let issued_rev = cap_resp["result"]["receipt"]["revision"]
            .as_u64()
            .expect("real capture_event receipt must carry monotonic revision");
        assert!(
            issued_rev > report.source_version,
            "real receipt revision {issued_rev} must exceed prior export version {}",
            report.source_version
        );
        let receipt = WriteReceiptRef {
            workspace: "personal".to_owned(),
            owner_node: "owner-a".to_owned(),
            op: "capture_event".to_owned(),
            revision: issued_rev,
        };
        // Recompute watermark-scoped acl_epoch AFTER capture — MUST return Lagged (NOT StaleAcl)!
        let live_epoch_after_cap = escurel_index::dataset_publisher::compute_dataset_acl_epoch_at(
            &idx_a,
            "oidc:analyst@example.com",
            &["public".to_owned()],
            report.source_version,
        )
        .await
        .unwrap();
        assert_eq!(live_epoch_after_cap, report.acl_epoch);
        assert_eq!(
            check_export_ryow(&report, live_epoch_after_cap, &receipt),
            ExportFreshness::Lagged {
                required_version: issued_rev,
                exported_version: report.source_version,
            }
        );
        // Re-exporting after the real capture MUST catch up to UpToDate!
        let report_after = publish_audience_dataset(&idx_a, &kb_a, &out_db, &spec)
            .await
            .unwrap();
        let live_epoch_after_reexport =
            escurel_index::dataset_publisher::compute_dataset_acl_epoch_at(
                &idx_a,
                "oidc:analyst@example.com",
                &["public".to_owned()],
                report_after.source_version,
            )
            .await
            .unwrap();
        assert_eq!(
            check_export_ryow(&report_after, live_epoch_after_reexport, &receipt),
            ExportFreshness::UpToDate
        );

        h_a.shutdown().await;
        h_b.shutdown().await;
        h_c.shutdown().await;
    }

    #[tokio::test]
    async fn gateway_relay_team_ops_two_person_review_and_non_loopback_denied() {
        use escurel_embed::{Embedder, ZeroEmbedder};
        use escurel_index::{Indexer, IndexerHandle, Migrator};
        use escurel_local::create_dir_0700;
        use escurel_storage::{FsStore, LaneStore};
        use tower::ServiceExt as _;

        let dir = tempfile::TempDir::new().unwrap();
        let data_dir = dir.path().join("data");
        create_dir_0700(&data_dir).unwrap();
        let local_tok =
            Arc::new(LocalBearerToken::load_or_generate(None, &data_dir.join("token")).unwrap());
        let owner_plain = local_tok.expose().to_owned();

        let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(dir.path().join("lane")));
        let conn = duckdb::Connection::open(dir.path().join("team-ops.duckdb")).unwrap();
        Migrator::up(&conn).unwrap();
        let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
        let indexer = Arc::new(Indexer::new(store, embedder, conn, "team-ops").unwrap());
        indexer
            .update_page(
                "markdown/skills/runbook.md",
                "---\nkind: skill\nid: runbook\ndescription: Team runbooks requiring two-person review.\nautonomy: review\nacl:\n  create: [public]\n  read: [public]\n  write: [public]\n  read_events: [public]\n---\n# runbook\n",
            )
            .await
            .unwrap();

        let mut team_cfg = test_server_config("team-ops");
        team_cfg.indexer = Some(IndexerHandle::fixed(Arc::clone(&indexer)));
        team_cfg.write_acl = crate::WriteAclMode::Enforce;
        team_cfg.event_acl = crate::EventAclMode::Off;

        let mut workspaces = BTreeMap::new();
        workspaces.insert("team-ops".to_owned(), team_cfg);

        // 1. Direct Axum router test proving non-loopback AND missing ConnectInfo fail closed (403).
        let router = Router::new()
            .route("/w/team-ops/mcp", post(|| async { StatusCode::OK }))
            .layer(axum::middleware::from_fn(
                reject_non_loopback_gateway_headers,
            ));

        let make_req = |ci: Option<SocketAddr>| {
            let b = axum::http::Request::builder()
                .method("POST")
                .uri("/w/team-ops/mcp")
                .header("authorization", format!("Bearer {owner_plain}"))
                .header("content-type", "application/json")
                .header("x-escurel-gateway-subject", "alice@acme.test")
                .header("x-escurel-gateway-tenant", "t_acme");
            let mut req = b
                .body(axum::body::Body::from(
                    r#"{"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}"#,
                ))
                .unwrap();
            if let Some(addr) = ci {
                req.extensions_mut().insert(ConnectInfo(addr));
            }
            req
        };
        assert_eq!(
            router
                .clone()
                .oneshot(make_req(None))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            router
                .clone()
                .oneshot(make_req(Some("203.0.113.7:4321".parse().unwrap())))
                .await
                .unwrap()
                .status(),
            StatusCode::FORBIDDEN
        );
        assert_eq!(
            router
                .oneshot(make_req(Some("[::ffff:127.0.0.1]:4321".parse().unwrap())))
                .await
                .unwrap()
                .status(),
            StatusCode::OK
        );

        // 2. Real HTTP two-user two-person approval (`alice` draft -> `alice` self_review refusal -> `bob` promotes).
        let handle = serve_local(
            LocalServeConfig {
                listen: "127.0.0.1:0".to_owned(),
                prebound_listener: None,
                version: "test".to_owned(),
                default_workspace: "team-ops".to_owned(),
                workspaces,
                watch_configs: Vec::new(),
                peer_sync_configs: Vec::new(),
                local_token: Some(local_tok),
                companion_tokens: None,
                companion_token_store: None,
                pairing_codes: None,
                allow_legacy_non_pop_exchange: false,
                recovery_notices: BTreeMap::new(),
                reembed_outcomes: BTreeMap::new(),
                fts_refresh: None,
                shutdown_drain: Duration::from_secs(2),
                mcp_max_body_bytes: 1024 * 1024,
                ingest_max_body_bytes: 4 * 1024 * 1024,
                metrics_listen: None,
                demo_dir: None,
            },
            None,
            false,
        )
        .await
        .unwrap();
        let client = reqwest::Client::builder().no_proxy().build().unwrap();
        let mcp_url = format!("http://{}/w/team-ops/mcp", handle.local_addr);
        let call = |sub: &str, name: &str, args: Value| {
            let c = client.clone();
            let u = mcp_url.clone();
            let tok = owner_plain.clone();
            let sub_s = sub.to_owned();
            let name_s = name.to_owned();
            async move {
                let r = c
                    .post(&u)
                    .bearer_auth(&tok)
                    .header("x-escurel-gateway-subject", &sub_s)
                    .header("x-escurel-gateway-tenant", "t_acme")
                    .json(&json!({
                        "jsonrpc": "2.0",
                        "id": 1,
                        "method": "tools/call",
                        "params": { "name": name_s, "arguments": args }
                    }))
                    .send()
                    .await
                    .unwrap();
                assert!(r.status().is_success(), "HTTP {}", r.status());
                r.json::<Value>().await.unwrap()
            }
        };

        let create_resp = call(
            "alice@acme.test",
            "update_page",
            json!({
                "page_id": "markdown/instances/runbook/deploy-steps.md",
                "content": "---\nkind: instance\nskill: runbook\nid: deploy-steps\n---\n# Deploy Steps\n1. Check healthz.\n"
            }),
        )
        .await;
        let create_payload =
            escurel_types::call_result::unwrap_call_result(create_resp["result"].clone()).unwrap();
        let draft_id = create_payload["draft_id"]
            .as_str()
            .or_else(|| create_payload["draft"]["draft_id"].as_str())
            .unwrap_or_else(|| {
                panic!("autonomy: review must hold write as draft; got: {create_payload}")
            })
            .to_owned();

        // Alice tries to approve her own draft -> refused `self_review`!
        let self_resp = call(
            "alice@acme.test",
            "promote_draft",
            json!({ "draft_id": draft_id }),
        )
        .await;
        let self_text = self_resp.to_string();
        assert!(
            self_text.contains("self_review"),
            "expected self_review refusal for alice, got: {self_text}"
        );

        // Distinct reviewer Bob approves -> SUCCEEDS!
        let bob_resp = call(
            "bob@acme.test",
            "promote_draft",
            json!({ "draft_id": draft_id }),
        )
        .await;
        let bob_text = bob_resp.to_string();
        assert!(
            !bob_text.contains("self_review")
                && bob_resp.get("error").is_none()
                && bob_resp
                    .pointer("/result/isError")
                    .and_then(|v| v.as_bool())
                    != Some(true),
            "expected bob promote_draft success, got: {bob_text}"
        );

        handle.shutdown().await;
    }
}
