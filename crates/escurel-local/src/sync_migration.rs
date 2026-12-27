//! Shared sync health wire types, crash-recoverable migration journal, OAuth
//! token inspection, and sync migration preflight planner.

use std::fmt;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use thiserror::Error;

use crate::config::{
    SyncSection, ValidatedWorkspaceSync, WorkspaceSyncKind, validate_sync_section_with_env,
};
use crate::fs::{create_dir_0700, write_secret_0600};
use crate::lock::inspect_maintenance;
use crate::paths::{
    EnvLookup, ProcessEnv, SYNC_MIGRATION_JOURNAL_FILE, WorkspaceLayout, expand_tilde,
    paths_overlap, validate_workspace_name,
};

/// Schema version written into `<ws_dir>/sync-migration.journal.json`.
pub const SYNC_MIGRATION_JOURNAL_VERSION: u32 = 1;

fn default_journal_version() -> u32 {
    SYNC_MIGRATION_JOURNAL_VERSION
}

/// Canonical per-workspace sync health state shared across server, CLI, and Desktop.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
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
    /// Canonical snake_case string representation used on the wire.
    #[must_use]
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
}

impl fmt::Display for SyncHealthState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Unified sync conflict entry surfaced in [`WorkspaceSyncHealth`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SyncConflictItem {
    pub path: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_path: Option<String>,
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub page_id: Option<String>,
    pub detected_at: String,
}

/// Unified sync error entry surfaced in [`WorkspaceSyncHealth`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SyncErrorItem {
    pub path: String,
    pub message: String,
    pub at: String,
}

/// Canonical per-workspace sync health wire struct (mounted under `sync_health`
/// in `/w/{workspace}/readyz`, `/readyz`, `POST /w/{workspace}/sync/trigger`,
/// CLI `escurel sync status --json`, and Desktop snapshots).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct WorkspaceSyncHealth {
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
    pub conflicts: Vec<SyncConflictItem>,
    #[serde(default)]
    pub errors: Vec<SyncErrorItem>,
    #[serde(default)]
    pub notices: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub remediation: Option<String>,
}

/// Lifecycle phase recorded inside `<ws_dir>/sync-migration.journal.json`.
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
    /// Canonical snake_case phase name.
    #[must_use]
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
}

impl fmt::Display for MigrationPhase {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Policy for handling source files after a verified migration.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SourcePolicy {
    #[default]
    Keep,
    Move,
}

/// Policy for handling destination file collisions during migration (default `KeepBoth`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ConflictPolicy {
    #[default]
    #[serde(alias = "keep-both")]
    KeepBoth,
    #[serde(alias = "prefer-local")]
    PreferLocal,
    #[serde(alias = "prefer-remote")]
    PreferRemote,
}

/// Secret-free summary of a workspace's sync endpoint recorded in migration journals and plans.
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub struct SyncEndpointSpec {
    pub kind: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub folder_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device_name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sync_secs: Option<u64>,
}

impl SyncEndpointSpec {
    /// Construct a `local` (non-synced) endpoint spec.
    #[must_use]
    pub fn local() -> Self {
        Self {
            kind: "local".to_owned(),
            ..Default::default()
        }
    }

    /// Construct an endpoint spec from a validated workspace sync block.
    #[must_use]
    pub fn from_validated(validated: &ValidatedWorkspaceSync) -> Self {
        match validated.kind {
            WorkspaceSyncKind::LocalFolder => Self {
                kind: validated.kind.canonical().to_owned(),
                path: validated.path.clone(),
                ..Default::default()
            },
            WorkspaceSyncKind::OneDrive | WorkspaceSyncKind::GoogleDrive => Self {
                kind: validated.kind.canonical().to_owned(),
                path: None,
                folder: Some(validated.folder.clone()),
                folder_id: validated.folder_id.clone(),
                client_id: validated.client_id.clone(),
                device_name: Some(validated.device_name.clone()),
                sync_secs: Some(validated.sync_secs),
            },
        }
    }

    /// Best-effort endpoint spec from a raw `SyncSection` (used when validation fails).
    #[must_use]
    pub fn from_raw(sync: &SyncSection) -> Self {
        Self {
            kind: sync
                .kind
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .unwrap_or("unknown")
                .to_owned(),
            path: sync.path.clone(),
            folder: sync.folder.clone(),
            folder_id: sync.folder_id.clone(),
            client_id: sync.client_id.clone(),
            device_name: sync.device_name.clone(),
            sync_secs: sync.sync_secs,
        }
    }
}

