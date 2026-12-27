use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use datazoo_link_core::{Clock, CoreSigner, SystemClock, ct_equals_str};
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
    EventIdConflict,
}

impl NackReason {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Revoked => "revoked",
            Self::AclDenied => "acl_denied",
            Self::KeyMismatch => "key_mismatch",
            Self::Expired => "expired",
            Self::InvalidPayload => "invalid_payload",
            Self::EventIdConflict => "event_id_conflict",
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

/// Authoritative device-key binding preventing sender subject impersonation.
#[derive(Debug, Clone)]
pub struct SenderDeviceRecord {
    pub verifying_key: VerifyingKey,
    pub owner_sub: String,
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
        nacked: bool,
    },
    RetryableError {
        drop_id: String,
        event_id: String,
        message: String,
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

/// Directory binding `(tenant, device_id)` -> `(verifying_key, owner_sub)`.
///
/// Returning `Ok(None)` means the device is not yet registered locally (retryable so
/// a 2nd device added via `add-sender` isn't permanently NACKed); `Err(_)` signals a
/// transient directory read/parse error (also retryable).
pub trait SenderKeyDirectory: Send + Sync {
    fn lookup_device(&self, tenant: &str, device_id: &str) -> Result<Option<SenderDeviceRecord>>;
}

pub trait DropCommitSink: Send + Sync {
    /// Checked AFTER `(tenant, target_node_id)` & metadata checks and BEFORE expiry/key/revocation/ACL
    /// checks so lost-ACK retries can never NACK already-persisted data. Keyed by `(drop_id, ciphertext_sha256)`.
    fn get_pending_ack(
        &self,
        drop_id: &str,
        ciphertext_sha256: &str,
    ) -> Result<Option<(String, OwnerReceipt)>>;
    fn record_pending_ack(
        &self,
        drop_id: &str,
        ciphertext_sha256: &str,
        event_id: &str,
        receipt: &OwnerReceipt,
    ) -> Result<()>;
    fn clear_pending_ack(&self, drop_id: &str, ciphertext_sha256: &str) -> Result<()>;
    /// Checked BEFORE `next_revision()` so lost-ACK retries never burn revision numbers.
    fn get_committed(
        &self,
        workspace: &str,
        event_id: &str,
    ) -> Result<Option<(String, OwnerReceipt)>>;
    fn next_revision(&self, workspace: &str) -> Result<u64>;
    /// Implementations MUST atomically persist payload + idempotency + signed receipt +
    /// pending-ACK record keyed by `(drop_id, ciphertext_sha256)`.
    #[allow(clippy::too_many_arguments)]
    fn commit_drop_atomic(
        &self,
        drop_id: &str,
        ciphertext_sha256: &str,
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
    clock: Arc<dyn Clock>,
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
            clock: Arc::new(SystemClock),
        }
    }

    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }

    async fn nack_item(&self, drop_id: &str, event_id: &str, reason: NackReason) -> DrainOutcome {
        match self.gateway.nack_drop(drop_id, event_id, reason).await {
            Ok(()) => DrainOutcome::Nacked {
                drop_id: drop_id.to_owned(),
                event_id: event_id.to_owned(),
                reason,
            },
            Err(e) => DrainOutcome::RetryableError {
                drop_id: drop_id.to_owned(),
                event_id: event_id.to_owned(),
                message: format!("nack delivery failed ({}): {e}", reason.as_str()),
            },
        }
    }

    async fn nack_conflict(&self, drop_id: &str, event_id: &str) -> DrainOutcome {
        let nacked = self
            .gateway
            .nack_drop(drop_id, event_id, NackReason::EventIdConflict)
            .await
            .is_ok();
        DrainOutcome::Conflict {
            drop_id: drop_id.to_owned(),
            event_id: event_id.to_owned(),
            nacked,
        }
    }

