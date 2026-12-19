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
//!   `/w/<name>/ws`, plus root default-workspace aliases).

use std::collections::BTreeMap;
use std::fs::{File, OpenOptions, TryLockError};
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::net::SocketAddr;
use std::path::{Component, Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::extract::rejection::JsonRejection;
use axum::extract::{DefaultBodyLimit, Path as AxumPath, RawQuery, State, WebSocketUpgrade};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use escurel_obs::{Metrics, TelemetryGuard};
use rand::RngCore as _;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tower_http::cors::CorsLayer;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

use crate::config::{ConfigError, EmbeddingProvider, EnvSource, EscurelConfig, RebuildIndexOnBoot};
use crate::health::ReadinessReport;
use crate::mcp::{IngestRequest, IngestUploadRequest, JsonRpcRequest};
use crate::server::{
    AppState, EVICT_SWEEP_INTERVAL, ServerConfig, ServerError, ServerHandle, build_app_state,
    healthz, install_telemetry_with_format, openapi_json, spawn_metrics, version,
};
use crate::session::DEFAULT_IDLE_TTL;

/// Default HTTP bind address when `ESCUREL_MODE=local`.
pub const DEFAULT_LOCAL_LISTEN_HTTP: &str = "127.0.0.1:8080";

/// Default BM25 FTS refresh cadence (seconds) when `ESCUREL_MODE=local`.
pub const DEFAULT_LOCAL_FTS_REFRESH_SECS: u64 = 2;

/// Default chunk count threshold above which switching embedding models in
/// `ESCUREL_MODE=local` requires `--confirm-reembed` (or `confirm_reembed = true`).
pub const DEFAULT_REEMBED_CONFIRM_THRESHOLD: u64 = 100;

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

#[derive(Debug, Clone)]
struct ConfirmedReembedNotice {
    workspace: String,
    old_model: String,
    new_model: String,
    chunk_count: u64,
}

#[derive(Debug, Default, Deserialize)]
struct LocalResilienceToml {
    #[serde(default)]
    embedding: LocalResilienceEmbeddingToml,
}

#[derive(Debug, Default, Deserialize)]
struct LocalResilienceEmbeddingToml {
    reembed_confirm_threshold: Option<u64>,
    confirm_reembed: Option<bool>,
}

static RECOVERY_NOTICES: OnceLock<Mutex<BTreeMap<String, CorruptionRecoveryNotice>>> =
    OnceLock::new();
static REEMBED_NOTICES: OnceLock<Mutex<Vec<ConfirmedReembedNotice>>> = OnceLock::new();

fn recovery_notices_map() -> &'static Mutex<BTreeMap<String, CorruptionRecoveryNotice>> {
    RECOVERY_NOTICES.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn reembed_notices_list() -> &'static Mutex<Vec<ConfirmedReembedNotice>> {
    REEMBED_NOTICES.get_or_init(|| Mutex::new(Vec::new()))
}

fn record_recovery_notice(workspace: &str, notice: CorruptionRecoveryNotice) {
    if let Ok(mut map) = recovery_notices_map().lock() {
        map.insert(workspace.to_owned(), notice);
    }
}

fn take_recovery_notices() -> BTreeMap<String, CorruptionRecoveryNotice> {
    recovery_notices_map()
        .lock()
        .map(|mut m| std::mem::take(&mut *m))
        .unwrap_or_default()
}

fn record_reembed_notice(notice: ConfirmedReembedNotice) {
    if let Ok(mut list) = reembed_notices_list().lock() {
        list.push(notice);
    }
}

fn take_reembed_notices() -> Vec<ConfirmedReembedNotice> {
    reembed_notices_list()
        .lock()
        .map(|mut v| std::mem::take(&mut *v))
        .unwrap_or_default()
}

fn is_server_lock_held(data_dir: &Path) -> bool {
    let lock_path = data_dir.join("server.lock");
    if !lock_path.exists() {
        return false;
    }
    let Ok(file) = OpenOptions::new().read(true).write(true).open(&lock_path) else {
        return false;
    };
    match file.try_lock() {
        Ok(()) => {
            let _ = file.unlock();
            false
        }
        Err(TryLockError::WouldBlock) => true,
        Err(TryLockError::Error(_)) => false,
    }
}

