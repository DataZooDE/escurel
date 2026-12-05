//! Mirror of a tenant's accepted pages to a remote store.
//!
//! The working copy (the lane store and the index) stays where it is; a
//! mirrored page is additionally written to a [`RemoteStore`] that other
//! people may edit as well. Every write of a mirrored page runs one sequence:
//!
//! 1. **Reserve**, under the caller's write gate: the caller has done all its
//!    checks (and the embedding) on the final bytes. The mirror checks the
//!    ledger, writes the journal entry with the full bytes and reserves the
//!    page. The gate is released.
//! 2. **Remote**, with no lock held: the conditional write, expecting the
//!    version that belongs to the page the caller's write was checked against.
//! 3. **Finalise**, under the gate again: the working copy, the ledger, the
//!    journal entry closed, the reservation released.
//!
//! A crash anywhere leaves a journal entry that [`Mirror::recover`] finishes or
//! abandons by looking at the remote file's versions. See
//! `docs/spec/storage.md` §"Remote store mirror".

use std::collections::HashMap;
use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use escurel_storage::remote::sha256_hex;
use escurel_storage::{Key, RemoteMeta, RemoteRef, RemoteStore, StoreError};
use tokio::sync::MutexGuard;

mod db;
mod observations;
mod scope;

pub use db::{FileState, JournalEntry, LedgerEntry, Operation, Stage};
pub use observations::{Observation, Observations};
pub use scope::{MirrorScope, ORIGINALS_FOLDER};

use db::{MirrorDb, now_ms};

/// The operation a reservation names while a write's outcome is unknown.
const RECOVERY: &str = "recovery";

/// The mirror's directory inside the tenant directory: the ledger and journal
/// database and the observations. Outside `markdown/**`.
pub const MIRROR_DIR: &str = "mirror";

/// Timing of the remote step.
#[derive(Debug, Clone)]
pub struct MirrorOptions {
    /// One remote call may take this long; then it counts as unavailable
    /// (and possibly applied).
    pub remote_timeout: Duration,
    /// How long a write keeps retrying a store that refused for now
    /// (unavailable, throttled) when the write provably did not land.
    pub retry_budget: Duration,
    /// First wait between such retries; doubles each time.
    pub retry_backoff: Duration,
    /// How long an abandoned journal entry is kept.
    pub abandoned_keep: Duration,
}

impl Default for MirrorOptions {
    fn default() -> Self {
        Self {
            remote_timeout: Duration::from_secs(10),
            retry_budget: Duration::from_secs(10),
            retry_backoff: Duration::from_millis(250),
            abandoned_keep: Duration::from_secs(24 * 3600),
        }
    }
}

/// A point in the sequence, for [`StepHook`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MirrorStep {
    /// The journal entry is written and the page reserved; nothing remote yet.
    Reserved,
    /// The remote store confirmed the write; the working copy is unchanged.
    RemoteDone,
    /// The working copy holds the new bytes; the ledger does not yet.
    WorkingCopyApplied,
}

impl MirrorStep {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Reserved => "after-reserve",
            Self::RemoteDone => "after-remote",
            Self::WorkingCopyApplied => "after-working-copy",
        }
    }

    /// The step named by [`Self::as_str`].
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        [Self::Reserved, Self::RemoteDone, Self::WorkingCopyApplied]
            .into_iter()
            .find(|step| step.as_str() == s)
    }
}

/// Called after each [`MirrorStep`]. Tests use it to stop the process at a
/// step; production installs none.
pub type StepHook =
    Arc<dyn Fn(MirrorStep) -> Pin<Box<dyn Future<Output = ()> + Send>> + Send + Sync>;

/// The error type a [`WorkingCopy`] answers.
pub type WorkingCopyError = Box<dyn std::error::Error + Send + Sync>;

/// The working copy's side of the finalise step.
#[async_trait]
pub trait WorkingCopy: Send + Sync {
    /// Make the working copy hold `content` for `page_id` (lane and index),
    /// recording `principal` as the writer. Idempotent: recovery may call it
    /// for bytes the working copy already holds. The mirror calls it inside
    /// [`escurel_storage::sequenced::sequenced`] for `page_id`.
    async fn apply(
        &self,
        page_id: &str,
        content: &str,
        principal: Option<&str>,
    ) -> Result<(), WorkingCopyError>;
}

