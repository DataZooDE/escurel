//! Ledger and journal: a DuckDB file of their own in the tenant directory.
//!
//! They are not in the index (`escurel.duckdb`) because the index is a cache
//! that can be dropped and rebuilt from the working copy; the ledger and the
//! journal cannot be rebuilt from anything.
//!
//! * **Journal**: one row per write in flight. It is written in the reserve
//!   step, before the remote call, and holds everything recovery needs to
//!   finish or abandon the write after a crash: the operation, the full
//!   canonical bytes, the encoded remote form and its hash, the expected
//!   remote version, draft, reviewer, reason, editors and the stage.
//! * **Ledger**: one row per mirrored file: page id, remote id and path, the
//!   accepted hash and version, the write base (the version the next write
//!   expects), the observed version and hash, the editors since the accepted
//!   version and whether that list is complete, the state, and the open store
//!   proposal.
//! * **Originals**: one row per original file the mirror wrote (the retained
//!   blob of a document instance): page id, blob id, remote id and path, the
//!   version and hash it knows, the size, and the notice of a change in the
//!   remote store nobody acknowledged yet.

use std::path::Path;
use std::sync::Mutex;

use duckdb::{Connection, OptionalExt, params};
use serde::{Deserialize, Serialize};

use crate::MirrorError;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS journal (
    entry_id          BIGINT PRIMARY KEY,
    page_id           VARCHAR NOT NULL,
    operation         VARCHAR NOT NULL,
    canonical         BLOB NOT NULL,
    encoded           BLOB NOT NULL,
    encoded_sha256    VARCHAR NOT NULL,
    remote_path       VARCHAR NOT NULL,
    remote_id         VARCHAR,
    expected_version  VARCHAR,
    draft_id          VARCHAR,
    draft_sha256      VARCHAR,
    reviewer          VARCHAR,
    reason            VARCHAR,
    editors           VARCHAR NOT NULL,
    principal         VARCHAR,
    stage             VARCHAR NOT NULL,
    result_id         VARCHAR,
    result_version    VARCHAR,
    created_ms        BIGINT NOT NULL,
    updated_ms        BIGINT NOT NULL,
    kind              VARCHAR DEFAULT 'write'
);
-- A journal written before store proposals has no `kind`: every entry was a write.
ALTER TABLE journal ADD COLUMN IF NOT EXISTS kind VARCHAR DEFAULT 'write';
-- An `original` entry: the blob it writes, its media type and size.
ALTER TABLE journal ADD COLUMN IF NOT EXISTS blob_id VARCHAR;
ALTER TABLE journal ADD COLUMN IF NOT EXISTS content_type VARCHAR;
ALTER TABLE journal ADD COLUMN IF NOT EXISTS size BIGINT;
-- The highest journal entry id ever handed out. Ids are never reused: a
-- finished entry is deleted, and a recovery that listed it must not find a
-- different entry under the same id.
CREATE TABLE IF NOT EXISTS journal_ids (
    high_water        BIGINT NOT NULL
);
CREATE TABLE IF NOT EXISTS ledger (
    page_id           VARCHAR PRIMARY KEY,
    remote_id         VARCHAR NOT NULL,
    remote_path       VARCHAR NOT NULL,
    accepted_sha256   VARCHAR NOT NULL,
    accepted_version  VARCHAR NOT NULL,
    write_base        VARCHAR NOT NULL,
    observed_version  VARCHAR NOT NULL,
    observed_sha256   VARCHAR NOT NULL,
    editors           VARCHAR NOT NULL,
    editors_complete  BOOLEAN NOT NULL,
    state             VARCHAR NOT NULL,
    open_proposal     VARCHAR,
    updated_ms        BIGINT NOT NULL
);
-- People who count as authors of an undecided edit without having edited the
-- file (the people of a refused draft whose write landed late). A ledger
-- written before the column existed has none.
ALTER TABLE ledger ADD COLUMN IF NOT EXISTS authors VARCHAR DEFAULT '[]';
-- SHA-256 of the observed version decoded by the store's codec: what its
-- store proposal holds. NULL until it was decoded; a ledger written before
-- the column existed had the plain codec, whose decoding is the bytes.
ALTER TABLE ledger ADD COLUMN IF NOT EXISTS observed_decoded_sha256 VARCHAR;
-- When the observed version was first seen (ms): a direct edit is filed once
-- it has been unchanged for the settle time. 0: file at once.
ALTER TABLE ledger ADD COLUMN IF NOT EXISTS observed_ms BIGINT DEFAULT 0;
-- The version the write that made the accepted version expected: the sync
-- job checks that no other version lies between it and the accepted one.
ALTER TABLE ledger ADD COLUMN IF NOT EXISTS accepted_base VARCHAR;
-- Why the row is a problem or missing, for the status.
ALTER TABLE ledger ADD COLUMN IF NOT EXISTS problem VARCHAR;
-- The remote store this ledger belongs to, and who owns its folder. One row.
CREATE TABLE IF NOT EXISTS store (
    one               INTEGER PRIMARY KEY,
    target            VARCHAR NOT NULL,
    instance_id       VARCHAR NOT NULL,
    generation        BIGINT NOT NULL,
    marker_id         VARCHAR,
    marker_version    VARCHAR,
    change_token      VARCHAR,
    last_sync_ms      BIGINT,
    last_report       VARCHAR,
    paused            VARCHAR,
    updated_ms        BIGINT NOT NULL
);
-- Why the store client's writes are stopped (a version slipped in), kept
-- across restarts until an operator resumes; an adoption in progress; an
-- operator's go-ahead for the deletions a paused sync found.
ALTER TABLE store ADD COLUMN IF NOT EXISTS halted VARCHAR;
ALTER TABLE store ADD COLUMN IF NOT EXISTS adopting BOOLEAN DEFAULT false;
ALTER TABLE store ADD COLUMN IF NOT EXISTS accept_deletions BOOLEAN DEFAULT false;
-- A first copy of the working copy's pages into an empty folder: in progress,
-- how many pages it copies, and why it stopped (it is resumed).
ALTER TABLE store ADD COLUMN IF NOT EXISTS seeding BOOLEAN DEFAULT false;
ALTER TABLE store ADD COLUMN IF NOT EXISTS seed_total BIGINT DEFAULT 0;
ALTER TABLE store ADD COLUMN IF NOT EXISTS seed_stopped VARCHAR;
-- No first copy is owed any more: one finished, the folder was adopted, or it
-- was claimed empty while the working copy held no page.
ALTER TABLE store ADD COLUMN IF NOT EXISTS seed_settled BOOLEAN DEFAULT false;
-- New files of the store whose proposal for a new object was rejected (the
-- file moved to `archive/`, or trashed): filed again only once it holds
-- other bytes than the version rejected.
-- Original files written to `originals/` (the retained blobs of document
-- instances). `version` and `sha256` are what the mirror knows the file as
-- (its own write, or a change an operator acknowledged); `notice` is a change
-- found in the remote store (`changed`, `deleted`, `moved`) not acknowledged
-- yet, with what was found (`notice_path`: NULL when outside the folder).
CREATE TABLE IF NOT EXISTS originals (
    page_id           VARCHAR PRIMARY KEY,
    blob_id           VARCHAR NOT NULL,
    remote_id         VARCHAR NOT NULL,
    remote_path       VARCHAR NOT NULL,
    version           VARCHAR NOT NULL,
    sha256            VARCHAR NOT NULL,
    size              BIGINT NOT NULL,
    content_type      VARCHAR NOT NULL,
    created_ms        BIGINT NOT NULL,
    notice            VARCHAR,
    notice_path       VARCHAR,
    notice_version    VARCHAR,
    notice_sha256     VARCHAR,
    notice_ms         BIGINT
);
-- One remote file is the original of one page only (checked when a row is
-- recorded, under the write gate); the index serves that check.
CREATE INDEX IF NOT EXISTS originals_remote_id ON originals (remote_id);
CREATE TABLE IF NOT EXISTS rejected (
    remote_id         VARCHAR PRIMARY KEY,
    page_id           VARCHAR NOT NULL,
    remote_path       VARCHAR NOT NULL,
    version           VARCHAR NOT NULL,
    sha256            VARCHAR NOT NULL,
    rejected_ms       BIGINT NOT NULL
);
";

