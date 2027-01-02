//! Per-tenant indexer: parses markdown, upserts into DuckDB,
//! audits drift against the canonical markdown on the LaneStore,
//! and rebuilds the DuckDB store from canonical markdown.
//!
//! All write paths run inside a single DuckDB transaction so a
//! mid-write SIGKILL leaves the pages / links / blocks tables
//! atomically rolled back, matching the spec README's failure model.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use bytes::Bytes;
use duckdb::{Connection, params};
use escurel_embed::{EmbedError, Embedder, NoopReranker, Reranker};

use crate::retrieval::RetrievalConfig;
use crate::schema::Migrator;
use escurel_md::wikilink::parse_wikilinks;
use escurel_md::{PageKind, parse};
use escurel_storage::{Key, LaneStore};
use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::sync::Mutex;

// Re-export the chat-history surface so consumers and tests can
// import the input/output types from the same module path as
// `Indexer` itself.
pub use crate::chat::{
    AppendChatMessage, ChatBackend, ChatMessage, ChatPage, ListChatMessages, SearchChatMessages,
};
// Re-export the events-backend seam (DuckLake PR 9) alongside the
// chat one above — same rationale, same shape.
pub use crate::events::EventsBackend;

/// Hard-coded vector dimension for `blocks.dense_vec` (EmbeddingGemma
/// default). The schema declares `FLOAT[768]`; any embedder passed to
/// `Indexer::new` whose `dim()` does not match is rejected.
pub const BLOCKS_DENSE_VEC_DIM: usize = 768;

/// Per-tenant indexer.
///
/// Holds an open DuckDB connection plus a handle on the canonical
/// markdown lane (any [`LaneStore`] impl). The connection is wrapped
/// in a `tokio::sync::Mutex` because DuckDB connections are
/// single-threaded; concurrent async callers serialise through it.
/// Default wall-clock bound on one authored query (#455).
///
/// Generous: an aggregating report over an attached source legitimately takes
/// seconds, and a bound that fires on honest work is worse than none because
/// it teaches people to raise it. The point is that "for ever" stops being an
/// option.
pub const DEFAULT_QUERY_TIMEOUT_MS: u64 = 60_000;

/// Whether a write is held to the skill-place rule.
pub(crate) enum Place<'a> {
    /// A caller's write; `moving_from` as [`Indexer::skill_place_refusal`] takes it.
    Judged { moving_from: Option<&'a str> },
    /// A migration rewriting a page that is stored already: it declares nothing new.
    Stored,
}

/// A page write with every check and the embedding done and nothing written:
/// [`Indexer::prepare_page`] makes one, [`Indexer::apply_prepared`] writes it.
#[derive(Debug, Clone)]
pub struct PreparedPage {
    page_id: String,
    content: String,
    frontmatter_json: String,
    body_hash: String,
    page_kind_str: &'static str,
    skill: String,
    at_ts: Option<String>,
    scenario: Option<String>,
    slug: Option<String>,
    body_text: String,
    wikilinks: Vec<escurel_md::wikilink::WikilinkParsed>,
    fm_wikilinks: Vec<(String, escurel_md::wikilink::WikilinkParsed)>,
    dense_vec: Vec<f32>,
}

impl PreparedPage {
    #[must_use]
    pub fn page_id(&self) -> &str {
        &self.page_id
    }

    #[must_use]
    pub fn content(&self) -> &str {
        &self.content
    }
}

pub struct Indexer {
    pub(crate) store: Arc<dyn LaneStore>,
    pub(crate) embedder: Arc<dyn Embedder>,
    pub(crate) conn: Mutex<Connection>,
    /// Write-serialization lock. Held across the whole
    /// embed → transaction sequence in [`Self::update_page`] so two
    /// concurrent writes to the same page can't commit out of order
    /// (the slow embedder finishing second and clobbering newer
    /// content). It is NOT the connection mutex: holding `conn`
    /// across a slow (network) embed would block every reader, so the
    /// embed runs while only `write_lock` is held and `conn` is taken
    /// only for the transaction. Mirrors the spec's per-tenant write
    /// lock (`docs/spec/platform.md §Concurrency`).
    pub(crate) write_lock: Mutex<()>,
    /// Serialises DuckLake snapshot GC passes ([`crate::snapshot::gc_lake_snapshots`]),
    /// which run on their own connection and so are not ordered by `conn`.
    pub(crate) gc_lock: Mutex<()>,
    /// Serialises SQL-lane projection captures (`backend::sql_view_search`).
    /// Each capture derives its key from the CURRENT overlay and skill under
    /// this lock, so the last capture always reflects the latest binding and a
    /// slower, older capture can never publish over it.
    pub(crate) projection_lock: tokio::sync::RwLock<()>,
    /// One lock per view under [`Self::projection_lock`]: captures of different
    /// views run at once, captures of the same view are serialised (#855, #860).
    projection_view_locks: std::sync::Mutex<HashMap<String, std::sync::Arc<Mutex<()>>>>,
    /// The wall-clock budget of ONE sql_view search-projection capture, in ms
    /// (#855); `0` disables it. A capture scans its whole source.
    sql_view_capture_timeout_ms: AtomicU64,
    /// Dirty counter for the DuckLake publish loop: bumped once per
    /// committed index mutation ([`Self::update_page`],
    /// [`Self::write_document_blocks`] — the shared tail of
    /// [`Self::materialize_document`] — [`Self::merge_from_attached`] and
    /// [`Self::rebuild_with_progress`]). `publish_lake` compares
    /// [`Self::mutation_epoch`] against the last-published value and skips
    /// the publish when nothing changed. Monotone; only equality matters.
    mutation_epoch: AtomicU64,
    /// The [`Self::mutation_epoch`] the BM25 index was last built at (#868);
    /// `u64::MAX` until the first build.
    pub(crate) fts_epoch: AtomicU64,
    /// Wall-clock bound on ONE authored query's execution, in milliseconds
    /// (#455).
    ///
    /// DuckDB has no statement timeout — the only bound it offers is
    /// `Connection::interrupt` — and this Indexer holds ONE connection behind
    /// a mutex, so an unbounded runaway query does not merely waste CPU: it
    /// holds the tenant's whole read surface for as long as it runs. That is a
    /// tenant-level availability event caused by one authored page.
    ///
    /// Atomic rather than a plain field because the Indexer is shared behind
    /// an `Arc` and this is a knob an operator (and a test) sets after
    /// construction. `0` disables the bound.
    query_timeout_ms: AtomicU64,
    tenant: String,
    /// Second-stage cross-encoder reranker. [`NoopReranker`] by default
    /// (identity), so the rerank stage is a no-op until a real reranker
    /// is injected via [`Self::with_reranker`]. Only consulted when
    /// [`Self::retrieval`] has rerank enabled.
    pub(crate) reranker: Arc<dyn Reranker>,
    /// Rerank-stage knobs. Disabled by default — see [`RetrievalConfig`].
    pub(crate) retrieval: RetrievalConfig,
    /// Contextual-retrieval mode applied when (re)materialising document
    /// chunks (GH #216, Variant A). Defaults to
    /// [`ContextualizeMode::Structural`]; the server overrides it from
    /// `ESCUREL_INGEST_CONTEXTUALIZE`. Read by `rebuild_documents` so a
    /// from-scratch rebuild reproduces the same stored chunk text.
    pub(crate) contextualize: crate::backend::ContextualizeMode,
    /// Which physical table `append_chat_message` / `list_chat_messages`
    /// / `delete_chat_history` / `search_chat_messages` read and write
    /// (DuckLake PR 8, Phase B). Unset (→ [`ChatBackend::Local`], the
    /// single-file backend's behaviour, byte-identical to before this PR)
    /// until [`Self::attach_chat_pg`] runs. A `OnceLock` (not a plain
    /// field) because — unlike the reranker/retrieval builders, which run
    /// before the indexer is handed out — the writer boot path only has
    /// an `Arc<Indexer>` (from `SingleFileStore::open`) by the time it
    /// knows whether to attach the chat Postgres connection, so the
    /// setter needs `&self`, not `self`.
    chat_backend: std::sync::OnceLock<ChatBackend>,
    /// Which physical table `capture_event` / `assign_event` /
    /// `list_events` / `list_inbox` read and write (DuckLake PR 9, Phase
    /// B). Unset (→ [`EventsBackend::Local`], the single-file backend's
    /// behaviour, byte-identical to before this PR) until
    /// [`Self::attach_events_pg`] runs. Mirrors [`Self::chat_backend`]
    /// exactly, including the `OnceLock` rationale.
    events_backend: std::sync::OnceLock<EventsBackend>,
    /// Lazy in-place upgrade for local event files created before the
    /// server-owned Evolve revision column existed.
    pub(crate) evolve_revision_column_ready: std::sync::OnceLock<()>,
    /// Which physical table [`crate::drafts`]'s held-write methods read
    /// and write. Unset (→ `DraftsBackend::Local`) until
    /// [`Self::attach_drafts_pg`] runs. Mirrors [`Self::events_backend`].
    drafts_backend: std::sync::OnceLock<crate::drafts::DraftsBackend>,
    /// Which physical table [`crate::crdt_history`]'s `list_snapshots` /
    /// `seed_snapshot_history` read and write (DuckLake PR 10, Phase B).
    /// Unset (→ [`CrdtPgBackend::Local`]) until [`Self::attach_crdt_pg`]
    /// runs. This is DELIBERATELY SEPARATE from
    /// [`escurel_crdt::DuckdbCrdtBackend`]'s own attach — that backend
    /// owns a different `Connection` (the live-session path holds its own
    /// clone), while `list_snapshots`/`seed_snapshot_history` read
    /// `crdt_snapshots` off THIS indexer's own connection, bypassing the
    /// `CrdtBackend` trait entirely. Both attach the SAME `catalog_dsn`
    /// under the SAME alias (`escurel_crdt::CRDT_PG_ALIAS`) at the same
    /// boot step, so they always agree on which physical table is "the"
    /// shared CRDT store.
    crdt_pg_backend: std::sync::OnceLock<CrdtPgBackend>,
    /// The legacy `type:` pages this tenant booted with (the hard cut), or `None`. While `Some`
    /// the tenant is QUARANTINED: it must not serve, but it must stay up so an operator can run
    /// `migrate_kind` against it (a boot that exits would make the migration unrunnable).
    pub(crate) kind_quarantine: std::sync::RwLock<Option<Vec<String>>>,
    /// Set when a rebuild truncated the index and has not finished (cancelled, or it failed after
    /// the truncate): the served index is partial and must never be published ([`Self::rebuild_incomplete`]).
    rebuild_incomplete: std::sync::atomic::AtomicBool,
    /// Pages the last boot-time rebuild skipped as unparsable: `(page_id, reason)`.
    skipped_pages: std::sync::RwLock<Vec<(String, String)>>,
    /// Serialises `migrate_kind` runs (see there).
    pub(crate) migration_lock: tokio::sync::Mutex<()>,
    /// How long one `rows` list/get query may run before it is interrupted (the single DuckDB
    /// connection is held for its duration, so an unbounded source query stalls every other read).
    pub(crate) rows_query_timeout: std::time::Duration,
    /// libpq `connect_timeout` applied to a network database source at ATTACH.
    pub(crate) sql_connect_timeout: std::time::Duration,
    /// Resolves a registered credential (a reference or an inline secret) and polices its target; the
    /// server installs it. `None` (a bare indexer, most tests) uses the stored value as it is.
    pub(crate) credential_resolver:
        std::sync::RwLock<Option<crate::credential_resolver::SharedResolver>>,
    /// Per-workspace `data/` directory used to resolve relative `data/...` directory-connector
    /// relations (e.g. `csv_dir` with `relation: data/suppliers.csv`) in Local mode.
    pub(crate) workspace_data_root: std::sync::RwLock<Option<std::path::PathBuf>>,
    /// Who may write a skill page (`ESCUREL_SKILL_ADMIN_GROUPS`); the server installs it.
    pub(crate) skill_write_policy: std::sync::RwLock<crate::skill_pages::SkillWritePolicy>,
    /// Lightweight atomic counters for ACL lookup/query instrumentation (P1-23).
    pub(crate) acl_metrics: crate::acl::AclQueryMetrics,
}

/// Which physical tables [`Indexer::list_snapshots`] /
/// [`Indexer::seed_snapshot_history`] read and write. Mirrors
/// [`ChatBackend`] / [`EventsBackend`] exactly — see
/// [`Indexer::crdt_pg_backend`]'s field doc for why this is a distinct
/// seam from [`escurel_crdt::DuckdbCrdtBackend`]'s own attach.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum CrdtPgBackend {
    /// The local per-tenant `crdt_snapshots` table.
    Local,
    /// The attached, read-write Postgres table shared by every replica.
    AttachedPostgres { alias: String },
}

/// One document chunk handed to the index write path (GH #216, Contextual
/// Retrieval Variant A).
///
/// `body` is the VERBATIM chunk text — it is what `blocks.body` stores, what
/// snippets are cut from and what `expand` displays, so provenance
/// (byte-spans back into the source) survives. `context` is the optional
/// structural situating prefix (`[<title> › <heading path> › p.<page>]`);
/// it is stored separately in `blocks.context` and concatenated with the
/// body only where retrieval looks: the dense embedding input
/// ([`Self::embed_text`]), the BM25 FTS index (which indexes both columns)
/// and the rerank passage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IndexChunk {
    /// Structural situating prefix, `None` for an uncontextualised chunk.
    pub context: Option<String>,
    /// Verbatim chunk text (display + provenance).
    pub body: String,
}

impl IndexChunk {
    /// A chunk with no situating context (legacy representation).
    pub fn plain(body: impl Into<String>) -> Self {
        Self {
            context: None,
            body: body.into(),
        }
    }

    /// A chunk with an optional situating context.
    pub fn contextualized(context: Option<String>, body: impl Into<String>) -> Self {
        Self {
            context,
            body: body.into(),
        }
    }

    /// The text the dense embedder sees: `"<context>\n<body>"` when a
    /// context is present, the bare body otherwise.
    #[must_use]
    pub fn embed_text(&self) -> std::borrow::Cow<'_, str> {
        match &self.context {
            Some(c) => std::borrow::Cow::Owned(format!("{c}\n{}", self.body)),
            None => std::borrow::Cow::Borrowed(self.body.as_str()),
        }
    }
}

/// Per-page progress event emitted by
/// [`Indexer::rebuild_with_progress`]. Borrowed so the callback
/// can receive a `&str` without forcing an allocation per page;
/// the MCP handlers serialize it into the response at the boundary.
#[derive(Debug)]
pub struct RebuildProgress<'a> {
    pub done: u64,
    pub total: u64,
    pub current_page: &'a str,
}

/// Two-way drift between canonical markdown and the DuckDB index.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct AuditDrift {
    /// Markdown files present on the LaneStore but absent from
    /// the `pages` table — typically a new file the indexer
    /// hasn't seen yet.
    pub markdown_not_in_duckdb: Vec<String>,

    /// Page rows in DuckDB whose backing markdown file has been
    /// removed from the LaneStore — typically a delete the
    /// indexer hasn't been told about.
    pub indexed_but_no_markdown: Vec<String>,
}

impl AuditDrift {
    #[must_use]
    pub fn is_clean(&self) -> bool {
        self.markdown_not_in_duckdb.is_empty() && self.indexed_but_no_markdown.is_empty()
    }
}

#[derive(Debug, Error)]
pub enum IndexerError {
    /// A write bound to a page revision found the page missing or changed.
    #[error("page `{page_id}` changed since the revision the caller saw")]
    RevisionChanged { page_id: String },

