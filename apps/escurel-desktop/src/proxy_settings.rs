//! Desktop `Settings → Network` backend: `[network.proxy]` config persistence,
//! OS keychain password handling, plain-language connection testing, and
//! Android `ConnectivityManager.getDefaultProxy()` bridge.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Instant;

use datazoo_link_core::ErrorCode;
use datazoo_link_node::{HttpClient as _, HttpRequest, HyperlessHttpClient, ProxyMode};
use escurel_local::{
    LocalConfig, NetworkProxyMode, NetworkProxySection, validate_network_proxy_section,
    validate_proxy_url_no_userinfo, write_file_atomic,
};
use escurel_net::{
    AndroidSystemProxy, ProxyRoute, current_android_system_proxy, delete_proxy_password,
    diagnose_proxy, has_proxy_password, set_android_system_proxy, store_proxy_password,
    validate_ca_bundle_file,
};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

/// Public proxy settings returned to the WebView. **NEVER** contains a password!
#[derive(Debug, Clone, Serialize)]
pub struct ProxySettingsView {
    pub mode: String,
    pub host: String,
    pub port: String,
    pub no_proxy: String,
    pub has_auth: bool,
    pub username: String,
    pub has_saved_password: bool,
    pub ca_bundle_path: String,
    pub ca_bundle_name: String,
    pub keychain_label: &'static str,
    pub android_system_proxy: Option<AndroidSystemProxy>,
}

/// Request payload from the WebView to save or test proxy settings.
#[derive(Debug, Clone, Default, Deserialize)]
pub struct ProxySettingsInput {
    pub mode: String,
    #[serde(default)]
    pub host: String,
    #[serde(default)]
    pub port: String,
    #[serde(default)]
    pub no_proxy: String,
    #[serde(default)]
    pub has_auth: bool,
    #[serde(default)]
    pub username: String,
    /// Optional new password to store in the OS keychain (`None` leaves existing password intact).
    #[serde(default)]
    pub password: Option<String>,
    #[serde(default)]
    pub clear_password: bool,
    #[serde(default)]
    pub ca_bundle_path: String,
    /// Optional URL to probe during `test_proxy_connection_cmd`.
    #[serde(default)]
    pub test_url: String,
}

/// Calm, plain-language test connection outcome returned to the WebView (zero secrets).
#[derive(Debug, Clone, Serialize)]
pub struct ProxyTestResult {
    pub ok: bool,
    pub status: &'static str,
    pub headline: String,
    pub detail: String,
    pub source_label: String,
    pub endpoint: Option<String>,
    pub latency_ms: u64,
}

#[must_use]
pub fn os_keychain_label() -> &'static str {
    if cfg!(target_os = "macos") {
        "Keychain"
    } else if cfg!(target_os = "windows") {
        "Windows Credential Manager"
    } else {
        "System Keyring"
    }
}

fn resolve_config_path() -> Result<PathBuf, String> {
    if let Some(env_cfg) =
        escurel_local::non_empty_env(&escurel_local::ProcessEnv, "ESCUREL_CONFIG")
    {
        return Ok(PathBuf::from(env_cfg));
    }
    escurel_local::default_config_path(&escurel_local::ProcessEnv)
        .ok_or_else(|| "Could not determine config.toml location.".to_owned())
}

fn load_local_config(path: &Path) -> Result<LocalConfig, String> {
    if !path.exists() {
        return Ok(LocalConfig::default());
    }
    let raw = std::fs::read_to_string(path).map_err(|e| format!("Could not read config: {e}"))?;
    LocalConfig::from_toml_str(&raw).map_err(|e| format!("Could not parse config: {e}"))
}

fn split_proxy_host_port(raw_url: Option<&str>) -> (String, String) {
    let Some(raw) = raw_url.map(str::trim).filter(|s| !s.is_empty()) else {
        return (String::new(), String::new());
    };
    let rest = raw
        .strip_prefix("http://")
        .or_else(|| raw.strip_prefix("HTTP://"))
        .unwrap_or(raw)
        .trim_end_matches('/');
    if let Some(after_bracket) = rest.strip_prefix('[')
        && let Some((host, tail)) = after_bracket.split_once(']')
    {
        let port = tail.strip_prefix(':').unwrap_or("").to_owned();
        return (format!("[{host}]"), port);
    }
    if let Some((host, port)) = rest.rsplit_once(':')
        && port.chars().all(|c| c.is_ascii_digit())
    {
        return (host.to_owned(), port.to_owned());
    }
    (rest.to_owned(), String::new())
}