/// What a journalled write does. The design's full list; this release writes
/// `create`, `update`, `accept` and `accept_with_changes`, the others arrive
/// with the operations that use them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Operation {
    Create,
    Update,
    Accept,
    AcceptWithChanges,
    Reject,
    Restore,
    Archive,
    Move,
    Original,
}

impl Operation {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Create => "create",
            Self::Update => "update",
            Self::Accept => "accept",
            Self::AcceptWithChanges => "accept_with_changes",
            Self::Reject => "reject",
            Self::Restore => "restore",
            Self::Archive => "archive",
            Self::Move => "move",
            Self::Original => "original",
        }
    }

    /// `None` for a value this release does not know (a newer binary's, or
    /// a damaged row): the caller fails instead of guessing.
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "create" => Self::Create,
            "update" => Self::Update,
            "accept" => Self::Accept,
            "accept_with_changes" => Self::AcceptWithChanges,
            "reject" => Self::Reject,
            "restore" => Self::Restore,
            "archive" => Self::Archive,
            "move" => Self::Move,
            "original" => Self::Original,
            _ => return None,
        })
    }
}

/// What a journal entry's remote step expects and does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum JournalKind {
    /// A write conditional on the ledger's write base (the accepted state):
    /// every write of a page in step.
    #[default]
    Write,
    /// A write conditional on the observed version of the page's open store
    /// proposal: accepting it with changes, or rejecting it (the accepted
    /// version written back). The version the reviewer saw.
    Proposal,
    /// No remote write: accepting a store proposal unchanged, the working copy
    /// takes over the observed version the remote store already holds. The
    /// entry is born at [`Stage::RemoteDone`] with that version as its result.
    /// For a page whose file is gone (an archive proposal) the result is the
    /// empty version, and finalising drops the ledger row.
    Adopt,
    /// A write of the accepted version back over a file that is a problem
    /// (unreadable, a changed header), conditional on its observed version,
    /// or a new file when the file is gone. No draft.
    Restore,
    /// Rejecting a proposal for a new object (a file that appeared in the
    /// remote store): the file is moved to `archive/` by id (trashed where
    /// the store cannot move it), conditional on the observed version the
    /// reviewer saw. Nothing is written to the working copy.
    Dismiss,
    /// An original file (operation `original`): the retained blob of a
    /// document instance created under `originals/` before the working copy
    /// keeps it. `encoded_sha256` is the blob's SHA-256; `blob_id`,
    /// `content_type` and `size` describe the blob; no bytes are journalled
    /// (the working copy's inbox holds them). Recovery records the file when
    /// it is at the entry's path with those bytes, or when it is the file
    /// the entry's finished write made (`result_id`).
    Original,
}

impl JournalKind {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Write => "write",
            Self::Proposal => "proposal",
            Self::Adopt => "adopt",
            Self::Restore => "restore",
            Self::Dismiss => "dismiss",
            Self::Original => "original",
        }
    }

    /// `None` for a value this release does not know.
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "write" => Self::Write,
            "dismiss" => Self::Dismiss,
            "proposal" => Self::Proposal,
            "adopt" => Self::Adopt,
            "restore" => Self::Restore,
            "original" => Self::Original,
            _ => return None,
        })
    }
}

