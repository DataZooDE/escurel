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
}

impl From<String> for McpCallError {
    fn from(message: String) -> Self {
        Self {
            message,
            code: None,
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

/// Summary of a single configured workspace returned by `escurel status` or
/// `escurel workspace list`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceSummary {
    pub name: String,
    pub is_default: bool,
    pub sync_path: Option<String>,
    pub sync_kind: Option<String>,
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
    Codex,
    Vscode,
}

impl ClientTarget {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ClaudeDesktop => "claude-desktop",
            Self::ClaudeCode => "claude-code",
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
        .map(str::to_owned);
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
    let sync_conflict_count = conflicts_val.and_then(count_conflict_value).unwrap_or(0);
    let mut sync_conflict_paths = Vec::new();
    if let Some(cv) = conflicts_val {
        extract_conflict_paths(cv, &mut sync_conflict_paths);
    }

    Some(WorkspaceSummary {
        name,
        is_default,
        sync_path,
        sync_kind,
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

    Ok(ReadyzSummary {
        retrieval_mode,
        sync_conflict_count: watch_conflicts + peer_conflicts + direct_conflicts,
        sync_conflict_paths,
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

/// Detect installed and connected status for all 4 supported AI clients without mutating files.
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

    // 3. Codex
    let codex_dir = non_empty_env(env, "CODEX_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".codex"));
    let codex_cfg = codex_dir.join("config.toml");
    let codex_bin_names: &[&str] = if os == TargetOs::Windows {
        &["codex.exe", "codex.cmd", "codex"]
    } else {
        &["codex"]
    };
    let codex_installed =
        codex_cfg.is_file() || codex_dir.is_dir() || find_binary_on_path(os, env, codex_bin_names);
    let codex_connected = codex_cfg.is_file() && toml_has_escurel_mcp_server(&codex_cfg);

    // 4. VS Code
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

fn configure_no_window(cmd: &mut Command) {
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

/// Build CLI arguments for `escurel ingest <paths...> --recursive`.
///
/// Returns an empty `Vec` when `paths` is empty.
#[must_use]
pub fn build_ingest_args(paths: &[PathBuf]) -> Vec<String> {
    if paths.is_empty() {
        return Vec::new();
    }
    let mut args = Vec::with_capacity(paths.len() + 2);
    args.push("ingest".to_owned());
    for p in paths {
        args.push(p.to_string_lossy().into_owned());
    }
    args.push("--recursive".to_owned());
    args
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
        return PathBuf::from(home).join(rest);
    }
    if os == TargetOs::Windows
        && let Some(rest) = trimmed.strip_prefix("~\\")
    {
        return PathBuf::from(home).join(rest);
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
pub fn run_doctor(bin: &Path) -> Result<Value, CliError> {
    run_cli_json_value(bin, &["doctor".to_owned()])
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

/// Invoke `escurel ingest <paths...> --recursive`.
pub fn run_ingest(bin: &Path, paths: &[PathBuf]) -> Result<Value, CliError> {
    let args = build_ingest_args(paths);
    if args.is_empty() {
        return Err(CliError::new("no files or folders provided for ingest"));
    }
    run_cli_json_value(bin, &args)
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

fn read_server_lock_url(data_dir: &Path) -> Result<String, String> {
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
pub fn upsert_remote_gateway(
    data_dir: &Path,
    profile: RemoteGatewayProfile,
) -> Result<Vec<RemoteGatewayProfile>, String> {
    let valid = validate_remote_gateway_profile(profile)?;
    let mut profiles = load_remote_gateways(data_dir)?;
    if let Some(existing) = profiles.iter_mut().find(|p| p.name == valid.name) {
        *existing = valid;
    } else {
        profiles.push(valid);
    }
    save_remote_gateways(data_dir, &profiles)?;
    Ok(profiles)
}

/// Remove a named remote gateway profile from `<data_dir>/remote_gateways.json`.
pub fn remove_remote_gateway(
    data_dir: &Path,
    name: &str,
) -> Result<Vec<RemoteGatewayProfile>, String> {
    let trimmed = name.trim();
    let mut profiles = load_remote_gateways(data_dir)?;
    profiles.retain(|p| p.name != trimmed);
    save_remote_gateways(data_dir, &profiles)?;
    Ok(profiles)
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
        return Err(redact(&msg).into());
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
        });
    }

    envelope
        .get("result")
        .cloned()
        .ok_or_else(|| "MCP response missing JSON-RPC result".to_owned().into())
}

fn curl_escape_config_value(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' | '\r' => {}
            other => out.push(other),
        }
    }
    out
}

fn build_curl_mcp_config(full_url: &str, token: Option<&str>, req_body: &str) -> String {
    let mut cfg = format!("url = \"{}\"\n", curl_escape_config_value(full_url));
    if let Some(t) = token
        && !t.is_empty()
    {
        cfg.push_str(&format!(
            "header = \"Authorization: Bearer {}\"\n",
            curl_escape_config_value(t)
        ));
    }
    cfg.push_str(&format!(
        "data-raw = \"{}\"\n",
        curl_escape_config_value(req_body)
    ));
    cfg
}

fn send_https_mcp_post(
    full_url: &str,
    token: Option<&str>,
    req_body: &str,
) -> Result<Value, McpCallError> {
    use std::process::Stdio;
    let redact = |s: &str| match token {
        Some(t) => redact_token(s, t),
        None => s.to_owned(),
    };

    // Pass URL, Authorization header, and JSON body through stdin (--config -)
    // so neither bearer tokens nor user page/chat content appear in process argv.
    let cfg = build_curl_mcp_config(full_url, token, req_body);

    let mut curl_cmd = Command::new("curl");
    curl_cmd
        .args([
            "-sS",
            "--proto",
            "=https",
            "--max-time",
            "30",
            "--max-redirs",
            "0",
            "-X",
            "POST",
            "-H",
            "Content-Type: application/json",
            "-H",
            "Accept: application/json, text/event-stream",
            "-w",
            "\n__ESCUREL_META__%{http_code}\t%{content_type}",
            "--config",
            "-",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    configure_no_window(&mut curl_cmd);
    let mut child = curl_cmd
        .spawn()
        .map_err(|e| redact(&format!("HTTPS MCP request unavailable (curl error: {e})")))?;

    if let Some(mut stdin) = child.stdin.take() {
        let _ = stdin.write_all(cfg.as_bytes());
    }
    let output = child
        .wait_with_output()
        .map_err(|e| redact(&format!("HTTPS MCP request failed: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        let detail = stderr.trim();
        let msg = if detail.is_empty() {
            "remote gateway unreachable".to_owned()
        } else {
            format!("remote gateway request failed: {detail}")
        };
        return Err(redact(&msg).into());
    }

    let stdout = String::from_utf8(output.stdout)
        .map_err(|_| "MCP response body was not valid UTF-8".to_owned())?;
    let (body_text, meta) = stdout
        .rsplit_once("\n__ESCUREL_META__")
        .ok_or_else(|| "malformed HTTPS MCP response metadata".to_owned())?;
    let (code_str, content_type) = meta.split_once('\t').unwrap_or((meta, ""));
    let status_code: u16 = code_str
        .trim()
        .parse()
        .map_err(|_| "invalid HTTP status code from remote gateway".to_owned())?;

    parse_mcp_http_response(status_code, content_type.trim(), body_text, token)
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

fn normalize_remote_base_and_suffix(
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
    let effective_ws = profile
        .workspace
        .as_deref()
        .or(workspace_override)
        .map(str::trim)
        .filter(|s| !s.is_empty());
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
    let req_body = serde_json::to_string(&rpc_req)
        .map_err(|e| format!("failed to serialize MCP request: {e}"))?;

    if let Some(rest) = base_url.strip_prefix("http://") {
        let (authority, path_prefix) = split_url_authority_and_path(rest);
        let (host, port) = parse_loopback_http_host_port(&format!("http://{authority}"))
            .ok_or_else(|| {
                "refusing plain http:// remote gateway on non-loopback host".to_owned()
            })?;
        let full_path = format!("{}{mcp_suffix}", path_prefix.trim_end_matches('/'));
        send_loopback_mcp_post(&host, port, &full_path, token_owned.as_deref(), &req_body)
    } else {
        let full_url = format!("{base_url}{mcp_suffix}");
        send_https_mcp_post(&full_url, token_owned.as_deref(), &req_body)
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
        GatewayTarget::Remote(profile) => call_remote_mcp(profile, workspace, method, params),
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

fn loopback_http_get(host: &str, port: u16, path: &str) -> Option<String> {
    let timeout = Duration::from_millis(800);
    let addrs = (host, port).to_socket_addrs().ok()?;
    let mut stream = connect_first_loopback(addrs, timeout)?;
    stream.set_read_timeout(Some(timeout)).ok()?;
    stream.set_write_timeout(Some(timeout)).ok()?;
    let req = format!("GET {path} HTTP/1.0\r\nHost: {host}:{port}\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).ok()?;
    let mut buf = Vec::new();
    stream.take(256 * 1024).read_to_end(&mut buf).ok()?;
    let text = String::from_utf8(buf).ok()?;
    let (_, body) = text.split_once("\r\n\r\n")?;
    Some(body.to_owned())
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
    let mut total_conflicts = 0usize;
    let mut saw_any = false;
    for ws in &mut status.workspaces {
        let path = format!("/w/{}/readyz", ws.name);
        if let Some(body) = loopback_http_get(&host, port, &path)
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
            PathBuf::from(r"C:\Users\alice").join(r"Escurel\personal")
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
        assert!(build_ingest_args(&[]).is_empty());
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

        // Empty home -> all 4 not detected.
        let empty = detect_ai_clients_for(TargetOs::Linux, &env, home);
        assert_eq!(empty.len(), 4);
        assert_eq!(
            empty.iter().map(|c| c.id.as_str()).collect::<Vec<_>>(),
            vec!["claude-desktop", "claude-code", "codex", "vscode"]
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
    fn normalize_remote_mcp_url_avoids_double_mcp_suffix_and_curl_config_hides_body() {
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

        let body = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"text":"a\"b\\c"}}"#;
        let cfg = build_curl_mcp_config("https://team.example/mcp", Some("tok_abc"), body);
        assert!(cfg.contains("url = \"https://team.example/mcp\""));
        assert!(cfg.contains("header = \"Authorization: Bearer tok_abc\""));
        assert!(cfg.contains("data-raw = \""));
        assert!(cfg.contains(r#"\\\"b\\\\c"#));

        // Loopback round-trip with trailing /mcp on profile URL must NOT send /mcp/mcp.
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
        let target = GatewayTarget::Remote(RemoteGatewayProfile {
            name: "trailing-mcp".to_owned(),
            url: format!("{url}/mcp"),
            workspace: None,
            token_file: None,
        });
        call_mcp_for_target(&data_dir, None, &target, None, "tools/list", None)
            .expect("trailing /mcp roundtrip succeeds");
        handle.join().unwrap();
        let req = rx.recv().unwrap();
        assert!(
            req.starts_with("POST /mcp HTTP/1.1\r\n"),
            "double /mcp appended: {req}"
        );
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
}
