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

/// Return `true` if `a` and `b` are identical or one is an ancestor of the other.
#[must_use]
pub fn paths_overlap(a: &Path, b: &Path) -> bool {
    let na = normalize_for_overlap(a);
    let nb = normalize_for_overlap(b);
    na.starts_with(&nb) || nb.starts_with(&na)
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
}
