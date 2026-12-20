//! Pure-Rust bridge wrapping the `escurel` CLI binary and JSON output parsing.
//!
//! No backend logic is duplicated here: every operation delegates to the
//! resolved `escurel` binary (or inspects its JSON output / loopback `/readyz`
//! payload).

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
    pub config_path: Option<String>,
    pub data_dir: Option<String>,
    pub initialized: bool,
    pub workspaces: Vec<WorkspaceSummary>,
}

/// Parsed subset of `GET /w/<name>/readyz`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadyzSummary {
    pub retrieval_mode: Option<String>,
    pub sync_conflict_count: usize,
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
        TargetOs::Windows => non_empty_env(env, "USERPROFILE").or_else(|| non_empty_env(env, "HOME")),
        TargetOs::MacOs | TargetOs::Linux => non_empty_env(env, "HOME"),
    };
    home.map(|h| PathBuf::from(h).join("Escurel"))
}

/// Default visible Escurel root folder for the current OS.
#[must_use]
pub fn default_escurel_root(env: &dyn EnvLookup) -> Option<PathBuf> {
    default_escurel_root_for(TargetOs::current(), env)
}

fn app_data_bin_current(os: TargetOs, env: &dyn EnvLookup) -> Option<PathBuf> {
    let base = match os {
        TargetOs::MacOs => non_empty_env(env, "HOME").map(|h| {
            PathBuf::from(h)
                .join("Library")
                .join("Application Support")
                .join("escurel")
        }),
        TargetOs::Linux => non_empty_env(env, "XDG_DATA_HOME")
            .map(|x| PathBuf::from(x).join("escurel"))
            .or_else(|| {
                non_empty_env(env, "HOME")
                    .map(|h| PathBuf::from(h).join(".local").join("share").join("escurel"))
            }),
        TargetOs::Windows => non_empty_env(env, "LOCALAPPDATA")
            .map(|l| PathBuf::from(l).join("escurel"))
            .or_else(|| {
                non_empty_env(env, "USERPROFILE")
                    .map(|u| PathBuf::from(u).join("AppData").join("Local").join("escurel"))
            }),
    }?;
    Some(base.join("bin").join("current").join(os.exe_name()))
}

/// Resolve the `escurel` CLI binary for the current OS.
///
/// Priority order:
/// 1. `ESCUREL_BIN` environment variable
/// 2. Sibling binary beside `escurel-desktop` (`exe_dir`)
/// 3. OS app-data cache (`<data_dir>/bin/current/escurel[.exe]`)
/// 4. `PATH`
#[must_use]
pub fn find_escurel_binary(env: &dyn EnvLookup, exe_dir: Option<&Path>) -> Option<PathBuf> {
    find_escurel_binary_for(TargetOs::current(), env, exe_dir, |p| p.is_file())
}

/// Resolve the `escurel` CLI binary for a specific [`TargetOs`] and file predicate.
#[must_use]
pub fn find_escurel_binary_for(
    os: TargetOs,
    env: &dyn EnvLookup,
    exe_dir: Option<&Path>,
    is_file: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    // 1. Explicit ESCUREL_BIN override.
    if let Some(explicit) = non_empty_env(env, "ESCUREL_BIN") {
        let p = PathBuf::from(explicit);
        if is_file(&p) {
            return Some(p);
        }
    }

    let exe_name = os.exe_name();

    // 2. Sibling binary next to escurel-desktop.
    if let Some(dir) = exe_dir {
        let sibling = dir.join(exe_name);
        if is_file(&sibling) {
            return Some(sibling);
        }
    }

    // 3. OS app-data cached binary.
    if let Some(cached) = app_data_bin_current(os, env)
        && is_file(&cached)
    {
        return Some(cached);
    }

    // 4. PATH fallback.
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

fn count_conflict_value(v: &Value) -> Option<usize> {
    match v {
        Value::Number(n) => n.as_u64().and_then(|u| usize::try_from(u).ok()),
        Value::Array(arr) => Some(arr.len()),
        _ => None,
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
    let sync_conflict_count = obj
        .get("sync_conflicts")
        .or_else(|| obj.get("conflict_count"))
        .and_then(count_conflict_value)
        .unwrap_or(0);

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
    })
}