fn is_duckdb_lock_error(msg: &str) -> bool {
    let lower = msg.to_ascii_lowercase();
    lower.contains("conflicting lock is held") || lower.contains("could not set lock on file")
}

#[derive(Debug)]
enum DuckdbInspection {
    Healthy {
        stored_model: Option<String>,
        chunk_count: u64,
    },
    Corrupt(String),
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
    let flags = escurel_index::Migrator::connection_config()?;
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
            return Ok(DuckdbInspection::Corrupt(msg));
        }
    };

    if let Err(e) = escurel_index::Migrator::load_extensions(&conn) {
        return Ok(DuckdbInspection::Corrupt(e.to_string()));
    }

    if let Err(e) = conn.query_row("SELECT count(*) FROM pages", [], |r| r.get::<_, i64>(0)) {
        let msg = e.to_string();
        if is_duckdb_lock_error(&msg) {
            return Err(ConfigError::LocalLockHeld {
                path: db_path.display().to_string(),
                detail: msg,
            });
        }
        return Ok(DuckdbInspection::Corrupt(msg));
    }

    let chunk_count: i64 = match conn.query_row("SELECT count(*) FROM blocks", [], |r| r.get(0)) {
        Ok(n) => n,
        Err(e) => return Ok(DuckdbInspection::Corrupt(e.to_string())),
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
) -> Result<(), ConfigError> {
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

    eprintln!(
        "escurel-server: rebuilt_from_corruption: workspace `{ws_name}` DuckDB was corrupt ({reason}); \
         quarantined to {} and rebuilding cleanly from canonical markdown/ and blobs/",
        quarantine_db.display()
    );

    record_recovery_notice(
        ws_name,
        CorruptionRecoveryNotice {
            notice: "rebuilt_from_corruption".to_owned(),
            quarantined_db: quarantine_db.display().to_string(),
            quarantined_wal,
            recovered_at: chrono::Utc::now().to_rfc3339(),
        },
    );
    Ok(())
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

/// Preflight check executed strictly in `ESCUREL_MODE=local` before opening
/// workspace DuckDB indexes:
/// 1. Self-healing: if an existing `<workspace>/escurel.duckdb` fails to open
///    due to corruption, quarantines it (and any `.wal`) to
///    `escurel.duckdb.corrupt.<unix_ts>` so `SingleFileStore` rebuilds cleanly
///    from canonical `markdown/` and `blobs/` and records `rebuilt_from_corruption`
///    for `/w/<ws>/readyz`.
/// 2. Re-embed cost guard: if an existing healthy DuckDB's stored embedding model
///    differs from the configured non-zero provider/model AND its chunk count
///    exceeds `[embedding] reembed_confirm_threshold` (default `100`), refuses
///    boot unless `--confirm-reembed` (or `[embedding] confirm_reembed = true`)
///    is set.
pub fn preflight_local_workspaces(
    config: &EscurelConfig,
    config_path: Option<&Path>,
    cli_confirm_reembed: bool,
) -> Result<(), ConfigError> {
    if config.mode != ServerMode::Local {
        return Ok(());
    }
    if is_server_lock_held(&config.data_dir) {
        // Another live instance holds server.lock; let `config.build()` emit `LocalLockHeld`
        // without touching the running instance's DuckDB files.
        return Ok(());
    }

    let resilience_toml = match config_path {
        Some(path) if path.exists() => {
            let raw = std::fs::read_to_string(path).map_err(|source| ConfigError::ReadFile {
                path: path.display().to_string(),
                source,
            })?;
            toml::from_str::<LocalResilienceToml>(&raw).map_err(|source| {
                ConfigError::ParseToml {
                    path: path.display().to_string(),
                    source,
                }
            })?
        }
        _ => LocalResilienceToml::default(),
    };
    let threshold = resilience_toml
        .embedding
        .reembed_confirm_threshold
        .unwrap_or(DEFAULT_REEMBED_CONFIRM_THRESHOLD);
    let confirm_reembed =
        cli_confirm_reembed || resilience_toml.embedding.confirm_reembed.unwrap_or(false);
    let target_model = configured_nonzero_model_id(config);

    // Clear stale notices from any earlier in-process boot.
    let _ = take_recovery_notices();
    let _ = take_reembed_notices();

    for ws in &config.workspaces {
        let ws_dir = config.data_dir.join("workspaces").join(&ws.name);
        let db_path = ws_dir.join("escurel.duckdb");
        let wal_path = ws_dir.join("escurel.duckdb.wal");
        if config.rebuild_index_on_boot == RebuildIndexOnBoot::Always {
            continue;
        }
        if !db_path.exists() {
            if wal_path.exists() {
                let unix_ts = SystemTime::now()
                    .duration_since(UNIX_EPOCH)
                    .unwrap_or_default()
                    .as_secs();
                let stem = unique_corrupt_stem(&ws_dir, unix_ts);
                let wal_target = PathBuf::from(format!("{}.wal", stem.display()));
                let _ = std::fs::rename(&wal_path, &wal_target);
            }
            continue;
        }

        match inspect_workspace_duckdb(&db_path)? {
            DuckdbInspection::Corrupt(reason) => {
                quarantine_corrupt_duckdb(&ws.name, &ws_dir, &db_path, &wal_path, &reason)?;
            }
            DuckdbInspection::Healthy {
                stored_model,
                chunk_count,
            } => {
                let Some(new_model) = target_model.as_deref() else {
                    continue;
                };
                let old_model = stored_model.as_deref().unwrap_or("unknown");
                if old_model == new_model || chunk_count <= threshold {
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
                eprintln!(
                    "escurel-server: re-embedding workspace `{}` from `{old_model}` to `{new_model}` ({chunk_count} chunks; confirmed)",
                    ws.name
                );
                record_reembed_notice(ConfirmedReembedNotice {
                    workspace: ws.name.clone(),
                    old_model: old_model.to_owned(),
                    new_model: new_model.to_owned(),
                    chunk_count,
                });
            }
        }
    }

    Ok(())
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

/// Target operating system selector so cross-platform path defaults can be
/// unit-tested deterministically on any host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetOs {
    MacOs,
    Windows,
    Linux,
}

impl TargetOs {
    #[must_use]
    pub const fn current() -> Self {
        if cfg!(target_os = "macos") {
            Self::MacOs
        } else if cfg!(target_os = "windows") {
            Self::Windows
        } else {
            Self::Linux
        }
    }
}

fn non_empty_env(env: &dyn EnvSource, key: &str) -> Option<String> {
    env.get(key)
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

/// Default local `config.toml` path for the current OS.
#[must_use]
pub fn default_config_path(env: &dyn EnvSource) -> Option<PathBuf> {
    default_config_path_for(TargetOs::current(), env)
}

/// Default local `config.toml` path for a specific [`TargetOs`].
#[must_use]
pub fn default_config_path_for(os: TargetOs, env: &dyn EnvSource) -> Option<PathBuf> {
    match os {
        TargetOs::MacOs | TargetOs::Linux => {
            if let Some(xdg) = non_empty_env(env, "XDG_CONFIG_HOME") {
                return Some(PathBuf::from(xdg).join("escurel").join("config.toml"));
            }
            non_empty_env(env, "HOME").map(|h| {
                PathBuf::from(h)
                    .join(".config")
                    .join("escurel")
                    .join("config.toml")
            })
        }
        TargetOs::Windows => {
            if let Some(appdata) = non_empty_env(env, "APPDATA") {
                return Some(PathBuf::from(appdata).join("escurel").join("config.toml"));
            }
            non_empty_env(env, "USERPROFILE").map(|u| {
                PathBuf::from(u)
                    .join("AppData")
                    .join("Roaming")
                    .join("escurel")
                    .join("config.toml")
            })
        }
    }
}

/// Default OS-local data directory for `ESCUREL_MODE=local`.
#[must_use]
pub fn default_data_dir(env: &dyn EnvSource) -> PathBuf {
    default_data_dir_for(TargetOs::current(), env)
}

/// Default OS-local data directory for a specific [`TargetOs`].
#[must_use]
pub fn default_data_dir_for(os: TargetOs, env: &dyn EnvSource) -> PathBuf {
    match os {
        TargetOs::MacOs => non_empty_env(env, "HOME")
            .map(|h| {
                PathBuf::from(h)
                    .join("Library")
                    .join("Application Support")
                    .join("escurel")
            })
            .unwrap_or_else(|| PathBuf::from(".escurel-data")),
        TargetOs::Windows => {
            if let Some(local) = non_empty_env(env, "LOCALAPPDATA") {
                return PathBuf::from(local).join("escurel");
            }
            non_empty_env(env, "USERPROFILE")
                .map(|u| {
                    PathBuf::from(u)
                        .join("AppData")
                        .join("Local")
                        .join("escurel")
                })
                .unwrap_or_else(|| PathBuf::from(".escurel-data"))
        }
        TargetOs::Linux => {
            if let Some(xdg) = non_empty_env(env, "XDG_DATA_HOME") {
                return PathBuf::from(xdg).join("escurel");
            }
            non_empty_env(env, "HOME")
                .map(|h| {
                    PathBuf::from(h)
                        .join(".local")
                        .join("share")
                        .join("escurel")
                })
                .unwrap_or_else(|| PathBuf::from(".escurel-data"))
        }
    }
}

/// Expand a leading `~/` or `~\` using `HOME` / `USERPROFILE` when present.
#[must_use]
pub fn expand_tilde(raw: &str, env: &dyn EnvSource) -> PathBuf {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
        && let Some(home) = non_empty_env(env, "HOME").or_else(|| non_empty_env(env, "USERPROFILE"))
    {
        return PathBuf::from(home).join(rest);
    }
    if trimmed == "~"
        && let Some(home) = non_empty_env(env, "HOME").or_else(|| non_empty_env(env, "USERPROFILE"))
    {
        return PathBuf::from(home);
    }
    PathBuf::from(trimmed)
}

/// Normalize a path lexically (plus canonicalizing the deepest existing ancestor)
/// so overlap checks catch symlinks and non-existent subdirectories alike.
fn normalize_for_overlap(path: &Path) -> PathBuf {
    let abs = if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir()
            .map(|cwd| cwd.join(path))
            .unwrap_or_else(|_| path.to_path_buf())
    };
    let mut probe = abs.as_path();
    let mut tail: Vec<Component<'_>> = Vec::new();
    while !probe.exists() {
        let Some(name) = probe.components().next_back() else {
            break;
        };
        let Some(parent) = probe.parent() else {
            break;
        };
        tail.push(name);
        probe = parent;
    }
    let mut base = std::fs::canonicalize(probe).unwrap_or_else(|_| probe.to_path_buf());
    for comp in tail.into_iter().rev() {
        match comp {
            Component::ParentDir => {
                base.pop();
            }
            Component::CurDir => {}
            Component::Normal(seg) => base.push(seg),
            Component::RootDir | Component::Prefix(_) => {}
        }
    }
    base
}

/// Return `true` if `a` and `b` are identical or one is an ancestor of the other.
#[must_use]
pub fn paths_overlap(a: &Path, b: &Path) -> bool {
    let na = normalize_for_overlap(a);
    let nb = normalize_for_overlap(b);
    na.starts_with(&nb) || nb.starts_with(&na)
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
}

/// Local shared bearer token loaded from a `0600` file (auto-generated if
/// using the default path and absent).
#[derive(Clone)]
pub struct LocalBearerToken {
    token: String,
}

impl std::fmt::Debug for LocalBearerToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LocalBearerToken([REDACTED])")
    }
}

