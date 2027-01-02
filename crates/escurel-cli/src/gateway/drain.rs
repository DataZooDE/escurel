//! Offline-drop drain loop, revocation store, drop commit ledger, and signed gateway drop client.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::Result;
use async_trait::async_trait;
use datazoo_link_core::{b64url_encode, es256_sign, sha256_hex};
use datazoo_link_node::{HttpClient as _, HttpRequest, HyperlessHttpClient};
use escurel_link_adapter::{
    AdapterError, DrainOutcome, DropCommitOutcome, DropCommitSink, DropGatewayClient, NackReason,
    OfflineDropDrainer, OwnerReceipt, PendingDropSummary, RevocationDelta, RevocationStore,
};
use escurel_offline_drop::{DropAad, DropInnerPayload};
use serde::{Deserialize, Serialize};

use super::config::{GatewayConfigFile, now_unix_s, read_json_opt, write_json_0600};
use super::drop_keys::sender_devices_ready;
use super::local_http::{LocalEndpointResolver, ingest_to_local_server};

const DROP_LIST_PAGE_LIMIT: usize = 50;
const DROP_LIST_MAX_PAGES: usize = 20;
pub(super) const DRAIN_RETRY_INTERVAL_SECS: u64 = 30;

/// Exact canonical message verified by `escurel-gateway` `canonical_node_auth_message`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn canonical_node_auth_message(
    method: &str,
    path: &str,
    query: &str,
    tenant_id: &str,
    node_id: &str,
    enrollment_gen: u64,
    ts_s: i64,
    nonce: &str,
    body_sha256: &str,
) -> String {
    format!(
        "escurel-node-auth/1\n{method}\n{path}\n{query}\n{tenant_id}\n{node_id}\n{enrollment_gen}\n{ts_s}\n{nonce}\n{body_sha256}"
    )
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct PersistedRevocations {
    seq: u64,
    devices: BTreeSet<String>,
    subs: BTreeSet<String>,
}

pub(super) struct FileRevocationStore {
    path: PathBuf,
    inner: Mutex<PersistedRevocations>,
}

impl FileRevocationStore {
    pub(super) fn open(path: PathBuf) -> Result<Self> {
        let data = read_json_opt::<PersistedRevocations>(&path)?.unwrap_or_default();
        Ok(Self {
            path,
            inner: Mutex::new(data),
        })
    }
}

impl RevocationStore for FileRevocationStore {
    fn current_seq(&self) -> u64 {
        self.inner.lock().map(|g| g.seq).unwrap_or(0)
    }

    fn apply_delta(&self, delta: &RevocationDelta) -> escurel_link_adapter::Result<()> {
        let mut g = self
            .inner
            .lock()
            .map_err(|_| AdapterError::StorageError("revocation lock poisoned".to_owned()))?;
        if delta.revocation_seq < g.seq {
            return Err(AdapterError::RevocationSyncFailed(format!(
                "revocation_seq rollback rejected ({} < {})",
                delta.revocation_seq, g.seq
            )));
        }
        g.seq = delta.revocation_seq;
        for d in &delta.revoked_device_ids {
            g.devices.insert(d.clone());
        }
        for s in &delta.revoked_subs {
            g.subs.insert(s.clone());
        }
        write_json_0600(&self.path, &*g)
            .map_err(|e| AdapterError::StorageError(format!("persist revocations failed: {e}")))?;
        Ok(())
    }

    fn is_revoked(&self, device_id: &str, sub: &str) -> bool {
        self.inner
            .lock()
            .map(|g| g.devices.contains(device_id) || g.subs.contains(sub))
            .unwrap_or(true)
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct DropLedgerState {
    revisions: BTreeMap<String, u64>,
    pending_acks: BTreeMap<String, (String, OwnerReceipt)>,
    committed: BTreeMap<String, (String, OwnerReceipt)>,
}

pub(super) struct FileDropCommitSink {
    path: PathBuf,
    inner: Mutex<DropLedgerState>,
    client: reqwest::Client,
    endpoint_resolver: Option<LocalEndpointResolver>,
    local_server_url: String,
    local_token: Option<String>,
    tenant_id: String,
}

impl FileDropCommitSink {
    pub(super) fn open(
        path: PathBuf,
        client: reqwest::Client,
        endpoint_resolver: Option<LocalEndpointResolver>,
        local_server_url: String,
        local_token: Option<String>,
        tenant_id: String,
    ) -> Result<Self> {
        let state = read_json_opt::<DropLedgerState>(&path)?.unwrap_or_default();
        Ok(Self {
            path,
            inner: Mutex::new(state),
            client,
            endpoint_resolver,
            local_server_url,
            local_token,
            tenant_id,
        })
    }

    fn pending_key(drop_id: &str, ct_sha: &str) -> String {
        format!("{drop_id}:{ct_sha}")
    }

    fn commit_key(workspace: &str, event_id: &str) -> String {
        format!("{workspace}:{event_id}")
    }

    fn persist_locked(&self, st: &DropLedgerState) -> escurel_link_adapter::Result<()> {
        write_json_0600(&self.path, st)
            .map_err(|e| AdapterError::StorageError(format!("persist drop ledger failed: {e}")))
    }
}

impl DropCommitSink for FileDropCommitSink {
    fn get_pending_ack(
        &self,
        drop_id: &str,
        ciphertext_sha256: &str,
    ) -> escurel_link_adapter::Result<Option<(String, OwnerReceipt)>> {
        let g = self
            .inner
            .lock()
            .map_err(|_| AdapterError::StorageError("drop ledger poisoned".to_owned()))?;
        Ok(g.pending_acks
            .get(&Self::pending_key(drop_id, ciphertext_sha256))
            .cloned())
    }

    fn record_pending_ack(
        &self,
        drop_id: &str,
        ciphertext_sha256: &str,
        event_id: &str,
        receipt: &OwnerReceipt,
    ) -> escurel_link_adapter::Result<()> {
        let mut g = self
            .inner
            .lock()
            .map_err(|_| AdapterError::StorageError("drop ledger poisoned".to_owned()))?;
        g.pending_acks.insert(
            Self::pending_key(drop_id, ciphertext_sha256),
            (event_id.to_owned(), receipt.clone()),
        );
        self.persist_locked(&g)
    }

    fn clear_pending_ack(
        &self,
        drop_id: &str,
        ciphertext_sha256: &str,
    ) -> escurel_link_adapter::Result<()> {
        let mut g = self
            .inner
            .lock()
            .map_err(|_| AdapterError::StorageError("drop ledger poisoned".to_owned()))?;
        g.pending_acks
            .remove(&Self::pending_key(drop_id, ciphertext_sha256));
        self.persist_locked(&g)
    }

    fn get_committed(
        &self,
        workspace: &str,
        event_id: &str,
    ) -> escurel_link_adapter::Result<Option<(String, OwnerReceipt)>> {
        let g = self
            .inner
            .lock()
            .map_err(|_| AdapterError::StorageError("drop ledger poisoned".to_owned()))?;
        Ok(g.committed
            .get(&Self::commit_key(workspace, event_id))
            .cloned())
    }

    fn next_revision(&self, workspace: &str) -> escurel_link_adapter::Result<u64> {
        let mut g = self
            .inner
            .lock()
            .map_err(|_| AdapterError::StorageError("drop ledger poisoned".to_owned()))?;
        let next = g
            .revisions
            .get(workspace)
            .copied()
            .unwrap_or(0)
            .saturating_add(1);
        g.revisions.insert(workspace.to_owned(), next);
        self.persist_locked(&g)?;
        Ok(next)
    }

    fn commit_drop_atomic(
        &self,
        drop_id: &str,
        ciphertext_sha256: &str,
        _aad: &DropAad,
        inner: &DropInnerPayload,
        content: &[u8],
        receipt: &OwnerReceipt,
    ) -> escurel_link_adapter::Result<DropCommitOutcome> {
        let ck = Self::commit_key(&inner.workspace, &inner.event_id);
        {
            let g = self
                .inner
                .lock()
                .map_err(|_| AdapterError::StorageError("drop ledger poisoned".to_owned()))?;
            if let Some((existing_sha, existing_receipt)) = g.committed.get(&ck) {
                if existing_sha == &inner.content_sha256 {
                    return Ok(DropCommitOutcome::AlreadyCommitted(
                        existing_receipt.clone(),
                    ));
                }
                return Ok(DropCommitOutcome::Conflict);
            }
        }

        let client = self.client.clone();
        let (url, tok) = match &self.endpoint_resolver {
            Some(resolver) => resolver.resolve()?,
            None => (self.local_server_url.clone(), self.local_token.clone()),
        };
        let tid = self.tenant_id.clone();
        let ws = inner.workspace.clone();
        let sub = inner.sender_sub.clone();
        let ev = inner.event_id.clone();
        let fname = inner.filename.clone();
        let ctype = inner.mime.clone();
        let skill = inner.label_skill.clone();
        let bytes = content.to_vec();

        tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current().block_on(async move {
                ingest_to_local_server(
                    &client,
                    &url,
                    tok.as_deref(),
                    &tid,
                    &ws,
                    &sub,
                    &ev,
                    &fname,
                    &ctype,
                    skill.as_deref(),
                    &bytes,
                )
                .await
            })
        })?;

        let mut g = self
            .inner
            .lock()
            .map_err(|_| AdapterError::StorageError("drop ledger poisoned".to_owned()))?;
        g.committed
            .insert(ck, (inner.content_sha256.clone(), receipt.clone()));
        g.pending_acks.insert(
            Self::pending_key(drop_id, ciphertext_sha256),
            (inner.event_id.clone(), receipt.clone()),
        );
        self.persist_locked(&g)?;
        Ok(DropCommitOutcome::Committed(receipt.clone()))
    }
}

pub(super) struct GatewayDropClient {
    pub(super) client: Arc<HyperlessHttpClient>,
    pub(super) gateway_origin: String,
    pub(super) tenant_id: String,
    pub(super) node_id: String,
    pub(super) enrollment_gen: u64,
    pub(super) privkey_pem: String,
    pub(super) ca_bundle_path: Option<PathBuf>,
}

impl GatewayDropClient {
    fn sign_headers(
        &self,
        method: &str,
        path: &str,
        query: &str,
        body: &[u8],
    ) -> escurel_link_adapter::Result<BTreeMap<String, String>> {
        let ts = now_unix_s();
        let nonce = format!("{}-{}", ts, hex::encode(rand::random::<[u8; 8]>()));
        let body_sha = sha256_hex(body);
        let msg = canonical_node_auth_message(
            method,
            path,
            query,
            &self.tenant_id,
            &self.node_id,
            self.enrollment_gen,
            ts,
            &nonce,
            &body_sha,
        );
        let sk = datazoo_link_core::ec_private_from_pem(&self.privkey_pem)
            .map_err(|e| AdapterError::CryptoError(format!("load node key: {e}")))?;
        let sig = es256_sign(&sk, msg.as_bytes());
        let mut h = BTreeMap::new();
        h.insert("x-escurel-tenant".to_owned(), self.tenant_id.clone());
        h.insert("x-escurel-node".to_owned(), self.node_id.clone());
        h.insert("x-escurel-gen".to_owned(), self.enrollment_gen.to_string());
        h.insert("x-escurel-ts".to_owned(), ts.to_string());
        h.insert("x-escurel-nonce".to_owned(), nonce);
        h.insert("x-escurel-sig".to_owned(), b64url_encode(&sig));
        Ok(h)
    }

    async fn get_bytes(&self, path: &str, query: &str) -> escurel_link_adapter::Result<Vec<u8>> {
        let headers = self.sign_headers("GET", path, query, b"")?;
        let url = if query.is_empty() {
            format!("{}{path}", self.gateway_origin)
        } else {
            format!("{}{path}?{query}", self.gateway_origin)
        };
        let req = HttpRequest {
            method: "GET".to_owned(),
            url,
            headers,
            body: Vec::new(),
            timeout_ms: 60_000,
            ca_bundle_path: self.ca_bundle_path.clone(),
        };
        let resp = self
            .client
            .send(&req)
            .await
            .map_err(|e| AdapterError::StorageError(e.to_string()))?;
        if !(200..300).contains(&resp.status) {
            let limit = resp.body.len().min(4096);
            return Err(AdapterError::StorageError(format!(
                "GET {path} returned {}: {}",
                resp.status,
                String::from_utf8_lossy(&resp.body[..limit])
            )));
        }
        Ok(resp.body)
    }

    async fn post_json(
        &self,
        path: &str,
        body: &serde_json::Value,
    ) -> escurel_link_adapter::Result<()> {
        let raw =
            serde_json::to_vec(body).map_err(|e| AdapterError::StorageError(e.to_string()))?;
        let mut headers = self.sign_headers("POST", path, "", &raw)?;
        headers.insert("content-type".to_owned(), "application/json".to_owned());
        let url = format!("{}{path}", self.gateway_origin);
        let req = HttpRequest {
            method: "POST".to_owned(),
            url,
            headers,
            body: raw,
            timeout_ms: 60_000,
            ca_bundle_path: self.ca_bundle_path.clone(),
        };
        let resp = self
            .client
            .send(&req)
            .await
            .map_err(|e| AdapterError::StorageError(e.to_string()))?;
        if !(200..300).contains(&resp.status) {
            let limit = resp.body.len().min(4096);
            return Err(AdapterError::StorageError(format!(
                "POST {path} returned {}: {}",
                resp.status,
                String::from_utf8_lossy(&resp.body[..limit])
            )));
        }
        Ok(())
    }
}

#[async_trait]
impl DropGatewayClient for GatewayDropClient {
    async fn sync_revocations(
        &self,
        since_seq: u64,
    ) -> escurel_link_adapter::Result<RevocationDelta> {
        let query = format!("since_seq={since_seq}");
        let bytes = self.get_bytes("/node/revocations", &query).await?;
        let val: serde_json::Value = serde_json::from_slice(&bytes)
            .map_err(|e| AdapterError::StorageError(e.to_string()))?;
        let seq = val
            .get("revocation_seq")
            .and_then(serde_json::Value::as_u64)
            .unwrap_or(0);
        let devices = val
            .get("revoked_device_ids")
            .or_else(|| val.get("revoked_devices"))
            .and_then(serde_json::Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let subs = val
            .get("revoked_subs")
            .and_then(serde_json::Value::as_array)
            .map(|arr| {
                arr.iter()
                    .filter_map(serde_json::Value::as_str)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        Ok(RevocationDelta {
            revocation_seq: seq,
            revoked_device_ids: devices,
            revoked_subs: subs,
        })
    }

    async fn list_drops(&self) -> escurel_link_adapter::Result<Vec<PendingDropSummary>> {
        let query = format!("limit={DROP_LIST_PAGE_LIMIT}");
        let bytes = self.get_bytes("/node/drop/list", &query).await?;
        let val: serde_json::Value = serde_json::from_slice(&bytes)
            .map_err(|e| AdapterError::StorageError(e.to_string()))?;
        let Some(arr) = val.get("drops").and_then(serde_json::Value::as_array) else {
            return Ok(Vec::new());
        };
        let mut out = Vec::new();
        for item in arr {
            let Some(drop_id) = item.get("drop_id").and_then(serde_json::Value::as_str) else {
                continue;
            };
            let Some(env_val) = item.get("envelope") else {
                continue;
            };
            let envelope = serde_json::from_value(env_val.clone())
                .map_err(|e| AdapterError::InvalidRequest(format!("bad envelope: {e}")))?;
            out.push(PendingDropSummary {
                drop_id: drop_id.to_owned(),
                envelope,
            });
        }
        Ok(out)
    }

    async fn fetch_part(
        &self,
        drop_id: &str,
        part_index: u32,
    ) -> escurel_link_adapter::Result<Vec<u8>> {
        let path = format!("/node/drop/{drop_id}/part/{part_index}");
        self.get_bytes(&path, "").await
    }

    async fn ack_drop(
        &self,
        drop_id: &str,
        event_id: &str,
        receipt: &OwnerReceipt,
    ) -> escurel_link_adapter::Result<()> {
        let path = format!("/node/drop/{drop_id}/ack");
        let body = serde_json::json!({
            "event_id": event_id,
            "signed_receipt": receipt,
        });
        self.post_json(&path, &body).await
    }

    async fn nack_drop(
        &self,
        drop_id: &str,
        event_id: &str,
        reason: NackReason,
    ) -> escurel_link_adapter::Result<()> {
        let path = format!("/node/drop/{drop_id}/nack");
        let body = serde_json::json!({
            "event_id": event_id,
            "reason": reason.as_str(),
        });
        self.post_json(&path, &body).await
    }
}

/// Serialized, paginated offline-drop drain loop so concurrent Ready/Wake triggers never race
/// and mailboxes with >50 queued drops finish draining cleanly.
/// Refuses to drain (never sends terminal `KeyMismatch` NACKs!) when `sender_devices.json` is
/// missing or empty.
pub(super) async fn run_drain_serialized(
    drain_lock: &tokio::sync::Mutex<()>,
    drainer: &OfflineDropDrainer,
    cfg_path: &Path,
    sender_devices_path: &Path,
) -> Result<(u64, usize, usize, usize)> {
    let _guard = drain_lock.lock().await;
    if !sender_devices_ready(sender_devices_path)? {
        let _ = writeln!(
            io::stderr(),
            "{}",
            serde_json::json!({
                "event": "offline_drop_drain_skipped",
                "reason": "no authorized sender devices registered; run `escurel gateway add-sender` to enable draining without NACKing valid drops",
            })
        );
        return Ok((0, 0, 0, 0));
    }
    let mut last_seq = 0u64;
    let mut total = 0usize;
    let mut acked = 0usize;
    let mut nacked = 0usize;
    for _page in 0..DROP_LIST_MAX_PAGES {
        let summary = drainer
            .drain_once(now_unix_s())
            .await
            .map_err(|e| anyhow::anyhow!("offline drop drain failed: {e}"))?;
        last_seq = summary.revocation_seq;
        let count = summary.outcomes.len();
        let page_acked = summary
            .outcomes
            .iter()
            .filter(|o| matches!(o, DrainOutcome::Acked { .. }))
            .count();
        let page_nacked = summary
            .outcomes
            .iter()
            .filter(|o| matches!(o, DrainOutcome::Nacked { .. }))
            .count();
        total += count;
        acked += page_acked;
        nacked += page_nacked;
        // Stop once page isn't full or no item was removed (avoid infinite retry loop).
        if count < DROP_LIST_PAGE_LIMIT || (page_acked == 0 && page_nacked == 0) {
            break;
        }
    }
    if let Ok(Some(mut gw_cfg)) = read_json_opt::<GatewayConfigFile>(cfg_path) {
        gw_cfg.last_drain_unix = Some(now_unix_s());
        let _ = write_json_0600(cfg_path, &gw_cfg);
    }
    let log = serde_json::json!({
        "event": "offline_drop_drain",
        "revocation_seq": last_seq,
        "total": total,
        "acked": acked,
        "nacked": nacked,
    });
    let _ = writeln!(io::stderr(), "{log}");
    Ok((last_seq, total, acked, nacked))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn canonical_node_auth_message_matches_gateway_spec() {
        let msg = canonical_node_auth_message(
            "POST",
            "/node/drop/d1/ack",
            "",
            "t_acme",
            "node_1",
            3,
            1_700_000_000,
            "nonce42",
            "deadbeef",
        );
        assert_eq!(
            msg,
            "escurel-node-auth/1\nPOST\n/node/drop/d1/ack\n\nt_acme\nnode_1\n3\n1700000000\nnonce42\ndeadbeef"
        );
    }

    #[test]
    fn file_revocation_store_persists_and_rejects_rollback() {
        let tmp = tempfile::TempDir::new().unwrap();
        let path = tmp.path().join("revocations.json");
        let store = FileRevocationStore::open(path.clone()).unwrap();
        assert_eq!(store.current_seq(), 0);
        store
            .apply_delta(&RevocationDelta {
                revocation_seq: 5,
                revoked_device_ids: vec!["dev-old".to_owned()],
                revoked_subs: vec!["mallory@acme.test".to_owned()],
            })
            .unwrap();
        assert!(store.is_revoked("dev-old", ""));
        assert!(store.is_revoked("", "mallory@acme.test"));
        assert!(!store.is_revoked("dev-ok", "alice@acme.test"));
        assert!(
            store
                .apply_delta(&RevocationDelta {
                    revocation_seq: 4,
                    revoked_device_ids: vec![],
                    revoked_subs: vec![],
                })
                .is_err()
        );
        let reopened = FileRevocationStore::open(path).unwrap();
        assert_eq!(reopened.current_seq(), 5);
        assert!(reopened.is_revoked("dev-old", ""));
    }
}