/// Parse JSON emitted by `escurel status`.
pub fn parse_status_json(raw: &str) -> Result<DaemonStatus, CliError> {
    let val: Value =
        serde_json::from_str(raw).map_err(|e| CliError::new(format!("invalid status JSON: {e}")))?;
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
        .or_else(|| obj.get("conflict_count"))
        .and_then(count_conflict_value);
    let sync_conflict_count = match top_level_conflicts {
        Some(n) => n,
        None => workspaces.iter().map(|w| w.sync_conflict_count).sum(),
    };

    let initialized = !workspaces.is_empty() || resolved_active.is_some();

    Ok(DaemonStatus {
        state,
        running,
        stale_lock,
        listen_url,
        pid,
        active_workspace: resolved_active,
        retrieval_mode,
        sync_conflict_count,
        config_path,
        data_dir,
        initialized,
        workspaces,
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

    let obj = val
        .as_object()
        .ok_or_else(|| CliError::new("expected JSON object or array from `escurel workspace list`"))?;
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

    let watch_conflicts = obj
        .get("watch")
        .and_then(|w| w.get("conflicts"))
        .and_then(count_conflict_value)
        .unwrap_or(0);
    let peer_conflicts = obj
        .get("peer_sync")
        .and_then(|p| p.get("conflicts"))
        .and_then(count_conflict_value)
        .unwrap_or(0);
    let direct_conflicts = obj
        .get("sync_conflicts")
        .and_then(count_conflict_value)
        .unwrap_or(0);

    Ok(ReadyzSummary {
        retrieval_mode,
        sync_conflict_count: watch_conflicts + peer_conflicts + direct_conflicts,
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
        ("google_drive", "Google Drive (My Drive)", home.join("My Drive")),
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
            let Some(name) = child.file_name().and_then(|n| n.to_str()).map(str::to_owned) else {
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

/// Expand a leading `~` or `~/` (or `~\` on Windows) against the user's home directory.
#[must_use]
pub fn expand_tilde_for(raw: &str, os: TargetOs, env: &dyn EnvLookup) -> PathBuf {
    let trimmed = raw.trim();
    let home = match os {
        TargetOs::Windows => non_empty_env(env, "USERPROFILE").or_else(|| non_empty_env(env, "HOME")),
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

/// Invoke `escurel` with the given arguments and return its stdout.
pub fn run_cli(bin: &Path, args: &[String]) -> Result<String, CliError> {
    let output = Command::new(bin)
        .args(args)
        .output()
        .map_err(|e| CliError::new(format!("failed to execute {}: {e}", bin.display())))?;

    let stdout = String::from_utf8_lossy(&output.stdout).into_owned();
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();
    if !output.status.success() {
        let detail = if !stderr.trim().is_empty() {
            stderr.trim().to_owned()
        } else if !stdout.trim().is_empty() {
            stdout.trim().to_owned()
        } else {
            format!("exit status {}", output.status)
        };
        return Err(CliError::new(detail));
    }
    Ok(stdout)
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
    let is_loopback = host.eq_ignore_ascii_case("localhost")
        || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback());
    is_loopback.then(|| (host.to_owned(), port))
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
            if ws.retrieval_mode.is_none() {
                ws.retrieval_mode = rz.retrieval_mode;
            }
        }
        total_conflicts += ws.sync_conflict_count;
    }
    if saw_any {
        status.sync_conflict_count = status.sync_conflict_count.max(total_conflicts);
        if status.retrieval_mode.is_none() {
            status.retrieval_mode = status
                .active_workspace
                .as_deref()
                .and_then(|name| {
                    status
                        .workspaces
                        .iter()
                        .find(|w| w.name == name)
                        .and_then(|w| w.retrieval_mode.clone())
                });
        }
    }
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
                "default_workspace": null,
                "workspaces": []
            }"#,
        )
        .expect("uninit status");
        assert_eq!(uninit.state, DaemonState::Stopped);
        assert!(!uninit.initialized);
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
        std::fs::create_dir_all(home.join("Library/Mobile Documents/com~apple~CloudDocs"))
            .unwrap();
        std::fs::create_dir_all(home.join("Dropbox")).unwrap();
        std::fs::create_dir_all(home.join("Documents/MyVault/.obsidian")).unwrap();
        std::fs::create_dir_all(home.join("OneDrive/WorkVault/.obsidian")).unwrap();
        // Unrelated directory should NOT be detected
        std::fs::create_dir_all(home.join("Documents/RandomFolder")).unwrap();

        let detected = detect_sync_folders(home);
        let providers: Vec<&str> = detected.iter().map(|d| d.provider.as_str()).collect();
        let paths: Vec<PathBuf> = detected.iter().map(|d| d.path.clone()).collect();

        assert!(providers.contains(&"onedrive"), "missing onedrive: {providers:?}");
        assert!(
            providers.contains(&"google_drive"),
            "missing google_drive: {providers:?}"
        );
        assert!(providers.contains(&"icloud"), "missing icloud: {providers:?}");
        assert!(providers.contains(&"dropbox"), "missing dropbox: {providers:?}");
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
            config_path: None,
            data_dir: None,
            initialized: true,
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
    #[test]
    fn cli_runners_execute_binary_and_parse_output() {
        use std::os::unix::fs::PermissionsExt as _;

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
            config_path: None,
            data_dir: None,
            initialized: true,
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
}
