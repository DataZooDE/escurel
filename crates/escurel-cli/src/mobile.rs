//! Mobile companion device pairing (`escurel mobile pair | status | unpair`).
//!
//! Generates revocable SHA-256-hashed companion tokens stored in
//! `<data_dir>/companion-tokens.json` (`0600`), detects Tailscale MagicDNS /
//! Serve status, and renders self-contained SVG + terminal ASCII QR codes
//! purely in Rust with zero external network calls.

use std::path::Path;
use std::process::Command;

use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand};
use escurel_local::{
    CompanionTokenStore, DEFAULT_PAIRING_CODE_TTL_SECS, LocalConfig, LockState, PairingCodeStore,
    companion_token_store_path, inspect_lock, pairing_code_store_path, process_non_empty_env,
};
use serde_json::{Value, json};

use crate::local;

#[derive(Subcommand, Debug)]
pub enum MobileCmd {
    /// Issue a revocable companion token and render a pairing URI + local QR code.
    Pair(PairArgs),
    /// Show paired mobile devices (without tokens or hashes) and Tailscale Serve status.
    Status,
    /// Revoke one or all paired mobile companion tokens immediately.
    Unpair(UnpairArgs),
}

#[derive(Args, Debug)]
pub struct PairArgs {
    /// Override the gateway URL (`https://` required for remote hosts; `http://` only for loopback).
    #[arg(long)]
    pub url: Option<String>,
    /// Human-readable device label.
    #[arg(long, default_value = "mobile")]
    pub label: String,
}

#[derive(Args, Debug)]
pub struct UnpairArgs {
    /// Companion token ID to revoke.
    pub id: Option<String>,
    /// Revoke all paired companion tokens.
    #[arg(long)]
    pub all: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TailscaleInfo {
    pub detected: bool,
    pub dns_name: Option<String>,
    pub serve_active: bool,
    pub serve_hint: String,
}

impl TailscaleInfo {
    fn from_parts(dns_name: Option<String>, serve_active: bool, local_port: u16) -> Self {
        let detected = dns_name.is_some();
        Self {
            detected,
            dns_name,
            serve_active,
            serve_hint: format!("tailscale serve --https=443 http://127.0.0.1:{local_port}"),
        }
    }

    fn https_url(&self) -> Option<String> {
        self.dns_name.as_deref().map(|h| format!("https://{h}"))
    }
}

pub fn cmd_mobile(
    cmd: MobileCmd,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
    json_output: bool,
) -> Result<()> {
    let cfg_path = local::resolve_config_path(cli_config).ok();
    let cfg = cfg_path
        .as_deref()
        .filter(|p| p.exists())
        .and_then(|p| local::load_config(p).ok());
    let data_dir = local::resolve_data_dir(cfg.as_ref())?;
    let local_token_file = process_non_empty_env("ESCUREL_LOCAL_TOKEN_FILE")
        .or_else(|| cfg.as_ref().and_then(|c| c.auth.local_token_file.clone()))
        .map(|p| local::expand_tilde_path(&p));
    let store = CompanionTokenStore::new(companion_token_store_path(
        local_token_file.as_deref(),
        &data_dir,
    ));
    let pairing_store = PairingCodeStore::new(pairing_code_store_path(
        local_token_file.as_deref(),
        &data_dir,
    ));
    let local_port = resolve_local_port(cfg.as_ref(), &data_dir);
    let tailscale = detect_tailscale(local_port);

    match cmd {
        MobileCmd::Pair(args) => {
            let workspace = resolve_workspace(cli_workspace, cfg.as_ref());
            let (value, qr_ascii) =
                pair_with_store(&pairing_store, &args, &workspace, local_port, &tailscale)?;
            if json_output {
                println!("{}", serde_json::to_string_pretty(&value)?);
            } else {
                print_pair_human(&value, &qr_ascii);
            }
        }
        MobileCmd::Status => {
            let value = status_with_store(&store, &tailscale)?;
            if json_output {
                println!("{}", serde_json::to_string_pretty(&value)?);
            } else {
                print_status_human(&value);
            }
        }
        MobileCmd::Unpair(args) => {
            let value = unpair_with_stores(&store, Some(&pairing_store), &args)?;
            if json_output {
                println!("{}", serde_json::to_string_pretty(&value)?);
            } else {
                print_unpair_human(&value);
            }
        }
    }
    Ok(())
}

fn resolve_workspace(cli_workspace: Option<&str>, cfg: Option<&LocalConfig>) -> String {
    if let Some(ws) = cli_workspace.map(str::trim).filter(|s| !s.is_empty()) {
        return ws.to_owned();
    }
    if let Some(ws) = cfg
        .and_then(|c| c.server.default_workspace.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return ws.to_owned();
    }
    if let Some(ws) = cfg.and_then(|c| c.workspaces.keys().next()) {
        return ws.clone();
    }
    "personal".to_owned()
}

fn resolve_local_port(cfg: Option<&LocalConfig>, data_dir: &Path) -> u16 {
    if let Ok(LockState::Running(info)) = inspect_lock(data_dir)
        && let Ok(parsed) = reqwest::Url::parse(&info.url)
        && let Some(port) = parsed.port()
    {
        return port;
    }
    if let Some(listen) = cfg.and_then(|c| c.server.listen_http.as_deref())
        && let Ok(addr) = listen.parse::<std::net::SocketAddr>()
    {
        return addr.port();
    }
    8080
}

pub(crate) fn validate_pairing_url(raw: &str) -> Result<String> {
    if raw.chars().any(char::is_control) {
        bail!("pairing URL must not contain control characters");
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        bail!("pairing URL must not be empty");
    }
    let parsed = reqwest::Url::parse(trimmed).context("invalid pairing URL")?;
    if !parsed.username().is_empty() || parsed.password().is_some() {
        bail!("pairing URL must not include userinfo credentials");
    }
    if parsed.query().is_some() || parsed.fragment().is_some() {
        bail!("pairing URL must not include query parameters or fragments");
    }
    let Some(host) = parsed.host_str().filter(|h| !h.is_empty()) else {
        bail!("pairing URL must include a host");
    };
    match parsed.scheme() {
        "https" => {}
        "http" => {
            if !is_loopback_url_host(host) {
                bail!(
                    "refusing insecure http:// pairing URL for remote host `{host}`; use https:// (Tailscale Serve provides automatic HTTPS)"
                );
            }
        }
        other => bail!(
            "unsupported pairing URL scheme `{other}`; use https:// (or http:// for loopback)"
        ),
    }
    Ok(trimmed.trim_end_matches('/').to_owned())
}

fn is_loopback_url_host(host: &str) -> bool {
    let unbracketed = host.trim_start_matches('[').trim_end_matches(']');
    unbracketed.eq_ignore_ascii_case("localhost")
        || unbracketed == "127.0.0.1"
        || unbracketed == "::1"
}

pub(crate) fn percent_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for byte in input.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(&mut out, "%{byte:02X}");
        }
    }
    out
}

