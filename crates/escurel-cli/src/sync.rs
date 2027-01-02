//! First-class `escurel sync` CLI command group & atomic crash-recoverable
//! workspace sync migration engine.
//!
//! Wire contracts (`SyncHealthState`, `SyncHealthReport`, `MaintenanceLockStatus`,
//! `SyncMigrationJournal`, `POST /w/{ws}/sync/trigger`) follow the frozen v1
//! schemas shared across `escurel-local`, `escurel-server`, `escurel-cli`, and
//! `escurel-desktop`.

use std::collections::{BTreeMap, BTreeSet};
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand, ValueEnum};
use escurel_local::config::{
    ExcludedPeerSyncKind, PeerSyncKindResolution, is_excluded_system_peer_sync_kind,
    resolve_peer_sync_kinds,
};
use escurel_local::{
    DEFAULT_PEER_SYNC_SECS, LocalConfig, LocalInstanceLock, LockState, REBUILD_CORPUS_MARKER,
    RunnerLockState, ServerLockInfo, SyncSection, WorkspaceLayout, WorkspaceSyncKind, backups_dir,
    create_dir_0700, default_device_name, default_oauth_client_secret, expand_tilde, inspect_lock,
    paths_overlap, process_non_empty_env as non_empty_env, read_oauth_client_secret_file,
    validate_sync_section, verify_token_permissions, write_file_atomic, write_secret_0600,
};
use escurel_storage::remote::device_oauth::{
    DeviceOAuthConfig, DeviceOAuthTokenProvider, StoredToken,
};
use escurel_storage::remote::drive::{DriveConfig, DriveStore};
use escurel_storage::remote::graph::{GraphStore, GraphStoreConfig};
use escurel_storage::remote::sha256_hex;
use escurel_storage::{EntryKind, FsStore, Key, LaneStore, RemoteStore, SecretString, StoreError};
use escurel_types::ignore::IgnoreRules;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use walkdir::WalkDir;

use crate::backup::{create_backup_archive_at, restore_archive_without_lock};
use crate::local::{
    MirrorProviderArg, RunnerCmd, RunnerUpArgs, UpArgs, cmd_runner, cmd_up,
    ensure_visible_workspace_dirs, inspect_runner_lock, load_config, loopback_http_client,
    maintenance_operation, read_local_token, refuse_during_maintenance, resolve_config_path,
    resolve_data_dir, save_config, stop_daemon_for_maintenance, stop_runner_if_running,
    validate_workspace_name,
};
use crate::output::error_text;

pub const MIGRATION_JOURNAL_FILE: &str = "sync-migration.journal.json";
const PEER_STATE_FILE: &str = "peer-state.json";
const WATCH_STATE_FILE: &str = "watch-state.json";
const MAX_CONFLICT_RETRIES: usize = 16;

// ---------------------------------------------------------------------------
// CLI command definitions
// ---------------------------------------------------------------------------

#[derive(Subcommand, Debug)]
pub enum SyncCmd {
    /// Inspect workspace sync configuration, health, OAuth state, and pending migrations.
    Status(SyncStatusArgs),
    /// Trigger an immediate sync pass on the running local daemon.
    Now(SyncNowArgs),
    /// Authenticate with OneDrive or Google Drive via RFC 8628 device flow (daemon stays online).
    Login(SyncLoginArgs),
    /// Configure or safely migrate a workspace's sync backend (with automatic backup & SHA-256 verification).
    #[command(alias = "migrate")]
    Set(SyncSetArgs),
    /// Recover an interrupted sync migration (`--rollback` or `--resume`).
    Recover(SyncRecoverArgs),
}

#[derive(Args, Debug, Default)]
pub struct SyncStatusArgs {}

#[derive(Args, Debug)]
pub struct SyncNowArgs {
    /// Maximum time to wait for the triggered sync pass to complete (milliseconds).
    #[arg(long, default_value_t = 15_000)]
    pub timeout_ms: u64,
}

#[derive(Args, Debug)]
pub struct SyncLoginArgs {
    /// Cloud provider (`onedrive` or `gdrive`).
    #[arg(value_enum)]
    pub provider: MirrorProviderArg,
    /// OAuth 2.0 public client ID (falls back to config.toml, then ESCUREL_ONEDRIVE_CLIENT_ID / ESCUREL_GDRIVE_CLIENT_ID).
    #[arg(long)]
    pub client_id: Option<String>,
    /// Optional path to a file containing the OAuth client secret for Google Drive (never pass raw secrets in argv).
    #[arg(long)]
    pub client_secret_file: Option<PathBuf>,
    /// Remote folder path in OneDrive or Google Drive (defaults to `Escurel/<workspace>`).
    #[arg(long)]
    pub folder: Option<String>,
    /// Human device label used in conflict copy filenames.
    #[arg(long)]
    pub device_name: Option<String>,
    /// Background sync polling interval in seconds (default: 30).
    #[arg(long)]
    pub sync_secs: Option<u64>,
    /// Optional OAuth 2.0 device authorization endpoint override.
    #[arg(long)]
    pub device_code_url: Option<String>,
    /// Optional OAuth 2.0 token endpoint override.
    #[arg(long)]
    pub token_url: Option<String>,
    /// Optional API base URL override.
    #[arg(long)]
    pub api_base: Option<String>,
    /// Stream compact NDJSON events (`device_code`, `authenticated`, `error`) to stdout immediately.
    #[arg(long)]
    pub emit_device_code_json: bool,
    /// Also persist the `[workspaces.<ws>.sync]` section in `config.toml` after sign-in.
    #[arg(long)]
    pub apply_config: bool,
    /// Preview resolved login settings without starting OAuth or writing files.
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncKindArg {
    Local,
    #[value(name = "local_folder", alias = "local-folder", alias = "folder")]
    LocalFolder,
    #[value(name = "onedrive", alias = "graph")]
    Onedrive,
    #[value(name = "gdrive", alias = "drive")]
    Gdrive,
}

impl SyncKindArg {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Local => "local",
            Self::LocalFolder => "local_folder",
            Self::Onedrive => "onedrive",
            Self::Gdrive => "gdrive",
        }
    }

    pub const fn is_cloud(self) -> bool {
        matches!(self, Self::Onedrive | Self::Gdrive)
    }

    pub const fn provider(self) -> Option<MirrorProviderArg> {
        match self {
            Self::Onedrive => Some(MirrorProviderArg::Onedrive),
            Self::Gdrive => Some(MirrorProviderArg::Gdrive),
            Self::Local | Self::LocalFolder => None,
        }
    }

    fn from_kind_str(raw: Option<&str>) -> Self {
        match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
            Some("local_folder" | "local-folder") => Self::LocalFolder,
            Some("onedrive" | "graph") => Self::Onedrive,
            Some("gdrive" | "drive") => Self::Gdrive,
            _ => Self::Local,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourcePolicy {
    #[default]
    Keep,
    Move,
}

impl SourcePolicy {
    const fn as_str(self) -> &'static str {
        match self {
            Self::Keep => "keep",
            Self::Move => "move",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictPolicy {
    #[default]
    #[value(name = "keep-both", alias = "keep_both")]
    #[serde(alias = "keep-both")]
    KeepBoth,
    #[value(name = "prefer-local", alias = "prefer_local")]
    #[serde(alias = "prefer-local")]
    PreferLocal,
    #[value(name = "prefer-remote", alias = "prefer_remote")]
    #[serde(alias = "prefer-remote")]
    PreferRemote,
}

impl ConflictPolicy {
    const fn cli_label(self) -> &'static str {
        match self {
            Self::KeepBoth => "keep-both",
            Self::PreferLocal => "prefer-local",
            Self::PreferRemote => "prefer-remote",
        }
    }
}

#[derive(Args, Debug, Clone)]
pub struct SyncSetArgs {
    /// Target sync backend (`local`, `local_folder`, `onedrive`, or `gdrive`).
    #[arg(long, value_enum)]
    pub kind: SyncKindArg,
    /// Target local directory path (required when `--kind local_folder`).
    #[arg(long)]
    pub path: Option<PathBuf>,
    /// Target remote folder path (for `onedrive` or `gdrive`, defaults to `Escurel/<workspace>`).
    #[arg(long)]
    pub folder: Option<String>,
    /// Resolved remote folder ID (optional for `gdrive`; auto-resolved if omitted).
    #[arg(long)]
    pub folder_id: Option<String>,
    /// OAuth 2.0 public client ID (for `onedrive` or `gdrive`).
    #[arg(long)]
    pub client_id: Option<String>,
    /// Human device label used in conflict copy filenames.
    #[arg(long)]
    pub device_name: Option<String>,
    /// Background sync polling interval in seconds.
    #[arg(long)]
    pub sync_secs: Option<u64>,
    /// Optional OAuth 2.0 device authorization endpoint override.
    #[arg(long)]
    pub device_code_url: Option<String>,
    /// Optional OAuth 2.0 token endpoint override.
    #[arg(long)]
    pub token_url: Option<String>,
    /// Optional API base URL override.
    #[arg(long)]
    pub api_base: Option<String>,
    /// Source file handling on `local_folder -> local_folder` migrations (`keep` or `move`).
    #[arg(long, value_enum, default_value_t = SourcePolicy::Keep)]
    pub source_policy: SourcePolicy,
    /// Collision handling when destination already contains a different file (`keep-both`, `prefer-local`, `prefer-remote`).
    #[arg(long, value_enum, default_value_t = ConflictPolicy::KeepBoth)]
    pub conflict_policy: ConflictPolicy,
    /// Skip final cloud pull when migrating away from OneDrive / Google Drive.
    #[arg(long)]
    pub skip_final_pull: bool,
    /// Preview migration plan without stopping services or modifying any files.
    #[arg(long)]
    pub dry_run: bool,
    /// Stream compact NDJSON progress events to stdout as each migration step runs.
    #[arg(long)]
    pub emit_progress_json: bool,
}

#[derive(Args, Debug, Clone)]
pub struct SyncRecoverArgs {
    /// Roll back an interrupted migration to the pre-migration config and backup.
    #[arg(long, conflicts_with = "resume", required_unless_present = "resume")]
    pub rollback: bool,
    /// Resume and finish an interrupted migration from its journal.
    #[arg(
        long,
        conflicts_with = "rollback",
        required_unless_present = "rollback"
    )]
    pub resume: bool,
    /// Stream compact NDJSON progress events to stdout while recovering.
    #[arg(long)]
    pub emit_progress_json: bool,
}

// ---------------------------------------------------------------------------
// Frozen Wire Contract Types (v1 — matching #644 & #645)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SyncHealthState {
    LocalOnly,
    Healthy,
    Syncing,
    Degraded,
    AuthRequired,
    Error,
    Migrating,
}