/// Where a journal entry is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// Reserved; the remote call may or may not have happened.
    Reserved,
    /// The remote store confirmed the write; the working copy and the ledger
    /// may not have it yet.
    RemoteDone,
    /// Given up: the remote write did not happen, or was overtaken. Kept for
    /// a day, so that a late write of these bytes can still be recognised;
    /// see [`JournalEntry::result_version`].
    Abandoned,
    /// Finished (the working copy, the draft decision and the ledger hold
    /// the write; the page is free), except that announcing the decision
    /// failed: recovery announces it again and then deletes the entry.
    Decided,
}

impl Stage {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Reserved => "reserved",
            Self::RemoteDone => "remote_done",
            Self::Abandoned => "abandoned",
            Self::Decided => "decided",
        }
    }

    /// `None` for a value this release does not know.
    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "reserved" => Self::Reserved,
            "remote_done" => Self::RemoteDone,
            "abandoned" => Self::Abandoned,
            "decided" => Self::Decided,
            _ => return None,
        })
    }
}

/// One journal row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JournalEntry {
    pub entry_id: i64,
    pub page_id: String,
    pub operation: Operation,
    pub canonical: Vec<u8>,
    pub encoded: Vec<u8>,
    pub encoded_sha256: String,
    pub remote_path: String,
    /// `None` for a create: the file has no id before it exists.
    pub remote_id: Option<String>,
    /// `None` for a create: the write expects no file at the path.
    pub expected_version: Option<String>,
    pub draft_id: Option<String>,
    pub draft_sha256: Option<String>,
    pub reviewer: Option<String>,
    pub reason: Option<String>,
    pub editors: Vec<String>,
    /// The verified writer the working copy records.
    pub principal: Option<String>,
    pub stage: Stage,
    /// The remote file and version the write ended at. For an abandoned
    /// entry: the version that overtook it (both empty when the file is
    /// gone), and `None` while the write may still land late.
    pub result_id: Option<String>,
    pub result_version: Option<String>,
    pub created_ms: i64,
    pub updated_ms: i64,
    /// What the remote step expects and does.
    pub kind: JournalKind,
    /// An `original` entry: the blob id (`sha256:<hex>`) it writes.
    pub blob_id: Option<String>,
    /// An `original` entry: the blob's media type.
    pub content_type: Option<String>,
    /// An `original` entry: the blob's size in bytes.
    pub size: Option<i64>,
}

/// The state of a mirrored file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileState {
    /// The remote store holds the accepted version.
    InStep,
    /// The remote store holds a later version nobody accepted yet.
    Edited,
    /// The remote file cannot be read as a page.
    Problem,
    /// The remote file is gone.
    Missing,
    /// A new file found in the remote store, proposed as a new object: the
    /// working copy holds no page for it yet (no accepted version).
    New,
}

impl FileState {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::InStep => "in_step",
            Self::Edited => "edited",
            Self::Problem => "problem",
            Self::Missing => "missing",
            Self::New => "new",
        }
    }

    /// A value this release does not know reads as [`Self::Problem`], which
    /// keeps the page locked: only `in_step` lets a write through, so an
    /// unknown state must never become it.
    fn parse(s: &str) -> Self {
        match s {
            "in_step" => Self::InStep,
            "edited" => Self::Edited,
            "problem" => Self::Problem,
            "missing" => Self::Missing,
            "new" => Self::New,
            other => {
                tracing::warn!(
                    state = other,
                    "mirror ledger: unknown file state; the page stays locked as a problem"
                );
                Self::Problem
            }
        }
    }
}

/// One ledger row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LedgerEntry {
    pub page_id: String,
    pub remote_id: String,
    pub remote_path: String,
    /// SHA-256 of the accepted canonical bytes (what the working copy holds).
    pub accepted_sha256: String,
    pub accepted_version: String,
    /// The version the next write expects. Advances when only formatting
    /// changed in the remote store; the accepted version does not.
    pub write_base: String,
    pub observed_version: String,
    /// SHA-256 of the observed remote bytes.
    pub observed_sha256: String,
    /// SHA-256 of the observed version decoded by the store's codec (what
    /// its store proposal holds); `None` until it was decoded.
    pub observed_decoded_sha256: Option<String>,
    /// Editors of the versions after the accepted one.
    pub editors: Vec<String>,
    /// `true` only if every one of those versions was read with an author.
    pub editors_complete: bool,
    /// People who count as authors of the undecided edit for separation of
    /// duties without having edited the file (the people of a refused draft
    /// whose write landed late). Kept while the row stays `edited`.
    pub authors: Vec<String>,
    pub state: FileState,
    pub open_proposal: Option<String>,
    pub updated_ms: i64,
    /// When the observed version was first seen (ms since the epoch). The
    /// sync job files a direct edit once it has been unchanged for the
    /// settle time; `0` files it at once (an edit a write ran into).
    pub observed_ms: i64,
    /// The version the write that made the accepted version expected, when
    /// one did: no other version may lie between the two (a store that did
    /// not honour the precondition). The sync job checks it again.
    pub accepted_base: Option<String>,
    /// Why the row is `problem` or `missing`, for the status.
    pub problem: Option<String>,
}

impl LedgerEntry {
    /// The hash a store proposal of the observed version holds: the decoded
    /// version's, or the observed bytes' before it was decoded (the plain
    /// codec's decoding).
    #[must_use]
    pub fn proposal_sha256(&self) -> &str {
        self.observed_decoded_sha256
            .as_deref()
            .unwrap_or(&self.observed_sha256)
    }
}

