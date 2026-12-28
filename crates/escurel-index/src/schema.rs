//! DuckDB schema migrator.
//!
//! Applies the v1 schema to a fresh per-tenant DuckDB file: pages,
//! links, blocks (with HNSW + FTS indexes), crdt_ops,
//! crdt_snapshots. See `docs/spec/storage.md §DuckDB
//! schema` for the canonical reference.

use duckdb::Connection;
use thiserror::Error;

/// Errors returned by [`Migrator`].
#[derive(Debug, Error)]
pub enum MigrationError {
    #[error("duckdb error: {0}")]
    Duckdb(#[from] duckdb::Error),
}

/// Applies the v1 schema to a fresh DuckDB connection.
///
/// The v1 schema is one-shot: there is no migration framework yet,
/// so running [`Migrator::up`] on an already-initialised database
/// errors with a "table exists" message from DuckDB. Future PRs
/// will add a `schema_version` table and incremental migrations.
#[derive(Debug)]
pub struct Migrator;

impl Migrator {
    /// Logical schema version of the per-tenant DuckDB layout. No
    /// migration-tracking table exists yet; this constant is the manual
    /// stand-in. **Bump it whenever the schema changes** (a new
    /// `sql/000N_*` migration). The offline batch loader records it in its
    /// artifact manifest and a DuckDB→DuckDB transfer refuses an artifact
    /// whose `SCHEMA_VERSION` differs from the live tenant's (the row shapes
    /// wouldn't line up).
    pub const SCHEMA_VERSION: u32 = 10;

    /// Older lake `schema_version`s this build adopts AS-IS. A lake's manifest pins the
    /// version of the writer that published it, and the adopt gate is fail-closed (#563): a
    /// version that is not [`Self::SCHEMA_VERSION`] is refused unless it is listed here.
    ///
    /// List a version ONLY when every table the lake carries is still readable by this
    /// build unchanged: the published corpus tables (`pages`, `links`, `blocks`, ...) kept
    /// their shape, and any table that did change is migrated by the attach that owns it
    /// (9 -> 10 only added `events.revision_binding_sha256`, which `attach_events_lake`
    /// adds itself). A bump that changes a published table's shape must NOT be listed: it
    /// then needs a real migration, and `lake_upgrade` refuses it. The next publish
    /// re-pins the manifest to [`Self::SCHEMA_VERSION`]; `escurel-server lake-upgrade`
    /// does the same without publishing.
    pub const LAKE_ADOPTS_FROM: &'static [u32] = &[9];

    /// Load the per-connection extension/session state Escurel relies on:
    /// auto-install/-load plus `INSTALL`+`LOAD` of `duckir`+`fts`
    /// (see `sql/0001_a_autoload.sql`).
    ///
    /// This is **per-connection session state**, not durable schema — `LOAD`
    /// and `SET` apply only to the connection that ran them. It MUST run on
    /// **every** connection that touches the index, on every boot — not just
    /// when the DuckDB file is fresh. A connection opened against an existing
    /// DB that skips this cannot modify the `DUCKIR_VSS`-indexed `blocks`
    /// table. `INSTALL` is idempotent (a no-op once the binary is on disk /
    /// baked in the image).
    pub fn load_extensions(conn: &Connection) -> Result<(), MigrationError> {
        Self::load_extensions_with_vector(conn, vector_index_enabled())
    }

    /// [`Migrator::load_extensions`] with explicit control over whether `duckir`
    /// is installed and loaded (testable without mutating `ESCUREL_INDEX_VECTOR`).
    pub fn load_extensions_with_vector(
        conn: &Connection,
        vector_enabled: bool,
    ) -> Result<(), MigrationError> {
        conn.execute_batch(STAGE_1_AUTOLOAD)?;
        if vector_enabled {
            conn.execute_batch(STAGE_1_DUCKIR)?;
        }
        Self::ensure_utc_session(conn)
    }

    /// Make this instance read and write timestamps in UTC, whatever time zone
    /// the process runs in.
    ///
    /// DuckDB converts `CURRENT_TIMESTAMP` to the SESSION zone when it lands in
    /// a `TIMESTAMP` column, and every one of ours is served labelled `Z`. The
    /// global setting covers connections cloned from this one.
    ///
    /// The rows a database wrote before this are local time. The ones this
    /// crate stamps itself (`drafts`, `branches`, `run_tool_calls`) are moved to
    /// UTC once, while the session is still in the zone that wrote them; the
    /// `utc_timestamps` table records that they are. Chat and CRDT timestamps
    /// mix caller-supplied UTC with local defaults, so they are left as stored.
    pub fn ensure_utc_session(conn: &Connection) -> Result<(), MigrationError> {
        let read_only: bool = conn.query_row(
            "SELECT readonly FROM duckdb_databases() WHERE database_name = current_database()",
            [],
            |row| row.get(0),
        )?;
        if !read_only && !Self::has_table(conn, "utc_timestamps")? {
            let mut backfill = String::new();
            for (table, columns) in [
                ("drafts", &["created_at", "decided_at"][..]),
                ("branches", &["created_at", "decided_at"][..]),
                ("run_tool_calls", &["at_ts"][..]),
            ] {
                if Self::has_table(conn, table)? {
                    let set = columns
                        .iter()
                        .map(|c| format!("{c} = timezone('UTC', CAST({c} AS TIMESTAMPTZ))"))
                        .collect::<Vec<_>>()
                        .join(", ");
                    backfill.push_str(&format!("UPDATE {table} SET {set};"));
                }
            }
            if !backfill.is_empty() {
                let done =
                    conn.execute_batch(&format!("BEGIN; {backfill} {CREATE_UTC_MARKER} COMMIT;"));
                if let Err(e) = done {
                    // Leave the connection usable; the failure is what matters.
                    let _ = conn.execute_batch("ROLLBACK;");
                    return Err(e.into());
                }
            }
        }
        conn.execute_batch("SET GLOBAL TimeZone = 'UTC'; SET TimeZone = 'UTC';")?;
        Ok(())
    }

    fn has_table(conn: &Connection, name: &str) -> Result<bool, MigrationError> {
        Ok(conn.query_row(
            "SELECT count(*) > 0 FROM duckdb_tables() \
             WHERE database_name = current_database() AND schema_name = 'main' \
               AND table_name = ?",
            [name],
            |row| row.get(0),
        )?)
    }

    /// `LOAD` the baked DuckDB extensions named by `ESCUREL_INDEX_EXTENSIONS`
    /// (a comma-separated list of absolute `.duckdb_extension` paths), in
    /// order. This is how the anofox extensions (optimize/inventory/bayes/
    /// forecast/scenario) reach query pages: baked into the image by digest and
    /// loaded by absolute path — never installed by name, never autoinstalled.
    ///
    /// Like [`Migrator::load_extensions`] this is **per-connection session
    /// state**, so it MUST run on every connection that touches the index, on
    /// every boot. A locally-built, unsigned build additionally requires
    /// `ESCUREL_ALLOW_UNSIGNED_EXTENSIONS` (the open-time Config flag in
    /// [`Migrator::connection_config`]); without it the engine refuses the
    /// `LOAD`. Unset ⇒ no-op (the default: bake nothing).
    pub fn load_baked_extensions(conn: &Connection) -> Result<(), MigrationError> {
        Self::load_extension_paths(conn, &baked_extension_paths())
    }

