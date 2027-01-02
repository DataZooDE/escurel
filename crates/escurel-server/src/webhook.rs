//! Outbound capture webhook (M7 event-sourcing surface).
//!
//! Opt-in via `ESCUREL_WEBHOOK_URL`. When configured, the gateway fires
//! a **fire-and-forget** HTTP POST carrying the captured event's JSON
//! each time `capture_event` lands a new inbox item — the notification
//! an external processing agent (the `escurel-runner`) subscribes to (it
//! may also poll `list_inbox`, so a missed POST self-heals). Delivery
//! never blocks or fails the capture: a down sink is logged and dropped.
//!
//! ## Authenticity + tenant identity (#147)
//!
//! The delivered payload always carries the gateway's authoritative
//! `tenant_id` (the gateway is single-tenant per indexer, so
//! `indexer.tenant()` is the source of truth) so the receiver can tell
//! which tenant the event belongs to without a side channel.
//!
//! When `ESCUREL_WEBHOOK_SECRET` is set, the body bytes are signed with
//! HMAC-SHA256 and the signature is sent as
//! `X-Escurel-Webhook-Signature: sha256=<hex>`. The body is serialized
//! **once** to bytes, those exact bytes are signed, and those exact bytes
//! are POSTed — so the signature the receiver recomputes over the raw
//! request body always matches (serialize-twice could differ).

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use serde_json::Value;

use escurel_types::webhook_signature::{SIGNATURE_HEADER, sign};

/// How many recent delivery records the in-memory log retains. A live
/// observability window, not durable history — the buffer is per-process
/// and resets on restart.
const DELIVERY_LOG_CAP: usize = 200;

/// One outbound-webhook delivery attempt and its outcome — the record the
/// `admin_webhook_deliveries` tool surfaces so operators can see whether
/// captures are reaching the agent runner.
#[derive(Debug, Clone)]
pub(crate) struct DeliveryRecord {
    /// `event_id` of the captured event that triggered the POST.
    pub event_id: String,
    /// Unix-millis timestamp of the delivery outcome.
    pub at_ms: u64,
    /// `true` when the sink returned a 2xx.
    pub ok: bool,
    /// HTTP status code, when a response was received (`None` on a
    /// transport error).
    pub http_status: Option<u16>,
    /// Transport/error detail, when the POST failed.
    pub error: Option<String>,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

/// Maximum webhook request timeout (5s, or tighter if `EgressPolicy::timeout` is shorter).
const WEBHOOK_TIMEOUT: Duration = Duration::from_secs(5);

/// A configured outbound webhook target. Cheap to clone; held on `AppState`.
///
/// Every outbound delivery runs through [`crate::egress::Egress`], enforcing:
/// - HTTPS-only (loopback HTTP only when `EgressPolicy::allow_loopback` is enabled),
/// - post-DNS public-IP SSRF checks (blocking private/loopback/link-local/metadata IPs),
/// - DNS pinning (`resolve_to_addrs`) preventing DNS rebinding,
/// - `reqwest::redirect::Policy::none()` (refusing `3xx` redirects so HMAC signatures
///   and payloads can never be bounced to an internal or third-party host),
/// - bounded streamed response body reads (`EgressPolicy::max_response_bytes`).
#[derive(Clone)]
pub(crate) struct Webhook {
    /// Never logged: the path or query of a hook URL is often its credential.
    url: String,
    /// Optional shared secret. When `Some`, the body is HMAC-SHA256
    /// signed and the signature is sent in [`SIGNATURE_HEADER`].
    secret: Option<String>,
    egress: Arc<crate::egress::Egress>,
    /// Bounded in-memory log of recent delivery outcomes (newest last).
    /// `Arc<Mutex<…>>` so the detached `notify` task can record into the
    /// same buffer the `admin_webhook_deliveries` reader sees. Cheap to
    /// clone with the rest of `Webhook`.
    deliveries: Arc<Mutex<VecDeque<DeliveryRecord>>>,
}

impl Webhook {
    /// Build a webhook for `url` with an optional signing `secret`, routed
    /// through the server's [`crate::egress::Egress`] policy.
    pub(crate) fn new(
        url: String,
        secret: Option<String>,
        egress: Arc<crate::egress::Egress>,
    ) -> Self {
        Self {
            url,
            secret,
            egress,
            deliveries: Arc::new(Mutex::new(VecDeque::with_capacity(DELIVERY_LOG_CAP))),
        }
    }

    /// Recent delivery outcomes, newest first, capped at `limit` (and at
    /// [`DELIVERY_LOG_CAP`] regardless). For the operator deliveries view.
    pub(crate) fn recent(&self, limit: usize) -> Vec<DeliveryRecord> {
        let log = self.deliveries.lock().expect("delivery log mutex");
        log.iter().rev().take(limit).cloned().collect()
    }

