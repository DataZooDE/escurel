//! Outbound relay link lifecycle (`cmd_link`), instance lock guard, and relay event loop.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use anyhow::{Context, Result, bail};
use clap::Args;
use datazoo_link_core::LocalSigner;
use datazoo_link_node::{
    CloudEnrollment, DEFAULT_MAX_REPLAY_ENTRIES, EnrollmentStore, FileEnrollmentStore,
    FileReplayLedger, HyperlessHttpClient, ProxyRoute, RelayEvent, RelayLinkClient,
    RelayLinkConfig, make_proxy_auths, make_proxy_resolver, proxy_source_id,
};
use escurel_link_adapter::{
    ChunkedIngestService, EscurelLinkDispatcher, EscurelPolicyConfig, EscurelTrustPolicy,
    FileIngestStore, OfflineDropDrainer, default_read_only_tools,
};
use escurel_local::{create_dir_0700, write_secret_0600};
use tokio::sync::Notify;

use super::config::{
    CliApprovalMode, GatewayConfigFile, GatewayPaths, now_unix_s, pid_is_alive, read_json_opt,
    resolve_gateway_proxy_config, resolve_link_workspaces, write_json_0600,
};
use super::drain::{
    DRAIN_RETRY_INTERVAL_SECS, FileDropCommitSink, FileRevocationStore, GatewayDropClient,
    run_drain_serialized,
};
use super::drop_keys::{
    GatewayBootstrapContext, ReloadingSenderDirectory, load_or_create_hpke_keypair,
    load_sender_keys,
};
use super::forwarding::{
    ForwardingIngestStore, LocalAclChecker, LocalMcpBackend, OpenEventHintSource, StderrAuditSink,
};
use super::local_http::{
    LocalEndpointResolver, MAX_LOCAL_INGEST_RAW_BYTES, build_loopback_reqwest_client,
};
use crate::local;

const ALLOWED_LINK_CHANNELS: &[&str] = &["mcp", "events", "ingest", "drop"];

#[derive(Args, Debug)]
pub struct LinkArgs {
    /// Optional custom PEM CA bundle for self-hosted gateways (never disables TLS verification).
    #[arg(long)]
    pub ca_bundle: Option<PathBuf>,
    /// Optional outbound HTTP CONNECT proxy URL.
    #[arg(long)]
    pub proxy: Option<String>,
    /// Override allowed workspaces for this link session (repeatable or comma-separated).
    #[arg(
        long = "allow-workspace",
        visible_alias = "workspaces",
        value_delimiter = ','
    )]
    pub allow_workspaces: Vec<String>,
    /// Run a single offline-drop drain cycle (revocation-first barrier) and exit.
    #[arg(long)]
    pub drain_only: bool,
    /// Stop cleanly when this flag file appears.
    #[arg(long)]
    pub stop_flag: Option<PathBuf>,
    /// Trigger wake / offline-drop drain whenever this file's contents change.
    #[arg(long)]
    pub wake_flag: Option<PathBuf>,
    /// Allow plain `http://`/`ws://` on loopback hosts ONLY (testing).
    #[arg(long, hide = true)]
    pub allow_insecure_loopback: bool,
}

struct LinkInstanceGuard {
    pid_path: PathBuf,
    lock_file: std::fs::File,
}

impl LinkInstanceGuard {
    fn acquire(pid_path: PathBuf, lock_path: PathBuf) -> Result<Self> {
        if let Some(parent) = lock_path.parent() {
            create_dir_0700(parent)?;
        }
        let mut opts = std::fs::OpenOptions::new();
        opts.read(true).write(true).create(true).truncate(false);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            opts.mode(0o600);
        }
        let lock_file = opts
            .open(&lock_path)
            .with_context(|| format!("open {}", lock_path.display()))?;
        lock_file.try_lock().map_err(|_| {
            anyhow::anyhow!(
                "another `escurel gateway link` or drain process holds {}",
                lock_path.display()
            )
        })?;
        if let Ok(existing) = std::fs::read_to_string(&pid_path)
            && let Ok(pid) = existing.trim().parse::<u32>()
            && pid != std::process::id()
            && pid_is_alive(pid)
        {
            bail!("another `escurel gateway link` process is already running (pid={pid})");
        }
        let _ = write_secret_0600(&pid_path, &std::process::id().to_string());
        Ok(Self {
            pid_path,
            lock_file,
        })
    }
}