/// One write of a mirrored page.
#[derive(Debug, Clone, Default)]
pub struct WriteRequest<'a> {
    pub page_id: &'a str,
    /// The final canonical bytes.
    pub content: &'a str,
    /// SHA-256 of the working-copy page the caller's write was checked
    /// against, `None` when there was none. The expected remote version is the
    /// ledger's version of exactly this page; a ledger that holds something
    /// else answers *changed*.
    pub base_sha256: Option<&'a str>,
    /// `Update` for a plain write; `Create` is chosen when the page has no
    /// ledger row.
    pub operation: Option<Operation>,
    pub principal: Option<&'a str>,
    pub draft_id: Option<&'a str>,
    pub draft_sha256: Option<&'a str>,
    pub reviewer: Option<&'a str>,
    pub reason: Option<&'a str>,
    pub editors: Vec<String>,
}

/// A reserved write: the journal entry and the remote file it targets.
#[derive(Debug, Clone)]
pub struct Ticket {
    entry: JournalEntry,
    key: Key,
}

impl Ticket {
    #[must_use]
    pub fn page_id(&self) -> &str {
        &self.entry.page_id
    }

    #[must_use]
    pub fn entry(&self) -> &JournalEntry {
        &self.entry
    }
}

/// How the remote step ended.
#[derive(Debug)]
pub enum RemoteOutcome {
    /// Our bytes are in the remote store as `ours`; `later` are versions
    /// someone saved on top since (empty on the normal path).
    Written {
        ours: RemoteMeta,
        later: Vec<RemoteMeta>,
        head_body: Option<Bytes>,
    },
    /// Nothing was written (precondition failed, or the store refused and the
    /// write provably did not land). The entry is abandoned.
    Refused(StoreError),
    /// The store could not tell whether the write landed. The entry and the
    /// reservation stay until [`Mirror::recover`] can tell.
    Unknown(StoreError),
}

/// What [`Mirror::recover`] did.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct RecoverySummary {
    pub finalised: Vec<String>,
    pub abandoned: Vec<String>,
    pub pending: Vec<String>,
    pub expired: usize,
}

enum Resolution {
    /// Our bytes are the version directly after the expected one (or the
    /// first version of a created file).
    Ours {
        ours: RemoteMeta,
        later: Vec<RemoteMeta>,
        head_body: Option<Bytes>,
    },
    /// The remote file is still at the expected version (or absent for a
    /// create): our write did not land.
    NotWritten,
    /// Something else is there: someone else's version, a gap, a gone file.
    Overtaken {
        head: Option<RemoteMeta>,
        head_body: Option<Bytes>,
        later: Vec<RemoteMeta>,
    },
}

/// See the crate documentation.
pub struct Mirror {
    tenant: String,
    scope: MirrorScope,
    remote: Arc<dyn RemoteStore>,
    db: MirrorDb,
    observations: Observations,
    reservations: Mutex<HashMap<String, String>>,
    options: MirrorOptions,
    hook: Option<StepHook>,
}

fn changed(key: &Key) -> StoreError {
    StoreError::Changed(key.clone())
}

impl Mirror {
    /// Open (or create) the mirror of `tenant` in `tenant_dir/mirror/`.
    ///
    /// # Errors
    ///
    /// The ledger database cannot be opened.
    pub fn open(
        tenant_dir: &Path,
        tenant: &str,
        scope: MirrorScope,
        remote: Arc<dyn RemoteStore>,
        options: MirrorOptions,
    ) -> Result<Self, StoreError> {
        let dir = tenant_dir.join(MIRROR_DIR);
        let db = MirrorDb::open(&dir.join("mirror.duckdb"))?;
        Ok(Self {
            tenant: tenant.to_owned(),
            scope,
            remote,
            db,
            observations: Observations::new(dir.join("observations")),
            reservations: Mutex::new(HashMap::new()),
            options,
            hook: None,
        })
    }

    /// Install a [`StepHook`].
    #[must_use]
    pub fn with_hook(mut self, hook: StepHook) -> Self {
        self.hook = Some(hook);
        self
    }

    #[must_use]
    pub fn scope(&self) -> &MirrorScope {
        &self.scope
    }