    /// `LOAD` each `.duckdb_extension` at the given absolute paths, in order.
    /// The env-free core of [`Migrator::load_baked_extensions`] (which supplies
    /// the paths from `ESCUREL_INDEX_EXTENSIONS`) — split out so the load can be
    /// driven directly from a test without touching process env.
    pub fn load_extension_paths(conn: &Connection, paths: &[String]) -> Result<(), MigrationError> {
        for path in paths {
            // Single-quote-escape for the SQL string literal.
            let escaped = path.replace('\'', "''");
            conn.execute_batch(&format!("LOAD '{escaped}';"))?;
        }
        Ok(())
    }

    /// The [`duckdb::Config`] every connection in this crate is opened with.
    ///
    /// Identical to the default except when
    /// `ESCUREL_ALLOW_UNSIGNED_EXTENSIONS` is set, which permits
    /// `LOAD '<path>'` of a locally-built, unsigned `.duckdb_extension`.
    ///
    /// Opt-in rather than always-on, and read from the environment rather
    /// than threaded through `LakeConfig`, for two reasons. It is a genuine
    /// trust decision — an unsigned extension is arbitrary native code
    /// in-process — so the default must stay closed. And it has to hold for
    /// connections that never see a `LakeConfig` at all (the per-tenant
    /// index file, the in-memory poll connection), which a config field
    /// could not cover.
    ///
    /// Needed today by the `gdrive` extension, which is not yet in the
    /// community repository and so cannot be installed by name.
    pub fn connection_config() -> Result<duckdb::Config, MigrationError> {
        let config = duckdb::Config::default();
        if allow_unsigned_extensions() {
            return Ok(config.allow_unsigned_extensions()?);
        }
        Ok(config)
    }

    /// Compatibility no-op retained for callers written before `vss` was
    /// replaced with `duckir` (`DUCKIR_VSS` is transactionally persistent
    /// without an experimental persistence flag).
    pub fn enable_hnsw_persistence(_conn: &Connection) -> Result<(), MigrationError> {
        Ok(())
    }

    /// Ensure the `group_members` table (group ACL v1) exists. Idempotent
    /// (`CREATE TABLE IF NOT EXISTS`) and run on EVERY connection — unlike
    /// [`Migrator::up`], which only runs against a fresh DB. The v1 schema
    /// has no version framework, so this is how an already-provisioned
    /// tenant DB gains the table on the next boot. Safe to call alongside
    /// [`Migrator::up`] (the fresh path) — the `IF NOT EXISTS` makes the
    /// second call a no-op.
    pub fn ensure_group_members(conn: &Connection) -> Result<(), MigrationError> {
        conn.execute_batch(STAGE_7_GROUP_MEMBERS)?;
        Ok(())
    }

    /// The vector-index DDL, as `ESCUREL_INDEX_VECTOR` asks for it.
    ///
    /// Enabled by default (`ESCUREL_INDEX_VECTOR=duckir`), creating the
    /// `DUCKIR_VSS` cosine indexes on `blocks` and `chat_messages` with native
    /// transactional persistence and predicate pushdown. Set
    /// `ESCUREL_INDEX_VECTOR=none` to drop them and fall back to exact cosine
    /// scans. (`ESCUREL_INDEX_HNSW` is deprecated and logs a boot warning if
    /// set.)
    ///
    /// Run on EVERY boot, like the other `ensure_*`, and in BOTH directions.
    ///
    /// # Errors
    ///
    /// When the DDL fails. A `CREATE` needs `duckir` loaded on this connection.
    pub fn ensure_vector_index(conn: &Connection) -> Result<(), MigrationError> {
        Self::set_vector_index(conn, vector_index_enabled())
    }

    /// [`Migrator::ensure_vector_index`] with the decision made by the caller
    /// rather than by the environment — the shape a test can drive, since this
    /// workspace forbids `unsafe` and `set_var` is `unsafe`.
    ///
    /// # Errors
    ///
    /// When the DDL fails. See [`Migrator::ensure_vector_index`].
    pub fn set_vector_index(conn: &Connection, enabled: bool) -> Result<(), MigrationError> {
        if enabled {
            conn.execute_batch(DUCKIR_CREATE)?;
        } else if has_duckir_indexes(conn)? {
            conn.execute_batch(DUCKIR_DROP)?;
        }
        Ok(())
    }

    /// The DDL [`Migrator::ensure_vector_index`] runs — the `CREATE`s when
    /// `ESCUREL_INDEX_VECTOR` enables DuckIR (the default), the `DROP`s when
    /// it is set to `none`. Exposed so the bulk-load paths can execute it on
    /// a connection they already hold without threading a second error type
    /// through `IndexerError`.
    #[must_use]
    pub fn vector_index_ddl() -> &'static str {
        if vector_index_enabled() {
            DUCKIR_CREATE
        } else {
            DUCKIR_DROP
        }
    }

    /// Ensure the `drafts` table (held writes awaiting a human) exists.
    /// Idempotent (`CREATE TABLE IF NOT EXISTS`) and run on EVERY connection
    /// like [`Migrator::ensure_group_members`]: drafts arrived after the
    /// deployed tenants were provisioned, so a tenant that predates them must
    /// gain the table on reopen rather than on a rebuild nobody runs.
    ///
    /// A SEPARATE canonical input — a draft is not derivable from `pages/`,
    /// so `rebuild` must NOT drop it.
    pub fn ensure_drafts(conn: &Connection) -> Result<(), MigrationError> {
        conn.execute_batch(STAGE_12_DRAFTS)?;
        Self::ensure_draft_changesets(conn)?;
        Self::ensure_draft_base_version(conn)?;
        Self::ensure_draft_run_lineage(conn)?;
        Self::ensure_draft_minted_by(conn)?;
        Self::ensure_draft_requested_by(conn)?;
        Self::ensure_draft_store_proposals(conn)?;
        Self::ensure_draft_store_authors(conn)?;
        Self::ensure_draft_store_notices(conn)?;
        Ok(())
    }