impl Drop for LinkInstanceGuard {
    fn drop(&mut self) {
        // Remove link.pid while still holding the exclusive OS lock, then unlock.
        // Intentionally keep `link.lock` on disk (matching `escurel-local/src/lock.rs`):
        // unlinking a Unix flock file opens an acquire race where two concurrent link
        // starts can lock different inodes simultaneously.
        let _ = std::fs::remove_file(&self.pid_path);
        let _ = self.lock_file.unlock();
    }
}

fn load_link_enrollment_and_config(
    paths: &GatewayPaths,
    allow_insecure: bool,
) -> Result<(
    Arc<FileEnrollmentStore>,
    CloudEnrollment,
    GatewayConfigFile,
    bool,
)> {
    let gw_cfg =
        read_json_opt::<GatewayConfigFile>(&paths.config())?.unwrap_or(GatewayConfigFile {
            allowed_workspaces: vec!["personal".to_owned()],
            approval_mode: CliApprovalMode::SoloConfirm,
            ca_bundle_path: None,
            proxy_url: None,
            hpke_enc_kid: None,
            hpke_public_key_b64url: None,
            hpke_alg: None,
            allow_insecure_loopback: allow_insecure,
            last_connected_unix: None,
            last_drain_unix: None,
        });
    let effective_insecure = allow_insecure || gw_cfg.allow_insecure_loopback;
    let enr_store = Arc::new(FileEnrollmentStore::new(
        paths.enrollment(),
        effective_insecure,
    ));
    let Some(enrollment): Option<CloudEnrollment> = enr_store
        .load()
        .map_err(|e| anyhow::anyhow!("load enrollment: {e}"))?
    else {
        bail!("not paired with any escurel-gateway; run `escurel gateway pair <uri>` first");
    };
    Ok((enr_store, enrollment, gw_cfg, effective_insecure))
}

