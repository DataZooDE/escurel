//! Local multi-workspace lifecycle & configuration management (`escurel init`,
//! `workspace`, `up`, `down`, `status`, `doctor`).
//!
//! All state is stored in OS-local directories (`config.toml`, `token`,
//! `server.lock`, `workspaces/<name>/escurel.duckdb`), never inside any
//! synced folder.

use std::collections::BTreeMap;
use std::fs::{OpenOptions, TryLockError};
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand, ValueEnum};
use escurel_client::SecretString;
use rand::RngCore as _;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ProviderArg {
    Gemini,
    Openai,
    Openrouter,
    Zero,
}

impl ProviderArg {
    fn as_str(self) -> &'static str {
        match self {
            Self::Gemini => "gemini",
            Self::Openai => "openai",
            Self::Openrouter => "openrouter",
            Self::Zero => "zero",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum PackArg {
    PersonalKb,
    ProjectMemory,
}

impl PackArg {
    fn as_str(self) -> &'static str {
        match self {
            Self::PersonalKb => "personal-kb",
            Self::ProjectMemory => "project-memory",
        }
    }
}

#[derive(Args, Debug)]
pub struct InitArgs {
    /// Initial workspace name.
    #[arg(long, default_value = "personal")]
    pub workspace: String,
    /// Embedding provider preset.
    #[arg(long, value_enum, default_value_t = ProviderArg::Zero)]
    pub provider: ProviderArg,
    /// Starter ontology pack.
    #[arg(long, value_enum, default_value_t = PackArg::PersonalKb)]
    pub pack: PackArg,
    /// Optional local synced folder (OneDrive / Google Drive / Obsidian) for this workspace.
    #[arg(long)]
    pub sync_dir: Option<PathBuf>,
    /// HTTP loopback listen address.
    #[arg(long, default_value = "127.0.0.1:8080")]
    pub listen: String,
    /// Overwrite an existing `config.toml`.
    #[arg(long)]
    pub force: bool,
}

#[derive(Subcommand, Debug)]
pub enum WorkspaceCmd {
    /// List configured workspaces.
    List,
    /// Add a new named workspace.
    Add {
        name: String,
        #[arg(long, value_enum, default_value_t = PackArg::PersonalKb)]
        pack: PackArg,
        #[arg(long)]
        sync_dir: Option<PathBuf>,
    },
    /// Set the active default workspace.
    Use { name: String },
    /// Remove a workspace from `config.toml` (pass `--purge` to delete its local data too).
    Remove {
        name: String,
        #[arg(long)]
        purge: bool,
    },
}

#[derive(Args, Debug)]
pub struct UpArgs {
    /// Run `escurel-server` in the foreground instead of detaching.
    #[arg(long)]
    pub foreground: bool,
    /// Confirm paid re-embedding when the configured model changed above `reembed_confirm_threshold`.
    #[arg(long)]
    pub confirm_reembed: bool,
    /// Path to the `escurel-server` binary.
    #[arg(long, env = "ESCUREL_SERVER_BIN")]
    pub server_bin: Option<PathBuf>,
    /// Seconds to wait for the daemon to become ready.
    #[arg(long, default_value_t = 30)]
    pub timeout_secs: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum MirrorProviderArg {
    Onedrive,
    Gdrive,
}

impl MirrorProviderArg {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Onedrive => "onedrive",
            Self::Gdrive => "gdrive",
        }
    }
}

#[derive(Subcommand, Debug)]
pub enum MirrorCmd {
    /// Configure peer cloud sync (`onedrive` or `gdrive`) for a workspace in `config.toml`.
    Login(MirrorLoginArgs),
}

#[derive(Args, Debug)]
pub struct MirrorLoginArgs {
    /// Cloud provider (`onedrive` or `gdrive`).
    #[arg(value_enum)]
    pub provider: MirrorProviderArg,
    /// Remote folder path in OneDrive or Google Drive.
    #[arg(long)]
    pub folder: Option<String>,
    /// Optional OAuth 2.0 public client ID override.
    #[arg(long)]
    pub client_id: Option<String>,
    /// Preview changes without modifying `config.toml`.
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Args, Debug)]
pub struct DownArgs {
    /// Force kill (`SIGKILL` / `taskkill /F`) if graceful stop times out.
    #[arg(long)]
    pub force: bool,
}

#[derive(Args, Debug)]
pub struct DoctorArgs {
    /// Path to the `escurel-server` binary.
    #[arg(long, env = "ESCUREL_SERVER_BIN")]
    pub server_bin: Option<PathBuf>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(crate) struct LocalConfig {
    #[serde(default)]
    pub(crate) server: ServerSection,
    #[serde(default)]
    pub(crate) embedding: EmbeddingSection,
    #[serde(default)]
    pub(crate) auth: AuthSection,
    #[serde(default)]
    pub(crate) workspaces: BTreeMap<String, WorkspaceSection>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(crate) struct ServerSection {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) data_dir: Option<String>,
    #[serde(default, alias = "listen", skip_serializing_if = "Option::is_none")]
    pub(crate) listen_http: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) default_workspace: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) log_format: Option<String>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(crate) struct EmbeddingSection {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) provider: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) reembed_confirm_threshold: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) confirm_reembed: Option<bool>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(crate) struct AuthSection {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) local_token_file: Option<String>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(crate) struct WorkspaceSection {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) pack: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) seed_dir: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) sync: Option<SyncSection>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
pub(crate) struct SyncSection {
    pub(crate) kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) folder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) client_id: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(crate) struct ServerLockInfo {
    pub(crate) pid: u32,
    pub(crate) url: String,
    pub(crate) workspaces: Vec<String>,
    pub(crate) started_at: String,
}

pub(crate) enum LockState {
    NotRunning,
    Stale,
    Running(ServerLockInfo),
}

