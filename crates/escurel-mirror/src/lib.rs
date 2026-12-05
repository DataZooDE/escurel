//! Mirror of a tenant's accepted pages to a remote store.
//!
//! The working copy (the lane store and the index) stays where it is; a
//! mirrored page is additionally written to a [`RemoteStore`] that other
//! people may edit as well. Every write of a mirrored page runs one sequence:
//!
//! 1. **Reserve**, under the caller's write gate: the caller has done all its
//!    checks (and the embedding) on the final bytes. The mirror checks the
//!    ledger, writes the journal entry with the full bytes and reserves the
//!    page for that entry. The gate is released.
//! 2. **Remote**, with no lock held: the conditional write, expecting the
//!    version that belongs to the page the caller's write was checked against.
//! 3. **Finalise**, under the gate again: the working copy, the draft
//!    decision, the ledger, the journal entry closed, the entry's reservation
//!    released.
//!
//! A crash anywhere leaves a journal entry that [`Mirror::recover`] finishes or
//! abandons by looking at the remote file's versions. See
//! `docs/spec/storage.md` §"Remote store mirror".
//!
//! **Who may act on an entry.** A reservation belongs to one journal entry.
//! While the call that reserved it runs (reserve to finalise or abandon), the
//! entry is *live* and only that call settles it; if the call is dropped
//! (a client that disconnects), the entry is handed to recovery. Recovery takes
//! an entry only when no live call owns it and its journal row is still the
//! one it listed (entry ids are never reused), claims it so that two
//! recoveries never settle it twice, and reads the journal row again under the
//! gate before it finalises or abandons. It finalises an entry only while the
//! ledger still stands at the entry's base (or already at its result), so a
//! newer accepted state is never moved backwards. Releasing drops a
//! reservation only if the entry owns it.

use std::collections::{HashMap, HashSet};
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

mod codec;
mod db;
mod error;
mod identity;
mod observations;
mod scope;

pub use codec::{
    Codec, CodecError, Decoded, FencedFieldsCodec, NOTICE_FIELDS_CHANGED, NOTICE_FIELDS_DAMAGED,
    NOTICE_FIELDS_MISSING, PlainCodec,
};
pub use db::{FileState, JournalEntry, JournalKind, LedgerEntry, Operation, Stage};
pub use error::MirrorError;
pub use identity::{
    IDENTITY_MAX_BYTES, Identity, IdentityError, IdentityRules, canonical_identities, namespace_ok,
};
pub use observations::{Observation, Observations};
pub use scope::{MirrorScope, ORIGINALS_FOLDER};

use db::{MirrorDb, now_ms};

/// The operation a reservation names while a write's outcome is unknown.
const RECOVERY: &str = "recovery";

/// The mirror's directory inside the tenant directory: the ledger and journal
/// database and the observations. Outside `markdown/**`.
pub const MIRROR_DIR: &str = "mirror";

/// The default of [`MirrorOptions::max_remote_bytes`]: 8 MiB.
pub const DEFAULT_MAX_REMOTE_BYTES: u64 = 8 * 1024 * 1024;

/// Timing and limits of the remote step.
#[derive(Debug, Clone)]
pub struct MirrorOptions {
    /// One remote call may take this long; then it counts as unavailable
    /// (and possibly applied). Reading a write's outcome (the versions) is
    /// bounded by the same time as a whole.
    pub remote_timeout: Duration,
    /// How long a write keeps retrying a store that refused for now
    /// (unavailable, throttled) when the write provably did not land.
    pub retry_budget: Duration,
    /// First wait between such retries; doubles each time.
    pub retry_backoff: Duration,
    /// How long an abandoned journal entry is kept, and watched for a late
    /// landing.
    pub abandoned_keep: Duration,
    /// A remote version larger than this is not read: its page is recorded
    /// as a problem and nothing is saved as an observation.
    pub max_remote_bytes: u64,
    /// The remote store's account the gateway itself writes as. A version
    /// saved by it is nobody's edit: it never counts as an editor, and such
    /// a version counts as one with no author.
    pub service_editor: Option<String>,
    /// The namespace of the remote store's accounts in the canonical
    /// identity form ([`Identity`]). Accepting or filing a store proposal
    /// needs a verified identity of the caller in it; `None` refuses both.
    pub identity_namespace: Option<String>,
    /// How identities are canonicalised (which namespaces keep their case).
    pub identity_rules: IdentityRules,
    /// How a page is held in the remote store ([`Codec`]): the journal's
    /// `encoded` form is this codec's encoding, and every observed version is
    /// decoded with it before it becomes a store proposal.
    pub codec: Arc<dyn Codec>,
}

impl Default for MirrorOptions {
    fn default() -> Self {
        Self {
            remote_timeout: Duration::from_secs(10),
            retry_budget: Duration::from_secs(10),
            retry_backoff: Duration::from_millis(250),
            abandoned_keep: Duration::from_secs(24 * 3600),
            max_remote_bytes: DEFAULT_MAX_REMOTE_BYTES,
            service_editor: None,
            identity_namespace: None,
            identity_rules: IdentityRules::default(),
            codec: Arc::new(PlainCodec),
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
    /// The working copy holds the new bytes; the draft decision and the
    /// ledger do not yet.
    WorkingCopyApplied,
    /// Recovery took the page for an abandoned entry's late landing, under
    /// the gate; the entry is not yet moved out of `Abandoned`.
    LateLandingTaken,
    /// The draft decision is recorded; it is not yet announced, and the
    /// ledger and the journal entry are not yet updated.
    DraftDecided,
}

impl MirrorStep {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Reserved => "after-reserve",
            Self::RemoteDone => "after-remote",
            Self::WorkingCopyApplied => "after-working-copy",
            Self::LateLandingTaken => "after-late-take",
            Self::DraftDecided => "after-decide",
        }
    }

    /// The step named by [`Self::as_str`].
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        [
            Self::Reserved,
            Self::RemoteDone,
            Self::WorkingCopyApplied,
            Self::LateLandingTaken,
            Self::DraftDecided,
        ]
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

/// What [`WorkingCopy::decide`] found. An operational failure (the working
/// copy's database, for example) is not one of these: it is the call's
/// `Err`, and the decision is tried again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decided {
    /// The decision is recorded, now or earlier, or there is none to record.
    Recorded,
    /// A verified conflict: the draft was closed another way (`status`), so
    /// its decision can never be recorded. Trying again does not help.
    Conflict { status: String },
}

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

    /// Record the draft decision `entry` carries (`draft_id`, `draft_sha256`,
    /// `reviewer`, `reason`, `operation`), after [`Self::apply`] and before
    /// the journal entry is closed. Called only for an entry with a draft.
    /// Idempotent: recovery may call it for a decision already recorded.
    /// Answers [`Decided::Conflict`] only for a verified conflict, and `Err`
    /// for any failure that may pass (recovery then keeps the journal entry
    /// and tries again). The default records nothing.
    async fn decide(&self, entry: &JournalEntry) -> Result<Decided, WorkingCopyError> {
        let _ = entry;
        Ok(Decided::Recorded)
    }

    /// Announce the decision `entry` carries (a review event, an inbox
    /// assignment), after [`Self::decide`] answered
    /// [`Decided::Recorded`]: also when the decision had been recorded
    /// before (a crash between recording and announcing), so it must be
    /// idempotent and announce only a decision the draft actually holds. An
    /// `Err` does not fail the write (the page and the decision stand): the
    /// journal entry stays as [`Stage::Decided`] and recovery announces
    /// again. The default announces nothing.
    async fn announce(&self, entry: &JournalEntry) -> Result<(), WorkingCopyError> {
        let _ = entry;
        Ok(())
    }

    /// The people of draft `draft_id` who count as its authors for
    /// separation of duties (its author, whoever an agent author acted for,
    /// the requester of its run, whoever filed it). A refused draft whose
    /// write lands late becomes a store proposal: these people may not
    /// accept it. The default knows nobody.
    async fn draft_people(&self, draft_id: &str) -> Result<Vec<String>, WorkingCopyError> {
        let _ = draft_id;
        Ok(Vec::new())
    }

    /// The accepted page: what the working copy holds for `page_id`, `None`
    /// when it holds nothing. The codec decodes an observed version against
    /// it ([`Codec::decode`]); it is used only while its hash is the ledger's
    /// accepted hash. The default holds nothing.
    async fn accepted(&self, page_id: &str) -> Result<Option<String>, WorkingCopyError> {
        let _ = page_id;
        Ok(None)
    }

    /// Whether the draft `draft_id` is still open, so that a write may still
    /// decide it. [`Mirror::write_sequence`] asks under the caller's gate
    /// before every reservation of a write that carries a draft, also after
    /// it settled an earlier write of the page with the gate released.
    async fn draft_open(&self, draft_id: &str) -> Result<bool, WorkingCopyError>;

    /// File the observed version of a mirrored page as a **store proposal**:
    /// a draft of origin `store` with `proposal.content`, its editors and
    /// whether they are complete. Called under the caller's gate, whenever a
    /// ledger row is `edited` and no write holds the page. Replaces the open
    /// store proposal `proposal.open` (closed as superseded, its editors
    /// carried forward), and is idempotent: a proposal that already holds
    /// these bytes is answered again. Answers [`Filed::Problem`] when the
    /// bytes cannot be a page (the page stays locked as a problem). The
    /// default files nothing.
    async fn file_proposal(&self, proposal: &StoreProposal<'_>) -> Result<Filed, WorkingCopyError> {
        let _ = proposal;
        Ok(Filed::NotFiled)
    }
}