impl LocalBearerToken {
    /// Load an explicit token file (must exist and be non-empty) or load/create
    /// the default `<data_dir>/token` file (`0600` on Unix).
    pub fn load_or_generate(
        explicit_path: Option<&Path>,
        default_path: &Path,
    ) -> Result<Self, ConfigError> {
        if let Some(path) = explicit_path {
            return Self::read_existing(path, "ESCUREL_LOCAL_TOKEN_FILE");
        }
        if default_path.exists() {
            return Self::read_existing(default_path, "ESCUREL_LOCAL_TOKEN_FILE");
        }
        if let Some(parent) = default_path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| ConfigError::DataDir {
                path: parent.display().to_string(),
                source,
            })?;
        }
        let generated = generate_hex_token();
        write_secret_file_0600(default_path, &format!("{generated}\n")).map_err(|source| {
            ConfigError::ReadFile {
                path: default_path.display().to_string(),
                source,
            }
        })?;
        Ok(Self { token: generated })
    }

    fn read_existing(path: &Path, var: &'static str) -> Result<Self, ConfigError> {
        let raw = std::fs::read_to_string(path).map_err(|source| ConfigError::ReadFile {
            path: path.display().to_string(),
            source,
        })?;
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            return Err(ConfigError::InvalidValue {
                var,
                value: path.display().to_string(),
                reason: "local bearer token file must not be empty",
            });
        }
        Ok(Self {
            token: trimmed.to_owned(),
        })
    }

    /// Constant-time token verification.
    #[must_use]
    pub fn verify(&self, candidate: &str) -> bool {
        ct_eq(candidate.as_bytes(), self.token.as_bytes())
    }
}