    /// A rebuild would have truncated a populated index against a corpus
    /// listing with nothing in it. The listing is proven complete by this
    /// point — `LaneStore::list` errors rather than reporting an unreachable
    /// store as empty — so this is the reachable-but-empty case, and it is
    /// still not a reason to erase `existing` pages.
    #[error(
        "refused: rebuilding from an empty corpus would erase {existing} indexed \
         pages. If the corpus is genuinely empty, clear the index explicitly."
    )]
    RefusedEmptyRebuild { existing: i64 },

    /// The tenant still holds pages that use the removed `type: skill|instance` page-kind key. It is
    /// refused (not served degraded) so a search or a read is never silently incomplete.
    #[error("{}", crate::migrate_kind::legacy_kind_message(tenant, pages))]
    LegacyKindPages { tenant: String, pages: Vec<String> },

    /// A rebuild found pages it cannot parse (no frontmatter at byte 0 because of a BOM or CRLF
    /// line ends, broken YAML, not UTF-8...). Refused BEFORE anything is truncated, with every
    /// offender named, because a rebuild that finds out half-way leaves an index that is part
    /// rebuilt and part empty.
    #[error(
        "refused: {} page(s) cannot be parsed, so the index was left untouched: {}",
        pages.len(),
        pages.iter().take(20).map(|(p, why)| format!("{p} ({why})")).collect::<Vec<_>>().join(", ")
    )]
    UnparsablePages { pages: Vec<(String, String)> },

    /// `migrate_kind(apply)` found pages with CRDT ops newer than their newest snapshot. The live
    /// document would no longer line up with a rewritten snapshot, so nothing is written.
    #[error(
        "refusing to migrate: {} page(s) have live CRDT ops newer than their newest snapshot \
         (close the sessions, or run `escurel admin compact-lanes` and retry): {}",
        pages.len(),
        pages.join(", ")
    )]
    KindMigrationRefused { pages: Vec<String> },

    /// A runner status report the index refuses (an id it cannot key a record by).
    #[error("invalid runner status: {0}")]
    InvalidRunnerStatus(String),

    /// A run's transcript is written once; this upload differs from the stored one.
    #[error("run `{run_id}` already has a different transcript (a transcript is written once)")]
    TranscriptExists { run_id: String },

    /// A transcript's run id must name exactly one key (no path syntax).
    #[error("`{0}` is not a usable run id for a transcript")]
    InvalidTranscriptRunId(String),

    #[error("duckdb error: {0}")]
    Duckdb(#[from] duckdb::Error),
    #[error("lane store error: {0}")]
    Store(#[from] escurel_storage::StoreError),
    #[error("markdown parse error: {0}")]
    Md(#[from] escurel_md::ParseError),
    #[error("invalid key: {0}")]
    Key(#[from] escurel_storage::KeyError),
    #[error("invalid utf-8 in markdown body for {page_id}")]
    NotUtf8 { page_id: String },
    #[error("a live page already exists at {page_id}")]
    PageExists { page_id: String },
    #[error("{page_id} is not archived; retract it with delete_page before purging")]
    NotArchived { page_id: String },
    #[error("serde_json error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("embedder error: {0}")]
    Embed(#[from] EmbedError),
    #[error(
        "embedder dim {got} does not match schema column dim {expected}; \
         the blocks.dense_vec column is hard-coded to {expected} (EmbeddingGemma default)"
    )]
    EmbedderDimMismatch { expected: usize, got: usize },
    #[error("invalid external source for attach: {reason}")]
    InvalidExternalSource { reason: &'static str },
    #[error("invalid chat list cursor: {0}")]
    InvalidCursor(String),
    /// A sql_view search-projection capture ran past its budget (#855).
    #[error(
        "the search projection of {view} was not refreshed: its source scan ran past the {secs}s \
         budget (ESCUREL_SQL_VIEW_CAPTURE_TIMEOUT_SECS) and was interrupted; the previous projection is kept"
    )]
    CaptureTimedOut { view: String, secs: u64 },
    #[error("crdt error: {0}")]
    Crdt(#[from] escurel_crdt::Error),
    #[error("seed io error at {path}: {source}")]
    SeedIo {
        path: String,
        #[source]
        source: std::io::Error,
    },
    /// A skill page outside the places that define a skill declaring an id another page declares.
    #[error("skill declared elsewhere: {reason}")]
    SkillDefinedElsewhere { reason: String },

    #[error("meta-skill protected: {reason}")]
    MetaSkillProtected { reason: String },
    #[error("transfer rejected: {0}")]
    Transfer(String),
    #[error("pack skill `{skill}` has no skill page in this tenant")]
    PackSkillMissing { skill: String },
    #[error("promotion_not_eligible: {reason}")]
    PromotionNotEligible { reason: String },
    #[error("event `{event_id}` does not exist")]
    EventNotFound { event_id: String },
    #[error(
        "event `{event_id}` is already assigned to `{existing}`; \
         refusing to reassign it to `{requested}`"
    )]
    EventAlreadyAssigned {
        event_id: String,
        existing: String,
        requested: String,
    },
    #[error("event `{event_id}` cannot be dismissed: {reason}")]
    EventDismissRefused { event_id: String, reason: String },
}

/// What a DuckDB→DuckDB merge does on a `page_id` already in the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OnCollision {
    /// Default: import only new `page_id`s, leave existing rows untouched
    /// (additive, idempotent — a re-run resumes cleanly).
    Skip,
    /// Delete the colliding instances in the target, then insert the source's.
    Replace,
    /// Abort the whole merge if any `page_id` collides (safest for a one-shot
    /// migration into a fresh tenant).
    Error,
}

/// Summary of a [`Indexer::merge_from_attached`] run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MergeReport {
    /// Instance pages in the attached source.
    pub source_pages: usize,
    /// Source `page_id`s that already existed in the target.
    pub collisions: usize,
}

impl Indexer {
    /// A connection of its own for a read that may be slow (#858).
    ///
    /// The tenant has ONE connection behind a mutex, and every tool queues on
    /// it. A read of the events or chat tables on a lake or attached-Postgres
    /// backend is a remote round-trip per catalog lookup (~1.4 s in the lab), so
    /// running it under the mutex stalls the whole tenant. A clone shares the
    /// database instance, so it sees every attach and every committed write; the
    /// mutex is held only for the clone. Writes keep using the shared connection
    /// under the lock, and they commit before releasing it, so a caller's next
    /// read sees what it just wrote.
    pub(crate) async fn read_conn(&self) -> Result<duckdb::Connection, IndexerError> {
        Ok(self.conn.lock().await.try_clone()?)
    }
}

impl Indexer {
    /// Set the wall-clock bound on ONE authored query's execution (#455).
    /// `Duration::ZERO` disables it.
    ///
    /// Interior mutability on purpose: the Indexer is shared behind an `Arc`,
    /// and this is an operator knob rather than a construction-time property.
    pub fn set_query_timeout(&self, timeout: std::time::Duration) {
        let ms = u64::try_from(timeout.as_millis()).unwrap_or(u64::MAX);
        self.query_timeout_ms
            .store(ms, std::sync::atomic::Ordering::Relaxed);
    }

    /// The capture lock of one view (see [`Self::projection_lock`]).
    pub(crate) fn projection_view_lock(&self, view: &str) -> std::sync::Arc<Mutex<()>> {
        let mut locks = self
            .projection_view_locks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        std::sync::Arc::clone(locks.entry(view.to_owned()).or_default())
    }

    /// Set the budget of one sql_view search-projection capture (#855).
    /// `Duration::ZERO` disables it.
    pub fn set_sql_view_capture_timeout(&self, timeout: std::time::Duration) {
        let ms = u64::try_from(timeout.as_millis()).unwrap_or(u64::MAX);
        self.sql_view_capture_timeout_ms
            .store(ms, std::sync::atomic::Ordering::Relaxed);
    }

    /// The current capture budget; `None` when disabled.
    #[must_use]
    pub fn sql_view_capture_timeout(&self) -> Option<std::time::Duration> {
        let ms = self
            .sql_view_capture_timeout_ms
            .load(std::sync::atomic::Ordering::Relaxed);
        (ms > 0).then(|| std::time::Duration::from_millis(ms))
    }

    /// The current per-query bound; `None` when disabled.
    #[must_use]
    pub fn query_timeout(&self) -> Option<std::time::Duration> {
        let ms = self
            .query_timeout_ms
            .load(std::sync::atomic::Ordering::Relaxed);
        (ms > 0).then(|| std::time::Duration::from_millis(ms))
    }

    /// Build a per-tenant indexer.
    ///
    /// # Errors
    ///
    /// Returns [`IndexerError::EmbedderDimMismatch`] when the
    /// supplied `embedder.dim()` does not match
    /// [`BLOCKS_DENSE_VEC_DIM`]. Mismatches are detected at
    /// construction time so we never end up writing a wrong-shape
    /// vector into a typed `FLOAT[768]` column.
    pub fn new(
        store: Arc<dyn LaneStore>,
        embedder: Arc<dyn Embedder>,
        conn: Connection,
        tenant: impl Into<String>,
    ) -> Result<Self, IndexerError> {
        if embedder.dim() != BLOCKS_DENSE_VEC_DIM {
            return Err(IndexerError::EmbedderDimMismatch {
                expected: BLOCKS_DENSE_VEC_DIM,
                got: embedder.dim(),
            });
        }
        // A connection opened without the migrator's session setup too.
        crate::schema::Migrator::ensure_utc_session(&conn)
            .map_err(|crate::schema::MigrationError::Duckdb(e)| IndexerError::Duckdb(e))?;
        Ok(Self {
            store,
            embedder,
            conn: Mutex::new(conn),
            write_lock: Mutex::new(()),
            gc_lock: Mutex::new(()),
            projection_lock: tokio::sync::RwLock::new(()),
            projection_view_locks: std::sync::Mutex::new(HashMap::new()),
            sql_view_capture_timeout_ms: AtomicU64::new(
                u64::try_from(crate::backend::SQL_VIEW_CAPTURE_TIMEOUT.as_millis())
                    .unwrap_or(u64::MAX),
            ),
            mutation_epoch: AtomicU64::new(0),
            fts_epoch: AtomicU64::new(u64::MAX),
            query_timeout_ms: AtomicU64::new(DEFAULT_QUERY_TIMEOUT_MS),
            tenant: tenant.into(),
            reranker: Arc::new(NoopReranker),
            retrieval: RetrievalConfig::disabled(),
            contextualize: crate::backend::ContextualizeMode::default(),
            chat_backend: std::sync::OnceLock::new(),
            events_backend: std::sync::OnceLock::new(),
            evolve_revision_column_ready: std::sync::OnceLock::new(),
            drafts_backend: std::sync::OnceLock::new(),
            crdt_pg_backend: std::sync::OnceLock::new(),
            kind_quarantine: std::sync::RwLock::new(None),
            rebuild_incomplete: std::sync::atomic::AtomicBool::new(false),
            skipped_pages: std::sync::RwLock::new(Vec::new()),
            migration_lock: tokio::sync::Mutex::new(()),
            rows_query_timeout: crate::backend::rows::ROWS_QUERY_TIMEOUT,
            sql_connect_timeout: crate::backend::SQL_CONNECT_TIMEOUT,
            credential_resolver: std::sync::RwLock::new(None),
            workspace_data_root: std::sync::RwLock::new(None),
            skill_write_policy: std::sync::RwLock::new(Default::default()),
            acl_metrics: crate::acl::AclQueryMetrics::default(),
        })
    }

    /// The chat backend this indexer is currently wired to —
    /// [`ChatBackend::Local`] until [`Self::attach_chat_pg`] has run.
    pub(crate) fn chat_backend(&self) -> ChatBackend {
        self.chat_backend
            .get()
            .cloned()
            .unwrap_or(ChatBackend::Local)
    }

    /// `true` once [`Self::attach_chat_pg`] has wired this indexer onto
    /// the shared chat Postgres table. `escurel-server`'s ducklake-reader
    /// dispatch gate (DuckLake PR 8) consults this to decide whether
    /// `append_message`/`list_messages` are servable on a reader — a
    /// reader boots with `crdt_backend: None` and no local write surface,
    /// but chat rows now live in a table every replica can reach, so
    /// those two tools stop being reader-unsupported exactly when this is
    /// `true`.
    #[must_use]
    pub fn has_shared_chat(&self) -> bool {
        matches!(
            self.chat_backend(),
            ChatBackend::AttachedPostgres { .. } | ChatBackend::AttachedLake { .. }
        )
    }

    /// Attach the shared chat Postgres table onto THIS indexer's own
    /// connection, read-write and idempotently (DuckLake PR 8, mirrors
    /// [`Self::attach_lake`]'s "attach on my own connection" shape), and
    /// point every subsequent `append_chat_message` / `list_chat_messages`
    /// / `delete_chat_history` / `search_chat_messages` call at it instead
    /// of the local `chat_messages` table. Idempotent to call twice (the
    /// underlying `ATTACH IF NOT EXISTS` / `CREATE TABLE IF NOT EXISTS`
    /// are); the server calls this once at boot for a ducklake writer OR
    /// reader, reusing `LakeConfig::catalog_dsn` — no separate chat config
    /// needed.
    ///
    /// # Errors
    ///
    /// See [`crate::snapshot::attach_chat_pg`].
    pub async fn attach_chat_pg(
        &self,
        catalog_dsn: &str,
    ) -> Result<(), crate::snapshot::SnapshotError> {
        {
            let conn = self.conn.lock().await;
            crate::snapshot::attach_chat_pg(&conn, catalog_dsn)?;
        }
        let _ = self.chat_backend.set(ChatBackend::AttachedPostgres {
            alias: crate::snapshot::CHAT_PG_ALIAS.to_owned(),
        });
        Ok(())
    }

    /// The drafts backend this indexer is currently wired to —
    /// `DraftsBackend::Local` until `attach_drafts_pg` has run. Mirrors
    /// [`Self::events_backend`].
    pub(crate) fn drafts_backend(&self) -> crate::drafts::DraftsBackend {
        self.drafts_backend
            .get()
            .cloned()
            .unwrap_or(crate::drafts::DraftsBackend::Local)
    }

    /// The events backend this indexer is currently wired to —
    /// [`EventsBackend::Local`] until [`Self::attach_events_pg`] has run.
    pub(crate) fn events_backend(&self) -> EventsBackend {
        self.events_backend
            .get()
            .cloned()
            .unwrap_or(EventsBackend::Local)
    }

    /// `true` once [`Self::attach_events_pg`] or
    /// [`Self::attach_events_lake`] has wired this indexer onto a shared
    /// events table. `escurel-server`'s ducklake-reader dispatch gate
    /// (DuckLake PR 9) consults this to decide whether
    /// `capture_event`/`assign_event`/`list_events`/`list_inbox`
    /// are servable on a reader — a reader boots with no local write
    /// surface, but event rows now live in a table every replica can
    /// reach, so those four tools stop being reader-unsupported exactly
    /// when this is `true`.
    #[must_use]
    pub fn has_shared_events(&self) -> bool {
        // BOTH shared variants, mirroring `has_shared_chat`: the lake
        // events table (`attach_events_lake`) is just as reachable from
        // every replica as the Postgres one, so a reader serves the
        // event tools for either. Matching only `AttachedPostgres` here
        // made a DuckLake-events reader wrongly reject
        // capture_event/assign_event/list_events/list_inbox.
        matches!(
            self.events_backend(),
            EventsBackend::AttachedPostgres { .. } | EventsBackend::AttachedLake { .. }
        )
    }

    /// Attach the shared events Postgres table onto THIS indexer's own
    /// connection, read-write and idempotently (DuckLake PR 9, mirrors
    /// [`Self::attach_chat_pg`] exactly), and point every subsequent
    /// `capture_event` / `assign_event` / `list_events` / `list_inbox`
    /// call at it instead of the local `events` table. Idempotent to
    /// call twice; the server calls this once at boot for a ducklake
    /// writer OR reader, reusing `LakeConfig::catalog_dsn` — no separate
    /// events config needed.
    ///
    /// # Errors
    ///
    /// See [`crate::snapshot::attach_events_pg`].
    pub async fn attach_events_pg(
        &self,
        catalog_dsn: &str,
    ) -> Result<(), crate::snapshot::SnapshotError> {
        {
            let conn = self.conn.lock().await;
            crate::snapshot::attach_events_pg(&conn, catalog_dsn)?;
        }
        let _ = self.events_backend.set(EventsBackend::AttachedPostgres {
            alias: crate::snapshot::EVENTS_PG_ALIAS.to_owned(),
        });
        Ok(())
    }

    /// As [`Self::attach_events_pg`], for drafts. Called at the same
    /// boot point and driven by the same backend selector — a
    /// deployment whose events are shared but whose drafts are not
    /// would lose its review queue on the next rollout, which is the
    /// one failure this surface exists to prevent.
    ///
    /// # Errors
    ///
    /// See [`crate::snapshot::attach_drafts_pg`].
    pub async fn attach_drafts_pg(
        &self,
        catalog_dsn: &str,
    ) -> Result<(), crate::snapshot::SnapshotError> {
        {
            let conn = self.conn.lock().await;
            crate::snapshot::attach_drafts_pg(&conn, catalog_dsn)?;
        }
        let _ = self
            .drafts_backend
            .set(crate::drafts::DraftsBackend::AttachedPostgres {
                alias: crate::snapshot::DRAFTS_PG_ALIAS.to_owned(),
            });
        Ok(())
    }

