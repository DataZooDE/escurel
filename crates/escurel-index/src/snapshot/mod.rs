//! The `IndexStore` seam (DuckLake program, PR 2).
//!
//! Splits "how the per-tenant index is opened / published / adopted"
//! away from the server boot code. Today there is exactly one
//! backend — [`SingleFileStore`], the classic single DuckDB file
//! under `<data_dir>/tenants/<tenant>/escurel.duckdb` — and this
//! module is a pure refactor: `SingleFileStore::open()` reproduces
//! the pre-seam boot sequence step for step. Snapshot-publishing
//! backends (DuckLake) land behind the same trait in a later PR.
//!
//! [`IndexerHandle`] is the companion hot-swap seam: request paths
//! capture the *current* [`Indexer`] once per request via
//! [`IndexerHandle::current`], so a background snapshot adoption can
//! [`IndexerHandle::swap`] a freshly opened indexer in without a
//! restart and without tearing an in-flight request.

mod append_lake;
mod chat_pg;
mod drafts_pg;
mod events_copy;
mod events_pg;
mod lake;
mod lease;
mod store;

use std::sync::Arc;

use arc_swap::ArcSwap;
use async_trait::async_trait;
use thiserror::Error;

use crate::indexer::{Indexer, IndexerError};
use crate::schema::MigrationError;

pub use append_lake::{
    APPEND_LAKE_ALIAS, DEFAULT_APPEND_COMPACT_MIN_FILES, attach_append_lake_sql, attach_chat_lake,
    attach_drafts_lake, attach_events_lake, compact_append_table, compact_append_tables,
    compact_append_tables_if_needed, create_chat_lake_table_sql, create_drafts_lake_table_sql,
    create_events_lake_table_sql,
};
pub use chat_pg::{CHAT_PG_ALIAS, attach_chat_pg, attach_chat_pg_sql, create_chat_pg_table_sql};
pub use drafts_pg::{
    DRAFTS_PG_ALIAS, attach_drafts_pg, attach_drafts_pg_sql, create_drafts_pg_table_sql,
};
pub use events_copy::{
    CopyTable, EVENTS_COPY_LABEL, EventsCopyOptions, EventsCopyReport, TableCopyReport, events_copy,
};
pub use events_pg::{
    EVENTS_PG_ALIAS, attach_events_pg, attach_events_pg_sql, create_events_pg_table_sql,
};
pub use lake::{
    GcOptions, LakeConfig, LakeUpgradeAction, LakeUpgradeReport, ObjectStoreSecret, PublishOptions,
    adopt_lake, adopt_lake_for_writer, attach_lake, attach_sql, gc_lake_snapshots,
    gc_lake_snapshots_with, install_load_sql, lake_downgrade, lake_upgrade,
    latest_lake_snapshot_id, publish_lake, publish_lake_with, publish_page_sync, secret_sql,
};
pub use lease::WriterLease;
pub use store::{AttachRetrievalFn, SingleFileStore};