pub(super) async fn cmd_link(
    args: LinkArgs,
    cli_server: Option<&str>,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
    cfg: Option<&local::LocalConfig>,
    paths: &GatewayPaths,
) -> Result<()> {
    let (enr_store, enrollment, gw_cfg, effective_insecure) =
        load_link_enrollment_and_config(paths, args.allow_insecure_loopback)?;
    let ca_bundle = args
        .ca_bundle
        .or_else(|| gw_cfg.ca_bundle_path.as_deref().map(PathBuf::from));
    let proxy_cfg = resolve_gateway_proxy_config(
        args.proxy.as_deref(),
        gw_cfg.proxy_url.as_deref(),
        ca_bundle.as_deref(),
        cfg,
    )?;
    let proxy_resolver = make_proxy_resolver(&proxy_cfg);
    let proxy_auths = make_proxy_auths(&proxy_cfg);
    let workspaces = resolve_link_workspaces(&args.allow_workspaces, cli_workspace, &gw_cfg, cfg)?;
    let allowed_ws: BTreeSet<String> = workspaces.iter().cloned().collect();

    // Reuse `local::resolve_local_info` so we follow live `server.lock` fallback ports and ONLY
    // attach the local owner bearer token when held `server.lock` proves daemon ownership!
    let local_info = local::resolve_local_info(cli_server, None, cli_workspace, cli_config)?;
    let local_server_url = local_info.base_url.trim_end_matches('/').to_owned();
    let local_token = local_info.token;

    let signer = Arc::new(
        LocalSigner::from_pem(&enrollment.outpost_privkey_pem)
            .map_err(|e| anyhow::anyhow!("load node signing key: {e}"))?,
    );
    let hpke = Arc::new(load_or_create_hpke_keypair(
        paths,
        &enrollment.outpost_id,
        enrollment.enrollment_gen,
    )?);
    let _sender_check = load_sender_keys(paths)?;
    let sender_keys = Arc::new(ReloadingSenderDirectory {
        path: paths.sender_devices(),
    });

    let gw_http = Arc::new(HyperlessHttpClient::with_resolver(
        proxy_resolver.clone(),
        proxy_auths.clone(),
        proxy_cfg.ca_bundle_path.clone(),
        effective_insecure,
    ));
    let local_client = build_loopback_reqwest_client(Duration::from_secs(60))?;
    let acl = Arc::new(LocalAclChecker {
        allowed: allowed_ws.clone(),
    });
    let endpoint_resolver = LocalEndpointResolver {
        cli_server: cli_server.map(str::to_owned),
        cli_workspace: cli_workspace.map(str::to_owned),
        cli_config: cli_config.map(Path::to_path_buf),
    };
    let rev_store = Arc::new(FileRevocationStore::open(paths.revocations())?);
    let commit_sink = Arc::new(FileDropCommitSink::open(
        paths.drop_ledger(),
        local_client.clone(),
        Some(endpoint_resolver.clone()),
        local_server_url.clone(),
        local_token.clone(),
        enrollment.tenant_id.clone(),
    )?);
    let gw_drop_client = Arc::new(GatewayDropClient {
        client: gw_http,
        gateway_origin: enrollment.gateway_origin.clone(),
        tenant_id: enrollment.tenant_id.clone(),
        node_id: enrollment.outpost_id.clone(),
        enrollment_gen: enrollment.enrollment_gen,
        privkey_pem: enrollment.outpost_privkey_pem.clone(),
        ca_bundle_path: proxy_cfg.ca_bundle_path.clone(),
    });
    let sender_drain_notify = Arc::new(Notify::new());
    let bootstrap_ctx = Arc::new(GatewayBootstrapContext {
        gateway_origin: enrollment.gateway_origin.clone(),
        tenant_id: enrollment.tenant_id.clone(),
        node_id: enrollment.outpost_id.clone(),
        enrollment_gen: enrollment.enrollment_gen,
        signer: signer.clone(),
        hpke: hpke.clone(),
        sender_devices_path: paths.sender_devices(),
        sender_lock: Arc::new(Mutex::new(())),
        seen_nonces: Arc::new(Mutex::new(BTreeMap::new())),
        drain_notify: Some(sender_drain_notify.clone()),
    });
    let drainer = Arc::new(OfflineDropDrainer::new(
        enrollment.tenant_id.clone(),
        enrollment.outpost_id.clone(),
        hpke,
        signer.clone(),
        gw_drop_client,
        rev_store,
        sender_keys,
        acl.clone(),
        commit_sink,
        escurel_link_adapter::DEFAULT_MAX_OFFLINE_AGE_SEC,
    ));
    let drain_lock = Arc::new(tokio::sync::Mutex::new(()));

    if args.drain_only {
        let _drain_guard = LinkInstanceGuard::acquire(paths.link_pid(), paths.link_lock())?;
        let (seq, total, acked, nacked) = run_drain_serialized(
            &drain_lock,
            &drainer,
            &paths.config(),
            &paths.sender_devices(),
        )
        .await?;
        println!(
            "{}",
            serde_json::to_string_pretty(&serde_json::json!({
                "revocation_seq": seq,
                "total": total,
                "acked": acked,
                "nacked": nacked,
            }))?
        );
        return Ok(());
    }

    let _link_guard = LinkInstanceGuard::acquire(paths.link_pid(), paths.link_lock())?;
    let ingest_dir = paths.ingest_dir();
    let file_ingest = Arc::new(
        FileIngestStore::new(&ingest_dir).map_err(|e| anyhow::anyhow!("open ingest store: {e}"))?,
    );
    let ingest_store = Arc::new(ForwardingIngestStore {
        inner: file_ingest,
        staging_root: ingest_dir.join("staging"),
        client: local_client.clone(),
        endpoint_resolver: Some(endpoint_resolver),
        local_server_url: local_server_url.clone(),
        local_token: local_token.clone(),
        tenant_id: enrollment.tenant_id.clone(),
        upload_subjects: Mutex::new(BTreeMap::new()),
        event_subjects: Mutex::new(BTreeMap::new()),
    });
    let ingest = Arc::new(
        ChunkedIngestService::new(enrollment.outpost_id.clone(), signer, ingest_store)
            .with_max_total_bytes(MAX_LOCAL_INGEST_RAW_BYTES as u64),
    );
    let sse_keepalive = Arc::new(Notify::new());
    let dispatcher = Arc::new(EscurelLinkDispatcher::new(
        Arc::new(LocalMcpBackend {
            client: local_client,
            cli_server: cli_server.map(str::to_owned),
            cli_workspace: cli_workspace.map(str::to_owned),
            cli_config: cli_config.map(Path::to_path_buf),
            fallback_url: local_server_url,
            fallback_token: local_token,
            tenant_id: enrollment.tenant_id.clone(),
            bootstrap: Some(bootstrap_ctx),
        }),
        Arc::new(OpenEventHintSource {
            keepalive: sse_keepalive.clone(),
        }),
        ingest,
        Arc::new(StderrAuditSink),
    ));
    let policy = Arc::new(EscurelTrustPolicy::new(EscurelPolicyConfig {
        approval_mode: gw_cfg.approval_mode.into(),
        allowed_workspaces: allowed_ws,
        acl_checker: acl,
        trust_bundle: Some(enrollment.trust_bundle.clone()),
        read_only_tools: default_read_only_tools(),
    }));
    let replay = Arc::new(
        FileReplayLedger::new(paths.replay(), DEFAULT_MAX_REPLAY_ENTRIES, None)
            .map_err(|e| anyhow::anyhow!("open replay ledger: {e}"))?,
    );

    let cfg_path_for_ev = paths.config();
    let sender_path_ev = paths.sender_devices();
    let drainer_for_ev = drainer.clone();
    let drain_lock_ev = drain_lock.clone();
    let rt_handle = tokio::runtime::Handle::current();
    let link_cfg = RelayLinkConfig {
        link_url: enrollment.link_url.clone(),
        allow_insecure_transport: effective_insecure,
        outpost_version: env!("CARGO_PKG_VERSION").to_owned(),
        allowed_res: workspaces.clone(),
        allowed_channels: ALLOWED_LINK_CHANNELS
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
        ca_bundle_path: proxy_cfg.ca_bundle_path.clone(),
        proxy_resolver: Some(proxy_resolver),
        proxy_auths,
        on_event: Some(Arc::new(move |ev| match ev {
            RelayEvent::Ready {
                session_id,
                bundle_version,
            } => {
                if let Ok(Some(mut c)) = read_json_opt::<GatewayConfigFile>(&cfg_path_for_ev) {
                    c.last_connected_unix = Some(now_unix_s());
                    let _ = write_json_0600(&cfg_path_for_ev, &c);
                }
                let _ = writeln!(
                    io::stderr(),
                    "{}",
                    serde_json::json!({
                        "event": "ready",
                        "session_id": session_id,
                        "bundle_version": bundle_version,
                    })
                );
                let d = drainer_for_ev.clone();
                let dl = drain_lock_ev.clone();
                let cp = cfg_path_for_ev.clone();
                let sp = sender_path_ev.clone();
                rt_handle.spawn(async move {
                    if let Err(e) = run_drain_serialized(&dl, &d, &cp, &sp).await {
                        let _ = writeln!(
                            io::stderr(),
                            "{}",
                            serde_json::json!({ "event": "drain_error", "error": e.to_string() })
                        );
                    }
                });
            }
            RelayEvent::WakeTriggerProcessed => {
                let d = drainer_for_ev.clone();
                let dl = drain_lock_ev.clone();
                let cp = cfg_path_for_ev.clone();
                let sp = sender_path_ev.clone();
                rt_handle.spawn(async move {
                    if let Err(e) = run_drain_serialized(&dl, &d, &cp, &sp).await {
                        let _ = writeln!(
                            io::stderr(),
                            "{}",
                            serde_json::json!({ "event": "drain_error", "error": e.to_string() })
                        );
                    }
                });
            }
            RelayEvent::Disconnected { reason } => {
                let _ = writeln!(
                    io::stderr(),
                    "{}",
                    serde_json::json!({ "event": "disconnected", "reason": reason })
                );
            }
            RelayEvent::ClockSkewDetected { message } => {
                let _ = writeln!(
                    io::stderr(),
                    "{}",
                    serde_json::json!({ "event": "clock_skew", "message": message })
                );
            }
            RelayEvent::TrustUpdated { bundle_version } => {
                let _ = writeln!(
                    io::stderr(),
                    "{}",
                    serde_json::json!({ "event": "trust_updated", "bundle_version": bundle_version })
                );
            }
            RelayEvent::ProxyResolved(res) => {
                let endpoint = res.routes.iter().find_map(|r| match r {
                    ProxyRoute::Via(ep) => Some(ep.display_addr()),
                    ProxyRoute::Direct => None,
                });
                let _ = writeln!(
                    io::stderr(),
                    "{}",
                    serde_json::json!({
                        "event": "proxy_resolved",
                        "source": proxy_source_id(res.source),
                        "source_label": res.source_label,
                        "endpoint": endpoint,
                        "warning": res.warning,
                    })
                );
            }
            RelayEvent::StateChanged(_) => {}
        })),
        ..Default::default()
    };

    let client = Arc::new(RelayLinkClient::new(
        enr_store, replay, None, dispatcher, policy, link_cfg, None,
    ));
    let wake_handle = client.wake_handle();
    let stop_client = client.clone();
    let stop_flag = args.stop_flag.clone();
    let wake_flag = args.wake_flag.clone();

    // Periodic retry tick (plus immediate wakeup when a new sender device bootstraps).
    let retry_drainer = drainer.clone();
    let retry_lock = drain_lock.clone();
    let retry_cfg = paths.config();
    let retry_sender = paths.sender_devices();
    let retry_notify = sender_drain_notify;
    let retry_task = tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(DRAIN_RETRY_INTERVAL_SECS));
        tick.tick().await;
        loop {
            tokio::select! {
                _ = tick.tick() => {}
                _ = retry_notify.notified() => {}
            }
            if let Err(e) =
                run_drain_serialized(&retry_lock, &retry_drainer, &retry_cfg, &retry_sender).await
            {
                let _ = writeln!(
                    io::stderr(),
                    "{}",
                    serde_json::json!({ "event": "drain_error", "error": e.to_string() })
                );
            }
        }
    });

    tokio::spawn(async move {
        let mut last_wake = String::new();
        let mut interval = tokio::time::interval(Duration::from_millis(200));
        loop {
            interval.tick().await;
            if let Some(ref sf) = stop_flag
                && sf.exists()
            {
                let _ = std::fs::remove_file(sf);
                stop_client.request_stop();
                break;
            }
            if let Some(ref wf) = wake_flag
                && let Ok(content) = std::fs::read_to_string(wf)
                && !content.is_empty()
                && content != last_wake
            {
                last_wake = content;
                wake_handle.notify_wake_or_network_change();
            }
        }
    });

    let sig_client = client.clone();
    tokio::spawn(async move {
        #[cfg(unix)]
        {
            use tokio::signal::unix::{SignalKind, signal};
            if let Ok(mut term) = signal(SignalKind::terminate()) {
                tokio::select! {
                    _ = tokio::signal::ctrl_c() => {}
                    _ = term.recv() => {}
                }
            } else {
                let _ = tokio::signal::ctrl_c().await;
            }
        }
        #[cfg(not(unix))]
        {
            let _ = tokio::signal::ctrl_c().await;
        }
        sig_client.request_stop();
    });

    client.run().await;
    retry_task.abort();
    sse_keepalive.notify_waiters();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_link_enrollment_honors_persisted_allow_insecure_loopback_and_fails_closed() {
        use datazoo_link_core::CoreSigner;
        let tmp = tempfile::TempDir::new().expect("tempdir");
        let paths = GatewayPaths::new(tmp.path());
        create_dir_0700(&paths.root).expect("create gateway dir");
        let root_signer = datazoo_link_core::LocalSigner::generate().expect("root signer");
        let online_signer = datazoo_link_core::LocalSigner::generate().expect("online signer");
        let node_pem =
            datazoo_link_core::ec_private_pem(&datazoo_link_core::ec_generate()).expect("node pem");
        let enrollment = CloudEnrollment {
            gateway_origin: "http://127.0.0.1:8080".to_owned(),
            link_url: "ws://127.0.0.1:8080/datazoo-link/v1/link".to_owned(),
            tenant_id: "t_loop".to_owned(),
            org_name: "Loop".to_owned(),
            outpost_id: "node_loop".to_owned(),
            enrollment_gen: 1,
            account_issuer: "http://127.0.0.1:8080".to_owned(),
            owner_sub: "u_loop".to_owned(),
            outpost_privkey_pem: node_pem,
            trust_bundle: datazoo_link_core::TrustBundle {
                issuer: "http://127.0.0.1:8080".to_owned(),
                tenant_id: "t_loop".to_owned(),
                bundle_version: 1,
                issued_at: 1_700_000_000,
                not_after: 1_900_000_000,
                root_keys: root_signer.public_keys(),
                keys: online_signer.public_keys(),
                revoked_kids: vec![],
            },
            active: true,
        };
        // Persist using allow_insecure=true just like `escurel gateway pair --allow-insecure-loopback`.
        FileEnrollmentStore::new(paths.enrollment(), true)
            .save_atomic(&enrollment)
            .expect("save loopback enrollment");

        // Persisted config allows loopback -> bare `cmd_link` (`allow_insecure = false`) succeeds.
        let cfg_allow = GatewayConfigFile {
            allowed_workspaces: vec!["personal".to_owned()],
            approval_mode: CliApprovalMode::SoloConfirm,
            ca_bundle_path: None,
            proxy_url: None,
            hpke_enc_kid: None,
            hpke_public_key_b64url: None,
            hpke_alg: None,
            allow_insecure_loopback: true,
            last_connected_unix: None,
            last_drain_unix: None,
        };
        write_json_0600(&paths.config(), &cfg_allow).expect("write cfg_allow");
        let (_, loaded, _, effective) =
            load_link_enrollment_and_config(&paths, false).expect("should honor persisted flag");
        assert!(effective);
        assert_eq!(loaded.gateway_origin, "http://127.0.0.1:8080");

        // Persisted config disallows loopback -> bare `cmd_link` MUST fail closed.
        let cfg_deny = GatewayConfigFile {
            allow_insecure_loopback: false,
            ..cfg_allow
        };
        write_json_0600(&paths.config(), &cfg_deny).expect("write cfg_deny");
        let err = match load_link_enrollment_and_config(&paths, false) {
            Ok(_) => panic!("must reject http:// when allow_insecure_loopback is false"),
            Err(e) => e,
        };
        assert!(
            err.to_string().contains("https://"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn link_instance_guard_keeps_lock_file_on_disk_after_drop() {
        let tmp = tempfile::TempDir::new().unwrap();
        let pid_path = tmp.path().join("link.pid");
        let lock_path = tmp.path().join("link.lock");

        let guard1 = LinkInstanceGuard::acquire(pid_path.clone(), lock_path.clone()).unwrap();
        assert!(pid_path.exists());
        assert!(lock_path.exists());
        assert!(
            LinkInstanceGuard::acquire(pid_path.clone(), lock_path.clone()).is_err(),
            "concurrent acquire must fail while lock is held"
        );
        #[cfg(unix)]
        let ino1 = {
            use std::os::unix::fs::MetadataExt as _;
            std::fs::metadata(&lock_path).unwrap().ino()
        };

        drop(guard1);
        assert!(!pid_path.exists(), "link.pid should be removed on drop");
        assert!(
            lock_path.exists(),
            "link.lock MUST remain on disk on drop to prevent Unix flock-unlink inode races"
        );

        let guard2 = LinkInstanceGuard::acquire(pid_path.clone(), lock_path.clone()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::MetadataExt as _;
            let ino2 = std::fs::metadata(&lock_path).unwrap().ino();
            assert_eq!(ino1, ino2, "re-acquiring must lock the exact same inode");
        }
        drop(guard2);
    }
}