    /// As [`Self::attach_events_lake`], for drafts.
    ///
    /// # Errors
    ///
    /// See [`crate::snapshot::attach_drafts_lake`].
    pub async fn attach_drafts_lake(
        &self,
        cfg: &crate::snapshot::LakeConfig,
    ) -> Result<(), crate::snapshot::SnapshotError> {
        {
            let conn = self.conn.lock().await;
            crate::snapshot::attach_drafts_lake(&conn, cfg)?;
        }
        let _ = self
            .drafts_backend
            .set(crate::drafts::DraftsBackend::AttachedLake {
                alias: crate::snapshot::APPEND_LAKE_ALIAS.to_owned(),
            });
        Ok(())
    }

    /// Point chat at a read-write table in the LAKE instead of the
    /// catalog's Postgres — same surface, payload on the object store.
    /// A SECOND attach of the lake under its own alias, so a reader's
    /// `READ_ONLY` corpus attach is untouched (spike S3).
    pub async fn attach_chat_lake(
        &self,
        cfg: &crate::snapshot::LakeConfig,
    ) -> Result<(), crate::snapshot::SnapshotError> {
        {
            let conn = self.conn.lock().await;
            crate::snapshot::attach_chat_lake(&conn, cfg)?;
        }
        let _ = self.chat_backend.set(ChatBackend::AttachedLake {
            alias: crate::snapshot::APPEND_LAKE_ALIAS.to_owned(),
        });
        Ok(())
    }

    /// As [`Self::attach_chat_lake`], for events.
    pub async fn attach_events_lake(
        &self,
        cfg: &crate::snapshot::LakeConfig,
    ) -> Result<(), crate::snapshot::SnapshotError> {
        {
            let conn = self.conn.lock().await;
            crate::snapshot::attach_events_lake(&conn, cfg)?;
        }
        let _ = self.events_backend.set(EventsBackend::AttachedLake {
            alias: crate::snapshot::APPEND_LAKE_ALIAS.to_owned(),
        });
        Ok(())
    }

    /// Compact whichever append-shaped lake tables this indexer has
    /// attached, collapsing one-Parquet-file-per-append back to one file
    /// per table. No-op when neither surface is lake-backed.
    ///
    /// **This does not free anything on its own.** `CREATE OR REPLACE`
    /// writes the consolidated file, but the superseded ones stay
    /// referenced by older snapshots — `gc_lake_snapshots` is what removes
    /// them from the object store. Measured end-to-end: 40 files -> 41
    /// after compaction -> 1 after GC. Callers must run the pair; the
    /// publish task does.
    ///
    /// Runs under the write lock: `CREATE OR REPLACE TABLE` republishes
    /// the whole table, and interleaving it with an append would race.
    pub async fn compact_append_lake(&self) -> Result<(), crate::snapshot::SnapshotError> {
        if !matches!(self.chat_backend(), ChatBackend::AttachedLake { .. })
            && !matches!(self.events_backend(), EventsBackend::AttachedLake { .. })
        {
            return Ok(());
        }
        let _guard = self.write_guard().await;
        let conn = self.conn.lock().await;
        crate::snapshot::compact_append_tables(&conn)
    }