    /// Ensure `drafts.run_id` / `drafts.root_event_id` (the run that
    /// proposed a held write, workbench backend P1) exist.
    ///
    /// Presence-checked + CHECKPOINTed for the same reason
    /// [`Migrator::ensure_draft_changesets`] is: `drafts.created_at` carries a
    /// function-valued DEFAULT, so an unconditional ALTER leaves an
    /// unreplayable entry in the WAL and the NEXT process to open the file
    /// fails to start.
    pub fn ensure_draft_run_lineage(conn: &Connection) -> Result<(), MigrationError> {
        let present: i64 = conn.query_row(
            "SELECT count(*) FROM information_schema.columns \
             WHERE table_schema = 'main' AND table_name = 'drafts' \
               AND column_name IN ('run_id', 'root_event_id')",
            [],
            |row| row.get(0),
        )?;
        if present == 2 {
            return Ok(());
        }
        conn.execute_batch(STAGE_18_DRAFT_RUN_LINEAGE)?;
        conn.execute_batch("CHECKPOINT;")?;
        Ok(())
    }

    /// Ensure `drafts.minted_by` (who a machine author acted for) exists. Presence-checked and CHECKPOINTed like
    /// [`Migrator::ensure_draft_run_lineage`].
    pub fn ensure_draft_minted_by(conn: &Connection) -> Result<(), MigrationError> {
        let present: i64 = conn.query_row(
            "SELECT count(*) FROM information_schema.columns \
             WHERE table_schema = 'main' AND table_name = 'drafts' AND column_name = 'minted_by'",
            [],
            |row| row.get(0),
        )?;
        if present == 1 {
            return Ok(());
        }
        conn.execute_batch(STAGE_25_DRAFT_MINTED_BY)?;
        conn.execute_batch("CHECKPOINT;")?;
        Ok(())
    }

    /// Ensure `drafts.requested_by` (the person who asked for an agent author's run) exists. Presence-checked
    /// and CHECKPOINTed like [`Migrator::ensure_draft_minted_by`].
    pub fn ensure_draft_requested_by(conn: &Connection) -> Result<(), MigrationError> {
        let present: i64 = conn.query_row(
            "SELECT count(*) FROM information_schema.columns \
             WHERE table_schema = 'main' AND table_name = 'drafts' AND column_name = 'requested_by'",
            [],
            |row| row.get(0),
        )?;
        if present == 1 {
            return Ok(());
        }
        conn.execute_batch(STAGE_28_DRAFT_REQUESTED_BY)?;
        conn.execute_batch("CHECKPOINT;")?;
        Ok(())
    }

    /// Ensure the store-proposal columns of `drafts` (`origin`, `editors`, `editors_complete`,
    /// `filed_by`) exist. Presence-checked and CHECKPOINTed like [`Migrator::ensure_draft_minted_by`].
    pub fn ensure_draft_store_proposals(conn: &Connection) -> Result<(), MigrationError> {
        let present: i64 = conn.query_row(
            "SELECT count(*) FROM information_schema.columns \
             WHERE table_schema = 'main' AND table_name = 'drafts' \
               AND column_name IN ('origin', 'editors', 'editors_complete', 'filed_by')",
            [],
            |row| row.get(0),
        )?;
        if present == 4 {
            return Ok(());
        }
        conn.execute_batch(STAGE_29_DRAFT_STORE_PROPOSALS)?;
        conn.execute_batch("CHECKPOINT;")?;
        Ok(())
    }

    /// Ensure the `authors` column of `drafts` (a store proposal's authors who did not edit the file) exists.
    /// Presence-checked and CHECKPOINTed like [`Migrator::ensure_draft_minted_by`].
    pub fn ensure_draft_store_authors(conn: &Connection) -> Result<(), MigrationError> {
        let present: i64 = conn.query_row(
            "SELECT count(*) FROM information_schema.columns \
             WHERE table_schema = 'main' AND table_name = 'drafts' AND column_name = 'authors'",
            [],
            |row| row.get(0),
        )?;
        if present == 1 {
            return Ok(());
        }
        conn.execute_batch(STAGE_30_DRAFT_STORE_AUTHORS)?;
        conn.execute_batch("CHECKPOINT;")?;
        Ok(())
    }

    /// Ensure the `notices` column of `drafts` (what decoding a store proposal did that a reviewer should know)
    /// exists. Presence-checked and CHECKPOINTed like [`Migrator::ensure_draft_store_authors`].
    pub fn ensure_draft_store_notices(conn: &Connection) -> Result<(), MigrationError> {
        let present: i64 = conn.query_row(
            "SELECT count(*) FROM information_schema.columns \
             WHERE table_schema = 'main' AND table_name = 'drafts' AND column_name = 'notices'",
            [],
            |row| row.get(0),
        )?;
        if present == 1 {
            return Ok(());
        }
        conn.execute_batch(STAGE_31_DRAFT_STORE_NOTICES)?;
        conn.execute_batch("CHECKPOINT;")?;
        Ok(())
    }

    /// Ensure the `external_credentials` table (SQL-view backend) exists.
    /// Idempotent (`CREATE TABLE IF NOT EXISTS`) and run on EVERY connection
    /// like [`Migrator::ensure_group_members`]. This is a SEPARATE canonical
    /// input (not derivable from `pages/`), so `rebuild` must NOT drop it.
    pub fn ensure_external_credentials(conn: &Connection) -> Result<(), MigrationError> {
        conn.execute_batch(STAGE_8_EXTERNAL_CREDENTIALS)?;
        Ok(())
    }

    /// Ensure the `external_endpoints` table (remote openapi/mcp backends)
    /// exists. Idempotent (`CREATE TABLE IF NOT EXISTS`) and run on EVERY
    /// connection like [`Migrator::ensure_external_credentials`]. A SEPARATE
    /// canonical input (not derivable from `pages/`), so `rebuild` must NOT
    /// drop it.
    pub fn ensure_external_endpoints(conn: &Connection) -> Result<(), MigrationError> {
        conn.execute_batch(STAGE_10_EXTERNAL_ENDPOINTS)?;
        Ok(())
    }

    /// Ensure the one-row `embedding_space` table (the model identity the
    /// index's vectors were computed with). Idempotent and run on EVERY boot,
    /// like the other `ensure_*`, so an index provisioned before it gains it.
    pub fn ensure_embedding_space(conn: &Connection) -> Result<(), MigrationError> {
        conn.execute_batch(STAGE_22_EMBEDDING_SPACE)?;
        Ok(())
    }

    /// Ensure the SQL search lane's projection table (#849) and its `(view, sig)`
    /// index. Idempotent and run on EVERY connection like the other `ensure_*`,
    /// so the table exists before any capture or search: a lazily created table
    /// raced its DDL across connections and made "not captured yet" look like
    /// "no match". A derived cache, so `rebuild` need not keep it.
    pub fn ensure_sql_view_search_text(conn: &Connection) -> Result<(), MigrationError> {
        conn.execute_batch(STAGE_24_SQL_VIEW_SEARCH_TEXT)?;
        Ok(())
    }

    /// Ensure the `pack_subscriptions` table (skill-pack pins, REQ-SUB-01)
    /// exists. Idempotent (`CREATE TABLE IF NOT EXISTS`) and run on EVERY
    /// connection like [`Migrator::ensure_external_credentials`]. A SEPARATE
    /// canonical input (not derivable from `pages/`), so `rebuild` must NOT
    /// drop it.
    pub fn ensure_pack_subscriptions(conn: &Connection) -> Result<(), MigrationError> {
        conn.execute_batch(STAGE_11_PACK_SUBSCRIPTIONS)?;
        Ok(())
    }

