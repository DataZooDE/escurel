//! Gateway pairing, TTY/SAS confirmation, workspace management, status, and unpair commands.

use std::io::{self, BufRead as _, IsTerminal as _, Write as _};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use anyhow::{Context, Result, bail};
use clap::Args;
use datazoo_link_node::{
    DEFAULT_MAX_REPLAY_ENTRIES, EnrollmentStore, FileEnrollmentStore, FileReplayLedger,
    HyperlessHttpClient, PairingClaimRequest, PairingClient, PairingClientConfig,
};
use escurel_link_adapter::parse_node_pairing_input;
use escurel_local::create_dir_0700;
use escurel_offline_drop::HpkeKeypair;

use super::config::{
    CliApprovalMode, GatewayConfigFile, GatewayPaths, PendingSasFile, now_unix_s, pid_is_alive,
    read_json_opt, resolve_gateway_proxy_config, resolve_workspaces, sanitize_persistable_proxy,
    stop_running_link, write_json_0600,
};
use super::drop_keys::{export_owner_signing_pubkey_b64, load_or_create_hpke_keypair};
use crate::local;

const MAX_STDIN_PAIR_URI_BYTES: usize = 8192;

#[derive(Args, Debug)]
pub struct PairArgs {
    /// Pairing URI (`https://<origin>/pair#v=3&...`, `escurel-pair://v2?...`, or `epl-pair://v2?...`).
    /// Deprecated: prefer `--stdin` so the one-time pairing code stays off process argv.
    #[arg(
        value_name = "URI",
        required_unless_present = "stdin",
        conflicts_with = "stdin"
    )]
    pub uri: Option<String>,
    /// Read the pairing URI from standard input (recommended; keeps the one-time code off argv).
    #[arg(long)]
    pub stdin: bool,
    /// Friendly hostname shown in the gateway Console.
    #[arg(long)]
    pub host: Option<String>,
    /// Workspace names permitted through this relay (repeatable or comma-separated; defaults to single default workspace).
    #[arg(
        long = "allow-workspace",
        visible_alias = "workspaces",
        value_delimiter = ','
    )]
    pub allow_workspaces: Vec<String>,
    /// Local approval policy (`solo-confirm` or `team-four-eyes`). Never overridden by gateway.
    #[arg(long, value_enum, default_value_t = CliApprovalMode::SoloConfirm)]
    pub approval_mode: CliApprovalMode,
    /// Optional custom PEM CA bundle for self-hosted gateways (never disables TLS verification).
    #[arg(long)]
    pub ca_bundle: Option<PathBuf>,
    /// Optional outbound HTTP CONNECT proxy URL.
    #[arg(long)]
    pub proxy: Option<String>,
    /// Skip interactive confirmation prompt (for scripted or pre-verified SAS pairing).
    #[arg(long)]
    pub yes: bool,
    /// Wait until this flag file exists before calling `confirm_local` (used by Desktop UI).
    #[arg(long)]
    pub confirm_flag: Option<PathBuf>,
    /// Maximum seconds to wait for local + Console confirmation.
    #[arg(long, default_value_t = 180)]
    pub timeout_secs: u64,
    /// Allow plain `http://`/`ws://` on loopback hosts ONLY (testing).
    #[arg(long, hide = true)]
    pub allow_insecure_loopback: bool,
}

#[derive(Args, Debug)]
pub struct SetWorkspacesArgs {
    /// Workspace names permitted through this relay (repeatable or comma-separated).
    #[arg(
        long = "allow-workspace",
        visible_alias = "workspaces",
        value_delimiter = ',',
        required = true
    )]
    pub allow_workspaces: Vec<String>,
}

fn default_host_label() -> String {
    std::env::var("HOSTNAME")
        .or_else(|_| std::env::var("COMPUTERNAME"))
        .ok()
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| "escurel-desktop".to_owned())
}

