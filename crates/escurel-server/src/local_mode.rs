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
use std::sync::Arc;
use std::time::Duration;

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

use crate::config::{ConfigError, EnvSource};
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

    let local_state = LocalRouterState {
        workspaces: Arc::new(built_states),
        watch_statuses: Arc::new(watch_statuses),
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