    #[must_use]
    pub fn remote(&self) -> &Arc<dyn RemoteStore> {
        &self.remote
    }

    #[must_use]
    pub fn observations(&self) -> &Observations {
        &self.observations
    }

    /// `true` when `page_id` (a lane path) is mirrored.
    #[must_use]
    pub fn is_mirrored(&self, page_id: &str) -> bool {
        self.scope.is_mirrored(page_id)
    }

    /// The ledger row of `page_id`.
    ///
    /// # Errors
    ///
    /// The ledger cannot be read.
    pub fn ledger_entry(&self, page_id: &str) -> Result<Option<LedgerEntry>, StoreError> {
        self.db.ledger_get(page_id)
    }

    /// Every ledger row.
    ///
    /// # Errors
    ///
    /// The ledger cannot be read.
    pub fn ledger(&self) -> Result<Vec<LedgerEntry>, StoreError> {
        self.db.ledger_all()
    }

    /// Every journal entry, oldest first.
    ///
    /// # Errors
    ///
    /// The journal cannot be read.
    pub fn journal(&self) -> Result<Vec<JournalEntry>, StoreError> {
        self.db.journal_all()
    }

    /// Journal entries that are neither finished nor abandoned.
    #[must_use]
    pub fn pending_count(&self) -> usize {
        self.db.journal_all().map_or(0, |j| {
            j.iter().filter(|e| e.stage != Stage::Abandoned).count()
        })
    }

    async fn step(&self, step: MirrorStep) {
        if let Some(hook) = &self.hook {
            hook(step).await;
        }
    }

    fn remote_key(&self, remote_path: &str) -> Result<Key, StoreError> {
        Key::new(self.tenant.clone(), remote_path.to_owned())
            .map_err(|e| StoreError::Io(std::io::Error::other(e.to_string())))
    }

    fn release(&self, page_id: &str) {
        self.reservations
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(page_id);
    }

    /// Step 1. The caller holds its write gate and has checked `req.content`.
    ///
    /// # Errors
    ///
    /// * [`StoreError::Reserved`]: another write of the page is in flight.
    /// * [`StoreError::Changed`]: the ledger does not hold the page the
    ///   caller's write was checked against, or the remote file was edited
    ///   and that edit is undecided.
    /// * [`StoreError::Io`]: `page_id` is not mirrored, or the journal cannot
    ///   be written.
    pub fn reserve(&self, req: &WriteRequest<'_>) -> Result<Ticket, StoreError> {
        let remote_path = self.scope.remote_path(req.page_id).ok_or_else(|| {
            StoreError::Io(std::io::Error::other(format!(
                "{} is not a mirrored page",
                req.page_id
            )))
        })?;
        let key = self.remote_key(&remote_path)?;
        let mut reservations = self
            .reservations
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if let Some(operation) = reservations.get(req.page_id) {
            return Err(StoreError::Reserved {
                key,
                operation: operation.clone(),
            });
        }
        let row = self.db.ledger_get(req.page_id)?;
        let (operation, remote_id, expected_version) = match &row {
            Some(row) => {
                if row.state != FileState::InStep
                    || req.base_sha256 != Some(row.accepted_sha256.as_str())
                {
                    return Err(changed(&key));
                }
                (
                    req.operation.unwrap_or(Operation::Update),
                    Some(row.remote_id.clone()),
                    Some(row.write_base.clone()),
                )
            }
            // No ledger row: the remote store has never held this page.
            None => (Operation::Create, None, None),
        };
        // The codec arrives with the store clients; until then the remote
        // form is the canonical form.
        let encoded = req.content.as_bytes().to_vec();
        let now = now_ms();
        let mut entry = JournalEntry {
            entry_id: 0,
            page_id: req.page_id.to_owned(),
            operation,
            canonical: req.content.as_bytes().to_vec(),
            encoded_sha256: sha256_hex(&encoded),
            encoded,
            remote_path,
            remote_id,
            expected_version,
            draft_id: req.draft_id.map(str::to_owned),
            draft_sha256: req.draft_sha256.map(str::to_owned),
            reviewer: req.reviewer.map(str::to_owned),
            reason: req.reason.map(str::to_owned),
            editors: req.editors.clone(),
            principal: req.principal.map(str::to_owned),
            stage: Stage::Reserved,
            result_id: None,
            result_version: None,
            created_ms: now,
            updated_ms: now,
        };
        entry.entry_id = self.db.journal_insert(&entry)?;
        reservations.insert(req.page_id.to_owned(), operation.as_str().to_owned());
        Ok(Ticket { entry, key })
    }