fn ct_eq(a: &[u8], b: &[u8]) -> bool {
    let mut diff = u8::from(a.len() != b.len());
    let max_len = a.len().max(b.len());
    for i in 0..max_len {
        let x = a.get(i).copied().unwrap_or(0);
        let y = b.get(i).copied().unwrap_or(0);
        diff |= x ^ y;
    }
    diff == 0
}

fn generate_hex_token() -> String {
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    let mut out = String::with_capacity(64);
    for b in bytes {
        use std::fmt::Write as _;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn write_secret_file_0600(path: &Path, content: &str) -> std::io::Result<()> {
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    let mut opts = OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opts.mode(0o600);
    }
    let mut file = opts.open(&tmp)?;
    file.write_all(content.as_bytes())?;
    file.sync_all()?;
    drop(file);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::rename(tmp, path)?;
    Ok(())
}

/// Metadata written inside `<data_dir>/server.lock`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct ServerLockInfo {
    pub pid: u32,
    pub url: String,
    pub workspaces: Vec<String>,
    pub started_at: String,
}

/// Cross-platform single-instance advisory lock on `<data_dir>/server.lock`.
#[derive(Debug)]
pub struct LocalInstanceLock {
    file: File,
    path: PathBuf,
    info: ServerLockInfo,
}