impl SyncHealthState {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::LocalOnly => "local_only",
            Self::Healthy => "healthy",
            Self::Syncing => "syncing",
            Self::Degraded => "degraded",
            Self::AuthRequired => "auth_required",
            Self::Error => "error",
            Self::Migrating => "migrating",
        }
    }

    fn human_label(self) -> &'static str {
        match self {
            Self::LocalOnly => "○ Local only (local_only)",
            Self::Healthy => "● Synced (healthy)",
            Self::Syncing => "● Syncing (syncing)",
            Self::Degraded => "▲ Degraded (degraded)",
            Self::AuthRequired => "▲ Sign in required (auth_required)",
            Self::Error => "▲ Error (error)",
            Self::Migrating => "● Migrating (migrating)",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncConflictItem {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_path: Option<String>,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_id: Option<String>,
    pub detected_at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncErrorItem {
    pub path: String,
    pub message: String,
    pub at: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncHealthReport {
    pub kind: String,
    pub state: SyncHealthState,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub target: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_secs: Option<u64>,
    pub syncing: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_sync_at: Option<String>,
    pub stale: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_state: Option<String>,
    pub synced_count: usize,
    pub conflict_count: usize,
    pub error_count: usize,
    pub conflicts: Vec<SyncConflictItem>,
    pub errors: Vec<SyncErrorItem>,
    pub notices: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remediation: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kinds_mode: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirrored_kinds: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub excluded_kinds: Option<Vec<ExcludedPeerSyncKind>>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MaintenanceLockStatus {
    pub active: bool,
    pub purpose: String,
    pub pid: u32,
    pub url: String,
    pub workspaces: Vec<String>,
    pub started_at: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MigrationPhase {
    Preflight,
    ServicesStopped,
    BackupCreated,
    CopyingFiles,
    FilesCopied,
    InitialCloudSync,
    ConfigCommitted,
    Completed,
    Failed,
    RolledBack,
}

impl MigrationPhase {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Preflight => "preflight",
            Self::ServicesStopped => "services_stopped",
            Self::BackupCreated => "backup_created",
            Self::CopyingFiles => "copying_files",
            Self::FilesCopied => "files_copied",
            Self::InitialCloudSync => "initial_cloud_sync",
            Self::ConfigCommitted => "config_committed",
            Self::Completed => "completed",
            Self::Failed => "failed",
            Self::RolledBack => "rolled_back",
        }
    }

    pub const fn is_unfinished(self) -> bool {
        !matches!(self, Self::Completed | Self::RolledBack)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncTargetSnapshot {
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_code_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_base: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kinds: Option<Vec<String>>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub debounce_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ignore: Option<Vec<String>>,
}

impl SyncTargetSnapshot {
    fn from_section(sync: Option<&SyncSection>) -> Self {
        let Some(s) = sync else {
            return Self::local();
        };
        let kind = SyncKindArg::from_kind_str(s.kind.as_deref());
        Self {
            kind: kind.as_str().to_owned(),
            path: clean_opt(s.path.clone()),
            folder: clean_opt(s.folder.clone()),
            folder_id: clean_opt(s.folder_id.clone()),
            client_id: clean_opt(s.client_id.clone()),
            device_name: clean_opt(s.device_name.clone()),
            sync_secs: s.sync_secs,
            device_code_url: clean_opt(s.device_code_url.clone()),
            token_url: clean_opt(s.token_url.clone()),
            api_base: clean_opt(s.api_base.clone()),
            kinds: s.kinds.clone(),
            debounce_ms: s.debounce_ms,
            ignore: s.ignore.clone(),
        }
    }

    fn local() -> Self {
        Self {
            kind: "local".to_owned(),
            path: None,
            folder: None,
            folder_id: None,
            client_id: None,
            device_name: None,
            sync_secs: None,
            device_code_url: None,
            token_url: None,
            api_base: None,
            kinds: None,
            debounce_ms: None,
            ignore: None,
        }
    }

    fn kind_enum(&self) -> SyncKindArg {
        SyncKindArg::from_kind_str(Some(&self.kind))
    }

    fn expanded_path(&self) -> Option<PathBuf> {
        self.path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(|p| expand_tilde(p, &escurel_local::ProcessEnv))
    }

    fn target_display(&self) -> Option<String> {
        match self.kind_enum() {
            SyncKindArg::Local => None,
            SyncKindArg::LocalFolder => self
                .expanded_path()
                .map(|p| p.display().to_string())
                .or_else(|| self.path.clone()),
            SyncKindArg::Onedrive | SyncKindArg::Gdrive => self.folder.clone(),
        }
    }

    fn to_sync_section(&self) -> Option<SyncSection> {
        match self.kind_enum() {
            SyncKindArg::Local => None,
            SyncKindArg::LocalFolder => Some(SyncSection {
                kind: Some("local_folder".to_owned()),
                path: self.path.clone(),
                debounce_ms: self.debounce_ms,
                ignore: self.ignore.clone(),
                ..Default::default()
            }),
            SyncKindArg::Onedrive | SyncKindArg::Gdrive => Some(SyncSection {
                kind: Some(self.kind_enum().as_str().to_owned()),
                path: None,
                folder: self.folder.clone(),
                folder_id: self.folder_id.clone(),
                mode: Some("peer".to_owned()),
                client_id: self.client_id.clone(),
                device_name: self.device_name.clone(),
                sync_secs: self.sync_secs.or(Some(DEFAULT_PEER_SYNC_SECS)),
                kinds: self.kinds.clone(),
                device_code_url: self.device_code_url.clone(),
                token_url: self.token_url.clone(),
                api_base: self.api_base.clone(),
                ..Default::default()
            }),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncMigrationJournal {
    pub version: u32,
    pub workspace: String,
    pub phase: MigrationPhase,
    pub source_policy: SourcePolicy,
    pub conflict_policy: ConflictPolicy,
    pub from_sync: SyncTargetSnapshot,
    pub to_sync: SyncTargetSnapshot,
    #[serde(default)]
    pub backup_archive: Option<String>,
    pub files_total: usize,
    pub files_copied: usize,
    pub bytes_total: u64,
    pub bytes_copied: u64,
    #[serde(default)]
    pub conflicts_created: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub source_files_preserved: Vec<String>,
    pub was_server_running: bool,
    pub was_runner_running: bool,
    pub started_at: String,
    pub updated_at: String,
    #[serde(default)]
    pub last_error: Option<String>,
}

// ---------------------------------------------------------------------------
// Journal & lock helpers (shared with `local::cmd_doctor`)
// ---------------------------------------------------------------------------

pub(crate) fn migration_journal_path(data_dir: &Path, workspace: &str) -> PathBuf {
    WorkspaceLayout::new(data_dir, workspace)
        .ws_dir()
        .join(MIGRATION_JOURNAL_FILE)
}

pub(crate) fn write_migration_journal(
    data_dir: &Path,
    journal: &SyncMigrationJournal,
) -> Result<PathBuf> {
    let path = migration_journal_path(data_dir, &journal.workspace);
    let mut body =
        serde_json::to_string_pretty(journal).context("serialize sync-migration.journal.json")?;
    body.push('\n');
    write_secret_0600(&path, &body)
        .with_context(|| format!("write migration journal {}", path.display()))?;
    Ok(path)
}

pub(crate) fn read_migration_journal(
    data_dir: &Path,
    workspace: &str,
) -> Result<Option<SyncMigrationJournal>> {
    let path = migration_journal_path(data_dir, workspace);
    let raw = match std::fs::read_to_string(&path) {
        Ok(s) => s,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(e).with_context(|| format!("read migration journal {}", path.display()));
        }
    };
    let parsed: SyncMigrationJournal = serde_json::from_str(&raw)
        .with_context(|| format!("parse migration journal {}", path.display()))?;
    Ok(Some(parsed))
}

pub(crate) fn clear_migration_journal(data_dir: &Path, workspace: &str) -> Result<()> {
    let path = migration_journal_path(data_dir, workspace);
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e).with_context(|| format!("clear migration journal {}", path.display())),
    }
}

pub(crate) fn inspect_maintenance_status(data_dir: &Path) -> Result<Option<MaintenanceLockStatus>> {
    match inspect_lock(data_dir)? {
        LockState::Running(info) => Ok(maintenance_status_from_info(&info)),
        LockState::NotRunning | LockState::Stale => Ok(None),
    }
}

fn maintenance_status_from_info(info: &ServerLockInfo) -> Option<MaintenanceLockStatus> {
    let purpose = maintenance_operation(info)?;
    Some(MaintenanceLockStatus {
        active: true,
        purpose: purpose.to_owned(),
        pid: info.pid,
        url: info.url.clone(),
        workspaces: info.workspaces.clone(),
        started_at: info.started_at.clone(),
    })
}

fn maintenance_applies_to_workspace(lock: &MaintenanceLockStatus, workspace: &str) -> bool {
    lock.active && (lock.workspaces.is_empty() || lock.workspaces.iter().any(|w| w == workspace))
}

// ---------------------------------------------------------------------------
// OAuth Client ID resolution & token inspection (2A)
// ---------------------------------------------------------------------------

fn provider_client_id_env_key(provider: MirrorProviderArg) -> &'static str {
    match provider {
        MirrorProviderArg::Onedrive => "ESCUREL_ONEDRIVE_CLIENT_ID",
        MirrorProviderArg::Gdrive => "ESCUREL_GDRIVE_CLIENT_ID",
    }
}

pub(crate) fn resolve_client_id(
    explicit: Option<&str>,
    existing_sync: Option<&SyncSection>,
    provider: MirrorProviderArg,
) -> (Option<String>, &'static str) {
    if let Some(id) = explicit.map(str::trim).filter(|s| !s.is_empty()) {
        return (Some(id.to_owned()), "cli");
    }
    let same_provider = existing_sync
        .and_then(|s| s.kind.as_deref())
        .is_some_and(|k| WorkspaceSyncKind::parse(k).ok() == Some(provider.sync_kind()));
    if same_provider
        && let Some(id) = existing_sync
            .and_then(|s| s.client_id.as_deref())
            .map(str::trim)
            .filter(|s| !s.is_empty())
    {
        return (Some(id.to_owned()), "config");
    }
    if let Some(id) = non_empty_env(provider_client_id_env_key(provider)) {
        return (Some(id), "env");
    }
    (None, "none")
}

#[derive(Debug, Clone, Serialize)]
pub(crate) struct OAuthInspection {
    pub provider: String,
    pub token_path: String,
    pub authenticated: bool,
    pub state: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at: Option<String>,
    pub has_refresh_token: bool,
    pub client_id_configured: bool,
    pub client_id_source: String,
    pub client_secret_configured: bool,
    pub client_secret_source: String,
    #[serde(skip_serializing)]
    pub error_detail: Option<String>,
}

fn resolve_oauth_client_secret(
    explicit_file: Option<&Path>,
    data_dir: &Path,
    workspace: &str,
    provider: MirrorProviderArg,
) -> Result<(Option<String>, &'static str)> {
    if provider != MirrorProviderArg::Gdrive {
        return Ok((None, "not_required"));
    }
    if let Some(path) = explicit_file {
        let meta = std::fs::symlink_metadata(path)
            .with_context(|| format!("failed to stat --client-secret-file `{}`", path.display()))?;
        if !meta.file_type().is_file() {
            bail!(
                "--client-secret-file `{}` must be a regular file",
                path.display()
            );
        }
        let raw = std::fs::read_to_string(path)
            .with_context(|| format!("failed to read --client-secret-file `{}`", path.display()))?;
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            bail!("--client-secret-file `{}` is empty", path.display());
        }
        return Ok((Some(trimmed.to_owned()), "file"));
    }
    let secret_path =
        WorkspaceLayout::new(data_dir, workspace).oauth_provider_client_secret_path("gdrive");
    if let Some(secret) = read_oauth_client_secret_file(&secret_path) {
        return Ok((Some(secret), "secret_file"));
    }
    if let Some(secret) = default_oauth_client_secret(WorkspaceSyncKind::GoogleDrive) {
        return Ok((Some(secret), "env"));
    }
    Ok((None, "none"))
}

pub(crate) fn inspect_oauth_token(
    data_dir: &Path,
    workspace: &str,
    provider: MirrorProviderArg,
    existing_sync: Option<&SyncSection>,
    explicit_client_id: Option<&str>,
) -> OAuthInspection {
    let provider_str = provider.as_str().to_owned();
    let token_path =
        WorkspaceLayout::new(data_dir, workspace).oauth_provider_token_path(&provider_str);
    let (cid, cid_src) = resolve_client_id(explicit_client_id, existing_sync, provider);
    let client_id_configured = cid.is_some();
    let (csec, csec_src) =
        resolve_oauth_client_secret(None, data_dir, workspace, provider).unwrap_or((None, "none"));
    let client_secret_configured = csec.is_some();

    if !token_path.exists() {
        return OAuthInspection {
            provider: provider_str,
            token_path: token_path.display().to_string(),
            authenticated: false,
            state: "missing".to_owned(),
            expires_at: None,
            has_refresh_token: false,
            client_id_configured,
            client_id_source: cid_src.to_owned(),
            client_secret_configured,
            client_secret_source: csec_src.to_owned(),
            error_detail: Some(format!(
                "OAuth token file not found at {}",
                token_path.display()
            )),
        };
    }

    if let Err(err) = verify_token_permissions(&token_path) {
        return OAuthInspection {
            provider: provider_str,
            token_path: token_path.display().to_string(),
            authenticated: false,
            state: "invalid".to_owned(),
            expires_at: None,
            has_refresh_token: false,
            client_id_configured,
            client_id_source: cid_src.to_owned(),
            client_secret_configured,
            client_secret_source: csec_src.to_owned(),
            error_detail: Some(err.to_string()),
        };
    }

    let raw = match std::fs::read(&token_path) {
        Ok(b) => b,
        Err(e) => {
            return OAuthInspection {
                provider: provider_str,
                token_path: token_path.display().to_string(),
                authenticated: false,
                state: "invalid".to_owned(),
                expires_at: None,
                has_refresh_token: false,
                client_id_configured,
                client_id_source: cid_src.to_owned(),
                client_secret_configured,
                client_secret_source: csec_src.to_owned(),
                error_detail: Some(format!("failed to read {}: {e}", token_path.display())),
            };
        }
    };

    let token: StoredToken = match serde_json::from_slice(&raw) {
        Ok(t) => t,
        Err(e) => {
            return OAuthInspection {
                provider: provider_str,
                token_path: token_path.display().to_string(),
                authenticated: false,
                state: "invalid".to_owned(),
                expires_at: None,
                has_refresh_token: false,
                client_id_configured,
                client_id_source: cid_src.to_owned(),
                client_secret_configured,
                client_secret_source: csec_src.to_owned(),
                error_detail: Some(format!(
                    "invalid OAuth token JSON at {}: {e}",
                    token_path.display()
                )),
            };
        }
    };

    if token.access_token.expose().trim().is_empty() {
        return OAuthInspection {
            provider: provider_str,
            token_path: token_path.display().to_string(),
            authenticated: false,
            state: "invalid".to_owned(),
            expires_at: None,
            has_refresh_token: false,
            client_id_configured,
            client_id_source: cid_src.to_owned(),
            client_secret_configured,
            client_secret_source: csec_src.to_owned(),
            error_detail: Some(format!(
                "OAuth token {} has empty access_token",
                token_path.display()
            )),
        };
    }

    let has_refresh = token
        .refresh_token
        .as_ref()
        .is_some_and(|t| !t.expose().trim().is_empty());
    let expires_at = chrono::DateTime::from_timestamp(token.expires_at_unix as i64, 0)
        .map(|dt| dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true));
    let expired = token.is_expired(Duration::from_secs(30));

    if expired && !has_refresh {
        return OAuthInspection {
            provider: provider_str,
            token_path: token_path.display().to_string(),
            authenticated: false,
            state: "expired".to_owned(),
            expires_at,
            has_refresh_token: false,
            client_id_configured,
            client_id_source: cid_src.to_owned(),
            client_secret_configured,
            client_secret_source: csec_src.to_owned(),
            error_detail: Some("OAuth access token expired and no refresh token is stored".into()),
        };
    }

    OAuthInspection {
        provider: provider_str,
        token_path: token_path.display().to_string(),
        authenticated: true,
        state: "ok".to_owned(),
        expires_at,
        has_refresh_token: has_refresh,
        client_id_configured,
        client_id_source: cid_src.to_owned(),
        client_secret_configured,
        client_secret_source: csec_src.to_owned(),
        error_detail: None,
    }
}

// ---------------------------------------------------------------------------
// SyncHealthReport evaluation (live `/readyz` merge + offline synthesis)
// ---------------------------------------------------------------------------

#[derive(Debug, Default, Deserialize)]
struct DiskPeerStateSummary {
    #[serde(default)]
    last_sync_at: Option<i64>,
    #[serde(default)]
    pages: BTreeMap<String, Value>,
    #[serde(default)]
    conflicts: Vec<DiskPeerConflict>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct DiskPeerConflict {
    page_id: String,
    remote_path: String,
    conflict_page_id: String,
    conflict_remote_path: String,
    device_id: String,
    detected_at_ms: i64,
}

#[derive(Debug, Default, Deserialize)]
struct DiskWatchStateSummary {
    #[serde(default)]
    files: BTreeMap<String, DiskWatchFile>,
}

#[derive(Debug, Default, Deserialize)]
struct DiskWatchFile {
    #[serde(default)]
    page_id: Option<String>,
}

fn format_epoch_ms_rfc3339(ms: Option<i64>) -> Option<String> {
    ms.and_then(chrono::DateTime::from_timestamp_millis)
        .map(|dt| dt.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
}

fn is_sync_stale(last_sync_at: Option<&str>, sync_secs: u64) -> bool {
    let Some(raw) = last_sync_at else {
        return false;
    };
    let Ok(parsed) = chrono::DateTime::parse_from_rfc3339(raw) else {
        return false;
    };
    let threshold = (sync_secs.saturating_mul(3)).max(120) as i64;
    let age = chrono::Utc::now()
        .signed_duration_since(parsed.with_timezone(&chrono::Utc))
        .num_seconds();
    age > threshold
}

/// Build the canonical [`SyncHealthReport`] for `workspace`, preferring live
/// `/w/<ws>/readyz` `sync_health` when available, otherwise synthesizing cleanly
/// from `/readyz` `watch`/`peer_sync` or offline disk state.
pub(crate) fn evaluate_workspace_sync_health(
    cfg: &LocalConfig,
    data_dir: &Path,
    workspace: &str,
    readyz_body: Option<&Value>,
    maintenance: Option<&MaintenanceLockStatus>,
    journal: Option<&SyncMigrationJournal>,
) -> SyncHealthReport {
    let ws = cfg.workspaces.get(workspace);
    let sync_sec = ws.and_then(|w| w.sync.as_ref());
    let snap = SyncTargetSnapshot::from_section(sync_sec);
    let kind_enum = snap.kind_enum();
    let kind_str = kind_enum.as_str().to_owned();
    let ws_dir = WorkspaceLayout::new(data_dir, workspace).ws_dir();

    let unfinished_journal = journal.filter(|j| j.phase.is_unfinished());
    let lock_migrating = maintenance
        .filter(|m| m.purpose == "sync-migrate" && maintenance_applies_to_workspace(m, workspace));

    let cloud_kind_resolution = if kind_enum.is_cloud() {
        let md_dir = markdown_dir_for_snapshot(&snap, &ws_dir, workspace);
        resolve_peer_sync_kinds(&md_dir, snap.kinds.as_deref()).ok()
    } else {
        None
    };

    // If daemon returned a first-class `sync_health` object in `/w/<ws>/readyz`,
    // adopt it directly (while still enforcing local migration lock/journal precedence!).
    if let Some(live_val) = readyz_body.and_then(|b| b.get("sync_health"))
        && let Ok(mut live) = serde_json::from_value::<SyncHealthReport>(live_val.clone())
    {
        if let Some(ref res) = cloud_kind_resolution {
            if live.kinds_mode.is_none() {
                live.kinds_mode = Some(res.mode.clone());
            }
            if live.mirrored_kinds.is_none() {
                live.mirrored_kinds = Some(res.mirrored_kinds.clone());
            }
            if live.excluded_kinds.is_none() {
                live.excluded_kinds = Some(res.excluded_kinds.clone());
            }
            if res
                .excluded_kinds
                .iter()
                .any(|e| e.reason == "not_in_allowlist")
                && !live.notices.iter().any(|n| n == "peer_kinds_excluded")
            {
                live.notices.push("peer_kinds_excluded".to_owned());
            }
        }
        if lock_migrating.is_some() || unfinished_journal.is_some() {
            live.state = SyncHealthState::Migrating;
            if !live.notices.iter().any(|n| n == "sync_migration_pending") {
                live.notices.push("sync_migration_pending".to_owned());
            }
            if unfinished_journal.is_some() && lock_migrating.is_none() {
                live.remediation = Some(format!(
                    "Run `escurel sync recover --workspace {workspace} --resume` or `--rollback`"
                ));
            }
        }
        return live;
    }

    let mut conflicts: Vec<SyncConflictItem> = Vec::new();
    let mut errors: Vec<SyncErrorItem> = Vec::new();
    let mut notices: Vec<String> = Vec::new();
    let mut syncing = false;
    let mut last_sync_at: Option<String> = None;
    let mut synced_count: usize = 0;
    let mut auth_state: Option<String> = None;
    let mut stale = false;
    let mut remediation: Option<String> = None;
    let now_iso = utc_now_rfc3339();

    match kind_enum {
        SyncKindArg::Local => {}
        SyncKindArg::LocalFolder => {
            if let Some(path) = snap.expanded_path()
                && !path.is_dir()
            {
                errors.push(SyncErrorItem {
                    path: "watcher".to_owned(),
                    message: format!("synced folder {} does not exist", path.display()),
                    at: now_iso.clone(),
                });
                notices.push("watch_degraded".to_owned());
                remediation = Some(format!(
                    "Choose an existing folder or run `escurel sync set --workspace {workspace} --kind local_folder --path <dir>`"
                ));
            }
            if let Some(watch) = readyz_body.and_then(|b| b.get("watch")) {
                syncing = watch["syncing"].as_bool().unwrap_or(false);
                synced_count = watch["indexed_files"].as_u64().unwrap_or(0) as usize;
                last_sync_at = watch["last_sync_at"].as_str().map(str::to_owned);
                if let Some(arr) = watch["conflicts"].as_array() {
                    for c in arr {
                        if let Ok(item) = serde_json::from_value::<SyncConflictItem>(c.clone()) {
                            conflicts.push(item);
                        }
                    }
                }
                if let Some(arr) = watch["errors"].as_array() {
                    for e in arr {
                        if let Ok(item) = serde_json::from_value::<SyncErrorItem>(e.clone()) {
                            errors.push(item);
                        }
                    }
                }
            } else if let Ok(raw) = std::fs::read_to_string(ws_dir.join(WATCH_STATE_FILE))
                && let Ok(ws_state) = serde_json::from_str::<DiskWatchStateSummary>(&raw)
            {
                synced_count = ws_state
                    .files
                    .iter()
                    .filter(|(rel, f)| f.page_id.is_some() && !rel.starts_with("markdown/skills/"))
                    .count();
            }
            if !conflicts.is_empty() {
                notices.push("watch_conflicts".to_owned());
            }
            if !errors.is_empty() {
                notices.push("watch_errors".to_owned());
                if errors.iter().any(|e| e.path == "watcher")
                    && !notices.iter().any(|n| n == "watch_degraded")
                {
                    notices.push("watch_degraded".to_owned());
                }
            }
        }
        SyncKindArg::Onedrive | SyncKindArg::Gdrive => {
            let provider = kind_enum.provider().expect("cloud provider");
            let oauth = inspect_oauth_token(data_dir, workspace, provider, sync_sec, None);
            auth_state = Some(if oauth.state == "invalid" {
                "revoked".to_owned()
            } else {
                oauth.state.clone()
            });
            if !oauth.authenticated {
                notices.push("peer_auth_required".to_owned());
                remediation = Some(format!(
                    "Run `escurel sync login {} --workspace {workspace}`",
                    provider.as_str()
                ));
            }
            let sync_secs = snap.sync_secs.unwrap_or(DEFAULT_PEER_SYNC_SECS);
            if let Some(ps) = readyz_body.and_then(|b| b.get("peer_sync")) {
                syncing = ps["syncing"].as_bool().unwrap_or(false);
                if let Some(live_auth) = ps["auth_state"].as_str() {
                    auth_state = Some(live_auth.to_owned());
                }
                synced_count = ps["synced_pages"].as_u64().unwrap_or(0) as usize;
                last_sync_at = ps["last_sync_at"].as_str().map(str::to_owned);
                if let Some(arr) = ps["conflicts"].as_array() {
                    for c in arr {
                        let path = c["conflict_remote_path"]
                            .as_str()
                            .unwrap_or_default()
                            .to_owned();
                        if !path.is_empty() {
                            conflicts.push(SyncConflictItem {
                                path,
                                base_path: c["remote_path"].as_str().map(str::to_owned),
                                kind: "escurel_conflict".to_owned(),
                                page_id: c["conflict_page_id"].as_str().map(str::to_owned),
                                detected_at: format_epoch_ms_rfc3339(c["detected_at_ms"].as_i64())
                                    .unwrap_or_else(|| now_iso.clone()),
                            });
                        }
                    }
                }
                if let Some(arr) = ps["errors"].as_array() {
                    for e in arr {
                        if let Ok(item) = serde_json::from_value::<SyncErrorItem>(e.clone()) {
                            errors.push(item);
                        }
                    }
                }
                if is_sync_stale(last_sync_at.as_deref(), sync_secs) {
                    stale = true;
                    notices.push("peer_sync_stale".to_owned());
                }
            } else if let Ok(raw) = std::fs::read_to_string(ws_dir.join(PEER_STATE_FILE))
                && let Ok(ps) = serde_json::from_str::<DiskPeerStateSummary>(&raw)
            {
                synced_count = ps.pages.len();
                last_sync_at = format_epoch_ms_rfc3339(ps.last_sync_at);
                for c in ps.conflicts {
                    conflicts.push(SyncConflictItem {
                        path: c.conflict_remote_path,
                        base_path: Some(c.remote_path),
                        kind: "escurel_conflict".to_owned(),
                        page_id: Some(c.conflict_page_id),
                        detected_at: format_epoch_ms_rfc3339(Some(c.detected_at_ms))
                            .unwrap_or_else(|| now_iso.clone()),
                    });
                }
            }
            if !conflicts.is_empty() {
                notices.push("peer_conflicts".to_owned());
            }
            if !errors.is_empty() {
                notices.push("peer_sync_errors".to_owned());
            }
        }
    }

    if let Some(ref res) = cloud_kind_resolution
        && res
            .excluded_kinds
            .iter()
            .any(|e| e.reason == "not_in_allowlist")
        && !notices.iter().any(|n| n == "peer_kinds_excluded")
    {
        notices.push("peer_kinds_excluded".to_owned());
    }

    if lock_migrating.is_some() || unfinished_journal.is_some() {
        notices.push("sync_migration_pending".to_owned());
    }

    // Precedence per #644: migrating > local_only > auth_required > error > syncing > degraded > healthy
    let auth_bad = matches!(
        auth_state.as_deref(),
        Some("missing" | "expired" | "revoked")
    );
    let has_hard_error = !errors.is_empty();
    let state = if lock_migrating.is_some() || unfinished_journal.is_some() {
        if unfinished_journal.is_some() && lock_migrating.is_none() {
            remediation = Some(format!(
                "Run `escurel sync recover --workspace {workspace} --resume` or `--rollback`"
            ));
        }
        SyncHealthState::Migrating
    } else if kind_enum == SyncKindArg::Local {
        SyncHealthState::LocalOnly
    } else if auth_bad {
        SyncHealthState::AuthRequired
    } else if has_hard_error {
        SyncHealthState::Error
    } else if syncing {
        SyncHealthState::Syncing
    } else if !conflicts.is_empty() || stale {
        if remediation.is_none() && !conflicts.is_empty() {
            remediation =
                Some("Merge conflict copies into their base pages, then delete them".into());
        }
        SyncHealthState::Degraded
    } else {
        SyncHealthState::Healthy
    };

    let (kinds_mode, mirrored_kinds, excluded_kinds) = match cloud_kind_resolution {
        Some(res) => (
            Some(res.mode),
            Some(res.mirrored_kinds),
            Some(res.excluded_kinds),
        ),
        None => (None, None, None),
    };

    SyncHealthReport {
        kind: kind_str,
        state,
        target: snap.target_display(),
        folder_id: snap.folder_id,
        device_name: if kind_enum.is_cloud() {
            Some(snap.device_name.unwrap_or_else(default_device_name))
        } else {
            None
        },
        sync_secs: kind_enum
            .is_cloud()
            .then_some(snap.sync_secs.unwrap_or(DEFAULT_PEER_SYNC_SECS)),
        syncing,
        last_sync_at,
        stale,
        auth_state,
        synced_count,
        conflict_count: conflicts.len(),
        error_count: errors.len(),
        conflicts,
        errors,
        notices,
        remediation,
        kinds_mode,
        mirrored_kinds,
        excluded_kinds,
    }
}

// ---------------------------------------------------------------------------
// Top-level dispatcher
// ---------------------------------------------------------------------------

pub async fn cmd_sync(
    cmd: SyncCmd,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
    json_mode: bool,
) -> Result<()> {
    match cmd {
        SyncCmd::Status(args) => cmd_sync_status(args, cli_workspace, cli_config, json_mode).await,
        SyncCmd::Now(args) => cmd_sync_now(args, cli_workspace, cli_config, json_mode).await,
        SyncCmd::Login(args) => cmd_sync_login(args, cli_workspace, cli_config, json_mode).await,
        SyncCmd::Set(args) => {
            cmd_sync_set(
                args,
                cli_workspace,
                cli_config,
                json_mode,
                MigrationHooks::default(),
            )
            .await
        }
        SyncCmd::Recover(args) => {
            cmd_sync_recover(args, cli_workspace, cli_config, json_mode).await
        }
    }
}

// ---------------------------------------------------------------------------
// 1. `escurel sync status`
// ---------------------------------------------------------------------------

async fn cmd_sync_status(
    _args: SyncStatusArgs,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
    json_mode: bool,
) -> Result<()> {
    let config_path = resolve_config_path(cli_config)?;
    let cfg = load_config(&config_path)?;
    let data_dir = resolve_data_dir(Some(&cfg))?;
    let workspace = resolve_workspace(&cfg, cli_workspace)?;

    let lock = inspect_lock(&data_dir)?;
    let maintenance_lock = match &lock {
        LockState::Running(info) => maintenance_status_from_info(info),
        _ => None,
    };
    let daemon_url = match &lock {
        LockState::Running(info) if maintenance_operation(info).is_none() => {
            Some(info.url.trim_end_matches('/').to_owned())
        }
        _ => None,
    };
    let daemon_running = daemon_url.is_some();

    let bearer = read_local_token(Some(&cfg), &data_dir);
    let readyz_body = if let Some(base) = daemon_url.as_deref() {
        let http = loopback_http_client(Duration::from_secs(2))?;
        let mut req = http.get(format!("{base}/w/{workspace}/readyz"));
        if let Some(tok) = bearer.as_deref() {
            req = req.bearer_auth(tok);
        }
        match req.send().await {
            Ok(resp) => resp.json::<Value>().await.ok(),
            Err(_) => None,
        }
    } else {
        None
    };

    let journal = read_migration_journal(&data_dir, &workspace)?;
    let pending_migration = journal.filter(|j| j.phase.is_unfinished());
    let sync_health = evaluate_workspace_sync_health(
        &cfg,
        &data_dir,
        &workspace,
        readyz_body.as_ref(),
        maintenance_lock.as_ref(),
        pending_migration.as_ref(),
    );

    let ws_sync = cfg.workspaces.get(&workspace).and_then(|w| w.sync.as_ref());
    let snap = SyncTargetSnapshot::from_section(ws_sync);
    let oauth = snap
        .kind_enum()
        .provider()
        .map(|provider| inspect_oauth_token(&data_dir, &workspace, provider, ws_sync, None));

    let payload = json!({
        "workspace": workspace,
        "daemon_running": daemon_running,
        "sync_health": sync_health,
        "maintenance_lock": maintenance_lock,
        "pending_migration": pending_migration,
        "config": {
            "kind": snap.kind,
            "path": snap.expanded_path().map(|p| p.display().to_string()).or(snap.path),
            "folder": snap.folder,
            "folder_id": snap.folder_id,
            "client_id": snap.client_id,
            "device_name": snap.device_name,
            "sync_secs": snap.sync_secs,
            "kinds": snap.kinds,
        },
        "oauth": oauth,
    });

    if json_mode {
        println!("{}", serde_json::to_string_pretty(&payload)?);
    } else {
        print!(
            "{}",
            render_sync_status_human(
                &workspace,
                daemon_running,
                &sync_health,
                maintenance_lock.as_ref(),
                pending_migration.as_ref(),
            )
        );
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 2. `escurel sync now`
// ---------------------------------------------------------------------------

async fn cmd_sync_now(
    args: SyncNowArgs,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
    json_mode: bool,
) -> Result<()> {
    let config_path = resolve_config_path(cli_config)?;
    let cfg = load_config(&config_path)?;
    let data_dir = resolve_data_dir(Some(&cfg))?;
    let workspace = resolve_workspace(&cfg, cli_workspace)?;

    let server_info = match inspect_lock(&data_dir)? {
        LockState::Running(info) => {
            refuse_during_maintenance(&info)?;
            info
        }
        LockState::NotRunning | LockState::Stale => {
            bail!("escurel-server is not running (run `escurel up` first)");
        }
    };

    let token = read_local_token(Some(&cfg), &data_dir);
    let timeout_ms = args.timeout_ms.clamp(100, 60_000);
    let http_timeout = Duration::from_millis(timeout_ms.saturating_add(5_000));
    let http = loopback_http_client(http_timeout)?;
    let url = format!(
        "{}/w/{workspace}/sync/trigger",
        server_info.url.trim_end_matches('/')
    );
    let mut req = http.post(&url).json(&json!({ "timeout_ms": timeout_ms }));
    if let Some(tok) = token.as_deref() {
        req = req.bearer_auth(tok);
    }
    let resp = req
        .send()
        .await
        .with_context(|| format!("POST {url} failed"))?;
    let status = resp.status();
    let body_bytes = resp.bytes().await.context("read sync trigger response")?;
    if !status.is_success() && status.as_u16() != 202 {
        let msg = serde_json::from_slice::<Value>(&body_bytes)
            .ok()
            .and_then(|v| {
                v.get("message")
                    .or_else(|| v.get("error"))
                    .and_then(Value::as_str)
                    .map(str::to_owned)
            })
            .unwrap_or_else(|| String::from_utf8_lossy(&body_bytes).trim().to_owned());
        bail!("sync trigger failed ({status}): {msg}");
    }
    let body: Value = serde_json::from_slice(&body_bytes)
        .context("parse POST /w/<ws>/sync/trigger JSON response")?;

    if json_mode {
        println!("{}", serde_json::to_string_pretty(&body)?);
    } else {
        print!("{}", render_sync_now_human(&workspace, &body));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// 3. `escurel sync login` (and shared engine for `escurel mirror login`)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub(crate) struct LoginExecutionResult {
    pub workspace: String,
    pub provider: String,
    pub config_path: PathBuf,
    pub token_path: PathBuf,
    pub folder: String,
    pub folder_id: Option<String>,
    pub client_id: String,
    pub config_updated: bool,
    pub sync: SyncSection,
    pub dry_run: bool,
}

fn emit_ndjson_line(value: &Value) -> Result<()> {
    let mut stdout = std::io::stdout().lock();
    serde_json::to_writer(&mut stdout, value)?;
    stdout.write_all(b"\n")?;
    stdout.flush()?;
    Ok(())
}

fn classify_login_error_code(err: &anyhow::Error) -> &'static str {
    let lower = error_text(err).to_ascii_lowercase();
    if lower.contains("client-secret")
        || lower.contains("client_secret")
        || lower.contains("client secret")
    {
        "missing_client_secret"
    } else if lower.contains("client-id") || lower.contains("client_id") {
        "missing_client_id"
    } else if lower.contains("access_denied") {
        "auth_denied"
    } else if lower.contains("expired_token") || lower.contains("timed out") {
        "expired"
    } else {
        "error"
    }
}

pub(crate) async fn execute_sync_login(
    args: SyncLoginArgs,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
) -> Result<LoginExecutionResult> {
    let config_path = resolve_config_path(cli_config)?;
    let mut cfg = load_config(&config_path)?;
    let data_dir = resolve_data_dir(Some(&cfg))?;
    let workspace = resolve_workspace(&cfg, cli_workspace)?;

    let existing_sync = cfg
        .workspaces
        .get(&workspace)
        .with_context(|| format!("workspace `{workspace}` is not declared in config.toml"))?
        .sync
        .clone();

    let same_provider = existing_sync
        .as_ref()
        .and_then(|s| s.kind.as_deref())
        .is_some_and(|k| WorkspaceSyncKind::parse(k).ok() == Some(args.provider.sync_kind()));
    let prev = existing_sync.as_ref().filter(|_| same_provider);

    let folder = clean_opt(args.folder)
        .or_else(|| prev.and_then(|s| clean_opt(s.folder.clone())))
        .unwrap_or_else(|| format!("Escurel/{workspace}"));
    let (client_id, _cid_src) = resolve_client_id(
        args.client_id.as_deref(),
        existing_sync.as_ref(),
        args.provider,
    );
    let device_name =
        clean_opt(args.device_name).or_else(|| prev.and_then(|s| clean_opt(s.device_name.clone())));
    let sync_secs = args
        .sync_secs
        .or_else(|| prev.and_then(|s| s.sync_secs))
        .unwrap_or(DEFAULT_PEER_SYNC_SECS);
    let device_code_url = clean_opt(args.device_code_url)
        .or_else(|| prev.and_then(|s| clean_opt(s.device_code_url.clone())));
    let token_url =
        clean_opt(args.token_url).or_else(|| prev.and_then(|s| clean_opt(s.token_url.clone())));
    let api_base =
        clean_opt(args.api_base).or_else(|| prev.and_then(|s| clean_opt(s.api_base.clone())));

    let provider_str = args.provider.as_str();
    let mut sync = SyncSection {
        kind: Some(provider_str.to_owned()),
        path: None,
        folder: Some(folder.clone()),
        folder_id: None,
        mode: Some("peer".to_owned()),
        client_id: client_id.clone(),
        device_name,
        sync_secs: Some(sync_secs),
        device_code_url: device_code_url.clone(),
        token_url: token_url.clone(),
        api_base: api_base.clone(),
        ..Default::default()
    };

    validate_sync_section(&workspace, &sync, &data_dir, false)
        .map_err(|e| anyhow::anyhow!("{e}"))?;

    let token_path =
        WorkspaceLayout::new(&data_dir, &workspace).oauth_provider_token_path(provider_str);

    if args.dry_run {
        return Ok(LoginExecutionResult {
            workspace,
            provider: provider_str.to_owned(),
            config_path,
            token_path,
            folder,
            folder_id: None,
            client_id: client_id.unwrap_or_default(),
            config_updated: false,
            sync,
            dry_run: true,
        });
    }

    let env_key = provider_client_id_env_key(args.provider);
    let cid = client_id.with_context(|| {
        format!(
            "sync login requires --client-id <CLIENT_ID>, `[workspaces.{workspace}.sync] client_id` in config.toml, or `{env_key}`"
        )
    })?;
    let (client_secret, _csec_src) = resolve_oauth_client_secret(
        args.client_secret_file.as_deref(),
        &data_dir,
        &workspace,
        args.provider,
    )?;

    let mut oauth_cfg = match args.provider {
        MirrorProviderArg::Onedrive => DeviceOAuthConfig::microsoft_graph(&cid, &token_path),
        MirrorProviderArg::Gdrive => DeviceOAuthConfig::google_drive(&cid, &token_path),
    };
    if let Some(url) = device_code_url.as_deref() {
        oauth_cfg.device_authorization_url = url.to_owned();
    }
    if let Some(url) = token_url.as_deref() {
        oauth_cfg.token_url = url.to_owned();
    }
    if args.provider == MirrorProviderArg::Gdrive {
        if client_secret.is_none()
            && oauth_cfg
                .token_url
                .starts_with("https://oauth2.googleapis.com")
        {
            bail!(
                "Google Drive OAuth requires a Client Secret alongside Client ID (pass --client-secret-file <PATH>, enter Client Secret in Desktop, or set ESCUREL_GDRIVE_CLIENT_SECRET)"
            );
        }
        if let Some(ref secret) = client_secret {
            oauth_cfg.client_secret = Some(SecretString::new(secret.clone()));
            let secret_path = WorkspaceLayout::new(&data_dir, &workspace)
                .oauth_provider_client_secret_path("gdrive");
            if let Some(parent) = secret_path.parent() {
                create_dir_0700(parent)?;
            }
            write_secret_0600(&secret_path, &format!("{secret}\n"))
                .with_context(|| format!("persist {}", secret_path.display()))?;
        }
    }

    let oauth_provider = Arc::new(
        DeviceOAuthTokenProvider::new(oauth_cfg)
            .context("invalid OAuth device flow configuration")?,
    );
    let flow = oauth_provider
        .start_device_flow()
        .await
        .context("failed to start RFC 8628 device authorization flow")?;

    if args.emit_device_code_json {
        emit_ndjson_line(&json!({
            "event": "device_code",
            "provider": provider_str,
            "workspace": workspace,
            "verification_uri": flow.verification_uri,
            "user_code": flow.user_code,
            "verification_uri_complete": flow.verification_uri_complete,
            "expires_in": flow.expires_in_secs,
            "interval": flow.interval_secs,
        }))?;
    } else {
        eprintln!(
            "To authorize workspace `{workspace}` ({provider_str}), open:\n  {}\nand enter code: {}",
            flow.verification_uri, flow.user_code
        );
        if let Some(complete) = flow.verification_uri_complete.as_deref() {
            eprintln!("Or open directly:\n  {complete}");
        }
    }

    oauth_provider
        .poll_for_token(&flow)
        .await
        .context("OAuth device flow did not complete")?;

    if args.provider == MirrorProviderArg::Gdrive {
        let mut drive_cfg = DriveConfig::my_drive("", Arc::clone(&oauth_provider), "drive");
        if let Some(base) = api_base.as_deref() {
            drive_cfg.api_base = base.trim_end_matches('/').to_owned();
        }
        let drive_store =
            DriveStore::open(drive_cfg).context("failed to open Google Drive client")?;
        let resolved_id = drive_store
            .resolve_or_create_folder_path(&folder)
            .await
            .with_context(|| format!("failed to resolve/create Google Drive folder `{folder}`"))?;
        sync.folder_id = Some(resolved_id);
    }

    let mut config_updated = false;
    if args.apply_config {
        let ws = cfg
            .workspaces
            .get_mut(&workspace)
            .with_context(|| format!("workspace `{workspace}` is not declared in config.toml"))?;
        ws.sync = Some(sync.clone());
        save_config(&config_path, &cfg)?;
        config_updated = true;
    }

    Ok(LoginExecutionResult {
        workspace,
        provider: provider_str.to_owned(),
        config_path,
        token_path,
        folder,
        folder_id: sync.folder_id.clone(),
        client_id: cid,
        config_updated,
        sync,
        dry_run: false,
    })
}

async fn cmd_sync_login(
    args: SyncLoginArgs,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
    json_mode: bool,
) -> Result<()> {
    let emit_ndjson = args.emit_device_code_json;
    let provider_str = args.provider.as_str();
    let ws_hint = cli_workspace.unwrap_or("personal").to_owned();

    match execute_sync_login(args, cli_workspace, cli_config).await {
        Ok(res) => {
            if emit_ndjson {
                emit_ndjson_line(&json!({
                    "event": "authenticated",
                    "provider": res.provider,
                    "workspace": res.workspace,
                    "token_path": res.token_path.display().to_string(),
                    "folder": res.folder,
                    "folder_id": res.folder_id,
                    "client_id": res.client_id,
                    "config_updated": res.config_updated,
                }))?;
            } else if json_mode {
                let payload = json!({
                    "status": if res.dry_run { "dry_run" } else { "authenticated" },
                    "provider": res.provider,
                    "workspace": res.workspace,
                    "config_path": res.config_path.display().to_string(),
                    "token_path": res.token_path.display().to_string(),
                    "folder": res.folder,
                    "folder_id": res.folder_id,
                    "client_id": res.client_id,
                    "config_updated": res.config_updated,
                    "sync": res.sync,
                });
                println!("{}", serde_json::to_string_pretty(&payload)?);
            } else {
                print!("{}", render_sync_login_human(&res));
            }
            Ok(())
        }
        Err(err) => {
            if emit_ndjson {
                let _ = emit_ndjson_line(&json!({
                    "event": "error",
                    "provider": provider_str,
                    "workspace": ws_hint,
                    "code": classify_login_error_code(&err),
                    "error": error_text(&err),
                }));
            }
            Err(err)
        }
    }
}

// ---------------------------------------------------------------------------
// 4. `escurel sync set` (alias `migrate`) — 7-Step Atomic Migration Engine
// ---------------------------------------------------------------------------

#[derive(Debug, Default, Clone)]
pub(crate) struct MigrationHooks {
    #[cfg(test)]
    pub fail_after_phase: Option<MigrationPhase>,
}

struct PreflightPlan {
    workspace: String,
    from: SyncTargetSnapshot,
    to: SyncTargetSnapshot,
    no_op: bool,
    source_policy: SourcePolicy,
    conflict_policy: ConflictPolicy,
    auth_required: bool,
    auth_error: Option<String>,
    will_stop_daemon: bool,
    will_stop_runner: bool,
    will_final_pull: bool,
    canonical_files: usize,
    data_files: usize,
    user_files: usize,
    files_total: usize,
    bytes_total: u64,
    collisions: Vec<String>,
    peer_sync_kinds: Option<PeerSyncKindResolution>,
    warnings: Vec<String>,
    safety_note: String,
}

impl PreflightPlan {
    fn to_json(&self) -> Value {
        let mut obj = json!({
            "status": "dry_run",
            "workspace": self.workspace,
            "from": {
                "kind": self.from.kind,
                "target": self.from.target_display(),
                "path": self.from.expanded_path().map(|p| p.display().to_string()).or_else(|| self.from.path.clone()),
                "folder": self.from.folder,
                "folder_id": self.from.folder_id,
            },
            "to": {
                "kind": self.to.kind,
                "target": self.to.target_display(),
                "path": self.to.expanded_path().map(|p| p.display().to_string()).or_else(|| self.to.path.clone()),
                "folder": self.to.folder,
                "folder_id": self.to.folder_id,
                "client_id": self.to.client_id,
                "device_name": self.to.device_name,
                "sync_secs": self.to.sync_secs,
            },
            "no_op": self.no_op,
            "source_policy": self.source_policy.as_str(),
            "conflict_policy": self.conflict_policy,
            "auth_required": self.auth_required,
            "will_stop_daemon": self.will_stop_daemon,
            "will_stop_runner": self.will_stop_runner,
            "will_create_backup": !self.no_op,
            "will_final_pull": self.will_final_pull,
            "files_total": self.files_total,
            "canonical_files": self.canonical_files,
            "data_files": self.data_files,
            "user_files": self.user_files,
            "bytes_total": self.bytes_total,
            "collisions": self.collisions,
            "collision_count": self.collisions.len(),
            "warnings": self.warnings,
            "safety_note": self.safety_note,
        });
        if let Some(ref kinds_res) = self.peer_sync_kinds
            && let Some(map) = obj.as_object_mut()
        {
            map.insert("kinds_mode".to_owned(), json!(kinds_res.mode));
            map.insert("mirrored_kinds".to_owned(), json!(kinds_res.mirrored_kinds));
            map.insert("excluded_kinds".to_owned(), json!(kinds_res.excluded_kinds));
        }
        obj
    }
}

struct ProgressEmitter {
    ndjson: bool,
}

impl ProgressEmitter {
    #[allow(clippy::too_many_arguments)]
    fn step(
        &self,
        step: &str,
        label: &str,
        status: &str,
        files_copied: usize,
        files_total: usize,
        bytes_copied: u64,
        bytes_total: u64,
        detail: Option<&str>,
    ) -> Result<()> {
        if self.ndjson {
            emit_ndjson_line(&json!({
                "event": "step",
                "step": step,
                "label": label,
                "status": status,
                "files_copied": files_copied,
                "files_total": files_total,
                "bytes_copied": bytes_copied,
                "bytes_total": bytes_total,
                "detail": detail,
            }))?;
        }
        Ok(())
    }
}

fn build_target_snapshot_from_args(
    args: &SyncSetArgs,
    workspace: &str,
    existing_sync: Option<&SyncSection>,
    data_dir: &Path,
) -> Result<(SyncTargetSnapshot, bool, Option<String>)> {
    let ws_dir = WorkspaceLayout::new(data_dir, workspace).ws_dir();
    match args.kind {
        SyncKindArg::Local => Ok((SyncTargetSnapshot::local(), false, None)),
        SyncKindArg::LocalFolder => {
            let raw_path = args
                .path
                .as_ref()
                .map(|p| p.display().to_string())
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .context("--kind local_folder requires --path <DIR>")?;
            let expanded = expand_tilde(&raw_path, &escurel_local::ProcessEnv);
            if paths_overlap(data_dir, &expanded) || paths_overlap(&ws_dir, &expanded) {
                bail!(
                    "synced folder {} must not overlap OS-local data dir {} (escurel.duckdb must stay device-local)",
                    expanded.display(),
                    data_dir.display()
                );
            }
            if expanded.exists() && !expanded.is_dir() {
                bail!(
                    "target path {} exists and is not a directory",
                    expanded.display()
                );
            }
            let prev_lf = existing_sync.filter(|s| {
                SyncKindArg::from_kind_str(s.kind.as_deref()) == SyncKindArg::LocalFolder
            });
            let snap = SyncTargetSnapshot {
                kind: "local_folder".to_owned(),
                path: Some(expanded.display().to_string()),
                folder: None,
                folder_id: None,
                client_id: None,
                device_name: clean_opt(args.device_name.clone()),
                sync_secs: None,
                device_code_url: None,
                token_url: None,
                api_base: None,
                kinds: None,
                debounce_ms: prev_lf.and_then(|s| s.debounce_ms),
                ignore: prev_lf.and_then(|s| s.ignore.clone()),
            };
            Ok((snap, false, None))
        }
        SyncKindArg::Onedrive | SyncKindArg::Gdrive => {
            let provider = args.kind.provider().expect("cloud provider");
            let same_provider = existing_sync
                .and_then(|s| s.kind.as_deref())
                .is_some_and(|k| WorkspaceSyncKind::parse(k).ok() == Some(provider.sync_kind()));
            let prev = existing_sync.filter(|_| same_provider);

            let folder = clean_opt(args.folder.clone())
                .or_else(|| prev.and_then(|s| clean_opt(s.folder.clone())))
                .unwrap_or_else(|| format!("Escurel/{workspace}"));
            let (client_id, _) =
                resolve_client_id(args.client_id.as_deref(), existing_sync, provider);
            let folder_id = clean_opt(args.folder_id.clone()).or_else(|| {
                prev.filter(|s| clean_opt(s.folder.clone()).as_deref() == Some(folder.as_str()))
                    .and_then(|s| clean_opt(s.folder_id.clone()))
            });
            let device_name = clean_opt(args.device_name.clone())
                .or_else(|| prev.and_then(|s| clean_opt(s.device_name.clone())))
                .unwrap_or_else(default_device_name);
            let sync_secs = args
                .sync_secs
                .or_else(|| prev.and_then(|s| s.sync_secs))
                .unwrap_or(DEFAULT_PEER_SYNC_SECS);
            if sync_secs == 0 {
                bail!("--sync-secs must be >= 1");
            }
            let device_code_url = clean_opt(args.device_code_url.clone())
                .or_else(|| prev.and_then(|s| clean_opt(s.device_code_url.clone())));
            let token_url = clean_opt(args.token_url.clone())
                .or_else(|| prev.and_then(|s| clean_opt(s.token_url.clone())));
            let api_base = clean_opt(args.api_base.clone())
                .or_else(|| prev.and_then(|s| clean_opt(s.api_base.clone())));
            let kinds = prev.and_then(|s| s.kinds.clone());

            let probe_sec = SyncSection {
                kind: Some(args.kind.as_str().to_owned()),
                folder: Some(folder.clone()),
                folder_id: folder_id.clone(),
                mode: Some("peer".to_owned()),
                client_id: client_id.clone(),
                device_name: Some(device_name.clone()),
                sync_secs: Some(sync_secs),
                kinds: kinds.clone(),
                device_code_url: device_code_url.clone(),
                token_url: token_url.clone(),
                api_base: api_base.clone(),
                ..Default::default()
            };
            validate_sync_section(workspace, &probe_sec, data_dir, false)
                .map_err(|e| anyhow::anyhow!("{e}"))?;

            let oauth = inspect_oauth_token(
                data_dir,
                workspace,
                provider,
                existing_sync,
                args.client_id.as_deref(),
            );
            let (auth_required, auth_error) = if client_id.is_none() {
                (
                    true,
                    Some(format!(
                        "auth_required: missing OAuth client_id for {}; run `escurel sync login {} --workspace {workspace}`",
                        provider.as_str(),
                        provider.as_str()
                    )),
                )
            } else if !oauth.authenticated {
                (
                    true,
                    Some(format!(
                        "auth_required: {} ({}); run `escurel sync login {} --workspace {workspace}`",
                        oauth.state,
                        oauth.error_detail.unwrap_or_else(|| "not signed in".into()),
                        provider.as_str()
                    )),
                )
            } else {
                (false, None)
            };

            let snap = SyncTargetSnapshot {
                kind: args.kind.as_str().to_owned(),
                path: None,
                folder: Some(folder),
                folder_id,
                client_id,
                device_name: Some(device_name),
                sync_secs: Some(sync_secs),
                device_code_url,
                token_url,
                api_base,
                kinds,
                debounce_ms: None,
                ignore: None,
            };
            Ok((snap, auth_required, auth_error))
        }
    }
}

fn store_root_for_snapshot(snap: &SyncTargetSnapshot, ws_dir: &Path) -> (FsStore, PathBuf, bool) {
    if snap.kind_enum() == SyncKindArg::LocalFolder
        && let Some(path) = snap.expanded_path()
    {
        return (
            FsStore::new_direct_with_internal(path.clone(), ws_dir.join("internal")),
            path,
            true,
        );
    }
    (
        FsStore::new(ws_dir.to_path_buf()),
        ws_dir.to_path_buf(),
        false,
    )
}

fn data_dir_for_snapshot(snap: &SyncTargetSnapshot, ws_dir: &Path) -> PathBuf {
    if snap.kind_enum() == SyncKindArg::LocalFolder
        && let Some(path) = snap.expanded_path()
    {
        return path.join("data");
    }
    ws_dir.join("data")
}

fn markdown_dir_for_snapshot(snap: &SyncTargetSnapshot, ws_dir: &Path, workspace: &str) -> PathBuf {
    if snap.kind_enum() == SyncKindArg::LocalFolder
        && let Some(path) = snap.expanded_path()
    {
        return path.join("markdown");
    }
    ws_dir.join("tenants").join(workspace).join("markdown")
}

fn same_path_normalized(a: &Path, b: &Path) -> bool {
    let ca = std::fs::canonicalize(a).unwrap_or_else(|_| a.to_path_buf());
    let cb = std::fs::canonicalize(b).unwrap_or_else(|_| b.to_path_buf());
    ca == cb
}

fn snapshots_share_local_store(
    from: &SyncTargetSnapshot,
    to: &SyncTargetSnapshot,
    ws_dir: &Path,
) -> bool {
    match (from.kind_enum(), to.kind_enum()) {
        (SyncKindArg::LocalFolder, SyncKindArg::LocalFolder) => {
            match (from.expanded_path(), to.expanded_path()) {
                (Some(a), Some(b)) => same_path_normalized(&a, &b),
                _ => false,
            }
        }
        (SyncKindArg::LocalFolder, _) | (_, SyncKindArg::LocalFolder) => false,
        _ => {
            let _ = ws_dir;
            true
        }
    }
}

fn is_no_op_migration(from: &SyncTargetSnapshot, to: &SyncTargetSnapshot) -> bool {
    if from.kind_enum() != to.kind_enum() {
        return false;
    }
    match from.kind_enum() {
        SyncKindArg::Local => true,
        SyncKindArg::LocalFolder => match (from.expanded_path(), to.expanded_path()) {
            (Some(a), Some(b)) => same_path_normalized(&a, &b),
            _ => false,
        },
        SyncKindArg::Onedrive | SyncKindArg::Gdrive => {
            from.folder == to.folder
                && from.folder_id == to.folder_id
                && from.client_id == to.client_id
                && from.device_name == to.device_name
                && from.sync_secs.unwrap_or(DEFAULT_PEER_SYNC_SECS)
                    == to.sync_secs.unwrap_or(DEFAULT_PEER_SYNC_SECS)
        }
    }
}

async fn list_canonical_keys(
    store: &FsStore,
    store_root: &Path,
    workspace: &str,
) -> Result<Vec<Key>> {
    if !store_root.exists() {
        return Ok(Vec::new());
    }
    let mut keys = Vec::new();
    for prefix_str in ["markdown/", "blobs/"] {
        let prefix = Key::new(workspace, prefix_str)
            .map_err(|e| anyhow::anyhow!("invalid lane prefix `{prefix_str}`: {e}"))?;
        let listed = store
            .list(&prefix)
            .await
            .with_context(|| format!("list canonical keys under `{prefix_str}`"))?;
        for k in listed {
            let p = k.path();
            if p.starts_with("blobs/inbox/") || p.ends_with(".md.tmp") {
                continue;
            }
            keys.push(k);
        }
    }
    keys.sort_by(|a, b| a.path().cmp(b.path()));
    keys.dedup();
    Ok(keys)
}

fn normalize_rel_slash(rel: &Path) -> Option<String> {
    let mut segs = Vec::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(s) => segs.push(s.to_str()?.to_owned()),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    (!segs.is_empty()).then(|| segs.join("/"))
}

fn is_internal_or_db_filename(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower.ends_with(".duckdb")
        || lower.ends_with(".duckdb.wal")
        || lower.ends_with(".duckdb.tmp")
        || lower.contains(".duckdb.corrupt.")
        || lower.ends_with(".md.tmp")
}

fn collect_relative_files(
    root: &Path,
    ignore: &IgnoreRules,
    skip_top_dirs: &[&str],
) -> Result<Vec<(PathBuf, String)>> {
    if !root.is_dir() {
        return Ok(Vec::new());
    }
    let mut out = Vec::new();
    let mut it = WalkDir::new(root).follow_links(false).into_iter();
    while let Some(entry_res) = it.next() {
        let entry = entry_res.with_context(|| format!("walk {}", root.display()))?;
        if entry.depth() == 0 {
            continue;
        }
        let Ok(rel) = entry.path().strip_prefix(root) else {
            continue;
        };
        let Some(rel_slash) = normalize_rel_slash(rel) else {
            continue;
        };
        let file_name = entry.file_name().to_string_lossy();
        if entry.file_type().is_symlink() {
            continue;
        }
        if entry.file_type().is_dir() {
            if entry.depth() == 1 && skip_top_dirs.iter().any(|d| *d == file_name.as_ref()) {
                it.skip_current_dir();
                continue;
            }
            if ignore.is_ignored_component(&file_name) || ignore.is_ignored_rel(&rel_slash) {
                it.skip_current_dir();
                continue;
            }
            continue;
        }
        if !entry.file_type().is_file() {
            continue;
        }
        if is_internal_or_db_filename(&file_name) || ignore.is_ignored_rel(&rel_slash) {
            continue;
        }
        out.push((entry.path().to_path_buf(), rel_slash));
    }
    out.sort_by(|a, b| a.1.cmp(&b.1));
    Ok(out)
}

async fn build_preflight_plan(
    cfg: &LocalConfig,
    data_dir: &Path,
    workspace: &str,
    args: &SyncSetArgs,
) -> Result<PreflightPlan> {
    let ws = cfg
        .workspaces
        .get(workspace)
        .with_context(|| format!("workspace `{workspace}` is not declared in config.toml"))?;
    let from = SyncTargetSnapshot::from_section(ws.sync.as_ref());
    let (to, auth_required, auth_error) =
        build_target_snapshot_from_args(args, workspace, ws.sync.as_ref(), data_dir)?;
    let no_op = is_no_op_migration(&from, &to);

    let ws_dir = WorkspaceLayout::new(data_dir, workspace).ws_dir();
    let (src_store, src_root, src_is_lf) = store_root_for_snapshot(&from, &ws_dir);
    let (dst_store, dst_root, dst_is_lf) = store_root_for_snapshot(&to, &ws_dir);
    let shared_local = snapshots_share_local_store(&from, &to, &ws_dir);

    if src_is_lf && dst_is_lf && !shared_local && paths_overlap(&src_root, &dst_root) {
        bail!(
            "source synced folder {} must not overlap target synced folder {}",
            src_root.display(),
            dst_root.display()
        );
    }

    let mut warnings = Vec::new();
    let peer_sync_kinds = if to.kind_enum().is_cloud() {
        let src_md_dir = markdown_dir_for_snapshot(&from, &ws_dir, workspace);
        let res = resolve_peer_sync_kinds(&src_md_dir, to.kinds.as_deref())
            .map_err(|e| anyhow::anyhow!("workspace `{workspace}` {e}"))?;
        let allowlist_excluded: Vec<&str> = res
            .excluded_kinds
            .iter()
            .filter(|e| e.reason == "not_in_allowlist")
            .map(|e| e.kind.as_str())
            .collect();
        if !allowlist_excluded.is_empty() {
            warnings.push(format!(
                "explicit sync.kinds allowlist excludes workspace skill(s): {}",
                allowlist_excluded.join(", ")
            ));
        }
        Some(res)
    } else {
        None
    };
    if src_is_lf && !src_root.is_dir() {
        warnings.push(format!(
            "source synced folder {} does not exist; 0 source files found",
            src_root.display()
        ));
    }
    if args.source_policy == SourcePolicy::Move && !(src_is_lf && dst_is_lf && !shared_local) {
        warnings.push(
            "--source-policy move only removes verified source files on local_folder -> local_folder migrations; source files will be kept".to_owned(),
        );
    }
    if let Some(ref auth_err) = auth_error {
        warnings.push(auth_err.clone());
    }

    let ignore_patterns = from
        .ignore
        .clone()
        .or_else(|| to.ignore.clone())
        .unwrap_or_default();
    let ignore_rules = IgnoreRules::new(&ignore_patterns);

    let canonical_keys = list_canonical_keys(&src_store, &src_root, workspace).await?;
    let mut canonical_files = 0usize;
    let mut bytes_total = 0u64;
    let mut collisions = Vec::new();

    for key in &canonical_keys {
        let src_bytes = src_store.read(key).await?;
        canonical_files += 1;
        bytes_total = bytes_total.saturating_add(src_bytes.len() as u64);
        if !shared_local
            && dst_root.exists()
            && let Ok(dst_bytes) = dst_store.read(key).await
            && sha256_hex(&dst_bytes) != sha256_hex(&src_bytes)
        {
            collisions.push(key.path().to_owned());
        }
    }

    let src_data = data_dir_for_snapshot(&from, &ws_dir);
    let dst_data = data_dir_for_snapshot(&to, &ws_dir);
    let data_entries = if !shared_local && src_data != dst_data {
        collect_relative_files(&src_data, &ignore_rules, &[])?
    } else {
        Vec::new()
    };
    let mut data_files = 0usize;
    for (src_file, rel) in &data_entries {
        let src_bytes =
            std::fs::read(src_file).with_context(|| format!("read {}", src_file.display()))?;
        data_files += 1;
        bytes_total = bytes_total.saturating_add(src_bytes.len() as u64);
        let dst_file = dst_data.join(rel);
        if dst_file.is_file()
            && let Ok(dst_bytes) = std::fs::read(&dst_file)
            && sha256_hex(&dst_bytes) != sha256_hex(&src_bytes)
        {
            collisions.push(format!("data/{rel}"));
        }
    }

    let user_entries = if src_is_lf && dst_is_lf && !shared_local {
        collect_relative_files(&src_root, &ignore_rules, &["markdown", "blobs", "data"])?
    } else {
        Vec::new()
    };
    let mut user_files = 0usize;
    for (src_file, rel) in &user_entries {
        let src_bytes =
            std::fs::read(src_file).with_context(|| format!("read {}", src_file.display()))?;
        user_files += 1;
        bytes_total = bytes_total.saturating_add(src_bytes.len() as u64);
        let dst_file = dst_root.join(rel);
        if dst_file.is_file()
            && let Ok(dst_bytes) = std::fs::read(&dst_file)
            && sha256_hex(&dst_bytes) != sha256_hex(&src_bytes)
        {
            collisions.push(rel.clone());
        }
    }

    let will_stop_daemon = match inspect_lock(data_dir)? {
        LockState::Running(info) => {
            refuse_during_maintenance(&info)?;
            true
        }
        LockState::NotRunning | LockState::Stale => false,
    };
    let will_stop_runner = matches!(inspect_runner_lock(data_dir), RunnerLockState::Running(_));
    let will_final_pull = from.kind_enum().is_cloud() && !args.skip_final_pull && will_stop_daemon;

    if args.source_policy == SourcePolicy::Move
        && args.conflict_policy == ConflictPolicy::PreferRemote
        && src_is_lf
        && dst_is_lf
        && !shared_local
        && !collisions.is_empty()
    {
        warnings.push(format!(
            "{} differing source file(s) will remain in source because conflict policy is prefer-remote",
            collisions.len()
        ));
    }

    let safety_note = if no_op {
        "Workspace is already configured for this sync target; no migration needed.".to_owned()
    } else if args.source_policy == SourcePolicy::Move && src_is_lf && dst_is_lf && !shared_local {
        if args.conflict_policy == ConflictPolicy::PreferRemote && !collisions.is_empty() {
            format!(
                "Automatic backup will be created; verified source files will be moved after config commit, while {} differing source file(s) will be kept in source because conflict policy is prefer-remote.",
                collisions.len()
            )
        } else {
            "Automatic backup will be created; verified source files will be moved after config commit."
                .to_owned()
        }
    } else if from.kind_enum().is_cloud() {
        "Automatic backup will be created; remote cloud files are never deleted.".to_owned()
    } else {
        "Automatic backup will be created; existing files are kept.".to_owned()
    };

    Ok(PreflightPlan {
        workspace: workspace.to_owned(),
        from,
        to,
        no_op,
        source_policy: args.source_policy,
        conflict_policy: args.conflict_policy,
        auth_required,
        auth_error,
        will_stop_daemon,
        will_stop_runner,
        will_final_pull,
        canonical_files,
        data_files,
        user_files,
        files_total: canonical_files + data_files + user_files,
        bytes_total,
        collisions,
        peer_sync_kinds,
        warnings,
        safety_note,
    })
}

async fn cmd_sync_set(
    args: SyncSetArgs,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
    json_mode: bool,
    hooks: MigrationHooks,
) -> Result<()> {
    let config_path = resolve_config_path(cli_config)?;
    let cfg = load_config(&config_path)?;
    let data_dir = resolve_data_dir(Some(&cfg))?;
    let workspace = resolve_workspace(&cfg, cli_workspace)?;

    // Step 1: Preflight (daemon still online)
    if let LockState::Running(info) = inspect_lock(&data_dir)? {
        refuse_during_maintenance(&info)?;
    }
    if let Some(existing_journal) = read_migration_journal(&data_dir, &workspace)?
        && existing_journal.phase.is_unfinished()
    {
        bail!(
            "unfinished sync migration found for workspace `{workspace}` (phase={}); run `escurel sync recover --workspace {workspace} --resume` or `--rollback`",
            existing_journal.phase.as_str()
        );
    }

    let emitter = ProgressEmitter {
        ndjson: args.emit_progress_json,
    };
    let mut plan = build_preflight_plan(&cfg, &data_dir, &workspace, &args).await?;

    if args.dry_run {
        if json_mode || args.emit_progress_json {
            println!("{}", serde_json::to_string_pretty(&plan.to_json())?);
        } else {
            print!("{}", render_preflight_human(&plan));
        }
        return Ok(());
    }

    if plan.auth_required {
        let msg = plan.auth_error.unwrap_or_else(|| {
            format!(
                "auth_required: sign in first with `escurel sync login` for workspace `{workspace}`"
            )
        });
        if args.emit_progress_json {
            let _ = emit_ndjson_line(&json!({
                "event": "error",
                "workspace": workspace,
                "phase": "preflight",
                "error": msg,
                "rolled_back": false,
                "backup_archive": Value::Null,
                "recovery_command": Value::Null,
            }));
        }
        bail!("{msg}");
    }

    if plan.no_op {
        let sync_health =
            evaluate_workspace_sync_health(&cfg, &data_dir, &workspace, None, None, None);
        if args.emit_progress_json {
            emit_ndjson_line(&json!({
                "event": "completed",
                "workspace": workspace,
                "from": plan.from,
                "to": plan.to,
                "backup_archive": Value::Null,
                "files_copied": 0,
                "bytes_copied": 0,
                "conflicts_created": [],
                "source_files_preserved": [],
                "restarted_server": false,
                "restarted_runner": false,
                "sync_health": sync_health,
            }))?;
        } else if json_mode {
            println!(
                "{}",
                serde_json::to_string_pretty(&json!({
                    "status": "unchanged",
                    "workspace": workspace,
                    "from": plan.from,
                    "to": plan.to,
                    "sync_health": sync_health,
                }))?
            );
        } else {
            println!(
                "Workspace `{workspace}` is already configured for `{}`.",
                plan.to.kind
            );
        }
        return Ok(());
    }

    // For Google Drive target without explicit folder_id, resolve/create it while
    // daemon is still online so any remote API error fails cleanly before downtime.
    if plan.to.kind_enum() == SyncKindArg::Gdrive && plan.to.folder_id.is_none() {
        let resolved_id = resolve_gdrive_folder_id(&data_dir, &workspace, &plan.to).await?;
        plan.to.folder_id = Some(resolved_id);
    }

    emitter.step(
        "preflight",
        "Checking migration plan",
        "completed",
        0,
        plan.files_total,
        0,
        plan.bytes_total,
        None,
    )?;

    // Step 2: Final cloud pull if leaving onedrive/gdrive while daemon is running
    if plan.will_final_pull {
        emitter.step(
            "final_pull",
            "Pulling latest cloud changes",
            "in_progress",
            0,
            plan.files_total,
            0,
            plan.bytes_total,
            None,
        )?;
        if let LockState::Running(info) = inspect_lock(&data_dir)?
            && maintenance_operation(&info).is_none()
        {
            let token = read_local_token(Some(&cfg), &data_dir);
            let http = loopback_http_client(Duration::from_secs(20))?;
            let url = format!(
                "{}/w/{workspace}/sync/trigger",
                info.url.trim_end_matches('/')
            );
            let mut req = http.post(&url).json(&json!({ "timeout_ms": 15_000 }));
            if let Some(tok) = token.as_deref() {
                req = req.bearer_auth(tok);
            }
            match req.send().await {
                Ok(resp) if resp.status().is_success() || resp.status().as_u16() == 202 => {}
                Ok(resp) if resp.status().as_u16() == 404 => {
                    // Older server binary without /sync/trigger: continue cleanly.
                }
                Ok(resp) => {
                    bail!(
                        "final cloud pull failed ({}); pass `--skip-final-pull` to migrate offline",
                        resp.status()
                    );
                }
                Err(e) => {
                    bail!(
                        "final cloud pull failed ({e}); pass `--skip-final-pull` to migrate offline"
                    );
                }
            }
        }
        emitter.step(
            "final_pull",
            "Pulling latest cloud changes",
            "completed",
            0,
            plan.files_total,
            0,
            plan.bytes_total,
            None,
        )?;
    }

    // Step 3: Block ALL operations (stop runner -> stop server -> acquire maintenance lock)
    emitter.step(
        "stopping_services",
        "Stopping services",
        "in_progress",
        0,
        plan.files_total,
        0,
        plan.bytes_total,
        None,
    )?;
    let runner_ws = match inspect_runner_lock(&data_dir) {
        RunnerLockState::Running(info) => Some(info.workspace),
        _ => None,
    };
    let was_runner_running = runner_ws.is_some();
    if was_runner_running {
        stop_runner_if_running(&data_dir, false).await?;
    }
    let was_server_running = stop_daemon_for_maintenance(&data_dir, Some(&cfg), false).await?;
    let maint_lock = LocalInstanceLock::acquire_maintenance(
        &data_dir,
        "sync-migrate",
        std::slice::from_ref(&workspace),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))?;
    emitter.step(
        "stopping_services",
        "Stopping services",
        "completed",
        0,
        plan.files_total,
        0,
        plan.bytes_total,
        None,
    )?;

    let now_iso = utc_now_rfc3339();
    let journal = SyncMigrationJournal {
        version: 1,
        workspace: workspace.clone(),
        phase: MigrationPhase::ServicesStopped,
        source_policy: plan.source_policy,
        conflict_policy: plan.conflict_policy,
        from_sync: plan.from.clone(),
        to_sync: plan.to.clone(),
        backup_archive: None,
        files_total: plan.files_total,
        files_copied: 0,
        bytes_total: plan.bytes_total,
        bytes_copied: 0,
        conflicts_created: Vec::new(),
        source_files_preserved: Vec::new(),
        was_server_running,
        was_runner_running,
        started_at: now_iso.clone(),
        updated_at: now_iso,
        last_error: None,
    };

    let outcome =
        execute_locked_migration_steps(&config_path, &data_dir, journal, &emitter, &hooks).await;

    // Release maintenance lock before restarting services or returning error!
    drop(maint_lock);

    match outcome {
        Ok(done) => {
            let (restarted_server, restarted_runner, sync_health) =
                restart_services_after_migration(
                    &config_path,
                    &data_dir,
                    &workspace,
                    cli_config,
                    done.was_server_running,
                    done.was_runner_running,
                    runner_ws.as_deref(),
                    &emitter,
                    done.files_copied,
                    done.files_total,
                    done.bytes_copied,
                    done.bytes_total,
                )
                .await?;

            if args.emit_progress_json {
                emit_ndjson_line(&json!({
                    "event": "completed",
                    "workspace": workspace,
                    "from": done.from_sync,
                    "to": done.to_sync,
                    "backup_archive": done.backup_archive,
                    "files_copied": done.files_copied,
                    "bytes_copied": done.bytes_copied,
                    "conflicts_created": done.conflicts_created,
                    "source_files_preserved": done.source_files_preserved,
                    "restarted_server": restarted_server,
                    "restarted_runner": restarted_runner,
                    "sync_health": sync_health,
                }))?;
            } else if json_mode {
                println!(
                    "{}",
                    serde_json::to_string_pretty(&json!({
                        "status": "migrated",
                        "workspace": workspace,
                        "from": done.from_sync,
                        "to": done.to_sync,
                        "backup_archive": done.backup_archive,
                        "files_copied": done.files_copied,
                        "bytes_copied": done.bytes_copied,
                        "conflicts_created": done.conflicts_created,
                        "source_files_preserved": done.source_files_preserved,
                        "restarted_server": restarted_server,
                        "restarted_runner": restarted_runner,
                        "sync_health": sync_health,
                    }))?
                );
            } else {
                print!(
                    "{}",
                    render_migration_done_human(
                        &done,
                        restarted_server,
                        restarted_runner,
                        &sync_health,
                    )
                );
            }
            Ok(())
        }
        Err((err, failed_journal)) => {
            let recovery_cmd = format!("escurel sync recover --workspace {workspace} --rollback");
            if args.emit_progress_json {
                let _ = emit_ndjson_line(&json!({
                    "event": "error",
                    "workspace": workspace,
                    "phase": failed_journal.phase.as_str(),
                    "error": error_text(&err),
                    "rolled_back": true,
                    "backup_archive": failed_journal.backup_archive,
                    "recovery_command": recovery_cmd,
                }));
            }
            bail!(
                "sync migration failed during {}: {} (prior config restored; recover with `{recovery_cmd}` or `--resume`)",
                failed_journal.phase.as_str(),
                error_text(&err)
            );
        }
    }
}

struct LockedMigrationOutcome {
    workspace: String,
    from_sync: SyncTargetSnapshot,
    to_sync: SyncTargetSnapshot,
    backup_archive: Option<String>,
    files_total: usize,
    files_copied: usize,
    bytes_total: u64,
    bytes_copied: u64,
    conflicts_created: Vec<String>,
    source_files_preserved: Vec<String>,
    was_server_running: bool,
    was_runner_running: bool,
}

async fn execute_locked_migration_steps(
    config_path: &Path,
    data_dir: &Path,
    mut journal: SyncMigrationJournal,
    emitter: &ProgressEmitter,
    hooks: &MigrationHooks,
) -> std::result::Result<LockedMigrationOutcome, (anyhow::Error, SyncMigrationJournal)> {
    let original_config_bytes = match std::fs::read(config_path) {
        Ok(b) => b,
        Err(e) => {
            return Err((
                anyhow::Error::new(e).context(format!("read original {}", config_path.display())),
                journal,
            ));
        }
    };
    let mut config_mutated = false;

    let res = execute_steps_4_to_6_inner(
        config_path,
        data_dir,
        &mut journal,
        &mut config_mutated,
        emitter,
        hooks,
    )
    .await;

    match res {
        Ok(()) => Ok(LockedMigrationOutcome {
            workspace: journal.workspace,
            from_sync: journal.from_sync,
            to_sync: journal.to_sync,
            backup_archive: journal.backup_archive,
            files_total: journal.files_total,
            files_copied: journal.files_copied,
            bytes_total: journal.bytes_total,
            bytes_copied: journal.bytes_copied,
            conflicts_created: journal.conflicts_created,
            source_files_preserved: journal.source_files_preserved,
            was_server_running: journal.was_server_running,
            was_runner_running: journal.was_runner_running,
        }),
        Err(err) => {
            if config_mutated {
                let _ = write_file_atomic(config_path, &original_config_bytes);
            }
            journal.last_error = Some(error_text(&err));
            journal.updated_at = utc_now_rfc3339();
            let _ = write_migration_journal(data_dir, &journal);
            Err((err, journal))
        }
    }
}

async fn execute_steps_4_to_6_inner(
    config_path: &Path,
    data_dir: &Path,
    journal: &mut SyncMigrationJournal,
    config_mutated: &mut bool,
    emitter: &ProgressEmitter,
    hooks: &MigrationHooks,
) -> Result<()> {
    let workspace = journal.workspace.clone();
    let ws_dir = WorkspaceLayout::new(data_dir, &workspace).ws_dir();
    create_dir_0700(&ws_dir)?;

    // Step 4: Journal + automatic pre-migration backup
    write_migration_journal(data_dir, journal)?;
    let existing_backup_ok = journal
        .backup_archive
        .as_deref()
        .is_some_and(|p| Path::new(p).is_file());

    if !existing_backup_ok {
        emitter.step(
            "creating_backup",
            "Creating backup",
            "in_progress",
            0,
            journal.files_total,
            0,
            journal.bytes_total,
            None,
        )?;
        let cfg_for_backup = load_config(config_path)?;
        let backup_path = unique_pre_migration_backup_path(data_dir, &workspace);
        create_backup_archive_at(
            config_path,
            &cfg_for_backup,
            data_dir,
            &workspace,
            &backup_path,
        )?;
        journal.backup_archive = Some(backup_path.display().to_string());
        journal.phase = MigrationPhase::BackupCreated;
        journal.updated_at = utc_now_rfc3339();
        write_migration_journal(data_dir, journal)?;
        emitter.step(
            "creating_backup",
            "Creating backup",
            "completed",
            0,
            journal.files_total,
            0,
            journal.bytes_total,
            journal.backup_archive.as_deref(),
        )?;
    }

    #[cfg(test)]
    if hooks.fail_after_phase == Some(MigrationPhase::BackupCreated) {
        bail!("injected failure after backup_created");
    }

    // Step 5: Copy & SHA-256 verify
    emitter.step(
        "copying_files",
        "Copying files",
        "in_progress",
        0,
        journal.files_total,
        0,
        journal.bytes_total,
        None,
    )?;
    journal.phase = MigrationPhase::CopyingFiles;
    journal.files_copied = 0;
    journal.bytes_copied = 0;
    journal.source_files_preserved.clear();
    journal.updated_at = utc_now_rfc3339();
    write_migration_journal(data_dir, journal)?;

    let (src_store, src_root, src_is_lf) = store_root_for_snapshot(&journal.from_sync, &ws_dir);
    let (dst_store, dst_root, dst_is_lf) = store_root_for_snapshot(&journal.to_sync, &ws_dir);
    let shared_local = snapshots_share_local_store(&journal.from_sync, &journal.to_sync, &ws_dir);

    if dst_is_lf {
        ensure_visible_workspace_dirs(&dst_root)?;
    } else {
        create_dir_0700(&WorkspaceLayout::new(data_dir, &workspace).tenant_root())?;
    }

    let device_name = journal
        .to_sync
        .device_name
        .as_deref()
        .or(journal.from_sync.device_name.as_deref())
        .map(str::to_owned)
        .unwrap_or_else(default_device_name);
    let device_seg = sanitize_device_segment(&device_name);

    let ignore_patterns = journal
        .from_sync
        .ignore
        .clone()
        .or_else(|| journal.to_sync.ignore.clone())
        .unwrap_or_default();
    let ignore_rules = IgnoreRules::new(&ignore_patterns);

    let mut verified_source_files_to_move: Vec<PathBuf> = Vec::new();
    let ts_ms = now_ms();

    if !shared_local {
        // 5a. Canonical `markdown/**` and `blobs/**` via FsStore + SHA-256 verification.
        let canonical_keys = list_canonical_keys(&src_store, &src_root, &workspace).await?;
        for key in &canonical_keys {
            let outcome = copy_canonical_key_verified(
                &src_store,
                &dst_store,
                &workspace,
                key,
                journal.conflict_policy,
                &device_seg,
                ts_ms,
                &mut journal.conflicts_created,
            )
            .await?;

            if src_is_lf && dst_is_lf {
                match outcome.move_eligibility {
                    MoveEligibility::VerifiedInDestination => {
                        let abs_src = src_root.join(key.path());
                        if abs_src.is_file() {
                            verified_source_files_to_move.push(abs_src);
                        }
                    }
                    MoveEligibility::PreservedInSource => {
                        if journal.source_policy == SourcePolicy::Move {
                            journal.source_files_preserved.push(key.path().to_owned());
                        }
                    }
                }
            }

            journal.files_copied += 1;
            journal.bytes_copied = journal.bytes_copied.saturating_add(outcome.bytes);
            if journal.files_total <= 50 || journal.files_copied.is_multiple_of(10) {
                emitter.step(
                    "copying_files",
                    "Copying files",
                    "in_progress",
                    journal.files_copied,
                    journal.files_total,
                    journal.bytes_copied,
                    journal.bytes_total,
                    Some(key.path()),
                )?;
            }
        }

        #[cfg(test)]
        if hooks.fail_after_phase == Some(MigrationPhase::CopyingFiles) {
            bail!("injected failure during copying_files");
        }

        // 5b. Workspace `data/**` files + SHA-256 verification.
        let src_data = data_dir_for_snapshot(&journal.from_sync, &ws_dir);
        let dst_data = data_dir_for_snapshot(&journal.to_sync, &ws_dir);
        if src_data != dst_data && src_data.is_dir() {
            let data_files = collect_relative_files(&src_data, &ignore_rules, &[])?;
            for (src_file, rel) in data_files {
                let outcome = copy_regular_file_verified(
                    &src_file,
                    &dst_data,
                    &rel,
                    "data/",
                    journal.conflict_policy,
                    &device_seg,
                    ts_ms,
                    &mut journal.conflicts_created,
                )?;
                if src_is_lf && dst_is_lf {
                    match outcome.move_eligibility {
                        MoveEligibility::VerifiedInDestination => {
                            verified_source_files_to_move.push(src_file);
                        }
                        MoveEligibility::PreservedInSource => {
                            if journal.source_policy == SourcePolicy::Move {
                                journal.source_files_preserved.push(format!("data/{rel}"));
                            }
                        }
                    }
                }
                journal.files_copied += 1;
                journal.bytes_copied = journal.bytes_copied.saturating_add(outcome.bytes);
            }
        }

        // 5c. Non-canonical user files ONLY on `local_folder -> local_folder`.
        if src_is_lf && dst_is_lf {
            let user_files =
                collect_relative_files(&src_root, &ignore_rules, &["markdown", "blobs", "data"])?;
            for (src_file, rel) in user_files {
                let outcome = copy_regular_file_verified(
                    &src_file,
                    &dst_root,
                    &rel,
                    "",
                    journal.conflict_policy,
                    &device_seg,
                    ts_ms,
                    &mut journal.conflicts_created,
                )?;
                match outcome.move_eligibility {
                    MoveEligibility::VerifiedInDestination => {
                        verified_source_files_to_move.push(src_file);
                    }
                    MoveEligibility::PreservedInSource => {
                        if journal.source_policy == SourcePolicy::Move {
                            journal.source_files_preserved.push(rel);
                        }
                    }
                }
                journal.files_copied += 1;
                journal.bytes_copied = journal.bytes_copied.saturating_add(outcome.bytes);
            }
        }

        journal.source_files_preserved.sort();
        journal.source_files_preserved.dedup();
    } else {
        #[cfg(test)]
        if hooks.fail_after_phase == Some(MigrationPhase::CopyingFiles) {
            bail!("injected failure during copying_files");
        }
    }

    journal.phase = MigrationPhase::FilesCopied;
    journal.updated_at = utc_now_rfc3339();
    write_migration_journal(data_dir, journal)?;
    emitter.step(
        "copying_files",
        "Copying files",
        "completed",
        journal.files_copied,
        journal.files_total,
        journal.bytes_copied,
        journal.bytes_total,
        None,
    )?;

    #[cfg(test)]
    if hooks.fail_after_phase == Some(MigrationPhase::FilesCopied) {
        bail!("injected failure after files_copied");
    }

    // 5d. Initial cloud sync when destination is OneDrive or Google Drive
    if journal.to_sync.kind_enum().is_cloud() {
        emitter.step(
            "initial_cloud_sync",
            "Initial cloud sync",
            "in_progress",
            journal.files_copied,
            journal.files_total,
            journal.bytes_copied,
            journal.bytes_total,
            journal.to_sync.folder.as_deref(),
        )?;
        journal.phase = MigrationPhase::InitialCloudSync;
        journal.updated_at = utc_now_rfc3339();
        write_migration_journal(data_dir, journal)?;

        archive_stale_peer_state(&ws_dir)?;
        let remote = build_remote_store_for_snapshot(data_dir, &workspace, &journal.to_sync)?;
        let cloud_conflicts = run_initial_cloud_peer_sync(
            &ws_dir,
            &workspace,
            &device_name,
            &dst_store,
            &dst_root,
            remote,
            &journal.to_sync,
            journal.conflict_policy,
        )
        .await?;
        for c in cloud_conflicts {
            if !journal.conflicts_created.contains(&c) {
                journal.conflicts_created.push(c);
            }
        }

        emitter.step(
            "initial_cloud_sync",
            "Initial cloud sync",
            "completed",
            journal.files_copied,
            journal.files_total,
            journal.bytes_copied,
            journal.bytes_total,
            None,
        )?;
    }

    #[cfg(test)]
    if hooks.fail_after_phase == Some(MigrationPhase::InitialCloudSync) {
        bail!("injected failure after initial_cloud_sync");
    }

    // 5e. Clean up stale local watch/peer state when leaving a sync backend
    // (NEVER delete any remote cloud files!).
    if journal.from_sync.kind_enum() == SyncKindArg::LocalFolder && !shared_local {
        let watch_state = ws_dir.join(WATCH_STATE_FILE);
        if watch_state.exists() {
            let _ = std::fs::remove_file(&watch_state);
        }
    }
    if journal.from_sync.kind_enum().is_cloud() && !journal.to_sync.kind_enum().is_cloud() {
        archive_stale_peer_state(&ws_dir)?;
    }
    if ws_dir.join("escurel.duckdb").exists() {
        let marker = ws_dir.join(REBUILD_CORPUS_MARKER);
        let _ = write_file_atomic(&marker, b"sync-migrate\n");
    }

    // Step 6: Atomic config commit + optional `--source-policy move` cleanup
    emitter.step(
        "updating_config",
        "Updating config",
        "in_progress",
        journal.files_copied,
        journal.files_total,
        journal.bytes_copied,
        journal.bytes_total,
        None,
    )?;

    let mut cfg = load_config(config_path)?;
    let new_sync = journal.to_sync.to_sync_section();
    if let Some(ref sec) = new_sync {
        validate_sync_section(&workspace, sec, data_dir, true)
            .map_err(|e| anyhow::anyhow!("{e}"))?;
    }
    {
        let ws = cfg
            .workspaces
            .get_mut(&workspace)
            .with_context(|| format!("workspace `{workspace}` is not declared in config.toml"))?;
        ws.sync = new_sync;
    }
    *config_mutated = true;
    save_config(config_path, &cfg)?;

    journal.phase = MigrationPhase::ConfigCommitted;
    journal.updated_at = utc_now_rfc3339();
    write_migration_journal(data_dir, journal)?;

    #[cfg(test)]
    if hooks.fail_after_phase == Some(MigrationPhase::ConfigCommitted) {
        bail!("injected failure after config_committed");
    }

    // Optional `--source-policy move`: ONLY on `local_folder -> local_folder`
    // AFTER SHA-256 verification + atomic config commit!
    if journal.source_policy == SourcePolicy::Move && src_is_lf && dst_is_lf && !shared_local {
        for src_file in &verified_source_files_to_move {
            if src_file.starts_with(&src_root) && src_file.is_file() {
                let _ = std::fs::remove_file(src_file);
            }
        }
        prune_empty_subdirs(&src_root);
    }

    journal.phase = MigrationPhase::Completed;
    journal.updated_at = utc_now_rfc3339();
    clear_migration_journal(data_dir, &workspace)?;

    emitter.step(
        "updating_config",
        "Updating config",
        "completed",
        journal.files_copied,
        journal.files_total,
        journal.bytes_copied,
        journal.bytes_total,
        None,
    )?;
    let _ = hooks;
    Ok(())
}

#[allow(clippy::too_many_arguments)]
async fn restart_services_after_migration(
    config_path: &Path,
    data_dir: &Path,
    workspace: &str,
    cli_config: Option<&Path>,
    was_server_running: bool,
    was_runner_running: bool,
    runner_workspace: Option<&str>,
    emitter: &ProgressEmitter,
    files_copied: usize,
    files_total: usize,
    bytes_copied: u64,
    bytes_total: u64,
) -> Result<(bool, bool, SyncHealthReport)> {
    let mut restarted_server = false;
    let mut restarted_runner = false;
    let mut readyz_body = None;

    if was_server_running || was_runner_running {
        emitter.step(
            "restarting",
            "Restarting",
            "in_progress",
            files_copied,
            files_total,
            bytes_copied,
            bytes_total,
            None,
        )?;
    }

    if was_server_running {
        let up_val = cmd_up(
            UpArgs {
                foreground: false,
                confirm_reembed: false,
                server_bin: None,
                timeout_secs: 30,
            },
            cli_config,
        )
        .await
        .context("failed to restart escurel-server after sync migration")?;
        restarted_server = true;
        if let Some(url) = up_val["url"].as_str() {
            let cfg_for_tok = load_config(config_path).ok();
            let bearer = read_local_token(cfg_for_tok.as_ref(), data_dir);
            let http = loopback_http_client(Duration::from_secs(5))?;
            let readyz_url = format!("{}/w/{workspace}/readyz", url.trim_end_matches('/'));
            for attempt in 0..50 {
                let mut req = http.get(&readyz_url);
                if let Some(tok) = bearer.as_deref() {
                    req = req.bearer_auth(tok);
                }
                if let Ok(resp) = req.send().await
                    && let Ok(body) = resp.json::<Value>().await
                {
                    let is_syncing = body["sync_health"]["state"].as_str() == Some("syncing");
                    readyz_body = Some(body);
                    if !is_syncing {
                        break;
                    }
                }
                if attempt < 49 {
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            }
        }
    }

    if was_runner_running {
        let _ = cmd_runner(
            RunnerCmd::Up(RunnerUpArgs {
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
            }),
            runner_workspace.or(Some(workspace)),
            cli_config,
        )
        .await
        .context("failed to restart escurel-runner after sync migration")?;
        restarted_runner = true;
    }

    if was_server_running || was_runner_running {
        emitter.step(
            "restarting",
            "Restarting",
            "completed",
            files_copied,
            files_total,
            bytes_copied,
            bytes_total,
            None,
        )?;
    }

    let cfg = load_config(config_path)?;
    let sync_health =
        evaluate_workspace_sync_health(&cfg, data_dir, workspace, readyz_body.as_ref(), None, None);
    Ok((restarted_server, restarted_runner, sync_health))
}

// ---------------------------------------------------------------------------
// 5. `escurel sync recover --rollback | --resume`
// ---------------------------------------------------------------------------

async fn cmd_sync_recover(
    args: SyncRecoverArgs,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
    json_mode: bool,
) -> Result<()> {
    let config_path = resolve_config_path(cli_config)?;
    let cfg = load_config(&config_path)?;
    let data_dir = resolve_data_dir(Some(&cfg))?;
    let workspace = resolve_workspace(&cfg, cli_workspace)?;

    if let LockState::Running(info) = inspect_lock(&data_dir)? {
        refuse_during_maintenance(&info)?;
    }

    let journal = read_migration_journal(&data_dir, &workspace)?
        .filter(|j| j.phase.is_unfinished())
        .with_context(|| {
            format!("no unfinished sync migration journal found for workspace `{workspace}`")
        })?;
    let from_phase = journal.phase;
    let emitter = ProgressEmitter {
        ndjson: args.emit_progress_json,
    };

    // Ensure services are stopped and hold `maintenance://sync-migrate` while recovering.
    let runner_ws = match inspect_runner_lock(&data_dir) {
        RunnerLockState::Running(info) => Some(info.workspace),
        _ => None,
    };
    let _ = stop_runner_if_running(&data_dir, false).await?;
    let _ = stop_daemon_for_maintenance(&data_dir, Some(&cfg), false).await?;
    let maint_lock = LocalInstanceLock::acquire_maintenance(
        &data_dir,
        "sync-migrate",
        std::slice::from_ref(&workspace),
    )
    .map_err(|e| anyhow::anyhow!("{e}"))?;

    if args.rollback {
        let backup_archive = journal.backup_archive.clone();
        let was_server = journal.was_server_running;
        let was_runner = journal.was_runner_running;

        // 1. Restore pre-migration sync config in config.toml.
        let mut updated_cfg = load_config(&config_path)?;
        {
            let ws = updated_cfg
                .workspaces
                .get_mut(&workspace)
                .with_context(|| {
                    format!("workspace `{workspace}` is not declared in config.toml")
                })?;
            ws.sync = journal.from_sync.to_sync_section();
        }
        save_config(&config_path, &updated_cfg)?;

        // 2. Restore canonical files from pre-migration backup archive if present.
        if let Some(archive_str) = backup_archive.as_deref() {
            let archive_path = Path::new(archive_str);
            if archive_path.is_file() {
                restore_archive_without_lock(archive_path, &workspace, cli_config, &data_dir)
                    .with_context(|| {
                        format!(
                            "restore pre-migration backup archive {}",
                            archive_path.display()
                        )
                    })?;
            }
        }

        let ws_dir = WorkspaceLayout::new(&data_dir, &workspace).ws_dir();
        if ws_dir.join("escurel.duckdb").exists() {
            let _ = write_file_atomic(&ws_dir.join(REBUILD_CORPUS_MARKER), b"sync-rollback\n");
        }

        // 3. Clear journal & drop maintenance lock.
        clear_migration_journal(&data_dir, &workspace)?;
        drop(maint_lock);

        let (restarted_server, restarted_runner, sync_health) = restart_services_after_migration(
            &config_path,
            &data_dir,
            &workspace,
            cli_config,
            was_server,
            was_runner,
            runner_ws.as_deref(),
            &emitter,
            0,
            0,
            0,
            0,
        )
        .await?;

        let payload = json!({
            "status": "recovered",
            "mode": "rollback",
            "workspace": workspace,
            "from_phase": from_phase.as_str(),
            "backup_archive": backup_archive,
            "restarted_server": restarted_server,
            "restarted_runner": restarted_runner,
            "sync_health": sync_health,
        });
        if json_mode || args.emit_progress_json {
            println!("{}", serde_json::to_string_pretty(&payload)?);
        } else {
            print!(
                "{}",
                render_recover_human(
                    "rollback",
                    &workspace,
                    from_phase.as_str(),
                    backup_archive.as_deref(),
                    &[],
                    restarted_server,
                    restarted_runner,
                    &sync_health,
                )
            );
        }
        return Ok(());
    }

    // `--resume`: complete migration idempotently from the journal!
    let outcome = execute_locked_migration_steps(
        &config_path,
        &data_dir,
        journal,
        &emitter,
        &MigrationHooks::default(),
    )
    .await;
    drop(maint_lock);

    match outcome {
        Ok(done) => {
            let (restarted_server, restarted_runner, sync_health) =
                restart_services_after_migration(
                    &config_path,
                    &data_dir,
                    &workspace,
                    cli_config,
                    done.was_server_running,
                    done.was_runner_running,
                    runner_ws.as_deref(),
                    &emitter,
                    done.files_copied,
                    done.files_total,
                    done.bytes_copied,
                    done.bytes_total,
                )
                .await?;
            let payload = json!({
                "status": "recovered",
                "mode": "resume",
                "workspace": workspace,
                "from_phase": from_phase.as_str(),
                "backup_archive": done.backup_archive,
                "files_copied": done.files_copied,
                "bytes_copied": done.bytes_copied,
                "conflicts_created": done.conflicts_created,
                "source_files_preserved": done.source_files_preserved,
                "restarted_server": restarted_server,
                "restarted_runner": restarted_runner,
                "sync_health": sync_health,
            });
            if json_mode || args.emit_progress_json {
                println!("{}", serde_json::to_string_pretty(&payload)?);
            } else {
                print!(
                    "{}",
                    render_recover_human(
                        "resume",
                        &workspace,
                        from_phase.as_str(),
                        done.backup_archive.as_deref(),
                        &done.source_files_preserved,
                        restarted_server,
                        restarted_runner,
                        &sync_health,
                    )
                );
            }
            Ok(())
        }
        Err((err, failed_journal)) => {
            bail!(
                "sync recovery (--resume) failed during {}: {} (try `escurel sync recover --workspace {workspace} --rollback`)",
                failed_journal.phase.as_str(),
                error_text(&err)
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Initial Cloud Peer Sync (peer-state.json v1 compatible with PeerMirror)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
struct PersistedPeerPageState {
    remote_id: String,
    remote_version: String,
    sha256: String,
    #[serde(default)]
    local_sha256: String,
    remote_path: String,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct PersistedPeerState {
    version: u32,
    device_id: String,
    last_change_token: Option<String>,
    last_sync_at: Option<i64>,
    pages: BTreeMap<String, PersistedPeerPageState>,
    conflicts: Vec<DiskPeerConflict>,
    #[serde(default)]
    tombstones: BTreeMap<String, i64>,
}

fn mirrored_remote_path(lane_path: &str, kinds: &BTreeSet<String>) -> Option<String> {
    let rest = lane_path.strip_prefix("markdown/instances/")?;
    let (kind, file) = rest.split_once('/')?;
    if !kinds.contains(kind)
        || file.contains('/')
        || file.contains('@')
        || file.starts_with('.')
        || !file.ends_with(".md")
        || file.len() <= ".md".len()
    {
        return None;
    }
    Some(rest.to_owned())
}

fn mirrored_remote_path_for_pull(
    lane_path: &str,
    explicit_allowlist: bool,
    kinds: &BTreeSet<String>,
    excluded: &BTreeSet<String>,
) -> Option<String> {
    let rest = lane_path.strip_prefix("markdown/instances/")?;
    let (kind, file) = rest.split_once('/')?;
    if file.contains('/')
        || file.contains('@')
        || file.starts_with('.')
        || !file.ends_with(".md")
        || file.len() <= ".md".len()
    {
        return None;
    }
    if explicit_allowlist {
        if !kinds.contains(kind) {
            return None;
        }
    } else if is_excluded_system_peer_sync_kind(kind) || excluded.contains(kind) {
        return None;
    }
    Some(rest.to_owned())
}

fn build_oauth_provider_for_snapshot(
    data_dir: &Path,
    workspace: &str,
    snap: &SyncTargetSnapshot,
) -> Result<Arc<DeviceOAuthTokenProvider>> {
    let provider = snap
        .kind_enum()
        .provider()
        .context("expected cloud provider for OAuth")?;
    let cid = snap
        .client_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .context("missing OAuth client_id")?;
    let token_path =
        WorkspaceLayout::new(data_dir, workspace).oauth_provider_token_path(provider.as_str());
    let mut oauth_cfg = match provider {
        MirrorProviderArg::Onedrive => DeviceOAuthConfig::microsoft_graph(cid, &token_path),
        MirrorProviderArg::Gdrive => DeviceOAuthConfig::google_drive(cid, &token_path),
    };
    if let Some(url) = snap.device_code_url.as_deref() {
        oauth_cfg.device_authorization_url = url.to_owned();
    }
    if let Some(url) = snap.token_url.as_deref() {
        oauth_cfg.token_url = url.to_owned();
    }
    if provider == MirrorProviderArg::Gdrive
        && let (Some(secret), _) = resolve_oauth_client_secret(None, data_dir, workspace, provider)?
    {
        oauth_cfg.client_secret = Some(SecretString::new(secret));
    }
    Ok(Arc::new(
        DeviceOAuthTokenProvider::new(oauth_cfg).context("invalid OAuth device configuration")?,
    ))
}

async fn resolve_gdrive_folder_id(
    data_dir: &Path,
    workspace: &str,
    snap: &SyncTargetSnapshot,
) -> Result<String> {
    let oauth_provider = build_oauth_provider_for_snapshot(data_dir, workspace, snap)?;
    let folder = snap.folder.as_deref().unwrap_or("Escurel").to_owned();
    let mut drive_cfg = DriveConfig::my_drive("", oauth_provider, "drive");
    if let Some(base) = snap.api_base.as_deref() {
        drive_cfg.api_base = base.trim_end_matches('/').to_owned();
    }
    let drive_store = DriveStore::open(drive_cfg).context("open Google Drive client")?;
    drive_store
        .resolve_or_create_folder_path(&folder)
        .await
        .with_context(|| format!("resolve/create Google Drive folder `{folder}`"))
}

fn build_remote_store_for_snapshot(
    data_dir: &Path,
    workspace: &str,
    snap: &SyncTargetSnapshot,
) -> Result<Arc<dyn RemoteStore>> {
    let oauth_provider = build_oauth_provider_for_snapshot(data_dir, workspace, snap)?;
    match snap.kind_enum() {
        SyncKindArg::Onedrive => {
            let folder = snap
                .folder
                .clone()
                .unwrap_or_else(|| format!("Escurel/{workspace}"));
            let mut cfg = GraphStoreConfig::personal_onedrive(oauth_provider, folder);
            if let Some(base) = snap.api_base.as_deref() {
                cfg.graph_url = base.trim_end_matches('/').to_owned();
            }
            Ok(Arc::new(
                GraphStore::new(cfg).context("open Microsoft Graph OneDrive store")?,
            ))
        }
        SyncKindArg::Gdrive => {
            let folder_id = snap
                .folder_id
                .as_deref()
                .filter(|s| !s.is_empty())
                .context("Google Drive target requires folder_id")?;
            let mut cfg = DriveConfig::my_drive(folder_id, oauth_provider, "drive");
            if let Some(base) = snap.api_base.as_deref() {
                cfg.api_base = base.trim_end_matches('/').to_owned();
            }
            Ok(Arc::new(
                DriveStore::open(cfg).context("open Google Drive store")?,
            ))
        }
        other => bail!("unsupported cloud remote store kind `{}`", other.as_str()),
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_initial_cloud_peer_sync(
    ws_dir: &Path,
    workspace: &str,
    device_name: &str,
    dst_store: &FsStore,
    dst_root: &Path,
    remote: Arc<dyn RemoteStore>,
    to_sync: &SyncTargetSnapshot,
    conflict_policy: ConflictPolicy,
) -> Result<Vec<String>> {
    let md_dir = markdown_dir_for_snapshot(to_sync, ws_dir, workspace);
    let explicit_kinds = to_sync.kinds.as_deref().filter(|l| !l.is_empty());
    let kind_resolution = resolve_peer_sync_kinds(&md_dir, explicit_kinds)
        .map_err(|e| anyhow::anyhow!("workspace `{workspace}` {e}"))?;
    let explicit_allowlist = explicit_kinds.is_some();
    let kinds: BTreeSet<String> = kind_resolution.mirrored_kinds.iter().cloned().collect();
    let excluded_kinds: BTreeSet<String> = kind_resolution
        .excluded_kinds
        .iter()
        .map(|e| e.kind.clone())
        .collect();
    let device_seg = sanitize_device_segment(device_name);
    let mut state = PersistedPeerState {
        version: 1,
        device_id: device_name.to_owned(),
        last_change_token: None,
        last_sync_at: None,
        pages: BTreeMap::new(),
        conflicts: Vec::new(),
        tombstones: BTreeMap::new(),
    };
    let mut conflicts_created = Vec::new();

    // 1. Capture change token before listing (matching PeerMirror::pull_changes).
    let token_before = match remote.change_token().await {
        Ok(tok) => Some(tok),
        Err(StoreError::Io(e)) if e.kind() == std::io::ErrorKind::Unsupported => None,
        Err(e) => return Err(e.into()),
    };

    // 2. Pull existing remote pages & reconcile against local canonical pages.
    let entries = remote
        .list_folder()
        .await
        .context("list remote cloud folder")?;
    for entry in entries {
        let Some(remote_path) = entry.path.as_deref() else {
            continue;
        };
        if !matches!(entry.kind, EntryKind::File)
            || remote_path.starts_with("originals/")
            || remote_path.starts_with("archive/")
            || !remote_path.ends_with(".md")
        {
            continue;
        }
        let page_id = format!("markdown/instances/{remote_path}");
        if mirrored_remote_path_for_pull(&page_id, explicit_allowlist, &kinds, &excluded_kinds)
            .is_none()
        {
            continue;
        }
        let rkey = Key::new(workspace, remote_path)
            .map_err(|e| anyhow::anyhow!("invalid remote key `{remote_path}`: {e}"))?;
        let Some(meta) = remote.stat(&rkey).await? else {
            continue;
        };
        let remote_file = remote.read(&meta.file).await?;
        let remote_sha = sha256_hex(&remote_file.body);
        let lkey = Key::new(workspace, &page_id)
            .map_err(|e| anyhow::anyhow!("invalid local page key `{page_id}`: {e}"))?;

        match dst_store.read(&lkey).await {
            Err(StoreError::NotFound(_)) => {
                dst_store
                    .write(&lkey, remote_file.body.to_vec().into())
                    .await?;
                state.pages.insert(
                    page_id,
                    PersistedPeerPageState {
                        remote_id: remote_file.meta.file.id,
                        remote_version: remote_file.meta.version,
                        sha256: remote_sha.clone(),
                        local_sha256: remote_sha,
                        remote_path: remote_path.to_owned(),
                    },
                );
            }
            Ok(local_bytes) => {
                let local_sha = sha256_hex(&local_bytes);
                if local_sha == remote_sha {
                    state.pages.insert(
                        page_id,
                        PersistedPeerPageState {
                            remote_id: remote_file.meta.file.id,
                            remote_version: remote_file.meta.version,
                            sha256: remote_sha,
                            local_sha256: local_sha,
                            remote_path: remote_path.to_owned(),
                        },
                    );
                } else {
                    reconcile_cloud_conflict(
                        remote.as_ref(),
                        dst_store,
                        workspace,
                        device_name,
                        &device_seg,
                        &page_id,
                        remote_path,
                        &lkey,
                        &remote_file,
                        &local_bytes,
                        conflict_policy,
                        &mut state,
                        &mut conflicts_created,
                    )
                    .await?;
                }
            }
            Err(e) => return Err(e.into()),
        }
    }

    // 3. Push all local mirrored canonical pages not yet on remote.
    let local_keys = list_canonical_keys(dst_store, dst_root, workspace).await?;
    for lkey in local_keys {
        let page_id = lkey.path().to_owned();
        if state.pages.contains_key(&page_id) {
            continue;
        }
        let Some(remote_path) = mirrored_remote_path(&page_id, &kinds) else {
            continue;
        };
        let local_bytes = dst_store.read(&lkey).await?;
        let local_sha = sha256_hex(&local_bytes);
        let rkey = Key::new(workspace, &remote_path)
            .map_err(|e| anyhow::anyhow!("invalid remote key `{remote_path}`: {e}"))?;
        match remote.create(&rkey, local_bytes.to_vec().into()).await {
            Ok(meta) => {
                state.pages.insert(
                    page_id,
                    PersistedPeerPageState {
                        remote_id: meta.file.id,
                        remote_version: meta.version,
                        sha256: local_sha.clone(),
                        local_sha256: local_sha,
                        remote_path,
                    },
                );
            }
            Err(StoreError::Changed(_)) => {
                // Concurrent peer created it between list and create: pull remote head and apply conflict_policy.
                if let Some(meta) = remote.stat(&rkey).await? {
                    let remote_file = remote.read(&meta.file).await?;
                    let remote_sha = sha256_hex(&remote_file.body);
                    if remote_sha == local_sha {
                        state.pages.insert(
                            page_id,
                            PersistedPeerPageState {
                                remote_id: remote_file.meta.file.id,
                                remote_version: remote_file.meta.version,
                                sha256: remote_sha,
                                local_sha256: local_sha,
                                remote_path,
                            },
                        );
                    } else {
                        reconcile_cloud_conflict(
                            remote.as_ref(),
                            dst_store,
                            workspace,
                            device_name,
                            &device_seg,
                            &page_id,
                            &remote_path,
                            &lkey,
                            &remote_file,
                            &local_bytes,
                            conflict_policy,
                            &mut state,
                            &mut conflicts_created,
                        )
                        .await?;
                    }
                }
            }
            Err(e) => return Err(e.into()),
        }
    }

    state.last_change_token = token_before;
    state.last_sync_at = Some(now_ms());
    let peer_state_path = ws_dir.join(PEER_STATE_FILE);
    let encoded = serde_json::to_vec_pretty(&state).context("serialize peer-state.json")?;
    write_file_atomic(&peer_state_path, &encoded)
        .with_context(|| format!("write {}", peer_state_path.display()))?;
    Ok(conflicts_created)
}

#[allow(clippy::too_many_arguments)]
async fn reconcile_cloud_conflict(
    remote: &dyn RemoteStore,
    dst_store: &FsStore,
    workspace: &str,
    device_name: &str,
    device_seg: &str,
    page_id: &str,
    remote_path: &str,
    lkey: &Key,
    remote_file: &escurel_storage::RemoteFile,
    local_bytes: &[u8],
    conflict_policy: ConflictPolicy,
    state: &mut PersistedPeerState,
    conflicts_created: &mut Vec<String>,
) -> Result<()> {
    let remote_sha = sha256_hex(&remote_file.body);
    let local_sha = sha256_hex(local_bytes);
    match conflict_policy {
        ConflictPolicy::KeepBoth => {
            let ts = now_ms();
            let (c_remote_path, c_meta) = create_conflict_on_remote(
                remote,
                workspace,
                remote_path,
                device_seg,
                ts,
                local_bytes.to_vec(),
            )
            .await?;
            let c_page_id = format!("markdown/instances/{c_remote_path}");
            let c_lkey = Key::new(workspace, &c_page_id).map_err(|e| anyhow::anyhow!("{e}"))?;
            // Keep remote head as canonical and preserve local edit in conflict copy.
            dst_store
                .write(lkey, remote_file.body.to_vec().into())
                .await?;
            dst_store
                .write(&c_lkey, local_bytes.to_vec().into())
                .await?;
            state.pages.insert(
                page_id.to_owned(),
                PersistedPeerPageState {
                    remote_id: remote_file.meta.file.id.clone(),
                    remote_version: remote_file.meta.version.clone(),
                    sha256: remote_sha.clone(),
                    local_sha256: remote_sha,
                    remote_path: remote_path.to_owned(),
                },
            );
            state.pages.insert(
                c_page_id.clone(),
                PersistedPeerPageState {
                    remote_id: c_meta.file.id,
                    remote_version: c_meta.version,
                    sha256: local_sha.clone(),
                    local_sha256: local_sha,
                    remote_path: c_remote_path.clone(),
                },
            );
            state.conflicts.push(DiskPeerConflict {
                page_id: page_id.to_owned(),
                remote_path: remote_path.to_owned(),
                conflict_page_id: c_page_id.clone(),
                conflict_remote_path: c_remote_path,
                device_id: device_name.to_owned(),
                detected_at_ms: ts,
            });
            conflicts_created.push(c_page_id);
        }
        ConflictPolicy::PreferRemote => {
            dst_store
                .write(lkey, remote_file.body.to_vec().into())
                .await?;
            state.pages.insert(
                page_id.to_owned(),
                PersistedPeerPageState {
                    remote_id: remote_file.meta.file.id.clone(),
                    remote_version: remote_file.meta.version.clone(),
                    sha256: remote_sha.clone(),
                    local_sha256: remote_sha,
                    remote_path: remote_path.to_owned(),
                },
            );
        }
        ConflictPolicy::PreferLocal => {
            let updated = remote
                .replace(
                    &remote_file.meta.file,
                    local_bytes.to_vec().into(),
                    &remote_file.meta.version,
                )
                .await?;
            state.pages.insert(
                page_id.to_owned(),
                PersistedPeerPageState {
                    remote_id: updated.file.id,
                    remote_version: updated.version,
                    sha256: local_sha.clone(),
                    local_sha256: local_sha,
                    remote_path: remote_path.to_owned(),
                },
            );
        }
    }
    Ok(())
}

async fn create_conflict_on_remote(
    remote: &dyn RemoteStore,
    workspace: &str,
    remote_path: &str,
    device_seg: &str,
    ts_ms: i64,
    bytes: Vec<u8>,
) -> Result<(String, escurel_storage::RemoteMeta)> {
    for attempt in 0..MAX_CONFLICT_RETRIES {
        let candidate = make_conflict_path(remote_path, device_seg, ts_ms, attempt);
        let key = Key::new(workspace, &candidate)
            .map_err(|e| anyhow::anyhow!("invalid conflict key `{candidate}`: {e}"))?;
        match remote.create(&key, bytes.clone().into()).await {
            Ok(meta) => return Ok((candidate, meta)),
            Err(StoreError::Changed(_)) => continue,
            Err(e) => return Err(e.into()),
        }
    }
    bail!("exhausted conflict path retries for `{remote_path}`")
}

fn archive_stale_peer_state(ws_dir: &Path) -> Result<()> {
    let active = ws_dir.join(PEER_STATE_FILE);
    if !active.exists() {
        return Ok(());
    }
    let stamp = chrono::Utc::now().format("%Y%m%dT%H%M%SZ");
    let mut archived = ws_dir.join(format!("{PEER_STATE_FILE}.archived.{stamp}"));
    if archived.exists() {
        archived = ws_dir.join(format!("{PEER_STATE_FILE}.archived.{stamp}.{}", now_ms()));
    }
    std::fs::rename(&active, &archived).with_context(|| {
        format!(
            "archive stale peer-state {} -> {}",
            active.display(),
            archived.display()
        )
    })?;
    Ok(())
}

// ---------------------------------------------------------------------------
// File copy, SHA-256 verification, conflict grammar, and utilities
// ---------------------------------------------------------------------------

/// Sanitize a device label into a lowercase filename-safe segment
/// (matches `escurel_mirror::conflict::sanitize_device_segment`).
pub(crate) fn sanitize_device_segment(device_id: &str) -> String {
    let mut out = String::with_capacity(device_id.len());
    let mut prev_dash = false;
    for ch in device_id.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() || lower == '_' {
            out.push(lower);
            prev_dash = false;
        } else if !prev_dash && !out.is_empty() {
            out.push('-');
            prev_dash = true;
        }
    }
    let trimmed = out.trim_end_matches('-');
    if trimmed.is_empty() {
        "device".to_owned()
    } else {
        trimmed.to_owned()
    }
}

/// Construct `<base>.conflict-<device>-<ts>[-<attempt>].<ext>`
/// (matches `escurel_mirror::conflict::make_conflict_remote_path` for `.md`).
pub(crate) fn make_conflict_path(
    rel_path: &str,
    device_seg: &str,
    ts_ms: i64,
    attempt: usize,
) -> String {
    let (dir, file) = match rel_path.rsplit_once('/') {
        Some((d, f)) => (Some(d), f),
        None => (None, rel_path),
    };
    let (stem, ext) = match file.rsplit_once('.') {
        Some((s, e)) if !s.is_empty() => (s, Some(e)),
        _ => (file, None),
    };
    let suffix = if attempt == 0 {
        format!(".conflict-{device_seg}-{ts_ms}")
    } else {
        format!(".conflict-{device_seg}-{ts_ms}-{attempt}")
    };
    let conflict_file = match ext {
        Some(e) => format!("{stem}{suffix}.{e}"),
        None => format!("{stem}{suffix}"),
    };
    match dir {
        Some(d) => format!("{d}/{conflict_file}"),
        None => conflict_file,
    }
}

async fn find_free_conflict_key(
    dst_store: &FsStore,
    workspace: &str,
    rel_path: &str,
    device_seg: &str,
    ts_ms: i64,
) -> Result<String> {
    for attempt in 0..MAX_CONFLICT_RETRIES {
        let candidate = make_conflict_path(rel_path, device_seg, ts_ms, attempt);
        let key = Key::new(workspace, &candidate)
            .map_err(|e| anyhow::anyhow!("invalid conflict key `{candidate}`: {e}"))?;
        match dst_store.read(&key).await {
            Err(StoreError::NotFound(_)) => return Ok(candidate),
            Ok(_) => continue,
            Err(e) => return Err(e.into()),
        }
    }
    bail!("exhausted conflict filename attempts for `{rel_path}`")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum MoveEligibility {
    /// Destination already held SHA-256 identical bytes or source bytes were
    /// written to destination (canonical or conflict copy) and SHA-256 verified.
    VerifiedInDestination,
    /// Destination held different bytes and `ConflictPolicy::PreferRemote` kept
    /// destination untouched, so source bytes were not transferred and MUST NOT
    /// be deleted under `SourcePolicy::Move`.
    PreservedInSource,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct CopyFileOutcome {
    bytes: u64,
    move_eligibility: MoveEligibility,
}

#[allow(clippy::too_many_arguments)]
async fn copy_canonical_key_verified(
    src_store: &FsStore,
    dst_store: &FsStore,
    workspace: &str,
    key: &Key,
    policy: ConflictPolicy,
    device_seg: &str,
    ts_ms: i64,
    conflicts_created: &mut Vec<String>,
) -> Result<CopyFileOutcome> {
    let src_bytes = src_store.read(key).await?;
    let src_sha = sha256_hex(&src_bytes);

    let (written_key, move_eligibility) = match dst_store.read(key).await {
        Ok(dst_bytes) => {
            if sha256_hex(&dst_bytes) == src_sha {
                (None, MoveEligibility::VerifiedInDestination)
            } else {
                match policy {
                    ConflictPolicy::KeepBoth => {
                        let conflict_rel = find_free_conflict_key(
                            dst_store,
                            workspace,
                            key.path(),
                            device_seg,
                            ts_ms,
                        )
                        .await?;
                        let ckey = Key::new(workspace, &conflict_rel).map_err(|e| {
                            anyhow::anyhow!("invalid conflict key `{conflict_rel}`: {e}")
                        })?;
                        dst_store.write(&ckey, src_bytes.to_vec().into()).await?;
                        if !conflicts_created.contains(&conflict_rel) {
                            conflicts_created.push(conflict_rel);
                        }
                        (Some(ckey), MoveEligibility::VerifiedInDestination)
                    }
                    ConflictPolicy::PreferLocal => {
                        dst_store.write(key, src_bytes.to_vec().into()).await?;
                        (Some(key.clone()), MoveEligibility::VerifiedInDestination)
                    }
                    ConflictPolicy::PreferRemote => {
                        // Keep destination untouched; source bytes were NOT copied.
                        (None, MoveEligibility::PreservedInSource)
                    }
                }
            }
        }
        Err(StoreError::NotFound(_)) => {
            dst_store.write(key, src_bytes.to_vec().into()).await?;
            (Some(key.clone()), MoveEligibility::VerifiedInDestination)
        }
        Err(e) => return Err(e.into()),
    };

    if let Some(ref wkey) = written_key {
        let verify = dst_store.read(wkey).await?;
        if sha256_hex(&verify) != src_sha {
            bail!(
                "SHA-256 verification mismatch after copying `{}`",
                wkey.path()
            );
        }
    }

    Ok(CopyFileOutcome {
        bytes: src_bytes.len() as u64,
        move_eligibility,
    })
}

#[allow(clippy::too_many_arguments)]
fn copy_regular_file_verified(
    src_file: &Path,
    dst_root: &Path,
    rel_slash: &str,
    conflict_prefix: &str,
    policy: ConflictPolicy,
    device_seg: &str,
    ts_ms: i64,
    conflicts_created: &mut Vec<String>,
) -> Result<CopyFileOutcome> {
    let src_bytes =
        std::fs::read(src_file).with_context(|| format!("read {}", src_file.display()))?;
    let src_sha = sha256_hex(&src_bytes);
    let dst_file = dst_root.join(rel_slash);

    let (written_path, move_eligibility) = if dst_file.is_file() {
        let existing =
            std::fs::read(&dst_file).with_context(|| format!("read {}", dst_file.display()))?;
        if sha256_hex(&existing) == src_sha {
            (None, MoveEligibility::VerifiedInDestination)
        } else {
            match policy {
                ConflictPolicy::KeepBoth => {
                    let mut chosen = None;
                    for attempt in 0..MAX_CONFLICT_RETRIES {
                        let cand_rel = make_conflict_path(rel_slash, device_seg, ts_ms, attempt);
                        let cand_path = dst_root.join(&cand_rel);
                        if !cand_path.exists() {
                            chosen = Some((cand_rel, cand_path));
                            break;
                        }
                    }
                    let (cand_rel, cand_path) = chosen.with_context(|| {
                        format!("exhausted conflict filename attempts for `{rel_slash}`")
                    })?;
                    if let Some(parent) = cand_path.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    write_file_atomic(&cand_path, &src_bytes)?;
                    let recorded = format!("{conflict_prefix}{cand_rel}");
                    if !conflicts_created.contains(&recorded) {
                        conflicts_created.push(recorded);
                    }
                    (Some(cand_path), MoveEligibility::VerifiedInDestination)
                }
                ConflictPolicy::PreferLocal => {
                    if let Some(parent) = dst_file.parent() {
                        std::fs::create_dir_all(parent)?;
                    }
                    write_file_atomic(&dst_file, &src_bytes)?;
                    (Some(dst_file), MoveEligibility::VerifiedInDestination)
                }
                ConflictPolicy::PreferRemote => (None, MoveEligibility::PreservedInSource),
            }
        }
    } else {
        if let Some(parent) = dst_file.parent() {
            std::fs::create_dir_all(parent)?;
        }
        write_file_atomic(&dst_file, &src_bytes)?;
        (Some(dst_file), MoveEligibility::VerifiedInDestination)
    };

    if let Some(ref written) = written_path {
        let verify =
            std::fs::read(written).with_context(|| format!("verify {}", written.display()))?;
        if sha256_hex(&verify) != src_sha {
            bail!(
                "SHA-256 verification mismatch after copying {}",
                written.display()
            );
        }
    }

    Ok(CopyFileOutcome {
        bytes: src_bytes.len() as u64,
        move_eligibility,
    })
}

fn prune_empty_subdirs(root: &Path) {
    let mut dirs: Vec<PathBuf> = WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .flatten()
        .filter(|e| e.depth() > 0 && e.file_type().is_dir())
        .map(|e| e.path().to_path_buf())
        .collect();
    // Deepest directories first so parent dirs become empty as children are removed.
    dirs.sort_by_key(|d| std::cmp::Reverse(d.components().count()));
    for dir in dirs {
        let _ = std::fs::remove_dir(&dir);
    }
}

fn unique_pre_migration_backup_path(data_dir: &Path, workspace: &str) -> PathBuf {
    let out_dir = backups_dir(data_dir);
    let now = chrono::Utc::now();
    let stamp = format!(
        "{}-{:09}",
        now.format("%Y%m%dT%H%M%SZ"),
        now.timestamp_subsec_nanos()
    );
    let base = out_dir.join(format!("pre-sync-migrate-{workspace}-{stamp}.tar.gz"));
    if !base.exists() {
        return base;
    }
    for seq in 1..10_000 {
        let cand = out_dir.join(format!(
            "pre-sync-migrate-{workspace}-{stamp}-{seq:04}.tar.gz"
        ));
        if !cand.exists() {
            return cand;
        }
    }
    base
}

fn resolve_workspace(cfg: &LocalConfig, cli_workspace: Option<&str>) -> Result<String> {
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
    if !cfg.workspaces.is_empty() && !cfg.workspaces.contains_key(&workspace) {
        let available: Vec<&str> = cfg.workspaces.keys().map(String::as_str).collect();
        bail!(
            "workspace `{workspace}` is not declared in config.toml (available: {})",
            available.join(", ")
        );
    }
    Ok(workspace)
}

fn clean_opt(v: Option<String>) -> Option<String> {
    v.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
}

fn utc_now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn format_bytes_human(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if b >= GB {
        format!("{:.1} GB", b / GB)
    } else if b >= MB {
        format!("{:.1} MB", b / MB)
    } else if b >= KB {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

fn backend_display_name(kind: &str) -> &'static str {
    match kind {
        "local" => "Local only",
        "local_folder" => "Synced folder",
        "onedrive" => "OneDrive",
        "gdrive" => "Google Drive",
        _ => "Unknown",
    }
}

// ---------------------------------------------------------------------------
// Crisp, calm human-readable renderers (ZERO raw JSON dumps, ZERO AI slop!)
// ---------------------------------------------------------------------------

fn format_excluded_kinds_human(excluded: &[ExcludedPeerSyncKind]) -> String {
    excluded
        .iter()
        .map(|e| format!("{} ({})", e.kind, e.reason))
        .collect::<Vec<_>>()
        .join(", ")
}

fn render_sync_status_human(
    workspace: &str,
    daemon_running: bool,
    health: &SyncHealthReport,
    lock: Option<&MaintenanceLockStatus>,
    journal: Option<&SyncMigrationJournal>,
) -> String {
    let mut out = String::new();
    out.push_str(&format!("Workspace:  {workspace}\n"));
    out.push_str(&format!("Status:     {}\n", health.state.human_label()));
    match health.target.as_deref() {
        Some(target) => out.push_str(&format!(
            "Backend:    {} ({target})\n",
            backend_display_name(&health.kind)
        )),
        None => out.push_str(&format!(
            "Backend:    {}\n",
            backend_display_name(&health.kind)
        )),
    }
    out.push_str(&format!(
        "Daemon:     {}\n",
        if daemon_running { "running" } else { "stopped" }
    ));
    if let Some(dev) = health.device_name.as_deref() {
        out.push_str(&format!("Device:     {dev}\n"));
    }
    if let Some(last) = health.last_sync_at.as_deref() {
        out.push_str(&format!("Last sync:  {last}\n"));
    }
    if health.kind != "local" {
        out.push_str(&format!("Synced:     {} item(s)\n", health.synced_count));
        out.push_str(&format!("Conflicts:  {}\n", health.conflict_count));
        out.push_str(&format!("Errors:     {}\n", health.error_count));
    }
    if let Some(ref kinds) = health.mirrored_kinds {
        let mode = health.kinds_mode.as_deref().unwrap_or("auto");
        out.push_str(&format!("Kinds:      {mode} ({} mirrored)\n", kinds.len()));
    }
    if let Some(ref excluded) = health.excluded_kinds
        && !excluded.is_empty()
    {
        out.push_str(&format!(
            "Excluded:   {}\n",
            format_excluded_kinds_human(excluded)
        ));
    }
    if let Some(auth) = health.auth_state.as_deref()
        && auth != "ok"
    {
        out.push_str(&format!("Auth:       {auth}\n"));
    }
    if let Some(m) = lock {
        out.push_str(&format!("Lock:       {} (pid={})\n", m.url, m.pid));
    }
    if let Some(j) = journal {
        out.push_str(&format!(
            "Migration:  unfinished ({}, {} -> {})\n",
            j.phase.as_str(),
            j.from_sync.kind,
            j.to_sync.kind
        ));
    }
    for c in &health.conflicts {
        match c.base_path.as_deref() {
            Some(base) => out.push_str(&format!("  conflict: {} (base: {base})\n", c.path)),
            None => out.push_str(&format!("  conflict: {}\n", c.path)),
        }
    }
    for e in &health.errors {
        out.push_str(&format!("  error:    {}: {}\n", e.path, e.message));
    }
    if let Some(next) = health.remediation.as_deref() {
        out.push_str(&format!("Next:       {next}\n"));
    }
    out
}

fn render_sync_now_human(workspace: &str, body: &Value) -> String {
    let completed = body["completed"].as_bool().unwrap_or(false);
    let timed_out = body["timed_out"].as_bool().unwrap_or(false);
    let duration_ms = body["duration_ms"].as_u64().unwrap_or(0);
    let mut out = String::new();
    if completed {
        out.push_str(&format!(
            "Synced workspace `{workspace}` in {duration_ms}ms.\n"
        ));
    } else if timed_out {
        out.push_str(&format!(
            "Sync triggered for `{workspace}` (still running after {duration_ms}ms).\n"
        ));
    } else {
        out.push_str(&format!("Sync triggered for `{workspace}`.\n"));
    }
    if let Some(sh) = body.get("sync_health") {
        if let Some(state) = sh["state"].as_str() {
            out.push_str(&format!("Status:     {state}\n"));
        }
        if let Some(count) = sh["synced_count"].as_u64() {
            out.push_str(&format!("Synced:     {count} item(s)\n"));
        }
        let conflicts = sh["conflict_count"].as_u64().unwrap_or(0);
        let errors = sh["error_count"].as_u64().unwrap_or(0);
        if conflicts > 0 || errors > 0 {
            out.push_str(&format!("Conflicts:  {conflicts}  Errors: {errors}\n"));
        }
    }
    out
}

fn render_sync_login_human(res: &LoginExecutionResult) -> String {
    let mut out = String::new();
    if res.dry_run {
        out.push_str(&format!(
            "Sync Login Preview ({}, {})\n",
            res.workspace,
            backend_display_name(&res.provider)
        ));
        out.push_str(&format!("Folder:     {}\n", res.folder));
        out.push_str(&format!("Token:      {}\n", res.token_path.display()));
        return out;
    }
    out.push_str(&format!(
        "Signed in to {} for workspace `{}`.\n",
        backend_display_name(&res.provider),
        res.workspace
    ));
    out.push_str(&format!("Folder:     {}\n", res.folder));
    if let Some(fid) = res.folder_id.as_deref() {
        out.push_str(&format!("Folder ID:  {fid}\n"));
    }
    out.push_str(&format!("Token:      {}\n", res.token_path.display()));
    if !res.config_updated {
        out.push_str(&format!(
            "Next:       escurel sync set --workspace {} --kind {} --folder {}\n",
            res.workspace, res.provider, res.folder
        ));
    }
    out
}

fn render_preflight_human(plan: &PreflightPlan) -> String {
    let mut out = String::new();
    out.push_str(&format!("Sync Migration Preview ({})\n", plan.workspace));
    let from_desc = match plan.from.target_display() {
        Some(t) => format!("{} ({t})", plan.from.kind),
        None => format!("{} (OS app data)", plan.from.kind),
    };
    let to_desc = match plan.to.target_display() {
        Some(t) => format!("{} ({t})", plan.to.kind),
        None => format!("{} (OS app data)", plan.to.kind),
    };
    out.push_str(&format!("From:       {from_desc}\n"));
    out.push_str(&format!("To:         {to_desc}\n"));
    out.push_str(&format!(
        "Files:      {} ({} canonical, {} data, {} user; {})\n",
        plan.files_total,
        plan.canonical_files,
        plan.data_files,
        plan.user_files,
        format_bytes_human(plan.bytes_total)
    ));
    out.push_str(&format!(
        "Collisions: {} (policy: {})\n",
        plan.collisions.len(),
        plan.conflict_policy.cli_label()
    ));
    if let Some(ref kinds_res) = plan.peer_sync_kinds {
        out.push_str(&format!(
            "Kinds:      {} ({} mirrored: {})\n",
            kinds_res.mode,
            kinds_res.mirrored_kinds.len(),
            kinds_res.mirrored_kinds.join(", ")
        ));
        if !kinds_res.excluded_kinds.is_empty() {
            out.push_str(&format!(
                "Excluded:   {}\n",
                format_excluded_kinds_human(&kinds_res.excluded_kinds)
            ));
        }
    }
    out.push_str(&format!("Safety:     {}\n", plan.safety_note));
    for w in &plan.warnings {
        out.push_str(&format!("Warning:    {w}\n"));
    }
    out
}

fn render_migration_done_human(
    done: &LockedMigrationOutcome,
    restarted_server: bool,
    restarted_runner: bool,
    health: &SyncHealthReport,
) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "Migrated workspace `{}`: {} -> {}\n",
        done.workspace, done.from_sync.kind, done.to_sync.kind
    ));
    if let Some(t) = done.to_sync.target_display() {
        out.push_str(&format!("Target:     {t}\n"));
    }
    out.push_str(&format!(
        "Copied:     {} file(s) ({})\n",
        done.files_copied,
        format_bytes_human(done.bytes_copied)
    ));
    if let Some(b) = done.backup_archive.as_deref() {
        out.push_str(&format!("Backup:     {b}\n"));
    }
    if !done.conflicts_created.is_empty() {
        out.push_str(&format!(
            "Conflicts:  {} conflict copy(ies) created\n",
            done.conflicts_created.len()
        ));
    }
    if !done.source_files_preserved.is_empty() {
        out.push_str(&format!(
            "Preserved:  {} differing source file(s) kept in source (conflict policy: prefer-remote)\n",
            done.source_files_preserved.len()
        ));
        for p in done.source_files_preserved.iter().take(10) {
            out.push_str(&format!("  kept:     {p}\n"));
        }
        if done.source_files_preserved.len() > 10 {
            out.push_str(&format!(
                "  ... and {} more\n",
                done.source_files_preserved.len() - 10
            ));
        }
    }
    if let Some(ref excluded) = health.excluded_kinds
        && !excluded.is_empty()
    {
        out.push_str(&format!(
            "Excluded:   {}\n",
            format_excluded_kinds_human(excluded)
        ));
    }
    if restarted_server || restarted_runner {
        let mut svcs = Vec::new();
        if restarted_server {
            svcs.push("server");
        }
        if restarted_runner {
            svcs.push("runner");
        }
        out.push_str(&format!("Restarted:  {}\n", svcs.join(", ")));
    }
    out.push_str(&format!("Status:     {}\n", health.state.human_label()));
    out
}

#[allow(clippy::too_many_arguments)]
fn render_recover_human(
    mode: &str,
    workspace: &str,
    from_phase: &str,
    backup_archive: Option<&str>,
    source_files_preserved: &[String],
    restarted_server: bool,
    restarted_runner: bool,
    health: &SyncHealthReport,
) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "Recovered workspace `{workspace}` via {mode} (from phase: {from_phase}).\n"
    ));
    if let Some(b) = backup_archive {
        out.push_str(&format!("Backup:     {b}\n"));
    }
    if !source_files_preserved.is_empty() {
        out.push_str(&format!(
            "Preserved:  {} differing source file(s) kept in source (conflict policy: prefer-remote)\n",
            source_files_preserved.len()
        ));
        for p in source_files_preserved.iter().take(10) {
            out.push_str(&format!("  kept:     {p}\n"));
        }
        if source_files_preserved.len() > 10 {
            out.push_str(&format!(
                "  ... and {} more\n",
                source_files_preserved.len() - 10
            ));
        }
    }
    if restarted_server || restarted_runner {
        let mut svcs = Vec::new();
        if restarted_server {
            svcs.push("server");
        }
        if restarted_runner {
            svcs.push("runner");
        }
        out.push_str(&format!("Restarted:  {}\n", svcs.join(", ")));
    }
    out.push_str(&format!("Status:     {}\n", health.state.human_label()));
    out
}

// ---------------------------------------------------------------------------
// Unit tests (fault injection, conflict grammar, journal, OAuth, unslop)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn toml_path(p: &Path) -> String {
        toml::Value::String(p.display().to_string()).to_string()
    }

    #[test]
    fn conflict_path_matches_mirror_grammar() {
        let dev = sanitize_device_segment("Alice's MacBook Pro");
        assert_eq!(dev, "alice-s-macbook-pro");
        assert_eq!(
            make_conflict_path("markdown/instances/note/doc.md", &dev, 1700000000, 0),
            "markdown/instances/note/doc.conflict-alice-s-macbook-pro-1700000000.md"
        );
        assert_eq!(
            make_conflict_path("markdown/instances/note/doc.md", &dev, 1700000000, 2),
            "markdown/instances/note/doc.conflict-alice-s-macbook-pro-1700000000-2.md"
        );
        assert_eq!(
            make_conflict_path("notes.txt", &dev, 1700000000, 0),
            "notes.conflict-alice-s-macbook-pro-1700000000.txt"
        );
    }

    #[test]
    fn migration_journal_persists_0600_roundtrips_and_clears() {
        let dir = tempfile::TempDir::new().unwrap();
        let now = utc_now_rfc3339();
        let journal = SyncMigrationJournal {
            version: 1,
            workspace: "personal".to_owned(),
            phase: MigrationPhase::CopyingFiles,
            source_policy: SourcePolicy::Keep,
            conflict_policy: ConflictPolicy::KeepBoth,
            from_sync: SyncTargetSnapshot::local(),
            to_sync: SyncTargetSnapshot {
                kind: "local_folder".to_owned(),
                path: Some("/tmp/dst".to_owned()),
                ..SyncTargetSnapshot::local()
            },
            backup_archive: Some("/tmp/bkp.tar.gz".to_owned()),
            files_total: 5,
            files_copied: 2,
            bytes_total: 1000,
            bytes_copied: 400,
            conflicts_created: Vec::new(),
            source_files_preserved: Vec::new(),
            was_server_running: true,
            was_runner_running: false,
            started_at: now.clone(),
            updated_at: now,
            last_error: Some("disk full".to_owned()),
        };

        let path = write_migration_journal(dir.path(), &journal).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }
        let loaded = read_migration_journal(dir.path(), "personal")
            .unwrap()
            .expect("journal present");
        assert_eq!(loaded, journal);
        assert!(loaded.phase.is_unfinished());

        clear_migration_journal(dir.path(), "personal").unwrap();
        assert_eq!(
            read_migration_journal(dir.path(), "personal").unwrap(),
            None
        );
    }

    #[tokio::test]
    async fn injected_failure_mid_migration_rolls_back_config_keeps_backup_and_journal_and_recovers()
     {
        let dir = tempfile::TempDir::new().unwrap();
        let data_dir = dir.path().join("data");
        let cfg_path = dir.path().join("config.toml");
        let target_dir = dir.path().join("TargetFolder");
        std::fs::create_dir_all(&data_dir).unwrap();

        let original_toml = format!(
            "[server]\nmode = \"local\"\ndata_dir = {}\ndefault_workspace = \"personal\"\n\n[workspaces.personal]\npack = \"personal-kb\"\n",
            toml_path(&data_dir)
        );
        std::fs::write(&cfg_path, &original_toml).unwrap();

        let tenant_md =
            data_dir.join("workspaces/personal/tenants/personal/markdown/instances/note");
        std::fs::create_dir_all(&tenant_md).unwrap();
        let body = "---\nkind: note\nid: injected\n---\n# Injected\n";
        std::fs::write(tenant_md.join("injected.md"), body).unwrap();

        let set_args = SyncSetArgs {
            kind: SyncKindArg::LocalFolder,
            path: Some(target_dir.clone()),
            folder: None,
            folder_id: None,
            client_id: None,
            device_name: Some("UnitHost".to_owned()),
            sync_secs: None,
            device_code_url: None,
            token_url: None,
            api_base: None,
            source_policy: SourcePolicy::Keep,
            conflict_policy: ConflictPolicy::KeepBoth,
            skip_final_pull: false,
            dry_run: false,
            emit_progress_json: false,
        };

        // 1. Inject failure AFTER `config_committed` -> config.toml MUST be rolled back,
        //    journal retained with `last_error`, backup kept, and maintenance lock released!
        let err = cmd_sync_set(
            set_args.clone(),
            Some("personal"),
            Some(&cfg_path),
            true,
            MigrationHooks {
                fail_after_phase: Some(MigrationPhase::ConfigCommitted),
            },
        )
        .await
        .unwrap_err();
        let msg = error_text(&err);
        assert!(
            msg.contains("escurel sync recover --workspace personal --rollback"),
            "expected recovery hint in error: {msg}"
        );
        assert_eq!(
            std::fs::read_to_string(&cfg_path).unwrap(),
            original_toml,
            "config.toml must be restored to exact prior content on error"
        );
        assert_eq!(
            inspect_lock(&data_dir).unwrap(),
            LockState::NotRunning,
            "maintenance lock must be released cleanly on error"
        );
        let j = read_migration_journal(&data_dir, "personal")
            .unwrap()
            .expect("journal must remain after failed migration");
        assert!(j.phase.is_unfinished());
        assert!(
            j.last_error
                .as_deref()
                .unwrap()
                .contains("injected failure")
        );
        let bkp = PathBuf::from(j.backup_archive.expect("backup archive preserved"));
        assert!(
            bkp.is_file(),
            "pre-migration backup archive must be preserved"
        );

        // 2. Recover via `--resume` completes cleanly, commits config, and clears journal.
        cmd_sync_recover(
            SyncRecoverArgs {
                rollback: false,
                resume: true,
                emit_progress_json: false,
            },
            Some("personal"),
            Some(&cfg_path),
            true,
        )
        .await
        .unwrap();
        assert_eq!(read_migration_journal(&data_dir, "personal").unwrap(), None);
        let cfg_after = load_config(&cfg_path).unwrap();
        assert_eq!(
            cfg_after.workspaces["personal"]
                .sync
                .as_ref()
                .and_then(|s| s.kind.as_deref()),
            Some("local_folder")
        );
        assert_eq!(
            std::fs::read_to_string(target_dir.join("markdown/instances/note/injected.md"))
                .unwrap(),
            body
        );
    }

    #[test]
    fn human_renderers_are_crisp_and_never_dump_raw_json() {
        let health = SyncHealthReport {
            kind: "onedrive".to_owned(),
            state: SyncHealthState::Healthy,
            target: Some("Escurel/personal".to_owned()),
            folder_id: None,
            device_name: Some("MacBook".to_owned()),
            sync_secs: Some(30),
            syncing: false,
            last_sync_at: Some("2026-12-26T06:00:00Z".to_owned()),
            stale: false,
            auth_state: Some("ok".to_owned()),
            synced_count: 14,
            conflict_count: 0,
            error_count: 0,
            conflicts: Vec::new(),
            errors: Vec::new(),
            notices: Vec::new(),
            remediation: None,
            kinds_mode: Some("auto".to_owned()),
            mirrored_kinds: Some(vec!["note".to_owned(), "supplier".to_owned()]),
            excluded_kinds: Some(Vec::new()),
        };
        let rendered = render_sync_status_human("personal", true, &health, None, None);
        assert!(!rendered.trim_start().starts_with('{'));
        assert!(rendered.contains("Workspace:  personal"));
        assert!(rendered.contains("OneDrive (Escurel/personal)"));
        assert!(rendered.contains("Synced:     14 item(s)"));
        assert!(!rendered.contains("access_token"));
    }

    #[test]
    fn classify_login_error_code_distinguishes_client_secret_from_client_id() {
        let secret_err = anyhow::anyhow!(
            "Google Drive OAuth requires a Client Secret (pass --client-secret-file or ESCUREL_GDRIVE_CLIENT_SECRET)"
        );
        assert_eq!(
            classify_login_error_code(&secret_err),
            "missing_client_secret"
        );
        let id_err = anyhow::anyhow!(
            "sync login requires --client-id <CLIENT_ID>, or ESCUREL_GDRIVE_CLIENT_ID"
        );
        assert_eq!(classify_login_error_code(&id_err), "missing_client_id");
    }

    #[test]
    fn copy_regular_file_verified_returns_move_eligibility_per_conflict_policy() {
        let dir = tempfile::TempDir::new().unwrap();
        let src_dir = dir.path().join("src");
        let dst_dir = dir.path().join("dst");
        std::fs::create_dir_all(&src_dir).unwrap();
        std::fs::create_dir_all(&dst_dir).unwrap();

        let src_file = src_dir.join("notes.txt");
        let dst_file = dst_dir.join("notes.txt");
        std::fs::write(&src_file, b"source-bytes").unwrap();
        std::fs::write(&dst_file, b"remote-bytes").unwrap();

        // PreferRemote with differing bytes -> PreservedInSource (MUST NOT delete source!)
        let mut conflicts = Vec::new();
        let res_remote = copy_regular_file_verified(
            &src_file,
            &dst_dir,
            "notes.txt",
            "",
            ConflictPolicy::PreferRemote,
            "host",
            1700000000,
            &mut conflicts,
        )
        .unwrap();
        assert_eq!(
            res_remote.move_eligibility,
            MoveEligibility::PreservedInSource
        );
        assert_eq!(std::fs::read(&dst_file).unwrap(), b"remote-bytes");

        // KeepBoth with differing bytes -> VerifiedInDestination (conflict copy written & verified)
        let res_both = copy_regular_file_verified(
            &src_file,
            &dst_dir,
            "notes.txt",
            "",
            ConflictPolicy::KeepBoth,
            "host",
            1700000000,
            &mut conflicts,
        )
        .unwrap();
        assert_eq!(
            res_both.move_eligibility,
            MoveEligibility::VerifiedInDestination
        );
        assert_eq!(conflicts.len(), 1);

        // PreferLocal with differing bytes -> VerifiedInDestination (overwritten & verified)
        let res_local = copy_regular_file_verified(
            &src_file,
            &dst_dir,
            "notes.txt",
            "",
            ConflictPolicy::PreferLocal,
            "host",
            1700000000,
            &mut conflicts,
        )
        .unwrap();
        assert_eq!(
            res_local.move_eligibility,
            MoveEligibility::VerifiedInDestination
        );
        assert_eq!(std::fs::read(&dst_file).unwrap(), b"source-bytes");

        // Identical bytes under PreferRemote -> VerifiedInDestination (safe to remove source!)
        let res_same = copy_regular_file_verified(
            &src_file,
            &dst_dir,
            "notes.txt",
            "",
            ConflictPolicy::PreferRemote,
            "host",
            1700000000,
            &mut conflicts,
        )
        .unwrap();
        assert_eq!(
            res_same.move_eligibility,
            MoveEligibility::VerifiedInDestination
        );
    }

    #[test]
    fn human_migration_done_reports_preserved_files_and_excluded_kinds() {
        let done = LockedMigrationOutcome {
            workspace: "personal".to_owned(),
            from_sync: SyncTargetSnapshot {
                kind: "local_folder".to_owned(),
                path: Some("/src".to_owned()),
                ..SyncTargetSnapshot::local()
            },
            to_sync: SyncTargetSnapshot {
                kind: "local_folder".to_owned(),
                path: Some("/dst".to_owned()),
                ..SyncTargetSnapshot::local()
            },
            backup_archive: Some("/bkp.tar.gz".to_owned()),
            files_total: 4,
            files_copied: 4,
            bytes_total: 100,
            bytes_copied: 100,
            conflicts_created: Vec::new(),
            source_files_preserved: vec!["data/metrics.csv".to_owned(), "notes.txt".to_owned()],
            was_server_running: false,
            was_runner_running: false,
        };
        let health = SyncHealthReport {
            kind: "local_folder".to_owned(),
            state: SyncHealthState::Healthy,
            target: Some("/dst".to_owned()),
            folder_id: None,
            device_name: None,
            sync_secs: None,
            syncing: false,
            last_sync_at: None,
            stale: false,
            auth_state: None,
            synced_count: 4,
            conflict_count: 0,
            error_count: 0,
            conflicts: Vec::new(),
            errors: Vec::new(),
            notices: Vec::new(),
            remediation: None,
            kinds_mode: None,
            mirrored_kinds: None,
            excluded_kinds: None,
        };
        let txt = render_migration_done_human(&done, false, false, &health);
        assert!(txt.contains("Preserved:  2 differing source file(s) kept in source"));
        assert!(txt.contains("data/metrics.csv"));
        assert!(txt.contains("notes.txt"));
    }
}