    async fn write_once(&self, entry: &JournalEntry, key: &Key) -> Result<RemoteMeta, StoreError> {
        let body = Bytes::from(entry.encoded.clone());
        let call = async {
            match (&entry.remote_id, &entry.expected_version) {
                (Some(id), Some(expected)) => {
                    let file = RemoteRef {
                        key: key.clone(),
                        id: id.clone(),
                    };
                    self.remote.replace(&file, body, expected).await
                }
                _ => self.remote.create(key, body).await,
            }
        };
        match tokio::time::timeout(self.options.remote_timeout, call).await {
            Ok(r) => r,
            Err(_) => Err(StoreError::Unavailable(format!(
                "remote store did not answer within {:?}",
                self.options.remote_timeout
            ))),
        }
    }

    /// Read the remote file's versions to tell whether `entry` landed.
    async fn resolve(&self, entry: &JournalEntry, key: &Key) -> Result<Resolution, StoreError> {
        let file = match &entry.remote_id {
            Some(id) => RemoteRef {
                key: key.clone(),
                id: id.clone(),
            },
            None => match self.remote.stat(key).await? {
                None => return Ok(Resolution::NotWritten),
                Some(head) => head.file,
            },
        };
        let versions = match self.remote.versions(&file).await {
            Ok(v) => v,
            Err(StoreError::NotFound(_)) => {
                return Ok(Resolution::Overtaken {
                    head: None,
                    head_body: None,
                    later: Vec::new(),
                });
            }
            Err(e) => return Err(e),
        };
        let ours_at = match &entry.expected_version {
            None => Some(0),
            Some(expected) => match versions.iter().position(|v| &v.version == expected) {
                Some(i) if i + 1 == versions.len() => return Ok(Resolution::NotWritten),
                Some(i) => Some(i + 1),
                None => None,
            },
        };
        let head = versions.last().cloned();
        let head_body = match &head {
            Some(h) => Some(self.remote.read_version(&file, &h.version).await?),
            None => None,
        };
        match ours_at {
            Some(i) if versions[i].sha256 == entry.encoded_sha256 => Ok(Resolution::Ours {
                ours: versions[i].clone(),
                later: versions[i + 1..].to_vec(),
                head_body,
            }),
            other => Ok(Resolution::Overtaken {
                head,
                head_body,
                later: other.map_or_else(Vec::new, |i| versions[i..].to_vec()),
            }),
        }
    }

    /// Step 2, with no lock held.
    pub async fn remote_write(&self, ticket: &Ticket) -> RemoteOutcome {
        let deadline = tokio::time::Instant::now() + self.options.retry_budget;
        let mut backoff = self.options.retry_backoff;
        loop {
            let err = match self.write_once(&ticket.entry, &ticket.key).await {
                Ok(meta) => {
                    return RemoteOutcome::Written {
                        ours: meta,
                        later: Vec::new(),
                        head_body: None,
                    };
                }
                // 404, 409 and 412 all mean changed or gone: nothing written.
                Err(StoreError::Changed(_) | StoreError::NotFound(_)) => {
                    return RemoteOutcome::Refused(changed(&ticket.key));
                }
                Err(e) => e,
            };
            // Anything else may have landed: look before deciding.
            match self.resolve(&ticket.entry, &ticket.key).await {
                Ok(Resolution::Ours {
                    ours,
                    later,
                    head_body,
                }) => {
                    return RemoteOutcome::Written {
                        ours,
                        later,
                        head_body,
                    };
                }
                Ok(Resolution::Overtaken { .. }) => {
                    return RemoteOutcome::Refused(changed(&ticket.key));
                }
                Ok(Resolution::NotWritten) => {
                    if tokio::time::Instant::now() + backoff >= deadline {
                        return RemoteOutcome::Refused(match err {
                            StoreError::Unavailable(_) => err,
                            other => StoreError::Unavailable(other.to_string()),
                        });
                    }
                    tracing::info!(page_id = %ticket.entry.page_id, error = %err, "remote write refused for now; retrying");
                    tokio::time::sleep(backoff).await;
                    backoff = backoff.saturating_mul(2);
                }
                Err(resolve_err) => {
                    tracing::warn!(
                        page_id = %ticket.entry.page_id,
                        error = %err,
                        resolve_error = %resolve_err,
                        "remote write outcome unknown; the journal entry stays for recovery"
                    );
                    return RemoteOutcome::Unknown(StoreError::Unavailable(format!(
                        "{err}; whether the write landed is not known yet ({resolve_err})"
                    )));
                }
            }
        }
    }