/// An observed version of a mirrored page, to be filed as a store proposal
/// ([`WorkingCopy::file_proposal`]).
#[derive(Debug, Clone)]
pub struct StoreProposal<'a> {
    pub page_id: &'a str,
    /// The observed version, decoded ([`Codec::decode`]).
    pub content: &'a str,
    /// What decoding it did that the reviewer should know ([`Decoded::notices`]).
    pub notices: &'a [String],
    /// SHA-256 of the accepted page (what the working copy holds): the
    /// draft's base.
    pub base_sha256: &'a str,
    /// The remote store's editors of every version from the accepted one to
    /// the observed one.
    pub editors: &'a [String],
    /// Every one of those versions was read with an author.
    pub editors_complete: bool,
    /// People who count as authors for separation of duties without having
    /// edited the file (the people of a refused draft whose write landed
    /// late).
    pub authors: &'a [String],
    /// The page's open store proposal, if any: replaced.
    pub open: Option<&'a str>,
}

/// What [`WorkingCopy::file_proposal`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Filed {
    /// The open store proposal of the page is this draft.
    Draft(String),
    /// The bytes cannot be a page (unparsable, or a blocking validation
    /// issue): the page is recorded as a problem.
    Problem(String),
    /// Nothing filed (a working copy without proposals).
    NotFiled,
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
    /// `Update` for a plain write, `Accept` / `AcceptWithChanges` for a
    /// promoted draft. Whether the remote store creates or replaces the file
    /// follows from the ledger; a plain write of a page without a ledger row
    /// is journalled as `Create`.
    pub operation: Option<Operation>,
    pub principal: Option<&'a str>,
    /// The draft this write decides, with the hash of the draft's content the
    /// reviewer accepted.
    pub draft_id: Option<&'a str>,
    pub draft_sha256: Option<&'a str>,
    pub reviewer: Option<&'a str>,
    pub reason: Option<&'a str>,
    pub editors: Vec<String>,
    /// [`JournalKind::Write`] for every write of a page in step. A decision on
    /// the page's open store proposal (`draft_id`) is
    /// [`JournalKind::Proposal`] (accept with changes, reject: conditional on
    /// the observed version the reviewer saw) or [`JournalKind::Adopt`]
    /// (accept unchanged: no remote write).
    pub kind: JournalKind,
}

/// A reserved write: the journal entry and the remote file it targets.
#[derive(Debug, Clone)]
pub(crate) struct Ticket {
    entry: JournalEntry,
    key: Key,
}

/// What the remote file holds instead of our write.
#[derive(Debug)]
pub(crate) struct Overtaken {
    head: Option<RemoteMeta>,
    head_body: Option<Bytes>,
    later: Vec<RemoteMeta>,
}

/// How the remote step ended.
#[derive(Debug)]
pub(crate) enum RemoteOutcome {
    /// Our bytes are in the remote store as `ours`; `later` are versions
    /// someone saved on top since (empty on the normal path).
    Written {
        ours: RemoteMeta,
        later: Vec<RemoteMeta>,
        head_body: Option<Bytes>,
    },
    /// Nothing was written (precondition failed, or the store refused and the
    /// write provably did not land). The entry is abandoned; `overtaken` is
    /// what the remote file holds instead, when it could be read.
    Refused {
        error: StoreError,
        overtaken: Option<Overtaken>,
        /// The first attempt was refused: nothing of ours can land later,
        /// so the entry is not watched for a late landing.
        certain: bool,
    },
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
    Overtaken(Overtaken),
}

/// The entry that holds a page's reservation.
#[derive(Debug, Clone)]
struct Owner {
    entry_id: i64,
    /// What a competing writer is told (`update`, `accept`, `recovery`, ...).
    operation: String,
    /// The call that reserved the page still runs and settles the entry
    /// itself; recovery leaves it alone.
    live: bool,
    /// The draft the entry decides, if any: it cannot be discarded while the
    /// entry holds the page.
    draft_id: Option<String>,
}

impl Owner {
    /// The page held for `entry` until recovery settles it.
    fn recovery(entry: &JournalEntry) -> Self {
        Self {
            entry_id: entry.entry_id,
            operation: RECOVERY.to_owned(),
            live: false,
            draft_id: entry.draft_id.clone(),
        }
    }
}

/// The same journal row: ids are never reused, and the stage tells whether
/// someone settled or moved the entry since it was listed.
fn same_entry(a: &JournalEntry, b: &JournalEntry) -> bool {
    a.entry_id == b.entry_id
        && a.page_id == b.page_id
        && a.created_ms == b.created_ms
        && a.encoded_sha256 == b.encoded_sha256
        && a.stage == b.stage
}

/// A recovery's claim on one entry; dropping it (the recovery finished, or
/// its future was dropped) unclaims the entry. A reservation the claim took
/// for an unfinished entry stays: the entry is still unfinished.
struct Claim<'m> {
    mirror: &'m Mirror,
    entry_id: i64,
}

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        self.mirror.owners().claimed.remove(&self.entry_id);
    }
}

/// A live write's ownership of its entry. Dropped before it was settled (the
/// write's future was dropped), it hands the entry to recovery.
struct Live<'m> {
    mirror: &'m Mirror,
    entry: JournalEntry,
    settled: bool,
}

impl Drop for Live<'_> {
    fn drop(&mut self) {
        if !self.settled {
            tracing::warn!(page_id = %self.entry.page_id, "mirror: a write was dropped before it settled; its entry is handed to recovery");
            self.mirror.orphan(&self.entry);
        }
    }
}

#[derive(Debug, Default)]
struct Owners {
    /// By page id.
    pages: HashMap<String, Owner>,
    /// Entries a recovery is working on.
    claimed: HashSet<i64>,
}