/// Crash-recoverable migration journal stored atomically (`0600`) at
/// `<data_dir>/workspaces/<ws>/sync-migration.journal.json`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SyncMigrationJournal {
    #[serde(default = "default_journal_version")]
    pub version: u32,
    pub workspace: String,
    pub phase: MigrationPhase,
    #[serde(default)]
    pub source_policy: SourcePolicy,
    #[serde(default)]
    pub conflict_policy: ConflictPolicy,
    pub from_sync: SyncEndpointSpec,
    pub to_sync: SyncEndpointSpec,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub backup_archive: Option<String>,
    #[serde(default)]
    pub files_total: u64,
    #[serde(default)]
    pub files_copied: u64,
    #[serde(default)]
    pub bytes_total: u64,
    #[serde(default)]
    pub bytes_copied: u64,
    #[serde(default)]
    pub conflicts_created: Vec<String>,
    #[serde(default)]
    pub was_server_running: bool,
    #[serde(default)]
    pub was_runner_running: bool,
    pub started_at: String,
    pub updated_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_error: Option<String>,
}

impl SyncMigrationJournal {
    /// Return `true` if this journal represents an incomplete migration that must
    /// block server boot until recovered via `escurel sync recover`.
    #[must_use]
    pub const fn is_unfinished(&self) -> bool {
        !matches!(
            self.phase,
            MigrationPhase::Completed | MigrationPhase::RolledBack
        )
    }

    /// Update `updated_at` to the current UTC timestamp.
    pub fn touch(&mut self) {
        self.updated_at = crate::lock::utc_rfc3339_now();
    }
}

/// Errors returned by migration journal persistence helpers.
#[derive(Debug, Error)]
pub enum SyncMigrationError {
    #[error("failed to access sync migration journal {path}: {source}")]
    Io {
        path: PathBuf,
        #[source]
        source: std::io::Error,
    },
    #[error("invalid sync migration journal JSON at {path}: {source}")]
    Parse {
        path: PathBuf,
        #[source]
        source: serde_json::Error,
    },
}

/// Atomically persist [`SyncMigrationJournal`] (`0600`) at `<ws_dir>/sync-migration.journal.json`.
pub fn write_migration_journal(
    ws_dir: &Path,
    journal: &SyncMigrationJournal,
) -> Result<PathBuf, SyncMigrationError> {
    create_dir_0700(ws_dir).map_err(|source| SyncMigrationError::Io {
        path: ws_dir.to_path_buf(),
        source,
    })?;
    let path = ws_dir.join(SYNC_MIGRATION_JOURNAL_FILE);
    let mut body =
        serde_json::to_string_pretty(journal).map_err(|source| SyncMigrationError::Parse {
            path: path.clone(),
            source,
        })?;
    body.push('\n');
    write_secret_0600(&path, &body).map_err(|source| SyncMigrationError::Io {
        path: path.clone(),
        source,
    })?;
    Ok(path)
}

/// Read `<ws_dir>/sync-migration.journal.json`, returning `Ok(None)` when absent.
pub fn read_migration_journal(
    ws_dir: &Path,
) -> Result<Option<SyncMigrationJournal>, SyncMigrationError> {
    let path = ws_dir.join(SYNC_MIGRATION_JOURNAL_FILE);
    let raw = match std::fs::read_to_string(&path) {
        Ok(raw) => raw,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(source) => return Err(SyncMigrationError::Io { path, source }),
    };
    let parsed: SyncMigrationJournal =
        serde_json::from_str(&raw).map_err(|source| SyncMigrationError::Parse { path, source })?;
    Ok(Some(parsed))
}

/// Remove `<ws_dir>/sync-migration.journal.json` if present.
/// Returns `Ok(true)` if a journal file was removed, `Ok(false)` if already absent.
pub fn clear_migration_journal(ws_dir: &Path) -> Result<bool, SyncMigrationError> {
    let path = ws_dir.join(SYNC_MIGRATION_JOURNAL_FILE);
    match std::fs::remove_file(&path) {
        Ok(()) => Ok(true),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(source) => Err(SyncMigrationError::Io { path, source }),
    }
}