pub(crate) fn non_empty_env(key: &str) -> Option<String> {
    std::env::var(key)
        .ok()
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

fn default_config_path() -> Result<PathBuf> {
    if cfg!(target_os = "windows") {
        if let Some(appdata) = non_empty_env("APPDATA") {
            return Ok(PathBuf::from(appdata).join("escurel").join("config.toml"));
        }
        if let Some(userprofile) = non_empty_env("USERPROFILE") {
            return Ok(PathBuf::from(userprofile)
                .join("AppData")
                .join("Roaming")
                .join("escurel")
                .join("config.toml"));
        }
        bail!("cannot resolve APPDATA or USERPROFILE for escurel config.toml");
    }
    if let Some(xdg) = non_empty_env("XDG_CONFIG_HOME") {
        return Ok(PathBuf::from(xdg).join("escurel").join("config.toml"));
    }
    if let Some(home) = non_empty_env("HOME") {
        return Ok(PathBuf::from(home)
            .join(".config")
            .join("escurel")
            .join("config.toml"));
    }
    bail!("cannot resolve XDG_CONFIG_HOME or HOME for escurel config.toml");
}

fn default_data_dir() -> Result<PathBuf> {
    if cfg!(target_os = "macos") {
        if let Some(home) = non_empty_env("HOME") {
            return Ok(PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("escurel"));
        }
        bail!("cannot resolve HOME for escurel data dir");
    }
    if cfg!(target_os = "windows") {
        if let Some(local) = non_empty_env("LOCALAPPDATA") {
            return Ok(PathBuf::from(local).join("escurel"));
        }
        if let Some(userprofile) = non_empty_env("USERPROFILE") {
            return Ok(PathBuf::from(userprofile)
                .join("AppData")
                .join("Local")
                .join("escurel"));
        }
        bail!("cannot resolve LOCALAPPDATA or USERPROFILE for escurel data dir");
    }
    if let Some(xdg) = non_empty_env("XDG_DATA_HOME") {
        return Ok(PathBuf::from(xdg).join("escurel"));
    }
    if let Some(home) = non_empty_env("HOME") {
        return Ok(PathBuf::from(home)
            .join(".local")
            .join("share")
            .join("escurel"));
    }
    bail!("cannot resolve XDG_DATA_HOME or HOME for escurel data dir");
}

pub(crate) fn resolve_config_path(explicit: Option<&Path>) -> Result<PathBuf> {
    if let Some(p) = explicit {
        return Ok(p.to_path_buf());
    }
    if let Some(p) = non_empty_env("ESCUREL_CONFIG") {
        return Ok(PathBuf::from(p));
    }
    default_config_path()
}

fn expand_tilde(raw: &str) -> PathBuf {
    let trimmed = raw.trim();
    if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
        && let Some(home) = non_empty_env("HOME").or_else(|| non_empty_env("USERPROFILE"))
    {
        return PathBuf::from(home).join(rest);
    }
    PathBuf::from(trimmed)
}

pub(crate) fn resolve_data_dir(cfg: Option<&LocalConfig>) -> Result<PathBuf> {
    if let Some(p) = non_empty_env("ESCUREL_SERVER_DATA_DIR") {
        return Ok(expand_tilde(&p));
    }
    if let Some(p) = cfg.and_then(|c| c.server.data_dir.as_deref()) {
        return Ok(expand_tilde(p));
    }
    default_data_dir()
}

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

fn paths_overlap(a: &Path, b: &Path) -> bool {
    let na = normalize_for_overlap(a);
    let nb = normalize_for_overlap(b);
    na.starts_with(&nb) || nb.starts_with(&na)
}

pub(crate) fn validate_workspace_name(name: &str) -> Result<()> {
    let valid = !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_');
    if !valid {
        bail!(
            "invalid workspace name `{name}`: must be 1-64 lowercase ASCII letters, digits, `-`, or `_`"
        );
    }
    Ok(())
}

pub(crate) fn create_dir_0700(path: &Path) -> Result<()> {
    let mut b = std::fs::DirBuilder::new();
    b.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        b.mode(0o700);
    }
    b.create(path)
        .with_context(|| format!("create directory {}", path.display()))
}

fn write_secret_0600(path: &Path, content: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        create_dir_0700(parent)?;
    }
    let tmp = path.with_extension(format!("tmp.{}", std::process::id()));
    let mut opts = OpenOptions::new();
    opts.write(true).create(true).truncate(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opts.mode(0o600);
    }
    let mut file = opts
        .open(&tmp)
        .with_context(|| format!("open {}", tmp.display()))?;
    file.write_all(content.as_bytes())?;
    file.sync_all()?;
    drop(file);
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&tmp, std::fs::Permissions::from_mode(0o600))?;
    }
    std::fs::rename(&tmp, path).with_context(|| format!("write {}", path.display()))?;
    Ok(())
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

fn ensure_local_token(path: &Path) -> Result<()> {
    if path.exists() {
        let existing = std::fs::read_to_string(path)
            .with_context(|| format!("read local token {}", path.display()))?;
        if !existing.trim().is_empty() {
            return Ok(());
        }
    }
    let token = generate_hex_token();
    write_secret_0600(path, &format!("{token}\n"))
}

fn local_token_path(cfg: Option<&LocalConfig>, data_dir: &Path) -> PathBuf {
    if let Some(p) = non_empty_env("ESCUREL_LOCAL_TOKEN_FILE") {
        return expand_tilde(&p);
    }
    if let Some(p) = cfg.and_then(|c| c.auth.local_token_file.as_deref()) {
        return expand_tilde(p);
    }
    data_dir.join("token")
}

