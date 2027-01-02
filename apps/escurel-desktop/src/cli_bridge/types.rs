//! Core types, error definitions, and OS/environment lookup traits for `cli_bridge`.

use std::fmt;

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

    pub(super) const fn exe_name(self) -> &'static str {
        match self {
            Self::Windows => "escurel.exe",
            Self::MacOs | Self::Linux => "escurel",
        }
    }

    pub(super) const fn server_exe_name(self) -> &'static str {
        match self {
            Self::Windows => "escurel-server.exe",
            Self::MacOs | Self::Linux => "escurel-server",
        }
    }

    pub(super) const fn runner_exe_name(self) -> &'static str {
        match self {
            Self::Windows => "escurel-runner.exe",
            Self::MacOs | Self::Linux => "escurel-runner",
        }
    }

    pub(super) const fn echo_harness_exe_name(self) -> &'static str {
        match self {
            Self::Windows => "escurel-echo-harness.exe",
            Self::MacOs | Self::Linux => "escurel-echo-harness",
        }
    }

    pub(super) const fn path_sep(self) -> char {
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

pub(super) fn non_empty_env(env: &dyn EnvLookup, key: &str) -> Option<String> {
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