/// Result of inspecting a device-local OAuth token file (`<data_dir>/oauth/<ws>-<provider>.json`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OAuthTokenState {
    Ok {
        has_refresh_token: bool,
        expires_at_unix: u64,
    },
    Missing,
    Expired {
        expires_at_unix: u64,
    },
    Invalid(String),
}

impl OAuthTokenState {
    /// Canonical wire string matching `WorkspaceSyncHealth::auth_state`.
    #[must_use]
    pub const fn wire_state(&self) -> &'static str {
        match self {
            Self::Ok { .. } => "ok",
            Self::Missing => "missing",
            Self::Expired { .. } => "expired",
            Self::Invalid(_) => "revoked",
        }
    }

    #[must_use]
    pub const fn is_ok(&self) -> bool {
        matches!(self, Self::Ok { .. })
    }
}

#[derive(Deserialize)]
struct PersistedOAuthTokenView {
    #[serde(default)]
    access_token: String,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_at_unix: u64,
}

/// Inspect a persisted OAuth token file using the current wall clock.
#[must_use]
pub fn inspect_oauth_token_file(path: &Path) -> OAuthTokenState {
    let now_unix = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs();
    inspect_oauth_token_file_at(path, now_unix)
}

/// Inspect a persisted OAuth token file at a deterministic Unix timestamp (seconds).
#[must_use]
pub fn inspect_oauth_token_file_at(path: &Path, now_unix: u64) -> OAuthTokenState {
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return OAuthTokenState::Missing,
        Err(err) => return OAuthTokenState::Invalid(format!("read oauth token file: {err}")),
    };
    let parsed: PersistedOAuthTokenView = match serde_json::from_str(&raw) {
        Ok(p) => p,
        Err(err) => return OAuthTokenState::Invalid(format!("invalid oauth token JSON: {err}")),
    };
    if parsed.access_token.trim().is_empty() {
        return OAuthTokenState::Invalid("oauth token file has empty access_token".to_owned());
    }
    let has_refresh_token = parsed
        .refresh_token
        .as_deref()
        .map(str::trim)
        .is_some_and(|s| !s.is_empty());
    if parsed.expires_at_unix <= now_unix && !has_refresh_token {
        return OAuthTokenState::Expired {
            expires_at_unix: parsed.expires_at_unix,
        };
    }
    OAuthTokenState::Ok {
        has_refresh_token,
        expires_at_unix: parsed.expires_at_unix,
    }
}

/// Preflight analysis produced by [`preflight_sync_plan`].
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct SyncPreflightPlan {
    pub ok: bool,
    pub workspace: String,
    pub from_sync: SyncEndpointSpec,
    pub to_sync: SyncEndpointSpec,
    pub source_policy: SourcePolicy,
    pub conflict_policy: ConflictPolicy,
    pub files_total: u64,
    pub bytes_total: u64,
    pub collision_count: usize,
    pub collisions: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auth_state: Option<String>,
    pub no_op: bool,
    pub warnings: Vec<String>,
    pub blocking_errors: Vec<String>,
}

/// Validate a proposed per-workspace sync migration and collect file/byte counts,
/// OAuth readiness, overlap checks, and destination collision detection.
#[must_use]
pub fn preflight_sync_plan(
    data_dir: &Path,
    workspace: &str,
    from_sync: Option<&SyncSection>,
    to_sync: Option<&SyncSection>,
    source_policy: SourcePolicy,
    conflict_policy: ConflictPolicy,
) -> SyncPreflightPlan {
    preflight_sync_plan_with_env(
        data_dir,
        workspace,
        from_sync,
        to_sync,
        source_policy,
        conflict_policy,
        &ProcessEnv,
    )
}

fn is_ignored_migration_name(name: &str) -> bool {
    matches!(
        name,
        ".DS_Store" | "Thumbs.db" | "desktop.ini" | ".git" | ".stfolder" | ".stversions"
    ) || name.starts_with("~$")
        || name.starts_with(".#")
        || name.ends_with(".tmp")
        || name.ends_with(".part")
        || name.ends_with(".crdownload")
        || name.ends_with(".swp")
        || name.ends_with(".swo")
}

