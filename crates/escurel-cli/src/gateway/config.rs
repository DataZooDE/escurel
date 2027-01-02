//! Shared gateway configuration, state file paths, workspace/proxy resolution, and process helpers.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use clap::ValueEnum;
use datazoo_link_core::is_valid_workspace_id;
use datazoo_link_node::ProxyConfig;
use escurel_link_adapter::ApprovalMode;
use escurel_local::{create_dir_0700, write_secret_0600};
use serde::{Deserialize, Serialize};

use crate::local;

const GATEWAY_SUBDIR: &str = "gateway";
const ENROLLMENT_FILE: &str = "enrollment.json";
const REPLAY_FILE: &str = "replay.json";
const CONFIG_FILE: &str = "config.json";
const HPKE_KEY_FILE: &str = "hpke_key.json";
const PENDING_FILE: &str = "pending.json";
const SENDER_DEVICES_FILE: &str = "sender_devices.json";
const LINK_PID_FILE: &str = "link.pid";
const LINK_LOCK_FILE: &str = "link.lock";
const INGEST_SUBDIR: &str = "ingest";
const DROPS_SUBDIR: &str = "drops";
const REVOCATIONS_FILE: &str = "revocations.json";
const DROP_LEDGER_FILE: &str = "drop_ledger.json";

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum CliApprovalMode {
    SoloConfirm,
    TeamFourEyes,
}

impl From<CliApprovalMode> for ApprovalMode {
    fn from(m: CliApprovalMode) -> Self {
        match m {
            CliApprovalMode::SoloConfirm => ApprovalMode::SoloConfirm,
            CliApprovalMode::TeamFourEyes => ApprovalMode::TeamFourEyes,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub(super) struct GatewayConfigFile {
    pub(super) allowed_workspaces: Vec<String>,
    pub(super) approval_mode: CliApprovalMode,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) ca_bundle_path: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) proxy_url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) hpke_enc_kid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) hpke_public_key_b64url: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) hpke_alg: Option<String>,
    #[serde(default)]
    pub(super) allow_insecure_loopback: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) last_connected_unix: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(super) last_drain_unix: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) struct PendingSasFile {
    pub(super) pairing_id: String,
    pub(super) gateway_origin: String,
    pub(super) tenant_id: String,
    pub(super) org_name: String,
    pub(super) admin_display: String,
    pub(super) sas: String,
    pub(super) trust_root_thumbprint: String,
    pub(super) mutual_hmac_verified: bool,
    pub(super) created_unix: i64,
}

pub(super) struct GatewayPaths {
    pub(super) root: PathBuf,
}

impl GatewayPaths {
    pub(super) fn new(data_dir: &Path) -> Self {
        Self {
            root: data_dir.join(GATEWAY_SUBDIR),
        }
    }
    pub(super) fn enrollment(&self) -> PathBuf {
        self.root.join(ENROLLMENT_FILE)
    }
    pub(super) fn replay(&self) -> PathBuf {
        self.root.join(REPLAY_FILE)
    }
    pub(super) fn config(&self) -> PathBuf {
        self.root.join(CONFIG_FILE)
    }
    pub(super) fn hpke_key(&self) -> PathBuf {
        self.root.join(HPKE_KEY_FILE)
    }
    pub(super) fn pending(&self) -> PathBuf {
        self.root.join(PENDING_FILE)
    }
    pub(super) fn sender_devices(&self) -> PathBuf {
        self.root.join(SENDER_DEVICES_FILE)
    }
    pub(super) fn link_pid(&self) -> PathBuf {
        self.root.join(LINK_PID_FILE)
    }
    pub(super) fn link_lock(&self) -> PathBuf {
        self.root.join(LINK_LOCK_FILE)
    }
    pub(super) fn ingest_dir(&self) -> PathBuf {
        self.root.join(INGEST_SUBDIR)
    }
    pub(super) fn drops_dir(&self) -> PathBuf {
        self.root.join(DROPS_SUBDIR)
    }
    pub(super) fn revocations(&self) -> PathBuf {
        self.drops_dir().join(REVOCATIONS_FILE)
    }
    pub(super) fn drop_ledger(&self) -> PathBuf {
        self.drops_dir().join(DROP_LEDGER_FILE)
    }
}