/// See the crate documentation.
pub struct Mirror {
    tenant: String,
    scope: MirrorScope,
    remote: Arc<dyn RemoteStore>,
    db: MirrorDb,
    observations: Observations,
    owners: Mutex<Owners>,
    options: MirrorOptions,
    hook: Option<StepHook>,
    /// Test fault: the next close of a journal entry in the finalise step
    /// fails after the ledger was written.
    fail_journal_close: std::sync::atomic::AtomicBool,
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
    ) -> Result<Self, MirrorError> {
        let dir = tenant_dir.join(MIRROR_DIR);
        let db = MirrorDb::open(&dir.join("mirror.duckdb"))?;
        Ok(Self {
            tenant: tenant.to_owned(),
            scope,
            remote,
            db,
            observations: Observations::new(dir.join("observations")),
            owners: Mutex::new(Owners::default()),
            options,
            hook: None,
            fail_journal_close: std::sync::atomic::AtomicBool::new(false),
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

    /// The namespace of the remote store's accounts
    /// ([`MirrorOptions::identity_namespace`]), lowercased.
    #[must_use]
    pub fn identity_namespace(&self) -> Option<String> {
        self.options
            .identity_namespace
            .as_deref()
            .map(|n| n.trim().to_ascii_lowercase())
            .filter(|n| namespace_ok(n))
    }

    /// How identities are canonicalised.
    #[must_use]
    pub fn identity_rules(&self) -> &IdentityRules {
        &self.options.identity_rules
    }

    /// The editor of version `v` in canonical form, or `None` when the
    /// version names nobody: no editor, the gateway's own account
    /// ([`MirrorOptions::service_editor`]), or a name that is not an
    /// identity.
    fn editor_of(&self, v: &RemoteMeta) -> Option<String> {
        let raw = v.editor.as_deref()?.trim();
        let rules = &self.options.identity_rules;
        if let Some(service) = self.options.service_editor.as_deref() {
            let service = service.trim();
            if raw == service
                || Identity::parse(service, rules)
                    .ok()
                    .zip(Identity::parse(raw, rules).ok())
                    .is_some_and(|(a, b)| a == b)
            {
                return None;
            }
        }
        match Identity::parse(raw, rules) {
            Ok(id) => Some(id.into_string()),
            Err(e) => {
                tracing::warn!(editor = raw, error = %e, "mirror: a version's editor is not an identity; counted as a version with no author");
                None
            }
        }
    }

    /// The editors of `versions` and whether every one named somebody.
    fn editors_of(&self, versions: &[RemoteMeta]) -> (Vec<String>, bool) {
        let mut editors = Vec::new();
        let mut complete = true;
        for v in versions {
            match self.editor_of(v) {
                Some(e) => {
                    if !editors.contains(&e) {
                        editors.push(e);
                    }
                }
                None => complete = false,
            }
        }
        (editors, complete)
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
    pub fn ledger_entry(&self, page_id: &str) -> Result<Option<LedgerEntry>, MirrorError> {
        self.db.ledger_get(page_id)
    }

    /// Every ledger row.
    ///
    /// # Errors
    ///
    /// The ledger cannot be read.
    pub fn ledger(&self) -> Result<Vec<LedgerEntry>, MirrorError> {
        self.db.ledger_all()
    }

    /// Every journal entry, oldest first.
    ///
    /// # Errors
    ///
    /// The journal cannot be read.
    pub fn journal(&self) -> Result<Vec<JournalEntry>, MirrorError> {
        self.db.journal_all()
    }

    /// How many journal entries [`Self::recover`] has to look at: the
    /// unfinished ones (a live write's included) and the abandoned ones that
    /// may still land late. A count query; no bytes are read.
    ///
    /// # Errors
    ///
    /// The journal cannot be read.
    pub fn pending_count(&self) -> Result<usize, MirrorError> {
        self.db.journal_recoverable_count(self.keep_cutoff())
    }

    /// How many `edited` ledger rows have no store proposal recorded (a
    /// filing that failed, or a process that died after the row became
    /// `edited`): recovery files them.
    ///
    /// # Errors
    ///
    /// The ledger cannot be read.
    pub fn unfiled_count(&self) -> Result<usize, MirrorError> {
        Ok(self
            .db
            .ledger_all()?
            .iter()
            .filter(|r| r.state == FileState::Edited && r.open_proposal.is_none())
            .count())
    }

    /// Test fault: make the next finalise step fail after it wrote the
    /// ledger, before it closes the journal entry, as a database error
    /// there would.
    #[doc(hidden)]
    pub fn fail_next_journal_close(&self) {
        self.fail_journal_close
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    fn keep_cutoff(&self) -> i64 {
        let keep_ms = i64::try_from(self.options.abandoned_keep.as_millis()).unwrap_or(i64::MAX);
        now_ms().saturating_sub(keep_ms)
    }

    async fn step(&self, step: MirrorStep) {
        if let Some(hook) = &self.hook {
            hook(step).await;
        }
    }

    fn remote_key(&self, remote_path: &str) -> Result<Key, MirrorError> {
        Key::new(self.tenant.clone(), remote_path.to_owned())
            .map_err(|e| MirrorError::NotMirrored(format!("{remote_path}: {e}")))
    }

    fn owners(&self) -> std::sync::MutexGuard<'_, Owners> {
        self.owners
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Drop the page's reservation if `entry` holds it.
    fn release(&self, entry: &JournalEntry) {
        self.release_held(entry.entry_id, &entry.page_id);
    }

    /// Drop `page_id`'s reservation if entry `entry_id` holds it.
    fn release_held(&self, entry_id: i64, page_id: &str) {
        let mut owners = self.owners();
        if owners
            .pages
            .get(page_id)
            .is_some_and(|o| o.entry_id == entry_id)
        {
            owners.pages.remove(page_id);
        }
    }

    /// Keep the page reserved for `entry` until recovery can tell its
    /// outcome. Never takes a page another entry holds.
    fn hold_for_recovery(&self, entry: &JournalEntry) {
        let mut owners = self.owners();
        let owner = owners
            .pages
            .entry(entry.page_id.clone())
            .or_insert_with(|| Owner::recovery(entry));
        if owner.entry_id == entry.entry_id {
            owner.operation = RECOVERY.to_owned();
            owner.live = false;
        }
    }

    /// A live write of `entry` was dropped: if it still holds its page, the
    /// page is held for recovery instead. Takes no page it does not hold.
    fn orphan(&self, entry: &JournalEntry) {
        let mut owners = self.owners();
        if let Some(owner) = owners.pages.get_mut(&entry.page_id)
            && owner.entry_id == entry.entry_id
        {
            owner.operation = RECOVERY.to_owned();
            owner.live = false;
        }
    }

    /// Claim `entry` (as listed) for one recovery. Refused while a live call
    /// owns it, while another entry holds its page, while another recovery
    /// works on it, and when its journal row is gone or no longer the row
    /// that was listed (settled meanwhile). An unfinished entry keeps its
    /// page reserved for recovery.
    fn claim(&self, entry: &JournalEntry) -> Result<Option<Claim<'_>>, MirrorError> {
        let mut owners = self.owners();
        if owners.claimed.contains(&entry.entry_id) {
            return Ok(None);
        }
        if let Some(owner) = owners.pages.get(&entry.page_id)
            && (owner.entry_id != entry.entry_id || owner.live)
        {
            return Ok(None);
        }
        // Under the owners lock: a live write settles its row before it drops
        // its reservation, so a row that is still the listed one here is not
        // being settled by anyone else.
        if !self
            .db
            .journal_get(entry.entry_id)?
            .is_some_and(|now| same_entry(&now, entry))
        {
            return Ok(None);
        }
        owners.claimed.insert(entry.entry_id);
        // An abandoned entry holds no page until a late landing takes it; a
        // decided one holds none at all (only its announcement is left).
        if !matches!(entry.stage, Stage::Abandoned | Stage::Decided) {
            owners
                .pages
                .entry(entry.page_id.clone())
                .or_insert_with(|| Owner::recovery(entry));
        }
        Ok(Some(Claim {
            mirror: self,
            entry_id: entry.entry_id,
        }))
    }

    /// Take the page for an abandoned entry's late landing: refused while
    /// another entry holds it. The caller moves the entry out of
    /// `Abandoned` next (or releases the page), so that a held page never
    /// belongs to an entry that can expire. Kept until the landing is
    /// finalised, also when finalising fails part-way.
    fn take_for_late_landing(&self, entry: &JournalEntry) -> bool {
        let mut owners = self.owners();
        match owners.pages.get(&entry.page_id) {
            Some(owner) => owner.entry_id == entry.entry_id,
            None => {
                owners
                    .pages
                    .insert(entry.page_id.clone(), Owner::recovery(entry));
                true
            }
        }
    }

    /// The draft `draft_id` is decided by a write that holds its page (in
    /// flight, or waiting for recovery): answered as `Reserved`, naming that
    /// write's operation. `None` when no write carries it.
    #[must_use]
    pub fn draft_in_flight(&self, draft_id: &str) -> Option<StoreError> {
        let owners = self.owners();
        let (page_id, owner) = owners
            .pages
            .iter()
            .find(|(_, o)| o.draft_id.as_deref() == Some(draft_id))?;
        let key = self
            .scope
            .remote_path(page_id)
            .and_then(|p| self.remote_key(&p).ok())?;
        Some(StoreError::Reserved {
            key,
            operation: owner.operation.clone(),
        })
    }

    /// The remote store's key of a mirrored page, for the errors a caller
    /// answers about it.
    #[must_use]
    pub fn remote_key_of(&self, page_id: &str) -> Option<Key> {
        self.scope
            .remote_path(page_id)
            .and_then(|p| self.remote_key(&p).ok())
    }

    /// Above the size limit, or of unknown size (fail closed: a version
    /// whose size the store does not report is not read).
    fn too_large(&self, meta: &RemoteMeta) -> bool {
        meta.size
            .is_none_or(|size| size > self.options.max_remote_bytes)
    }

    /// Save the head of the remote file as an observation, before the gate
    /// is taken: idempotent, and harmless when the entry is then not
    /// finalised. A head above the size limit has no body and is not saved.
    fn observe(
        &self,
        page_id: &str,
        head: Option<&RemoteMeta>,
        body: Option<&Bytes>,
    ) -> Result<(), MirrorError> {
        if let (Some(head), Some(body)) = (head, body) {
            self.observations
                .save(page_id, &head.file.id, &head.version, body)?;
        }
        Ok(())
    }

    /// Whether recovery may finalise `entry` as landed at `ours`: the ledger
    /// still stands where the write expected it (a create: no row; a
    /// replace: the same file at the expected write base), or already at
    /// `ours` (a finalise that failed part-way). Anything else means a newer
    /// state was accepted since, which finalising would move backwards.
    fn ledger_admits(&self, entry: &JournalEntry, ours: &RemoteMeta) -> Result<bool, MirrorError> {
        let row = self.db.ledger_get(&entry.page_id)?;
        Ok(match (&entry.remote_id, &entry.expected_version, row) {
            (_, _, Some(row))
                if row.remote_id == ours.file.id && row.write_base == ours.version =>
            {
                true
            }
            // A decision on a store proposal: the page is still locked by that
            // proposal at the version the reviewer saw.
            (Some(id), Some(expected), Some(row))
                if matches!(entry.kind, JournalKind::Proposal | JournalKind::Adopt) =>
            {
                &row.remote_id == id
                    && &row.observed_version == expected
                    && row.state == FileState::Edited
                    && row.open_proposal.is_some()
                    && row.open_proposal == entry.draft_id
            }
            (None, None, None) => true,
            (Some(id), Some(expected), Some(row)) => {
                &row.remote_id == id && &row.write_base == expected
            }
            _ => false,
        })
    }

    /// Step 1. The caller holds its write gate and has checked `req.content`.
    ///
    /// # Errors
    ///
    /// * [`StoreError::Reserved`]: another write of the page is in flight.
    /// * [`StoreError::Changed`]: the ledger does not hold the page the
    ///   caller's write was checked against, or the remote file was edited
    ///   and that edit is undecided.
    /// * [`MirrorError::NotMirrored`], [`MirrorError::Ledger`].
    pub(crate) fn reserve(&self, req: &WriteRequest<'_>) -> Result<Ticket, MirrorError> {
        let remote_path = self
            .scope
            .remote_path(req.page_id)
            .ok_or_else(|| MirrorError::NotMirrored(req.page_id.to_owned()))?;
        let key = self.remote_key(&remote_path)?;
        let mut owners = self.owners();
        if let Some(owner) = owners.pages.get(req.page_id) {
            return Err(StoreError::Reserved {
                key,
                operation: owner.operation.clone(),
            }
            .into());
        }
        let row = self.db.ledger_get(req.page_id)?;
        let plain = req.operation.unwrap_or(Operation::Update);
        let (operation, remote_id, expected_version) = match (&row, req.kind) {
            // A decision on the open store proposal: the page is locked by
            // exactly that proposal, the working copy still holds the accepted
            // page, and the proposal still holds the observed bytes. The
            // remote write (if any) expects the observed version: the one the
            // reviewer saw.
            (Some(row), JournalKind::Proposal | JournalKind::Adopt) => {
                // The store proposal holds the observed version decoded.
                let proposed = row.proposal_sha256();
                let adopt_matches = req.kind != JournalKind::Adopt
                    || sha256_hex(req.content.as_bytes()) == proposed;
                if row.state != FileState::Edited
                    || req.draft_id.is_none()
                    || row.open_proposal.as_deref() != req.draft_id
                    || req.base_sha256 != Some(row.accepted_sha256.as_str())
                    || req.draft_sha256 != Some(proposed)
                    || !adopt_matches
                {
                    return Err(changed(&key).into());
                }
                (
                    plain,
                    Some(row.remote_id.clone()),
                    Some(row.observed_version.clone()),
                )
            }
            (None, JournalKind::Proposal | JournalKind::Adopt) => {
                return Err(changed(&key).into());
            }
            (Some(row), JournalKind::Write) => {
                if row.state != FileState::InStep
                    || req.base_sha256 != Some(row.accepted_sha256.as_str())
                {
                    return Err(changed(&key).into());
                }
                (
                    plain,
                    Some(row.remote_id.clone()),
                    Some(row.write_base.clone()),
                )
            }
            // No ledger row: the remote store has never held this page.
            (None, JournalKind::Write) => (
                if plain == Operation::Update {
                    Operation::Create
                } else {
                    plain
                },
                None,
                None,
            ),
        };
        let encoded = self.options.codec.encode(req.content)?;
        // Accepting a store proposal unchanged adopts the observed version
        // and writes nothing, unless its remote form differs from the
        // observed bytes (the codec undid an editor's reformatting): then
        // the canonical form is written back, conditional on the observed
        // version, like an acceptance with changes.
        let kind = match (&row, req.kind) {
            (Some(row), JournalKind::Adopt) if sha256_hex(&encoded) != row.observed_sha256 => {
                JournalKind::Proposal
            }
            (_, kind) => kind,
        };
        let now = now_ms();
        // Adopting writes nothing: the remote store holds the observed
        // version already, so the entry is born with it as its result.
        let (stage, result_id, result_version) = match kind {
            JournalKind::Adopt => (
                Stage::RemoteDone,
                remote_id.clone(),
                expected_version.clone(),
            ),
            _ => (Stage::Reserved, None, None),
        };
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
            stage,
            result_id,
            result_version,
            created_ms: now,
            updated_ms: now,
            kind,
        };
        entry.entry_id = self.db.journal_insert(&entry)?;
        owners.pages.insert(
            req.page_id.to_owned(),
            Owner {
                entry_id: entry.entry_id,
                operation: operation.as_str().to_owned(),
                live: true,
                draft_id: entry.draft_id.clone(),
            },
        );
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

    /// [`Self::resolve`] within [`MirrorOptions::remote_timeout`]: a store
    /// that does not answer leaves the outcome unknown.
    async fn resolve_bounded(
        &self,
        entry: &JournalEntry,
        key: &Key,
    ) -> Result<Resolution, StoreError> {
        match tokio::time::timeout(self.options.remote_timeout, self.resolve(entry, key)).await {
            Ok(r) => r,
            Err(_) => Err(StoreError::Unavailable(format!(
                "remote store did not answer a version read within {:?}",
                self.options.remote_timeout
            ))),
        }
    }

    /// Read the remote file's versions to tell whether `entry` landed.
    async fn resolve(&self, entry: &JournalEntry, key: &Key) -> Result<Resolution, StoreError> {
        let gone = || {
            Resolution::Overtaken(Overtaken {
                head: None,
                head_body: None,
                later: Vec::new(),
            })
        };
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
            Err(StoreError::NotFound(_)) => return Ok(gone()),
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
        // A head above the size limit is not read: its page becomes a
        // problem, and nothing is saved as an observation.
        let head_body = match &head {
            Some(h) if !self.too_large(h) => {
                Some(self.remote.read_version(&file, &h.version).await?)
            }
            _ => None,
        };
        match ours_at {
            Some(i)
                if versions
                    .get(i)
                    .is_some_and(|v| v.sha256 == entry.encoded_sha256) =>
            {
                Ok(Resolution::Ours {
                    ours: versions[i].clone(),
                    later: versions[i + 1..].to_vec(),
                    head_body,
                })
            }
            other => Ok(Resolution::Overtaken(Overtaken {
                head,
                head_body,
                later: other.map_or_else(Vec::new, |i| versions[i.min(versions.len())..].to_vec()),
            })),
        }
    }

    /// Step 2, with no lock held.
    ///
    /// A first attempt refused as changed or gone wrote nothing. Once an
    /// attempt was unclear (unavailable, timed out), a later *changed* or
    /// *gone* may be that attempt landing late, so it is resolved by reading
    /// the versions like any other unclear answer.
    pub(crate) async fn remote_write(&self, ticket: &Ticket) -> RemoteOutcome {
        let deadline = tokio::time::Instant::now() + self.options.retry_budget;
        let mut backoff = self.options.retry_backoff;
        let mut unclear_before = false;
        loop {
            let err = match self.write_once(&ticket.entry, &ticket.key).await {
                Ok(meta) => {
                    return RemoteOutcome::Written {
                        ours: meta,
                        later: Vec::new(),
                        head_body: None,
                    };
                }
                Err(e) => e,
            };
            // 404, 409 and 412 all mean changed or gone: nothing written.
            let refused =
                matches!(err, StoreError::Changed(_) | StoreError::NotFound(_)) && !unclear_before;
            unclear_before = true;
            let resolution = self.resolve_bounded(&ticket.entry, &ticket.key).await;
            if refused {
                // Nothing of ours is there; read what is, so the direct edit
                // is recorded. Our bytes "directly after" the base without
                // our write are someone else's identical save.
                let overtaken = match resolution {
                    Ok(Resolution::Overtaken(o)) => Some(o),
                    Ok(Resolution::Ours {
                        ours,
                        mut later,
                        head_body,
                    }) => {
                        let head = later.last().cloned().unwrap_or_else(|| ours.clone());
                        later.insert(0, ours);
                        Some(Overtaken {
                            head: Some(head),
                            head_body,
                            later,
                        })
                    }
                    Ok(Resolution::NotWritten) | Err(_) => None,
                };
                return RemoteOutcome::Refused {
                    error: changed(&ticket.key),
                    overtaken,
                    certain: true,
                };
            }
            // Anything else may have landed: look before deciding.
            match resolution {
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
                Ok(Resolution::Overtaken(o)) => {
                    return RemoteOutcome::Refused {
                        error: changed(&ticket.key),
                        overtaken: Some(o),
                        certain: false,
                    };
                }
                Ok(Resolution::NotWritten) => {
                    if tokio::time::Instant::now() + backoff >= deadline {
                        return RemoteOutcome::Refused {
                            error: match err {
                                StoreError::Unavailable(_) => err,
                                other => StoreError::Unavailable(other.to_string()),
                            },
                            overtaken: None,
                            certain: false,
                        };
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

    /// Step 3, under the gate: the working copy, the draft decision, the
    /// ledger, the journal. The head of `later`, if any, was saved as an
    /// observation before the gate was taken ([`Self::observe`]).
    ///
    /// A draft decision that conflicts ([`Decided::Conflict`]: the draft was
    /// closed another way meanwhile) fails the online write (`online`), which
    /// then answers an error and hands the entry to recovery. Recovery
    /// records the conflict in the log and finalises: the bytes are in the
    /// remote store already, and holding the page would not undo them. A
    /// decision that fails operationally (`Err`) fails both: the journal
    /// entry stays with its reviewer and reason, and recovery tries again.
    async fn finalise_entry(
        &self,
        entry: &JournalEntry,
        ours: &RemoteMeta,
        later: &[RemoteMeta],
        wc: &dyn WorkingCopy,
        online: bool,
    ) -> Result<(), MirrorError> {
        self.db.journal_set_stage(
            entry.entry_id,
            Stage::RemoteDone,
            Some((&ours.file.id, &ours.version)),
        )?;
        let content = String::from_utf8_lossy(&entry.canonical).into_owned();
        escurel_storage::sequenced::sequenced(
            &entry.page_id,
            wc.apply(&entry.page_id, &content, entry.principal.as_deref()),
        )
        .await
        .map_err(|e| MirrorError::WorkingCopy(e.to_string()))?;
        self.step(MirrorStep::WorkingCopyApplied).await;
        // Whether announcing the decision failed: the write and the decision
        // stand (the caller is answered as such), and the journal entry stays
        // as `decided` so recovery announces again.
        let mut announce_pending = false;
        if entry.draft_id.is_some() {
            match wc.decide(entry).await {
                Ok(Decided::Recorded) => {
                    self.step(MirrorStep::DraftDecided).await;
                    if let Err(e) = wc.announce(entry).await {
                        tracing::warn!(page_id = %entry.page_id, draft_id = ?entry.draft_id, error = %e, "mirror: the draft decision is recorded but not announced yet; recovery announces it");
                        announce_pending = true;
                    }
                }
                Ok(Decided::Conflict { status }) => {
                    let e = MirrorError::WorkingCopy(format!(
                        "the promoted draft is {status}, not open; its promotion landed and needs a decision"
                    ));
                    if online {
                        return Err(e);
                    }
                    tracing::error!(page_id = %entry.page_id, draft_id = ?entry.draft_id, error = %e, "mirror recovery: finalised a landed write whose draft decision conflicts");
                }
                Err(e) => {
                    return Err(MirrorError::WorkingCopy(format!(
                        "the draft decision could not be recorded yet, recovery tries again: {e}"
                    )));
                }
            }
        }
        let head = later.last().unwrap_or(ours);
        let (editors, editors_complete) = self.editors_of(later);
        self.db.ledger_upsert(&LedgerEntry {
            page_id: entry.page_id.clone(),
            remote_id: ours.file.id.clone(),
            remote_path: ours.file.key.path().to_owned(),
            accepted_sha256: sha256_hex(&entry.canonical),
            accepted_version: ours.version.clone(),
            write_base: ours.version.clone(),
            observed_version: head.version.clone(),
            observed_sha256: head.sha256.clone(),
            // Our own bytes: the accepted page itself.
            observed_decoded_sha256: later.is_empty().then(|| sha256_hex(&entry.canonical)),
            editors,
            editors_complete,
            authors: Vec::new(),
            state: if later.is_empty() {
                FileState::InStep
            } else if self.too_large(head) {
                FileState::Problem
            } else {
                FileState::Edited
            },
            open_proposal: None,
            updated_ms: now_ms(),
        })?;
        if self
            .fail_journal_close
            .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            return Err(MirrorError::Ledger(
                "injected: the journal entry could not be closed".to_owned(),
            ));
        }
        if announce_pending {
            self.db.journal_set_stage(
                entry.entry_id,
                Stage::Decided,
                Some((&ours.file.id, &ours.version)),
            )?;
        } else {
            self.db.journal_delete(entry.entry_id)?;
        }
        self.release(entry);
        Ok(())
    }

    /// Recovery of a `decided` entry: everything stands except the
    /// decision's announcement, which is made again (idempotent); then the
    /// entry is deleted. Holds no page.
    async fn recover_announce(
        &self,
        entry: &JournalEntry,
        wc: &dyn WorkingCopy,
        summary: &mut RecoverySummary,
    ) -> Result<(), MirrorError> {
        match wc.announce(entry).await {
            Ok(()) => {
                self.db.journal_delete(entry.entry_id)?;
                summary.finalised.push(entry.page_id.clone());
            }
            Err(e) => {
                tracing::warn!(page_id = %entry.page_id, error = %e, "mirror recovery: the draft decision is still not announced; tried again later");
                summary.pending.push(entry.page_id.clone());
            }
        }
        Ok(())
    }

    /// Give up on `entry`: nothing of it is in the remote store now.
    /// `overtaken_by` is the version that took its place (empty strings when
    /// the file is gone); `None` keeps the entry watched for a late landing.
    fn abandon_entry(
        &self,
        entry: &JournalEntry,
        overtaken_by: Option<(&str, &str)>,
    ) -> Result<(), MirrorError> {
        self.db
            .journal_set_stage(entry.entry_id, Stage::Abandoned, overtaken_by)?;
        self.release(entry);
        Ok(())
    }

    /// The remote file holds someone else's version: record it as observed (a
    /// direct edit, which locks the page until it is decided; a version above
    /// the size limit, or a file someone else created where our create
    /// expected none, is a problem). Only while the ledger still stands at the
    /// version `entry` expected. The head's bytes were saved as an
    /// observation before the gate was taken ([`Self::observe`]).
    ///
    /// `refused` carries the people of a refused draft whose write landed
    /// late (the versions are then that write and any on top): they join the
    /// row's authors, and the editors are never complete.
    fn note_overtaken(
        &self,
        entry: &JournalEntry,
        o: &Overtaken,
        refused: Option<&[String]>,
    ) -> Result<(), MirrorError> {
        let Some(head) = &o.head else {
            return Ok(());
        };
        let too_large = self.too_large(head);
        if o.head_body.is_none() && !too_large {
            return Ok(());
        }
        let (editors, complete) = self.editors_of(&o.later);
        let editors_complete = !o.later.is_empty() && complete && refused.is_none();
        let authors: Vec<String> = refused.map(<[String]>::to_vec).unwrap_or_default();
        // Bytes that are not text cannot be a page: a problem, like a version
        // above the size limit.
        let unreadable = o
            .head_body
            .as_ref()
            .is_some_and(|b| std::str::from_utf8(b).is_err());
        // Where the write expected the file: the write base for a write of a
        // page in step, the observed version for a decision on a proposal.
        let at_base = |row: &LedgerEntry| match entry.kind {
            JournalKind::Write => {
                entry.expected_version.as_deref() == Some(row.write_base.as_str())
            }
            JournalKind::Proposal | JournalKind::Adopt => {
                entry.expected_version.as_deref() == Some(row.observed_version.as_str())
            }
        };
        match self.db.ledger_get(&entry.page_id)? {
            Some(mut row)
                if row.remote_id == head.file.id
                    && at_base(&row)
                    && row.observed_version != head.version =>
            {
                // Edits since the accepted version accumulate: nobody who
                // edited is forgotten while the edit is undecided.
                if row.state == FileState::Edited {
                    for e in editors {
                        if !row.editors.contains(&e) {
                            row.editors.push(e);
                        }
                    }
                    for a in authors {
                        if !row.authors.contains(&a) {
                            row.authors.push(a);
                        }
                    }
                    row.editors_complete = row.editors_complete && editors_complete;
                } else {
                    row.editors = editors;
                    row.authors = authors;
                    row.editors_complete = editors_complete;
                }
                row.observed_version = head.version.clone();
                row.observed_sha256 = head.sha256.clone();
                row.observed_decoded_sha256 = None;
                row.state = if too_large || unreadable {
                    FileState::Problem
                } else {
                    FileState::Edited
                };
                row.updated_ms = now_ms();
                self.db.ledger_upsert(&row)?;
            }
            // Our create found a file someone else made at the path. Until
            // the problem list exists, the ledger row says so; the page stays
            // locked (`store_changed`) either way.
            None if entry.expected_version.is_none() => {
                tracing::warn!(page_id = %entry.page_id, remote_path = %head.file.key.path(), "mirror: a create found a file someone else made at the path; the page is recorded as a problem");
                self.db.ledger_upsert(&LedgerEntry {
                    page_id: entry.page_id.clone(),
                    remote_id: head.file.id.clone(),
                    remote_path: head.file.key.path().to_owned(),
                    accepted_sha256: String::new(),
                    accepted_version: String::new(),
                    write_base: String::new(),
                    observed_version: head.version.clone(),
                    observed_sha256: head.sha256.clone(),
                    observed_decoded_sha256: None,
                    editors,
                    editors_complete,
                    authors,
                    state: FileState::Problem,
                    open_proposal: None,
                    updated_ms: now_ms(),
                })?;
            }
            _ => {}
        }
        Ok(())
    }

    /// [`Self::abandon_entry`] for a write the remote file moved past.
    fn abandon_overtaken(&self, entry: &JournalEntry, o: &Overtaken) -> Result<(), MirrorError> {
        let by = o
            .head
            .as_ref()
            .map_or(("", ""), |h| (h.file.id.as_str(), h.version.as_str()));
        self.abandon_entry(entry, Some(by))
    }

    /// Turn the page's `edited` ledger row into a store proposal: the saved
    /// observation of its observed version, filed through
    /// [`WorkingCopy::file_proposal`] with the row's editors, replacing an
    /// open store proposal of an older version. Under the caller's gate.
    /// Nothing happens while a write holds the page (it files afterwards), for
    /// a row that is not `edited`, or when the observation is not saved (the
    /// sync job reads it again). Bytes that are not text, or that the working
    /// copy answers as a problem, make the row a `problem`.
    ///
    /// Returns the open store proposal's draft id, if one is filed.
    async fn file_proposal_locked(
        &self,
        page_id: &str,
        wc: &dyn WorkingCopy,
    ) -> Result<Option<String>, MirrorError> {
        let Some(mut row) = self.db.ledger_get(page_id)? else {
            return Ok(None);
        };
        if row.state != FileState::Edited || self.owners().pages.contains_key(page_id) {
            return Ok(None);
        }
        let Some(body) = self
            .observations
            .load(page_id, &row.remote_id, &row.observed_version)?
        else {
            tracing::warn!(page_id, version = %row.observed_version, "mirror: the observed version is not saved; no store proposal filed yet");
            return Ok(None);
        };
        let accepted = wc
            .accepted(page_id)
            .await
            .map_err(|e| MirrorError::WorkingCopy(e.to_string()))?
            .filter(|a| sha256_hex(a.as_bytes()) == row.accepted_sha256);
        let decoded = match self.options.codec.decode(&body, accepted.as_deref()) {
            Ok(d) => d,
            Err(e) => {
                tracing::warn!(page_id, version = %row.observed_version, codec = self.options.codec.name(), error = %e, "mirror: the observed version cannot be decoded; recorded as a problem");
                row.state = FileState::Problem;
                row.updated_ms = now_ms();
                self.db.ledger_upsert(&row)?;
                return Ok(None);
            }
        };
        let decoded_sha256 = sha256_hex(decoded.content.as_bytes());
        // Only the remote form changed (the store's editor reformatted the
        // file; it decodes to the accepted page): the write base advances,
        // nothing is proposed. Bytes equal to the accepted page's own remote
        // form are a real save (an edit and its revert) and are filed.
        if row.open_proposal.is_none()
            && decoded.notices.is_empty()
            && accepted.as_deref() == Some(decoded.content.as_str())
            && self
                .options
                .codec
                .encode(&decoded.content)
                .is_ok_and(|ours| ours != body)
        {
            tracing::info!(page_id, version = %row.observed_version, "mirror: the remote file was only reformatted; the write base advances");
            row.write_base = row.observed_version.clone();
            row.observed_decoded_sha256 = Some(decoded_sha256);
            row.editors = Vec::new();
            row.editors_complete = true;
            row.authors = Vec::new();
            row.state = FileState::InStep;
            row.updated_ms = now_ms();
            self.db.ledger_upsert(&row)?;
            return Ok(None);
        }
        if row.observed_decoded_sha256.as_deref() != Some(decoded_sha256.as_str()) {
            row.observed_decoded_sha256 = Some(decoded_sha256);
            row.updated_ms = now_ms();
            self.db.ledger_upsert(&row)?;
        }
        let filed = wc
            .file_proposal(&StoreProposal {
                page_id,
                content: &decoded.content,
                notices: &decoded.notices,
                base_sha256: &row.accepted_sha256,
                editors: &row.editors,
                editors_complete: row.editors_complete,
                authors: &row.authors,
                open: row.open_proposal.as_deref(),
            })
            .await
            .map_err(|e| MirrorError::WorkingCopy(e.to_string()))?;
        match filed {
            Filed::Draft(id) => {
                if row.open_proposal.as_deref() != Some(id.as_str()) {
                    row.open_proposal = Some(id.clone());
                    row.updated_ms = now_ms();
                    self.db.ledger_upsert(&row)?;
                }
                Ok(Some(id))
            }
            Filed::Problem(reason) => {
                tracing::warn!(page_id, %reason, "mirror: the observed version cannot be a page; recorded as a problem");
                row.state = FileState::Problem;
                row.updated_ms = now_ms();
                self.db.ledger_upsert(&row)?;
                Ok(None)
            }
            Filed::NotFiled => Ok(row.open_proposal),
        }
    }

    /// [`Self::file_proposal_locked`] where the online paths and recovery
    /// recorded a direct edit: best effort, the row stays `edited` (and the
    /// page locked) either way, and the sync job files it again.
    async fn file_after_edit(&self, page_id: &str, wc: &dyn WorkingCopy) {
        if let Err(e) = self.file_proposal_locked(page_id, wc).await {
            tracing::warn!(page_id, error = %e, "mirror: the direct edit is recorded, its store proposal is not filed yet");
        }
    }

    /// The internal entry point that turns a page's `edited` ledger row (and
    /// its saved observation) into a store proposal, for the sync job. Takes
    /// `gate` (the caller's write gate) for the check and the filing. See
    /// [`Self::file_proposal_locked`].
    ///
    /// # Errors
    ///
    /// The ledger, the observation or the working copy failed.
    pub async fn file_proposal(
        &self,
        gate: &tokio::sync::Mutex<()>,
        page_id: &str,
        wc: &dyn WorkingCopy,
    ) -> Result<Option<String>, MirrorError> {
        let _guard = gate.lock().await;
        self.file_proposal_locked(page_id, wc).await
    }

    /// The remote version an adopting entry takes over: its journalled
    /// result, which is the observed version the remote store holds.
    fn adopted(&self, entry: &JournalEntry) -> Result<RemoteMeta, MirrorError> {
        let key = self.remote_key(&entry.remote_path)?;
        Ok(RemoteMeta {
            file: RemoteRef {
                key,
                id: entry.result_id.clone().unwrap_or_default(),
            },
            version: entry.result_version.clone().unwrap_or_default(),
            sha256: entry.encoded_sha256.clone(),
            size: None,
            editor: None,
        })
    }

    /// [`Self::reserve`], under the caller's gate, for a write whose draft
    /// (if it carries one) is still open: a draft discarded meanwhile refuses
    /// the write as *changed* before anything is reserved.
    async fn reserve_open(
        &self,
        req: &WriteRequest<'_>,
        wc: &dyn WorkingCopy,
    ) -> Result<Ticket, MirrorError> {
        if let Some(draft_id) = req.draft_id {
            let open = wc
                .draft_open(draft_id)
                .await
                .map_err(|e| MirrorError::WorkingCopy(e.to_string()))?;
            if !open {
                let key = self
                    .remote_key_of(req.page_id)
                    .ok_or_else(|| MirrorError::NotMirrored(req.page_id.to_owned()))?;
                return Err(changed(&key).into());
            }
        }
        self.reserve(req)
    }

    /// The whole sequence for one page write. `guard` is the caller's held
    /// write gate (`gate`'s guard): it is released for the remote step and
    /// taken again for the finalise step, and handed back either way.
    ///
    /// A write that carries a draft is refused as *changed* when the draft is
    /// no longer open ([`WorkingCopy::draft_open`]), checked under the gate
    /// before every reservation.
    pub async fn write_sequence<'g>(
        &self,
        gate: &'g tokio::sync::Mutex<()>,
        guard: MutexGuard<'g, ()>,
        req: &WriteRequest<'_>,
        wc: &dyn WorkingCopy,
    ) -> (MutexGuard<'g, ()>, Result<RemoteMeta, MirrorError>) {
        let is_recovery = |r: &Result<Ticket, MirrorError>| matches!(r, Err(MirrorError::Store(StoreError::Reserved { operation, .. })) if operation == RECOVERY);
        let reserved = self.reserve_open(req, wc).await;
        let (guard, reserved) = if is_recovery(&reserved) {
            // An earlier write of this page ended unknown: settle it first
            // (remote reads without the gate), then reserve again. The
            // caller's base check still holds: `reserve` compares the base
            // with the ledger, which recovery may have moved. The draft is
            // checked again too: a discard may have run while the gate was
            // released.
            drop(guard);
            if let Err(e) = self.recover_filtered(wc, gate, Some(req.page_id)).await {
                tracing::warn!(page_id = %req.page_id, error = %e, "mirror: recovery before a write failed");
            }
            let guard = gate.lock().await;
            let reserved = self.reserve_open(req, wc).await;
            (guard, reserved)
        } else {
            (guard, reserved)
        };
        let ticket = match reserved {
            Ok(t) => t,
            Err(MirrorError::Store(StoreError::Reserved { operation, key }))
                if operation == RECOVERY =>
            {
                return (
                    guard,
                    Err(StoreError::Unavailable(format!(
                        "{key:?}: an earlier write's outcome is still unknown; the remote store \
                         cannot be read yet"
                    ))
                    .into()),
                );
            }
            Err(e) => return (guard, Err(e)),
        };
        let mut live = Live {
            mirror: self,
            entry: ticket.entry.clone(),
            settled: false,
        };
        self.step(MirrorStep::Reserved).await;
        if ticket.entry.kind == JournalKind::Adopt {
            // No remote write: the remote store holds the observed version.
            // Finalised under the same gate.
            let entry = &ticket.entry;
            let result = match self.adopted(entry) {
                Ok(ours) => match self.finalise_entry(entry, &ours, &[], wc, true).await {
                    Ok(()) => Ok(ours),
                    Err(e) => {
                        self.hold_for_recovery(entry);
                        Err(e)
                    }
                },
                Err(e) => {
                    self.hold_for_recovery(entry);
                    Err(e)
                }
            };
            live.settled = true;
            return (guard, result);
        }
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
        let entry = &ticket.entry;
        // Observations are files of their own: saved before the gate.
        let observed = match &outcome {
            RemoteOutcome::Written {
                later, head_body, ..
            } if !later.is_empty() => {
                self.observe(&entry.page_id, later.last(), head_body.as_ref())
            }
            RemoteOutcome::Refused {
                overtaken: Some(o), ..
            } => {
                if let Err(e) = self.observe(&entry.page_id, o.head.as_ref(), o.head_body.as_ref())
                {
                    tracing::warn!(page_id = %entry.page_id, error = %e, "mirror: could not save the direct edit's bytes");
                }
                Ok(())
            }
            _ => Ok(()),
        };
        let guard = gate.lock().await;
        let result = match outcome {
            RemoteOutcome::Written { ours, later, .. } => {
                let finalised = match observed {
                    Ok(()) => self.finalise_entry(entry, &ours, &later, wc, true).await,
                    Err(e) => Err(e),
                };
                match finalised {
                    Ok(()) => {
                        if !later.is_empty() {
                            self.file_after_edit(&entry.page_id, wc).await;
                        }
                        Ok(ours)
                    }
                    Err(e) => {
                        // The remote store holds the write; recovery applies it.
                        self.hold_for_recovery(entry);
                        Err(e)
                    }
                }
            }
            RemoteOutcome::Refused {
                error,
                overtaken,
                certain,
            } => {
                if let Some(o) = &overtaken
                    && let Err(e) = self.note_overtaken(entry, o, None)
                {
                    tracing::warn!(page_id = %entry.page_id, error = %e, "mirror: could not record the direct edit; the next write of the page meets it again");
                }
                let abandoned = match &overtaken {
                    Some(o) => self.abandon_overtaken(entry, o),
                    // Refused at the first attempt: nothing can land late.
                    None if certain => self.abandon_entry(entry, Some(("", ""))),
                    None => self.abandon_entry(entry, None),
                };
                match abandoned {
                    Ok(()) => {
                        if overtaken.is_some() {
                            self.file_after_edit(&entry.page_id, wc).await;
                        }
                        Err(error.into())
                    }
                    Err(e) => {
                        // The journal row could not be closed: recovery does it.
                        self.hold_for_recovery(entry);
                        Err(e)
                    }
                }
            }
            RemoteOutcome::Unknown(e) => {
                // The page stays reserved until recovery can tell.
                self.hold_for_recovery(entry);
                Err(e.into())
            }
        };
        // Every branch above settled the entry or handed it to recovery.
        live.settled = true;
        (guard, result)
    }

    /// Finish or abandon every journal entry left by a crash (or by a write
    /// whose outcome was unknown), finalise an abandoned write that landed
    /// late, and drop abandoned entries older than
    /// [`MirrorOptions::abandoned_keep`]. Remote reads happen without `gate`
    /// and within [`MirrorOptions::remote_timeout`]; each finalise or abandon
    /// takes it. An entry whose write is still running is left to that write.
    ///
    /// | Remote state found                         | Recovery                          |
    /// |--------------------------------------------|-----------------------------------|
    /// | still the expected version (or no file)    | abandon (watched for a late landing) |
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
    ) -> Result<RecoverySummary, MirrorError> {
        self.recover_filtered(wc, gate, None).await
    }

    async fn recover_filtered(
        &self,
        wc: &dyn WorkingCopy,
        gate: &tokio::sync::Mutex<()>,
        only: Option<&str>,
    ) -> Result<RecoverySummary, MirrorError> {
        let mut summary = RecoverySummary::default();
        let cutoff = self.keep_cutoff();
        // An expired entry lets go of its page, should it still hold one.
        let expired = self.db.journal_expire(cutoff)?;
        for (entry_id, page_id) in &expired {
            self.release_held(*entry_id, page_id);
        }
        summary.expired = expired.len();
        for entry in self.db.journal_recoverable(cutoff)? {
            if only.is_some_and(|p| p != entry.page_id) {
                continue;
            }
            let Some(claim) = self.claim(&entry)? else {
                continue;
            };
            let settled = self.recover_entry(&entry, wc, gate, &mut summary).await;
            drop(claim);
            settled?;
        }
        self.refile_unfiled(wc, gate, only).await;
        if !summary.finalised.is_empty()
            || !summary.abandoned.is_empty()
            || !summary.pending.is_empty()
        {
            tracing::info!(?summary, "mirror recovery");
        }
        Ok(summary)
    }

    /// File again every `edited` row whose store proposal is missing (its
    /// filing failed, or the process died after the row became `edited`) or
    /// no longer open: otherwise its page would stay locked with nothing to
    /// decide. Best effort, under the gate, never while a write holds the
    /// page.
    async fn refile_unfiled(
        &self,
        wc: &dyn WorkingCopy,
        gate: &tokio::sync::Mutex<()>,
        only: Option<&str>,
    ) {
        let rows = match self.db.ledger_all() {
            Ok(rows) => rows,
            Err(e) => {
                tracing::warn!(error = %e, "mirror recovery: the ledger cannot be read; unfiled edits are filed later");
                return;
            }
        };
        for row in rows {
            if row.state != FileState::Edited || only.is_some_and(|p| p != row.page_id) {
                continue;
            }
            let filed = match row.open_proposal.as_deref() {
                None => false,
                Some(id) => match wc.draft_open(id).await {
                    Ok(open) => open,
                    Err(e) => {
                        tracing::warn!(page_id = %row.page_id, error = %e, "mirror recovery: the store proposal cannot be read; filed later");
                        continue;
                    }
                },
            };
            if filed {
                continue;
            }
            let _guard = gate.lock().await;
            match self.file_proposal_locked(&row.page_id, wc).await {
                Ok(Some(id)) => {
                    tracing::info!(page_id = %row.page_id, draft_id = %id, "mirror recovery: filed a direct edit that had no open store proposal");
                }
                Ok(None) => {}
                Err(e) => {
                    tracing::warn!(page_id = %row.page_id, error = %e, "mirror recovery: the direct edit's store proposal is not filed yet");
                }
            }
        }
    }

    /// One claimed entry.
    async fn recover_entry(
        &self,
        entry: &JournalEntry,
        wc: &dyn WorkingCopy,
        gate: &tokio::sync::Mutex<()>,
        summary: &mut RecoverySummary,
    ) -> Result<(), MirrorError> {
        if entry.stage == Stage::Decided {
            return self.recover_announce(entry, wc, summary).await;
        }
        if entry.kind == JournalKind::Adopt {
            return self.recover_adopt(entry, wc, gate, summary).await;
        }
        let key = self.remote_key(&entry.remote_path)?;
        let resolution = self.resolve_bounded(entry, &key).await;
        let abandoned = entry.stage == Stage::Abandoned;
        // A late landing of a draft that was rejected or discarded meanwhile
        // is not accepted: it becomes a store proposal like a direct edit.
        // Whether the draft is still open is asked under the gate (below), so
        // a discard that holds the gate meanwhile wins; the head is saved as
        // an observation before, in case it is needed.
        let late_draft = abandoned
            && entry.draft_id.is_some()
            && matches!(resolution, Ok(Resolution::Ours { .. }));
        // Observations are files of their own: saved before the gate.
        let observed = match &resolution {
            Ok(Resolution::Ours {
                ours,
                later,
                head_body,
            }) if late_draft => self.observe(
                &entry.page_id,
                Some(later.last().unwrap_or(ours)),
                head_body.as_ref(),
            ),
            Ok(Resolution::Ours {
                later, head_body, ..
            }) if !later.is_empty() => {
                self.observe(&entry.page_id, later.last(), head_body.as_ref())
            }
            Ok(Resolution::Overtaken(o)) => {
                if let Err(e) = self.observe(&entry.page_id, o.head.as_ref(), o.head_body.as_ref())
                {
                    tracing::warn!(page_id = %entry.page_id, error = %e, "mirror recovery: could not save the direct edit's bytes");
                }
                Ok(())
            }
            _ => Ok(()),
        };
        let _guard = gate.lock().await;
        // The row as it is now: settled or changed meanwhile, nothing to do.
        if !self
            .db
            .journal_get(entry.entry_id)?
            .is_some_and(|now| same_entry(&now, entry))
        {
            self.release(entry);
            return Ok(());
        }
        // An abandoned entry holds its page only once it is moved out of
        // `Abandoned` (a late landing): every other exit lets go of a page it
        // took, so that no page stays held by an entry that can expire.
        let let_go = |e: MirrorError| {
            if abandoned {
                self.release(entry);
            }
            e
        };
        let decided_otherwise = match entry.draft_id.as_deref() {
            Some(draft_id) if late_draft => match wc.draft_open(draft_id).await {
                Ok(open) => !open,
                Err(e) => {
                    tracing::warn!(page_id = %entry.page_id, error = %e, "mirror recovery: the late landing's draft cannot be read; tried again later");
                    self.release(entry);
                    return Ok(());
                }
            },
            _ => false,
        };
        match resolution {
            Ok(Resolution::Ours {
                ours,
                later,
                head_body,
            }) if decided_otherwise => {
                // The landed version and everything on top are someone's
                // edit to decide, not an acceptance. Another write holding
                // the page goes first; this entry stays watched.
                if self
                    .owners()
                    .pages
                    .get(&entry.page_id)
                    .is_some_and(|o| o.entry_id != entry.entry_id)
                {
                    return Ok(());
                }
                observed.map_err(let_go)?;
                // The refused draft's people may not accept its bytes: they
                // are carried onto the proposal as its authors.
                let mut people = match wc
                    .draft_people(entry.draft_id.as_deref().unwrap_or_default())
                    .await
                {
                    Ok(p) => p,
                    Err(e) => {
                        tracing::warn!(page_id = %entry.page_id, error = %e, "mirror recovery: the refused draft's people cannot be read; tried again later");
                        self.release(entry);
                        return Ok(());
                    }
                };
                if let Some(p) = entry
                    .principal
                    .as_deref()
                    .map(str::trim)
                    .filter(|p| !p.is_empty())
                    && !people.iter().any(|x| x == p)
                {
                    people.push(p.to_owned());
                }
                let mut versions = vec![ours];
                versions.extend(later);
                let o = Overtaken {
                    head: versions.last().cloned(),
                    head_body,
                    later: versions,
                };
                tracing::warn!(page_id = %entry.page_id, draft_id = ?entry.draft_id, "mirror recovery: a write whose draft was decided otherwise landed late; it is filed as a store proposal");
                self.note_overtaken(entry, &o, Some(&people))
                    .map_err(let_go)?;
                self.abandon_overtaken(entry, &o).map_err(let_go)?;
                self.file_after_edit(&entry.page_id, wc).await;
            }
            Ok(Resolution::Ours { ours, later, .. }) => {
                // A late landing takes the page first, unless another write
                // holds it; it keeps the page until it is finalised.
                if abandoned {
                    if !self.take_for_late_landing(entry) {
                        return Ok(());
                    }
                    self.step(MirrorStep::LateLandingTaken).await;
                }
                if !self.ledger_admits(entry, &ours).map_err(let_go)? {
                    // A newer state was accepted since: finalising would move
                    // it backwards.
                    tracing::warn!(page_id = %entry.page_id, "mirror recovery: the ledger moved past this entry's base; abandoned as overtaken");
                    let head = later.last().unwrap_or(&ours);
                    self.abandon_entry(entry, Some((&head.file.id, &head.version)))
                        .map_err(let_go)?;
                    if !abandoned {
                        summary.abandoned.push(entry.page_id.clone());
                    }
                    return Ok(());
                }
                if abandoned {
                    // Durably out of `Abandoned` before anything else can
                    // fail: an entry that holds its page never expires. The
                    // expiry does not take the gate, so a concurrent
                    // recovery may have deleted the row since it was checked
                    // above: then nothing is left to finalise, and the page
                    // is let go rather than held for a row that is gone.
                    let moved = self
                        .db
                        .journal_set_stage(
                            entry.entry_id,
                            Stage::RemoteDone,
                            Some((&ours.file.id, &ours.version)),
                        )
                        .map_err(let_go)?;
                    if !moved {
                        tracing::warn!(page_id = %entry.page_id, entry_id = entry.entry_id, "mirror recovery: an abandoned entry expired before its late landing was finalised; the page is let go");
                        self.release(entry);
                        return Ok(());
                    }
                }
                let finalised = match observed {
                    Ok(()) => self.finalise_entry(entry, &ours, &later, wc, false).await,
                    Err(e) => Err(e),
                };
                match finalised {
                    Ok(()) => {
                        summary.finalised.push(entry.page_id.clone());
                        if !later.is_empty() {
                            self.file_after_edit(&entry.page_id, wc).await;
                        }
                    }
                    Err(e) => {
                        tracing::warn!(page_id = %entry.page_id, error = %e, "mirror recovery could not finalise");
                        self.hold_for_recovery(entry);
                        summary.pending.push(entry.page_id.clone());
                    }
                }
            }
            // An abandoned entry that did not land (yet) stays watched, and
            // holds no page.
            Ok(Resolution::NotWritten) if abandoned => self.release(entry),
            Ok(Resolution::NotWritten) => {
                self.abandon_entry(entry, None)?;
                summary.abandoned.push(entry.page_id.clone());
            }
            Ok(Resolution::Overtaken(o)) => {
                self.note_overtaken(entry, &o, None).map_err(let_go)?;
                self.abandon_overtaken(entry, &o).map_err(let_go)?;
                if !abandoned {
                    summary.abandoned.push(entry.page_id.clone());
                }
                self.file_after_edit(&entry.page_id, wc).await;
            }
            Err(e) => {
                if abandoned {
                    self.release(entry);
                } else {
                    tracing::warn!(page_id = %entry.page_id, error = %e, "mirror recovery: remote store unreadable; entry kept");
                    self.hold_for_recovery(entry);
                    summary.pending.push(entry.page_id.clone());
                }
            }
        }
        Ok(())
    }

    /// Recovery of an adopting entry (accept a store proposal unchanged): no
    /// remote read, the remote store held the observed version when it was
    /// reserved. Finalised while the ledger still stands at that proposal
    /// (or already at the entry's result); otherwise abandoned as overtaken.
    async fn recover_adopt(
        &self,
        entry: &JournalEntry,
        wc: &dyn WorkingCopy,
        gate: &tokio::sync::Mutex<()>,
        summary: &mut RecoverySummary,
    ) -> Result<(), MirrorError> {
        let _guard = gate.lock().await;
        if !self
            .db
            .journal_get(entry.entry_id)?
            .is_some_and(|now| same_entry(&now, entry))
        {
            self.release(entry);
            return Ok(());
        }
        let ours = self.adopted(entry)?;
        if !self.ledger_admits(entry, &ours)? {
            tracing::warn!(page_id = %entry.page_id, "mirror recovery: the store proposal an acceptance was for is no longer open; abandoned");
            self.abandon_entry(entry, Some((&ours.file.id, &ours.version)))?;
            summary.abandoned.push(entry.page_id.clone());
            return Ok(());
        }
        match self.finalise_entry(entry, &ours, &[], wc, false).await {
            Ok(()) => summary.finalised.push(entry.page_id.clone()),
            Err(e) => {
                tracing::warn!(page_id = %entry.page_id, error = %e, "mirror recovery could not finalise an acceptance");
                self.hold_for_recovery(entry);
                summary.pending.push(entry.page_id.clone());
            }
        }
        Ok(())
    }
}