fn collect_regular_files_recursive(
    cur: &Path,
    prefix: &str,
    out: &mut Vec<(String, u64, PathBuf)>,
) -> Result<(), String> {
    let entries =
        std::fs::read_dir(cur).map_err(|e| format!("read directory {}: {e}", cur.display()))?;
    for entry in entries {
        let entry = entry.map_err(|e| format!("read directory entry in {}: {e}", cur.display()))?;
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_ignored_migration_name(&name) {
            continue;
        }
        let path = entry.path();
        let meta = match std::fs::symlink_metadata(&path) {
            Ok(m) => m,
            Err(_) => continue,
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let rel = if prefix.is_empty() {
            name
        } else {
            format!("{prefix}/{name}")
        };
        if meta.is_dir() {
            collect_regular_files_recursive(&path, &rel, out)?;
        } else if meta.is_file() {
            out.push((rel, meta.len(), path));
        }
    }
    Ok(())
}

fn files_have_different_bytes(a: &Path, a_len: u64, b: &Path) -> bool {
    let Ok(b_meta) = std::fs::symlink_metadata(b) else {
        return false;
    };
    if !b_meta.is_file() {
        return true;
    }
    if b_meta.len() != a_len {
        return true;
    }
    match (std::fs::read(a), std::fs::read(b)) {
        (Ok(ba), Ok(bb)) => ba != bb,
        _ => true,
    }
}

/// Deterministic [`preflight_sync_plan`] parameterized by [`EnvLookup`].
#[must_use]
pub fn preflight_sync_plan_with_env(
    data_dir: &Path,
    workspace: &str,
    from_sync: Option<&SyncSection>,
    to_sync: Option<&SyncSection>,
    source_policy: SourcePolicy,
    conflict_policy: ConflictPolicy,
    env: &dyn EnvLookup,
) -> SyncPreflightPlan {
    let mut warnings = Vec::new();
    let mut blocking_errors = Vec::new();
    let mut auth_state = None;

    if let Err(err) = validate_workspace_name(workspace) {
        blocking_errors.push(err);
    }

    let layout = WorkspaceLayout::new(data_dir, workspace);
    let ws_dir = layout.ws_dir();

    // Refuse if an unfinished migration journal already exists for this workspace.
    match read_migration_journal(&ws_dir) {
        Ok(Some(journal)) if journal.is_unfinished() => {
            blocking_errors.push(format!(
                "workspace `{workspace}` has an unfinished sync migration (phase `{}`); run `escurel sync recover --workspace {workspace} --rollback` or `--resume`",
                journal.phase
            ));
        }
        Ok(_) => {}
        Err(err) => {
            blocking_errors.push(format!(
                "workspace `{workspace}` has an unreadable sync migration journal ({err}); run `escurel sync recover --workspace {workspace} --rollback`"
            ));
        }
    }

    // Refuse if a maintenance lock is already active on this data_dir.
    match inspect_maintenance(data_dir) {
        Ok(Some(maint)) => {
            blocking_errors.push(format!(
                "another maintenance operation holds {} (pid={}, workspaces={:?}); wait for it to finish",
                maint.url, maint.pid, maint.workspaces
            ));
        }
        Ok(None) => {}
        Err(err) => {
            blocking_errors.push(format!("failed to inspect server.lock: {err}"));
        }
    }

    let from_validated = from_sync
        .and_then(|s| validate_sync_section_with_env(workspace, s, data_dir, false, env).ok());
    let from_spec = match (&from_validated, from_sync) {
        (Some(v), _) => SyncEndpointSpec::from_validated(v),
        (None, Some(raw)) => SyncEndpointSpec::from_raw(raw),
        (None, None) => SyncEndpointSpec::local(),
    };

    let (to_validated, to_spec) = match to_sync {
        None => (None, SyncEndpointSpec::local()),
        Some(raw) => match validate_sync_section_with_env(workspace, raw, data_dir, true, env) {
            Ok(v) => {
                let spec = SyncEndpointSpec::from_validated(&v);
                (Some(v), spec)
            }
            Err(err) => {
                blocking_errors.push(err);
                (None, SyncEndpointSpec::from_raw(raw))
            }
        },
    };

    // Determine no-op equivalence.
    let no_op = match (&from_validated, &to_validated) {
        (None, None) => from_sync.is_none() && to_sync.is_none(),
        (Some(f), Some(t)) if f.kind == t.kind => match f.kind {
            WorkspaceSyncKind::LocalFolder => match (f.path.as_deref(), t.path.as_deref()) {
                (Some(fp), Some(tp)) => {
                    let fe = expand_tilde(fp, env);
                    let te = expand_tilde(tp, env);
                    fe == te
                }
                _ => false,
            },
            WorkspaceSyncKind::OneDrive | WorkspaceSyncKind::GoogleDrive => {
                f.folder == t.folder
                    && f.folder_id == t.folder_id
                    && f.client_id == t.client_id
                    && f.device_name == t.device_name
                    && f.sync_secs == t.sync_secs
            }
        },
        _ => false,
    };
    if no_op {
        warnings.push("source and target sync configurations are identical".to_owned());
    }

    // `SourcePolicy::Move` is strictly allowed only for `local_folder -> local_folder`.
    if source_policy == SourcePolicy::Move {
        let both_local_folder = from_spec.kind == "local_folder" && to_spec.kind == "local_folder";
        if !both_local_folder {
            blocking_errors.push(
                "source_policy `move` is only supported when migrating between two local_folder paths"
                    .to_owned(),
            );
        }
    }

    // Check OAuth token readiness for cloud targets.
    if let Some(ref tv) = to_validated
        && let Some(provider) = tv.kind.provider_name()
    {
        let tok_path = layout.oauth_provider_token_path(provider);
        let tok_state = inspect_oauth_token_file(&tok_path);
        auth_state = Some(tok_state.wire_state().to_owned());
        if !tok_state.is_ok() {
            blocking_errors.push(format!(
                "auth_required: {provider} OAuth token at {} is {} — run `escurel sync login {provider} --workspace {workspace}` first",
                tok_path.display(),
                tok_state.wire_state()
            ));
        }
    }

    // Determine source root and count files & bytes.
    let src_root = if let Some(ref fv) = from_validated
        && fv.kind == WorkspaceSyncKind::LocalFolder
        && let Some(ref p) = fv.path
    {
        let expanded = expand_tilde(p, env);
        if !expanded.is_dir() {
            blocking_errors.push(format!(
                "source synced folder does not exist or is not a directory: {}",
                expanded.display()
            ));
        }
        expanded
    } else {
        layout.tenant_root()
    };

    let mut source_files = Vec::new();
    if src_root.is_dir()
        && let Err(err) = collect_regular_files_recursive(&src_root, "", &mut source_files)
    {
        blocking_errors.push(err);
    }

    let files_total = source_files.len() as u64;
    let bytes_total: u64 = source_files.iter().map(|(_, size, _)| *size).sum();

    // Detect destination collisions for local / local_folder targets.
    let dst_root: Option<PathBuf> = match (&to_validated, to_sync) {
        (None, None) => Some(layout.tenant_root()),
        (Some(tv), _) if tv.kind == WorkspaceSyncKind::LocalFolder => {
            tv.path.as_deref().map(|p| expand_tilde(p, env))
        }
        _ => None,
    };

    let mut collisions = Vec::new();
    if let Some(ref dst) = dst_root {
        if let Some(ref fv) = from_validated
            && fv.kind == WorkspaceSyncKind::LocalFolder
            && !no_op
            && paths_overlap(&src_root, dst)
        {
            blocking_errors.push(format!(
                "source synced folder {} must not overlap target synced folder {}",
                src_root.display(),
                dst.display()
            ));
        } else if !no_op && dst.is_dir() && !paths_overlap(&src_root, dst) {
            for (rel, size, src_abs) in &source_files {
                let dst_file = dst.join(rel);
                if dst_file.exists() && files_have_different_bytes(src_abs, *size, &dst_file) {
                    collisions.push(rel.clone());
                }
            }
            collisions.sort();
        }
    }
    let collision_count = collisions.len();
    if collision_count > 0 {
        warnings.push(format!(
            "{collision_count} destination file(s) differ from source and will be handled with conflict_policy `{:?}`",
            conflict_policy
        ));
    }

    SyncPreflightPlan {
        ok: blocking_errors.is_empty(),
        workspace: workspace.to_owned(),
        from_sync: from_spec,
        to_sync: to_spec,
        source_policy,
        conflict_policy,
        files_total,
        bytes_total,
        collision_count,
        collisions,
        auth_state,
        no_op,
        warnings,
        blocking_errors,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::lock::LocalInstanceLock;
    use crate::paths::WorkspaceLayout;

    #[test]
    fn sync_health_state_and_workspace_sync_health_wire_json_roundtrip() {
        let cases = [
            (SyncHealthState::LocalOnly, "\"local_only\""),
            (SyncHealthState::Healthy, "\"healthy\""),
            (SyncHealthState::Syncing, "\"syncing\""),
            (SyncHealthState::Degraded, "\"degraded\""),
            (SyncHealthState::AuthRequired, "\"auth_required\""),
            (SyncHealthState::Error, "\"error\""),
            (SyncHealthState::Migrating, "\"migrating\""),
        ];
        for (state, expected_json) in cases {
            assert_eq!(serde_json::to_string(&state).unwrap(), expected_json);
            let parsed: SyncHealthState = serde_json::from_str(expected_json).unwrap();
            assert_eq!(parsed, state);
            assert_eq!(format!("\"{}\"", state.as_str()), expected_json);
        }

        let health = WorkspaceSyncHealth {
            kind: "local".to_owned(),
            state: SyncHealthState::LocalOnly,
            target: None,
            folder_id: None,
            device_name: None,
            sync_secs: None,
            syncing: false,
            last_sync_at: None,
            stale: false,
            auth_state: None,
            synced_count: 0,
            conflict_count: 0,
            error_count: 0,
            conflicts: Vec::new(),
            errors: Vec::new(),
            notices: Vec::new(),
            remediation: None,
        };
        let val = serde_json::to_value(&health).unwrap();
        assert_eq!(val["kind"], "local");
        assert_eq!(val["state"], "local_only");
        assert!(val.get("target").is_none());
        assert!(val.get("auth_state").is_none());
        let decoded: WorkspaceSyncHealth = serde_json::from_value(val).unwrap();
        assert_eq!(decoded, health);
    }

    #[test]
    fn migration_journal_atomic_write_0600_read_clear_and_unfinished() {
        let dir = tempfile::TempDir::new().unwrap();
        let ws_dir = dir.path().join("workspaces/personal");
        assert_eq!(read_migration_journal(&ws_dir).unwrap(), None);
        assert!(!clear_migration_journal(&ws_dir).unwrap());

        let mut journal = SyncMigrationJournal {
            version: SYNC_MIGRATION_JOURNAL_VERSION,
            workspace: "personal".to_owned(),
            phase: MigrationPhase::BackupCreated,
            source_policy: SourcePolicy::Keep,
            conflict_policy: ConflictPolicy::KeepBoth,
            from_sync: SyncEndpointSpec::local(),
            to_sync: SyncEndpointSpec {
                kind: "onedrive".to_owned(),
                folder: Some("Escurel/personal".to_owned()),
                client_id: Some("cid-1".to_owned()),
                device_name: Some("MacBook".to_owned()),
                sync_secs: Some(30),
                ..Default::default()
            },
            backup_archive: Some("/tmp/backups/pre-sync-migrate-personal.tar.gz".to_owned()),
            files_total: 12,
            files_copied: 4,
            bytes_total: 2048,
            bytes_copied: 512,
            conflicts_created: vec!["notes/a.conflict-mac-1.md".to_owned()],
            was_server_running: true,
            was_runner_running: false,
            started_at: "2026-12-26T06:00:00Z".to_owned(),
            updated_at: "2026-12-26T06:00:05Z".to_owned(),
            last_error: Some("transient copy interrupt".to_owned()),
        };

        assert!(journal.is_unfinished());
        let path = write_migration_journal(&ws_dir, &journal).unwrap();
        assert_eq!(path, ws_dir.join("sync-migration.journal.json"));

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600);
        }

        let loaded = read_migration_journal(&ws_dir)
            .unwrap()
            .expect("journal present");
        assert_eq!(loaded, journal);

        // Kebab-case ConflictPolicy aliases deserialize cleanly.
        assert_eq!(
            serde_json::from_str::<ConflictPolicy>("\"keep-both\"").unwrap(),
            ConflictPolicy::KeepBoth
        );
        assert_eq!(
            serde_json::from_str::<ConflictPolicy>("\"prefer-local\"").unwrap(),
            ConflictPolicy::PreferLocal
        );
        assert_eq!(
            serde_json::from_str::<ConflictPolicy>("\"prefer-remote\"").unwrap(),
            ConflictPolicy::PreferRemote
        );

        journal.phase = MigrationPhase::Completed;
        assert!(!journal.is_unfinished());
        journal.phase = MigrationPhase::RolledBack;
        assert!(!journal.is_unfinished());
        journal.phase = MigrationPhase::Failed;
        assert!(journal.is_unfinished());

        assert!(clear_migration_journal(&ws_dir).unwrap());
        assert_eq!(read_migration_journal(&ws_dir).unwrap(), None);
    }

    #[test]
    fn oauth_token_inspection_detects_missing_expired_refreshable_and_valid() {
        let dir = tempfile::TempDir::new().unwrap();
        let tok_path = dir.path().join("personal-onedrive.json");

        assert_eq!(
            inspect_oauth_token_file_at(&tok_path, 1_000),
            OAuthTokenState::Missing
        );
        assert_eq!(OAuthTokenState::Missing.wire_state(), "missing");

        // Expired without refresh token -> Expired.
        std::fs::write(
            &tok_path,
            r#"{"access_token":"abc","refresh_token":null,"expires_at_unix":900}"#,
        )
        .unwrap();
        assert_eq!(
            inspect_oauth_token_file_at(&tok_path, 1_000),
            OAuthTokenState::Expired {
                expires_at_unix: 900
            }
        );

        // Expired access_token WITH refresh_token -> Ok (refreshable).
        std::fs::write(
            &tok_path,
            r#"{"access_token":"abc","refresh_token":"ref","expires_at_unix":900}"#,
        )
        .unwrap();
        assert_eq!(
            inspect_oauth_token_file_at(&tok_path, 1_000),
            OAuthTokenState::Ok {
                has_refresh_token: true,
                expires_at_unix: 900
            }
        );

        // Unexpired without refresh_token -> Ok.
        std::fs::write(
            &tok_path,
            r#"{"access_token":"abc","refresh_token":null,"expires_at_unix":2000}"#,
        )
        .unwrap();
        assert_eq!(
            inspect_oauth_token_file_at(&tok_path, 1_000),
            OAuthTokenState::Ok {
                has_refresh_token: false,
                expires_at_unix: 2000
            }
        );

        // Corrupt JSON -> Invalid ("revoked").
        std::fs::write(&tok_path, "not-json").unwrap();
        assert!(matches!(
            inspect_oauth_token_file_at(&tok_path, 1_000),
            OAuthTokenState::Invalid(_)
        ));
    }

    #[test]
    fn preflight_sync_plan_validates_overlap_auth_counts_and_collisions() {
        let dir = tempfile::TempDir::new().unwrap();
        let data_dir = dir.path().join("data");
        let layout = WorkspaceLayout::new(&data_dir, "personal");
        std::fs::create_dir_all(layout.markdown_dir().join("instances/note")).unwrap();
        std::fs::write(
            layout.markdown_dir().join("instances/note/a.md"),
            "hello world",
        )
        .unwrap();
        std::fs::write(layout.markdown_dir().join("instances/note/b.md"), "same").unwrap();
        std::fs::write(layout.markdown_dir().join(".DS_Store"), "noise").unwrap();

        let empty_env = |_: &str| None;

        // 1. Overlapping target path inside data_dir fails closed.
        let overlap_target = SyncSection {
            kind: Some("local_folder".to_owned()),
            path: Some(data_dir.join("inside-data").display().to_string()),
            ..Default::default()
        };
        let plan_overlap = preflight_sync_plan_with_env(
            &data_dir,
            "personal",
            None,
            Some(&overlap_target),
            SourcePolicy::Keep,
            ConflictPolicy::KeepBoth,
            &empty_env,
        );
        assert!(!plan_overlap.ok);
        assert!(
            plan_overlap
                .blocking_errors
                .iter()
                .any(|e| e.contains("overlap")),
            "expected overlap blocking error: {:?}",
            plan_overlap.blocking_errors
        );

        // 2. Valid local -> local_folder counts files/bytes and detects only differing collisions.
        let dst_folder = dir.path().join("synced-folder");
        std::fs::create_dir_all(dst_folder.join("markdown/instances/note")).unwrap();
        std::fs::write(
            dst_folder.join("markdown/instances/note/a.md"),
            "different content",
        )
        .unwrap();
        std::fs::write(dst_folder.join("markdown/instances/note/b.md"), "same").unwrap();

        let folder_target = SyncSection {
            kind: Some("local_folder".to_owned()),
            path: Some(dst_folder.display().to_string()),
            ..Default::default()
        };
        let plan_folder = preflight_sync_plan_with_env(
            &data_dir,
            "personal",
            None,
            Some(&folder_target),
            SourcePolicy::Keep,
            ConflictPolicy::KeepBoth,
            &empty_env,
        );
        assert!(
            plan_folder.ok,
            "unexpected errors: {:?}",
            plan_folder.blocking_errors
        );
        assert_eq!(plan_folder.files_total, 2);
        assert_eq!(
            plan_folder.bytes_total,
            ("hello world".len() + "same".len()) as u64
        );
        assert_eq!(plan_folder.collision_count, 1);
        assert_eq!(plan_folder.collisions, vec!["markdown/instances/note/a.md"]);

        // 3. Move policy is refused unless local_folder -> local_folder.
        let plan_bad_move = preflight_sync_plan_with_env(
            &data_dir,
            "personal",
            None,
            Some(&folder_target),
            SourcePolicy::Move,
            ConflictPolicy::KeepBoth,
            &empty_env,
        );
        assert!(!plan_bad_move.ok);
        assert!(
            plan_bad_move
                .blocking_errors
                .iter()
                .any(|e| e.contains("move")),
            "expected move policy error: {:?}",
            plan_bad_move.blocking_errors
        );

        // 4. OneDrive target without OAuth token blocks with auth_required; env client_id works once token exists.
        let od_env = |k: &str| (k == "ESCUREL_ONEDRIVE_CLIENT_ID").then(|| "env-od-cid".to_owned());
        let od_target = SyncSection {
            kind: Some("onedrive".to_owned()),
            folder: Some("Escurel/personal".to_owned()),
            ..Default::default()
        };
        let plan_missing_auth = preflight_sync_plan_with_env(
            &data_dir,
            "personal",
            None,
            Some(&od_target),
            SourcePolicy::Keep,
            ConflictPolicy::KeepBoth,
            &od_env,
        );
        assert!(!plan_missing_auth.ok);
        assert_eq!(plan_missing_auth.auth_state.as_deref(), Some("missing"));
        assert!(
            plan_missing_auth
                .blocking_errors
                .iter()
                .any(|e| e.contains("auth_required")),
            "expected auth_required error: {:?}",
            plan_missing_auth.blocking_errors
        );

        let tok_path = layout.oauth_provider_token_path("onedrive");
        std::fs::create_dir_all(tok_path.parent().unwrap()).unwrap();
        std::fs::write(
            &tok_path,
            r#"{"access_token":"tok","refresh_token":"ref","expires_at_unix":9999999999}"#,
        )
        .unwrap();
        let plan_od_ok = preflight_sync_plan_with_env(
            &data_dir,
            "personal",
            None,
            Some(&od_target),
            SourcePolicy::Keep,
            ConflictPolicy::KeepBoth,
            &od_env,
        );
        assert!(
            plan_od_ok.ok,
            "unexpected errors: {:?}",
            plan_od_ok.blocking_errors
        );
        assert_eq!(plan_od_ok.auth_state.as_deref(), Some("ok"));
        assert_eq!(plan_od_ok.to_sync.client_id.as_deref(), Some("env-od-cid"));

        // 5. Active maintenance lock blocks preflight.
        let _maint = LocalInstanceLock::acquire_maintenance(
            &data_dir,
            "sync-migrate",
            &["personal".to_owned()],
        )
        .unwrap();
        let plan_locked = preflight_sync_plan_with_env(
            &data_dir,
            "personal",
            None,
            Some(&folder_target),
            SourcePolicy::Keep,
            ConflictPolicy::KeepBoth,
            &empty_env,
        );
        assert!(!plan_locked.ok);
        assert!(
            plan_locked
                .blocking_errors
                .iter()
                .any(|e| e.contains("maintenance://sync-migrate")),
            "expected maintenance lock error: {:?}",
            plan_locked.blocking_errors
        );
    }
}