/// A change found in the remote store to an original file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OriginalNotice {
    /// Its newest version holds other bytes.
    Changed,
    /// It is gone (deleted, in the trash).
    Deleted,
    /// It was renamed, moved inside the folder, or moved out of it.
    Moved,
}

impl OriginalNotice {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Changed => "changed",
            Self::Deleted => "deleted",
            Self::Moved => "moved",
        }
    }

    fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "changed" => Self::Changed,
            "deleted" => Self::Deleted,
            "moved" => Self::Moved,
            _ => return None,
        })
    }
}

/// One original file the mirror wrote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OriginalRow {
    /// The document instance's page.
    pub page_id: String,
    /// `sha256:<hex>`.
    pub blob_id: String,
    pub remote_id: String,
    pub remote_path: String,
    /// The version the mirror knows the file at (its own write, or a change
    /// acknowledged since).
    pub version: String,
    /// SHA-256 of those bytes.
    pub sha256: String,
    pub size: u64,
    pub content_type: String,
    pub created_ms: i64,
    /// A change found in the remote store, not acknowledged yet.
    pub notice: Option<OriginalNotice>,
    /// Where the file was found (`None`: gone, or outside the folder).
    pub notice_path: Option<String>,
    pub notice_version: Option<String>,
    pub notice_sha256: Option<String>,
    /// When the change was first found.
    pub notice_ms: Option<i64>,
}

/// A new file whose proposal for a new object was rejected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RejectedFile {
    pub remote_id: String,
    /// The page it was proposed as.
    pub page_id: String,
    /// Where it was when it was proposed.
    pub remote_path: String,
    /// The version rejected, and its hash.
    pub version: String,
    pub sha256: String,
    pub rejected_ms: i64,
}

const ORIGINAL_COLUMNS: &str = "page_id, blob_id, remote_id, remote_path, version, sha256, size, \
     content_type, created_ms, notice, notice_path, notice_version, notice_sha256, notice_ms";

fn original_row(row: &duckdb::Row<'_>) -> duckdb::Result<OriginalRow> {
    Ok(OriginalRow {
        page_id: row.get(0)?,
        blob_id: row.get(1)?,
        remote_id: row.get(2)?,
        remote_path: row.get(3)?,
        version: row.get(4)?,
        sha256: row.get(5)?,
        size: u64::try_from(row.get::<_, i64>(6)?).unwrap_or(0),
        content_type: row.get(7)?,
        created_ms: row.get(8)?,
        notice: match row.get::<_, Option<String>>(9)? {
            None => None,
            Some(raw) => {
                Some(OriginalNotice::parse(&raw).ok_or_else(|| unreadable(9, "notice", &raw))?)
            }
        },
        notice_path: row.get(10)?,
        notice_version: row.get(11)?,
        notice_sha256: row.get(12)?,
        notice_ms: row.get(13)?,
    })
}

pub(crate) struct MirrorDb {
    conn: Mutex<Connection>,
}

fn db_err(e: duckdb::Error) -> MirrorError {
    MirrorError::Ledger(e.to_string())
}

pub(crate) fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
}

fn editors_json(editors: &[String]) -> String {
    serde_json::to_string(editors).unwrap_or_else(|_| "[]".to_owned())
}

/// A column value this release cannot read, as the row mapping's error.
fn unreadable(column: usize, what: &str, raw: &str) -> duckdb::Error {
    duckdb::Error::FromSqlConversionFailure(
        column,
        duckdb::types::Type::Text,
        format!("unknown {what} {raw:?}").into(),
    )
}

fn editors_parse(column: usize, raw: &str) -> duckdb::Result<Vec<String>> {
    serde_json::from_str(raw).map_err(|_| unreadable(column, "editors list", raw))
}

const JOURNAL_COLUMNS: &str = "entry_id, page_id, operation, canonical, encoded, encoded_sha256, \
     remote_path, remote_id, expected_version, draft_id, draft_sha256, reviewer, reason, editors, \
     principal, stage, result_id, result_version, created_ms, updated_ms, kind, blob_id, content_type, \
     size";

fn journal_row(row: &duckdb::Row<'_>) -> duckdb::Result<JournalEntry> {
    Ok(JournalEntry {
        entry_id: row.get(0)?,
        page_id: row.get(1)?,
        operation: {
            let raw = row.get::<_, String>(2)?;
            Operation::parse(&raw).ok_or_else(|| unreadable(2, "operation", &raw))?
        },
        canonical: row.get(3)?,
        encoded: row.get(4)?,
        encoded_sha256: row.get(5)?,
        remote_path: row.get(6)?,
        remote_id: row.get(7)?,
        expected_version: row.get(8)?,
        draft_id: row.get(9)?,
        draft_sha256: row.get(10)?,
        reviewer: row.get(11)?,
        reason: row.get(12)?,
        editors: editors_parse(13, &row.get::<_, String>(13)?)?,
        principal: row.get(14)?,
        stage: {
            let raw = row.get::<_, String>(15)?;
            Stage::parse(&raw).ok_or_else(|| unreadable(15, "stage", &raw))?
        },
        result_id: row.get(16)?,
        result_version: row.get(17)?,
        created_ms: row.get(18)?,
        updated_ms: row.get(19)?,
        kind: match row.get::<_, Option<String>>(20)? {
            None => JournalKind::Write,
            Some(raw) => JournalKind::parse(&raw).ok_or_else(|| unreadable(20, "kind", &raw))?,
        },
        blob_id: row.get(21)?,
        content_type: row.get(22)?,
        size: row.get(23)?,
    })
}