    /// Ensure the `blocks.context` column (Contextual Retrieval, GH #216)
    /// exists. Idempotent (`ADD COLUMN IF NOT EXISTS`) and run on EVERY
    /// connection like [`Migrator::ensure_group_members`], so a tenant DB
    /// provisioned before the column existed gains it on the next boot —
    /// required before [`crate::Indexer::refresh_fts`] rebuilds the FTS
    /// index over (`body`, `context`).
    pub fn ensure_block_context(conn: &Connection) -> Result<(), MigrationError> {
        conn.execute_batch(STAGE_9_BLOCK_CONTEXT)?;
        Ok(())
    }

    /// Ensure the write-attribution columns (`pages.last_written_by`,
    /// `crdt_ops.principal`; escurel#357 / CR-6) exist. Idempotent
    /// (`ADD COLUMN IF NOT EXISTS`) and run on EVERY connection like
    /// [`Migrator::ensure_block_context`], so a tenant DB provisioned before
    /// the columns existed gains them on the next boot.
    ///
    /// Both columns are NULLable — see `sql/0011_write_attribution.sql` for
    /// why that is the only honest option on a populated table.
    ///
    /// # Why this checkpoints, unlike every other `ensure_*`
    ///
    /// DuckDB cannot replay an `ALTER TABLE … ADD COLUMN` from the WAL when
    /// the altered table has a **function-valued column DEFAULT**. Replay
    /// re-binds every column default of the table, and `CURRENT_TIMESTAMP`
    /// resolves through a catalog lookup that the replay context does not
    /// have:
    ///
    /// ```text
    /// INTERNAL Error: Failure while replaying WAL file "…":
    /// Calling DatabaseManager::GetDefaultDatabase with no default database set
    /// ```
    ///
    /// `crdt_ops.applied_at` is `DEFAULT CURRENT_TIMESTAMP`, so the ALTER
    /// below sits in the WAL as a live grenade: the process that ran it keeps
    /// working, and the **next** process to open the file fails to start.
    /// That is the worst possible shape for a migration bug — it does not
    /// show up until a restart.
    ///
    /// Checkpointing folds the ALTER into the database file and truncates the
    /// WAL, so there is nothing left to replay. It runs ONLY on the boot that
    /// actually adds a column: a no-op `ADD COLUMN IF NOT EXISTS` writes
    /// nothing to the WAL, so every subsequent boot skips both the ALTER and
    /// the checkpoint and this method costs one catalog query.
    ///
    /// (`blocks.context` in 0007 never hit this because `blocks` declares no
    /// defaults. Any future `ALTER` on `crdt_ops` / `crdt_snapshots` will,
    /// and needs the same treatment.)
    pub fn ensure_write_attribution(conn: &Connection) -> Result<(), MigrationError> {
        let present: i64 = conn.query_row(
            "SELECT count(*) FROM information_schema.columns \
             WHERE table_schema = 'main' \
               AND ((table_name = 'pages'    AND column_name = 'last_written_by') \
                 OR (table_name = 'crdt_ops' AND column_name = 'principal'))",
            [],
            |row| row.get(0),
        )?;
        if present == 2 {
            return Ok(());
        }
        conn.execute_batch(STAGE_13_WRITE_ATTRIBUTION)?;
        conn.execute_batch("CHECKPOINT;")?;
        Ok(())
    }

    /// Ensure the `branches` registry + `pages.deleted` tombstone column
    /// exist (#512 §1, §3).
    ///
    /// Presence-checked + CHECKPOINTed, like every other ALTER in this
    /// module: `pages` has no function-valued DEFAULT today, but `branches`
    /// does (`created_at`), and a stage that mixes a CREATE TABLE with an
    /// ALTER must be replay-safe as a whole. See
    /// docs/notes/discovered/2026-09-16-alter-on-a-defaulted-table-poisons-the-wal.md.
    ///
    /// A SEPARATE canonical input — a branch is not derivable from `pages/`,
    /// so `rebuild` must NOT drop it.
    pub fn ensure_branches(conn: &Connection) -> Result<(), MigrationError> {
        let present: i64 = conn.query_row(
            "SELECT count(*) FROM information_schema.columns \
             WHERE table_schema = 'main' AND table_name = 'pages' \
               AND column_name = 'deleted'",
            [],
            |row| row.get(0),
        )?;
        let tables: i64 = conn.query_row(
            "SELECT count(*) FROM information_schema.tables \
             WHERE table_schema = 'main' AND table_name = 'branches'",
            [],
            |row| row.get(0),
        )?;
        if present != 1 || tables != 1 {
            conn.execute_batch(STAGE_16_BRANCHES)?;
            conn.execute_batch("CHECKPOINT;")?;
        }
        // `branches.minted_by` (who an agent author acted for): presence-checked + CHECKPOINTed, like the
        // drafts columns, because `branches.created_at` carries a function-valued DEFAULT.
        let minted: i64 = conn.query_row(
            "SELECT count(*) FROM information_schema.columns \
             WHERE table_schema = 'main' AND table_name = 'branches' AND column_name = 'minted_by'",
            [],
            |row| row.get(0),
        )?;
        if minted != 1 {
            conn.execute_batch(STAGE_26_BRANCH_MINTED_BY)?;
            conn.execute_batch("CHECKPOINT;")?;
        }
        let requested: i64 = conn.query_row(
            "SELECT count(*) FROM information_schema.columns \
             WHERE table_schema = 'main' AND table_name = 'branches' AND column_name = 'requested_by'",
            [],
            |row| row.get(0),
        )?;
        if requested != 1 {
            conn.execute_batch(STAGE_27_BRANCH_REQUESTED_BY)?;
            conn.execute_batch("CHECKPOINT;")?;
        }
        // Per-page fork points. A plain table (no function-valued default, no ALTER), so it is idempotent
        // and replay-safe on every boot without the checkpoint the stage above needs.
        conn.execute_batch(STAGE_21_BRANCH_PAGE_BASES)?;
        // Content-hash fork point (`branch_page_bases.base_sha256`) for gateways without a CRDT backend:
        // presence-checked and CHECKPOINTed so reopening from the WAL is always replay-safe.
        let has_base_sha256: i64 = conn.query_row(
            "SELECT count(*) FROM information_schema.columns \
             WHERE table_schema = 'main' AND table_name = 'branch_page_bases' \
               AND column_name = 'base_sha256'",
            [],
            |row| row.get(0),
        )?;
        if has_base_sha256 != 1 {
            conn.execute_batch(STAGE_32_BRANCH_PAGE_BASE_SHA256)?;
            conn.execute_batch("CHECKPOINT;")?;
        }
        Ok(())
    }

