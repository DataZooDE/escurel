#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use async_trait::async_trait;
use datazoo_link_core::{
    b64std_encode, parse_strict_json, sha256_hex, AssertionClaims, Clock, Frame, FrameType,
    JsonValue,
};
use datazoo_link_node::{
    make_proxy_auths, make_proxy_resolver, CloudEnrollment, DispatchContext, FileEnrollmentStore,
    FileReplayLedger, FrameSender, HyperlessHttpClient, LoopbackDispatcher, McpCallMeta,
    NodeTrustPolicy, PairingClaimRequest, PairingClient, PairingClientConfig, ProxyConfig,
    ProxyMode, RelayEvent, RelayLinkClient, RelayLinkConfig, TrustDecision,
    DEFAULT_MAX_REPLAY_ENTRIES,
};
use tokio::sync::Mutex;

struct SkewedClock {
    offset_s: i64,
}

impl Clock for SkewedClock {
    fn now_ms(&self) -> i64 {
        let base = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
            .unwrap_or(0);
        base.saturating_add(self.offset_s.saturating_mul(1000))
    }
}

struct AllowAllNodePolicy;

impl NodeTrustPolicy for AllowAllNodePolicy {
    fn authorize_mcp(
        &self,
        _enrollment: &CloudEnrollment,
        claims: &AssertionClaims,
        _meta: &McpCallMeta,
    ) -> TrustDecision {
        TrustDecision {
            allowed: true,
            paired_subject: format!("paired:{}", claims.sub),
            effective_issuer: claims.iss.clone(),
            effective_subject: claims.sub.clone(),
            roles: vec!["reader".to_owned()],
            is_admin: false,
            ..Default::default()
        }
    }
}

struct ProbeDispatcher {
    mode: Arc<Mutex<String>>,
}