impl LocalInstanceLock {
    /// Acquire an exclusive advisory OS lock on `path` and write initial metadata.
    /// Fails with [`ConfigError::LocalLockHeld`] if another live `escurel-server`
    /// already holds the lock.
    pub fn acquire(path: &Path, url: &str, workspaces: &[String]) -> Result<Self, ConfigError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|source| ConfigError::DataDir {
                path: parent.display().to_string(),
                source,
            })?;
        }
        // Open WITHOUT `.truncate(true)` so a losing contender never wipes the
        // active owner's lock metadata before `try_lock()` fails.
        let mut opts = OpenOptions::new();
        opts.read(true).write(true).create(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            opts.mode(0o600);
        }
        let mut file = opts.open(path).map_err(|source| ConfigError::ReadFile {
            path: path.display().to_string(),
            source,
        })?;

        match file.try_lock() {
            Ok(()) => {
                let info = ServerLockInfo {
                    pid: std::process::id(),
                    url: url.to_owned(),
                    workspaces: workspaces.to_vec(),
                    started_at: chrono::Utc::now().to_rfc3339(),
                };
                write_lock_info(&mut file, &info).map_err(|source| ConfigError::ReadFile {
                    path: path.display().to_string(),
                    source,
                })?;
                Ok(Self {
                    file,
                    path: path.to_path_buf(),
                    info,
                })
            }
            Err(TryLockError::WouldBlock) => {
                let mut raw = String::new();
                let _ = file.read_to_string(&mut raw);
                let detail = match serde_json::from_str::<ServerLockInfo>(&raw) {
                    Ok(holder) => format!(
                        "another escurel-server local instance is already running (pid={}, url={}, workspaces={:?}); run `escurel down` or `escurel status`",
                        holder.pid, holder.url, holder.workspaces
                    ),
                    Err(_) => "another escurel-server local instance already holds server.lock; run `escurel down` or `escurel status`".to_owned(),
                };
                Err(ConfigError::LocalLockHeld {
                    path: path.display().to_string(),
                    detail,
                })
            }
            Err(TryLockError::Error(source)) => Err(ConfigError::ReadFile {
                path: path.display().to_string(),
                source,
            }),
        }
    }

    /// Update the `url` recorded in `server.lock` once the TCP listener binds
    /// (so ephemeral `:0` ports are published accurately).
    pub fn update_url(&mut self, url: &str) -> Result<(), ConfigError> {
        self.info.url = url.to_owned();
        write_lock_info(&mut self.file, &self.info).map_err(|source| ConfigError::ReadFile {
            path: self.path.display().to_string(),
            source,
        })
    }
}