/// Errors surfaced by an [`IndexStore`] backend.
#[derive(Debug, Error)]
pub enum SnapshotError {
    /// The local corpus is empty and the lake is not. Publishing would
    /// overwrite every lake table with nothing, and retention would then
    /// prune the Parquet behind it.
    #[error(
        "refused: publishing an empty local corpus would overwrite {lake_pages} \
         pages in the lake"
    )]
    RefusedEmptyPublish { lake_pages: i64 },

    /// The local corpus is far smaller than the lake it would overwrite: a partial index (a
    /// rebuild that was cancelled or failed half-way, a store that listed only part of the
    /// lane). Publishing it replaces every lake table wholesale and retention GC then prunes the
    /// Parquet that held the real corpus. A deliberate mass delete passes `allow_shrink`.
    #[error(
        "refused: publishing {local_pages} pages would shrink the lake's {lake_pages} pages by more \
         than half; if this is a deliberate mass delete, publish with allow_shrink"
    )]
    RefusedPartialPublish { local_pages: i64, lake_pages: i64 },

    /// The lake's page count could not be read, so neither the empty-publish nor the partial-publish guard
    /// can judge the publish. A failed read is not an empty lake: the publish is refused before any
    /// table is overwritten. (A lake that has no `pages` table yet is empty, and publishes.)
    #[error(
        "refused: could not read the lake's page count, so the publish guards cannot judge it: {source}"
    )]
    LakePagesUnreadable {
        #[source]
        source: duckdb::Error,
    },

    /// A rebuild started but did not finish (cancelled, or it failed after the truncate), so the
    /// served index is partial. Run `admin rebuild` to completion first.
    #[error(
        "refused: the index is partial (a rebuild did not finish); run `escurel admin rebuild` to completion before publishing"
    )]
    RefusedIncompleteIndex,

    /// Creating (or clearing) a directory / file under the tenant dir
    /// failed.
    #[error("creating data dir {path}: {source}")]
    DataDir {
        path: String,
        #[source]
        source: std::io::Error,
    },
    /// Opening (or cloning) the DuckDB connection failed.
    #[error("opening DuckDB at {path}: {source}")]
    DuckdbOpen {
        path: String,
        #[source]
        source: duckdb::Error,
    },
    /// Loading extensions / applying schema DDL failed.
    #[error("applying DuckDB migrations: {0}")]
    Migrate(#[from] MigrationError),
    /// Building or populating the indexer failed.
    #[error("building indexer: {0}")]
    Indexer(#[from] IndexerError),
    /// The backend does not support the requested operation (e.g. the
    /// single-file backend never publishes snapshots).
    #[error("{0}")]
    Unsupported(&'static str),
    /// A spliced lake fragment failed the guards: a [`LakeConfig`] field
    /// (unsafe character, empty value, secret/scheme mismatch, missing local
    /// data dir), or a catalog identifier that `ensure_lake_columns` was
    /// about to splice into an `ALTER TABLE`. The latter should be
    /// unreachable — those names come from our own `information_schema` —
    /// and is checked anyway rather than trusted for its provenance.
    #[error("invalid lake config: {0}")]
    InvalidLakeConfig(String),
    /// The lake's `escurel_manifest` disagrees with this reader — wrong
    /// schema version, foreign embedder `model_id`/`dim`, or data tables
    /// with no manifest at all. Fail-closed: [`adopt_lake`] returns this
    /// BEFORE loading a single row (loader-transfer precedent).
    #[error("lake incompatible: {0}")]
    LakeIncompatible(String),
    /// A lake SQL statement (INSTALL/LOAD, CREATE SECRET, ATTACH, publish
    /// transaction) failed.
    #[error("lake SQL failed: {0}")]
    LakeSql(#[from] duckdb::Error),
    /// The CRDT op-log re-homing attach (`escurel_crdt::attach_crdt_pg`,
    /// DuckLake PR 10) failed — an invalid `catalog_dsn` or a SQL error
    /// running the attach/create-table statements.
    #[error("crdt pg attach failed: {0}")]
    Crdt(#[from] escurel_crdt::Error),
    /// `events-copy` refused or failed: bad input, a destination row that differs from its source, or a
    /// verification mismatch after the insert.
    #[error("lake gc task: {0}")]
    GcTask(String),

    #[error("events copy: {0}")]
    EventsCopy(String),
}

/// A freshly opened per-tenant index: the boot-ready [`Indexer`] plus
/// (for backends that carry one) a second connection **to the same
/// DuckDB instance** for the CRDT layer.
///
/// The CRDT connection MUST be a `try_clone` of the indexer's own
/// connection — a second `Connection::open` on the same file is a
/// separate database instance whose checkpoints race the indexer's
/// (see docs/notes/discovered/2026-05-24-duckdb-second-connection-stale.md).
/// `None` when the backend has no live-CRDT surface.
pub struct OpenedIndex {
    pub indexer: Arc<Indexer>,
    pub crdt_conn: Option<duckdb::Connection>,
}

/// A snapshot adopted from the store by [`IndexStore::adopt_latest`]:
/// the reopened indexer plus the snapshot id it serves.
pub struct AdoptedIndex {
    pub indexer: Arc<Indexer>,
    pub snapshot_id: i64,
}

impl std::fmt::Debug for AdoptedIndex {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AdoptedIndex")
            .field("tenant", &self.indexer.tenant())
            .field("snapshot_id", &self.snapshot_id)
            .finish_non_exhaustive()
    }
}

/// Outcome of a lake publish ([`publish_lake`] / [`IndexStore::publish`]).
/// The single-file backend never publishes; the DuckLake path fills every
/// field from the committed lake state.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct PublishReport {
    /// Newest DuckLake snapshot id after the publish committed (`-1` when
    /// `skipped` — nothing was attached, so no snapshot was consulted).
    pub snapshot_id: i64,
    /// The [`Indexer::mutation_epoch`] this publish captured. Feed it back
    /// as `last_published_epoch` on the next call to skip clean publishes.
    pub epoch: u64,
    /// Rows published to `lake.pages` (`0` when `skipped`).
    pub pages: u64,
    /// Rows published to `lake.blocks` (`0` when `skipped`).
    pub blocks: u64,
    /// `true` when the epoch matched `last_published_epoch` and the publish
    /// was a no-op (no attach, no transaction, no snapshot).
    pub skipped: bool,
}

/// How a per-tenant index is opened at boot, published as a snapshot,
/// and re-adopted from the latest snapshot.
///
/// The single-file backend implements only [`IndexStore::open`];
/// `publish` / `adopt_latest` are the snapshot surface a
/// DuckLake-style backend fills in.
#[async_trait]
pub trait IndexStore: Send + Sync + 'static {
    /// Open (or create) the backing index and return a boot-ready
    /// [`Indexer`].
    async fn open(&self) -> Result<OpenedIndex, SnapshotError>;

    /// Publish the current state of `ix` as a durable snapshot.
    async fn publish(&self, ix: &Indexer) -> Result<PublishReport, SnapshotError> {
        let _ = ix;
        Err(SnapshotError::Unsupported(
            "single-file backend does not publish snapshots",
        ))
    }

    /// Open the newest snapshot strictly newer than `current` (the
    /// snapshot id already being served, `None` on first adoption).
    /// `Ok(None)` when there is nothing newer to adopt.
    async fn adopt_latest(
        &self,
        current: Option<i64>,
    ) -> Result<Option<AdoptedIndex>, SnapshotError> {
        let _ = current;
        Ok(None)
    }
}

/// Hot-swappable handle on the live [`Indexer`].
///
/// The gateway state holds one of these instead of a bare
/// `Arc<Indexer>`. Request paths call [`IndexerHandle::current`]
/// ONCE at dispatch entry and thread the returned `Arc<Indexer>`
/// through, so a request observes a single consistent indexer even
/// if an adoption [`IndexerHandle::swap`]s mid-flight. `fixed` wraps
/// a never-swapped indexer — today's single-file behaviour.
#[derive(Clone)]
pub struct IndexerHandle(Arc<ArcSwap<Indexer>>);

impl IndexerHandle {
    /// Wrap an indexer that (today) is never swapped.
    #[must_use]
    pub fn fixed(indexer: Arc<Indexer>) -> Self {
        Self(Arc::new(ArcSwap::new(indexer)))
    }

    /// The indexer currently being served. Capture once per request.
    #[must_use]
    pub fn current(&self) -> Arc<Indexer> {
        self.0.load_full()
    }

    /// Swap `next` in and return the previously served indexer.
    pub fn swap(&self, next: Arc<Indexer>) -> Arc<Indexer> {
        // The operator's credential policy belongs to the gateway, not to one snapshot's indexer.
        if let Some(resolver) = self.current().credential_resolver() {
            next.set_credential_resolver(resolver);
        }
        if let Some(data_root) = self.current().workspace_data_root() {
            next.set_workspace_data_root(data_root);
        }
        next.set_skill_write_policy(self.current().skill_write_policy());
        self.0.swap(next)
    }
}

impl std::fmt::Debug for IndexerHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("IndexerHandle")
            .field("tenant", &self.current().tenant())
            .finish_non_exhaustive()
    }
}