#[async_trait]
impl LoopbackDispatcher for ProbeDispatcher {
    async fn dispatch_mcp(
        &self,
        stream_id: u64,
        authz: TrustDecision,
        _req_frame: Frame,
        body: Vec<u8>,
        sender: FrameSender,
        ctx: DispatchContext,
    ) {
        let parsed = parse_strict_json(if body.is_empty() { b"{}" } else { &body }).ok();
        let rpc_id = parsed
            .as_ref()
            .and_then(|v| v.get("id"))
            .map(JsonValue::to_serde_json)
            .unwrap_or_else(|| serde_json::json!(1));
        let method = parsed
            .as_ref()
            .and_then(|v| v.get("method"))
            .and_then(JsonValue::as_str)
            .unwrap_or("")
            .to_owned();

        let mode = { self.mode.lock().await.clone() };
        if mode == "drop" && method == "tools/call" {
            let mut hdr = Frame::new(FrameType::Res);
            hdr.stream_id = stream_id;
            hdr.http_status = 200;
            hdr.headers
                .insert("content-type".to_owned(), "application/json".to_owned());
            hdr.eof = false;
            let _ = sender.send(hdr).await;

            let mut ch = Frame::new(FrameType::Chunk);
            ch.stream_id = stream_id;
            ch.payload_b64 = b64std_encode(br#"{"jsonrpc":"2.0","id":3,"partial":""#);
            ch.eof = false;
            let _ = sender.send(ch).await;

            println!("{}", serde_json::json!({ "event": "partial_sent" }));
            *self.mode.lock().await = "normal".to_owned();

            for _ in 0..500 {
                if ctx.cancelled.load(Ordering::Acquire) {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            return;
        }

        if mode == "slow" && method == "tools/call" {
            let big = "S".repeat(1280 << 10);
            let resp = serde_json::json!({
                "jsonrpc": "2.0",
                "id": rpc_id,
                "result": {
                    "content": [{ "type": "text", "text": big }]
                }
            });
            let serialized = serde_json::to_vec(&resp).unwrap();
            let mut hdr = Frame::new(FrameType::Res);
            hdr.stream_id = stream_id;
            hdr.http_status = 200;
            hdr.headers
                .insert("content-type".to_owned(), "application/json".to_owned());
            hdr.eof = false;
            if !sender.send(hdr).await {
                return;
            }

            let chunk_size = 128 << 10;
            let mut off = 0usize;
            while off < serialized.len() {
                if ctx.cancelled.load(Ordering::Acquire) {
                    return;
                }
                let n = chunk_size.min(serialized.len() - off);
                if let Some(ref credit) = ctx.credit {
                    if !credit.wait_and_consume(n).await {
                        return;
                    }
                }
                let mut ch = Frame::new(FrameType::Chunk);
                ch.stream_id = stream_id;
                ch.payload_b64 = b64std_encode(&serialized[off..off + n]);
                ch.eof = off + n == serialized.len();
                if !sender.send(ch).await {
                    return;
                }
                off += n;
                tokio::time::sleep(Duration::from_millis(5)).await;
            }
            return;
        }

        let resp = serde_json::json!({
            "jsonrpc": "2.0",
            "id": rpc_id,
            "result": {
                "content": [{ "type": "text", "text": format!("pong:{}", authz.paired_subject) }]
            }
        });
        let mut res = Frame::new(FrameType::Res);
        res.stream_id = stream_id;
        res.http_status = 200;
        res.headers
            .insert("content-type".to_owned(), "application/json".to_owned());
        res.payload_b64 = b64std_encode(&serde_json::to_vec(&resp).unwrap());
        res.eof = true;
        let _ = sender.send(res).await;
    }

    fn build_catalog_snapshot(&self) -> serde_json::Value {
        let tools = serde_json::json!([
            { "name": "core.ping", "description": "Rust datazoo-link-node probe ping" }
        ]);
        let tools_str = serde_json::to_string(&tools).unwrap();
        serde_json::json!({
            "catalog_hash": sha256_hex(tools_str.as_bytes()),
            "policy_fp": "aabbccddeeff",
            "sap_sid": "DEV",
            "sap_client": "100",
            "tools": tools
        })
    }
}

fn write_atomic(path: &Path, content: &str) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, content)?;
    std::fs::rename(&tmp, path)?;
    Ok(())
}

fn parse_proxy(arg: &str) -> ProxyConfig {
    if arg.is_empty() || arg == "direct" {
        ProxyConfig {
            mode: ProxyMode::Direct,
            ..Default::default()
        }
    } else {
        ProxyConfig {
            mode: ProxyMode::Manual,
            manual_url: Some(arg.to_owned()),
            ..Default::default()
        }
    }
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 2 {
        eprintln!("usage: rust_node_probe <pair|run> ...");
        std::process::exit(2);
    }

    match args[1].as_str() {
        "pair" => {
            if args.len() < 8 {
                eprintln!("usage: rust_node_probe pair <pairing_string> <pending_json> <confirm_flag> <enrollment_json> <ca_pem> <proxy_url> [clock_skew_s]");
                std::process::exit(2);
            }
            let pairing_string = &args[2];
            let pending_path = PathBuf::from(&args[3]);
            let confirm_path = PathBuf::from(&args[4]);
            let enr_path = PathBuf::from(&args[5]);
            let ca_pem = PathBuf::from(&args[6]);
            let proxy = parse_proxy(&args[7]);
            let skew_s: i64 = args.get(8).and_then(|s| s.parse().ok()).unwrap_or(0);

            let clock = Arc::new(SkewedClock { offset_s: skew_s });
            let http = Arc::new(HyperlessHttpClient::new(&proxy, false));
            let store = Arc::new(FileEnrollmentStore::new(&enr_path, false));
            let replay_path = enr_path.with_extension("replay.json");
            let replay = Arc::new(
                FileReplayLedger::new(&replay_path, DEFAULT_MAX_REPLAY_ENTRIES, Some(clock.clone()))
                    .expect("replay ledger"),
            );
            let client = PairingClient::new(
                http,
                store,
                replay,
                None,
                Some(clock),
                PairingClientConfig::default(),
            );
            let req = PairingClaimRequest {
                pairing_string: pairing_string.clone(),
                host: "rust-probe".to_owned(),
                sap_sid: "DEV".to_owned(),
                sap_client: "100".to_owned(),
                outpost_version: "0.1.0-rust".to_owned(),
                ca_bundle_path: Some(ca_pem),
                timeout_ms: 15_000,
                ..Default::default()
            };
            let pending = match client.claim(&req).await {
                Ok(p) => p,
                Err(e) => {
                    eprintln!("CLAIM_ERROR: {e}");
                    std::process::exit(1);
                }
            };
            let pend_json = serde_json::json!({
                "pairing_id": pending.pairing_id,
                "gateway_origin": pending.gateway_origin,
                "tenant_id": pending.tenant_id,
                "org_name": pending.org_name,
                "admin_display": pending.admin_display,
                "sas": pending.sas,
                "trust_root_thumbprint": pending.trust_root_thumbprint,
                "mutual_hmac_verified": pending.mutual_hmac_verified,
            });
            write_atomic(&pending_path, &pend_json.to_string()).expect("write pending.json");

            let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
            while !confirm_path.exists() {
                if tokio::time::Instant::now() >= deadline {
                    eprintln!("CONFIRM_TIMEOUT");
                    std::process::exit(1);
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            if let Err(e) = client.confirm_local(&pending.pairing_id, &pending.sas) {
                eprintln!("CONFIRM_ERROR: {e}");
                std::process::exit(1);
            }
            match client.collect(15_000).await {
                Ok(enr) => {
                    println!(
                        "{}",
                        serde_json::json!({
                            "event": "paired",
                            "outpost_id": enr.outpost_id,
                            "tenant_id": enr.tenant_id,
                            "enrollment_gen": enr.enrollment_gen
                        })
                    );
                }
                Err(e) => {
                    eprintln!("COLLECT_ERROR: {e}");
                    std::process::exit(1);
                }
            }
        }
        "run" => {
            if args.len() < 7 {
                eprintln!("usage: rust_node_probe run <enrollment_json> <ca_pem> <proxy_url> <stop_flag> <behavior> [wake_flag] [clock_skew_s]");
                std::process::exit(2);
            }
            let enr_path = PathBuf::from(&args[2]);
            let ca_pem = PathBuf::from(&args[3]);
            let proxy = parse_proxy(&args[4]);
            let stop_path = PathBuf::from(&args[5]);
            let behavior = args[6].clone();
            let wake_path = args.get(7).filter(|s| !s.is_empty() && *s != "-").map(PathBuf::from);
            let skew_s: i64 = args.get(8).and_then(|s| s.parse().ok()).unwrap_or(0);

            let clock = Arc::new(SkewedClock { offset_s: skew_s });
            let store = Arc::new(FileEnrollmentStore::new(&enr_path, false));
            let replay_path = enr_path.with_extension("replay.json");
            let replay = Arc::new(
                FileReplayLedger::new(&replay_path, DEFAULT_MAX_REPLAY_ENTRIES, Some(clock.clone()))
                    .expect("replay ledger"),
            );
            let dispatcher = Arc::new(ProbeDispatcher {
                mode: Arc::new(Mutex::new(behavior)),
            });
            let policy = Arc::new(AllowAllNodePolicy);
            let cfg = RelayLinkConfig {
                outpost_version: "0.1.0-rust".to_owned(),
                ca_bundle_path: Some(ca_pem),
                proxy_resolver: Some(make_proxy_resolver(&proxy)),
                proxy_auths: make_proxy_auths(&proxy),
                heartbeat_interval_ms: 5_000,
                heartbeat_lease_ms: 20_000,
                reconnect_base_ms: 150,
                reconnect_max_ms: 1_500,
                on_event: Some(Arc::new(|ev| {
                    let obj = match ev {
                        RelayEvent::Ready {
                            session_id,
                            bundle_version,
                        } => serde_json::json!({
                            "event": "ready",
                            "session": session_id,
                            "bundle_version": bundle_version
                        }),
                        RelayEvent::Disconnected { reason } => serde_json::json!({
                            "event": "disconnected",
                            "reason": reason
                        }),
                        RelayEvent::ClockSkewDetected { message } => serde_json::json!({
                            "event": "clock_skew",
                            "message": message
                        }),
                        RelayEvent::WakeTriggerProcessed => serde_json::json!({
                            "event": "wake_processed"
                        }),
                        RelayEvent::TrustUpdated { bundle_version } => serde_json::json!({
                            "event": "trust_updated",
                            "bundle_version": bundle_version
                        }),
                        RelayEvent::ProxyResolved(res) => serde_json::json!({
                            "event": "proxy_resolved",
                            "source": res.source.source_id(),
                            "source_label": res.source_label
                        }),
                        RelayEvent::StateChanged(_) => return,
                    };
                    println!("{obj}");
                })),
                ..Default::default()
            };

            let client = Arc::new(RelayLinkClient::new(
                store,
                replay,
                None,
                dispatcher,
                policy,
                cfg,
                Some(clock),
            ));
            let wake_handle = client.wake_handle();
            let stop_watcher_client = client.clone();
            let stopped = Arc::new(AtomicBool::new(false));
            let stopped_watch = stopped.clone();
            tokio::spawn(async move {
                let mut last_wake_content = String::new();
                while !stopped_watch.load(Ordering::Acquire) {
                    if stop_path.exists() {
                        stop_watcher_client.request_stop();
                        break;
                    }
                    if let Some(ref wp) = wake_path {
                        if let Ok(content) = std::fs::read_to_string(wp) {
                            if !content.is_empty() && content != last_wake_content {
                                last_wake_content = content;
                                wake_handle.notify_wake_or_network_change();
                            }
                        }
                    }
                    tokio::time::sleep(Duration::from_millis(30)).await;
                }
            });

            client.run().await;
            stopped.store(true, Ordering::Release);
            println!(
                "{}",
                serde_json::json!({
                    "event": "stopped",
                    "reconnect_count": client.reconnect_count()
                })
            );
        }
        other => {
            eprintln!("unknown command: {other}");
            std::process::exit(2);
        }
    }
}