fn read_local_token(cfg: Option<&LocalConfig>, data_dir: &Path) -> Option<String> {
    let p = local_token_path(cfg, data_dir);
    let raw = std::fs::read_to_string(p).ok()?;
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

pub(crate) fn load_config(path: &Path) -> Result<LocalConfig> {
    let raw = std::fs::read_to_string(path)
        .with_context(|| format!("cannot read {} (run `escurel init` first)", path.display()))?;
    toml::from_str::<LocalConfig>(&raw).with_context(|| format!("parse config {}", path.display()))
}

fn save_config(path: &Path, cfg: &LocalConfig) -> Result<()> {
    if let Some(parent) = path.parent() {
        create_dir_0700(parent)?;
    }
    let body = toml::to_string_pretty(cfg).context("serialize config.toml")?;
    let tmp = path.with_extension(format!("toml.tmp.{}", std::process::id()));
    std::fs::write(&tmp, body.as_bytes())
        .with_context(|| format!("write temp config {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("save {}", path.display()))?;
    Ok(())
}

pub(crate) fn inspect_lock(data_dir: &Path) -> Result<LockState> {
    let lock_path = data_dir.join("server.lock");
    if !lock_path.exists() {
        return Ok(LockState::NotRunning);
    }
    let file = OpenOptions::new()
        .read(true)
        .write(true)
        .open(&lock_path)
        .with_context(|| format!("open {}", lock_path.display()))?;
    match file.try_lock() {
        Ok(()) => {
            let _ = file.unlock();
            Ok(LockState::Stale)
        }
        Err(TryLockError::WouldBlock) => {
            let raw = std::fs::read_to_string(&lock_path)
                .with_context(|| format!("read {}", lock_path.display()))?;
            let info: ServerLockInfo = serde_json::from_str(&raw)
                .with_context(|| format!("parse {}", lock_path.display()))?;
            Ok(LockState::Running(info))
        }
        Err(TryLockError::Error(e)) => {
            Err(e).with_context(|| format!("probe lock {}", lock_path.display()))
        }
    }
}

fn find_server_binary(explicit: Option<&Path>) -> Result<PathBuf> {
    if let Some(p) = explicit {
        if p.exists() {
            return Ok(p.to_path_buf());
        }
        bail!("escurel-server binary not found at {}", p.display());
    }
    if let Some(p) = non_empty_env("ESCUREL_SERVER_BIN") {
        let pb = PathBuf::from(p);
        if pb.exists() {
            return Ok(pb);
        }
        bail!("ESCUREL_SERVER_BIN does not exist: {}", pb.display());
    }
    let exe_name = if cfg!(windows) {
        "escurel-server.exe"
    } else {
        "escurel-server"
    };
    if let Ok(cur) = std::env::current_exe()
        && let Some(dir) = cur.parent()
    {
        let sibling = dir.join(exe_name);
        if sibling.exists() {
            return Ok(sibling);
        }
        if let Some(parent) = dir.parent() {
            let up = parent.join(exe_name);
            if up.exists() {
                return Ok(up);
            }
        }
    }
    let path_var = std::env::var_os("PATH").unwrap_or_default();
    for dir in std::env::split_paths(&path_var) {
        let cand = dir.join(exe_name);
        if cand.exists() {
            return Ok(cand);
        }
    }
    bail!("could not locate `escurel-server` next to `escurel` or on PATH (pass --server-bin)")
}

/// Resolve the endpoint URL and bearer token for CLI RPC commands.
///
/// Honors explicit `--server` / `ESCUREL_SERVER` and `--token` / `ESCUREL_TOKEN`,
/// while seamlessly routing `--workspace <name>` to `/w/<name>` and reading
/// the local `server.lock` URL + `0600` token when running in local mode.
pub fn resolve_client_target(
    cli_server: Option<&str>,
    cli_token: Option<&str>,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
) -> Result<(String, SecretString)> {
    let (url, token) =
        resolve_client_target_parts(cli_server, cli_token, cli_workspace, cli_config)?;
    Ok((url, SecretString::from(token)))
}

fn is_loopback_host(host: Option<&str>) -> bool {
    match host {
        Some(h) if h.eq_ignore_ascii_case("localhost") => true,
        Some(h) => {
            let unbracketed = h.trim_start_matches('[').trim_end_matches(']');
            unbracketed
                .parse::<std::net::IpAddr>()
                .is_ok_and(|ip| ip.is_loopback())
        }
        None => false,
    }
}

fn is_local_daemon_url(explicit: &str, daemon_url: Option<&str>) -> bool {
    let Some(daemon) = daemon_url else {
        return false;
    };
    let Ok(exp_u) = reqwest::Url::parse(explicit.trim_end_matches('/')) else {
        return false;
    };
    let Ok(dae_u) = reqwest::Url::parse(daemon.trim_end_matches('/')) else {
        return false;
    };
    exp_u.scheme() == "http"
        && dae_u.scheme() == "http"
        && is_loopback_host(exp_u.host_str())
        && is_loopback_host(dae_u.host_str())
        && exp_u.port_or_known_default() == dae_u.port_or_known_default()
}

/// Resolved local daemon/workspace/token metadata for `escurel mcp` and
/// `escurel connect`.
pub(crate) struct LocalResolvedInfo {
    pub config_exists: bool,
    pub base_url: String,
    pub workspace: Option<String>,
    pub token_file: Option<PathBuf>,
    pub token: Option<String>,
    pub server_running: bool,
    pub targeting_local: bool,
}

pub(crate) fn resolve_local_info(
    cli_server: Option<&str>,
    cli_token: Option<&str>,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
) -> Result<LocalResolvedInfo> {
    let config_path = resolve_config_path(cli_config).ok();
    let config_exists = config_path.as_deref().is_some_and(Path::exists);
    let cfg = config_path
        .as_deref()
        .filter(|p| p.exists())
        .and_then(|p| load_config(p).ok());
    let data_dir = resolve_data_dir(cfg.as_ref()).ok();

    let lock_url = data_dir
        .as_deref()
        .and_then(|dd| inspect_lock(dd).ok())
        .and_then(|state| match state {
            LockState::Running(info) => Some(info.url.trim_end_matches('/').to_owned()),
            LockState::NotRunning | LockState::Stale => None,
        });
    let server_running = lock_url.is_some();

    let local_daemon_url = if let Some(c) = cfg.as_ref()
        && c.server.mode.as_deref() == Some("local")
    {
        if let Some(url) = lock_url {
            Some(url)
        } else {
            let listen = c.server.listen_http.as_deref().unwrap_or("127.0.0.1:8080");
            Some(format!("http://{listen}"))
        }
    } else {
        None
    };

    let targeting_local = match cli_server {
        None => true,
        Some(s) => is_local_daemon_url(s, local_daemon_url.as_deref()),
    };

    let base_url = if let Some(s) = cli_server {
        s.trim_end_matches('/').to_owned()
    } else if let Some(url) = local_daemon_url {
        url
    } else {
        "http://127.0.0.1:8080".to_owned()
    };

    let workspace = if let Some(ws) = cli_workspace {
        validate_workspace_name(ws)?;
        if let Some(c) = cfg.as_ref()
            && c.server.mode.as_deref() == Some("local")
            && !c.workspaces.is_empty()
            && !c.workspaces.contains_key(ws)
        {
            bail!("workspace `{ws}` is not declared in config.toml");
        }
        Some(ws.to_owned())
    } else {
        cfg.as_ref()
            .and_then(|c| c.server.default_workspace.clone())
    };

    let token_file = data_dir
        .as_deref()
        .map(|dd| local_token_path(cfg.as_ref(), dd));

    let token = if let Some(t) = cli_token {
        Some(t.to_owned())
    } else if targeting_local && let Some(dd) = data_dir.as_deref() {
        read_local_token(cfg.as_ref(), dd)
    } else {
        None
    };

    Ok(LocalResolvedInfo {
        config_exists,
        base_url,
        workspace,
        token_file,
        token,
        server_running,
        targeting_local,
    })
}

fn resolve_client_target_parts(
    cli_server: Option<&str>,
    cli_token: Option<&str>,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
) -> Result<(String, String)> {
    let info = resolve_local_info(cli_server, cli_token, cli_workspace, cli_config)?;
    let url = match cli_workspace {
        Some(ws) => format!("{}/w/{ws}", info.base_url),
        None => info.base_url,
    };
    Ok((url, info.token.unwrap_or_default()))
}

fn validate_sync_dir(sync_dir: &Path, data_dir: &Path) -> Result<()> {
    if paths_overlap(data_dir, sync_dir) {
        bail!(
            "synced folder {} must not overlap OS-local data dir {} (escurel.duckdb must stay device-local)",
            sync_dir.display(),
            data_dir.display()
        );
    }
    Ok(())
}

pub fn cmd_init(args: InitArgs, cli_config: Option<&Path>) -> Result<Value> {
    validate_workspace_name(&args.workspace)?;
    let config_path = resolve_config_path(cli_config)?;
    if config_path.exists() && !args.force {
        bail!(
            "config already exists at {} (use `escurel workspace add` or pass `--force`)",
            config_path.display()
        );
    }

    let data_dir = resolve_data_dir(None)?;
    create_dir_0700(&data_dir)?;
    create_dir_0700(&data_dir.join("workspaces").join(&args.workspace))?;

    if let Some(sync) = args.sync_dir.as_deref() {
        validate_sync_dir(sync, &data_dir)?;
    }

    let token_path = data_dir.join("token");
    ensure_local_token(&token_path)?;

    let mut workspaces = BTreeMap::new();
    workspaces.insert(
        args.workspace.clone(),
        WorkspaceSection {
            pack: Some(args.pack.as_str().to_owned()),
            seed_dir: None,
            sync: args.sync_dir.as_ref().map(|p| SyncSection {
                kind: "local_folder".to_owned(),
                path: Some(p.display().to_string()),
                folder: None,
                mode: None,
                client_id: None,
            }),
        },
    );

    let cfg = LocalConfig {
        server: ServerSection {
            mode: Some("local".to_owned()),
            data_dir: Some(data_dir.display().to_string()),
            listen_http: Some(args.listen.clone()),
            default_workspace: Some(args.workspace.clone()),
            log_format: Some("auto".to_owned()),
        },
        embedding: EmbeddingSection {
            provider: Some(args.provider.as_str().to_owned()),
            model: None,
            reembed_confirm_threshold: None,
            confirm_reembed: None,
        },
        auth: AuthSection::default(),
        workspaces,
    };
    save_config(&config_path, &cfg)?;

    Ok(json!({
        "status": "initialized",
        "config": config_path.display().to_string(),
        "data_dir": data_dir.display().to_string(),
        "token_file": token_path.display().to_string(),
        "default_workspace": args.workspace,
        "provider": args.provider.as_str(),
        "pack": args.pack.as_str(),
    }))
}

pub fn cmd_workspace(cmd: WorkspaceCmd, cli_config: Option<&Path>) -> Result<Value> {
    let config_path = resolve_config_path(cli_config)?;
    let mut cfg = load_config(&config_path)?;
    let data_dir = resolve_data_dir(Some(&cfg))?;

    match cmd {
        WorkspaceCmd::List => {
            let items: Vec<Value> = cfg
                .workspaces
                .iter()
                .map(|(name, ws)| {
                    let ws_dir = data_dir.join("workspaces").join(name);
                    let db_path = ws_dir.join("escurel.duckdb");
                    json!({
                        "name": name,
                        "default": cfg.server.default_workspace.as_deref() == Some(name.as_str()),
                        "pack": ws.pack,
                        "sync": ws.sync,
                        "data_dir": ws_dir.display().to_string(),
                        "db_exists": db_path.exists(),
                    })
                })
                .collect();
            Ok(json!({
                "default_workspace": cfg.server.default_workspace,
                "workspaces": items,
            }))
        }
        WorkspaceCmd::Add {
            name,
            pack,
            sync_dir,
        } => {
            validate_workspace_name(&name)?;
            if cfg.workspaces.contains_key(&name) {
                bail!("workspace `{name}` already exists");
            }
            if let Some(sync) = sync_dir.as_deref() {
                validate_sync_dir(sync, &data_dir)?;
            }
            let ws_dir = data_dir.join("workspaces").join(&name);
            create_dir_0700(&ws_dir)?;
            cfg.workspaces.insert(
                name.clone(),
                WorkspaceSection {
                    pack: Some(pack.as_str().to_owned()),
                    seed_dir: None,
                    sync: sync_dir.as_ref().map(|p| SyncSection {
                        kind: "local_folder".to_owned(),
                        path: Some(p.display().to_string()),
                        folder: None,
                        mode: None,
                        client_id: None,
                    }),
                },
            );
            if cfg.server.default_workspace.is_none() {
                cfg.server.default_workspace = Some(name.clone());
            }
            save_config(&config_path, &cfg)?;
            Ok(json!({
                "status": "added",
                "name": name,
                "pack": pack.as_str(),
                "data_dir": ws_dir.display().to_string(),
            }))
        }
        WorkspaceCmd::Use { name } => {
            if !cfg.workspaces.contains_key(&name) {
                bail!("workspace `{name}` does not exist");
            }
            cfg.server.default_workspace = Some(name.clone());
            save_config(&config_path, &cfg)?;
            Ok(json!({
                "status": "updated",
                "default_workspace": name,
            }))
        }
        WorkspaceCmd::Remove { name, purge } => {
            if !cfg.workspaces.contains_key(&name) {
                bail!("workspace `{name}` does not exist");
            }
            if cfg.workspaces.len() <= 1 {
                bail!("cannot remove the last remaining workspace `{name}`");
            }
            cfg.workspaces.remove(&name);
            if cfg.server.default_workspace.as_deref() == Some(name.as_str()) {
                cfg.server.default_workspace = cfg.workspaces.keys().next().cloned();
            }
            save_config(&config_path, &cfg)?;
            let ws_dir = data_dir.join("workspaces").join(&name);
            if purge && ws_dir.exists() {
                std::fs::remove_dir_all(&ws_dir)
                    .with_context(|| format!("purge workspace data {}", ws_dir.display()))?;
            }
            Ok(json!({
                "status": "removed",
                "removed": name,
                "purged": purge,
                "default_workspace": cfg.server.default_workspace,
            }))
        }
    }
}

pub async fn cmd_up(args: UpArgs, cli_config: Option<&Path>) -> Result<Value> {
    let config_path = resolve_config_path(cli_config)?;
    let cfg = load_config(&config_path)?;
    let data_dir = resolve_data_dir(Some(&cfg))?;
    create_dir_0700(&data_dir)?;

    if let LockState::Running(holder) = inspect_lock(&data_dir)? {
        bail!(
            "escurel-server is already running (pid={}, url={})",
            holder.pid,
            holder.url
        );
    }

    let server_bin = find_server_binary(args.server_bin.as_deref())?;
    let mut cmd = Command::new(&server_bin);
    cmd.args(["--local", "--config"])
        .arg(&config_path)
        .env("ESCUREL_MODE", "local")
        .env("ESCUREL_SERVER_DATA_DIR", &data_dir);
    if args.confirm_reembed {
        cmd.arg("--confirm-reembed");
    }

    if args.foreground {
        let status = cmd
            .stdin(Stdio::inherit())
            .stdout(Stdio::inherit())
            .stderr(Stdio::inherit())
            .status()
            .with_context(|| format!("run {}", server_bin.display()))?;
        if !status.success() {
            bail!("escurel-server exited with status {status}");
        }
        return Ok(json!({ "status": "stopped" }));
    }

    let log_path = data_dir.join("server.log");
    let mut log_opts = OpenOptions::new();
    log_opts.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        log_opts.mode(0o600);
    }
    let log_out = log_opts
        .open(&log_path)
        .with_context(|| format!("open {}", log_path.display()))?;
    let log_err = log_out.try_clone()?;

    let mut child = cmd
        .stdin(Stdio::null())
        .stdout(Stdio::from(log_out))
        .stderr(Stdio::from(log_err))
        .spawn()
        .with_context(|| format!("spawn {}", server_bin.display()))?;

    let deadline = Instant::now() + Duration::from_secs(args.timeout_secs.max(1));
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .build()?;

    loop {
        if let Some(status) = child.try_wait()? {
            let tail = read_log_tail(&log_path);
            bail!("escurel-server exited prematurely ({status}):\n{tail}");
        }
        if let Ok(LockState::Running(info)) = inspect_lock(&data_dir)
            && info.pid == child.id()
            && !info.url.ends_with(":0")
            && let Ok(resp) = http.get(format!("{}/readyz", info.url)).send().await
            && resp.status().is_success()
        {
            return Ok(json!({
                "status": "running",
                "pid": info.pid,
                "url": info.url,
                "workspaces": info.workspaces,
                "log_file": log_path.display().to_string(),
            }));
        }
        if Instant::now() >= deadline {
            let _ = stop_pid(child.id(), true);
            let tail = read_log_tail(&log_path);
            bail!(
                "timed out waiting {}s for escurel-server to become ready:\n{tail}",
                args.timeout_secs
            );
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

fn read_log_tail(path: &Path) -> String {
    let Ok(raw) = std::fs::read_to_string(path) else {
        return String::new();
    };
    let lines: Vec<&str> = raw.lines().collect();
    let start = lines.len().saturating_sub(25);
    lines[start..].join("\n")
}

fn stop_pid(pid: u32, force: bool) -> Result<()> {
    #[cfg(unix)]
    {
        let sig = if force { "-KILL" } else { "-TERM" };
        let status = Command::new("kill")
            .args([sig, &pid.to_string()])
            .status()
            .context("invoke kill")?;
        if !status.success() {
            bail!("failed to signal pid {pid} with {sig}");
        }
    }
    #[cfg(windows)]
    {
        let mut cmd = Command::new("taskkill");
        cmd.args(["/PID", &pid.to_string()]);
        if force {
            cmd.arg("/F");
        }
        let status = cmd.status().context("invoke taskkill")?;
        if !status.success() {
            bail!("taskkill failed for pid {pid}");
        }
    }
    Ok(())
}

async fn wait_for_unlock_bounded<F>(
    data_dir: &Path,
    pid: u32,
    force: bool,
    graceful_wait: Duration,
    force_wait: Duration,
    mut force_kill: F,
) -> Result<()>
where
    F: FnMut(u32) -> Result<()>,
{
    let graceful_deadline = Instant::now() + graceful_wait;
    loop {
        match inspect_lock(data_dir)? {
            LockState::NotRunning | LockState::Stale => return Ok(()),
            LockState::Running(_) => {
                if Instant::now() >= graceful_deadline {
                    if !force {
                        bail!(
                            "escurel-server (pid={pid}) did not exit within {}s; retry with `--force`",
                            graceful_wait.as_secs()
                        );
                    }
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    }

    force_kill(pid)?;
    let force_deadline = Instant::now() + force_wait;
    loop {
        match inspect_lock(data_dir)? {
            LockState::NotRunning | LockState::Stale => return Ok(()),
            LockState::Running(_) => {
                if Instant::now() >= force_deadline {
                    bail!("escurel-server (pid={pid}) still holds server.lock after --force kill");
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
        }
    }
}

pub async fn cmd_down(args: DownArgs, cli_config: Option<&Path>) -> Result<Value> {
    let config_path = resolve_config_path(cli_config)?;
    let cfg = config_path
        .exists()
        .then(|| load_config(&config_path))
        .transpose()?;
    let data_dir = resolve_data_dir(cfg.as_ref())?;

    let info = match inspect_lock(&data_dir)? {
        LockState::NotRunning | LockState::Stale => {
            return Ok(json!({
                "status": "stopped",
                "was_running": false,
            }));
        }
        LockState::Running(info) => info,
    };

    stop_pid(info.pid, args.force)?;
    wait_for_unlock_bounded(
        &data_dir,
        info.pid,
        args.force,
        Duration::from_secs(10),
        Duration::from_secs(5),
        |pid| stop_pid(pid, true),
    )
    .await?;

    Ok(json!({
        "status": "stopped",
        "was_running": true,
        "pid": info.pid,
        "url": info.url,
    }))
}

pub async fn cmd_status(cli_config: Option<&Path>) -> Result<Value> {
    let config_path = resolve_config_path(cli_config)?;
    let cfg = config_path
        .exists()
        .then(|| load_config(&config_path))
        .transpose()?;
    let data_dir = resolve_data_dir(cfg.as_ref())?;

    let lock = inspect_lock(&data_dir)?;
    let (running, pid, url, started_at) = match &lock {
        LockState::Running(info) => (
            true,
            Some(info.pid),
            Some(info.url.clone()),
            Some(info.started_at.clone()),
        ),
        LockState::NotRunning | LockState::Stale => (false, None, None, None),
    };

    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .build()?;

    let mut workspaces = Vec::new();
    if let Some(c) = cfg.as_ref() {
        for (name, ws) in &c.workspaces {
            let ws_dir = data_dir.join("workspaces").join(name);
            let db_path = ws_dir.join("escurel.duckdb");
            let db_bytes = std::fs::metadata(&db_path).map(|m| m.len()).ok();
            let sync_exists = ws
                .sync
                .as_ref()
                .and_then(|s| s.path.as_deref())
                .map(|p| expand_tilde(p).exists());

            let (ready, retrieval_mode, notices) = if let Some(base) = url.as_deref() {
                match http.get(format!("{base}/w/{name}/readyz")).send().await {
                    Ok(resp) => {
                        let ok = resp.status().is_success();
                        let body: Value = resp.json().await.unwrap_or(Value::Null);
                        let semantic = body["components"]["semantic_search"]
                            .as_bool()
                            .unwrap_or(false);
                        let mode = if semantic { "hybrid" } else { "fts_only" };
                        (Some(ok), Some(mode), body["notices"].clone())
                    }
                    Err(_) => (Some(false), None, Value::Null),
                }
            } else {
                (None, None, Value::Null)
            };

            workspaces.push(json!({
                "name": name,
                "default": c.server.default_workspace.as_deref() == Some(name.as_str()),
                "pack": ws.pack,
                "db_path": db_path.display().to_string(),
                "db_bytes": db_bytes,
                "sync": ws.sync,
                "sync_dir_exists": sync_exists,
                "ready": ready,
                "retrieval_mode": retrieval_mode,
                "notices": notices,
            }));
        }
    }

    Ok(json!({
        "running": running,
        "stale_lock": matches!(lock, LockState::Stale),
        "pid": pid,
        "url": url,
        "started_at": started_at,
        "config_path": config_path.display().to_string(),
        "data_dir": data_dir.display().to_string(),
        "default_workspace": cfg.as_ref().and_then(|c| c.server.default_workspace.clone()),
        "workspaces": workspaces,
    }))
}

pub async fn cmd_doctor(args: DoctorArgs, cli_config: Option<&Path>) -> Result<Value> {
    let config_path = resolve_config_path(cli_config)?;
    let mut checks: Vec<Value> = Vec::new();
    let mut all_ok = true;

    let cfg = match load_config(&config_path) {
        Ok(c) => {
            let mode_ok = c.server.mode.as_deref() == Some("local") && !c.workspaces.is_empty();
            if !mode_ok {
                all_ok = false;
            }
            checks.push(json!({
                "name": "config",
                "ok": mode_ok,
                "status": if mode_ok { "ok" } else { "invalid" },
                "detail": format!("{} ({} workspace(s))", config_path.display(), c.workspaces.len()),
            }));
            Some(c)
        }
        Err(e) => {
            all_ok = false;
            checks.push(json!({
                "name": "config",
                "ok": false,
                "status": "missing",
                "detail": e.to_string(),
            }));
            None
        }
    };

    let data_dir = resolve_data_dir(cfg.as_ref())?;

    // Check 2: local bearer token file & permissions.
    let token_path = local_token_path(cfg.as_ref(), &data_dir);
    let token_check = match std::fs::read_to_string(&token_path) {
        Ok(raw) if !raw.trim().is_empty() => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                let mode = std::fs::metadata(&token_path)?.permissions().mode() & 0o777;
                if mode & 0o077 != 0 {
                    all_ok = false;
                    json!({
                        "name": "local_token",
                        "ok": false,
                        "status": "insecure_permissions",
                        "detail": format!("{} has mode {:o}; expected 0600", token_path.display(), mode),
                    })
                } else {
                    json!({
                        "name": "local_token",
                        "ok": true,
                        "status": "ok",
                        "detail": format!("{} (mode 0600)", token_path.display()),
                    })
                }
            }
            #[cfg(not(unix))]
            {
                json!({
                    "name": "local_token",
                    "ok": true,
                    "status": "ok",
                    "detail": token_path.display().to_string(),
                })
            }
        }
        Ok(_) => {
            all_ok = false;
            json!({
                "name": "local_token",
                "ok": false,
                "status": "empty",
                "detail": format!("{} is empty", token_path.display()),
            })
        }
        Err(e) => {
            all_ok = false;
            json!({
                "name": "local_token",
                "ok": false,
                "status": "missing",
                "detail": format!("{}: {e}", token_path.display()),
            })
        }
    };
    checks.push(token_check);

    // Check 3: escurel-server binary availability.
    match find_server_binary(args.server_bin.as_deref()) {
        Ok(bin) => {
            let ver = Command::new(&bin)
                .arg("--version")
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_owned());
            let ok = ver.is_some();
            if !ok {
                all_ok = false;
            }
            checks.push(json!({
                "name": "server_binary",
                "ok": ok,
                "status": if ok { "ok" } else { "unusable" },
                "detail": format!("{} ({})", bin.display(), ver.unwrap_or_else(|| "version check failed".into())),
            }));
        }
        Err(e) => {
            all_ok = false;
            checks.push(json!({
                "name": "server_binary",
                "ok": false,
                "status": "missing",
                "detail": e.to_string(),
            }));
        }
    }

    // Check 4: server status + per-workspace readiness & DuckDB isolation.
    let lock = inspect_lock(&data_dir)?;
    let http = reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .build()?;
    let running_url = match &lock {
        LockState::Running(info) => {
            let health_ok = http
                .get(format!("{}/healthz", info.url))
                .send()
                .await
                .is_ok_and(|r| r.status().is_success());
            if !health_ok {
                all_ok = false;
            }
            checks.push(json!({
                "name": "server_status",
                "ok": health_ok,
                "status": if health_ok { "running" } else { "unreachable" },
                "detail": format!("pid={} url={}", info.pid, info.url),
            }));
            Some(info.url.clone())
        }
        LockState::NotRunning | LockState::Stale => {
            checks.push(json!({
                "name": "server_status",
                "ok": true,
                "status": "stopped",
                "detail": "daemon is not running (run `escurel up`)",
            }));
            None
        }
    };

    if let Some(c) = cfg.as_ref() {
        let token = read_local_token(Some(c), &data_dir);
        for (name, ws) in &c.workspaces {
            let ws_dir = data_dir.join("workspaces").join(name);
            let isolated = ws
                .sync
                .as_ref()
                .and_then(|s| s.path.as_deref())
                .map(|p| !paths_overlap(&ws_dir, &expand_tilde(p)))
                .unwrap_or(true);
            if !isolated {
                all_ok = false;
            }
            let sync_ok = ws
                .sync
                .as_ref()
                .and_then(|s| s.path.as_deref())
                .map(|p| expand_tilde(p).is_dir())
                .unwrap_or(true);

            let mut ready_ok = true;
            let mut mode_label = c
                .embedding
                .provider
                .clone()
                .unwrap_or_else(|| "gemini".to_owned());

            if let Some(base) = running_url.as_deref() {
                match http.get(format!("{base}/w/{name}/readyz")).send().await {
                    Ok(resp) if resp.status().is_success() => {
                        let body: Value = resp.json().await.unwrap_or(Value::Null);
                        let semantic = body["components"]["semantic_search"]
                            .as_bool()
                            .unwrap_or(false);
                        mode_label = if semantic {
                            "hybrid".to_owned()
                        } else {
                            "fts_only".to_owned()
                        };
                    }
                    _ => {
                        ready_ok = false;
                        all_ok = false;
                    }
                }
                if let Some(tok) = token.as_deref() {
                    let auth_ok = http
                        .post(format!("{base}/w/{name}/mcp"))
                        .bearer_auth(tok)
                        .json(&json!({
                            "jsonrpc": "2.0",
                            "id": 1,
                            "method": "tools/list",
                            "params": {}
                        }))
                        .send()
                        .await
                        .is_ok_and(|r| r.status().is_success());
                    if !auth_ok {
                        ready_ok = false;
                        all_ok = false;
                    }
                }
            }

            let ws_ok = isolated && ready_ok;
            checks.push(json!({
                "name": format!("workspace:{name}"),
                "ok": ws_ok,
                "status": if ws_ok { mode_label } else { "error".to_owned() },
                "detail": json!({
                    "isolated_db": isolated,
                    "sync_dir_exists": sync_ok,
                    "ready": ready_ok,
                }),
            }));
        }
    }

    Ok(json!({
        "ok": all_ok,
        "checks": checks,
    }))
}

pub fn cmd_mirror(
    cmd: MirrorCmd,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
) -> Result<Value> {
    match cmd {
        MirrorCmd::Login(args) => cmd_mirror_login(args, cli_workspace, cli_config),
    }
}

fn cmd_mirror_login(
    args: MirrorLoginArgs,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
) -> Result<Value> {
    let config_path = resolve_config_path(cli_config)?;
    let mut cfg = load_config(&config_path)?;
    let data_dir = resolve_data_dir(Some(&cfg))?;

    let workspace = match cli_workspace {
        Some(ws) => ws.to_owned(),
        None => cfg
            .server
            .default_workspace
            .clone()
            .or_else(|| cfg.workspaces.keys().next().cloned())
            .context("no workspace specified and no default_workspace in config.toml")?,
    };
    validate_workspace_name(&workspace)?;
    let ws = cfg
        .workspaces
        .get_mut(&workspace)
        .with_context(|| format!("workspace `{workspace}` is not declared in config.toml"))?;

    let folder = args
        .folder
        .map(|f| f.trim().to_owned())
        .filter(|f| !f.is_empty())
        .unwrap_or_else(|| format!("Escurel/{workspace}"));
    let client_id = args
        .client_id
        .map(|c| c.trim().to_owned())
        .filter(|c| !c.is_empty());

    let sync = SyncSection {
        kind: args.provider.as_str().to_owned(),
        path: None,
        folder: Some(folder),
        mode: Some("peer".to_owned()),
        client_id,
    };

    let token_path = data_dir.join("oauth").join(format!("{workspace}.json"));
    if !args.dry_run {
        ws.sync = Some(sync.clone());
        save_config(&config_path, &cfg)?;
    }

    Ok(json!({
        "status": if args.dry_run { "dry_run" } else { "configured" },
        "workspace": workspace,
        "config_path": config_path.display().to_string(),
        "token_path": token_path.display().to_string(),
        "sync": sync,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_server_never_receives_local_bearer_token() {
        let dir = tempfile::TempDir::new().unwrap();
        let data_dir = dir.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let token_path = data_dir.join("token");
        std::fs::write(&token_path, "local-secret-bearer-token\n").unwrap();

        let cfg_path = dir.path().join("config.toml");
        std::fs::write(
            &cfg_path,
            format!(
                r#"
[server]
mode = "local"
data_dir = "{}"
listen_http = "127.0.0.1:8080"
default_workspace = "personal"

[workspaces.personal]
pack = "personal-kb"
"#,
                data_dir.display()
            ),
        )
        .unwrap();

        // Explicit remote --server must NEVER receive the local bearer token.
        let (url, tok) = resolve_client_target_parts(
            Some("https://escurel.example.com"),
            None,
            None,
            Some(&cfg_path),
        )
        .unwrap();
        assert_eq!(url, "https://escurel.example.com");
        assert_eq!(tok, "", "remote server must not receive local token");

        // Non-loopback HTTP URL must also never receive the local token.
        let (_, tok_lan) =
            resolve_client_target_parts(Some("http://10.0.0.5:8080"), None, None, Some(&cfg_path))
                .unwrap();
        assert_eq!(tok_lan, "", "LAN server must not receive local token");

        // Different loopback port not matching the local daemon must not receive it either.
        let (_, tok_other_port) =
            resolve_client_target_parts(Some("http://127.0.0.1:9999"), None, None, Some(&cfg_path))
                .unwrap();
        assert_eq!(
            tok_other_port, "",
            "unrelated loopback port must not receive local token"
        );

        // Default (cli_server = None) targeting local daemon DOES auto-load local token.
        let (local_url, local_tok) =
            resolve_client_target_parts(None, None, Some("personal"), Some(&cfg_path)).unwrap();
        assert_eq!(local_url, "http://127.0.0.1:8080/w/personal");
        assert_eq!(local_tok, "local-secret-bearer-token");

        // Explicit --server matching the local daemon URL also loads it.
        let (matched_url, matched_tok) = resolve_client_target_parts(
            Some("http://127.0.0.1:8080"),
            None,
            Some("personal"),
            Some(&cfg_path),
        )
        .unwrap();
        assert_eq!(matched_url, "http://127.0.0.1:8080/w/personal");
        assert_eq!(matched_tok, "local-secret-bearer-token");
    }

    #[tokio::test]
    async fn wait_for_unlock_bounded_bails_instead_of_looping_on_force() {
        let dir = tempfile::TempDir::new().unwrap();
        let lock_path = dir.path().join("server.lock");
        let file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(true)
            .open(&lock_path)
            .unwrap();
        file.try_lock().unwrap();
        std::fs::write(
            &lock_path,
            serde_json::to_string(&ServerLockInfo {
                pid: 99999,
                url: "http://127.0.0.1:8080".to_owned(),
                workspaces: vec!["personal".to_owned()],
                started_at: "2026-12-19T00:00:00Z".to_owned(),
            })
            .unwrap(),
        )
        .unwrap();

        let mut kills = 0usize;
        let err = wait_for_unlock_bounded(
            dir.path(),
            99999,
            true,
            Duration::from_millis(20),
            Duration::from_millis(30),
            |_| {
                kills += 1;
                Ok(())
            },
        )
        .await
        .unwrap_err();
        assert_eq!(kills, 1, "force kill must fire once, not loop forever");
        assert!(
            err.to_string().contains("still holds server.lock"),
            "unexpected error: {err}"
        );
        let _ = file.unlock();
    }
}
