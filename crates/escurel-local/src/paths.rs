//! Cross-platform OS-local path resolution, overlap guards, and workspace layout helpers.

use std::net::IpAddr;
use std::path::{Component, Path, PathBuf};

/// Target operating system selector so cross-platform path defaults can be
/// unit-tested deterministically on any host.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TargetOs {
    MacOs,
    Windows,
    Linux,
}

impl TargetOs {
    /// Detect the current target operating system at compile time.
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

    /// Return `true` on platforms whose default filesystems are case-insensitive
    /// (`Windows` and `macOS`).
    #[must_use]
    pub const fn is_case_insensitive_fs(self) -> bool {
        matches!(self, Self::MacOs | Self::Windows)
    }
}

/// Environment lookup abstraction so path resolution can run against the real
/// process environment or deterministic test maps.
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

/// Read an environment variable, returning `None` when unset or whitespace-only.
#[must_use]
pub fn non_empty_env(env: &dyn EnvLookup, key: &str) -> Option<String> {
    env.get_env(key)
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
}

/// Read a process environment variable, returning `None` when unset or whitespace-only.
#[must_use]
pub fn process_non_empty_env(key: &str) -> Option<String> {
    non_empty_env(&ProcessEnv, key)
}

/// Default local `config.toml` path for the current OS.
#[must_use]
pub fn default_config_path(env: &dyn EnvLookup) -> Option<PathBuf> {
    default_config_path_for(TargetOs::current(), env)
}