    /// As [`Self::compact_append_lake`], but rewrites only the tables that have at least `min_files` data
    /// files (see [`crate::snapshot::compact_append_tables_if_needed`]): an idle publish tick then uploads
    /// nothing. Returns the tables that were rewritten.
    pub async fn compact_append_lake_if(
        &self,
        min_files: u32,
    ) -> Result<Vec<&'static str>, crate::snapshot::SnapshotError> {
        if !matches!(self.chat_backend(), ChatBackend::AttachedLake { .. })
            && !matches!(self.events_backend(), EventsBackend::AttachedLake { .. })
        {
            return Ok(Vec::new());
        }
        let _guard = self.write_guard().await;
        let conn = self.conn.lock().await;
        crate::snapshot::compact_append_tables_if_needed(&conn, min_files)
    }

    /// The CRDT-pg backend `list_snapshots`/`seed_snapshot_history`
    /// currently read/write — [`CrdtPgBackend::Local`] until
    /// [`Self::attach_crdt_pg`] has run.
    pub(crate) fn crdt_pg_backend(&self) -> CrdtPgBackend {
        self.crdt_pg_backend
            .get()
            .cloned()
            .unwrap_or(CrdtPgBackend::Local)
    }

    /// `true` once [`Self::attach_crdt_pg`] has wired this indexer onto
    /// the shared CRDT Postgres tables (DuckLake PR 10). `escurel-server`'s
    /// ducklake-reader dispatch gate consults this to decide whether
    /// `open_session`/`apply_op`/`close_session`/`list_snapshots` are
    /// servable on a reader — a reader boots with no local CRDT write
    /// surface, but op/snapshot rows now live in a table every replica can
    /// reach, so those four tools stop being reader-unsupported exactly
    /// when this is `true`.
    #[must_use]
    pub fn has_shared_crdt(&self) -> bool {
        matches!(
            self.crdt_pg_backend(),
            CrdtPgBackend::AttachedPostgres { .. }
        )
    }

    /// Attach the shared CRDT Postgres tables onto THIS indexer's own
    /// connection, read-write and idempotently (DuckLake PR 10, mirrors
    /// [`Self::attach_chat_pg`]/[`Self::attach_events_pg`] exactly), and
    /// point [`crate::crdt_history::Indexer::list_snapshots`] /
    /// `seed_snapshot_history` at them instead of the local
    /// `crdt_snapshots` table. Idempotent to call twice; the server calls
    /// this once at boot for a ducklake writer OR reader, reusing
    /// `LakeConfig::catalog_dsn` — no separate CRDT config needed. Does
    /// NOT attach [`escurel_crdt::DuckdbCrdtBackend`]'s own connection —
    /// that is a separate attach the server boot code runs on the
    /// session-actor connection (see the field doc on
    /// [`Self::crdt_pg_backend`] for why the two are independent).
    ///
    /// # Errors
    ///
    /// See [`escurel_crdt::attach_crdt_pg`].
    pub async fn attach_crdt_pg(
        &self,
        catalog_dsn: &str,
    ) -> Result<(), crate::snapshot::SnapshotError> {
        {
            let conn = self.conn.lock().await;
            escurel_crdt::attach_crdt_pg(&conn, catalog_dsn)?;
        }
        let _ = self.crdt_pg_backend.set(CrdtPgBackend::AttachedPostgres {
            alias: escurel_crdt::CRDT_PG_ALIAS.to_owned(),
        });
        Ok(())
    }

    /// Attach a second-stage reranker and its [`RetrievalConfig`].
    /// Without this the indexer reranks with [`NoopReranker`] and the
    /// rerank stage is disabled (today's first-stage-only behaviour).
    /// The server calls this when the `[retrieval]` config enables
    /// rerank and a concrete cross-encoder has loaded.
    #[must_use]
    pub fn with_reranker(
        mut self,
        reranker: Arc<dyn Reranker>,
        retrieval: RetrievalConfig,
    ) -> Self {
        self.reranker = reranker;
        self.retrieval = retrieval;
        self
    }

    /// Set the [`RetrievalConfig`] directly, keeping the current reranker
    /// ([`NoopReranker`] unless [`Self::with_reranker`] was used). Lets the
    /// server enable Matryoshka two-pass vector search without a reranker.
    #[must_use]
    pub fn with_retrieval(mut self, retrieval: RetrievalConfig) -> Self {
        self.retrieval = retrieval;
        self
    }

    /// Whether the post-fusion rerank stage runs.
    #[must_use]
    pub fn rerank_enabled(&self) -> bool {
        self.retrieval.rerank_enabled()
    }

    /// First-stage candidate-pool size for caller `k`: the larger
    /// rerank pool when rerank is on, else `k` unchanged. The search
    /// dispatcher fetches this many fused candidates, reranks them, then
    /// truncates back to `k`.
    #[must_use]
    pub fn rerank_candidate_pool(&self, k: usize) -> usize {
        if self.retrieval.rerank_enabled() {
            k.max(self.retrieval.rerank_candidates())
        } else {
            k
        }
    }

    /// Set the document contextual-retrieval mode (GH #216, Variant A).
    /// Builder style; defaults to [`crate::backend::ContextualizeMode::Structural`].
    #[must_use]
    pub fn with_contextualize(mut self, mode: crate::backend::ContextualizeMode) -> Self {
        self.contextualize = mode;
        self
    }

    /// Install the operator's credential resolver (secret references, attach-target policy).
    pub fn set_credential_resolver(&self, resolver: crate::credential_resolver::SharedResolver) {
        *self
            .credential_resolver
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(resolver);
    }

    pub(crate) fn credential_resolver(&self) -> Option<crate::credential_resolver::SharedResolver> {
        self.credential_resolver
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Configure the per-workspace `data/` root used to resolve relative `data/...`
    /// directory-connector relations (e.g. `data/suppliers.csv`) cleanly across OSes.
    pub fn set_workspace_data_root(&self, root: std::path::PathBuf) {
        *self
            .workspace_data_root
            .write()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(root);
    }

    pub(crate) fn workspace_data_root(&self) -> Option<std::path::PathBuf> {
        self.workspace_data_root
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone()
    }

    /// Bound one `instances: rows` source query (default [`crate::backend::rows::ROWS_QUERY_TIMEOUT`]).
    #[must_use]
    pub fn with_rows_query_timeout(mut self, timeout: std::time::Duration) -> Self {
        self.rows_query_timeout = timeout;
        self
    }

    /// Bound how long attaching a network database source may spend CONNECTING (libpq
    /// `connect_timeout`; default 5 s). A black-holed host would otherwise hold the single index
    /// connection for as long as the OS TCP timeout, and DuckDB's interrupt cannot cancel it.
    #[must_use]
    pub fn with_sql_connect_timeout(mut self, timeout: std::time::Duration) -> Self {
        self.sql_connect_timeout = timeout;
        self
    }

    /// The document contextual-retrieval mode this indexer applies.
    #[must_use]
    pub fn contextualize_mode(&self) -> crate::backend::ContextualizeMode {
        self.contextualize
    }

    /// Tenant id this indexer was bound to at construction.
    #[must_use]
    pub fn tenant(&self) -> &str {
        &self.tenant
    }

    /// Current value of the dirty counter — bumped once per committed
    /// index mutation. The DuckLake publish loop records the epoch it
    /// published and skips the next publish when this still matches
    /// (see the field doc on `mutation_epoch`).
    #[must_use]
    pub fn mutation_epoch(&self) -> u64 {
        self.mutation_epoch.load(Ordering::Acquire)
    }

    /// Bump the dirty counter after a committed mutation. Call at the
    /// tail of every write path that changed `pages`/`links`/`blocks`
    /// (AFTER the transaction committed — a rolled-back write must not
    /// dirty the epoch).
    pub(crate) fn bump_mutation_epoch(&self) {
        self.mutation_epoch.fetch_add(1, Ordering::Release);
    }

    /// Attach a DuckLake onto THIS indexer's own connection, read-write
    /// and idempotently (`ATTACH IF NOT EXISTS`, DuckLake PR 6). Lets a
    /// writer boot with the lake already attached so a later publish
    /// (`crate::snapshot::publish_lake`) — or a future admin publish
    /// tool — never pays a fresh `ATTACH` round-trip. `conn`'s field
    /// visibility is `pub(crate)`, so this method is the only way a
    /// caller outside `escurel-index` can reach the live connection for
    /// an attach.
    ///
    /// # Errors
    ///
    /// See [`crate::snapshot::attach_lake`].
    pub async fn attach_lake(
        &self,
        cfg: &crate::snapshot::LakeConfig,
    ) -> Result<(), crate::snapshot::SnapshotError> {
        let conn = self.conn.lock().await;
        crate::snapshot::attach_lake(&conn, cfg, false)
    }

    /// Synchronously publish exactly `page_id`'s rows into the lake, so
    /// a caller (`update_page` and friends) can hold `ok:true` until the
    /// write is durable in the lake too, not just in the local DuckDB
    /// `SingleFileStore::Always` wipes on every writer boot. See
    /// [`crate::snapshot::publish_page_sync`] for what "exactly this
    /// page's rows" covers and why it's cheap enough to call per write.
    ///
    /// Takes [`Self::write_guard`] for the duration — the same lock
    /// `publish_lake` holds across a full publish — so this can't
    /// interleave with a concurrent full publish or another page's
    /// scoped publish racing the same lake tables.
    ///
    /// # Errors
    ///
    /// See [`crate::snapshot::publish_page_sync`].
    pub async fn publish_page_sync(
        &self,
        cfg: &crate::snapshot::LakeConfig,
        page_id: &str,
    ) -> Result<(), crate::snapshot::SnapshotError> {
        let _write = self.write_guard().await;
        let mut conn = self.conn.lock().await;
        crate::snapshot::publish_page_sync(&mut conn, cfg, page_id, &self.embedder.model_id())
    }

    /// Take the per-tenant write lock — the same lock
    /// [`Self::update_page`] serialises writers through. `publish_lake`
    /// holds it across the whole publish so a snapshot can't interleave
    /// with an in-flight ingest's embed→write sequence.
    pub(crate) async fn write_guard(&self) -> tokio::sync::MutexGuard<'_, ()> {
        self.write_lock.lock().await
    }

    /// The canonical markdown [`LaneStore`] this indexer reads/writes.
    /// Cloned `Arc` handle for admin lane-introspection tools that need
    /// raw access to stored bytes.
    #[must_use]
    pub fn lane_store(&self) -> Arc<dyn LaneStore> {
        Arc::clone(&self.store)
    }

    /// Upsert the page identified by `page_id` from the markdown
    /// `content` blob, inside a single DuckDB transaction.
    ///
    /// `page_id` is the caller's stable handle for this page —
    /// during bootstrap we use the markdown file's relative path
    /// within the tenant (e.g. `markdown/skills/customer.md`).
    /// ULID + slug semantics arrive in a later PR.
    ///
    /// Records no principal. Use [`Self::update_page_as`] from any path that
    /// knows the verified caller — every gateway write does.
    /// Return `true` when `page_id` is already indexed in DuckDB with the exact
    /// same `body_hash` as `content` (used by the local folder watcher to skip
    /// redundant self-writes after an MCP or CLI `page update`).
    pub async fn page_content_matches_index(&self, page_id: &str, content: &str) -> bool {
        let expected = hash_body(content);
        let conn = self.conn.lock().await;
        conn.query_row(
            "SELECT body_hash FROM pages WHERE page_id = ?",
            params![page_id],
            |row| row.get::<_, String>(0),
        )
        .ok()
        .as_deref()
            == Some(expected.as_str())
    }

    pub async fn update_page(&self, page_id: &str, content: &str) -> Result<(), IndexerError> {
        self.update_page_as(page_id, content, None).await
    }

    /// [`Self::update_page`], recording `last_written_by` as the page's most
    /// recent writer (escurel#357 / CR-6).
    ///
    /// `principal` is the subject the **gateway verified**, never a value the
    /// caller supplied — that is the entire point of the column, and the
    /// reason this is a separate parameter rather than a frontmatter key: a
    /// key inside `content` would be the caller's to write.
    ///
    /// `None` means "this path does not know the writer" and preserves
    /// whatever is already recorded (see `materialise::upsert_page_row`); it
    /// does not clear the column.
    pub async fn update_page_as(
        &self,
        page_id: &str,
        content: &str,
        principal: Option<&str>,
    ) -> Result<(), IndexerError> {
        let place = Place::Judged { moving_from: None };
        self.write_page_bytes(page_id, content, principal, place)
            .await
    }

    /// The write of [`Self::update_page_as`], lane included. `place` says whether the
    /// skill-place rule is asked, under the write lock, so that no other write can come between
    /// the answer and the commit.
    pub(crate) async fn write_page_bytes(
        &self,
        page_id: &str,
        content: &str,
        principal: Option<&str>,
        place: Place<'_>,
    ) -> Result<(), IndexerError> {
        {
            let _write = self.write_lock.lock().await;
            if let Place::Judged { moving_from } = place {
                self.check_skill_place(page_id, content, moving_from)
                    .await?;
            }
            self.update_page_locked(page_id, content, principal, true)
                .await?;
        }
        // A sql_view skill page's `search_text` keys its instances' search
        // projections: re-capture them, or the SQL lane goes silently empty for
        // the skill until a rebuild. Best-effort (logged per view).
        if let Some(skill) = sql_view_skill_id(content) {
            self.refresh_search_projections_for_skill(&skill).await?;
        }
        Ok(())
    }

    /// Re-index `page_id` from the bytes the lane holds, when the index does
    /// not reflect them. Returns `true` when it re-indexed, `false` when the
    /// index already matches the lane or the lane has no such page.
    ///
    /// For a writer that finds its write already in the lane (a retry after
    /// the process died, or the index step failed, between the lane write and
    /// the index transaction): the lane is canonical, so the index is brought
    /// up to it without writing the lane again. The comparison and the
    /// re-index run under the write lock, so a concurrent write cannot slip
    /// between reading the lane and indexing what was read.
    pub async fn reindex_if_stale(
        &self,
        page_id: &str,
        principal: Option<&str>,
    ) -> Result<bool, IndexerError> {
        let content = {
            let _write = self.write_lock.lock().await;
            let Some(content) = self.read_page_markdown(page_id).await? else {
                return Ok(false);
            };
            let indexed: Option<String> = {
                let conn = self.conn.lock().await;
                conn.query_row(
                    "SELECT body_hash FROM pages WHERE page_id = ?",
                    params![page_id],
                    |row| row.get(0),
                )
                .ok()
            };
            if indexed.as_deref() == Some(hash_body(&content).as_str()) {
                return Ok(false);
            }
            self.update_page_locked(page_id, &content, principal, false)
                .await?;
            content
        };
        // As in `update_page_as`: a sql_view skill page keys its instances'
        // search projections, refreshed outside the write lock.
        if let Some(skill) = sql_view_skill_id(&content) {
            self.refresh_search_projections_for_skill(&skill).await?;
        }
        Ok(true)
    }

    /// The first half of [`Self::update_page_as`]: the meta-skill guard, parse
    /// and embedding of `content`, with nothing written. For a caller that has
    /// to do something between the checks and the write, without holding a
    /// lock (the remote store mirror). [`Self::apply_prepared`] is the second
    /// half.
    ///
    /// # Errors
    ///
    /// As [`Self::update_page_as`] before its lane write.
    pub async fn prepare_page(
        &self,
        page_id: &str,
        content: &str,
    ) -> Result<PreparedPage, IndexerError> {
        let _write = self.write_lock.lock().await;
        // Asked again by `apply_prepared`; here it spares a caller work that cannot land.
        self.check_skill_place(page_id, content, None).await?;
        self.prepare_locked(page_id, content).await
    }

    /// The second half of [`Self::update_page_as`]: the lane write, the index
    /// transaction and the search-projection refresh, for a page that
    /// [`Self::prepare_page`] prepared.
    ///
    /// # Errors
    ///
    /// As [`Self::update_page_as`] from its lane write on.
    pub async fn apply_prepared(
        &self,
        prepared: &PreparedPage,
        principal: Option<&str>,
    ) -> Result<(), IndexerError> {
        {
            let _write = self.write_lock.lock().await;
            self.check_skill_place(&prepared.page_id, &prepared.content, None)
                .await?;
            self.apply_locked(prepared, principal, true).await?;
        }
        if let Some(skill) = sql_view_skill_id(&prepared.content) {
            self.refresh_search_projections_for_skill(&skill).await?;
        }
        Ok(())
    }

    /// [`Self::update_page_as`] with the lane write switchable.
    ///
    /// `write_lane = false` is for a caller that has just READ `content` from the lane (a rebuild): the
    /// lane already holds exactly these bytes, so writing them back changes nothing but costs one store
    /// write per page (on a Google Drive lane ~1.5 s each) and turns a transient store error into a
    /// failed boot. Everything else (meta-skill guard, parse, embed, the index transaction, the mutation
    /// epoch) is identical.
    pub(crate) async fn update_page_inner(
        &self,
        page_id: &str,
        content: &str,
        principal: Option<&str>,
        write_lane: bool,
    ) -> Result<(), IndexerError> {
        // Serialise the whole embed → write sequence through the
        // dedicated write lock (NOT the connection mutex) so two
        // concurrent writers can't commit out of order. Held for the
        // duration of this call; the embed below runs while readers
        // keep free access to `conn`.
        let _write = self.write_lock.lock().await;
        self.update_page_locked(page_id, content, principal, write_lane)
            .await
    }

    /// The body of [`Self::update_page_inner`]. The caller holds `write_lock`.
    ///
    /// Order: meta-skill guard, parse, derive the row values, embed, THEN the
    /// lane write, then the index transaction. Everything that can refuse the
    /// content or fail on a remote service runs before the lane changes, so a
    /// failure there leaves the lane and the index at the previous version. A
    /// failure after the lane write (the index transaction, or the process
    /// dying) leaves the lane ahead of the index; a retry repairs it through
    /// [`Self::reindex_if_stale`] or a rebuild, both of which read the lane.
    async fn update_page_locked(
        &self,
        page_id: &str,
        content: &str,
        principal: Option<&str>,
        write_lane: bool,
    ) -> Result<(), IndexerError> {
        let prepared = self.prepare_locked(page_id, content).await?;
        self.apply_locked(&prepared, principal, write_lane).await
    }

    /// Everything of a page write that can refuse the content or fail on a
    /// remote service, and nothing that changes state: the meta-skill guard,
    /// parse, the derived row values, the embedding. The caller holds
    /// `write_lock`.
    async fn prepare_locked(
        &self,
        page_id: &str,
        content: &str,
    ) -> Result<PreparedPage, IndexerError> {
        // The mandatory `escurel` meta-skill is protected: a write that
        // drops its skill identity or one of its established sections is
        // rejected (operators may append, never remove). See
        // `docs/contract/agent-interface.md` locked decision 3. The
        // baseline is whatever the meta-skill currently carries — empty
        // on first write, so the initial shape (canonical or a tenant's
        // own) is free.
        if crate::meta_skill::is_meta_skill_page(page_id) {
            let existing_body: Option<String> = {
                let conn = self.conn.lock().await;
                conn.query_row(
                    "SELECT body FROM blocks WHERE page_id = ?",
                    params![page_id],
                    |row| row.get(0),
                )
                .ok()
            };
            let existing_sections = existing_body
                .as_deref()
                .map(crate::meta_skill::section_headers)
                .unwrap_or_default();
            if let Some(reason) =
                crate::meta_skill::meta_skill_violation(content, &existing_sections)
            {
                return Err(IndexerError::MetaSkillProtected { reason });
            }
        }
        let parsed = parse(content)?;

        let frontmatter_json = mapping_to_json(&parsed.frontmatter.fields)?;
        let body_hash = hash_body(content);
        let page_kind_str = match parsed.frontmatter.page_kind {
            PageKind::Skill => "skill",
            PageKind::Instance => "instance",
        };
        let skill = parsed
            .frontmatter
            .fields
            .get("skill")
            .and_then(escurel_md::YamlValue::as_str)
            .or_else(|| {
                // Skill pages declare themselves via `id:`, not `skill:`.
                parsed
                    .frontmatter
                    .fields
                    .get("id")
                    .and_then(escurel_md::YamlValue::as_str)
            })
            .unwrap_or("")
            .to_owned();
        let at_ts = parsed
            .frontmatter
            .fields
            .get("at")
            .and_then(escurel_md::YamlValue::as_str)
            .map(str::to_owned);
        // Mirror frontmatter `scenario:` into the column. NULL (absent)
        // = the shared base timeline; a value marks a what-if overlay.
        let scenario =
            crate::skill_pages::scenario_of(&parsed.frontmatter.fields).map(str::to_owned);
        // `slug` is the wikilink-target id (e.g. `acme-corp`). Wikilinks
        // `[[customer::acme-corp]]` resolve via `WHERE skill = ? AND
        // slug = ?`. Skill pages declare it via the same `id:` field.
        let slug = parsed
            .frontmatter
            .fields
            .get("id")
            .and_then(escurel_md::YamlValue::as_str)
            .map(str::to_owned);
        let body_text = parsed.body.to_owned();
        let wikilinks = parse_wikilinks(&body_text);
        // Typed links also live in frontmatter (e.g. `about:`,
        // `derived_from:`, `primary_sponsor:`). Index those too so the
        // graph reflects relationships an instance declares in its
        // frontmatter, not only in its body.
        let fm_wikilinks = frontmatter_wikilinks(&parsed.frontmatter.fields);

        // Embed WITHOUT holding the connection mutex. Out-of-order
        // commits — the original hazard a codex review of M2.1 caught,
        // where a slow embed finishes second and overwrites newer
        // content — are prevented by `write_lock` (held by the caller of
        // this fn), which serialises writers through the whole
        // embed → write sequence. Keeping `conn` free during the
        // (potentially network-bound) embed means concurrent reads
        // (search / list) are no longer blocked. This matches the
        // spec's per-tenant write-RwLock model
        // (`docs/spec/platform.md §Concurrency`). See
        // `docs/notes/discovered/2026-05-24-update-page-embed-order.md`.
        let embeddings = self.embedder.embed(&[body_text.as_str()]).await?;
        let dense_vec = embeddings.into_iter().next().ok_or_else(|| {
            IndexerError::Embed(EmbedError::Backend(
                "embedder returned no vectors for a single-text batch".to_owned(),
            ))
        })?;
        if dense_vec.len() != BLOCKS_DENSE_VEC_DIM {
            return Err(IndexerError::EmbedderDimMismatch {
                expected: BLOCKS_DENSE_VEC_DIM,
                got: dense_vec.len(),
            });
        }

        Ok(PreparedPage {
            page_id: page_id.to_owned(),
            content: content.to_owned(),
            frontmatter_json,
            body_hash,
            page_kind_str,
            skill,
            at_ts,
            scenario,
            slug,
            body_text,
            wikilinks,
            fm_wikilinks,
            dense_vec,
        })
    }

    /// The state-changing half of a page write: the lane write (when
    /// `write_lane`), then the index transaction. The caller holds
    /// `write_lock`.
    async fn apply_locked(
        &self,
        prepared: &PreparedPage,
        principal: Option<&str>,
        write_lane: bool,
    ) -> Result<(), IndexerError> {
        let PreparedPage {
            page_id,
            content,
            frontmatter_json,
            body_hash,
            page_kind_str,
            skill,
            at_ts,
            scenario,
            slug,
            body_text,
            wikilinks,
            fm_wikilinks,
            dense_vec,
        } = prepared;
        let (page_id, content, page_kind_str) =
            (page_id.as_str(), content.as_str(), *page_kind_str);
        // Persist the canonical markdown to the LaneStore BEFORE indexing,
        // and only after everything that can refuse the content (parse, the
        // frontmatter conversion, the embed) has succeeded. The lane is the
        // source of truth `rebuild`/`audit` read: writing it first (canonical)
        // and the index second (derived) keeps the index rebuildable. Writing
        // it before the embed let an embedding failure leave the lane at the
        // new text and the index at the old one, which no retry repaired.
        // `page_id` is the lane key (`markdown/<relpath>`), as `seed_from_dir`
        // and `ensure_system_skills` already rely on.
        if write_lane {
            let key = Key::new(self.tenant.as_str(), page_id.to_owned())?;
            self.store
                .write(&key, Bytes::from(content.to_owned()))
                .await?;
        }

        // Take the connection mutex only for the transaction.
        let mut conn = self.conn.lock().await;
        let tx = conn.transaction()?;

        crate::materialise::upsert_page_row(
            &tx,
            page_id,
            slug.as_deref(),
            skill,
            page_kind_str,
            frontmatter_json,
            body_hash,
            at_ts.as_deref(),
            scenario.as_deref(),
            principal,
        )?;

        // links: full refresh for this src page.
        tx.execute("DELETE FROM links WHERE src_page = ?", params![page_id])?;
        // Frontmatter-sourced links carry the originating field in
        // `src_field` (e.g. `frontmatter.motivated_by`). Insert them BEFORE
        // body links so `INSERT OR IGNORE` lets the typed provenance relation
        // win the PK row when the body also mentions the same target.
        for (field, wl) in fm_wikilinks {
            let link_skill = wl.skill.as_deref().unwrap_or("");
            let dst_page = wl.id.as_deref().unwrap_or("");
            if dst_page.is_empty() {
                continue;
            }
            let src_field = format!("frontmatter.{field}");
            tx.execute(
                "INSERT OR IGNORE INTO links \
                 (src_page, src_anchor, src_field, dst_page, dst_anchor, link_skill, link_version) \
                 VALUES (?, '', ?, ?, ?, ?, ?)",
                params![
                    page_id,
                    src_field,
                    dst_page,
                    wl.anchor.as_deref().unwrap_or(""),
                    link_skill,
                    wl.version.as_deref(),
                ],
            )?;
        }
        // Body wikilinks are untyped mentions (`src_field = NULL`). Any edge
        // already inserted from frontmatter keeps its typed relation.
        for wl in wikilinks {
            let link_skill = wl.skill.as_deref().unwrap_or("");
            let dst_page = wl.id.as_deref().unwrap_or("");
            if dst_page.is_empty() {
                continue;
            }
            tx.execute(
                "INSERT OR IGNORE INTO links \
                 (src_page, src_anchor, src_field, dst_page, dst_anchor, link_skill, link_version) \
                 VALUES (?, '', NULL, ?, ?, ?, ?)",
                params![
                    page_id,
                    dst_page,
                    wl.anchor.as_deref().unwrap_or(""),
                    link_skill,
                    wl.version.as_deref(),
                ],
            )?;
        }

        // blocks: single block per page for now (whole body).
        // Block-anchor splitting lands in a later M2 PR.
        crate::materialise::replace_blocks(
            &tx,
            page_id,
            skill,
            page_kind_str,
            at_ts.as_deref(),
            scenario.as_deref(),
            &[crate::materialise::BlockRow {
                anchor: "blk-0".to_owned(),
                ordinal: 0,
                body: body_text,
                context: None,
                dense_vec: crate::materialise::DenseVecLiteral::from_embedding(dense_vec),
            }],
        )?;

        tx.commit()?;
        self.bump_mutation_epoch();
        Ok(())
    }

    /// The canonical markdown for `page_id` from the LaneStore (frontmatter +
    /// body, as authored), or `None` when no such page exists.
    ///
    /// Distinct from [`Self::expand`], which reconstructs a projected view;
    /// this returns the raw blob the write guards (`may_write_page`,
    /// `backend_read_only_rejection`, `layer_read_only_rejection`) parse — so
    /// a caller with no new draft (e.g. `delete_page`) can run those gates
    /// against what is actually stored.
    pub async fn read_page_markdown(&self, page_id: &str) -> Result<Option<String>, IndexerError> {
        let key = Key::new(self.tenant.as_str(), page_id.to_owned())?;
        match self.store.read(&key).await {
            Ok(bytes) => {
                let s = std::str::from_utf8(&bytes)
                    .map_err(|_| IndexerError::NotUtf8 {
                        page_id: page_id.to_owned(),
                    })?
                    .to_owned();
                Ok(Some(s))
            }
            Err(escurel_storage::StoreError::NotFound(_)) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    /// Soft-delete (archive) the page `page_id` (#300).
    ///
    /// Retracts the page from discovery — drops its `pages`/`blocks` rows and
    /// its OWN outbound `links` edges (`src_page`, symmetric with the
    /// `update_page` link refresh) — while KEEPING the canonical markdown in
    /// the LaneStore as the audit record, re-stamped `archived: true`. The
    /// marker makes a from-scratch rebuild/seed skip the page (the retraction
    /// survives a rebuild) and makes the delete reversible (clear the flag, or
    /// re-`update_page` the id).
    ///
    /// Inbound edges (other live pages linking to this one) are left intact:
    /// they belong to those pages' content and a rebuild would recreate them,
    /// so removing them here would only diverge the index from the source
    /// until the next rebuild. They become ordinary dangling wikilinks that
    /// `validate` surfaces; the retracted page itself no longer resolves.
    ///
    /// Returns `true` when a page was archived, `false` when `page_id` had no
    /// canonical markdown (already gone / never existed). The mandatory
    /// `escurel` meta-skill cannot be archived.
    pub async fn delete_page(&self, page_id: &str) -> Result<bool, IndexerError> {
        // Same write lock update_page holds — a delete is a whole-page write.
        let _write = self.write_lock.lock().await;

        if crate::meta_skill::is_meta_skill_page(page_id) {
            return Err(IndexerError::MetaSkillProtected {
                reason: "the mandatory `escurel` meta-skill cannot be deleted".to_owned(),
            });
        }

        // The canonical markdown is both the source of truth and the audit
        // record. Absent → nothing to retract.
        let key = Key::new(self.tenant.as_str(), page_id.to_owned())?;
        let existing = match self.store.read(&key).await {
            Ok(bytes) => bytes,
            // The file is already gone (deleted outside this process): its text
            // must not stay searchable, so the rows go all the same.
            Err(escurel_storage::StoreError::NotFound(_)) => {
                return self.retract_index_rows(page_id).await;
            }
            Err(e) => return Err(e.into()),
        };
        let content = std::str::from_utf8(&existing).map_err(|_| IndexerError::NotUtf8 {
            page_id: page_id.to_owned(),
        })?;

        // Retain the markdown, re-stamped archived, so rebuild/audit keep the
        // record but skip re-indexing it.
        let archived = escurel_md::set_frontmatter_bool(content, "archived", true)?;
        self.store.write(&key, Bytes::from(archived)).await?;

        self.retract_index_rows(page_id).await?;
        Ok(true)
    }

    /// Retract the index rows of a page whose canonical markdown is gone from
    /// the lane. A page the lane (still, or again) holds is left alone: the
    /// check runs under the write lock. Returns whether anything was retracted.
    ///
    /// # Errors
    ///
    /// When the lane cannot be read, the index transaction fails, or `page_id`
    /// is the mandatory meta-skill.
    pub async fn retract_missing_page(&self, page_id: &str) -> Result<bool, IndexerError> {
        let _write = self.write_lock.lock().await;
        if crate::meta_skill::is_meta_skill_page(page_id) {
            return Err(IndexerError::MetaSkillProtected {
                reason: "the mandatory `escurel` meta-skill cannot be deleted".to_owned(),
            });
        }
        if self.read_page_markdown(page_id).await?.is_some() {
            return Ok(false);
        }
        self.retract_index_rows(page_id).await
    }

    /// Drop `page_id`'s derived rows in one transaction; returns whether the
    /// page was indexed. The caller holds `write_lock`.
    async fn retract_index_rows(&self, page_id: &str) -> Result<bool, IndexerError> {
        let removed = {
            let mut conn = self.conn.lock().await;
            let tx = conn.transaction()?;
            // A retracted sql_view instance's search projection goes with it: the
            // cached source text must not outlive the instance (#849 review F2).
            // Never wipe a view still named by another overlay page (e.g. when
            // an admin deletes a stale duplicate).
            tx.execute(
                "DELETE FROM sql_view_search_text WHERE view IN (\
                   SELECT json_extract_string(p.frontmatter, '$.backend_ref.view') FROM pages p \
                   WHERE p.page_id = ? \
                     AND json_extract_string(p.frontmatter, '$.backend_ref.kind') = 'sql_view' \
                     AND NOT EXISTS (\
                       SELECT 1 FROM pages p2 \
                       WHERE p2.page_id != ? \
                         AND json_extract_string(p2.frontmatter, '$.backend_ref.kind') = 'sql_view' \
                         AND json_extract_string(p2.frontmatter, '$.backend_ref.view') = \
                             json_extract_string(p.frontmatter, '$.backend_ref.view')))",
                params![page_id, page_id],
            )?;
            let removed = tx.execute("DELETE FROM pages WHERE page_id = ?", params![page_id])?;
            tx.execute("DELETE FROM blocks WHERE page_id = ?", params![page_id])?;
            tx.execute("DELETE FROM links WHERE src_page = ?", params![page_id])?;
            tx.commit()?;
            removed > 0
        };
        self.bump_mutation_epoch();
        Ok(removed)
    }

    /// Permanently remove an **already-archived** page from the lane.
    ///
    /// `delete_page` retracts and retains: the markdown stays, stamped
    /// `archived: true`, as the audit record. That is right for a retraction,
    /// and it is also what an id restructure done as update+delete leaves
    /// behind — on one real tenant, 64 husks beside the live pages in the
    /// canonical store, visible to anyone browsing the folder.
    ///
    /// This finishes that job. It refuses a LIVE page: purging is not a
    /// shortcut past retraction, and giving up the audit record has to be a
    /// deliberate second act rather than a typo. Returns `false` for an
    /// absent page so a sweep is re-runnable.
    pub async fn purge_page(&self, page_id: &str) -> Result<bool, IndexerError> {
        let _write = self.write_lock.lock().await;

        if crate::meta_skill::is_meta_skill_page(page_id) {
            return Err(IndexerError::MetaSkillProtected {
                reason: "the mandatory `escurel` meta-skill cannot be purged".to_owned(),
            });
        }

        let key = Key::new(self.tenant.as_str(), page_id.to_owned())?;
        let existing = match self.store.read(&key).await {
            Ok(bytes) => bytes,
            Err(escurel_storage::StoreError::NotFound(_)) => return Ok(false),
            Err(e) => return Err(e.into()),
        };

        let archived = std::str::from_utf8(&existing)
            .map(is_archived)
            .unwrap_or(false);
        if !archived {
            return Err(IndexerError::NotArchived {
                page_id: page_id.to_owned(),
            });
        }

        self.store.delete(&key).await?;

        // The index rows went at delete time; drop them again defensively so a
        // purge is also a repair for a half-retracted page.
        {
            let mut conn = self.conn.lock().await;
            let tx = conn.transaction()?;
            tx.execute("DELETE FROM pages WHERE page_id = ?", params![page_id])?;
            tx.execute("DELETE FROM blocks WHERE page_id = ?", params![page_id])?;
            tx.execute("DELETE FROM links WHERE src_page = ?", params![page_id])?;
            tx.commit()?;
        }
        self.bump_mutation_epoch();
        Ok(true)
    }

    /// Move a page to a new `page_id`, leaving **nothing** at the old one.
    ///
    /// This is deliberately not `delete_page` + `update_page`. A delete is a
    /// *retraction*: the markdown is retained, re-stamped `archived: true`,
    /// because the point is to keep the record of knowledge that was
    /// withdrawn. A move is a different event — the content still exists, at
    /// a new id — so an archived husk at the old path is pure noise in the
    /// canonical store, and it accumulates: restructuring one tenant's 59
    /// instance ids left 59 husks sitting beside the live pages.
    ///
    /// Returns `false` when `from` does not exist, so re-running a migration
    /// is free. Refuses rather than clobbers when `to` is already a *live*
    /// page — a silent overwrite here destroys knowledge. An archived husk at
    /// the destination may be replaced, which is exactly what a re-run after
    /// an earlier update+delete migration meets.
    pub async fn move_page(&self, from: &str, to: &str) -> Result<bool, IndexerError> {
        if crate::meta_skill::is_meta_skill_page(from) || crate::meta_skill::is_meta_skill_page(to)
        {
            return Err(IndexerError::MetaSkillProtected {
                reason: "the mandatory `escurel` meta-skill cannot be moved".to_owned(),
            });
        }
        if from == to {
            return Ok(false);
        }

        let from_key = Key::new(self.tenant.as_str(), from.to_owned())?;
        let to_key = Key::new(self.tenant.as_str(), to.to_owned())?;

        let content = match self.store.read(&from_key).await {
            Ok(bytes) => bytes,
            Err(escurel_storage::StoreError::NotFound(_)) => return Ok(false),
            Err(e) => return Err(e.into()),
        };
        let body = std::str::from_utf8(&content)
            .map_err(|_| IndexerError::NotUtf8 {
                page_id: from.to_owned(),
            })?
            .to_owned();

        if let Ok(existing) = self.store.read(&to_key).await {
            let is_husk = std::str::from_utf8(&existing)
                .map(is_archived)
                .unwrap_or(false);
            if !is_husk {
                return Err(IndexerError::PageExists {
                    page_id: to.to_owned(),
                });
            }
        }

        // Write the destination BEFORE removing the source. A failure between
        // the two leaves the page readable at both ids, which a re-run
        // resolves; the reverse order could lose it outright. The write
        // takes the write lock itself, so it is called outside one.
        let place = Place::Judged {
            moving_from: Some(from),
        };
        self.write_page_bytes(to, &body, None, place).await?;

        {
            let _write = self.write_lock.lock().await;
            self.store.delete(&from_key).await?;
            let mut conn = self.conn.lock().await;
            let tx = conn.transaction()?;
            tx.execute("DELETE FROM pages WHERE page_id = ?", params![from])?;
            tx.execute("DELETE FROM blocks WHERE page_id = ?", params![from])?;
            tx.execute("DELETE FROM links WHERE src_page = ?", params![from])?;
            // Preserve per-page branch fork points across base-page renames: transfer the fork
            // row to `to` while keeping `base_sha256` intact (and clearing `base_version` when
            // `base_sha256` is present, because `to` does not inherit `from`'s CRDT op log).
            tx.execute(
                "INSERT INTO branch_page_bases (branch, base_page_id, base_version, base_sha256) \
                 SELECT branch, ?, CASE WHEN base_sha256 IS NOT NULL THEN '' ELSE base_version END, \
                        base_sha256 \
                 FROM branch_page_bases WHERE base_page_id = ? \
                 ON CONFLICT DO NOTHING",
                params![to, from],
            )?;
            tx.execute(
                "DELETE FROM branch_page_bases WHERE base_page_id = ?",
                params![from],
            )?;
            tx.commit()?;
        }
        self.bump_mutation_epoch();
        Ok(true)
    }

    /// Materialise a document instance: write the overlay page (its
    /// frontmatter carries the `backend_ref`) and index `chunks` as N
    /// `blocks` rows under the **one** `page_id` (distinct `chunk-<i>`
    /// anchors), so a document instance is structurally a page-with-blocks
    /// (REQ-DOC-03). Each chunk is embedded; the whole write is one
    /// transaction under the per-tenant write lock (the brief locked phase
    /// of REQ-DOC-07 / REQ-NF-04 — extraction already happened off-lock).
    pub async fn materialize_document(
        &self,
        page_id: &str,
        overlay_content: &str,
        chunks: &[IndexChunk],
    ) -> Result<(), IndexerError> {
        // Embed every chunk in one batch (off the connection mutex), then hand
        // the precomputed vectors to the write path. Splitting embed from write
        // lets the offline batch loader supply vectors from a separate (e.g.
        // Gemini Batch API) pass and lets a DuckDB→DuckDB transfer carry
        // vectors verbatim without ever re-embedding.
        //
        // The embedder sees the CONTEXTUALISED text (`context\n body`, GH
        // #216) while `blocks.body` keeps the verbatim chunk.
        let embed_texts: Vec<std::borrow::Cow<'_, str>> =
            chunks.iter().map(IndexChunk::embed_text).collect();
        let chunk_refs: Vec<&str> = embed_texts
            .iter()
            .map(std::convert::AsRef::as_ref)
            .collect();
        let embed = || async {
            if chunk_refs.is_empty() {
                Ok(Vec::new())
            } else {
                self.embedder.embed(&chunk_refs).await
            }
        };
        let embedded_with = self.embedder.model_id();
        let mut embeddings = embed().await?;
        let _write = self.write_lock.lock().await;
        // The embed ran before the lock: an `embedding_reload` that swapped
        // the model in between would leave these vectors in the OLD space
        // under the new record. Embed again, now that the lock holds the
        // model still.
        if self.embedder.model_id() != embedded_with {
            embeddings = embed().await?;
        }
        self.write_document_blocks_locked(page_id, overlay_content, chunks, &embeddings)
            .await
    }

    /// Write a document instance (overlay page + N chunk `blocks`) from
    /// **precomputed** chunk vectors — the embed-free half of
    /// [`Self::materialize_document`]. Each `vectors[i]` is the embedding of
    /// `chunks[i]` and is stored verbatim in `blocks.dense_vec` (no embedder is
    /// consulted), so callers that embedded elsewhere (offline batch loader)
    /// pay the embedding cost exactly once. `vectors.len()` must equal
    /// `chunks.len()` and each vector must be [`BLOCKS_DENSE_VEC_DIM`] long.
    pub async fn write_document_blocks(
        &self,
        page_id: &str,
        overlay_content: &str,
        chunks: &[IndexChunk],
        vectors: &[Vec<f32>],
    ) -> Result<(), IndexerError> {
        if vectors.len() != chunks.len() {
            return Err(IndexerError::EmbedderDimMismatch {
                expected: chunks.len(),
                got: vectors.len(),
            });
        }
        for v in vectors {
            if v.len() != BLOCKS_DENSE_VEC_DIM {
                return Err(IndexerError::EmbedderDimMismatch {
                    expected: BLOCKS_DENSE_VEC_DIM,
                    got: v.len(),
                });
            }
        }

        let _write = self.write_lock.lock().await;
        self.write_document_blocks_locked(page_id, overlay_content, chunks, vectors)
            .await
    }

    /// [`Self::write_document_blocks`] for a caller that holds the write lock.
    async fn write_document_blocks_locked(
        &self,
        page_id: &str,
        overlay_content: &str,
        chunks: &[IndexChunk],
        vectors: &[Vec<f32>],
    ) -> Result<(), IndexerError> {
        if vectors.len() != chunks.len() {
            return Err(IndexerError::EmbedderDimMismatch {
                expected: chunks.len(),
                got: vectors.len(),
            });
        }
        for v in vectors {
            if v.len() != BLOCKS_DENSE_VEC_DIM {
                return Err(IndexerError::EmbedderDimMismatch {
                    expected: BLOCKS_DENSE_VEC_DIM,
                    got: v.len(),
                });
            }
        }
        let parsed = parse(overlay_content)?;

        // Canonical markdown first (overlay), as in update_page.
        {
            let key = Key::new(self.tenant.as_str(), page_id.to_owned())?;
            self.store
                .write(&key, Bytes::from(overlay_content.to_owned()))
                .await?;
        }

        let frontmatter_json = mapping_to_json(&parsed.frontmatter.fields)?;
        let body_hash = hash_body(overlay_content);
        let skill = parsed
            .frontmatter
            .fields
            .get("skill")
            .and_then(escurel_md::YamlValue::as_str)
            .unwrap_or("")
            .to_owned();
        let slug = parsed
            .frontmatter
            .fields
            .get("id")
            .and_then(escurel_md::YamlValue::as_str)
            .map(str::to_owned);
        let at_ts = parsed
            .frontmatter
            .fields
            .get("at")
            .and_then(escurel_md::YamlValue::as_str)
            .map(str::to_owned);
        let scenario =
            crate::skill_pages::scenario_of(&parsed.frontmatter.fields).map(str::to_owned);

        let mut conn = self.conn.lock().await;
        let tx = conn.transaction()?;
        tx.execute("DELETE FROM links WHERE src_page = ?", params![page_id])?;
        crate::materialise::upsert_page_row(
            &tx,
            page_id,
            slug.as_deref(),
            &skill,
            "instance",
            &frontmatter_json,
            &body_hash,
            at_ts.as_deref(),
            scenario.as_deref(),
            // The document re-materialise is a derived write, not a user
            // write: `None` carries the page's recorded writer over rather
            // than blanking it.
            None,
        )?;
        // Chunks become the page's blocks (one row per chunk). `body` is the
        // verbatim chunk text; `context` holds the structural situating
        // prefix (GH #216) — concatenated only at embed/FTS/rerank time.
        let rows: Vec<crate::materialise::BlockRow<'_>> = chunks
            .iter()
            .zip(vectors.iter())
            .enumerate()
            .map(|(i, (chunk, emb))| crate::materialise::BlockRow {
                anchor: format!("chunk-{i}"),
                ordinal: i as i64,
                body: &chunk.body,
                context: chunk.context.as_deref(),
                dense_vec: crate::materialise::DenseVecLiteral::from_embedding(emb),
            })
            .collect();
        crate::materialise::replace_blocks(
            &tx,
            page_id,
            &skill,
            "instance",
            at_ts.as_deref(),
            scenario.as_deref(),
            &rows,
        )?;
        tx.commit()?;
        self.bump_mutation_epoch();
        Ok(())
    }

    /// Bring the DuckIR vector indexes in line with `ESCUREL_INDEX_VECTOR` —
    /// creating them by default, or dropping them when set to `none`.
    ///
    /// See [`Migrator::ensure_vector_index`].
    pub async fn reindex_vectors(&self) -> Result<(), IndexerError> {
        let conn = self.conn.lock().await;
        Migrator::ensure_vector_index(&conn)
            .map_err(|crate::schema::MigrationError::Duckdb(e)| IndexerError::Duckdb(e))?;
        Ok(())
    }

    /// Merge `pages`/`links`/`blocks` from an already-[`attach_external`]ed
    /// read-only DuckDB (`alias`) into this tenant — the import half of the
    /// offline batch loader. Rows (including `blocks.dense_vec`) copy verbatim
    /// DuckDB→DuckDB, so **no re-embedding** happens. The caller must have
    /// validated the source's embedder `model_id`/`dim` + schema version
    /// against this tenant (see the loader manifest) BEFORE calling.
    ///
    /// HNSW is dropped before the bulk insert and recreated after (the
    /// bulk-load fast path); the BM25 FTS snapshot is refreshed once. Blobs +
    /// overlay markdown are NOT moved here — copy them into the LaneStore
    /// first (content-addressed, idempotent), then call this so a crash never
    /// leaves rows referencing missing blobs.
    ///
    /// Only the row INSERTs are transactional. The HNSW drop/recreate and the
    /// FTS refresh sit OUTSIDE that transaction, so a crash after the commit but
    /// before they finish can leave committed rows with a missing HNSW index or
    /// a stale FTS snapshot. Both are self-healing: vector search stays correct
    /// without HNSW (a cosine scan; see `search.rs`), and simply re-running the
    /// merge (or `reindex_vectors` + `refresh_fts`, or a `rebuild`) restores the
    /// index + snapshot — the row state is never corrupted, only its indexes.
    /// Count source `page_id`s in an already-attached DuckDB (`alias`) that
    /// already exist in this tenant. Lets a caller preflight a transfer (e.g.
    /// abort an `error`-collision policy BEFORE copying any files) without
    /// running the merge. Cheap, read-only.
    pub async fn attached_page_collisions(&self, alias: &str) -> Result<usize, IndexerError> {
        if !is_valid_attach_alias(alias) {
            return Err(IndexerError::InvalidExternalSource {
                reason: "attach alias is not a valid identifier",
            });
        }
        let conn = self.conn.lock().await;
        let n: i64 = conn.query_row(
            &format!(
                "SELECT count(*) FROM {alias}.pages a \
                 WHERE a.page_id IN (SELECT page_id FROM pages)"
            ),
            [],
            |r| r.get(0),
        )?;
        Ok(n as usize)
    }

    pub async fn merge_from_attached(
        &self,
        alias: &str,
        on_collision: OnCollision,
    ) -> Result<MergeReport, IndexerError> {
        if !is_valid_attach_alias(alias) {
            return Err(IndexerError::InvalidExternalSource {
                reason: "attach alias is not a valid identifier",
            });
        }
        let mut conn = self.conn.lock().await;

        let source_pages: i64 =
            conn.query_row(&format!("SELECT count(*) FROM {alias}.pages"), [], |r| {
                r.get(0)
            })?;
        let collisions: i64 = conn.query_row(
            &format!(
                "SELECT count(*) FROM {alias}.pages a \
                 WHERE a.page_id IN (SELECT page_id FROM pages)"
            ),
            [],
            |r| r.get(0),
        )?;
        if matches!(on_collision, OnCollision::Error) && collisions > 0 {
            return Err(IndexerError::Transfer(format!(
                "{collisions} page_id(s) already exist in the target (on_collision=error)"
            )));
        }

        // Per-row vector-index maintenance is slow during bulk loads; drop, insert, rebuild.
        conn.execute_batch("DROP INDEX IF EXISTS duckir_blocks_vec;")?;
        let tx = conn.transaction()?;
        match on_collision {
            OnCollision::Replace => {
                // Delete the colliding instances, then insert ALL source rows.
                tx.execute_batch(&format!(
                    "DELETE FROM blocks WHERE page_id IN (SELECT page_id FROM {alias}.pages); \
                     DELETE FROM links  WHERE src_page IN (SELECT page_id FROM {alias}.pages); \
                     DELETE FROM pages  WHERE page_id IN (SELECT page_id FROM {alias}.pages); \
                     INSERT INTO pages  BY NAME SELECT * FROM {alias}.pages; \
                     INSERT INTO links  BY NAME SELECT * FROM {alias}.links; \
                     INSERT INTO blocks BY NAME SELECT * FROM {alias}.blocks;"
                ))?;
            }
            OnCollision::Skip | OnCollision::Error => {
                // Import only new page_ids. Snapshot the pre-existing ids so
                // pages/links/blocks all filter against the SAME set (pages is
                // inserted first, which would otherwise shift the filter).
                // CREATE OR REPLACE so a `_existing` left over from a merge that
                // crashed between CREATE and DROP on this long-lived connection
                // doesn't wedge every subsequent merge.
                tx.execute_batch(&format!(
                    "CREATE OR REPLACE TEMP TABLE _existing AS SELECT page_id FROM pages; \
                     INSERT INTO pages  BY NAME SELECT * FROM {alias}.pages  \
                       WHERE page_id  NOT IN (SELECT page_id FROM _existing); \
                     INSERT INTO links  BY NAME SELECT * FROM {alias}.links  \
                       WHERE src_page NOT IN (SELECT page_id FROM _existing); \
                     INSERT INTO blocks BY NAME SELECT * FROM {alias}.blocks \
                       WHERE page_id  NOT IN (SELECT page_id FROM _existing); \
                     DROP TABLE _existing;"
                ))?;
            }
        }
        tx.commit()?;

        // Rebuild the vector index if this deployment asks for one (#431: by
        // default it does not), then drop the lock before refreshing FTS
        // (which re-locks the connection). Bump mutation_epoch BEFORE
        // refresh_fts so FTS records the post-merge epoch and is not stale.
        conn.execute_batch(Migrator::vector_index_ddl())?;
        drop(conn);
        self.bump_mutation_epoch();
        self.refresh_fts().await?;

        Ok(MergeReport {
            source_pages: source_pages as usize,
            collisions: collisions as usize,
        })
    }

    /// Bulk-load this (FRESH, empty) indexer from an already-attached
    /// DuckLake catalog (`alias`) — the reader half of the DuckLake
    /// snapshot cycle (`snapshot::adopt_lake`), borrowing
    /// [`Self::merge_from_attached`]'s fast-path shape: rows copy
    /// DuckDB→DuckDB with `INSERT … BY NAME` (no re-embedding), HNSW is
    /// (re)built after the load via [`Self::reindex_vectors`], the BM25
    /// FTS snapshot refreshes once at the end.
    ///
    /// Differences from `merge_from_attached`, both lake-shaped:
    /// - `blocks.dense_vec` is cast back `::FLOAT[768]` — the lake
    ///   carries the `FLOAT[]` *list* type because DuckLake rejects the
    ///   fixed-width array (spike note 2026-07-17) — and the cast runs
    ///   BEFORE the HNSW build so the index is over the array type;
    /// - the registry tables (`group_members`, `external_endpoints`,
    ///   `pack_subscriptions`) come along (`external_credentials` is
    ///   never in a lake; chat/CRDT/events stay empty — Phase B);
    /// - no collision handling: the target is a freshly migrated
    ///   in-memory DB, so every source row is new by construction.
    ///
    /// Returns the lake snapshot id observed by the SAME transaction
    /// that copied the rows, so the id names exactly the state that was
    /// loaded even if a writer publishes mid-adopt.
    pub(crate) async fn load_from_lake(&self, alias: &str) -> Result<i64, IndexerError> {
        if !is_valid_attach_alias(alias) {
            return Err(IndexerError::InvalidExternalSource {
                reason: "attach alias is not a valid identifier",
            });
        }
        let snapshot_id: i64 = {
            let mut conn = self.conn.lock().await;
            // Per-row vector-index maintenance is slow during bulk loads; drop, insert, rebuild.
            conn.execute_batch("DROP INDEX IF EXISTS duckir_blocks_vec;")?;
            let tx = conn.transaction()?;
            // Read the snapshot id INSIDE the copy transaction: DuckLake
            // gives snapshot-consistent reads per transaction, so this id
            // is the one every SELECT below serves.
            let snapshot_id: i64 = tx.query_row(
                &format!("SELECT max(snapshot_id) FROM ducklake_snapshots('{alias}')"),
                [],
                |r| r.get(0),
            )?;
            // #563: a reader's local tables are always empty here (a
            // fresh in-memory connection, nothing has written to it
            // yet), so these DELETEs are a no-op for that caller. A
            // WRITER'S are not — `SingleFileStore::open` already
            // reseeded the mandatory meta-skill page before this runs,
            // and the lake's `pages` carries that same page_id, so a
            // bare INSERT would hit a primary-key collision. Clearing
            // first makes the lake's published state authoritative
            // either way, matching what this function is actually for.
            tx.execute_batch(&format!(
                "DELETE FROM pages; \
                 DELETE FROM links; \
                 DELETE FROM group_members; \
                 DELETE FROM external_endpoints; \
                 DELETE FROM pack_subscriptions; \
                 DELETE FROM blocks; \
                 INSERT INTO pages  BY NAME SELECT * FROM {alias}.pages; \
                 INSERT INTO links  BY NAME SELECT * FROM {alias}.links; \
                 INSERT INTO group_members      BY NAME SELECT * FROM {alias}.group_members; \
                 INSERT INTO external_endpoints BY NAME SELECT * FROM {alias}.external_endpoints; \
                 INSERT INTO pack_subscriptions BY NAME SELECT * FROM {alias}.pack_subscriptions; \
                 INSERT INTO blocks BY NAME SELECT * \
                   REPLACE (dense_vec::FLOAT[{BLOCKS_DENSE_VEC_DIM}] AS dense_vec) \
                   FROM {alias}.blocks;"
            ))?;
            tx.commit()?;
            snapshot_id
        };
        // HNSW after the load (the in-memory reader DB needs no
        // experimental-persistence flag), then one FTS refresh. Both
        // re-take the connection lock, so the guard above must be gone.
        self.reindex_vectors().await?;
        self.refresh_fts().await?;
        Ok(snapshot_id)
    }

    /// Read an inbox blob by id (delegates to the LaneStore). Used by the
    /// document ingest worker, which only holds an `Arc<Indexer>`.
    pub async fn read_inbox_blob(
        &self,
        id: &escurel_storage::BlobId,
    ) -> Result<Bytes, IndexerError> {
        Ok(self.store.get_inbox_blob(self.tenant.as_str(), id).await?)
    }

    /// Read a canonical blob by id (delegates to the LaneStore).
    pub async fn read_blob(&self, id: &escurel_storage::BlobId) -> Result<Bytes, IndexerError> {
        Ok(self.store.get_blob(self.tenant.as_str(), id).await?)
    }

    /// Promote an inbox blob to the canonical area after a successful
    /// materialise (delegates to the LaneStore).
    pub async fn promote_blob(&self, id: &escurel_storage::BlobId) -> Result<(), IndexerError> {
        Ok(self
            .store
            .promote_inbox_blob(self.tenant.as_str(), id)
            .await?)
    }

    /// Idempotently install every skill escurel ships
    /// ([`crate::system_skills::SYSTEM_SKILLS`]): the `escurel` meta-skill
    /// (`docs/contract/agent-interface.md` locked decision 3) and the
    /// `escurel-agent`, `escurel-runtime` and `escurel-chat-channel` skills.
    /// Called at indexer open (binary boot and the test harness) so every
    /// *served* tenant exposes them.
    ///
    /// A row is skipped when the tenant already has a skill page with that
    /// id — operators may ship their own extended meta-skill, and re-opening
    /// an existing tenant must not clobber it. A tenant-authored page for an
    /// admin-only system skill is kept too, but logged.
    ///
    /// **Exactly one copy.** The decision is taken against the LANE, not only
    /// the index (which may not hold the page yet on a boot that rebuilds), and
    /// the page is created with [`escurel_storage::LaneStore::create_if_absent`]
    /// and then indexed without a second lane write. Writing it twice — once
    /// directly, once through the ordinary write path — is how a Google Drive
    /// lane ended up with two `markdown/skills/agent.md` files three seconds
    /// apart (heron-escurel, v2026.11.17), on which every later boot failed.
    ///
    /// **Migration from the un-namespaced ids** (before v2026.11.21): see
    /// [`Self::migrate_legacy_system_skill`].
    pub async fn ensure_system_skills(&self) -> Result<(), IndexerError> {
        let mut installed = false;
        for row in crate::system_skills::SYSTEM_SKILLS {
            if let Some(legacy) = row.legacy {
                installed |= self.migrate_legacy_system_skill(row, &legacy).await?;
            }
            // `optional()`, not `ok()`: a DuckDB error must not read as "no page", or the shipped
            // page would be written over a tenant's own.
            let existing: Option<String> = {
                let conn = self.conn.lock().await;
                duckdb::OptionalExt::optional(conn.query_row(
                    &format!(
                        "SELECT page_id FROM pages WHERE {} AND slug = ? \
                         ORDER BY page_id LIMIT 1",
                        crate::skill_pages::BASE_SKILL_ROWS
                    ),
                    params![row.id],
                    |r| r.get(0),
                ))?
            };
            if let Some(page_id) = existing {
                let stored = if page_id == row.page_id {
                    self.read_page_markdown(&page_id).await?
                } else {
                    None
                };
                // Still byte-equal to an earlier shipped version: nobody edited it, so it gets the
                // current one (a tenant edit is theirs and is kept). One write: the ordinary path.
                if let Some(stored) = stored.as_deref()
                    && stored != row.markdown
                    && row
                        .previous_sha256
                        .contains(&format!("{:x}", Sha256::digest(stored.as_bytes())).as_str())
                {
                    self.update_page(row.page_id, row.markdown).await?;
                    tracing::info!(
                        tenant = %self.tenant.as_str(),
                        skill = row.id,
                        "a system skill page as an earlier release shipped it was upgraded"
                    );
                    installed = true;
                    continue;
                }
                if row.admin_only && stored.as_deref() != Some(row.markdown) {
                    tracing::warn!(
                        tenant = %self.tenant.as_str(),
                        skill = row.id,
                        %page_id,
                        "the tenant carries its own page for a system skill; it is kept, and \
                         its instances stay admin-write-only"
                    );
                }
                continue;
            }
            // Not indexed. The lane decides: create it only if nothing is there (another gateway,
            // or this one before a restart, may have written it), then index what the lane holds.
            let key = Key::new(self.tenant.as_str(), row.page_id.to_owned())?;
            let created = self
                .store
                .create_if_absent(&key, Bytes::from_static(row.markdown.as_bytes()))
                .await?;
            let content = if created {
                row.markdown.to_owned()
            } else {
                let bytes = self.store.read(&key).await?;
                String::from_utf8(bytes.to_vec()).map_err(|_| IndexerError::NotUtf8 {
                    page_id: row.page_id.to_owned(),
                })?
            };
            self.update_page_inner(row.page_id, &content, None, false)
                .await?;
            installed = true;
        }
        if installed {
            // Make the new blocks searchable (FTS has no incremental refresh).
            self.refresh_fts().await?;
        }
        Ok(())
    }

    /// Move a system skill that an earlier release installed under its
    /// un-namespaced id (`markdown/skills/agent.md`) to its namespaced one,
    /// with its instances. Only a page escurel wrote is touched: the legacy
    /// page must be byte-equal to a version escurel shipped there
    /// ([`crate::system_skills::LegacySystemSkill::shipped_sha256`]). Any
    /// other page under that id is the tenant's own skill (a portfolio's
    /// `agent`), and it and its instances are left exactly as they are.
    ///
    /// Each legacy instance (`markdown/instances/agent/x.md`, `skill: agent`)
    /// is written to `markdown/instances/escurel-agent/x.md` with its `skill:`
    /// rewritten in place, then removed. A target that already exists wins
    /// (a re-run after a crash). Read from the lane, not the index, so it
    /// works on the boot that is still building the index. Re-runnable: the
    /// legacy skill page is removed last, so an interrupted migration
    /// resumes. Returns whether anything changed.
    pub(crate) async fn migrate_legacy_system_skill(
        &self,
        row: &crate::system_skills::SystemSkill,
        legacy: &crate::system_skills::LegacySystemSkill,
    ) -> Result<bool, IndexerError> {
        let legacy_key = Key::new(self.tenant.as_str(), legacy.page_id.to_owned())?;
        let stored = match self.store.read(&legacy_key).await {
            Ok(bytes) => bytes,
            Err(escurel_storage::StoreError::NotFound(_)) => return Ok(false),
            Err(e) => return Err(e.into()),
        };
        let hash = format!("{:x}", Sha256::digest(&stored));
        if !legacy.shipped_sha256.contains(&hash.as_str()) {
            tracing::info!(
                tenant = %self.tenant.as_str(),
                page_id = legacy.page_id,
                "a tenant skill carries the id escurel's system skill had before it was \
                 namespaced; it is the tenant's and is left as it is"
            );
            return Ok(false);
        }
        let prefix = format!("markdown/instances/{}/", legacy.id);
        let mut moved = 0usize;
        for key in self
            .store
            .list(&Key::new(self.tenant.as_str(), prefix.clone())?)
            .await?
        {
            let Some(rest) = key.path().strip_prefix(&prefix) else {
                continue;
            };
            let bytes = self.store.read(&key).await?;
            let Ok(content) = std::str::from_utf8(&bytes) else {
                continue;
            };
            let declares_legacy = escurel_md::parse(content).is_ok_and(|p| {
                p.frontmatter
                    .fields
                    .get("skill")
                    .and_then(escurel_md::YamlValue::as_str)
                    == Some(legacy.id)
            });
            if !declares_legacy {
                continue;
            }
            let target = format!("markdown/instances/{}/{rest}", row.id);
            let rewritten = escurel_md::set_frontmatter_scalar(content, "skill", row.id)?;
            let target_key = Key::new(self.tenant.as_str(), target.clone())?;
            let created = self
                .store
                .create_if_absent(&target_key, Bytes::from(rewritten.clone()))
                .await?;
            if created {
                self.update_page_inner(&target, &rewritten, None, false)
                    .await?;
            }
            self.forget_page(&key).await?;
            moved += 1;
        }
        self.forget_page(&legacy_key).await?;
        tracing::warn!(
            tenant = %self.tenant.as_str(),
            from = legacy.page_id,
            to = row.page_id,
            instances = moved,
            "migrated a system skill to its namespaced id"
        );
        Ok(true)
    }

    /// Remove a page from the lane and the index outright (no archived husk):
    /// for a page escurel itself wrote and is moving. Absent is fine.
    async fn forget_page(&self, key: &Key) -> Result<(), IndexerError> {
        match self.store.delete(key).await {
            Ok(()) | Err(escurel_storage::StoreError::NotFound(_)) => {}
            Err(e) => return Err(e.into()),
        }
        self.retract_index_rows(key.path()).await?;
        Ok(())
    }

    /// Compare markdown on the LaneStore (under `markdown/`) with
    /// page rows in the DuckDB `pages` table; return the two-way diff.
    pub async fn audit(&self) -> Result<AuditDrift, IndexerError> {
        let on_disk = self.list_markdown_paths().await?;
        let in_db = self.list_indexed_page_ids().await?;

        // #300: a soft-deleted page keeps its markdown in the lane, re-stamped
        // `archived: true`, and `rebuild` deliberately skips it — so the index
        // legitimately has no row for it. Counting that as drift made every
        // retired page a permanent audit entry, which is how "the audit is
        // clean" stopped being a usable health check on a real tenant.
        //
        // Only the difference is re-read, not the whole corpus: on a clean
        // tenant that is zero reads, and the lane store may be remote.
        let mut missing = Vec::new();
        for path in on_disk.difference(&in_db) {
            if !self.is_archived_on_disk(path).await? {
                missing.push(path.clone());
            }
        }

        let mut drift = AuditDrift {
            markdown_not_in_duckdb: missing,
            indexed_but_no_markdown: in_db.difference(&on_disk).cloned().collect(),
        };
        drift.markdown_not_in_duckdb.sort();
        drift.indexed_but_no_markdown.sort();
        Ok(drift)
    }

    /// Whether the lane copy of `page_id` carries `archived: true`.
    ///
    /// An unreadable or non-UTF-8 lane file is reported as *not* archived, so
    /// a genuinely broken page still surfaces as drift rather than being
    /// silently excused by a read failure.
    async fn is_archived_on_disk(&self, page_id: &str) -> Result<bool, IndexerError> {
        let key = Key::new(self.tenant.as_str(), page_id.to_owned())?;
        match self.store.read(&key).await {
            Ok(body) => Ok(std::str::from_utf8(&body).map(is_archived).unwrap_or(false)),
            Err(_) => Ok(false),
        }
    }

    /// Re-run [`Self::update_page`] for every markdown file the
    /// LaneStore holds for this tenant. Used to recover from a lost
    /// or corrupted DuckDB file — canonical markdown is the source
    /// of truth, so any rows whose backing markdown is gone must
    /// also vanish from the index. We truncate the three tables in
    /// one transaction before re-upserting, so the operation is
    /// "drop the index, recreate from markdown."
    pub async fn rebuild(&self) -> Result<(), IndexerError> {
        self.rebuild_with_progress(|_| {}).await
    }

    /// Like [`Self::rebuild`], but invokes `on_progress` once per
    /// page reindexed with the running `(done, total, page_id)`
    /// tuple. Used by the `rebuild` admin tool to stream
    /// `RebuildProgress` chunks to the caller. `done` is `1` on
    /// the first emission and equal to `total` on the last.
    pub async fn rebuild_with_progress<F>(&self, on_progress: F) -> Result<(), IndexerError>
    where
        F: FnMut(RebuildProgress<'_>),
    {
        self.rebuild_inner(on_progress, false).await
    }

    /// The BOOT-time rebuild (fresh volume, node loss): like [`Self::rebuild`] but a page that
    /// cannot be parsed is SKIPPED and recorded ([`Self::skipped_pages`], surfaced as the
    /// `pages_skipped` `/readyz` notice) instead of refusing the whole rebuild. One bad file must not
    /// take a node offline; it stays in the lane untouched, and the explicit admin `rebuild` still
    /// refuses and names every offender.
    ///
    /// # Errors
    /// As [`Self::rebuild`], except for unparsable pages.
    pub async fn rebuild_skipping_unparsable(&self) -> Result<(), IndexerError> {
        self.rebuild_inner(|_| {}, true).await
    }

    /// Whether a rebuild truncated the index and did not finish: it was cancelled (a dropped
    /// future), or it failed after the truncate. The served index is then partial; a publish
    /// refuses ([`crate::snapshot::SnapshotError::RefusedIncompleteIndex`]) until a rebuild
    /// completes. Cleared only by a rebuild that ran to the end.
    #[must_use]
    pub fn rebuild_incomplete(&self) -> bool {
        self.rebuild_incomplete
            .load(std::sync::atomic::Ordering::SeqCst)
    }

    /// Pages the last tolerant rebuild skipped, as `(page_id, reason)`.
    #[must_use]
    pub fn skipped_pages(&self) -> Vec<(String, String)> {
        self.skipped_pages
            .read()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    async fn rebuild_inner<F>(
        &self,
        mut on_progress: F,
        skip_unparsable: bool,
    ) -> Result<(), IndexerError>
    where
        F: FnMut(RebuildProgress<'_>),
    {
        let on_disk = self.list_markdown_paths().await?;
        let mut sorted: Vec<String> = on_disk.into_iter().collect();
        // Sort so the progress stream is deterministic; callers
        // that compare chunk lists across runs (tests, audit
        // tooling) rely on this.
        sorted.sort();
        let total = sorted.len() as u64;
        // The hard cut (`type:` -> `kind:`): a tenant that still holds legacy pages is REFUSED here,
        // before anything is truncated, with ALL of them listed. Aborting at the first page that
        // fails to parse (as the loop below would, after the truncate) would take the tenant offline
        // one page at a time.
        let legacy = self.legacy_kind_pages_in(&sorted).await?;
        if !legacy.is_empty() {
            return Err(IndexerError::LegacyKindPages {
                tenant: self.tenant.clone(),
                pages: legacy,
            });
        }

        // Non-destructive: prove every page parses BEFORE the truncate below. Archived pages are
        // kept out of the index, so they are not parsed here either.
        let mut unparsable: Vec<(String, String)> = Vec::new();
        for path in &sorted {
            let key = Key::new(self.tenant.as_str(), path.clone())?;
            let body = self.store.read(&key).await?;
            match std::str::from_utf8(&body) {
                Err(_) => unparsable.push((path.clone(), "not UTF-8".to_owned())),
                Ok(content) if is_archived(content) => {}
                Ok(content) => {
                    if let Err(e) = escurel_md::parse(content) {
                        unparsable.push((path.clone(), e.to_string()));
                    }
                }
            }
        }
        if !unparsable.is_empty() {
            if !skip_unparsable {
                return Err(IndexerError::UnparsablePages { pages: unparsable });
            }
            let bad: std::collections::HashSet<&str> =
                unparsable.iter().map(|(p, _)| p.as_str()).collect();
            sorted.retain(|p| !bad.contains(p.as_str()));
            if let Ok(mut g) = self.skipped_pages.write() {
                *g = unparsable;
            }
        } else if let Ok(mut g) = self.skipped_pages.write() {
            g.clear();
        }

        // Attribution (escurel#357) is the one thing in `pages` that a
        // rebuild cannot re-derive: the markdown lane is the source of
        // truth for CONTENT, and it stores no principal. Carrying the map
        // across the truncate is what keeps "drop the index, recreate from
        // markdown" from also meaning "forget who wrote everything" —
        // which would be worst precisely when `rebuild` is reached for.
        // Refuse to empty a populated index.
        //
        // The truncate below is committed BEFORE anything is read back, so an
        // empty listing does not degrade the index — it erases it. `list` now
        // errors rather than reporting an unreachable store as empty, which
        // removes the common cause; this is the second line of defence, for a
        // store that is reachable and answers truthfully with nothing while
        // the index holds pages that came from somewhere.
        //
        // The legitimate empty-to-empty rebuild is untouched: it is only a
        // refusal when there is something to lose.
        if total == 0 {
            let existing: i64 = {
                let conn = self.conn.lock().await;
                conn.query_row("SELECT count(*) FROM pages", [], |row| row.get(0))
                    .unwrap_or(0)
            };
            if existing > 0 {
                return Err(IndexerError::RefusedEmptyRebuild { existing });
            }
        }

        let attribution = {
            let mut conn = self.conn.lock().await;
            let carried: Vec<(String, String)> = {
                let mut stmt = conn.prepare(
                    "SELECT page_id, last_written_by FROM pages \
                     WHERE last_written_by IS NOT NULL",
                )?;
                let rows = stmt.query_map([], |row| {
                    Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                })?;
                rows.collect::<Result<Vec<_>, _>>()?
            };
            let tx = conn.transaction()?;
            tx.execute("DELETE FROM blocks", [])?;
            tx.execute("DELETE FROM links", [])?;
            tx.execute("DELETE FROM pages", [])?;
            tx.commit()?;
            // From here until the last page is back the index is partial: set under the same lock
            // that made it so, and cleared only at the very end, so a cancelled or failed rebuild
            // leaves the flag up for `publish_lake` to see.
            self.rebuild_incomplete
                .store(true, std::sync::atomic::Ordering::SeqCst);
            carried.into_iter().collect::<HashMap<_, _>>()
        };

        for (idx, path) in sorted.into_iter().enumerate() {
            let key = Key::new(self.tenant.as_str(), path.clone())?;
            let body = self.store.read(&key).await?;
            let content = std::str::from_utf8(&body).map_err(|_| IndexerError::NotUtf8 {
                page_id: path.clone(),
            })?;
            // #300: a soft-deleted page is retained in the lane for audit but
            // kept out of the derived index, so the retraction survives a
            // from-scratch rebuild. Progress still advances so `done` reaches
            // `total`.
            if !is_archived(content) {
                // Index-only: `content` was just read from the lane, so there is nothing to write back.
                self.update_page_inner(
                    &path,
                    content,
                    attribution.get(&path).map(String::as_str),
                    false,
                )
                .await?;
            }
            on_progress(RebuildProgress {
                done: (idx as u64) + 1,
                total,
                current_page: &path,
            });
        }
        // SQL views are external — no data to rebuild, but the view objects
        // must be reconstructed from each overlay's backend_ref.source so a
        // from-scratch rebuild yields a queryable index (REQ-NF-01).
        self.rebuild_sql_views().await?;
        self.refresh_search_projections().await?;
        // Document chunks are derived from the retained blob: re-extract +
        // re-chunk + re-embed + re-index, replacing the single overlay block
        // the main loop wrote with the correct chunk-blocks (REQ-NF-01).
        crate::backend::document::rebuild_documents(self).await?;
        // Orphan-blob reclaim used to run HERE, and that is what turned a
        // lost derived cache into destroyed source-of-truth bytes: a rebuild
        // that emptied the index made every canonical blob look unreferenced,
        // and they were deleted. It is no longer a side effect of anything —
        // it is an explicit operator command (`escurel reclaim-blobs`), run
        // deliberately against an index someone has confirmed is correct.
        // The truncate itself is a mutation even when zero pages were
        // re-indexed (the per-page `update_page` calls above bump too —
        // the counter is monotone, only equality vs. last-published
        // matters, so over-counting is harmless).
        self.bump_mutation_epoch();
        self.refresh_fts().await?;
        self.rebuild_incomplete
            .store(false, std::sync::atomic::Ordering::SeqCst);
        Ok(())
    }

    /// Document-side audit reconciliation (REQ-NF-02): document overlays
    /// whose canonical blob is missing/invalid, plus orphan blobs no overlay
    /// references. `(page_id_or_blob_id, reason)` each.
    pub async fn audit_documents(&self) -> Result<Vec<(String, String)>, IndexerError> {
        crate::backend::document::audit_documents(self).await
    }

    /// Seed the tenant from an external directory of markdown files
    /// (e.g. `examples/crm-demo`). For each `*.md` found recursively:
    /// write it into the canonical LaneStore under
    /// `markdown/<relpath>` and index it via [`Self::update_page`],
    /// skills first so wikilink targets are present, then refresh the
    /// FTS index over the populated blocks. Returns the number of
    /// files seeded.
    ///
    /// Idempotent: re-seeding the same content upserts in place (same
    /// `body_hash`), leaving no drift. Distinct from [`Self::rebuild`],
    /// which re-indexes markdown the LaneStore *already* holds —
    /// `seed_from_dir` *imports* markdown from outside the tenant lane.
    /// The page_id equals the lane key (`markdown/<relpath>`) so
    /// [`Self::audit`] stays clean.
    pub async fn seed_from_dir(&self, dir: &Path) -> Result<usize, IndexerError> {
        let mut files: Vec<(String, String)> = Vec::new();
        collect_md(dir, dir, &mut files)?;
        // Skills before instances so links resolve at index time; among skills the pages that
        // define one first, then page-id order, so that which second declaration is left out does
        // not depend on how the files are named.
        let order = |file: &(String, String)| {
            let level = escurel_types::skill_page_level(&format!("markdown/{}", file.0));
            (!is_skill(&file.1), level, file.0.clone())
        };
        files.sort_by_cached_key(order);
        let mut left_out = 0;

        for (relpath, content) in &files {
            let page_id = format!("markdown/{relpath}");
            // #300: retain a soft-deleted page in the lane but keep it out of
            // the index (symmetric with the rebuild skip above).
            if is_archived(content) {
                let key = Key::new(self.tenant.as_str(), page_id)?;
                self.store.write(&key, Bytes::from(content.clone())).await?;
                continue;
            }
            // The write stores the file itself, and only once it is allowed. A second declaration
            // is left out, so that a seed directory never stops the start.
            match self.update_page(&page_id, content).await {
                Err(IndexerError::SkillDefinedElsewhere { reason }) => {
                    left_out += 1;
                    tracing::warn!(
                        tenant = %self.tenant.as_str(),
                        %page_id,
                        %reason,
                        "a seed file was left out"
                    );
                }
                written => written?,
            }
        }
        // FTS has no incremental refresh PRAGMA; rebuild it over the
        // now-populated blocks (see search.rs / discovered notes).
        self.refresh_fts().await?;

        // M7: optional `events.json` (events into the inbox, optionally
        // assigned to an instance) and `history.json` (CRDT snapshot
        // timelines) alongside the markdown pages.
        self.seed_events_file(dir).await?;
        self.seed_history_file(dir).await?;

        Ok(files.len() - left_out)
    }

    /// Load `<dir>/events.json` if present: an array of events captured
    /// into the inbox. An event with `status: "processed"` and an
    /// `instance` is also assigned (enters that instance's event
    /// history); otherwise it stays in the inbox (an `instance` then
    /// only pre-flags a candidate).
    async fn seed_events_file(&self, dir: &Path) -> Result<(), IndexerError> {
        let path = dir.join("events.json");
        let raw = match std::fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(source) => {
                return Err(IndexerError::SeedIo {
                    path: path.display().to_string(),
                    source,
                });
            }
        };
        let events: Vec<SeedEvent> = serde_json::from_str(&raw)?;
        // Idempotent bootstrap: skip if the store already holds events
        // (a re-seed, or live captures already happened).
        {
            let conn = self.conn.lock().await;
            let n: i64 = conn.query_row("SELECT count(*) FROM events", [], |r| r.get(0))?;
            if n > 0 {
                return Ok(());
            }
        }
        for e in events {
            let processed = e.status.as_deref() == Some("processed");
            let pre_flag = if processed { None } else { e.instance.clone() };
            let stored = self
                .capture_event(crate::events::NewEvent {
                    event_id: e.event_id,
                    at: e.at,
                    source: e.source,
                    mime: e.mime,
                    label_skill: e.label_skill,
                    instance_page_id: pre_flag,
                    title: e.title,
                    body: e.body,
                    provenance: e.provenance,
                    ..Default::default()
                })
                .await?;
            if processed && let Some(inst) = e.instance {
                self.assign_event(&stored.event_id, &inst).await?;
            }
        }
        Ok(())
    }

    /// Load `<dir>/history.json` if present: an array of per-page CRDT
    /// snapshot timelines seeded via [`Self::seed_snapshot_history`].
    async fn seed_history_file(&self, dir: &Path) -> Result<(), IndexerError> {
        let path = dir.join("history.json");
        let raw = match std::fs::read_to_string(&path) {
            Ok(s) => s,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(source) => {
                return Err(IndexerError::SeedIo {
                    path: path.display().to_string(),
                    source,
                });
            }
        };
        let histories: Vec<SeedHistory> = serde_json::from_str(&raw)?;
        // Idempotent bootstrap: skip if any snapshots already exist.
        {
            let conn = self.conn.lock().await;
            let n: i64 = conn.query_row("SELECT count(*) FROM crdt_snapshots", [], |r| r.get(0))?;
            if n > 0 {
                return Ok(());
            }
        }
        for h in histories {
            let states: Vec<(&str, &str)> = h
                .states
                .iter()
                .map(|s| (s.taken_at.as_str(), s.markdown.as_str()))
                .collect();
            self.seed_snapshot_history(&h.page_id, &states).await?;
        }
        Ok(())
    }

    pub(crate) async fn list_markdown_paths(&self) -> Result<HashSet<String>, IndexerError> {
        let prefix = Key::new(self.tenant.as_str(), "markdown/")?;
        let keys = self.store.list(&prefix).await?;
        // `FsStore` publishes a page by writing `<page>.md.tmp` and renaming it. A process killed
        // between the two leaves the temp file behind, and it is NOT a page: indexing it would parse
        // half-written bytes (or a duplicate of a sibling), and a rewrite of the sibling renames over
        // it, so a later read of the listed path fails `not found`. (Found by the kill -9 sweep in
        // `escurel-server/tests/suite/migrate_kind_sigkill.rs`.)
        Ok(keys
            .into_iter()
            .map(|k| k.path().to_owned())
            .filter(|p| !p.ends_with(".tmp"))
            .collect())
    }

    async fn list_indexed_page_ids(&self) -> Result<HashSet<String>, IndexerError> {
        let conn = self.conn.lock().await;
        let mut stmt = conn.prepare("SELECT page_id FROM pages")?;
        let rows = stmt.query_map([], |row| row.get::<_, String>(0))?;
        let mut out = HashSet::new();
        for row in rows {
            out.insert(row?);
        }
        Ok(out)
    }

    /// Attach an external read-only DuckDB catalog onto this
    /// indexer's live connection so `[[query::*]]` stored queries
    /// (and any `[[table::ext.*]]` surface built on them) can read
    /// it via `<alias>.<table>`.
    ///
    /// Uses DuckDB's *native* `ATTACH` (no DuckLake extension for
    /// v1): `ATTACH '<source>' AS <alias> (READ_ONLY)`. The catalog
    /// is attached read-only — escurel never writes through an
    /// external lane.
    ///
    /// ## Injection defence
    ///
    /// DuckDB does not support parameter binding for `ATTACH`
    /// path/alias positions, so both are spliced into the SQL as
    /// literals. `attach_external` is admin-only, but we still
    /// validate strictly: `alias` is constrained to
    /// `[A-Za-z0-9_]+` by the caller (it is derived, not
    /// user-supplied), and `source` is rejected if it contains any
    /// character that could break out of the single-quoted string
    /// literal or stack a second statement (quotes, backslashes,
    /// semicolons, control characters). Callers should pre-validate
    /// via [`sanitize_attach_source`] / [`derive_attach_alias`];
    /// this method re-checks defensively so a future caller can't
    /// regress the boundary.
    ///
    /// # Errors
    ///
    /// Returns [`IndexerError::InvalidExternalSource`] when `source`
    /// or `alias` fails validation, and [`IndexerError::Duckdb`]
    /// when DuckDB rejects the attach (e.g. the file is not a
    /// readable database).
    pub async fn attach_external(&self, alias: &str, source: &str) -> Result<(), IndexerError> {
        if !is_valid_attach_alias(alias) {
            return Err(IndexerError::InvalidExternalSource {
                reason: "derived alias must be a non-empty [A-Za-z0-9_] identifier",
            });
        }
        if !is_safe_attach_source(source) {
            return Err(IndexerError::InvalidExternalSource {
                reason: "source path/uri contains an unsafe character \
                         (quote, backslash, semicolon, or control char)",
            });
        }
        let sql = format!("ATTACH '{source}' AS {alias} (READ_ONLY)");
        let conn = self.conn.lock().await;
        conn.execute_batch(&sql)?;
        Ok(())
    }
}

/// Derive a DuckDB catalog alias from an external `source` path/uri:
/// the file stem (last path segment, sans extension), lower-cased,
/// with any non-`[A-Za-z0-9_]` run collapsed to a single `_`.
///
/// Returns `None` when nothing usable can be derived (empty source,
/// or a stem that is all separators).
#[must_use]
pub fn derive_attach_alias(source: &str) -> Option<String> {
    // Last path segment (works for both `/` paths and bare names;
    // `s3://bucket/key.duckdb` keys also split on `/`).
    let last = source.rsplit(['/', '\\']).next().unwrap_or(source).trim();
    // Drop a single trailing extension if present.
    let stem = last.rsplit_once('.').map_or(last, |(s, _ext)| s);
    let mut out = String::with_capacity(stem.len());
    let mut prev_us = false;
    for ch in stem.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch);
            prev_us = false;
        } else if !prev_us && !out.is_empty() {
            out.push('_');
            prev_us = true;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    if out.is_empty()
        || !out
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
    {
        // DuckDB identifiers must not start with a digit when used
        // unquoted; prefix when needed rather than failing outright.
        if out.is_empty() {
            return None;
        }
        return Some(format!("ext_{out}"));
    }
    Some(out)
}

/// Whether `alias` is a safe unquoted DuckDB identifier to splice
/// into the `ATTACH ... AS <alias>` position.
#[must_use]
pub fn is_valid_attach_alias(alias: &str) -> bool {
    !alias.is_empty()
        && alias
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && alias.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Whether `source` is safe to splice into a single-quoted SQL
/// string literal in the `ATTACH '<source>'` position. Rejects any
/// quote, backslash, semicolon, or control character — the
/// characters that could close the literal, stack a statement, or
/// smuggle an escape.
#[must_use]
pub fn is_safe_attach_source(source: &str) -> bool {
    !source.is_empty()
        && !source
            .chars()
            .any(|c| c == '\'' || c == '"' || c == '\\' || c == ';' || c == '`' || c.is_control())
}

/// Recursively collect `(relpath, content)` for every `*.md` under
/// `root`. `relpath` is `dir`-relative with forward slashes (the lane
/// key convention).
fn collect_md(
    root: &Path,
    dir: &Path,
    out: &mut Vec<(String, String)>,
) -> Result<(), IndexerError> {
    let entries = std::fs::read_dir(dir).map_err(|source| IndexerError::SeedIo {
        path: dir.display().to_string(),
        source,
    })?;
    for entry in entries {
        let entry = entry.map_err(|source| IndexerError::SeedIo {
            path: dir.display().to_string(),
            source,
        })?;
        let path = entry.path();
        if path.is_dir() {
            collect_md(root, &path, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("md") {
            let content =
                std::fs::read_to_string(&path).map_err(|source| IndexerError::SeedIo {
                    path: path.display().to_string(),
                    source,
                })?;
            // Skip non-page markdown (e.g. a corpus README): an escurel
            // page always opens with a `---` frontmatter fence.
            if !content.trim_start().starts_with("---") {
                continue;
            }
            let rel = path
                .strip_prefix(root)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            out.push((rel, content));
        }
    }
    Ok(())
}

/// True if the markdown declares `kind: skill` in its frontmatter. Cheap scan of the leading
/// lines — enough to order skills before instances during a seed.
fn is_skill(content: &str) -> bool {
    content.lines().take(40).any(|l| l.trim() == "kind: skill")
}

fn hash_body(content: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(content.as_bytes());
    hex(&hasher.finalize())
}

fn hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0xf) as usize] as char);
    }
    out
}