    /// Ensure `drafts.changeset_id` (the changeset grouping key, #509 §1)
    /// exists.
    ///
    /// **Checkpoints, for the reason [`Migrator::ensure_write_attribution`]
    /// spells out.** `drafts.created_at` is `DEFAULT CURRENT_TIMESTAMP`, and
    /// DuckDB cannot replay an `ALTER TABLE … ADD COLUMN` on a table with a
    /// function-valued default: replay re-binds every column default and
    /// `CURRENT_TIMESTAMP` resolves through a catalog lookup the replay
    /// context does not have. The ALTER then sits in the WAL as a grenade —
    /// the process that ran it keeps working, and the NEXT process to open
    /// the file fails to start.
    ///
    /// So the ALTER runs only on the boot that actually adds the column, and
    /// the checkpoint folds it into the file and truncates the WAL. Every
    /// later boot costs one catalog query.
    ///
    /// (Found the hard way: the first version of this ran the ALTER on every
    /// connection like `blocks.context` does, and five `index_roundtrip`
    /// tests — the ones that reopen the same file — failed with exactly the
    /// replay error above.)
    pub fn ensure_draft_changesets(conn: &Connection) -> Result<(), MigrationError> {
        let present: i64 = conn.query_row(
            "SELECT count(*) FROM information_schema.columns \
             WHERE table_schema = 'main' AND table_name = 'drafts' \
               AND column_name = 'changeset_id'",
            [],
            |row| row.get(0),
        )?;
        if present == 1 {
            return Ok(());
        }
        conn.execute_batch(STAGE_14_DRAFT_CHANGESETS)?;
        conn.execute_batch("CHECKPOINT;")?;
        Ok(())
    }

    /// Ensure `drafts.base_version` (the CRDT version a draft was taken
    /// against, #509 §2) exists.
    ///
    /// Presence-checked + CHECKPOINTed for the same reason
    /// [`Migrator::ensure_draft_changesets`] is: `drafts.created_at` carries a
    /// function-valued DEFAULT, so an unconditional ALTER leaves an
    /// unreplayable entry in the WAL and the NEXT process to open the file
    /// fails to start.
    pub fn ensure_draft_base_version(conn: &Connection) -> Result<(), MigrationError> {
        let present: i64 = conn.query_row(
            "SELECT count(*) FROM information_schema.columns \
             WHERE table_schema = 'main' AND table_name = 'drafts' \
               AND column_name = 'base_version'",
            [],
            |row| row.get(0),
        )?;
        if present == 1 {
            return Ok(());
        }
        conn.execute_batch(STAGE_15_DRAFT_BASE_VERSION)?;
        conn.execute_batch("CHECKPOINT;")?;
        Ok(())
    }

    /// Ensure `events.kind` + the indexed lineage columns
    /// (`root_event_id`, `run_id`) exist — the knowledge-workbench backend's
    /// P1 promotion of `provenance.runner` fields to real columns, plus the
    /// user/system split that keeps run bookkeeping out of the inbox.
    ///
    /// Presence-checked + CHECKPOINTed for the same reason
    /// [`Migrator::ensure_draft_changesets`] is: `events.created_at` carries
    /// a function-valued DEFAULT, so an unconditional ALTER leaves an
    /// unreplayable entry in the WAL and the NEXT process to open the file
    /// fails to start. A fresh database declares the columns in
    /// `0004_events.sql`, so on that path this costs one catalog query.
    pub fn ensure_events_lineage(conn: &Connection) -> Result<(), MigrationError> {
        let present: i64 = conn.query_row(
            "SELECT count(*) FROM information_schema.columns \
             WHERE table_schema = 'main' AND table_name = 'events' \
               AND column_name IN ('kind', 'root_event_id', 'run_id')",
            [],
            |row| row.get(0),
        )?;
        if present == 3 {
            return Ok(());
        }
        conn.execute_batch(STAGE_17_EVENTS_LINEAGE)?;
        conn.execute_batch("CHECKPOINT;")?;
        Ok(())
    }

    /// Ensure `events.seq` — the ingestion position the label / lineage /
    /// run listings page by (hardening H3) — exists and every row has one.
    /// Presence-checked and CHECKPOINTed like [`Self::ensure_events_lineage`],
    /// for the same WAL reason; the backfill numbers existing rows in the
    /// `(at_ts, event_id)` order the tails used until now.
    pub fn ensure_events_seq(conn: &Connection) -> Result<(), MigrationError> {
        let present: i64 = conn.query_row(
            "SELECT count(*) FROM information_schema.columns \
             WHERE table_schema = 'main' AND table_name = 'events' AND column_name = 'seq'",
            [],
            |row| row.get(0),
        )?;
        if present == 1 {
            return Ok(());
        }
        conn.execute_batch(STAGE_19_EVENTS_SEQ)?;
        conn.execute_batch("CHECKPOINT;")?;
        Ok(())
    }

    /// Ensure `run_tool_calls` (workbench backend P3-1) exists. Plain
    /// `IF NOT EXISTS` DDL, no function-valued default touched on an
    /// existing table, so it is safe on every open.
    pub fn ensure_run_tool_calls(conn: &Connection) -> Result<(), MigrationError> {
        conn.execute_batch(STAGE_20_RUN_TOOL_CALLS)?;
        Ok(())
    }

    /// Ensure `run_transcripts` (#822) exists. Plain `IF NOT EXISTS` DDL,
    /// safe on every open.
    pub fn ensure_run_transcripts(conn: &Connection) -> Result<(), MigrationError> {
        conn.execute_batch(STAGE_23_RUN_TRANSCRIPTS)?;
        Ok(())
    }

    /// Ensure the `resolved_links` provenance-graph VIEW (ADR-0010) exists.
    /// A VIEW, not a table — `CREATE OR REPLACE`, so it is safe (and cheap) to
    /// run on EVERY connection like the other `ensure_*` methods, and it stays
    /// fully derivable from `pages`/`links`. Those two tables must already
    /// exist (they do after [`Migrator::up`], and on every reopen), so this
    /// runs LAST in the boot chain.
    pub fn ensure_provenance_graph(conn: &Connection) -> Result<(), MigrationError> {
        conn.execute_batch(STAGE_12_PROVENANCE_GRAPH)?;
        Ok(())
    }

    /// Apply the v1 schema. Connection should be a fresh DuckDB.
    pub fn up(conn: &Connection) -> Result<(), MigrationError> {
        Self::up_with_vector(conn, vector_index_enabled())
    }

