//! Server-mode boot orchestration ([`EscurelConfig::build`]).

use std::sync::Arc;
use std::time::Duration;

use duckdb::Connection;
use escurel_admin::FsTenantStore;
use escurel_crdt::{CrdtBackend, DuckdbCrdtBackend};
use escurel_embed::Embedder;
use escurel_index::snapshot::{
    AttachRetrievalFn, SingleFileStore, WriterLease, adopt_lake, adopt_lake_for_writer,
};
use escurel_index::{Indexer, IndexerHandle};
use escurel_quota::{QuotaConfig, QuotaManager};
use escurel_storage::LaneStore;
use tokio::sync::Mutex;

use crate::config_probe::DependencyProbe;
use crate::snapshot_refresh::SharedAttaches;
use crate::{ServerConfig, serve};

use super::{
    AppendBackend, BootedServer, ConfigError, EscurelConfig, IndexBackend, RebuildIndexOnBoot,
    ServerRole,
};

/// sql_view search projections the post-boot warm-up captures at once (#855).
const SQL_VIEW_WARMUP_CONCURRENCY: usize = 3;

/// The five backend handles `EscurelConfig::build`'s (index_backend,
/// role) match produces: the hot-swap seam, the optional CRDT backend
/// (writer-only), whether this boot is a ducklake reader, and the two
/// optional background task handles (a reader's poll loop / a writer's
/// optional periodic publish loop).
type BootIndex = (
    IndexerHandle,
    Option<Arc<dyn CrdtBackend>>,
    bool,
    Option<crate::snapshot_refresh::RefreshHandle>,
    Option<crate::snapshot_publish::PublishHandle>,
);

