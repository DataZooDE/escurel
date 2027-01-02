//! Pure-Rust bridge wrapping the `escurel` CLI binary and JSON output parsing.
//!
//! No backend logic is duplicated here: every operation delegates to the
//! resolved `escurel` binary (or inspects its JSON output / loopback `/readyz`
//! payload).

use std::cmp::Ordering;
use std::collections::BTreeSet;
use std::fmt;
use std::io::{Read as _, Write as _};
use std::net::{IpAddr, SocketAddr, TcpStream, ToSocketAddrs as _};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::str::FromStr;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Target operating system selector so path and GUI-skip logic can be
/// unit-tested deterministically on any host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetOs {
    MacOs,
    Windows,
    Linux,
}

impl TargetOs {
    /// Detect the target operating system at compile time.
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

    const fn exe_name(self) -> &'static str {
        match self {
            Self::Windows => "escurel.exe",
            Self::MacOs | Self::Linux => "escurel",
        }
    }

    const fn server_exe_name(self) -> &'static str {
        match self {
            Self::Windows => "escurel-server.exe",
            Self::MacOs | Self::Linux => "escurel-server",
        }
    }

    const fn runner_exe_name(self) -> &'static str {
        match self {
            Self::Windows => "escurel-runner.exe",
            Self::MacOs | Self::Linux => "escurel-runner",
        }
    }

    const fn echo_harness_exe_name(self) -> &'static str {
        match self {
            Self::Windows => "escurel-echo-harness.exe",
            Self::MacOs | Self::Linux => "escurel-echo-harness",
        }
    }

    const fn path_sep(self) -> char {
        match self {
            Self::Windows => ';',
            Self::MacOs | Self::Linux => ':',
        }
    }
}

/// Environment lookup abstraction for deterministic cross-platform testing.
pub trait EnvLookup {
    fn get_env(&self, key: &str) -> Option<String>;
}

impl<F> EnvLookup for F
where
    F: Fn(&str) -> Option<String>,
{
    fn get_env(&self, key: &str) -> Option<String> {
        self(key)
    }
}

/// Process environment lookup backed by [`std::env::var`].
#[derive(Debug, Clone, Copy, Default)]
pub struct ProcessEnv;

impl EnvLookup for ProcessEnv {
    fn get_env(&self, key: &str) -> Option<String> {
        std::env::var(key).ok()
    }
}

fn non_empty_env(env: &dyn EnvLookup, key: &str) -> Option<String> {
    env.get_env(key)
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

/// Errors produced by CLI invocation or JSON parsing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CliError {
    pub message: String,
}

impl CliError {
    #[must_use]
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }
}

impl fmt::Display for CliError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for CliError {}

/// A failed MCP call. `code` is the server's machine-readable reason, such as
/// `transcript_absent`, when it sent one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct McpCallError {
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub code: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub status: Option<u16>,
}

impl From<String> for McpCallError {
    fn from(message: String) -> Self {
        Self {
            message,
            code: None,
            status: None,
        }
    }
}

impl From<crate::http_client::HttpMcpError> for McpCallError {
    fn from(err: crate::http_client::HttpMcpError) -> Self {
        Self {
            message: err.message,
            code: err.code,
            status: err.status,
        }
    }
}

impl fmt::Display for McpCallError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for McpCallError {}

/// Running state of the local `escurel-server` daemon.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DaemonState {
    Running,
    Stale,
    Stopped,
}

/// One sync conflict entry inside [`WorkspaceSyncHealth`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncConflictInfo {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_path: Option<String>,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_id: Option<String>,
    #[serde(default)]
    pub detected_at: String,
}

/// One sync error entry inside [`WorkspaceSyncHealth`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncErrorInfo {
    pub path: String,
    pub message: String,
    #[serde(default)]
    pub at: String,
}

/// Canonical per-workspace sync health report (wire contract v1).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceSyncHealth {
    pub kind: String,
    pub state: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_secs: Option<u64>,
    #[serde(default)]
    pub syncing: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_sync_at: Option<String>,
    #[serde(default)]
    pub stale: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_state: Option<String>,
    #[serde(default)]
    pub synced_count: usize,
    #[serde(default)]
    pub conflict_count: usize,
    #[serde(default)]
    pub error_count: usize,
    #[serde(default)]
    pub conflicts: Vec<SyncConflictInfo>,
    #[serde(default)]
    pub errors: Vec<SyncErrorInfo>,
    #[serde(default)]
    pub notices: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remediation: Option<String>,
}

/// Active maintenance lock status (`server.lock` with `url = "maintenance://<purpose>"`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaintenanceLockStatus {
    pub active: bool,
    pub purpose: String,
    pub pid: u32,
    pub url: String,
    #[serde(default)]
    pub workspaces: Vec<String>,
    pub started_at: String,
}

/// Parameters forwarded to `escurel sync login <provider> --emit-device-code-json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct SyncLoginArgs {
    pub provider: String,
    #[serde(default)]
    pub workspace: Option<String>,
    #[serde(default)]
    pub client_id: Option<String>,
    #[serde(default)]
    pub client_secret_file: Option<String>,
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub device_name: Option<String>,
    #[serde(default)]
    pub sync_secs: Option<u64>,
    #[serde(default)]
    pub apply_config: Option<bool>,
}

/// Parameters forwarded to `escurel sync set` (`--dry-run --json` or `--emit-progress-json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct SyncSetArgs {
    #[serde(default)]
    pub workspace: Option<String>,
    pub kind: String,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub folder_id: Option<String>,
    #[serde(default)]
    pub client_id: Option<String>,
    #[serde(default)]
    pub device_name: Option<String>,
    #[serde(default)]
    pub sync_secs: Option<u64>,
    #[serde(default)]
    pub source_policy: Option<String>,
    #[serde(default)]
    pub conflict_policy: Option<String>,
    #[serde(default)]
    pub skip_final_pull: Option<bool>,
}

/// Summary of a single configured workspace returned by `escurel status` or
/// `escurel workspace list`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceSummary {
    pub name: String,
    pub is_default: bool,
    pub sync_path: Option<String>,
    pub sync_kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_folder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_folder_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_client_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_device_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_secs: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_health: Option<WorkspaceSyncHealth>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pending_migration: Option<Value>,
    pub pack: Option<String>,
    pub db_exists: bool,
    pub ready: Option<bool>,
    pub retrieval_mode: Option<String>,
    pub sync_conflict_count: usize,
    #[serde(default)]
    pub sync_conflict_paths: Vec<String>,
}

/// Local agent harness CLI discovered on the user's machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedHarness {
    pub name: String,
    pub path: String,
}

/// Running and configuration status of the opt-in Solo `escurel-runner`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunnerStatus {
    pub running: bool,
    pub stale_lock: bool,
    #[serde(default)]
    pub pid: Option<u32>,
    #[serde(default)]
    pub url: Option<String>,
    #[serde(default)]
    pub workspace: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hostname: Option<String>,
    #[serde(default)]
    pub default_harness: Option<String>,
    #[serde(default)]
    pub allowed_harnesses: Vec<String>,
    #[serde(default)]
    pub default_model: Option<String>,
    #[serde(default)]
    pub default_thinking: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub allowed_models: Option<Vec<String>>,
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub exclusive: bool,
    #[serde(default)]
    pub runner_id: Option<String>,
    #[serde(default)]
    pub started_at: Option<String>,
    #[serde(default)]
    pub log_file: Option<String>,
    #[serde(default)]
    pub ledger_path: Option<String>,
    #[serde(default)]
    pub detected_harnesses: Vec<DetectedHarness>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub macos_session: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub session_warning: Option<String>,
}

/// Optional profile arguments forwarded to `escurel runner config` or `escurel runner up`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RunnerProfileArgs {
    pub name: Option<String>,
    pub harness: Option<String>,
    pub allowed: Option<Vec<String>>,
    pub model: Option<String>,
    pub thinking: Option<String>,
    pub labels: Option<Vec<String>>,
    pub exclusive: Option<bool>,
    pub allowed_models: Option<Vec<String>>,
}

/// Parsed output of `escurel status`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DaemonStatus {
    pub state: DaemonState,
    pub running: bool,
    pub stale_lock: bool,
    pub listen_url: Option<String>,
    pub pid: Option<u32>,
    pub active_workspace: Option<String>,
    pub retrieval_mode: Option<String>,
    pub sync_conflict_count: usize,
    #[serde(default)]
    pub sync_conflict_paths: Vec<String>,
    #[serde(default)]
    pub embedding_provider: Option<String>,
    #[serde(default)]
    pub version: Option<String>,
    pub config_path: Option<String>,
    pub data_dir: Option<String>,
    #[serde(default)]
    pub config_exists: bool,
    pub initialized: bool,
    pub workspaces: Vec<WorkspaceSummary>,
    #[serde(default)]
    pub runner: Option<RunnerStatus>,
}

/// Parsed subset of `GET /w/<name>/readyz`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadyzSummary {
    pub retrieval_mode: Option<String>,
    pub sync_conflict_count: usize,
    #[serde(default)]
    pub sync_conflict_paths: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_health: Option<WorkspaceSyncHealth>,
}

/// Default GitHub Releases API endpoint for opt-in desktop update checks.
pub const DEFAULT_UPDATE_API_URL: &str =
    "https://api.github.com/repos/DataZooDE/escurel/releases/latest";

/// Compile-time version of this Escurel Desktop binary.
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Result of an opt-in latest-release version check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub release_url: Option<String>,
    pub error: Option<String>,
}

/// Recursive markdown file counts inside a workspace's visible `markdown/` tree.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceContentCounts {
    pub skills: usize,
    pub instances: usize,
}

/// Discovery status of a supported local AI client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedClient {
    pub id: String,
    pub name: String,
    pub installed: bool,
    pub connected: bool,
    pub detail: String,
}

/// Embedding API key detected in the process environment (masked preview only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedEnvKey {
    pub provider: String,
    pub env_var: String,
    pub masked_preview: String,
}

/// Ordered allowlist of standard environment variable names for a provider.
#[must_use]
pub fn provider_env_var_candidates(provider: &str) -> &'static [&'static str] {
    match provider {
        "gemini" => &[
            "GEMINI_API_KEY",
            "GOOGLE_API_KEY",
            "ESCUREL_EMBEDDING_GEMINI_API_KEY",
        ],
        "openai" => &["OPENAI_API_KEY", "ESCUREL_EMBEDDING_OPENAI_API_KEY"],
        "openrouter" => &["OPENROUTER_API_KEY"],
        _ => &[],
    }
}

/// Return `true` only if `env_var` is in the allowlist for `provider`.
#[must_use]
pub fn is_allowed_provider_env_var(provider: &str, env_var: &str) -> bool {
    provider_env_var_candidates(provider).contains(&env_var)
}

/// Produce a masked preview string without ever leaking the middle of a secret.
#[must_use]
pub fn mask_secret_preview(secret: &str) -> String {
    let chars: Vec<char> = secret.trim().chars().collect();
    if chars.len() >= 12 {
        let prefix: String = chars[..4].iter().collect();
        let suffix: String = chars[chars.len() - 4..].iter().collect();
        format!("{prefix}••••{suffix}")
    } else if chars.len() >= 6 {
        let prefix: String = chars[..2].iter().collect();
        format!("{prefix}••••")
    } else {
        "••••".to_owned()
    }
}

/// Detect standard provider API keys present in `env`, returning masked previews only.
#[must_use]
pub fn detect_provider_env_keys(env: &dyn EnvLookup) -> Vec<DetectedEnvKey> {
    let mut out = Vec::new();
    for provider in ["gemini", "openai", "openrouter"] {
        for &env_var in provider_env_var_candidates(provider) {
            if let Some(val) = non_empty_env(env, env_var) {
                out.push(DetectedEnvKey {
                    provider: provider.to_owned(),
                    env_var: env_var.to_owned(),
                    masked_preview: mask_secret_preview(&val),
                });
                break;
            }
        }
    }
    out
}

/// Cloud sync or Obsidian folder discovered on the user's machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedSyncFolder {
    pub provider: String,
    pub label: String,
    pub path: PathBuf,
}

/// Supported 1-click AI client connector targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClientTarget {
    ClaudeDesktop,
    ClaudeCode,
    AntigravityDesktop,
    AgyCli,
    ChatgptDesktop,
    Codex,
    Vscode,
}

impl ClientTarget {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ClaudeDesktop => "claude-desktop",
            Self::ClaudeCode => "claude-code",
            Self::AntigravityDesktop => "antigravity-desktop",
            Self::AgyCli => "agy-cli",
            Self::ChatgptDesktop => "chatgpt-desktop",
            Self::Codex => "codex",
            Self::Vscode => "vscode",
        }
    }
}

impl FromStr for ClientTarget {
    type Err = CliError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "claude-desktop" => Ok(Self::ClaudeDesktop),
            "claude-code" => Ok(Self::ClaudeCode),
            "antigravity-desktop" => Ok(Self::AntigravityDesktop),
            "agy-cli" => Ok(Self::AgyCli),
            "chatgpt-desktop" => Ok(Self::ChatgptDesktop),
            "codex" => Ok(Self::Codex),
            "vscode" => Ok(Self::Vscode),
            other => Err(CliError::new(format!("unknown client target: {other}"))),
        }
    }
}

/// Return `true` when the desktop GUI / tray should be skipped cleanly.
///
/// Always returns `true` when `ESCUREL_NO_TRAY=1`. On Linux, also returns
/// `true` when both `DISPLAY` and `WAYLAND_DISPLAY` are unset or empty.
/// On macOS and Windows, returns `false` unless `ESCUREL_NO_TRAY=1`.
#[must_use]
pub fn should_skip_gui(os: TargetOs, env: &dyn EnvLookup) -> bool {
    if non_empty_env(env, "ESCUREL_NO_TRAY").as_deref() == Some("1") {
        return true;
    }
    match os {
        TargetOs::Linux => {
            non_empty_env(env, "DISPLAY").is_none()
                && non_empty_env(env, "WAYLAND_DISPLAY").is_none()
        }
        TargetOs::MacOs | TargetOs::Windows => false,
    }
}

/// Return `true` when launch-at-login startup should start the local daemon.
///
/// Starts the daemon automatically only when login autostart is enabled, a
/// workspace is initialized, and the daemon is currently stopped or stale.
#[must_use]
pub fn should_autostart_daemon(status: Option<&DaemonStatus>, autostart_enabled: bool) -> bool {
    autostart_enabled && matches!(status, Some(st) if st.initialized && !st.running)
}

/// Human-readable reason explaining why GUI startup was skipped, or `None`.
#[must_use]
pub fn skip_gui_reason(os: TargetOs, env: &dyn EnvLookup) -> Option<&'static str> {
    if non_empty_env(env, "ESCUREL_NO_TRAY").as_deref() == Some("1") {
        return Some("ESCUREL_NO_TRAY=1");
    }
    if os == TargetOs::Linux
        && non_empty_env(env, "DISPLAY").is_none()
        && non_empty_env(env, "WAYLAND_DISPLAY").is_none()
    {
        return Some("neither DISPLAY nor WAYLAND_DISPLAY is set");
    }
    None
}

/// Default visible Escurel root folder (`~/Escurel` on Unix, `%USERPROFILE%\Escurel` on Windows).
#[must_use]
pub fn default_escurel_root_for(os: TargetOs, env: &dyn EnvLookup) -> Option<PathBuf> {
    let home = match os {
        TargetOs::Windows => {
            non_empty_env(env, "USERPROFILE").or_else(|| non_empty_env(env, "HOME"))
        }
        TargetOs::MacOs | TargetOs::Linux => non_empty_env(env, "HOME"),
    };
    home.map(|h| PathBuf::from(h).join("Escurel"))
}

/// Default visible Escurel root folder for the current OS.
#[must_use]
pub fn default_escurel_root(env: &dyn EnvLookup) -> Option<PathBuf> {
    default_escurel_root_for(TargetOs::current(), env)
}

/// Default OS application data directory for Escurel (`escurel/`).
///
/// - macOS: `~/Library/Application Support/escurel`
/// - Linux: `$XDG_DATA_HOME/escurel` or `~/.local/share/escurel`
/// - Windows: `%LOCALAPPDATA%\escurel` (or `%USERPROFILE%\AppData\Local\escurel`)
#[must_use]
pub fn default_data_dir_for(os: TargetOs, env: &dyn EnvLookup) -> Option<PathBuf> {
    match os {
        TargetOs::MacOs => non_empty_env(env, "HOME").map(|h| {
            PathBuf::from(h)
                .join("Library")
                .join("Application Support")
                .join("escurel")
        }),
        TargetOs::Linux => non_empty_env(env, "XDG_DATA_HOME")
            .map(|x| PathBuf::from(x).join("escurel"))
            .or_else(|| {
                non_empty_env(env, "HOME").map(|h| {
                    PathBuf::from(h)
                        .join(".local")
                        .join("share")
                        .join("escurel")
                })
            }),
        TargetOs::Windows => non_empty_env(env, "LOCALAPPDATA")
            .map(|l| PathBuf::from(l).join("escurel"))
            .or_else(|| {
                non_empty_env(env, "USERPROFILE").map(|u| {
                    PathBuf::from(u)
                        .join("AppData")
                        .join("Local")
                        .join("escurel")
                })
            }),
    }
}

/// Resolve the `escurel` CLI binary for the current OS.
///
/// Priority order:
/// 1. `ESCUREL_BIN` environment variable
/// 2. Bundled macOS helper (`<app>/Contents/Helpers/escurel`) when running from `<app>/Contents/MacOS`
/// 3. Sibling binary beside `escurel-desktop` (`exe_dir`)
/// 4. OS app-data cache (`<data_dir>/bin/current/escurel[.exe]`)
/// 5. `PATH`
#[must_use]
pub fn find_escurel_binary(env: &dyn EnvLookup, exe_dir: Option<&Path>) -> Option<PathBuf> {
    find_escurel_binary_for(TargetOs::current(), env, exe_dir, |p| p.is_file())
}

fn find_binary_for(
    os: TargetOs,
    env: &dyn EnvLookup,
    exe_dir: Option<&Path>,
    override_env_var: &str,
    exe_name: &str,
    is_file: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    // 1. Explicit env override.
    if let Some(explicit) = non_empty_env(env, override_env_var) {
        let p = PathBuf::from(explicit);
        if is_file(&p) {
            return Some(p);
        }
    }

    // 2. macOS app bundle Helpers directory (avoids case-insensitive collision in Contents/MacOS).
    // 3. Sibling binary next to escurel-desktop.
    if let Some(dir) = exe_dir {
        if os == TargetOs::MacOs
            && dir.file_name().and_then(|n| n.to_str()) == Some("MacOS")
            && let Some(contents_dir) = dir.parent()
            && contents_dir.file_name().and_then(|n| n.to_str()) == Some("Contents")
        {
            let helper = contents_dir.join("Helpers").join(exe_name);
            if is_file(&helper) {
                return Some(helper);
            }
        }
        let sibling = dir.join(exe_name);
        if is_file(&sibling) {
            return Some(sibling);
        }
    }

    // 4. OS app-data cached binary.
    if let Some(base) = default_data_dir_for(os, env) {
        let cached = base.join("bin").join("current").join(exe_name);
        if is_file(&cached) {
            return Some(cached);
        }
    }

    // 5. PATH fallback.
    if let Some(path_var) = non_empty_env(env, "PATH") {
        for dir in path_var.split(os.path_sep()) {
            let trimmed = dir.trim();
            if trimmed.is_empty() {
                continue;
            }
            let cand = Path::new(trimmed).join(exe_name);
            if is_file(&cand) {
                return Some(cand);
            }
        }
    }

    None
}

/// Resolve the `escurel` CLI binary for a specific [`TargetOs`] and file predicate.
#[must_use]
pub fn find_escurel_binary_for(
    os: TargetOs,
    env: &dyn EnvLookup,
    exe_dir: Option<&Path>,
    is_file: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    find_binary_for(os, env, exe_dir, "ESCUREL_BIN", os.exe_name(), is_file)
}

/// Resolve the `escurel-server` binary for the current OS.
///
/// Priority order:
/// 1. `ESCUREL_SERVER_BIN` environment variable
/// 2. Bundled macOS helper (`<app>/Contents/Helpers/escurel-server`) when running from `<app>/Contents/MacOS`
/// 3. Sibling binary beside `escurel-desktop` (`exe_dir`)
/// 4. OS app-data cache (`<data_dir>/bin/current/escurel-server[.exe]`)
/// 5. `PATH`
#[must_use]
pub fn find_server_binary(env: &dyn EnvLookup, exe_dir: Option<&Path>) -> Option<PathBuf> {
    find_server_binary_for(TargetOs::current(), env, exe_dir, |p| p.is_file())
}

/// Resolve the `escurel-server` binary for a specific [`TargetOs`] and file predicate.
#[must_use]
pub fn find_server_binary_for(
    os: TargetOs,
    env: &dyn EnvLookup,
    exe_dir: Option<&Path>,
    is_file: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    find_binary_for(
        os,
        env,
        exe_dir,
        "ESCUREL_SERVER_BIN",
        os.server_exe_name(),
        is_file,
    )
}

/// Resolve the optional built-in `escurel-echo-harness` binary beside the runner/desktop binary.
#[must_use]
pub fn find_echo_harness_binary(env: &dyn EnvLookup, exe_dir: Option<&Path>) -> Option<PathBuf> {
    find_binary_for(
        TargetOs::current(),
        env,
        exe_dir,
        "ESCUREL_ECHO_HARNESS_BIN",
        TargetOs::current().echo_harness_exe_name(),
        |p| p.is_file(),
    )
}

/// Ensure the built-in `echo` harness is reported as detected when `escurel-echo-harness` exists
/// or the active runner already advertises `echo`.
pub fn ensure_echo_harness_detected(
    detected: &mut Vec<DetectedHarness>,
    runner: Option<&RunnerStatus>,
    echo_bin: Option<&Path>,
) {
    if detected
        .iter()
        .any(|h| h.name.trim().eq_ignore_ascii_case("echo"))
    {
        return;
    }
    let runner_advertises_echo = runner.is_some_and(|r| {
        r.default_harness
            .as_deref()
            .is_some_and(|h| h.trim().eq_ignore_ascii_case("echo"))
            || r.allowed_harnesses
                .iter()
                .any(|h| h.trim().eq_ignore_ascii_case("echo"))
    });
    if let Some(path) = echo_bin {
        detected.push(DetectedHarness {
            name: "echo".to_owned(),
            path: path.to_string_lossy().into_owned(),
        });
    } else if runner_advertises_echo {
        detected.push(DetectedHarness {
            name: "echo".to_owned(),
            path: "built-in".to_owned(),
        });
    }
}

/// Resolve the `escurel-runner` sidecar binary for the current OS.
///
/// Priority order:
/// 1. `ESCUREL_RUNNER_BIN` environment variable
/// 2. Bundled macOS helper (`<app>/Contents/Helpers/escurel-runner`) when running from `<app>/Contents/MacOS`
/// 3. Sibling binary beside `escurel-desktop` (`exe_dir`)
/// 4. OS app-data cache (`<data_dir>/bin/current/escurel-runner[.exe]`)
/// 5. `PATH`
#[must_use]
pub fn find_runner_binary(env: &dyn EnvLookup, exe_dir: Option<&Path>) -> Option<PathBuf> {
    find_runner_binary_for(TargetOs::current(), env, exe_dir, |p| p.is_file())
}

/// Resolve the `escurel-runner` binary for a specific [`TargetOs`] and file predicate.
#[must_use]
pub fn find_runner_binary_for(
    os: TargetOs,
    env: &dyn EnvLookup,
    exe_dir: Option<&Path>,
    is_file: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    find_binary_for(
        os,
        env,
        exe_dir,
        "ESCUREL_RUNNER_BIN",
        os.runner_exe_name(),
        is_file,
    )
}

fn count_conflict_value(v: &Value) -> Option<usize> {
    match v {
        Value::Number(n) => n.as_u64().and_then(|u| usize::try_from(u).ok()),
        Value::Array(arr) => Some(arr.len()),
        _ => None,
    }
}

fn push_unique_string(out: &mut Vec<String>, candidate: &str) {
    let trimmed = candidate.trim();
    if !trimmed.is_empty() && !out.iter().any(|existing| existing == trimmed) {
        out.push(trimmed.to_owned());
    }
}

fn extract_conflict_paths(v: &Value, out: &mut Vec<String>) {
    let Some(arr) = v.as_array() else {
        return;
    };
    for item in arr {
        match item {
            Value::String(s) => push_unique_string(out, s),
            Value::Object(obj) => {
                let path = obj
                    .get("conflict_remote_path")
                    .or_else(|| obj.get("path"))
                    .or_else(|| obj.get("remote_path"))
                    .or_else(|| obj.get("base_path"))
                    .and_then(Value::as_str);
                if let Some(p) = path {
                    push_unique_string(out, p);
                }
            }
            _ => {}
        }
    }
}

fn parse_workspace_value(v: &Value, default_name: Option<&str>) -> Option<WorkspaceSummary> {
    let obj = v.as_object()?;
    let name = obj.get("name")?.as_str()?.to_owned();
    let is_default = obj
        .get("default")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| default_name == Some(name.as_str()));
    let sync_obj = obj.get("sync").and_then(Value::as_object);
    let sync_path = sync_obj
        .and_then(|s| s.get("path"))
        .and_then(Value::as_str)
        .or_else(|| obj.get("sync_path").and_then(Value::as_str))
        .map(str::to_owned);
    let sync_kind = sync_obj
        .and_then(|s| s.get("kind"))
        .and_then(Value::as_str)
        .or_else(|| obj.get("sync_kind").and_then(Value::as_str))
        .map(str::to_owned);
    let sync_folder = sync_obj
        .and_then(|s| s.get("folder"))
        .and_then(Value::as_str)
        .or_else(|| obj.get("sync_folder").and_then(Value::as_str))
        .map(str::to_owned);
    let sync_folder_id = sync_obj
        .and_then(|s| s.get("folder_id"))
        .and_then(Value::as_str)
        .or_else(|| obj.get("sync_folder_id").and_then(Value::as_str))
        .map(str::to_owned);
    let sync_client_id = sync_obj
        .and_then(|s| s.get("client_id"))
        .and_then(Value::as_str)
        .or_else(|| obj.get("sync_client_id").and_then(Value::as_str))
        .map(str::to_owned);
    let sync_device_name = sync_obj
        .and_then(|s| s.get("device_name"))
        .and_then(Value::as_str)
        .or_else(|| obj.get("sync_device_name").and_then(Value::as_str))
        .map(str::to_owned);
    let sync_secs = sync_obj
        .and_then(|s| s.get("sync_secs"))
        .and_then(Value::as_u64)
        .or_else(|| obj.get("sync_secs").and_then(Value::as_u64));
    let sync_health = obj
        .get("sync_health")
        .filter(|v| !v.is_null())
        .and_then(|v| serde_json::from_value::<WorkspaceSyncHealth>(v.clone()).ok());
    let pending_migration = obj
        .get("pending_migration")
        .filter(|v| !v.is_null())
        .cloned();
    let pack = obj.get("pack").and_then(Value::as_str).map(str::to_owned);
    let db_exists = obj
        .get("db_exists")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| obj.get("db_bytes").and_then(Value::as_u64).unwrap_or(0) > 0);
    let ready = obj.get("ready").and_then(Value::as_bool);
    let retrieval_mode = obj
        .get("retrieval_mode")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let conflicts_val = obj
        .get("sync_conflicts")
        .or_else(|| obj.get("conflict_count"));
    let mut sync_conflict_count = conflicts_val.and_then(count_conflict_value).unwrap_or(0);
    let mut sync_conflict_paths = Vec::new();
    if let Some(cv) = conflicts_val {
        extract_conflict_paths(cv, &mut sync_conflict_paths);
    }
    if let Some(ref sh) = sync_health {
        sync_conflict_count = sync_conflict_count.max(sh.conflict_count);
        for c in &sh.conflicts {
            push_unique_string(&mut sync_conflict_paths, &c.path);
        }
    }

    Some(WorkspaceSummary {
        name,
        is_default,
        sync_path,
        sync_kind,
        sync_folder,
        sync_folder_id,
        sync_client_id,
        sync_device_name,
        sync_secs,
        sync_health,
        pending_migration,
        pack,
        db_exists,
        ready,
        retrieval_mode,
        sync_conflict_count,
        sync_conflict_paths,
    })
}

fn parse_detected_harnesses_value(v: &Value) -> Vec<DetectedHarness> {
    let Some(arr) = v.as_array() else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let obj = item.as_object()?;
            let name = obj.get("name")?.as_str()?.trim();
            let path = obj.get("path")?.as_str()?.trim();
            if name.is_empty() || path.is_empty() {
                return None;
            }
            Some(DetectedHarness {
                name: name.to_owned(),
                path: path.to_owned(),
            })
        })
        .collect()
}

fn parse_runner_status_value(v: &Value) -> Option<RunnerStatus> {
    let obj = v.as_object()?;
    let running = obj.get("running").and_then(Value::as_bool).unwrap_or(false);
    let stale_lock = obj
        .get("stale_lock")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let pid = obj
        .get("pid")
        .and_then(Value::as_u64)
        .and_then(|p| u32::try_from(p).ok());
    let str_field = |key: &str| {
        obj.get(key)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .filter(|s| !s.is_empty())
    };
    let str_vec_field = |key: &str| {
        obj.get(key).and_then(Value::as_array).map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect::<Vec<String>>()
        })
    };
    let allowed_harnesses = str_vec_field("allowed_harnesses").unwrap_or_default();
    let allowed_models = str_vec_field("allowed_models");
    let labels = str_vec_field("labels").unwrap_or_default();
    let exclusive = obj
        .get("exclusive")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let detected_harnesses = obj
        .get("detected_harnesses")
        .map(parse_detected_harnesses_value)
        .unwrap_or_default();

    Some(RunnerStatus {
        running,
        stale_lock,
        pid,
        url: str_field("url"),
        workspace: str_field("workspace"),
        name: str_field("name"),
        hostname: str_field("hostname"),
        default_harness: str_field("default_harness"),
        allowed_harnesses,
        default_model: str_field("default_model"),
        default_thinking: str_field("default_thinking"),
        allowed_models,
        labels,
        exclusive,
        runner_id: str_field("runner_id"),
        started_at: str_field("started_at"),
        log_file: str_field("log_file"),
        ledger_path: str_field("ledger_path"),
        detected_harnesses,
        macos_session: str_field("macos_session"),
        session_warning: str_field("session_warning"),
    })
}

/// Parse JSON emitted by `escurel runner detect --json`.
pub fn parse_runner_detect_json(raw: &str) -> Result<Vec<DetectedHarness>, CliError> {
    let val: Value = serde_json::from_str(raw)
        .map_err(|e| CliError::new(format!("invalid runner detect JSON: {e}")))?;
    if val.is_array() {
        return Ok(parse_detected_harnesses_value(&val));
    }
    if let Some(arr) = val.get("detected_harnesses") {
        return Ok(parse_detected_harnesses_value(arr));
    }
    Err(CliError::new(
        "expected JSON array from `escurel runner detect --json`",
    ))
}

/// Build CLI arguments for `escurel runner config --json ...`.
#[must_use]
pub fn build_runner_config_args(profile: &RunnerProfileArgs) -> Vec<String> {
    let mut args = vec![
        "runner".to_owned(),
        "config".to_owned(),
        "--json".to_owned(),
    ];
    if let Some(name) = profile.name.as_deref() {
        args.push("--name".to_owned());
        args.push(name.trim().to_owned());
    }
    if let Some(h) = profile
        .harness
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--harness".to_owned());
        args.push(h.to_ascii_lowercase());
    }
    if let Some(list) = profile.allowed.as_deref() {
        let cleaned: Vec<String> = list
            .iter()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        if !cleaned.is_empty() {
            args.push("--allow-harness".to_owned());
            args.push(cleaned.join(","));
        }
    }
    if let Some(model) = profile.model.as_deref() {
        args.push("--model".to_owned());
        args.push(model.trim().to_owned());
    }
    if let Some(thinking) = profile.thinking.as_deref() {
        args.push("--thinking".to_owned());
        args.push(thinking.trim().to_ascii_lowercase());
    }
    if let Some(labels) = profile.labels.as_deref() {
        let cleaned: Vec<String> = labels
            .iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        args.push("--labels".to_owned());
        args.push(cleaned.join(","));
    }
    match profile.exclusive {
        Some(true) => args.push("--exclusive".to_owned()),
        Some(false) => args.push("--no-exclusive".to_owned()),
        None => {}
    }
    if let Some(models) = profile.allowed_models.as_deref() {
        let cleaned: Vec<String> = models
            .iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        args.push("--allow-model".to_owned());
        args.push(cleaned.join(","));
    }
    args
}

/// Build CLI arguments for `escurel [--workspace <ws>] runner up --json` with full profile options.
#[must_use]
pub fn build_runner_start_args_with_profile(
    workspace: Option<&str>,
    profile: &RunnerProfileArgs,
) -> Vec<String> {
    let mut args = build_runner_start_args(
        workspace,
        profile.harness.as_deref(),
        profile.allowed.as_deref(),
    );
    if let Some(name) = profile.name.as_deref() {
        args.push("--name".to_owned());
        args.push(name.trim().to_owned());
    }
    if let Some(model) = profile.model.as_deref() {
        args.push("--model".to_owned());
        args.push(model.trim().to_owned());
    }
    if let Some(thinking) = profile.thinking.as_deref() {
        args.push("--thinking".to_owned());
        args.push(thinking.trim().to_ascii_lowercase());
    }
    if let Some(labels) = profile.labels.as_deref() {
        let cleaned: Vec<String> = labels
            .iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        args.push("--labels".to_owned());
        args.push(cleaned.join(","));
    }
    match profile.exclusive {
        Some(true) => args.push("--exclusive".to_owned()),
        Some(false) => args.push("--no-exclusive".to_owned()),
        None => {}
    }
    if let Some(models) = profile.allowed_models.as_deref() {
        let cleaned: Vec<String> = models
            .iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        args.push("--allow-model".to_owned());
        args.push(cleaned.join(","));
    }
    args
}

/// Build CLI arguments for `escurel [--workspace <ws>] runner up --json [--harness <h>] [--allow-harness <csv>]`.
#[must_use]
pub fn build_runner_start_args(
    workspace: Option<&str>,
    harness: Option<&str>,
    allowed: Option<&[String]>,
) -> Vec<String> {
    let mut args = Vec::new();
    if let Some(ws) = workspace.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--workspace".to_owned());
        args.push(ws.to_owned());
    }
    args.push("runner".to_owned());
    args.push("up".to_owned());
    args.push("--json".to_owned());
    if let Some(h) = harness.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--harness".to_owned());
        args.push(h.to_owned());
    }
    if let Some(list) = allowed {
        let cleaned: Vec<String> = list
            .iter()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        if !cleaned.is_empty() {
            args.push("--allow-harness".to_owned());
            args.push(cleaned.join(","));
        }
    }
    args
}

/// Build CLI arguments for `escurel runner down --json [--force]`.
#[must_use]
pub fn build_runner_stop_args(force: bool) -> Vec<String> {
    let mut args = vec!["runner".to_owned(), "down".to_owned(), "--json".to_owned()];
    if force {
        args.push("--force".to_owned());
    }
    args
}

/// Parse JSON emitted by `escurel status`.
pub fn parse_status_json(raw: &str) -> Result<DaemonStatus, CliError> {
    let val: Value = serde_json::from_str(raw)
        .map_err(|e| CliError::new(format!("invalid status JSON: {e}")))?;
    let obj = val
        .as_object()
        .ok_or_else(|| CliError::new("expected JSON object from `escurel status`"))?;

    let running = obj.get("running").and_then(Value::as_bool).unwrap_or(false);
    let stale_lock = obj
        .get("stale_lock")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let state = if running {
        DaemonState::Running
    } else if stale_lock {
        DaemonState::Stale
    } else {
        DaemonState::Stopped
    };

    let pid = obj
        .get("pid")
        .and_then(Value::as_u64)
        .and_then(|p| u32::try_from(p).ok());
    let listen_url = obj
        .get("url")
        .or_else(|| obj.get("listen_url"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let config_path = obj
        .get("config_path")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let data_dir = obj
        .get("data_dir")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let active_workspace = obj
        .get("default_workspace")
        .or_else(|| obj.get("active_workspace"))
        .and_then(Value::as_str)
        .map(str::to_owned);

    let workspaces: Vec<WorkspaceSummary> = obj
        .get("workspaces")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|item| parse_workspace_value(item, active_workspace.as_deref()))
                .collect()
        })
        .unwrap_or_default();

    let resolved_active = active_workspace.or_else(|| {
        workspaces
            .iter()
            .find(|w| w.is_default)
            .or_else(|| workspaces.first())
            .map(|w| w.name.clone())
    });

    let retrieval_mode = resolved_active
        .as_deref()
        .and_then(|name| {
            workspaces
                .iter()
                .find(|w| w.name == name)
                .and_then(|w| w.retrieval_mode.clone())
        })
        .or_else(|| {
            obj.get("retrieval_mode")
                .and_then(Value::as_str)
                .map(str::to_owned)
        });

    let top_level_conflicts = obj
        .get("sync_conflicts")
        .or_else(|| obj.get("conflict_count"));
    let sync_conflict_count = match top_level_conflicts.and_then(count_conflict_value) {
        Some(n) => n,
        None => workspaces.iter().map(|w| w.sync_conflict_count).sum(),
    };
    let mut sync_conflict_paths = Vec::new();
    if let Some(cv) = top_level_conflicts {
        extract_conflict_paths(cv, &mut sync_conflict_paths);
    }
    for ws in &workspaces {
        for p in &ws.sync_conflict_paths {
            push_unique_string(&mut sync_conflict_paths, p);
        }
    }

    let embedding_provider = obj
        .get("embedding_provider")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let version = obj
        .get("version")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let runner = obj.get("runner").and_then(parse_runner_status_value);

    let config_exists = obj
        .get("config_exists")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let initialized =
        !workspaces.is_empty() || resolved_active.is_some() || running || config_exists;

    Ok(DaemonStatus {
        state,
        running,
        stale_lock,
        listen_url,
        pid,
        active_workspace: resolved_active,
        retrieval_mode,
        sync_conflict_count,
        sync_conflict_paths,
        embedding_provider,
        version,
        config_path,
        data_dir,
        config_exists,
        initialized,
        workspaces,
        runner,
    })
}

/// Parse JSON emitted by `escurel workspace list`.
pub fn parse_workspaces_json(raw: &str) -> Result<Vec<WorkspaceSummary>, CliError> {
    let val: Value = serde_json::from_str(raw)
        .map_err(|e| CliError::new(format!("invalid workspaces JSON: {e}")))?;

    if let Some(arr) = val.as_array() {
        return Ok(arr
            .iter()
            .filter_map(|item| parse_workspace_value(item, None))
            .collect());
    }

    let obj = val.as_object().ok_or_else(|| {
        CliError::new("expected JSON object or array from `escurel workspace list`")
    })?;
    let default_ws = obj.get("default_workspace").and_then(Value::as_str);
    let arr = obj
        .get("workspaces")
        .and_then(Value::as_array)
        .ok_or_else(|| CliError::new("missing `workspaces` array"))?;

    Ok(arr
        .iter()
        .filter_map(|item| parse_workspace_value(item, default_ws))
        .collect())
}

/// Parse JSON emitted by `GET /w/<name>/readyz`.
pub fn parse_readyz_json(raw: &str) -> Result<ReadyzSummary, CliError> {
    let val: Value = serde_json::from_str(raw)
        .map_err(|e| CliError::new(format!("invalid readyz JSON: {e}")))?;
    let obj = val
        .as_object()
        .ok_or_else(|| CliError::new("expected JSON object from /readyz"))?;

    let retrieval_mode = obj
        .get("components")
        .and_then(|c| c.get("semantic_search"))
        .and_then(Value::as_bool)
        .map(|semantic| if semantic { "hybrid" } else { "fts_only" }.to_owned());

    let watch_val = obj.get("watch").and_then(|w| w.get("conflicts"));
    let peer_val = obj.get("peer_sync").and_then(|p| p.get("conflicts"));
    let direct_val = obj.get("sync_conflicts");

    let watch_conflicts = watch_val.and_then(count_conflict_value).unwrap_or(0);
    let peer_conflicts = peer_val.and_then(count_conflict_value).unwrap_or(0);
    let direct_conflicts = direct_val.and_then(count_conflict_value).unwrap_or(0);

    let mut sync_conflict_paths = Vec::new();
    for val in [watch_val, peer_val, direct_val].into_iter().flatten() {
        extract_conflict_paths(val, &mut sync_conflict_paths);
    }

    let sync_health = obj
        .get("sync_health")
        .filter(|v| !v.is_null())
        .and_then(|v| serde_json::from_value::<WorkspaceSyncHealth>(v.clone()).ok());
    let mut sync_conflict_count = watch_conflicts + peer_conflicts + direct_conflicts;
    if let Some(ref sh) = sync_health {
        sync_conflict_count = sync_conflict_count.max(sh.conflict_count);
        for c in &sh.conflicts {
            push_unique_string(&mut sync_conflict_paths, &c.path);
        }
    }

    Ok(ReadyzSummary {
        retrieval_mode,
        sync_conflict_count,
        sync_conflict_paths,
        sync_health,
    })
}

fn push_unique(
    out: &mut Vec<DetectedSyncFolder>,
    seen: &mut BTreeSet<PathBuf>,
    provider: &str,
    label: impl Into<String>,
    path: PathBuf,
) {
    if path.is_dir() && seen.insert(path.clone()) {
        out.push(DetectedSyncFolder {
            provider: provider.to_owned(),
            label: label.into(),
            path,
        });
    }
}

fn scan_obsidian_vaults(
    dir: &Path,
    out: &mut Vec<DetectedSyncFolder>,
    seen: &mut BTreeSet<PathBuf>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut children: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    children.sort();
    for child in children {
        if child.join(".obsidian").is_dir() {
            let name = child
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Vault");
            push_unique(out, seen, "obsidian", format!("Obsidian: {name}"), child);
        }
    }
}

/// Detect existing OneDrive, Google Drive, iCloud Drive, Dropbox, and Obsidian folders under `home`.
#[must_use]
pub fn detect_sync_folders(home: &Path) -> Vec<DetectedSyncFolder> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    let mut cloud_roots = Vec::new();

    // Direct home cloud folders.
    let direct_candidates = [
        ("onedrive", "OneDrive", home.join("OneDrive")),
        ("google_drive", "Google Drive", home.join("Google Drive")),
        (
            "google_drive",
            "Google Drive (My Drive)",
            home.join("My Drive"),
        ),
        (
            "icloud",
            "iCloud Drive",
            home.join("Library")
                .join("Mobile Documents")
                .join("com~apple~CloudDocs"),
        ),
        ("dropbox", "Dropbox", home.join("Dropbox")),
    ];
    for (provider, label, path) in direct_candidates {
        if path.is_dir() {
            cloud_roots.push(path.clone());
            push_unique(&mut out, &mut seen, provider, label, path);
        }
    }

    // macOS File Provider CloudStorage roots (e.g. OneDrive-Personal, GoogleDrive-user@example.com).
    let cloud_storage = home.join("Library").join("CloudStorage");
    if let Ok(entries) = std::fs::read_dir(&cloud_storage) {
        let mut children: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        children.sort();
        for child in children {
            let Some(name) = child
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::to_owned)
            else {
                continue;
            };
            if name.starts_with("OneDrive") {
                cloud_roots.push(child.clone());
                push_unique(&mut out, &mut seen, "onedrive", name, child);
            } else if name.starts_with("GoogleDrive") {
                cloud_roots.push(child.clone());
                push_unique(&mut out, &mut seen, "google_drive", name, child);
            } else if name.starts_with("Dropbox") {
                cloud_roots.push(child.clone());
                push_unique(&mut out, &mut seen, "dropbox", name, child);
            }
        }
    }

    // Obsidian vaults inside home, Documents, and detected cloud folders (1 level deep).
    scan_obsidian_vaults(home, &mut out, &mut seen);
    scan_obsidian_vaults(&home.join("Documents"), &mut out, &mut seen);
    for root in cloud_roots {
        scan_obsidian_vaults(&root, &mut out, &mut seen);
    }

    out
}

fn count_md_files_recursive(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            total += count_md_files_recursive(&path);
        } else if file_type.is_file()
            && path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("md"))
        {
            total += 1;
        }
    }
    total
}

/// Recursively count `.md` files in `markdown/skills` and `markdown/instances`.
#[must_use]
pub fn count_workspace_content(workspace_dir: &Path) -> WorkspaceContentCounts {
    let markdown_root = workspace_dir.join("markdown");
    WorkspaceContentCounts {
        skills: count_md_files_recursive(&markdown_root.join("skills")),
        instances: count_md_files_recursive(&markdown_root.join("instances")),
    }
}

fn client_detail(installed: bool, connected: bool) -> String {
    match (installed, connected) {
        (true, true) => "Installed · Connected".to_owned(),
        (true, false) => "Installed · Not connected".to_owned(),
        (false, true) => "Config found · Connected".to_owned(),
        (false, false) => "Not detected".to_owned(),
    }
}

fn find_binary_on_path(os: TargetOs, env: &dyn EnvLookup, names: &[&str]) -> bool {
    let Some(path_var) = non_empty_env(env, "PATH") else {
        return false;
    };
    for dir in path_var.split(os.path_sep()) {
        let trimmed = dir.trim();
        if trimmed.is_empty() {
            continue;
        }
        let base = Path::new(trimmed);
        for name in names {
            if base.join(name).is_file() {
                return true;
            }
        }
    }
    false
}

fn dir_has_entry_prefix(dir: &Path, prefixes: &[&str]) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            return false;
        };
        prefixes.iter().any(|prefix| name_str.starts_with(prefix))
    })
}

fn json_has_escurel_mcp_server(path: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    if let Ok(val) = serde_json::from_str::<Value>(&text)
        && let Some(servers) = val.get("mcpServers").and_then(Value::as_object)
    {
        return servers
            .keys()
            .any(|k| k == "escurel" || k.starts_with("escurel-"));
    }
    false
}

fn toml_has_escurel_mcp_server(path: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    text.lines().any(|line| {
        let trimmed = line.trim();
        trimmed.starts_with("[mcp_servers.escurel")
            || trimmed.starts_with("[mcp_servers.\"escurel")
            || trimmed.starts_with("[mcp_servers.'escurel")
    })
}

fn vscode_settings_has_escurel(path: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    text.contains("\"escurel.gatewayUrl\"") || text.contains("\"escurel.workspace\"")
}

fn claude_desktop_config_path_for(os: TargetOs, env: &dyn EnvLookup, home: &Path) -> PathBuf {
    match os {
        TargetOs::MacOs => home
            .join("Library")
            .join("Application Support")
            .join("Claude")
            .join("claude_desktop_config.json"),
        TargetOs::Windows => non_empty_env(env, "APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData").join("Roaming"))
            .join("Claude")
            .join("claude_desktop_config.json"),
        TargetOs::Linux => non_empty_env(env, "XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"))
            .join("Claude")
            .join("claude_desktop_config.json"),
    }
}

fn vscode_settings_path_for(os: TargetOs, env: &dyn EnvLookup, home: &Path) -> PathBuf {
    match os {
        TargetOs::MacOs => home
            .join("Library")
            .join("Application Support")
            .join("Code")
            .join("User")
            .join("settings.json"),
        TargetOs::Windows => non_empty_env(env, "APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData").join("Roaming"))
            .join("Code")
            .join("User")
            .join("settings.json"),
        TargetOs::Linux => non_empty_env(env, "XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"))
            .join("Code")
            .join("User")
            .join("settings.json"),
    }
}

/// Detect installed and connected status for all 7 supported AI clients without mutating files.
#[must_use]
pub fn detect_ai_clients_for(
    os: TargetOs,
    env: &dyn EnvLookup,
    home: &Path,
) -> Vec<DetectedClient> {
    // 1. Claude Desktop
    let cd_cfg = claude_desktop_config_path_for(os, env, home);
    let cd_app_exists = os == TargetOs::MacOs && Path::new("/Applications/Claude.app").is_dir();
    let cd_installed =
        cd_app_exists || cd_cfg.is_file() || cd_cfg.parent().is_some_and(Path::is_dir);
    let cd_connected = cd_cfg.is_file() && json_has_escurel_mcp_server(&cd_cfg);

    // 2. Claude Code
    let cc_cfg = home.join(".claude.json");
    let cc_bin_names: &[&str] = if os == TargetOs::Windows {
        &["claude.exe", "claude.cmd", "claude"]
    } else {
        &["claude"]
    };
    let cc_installed = cc_cfg.is_file()
        || home.join(".claude").is_dir()
        || find_binary_on_path(os, env, cc_bin_names);
    let cc_connected = cc_cfg.is_file() && json_has_escurel_mcp_server(&cc_cfg);

    // Shared paths for Antigravity Desktop & AGY CLI
    let ag_cfg = home.join(".gemini").join("config").join("mcp_config.json");
    let ag_legacy_dir = home.join(".gemini").join("antigravity");
    let ag_legacy_cfg = ag_legacy_dir.join("mcp_config.json");
    let localappdata = non_empty_env(env, "LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join("AppData").join("Local"));
    let appdata = non_empty_env(env, "APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join("AppData").join("Roaming"));
    let xdg_config = non_empty_env(env, "XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));

    // 3. Antigravity Desktop
    let ag_bin_names: &[&str] = if os == TargetOs::Windows {
        &["antigravity.exe", "antigravity.cmd", "antigravity"]
    } else {
        &["antigravity"]
    };
    let ag_app_exists = match os {
        TargetOs::MacOs => Path::new("/Applications/Antigravity.app").is_dir(),
        TargetOs::Windows => {
            localappdata.join("Programs").join("Antigravity").is_dir()
                || localappdata.join("Programs").join("antigravity").is_dir()
        }
        TargetOs::Linux => false,
    };
    let ag_installed =
        ag_app_exists || ag_legacy_dir.is_dir() || find_binary_on_path(os, env, ag_bin_names);
    let ag_connected =
        json_has_escurel_mcp_server(&ag_cfg) || json_has_escurel_mcp_server(&ag_legacy_cfg);

    // 4. AGY CLI
    let agy_bin_names: &[&str] = if os == TargetOs::Windows {
        &["agy.exe", "agy.cmd", "agy"]
    } else {
        &["agy"]
    };
    let agy_installed = find_binary_on_path(os, env, agy_bin_names)
        || home.join(".gemini").join("antigravity-cli").is_dir();
    let agy_connected = json_has_escurel_mcp_server(&ag_cfg);

    // Shared Codex config path (used by ChatGPT Desktop & Codex)
    let codex_dir = non_empty_env(env, "CODEX_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".codex"));
    let codex_cfg = codex_dir.join("config.toml");
    let codex_connected = codex_cfg.is_file() && toml_has_escurel_mcp_server(&codex_cfg);

    // 5. ChatGPT Desktop
    let chatgpt_installed = match os {
        TargetOs::MacOs => {
            Path::new("/Applications/ChatGPT.app").is_dir()
                || home
                    .join("Library")
                    .join("Application Support")
                    .join("com.openai.chat")
                    .is_dir()
        }
        TargetOs::Windows => {
            appdata.join("ChatGPT").is_dir()
                || dir_has_entry_prefix(
                    &localappdata.join("Packages"),
                    &["OpenAI.ChatGPT", "OpenAI.Codex"],
                )
                || find_binary_on_path(os, env, &["chatgpt.exe", "chatgpt.cmd", "chatgpt"])
        }
        TargetOs::Linux => {
            xdg_config.join("ChatGPT").is_dir() || find_binary_on_path(os, env, &["chatgpt"])
        }
    };
    let chatgpt_connected = codex_connected;

    // 6. Codex
    let codex_bin_names: &[&str] = if os == TargetOs::Windows {
        &["codex.exe", "codex.cmd", "codex"]
    } else {
        &["codex"]
    };
    let codex_installed =
        codex_cfg.is_file() || codex_dir.is_dir() || find_binary_on_path(os, env, codex_bin_names);

    // 7. VS Code
    let vscode_cfg = vscode_settings_path_for(os, env, home);
    let vscode_app_exists =
        os == TargetOs::MacOs && Path::new("/Applications/Visual Studio Code.app").is_dir();
    let vscode_bin_names: &[&str] = if os == TargetOs::Windows {
        &["code.cmd", "code.exe", "code"]
    } else {
        &["code"]
    };
    let vscode_app_dir = vscode_cfg.parent().and_then(Path::parent);
    let vscode_installed = vscode_app_exists
        || vscode_cfg.is_file()
        || vscode_app_dir.is_some_and(Path::is_dir)
        || find_binary_on_path(os, env, vscode_bin_names);
    let vscode_connected = vscode_cfg.is_file() && vscode_settings_has_escurel(&vscode_cfg);

    vec![
        DetectedClient {
            id: "claude-desktop".to_owned(),
            name: "Claude Desktop".to_owned(),
            installed: cd_installed,
            connected: cd_connected,
            detail: client_detail(cd_installed, cd_connected),
        },
        DetectedClient {
            id: "claude-code".to_owned(),
            name: "Claude Code".to_owned(),
            installed: cc_installed,
            connected: cc_connected,
            detail: client_detail(cc_installed, cc_connected),
        },
        DetectedClient {
            id: "antigravity-desktop".to_owned(),
            name: "Antigravity Desktop".to_owned(),
            installed: ag_installed,
            connected: ag_connected,
            detail: client_detail(ag_installed, ag_connected),
        },
        DetectedClient {
            id: "agy-cli".to_owned(),
            name: "AGY CLI".to_owned(),
            installed: agy_installed,
            connected: agy_connected,
            detail: client_detail(agy_installed, agy_connected),
        },
        DetectedClient {
            id: "chatgpt-desktop".to_owned(),
            name: "ChatGPT Desktop".to_owned(),
            installed: chatgpt_installed,
            connected: chatgpt_connected,
            detail: client_detail(chatgpt_installed, chatgpt_connected),
        },
        DetectedClient {
            id: "codex".to_owned(),
            name: "Codex".to_owned(),
            installed: codex_installed,
            connected: codex_connected,
            detail: client_detail(codex_installed, codex_connected),
        },
        DetectedClient {
            id: "vscode".to_owned(),
            name: "VS Code".to_owned(),
            installed: vscode_installed,
            connected: vscode_connected,
            detail: client_detail(vscode_installed, vscode_connected),
        },
    ]
}

fn normalize_lexical(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for comp in path.components() {
        match comp {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn normalize_for_overlap_check(path: &Path) -> PathBuf {
    let mut cur = path;
    let mut suffix = Vec::new();
    loop {
        if let Ok(canon) = std::fs::canonicalize(cur) {
            let mut resolved = canon;
            for part in suffix.into_iter().rev() {
                resolved.push(part);
            }
            return normalize_lexical(&resolved);
        }
        match (cur.parent(), cur.file_name()) {
            (Some(parent), Some(name)) => {
                suffix.push(name.to_os_string());
                cur = parent;
            }
            _ => return normalize_lexical(path),
        }
    }
}

fn paths_overlap(a: &Path, b: &Path) -> bool {
    let ca = normalize_for_overlap_check(a);
    let cb = normalize_for_overlap_check(b);
    ca.starts_with(&cb) || cb.starts_with(&ca)
}

#[cfg(not(unix))]
const SHARING_RETRY_ATTEMPTS: usize = 10;
#[cfg(not(unix))]
const SHARING_RETRY_DELAY: Duration = Duration::from_millis(10);

#[cfg(not(unix))]
fn is_transient_sharing_error(err: &std::io::Error) -> bool {
    err.kind() == std::io::ErrorKind::PermissionDenied
        || matches!(err.raw_os_error(), Some(5 | 32 | 33))
}

#[cfg(not(unix))]
fn rename_with_sharing_retry(src: &Path, dst: &Path) -> std::io::Result<()> {
    let mut attempt = 0;
    loop {
        match std::fs::rename(src, dst) {
            Ok(()) => return Ok(()),
            Err(err) if is_transient_sharing_error(&err) && attempt < SHARING_RETRY_ATTEMPTS => {
                attempt += 1;
                std::thread::sleep(SHARING_RETRY_DELAY);
            }
            Err(err) => return Err(err),
        }
    }
}

/// Replace `dst` with `src` atomically on Unix, and via sharing-retry + backup
/// rollback on non-Unix targets (Windows) where `rename` cannot overwrite an
/// existing destination file.
#[cfg(any(not(unix), test))]
fn replace_file_atomic_fallback(src: &Path, dst: &Path) -> std::io::Result<()> {
    #[cfg(not(unix))]
    let first = rename_with_sharing_retry(src, dst);
    #[cfg(unix)]
    let first = std::fs::rename(src, dst);

    match first {
        Ok(()) => Ok(()),
        Err(first_err) if dst.exists() => {
            let parent = dst
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            let stem = dst
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("escurel");
            let nanos = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_nanos());
            let backup = parent.join(format!(".{stem}.bak.{}.{nanos}", std::process::id()));
            #[cfg(not(unix))]
            let move_aside = rename_with_sharing_retry(dst, &backup);
            #[cfg(unix)]
            let move_aside = std::fs::rename(dst, &backup);
            move_aside.map_err(|_| first_err)?;

            #[cfg(not(unix))]
            let swap_in = rename_with_sharing_retry(src, dst);
            #[cfg(unix)]
            let swap_in = std::fs::rename(src, dst);
            match swap_in {
                Ok(()) => {
                    let _ = std::fs::remove_file(&backup);
                    Ok(())
                }
                Err(swap_err) => {
                    #[cfg(not(unix))]
                    let _ = rename_with_sharing_retry(&backup, dst);
                    #[cfg(unix)]
                    let _ = std::fs::rename(&backup, dst);
                    Err(swap_err)
                }
            }
        }
        Err(err) => Err(err),
    }
}

fn replace_file_atomic(src: &Path, dst: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::fs::rename(src, dst)
    }
    #[cfg(not(unix))]
    {
        replace_file_atomic_fallback(src, dst)
    }
}

pub(crate) fn configure_no_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

/// Supported API-key embedding providers whose secrets can be stored under OS app data.
pub const API_KEY_PROVIDERS: &[&str] = &["gemini", "openai", "openrouter"];

/// Where [`save_provider_api_key_file`] stores the key for `provider`.
#[must_use]
pub fn provider_api_key_path(data_dir: &Path, provider: &str) -> PathBuf {
    data_dir
        .join("secrets")
        .join(format!("{}.key", provider.trim().to_ascii_lowercase()))
}

/// Atomically save a provider API key to `<data_dir>/secrets/<provider>.key` (0600 on Unix).
///
/// Refuses invalid providers, empty secrets, and any path overlapping a workspace sync folder.
pub fn save_provider_api_key_file(
    data_dir: &Path,
    provider: &str,
    secret: &str,
    sync_dirs: &[PathBuf],
) -> Result<PathBuf, CliError> {
    let normalized_provider = provider.trim().to_ascii_lowercase();
    if !API_KEY_PROVIDERS.contains(&normalized_provider.as_str()) {
        return Err(CliError::new(format!(
            "unsupported API key provider `{provider}` (expected one of: {})",
            API_KEY_PROVIDERS.join(", ")
        )));
    }
    let trimmed_secret = secret.trim();
    if trimmed_secret.is_empty() {
        return Err(CliError::new("API key cannot be empty"));
    }

    let secrets_dir = data_dir.join("secrets");
    let target_path = provider_api_key_path(data_dir, provider);
    for sync_dir in sync_dirs {
        if paths_overlap(data_dir, sync_dir)
            || paths_overlap(&secrets_dir, sync_dir)
            || paths_overlap(&target_path, sync_dir)
        {
            return Err(CliError::new(format!(
                "refusing to store API key inside or overlapping synced workspace folder `{}`",
                sync_dir.display()
            )));
        }
    }

    std::fs::create_dir_all(&secrets_dir)
        .map_err(|e| CliError::new(format!("failed to create secrets directory: {e}")))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mut perms = std::fs::metadata(&secrets_dir)
            .map_err(|e| CliError::new(format!("failed to stat secrets directory: {e}")))?
            .permissions();
        perms.set_mode(0o700);
        std::fs::set_permissions(&secrets_dir, perms)
            .map_err(|e| CliError::new(format!("failed to chmod secrets directory: {e}")))?;
    }

    // Re-check canonical overlap after directory creation in case of symlink redirection.
    for sync_dir in sync_dirs {
        if paths_overlap(&secrets_dir, sync_dir) || paths_overlap(&target_path, sync_dir) {
            return Err(CliError::new(format!(
                "refusing to store API key inside or overlapping synced workspace folder `{}`",
                sync_dir.display()
            )));
        }
    }

    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let tmp_path = secrets_dir.join(format!(
        ".{normalized_provider}.{}.{nanos}.tmp",
        std::process::id()
    ));

    let mut open_opts = std::fs::OpenOptions::new();
    open_opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        open_opts.mode(0o600);
    }

    let mut file = open_opts
        .open(&tmp_path)
        .map_err(|e| CliError::new(format!("failed to create temp secret file: {e}")))?;

    let write_res = (|| -> std::io::Result<()> {
        file.write_all(trimmed_secret.as_bytes())?;
        file.write_all(b"\n")?;
        file.sync_all()
    })();
    drop(file);
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(CliError::new(format!("failed to write secret file: {e}")));
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if let Ok(meta) = std::fs::metadata(&tmp_path) {
            let mut perms = meta.permissions();
            perms.set_mode(0o600);
            let _ = std::fs::set_permissions(&tmp_path, perms);
        }
    }

    if let Err(e) = replace_file_atomic(&tmp_path, &target_path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(CliError::new(format!(
            "failed to finalize secret file `{}`: {e}",
            target_path.display()
        )));
    }

    Ok(target_path)
}

/// Build CLI arguments for `escurel connect <client>`.
#[must_use]
pub fn build_connect_args(client: ClientTarget) -> Vec<String> {
    vec!["connect".to_owned(), client.as_str().to_owned()]
}

/// Build CLI arguments for `escurel init`.
#[must_use]
pub fn build_init_args(workspace: &str, pack: &str, sync_dir: Option<&Path>) -> Vec<String> {
    let mut args = vec![
        "init".to_owned(),
        "--workspace".to_owned(),
        workspace.to_owned(),
        "--pack".to_owned(),
        pack.to_owned(),
    ];
    if let Some(dir) = sync_dir {
        args.push("--sync-dir".to_owned());
        args.push(dir.to_string_lossy().into_owned());
    }
    args
}

/// Build CLI arguments for `escurel workspace add <name> --pack <pack> [--sync-dir <dir>]`.
#[must_use]
pub fn build_workspace_add_args(name: &str, pack: &str, sync_dir: Option<&Path>) -> Vec<String> {
    let mut args = vec![
        "workspace".to_owned(),
        "add".to_owned(),
        name.to_owned(),
        "--pack".to_owned(),
        pack.to_owned(),
    ];
    if let Some(dir) = sync_dir {
        args.push("--sync-dir".to_owned());
        args.push(dir.to_string_lossy().into_owned());
    }
    args
}

/// Build CLI arguments for `escurel [--workspace <ws>] ingest <paths...> --recursive`.
///
/// Returns an empty `Vec` when `paths` is empty.
#[must_use]
pub fn build_ingest_args_for_workspace(workspace: Option<&str>, paths: &[PathBuf]) -> Vec<String> {
    if paths.is_empty() {
        return Vec::new();
    }
    let mut args = Vec::with_capacity(paths.len() + 4);
    if let Some(ws) = workspace.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--workspace".to_owned());
        args.push(ws.to_owned());
    }
    args.push("ingest".to_owned());
    for p in paths {
        args.push(p.to_string_lossy().into_owned());
    }
    args.push("--recursive".to_owned());
    args
}

/// Build CLI arguments for `escurel ingest <paths...> --recursive`.
///
/// Returns an empty `Vec` when `paths` is empty.
#[must_use]
pub fn build_ingest_args(paths: &[PathBuf]) -> Vec<String> {
    build_ingest_args_for_workspace(None, paths)
}

/// Validated embedding provider presets supported by Escurel Solo Local Mode.
pub const EMBEDDING_PROVIDERS: &[&str] = &["zero", "gemini", "openai", "openrouter"];

/// Build CLI arguments for `escurel embedding set --provider <p> [--model <m>] [--api-key-file <path>]`.
pub fn build_embedding_set_args(
    provider: &str,
    model: Option<&str>,
    api_key_file: Option<&Path>,
) -> Result<Vec<String>, CliError> {
    let normalized = provider.trim().to_ascii_lowercase();
    if !EMBEDDING_PROVIDERS.contains(&normalized.as_str()) {
        return Err(CliError::new(format!(
            "unsupported embedding provider `{provider}` (expected one of: {})",
            EMBEDDING_PROVIDERS.join(", ")
        )));
    }
    let mut args = vec![
        "embedding".to_owned(),
        "set".to_owned(),
        "--provider".to_owned(),
        normalized,
    ];
    if let Some(m) = model.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--model".to_owned());
        args.push(m.to_owned());
    }
    if let Some(key_file) = api_key_file {
        let text = key_file.to_string_lossy();
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            args.push("--api-key-file".to_owned());
            args.push(trimmed.to_owned());
        }
    }
    Ok(args)
}

/// Build CLI arguments for `escurel restore <archive> [--force]` (optionally scoped to a workspace).
#[must_use]
pub fn build_restore_args(
    archive_path: &Path,
    workspace: Option<&str>,
    force: bool,
) -> Vec<String> {
    let mut args = Vec::new();
    if let Some(ws) = workspace.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--workspace".to_owned());
        args.push(ws.to_owned());
    }
    args.push("restore".to_owned());
    args.push(archive_path.to_string_lossy().into_owned());
    if force {
        args.push("--force".to_owned());
    }
    args
}

/// Build CLI arguments for `escurel uninstall --dry-run`.
#[must_use]
pub fn build_uninstall_dry_run_args() -> Vec<String> {
    vec!["uninstall".to_owned(), "--dry-run".to_owned()]
}

/// Strip OAuth tokens or secret keys recursively before returning sync payloads to WebView JS.
pub fn redact_sync_secrets(val: &mut Value) {
    match val {
        Value::Object(map) => {
            const SENSITIVE_KEYS: &[&str] = &[
                "access_token",
                "refresh_token",
                "id_token",
                "client_secret",
                "token",
                "bearer_token",
            ];
            for key in SENSITIVE_KEYS {
                map.remove(*key);
            }
            for child in map.values_mut() {
                redact_sync_secrets(child);
            }
        }
        Value::Array(items) => {
            for item in items {
                redact_sync_secrets(item);
            }
        }
        _ => {}
    }
}

/// Validate an external OAuth verification URL before passing it to the OS opener.
/// Strictly requires `https://` with a non-empty host and no whitespace, control chars, or userinfo.
pub fn validate_https_verification_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("verification URL is empty".to_owned());
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(
            "verification URL must not contain whitespace or control characters".to_owned(),
        );
    }
    let rest = trimmed
        .strip_prefix("https://")
        .ok_or_else(|| "verification URL must start with https://".to_owned())?;
    let authority = rest.split('/').next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err("verification URL has an invalid host".to_owned());
    }
    Ok(trimmed.to_owned())
}

fn clean_opt_workspace(workspace: Option<&str>) -> Result<Option<String>, CliError> {
    let Some(ws) = workspace.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    validate_workspace_name(ws).map_err(CliError::new)?;
    Ok(Some(ws.to_owned()))
}

/// Build CLI arguments for `escurel [--workspace <ws>] sync status --json`.
pub fn build_sync_status_args(workspace: Option<&str>) -> Result<Vec<String>, CliError> {
    let mut args = Vec::new();
    if let Some(ws) = clean_opt_workspace(workspace)? {
        args.push("--workspace".to_owned());
        args.push(ws);
    }
    args.push("sync".to_owned());
    args.push("status".to_owned());
    args.push("--json".to_owned());
    Ok(args)
}

/// Build CLI arguments for `escurel [--workspace <ws>] sync now [--timeout-ms <ms>] --json`.
pub fn build_sync_now_args(
    workspace: Option<&str>,
    timeout_ms: Option<u64>,
) -> Result<Vec<String>, CliError> {
    let mut args = Vec::new();
    if let Some(ws) = clean_opt_workspace(workspace)? {
        args.push("--workspace".to_owned());
        args.push(ws);
    }
    args.push("sync".to_owned());
    args.push("now".to_owned());
    if let Some(ms) = timeout_ms {
        args.push("--timeout-ms".to_owned());
        args.push(ms.to_string());
    }
    args.push("--json".to_owned());
    Ok(args)
}

/// Persist an OAuth client secret strictly in OS app data (`<data_dir>/oauth/<ws>-<provider>.client-secret`, 0600 on Unix).
pub fn save_oauth_client_secret_file(
    data_dir: &Path,
    workspace: &str,
    provider: &str,
    secret: &str,
) -> Result<PathBuf, CliError> {
    let ws = clean_opt_workspace(Some(workspace))?
        .ok_or_else(|| CliError::new("workspace name is required for OAuth client secret"))?;
    let normalized_provider = match provider.trim().to_ascii_lowercase().as_str() {
        "onedrive" | "graph" => "onedrive",
        "gdrive" | "google_drive" | "drive" => "gdrive",
        other => {
            return Err(CliError::new(format!(
                "unsupported OAuth sync provider `{other}` (expected `onedrive` or `gdrive`)"
            )));
        }
    };
    let trimmed_secret = secret.trim();
    if trimmed_secret.is_empty() {
        return Err(CliError::new("OAuth client secret cannot be empty"));
    }

    let oauth_dir = data_dir.join("oauth");
    std::fs::create_dir_all(&oauth_dir)
        .map_err(|e| CliError::new(format!("failed to create oauth directory: {e}")))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mut perms = std::fs::metadata(&oauth_dir)
            .map_err(|e| CliError::new(format!("failed to stat oauth directory: {e}")))?
            .permissions();
        perms.set_mode(0o700);
        std::fs::set_permissions(&oauth_dir, perms)
            .map_err(|e| CliError::new(format!("failed to chmod oauth directory: {e}")))?;
    }

    let target_path = oauth_dir.join(format!("{ws}-{normalized_provider}.client-secret"));
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let tmp_path = oauth_dir.join(format!(
        ".{ws}-{normalized_provider}.{}.{nanos}.tmp",
        std::process::id()
    ));

    let mut open_opts = std::fs::OpenOptions::new();
    open_opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        open_opts.mode(0o600);
    }

    let mut file = open_opts
        .open(&tmp_path)
        .map_err(|e| CliError::new(format!("failed to create temp OAuth secret file: {e}")))?;
    let write_res = (|| -> std::io::Result<()> {
        file.write_all(trimmed_secret.as_bytes())?;
        file.write_all(b"\n")?;
        file.sync_all()
    })();
    drop(file);
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(CliError::new(format!(
            "failed to write OAuth secret file: {e}"
        )));
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if let Ok(meta) = std::fs::metadata(&tmp_path) {
            let mut perms = meta.permissions();
            perms.set_mode(0o600);
            let _ = std::fs::set_permissions(&tmp_path, perms);
        }
    }

    if let Err(e) = replace_file_atomic(&tmp_path, &target_path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(CliError::new(format!(
            "failed to finalize OAuth secret file `{}`: {e}",
            target_path.display()
        )));
    }
    Ok(target_path)
}

/// Build CLI arguments for `escurel sync login <onedrive|gdrive> ... --emit-device-code-json`.
pub fn build_sync_login_args(req: &SyncLoginArgs) -> Result<Vec<String>, CliError> {
    let provider = match req.provider.trim().to_ascii_lowercase().as_str() {
        "onedrive" | "graph" => "onedrive",
        "gdrive" | "google_drive" | "drive" => "gdrive",
        other => {
            return Err(CliError::new(format!(
                "unsupported OAuth sync provider `{other}` (expected `onedrive` or `gdrive`)"
            )));
        }
    };
    let mut args = vec!["sync".to_owned(), "login".to_owned(), provider.to_owned()];
    if let Some(ws) = clean_opt_workspace(req.workspace.as_deref())? {
        args.push("--workspace".to_owned());
        args.push(ws);
    }
    if let Some(cid) = req
        .client_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--client-id".to_owned());
        args.push(cid.to_owned());
    }
    if let Some(secret_file) = req
        .client_secret_file
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--client-secret-file".to_owned());
        args.push(secret_file.to_owned());
    }
    if let Some(folder) = req
        .folder
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--folder".to_owned());
        args.push(folder.to_owned());
    }
    if let Some(dev) = req
        .device_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--device-name".to_owned());
        args.push(dev.to_owned());
    }
    if let Some(secs) = req.sync_secs
        && secs > 0
    {
        args.push("--sync-secs".to_owned());
        args.push(secs.to_string());
    }
    if req.apply_config == Some(true) {
        args.push("--apply-config".to_owned());
    }
    args.push("--emit-device-code-json".to_owned());
    Ok(args)
}

/// Build CLI arguments for `escurel sync set` using an explicit OS and environment.
pub fn build_sync_set_args_with_env(
    req: &SyncSetArgs,
    dry_run: bool,
    emit_progress: bool,
    os: TargetOs,
    env: &dyn EnvLookup,
) -> Result<Vec<String>, CliError> {
    let kind = match req.kind.trim().to_ascii_lowercase().as_str() {
        "local" => "local",
        "local_folder" => "local_folder",
        "onedrive" | "graph" => "onedrive",
        "gdrive" | "google_drive" | "drive" => "gdrive",
        other => {
            return Err(CliError::new(format!(
                "unsupported sync kind `{other}` (expected local, local_folder, onedrive, or gdrive)"
            )));
        }
    };
    let mut args = vec![
        "sync".to_owned(),
        "set".to_owned(),
        "--kind".to_owned(),
        kind.to_owned(),
    ];
    if let Some(ws) = clean_opt_workspace(req.workspace.as_deref())? {
        args.push("--workspace".to_owned());
        args.push(ws);
    }
    if let Some(raw_path) = req.path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let expanded = expand_tilde_for(raw_path, os, env);
        args.push("--path".to_owned());
        args.push(expanded.to_string_lossy().into_owned());
    }
    if let Some(folder) = req
        .folder
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--folder".to_owned());
        args.push(folder.to_owned());
    }
    if let Some(fid) = req
        .folder_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--folder-id".to_owned());
        args.push(fid.to_owned());
    }
    if let Some(cid) = req
        .client_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--client-id".to_owned());
        args.push(cid.to_owned());
    }
    if let Some(dev) = req
        .device_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--device-name".to_owned());
        args.push(dev.to_owned());
    }
    if let Some(secs) = req.sync_secs
        && secs > 0
    {
        args.push("--sync-secs".to_owned());
        args.push(secs.to_string());
    }
    if let Some(sp) = req
        .source_policy
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let normalized = match sp.to_ascii_lowercase().as_str() {
            "keep" => "keep",
            "move" => "move",
            other => {
                return Err(CliError::new(format!(
                    "unsupported source policy `{other}` (expected keep or move)"
                )));
            }
        };
        args.push("--source-policy".to_owned());
        args.push(normalized.to_owned());
    }
    if let Some(cp) = req
        .conflict_policy
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let normalized = match cp.to_ascii_lowercase().as_str() {
            "keep-both" | "keep_both" => "keep-both",
            "prefer-local" | "prefer_local" => "prefer-local",
            "prefer-remote" | "prefer_remote" => "prefer-remote",
            other => {
                return Err(CliError::new(format!(
                    "unsupported conflict policy `{other}` (expected keep-both, prefer-local, or prefer-remote)"
                )));
            }
        };
        args.push("--conflict-policy".to_owned());
        args.push(normalized.to_owned());
    }
    if req.skip_final_pull == Some(true) {
        args.push("--skip-final-pull".to_owned());
    }
    if dry_run {
        args.push("--dry-run".to_owned());
        args.push("--json".to_owned());
    } else if emit_progress {
        args.push("--emit-progress-json".to_owned());
    } else {
        args.push("--json".to_owned());
    }
    Ok(args)
}

/// Build CLI arguments for `escurel sync set` using the current OS and process env.
pub fn build_sync_set_args(
    req: &SyncSetArgs,
    dry_run: bool,
    emit_progress: bool,
) -> Result<Vec<String>, CliError> {
    build_sync_set_args_with_env(
        req,
        dry_run,
        emit_progress,
        TargetOs::current(),
        &ProcessEnv,
    )
}

/// Build CLI arguments for `escurel sync recover [--workspace <ws>] --rollback|--resume`.
pub fn build_sync_recover_args(
    workspace: Option<&str>,
    mode: &str,
    emit_progress: bool,
) -> Result<Vec<String>, CliError> {
    let flag = match mode.trim().to_ascii_lowercase().as_str() {
        "rollback" => "--rollback",
        "resume" => "--resume",
        other => {
            return Err(CliError::new(format!(
                "unsupported recovery mode `{other}` (expected rollback or resume)"
            )));
        }
    };
    let mut args = vec!["sync".to_owned(), "recover".to_owned()];
    if let Some(ws) = clean_opt_workspace(workspace)? {
        args.push("--workspace".to_owned());
        args.push(ws);
    }
    args.push(flag.to_owned());
    if emit_progress {
        args.push("--emit-progress-json".to_owned());
    } else {
        args.push("--json".to_owned());
    }
    Ok(args)
}

fn is_lock_held(data_dir: &Path) -> bool {
    let lock_path = data_dir.join("server.lock");
    let guard_path = data_dir.join("server.lock.guard");
    if let Ok(guard) = std::fs::OpenOptions::new().read(true).open(&guard_path) {
        return match guard.try_lock_shared() {
            Ok(()) => {
                let _ = guard.unlock();
                false
            }
            Err(std::fs::TryLockError::WouldBlock) => true,
            Err(_) => false,
        };
    }
    #[cfg(unix)]
    if let Ok(legacy) = std::fs::OpenOptions::new().read(true).open(&lock_path) {
        return match legacy.try_lock_shared() {
            Ok(()) => {
                let _ = legacy.unlock();
                false
            }
            Err(std::fs::TryLockError::WouldBlock) => true,
            Err(_) => false,
        };
    }
    let _ = lock_path;
    false
}

/// Inspect `<data_dir>/server.lock` for an active `maintenance://<purpose>` lock.
#[must_use]
pub fn inspect_maintenance_lock(data_dir: &Path) -> Option<MaintenanceLockStatus> {
    let lock_path = data_dir.join("server.lock");
    let raw = std::fs::read_to_string(&lock_path).ok()?;
    let val: Value = serde_json::from_str(&raw).ok()?;
    if val.get("state").and_then(Value::as_str) == Some("stopped") {
        return None;
    }
    let url = val.get("url").and_then(Value::as_str)?.trim();
    let purpose = url.strip_prefix("maintenance://")?.trim();
    if purpose.is_empty() || !is_lock_held(data_dir) {
        return None;
    }
    let pid = val
        .get("pid")
        .and_then(Value::as_u64)
        .and_then(|p| u32::try_from(p).ok())
        .unwrap_or(0);
    let workspaces = val
        .get("workspaces")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let started_at = val
        .get("started_at")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    Some(MaintenanceLockStatus {
        active: true,
        purpose: purpose.to_owned(),
        pid,
        url: url.to_owned(),
        workspaces,
        started_at,
    })
}

/// Derive a fallback [`MaintenanceLockStatus`] if `escurel status` itself reports a maintenance URL.
#[must_use]
pub fn maintenance_lock_from_status(status: &DaemonStatus) -> Option<MaintenanceLockStatus> {
    if !status.running {
        return None;
    }
    let url = status.listen_url.as_deref()?.trim();
    let purpose = url.strip_prefix("maintenance://")?.trim();
    if purpose.is_empty() {
        return None;
    }
    Some(MaintenanceLockStatus {
        active: true,
        purpose: purpose.to_owned(),
        pid: status.pid.unwrap_or(0),
        url: url.to_owned(),
        workspaces: status.active_workspace.iter().cloned().collect(),
        started_at: String::new(),
    })
}

/// Inspect `<data_dir>/workspaces/<ws>/sync-migration.journal.json` for an unfinished migration.
#[must_use]
pub fn inspect_pending_migration_journal(data_dir: &Path, workspace: &str) -> Option<Value> {
    let ws = workspace.trim();
    if validate_workspace_name(ws).is_err() {
        return None;
    }
    let path = data_dir
        .join("workspaces")
        .join(ws)
        .join("sync-migration.journal.json");
    let raw = std::fs::read_to_string(path).ok()?;
    let mut val: Value = serde_json::from_str(&raw).ok()?;
    let phase = val.get("phase").and_then(Value::as_str).unwrap_or("");
    if phase == "completed" || phase == "rolled_back" {
        return None;
    }
    redact_sync_secrets(&mut val);
    Some(val)
}

/// Parse one NDJSON event line from `escurel sync ...`, redacting any sensitive token keys.
#[must_use]
pub fn parse_sync_ndjson_line(line: &str) -> Option<Value> {
    let trimmed = line.trim();
    if !trimmed.starts_with('{') {
        return None;
    }
    let mut val: Value = serde_json::from_str(trimmed).ok()?;
    if !val.is_object() {
        return None;
    }
    redact_sync_secrets(&mut val);
    Some(val)
}

/// Stream NDJSON lines from a long-running `escurel sync` command using private temp files.
///
/// Tailing a private temp file while polling `child.try_wait()` ensures:
/// 1. Real-time line-by-line event emission for device-code OAuth and migration steps.
/// 2. Zero Windows handle-inheritance hang when `escurel sync set` restarts detached daemons.
/// 3. Immediate cooperative cancellation via `cancel` (`sync_login_cancel_cmd`).
pub fn stream_cli_ndjson(
    bin: &Path,
    args: &[String],
    timeout: Duration,
    cancel: Option<&std::sync::atomic::AtomicBool>,
    mut on_event: impl FnMut(Value),
) -> Result<Option<Value>, CliError> {
    use std::io::Seek as _;

    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    let dir = ensure_cli_capture_dir()?;
    let pid = std::process::id();
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let out_path = dir.join(format!("{pid}-stream-{seq}-out.tmp"));
    let err_path = dir.join(format!("{pid}-stream-{seq}-err.tmp"));

    let out_file = create_capture_file(&out_path)?;
    let err_file = match create_capture_file(&err_path) {
        Ok(f) => f,
        Err(e) => {
            let _ = std::fs::remove_file(&out_path);
            return Err(e);
        }
    };

    let mut cmd = Command::new(bin);
    cmd.args(args);
    configure_no_window(&mut cmd);

    let mut child = match cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::from(out_file))
        .stderr(std::process::Stdio::from(err_file))
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            let _ = std::fs::remove_file(&out_path);
            let _ = std::fs::remove_file(&err_path);
            return Err(CliError::new(format!(
                "failed to execute {}: {e}",
                bin.display()
            )));
        }
    };

    let mut read_offset: u64 = 0;
    let mut partial = String::new();
    let mut last_event: Option<Value> = None;

    let mut drain_stdout = |flush_tail: bool| {
        if let Ok(mut f) = std::fs::File::open(&out_path)
            && f.seek(std::io::SeekFrom::Start(read_offset)).is_ok()
        {
            let mut chunk = Vec::new();
            if let Ok(n) = f.read_to_end(&mut chunk)
                && n > 0
            {
                read_offset += n as u64;
                partial.push_str(&String::from_utf8_lossy(&chunk));
            }
        }
        while let Some(pos) = partial.find('\n') {
            let line = partial[..pos].to_owned();
            partial.drain(..=pos);
            if let Some(ev) = parse_sync_ndjson_line(&line) {
                last_event = Some(ev.clone());
                on_event(ev);
            }
        }
        if flush_tail && !partial.trim().is_empty() {
            let line = std::mem::take(&mut partial);
            if let Some(ev) = parse_sync_ndjson_line(&line) {
                last_event = Some(ev.clone());
                on_event(ev);
            }
        }
    };

    let started = std::time::Instant::now();
    let status = loop {
        drain_stdout(false);

        if cancel.is_some_and(|flag| flag.load(std::sync::atomic::Ordering::SeqCst)) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&out_path);
            let _ = std::fs::remove_file(&err_path);
            return Err(CliError::new("cancelled"));
        }

        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if started.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = std::fs::remove_file(&out_path);
                    let _ = std::fs::remove_file(&err_path);
                    return Err(CliError::new(format!(
                        "timed out waiting for `escurel {}`",
                        args.join(" ")
                    )));
                }
                std::thread::sleep(Duration::from_millis(25));
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_file(&out_path);
                let _ = std::fs::remove_file(&err_path);
                return Err(CliError::new(format!(
                    "failed waiting for {}: {e}",
                    bin.display()
                )));
            }
        }
    };

    drain_stdout(true);
    let stderr_bytes = std::fs::read(&err_path).unwrap_or_default();
    let _ = std::fs::remove_file(&out_path);
    let _ = std::fs::remove_file(&err_path);

    if !status.success() {
        let stderr = String::from_utf8_lossy(&stderr_bytes);
        let from_last_event = last_event
            .as_ref()
            .filter(|ev| ev.get("event").and_then(Value::as_str) == Some("error"))
            .and_then(|ev| ev.get("error").and_then(Value::as_str))
            .map(str::to_owned);
        let detail = from_last_event
            .or_else(|| {
                let trimmed = stderr.trim();
                (!trimmed.is_empty()).then(|| sanitize_cli_failure(trimmed))
            })
            .unwrap_or_else(|| format!("exit status {status}"));
        return Err(CliError::new(detail));
    }

    Ok(last_event)
}

/// Invoke `escurel sync status [--workspace <ws>] --json`.
pub fn run_sync_status(bin: &Path, workspace: Option<&str>) -> Result<Value, CliError> {
    let args = build_sync_status_args(workspace)?;
    let mut val = run_cli_json_value(bin, &args)?;
    redact_sync_secrets(&mut val);
    Ok(val)
}

/// Invoke `escurel sync now [--workspace <ws>] [--timeout-ms <ms>] --json`.
pub fn run_sync_now(
    bin: &Path,
    workspace: Option<&str>,
    timeout_ms: Option<u64>,
) -> Result<Value, CliError> {
    let args = build_sync_now_args(workspace, timeout_ms)?;
    let mut val = run_cli_json_value(bin, &args)?;
    redact_sync_secrets(&mut val);
    Ok(val)
}

/// Invoke `escurel sync set ... --dry-run --json`.
pub fn run_sync_preview(bin: &Path, req: &SyncSetArgs) -> Result<Value, CliError> {
    let args = build_sync_set_args(req, true, false)?;
    let mut val = run_cli_json_value(bin, &args)?;
    redact_sync_secrets(&mut val);
    Ok(val)
}

/// Invoke `escurel sync recover [--workspace <ws>] --rollback|--resume --json`.
pub fn run_sync_recover(
    bin: &Path,
    workspace: Option<&str>,
    mode: &str,
) -> Result<Value, CliError> {
    let args = build_sync_recover_args(workspace, mode, false)?;
    let mut val = run_cli_json_value(bin, &args)?;
    redact_sync_secrets(&mut val);
    Ok(val)
}

/// Return `path` if it exists on disk, or walk up to its nearest existing ancestor directory.
#[must_use]
pub fn nearest_existing_path(path: &Path) -> Option<PathBuf> {
    let mut cur = path;
    loop {
        if !cur.as_os_str().is_empty() && cur.exists() {
            return Some(cur.to_path_buf());
        }
        cur = cur.parent()?;
    }
}

/// Expand a leading `~` or `~/` (or `~\` on Windows) against the user's home directory.
#[must_use]
fn join_os_path(base: &str, rest: &str, os: TargetOs) -> PathBuf {
    match os {
        TargetOs::Windows => {
            let b = base.trim_end_matches(['\\', '/']);
            let r = rest.trim_start_matches(['\\', '/']).replace('/', "\\");
            if r.is_empty() {
                PathBuf::from(b)
            } else {
                PathBuf::from(format!("{b}\\{r}"))
            }
        }
        TargetOs::MacOs | TargetOs::Linux => {
            let b = base.trim_end_matches('/');
            let r = rest.trim_start_matches('/');
            if r.is_empty() {
                PathBuf::from(b)
            } else {
                PathBuf::from(format!("{b}/{r}"))
            }
        }
    }
}

pub fn expand_tilde_for(raw: &str, os: TargetOs, env: &dyn EnvLookup) -> PathBuf {
    let trimmed = raw.trim();
    let home = match os {
        TargetOs::Windows => {
            non_empty_env(env, "USERPROFILE").or_else(|| non_empty_env(env, "HOME"))
        }
        TargetOs::MacOs | TargetOs::Linux => non_empty_env(env, "HOME"),
    };
    let Some(home) = home else {
        return PathBuf::from(trimmed);
    };
    if trimmed == "~" {
        return PathBuf::from(home);
    }
    if let Some(rest) = trimmed.strip_prefix("~/") {
        return join_os_path(&home, rest, os);
    }
    if os == TargetOs::Windows
        && let Some(rest) = trimmed.strip_prefix("~\\")
    {
        return join_os_path(&home, rest, os);
    }
    PathBuf::from(trimmed)
}

/// Expand a leading `~` against the current OS process environment.
#[must_use]
pub fn expand_tilde(raw: &str, env: &dyn EnvLookup) -> PathBuf {
    expand_tilde_for(raw, TargetOs::current(), env)
}

/// Resolve the visible folder path for the given (or default) workspace,
/// expanding a leading `~` if present.
#[must_use]
pub fn resolve_workspace_folder(
    status: &DaemonStatus,
    workspace_name: Option<&str>,
) -> Option<PathBuf> {
    resolve_workspace_folder_for(status, workspace_name, TargetOs::current(), &ProcessEnv)
}

/// Resolve the visible folder path for a specific [`TargetOs`] and [`EnvLookup`].
#[must_use]
pub fn resolve_workspace_folder_for(
    status: &DaemonStatus,
    workspace_name: Option<&str>,
    os: TargetOs,
    env: &dyn EnvLookup,
) -> Option<PathBuf> {
    let target = workspace_name
        .or(status.active_workspace.as_deref())
        .and_then(|name| status.workspaces.iter().find(|w| w.name == name));
    let ws = target.or_else(|| {
        if workspace_name.is_some() {
            None
        } else {
            status
                .workspaces
                .iter()
                .find(|w| w.is_default)
                .or_else(|| status.workspaces.first())
        }
    })?;
    ws.sync_path
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|raw| expand_tilde_for(raw, os, env))
}

/// Longest CLI failure message shown in the UI, in characters.
pub const CLI_FAILURE_MAX_CHARS: usize = 300;

fn json_error_text(value: &Value) -> Option<String> {
    let err = value.get("error")?;
    err.as_str()
        .or_else(|| err.get("message").and_then(Value::as_str))
        .map(str::to_owned)
}

fn decode_cli_error(text: &str) -> Option<String> {
    let parse = |s: &str| {
        serde_json::from_str::<Value>(s)
            .ok()
            .and_then(|v| json_error_text(&v))
    };
    parse(text)
        .or_else(|| text.find("\n{").and_then(|i| parse(&text[i + 1..])))
        .or_else(|| text.lines().rev().find_map(parse))
}

/// The message of a JSON log line, or the line itself.
fn log_line_text(line: &str) -> String {
    serde_json::from_str::<Value>(line)
        .ok()
        .and_then(|v| {
            ["/msg", "/message", "/fields/message", "/error"]
                .iter()
                .find_map(|p| v.pointer(p).and_then(Value::as_str).map(str::to_owned))
        })
        .unwrap_or_else(|| line.to_owned())
}

/// Turn raw CLI failure output into one short line that is safe to display.
///
/// Decodes the CLI's JSON `error` field, removes ANSI escapes, keeps the first
/// line plus the last reported cause, redacts secrets, and caps the length.
#[must_use]
pub fn sanitize_cli_failure(raw: &str) -> String {
    let plain = strip_ansi_escape_sequences(raw);
    let decoded = decode_cli_error(plain.trim()).unwrap_or(plain);
    let text = strip_ansi_escape_sequences(&decoded);
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let Some((headline, rest)) = lines.split_first() else {
        return "escurel failed without an error message".to_owned();
    };
    let cause = rest.iter().enumerate().rev().find_map(|(i, line)| {
        let lower = line.to_ascii_lowercase();
        if lower == "caused by:" {
            rest.get(i + 1).copied()
        } else if lower.starts_with("error:") || lower.starts_with("caused by:") {
            Some(*line)
        } else {
            None
        }
    });
    let message = match cause {
        // `escurel up` ends its headline with a colon and appends the log tail.
        None if headline.ends_with(':') && !rest.is_empty() => {
            format!("{headline} {}", log_line_text(rest[rest.len() - 1]))
        }
        Some(c) if c != *headline => format!("{headline} — {c}"),
        _ => (*headline).to_owned(),
    };
    let message = redact_log_secrets(&message, &[]);
    if message.chars().count() <= CLI_FAILURE_MAX_CHARS {
        return message;
    }
    let mut capped: String = message.chars().take(CLI_FAILURE_MAX_CHARS - 1).collect();
    capped.push('…');
    capped
}

fn cli_capture_timeout(args: &[String]) -> Duration {
    match args.first().map(String::as_str) {
        Some("ingest" | "backup" | "restore") => Duration::from_secs(300),
        _ => Duration::from_secs(120),
    }
}

fn ensure_cli_capture_dir() -> Result<PathBuf, CliError> {
    let dir = std::env::temp_dir().join("escurel-desktop-cli");
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        builder.mode(0o700);
    }
    builder.create(&dir).map_err(|e| {
        CliError::new(format!(
            "failed to create temp capture dir {}: {e}",
            dir.display()
        ))
    })?;
    // Opportunistically clean up stale capture files older than 1 hour.
    if let Ok(entries) = std::fs::read_dir(&dir) {
        let cutoff = std::time::SystemTime::now().checked_sub(Duration::from_secs(3600));
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("tmp") {
                continue;
            }
            if let (Some(cutoff), Ok(meta)) = (cutoff, entry.metadata())
                && let Ok(modified) = meta.modified()
                && modified < cutoff
            {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    Ok(dir)
}

fn create_capture_file(path: &Path) -> Result<std::fs::File, CliError> {
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opts.mode(0o600);
    }
    opts.open(path).map_err(|e| {
        CliError::new(format!(
            "failed to create temp capture file {}: {e}",
            path.display()
        ))
    })
}

/// Execute `cmd` while capturing stdout/stderr via private temp files instead of OS pipes.
///
/// On Windows, `std::process::Command::spawn` inherits handles across child processes, so a
/// detached grandchild daemon (`escurel-server.exe`, `escurel-runner.exe`) would keep pipe write
/// ends open and block `Command::output()` forever. Polling `try_wait()` against temp files
/// returns as soon as the direct CLI process exits.
fn run_command_capture_via_tempfiles(
    cmd: &mut Command,
    bin: &Path,
    args: &[String],
    timeout: Duration,
) -> Result<(std::process::ExitStatus, Vec<u8>, Vec<u8>), CliError> {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    let dir = ensure_cli_capture_dir()?;
    let pid = std::process::id();
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let out_path = dir.join(format!("{pid}-{seq}-out.tmp"));
    let err_path = dir.join(format!("{pid}-{seq}-err.tmp"));

    let out_file = create_capture_file(&out_path)?;
    let err_file = match create_capture_file(&err_path) {
        Ok(f) => f,
        Err(e) => {
            let _ = std::fs::remove_file(&out_path);
            return Err(e);
        }
    };

    let mut child = match cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::from(out_file))
        .stderr(std::process::Stdio::from(err_file))
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            let _ = std::fs::remove_file(&out_path);
            let _ = std::fs::remove_file(&err_path);
            return Err(CliError::new(format!(
                "failed to execute {}: {e}",
                bin.display()
            )));
        }
    };

    let started = std::time::Instant::now();
    let mut poll_ms = 10u64;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if started.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = std::fs::remove_file(&out_path);
                    let _ = std::fs::remove_file(&err_path);
                    return Err(CliError::new(format!(
                        "timed out waiting for `escurel {}`",
                        args.join(" ")
                    )));
                }
                std::thread::sleep(Duration::from_millis(poll_ms));
                poll_ms = (poll_ms + 10).min(50);
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_file(&out_path);
                let _ = std::fs::remove_file(&err_path);
                return Err(CliError::new(format!(
                    "failed waiting for {}: {e}",
                    bin.display()
                )));
            }
        }
    };

    let stdout = std::fs::read(&out_path).unwrap_or_default();
    let stderr = std::fs::read(&err_path).unwrap_or_default();
    let _ = std::fs::remove_file(&out_path);
    let _ = std::fs::remove_file(&err_path);
    Ok((status, stdout, stderr))
}

/// Invoke `escurel` with the given arguments and extra environment variables.
pub fn run_cli_with_env(
    bin: &Path,
    args: &[String],
    extra_env: &[(&str, &str)],
) -> Result<String, CliError> {
    let mut cmd = Command::new(bin);
    cmd.args(args);
    configure_no_window(&mut cmd);
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    let timeout = cli_capture_timeout(args);
    let (status, stdout_bytes, stderr_bytes) =
        run_command_capture_via_tempfiles(&mut cmd, bin, args, timeout)?;

    let stdout = String::from_utf8_lossy(&stdout_bytes).into_owned();
    let stderr = String::from_utf8_lossy(&stderr_bytes).into_owned();
    if !status.success() {
        let detail = if !stderr.trim().is_empty() {
            stderr.trim().to_owned()
        } else if !stdout.trim().is_empty() {
            stdout.trim().to_owned()
        } else {
            format!("exit status {status}")
        };
        return Err(CliError::new(sanitize_cli_failure(&detail)));
    }
    Ok(stdout)
}

/// Invoke `escurel` with the given arguments and return its stdout.
pub fn run_cli(bin: &Path, args: &[String]) -> Result<String, CliError> {
    run_cli_with_env(bin, args, &[])
}

fn run_cli_json_value(bin: &Path, args: &[String]) -> Result<Value, CliError> {
    let stdout = run_cli(bin, args)?;
    serde_json::from_str(&stdout).map_err(|e| {
        CliError::new(format!(
            "invalid JSON from `escurel {}`: {e}",
            args.join(" ")
        ))
    })
}

fn run_cli_json_value_with_env(
    bin: &Path,
    args: &[String],
    extra_env: &[(&str, &str)],
) -> Result<Value, CliError> {
    let stdout = run_cli_with_env(bin, args, extra_env)?;
    serde_json::from_str(&stdout).map_err(|e| {
        CliError::new(format!(
            "invalid JSON from `escurel {}`: {e}",
            args.join(" ")
        ))
    })
}

/// Invoke `escurel runner detect --json`.
pub fn run_runner_detect(bin: &Path) -> Result<Vec<DetectedHarness>, CliError> {
    let stdout = run_cli(
        bin,
        &[
            "runner".to_owned(),
            "detect".to_owned(),
            "--json".to_owned(),
        ],
    )?;
    parse_runner_detect_json(&stdout)
}

/// Invoke `escurel [--workspace <ws>] runner up --json` (passing `ESCUREL_RUNNER_BIN` when resolved).
pub fn run_runner_start(
    bin: &Path,
    runner_bin: Option<&Path>,
    workspace: Option<&str>,
    harness: Option<&str>,
    allowed: Option<&[String]>,
) -> Result<Value, CliError> {
    let profile = RunnerProfileArgs {
        harness: harness.map(str::to_owned),
        allowed: allowed.map(<[String]>::to_vec),
        ..Default::default()
    };
    run_runner_start_with_profile(bin, runner_bin, workspace, &profile)
}

/// Invoke `escurel [--workspace <ws>] runner up --json` with full runner profile flags.
pub fn run_runner_start_with_profile(
    bin: &Path,
    runner_bin: Option<&Path>,
    workspace: Option<&str>,
    profile: &RunnerProfileArgs,
) -> Result<Value, CliError> {
    let args = build_runner_start_args_with_profile(workspace, profile);
    let runner_bin_str = runner_bin.map(|p| p.to_string_lossy().into_owned());
    let extra_env: Vec<(&str, &str)> = match runner_bin_str.as_deref() {
        Some(path) => vec![("ESCUREL_RUNNER_BIN", path)],
        None => Vec::new(),
    };
    run_cli_json_value_with_env(bin, &args, &extra_env)
}

/// Invoke `escurel runner config --json ...` to atomically update `[runner]` in `config.toml`.
pub fn run_runner_config(bin: &Path, profile: &RunnerProfileArgs) -> Result<Value, CliError> {
    let args = build_runner_config_args(profile);
    run_cli_json_value(bin, &args)
}

/// Invoke `escurel runner down --json [--force]`.
pub fn run_runner_stop(bin: &Path, force: bool) -> Result<Value, CliError> {
    let args = build_runner_stop_args(force);
    run_cli_json_value(bin, &args)
}

/// Invoke `escurel status` and parse the resulting [`DaemonStatus`].
pub fn run_status(bin: &Path) -> Result<DaemonStatus, CliError> {
    let stdout = run_cli(bin, &["status".to_owned()])?;
    parse_status_json(&stdout)
}

/// Invoke `escurel workspace list` and parse the resulting workspace list.
pub fn run_workspaces(bin: &Path) -> Result<Vec<WorkspaceSummary>, CliError> {
    let stdout = run_cli(bin, &["workspace".to_owned(), "list".to_owned()])?;
    parse_workspaces_json(&stdout)
}

/// Invoke `escurel doctor` and return the parsed JSON report.
///
/// `escurel doctor` exits with status `1` whenever any check reports `ok: false`
/// while still emitting the complete diagnostic JSON report on stdout; accept
/// that report so Desktop Health Check can render unhealthy diagnostics cleanly.
pub fn run_doctor(bin: &Path) -> Result<Value, CliError> {
    let args = ["doctor".to_owned()];
    let mut cmd = Command::new(bin);
    cmd.args(&args);
    configure_no_window(&mut cmd);
    let timeout = cli_capture_timeout(&args);
    let (status, stdout_bytes, stderr_bytes) =
        run_command_capture_via_tempfiles(&mut cmd, bin, &args, timeout)?;
    let stdout = String::from_utf8_lossy(&stdout_bytes);
    let stderr = String::from_utf8_lossy(&stderr_bytes);
    if let Ok(val) = serde_json::from_str::<Value>(&stdout)
        && val.is_object()
        && val.get("ok").and_then(Value::as_bool).is_some()
        && val.get("checks").and_then(Value::as_array).is_some()
    {
        return Ok(val);
    }
    if !status.success() {
        let detail = if !stderr.trim().is_empty() {
            stderr.trim().to_owned()
        } else if !stdout.trim().is_empty() {
            stdout.trim().to_owned()
        } else {
            format!("exit status {status}")
        };
        return Err(CliError::new(sanitize_cli_failure(&detail)));
    }
    serde_json::from_str(&stdout)
        .map_err(|e| CliError::new(format!("invalid JSON from `escurel doctor`: {e}")))
}

/// Build CLI arguments for `escurel mobile status --json`.
#[must_use]
pub fn build_mobile_status_args() -> Vec<String> {
    vec![
        "mobile".to_owned(),
        "status".to_owned(),
        "--json".to_owned(),
    ]
}

/// Build CLI arguments for `escurel [--workspace <ws>] mobile pair [--url <url>] [--label <label>] --json`.
pub fn build_mobile_pair_args(
    workspace: &str,
    url: Option<&str>,
    label: Option<&str>,
) -> Result<Vec<String>, String> {
    let ws = workspace.trim();
    validate_workspace_name(ws)?;
    let mut args = vec![
        "--workspace".to_owned(),
        ws.to_owned(),
        "mobile".to_owned(),
        "pair".to_owned(),
    ];
    if let Some(u) = url.map(str::trim).filter(|s| !s.is_empty()) {
        let validated = crate::http_client::validate_gateway_url(u)?;
        args.push("--url".to_owned());
        args.push(validated);
    }
    if let Some(l) = label.map(str::trim).filter(|s| !s.is_empty()) {
        if l.chars().any(char::is_control) {
            return Err("device label must not contain control characters".to_owned());
        }
        args.push("--label".to_owned());
        args.push(l.to_owned());
    }
    args.push("--json".to_owned());
    Ok(args)
}

/// Build CLI arguments for `escurel mobile unpair (<id> | --all) --json`.
pub fn build_mobile_unpair_args(id: Option<&str>, all: bool) -> Result<Vec<String>, String> {
    let clean_id = id.map(str::trim).filter(|s| !s.is_empty());
    match (clean_id, all) {
        (Some(_), true) => Err("specify either a device id or --all, not both".to_owned()),
        (None, false) => Err("specify a device id or --all".to_owned()),
        (None, true) => Ok(vec![
            "mobile".to_owned(),
            "unpair".to_owned(),
            "--all".to_owned(),
            "--json".to_owned(),
        ]),
        (Some(tok_id), false) => {
            if tok_id.chars().any(|c| c.is_control() || c.is_whitespace()) {
                return Err(
                    "device id must not contain whitespace or control characters".to_owned(),
                );
            }
            if tok_id.starts_with('-') {
                return Err("device id must not start with '-'".to_owned());
            }
            Ok(vec![
                "mobile".to_owned(),
                "unpair".to_owned(),
                tok_id.to_owned(),
                "--json".to_owned(),
            ])
        }
    }
}

/// Invoke `escurel mobile status --json`.
pub fn run_mobile_status(bin: &Path) -> Result<Value, CliError> {
    run_cli_json_value(bin, &build_mobile_status_args())
}

/// Invoke `escurel [--workspace <ws>] mobile pair [--url <url>] [--label <label>] --json`.
pub fn run_mobile_pair(
    bin: &Path,
    workspace: &str,
    url: Option<&str>,
    label: Option<&str>,
) -> Result<Value, CliError> {
    let args = build_mobile_pair_args(workspace, url, label).map_err(CliError::new)?;
    run_cli_json_value(bin, &args)
}

/// Invoke `escurel mobile unpair (<id> | --all) --json`.
pub fn run_mobile_unpair(bin: &Path, id: Option<&str>, all: bool) -> Result<Value, CliError> {
    let args = build_mobile_unpair_args(id, all).map_err(CliError::new)?;
    run_cli_json_value(bin, &args)
}

/// Invoke `escurel workspace use <name>`.
pub fn run_workspace_use(bin: &Path, name: &str) -> Result<Value, CliError> {
    run_cli_json_value(
        bin,
        &["workspace".to_owned(), "use".to_owned(), name.to_owned()],
    )
}

/// Invoke `escurel init` with the selected workspace, starter pack, and optional sync folder.
pub fn run_init(
    bin: &Path,
    workspace: &str,
    pack: &str,
    sync_dir: Option<&Path>,
) -> Result<Value, CliError> {
    let args = build_init_args(workspace, pack, sync_dir);
    run_cli_json_value(bin, &args)
}

/// Invoke `escurel up`.
pub fn run_up(bin: &Path) -> Result<Value, CliError> {
    run_cli_json_value(bin, &["up".to_owned()])
}

/// Invoke `escurel down`.
pub fn run_down(bin: &Path) -> Result<Value, CliError> {
    run_cli_json_value(bin, &["down".to_owned()])
}

/// Invoke `escurel connect <client>`.
pub fn run_connect(bin: &Path, client: ClientTarget) -> Result<Value, CliError> {
    let args = build_connect_args(client);
    run_cli_json_value(bin, &args)
}

/// Invoke `escurel workspace add <name> --pack <pack> [--sync-dir <dir>]`.
pub fn run_workspace_add(
    bin: &Path,
    name: &str,
    pack: &str,
    sync_dir: Option<&Path>,
) -> Result<Value, CliError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(CliError::new("workspace name is empty"));
    }
    let args = build_workspace_add_args(trimmed, pack.trim(), sync_dir);
    run_cli_json_value(bin, &args)
}

/// Invoke `escurel [--workspace <ws>] ingest <paths...> --recursive`.
pub fn run_ingest_for_workspace(
    bin: &Path,
    workspace: Option<&str>,
    paths: &[PathBuf],
) -> Result<Value, CliError> {
    if let Some(ws) = workspace.map(str::trim).filter(|s| !s.is_empty()) {
        validate_workspace_name(ws).map_err(CliError::new)?;
    }
    let args = build_ingest_args_for_workspace(workspace, paths);
    if args.is_empty() {
        return Err(CliError::new("no files or folders provided for ingest"));
    }
    run_cli_json_value(bin, &args)
}

/// Invoke `escurel ingest <paths...> --recursive`.
pub fn run_ingest(bin: &Path, paths: &[PathBuf]) -> Result<Value, CliError> {
    run_ingest_for_workspace(bin, None, paths)
}

/// Invoke `escurel embedding set --provider <provider> [--model <model>] [--api-key-file <path>]`.
///
/// If an older `escurel` CLI does not yet implement `embedding set`, returns a
/// clear error guiding the user to upgrade or update `config.toml` directly.
pub fn run_embedding_set(
    bin: &Path,
    provider: &str,
    model: Option<&str>,
    api_key_file: Option<&Path>,
) -> Result<Value, CliError> {
    let args = build_embedding_set_args(provider, model, api_key_file)?;
    match run_cli_json_value(bin, &args) {
        Ok(val) => Ok(val),
        Err(err) => {
            let lower = err.message.to_ascii_lowercase();
            if lower.contains("unrecognized subcommand")
                || lower.contains("unknown subcommand")
                || lower.contains("invalid subcommand")
            {
                Err(CliError::new(
                    "Your installed escurel CLI does not support `embedding set` yet. Upgrade escurel or set `[embedding].provider` in config.toml directly.",
                ))
            } else {
                Err(err)
            }
        }
    }
}

/// Contents of a file before a change, so the change can be undone.
#[derive(Debug)]
pub struct FileSnapshot {
    path: PathBuf,
    contents: Option<Vec<u8>>,
}

impl FileSnapshot {
    /// Remember the current contents of `path`; a missing file is remembered as missing.
    pub fn capture(path: &Path) -> Result<Self, CliError> {
        let contents = match std::fs::read(path) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => {
                return Err(CliError::new(format!(
                    "failed to read {}: {e}",
                    path.display()
                )));
            }
        };
        Ok(Self {
            path: path.to_path_buf(),
            contents,
        })
    }

    /// Put the remembered contents back. An existing file keeps its permissions.
    pub fn restore(&self) -> std::io::Result<()> {
        match &self.contents {
            Some(bytes) => std::fs::write(&self.path, bytes),
            None => match std::fs::remove_file(&self.path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            },
        }
    }
}

/// An embedding provider change and how to apply it to the daemon.
#[derive(Debug, Clone, Copy)]
pub struct EmbeddingChange<'a> {
    pub bin: &'a Path,
    pub provider: &'a str,
    pub model: Option<&'a str>,
    pub api_key_file: Option<&'a Path>,
    pub config_path: &'a Path,
    pub was_running: bool,
    pub restart_daemon: bool,
}

/// Save embedding settings and (re)start the daemon with them.
///
/// `snapshots` holds files the caller already changed for this save, such as the
/// API key file. If the daemon does not start with the new settings, those files
/// and `config.toml` are restored, and a daemon that was running is started again.
/// That outcome is reported as `{saved: false, rolled_back, error}`.
pub fn apply_embedding_change(
    change: &EmbeddingChange<'_>,
    mut snapshots: Vec<FileSnapshot>,
) -> Result<Value, CliError> {
    let restore_all = |snapshots: &[FileSnapshot]| {
        snapshots
            .iter()
            .filter_map(|s| s.restore().err())
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
    };

    let config = FileSnapshot::capture(change.config_path);
    let saved = config.and_then(|config| {
        snapshots.push(config);
        run_embedding_set(
            change.bin,
            change.provider,
            change.model,
            change.api_key_file,
        )
    });
    let mut res = match saved {
        Ok(res) if res.is_object() => res,
        Ok(_) => serde_json::json!({}),
        Err(err) => {
            restore_all(&snapshots);
            return Err(err);
        }
    };

    let mut stopped = false;
    let started = if change.restart_daemon {
        let down = if change.was_running {
            run_down(change.bin)
                .map(|_| stopped = true)
                .map_err(|e| format!("Could not stop the daemon: {}", e.message))
        } else {
            Ok(())
        };
        down.and_then(|()| {
            run_up(change.bin)
                .map(|_| ())
                .map_err(|e| format!("The daemon did not start: {}", e.message))
        })
    } else {
        Ok(())
    };

    match started {
        Ok(()) => {
            res["saved"] = Value::Bool(true);
            res["restarted"] = Value::Bool(change.restart_daemon);
            res["rolled_back"] = Value::Bool(false);
            res["daemon_running"] = Value::Bool(change.restart_daemon || change.was_running);
        }
        Err(mut error) => {
            let failures = restore_all(&snapshots);
            if !failures.is_empty() {
                error.push_str(&format!(
                    " Restoring the previous settings failed: {}",
                    failures.join("; ")
                ));
            }
            let mut daemon_running = change.was_running;
            if stopped && let Err(e) = run_up(change.bin) {
                daemon_running = false;
                error.push_str(&format!(" The daemon is stopped: {}", e.message));
            }
            res["saved"] = Value::Bool(!failures.is_empty());
            res["restarted"] = Value::Bool(false);
            res["rolled_back"] = Value::Bool(failures.is_empty());
            res["daemon_running"] = Value::Bool(daemon_running);
            res["error"] = Value::String(error);
        }
    }
    Ok(res)
}

/// Check that a path from the WebView is inside one of `roots` and return the
/// closest existing path. Symlinks and `..` cannot be used to leave a root.
pub fn resolve_openable_path(path: &Path, roots: &[PathBuf]) -> Result<PathBuf, String> {
    let denied = || {
        format!(
            "{} is outside the Escurel data and workspace folders",
            path.display()
        )
    };
    if !path.is_absolute()
        || path
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(denied());
    }
    let existing = nearest_existing_path(path)
        .ok_or_else(|| format!("path does not exist: {}", path.display()))?;
    let real = existing
        .canonicalize()
        .map_err(|e| format!("cannot open {}: {e}", existing.display()))?;
    let allowed = roots
        .iter()
        .filter(|root| root.is_absolute())
        .filter_map(|root| root.canonicalize().ok())
        .any(|root| root.parent().is_some() && real.starts_with(&root));
    if allowed { Ok(existing) } else { Err(denied()) }
}

/// Like [`resolve_openable_path`], but `path` itself must be an existing folder.
pub fn resolve_openable_folder(path: &Path, roots: &[PathBuf]) -> Result<PathBuf, String> {
    let resolved = resolve_openable_path(path, roots)?;
    if resolved == path && resolved.is_dir() {
        Ok(resolved)
    } else {
        Err(format!("not a folder: {}", path.display()))
    }
}

/// Folders and files the WebView may reveal: app data, config, and workspaces.
#[must_use]
pub fn openable_roots(
    data_dir: Option<&Path>,
    status: Option<&DaemonStatus>,
    os: TargetOs,
    env: &dyn EnvLookup,
) -> Vec<PathBuf> {
    let mut roots: Vec<PathBuf> = data_dir.map(Path::to_path_buf).into_iter().collect();
    roots.extend(default_escurel_root_for(os, env));
    if let Some(st) = status {
        let paths = [st.data_dir.as_deref(), st.config_path.as_deref()]
            .into_iter()
            .chain(st.workspaces.iter().map(|ws| ws.sync_path.as_deref()));
        roots.extend(
            paths
                .flatten()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(|raw| expand_tilde_for(raw, os, env)),
        );
    }
    roots
}

/// Invoke `escurel restore <archive> [--force]` (optionally scoped to a workspace).
pub fn run_restore(
    bin: &Path,
    archive_path: &Path,
    workspace: Option<&str>,
    force: bool,
) -> Result<Value, CliError> {
    let args = build_restore_args(archive_path, workspace, force);
    run_cli_json_value(bin, &args)
}

/// Invoke `escurel uninstall --dry-run`.
pub fn run_uninstall_dry_run(bin: &Path) -> Result<Value, CliError> {
    let args = build_uninstall_dry_run_args();
    run_cli_json_value(bin, &args)
}

/// Invoke `escurel backup` (optionally scoped to a workspace).
pub fn run_backup(bin: &Path, workspace: Option<&str>) -> Result<Value, CliError> {
    let mut args = Vec::new();
    if let Some(ws) = workspace.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--workspace".to_owned());
        args.push(ws.to_owned());
    }
    args.push("backup".to_owned());
    run_cli_json_value(bin, &args)
}

fn parse_loopback_http_host_port(url: &str) -> Option<(String, u16)> {
    let rest = url.strip_prefix("http://")?;
    let authority = rest.split('/').next()?;
    if authority.is_empty()
        || authority.contains('@')
        || authority.contains('?')
        || authority.contains('#')
        || authority.chars().any(char::is_whitespace)
    {
        return None;
    }
    let (host, port_str) = if let Some(after_bracket) = authority.strip_prefix('[') {
        let (ipv6, tail) = after_bracket.split_once(']')?;
        let port = tail.strip_prefix(':').unwrap_or("80");
        (ipv6, port)
    } else if let Some((h, p)) = authority.rsplit_once(':') {
        (h, p)
    } else {
        (authority, "80")
    };
    let port: u16 = port_str.parse().ok()?;
    if port == 0 {
        return None;
    }
    let is_loopback = host.eq_ignore_ascii_case("localhost")
        || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback());
    is_loopback.then(|| (host.to_owned(), port))
}

const MCP_MAX_RESPONSE_BYTES: u64 = 16 * 1024 * 1024;

/// Strictly validate a workspace name (`[a-zA-Z0-9_-]+`), rejecting traversal or separators.
pub fn validate_workspace_name(name: &str) -> Result<(), String> {
    if name.is_empty() {
        return Err("workspace name must not be empty".to_owned());
    }
    if !name
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(format!("invalid workspace name: {name:?}"));
    }
    Ok(())
}

fn redact_token(text: &str, token: &str) -> String {
    if token.is_empty() {
        return text.to_owned();
    }
    text.replace(token, "[REDACTED]")
}

pub(crate) fn redact_secret(text: &str, token: &str) -> String {
    redact_token(text, token)
}

/// Resolve the local loopback daemon URL (`server.lock`) and local bearer token strictly in Rust.
pub(crate) fn read_local_gateway_url_and_token(
    data_dir: &Path,
    token_path_override: Option<&Path>,
) -> Result<(String, String), String> {
    let base_url = read_server_lock_url(data_dir)?;
    let _ = parse_loopback_http_host_port(&base_url)
        .ok_or_else(|| format!("refusing non-loopback or non-HTTP daemon URL: {base_url}"))?;
    let token_path = token_path_override
        .map(Path::to_path_buf)
        .unwrap_or_else(|| data_dir.join("token"));
    let raw_token = std::fs::read_to_string(&token_path)
        .map_err(|_| "local daemon bearer token is missing or unreadable".to_owned())?;
    let token = raw_token.trim().to_owned();
    if token.is_empty() {
        return Err("local daemon bearer token is empty".to_owned());
    }
    Ok((base_url, token))
}

pub fn read_server_lock_url(data_dir: &Path) -> Result<String, String> {
    let lock_path = data_dir.join("server.lock");
    let raw = std::fs::read_to_string(&lock_path)
        .map_err(|_| "Escurel daemon is not running (server.lock not found)".to_owned())?;
    let val: Value =
        serde_json::from_str(&raw).map_err(|e| format!("invalid server.lock metadata: {e}"))?;
    if val.get("state").and_then(Value::as_str) == Some("stopped") {
        return Err("Escurel daemon is not running".to_owned());
    }
    val.get("url")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .ok_or_else(|| "Escurel daemon is not running (missing url in server.lock)".to_owned())
}

fn decode_chunked_body(raw: &[u8]) -> Result<Vec<u8>, String> {
    let mut out = Vec::new();
    let mut pos = 0usize;
    loop {
        let rest = &raw[pos..];
        let line_end = rest
            .windows(2)
            .position(|w| w == b"\r\n")
            .map(|i| (i, 2))
            .or_else(|| rest.iter().position(|&b| b == b'\n').map(|i| (i, 1)))
            .ok_or_else(|| "malformed chunked HTTP response (missing size line)".to_owned())?;
        let size_line = std::str::from_utf8(&rest[..line_end.0])
            .map_err(|_| "malformed chunked HTTP response (non-UTF8 size)".to_owned())?;
        let size_hex = size_line.split(';').next().unwrap_or("").trim();
        let size = usize::from_str_radix(size_hex, 16)
            .map_err(|_| format!("malformed chunked HTTP response (bad size {size_hex:?})"))?;
        pos += line_end.0 + line_end.1;
        if size == 0 {
            break;
        }
        let end = pos
            .checked_add(size)
            .ok_or_else(|| "chunked HTTP response size overflow".to_owned())?;
        if end > raw.len() {
            return Err("truncated chunked HTTP response".to_owned());
        }
        out.extend_from_slice(&raw[pos..end]);
        pos = end;
        if raw[pos..].starts_with(b"\r\n") {
            pos += 2;
        } else if raw[pos..].starts_with(b"\n") {
            pos += 1;
        } else {
            return Err("malformed chunked HTTP response (missing chunk terminator)".to_owned());
        }
    }
    Ok(out)
}

fn find_header_end(buf: &[u8]) -> Option<(usize, usize)> {
    if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
        return Some((i, 4));
    }
    buf.windows(2).position(|w| w == b"\n\n").map(|i| (i, 2))
}

fn extract_sse_json_value(body: &str) -> Result<Value, String> {
    let mut last_json: Option<Value> = None;
    let normalized = body.replace("\r\n", "\n");
    for block in normalized.split("\n\n") {
        let mut data_lines = Vec::new();
        for line in block.lines() {
            if let Some(rest) = line.strip_prefix("data:") {
                data_lines.push(rest.trim_start());
            }
        }
        if data_lines.is_empty() {
            continue;
        }
        let payload = data_lines.join("\n");
        let parsed: Value = serde_json::from_str(&payload)
            .map_err(|e| format!("invalid JSON inside SSE MCP event: {e}"))?;
        if parsed.get("result").is_some() || parsed.get("error").is_some() {
            return Ok(parsed);
        }
        last_json = Some(parsed);
    }
    last_json.ok_or_else(|| "SSE MCP response contained no JSON-RPC data event".to_owned())
}

/// Metadata-only remote gateway profile safe to send to WebView JS.
/// NEVER includes `token_file` path or raw bearer token contents.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteGatewayMetadata {
    pub name: String,
    pub url: String,
    pub workspace: Option<String>,
    pub has_token_file: bool,
}

/// Persisted remote Team / Org gateway profile stored in `<data_dir>/remote_gateways.json` (0600).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RemoteGatewayProfile {
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub workspace: Option<String>,
    #[serde(default)]
    pub token_file: Option<String>,
}

impl RemoteGatewayProfile {
    /// Convert to WebView-safe metadata without any token secret or file path.
    #[must_use]
    pub fn to_metadata(&self) -> RemoteGatewayMetadata {
        RemoteGatewayMetadata {
            name: self.name.clone(),
            url: self.url.clone(),
            workspace: self.workspace.clone(),
            has_token_file: self
                .token_file
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()),
        }
    }
}

/// Active MCP routing target (local Solo daemon vs remote Team/Org gateway).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GatewayTarget {
    Local,
    Remote(RemoteGatewayProfile),
}

/// Return `<data_dir>/remote_gateways.json`.
#[must_use]
pub fn remote_gateways_config_path(data_dir: &Path) -> PathBuf {
    data_dir.join("remote_gateways.json")
}

fn split_url_authority_and_path(rest: &str) -> (&str, &str) {
    match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, ""),
    }
}

/// Validate a remote Team / Org gateway URL:
/// - Allows `https://` for any valid host (optional port and path prefix).
/// - Allows `http://` ONLY for loopback hosts (`127.0.0.1`, `[::1]`, `localhost`).
/// - Rejects userinfo (`user@host`), whitespace, control characters, query strings, and fragments.
pub fn validate_remote_gateway_url(url: &str) -> Result<String, String> {
    let trimmed = url.trim();
    if trimmed.is_empty() {
        return Err("gateway URL must not be empty".to_owned());
    }
    if trimmed
        .chars()
        .any(|c| c.is_whitespace() || c.is_control() || c == '?' || c == '#')
    {
        return Err(
            "gateway URL must not contain whitespace, control characters, query, or fragment"
                .to_owned(),
        );
    }

    let (is_https, rest) = if let Some(r) = trimmed.strip_prefix("https://") {
        (true, r)
    } else if let Some(r) = trimmed.strip_prefix("http://") {
        (false, r)
    } else {
        return Err("gateway URL must start with https:// (or loopback http://)".to_owned());
    };

    let (authority, path_prefix) = split_url_authority_and_path(rest);
    if authority.is_empty() {
        return Err("gateway URL is missing host".to_owned());
    }
    if authority.contains('@') {
        return Err("gateway URL must not contain userinfo (user@host)".to_owned());
    }

    if !is_https {
        let loopback_check = format!("http://{authority}");
        if parse_loopback_http_host_port(&loopback_check).is_none() {
            return Err(
                "plain http:// gateway URLs are only allowed for loopback hosts (127.0.0.1, [::1], localhost)"
                    .to_owned(),
            );
        }
    } else {
        // Basic host[:port] sanity check for https://
        let (host, port_opt) = if let Some(after_bracket) = authority.strip_prefix('[') {
            let Some((ipv6, tail)) = after_bracket.split_once(']') else {
                return Err("malformed IPv6 host in gateway URL".to_owned());
            };
            let port = if tail.is_empty() {
                None
            } else if let Some(p) = tail.strip_prefix(':') {
                Some(p)
            } else {
                return Err("malformed authority in gateway URL".to_owned());
            };
            (ipv6, port)
        } else if let Some((h, p)) = authority.rsplit_once(':') {
            (h, Some(p))
        } else {
            (authority, None)
        };
        if host.is_empty() {
            return Err("gateway URL is missing host".to_owned());
        }
        if let Some(p) = port_opt {
            let parsed: u16 = p
                .parse()
                .map_err(|_| "invalid port number in gateway URL".to_owned())?;
            if parsed == 0 {
                return Err("port number must be > 0 in gateway URL".to_owned());
            }
        }
    }

    let clean_path = path_prefix.trim_end_matches('/');
    let scheme = if is_https { "https" } else { "http" };
    Ok(format!("{scheme}://{authority}{clean_path}"))
}

fn validate_remote_gateway_profile(
    mut profile: RemoteGatewayProfile,
) -> Result<RemoteGatewayProfile, String> {
    profile.name = profile.name.trim().to_owned();
    validate_workspace_name(&profile.name)
        .map_err(|_| format!("invalid gateway profile name: {:?}", profile.name))?;
    profile.url = validate_remote_gateway_url(&profile.url)?;
    profile.workspace = profile
        .workspace
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    if let Some(ref ws) = profile.workspace {
        validate_workspace_name(ws)?;
    }
    profile.token_file = profile
        .token_file
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    if let Some(ref tf) = profile.token_file
        && tf.chars().any(char::is_control)
    {
        return Err("token file path must not contain control characters".to_owned());
    }
    Ok(profile)
}

/// Load persisted remote gateway profiles from `<data_dir>/remote_gateways.json`.
pub fn load_remote_gateways(data_dir: &Path) -> Result<Vec<RemoteGatewayProfile>, String> {
    let path = remote_gateways_config_path(data_dir);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let raw = std::fs::read_to_string(&path)
        .map_err(|e| format!("failed to read remote_gateways.json: {e}"))?;
    let profiles: Vec<RemoteGatewayProfile> =
        serde_json::from_str(&raw).map_err(|e| format!("invalid remote_gateways.json: {e}"))?;
    Ok(profiles)
}

/// Atomically persist remote gateway profiles to `<data_dir>/remote_gateways.json` (0600 on Unix).
pub fn save_remote_gateways(
    data_dir: &Path,
    profiles: &[RemoteGatewayProfile],
) -> Result<(), String> {
    std::fs::create_dir_all(data_dir)
        .map_err(|e| format!("failed to create app data directory: {e}"))?;
    let target = remote_gateways_config_path(data_dir);
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let tmp = data_dir.join(format!(
        ".remote_gateways.{}.{nanos}.tmp",
        std::process::id()
    ));
    let json = serde_json::to_string_pretty(profiles)
        .map_err(|e| format!("failed to serialize remote gateways: {e}"))?;

    let mut open_opts = std::fs::OpenOptions::new();
    open_opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        open_opts.mode(0o600);
    }
    let mut file = open_opts
        .open(&tmp)
        .map_err(|e| format!("failed to create temp remote_gateways.json: {e}"))?;
    let write_res = (|| -> std::io::Result<()> {
        file.write_all(json.as_bytes())?;
        file.write_all(b"\n")?;
        file.sync_all()
    })();
    drop(file);
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("failed to write remote_gateways.json: {e}"));
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if let Ok(meta) = std::fs::metadata(&tmp) {
            let mut perms = meta.permissions();
            perms.set_mode(0o600);
            let _ = std::fs::set_permissions(&tmp, perms);
        }
    }

    if let Err(e) = replace_file_atomic(&tmp, &target) {
        let _ = std::fs::remove_file(&tmp);
        return Err(format!("failed to finalize remote_gateways.json: {e}"));
    }
    Ok(())
}

/// Validate and insert or update a remote gateway profile in `<data_dir>/remote_gateways.json`.
/// Preserves existing Phase 1 pairing metadata (`token_id`, pinned owner keys, `hpke_*`,
/// `expires_at_unix`, `refresh_supported`) on all other profiles and when updating the same URL/workspace.
pub fn upsert_remote_gateway(
    data_dir: &Path,
    profile: RemoteGatewayProfile,
) -> Result<Vec<RemoteGatewayProfile>, String> {
    let valid = validate_remote_gateway_profile(profile)?;
    let store_lock = crate::profiles::profile_store_lock(data_dir);
    let _guard = store_lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let store = crate::profiles::ProfileStore::new(data_dir.to_path_buf());
    let mut records = store.load()?;
    let mut wipe_name: Option<String> = None;
    if let Some(existing) = records.iter_mut().find(|p| p.name == valid.name) {
        let same_dest = existing.url == valid.url
            && existing.workspace == valid.workspace
            && existing.token_file == valid.token_file;
        existing.url = valid.url;
        existing.workspace = valid.workspace;
        existing.token_file = valid.token_file;
        if !same_dest {
            existing.token_id = None;
            existing.owner_node = None;
            existing.owner_signing_pubkey_b64 = None;
            existing.hpke_public_key_b64 = None;
            existing.hpke_thumbprint = None;
            existing.expires_at_unix = None;
            existing.refresh_supported = false;
            wipe_name = Some(existing.name.clone());
        }
    } else {
        records.push(crate::profiles::ProfileRecord {
            name: valid.name,
            url: valid.url,
            workspace: valid.workspace,
            token_file: valid.token_file,
            label: None,
            token_id: None,
            owner_node: None,
            owner_signing_pubkey_b64: None,
            hpke_public_key_b64: None,
            hpke_thumbprint: None,
            expires_at_unix: None,
            refresh_supported: false,
        });
    }
    store.save(&records)?;
    // Invalidate cache AFTER saving new profile so concurrent readers never pair
    // the new invalidation generation with the old profile/token!
    if let Some(name) = wipe_name
        && let Ok(cache) = crate::read_cache::EncryptedReadCache::open(data_dir.to_path_buf())
    {
        let _ = cache.invalidate_on_revocation(&format!("remote:{name}"));
    }
    load_remote_gateways(data_dir)
}

/// Remove a named remote gateway profile locally (without performing network revocation;
/// used by async callers that already ran best-effort `POST /oauth/revoke`).
pub(crate) fn remove_remote_gateway_local(
    data_dir: &Path,
    name: &str,
) -> Result<Vec<RemoteGatewayProfile>, String> {
    let trimmed = name.trim();
    let store_lock = crate::profiles::profile_store_lock(data_dir);
    let _guard = store_lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let store = crate::profiles::ProfileStore::new(data_dir.to_path_buf());
    let mut records = store.load()?;
    records.retain(|p| p.name != trimmed);
    store.save(&records)?;
    if let Ok(cache) = crate::read_cache::EncryptedReadCache::open(data_dir.to_path_buf()) {
        let _ = cache.invalidate_on_revocation(&format!("remote:{trimmed}"));
    }
    if !trimmed.is_empty()
        && !trimmed.contains('/')
        && !trimmed.contains('\\')
        && !trimmed.contains("..")
    {
        let _ = std::fs::remove_file(data_dir.join(format!("oauth-{trimmed}.json")));
        let _ = std::fs::remove_file(data_dir.join(format!("token-{trimmed}.txt")));
    }
    load_remote_gateways(data_dir)
}

/// Remove a named remote gateway profile from `<data_dir>/remote_gateways.json`,
/// performing best-effort bounded `POST /oauth/revoke` before deleting local OAuth tokens
/// while preserving all Phase 1 metadata on remaining paired profiles.
pub fn remove_remote_gateway(
    data_dir: &Path,
    name: &str,
) -> Result<Vec<RemoteGatewayProfile>, String> {
    let trimmed = name.trim();
    if crate::profiles::validate_profile_name(trimmed).is_ok() {
        let oauth_path = data_dir.join(format!("oauth-{trimmed}.json"));
        if let Ok(session) = crate::gateway_client::StoredOAuthSession::load(&oauth_path) {
            let _ = crate::gateway_client::revoke_oauth_session_best_effort_blocking(
                data_dir,
                &session,
                Duration::from_secs(3),
            );
        }
    }
    remove_remote_gateway_local(data_dir, trimmed)
}

/// Resolve a target identifier (`"local"`, `"remote:<name>"`, or `"<name>"`).
pub fn resolve_gateway_target(
    target_id: &str,
    profiles: &[RemoteGatewayProfile],
) -> Result<GatewayTarget, String> {
    let trimmed = target_id.trim();
    if trimmed.is_empty() || trimmed == "local" {
        return Ok(GatewayTarget::Local);
    }
    let name = trimmed.strip_prefix("remote:").unwrap_or(trimmed);
    profiles
        .iter()
        .find(|p| p.name == name)
        .cloned()
        .map(GatewayTarget::Remote)
        .ok_or_else(|| format!("unknown remote gateway target: {name}"))
}

fn send_loopback_mcp_post(
    host: &str,
    port: u16,
    path: &str,
    token: Option<&str>,
    req_body: &str,
) -> Result<Value, McpCallError> {
    let redact = |s: &str| match token {
        Some(t) => redact_token(s, t),
        None => s.to_owned(),
    };

    let connect_timeout = Duration::from_secs(3);
    let io_timeout = Duration::from_secs(30);
    let addrs = (host, port)
        .to_socket_addrs()
        .map_err(|e| redact(&format!("failed to resolve loopback server: {e}")))?;
    let mut stream = connect_first_loopback(addrs, connect_timeout)
        .ok_or_else(|| "could not connect to Escurel daemon on loopback".to_owned())?;
    stream
        .set_read_timeout(Some(io_timeout))
        .and_then(|()| stream.set_write_timeout(Some(io_timeout)))
        .map_err(|e| redact(&format!("failed to configure socket timeout: {e}")))?;

    let host_header = if host.contains(':') {
        format!("[{host}]:{port}")
    } else {
        format!("{host}:{port}")
    };
    let auth_header = match token {
        Some(t) if !t.is_empty() => format!("Authorization: Bearer {t}\r\n"),
        _ => String::new(),
    };
    let http_req = format!(
        "POST {path} HTTP/1.1\r\n\
Host: {host_header}\r\n\
{auth_header}Content-Type: application/json\r\n\
Accept: application/json, text/event-stream\r\n\
Content-Length: {}\r\n\
Connection: close\r\n\
\r\n\
{req_body}",
        req_body.len()
    );
    stream
        .write_all(http_req.as_bytes())
        .and_then(|()| stream.flush())
        .map_err(|e| redact(&format!("failed to send MCP request: {e}")))?;

    let mut raw_buf = Vec::new();
    stream
        .take(MCP_MAX_RESPONSE_BYTES)
        .read_to_end(&mut raw_buf)
        .map_err(|e| redact(&format!("failed to read MCP response: {e}")))?;

    let (hdr_end, sep_len) = find_header_end(&raw_buf)
        .ok_or_else(|| "malformed HTTP response from Escurel server".to_owned())?;
    let header_text = std::str::from_utf8(&raw_buf[..hdr_end])
        .map_err(|_| "malformed HTTP headers from Escurel server".to_owned())?;
    let mut lines = header_text.lines();
    let status_line = lines.next().unwrap_or("");
    let status_code: u16 = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| "malformed HTTP status line from Escurel server".to_owned())?;

    let mut content_type = "";
    let mut is_chunked = false;
    let mut content_length: Option<usize> = None;
    for line in lines {
        if let Some((k, v)) = line.split_once(':') {
            let key = k.trim();
            let val = v.trim();
            if key.eq_ignore_ascii_case("content-type") {
                content_type = val;
            } else if key.eq_ignore_ascii_case("transfer-encoding")
                && val.to_ascii_lowercase().contains("chunked")
            {
                is_chunked = true;
            } else if key.eq_ignore_ascii_case("content-length") {
                content_length = val.parse().ok();
            }
        }
    }

    let raw_body = &raw_buf[hdr_end + sep_len..];
    let decoded_body = if is_chunked {
        decode_chunked_body(raw_body).map_err(|e| redact(&e))?
    } else if let Some(len) = content_length {
        raw_body[..raw_body.len().min(len)].to_vec()
    } else {
        raw_body.to_vec()
    };
    let body_text = String::from_utf8(decoded_body)
        .map_err(|_| "MCP response body was not valid UTF-8".to_owned())?;

    parse_mcp_http_response(status_code, content_type, &body_text, token)
}

fn parse_mcp_http_response(
    status_code: u16,
    content_type: &str,
    body_text: &str,
    token: Option<&str>,
) -> Result<Value, McpCallError> {
    let redact = |s: &str| match token {
        Some(t) => redact_token(s, t),
        None => s.to_owned(),
    };

    if !(200..300).contains(&status_code) {
        let snippet: String = body_text.trim().chars().take(400).collect();
        let msg = if snippet.is_empty() {
            format!("MCP HTTP {status_code}")
        } else {
            format!("MCP HTTP {status_code}: {snippet}")
        };
        return Err(McpCallError {
            message: redact(&msg),
            code: None,
            status: Some(status_code),
        });
    }

    let envelope = if content_type
        .to_ascii_lowercase()
        .contains("text/event-stream")
    {
        extract_sse_json_value(body_text)
    } else {
        serde_json::from_str::<Value>(body_text)
            .map_err(|e| format!("invalid JSON-RPC response from Escurel server: {e}"))
    }
    .map_err(|e| redact(&e))?;

    if let Some(err_val) = envelope.get("error").filter(|v| !v.is_null()) {
        let code = err_val
            .get("code")
            .and_then(Value::as_i64)
            .map(|c| format!(" ({c})"))
            .unwrap_or_default();
        let message = err_val
            .get("message")
            .and_then(Value::as_str)
            .unwrap_or("unknown MCP error");
        return Err(McpCallError {
            message: redact(&format!("MCP error{code}: {message}")),
            code: err_val
                .pointer("/data/code")
                .and_then(Value::as_str)
                .map(redact),
            status: None,
        });
    }

    envelope
        .get("result")
        .cloned()
        .ok_or_else(|| "MCP response missing JSON-RPC result".to_owned().into())
}

fn run_http_client_blocking_http<F, Fut, T>(op: F) -> Result<T, crate::http_client::HttpMcpError>
where
    F: FnOnce(crate::http_client::EscurelHttpClient) -> Fut,
    Fut: std::future::Future<Output = Result<T, crate::http_client::HttpMcpError>>,
{
    run_http_client_blocking_http_with_ca(None, op)
}

fn run_http_client_blocking_http_with_ca<F, Fut, T>(
    ca_bundle_override: Option<&Path>,
    op: F,
) -> Result<T, crate::http_client::HttpMcpError>
where
    F: FnOnce(crate::http_client::EscurelHttpClient) -> Fut,
    Fut: std::future::Future<Output = Result<T, crate::http_client::HttpMcpError>>,
{
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| crate::http_client::HttpMcpError {
            message: format!("failed to initialize HTTP runtime: {e}"),
            code: None,
            status: None,
        })?;
    let client = crate::http_client::EscurelHttpClient::with_config_and_ca(
        crate::http_client::EscurelHttpClientConfig::default(),
        ca_bundle_override,
    )?;
    rt.block_on(op(client))
}

fn send_http_mcp_post_http(
    base_url: &str,
    workspace: Option<&str>,
    token: Option<&str>,
    req_body: &Value,
) -> Result<Value, crate::http_client::HttpMcpError> {
    send_http_mcp_post_http_with_ca(base_url, workspace, token, None, req_body)
}

fn send_http_mcp_post_http_with_ca(
    base_url: &str,
    workspace: Option<&str>,
    token: Option<&str>,
    ca_bundle_override: Option<&Path>,
    req_body: &Value,
) -> Result<Value, crate::http_client::HttpMcpError> {
    run_http_client_blocking_http_with_ca(ca_bundle_override, |client| async move {
        client.mcp_post(base_url, workspace, token, req_body).await
    })
}

#[cfg(test)]
fn send_http_mcp_post(
    base_url: &str,
    workspace: Option<&str>,
    token: Option<&str>,
    req_body: &Value,
) -> Result<Value, McpCallError> {
    send_http_mcp_post_http(base_url, workspace, token, req_body).map_err(McpCallError::from)
}

fn send_http_mcp_post_with_ca(
    base_url: &str,
    workspace: Option<&str>,
    token: Option<&str>,
    ca_bundle_override: Option<&Path>,
    req_body: &Value,
) -> Result<Value, McpCallError> {
    send_http_mcp_post_http_with_ca(base_url, workspace, token, ca_bundle_override, req_body)
        .map_err(McpCallError::from)
}

/// Decode standard padded RFC 4648 base64 with a strict upper bound on output bytes.
pub fn decode_base64_bounded(raw: &str, max_bytes: usize) -> Result<Vec<u8>, String> {
    let input: Vec<u8> = raw
        .bytes()
        .filter(|b| !matches!(b, b' ' | b'\t' | b'\r' | b'\n'))
        .collect();
    if input.is_empty() {
        return Ok(Vec::new());
    }
    if !input.len().is_multiple_of(4) {
        return Err("invalid base64 length".to_owned());
    }
    let pad = if input.ends_with(b"==") {
        2
    } else if input.ends_with(b"=") {
        1
    } else {
        0
    };
    let estimated = (input.len() / 4)
        .checked_mul(3)
        .and_then(|n| n.checked_sub(pad))
        .ok_or_else(|| "base64 size overflow".to_owned())?;
    if estimated > max_bytes {
        return Err(crate::outbox::format_file_too_large_error(
            Some(estimated as u64),
            max_bytes as u64,
        ));
    }

    let val = |b: u8| -> Result<u8, String> {
        match b {
            b'A'..=b'Z' => Ok(b - b'A'),
            b'a'..=b'z' => Ok(b - b'a' + 26),
            b'0'..=b'9' => Ok(b - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err("invalid base64 character".to_owned()),
        }
    };

    let mut out = Vec::with_capacity(estimated);
    let chunks = input.chunks_exact(4);
    let total_chunks = chunks.len();
    for (idx, chunk) in chunks.enumerate() {
        let is_last = idx + 1 == total_chunks;
        let c0 = val(chunk[0])?;
        let c1 = val(chunk[1])?;
        match (chunk[2], chunk[3]) {
            (b'=', b'=') => {
                if !is_last {
                    return Err("unexpected base64 padding before end".to_owned());
                }
                let n = (u32::from(c0) << 18) | (u32::from(c1) << 12);
                out.push(((n >> 16) & 0xff) as u8);
            }
            (b'=', _) => {
                return Err("invalid base64 padding".to_owned());
            }
            (b2, b'=') => {
                if !is_last {
                    return Err("unexpected base64 padding before end".to_owned());
                }
                let c2 = val(b2)?;
                let n = (u32::from(c0) << 18) | (u32::from(c1) << 12) | (u32::from(c2) << 6);
                out.push(((n >> 16) & 0xff) as u8);
                out.push(((n >> 8) & 0xff) as u8);
            }
            (b2, b3) => {
                let c2 = val(b2)?;
                let c3 = val(b3)?;
                let n = (u32::from(c0) << 18)
                    | (u32::from(c1) << 12)
                    | (u32::from(c2) << 6)
                    | u32::from(c3);
                out.push(((n >> 16) & 0xff) as u8);
                out.push(((n >> 8) & 0xff) as u8);
                out.push((n & 0xff) as u8);
            }
        }
    }
    Ok(out)
}

/// Sanitize a human label into a valid gateway profile name (`[a-zA-Z0-9_-]+`).
#[must_use]
pub fn sanitize_profile_name(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut last_dash = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "mobile".to_owned()
    } else {
        trimmed.chars().take(48).collect()
    }
}

fn short_endpoint_suffix(url: &str, workspace: &str) -> String {
    // Deterministic FNV-1a 64-bit hash to disambiguate colliding profile labels
    // without silently overwriting another desktop's URL/token or redirecting outbox.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in url
        .trim_end_matches('/')
        .bytes()
        .chain(std::iter::once(b'\n'))
        .chain(workspace.bytes())
    {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{:08x}", h & 0xffff_ffff)
}

fn resolve_paired_profile_name(
    existing: &[RemoteGatewayProfile],
    label: &str,
    url: &str,
    workspace: &str,
) -> String {
    let base_name = sanitize_profile_name(label);
    let normalized_url = url.trim_end_matches('/');
    let same_dest = |p: &RemoteGatewayProfile| {
        p.url.trim_end_matches('/') == normalized_url && p.workspace.as_deref() == Some(workspace)
    };
    let matches_or_unused = |cand: &str| match existing.iter().find(|p| p.name == cand) {
        None => true,
        Some(prev) => same_dest(prev),
    };
    if matches_or_unused(&base_name) {
        return base_name;
    }
    let suffix = short_endpoint_suffix(normalized_url, workspace);
    let first = format!("{base_name}-{suffix}");
    if matches_or_unused(&first) {
        return first;
    }
    let mut n = 2usize;
    loop {
        let cand = format!("{base_name}-{suffix}-{n}");
        if matches_or_unused(&cand) {
            return cand;
        }
        n += 1;
    }
}

/// Persist an exchanged companion bearer token for a parsed `escurel://pair?...` URI
/// into `<data_dir>/tokens/<name>.token` (`0600`) and `<data_dir>/remote_gateways.json` (`0600`).
/// Disambiguates colliding profile names whenever `(url, workspace)` differs so a new
/// pairing can NEVER silently overwrite another destination's credentials or redirect its outbox.
/// Returns `(active_target, workspace, metadata)` with zero bearer tokens.
pub fn save_paired_gateway_profile(
    data_dir: &Path,
    pair: &crate::profiles::PairUri,
    companion_token: &str,
) -> Result<(String, String, Vec<RemoteGatewayMetadata>), String> {
    let exchange = crate::http_client::PairingExchangeResponse {
        id: pair.pairing_id.clone(),
        label: Some(pair.label.clone()),
        workspace: pair.workspace.clone(),
        role: "device".to_owned(),
        expires_at_unix: 0,
        token: companion_token.to_owned(),
        refresh_supported: false,
        owner_node: None,
        owner_signing_pubkey_b64: None,
        hpke_public_key_b64: None,
        hpke_thumbprint: None,
    };
    save_paired_gateway_profile_with_exchange(data_dir, pair, &exchange)
}

/// Persist an exchanged key-bound companion token plus pinned owner signing/HPKE
/// metadata into `<data_dir>/tokens/<name>.token` (`0600`) and `<data_dir>/remote_gateways.json` (`0600`).
pub fn save_paired_gateway_profile_with_exchange(
    data_dir: &Path,
    pair: &crate::profiles::PairUri,
    exchange: &crate::http_client::PairingExchangeResponse,
) -> Result<(String, String, Vec<RemoteGatewayMetadata>), String> {
    let token = exchange.token.trim();
    if token.is_empty() {
        return Err("exchanged companion token must not be empty".to_owned());
    }
    let store_lock = crate::profiles::profile_store_lock(data_dir);
    let _sguard = store_lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    // Fail closed on corrupt remote_gateways.json rather than overwriting existing profiles/tokens.
    let existing = load_remote_gateways(data_dir)?;
    let profile_name =
        resolve_paired_profile_name(&existing, &pair.label, &pair.url, &pair.workspace);
    let token_path = data_dir
        .join("tokens")
        .join(format!("{profile_name}.token"));
    crate::outbox::write_atomic_0600(&token_path, token.as_bytes())?;

    let record = crate::profiles::ProfileRecord {
        name: profile_name.clone(),
        url: pair.url.clone(),
        workspace: Some(pair.workspace.clone()),
        token_file: Some(token_path.to_string_lossy().into_owned()),
        label: Some(pair.label.clone()),
        token_id: exchange.id.clone().or_else(|| pair.pairing_id.clone()),
        owner_node: exchange.owner_node.clone(),
        owner_signing_pubkey_b64: exchange.owner_signing_pubkey_b64.clone(),
        hpke_public_key_b64: exchange.hpke_public_key_b64.clone(),
        hpke_thumbprint: exchange.hpke_thumbprint.clone(),
        expires_at_unix: (exchange.expires_at_unix > 0).then_some(exchange.expires_at_unix),
        refresh_supported: exchange.refresh_supported,
    };
    let store = crate::profiles::ProfileStore::new(data_dir.to_path_buf());
    // Wipe any prior cached inbox/cursor if replacing an existing destination or pairing ID.
    let prior_match = store
        .load()
        .ok()
        .and_then(|recs| recs.into_iter().find(|r| r.name == profile_name));
    let replaced = prior_match.is_some_and(|prev| {
        prev.url != record.url
            || prev.workspace != record.workspace
            || prev.token_id != record.token_id
    });
    store.upsert(record)?;
    if replaced
        && let Ok(cache) = crate::read_cache::EncryptedReadCache::open(data_dir.to_path_buf())
    {
        let _ = cache.invalidate_on_revocation(&format!("remote:{profile_name}"));
    }
    let saved = load_remote_gateways(data_dir)?;
    let meta = saved
        .iter()
        .map(RemoteGatewayProfile::to_metadata)
        .collect();
    Ok((
        format!("remote:{profile_name}"),
        pair.workspace.clone(),
        meta,
    ))
}

/// Redacted outbox item returned to the WebView (never exposes `blob_path`, `body`, or tokens).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OutboxSummary {
    pub event_id: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub workspace: Option<String>,
    pub kind: crate::outbox::OutboxKind,
    pub title: String,
    pub mime: String,
    pub status: &'static str,
    pub delivery_state: crate::outbox::DeliveryState,
    pub delivery_label: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action_label: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index_state: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    pub attempts: u32,
    pub created_at_ms: u64,
}

impl OutboxSummary {
    #[must_use]
    pub fn from_item(item: &crate::outbox::OutboxItem) -> Self {
        let title = item
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .or_else(|| {
                item.filename
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .or_else(|| {
                item.body
                    .as_deref()
                    .and_then(|b| b.lines().next())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or("Capture")
            .chars()
            .take(120)
            .collect();
        let mime = item
            .mime
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(match item.kind {
                crate::outbox::OutboxKind::Text => "text/plain",
                crate::outbox::OutboxKind::Blob => "application/octet-stream",
            })
            .to_owned();
        let status = if item.last_error.is_some() {
            "failed"
        } else {
            "queued"
        };
        Self {
            event_id: item.event_id.clone(),
            workspace: item.workspace.clone(),
            kind: item.kind,
            title,
            mime,
            status,
            delivery_state: item.delivery_state,
            delivery_label: item.delivery_state.plain_label(),
            action_label: item.action_label.clone(),
            index_state: item.index_state.clone(),
            error: item
                .last_error
                .as_deref()
                .map(crate::outbox::humanize_outbox_error),
            attempts: item.attempts,
            created_at_ms: item.created_at_ms,
        }
    }
}

/// Pure-Rust `CaptureSender` backed by `EscurelHttpClient` (local daemon or remote profile).
pub struct HttpCaptureSender {
    data_dir: PathBuf,
    local_token_override: Option<PathBuf>,
    default_target_id: String,
    source: &'static str,
}

impl HttpCaptureSender {
    #[must_use]
    pub fn new(
        data_dir: PathBuf,
        local_token_override: Option<PathBuf>,
        default_target_id: String,
    ) -> Self {
        Self {
            data_dir,
            local_token_override,
            default_target_id,
            source: if cfg!(mobile) { "mobile" } else { "desktop" },
        }
    }

    fn resolve_endpoint(
        &self,
        item: &crate::outbox::OutboxItem,
    ) -> Result<(String, Option<String>, Option<String>), String> {
        let profiles = load_remote_gateways(&self.data_dir).unwrap_or_default();
        let desired_target = item
            .target_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(self.default_target_id.as_str());
        let target = resolve_gateway_target(desired_target, &profiles)?;
        match target {
            GatewayTarget::Local => {
                let base_url = read_server_lock_url(&self.data_dir)?;
                let _ = parse_loopback_http_host_port(&base_url).ok_or_else(|| {
                    format!("refusing non-loopback or non-HTTP daemon URL: {base_url}")
                })?;
                let token_path = self
                    .local_token_override
                    .clone()
                    .unwrap_or_else(|| self.data_dir.join("token"));
                let raw = std::fs::read_to_string(&token_path)
                    .map_err(|_| "local daemon bearer token is missing or unreadable".to_owned())?;
                let tok = raw.trim().to_owned();
                if tok.is_empty() {
                    return Err("local daemon bearer token is empty".to_owned());
                }
                let ws = item
                    .workspace
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned);
                Ok((base_url, ws, Some(tok)))
            }
            GatewayTarget::Remote(profile) => {
                let validated = validate_remote_gateway_url(&profile.url)?;
                let stripped = validated
                    .trim_end_matches('/')
                    .strip_suffix("/mcp")
                    .unwrap_or_else(|| validated.trim_end_matches('/'))
                    .to_owned();
                let ws = item
                    .workspace
                    .as_deref()
                    .or(profile.workspace.as_deref())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_owned);
                let token = if let Some(tf) = profile
                    .token_file
                    .as_deref()
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                {
                    let raw = std::fs::read_to_string(tf).map_err(|_| {
                        "remote gateway bearer token file is missing or unreadable".to_owned()
                    })?;
                    let tok = raw.trim().to_owned();
                    if tok.is_empty() {
                        return Err("remote gateway bearer token file is empty".to_owned());
                    }
                    Some(tok)
                } else {
                    None
                };
                Ok((stripped, ws, token))
            }
        }
    }
}

impl crate::outbox::CaptureSender for HttpCaptureSender {
    fn send_text(&self, item: &crate::outbox::OutboxItem) -> Result<Value, String> {
        let (base_url, ws, token) = self.resolve_endpoint(item)?;
        let mut arguments = serde_json::Map::new();
        arguments.insert("event_id".to_owned(), Value::String(item.event_id.clone()));
        arguments.insert("source".to_owned(), Value::String(self.source.to_owned()));
        arguments.insert(
            "mime".to_owned(),
            Value::String(item.mime.as_deref().unwrap_or("text/plain").to_owned()),
        );
        arguments.insert(
            "body".to_owned(),
            Value::String(item.body.as_deref().unwrap_or("").to_owned()),
        );
        if let Some(title) = item
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            arguments.insert("title".to_owned(), Value::String(title.to_owned()));
        }
        let label_skill = item
            .label_skill
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("note");
        arguments.insert(
            "label_skill".to_owned(),
            Value::String(label_skill.to_owned()),
        );
        if let Some(conv) = item
            .conversation
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            arguments.insert(
                "provenance".to_owned(),
                serde_json::json!({ "conversation": conv }),
            );
        }
        let rpc_req = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "capture_event",
                "arguments": Value::Object(arguments),
            },
        });
        send_http_mcp_post_http(&base_url, ws.as_deref(), token.as_deref(), &rpc_req)
            .map_err(|e| e.message)
    }

    fn send_blob(&self, item: &crate::outbox::OutboxItem, bytes: Vec<u8>) -> Result<Value, String> {
        let (base_url, ws, token) = self.resolve_endpoint(item)?;
        let filename =
            crate::http_client::sanitize_filename(item.filename.as_deref().unwrap_or("upload.bin"));
        let mime = item
            .mime
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("application/octet-stream")
            .to_owned();
        let payload = crate::http_client::IngestUploadPayload {
            bytes,
            filename,
            mime,
            event_id: item.event_id.clone(),
            title: item.title.clone(),
            label_skill: item.label_skill.clone(),
        };
        run_http_client_blocking_http(|client| async move {
            client
                .ingest_upload(&base_url, ws.as_deref(), token.as_deref(), payload)
                .await
        })
        .map_err(|e| e.message)
    }
}

fn profile_refresh_lock(profile_key: &str) -> std::sync::Arc<std::sync::Mutex<()>> {
    use std::collections::HashMap;
    use std::sync::{Arc, Mutex, OnceLock};
    static LOCKS: OnceLock<Mutex<HashMap<String, Arc<Mutex<()>>>>> = OnceLock::new();
    let map = LOCKS.get_or_init(|| Mutex::new(HashMap::new()));
    let mut guard = map
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    Arc::clone(
        guard
            .entry(profile_key.to_owned())
            .or_insert_with(|| Arc::new(Mutex::new(()))),
    )
}

/// Typed error returned by [`ensure_fresh_remote_token_typed`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RefreshError {
    /// Server definitively rejected the refresh proof with HTTP 401/403.
    Rejected(u16, String),
    /// Transient transport/network/5xx/429 failure — never treat as revocation.
    Transport(String),
    /// Local store/key/config failure.
    Local(String),
}

impl std::fmt::Display for RefreshError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Rejected(_, msg) | Self::Transport(msg) | Self::Local(msg) => f.write_str(msg),
        }
    }
}

/// Refresh a key-bound device's short-lived bearer token when expiring soon (`< 300s`)
/// or forced on HTTP `401`. Uses a per-profile mutex to deduplicate refreshes, reloads
/// `ProfileStore` under the shared store lock before updating ONLY this profile's
/// `expires_at_unix` (never clobbering concurrent profile edits), and returns typed errors.
pub fn ensure_fresh_remote_token_typed(
    data_dir: &Path,
    profile_name: &str,
    workspace_hint: Option<&str>,
    rejected_token: Option<&str>,
    force_refresh: bool,
) -> Result<Option<String>, RefreshError> {
    ensure_fresh_remote_token_bound(
        data_dir,
        profile_name,
        workspace_hint,
        rejected_token,
        None,
        None,
        None,
        force_refresh,
    )
}

/// Like [`ensure_fresh_remote_token_typed`], additionally binding the refresh to the
/// caller's expected `(token_id, base_url)` and enforcing an optional request timeout
/// so concurrent re-pairs can never leak a replacement token to an old URL and slow
/// refreshes cannot stall bounded fan-out callers past their deadline.
#[allow(clippy::too_many_arguments)]
pub fn ensure_fresh_remote_token_bound(
    data_dir: &Path,
    profile_name: &str,
    workspace_hint: Option<&str>,
    rejected_token: Option<&str>,
    expected_token_id: Option<&str>,
    expected_base_url: Option<&str>,
    timeout: Option<std::time::Duration>,
    force_refresh: bool,
) -> Result<Option<String>, RefreshError> {
    let lock_key = format!("{}::{profile_name}", data_dir.display());
    let prof_lock = profile_refresh_lock(&lock_key);
    let _guard = prof_lock
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);

    let store = crate::profiles::ProfileStore::new(data_dir.to_path_buf());
    let (device_id, token_file, expires_at_unix, workspace, raw_url, stripped_url) = {
        let store_lock = crate::profiles::profile_store_lock(data_dir);
        let _sguard = store_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let profiles = store.load().map_err(RefreshError::Local)?;
        let Some(rec) = profiles.iter().find(|p| p.name == profile_name) else {
            return Ok(None);
        };
        let oauth_path = data_dir.join(format!("oauth-{profile_name}.json"));
        if oauth_path.exists() {
            let tok_path = data_dir.join(format!("token-{profile_name}.txt"));
            let stored = crate::gateway_client::StoredOAuthSession::load(&oauth_path)
                .map_err(RefreshError::Local)?;
            if let Some(exp_url) = expected_base_url {
                let norm_exp = crate::gateway_client::normalize_gateway_url_key(exp_url);
                let norm_got =
                    crate::gateway_client::normalize_gateway_url_key(&stored.gateway_url);
                if norm_got != norm_exp {
                    return Ok(None);
                }
            }
            let ca_path = stored.ca_bundle_path.as_deref().map(Path::new);
            let client = crate::gateway_client::build_gateway_http_client(Some(data_dir), ca_path)
                .map_err(RefreshError::Local)?;
            let rejected_owned = rejected_token.map(str::to_owned);
            drop(_sguard);
            let run_fut = async {
                crate::gateway_client::ensure_fresh_access_token_with_mirror_opts(
                    &client,
                    &oauth_path,
                    Some(&tok_path),
                    force_refresh,
                    rejected_owned.as_deref(),
                )
                .await
            };
            let res = if let Ok(handle) = tokio::runtime::Handle::try_current() {
                tokio::task::block_in_place(|| handle.block_on(run_fut))
            } else {
                let rt = tokio::runtime::Builder::new_current_thread()
                    .enable_all()
                    .build()
                    .map_err(|e| RefreshError::Local(format!("build tokio runtime: {e}")))?;
                rt.block_on(run_fut)
            };
            return match res {
                Ok(tok) => Ok(Some(tok)),
                Err(msg) => {
                    let low = msg.to_ascii_lowercase();
                    if low.contains("invalid_grant")
                        || low.contains("oauth refresh rejected")
                        || low.contains("http 401")
                        || low.contains("http 403")
                    {
                        let status = if low.contains("http 403") { 403 } else { 401 };
                        Err(RefreshError::Rejected(status, msg))
                    } else {
                        Err(RefreshError::Transport(msg))
                    }
                }
            };
        }
        if !rec.refresh_supported {
            return Ok(None);
        }
        let Some(device_id) = rec.token_id.clone() else {
            return Ok(None);
        };
        let Some(token_file) = rec.token_file.clone() else {
            return Ok(None);
        };
        let workspace = workspace_hint
            .or(rec.workspace.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| RefreshError::Local("missing workspace for token refresh".to_owned()))?
            .to_owned();
        let raw_url = rec.url.clone();
        let base_url = validate_remote_gateway_url(&rec.url).map_err(RefreshError::Local)?;
        let stripped = base_url
            .trim_end_matches('/')
            .strip_suffix("/mcp")
            .unwrap_or_else(|| base_url.trim_end_matches('/'))
            .to_owned();
        if expected_token_id.is_some_and(|exp| exp != device_id) {
            return Ok(None);
        }
        if expected_base_url.is_some_and(|exp| exp.trim_end_matches('/') != stripped) {
            return Ok(None);
        }
        (
            device_id,
            token_file,
            rec.expires_at_unix,
            workspace,
            raw_url,
            stripped,
        )
    };

    let now_unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    let expiring_soon = expires_at_unix.is_some_and(|exp| exp <= now_unix.saturating_add(300));
    let current_tok = std::fs::read_to_string(&token_file)
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());

    // Skip redundant refresh if another thread already rotated past the rejected token.
    if let Some(ref cur) = current_tok
        && !expiring_soon
        && (!force_refresh || rejected_token.is_some_and(|bad| bad != cur))
    {
        return Ok(Some(cur.clone()));
    }

    let key_store = crate::device_keys::FileDeviceKeyStore::new(data_dir.join("device.key"));
    let dev_key = crate::device_keys::DeviceSigningKeypair::load_or_create(&key_store)
        .map_err(RefreshError::Local)?;
    let device_id_for_check = device_id.clone();
    let refreshed = run_http_client_blocking_http(|client| async move {
        let fut = client.refresh_device_token(&stripped_url, &workspace, &device_id, &dev_key);
        if let Some(dur) = timeout {
            tokio::time::timeout(dur, fut)
                .await
                .map_err(|_| crate::http_client::HttpMcpError {
                    message: "token refresh timed out".to_owned(),
                    code: None,
                    status: None,
                })?
        } else {
            fut.await
        }
    })
    .map_err(|e| match e.status {
        Some(code @ (401 | 403)) => RefreshError::Rejected(code, e.message),
        _ => RefreshError::Transport(e.message),
    })?;

    // Acquire profile_store_lock BEFORE writing the token file, then verify the
    // profile's (name, token_id, url, token_file) still match the record that
    // initiated this refresh so a concurrent re-pair can never be clobbered!
    {
        let store_lock = crate::profiles::profile_store_lock(data_dir);
        let _sguard = store_lock
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut profiles = store.load().map_err(RefreshError::Local)?;
        let Some(rec) = profiles.iter_mut().find(|p| p.name == profile_name) else {
            return Ok(None);
        };
        let still_same_pairing = rec.token_id.as_deref() == Some(device_id_for_check.as_str())
            && rec.url == raw_url
            && rec.token_file.as_deref() == Some(token_file.as_str());
        if !still_same_pairing {
            return Ok(None);
        }
        crate::outbox::write_atomic_0600(Path::new(&token_file), refreshed.token.as_bytes())
            .map_err(RefreshError::Local)?;
        rec.expires_at_unix = Some(refreshed.expires_at_unix);
        store.save(&profiles).map_err(RefreshError::Local)?;
    }
    Ok(Some(refreshed.token))
}

pub fn ensure_fresh_remote_token(
    data_dir: &Path,
    profile_name: &str,
    workspace_hint: Option<&str>,
    force_refresh: bool,
) -> Result<Option<String>, String> {
    ensure_fresh_remote_token_typed(data_dir, profile_name, workspace_hint, None, force_refresh)
        .map_err(|e| e.to_string())
}

impl HttpCaptureSender {
    fn resolve_remote_profile_name(&self, item: &crate::outbox::OutboxItem) -> Option<String> {
        let desired = item
            .target_id
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(self.default_target_id.as_str());
        if desired.is_empty() || desired == "local" {
            return None;
        }
        Some(
            desired
                .strip_prefix("remote:")
                .unwrap_or(desired)
                .to_owned(),
        )
    }

    /// Resolve strict receipt verification policy for an outbox item's target.
    /// For fresh OAuth profiles without a pinned desktop key yet, automatically attempts
    /// zero-CLI bootstrap over `/w/{ws}/mcp` (TOFU-pinning only on an empty slot, never
    /// overwriting an existing different pin). Fails closed on key mismatch or partial pin.
    pub fn pinned_target(
        &self,
        item: &crate::outbox::OutboxItem,
    ) -> Result<crate::outbox::PinPolicy, String> {
        let Some(name) = self.resolve_remote_profile_name(item) else {
            return Ok(crate::outbox::PinPolicy::UnpinnedLocal);
        };
        let store = crate::profiles::ProfileStore::new(self.data_dir.clone());
        let profiles = store.load()?;
        let rec = profiles
            .into_iter()
            .find(|p| p.name == name)
            .ok_or_else(|| {
                "Your computer connection could not be found. Please sign in again.".to_owned()
            })?;
        let oauth_path = self.data_dir.join(format!("oauth-{name}.json"));
        if oauth_path.exists() {
            let stored = crate::gateway_client::StoredOAuthSession::load(&oauth_path)?;
            match (stored.drop_target, stored.owner_signing_pubkey_b64) {
                (Some(target), Some(signing_pubkey_b64)) => {
                    let expected_workspace = item
                        .workspace
                        .clone()
                        .or(Some(target.workspace))
                        .unwrap_or_else(|| "personal".to_owned());
                    return Ok(crate::outbox::PinPolicy::Pinned(
                        crate::outbox::PinnedTarget {
                            owner_node: target.node_id,
                            signing_pubkey_b64,
                            expected_workspace,
                        },
                    ));
                }
                (Some(_), None) | (None, Some(_)) => {
                    return Err(
                        "Your computer's security key is incomplete. Sign out in Settings and sign in again to reconnect."
                            .to_owned(),
                    );
                }
                (None, None) => {
                    let expected_workspace = item
                        .workspace
                        .clone()
                        .or_else(|| {
                            let ws = stored.workspace.trim();
                            if ws.is_empty() {
                                None
                            } else {
                                Some(ws.to_owned())
                            }
                        })
                        .unwrap_or_else(|| "personal".to_owned());
                    let data_dir = self.data_dir.clone();
                    let name_owned = name.clone();
                    let ws_opt = Some(expected_workspace.clone());
                    let boot_res = run_gateway_async_blocking(async move {
                        crate::gateway_client::bootstrap_and_pin_oauth_profile(
                            &data_dir,
                            &name_owned,
                            ws_opt.as_deref(),
                        )
                        .await
                    })?;
                    match boot_res {
                        Ok(crate::gateway_client::BootstrapDropKeyOutcome::Descriptor(
                            validated,
                        )) => {
                            return Ok(crate::outbox::PinPolicy::Pinned(
                                crate::outbox::PinnedTarget {
                                    owner_node: validated.drop_target.node_id,
                                    signing_pubkey_b64: validated.owner_signing_pubkey_b64,
                                    expected_workspace,
                                },
                            ));
                        }
                        Ok(
                            crate::gateway_client::BootstrapDropKeyOutcome::UnsupportedByDesktop,
                        ) => {
                            return Ok(crate::outbox::PinPolicy::UnpinnedOAuthOnline {
                                expected_workspace,
                            });
                        }
                        Ok(crate::gateway_client::BootstrapDropKeyOutcome::DesktopOffline) => {
                            return Err("Waiting for your computer to reconnect".to_owned());
                        }
                        Err(err) => return Err(err.to_string()),
                    }
                }
            }
        }
        let (Some(owner_node), Some(signing_pubkey_b64)) =
            (rec.owner_node, rec.owner_signing_pubkey_b64)
        else {
            if rec.refresh_supported {
                return Err(
                    "Your computer's security key is incomplete. Please reconnect your computer."
                        .to_owned(),
                );
            }
            return Ok(crate::outbox::PinPolicy::UnpinnedLocal);
        };
        let expected_workspace = item
            .workspace
            .clone()
            .or(rec.workspace)
            .unwrap_or_else(|| "personal".to_owned());
        Ok(crate::outbox::PinPolicy::Pinned(
            crate::outbox::PinnedTarget {
                owner_node,
                signing_pubkey_b64,
                expected_workspace,
            },
        ))
    }

    fn send_text_http(
        &self,
        item: &crate::outbox::OutboxItem,
    ) -> Result<Value, crate::http_client::HttpMcpError> {
        let (base_url, ws, token) =
            self.resolve_endpoint(item)
                .map_err(|e| crate::http_client::HttpMcpError {
                    message: e,
                    code: None,
                    status: None,
                })?;
        let mut arguments = serde_json::Map::new();
        arguments.insert("event_id".to_owned(), Value::String(item.event_id.clone()));
        arguments.insert("source".to_owned(), Value::String(self.source.to_owned()));
        arguments.insert(
            "mime".to_owned(),
            Value::String(item.mime.as_deref().unwrap_or("text/plain").to_owned()),
        );
        arguments.insert(
            "body".to_owned(),
            Value::String(item.body.as_deref().unwrap_or("").to_owned()),
        );
        if let Some(title) = item
            .title
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            arguments.insert("title".to_owned(), Value::String(title.to_owned()));
        }
        let label_skill = item
            .label_skill
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("note");
        arguments.insert(
            "label_skill".to_owned(),
            Value::String(label_skill.to_owned()),
        );
        if let Some(conv) = item
            .conversation
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            arguments.insert(
                "provenance".to_owned(),
                serde_json::json!({ "conversation": conv }),
            );
        }
        let rpc_req = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "capture_event",
                "arguments": Value::Object(arguments),
            },
        });
        send_http_mcp_post_http(&base_url, ws.as_deref(), token.as_deref(), &rpc_req)
    }

    fn send_blob_http(
        &self,
        item: &crate::outbox::OutboxItem,
        blob_path: &Path,
    ) -> Result<Value, crate::http_client::HttpMcpError> {
        let (base_url, ws, token) =
            self.resolve_endpoint(item)
                .map_err(|e| crate::http_client::HttpMcpError {
                    message: e,
                    code: None,
                    status: None,
                })?;
        let bytes = std::fs::read(blob_path).map_err(|e| crate::http_client::HttpMcpError {
            message: format!("failed to read staged blob for {}: {e}", item.event_id),
            code: None,
            status: None,
        })?;
        let filename =
            crate::http_client::sanitize_filename(item.filename.as_deref().unwrap_or("upload.bin"));
        let mime = item
            .mime
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("application/octet-stream")
            .to_owned();
        let payload = crate::http_client::IngestUploadPayload {
            bytes,
            filename,
            mime,
            event_id: item.event_id.clone(),
            title: item.title.clone(),
            label_skill: item.label_skill.clone(),
        };
        run_http_client_blocking_http(|client| async move {
            client
                .ingest_upload(&base_url, ws.as_deref(), token.as_deref(), payload)
                .await
        })
    }

    fn extract_receipt(val: &Value) -> Option<crate::device_keys::SignedCaptureReceipt> {
        let raw = val
            .get("receipt")
            .or_else(|| val.get("result").and_then(|r| r.get("receipt")))?;
        serde_json::from_value(raw.clone()).ok()
    }
    fn try_gateway_send(
        &self,
        item: &crate::outbox::OutboxItem,
        bytes: Vec<u8>,
        filename: String,
        mime: String,
    ) -> Option<Result<crate::outbox::SendOutcome, String>> {
        let name = self.resolve_remote_profile_name(item)?;
        let oauth_path = self.data_dir.join(format!("oauth-{name}.json"));
        if !oauth_path.exists() {
            return None;
        }
        let tok_path = self.data_dir.join(format!("token-{name}.txt"));
        let res = (|| -> Result<crate::outbox::SendOutcome, String> {
            let stored = crate::gateway_client::StoredOAuthSession::load(&oauth_path)?;
            let ca_path = stored.ca_bundle_path.as_deref().map(Path::new);
            let client =
                crate::gateway_client::build_gateway_http_client(Some(&self.data_dir), ca_path)?;
            let key_store =
                crate::device_keys::FileDeviceKeyStore::new(self.data_dir.join("device.key"));
            let kp = crate::device_keys::DeviceSigningKeypair::load_or_create(&key_store)?;
            let sk_bytes = crate::device_keys::DeviceKeyStore::load(&key_store)?
                .ok_or_else(|| "device signing key missing".to_owned())?;
            let signing_key = p256::ecdsa::SigningKey::from_slice(&sk_bytes)
                .map_err(|e| format!("invalid device signing key: {e}"))?;
            let pk_b64 = kp.public_key_b64();
            let sender_device_id = format!(
                "device-{}",
                &crate::device_keys::sha256_hex(pk_b64.as_bytes())[..16]
            );
            let Some(sender_sub) = stored
                .account_sub
                .clone()
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
            else {
                return Err("Your sign-in expired. Please sign in again.".to_owned());
            };
            let payload_sha = crate::device_keys::sha256_hex(&bytes);
            if let Some(ref item_sha) = item.content_sha256
                && !item_sha.trim().is_empty()
                && !item_sha.eq_ignore_ascii_case(&payload_sha)
            {
                return Err(format!(
                    "staged payload hash mismatch for `{}`; refusing to send",
                    item.event_id
                ));
            }
            let effective_label_skill = if matches!(item.kind, crate::outbox::OutboxKind::Text) {
                item.label_skill.clone().or_else(|| Some("note".to_owned()))
            } else {
                item.label_skill.clone()
            };
            let cache_dir = self.data_dir.join("offline_drops");
            let req = crate::gateway_client::OfflineDropRequest {
                sender_device_id,
                sender_sub,
                event_id: item.event_id.clone(),
                filename,
                mime,
                bytes,
                label_skill: effective_label_skill,
                ttl_sec: 0,
            };

            let (mut target, owner_pk_opt) = match (
                stored.drop_target.clone(),
                stored.owner_signing_pubkey_b64.clone(),
            ) {
                (Some(t), Some(pk)) => (Some(t), Some(pk)),
                (None, None) => (None, None),
                _ => {
                    return Err(
                        "Your computer's security key is incomplete. Sign out in Settings and sign in again to reconnect."
                            .to_owned(),
                    );
                }
            };

            // Layer 1 (unpinned online workspace delivery for older desktops without bootstrap):
            // NEVER attempts an unencrypted offline drop; stays safely queued if desktop is offline.
            let Some(mut target) = target.take() else {
                let ws = item
                    .workspace
                    .clone()
                    .unwrap_or_else(|| stored.workspace.clone());
                let gw_url = stored.gateway_url.clone();
                let run_online_fut = async move {
                    let access_token =
                        crate::gateway_client::ensure_fresh_access_token_with_mirror(
                            &client,
                            &oauth_path,
                            Some(&tok_path),
                        )
                        .await?;
                    let outcome = match crate::gateway_client::send_capture_online_workspace(
                        &client,
                        &gw_url,
                        &ws,
                        &access_token,
                        &req,
                    )
                    .await
                    {
                        Err(crate::gateway_client::OnlineWorkspaceSendError::AuthRejected(
                            401,
                            _,
                        )) => {
                            let refreshed =
                                crate::gateway_client::ensure_fresh_access_token_with_mirror_opts(
                                    &client,
                                    &oauth_path,
                                    Some(&tok_path),
                                    true,
                                    Some(&access_token),
                                )
                                .await?;
                            crate::gateway_client::send_capture_online_workspace(
                                &client, &gw_url, &ws, &refreshed, &req,
                            )
                            .await
                            .map_err(|e| e.to_string())?
                        }
                        other => other.map_err(|e| e.to_string())?,
                    };
                    match outcome {
                        crate::gateway_client::GatewayCaptureOutcome::Online { body, .. } => {
                            let gw_rcpt = body
                                .get("receipt")
                                .filter(|v| v.get("sig").is_some())
                                .cloned();
                            let v1_rcpt = if gw_rcpt.is_none() {
                                Self::extract_receipt(&body)
                            } else {
                                None
                            };
                            Ok(crate::outbox::SendOutcome {
                                receipt: v1_rcpt,
                                gateway_owner_receipt: gw_rcpt,
                                index_state: None,
                            })
                        }
                        crate::gateway_client::GatewayCaptureOutcome::OfflineDrop(_) => {
                            Err("Waiting for your computer to reconnect".to_owned())
                        }
                    }
                };
                return run_gateway_async_blocking(run_online_fut)?;
            };

            if let Some(ref ws) = item.workspace {
                target.workspace = ws.clone();
            }
            let needs_sender_reg = stored.sender_registered_for_gen != Some(target.enrollment_gen);
            let data_dir = self.data_dir.clone();
            let name_owned = name.clone();
            let item_ws = item.workspace.clone();
            let run_fut = async move {
                // If this pinned profile was created before auto-sender registration, opportunistically
                // register this phone's sender key on online contact while verifying the desktop's
                // security key still matches our pin (never silently overwriting!).
                if needs_sender_reg
                    && !crate::gateway_client::has_cached_offline_drop(
                        Some(&cache_dir),
                        &target,
                        &req.event_id,
                    )
                    && let Err(
                        err @ crate::gateway_client::BootstrapDropKeyError::InvalidDescriptor(_),
                    ) = crate::gateway_client::bootstrap_and_pin_oauth_profile(
                        &data_dir,
                        &name_owned,
                        item_ws.as_deref(),
                    )
                    .await
                {
                    return Err(err.to_string());
                }

                let mut access_token =
                    crate::gateway_client::ensure_fresh_access_token_with_mirror(
                        &client,
                        &oauth_path,
                        Some(&tok_path),
                    )
                    .await?;
                let poll_terminal = |tok: &str| {
                    let client = client.clone();
                    let target = target.clone();
                    let ev_id = req.event_id.clone();
                    let owner_pk = owner_pk_opt.clone();
                    let p_sha = payload_sha.clone();
                    let cache_dir = cache_dir.clone();
                    let tok = tok.to_owned();
                    async move {
                        let Ok(rcpts_val) =
                            crate::gateway_client::fetch_drop_receipts(&client, &tok, &target, 0)
                                .await
                        else {
                            return Ok::<_, String>(None);
                        };
                        let Some(arr) = rcpts_val.get("receipts").and_then(Value::as_array) else {
                            return Ok(None);
                        };
                        for entry in arr {
                            let matches_ev = entry
                                .get("event_id")
                                .and_then(Value::as_str)
                                .is_some_and(|e| e == ev_id);
                            if !matches_ev {
                                continue;
                            }
                            let st = entry.get("status").and_then(Value::as_str).unwrap_or("");
                            if st == "acked"
                                && let Some(signed) = entry.get("signed_receipt")
                                && signed.is_object()
                            {
                                crate::device_keys::verify_gateway_owner_receipt_value(
                                    signed,
                                    owner_pk.as_deref().unwrap_or(""),
                                    &ev_id,
                                    &target.workspace,
                                    &target.node_id,
                                    Some(p_sha.as_str()),
                                )?;
                                crate::gateway_client::clear_cached_offline_drop(
                                    Some(&cache_dir),
                                    &target,
                                    &ev_id,
                                );
                                return Ok(Some(Ok(crate::outbox::SendOutcome {
                                    receipt: None,
                                    gateway_owner_receipt: Some(signed.clone()),
                                    index_state: None,
                                })));
                            }
                            if st == "nacked" || st == "expired" {
                                crate::gateway_client::clear_cached_offline_drop(
                                    Some(&cache_dir),
                                    &target,
                                    &ev_id,
                                );
                                let reason = entry
                                    .get("nack_reason")
                                    .and_then(Value::as_str)
                                    .filter(|s| !s.is_empty())
                                    .unwrap_or(st);
                                return Ok(Some(Err(format!(
                                    "HTTP 409: offline drop rejected by desktop ({reason}); please retry with a fresh capture"
                                ))));
                            }
                        }
                        Ok(None)
                    }
                };
                // Poll receipts FIRST when a cached offline drop exists (handles acked/nacked
                // drops that would otherwise hit 409 DROP_NACKED / 400 DROP_PART_FAILED), then
                // clear locally expired envelopes so they can retry cleanly online!
                if let Some((expires_at, _)) = crate::gateway_client::cached_offline_drop_info(
                    Some(&cache_dir),
                    &target,
                    &req.event_id,
                ) {
                    if let Some(term) = poll_terminal(&access_token).await? {
                        return term;
                    }
                    let now_s = std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
                        .unwrap_or(0);
                    if expires_at <= now_s {
                        crate::gateway_client::clear_cached_offline_drop(
                            Some(&cache_dir),
                            &target,
                            &req.event_id,
                        );
                    }
                }
                let mut send_res = crate::gateway_client::send_capture_with_offline_fallback(
                    &client,
                    &access_token,
                    &target,
                    &signing_key,
                    &req,
                    Some(&cache_dir),
                )
                .await;
                if let Err(ref e) = send_res
                    && e.contains("HTTP 401")
                    && let Ok(refreshed) =
                        crate::gateway_client::ensure_fresh_access_token_with_mirror_opts(
                            &client,
                            &oauth_path,
                            Some(&tok_path),
                            true,
                            Some(&access_token),
                        )
                        .await
                {
                    access_token = refreshed;
                    send_res = crate::gateway_client::send_capture_with_offline_fallback(
                        &client,
                        &access_token,
                        &target,
                        &signing_key,
                        &req,
                        Some(&cache_dir),
                    )
                    .await;
                }
                let outcome = match send_res {
                    Ok(o) => o,
                    Err(e) => {
                        if let Some(term) = poll_terminal(&access_token).await? {
                            return term;
                        }
                        if e.contains("DROP_NACKED") || e.contains("INVALID_ENVELOPE") {
                            crate::gateway_client::clear_cached_offline_drop(
                                Some(&cache_dir),
                                &target,
                                &req.event_id,
                            );
                        }
                        return Err(e);
                    }
                };
                match outcome {
                    crate::gateway_client::GatewayCaptureOutcome::Online { body, .. } => {
                        let gw_rcpt = body
                            .get("receipt")
                            .filter(|v| v.get("sig").is_some())
                            .cloned();
                        let v1_rcpt = if gw_rcpt.is_none() {
                            Self::extract_receipt(&body)
                        } else {
                            None
                        };
                        Ok(crate::outbox::SendOutcome {
                            receipt: v1_rcpt,
                            gateway_owner_receipt: gw_rcpt,
                            index_state: None,
                        })
                    }
                    crate::gateway_client::GatewayCaptureOutcome::OfflineDrop(res) => {
                        if let Some(term) = poll_terminal(&access_token).await? {
                            return term;
                        }
                        Err(format!(
                            "on_its_way: queued encrypted offline drop {} (awaiting desktop receipt)",
                            res.drop_id
                        ))
                    }
                }
            };
            run_gateway_async_blocking(run_fut)?
        })();
        Some(res)
    }
}

fn run_gateway_async_blocking<F, T>(fut: F) -> Result<T, String>
where
    F: std::future::Future<Output = T> + Send + 'static,
    T: Send + 'static,
{
    if let Ok(handle) = tokio::runtime::Handle::try_current() {
        if handle.runtime_flavor() == tokio::runtime::RuntimeFlavor::MultiThread {
            return Ok(tokio::task::block_in_place(|| handle.block_on(fut)));
        }
        return std::thread::spawn(move || {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .map_err(|e| format!("build tokio runtime: {e}"))?;
            Ok(rt.block_on(fut))
        })
        .join()
        .map_err(|_| "gateway async helper thread panicked".to_owned())?;
    }
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .map_err(|e| format!("build tokio runtime: {e}"))?;
    Ok(rt.block_on(fut))
}

fn bounded_markdown_filename(title: &str) -> String {
    let safe = crate::http_client::sanitize_filename(title);
    if safe.is_empty() || safe == "upload.bin" {
        return "note.md".to_owned();
    }
    let stem = safe.strip_suffix(".md").unwrap_or(&safe);
    let max_stem = 256 - 3;
    let mut end = stem.len().min(max_stem);
    while end > 0 && !stem.is_char_boundary(end) {
        end -= 1;
    }
    let truncated = stem[..end].trim_end_matches([' ', '.']);
    if truncated.is_empty() {
        "note.md".to_owned()
    } else {
        format!("{truncated}.md")
    }
}

impl crate::outbox::ReceiptCaptureSender for HttpCaptureSender {
    fn send_text(
        &self,
        item: &crate::outbox::OutboxItem,
    ) -> Result<crate::outbox::SendOutcome, String> {
        let body_bytes = item.body.as_deref().unwrap_or("").as_bytes().to_vec();
        let filename = item.filename.clone().unwrap_or_else(|| {
            item.title
                .as_deref()
                .map(bounded_markdown_filename)
                .unwrap_or_else(|| "note.md".to_owned())
        });
        let mime = item
            .mime
            .clone()
            .unwrap_or_else(|| "text/markdown".to_owned());
        if let Some(gw_res) = self.try_gateway_send(item, body_bytes, filename, mime) {
            return gw_res;
        }
        if let Some(name) = self.resolve_remote_profile_name(item) {
            let _ =
                ensure_fresh_remote_token(&self.data_dir, &name, item.workspace.as_deref(), false);
        }
        let val = match self.send_text_http(item) {
            Ok(v) => v,
            Err(err) if err.status == Some(401) => {
                if let Some(name) = self.resolve_remote_profile_name(item)
                    && ensure_fresh_remote_token(
                        &self.data_dir,
                        &name,
                        item.workspace.as_deref(),
                        true,
                    )
                    .ok()
                    .flatten()
                    .is_some()
                {
                    self.send_text_http(item).map_err(|e| e.message)?
                } else {
                    return Err(err.message);
                }
            }
            Err(err) => return Err(err.message),
        };
        Ok(crate::outbox::SendOutcome {
            receipt: Self::extract_receipt(&val),
            gateway_owner_receipt: None,
            index_state: None,
        })
    }

    fn send_blob(
        &self,
        item: &crate::outbox::OutboxItem,
        blob_path: &Path,
    ) -> Result<crate::outbox::SendOutcome, String> {
        if let Some(name) = self.resolve_remote_profile_name(item)
            && self.data_dir.join(format!("oauth-{name}.json")).exists()
        {
            let bytes = std::fs::read(blob_path)
                .map_err(|e| format!("failed to read blob for gateway send: {e}"))?;
            let filename = item
                .filename
                .clone()
                .unwrap_or_else(|| "upload.bin".to_owned());
            let mime = item
                .mime
                .clone()
                .unwrap_or_else(|| "application/octet-stream".to_owned());
            if let Some(gw_res) = self.try_gateway_send(item, bytes, filename, mime) {
                return gw_res;
            }
        }
        if let Some(name) = self.resolve_remote_profile_name(item) {
            let _ =
                ensure_fresh_remote_token(&self.data_dir, &name, item.workspace.as_deref(), false);
        }
        let val = match self.send_blob_http(item, blob_path) {
            Ok(v) => v,
            Err(err) if err.status == Some(401) => {
                if let Some(name) = self.resolve_remote_profile_name(item)
                    && ensure_fresh_remote_token(
                        &self.data_dir,
                        &name,
                        item.workspace.as_deref(),
                        true,
                    )
                    .ok()
                    .flatten()
                    .is_some()
                {
                    // Re-read from disk on retry (no second in-memory clone!).
                    self.send_blob_http(item, blob_path)
                        .map_err(|e| e.message)?
                } else {
                    return Err(err.message);
                }
            }
            Err(err) => return Err(err.message),
        };
        Ok(crate::outbox::SendOutcome {
            receipt: Self::extract_receipt(&val),
            gateway_owner_receipt: None,
            index_state: None,
        })
    }
}

/// Send a JSON-RPC 2.0 MCP call strictly to the local loopback daemon using
/// the `server.lock` URL and local `0600` bearer token read inside Rust.
/// Never returns or leaks the raw bearer token in errors or output.
pub fn call_local_mcp(
    data_dir: &Path,
    token_path_override: Option<&Path>,
    workspace: Option<&str>,
    method: &str,
    params: Option<Value>,
) -> Result<Value, McpCallError> {
    let trimmed_method = method.trim();
    if trimmed_method.is_empty() || trimmed_method.chars().any(char::is_control) {
        return Err("invalid MCP method".to_owned().into());
    }

    let path = match workspace {
        Some(ws) => {
            validate_workspace_name(ws)?;
            format!("/w/{ws}/mcp")
        }
        None => "/mcp".to_owned(),
    };

    let base_url = read_server_lock_url(data_dir)?;
    let (host, port) = parse_loopback_http_host_port(&base_url)
        .ok_or_else(|| format!("refusing non-loopback or non-HTTP daemon URL: {base_url}"))?;

    let token_path = token_path_override
        .map(Path::to_path_buf)
        .unwrap_or_else(|| data_dir.join("token"));
    let raw_token = std::fs::read_to_string(&token_path)
        .map_err(|_| "local daemon bearer token is missing or unreadable".to_owned())?;
    let token = raw_token.trim();
    if token.is_empty() {
        return Err("local daemon bearer token is empty".to_owned().into());
    }

    let rpc_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": trimmed_method,
        "params": params.unwrap_or_else(|| serde_json::json!({})),
    });
    let req_body = serde_json::to_string(&rpc_req)
        .map_err(|e| format!("failed to serialize MCP request: {e}"))?;

    send_loopback_mcp_post(&host, port, &path, Some(token), &req_body)
}

pub(crate) fn normalize_remote_base_and_suffix(
    validated_base: &str,
    effective_ws: Option<&str>,
) -> Result<(String, String), String> {
    let trimmed = validated_base.trim_end_matches('/');
    let stripped = trimmed.strip_suffix("/mcp").unwrap_or(trimmed);
    let mcp_suffix = match effective_ws {
        Some(ws) => {
            validate_workspace_name(ws)?;
            format!("/w/{ws}/mcp")
        }
        None => "/mcp".to_owned(),
    };
    Ok((stripped.to_owned(), mcp_suffix))
}

/// Send a JSON-RPC 2.0 MCP call to a validated remote Team / Org gateway.
/// Reads the optional bearer token strictly inside Rust from `profile.token_file`
/// and redacts it from all error strings.
pub fn call_remote_mcp(
    profile: &RemoteGatewayProfile,
    workspace_override: Option<&str>,
    method: &str,
    params: Option<Value>,
) -> Result<Value, McpCallError> {
    let trimmed_method = method.trim();
    if trimmed_method.is_empty() || trimmed_method.chars().any(char::is_control) {
        return Err("invalid MCP method".to_owned().into());
    }

    let validated_base = validate_remote_gateway_url(&profile.url)?;
    let effective_ws = workspace_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            profile
                .workspace
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        });
    let (base_url, mcp_suffix) = normalize_remote_base_and_suffix(&validated_base, effective_ws)?;

    let token_owned = if let Some(tf) = profile
        .token_file
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let raw = std::fs::read_to_string(tf)
            .map_err(|_| "remote gateway bearer token file is missing or unreadable".to_owned())?;
        let trimmed = raw.trim().to_owned();
        if trimmed.is_empty() {
            return Err("remote gateway bearer token file is empty"
                .to_owned()
                .into());
        }
        Some(trimmed)
    } else {
        None
    };

    let rpc_req = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "method": trimmed_method,
        "params": params.unwrap_or_else(|| serde_json::json!({})),
    });

    if let Some(rest) = base_url.strip_prefix("http://") {
        let (authority, path_prefix) = split_url_authority_and_path(rest);
        let (host, port) = parse_loopback_http_host_port(&format!("http://{authority}"))
            .ok_or_else(|| {
                "refusing plain http:// remote gateway on non-loopback host".to_owned()
            })?;
        let req_body = serde_json::to_string(&rpc_req)
            .map_err(|e| format!("failed to serialize MCP request: {e}"))?;
        let full_path = format!("{}{mcp_suffix}", path_prefix.trim_end_matches('/'));
        send_loopback_mcp_post(&host, port, &full_path, token_owned.as_deref(), &req_body)
    } else {
        let _ = &mcp_suffix;
        let ca_bundle = profile
            .token_file
            .as_deref()
            .map(Path::new)
            .and_then(Path::parent)
            .and_then(|dir| {
                crate::gateway_client::resolve_profile_ca_bundle_path(dir, &profile.name)
            });
        send_http_mcp_post_with_ca(
            &base_url,
            effective_ws,
            token_owned.as_deref(),
            ca_bundle.as_deref(),
            &rpc_req,
        )
    }
}

/// Route an MCP call to either the Local Solo daemon or a Remote Team / Org gateway.
pub fn call_mcp_for_target(
    data_dir: &Path,
    local_token_override: Option<&Path>,
    target: &GatewayTarget,
    workspace: Option<&str>,
    method: &str,
    params: Option<Value>,
) -> Result<Value, McpCallError> {
    match target {
        GatewayTarget::Local => {
            call_local_mcp(data_dir, local_token_override, workspace, method, params)
        }
        GatewayTarget::Remote(profile) => {
            let target_key = format!("remote:{}", profile.name);
            let wipe_cache = || {
                if let Ok(cache) =
                    crate::read_cache::EncryptedReadCache::open(data_dir.to_path_buf())
                {
                    let _ = cache.invalidate_on_revocation(&target_key);
                }
            };
            if let Err(RefreshError::Rejected(code, msg)) =
                ensure_fresh_remote_token_typed(data_dir, &profile.name, workspace, None, false)
            {
                wipe_cache();
                return Err(McpCallError {
                    message: msg,
                    code: Some("auth_rejected".to_owned()),
                    status: Some(code),
                });
            }
            match call_remote_mcp(profile, workspace, method, params.clone()) {
                Ok(v) => Ok(v),
                Err(err) if err.status == Some(403) => {
                    wipe_cache();
                    Err(err)
                }
                Err(err) if err.status == Some(401) => {
                    match ensure_fresh_remote_token_typed(
                        data_dir,
                        &profile.name,
                        workspace,
                        None,
                        true,
                    ) {
                        Ok(Some(_)) => {
                            let retry = call_remote_mcp(profile, workspace, method, params);
                            if let Err(ref e) = retry
                                && matches!(e.status, Some(401 | 403))
                            {
                                wipe_cache();
                            }
                            retry
                        }
                        Err(RefreshError::Transport(_)) => Err(McpCallError {
                            message: err.message,
                            code: Some("refresh_transport".to_owned()),
                            status: err.status,
                        }),
                        _ => {
                            wipe_cache();
                            Err(err)
                        }
                    }
                }
                Err(err) => Err(err),
            }
        }
    }
}

fn fnv1a_64_update(mut hash: u64, bytes: &[u8]) -> u64 {
    for &b in bytes {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(0x0000_0100_0000_01B3);
    }
    hash
}

/// Compute a lightweight deterministic digest over optional `list_events` and `list_drafts`
/// payloads. Returns `None` when neither payload is available.
#[must_use]
pub fn compute_live_digest(
    events_result: Option<&Value>,
    drafts_result: Option<&Value>,
) -> Option<String> {
    compute_live_digest_with_inbox(events_result, drafts_result, None)
}

/// Compute a stable FNV-1a digest over `list_events`, `list_drafts`, and `list_inbox` responses.
pub fn compute_live_digest_with_inbox(
    events_result: Option<&Value>,
    drafts_result: Option<&Value>,
    inbox_result: Option<&Value>,
) -> Option<String> {
    if events_result.is_none() && drafts_result.is_none() && inbox_result.is_none() {
        return None;
    }
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    if let Some(ev) = events_result {
        hash = fnv1a_64_update(hash, b"E:");
        if let Ok(bytes) = serde_json::to_vec(ev) {
            hash = fnv1a_64_update(hash, &bytes);
        }
    }
    if let Some(dr) = drafts_result {
        hash = fnv1a_64_update(hash, b"|D:");
        if let Ok(bytes) = serde_json::to_vec(dr) {
            hash = fnv1a_64_update(hash, &bytes);
        }
    }
    if let Some(ib) = inbox_result {
        hash = fnv1a_64_update(hash, b"|I:");
        if let Ok(bytes) = serde_json::to_vec(ib) {
            hash = fnv1a_64_update(hash, &bytes);
        }
    }
    Some(format!("{hash:016x}"))
}

/// Poll lightweight `list_events` + `list_drafts` + `list_inbox` digest strictly in Rust for live UI updates.
#[must_use]
pub fn poll_live_digest_for_target(
    data_dir: &Path,
    local_token_override: Option<&Path>,
    target: &GatewayTarget,
    workspace: Option<&str>,
) -> Option<String> {
    let events = call_mcp_for_target(
        data_dir,
        local_token_override,
        target,
        workspace,
        "tools/call",
        Some(serde_json::json!({
            "name": "list_events",
            "arguments": {
                "label_skill": "escurel:run",
                "newest_first": true,
                "limit": 10
            }
        })),
    )
    .ok();
    let drafts = call_mcp_for_target(
        data_dir,
        local_token_override,
        target,
        workspace,
        "tools/call",
        Some(serde_json::json!({ "name": "list_drafts", "arguments": {} })),
    )
    .ok();
    let inbox = call_mcp_for_target(
        data_dir,
        local_token_override,
        target,
        workspace,
        "tools/call",
        Some(serde_json::json!({
            "name": "list_inbox",
            "arguments": { "limit": 10 }
        })),
    )
    .ok();
    compute_live_digest_with_inbox(events.as_ref(), drafts.as_ref(), inbox.as_ref())
}

fn connect_first_loopback(
    addrs: impl IntoIterator<Item = SocketAddr>,
    timeout: Duration,
) -> Option<TcpStream> {
    for addr in addrs {
        if !addr.ip().is_loopback() {
            continue;
        }
        if let Ok(stream) = TcpStream::connect_timeout(&addr, timeout) {
            return Some(stream);
        }
    }
    None
}

fn loopback_http_get(host: &str, port: u16, path: &str, bearer: Option<&str>) -> Option<String> {
    let timeout = Duration::from_millis(800);
    let addrs = (host, port).to_socket_addrs().ok()?;
    let mut stream = connect_first_loopback(addrs, timeout)?;
    stream.set_read_timeout(Some(timeout)).ok()?;
    stream.set_write_timeout(Some(timeout)).ok()?;
    let auth = match bearer.map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => format!("Authorization: Bearer {t}\r\n"),
        None => String::new(),
    };
    let req =
        format!("GET {path} HTTP/1.0\r\nHost: {host}:{port}\r\n{auth}Connection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).ok()?;
    let mut buf = Vec::new();
    stream.take(256 * 1024).read_to_end(&mut buf).ok()?;
    let text = String::from_utf8(buf).ok()?;
    let (_, body) = text.split_once("\r\n\r\n")?;
    Some(body.to_owned())
}

fn read_desktop_local_bearer() -> Option<String> {
    let token_path = std::env::var_os("ESCUREL_LOCAL_TOKEN_FILE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            default_data_dir_for(TargetOs::current(), &ProcessEnv).map(|d| d.join("token"))
        })?;
    let raw = std::fs::read_to_string(token_path).ok()?;
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// Best-effort loopback-only fetch of `/w/<name>/readyz` to populate conflict counts.
pub fn enrich_status_with_readyz(status: &mut DaemonStatus) {
    if !status.running {
        return;
    }
    let Some(base_url) = status.listen_url.as_deref() else {
        return;
    };
    let Some((host, port)) = parse_loopback_http_host_port(base_url) else {
        return;
    };
    let bearer = read_desktop_local_bearer();
    let mut total_conflicts = 0usize;
    let mut saw_any = false;
    for ws in &mut status.workspaces {
        let path = format!("/w/{}/readyz", ws.name);
        if let Some(body) = loopback_http_get(&host, port, &path, bearer.as_deref())
            && let Ok(rz) = parse_readyz_json(&body)
        {
            saw_any = true;
            ws.sync_conflict_count = ws.sync_conflict_count.max(rz.sync_conflict_count);
            for p in &rz.sync_conflict_paths {
                push_unique_string(&mut ws.sync_conflict_paths, p);
            }
            if ws.retrieval_mode.is_none() {
                ws.retrieval_mode = rz.retrieval_mode;
            }
            if let Some(sh) = rz.sync_health {
                ws.sync_health = Some(sh);
            }
        }
        total_conflicts += ws.sync_conflict_count;
    }
    if saw_any {
        status.sync_conflict_count = status.sync_conflict_count.max(total_conflicts);
        for ws in &status.workspaces {
            for p in &ws.sync_conflict_paths {
                push_unique_string(&mut status.sync_conflict_paths, p);
            }
        }
        if status.retrieval_mode.is_none() {
            status.retrieval_mode = status.active_workspace.as_deref().and_then(|name| {
                status
                    .workspaces
                    .iter()
                    .find(|w| w.name == name)
                    .and_then(|w| w.retrieval_mode.clone())
            });
        }
    }
}

fn strip_version_prefix(v: &str) -> &str {
    let trimmed = v.trim();
    let without_v = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    without_v.split('+').next().unwrap_or(without_v)
}

fn compare_prerelease(a: Option<&str>, b: Option<&str>) -> Ordering {
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(pa), Some(pb)) => {
            let mut ia = pa.split('.');
            let mut ib = pb.split('.');
            loop {
                match (ia.next(), ib.next()) {
                    (None, None) => return Ordering::Equal,
                    (None, Some(_)) => return Ordering::Less,
                    (Some(_), None) => return Ordering::Greater,
                    (Some(sa), Some(sb)) => {
                        let ord = match (sa.parse::<u64>(), sb.parse::<u64>()) {
                            (Ok(na), Ok(nb)) => na.cmp(&nb),
                            (Ok(_), Err(_)) => Ordering::Less,
                            (Err(_), Ok(_)) => Ordering::Greater,
                            (Err(_), Err(_)) => sa.cmp(sb),
                        };
                        if ord != Ordering::Equal {
                            return ord;
                        }
                    }
                }
            }
        }
    }
}

/// Compare two CalVer or SemVer version strings (e.g. `2026.12.19`, `v2026.12.20`, `1.0.0`).
#[must_use]
pub fn compare_versions(current: &str, latest: &str) -> Ordering {
    let cur = strip_version_prefix(current);
    let lat = strip_version_prefix(latest);
    let (cur_core, cur_pre) = cur
        .split_once('-')
        .map_or((cur, None), |(c, p)| (c, Some(p)));
    let (lat_core, lat_pre) = lat
        .split_once('-')
        .map_or((lat, None), |(c, p)| (c, Some(p)));

    let cur_parts: Vec<u64> = cur_core
        .split('.')
        .filter_map(|p| p.parse::<u64>().ok())
        .collect();
    let lat_parts: Vec<u64> = lat_core
        .split('.')
        .filter_map(|p| p.parse::<u64>().ok())
        .collect();

    if !cur_parts.is_empty() && !lat_parts.is_empty() {
        let max_len = cur_parts.len().max(lat_parts.len());
        for i in 0..max_len {
            let a = cur_parts.get(i).copied().unwrap_or(0);
            let b = lat_parts.get(i).copied().unwrap_or(0);
            match a.cmp(&b) {
                Ordering::Equal => continue,
                ord => return ord,
            }
        }
        return compare_prerelease(cur_pre, lat_pre);
    }

    cur.cmp(lat)
}

fn fetch_url_body(url: &str) -> Result<String, String> {
    if let Some(rest) = url.strip_prefix("http://") {
        let (authority, path_tail) = match rest.split_once('/') {
            Some((a, p)) => (a, format!("/{p}")),
            None => (rest, "/".to_owned()),
        };
        let (host, port) = parse_loopback_http_host_port(&format!("http://{authority}"))
            .ok_or_else(|| "refusing insecure non-loopback http:// update URL".to_owned())?;
        let timeout = Duration::from_millis(1500);
        let addrs = (host.as_str(), port)
            .to_socket_addrs()
            .map_err(|e| format!("failed to resolve update server: {e}"))?;
        let mut stream = connect_first_loopback(addrs, timeout)
            .ok_or_else(|| "could not reach update server".to_owned())?;
        stream
            .set_read_timeout(Some(timeout))
            .map_err(|e| format!("timeout setup failed: {e}"))?;
        stream
            .set_write_timeout(Some(timeout))
            .map_err(|e| format!("timeout setup failed: {e}"))?;
        let req = format!(
            "GET {path_tail} HTTP/1.1\r\nHost: {host}:{port}\r\nAccept: application/vnd.github+json\r\nUser-Agent: escurel-desktop/{CURRENT_VERSION}\r\nConnection: close\r\n\r\n"
        );
        stream
            .write_all(req.as_bytes())
            .map_err(|e| format!("failed to send update request: {e}"))?;
        let mut buf = Vec::new();
        stream
            .take(512 * 1024)
            .read_to_end(&mut buf)
            .map_err(|e| format!("failed to read update response: {e}"))?;
        let text =
            String::from_utf8(buf).map_err(|e| format!("invalid UTF-8 from update server: {e}"))?;
        let (head, body) = text
            .split_once("\r\n\r\n")
            .ok_or_else(|| "malformed HTTP response from update server".to_owned())?;
        let status_line = head.lines().next().unwrap_or("");
        if !status_line.contains(" 200") {
            return Err(format!("update server returned: {status_line}"));
        }
        return Ok(body.to_owned());
    }

    if url.starts_with("https://") {
        let mut curl_cmd = Command::new("curl");
        curl_cmd.args([
            "-fsSL",
            "--proto",
            "=https",
            "--max-time",
            "5",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            &format!("User-Agent: escurel-desktop/{CURRENT_VERSION}"),
            url,
        ]);
        configure_no_window(&mut curl_cmd);
        let output = curl_cmd
            .output()
            .map_err(|e| format!("update check unavailable (curl error: {e})"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let detail = stderr.trim();
            return Err(if detail.is_empty() {
                "offline or release server unreachable".to_owned()
            } else {
                format!("update check failed: {detail}")
            });
        }
        return String::from_utf8(output.stdout)
            .map_err(|e| format!("invalid UTF-8 from release API: {e}"));
    }

    Err("unsupported update URL scheme (expected https:// or loopback http://)".to_owned())
}

/// Check the latest Escurel release version against an explicit current version.
#[must_use]
pub fn check_latest_release_version_with_current(
    current: &str,
    base_url: Option<&str>,
) -> UpdateCheckResult {
    let url = base_url
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| non_empty_env(&ProcessEnv, "ESCUREL_UPDATE_API_URL"))
        .unwrap_or_else(|| DEFAULT_UPDATE_API_URL.to_owned());

    let body = match fetch_url_body(&url) {
        Ok(b) => b,
        Err(error) => {
            return UpdateCheckResult {
                current_version: current.to_owned(),
                latest_version: None,
                update_available: false,
                release_url: None,
                error: Some(error),
            };
        }
    };

    let val: Value = match serde_json::from_str(&body) {
        Ok(v) => v,
        Err(e) => {
            return UpdateCheckResult {
                current_version: current.to_owned(),
                latest_version: None,
                update_available: false,
                release_url: None,
                error: Some(format!("invalid release metadata JSON: {e}")),
            };
        }
    };

    let latest = val
        .get("tag_name")
        .or_else(|| val.get("name"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let release_url = val
        .get("html_url")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let update_available = latest
        .as_deref()
        .is_some_and(|lat| compare_versions(current, lat) == Ordering::Less);

    UpdateCheckResult {
        current_version: current.to_owned(),
        latest_version: latest,
        update_available,
        release_url,
        error: None,
    }
}

/// Check the latest Escurel release version for the current binary (`ESCUREL_UPDATE_API_URL` override supported).
#[must_use]
pub fn check_latest_release_version(base_url: Option<&str>) -> UpdateCheckResult {
    check_latest_release_version_with_current(CURRENT_VERSION, base_url)
}

/// Maximum number of bytes read from the tail of a runtime log file (64 KiB).
pub const MAX_LOG_TAIL_BYTES: u64 = 64 * 1024;
/// Default maximum number of lines returned by [`read_plain_log_tail`].
pub const DEFAULT_LOG_TAIL_LINES: usize = 300;
/// Hard upper cap on lines returned by [`read_plain_log_tail`].
pub const MAX_LOG_TAIL_LINES: usize = 2000;

/// Metadata for a database, config, log, or workspace folder shown in Runtime Details.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatabaseFileInfo {
    pub workspace: Option<String>,
    pub label: String,
    pub path: String,
    pub exists: bool,
    pub bytes: u64,
    pub kind: String,
}

/// Process runtime metadata for `escurel-server` or `escurel-runner`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessRuntimeInfo {
    pub name: String,
    pub running: bool,
    pub stale_lock: bool,
    pub pid: Option<u32>,
    pub url: Option<String>,
    pub binary_path: Option<String>,
    pub lock_path: Option<String>,
    pub log_path: Option<String>,
    pub embedding_provider: Option<String>,
    pub default_harness: Option<String>,
    #[serde(default)]
    pub allowed_harnesses: Vec<String>,
    pub workspace: Option<String>,
    pub started_at: Option<String>,
}

/// Active MCP HTTP endpoint descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpEndpointInfo {
    pub label: String,
    pub url: String,
    pub profile: Option<String>,
}

/// Structured runtime inspector payload for processes, storage, MCP endpoints,
/// and live MCP tool/resource metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeDetails {
    pub workspace: Option<String>,
    pub data_dir: String,
    pub processes: Vec<ProcessRuntimeInfo>,
    pub databases: Vec<DatabaseFileInfo>,
    pub mcp_endpoints: Vec<McpEndpointInfo>,
    #[serde(default)]
    pub mcp_tools: Vec<Value>,
    #[serde(default)]
    pub mcp_resources: Vec<Value>,
    #[serde(default)]
    pub mcp_error: Option<String>,
}

/// Plain-text, ANSI-stripped, secret-redacted tail of an allow-listed runtime log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogTailResponse {
    pub kind: String,
    pub path: String,
    pub exists: bool,
    pub bytes: u64,
    pub total_lines_returned: usize,
    pub truncated: bool,
    pub content: String,
}

fn read_lock_json(path: &Path) -> Option<Value> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

fn lock_str_field(lock: Option<&Value>, key: &str) -> Option<String> {
    lock?
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn lock_u32_field(lock: Option<&Value>, key: &str) -> Option<u32> {
    lock?
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
}

fn lock_string_vec(lock: Option<&Value>, key: &str) -> Vec<String> {
    lock.and_then(|v| v.get(key))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn file_info_entry(
    workspace: Option<&str>,
    label: &str,
    path: &Path,
    kind: &str,
) -> DatabaseFileInfo {
    let meta = std::fs::metadata(path).ok();
    let exists = meta.as_ref().is_some_and(|m| m.is_file());
    let bytes = if exists {
        meta.map_or(0, |m| m.len())
    } else {
        0
    };
    DatabaseFileInfo {
        workspace: workspace.map(str::to_owned),
        label: label.to_owned(),
        path: path.to_string_lossy().into_owned(),
        exists,
        bytes,
        kind: kind.to_owned(),
    }
}

fn dir_size_capped(root: &Path, max_files: usize) -> u64 {
    let mut total = 0u64;
    let mut seen = 0usize;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                stack.push(entry.path());
            } else if ft.is_file() {
                seen += 1;
                if let Ok(meta) = entry.metadata() {
                    total = total.saturating_add(meta.len());
                }
                if seen >= max_files {
                    return total;
                }
            }
        }
    }
    total
}

/// Collect structured runtime details for processes, database files, logs, and MCP endpoints.
#[must_use]
pub fn collect_runtime_details(
    data_dir: &Path,
    status: Option<&DaemonStatus>,
    workspace_override: Option<&str>,
    server_bin: Option<&Path>,
    runner_bin: Option<&Path>,
) -> RuntimeDetails {
    let server_lock_path = data_dir.join("server.lock");
    let server_log_path = data_dir.join("server.log");
    let runner_lock_path = data_dir.join("runner.lock");
    let default_runner_log_path = data_dir.join("runner.log");

    let server_lock = read_lock_json(&server_lock_path);
    let runner_lock = read_lock_json(&runner_lock_path);

    let mut workspace_names: Vec<String> = Vec::new();
    if let Some(st) = status {
        for ws in &st.workspaces {
            push_unique_string(&mut workspace_names, &ws.name);
        }
    }
    for ws_name in lock_string_vec(server_lock.as_ref(), "workspaces") {
        push_unique_string(&mut workspace_names, &ws_name);
    }
    let workspaces_root = data_dir.join("workspaces");
    if let Ok(entries) = std::fs::read_dir(&workspaces_root) {
        let mut disk_names: Vec<String> = entries
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|ft| ft.is_dir()))
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|name| validate_workspace_name(name).is_ok())
            .collect();
        disk_names.sort();
        for name in disk_names {
            push_unique_string(&mut workspace_names, &name);
        }
    }

    let active_workspace = workspace_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            status
                .and_then(|st| st.active_workspace.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        })
        .or_else(|| workspace_names.first().cloned());

    if let Some(ref ws) = active_workspace {
        push_unique_string(&mut workspace_names, ws);
    }

    let server_url = status
        .and_then(|st| st.listen_url.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| lock_str_field(server_lock.as_ref(), "url"));
    let server_pid = status
        .and_then(|st| st.pid)
        .or_else(|| lock_u32_field(server_lock.as_ref(), "pid"));
    let server_running = status.map_or_else(
        || {
            server_lock.is_some()
                && lock_str_field(server_lock.as_ref(), "state").as_deref() != Some("stopped")
        },
        |st| st.running,
    );
    let server_stale = status.is_some_and(|st| st.stale_lock);

    let server_proc = ProcessRuntimeInfo {
        name: "escurel-server".to_owned(),
        running: server_running,
        stale_lock: server_stale,
        pid: server_pid,
        url: server_url.clone(),
        binary_path: server_bin.map(|p| p.to_string_lossy().into_owned()),
        lock_path: Some(server_lock_path.to_string_lossy().into_owned()),
        log_path: Some(server_log_path.to_string_lossy().into_owned()),
        embedding_provider: status
            .and_then(|st| st.embedding_provider.clone())
            .or_else(|| {
                status.and_then(|st| {
                    st.retrieval_mode.as_deref().map(|m| {
                        if m == "hybrid" {
                            "hybrid".to_owned()
                        } else {
                            "zero".to_owned()
                        }
                    })
                })
            }),
        default_harness: None,
        allowed_harnesses: Vec::new(),
        workspace: active_workspace.clone(),
        started_at: lock_str_field(server_lock.as_ref(), "started_at"),
    };

    let runner_st = status.and_then(|st| st.runner.as_ref());
    let runner_running = runner_st.map_or_else(
        || {
            runner_lock.is_some()
                && lock_str_field(runner_lock.as_ref(), "state").as_deref() != Some("stopped")
        },
        |r| r.running,
    );
    let runner_stale = runner_st.is_some_and(|r| r.stale_lock);
    let runner_log_path = runner_st
        .and_then(|r| r.log_file.clone())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| default_runner_log_path.to_string_lossy().into_owned());
    let runner_allowed = runner_st
        .filter(|r| !r.allowed_harnesses.is_empty())
        .map(|r| r.allowed_harnesses.clone())
        .unwrap_or_else(|| lock_string_vec(runner_lock.as_ref(), "allowed_harnesses"));

    let runner_proc = ProcessRuntimeInfo {
        name: "escurel-runner".to_owned(),
        running: runner_running,
        stale_lock: runner_stale,
        pid: runner_st
            .and_then(|r| r.pid)
            .or_else(|| lock_u32_field(runner_lock.as_ref(), "pid")),
        url: runner_st
            .and_then(|r| r.url.clone())
            .or_else(|| lock_str_field(runner_lock.as_ref(), "url")),
        binary_path: runner_bin.map(|p| p.to_string_lossy().into_owned()),
        lock_path: Some(runner_lock_path.to_string_lossy().into_owned()),
        log_path: Some(runner_log_path),
        embedding_provider: None,
        default_harness: runner_st
            .and_then(|r| r.default_harness.clone())
            .or_else(|| lock_str_field(runner_lock.as_ref(), "default_harness")),
        allowed_harnesses: runner_allowed,
        workspace: runner_st
            .and_then(|r| r.workspace.clone())
            .or_else(|| lock_str_field(runner_lock.as_ref(), "workspace"))
            .or_else(|| active_workspace.clone()),
        started_at: runner_st
            .and_then(|r| r.started_at.clone())
            .or_else(|| lock_str_field(runner_lock.as_ref(), "started_at")),
    };

    let mut databases = Vec::new();
    let config_path = status
        .and_then(|st| st.config_path.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| data_dir.join("config.toml"));
    databases.push(file_info_entry(None, "config.toml", &config_path, "config"));

    for ws_name in &workspace_names {
        if validate_workspace_name(ws_name).is_err() {
            continue;
        }
        let ws_dir = workspaces_root.join(ws_name);
        let duckdb = ws_dir.join("escurel.duckdb");
        let duckdb_wal = ws_dir.join("escurel.duckdb.wal");
        let ledger = ws_dir.join("runner-ledger.sqlite");

        databases.push(file_info_entry(
            Some(ws_name),
            "escurel.duckdb",
            &duckdb,
            "duckdb",
        ));
        if duckdb_wal.is_file() {
            databases.push(file_info_entry(
                Some(ws_name),
                "escurel.duckdb.wal",
                &duckdb_wal,
                "duckdb_wal",
            ));
        }
        databases.push(file_info_entry(
            Some(ws_name),
            "runner-ledger.sqlite",
            &ledger,
            "sqlite",
        ));

        if let Some(ws_meta) =
            status.and_then(|st| st.workspaces.iter().find(|w| w.name == *ws_name))
            && let Some(sync_raw) = ws_meta
                .sync_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        {
            let sync_path = Path::new(sync_raw);
            let exists = sync_path.is_dir();
            let bytes = if exists {
                dir_size_capped(sync_path, 5000)
            } else {
                0
            };
            databases.push(DatabaseFileInfo {
                workspace: Some(ws_name.clone()),
                label: "Markdown Folder".to_owned(),
                path: sync_raw.to_owned(),
                exists,
                bytes,
                kind: "folder".to_owned(),
            });
        }
    }

    databases.push(file_info_entry(None, "server.log", &server_log_path, "log"));
    databases.push(file_info_entry(
        None,
        "runner.log",
        &default_runner_log_path,
        "log",
    ));

    let mut mcp_endpoints = Vec::new();
    if let Some(ref ws) = active_workspace
        && validate_workspace_name(ws).is_ok()
    {
        let base = server_url
            .as_deref()
            .map(|u| u.trim_end_matches('/'))
            .unwrap_or("");
        mcp_endpoints.push(McpEndpointInfo {
            label: "Workspace MCP".to_owned(),
            url: format!("{base}/w/{ws}/mcp"),
            profile: None,
        });
        mcp_endpoints.push(McpEndpointInfo {
            label: "Personal Profile MCP".to_owned(),
            url: format!("{base}/w/{ws}/mcp?profile=personal"),
            profile: Some("personal".to_owned()),
        });
    }

    RuntimeDetails {
        workspace: active_workspace,
        data_dir: data_dir.to_string_lossy().into_owned(),
        processes: vec![server_proc, runner_proc],
        databases,
        mcp_endpoints,
        mcp_tools: Vec::new(),
        mcp_resources: Vec::new(),
        mcp_error: None,
    }
}

/// Strip ANSI CSI, OSC, and simple 2-byte ESC escape sequences from log text.
#[must_use]
pub fn strip_ansi_escape_sequences(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == 0x1b && i + 1 < bytes.len() {
            match bytes[i + 1] {
                // CSI: ESC [ ... final byte 0x40..=0x7E
                b'[' => {
                    i += 2;
                    while i < bytes.len() {
                        let b = bytes[i];
                        i += 1;
                        if (0x40..=0x7e).contains(&b) {
                            break;
                        }
                    }
                    continue;
                }
                // OSC: ESC ] ... BEL (0x07) or ST (ESC \)
                b']' => {
                    i += 2;
                    while i < bytes.len() {
                        if bytes[i] == 0x07 {
                            i += 1;
                            break;
                        }
                        if bytes[i] == 0x1b && i + 1 < bytes.len() && bytes[i + 1] == b'\\' {
                            i += 2;
                            break;
                        }
                        i += 1;
                    }
                    continue;
                }
                // Other 2-byte escape sequence.
                0x40..=0x5a | 0x5c..=0x5f => {
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }
        let Some(ch) = input[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn is_bearer_token_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'~' | b'+' | b'/' | b'=')
}

fn is_key_token_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

fn redact_bearer_values(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < bytes.len() {
        let at_word_start = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
        if at_word_start && i + 6 <= bytes.len() && bytes[i..i + 6].eq_ignore_ascii_case(b"bearer")
        {
            let mut ws_end = i + 6;
            while ws_end < bytes.len() && (bytes[ws_end] == b' ' || bytes[ws_end] == b'\t') {
                ws_end += 1;
            }
            if ws_end > i + 6 && ws_end < bytes.len() && is_bearer_token_char(bytes[ws_end]) {
                let mut tok_end = ws_end;
                while tok_end < bytes.len() && is_bearer_token_char(bytes[tok_end]) {
                    tok_end += 1;
                }
                out.push_str(&input[i..ws_end]);
                out.push_str("[REDACTED]");
                i = tok_end;
                continue;
            }
        }
        let Some(ch) = input[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn redact_prefixed_api_keys(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < bytes.len() {
        let prev = if i == 0 { None } else { Some(bytes[i - 1]) };
        let at_alnum_boundary = prev.is_none_or(|b| !b.is_ascii_alphanumeric());
        if at_alnum_boundary && input[i..].starts_with("AIza") {
            let mut end = i + 4;
            while end < bytes.len() && is_key_token_char(bytes[end]) {
                end += 1;
            }
            if end - (i + 4) >= 10 {
                out.push_str("[REDACTED]");
                i = end;
                continue;
            }
        }
        let at_sk_boundary = prev.is_none_or(|b| !b.is_ascii_alphanumeric() && b != b'-');
        if at_sk_boundary && input[i..].starts_with("sk-") {
            let mut end = i + 3;
            while end < bytes.len() && is_key_token_char(bytes[end]) {
                end += 1;
            }
            if end - (i + 3) >= 8 {
                out.push_str("[REDACTED]");
                i = end;
                continue;
            }
        }
        let Some(ch) = input[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Redact exact known secrets plus common bearer tokens and provider API key shapes.
#[must_use]
pub fn redact_log_secrets(text: &str, extra_secrets: &[String]) -> String {
    let mut cleaned = text.to_owned();
    for secret in extra_secrets {
        let trimmed = secret.trim();
        if !trimmed.is_empty() {
            cleaned = cleaned.replace(trimmed, "[REDACTED]");
        }
    }
    let cleaned = redact_bearer_values(&cleaned);
    redact_prefixed_api_keys(&cleaned)
}

/// Read an allow-listed runtime log tail (`"server"` or `"runner"`), strip ANSI escapes,
/// cap bytes (`<= 64 KiB`) and line count (default `300`), and redact secrets.
pub fn read_plain_log_tail(
    data_dir: &Path,
    token_path_override: Option<&Path>,
    kind: &str,
    max_lines: Option<usize>,
) -> Result<LogTailResponse, String> {
    let (canonical_kind, filename) = match kind {
        "server" => ("server", "server.log"),
        "runner" => ("runner", "runner.log"),
        _ => {
            return Err(format!(
                "unsupported log kind {kind:?}: expected \"server\" or \"runner\""
            ));
        }
    };

    let log_path = data_dir.join(filename);
    let path_str = log_path.to_string_lossy().into_owned();

    let symlink_meta = match std::fs::symlink_metadata(&log_path) {
        Ok(m) => m,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Ok(LogTailResponse {
                kind: canonical_kind.to_owned(),
                path: path_str,
                exists: false,
                bytes: 0,
                total_lines_returned: 0,
                truncated: false,
                content: String::new(),
            });
        }
        Err(err) => return Err(format!("failed to inspect {filename}: {err}")),
    };
    if symlink_meta.file_type().is_symlink() {
        return Err(format!("refusing to read symlinked log file {filename}"));
    }
    if !symlink_meta.is_file() {
        return Err(format!("log path {filename} is not a regular file"));
    }

    let total_bytes = symlink_meta.len();
    let mut file = std::fs::File::open(&log_path)
        .map_err(|err| format!("failed to open {filename}: {err}"))?;
    let mut byte_truncated = false;
    if total_bytes > MAX_LOG_TAIL_BYTES {
        use std::io::Seek as _;
        byte_truncated = true;
        file.seek(std::io::SeekFrom::Start(total_bytes - MAX_LOG_TAIL_BYTES))
            .map_err(|err| format!("failed to seek {filename}: {err}"))?;
    }

    let mut raw_bytes = Vec::new();
    file.take(MAX_LOG_TAIL_BYTES)
        .read_to_end(&mut raw_bytes)
        .map_err(|err| format!("failed to read {filename}: {err}"))?;

    let mut text = String::from_utf8_lossy(&raw_bytes).into_owned();
    if byte_truncated && let Some(idx) = text.find('\n') {
        text = text[idx + 1..].to_owned();
    }

    let stripped = strip_ansi_escape_sequences(&text)
        .replace("\r\n", "\n")
        .replace('\r', "");

    let mut lines: Vec<&str> = stripped.lines().collect();
    let limit = max_lines
        .unwrap_or(DEFAULT_LOG_TAIL_LINES)
        .clamp(1, MAX_LOG_TAIL_LINES);
    let mut line_truncated = false;
    if lines.len() > limit {
        line_truncated = true;
        let start = lines.len() - limit;
        lines = lines[start..].to_vec();
    }

    let mut extra_secrets = Vec::new();
    let token_path = token_path_override
        .map(Path::to_path_buf)
        .unwrap_or_else(|| data_dir.join("token"));
    if let Ok(raw_token) = std::fs::read_to_string(token_path) {
        let trimmed = raw_token.trim();
        if !trimmed.is_empty() {
            extra_secrets.push(trimmed.to_owned());
        }
        for line in raw_token.lines() {
            let l = line.trim();
            if !l.is_empty() && l != trimmed {
                extra_secrets.push(l.to_owned());
            }
        }
    }

    let joined = lines.join("\n");
    let content = redact_log_secrets(&joined, &extra_secrets);
    let total_lines_returned = lines.len();

    Ok(LogTailResponse {
        kind: canonical_kind.to_owned(),
        path: path_str,
        exists: true,
        bytes: total_bytes,
        total_lines_returned,
        truncated: byte_truncated || line_truncated,
        content,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;
    use tempfile::TempDir;

    fn map_env(pairs: &[(&str, &str)]) -> impl EnvLookup {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        move |key: &str| map.get(key).cloned()
    }

    // --- should_skip_gui ---

    #[test]
    fn should_skip_gui_respects_no_tray_on_all_os() {
        let env = map_env(&[
            ("ESCUREL_NO_TRAY", "1"),
            ("DISPLAY", ":0"),
            ("WAYLAND_DISPLAY", "wayland-0"),
        ]);
        assert!(should_skip_gui(TargetOs::Linux, &env));
        assert!(should_skip_gui(TargetOs::MacOs, &env));
        assert!(should_skip_gui(TargetOs::Windows, &env));
    }

    #[test]
    fn should_skip_gui_on_headless_linux() {
        let empty = map_env(&[]);
        assert!(should_skip_gui(TargetOs::Linux, &empty));

        let blank = map_env(&[("DISPLAY", "   "), ("WAYLAND_DISPLAY", "")]);
        assert!(should_skip_gui(TargetOs::Linux, &blank));
    }

    #[test]
    fn should_skip_gui_allows_linux_with_x11_or_wayland() {
        let x11 = map_env(&[("DISPLAY", ":0")]);
        assert!(!should_skip_gui(TargetOs::Linux, &x11));

        let wayland = map_env(&[("WAYLAND_DISPLAY", "wayland-0")]);
        assert!(!should_skip_gui(TargetOs::Linux, &wayland));
    }

    #[test]
    fn should_skip_gui_allows_macos_and_windows_without_display_env() {
        let empty = map_env(&[]);
        assert!(!should_skip_gui(TargetOs::MacOs, &empty));
        assert!(!should_skip_gui(TargetOs::Windows, &empty));

        let disabled_zero = map_env(&[("ESCUREL_NO_TRAY", "0")]);
        assert!(!should_skip_gui(TargetOs::MacOs, &disabled_zero));
        assert!(!should_skip_gui(TargetOs::Windows, &disabled_zero));
    }

    // --- default_escurel_root_for ---

    #[test]
    fn default_escurel_root_matches_os_conventions() {
        let unix = map_env(&[("HOME", "/home/alice")]);
        assert_eq!(
            default_escurel_root_for(TargetOs::Linux, &unix),
            Some(PathBuf::from("/home/alice/Escurel"))
        );
        assert_eq!(
            default_escurel_root_for(TargetOs::MacOs, &unix),
            Some(PathBuf::from("/home/alice/Escurel"))
        );

        let win = map_env(&[("USERPROFILE", r"C:\Users\alice")]);
        assert_eq!(
            default_escurel_root_for(TargetOs::Windows, &win),
            Some(PathBuf::from(r"C:\Users\alice").join("Escurel"))
        );
    }

    // --- find_escurel_binary_for ---

    #[test]
    fn find_escurel_binary_priority_order() {
        let exe_dir = Path::new("/opt/escurel/bin");
        let env_all = map_env(&[
            ("ESCUREL_BIN", "/custom/escurel"),
            ("XDG_DATA_HOME", "/xdg/data"),
            ("HOME", "/home/alice"),
            ("PATH", "/usr/local/bin:/usr/bin"),
        ]);

        // 1. ESCUREL_BIN wins over everything else
        let found = find_escurel_binary_for(TargetOs::Linux, &env_all, Some(exe_dir), |p| {
            p == Path::new("/custom/escurel")
                || p == Path::new("/opt/escurel/bin/escurel")
                || p == Path::new("/xdg/data/escurel/bin/current/escurel")
                || p == Path::new("/usr/local/bin/escurel")
        });
        assert_eq!(found, Some(PathBuf::from("/custom/escurel")));

        // 2. Sibling binary wins when ESCUREL_BIN is absent
        let env_no_override = map_env(&[
            ("XDG_DATA_HOME", "/xdg/data"),
            ("HOME", "/home/alice"),
            ("PATH", "/usr/local/bin:/usr/bin"),
        ]);
        let found =
            find_escurel_binary_for(TargetOs::Linux, &env_no_override, Some(exe_dir), |p| {
                p == Path::new("/opt/escurel/bin/escurel")
                    || p == Path::new("/xdg/data/escurel/bin/current/escurel")
                    || p == Path::new("/usr/local/bin/escurel")
            });
        assert_eq!(found, Some(PathBuf::from("/opt/escurel/bin/escurel")));

        // 3. OS app-data cache wins over PATH on Linux (XDG_DATA_HOME)
        let found =
            find_escurel_binary_for(TargetOs::Linux, &env_no_override, Some(exe_dir), |p| {
                p == Path::new("/xdg/data/escurel/bin/current/escurel")
                    || p == Path::new("/usr/local/bin/escurel")
            });
        assert_eq!(
            found,
            Some(PathBuf::from("/xdg/data/escurel/bin/current/escurel"))
        );

        // 4. Fallback to ~/.local/share on Linux when XDG_DATA_HOME is unset
        let env_home_only = map_env(&[("HOME", "/home/alice"), ("PATH", "/usr/bin")]);
        let found = find_escurel_binary_for(TargetOs::Linux, &env_home_only, None, |p| {
            p == Path::new("/home/alice/.local/share/escurel/bin/current/escurel")
                || p == Path::new("/usr/bin/escurel")
        });
        assert_eq!(
            found,
            Some(PathBuf::from(
                "/home/alice/.local/share/escurel/bin/current/escurel"
            ))
        );

        // 5. macOS app-data cache
        let env_mac = map_env(&[("HOME", "/Users/alice"), ("PATH", "/opt/homebrew/bin")]);
        let found = find_escurel_binary_for(TargetOs::MacOs, &env_mac, None, |p| {
            p == Path::new("/Users/alice/Library/Application Support/escurel/bin/current/escurel")
        });
        assert_eq!(
            found,
            Some(PathBuf::from(
                "/Users/alice/Library/Application Support/escurel/bin/current/escurel"
            ))
        );

        // 6. Windows app-data cache with .exe suffix
        let env_win = map_env(&[
            ("LOCALAPPDATA", r"C:\Users\alice\AppData\Local"),
            ("PATH", r"C:\Tools;C:\Windows\System32"),
        ]);
        let found = find_escurel_binary_for(TargetOs::Windows, &env_win, None, |p| {
            p == Path::new(r"C:\Users\alice\AppData\Local")
                .join("escurel")
                .join("bin")
                .join("current")
                .join("escurel.exe")
        });
        assert_eq!(
            found,
            Some(
                PathBuf::from(r"C:\Users\alice\AppData\Local")
                    .join("escurel")
                    .join("bin")
                    .join("current")
                    .join("escurel.exe")
            )
        );

        // 7. PATH fallback
        let found =
            find_escurel_binary_for(TargetOs::Linux, &env_no_override, Some(exe_dir), |p| {
                p == Path::new("/usr/bin/escurel")
            });
        assert_eq!(found, Some(PathBuf::from("/usr/bin/escurel")));

        // 8. None when absent everywhere
        let found =
            find_escurel_binary_for(TargetOs::Linux, &env_no_override, Some(exe_dir), |_| false);
        assert_eq!(found, None);
    }

    #[test]
    fn find_escurel_binary_macos_prefers_helpers_then_sibling() {
        let exe_dir = Path::new("/Applications/Escurel.app/Contents/MacOS");
        let helpers_bin = Path::new("/Applications/Escurel.app/Contents/Helpers/escurel");
        let sibling_bin = Path::new("/Applications/Escurel.app/Contents/MacOS/escurel");
        let env_no_override = map_env(&[("HOME", "/Users/alice"), ("PATH", "/usr/bin")]);

        // Both Helpers and sibling exist -> prefer Contents/Helpers/escurel
        let found =
            find_escurel_binary_for(TargetOs::MacOs, &env_no_override, Some(exe_dir), |p| {
                p == helpers_bin || p == sibling_bin
            });
        assert_eq!(found, Some(helpers_bin.to_path_buf()));

        // Only sibling exists -> preserve sibling fallback
        let found =
            find_escurel_binary_for(TargetOs::MacOs, &env_no_override, Some(exe_dir), |p| {
                p == sibling_bin
            });
        assert_eq!(found, Some(sibling_bin.to_path_buf()));

        // Only Helpers exists -> resolve Contents/Helpers/escurel
        let found =
            find_escurel_binary_for(TargetOs::MacOs, &env_no_override, Some(exe_dir), |p| {
                p == helpers_bin
            });
        assert_eq!(found, Some(helpers_bin.to_path_buf()));

        // ESCUREL_BIN override still wins over Contents/Helpers/escurel
        let env_override = map_env(&[("ESCUREL_BIN", "/custom/escurel"), ("HOME", "/Users/alice")]);
        let found = find_escurel_binary_for(TargetOs::MacOs, &env_override, Some(exe_dir), |p| {
            p == Path::new("/custom/escurel") || p == helpers_bin || p == sibling_bin
        });
        assert_eq!(found, Some(PathBuf::from("/custom/escurel")));

        // Linux ignores macOS Contents/Helpers layout
        let found =
            find_escurel_binary_for(TargetOs::Linux, &env_no_override, Some(exe_dir), |p| {
                p == helpers_bin || p == sibling_bin
            });
        assert_eq!(found, Some(sibling_bin.to_path_buf()));

        // Non-bundle macOS exe_dir ignores unrelated ../Helpers/escurel
        let dev_dir = Path::new("/tmp/dev/target/debug");
        let stray_helper = Path::new("/tmp/dev/target/Helpers/escurel");
        let dev_sibling = Path::new("/tmp/dev/target/debug/escurel");
        let found =
            find_escurel_binary_for(TargetOs::MacOs, &env_no_override, Some(dev_dir), |p| {
                p == stray_helper || p == dev_sibling
            });
        assert_eq!(found, Some(dev_sibling.to_path_buf()));
    }

    // --- parse_status_json ---

    #[test]
    fn parse_status_json_running_hybrid_with_conflicts() {
        let raw = r#"{
            "running": true,
            "stale_lock": false,
            "pid": 4242,
            "url": "http://127.0.0.1:8080",
            "config_path": "/home/alice/.config/escurel/config.toml",
            "data_dir": "/home/alice/.local/share/escurel",
            "default_workspace": "personal",
            "workspaces": [
                {
                    "name": "personal",
                    "default": true,
                    "pack": "personal-kb",
                    "db_bytes": 1024,
                    "sync": { "kind": "local_folder", "path": "/home/alice/Escurel/personal" },
                    "ready": true,
                    "retrieval_mode": "hybrid",
                    "sync_conflicts": [{"path": "a.conflict.md"}, {"path": "b.conflict.md"}]
                },
                {
                    "name": "work",
                    "default": false,
                    "pack": "project-memory",
                    "db_bytes": 0,
                    "sync": { "kind": "local_folder", "path": "/home/alice/OneDrive/Escurel/work" },
                    "ready": true,
                    "retrieval_mode": "fts_only",
                    "sync_conflicts": 1
                }
            ]
        }"#;

        let st = parse_status_json(raw).expect("valid status JSON");
        assert_eq!(st.state, DaemonState::Running);
        assert!(st.running);
        assert!(!st.stale_lock);
        assert_eq!(st.pid, Some(4242));
        assert_eq!(st.listen_url.as_deref(), Some("http://127.0.0.1:8080"));
        assert_eq!(st.active_workspace.as_deref(), Some("personal"));
        assert_eq!(st.retrieval_mode.as_deref(), Some("hybrid"));
        assert_eq!(st.sync_conflict_count, 3);
        assert!(st.initialized);
        assert_eq!(st.workspaces.len(), 2);
        assert!(st.workspaces[0].db_exists);
        assert!(!st.workspaces[1].db_exists);
        assert_eq!(
            st.workspaces[0].sync_path.as_deref(),
            Some("/home/alice/Escurel/personal")
        );
    }

    #[test]
    fn parse_status_json_running_fts_only_and_top_level_conflicts() {
        let raw = r#"{
            "running": true,
            "stale_lock": false,
            "url": "http://127.0.0.1:8080",
            "default_workspace": "personal",
            "embedding_provider": "zero",
            "version": "2026.12.20",
            "conflict_count": 4,
            "workspaces": [
                {
                    "name": "personal",
                    "default": true,
                    "retrieval_mode": "fts_only",
                    "ready": true
                }
            ]
        }"#;
        let st = parse_status_json(raw).expect("valid status JSON");
        assert_eq!(st.state, DaemonState::Running);
        assert_eq!(st.retrieval_mode.as_deref(), Some("fts_only"));
        assert_eq!(st.embedding_provider.as_deref(), Some("zero"));
        assert_eq!(st.version.as_deref(), Some("2026.12.20"));
        assert_eq!(st.sync_conflict_count, 4);
    }

    #[test]
    fn parse_status_json_stale_and_stopped_and_uninitialized() {
        let stale = parse_status_json(
            r#"{
                "running": false,
                "stale_lock": true,
                "default_workspace": "personal",
                "workspaces": [{"name": "personal", "default": true}]
            }"#,
        )
        .expect("stale status");
        assert_eq!(stale.state, DaemonState::Stale);
        assert!(!stale.running);
        assert!(stale.stale_lock);
        assert!(stale.initialized);

        let stopped = parse_status_json(
            r#"{
                "running": false,
                "stale_lock": false,
                "default_workspace": "personal",
                "workspaces": [{"name": "personal", "default": true}]
            }"#,
        )
        .expect("stopped status");
        assert_eq!(stopped.state, DaemonState::Stopped);
        assert!(stopped.initialized);

        let uninit = parse_status_json(
            r#"{
                "running": false,
                "stale_lock": false,
                "config_exists": false,
                "default_workspace": null,
                "workspaces": []
            }"#,
        )
        .expect("uninit status");
        assert_eq!(uninit.state, DaemonState::Stopped);
        assert!(!uninit.config_exists);
        assert!(!uninit.initialized);

        let config_only = parse_status_json(
            r#"{
                "running": false,
                "stale_lock": false,
                "config_exists": true,
                "default_workspace": null,
                "workspaces": []
            }"#,
        )
        .expect("config_exists status");
        assert!(config_only.config_exists);
        assert!(config_only.initialized);

        let running_only = parse_status_json(
            r#"{
                "running": true,
                "stale_lock": false,
                "default_workspace": null,
                "workspaces": []
            }"#,
        )
        .expect("running status");
        assert!(running_only.running);
        assert!(running_only.initialized);
    }

    #[test]
    fn replace_file_atomic_fallback_overwrites_and_rolls_back() {
        let tmp = TempDir::new().unwrap();
        let dst = tmp.path().join("openai.key");
        let src1 = tmp.path().join("src1.tmp");
        let src2 = tmp.path().join("src2.tmp");
        std::fs::write(&src1, "first\n").unwrap();
        replace_file_atomic_fallback(&src1, &dst).unwrap();
        assert_eq!(std::fs::read_to_string(&dst).unwrap(), "first\n");

        std::fs::write(&src2, "second\n").unwrap();
        replace_file_atomic_fallback(&src2, &dst).unwrap();
        assert_eq!(std::fs::read_to_string(&dst).unwrap(), "second\n");

        let missing = tmp.path().join("missing.tmp");
        let err = replace_file_atomic_fallback(&missing, &dst).unwrap_err();
        assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
        assert_eq!(std::fs::read_to_string(&dst).unwrap(), "second\n");
    }

    #[test]
    fn parse_status_json_rejects_malformed_json() {
        assert!(parse_status_json("{not valid").is_err());
        assert!(parse_status_json("42").is_err());
    }

    // --- parse_readyz_json ---

    #[test]
    fn parse_readyz_json_counts_watch_and_peer_conflicts() {
        let raw = r#"{
            "components": { "semantic_search": true },
            "watch": { "conflicts": [{"path": "a.md"}, {"path": "b.md"}] },
            "peer_sync": { "conflicts": [{"path": "c.md"}] }
        }"#;
        let rz = parse_readyz_json(raw).expect("valid readyz");
        assert_eq!(rz.retrieval_mode.as_deref(), Some("hybrid"));
        assert_eq!(rz.sync_conflict_count, 3);

        let fts = r#"{
            "components": { "semantic_search": false },
            "watch": { "conflicts": [] }
        }"#;
        let rz2 = parse_readyz_json(fts).expect("valid fts readyz");
        assert_eq!(rz2.retrieval_mode.as_deref(), Some("fts_only"));
        assert_eq!(rz2.sync_conflict_count, 0);
    }

    // --- parse_workspaces_json ---

    #[test]
    fn parse_workspaces_json_handles_object_and_array() {
        let obj = r#"{
            "default_workspace": "work",
            "workspaces": [
                {
                    "name": "personal",
                    "default": false,
                    "pack": "personal-kb",
                    "sync": { "kind": "local_folder", "path": "/home/alice/Escurel/personal" },
                    "db_exists": true
                },
                {
                    "name": "work",
                    "default": true,
                    "pack": "project-memory",
                    "sync": null,
                    "db_exists": false
                }
            ]
        }"#;
        let list = parse_workspaces_json(obj).expect("workspace object");
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "personal");
        assert!(!list[0].is_default);
        assert_eq!(
            list[0].sync_path.as_deref(),
            Some("/home/alice/Escurel/personal")
        );
        assert_eq!(list[0].pack.as_deref(), Some("personal-kb"));
        assert!(list[0].db_exists);
        assert_eq!(list[1].name, "work");
        assert!(list[1].is_default);
        assert_eq!(list[1].sync_path, None);
        assert!(!list[1].db_exists);

        let arr = r#"[{"name": "solo", "default": true, "pack": "personal-kb"}]"#;
        let list2 = parse_workspaces_json(arr).expect("workspace array");
        assert_eq!(list2.len(), 1);
        assert_eq!(list2[0].name, "solo");
        assert!(list2[0].is_default);

        assert!(parse_workspaces_json("invalid").is_err());
    }

    // --- detect_sync_folders ---

    #[test]
    fn detect_sync_folders_finds_cloud_and_obsidian_vaults() {
        let tmp = TempDir::new().expect("tempdir");
        let home = tmp.path();

        std::fs::create_dir_all(home.join("OneDrive")).unwrap();
        std::fs::create_dir_all(home.join("Google Drive")).unwrap();
        std::fs::create_dir_all(home.join("Library/Mobile Documents/com~apple~CloudDocs")).unwrap();
        std::fs::create_dir_all(home.join("Dropbox")).unwrap();
        std::fs::create_dir_all(home.join("Documents/MyVault/.obsidian")).unwrap();
        std::fs::create_dir_all(home.join("OneDrive/WorkVault/.obsidian")).unwrap();
        // Unrelated directory should NOT be detected
        std::fs::create_dir_all(home.join("Documents/RandomFolder")).unwrap();

        let detected = detect_sync_folders(home);
        let providers: Vec<&str> = detected.iter().map(|d| d.provider.as_str()).collect();
        let paths: Vec<PathBuf> = detected.iter().map(|d| d.path.clone()).collect();

        assert!(
            providers.contains(&"onedrive"),
            "missing onedrive: {providers:?}"
        );
        assert!(
            providers.contains(&"google_drive"),
            "missing google_drive: {providers:?}"
        );
        assert!(
            providers.contains(&"icloud"),
            "missing icloud: {providers:?}"
        );
        assert!(
            providers.contains(&"dropbox"),
            "missing dropbox: {providers:?}"
        );
        assert!(
            paths.contains(&home.join("Documents/MyVault")),
            "missing MyVault: {paths:?}"
        );
        assert!(
            paths.contains(&home.join("OneDrive/WorkVault")),
            "missing WorkVault: {paths:?}"
        );
        assert!(!paths.contains(&home.join("Documents/RandomFolder")));

        // Verify no duplicate paths
        let mut unique = paths.clone();
        unique.sort();
        unique.dedup();
        assert_eq!(unique.len(), paths.len());
    }

    // --- build_connect_args & ClientTarget ---

    #[test]
    fn build_connect_args_matches_all_clients() {
        assert_eq!(
            build_connect_args(ClientTarget::ClaudeDesktop),
            vec!["connect", "claude-desktop"]
        );
        assert_eq!(
            build_connect_args(ClientTarget::ClaudeCode),
            vec!["connect", "claude-code"]
        );
        assert_eq!(
            build_connect_args(ClientTarget::AntigravityDesktop),
            vec!["connect", "antigravity-desktop"]
        );
        assert_eq!(
            build_connect_args(ClientTarget::AgyCli),
            vec!["connect", "agy-cli"]
        );
        assert_eq!(
            build_connect_args(ClientTarget::ChatgptDesktop),
            vec!["connect", "chatgpt-desktop"]
        );
        assert_eq!(
            build_connect_args(ClientTarget::Codex),
            vec!["connect", "codex"]
        );
        assert_eq!(
            build_connect_args(ClientTarget::Vscode),
            vec!["connect", "vscode"]
        );

        assert_eq!(
            ClientTarget::from_str("claude-desktop").unwrap(),
            ClientTarget::ClaudeDesktop
        );
        assert_eq!(
            ClientTarget::from_str("claude-code").unwrap(),
            ClientTarget::ClaudeCode
        );
        assert_eq!(
            ClientTarget::from_str("antigravity-desktop").unwrap(),
            ClientTarget::AntigravityDesktop
        );
        assert_eq!(
            ClientTarget::from_str("agy-cli").unwrap(),
            ClientTarget::AgyCli
        );
        assert_eq!(
            ClientTarget::from_str("chatgpt-desktop").unwrap(),
            ClientTarget::ChatgptDesktop
        );
        assert_eq!(
            ClientTarget::from_str("codex").unwrap(),
            ClientTarget::Codex
        );
        assert_eq!(
            ClientTarget::from_str("vscode").unwrap(),
            ClientTarget::Vscode
        );
        assert!(ClientTarget::from_str("unknown").is_err());
    }

    // --- build_init_args & resolve_workspace_folder ---

    #[test]
    fn build_init_args_and_folder_resolution() {
        assert_eq!(
            build_init_args("personal", "personal-kb", None),
            vec!["init", "--workspace", "personal", "--pack", "personal-kb"]
        );
        assert_eq!(
            build_init_args(
                "work",
                "project-memory",
                Some(Path::new("/home/alice/OneDrive/Escurel/work"))
            ),
            vec![
                "init",
                "--workspace",
                "work",
                "--pack",
                "project-memory",
                "--sync-dir",
                "/home/alice/OneDrive/Escurel/work",
            ]
        );

        let st = DaemonStatus {
            state: DaemonState::Running,
            running: true,
            stale_lock: false,
            listen_url: Some("http://127.0.0.1:8080".to_owned()),
            pid: Some(1),
            active_workspace: Some("personal".to_owned()),
            retrieval_mode: Some("fts_only".to_owned()),
            sync_conflict_count: 0,
            sync_conflict_paths: Vec::new(),
            embedding_provider: None,
            version: None,
            config_path: None,
            data_dir: None,
            config_exists: false,
            initialized: true,
            runner: None,
            workspaces: vec![
                WorkspaceSummary {
                    name: "personal".to_owned(),
                    is_default: true,
                    sync_path: Some("/home/alice/Escurel/personal".to_owned()),
                    sync_kind: Some("local_folder".to_owned()),
                    pack: Some("personal-kb".to_owned()),
                    db_exists: true,
                    ready: Some(true),
                    retrieval_mode: Some("fts_only".to_owned()),
                    sync_conflict_count: 0,
                    sync_conflict_paths: Vec::new(),
                    ..Default::default()
                },
                WorkspaceSummary {
                    name: "work".to_owned(),
                    is_default: false,
                    sync_path: Some("/home/alice/OneDrive/Escurel/work".to_owned()),
                    sync_kind: Some("local_folder".to_owned()),
                    pack: Some("project-memory".to_owned()),
                    db_exists: true,
                    ready: Some(true),
                    retrieval_mode: Some("hybrid".to_owned()),
                    sync_conflict_count: 0,
                    sync_conflict_paths: Vec::new(),
                    ..Default::default()
                },
            ],
        };
        assert_eq!(
            resolve_workspace_folder(&st, None),
            Some(PathBuf::from("/home/alice/Escurel/personal"))
        );
        assert_eq!(
            resolve_workspace_folder(&st, Some("work")),
            Some(PathBuf::from("/home/alice/OneDrive/Escurel/work"))
        );
        assert_eq!(resolve_workspace_folder(&st, Some("missing")), None);

        // Tilde expansion across Unix & Windows.
        let unix = map_env(&[("HOME", "/home/alice")]);
        assert_eq!(
            expand_tilde_for("~", TargetOs::Linux, &unix),
            PathBuf::from("/home/alice")
        );
        assert_eq!(
            expand_tilde_for("~/Escurel/personal", TargetOs::Linux, &unix),
            PathBuf::from("/home/alice/Escurel/personal")
        );
        assert_eq!(
            expand_tilde_for("~bob/Escurel", TargetOs::Linux, &unix),
            PathBuf::from("~bob/Escurel")
        );
        assert_eq!(
            expand_tilde_for("/abs/path", TargetOs::Linux, &unix),
            PathBuf::from("/abs/path")
        );
        let empty = map_env(&[]);
        assert_eq!(
            expand_tilde_for("~/Escurel/personal", TargetOs::Linux, &empty),
            PathBuf::from("~/Escurel/personal")
        );
        let win = map_env(&[("USERPROFILE", r"C:\Users\alice")]);
        assert_eq!(
            expand_tilde_for(r"~\Escurel\personal", TargetOs::Windows, &win),
            PathBuf::from(r"C:\Users\alice\Escurel\personal")
        );

        let mut tilde_st = st.clone();
        tilde_st.workspaces[0].sync_path = Some("~/Escurel/personal".to_owned());
        assert_eq!(
            resolve_workspace_folder_for(&tilde_st, Some("personal"), TargetOs::Linux, &unix),
            Some(PathBuf::from("/home/alice/Escurel/personal"))
        );
    }

    #[test]
    fn connect_first_loopback_skips_non_loopback_and_falls_back() {
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().unwrap().port();
        let closed_listener = TcpListener::bind("127.0.0.1:0").expect("bind temp");
        let closed_port = closed_listener.local_addr().unwrap().port();
        drop(closed_listener);

        let non_loopback: SocketAddr = "10.0.0.1:8080".parse().unwrap();
        let closed_loopback: SocketAddr = format!("127.0.0.1:{closed_port}").parse().unwrap();
        let live_loopback: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();

        // Rejects non-loopback-only list.
        assert!(connect_first_loopback([non_loopback], Duration::from_millis(200)).is_none());

        // Skips non-loopback and closed loopback, connects to live loopback.
        let stream = connect_first_loopback(
            [non_loopback, closed_loopback, live_loopback],
            Duration::from_millis(300),
        );
        assert!(stream.is_some(), "expected fallback to live loopback addr");
    }

    // --- CLI runner integration with fake executable ---

    #[cfg(unix)]
    static CLI_SCRIPT_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    #[cfg(unix)]
    #[test]
    fn cli_runners_execute_binary_and_parse_output() {
        use std::os::unix::fs::PermissionsExt as _;
        let _guard = CLI_SCRIPT_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());

        let tmp = TempDir::new().expect("tempdir");
        let bin = tmp.path().join("escurel");
        let script = r#"#!/bin/sh
case "$1" in
  status)
    echo '{"running":true,"stale_lock":false,"url":"http://127.0.0.1:8080","default_workspace":"personal","workspaces":[{"name":"personal","default":true,"pack":"personal-kb","retrieval_mode":"fts_only","sync":{"kind":"local_folder","path":"/tmp/Escurel/personal"}}]}'
    ;;
  workspace)
    if [ "$2" = "list" ]; then
      echo '{"default_workspace":"personal","workspaces":[{"name":"personal","default":true,"pack":"personal-kb"}]}'
    elif [ "$2" = "use" ]; then
      echo "{\"status\":\"ok\",\"active\":\"$3\"}"
    fi
    ;;
  doctor)
    echo '{"ok":true,"checks":[{"name":"config","ok":true}]}'
    ;;
  init)
    echo '{"status":"initialized","default_workspace":"personal"}'
    ;;
  up)
    echo '{"status":"started","url":"http://127.0.0.1:8080"}'
    ;;
  down)
    echo '{"status":"stopped"}'
    ;;
  connect)
    echo "{\"status\":\"connected\",\"client\":\"$2\"}"
    ;;
  backup)
    echo '{"status":"backed_up","archive":"/tmp/backup.tar.gz"}'
    ;;
  --workspace)
    if [ "$3" = "backup" ]; then
      echo "{\"status\":\"backed_up\",\"workspace\":\"$2\",\"archive\":\"/tmp/backup.tar.gz\"}"
    else
      echo '{"error":"unknown"}' >&2
      exit 1
    fi
    ;;
  *)
    echo '{"error":"unknown"}' >&2
    exit 1
    ;;
esac
"#;
        std::fs::write(&bin, script).unwrap();
        let mut perms = std::fs::metadata(&bin).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&bin, perms).unwrap();

        let st = run_status(&bin).expect("run_status");
        assert_eq!(st.state, DaemonState::Running);
        assert_eq!(st.active_workspace.as_deref(), Some("personal"));

        let ws = run_workspaces(&bin).expect("run_workspaces");
        assert_eq!(ws.len(), 1);
        assert_eq!(ws[0].name, "personal");

        assert_eq!(run_workspace_use(&bin, "work").unwrap()["active"], "work");
        assert_eq!(run_doctor(&bin).unwrap()["ok"], true);
        assert_eq!(
            run_init(&bin, "personal", "personal-kb", None).unwrap()["status"],
            "initialized"
        );
        assert_eq!(run_up(&bin).unwrap()["status"], "started");
        assert_eq!(run_down(&bin).unwrap()["status"], "stopped");
        assert_eq!(
            run_connect(&bin, ClientTarget::Vscode).unwrap()["client"],
            "vscode"
        );
        let backup = run_backup(&bin, Some("personal")).unwrap();
        assert_eq!(backup["status"], "backed_up");
        assert_eq!(backup["workspace"], "personal");
        assert!(run_cli(&bin, &["bogus".to_owned()]).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn run_doctor_accepts_exit_1_diagnostic_report_and_rejects_real_errors() {
        use std::os::unix::fs::PermissionsExt as _;

        let dir = tempfile::TempDir::new().unwrap();

        // 1. Unhealthy report: exits 1 while emitting `{ "ok": false, "checks": [...] }`.
        let unhealthy_bin = dir.path().join("escurel-unhealthy");
        std::fs::write(
            &unhealthy_bin,
            "#!/bin/sh\necho '{\"ok\":false,\"checks\":[{\"name\":\"config\",\"ok\":false}]}'\nexit 1\n",
        )
        .unwrap();
        std::fs::set_permissions(&unhealthy_bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let report = run_doctor(&unhealthy_bin).expect("unhealthy doctor report should parse");
        assert_eq!(report["ok"], false);
        assert_eq!(report["checks"][0]["name"], "config");

        // 2. Genuine failure (non-report stderr + exit 1) still returns Err.
        let crash_bin = dir.path().join("escurel-crash");
        std::fs::write(
            &crash_bin,
            "#!/bin/sh\necho '{\"error\":\"fatal crash\"}' >&2\nexit 1\n",
        )
        .unwrap();
        std::fs::set_permissions(&crash_bin, std::fs::Permissions::from_mode(0o755)).unwrap();
        let err = run_doctor(&crash_bin).expect_err("crash must return Err");
        assert!(err.message.contains("fatal crash"), "{}", err.message);
    }

    #[test]
    fn enrich_status_with_readyz_fetches_loopback_conflicts() {
        use std::net::TcpListener;
        use std::thread;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut req = [0u8; 512];
            let _ = stream.read(&mut req);
            let body = r#"{"components":{"semantic_search":true},"watch":{"conflicts":[{"path":"conflict1.md"}]},"peer_sync":{"conflicts":[{"path":"conflict2.md"}]}}"#;
            let resp = format!(
                "HTTP/1.0 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(resp.as_bytes()).unwrap();
        });

        let mut st = DaemonStatus {
            state: DaemonState::Running,
            running: true,
            stale_lock: false,
            listen_url: Some(format!("http://127.0.0.1:{port}")),
            pid: Some(99),
            active_workspace: Some("personal".to_owned()),
            retrieval_mode: None,
            sync_conflict_count: 0,
            sync_conflict_paths: Vec::new(),
            embedding_provider: None,
            version: None,
            config_path: None,
            data_dir: None,
            config_exists: false,
            initialized: true,
            runner: None,
            workspaces: vec![WorkspaceSummary {
                name: "personal".to_owned(),
                is_default: true,
                sync_path: None,
                sync_kind: None,
                pack: Some("personal-kb".to_owned()),
                db_exists: true,
                ready: Some(true),
                retrieval_mode: None,
                sync_conflict_count: 0,
                sync_conflict_paths: Vec::new(),
                ..Default::default()
            }],
        };

        enrich_status_with_readyz(&mut st);
        server.join().unwrap();
        assert_eq!(st.sync_conflict_count, 2);
        assert_eq!(st.workspaces[0].sync_conflict_count, 2);
        assert_eq!(st.retrieval_mode.as_deref(), Some("hybrid"));

        // Non-loopback URL must be skipped cleanly.
        assert!(parse_loopback_http_host_port("https://escurel.example.com").is_none());
        assert!(parse_loopback_http_host_port("http://10.0.0.1:8080").is_none());
        assert_eq!(
            parse_loopback_http_host_port("http://127.0.0.1:8080"),
            Some(("127.0.0.1".to_owned(), 8080))
        );
        assert_eq!(
            parse_loopback_http_host_port("http://[::1]:8080"),
            Some(("::1".to_owned(), 8080))
        );
    }

    // --- P1 #2: workspace add, ingest, embedding set ---

    #[test]
    fn build_workspace_add_args_with_and_without_sync_dir() {
        assert_eq!(
            build_workspace_add_args("work", "project-memory", None),
            vec!["workspace", "add", "work", "--pack", "project-memory"]
        );
        assert_eq!(
            build_workspace_add_args(
                "notes",
                "personal-kb",
                Some(Path::new("/home/alice/OneDrive/Escurel/notes"))
            ),
            vec![
                "workspace",
                "add",
                "notes",
                "--pack",
                "personal-kb",
                "--sync-dir",
                "/home/alice/OneDrive/Escurel/notes",
            ]
        );
    }

    #[test]
    fn build_ingest_args_passes_paths_and_recursive() {
        let paths = vec![
            PathBuf::from("/home/alice/docs/report.pdf"),
            PathBuf::from("/home/alice/notes"),
        ];
        assert_eq!(
            build_ingest_args(&paths),
            vec![
                "ingest",
                "/home/alice/docs/report.pdf",
                "/home/alice/notes",
                "--recursive",
            ]
        );
        assert_eq!(
            build_ingest_args_for_workspace(Some("research"), &paths),
            vec![
                "--workspace",
                "research",
                "ingest",
                "/home/alice/docs/report.pdf",
                "/home/alice/notes",
                "--recursive",
            ]
        );
        assert_eq!(
            build_ingest_args_for_workspace(Some("   "), &paths),
            build_ingest_args(&paths)
        );
        assert!(build_ingest_args(&[]).is_empty());
        assert!(build_ingest_args_for_workspace(Some("research"), &[]).is_empty());
    }

    #[test]
    fn build_embedding_set_args_validates_provider_and_optional_model() {
        assert_eq!(
            build_embedding_set_args("zero", None, None).unwrap(),
            vec!["embedding", "set", "--provider", "zero"]
        );
        assert_eq!(
            build_embedding_set_args("gemini", None, None).unwrap(),
            vec!["embedding", "set", "--provider", "gemini"]
        );
        assert_eq!(
            build_embedding_set_args("openai", Some("text-embedding-3-small"), None).unwrap(),
            vec![
                "embedding",
                "set",
                "--provider",
                "openai",
                "--model",
                "text-embedding-3-small",
            ]
        );
        assert_eq!(
            build_embedding_set_args(
                "gemini",
                Some("text-embedding-004"),
                Some(Path::new(
                    "/home/alice/.local/share/escurel/secrets/gemini.key"
                ))
            )
            .unwrap(),
            vec![
                "embedding",
                "set",
                "--provider",
                "gemini",
                "--model",
                "text-embedding-004",
                "--api-key-file",
                "/home/alice/.local/share/escurel/secrets/gemini.key",
            ]
        );
        assert_eq!(
            build_embedding_set_args("openrouter", None, None).unwrap(),
            vec!["embedding", "set", "--provider", "openrouter"]
        );
        assert!(build_embedding_set_args("bogus-provider", None, None).is_err());
    }

    // --- P1 #2: clickable sync conflict paths ---

    #[test]
    fn parse_readyz_json_extracts_sync_conflict_paths() {
        let raw = r#"{
            "components": { "semantic_search": true },
            "watch": {
                "conflicts": [
                    { "path": "markdown/instances/note/a.conflict.md", "base_path": "markdown/instances/note/a.md", "kind": "onedrive" },
                    { "path": "markdown/instances/note/b.conflict.md", "kind": "dropbox" }
                ]
            },
            "peer_sync": {
                "conflicts": [
                    { "conflict_remote_path": "markdown/instances/decision/c.conflict-mac.md", "remote_path": "markdown/instances/decision/c.md" },
                    { "path": "markdown/instances/note/a.conflict.md" }
                ]
            }
        }"#;
        let rz = parse_readyz_json(raw).expect("valid readyz with conflict paths");
        assert_eq!(rz.retrieval_mode.as_deref(), Some("hybrid"));
        assert_eq!(rz.sync_conflict_count, 4);
        assert_eq!(
            rz.sync_conflict_paths,
            vec![
                "markdown/instances/note/a.conflict.md",
                "markdown/instances/note/b.conflict.md",
                "markdown/instances/decision/c.conflict-mac.md",
            ]
        );
    }

    #[test]
    fn enrich_status_with_readyz_merges_conflict_paths() {
        use std::net::TcpListener;
        use std::thread;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut req = [0u8; 512];
            let _ = stream.read(&mut req);
            let body = r#"{"components":{"semantic_search":false},"watch":{"conflicts":[{"path":"notes/alpha.conflict.md"}]},"peer_sync":{"conflicts":[{"conflict_remote_path":"notes/beta.conflict.md"}]}}"#;
            let resp = format!(
                "HTTP/1.0 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(resp.as_bytes()).unwrap();
        });

        let mut st = DaemonStatus {
            state: DaemonState::Running,
            running: true,
            stale_lock: false,
            listen_url: Some(format!("http://127.0.0.1:{port}")),
            pid: Some(42),
            active_workspace: Some("personal".to_owned()),
            retrieval_mode: None,
            sync_conflict_count: 0,
            sync_conflict_paths: Vec::new(),
            embedding_provider: None,
            version: None,
            config_path: None,
            data_dir: None,
            config_exists: false,
            initialized: true,
            runner: None,
            workspaces: vec![WorkspaceSummary {
                name: "personal".to_owned(),
                is_default: true,
                sync_path: Some("/home/alice/Escurel/personal".to_owned()),
                sync_kind: Some("local_folder".to_owned()),
                pack: Some("personal-kb".to_owned()),
                db_exists: true,
                ready: Some(true),
                retrieval_mode: None,
                sync_conflict_count: 0,
                sync_conflict_paths: Vec::new(),
                ..Default::default()
            }],
        };

        enrich_status_with_readyz(&mut st);
        server.join().unwrap();
        assert_eq!(st.sync_conflict_count, 2);
        assert_eq!(
            st.workspaces[0].sync_conflict_paths,
            vec!["notes/alpha.conflict.md", "notes/beta.conflict.md"]
        );
        assert_eq!(
            st.sync_conflict_paths,
            vec!["notes/alpha.conflict.md", "notes/beta.conflict.md"]
        );
    }

    // --- P1 #5 / P2 #1: version comparison & update check ---

    #[test]
    fn compare_versions_handles_calver_semver_and_v_prefix() {
        use std::cmp::Ordering;

        assert_eq!(compare_versions("2026.12.19", "2026.12.20"), Ordering::Less);
        assert_eq!(
            compare_versions("2026.12.20", "2026.12.19"),
            Ordering::Greater
        );
        assert_eq!(
            compare_versions("v2026.12.20", "2026.12.20"),
            Ordering::Equal
        );
        assert_eq!(compare_versions("1.0.0", "2026.12.20"), Ordering::Less);
        assert_eq!(compare_versions("2026.12.20", "v1.0.0"), Ordering::Greater);
        assert_eq!(compare_versions("v1.0", "1.0.0"), Ordering::Equal);
        assert_eq!(compare_versions("1.0.0-rc.1", "1.0.0"), Ordering::Less);
        assert_eq!(compare_versions("1.0.0", "1.0.0-rc.1"), Ordering::Greater);
        assert_eq!(compare_versions("1.2.9", "1.2.10"), Ordering::Less);
    }

    #[test]
    fn check_latest_release_version_loopback_mock_and_offline() {
        use std::net::TcpListener;
        use std::thread;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
        let port = listener.local_addr().unwrap().port();
        let server = thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            let mut req = [0u8; 512];
            let _ = stream.read(&mut req);
            let body = r#"{"tag_name":"v2026.12.20","html_url":"https://github.com/DataZooDE/escurel/releases/tag/v2026.12.20"}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            stream.write_all(resp.as_bytes()).unwrap();
        });

        let url = format!("http://127.0.0.1:{port}/repos/DataZooDE/escurel/releases/latest");
        let res = check_latest_release_version_with_current("1.0.0", Some(&url));
        server.join().unwrap();
        assert_eq!(res.current_version, "1.0.0");
        assert_eq!(res.latest_version.as_deref(), Some("v2026.12.20"));
        assert!(res.update_available);
        assert_eq!(
            res.release_url.as_deref(),
            Some("https://github.com/DataZooDE/escurel/releases/tag/v2026.12.20")
        );
        assert!(res.error.is_none());

        // Offline / unreachable port returns graceful error without panicking.
        let closed_listener = TcpListener::bind("127.0.0.1:0").expect("bind temp");
        let closed_port = closed_listener.local_addr().unwrap().port();
        drop(closed_listener);
        let offline_url = format!("http://127.0.0.1:{closed_port}/latest");
        let offline = check_latest_release_version_with_current("1.0.0", Some(&offline_url));
        assert!(!offline.update_available);
        assert!(offline.latest_version.is_none());
        assert!(offline.error.is_some());
    }

    #[cfg(unix)]
    #[test]
    fn cli_runners_workspace_add_ingest_and_embedding_fallback() {
        use std::os::unix::fs::PermissionsExt as _;
        let _guard = CLI_SCRIPT_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());

        let tmp = TempDir::new().expect("tempdir");
        let bin = tmp.path().join("escurel");
        let script = r#"#!/bin/sh
case "$1" in
  workspace)
    if [ "$2" = "add" ]; then
      echo "{\"status\":\"added\",\"workspace\":\"$3\"}"
    fi
    ;;
  ingest)
    echo '{"ingested":2,"failed":0}'
    ;;
  embedding)
    if [ "$2" = "set" ]; then
      echo '{"provider":"gemini","restart_required":true}'
    fi
    ;;
  *)
    echo "error: unrecognized subcommand '$1'" >&2
    exit 2
    ;;
esac
"#;
        std::fs::write(&bin, script).unwrap();
        let mut perms = std::fs::metadata(&bin).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&bin, perms).unwrap();

        let added = run_workspace_add(&bin, "work", "project-memory", None).unwrap();
        assert_eq!(added["workspace"], "work");

        let ing = run_ingest(&bin, &[PathBuf::from("/tmp/a.md")]).unwrap();
        assert_eq!(ing["ingested"], 2);
        assert!(run_ingest(&bin, &[]).is_err());

        let emb = run_embedding_set(&bin, "gemini", None, None).unwrap();
        assert_eq!(emb["provider"], "gemini");

        // Older CLI lacking `embedding` subcommand yields a clear friendly fallback error.
        let old_bin = tmp.path().join("escurel-old");
        std::fs::write(
            &old_bin,
            "#!/bin/sh\necho \"error: unrecognized subcommand 'embedding'\" >&2\nexit 2\n",
        )
        .unwrap();
        let mut perms2 = std::fs::metadata(&old_bin).unwrap().permissions();
        perms2.set_mode(0o755);
        std::fs::set_permissions(&old_bin, perms2).unwrap();
        let err = run_embedding_set(&old_bin, "openai", None, None).unwrap_err();
        assert!(
            err.message.to_ascii_lowercase().contains("upgrade")
                || err.message.to_ascii_lowercase().contains("config.toml"),
            "expected friendly fallback message, got: {}",
            err.message
        );
    }

    // --- P0-5: launch-at-login daemon autostart ---

    #[test]
    fn should_autostart_daemon_starts_only_when_initialized_enabled_and_not_running() {
        let mk = |initialized: bool, state: DaemonState| DaemonStatus {
            state,
            running: state == DaemonState::Running,
            stale_lock: state == DaemonState::Stale,
            listen_url: None,
            pid: None,
            active_workspace: initialized.then(|| "personal".to_owned()),
            retrieval_mode: None,
            sync_conflict_count: 0,
            sync_conflict_paths: Vec::new(),
            embedding_provider: None,
            version: None,
            config_path: None,
            data_dir: None,
            config_exists: false,
            initialized,
            workspaces: Vec::new(),
            runner: None,
        };

        let stopped = mk(true, DaemonState::Stopped);
        let stale = mk(true, DaemonState::Stale);
        let running = mk(true, DaemonState::Running);
        let uninit = mk(false, DaemonState::Stopped);

        assert!(should_autostart_daemon(Some(&stopped), true));
        assert!(should_autostart_daemon(Some(&stale), true));
        assert!(!should_autostart_daemon(Some(&running), true));
        assert!(!should_autostart_daemon(Some(&uninit), true));
        assert!(!should_autostart_daemon(Some(&stopped), false));
        assert!(!should_autostart_daemon(None, true));
    }

    // --- UI redesign helpers: content counts, client detection, data dir, secrets, restore, uninstall ---

    #[test]
    fn count_workspace_content_counts_nested_markdown_and_missing_dirs() {
        let tmp = TempDir::new().expect("tempdir");
        let empty = tmp.path().join("empty");
        assert_eq!(
            count_workspace_content(&empty),
            WorkspaceContentCounts {
                skills: 0,
                instances: 0,
            }
        );

        let ws = tmp.path().join("personal");
        std::fs::create_dir_all(ws.join("markdown/skills/sub")).unwrap();
        std::fs::create_dir_all(ws.join("markdown/instances/note/2026")).unwrap();
        std::fs::create_dir_all(ws.join("markdown/instances/decision")).unwrap();
        std::fs::create_dir_all(ws.join("blobs")).unwrap();

        std::fs::write(ws.join("markdown/skills/note.md"), "# note").unwrap();
        std::fs::write(ws.join("markdown/skills/sub/decision.MD"), "# dec").unwrap();
        std::fs::write(ws.join("markdown/skills/readme.txt"), "ignore").unwrap();
        std::fs::write(ws.join("markdown/instances/note/2026/a.md"), "a").unwrap();
        std::fs::write(ws.join("markdown/instances/note/2026/b.markdown"), "b").unwrap();
        std::fs::write(ws.join("markdown/instances/decision/c.md"), "c").unwrap();
        std::fs::write(ws.join("markdown/instances/decision/d.pdf"), "ignore").unwrap();
        std::fs::write(ws.join("blobs/e.md"), "ignore").unwrap();

        assert_eq!(
            count_workspace_content(&ws),
            WorkspaceContentCounts {
                skills: 2,
                instances: 2,
            }
        );
    }

    #[test]
    fn default_data_dir_for_matches_os_conventions() {
        let mac = map_env(&[("HOME", "/Users/alice")]);
        assert_eq!(
            default_data_dir_for(TargetOs::MacOs, &mac),
            Some(PathBuf::from(
                "/Users/alice/Library/Application Support/escurel"
            ))
        );

        let linux_xdg = map_env(&[("XDG_DATA_HOME", "/custom/xdg"), ("HOME", "/home/alice")]);
        assert_eq!(
            default_data_dir_for(TargetOs::Linux, &linux_xdg),
            Some(PathBuf::from("/custom/xdg/escurel"))
        );

        let linux_home = map_env(&[("HOME", "/home/alice")]);
        assert_eq!(
            default_data_dir_for(TargetOs::Linux, &linux_home),
            Some(PathBuf::from("/home/alice/.local/share/escurel"))
        );

        let win = map_env(&[("LOCALAPPDATA", r"C:\Users\alice\AppData\Local")]);
        assert_eq!(
            default_data_dir_for(TargetOs::Windows, &win),
            Some(PathBuf::from(r"C:\Users\alice\AppData\Local").join("escurel"))
        );

        let empty = map_env(&[]);
        assert_eq!(default_data_dir_for(TargetOs::MacOs, &empty), None);
        assert_eq!(default_data_dir_for(TargetOs::Linux, &empty), None);
        assert_eq!(default_data_dir_for(TargetOs::Windows, &empty), None);
    }

    #[test]
    fn detect_ai_clients_for_reports_all_four_without_mutating() {
        let tmp = TempDir::new().expect("tempdir");
        let home = tmp.path();
        let xdg_cfg = home.join(".config");
        let bin_dir = home.join("bin");
        std::fs::create_dir_all(&bin_dir).unwrap();

        let env_pairs = [
            ("HOME", home.to_str().unwrap()),
            ("XDG_CONFIG_HOME", xdg_cfg.to_str().unwrap()),
            ("PATH", bin_dir.to_str().unwrap()),
        ];
        let env = map_env(&env_pairs);

        // Empty home -> all 7 not detected.
        let empty = detect_ai_clients_for(TargetOs::Linux, &env, home);
        assert_eq!(empty.len(), 7);
        assert_eq!(
            empty.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
            vec![
                "claude-desktop",
                "claude-code",
                "antigravity-desktop",
                "agy-cli",
                "chatgpt-desktop",
                "codex",
                "vscode"
            ]
        );
        for c in &empty {
            assert!(!c.installed, "{c:?}");
            assert!(!c.connected, "{c:?}");
            assert_eq!(c.detail, "Not detected");
        }

        // Populate Claude Desktop (installed + connected), Claude Code (installed only),
        // Codex (installed + connected), VS Code (installed + connected).
        let claude_desk_cfg = xdg_cfg.join("Claude/claude_desktop_config.json");
        std::fs::create_dir_all(claude_desk_cfg.parent().unwrap()).unwrap();
        let orig_claude_desk =
            r#"{"mcpServers":{"escurel-personal":{"command":"escurel","args":["mcp"]}}}"#;
        std::fs::write(&claude_desk_cfg, orig_claude_desk).unwrap();

        std::fs::create_dir_all(home.join(".claude")).unwrap();

        let codex_cfg = home.join(".codex/config.toml");
        std::fs::create_dir_all(codex_cfg.parent().unwrap()).unwrap();
        std::fs::write(
            &codex_cfg,
            "[mcp_servers.escurel-personal]\ncommand = \"escurel\"\n",
        )
        .unwrap();

        let vscode_cfg = xdg_cfg.join("Code/User/settings.json");
        std::fs::create_dir_all(vscode_cfg.parent().unwrap()).unwrap();
        std::fs::write(
            &vscode_cfg,
            r#"{"escurel.gatewayUrl":"http://127.0.0.1:8080"}"#,
        )
        .unwrap();

        let detected = detect_ai_clients_for(TargetOs::Linux, &env, home);
        let by_id = |id: &str| detected.iter().find(|c| c.id == id).unwrap();

        let cd = by_id("claude-desktop");
        assert!(cd.installed && cd.connected);
        assert_eq!(cd.detail, "Installed · Connected");
        assert_eq!(
            std::fs::read_to_string(&claude_desk_cfg).unwrap(),
            orig_claude_desk
        );

        let cc = by_id("claude-code");
        assert!(cc.installed && !cc.connected);
        assert_eq!(cc.detail, "Installed · Not connected");

        let cx = by_id("codex");
        assert!(cx.installed && cx.connected);
        assert_eq!(cx.detail, "Installed · Connected");

        let vs = by_id("vscode");
        assert!(vs.installed && vs.connected);
        assert_eq!(vs.detail, "Installed · Connected");

        // Claude Code becomes connected when ~/.claude.json contains escurel entry.
        std::fs::write(
            home.join(".claude.json"),
            r#"{"mcpServers":{"escurel-personal":{"command":"escurel"}}}"#,
        )
        .unwrap();
        let detected2 = detect_ai_clients_for(TargetOs::Linux, &env, home);
        let cc2 = detected2.iter().find(|c| c.id == "claude-code").unwrap();
        assert!(cc2.installed && cc2.connected);
    }

    #[test]
    fn detect_ai_clients_for_covers_antigravity_agy_and_chatgpt_across_os() {
        // --- Linux: legacy Antigravity config, agy on PATH, ChatGPT XDG dir + codex TOML ---
        let tmp_linux = TempDir::new().expect("tempdir");
        let home = tmp_linux.path();
        let xdg = home.join(".config");
        let bin = home.join("bin");
        std::fs::create_dir_all(&xdg).unwrap();
        std::fs::create_dir_all(&bin).unwrap();
        let linux_pairs = [
            ("HOME", home.to_str().unwrap()),
            ("XDG_CONFIG_HOME", xdg.to_str().unwrap()),
            ("PATH", bin.to_str().unwrap()),
        ];
        let env_linux = map_env(&linux_pairs);

        let ag_legacy = home.join(".gemini/antigravity/mcp_config.json");
        std::fs::create_dir_all(ag_legacy.parent().unwrap()).unwrap();
        std::fs::write(
            &ag_legacy,
            r#"{"mcpServers":{"escurel-personal":{"command":"escurel"}}}"#,
        )
        .unwrap();
        std::fs::write(bin.join("agy"), "#!/bin/sh\n").unwrap();
        // On Windows hosts, TempDir paths contain a drive-letter colon (`C:\...`)
        // that conflicts with `TargetOs::Linux.path_sep() == ':'`; verify `agy-cli`
        // PATH discovery via `agy.exe` in the Windows section below instead.
        if cfg!(windows) {
            std::fs::create_dir_all(home.join(".gemini/antigravity-cli")).unwrap();
        }
        std::fs::create_dir_all(xdg.join("ChatGPT")).unwrap();
        let codex_cfg = home.join(".codex/config.toml");
        std::fs::create_dir_all(codex_cfg.parent().unwrap()).unwrap();
        std::fs::write(
            &codex_cfg,
            "[mcp_servers.escurel-personal]\ncommand = \"escurel\"\n",
        )
        .unwrap();

        let linux = detect_ai_clients_for(TargetOs::Linux, &env_linux, home);
        let l_by = |id: &str| linux.iter().find(|c| c.id == id).unwrap();
        assert!(l_by("antigravity-desktop").installed);
        assert!(l_by("antigravity-desktop").connected);
        assert!(l_by("agy-cli").installed);
        assert!(!l_by("agy-cli").connected);
        assert!(l_by("chatgpt-desktop").installed);
        assert!(l_by("chatgpt-desktop").connected);

        // Unified Antigravity config connects both antigravity-desktop and agy-cli.
        let ag_unified = home.join(".gemini/config/mcp_config.json");
        std::fs::create_dir_all(ag_unified.parent().unwrap()).unwrap();
        std::fs::write(
            &ag_unified,
            r#"{"mcpServers":{"escurel-personal":{"command":"escurel"}}}"#,
        )
        .unwrap();
        std::fs::remove_file(&ag_legacy).unwrap();
        let linux2 = detect_ai_clients_for(TargetOs::Linux, &env_linux, home);
        let l2_by = |id: &str| linux2.iter().find(|c| c.id == id).unwrap();
        assert!(l2_by("antigravity-desktop").connected);
        assert!(l2_by("agy-cli").connected);

        // --- macOS: ~/.gemini/antigravity-cli & com.openai.chat ---
        let tmp_mac = TempDir::new().expect("tempdir");
        let mhome = tmp_mac.path();
        let mac_pairs = [("HOME", mhome.to_str().unwrap())];
        let env_mac = map_env(&mac_pairs);
        std::fs::create_dir_all(mhome.join(".gemini/antigravity-cli")).unwrap();
        std::fs::create_dir_all(mhome.join("Library/Application Support/com.openai.chat")).unwrap();
        let mac = detect_ai_clients_for(TargetOs::MacOs, &env_mac, mhome);
        let m_by = |id: &str| mac.iter().find(|c| c.id == id).unwrap();
        assert!(m_by("agy-cli").installed);
        assert!(!m_by("agy-cli").connected);
        assert!(m_by("chatgpt-desktop").installed);
        assert!(!m_by("chatgpt-desktop").connected);

        // --- Windows: LOCALAPPDATA/Programs/Antigravity & Packages/OpenAI.Codex_* ---
        let tmp_win = TempDir::new().expect("tempdir");
        let whome = tmp_win.path();
        let localappdata = whome.join("AppData/Local");
        let appdata = whome.join("AppData/Roaming");
        std::fs::create_dir_all(localappdata.join("Programs/Antigravity")).unwrap();
        std::fs::create_dir_all(localappdata.join("Packages/OpenAI.Codex_1234")).unwrap();
        std::fs::create_dir_all(&appdata).unwrap();
        let win_bin = whome.join("bin");
        std::fs::create_dir_all(&win_bin).unwrap();
        std::fs::write(win_bin.join("agy.exe"), b"").unwrap();
        let win_pairs = [
            ("USERPROFILE", whome.to_str().unwrap()),
            ("LOCALAPPDATA", localappdata.to_str().unwrap()),
            ("APPDATA", appdata.to_str().unwrap()),
            ("PATH", win_bin.to_str().unwrap()),
        ];
        let env_win = map_env(&win_pairs);
        let win = detect_ai_clients_for(TargetOs::Windows, &env_win, whome);
        let w_by = |id: &str| win.iter().find(|c| c.id == id).unwrap();
        assert!(w_by("antigravity-desktop").installed);
        assert!(!w_by("antigravity-desktop").connected);
        assert!(w_by("agy-cli").installed);
        assert!(!w_by("agy-cli").connected);
        assert!(w_by("chatgpt-desktop").installed);
        assert!(!w_by("chatgpt-desktop").connected);

        // Also test OpenAI.ChatGPT* prefix on Windows.
        std::fs::remove_dir_all(localappdata.join("Packages/OpenAI.Codex_1234")).unwrap();
        std::fs::create_dir_all(localappdata.join("Packages/OpenAI.ChatGPT-Desktop_abc")).unwrap();
        let win2 = detect_ai_clients_for(TargetOs::Windows, &env_win, whome);
        assert!(
            win2.iter()
                .find(|c| c.id == "chatgpt-desktop")
                .unwrap()
                .installed
        );
    }

    #[test]
    fn save_provider_api_key_file_validates_isolates_and_sets_0600() {
        let tmp = TempDir::new().expect("tempdir");
        let data_dir = tmp.path().join("app-data");
        let sync_dir = tmp.path().join("Escurel/personal");
        std::fs::create_dir_all(&sync_dir).unwrap();

        // Rejects invalid provider.
        assert!(save_provider_api_key_file(&data_dir, "zero", "abc", &[]).is_err());
        assert!(save_provider_api_key_file(&data_dir, "bogus", "abc", &[]).is_err());

        // Rejects empty/whitespace secret.
        assert!(save_provider_api_key_file(&data_dir, "gemini", "   \n ", &[]).is_err());

        // Refuses when data_dir overlaps sync_dir (equal or nested).
        assert!(
            save_provider_api_key_file(
                &sync_dir,
                "gemini",
                "sk-123",
                std::slice::from_ref(&sync_dir)
            )
            .is_err()
        );
        let nested_in_sync = sync_dir.join("secrets-parent");
        assert!(
            save_provider_api_key_file(
                &nested_in_sync,
                "openai",
                "sk-123",
                std::slice::from_ref(&sync_dir)
            )
            .is_err()
        );
        assert!(
            save_provider_api_key_file(
                &tmp.path().join("Escurel"),
                "gemini",
                "sk-123",
                std::slice::from_ref(&sync_dir)
            )
            .is_err()
        );

        // Writes trimmed secret + newline atomically with strict Unix permissions.
        let key_path =
            save_provider_api_key_file(&data_dir, "Gemini", "  sk-test-key  \n", &[sync_dir])
                .expect("save key");
        assert_eq!(key_path, data_dir.join("secrets").join("gemini.key"));
        assert_eq!(std::fs::read_to_string(&key_path).unwrap(), "sk-test-key\n");

        // Overwrite works cleanly.
        let key_path2 =
            save_provider_api_key_file(&data_dir, "gemini", "sk-updated", &[]).expect("overwrite");
        assert_eq!(key_path2, key_path);
        assert_eq!(std::fs::read_to_string(&key_path).unwrap(), "sk-updated\n");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let dir_mode = std::fs::metadata(data_dir.join("secrets"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            let file_mode = std::fs::metadata(&key_path).unwrap().permissions().mode() & 0o777;
            assert_eq!(dir_mode, 0o700, "secrets dir must be 0700");
            assert_eq!(file_mode, 0o600, "key file must be 0600");
        }
    }

    #[cfg(unix)]
    #[test]
    fn save_provider_api_key_file_refuses_symlink_into_sync_dir() {
        let tmp = TempDir::new().expect("tempdir");
        let data_dir = tmp.path().join("app-data");
        let sync_dir = tmp.path().join("Escurel/personal");
        std::fs::create_dir_all(&data_dir).unwrap();
        std::fs::create_dir_all(&sync_dir).unwrap();
        std::os::unix::fs::symlink(&sync_dir, data_dir.join("secrets")).unwrap();

        assert!(
            save_provider_api_key_file(
                &data_dir,
                "gemini",
                "sk-leak",
                std::slice::from_ref(&sync_dir)
            )
            .is_err()
        );
        assert!(!sync_dir.join("gemini.key").exists());
    }

    #[test]
    fn build_restore_and_uninstall_dry_run_args() {
        let archive = Path::new("/tmp/backup.tar.gz");
        assert_eq!(
            build_restore_args(archive, None, false),
            vec!["restore", "/tmp/backup.tar.gz"]
        );
        assert_eq!(
            build_restore_args(archive, Some("work"), true),
            vec![
                "--workspace",
                "work",
                "restore",
                "/tmp/backup.tar.gz",
                "--force",
            ]
        );
        assert_eq!(
            build_uninstall_dry_run_args(),
            vec!["uninstall", "--dry-run"]
        );
    }

    #[cfg(unix)]
    #[test]
    fn cli_runners_embedding_api_key_file_restore_and_uninstall_dry_run() {
        use std::os::unix::fs::PermissionsExt as _;
        let _guard = CLI_SCRIPT_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());

        let tmp = TempDir::new().expect("tempdir");
        let bin = tmp.path().join("escurel");
        let script = r#"#!/bin/sh
echo "{\"args\":\"$*\"}"
"#;
        std::fs::write(&bin, script).unwrap();
        let mut perms = std::fs::metadata(&bin).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&bin, perms).unwrap();

        let key = Path::new("/tmp/gemini.key");
        let emb = run_embedding_set(&bin, "gemini", Some("text-embedding-004"), Some(key)).unwrap();
        assert_eq!(
            emb["args"],
            "embedding set --provider gemini --model text-embedding-004 --api-key-file /tmp/gemini.key"
        );

        let rest = run_restore(&bin, Path::new("/tmp/b.tar.gz"), Some("work"), true).unwrap();
        assert_eq!(
            rest["args"],
            "--workspace work restore /tmp/b.tar.gz --force"
        );

        let uninst = run_uninstall_dry_run(&bin).unwrap();
        assert_eq!(uninst["args"], "uninstall --dry-run");
    }

    #[test]
    fn nearest_existing_path_walks_up_to_existing_ancestor() {
        let tmp = TempDir::new().expect("tempdir");
        let existing_dir = tmp.path().join("markdown/instances");
        std::fs::create_dir_all(&existing_dir).unwrap();
        let existing_file = existing_dir.join("a.md");
        std::fs::write(&existing_file, "ok").unwrap();

        assert_eq!(
            nearest_existing_path(&existing_file),
            Some(existing_file.clone())
        );
        let vanished_conflict = existing_dir.join("sub/resolved.conflict.md");
        assert_eq!(
            nearest_existing_path(&vanished_conflict),
            Some(existing_dir)
        );
        assert_eq!(
            nearest_existing_path(Path::new("nonexistent-rel/file.md")),
            None
        );
    }

    #[test]
    fn detect_provider_env_keys_finds_standard_vars_masks_secrets_and_respects_priority() {
        let env = map_env(&[
            ("GEMINI_API_KEY", "AIzaSyD1234567890abcd"),
            ("GOOGLE_API_KEY", "AIzaFallback9999999999"),
            ("OPENAI_API_KEY", "sk-proj-1234567890xyz"),
            ("OPENROUTER_API_KEY", "short"),
        ]);
        let found = detect_provider_env_keys(&env);
        assert_eq!(found.len(), 3);
        assert_eq!(found[0].provider, "gemini");
        assert_eq!(found[0].env_var, "GEMINI_API_KEY");
        assert_eq!(found[0].masked_preview, "AIza••••abcd");
        assert!(!found[0].masked_preview.contains("1234567890"));
        assert_eq!(found[1].provider, "openai");
        assert_eq!(found[1].env_var, "OPENAI_API_KEY");
        assert_eq!(found[1].masked_preview, "sk-p••••0xyz");
        assert_eq!(found[2].provider, "openrouter");
        assert_eq!(found[2].env_var, "OPENROUTER_API_KEY");
        assert_eq!(found[2].masked_preview, "••••");

        let fallback = map_env(&[("GOOGLE_API_KEY", "  AIzaOnlyGoogleKey123  ")]);
        let found_fb = detect_provider_env_keys(&fallback);
        assert_eq!(found_fb.len(), 1);
        assert_eq!(found_fb[0].provider, "gemini");
        assert_eq!(found_fb[0].env_var, "GOOGLE_API_KEY");
        assert_eq!(found_fb[0].masked_preview, "AIza••••y123");

        let medium = map_env(&[("OPENAI_API_KEY", "sk-12345")]);
        let found_med = detect_provider_env_keys(&medium);
        assert_eq!(found_med[0].masked_preview, "sk••••");

        let blank = map_env(&[("GEMINI_API_KEY", "   "), ("OPENAI_API_KEY", "")]);
        assert!(detect_provider_env_keys(&blank).is_empty());
    }

    #[test]
    fn is_allowed_provider_env_var_rejects_arbitrary_or_mismatched_vars() {
        assert!(is_allowed_provider_env_var("gemini", "GEMINI_API_KEY"));
        assert!(is_allowed_provider_env_var("gemini", "GOOGLE_API_KEY"));
        assert!(is_allowed_provider_env_var(
            "gemini",
            "ESCUREL_EMBEDDING_GEMINI_API_KEY"
        ));
        assert!(is_allowed_provider_env_var("openai", "OPENAI_API_KEY"));
        assert!(is_allowed_provider_env_var(
            "openai",
            "ESCUREL_EMBEDDING_OPENAI_API_KEY"
        ));
        assert!(is_allowed_provider_env_var(
            "openrouter",
            "OPENROUTER_API_KEY"
        ));

        assert!(!is_allowed_provider_env_var("gemini", "OPENAI_API_KEY"));
        assert!(!is_allowed_provider_env_var("openai", "GEMINI_API_KEY"));
        assert!(!is_allowed_provider_env_var("gemini", "PATH"));
        assert!(!is_allowed_provider_env_var("openrouter", "HOME"));
        assert!(!is_allowed_provider_env_var("zero", "GEMINI_API_KEY"));
    }

    // --- call_local_mcp (RED tests) ---

    fn write_test_token_0600(path: &Path, token: &str) {
        std::fs::write(path, token).expect("write token");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))
                .expect("chmod 0600");
        }
    }

    fn write_test_server_lock(data_dir: &Path, url: &str) {
        let lock_body = serde_json::json!({
            "pid": std::process::id(),
            "url": url,
            "workspaces": ["personal", "acme-team"],
            "started_at": "2026-12-20T00:00:00Z"
        });
        std::fs::write(
            data_dir.join("server.lock"),
            serde_json::to_string(&lock_body).unwrap(),
        )
        .expect("write server.lock");
    }

    fn spawn_mock_mcp_server(
        response_bytes: Vec<u8>,
    ) -> (
        String,
        std::sync::mpsc::Receiver<String>,
        std::thread::JoinHandle<()>,
    ) {
        use std::io::BufRead as _;
        use std::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock mcp");
        let port = listener.local_addr().unwrap().port();
        let (tx, rx) = std::sync::mpsc::channel();
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept");
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut reader = std::io::BufReader::new(stream.try_clone().unwrap());
            let mut raw = String::new();
            let mut content_length = 0usize;
            loop {
                let mut line = String::new();
                let n = reader.read_line(&mut line).expect("read header");
                if n == 0 || line == "\r\n" || line == "\n" {
                    raw.push_str(&line);
                    break;
                }
                if let Some((k, v)) = line.split_once(':')
                    && k.trim().eq_ignore_ascii_case("content-length")
                {
                    content_length = v.trim().parse().unwrap_or(0);
                }
                raw.push_str(&line);
            }
            let mut body = vec![0u8; content_length];
            if content_length > 0 {
                reader.read_exact(&mut body).expect("read body");
                raw.push_str(&String::from_utf8_lossy(&body));
            }
            let _ = tx.send(raw);
            let _ = stream.write_all(&response_bytes);
            let _ = stream.flush();
        });
        (format!("http://127.0.0.1:{port}"), rx, handle)
    }

    #[test]
    fn validate_workspace_name_accepts_safe_and_rejects_traversal() {
        assert!(validate_workspace_name("personal").is_ok());
        assert!(validate_workspace_name("acme-team").is_ok());
        assert!(validate_workspace_name("ws_1").is_ok());

        for bad in [
            "", " ", "../etc", "foo/bar", "..", "a\\b", "ws?x=1", "a%2fb",
        ] {
            assert!(
                validate_workspace_name(bad).is_err(),
                "expected workspace {bad:?} to be rejected"
            );
        }
    }

    #[test]
    fn call_local_mcp_rejects_non_loopback_and_non_http_urls() {
        let dir = TempDir::new().unwrap();
        let token_path = dir.path().join("token");
        write_test_token_0600(&token_path, "super-secret-token-xyz\n");

        for bad_url in [
            "https://evil.example.com",
            "http://evil.example.com:8080",
            "http://10.0.0.1:8080",
            "http://localhost@evil.example.com:8080",
        ] {
            write_test_server_lock(dir.path(), bad_url);
            let err = call_local_mcp(
                dir.path(),
                Some(&token_path),
                Some("personal"),
                "tools/list",
                None,
            )
            .expect_err("expected non-loopback URL to be rejected");
            assert!(
                !err.message.contains("super-secret-token-xyz"),
                "error leaked bearer token: {err}"
            );
        }
    }

    #[test]
    fn call_local_mcp_roundtrips_json_with_bearer_token_and_unpacks_result() {
        let dir = TempDir::new().unwrap();
        let token = "tok_test_991122334455";
        let token_path = dir.path().join("token");
        write_test_token_0600(&token_path, &format!("{token}\n"));

        let rpc_resp = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "result": {
                "structuredContent": { "skills": [{ "id": "vendor" }] }
            }
        });
        let resp_body = serde_json::to_string(&rpc_resp).unwrap();
        let raw_resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            resp_body.len(),
            resp_body
        );
        let (url, rx, handle) = spawn_mock_mcp_server(raw_resp.into_bytes());
        write_test_server_lock(dir.path(), &url);

        let result = call_local_mcp(
            dir.path(),
            Some(&token_path),
            Some("personal"),
            "tools/call",
            Some(serde_json::json!({ "name": "list_skills", "arguments": {} })),
        )
        .expect("mcp roundtrip succeeds");

        handle.join().unwrap();
        let req = rx.recv().unwrap();
        assert!(
            req.starts_with("POST /w/personal/mcp HTTP/1.1\r\n"),
            "unexpected request line: {req}"
        );
        assert!(
            req.to_ascii_lowercase()
                .contains(&format!("authorization: bearer {token}")),
            "missing bearer header in request: {req}"
        );
        assert!(
            req.contains("\"method\":\"tools/call\""),
            "missing jsonrpc method: {req}"
        );
        assert_eq!(
            result,
            serde_json::json!({ "structuredContent": { "skills": [{ "id": "vendor" }] } })
        );
    }

    #[test]
    fn call_local_mcp_handles_none_workspace_and_chunked_sse_response() {
        let dir = TempDir::new().unwrap();
        let token = "tok_sse_778899";
        let token_path = dir.path().join("token");
        write_test_token_0600(&token_path, token);

        let sse_event = "event: message\r\ndata: {\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"tools\":[{\"name\":\"whoami\"}]}}\r\n\r\n";
        let chunk = format!("{:x}\r\n{}\r\n0\r\n\r\n", sse_event.len(), sse_event);
        let raw_resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{chunk}"
        );
        let (url, rx, handle) = spawn_mock_mcp_server(raw_resp.into_bytes());
        write_test_server_lock(dir.path(), &url);

        let result = call_local_mcp(dir.path(), Some(&token_path), None, "tools/list", None)
            .expect("chunked SSE roundtrip succeeds");

        handle.join().unwrap();
        let req = rx.recv().unwrap();
        assert!(
            req.starts_with("POST /mcp HTTP/1.1\r\n"),
            "expected /mcp path when workspace is None: {req}"
        );
        assert_eq!(
            result,
            serde_json::json!({ "tools": [{ "name": "whoami" }] })
        );
    }

    #[test]
    fn call_local_mcp_propagates_errors_and_redacts_bearer_token() {
        let dir = TempDir::new().unwrap();
        let token = "tok_secret_redact_me";
        let token_path = dir.path().join("token");
        write_test_token_0600(&token_path, token);

        // JSON-RPC error echoing the token
        let rpc_err = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "error": {
                "code": -32001,
                "message": format!("bad token {token}")
            }
        });
        let err_body = serde_json::to_string(&rpc_err).unwrap();
        let raw_resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            err_body.len(),
            err_body
        );
        let (url, _rx, handle) = spawn_mock_mcp_server(raw_resp.into_bytes());
        write_test_server_lock(dir.path(), &url);

        let err = call_local_mcp(
            dir.path(),
            Some(&token_path),
            Some("acme-team"),
            "tools/list",
            None,
        )
        .expect_err("expected json-rpc error");
        handle.join().unwrap();
        assert!(err.message.contains("-32001"), "missing error code: {err}");
        assert!(
            !err.message.contains(token),
            "token leaked in json-rpc error: {err}"
        );

        // HTTP 401 echoing the token
        let http_err_body = format!("unauthorized: {token}");
        let raw_401 = format!(
            "HTTP/1.1 401 Unauthorized\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            http_err_body.len(),
            http_err_body
        );
        let (url2, _rx2, handle2) = spawn_mock_mcp_server(raw_401.into_bytes());
        write_test_server_lock(dir.path(), &url2);

        let err2 = call_local_mcp(
            dir.path(),
            Some(&token_path),
            Some("acme-team"),
            "tools/list",
            None,
        )
        .expect_err("expected http 401 error");
        handle2.join().unwrap();
        assert!(err2.message.contains("401"), "missing status code: {err2}");
        assert!(
            !err2.message.contains(token),
            "token leaked in http error: {err2}"
        );
    }

    // --- Phase 2B: Remote gateways & unified MCP routing (RED tests) ---

    #[test]
    fn validate_remote_gateway_url_accepts_https_and_loopback_http_only() {
        assert!(validate_remote_gateway_url("https://escurel.team.internal").is_ok());
        assert!(validate_remote_gateway_url("https://escurel.team.internal:8443/api").is_ok());
        assert!(validate_remote_gateway_url("http://127.0.0.1:18420").is_ok());
        assert!(validate_remote_gateway_url("http://localhost:8080").is_ok());
        assert!(validate_remote_gateway_url("http://[::1]:18420").is_ok());

        for bad in [
            "",
            "   ",
            "http://evil.example.com",
            "http://10.0.0.5:8080",
            "https://user@escurel.team.internal",
            "https://user:pass@escurel.team.internal",
            "http://localhost@evil.example.com:8080",
            "https://escurel.team.internal/has space",
            "https://escurel.team.internal/\nbad",
            "ftp://escurel.team.internal",
            "escurel.team.internal",
            "https://escurel.team.internal?x=1",
            "https://escurel.team.internal#frag",
        ] {
            assert!(
                validate_remote_gateway_url(bad).is_err(),
                "expected remote URL {bad:?} to be rejected"
            );
        }
    }

    #[test]
    fn remote_gateway_config_saves_loads_0600_and_hides_token_in_metadata() {
        let dir = TempDir::new().unwrap();
        let data_dir = dir.path().join("app-data");
        let token_file = dir.path().join("team.token");
        write_test_token_0600(&token_file, "tok_team_secret_never_expose\n");

        // Initially empty config.
        let empty = load_remote_gateways(&data_dir).unwrap();
        assert!(empty.is_empty());

        let profile = RemoteGatewayProfile {
            name: "acme-org".to_owned(),
            url: "https://escurel.team.internal".to_owned(),
            workspace: Some("ops".to_owned()),
            token_file: Some(token_file.to_string_lossy().into_owned()),
        };
        let saved = upsert_remote_gateway(&data_dir, profile).expect("save remote gateway");
        assert_eq!(saved.len(), 1);
        assert_eq!(saved[0].name, "acme-org");

        let cfg_path = remote_gateways_config_path(&data_dir);
        assert!(cfg_path.is_file());
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&cfg_path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "remote_gateways.json must be 0600");
        }

        // Raw file must NOT contain the token string.
        let raw_json = std::fs::read_to_string(&cfg_path).unwrap();
        assert!(!raw_json.contains("tok_team_secret_never_expose"));

        // Metadata conversion MUST NOT contain token_file contents or path secret.
        let meta = saved[0].to_metadata();
        let meta_json = serde_json::to_string(&meta).unwrap();
        assert_eq!(meta.name, "acme-org");
        assert_eq!(meta.url, "https://escurel.team.internal");
        assert_eq!(meta.workspace.as_deref(), Some("ops"));
        assert!(meta.has_token_file);
        assert!(!meta_json.contains("tok_team_secret_never_expose"));
        assert!(!meta_json.contains("\"token_file\""));
        assert!(!meta_json.contains("team.token"));

        // Round-trip reload & remove.
        let loaded = load_remote_gateways(&data_dir).unwrap();
        assert_eq!(loaded, saved);
        let after_remove = remove_remote_gateway(&data_dir, "acme-org").unwrap();
        assert!(after_remove.is_empty());
        assert!(load_remote_gateways(&data_dir).unwrap().is_empty());

        // Rejects invalid URL or name.
        assert!(
            upsert_remote_gateway(
                &data_dir,
                RemoteGatewayProfile {
                    name: "bad-http".to_owned(),
                    url: "http://evil.example.com".to_owned(),
                    workspace: None,
                    token_file: None,
                },
            )
            .is_err()
        );
        assert!(
            upsert_remote_gateway(
                &data_dir,
                RemoteGatewayProfile {
                    name: "../bad".to_owned(),
                    url: "https://escurel.team.internal".to_owned(),
                    workspace: None,
                    token_file: None,
                },
            )
            .is_err()
        );
    }

    #[test]
    fn call_mcp_for_target_routes_remote_loopback_with_bearer_and_redacts_errors() {
        let dir = TempDir::new().unwrap();
        let data_dir = dir.path().join("app-data");
        let token = "tok_remote_loopback_445566";
        let token_file = dir.path().join("remote.token");
        write_test_token_0600(&token_file, &format!("{token}\n"));

        // 1. /w/<ws>/mcp roundtrip
        let rpc_resp = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "result": {
                "structuredContent": { "subject": "admin@team", "is_admin": true }
            }
        });
        let resp_body = serde_json::to_string(&rpc_resp).unwrap();
        let raw_resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            resp_body.len(),
            resp_body
        );
        let (url, rx, handle) = spawn_mock_mcp_server(raw_resp.into_bytes());
        let remote_target = GatewayTarget::Remote(RemoteGatewayProfile {
            name: "team-dev".to_owned(),
            url: url.clone(),
            workspace: Some("ops".to_owned()),
            token_file: Some(token_file.to_string_lossy().into_owned()),
        });

        let result = call_mcp_for_target(
            &data_dir,
            None,
            &remote_target,
            None,
            "tools/call",
            Some(serde_json::json!({ "name": "whoami", "arguments": {} })),
        )
        .expect("remote loopback mcp succeeds");
        handle.join().unwrap();

        let req = rx.recv().unwrap();
        assert!(
            req.starts_with("POST /w/ops/mcp HTTP/1.1\r\n"),
            "unexpected path in request: {req}"
        );
        assert!(
            req.to_ascii_lowercase()
                .contains(&format!("authorization: bearer {token}")),
            "missing bearer header in request: {req}"
        );
        assert_eq!(
            result,
            serde_json::json!({ "structuredContent": { "subject": "admin@team", "is_admin": true } })
        );

        // 2. Fallback to /mcp when no workspace is specified on profile or call
        let raw_resp2 = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            resp_body.len(),
            resp_body
        );
        let (url2, rx2, handle2) = spawn_mock_mcp_server(raw_resp2.into_bytes());
        let root_target = GatewayTarget::Remote(RemoteGatewayProfile {
            name: "team-root".to_owned(),
            url: url2,
            workspace: None,
            token_file: Some(token_file.to_string_lossy().into_owned()),
        });
        call_mcp_for_target(&data_dir, None, &root_target, None, "tools/list", None)
            .expect("remote /mcp succeeds");
        handle2.join().unwrap();
        let req2 = rx2.recv().unwrap();
        assert!(
            req2.starts_with("POST /mcp HTTP/1.1\r\n"),
            "expected /mcp path: {req2}"
        );

        // 3. Redacts bearer token on remote HTTP error
        let err_body = format!("denied for {token}");
        let raw_err = format!(
            "HTTP/1.1 403 Forbidden\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            err_body.len(),
            err_body
        );
        let (url3, _rx3, handle3) = spawn_mock_mcp_server(raw_err.into_bytes());
        let err_target = GatewayTarget::Remote(RemoteGatewayProfile {
            name: "team-err".to_owned(),
            url: url3,
            workspace: Some("ops".to_owned()),
            token_file: Some(token_file.to_string_lossy().into_owned()),
        });
        let err = call_mcp_for_target(&data_dir, None, &err_target, None, "tools/list", None)
            .expect_err("expected 403 error");
        handle3.join().unwrap();
        assert!(err.message.contains("403"));
        assert!(
            !err.message.contains(token),
            "token leaked in remote error: {err}"
        );
    }

    #[test]
    fn compute_live_digest_changes_on_event_or_draft_updates_and_ignores_errors() {
        let e1 = serde_json::json!({ "events": [{ "event_id": "evt-1", "status": "running" }] });
        let e2 = serde_json::json!({ "events": [{ "event_id": "evt-1", "status": "succeeded" }] });
        let d1 = serde_json::json!({ "drafts": [{ "id": "drf-1" }] });
        let d2 = serde_json::json!({ "drafts": [{ "id": "drf-1" }, { "id": "drf-2" }] });

        let a = compute_live_digest(Some(&e1), Some(&d1));
        let b = compute_live_digest(Some(&e1), Some(&d1));
        let c = compute_live_digest(Some(&e2), Some(&d1));
        let d = compute_live_digest(Some(&e1), Some(&d2));

        assert_eq!(a, b);
        assert_ne!(a, c);
        assert_ne!(a, d);
        assert_eq!(compute_live_digest(None, None), None);
    }

    #[test]
    fn resolve_target_id_supports_local_and_remote_profiles() {
        let profiles = vec![RemoteGatewayProfile {
            name: "acme".to_owned(),
            url: "https://escurel.team.internal".to_owned(),
            workspace: Some("ops".to_owned()),
            token_file: None,
        }];
        assert_eq!(
            resolve_gateway_target("local", &profiles).unwrap(),
            GatewayTarget::Local
        );
        assert_eq!(
            resolve_gateway_target("remote:acme", &profiles).unwrap(),
            GatewayTarget::Remote(profiles[0].clone())
        );
        assert_eq!(
            resolve_gateway_target("acme", &profiles).unwrap(),
            GatewayTarget::Remote(profiles[0].clone())
        );
        assert!(resolve_gateway_target("remote:missing", &profiles).is_err());
    }

    #[test]
    fn normalize_remote_mcp_url_avoids_double_mcp_suffix_and_uses_pure_rust_http_client() {
        let (base1, suf1) =
            normalize_remote_base_and_suffix("https://team.example/mcp", None).unwrap();
        assert_eq!(format!("{base1}{suf1}"), "https://team.example/mcp");

        let (base2, suf2) =
            normalize_remote_base_and_suffix("https://team.example/mcp", Some("ops")).unwrap();
        assert_eq!(format!("{base2}{suf2}"), "https://team.example/w/ops/mcp");

        let (base3, suf3) =
            normalize_remote_base_and_suffix("https://team.example/api", Some("ops")).unwrap();
        assert_eq!(
            format!("{base3}{suf3}"),
            "https://team.example/api/w/ops/mcp"
        );

        // Loopback round-trip through pure-Rust EscurelHttpClient preserves bearer and code.
        let dir = TempDir::new().unwrap();
        let data_dir = dir.path().join("app-data");
        let rpc_resp = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "result": { "tools": [] }
        });
        let resp_body = serde_json::to_string(&rpc_resp).unwrap();
        let raw_resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            resp_body.len(),
            resp_body
        );
        let (url, rx, handle) = spawn_mock_mcp_server(raw_resp.into_bytes());
        send_http_mcp_post(
            &url,
            Some("ops"),
            Some("tok_pure_rust"),
            &serde_json::json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} }),
        )
        .expect("pure-Rust HTTP MCP call succeeds");
        handle.join().unwrap();
        let req = rx.recv().unwrap();
        assert!(
            req.starts_with("POST /w/ops/mcp HTTP/1.1\r\n"),
            "got: {req}"
        );
        assert!(
            req.to_ascii_lowercase()
                .contains("authorization: bearer tok_pure_rust")
        );

        // Trailing /mcp on profile URL must NOT send /mcp/mcp.
        let resp_body2 = serde_json::to_string(&rpc_resp).unwrap();
        let raw_resp2 = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            resp_body2.len(),
            resp_body2
        );
        let (url2, rx2, handle2) = spawn_mock_mcp_server(raw_resp2.into_bytes());
        let target = GatewayTarget::Remote(RemoteGatewayProfile {
            name: "trailing-mcp".to_owned(),
            url: format!("{url2}/mcp"),
            workspace: None,
            token_file: None,
        });
        call_mcp_for_target(&data_dir, None, &target, None, "tools/list", None)
            .expect("trailing /mcp roundtrip succeeds");
        handle2.join().unwrap();
        let req2 = rx2.recv().unwrap();
        assert!(
            req2.starts_with("POST /mcp HTTP/1.1\r\n"),
            "double /mcp appended: {req2}"
        );

        // Error code and token redaction survive HttpMcpError -> McpCallError conversion.
        let err_rpc = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "error": {
                "code": -32001,
                "message": "bad secret tok_redact_me",
                "data": { "code": "transcript_absent" }
            }
        });
        let err_body = serde_json::to_string(&err_rpc).unwrap();
        let raw_err = format!(
            "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
            err_body.len(),
            err_body
        );
        let (url3, _rx3, handle3) = spawn_mock_mcp_server(raw_err.into_bytes());
        let err = send_http_mcp_post(
            &url3,
            None,
            Some("tok_redact_me"),
            &serde_json::json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} }),
        )
        .expect_err("expected RPC error");
        handle3.join().unwrap();
        assert_eq!(err.code.as_deref(), Some("transcript_absent"));
        assert!(!err.message.contains("tok_redact_me"));
        assert!(err.message.contains("[REDACTED]"));
    }

    #[test]
    fn http_capture_sender_routes_text_and_blob_for_local_and_remote() {
        use crate::outbox::{CaptureSender, OutboxItem, OutboxKind};

        let dir = TempDir::new().unwrap();
        let data_dir = dir.path().join("app-data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let token_path = data_dir.join("token");
        std::fs::write(&token_path, "local_secret_tok\n").unwrap();

        let text_resp_body = serde_json::to_string(&serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "result": { "event_id": "evt-text-1" }
        }))
        .unwrap();
        let (local_url, rx_local, h_local) = spawn_mock_mcp_server(
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                text_resp_body.len(),
                text_resp_body
            )
            .into_bytes(),
        );
        std::fs::write(
            data_dir.join("server.lock"),
            format!("{{\"url\":\"{local_url}\"}}\n"),
        )
        .unwrap();

        let sender = HttpCaptureSender::new(data_dir.clone(), None, "local".to_owned());
        let text_item = OutboxItem {
            event_id: "evt-text-1".to_owned(),
            workspace: Some("personal".to_owned()),
            target_id: None,
            kind: OutboxKind::Text,
            mime: Some("text/markdown".to_owned()),
            title: Some("Quick Note".to_owned()),
            body: Some("captured body".to_owned()),
            filename: None,
            blob_path: None,
            label_skill: Some("notes".to_owned()),
            conversation: Some("conv-9".to_owned()),
            created_at_ms: 1_700_000_000_000,
            attempts: 0,
            last_error: None,
            delivery_state: crate::outbox::DeliveryState::SavedLocal,
            index_state: None,
            action_label: None,
            blob_size_bytes: 0,
            content_sha256: None,
        };
        sender.send_text(&text_item).expect("local text capture");
        h_local.join().unwrap();
        let req = rx_local.recv().unwrap();
        assert!(req.starts_with("POST /w/personal/mcp HTTP/1.1\r\n"));
        assert!(req.contains("capture_event"));
        assert!(req.contains("evt-text-1"));
        assert!(req.contains("captured body"));
        assert!(req.contains("conv-9"));
        assert!(req.to_ascii_lowercase().contains("bearer local_secret_tok"));

        // When label_skill is omitted/blank, default to "note" so capture_event never rejects with -32602.
        let default_resp_body = serde_json::to_string(&serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "result": { "event_id": "evt-text-default" }
        }))
        .unwrap();
        let (default_url, rx_default, h_default) = spawn_mock_mcp_server(
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                default_resp_body.len(),
                default_resp_body
            )
            .into_bytes(),
        );
        std::fs::write(
            data_dir.join("server.lock"),
            format!("{{\"url\":\"{default_url}\"}}\n"),
        )
        .unwrap();
        let blank_skill_item = OutboxItem {
            event_id: "evt-text-default".to_owned(),
            label_skill: None,
            ..text_item.clone()
        };
        sender
            .send_text(&blank_skill_item)
            .expect("blank label_skill defaults to note");
        h_default.join().unwrap();
        let default_req = rx_default.recv().unwrap();
        assert!(default_req.contains("\"label_skill\":\"note\""));

        // Remote blob upload routes to POST /w/<ws>/ingest/upload JSON contract.
        let blob_resp_body = serde_json::to_string(&serde_json::json!({
            "event_id": "evt-blob-1",
            "ok": true
        }))
        .unwrap();
        let (remote_url, rx_remote, h_remote) = spawn_mock_mcp_server(
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                blob_resp_body.len(),
                blob_resp_body
            )
            .into_bytes(),
        );
        let pair = crate::profiles::PairUri {
            url: remote_url.clone(),
            workspace: "team".to_owned(),
            code: "one_time_code_secret".to_owned(),
            expires_at_unix: Some(4_102_444_800),
            label: "Phone Profile".to_owned(),
            pairing_id: Some("t1".to_owned()),
            owner_key_thumbprint: None,
        };
        let (active_id, ws, meta) = save_paired_gateway_profile(&data_dir, &pair, "rem_tok_secret")
            .expect("save paired profile");
        assert_eq!(active_id, "remote:phone-profile");
        assert_eq!(ws, "team");
        assert_eq!(meta.len(), 1);
        let meta_json = serde_json::to_string(&meta).unwrap();
        assert!(!meta_json.contains("rem_tok_secret"));

        // Pairing a different destination with the same label MUST NOT overwrite the first profile or hijack its outbox.
        let colliding = crate::profiles::PairUri {
            url: "https://other.example.com".to_owned(),
            workspace: "team".to_owned(),
            code: "other_code".to_owned(),
            expires_at_unix: Some(4_102_444_800),
            label: "Phone Profile".to_owned(),
            pairing_id: Some("t2".to_owned()),
            owner_key_thumbprint: None,
        };
        let (coll_id, _coll_ws, coll_meta) =
            save_paired_gateway_profile(&data_dir, &colliding, "other_tok_secret")
                .expect("colliding label disambiguated");
        assert_ne!(coll_id, active_id);
        assert_eq!(coll_meta.len(), 2);
        assert!(
            coll_meta
                .iter()
                .any(|m| m.name == "phone-profile" && m.url == remote_url),
            "original profile must remain untouched"
        );
        assert!(
            coll_meta
                .iter()
                .any(|m| m.name != "phone-profile" && m.url == "https://other.example.com"),
            "new destination must get its own profile entry"
        );

        // Corrupt remote_gateways.json must fail closed instead of overwriting existing profiles/tokens.
        let corrupt_dir = TempDir::new().unwrap();
        std::fs::write(corrupt_dir.path().join("remote_gateways.json"), "{bad json").unwrap();
        assert!(save_paired_gateway_profile(corrupt_dir.path(), &pair, "tok").is_err());

        // upsert_remote_gateway / remove_remote_gateway for gateway B must preserve
        // gateway A's pinned owner signing keys and refresh_supported flag!
        let p_dir = TempDir::new().unwrap();
        let pair_a = crate::profiles::PairUri {
            url: "https://laptop-a.example.com".to_owned(),
            workspace: "work".to_owned(),
            code: "code-a".to_owned(),
            expires_at_unix: Some(4_102_444_800),
            label: "laptop-a".to_owned(),
            pairing_id: Some("dev-a".to_owned()),
            owner_key_thumbprint: None,
        };
        let ex_a = crate::http_client::PairingExchangeResponse {
            id: Some("dev-a".to_owned()),
            label: Some("laptop-a".to_owned()),
            workspace: "work".to_owned(),
            role: "device".to_owned(),
            expires_at_unix: 4_102_444_800,
            token: "tok-a".to_owned(),
            refresh_supported: true,
            owner_node: Some("node-a".to_owned()),
            owner_signing_pubkey_b64: Some("sig-pub-a".to_owned()),
            hpke_public_key_b64: Some("hpke-pub-a".to_owned()),
            hpke_thumbprint: Some("thumb-a".to_owned()),
        };
        save_paired_gateway_profile_with_exchange(p_dir.path(), &pair_a, &ex_a).unwrap();
        upsert_remote_gateway(
            p_dir.path(),
            RemoteGatewayProfile {
                name: "gw-b".to_owned(),
                url: "https://gw-b.example.com".to_owned(),
                workspace: Some("team".to_owned()),
                token_file: None,
            },
        )
        .unwrap();
        remove_remote_gateway(p_dir.path(), "gw-b").unwrap();
        let loaded = crate::profiles::ProfileStore::new(p_dir.path().to_path_buf())
            .load()
            .unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(
            loaded[0].owner_signing_pubkey_b64.as_deref(),
            Some("sig-pub-a")
        );
        assert_eq!(loaded[0].owner_node.as_deref(), Some("node-a"));
        assert!(loaded[0].refresh_supported);

        // Bare target name (without "remote:" prefix) still resolves pinned target & "work" workspace!
        let bare_sender =
            HttpCaptureSender::new(p_dir.path().to_path_buf(), None, "laptop-a".to_owned());
        let bare_item = OutboxItem {
            event_id: "evt-bare".to_owned(),
            workspace: None,
            target_id: None,
            kind: OutboxKind::Text,
            mime: None,
            title: None,
            body: Some("hi".to_owned()),
            filename: None,
            blob_path: None,
            label_skill: None,
            conversation: None,
            created_at_ms: 0,
            attempts: 0,
            last_error: None,
            delivery_state: crate::outbox::DeliveryState::SavedLocal,
            index_state: None,
            action_label: None,
            blob_size_bytes: 2,
            content_sha256: None,
        };
        let pinned = match bare_sender
            .pinned_target(&bare_item)
            .expect("bare name lookup must succeed")
        {
            crate::outbox::PinPolicy::Pinned(p) => p,
            other => panic!("expected Pinned policy, got {other:?}"),
        };
        assert_eq!(pinned.owner_node, "node-a");
        assert_eq!(pinned.signing_pubkey_b64, "sig-pub-a");
        assert_eq!(pinned.expected_workspace, "work");

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(data_dir.join("tokens/phone-profile.token"))
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }

        let remote_sender = HttpCaptureSender::new(data_dir, None, active_id);
        let blob_item = OutboxItem {
            event_id: "evt-blob-1".to_owned(),
            workspace: Some("team".to_owned()),
            target_id: None,
            kind: OutboxKind::Blob,
            mime: Some("image/png".to_owned()),
            title: Some("Whiteboard".to_owned()),
            body: None,
            filename: Some("../evil/shot.png".to_owned()),
            blob_path: Some("/secret/local/path.bin".to_owned()),
            label_skill: Some("photos".to_owned()),
            conversation: None,
            created_at_ms: 1_700_000_000_001,
            attempts: 1,
            last_error: Some("offline".to_owned()),
            delivery_state: crate::outbox::DeliveryState::SavedLocal,
            index_state: None,
            action_label: None,
            blob_size_bytes: 0,
            content_sha256: None,
        };
        let summary = OutboxSummary::from_item(&blob_item);
        let summary_json = serde_json::to_string(&summary).unwrap();
        assert!(!summary_json.contains("/secret/local/path.bin"));
        assert_eq!(summary.status, "failed");
        assert_eq!(summary.title, "Whiteboard");

        remote_sender
            .send_blob(&blob_item, b"PNGDATA".to_vec())
            .expect("remote blob upload");
        h_remote.join().unwrap();
        let req2 = rx_remote.recv().unwrap();
        assert!(req2.starts_with("POST /w/team/ingest/upload HTTP/1.1\r\n"));
        assert!(req2.to_ascii_lowercase().contains("bearer rem_tok_secret"));
        assert!(req2.contains("\"content_type\":\"image/png\""));
        assert!(req2.contains("\"bytes_b64\":\"UE5HREFUQQ==\""));
        assert!(req2.contains("\"event_id\":\"evt-blob-1\""));
        assert!(req2.contains("\"skill\":\"photos\""));
    }

    #[test]
    fn decode_base64_and_mobile_cli_args_validate_strictly() {
        assert_eq!(decode_base64_bounded("", 10).unwrap(), Vec::<u8>::new());
        assert_eq!(
            decode_base64_bounded("UE5HREFUQQ==", 10).unwrap(),
            b"PNGDATA".to_vec()
        );
        assert_eq!(
            decode_base64_bounded("a GVs\nbG8=", 10).unwrap(),
            b"hello".to_vec()
        );
        assert!(decode_base64_bounded("UE5HREFUQQ==", 3).is_err());
        assert!(decode_base64_bounded("not*valid", 10).is_err());
        assert!(decode_base64_bounded("abc", 10).is_err());
        assert!(decode_base64_bounded("AA==AAAA", 10).is_err());

        assert_eq!(
            build_mobile_status_args(),
            vec!["mobile", "status", "--json"]
        );

        let pair_args =
            build_mobile_pair_args("personal", Some("https://box.ts.net/"), Some("iPhone 16"))
                .unwrap();
        assert_eq!(
            pair_args,
            vec![
                "--workspace",
                "personal",
                "mobile",
                "pair",
                "--url",
                "https://box.ts.net",
                "--label",
                "iPhone 16",
                "--json"
            ]
        );
        assert!(build_mobile_pair_args("../bad", None, None).is_err());
        assert!(build_mobile_pair_args("personal", Some("http://evil.com"), None).is_err());
        assert!(build_mobile_pair_args("personal", None, Some("bad\nlabel")).is_err());

        assert_eq!(
            build_mobile_unpair_args(Some("tok_123"), false).unwrap(),
            vec!["mobile", "unpair", "tok_123", "--json"]
        );
        assert_eq!(
            build_mobile_unpair_args(None, true).unwrap(),
            vec!["mobile", "unpair", "--all", "--json"]
        );
        assert!(build_mobile_unpair_args(Some("tok_123"), true).is_err());
        assert!(build_mobile_unpair_args(None, false).is_err());
        assert!(build_mobile_unpair_args(Some("--all"), false).is_err());
    }

    #[test]
    fn poll_live_digest_sends_label_skill_escurel_run_selector() {
        let dir = TempDir::new().unwrap();
        let data_dir = dir.path().join("app-data");
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = std::sync::mpsc::channel::<String>();

        let handle = std::thread::spawn(move || {
            for _ in 0..3 {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut buf = vec![0u8; 8192];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                tx.send(req).unwrap();
                let body = r#"{"jsonrpc":"2.0","id":1,"result":{"events":[],"drafts":[]}}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
        });

        let target = GatewayTarget::Remote(RemoteGatewayProfile {
            name: "poll-test".to_owned(),
            url: format!("http://{addr}"),
            workspace: None,
            token_file: None,
        });
        let digest = poll_live_digest_for_target(&data_dir, None, &target, None);
        handle.join().unwrap();
        assert!(digest.is_some());

        let events_req = rx.recv().unwrap();
        let body_str = events_req.split("\r\n\r\n").nth(1).unwrap_or("");
        let parsed: Value = serde_json::from_str(body_str).unwrap();
        assert_eq!(parsed["params"]["name"], "list_events");
        assert_eq!(parsed["params"]["arguments"]["label_skill"], "escurel:run");
        assert_eq!(parsed["params"]["arguments"]["newest_first"], true);
        assert_eq!(parsed["params"]["arguments"]["limit"], 10);
    }

    #[test]
    fn parse_status_json_parses_runner_running_stopped_and_absent() {
        let running_raw = r#"{
            "running": true,
            "stale_lock": false,
            "url": "http://127.0.0.1:18420",
            "pid": 4201,
            "default_workspace": "personal",
            "workspaces": [{"name": "personal", "default": true}],
            "runner": {
                "running": true,
                "stale_lock": false,
                "pid": 4302,
                "url": "http://127.0.0.1:18520",
                "workspace": "personal",
                "default_harness": "claude",
                "allowed_harnesses": ["claude", "codex"],
                "runner_id": "solo:workstation",
                "started_at": "2026-12-21T10:00:00Z",
                "log_file": "/data/escurel/runner.log",
                "ledger_path": "/data/escurel/workspaces/personal/runner-ledger.sqlite",
                "detected_harnesses": [
                    {"name": "claude", "path": "/opt/homebrew/bin/claude"},
                    {"name": "codex", "path": "/usr/local/bin/codex"}
                ]
            }
        }"#;
        let running = parse_status_json(running_raw).unwrap();
        let runner: RunnerStatus = running.runner.expect("runner status present");
        assert!(runner.running);
        assert!(!runner.stale_lock);
        assert_eq!(runner.pid, Some(4302));
        assert_eq!(runner.url.as_deref(), Some("http://127.0.0.1:18520"));
        assert_eq!(runner.workspace.as_deref(), Some("personal"));
        assert_eq!(runner.default_harness.as_deref(), Some("claude"));
        assert_eq!(runner.allowed_harnesses, vec!["claude", "codex"]);
        assert_eq!(runner.runner_id.as_deref(), Some("solo:workstation"));
        assert_eq!(runner.detected_harnesses.len(), 2);
        assert_eq!(runner.detected_harnesses[0].name, "claude");
        assert_eq!(
            runner.detected_harnesses[0].path,
            "/opt/homebrew/bin/claude"
        );

        let stopped_raw = r#"{
            "running": true,
            "stale_lock": false,
            "default_workspace": "personal",
            "workspaces": [{"name": "personal", "default": true}],
            "runner": {
                "running": false,
                "stale_lock": true,
                "pid": null,
                "url": null,
                "workspace": "personal",
                "default_harness": null,
                "allowed_harnesses": [],
                "detected_harnesses": [
                    {"name": "agy", "path": "/Users/me/.local/bin/agy"}
                ]
            }
        }"#;
        let stopped = parse_status_json(stopped_raw).unwrap();
        let stopped_runner = stopped.runner.expect("stopped runner present");
        assert!(!stopped_runner.running);
        assert!(stopped_runner.stale_lock);
        assert_eq!(stopped_runner.pid, None);
        assert_eq!(stopped_runner.detected_harnesses.len(), 1);
        assert_eq!(stopped_runner.detected_harnesses[0].name, "agy");

        let absent_raw = r#"{
            "running": false,
            "stale_lock": false,
            "workspaces": []
        }"#;
        let absent = parse_status_json(absent_raw).unwrap();
        assert!(absent.runner.is_none());
    }

    #[test]
    fn find_runner_binary_macos_prefers_helpers_then_sibling_and_override() {
        let macos_dir = PathBuf::from("/Applications/Escurel.app/Contents/MacOS");
        let helper = PathBuf::from("/Applications/Escurel.app/Contents/Helpers/escurel-runner");
        let sibling = macos_dir.join("escurel-runner");
        let override_bin = PathBuf::from("/custom/bin/escurel-runner");
        let empty_env = |_k: &str| None;

        // 1. Prefers Contents/Helpers/escurel-runner over sibling in Contents/MacOS.
        let found_helper =
            find_runner_binary_for(TargetOs::MacOs, &empty_env, Some(&macos_dir), |p| {
                p == helper || p == sibling
            });
        assert_eq!(found_helper, Some(helper.clone()));

        // 2. Falls back to sibling if Helpers binary is absent.
        let found_sibling =
            find_runner_binary_for(TargetOs::MacOs, &empty_env, Some(&macos_dir), |p| {
                p == sibling
            });
        assert_eq!(found_sibling, Some(sibling));

        // 3. Explicit ESCUREL_RUNNER_BIN overrides Helpers & sibling.
        let override_env = |k: &str| {
            if k == "ESCUREL_RUNNER_BIN" {
                Some("/custom/bin/escurel-runner".to_owned())
            } else {
                None
            }
        };
        let found_override =
            find_runner_binary_for(TargetOs::MacOs, &override_env, Some(&macos_dir), |p| {
                p == helper || p == override_bin
            });
        assert_eq!(found_override, Some(override_bin));
    }

    #[test]
    fn build_runner_start_and_stop_args_and_detect_parser() {
        let start_args = build_runner_start_args(
            Some(" personal "),
            Some("claude"),
            Some(&["claude".to_owned(), " codex ".to_owned(), "".to_owned()]),
        );
        assert_eq!(
            start_args,
            vec![
                "--workspace",
                "personal",
                "runner",
                "up",
                "--json",
                "--harness",
                "claude",
                "--allow-harness",
                "claude,codex",
            ]
        );

        let minimal_start = build_runner_start_args(None, None, Some(&[]));
        assert_eq!(minimal_start, vec!["runner", "up", "--json"]);

        let stop_graceful = build_runner_stop_args(false);
        assert_eq!(stop_graceful, vec!["runner", "down", "--json"]);
        let stop_forced = build_runner_stop_args(true);
        assert_eq!(stop_forced, vec!["runner", "down", "--json", "--force"]);

        let detected = parse_runner_detect_json(
            r#"[{"name":"claude","path":"/usr/local/bin/claude"},{"name":"echo","path":"/bin/echo"}]"#,
        )
        .unwrap();
        assert_eq!(detected.len(), 2);
        assert_eq!(detected[0].name, "claude");
        assert_eq!(detected[1].name, "echo");
    }

    #[test]
    fn parse_status_json_and_builders_support_runner_profile_and_config_cmd() {
        let raw = r#"{
            "running": true,
            "stale_lock": false,
            "default_workspace": "personal",
            "workspaces": [{"name": "personal", "default": true}],
            "runner": {
                "running": true,
                "stale_lock": false,
                "pid": 4302,
                "url": "http://127.0.0.1:18520",
                "workspace": "personal",
                "name": "MacBook Air",
                "hostname": "air.local",
                "default_harness": "claude",
                "allowed_harnesses": ["claude", "codex"],
                "default_model": "opus",
                "default_thinking": "high",
                "allowed_models": ["opus", "sonnet"],
                "labels": ["host:mac", "tier:deep"],
                "exclusive": true,
                "runner_id": "solo:air"
            }
        }"#;
        let parsed = parse_status_json(raw).unwrap();
        let runner = parsed.runner.expect("runner");
        assert_eq!(runner.name.as_deref(), Some("MacBook Air"));
        assert_eq!(runner.hostname.as_deref(), Some("air.local"));
        assert_eq!(runner.default_model.as_deref(), Some("opus"));
        assert_eq!(runner.default_thinking.as_deref(), Some("high"));
        assert_eq!(
            runner.allowed_models,
            Some(vec!["opus".to_owned(), "sonnet".to_owned()])
        );
        assert_eq!(runner.labels, vec!["host:mac", "tier:deep"]);
        assert!(runner.exclusive);

        let profile = RunnerProfileArgs {
            name: Some("MacBook Air".to_owned()),
            harness: Some("claude".to_owned()),
            allowed: Some(vec!["claude".to_owned(), "codex".to_owned()]),
            model: Some("opus".to_owned()),
            thinking: Some("high".to_owned()),
            labels: Some(vec!["host:mac".to_owned(), "tier:deep".to_owned()]),
            exclusive: Some(true),
            allowed_models: Some(vec!["*".to_owned()]),
        };
        assert_eq!(
            build_runner_config_args(&profile),
            vec![
                "runner",
                "config",
                "--json",
                "--name",
                "MacBook Air",
                "--harness",
                "claude",
                "--allow-harness",
                "claude,codex",
                "--model",
                "opus",
                "--thinking",
                "high",
                "--labels",
                "host:mac,tier:deep",
                "--exclusive",
                "--allow-model",
                "*",
            ]
        );

        let clearing = RunnerProfileArgs {
            name: Some(String::new()),
            model: Some(String::new()),
            thinking: Some(String::new()),
            labels: Some(Vec::new()),
            exclusive: Some(false),
            ..Default::default()
        };
        assert_eq!(
            build_runner_config_args(&clearing),
            vec![
                "runner",
                "config",
                "--json",
                "--name",
                "",
                "--model",
                "",
                "--thinking",
                "",
                "--labels",
                "",
                "--no-exclusive",
            ]
        );

        assert_eq!(
            build_runner_start_args_with_profile(Some("personal"), &profile),
            vec![
                "--workspace",
                "personal",
                "runner",
                "up",
                "--json",
                "--harness",
                "claude",
                "--allow-harness",
                "claude,codex",
                "--name",
                "MacBook Air",
                "--model",
                "opus",
                "--thinking",
                "high",
                "--labels",
                "host:mac,tier:deep",
                "--exclusive",
                "--allow-model",
                "*",
            ]
        );
    }

    #[test]
    fn poll_live_digest_includes_list_inbox_and_changes_on_new_inbox_item() {
        let dir = TempDir::new().unwrap();
        let data_dir = dir.path().join("app-data");
        let events = serde_json::json!({"events": []});
        let drafts = serde_json::json!({"drafts": []});
        let inbox_empty = serde_json::json!({"events": []});
        let inbox_one = serde_json::json!({"events": [{"event_id": "evt_inbox_1"}]});

        let d0 = compute_live_digest_with_inbox(Some(&events), Some(&drafts), Some(&inbox_empty));
        let d1 = compute_live_digest_with_inbox(Some(&events), Some(&drafts), Some(&inbox_one));
        assert!(d0.is_some());
        assert_ne!(d0, d1, "digest must change when an inbox item arrives");

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let (tx, rx) = std::sync::mpsc::channel::<String>();

        let handle = std::thread::spawn(move || {
            for idx in 0..3 {
                let (mut stream, _) = listener.accept().unwrap();
                stream
                    .set_read_timeout(Some(Duration::from_secs(5)))
                    .unwrap();
                let mut buf = vec![0u8; 8192];
                let n = stream.read(&mut buf).unwrap_or(0);
                let req = String::from_utf8_lossy(&buf[..n]).into_owned();
                tx.send(req).unwrap();
                let body = if idx == 2 {
                    r#"{"jsonrpc":"2.0","id":1,"result":{"events":[{"event_id":"evt_inbox_1"}]}}"#
                } else {
                    r#"{"jsonrpc":"2.0","id":1,"result":{"events":[],"drafts":[]}}"#
                };
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes());
                let _ = stream.flush();
            }
        });

        let target = GatewayTarget::Remote(RemoteGatewayProfile {
            name: "poll-inbox-test".to_owned(),
            url: format!("http://{addr}"),
            workspace: None,
            token_file: None,
        });
        let digest = poll_live_digest_for_target(&data_dir, None, &target, None);
        handle.join().unwrap();
        assert!(digest.is_some());

        let mut names = Vec::new();
        for _ in 0..3 {
            let req = rx.recv().unwrap();
            let body_str = req.split("\r\n\r\n").nth(1).unwrap_or("");
            let parsed: Value = serde_json::from_str(body_str).unwrap();
            let tool = parsed["params"]["name"].as_str().unwrap_or("").to_owned();
            if tool == "list_inbox" {
                assert_eq!(parsed["params"]["arguments"]["limit"], 10);
            }
            names.push(tool);
        }
        assert_eq!(names, vec!["list_events", "list_drafts", "list_inbox"]);
    }

    #[test]
    fn collect_runtime_details_reports_processes_databases_and_mcp_endpoints() {
        let dir = TempDir::new().unwrap();
        let data_dir = dir.path().join("escurel");
        let ws_dir = data_dir.join("workspaces").join("personal");
        std::fs::create_dir_all(&ws_dir).unwrap();

        let duckdb_path = ws_dir.join("escurel.duckdb");
        let wal_path = ws_dir.join("escurel.duckdb.wal");
        let ledger_path = ws_dir.join("runner-ledger.sqlite");
        let config_path = data_dir.join("config.toml");
        let server_log_path = data_dir.join("server.log");
        let runner_log_path = data_dir.join("runner.log");

        std::fs::write(&duckdb_path, vec![b'd'; 2048]).unwrap();
        std::fs::write(&wal_path, vec![b'w'; 512]).unwrap();
        std::fs::write(&ledger_path, vec![b'l'; 1024]).unwrap();
        std::fs::write(&config_path, "default_workspace = \"personal\"\n").unwrap();
        std::fs::write(&server_log_path, "server boot\n").unwrap();
        std::fs::write(&runner_log_path, "runner boot\n").unwrap();

        let server_lock = serde_json::json!({
            "pid": 4201,
            "url": "http://127.0.0.1:18420",
            "workspaces": ["personal"],
            "started_at": "2026-12-21T09:00:00Z"
        });
        std::fs::write(
            data_dir.join("server.lock"),
            serde_json::to_string(&server_lock).unwrap(),
        )
        .unwrap();

        let status = DaemonStatus {
            state: DaemonState::Running,
            running: true,
            stale_lock: false,
            listen_url: Some("http://127.0.0.1:18420".to_owned()),
            pid: Some(4201),
            active_workspace: Some("personal".to_owned()),
            retrieval_mode: Some("fts_only".to_owned()),
            sync_conflict_count: 0,
            sync_conflict_paths: Vec::new(),
            embedding_provider: Some("zero".to_owned()),
            version: Some("1.0.0".to_owned()),
            config_path: Some(config_path.to_string_lossy().into_owned()),
            data_dir: Some(data_dir.to_string_lossy().into_owned()),
            config_exists: true,
            initialized: true,
            workspaces: vec![WorkspaceSummary {
                name: "personal".to_owned(),
                is_default: true,
                sync_path: Some(
                    dir.path()
                        .join("Escurel/personal")
                        .to_string_lossy()
                        .into_owned(),
                ),
                sync_kind: Some("local".to_owned()),
                pack: Some("personal-kb".to_owned()),
                db_exists: true,
                ready: Some(true),
                retrieval_mode: Some("fts_only".to_owned()),
                sync_conflict_count: 0,
                sync_conflict_paths: Vec::new(),
                ..Default::default()
            }],
            runner: Some(RunnerStatus {
                running: true,
                stale_lock: false,
                pid: Some(4302),
                url: Some("http://127.0.0.1:18520".to_owned()),
                workspace: Some("personal".to_owned()),
                default_harness: Some("claude".to_owned()),
                allowed_harnesses: vec!["claude".to_owned(), "codex".to_owned()],
                runner_id: Some("solo:dev".to_owned()),
                started_at: Some("2026-12-21T09:05:00Z".to_owned()),
                log_file: Some(runner_log_path.to_string_lossy().into_owned()),
                ledger_path: Some(ledger_path.to_string_lossy().into_owned()),
                detected_harnesses: Vec::new(),
                macos_session: None,
                session_warning: None,
                ..Default::default()
            }),
        };

        let server_bin = dir.path().join("escurel");
        let runner_bin = dir.path().join("escurel-runner");
        let details = collect_runtime_details(
            &data_dir,
            Some(&status),
            None,
            Some(&server_bin),
            Some(&runner_bin),
        );

        assert_eq!(details.workspace.as_deref(), Some("personal"));
        assert_eq!(details.processes.len(), 2);

        let srv = &details.processes[0];
        assert_eq!(srv.name, "escurel-server");
        assert!(srv.running);
        assert_eq!(srv.pid, Some(4201));
        assert_eq!(srv.url.as_deref(), Some("http://127.0.0.1:18420"));
        assert_eq!(srv.embedding_provider.as_deref(), Some("zero"));
        assert_eq!(
            srv.binary_path.as_deref(),
            Some(server_bin.to_string_lossy().as_ref())
        );

        let run = &details.processes[1];
        assert_eq!(run.name, "escurel-runner");
        assert!(run.running);
        assert_eq!(run.pid, Some(4302));
        assert_eq!(run.url.as_deref(), Some("http://127.0.0.1:18520"));
        assert_eq!(run.default_harness.as_deref(), Some("claude"));
        assert_eq!(run.allowed_harnesses, vec!["claude", "codex"]);
        assert_eq!(
            run.binary_path.as_deref(),
            Some(runner_bin.to_string_lossy().as_ref())
        );

        let find_db = |expected_path: &Path| {
            details
                .databases
                .iter()
                .find(|d| d.path == expected_path.to_string_lossy())
                .unwrap_or_else(|| panic!("missing database entry for {}", expected_path.display()))
        };
        let db = find_db(&duckdb_path);
        assert!(db.exists);
        assert_eq!(db.bytes, 2048);
        let wal = find_db(&wal_path);
        assert!(wal.exists);
        assert_eq!(wal.bytes, 512);
        let ledger = find_db(&ledger_path);
        assert!(ledger.exists);
        assert_eq!(ledger.bytes, 1024);
        let cfg = find_db(&config_path);
        assert!(cfg.exists);
        assert_eq!(cfg.bytes, "default_workspace = \"personal\"\n".len() as u64);
        let srv_log = find_db(&server_log_path);
        assert!(srv_log.exists);
        assert_eq!(srv_log.bytes, "server boot\n".len() as u64);
        let run_log = find_db(&runner_log_path);
        assert!(run_log.exists);
        assert_eq!(run_log.bytes, "runner boot\n".len() as u64);

        let urls: Vec<&str> = details
            .mcp_endpoints
            .iter()
            .map(|e| e.url.as_str())
            .collect();
        assert!(
            urls.contains(&"http://127.0.0.1:18420/w/personal/mcp"),
            "missing workspace MCP endpoint: {urls:?}"
        );
        assert!(
            urls.contains(&"http://127.0.0.1:18420/w/personal/mcp?profile=personal"),
            "missing personal profile MCP endpoint: {urls:?}"
        );
    }

    #[test]
    fn read_log_tail_strips_ansi_caps_lines_and_redacts_secrets() {
        let dir = TempDir::new().unwrap();
        let data_dir = dir.path().join("escurel");
        std::fs::create_dir_all(&data_dir).unwrap();

        let local_secret = "super-secret-local-bearer-token-998877";
        std::fs::write(data_dir.join("token"), format!("{local_secret}\n")).unwrap();

        let log_lines = [
            "\x1b[32mINFO\x1b[0m line-1 old entry",
            "\x1b[33mWARN\x1b[0m line-2 older entry",
            "\x1b[1;31mERROR\x1b[0m line-3 auth=Bearer eyJhbGciOiJIUzI1NiJ9.secret.sig",
            &format!(
                "\x1b[36mDEBUG\x1b[0m line-4 gemini=AIzaSyDummySecretKey1234567890 openai=sk-proj-abc123456789 openrouter=sk-or-v1-xyz987654321 tok={local_secret}"
            ),
            "INFO line-5 plain newest line",
        ];
        std::fs::write(data_dir.join("server.log"), log_lines.join("\n")).unwrap();

        let resp = read_plain_log_tail(&data_dir, None, "server", Some(3)).unwrap();
        assert_eq!(resp.kind, "server");
        assert!(resp.exists);
        assert!(resp.truncated);
        assert_eq!(resp.total_lines_returned, 3);
        assert!(
            !resp.content.contains("\x1b["),
            "ANSI leaked: {:?}",
            resp.content
        );
        assert!(
            !resp.content.contains("line-1"),
            "line cap failed: {:?}",
            resp.content
        );
        assert!(
            !resp.content.contains("line-2"),
            "line cap failed: {:?}",
            resp.content
        );
        assert!(resp.content.contains("line-3"));
        assert!(resp.content.contains("line-4"));
        assert!(resp.content.contains("line-5"));
        assert!(!resp.content.contains("eyJhbGciOiJIUzI1NiJ9.secret.sig"));
        assert!(!resp.content.contains("AIzaSyDummySecretKey1234567890"));
        assert!(!resp.content.contains("sk-proj-abc123456789"));
        assert!(!resp.content.contains("sk-or-v1-xyz987654321"));
        assert!(!resp.content.contains(local_secret));
        assert!(resp.content.contains("[REDACTED]"));
    }

    #[test]
    fn read_log_tail_rejects_unknown_log_kind() {
        let dir = TempDir::new().unwrap();
        let data_dir = dir.path().join("escurel");
        std::fs::create_dir_all(&data_dir).unwrap();
        std::fs::write(data_dir.join("token"), "secret").unwrap();

        for bad in ["../token", "", "etc", "server.log", "/etc/passwd", "Server"] {
            let err = read_plain_log_tail(&data_dir, None, bad, Some(50));
            assert!(err.is_err(), "expected Err for log kind {bad:?}");
        }
    }

    #[test]
    fn find_server_binary_prefers_override_helpers_and_sibling() {
        let env_empty = |_k: &str| None;
        let macos_dir = PathBuf::from("/Applications/Escurel.app/Contents/MacOS");
        let helper = PathBuf::from("/Applications/Escurel.app/Contents/Helpers/escurel-server");
        let sibling = macos_dir.join("escurel-server");
        let override_bin = PathBuf::from("/custom/bin/escurel-server");

        assert_eq!(
            find_server_binary_for(TargetOs::MacOs, &env_empty, Some(&macos_dir), |p| {
                p == helper || p == sibling
            }),
            Some(helper.clone())
        );
        assert_eq!(
            find_server_binary_for(TargetOs::Linux, &env_empty, Some(&macos_dir), |p| p
                == sibling),
            Some(sibling.clone())
        );
        let env_override = |k: &str| {
            if k == "ESCUREL_SERVER_BIN" {
                Some(override_bin.to_string_lossy().into_owned())
            } else {
                None
            }
        };
        assert_eq!(
            find_server_binary_for(TargetOs::Linux, &env_override, Some(&macos_dir), |p| {
                p == override_bin || p == sibling
            }),
            Some(override_bin)
        );
    }

    #[test]
    fn ensure_echo_harness_detected_adds_builtin_when_binary_or_runner_advertises_echo() {
        let mut detected = vec![DetectedHarness {
            name: "claude".to_owned(),
            path: "/usr/bin/claude".to_owned(),
        }];
        let echo_path = PathBuf::from("/opt/escurel/escurel-echo-harness");
        ensure_echo_harness_detected(&mut detected, None, Some(&echo_path));
        assert!(
            detected
                .iter()
                .any(|h| h.name == "echo" && h.path == echo_path.to_string_lossy())
        );

        let mut detected_from_runner = Vec::new();
        let runner = RunnerStatus {
            running: true,
            allowed_harnesses: vec!["echo".to_owned()],
            ..Default::default()
        };
        ensure_echo_harness_detected(&mut detected_from_runner, Some(&runner), None);
        assert!(
            detected_from_runner
                .iter()
                .any(|h| h.name == "echo" && h.path == "built-in")
        );
    }

    // --- CLI failure text (UI-03) ---

    #[test]
    fn sanitize_cli_failure_decodes_strips_redacts_and_caps() {
        let raw = "{\"error\":\"\\u001b[31mserver did not start\\u001b[0m\\nmore log\\nError: provider rejected sk-abcdefghijklmnop\"}";
        let msg = sanitize_cli_failure(raw);
        assert_eq!(
            msg,
            "server did not start — Error: provider rejected [REDACTED]"
        );

        let nested = sanitize_cli_failure("noise line\n{\"error\":{\"message\":\"port in use\"}}");
        assert_eq!(nested, "port in use");

        let long = sanitize_cli_failure(&"é".repeat(5_000));
        assert_eq!(long.chars().count(), CLI_FAILURE_MAX_CHARS);
        assert!(long.ends_with('…'));

        assert_eq!(
            sanitize_cli_failure("boom\nCaused by:\n    0: address in use"),
            "boom — 0: address in use"
        );
        assert_eq!(
            sanitize_cli_failure(
                "escurel-server exited prematurely (exit 1):\nstarting\n{\"level\":\"ERROR\",\"msg\":\"unknown model\"}"
            ),
            "escurel-server exited prematurely (exit 1): unknown model"
        );
        assert!(!sanitize_cli_failure(" \n ").is_empty());
    }

    #[cfg(unix)]
    fn write_script(path: &Path, body: &str) {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::write(path, body).unwrap();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn failing_cli_returns_a_sanitized_message() {
        let _guard = CLI_SCRIPT_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let tmp = TempDir::new().unwrap();
        let bin = tmp.path().join("escurel");
        write_script(
            &bin,
            "#!/bin/sh\nprintf '{\"error\":\"\\\\u001b[31mcannot start\\\\u001b[0m\\\\nlog line\"}' >&2\nexit 1\n",
        );
        assert_eq!(run_up(&bin).unwrap_err().message, "cannot start");
    }

    // --- Embedding save + restart (UI-04, UI-05) ---

    /// A stand-in CLI: `up` refuses to start while config.toml says "bad".
    #[cfg(unix)]
    fn embedding_fixture(tmp: &TempDir) -> (PathBuf, PathBuf, PathBuf) {
        let bin = tmp.path().join("escurel");
        let config = tmp.path().join("config.toml");
        let calls = tmp.path().join("calls");
        std::fs::write(&config, "provider = \"zero\"\n").unwrap();
        write_script(
            &bin,
            &format!(
                "#!/bin/sh\necho \"$1\" >> '{calls}'\ncase \"$1\" in\n  embedding) echo \"provider = \\\"$4\\\" $6\" > '{config}'; echo '{{\"provider\":\"x\"}}';;\n  up) if grep -q bad '{config}'; then echo 'bad model' >&2; exit 1; fi; echo '{{}}';;\n  *) echo '{{}}';;\nesac\n",
                calls = calls.display(),
                config = config.display()
            ),
        );
        (bin, config, calls)
    }

    #[cfg(unix)]
    fn embedding_change<'a>(
        bin: &'a Path,
        config: &'a Path,
        model: &'a str,
        was_running: bool,
        restart_daemon: bool,
    ) -> EmbeddingChange<'a> {
        EmbeddingChange {
            bin,
            provider: "gemini",
            model: Some(model),
            api_key_file: None,
            config_path: config,
            was_running,
            restart_daemon,
        }
    }

    #[cfg(unix)]
    #[test]
    fn embedding_restart_failure_restores_config_key_and_daemon() {
        let _guard = CLI_SCRIPT_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let tmp = TempDir::new().unwrap();
        let (bin, config, calls) = embedding_fixture(&tmp);
        let key = tmp.path().join("gemini.key");
        std::fs::write(&key, "old").unwrap();
        let new_key = tmp.path().join("new.key");
        let snapshots = vec![
            FileSnapshot::capture(&key).unwrap(),
            FileSnapshot::capture(&new_key).unwrap(),
        ];
        std::fs::write(&key, "new").unwrap();
        std::fs::write(&new_key, "new").unwrap();

        let res = apply_embedding_change(
            &embedding_change(&bin, &config, "bad", true, true),
            snapshots,
        )
        .unwrap();
        assert_eq!(res["saved"], false);
        assert_eq!(res["restarted"], false);
        assert_eq!(res["rolled_back"], true);
        assert_eq!(res["daemon_running"], true);
        assert!(res["error"].as_str().unwrap().contains("bad model"));
        assert_eq!(
            std::fs::read_to_string(&config).unwrap(),
            "provider = \"zero\"\n"
        );
        assert_eq!(std::fs::read_to_string(&key).unwrap(), "old");
        assert!(!new_key.exists());
        assert_eq!(
            std::fs::read_to_string(&calls).unwrap(),
            "embedding\ndown\nup\nup\n"
        );
    }

    #[cfg(unix)]
    #[test]
    fn embedding_save_starts_a_stopped_daemon_without_calling_down() {
        let _guard = CLI_SCRIPT_TEST_LOCK
            .lock()
            .unwrap_or_else(|e| e.into_inner());
        let tmp = TempDir::new().unwrap();
        let (bin, config, calls) = embedding_fixture(&tmp);
        let res = apply_embedding_change(
            &embedding_change(&bin, &config, "good", false, true),
            Vec::new(),
        )
        .unwrap();
        assert_eq!(res["saved"], true);
        assert_eq!(res["restarted"], true);
        assert_eq!(res["rolled_back"], false);
        assert_eq!(std::fs::read_to_string(&calls).unwrap(), "embedding\nup\n");

        // A daemon that was stopped stays stopped after a failed start.
        std::fs::write(&calls, "").unwrap();
        let res = apply_embedding_change(
            &embedding_change(&bin, &config, "bad", false, true),
            Vec::new(),
        )
        .unwrap();
        assert_eq!(res["rolled_back"], true);
        assert_eq!(res["daemon_running"], false);
        assert_eq!(std::fs::read_to_string(&calls).unwrap(), "embedding\nup\n");
    }

    // --- MCP error codes (UI-11) ---

    #[test]
    fn mcp_error_keeps_the_structured_code() {
        let body = r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"no transcript for tok-1","data":{"code":"transcript_absent"}}}"#;
        let err =
            parse_mcp_http_response(200, "application/json", body, Some("tok-1")).unwrap_err();
        assert_eq!(err.code.as_deref(), Some("transcript_absent"));
        assert!(!err.message.contains("tok-1"));
        assert_eq!(
            serde_json::to_value(&err).unwrap()["code"],
            "transcript_absent"
        );
    }

    // --- WebView privileges (UI-37) ---

    #[test]
    fn webview_capabilities_and_csp_are_minimal() {
        let caps: Value =
            serde_json::from_str(include_str!("../capabilities/default.json")).unwrap();
        assert_eq!(caps["permissions"], serde_json::json!(["core:default"]));
        let conf: Value = serde_json::from_str(include_str!("../tauri.conf.json")).unwrap();
        let csp = conf["app"]["security"]["csp"].as_str().unwrap();
        for directive in [
            "object-src 'none'",
            "base-uri 'none'",
            "form-action 'none'",
            "frame-ancestors 'none'",
        ] {
            assert!(csp.contains(directive), "missing {directive}");
        }
        assert!(!csp.contains("unsafe"));
    }

    #[cfg(unix)]
    #[test]
    fn open_path_accepts_only_known_roots() {
        let tmp = TempDir::new().unwrap();
        let root = tmp.path().join("data");
        let outside = tmp.path().join("outside");
        std::fs::create_dir_all(root.join("logs")).unwrap();
        std::fs::create_dir_all(&outside).unwrap();
        std::fs::write(root.join("logs/server.log"), "x").unwrap();
        std::fs::write(outside.join("run.sh"), "x").unwrap();
        std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
        let roots = vec![root.clone()];

        let log = root.join("logs/server.log");
        assert_eq!(resolve_openable_path(&log, &roots).unwrap(), log);
        // A missing file falls back to the closest folder inside the root.
        assert_eq!(
            resolve_openable_path(&root.join("logs/gone.log"), &roots).unwrap(),
            root.join("logs")
        );
        for bad in [
            outside.join("run.sh"),
            root.join("../outside/run.sh"),
            root.join("link/run.sh"),
            PathBuf::from("relative"),
            tmp.path().join("nowhere"),
        ] {
            assert!(
                resolve_openable_path(&bad, &roots).is_err(),
                "{}",
                bad.display()
            );
        }
        assert!(resolve_openable_path(&log, &[PathBuf::from("/")]).is_err());

        assert!(resolve_openable_folder(&root.join("logs"), &roots).is_ok());
        assert!(resolve_openable_folder(&log, &roots).is_err());
        assert!(resolve_openable_folder(&root.join("logs/gone"), &roots).is_err());
    }

    #[cfg(unix)]
    #[test]
    fn run_cli_returns_promptly_when_grandchild_keeps_stdio_open() {
        use std::os::unix::fs::PermissionsExt as _;

        let tmp = TempDir::new().unwrap();
        let script = tmp.path().join("fake-escurel.sh");
        std::fs::write(&script, "#!/bin/sh\nsleep 15 &\necho ok\nexit 0\n").unwrap();
        let mut perms = std::fs::metadata(&script).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script, perms).unwrap();

        let started = std::time::Instant::now();
        let out = run_cli(&script, &[]).unwrap();
        assert_eq!(out, "ok\n");
        assert!(
            started.elapsed() < Duration::from_secs(3),
            "run_cli blocked on grandchild holding stdio open ({:?})",
            started.elapsed()
        );
    }

    // --- Per-KB Sync Configuration, Migration & Health Bridge Tests ---

    #[test]
    fn parse_status_and_readyz_extract_sync_folder_and_health() {
        let status_json = r#"{
            "running": true,
            "pid": 1234,
            "url": "http://127.0.0.1:18420",
            "default_workspace": "personal",
            "config_exists": true,
            "workspaces": [
                {
                    "name": "personal",
                    "default": true,
                    "pack": "personal-kb",
                    "db_exists": true,
                    "sync": {
                        "kind": "gdrive",
                        "folder": "Escurel/personal",
                        "folder_id": "gd-folder-99",
                        "client_id": "google-client-123",
                        "device_name": "MacBook",
                        "sync_secs": 45
                    }
                }
            ]
        }"#;
        let st = parse_status_json(status_json).unwrap();
        assert_eq!(st.workspaces.len(), 1);
        let ws = &st.workspaces[0];
        assert_eq!(ws.sync_kind.as_deref(), Some("gdrive"));
        assert_eq!(ws.sync_folder.as_deref(), Some("Escurel/personal"));
        assert_eq!(ws.sync_folder_id.as_deref(), Some("gd-folder-99"));
        assert_eq!(ws.sync_client_id.as_deref(), Some("google-client-123"));
        assert_eq!(ws.sync_device_name.as_deref(), Some("MacBook"));
        assert_eq!(ws.sync_secs, Some(45));

        let readyz_json = r#"{
            "components": { "semantic_search": true },
            "sync_health": {
                "kind": "gdrive",
                "state": "degraded",
                "target": "Escurel/personal",
                "folder_id": "gd-folder-99",
                "device_name": "MacBook",
                "sync_secs": 45,
                "syncing": false,
                "last_sync_at": "2026-12-26T06:00:00Z",
                "stale": false,
                "auth_state": "ok",
                "synced_count": 42,
                "conflict_count": 1,
                "error_count": 0,
                "conflicts": [
                    {
                        "path": "markdown/instances/note/n1.conflict-mac-123.md",
                        "base_path": "markdown/instances/note/n1.md",
                        "kind": "escurel_conflict",
                        "page_id": "markdown/instances/note/n1.conflict-mac-123.md",
                        "detected_at": "2026-12-26T05:59:00Z"
                    }
                ],
                "errors": [],
                "notices": ["peer_conflicts"],
                "remediation": "Review conflict copy in Explore."
            }
        }"#;
        let rz = parse_readyz_json(readyz_json).unwrap();
        let sh = rz.sync_health.expect("expected sync_health");
        assert_eq!(sh.kind, "gdrive");
        assert_eq!(sh.state, "degraded");
        assert_eq!(sh.folder_id.as_deref(), Some("gd-folder-99"));
        assert_eq!(sh.synced_count, 42);
        assert_eq!(sh.conflict_count, 1);
        assert_eq!(sh.conflicts.len(), 1);
        assert_eq!(
            sh.conflicts[0].page_id.as_deref(),
            Some("markdown/instances/note/n1.conflict-mac-123.md")
        );
        assert_eq!(rz.sync_conflict_count, 1);
        assert_eq!(
            rz.sync_conflict_paths,
            vec!["markdown/instances/note/n1.conflict-mac-123.md"]
        );
    }

    #[test]
    fn sync_cli_arg_builders_match_frozen_contract_and_validate() {
        assert_eq!(
            build_sync_status_args(Some("personal")).unwrap(),
            vec!["--workspace", "personal", "sync", "status", "--json"]
        );
        assert_eq!(
            build_sync_status_args(None).unwrap(),
            vec!["sync", "status", "--json"]
        );
        assert!(build_sync_status_args(Some("../evil")).is_err());

        assert_eq!(
            build_sync_now_args(Some("work"), Some(15000)).unwrap(),
            vec![
                "--workspace",
                "work",
                "sync",
                "now",
                "--timeout-ms",
                "15000",
                "--json"
            ]
        );

        let login_args = build_sync_login_args(&SyncLoginArgs {
            provider: "onedrive".to_owned(),
            workspace: Some("personal".to_owned()),
            client_id: Some("cid-1".to_owned()),
            client_secret_file: None,
            folder: Some("Escurel/personal".to_owned()),
            device_name: Some("MacBook".to_owned()),
            sync_secs: Some(30),
            apply_config: Some(false),
        })
        .unwrap();
        assert_eq!(
            login_args,
            vec![
                "sync",
                "login",
                "onedrive",
                "--workspace",
                "personal",
                "--client-id",
                "cid-1",
                "--folder",
                "Escurel/personal",
                "--device-name",
                "MacBook",
                "--sync-secs",
                "30",
                "--emit-device-code-json"
            ]
        );
        let gd_tmp = tempfile::TempDir::new().unwrap();
        let saved_secret = save_oauth_client_secret_file(
            gd_tmp.path(),
            "personal",
            "gdrive",
            "  gd-secret-xyz \n",
        )
        .unwrap();
        assert_eq!(
            saved_secret,
            gd_tmp
                .path()
                .join("oauth")
                .join("personal-gdrive.client-secret")
        );
        assert_eq!(
            std::fs::read_to_string(&saved_secret).unwrap(),
            "gd-secret-xyz\n"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&saved_secret)
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }
        let gd_args = build_sync_login_args(&SyncLoginArgs {
            provider: "gdrive".to_owned(),
            workspace: Some("personal".to_owned()),
            client_id: Some("gd-cid".to_owned()),
            client_secret_file: Some(saved_secret.to_string_lossy().into_owned()),
            folder: Some("Escurel/personal".to_owned()),
            device_name: None,
            sync_secs: Some(30),
            apply_config: Some(false),
        })
        .unwrap();
        assert!(gd_args.windows(2).any(|w| w
            == [
                "--client-secret-file",
                saved_secret.to_string_lossy().as_ref()
            ]));
        assert!(
            build_sync_login_args(&SyncLoginArgs {
                provider: "dropbox".to_owned(),
                ..Default::default()
            })
            .is_err()
        );

        let env = map_env(&[("HOME", "/home/alice")]);
        assert_eq!(
            expand_tilde_for("~/iCloud/Escurel/personal", TargetOs::Linux, &env),
            PathBuf::from("/home/alice/iCloud/Escurel/personal")
        );
        let win_env = map_env(&[("USERPROFILE", r"C:\Users\alice")]);
        assert_eq!(
            expand_tilde_for("~/Escurel/personal", TargetOs::Windows, &win_env),
            PathBuf::from(r"C:\Users\alice\Escurel\personal")
        );
        let set_args = build_sync_set_args_with_env(
            &SyncSetArgs {
                workspace: Some("personal".to_owned()),
                kind: "local_folder".to_owned(),
                path: Some("~/iCloud/Escurel/personal".to_owned()),
                source_policy: Some("move".to_owned()),
                conflict_policy: Some("keep_both".to_owned()),
                ..Default::default()
            },
            true,
            false,
            TargetOs::Linux,
            &env,
        )
        .unwrap();
        assert_eq!(
            set_args,
            vec![
                "sync",
                "set",
                "--kind",
                "local_folder",
                "--workspace",
                "personal",
                "--path",
                "/home/alice/iCloud/Escurel/personal",
                "--source-policy",
                "move",
                "--conflict-policy",
                "keep-both",
                "--dry-run",
                "--json"
            ]
        );

        let progress_args = build_sync_set_args_with_env(
            &SyncSetArgs {
                workspace: Some("personal".to_owned()),
                kind: "gdrive".to_owned(),
                folder: Some("Escurel/personal".to_owned()),
                folder_id: Some("gd-1".to_owned()),
                client_id: Some("gc-1".to_owned()),
                device_name: Some("Air".to_owned()),
                sync_secs: Some(60),
                skip_final_pull: Some(true),
                ..Default::default()
            },
            false,
            true,
            TargetOs::Linux,
            &env,
        )
        .unwrap();
        assert_eq!(
            progress_args,
            vec![
                "sync",
                "set",
                "--kind",
                "gdrive",
                "--workspace",
                "personal",
                "--folder",
                "Escurel/personal",
                "--folder-id",
                "gd-1",
                "--client-id",
                "gc-1",
                "--device-name",
                "Air",
                "--sync-secs",
                "60",
                "--skip-final-pull",
                "--emit-progress-json"
            ]
        );

        assert_eq!(
            build_sync_recover_args(Some("personal"), "rollback", false).unwrap(),
            vec![
                "sync",
                "recover",
                "--workspace",
                "personal",
                "--rollback",
                "--json"
            ]
        );
        assert_eq!(
            build_sync_recover_args(Some("personal"), "resume", false).unwrap(),
            vec![
                "sync",
                "recover",
                "--workspace",
                "personal",
                "--resume",
                "--json"
            ]
        );
        assert!(build_sync_recover_args(Some("personal"), "delete", false).is_err());
    }

    #[test]
    fn redact_sync_secrets_strips_oauth_tokens_but_keeps_safe_fields() {
        let mut val = serde_json::json!({
            "event": "authenticated",
            "provider": "onedrive",
            "client_id": "pub-cid",
            "token_path": "/data/oauth/personal-onedrive.json",
            "access_token": "secret-access-token",
            "refresh_token": "secret-refresh-token",
            "oauth": {
                "has_refresh_token": true,
                "id_token": "secret-id-token",
                "state": "ok"
            }
        });
        redact_sync_secrets(&mut val);
        assert!(val.get("access_token").is_none());
        assert!(val.get("refresh_token").is_none());
        assert!(val["oauth"].get("id_token").is_none());
        assert_eq!(val["client_id"], "pub-cid");
        assert_eq!(val["token_path"], "/data/oauth/personal-onedrive.json");
        assert_eq!(val["oauth"]["has_refresh_token"], true);
        assert_eq!(val["oauth"]["state"], "ok");
    }

    #[test]
    fn validate_https_verification_url_enforces_https() {
        assert_eq!(
            validate_https_verification_url("https://microsoft.com/devicelogin").unwrap(),
            "https://microsoft.com/devicelogin"
        );
        assert!(validate_https_verification_url("http://microsoft.com/devicelogin").is_err());
        assert!(validate_https_verification_url("file:///etc/passwd").is_err());
        assert!(validate_https_verification_url("javascript:alert(1)").is_err());
        assert!(validate_https_verification_url("https://bad host/path").is_err());
    }

    #[test]
    fn inspect_maintenance_lock_and_pending_journal_detect_active_states() {
        let tmp = TempDir::new().unwrap();
        let data_dir = tmp.path();

        // Initially none.
        assert!(inspect_maintenance_lock(data_dir).is_none());
        assert!(inspect_pending_migration_journal(data_dir, "personal").is_none());

        // Active maintenance lock held via server.lock.guard.
        let lock_path = data_dir.join("server.lock");
        let guard_path = data_dir.join("server.lock.guard");
        std::fs::write(
            &lock_path,
            r#"{"pid":4242,"url":"maintenance://sync-migrate","workspaces":["personal"],"started_at":"2026-12-26T06:00:00Z"}"#,
        )
        .unwrap();
        let guard_file = std::fs::OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&guard_path)
            .unwrap();
        guard_file.try_lock().unwrap();

        let ml = inspect_maintenance_lock(data_dir).expect("active maintenance lock");
        assert!(ml.active);
        assert_eq!(ml.purpose, "sync-migrate");
        assert_eq!(ml.pid, 4242);
        assert_eq!(ml.workspaces, vec!["personal"]);

        // Once unlocked, stale file is NOT reported as active maintenance.
        guard_file.unlock().unwrap();
        assert!(inspect_maintenance_lock(data_dir).is_none());

        // Pending migration journal detection.
        let ws_dir = data_dir.join("workspaces").join("personal");
        std::fs::create_dir_all(&ws_dir).unwrap();
        let journal_path = ws_dir.join("sync-migration.journal.json");
        std::fs::write(
            &journal_path,
            r#"{"version":1,"workspace":"personal","phase":"copying_files","files_total":10,"files_copied":4}"#,
        )
        .unwrap();
        let pending = inspect_pending_migration_journal(data_dir, "personal")
            .expect("unfinished journal detected");
        assert_eq!(pending["phase"], "copying_files");

        // Completed journal is ignored.
        std::fs::write(
            &journal_path,
            r#"{"version":1,"workspace":"personal","phase":"completed"}"#,
        )
        .unwrap();
        assert!(inspect_pending_migration_journal(data_dir, "personal").is_none());
    }

    #[cfg(unix)]
    #[test]
    fn stream_cli_ndjson_streams_events_redacts_secrets_and_supports_cancel() {
        use std::os::unix::fs::PermissionsExt as _;
        use std::sync::atomic::AtomicBool;

        let tmp = TempDir::new().unwrap();
        let script = tmp.path().join("fake-sync.sh");
        std::fs::write(
            &script,
            "#!/bin/sh\n\
printf '{\"event\":\"step\",\"step\":\"stopping_services\",\"status\":\"completed\"}\\n'\n\
printf '{\"event\":\"step\",\"step\":\"copying_files\",\"status\":\"in_progress\",\"files_copied\":4,\"files_total\":10,\"access_token\":\"leak-me\"}\\n'\n\
sleep 10 &\n\
printf '{\"event\":\"completed\",\"workspace\":\"personal\",\"files_copied\":10}\\n'\n\
exit 0\n",
        )
        .unwrap();
        let mut perms = std::fs::metadata(&script).unwrap().permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&script, perms).unwrap();

        let mut seen = Vec::new();
        let started = std::time::Instant::now();
        let last = stream_cli_ndjson(&script, &[], Duration::from_secs(10), None, |ev| {
            seen.push(ev);
        })
        .unwrap();
        assert!(started.elapsed() < Duration::from_secs(3));
        assert_eq!(seen.len(), 3);
        assert_eq!(seen[0]["step"], "stopping_services");
        assert!(seen[1].get("access_token").is_none());
        assert_eq!(last.unwrap()["event"], "completed");

        // Cancellation test.
        let slow = tmp.path().join("slow-login.sh");
        std::fs::write(
            &slow,
            "#!/bin/sh\n\
printf '{\"event\":\"device_code\",\"user_code\":\"ABCD-1234\",\"verification_uri\":\"https://microsoft.com/devicelogin\"}\\n'\n\
sleep 30\n",
        )
        .unwrap();
        let mut perms2 = std::fs::metadata(&slow).unwrap().permissions();
        perms2.set_mode(0o755);
        std::fs::set_permissions(&slow, perms2).unwrap();

        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let cancel_on_code = std::sync::Arc::clone(&cancel);
        let mut login_events = Vec::new();
        let res = stream_cli_ndjson(
            &slow,
            &[],
            Duration::from_secs(10),
            Some(cancel.as_ref()),
            |ev| {
                if ev.get("event").and_then(Value::as_str) == Some("device_code") {
                    cancel_on_code.store(true, std::sync::atomic::Ordering::SeqCst);
                }
                login_events.push(ev);
            },
        );
        assert!(res.is_err());
        assert_eq!(login_events.len(), 1);
        assert_eq!(login_events[0]["user_code"], "ABCD-1234");
    }

    #[test]
    fn ensure_fresh_remote_token_typed_preserves_concurrent_profile_and_types_401() {
        let tmp = tempfile::TempDir::new().unwrap();
        let data_dir = tmp.path().to_path_buf();
        let tok_file = data_dir.join("mac.tok");
        std::fs::write(&tok_file, "old-tok").unwrap();

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let dd_srv = data_dir.clone();
        let srv = std::thread::spawn(move || {
            use std::io::{Read as _, Write as _};
            // First request: add a concurrent profile while refresh is in flight, then reply 200 OK.
            let (mut s1, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let _ = s1.read(&mut buf);
            upsert_remote_gateway(
                &dd_srv,
                RemoteGatewayProfile {
                    name: "other-laptop".to_owned(),
                    url: "https://other.ts.net".to_owned(),
                    workspace: Some("work".to_owned()),
                    token_file: None,
                },
            )
            .unwrap();
            let body = serde_json::json!({
                "id": "dev-r1",
                "label": "Phone",
                "workspace": "personal",
                "role": "device",
                "expires_at_unix": 4_102_444_800u64,
                "token": "new-tok",
                "refresh_supported": true
            })
            .to_string();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = s1.write_all(resp.as_bytes());

            // Second request: definitive 401 rejection.
            let (mut s2, _) = listener.accept().unwrap();
            let _ = s2.read(&mut buf);
            let r401 = "{\"error\":\"unauthorized\",\"message\":\"revoked\"}";
            let resp2 = format!(
                "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{r401}",
                r401.len()
            );
            let _ = s2.write_all(resp2.as_bytes());
        });

        let store = crate::profiles::ProfileStore::new(data_dir.clone());
        store
            .upsert(crate::profiles::ProfileRecord {
                name: "mac".to_owned(),
                url: format!("http://{addr}"),
                workspace: Some("personal".to_owned()),
                token_file: Some(tok_file.to_string_lossy().into_owned()),
                label: Some("Mac".to_owned()),
                token_id: Some("dev-r1".to_owned()),
                owner_node: Some("node-1".to_owned()),
                owner_signing_pubkey_b64: Some("pub".to_owned()),
                hpke_public_key_b64: None,
                hpke_thumbprint: None,
                expires_at_unix: Some(1),
                refresh_supported: true,
            })
            .unwrap();

        let fresh = ensure_fresh_remote_token_typed(&data_dir, "mac", Some("personal"), None, true)
            .unwrap();
        assert_eq!(fresh.as_deref(), Some("new-tok"));
        let profiles = load_remote_gateways(&data_dir).unwrap();
        assert!(
            profiles.iter().any(|p| p.name == "other-laptop"),
            "concurrently added profile must NOT be clobbered by token refresh"
        );

        let err = ensure_fresh_remote_token_typed(
            &data_dir,
            "mac",
            Some("personal"),
            Some("new-tok"),
            true,
        )
        .unwrap_err();
        assert!(matches!(err, RefreshError::Rejected(401, _)));
        srv.join().unwrap();
    }

    #[test]
    fn stale_refresh_does_not_overwrite_repaired_profile_with_new_token_id() {
        let tmp = tempfile::TempDir::new().unwrap();
        let data_dir = tmp.path().to_path_buf();
        let tok_file = data_dir.join("mac.tok");
        std::fs::write(&tok_file, "old-tok").unwrap();

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let dd_srv = data_dir.clone();
        let tf_srv = tok_file.clone();
        let srv = std::thread::spawn(move || {
            use std::io::{Read as _, Write as _};
            let (mut s1, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let _ = s1.read(&mut buf);
            // Simulate concurrent re-pairing to the SAME profile name with a new token_id & token!
            let store_lock = crate::profiles::profile_store_lock(&dd_srv);
            {
                let _g = store_lock.lock().unwrap();
                crate::outbox::write_atomic_0600(&tf_srv, b"new-paired-tok").unwrap();
                let store = crate::profiles::ProfileStore::new(dd_srv.clone());
                store
                    .upsert(crate::profiles::ProfileRecord {
                        name: "mac".to_owned(),
                        url: format!("http://{addr}"),
                        workspace: Some("personal".to_owned()),
                        token_file: Some(tf_srv.to_string_lossy().into_owned()),
                        label: Some("Mac".to_owned()),
                        token_id: Some("dev-new".to_owned()),
                        owner_node: Some("node-2".to_owned()),
                        owner_signing_pubkey_b64: Some("pub-new".to_owned()),
                        hpke_public_key_b64: None,
                        hpke_thumbprint: None,
                        expires_at_unix: Some(4_102_444_999),
                        refresh_supported: true,
                    })
                    .unwrap();
            }
            let body = serde_json::json!({
                "id": "dev-old",
                "label": "Phone",
                "workspace": "personal",
                "role": "device",
                "expires_at_unix": 4_102_444_111u64,
                "token": "stale-refreshed-tok",
                "refresh_supported": true
            })
            .to_string();
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = s1.write_all(resp.as_bytes());
        });

        let store = crate::profiles::ProfileStore::new(data_dir.clone());
        store
            .upsert(crate::profiles::ProfileRecord {
                name: "mac".to_owned(),
                url: format!("http://{addr}"),
                workspace: Some("personal".to_owned()),
                token_file: Some(tok_file.to_string_lossy().into_owned()),
                label: Some("Mac".to_owned()),
                token_id: Some("dev-old".to_owned()),
                owner_node: Some("node-1".to_owned()),
                owner_signing_pubkey_b64: Some("pub-old".to_owned()),
                hpke_public_key_b64: None,
                hpke_thumbprint: None,
                expires_at_unix: Some(1),
                refresh_supported: true,
            })
            .unwrap();

        let res = ensure_fresh_remote_token_typed(&data_dir, "mac", Some("personal"), None, true)
            .unwrap();
        assert_eq!(res, None, "stale refresh must discard itself after re-pair");
        assert_eq!(
            std::fs::read_to_string(&tok_file).unwrap().trim(),
            "new-paired-tok",
            "new paired token file must NOT be overwritten by stale refresh"
        );
        let reloaded = store.load().unwrap();
        let rec = reloaded.iter().find(|p| p.name == "mac").unwrap();
        assert_eq!(rec.token_id.as_deref(), Some("dev-new"));
        assert_eq!(rec.expires_at_unix, Some(4_102_444_999));
        srv.join().unwrap();
    }

    #[test]
    fn mcp_403_and_profile_removal_wipe_cache() {
        let tmp = tempfile::TempDir::new().unwrap();
        let data_dir = tmp.path().to_path_buf();
        let tok_file = data_dir.join("mac.tok");
        std::fs::write(&tok_file, "tok-403").unwrap();

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = std::thread::spawn(move || {
            use std::io::{Read as _, Write as _};
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0u8; 4096];
            let _ = s.read(&mut buf);
            let body = "{\"error\":\"tenant_suspended\",\"message\":\"suspended\"}";
            let resp = format!(
                "HTTP/1.1 403 Forbidden\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = s.write_all(resp.as_bytes());
        });

        let cache = crate::read_cache::EncryptedReadCache::open(data_dir.clone()).unwrap();
        cache
            .put(
                "personal",
                "remote:mac#deadbeef0000",
                "delta:inbox",
                serde_json::json!([{ "event_id": "evt-priv" }]),
                1,
                1,
                None,
            )
            .unwrap();
        let prof = RemoteGatewayProfile {
            name: "mac".to_owned(),
            url: format!("http://{addr}"),
            workspace: Some("personal".to_owned()),
            token_file: Some(tok_file.to_string_lossy().into_owned()),
        };
        let err = call_mcp_for_target(
            &data_dir,
            None,
            &GatewayTarget::Remote(prof),
            Some("personal"),
            "tools/list",
            None,
        )
        .unwrap_err();
        assert_eq!(err.status, Some(403));
        assert!(
            cache
                .get_latest_offline("personal", "remote:mac#deadbeef0000", "delta:inbox")
                .is_none(),
            "structured 403 from remote MCP must wipe cache immediately"
        );
        srv.join().unwrap();

        // Profile removal also wipes gateway cache.
        cache
            .put(
                "personal",
                "remote:other#111122223333",
                "delta:inbox",
                serde_json::json!([{ "event_id": "evt-other" }]),
                1,
                1,
                None,
            )
            .unwrap();
        upsert_remote_gateway(
            &data_dir,
            RemoteGatewayProfile {
                name: "other".to_owned(),
                url: "https://other.ts.net".to_owned(),
                workspace: Some("personal".to_owned()),
                token_file: None,
            },
        )
        .unwrap();
        remove_remote_gateway(&data_dir, "other").unwrap();
        assert!(
            cache
                .get_latest_offline("personal", "remote:other#111122223333", "delta:inbox")
                .is_none(),
            "removing profile must wipe its cached entries"
        );

        // Changing token_file at the same URL/workspace also wipes cache after save.
        upsert_remote_gateway(
            &data_dir,
            RemoteGatewayProfile {
                name: "shared".to_owned(),
                url: "https://shared.ts.net".to_owned(),
                workspace: Some("personal".to_owned()),
                token_file: Some(data_dir.join("a.tok").to_string_lossy().into_owned()),
            },
        )
        .unwrap();
        cache
            .put(
                "personal",
                "remote:shared#aaaa11112222",
                "delta:inbox",
                serde_json::json!([{ "event_id": "evt-acct-a" }]),
                1,
                1,
                None,
            )
            .unwrap();
        upsert_remote_gateway(
            &data_dir,
            RemoteGatewayProfile {
                name: "shared".to_owned(),
                url: "https://shared.ts.net".to_owned(),
                workspace: Some("personal".to_owned()),
                token_file: Some(data_dir.join("b.tok").to_string_lossy().into_owned()),
            },
        )
        .unwrap();
        assert!(
            cache
                .get_latest_offline("personal", "remote:shared#aaaa11112222", "delta:inbox")
                .is_none(),
            "changing token_file at same URL/workspace must wipe previous account cache"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn outbox_gateway_online_and_offline_drop_reach_delivered_owner_with_jcs_receipt() {
        use base64::Engine as _;
        use base64::engine::general_purpose::URL_SAFE_NO_PAD;
        use p256::ecdsa::signature::Signer as _;
        use p256::ecdsa::{Signature, SigningKey};
        use p256::elliptic_curve::rand_core::OsRng;
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        use std::sync::{Arc, Mutex};
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        use tokio::net::TcpListener;

        let owner_sk = SigningKey::random(&mut OsRng);
        let owner_pub_b64url =
            URL_SAFE_NO_PAD.encode(owner_sk.verifying_key().to_encoded_point(false).as_bytes());
        let hpke_kp = escurel_offline_drop::HpkeKeypair::generate("node-1", 1).unwrap();
        let hpke_desc = hpke_kp.public_descriptor();

        let sign_receipt = Arc::new(
            move |event_id: &str, workspace: &str, sha: &str, rev: u64| -> Value {
                let issued = 1_750_000_000i64;
                let canon = format!(
                    "{{\"content_sha256\":{},\"event_id\":{},\"issued_at_unix\":{},\"owner_node\":\"node-1\",\"revision\":{},\"workspace\":{}}}",
                    serde_json::to_string(sha).unwrap(),
                    serde_json::to_string(event_id).unwrap(),
                    issued,
                    rev,
                    serde_json::to_string(workspace).unwrap(),
                );
                let sig: Signature = owner_sk.sign(canon.as_bytes());
                serde_json::json!({
                    "event_id": event_id,
                    "workspace": workspace,
                    "owner_node": "node-1",
                    "revision": rev,
                    "content_sha256": sha,
                    "issued_at_unix": issued,
                    "sig": URL_SAFE_NO_PAD.encode(sig.to_bytes()),
                })
            },
        );

        let offline = Arc::new(AtomicBool::new(false));
        let receipt_ready = Arc::new(AtomicBool::new(false));
        let saw_begin_schema = Arc::new(AtomicBool::new(false));
        let last_event_sha: Arc<Mutex<(String, String)>> =
            Arc::new(Mutex::new((String::new(), String::new())));
        let rev_counter = Arc::new(AtomicUsize::new(1));

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let gw_url = format!("http://{addr}");

        let off_s = offline.clone();
        let rr_s = receipt_ready.clone();
        let sbs = saw_begin_schema.clone();
        let les = last_event_sha.clone();
        let rc = rev_counter.clone();
        let sr = sign_receipt.clone();
        let srv = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let off_s = off_s.clone();
                let rr_s = rr_s.clone();
                let sbs = sbs.clone();
                let les = les.clone();
                let rc = rc.clone();
                let sr = sr.clone();
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut tmp = [0u8; 4096];
                    let header_end = loop {
                        let Ok(n) = sock.read(&mut tmp).await else {
                            return;
                        };
                        if n == 0 {
                            return;
                        }
                        buf.extend_from_slice(&tmp[..n]);
                        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            break pos + 4;
                        }
                    };
                    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
                    let clen = head
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .and_then(|v| v.trim().parse::<usize>().ok())
                        })
                        .unwrap_or(0);
                    while buf.len() - header_end < clen {
                        let Ok(n) = sock.read(&mut tmp).await else {
                            return;
                        };
                        if n == 0 {
                            break;
                        }
                        buf.extend_from_slice(&tmp[..n]);
                    }
                    let req_line = head.lines().next().unwrap_or("");
                    let body = &buf[header_end..header_end + clen];
                    let (status, resp_json) = if req_line.contains("/ingest/begin") {
                        let j: Value = serde_json::from_slice(body).unwrap();
                        if j.get("workspace").and_then(Value::as_str) == Some("team-ops")
                            && j.get("total_size_bytes").and_then(Value::as_u64).is_some()
                            && j.get("total_bytes").is_none()
                        {
                            sbs.store(true, Ordering::SeqCst);
                        }
                        if off_s.load(Ordering::SeqCst) {
                            (
                                "503 Service Unavailable",
                                serde_json::json!({ "error": "NODE_OFFLINE" }),
                            )
                        } else {
                            *les.lock().unwrap() = (
                                j["event_id"].as_str().unwrap().to_owned(),
                                j["content_sha256"].as_str().unwrap().to_owned(),
                            );
                            (
                                "200 OK",
                                serde_json::json!({
                                    "upload_id": "upl-test-1",
                                    "chunk_size_bytes": 2097152,
                                    "next_part": 0,
                                    "already_committed": false,
                                }),
                            )
                        }
                    } else if req_line.contains("/ingest/upl-test-1/part/") {
                        ("200 OK", serde_json::json!({ "ok": true, "next_part": 1 }))
                    } else if req_line.contains("/ingest/upl-test-1/commit") {
                        let j: Value = serde_json::from_slice(body).unwrap();
                        let rev = rc.fetch_add(1, Ordering::SeqCst) as u64;
                        let r = sr(
                            j["event_id"].as_str().unwrap(),
                            j["workspace"].as_str().unwrap(),
                            j["content_sha256"].as_str().unwrap(),
                            rev,
                        );
                        (
                            "200 OK",
                            serde_json::json!({ "already_committed": false, "receipt": r }),
                        )
                    } else if req_line.contains("/drop/begin") {
                        let j: Value = serde_json::from_slice(body).unwrap();
                        *les.lock().unwrap() = (
                            j["event_id"].as_str().unwrap().to_owned(),
                            "offline-pending".to_owned(),
                        );
                        (
                            "200 OK",
                            serde_json::json!({
                                "drop_id": "drop-test-1",
                                "chunk_size_bytes": 2097152,
                                "already_committed": false,
                            }),
                        )
                    } else if req_line.contains("/drop/drop-test-1/part/") {
                        ("200 OK", serde_json::json!({ "ok": true }))
                    } else if req_line.contains("/drop/drop-test-1/commit") {
                        (
                            "202 Accepted",
                            serde_json::json!({
                                "drop_id": "drop-test-1",
                                "event_id": les.lock().unwrap().0,
                                "expires_at_unix": 1_900_000_000i64,
                                "status": "on_its_way",
                            }),
                        )
                    } else if req_line.contains("/drop/receipts") {
                        if rr_s.load(Ordering::SeqCst) {
                            let sha = crate::device_keys::sha256_hex(b"Offline note");
                            let r = sr("evt-gw-off-1", "team-ops", &sha, 42);
                            (
                                "200 OK",
                                serde_json::json!({
                                    "latest_seq": 1,
                                    "receipts": [{
                                        "receipt_seq": 1,
                                        "drop_id": "drop-test-1",
                                        "event_id": "evt-gw-off-1",
                                        "workspace": "team-ops",
                                        "status": "acked",
                                        "nack_reason": "",
                                        "signed_receipt": r,
                                    }],
                                }),
                            )
                        } else {
                            (
                                "200 OK",
                                serde_json::json!({ "latest_seq": 0, "receipts": [] }),
                            )
                        }
                    } else {
                        ("404 Not Found", serde_json::json!({ "error": "not_found" }))
                    };
                    let payload = serde_json::to_vec(&resp_json).unwrap();
                    let out = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        payload.len()
                    );
                    let _ = sock.write_all(out.as_bytes()).await;
                    let _ = sock.write_all(&payload).await;
                });
            }
        });

        let tmp = tempfile::TempDir::new().unwrap();
        let data_dir = tmp.path().to_path_buf();
        let pname = "gw-test-team-ops";
        let tok_path = data_dir.join(format!("token-{pname}.txt"));
        std::fs::write(&tok_path, "test-tok").unwrap();
        crate::profiles::ProfileStore::new(data_dir.clone())
            .upsert(crate::profiles::ProfileRecord {
                name: pname.to_owned(),
                url: gw_url.clone(),
                workspace: Some("team-ops".to_owned()),
                token_file: Some(tok_path.display().to_string()),
                label: Some("GW".to_owned()),
                token_id: None,
                owner_node: Some("node-1".to_owned()),
                owner_signing_pubkey_b64: Some(owner_pub_b64url.clone()),
                hpke_public_key_b64: Some(hpke_desc.public_key_b64url.clone()),
                hpke_thumbprint: Some(hpke_desc.enc_kid.clone()),
                expires_at_unix: Some(4_000_000_000),
                refresh_supported: false,
            })
            .unwrap();
        let stored = crate::gateway_client::StoredOAuthSession {
            gateway_url: gw_url.clone(),
            workspace: "team-ops".to_owned(),
            client_id: "cli-1".to_owned(),
            access_token: "test-tok".to_owned(),
            refresh_token: None,
            expires_at_unix: Some(4_000_000_000),
            ca_bundle_path: None,
            drop_target: Some(crate::gateway_client::OfflineDropTarget {
                gateway_url: gw_url,
                tenant_id: "t_acme".to_owned(),
                node_id: "node-1".to_owned(),
                enrollment_gen: 1,
                enc_kid: hpke_desc.enc_kid,
                hpke_public_key_b64url: hpke_desc.public_key_b64url,
                workspace: "team-ops".to_owned(),
            }),
            owner_signing_pubkey_b64: Some(owner_pub_b64url.clone()),
            account_sub: Some("alice@acme.test".to_owned()),
            sender_registered_for_gen: Some(1),
        };
        stored
            .save_0600(&data_dir.join(format!("oauth-{pname}.json")))
            .unwrap();

        let outbox = crate::outbox::OutboxStore::new(data_dir.clone()).unwrap();
        let sender = HttpCaptureSender::new(data_dir.clone(), None, format!("remote:{pname}"));
        let policy_fn = |it: &crate::outbox::OutboxItem| sender.pinned_target(it);

        // 1) Online text capture via ingest/{begin,part,commit} -> DeliveredOwner!
        outbox
            .enqueue_text(crate::outbox::TextCapture {
                event_id: Some("evt-gw-on-1".to_owned()),
                workspace: Some("team-ops".to_owned()),
                target_id: Some(format!("remote:{pname}")),
                title: None,
                body: "Online note".to_owned(),
                mime: Some("text/markdown".to_owned()),
                label_skill: None,
                conversation: None,
            })
            .unwrap();
        let rep1 = outbox.flush_with_receipts(&sender, policy_fn);
        assert_eq!(rep1.sent, 1, "online capture failed: {:?}", rep1.errors);
        assert_eq!(rep1.remaining, 0);
        assert_eq!(
            rep1.delivered[0].state,
            crate::outbox::DeliveryState::DeliveredOwner
        );
        assert!(saw_begin_schema.load(Ordering::SeqCst));

        // 2) Offline capture -> 503 NODE_OFFLINE -> HPKE drop -> stays on_its_way until receipt!
        offline.store(true, Ordering::SeqCst);
        outbox
            .enqueue_text(crate::outbox::TextCapture {
                event_id: Some("evt-gw-off-1".to_owned()),
                workspace: Some("team-ops".to_owned()),
                target_id: Some(format!("remote:{pname}")),
                title: None,
                body: "Offline note".to_owned(),
                mime: Some("text/markdown".to_owned()),
                label_skill: None,
                conversation: None,
            })
            .unwrap();
        let rep2 = outbox.flush_with_receipts(&sender, policy_fn);
        assert_eq!(rep2.sent, 0);
        assert_eq!(rep2.remaining, 1);
        assert!(
            rep2.errors[0].error.starts_with("on_its_way:"),
            "expected on_its_way error, got: {:?}",
            rep2.errors
        );

        // 3) Receipt arrives -> next flush verifies JCS OwnerReceipt, clears cache, DeliveredOwner!
        receipt_ready.store(true, Ordering::SeqCst);
        let rep3 = outbox.flush_with_receipts(&sender, policy_fn);
        assert_eq!(rep3.sent, 1, "receipt poll failed: {:?}", rep3.errors);
        assert_eq!(rep3.remaining, 0);
        assert_eq!(
            rep3.delivered[0].state,
            crate::outbox::DeliveryState::DeliveredOwner
        );
        assert_eq!(rep3.delivered[0].revision, Some(42));
        let _ = base64::engine::general_purpose::STANDARD;
        srv.abort();
    }

    #[test]
    fn round5_bounded_markdown_filename_and_url_key_normalization() {
        let cyrillic = "Привет мир ".repeat(40);
        let fname = bounded_markdown_filename(&cyrillic);
        assert!(fname.ends_with(".md"));
        assert!(fname.len() <= 256, "len={} > 256", fname.len());

        let cjk = "日本語タイトルテスト".repeat(30);
        let cjk_name = bounded_markdown_filename(&cjk);
        assert!(cjk_name.ends_with(".md"));
        assert!(cjk_name.len() <= 256);

        assert_eq!(
            crate::gateway_client::normalize_gateway_url_key("HTTPS://GW.Example.COM/TeamA/"),
            "https://gw.example.com/TeamA"
        );
        assert_ne!(
            crate::gateway_client::normalize_gateway_url_key("https://gw.example.com/TeamA"),
            crate::gateway_client::normalize_gateway_url_key("https://gw.example.com/teama")
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn oauth_profile_without_drop_key_delivers_png_and_text_online_and_auto_pins_key() {
        use base64::Engine as _;
        use base64::engine::general_purpose::URL_SAFE_NO_PAD;
        use p256::ecdsa::signature::Signer as _;
        use p256::ecdsa::{Signature, SigningKey};
        use p256::elliptic_curve::rand_core::OsRng;
        use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
        use std::sync::{Arc, Mutex};
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        use tokio::net::TcpListener;

        let owner_sk = SigningKey::random(&mut OsRng);
        let owner_pub_b64url =
            URL_SAFE_NO_PAD.encode(owner_sk.verifying_key().to_encoded_point(false).as_bytes());
        let hpke_kp = escurel_offline_drop::HpkeKeypair::generate("node-laptop-1", 1).unwrap();
        let hpke_desc = hpke_kp.public_descriptor();

        let offline = Arc::new(AtomicBool::new(false));
        let receipt_ready = Arc::new(AtomicBool::new(false));
        let bootstrap_calls = Arc::new(AtomicUsize::new(0));
        let saw_sender_pop = Arc::new(AtomicBool::new(false));
        type UploadedItem = (String, String, Vec<u8>);
        let committed_uploads: Arc<Mutex<Vec<UploadedItem>>> = Arc::new(Mutex::new(Vec::new()));
        let active_uploads: Arc<Mutex<std::collections::HashMap<String, UploadedItem>>> =
            Arc::new(Mutex::new(std::collections::HashMap::new()));
        let rev_counter = Arc::new(AtomicUsize::new(1));
        let last_offline_event: Arc<Mutex<(String, String)>> =
            Arc::new(Mutex::new((String::new(), String::new())));

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let gw_url = format!("http://{addr}");

        let sign_receipt = Arc::new({
            let sk = owner_sk.clone();
            move |event_id: &str, workspace: &str, sha: &str, rev: u64| -> Value {
                let issued = 1_760_000_000i64;
                let canon = format!(
                    "{{\"content_sha256\":{},\"event_id\":{},\"issued_at_unix\":{},\"owner_node\":\"node-laptop-1\",\"revision\":{},\"workspace\":{}}}",
                    serde_json::to_string(sha).unwrap(),
                    serde_json::to_string(event_id).unwrap(),
                    issued,
                    rev,
                    serde_json::to_string(workspace).unwrap(),
                );
                let sig: Signature = sk.sign(canon.as_bytes());
                serde_json::json!({
                    "event_id": event_id,
                    "workspace": workspace,
                    "owner_node": "node-laptop-1",
                    "revision": rev,
                    "content_sha256": sha,
                    "issued_at_unix": issued,
                    "sig": URL_SAFE_NO_PAD.encode(sig.to_bytes()),
                })
            }
        });

        let desc_msg = format!(
            "escurel-drop-key-descriptor/1\n{gw_url}\nt_joachim\nnode-laptop-1\n1\n{}\n{}\n{}\n{owner_pub_b64url}",
            hpke_desc.enc_kid, hpke_desc.public_key_b64url, hpke_desc.alg,
        );
        let desc_sig: Signature = owner_sk.sign(desc_msg.as_bytes());
        let desc_sig_b64 = URL_SAFE_NO_PAD.encode(desc_sig.to_bytes());
        let bootstrap_payload = serde_json::json!({
            "gateway_url": gw_url.clone(),
            "gateway_origin": gw_url.clone(),
            "tenant_id": "t_joachim",
            "node_id": "node-laptop-1",
            "enrollment_gen": 1,
            "enc_kid": hpke_desc.enc_kid.clone(),
            "hpke_public_key_b64url": hpke_desc.public_key_b64url.clone(),
            "hpke_alg": hpke_desc.alg.clone(),
            "owner_signing_pubkey_b64": owner_pub_b64url.clone(),
            "descriptor_sig": desc_sig_b64,
            "sender_registered": true,
        });

        let off_s = offline.clone();
        let rr_s = receipt_ready.clone();
        let bc_s = bootstrap_calls.clone();
        let sp_s = saw_sender_pop.clone();
        let cu_s = committed_uploads.clone();
        let au_s = active_uploads.clone();
        let rc_s = rev_counter.clone();
        let loe_s = last_offline_event.clone();
        let sr_s = sign_receipt.clone();
        let bp_s = bootstrap_payload.clone();
        let srv = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let off_s = off_s.clone();
                let rr_s = rr_s.clone();
                let bc_s = bc_s.clone();
                let sp_s = sp_s.clone();
                let cu_s = cu_s.clone();
                let au_s = au_s.clone();
                let rc_s = rc_s.clone();
                let loe_s = loe_s.clone();
                let sr_s = sr_s.clone();
                let bp_s = bp_s.clone();
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut tmp = [0u8; 4096];
                    let header_end = loop {
                        let Ok(n) = sock.read(&mut tmp).await else {
                            return;
                        };
                        if n == 0 {
                            return;
                        }
                        buf.extend_from_slice(&tmp[..n]);
                        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            break pos + 4;
                        }
                    };
                    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
                    let clen = head
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .and_then(|v| v.trim().parse::<usize>().ok())
                        })
                        .unwrap_or(0);
                    while buf.len() - header_end < clen {
                        let Ok(n) = sock.read(&mut tmp).await else {
                            return;
                        };
                        if n == 0 {
                            break;
                        }
                        buf.extend_from_slice(&tmp[..n]);
                    }
                    let req_line = head.lines().next().unwrap_or("");
                    let body = &buf[header_end..header_end + clen];

                    let (status, resp_json) = if req_line.contains("/mcp ") {
                        if off_s.load(Ordering::SeqCst) {
                            (
                                "503 Service Unavailable",
                                serde_json::json!({ "error": "NODE_OFFLINE" }),
                            )
                        } else {
                            let rpc: Value = serde_json::from_slice(body).unwrap();
                            let tool = rpc
                                .pointer("/params/name")
                                .and_then(Value::as_str)
                                .unwrap_or("");
                            if tool == "escurel_gateway_bootstrap" {
                                bc_s.fetch_add(1, Ordering::SeqCst);
                                let args = rpc.pointer("/params/arguments").unwrap();
                                if args
                                    .get("sender_device_id")
                                    .and_then(Value::as_str)
                                    .is_some()
                                    && args
                                        .get("sender_pubkey_sec1_b64")
                                        .and_then(Value::as_str)
                                        .is_some()
                                    && args.get("sender_pop_sig").and_then(Value::as_str).is_some()
                                {
                                    sp_s.store(true, Ordering::SeqCst);
                                }
                                (
                                    "200 OK",
                                    serde_json::json!({
                                        "jsonrpc": "2.0",
                                        "id": rpc["id"],
                                        "result": {
                                            "content": [{ "type": "text", "text": bp_s.to_string() }],
                                            "structuredContent": bp_s,
                                        }
                                    }),
                                )
                            } else {
                                (
                                    "404 Not Found",
                                    serde_json::json!({ "error": "unknown_tool" }),
                                )
                            }
                        }
                    } else if req_line.contains("/ingest/begin") {
                        if off_s.load(Ordering::SeqCst) {
                            (
                                "503 Service Unavailable",
                                serde_json::json!({ "error": "NODE_OFFLINE" }),
                            )
                        } else {
                            let j: Value = serde_json::from_slice(body).unwrap();
                            let uid = format!("upl-{}", rc_s.fetch_add(1, Ordering::SeqCst));
                            au_s.lock().unwrap().insert(
                                uid.clone(),
                                (
                                    j["event_id"].as_str().unwrap().to_owned(),
                                    j["mime"].as_str().unwrap().to_owned(),
                                    Vec::new(),
                                ),
                            );
                            (
                                "200 OK",
                                serde_json::json!({
                                    "upload_id": uid,
                                    "chunk_size_bytes": 2097152,
                                    "next_part": 0,
                                    "already_committed": false,
                                }),
                            )
                        }
                    } else if req_line.contains("/ingest/") && req_line.contains("/part/") {
                        let path = req_line.split_whitespace().nth(1).unwrap_or("");
                        let uid = path
                            .split("/ingest/")
                            .nth(1)
                            .and_then(|s| s.split("/part/").next())
                            .unwrap_or("");
                        if let Some(entry) = au_s.lock().unwrap().get_mut(uid) {
                            entry.2.extend_from_slice(body);
                        }
                        ("200 OK", serde_json::json!({ "ok": true, "next_part": 1 }))
                    } else if req_line.contains("/ingest/") && req_line.contains("/commit") {
                        let j: Value = serde_json::from_slice(body).unwrap();
                        let uid = j["upload_id"].as_str().unwrap_or("");
                        if let Some(done) = au_s.lock().unwrap().remove(uid) {
                            cu_s.lock().unwrap().push(done);
                        }
                        let rev = rc_s.fetch_add(1, Ordering::SeqCst) as u64;
                        let r = sr_s(
                            j["event_id"].as_str().unwrap(),
                            j["workspace"].as_str().unwrap(),
                            j["content_sha256"].as_str().unwrap(),
                            rev,
                        );
                        (
                            "200 OK",
                            serde_json::json!({ "already_committed": false, "receipt": r }),
                        )
                    } else if req_line.contains("/drop/begin") {
                        let j: Value = serde_json::from_slice(body).unwrap();
                        *loe_s.lock().unwrap() = (
                            j["event_id"].as_str().unwrap().to_owned(),
                            "drop-off-1".to_owned(),
                        );
                        (
                            "200 OK",
                            serde_json::json!({
                                "drop_id": "drop-off-1",
                                "chunk_size_bytes": 2097152,
                                "already_committed": false,
                            }),
                        )
                    } else if req_line.contains("/drop/drop-off-1/part/") {
                        ("200 OK", serde_json::json!({ "ok": true }))
                    } else if req_line.contains("/drop/drop-off-1/commit") {
                        (
                            "202 Accepted",
                            serde_json::json!({
                                "drop_id": "drop-off-1",
                                "event_id": loe_s.lock().unwrap().0,
                                "expires_at_unix": 1_900_000_000i64,
                                "status": "on_its_way",
                            }),
                        )
                    } else if req_line.contains("/drop/receipts") {
                        if rr_s.load(Ordering::SeqCst) {
                            let png_bytes = b"\x89PNG\r\n\x1a\nOFFLINE-SHOT";
                            let sha = crate::device_keys::sha256_hex(png_bytes);
                            let r = sr_s("evt-pixel-shot-offline", "personal", &sha, 99);
                            (
                                "200 OK",
                                serde_json::json!({
                                    "latest_seq": 1,
                                    "receipts": [{
                                        "receipt_seq": 1,
                                        "drop_id": "drop-off-1",
                                        "event_id": "evt-pixel-shot-offline",
                                        "workspace": "personal",
                                        "status": "acked",
                                        "nack_reason": "",
                                        "signed_receipt": r,
                                    }]
                                }),
                            )
                        } else {
                            (
                                "200 OK",
                                serde_json::json!({ "latest_seq": 0, "receipts": [] }),
                            )
                        }
                    } else {
                        ("404 Not Found", serde_json::json!({ "error": "not_found" }))
                    };
                    let payload = serde_json::to_vec(&resp_json).unwrap();
                    let out = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        payload.len()
                    );
                    let _ = sock.write_all(out.as_bytes()).await;
                    let _ = sock.write_all(&payload).await;
                });
            }
        });

        // Fresh OAuth profile with drop_target: None and owner_signing_pubkey_b64: None (exact Pixel 10 state!)
        let tmp = tempfile::TempDir::new().unwrap();
        let data_dir = tmp.path().to_path_buf();
        let pname = "gw-pixel10-personal";
        let tok_path = data_dir.join(format!("token-{pname}.txt"));
        std::fs::write(&tok_path, "pixel-access-tok").unwrap();
        crate::profiles::ProfileStore::new(data_dir.clone())
            .upsert(crate::profiles::ProfileRecord {
                name: pname.to_owned(),
                url: gw_url.clone(),
                workspace: Some("personal".to_owned()),
                token_file: Some(tok_path.display().to_string()),
                label: Some("Cloud Gateway (personal, joachim@example.com)".to_owned()),
                token_id: None,
                owner_node: None,
                owner_signing_pubkey_b64: None,
                hpke_public_key_b64: None,
                hpke_thumbprint: None,
                expires_at_unix: Some(4_000_000_000),
                refresh_supported: true,
            })
            .unwrap();
        let fresh_oauth = crate::gateway_client::StoredOAuthSession {
            gateway_url: gw_url.clone(),
            workspace: "personal".to_owned(),
            client_id: "pixel-cli".to_owned(),
            access_token: "pixel-access-tok".to_owned(),
            refresh_token: Some("pixel-refresh-tok".to_owned()),
            expires_at_unix: Some(4_000_000_000),
            ca_bundle_path: None,
            drop_target: None,
            owner_signing_pubkey_b64: None,
            account_sub: Some("joachim@example.com".to_owned()),
            sender_registered_for_gen: None,
        };
        fresh_oauth
            .save_0600(&data_dir.join(format!("oauth-{pname}.json")))
            .unwrap();

        let outbox = crate::outbox::OutboxStore::new(data_dir.clone()).unwrap();
        let png_bytes = b"\x89PNG\r\n\x1a\nFAKE-SCREENSHOT-PAYLOAD".to_vec();
        outbox
            .enqueue_blob_bytes(crate::outbox::BlobCapture {
                event_id: Some("evt-pixel-shot-1".to_owned()),
                workspace: Some("personal".to_owned()),
                target_id: Some(format!("remote:{pname}")),
                filename: "Screenshot_20261231.png".to_owned(),
                mime: "image/png".to_owned(),
                bytes: png_bytes.clone(),
                title: Some("Screenshot_20261231.png".to_owned()),
                label_skill: None,
                conversation: None,
            })
            .unwrap();
        outbox
            .enqueue_text(crate::outbox::TextCapture {
                event_id: Some("evt-pixel-note-1".to_owned()),
                workspace: Some("personal".to_owned()),
                target_id: Some(format!("remote:{pname}")),
                title: Some("Quick Note".to_owned()),
                body: "Hello from Pixel 10!".to_owned(),
                mime: Some("text/markdown".to_owned()),
                label_skill: None,
                conversation: None,
            })
            .unwrap();

        let sender = HttpCaptureSender::new(data_dir.clone(), None, format!("remote:{pname}"));
        let rep1 = outbox.flush_with_receipts(&sender, |it| sender.pinned_target(it));
        assert_eq!(
            rep1.sent, 2,
            "expected both PNG & text to deliver: {:?}",
            rep1.errors
        );
        assert_eq!(rep1.remaining, 0);
        assert!(
            saw_sender_pop.load(Ordering::SeqCst),
            "must send sender PoP during bootstrap"
        );
        assert_eq!(
            bootstrap_calls.load(Ordering::SeqCst),
            1,
            "should only bootstrap once and cache pin"
        );

        // Verify drop_target & owner_signing_pubkey_b64 were TOFU-pinned to oauth-<name>.json!
        let pinned_oauth = crate::gateway_client::StoredOAuthSession::load(
            &data_dir.join(format!("oauth-{pname}.json")),
        )
        .unwrap();
        assert_eq!(
            pinned_oauth
                .drop_target
                .as_ref()
                .map(|t| t.node_id.as_str()),
            Some("node-laptop-1")
        );
        assert_eq!(
            pinned_oauth.owner_signing_pubkey_b64.as_deref(),
            Some(owner_pub_b64url.as_str())
        );

        // Desktop goes offline -> second screenshot uses auto-pinned HPKE offline drop!
        offline.store(true, Ordering::SeqCst);
        outbox
            .enqueue_blob_bytes(crate::outbox::BlobCapture {
                event_id: Some("evt-pixel-shot-offline".to_owned()),
                workspace: Some("personal".to_owned()),
                target_id: Some(format!("remote:{pname}")),
                filename: "Screenshot_offline.png".to_owned(),
                mime: "image/png".to_owned(),
                bytes: b"\x89PNG\r\n\x1a\nOFFLINE-SHOT".to_vec(),
                title: Some("Screenshot_offline.png".to_owned()),
                label_skill: None,
                conversation: None,
            })
            .unwrap();
        let rep2 = outbox.flush_with_receipts(&sender, |it| sender.pinned_target(it));
        assert_eq!(rep2.sent, 0);
        assert_eq!(rep2.remaining, 1);
        let queued = outbox.list().unwrap();
        assert_eq!(
            queued[0].delivery_state,
            crate::outbox::DeliveryState::InTransit
        );
        let summary = OutboxSummary::from_item(&queued[0]);
        assert!(
            !summary
                .error
                .as_deref()
                .unwrap_or("")
                .contains("export-drop-key")
        );
        assert!(
            !summary
                .error
                .as_deref()
                .unwrap_or("")
                .contains("on_its_way:")
        );

        receipt_ready.store(true, Ordering::SeqCst);
        let rep3 = outbox.flush_with_receipts(&sender, |it| sender.pinned_target(it));
        assert_eq!(
            rep3.sent, 1,
            "offline drop receipt verification failed: {:?}",
            rep3.errors
        );
        assert_eq!(rep3.remaining, 0);
        srv.abort();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn oauth_profile_without_drop_key_delivers_online_against_legacy_desktop_without_bootstrap()
     {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use std::sync::{Arc, Mutex};
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        use tokio::net::TcpListener;

        let committed_paths: Arc<Mutex<Vec<String>>> = Arc::new(Mutex::new(Vec::new()));
        type LegacyUpload = (String, Vec<u8>);
        let active_uploads: Arc<Mutex<std::collections::HashMap<String, LegacyUpload>>> =
            Arc::new(Mutex::new(std::collections::HashMap::new()));
        let saw_mcp_capture = Arc::new(AtomicUsize::new(0));
        let rev_counter = Arc::new(AtomicUsize::new(1));

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let gw_url = format!("http://{addr}");

        let cp_s = committed_paths.clone();
        let au_s = active_uploads.clone();
        let mc_s = saw_mcp_capture.clone();
        let rc_s = rev_counter.clone();
        let srv = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let cp_s = cp_s.clone();
                let au_s = au_s.clone();
                let mc_s = mc_s.clone();
                let rc_s = rc_s.clone();
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut tmp = [0u8; 4096];
                    let header_end = loop {
                        let Ok(n) = sock.read(&mut tmp).await else {
                            return;
                        };
                        if n == 0 {
                            return;
                        }
                        buf.extend_from_slice(&tmp[..n]);
                        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            break pos + 4;
                        }
                    };
                    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
                    let clen = head
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .and_then(|v| v.trim().parse::<usize>().ok())
                        })
                        .unwrap_or(0);
                    while buf.len() - header_end < clen {
                        let Ok(n) = sock.read(&mut tmp).await else {
                            return;
                        };
                        if n == 0 {
                            break;
                        }
                        buf.extend_from_slice(&tmp[..n]);
                    }
                    let req_line = head.lines().next().unwrap_or("");
                    let path = req_line.split_whitespace().nth(1).unwrap_or("");
                    let body = &buf[header_end..header_end + clen];

                    let (status, resp_json) = if path == "/w/personal/mcp" {
                        let rpc: Value = serde_json::from_slice(body).unwrap();
                        let tool = rpc
                            .pointer("/params/name")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        if tool == "escurel_gateway_bootstrap" {
                            // Simulate older Escurel Desktop binary without bootstrap tool!
                            (
                                "200 OK",
                                serde_json::json!({
                                    "jsonrpc": "2.0",
                                    "id": rpc["id"],
                                    "error": { "code": -32601, "message": "unknown tool: escurel_gateway_bootstrap" }
                                }),
                            )
                        } else if tool == "capture_event" {
                            mc_s.fetch_add(1, Ordering::SeqCst);
                            (
                                "200 OK",
                                serde_json::json!({
                                    "jsonrpc": "2.0",
                                    "id": rpc["id"],
                                    "result": { "ok": true }
                                }),
                            )
                        } else {
                            ("404 Not Found", serde_json::json!({ "error": "not_found" }))
                        }
                    } else if path == "/w/personal/ingest/begin" {
                        let j: Value = serde_json::from_slice(body).unwrap();
                        let uid = format!("upl-legacy-{}", rc_s.fetch_add(1, Ordering::SeqCst));
                        au_s.lock().unwrap().insert(
                            uid.clone(),
                            (j["event_id"].as_str().unwrap().to_owned(), Vec::new()),
                        );
                        (
                            "200 OK",
                            serde_json::json!({
                                "upload_id": uid,
                                "chunk_size_bytes": 2097152,
                                "next_part": 0,
                                "already_committed": false,
                            }),
                        )
                    } else if path.starts_with("/w/personal/ingest/") && path.contains("/part/") {
                        let uid = path
                            .strip_prefix("/w/personal/ingest/")
                            .and_then(|s| s.split("/part/").next())
                            .unwrap_or("");
                        if let Some(entry) = au_s.lock().unwrap().get_mut(uid) {
                            entry.1.extend_from_slice(body);
                        }
                        ("200 OK", serde_json::json!({ "ok": true, "next_part": 1 }))
                    } else if path.starts_with("/w/personal/ingest/") && path.ends_with("/commit") {
                        let j: Value = serde_json::from_slice(body).unwrap();
                        cp_s.lock().unwrap().push(path.to_owned());
                        let rev = rc_s.fetch_add(1, Ordering::SeqCst) as u64;
                        (
                            "200 OK",
                            serde_json::json!({
                                "already_committed": false,
                                "receipt": {
                                    "event_id": j["event_id"],
                                    "workspace": "personal",
                                    "owner_node": "legacy-node-1",
                                    "revision": rev,
                                    "content_sha256": j["content_sha256"],
                                    "issued_at_unix": 1_760_000_000i64,
                                    "sig": "legacy-sig-placeholder",
                                }
                            }),
                        )
                    } else {
                        (
                            "404 Not Found",
                            serde_json::json!({ "error": "unexpected_route", "path": path }),
                        )
                    };
                    let payload = serde_json::to_vec(&resp_json).unwrap();
                    let out = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        payload.len()
                    );
                    let _ = sock.write_all(out.as_bytes()).await;
                    let _ = sock.write_all(&payload).await;
                });
            }
        });

        let tmp = tempfile::TempDir::new().unwrap();
        let data_dir = tmp.path().to_path_buf();
        let pname = "gw-legacy-personal";
        let tok_path = data_dir.join(format!("token-{pname}.txt"));
        std::fs::write(&tok_path, "tok-legacy").unwrap();
        crate::profiles::ProfileStore::new(data_dir.clone())
            .upsert(crate::profiles::ProfileRecord {
                name: pname.to_owned(),
                url: gw_url.clone(),
                workspace: Some("personal".to_owned()),
                token_file: Some(tok_path.display().to_string()),
                label: Some("Cloud Gateway".to_owned()),
                token_id: None,
                owner_node: None,
                owner_signing_pubkey_b64: None,
                hpke_public_key_b64: None,
                hpke_thumbprint: None,
                expires_at_unix: Some(4_000_000_000),
                refresh_supported: false,
            })
            .unwrap();
        crate::gateway_client::StoredOAuthSession {
            gateway_url: gw_url,
            workspace: "personal".to_owned(),
            client_id: "cli-legacy".to_owned(),
            access_token: "tok-legacy".to_owned(),
            refresh_token: None,
            expires_at_unix: Some(4_000_000_000),
            ca_bundle_path: None,
            drop_target: None,
            owner_signing_pubkey_b64: None,
            account_sub: Some("joachim@example.com".to_owned()),
            sender_registered_for_gen: None,
        }
        .save_0600(&data_dir.join(format!("oauth-{pname}.json")))
        .unwrap();

        let outbox = crate::outbox::OutboxStore::new(data_dir.clone()).unwrap();
        outbox
            .enqueue_blob_bytes(crate::outbox::BlobCapture {
                event_id: Some("evt-legacy-png".to_owned()),
                workspace: Some("personal".to_owned()),
                target_id: Some(format!("remote:{pname}")),
                filename: "shot.png".to_owned(),
                mime: "image/png".to_owned(),
                bytes: b"\x89PNG\r\n\x1a\nLEGACY-ONLINE".to_vec(),
                title: Some("shot.png".to_owned()),
                label_skill: None,
                conversation: None,
            })
            .unwrap();
        outbox
            .enqueue_text(crate::outbox::TextCapture {
                event_id: Some("evt-legacy-note".to_owned()),
                workspace: Some("personal".to_owned()),
                target_id: Some(format!("remote:{pname}")),
                title: Some("Note".to_owned()),
                body: "Works even with legacy desktop".to_owned(),
                mime: Some("text/markdown".to_owned()),
                label_skill: None,
                conversation: None,
            })
            .unwrap();
        outbox
            .enqueue_text(crate::outbox::TextCapture {
                event_id: Some("evt-legacy-empty".to_owned()),
                workspace: Some("personal".to_owned()),
                target_id: Some(format!("remote:{pname}")),
                title: Some("Empty".to_owned()),
                body: String::new(),
                mime: Some("text/plain".to_owned()),
                label_skill: None,
                conversation: None,
            })
            .unwrap();

        let sender = HttpCaptureSender::new(data_dir, None, format!("remote:{pname}"));
        let rep = outbox.flush_with_receipts(&sender, |it| sender.pinned_target(it));
        assert_eq!(
            rep.sent, 3,
            "legacy desktop online send failed: {:?}",
            rep.errors
        );
        assert_eq!(rep.remaining, 0);
        assert_eq!(committed_paths.lock().unwrap().len(), 2);
        assert_eq!(saw_mcp_capture.load(Ordering::SeqCst), 1);
        srv.abort();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn oauth_profile_without_drop_key_when_desktop_offline_queues_calmly_then_auto_flushes() {
        use base64::Engine as _;
        use base64::engine::general_purpose::URL_SAFE_NO_PAD;
        use p256::ecdsa::signature::Signer as _;
        use p256::ecdsa::{Signature, SigningKey};
        use p256::elliptic_curve::rand_core::OsRng;
        use std::sync::Arc;
        use std::sync::atomic::{AtomicBool, Ordering};
        use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
        use tokio::net::TcpListener;

        let owner_sk = SigningKey::random(&mut OsRng);
        let owner_pub_b64url =
            URL_SAFE_NO_PAD.encode(owner_sk.verifying_key().to_encoded_point(false).as_bytes());
        let hpke_kp = escurel_offline_drop::HpkeKeypair::generate("node-wake-1", 1).unwrap();
        let hpke_desc = hpke_kp.public_descriptor();
        let offline = Arc::new(AtomicBool::new(true));

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let gw_url = format!("http://{addr}");

        let desc_msg = format!(
            "escurel-drop-key-descriptor/1\n{gw_url}\nt_wake\nnode-wake-1\n1\n{}\n{}\n{}\n{owner_pub_b64url}",
            hpke_desc.enc_kid, hpke_desc.public_key_b64url, hpke_desc.alg,
        );
        let desc_sig: Signature = owner_sk.sign(desc_msg.as_bytes());
        let boot_payload = serde_json::json!({
            "gateway_url": gw_url.clone(),
            "gateway_origin": gw_url.clone(),
            "tenant_id": "t_wake",
            "node_id": "node-wake-1",
            "enrollment_gen": 1,
            "enc_kid": hpke_desc.enc_kid,
            "hpke_public_key_b64url": hpke_desc.public_key_b64url,
            "hpke_alg": hpke_desc.alg,
            "owner_signing_pubkey_b64": owner_pub_b64url.clone(),
            "descriptor_sig": URL_SAFE_NO_PAD.encode(desc_sig.to_bytes()),
            "sender_registered": true,
        });

        let off_s = offline.clone();
        let sk_s = owner_sk.clone();
        let bp_s = boot_payload.clone();
        let srv = tokio::spawn(async move {
            loop {
                let Ok((mut sock, _)) = listener.accept().await else {
                    break;
                };
                let off_s = off_s.clone();
                let sk_s = sk_s.clone();
                let bp_s = bp_s.clone();
                tokio::spawn(async move {
                    let mut buf = Vec::new();
                    let mut tmp = [0u8; 4096];
                    let header_end = loop {
                        let Ok(n) = sock.read(&mut tmp).await else {
                            return;
                        };
                        if n == 0 {
                            return;
                        }
                        buf.extend_from_slice(&tmp[..n]);
                        if let Some(pos) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                            break pos + 4;
                        }
                    };
                    let head = String::from_utf8_lossy(&buf[..header_end]).to_string();
                    let clen = head
                        .lines()
                        .find_map(|l| {
                            l.to_ascii_lowercase()
                                .strip_prefix("content-length:")
                                .and_then(|v| v.trim().parse::<usize>().ok())
                        })
                        .unwrap_or(0);
                    while buf.len() - header_end < clen {
                        let Ok(n) = sock.read(&mut tmp).await else {
                            return;
                        };
                        if n == 0 {
                            break;
                        }
                        buf.extend_from_slice(&tmp[..n]);
                    }
                    let req_line = head.lines().next().unwrap_or("");
                    let body = &buf[header_end..header_end + clen];

                    let (status, resp_json) = if off_s.load(Ordering::SeqCst) {
                        (
                            "503 Service Unavailable",
                            serde_json::json!({ "error": "NODE_OFFLINE", "message": "Your desktop looks asleep or offline right now." }),
                        )
                    } else if req_line.contains("/mcp ") {
                        let rpc: Value = serde_json::from_slice(body).unwrap();
                        (
                            "200 OK",
                            serde_json::json!({
                                "jsonrpc": "2.0",
                                "id": rpc["id"],
                                "result": {
                                    "content": [{ "type": "text", "text": bp_s.to_string() }],
                                    "structuredContent": bp_s,
                                }
                            }),
                        )
                    } else if req_line.contains("/ingest/begin") {
                        (
                            "200 OK",
                            serde_json::json!({
                                "upload_id": "upl-wake-1",
                                "chunk_size_bytes": 2097152,
                                "next_part": 0,
                                "already_committed": false,
                            }),
                        )
                    } else if req_line.contains("/ingest/upl-wake-1/part/") {
                        ("200 OK", serde_json::json!({ "ok": true, "next_part": 1 }))
                    } else if req_line.contains("/ingest/upl-wake-1/commit") {
                        let j: Value = serde_json::from_slice(body).unwrap();
                        let sha = j["content_sha256"].as_str().unwrap();
                        let ev = j["event_id"].as_str().unwrap();
                        let issued = 1_760_000_001i64;
                        let canon = format!(
                            "{{\"content_sha256\":{},\"event_id\":{},\"issued_at_unix\":{},\"owner_node\":\"node-wake-1\",\"revision\":1,\"workspace\":\"personal\"}}",
                            serde_json::to_string(sha).unwrap(),
                            serde_json::to_string(ev).unwrap(),
                            issued,
                        );
                        let sig: Signature = sk_s.sign(canon.as_bytes());
                        (
                            "200 OK",
                            serde_json::json!({
                                "already_committed": false,
                                "receipt": {
                                    "event_id": ev,
                                    "workspace": "personal",
                                    "owner_node": "node-wake-1",
                                    "revision": 1,
                                    "content_sha256": sha,
                                    "issued_at_unix": issued,
                                    "sig": URL_SAFE_NO_PAD.encode(sig.to_bytes()),
                                }
                            }),
                        )
                    } else {
                        ("404 Not Found", serde_json::json!({ "error": "not_found" }))
                    };
                    let payload = serde_json::to_vec(&resp_json).unwrap();
                    let out = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                        payload.len()
                    );
                    let _ = sock.write_all(out.as_bytes()).await;
                    let _ = sock.write_all(&payload).await;
                });
            }
        });

        let tmp = tempfile::TempDir::new().unwrap();
        let data_dir = tmp.path().to_path_buf();
        let pname = "gw-wake-personal";
        let tok_path = data_dir.join(format!("token-{pname}.txt"));
        std::fs::write(&tok_path, "tok-wake").unwrap();
        crate::profiles::ProfileStore::new(data_dir.clone())
            .upsert(crate::profiles::ProfileRecord {
                name: pname.to_owned(),
                url: gw_url.clone(),
                workspace: Some("personal".to_owned()),
                token_file: Some(tok_path.display().to_string()),
                label: Some("Cloud Gateway".to_owned()),
                token_id: None,
                owner_node: None,
                owner_signing_pubkey_b64: None,
                hpke_public_key_b64: None,
                hpke_thumbprint: None,
                expires_at_unix: Some(4_000_000_000),
                refresh_supported: false,
            })
            .unwrap();
        crate::gateway_client::StoredOAuthSession {
            gateway_url: gw_url,
            workspace: "personal".to_owned(),
            client_id: "cli-wake".to_owned(),
            access_token: "tok-wake".to_owned(),
            refresh_token: None,
            expires_at_unix: Some(4_000_000_000),
            ca_bundle_path: None,
            drop_target: None,
            owner_signing_pubkey_b64: None,
            account_sub: Some("joachim@example.com".to_owned()),
            sender_registered_for_gen: None,
        }
        .save_0600(&data_dir.join(format!("oauth-{pname}.json")))
        .unwrap();

        let outbox = crate::outbox::OutboxStore::new(data_dir.clone()).unwrap();
        outbox
            .enqueue_blob_bytes(crate::outbox::BlobCapture {
                event_id: Some("evt-wait-png".to_owned()),
                workspace: Some("personal".to_owned()),
                target_id: Some(format!("remote:{pname}")),
                filename: "waiting.png".to_owned(),
                mime: "image/png".to_owned(),
                bytes: b"\x89PNG\r\n\x1a\nWAIT-FOR-LAPTOP".to_vec(),
                title: Some("waiting.png".to_owned()),
                label_skill: None,
                conversation: None,
            })
            .unwrap();

        let sender = HttpCaptureSender::new(data_dir, None, format!("remote:{pname}"));
        let rep1 = outbox.flush_with_receipts(&sender, |it| sender.pinned_target(it));
        assert_eq!(rep1.sent, 0);
        assert_eq!(rep1.remaining, 1);
        let queued = outbox.list().unwrap();
        assert_eq!(
            queued[0].delivery_state,
            crate::outbox::DeliveryState::SavedLocal
        );
        assert!(queued[0].action_label.is_none());
        let summary = OutboxSummary::from_item(&queued[0]);
        let err_text = summary.error.as_deref().unwrap_or("");
        assert_eq!(err_text, "Waiting for your computer to reconnect");
        for forbidden in [
            "export-drop-key",
            "HPKE",
            "pinned desktop key",
            "NODE_OFFLINE",
            "503",
        ] {
            assert!(
                !err_text.contains(forbidden),
                "must not contain `{forbidden}`: {err_text}"
            );
        }

        // Desktop comes online -> automatic flush (include_needs_attention = false) delivers cleanly!
        offline.store(false, Ordering::SeqCst);
        let rep2 = outbox.flush_with_receipts(&sender, |it| sender.pinned_target(it));
        assert_eq!(
            rep2.sent, 1,
            "auto-flush after reconnect failed: {:?}",
            rep2.errors
        );
        assert_eq!(rep2.remaining, 0);
        srv.abort();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn pinned_oauth_profile_refuses_silent_overwrite_on_key_mismatch_and_forged_descriptor() {
        use base64::Engine as _;
        use base64::engine::general_purpose::URL_SAFE_NO_PAD;
        use p256::ecdsa::signature::Signer as _;
        use p256::ecdsa::{Signature, SigningKey};
        use p256::elliptic_curve::rand_core::OsRng;

        let tmp = tempfile::TempDir::new().unwrap();
        let data_dir = tmp.path().to_path_buf();
        let gw_url = "https://gateway.escurel.io";

        let sk_a = SigningKey::random(&mut OsRng);
        let pub_a = URL_SAFE_NO_PAD.encode(sk_a.verifying_key().to_encoded_point(false).as_bytes());
        let hpke_a = escurel_offline_drop::HpkeKeypair::generate("node-a", 1).unwrap();
        let desc_a = hpke_a.public_descriptor();

        let sk_b = SigningKey::random(&mut OsRng);
        let pub_b = URL_SAFE_NO_PAD.encode(sk_b.verifying_key().to_encoded_point(false).as_bytes());
        let hpke_b = escurel_offline_drop::HpkeKeypair::generate("node-b", 1).unwrap();
        let desc_b = hpke_b.public_descriptor();

        // 1) Forged signature on descriptor MUST fail closed!
        let bad_sig_json = serde_json::json!({
            "gateway_url": gw_url,
            "gateway_origin": gw_url,
            "tenant_id": "t_1",
            "node_id": "node-b",
            "enrollment_gen": 1,
            "enc_kid": desc_b.enc_kid,
            "hpke_public_key_b64url": desc_b.public_key_b64url,
            "hpke_alg": desc_b.alg,
            "owner_signing_pubkey_b64": pub_b,
            "descriptor_sig": URL_SAFE_NO_PAD.encode([0u8; 64]),
        });
        assert!(
            crate::gateway_client::parse_and_validate_drop_key_descriptor(
                &bad_sig_json,
                gw_url,
                "personal",
                true,
            )
            .is_err()
        );

        // 2) Wrong gateway_origin MUST fail closed even with a valid signature!
        let wrong_origin = "https://evil.example";
        let wrong_msg = format!(
            "escurel-drop-key-descriptor/1\n{wrong_origin}\nt_1\nnode-b\n1\n{}\n{}\n{}\n{pub_b}",
            desc_b.enc_kid, desc_b.public_key_b64url, desc_b.alg,
        );
        let wrong_sig: Signature = sk_b.sign(wrong_msg.as_bytes());
        let wrong_origin_json = serde_json::json!({
            "gateway_origin": wrong_origin,
            "tenant_id": "t_1",
            "node_id": "node-b",
            "enrollment_gen": 1,
            "enc_kid": desc_b.enc_kid,
            "hpke_public_key_b64url": desc_b.public_key_b64url,
            "hpke_alg": desc_b.alg,
            "owner_signing_pubkey_b64": pub_b,
            "descriptor_sig": URL_SAFE_NO_PAD.encode(wrong_sig.to_bytes()),
        });
        assert!(
            crate::gateway_client::parse_and_validate_drop_key_descriptor(
                &wrong_origin_json,
                gw_url,
                "personal",
                true,
            )
            .is_err()
        );

        // 3) Valid descriptor for key B MUST NOT overwrite an existing pin for key A!
        let pname = "gw-pinned-a";
        let oauth_path = data_dir.join(format!("oauth-{pname}.json"));
        crate::gateway_client::StoredOAuthSession {
            gateway_url: gw_url.to_owned(),
            workspace: "personal".to_owned(),
            client_id: "cli-a".to_owned(),
            access_token: "tok-a".to_owned(),
            refresh_token: None,
            expires_at_unix: Some(4_000_000_000),
            ca_bundle_path: None,
            drop_target: Some(crate::gateway_client::OfflineDropTarget {
                gateway_url: gw_url.to_owned(),
                tenant_id: "t_1".to_owned(),
                node_id: "node-a".to_owned(),
                enrollment_gen: 1,
                enc_kid: desc_a.enc_kid.clone(),
                hpke_public_key_b64url: desc_a.public_key_b64url.clone(),
                workspace: "personal".to_owned(),
            }),
            owner_signing_pubkey_b64: Some(pub_a.clone()),
            account_sub: Some("joachim@example.com".to_owned()),
            sender_registered_for_gen: None,
        }
        .save_0600(&oauth_path)
        .unwrap();

        let good_b_msg = format!(
            "escurel-drop-key-descriptor/1\n{gw_url}\nt_1\nnode-b\n1\n{}\n{}\n{}\n{pub_b}",
            desc_b.enc_kid, desc_b.public_key_b64url, desc_b.alg,
        );
        let good_b_sig: Signature = sk_b.sign(good_b_msg.as_bytes());
        let good_b_json = serde_json::json!({
            "gateway_origin": gw_url,
            "tenant_id": "t_1",
            "node_id": "node-b",
            "enrollment_gen": 1,
            "enc_kid": desc_b.enc_kid,
            "hpke_public_key_b64url": desc_b.public_key_b64url,
            "hpke_alg": desc_b.alg,
            "owner_signing_pubkey_b64": pub_b,
            "descriptor_sig": URL_SAFE_NO_PAD.encode(good_b_sig.to_bytes()),
            "sender_registered": true,
        });
        let validated_b = crate::gateway_client::parse_and_validate_drop_key_descriptor(
            &good_b_json,
            gw_url,
            "personal",
            true,
        )
        .unwrap();
        let err = crate::gateway_client::tofu_pin_drop_key(&data_dir, pname, &validated_b)
            .await
            .expect_err("must refuse silent overwrite of existing different pin");
        assert!(err.contains("security key changed"));
        assert!(!err.contains("export-drop-key"));
        // Verify original pin for key A is completely untouched on disk!
        let reloaded = crate::gateway_client::StoredOAuthSession::load(&oauth_path).unwrap();
        assert_eq!(reloaded.drop_target.as_ref().unwrap().node_id, "node-a");
        assert_eq!(
            reloaded.owner_signing_pubkey_b64.as_deref(),
            Some(pub_a.as_str())
        );

        // 4) Unsupported hpke_alg MUST fail closed even with a valid ES256 signature!
        let bad_alg = "DHKEM(X25519,HKDF-SHA256)/HKDF-SHA256/ChaCha20Poly1305";
        let bad_alg_msg = format!(
            "escurel-drop-key-descriptor/1\n{gw_url}\nt_1\nnode-b\n1\n{}\n{}\n{bad_alg}\n{pub_b}",
            desc_b.enc_kid, desc_b.public_key_b64url,
        );
        let bad_alg_sig: Signature = sk_b.sign(bad_alg_msg.as_bytes());
        let bad_alg_json = serde_json::json!({
            "gateway_origin": gw_url,
            "tenant_id": "t_1",
            "node_id": "node-b",
            "enrollment_gen": 1,
            "enc_kid": desc_b.enc_kid,
            "hpke_public_key_b64url": desc_b.public_key_b64url,
            "hpke_alg": bad_alg,
            "owner_signing_pubkey_b64": pub_b,
            "descriptor_sig": URL_SAFE_NO_PAD.encode(bad_alg_sig.to_bytes()),
        });
        assert!(
            crate::gateway_client::parse_and_validate_drop_key_descriptor(
                &bad_alg_json,
                gw_url,
                "personal",
                true,
            )
            .is_err()
        );
        assert!(
            crate::gateway_client::parse_and_validate_drop_key_descriptor(
                &bad_alg_json,
                gw_url,
                "personal",
                false,
            )
            .is_err()
        );
    }

    #[test]
    fn outbox_summary_sanitizes_legacy_jargon_errors() {
        let legacy = crate::outbox::humanize_outbox_error(
            "gateway profile `gw-abc-personal` is missing pinned desktop key descriptor; import `escurel gateway export-drop-key` first",
        );
        assert_eq!(legacy, "Waiting for your computer to reconnect");
        for forbidden in ["export-drop-key", "HPKE", "pinned desktop key"] {
            assert!(!legacy.contains(forbidden));
        }
        assert_eq!(
            crate::outbox::humanize_outbox_error(
                "on_its_way: queued encrypted offline drop drop-123 (awaiting desktop receipt)"
            ),
            "Waiting for your computer to come online"
        );
        assert_eq!(
            crate::outbox::humanize_outbox_error("HTTP 413: payload too large"),
            "This file is too large to send."
        );
        assert_eq!(
            crate::outbox::humanize_outbox_error(
                "OAuth token refresh rejected (HTTP 401): invalid_grant"
            ),
            "Your sign-in expired. Please sign in again."
        );
        assert!(
            crate::outbox::humanize_outbox_error("owner receipt ES256 verification failed")
                .contains("security key changed")
        );
    }

    #[test]
    fn remove_remote_gateway_revokes_oauth_token_best_effort_before_deleting() {
        let dir = TempDir::new().unwrap();
        let data_dir = dir.path().to_path_buf();

        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let captured = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
        let cap_clone = std::sync::Arc::clone(&captured);
        let srv = std::thread::spawn(move || {
            listener.set_nonblocking(false).unwrap();
            if let Ok((mut stream, _)) = listener.accept() {
                stream
                    .set_read_timeout(Some(Duration::from_secs(3)))
                    .unwrap();
                let mut buf = vec![0u8; 4096];
                let n = stream.read(&mut buf).unwrap_or(0);
                cap_clone
                    .lock()
                    .unwrap()
                    .push(String::from_utf8_lossy(&buf[..n]).into_owned());
                let _ = stream.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
                );
            }
        });

        let gw_url = format!("http://{addr}");
        let tok_path = data_dir.join("token-gw-revoke.txt");
        let oauth_path = data_dir.join("oauth-gw-revoke.json");
        std::fs::write(&tok_path, "acc-tok-1").unwrap();
        let session = crate::gateway_client::StoredOAuthSession {
            gateway_url: gw_url.clone(),
            workspace: "personal".to_owned(),
            client_id: "cli-revoke-1".to_owned(),
            access_token: "acc-tok-1".to_owned(),
            refresh_token: Some("t1.fam1.secretrefresh".to_owned()),
            expires_at_unix: Some(4_102_444_800),
            ca_bundle_path: None,
            drop_target: None,
            owner_signing_pubkey_b64: None,
            account_sub: Some("u_alice".to_owned()),
            sender_registered_for_gen: None,
        };
        session.save_0600(&oauth_path).unwrap();
        upsert_remote_gateway(
            &data_dir,
            RemoteGatewayProfile {
                name: "gw-revoke".to_owned(),
                url: gw_url,
                workspace: Some("personal".to_owned()),
                token_file: Some(tok_path.display().to_string()),
            },
        )
        .unwrap();

        let remaining = remove_remote_gateway(&data_dir, "gw-revoke").unwrap();
        assert!(remaining.is_empty());
        assert!(!oauth_path.exists());
        assert!(!tok_path.exists());

        // Poke listener if remove_remote_gateway didn't connect (so RED test doesn't hang!).
        if captured.lock().unwrap().is_empty() {
            let _ = std::net::TcpStream::connect(addr);
        }
        srv.join().unwrap();

        let reqs = captured.lock().unwrap();
        assert_eq!(
            reqs.len(),
            1,
            "remove_remote_gateway must call POST /oauth/revoke before deleting local OAuth session"
        );
        assert!(
            reqs[0].starts_with("POST /oauth/revoke "),
            "expected POST /oauth/revoke, got: {}",
            reqs[0]
        );
        assert!(
            reqs[0].contains("token=t1.fam1.secretrefresh")
                && reqs[0].contains("client_id=cli-revoke-1"),
            "expected RFC 7009 token & client_id form params, got: {}",
            reqs[0]
        );
    }

    #[test]
    fn call_remote_mcp_prefers_workspace_override_over_profile_default() {
        let dir = TempDir::new().unwrap();
        let data_dir = dir.path().join("app-data");
        let token = "tok_multi_kb_switch_778899";
        let token_file = dir.path().join("remote.token");
        write_test_token_0600(&token_file, &format!("{token}\n"));

        let ok_resp = |ws: &str| {
            let rpc_resp = serde_json::json!({
                "jsonrpc": "2.0",
                "id": 1,
                "result": { "structuredContent": { "workspace": ws } }
            });
            let body = serde_json::to_string(&rpc_resp).unwrap();
            format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            )
            .into_bytes()
        };

        // 1) Explicit workspace_override ("supplier-lead-times") MUST override profile.workspace ("personal").
        let (url1, rx1, h1) = spawn_mock_mcp_server(ok_resp("supplier-lead-times"));
        let target1 = GatewayTarget::Remote(RemoteGatewayProfile {
            name: "gw-multi".to_owned(),
            url: url1,
            workspace: Some("personal".to_owned()),
            token_file: Some(token_file.to_string_lossy().into_owned()),
        });
        let res1 = call_mcp_for_target(
            &data_dir,
            None,
            &target1,
            Some("supplier-lead-times"),
            "tools/call",
            Some(serde_json::json!({ "name": "list_skills", "arguments": {} })),
        )
        .expect("switched workspace call succeeds");
        h1.join().unwrap();
        let req1 = rx1.recv().unwrap();
        assert!(
            req1.starts_with("POST /w/supplier-lead-times/mcp HTTP/1.1\r\n"),
            "workspace_override MUST take precedence over profile.workspace, got: {req1}"
        );
        assert_eq!(
            res1["structuredContent"]["workspace"],
            "supplier-lead-times"
        );

        // 2) None / blank workspace_override falls back cleanly to profile.workspace ("personal").
        let (url2, rx2, h2) = spawn_mock_mcp_server(ok_resp("personal"));
        let target2 = GatewayTarget::Remote(RemoteGatewayProfile {
            name: "gw-multi".to_owned(),
            url: url2,
            workspace: Some("personal".to_owned()),
            token_file: Some(token_file.to_string_lossy().into_owned()),
        });
        let _ = call_mcp_for_target(
            &data_dir,
            None,
            &target2,
            Some("   "),
            "tools/call",
            Some(serde_json::json!({ "name": "list_skills", "arguments": {} })),
        )
        .expect("blank override falls back to profile workspace");
        h2.join().unwrap();
        let req2 = rx2.recv().unwrap();
        assert!(
            req2.starts_with("POST /w/personal/mcp HTTP/1.1\r\n"),
            "blank workspace_override must fall back to profile.workspace, got: {req2}"
        );
    }
}
