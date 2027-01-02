//! Local multi-workspace lifecycle & configuration management (`escurel init`,
//! `workspace`, `up`, `down`, `status`, `doctor`).
//!
//! All state is stored in OS-local directories (`config.toml`, `token`,
//! `server.lock`, `workspaces/<name>/escurel.duckdb`), never inside any
//! synced folder.

use std::collections::BTreeMap;
use std::fs::OpenOptions;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand, ValueEnum};
use escurel_client::SecretString;
use escurel_local::config::{
    parse_allowed_models_csv, parse_runner_labels_csv, validate_allowed_model_entry,
    validate_runner_labels, validate_runner_model, validate_runner_name, validate_runner_section,
    validate_runner_thinking,
};
pub(crate) use escurel_local::{
    AuthSection, DEFAULT_LOCAL_LISTEN_HTTP, DetectedHarness, EmbeddingSection, LocalConfig,
    LocalInstanceLock, LockState, ProcessEnv, RunnerLockInfo, RunnerLockState, RunnerSection,
    ServerLockInfo, ServerSection, SyncSection, WorkspaceLayout, WorkspaceSection,
    WorkspaceSyncKind, default_token_path, detect_local_harnesses, generate_hex_token,
    inspect_lock, is_loopback_host, is_loopback_listen, paths_overlap, pick_free_runner_listen,
    process_non_empty_env as non_empty_env, runner_ledger_path, runner_lock_path, runner_log_path,
    server_log_path, validate_sync_section, verify_token_permissions, write_file_atomic,
    write_secret_0600, write_secret_0600_if_absent,
};
use escurel_storage::remote::device_oauth::StoredToken;
use serde_json::{Value, json};

use crate::backup::resolve_content_root;
use crate::output::{error_text, strip_ansi};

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
    /// HTTP loopback listen address (defaults to 127.0.0.1:8080, falling back to 127.0.0.1:18420-18499 if busy).
    #[arg(long)]
    pub listen: Option<String>,
    /// Explicitly opt in to binding a non-loopback address in local mode.
    #[arg(long)]
    pub allow_non_loopback: bool,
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
    #[value(alias = "graph")]
    Onedrive,
    #[value(alias = "drive")]
    Gdrive,
}

impl MirrorProviderArg {
    pub(crate) const fn as_str(self) -> &'static str {
        match self {
            Self::Onedrive => "onedrive",
            Self::Gdrive => "gdrive",
        }
    }

    pub(crate) const fn sync_kind(self) -> WorkspaceSyncKind {
        match self {
            Self::Onedrive => WorkspaceSyncKind::OneDrive,
            Self::Gdrive => WorkspaceSyncKind::GoogleDrive,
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
    /// OAuth 2.0 public client ID.
    #[arg(long)]
    pub client_id: Option<String>,
    /// Path to a file containing the OAuth 2.0 client secret (Google Drive desktop OAuth; keeps secrets off argv).
    #[arg(long)]
    pub client_secret_file: Option<PathBuf>,
    /// Optional human device label used in conflict copy filenames.
    #[arg(long)]
    pub device_name: Option<String>,
    /// Background sync polling interval in seconds (default: 30).
    #[arg(long)]
    pub sync_secs: Option<u64>,
    /// Optional OAuth 2.0 device authorization endpoint override (national clouds / tests).
    #[arg(long)]
    pub device_code_url: Option<String>,
    /// Optional OAuth 2.0 token endpoint override (national clouds / tests).
    #[arg(long)]
    pub token_url: Option<String>,
    /// Optional API base URL override (national clouds / tests).
    #[arg(long)]
    pub api_base: Option<String>,
    /// Preview changes without running OAuth or modifying `config.toml`.
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Args, Debug)]
pub struct DownArgs {
    /// Force kill (`SIGKILL` / `taskkill /F`) if graceful stop times out.
    #[arg(long)]
    pub force: bool,
}

#[derive(Subcommand, Debug)]
pub enum RunnerCmd {
    /// Start the opt-in local Solo `escurel-runner` daemon.
    Up(RunnerUpArgs),
    /// Stop the local Solo `escurel-runner` daemon.
    Down(RunnerDownArgs),
    /// Show local Solo `escurel-runner` status and detected harnesses.
    Status,
    /// Detect locally installed agent CLI harnesses (`claude`, `codex`, `gemini`, `agy`).
    Detect,
    /// Atomically update Solo `[runner]` profile settings in `config.toml`.
    Config(RunnerConfigArgs),
}

#[derive(Args, Debug)]
pub struct RunnerUpArgs {
    /// Default harness to execute (`claude`, `codex`, `gemini`, `agy`, `echo`).
    #[arg(long)]
    pub harness: Option<String>,
    /// Comma-separated allowed harnesses (defaults to default harness plus detected CLIs).
    #[arg(long)]
    pub allow_harness: Option<String>,
    /// Human-readable display name for this runner (e.g. `MacBook Air`).
    #[arg(long)]
    pub name: Option<String>,
    /// Default model override for the active default harness.
    #[arg(long)]
    pub model: Option<String>,
    /// Default thinking/reasoning level (`low`, `medium`, `high`, `max`).
    #[arg(long)]
    pub thinking: Option<String>,
    /// Comma-separated routing labels (e.g. `host:mac,tier:deep`).
    #[arg(long)]
    pub labels: Option<String>,
    /// Restrict runner to only explicitly pinned runs.
    #[arg(long, conflicts_with = "no_exclusive")]
    pub exclusive: bool,
    /// Override `config.toml` `exclusive = true` and allow auto-claiming matching work.
    #[arg(long, conflicts_with = "exclusive")]
    pub no_exclusive: bool,
    /// Comma-separated allowed models for overrides (defaults to `*` in Solo mode).
    #[arg(long)]
    pub allow_model: Option<String>,
    /// Loopback HTTP listen address (defaults to a free port in 127.0.0.1:18520-18599).
    #[arg(long)]
    pub listen: Option<String>,
    /// Path to the `escurel-runner` binary.
    #[arg(long, env = "ESCUREL_RUNNER_BIN")]
    pub runner_bin: Option<PathBuf>,
    /// Poll interval in seconds (default: 30).
    #[arg(long)]
    pub poll_interval_secs: Option<u64>,
    /// Seconds to wait for `/healthz` to return 200 OK.
    #[arg(long, default_value_t = 15)]
    pub timeout_secs: u64,
}

#[derive(Args, Debug, Default)]
pub struct RunnerConfigArgs {
    /// Human-readable display name for this runner (pass `""` to clear).
    #[arg(long)]
    pub name: Option<String>,
    /// Default harness to execute (`claude`, `codex`, `gemini`, `agy`, `echo`).
    #[arg(long)]
    pub harness: Option<String>,
    /// Comma-separated allowed harnesses (always includes default harness when set).
    #[arg(long)]
    pub allow_harness: Option<String>,
    /// Default model override for the active default harness (pass `""` to clear).
    #[arg(long)]
    pub model: Option<String>,
    /// Default thinking/reasoning level (`low`, `medium`, `high`, `max`; pass `""` or `default` to clear).
    #[arg(long)]
    pub thinking: Option<String>,
    /// Comma-separated routing labels (pass `""` to clear; rejects spaces and `runner:` / `ledger:` prefixes).
    #[arg(long)]
    pub labels: Option<String>,
    /// Restrict runner to only explicitly pinned runs.
    #[arg(long, conflicts_with = "no_exclusive")]
    pub exclusive: bool,
    /// Allow auto-claiming matching work (clears `exclusive`).
    #[arg(long, conflicts_with = "exclusive")]
    pub no_exclusive: bool,
    /// Comma-separated allowed models for overrides (`*` for any; pass `""` to clear to Solo default `*`).
    #[arg(long)]
    pub allow_model: Option<String>,
}

#[derive(Args, Debug)]
pub struct RunnerDownArgs {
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

#[derive(Args, Debug)]
pub struct UninstallArgs {
    /// Preview what would be removed and preserved without modifying anything.
    #[arg(long)]
    pub dry_run: bool,
    /// Confirm deletion of local configuration and OS app-data runtime files.
    #[arg(long)]
    pub yes: bool,
    /// Also delete configured `local_folder` workspace directories (e.g. `~/Escurel/<ws>/`).
    #[arg(long)]
    pub remove_workspaces: bool,
}

#[derive(Subcommand, Debug)]
pub enum EmbeddingCmd {
    /// Show the configured embedding provider and model from `config.toml`.
    Status,
    /// Set the embedding provider (and optional model override) in `config.toml`.
    Set(EmbeddingSetArgs),
}

#[derive(Args, Debug)]
pub struct EmbeddingSetArgs {
    /// Embedding provider preset (`zero`, `gemini`, `openai`, `openrouter`).
    #[arg(long, value_enum)]
    pub provider: ProviderArg,
    /// Optional embedding model override (omitting clears any previous override).
    #[arg(long)]
    pub model: Option<String>,
    /// Optional path to a file holding the provider API key (must live in OS app data, never inside `~/Escurel/`).
    #[arg(long)]
    pub api_key_file: Option<PathBuf>,
}

fn provider_api_key_env(provider: &str) -> Option<&'static str> {
    match provider {
        "gemini" => Some("GEMINI_API_KEY"),
        "openai" => Some("OPENAI_API_KEY"),
        "openrouter" => Some("OPENROUTER_API_KEY"),
        _ => None,
    }
}

fn default_config_path() -> Result<PathBuf> {
    escurel_local::default_config_path(&ProcessEnv).context(
        "cannot resolve config.toml path (set APPDATA/USERPROFILE on Windows or XDG_CONFIG_HOME/HOME on Unix)",
    )
}