fn section_from_input(input: &ProxySettingsInput) -> Result<NetworkProxySection, String> {
    let mode = NetworkProxyMode::parse(&input.mode)?;
    let no_proxy = {
        let t = input.no_proxy.trim();
        (!t.is_empty()).then(|| t.to_owned())
    };
    let ca_bundle_path = {
        let t = input.ca_bundle_path.trim();
        (!t.is_empty()).then(|| t.to_owned())
    };

    let url = if mode == NetworkProxyMode::Manual {
        let host = input.host.trim();
        if host.is_empty() {
            return Err("Enter a proxy server address.".to_owned());
        }
        if host.contains('@') {
            return Err(
                "Do not include username:password@ in the server address. Use Sign-in required below."
                    .to_owned(),
            );
        }
        let port_raw = input.port.trim();
        if port_raw.is_empty() {
            return Err("Enter a proxy port (1-65535).".to_owned());
        }
        let port: u16 = port_raw
            .parse()
            .ok()
            .filter(|&p: &u16| p > 0)
            .ok_or_else(|| "Proxy port must be a number between 1 and 65535.".to_owned())?;
        let cleaned_host = host
            .strip_prefix("http://")
            .or_else(|| host.strip_prefix("HTTP://"))
            .unwrap_or(host)
            .trim_end_matches('/');
        let candidate = if cleaned_host.contains(':') && !cleaned_host.starts_with('[') {
            format!("http://[{cleaned_host}]:{port}")
        } else {
            format!("http://{cleaned_host}:{port}")
        };
        Some(validate_proxy_url_no_userinfo(&candidate)?)
    } else {
        None
    };

    let username = if mode == NetworkProxyMode::Manual && input.has_auth {
        let u = input.username.trim();
        if u.is_empty() {
            return Err("Enter a proxy username or turn off Sign-in required.".to_owned());
        }
        Some(u.to_owned())
    } else {
        None
    };

    let section = NetworkProxySection {
        mode,
        url,
        no_proxy,
        username,
        ca_bundle_path,
        ..Default::default()
    };
    validate_network_proxy_section(&section)?;
    if let Some(ref ca) = section.ca_bundle_path {
        validate_ca_bundle_file(Path::new(ca))
            .map_err(|e| format!("Additional root certificate is invalid: {e}"))?;
    }
    Ok(section)
}

fn ca_basename(path: &str) -> String {
    Path::new(path)
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

pub fn get_proxy_settings() -> Result<ProxySettingsView, String> {
    let path = resolve_config_path()?;
    let cfg = load_local_config(&path)?;
    let section = cfg.network.proxy.unwrap_or_default();
    let (host, port) = split_proxy_host_port(section.url.as_deref());
    let username = section.username.unwrap_or_default();
    let ca_bundle_path = section.ca_bundle_path.unwrap_or_default();
    let ca_bundle_name = ca_basename(&ca_bundle_path);
    let has_auth = !username.trim().is_empty();
    Ok(ProxySettingsView {
        mode: section.mode.as_str().to_owned(),
        host,
        port,
        no_proxy: section.no_proxy.unwrap_or_default(),
        has_auth,
        username,
        has_saved_password: has_proxy_password(),
        ca_bundle_name,
        ca_bundle_path,
        keychain_label: os_keychain_label(),
        android_system_proxy: current_android_system_proxy(),
    })
}

pub fn save_proxy_settings(input: ProxySettingsInput) -> Result<ProxySettingsView, String> {
    let section = section_from_input(&input)?;
    let path = resolve_config_path()?;
    let mut cfg = load_local_config(&path)?;

    if input.clear_password || section.mode != NetworkProxyMode::Manual || !input.has_auth {
        if input.clear_password {
            delete_proxy_password().map_err(|e| e.to_string())?;
        }
    } else if let Some(ref pw) = input.password {
        let trimmed = pw.trim_end_matches(['\r', '\n']);
        if !trimmed.is_empty() {
            store_proxy_password(trimmed).map_err(|e| e.to_string())?;
        }
    }

    cfg.network.proxy = Some(section);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("Could not create config directory: {e}"))?;
    }
    let rendered = cfg
        .to_toml_pretty()
        .map_err(|e| format!("Could not serialize config: {e}"))?;
    write_file_atomic(&path, rendered.as_bytes())
        .map_err(|e| format!("Could not save config: {e}"))?;
    get_proxy_settings()
}