impl Drop for LocalInstanceLock {
    fn drop(&mut self) {
        let _ = self.file.unlock();
    }
}

fn write_lock_info(file: &mut File, info: &ServerLockInfo) -> std::io::Result<()> {
    let body = serde_json::to_string_pretty(info).map_err(std::io::Error::other)?;
    file.set_len(0)?;
    file.seek(SeekFrom::Start(0))?;
    file.write_all(body.as_bytes())?;
    file.write_all(b"\n")?;
    file.sync_all()
}

/// Multi-workspace runtime configuration passed to [`serve_local`].
pub(crate) struct LocalServeConfig {
    pub listen: String,
    pub version: String,
    pub default_workspace: String,
    pub workspaces: BTreeMap<String, ServerConfig>,
    pub watch_configs: Vec<crate::local_watch::LocalWatchConfig>,
    pub local_token: Option<Arc<LocalBearerToken>>,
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
    recovery_notices: Arc<BTreeMap<String, CorruptionRecoveryNotice>>,
    default_workspace: String,
    version: String,
}

impl LocalRouterState {
    fn default_state(&self) -> AppState {
        self.workspaces
            .get(&self.default_workspace)
            .cloned()
            .expect("default workspace present in local router")
    }
}

fn workspace_not_found(workspace: &str) -> axum::response::Response {
    (
        StatusCode::NOT_FOUND,
        axum::Json(json!({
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

    let mut built_states = BTreeMap::new();
    for (name, ws_cfg) in &config.workspaces {
        let mut state = build_app_state(ws_cfg, Arc::clone(&metrics_registry)).await?;
        state.local_token = config.local_token.clone();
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
            );
            watch_statuses.insert(ws_name, status);
            watch_handles.push(handle);
        }
    }

    let recovery_notices = take_recovery_notices();
    for (ws_name, rec) in &recovery_notices {
        tracing::warn!(
            target: "escurel",
            workspace = %ws_name,
            quarantined_db = %rec.quarantined_db,
            quarantined_wal = ?rec.quarantined_wal,
            "rebuilt_from_corruption: quarantined corrupted local DuckDB and rebuilt cleanly from canonical markdown/ and blobs/"
        );
    }
    for reembed in take_reembed_notices() {
        tracing::info!(
            target: "escurel",
            workspace = %reembed.workspace,
            old_model = %reembed.old_model,
            new_model = %reembed.new_model,
            chunk_count = reembed.chunk_count,
            "confirmed re-embedding completed for workspace"
        );
    }

    let local_state = LocalRouterState {
        workspaces: Arc::new(built_states),
        watch_statuses: Arc::new(watch_statuses),
        recovery_notices: Arc::new(recovery_notices),
        default_workspace: config.default_workspace.clone(),
        version: config.version.clone(),
    };

    let mut app = Router::new()
        .route("/healthz", get(healthz))
        .route("/readyz", get(local_aggregate_readyz))
        .route("/version", get(local_version))
        .route("/openapi.json", get(local_openapi_json))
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

    let listener = TcpListener::bind(&config.listen)
        .await
        .map_err(|e| ServerError::Bind {
            addr: config.listen.clone(),
            source: e,
        })?;
    let local_addr: SocketAddr = listener.local_addr().map_err(ServerError::Serve)?;

    let (tx, rx) = oneshot::channel();
    let join = tokio::spawn(async move {
        let serve = axum::serve(listener, app).with_graceful_shutdown(async move {
            let _ = rx.await;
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
    Ok(handle)
}

async fn local_version(State(local): State<LocalRouterState>) -> impl IntoResponse {
    version(State(local.default_state())).await
}

async fn local_openapi_json(State(local): State<LocalRouterState>) -> impl IntoResponse {
    let _ = &local.version;
    openapi_json(State(local.default_state())).await
}

async fn local_aggregate_readyz(State(local): State<LocalRouterState>) -> impl IntoResponse {
    let mut all_up = true;
    let mut workspaces = serde_json::Map::new();
    for (name, st) in local.workspaces.iter() {
        let report: ReadinessReport = st.readiness.probe().await;
        let ws_up = report.all_up();
        if !ws_up {
            all_up = false;
        }
        let mut notices = report.notices();
        let watch = match local.watch_statuses.get(name) {
            Some(w) => {
                let snapshot = w.read().await.clone();
                if !snapshot.conflicts.is_empty() {
                    notices.push("watch_conflicts");
                }
                if !snapshot.errors.is_empty() {
                    notices.push("watch_errors");
                }
                Some(snapshot)
            }
            None => None,
        };
        let mut entry = serde_json::Map::new();
        entry.insert("ready".to_owned(), json!(ws_up));
        if let Some(recovery) = local.recovery_notices.get(name) {
            notices.push("rebuilt_from_corruption");
            entry.insert("recovery".to_owned(), json!(recovery));
        }
        entry.insert("notices".to_owned(), json!(notices));
        entry.insert("components".to_owned(), json!(report));
        if let Some(w) = watch {
            entry.insert("watch".to_owned(), json!(w));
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
        axum::Json(json!({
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
    let report: ReadinessReport = st.readiness.probe().await;
    let up = report.all_up();
    let mut notices = report.notices();
    let watch = match local.watch_statuses.get(&workspace) {
        Some(w) => {
            let snapshot = w.read().await.clone();
            if !snapshot.conflicts.is_empty() {
                notices.push("watch_conflicts");
            }
            if !snapshot.errors.is_empty() {
                notices.push("watch_errors");
            }
            Some(snapshot)
        }
        None => None,
    };
    let status = if up {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    let mut body = serde_json::Map::new();
    body.insert("ready".to_owned(), json!(up));
    body.insert("workspace".to_owned(), json!(workspace));
    if let Some(recovery) = local.recovery_notices.get(&workspace) {
        notices.push("rebuilt_from_corruption");
        body.insert("recovery".to_owned(), json!(recovery));
    }
    body.insert("notices".to_owned(), json!(notices));
    body.insert("components".to_owned(), json!(report));
    if let Some(w) = watch {
        body.insert("watch".to_owned(), json!(w));
    }
    (status, axum::Json(Value::Object(body))).into_response()
}

async fn default_mcp(
    State(local): State<LocalRouterState>,
    raw_query: RawQuery,
    headers: HeaderMap,
    body: Json<JsonRpcRequest>,
) -> axum::response::Response {
    crate::mcp::mcp(State(local.default_state()), raw_query, headers, body).await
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
    crate::mcp::ingest(State(local.default_state()), headers, body).await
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
    crate::mcp::ingest_upload(State(local.default_state()), headers, body).await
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
    page_id: AxumPath<String>,
    headers: HeaderMap,
) -> axum::response::Response {
    crate::mcp::blob_get(State(local.default_state()), page_id, headers).await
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
    crate::ws::ws_upgrade(State(local.default_state()), headers, ws).await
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

use axum::Json;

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
    fn constant_time_token_verify_rejects_prefix_and_mismatch() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("token");
        let tok = LocalBearerToken::load_or_generate(None, &path).unwrap();
        assert!(path.exists());
        let saved = std::fs::read_to_string(&path).unwrap();
        let trimmed = saved.trim();
        assert_eq!(trimmed.len(), 64);
        assert!(tok.verify(trimmed));
        assert!(!tok.verify(&trimmed[..63]));
        assert!(!tok.verify(&format!("{trimmed}0")));
        assert!(!tok.verify(""));
    }

    #[test]
    fn log_format_resolves_per_mode() {
        assert!(LogFormat::Auto.resolve_json_logs(ServerMode::Server));
        assert!(!LogFormat::Auto.resolve_json_logs(ServerMode::Local));
        assert!(LogFormat::Json.resolve_json_logs(ServerMode::Local));
        assert!(!LogFormat::Pretty.resolve_json_logs(ServerMode::Server));
    }
}