/// Which journal rows (`j`, joined with their page's ledger row `l`) recovery
/// looks at; the parameter is the cutoff of the abandoned entries kept.
///
/// * Every unfinished entry.
/// * An abandoned entry that may still land late: abandoned since the cutoff,
///   not overtaken (`result_version` null), and the page still where the
///   write expected it (a create: no ledger row; a replace: the same file at
///   the same write base; a write on a store proposal: the same file still
///   observed at the version the reviewer saw). Once the page moved on, the
///   version after the expected one is someone else's, so the write can no
///   longer be the one directly after it.
const RECOVERABLE: &str = "j.stage <> 'abandoned' \
     OR (j.updated_ms >= ? AND j.result_version IS NULL \
         AND ((j.expected_version IS NULL AND l.page_id IS NULL) \
              OR (j.expected_version IS NULL AND l.state = 'missing' \
                  AND j.kind IN ('proposal', 'restore')) \
              OR (l.remote_id = j.remote_id \
                  AND ((COALESCE(j.kind, 'write') = 'write' AND l.write_base = j.expected_version) \
                       OR (j.kind IN ('proposal', 'restore') \
                           AND l.observed_version = j.expected_version)))))";

const LEDGER_COLUMNS: &str = "page_id, remote_id, remote_path, accepted_sha256, accepted_version, \
     write_base, observed_version, observed_sha256, editors, editors_complete, state, \
     open_proposal, updated_ms, authors, observed_decoded_sha256, observed_ms, accepted_base, \
     problem";

fn ledger_row(row: &duckdb::Row<'_>) -> duckdb::Result<LedgerEntry> {
    Ok(LedgerEntry {
        page_id: row.get(0)?,
        remote_id: row.get(1)?,
        remote_path: row.get(2)?,
        accepted_sha256: row.get(3)?,
        accepted_version: row.get(4)?,
        write_base: row.get(5)?,
        observed_version: row.get(6)?,
        observed_sha256: row.get(7)?,
        editors: editors_parse(8, &row.get::<_, String>(8)?)?,
        editors_complete: row.get(9)?,
        state: FileState::parse(&row.get::<_, String>(10)?),
        open_proposal: row.get(11)?,
        updated_ms: row.get(12)?,
        authors: match row.get::<_, Option<String>>(13)? {
            None => Vec::new(),
            Some(raw) => editors_parse(13, &raw)?,
        },
        observed_decoded_sha256: row.get(14)?,
        observed_ms: row.get::<_, Option<i64>>(15)?.unwrap_or(0),
        accepted_base: row.get(16)?,
        problem: row.get(17)?,
    })
}

/// The store row: what the ledger belongs to and who owns the folder.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct StoreRow {
    /// [`escurel_storage::RemoteStore::target`] the ledger was written for.
    pub target: String,
    /// The deployment that owns the folder, and the generation of its claim.
    pub instance_id: String,
    pub generation: i64,
    /// The ownership marker's file id and version as last claimed or read.
    pub marker_id: Option<String>,
    pub marker_version: Option<String>,
    /// Where the change feed continues; `None`: list the folder in full.
    pub change_token: Option<String>,
    pub last_sync_ms: Option<i64>,
    /// The last sync run's report (JSON).
    pub last_report: Option<String>,
    /// Why the sync job is paused until an operator resumes it.
    pub paused: Option<String>,
    /// Why the store client's writes are stopped until an operator resumes
    /// them (restored into the client at start).
    pub halted: Option<String>,
    /// An adoption started and did not finish: the mirror stays unclaimed
    /// until `adopt` runs again.
    pub adopting: bool,
    /// The operator accepted the deletions a paused sync found: the next run
    /// files them once.
    pub accept_deletions: bool,
    /// A first copy of the working copy's pages into the (empty) folder has
    /// not finished: the mirror stays unclaimed until it has
    /// ([`crate::Mirror::seed`]).
    pub seeding: bool,
    /// How many pages that copy covers.
    pub seed_total: i64,
    /// Why the copy stopped, until it is resumed.
    pub seed_stopped: Option<String>,
    /// No first copy is owed any more: a copy finished, the folder was
    /// adopted, or it was claimed empty while the working copy held no page.
    /// From then on a page without a ledger row has no file on purpose (an
    /// accepted deletion in the store) or gets one with its next write; a
    /// folder claimed before first copies existed has it unset, and
    /// `store_seed` copies what is missing there once.
    pub seed_settled: bool,
}