/// Default local `config.toml` path for a specific [`TargetOs`].
#[must_use]
pub fn default_config_path_for(os: TargetOs, env: &dyn EnvLookup) -> Option<PathBuf> {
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
pub fn default_data_dir(env: &dyn EnvLookup) -> PathBuf {
    default_data_dir_for(TargetOs::current(), env)
}

/// Default OS-local data directory for a specific [`TargetOs`].
#[must_use]
pub fn default_data_dir_for(os: TargetOs, env: &dyn EnvLookup) -> PathBuf {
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

/// Default visible `~/Escurel` root folder for the current OS.
#[must_use]
pub fn default_escurel_root(env: &dyn EnvLookup) -> Option<PathBuf> {
    default_escurel_root_for(TargetOs::current(), env)
}

/// Default visible `~/Escurel` root folder for a specific [`TargetOs`].
///
/// Honors `ESCUREL_WORKSPACE_ROOT` (with leading `~` expansion) when set so
/// callers such as the Claude Desktop `.mcpb` folder picker can override the
/// default root.
#[must_use]
pub fn default_escurel_root_for(os: TargetOs, env: &dyn EnvLookup) -> Option<PathBuf> {
    if let Some(override_root) = non_empty_env(env, "ESCUREL_WORKSPACE_ROOT") {
        return Some(expand_tilde_for(&override_root, os, env));
    }
    match os {
        TargetOs::MacOs | TargetOs::Linux => {
            non_empty_env(env, "HOME").map(|h| PathBuf::from(h).join("Escurel"))
        }
        TargetOs::Windows => {
            non_empty_env(env, "USERPROFILE").map(|u| PathBuf::from(u).join("Escurel"))
        }
    }
}

/// Default visible `~/Escurel/<workspace>` folder for the current OS.
#[must_use]
pub fn default_workspace_sync_dir(env: &dyn EnvLookup, workspace: &str) -> Option<PathBuf> {
    default_workspace_sync_dir_for(TargetOs::current(), env, workspace)
}

/// Default visible `~/Escurel/<workspace>` folder for a specific [`TargetOs`].
#[must_use]
pub fn default_workspace_sync_dir_for(
    os: TargetOs,
    env: &dyn EnvLookup,
    workspace: &str,
) -> Option<PathBuf> {
    default_escurel_root_for(os, env).map(|root| root.join(workspace))
}

/// Expand a leading `~`, `~/`, or `~\` using `HOME` / `USERPROFILE` when present.
#[must_use]
pub fn expand_tilde(raw: &str, env: &dyn EnvLookup) -> PathBuf {
    expand_tilde_for(raw, TargetOs::current(), env)
}

fn expand_tilde_for(raw: &str, os: TargetOs, env: &dyn EnvLookup) -> PathBuf {
    let trimmed = raw.trim();
    let home = match os {
        TargetOs::Windows => {
            non_empty_env(env, "USERPROFILE").or_else(|| non_empty_env(env, "HOME"))
        }
        TargetOs::MacOs | TargetOs::Linux => {
            non_empty_env(env, "HOME").or_else(|| non_empty_env(env, "USERPROFILE"))
        }
    };
    if let Some(rest) = trimmed
        .strip_prefix("~/")
        .or_else(|| trimmed.strip_prefix("~\\"))
        && let Some(home) = home
    {
        return PathBuf::from(home).join(rest);
    }
    if trimmed == "~"
        && let Some(home) = home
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

#[derive(Debug, Clone, PartialEq, Eq)]
enum OverlapComponent {
    Prefix(String),
    RootDir,
    ParentDir,
    NormalFolded(String),
    NormalRaw(std::ffi::OsString),
}

fn push_lexical_segment(out: &mut Vec<OverlapComponent>, seg: &str, case_insensitive: bool) {
    if seg.is_empty() || seg == "." {
        return;
    }
    if seg == ".." {
        if matches!(
            out.last(),
            Some(OverlapComponent::NormalFolded(_) | OverlapComponent::NormalRaw(_))
        ) {
            out.pop();
        } else if !matches!(
            out.last(),
            Some(OverlapComponent::RootDir | OverlapComponent::Prefix(_))
        ) {
            out.push(OverlapComponent::ParentDir);
        }
        return;
    }
    if case_insensitive {
        out.push(OverlapComponent::NormalFolded(seg.to_lowercase()));
    } else {
        out.push(OverlapComponent::NormalRaw(std::ffi::OsString::from(seg)));
    }
}

fn normalize_windows_str_components(raw: &str) -> Vec<OverlapComponent> {
    let mut out = Vec::new();
    let rest = if let Some(after_unc) = raw
        .strip_prefix(r"\\?\UNC\")
        .or_else(|| raw.strip_prefix(r"\\?\unc\"))
    {
        let mut parts = after_unc.split(['\\', '/']).filter(|s| !s.is_empty());
        if let (Some(server), Some(share)) = (parts.next(), parts.next()) {
            out.push(OverlapComponent::Prefix(
                format!(r"\\{server}\{share}").to_lowercase(),
            ));
            out.push(OverlapComponent::RootDir);
            for seg in parts {
                push_lexical_segment(&mut out, seg, true);
            }
            return out;
        }
        after_unc
    } else if let Some(after_verbatim) = raw.strip_prefix(r"\\?\") {
        after_verbatim
    } else if let Some(after_unc) = raw.strip_prefix(r"\\") {
        let mut parts = after_unc.split(['\\', '/']).filter(|s| !s.is_empty());
        if let (Some(server), Some(share)) = (parts.next(), parts.next()) {
            out.push(OverlapComponent::Prefix(
                format!(r"\\{server}\{share}").to_lowercase(),
            ));
            out.push(OverlapComponent::RootDir);
            for seg in parts {
                push_lexical_segment(&mut out, seg, true);
            }
            return out;
        }
        after_unc
    } else {
        raw
    };

    let bytes = rest.as_bytes();
    let tail = if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        out.push(OverlapComponent::Prefix(rest[..2].to_ascii_lowercase()));
        let after_drive = &rest[2..];
        if let Some(after_sep) = after_drive
            .strip_prefix('\\')
            .or_else(|| after_drive.strip_prefix('/'))
        {
            out.push(OverlapComponent::RootDir);
            after_sep
        } else {
            after_drive
        }
    } else if let Some(after_sep) = rest.strip_prefix('/').or_else(|| rest.strip_prefix('\\')) {
        out.push(OverlapComponent::RootDir);
        after_sep
    } else {
        rest
    };

    for seg in tail.split(['\\', '/']) {
        push_lexical_segment(&mut out, seg, true);
    }
    out
}

fn normalize_prefix_for_overlap(prefix: &std::ffi::OsStr, case_insensitive: bool) -> String {
    let raw = prefix.to_string_lossy();
    let stripped = if let Some(unc) = raw
        .strip_prefix(r"\\?\UNC\")
        .or_else(|| raw.strip_prefix(r"\\?\unc\"))
    {
        format!(r"\\{unc}")
    } else if let Some(verbatim) = raw.strip_prefix(r"\\?\") {
        verbatim.to_owned()
    } else {
        raw.into_owned()
    };
    if case_insensitive {
        stripped.to_lowercase()
    } else {
        stripped
    }
}

fn overlap_components(path: &Path, os: TargetOs) -> Vec<OverlapComponent> {
    if os == TargetOs::Windows
        && let Some(raw) = path.to_str()
    {
        return normalize_windows_str_components(raw);
    }
    let ci = os.is_case_insensitive_fs();
    let mut out = Vec::new();
    for comp in path.components() {
        match comp {
            Component::Prefix(p) => {
                out.push(OverlapComponent::Prefix(normalize_prefix_for_overlap(
                    p.as_os_str(),
                    ci,
                )));
            }
            Component::RootDir => out.push(OverlapComponent::RootDir),
            Component::CurDir => {}
            Component::ParentDir => {
                if matches!(
                    out.last(),
                    Some(OverlapComponent::NormalFolded(_) | OverlapComponent::NormalRaw(_))
                ) {
                    out.pop();
                } else if !matches!(
                    out.last(),
                    Some(OverlapComponent::RootDir | OverlapComponent::Prefix(_))
                ) {
                    out.push(OverlapComponent::ParentDir);
                }
            }
            Component::Normal(seg) => {
                if ci {
                    if let Some(s) = seg.to_str() {
                        out.push(OverlapComponent::NormalFolded(s.to_lowercase()));
                    } else {
                        out.push(OverlapComponent::NormalRaw(seg.to_os_string()));
                    }
                } else {
                    out.push(OverlapComponent::NormalRaw(seg.to_os_string()));
                }
            }
        }
    }
    out
}

/// Pure platform-agnostic overlap check on already-resolved or lexical paths.
///
/// Handles `.` / `..` lexical normalization and, when `os` has case-insensitive
/// filesystem semantics ([`TargetOs::Windows`] or [`TargetOs::MacOs`]), folds
/// component and prefix case consistently so non-existent tail components cannot
/// bypass overlap checks.
#[must_use]
pub fn normalized_paths_overlap_for(a: &Path, b: &Path, os: TargetOs) -> bool {
    let ca = overlap_components(a, os);
    let cb = overlap_components(b, os);
    ca.starts_with(&cb) || cb.starts_with(&ca)
}

/// Return `true` if `a` and `b` are identical or one is an ancestor of the other
/// under the path semantics of `os` (canonicalizing deepest existing ancestors on
/// the host filesystem, then applying lexical and case-sensitivity rules for `os`).
#[must_use]
pub fn paths_overlap_for(a: &Path, b: &Path, os: TargetOs) -> bool {
    let na = normalize_for_overlap(a);
    let nb = normalize_for_overlap(b);
    normalized_paths_overlap_for(&na, &nb, os)
}

/// Return `true` if `a` and `b` are identical or one is an ancestor of the other.
#[must_use]
pub fn paths_overlap(a: &Path, b: &Path) -> bool {
    paths_overlap_for(a, b, TargetOs::current())
}

/// Validate a local workspace name (`1-64` lowercase ASCII letters, digits, `-`, or `_`).
pub fn validate_workspace_name(name: &str) -> Result<(), String> {
    let valid = !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_');
    if !valid {
        return Err(format!(
            "invalid workspace name `{name}`: must be 1-64 lowercase ASCII letters, digits, `-`, or `_`"
        ));
    }
    Ok(())
}

/// Return `true` if a URL host component denotes loopback (`localhost` or loopback IP).
#[must_use]
pub fn is_loopback_host(host: Option<&str>) -> bool {
    match host {
        Some(h) if h.eq_ignore_ascii_case("localhost") => true,
        Some(h) => {
            let unbracketed = h.trim_start_matches('[').trim_end_matches(']');
            unbracketed
                .parse::<IpAddr>()
                .is_ok_and(|ip| ip.is_loopback())
        }
        None => false,
    }
}

/// Preferred fallback loopback port range used when default `127.0.0.1:8080` is occupied.
pub const FALLBACK_LOCAL_PORT_RANGE: std::ops::RangeInclusive<u16> = 18420..=18499;

/// Return `preferred` if it can currently be bound on TCP, otherwise pick the first
/// available loopback address in [`FALLBACK_LOCAL_PORT_RANGE`] (falling back to an
/// ephemeral `127.0.0.1:0` port if the entire range is busy).
#[must_use]
pub fn pick_free_local_listen(preferred: &str) -> String {
    if std::net::TcpListener::bind(preferred).is_ok() {
        return preferred.to_owned();
    }
    for port in FALLBACK_LOCAL_PORT_RANGE {
        let candidate = format!("127.0.0.1:{port}");
        if std::net::TcpListener::bind(&candidate).is_ok() {
            return candidate;
        }
    }
    if let Ok(listener) = std::net::TcpListener::bind("127.0.0.1:0")
        && let Ok(addr) = listener.local_addr()
    {
        return addr.to_string();
    }
    preferred.to_owned()
}

/// Return `true` if a `host:port` listen string binds strictly to a loopback interface.
#[must_use]
pub fn is_loopback_listen(listen: &str) -> bool {
    let trimmed = listen.trim();
    if let Ok(addr) = trimmed.parse::<std::net::SocketAddr>() {
        return addr.ip().is_loopback();
    }
    if let Some((host, port)) = trimmed.rsplit_once(':')
        && port.parse::<u16>().is_ok()
    {
        return is_loopback_host(Some(host));
    }
    false
}

/// Canonical OS-local layout paths for `data_dir` and a named workspace.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WorkspaceLayout {
    pub data_dir: PathBuf,
    pub workspace: String,
}

impl WorkspaceLayout {
    /// Construct a layout handle for `workspace` under `data_dir`.
    #[must_use]
    pub fn new(data_dir: impl Into<PathBuf>, workspace: impl Into<String>) -> Self {
        Self {
            data_dir: data_dir.into(),
            workspace: workspace.into(),
        }
    }

    /// `<data_dir>/workspaces/<workspace>`
    #[must_use]
    pub fn ws_dir(&self) -> PathBuf {
        workspace_dir(&self.data_dir, &self.workspace)
    }

    /// `<data_dir>/workspaces/<workspace>/escurel.duckdb`
    #[must_use]
    pub fn db_path(&self) -> PathBuf {
        self.ws_dir().join("escurel.duckdb")
    }

    /// `<data_dir>/workspaces/<workspace>/escurel.duckdb.wal`
    #[must_use]
    pub fn wal_path(&self) -> PathBuf {
        self.ws_dir().join("escurel.duckdb.wal")
    }

    /// `<data_dir>/workspaces/<workspace>/tenants/<workspace>`
    #[must_use]
    pub fn tenant_root(&self) -> PathBuf {
        self.ws_dir().join("tenants").join(&self.workspace)
    }

    /// `<data_dir>/workspaces/<workspace>/tenants/<workspace>/markdown`
    #[must_use]
    pub fn markdown_dir(&self) -> PathBuf {
        self.tenant_root().join("markdown")
    }

    /// `<data_dir>/workspaces/<workspace>/tenants/<workspace>/blobs`
    #[must_use]
    pub fn blobs_dir(&self) -> PathBuf {
        self.tenant_root().join("blobs")
    }

    /// `<data_dir>/oauth/<workspace>.json`
    #[must_use]
    pub fn oauth_token_path(&self) -> PathBuf {
        self.data_dir
            .join("oauth")
            .join(format!("{}.json", self.workspace))
    }

    /// `<data_dir>/oauth/<workspace>-<provider>.json` (strictly device-local).
    #[must_use]
    pub fn oauth_provider_token_path(&self, provider: &str) -> PathBuf {
        self.data_dir
            .join("oauth")
            .join(format!("{}-{provider}.json", self.workspace))
    }

    /// `<data_dir>/oauth/<workspace>-<provider>.client-secret` (strictly device-local, 0600 on Unix).
    #[must_use]
    pub fn oauth_provider_client_secret_path(&self, provider: &str) -> PathBuf {
        self.data_dir
            .join("oauth")
            .join(format!("{}-{provider}.client-secret", self.workspace))
    }

    /// `<data_dir>/workspaces/<workspace>/sync-migration.journal.json`
    #[must_use]
    pub fn sync_migration_journal_path(&self) -> PathBuf {
        sync_migration_journal_path(&self.data_dir, &self.workspace)
    }
}

/// Read a strictly device-local OAuth client secret file (trimmed, non-empty).
/// Refuses symlinks and returns `None` when missing, empty, or unreadable.
#[must_use]
pub fn read_oauth_client_secret_file(path: &Path) -> Option<String> {
    let meta = std::fs::symlink_metadata(path).ok()?;
    if !meta.file_type().is_file() {
        return None;
    }
    let raw = std::fs::read_to_string(path).ok()?;
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// Filename for the crash-recoverable per-workspace sync migration journal.
pub const SYNC_MIGRATION_JOURNAL_FILE: &str = "sync-migration.journal.json";

/// `<data_dir>/workspaces/<workspace>/sync-migration.journal.json`
#[must_use]
pub fn sync_migration_journal_path(data_dir: &Path, workspace: &str) -> PathBuf {
    workspace_dir(data_dir, workspace).join(SYNC_MIGRATION_JOURNAL_FILE)
}

/// `<data_dir>/workspaces/<workspace>`
#[must_use]
pub fn workspace_dir(data_dir: &Path, workspace: &str) -> PathBuf {
    data_dir.join("workspaces").join(workspace)
}

/// `<data_dir>/server.lock`
#[must_use]
pub fn server_lock_path(data_dir: &Path) -> PathBuf {
    data_dir.join("server.lock")
}

/// `<data_dir>/token`
#[must_use]
pub fn default_token_path(data_dir: &Path) -> PathBuf {
    data_dir.join("token")
}

/// `<data_dir>/backups`
#[must_use]
pub fn backups_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("backups")
}

/// `<data_dir>/server.log`
#[must_use]
pub fn server_log_path(data_dir: &Path) -> PathBuf {
    data_dir.join("server.log")
}

/// Preferred fallback loopback port range used by the opt-in Solo `escurel-runner`.
pub const FALLBACK_RUNNER_PORT_RANGE: std::ops::RangeInclusive<u16> = 18520..=18599;

/// Return `preferred` if it is loopback and currently bindable on TCP, otherwise
/// pick the first available loopback address in [`FALLBACK_RUNNER_PORT_RANGE`]
/// (falling back to an ephemeral `127.0.0.1:0` port if the entire range is busy).
#[must_use]
pub fn pick_free_runner_listen(preferred: Option<&str>) -> String {
    if let Some(pref) = preferred.map(str::trim).filter(|s| !s.is_empty())
        && is_loopback_listen(pref)
        && let Ok(listener) = std::net::TcpListener::bind(pref)
        && let Ok(addr) = listener.local_addr()
    {
        return addr.to_string();
    }
    for port in FALLBACK_RUNNER_PORT_RANGE {
        let candidate = format!("127.0.0.1:{port}");
        if std::net::TcpListener::bind(&candidate).is_ok() {
            return candidate;
        }
    }
    if let Ok(listener) = std::net::TcpListener::bind("127.0.0.1:0")
        && let Ok(addr) = listener.local_addr()
    {
        return addr.to_string();
    }
    format!("127.0.0.1:{}", FALLBACK_RUNNER_PORT_RANGE.start())
}

/// `<data_dir>/runner.lock`
#[must_use]
pub fn runner_lock_path(data_dir: &Path) -> PathBuf {
    data_dir.join("runner.lock")
}

/// `<data_dir>/runner.log`
#[must_use]
pub fn runner_log_path(data_dir: &Path) -> PathBuf {
    data_dir.join("runner.log")
}

/// `<data_dir>/workspaces/<workspace>/runner-ledger.sqlite`
#[must_use]
pub fn runner_ledger_path(data_dir: &Path, workspace: &str) -> PathBuf {
    workspace_dir(data_dir, workspace).join("runner-ledger.sqlite")
}

/// Metadata written inside `<data_dir>/runner.lock`.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct RunnerLockInfo {
    pub pid: u32,
    pub url: String,
    pub workspace: String,
    pub default_harness: String,
    pub allowed_harnesses: Vec<String>,
    pub runner_id: String,
    pub started_at: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_model: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default_thinking: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub labels: Vec<String>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub exclusive: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub macos_session: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub launchd_label: Option<String>,
}

/// Result of probing `<data_dir>/runner.lock`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RunnerLockState {
    NotRunning,
    Stale(Option<RunnerLockInfo>),
    Running(RunnerLockInfo),
}

fn is_pid_alive(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    #[cfg(unix)]
    {
        std::process::Command::new("kill")
            .args(["-0", &pid.to_string()])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
            .is_ok_and(|s| s.success())
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let filter = format!("PID eq {pid}");
        let pid_str = pid.to_string();
        std::process::Command::new("tasklist")
            .args(["/FI", &filter, "/NH"])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .ok()
            .filter(|o| o.status.success())
            .is_some_and(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .split_whitespace()
                    .any(|tok| tok == pid_str)
            })
    }
}

/// Probe `<data_dir>/runner.lock` without modifying it.
#[must_use]
pub fn inspect_runner_lock(data_dir: &Path) -> RunnerLockState {
    let lock_path = runner_lock_path(data_dir);
    let Ok(raw) = std::fs::read_to_string(&lock_path) else {
        return RunnerLockState::NotRunning;
    };
    let Ok(info) = serde_json::from_str::<RunnerLockInfo>(&raw) else {
        return RunnerLockState::Stale(None);
    };
    if is_pid_alive(info.pid) {
        RunnerLockState::Running(info)
    } else {
        RunnerLockState::Stale(Some(info))
    }
}

/// A locally installed agent CLI harness discovered on this machine.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize, PartialEq, Eq)]
pub struct DetectedHarness {
    pub name: String,
    pub path: PathBuf,
}

/// Discover installed local agent CLI harnesses (`claude`, `codex`, `gemini`, `agy`)
/// on the current host, including well-known package-manager directories when `PATH`
/// is minimal (e.g. macOS GUI launches).
#[must_use]
pub fn detect_local_harnesses() -> Vec<DetectedHarness> {
    detect_local_harnesses_for(TargetOs::current(), &ProcessEnv, &[], |p| p.is_file())
}

/// Deterministic, testable harness discovery parameterized by OS, env, extra search
/// directories, and a file-existence predicate.
#[must_use]
pub fn detect_local_harnesses_for<F>(
    os: TargetOs,
    env: &dyn EnvLookup,
    extra_dirs: &[PathBuf],
    is_file: F,
) -> Vec<DetectedHarness>
where
    F: Fn(&Path) -> bool,
{
    let mut dirs: Vec<PathBuf> = Vec::new();
    let mut push_unique = |dir: PathBuf| {
        if !dir.as_os_str().is_empty() && !dirs.contains(&dir) {
            dirs.push(dir);
        }
    };

    for dir in extra_dirs {
        push_unique(dir.clone());
    }

    if let Some(path_var) = non_empty_env(env, "PATH") {
        let sep = match os {
            TargetOs::Windows => ';',
            TargetOs::MacOs | TargetOs::Linux => ':',
        };
        for seg in path_var.split(sep) {
            let trimmed = seg.trim();
            if !trimmed.is_empty() {
                push_unique(PathBuf::from(trimmed));
            }
        }
    }

    match os {
        TargetOs::MacOs => {
            push_unique(PathBuf::from("/opt/homebrew/bin"));
            push_unique(PathBuf::from("/usr/local/bin"));
            if let Some(home) = non_empty_env(env, "HOME") {
                push_unique(PathBuf::from(&home).join(".local").join("bin"));
                push_unique(PathBuf::from(&home).join(".npm-global").join("bin"));
                push_unique(PathBuf::from(&home).join(".cargo").join("bin"));
            }
        }
        TargetOs::Linux => {
            if let Some(home) = non_empty_env(env, "HOME") {
                push_unique(PathBuf::from(&home).join(".local").join("bin"));
                push_unique(PathBuf::from(&home).join(".npm-global").join("bin"));
                push_unique(PathBuf::from(&home).join(".cargo").join("bin"));
            }
            push_unique(PathBuf::from("/usr/local/bin"));
        }
        TargetOs::Windows => {
            if let Some(profile) = non_empty_env(env, "USERPROFILE") {
                push_unique(PathBuf::from(&profile).join(".local").join("bin"));
                push_unique(PathBuf::from(&profile).join(".cargo").join("bin"));
            }
            if let Some(appdata) = non_empty_env(env, "APPDATA") {
                push_unique(PathBuf::from(appdata).join("npm"));
            }
        }
    }

    let mut found = Vec::new();
    for name in ["claude", "codex", "gemini", "agy"] {
        let candidates: Vec<String> = match os {
            TargetOs::Windows => vec![
                format!("{name}.exe"),
                format!("{name}.cmd"),
                name.to_owned(),
            ],
            TargetOs::MacOs | TargetOs::Linux => vec![name.to_owned()],
        };
        'search: for dir in &dirs {
            for cand in &candidates {
                let candidate_path = dir.join(cand);
                if is_file(&candidate_path) {
                    found.push(DetectedHarness {
                        name: name.to_owned(),
                        path: candidate_path,
                    });
                    break 'search;
                }
            }
        }
    }
    found
}

/// Marker written in `<data_dir>/workspaces/<workspace>/` by `escurel restore`
/// when preserving a healthy `escurel.duckdb` so the next server boot runs
/// a scoped corpus rebuild (`pages`/`links`/`blocks`) without wiping `drafts`,
/// `external_credentials`, `chat_messages`, or `branches`.
pub const REBUILD_CORPUS_MARKER: &str = ".rebuild-corpus-on-boot";

/// `<data_dir>/workspaces/<workspace>/.rebuild-corpus-on-boot`
#[must_use]
pub fn rebuild_corpus_marker_path(data_dir: &Path, workspace: &str) -> PathBuf {
    workspace_dir(data_dir, workspace).join(REBUILD_CORPUS_MARKER)
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;

    fn map_env(pairs: &[(&str, &str)]) -> impl EnvLookup {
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
    fn default_workspace_sync_dir_matches_all_os_conventions() {
        let mac_env = map_env(&[("HOME", "/Users/alice")]);
        assert_eq!(
            default_escurel_root_for(TargetOs::MacOs, &mac_env),
            Some(PathBuf::from("/Users/alice/Escurel"))
        );
        assert_eq!(
            default_workspace_sync_dir_for(TargetOs::MacOs, &mac_env, "personal"),
            Some(PathBuf::from("/Users/alice/Escurel/personal"))
        );

        let linux_env = map_env(&[("HOME", "/home/carol")]);
        assert_eq!(
            default_escurel_root_for(TargetOs::Linux, &linux_env),
            Some(PathBuf::from("/home/carol/Escurel"))
        );
        assert_eq!(
            default_workspace_sync_dir_for(TargetOs::Linux, &linux_env, "work"),
            Some(PathBuf::from("/home/carol/Escurel/work"))
        );

        let win_env = map_env(&[("USERPROFILE", r"C:\Users\bob")]);
        assert_eq!(
            default_escurel_root_for(TargetOs::Windows, &win_env),
            Some(PathBuf::from(r"C:\Users\bob").join("Escurel"))
        );
        assert_eq!(
            default_workspace_sync_dir_for(TargetOs::Windows, &win_env, "personal"),
            Some(
                PathBuf::from(r"C:\Users\bob")
                    .join("Escurel")
                    .join("personal")
            )
        );

        let empty_env = map_env(&[]);
        assert_eq!(default_escurel_root_for(TargetOs::Linux, &empty_env), None);
        assert_eq!(
            default_workspace_sync_dir_for(TargetOs::Windows, &empty_env, "personal"),
            None
        );

        // ESCUREL_WORKSPACE_ROOT override (absolute, ~/..., ~\..., and bare ~)
        let abs_override = map_env(&[
            ("HOME", "/home/carol"),
            ("ESCUREL_WORKSPACE_ROOT", "/mnt/vaults/escurel"),
        ]);
        assert_eq!(
            default_escurel_root_for(TargetOs::Linux, &abs_override),
            Some(PathBuf::from("/mnt/vaults/escurel"))
        );
        assert_eq!(
            default_workspace_sync_dir_for(TargetOs::Linux, &abs_override, "personal"),
            Some(PathBuf::from("/mnt/vaults/escurel/personal"))
        );

        let tilde_unix = map_env(&[
            ("HOME", "/Users/alice"),
            ("ESCUREL_WORKSPACE_ROOT", "~/Documents/Escurel"),
        ]);
        assert_eq!(
            default_escurel_root_for(TargetOs::MacOs, &tilde_unix),
            Some(PathBuf::from("/Users/alice/Documents/Escurel"))
        );
        assert_eq!(
            default_workspace_sync_dir_for(TargetOs::MacOs, &tilde_unix, "work"),
            Some(PathBuf::from("/Users/alice/Documents/Escurel/work"))
        );

        let tilde_win = map_env(&[
            ("HOME", "/ignored-unix-home"),
            ("USERPROFILE", r"C:\Users\bob"),
            ("ESCUREL_WORKSPACE_ROOT", r"~\OneDrive\Escurel"),
        ]);
        assert_eq!(
            default_escurel_root_for(TargetOs::Windows, &tilde_win),
            Some(PathBuf::from(r"C:\Users\bob").join(r"OneDrive\Escurel"))
        );
        assert_eq!(
            default_workspace_sync_dir_for(TargetOs::Windows, &tilde_win, "personal"),
            Some(
                PathBuf::from(r"C:\Users\bob")
                    .join(r"OneDrive\Escurel")
                    .join("personal")
            )
        );
    }

    #[test]
    fn loopback_listen_accepts_loopback_and_rejects_wildcard_or_spoofed_hosts() {
        assert!(is_loopback_listen("127.0.0.1:8080"));
        assert!(is_loopback_listen("127.0.0.1:0"));
        assert!(is_loopback_listen("[::1]:8080"));
        assert!(is_loopback_listen("localhost:8080"));
        assert!(!is_loopback_listen("0.0.0.0:8080"));
        assert!(!is_loopback_listen("[::]:8080"));
        assert!(!is_loopback_listen("192.168.1.10:8080"));
        assert!(!is_loopback_listen("localhost.evil.com:8080"));
    }

    #[test]
    fn pick_free_local_listen_avoids_occupied_port() {
        let occupied = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let occupied_addr = occupied.local_addr().unwrap().to_string();
        let chosen = pick_free_local_listen(&occupied_addr);
        assert_ne!(chosen, occupied_addr, "must not return an occupied address");
        let probe = std::net::TcpListener::bind(&chosen);
        assert!(probe.is_ok(), "chosen address {chosen} must be bindable");
        drop(probe);

        // When preferred is free, it returns preferred unchanged.
        let free_listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let free_addr = free_listener.local_addr().unwrap().to_string();
        drop(free_listener);
        assert_eq!(pick_free_local_listen(&free_addr), free_addr);
    }

    #[test]
    fn runner_port_range_and_paths_stay_inside_data_dir() {
        assert_eq!(FALLBACK_RUNNER_PORT_RANGE, 18520..=18599);

        let occupied = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let occupied_addr = occupied.local_addr().unwrap().to_string();
        let chosen = pick_free_runner_listen(Some(&occupied_addr));
        assert_ne!(chosen, occupied_addr);
        assert!(is_loopback_listen(&chosen));
        let port: u16 = chosen.rsplit_once(':').unwrap().1.parse().unwrap();
        assert!(
            FALLBACK_RUNNER_PORT_RANGE.contains(&port) || port > 0,
            "unexpected runner port: {chosen}"
        );
        drop(occupied);

        // Non-loopback preference is ignored and replaced with loopback.
        let safe = pick_free_runner_listen(Some("0.0.0.0:18520"));
        assert!(is_loopback_listen(&safe), "must bind loopback: {safe}");

        // Ephemeral `:0` resolves to a concrete non-zero loopback port.
        let resolved = pick_free_runner_listen(Some("127.0.0.1:0"));
        assert!(
            is_loopback_listen(&resolved),
            "must bind loopback: {resolved}"
        );
        let resolved_port: u16 = resolved.rsplit_once(':').unwrap().1.parse().unwrap();
        assert_ne!(
            resolved_port, 0,
            "127.0.0.1:0 must resolve to a concrete port, got {resolved}"
        );

        let data_dir = Path::new("/tmp/escurel-app-data");
        assert_eq!(
            runner_lock_path(data_dir),
            PathBuf::from("/tmp/escurel-app-data/runner.lock")
        );
        assert_eq!(
            runner_log_path(data_dir),
            PathBuf::from("/tmp/escurel-app-data/runner.log")
        );
        assert_eq!(
            runner_ledger_path(data_dir, "personal"),
            PathBuf::from("/tmp/escurel-app-data/workspaces/personal/runner-ledger.sqlite")
        );
    }

    #[test]
    fn detect_local_harnesses_finds_macos_well_known_dirs_when_path_minimal() {
        use std::collections::HashSet;

        let mac_env = map_env(&[("HOME", "/Users/alice"), ("PATH", "/usr/bin:/bin")]);
        let files: HashSet<PathBuf> = [
            PathBuf::from("/opt/homebrew/bin/claude"),
            PathBuf::from("/usr/local/bin/codex"),
            PathBuf::from("/Users/alice/.local/bin/gemini"),
            PathBuf::from("/Users/alice/.npm-global/bin/agy"),
        ]
        .into_iter()
        .collect();

        let found =
            detect_local_harnesses_for(TargetOs::MacOs, &mac_env, &[], |p| files.contains(p));
        let names_and_paths: Vec<(&str, &Path)> = found
            .iter()
            .map(|h| (h.name.as_str(), h.path.as_path()))
            .collect();
        assert_eq!(
            names_and_paths,
            vec![
                ("claude", Path::new("/opt/homebrew/bin/claude")),
                ("codex", Path::new("/usr/local/bin/codex")),
                ("gemini", Path::new("/Users/alice/.local/bin/gemini")),
                ("agy", Path::new("/Users/alice/.npm-global/bin/agy")),
            ]
        );

        // extra_dirs takes precedence and deduplicates per harness name.
        let extra = vec![PathBuf::from("/custom/bin")];
        let mut with_custom = files.clone();
        with_custom.insert(PathBuf::from("/custom/bin/claude"));
        let found2 = detect_local_harnesses_for(TargetOs::MacOs, &mac_env, &extra, |p| {
            with_custom.contains(p)
        });
        assert_eq!(found2[0].name, "claude");
        assert_eq!(found2[0].path, PathBuf::from("/custom/bin/claude"));
        assert_eq!(found2.len(), 4);

        // Windows checks `.exe`/`.cmd` and USERPROFILE/APPDATA.
        let win_env = map_env(&[
            ("USERPROFILE", "C:\\Users\\bob"),
            ("APPDATA", "C:\\Users\\bob\\AppData\\Roaming"),
            ("PATH", "C:\\Windows\\System32"),
        ]);
        let win_files: HashSet<PathBuf> = [
            PathBuf::from("C:\\Users\\bob")
                .join(".local")
                .join("bin")
                .join("claude.exe"),
            PathBuf::from("C:\\Users\\bob\\AppData\\Roaming")
                .join("npm")
                .join("codex.cmd"),
        ]
        .into_iter()
        .collect();
        let win_found =
            detect_local_harnesses_for(TargetOs::Windows, &win_env, &[], |p| win_files.contains(p));
        let win_names: Vec<&str> = win_found.iter().map(|h| h.name.as_str()).collect();
        assert_eq!(win_names, vec!["claude", "codex"]);
    }

    #[test]
    fn runner_lock_info_deserializes_legacy_json_without_macos_fields() {
        let raw = r#"{
            "pid": 1234,
            "url": "http://127.0.0.1:18520",
            "workspace": "personal",
            "default_harness": "claude",
            "allowed_harnesses": ["claude"],
            "runner_id": "solo:dev",
            "started_at": "2026-12-24T10:00:00Z"
        }"#;
        let info: RunnerLockInfo = serde_json::from_str(raw).unwrap();
        assert_eq!(info.pid, 1234);
        assert_eq!(info.name, None);
        assert_eq!(info.default_model, None);
        assert_eq!(info.default_thinking, None);
        assert!(info.labels.is_empty());
        assert!(!info.exclusive);
        assert_eq!(info.macos_session, None);
        assert_eq!(info.launchd_label, None);
    }

    #[test]
    fn runner_lock_info_roundtrips_profile_fields() {
        let info = RunnerLockInfo {
            pid: 5678,
            url: "http://127.0.0.1:18520".to_owned(),
            workspace: "personal".to_owned(),
            default_harness: "claude".to_owned(),
            allowed_harnesses: vec!["claude".to_owned(), "codex".to_owned()],
            runner_id: "solo:air".to_owned(),
            started_at: "2026-12-26T05:00:00Z".to_owned(),
            name: Some("MacBook Air".to_owned()),
            default_model: Some("opus".to_owned()),
            default_thinking: Some("high".to_owned()),
            labels: vec!["host:mac".to_owned(), "tier:deep".to_owned()],
            exclusive: true,
            macos_session: None,
            launchd_label: None,
        };
        let encoded = serde_json::to_string(&info).unwrap();
        let decoded: RunnerLockInfo = serde_json::from_str(&encoded).unwrap();
        assert_eq!(decoded, info);
    }

    #[test]
    fn sync_migration_journal_path_lives_under_workspace_dir() {
        let layout = WorkspaceLayout::new("/tmp/escurel-data", "personal");
        assert_eq!(
            layout.sync_migration_journal_path(),
            PathBuf::from("/tmp/escurel-data/workspaces/personal/sync-migration.journal.json")
        );
        assert_eq!(
            sync_migration_journal_path(Path::new("/tmp/escurel-data"), "work"),
            PathBuf::from("/tmp/escurel-data/workspaces/work/sync-migration.journal.json")
        );
    }

    #[test]
    fn paths_overlap_for_folds_case_on_windows_and_macos_for_nonexistent_tails() {
        let dir = tempfile::TempDir::new().unwrap();
        let data_sub = dir
            .path()
            .join("EscurelData")
            .join("Workspaces")
            .join("Personal");
        let sync_sub = dir
            .path()
            .join("escureldata")
            .join("workspaces")
            .join("personal")
            .join("nested");

        assert!(
            paths_overlap_for(&data_sub, &sync_sub, TargetOs::Windows),
            "Windows must detect case-variant overlap on non-existent tails"
        );
        assert!(
            paths_overlap_for(&data_sub, &sync_sub, TargetOs::MacOs),
            "macOS must detect case-variant overlap on non-existent tails"
        );
        assert!(
            !paths_overlap_for(&data_sub, &sync_sub, TargetOs::Linux),
            "Linux remains case-sensitive for distinct non-existent tails"
        );

        // Distinct sibling prefix must NOT falsely overlap even under case folding.
        let sibling = dir.path().join("escureldata2").join("workspaces");
        assert!(!paths_overlap_for(&data_sub, &sibling, TargetOs::Windows));
        assert!(!paths_overlap_for(&data_sub, &sibling, TargetOs::MacOs));

        // Lexical `..` normalization combined with case-variant tails.
        let parent_traversal = dir
            .path()
            .join("Other")
            .join("..")
            .join("escureldata")
            .join("WORKSPACES")
            .join("personal");
        assert!(paths_overlap_for(
            &data_sub,
            &parent_traversal,
            TargetOs::Windows
        ));
        assert!(paths_overlap_for(
            &data_sub,
            &parent_traversal,
            TargetOs::MacOs
        ));
    }

    #[test]
    fn normalized_paths_overlap_for_handles_windows_drives_verbatim_unc_and_unicode() {
        // Windows drive letters + verbatim prefix (`\\?\C:` vs `c:`) + mixed separators.
        assert!(normalized_paths_overlap_for(
            Path::new(r"\\?\C:\Users\Alice\AppData\Local\Escurel"),
            Path::new(r"c:/users/alice/appdata/local/escurel/Workspaces/Personal"),
            TargetOs::Windows,
        ));
        assert!(!normalized_paths_overlap_for(
            Path::new(r"C:\Users\Alice\Escurel"),
            Path::new(r"C:\Users\Alice\EscurelBackup"),
            TargetOs::Windows,
        ));
        assert!(!normalized_paths_overlap_for(
            Path::new(r"C:\Escurel"),
            Path::new(r"D:\escurel"),
            TargetOs::Windows,
        ));

        // Windows UNC paths (`\\?\UNC\...` vs `\\server\share\...`).
        assert!(normalized_paths_overlap_for(
            Path::new(r"\\?\UNC\FileSrv\Share\Escurel"),
            Path::new(r"\\filesrv\share\escurel\SubDir"),
            TargetOs::Windows,
        ));

        // Unicode case folding on macOS & Windows (German umlauts), case-sensitive on Linux.
        assert!(normalized_paths_overlap_for(
            Path::new("/Users/Alice/Übersicht/Data"),
            Path::new("/Users/alice/übersicht/data/sub"),
            TargetOs::MacOs,
        ));
        assert!(normalized_paths_overlap_for(
            Path::new(r"C:\Users\Alice\Übersicht\Data"),
            Path::new(r"c:\users\alice\übersicht\data\sub"),
            TargetOs::Windows,
        ));
        assert!(!normalized_paths_overlap_for(
            Path::new("/home/alice/Übersicht/Data"),
            Path::new("/home/alice/übersicht/data/sub"),
            TargetOs::Linux,
        ));
    }

    #[cfg(unix)]
    #[test]
    fn paths_overlap_for_catches_symlink_ancestor_with_case_variant_tail() {
        let dir = tempfile::TempDir::new().unwrap();
        let real = dir.path().join("real");
        std::fs::create_dir_all(&real).unwrap();
        let link = dir.path().join("link");
        std::os::unix::fs::symlink(&real, &link).unwrap();

        let a = real.join("Escurel").join("Sub");
        let b = link.join("escurel").join("sub").join("deep");
        assert!(paths_overlap_for(&a, &b, TargetOs::MacOs));
        assert!(paths_overlap_for(&a, &b, TargetOs::Windows));
        assert!(!paths_overlap_for(&a, &b, TargetOs::Linux));
    }
}