pub(super) fn now_unix_s() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_secs()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

pub(super) fn write_json_0600<T: Serialize>(path: &Path, value: &T) -> Result<()> {
    if let Some(parent) = path.parent() {
        create_dir_0700(parent).with_context(|| format!("create {}", parent.display()))?;
    }
    let body = serde_json::to_string_pretty(value)?;
    write_secret_0600(path, &body).with_context(|| format!("write {}", path.display()))?;
    Ok(())
}

pub(super) fn read_json_opt<T: for<'de> Deserialize<'de>>(path: &Path) -> Result<Option<T>> {
    if !path.exists() {
        return Ok(None);
    }
    let raw = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    let val = serde_json::from_str(&raw).with_context(|| format!("parse {}", path.display()))?;
    Ok(Some(val))
}

/// Fail-closed workspace resolution: when `--allow-workspace` is omitted, exposes ONLY the
/// single default/specified workspace (never silently grants every configured workspace).
pub(super) fn resolve_workspaces(
    explicit: &[String],
    cli_workspace: Option<&str>,
    cfg: Option<&local::LocalConfig>,
) -> Result<Vec<String>> {
    let mut out = BTreeSet::new();
    for ws in explicit {
        let trimmed = ws.trim();
        if !is_valid_workspace_id(trimmed) {
            bail!("invalid workspace name: {trimmed:?}");
        }
        out.insert(trimmed.to_owned());
    }
    if out.is_empty() {
        if let Some(ws) = cli_workspace.map(str::trim).filter(|s| !s.is_empty()) {
            if !is_valid_workspace_id(ws) {
                bail!("invalid workspace name: {ws:?}");
            }
            out.insert(ws.to_owned());
        } else if let Some(c) = cfg {
            if let Some(ref def) = c.server.default_workspace
                && is_valid_workspace_id(def)
            {
                out.insert(def.clone());
            } else if c.workspaces.contains_key("personal") {
                out.insert("personal".to_owned());
            } else if let Some(first) = c.workspaces.keys().next()
                && is_valid_workspace_id(first)
            {
                out.insert(first.clone());
            }
        }
    }
    if out.is_empty() {
        out.insert("personal".to_owned());
    }
    Ok(out.into_iter().collect())
}

pub(super) fn resolve_link_workspaces(
    explicit: &[String],
    cli_workspace: Option<&str>,
    gw_cfg: &GatewayConfigFile,
    cfg: Option<&local::LocalConfig>,
) -> Result<Vec<String>> {
    if explicit.is_empty() && cli_workspace.is_none() && !gw_cfg.allowed_workspaces.is_empty() {
        resolve_workspaces(&gw_cfg.allowed_workspaces, None, None)
    } else {
        resolve_workspaces(explicit, cli_workspace, cfg)
    }
}

/// Resolve the effective outbound [`ProxyConfig`] for gateway commands.
///
/// Precedence: CLI `--proxy` > `gateway/config.json` `proxy_url` > `[network.proxy]` in
/// `config.toml` > `ProxyMode::Automatic` (`HTTPS_PROXY`/`NO_PROXY` -> OS system proxy -> direct).
/// Omitting `--proxy` never disables proxy resolution!
pub(super) fn resolve_gateway_proxy_config(
    cli_proxy: Option<&str>,
    gw_cfg_proxy: Option<&str>,
    ca_bundle: Option<&Path>,
    local_cfg: Option<&local::LocalConfig>,
) -> Result<ProxyConfig> {
    let default_section = escurel_local::NetworkProxySection::default();
    let section = local_cfg
        .and_then(|c| c.network.proxy.as_ref())
        .unwrap_or(&default_section);
    let override_proxy = cli_proxy
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| gw_cfg_proxy.map(str::trim).filter(|s| !s.is_empty()));
    escurel_net::build_proxy_config(section, override_proxy, ca_bundle)
        .map_err(|e| anyhow::anyhow!("invalid proxy configuration: {e}"))
}

