//! The writer's optional periodic publish task (DuckLake program, PR 7).
//!
//! A ducklake writer normally publishes on demand via the
//! `publish_snapshot` admin MCP tool (`crate::mcp::tool_publish_snapshot`).
//! [`PublishTask`] is the opt-in alternative for a deployment that wants
//! the lake to stay current without an operator (or a cron) calling the
//! tool: it ticks on an interval and calls
//! [`escurel_index::snapshot::publish_lake`] every time, trusting
//! `publish_lake`'s OWN internal dirty-check (compare
//! [`escurel_index::Indexer::mutation_epoch`] against the last published
//! epoch, PR 3) to make a clean tick a cheap no-op rather than
//! duplicating that comparison here.
//!
//! Shares `last_published_epoch` with the admin tool (both are handed the
//! SAME `Arc<Mutex<Option<u64>>>` from [`crate::server::AppState`]), so a
//! manual `publish_snapshot` call and a periodic tick never race each
//! other into publishing the same epoch twice.
//!
//! On a successful (non-skipped) publish, runs the retention GC pass
//! ([`escurel_index::snapshot::gc_lake_snapshots`]) as a follow-up step —
//! same "publish, then prune" order the admin tool uses. A GC failure is
//! logged and does not fail the tick (the publish already committed).
//!
//! Same shutdown idiom as [`crate::snapshot_refresh::RefreshTask`]: a
//! `oneshot` shutdown signal + `JoinHandle`, held by the caller
//! ([`EscurelConfig::build`](crate::EscurelConfig::build)) for the
//! process lifetime and shut down alongside every other background task
//! on `SIGTERM`.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use escurel_index::IndexerHandle;
use escurel_index::snapshot::{GcOptions, LakeConfig, gc_lake_snapshots_with, publish_lake};
use tokio::sync::oneshot;
use tokio::task::JoinHandle;

/// Periodically publishes the writer's current index state to a
/// DuckLake, then prunes old snapshots down to a retention target.
pub struct PublishTask {
    handle: IndexerHandle,
    lake_cfg: LakeConfig,
    interval: Duration,
    keep: u32,
    last_published_epoch: Arc<Mutex<Option<u64>>>,
    compact_min_files: u32,
    file_retention: Duration,
}

impl PublishTask {
    /// Build a task. `last_published_epoch` SHOULD be the same
    /// `Arc<Mutex<Option<u64>>>` the `publish_snapshot` admin tool reads
    /// from `AppState`, so the two publish paths stay in sync.
    #[must_use]
    pub fn new(
        handle: IndexerHandle,
        lake_cfg: LakeConfig,
        interval: Duration,
        keep: u32,
        last_published_epoch: Arc<Mutex<Option<u64>>>,
    ) -> Self {
        Self {
            handle,
            lake_cfg,
            interval,
            keep,
            last_published_epoch,
            compact_min_files: escurel_index::snapshot::DEFAULT_APPEND_COMPACT_MIN_FILES,
            file_retention: crate::config::DEFAULT_LAKE_FILE_RETENTION,
        }
    }

    /// Rewrite a lake-backed append table only once it has this many data files (default
    /// [`escurel_index::snapshot::DEFAULT_APPEND_COMPACT_MIN_FILES`]): an idle tick then uploads nothing.
    #[must_use]
    pub fn with_compact_min_files(mut self, min_files: u32) -> Self {
        self.compact_min_files = min_files;
        self
    }

    /// Keep a retired Parquet file this long after its last snapshot expired (default
    /// [`crate::config::DEFAULT_LAKE_FILE_RETENTION`], `ESCUREL_LAKE_FILE_RETENTION_SECS`).
    #[must_use]
    pub fn with_file_retention(mut self, retention: Duration) -> Self {
        self.file_retention = retention;
        self
    }

    /// Spawn the publish/GC loop on the current Tokio runtime. Returns a
    /// [`PublishHandle`] for graceful shutdown.
    #[must_use]
    pub fn spawn(self) -> PublishHandle {
        let PublishTask {
            handle,
            lake_cfg,
            interval,
            keep,
            last_published_epoch,
            compact_min_files,
            file_retention,
        } = self;
        let (shutdown_tx, mut shutdown_rx) = oneshot::channel();
        let join = tokio::spawn(async move {
            let mut tick = tokio::time::interval(interval);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
            loop {
                tokio::select! {
                    _ = tick.tick() => {
                        let gc = GcPolicy { keep, file_retention };
                        publish_and_gc(&handle, &lake_cfg, gc, compact_min_files, &last_published_epoch)
                            .await;
                    }
                    _ = &mut shutdown_rx => break,
                }
            }
        });
        PublishHandle {
            shutdown_tx: Some(shutdown_tx),
            join,
        }
    }
}