fn read_pairing_uri_from_reader<R: io::BufRead>(mut reader: R) -> Result<String> {
    use std::io::Read as _;
    let mut line = String::new();
    let mut bounded = (&mut reader).take((MAX_STDIN_PAIR_URI_BYTES + 1) as u64);
    bounded
        .read_line(&mut line)
        .context("read pairing URI from stdin")?;
    if line.len() > MAX_STDIN_PAIR_URI_BYTES {
        bail!("pairing URI from stdin exceeds maximum allowed length");
    }
    if line.ends_with('\n') {
        line.pop();
        if line.ends_with('\r') {
            line.pop();
        }
    }
    if line.trim().is_empty() {
        bail!(
            "no pairing URI received on stdin; pipe a pairing link into `escurel gateway pair --stdin`"
        );
    }
    Ok(line)
}

fn read_pairing_uri_from_args(args: &PairArgs) -> Result<String> {
    if args.stdin {
        read_pairing_uri_from_reader(io::stdin().lock())
    } else if let Some(ref uri) = args.uri {
        eprintln!(
            "warning: passing the pairing URI as a positional argument is deprecated because it exposes the one-time code in process listings; use `escurel gateway pair --stdin` instead."
        );
        Ok(uri.clone())
    } else {
        bail!("provide a pairing URI via `--stdin` (recommended)");
    }
}

fn format_pairing_claim_error(err: &dyn std::fmt::Display) -> anyhow::Error {
    let msg = err.to_string();
    if msg.contains("HTTP 409") {
        anyhow::anyhow!("Already used — if you didn't do this, check and revoke devices. ({msg})")
    } else if msg.contains("HTTP 410") {
        anyhow::anyhow!("Expired — generate a new pairing link and try again. ({msg})")
    } else if msg.contains("HTTP 403") {
        anyhow::anyhow!(
            "Pairing link revoked or burned — generate a new pairing link and check devices. ({msg})"
        )
    } else {
        anyhow::anyhow!("pairing claim failed: {msg}")
    }
}

enum SasConfirmSource {
    NoneNeeded,
    Stdin,
    Tty(io::BufReader<std::fs::File>),
}

fn open_controlling_tty() -> io::Result<std::fs::File> {
    #[cfg(unix)]
    {
        std::fs::OpenOptions::new().read(true).open("/dev/tty")
    }
    #[cfg(windows)]
    {
        std::fs::OpenOptions::new().read(true).open("CONIN$")
    }
    #[cfg(not(any(unix, windows)))]
    {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "interactive controlling terminal not supported on this platform",
        ))
    }
}

/// Verify BEFORE calling `client.claim(&req)` that interactive SAS confirmation can actually
/// be collected so a single-use pairing code is NEVER burned when stdin is piped/non-interactive
/// without a controlling TTY.
fn prepare_sas_confirmation_source<F>(
    needs_interactive: bool,
    stdin_used_for_uri: bool,
    stdin_is_tty: bool,
    open_tty: F,
) -> Result<SasConfirmSource>
where
    F: FnOnce() -> io::Result<std::fs::File>,
{
    if !needs_interactive {
        return Ok(SasConfirmSource::NoneNeeded);
    }
    if !stdin_used_for_uri && stdin_is_tty {
        return Ok(SasConfirmSource::Stdin);
    }
    match open_tty() {
        Ok(file) if file.is_terminal() => Ok(SasConfirmSource::Tty(io::BufReader::new(file))),
        _ => bail!(
            "cannot prompt for interactive SAS confirmation without a TTY (stdin is piped or non-interactive and no controlling terminal is available); pass `--yes` after verifying the 6-digit SAS code in the Console, or run from an interactive terminal — pairing code was not consumed"
        ),
    }
}

