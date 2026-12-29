//! `escurel proxy` — inspect, configure, clear, and test outbound proxy & custom CA settings.
//!
//! Proxy passwords are accepted ONLY via `--password-stdin` (never as a CLI argument)
//! and stored exclusively in the OS keychain (`service = "io.escurel.proxy"`,
//! `account = "manual-proxy"`).

use std::io::{self, Read as _};
use std::path::{Path, PathBuf};
use std::time::Instant;

use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand, ValueEnum};
use datazoo_link_node::{HttpClient as _, HttpRequest, HyperlessHttpClient};
use escurel_local::{
    LocalConfig, NetworkProxyMode, NetworkProxySection, validate_network_proxy_section,
    validate_proxy_url_no_userinfo, write_file_atomic,
};
use escurel_net::{
    build_proxy_config, delete_proxy_password, diagnose_proxy, has_proxy_password,
    store_proxy_password, validate_ca_bundle_file,
};
use serde_json::{Value, json};
use zeroize::Zeroizing;

use crate::local;

const DEFAULT_DIAG_TARGET: &str = "https://github.com";

#[derive(Subcommand, Debug)]
pub enum ProxyCmd {
    /// Show the effective outbound proxy configuration and resolved route (never prints secrets).
    Status(ProxyStatusArgs),
    /// Save `[network.proxy]` in `config.toml` (and optional password in the OS keychain).
    Set(ProxySetArgs),
    /// Reset `[network.proxy]` to Automatic and delete any saved proxy password from the keychain.
    Clear,
    /// Resolve and probe connectivity to a target HTTPS URL using the active proxy and CA settings.
    Test(ProxyTestArgs),
}