/// One publish/GC cycle. Never panics: a publish or GC failure is logged
/// and the loop keeps running — a periodic publisher must not take the
/// writer down because the lake was briefly unreachable.
async fn publish_and_gc(
    handle: &IndexerHandle,
    lake_cfg: &LakeConfig,
    gc: GcPolicy,
    compact_min_files: u32,
    last_published_epoch: &Arc<Mutex<Option<u64>>>,
) {
    let indexer = handle.current();
    let last_epoch = *last_published_epoch
        .lock()
        .expect("last_published_epoch lock");
    // Compact the append-shaped lake tables (chat / events) FIRST, and
    // outside the corpus dirty-check below. They churn independently of
    // pages/blocks: a deployment can append thousands of chat messages
    // without the corpus changing at all, and each of those appends wrote
    // its own Parquet file (inlining is off by necessity). If compaction
    // sat behind `report.skipped` it would never run on exactly the
    // workload that needs it.
    //
    // No-op unless a surface is actually lake-backed.
    match indexer.compact_append_lake_if(compact_min_files).await {
        Ok(tables) => {
            if !tables.is_empty() {
                tracing::info!(
                    target: "escurel",
                    ?tables,
                    min_files = compact_min_files,
                    "periodic publish: compacted append tables"
                );
            }
        }
        Err(e) => tracing::warn!(
            target: "escurel",
            error = %e,
            "periodic publish: append-table compaction failed"
        ),
    }

    match publish_lake(&indexer, lake_cfg, last_epoch).await {
        Ok(report) if report.skipped => {
            tracing::debug!(target: "escurel", "periodic publish: clean, nothing to publish");
        }
        Ok(report) => {
            *last_published_epoch
                .lock()
                .expect("last_published_epoch lock") = Some(report.epoch);
            tracing::info!(
                target: "escurel",
                snapshot_id = report.snapshot_id,
                epoch = report.epoch,
                pages = report.pages,
                blocks = report.blocks,
                "periodic publish: published a new snapshot"
            );
        }
        Err(e) => tracing::warn!(
            target: "escurel",
            error = %e,
            "periodic publish: publish_lake failed"
        ),
    }

    // GC on EVERY tick, whatever happened above. Snapshots come from more
    // than the corpus publish and the compaction: every append, prune or
    // status overwrite on a lake-backed chat/events table writes one too. A
    // GC gated on "published or compacted" never ran for the runner-status
    // heartbeat (one capture + one prune per tick, never enough files to
    // compact), and the catalog kept every snapshot and retired file; each
    // DuckLake read then pulled all their statistics from the catalog
    // (docs/notes/discovered/2026-12-26-lake-gc-starved-by-heartbeat.md).
    // With nothing to expire, GC is one snapshot listing.
    collect_garbage(&indexer, lake_cfg, gc).await;
}

/// What a GC pass keeps: the newest `keep` snapshots, and retired files for `file_retention`.
#[derive(Clone, Copy)]
struct GcPolicy {
    keep: u32,
    file_retention: Duration,
}

/// Expire snapshots beyond `keep` and clean up the files only they referenced.
async fn collect_garbage(indexer: &escurel_index::Indexer, lake_cfg: &LakeConfig, gc: GcPolicy) {
    let opts = GcOptions {
        file_retention: Some(gc.file_retention),
        ..GcOptions::default()
    };
    match gc_lake_snapshots_with(indexer, lake_cfg, gc.keep, opts).await {
        Ok(pruned) => {
            if pruned > 0 {
                tracing::info!(target: "escurel", pruned, "periodic publish: pruned old snapshots");
            }
        }
        Err(e) => tracing::warn!(
            target: "escurel",
            error = %e,
            "periodic publish: gc_lake_snapshots failed"
        ),
    }
}

/// Handle to a spawned [`PublishTask`]. Signals shutdown and awaits the
/// loop task — same shape as
/// [`crate::snapshot_refresh::RefreshHandle`].
pub struct PublishHandle {
    shutdown_tx: Option<oneshot::Sender<()>>,
    join: JoinHandle<()>,
}

impl PublishHandle {
    /// Signal the loop to stop and await it.
    pub async fn shutdown(mut self) {
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        let _ = self.join.await;
    }
}
