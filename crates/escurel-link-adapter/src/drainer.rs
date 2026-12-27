use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use datazoo_link_core::{CoreSigner, ct_equals_str};
use escurel_offline_drop::{
    DROP_MAX_CHUNK_BYTES, DropAad, DropEnvelope, DropError, DropInnerPayload, DropPart,
    ExpectedDropContext, HpkeKeypair, open_drop, validate_drop_metadata,
};
use p256::ecdsa::VerifyingKey;
use serde::{Deserialize, Serialize};

use crate::errors::{AdapterError, Result};
use crate::policy::WorkspaceAclChecker;
use crate::receipt::{OwnerReceipt, sign_owner_receipt};

pub const DEFAULT_MAX_OFFLINE_AGE_SEC: i64 = 7 * 24 * 3600;
const MAX_FUTURE_CLOCK_SKEW_SEC: i64 = 300;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NackReason {
    Revoked,
    AclDenied,
    KeyMismatch,
    Expired,
    InvalidPayload,
}

impl NackReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Revoked => "revoked",
            Self::AclDenied => "acl_denied",
            Self::KeyMismatch => "key_mismatch",
            Self::Expired => "expired",
            Self::InvalidPayload => "invalid_payload",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RevocationDelta {
    pub revocation_seq: u64,
    pub revoked_device_ids: Vec<String>,
    pub revoked_subs: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingDropSummary {
    pub drop_id: String,
    pub envelope: DropEnvelope,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DropCommitOutcome {
    Committed(OwnerReceipt),
    AlreadyCommitted(OwnerReceipt),
    Conflict,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DrainOutcome {
    Acked {
        drop_id: String,
        event_id: String,
        receipt: OwnerReceipt,
    },
    Nacked {
        drop_id: String,
        event_id: String,
        reason: NackReason,
    },
    Conflict {
        drop_id: String,
        event_id: String,
    },
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DrainSummary {
    pub revocation_seq: u64,
    pub outcomes: Vec<DrainOutcome>,
}

#[async_trait]
pub trait DropGatewayClient: Send + Sync {
    async fn sync_revocations(&self, since_seq: u64) -> Result<RevocationDelta>;
    async fn list_drops(&self) -> Result<Vec<PendingDropSummary>>;
    async fn fetch_part(&self, drop_id: &str, part_index: u32) -> Result<Vec<u8>>;
    async fn ack_drop(&self, drop_id: &str, event_id: &str, receipt: &OwnerReceipt) -> Result<()>;
    async fn nack_drop(&self, drop_id: &str, event_id: &str, reason: NackReason) -> Result<()>;
}

pub trait RevocationStore: Send + Sync {
    fn current_seq(&self) -> u64;
    fn apply_delta(&self, delta: &RevocationDelta) -> Result<()>;
    fn is_revoked(&self, device_id: &str, sub: &str) -> bool;
}

#[derive(Debug, Default)]
struct RevState {
    seq: u64,
    devices: BTreeSet<String>,
    subs: BTreeSet<String>,
}

#[derive(Debug, Default)]
pub struct InMemoryRevocationStore {
    inner: Mutex<RevState>,
}

impl InMemoryRevocationStore {
    pub fn new() -> Self {
        Self::default()
    }
}

impl RevocationStore for InMemoryRevocationStore {
    fn current_seq(&self) -> u64 {
        self.inner.lock().map(|g| g.seq).unwrap_or(0)
    }

    fn apply_delta(&self, delta: &RevocationDelta) -> Result<()> {
        let mut g = self
            .inner
            .lock()
            .map_err(|_| AdapterError::StorageError("revocation store poisoned".to_owned()))?;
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
        Ok(())
    }

    fn is_revoked(&self, device_id: &str, sub: &str) -> bool {
        self.inner
            .lock()
            .map(|g| g.devices.contains(device_id) || g.subs.contains(sub))
            .unwrap_or(true) // Fail closed if poisoned!
    }
}

pub trait SenderKeyDirectory: Send + Sync {
    fn lookup_device_pubkey(&self, device_id: &str) -> Option<VerifyingKey>;
}

pub trait DropCommitSink: Send + Sync {
    /// Checked BEFORE `next_revision()` so lost-ACK retries never burn revision numbers.
    fn get_committed(
        &self,
        workspace: &str,
        event_id: &str,
    ) -> Result<Option<(String, OwnerReceipt)>>;
    fn next_revision(&self, workspace: &str) -> Result<u64>;
    fn commit_drop_atomic(
        &self,
        aad: &DropAad,
        inner: &DropInnerPayload,
        content: &[u8],
        receipt: &OwnerReceipt,
    ) -> Result<DropCommitOutcome>;
}

pub struct OfflineDropDrainer {
    tenant: String,
    node_id: String,
    hpke_keypair: Arc<HpkeKeypair>,
    receipt_signer: Arc<dyn CoreSigner>,
    gateway: Arc<dyn DropGatewayClient>,
    revocations: Arc<dyn RevocationStore>,
    sender_keys: Arc<dyn SenderKeyDirectory>,
    acl: Arc<dyn WorkspaceAclChecker>,
    commit_sink: Arc<dyn DropCommitSink>,
    max_offline_age_sec: i64,
}

impl std::fmt::Debug for OfflineDropDrainer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("OfflineDropDrainer")
            .field("tenant", &self.tenant)
            .field("node_id", &self.node_id)
            .field("max_offline_age_sec", &self.max_offline_age_sec)
            .finish_non_exhaustive()
    }
}

impl OfflineDropDrainer {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        tenant: impl Into<String>,
        node_id: impl Into<String>,
        hpke_keypair: Arc<HpkeKeypair>,
        receipt_signer: Arc<dyn CoreSigner>,
        gateway: Arc<dyn DropGatewayClient>,
        revocations: Arc<dyn RevocationStore>,
        sender_keys: Arc<dyn SenderKeyDirectory>,
        acl: Arc<dyn WorkspaceAclChecker>,
        commit_sink: Arc<dyn DropCommitSink>,
        max_offline_age_sec: i64,
    ) -> Self {
        Self {
            tenant: tenant.into(),
            node_id: node_id.into(),
            hpke_keypair,
            receipt_signer,
            gateway,
            revocations,
            sender_keys,
            acl,
            commit_sink,
            max_offline_age_sec,
        }
    }

    async fn nack_item(&self, drop_id: &str, event_id: &str, reason: NackReason) -> DrainOutcome {
        let _ = self.gateway.nack_drop(drop_id, event_id, reason).await;
        DrainOutcome::Nacked {
            drop_id: drop_id.to_owned(),
            event_id: event_id.to_owned(),
            reason,
        }
    }

    /// Executes a single offline-drop drain cycle enforcing the mandatory **revocation-first barrier**:
    /// refuses to call `list_drops()` unless `sync_revocations()` succeeds with a monotonic `revocation_seq`!
    pub async fn drain_once(&self, now_unix: i64) -> Result<DrainSummary> {
        let cur_seq = self.revocations.current_seq();
        let delta = self
            .gateway
            .sync_revocations(cur_seq)
            .await
            .map_err(|e| AdapterError::RevocationSyncFailed(e.to_string()))?;
        if delta.revocation_seq < cur_seq {
            return Err(AdapterError::RevocationSyncFailed(format!(
                "revocation_seq rollback ({} < {cur_seq})",
                delta.revocation_seq
            )));
        }
        self.revocations
            .apply_delta(&delta)
            .map_err(|e| AdapterError::RevocationSyncFailed(e.to_string()))?;

        // Barrier passed — only NOW may we call list_drops().
        let pending = self.gateway.list_drops().await?;
        let mut outcomes = Vec::with_capacity(pending.len());
        let expected_ctx = ExpectedDropContext {
            tenant: self.tenant.clone(),
            target_node_id: self.node_id.clone(),
        };

        for item in pending {
            let env = &item.envelope;
            let event_id = env.aad.event_id.clone();

            // Pre-fetch checks to avoid OOM allocations or downloading ciphertext for invalid drops.
            if !ct_equals_str(&env.aad.tenant, &self.tenant)
                || !ct_equals_str(&env.aad.target_node_id, &self.node_id)
            {
                outcomes.push(
                    self.nack_item(&item.drop_id, &event_id, NackReason::InvalidPayload)
                        .await,
                );
                continue;
            }
            if validate_drop_metadata(env).is_err() {
                outcomes.push(
                    self.nack_item(&item.drop_id, &event_id, NackReason::InvalidPayload)
                        .await,
                );
                continue;
            }
            if self.revocations.is_revoked(&env.aad.sender_device_id, "") {
                outcomes.push(
                    self.nack_item(&item.drop_id, &event_id, NackReason::Revoked)
                        .await,
                );
                continue;
            }
            if !ct_equals_str(&env.aad.enc_kid, self.hpke_keypair.enc_kid())
                || env.aad.enrollment_gen != self.hpke_keypair.enrollment_gen()
            {
                outcomes.push(
                    self.nack_item(&item.drop_id, &event_id, NackReason::KeyMismatch)
                        .await,
                );
                continue;
            }
            if now_unix >= env.aad.expires_at_unix {
                outcomes.push(
                    self.nack_item(&item.drop_id, &event_id, NackReason::Expired)
                        .await,
                );
                continue;
            }
            let Some(sender_pubkey) = self
                .sender_keys
                .lookup_device_pubkey(&env.aad.sender_device_id)
            else {
                outcomes.push(
                    self.nack_item(&item.drop_id, &event_id, NackReason::KeyMismatch)
                        .await,
                );
                continue;
            };

            let mut parts = Vec::with_capacity(env.parts.len());
            let mut fetch_failed = false;
            let mut invalid_part = false;
            for meta in &env.parts {
                match self.gateway.fetch_part(&item.drop_id, meta.index).await {
                    Ok(bytes) => {
                        if bytes.len() != meta.len || bytes.len() > DROP_MAX_CHUNK_BYTES {
                            invalid_part = true;
                            break;
                        }
                        parts.push(DropPart {
                            index: meta.index,
                            sha256: meta.sha256.clone(),
                            bytes,
                        });
                    }
                    Err(_) => {
                        fetch_failed = true;
                        break;
                    }
                }
            }
            if invalid_part {
                outcomes.push(
                    self.nack_item(&item.drop_id, &event_id, NackReason::InvalidPayload)
                        .await,
                );
                continue;
            }
            if fetch_failed {
                continue;
            }

            let (inner, content) = match open_drop(
                self.hpke_keypair.as_ref(),
                env,
                &parts,
                &expected_ctx,
                &sender_pubkey,
                now_unix,
            ) {
                Ok(ok) => ok,
                Err(DropError::Expired) => {
                    outcomes.push(
                        self.nack_item(&item.drop_id, &event_id, NackReason::Expired)
                            .await,
                    );
                    continue;
                }
                Err(DropError::InvalidKey(_)) | Err(DropError::InvalidSignature(_)) => {
                    outcomes.push(
                        self.nack_item(&item.drop_id, &event_id, NackReason::KeyMismatch)
                            .await,
                    );
                    continue;
                }
                Err(_) => {
                    outcomes.push(
                        self.nack_item(&item.drop_id, &event_id, NackReason::InvalidPayload)
                            .await,
                    );
                    continue;
                }
            };

            // Live revocation check covering BOTH sender_device_id and sender_sub.
            if self
                .revocations
                .is_revoked(&inner.sender_device_id, &inner.sender_sub)
            {
                outcomes.push(
                    self.nack_item(&item.drop_id, &event_id, NackReason::Revoked)
                        .await,
                );
                continue;
            }

            // Live workspace ACL check (owner authority!).
            if !self
                .acl
                .can_write(&inner.sender_sub, &inner.sender_device_id, &inner.workspace)
            {
                outcomes.push(
                    self.nack_item(&item.drop_id, &event_id, NackReason::AclDenied)
                        .await,
                );
                continue;
            }

            // Offline acceptance window (default 7 days).
            if inner.issued_at_unix > now_unix + MAX_FUTURE_CLOCK_SKEW_SEC
                || now_unix.saturating_sub(inner.issued_at_unix) > self.max_offline_age_sec
            {
                outcomes.push(
                    self.nack_item(&item.drop_id, &event_id, NackReason::Expired)
                        .await,
                );
                continue;
            }

            // Check idempotency BEFORE calling `next_revision()` so lost-ACK retries never burn revisions.
            if let Some((existing_sha, existing_receipt)) = self
                .commit_sink
                .get_committed(&inner.workspace, &inner.event_id)?
            {
                if ct_equals_str(&existing_sha, &inner.content_sha256) {
                    if self
                        .gateway
                        .ack_drop(&item.drop_id, &inner.event_id, &existing_receipt)
                        .await
                        .is_ok()
                    {
                        outcomes.push(DrainOutcome::Acked {
                            drop_id: item.drop_id,
                            event_id: inner.event_id,
                            receipt: existing_receipt,
                        });
                    }
                } else {
                    outcomes.push(DrainOutcome::Conflict {
                        drop_id: item.drop_id,
                        event_id: inner.event_id,
                    });
                }
                continue;
            }

            let revision = self.commit_sink.next_revision(&inner.workspace)?;
            let receipt = sign_owner_receipt(
                self.receipt_signer.as_ref(),
                &inner.event_id,
                &inner.workspace,
                &self.node_id,
                revision,
                &inner.content_sha256,
                now_unix,
            )?;

            match self
                .commit_sink
                .commit_drop_atomic(&env.aad, &inner, &content, &receipt)?
            {
                DropCommitOutcome::Committed(final_receipt)
                | DropCommitOutcome::AlreadyCommitted(final_receipt) => {
                    // If ACK fails in flight, keep item queued for idempotent redelivery next drain.
                    if self
                        .gateway
                        .ack_drop(&item.drop_id, &inner.event_id, &final_receipt)
                        .await
                        .is_ok()
                    {
                        outcomes.push(DrainOutcome::Acked {
                            drop_id: item.drop_id,
                            event_id: inner.event_id,
                            receipt: final_receipt,
                        });
                    }
                }
                DropCommitOutcome::Conflict => {
                    outcomes.push(DrainOutcome::Conflict {
                        drop_id: item.drop_id,
                        event_id: inner.event_id,
                    });
                }
            }
        }

        Ok(DrainSummary {
            revocation_seq: self.revocations.current_seq(),
            outcomes,
        })
    }
}