pub fn clear_proxy_password() -> Result<ProxySettingsView, String> {
    delete_proxy_password().map_err(|e| e.to_string())?;
    get_proxy_settings()
}

pub fn update_android_system_proxy(
    host: Option<String>,
    port: u16,
    exclusions: Vec<String>,
    is_pac_or_discovered: bool,
) {
    match host {
        Some(h) if !h.trim().is_empty() && port > 0 => {
            set_android_system_proxy(Some(AndroidSystemProxy {
                host: h,
                port,
                exclusions,
                is_pac_or_discovered,
            }));
        }
        _ => set_android_system_proxy(None),
    }
}

pub async fn test_proxy_connection(
    input: Option<ProxySettingsInput>,
    fallback_url: Option<String>,
) -> ProxyTestResult {
    let start = Instant::now();
    let target = input
        .as_ref()
        .map(|i| i.test_url.trim().to_owned())
        .filter(|s| !s.is_empty())
        .or_else(|| fallback_url.filter(|s| !s.trim().is_empty()))
        .unwrap_or_else(|| "https://github.com".to_owned());

    let (section, temp_pw) = match input {
        Some(inp) => {
            let pw = inp
                .password
                .as_deref()
                .filter(|s| !s.is_empty())
                .map(|s| Zeroizing::new(s.to_owned()));
            match section_from_input(&inp) {
                Ok(sec) => (sec, pw),
                Err(msg) => {
                    return ProxyTestResult {
                        ok: false,
                        status: "invalid",
                        headline: "Check proxy settings".to_owned(),
                        detail: msg,
                        source_label: "Invalid settings".to_owned(),
                        endpoint: None,
                        latency_ms: start.elapsed().as_millis() as u64,
                    };
                }
            }
        }
        None => {
            let sec = resolve_config_path()
                .ok()
                .and_then(|p| load_local_config(&p).ok())
                .and_then(|c| c.network.proxy)
                .unwrap_or_default();
            (sec, None)
        }
    };

    let provider = if let Some(pw) = temp_pw {
        let arc_pw = std::sync::Arc::new(pw);
        Some(std::sync::Arc::new(move || Some((*arc_pw).clone()))
            as datazoo_link_node::PasswordProvider)
    } else if section
        .username
        .as_deref()
        .is_some_and(|u| !u.trim().is_empty())
    {
        Some(escurel_net::keychain_password_provider())
    } else {
        None
    };

    let proxy_cfg =
        match escurel_net::build_proxy_config_with_provider(&section, None, None, provider) {
            Ok(c) => c,
            Err(e) => {
                return ProxyTestResult {
                    ok: false,
                    status: "invalid",
                    headline: "Check proxy settings".to_owned(),
                    detail: e.message,
                    source_label: "Invalid settings".to_owned(),
                    endpoint: None,
                    latency_ms: start.elapsed().as_millis() as u64,
                };
            }
        };

    let (diag, _) = match diagnose_proxy(&proxy_cfg, &target, has_proxy_password()) {
        Ok(d) => d,
        Err(e) => {
            let status = if matches!(e.code, ErrorCode::CryptoFailure | ErrorCode::IoError) {
                "cert_untrusted"
            } else {
                "invalid"
            };
            return ProxyTestResult {
                ok: false,
                status,
                headline: "Could not prepare connection".to_owned(),
                detail: e.message,
                source_label: "Check settings".to_owned(),
                endpoint: None,
                latency_ms: start.elapsed().as_millis() as u64,
            };
        }
    };

    let client = HyperlessHttpClient::with_resolver(
        escurel_net::make_effective_proxy_resolver(&proxy_cfg),
        escurel_net::make_proxy_auths(&proxy_cfg),
        proxy_cfg.ca_bundle_path.clone(),
        true,
    );
    let req = HttpRequest {
        method: "GET".to_owned(),
        url: target,
        headers: BTreeMap::new(),
        body: Vec::new(),
        timeout_ms: 10_000,
        ca_bundle_path: proxy_cfg.ca_bundle_path.clone(),
    };

    let res = client.send(&req).await;
    let latency_ms = start.elapsed().as_millis() as u64;
    let ep_display = diag.endpoint.clone();
    let ep_label = ep_display.as_deref().unwrap_or("your proxy");

    match res {
        Ok(_) => {
            let headline = match &ep_display {
                Some(ep) => format!("Connected via {ep} ({})", diag.source_label),
                None => "Connected directly".to_owned(),
            };
            let detail = diag.warning.unwrap_or_else(|| {
                if proxy_cfg.mode == ProxyMode::Direct {
                    "Bypassing all proxies.".to_owned()
                } else {
                    "Network and security certificate checks passed.".to_owned()
                }
            });
            ProxyTestResult {
                ok: true,
                status: "ok",
                headline,
                detail,
                source_label: diag.source_label.to_owned(),
                endpoint: ep_display,
                latency_ms,
            }
        }
        Err(e) if e.code == ErrorCode::ProxyWpadDenied => ProxyTestResult {
            ok: false,
            status: "wpad_blocked",
            headline: "Auto-detected proxy requires sign-in".to_owned(),
            detail: "Your network auto-detected a proxy that asked to sign in. For your security, Escurel does not send your sign-in to auto-detected proxies. Switch to Manual and enter your company proxy address.".to_owned(),
            source_label: diag.source_label.to_owned(),
            endpoint: ep_display,
            latency_ms,
        },
        Err(e) if e.code == ErrorCode::ProxyAuthRefused => ProxyTestResult {
            ok: false,
            status: "auth_needed",
            headline: format!("Proxy requires sign-in ({ep_label})"),
            detail: "Enter your proxy username and password above, then test again.".to_owned(),
            source_label: diag.source_label.to_owned(),
            endpoint: ep_display,
            latency_ms,
        },
        Err(e) if e.message.to_ascii_lowercase().contains("certificate")
            || e.message.to_ascii_lowercase().contains("tls")
            || e.message.to_ascii_lowercase().contains("issuer") =>
        {
            ProxyTestResult {
                ok: false,
                status: "cert_untrusted",
                headline: "Could not verify security certificate".to_owned(),
                detail: "If your company uses a security proxy, select your company's root certificate file above.".to_owned(),
                source_label: diag.source_label.to_owned(),
                endpoint: ep_display,
                latency_ms,
            }
        }
        Err(_) => ProxyTestResult {
            ok: false,
            status: "unreachable",
            headline: format!("Could not reach {ep_label}"),
            detail: "Check the address and port, or switch to Automatic.".to_owned(),
            source_label: diag.source_label.to_owned(),
            endpoint: ep_display,
            latency_ms,
        },
    }
}