    /// Step 3, under the gate: the working copy, the ledger, the journal.
    async fn finalise_entry(
        &self,
        entry: &JournalEntry,
        ours: &RemoteMeta,
        later: &[RemoteMeta],
        head_body: Option<&Bytes>,
        wc: &dyn WorkingCopy,
    ) -> Result<(), StoreError> {
        self.db.journal_set_stage(
            entry.entry_id,
            Stage::RemoteDone,
            Some((&ours.file.id, &ours.version)),
        )?;
        let ledger_id = if entry.operation == Operation::Original {
            format!("{}#{}", entry.page_id, ours.file.id)
        } else {
            let content = String::from_utf8_lossy(&entry.canonical).into_owned();
            escurel_storage::sequenced::sequenced(
                &entry.page_id,
                wc.apply(&entry.page_id, &content, entry.principal.as_deref()),
            )
            .await
            .map_err(|e| {
                StoreError::Io(std::io::Error::other(format!(
                    "the remote store holds the write, the working copy failed: {e}"
                )))
            })?;
            self.step(MirrorStep::WorkingCopyApplied).await;
            entry.page_id.clone()
        };
        let head = later.last().unwrap_or(ours);
        if !later.is_empty()
            && let Some(body) = head_body
        {
            self.observations
                .save(&entry.page_id, &head.version, body)?;
        }
        self.db.ledger_upsert(&LedgerEntry {
            page_id: ledger_id,
            remote_id: ours.file.id.clone(),
            remote_path: ours.file.key.path().to_owned(),
            accepted_sha256: sha256_hex(&entry.canonical),
            accepted_version: ours.version.clone(),
            write_base: ours.version.clone(),
            observed_version: head.version.clone(),
            observed_sha256: head.sha256.clone(),
            editors: later.iter().filter_map(|v| v.editor.clone()).collect(),
            editors_complete: later.iter().all(|v| v.editor.is_some()),
            state: if later.is_empty() {
                FileState::InStep
            } else {
                FileState::Edited
            },
            open_proposal: None,
            updated_ms: now_ms(),
        })?;
        self.db.journal_delete(entry.entry_id)?;
        self.release(&entry.page_id);
        Ok(())
    }

    /// Give up on `entry`: nothing of it is in the remote store.
    fn abandon_entry(&self, entry: &JournalEntry) -> Result<(), StoreError> {
        self.db
            .journal_set_stage(entry.entry_id, Stage::Abandoned, None)?;
        self.release(&entry.page_id);
        Ok(())
    }

    /// The remote file holds someone else's version: record it as observed (a
    /// direct edit, which locks the page until it is decided).
    fn note_overtaken(
        &self,
        entry: &JournalEntry,
        head: Option<&RemoteMeta>,
        head_body: Option<&Bytes>,
        later: &[RemoteMeta],
    ) -> Result<(), StoreError> {
        let (Some(head), Some(body)) = (head, head_body) else {
            return Ok(());
        };
        self.observations
            .save(&entry.page_id, &head.version, body)?;
        if let Some(mut row) = self.db.ledger_get(&entry.page_id)?
            && row.remote_id == head.file.id
            && row.observed_version != head.version
        {
            row.observed_version = head.version.clone();
            row.observed_sha256 = head.sha256.clone();
            row.editors = later.iter().filter_map(|v| v.editor.clone()).collect();
            row.editors_complete = !later.is_empty() && later.iter().all(|v| v.editor.is_some());
            row.state = FileState::Edited;
            row.updated_ms = now_ms();
            self.db.ledger_upsert(&row)?;
        }
        Ok(())
    }