    /// Executes a single offline-drop drain cycle enforcing the mandatory **revocation-first barrier**:
    /// refuses to call `list_drops()` unless `sync_revocations()` succeeds with a monotonic `revocation_seq`!
    /// Uses `self.clock` to re-check expiry & offline acceptance window right before commit.
    pub async fn drain_once(&self, _hint_now_unix: i64) -> Result<DrainSummary> {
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

            // Pre-check tenant/node & metadata BEFORE pending-ACK lookup so hostile/wrong-tenant
            // summaries can never trigger ACK replay.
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

            // P1 #4 invariant: replay authenticated pending-ACK BEFORE expiry/key/revocation/ACL
            // checks; propagate storage read errors as RetryableError (NEVER fall through to NACK!).
            match self
                .commit_sink
                .get_pending_ack(&item.drop_id, &env.ciphertext_sha256)
            {
                Ok(Some((acked_event_id, pending_receipt))) => {
                    match self
                        .gateway
                        .ack_drop(&item.drop_id, &acked_event_id, &pending_receipt)
                        .await
                    {
                        Ok(()) => {
                            let _ = self
                                .commit_sink
                                .clear_pending_ack(&item.drop_id, &env.ciphertext_sha256);
                            outcomes.push(DrainOutcome::Acked {
                                drop_id: item.drop_id,
                                event_id: acked_event_id,
                                receipt: pending_receipt,
                            });
                        }
                        Err(e) => outcomes.push(DrainOutcome::RetryableError {
                            drop_id: item.drop_id,
                            event_id: acked_event_id,
                            message: format!("pending ack replay failed: {e}"),
                        }),
                    }
                    continue;
                }
                Ok(None) => {}
                Err(e) => {
                    outcomes.push(DrainOutcome::RetryableError {
                        drop_id: item.drop_id,
                        event_id,
                        message: format!("get_pending_ack failed: {e}"),
                    });
                    continue;
                }
            }

            let now_pre = self.clock.now_s();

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
            if now_pre >= env.aad.expires_at_unix {
                outcomes.push(
                    self.nack_item(&item.drop_id, &event_id, NackReason::Expired)
                        .await,
                );
                continue;
            }
            let sender_rec = match self
                .sender_keys
                .lookup_device(&self.tenant, &env.aad.sender_device_id)
            {
                Ok(Some(rec)) => rec,
                Ok(None) => {
                    outcomes.push(DrainOutcome::RetryableError {
                        drop_id: item.drop_id,
                        event_id,
                        message: format!(
                            "sender device `{}` not yet registered; run `escurel gateway add-sender`",
                            env.aad.sender_device_id
                        ),
                    });
                    continue;
                }
                Err(e) => {
                    outcomes.push(DrainOutcome::RetryableError {
                        drop_id: item.drop_id,
                        event_id,
                        message: format!("sender device directory lookup failed: {e}"),
                    });
                    continue;
                }
            };
            // Pre-check authoritative owner subject revocation too!
            if self
                .revocations
                .is_revoked(&env.aad.sender_device_id, &sender_rec.owner_sub)
            {
                outcomes.push(
                    self.nack_item(&item.drop_id, &event_id, NackReason::Revoked)
                        .await,
                );
                continue;
            }

            let mut parts = Vec::with_capacity(env.parts.len());
            let mut fetch_err: Option<String> = None;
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
                    Err(e) => {
                        fetch_err = Some(e.to_string());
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
            if let Some(msg) = fetch_err {
                outcomes.push(DrainOutcome::RetryableError {
                    drop_id: item.drop_id,
                    event_id,
                    message: format!("part fetch failed: {msg}"),
                });
                continue;
            }

            // Re-read clock right after network fetches before opening & committing!
            let now_commit = self.clock.now_s();
            let (inner, content) = match open_drop(
                self.hpke_keypair.as_ref(),
                env,
                &parts,
                &expected_ctx,
                &sender_rec.verifying_key,
                now_commit,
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

            // P0 invariant: inner.sender_sub MUST match authoritative device owner_sub!
            if !ct_equals_str(&inner.sender_sub, &sender_rec.owner_sub) {
                outcomes.push(
                    self.nack_item(&item.drop_id, &event_id, NackReason::KeyMismatch)
                        .await,
                );
                continue;
            }

            // Live revocation check covering BOTH sender_device_id and authoritative owner_sub.
            if self
                .revocations
                .is_revoked(&inner.sender_device_id, &sender_rec.owner_sub)
            {
                outcomes.push(
                    self.nack_item(&item.drop_id, &event_id, NackReason::Revoked)
                        .await,
                );
                continue;
            }

            // Live workspace ACL check (owner authority!).
            if !self.acl.can_write(
                &sender_rec.owner_sub,
                &inner.sender_device_id,
                &inner.workspace,
            ) {
                outcomes.push(
                    self.nack_item(&item.drop_id, &event_id, NackReason::AclDenied)
                        .await,
                );
                continue;
            }

            // Re-check offline acceptance window immediately before commit (overflow-safe!).
            if now_commit >= env.aad.expires_at_unix
                || inner.issued_at_unix > now_commit.saturating_add(MAX_FUTURE_CLOCK_SKEW_SEC)
                || now_commit.saturating_sub(inner.issued_at_unix) > self.max_offline_age_sec
            {
                outcomes.push(
                    self.nack_item(&item.drop_id, &event_id, NackReason::Expired)
                        .await,
                );
                continue;
            }

            // Check idempotency BEFORE `next_revision()`, handling errors per-item (never aborting batch!).
            match self
                .commit_sink
                .get_committed(&inner.workspace, &inner.event_id)
            {
                Ok(Some((existing_sha, existing_receipt))) => {
                    if ct_equals_str(&existing_sha, &inner.content_sha256) {
                        if let Err(e) = self.commit_sink.record_pending_ack(
                            &item.drop_id,
                            &env.ciphertext_sha256,
                            &inner.event_id,
                            &existing_receipt,
                        ) {
                            outcomes.push(DrainOutcome::RetryableError {
                                drop_id: item.drop_id,
                                event_id: inner.event_id,
                                message: format!("record_pending_ack failed: {e}"),
                            });
                            continue;
                        }
                        if self
                            .gateway
                            .ack_drop(&item.drop_id, &inner.event_id, &existing_receipt)
                            .await
                            .is_ok()
                        {
                            let _ = self
                                .commit_sink
                                .clear_pending_ack(&item.drop_id, &env.ciphertext_sha256);
                            outcomes.push(DrainOutcome::Acked {
                                drop_id: item.drop_id,
                                event_id: inner.event_id,
                                receipt: existing_receipt,
                            });
                        } else {
                            outcomes.push(DrainOutcome::RetryableError {
                                drop_id: item.drop_id,
                                event_id: inner.event_id,
                                message: "ack delivery failed on already-committed drop".to_owned(),
                            });
                        }
                    } else {
                        outcomes.push(self.nack_conflict(&item.drop_id, &inner.event_id).await);
                    }
                    continue;
                }
                Ok(None) => {}
                Err(e) => {
                    outcomes.push(DrainOutcome::RetryableError {
                        drop_id: item.drop_id,
                        event_id: inner.event_id,
                        message: format!("get_committed failed: {e}"),
                    });
                    continue;
                }
            }

            let revision = match self.commit_sink.next_revision(&inner.workspace) {
                Ok(r) => r,
                Err(e) => {
                    outcomes.push(DrainOutcome::RetryableError {
                        drop_id: item.drop_id,
                        event_id: inner.event_id,
                        message: format!("next_revision failed: {e}"),
                    });
                    continue;
                }
            };
            let receipt = match sign_owner_receipt(
                self.receipt_signer.as_ref(),
                &inner.event_id,
                &inner.workspace,
                &self.node_id,
                revision,
                &inner.content_sha256,
                now_commit,
            ) {
                Ok(r) => r,
                Err(e) => {
                    outcomes.push(DrainOutcome::RetryableError {
                        drop_id: item.drop_id,
                        event_id: inner.event_id,
                        message: format!("sign_owner_receipt failed: {e}"),
                    });
                    continue;
                }
            };

            // Re-read clock immediately before commit (P2 polish).
            let now_final = self.clock.now_s();
            if now_final >= env.aad.expires_at_unix
                || inner.issued_at_unix > now_final.saturating_add(MAX_FUTURE_CLOCK_SKEW_SEC)
                || now_final.saturating_sub(inner.issued_at_unix) > self.max_offline_age_sec
            {
                outcomes.push(
                    self.nack_item(&item.drop_id, &event_id, NackReason::Expired)
                        .await,
                );
                continue;
            }

            match self.commit_sink.commit_drop_atomic(
                &item.drop_id,
                &env.ciphertext_sha256,
                &env.aad,
                &inner,
                &content,
                &receipt,
            ) {
                Ok(DropCommitOutcome::Committed(final_receipt))
                | Ok(DropCommitOutcome::AlreadyCommitted(final_receipt)) => {
                    if let Err(e) = self.commit_sink.record_pending_ack(
                        &item.drop_id,
                        &env.ciphertext_sha256,
                        &inner.event_id,
                        &final_receipt,
                    ) {
                        outcomes.push(DrainOutcome::RetryableError {
                            drop_id: item.drop_id,
                            event_id: inner.event_id,
                            message: format!("record_pending_ack failed: {e}"),
                        });
                        continue;
                    }
                    match self
                        .gateway
                        .ack_drop(&item.drop_id, &inner.event_id, &final_receipt)
                        .await
                    {
                        Ok(()) => {
                            let _ = self
                                .commit_sink
                                .clear_pending_ack(&item.drop_id, &env.ciphertext_sha256);
                            outcomes.push(DrainOutcome::Acked {
                                drop_id: item.drop_id,
                                event_id: inner.event_id,
                                receipt: final_receipt,
                            });
                        }
                        Err(e) => outcomes.push(DrainOutcome::RetryableError {
                            drop_id: item.drop_id,
                            event_id: inner.event_id,
                            message: format!("ack delivery failed: {e}"),
                        }),
                    }
                }
                Ok(DropCommitOutcome::Conflict) => {
                    outcomes.push(self.nack_conflict(&item.drop_id, &inner.event_id).await);
                }
                Err(AdapterError::PayloadTooLarge(_)) | Err(AdapterError::InvalidRequest(_)) => {
                    outcomes.push(
                        self.nack_item(&item.drop_id, &inner.event_id, NackReason::InvalidPayload)
                            .await,
                    );
                }
                Err(AdapterError::Forbidden(_)) => {
                    outcomes.push(
                        self.nack_item(&item.drop_id, &inner.event_id, NackReason::AclDenied)
                            .await,
                    );
                }
                Err(e) => {
                    outcomes.push(DrainOutcome::RetryableError {
                        drop_id: item.drop_id,
                        event_id: inner.event_id,
                        message: format!("commit_drop_atomic failed: {e}"),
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