impl MirrorDb {
    pub(crate) fn open(path: &Path) -> Result<Self, MirrorError> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(path).map_err(db_err)?;
        conn.execute_batch(SCHEMA).map_err(db_err)?;
        Ok(Self {
            conn: Mutex::new(conn),
        })
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Insert a new entry; its `entry_id` is assigned here and returned.
    /// Ids only grow: the next one is above every id ever handed out (the
    /// high-water row) and above every row still there (a database written
    /// before the high-water row existed).
    pub(crate) fn journal_insert(&self, e: &JournalEntry) -> Result<i64, MirrorError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(db_err)?;
        let next: i64 = tx
            .query_row(
                "SELECT GREATEST(\
                     (SELECT COALESCE(MAX(high_water), 0) FROM journal_ids), \
                     (SELECT COALESCE(MAX(entry_id), 0) FROM journal)) + 1",
                [],
                |r| r.get(0),
            )
            .map_err(db_err)?;
        tx.execute("DELETE FROM journal_ids", []).map_err(db_err)?;
        tx.execute("INSERT INTO journal_ids VALUES (?)", params![next])
            .map_err(db_err)?;
        tx.execute(
            &format!(
                "INSERT INTO journal ({JOURNAL_COLUMNS}) \
                 VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
            ),
            params![
                next,
                e.page_id,
                e.operation.as_str(),
                e.canonical,
                e.encoded,
                e.encoded_sha256,
                e.remote_path,
                e.remote_id,
                e.expected_version,
                e.draft_id,
                e.draft_sha256,
                e.reviewer,
                e.reason,
                editors_json(&e.editors),
                e.principal,
                e.stage.as_str(),
                e.result_id,
                e.result_version,
                e.created_ms,
                e.updated_ms,
                e.kind.as_str(),
                e.blob_id,
                e.content_type,
                e.size,
            ],
        )
        .map_err(db_err)?;
        tx.commit().map_err(db_err)?;
        Ok(next)
    }

    /// Move entry `entry_id` to `stage`. `false` when its row is gone (an
    /// abandoned entry a concurrent recovery expired, for example).
    pub(crate) fn journal_set_stage(
        &self,
        entry_id: i64,
        stage: Stage,
        result: Option<(&str, &str)>,
    ) -> Result<bool, MirrorError> {
        let updated = self
            .conn()
            .execute(
                "UPDATE journal SET stage = ?, result_id = COALESCE(?, result_id), \
                 result_version = COALESCE(?, result_version), updated_ms = ? WHERE entry_id = ?",
                params![
                    stage.as_str(),
                    result.map(|r| r.0),
                    result.map(|r| r.1),
                    now_ms(),
                    entry_id
                ],
            )
            .map_err(db_err)?;
        Ok(updated == 1)
    }

    pub(crate) fn journal_delete(&self, entry_id: i64) -> Result<(), MirrorError> {
        self.conn()
            .execute("DELETE FROM journal WHERE entry_id = ?", params![entry_id])
            .map_err(db_err)?;
        Ok(())
    }

    /// One entry, if it is still there.
    pub(crate) fn journal_get(&self, entry_id: i64) -> Result<Option<JournalEntry>, MirrorError> {
        self.conn()
            .query_row(
                &format!("SELECT {JOURNAL_COLUMNS} FROM journal WHERE entry_id = ?"),
                params![entry_id],
                journal_row,
            )
            .optional()
            .map_err(db_err)
    }

    /// The entries recovery has to look at, oldest first: every unfinished
    /// one, and every abandoned one since `cutoff_ms` that may still land
    /// late ([`RECOVERABLE`]).
    pub(crate) fn journal_recoverable(
        &self,
        cutoff_ms: i64,
    ) -> Result<Vec<JournalEntry>, MirrorError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {} FROM journal j LEFT JOIN ledger l ON l.page_id = j.page_id \
                 WHERE {RECOVERABLE} ORDER BY j.entry_id",
                JOURNAL_COLUMNS
                    .split(", ")
                    .map(|c| format!("j.{c}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![cutoff_ms], journal_row)
            .map_err(db_err)?;
        rows.collect::<duckdb::Result<Vec<_>>>().map_err(db_err)
    }

    /// How many entries [`Self::journal_recoverable`] would return; reads no
    /// bytes.
    pub(crate) fn journal_recoverable_count(&self, cutoff_ms: i64) -> Result<usize, MirrorError> {
        let n: i64 = self
            .conn()
            .query_row(
                &format!(
                    "SELECT count(*) FROM journal j LEFT JOIN ledger l ON l.page_id = j.page_id \
                     WHERE {RECOVERABLE}"
                ),
                params![cutoff_ms],
                |r| r.get(0),
            )
            .map_err(db_err)?;
        Ok(usize::try_from(n).unwrap_or(0))
    }

    /// Every entry, oldest first.
    pub(crate) fn journal_all(&self) -> Result<Vec<JournalEntry>, MirrorError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {JOURNAL_COLUMNS} FROM journal ORDER BY entry_id"
            ))
            .map_err(db_err)?;
        let rows = stmt.query_map([], journal_row).map_err(db_err)?;
        rows.collect::<duckdb::Result<Vec<_>>>().map_err(db_err)
    }

    /// Drop abandoned entries older than `cutoff_ms`. Returns the dropped
    /// entries as `(entry_id, page_id)`.
    pub(crate) fn journal_expire(&self, cutoff_ms: i64) -> Result<Vec<(i64, String)>, MirrorError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare(
                "DELETE FROM journal WHERE stage = 'abandoned' AND updated_ms < ? \
                 RETURNING entry_id, page_id",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map(params![cutoff_ms], |r| Ok((r.get(0)?, r.get(1)?)))
            .map_err(db_err)?;
        rows.collect::<duckdb::Result<Vec<_>>>().map_err(db_err)
    }

    pub(crate) fn ledger_get(&self, page_id: &str) -> Result<Option<LedgerEntry>, MirrorError> {
        self.conn()
            .query_row(
                &format!("SELECT {LEDGER_COLUMNS} FROM ledger WHERE page_id = ?"),
                params![page_id],
                ledger_row,
            )
            .optional()
            .map_err(db_err)
    }

    pub(crate) fn ledger_all(&self) -> Result<Vec<LedgerEntry>, MirrorError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {LEDGER_COLUMNS} FROM ledger ORDER BY page_id"
            ))
            .map_err(db_err)?;
        let rows = stmt.query_map([], ledger_row).map_err(db_err)?;
        rows.collect::<duckdb::Result<Vec<_>>>().map_err(db_err)
    }

    pub(crate) fn ledger_upsert(&self, e: &LedgerEntry) -> Result<(), MirrorError> {
        self.conn()
            .execute(
                &format!(
                    "INSERT OR REPLACE INTO ledger ({LEDGER_COLUMNS}) \
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
                ),
                params![
                    e.page_id,
                    e.remote_id,
                    e.remote_path,
                    e.accepted_sha256,
                    e.accepted_version,
                    e.write_base,
                    e.observed_version,
                    e.observed_sha256,
                    editors_json(&e.editors),
                    e.editors_complete,
                    e.state.as_str(),
                    e.open_proposal,
                    e.updated_ms,
                    editors_json(&e.authors),
                    e.observed_decoded_sha256,
                    e.observed_ms,
                    e.accepted_base,
                    e.problem,
                ],
            )
            .map_err(db_err)?;
        Ok(())
    }

    pub(crate) fn ledger_delete(&self, page_id: &str) -> Result<(), MirrorError> {
        self.conn()
            .execute("DELETE FROM ledger WHERE page_id = ?", params![page_id])
            .map_err(db_err)?;
        Ok(())
    }

    /// Drop every ledger row, every journal entry, the rejected new files,
    /// the originals and the store row: the mirror is detached from its
    /// folder.
    pub(crate) fn clear_all(&self) -> Result<(), MirrorError> {
        self.conn()
            .execute_batch(
                "DELETE FROM ledger; DELETE FROM journal; DELETE FROM rejected; \
                 DELETE FROM originals; DELETE FROM store;",
            )
            .map_err(db_err)
    }

    /// Drop the page's ledger row and record its file as a rejected new
    /// file, in one transaction.
    pub(crate) fn reject_new(&self, r: &RejectedFile) -> Result<(), MirrorError> {
        let mut conn = self.conn();
        let tx = conn.transaction().map_err(db_err)?;
        tx.execute("DELETE FROM ledger WHERE page_id = ?", params![r.page_id])
            .map_err(db_err)?;
        tx.execute(
            "INSERT OR REPLACE INTO rejected (remote_id, page_id, remote_path, version, sha256, \
             rejected_ms) VALUES (?, ?, ?, ?, ?, ?)",
            params![
                r.remote_id,
                r.page_id,
                r.remote_path,
                r.version,
                r.sha256,
                r.rejected_ms
            ],
        )
        .map_err(db_err)?;
        tx.commit().map_err(db_err)
    }

    pub(crate) fn rejected_all(&self) -> Result<Vec<RejectedFile>, MirrorError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare(
                "SELECT remote_id, page_id, remote_path, version, sha256, rejected_ms \
                 FROM rejected ORDER BY remote_id",
            )
            .map_err(db_err)?;
        let rows = stmt
            .query_map([], |r| {
                Ok(RejectedFile {
                    remote_id: r.get(0)?,
                    page_id: r.get(1)?,
                    remote_path: r.get(2)?,
                    version: r.get(3)?,
                    sha256: r.get(4)?,
                    rejected_ms: r.get(5)?,
                })
            })
            .map_err(db_err)?;
        rows.collect::<duckdb::Result<Vec<_>>>().map_err(db_err)
    }

    pub(crate) fn rejected_delete(&self, remote_id: &str) -> Result<(), MirrorError> {
        self.conn()
            .execute(
                "DELETE FROM rejected WHERE remote_id = ?",
                params![remote_id],
            )
            .map_err(db_err)?;
        Ok(())
    }

    /// The original of `page_id`, if the mirror wrote one.
    pub(crate) fn original_get(&self, page_id: &str) -> Result<Option<OriginalRow>, MirrorError> {
        self.conn()
            .query_row(
                &format!("SELECT {ORIGINAL_COLUMNS} FROM originals WHERE page_id = ?"),
                params![page_id],
                original_row,
            )
            .optional()
            .map_err(db_err)
    }

    /// Every original, by page id.
    pub(crate) fn original_all(&self) -> Result<Vec<OriginalRow>, MirrorError> {
        let conn = self.conn();
        let mut stmt = conn
            .prepare(&format!(
                "SELECT {ORIGINAL_COLUMNS} FROM originals ORDER BY page_id"
            ))
            .map_err(db_err)?;
        let rows = stmt.query_map([], original_row).map_err(db_err)?;
        rows.collect::<duckdb::Result<Vec<_>>>().map_err(db_err)
    }

    pub(crate) fn original_upsert(&self, r: &OriginalRow) -> Result<(), MirrorError> {
        self.conn()
            .execute(
                &format!(
                    "INSERT OR REPLACE INTO originals ({ORIGINAL_COLUMNS}) \
                     VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)"
                ),
                params![
                    r.page_id,
                    r.blob_id,
                    r.remote_id,
                    r.remote_path,
                    r.version,
                    r.sha256,
                    i64::try_from(r.size).unwrap_or(i64::MAX),
                    r.content_type,
                    r.created_ms,
                    r.notice.map(OriginalNotice::as_str),
                    r.notice_path,
                    r.notice_version,
                    r.notice_sha256,
                    r.notice_ms,
                ],
            )
            .map_err(db_err)?;
        Ok(())
    }

    pub(crate) fn original_delete(&self, page_id: &str) -> Result<(), MirrorError> {
        self.conn()
            .execute("DELETE FROM originals WHERE page_id = ?", params![page_id])
            .map_err(db_err)?;
        Ok(())
    }

    /// Point entry `entry_id` at another remote path (an original whose
    /// first name was taken), before the write to it is tried.
    pub(crate) fn journal_set_path(&self, entry_id: i64, path: &str) -> Result<(), MirrorError> {
        self.conn()
            .execute(
                "UPDATE journal SET remote_path = ?, updated_ms = ? WHERE entry_id = ?",
                params![path, now_ms(), entry_id],
            )
            .map_err(db_err)?;
        Ok(())
    }

    pub(crate) fn store_get(&self) -> Result<Option<StoreRow>, MirrorError> {
        self.conn()
            .query_row(
                "SELECT target, instance_id, generation, marker_id, marker_version, \
                 change_token, last_sync_ms, last_report, paused, halted, adopting, \
                 accept_deletions, seeding, seed_total, seed_stopped, seed_settled \
                 FROM store WHERE one = 1",
                [],
                |r| {
                    Ok(StoreRow {
                        target: r.get(0)?,
                        instance_id: r.get(1)?,
                        generation: r.get(2)?,
                        marker_id: r.get(3)?,
                        marker_version: r.get(4)?,
                        change_token: r.get(5)?,
                        last_sync_ms: r.get(6)?,
                        last_report: r.get(7)?,
                        paused: r.get(8)?,
                        halted: r.get(9)?,
                        adopting: r.get::<_, Option<bool>>(10)?.unwrap_or(false),
                        accept_deletions: r.get::<_, Option<bool>>(11)?.unwrap_or(false),
                        seeding: r.get::<_, Option<bool>>(12)?.unwrap_or(false),
                        seed_total: r.get::<_, Option<i64>>(13)?.unwrap_or(0),
                        seed_stopped: r.get(14)?,
                        seed_settled: r.get::<_, Option<bool>>(15)?.unwrap_or(false),
                    })
                },
            )
            .optional()
            .map_err(db_err)
    }

    pub(crate) fn store_put(&self, row: &StoreRow) -> Result<(), MirrorError> {
        self.conn()
            .execute(
                "INSERT OR REPLACE INTO store (one, target, instance_id, generation, marker_id, \
                 marker_version, change_token, last_sync_ms, last_report, paused, updated_ms, \
                 halted, adopting, accept_deletions, seeding, seed_total, seed_stopped, \
                 seed_settled) \
                 VALUES (1, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
                params![
                    row.target,
                    row.instance_id,
                    row.generation,
                    row.marker_id,
                    row.marker_version,
                    row.change_token,
                    row.last_sync_ms,
                    row.last_report,
                    row.paused,
                    now_ms(),
                    row.halted,
                    row.adopting,
                    row.accept_deletions,
                    row.seeding,
                    row.seed_total,
                    row.seed_stopped,
                    row.seed_settled,
                ],
            )
            .map_err(db_err)?;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn db() -> (tempfile::TempDir, MirrorDb) {
        let dir = tempfile::tempdir().unwrap();
        let db = MirrorDb::open(&dir.path().join("mirror.duckdb")).unwrap();
        (dir, db)
    }

    fn raw_ledger(db: &MirrorDb, page: &str, state: &str, editors: &str) {
        db.conn()
            .execute(
                &format!(
                    "INSERT INTO ledger ({LEDGER_COLUMNS}) \
                     VALUES (?, 'f', 'k/p.md', 'h', '1', '1', '1', 'h', ?, true, ?, NULL, 0, '[]', NULL, \
                     0, NULL, NULL)"
                ),
                params![page, editors, state],
            )
            .unwrap();
    }

    fn raw_journal(db: &MirrorDb, id: i64, operation: &str, stage: &str, editors: &str) {
        db.conn()
            .execute(
                &format!(
                    "INSERT INTO journal ({JOURNAL_COLUMNS}) VALUES (?, 'p.md', ?, ''::BLOB, \
                     ''::BLOB, 'h', 'k/p.md', NULL, NULL, NULL, NULL, NULL, NULL, ?, NULL, ?, \
                     NULL, NULL, 0, 0, NULL, NULL, NULL, NULL)"
                ),
                params![id, operation, editors, stage],
            )
            .unwrap();
    }

    #[test]
    fn an_unknown_file_state_reads_as_a_problem_and_keeps_the_page_locked() {
        let (_d, db) = db();
        raw_ledger(&db, "a.md", "in_sync_v2", "[]");
        raw_ledger(&db, "b.md", "in_step", "[]");
        assert_eq!(
            db.ledger_get("a.md").unwrap().unwrap().state,
            FileState::Problem
        );
        assert_eq!(
            db.ledger_get("b.md").unwrap().unwrap().state,
            FileState::InStep
        );
    }

    #[test]
    fn unreadable_ledger_editors_are_an_error() {
        let (_d, db) = db();
        raw_ledger(&db, "a.md", "edited", "not json");
        assert!(matches!(db.ledger_get("a.md"), Err(MirrorError::Ledger(_))));
        assert!(matches!(db.ledger_all(), Err(MirrorError::Ledger(_))));
    }

    #[test]
    fn an_unknown_stage_operation_or_editors_list_is_an_error() {
        for (operation, stage, editors) in [
            ("update", "resolving", "[]"),
            ("rename", "reserved", "[]"),
            ("update", "reserved", "{"),
        ] {
            let (_d, db) = db();
            raw_journal(&db, 1, operation, stage, editors);
            assert!(
                matches!(db.journal_get(1), Err(MirrorError::Ledger(_))),
                "{operation} / {stage} / {editors}"
            );
            assert!(matches!(db.journal_all(), Err(MirrorError::Ledger(_))));
            assert!(matches!(
                db.journal_recoverable(0),
                Err(MirrorError::Ledger(_))
            ));
        }
        let (_d, db) = db();
        raw_journal(&db, 1, "update", "reserved", "[]");
        assert_eq!(db.journal_get(1).unwrap().unwrap().stage, Stage::Reserved);
    }

    #[test]
    fn ids_continue_above_rows_written_before_the_high_water_row() {
        let (_d, db) = db();
        raw_journal(&db, 41, "update", "abandoned", "[]");
        let mut e = db.journal_get(41).unwrap().unwrap();
        e.stage = Stage::Reserved;
        assert_eq!(db.journal_insert(&e).unwrap(), 42);
        db.journal_delete(42).unwrap();
        db.journal_delete(41).unwrap();
        assert_eq!(db.journal_insert(&e).unwrap(), 43);
    }
}