    /// Ensure every table/column added after the initial v1 DDL exists
    /// (idempotent). Shared between [`SingleFileStore::open`](crate::snapshot::SingleFileStore)
    /// and [`adopt_lake`](crate::snapshot::adopt_lake) so reopened and adopted
    /// databases never drift in schema.
    pub fn ensure_reopen_tables(conn: &Connection) -> Result<(), MigrationError> {
        Self::ensure_utc_session(conn)?;
        conn.execute_batch(CREATE_UTC_MARKER)?;
        Self::ensure_group_members(conn)?;
        Self::ensure_external_credentials(conn)?;
        Self::ensure_external_endpoints(conn)?;
        Self::ensure_sql_view_search_text(conn)?;
        Self::ensure_pack_subscriptions(conn)?;
        Self::ensure_embedding_space(conn)?;
        Self::ensure_block_context(conn)?;
        Self::ensure_write_attribution(conn)?;
        Self::ensure_events_lineage(conn)?;
        Self::ensure_events_seq(conn)?;
        Self::ensure_run_tool_calls(conn)?;
        Self::ensure_run_transcripts(conn)?;
        Self::ensure_drafts(conn)?;
        Self::ensure_branches(conn)?;
        Self::ensure_provenance_graph(conn)?;
        Ok(())
    }

    /// [`Migrator::up`] with explicit control over whether `duckir` is
    /// installed, loaded, and indexed (testable without mutating `ESCUREL_INDEX_VECTOR`).
    pub fn up_with_vector(conn: &Connection, vector_enabled: bool) -> Result<(), MigrationError> {
        // The migration is split into staged batches because the
        // `fts` extension's `PRAGMA create_fts_index` resolves the
        // target table in a fresh context — it cannot see DDL from
        // the same `execute_batch` call. Splitting forces an
        // intermediate commit so the catalog is visible when the
        // PRAGMA looks it up. See
        // docs/notes/discovered/2026-05-24-fts-pragma-batch-isolation.md.
        //
        // Stage 4 (`chat_messages`) is the M-Chat append-friendly
        // log for per-chat-group conversation history
        // (DataZooDE/escurel#63). Lives in its own batch so future
        // chat-only schema bumps can be added without disturbing
        // the core tables.
        Self::load_extensions_with_vector(conn, vector_enabled)?;
        // Before the first table: every row of this database is UTC.
        conn.execute_batch(CREATE_UTC_MARKER)?;
        conn.execute_batch(STAGE_2_TABLES_AND_INDEXES)?;
        // `blocks.context` (GH #216) must exist BEFORE stage 3 builds the
        // FTS index over ('body', 'context').
        conn.execute_batch(STAGE_9_BLOCK_CONTEXT)?;
        conn.execute_batch(STAGE_3_FTS)?;
        conn.execute_batch(STAGE_4_CHAT_MESSAGES)?;
        Self::set_vector_index(conn, vector_enabled)?;
        conn.execute_batch(STAGE_5_SCENARIOS)?;
        conn.execute_batch(STAGE_6_EVENTS)?;
        Self::ensure_embedding_space(conn)?;
        Self::ensure_sql_view_search_text(conn)?;
        // `events.kind` + lineage columns: a no-op here (0004 declares them)
        // — called so `up` and the reopen chain cannot disagree.
        Self::ensure_events_lineage(conn)?;
        Self::ensure_events_seq(conn)?;
        Self::ensure_run_tool_calls(conn)?;
        Self::ensure_run_transcripts(conn)?;
        // Drafts: a held write awaiting a human. Added after `events`, so it
        // is ALSO applied on every reopen (`ensure_drafts`) — a tenant
        // provisioned before drafts existed must gain the table, and every
        // deployed tenant was.
        conn.execute_batch(STAGE_12_DRAFTS)?;
        Self::ensure_draft_changesets(conn)?;
        Self::ensure_draft_base_version(conn)?;
        Self::ensure_draft_run_lineage(conn)?;
        Self::ensure_draft_minted_by(conn)?;
        Self::ensure_draft_requested_by(conn)?;
        Self::ensure_draft_store_proposals(conn)?;
        Self::ensure_draft_store_authors(conn)?;
        Self::ensure_draft_store_notices(conn)?;
        // Group ACL v1. Idempotent (`IF NOT EXISTS`) and ALSO run on every
        // reopen via `ensure_group_members`, so a DB provisioned before
        // this table existed still gains it. Running it here too means a
        // freshly-migrated connection can use it immediately.
        conn.execute_batch(STAGE_7_GROUP_MEMBERS)?;
        // SQL-view credential registry. Idempotent + also run on every reopen
        // via `ensure_external_credentials`, so a DB provisioned before this
        // table existed still gains it.
        conn.execute_batch(STAGE_8_EXTERNAL_CREDENTIALS)?;
        // Remote-backend endpoint registry (openapi/mcp). Idempotent + also
        // run on every reopen via `ensure_external_endpoints`.
        conn.execute_batch(STAGE_10_EXTERNAL_ENDPOINTS)?;
        // Skill-pack subscription pins. Idempotent + also run on every
        // reopen via `ensure_pack_subscriptions`.
        conn.execute_batch(STAGE_11_PACK_SUBSCRIPTIONS)?;
        // Server-stamped write attribution (#357). A no-op on this path —
        // `sql/0001_b_tables.sql` already declares both columns — and that is
        // deliberate: it keeps the ALTER (and the CHECKPOINT it forces, see
        // the method) off the fresh-database path entirely. Called anyway so
        // `up` and the reopen chain cannot disagree about the schema.
        Self::ensure_write_attribution(conn)?;
        // The branch registry + `pages.deleted` (#512). Called on the fresh
        // path too so `up` and the reopen chain cannot disagree about the
        // schema.
        Self::ensure_branches(conn)?;
        // Provenance-graph VIEW (ADR-0010) over the now-existing pages/links
        // tables. A derived read surface; `CREATE OR REPLACE` + also run on
        // every reopen via `ensure_provenance_graph`.
        conn.execute_batch(STAGE_12_PROVENANCE_GRAPH)?;
        Ok(())
    }
}

/// The DuckIR vector-index DDL, kept in one place so
/// [`Migrator::ensure_vector_index`] and the bulk-load paths in `indexer.rs`
/// cannot drift apart.
pub(crate) const DUCKIR_CREATE: &str = "\
    CREATE INDEX IF NOT EXISTS duckir_blocks_vec ON blocks USING DUCKIR_VSS (dense_vec) \
        WITH (metric = 'cosine'); \
    CREATE INDEX IF NOT EXISTS duckir_chat_vec ON chat_messages USING DUCKIR_VSS (dense_vec) \
        WITH (metric = 'cosine');";

/// The inverse. `IF EXISTS` so it is a no-op on a database that never had one.
pub(crate) const DUCKIR_DROP: &str = "\
    DROP INDEX IF EXISTS duckir_blocks_vec; \
    DROP INDEX IF EXISTS duckir_chat_vec;";

fn has_duckir_indexes(conn: &Connection) -> Result<bool, MigrationError> {
    let count: i64 = conn.query_row(
        "SELECT count(*) FROM duckdb_indexes() \
         WHERE index_name IN ('duckir_blocks_vec', 'duckir_chat_vec')",
        [],
        |r| r.get(0),
    )?;
    Ok(count > 0)
}