impl EscurelConfig {
    /// Build every backend the gateway needs and `serve()` it.
    ///
    /// Degraded start: if the configured embedder fails to load
    /// (missing model, no egress, …) this does **not** abort — it
    /// logs a warning, swaps in a [`ZeroEmbedder`] placeholder, and
    /// the returned server's `/readyz` reports `embedder: false`.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] for unrecoverable wiring failures (bad
    /// data dir, DuckDB open/migrate failure, S3 / Gemini config that
    /// the build's features can't satisfy). Embedder *load* failure is
    /// recoverable and does not error here.
    pub async fn build(&self) -> Result<BootedServer, ConfigError> {
        // List cursors are signed. Unset, the key is random per process (a cursor does not survive a
        // restart and answers `invalid_cursor`); replicas of one deployment share it through this.
        if let Ok(key) = std::env::var("ESCUREL_CURSOR_KEY")
            && !key.trim().is_empty()
        {
            escurel_index::cursor::set_key(key.trim()).map_err(|_| ConfigError::InvalidValue {
                var: "ESCUREL_CURSOR_KEY",
                value: "<redacted>".to_owned(),
                reason: "at least 32 bytes are required (try `openssl rand -hex 32`)",
            })?;
        }
        // 0. Telemetry, before ANYTHING else. This used to be the last
        // thing `serve` did, at the very end of boot — meaning every
        // log line from the rest of this function (DuckLake attach,
        // the writer lease, #563's boot-time lake adoption) was
        // silently dropped: no subscriber existed yet to capture it.
        // Discovered chasing exactly that — a genuinely-firing log
        // statement that never appeared anywhere. `install_telemetry`
        // only needs `self.version` (a plain field, not something
        // this boot computes), so there's no reason it can't run
        // first. The guard is threaded through to `serve` at the end
        // of this fn instead of installed a second time there.
        let telemetry_guard =
            crate::server::install_telemetry_with_format(&self.version, self.resolve_json_logs());
        if self.mode != crate::local_mode::ServerMode::Local {
            super::warn_if_cursor_key_unset();
        }

        if self.mode == crate::local_mode::ServerMode::Local {
            return self.build_local(telemetry_guard).await;
        }

        // 1. Data dir on the host volume (and the DuckDB home).
        self.ensure_data_dir()?;

        // 2. LaneStore.
        let store = self.build_lane_store().await?;

        // #247: the served tenant's spec is the source of truth for its
        // embedding provider, quota override, and lifecycle status. Load it
        // (if any) so the embedder honours the tenant's declared provider —
        // not just the gateway env default — and quotas/status take effect.
        let tenant_spec = self.load_served_tenant_spec().await;

        // 3. Embedder behind the reloadable seam. Load failure is
        //    degraded-start, not fatal. The effective config folds in the
        //    tenant's `embedding_provider` when it declares one.
        let embed_cfg = self.with_tenant_embedding(tenant_spec.as_ref());
        let embedder = Arc::new(embed_cfg.build_embedder().await?);

        // 4. Per-tenant DuckDB via the `IndexStore` seam (DuckLake PR 2).
        //    `SingleFileStore::open()` reproduces the classic boot sequence
        //    verbatim: open/create the file, migrate if fresh, `try_clone`
        //    the CRDT connection off the same instance, build the indexer,
        //    fresh-only rebuild, optional seed, meta-skill. See
        //    `escurel_index::snapshot::SingleFileStore` (and
        //    docs/notes/discovered/2026-05-26-server-binary-crdt-second-connection.md
        //    for why the CRDT connection must be a clone, not a re-open).
        // Validate the configured tenant id before it is joined into
        // a filesystem path. `ESCUREL_TENANT=../other` would
        // otherwise escape the tenant root and open a DuckDB file
        // outside it. The admin RPCs already gate tenant ids; the
        // binary's own configured tenant needs the same guard
        // (codex pre-v1 review).
        escurel_admin::validate_tenant_id(&self.tenant).map_err(|_| ConfigError::InvalidValue {
            var: "ESCUREL_TENANT",
            value: self.tenant.clone(),
            reason: "invalid tenant id (must be lowercase ascii / digit / '-' / '_', 1-64 chars)",
        })?;

        let tenant_dir = self.data_dir.join("tenants").join(&self.tenant);

        // Retrieval-attach hook: runs inside `open()` at exactly the point
        // the inline boot used to call `attach_retrieval` (after
        // `Indexer::new`, before the fresh-boot rebuild). It attaches a
        // second-stage cross-encoder when `[retrieval].rerank` is on (issue
        // #215) and/or Matryoshka two-pass vector search when
        // `[retrieval].two_pass` is on (issue #218). A reranker load failure
        // is degraded-start — log + run without rerank, never fatal —
        // mirroring the embedder.
        let attach_cfg = self.clone();
        let attach: AttachRetrievalFn = Arc::new(move |base: Indexer| {
            let cfg = attach_cfg.clone();
            Box::pin(async move {
                let base = base
                    .with_rows_query_timeout(cfg.rows_query_timeout)
                    .with_sql_connect_timeout(cfg.sql_connect_timeout);
                // The operator's credential/egress policy goes on BEFORE the fresh-boot rebuild and the
                // lake adopt rebuild the SQL views: a binding already in storage (written before the
                // policy, or under a wider one) is judged by today's policy, not re-attached unchecked.
                base.set_credential_resolver(Arc::new(
                    crate::credential_policy::ServerCredentialPolicy::new(
                        cfg.egress.clone(),
                        &cfg.tenant,
                    ),
                ));
                cfg.attach_retrieval(base).await
            })
        });

        // The remote store mirror: open it, and put the sequencing guard on
        // the lane so a mirrored page cannot be written past the mirror.
        // Without `ESCUREL_MIRROR_*` the lane is left exactly as it was.
        let mirror = match self.mirror.as_ref() {
            Some(cfg) => Some(super::mirror::build_mirror(cfg, &tenant_dir, &self.tenant)?),
            None => None,
        };
        let mirror_directory = match self.mirror.as_ref() {
            Some(cfg) => super::mirror::build_directory(cfg)?,
            None => None,
        };
        let store: Arc<dyn LaneStore> = match mirror.as_ref() {
            Some(m) => Arc::new(escurel_storage::SequencedLaneStore::new(
                store,
                m.scope().lane_guard(),
            )),
            None => store,
        };

        let single_file = SingleFileStore {
            tenant_dir,
            // `Always` drops the DuckDB (a rebuildable cache) + its WAL — the
            // container default, replacing the old shell `rm *.duckdb`
            // ENTRYPOINT hack. `IfMissing` (default) keeps an existing index
            // for a fast, re-embed-free restart.
            rebuild_on_boot: self.rebuild_index_on_boot == RebuildIndexOnBoot::Always,
            store: Arc::clone(&store),
            embedder: Arc::clone(&embedder) as Arc<dyn Embedder>,
            tenant: self.tenant.clone(),
            contextualize: self.ingest_contextualize,
            attach_retrieval: Some(attach),
            seed_dir: self.seed_dir.clone(),
        };
        // Branch on (index_backend, role) — the DuckLake PR 6 decision
        // table:
        //   (SingleFile, *)     → today's boot, unchanged (PR 2's
        //                         zero-behaviour-change guarantee).
        //   (DuckLake, Writer)  → today's boot PLUS an idempotent `ATTACH`
        //                         on the indexer's own connection, so a
        //                         later publish (an admin tool — NOT built
        //                         in this PR) never pays a fresh attach.
        //                         The writer still owns bootstrap
        //                         (CRDT/chat, seed, meta-skill); re-homing
        //                         those off the writer is Phase B, out of
        //                         scope here.
        //   (DuckLake, Reader)  → NO local single-file DuckDB. A
        //                         synchronous `adopt_lake` runs BEFORE the
        //                         HTTP listener binds — boot fails if the
        //                         lake has never been published or is
        //                         incompatible, the same "not available
        //                         until built" semantics the single-file
        //                         path already has — then a `RefreshTask`
        //                         keeps the served snapshot current
        //                         without a restart. No CRDT/chat/seed/
        //                         meta-skill (Phase B, again out of scope).
        // Shared between the `publish_snapshot` admin tool and an
        // optional periodic `PublishTask` (DuckLake PR 7) so neither
        // re-publishes an epoch the other just published. Built
        // unconditionally — inert (never read) on every non-ducklake-
        // writer boot shape.
        let last_published_epoch = Arc::new(std::sync::Mutex::new(None));
        // Held single-writer lease (#371); assigned only on the
        // ducklake-writer + Postgres-catalog boot shape below, carried
        // out on `BootedServer` so it lives exactly as long as the
        // process serves writes.
        let mut writer_lease_guard: Option<WriterLease> = None;
        let (indexer_handle, crdt_backend, reader_mode, refresh_handle, publish_handle): BootIndex =
            match (self.index_backend, self.role) {
                (IndexBackend::DuckLake, ServerRole::Reader) => {
                    let lake_cfg = self.lake.as_ref().expect(
                        "ESCUREL_INDEX_BACKEND=ducklake always carries a LakeConfig \
                     (EscurelConfig::from_env validated this)",
                    );
                    let adopted = crate::boot_progress::with_progress(
                        "adopt the lake",
                        adopt_lake(
                            lake_cfg,
                            Arc::clone(&store),
                            Arc::clone(&embedder) as Arc<dyn Embedder>,
                            &self.tenant,
                            None,
                        ),
                    )
                    .await?
                    .ok_or_else(|| ConfigError::InvalidValue {
                        var: "ESCUREL_DUCKLAKE_CATALOG_DSN",
                        value: lake_cfg.catalog_dsn.clone(),
                        reason: "lake has never been published; a reader cannot boot from an \
                             empty lake — publish from a writer first",
                    })?;
                    // Phase B (DuckLake PR 8): a reader gets read-write
                    // access to the shared chat Postgres table, reusing
                    // `catalog_dsn` — no separate config. Only when the
                    // catalog is genuinely Postgres (`is_pg_catalog`); a
                    // DuckDB-file catalog (dev/test-only shape; production
                    // per ADR-0009 is always Postgres) has no Postgres
                    // database to attach into, so chat falls back to the
                    // adopted-but-ephemeral local `chat_messages` table in
                    // that shape — acceptable, it never has durable rows
                    // to begin with on a reader.
                    // Phase B (DuckLake PR 9): the reader ALSO gets
                    // read-write access to the shared events Postgres
                    // table — same rationale, same `is_pg_catalog` gate,
                    // same `catalog_dsn` reuse as chat above.
                    // Phase B (DuckLake PR 10): the reader ALSO gets a
                    // live CRDT backend over the shared op-log/snapshot
                    // Postgres tables — same `is_pg_catalog` gate, same
                    // `catalog_dsn` reuse. TWO independent attaches, per
                    // `Indexer::attach_crdt_pg`'s doc: one on the
                    // indexer's own connection (so `list_snapshots` can
                    // read it), one on a fresh connection dedicated to the
                    // `DuckdbCrdtBackend` session-actor path — mirrors the
                    // writer's "own connection for chat/events, separate
                    // `crdt_conn` for the session actor" split, just
                    // without a local single-file connection to clone
                    // from (a reader has none — CRDT here never touches
                    // local tables, only the attached Postgres ones, so a
                    // bare in-memory connection is sufficient).
                    let mut reader_crdt_backend: Option<Arc<dyn CrdtBackend>> = None;
                    // Handed to the RefreshTask below so every re-adopt
                    // re-applies the same attaches — a refresh swap
                    // builds a brand-new indexer, and without this the
                    // reader silently lost its shared chat/events/CRDT
                    // surfaces on the first refresh (immediately, for a
                    // lake-backed append surface: its CREATE TABLE at
                    // boot advances the lake snapshot).
                    let mut refresh_shared_attaches: Option<SharedAttaches> = None;
                    if lake_cfg.is_pg_catalog() {
                        // CRDT uses `crdt_pg_dsn`, which defaults to the
                        // catalog DSN but can point elsewhere — see the
                        // field's doc on `EscurelConfig`.
                        let crdt_dsn = self.crdt_pg_dsn.as_deref().unwrap_or(&lake_cfg.catalog_dsn);
                        match self.chat_backend {
                            AppendBackend::Postgres => {
                                adopted
                                    .indexer
                                    .attach_chat_pg(&lake_cfg.catalog_dsn)
                                    .await?;
                            }
                            // A SECOND, read-write attach of the lake under
                            // its own alias — the corpus attach above stays
                            // READ_ONLY (spike S3).
                            AppendBackend::DuckLake => {
                                adopted.indexer.attach_chat_lake(lake_cfg).await?;
                            }
                        }
                        match self.events_backend {
                            AppendBackend::Postgres => {
                                adopted
                                    .indexer
                                    .attach_events_pg(&lake_cfg.catalog_dsn)
                                    .await?;
                            }
                            AppendBackend::DuckLake => {
                                adopted.indexer.attach_events_lake(lake_cfg).await?;
                            }
                        }
                        // Drafts follow the events selector deliberately: no
                        // separate knob, because a deployment with shared events
                        // and Local drafts loses its review queue on rollout.
                        match self.events_backend {
                            AppendBackend::Postgres => {
                                adopted
                                    .indexer
                                    .attach_drafts_pg(&lake_cfg.catalog_dsn)
                                    .await?;
                            }
                            AppendBackend::DuckLake => {
                                adopted.indexer.attach_drafts_lake(lake_cfg).await?;
                            }
                        }
                        adopted.indexer.attach_crdt_pg(crdt_dsn).await?;
                        refresh_shared_attaches = Some(SharedAttaches {
                            chat: self.chat_backend,
                            events: self.events_backend,
                            crdt_pg_dsn: Some(crdt_dsn.to_owned()),
                        });

                        let crdt_conn = Connection::open_in_memory().map_err(|source| {
                            ConfigError::DuckdbOpen {
                                path: "<in-memory ducklake-reader crdt connection>".to_owned(),
                                source,
                            }
                        })?;
                        let backend = DuckdbCrdtBackend::new(Arc::new(Mutex::new(crdt_conn)));
                        backend
                            .attach_shared_pg(crdt_dsn, &self.tenant)
                            .await
                            .map_err(ConfigError::CrdtPg)?;
                        reader_crdt_backend = Some(Arc::new(backend));
                    }
                    let handle = IndexerHandle::fixed(adopted.indexer);
                    let mut refresh_task = crate::snapshot_refresh::RefreshTask::new(
                        handle.clone(),
                        lake_cfg.clone(),
                        Arc::clone(&store),
                        Arc::clone(&embedder) as Arc<dyn Embedder>,
                        self.tenant.clone(),
                        Duration::from_secs(self.snapshot_refresh_secs),
                        Some(adopted.snapshot_id),
                    );
                    if let Some(shared) = refresh_shared_attaches {
                        refresh_task = refresh_task.with_shared_attaches(shared);
                    }
                    let refresh = refresh_task.spawn();
                    (handle, reader_crdt_backend, true, Some(refresh), None)
                }
                (backend, _writer_role) => {
                    let opened = crate::boot_progress::open_index(&single_file).await?;
                    let indexer = opened.indexer;
                    if let Some(pages) = indexer.legacy_quarantine() {
                        tracing::error!(
                            target: "escurel",
                            tenant = %indexer.tenant(),
                            legacy_pages = pages.len(),
                            "tenant QUARANTINED: it holds pages with the removed `type:` page-kind key \
                             and serves nothing but `migrate_kind`; run `escurel admin migrate-kind \
                             --tenant {} --apply`",
                            indexer.tenant()
                        );
                    }
                    // The embedding model is part of the index's identity: a
                    // changed model re-embeds here instead of mixing spaces.
                    // A failed re-embed leaves the recorded vectors serving, so
                    // it fails the boot only when the operator required the
                    // embedder; otherwise it is the degraded start it already is.
                    if indexer.legacy_quarantine().is_none()
                        && let Err(error) =
                            super::embedding::reconcile_embedding_space(&indexer).await
                    {
                        if self.embedder_required {
                            return Err(error.into());
                        }
                        // Degrade, do not keep the new model: it would embed
                        // queries and writes in a space the index is not in.
                        embedder.degrade(self.embedding_dim);
                        tracing::error!(
                            target: "escurel",
                            tenant = %indexer.tenant(),
                            %error,
                            "re-embedding into the configured model failed; the embedder is \
                             DEGRADED (semantic search off, /readyz embedder=false) and the \
                             index keeps its recorded vectors. The staged vectors are kept; \
                             `embedding_reload` or the next boot resumes"
                        );
                    }
                    for (page, why) in indexer.skipped_pages() {
                        tracing::warn!(
                            target: "escurel",
                            tenant = %indexer.tenant(),
                            page = %page,
                            reason = %why,
                            "boot rebuild SKIPPED an unparsable page (left untouched in the lane; \
                             fix or remove it, then run `escurel admin rebuild`)"
                        );
                    }
                    let crdt_conn = opened
                        .crdt_conn
                        .expect("SingleFileStore::open always returns a CRDT connection");

                    // CRDT backend over a SECOND CONNECTION TO THE SAME INSTANCE
                    // (cloned inside `open()` before the write connection moved
                    // into the indexer) — not a second `Connection::open`,
                    // which would be a separate instance that clobbers chat
                    // writes on checkpoint.
                    //
                    // Kept as the CONCRETE type (not yet `Arc<dyn
                    // CrdtBackend>`) until after the `is_pg_catalog` branch
                    // below — `attach_shared_pg` (DuckLake PR 10) is only on
                    // `DuckdbCrdtBackend` itself, not the trait, and needs to
                    // run before the backend is handed out.
                    let crdt_backend_concrete =
                        DuckdbCrdtBackend::new(Arc::new(Mutex::new(crdt_conn)));

                    let mut publish_task_handle = None;
                    if backend == IndexBackend::DuckLake {
                        // Writer: attach the lake idempotently on the
                        // indexer's own connection (`ATTACH IF NOT EXISTS`)
                        // so a later publish never pays a fresh attach.
                        // Fail-closed: a broken lake config fails the boot,
                        // same posture as the reader's synchronous adopt.
                        let lake_cfg = self.lake.as_ref().expect(
                            "ESCUREL_INDEX_BACKEND=ducklake always carries a LakeConfig \
                         (EscurelConfig::from_env validated this)",
                        );

                        // Single-writer lease (#371): taken BEFORE the
                        // lake attach, so the losing replica of a
                        // two-writer misconfiguration never touches the
                        // catalog as a writer at all. Advisory lock on
                        // the catalog database, held for the process
                        // lifetime (`BootedServer::writer_lease`),
                        // released with the session on stop/crash — the
                        // Kamal STOP-FIRST redeploy hands over cleanly.
                        // Postgres catalogs only: a DuckDB-file catalog
                        // is the single-process dev/test shape and has
                        // no server to hold a lock on.
                        if self.writer_lease && lake_cfg.is_pg_catalog() {
                            match WriterLease::acquire(&lake_cfg.catalog_dsn).await {
                                Ok(Some(lease)) => writer_lease_guard = Some(lease),
                                Ok(None) => return Err(ConfigError::WriterLeaseHeld),
                                Err(e) => {
                                    return Err(ConfigError::WriterLeaseAcquire {
                                        reason: e.to_string(),
                                    });
                                }
                            }
                        }
                        // Over a slow filesystem (Drive) the attach and the adopt below each take minutes
                        // and used to say nothing; `with_progress` logs the phase every 30 s.
                        crate::boot_progress::with_progress(
                            "attach the lake",
                            indexer.attach_lake(lake_cfg),
                        )
                        .await?;

                        // #563: adopt whatever the lake already durably
                        // holds BEFORE this writer can serve or the
                        // periodic publish task's first tick can fire.
                        // Without this, a fresh writer boot's local
                        // corpus is just the reseeded meta-skill page,
                        // and that first tick's full-overwrite publish
                        // (`CREATE OR REPLACE TABLE lake.X AS SELECT *
                        // FROM X`) destroys everything only the lake
                        // remembered — see #563 for the finding this
                        // closes. Fail-closed: same posture the reader's
                        // synchronous adopt already takes (a writer that
                        // cannot verify what's already durable must not
                        // start serving).
                        let adopted_snapshot_id = crate::boot_progress::with_progress(
                            "adopt the lake's content",
                            adopt_lake_for_writer(&indexer, embedder.as_ref()),
                        )
                        .await?;
                        // The lane scan above cannot see a STALE LAKE: the adopt just replaced the
                        // local index with the lake's corpus, which an older writer published with
                        // the removed `type:` key. Quarantine rather than serve it silently;
                        // `migrate_kind --apply` re-derives the index from the lane and republishes.
                        if indexer.quarantine_stale_adopted_lake().await?
                            && let Some(pages) = indexer.legacy_quarantine()
                        {
                            tracing::error!(
                                target: "escurel",
                                tenant = %indexer.tenant(),
                                legacy_pages = pages.len(),
                                "tenant QUARANTINED: the lake holds a stale corpus with the removed \
                                 `type:` page-kind key; run `escurel admin migrate-kind --tenant {} \
                                 --apply` (it re-derives the index from the lane and republishes the lake)",
                                indexer.tenant()
                            );
                        }
                        if let Some(snapshot_id) = adopted_snapshot_id {
                            // The adopted state IS the lake's current
                            // published state as of THIS moment — read
                            // mutation_epoch now (not assumed to be 0:
                            // boot bootstrapping before this point, e.g.
                            // meta-skill seeding, may already have
                            // bumped it) and seed last_published_epoch to
                            // match. Without this the first periodic
                            // tick's dirty-check (`last_published_epoch
                            // == Some(epoch)`) never matches and
                            // republishes pointlessly — harmless now
                            // that local truly mirrors the lake, but
                            // wasted snapshot/GC churn on every boot.
                            let epoch_at_adopt = indexer.mutation_epoch();
                            *last_published_epoch
                                .lock()
                                .expect("last_published_epoch lock") = Some(epoch_at_adopt);
                            tracing::info!(
                                snapshot_id,
                                epoch_at_adopt,
                                "writer boot: adopted existing lake content before serving"
                            );
                            // The adopt re-created the SQL views but not their search
                            // projections (local cache; this DuckDB is fresh per boot).
                            // Capture them in the background: one source scan per view,
                            // on its own connection, so serving does not wait for it.
                            // Until a view's projection lands, the SQL lane has no
                            // candidate for it; it never falls back to scanning.
                            let warm = Arc::clone(&indexer);
                            tokio::spawn(async move {
                                let t = std::time::Instant::now();
                                match warm
                                    .refresh_search_projections_concurrent(
                                        SQL_VIEW_WARMUP_CONCURRENCY,
                                    )
                                    .await
                                {
                                    Ok(report) => tracing::info!(
                                        target: "escurel",
                                        elapsed_ms = t.elapsed().as_millis() as u64,
                                        captured = report.captured.len(),
                                        failed = report.failed.len(),
                                        skipped_no_columns = report.skipped.len(),
                                        "writer boot: sql_view search projections captured"
                                    ),
                                    Err(e) => tracing::warn!(
                                        target: "escurel",
                                        error = %e,
                                        "writer boot: sql_view search projections not captured"
                                    ),
                                }
                            });
                        }

                        // Phase B (DuckLake PR 8): the writer ALSO moves
                        // onto the shared chat Postgres table — chat
                        // re-homing is symmetric across every replica, not
                        // reader-only — reusing the same catalog_dsn (see
                        // the reader arm above for the `is_pg_catalog`
                        // rationale).
                        // Phase B (DuckLake PR 9): the writer ALSO moves
                        // onto the shared events Postgres table — events
                        // re-homing is symmetric across every replica,
                        // same as chat above.
                        // Phase B (DuckLake PR 10): the writer ALSO moves
                        // its CRDT op-log/snapshots onto the shared
                        // Postgres tables — TWO attaches (see the field doc
                        // on `Indexer::crdt_pg_backend`): one on the
                        // indexer's own connection (so `list_snapshots`
                        // reads the shared table), one on
                        // `crdt_backend_concrete`'s own connection (so the
                        // live-session actor path does).
                        if lake_cfg.is_pg_catalog() {
                            // CRDT uses `crdt_pg_dsn` (defaults to the
                            // catalog DSN) — see the field doc on
                            // `EscurelConfig`.
                            let crdt_dsn =
                                self.crdt_pg_dsn.as_deref().unwrap_or(&lake_cfg.catalog_dsn);
                            match self.chat_backend {
                                AppendBackend::Postgres => {
                                    indexer.attach_chat_pg(&lake_cfg.catalog_dsn).await?;
                                }
                                AppendBackend::DuckLake => {
                                    indexer.attach_chat_lake(lake_cfg).await?;
                                }
                            }
                            match self.events_backend {
                                AppendBackend::Postgres => {
                                    indexer.attach_events_pg(&lake_cfg.catalog_dsn).await?;
                                }
                                AppendBackend::DuckLake => {
                                    indexer.attach_events_lake(lake_cfg).await?;
                                }
                            }
                            match self.events_backend {
                                AppendBackend::Postgres => {
                                    indexer.attach_drafts_pg(&lake_cfg.catalog_dsn).await?;
                                }
                                AppendBackend::DuckLake => {
                                    indexer.attach_drafts_lake(lake_cfg).await?;
                                }
                            }
                            indexer.attach_crdt_pg(crdt_dsn).await?;
                            crdt_backend_concrete
                                .attach_shared_pg(crdt_dsn, &self.tenant)
                                .await
                                .map_err(ConfigError::CrdtPg)?;
                        }

                        // Optional periodic publish (PR 7): explicit `0`
                        // (or unset with no lake-backed append surface)
                        // keeps corpus publishing manual-only via the
                        // `publish_snapshot` admin tool.
                        //
                        // A lake-backed chat/events surface changes the
                        // UNSET default only: the same task also compacts
                        // the append-shaped tables, and without it every
                        // append leaves its own Parquet file on the object
                        // store forever (inlining is off by necessity, and
                        // ducklake's own compaction calls are no-ops — see
                        // docs/notes/discovered/2026-07-25-ducklake-multiwriter-and-compaction.md).
                        // An operator's explicit `0` still wins (#372):
                        // publish cadence times `ESCUREL_SNAPSHOT_KEEP` is
                        // the lake's parquet retention window, so it must
                        // never be overridden silently — warn instead.
                        let needs_compaction = self.chat_backend == AppendBackend::DuckLake
                            || self.events_backend == AppendBackend::DuckLake;
                        let publish_secs = super::env::resolve_publish_secs(
                            self.snapshot_publish_secs,
                            needs_compaction,
                        );
                        if publish_secs == 0 && needs_compaction {
                            tracing::warn!(
                                msg = "snapshot publish disabled by explicit \
                                       ESCUREL_SNAPSHOT_PUBLISH_SECS=0; lake-backed \
                                       append tables will NOT be compacted — every \
                                       append keeps its own parquet file until a \
                                       manual publish_snapshot",
                                "periodic publish disabled with lake-backed appends"
                            );
                        }
                        if publish_secs > 0 {
                            let handle = IndexerHandle::fixed(Arc::clone(&indexer));
                            publish_task_handle = Some(
                                crate::snapshot_publish::PublishTask::new(
                                    handle,
                                    lake_cfg.clone(),
                                    Duration::from_secs(publish_secs),
                                    self.snapshot_keep,
                                    Arc::clone(&last_published_epoch),
                                )
                                .with_compact_min_files(self.append_compact_min_files)
                                .spawn(),
                            );
                        }
                    }

                    let crdt_backend: Arc<dyn CrdtBackend> = Arc::new(crdt_backend_concrete);
                    (
                        IndexerHandle::fixed(indexer),
                        Some(crdt_backend),
                        false,
                        None,
                        publish_task_handle,
                    )
                }
            };

        // 4a. The mirror's start check: the target is the ledger's, the folder
        //     is ours (its ownership marker claimed), and a probe writes,
        //     reads, replaces, is refused, moves and deletes a test file.
        //     Wrong credentials or another target stop the start; a store that
        //     is only down (with a ledger) starts read only.
        if let Some(m) = mirror.as_ref() {
            // The working copy: a first start with an empty folder copies
            // the pages it holds there (after serving starts).
            let indexer = indexer_handle.current();
            let wc = crate::mirror_write::IndexerWorkingCopy::new(&indexer, None);
            match m.start_with_working_copy(&wc).await {
                Ok(report) => {
                    for notice in &report.notices {
                        tracing::warn!(target: "escurel", notice = %notice, "mirror start");
                    }
                    tracing::info!(target: "escurel", access = report.access.as_str(), reason = ?report.access.reason(), "mirror: start check done");
                }
                Err(e) => {
                    tracing::error!(target: "escurel", error = %e, "mirror: the start check refused");
                    return Err(ConfigError::InvalidValue {
                        var: "ESCUREL_MIRROR_REMOTE",
                        value: m.remote().backend().to_owned(),
                        reason: "the remote store's start check refused (see the log)",
                    });
                }
            }
        }

        // 4b. Finish or abandon remote writes a crash left in the mirror's
        //     journal, before anything is served, once the folder is ours.
        if let Some(m) = mirror.as_ref().filter(|m| m.claimed()) {
            let gate = tokio::sync::Mutex::new(());
            crate::mirror_write::recover(m, &indexer_handle.current(), &gate, None)
                .await
                .map_err(|e| {
                    tracing::error!(target: "escurel", error = %e, "mirror recovery failed");
                    ConfigError::InvalidValue {
                        var: "ESCUREL_MIRROR_REMOTE",
                        value: m.remote().backend().to_owned(),
                        reason: "the mirror's journal could not be read for recovery",
                    }
                })?;
        }

        // 5. OIDC verifier (only when an issuer is configured).
        let verifier = self.build_verifier();

        // 6. Quota + tenant store. Per-tenant overrides (#247) come from the
        //    served tenant's spec; absent → gateway defaults.
        let quota_mgr = QuotaManager::new(QuotaConfig::defaults());
        if let Some(over) = tenant_spec.as_ref().and_then(|s| s.quotas) {
            quota_mgr.set_for_tenant(
                &self.tenant,
                super::apply_quota_override(QuotaConfig::defaults(), over),
            );
        }
        let quota = Some(Arc::new(quota_mgr));
        let tenant_store = Arc::new(FsTenantStore::new(self.data_dir.join("tenants")));
        // #247: cache the served tenant's suspend flag for the dispatch gate.
        let tenant_suspended = Arc::new(std::sync::atomic::AtomicBool::new(matches!(
            tenant_spec.as_ref().map(|s| s.status),
            Some(escurel_admin::TenantStatus::Suspended)
        )));

        // 7. Readiness probe over the live dependencies.
        // Zero-vector embeddings (explicit `zero`, or `gemini` without a key) leave lexical search
        // working and semantic search inert: say so on /readyz and /metrics instead of only in a
        let unauthenticated_exposed =
            self.auth.is_none() && !listener_is_loopback(&self.listen_http);
        if unauthenticated_exposed {
            tracing::warn!(
                target: "escurel",
                listen = %self.listen_http,
                "AUTHENTICATION IS DISABLED and the HTTP listener is not loopback: every caller who \
                 can reach it is a tenant ADMIN (read, write, run). Set ESCUREL_AUTH_OIDC_ISSUER, \
                 or bind to 127.0.0.1 behind an authenticating proxy"
            );
        }
        let readiness = Arc::new(
            DependencyProbe::new(
                Arc::clone(&store),
                Arc::clone(&embedder),
                self.tenant.clone(),
            )
            .with_indexer(indexer_handle.clone())
            .with_embedding_provider(embed_cfg.embedding_provider.name())
            .with_unauthenticated_exposed(unauthenticated_exposed),
        );

        let server_config = ServerConfig {
            // Per-instance write ACL (`ESCUREL_WRITE_ACL`): enforce (default) |
            // log | off. Env-only (no TOML key) so it can be flipped at deploy
            // without a config-file change; read via the config source in `from_source`.
            write_acl: self.write_acl,
            skill_write_policy: self.skill_write_policy.clone(),
            event_acl: crate::EventAclMode::from_env(),
            role_tools: self
                .auth
                .as_ref()
                .map(|a| a.role_tools.clone())
                .unwrap_or_default(),
            bridge_chat_skill: self.auth.as_ref().map_or_else(
                || escurel_types::bridge::DEFAULT_CHAT_SKILL.to_owned(),
                |a| a.bridge_chat_skill.clone(),
            ),
            toolcall_detail: crate::ToolcallDetailMode::from_env(),
            // Skill-page `autonomy:` lint (`ESCUREL_AUTONOMY_LINT`): off
            // (default) | log | enforce. Same env-only rollout, for the same
            // reason — refusing writes over a field that has been free-form
            // until now needs a dark rung and an observed rung first.
            autonomy_lint: crate::AutonomyLintMode::from_env(),
            egress: self.egress.clone(),
            listen: self.listen_http.clone(),
            version: self.version.clone(),
            readiness,
            // The hard tenant boundary is driven by the configured tenant,
            // independent of the indexer, so it holds for every route.
            served_tenant: Some(self.tenant.clone()),
            indexer: Some(indexer_handle),
            mirror_sync: mirror
                .as_ref()
                .and(self.mirror.as_ref())
                .and_then(|m| m.sync_every),
            mirror,
            mirror_directory,
            verifier,
            signer: self.build_signer()?,
            bridge_mint: self.bridge_mint.clone(),
            minted_run_sweep: None,
            quota,
            tenant_store: Some(tenant_store),
            crdt_backend,
            // A ducklake reader has no local write surface: no CRDT/chat,
            // no per-instance page edits, no event bus (Phase B — re-
            // homing those off the writer — is out of scope for this
            // PR). `dispatch_tools_call` consults this to reject the
            // mutating / chat-and-CRDT tool surface with a typed error
            // instead of silently misbehaving against an absent backend.
            reader_mode,
            // DuckLake publish/GC surface (PR 7): `None` for the
            // single-file backend, so `publish_snapshot` refuses with a
            // typed precondition error rather than running against a
            // backend that never publishes.
            lake: self.lake.clone(),
            snapshot_keep: self.snapshot_keep,
            last_published_epoch: Arc::clone(&last_published_epoch),
            // Hot-reload seam: the live embedder plus a factory that
            // rebuilds it from this config on demand. The
            // `embedding_reload` admin RPC retries a degraded-start
            // model load by calling the factory and swapping the
            // result into `embedder`.
            embedder_reload: Some(Arc::clone(&embedder)),
            embedder_factory: Some(embed_cfg.embedder_factory()),
            tenant_suspended,
            // #246 eager per-edit improvement: opt-in via env, off by default.
            emit_edit_events: std::env::var("ESCUREL_EMIT_EDIT_EVENTS")
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false),
            run_progress_keep: match std::env::var("ESCUREL_RUN_PROGRESS_KEEP") {
                Ok(raw) if !raw.trim().is_empty() => {
                    raw.trim().parse::<usize>().ok().filter(|n| *n >= 1).ok_or(
                        ConfigError::InvalidValue {
                            var: "ESCUREL_RUN_PROGRESS_KEEP",
                            value: raw,
                            reason: "expected a positive integer",
                        },
                    )?
                }
                _ => crate::mcp::DEFAULT_RUN_PROGRESS_KEEP,
            },
            run_transcript_retention: super::env::run_transcript_retention(
                std::env::var("ESCUREL_RUN_TRANSCRIPT_RETENTION_DAYS").ok(),
            )?,
            fts_refresh: self.fts_refresh,
            shutdown_drain: match std::env::var("ESCUREL_SHUTDOWN_DRAIN_SECS") {
                Ok(raw) if !raw.trim().is_empty() => std::time::Duration::from_secs(
                    raw.trim().parse::<u64>().ok().filter(|n| *n >= 1).ok_or(
                        ConfigError::InvalidValue {
                            var: "ESCUREL_SHUTDOWN_DRAIN_SECS",
                            value: raw,
                            reason: "expected a positive number of seconds",
                        },
                    )?,
                ),
                _ => crate::server::DEFAULT_SHUTDOWN_DRAIN,
            },
            event_claim_boot_grace: match std::env::var("ESCUREL_EVENT_CLAIM_BOOT_GRACE_SECS") {
                Ok(raw) if !raw.trim().is_empty() => {
                    std::time::Duration::from_secs(raw.trim().parse::<u64>().map_err(|_| {
                        ConfigError::InvalidValue {
                            var: "ESCUREL_EVENT_CLAIM_BOOT_GRACE_SECS",
                            value: raw,
                            reason: "expected a whole number of seconds (0 = off)",
                        }
                    })?)
                }
                _ => crate::server::DEFAULT_EVENT_CLAIM_BOOT_GRACE,
            },
            demo_dir: self.demo_dir.clone(),
            mcp_max_body_bytes: self.mcp_max_body_bytes,
            mcp_tool_profile: self.mcp_tool_profile,
            ingest_max_body_bytes: self.ingest_max_body_bytes,
            vfs_ingest: self.vfs_ingest.clone(),
            webhook_url: self.webhook_url.clone(),
            webhook_secret: self.webhook_secret.clone(),
            schedule_webhook_secret: self.schedule_webhook_secret.clone(),
            pack_secret: self.pack_secret.clone(),
            operation_slug_secret: self.operation_slug_secret.clone(),
            metrics_listen: self.metrics_listen.clone(),
        };