#[derive(Args, Debug)]
pub struct ProxyStatusArgs {
    /// Target HTTPS URL used to evaluate bypass rules, PAC scripts, and OS proxy resolution.
    #[arg(long)]
    pub url: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum CliProxyMode {
    Automatic,
    Manual,
    #[value(alias = "none")]
    Direct,
}

impl From<CliProxyMode> for NetworkProxyMode {
    fn from(m: CliProxyMode) -> Self {
        match m {
            CliProxyMode::Automatic => NetworkProxyMode::Automatic,
            CliProxyMode::Manual => NetworkProxyMode::Manual,
            CliProxyMode::Direct => NetworkProxyMode::Direct,
        }
    }
}

#[derive(Args, Debug)]
pub struct ProxySetArgs {
    /// Outbound proxy mode (`automatic`, `manual`, or `direct` / `none`).
    #[arg(long, value_enum)]
    pub mode: CliProxyMode,
    /// Manual proxy URL (`http://host:port` or `host:port`, no userinfo). Required for `manual`.
    #[arg(long)]
    pub url: Option<String>,
    /// Comma-separated bypass rules (host, `.domain`, `*.domain`, IPv4/IPv6 CIDR, `host:port`).
    #[arg(long)]
    pub no_proxy: Option<String>,
    /// Optional Basic authentication username for manual proxy mode.
    #[arg(long)]
    pub username: Option<String>,
    /// Read the proxy password from stdin and store it in the OS keychain (never passed in argv).
    #[arg(long)]
    pub password_stdin: bool,
    /// Delete any stored proxy password from the OS keychain.
    #[arg(long)]
    pub clear_password: bool,
    /// Optional custom PEM root CA bundle appended on top of OS system roots.
    #[arg(long)]
    pub ca_bundle: Option<PathBuf>,
    /// Clear any previously configured custom CA bundle path.
    #[arg(long)]
    pub clear_ca_bundle: bool,
}

#[derive(Args, Debug)]
pub struct ProxyTestArgs {
    /// Target HTTPS URL to probe (defaults to paired gateway origin or `https://github.com`).
    #[arg(long)]
    pub url: Option<String>,
    /// Per-run timeout in seconds.
    #[arg(long, default_value_t = 15)]
    pub timeout_secs: u64,
}

/// Resolve the default diagnostic target URL (paired gateway origin if present).
pub(crate) fn default_proxy_probe_url(data_dir: &Path) -> String {
    let enr_path = data_dir.join("gateway").join("enrollment.json");
    if let Ok(raw) = std::fs::read_to_string(enr_path)
        && let Ok(val) = serde_json::from_str::<Value>(&raw)
        && let Some(origin) = val.get("gateway_origin").and_then(Value::as_str)
    {
        let trimmed = origin.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    DEFAULT_DIAG_TARGET.to_owned()
}

pub async fn cmd_proxy(cmd: ProxyCmd, cli_config: Option<&Path>) -> Result<Value> {
    let config_path = local::resolve_config_path(cli_config)?;
    let mut cfg = if config_path.exists() {
        local::load_config(&config_path)?
    } else {
        LocalConfig::default()
    };
    let data_dir = local::resolve_data_dir(Some(&cfg))?;

    match cmd {
        ProxyCmd::Status(args) => {
            let section = cfg.network.proxy.as_ref().cloned().unwrap_or_default();
            let target = args
                .url
                .unwrap_or_else(|| default_proxy_probe_url(&data_dir));
            let proxy_cfg = build_proxy_config(&section, None, None)
                .map_err(|e| anyhow::anyhow!("invalid proxy configuration: {e}"))?;
            let (diag, detail) = diagnose_proxy(&proxy_cfg, &target, has_proxy_password())
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            Ok(json!({
                "ok": true,
                "target_url": target,
                "detail": detail,
                "proxy": diag,
            }))
        }
        ProxyCmd::Set(args) => {
            let mut section = cfg.network.proxy.clone().unwrap_or_default();
            let mode: NetworkProxyMode = args.mode.into();
            section.mode = mode;

            match mode {
                NetworkProxyMode::Manual => {
                    if let Some(ref raw_url) = args.url {
                        section.url = Some(
                            validate_proxy_url_no_userinfo(raw_url)
                                .map_err(|e| anyhow::anyhow!("{e}"))?,
                        );
                    }
                }
                NetworkProxyMode::Automatic | NetworkProxyMode::Direct => {
                    if let Some(ref raw_url) = args.url {
                        section.url = Some(
                            validate_proxy_url_no_userinfo(raw_url)
                                .map_err(|e| anyhow::anyhow!("{e}"))?,
                        );
                    } else if mode == NetworkProxyMode::Direct {
                        section.url = None;
                    }
                }
            }

            if let Some(ref np) = args.no_proxy {
                let trimmed = np.trim();
                section.no_proxy = (!trimmed.is_empty()).then(|| trimmed.to_owned());
            }
            if let Some(ref u) = args.username {
                let trimmed = u.trim();
                section.username = (!trimmed.is_empty()).then(|| trimmed.to_owned());
            }
            if args.clear_ca_bundle {
                section.ca_bundle_path = None;
            } else if let Some(ref ca) = args.ca_bundle {
                validate_ca_bundle_file(ca)
                    .map_err(|e| anyhow::anyhow!("invalid CA bundle '{}': {e}", ca.display()))?;
                section.ca_bundle_path = Some(ca.display().to_string());
            }

            validate_network_proxy_section(&section).map_err(|e| anyhow::anyhow!("{e}"))?;

            if args.clear_password {
                delete_proxy_password().map_err(|e| anyhow::anyhow!("{e}"))?;
            }
            if args.password_stdin {
                let mut raw = Zeroizing::new(String::new());
                io::stdin()
                    .read_to_string(&mut raw)
                    .context("read proxy password from stdin")?;
                let trimmed = raw.trim_end_matches(['\r', '\n']);
                if trimmed.is_empty() {
                    bail!("empty proxy password on stdin");
                }
                store_proxy_password(trimmed).map_err(|e| anyhow::anyhow!("{e}"))?;
            }

            cfg.network.proxy = Some(section.clone());
            if let Some(parent) = config_path.parent() {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("create {}", parent.display()))?;
            }
            let rendered = cfg.to_toml_pretty().context("serialize config.toml")?;
            write_file_atomic(&config_path, rendered.as_bytes())
                .with_context(|| format!("write {}", config_path.display()))?;

            let proxy_cfg =
                build_proxy_config(&section, None, None).map_err(|e| anyhow::anyhow!("{e}"))?;
            let target = default_proxy_probe_url(&data_dir);
            let (diag, detail) = diagnose_proxy(&proxy_cfg, &target, has_proxy_password())
                .map_err(|e| anyhow::anyhow!("{e}"))?;
            Ok(json!({
                "ok": true,
                "config_path": config_path.display().to_string(),
                "detail": detail,
                "proxy": diag,
            }))
        }
        ProxyCmd::Clear => {
            cfg.network.proxy = Some(NetworkProxySection::default());
            if config_path.exists() {
                let rendered = cfg.to_toml_pretty().context("serialize config.toml")?;
                write_file_atomic(&config_path, rendered.as_bytes())
                    .with_context(|| format!("write {}", config_path.display()))?;
            }
            match delete_proxy_password() {
                Ok(removed_pw) => Ok(json!({
                    "ok": true,
                    "mode": "automatic",
                    "password_removed": removed_pw,
                })),
                Err(e) => Ok(json!({
                    "ok": false,
                    "mode": "automatic",
                    "password_removed": false,
                    "error": e.to_string(),
                })),
            }
        }
        ProxyCmd::Test(args) => {
            let section = cfg.network.proxy.as_ref().cloned().unwrap_or_default();
            let target = args
                .url
                .unwrap_or_else(|| default_proxy_probe_url(&data_dir));
            let proxy_cfg = build_proxy_config(&section, None, None)
                .map_err(|e| anyhow::anyhow!("invalid proxy configuration: {e}"))?;
            let (diag, detail) = diagnose_proxy(&proxy_cfg, &target, has_proxy_password())
                .map_err(|e| anyhow::anyhow!("{e}"))?;

            let client = HyperlessHttpClient::new(&proxy_cfg, true);
            let req = HttpRequest {
                method: "GET".to_owned(),
                url: target.clone(),
                headers: Default::default(),
                body: Vec::new(),
                timeout_ms: args.timeout_secs.max(1) * 1000,
                ca_bundle_path: proxy_cfg.ca_bundle_path.clone(),
            };
            let start = Instant::now();
            match client.send(&req).await {
                Ok(resp) => Ok(json!({
                    "ok": true,
                    "target_url": target,
                    "http_status": resp.status,
                    "latency_ms": start.elapsed().as_millis() as u64,
                    "detail": detail,
                    "proxy": diag,
                })),
                Err(e) => Ok(json!({
                    "ok": false,
                    "target_url": target,
                    "latency_ms": start.elapsed().as_millis() as u64,
                    "error_code": e.code.as_str(),
                    "error": e.message,
                    "detail": detail,
                    "proxy": diag,
                })),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::local::{DoctorArgs, cmd_doctor};

    #[tokio::test]
    async fn doctor_emits_network_proxy_check_without_credentials() {
        let dir = tempfile::TempDir::new().unwrap();
        let cfg_path = dir.path().join("config.toml");
        let data_dir = dir.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        std::fs::write(
            &cfg_path,
            format!(
                "[server]\nmode = \"local\"\ndata_dir = {:?}\n\n[network.proxy]\nmode = \"manual\"\nurl = \"http://proxy.corp.local:8080\"\nusername = \"corp-user\"\n\n[workspaces.personal]\npack = \"personal-kb\"\n",
                data_dir.display().to_string()
            ),
        )
        .unwrap();

        let report = cmd_doctor(DoctorArgs { server_bin: None }, Some(&cfg_path))
            .await
            .expect("doctor runs");
        let checks = report["checks"].as_array().expect("checks array");
        let np = checks
            .iter()
            .find(|c| c["name"] == "network_proxy")
            .expect("network_proxy check present");
        assert_eq!(np["ok"], true);
        assert_eq!(np["proxy"]["mode"], "manual");
        assert_eq!(np["proxy"]["source"], "explicit_manual");
        assert_eq!(np["proxy"]["endpoint"], "proxy.corp.local:8080");
        let text = serde_json::to_string(np).unwrap();
        assert!(!text.contains("corp-user"));
    }
}