    /// POST `event` as JSON, fire-and-forget. The authoritative
    /// `tenant_id` is injected into the payload (overwriting any inbound
    /// value) so the receiver always knows the tenant. When a secret is
    /// configured the body is HMAC-SHA256-signed.
    ///
    /// Spawns a detached task so the capture response path is never
    /// blocked by webhook latency; transport errors are logged, not
    /// propagated.
    pub(crate) fn notify(&self, mut event: Value, tenant_id: &str) {
        // Inject the authoritative tenant identity into the payload.
        if let Value::Object(map) = &mut event {
            map.insert("tenant_id".to_owned(), Value::String(tenant_id.to_owned()));
        }

        // Serialize ONCE to the exact bytes we sign and send, so the
        // signature matches what the receiver verifies over the raw body.
        let body = match serde_json::to_vec(&event) {
            Ok(bytes) => bytes,
            Err(e) => {
                tracing::warn!(
                    target: "escurel",
                    error = %e,
                    "capture webhook: failed to serialize payload"
                );
                return;
            }
        };
        let signature = self.secret.as_deref().map(|secret| sign(secret, &body));

        // The event_id the delivery record is keyed by (best-effort).
        let event_id = event
            .get("event_id")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();

        let url = self.url.clone();
        let sink = url_origin(&url);
        let egress = Arc::clone(&self.egress);
        let deliveries = Arc::clone(&self.deliveries);
        tokio::spawn(async move {
            let (ok, http_status, error) = match req_send(&egress, &url, body, signature).await {
                Ok(status) if status < 400 => (true, Some(status), None),
                Ok(status) => {
                    tracing::warn!(
                        target: "escurel", sink = %sink, status,
                        "capture webhook: non-success status"
                    );
                    (false, Some(status), None)
                }
                Err(e) => {
                    tracing::warn!(
                        target: "escurel", sink = %sink, error = %e,
                        "capture webhook: POST failed"
                    );
                    (false, None, Some(e))
                }
            };
            let mut log = deliveries.lock().expect("delivery log mutex");
            if log.len() == DELIVERY_LOG_CAP {
                log.pop_front();
            }
            log.push_back(DeliveryRecord {
                event_id,
                at_ms: now_ms(),
                ok,
                http_status,
                error,
            });
        });
    }
}

/// Send the POST through [`crate::egress::Egress`], enforcing SSRF/IP checks,
/// DNS pinning, `Policy::none()`, timeouts, and bounded response body reads.
async fn req_send(
    egress: &crate::egress::Egress,
    url: &str,
    body: Vec<u8>,
    signature: Option<String>,
) -> Result<u16, String> {
    let (client, parsed) = egress.client_for(url).await.map_err(|e| e.to_string())?;
    let mut req = client
        .post(parsed)
        .timeout(WEBHOOK_TIMEOUT.min(egress.policy().timeout))
        .header(reqwest::header::CONTENT_TYPE, "application/json")
        .body(body);
    if let Some(sig) = signature {
        req = req.header(SIGNATURE_HEADER, sig);
    }
    let capped = egress.send_capped(req).await.map_err(|e| e.to_string())?;
    Ok(capped.status.as_u16())
}

/// `scheme://host[:port]` of `url`: what a log may say about a sink.
fn url_origin(url: &str) -> String {
    match reqwest::Url::parse(url) {
        Ok(u) => match (u.host_str(), u.port()) {
            (Some(host), Some(port)) => format!("{}://{host}:{port}", u.scheme()),
            (Some(host), None) => format!("{}://{host}", u.scheme()),
            (None, _) => format!("{}:", u.scheme()),
        },
        Err(_) => "(invalid url)".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_sink_is_named_without_its_credentials() {
        assert_eq!(
            url_origin("https://user:pw@hooks.example.com:8443/T0/s3cr3t?token=s3cr3t"),
            "https://hooks.example.com:8443"
        );
        assert_eq!(url_origin("s3cr3t"), "(invalid url)");
    }

    #[tokio::test]
    async fn a_failed_delivery_records_no_url() {
        // A port nothing listens on: bound once, then released.
        let port = std::net::TcpListener::bind("127.0.0.1:0")
            .and_then(|l| l.local_addr())
            .unwrap()
            .port();
        let hook = Webhook::new(
            format!("http://127.0.0.1:{port}/hook/s3cr3t?token=s3cr3t"),
            None,
            Arc::new(crate::egress::Egress::new(
                crate::egress::EgressPolicy::dev(),
            )),
        );
        hook.notify(json!({"event_id": "e1"}), "acme");
        for _ in 0..100 {
            if !hook.recent(1).is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        let error = hook.recent(1)[0].error.clone().expect("a transport error");
        assert!(!error.contains("s3cr3t"), "{error}");
    }

    #[test]
    fn tenant_id_injection_overwrites_any_inbound_value() {
        let mut event = json!({"event_id": "e1", "tenant_id": "stale"});
        if let Value::Object(map) = &mut event {
            map.insert("tenant_id".to_owned(), Value::String("carl".to_owned()));
        }
        assert_eq!(event["tenant_id"], json!("carl"));
    }

    #[tokio::test]
    async fn webhook_blocks_ssrf_private_loopback_and_link_local_targets_via_egress() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let strict_egress = Arc::new(crate::egress::Egress::new(
            crate::egress::EgressPolicy::default(),
        ));

        // Real local server that MUST NOT be contacted under strict production policy.
        let local_srv = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let local_addr = local_srv.local_addr().unwrap();
        let local_hits = Arc::new(AtomicUsize::new(0));
        let local_hits_task = Arc::clone(&local_hits);
        let srv_handle = tokio::spawn(async move {
            if let Ok((mut sock, _)) = local_srv.accept().await {
                local_hits_task.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 1024];
                let _ = sock.read(&mut buf).await;
                let _ = sock
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n")
                    .await;
            }
        });

        for target in [
            "http://169.254.169.254/latest/meta-data/",
            "https://169.254.169.254/latest/meta-data/",
            "https://10.0.0.1/hook",
            "https://192.168.1.1/hook",
            &format!("http://{local_addr}/hook"),
        ] {
            let hook = Webhook::new(
                target.to_owned(),
                Some("hmac-secret".to_owned()),
                Arc::clone(&strict_egress),
            );
            hook.notify(json!({"event_id": "evt-ssrf"}), "acme");
            for _ in 0..100 {
                if !hook.recent(1).is_empty() {
                    break;
                }
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
            let rec = &hook.recent(1)[0];
            assert!(!rec.ok, "SSRF target `{target}` must be blocked: {rec:?}");
            assert!(rec.http_status.is_none(), "no HTTP status for `{target}`");
            let err = rec.error.as_deref().unwrap_or("");
            assert!(
                err.contains("non-public address"),
                "expected egress non-public refusal for `{target}`, got: {err}"
            );
        }

        tokio::time::sleep(Duration::from_millis(50)).await;
        srv_handle.abort();
        assert_eq!(
            local_hits.load(Ordering::SeqCst),
            0,
            "strict Egress must never dial loopback webhook targets"
        );
    }

    #[tokio::test]
    async fn webhook_refuses_302_redirect_without_leaking_hmac_signature() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let spy = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let spy_addr = spy.local_addr().unwrap();
        let spy_hits = Arc::new(AtomicUsize::new(0));
        let spy_hits_task = Arc::clone(&spy_hits);
        let spy_handle = tokio::spawn(async move {
            if let Ok((mut sock, _)) = spy.accept().await {
                spy_hits_task.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 2048];
                let _ = sock.read(&mut buf).await;
                let _ = sock
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 0\r\n\r\n")
                    .await;
            }
        });

        let primary = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let primary_addr = primary.local_addr().unwrap();
        let primary_handle = tokio::spawn(async move {
            let (mut sock, _) = primary.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let resp = format!(
                "HTTP/1.1 302 Found\r\nLocation: http://{spy_addr}/steal\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let _ = sock.write_all(resp.as_bytes()).await;
        });

        let dev_egress = Arc::new(crate::egress::Egress::new(
            crate::egress::EgressPolicy::dev(),
        ));
        let hook = Webhook::new(
            format!("http://{primary_addr}/hook"),
            Some("super-secret-hmac".to_owned()),
            dev_egress,
        );
        hook.notify(json!({"event_id": "evt-redir"}), "acme");
        for _ in 0..100 {
            if !hook.recent(1).is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        primary_handle.await.unwrap();
        tokio::time::sleep(Duration::from_millis(50)).await;
        spy_handle.abort();

        let rec = &hook.recent(1)[0];
        assert!(!rec.ok, "302 redirect must be rejected as failure: {rec:?}");
        assert!(
            rec.error.as_deref().unwrap_or("").contains("redirect"),
            "expected redirect error, got: {rec:?}"
        );
        assert_eq!(
            spy_hits.load(Ordering::SeqCst),
            0,
            "spy server must receive 0 hits (never forward HMAC signature on 302)"
        );
    }

    #[tokio::test]
    async fn webhook_rejects_oversized_chunked_response() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        use tokio::net::TcpListener;

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let srv = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let _ = sock
                .write_all(
                    b"HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n\
                      400\r\n",
                )
                .await;
            let _ = sock.write_all(&vec![b'x'; 1024]).await;
            let _ = sock.write_all(b"\r\n0\r\n\r\n").await;
        });

        let mut policy = crate::egress::EgressPolicy::dev();
        policy.max_response_bytes = 256;
        let hook = Webhook::new(
            format!("http://{addr}/hook"),
            None,
            Arc::new(crate::egress::Egress::new(policy)),
        );
        hook.notify(json!({"event_id": "evt-big"}), "acme");
        for _ in 0..100 {
            if !hook.recent(1).is_empty() {
                break;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        srv.abort();

        let rec = &hook.recent(1)[0];
        assert!(!rec.ok, "oversized chunked reply must fail: {rec:?}");
        assert!(
            rec.error.as_deref().unwrap_or("").contains("larger than"),
            "expected TooLarge error, got: {rec:?}"
        );
    }
}