    /// The whole sequence for one page write. `guard` is the caller's held
    /// write gate (`gate`'s guard): it is released for the remote step and
    /// taken again for the finalise step, and handed back either way.
    pub async fn write_sequence<'g>(
        &self,
        gate: &'g tokio::sync::Mutex<()>,
        guard: MutexGuard<'g, ()>,
        req: &WriteRequest<'_>,
        wc: &dyn WorkingCopy,
    ) -> (MutexGuard<'g, ()>, Result<RemoteMeta, StoreError>) {
        let (guard, reserved) = match self.reserve(req) {
            // An earlier write of this page ended unknown: settle it first
            // (remote reads without the gate), then reserve again. The
            // caller's base check still holds: `reserve` compares the base
            // with the ledger, which recovery may have moved.
            Err(StoreError::Reserved { operation, .. }) if operation == RECOVERY => {
                drop(guard);
                if let Err(e) = self.recover_filtered(wc, gate, Some(req.page_id)).await {
                    tracing::warn!(page_id = %req.page_id, error = %e, "mirror: recovery before a write failed");
                }
                let guard = gate.lock().await;
                let reserved = self.reserve(req);
                (guard, reserved)
            }
            other => (guard, other),
        };
        let ticket = match reserved {
            Ok(t) => t,
            Err(StoreError::Reserved { operation, key }) if operation == RECOVERY => {
                return (
                    guard,
                    Err(StoreError::Unavailable(format!(
                        "{key:?}: an earlier write's outcome is still unknown; the remote store \
                         cannot be read yet"
                    ))),
                );
            }
            Err(e) => return (guard, Err(e)),
        };
        self.step(MirrorStep::Reserved).await;
        drop(guard);
        let outcome = self.remote_write(&ticket).await;
        if let RemoteOutcome::Written { ours, .. } = &outcome {
            // Best effort: recovery reads the remote store either way.
            if let Err(e) = self.db.journal_set_stage(
                ticket.entry.entry_id,
                Stage::RemoteDone,
                Some((&ours.file.id, &ours.version)),
            ) {
                tracing::warn!(error = %e, "mirror journal: could not record the remote result");
            }
            self.step(MirrorStep::RemoteDone).await;
        }
        let guard = gate.lock().await;
        let result = match outcome {
            RemoteOutcome::Written {
                ours,
                later,
                head_body,
            } => self
                .finalise_entry(&ticket.entry, &ours, &later, head_body.as_ref(), wc)
                .await
                .map(|()| ours),
            RemoteOutcome::Refused(e) => self.abandon_entry(&ticket.entry).and(Err(e)),
            RemoteOutcome::Unknown(e) => {
                // The page stays reserved until recovery can tell.
                self.hold_reservation(&ticket.entry);
                Err(e)
            }
        };
        (guard, result)
    }

    /// Mirror an original file (the bytes behind a document page) to
    /// `originals/<name>`. Create-only: two uploads are two files. Journalled
    /// like a page write; the working copy already holds the blob.
    ///
    /// # Errors
    ///
    /// As [`Self::remote_write`]; [`StoreError::Changed`] when the name is
    /// taken in the remote store.
    pub async fn put_original(
        &self,
        page_id: &str,
        name: &str,
        body: Bytes,
        principal: Option<&str>,
    ) -> Result<RemoteMeta, StoreError> {
        let remote_path = MirrorScope::original_path(name);
        let key = self.remote_key(&remote_path)?;
        let now = now_ms();
        let mut entry = JournalEntry {
            entry_id: 0,
            page_id: page_id.to_owned(),
            operation: Operation::Original,
            canonical: Vec::new(),
            encoded_sha256: sha256_hex(&body),
            encoded: body.to_vec(),
            remote_path,
            remote_id: None,
            expected_version: None,
            draft_id: None,
            draft_sha256: None,
            reviewer: None,
            reason: None,
            editors: Vec::new(),
            principal: principal.map(str::to_owned),
            stage: Stage::Reserved,
            result_id: None,
            result_version: None,
            created_ms: now,
            updated_ms: now,
        };
        entry.entry_id = self.db.journal_insert(&entry)?;
        let ticket = Ticket { entry, key };
        match self.remote_write(&ticket).await {
            RemoteOutcome::Written {
                ours,
                later,
                head_body,
            } => {
                struct NoWorkingCopy;
                #[async_trait]
                impl WorkingCopy for NoWorkingCopy {
                    async fn apply(
                        &self,
                        _: &str,
                        _: &str,
                        _: Option<&str>,
                    ) -> Result<(), WorkingCopyError> {
                        Ok(())
                    }
                }
                self.finalise_entry(
                    &ticket.entry,
                    &ours,
                    &later,
                    head_body.as_ref(),
                    &NoWorkingCopy,
                )
                .await?;
                Ok(ours)
            }
            RemoteOutcome::Refused(e) => {
                self.db
                    .journal_set_stage(ticket.entry.entry_id, Stage::Abandoned, None)?;
                Err(e)
            }
            RemoteOutcome::Unknown(e) => Err(e),
        }
    }

    /// Finish or abandon every journal entry left by a crash (or by a write
    /// whose outcome was unknown), and drop abandoned entries older than
    /// [`MirrorOptions::abandoned_keep`]. Remote reads happen without `gate`;
    /// each finalise or abandon takes it.
    ///
    /// | Remote state found                         | Recovery                          |
    /// |--------------------------------------------|-----------------------------------|
    /// | still the expected version (or no file)    | abandon                           |
    /// | our bytes directly after the expected one  | finalise                          |
    /// | our bytes with later versions on top       | finalise, later ones observed     |
    /// | something else                             | abandon, the head is observed     |
    /// | store unreachable                          | entry and reservation stay        |
    ///
    /// # Errors
    ///
    /// The journal cannot be read.
    pub async fn recover(
        &self,
        wc: &dyn WorkingCopy,
        gate: &tokio::sync::Mutex<()>,
    ) -> Result<RecoverySummary, StoreError> {
        self.recover_filtered(wc, gate, None).await
    }

    async fn recover_filtered(
        &self,
        wc: &dyn WorkingCopy,
        gate: &tokio::sync::Mutex<()>,
        only: Option<&str>,
    ) -> Result<RecoverySummary, StoreError> {
        let mut summary = RecoverySummary::default();
        let keep_ms = i64::try_from(self.options.abandoned_keep.as_millis()).unwrap_or(i64::MAX);
        summary.expired = self.db.journal_expire(now_ms().saturating_sub(keep_ms))?;
        for entry in self.db.journal_all()? {
            if entry.stage == Stage::Abandoned || only.is_some_and(|p| p != entry.page_id) {
                continue;
            }
            let key = self.remote_key(&entry.remote_path)?;
            let resolution = self.resolve(&entry, &key).await;
            let _guard = gate.lock().await;
            match resolution {
                Ok(Resolution::Ours {
                    ours,
                    later,
                    head_body,
                }) => match self
                    .finalise_entry(&entry, &ours, &later, head_body.as_ref(), wc)
                    .await
                {
                    Ok(()) => summary.finalised.push(entry.page_id.clone()),
                    Err(e) => {
                        tracing::warn!(page_id = %entry.page_id, error = %e, "mirror recovery could not finalise");
                        self.hold_reservation(&entry);
                        summary.pending.push(entry.page_id.clone());
                    }
                },
                Ok(Resolution::NotWritten) => {
                    self.abandon_entry(&entry)?;
                    summary.abandoned.push(entry.page_id.clone());
                }
                Ok(Resolution::Overtaken {
                    head,
                    head_body,
                    later,
                }) => {
                    self.note_overtaken(&entry, head.as_ref(), head_body.as_ref(), &later)?;
                    self.abandon_entry(&entry)?;
                    summary.abandoned.push(entry.page_id.clone());
                }
                Err(e) => {
                    tracing::warn!(page_id = %entry.page_id, error = %e, "mirror recovery: remote store unreadable; entry kept");
                    self.hold_reservation(&entry);
                    summary.pending.push(entry.page_id.clone());
                }
            }
        }
        if !summary.finalised.is_empty()
            || !summary.abandoned.is_empty()
            || !summary.pending.is_empty()
        {
            tracing::info!(?summary, "mirror recovery");
        }
        Ok(summary)
    }

    fn hold_reservation(&self, entry: &JournalEntry) {
        if entry.operation != Operation::Original {
            self.reservations
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .insert(entry.page_id.clone(), RECOVERY.to_owned());
        }
    }
}