/// One entry in a seed `events.json` array (M7).
#[derive(serde::Deserialize)]
struct SeedEvent {
    #[serde(default)]
    event_id: Option<String>,
    #[serde(default)]
    at: Option<String>,
    #[serde(default)]
    source: String,
    #[serde(default)]
    mime: String,
    #[serde(default)]
    label_skill: String,
    /// The instance this event is about (assigned when `status` is
    /// `"processed"`, else a candidate pre-flag).
    #[serde(default)]
    instance: Option<String>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    title: String,
    #[serde(default)]
    body: String,
    #[serde(default)]
    provenance: Option<serde_json::Value>,
}

/// One per-page snapshot timeline in a seed `history.json` array (M7).
#[derive(serde::Deserialize)]
struct SeedHistory {
    page_id: String,
    states: Vec<SeedHistoryState>,
}

#[derive(serde::Deserialize)]
struct SeedHistoryState {
    taken_at: String,
    markdown: String,
}

/// Extract `[[skill::id]]` wikilinks from every frontmatter field value,
/// returning each with the field key it came from. YAML parses an
/// unquoted `about: [[engagement::spine]]` as a nested flow sequence, so
/// each value is rendered back to its raw markup (`[[engagement::spine]]`)
/// and run through the same parser used on the body.
fn frontmatter_wikilinks(
    fields: &escurel_md::YamlMapping,
) -> Vec<(String, escurel_md::wikilink::WikilinkParsed)> {
    let mut out = Vec::new();
    for (k, v) in fields {
        let Some(key) = k.as_str() else { continue };
        let markup = render_yaml_markup(v);
        if !markup.contains("[[") {
            continue;
        }
        for wl in parse_wikilinks(&markup) {
            out.push((key.to_owned(), wl));
        }
    }
    out
}