/// Whether to build the DuckIR (`DUCKIR_VSS`) vector indexes.
/// Default **on** (`ESCUREL_INDEX_VECTOR=duckir`). Set `ESCUREL_INDEX_VECTOR=none`
/// to disable and fall back to exact cosine scans.
pub(crate) fn vector_index_enabled() -> bool {
    if let Ok(raw) = std::env::var("ESCUREL_INDEX_VECTOR") {
        let norm = raw.trim().to_ascii_lowercase();
        return match norm.as_str() {
            "" | "duckir" | "true" | "1" | "yes" | "on" => true,
            "none" | "false" | "0" | "no" | "off" => false,
            other => {
                tracing::warn!(
                    value = other,
                    "unrecognized ESCUREL_INDEX_VECTOR value; defaulting to duckir"
                );
                true
            }
        };
    }
    if std::env::var_os("ESCUREL_INDEX_HNSW").is_some() {
        tracing::warn!(
            "ESCUREL_INDEX_HNSW is deprecated; DuckIR vector indexes are enabled by default via ESCUREL_INDEX_VECTOR=duckir|none"
        );
    }
    true
}

fn allow_unsigned_extensions() -> bool {
    std::env::var("ESCUREL_ALLOW_UNSIGNED_EXTENSIONS").is_ok_and(|raw| {
        matches!(
            raw.trim().to_ascii_lowercase().as_str(),
            "true" | "1" | "yes" | "on"
        )
    })
}

/// Absolute `.duckdb_extension` paths from `ESCUREL_INDEX_EXTENSIONS`
/// (comma-separated), in order; blank entries skipped. Unset ⇒ empty.
fn baked_extension_paths() -> Vec<String> {
    parse_extension_paths(std::env::var("ESCUREL_INDEX_EXTENSIONS").ok().as_deref())
}

/// Pure parser for `ESCUREL_INDEX_EXTENSIONS` (comma-separated absolute paths),
/// order-preserving, blanks skipped. `None`/blank ⇒ empty.
fn parse_extension_paths(raw: Option<&str>) -> Vec<String> {
    raw.map(|s| {
        s.split(',')
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty())
            .collect()
    })
    .unwrap_or_default()
}

#[cfg(test)]
mod extension_path_tests {
    use super::parse_extension_paths;

    #[test]
    fn parses_ordered_and_skips_blanks() {
        assert_eq!(parse_extension_paths(None), Vec::<String>::new());
        assert_eq!(parse_extension_paths(Some("  ")), Vec::<String>::new());
        assert_eq!(
            parse_extension_paths(Some("/a/x.duckdb_extension, /b/y.duckdb_extension , ")),
            vec![
                "/a/x.duckdb_extension".to_string(),
                "/b/y.duckdb_extension".to_string()
            ]
        );
    }
}

/// Its presence says the rows this crate stamps are UTC; see
/// [`Migrator::ensure_utc_session`].
const CREATE_UTC_MARKER: &str = "CREATE TABLE IF NOT EXISTS utc_timestamps (since VARCHAR);";
const STAGE_1_AUTOLOAD: &str = include_str!("../sql/0001_a_autoload.sql");
const STAGE_1_DUCKIR: &str = include_str!("../sql/0001_a_duckir.sql");
const STAGE_2_TABLES_AND_INDEXES: &str = include_str!("../sql/0001_b_tables.sql");
const STAGE_3_FTS: &str = include_str!("../sql/0001_c_fts.sql");
const STAGE_4_CHAT_MESSAGES: &str = include_str!("../sql/0002_chat_messages.sql");
const STAGE_5_SCENARIOS: &str = include_str!("../sql/0003_scenarios.sql");
const STAGE_6_EVENTS: &str = include_str!("../sql/0004_events.sql");
const STAGE_12_DRAFTS: &str = include_str!("../sql/0012_drafts.sql");
const STAGE_14_DRAFT_CHANGESETS: &str = include_str!("../sql/0013_draft_changesets.sql");
const STAGE_15_DRAFT_BASE_VERSION: &str = include_str!("../sql/0014_draft_base_version.sql");
const STAGE_7_GROUP_MEMBERS: &str = include_str!("../sql/0005_group_members.sql");
const STAGE_8_EXTERNAL_CREDENTIALS: &str = include_str!("../sql/0006_external_credentials.sql");
const STAGE_9_BLOCK_CONTEXT: &str = include_str!("../sql/0007_block_context.sql");
const STAGE_10_EXTERNAL_ENDPOINTS: &str = include_str!("../sql/0008_external_endpoints.sql");
const STAGE_11_PACK_SUBSCRIPTIONS: &str = include_str!("../sql/0009_pack_subscriptions.sql");
const STAGE_12_PROVENANCE_GRAPH: &str = include_str!("../sql/0010_provenance_graph.sql");
const STAGE_13_WRITE_ATTRIBUTION: &str = include_str!("../sql/0011_write_attribution.sql");
const STAGE_16_BRANCHES: &str = include_str!("../sql/0015_branches.sql");
const STAGE_17_EVENTS_LINEAGE: &str = include_str!("../sql/0016_events_lineage.sql");
const STAGE_18_DRAFT_RUN_LINEAGE: &str = include_str!("../sql/0017_drafts_run_lineage.sql");
const STAGE_19_EVENTS_SEQ: &str = include_str!("../sql/0018_events_seq.sql");
const STAGE_20_RUN_TOOL_CALLS: &str = include_str!("../sql/0019_run_tool_calls.sql");
const STAGE_21_BRANCH_PAGE_BASES: &str = include_str!("../sql/0020_branch_page_bases.sql");
const STAGE_22_EMBEDDING_SPACE: &str = include_str!("../sql/0021_embedding_space.sql");
const STAGE_23_RUN_TRANSCRIPTS: &str = include_str!("../sql/0022_run_transcripts.sql");
const STAGE_24_SQL_VIEW_SEARCH_TEXT: &str = include_str!("../sql/0023_sql_view_search_text.sql");
const STAGE_25_DRAFT_MINTED_BY: &str = include_str!("../sql/0024_drafts_minted_by.sql");
const STAGE_26_BRANCH_MINTED_BY: &str = include_str!("../sql/0025_branches_minted_by.sql");
const STAGE_27_BRANCH_REQUESTED_BY: &str = include_str!("../sql/0026_branches_requested_by.sql");
const STAGE_28_DRAFT_REQUESTED_BY: &str = include_str!("../sql/0027_drafts_requested_by.sql");
const STAGE_29_DRAFT_STORE_PROPOSALS: &str = include_str!("../sql/0028_drafts_store_proposals.sql");
const STAGE_30_DRAFT_STORE_AUTHORS: &str = include_str!("../sql/0029_drafts_store_authors.sql");
const STAGE_31_DRAFT_STORE_NOTICES: &str = include_str!("../sql/0030_drafts_store_notices.sql");
const STAGE_32_BRANCH_PAGE_BASE_SHA256: &str =
    include_str!("../sql/0031_branch_page_base_sha256.sql");