/// Validate a `--proxy` string before persisting to `gateway/config.json` (never stores userinfo).
pub(super) fn sanitize_persistable_proxy(raw: Option<String>) -> Result<Option<String>> {
    let Some(s) = raw else {
        return Ok(None);
    };
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    let lower = trimmed.to_ascii_lowercase();
    if matches!(lower.as_str(), "direct" | "none" | "automatic" | "auto") {
        return Ok(Some(if lower == "none" {
            "direct".to_owned()
        } else if lower == "auto" {
            "automatic".to_owned()
        } else {
            lower
        }));
    }
    escurel_net::validate_persistable_proxy_url(trimmed)
        .map(Some)
        .map_err(|e| anyhow::anyhow!("{e}"))
}

pub(super) fn is_reserved_identity(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    matches!(lower.as_str(), "owner" | "anonymous" | "admin" | "public")
        || lower.starts_with("escurel:")
        || lower.starts_with("companion:")
        || lower.starts_with("agent:")
        || lower.starts_with("group:")
}

pub(super) fn pid_is_alive(pid: u32) -> bool {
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
        let needle = format!(",\"{pid}\",");
        std::process::Command::new("tasklist")
            .args(["/FI", &filter, "/NH", "/FO", "CSV"])
            .stderr(std::process::Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .is_ok_and(|out| {
                out.status.success() && String::from_utf8_lossy(&out.stdout).contains(&needle)
            })
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = pid;
        false
    }
}

pub(super) fn stop_running_link(pid_file: &Path) -> bool {
    let Ok(raw) = std::fs::read_to_string(pid_file) else {
        return false;
    };
    let Ok(pid) = raw.trim().parse::<u32>() else {
        let _ = std::fs::remove_file(pid_file);
        return false;
    };
    if !pid_is_alive(pid) {
        let _ = std::fs::remove_file(pid_file);
        return false;
    }
    #[cfg(unix)]
    {
        let _ = std::process::Command::new("kill")
            .args(["-TERM", &pid.to_string()])
            .status();
        for _ in 0..20 {
            if !pid_is_alive(pid) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let _ = std::process::Command::new("taskkill")
            .args(["/PID", &pid.to_string(), "/T", "/F"])
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .creation_flags(CREATE_NO_WINDOW)
            .status();
        for _ in 0..20 {
            if !pid_is_alive(pid) {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
    #[cfg(not(any(unix, windows)))]
    {
        let _ = pid;
    }
    let _ = std::fs::remove_file(pid_file);
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_workspace_honors_config_default_and_is_single() {
        let mut cfg = local::LocalConfig::default();
        cfg.workspaces
            .insert("alpha".to_owned(), Default::default());
        cfg.workspaces
            .insert("team-ops".to_owned(), Default::default());
        cfg.server.default_workspace = Some("team-ops".to_owned());
        assert_eq!(
            resolve_workspaces(&[], None, Some(&cfg)).unwrap(),
            vec!["team-ops".to_owned()]
        );
        assert_eq!(
            resolve_workspaces(&["alpha".to_owned()], None, Some(&cfg)).unwrap(),
            vec!["alpha".to_owned()]
        );
    }

    #[test]
    fn omitting_proxy_uses_automatic_mode_and_userinfo_is_rejected() {
        let cfg = resolve_gateway_proxy_config(None, None, None, None).expect("default proxy cfg");
        assert_eq!(cfg.mode, datazoo_link_node::ProxyMode::Automatic);
        assert!(cfg.manual_url.is_none());

        let direct =
            resolve_gateway_proxy_config(Some("none"), None, None, None).expect("direct mode");
        assert_eq!(direct.mode, datazoo_link_node::ProxyMode::Direct);

        let err = sanitize_persistable_proxy(Some("http://alice:hunter2@proxy:8080".to_owned()))
            .expect_err("must refuse persisting userinfo");
        assert!(!err.to_string().contains("hunter2"));
        assert_eq!(
            sanitize_persistable_proxy(Some("none".to_owned())).unwrap(),
            Some("direct".to_owned())
        );
        assert_eq!(
            sanitize_persistable_proxy(Some("http://proxy.corp:8080".to_owned())).unwrap(),
            Some("http://proxy.corp:8080".to_owned())
        );
    }
}
