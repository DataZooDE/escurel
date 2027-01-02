//! OS path resolution, tilde expansion, atomic file replacement, and loopback TCP helpers.

use std::net::{IpAddr, SocketAddr, TcpStream};
use std::path::{Path, PathBuf};
use std::time::Duration;

use super::types::{DaemonStatus, EnvLookup, ProcessEnv, TargetOs, non_empty_env};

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

pub(super) fn paths_overlap(a: &Path, b: &Path) -> bool {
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
pub(super) fn replace_file_atomic_fallback(src: &Path, dst: &Path) -> std::io::Result<()> {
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

pub(super) fn replace_file_atomic(src: &Path, dst: &Path) -> std::io::Result<()> {
    #[cfg(unix)]
    {
        std::fs::rename(src, dst)
    }
    #[cfg(not(unix))]
    {
        replace_file_atomic_fallback(src, dst)
    }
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

pub(super) fn parse_loopback_http_host_port(url: &str) -> Option<(String, u16)> {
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

pub(super) fn connect_first_loopback(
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