/// Render a YAML value to a string that preserves `[[skill::id]]` markup:
/// a sequence becomes `[a, b]` (so a nested flow sequence reconstructs
/// `[[…]]`), scalars render raw (no quotes), mappings render their values.
fn render_yaml_markup(v: &escurel_md::YamlValue) -> String {
    use escurel_md::YamlValue as Y;
    match v {
        Y::String(s) => s.clone(),
        Y::Number(n) => n.to_string(),
        Y::Bool(b) => b.to_string(),
        Y::Null => String::new(),
        Y::Sequence(items) => {
            let inner: Vec<String> = items.iter().map(render_yaml_markup).collect();
            format!("[{}]", inner.join(", "))
        }
        Y::Mapping(m) => m
            .values()
            .map(render_yaml_markup)
            .collect::<Vec<_>>()
            .join(", "),
        Y::Tagged(t) => render_yaml_markup(&t.value),
    }
}

/// Whether a page's markdown carries `archived: true` in its frontmatter — a
/// soft-deleted (retracted) page (#300). Such pages are retained in the
/// LaneStore for audit but skipped by rebuild/seed so they stay out of the
/// derived index. A parse failure is treated as not-archived (the normal
/// index path will surface the error).
pub(crate) fn is_archived(content: &str) -> bool {
    parse(content)
        .ok()
        .and_then(|p| {
            p.frontmatter
                .fields
                .get("archived")
                .and_then(escurel_md::YamlValue::as_bool)
        })
        .unwrap_or(false)
}