pub(crate) fn build_pair_uri(
    url: &str,
    workspace: &str,
    code: &str,
    label: &str,
    id: &str,
    expires_at_unix: u64,
    owner_key_thumbprint: Option<&str>,
) -> String {
    let mut uri = format!(
        "escurel://pair?url={}&ws={}&code={}&name={}&id={}&exp={expires_at_unix}",
        percent_encode(url),
        percent_encode(workspace),
        percent_encode(code),
        percent_encode(label),
        percent_encode(id),
    );
    if let Some(ok_fp) = owner_key_thumbprint
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        uri.push_str("&ok=");
        uri.push_str(&percent_encode(ok_fp));
    }
    uri
}

pub(crate) fn parse_tailscale_dns_name(status_json: &str) -> Option<String> {
    let v: Value = serde_json::from_str(status_json).ok()?;
    let raw = v.get("Self")?.get("DNSName")?.as_str()?;
    let trimmed = raw.trim().trim_end_matches('.');
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

pub(crate) fn parse_tailscale_serve_active(serve_json: &str) -> bool {
    let Ok(v) = serde_json::from_str::<Value>(serve_json) else {
        return false;
    };
    let web_active = v
        .get("Web")
        .and_then(Value::as_object)
        .is_some_and(|m| !m.is_empty());
    let tcp_https = v.get("TCP").and_then(Value::as_object).is_some_and(|m| {
        m.values().any(|entry| {
            entry.get("HTTPS").and_then(Value::as_bool) == Some(true)
                || entry.get("TLS").and_then(Value::as_bool) == Some(true)
        })
    });
    web_active || tcp_https
}

fn detect_tailscale(local_port: u16) -> TailscaleInfo {
    let mut status_cmd = Command::new("tailscale");
    status_cmd.args(["status", "--json"]);
    local::configure_no_window(&mut status_cmd);
    let dns_name = status_cmd
        .output()
        .ok()
        .filter(|o| o.status.success())
        .and_then(|o| String::from_utf8(o.stdout).ok())
        .and_then(|s| parse_tailscale_dns_name(&s));

    let serve_active = if dns_name.is_some() {
        let mut serve_cmd = Command::new("tailscale");
        serve_cmd.args(["serve", "status", "--json"]);
        local::configure_no_window(&mut serve_cmd);
        serve_cmd
            .output()
            .ok()
            .filter(|o| o.status.success())
            .and_then(|o| String::from_utf8(o.stdout).ok())
            .is_some_and(|s| parse_tailscale_serve_active(&s))
    } else {
        false
    };

    TailscaleInfo::from_parts(dns_name, serve_active, local_port)
}

pub(crate) fn pair_with_store(
    pairing_store: &PairingCodeStore,
    args: &PairArgs,
    workspace: &str,
    local_port: u16,
    tailscale: &TailscaleInfo,
) -> Result<(Value, String)> {
    let candidate_url = if let Some(raw) = args.url.as_deref() {
        raw.to_owned()
    } else if let Some(ts_url) = tailscale.https_url() {
        ts_url
    } else {
        format!("http://127.0.0.1:{local_port}")
    };
    let url = validate_pairing_url(&candidate_url)?;
    let (record, code) = pairing_store
        .issue(&args.label, workspace)
        .context("issue single-use pairing code")?;
    let owner_key_thumbprint = escurel_local::fs::sha256_hex(
        &escurel_local::OwnerKeypair::load_or_create(&escurel_local::default_owner_keys_path(
            pairing_store
                .path()
                .parent()
                .unwrap_or_else(|| Path::new(".")),
        ))
        .context("load or create owner signing keys")?
        .public_bundle()
        .signing_public_key_b64,
    );
    let pair_uri = build_pair_uri(
        &url,
        &record.workspace,
        &code,
        &record.label,
        &record.id,
        record.expires_at_unix,
        Some(&owner_key_thumbprint),
    );
    let qr_code = qr::QrCode::encode(pair_uri.as_bytes()).context("generate pairing QR code")?;
    let qr_svg = qr_code.to_svg(4, 4);
    let qr_ascii = qr_code.to_ascii(2);

    let value = json!({
        "id": record.id,
        "label": record.label,
        "workspace": record.workspace,
        "url": url,
        "ttl_secs": DEFAULT_PAIRING_CODE_TTL_SECS,
        "expires_at_unix": record.expires_at_unix,
        "tailscale_detected": tailscale.detected,
        "tailscale_serve_active": tailscale.serve_active,
        "tailscale_serve_hint": tailscale.serve_hint,
        "pair_uri": pair_uri,
        "qr_svg": qr_svg,
    });
    Ok((value, qr_ascii))
}

pub(crate) fn status_with_store(
    store: &CompanionTokenStore,
    tailscale: &TailscaleInfo,
) -> Result<Value> {
    let devices = store.list().context("list companion tokens")?;
    Ok(json!({
        "devices": devices,
        "tailscale_detected": tailscale.detected,
        "tailscale_url": tailscale.https_url(),
        "tailscale_serve_active": tailscale.serve_active,
        "tailscale_serve_hint": tailscale.serve_hint,
    }))
}

pub(crate) fn unpair_with_stores(
    store: &CompanionTokenStore,
    pairing_store: Option<&PairingCodeStore>,
    args: &UnpairArgs,
) -> Result<Value> {
    match (args.id.as_deref(), args.all) {
        (Some(_), true) => bail!("specify either a token <id> or --all, not both"),
        (None, false) => bail!("specify a token <id> or --all"),
        (None, true) => {
            // Cancel pending pairing codes FIRST (serialized by pairing lock behind
            // any in-flight /pair/exchange) so no fresh token can be minted after revoke.
            let cancelled = pairing_store
                .map(|ps| ps.cancel_all().context("cancel pending pairing codes"))
                .transpose()?
                .unwrap_or(0);
            let revoked = store.revoke_all().context("revoke all companion tokens")?;
            Ok(json!({
                "revoked_all": true,
                "revoked_count": revoked,
                "cancelled_pairing_codes": cancelled,
            }))
        }
        (Some(id), false) => {
            let cancelled = pairing_store
                .map(|ps| ps.cancel(id).context("cancel pending pairing code"))
                .transpose()?
                .unwrap_or(false);
            let revoked = store.revoke(id).context("revoke companion token")?;
            Ok(json!({
                "id": id,
                "revoked": revoked || cancelled,
                "token_revoked": revoked,
                "pairing_cancelled": cancelled,
            }))
        }
    }
}

#[cfg(test)]
pub(crate) fn unpair_with_store(store: &CompanionTokenStore, args: &UnpairArgs) -> Result<Value> {
    unpair_with_stores(store, None, args)
}

fn print_pair_human(value: &Value, qr_ascii: &str) {
    let label = value["label"].as_str().unwrap_or("mobile");
    let workspace = value["workspace"].as_str().unwrap_or("");
    let url = value["url"].as_str().unwrap_or("");
    let id = value["id"].as_str().unwrap_or("");
    let serve_active = value["tailscale_serve_active"].as_bool().unwrap_or(false);
    let hint = value["tailscale_serve_hint"].as_str().unwrap_or("");
    let pair_uri = value["pair_uri"].as_str().unwrap_or("");

    println!("Waiting for device: {label} (id: {id})");
    println!("Workspace:          {workspace}");
    println!("Gateway URL:        {url}");
    if !serve_active {
        println!();
        println!("Tailscale Serve is not active. To expose HTTPS on your tailnet:");
        println!("  {hint}");
    }
    println!();
    print!("{qr_ascii}");
    println!();
    println!("Pairing URI (paste into Escurel Mobile if camera unavailable):");
    println!("{pair_uri}");
    println!();
    println!("Revoke anytime with: escurel mobile unpair {id}");
}

fn print_status_human(value: &Value) {
    let ts_detected = value["tailscale_detected"].as_bool().unwrap_or(false);
    let ts_serve = value["tailscale_serve_active"].as_bool().unwrap_or(false);
    let ts_url = value["tailscale_url"].as_str().unwrap_or("(not detected)");
    let hint = value["tailscale_serve_hint"].as_str().unwrap_or("");

    println!(
        "Tailscale:       {} ({})",
        if ts_detected {
            "detected"
        } else {
            "not detected"
        },
        ts_url
    );
    println!(
        "Tailscale Serve: {}",
        if ts_serve { "active" } else { "inactive" }
    );
    if !ts_serve {
        println!("Hint:            {hint}");
    }
    println!();
    let devices = value["devices"]
        .as_array()
        .map(Vec::as_slice)
        .unwrap_or(&[]);
    if devices.is_empty() {
        println!("No paired mobile devices.");
        return;
    }
    println!("Paired devices ({}):", devices.len());
    for d in devices {
        println!(
            "  {}  {}  workspace={}  created={}",
            d["id"].as_str().unwrap_or(""),
            d["label"].as_str().unwrap_or(""),
            d["workspace"].as_str().unwrap_or(""),
            d["created_at_rfc3339"].as_str().unwrap_or(""),
        );
    }
}

fn print_unpair_human(value: &Value) {
    if value["revoked_all"].as_bool() == Some(true) {
        let count = value["revoked_count"].as_u64().unwrap_or(0);
        println!("Revoked {count} paired mobile device(s).");
        return;
    }
    let id = value["id"].as_str().unwrap_or("");
    if value["revoked"].as_bool() == Some(true) {
        println!("Revoked companion token {id}.");
    } else {
        println!("No companion token found with id {id}.");
    }
}

/// Pure-Rust ISO/IEC 18004 QR Code encoder (byte mode, EC level M, versions 1..=15).
///
/// Zero external crates, zero network calls, `#![forbid(unsafe_code)]`.
mod qr {
    use anyhow::{Result, bail};

    /// `(version, data_codewords, ec_per_block, g1_blocks, g1_data, g2_blocks, g2_data, remainder_bits, alignment)`
    struct VersionSpec {
        version: usize,
        data_codewords: usize,
        ec_per_block: usize,
        g1_blocks: usize,
        g1_data: usize,
        g2_blocks: usize,
        g2_data: usize,
        remainder_bits: usize,
        alignment: &'static [usize],
    }

    /// ISO/IEC 18004 Tables 7, 9, and E.1 for Error Correction Level M.
    const SPECS_M: &[VersionSpec] = &[
        VersionSpec {
            version: 1,
            data_codewords: 16,
            ec_per_block: 10,
            g1_blocks: 1,
            g1_data: 16,
            g2_blocks: 0,
            g2_data: 0,
            remainder_bits: 0,
            alignment: &[],
        },
        VersionSpec {
            version: 2,
            data_codewords: 28,
            ec_per_block: 16,
            g1_blocks: 1,
            g1_data: 28,
            g2_blocks: 0,
            g2_data: 0,
            remainder_bits: 7,
            alignment: &[6, 18],
        },
        VersionSpec {
            version: 3,
            data_codewords: 44,
            ec_per_block: 26,
            g1_blocks: 1,
            g1_data: 44,
            g2_blocks: 0,
            g2_data: 0,
            remainder_bits: 7,
            alignment: &[6, 22],
        },
        VersionSpec {
            version: 4,
            data_codewords: 64,
            ec_per_block: 18,
            g1_blocks: 2,
            g1_data: 32,
            g2_blocks: 0,
            g2_data: 0,
            remainder_bits: 7,
            alignment: &[6, 26],
        },
        VersionSpec {
            version: 5,
            data_codewords: 86,
            ec_per_block: 24,
            g1_blocks: 2,
            g1_data: 43,
            g2_blocks: 0,
            g2_data: 0,
            remainder_bits: 7,
            alignment: &[6, 30],
        },
        VersionSpec {
            version: 6,
            data_codewords: 108,
            ec_per_block: 16,
            g1_blocks: 4,
            g1_data: 27,
            g2_blocks: 0,
            g2_data: 0,
            remainder_bits: 7,
            alignment: &[6, 34],
        },
        VersionSpec {
            version: 7,
            data_codewords: 124,
            ec_per_block: 18,
            g1_blocks: 4,
            g1_data: 31,
            g2_blocks: 0,
            g2_data: 0,
            remainder_bits: 0,
            alignment: &[6, 22, 38],
        },
        VersionSpec {
            version: 8,
            data_codewords: 154,
            ec_per_block: 22,
            g1_blocks: 2,
            g1_data: 38,
            g2_blocks: 2,
            g2_data: 39,
            remainder_bits: 0,
            alignment: &[6, 24, 42],
        },
        VersionSpec {
            version: 9,
            data_codewords: 182,
            ec_per_block: 22,
            g1_blocks: 3,
            g1_data: 36,
            g2_blocks: 2,
            g2_data: 37,
            remainder_bits: 0,
            alignment: &[6, 26, 46],
        },
        VersionSpec {
            version: 10,
            data_codewords: 216,
            ec_per_block: 26,
            g1_blocks: 4,
            g1_data: 43,
            g2_blocks: 1,
            g2_data: 44,
            remainder_bits: 0,
            alignment: &[6, 28, 50],
        },
        VersionSpec {
            version: 11,
            data_codewords: 254,
            ec_per_block: 30,
            g1_blocks: 1,
            g1_data: 50,
            g2_blocks: 4,
            g2_data: 51,
            remainder_bits: 0,
            alignment: &[6, 30, 54],
        },
        VersionSpec {
            version: 12,
            data_codewords: 290,
            ec_per_block: 22,
            g1_blocks: 6,
            g1_data: 36,
            g2_blocks: 2,
            g2_data: 37,
            remainder_bits: 0,
            alignment: &[6, 32, 58],
        },
        VersionSpec {
            version: 13,
            data_codewords: 334,
            ec_per_block: 22,
            g1_blocks: 8,
            g1_data: 37,
            g2_blocks: 1,
            g2_data: 38,
            remainder_bits: 0,
            alignment: &[6, 34, 62],
        },
        VersionSpec {
            version: 14,
            data_codewords: 365,
            ec_per_block: 24,
            g1_blocks: 4,
            g1_data: 40,
            g2_blocks: 5,
            g2_data: 41,
            remainder_bits: 3,
            alignment: &[6, 26, 46, 66],
        },
        VersionSpec {
            version: 15,
            data_codewords: 415,
            ec_per_block: 24,
            g1_blocks: 5,
            g1_data: 41,
            g2_blocks: 5,
            g2_data: 42,
            remainder_bits: 3,
            alignment: &[6, 26, 48, 70],
        },
    ];

    pub(crate) struct QrCode {
        #[cfg(test)]
        version: usize,
        size: usize,
        modules: Vec<bool>,
    }

    impl QrCode {
        pub(crate) fn encode(data: &[u8]) -> Result<Self> {
            let spec = select_version(data.len())?;
            let data_cw = encode_byte_data(data, spec);
            let interleaved = build_interleaved_codewords(&data_cw, spec);
            let size = 21 + 4 * (spec.version - 1);
            let (base_modules, is_function) = init_matrix(size, spec);
            let data_modules = place_data_bits(
                &base_modules,
                &is_function,
                size,
                &interleaved,
                spec.remainder_bits,
            );

            let mut best_mask = 0usize;
            let mut best_score = u32::MAX;
            let mut best_matrix = Vec::new();
            for mask in 0..8 {
                let mut candidate = apply_mask(&data_modules, &is_function, size, mask);
                draw_format_info(&mut candidate, size, mask);
                if spec.version >= 7 {
                    draw_version_info(&mut candidate, size, spec.version);
                }
                let score = penalty_score(&candidate, size);
                if score < best_score {
                    best_score = score;
                    best_mask = mask;
                    best_matrix = candidate;
                }
            }
            let _ = best_mask;
            Ok(Self {
                #[cfg(test)]
                version: spec.version,
                size,
                modules: best_matrix,
            })
        }

        #[cfg(test)]
        pub(crate) fn version(&self) -> usize {
            self.version
        }

        #[cfg(test)]
        pub(crate) fn size(&self) -> usize {
            self.size
        }

        pub(crate) fn get(&self, row: usize, col: usize) -> bool {
            self.modules[row * self.size + col]
        }

        pub(crate) fn to_svg(&self, quiet_zone: usize, module_px: usize) -> String {
            use std::fmt::Write as _;
            let total = self.size + 2 * quiet_zone;
            let px = total * module_px;
            let mut path = String::new();
            for r in 0..self.size {
                let mut c = 0;
                while c < self.size {
                    if self.get(r, c) {
                        let start = c;
                        while c < self.size && self.get(r, c) {
                            c += 1;
                        }
                        let run = c - start;
                        let _ = write!(
                            &mut path,
                            "M{},{}h{run}v1h-{run}z",
                            start + quiet_zone,
                            r + quiet_zone
                        );
                    } else {
                        c += 1;
                    }
                }
            }
            format!(
                r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {total} {total}" width="{px}" height="{px}" shape-rendering="crispEdges"><rect width="100%" height="100%" fill="#ffffff"/><path d="{path}" fill="#000000"/></svg>"##
            )
        }

        /// Render using UTF-8 half-blocks with a bright quiet zone so dark
        /// terminals display a high-contrast, scannable QR code.
        pub(crate) fn to_ascii(&self, quiet_zone: usize) -> String {
            let total = self.size + 2 * quiet_zone;
            let is_light = |r: usize, c: usize| -> bool {
                if r < quiet_zone
                    || c < quiet_zone
                    || r >= self.size + quiet_zone
                    || c >= self.size + quiet_zone
                {
                    true
                } else {
                    !self.get(r - quiet_zone, c - quiet_zone)
                }
            };
            let mut out = String::new();
            let mut r = 0;
            while r < total {
                for c in 0..total {
                    let top = is_light(r, c);
                    let bottom = if r + 1 < total {
                        is_light(r + 1, c)
                    } else {
                        true
                    };
                    let ch = match (top, bottom) {
                        (true, true) => '█',
                        (true, false) => '▀',
                        (false, true) => '▄',
                        (false, false) => ' ',
                    };
                    out.push(ch);
                }
                out.push('\n');
                r += 2;
            }
            out
        }
    }

    fn select_version(byte_len: usize) -> Result<&'static VersionSpec> {
        for spec in SPECS_M {
            let count_bits = if spec.version <= 9 { 8 } else { 16 };
            let header_bits = 4 + count_bits;
            let available_bytes = (spec.data_codewords * 8 - header_bits) / 8;
            if byte_len <= available_bytes {
                return Ok(spec);
            }
        }
        bail!(
            "pairing payload ({byte_len} bytes) exceeds maximum QR code capacity (412 bytes at EC level M)"
        )
    }

    struct BitBuf(Vec<bool>);

    impl BitBuf {
        fn new() -> Self {
            Self(Vec::new())
        }

        fn push_bits(&mut self, value: u32, len: usize) {
            for i in (0..len).rev() {
                self.0.push(((value >> i) & 1) != 0);
            }
        }

        fn into_bytes(mut self, target_len: usize) -> Vec<u8> {
            let target_bits = target_len * 8;
            let terminator = (target_bits.saturating_sub(self.0.len())).min(4);
            self.push_bits(0, terminator);
            while !self.0.len().is_multiple_of(8) {
                self.0.push(false);
            }
            let mut bytes = Vec::with_capacity(target_len);
            for chunk in self.0.chunks_exact(8) {
                let mut b = 0u8;
                for &bit in chunk {
                    b = (b << 1) | u8::from(bit);
                }
                bytes.push(b);
            }
            let pad = [0xECu8, 0x11u8];
            let mut i = 0;
            while bytes.len() < target_len {
                bytes.push(pad[i % 2]);
                i += 1;
            }
            bytes
        }
    }

    fn encode_byte_data(data: &[u8], spec: &VersionSpec) -> Vec<u8> {
        let mut bits = BitBuf::new();
        bits.push_bits(0b0100, 4); // Byte mode
        let count_bits = if spec.version <= 9 { 8 } else { 16 };
        bits.push_bits(data.len() as u32, count_bits);
        for &b in data {
            bits.push_bits(u32::from(b), 8);
        }
        bits.into_bytes(spec.data_codewords)
    }

    fn gf_mul(mut a: u8, mut b: u8) -> u8 {
        let mut res = 0u8;
        for _ in 0..8 {
            if b & 1 != 0 {
                res ^= a;
            }
            let hi = a & 0x80;
            a <<= 1;
            if hi != 0 {
                a ^= 0x1D;
            }
            b >>= 1;
        }
        res
    }

    fn rs_divisor(degree: usize) -> Vec<u8> {
        let mut poly = vec![1u8];
        let mut root = 1u8;
        for _ in 0..degree {
            let mut next = vec![0u8; poly.len() + 1];
            for (i, &c) in poly.iter().enumerate() {
                next[i] ^= c;
                next[i + 1] ^= gf_mul(c, root);
            }
            poly = next;
            root = gf_mul(root, 2);
        }
        poly
    }

    pub(crate) fn rs_remainder(data: &[u8], ec_len: usize) -> Vec<u8> {
        let generator = rs_divisor(ec_len);
        let mut rem = vec![0u8; ec_len];
        for &b in data {
            let factor = b ^ rem[0];
            rem.remove(0);
            rem.push(0);
            for (i, r) in rem.iter_mut().enumerate() {
                *r ^= gf_mul(generator[i + 1], factor);
            }
        }
        rem
    }

    fn build_interleaved_codewords(data: &[u8], spec: &VersionSpec) -> Vec<u8> {
        let mut data_blocks: Vec<&[u8]> = Vec::with_capacity(spec.g1_blocks + spec.g2_blocks);
        let mut offset = 0;
        for _ in 0..spec.g1_blocks {
            data_blocks.push(&data[offset..offset + spec.g1_data]);
            offset += spec.g1_data;
        }
        for _ in 0..spec.g2_blocks {
            data_blocks.push(&data[offset..offset + spec.g2_data]);
            offset += spec.g2_data;
        }
        debug_assert_eq!(offset, data.len());
        let ec_blocks: Vec<Vec<u8>> = data_blocks
            .iter()
            .map(|b| rs_remainder(b, spec.ec_per_block))
            .collect();

        let max_data_len = spec.g1_data.max(spec.g2_data);
        let mut out = Vec::with_capacity(data.len() + data_blocks.len() * spec.ec_per_block);
        for i in 0..max_data_len {
            for blk in &data_blocks {
                if let Some(&b) = blk.get(i) {
                    out.push(b);
                }
            }
        }
        for i in 0..spec.ec_per_block {
            for blk in &ec_blocks {
                out.push(blk[i]);
            }
        }
        out
    }

    fn init_matrix(size: usize, spec: &VersionSpec) -> (Vec<bool>, Vec<bool>) {
        let mut modules = vec![false; size * size];
        let mut is_fn = vec![false; size * size];
        let set_fn = |m: &mut [bool], f: &mut [bool], r: isize, c: isize, dark: bool| {
            if r >= 0 && c >= 0 && (r as usize) < size && (c as usize) < size {
                let idx = (r as usize) * size + (c as usize);
                m[idx] = dark;
                f[idx] = true;
            }
        };

        // Finder patterns + separators.
        for &(tr, tc) in &[
            (0isize, 0isize),
            (0, size as isize - 7),
            (size as isize - 7, 0),
        ] {
            for dr in -1isize..=7 {
                for dc in -1isize..=7 {
                    let dist = (dr - 3).abs().max((dc - 3).abs());
                    let dark = (0..=3).contains(&dist) && dist != 2;
                    set_fn(&mut modules, &mut is_fn, tr + dr, tc + dc, dark);
                }
            }
        }

        // Timing patterns.
        for i in 0..size {
            let dark = i % 2 == 0;
            if !is_fn[6 * size + i] {
                set_fn(&mut modules, &mut is_fn, 6, i as isize, dark);
            }
            if !is_fn[i * size + 6] {
                set_fn(&mut modules, &mut is_fn, i as isize, 6, dark);
            }
        }

        // Alignment patterns.
        let pos = spec.alignment;
        for (ri, &ar) in pos.iter().enumerate() {
            for (ci, &ac) in pos.iter().enumerate() {
                let last = pos.len() - 1;
                if (ri == 0 && (ci == 0 || ci == last)) || (ri == last && ci == 0) {
                    continue;
                }
                for dr in -2isize..=2 {
                    for dc in -2isize..=2 {
                        let dark = dr.abs().max(dc.abs()) != 1;
                        set_fn(
                            &mut modules,
                            &mut is_fn,
                            ar as isize + dr,
                            ac as isize + dc,
                            dark,
                        );
                    }
                }
            }
        }

        // Dark module.
        set_fn(&mut modules, &mut is_fn, size as isize - 8, 8, true);

        // Reserve format info strips.
        for i in 0..9 {
            if i != 6 {
                is_fn[8 * size + i] = true;
                is_fn[i * size + 8] = true;
            }
        }
        for i in 0..8 {
            is_fn[8 * size + (size - 1 - i)] = true;
            is_fn[(size - 1 - i) * size + 8] = true;
        }

        // Reserve version info blocks (version >= 7).
        if spec.version >= 7 {
            for i in 0..6 {
                for j in 0..3 {
                    is_fn[i * size + (size - 11 + j)] = true;
                    is_fn[(size - 11 + j) * size + i] = true;
                }
            }
        }

        (modules, is_fn)
    }

    fn place_data_bits(
        base: &[bool],
        is_fn: &[bool],
        size: usize,
        codewords: &[u8],
        remainder_bits: usize,
    ) -> Vec<bool> {
        let mut modules = base.to_vec();
        let total_bits = codewords.len() * 8 + remainder_bits;
        let mut bit_idx = 0usize;
        let mut col = size as isize - 1;
        let mut upward = true;
        while col >= 0 {
            if col == 6 {
                col -= 1;
            }
            for step in 0..size {
                let row = if upward { size - 1 - step } else { step };
                for dc in 0..2 {
                    let c = (col - dc) as usize;
                    let idx = row * size + c;
                    if !is_fn[idx] {
                        let dark = if bit_idx < codewords.len() * 8 {
                            ((codewords[bit_idx / 8] >> (7 - (bit_idx % 8))) & 1) != 0
                        } else {
                            false
                        };
                        modules[idx] = dark;
                        bit_idx += 1;
                    }
                }
            }
            upward = !upward;
            col -= 2;
        }
        debug_assert_eq!(bit_idx, total_bits);
        modules
    }

    fn mask_bit(mask: usize, r: usize, c: usize) -> bool {
        match mask {
            0 => (r + c).is_multiple_of(2),
            1 => r.is_multiple_of(2),
            2 => c.is_multiple_of(3),
            3 => (r + c).is_multiple_of(3),
            4 => (r / 2 + c / 3).is_multiple_of(2),
            5 => (r * c).is_multiple_of(2) && (r * c).is_multiple_of(3),
            6 => ((r * c) % 2 + (r * c) % 3).is_multiple_of(2),
            7 => ((r + c) % 2 + (r * c) % 3).is_multiple_of(2),
            _ => unreachable!(),
        }
    }

    fn apply_mask(data_modules: &[bool], is_fn: &[bool], size: usize, mask: usize) -> Vec<bool> {
        let mut out = data_modules.to_vec();
        for r in 0..size {
            for c in 0..size {
                let idx = r * size + c;
                if !is_fn[idx] && mask_bit(mask, r, c) {
                    out[idx] = !out[idx];
                }
            }
        }
        out
    }

    /// ISO/IEC 18004 BCH(15, 5) format info for EC level M (`00`).
    fn format_bits(mask: usize) -> u16 {
        let data = (mask as u16) & 0b111; // EC level M = 0b00
        let mut rem = data << 10;
        for i in (0..5).rev() {
            if (rem >> (i + 10)) & 1 != 0 {
                rem ^= 0x537 << i;
            }
        }
        ((data << 10) | rem) ^ 0x5412
    }

    fn draw_format_info(modules: &mut [bool], size: usize, mask: usize) {
        let bits = format_bits(mask);
        let bit = |i: usize| ((bits >> i) & 1) != 0;

        // Top-left copy.
        for i in 0..=5 {
            modules[8 * size + i] = bit(14 - i);
        }
        modules[8 * size + 7] = bit(8);
        modules[8 * size + 8] = bit(7);
        modules[7 * size + 8] = bit(6);
        for i in 0..=5 {
            modules[(5 - i) * size + 8] = bit(5 - i);
        }

        // Bottom-left + top-right copies.
        for i in 0..7 {
            modules[(size - 1 - i) * size + 8] = bit(14 - i);
        }
        for i in 0..8 {
            modules[8 * size + (size - 8 + i)] = bit(7 - i);
        }
    }

    /// ISO/IEC 18004 BCH(18, 6) version info for versions >= 7.
    fn version_bits(version: usize) -> u32 {
        let mut rem = (version as u32) << 12;
        for i in (0..6).rev() {
            if (rem >> (i + 12)) & 1 != 0 {
                rem ^= 0x1F25 << i;
            }
        }
        ((version as u32) << 12) | rem
    }

    fn draw_version_info(modules: &mut [bool], size: usize, version: usize) {
        let bits = version_bits(version);
        for i in 0..18 {
            let dark = ((bits >> i) & 1) != 0;
            let a = size - 11 + (i % 3);
            let b = i / 3;
            modules[b * size + a] = dark;
            modules[a * size + b] = dark;
        }
    }

    fn penalty_score(modules: &[bool], size: usize) -> u32 {
        let at = |r: usize, c: usize| modules[r * size + c];
        let mut score = 0u32;

        // N1: runs of 5+ same-color modules in rows and columns.
        for r in 0..size {
            let mut run = 1u32;
            for c in 1..size {
                if at(r, c) == at(r, c - 1) {
                    run += 1;
                } else {
                    if run >= 5 {
                        score += 3 + (run - 5);
                    }
                    run = 1;
                }
            }
            if run >= 5 {
                score += 3 + (run - 5);
            }
        }
        for c in 0..size {
            let mut run = 1u32;
            for r in 1..size {
                if at(r, c) == at(r - 1, c) {
                    run += 1;
                } else {
                    if run >= 5 {
                        score += 3 + (run - 5);
                    }
                    run = 1;
                }
            }
            if run >= 5 {
                score += 3 + (run - 5);
            }
        }

        // N2: 2x2 blocks of same color.
        for r in 0..size - 1 {
            for c in 0..size - 1 {
                let v = at(r, c);
                if at(r, c + 1) == v && at(r + 1, c) == v && at(r + 1, c + 1) == v {
                    score += 3;
                }
            }
        }

        // N3: finder-like pattern 1:1:3:1:1 with 4 light modules on either side.
        const PAT_A: [bool; 11] = [
            true, false, true, true, true, false, true, false, false, false, false,
        ];
        const PAT_B: [bool; 11] = [
            false, false, false, false, true, false, true, true, true, false, true,
        ];
        for r in 0..size {
            for c in 0..=size.saturating_sub(11) {
                let row_a = (0..11).all(|k| at(r, c + k) == PAT_A[k]);
                let row_b = (0..11).all(|k| at(r, c + k) == PAT_B[k]);
                if row_a || row_b {
                    score += 40;
                }
                let col_a = (0..11).all(|k| at(c + k, r) == PAT_A[k]);
                let col_b = (0..11).all(|k| at(c + k, r) == PAT_B[k]);
                if col_a || col_b {
                    score += 40;
                }
            }
        }

        // N4: dark module balance.
        let dark = modules.iter().filter(|&&b| b).count();
        let total = size * size;
        let percent = (dark * 100) / total;
        let k = (percent.abs_diff(50)) / 5;
        score + (k as u32) * 10
    }

    #[cfg(test)]
    pub(crate) fn test_all_versions_capacity() {
        for spec in SPECS_M {
            let count_bits = if spec.version <= 9 { 8 } else { 16 };
            let max_bytes = (spec.data_codewords * 8 - 4 - count_bits) / 8;
            let payload = vec![b'A'; max_bytes];
            let qr = QrCode::encode(&payload).unwrap();
            assert_eq!(qr.version(), spec.version);
            assert_eq!(qr.size(), 21 + 4 * (spec.version - 1));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use escurel_local::{create_dir_0700, default_companion_tokens_path};

    #[test]
    fn url_validation_enforces_https_for_remote_and_allows_loopback_http() {
        assert_eq!(
            validate_pairing_url("https://my-mac.tail1234.ts.net/").unwrap(),
            "https://my-mac.tail1234.ts.net"
        );
        assert_eq!(
            validate_pairing_url("http://127.0.0.1:8080/").unwrap(),
            "http://127.0.0.1:8080"
        );
        assert_eq!(
            validate_pairing_url("http://localhost:8080").unwrap(),
            "http://localhost:8080"
        );
        assert_eq!(
            validate_pairing_url("http://[::1]:8080").unwrap(),
            "http://[::1]:8080"
        );
        assert!(validate_pairing_url("http://192.168.1.10:8080").is_err());
        assert!(validate_pairing_url("http://example.com").is_err());
        assert!(validate_pairing_url("https://user:pass@example.com").is_err());
        assert!(validate_pairing_url("ftp://example.com").is_err());
        assert!(validate_pairing_url("https://example.com?foo=bar").is_err());
        assert!(validate_pairing_url("https://example.com\n").is_err());
    }

    #[test]
    fn tailscale_json_parsers_handle_active_inactive_and_malformed() {
        assert_eq!(
            parse_tailscale_dns_name(r#"{"Self":{"DNSName":"mac.tail123.ts.net."}}"#),
            Some("mac.tail123.ts.net".to_owned())
        );
        assert_eq!(parse_tailscale_dns_name(r#"{"Self":{"DNSName":""}}"#), None);
        assert_eq!(parse_tailscale_dns_name("not json"), None);

        assert!(parse_tailscale_serve_active(
            r#"{"Web":{"mac.tail123.ts.net:443":{"Handlers":{"/":{"Proxy":"http://127.0.0.1:8080"}}}}}"#
        ));
        assert!(parse_tailscale_serve_active(
            r#"{"TCP":{"443":{"HTTPS":true}}}"#
        ));
        assert!(!parse_tailscale_serve_active("{}"));
        assert!(!parse_tailscale_serve_active("not json"));
    }

    #[test]
    fn pair_status_unpair_round_trip_and_never_leaks_hashes_or_tokens_in_status() {
        let tmp = tempfile::TempDir::new().unwrap();
        let data_dir = tmp.path().join("data");
        create_dir_0700(&data_dir).unwrap();
        let store = CompanionTokenStore::new(default_companion_tokens_path(&data_dir));
        let pairing_store =
            PairingCodeStore::new(escurel_local::default_pairing_codes_path(&data_dir));
        let ts = TailscaleInfo::from_parts(Some("host.tail123.ts.net".to_owned()), false, 18420);

        let (paired, qr_ascii) = pair_with_store(
            &pairing_store,
            &PairArgs {
                url: None,
                label: "iPhone 15".to_owned(),
            },
            "personal",
            18420,
            &ts,
        )
        .unwrap();
        let pair_uri = paired["pair_uri"].as_str().unwrap();
        assert!(pair_uri.starts_with("escurel://pair?url=https%3A%2F%2Fhost.tail123.ts.net"));
        assert!(
            !pair_uri.contains("token="),
            "QR URI must never contain a permanent bearer token: {pair_uri}"
        );
        assert!(pair_uri.contains("&ws=personal&code="));
        assert!(pair_uri.contains("&name=iPhone%2015&id="));
        assert!(pair_uri.contains("&exp="));
        assert_eq!(paired["ttl_secs"], 120);
        assert_eq!(paired["tailscale_detected"], true);
        assert_eq!(paired["tailscale_serve_active"], false);
        assert_eq!(
            paired["tailscale_serve_hint"],
            "tailscale serve --https=443 http://127.0.0.1:18420"
        );
        let qr_svg = paired["qr_svg"].as_str().unwrap();
        assert!(qr_svg.starts_with("<svg xmlns=\"http://www.w3.org/2000/svg\""));
        assert!(qr_svg.ends_with("</svg>"));
        // ISO/IEC 18004 recommends a 4-module quiet zone around the matrix.
        let expected_viewbox_side = qr::QrCode::encode(pair_uri.as_bytes()).unwrap().size() + 8;
        assert!(
            qr_svg.contains(&format!(
                r#"viewBox="0 0 {expected_viewbox_side} {expected_viewbox_side}""#
            )),
            "expected 4-module quiet zone viewBox {expected_viewbox_side}, got {qr_svg}"
        );
        assert!(qr_ascii.contains('█') && qr_ascii.contains('▀'));

        // Extract the single-use code from the QR URI and exchange it once.
        let code = pair_uri
            .split('&')
            .find_map(|p| p.strip_prefix("code="))
            .unwrap();
        let pairing_id = paired["id"].as_str().unwrap().to_owned();
        let (device_rec, _device_tok) = pairing_store
            .exchange(code, &store, Some("iPhone 15"), Some("personal"))
            .unwrap();
        assert_eq!(device_rec.id, pairing_id);
        let id = pairing_id;
        // Re-exchanging the photographed QR code fails.
        assert!(
            pairing_store
                .exchange(code, &store, None, Some("personal"))
                .is_err()
        );

        // status omits tokens and hashes completely.
        let status = status_with_store(&store, &ts).unwrap();
        let status_str = serde_json::to_string(&status).unwrap();
        assert!(!status_str.contains("token_sha256"));
        assert_eq!(status["devices"].as_array().unwrap().len(), 1);

        // unpair with the exact id printed by `mobile pair` revokes immediately.
        let unpaired = unpair_with_stores(
            &store,
            Some(&pairing_store),
            &UnpairArgs {
                id: Some(id.clone()),
                all: false,
            },
        )
        .unwrap();
        assert_eq!(unpaired["revoked"], true);
        assert!(store.list().unwrap().is_empty());

        // Neither id nor --all -> error.
        assert!(
            unpair_with_store(
                &store,
                &UnpairArgs {
                    id: None,
                    all: false,
                }
            )
            .is_err()
        );
        // Both id and --all -> error.
        assert!(
            unpair_with_store(
                &store,
                &UnpairArgs {
                    id: Some("abc".to_owned()),
                    all: true,
                }
            )
            .is_err()
        );
    }

    #[test]
    fn qr_encoder_covers_all_versions_and_valid_finder_timing_patterns() {
        qr::test_all_versions_capacity();

        let sample = "escurel://pair?url=https%3A%2F%2Fmy-mac.tail12345.ts.net&ws=personal&token=0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef&name=iPhone&id=deadbeefcafebabe";
        let qr = qr::QrCode::encode(sample.as_bytes()).unwrap();
        let n = qr.size();
        // Top-left finder corners + center are dark.
        assert!(qr.get(0, 0) && qr.get(0, 6) && qr.get(6, 0) && qr.get(6, 6) && qr.get(3, 3));
        // Dark module at (n - 8, 8).
        assert!(qr.get(n - 8, 8));
        // Timing pattern alternates starting dark at (6, 6).
        assert!(qr.get(6, 8) && !qr.get(6, 9) && qr.get(6, 10));
        // Exact ISO/IEC 18004 Annex I Version 1-M Reed-Solomon worked example vector.
        let iso_data = [
            32u8, 91, 11, 120, 209, 114, 220, 77, 67, 64, 236, 17, 236, 17, 236, 17,
        ];
        let expected_ec = [196u8, 35, 39, 119, 235, 215, 231, 226, 93, 23];
        assert_eq!(qr::rs_remainder(&iso_data, 10), expected_ec);
    }
}