pub(super) async fn cmd_pair(
    args: PairArgs,
    cli_workspace: Option<&str>,
    cfg: Option<&local::LocalConfig>,
    paths: &GatewayPaths,
    json_output: bool,
) -> Result<()> {
    let raw_uri = read_pairing_uri_from_args(&args)?;
    let parsed_input = parse_node_pairing_input(&raw_uri, args.allow_insecure_loopback)
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let normalized = parsed_input
        .to_pairing_client_string()
        .map_err(|e| anyhow::anyhow!("{e}"))?;
    let workspaces = resolve_workspaces(&args.allow_workspaces, cli_workspace, cfg)?;
    // Fail BEFORE calling `client.claim(&req)` if interactive SAS confirmation is needed
    // and neither stdin nor a controlling TTY (/dev/tty / CONIN$) can be read.
    let mut confirm_source = prepare_sas_confirmation_source(
        !args.yes && args.confirm_flag.is_none(),
        args.stdin,
        io::stdin().is_terminal(),
        open_controlling_tty,
    )?;
    create_dir_0700(&paths.root)?;
    // Fail closed unconditionally (even when `--confirm-flag` is passed by Desktop UI)
    // if an existing/corrupt enrollment or orphaned/corrupt HPKE key exists BEFORE consuming
    // a one-time pairing token.
    if paths.enrollment().exists() {
        match FileEnrollmentStore::new(paths.enrollment(), args.allow_insecure_loopback).load() {
            Ok(Some(existing_enr)) => bail!(
                "already enrolled as node `{}` at {}; run `escurel gateway unpair` before re-pairing",
                existing_enr.outpost_id,
                existing_enr.gateway_origin
            ),
            Ok(None) => bail!(
                "enrollment file {} exists; run `escurel gateway unpair` before re-pairing",
                paths.enrollment().display()
            ),
            Err(e) => bail!(
                "refusing to consume pairing token with unreadable/corrupt enrollment {}: {e} (run `escurel gateway unpair` first)",
                paths.enrollment().display()
            ),
        }
    }
    if paths.hpke_key().exists() {
        match HpkeKeypair::load_0600(&paths.hpke_key()) {
            Ok(kp) => bail!(
                "orphaned HPKE key {} exists for node `{}` (gen={}); run `escurel gateway unpair` before pairing",
                paths.hpke_key().display(),
                kp.node_id(),
                kp.enrollment_gen()
            ),
            Err(e) => bail!(
                "refusing to consume pairing token with corrupt existing HPKE key {}: {e} (run `escurel gateway unpair` first)",
                paths.hpke_key().display()
            ),
        }
    }

    let persistable_proxy = sanitize_persistable_proxy(args.proxy.clone())?;
    let proxy_cfg =
        resolve_gateway_proxy_config(args.proxy.as_deref(), None, args.ca_bundle.as_deref(), cfg)?;
    let http = Arc::new(HyperlessHttpClient::new(
        &proxy_cfg,
        args.allow_insecure_loopback,
    ));
    let store = Arc::new(FileEnrollmentStore::new(
        paths.enrollment(),
        args.allow_insecure_loopback,
    ));
    let replay = Arc::new(
        FileReplayLedger::new(paths.replay(), DEFAULT_MAX_REPLAY_ENTRIES, None)
            .map_err(|e| anyhow::anyhow!("open replay ledger: {e}"))?,
    );
    let client = PairingClient::new(
        http,
        store,
        replay,
        None,
        None,
        PairingClientConfig {
            allow_insecure_transport: args.allow_insecure_loopback,
            ..Default::default()
        },
    );

    let host = args.host.unwrap_or_else(default_host_label);
    let req = PairingClaimRequest {
        pairing_string: normalized,
        host,
        sap_sid: "ESC".to_owned(),
        sap_client: "001".to_owned(),
        outpost_version: env!("CARGO_PKG_VERSION").to_owned(),
        ca_bundle_path: args.ca_bundle.clone(),
        timeout_ms: 15_000,
        ..Default::default()
    };

    let pending = client
        .claim(&req)
        .await
        .map_err(|e| format_pairing_claim_error(&e))?;

    if let Some(ref expected_id) = parsed_input.expected_pairing_id
        && pending.pairing_id != *expected_id
    {
        client.reject_local();
        bail!(
            "gateway returned a mismatched pairing ID; pairing was stopped to protect your connection"
        );
    }

    let sas_file = PendingSasFile {
        pairing_id: pending.pairing_id.clone(),
        gateway_origin: pending.gateway_origin.clone(),
        tenant_id: pending.tenant_id.clone(),
        org_name: pending.org_name.clone(),
        admin_display: pending.admin_display.clone(),
        sas: pending.sas.clone(),
        trust_root_thumbprint: pending.trust_root_thumbprint.clone(),
        mutual_hmac_verified: pending.mutual_hmac_verified,
        created_unix: now_unix_s(),
    };
    write_json_0600(&paths.pending(), &sas_file)?;

    let sas_ready_json = serde_json::json!({
        "event": "sas_ready",
        "pairing_id": pending.pairing_id,
        "gateway_origin": pending.gateway_origin,
        "display_host": parsed_input.display_host,
        "tenant_id": pending.tenant_id,
        "org_name": pending.org_name,
        "admin_display": pending.admin_display,
        "sas": pending.sas,
        "trust_root_thumbprint": pending.trust_root_thumbprint,
    });
    if args.confirm_flag.is_some() {
        // Desktop UI `--confirm-flag` handshake reads `sas_ready` then `paired` NDJSON on stdout.
        println!("{sas_ready_json}");
        let _ = io::stdout().flush();
    } else if json_output {
        // CLI `--json` emits intermediate `sas_ready` progress on stderr so stdout stays a
        // single valid JSON object (`event: "paired"`).
        let _ = writeln!(io::stderr(), "{sas_ready_json}");
        let _ = io::stderr().flush();
    } else {
        // Always write interactive SAS details and confirmation prompt to stderr (never stdout).
        let mut err = io::stderr();
        let _ = writeln!(err, "Gateway host: {}", parsed_input.display_host);
        let _ = writeln!(err, "Gateway URL:  {}", pending.gateway_origin);
        let _ = writeln!(
            err,
            "Organization: {} ({})",
            pending.org_name, pending.tenant_id
        );
        let _ = writeln!(err, "Trust key:    {}", pending.trust_root_thumbprint);
        let _ = writeln!(err, "SAS verification code: {}", pending.sas);
        let _ = writeln!(
            err,
            "Confirm that this exact 6-digit code matches the gateway Console."
        );
        let _ = err.flush();
    }

    let deadline = tokio::time::Instant::now() + Duration::from_secs(args.timeout_secs);
    if let Some(ref flag_path) = args.confirm_flag {
        while !flag_path.exists() {
            if tokio::time::Instant::now() >= deadline {
                let _ = std::fs::remove_file(paths.pending());
                bail!("timed out waiting for SAS confirmation flag");
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        let _ = std::fs::remove_file(flag_path);
    } else if !args.yes {
        write!(
            io::stderr(),
            "Does the 6-digit code match your Console? [y/N]: "
        )?;
        io::stderr().flush()?;
        let mut line = String::new();
        let read_n = match &mut confirm_source {
            SasConfirmSource::Stdin => io::stdin().lock().read_line(&mut line)?,
            SasConfirmSource::Tty(reader) => reader.read_line(&mut line)?,
            SasConfirmSource::NoneNeeded => 0,
        };
        if read_n == 0 {
            let _ = std::fs::remove_file(paths.pending());
            bail!(
                "input reached EOF before SAS confirmation; re-run interactively or pass --yes after verifying the 6-digit code"
            );
        }
        if !matches!(line.trim().to_ascii_lowercase().as_str(), "y" | "yes") {
            let _ = std::fs::remove_file(paths.pending());
            bail!("pairing cancelled by user");
        }
    }

    client
        .confirm_local(&pending.pairing_id, &pending.sas)
        .map_err(|e| anyhow::anyhow!("local SAS confirmation failed: {e}"))?;

    let enrollment = loop {
        let remaining_ms = deadline
            .saturating_duration_since(tokio::time::Instant::now())
            .as_millis() as u64;
        if remaining_ms == 0 {
            let _ = std::fs::remove_file(paths.pending());
            bail!("timed out waiting for admin confirmation in the gateway Console");
        }
        match client.collect(remaining_ms.min(5_000)).await {
            Ok(enr) => break enr,
            Err(e) => {
                let msg = e.to_string();
                if msg.contains("pending")
                    || msg.contains("not yet")
                    || msg.contains("timeout")
                    || msg.contains("409")
                    || msg.contains("202")
                {
                    tokio::time::sleep(Duration::from_millis(1_000)).await;
                    continue;
                }
                let _ = std::fs::remove_file(paths.pending());
                bail!("pairing collect failed: {e}");
            }
        }
    };

    let _ = std::fs::remove_file(paths.pending());
    let hpke =
        load_or_create_hpke_keypair(paths, &enrollment.outpost_id, enrollment.enrollment_gen)?;
    let desc = hpke.public_descriptor();
    let owner_pk_b64 = export_owner_signing_pubkey_b64(&enrollment)?;
    let gw_cfg = GatewayConfigFile {
        allowed_workspaces: workspaces.clone(),
        approval_mode: args.approval_mode,
        ca_bundle_path: args.ca_bundle.map(|p| p.display().to_string()),
        proxy_url: persistable_proxy,
        hpke_enc_kid: Some(desc.enc_kid.clone()),
        hpke_public_key_b64url: Some(desc.public_key_b64url.clone()),
        hpke_alg: Some(desc.alg.clone()),
        allow_insecure_loopback: args.allow_insecure_loopback,
        last_connected_unix: None,
        last_drain_unix: None,
    };
    write_json_0600(&paths.config(), &gw_cfg)?;

    let out = serde_json::json!({
        "event": "paired",
        "gateway_origin": enrollment.gateway_origin,
        "link_url": enrollment.link_url,
        "tenant_id": enrollment.tenant_id,
        "node_id": enrollment.outpost_id,
        "enrollment_gen": enrollment.enrollment_gen,
        "workspaces": workspaces,
        "hpke_enc_kid": desc.enc_kid,
        "hpke_public_key_b64url": desc.public_key_b64url,
        "owner_signing_pubkey_b64": owner_pk_b64,
    });
    if args.confirm_flag.is_some() {
        println!("{}", serde_json::to_string(&out)?);
    } else if json_output {
        println!("{}", serde_json::to_string_pretty(&out)?);
    } else {
        println!("Paired successfully!");
        println!("  Node ID:    {}", enrollment.outpost_id);
        println!("  Tenant:     {}", enrollment.tenant_id);
        println!("  Workspaces: {}", workspaces.join(", "));
        println!("  HPKE kid:   {}", desc.enc_kid);
        println!("Run `escurel gateway link` to connect this computer for phone access.");
    }
    Ok(())
}

pub(super) fn cmd_set_workspaces(
    args: SetWorkspacesArgs,
    paths: &GatewayPaths,
    json_output: bool,
) -> Result<()> {
    if args.allow_workspaces.is_empty() {
        bail!("at least one workspace must be specified");
    }
    let workspaces = resolve_workspaces(&args.allow_workspaces, None, None)?;
    let enr_store = FileEnrollmentStore::new(paths.enrollment(), true);
    let Some(_enrollment) = enr_store
        .load()
        .map_err(|e| anyhow::anyhow!("load enrollment: {e}"))?
    else {
        bail!("not paired with any escurel-gateway; run `escurel gateway pair <uri>` first");
    };
    let mut gw_cfg =
        read_json_opt::<GatewayConfigFile>(&paths.config())?.unwrap_or(GatewayConfigFile {
            allowed_workspaces: workspaces.clone(),
            approval_mode: CliApprovalMode::SoloConfirm,
            ca_bundle_path: None,
            proxy_url: None,
            hpke_enc_kid: None,
            hpke_public_key_b64url: None,
            hpke_alg: None,
            allow_insecure_loopback: false,
            last_connected_unix: None,
            last_drain_unix: None,
        });
    gw_cfg.allowed_workspaces = workspaces.clone();
    write_json_0600(&paths.config(), &gw_cfg)?;
    let out = serde_json::json!({
        "ok": true,
        "workspaces": workspaces,
    });
    if json_output {
        println!("{}", serde_json::to_string_pretty(&out)?);
    } else {
        println!("Updated shared workspaces: {}", workspaces.join(", "));
    }
    Ok(())
}

pub(super) fn cmd_status(paths: &GatewayPaths, json_output: bool) -> Result<()> {
    let enr_store = FileEnrollmentStore::new(paths.enrollment(), true);
    let enrollment = enr_store.load().ok().flatten();
    let gw_cfg = read_json_opt::<GatewayConfigFile>(&paths.config())
        .ok()
        .flatten();
    let pending = read_json_opt::<PendingSasFile>(&paths.pending())
        .ok()
        .flatten();
    let link_pid = std::fs::read_to_string(paths.link_pid())
        .ok()
        .and_then(|s| s.trim().parse::<u32>().ok())
        .filter(|pid| pid_is_alive(*pid));
    let owner_signing_pubkey_b64 = enrollment
        .as_ref()
        .and_then(|e| export_owner_signing_pubkey_b64(e).ok());

    let value = serde_json::json!({
        "paired": enrollment.is_some(),
        "link_running": link_pid.is_some(),
        "link_pid": link_pid,
        "gateway_origin": enrollment.as_ref().map(|e| e.gateway_origin.as_str()),
        "link_url": enrollment.as_ref().map(|e| e.link_url.as_str()),
        "tenant_id": enrollment.as_ref().map(|e| e.tenant_id.as_str()),
        "node_id": enrollment.as_ref().map(|e| e.outpost_id.as_str()),
        "enrollment_gen": enrollment.as_ref().map(|e| e.enrollment_gen),
        "workspaces": gw_cfg.as_ref().map(|c| c.allowed_workspaces.clone()).unwrap_or_default(),
        "approval_mode": gw_cfg.as_ref().map(|c| c.approval_mode),
        "hpke_enc_kid": gw_cfg.as_ref().and_then(|c| c.hpke_enc_kid.as_deref()),
        "hpke_public_key_b64url": gw_cfg.as_ref().and_then(|c| c.hpke_public_key_b64url.as_deref()),
        "owner_signing_pubkey_b64": owner_signing_pubkey_b64,
        "last_connected_unix": gw_cfg.as_ref().and_then(|c| c.last_connected_unix),
        "last_drain_unix": gw_cfg.as_ref().and_then(|c| c.last_drain_unix),
        "pending_sas": pending.map(|p| serde_json::json!({
            "pairing_id": p.pairing_id,
            "sas": p.sas,
            "gateway_origin": p.gateway_origin,
            "org_name": p.org_name,
        })),
    });

    if json_output {
        println!("{}", serde_json::to_string_pretty(&value)?);
    } else if let Some(ref enr) = enrollment {
        println!("Cloud Gateway: paired");
        println!("  Origin:  {}", enr.gateway_origin);
        println!("  Node ID: {}", enr.outpost_id);
        println!("  Tenant:  {}", enr.tenant_id);
        if let Some(ref cfg) = gw_cfg
            && !cfg.allowed_workspaces.is_empty()
        {
            println!("  Workspaces: {}", cfg.allowed_workspaces.join(", "));
        }
        println!(
            "  Relay:   {}",
            if link_pid.is_some() {
                "connected/running"
            } else {
                "stopped"
            }
        );
    } else {
        println!("Cloud Gateway: not paired");
    }
    Ok(())
}

pub(super) fn cmd_unpair(paths: &GatewayPaths, json_output: bool) -> Result<()> {
    let stopped = stop_running_link(&paths.link_pid());
    for file in [
        paths.enrollment(),
        paths.config(),
        paths.replay(),
        paths.hpke_key(),
        paths.pending(),
        paths.sender_devices(),
        paths.revocations(),
        paths.drop_ledger(),
        paths.link_pid(),
        paths.link_lock(),
    ] {
        let _ = std::fs::remove_file(file);
    }
    let _ = std::fs::remove_dir_all(paths.drops_dir());
    let _ = std::fs::remove_dir_all(paths.ingest_dir());
    let out = serde_json::json!({
        "unpaired": true,
        "stopped_link": stopped,
    });
    if json_output {
        println!("{}", serde_json::to_string_pretty(&out)?);
    } else {
        println!("Unpaired from cloud gateway. Your local knowledge base files were not touched.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairing_uri_normalization_and_workspace_validation() {
        use escurel_link_adapter::normalize_escurel_pairing_uri;
        let uri =
            "escurel-pair://v2?gw=https://gw.test&c=ABC123&k=0123456789abcdef0123456789abcdef";
        let norm = normalize_escurel_pairing_uri(uri).unwrap();
        assert!(norm.starts_with("epl-pair://v2?"));
        assert!(normalize_escurel_pairing_uri("http://bad#frag").is_err());

        let ws = resolve_workspaces(&["team-ops".to_owned()], None, None).unwrap();
        assert_eq!(ws, vec!["team-ops".to_owned()]);
        assert!(resolve_workspaces(&["../bad".to_owned()], None, None).is_err());
    }

    #[test]
    fn read_pairing_uri_from_reader_handles_stdin_crlf_empty_and_oversized() {
        let ok = read_pairing_uri_from_reader(std::io::Cursor::new(
            b"https://gateway.escurel.io/pair#v=3&purpose=escurel.node\r\n",
        ))
        .unwrap();
        assert_eq!(
            ok,
            "https://gateway.escurel.io/pair#v=3&purpose=escurel.node"
        );
        assert!(read_pairing_uri_from_reader(std::io::Cursor::new(b"   \n")).is_err());
        let huge = vec![b'a'; MAX_STDIN_PAIR_URI_BYTES + 16];
        assert!(read_pairing_uri_from_reader(std::io::Cursor::new(huge)).is_err());
    }

    #[test]
    fn prepare_sas_confirmation_requires_tty_before_claim_when_stdin_non_tty() {
        // 1) --yes or --confirm-flag does not require a TTY.
        assert!(matches!(
            prepare_sas_confirmation_source(false, true, false, || {
                Err(io::Error::new(io::ErrorKind::NotFound, "no tty"))
            })
            .unwrap(),
            SasConfirmSource::NoneNeeded
        ));

        // 2) Non-stdin interactive terminal uses stdin directly.
        assert!(matches!(
            prepare_sas_confirmation_source(true, false, true, || {
                Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    "should not be called",
                ))
            })
            .unwrap(),
            SasConfirmSource::Stdin
        ));

        // 3) --stdin piped without controlling TTY fails BEFORE claiming token.
        let err = match prepare_sas_confirmation_source(true, true, false, || {
            Err(io::Error::new(io::ErrorKind::NotFound, "ENXIO"))
        }) {
            Ok(_) => panic!("piped --stdin with no /dev/tty must fail before claim"),
            Err(e) => e,
        };
        assert!(
            err.to_string().contains("pairing code was not consumed"),
            "unexpected error: {err}"
        );

        // 4) Non-TTY controlling file (e.g., regular file returned instead of real TTY) also fails closed.
        let tmp = tempfile::NamedTempFile::new().unwrap();
        let err2 = match prepare_sas_confirmation_source(true, true, false, || {
            std::fs::File::open(tmp.path())
        }) {
            Ok(_) => panic!("regular non-TTY file must not satisfy TTY check"),
            Err(e) => e,
        };
        assert!(err2.to_string().contains("--yes"));
    }
}