/// Convert a YAML mapping into a JSON string for the `pages.frontmatter`
/// column. DuckDB's JSON type accepts any well-formed JSON text.
pub(crate) fn mapping_to_json(mapping: &escurel_md::YamlMapping) -> Result<String, IndexerError> {
    let value = escurel_md::YamlValue::Mapping(mapping.clone());
    let json = serde_json::to_string(&value)?;
    Ok(json)
}

/// Format a Vec<f32> as a DuckDB array literal `[x,y,z,...]`.
///
/// Safe to splice into SQL via `format!` — the values are `f32`s
/// rendered with `Display`, so no input strings reach the
/// statement (no injection surface). Used by the blocks insert,
/// because duckdb-rs's `params!` doesn't have a direct binding
/// for fixed-size float arrays.
pub(crate) fn format_vector_literal(v: &[f32]) -> String {
    let mut out = String::with_capacity(v.len() * 8 + 2);
    out.push('[');
    for (i, x) in v.iter().enumerate() {
        if i > 0 {
            out.push(',');
        }
        out.push_str(&format!("{x}"));
    }
    out.push(']');
    out
}

/// The id of the skill `content` defines, when it is a skill page with a
/// `backend: {kind: sql_view}` block (the only kind whose instances have search
/// projections).
fn sql_view_skill_id(content: &str) -> Option<String> {
    let parsed = escurel_md::parse(content).ok()?;
    if parsed.frontmatter.page_kind != escurel_md::PageKind::Skill {
        return None;
    }
    let fields = &parsed.frontmatter.fields;
    let kind = fields.get("backend")?.get("kind")?.as_str()?;
    if kind != "sql_view" {
        return None;
    }
    fields.get("id")?.as_str().map(str::to_owned)
}