        let handle = serve(server_config, telemetry_guard).await.map_err(|e| {
            // Attribute a bind failure to the knob that actually controls
            // the listener that failed — a busy metrics port sends the
            // operator to `ESCUREL_OBSERVABILITY_METRICS_LISTEN`, not the
            // HTTP dial (#301).
            let var = match &e {
                crate::ServerError::MetricsBind { .. } => "ESCUREL_OBSERVABILITY_METRICS_LISTEN",
                _ => "ESCUREL_SERVER_LISTEN_HTTP",
            };
            ConfigError::InvalidValue {
                var,
                value: e.to_string(),
                reason: "failed to bind / serve",
            }
        })?;

        Ok(BootedServer {
            handle,
            embedder,
            refresh_handle,
            publish_handle,
            writer_lease: writer_lease_guard,
            local_lock: None,
        })
    }

    /// Load the served tenant's spec from
    /// `<data_dir>/tenants/<tenant>/tenant.json` (#247). `None` when the tenant
    /// isn't provisioned or the file is absent/malformed — the gateway then
    /// runs on env defaults, exactly as before this field existed.
    async fn load_served_tenant_spec(&self) -> Option<escurel_admin::TenantSpec> {
        let path = self
            .data_dir
            .join("tenants")
            .join(&self.tenant)
            .join("tenant.json");
        let bytes = tokio::fs::read(&path).await.ok()?;
        serde_json::from_slice(&bytes).ok()
    }
}

/// Whether the listen address (`host:port`) only accepts connections from this machine.
fn listener_is_loopback(listen: &str) -> bool {
    match listen.parse::<std::net::SocketAddr>() {
        Ok(addr) => addr.ip().is_loopback(),
        Err(_) => listen.starts_with("localhost:"),
    }
}