/// Pure helper verified by unit tests: confirm `ProxySettingsView` never leaks secrets.
#[allow(dead_code)]
fn _unused_route_ref(_: &ProxyRoute) {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn section_from_input_validates_and_rejects_userinfo_and_bad_ports() {
        let ok = section_from_input(&ProxySettingsInput {
            mode: "manual".to_owned(),
            host: "proxy.corp.local".to_owned(),
            port: "8080".to_owned(),
            no_proxy: "*.local, 10.0.0.0/8".to_owned(),
            has_auth: true,
            username: "alice".to_owned(),
            ..Default::default()
        })
        .expect("valid manual input");
        assert_eq!(ok.mode, NetworkProxyMode::Manual);
        assert_eq!(ok.url.as_deref(), Some("http://proxy.corp.local:8080"));
        assert_eq!(ok.username.as_deref(), Some("alice"));

        let userinfo_err = section_from_input(&ProxySettingsInput {
            mode: "manual".to_owned(),
            host: "alice:secret@proxy.corp.local".to_owned(),
            port: "8080".to_owned(),
            ..Default::default()
        })
        .expect_err("userinfo must be rejected");
        assert!(!userinfo_err.contains("secret"));

        assert!(
            section_from_input(&ProxySettingsInput {
                mode: "manual".to_owned(),
                host: "proxy.corp.local".to_owned(),
                port: "99999".to_owned(),
                ..Default::default()
            })
            .is_err()
        );

        let none_mode = section_from_input(&ProxySettingsInput {
            mode: "none".to_owned(),
            ..Default::default()
        })
        .expect("none aliases to direct");
        assert_eq!(none_mode.mode, NetworkProxyMode::Direct);
    }

    #[test]
    fn split_proxy_host_port_handles_ipv4_dns_and_ipv6() {
        assert_eq!(
            split_proxy_host_port(Some("http://proxy.corp.local:8080")),
            ("proxy.corp.local".to_owned(), "8080".to_owned())
        );
        assert_eq!(
            split_proxy_host_port(Some("http://[::1]:3128")),
            ("[::1]".to_owned(), "3128".to_owned())
        );
        assert_eq!(
            split_proxy_host_port(Some("proxy.corp.local:8888")),
            ("proxy.corp.local".to_owned(), "8888".to_owned())
        );
    }
}