fn default_data_dir() -> Result<PathBuf> {
    if cfg!(target_os = "macos") && non_empty_env("HOME").is_none() {
        bail!("cannot resolve HOME for escurel data dir");
    }
    if cfg!(target_os = "windows")
        && non_empty_env("LOCALAPPDATA").is_none()
        && non_empty_env("USERPROFILE").is_none()
    {
        bail!("cannot resolve LOCALAPPDATA or USERPROFILE for escurel data dir");
    }
    if !cfg!(any(target_os = "macos", target_os = "windows"))
        && non_empty_env("XDG_DATA_HOME").is_none()
        && non_empty_env("HOME").is_none()
    {
        bail!("cannot resolve XDG_DATA_HOME or HOME for escurel data dir");
    }
    Ok(escurel_local::default_data_dir(&ProcessEnv))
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

pub(crate) fn expand_tilde_path(raw: &str) -> PathBuf {
    expand_tilde(raw)
}

fn expand_tilde(raw: &str) -> PathBuf {
    escurel_local::expand_tilde(raw, &ProcessEnv)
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

pub(crate) fn validate_workspace_name(name: &str) -> Result<()> {
    escurel_local::validate_workspace_name(name).map_err(|e| anyhow::anyhow!(e))
}

pub(crate) fn create_dir_0700(path: &Path) -> Result<()> {
    escurel_local::create_dir_0700(path)
        .with_context(|| format!("create directory {}", path.display()))
}

fn ensure_local_token(path: &Path) -> Result<()> {
    if path.exists() {
        let existing = std::fs::read_to_string(path)
            .with_context(|| format!("read local token {}", path.display()))?;
        if !existing.trim().is_empty() {
            return Ok(());
        }
        // Existing file is empty; overwrite atomically.
        let token = generate_hex_token();
        return write_secret_0600(path, &format!("{token}\n"))
            .with_context(|| format!("write local token {}", path.display()));
    }
    let token = generate_hex_token();
    let _created = write_secret_0600_if_absent(path, &format!("{token}\n"))
        .with_context(|| format!("write local token {}", path.display()))?;
    Ok(())
}

fn resolve_default_sync_dir(explicit: Option<PathBuf>, workspace: &str) -> Option<PathBuf> {
    if explicit.is_some() {
        return explicit;
    }
    if non_empty_env("ESCUREL_DEFAULT_SYNC_DIR").as_deref() == Some("0") {
        return None;
    }
    escurel_local::default_workspace_sync_dir(&ProcessEnv, workspace)
}

pub(crate) fn ensure_visible_workspace_dirs(sync_dir: &Path) -> Result<()> {
    std::fs::create_dir_all(sync_dir.join("markdown"))
        .with_context(|| format!("create {}", sync_dir.join("markdown").display()))?;
    std::fs::create_dir_all(sync_dir.join("blobs"))
        .with_context(|| format!("create {}", sync_dir.join("blobs").display()))?;
    Ok(())
}

fn local_token_path(cfg: Option<&LocalConfig>, data_dir: &Path) -> PathBuf {
    if let Some(p) = non_empty_env("ESCUREL_LOCAL_TOKEN_FILE") {
        return expand_tilde(&p);
    }
    if let Some(p) = cfg.and_then(|c| c.auth.local_token_file.as_deref()) {
        return expand_tilde(p);
    }
    default_token_path(data_dir)
}

pub(crate) fn read_local_token(cfg: Option<&LocalConfig>, data_dir: &Path) -> Option<String> {
    let p = local_token_path(cfg, data_dir);
    let raw = std::fs::read_to_string(p).ok()?;
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x0800_0000;
#[cfg(windows)]
const CREATE_NEW_PROCESS_GROUP: u32 = 0x0000_0200;

pub(crate) fn configure_no_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

fn configure_detached_daemon(cmd: &mut Command) {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        cmd.process_group(0);
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        cmd.creation_flags(CREATE_NO_WINDOW | CREATE_NEW_PROCESS_GROUP);
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = cmd;
    }
}

#[cfg(not(unix))]
fn read_config_file_with_retry(path: &Path) -> std::io::Result<String> {
    const RETRY_ATTEMPTS: usize = 10;
    const RETRY_DELAY: Duration = Duration::from_millis(10);
    let mut attempt = 0;
    loop {
        match std::fs::read_to_string(path) {
            Ok(raw) => return Ok(raw),
            Err(err)
                if (err.kind() == std::io::ErrorKind::PermissionDenied
                    || matches!(err.raw_os_error(), Some(5 | 32 | 33)))
                    && attempt < RETRY_ATTEMPTS =>
            {
                attempt += 1;
                std::thread::sleep(RETRY_DELAY);
            }
            Err(err) => return Err(err),
        }
    }
}

pub(crate) fn load_config(path: &Path) -> Result<LocalConfig> {
    #[cfg(unix)]
    let raw = std::fs::read_to_string(path)
        .with_context(|| format!("cannot read {} (run `escurel init` first)", path.display()))?;
    #[cfg(not(unix))]
    let raw = read_config_file_with_retry(path)
        .with_context(|| format!("cannot read {} (run `escurel init` first)", path.display()))?;
    // The TOML error's own rendering quotes the offending line, which may hold a
    // credential: report the position and reason only.
    LocalConfig::from_toml_str(&raw).map_err(|e| {
        let at = e
            .span()
            .and_then(|s| raw.get(..s.start))
            .map(|before| {
                let line = before.matches('\n').count() + 1;
                let column = before.chars().rev().take_while(|c| *c != '\n').count() + 1;
                format!(" at line {line}, column {column}")
            })
            .unwrap_or_default();
        anyhow::anyhow!("TOML parse error{at}: {}", e.message())
            .context(format!("parse config {}", path.display()))
    })
}

/// HTTP client for the local daemon and runner. Loopback traffic carries the local
/// bearer token, so it must never go through an `HTTP_PROXY` from the environment.
pub(crate) fn loopback_http_client(timeout: Duration) -> reqwest::Result<reqwest::Client> {
    reqwest::Client::builder()
        .no_proxy()
        .timeout(timeout)
        .build()
}

/// The operation name when `server.lock` is held by an offline maintenance command
/// (`maintenance://restore`) instead of a daemon.
pub(crate) fn maintenance_operation(info: &ServerLockInfo) -> Option<&str> {
    info.url.strip_prefix("maintenance://")
}

pub(crate) fn refuse_during_maintenance(info: &ServerLockInfo) -> Result<()> {
    if let Some(op) = maintenance_operation(info) {
        bail!(
            "maintenance operation \"{op}\" in progress (pid={}) [{}]; retry once it has finished",
            info.pid,
            info.url
        );
    }
    Ok(())
}

/// Whether `name` (a process name or executable path) is the Solo runner.
fn is_runner_process_name(name: &str) -> bool {
    name.trim()
        .rsplit(['/', '\\'])
        .next()
        .is_some_and(|base| base.contains("escurel-runner"))
}

/// Whether `pid` is an `escurel-runner` process. `runner.lock` is a plain file, so
/// after a crash or reboot its PID may belong to any other process. When the
/// identity cannot be established, the answer is no: we must not signal it.
fn pid_is_runner(pid: u32) -> bool {
    #[cfg(target_os = "linux")]
    {
        let proc_dir = PathBuf::from(format!("/proc/{pid}"));
        if let Ok(comm) = std::fs::read_to_string(proc_dir.join("comm")) {
            let argv = std::fs::read(proc_dir.join("cmdline")).unwrap_or_default();
            let argv0 = argv.split(|b| *b == 0).next().unwrap_or_default();
            return is_runner_process_name(&comm)
                || is_runner_process_name(&String::from_utf8_lossy(argv0));
        }
    }
    let output = if cfg!(windows) {
        let mut cmd = Command::new("tasklist");
        cmd.args(["/FI", &format!("PID eq {pid}"), "/NH"]);
        configure_no_window(&mut cmd);
        cmd.output()
    } else {
        Command::new("ps")
            .args(["-p", &pid.to_string(), "-o", "comm="])
            .output()
    };
    output.is_ok_and(|o| {
        o.status.success() && is_runner_process_name(&String::from_utf8_lossy(&o.stdout))
    })
}

/// [`escurel_local::inspect_runner_lock`] plus the identity check: a live PID that
/// is not an `escurel-runner` is a stale lock.
pub(crate) fn inspect_runner_lock(data_dir: &Path) -> RunnerLockState {
    match escurel_local::inspect_runner_lock(data_dir) {
        RunnerLockState::Running(info) if !pid_is_runner(info.pid) => {
            RunnerLockState::Stale(Some(info))
        }
        state => state,
    }
}

pub(crate) fn save_config(path: &Path, cfg: &LocalConfig) -> Result<()> {
    let body = cfg.to_toml_pretty().context("serialize config.toml")?;
    write_file_atomic(path, body.as_bytes()).with_context(|| format!("save {}", path.display()))?;
    Ok(())
}

pub(crate) fn find_server_binary(explicit: Option<&Path>) -> Result<PathBuf> {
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

pub(crate) fn find_runner_binary(explicit: Option<&Path>) -> Result<PathBuf> {
    if let Some(p) = explicit {
        if p.exists() {
            return Ok(p.to_path_buf());
        }
        bail!("escurel-runner binary not found at {}", p.display());
    }
    if let Some(p) = non_empty_env("ESCUREL_RUNNER_BIN") {
        let pb = PathBuf::from(p);
        if pb.exists() {
            return Ok(pb);
        }
        bail!("ESCUREL_RUNNER_BIN does not exist: {}", pb.display());
    }
    let exe_name = if cfg!(windows) {
        "escurel-runner.exe"
    } else {
        "escurel-runner"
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
    bail!("could not locate `escurel-runner` next to `escurel` or on PATH (pass --runner-bin)")
}

fn solo_runner_hostname() -> String {
    for key in ["HOSTNAME", "COMPUTERNAME"] {
        if let Some(val) = non_empty_env(key) {
            return val;
        }
    }
    let mut host_cmd = Command::new("hostname");
    configure_no_window(&mut host_cmd);
    if let Ok(out) = host_cmd.output()
        && out.status.success()
    {
        let h = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        if !h.is_empty() {
            return h;
        }
    }
    "local".to_owned()
}

fn find_echo_harness_binary(
    env_override: Option<&std::ffi::OsStr>,
    current_exe: Option<&Path>,
    runner_bin: Option<&Path>,
    path_var: Option<&std::ffi::OsStr>,
) -> Option<PathBuf> {
    if let Some(raw) = env_override
        && !raw.is_empty()
    {
        let p = PathBuf::from(raw);
        if p.is_file() {
            return Some(p);
        }
    }
    let exe_name = if cfg!(windows) {
        "escurel-echo-harness.exe"
    } else {
        "escurel-echo-harness"
    };
    for anchor in [current_exe, runner_bin].into_iter().flatten() {
        if let Some(dir) = anchor.parent() {
            let sibling = dir.join(exe_name);
            if sibling.is_file() {
                return Some(sibling);
            }
            if let Some(parent) = dir.parent() {
                let up = parent.join(exe_name);
                if up.is_file() {
                    return Some(up);
                }
            }
        }
    }
    if let Some(raw_path) = path_var {
        for dir in std::env::split_paths(raw_path) {
            let cand = dir.join(exe_name);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    None
}

fn find_on_path_or_dirs(
    name: &str,
    path_var: Option<&std::ffi::OsStr>,
    extra_dirs: &[PathBuf],
) -> Option<PathBuf> {
    let candidates: Vec<String> = if cfg!(windows) {
        vec![
            format!("{name}.exe"),
            format!("{name}.cmd"),
            name.to_owned(),
        ]
    } else {
        vec![name.to_owned()]
    };
    let mut dirs = Vec::new();
    if let Some(raw_path) = path_var {
        for dir in std::env::split_paths(raw_path) {
            if !dir.as_os_str().is_empty() && !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
    }
    for dir in extra_dirs {
        if !dir.as_os_str().is_empty() && !dirs.contains(dir) {
            dirs.push(dir.clone());
        }
    }
    for dir in dirs {
        for cand in &candidates {
            let p = dir.join(cand);
            if p.is_file() {
                return Some(p);
            }
        }
    }
    None
}

fn detect_harnesses_with_builtins(
    mut found: Vec<DetectedHarness>,
    env_echo: Option<&std::ffi::OsStr>,
    current_exe: Option<&Path>,
    runner_bin: Option<&Path>,
    path_var: Option<&std::ffi::OsStr>,
    extra_dirs: &[PathBuf],
) -> Vec<DetectedHarness> {
    if !found.iter().any(|h| h.name == "pi")
        && let Some(path) = find_on_path_or_dirs("pi", path_var, extra_dirs)
    {
        found.push(DetectedHarness {
            name: "pi".to_owned(),
            path,
        });
    }
    if !found.iter().any(|h| h.name == "echo")
        && let Some(path) = find_echo_harness_binary(env_echo, current_exe, runner_bin, path_var)
    {
        found.push(DetectedHarness {
            name: "echo".to_owned(),
            path,
        });
    }
    found
}

/// Every harness installed on this machine, as `runner detect`, `runner status` and
/// `runner up` see it. `runner_bin` locates the echo harness shipped next to it.
fn detect_runner_harnesses(runner_bin: Option<&Path>) -> Vec<DetectedHarness> {
    let base = detect_local_harnesses();
    let env_echo = std::env::var_os("ESCUREL_ECHO_HARNESS_BIN");
    let current_exe = std::env::current_exe().ok();
    let runner_bin = runner_bin
        .map(Path::to_path_buf)
        .or_else(|| find_runner_binary(None).ok());
    let path_var = std::env::var_os("PATH");
    let mut extra_dirs = Vec::new();
    if let Some(home) = non_empty_env("HOME").map(PathBuf::from) {
        extra_dirs.push(home.join(".local").join("bin"));
        extra_dirs.push(home.join(".npm-global").join("bin"));
        extra_dirs.push(home.join(".cargo").join("bin"));
    }
    if cfg!(target_os = "macos") {
        extra_dirs.push(PathBuf::from("/opt/homebrew/bin"));
    }
    if !cfg!(windows) {
        extra_dirs.push(PathBuf::from("/usr/local/bin"));
    }
    detect_harnesses_with_builtins(
        base,
        env_echo.as_deref(),
        current_exe.as_deref(),
        runner_bin.as_deref(),
        path_var.as_deref(),
        &extra_dirs,
    )
}

/// Whether `runner up` may choose `name` without being asked to. `gemini` is an API
/// client that needs its key whatever CLI is installed; the runner has no `pi`
/// adapter and refuses to start with it; `echo` writes stand-in content, so it is
/// only the last-resort default.
fn harness_auto_selectable(name: &str, has_gemini_key: bool) -> bool {
    match name {
        "gemini" => has_gemini_key,
        "pi" | "echo" => false,
        _ => true,
    }
}

#[cfg(target_os = "macos")]
const RUNNER_LAUNCHD_LABEL: &str = "io.escurel.runner";

#[cfg(target_os = "macos")]
fn runner_plist_path(data_dir: &Path) -> PathBuf {
    data_dir.join(format!("{RUNNER_LAUNCHD_LABEL}.plist"))
}

#[cfg(any(target_os = "macos", test))]
fn escape_xml(raw: &str) -> String {
    raw.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(any(unix, test))]
fn enriched_runner_path_for(current: Option<&str>, home: Option<&str>, is_macos: bool) -> String {
    let mut parts: Vec<String> = Vec::new();
    if let Some(cur) = current {
        for entry in cur.split(':') {
            let trimmed = entry.trim();
            if !trimmed.is_empty() && !parts.iter().any(|p| p == trimmed) {
                parts.push(trimmed.to_owned());
            }
        }
    }
    let mut extras: Vec<String> = Vec::new();
    if is_macos {
        extras.push("/opt/homebrew/bin".to_owned());
    }
    extras.push("/usr/local/bin".to_owned());
    if let Some(h) = home.map(str::trim).filter(|s| !s.is_empty()) {
        let base = h.trim_end_matches('/');
        extras.push(format!("{base}/.local/bin"));
        extras.push(format!("{base}/.npm-global/bin"));
        extras.push(format!("{base}/.cargo/bin"));
    }
    for extra in extras {
        if !parts.iter().any(|p| p == &extra) {
            parts.push(extra);
        }
    }
    parts.join(":")
}

#[cfg(unix)]
fn enriched_runner_path() -> String {
    let cur = std::env::var("PATH").ok();
    let home = std::env::var("HOME").ok();
    enriched_runner_path_for(cur.as_deref(), home.as_deref(), cfg!(target_os = "macos"))
}

#[cfg(any(target_os = "macos", test))]
fn render_runner_launchd_plist(
    label: &str,
    runner_bin: &Path,
    log_path: &Path,
    env_vars: &[(String, String)],
) -> String {
    let mut env_xml = String::new();
    for (k, v) in env_vars {
        env_xml.push_str(&format!(
            "        <key>{}</key>\n        <string>{}</string>\n",
            escape_xml(k),
            escape_xml(v)
        ));
    }
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{label}</string>
    <key>LimitLoadToSessionType</key>
    <string>Aqua</string>
    <key>ProgramArguments</key>
    <array>
        <string>{bin}</string>
    </array>
    <key>EnvironmentVariables</key>
    <dict>
{env_xml}    </dict>
    <key>StandardOutPath</key>
    <string>{log}</string>
    <key>StandardErrorPath</key>
    <string>{log}</string>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <false/>
</dict>
</plist>
"#,
        label = escape_xml(label),
        bin = escape_xml(&runner_bin.to_string_lossy()),
        log = escape_xml(&log_path.to_string_lossy()),
        env_xml = env_xml,
    )
}

#[cfg(any(target_os = "macos", test))]
fn parse_launchctl_service_pid(stdout: &str) -> Option<u32> {
    for line in stdout.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("pid =") {
            let digits = rest.split_whitespace().next()?;
            if let Ok(pid) = digits.parse::<u32>()
                && pid > 0
            {
                return Some(pid);
            }
        }
    }
    None
}

#[cfg(any(target_os = "macos", test))]
fn parse_launchctl_kickstart_pid(stdout: &str) -> Option<u32> {
    for line in stdout.lines() {
        let trimmed = line.trim();
        let lower = trimmed.to_ascii_lowercase();
        if let Some(rest) = lower.strip_prefix("service spawned with pid:") {
            let digits = rest.split_whitespace().next()?;
            if let Ok(pid) = digits.parse::<u32>()
                && pid > 0
            {
                return Some(pid);
            }
        } else if let Some(rest) = lower.strip_prefix("pid =") {
            let digits = rest.split_whitespace().next()?;
            if let Ok(pid) = digits.parse::<u32>()
                && pid > 0
            {
                return Some(pid);
            }
        } else if !trimmed.is_empty()
            && trimmed.chars().all(|c| c.is_ascii_digit())
            && let Ok(pid) = trimmed.parse::<u32>()
            && pid > 0
        {
            return Some(pid);
        }
    }
    None
}

#[cfg(any(target_os = "macos", test))]
fn parse_launchctl_service_summary(stdout: &str) -> Option<String> {
    let mut parts = Vec::new();
    for line in stdout.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("state =") || trimmed.starts_with("last exit code =") {
            parts.push(trimmed);
        }
    }
    (!parts.is_empty()).then(|| parts.join("; "))
}

#[cfg(target_os = "macos")]
fn macos_session_name() -> Option<String> {
    let out = Command::new("launchctl")
        .arg("managername")
        .stdin(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .filter(|s| !s.is_empty())
}

#[cfg(not(target_os = "macos"))]
fn macos_session_name() -> Option<String> {
    None
}

#[cfg(target_os = "macos")]
fn macos_uid() -> Option<String> {
    let out = Command::new("id")
        .arg("-u")
        .stdin(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| String::from_utf8_lossy(&out.stdout).trim().to_owned())
        .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()))
}

#[cfg(target_os = "macos")]
fn macos_gui_domain_available(uid: &str) -> bool {
    Command::new("launchctl")
        .args(["print", &format!("gui/{uid}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(target_os = "macos")]
fn launchctl_bootout(uid: &str, label: &str) {
    let _ = Command::new("launchctl")
        .args(["bootout", &format!("gui/{uid}/{label}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(target_os = "macos")]
fn launchctl_service_loaded(uid: &str, label: &str) -> bool {
    Command::new("launchctl")
        .args(["print", &format!("gui/{uid}/{label}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status()
        .is_ok_and(|s| s.success())
}

#[cfg(target_os = "macos")]
async fn launchctl_bootout_and_wait(uid: &str, label: &str) {
    launchctl_bootout(uid, label);
    for _ in 0..20 {
        if !launchctl_service_loaded(uid, label) {
            return;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[cfg(target_os = "macos")]
fn launchctl_enable(uid: &str, label: &str) {
    let _ = Command::new("launchctl")
        .args(["enable", &format!("gui/{uid}/{label}")])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
}

#[cfg(target_os = "macos")]
fn launchctl_service_pid(uid: &str, label: &str) -> Option<u32> {
    let out = Command::new("launchctl")
        .args(["print", &format!("gui/{uid}/{label}")])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| parse_launchctl_service_pid(&String::from_utf8_lossy(&out.stdout)))
        .flatten()
}

#[cfg(target_os = "macos")]
fn launchctl_service_summary(uid: &str, label: &str) -> Option<String> {
    let out = Command::new("launchctl")
        .args(["print", &format!("gui/{uid}/{label}")])
        .stdin(Stdio::null())
        .output()
        .ok()?;
    out.status
        .success()
        .then(|| parse_launchctl_service_summary(&String::from_utf8_lossy(&out.stdout)))
        .flatten()
}

#[cfg(target_os = "macos")]
async fn launchctl_bootstrap_and_kickstart(
    uid: &str,
    label: &str,
    plist_path: &Path,
) -> Result<(Option<u32>, Option<String>), String> {
    launchctl_bootout_and_wait(uid, label).await;
    launchctl_enable(uid, label);

    let domain = format!("gui/{uid}");
    let plist_arg = plist_path.to_string_lossy().into_owned();
    let mut last_err = String::new();
    let mut bootstrapped = false;
    for attempt in 0..3 {
        let out = Command::new("launchctl")
            .args(["bootstrap", &domain, &plist_arg])
            .stdin(Stdio::null())
            .output();
        match out {
            Ok(output) if output.status.success() => {
                bootstrapped = true;
                break;
            }
            Ok(output) => {
                let stderr = strip_ansi(String::from_utf8_lossy(&output.stderr).trim());
                let stdout = strip_ansi(String::from_utf8_lossy(&output.stdout).trim());
                let detail = if !stderr.is_empty() { stderr } else { stdout };
                last_err = if detail.is_empty() {
                    format!("launchctl bootstrap exited with {}", output.status)
                } else {
                    format!("launchctl bootstrap failed ({}): {detail}", output.status)
                };
            }
            Err(err) => {
                last_err = format!("failed to run launchctl bootstrap: {err}");
            }
        }
        if attempt < 2 {
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
    }
    if !bootstrapped {
        return Err(last_err);
    }

    // Do NOT pass `-k` here so an already-started RunAtLoad service on an awake
    // display is left untouched, while a pending-spawn service in on-demand-only
    // mode starts immediately.
    let target = format!("gui/{uid}/{label}");
    match Command::new("launchctl")
        .args(["kickstart", "-p", &target])
        .stdin(Stdio::null())
        .output()
    {
        Ok(output) => {
            let stdout = String::from_utf8_lossy(&output.stdout);
            let kickstart_pid = parse_launchctl_kickstart_pid(&stdout);
            let kickstart_note = if output.status.success() {
                None
            } else {
                let stderr = strip_ansi(String::from_utf8_lossy(&output.stderr).trim());
                if stderr.is_empty() {
                    Some(format!("launchctl kickstart exited with {}", output.status))
                } else {
                    Some(format!(
                        "launchctl kickstart failed ({}): {stderr}",
                        output.status
                    ))
                }
            };
            Ok((kickstart_pid, kickstart_note))
        }
        Err(err) => Ok((
            None,
            Some(format!("failed to run launchctl kickstart: {err}")),
        )),
    }
}

#[cfg(target_os = "macos")]
async fn cleanup_macos_runner_launchd(data_dir: &Path, label_hint: Option<&str>) {
    let plist_path = runner_plist_path(data_dir);
    if label_hint.is_some() || plist_path.exists() {
        let label = label_hint.unwrap_or(RUNNER_LAUNCHD_LABEL);
        if let Some(uid) = macos_uid() {
            launchctl_bootout_and_wait(&uid, label).await;
        }
        let _ = std::fs::remove_file(&plist_path);
    }
}

fn runner_status_json(cfg: Option<&LocalConfig>, data_dir: &Path) -> Value {
    let detected = detect_runner_harnesses(None);
    let lock = inspect_runner_lock(data_dir);
    let log_file = runner_log_path(data_dir).display().to_string();
    let hostname = solo_runner_hostname();
    let cfg_allowed_models = cfg.and_then(|c| c.runner.allowed_models.clone());
    match lock {
        RunnerLockState::Running(info) => {
            let ledger = runner_ledger_path(data_dir, &info.workspace)
                .display()
                .to_string();
            let session_warning = info
                .macos_session
                .as_deref()
                .filter(|s| *s != "Aqua")
                .map(|_| {
                    "Runner was started in a background/SSH session; macOS Keychain credentials (such as Claude Code login) may be unavailable. Restart the runner from Escurel.app or a local GUI Terminal."
                });
            let mut out = json!({
                "running": true,
                "stale_lock": false,
                "pid": info.pid,
                "url": info.url,
                "workspace": info.workspace,
                "name": info.name,
                "hostname": hostname,
                "default_harness": info.default_harness,
                "allowed_harnesses": info.allowed_harnesses,
                "default_model": info.default_model,
                "default_thinking": info.default_thinking,
                "allowed_models": cfg_allowed_models,
                "labels": info.labels,
                "exclusive": info.exclusive,
                "runner_id": info.runner_id,
                "started_at": info.started_at,
                "log_file": log_file,
                "ledger_path": ledger,
                "detected_harnesses": detected,
            });
            if let Some(session) = info.macos_session {
                out["macos_session"] = json!(session);
            }
            if let Some(warn) = session_warning {
                out["session_warning"] = json!(warn);
            }
            out
        }
        RunnerLockState::Stale(info) => {
            let ws = info
                .as_ref()
                .map(|i| i.workspace.clone())
                .or_else(|| cfg.and_then(|c| c.runner.workspace.clone()))
                .or_else(|| cfg.and_then(|c| c.server.default_workspace.clone()));
            let ledger = ws
                .as_deref()
                .map(|w| runner_ledger_path(data_dir, w).display().to_string());
            let labels = info
                .as_ref()
                .map(|i| i.labels.clone())
                .filter(|l| !l.is_empty())
                .or_else(|| cfg.and_then(|c| c.runner.labels.clone()))
                .unwrap_or_default();
            json!({
                "running": false,
                "stale_lock": true,
                "pid": Value::Null,
                "url": Value::Null,
                "workspace": ws,
                "name": info.as_ref().and_then(|i| i.name.clone()).or_else(|| cfg.and_then(|c| c.runner.name.clone())),
                "hostname": hostname,
                "default_harness": info.as_ref().map(|i| i.default_harness.clone()).or_else(|| cfg.and_then(|c| c.runner.default_harness.clone())),
                "allowed_harnesses": info.as_ref().map(|i| i.allowed_harnesses.clone()).or_else(|| cfg.and_then(|c| c.runner.allowed_harnesses.clone())).unwrap_or_default(),
                "default_model": info.as_ref().and_then(|i| i.default_model.clone()).or_else(|| cfg.and_then(|c| c.runner.default_model.clone())),
                "default_thinking": info.as_ref().and_then(|i| i.default_thinking.clone()).or_else(|| cfg.and_then(|c| c.runner.default_thinking.clone())),
                "allowed_models": cfg_allowed_models,
                "labels": labels,
                "exclusive": info.as_ref().map(|i| i.exclusive).or_else(|| cfg.and_then(|c| c.runner.exclusive)).unwrap_or(false),
                "runner_id": info.as_ref().map(|i| i.runner_id.clone()),
                "started_at": info.as_ref().map(|i| i.started_at.clone()),
                "log_file": log_file,
                "ledger_path": ledger,
                "detected_harnesses": detected,
            })
        }
        RunnerLockState::NotRunning => {
            let ws = cfg
                .and_then(|c| c.runner.workspace.clone())
                .or_else(|| cfg.and_then(|c| c.server.default_workspace.clone()));
            let ledger = ws
                .as_deref()
                .map(|w| runner_ledger_path(data_dir, w).display().to_string());
            json!({
                "running": false,
                "stale_lock": false,
                "pid": Value::Null,
                "url": Value::Null,
                "workspace": ws,
                "name": cfg.and_then(|c| c.runner.name.clone()),
                "hostname": hostname,
                "default_harness": cfg.and_then(|c| c.runner.default_harness.clone()),
                "allowed_harnesses": cfg.and_then(|c| c.runner.allowed_harnesses.clone()).unwrap_or_default(),
                "default_model": cfg.and_then(|c| c.runner.default_model.clone()),
                "default_thinking": cfg.and_then(|c| c.runner.default_thinking.clone()),
                "allowed_models": cfg_allowed_models,
                "labels": cfg.and_then(|c| c.runner.labels.clone()).unwrap_or_default(),
                "exclusive": cfg.and_then(|c| c.runner.exclusive).unwrap_or(false),
                "runner_id": Value::Null,
                "started_at": Value::Null,
                "log_file": log_file,
                "ledger_path": ledger,
                "detected_harnesses": detected,
            })
        }
    }
}

pub(crate) async fn stop_runner_if_running(data_dir: &Path, force: bool) -> Result<Value> {
    let lock_path = runner_lock_path(data_dir);
    let info = match inspect_runner_lock(data_dir) {
        RunnerLockState::NotRunning => {
            #[cfg(target_os = "macos")]
            cleanup_macos_runner_launchd(data_dir, None).await;
            return Ok(json!({
                "status": "stopped",
                "was_running": false,
            }));
        }
        RunnerLockState::Stale(stale_info) => {
            let _ = std::fs::remove_file(&lock_path);
            #[cfg(target_os = "macos")]
            cleanup_macos_runner_launchd(
                data_dir,
                stale_info.as_ref().and_then(|i| i.launchd_label.as_deref()),
            )
            .await;
            #[cfg(not(target_os = "macos"))]
            let _ = stale_info;
            return Ok(json!({
                "status": "stopped",
                "was_running": false,
                "stale_lock_removed": true,
            }));
        }
        RunnerLockState::Running(info) => info,
    };

    if info.pid > 0 {
        let fallback_force = cfg!(windows);
        let _ = stop_pid(info.pid, fallback_force);
        let graceful_deadline = Instant::now() + Duration::from_secs(8);
        let mut exited = false;
        while Instant::now() < graceful_deadline {
            if !matches!(inspect_runner_lock(data_dir), RunnerLockState::Running(_)) {
                exited = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }

        if !exited {
            if !force {
                bail!(
                    "escurel-runner (pid={}) did not exit within 8s; retry with `--force`",
                    info.pid
                );
            }
            let _ = stop_pid(info.pid, true);
            let force_deadline = Instant::now() + Duration::from_secs(5);
            while Instant::now() < force_deadline {
                if !matches!(inspect_runner_lock(data_dir), RunnerLockState::Running(_)) {
                    exited = true;
                    break;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            if !exited {
                bail!(
                    "escurel-runner (pid={}) is still running after --force kill",
                    info.pid
                );
            }
        }
    }

    let _ = std::fs::remove_file(&lock_path);
    #[cfg(target_os = "macos")]
    cleanup_macos_runner_launchd(data_dir, info.launchd_label.as_deref()).await;
    Ok(json!({
        "status": "stopped",
        "was_running": true,
        "pid": info.pid,
        "url": info.url,
        "workspace": info.workspace,
    }))
}

fn push_unique_harness(list: &mut Vec<String>, name: &str) {
    let trimmed = name.trim().to_ascii_lowercase();
    if !trimmed.is_empty() && !list.iter().any(|h| h == &trimmed) {
        list.push(trimmed);
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct ResolvedRunnerProfile {
    name: Option<String>,
    default_model: Option<String>,
    default_thinking: Option<String>,
    allowed_models: Vec<String>,
    labels: Vec<String>,
    exclusive: bool,
}

fn runner_harness_model_env_var(harness: &str) -> Option<&'static str> {
    match harness.trim().to_ascii_lowercase().as_str() {
        "claude" => Some("ESCUREL_RUNNER_CLAUDE_MODEL"),
        "codex" => Some("ESCUREL_RUNNER_CODEX_MODEL"),
        "agy" => Some("ESCUREL_RUNNER_AGY_MODEL"),
        "gemini" | "gemini-vertex" => Some("ESCUREL_RUNNER_GEMINI_MODEL"),
        "muse" => Some("ESCUREL_RUNNER_MUSE_MODEL"),
        "alibaba" => Some("ESCUREL_RUNNER_ALIBABA_MODEL"),
        "hetzner" => Some("ESCUREL_RUNNER_HETZNER_MODEL"),
        "openai" | "openai-compatible" => Some("ESCUREL_RUNNER_OPENAI_MODEL"),
        _ => None,
    }
}

fn resolve_solo_runner_profile(
    args: &RunnerUpArgs,
    runner_cfg: &RunnerSection,
    _default_harness: &str,
) -> Result<ResolvedRunnerProfile> {
    let name = match args.name.as_deref() {
        Some(raw) if raw.trim().is_empty() => None,
        Some(raw) => Some(validate_runner_name(raw).map_err(|e| anyhow::anyhow!(e))?),
        None => match runner_cfg.name.as_deref() {
            Some(raw) if !raw.trim().is_empty() => {
                Some(validate_runner_name(raw).map_err(|e| anyhow::anyhow!(e))?)
            }
            _ => None,
        },
    };
    let default_model = match args.model.as_deref() {
        Some(raw) if raw.trim().is_empty() => None,
        Some(raw) => Some(validate_runner_model(raw).map_err(|e| anyhow::anyhow!(e))?),
        None => match runner_cfg.default_model.as_deref() {
            Some(raw) if !raw.trim().is_empty() => {
                Some(validate_runner_model(raw).map_err(|e| anyhow::anyhow!(e))?)
            }
            _ => None,
        },
    };
    let default_thinking = match args.thinking.as_deref() {
        Some(raw) if raw.trim().is_empty() => None,
        Some(raw) => Some(validate_runner_thinking(raw).map_err(|e| anyhow::anyhow!(e))?),
        None => match runner_cfg.default_thinking.as_deref() {
            Some(raw) if !raw.trim().is_empty() => {
                Some(validate_runner_thinking(raw).map_err(|e| anyhow::anyhow!(e))?)
            }
            _ => None,
        },
    };
    let labels = match args.labels.as_deref() {
        Some(csv) => parse_runner_labels_csv(csv).map_err(|e| anyhow::anyhow!(e))?,
        None => match runner_cfg.labels.as_ref() {
            Some(list) => validate_runner_labels(list).map_err(|e| anyhow::anyhow!(e))?,
            None => Vec::new(),
        },
    };
    let exclusive = if args.exclusive {
        true
    } else if args.no_exclusive {
        false
    } else {
        runner_cfg.exclusive.unwrap_or(false)
    };
    let allowed_models = match args.allow_model.as_deref() {
        Some(csv) => parse_allowed_models_csv(csv).map_err(|e| anyhow::anyhow!(e))?,
        None => match runner_cfg.allowed_models.as_ref() {
            Some(list) => {
                let mut out = Vec::new();
                for item in list {
                    let valid =
                        validate_allowed_model_entry(item).map_err(|e| anyhow::anyhow!(e))?;
                    if !out.iter().any(|existing| existing == &valid) {
                        out.push(valid);
                    }
                }
                out
            }
            None => vec!["*".to_owned()],
        },
    };

    Ok(ResolvedRunnerProfile {
        name,
        default_model,
        default_thinking,
        allowed_models,
        labels,
        exclusive,
    })
}

fn append_runner_profile_env(
    runner_env: &mut Vec<(String, String)>,
    default_harness: &str,
    profile: &ResolvedRunnerProfile,
) {
    if let Some(ref name) = profile.name {
        runner_env.push(("ESCUREL_RUNNER_NAME".to_owned(), name.clone()));
    }
    if let Some(ref model) = profile.default_model
        && let Some(env_key) = runner_harness_model_env_var(default_harness)
    {
        runner_env.push((env_key.to_owned(), model.clone()));
    }
    if let Some(ref thinking) = profile.default_thinking {
        runner_env.push(("ESCUREL_RUNNER_THINKING".to_owned(), thinking.clone()));
    }
    if !profile.labels.is_empty() {
        runner_env.push(("ESCUREL_RUNNER_LABELS".to_owned(), profile.labels.join(",")));
    }
    runner_env.push((
        "ESCUREL_RUNNER_EXCLUSIVE".to_owned(),
        if profile.exclusive { "true" } else { "false" }.to_owned(),
    ));
    runner_env.push((
        "ESCUREL_RUNNER_MODEL_ALLOW".to_owned(),
        profile.allowed_models.join(","),
    ));
}

fn validate_harness_token(raw: &str) -> Result<String> {
    let trimmed = raw.trim().to_ascii_lowercase();
    if trimmed.is_empty()
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
    {
        bail!("invalid harness name `{}`", raw.trim());
    }
    Ok(trimmed)
}

fn cmd_runner_config(args: RunnerConfigArgs, cli_config: Option<&Path>) -> Result<Value> {
    let config_path = resolve_config_path(cli_config)?;
    let mut cfg = load_config(&config_path)?;
    let data_dir = resolve_data_dir(Some(&cfg))?;
    let previous = cfg.runner.clone();

    if let Some(raw_name) = args.name.as_deref() {
        if raw_name.trim().is_empty() {
            cfg.runner.name = None;
        } else {
            cfg.runner.name = Some(validate_runner_name(raw_name).map_err(|e| anyhow::anyhow!(e))?);
        }
    }

    if let Some(raw_harness) = args.harness.as_deref() {
        let valid = validate_harness_token(raw_harness)?;
        cfg.runner.default_harness = Some(valid);
    }

    if let Some(raw_allowed) = args.allow_harness.as_deref() {
        let mut allowed = Vec::new();
        for part in raw_allowed
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            let valid = validate_harness_token(part)?;
            push_unique_harness(&mut allowed, &valid);
        }
        if let Some(def) = cfg.runner.default_harness.as_deref() {
            push_unique_harness(&mut allowed, def);
        }
        cfg.runner.allowed_harnesses = (!allowed.is_empty()).then_some(allowed);
    } else if let Some(def) = cfg.runner.default_harness.as_deref()
        && let Some(ref mut allowed) = cfg.runner.allowed_harnesses
    {
        push_unique_harness(allowed, def);
    }

    if let Some(raw_model) = args.model.as_deref() {
        if raw_model.trim().is_empty() {
            cfg.runner.default_model = None;
        } else {
            cfg.runner.default_model =
                Some(validate_runner_model(raw_model).map_err(|e| anyhow::anyhow!(e))?);
        }
    }

    if let Some(raw_thinking) = args.thinking.as_deref() {
        let trimmed = raw_thinking.trim();
        if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("default") {
            cfg.runner.default_thinking = None;
        } else {
            cfg.runner.default_thinking =
                Some(validate_runner_thinking(trimmed).map_err(|e| anyhow::anyhow!(e))?);
        }
    }

    if let Some(raw_labels) = args.labels.as_deref() {
        let parsed = parse_runner_labels_csv(raw_labels).map_err(|e| anyhow::anyhow!(e))?;
        cfg.runner.labels = (!parsed.is_empty()).then_some(parsed);
    }

    if args.exclusive {
        cfg.runner.exclusive = Some(true);
    } else if args.no_exclusive {
        cfg.runner.exclusive = None;
    }

    if let Some(raw_allow_models) = args.allow_model.as_deref() {
        let parsed = parse_allowed_models_csv(raw_allow_models).map_err(|e| anyhow::anyhow!(e))?;
        cfg.runner.allowed_models = (!parsed.is_empty()).then_some(parsed);
    }

    validate_runner_section(&cfg.runner).map_err(|e| anyhow::anyhow!(e))?;

    let changed = cfg.runner != previous;
    if changed {
        save_config(&config_path, &cfg)?;
    }

    let running = matches!(inspect_runner_lock(&data_dir), RunnerLockState::Running(_));
    Ok(json!({
        "status": if changed { "updated" } else { "unchanged" },
        "config_path": config_path.display().to_string(),
        "restart_required": changed && running,
        "name": cfg.runner.name,
        "default_harness": cfg.runner.default_harness,
        "allowed_harnesses": cfg.runner.allowed_harnesses.clone().unwrap_or_default(),
        "default_model": cfg.runner.default_model,
        "default_thinking": cfg.runner.default_thinking,
        "allowed_models": cfg.runner.allowed_models,
        "labels": cfg.runner.labels.clone().unwrap_or_default(),
        "exclusive": cfg.runner.exclusive.unwrap_or(false),
    }))
}

pub async fn cmd_runner(
    cmd: RunnerCmd,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
) -> Result<Value> {
    match cmd {
        RunnerCmd::Detect => {
            let detected: Vec<DetectedHarness> = detect_runner_harnesses(None);
            Ok(serde_json::to_value(detected)?)
        }
        RunnerCmd::Status => {
            let config_path = resolve_config_path(cli_config)?;
            let cfg = config_path
                .exists()
                .then(|| load_config(&config_path))
                .transpose()?;
            let data_dir = resolve_data_dir(cfg.as_ref())?;
            Ok(runner_status_json(cfg.as_ref(), &data_dir))
        }
        RunnerCmd::Down(args) => {
            let config_path = resolve_config_path(cli_config)?;
            let cfg = config_path
                .exists()
                .then(|| load_config(&config_path))
                .transpose()?;
            let data_dir = resolve_data_dir(cfg.as_ref())?;
            if let LockState::Running(info) = inspect_lock(&data_dir)? {
                refuse_during_maintenance(&info)?;
            }
            stop_runner_if_running(&data_dir, args.force).await
        }
        RunnerCmd::Up(args) => cmd_runner_up(args, cli_workspace, cli_config).await,
        RunnerCmd::Config(args) => {
            let config_path = resolve_config_path(cli_config)?;
            if config_path.exists()
                && let Ok(cfg) = load_config(&config_path)
                && let Ok(data_dir) = resolve_data_dir(Some(&cfg))
                && let Ok(LockState::Running(info)) = inspect_lock(&data_dir)
            {
                refuse_during_maintenance(&info)?;
            }
            cmd_runner_config(args, cli_config)
        }
    }
}

/// The port of a `host:port` listen address.
fn listen_port(listen: &str) -> Option<u16> {
    listen.trim().rsplit_once(':')?.1.parse().ok()
}

const DEFAULT_SOLO_RUNNER_POLL_SECS: u64 = 30;

fn resolve_solo_runner_poll_secs(cli_override: Option<u64>, config_override: Option<u64>) -> u64 {
    cli_override
        .or(config_override)
        .unwrap_or(DEFAULT_SOLO_RUNNER_POLL_SECS)
        .max(1)
}

async fn cmd_runner_up(
    args: RunnerUpArgs,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
) -> Result<Value> {
    let config_path = resolve_config_path(cli_config)?;
    let cfg = load_config(&config_path)?;
    let data_dir = resolve_data_dir(Some(&cfg))?;
    create_dir_0700(&data_dir)?;

    let server_info = match inspect_lock(&data_dir)? {
        LockState::Running(info) => {
            refuse_during_maintenance(&info)?;
            info
        }
        LockState::NotRunning | LockState::Stale => {
            bail!(
                "escurel-server is not running (run `escurel up` first before starting the Solo runner)"
            );
        }
    };

    if let RunnerLockState::Running(holder) = inspect_runner_lock(&data_dir) {
        bail!(
            "escurel-runner is already running (pid={}, url={}, workspace={})",
            holder.pid,
            holder.url,
            holder.workspace
        );
    }

    let workspace = cli_workspace
        .map(str::to_owned)
        .or_else(|| cfg.runner.workspace.clone())
        .or_else(|| cfg.server.default_workspace.clone())
        .or_else(|| cfg.workspaces.keys().next().cloned())
        .context("no workspace configured (run `escurel init` first)")?;
    validate_workspace_name(&workspace)?;
    if !cfg.workspaces.contains_key(&workspace) {
        let available: Vec<&str> = cfg.workspaces.keys().map(String::as_str).collect();
        bail!(
            "workspace `{workspace}` is not declared in config.toml (available: {})",
            available.join(", ")
        );
    }

    // `escurel-runner` refuses to retain private instructions unless the ledger
    // directory is mode 0700 inside OS app data.
    let ws_dir = WorkspaceLayout::new(&data_dir, &workspace).ws_dir();
    create_dir_0700(&ws_dir)?;
    let ledger_path = runner_ledger_path(&data_dir, &workspace);

    let token_path = local_token_path(Some(&cfg), &data_dir);
    if !token_path.is_file() {
        bail!(
            "local bearer token file not found at {} (run `escurel init` first)",
            token_path.display()
        );
    }

    let runner_bin = find_runner_binary(args.runner_bin.as_deref())?;
    let detected = detect_runner_harnesses(Some(&runner_bin));
    let has_gemini_key = non_empty_env("ESCUREL_GEMINI_API_KEY").is_some();
    let auto_selectable = || {
        detected
            .iter()
            .filter(|h| harness_auto_selectable(&h.name, has_gemini_key))
    };

    let default_harness = args
        .harness
        .as_deref()
        .or(cfg.runner.default_harness.as_deref())
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
        .or_else(|| auto_selectable().next().map(|h| h.name.clone()))
        .unwrap_or_else(|| "echo".to_owned());

    let mut allowed_harnesses: Vec<String> = Vec::new();
    push_unique_harness(&mut allowed_harnesses, &default_harness);
    if let Some(csv) = args.allow_harness.as_deref() {
        for item in csv.split(',') {
            push_unique_harness(&mut allowed_harnesses, item);
        }
    } else if let Some(list) = cfg.runner.allowed_harnesses.as_ref() {
        for item in list {
            push_unique_harness(&mut allowed_harnesses, item);
        }
    } else {
        for h in auto_selectable() {
            push_unique_harness(&mut allowed_harnesses, &h.name);
        }
    }

    let profile = resolve_solo_runner_profile(&args, &cfg.runner, &default_harness)?;

    let preferred_listen = args
        .listen
        .as_deref()
        .or(cfg.runner.listen_http.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(pref) = preferred_listen
        && !is_loopback_listen(pref)
    {
        bail!(
            "refusing non-loopback runner listen address `{pref}` (must bind strictly to 127.0.0.1 / [::1] / localhost)"
        );
    }
    let listen = pick_free_runner_listen(preferred_listen);
    // Compare ports, not strings: `localhost:N` binds as `127.0.0.1:N`.
    // Emit the requested `host:port` string to match `escurel up` symmetry.
    let port_fallback_from = preferred_listen
        .filter(|pref| {
            listen_port(pref).is_some_and(|port| port != 0 && listen_port(&listen) != Some(port))
        })
        .map(str::to_owned);
    let poll_secs =
        resolve_solo_runner_poll_secs(args.poll_interval_secs, cfg.runner.poll_interval_secs);
    let runner_id = format!("solo:{}", solo_runner_hostname());
    let gateway_url = format!("{}/w/{workspace}", server_info.url.trim_end_matches('/'));
    let runner_url = format!("http://{listen}");

    let log_path = runner_log_path(&data_dir);
    let _ = rotate_log_if_large(&log_path, MAX_SERVER_LOG_BYTES);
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

    // Build strictly non-secret environment variables for both direct spawns and macOS launchd Aqua plists.
    let mut runner_env: Vec<(String, String)> = vec![
        ("NO_COLOR".to_owned(), "1".to_owned()),
        ("ESCUREL_RUNNER_LISTEN".to_owned(), listen.clone()),
        ("ESCUREL_RUNNER_GATEWAY_URL".to_owned(), gateway_url.clone()),
        ("ESCUREL_RUNNER_TENANT".to_owned(), workspace.clone()),
        (
            "ESCUREL_RUNNER_TOKEN_FILE".to_owned(),
            token_path.to_string_lossy().into_owned(),
        ),
        (
            "ESCUREL_RUNNER_LEDGER_PATH".to_owned(),
            ledger_path.to_string_lossy().into_owned(),
        ),
        ("ESCUREL_RUNNER_HARNESS".to_owned(), default_harness.clone()),
        (
            "ESCUREL_RUNNER_HARNESS_ALLOW".to_owned(),
            allowed_harnesses.join(","),
        ),
        (
            "ESCUREL_RUNNER_POLL_INTERVAL".to_owned(),
            format!("{poll_secs}s"),
        ),
        (
            "ESCUREL_RUNNER_STATUS_INTERVAL".to_owned(),
            "30s".to_owned(),
        ),
        ("ESCUREL_RUNNER_ID".to_owned(), runner_id.clone()),
    ];
    append_runner_profile_env(&mut runner_env, &default_harness, &profile);
    #[cfg(unix)]
    runner_env.push(("PATH".to_owned(), enriched_runner_path()));
    for h in &detected {
        let key = match h.name.as_str() {
            "claude" => Some("ESCUREL_RUNNER_CLAUDE_BIN"),
            "codex" => Some("ESCUREL_RUNNER_CODEX_BIN"),
            "agy" => Some("ESCUREL_RUNNER_AGY_BIN"),
            _ => None,
        };
        if let Some(k) = key {
            runner_env.push((k.to_owned(), h.path.to_string_lossy().into_owned()));
        }
    }

    let current_session = macos_session_name();
    let deadline = Instant::now() + Duration::from_secs(args.timeout_secs.max(1));
    let http = loopback_http_client(Duration::from_secs(2))?;
    let health_url = format!("{runner_url}/healthz");

    #[cfg_attr(not(target_os = "macos"), allow(unused_mut))]
    let mut launched_via_launchd: Option<(String, String, Option<u32>, Option<String>)> = None;
    #[cfg(target_os = "macos")]
    if std::env::var_os("ESCUREL_RUNNER_NO_LAUNCHCTL").is_none()
        && current_session.as_deref() != Some("Aqua")
        && let Some(uid) = macos_uid()
        && macos_gui_domain_available(&uid)
    {
        let mut plist_env = runner_env.clone();
        for key in [
            "HOME",
            "USER",
            "LOGNAME",
            "TMPDIR",
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "CLAUDE_CONFIG_DIR",
            "CODEX_HOME",
        ] {
            if let Some(val) = non_empty_env(key) {
                plist_env.push((key.to_owned(), val));
            }
        }
        let plist_path = runner_plist_path(&data_dir);
        let plist_xml =
            render_runner_launchd_plist(RUNNER_LAUNCHD_LABEL, &runner_bin, &log_path, &plist_env);
        if write_secret_0600(&plist_path, &plist_xml).is_ok() {
            match launchctl_bootstrap_and_kickstart(&uid, RUNNER_LAUNCHD_LABEL, &plist_path).await {
                Ok((kickstart_pid, kickstart_note)) => {
                    launched_via_launchd = Some((
                        uid,
                        RUNNER_LAUNCHD_LABEL.to_owned(),
                        kickstart_pid,
                        kickstart_note,
                    ));
                }
                Err(_) => {
                    let _ = std::fs::remove_file(&plist_path);
                }
            }
        }
    }

    let (pid, macos_session, launchd_label) = if let Some((
        uid,
        label,
        kickstart_pid,
        kickstart_note,
    )) = launched_via_launchd
    {
        #[cfg(target_os = "macos")]
        {
            loop {
                if let Ok(resp) = http.get(&health_url).send().await
                    && resp.status().is_success()
                {
                    let resolved_pid = launchctl_service_pid(&uid, &label)
                        .or(kickstart_pid)
                        .unwrap_or(0);
                    break (resolved_pid, Some("Aqua".to_owned()), Some(label));
                }
                if Instant::now() >= deadline {
                    let launchd_state = launchctl_service_summary(&uid, &label);
                    launchctl_bootout_and_wait(&uid, &label).await;
                    let _ = std::fs::remove_file(runner_plist_path(&data_dir));
                    let tail = read_log_tail(&log_path);
                    let mut details = Vec::new();
                    if let Some(state) = launchd_state {
                        details.push(format!("launchd: {state}"));
                    }
                    if let Some(note) = kickstart_note {
                        details.push(note);
                    }
                    let detail_suffix = if details.is_empty() {
                        String::new()
                    } else {
                        format!(" ({})", details.join("; "))
                    };
                    bail!(
                        "timed out waiting {}s for Aqua launchd escurel-runner /healthz{detail_suffix}:\n{tail}",
                        args.timeout_secs
                    );
                }
                tokio::time::sleep(Duration::from_millis(100)).await;
            }
        }
        #[cfg(not(target_os = "macos"))]
        {
            let _ = (uid, label, kickstart_pid, kickstart_note);
            unreachable!()
        }
    } else {
        let mut cmd = Command::new(&runner_bin);
        // Never pass raw bearer tokens in env or CLI argv; authenticate strictly via token file.
        cmd.env_remove("ESCUREL_RUNNER_TOKEN")
            .env_remove("ESCUREL_RUNNER_NAME")
            .env_remove("ESCUREL_RUNNER_THINKING")
            .env_remove("ESCUREL_RUNNER_LABELS")
            .env_remove("SSH_CLIENT")
            .env_remove("SSH_CONNECTION")
            .env_remove("SSH_TTY");
        for (k, v) in &runner_env {
            cmd.env(k, v);
        }
        configure_detached_daemon(&mut cmd);

        let mut child = cmd
            .stdin(Stdio::null())
            .stdout(Stdio::from(log_out))
            .stderr(Stdio::from(log_err))
            .spawn()
            .with_context(|| format!("spawn {}", runner_bin.display()))?;

        loop {
            if let Some(status) = child.try_wait()? {
                let tail = read_log_tail(&log_path);
                bail!("escurel-runner exited prematurely ({status}):\n{tail}");
            }
            if let Ok(resp) = http.get(&health_url).send().await
                && resp.status().is_success()
            {
                break (child.id(), current_session.clone(), None);
            }
            if Instant::now() >= deadline {
                let _ = stop_pid(child.id(), true);
                let tail = read_log_tail(&log_path);
                bail!(
                    "timed out waiting {}s for escurel-runner /healthz:\n{tail}",
                    args.timeout_secs
                );
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    };

    let info = RunnerLockInfo {
        pid,
        url: runner_url.clone(),
        workspace: workspace.clone(),
        default_harness: default_harness.clone(),
        allowed_harnesses: allowed_harnesses.clone(),
        runner_id: runner_id.clone(),
        started_at: chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true),
        name: profile.name.clone(),
        default_model: profile.default_model.clone(),
        default_thinking: profile.default_thinking.clone(),
        labels: profile.labels.clone(),
        exclusive: profile.exclusive,
        macos_session: macos_session.clone(),
        launchd_label: launchd_label.clone(),
    };
    let lock_path = runner_lock_path(&data_dir);
    let body = serde_json::to_string_pretty(&info)? + "\n";
    if let Err(err) = write_secret_0600(&lock_path, &body) {
        #[cfg(target_os = "macos")]
        cleanup_macos_runner_launchd(&data_dir, launchd_label.as_deref()).await;
        if info.pid > 0 {
            let _ = stop_pid(info.pid, true);
        }
        return Err(err).with_context(|| format!("write {}", lock_path.display()));
    }
    let mut out = json!({
        "status": "running",
        "pid": info.pid,
        "url": info.url,
        "workspace": info.workspace,
        "name": info.name,
        "default_harness": info.default_harness,
        "allowed_harnesses": info.allowed_harnesses,
        "default_model": info.default_model,
        "default_thinking": info.default_thinking,
        "labels": info.labels,
        "exclusive": info.exclusive,
        "runner_id": info.runner_id,
        "ledger_path": ledger_path.display().to_string(),
        "log_file": log_path.display().to_string(),
        "gateway_url": gateway_url,
    });
    if let Some(session) = macos_session {
        out["macos_session"] = json!(session);
    }
    if let Some(from) = port_fallback_from {
        out["port_fallback_from"] = json!(from);
    }
    Ok(out)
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
#[derive(Debug)]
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
    // A remote server does not depend on the local config, so only there may a broken
    // one be ignored. For local targets, falling back to defaults would silently talk
    // to another daemon.
    let remote_server = cli_server.is_some_and(|s| {
        reqwest::Url::parse(s.trim()).is_ok_and(|u| !is_loopback_host(u.host_str()))
    });
    let cfg = match config_path
        .as_deref()
        .filter(|p| p.exists())
        .map(load_config)
    {
        Some(Err(_)) if remote_server => None,
        loaded => loaded.transpose()?,
    };
    let data_dir = resolve_data_dir(cfg.as_ref()).ok();

    let lock_url = data_dir
        .as_deref()
        .and_then(|dd| inspect_lock(dd).ok())
        .and_then(|state| match state {
            LockState::Running(info) if maintenance_operation(&info).is_none() => {
                Some(info.url.trim_end_matches('/').to_owned())
            }
            _ => None,
        });
    let server_running = lock_url.is_some();

    let local_daemon_url = if let Some(c) = cfg.as_ref()
        && c.server.mode.as_deref() == Some("local")
    {
        if let Some(url) = lock_url {
            Some(url)
        } else {
            let listen = c
                .server
                .listen_http
                .as_deref()
                .unwrap_or(DEFAULT_LOCAL_LISTEN_HTTP);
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
        format!("http://{DEFAULT_LOCAL_LISTEN_HTTP}")
    };

    let workspace = if let Some(ws) = cli_workspace {
        validate_workspace_name(ws)?;
        // Workspaces of a remote server are not declared in the local config.
        if targeting_local
            && let Some(c) = cfg.as_ref()
            && c.server.mode.as_deref() == Some("local")
            && !c.workspaces.is_empty()
            && !c.workspaces.contains_key(ws)
        {
            let available: Vec<&str> = c.workspaces.keys().map(String::as_str).collect();
            bail!(
                "workspace `{ws}` is not declared in config.toml (available: {})",
                available.join(", ")
            );
        }
        Some(ws.to_owned())
    } else if targeting_local {
        cfg.as_ref()
            .and_then(|c| c.server.default_workspace.clone())
    } else {
        None
    };

    let token_file = data_dir
        .as_deref()
        .map(|dd| local_token_path(cfg.as_ref(), dd));

    // Only auto-attach the local bearer token when held `server.lock` proves
    // a live local daemon owns the endpoint; explicit `--token` is unchanged.
    let token = if let Some(t) = cli_token {
        Some(t.to_owned())
    } else if targeting_local
        && server_running
        && let Some(dd) = data_dir.as_deref()
    {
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

/// Copy `config.toml` to `config.toml.<UTC stamp>.bak` next to it.
fn backup_config(config_path: &Path) -> Result<PathBuf> {
    let now = chrono::Utc::now();
    let backup = PathBuf::from(format!(
        "{}.{}-{:09}.bak",
        config_path.display(),
        now.format("%Y%m%dT%H%M%SZ"),
        now.timestamp_subsec_nanos()
    ));
    std::fs::copy(config_path, &backup)
        .with_context(|| format!("back up config to {}", backup.display()))?;
    Ok(backup)
}

pub fn cmd_init(args: InitArgs, cli_config: Option<&Path>) -> Result<Value> {
    validate_workspace_name(&args.workspace)?;
    let (listen, listen_explicit, fallback_from) = match args.listen {
        Some(explicit) => {
            if !is_loopback_listen(&explicit) && !args.allow_non_loopback {
                bail!(
                    "refusing non-loopback `--listen {explicit}` in local mode (use 127.0.0.1 / [::1] / localhost, or pass `--allow-non-loopback`)"
                );
            }
            (explicit, Some(true), None)
        }
        None => {
            let chosen = escurel_local::pick_free_local_listen(DEFAULT_LOCAL_LISTEN_HTTP);
            let fell_back =
                (chosen != DEFAULT_LOCAL_LISTEN_HTTP).then_some(DEFAULT_LOCAL_LISTEN_HTTP);
            if fell_back.is_some() {
                eprintln!(
                    "escurel init: default port {DEFAULT_LOCAL_LISTEN_HTTP} is in use; using {chosen}"
                );
            }
            (chosen, None, fell_back)
        }
    };
    let config_path = resolve_config_path(cli_config)?;
    if config_path.exists() && !args.force {
        bail!(
            "config already exists at {} (use `escurel workspace add` or pass `--force`)",
            config_path.display()
        );
    }

    let data_dir = resolve_data_dir(None)?;
    // Only reachable with an existing config when `--force` was given.
    let replacing = config_path.exists();
    if replacing {
        // The old config may place its data elsewhere; an unreadable one cannot say.
        let old = load_config(&config_path).ok();
        for dir in [resolve_data_dir(old.as_ref())?, data_dir.clone()] {
            if let LockState::Running(info) = inspect_lock(&dir)? {
                refuse_during_maintenance(&info)?;
                bail!(
                    "refusing `init --force` while escurel-server is running (pid={}); run `escurel down` first",
                    info.pid
                );
            }
        }
    }
    let sync_dir = resolve_default_sync_dir(args.sync_dir, &args.workspace);
    if let Some(sync) = sync_dir.as_deref() {
        validate_sync_dir(sync, &data_dir)?;
    }

    create_dir_0700(&data_dir)?;
    create_dir_0700(&WorkspaceLayout::new(&data_dir, &args.workspace).ws_dir())?;
    if let Some(sync) = sync_dir.as_deref() {
        ensure_visible_workspace_dirs(sync)?;
    }

    let token_path = default_token_path(&data_dir);
    ensure_local_token(&token_path)?;

    let mut workspaces = BTreeMap::new();
    workspaces.insert(
        args.workspace.clone(),
        WorkspaceSection {
            pack: Some(args.pack.as_str().to_owned()),
            seed_dir: None,
            sync: sync_dir.as_ref().map(|p| SyncSection {
                kind: Some("local_folder".to_owned()),
                path: Some(p.display().to_string()),
                ..Default::default()
            }),
            ..Default::default()
        },
    );

    let cfg = LocalConfig {
        server: ServerSection {
            mode: Some("local".to_owned()),
            data_dir: Some(data_dir.display().to_string()),
            listen_http: Some(listen.clone()),
            listen_explicit,
            allow_non_loopback: args.allow_non_loopback.then_some(true),
            default_workspace: Some(args.workspace.clone()),
            log_format: Some("auto".to_owned()),
            ..Default::default()
        },
        embedding: EmbeddingSection {
            provider: Some(args.provider.as_str().to_owned()),
            ..Default::default()
        },
        auth: AuthSection::default(),
        workspaces,
        ..Default::default()
    };
    let backup_path = replacing.then(|| backup_config(&config_path)).transpose()?;
    save_config(&config_path, &cfg)?;

    let mut out = json!({
        "status": "initialized",
        "config": config_path.display().to_string(),
        "data_dir": data_dir.display().to_string(),
        "token_file": token_path.display().to_string(),
        "default_workspace": args.workspace,
        "provider": args.provider.as_str(),
        "pack": args.pack.as_str(),
        "listen_http": listen,
    });
    if let Some(backup) = backup_path {
        out["backup_path"] = json!(backup.display().to_string());
    }
    if let Some(prev) = fallback_from {
        out["port_fallback_from"] = json!(prev);
    }
    if let Some(sync) = sync_dir.as_ref() {
        out["workspace_dir"] = json!(sync.display().to_string());
    }
    Ok(out)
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
            let sync_dir = resolve_default_sync_dir(sync_dir, &name);
            if let Some(sync) = sync_dir.as_deref() {
                validate_sync_dir(sync, &data_dir)?;
            }
            let ws_dir = data_dir.join("workspaces").join(&name);
            create_dir_0700(&ws_dir)?;
            if let Some(sync) = sync_dir.as_deref() {
                ensure_visible_workspace_dirs(sync)?;
            }
            cfg.workspaces.insert(
                name.clone(),
                WorkspaceSection {
                    pack: Some(pack.as_str().to_owned()),
                    seed_dir: None,
                    sync: sync_dir.as_ref().map(|p| SyncSection {
                        kind: Some("local_folder".to_owned()),
                        path: Some(p.display().to_string()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
            );
            if cfg.server.default_workspace.is_none() {
                cfg.server.default_workspace = Some(name.clone());
            }
            save_config(&config_path, &cfg)?;
            let mut out = json!({
                "status": "added",
                "name": name,
                "pack": pack.as_str(),
                "data_dir": ws_dir.display().to_string(),
            });
            if let Some(sync) = sync_dir.as_ref() {
                out["workspace_dir"] = json!(sync.display().to_string());
            }
            Ok(out)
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
            let _purge_lock = if purge {
                Some(
                    LocalInstanceLock::acquire_maintenance(
                        &data_dir,
                        "workspace-remove-purge",
                        std::slice::from_ref(&name),
                    )
                    .map_err(|e| anyhow::anyhow!("{e}"))?,
                )
            } else {
                None
            };
            cfg.workspaces.remove(&name);
            if cfg.server.default_workspace.as_deref() == Some(name.as_str()) {
                cfg.server.default_workspace = cfg.workspaces.keys().next().cloned();
            }
            save_config(&config_path, &cfg)?;
            let ws_dir = WorkspaceLayout::new(&data_dir, &name).ws_dir();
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
    let expected_listen = non_empty_env("ESCUREL_SERVER_LISTEN_HTTP")
        .or_else(|| cfg.server.listen_http.clone())
        .unwrap_or_else(|| DEFAULT_LOCAL_LISTEN_HTTP.to_owned());
    let data_dir = resolve_data_dir(Some(&cfg))?;
    create_dir_0700(&data_dir)?;

    if let LockState::Running(holder) = inspect_lock(&data_dir)? {
        refuse_during_maintenance(&holder)?;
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

    let log_path = server_log_path(&data_dir);
    let _ = rotate_log_if_large(&log_path, MAX_SERVER_LOG_BYTES);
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

    configure_detached_daemon(&mut cmd);

    let mut child = cmd
        // The output goes to a log file, not to a terminal.
        .env("NO_COLOR", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::from(log_out))
        .stderr(Stdio::from(log_err))
        .spawn()
        .with_context(|| format!("spawn {}", server_bin.display()))?;

    let deadline = Instant::now() + Duration::from_secs(args.timeout_secs.max(1));
    let http = loopback_http_client(Duration::from_secs(2))?;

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
            let mut out = json!({
                "status": "running",
                "pid": info.pid,
                "url": info.url,
                "workspaces": info.workspaces,
                "log_file": log_path.display().to_string(),
            });
            let bound_listen = info.url.strip_prefix("http://").unwrap_or(&info.url);
            let same_port = match (
                expected_listen
                    .rsplit_once(':')
                    .and_then(|(_, p)| p.parse::<u16>().ok()),
                bound_listen
                    .rsplit_once(':')
                    .and_then(|(_, p)| p.parse::<u16>().ok()),
            ) {
                (Some(0), _) => true,
                (Some(a), Some(b)) => a == b,
                _ => bound_listen == expected_listen,
            };
            if !same_port {
                out["port_fallback_from"] = json!(expected_listen);
            }
            return Ok(out);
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

const MAX_SERVER_LOG_BYTES: u64 = 10 * 1024 * 1024;
const MAX_LOG_TAIL_BYTES: usize = 64 * 1024;

fn rotate_log_if_large(path: &Path, max_bytes: u64) -> std::io::Result<bool> {
    let Ok(meta) = std::fs::metadata(path) else {
        return Ok(false);
    };
    if meta.len() <= max_bytes {
        return Ok(false);
    }
    let old = PathBuf::from(format!("{}.old", path.display()));
    std::fs::rename(path, &old)?;
    Ok(true)
}

fn read_log_tail_capped(path: &Path, max_bytes: usize) -> String {
    use std::io::{Read as _, Seek as _, SeekFrom};
    let Ok(mut file) = std::fs::File::open(path) else {
        return String::new();
    };
    let Ok(len) = file.metadata().map(|m| m.len()) else {
        return String::new();
    };
    if len > max_bytes as u64 {
        let _ = file.seek(SeekFrom::End(-(max_bytes as i64)));
    }
    let mut buf = Vec::with_capacity((len as usize).min(max_bytes));
    let _ = file.take(max_bytes as u64).read_to_end(&mut buf);
    let raw = strip_ansi(&String::from_utf8_lossy(&buf));
    let lines: Vec<&str> = raw.lines().collect();
    let start = lines.len().saturating_sub(25);
    let joined = lines[start..].join("\n");
    if joined.len() > max_bytes {
        let mut start_byte = joined.len() - max_bytes;
        while !joined.is_char_boundary(start_byte) {
            start_byte += 1;
        }
        joined[start_byte..].to_owned()
    } else {
        joined
    }
}

fn read_log_tail(path: &Path) -> String {
    read_log_tail_capped(path, MAX_LOG_TAIL_BYTES)
}

/// Send a graceful or forced stop signal. The tool's output is captured: on our own
/// stdout it would corrupt JSON results and the MCP stream.
fn stop_pid(pid: u32, force: bool) -> Result<()> {
    if pid == 0 {
        bail!("refusing to signal pid 0");
    }
    #[cfg(unix)]
    {
        let sig = if force { "-KILL" } else { "-TERM" };
        let out = Command::new("kill")
            .args([sig, &pid.to_string()])
            .output()
            .context("invoke kill")?;
        if !out.status.success() {
            let why = strip_ansi(String::from_utf8_lossy(&out.stderr).trim());
            bail!("failed to signal pid {pid} with {sig}: {why}");
        }
    }
    #[cfg(windows)]
    {
        let mut cmd = Command::new("taskkill");
        cmd.args(["/PID", &pid.to_string()]);
        if force {
            cmd.arg("/F");
        }
        configure_no_window(&mut cmd);
        let out = cmd.output().context("invoke taskkill")?;
        if !out.status.success() {
            let why = strip_ansi(String::from_utf8_lossy(&out.stderr).trim());
            bail!("taskkill failed for pid {pid}: {why}");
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

async fn try_http_shutdown(url: &str, token: Option<&str>) -> bool {
    let Ok(parsed) = reqwest::Url::parse(url.trim_end_matches('/')) else {
        return false;
    };
    if !is_loopback_host(parsed.host_str()) {
        return false;
    }
    let Ok(http) = loopback_http_client(Duration::from_secs(2)) else {
        return false;
    };
    let mut req = http.post(format!("{}/shutdown", url.trim_end_matches('/')));
    if let Some(tok) = token {
        req = req.bearer_auth(tok);
    }
    req.send().await.is_ok_and(|r| r.status().is_success())
}

async fn stop_daemon_with_timeouts<F>(
    data_dir: &Path,
    info: &ServerLockInfo,
    token: Option<&str>,
    force: bool,
    graceful_wait: Duration,
    force_wait: Duration,
    mut signal_pid: F,
) -> Result<()>
where
    F: FnMut(u32, bool) -> Result<()>,
{
    let http_ok = try_http_shutdown(&info.url, token).await;
    if !http_ok {
        // Fallback when HTTP /shutdown is unreachable: SIGTERM on Unix, taskkill /F on Windows.
        let fallback_force = cfg!(windows);
        signal_pid(info.pid, fallback_force)?;
    }

    wait_for_unlock_bounded(
        data_dir,
        info.pid,
        force,
        graceful_wait,
        force_wait,
        |pid| signal_pid(pid, true),
    )
    .await
}

pub(crate) async fn stop_daemon_for_maintenance(
    data_dir: &Path,
    cfg: Option<&LocalConfig>,
    force: bool,
) -> Result<bool> {
    let info = match inspect_lock(data_dir)? {
        LockState::NotRunning | LockState::Stale => return Ok(false),
        LockState::Running(info) => info,
    };
    refuse_during_maintenance(&info)?;
    let token = read_local_token(cfg, data_dir);
    stop_daemon_with_timeouts(
        data_dir,
        &info,
        token.as_deref(),
        force,
        Duration::from_secs(10),
        Duration::from_secs(5),
        stop_pid,
    )
    .await?;
    Ok(true)
}

pub async fn cmd_down(args: DownArgs, cli_config: Option<&Path>) -> Result<Value> {
    let config_path = resolve_config_path(cli_config)?;
    let cfg = config_path
        .exists()
        .then(|| load_config(&config_path))
        .transpose()?;
    let data_dir = resolve_data_dir(cfg.as_ref())?;

    // Never signal an offline maintenance command: killing a restore between its two
    // renames would leave the workspace without its live directories.
    if let LockState::Running(info) = inspect_lock(&data_dir)? {
        refuse_during_maintenance(&info)?;
    }

    // Stop any active Solo runner cleanly before stopping escurel-server.
    let runner_stopped = stop_runner_if_running(&data_dir, args.force).await?;

    let info = match inspect_lock(&data_dir)? {
        LockState::NotRunning | LockState::Stale => {
            return Ok(json!({
                "status": "stopped",
                "was_running": false,
                "runner": runner_stopped,
            }));
        }
        LockState::Running(info) => info,
    };
    refuse_during_maintenance(&info)?;

    let token = read_local_token(cfg.as_ref(), &data_dir);
    stop_daemon_with_timeouts(
        &data_dir,
        &info,
        token.as_deref(),
        args.force,
        Duration::from_secs(10),
        Duration::from_secs(5),
        stop_pid,
    )
    .await?;

    Ok(json!({
        "status": "stopped",
        "was_running": true,
        "pid": info.pid,
        "url": info.url,
        "runner": runner_stopped,
    }))
}

pub async fn cmd_status(cli_config: Option<&Path>) -> Result<Value> {
    let config_path = resolve_config_path(cli_config)?;
    let config_exists = config_path.exists();
    let cfg = config_exists
        .then(|| load_config(&config_path))
        .transpose()?;
    let data_dir = resolve_data_dir(cfg.as_ref())?;

    let lock = inspect_lock(&data_dir)?;
    let maintenance = match &lock {
        LockState::Running(info) => maintenance_operation(info).map(str::to_owned),
        LockState::NotRunning | LockState::Stale => None,
    };
    let (running, pid, url, started_at) = match &lock {
        LockState::Running(info) if maintenance.is_none() => (
            true,
            Some(info.pid),
            Some(info.url.clone()),
            Some(info.started_at.clone()),
        ),
        _ => (false, None, None, None),
    };

    let http = loopback_http_client(Duration::from_secs(2))?;

    let mut workspaces = Vec::new();
    if let Some(c) = cfg.as_ref() {
        for (name, ws) in &c.workspaces {
            let ws_dir = data_dir.join("workspaces").join(name);
            let db_path = ws_dir.join("escurel.duckdb");
            let db_bytes = std::fs::metadata(&db_path).map(|m| m.len()).ok();
            let workspace_dir = ws
                .sync
                .as_ref()
                .and_then(|s| s.path.as_deref())
                .map(|p| expand_tilde(p).display().to_string());
            let sync_exists = ws
                .sync
                .as_ref()
                .and_then(|s| s.path.as_deref())
                .map(|p| expand_tilde(p).exists());

            let bearer = read_local_token(Some(c), &data_dir);
            let (ready, retrieval_mode, notices) = if let Some(base) = url.as_deref() {
                let mut req = http.get(format!("{base}/w/{name}/readyz"));
                if let Some(tok) = bearer.as_deref() {
                    req = req.bearer_auth(tok);
                }
                match req.send().await {
                    Ok(resp) => {
                        let ok = resp.status().is_success();
                        let body: Value = resp.json().await.unwrap_or(Value::Null);
                        let mode = body["components"]["semantic_search"]
                            .as_bool()
                            .map(|semantic| if semantic { "hybrid" } else { "fts_only" });
                        (Some(ok), mode, body["notices"].clone())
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
                "workspace_dir": workspace_dir,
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

    let mut out = json!({
        "version": env!("CARGO_PKG_VERSION"),
        "running": running,
        "stale_lock": matches!(lock, LockState::Stale),
        "pid": pid,
        "url": url,
        "started_at": started_at,
        "embedding_provider": cfg.as_ref().and_then(|c| c.embedding.provider.clone()),
        "config_exists": cfg.is_some() || config_exists,
        "config_path": config_path.display().to_string(),
        "data_dir": data_dir.display().to_string(),
        "default_workspace": cfg.as_ref().and_then(|c| c.server.default_workspace.clone()),
        "workspaces": workspaces,
        "runner": runner_status_json(cfg.as_ref(), &data_dir),
    });
    if let Some(op) = maintenance {
        out["maintenance"] = json!(op);
    }
    Ok(out)
}

pub fn cmd_embedding(cmd: EmbeddingCmd, cli_config: Option<&Path>) -> Result<Value> {
    let config_path = resolve_config_path(cli_config)?;
    match cmd {
        EmbeddingCmd::Status => {
            let cfg = load_config(&config_path)?;
            let provider = cfg
                .embedding
                .provider
                .clone()
                .unwrap_or_else(|| "gemini".to_owned());
            let api_key_env = provider_api_key_env(&provider);
            Ok(json!({
                "config_path": config_path.display().to_string(),
                "provider": provider,
                "model": cfg.embedding.model,
                "api_key_file": cfg.embedding.api_key_file,
                "api_key_env": api_key_env,
            }))
        }
        EmbeddingCmd::Set(args) => {
            let mut cfg = load_config(&config_path)?;
            let data_dir = resolve_data_dir(Some(&cfg))?;
            let previous_provider = cfg.embedding.provider.clone();
            let previous_model = cfg.embedding.model.clone();
            let new_provider = args.provider.as_str().to_owned();
            let new_model = args
                .model
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            let new_api_key_file = args
                .api_key_file
                .as_ref()
                .map(|p| expand_tilde(&p.display().to_string()));

            if let Some(key_path) = new_api_key_file.as_deref() {
                for (ws_name, ws) in &cfg.workspaces {
                    if let Some(sync_raw) = ws.sync.as_ref().and_then(|s| s.path.as_deref()) {
                        let sync_dir = expand_tilde(sync_raw);
                        if paths_overlap(key_path, &sync_dir) {
                            bail!(
                                "refusing --api-key-file `{}` inside workspace `{ws_name}` sync folder `{}` (store API key files inside OS app data instead)",
                                key_path.display(),
                                sync_dir.display()
                            );
                        }
                    }
                }
            }

            let new_api_key_file_str = new_api_key_file.as_ref().map(|p| p.display().to_string());
            let changed = previous_provider.as_deref() != Some(new_provider.as_str())
                || previous_model != new_model
                || (new_api_key_file_str.is_some()
                    && cfg.embedding.api_key_file != new_api_key_file_str);

            cfg.embedding.provider = Some(new_provider.clone());
            cfg.embedding.model = new_model.clone();
            if new_api_key_file_str.is_some() {
                cfg.embedding.api_key_file = new_api_key_file_str.clone();
            }
            save_config(&config_path, &cfg)?;

            let lock = inspect_lock(&data_dir)?;
            let restart_required = changed && matches!(lock, LockState::Running(_));
            let confirm_reembed_needed = changed && args.provider != ProviderArg::Zero;

            Ok(json!({
                "status": "updated",
                "config_path": config_path.display().to_string(),
                "previous_provider": previous_provider,
                "provider": new_provider,
                "previous_model": previous_model,
                "model": new_model,
                "api_key_file": cfg.embedding.api_key_file,
                "api_key_env": provider_api_key_env(args.provider.as_str()),
                "changed": changed,
                "restart_required": restart_required,
                "confirm_reembed_needed": confirm_reembed_needed,
            }))
        }
    }
}

/// Why `dir` must never be removed recursively, if it must not: it is a filesystem
/// root, or it is or contains the home directory.
fn undeletable_reason(dir: &Path) -> Option<&'static str> {
    let real = |p: &Path| std::fs::canonicalize(p).unwrap_or_else(|_| p.to_path_buf());
    let dir = real(dir);
    if dir.parent().is_none() {
        return Some("it is a filesystem root");
    }
    ["HOME", "USERPROFILE"]
        .into_iter()
        .filter_map(non_empty_env)
        .any(|home| real(Path::new(&home)).starts_with(&dir))
        .then_some("it contains your home directory")
}

/// Whether `dir` holds at least one regular file at any depth.
fn holds_files(dir: &Path) -> bool {
    std::fs::read_dir(dir).is_ok_and(|entries| {
        entries.flatten().any(|e| {
            e.file_type()
                .is_ok_and(|t| t.is_file() || (t.is_dir() && holds_files(&e.path())))
        })
    })
}

/// Internal tenant roots under `data_dir` that hold the only canonical Markdown of
/// their workspace, i.e. every one whose workspace has no local synced folder.
fn internal_canonical_roots(cfg: Option<&LocalConfig>, data_dir: &Path) -> Vec<PathBuf> {
    let Ok(entries) = std::fs::read_dir(data_dir.join("workspaces")) else {
        return Vec::new();
    };
    let mut roots: Vec<PathBuf> = entries
        .flatten()
        .filter_map(|e| e.file_name().into_string().ok())
        .filter_map(|name| {
            let (root, external) = resolve_content_root(cfg, data_dir, &name);
            (!external && holds_files(&root.join("markdown"))).then_some(root)
        })
        .collect();
    roots.sort();
    roots
}

/// The topmost paths to delete so that everything in `dir` goes except `keep`.
fn removable_paths(dir: &Path, keep: &[PathBuf]) -> Result<Vec<PathBuf>> {
    if !keep.iter().any(|k| k.starts_with(dir)) {
        return Ok(vec![dir.to_path_buf()]);
    }
    let mut out = Vec::new();
    if keep.iter().any(|k| k == dir) {
        return Ok(out);
    }
    for entry in std::fs::read_dir(dir).with_context(|| format!("read {}", dir.display()))? {
        out.extend(removable_paths(&entry?.path(), keep)?);
    }
    out.sort();
    Ok(out)
}

fn remove_path(path: &Path) -> Result<()> {
    let is_dir = std::fs::symlink_metadata(path).is_ok_and(|m| m.is_dir());
    let removed = if is_dir {
        std::fs::remove_dir_all(path)
    } else {
        std::fs::remove_file(path)
    };
    match removed {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(e).with_context(|| format!("remove {}", path.display()))
        }
        _ => Ok(()),
    }
}

pub async fn cmd_uninstall(args: UninstallArgs, cli_config: Option<&Path>) -> Result<Value> {
    if !args.dry_run && !args.yes {
        bail!(
            "refusing to uninstall without `--yes` (run with `--dry-run` to preview what will be removed and preserved)"
        );
    }

    let config_path = resolve_config_path(cli_config)?;
    let cfg = config_path
        .exists()
        .then(|| load_config(&config_path))
        .transpose()?;
    let data_dir = resolve_data_dir(cfg.as_ref())?;

    let mut workspace_dirs: Vec<PathBuf> = Vec::new();
    if let Some(c) = cfg.as_ref() {
        for ws in c.workspaces.values() {
            if let Some(sync) = ws.sync.as_ref()
                && sync
                    .kind
                    .as_deref()
                    .is_none_or(|k| k.eq_ignore_ascii_case("local_folder"))
                && let Some(raw_path) = sync.path.as_deref()
            {
                let expanded = expand_tilde(raw_path);
                if !workspace_dirs.contains(&expanded) {
                    workspace_dirs.push(expanded);
                }
            }
        }
    }

    if let Some(why) = undeletable_reason(&data_dir) {
        bail!("refusing to remove data dir {}: {why}", data_dir.display());
    }
    for ws_dir in &workspace_dirs {
        if args.remove_workspaces {
            if let Some(why) = undeletable_reason(ws_dir) {
                bail!(
                    "refusing to remove workspace dir {}: {why}",
                    ws_dir.display()
                );
            }
        } else if paths_overlap(&data_dir, ws_dir) {
            bail!(
                "refusing to remove data dir {}: it overlaps workspace folder {}",
                data_dir.display(),
                ws_dir.display()
            );
        }
    }

    // User data inside the data dir: backups always stay, and so does a workspace
    // that lives nowhere else, unless `--remove-workspaces` asks for it.
    let mut keep: Vec<PathBuf> = Vec::new();
    let backups = escurel_local::backups_dir(&data_dir);
    if holds_files(&backups) {
        keep.push(backups);
    }
    if !args.remove_workspaces {
        keep.extend(internal_canonical_roots(cfg.as_ref(), &data_dir));
    }

    let mut removed: Vec<String> = Vec::new();
    let mut preserved: Vec<String> = keep.iter().map(|p| p.display().to_string()).collect();

    if data_dir.exists() {
        for path in removable_paths(&data_dir, &keep)? {
            removed.push(path.display().to_string());
        }
    }
    if config_path.exists() {
        removed.push(config_path.display().to_string());
    }
    for ws_dir in &workspace_dirs {
        if ws_dir.exists() {
            if args.remove_workspaces {
                removed.push(ws_dir.display().to_string());
            } else {
                preserved.push(ws_dir.display().to_string());
            }
        }
    }

    if args.dry_run {
        return Ok(json!({
            "status": "dry_run",
            "dry_run": true,
            "stopped_daemon": false,
            "stopped_runner": false,
            "removed": removed,
            "preserved": preserved,
        }));
    }

    let was_running = matches!(inspect_lock(&data_dir)?, LockState::Running(_));
    let (stopped_daemon, runner) = if was_running {
        let down = cmd_down(DownArgs { force: false }, cli_config).await?;
        (
            down["was_running"].as_bool().unwrap_or(false),
            down["runner"].clone(),
        )
    } else {
        // The runner is its own process and may have outlived the server.
        (false, stop_runner_if_running(&data_dir, false).await?)
    };
    let stopped_runner = runner["was_running"].as_bool().unwrap_or(false);

    if data_dir.exists() {
        let link_target = data_dir
            .is_symlink()
            .then(|| std::fs::canonicalize(&data_dir))
            .transpose()?;
        // Recomputed: stopping the processes may have changed the tree.
        for path in removable_paths(&data_dir, &keep)? {
            remove_path(&path)?;
        }
        // Deleting a symlinked data dir removed only the link so far.
        if let Some(target) = link_target
            && !data_dir.is_symlink()
        {
            remove_path(&target)?;
        }
    }
    if config_path.exists() {
        std::fs::remove_file(&config_path)
            .with_context(|| format!("remove config {}", config_path.display()))?;
    }
    // The default config dir is ours; the parent of a custom path is the user's.
    // `remove_dir` only ever removes an empty directory.
    if cli_config.is_none()
        && non_empty_env("ESCUREL_CONFIG").is_none()
        && let Some(parent) = config_path.parent()
        && let Err(e) = std::fs::remove_dir(parent)
        && !matches!(
            e.kind(),
            std::io::ErrorKind::NotFound | std::io::ErrorKind::DirectoryNotEmpty
        )
    {
        eprintln!(
            "escurel uninstall: could not remove {}: {e}",
            parent.display()
        );
    }
    if args.remove_workspaces {
        for ws_dir in &workspace_dirs {
            if ws_dir.exists() {
                std::fs::remove_dir_all(ws_dir)
                    .with_context(|| format!("remove workspace dir {}", ws_dir.display()))?;
            }
        }
    }

    Ok(json!({
        "status": "uninstalled",
        "dry_run": false,
        "stopped_daemon": stopped_daemon,
        "stopped_runner": stopped_runner,
        "removed": removed,
        "preserved": preserved,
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
                "detail": error_text(&e),
            }));
            None
        }
    };

    if let Some(c) = cfg.as_ref() {
        let listen = c
            .server
            .listen_http
            .as_deref()
            .unwrap_or(DEFAULT_LOCAL_LISTEN_HTTP);
        let loopback = is_loopback_listen(listen);
        let opt_in = c.server.allow_non_loopback.unwrap_or(false);
        let listen_ok = loopback || opt_in;
        if !listen_ok {
            all_ok = false;
        }
        checks.push(json!({
            "name": "listen",
            "ok": listen_ok,
            "status": if loopback { "loopback" } else if opt_in { "non_loopback_opted_in" } else { "non_loopback_disallowed" },
            "detail": listen,
        }));
    }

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
            let mut ver_cmd = Command::new(&bin);
            ver_cmd.arg("--version");
            configure_no_window(&mut ver_cmd);
            let ver = ver_cmd
                .output()
                .ok()
                .filter(|o| o.status.success())
                .map(|o| strip_ansi(String::from_utf8_lossy(&o.stdout).trim()));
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
    let http = loopback_http_client(Duration::from_secs(2))?;
    let running_url = match &lock {
        LockState::Running(info) if maintenance_operation(info).is_some() => {
            checks.push(json!({
                "name": "server_status",
                "ok": true,
                "status": "maintenance",
                "detail": format!(
                    "maintenance operation \"{}\" in progress (pid={})",
                    maintenance_operation(info).unwrap_or_default(),
                    info.pid
                ),
            }));
            None
        }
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
        LockState::Stale => {
            checks.push(json!({
                "name": "server_status",
                "ok": true,
                "status": "stale_lock",
                "detail": "stale server.lock detected (previous daemon exited uncleanly; run `escurel up` or `escurel down`)",
            }));
            None
        }
        LockState::NotRunning => {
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
            let mut isolated = ws
                .sync
                .as_ref()
                .and_then(|s| s.path.as_deref())
                .map(|p| !paths_overlap(&ws_dir, &expand_tilde(p)))
                .unwrap_or(true);
            let mut sync_dir_ok = true;
            let mut sync_config_ok = true;
            let mut oauth_token_ok: Option<bool> = None;
            let mut oauth_token_path: Option<String> = None;
            let mut sync_kind_label: Option<String> = None;
            let mut sync_error: Option<String> = None;

            if let Some(sync) = ws.sync.as_ref() {
                match validate_sync_section(name, sync, &data_dir, true) {
                    Ok(validated) => {
                        sync_kind_label = Some(validated.kind.canonical().to_owned());
                        if let Some(path) = validated.path.as_deref() {
                            let expanded = expand_tilde(path);
                            isolated = !paths_overlap(&ws_dir, &expanded);
                            sync_dir_ok = expanded.is_dir();
                            if !sync_dir_ok {
                                sync_error = Some(format!(
                                    "synced folder {} does not exist",
                                    expanded.display()
                                ));
                            }
                        } else if let Some(provider) = validated.kind.provider_name() {
                            let tok_path = WorkspaceLayout::new(&data_dir, name)
                                .oauth_provider_token_path(provider);
                            oauth_token_path = Some(tok_path.display().to_string());
                            match check_oauth_token_file(&tok_path) {
                                Ok(()) => {
                                    oauth_token_ok = Some(true);
                                }
                                Err(err) => {
                                    oauth_token_ok = Some(false);
                                    sync_error = Some(err);
                                }
                            }
                        }
                    }
                    Err(err) => {
                        sync_config_ok = false;
                        sync_kind_label = sync.kind.clone();
                        sync_error = Some(err);
                        if let Some(p) = sync.path.as_deref() {
                            sync_dir_ok = expand_tilde(p).is_dir();
                        }
                    }
                }
            }

            if !isolated || !sync_dir_ok || !sync_config_ok || oauth_token_ok == Some(false) {
                all_ok = false;
            }

            let configured_provider = c
                .embedding
                .provider
                .clone()
                .unwrap_or_else(|| "gemini".to_owned());
            let mut ready_ok = true;
            let mut mode_label = configured_provider.clone();
            let mut embedding_degraded = false;
            let mut fix_hint: Option<String> = None;

            let bearer = read_local_token(Some(c), &data_dir);
            let mut readyz_body_for_sync: Option<Value> = None;
            if let Some(base) = running_url.as_deref() {
                let mut req = http.get(format!("{base}/w/{name}/readyz"));
                if let Some(tok) = bearer.as_deref() {
                    req = req.bearer_auth(tok);
                }
                match req.send().await {
                    Ok(resp) => {
                        let ready = resp.status().is_success();
                        let body: Value = resp.json().await.unwrap_or(Value::Null);
                        readyz_body_for_sync = Some(body.clone());
                        // Reported on a degraded (503) workspace too.
                        if let Some(check) = sync_conflicts_check(name, &body) {
                            all_ok = false;
                            checks.push(check);
                        }
                        if !ready {
                            ready_ok = false;
                            all_ok = false;
                        }
                        if body["watch_degraded"].as_bool() == Some(true) {
                            ready_ok = false;
                            all_ok = false;
                        }
                        let semantic = body["components"]["semantic_search"]
                            .as_bool()
                            .unwrap_or(false);
                        mode_label = if !ready {
                            mode_label
                        } else if semantic {
                            "hybrid".to_owned()
                        } else {
                            if configured_provider != "zero" {
                                embedding_degraded = true;
                                all_ok = false;
                                let env_hint =
                                    provider_api_key_env(&configured_provider).unwrap_or("API key");
                                fix_hint = Some(format!(
                                    "configured embedding.provider `{configured_provider}` fell back to offline FTS because no key reached the daemon; set `[embedding] api_key_file` (in OS app data, never ~/Escurel/) or export {env_hint}, then restart or run `escurel admin embedding-reload`"
                                ));
                            }
                            "fts_only".to_owned()
                        };
                    }
                    Err(_) => {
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

            let pending_migration = match crate::sync::read_migration_journal(&data_dir, name) {
                Ok(Some(j)) if j.phase.is_unfinished() => {
                    all_ok = false;
                    let fix = format!(
                        "escurel sync recover --workspace {name} --resume  (or --rollback)"
                    );
                    checks.push(json!({
                        "name": format!("workspace:{name}:sync_migration"),
                        "ok": false,
                        "status": "migration_pending",
                        "detail": format!(
                            "unfinished sync migration (phase={}, {} -> {}); run `{fix}`",
                            j.phase.as_str(),
                            j.from_sync.kind,
                            j.to_sync.kind
                        ),
                        "phase": j.phase.as_str(),
                        "backup_archive": j.backup_archive,
                        "fix_hint": fix,
                    }));
                    Some(j)
                }
                Ok(_) => None,
                Err(e) => {
                    all_ok = false;
                    checks.push(json!({
                        "name": format!("workspace:{name}:sync_migration"),
                        "ok": false,
                        "status": "corrupt_journal",
                        "detail": error_text(&e),
                    }));
                    None
                }
            };

            let maint_status = match &lock {
                LockState::Running(info) => crate::sync::inspect_maintenance_status(&data_dir)
                    .ok()
                    .flatten()
                    .or_else(|| {
                        maintenance_operation(info).map(|op| crate::sync::MaintenanceLockStatus {
                            active: true,
                            purpose: op.to_owned(),
                            pid: info.pid,
                            url: info.url.clone(),
                            workspaces: info.workspaces.clone(),
                            started_at: info.started_at.clone(),
                        })
                    }),
                _ => None,
            };
            let sync_health = crate::sync::evaluate_workspace_sync_health(
                c,
                &data_dir,
                name,
                readyz_body_for_sync.as_ref(),
                maint_status.as_ref(),
                pending_migration.as_ref(),
            );
            let sync_health_ok = matches!(
                sync_health.state,
                crate::sync::SyncHealthState::LocalOnly
                    | crate::sync::SyncHealthState::Healthy
                    | crate::sync::SyncHealthState::Syncing
            );
            if !sync_health_ok {
                all_ok = false;
            }
            checks.push(json!({
                "name": format!("workspace:{name}:sync_health"),
                "ok": sync_health_ok,
                "status": sync_health.state.as_str(),
                "detail": sync_health,
            }));

            let workspace_dir = ws
                .sync
                .as_ref()
                .and_then(|s| s.path.as_deref())
                .map(|p| expand_tilde(p).display().to_string());
            if let Some(pack) = ws.pack.as_deref().filter(|_| sync_dir_ok) {
                let (root, external) = resolve_content_root(Some(c), &data_dir, name);
                // A cloud peer workspace gets its skills from the shared folder.
                if external || ws.sync.is_none() {
                    let check = pack_check(&root, name, pack, running_url.is_some());
                    if check["ok"] == json!(false) {
                        all_ok = false;
                    }
                    checks.push(check);
                }
            }
            let ws_ok = isolated
                && sync_dir_ok
                && sync_config_ok
                && oauth_token_ok != Some(false)
                && ready_ok
                && !embedding_degraded;
            checks.push(json!({
                "name": format!("workspace:{name}"),
                "ok": ws_ok,
                "status": if !ws_ok {
                    if embedding_degraded {
                        "degraded".to_owned()
                    } else {
                        "error".to_owned()
                    }
                } else {
                    mode_label
                },
                "detail": json!({
                    "workspace_dir": workspace_dir,
                    "isolated_db": isolated,
                    "sync_dir_exists": sync_dir_ok,
                    "sync_config_ok": sync_config_ok,
                    "sync_kind": sync_kind_label,
                    "oauth_token_ok": oauth_token_ok,
                    "oauth_token_path": oauth_token_path,
                    "sync_error": sync_error,
                    "embedding_degraded": embedding_degraded,
                    "fix_hint": fix_hint,
                    "ready": ready_ok,
                }),
            }));
        }
    }

    let runner = runner_status_json(cfg.as_ref(), &data_dir);
    if runner["running"].as_bool() == Some(true)
        && let Some(rurl) = runner["url"].as_str()
    {
        let runner_health_ok = http
            .get(format!("{rurl}/healthz"))
            .send()
            .await
            .is_ok_and(|r| r.status().is_success());
        if !runner_health_ok {
            all_ok = false;
        }
        checks.push(json!({
            "name": "runner_status",
            "ok": runner_health_ok,
            "status": if runner_health_ok { "running" } else { "unreachable" },
            "detail": format!(
                "pid={} url={} harness={}",
                runner["pid"],
                rurl,
                runner["default_harness"].as_str().unwrap_or("unknown")
            ),
        }));
    }

    // Check: outbound network proxy & additive CA diagnostics (never prints credentials).
    let proxy_check = {
        let default_section = escurel_local::NetworkProxySection::default();
        let section = cfg
            .as_ref()
            .and_then(|c| c.network.proxy.as_ref())
            .unwrap_or(&default_section);
        let probe_url = crate::proxy_cmd::default_proxy_probe_url(&data_dir);
        match escurel_net::build_proxy_config(section, None, None).and_then(|pcfg| {
            escurel_net::diagnose_proxy(&pcfg, &probe_url, escurel_net::has_proxy_password())
        }) {
            Ok((diag, detail)) => {
                let has_warn = diag.warning.is_some();
                json!({
                    "name": "network_proxy",
                    "ok": true,
                    "status": if has_warn { "warning" } else { "ok" },
                    "detail": detail,
                    "proxy": diag,
                })
            }
            Err(e) => {
                all_ok = false;
                json!({
                    "name": "network_proxy",
                    "ok": false,
                    "status": "invalid",
                    "detail": e.to_string(),
                })
            }
        }
    };
    checks.push(proxy_check);

    Ok(json!({
        "ok": all_ok,
        "checks": checks,
        "runner": runner,
    }))
}

/// The doctor check that the starter `pack` of a workspace has been seeded.
fn pack_check(root: &Path, workspace: &str, pack: &str, server_running: bool) -> Value {
    let name = format!("workspace:{workspace}:pack");
    let embedded = pack == "personal-kb";
    let skills_dir = root.join("markdown").join("skills");
    let skill_files = std::fs::read_dir(&skills_dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_file() && p.extension().is_some_and(|x| x == "md"))
        .count();
    let has_document = skills_dir.join("document.md").is_file();
    if skill_files > 0 && (has_document || !embedded) {
        let document = if embedded {
            ", document.md present"
        } else {
            ""
        };
        return json!({
            "name": name,
            "ok": true,
            "status": "ok",
            "detail": format!("{pack} seeded ({skill_files} skill file(s){document})"),
        });
    }

    let missing = if skill_files == 0 {
        "no user skill files found"
    } else {
        "missing `document.md`"
    };
    let consequence = if embedded {
        "document ingest will fail with no_handler_skill until the pack is seeded"
    } else {
        "its skills are unavailable until the pack is seeded"
    };
    // Only personal-kb is embedded in the server binary.
    let which = if embedded { "embedded " } else { "" };
    let command = if server_running {
        "escurel down && escurel up"
    } else {
        "escurel up"
    };
    let fix_hint = format!("run `{command}` to auto-seed the {which}{pack} pack");
    json!({
        "name": name,
        "ok": false,
        "status": "pack_not_seeded",
        "detail": format!(
            "pack `{pack}` is configured, but {} ({missing}); {consequence}; {fix_hint}",
            skills_dir.display()
        ),
        "fix_hint": fix_hint,
    })
}

/// The doctor check for unresolved sync conflict copies in a `/readyz` body.
fn sync_conflicts_check(workspace: &str, readyz: &Value) -> Option<Value> {
    let copies = |section: &str, copy: &str, base: &str| -> Vec<String> {
        readyz[section]["conflicts"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|c| {
                let path = c[copy]
                    .as_str()
                    .map_or_else(|| c.to_string(), str::to_owned);
                match c[base].as_str() {
                    Some(base) => format!("{path} (conflicts with {base})"),
                    None => path,
                }
            })
            .collect()
    };
    let mut conflicts = copies("watch", "path", "base_path");
    conflicts.extend(copies("peer_sync", "conflict_remote_path", "remote_path"));
    if conflicts.is_empty() {
        return None;
    }
    let notices: Vec<&str> = readyz["notices"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|n| n.ends_with("_conflicts"))
        .collect();
    Some(json!({
        "name": format!("workspace:{workspace}:sync_conflicts"),
        "ok": false,
        "status": "conflicts",
        "detail": format!("{} unresolved: {}", conflicts.len(), conflicts.join(", ")),
        "conflicts": conflicts,
        "notices": notices,
        "fix_hint": "merge each conflict copy into its base page, then delete the copy",
    }))
}

fn check_oauth_token_file(path: &Path) -> std::result::Result<(), String> {
    verify_token_permissions(path).map_err(|e| e.to_string())?;
    let raw = std::fs::read(path)
        .map_err(|e| format!("failed to read OAuth token {}: {e}", path.display()))?;
    let token: StoredToken = serde_json::from_slice(&raw)
        .map_err(|e| format!("invalid OAuth token JSON {}: {e}", path.display()))?;
    if token.access_token.expose().trim().is_empty() {
        return Err(format!(
            "OAuth token {} has empty access_token",
            path.display()
        ));
    }
    Ok(())
}

pub async fn cmd_mirror(
    cmd: MirrorCmd,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
) -> Result<Value> {
    match cmd {
        MirrorCmd::Login(args) => cmd_mirror_login(args, cli_workspace, cli_config).await,
    }
}

async fn cmd_mirror_login(
    args: MirrorLoginArgs,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
) -> Result<Value> {
    let res = crate::sync::execute_sync_login(
        crate::sync::SyncLoginArgs {
            provider: args.provider,
            client_id: args.client_id,
            client_secret_file: args.client_secret_file,
            folder: args.folder,
            device_name: args.device_name,
            sync_secs: args.sync_secs,
            device_code_url: args.device_code_url,
            token_url: args.token_url,
            api_base: args.api_base,
            emit_device_code_json: false,
            apply_config: true,
            dry_run: args.dry_run,
        },
        cli_workspace,
        cli_config,
    )
    .await?;

    Ok(json!({
        "status": if res.dry_run { "dry_run" } else { "logged_in" },
        "workspace": res.workspace,
        "config_path": res.config_path.display().to_string(),
        "token_path": res.token_path.display().to_string(),
        "sync": res.sync,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toml_path(p: &Path) -> String {
        toml::Value::String(p.display().to_string()).to_string()
    }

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
data_dir = {}
listen_http = "127.0.0.1:8080"
default_workspace = "personal"

[workspaces.personal]
pack = "personal-kb"
"#,
                toml_path(&data_dir)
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

        // Default (cli_server = None) when server.lock IS NOT held omits auto-token.
        let (unheld_url, unheld_tok) =
            resolve_client_target_parts(None, None, Some("personal"), Some(&cfg_path)).unwrap();
        assert_eq!(unheld_url, "http://127.0.0.1:8080/w/personal");
        assert_eq!(
            unheld_tok, "",
            "unheld server.lock must NOT auto-attach local token"
        );

        // Hold server.lock to prove live local daemon ownership.
        let _lock = LocalInstanceLock::acquire(
            &escurel_local::server_lock_path(&data_dir),
            "http://127.0.0.1:8080",
            &["personal".to_owned()],
        )
        .unwrap();

        // Default (cli_server = None) targeting live local daemon DOES auto-load local token.
        let (local_url, local_tok) =
            resolve_client_target_parts(None, None, Some("personal"), Some(&cfg_path)).unwrap();
        assert_eq!(local_url, "http://127.0.0.1:8080/w/personal");
        assert_eq!(local_tok, "local-secret-bearer-token");

        // Explicit --server matching the live local daemon URL also loads it.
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
    async fn down_force_tries_http_shutdown_first_and_escalates_on_timeout() {
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};

        let dir = tempfile::TempDir::new().unwrap();
        let data_dir = dir.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();

        // Mock loopback /shutdown listener that returns 200 OK but keeps server.lock held.
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let server_task = tokio::spawn(async move {
            if let Ok((mut sock, _)) = listener.accept().await {
                let mut buf = [0u8; 1024];
                let _ = sock.read(&mut buf).await;
                let _ = sock
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}")
                    .await;
            }
        });

        let info = ServerLockInfo {
            pid: 99999,
            url: format!("http://{addr}"),
            workspaces: vec!["personal".into()],
            started_at: "2026-12-19T00:00:00Z".to_owned(),
        };
        let lock = LocalInstanceLock::acquire(
            &escurel_local::server_lock_path(&data_dir),
            &info.url,
            &info.workspaces,
        )
        .unwrap();

        let mut signals: Vec<(u32, bool)> = Vec::new();
        let err = stop_daemon_with_timeouts(
            &data_dir,
            &info,
            Some("tok"),
            true,
            Duration::from_millis(30),
            Duration::from_millis(30),
            |pid, force| {
                signals.push((pid, force));
                Ok(())
            },
        )
        .await
        .unwrap_err();

        // Because /shutdown succeeded, signal_pid MUST NOT have been called with (99999, false)
        // first — ONLY escalated once to (99999, true) after graceful timeout!
        assert_eq!(signals, vec![(99999, true)]);
        assert!(err.to_string().contains("still holds server.lock"));
        drop(lock);
        server_task.abort();
    }

    #[tokio::test]
    async fn wait_for_unlock_bounded_bails_instead_of_looping_on_force() {
        let dir = tempfile::TempDir::new().unwrap();
        let lock_path = dir.path().join("server.lock");
        let lock = LocalInstanceLock::acquire(
            &lock_path,
            "http://127.0.0.1:8080",
            &["personal".to_owned()],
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
        drop(lock);
    }

    #[tokio::test]
    async fn lossless_config_roundtrip_across_workspace_and_mirror_commands() {
        let dir = tempfile::TempDir::new().unwrap();
        let data_dir = dir.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let sync_p = dir.path().join("OneDrive-Personal");
        let sync_t = dir.path().join("OneDrive-Team");
        std::fs::create_dir_all(&sync_p).unwrap();
        std::fs::create_dir_all(&sync_t).unwrap();

        let cfg_path = dir.path().join("config.toml");
        std::fs::write(
            &cfg_path,
            format!(
                r#"
[server]
mode = "local"
data_dir = {data}
listen_http = "127.0.0.1:8080"
default_workspace = "personal"
rebuild_index_on_boot = "if-missing"

[embedding]
provider = "openai"
model = "text-embedding-3-small"
dim = 1536

[auth]
oidc_issuer = "https://auth.example.com"
oidc_audience = "escurel"

[storage]
backend = "s3"
s3_bucket = "corp-bucket"

[retrieval]
rerank = "bge"
two_pass = true

[observability]
metrics_listen = "127.0.0.1:9090"

[ingest]
contextualize = "structural"

[mirror]
mode = "peer"

[workspaces.personal]
pack = "personal-kb"

[workspaces.personal.sync]
kind = "local_folder"
path = {sync_p}
debounce_ms = 650
ignore = [".obsidian/**", "*.tmp"]
"#,
                data = toml_path(&data_dir),
                sync_p = toml_path(&sync_p),
            ),
        )
        .unwrap();

        cmd_workspace(
            WorkspaceCmd::Add {
                name: "acme-team".to_owned(),
                pack: PackArg::ProjectMemory,
                sync_dir: Some(sync_t),
            },
            Some(&cfg_path),
        )
        .unwrap();
        cmd_workspace(
            WorkspaceCmd::Use {
                name: "acme-team".to_owned(),
            },
            Some(&cfg_path),
        )
        .unwrap();
        cmd_mirror(
            MirrorCmd::Login(MirrorLoginArgs {
                provider: MirrorProviderArg::Onedrive,
                folder: Some("Escurel/Acme".to_owned()),
                client_id: None,
                client_secret_file: None,
                device_name: None,
                sync_secs: None,
                device_code_url: None,
                token_url: None,
                api_base: None,
                dry_run: true,
            }),
            Some("acme-team"),
            Some(&cfg_path),
        )
        .await
        .unwrap();
        cmd_workspace(
            WorkspaceCmd::Remove {
                name: "acme-team".to_owned(),
                purge: false,
            },
            Some(&cfg_path),
        )
        .unwrap();

        let saved = std::fs::read_to_string(&cfg_path).unwrap();
        let parsed: toml::Value = toml::from_str(&saved).unwrap();
        assert_eq!(
            parsed["server"]["rebuild_index_on_boot"].as_str(),
            Some("if-missing")
        );
        assert_eq!(parsed["embedding"]["dim"].as_integer(), Some(1536));
        assert_eq!(
            parsed["auth"]["oidc_issuer"].as_str(),
            Some("https://auth.example.com")
        );
        assert_eq!(parsed["auth"]["oidc_audience"].as_str(), Some("escurel"));
        assert_eq!(parsed["storage"]["backend"].as_str(), Some("s3"));
        assert_eq!(parsed["storage"]["s3_bucket"].as_str(), Some("corp-bucket"));
        assert_eq!(parsed["retrieval"]["rerank"].as_str(), Some("bge"));
        assert_eq!(parsed["retrieval"]["two_pass"].as_bool(), Some(true));
        assert_eq!(
            parsed["observability"]["metrics_listen"].as_str(),
            Some("127.0.0.1:9090")
        );
        assert_eq!(
            parsed["ingest"]["contextualize"].as_str(),
            Some("structural")
        );
        assert_eq!(parsed["mirror"]["mode"].as_str(), Some("peer"));
        assert_eq!(
            parsed["workspaces"]["personal"]["sync"]["debounce_ms"].as_integer(),
            Some(650)
        );
        assert_eq!(
            parsed["workspaces"]["personal"]["sync"]["ignore"][0].as_str(),
            Some(".obsidian/**")
        );
    }

    #[test]
    fn resolve_local_info_omits_auto_token_when_server_lock_not_held() {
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
data_dir = {}
listen_http = "127.0.0.1:8080"
default_workspace = "personal"

[workspaces.personal]
pack = "personal-kb"
"#,
                toml_path(&data_dir)
            ),
        )
        .unwrap();

        // Without server.lock held, auto-token MUST NOT be attached.
        let unheld = resolve_local_info(None, None, Some("personal"), Some(&cfg_path)).unwrap();
        assert!(!unheld.server_running);
        assert_eq!(unheld.token, None);

        // Explicit --token is still honored when server.lock is not held.
        let explicit = resolve_local_info(
            None,
            Some("explicit-tok"),
            Some("personal"),
            Some(&cfg_path),
        )
        .unwrap();
        assert_eq!(explicit.token.as_deref(), Some("explicit-tok"));
    }

    #[tokio::test]
    async fn doctor_fails_when_sync_dir_missing_or_listen_non_loopback() {
        let dir = tempfile::TempDir::new().unwrap();
        let data_dir = dir.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let token_path = data_dir.join("token");
        write_secret_0600(&token_path, "doctor-test-token\n").unwrap();

        let missing_sync = dir.path().join("does-not-exist-sync");
        let cfg_path = dir.path().join("config.toml");
        std::fs::write(
            &cfg_path,
            format!(
                r#"
[server]
mode = "local"
data_dir = {}
listen_http = "0.0.0.0:8080"
default_workspace = "personal"

[workspaces.personal]
pack = "personal-kb"

[workspaces.personal.sync]
kind = "local_folder"
path = {}
"#,
                toml_path(&data_dir),
                toml_path(&missing_sync),
            ),
        )
        .unwrap();

        let report = cmd_doctor(DoctorArgs { server_bin: None }, Some(&cfg_path))
            .await
            .unwrap();
        assert_eq!(report["ok"], json!(false));
        let checks = report["checks"].as_array().unwrap();
        let ws_check = checks
            .iter()
            .find(|c| c["name"] == "workspace:personal")
            .unwrap();
        assert_eq!(
            ws_check["ok"],
            json!(false),
            "missing sync_dir must fail ws_ok: {ws_check}"
        );
        let listen_check = checks.iter().find(|c| c["name"] == "listen").unwrap();
        assert_eq!(
            listen_check["ok"],
            json!(false),
            "non-loopback listen must fail doctor: {listen_check}"
        );
    }

    #[test]
    fn workspace_remove_purge_refuses_when_server_lock_held() {
        let dir = tempfile::TempDir::new().unwrap();
        let data_dir = dir.path().join("data");
        let acme_dir = data_dir.join("workspaces").join("acme");
        std::fs::create_dir_all(&acme_dir).unwrap();
        std::fs::write(acme_dir.join("sentinel.txt"), "keep").unwrap();

        let lock_path = data_dir.join("server.lock");
        let lock = LocalInstanceLock::acquire(
            &lock_path,
            "http://127.0.0.1:8080",
            &["personal".into(), "acme".into()],
        )
        .unwrap();

        let cfg_path = dir.path().join("config.toml");
        std::fs::write(
            &cfg_path,
            format!(
                r#"
[server]
mode = "local"
data_dir = {}
default_workspace = "personal"

[workspaces.personal]
pack = "personal-kb"

[workspaces.acme]
pack = "personal-kb"
"#,
                toml_path(&data_dir)
            ),
        )
        .unwrap();

        let err = cmd_workspace(
            WorkspaceCmd::Remove {
                name: "acme".to_owned(),
                purge: true,
            },
            Some(&cfg_path),
        )
        .unwrap_err();
        assert!(
            err.to_string().contains("running") || err.to_string().contains("lock"),
            "got: {err}"
        );
        assert!(
            acme_dir.join("sentinel.txt").exists(),
            "purged despite held lock!"
        );
        drop(lock);
    }

    #[test]
    fn embedding_set_rejects_api_key_file_inside_workspace_sync_dir() {
        let dir = tempfile::TempDir::new().unwrap();
        let data_dir = dir.path().join("data");
        let sync_dir = dir.path().join("Escurel/personal");
        let cfg_path = dir.path().join("config.toml");
        std::fs::create_dir_all(&data_dir).unwrap();
        std::fs::create_dir_all(&sync_dir).unwrap();
        let bad_key = sync_dir.join("gemini.key");
        std::fs::write(&bad_key, "fake-key").unwrap();

        std::fs::write(
            &cfg_path,
            format!(
                r#"[server]
mode = "local"
data_dir = {}
listen_http = "127.0.0.1:0"
default_workspace = "personal"

[embedding]
provider = "zero"

[workspaces.personal]
pack = "personal-kb"

[workspaces.personal.sync]
kind = "local_folder"
path = {}
"#,
                toml_path(&data_dir),
                toml_path(&sync_dir),
            ),
        )
        .unwrap();

        let err = cmd_embedding(
            EmbeddingCmd::Set(EmbeddingSetArgs {
                provider: ProviderArg::Gemini,
                model: None,
                api_key_file: Some(bad_key),
            }),
            Some(&cfg_path),
        )
        .unwrap_err();
        assert!(
            err.to_string().contains("sync") || err.to_string().contains("workspace"),
            "unexpected error: {err}"
        );

        let good_key = data_dir.join("gemini.key");
        std::fs::write(&good_key, "fake-key").unwrap();
        let ok = cmd_embedding(
            EmbeddingCmd::Set(EmbeddingSetArgs {
                provider: ProviderArg::Gemini,
                model: None,
                api_key_file: Some(good_key.clone()),
            }),
            Some(&cfg_path),
        )
        .unwrap();
        assert_eq!(ok["api_key_file"], good_key.display().to_string());
    }

    #[test]
    fn resolve_local_info_unknown_workspace_lists_declared_workspaces() {
        let dir = tempfile::TempDir::new().unwrap();
        let data_dir = dir.path().join("data");
        let cfg_path = dir.path().join("config.toml");
        std::fs::create_dir_all(&data_dir).unwrap();
        std::fs::write(
            &cfg_path,
            format!(
                r#"[server]
mode = "local"
data_dir = {}
default_workspace = "personal"

[workspaces.personal]
pack = "personal-kb"

[workspaces.work]
pack = "project-memory"
"#,
                toml_path(&data_dir)
            ),
        )
        .unwrap();

        let err = resolve_local_info(None, None, Some("missing"), Some(&cfg_path)).unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.contains("personal") && msg.contains("work"),
            "expected declared workspaces in error, got: {msg}"
        );
    }

    #[test]
    fn rotate_log_and_read_log_tail_cap_bytes() {
        let dir = tempfile::TempDir::new().unwrap();
        let log_path = dir.path().join("server.log");
        let payload = format!("{}TAIL_MARKER\n", "x".repeat(2048));
        std::fs::write(&log_path, &payload).unwrap();

        let tail = read_log_tail_capped(&log_path, 128);
        assert!(tail.len() <= 128, "tail exceeded cap: {}", tail.len());
        assert!(tail.contains("TAIL_MARKER"), "tail lost end marker: {tail}");

        rotate_log_if_large(&log_path, 1024).unwrap();
        assert!(!log_path.exists(), "oversized log must be rotated");
        assert!(dir.path().join("server.log.old").is_file());
    }

    #[tokio::test]
    async fn doctor_warns_when_personal_kb_pack_not_seeded_and_passes_when_seeded() {
        let dir = tempfile::TempDir::new().unwrap();
        let data_dir = dir.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        write_secret_0600(&data_dir.join("token"), "doctor-pack-test-token\n").unwrap();

        let sync_dir = dir.path().join("personal-sync");
        std::fs::create_dir_all(sync_dir.join("markdown").join("skills")).unwrap();

        let cfg_path = dir.path().join("config.toml");
        std::fs::write(
            &cfg_path,
            format!(
                r#"
[server]
mode = "local"
data_dir = {}
listen_http = "127.0.0.1:8080"
default_workspace = "personal"

[workspaces.personal]
pack = "personal-kb"

[workspaces.personal.sync]
kind = "local_folder"
path = {}
"#,
                toml_path(&data_dir),
                toml_path(&sync_dir),
            ),
        )
        .unwrap();

        let unseeded = cmd_doctor(DoctorArgs { server_bin: None }, Some(&cfg_path))
            .await
            .unwrap();
        let checks = unseeded["checks"].as_array().unwrap();
        let pack_check = checks
            .iter()
            .find(|c| c["name"] == "workspace:personal:pack")
            .unwrap_or_else(|| panic!("expected workspace:personal:pack check in {unseeded}"));
        assert_eq!(pack_check["ok"], json!(false), "{pack_check}");
        assert_eq!(
            pack_check["status"],
            json!("pack_not_seeded"),
            "{pack_check}"
        );
        assert_eq!(unseeded["ok"], json!(false), "{unseeded}");

        std::fs::write(
            sync_dir.join("markdown").join("skills").join("document.md"),
            "---\nkind: skill\nid: document\nsummary: Uploaded document\n---\n",
        )
        .unwrap();

        let seeded = cmd_doctor(DoctorArgs { server_bin: None }, Some(&cfg_path))
            .await
            .unwrap();
        let pack_check_ok = seeded["checks"]
            .as_array()
            .unwrap()
            .iter()
            .find(|c| c["name"] == "workspace:personal:pack")
            .unwrap_or_else(|| panic!("expected workspace:personal:pack check in {seeded}"));
        assert_eq!(pack_check_ok["ok"], json!(true), "{pack_check_ok}");
    }

    #[test]
    fn auto_selection_skips_harnesses_that_cannot_run() {
        assert!(harness_auto_selectable("claude", false));
        assert!(!harness_auto_selectable("gemini", false));
        assert!(harness_auto_selectable("gemini", true));
        assert!(!harness_auto_selectable("pi", true));
        assert!(!harness_auto_selectable("echo", true));
    }

    #[cfg(unix)]
    #[test]
    fn stop_pid_captures_the_tools_own_output() {
        // Above the kernel's PID limit, so no such process can exist.
        let err = stop_pid(999_999_999, false).unwrap_err().to_string();
        assert!(err.starts_with("failed to signal pid 999999999 with -TERM: "));
        assert!(err.len() > "failed to signal pid 999999999 with -TERM: ".len());
    }

    #[test]
    fn read_log_tail_strips_ansi() {
        let dir = tempfile::TempDir::new().unwrap();
        let log = dir.path().join("server.log");
        std::fs::write(
            &log,
            "\u{1b}[2mts\u{1b}[0m \u{1b}[33mWARN\u{1b}[0m low\nend\u{1b}\n",
        )
        .unwrap();
        assert_eq!(read_log_tail(&log), "ts WARN low\nend");
    }

    #[test]
    fn sync_conflicts_check_covers_watch_and_peer_sync() {
        assert!(sync_conflicts_check("w", &json!({"watch": {"conflicts": []}})).is_none());
        let check = sync_conflicts_check(
            "w",
            &json!({
                "notices": ["watch_conflicts", "peer_conflicts", "peer_sync_errors"],
                "watch": {"conflicts": [{"path": "a (1).md", "kind": "google_drive"}]},
                "peer_sync": {"conflicts": [
                    {"remote_path": "b.md", "conflict_remote_path": "b.conflict-x-1.md"}
                ]},
            }),
        )
        .unwrap();
        assert_eq!(check["name"], "workspace:w:sync_conflicts");
        assert_eq!(
            check["conflicts"],
            json!(["a (1).md", "b.conflict-x-1.md (conflicts with b.md)"])
        );
        assert_eq!(
            check["notices"],
            json!(["watch_conflicts", "peer_conflicts"])
        );
    }

    #[test]
    fn detect_harnesses_with_builtins_finds_echo_and_pi() {
        let dir = tempfile::TempDir::new().unwrap();
        let bin_dir = dir.path().join("bin");
        let path_dir = dir.path().join("path");
        let runner_dir = dir.path().join("runner");
        let override_dir = dir.path().join("override");
        for d in [&bin_dir, &path_dir, &runner_dir, &override_dir] {
            std::fs::create_dir_all(d).unwrap();
        }
        let echo_name = if cfg!(windows) {
            "escurel-echo-harness.exe"
        } else {
            "escurel-echo-harness"
        };
        let pi_name = if cfg!(windows) { "pi.exe" } else { "pi" };

        let echo_override = override_dir.join(echo_name);
        let echo_sibling = bin_dir.join(echo_name);
        let echo_runner_sib = runner_dir.join(echo_name);
        let echo_path = path_dir.join(echo_name);
        let pi_path = path_dir.join(pi_name);
        let fake_exe = bin_dir.join("escurel");
        let fake_runner = runner_dir.join("escurel-runner");

        for f in [
            &echo_override,
            &echo_sibling,
            &echo_runner_sib,
            &echo_path,
            &pi_path,
            &fake_exe,
            &fake_runner,
        ] {
            std::fs::write(f, b"stub").unwrap();
        }

        let base = vec![DetectedHarness {
            name: "claude".to_owned(),
            path: PathBuf::from("/usr/bin/claude"),
        }];

        // 1. Env override wins for echo; pi discovered on PATH; base order preserved.
        let found = detect_harnesses_with_builtins(
            base.clone(),
            Some(echo_override.as_os_str()),
            Some(&fake_exe),
            Some(&fake_runner),
            Some(path_dir.as_os_str()),
            &[],
        );
        assert_eq!(found[0].name, "claude");
        let pi = found.iter().find(|h| h.name == "pi").unwrap();
        assert_eq!(pi.path, pi_path);
        let echo = found.iter().find(|h| h.name == "echo").unwrap();
        assert_eq!(echo.path, echo_override);

        // 2. Sibling next to escurel wins when env override absent.
        let found_sib = detect_harnesses_with_builtins(
            base.clone(),
            None,
            Some(&fake_exe),
            Some(&fake_runner),
            Some(path_dir.as_os_str()),
            &[],
        );
        assert_eq!(
            found_sib.iter().find(|h| h.name == "echo").unwrap().path,
            echo_sibling
        );

        // 3. Sibling next to escurel-runner wins when not next to escurel.
        std::fs::remove_file(&echo_sibling).unwrap();
        let found_rsib = detect_harnesses_with_builtins(
            base.clone(),
            None,
            Some(&fake_exe),
            Some(&fake_runner),
            Some(path_dir.as_os_str()),
            &[],
        );
        assert_eq!(
            found_rsib.iter().find(|h| h.name == "echo").unwrap().path,
            echo_runner_sib
        );

        // 4. Falls back to PATH when siblings absent.
        std::fs::remove_file(&echo_runner_sib).unwrap();
        let found_path = detect_harnesses_with_builtins(
            base,
            None,
            Some(&fake_exe),
            Some(&fake_runner),
            Some(path_dir.as_os_str()),
            &[],
        );
        assert_eq!(
            found_path.iter().find(|h| h.name == "echo").unwrap().path,
            echo_path
        );
    }

    #[tokio::test]
    async fn cmd_status_reports_config_exists_before_and_after_init() {
        let tmp = tempfile::TempDir::new().unwrap();
        let config_path = tmp.path().join("config.toml");

        let before = cmd_status(Some(&config_path)).await.unwrap();
        assert_eq!(before["config_exists"], false);
        assert_eq!(before["workspaces"].as_array().unwrap().len(), 0);

        let data_dir = tmp.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let cfg = LocalConfig {
            server: ServerSection {
                mode: Some("local".to_owned()),
                data_dir: Some(data_dir.display().to_string()),
                default_workspace: Some("personal".to_owned()),
                ..Default::default()
            },
            ..Default::default()
        };
        save_config(&config_path, &cfg).unwrap();

        let after = cmd_status(Some(&config_path)).await.unwrap();
        assert_eq!(after["config_exists"], true);
    }

    #[test]
    fn render_runner_launchd_plist_targets_aqua_and_escapes_xml() {
        let envs = vec![
            ("PATH".to_owned(), "/opt/homebrew/bin:/usr/bin".to_owned()),
            (
                "ESCUREL_RUNNER_TOKEN_FILE".to_owned(),
                "/Users/a&b/Library/Application Support/escurel/token".to_owned(),
            ),
            ("HOME".to_owned(), "/Users/a&b".to_owned()),
        ];
        let plist = render_runner_launchd_plist(
            "io.escurel.runner",
            Path::new("/Applications/Escurel.app/Contents/Helpers/escurel-runner"),
            Path::new("/Users/a&b/Library/Application Support/escurel/runner.log"),
            &envs,
        );
        assert!(plist.contains("<key>LimitLoadToSessionType</key>\n    <string>Aqua</string>"));
        assert!(plist.contains("<key>RunAtLoad</key>\n    <true/>"));
        assert!(plist.contains("<key>KeepAlive</key>\n    <false/>"));
        assert!(plist.contains("/Users/a&amp;b/Library/Application Support/escurel/token"));
        assert!(plist.contains("/Users/a&amp;b/Library/Application Support/escurel/runner.log"));
        assert!(!plist.contains("ANTHROPIC_API_KEY"));
        assert!(!plist.contains("ESCUREL_RUNNER_TOKEN<"));
    }

    #[test]
    fn parse_launchctl_service_pid_extracts_pid() {
        let sample = r#"
gui/501/io.escurel.runner = {
    active count = 1
    state = running
    pid = 18421
    last exit code = (never exited)
}
"#;
        assert_eq!(parse_launchctl_service_pid(sample), Some(18421));
        assert_eq!(parse_launchctl_service_pid("state = waiting\n"), None);
    }

    #[test]
    fn parse_launchctl_kickstart_pid_handles_spawned_and_plain_formats() {
        assert_eq!(
            parse_launchctl_kickstart_pid("service spawned with pid: 18421\n"),
            Some(18421)
        );
        assert_eq!(parse_launchctl_kickstart_pid("18421\n"), Some(18421));
        assert_eq!(parse_launchctl_kickstart_pid("pid = 18421\n"), Some(18421));
        assert_eq!(
            parse_launchctl_kickstart_pid(
                "Could not find service \"io.escurel.runner\" in domain for user gui: 501\n"
            ),
            None
        );
        assert_eq!(parse_launchctl_kickstart_pid("0\n"), None);
        assert_eq!(parse_launchctl_kickstart_pid(""), None);
    }

    #[test]
    fn parse_launchctl_service_summary_extracts_state_and_exit_code() {
        let sample = r#"
gui/501/io.escurel.runner = {
    active count = 0
    state = spawn scheduled
    last exit code = (never exited)
}
"#;
        assert_eq!(
            parse_launchctl_service_summary(sample).as_deref(),
            Some("state = spawn scheduled; last exit code = (never exited)")
        );
        assert_eq!(parse_launchctl_service_summary("active count = 0\n"), None);
    }

    #[test]
    fn stop_pid_refuses_pid_zero() {
        let err_soft = stop_pid(0, false).unwrap_err().to_string();
        assert!(err_soft.contains("refusing to signal pid 0"), "{err_soft}");
        let err_force = stop_pid(0, true).unwrap_err().to_string();
        assert!(
            err_force.contains("refusing to signal pid 0"),
            "{err_force}"
        );
    }

    #[test]
    fn enriched_runner_path_appends_well_known_dirs_without_duplicates() {
        let p = enriched_runner_path_for(
            Some("/usr/bin:/bin:/opt/homebrew/bin"),
            Some("/Users/jr"),
            true,
        );
        assert_eq!(
            p,
            "/usr/bin:/bin:/opt/homebrew/bin:/usr/local/bin:/Users/jr/.local/bin:/Users/jr/.npm-global/bin:/Users/jr/.cargo/bin"
        );
    }

    #[test]
    fn solo_runner_poll_interval_defaults_to_30s_and_honors_overrides() {
        assert_eq!(resolve_solo_runner_poll_secs(None, None), 30);
        assert_eq!(
            format!("{}s", resolve_solo_runner_poll_secs(None, None)),
            "30s"
        );
        assert_eq!(resolve_solo_runner_poll_secs(None, Some(12)), 12);
        assert_eq!(resolve_solo_runner_poll_secs(Some(5), Some(12)), 5);
        assert_eq!(resolve_solo_runner_poll_secs(Some(0), None), 1);
    }

    #[test]
    fn runner_profile_env_sets_default_harness_model_only_and_defaults_allow_model_star() {
        let cfg = LocalConfig::default();
        let default_args = RunnerUpArgs {
            harness: None,
            allow_harness: None,
            name: None,
            model: None,
            thinking: None,
            labels: None,
            exclusive: false,
            no_exclusive: false,
            allow_model: None,
            listen: None,
            runner_bin: None,
            poll_interval_secs: None,
            timeout_secs: 15,
        };
        let resolved_default =
            resolve_solo_runner_profile(&default_args, &cfg.runner, "claude").unwrap();
        let mut env_default = Vec::new();
        append_runner_profile_env(&mut env_default, "claude", &resolved_default);
        assert!(env_default.contains(&("ESCUREL_RUNNER_MODEL_ALLOW".to_owned(), "*".to_owned())));
        assert!(env_default.contains(&("ESCUREL_RUNNER_EXCLUSIVE".to_owned(), "false".to_owned())));
        assert!(!env_default.iter().any(|(k, _)| k == "ESCUREL_RUNNER_NAME"));
        assert!(
            !env_default
                .iter()
                .any(|(k, _)| k == "ESCUREL_RUNNER_THINKING")
        );
        assert!(
            !env_default
                .iter()
                .any(|(k, _)| k == "ESCUREL_RUNNER_LABELS")
        );
        assert!(!env_default.iter().any(|(k, _)| k.ends_with("_MODEL")));

        let args = RunnerUpArgs {
            name: Some("MacBook Air".to_owned()),
            model: Some("opus".to_owned()),
            thinking: Some("high".to_owned()),
            labels: Some("host:mac, tier:deep".to_owned()),
            exclusive: true,
            ..default_args
        };
        let resolved = resolve_solo_runner_profile(&args, &cfg.runner, "claude").unwrap();
        let mut env = Vec::new();
        append_runner_profile_env(&mut env, "claude", &resolved);
        assert!(env.contains(&("ESCUREL_RUNNER_NAME".to_owned(), "MacBook Air".to_owned())));
        assert!(env.contains(&("ESCUREL_RUNNER_CLAUDE_MODEL".to_owned(), "opus".to_owned())));
        assert!(
            !env.iter().any(|(k, _)| k == "ESCUREL_RUNNER_CODEX_MODEL"),
            "must only set model env var for the active default harness: {env:?}"
        );
        assert!(env.contains(&("ESCUREL_RUNNER_THINKING".to_owned(), "high".to_owned())));
        assert!(env.contains(&(
            "ESCUREL_RUNNER_LABELS".to_owned(),
            "host:mac,tier:deep".to_owned()
        )));
        assert!(env.contains(&("ESCUREL_RUNNER_EXCLUSIVE".to_owned(), "true".to_owned())));
        assert!(env.contains(&("ESCUREL_RUNNER_MODEL_ALLOW".to_owned(), "*".to_owned())));

        // Config exclusive=true overridden by --no-exclusive, and codex default harness model + narrowed allowed_models.
        let mut cfg_with_runner = LocalConfig::default();
        cfg_with_runner.runner.exclusive = Some(true);
        cfg_with_runner.runner.allowed_models = Some(vec!["o3".to_owned(), "gpt-5.4".to_owned()]);
        cfg_with_runner.runner.default_model = Some("o3".to_owned());
        let no_excl_args = RunnerUpArgs {
            no_exclusive: true,
            harness: None,
            allow_harness: None,
            name: None,
            model: None,
            thinking: None,
            labels: None,
            exclusive: false,
            allow_model: None,
            listen: None,
            runner_bin: None,
            poll_interval_secs: None,
            timeout_secs: 15,
        };
        let resolved_codex =
            resolve_solo_runner_profile(&no_excl_args, &cfg_with_runner.runner, "codex").unwrap();
        let mut env_codex = Vec::new();
        append_runner_profile_env(&mut env_codex, "codex", &resolved_codex);
        assert!(env_codex.contains(&("ESCUREL_RUNNER_CODEX_MODEL".to_owned(), "o3".to_owned())));
        assert!(
            !env_codex
                .iter()
                .any(|(k, _)| k == "ESCUREL_RUNNER_CLAUDE_MODEL")
        );
        assert!(env_codex.contains(&("ESCUREL_RUNNER_EXCLUSIVE".to_owned(), "false".to_owned())));
        assert!(env_codex.contains(&(
            "ESCUREL_RUNNER_MODEL_ALLOW".to_owned(),
            "o3,gpt-5.4".to_owned()
        )));

        // Validation rejects invalid thinking & reserved labels.
        let bad_thinking = RunnerUpArgs {
            thinking: Some("off".to_owned()),
            ..no_excl_args
        };
        assert!(resolve_solo_runner_profile(&bad_thinking, &cfg.runner, "claude").is_err());
        let bad_label = RunnerUpArgs {
            labels: Some("runner:spoof".to_owned()),
            harness: None,
            allow_harness: None,
            name: None,
            model: None,
            thinking: None,
            exclusive: false,
            no_exclusive: false,
            allow_model: None,
            listen: None,
            runner_bin: None,
            poll_interval_secs: None,
            timeout_secs: 15,
        };
        assert!(resolve_solo_runner_profile(&bad_label, &cfg.runner, "claude").is_err());
    }

    #[tokio::test]
    async fn runner_config_updates_toml_atomically_validates_and_clears_fields() {
        let tmp = tempfile::TempDir::new().unwrap();
        let data_dir = tmp.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let cfg_path = tmp.path().join("config.toml");
        std::fs::write(
            &cfg_path,
            format!(
                r#"[server]
mode = "local"
data_dir = {}
default_workspace = "personal"

[storage]
backend = "local"

[workspaces.personal]
pack = "personal-kb"
"#,
                toml_path(&data_dir)
            ),
        )
        .unwrap();

        let updated = cmd_runner(
            RunnerCmd::Config(RunnerConfigArgs {
                name: Some("MacBook Air".to_owned()),
                harness: Some("claude".to_owned()),
                allow_harness: Some("claude,codex".to_owned()),
                model: Some("opus".to_owned()),
                thinking: Some("high".to_owned()),
                labels: Some("host:mac, tier:deep".to_owned()),
                exclusive: true,
                no_exclusive: false,
                allow_model: Some("opus,sonnet".to_owned()),
            }),
            None,
            Some(&cfg_path),
        )
        .await
        .unwrap();
        assert_eq!(updated["status"], "updated");
        assert_eq!(updated["name"], "MacBook Air");
        assert_eq!(updated["default_harness"], "claude");
        assert_eq!(updated["allowed_harnesses"], json!(["claude", "codex"]));
        assert_eq!(updated["default_model"], "opus");
        assert_eq!(updated["default_thinking"], "high");
        assert_eq!(updated["labels"], json!(["host:mac", "tier:deep"]));
        assert_eq!(updated["exclusive"], true);
        assert_eq!(updated["allowed_models"], json!(["opus", "sonnet"]));

        // Unknown sections preserved and [runner] stayed flat.
        let raw = std::fs::read_to_string(&cfg_path).unwrap();
        assert!(raw.contains("[storage]"), "lost unknown section:\n{raw}");
        assert!(!raw.contains("[runner.models]"), "must stay flat:\n{raw}");

        // Status mirrors configured fields when stopped.
        let status = cmd_runner(RunnerCmd::Status, None, Some(&cfg_path))
            .await
            .unwrap();
        assert_eq!(status["name"], "MacBook Air");
        assert_eq!(status["default_model"], "opus");
        assert_eq!(status["default_thinking"], "high");
        assert_eq!(status["labels"], json!(["host:mac", "tier:deep"]));
        assert_eq!(status["exclusive"], true);

        // Invalid input fails without mutating config.toml.
        let err = cmd_runner(
            RunnerCmd::Config(RunnerConfigArgs {
                labels: Some("ledger:bad".to_owned()),
                ..Default::default()
            }),
            None,
            Some(&cfg_path),
        )
        .await
        .unwrap_err();
        assert!(err.to_string().contains("reserved prefix"));
        let after_err = load_config(&cfg_path).unwrap();
        assert_eq!(
            after_err.runner.labels,
            Some(vec!["host:mac".to_owned(), "tier:deep".to_owned()])
        );

        // Clearing fields with empty string / --no-exclusive works cleanly.
        let cleared = cmd_runner(
            RunnerCmd::Config(RunnerConfigArgs {
                name: Some(String::new()),
                model: Some(String::new()),
                thinking: Some(String::new()),
                labels: Some(String::new()),
                no_exclusive: true,
                allow_model: Some(String::new()),
                ..Default::default()
            }),
            None,
            Some(&cfg_path),
        )
        .await
        .unwrap();
        assert_eq!(cleared["name"], Value::Null);
        assert_eq!(cleared["default_model"], Value::Null);
        assert_eq!(cleared["default_thinking"], Value::Null);
        assert_eq!(cleared["labels"], json!([]));
        assert_eq!(cleared["exclusive"], false);
        assert_eq!(cleared["allowed_models"], Value::Null);
    }
}