#[cfg(test)]
mod kind_scan_tests {
    use super::is_skill;

    #[test]
    fn seed_ordering_recognises_a_skill_page_by_kind_only() {
        assert!(is_skill("---\nkind: skill\nid: a\n---\n"));
        assert!(
            !is_skill("---\ntype: skill\nid: a\n---\n"),
            "the removed key is not a skill"
        );
        assert!(!is_skill("---\nkind: instance\nskill: a\nid: b\n---\n"));
    }
}

#[cfg(test)]
mod link_precedence_tests {
    use std::sync::Arc;

    use duckdb::Connection;
    use escurel_embed::{Embedder, ZeroEmbedder};
    use escurel_storage::{FsStore, LaneStore};

    use super::Indexer;
    use crate::Migrator;

    #[tokio::test]
    async fn frontmatter_relation_wins_over_body_mention_of_same_target() {
        let store_dir = tempfile::TempDir::new().unwrap();
        let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
        let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
        let conn = Connection::open_in_memory().unwrap();
        Migrator::up(&conn).unwrap();
        let indexer = Indexer::new(store, embedder, conn, "t").unwrap();

        indexer
            .update_page(
                "markdown/skills/expectation.md",
                "---\nkind: skill\nid: expectation\ndescription: exp\n---\n# expectation\n",
            )
            .await
            .unwrap();
        indexer
            .update_page(
                "markdown/skills/decision.md",
                "---\nkind: skill\nid: decision\ndescription: dec\n---\n# decision\n",
            )
            .await
            .unwrap();
        indexer
            .update_page(
                "markdown/instances/expectation/e1.md",
                "---\nkind: instance\nskill: expectation\nid: e1\nat: \"2026-01-01T00:00:00Z\"\n---\n# e1\n",
            )
            .await
            .unwrap();
        indexer
            .update_page(
                "markdown/instances/decision/d1.md",
                "---\nkind: instance\nskill: decision\nid: d1\nat: \"2026-02-01T00:00:00Z\"\nmotivated_by: \"[[expectation::e1]]\"\n---\nBody also mentions [[expectation::e1]].\n",
            )
            .await
            .unwrap();

        let conn = indexer.conn.lock().await;
        let relation: Option<String> = conn
            .query_row(
                "SELECT relation FROM resolved_links \
                 WHERE src_page_id = 'markdown/instances/decision/d1.md' \
                   AND dst_page_id = 'markdown/instances/expectation/e1.md'",
                [],
                |row| row.get(0),
            )
            .unwrap();
        assert_eq!(relation.as_deref(), Some("motivated_by"));
    }
}