#[cfg(test)]
mod tests {
    use super::*;
    // A tenant provisioned before the tool-call summaries existed has `run_tool_calls` WITHOUT the
    // `args_summary` / `result_summary` columns; the reopen chain must add them in place and keep
    // the old rows readable.
    #[test]
    fn run_tool_calls_gains_its_summary_columns_on_an_existing_table() {
        let conn = Connection::open_in_memory().expect("open");
        conn.execute_batch(
            "CREATE TABLE run_tool_calls (seq BIGINT PRIMARY KEY, run_id VARCHAR NOT NULL, \
             root_event_id VARCHAR, tool VARCHAR NOT NULL, status VARCHAR NOT NULL, \
             error_code VARCHAR, duration_ms DOUBLE NOT NULL, request_bytes BIGINT NOT NULL DEFAULT 0, \
             response_bytes BIGINT NOT NULL DEFAULT 0, subject VARCHAR NOT NULL DEFAULT '', \
             at_ts TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP); \
             INSERT INTO run_tool_calls (seq, run_id, tool, status, duration_ms) \
             VALUES (1, 'r', 'expand', 'ok', 1.0);",
        )
        .expect("old table");
        Migrator::ensure_run_tool_calls(&conn).expect("first ensure");
        Migrator::ensure_run_tool_calls(&conn).expect("idempotent");
        conn.execute_batch(
            "INSERT INTO run_tool_calls (seq, run_id, tool, status, duration_ms, args_summary, \
             result_summary) VALUES (2, 'r', 'expand', 'ok', 1.0, '{}', '{}');",
        )
        .expect("new columns exist");
        let old: Option<String> = conn
            .query_row(
                "SELECT args_summary FROM run_tool_calls WHERE seq = 1",
                [],
                |r| r.get(0),
            )
            .expect("old row");
        assert_eq!(old, None);
    }

    // A tenant provisioned before `branch_page_bases.base_sha256` existed has the 3-column table
    // from 0020; reopening must add `base_sha256` in place, stay replay-safe across restarts, and
    // preserve pre-upgrade rows with `base_sha256 = NULL`.
    #[test]
    fn branch_page_bases_gains_base_sha256_replay_safely_across_reopens() {
        let dir = tempfile::TempDir::new().expect("tempdir");
        let path = dir.path().join("branch-bases-upgrade.duckdb");

        // Boot 1: simulate a pre-upgrade DB that has `pages`, `branches`, and 0020's 3-column
        // `branch_page_bases` (no `base_sha256`), with an existing row.
        {
            let conn = Connection::open(&path).expect("open old");
            conn.execute_batch(
                "CREATE TABLE pages (page_id VARCHAR PRIMARY KEY, deleted BOOLEAN); \
                 CREATE TABLE branches (name VARCHAR PRIMARY KEY, base_version VARCHAR NOT NULL, \
                   author VARCHAR NOT NULL DEFAULT '', status VARCHAR NOT NULL DEFAULT 'open', \
                   reason VARCHAR NOT NULL DEFAULT '', decided_by VARCHAR NOT NULL DEFAULT '', \
                   created_at TIMESTAMP NOT NULL DEFAULT CURRENT_TIMESTAMP, decided_at TIMESTAMP, \
                   minted_by VARCHAR, requested_by VARCHAR); \
                 CREATE TABLE branch_page_bases (branch VARCHAR NOT NULL, \
                   base_page_id VARCHAR NOT NULL, base_version VARCHAR NOT NULL, \
                   PRIMARY KEY (branch, base_page_id)); \
                 INSERT INTO branch_page_bases VALUES ('old-br', 'p/a.md', 'v3');",
            )
            .expect("seed pre-upgrade schema");
        }

        // Boot 2: upgrade in place via `ensure_branches` (runs ALTER + CHECKPOINT), then insert a
        // new row with `base_sha256` without manually checkpointing afterwards.
        {
            let conn = Connection::open(&path).expect("reopen upgrade");
            Migrator::ensure_branches(&conn).expect("upgrade ensure_branches");
            Migrator::ensure_branches(&conn).expect("idempotent second call");
            conn.execute(
                "INSERT INTO branch_page_bases (branch, base_page_id, base_version, base_sha256) \
                 VALUES ('new-br', 'p/b.md', '', 'abc123')",
                [],
            )
            .expect("insert with base_sha256");
        }

        // Boot 3: reopen from disk + WAL replay and re-run `ensure_branches`.
        {
            let conn = Connection::open(&path).expect("reopen after WAL replay");
            Migrator::ensure_branches(&conn).expect("replay-safe ensure_branches");
            let old: (String, Option<String>) = conn
                .query_row(
                    "SELECT base_version, base_sha256 FROM branch_page_bases \
                     WHERE branch = 'old-br' AND base_page_id = 'p/a.md'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .expect("old row survives");
            assert_eq!(old, ("v3".to_owned(), None));

            let new_row: (String, Option<String>) = conn
                .query_row(
                    "SELECT base_version, base_sha256 FROM branch_page_bases \
                     WHERE branch = 'new-br' AND base_page_id = 'p/b.md'",
                    [],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .expect("new row survives");
            assert_eq!(new_row, (String::new(), Some("abc123".to_owned())));
        }
    }

    // Regression: a restart against an EXISTING db is non-fresh, so the server
    // skips `up` and only runs `load_extensions`. That connection must still be
    // able to MODIFY the `DUCKIR_VSS`-indexed `blocks` table.
    #[test]
    fn modifies_duckir_blocks_after_reopen_with_only_load_extensions() {
        let path = std::env::temp_dir().join(format!(
            "escurel-duckir-regression-{}.duckdb",
            std::process::id()
        ));
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("duckdb.wal"));

        let zeros = std::iter::repeat_n("0.0", 768)
            .collect::<Vec<_>>()
            .join(",");
        let insert = |conn: &Connection, id: &str| {
            conn.execute_batch(&format!(
                "INSERT INTO blocks (block_id, page_id, body, dense_vec) \
                 VALUES ('{id}', 'p1', 'hello world', [{zeros}]::FLOAT[768]);"
            ))
        };

        // Fresh boot: full migrate creates `blocks` + the DuckIR index.
        {
            let conn = Connection::open(&path).expect("open fresh");
            Migrator::up(&conn).expect("fresh migrate");
            insert(&conn, "b-fresh").expect("write on the freshly-migrated connection");
        }

        // Restart: the DB already exists, so production skips `up` and only
        // runs `load_extensions` (the single-file reopen recipe). Writing the
        // DuckIR-indexed table must still succeed.
        let conn = Connection::open(&path).expect("reopen");
        Migrator::load_extensions(&conn).expect("load_extensions on reopen");
        insert(&conn, "b-reopen")
            .expect("modifying the DuckIR-indexed blocks table after reopen must succeed");

        drop(conn);
        let _ = std::fs::remove_file(&path);
        let _ = std::fs::remove_file(path.with_extension("duckdb.wal"));
    }
}
