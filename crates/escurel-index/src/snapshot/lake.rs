//! DuckLake attach + publish (DuckLake program, PR 3).
//!
//! [`LakeConfig`] names the lake (catalog DSN + DATA_PATH + object-store
//! credentials); the pure SQL builders ([`install_load_sql`] /
//! [`secret_sql`] / [`attach_sql`]) turn it into the statements the spike
//! validated (docs/notes/discovered/2026-07-17-ducklake-spike-results.md);
//! [`attach_lake`] executes them; [`publish_lake`] copies the indexer's
//! canonical tables into the lake as ONE DuckLake snapshot.
//!
//! Splice discipline: DuckDB has no parameter binding in ATTACH / CREATE
//! SECRET positions, so every spliced value is validated with the same
//! `is_safe_sql_fragment` guard the SQL-view backend uses (rejects quotes,
//! `;`, backslash, control chars — see `backend/sql_view.rs`). The attach
//! alias is FIXED (`lake`), never caller-supplied.

use std::sync::Arc;

use duckdb::{Connection, OptionalExt as _, Transaction, params};
use escurel_embed::Embedder;
use escurel_storage::LaneStore;

use super::{AdoptedIndex, PublishReport, SnapshotError};
use crate::backend::is_safe_sql_fragment;
use crate::indexer::{BLOCKS_DENSE_VEC_DIM, Indexer};
use crate::schema::Migrator;

/// The fixed attach alias. Not configurable — every publish/adopt/SQL
/// builder in this module addresses the lake as `lake.<table>`.
pub(crate) const LAKE_ALIAS: &str = "lake";

/// The canonical tables a publish copies into the lake, in copy order.
/// `blocks` is handled separately (its `dense_vec` needs the `FLOAT[]`
/// cast — DuckLake rejects the fixed-width `FLOAT[768]`).
/// `external_credentials` is deliberately ABSENT: secrets never leave
/// the writer (NEVER add it here).
const PUBLISH_TABLES: [&str; 5] = [
    "pages",
    "links",
    "group_members",
    "external_endpoints",
    "pack_subscriptions",
];

/// Object-store credentials for the lake's DATA_PATH, mapped 1:1 onto a
/// DuckDB `CREATE OR REPLACE SECRET` (spike-verified shapes).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ObjectStoreSecret {
    /// Local-directory DATA_PATH: no secret, no httpfs.
    None,
    /// `gs://` DATA_PATH via an HMAC key pair (`TYPE gcs`).
    Gcs { key_id: String, secret: String },
    /// `s3://` DATA_PATH (MinIO or AWS). `endpoint` is the LITERAL
    /// `host:port` (no scheme) — httpfs honours it verbatim, and a
    /// mismatch means silent unsigned PUTs (docs/spec/storage.md trap).
    S3 {
        endpoint: String,
        access_key_id: String,
        secret_access_key: String,
        region: String,
        use_ssl: bool,
    },
    /// `gdrive://` DATA_PATH — a Google Shared Drive holding the lake's
    /// parquet. Carries no credential material: the `credential_chain`
    /// provider resolves Application Default Credentials at use time, the
    /// same identity the `gdrive` lane store uses.
    ///
    /// Performance note, because this is a genuinely unusual place to put a
    /// lake: DuckLake writes many small parquet files and rewrites metadata
    /// on every commit, and Drive charges a REST round trip per file with
    /// no atomic overwrite and eventually-consistent listings. It works —
    /// the extension tests the combination — but it is orders of magnitude
    /// slower than object storage and should not be assumed production-grade.
    Gdrive {
        drive_id: String,
        scope: String,
        /// Path to a built `gdrive.duckdb_extension`. `None` once the
        /// extension is installable by name from the community repository;
        /// until then a local build has to be `LOAD`ed by path.
        extension_path: Option<String>,
        /// `SET GLOBAL gdrive_permanent_delete = true` on every lake connection: the retention GC then deletes
        /// expired Parquet for good instead of moving it to the Drive trash (the extension's default, which is
        /// recoverable but counts against quota until the trash empties). Off by default.
        permanent_delete: bool,
    },
}

/// Where the lake lives: catalog + data path + object-store credentials.
///
/// `catalog_dsn` containing `=` is a Postgres key/value DSN
/// (`ATTACH 'ducklake:postgres:<dsn>'`); a DSN with NO `=` is treated as
/// a DuckDB-file catalog path (`ATTACH 'ducklake:<path>'`) — the
/// offline-test / dev form the spike verified.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LakeConfig {
    pub catalog_dsn: String,
    pub data_path: String,
    pub object_store: ObjectStoreSecret,
}

impl LakeConfig {
    /// Postgres catalog (`=` in the DSN) vs DuckDB-file catalog. `pub`
    /// (DuckLake PR 8): the server boot path uses this to decide whether
    /// to attach the shared chat Postgres table — a DuckDB-file catalog
    /// (dev/test only; production per ADR-0009 is always Postgres) has
    /// no Postgres database to attach chat into, so chat stays on the
    /// local `chat_messages` table in that shape.
    #[must_use]
    pub fn is_pg_catalog(&self) -> bool {
        self.catalog_dsn.contains('=')
    }

    /// Remote DATA_PATH needs a secret, and (for the httpfs schemes) the
    /// httpfs extension. `gdrive://` is remote too but is served by the
    /// gdrive extension rather than httpfs — see [`Self::needs_httpfs`].
    fn is_remote_data_path(&self) -> bool {
        self.data_path.starts_with("gs://")
            || self.data_path.starts_with("s3://")
            || self.is_gdrive_data_path()
    }

    /// `gdrive://` is its own filesystem: loading httpfs for it would be
    /// useless, and NOT loading the gdrive extension would make the path
    /// unresolvable.
    fn is_gdrive_data_path(&self) -> bool {
        self.data_path.starts_with("gdrive://")
    }

    /// Only the httpfs-backed remote schemes need httpfs.
    fn needs_httpfs(&self) -> bool {
        self.is_remote_data_path() && !self.is_gdrive_data_path()
    }
}

/// Validate every value this module splices. Fail-closed: empty values,
/// splice-unsafe characters, a secret type that disagrees with the
/// DATA_PATH scheme, or a local DATA_PATH that is not an existing
/// directory (catches a typo'd DSN-ish string landing in `data_path`).
fn validate(cfg: &LakeConfig) -> Result<(), SnapshotError> {
    let bad = |what: &str| Err(SnapshotError::InvalidLakeConfig(what.to_owned()));
    if cfg.catalog_dsn.is_empty() {
        return bad("catalog_dsn is empty");
    }
    if !is_safe_sql_fragment(&cfg.catalog_dsn) {
        return bad("catalog_dsn contains a splice-unsafe character");
    }
    if cfg.data_path.is_empty() {
        return bad("data_path is empty");
    }
    if !is_safe_sql_fragment(&cfg.data_path) {
        return bad("data_path contains a splice-unsafe character");
    }
    match (&cfg.object_store, cfg.is_remote_data_path()) {
        (ObjectStoreSecret::None, false) => {
            if !std::path::Path::new(&cfg.data_path).is_dir() {
                return bad("local data_path is not an existing directory");
            }
        }
        (ObjectStoreSecret::None, true) => {
            return bad(
                "a remote (gs:// / s3:// / gdrive://) data_path needs an object-store secret",
            );
        }
        (
            ObjectStoreSecret::Gdrive {
                drive_id,
                scope,
                extension_path,
                ..
            },
            _,
        ) => {
            if !cfg.data_path.starts_with("gdrive://") {
                return bad("a Gdrive secret requires a gdrive:// data_path");
            }
            if drive_id.is_empty() || scope.is_empty() {
                return bad("gdrive secret has an empty field");
            }
            if !is_safe_sql_fragment(drive_id) || !is_safe_sql_fragment(scope) {
                return bad("gdrive secret contains a splice-unsafe character");
            }
            // The extension path is spliced into a LOAD, so it gets the
            // same treatment as the credential literals.
            if let Some(path) = extension_path {
                if path.is_empty() {
                    return bad("gdrive extension_path is empty");
                }
                if !is_safe_sql_fragment(path) {
                    return bad("gdrive extension_path contains a splice-unsafe character");
                }
            }
        }
        (ObjectStoreSecret::Gcs { key_id, secret }, _) => {
            if !cfg.data_path.starts_with("gs://") {
                return bad("a Gcs secret requires a gs:// data_path");
            }
            if key_id.is_empty() || secret.is_empty() {
                return bad("gcs secret has an empty field");
            }
            if !is_safe_sql_fragment(key_id) || !is_safe_sql_fragment(secret) {
                return bad("gcs secret contains a splice-unsafe character");
            }
        }
        (
            ObjectStoreSecret::S3 {
                endpoint,
                access_key_id,
                secret_access_key,
                region,
                use_ssl: _,
            },
            _,
        ) => {
            if !cfg.data_path.starts_with("s3://") {
                return bad("an S3 secret requires an s3:// data_path");
            }
            if endpoint.is_empty()
                || access_key_id.is_empty()
                || secret_access_key.is_empty()
                || region.is_empty()
            {
                return bad("s3 secret has an empty field");
            }
            if ![endpoint, access_key_id, secret_access_key, region]
                .iter()
                .all(|s| is_safe_sql_fragment(s))
            {
                return bad("s3 secret contains a splice-unsafe character");
            }
        }
    }
    Ok(())
}

/// The INSTALL/LOAD prelude every lake connection runs. `INSTALL` is NOT
/// implied by a bare `LOAD` (recorded spike gotcha), so both always run;
/// `postgres` only for a Postgres catalog, `httpfs` only for a remote
/// DATA_PATH. Pure — inspectable without a DB.
#[must_use]
pub fn install_load_sql(cfg: &LakeConfig) -> String {
    let mut sql = String::from("INSTALL ducklake; LOAD ducklake;");
    if cfg.is_pg_catalog() {
        sql.push_str(" INSTALL postgres; LOAD postgres;");
    }
    if cfg.needs_httpfs() {
        sql.push_str(" INSTALL httpfs; LOAD httpfs;");
    }
    if cfg.is_gdrive_data_path() {
        // By path, not by name: the extension is not in the community
        // repository yet, so `INSTALL gdrive` has nothing to resolve. The
        // path form also means the loading connection must have been opened
        // with allow_unsigned_extensions — a local build is unsigned.
        match &cfg.object_store {
            ObjectStoreSecret::Gdrive {
                extension_path: Some(path),
                ..
            } => sql.push_str(&format!(" LOAD '{path}';")),
            _ => sql.push_str(" INSTALL gdrive; LOAD gdrive;"),
        }
        // DuckLake never rewrites a data file in place (every write is a new, uniquely named Parquet file), so
        // the extension may trust a cached leaf and skip its per-open `files.get` revalidation (~270 ms per
        // open on Drive; a lake read opens one file per Parquet object). Declared for the DATA_PATH only: the
        // lane store rewrites its files in place and is a different DuckDB instance, so it is never affected.
        sql.push_str(&format!(
            " SET GLOBAL gdrive_immutable_prefixes = '{}';",
            cfg.data_path.replace('\'', "''")
        ));
        if let ObjectStoreSecret::Gdrive {
            permanent_delete: true,
            ..
        } = &cfg.object_store
        {
            sql.push_str(" SET GLOBAL gdrive_permanent_delete = true;");
        }
    }
    sql
}

/// The `CREATE OR REPLACE SECRET` statement for the DATA_PATH's object
/// store, `None` for a local directory. Validates the whole config
/// (fail-closed) before splicing the credential literals.
pub fn secret_sql(cfg: &LakeConfig) -> Result<Option<String>, SnapshotError> {
    validate(cfg)?;
    Ok(match &cfg.object_store {
        ObjectStoreSecret::None => None,
        ObjectStoreSecret::Gcs { key_id, secret } => Some(format!(
            "CREATE OR REPLACE SECRET escurel_lake_store \
             (TYPE gcs, KEY_ID '{key_id}', SECRET '{secret}');"
        )),
        ObjectStoreSecret::S3 {
            endpoint,
            access_key_id,
            secret_access_key,
            region,
            use_ssl,
        } => Some(format!(
            "CREATE OR REPLACE SECRET escurel_lake_store \
             (TYPE s3, KEY_ID '{access_key_id}', SECRET '{secret_access_key}', \
              ENDPOINT '{endpoint}', URL_STYLE 'path', USE_SSL {use_ssl}, \
              REGION '{region}');"
        )),
        // DRIVE_ID, not ROOT_FOLDER_ID: a `0A…` id is a Shared Drive root,
        // and only DRIVE_ID also sets the `corpora=drive` listing scope it
        // needs. And DRIVE_SCOPE, not SCOPE — `SCOPE` is DuckDB's own
        // reserved path-scoping clause, so a secret using it matches
        // nothing at all, silently.
        ObjectStoreSecret::Gdrive {
            drive_id, scope, ..
        } => Some(format!(
            "CREATE OR REPLACE SECRET escurel_lake_store \
             (TYPE gdrive, PROVIDER credential_chain, DRIVE_ID '{drive_id}', \
              DRIVE_SCOPE '{scope}');"
        )),
    })
}

/// The `ATTACH IF NOT EXISTS 'ducklake:…' AS lake (DATA_PATH '…')`
/// statement (`, READ_ONLY` for readers). Validates the whole config
/// before splicing; the alias is fixed.
///
/// The writer form disables DuckLake data inlining
/// (`DATA_INLINING_ROW_LIMIT 0`): with a Postgres catalog, small writes
/// are otherwise inlined into catalog rows and NO Parquet ever reaches
/// the DATA_PATH — the publish "succeeds" while the object store stays
/// empty (see docs/notes/discovered/2026-07-17-ducklake-data-inlining.md).
pub fn attach_sql(cfg: &LakeConfig, read_only: bool) -> Result<String, SnapshotError> {
    validate(cfg)?;
    let target = if cfg.is_pg_catalog() {
        format!("ducklake:postgres:{}", cfg.catalog_dsn)
    } else {
        format!("ducklake:{}", cfg.catalog_dsn)
    };
    let opts = if read_only {
        ", READ_ONLY"
    } else {
        ", DATA_INLINING_ROW_LIMIT 0"
    };
    Ok(format!(
        "ATTACH IF NOT EXISTS '{target}' AS {LAKE_ALIAS} (DATA_PATH '{}'{opts});",
        cfg.data_path
    ))
}

/// Run the three builders on `conn`: extensions, secret (if any),
/// ATTACH. Idempotent — `ATTACH IF NOT EXISTS` makes a re-run against an
/// already-attached connection a no-op, `INSTALL`/`CREATE OR REPLACE
/// SECRET` are idempotent by construction.
/// The number of pages in the attached lake: 0 when the lake has no `pages` table yet (a fresh lake is
/// empty), an error when the table exists but cannot be read. The publish guards compare against this; a
/// read failure must refuse the publish (`LakePagesUnreadable`), never look like an empty lake.
fn lake_page_count(conn: &Connection) -> Result<i64, SnapshotError> {
    let has_pages: i64 = conn
        .query_row(
            "SELECT count(*) FROM duckdb_tables() WHERE database_name = ? AND table_name = 'pages'",
            [LAKE_ALIAS],
            |row| row.get(0),
        )
        .map_err(|source| SnapshotError::LakePagesUnreadable { source })?;
    if has_pages == 0 {
        return Ok(0);
    }
    conn.query_row(
        &format!("SELECT count(*) FROM {LAKE_ALIAS}.pages"),
        [],
        |row| row.get(0),
    )
    .map_err(|source| SnapshotError::LakePagesUnreadable { source })
}

pub fn attach_lake(
    conn: &Connection,
    cfg: &LakeConfig,
    read_only: bool,
) -> Result<(), SnapshotError> {
    conn.execute_batch(&install_load_sql(cfg))?;
    if let Some(sql) = secret_sql(cfg)? {
        conn.execute_batch(&sql)?;
    }
    conn.execute_batch(&attach_sql(cfg, read_only)?)?;
    Ok(())
}

/// UPDATEs that blank customer-derived bytes out of the catalog's
/// column-statistics tables (#309 / substrate SPEC §5).
///
/// DuckLake stores each column's `min_value` / `max_value` as VARCHAR in
/// `ducklake_table_column_stats` / `ducklake_file_column_stats` — for a
/// text column that is a literal (possibly complete) customer value in
/// the catalog database, which SPEC §5 reserves for metadata. The
/// extension offers no option to disable stats (probed: no
/// `ducklake_set_option` name covers them; `ENCRYPTED` encrypts parquet
/// but still writes plaintext stats — see
/// docs/notes/discovered/2026-08-13-ducklake-column-stats-leak.md), so
/// escurel blanks them after every commit it makes. NULL bounds are
/// spec-legal "unknown": DuckLake's own pruning query treats
/// `min_value IS NULL` as un-prunable, and escurel's readers adopt whole
/// tables rather than prune, so the only cost is lost file-skipping the
/// deployment never used.
///
/// The metadata catalog rides along under `__ducklake_metadata_<alias>`
/// whichever alias attached it; both the corpus (`lake`) and append
/// (`append_lake`) attaches reach the SAME physical tables, so one
/// scrub through either covers every row. Between an append and the
/// next publish/compaction the freshly written stats persist — the
/// residency window is one publish interval, not forever.
pub(crate) fn scrub_column_stats_sql(alias: &str) -> String {
    format!(
        "UPDATE __ducklake_metadata_{alias}.ducklake_table_column_stats \
           SET min_value = NULL, max_value = NULL, extra_stats = NULL \
         WHERE min_value IS NOT NULL OR max_value IS NOT NULL \
            OR extra_stats IS NOT NULL; \
         UPDATE __ducklake_metadata_{alias}.ducklake_file_column_stats \
           SET min_value = NULL, max_value = NULL, extra_stats = NULL \
         WHERE min_value IS NOT NULL OR max_value IS NOT NULL \
            OR extra_stats IS NOT NULL;"
    )
}

/// Publish the indexer's canonical tables into the lake as ONE DuckLake
/// snapshot (one transaction = one snapshot, spike-verified — readers
/// see all-or-nothing).
///
/// Skips (cheaply, no attach) when [`Indexer::mutation_epoch`] still
/// equals `last_published_epoch`. Otherwise: take the indexer's write
/// lock (serialising against ingest), then the connection mutex for the
/// WHOLE SQL sequence (the mutex is non-reentrant — no other locking
/// `Indexer` method may run while it is held), attach idempotently, and
/// copy `pages`/`links`/`blocks`/`group_members`/`external_endpoints`/
/// `pack_subscriptions` + the single-row `escurel_manifest` in one
/// transaction. `blocks.dense_vec` is cast to `FLOAT[]` on the way out
/// (DuckLake rejects `FLOAT[768]`); `external_credentials` is NEVER
/// published.
pub async fn publish_lake(
    ix: &Indexer,
    cfg: &LakeConfig,
    last_published_epoch: Option<u64>,
) -> Result<PublishReport, SnapshotError> {
    publish_lake_with(ix, cfg, last_published_epoch, PublishOptions::default()).await
}

/// Knobs for [`publish_lake_with`].
#[derive(Debug, Clone, Copy, Default)]
pub struct PublishOptions {
    /// Allow a publish whose corpus is far smaller than the lake it overwrites (a deliberate mass
    /// delete). Off by default: see [`SnapshotError::RefusedPartialPublish`].
    pub allow_shrink: bool,
}

/// [`publish_lake`] with explicit [`PublishOptions`].
pub async fn publish_lake_with(
    ix: &Indexer,
    cfg: &LakeConfig,
    last_published_epoch: Option<u64>,
    opts: PublishOptions,
) -> Result<PublishReport, SnapshotError> {
    // Lock order: write lock first (blocks new ingest from starting its
    // embed→write sequence), then the connection mutex (blocks every
    // other SQL user, including merge/rebuild paths that skip the write
    // lock). The epoch is read AFTER both are held so it names exactly
    // the state this publish snapshots.
    let _write = ix.write_guard().await;
    let mut conn = ix.conn.lock().await;
    let epoch = ix.mutation_epoch();
    // A QUARANTINED tenant (legacy `type:` pages, awaiting `migrate_kind`) has an index that was never,
    // or only partly, derived from its lane. Publishing it would hand every reader an empty or stale
    // corpus that looks healthy (a reader adopts the newest snapshot and never sees the lane): found
    // by `escurel-server/tests/suite/reader_legacy_lake.rs`. Skip until the migration lifts it.
    if ix.legacy_quarantine().is_some() {
        return Ok(PublishReport {
            snapshot_id: -1,
            epoch,
            pages: 0,
            blocks: 0,
            skipped: true,
        });
    }
    // A rebuild that truncated the index and did not finish leaves it partial: refuse, whatever the
    // epoch says. (Found 2026-10-14: a rebuild whose client gave up, then a publish of 91 of ~183 pages.)
    if ix.rebuild_incomplete() {
        return Err(SnapshotError::RefusedIncompleteIndex);
    }
    if last_published_epoch == Some(epoch) {
        return Ok(PublishReport {
            snapshot_id: -1,
            epoch,
            pages: 0,
            blocks: 0,
            skipped: true,
        });
    }

    attach_lake(&conn, cfg, false)?;

    // Refuse to publish an empty corpus over a lake that holds one.
    //
    // Every table below is `CREATE OR REPLACE ... AS SELECT * FROM <local>`,
    // an unconditional whole-corpus overwrite from this process's local
    // DuckDB. So a local index that was emptied — by a rebuild against an
    // unreachable store, historically — propagates that emptiness into the
    // lake, and retention GC then prunes the Parquet that held the real
    // corpus. That is the last link of the chain this guard closes; the
    // earlier links (a lying `list`, a rebuild that truncates against it)
    // are closed separately, and this is deliberately independent of them.
    //
    // Publishing an empty corpus into an empty lake stays legal: it is only
    // a refusal when there is something to lose.
    {
        let local_pages: i64 =
            conn.query_row("SELECT count(*) FROM pages", [], |row| row.get(0))?;
        if local_pages == 0 {
            let lake_pages = lake_page_count(&conn)?;
            if lake_pages > 0 {
                return Err(SnapshotError::RefusedEmptyPublish { lake_pages });
            }
        } else if !opts.allow_shrink {
            // The same wholesale overwrite, from a corpus that is not empty but is far too small to
            // be the real one (a partial rebuild, a store that listed only part of the lane). A
            // tiny lake is exempt (deleting two of three pages is ordinary editing); a deliberate
            // mass delete passes `allow_shrink`.
            let lake_pages = lake_page_count(&conn)?;
            if lake_pages >= PARTIAL_PUBLISH_FLOOR && local_pages * 2 < lake_pages {
                return Err(SnapshotError::RefusedPartialPublish {
                    local_pages,
                    lake_pages,
                });
            }
        }
    }

    Migrator::ensure_embedding_space(&conn)?;
    let tx = conn.transaction()?;
    for table in PUBLISH_TABLES {
        tx.execute_batch(&format!(
            "CREATE OR REPLACE TABLE {LAKE_ALIAS}.{table} AS SELECT * FROM {table};"
        ))?;
    }
    // DuckLake rejects the fixed-width FLOAT[768]; the lake carries the
    // list type and the (PR 4) adopt path casts back ::FLOAT[768].
    tx.execute_batch(&format!(
        "CREATE OR REPLACE TABLE {LAKE_ALIAS}.blocks \
         AS SELECT * REPLACE (dense_vec::FLOAT[] AS dense_vec) FROM blocks;"
    ))?;
    // When the writer is running degraded (`ZeroEmbedder`) over vectors
    // reconciled from an earlier real model, prefer the durable
    // `embedding_space.model_id` so the manifest stays accurate for readers.
    let manifest_model_id = if !ix.embedder.is_semantic() {
        tx.query_row("SELECT model_id FROM embedding_space LIMIT 1", [], |r| {
            r.get::<_, String>(0)
        })
        .optional()?
        .filter(|m| !m.is_empty())
        .unwrap_or_else(|| ix.embedder.model_id())
    } else {
        ix.embedder.model_id()
    };
    // Single-row manifest: CREATE OR REPLACE inside the same transaction
    // is the upsert (same snapshot as the data it describes). Pins the
    // embedding space (model_id + dim) and schema version so an adopting
    // reader can refuse a lake it cannot serve.
    tx.execute(
        &format!(
            "CREATE OR REPLACE TABLE {LAKE_ALIAS}.escurel_manifest AS \
             SELECT ?::INTEGER AS schema_version, ?::VARCHAR AS model_id, \
                    ?::INTEGER AS dim, ?::VARCHAR AS escurel_version, \
                    (SELECT count(*) FROM pages) AS pages, \
                    (SELECT count(*) FROM blocks) AS blocks, \
                    ?::BIGINT AS published_epoch"
        ),
        params![
            i64::from(Migrator::SCHEMA_VERSION),
            manifest_model_id,
            BLOCKS_DENSE_VEC_DIM as i64,
            env!("CARGO_PKG_VERSION"),
            i64::try_from(epoch).map_err(|_| {
                SnapshotError::InvalidLakeConfig("mutation epoch overflows i64".to_owned())
            })?,
        ],
    )?;
    tx.commit()?;

    // Report from the committed lake state (same connection, post-commit).
    let (pages, blocks): (i64, i64) = conn.query_row(
        &format!("SELECT pages, blocks FROM {LAKE_ALIAS}.escurel_manifest"),
        [],
        |r| Ok((r.get(0)?, r.get(1)?)),
    )?;
    let snapshot_id: i64 = conn.query_row(
        &format!("SELECT max(snapshot_id) FROM ducklake_snapshots('{LAKE_ALIAS}')"),
        [],
        |r| r.get(0),
    )?;
    // Residency (#309): blank the column stats this publish just wrote
    // into the catalog — see `scrub_column_stats_sql`.
    conn.execute_batch(&scrub_column_stats_sql(LAKE_ALIAS))?;
    Ok(PublishReport {
        snapshot_id,
        epoch,
        pages: u64::try_from(pages).unwrap_or(0),
        blocks: u64::try_from(blocks).unwrap_or(0),
        skipped: false,
    })
}

/// Publish exactly one page's rows into the lake, synchronously, so a
/// caller (`update_page` and friends) can hold `ok:true` until the write
/// is durable in the lake, not just in the local DuckDB.
///
/// This is deliberately NOT `publish_lake`: that copies all
/// [`PUBLISH_TABLES`] with `CREATE OR REPLACE TABLE .. AS SELECT *`,
/// O(corpus) per call — fine on a 5-minute timer, ruinous per write.
/// This instead mirrors the exact rows a single-page write touches —
/// `pages`/`blocks` keyed by `page_id`, `links` keyed by `src_page`
/// (the local write already does a full `src_page` refresh, see
/// `Indexer::update_page_as`) — via scoped `DELETE` + `INSERT ... SELECT`
/// in one transaction, O(page).
///
/// Deliberately does NOT touch `escurel_manifest` (its `pages`/`blocks`
/// counts are corpus-wide and would go stale here) or advance the
/// caller's `last_published_epoch` bookkeeping — the periodic
/// [`publish_lake`] still owns those, plus the other
/// [`PUBLISH_TABLES`] (`group_members`, `external_endpoints`,
/// `pack_subscriptions`) this scoped path does not touch. Callers
/// should still run the periodic full publish; this only closes the
/// window between a write and that publish for the tables an
/// individual page write can change.
///
/// Must be called with `Indexer::write_guard` already held (same lock
/// order `publish_lake` documents) so this cannot interleave with a
/// concurrent full publish or another page's scoped publish racing the
/// same lake tables.
///
/// # Why every INSERT here is `BY NAME`
///
/// The lake's tables are created ONCE and then outlive many local schema
/// migrations, while `publish_lake` re-establishes its tables wholesale
/// (`CREATE OR REPLACE TABLE … AS SELECT *`) and so silently self-heals.
/// This scoped path only ever INSERTs, so it is the one that meets a lake
/// whose column ORDER no longer matches the local table's.
///
/// The orders genuinely diverge. `pages` declares `last_written_by` between
/// `at_ts` and `created_at` (`sql/0001_b_tables.sql`), but a database
/// provisioned before that column existed gains it by `ALTER TABLE … ADD
/// COLUMN` (`sql/0011_write_attribution.sql`), which APPENDS it last —
/// after `created_at`, `updated_at` and the `scenario` column that 0003
/// appended before it. Both databases are correct and every other query is
/// column-named, so nothing notices until a positional `SELECT *` copies
/// one into the other:
///
/// ```text
/// Conversion Error: invalid timestamp field format: "anonymous",
///   expected format is (YYYY-MM-DD HH:MM:SS…)
///   when casting from source column last_written_by
/// ```
///
/// That is a principal landing in `created_at`, and it makes a tenant
/// permanently unwritable — every `update_page` fails after the local write
/// succeeds, so the page survives until the next boot and then disappears.
/// `BY NAME` matches on the column name like
/// [`Indexer::load_from_lake`] already does, and [`ensure_lake_columns`]
/// first adds anything the lake is missing so the name match cannot fail.
/// Add to `{LAKE_ALIAS}.<table>` any column the local `<table>` has and it
/// does not, so a name-matched INSERT cannot fail on a lake that predates a
/// migration.
///
/// The lake's copy of a table is created once (`CREATE TABLE IF NOT EXISTS
/// … AS SELECT * FROM <table> WHERE false`) and then lives for the life of
/// the deployment, so it freezes whatever the local schema was on that day.
/// `Migrator`'s `ensure_*` methods keep adding columns to the local side on
/// every boot — `pages.last_written_by` (0011), `blocks.context` (0007) —
/// and none of them reach across the attach. Without this, the first scoped
/// publish after such a migration fails against an older lake.
///
/// Only ADDs. A column the lake has and the local schema does not is left
/// alone: this path must not drop data it does not understand.
fn ensure_lake_columns(tx: &Transaction<'_>, table: &str) -> Result<(), SnapshotError> {
    let mut stmt = tx.prepare(
        "SELECT column_name, data_type FROM information_schema.columns \
         WHERE table_catalog = current_database() AND table_schema = 'main' \
           AND table_name = ? \
           AND column_name NOT IN ( \
             SELECT column_name FROM information_schema.columns \
             WHERE table_catalog = ? AND table_name = ?)",
    )?;
    let missing: Vec<(String, String)> = stmt
        .query_map(params![table, LAKE_ALIAS, table], |row| {
            Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
        })?
        .collect::<Result<_, _>>()?;
    drop(stmt);

    for (column, ty) in missing {
        // Both values come from our own catalog, never from a caller, but
        // splice through the same guard every other spliced fragment in this
        // module uses rather than trusting provenance.
        if !is_safe_sql_fragment(&column) || !is_safe_sql_fragment(&ty) {
            return Err(SnapshotError::InvalidLakeConfig(format!(
                "refusing to splice column `{column}` ({ty}) into an ALTER"
            )));
        }
        tx.execute_batch(&format!(
            "ALTER TABLE {LAKE_ALIAS}.{table} ADD COLUMN IF NOT EXISTS {column} {ty};"
        ))?;
    }
    Ok(())
}

pub fn publish_page_sync(
    conn: &mut Connection,
    cfg: &LakeConfig,
    page_id: &str,
    model_id: &str,
) -> Result<(), SnapshotError> {
    attach_lake(conn, cfg, false)?;
    let tx = conn.transaction()?;
    // A tenant's very first write hits an empty lake: none of these
    // tables exist yet (`publish_lake`'s `CREATE OR REPLACE TABLE`
    // creates-if-missing; a bare `DELETE`/`INSERT` here would not).
    // `WHERE false` establishes the schema — including the blocks
    // FLOAT[] cast — with zero rows, so it's a no-op once the table is
    // real.
    //
    // #563: this ALSO creates (empty) group_members/external_endpoints/
    // pack_subscriptions — tables this scoped path never writes rows
    // into (that stays publish_lake's job) — because
    // `Indexer::load_from_lake` (a writer boot's #563 adoption) does an
    // unconditional bulk INSERT from all of them. Without an empty
    // table here, a lake whose only durability has ever come from this
    // scoped path (periodic publish off, or simply hasn't ticked yet)
    // would have real pages/blocks/links but no group_members table at
    // all, and a second writer boot's adoption would hard-error rather
    // than correctly finding nothing to adopt for it.
    tx.execute_batch(&format!(
        "CREATE TABLE IF NOT EXISTS {LAKE_ALIAS}.pages AS SELECT * FROM pages WHERE false;
         CREATE TABLE IF NOT EXISTS {LAKE_ALIAS}.blocks AS \
             SELECT * REPLACE (dense_vec::FLOAT[] AS dense_vec) FROM blocks WHERE false;
         CREATE TABLE IF NOT EXISTS {LAKE_ALIAS}.links AS SELECT * FROM links WHERE false;
         CREATE TABLE IF NOT EXISTS {LAKE_ALIAS}.group_members \
             AS SELECT * FROM group_members WHERE false;
         CREATE TABLE IF NOT EXISTS {LAKE_ALIAS}.external_endpoints \
             AS SELECT * FROM external_endpoints WHERE false;
         CREATE TABLE IF NOT EXISTS {LAKE_ALIAS}.pack_subscriptions \
             AS SELECT * FROM pack_subscriptions WHERE false;"
    ))?;
    // The CREATE above only fires for a lake that has never been published
    // to. An EXISTING lake froze its column set on the day it was created,
    // so bring the three tables this path writes up to the local schema
    // before any name-matched INSERT touches them.
    for table in ["pages", "blocks", "links"] {
        ensure_lake_columns(&tx, table)?;
    }
    // #563: `escurel_manifest` carries the compat fields
    // (`adopt_lake`/`adopt_lake_for_writer`'s `check_manifest_compat`
    // reads schema_version/model_id/dim, nothing else) that a writer
    // boot's adoption gate needs to trust this lake at all. A deployment
    // that relies solely on this scoped path (periodic publish off, or
    // simply hasn't ticked yet) would otherwise have real data but no
    // manifest — `adopt_lake_for_writer` correctly refuses that
    // (indistinguishable from "data tables with no manifest" some other
    // way), so a second writer boot could never adopt, and the fix for
    // #563 would make such a deployment permanently unbootable rather
    // than just briefly non-durable. `IF NOT EXISTS`: never overwrite a
    // real publish_lake's accurate pages/blocks/published_epoch with
    // this placeholder — those fields are corpus-wide and this path
    // doesn't touch them by design (see the fn doc above).
    tx.execute(
        &format!(
            "CREATE TABLE IF NOT EXISTS {LAKE_ALIAS}.escurel_manifest AS \
             SELECT ?::INTEGER AS schema_version, ?::VARCHAR AS model_id, \
                    ?::INTEGER AS dim, ?::VARCHAR AS escurel_version, \
                    0::BIGINT AS pages, 0::BIGINT AS blocks, \
                    0::BIGINT AS published_epoch"
        ),
        params![
            i64::from(Migrator::SCHEMA_VERSION),
            model_id,
            BLOCKS_DENSE_VEC_DIM as i64,
            env!("CARGO_PKG_VERSION"),
        ],
    )?;
    tx.execute(
        &format!("DELETE FROM {LAKE_ALIAS}.pages WHERE page_id = ?"),
        params![page_id],
    )?;
    tx.execute(
        &format!("INSERT INTO {LAKE_ALIAS}.pages BY NAME SELECT * FROM pages WHERE page_id = ?"),
        params![page_id],
    )?;
    tx.execute(
        &format!("DELETE FROM {LAKE_ALIAS}.blocks WHERE page_id = ?"),
        params![page_id],
    )?;
    tx.execute(
        &format!(
            "INSERT INTO {LAKE_ALIAS}.blocks BY NAME \
             SELECT * REPLACE (dense_vec::FLOAT[] AS dense_vec) \
             FROM blocks WHERE page_id = ?"
        ),
        params![page_id],
    )?;
    tx.execute(
        &format!("DELETE FROM {LAKE_ALIAS}.links WHERE src_page = ?"),
        params![page_id],
    )?;
    tx.execute(
        &format!("INSERT INTO {LAKE_ALIAS}.links BY NAME SELECT * FROM links WHERE src_page = ?"),
        params![page_id],
    )?;
    tx.commit()?;
    Ok(())
}

/// Prune old DuckLake snapshots (+ the Parquet files only they
/// reference), keeping the `keep` most recent snapshots (DuckLake
/// program, PR 7).
///
/// `keep == 0` disables GC outright (a no-op, `Ok(0)`) — the same
/// "0 = disabled" convention `ESCUREL_SNAPSHOT_PUBLISH_SECS` uses.
/// Otherwise: read the `keep`-th-from-newest snapshot's `snapshot_time`
/// as the cutoff (`ORDER BY snapshot_id DESC LIMIT 1 OFFSET keep - 1`;
/// fewer than `keep` snapshots exist → no cutoff row → nothing to
/// prune), then `CALL ducklake_expire_snapshots(.., older_than =>
/// cutoff)` followed by `CALL ducklake_cleanup_old_files(..,
/// cleanup_all => true)` to reclaim the now-orphaned Parquet.
///
/// Verified empirically against a scratch lake (`duckdb` CLI,
/// docs/notes/discovered/2026-07-18-ducklake-snapshot-gc.md):
/// `ducklake_expire_snapshots` NEVER prunes the current (newest)
/// snapshot even when `older_than` names a time after it, and passing
/// `older_than => NULL` crashes the extension with an internal error —
/// the `Option` guard above exists specifically to avoid that call
/// shape.
///
/// With a Postgres catalog it runs on its own lake connection, never the
/// indexer's: a pass over a large backlog on a slow store (Drive deletes one
/// file per request, and rate-limits) once held that connection for 31 minutes
/// and every read waited behind it
/// (docs/notes/discovered/2026-11-01-lake-gc-blocks-reads.md). A DuckDB-file
/// catalog cannot be shared between instances, so there it uses the indexer's
/// connection, step by step. Expiry goes in chunks of [`GcOptions::chunk`]
/// snapshots, each under the indexer's write guard so it never interleaves
/// with a publish; the file cleanup after each chunk takes no write guard.
pub async fn gc_lake_snapshots(
    ix: &Indexer,
    cfg: &LakeConfig,
    keep: u32,
) -> Result<u64, SnapshotError> {
    gc_lake_snapshots_with(ix, cfg, keep, GcOptions::default()).await
}

/// Tuning for [`gc_lake_snapshots_with`].
#[derive(Clone)]
pub struct GcOptions {
    /// Snapshots expired per step.
    pub chunk: usize,
    /// Test seam: runs on the GC's thread after each step, with no lock held.
    #[doc(hidden)]
    pub between_chunks: Option<Arc<dyn Fn() + Send + Sync>>,
}

impl Default for GcOptions {
    fn default() -> Self {
        Self {
            chunk: GC_EXPIRE_CHUNK,
            between_chunks: None,
        }
    }
}

/// Snapshots expired per step, so a writer waits for one step and not for a whole backlog.
const GC_EXPIRE_CHUNK: usize = 100;

/// [`gc_lake_snapshots`] with explicit [`GcOptions`].
pub async fn gc_lake_snapshots_with(
    ix: &Indexer,
    cfg: &LakeConfig,
    keep: u32,
    opts: GcOptions,
) -> Result<u64, SnapshotError> {
    if keep == 0 {
        return Ok(0);
    }
    let keep = keep as usize;
    let chunk = opts.chunk.max(1);
    // Two passes at once would both try to delete the same files.
    let _gc = ix.gc_lock.lock().await;
    let conn = GcConn::open(ix, cfg).await?;

    let times: Vec<String> = conn
        .run(ix, |c| {
            let mut stmt = c.prepare(&format!(
                "SELECT CAST(snapshot_time AS VARCHAR) FROM ducklake_snapshots('{LAKE_ALIAS}') \
                 ORDER BY snapshot_id"
            ))?;
            let rows = stmt.query_map([], |r| r.get(0))?;
            Ok(rows.collect::<Result<_, _>>()?)
        })
        .await?;
    // Fewer published snapshots than `keep`: nothing to prune.
    if times.len() <= keep {
        return Ok(0);
    }
    let expirable = times.len() - keep;
    // Each step expires every snapshot older than its boundary; the last
    // boundary is the `keep`-th newest snapshot, the cutoff a single pass used.
    let boundaries = (chunk..expirable)
        .step_by(chunk)
        .chain(std::iter::once(expirable))
        .map(|i| times[i].clone());

    for boundary in boundaries {
        // Expiry rewrites the catalog, so it must not interleave with a
        // publish; it is a catalog-only step and holds the write guard briefly.
        let write = ix.write_guard().await;
        conn.run(ix, move |c| {
            c.execute(
                &format!(
                    "CALL ducklake_expire_snapshots('{LAKE_ALIAS}', older_than => ?::TIMESTAMPTZ)"
                ),
                params![boundary],
            )?;
            Ok(())
        })
        .await?;
        drop(write);
        // Deleting the orphaned files is the slow part on a remote store (one
        // request per file, rate-limited on Drive). No snapshot references
        // them any more, so it needs no write guard.
        conn.run(ix, |c| {
            c.execute_batch(&format!(
                "CALL ducklake_cleanup_old_files('{LAKE_ALIAS}', cleanup_all => true);"
            ))?;
            Ok(())
        })
        .await?;
        if let Some(hook) = opts.between_chunks.clone() {
            blocking(move || {
                hook();
                Ok(())
            })
            .await?;
        }
    }

    let after: i64 = conn
        .run(ix, |c| {
            Ok(c.query_row(
                &format!("SELECT count(*) FROM ducklake_snapshots('{LAKE_ALIAS}')"),
                [],
                |r| r.get(0),
            )?)
        })
        .await?;
    Ok(u64::try_from(times.len() as i64 - after).unwrap_or(0))
}

/// The connection a GC pass runs on.
enum GcConn {
    /// Its own, for a Postgres catalog: the catalog is a shared server, so a
    /// second DuckDB instance is just another client, and reads never wait.
    Own(Arc<std::sync::Mutex<Connection>>),
    /// The indexer's, for a DuckDB-file catalog: a second instance on the
    /// same catalog file has its writes lost under the first one's.
    /// Chunking still frees the connection between steps.
    Shared,
}

impl GcConn {
    async fn open(ix: &Indexer, cfg: &LakeConfig) -> Result<Self, SnapshotError> {
        if !cfg.is_pg_catalog() {
            let conn = ix.conn.lock().await;
            attach_lake(&conn, cfg, false)?;
            return Ok(Self::Shared);
        }
        let cfg = cfg.clone();
        let conn = blocking(move || {
            let conn = Connection::open_in_memory_with_flags(Migrator::connection_config()?)
                .map_err(|source| SnapshotError::DuckdbOpen {
                    path: ":memory: (lake gc)".to_owned(),
                    source,
                })?;
            attach_lake(&conn, &cfg, false)?;
            Ok(conn)
        })
        .await?;
        Ok(Self::Own(Arc::new(std::sync::Mutex::new(conn))))
    }

    async fn run<T, F>(&self, ix: &Indexer, f: F) -> Result<T, SnapshotError>
    where
        T: Send + 'static,
        F: FnOnce(&Connection) -> Result<T, SnapshotError> + Send + 'static,
    {
        match self {
            Self::Own(conn) => {
                let conn = Arc::clone(conn);
                blocking(move || f(&conn.lock().unwrap_or_else(|e| e.into_inner()))).await
            }
            Self::Shared => f(&*ix.conn.lock().await),
        }
    }
}

/// Run `f` on the blocking pool: DuckDB calls block, and a GC pass can run for minutes.
async fn blocking<T, F>(f: F) -> Result<T, SnapshotError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, SnapshotError> + Send + 'static,
{
    tokio::task::spawn_blocking(f)
        .await
        .map_err(|e| SnapshotError::GcTask(e.to_string()))?
}

/// Does `lake.<table>` exist? (information_schema over the attached
/// catalog — works on a `READ_ONLY` attach.) `table` is only ever a
/// compile-time constant here; both values bind as parameters anyway.
fn lake_table_exists(conn: &Connection, table: &str) -> Result<bool, duckdb::Error> {
    let n: i64 = conn.query_row(
        "SELECT count(*) FROM information_schema.tables \
         WHERE table_catalog = ? AND table_name = ?",
        params![LAKE_ALIAS, table],
        |r| r.get(0),
    )?;
    Ok(n > 0)
}

/// Newest snapshot id in the attached lake.
fn lake_latest_snapshot(conn: &Connection) -> Result<i64, duckdb::Error> {
    conn.query_row(
        &format!("SELECT max(snapshot_id) FROM ducklake_snapshots('{LAKE_ALIAS}')"),
        [],
        |r| r.get(0),
    )
}

/// Cheap change poll: newest published lake snapshot id, `Ok(None)` when
/// the lake exists but was never published (no `escurel_manifest` yet).
///
/// Opens a throwaway in-memory scout connection, attaches `READ_ONLY`,
/// reads `max(snapshot_id) FROM ducklake_snapshots('lake')`, and drops
/// the connection (the implicit detach). Spike-measured at ≈0.2 s per
/// poll against a real Cloud SQL catalog — a 30 s cadence is ~0.7 % of
/// a core. A lake whose catalog does not exist yet (the writer has
/// never attached) surfaces as an `Err` — callers treat poll errors as
/// retryable, not fatal.
pub async fn latest_lake_snapshot_id(cfg: &LakeConfig) -> Result<Option<i64>, SnapshotError> {
    let conn = Connection::open_in_memory_with_flags(Migrator::connection_config()?).map_err(
        |source| SnapshotError::DuckdbOpen {
            path: ":memory: (lake poll)".to_owned(),
            source,
        },
    )?;
    attach_lake(&conn, cfg, true)?;
    if !lake_table_exists(&conn, "escurel_manifest")? {
        return Ok(None);
    }
    Ok(Some(lake_latest_snapshot(&conn)?))
}

/// A lake with fewer pages than this is exempt from the partial-publish refusal.
const PARTIAL_PUBLISH_FLOOR: i64 = 10;

/// What [`lake_upgrade`] did (or, for a dry run, would do).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LakeUpgradeAction {
    /// The lake was never published: nothing to upgrade.
    NoLake,
    /// The manifest already names this build's schema version.
    AlreadyCurrent,
    /// Dry run: the manifest would be re-pinned.
    WouldUpgrade,
    /// The manifest was re-pinned.
    Upgraded,
    /// Dry run: the manifest would be walked back to a declared-compatible older version.
    WouldDowngrade,
    /// The manifest was walked back to a declared-compatible older version
    /// (the reverse of a failed cutover, see [`lake_downgrade`]).
    Downgraded,
}

/// Outcome of [`lake_upgrade`].
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct LakeUpgradeReport {
    pub action: LakeUpgradeAction,
    /// The manifest's schema version before (0 when there is no lake).
    pub from: i64,
    /// This build's [`Migrator::SCHEMA_VERSION`].
    pub to: i64,
}

/// Fail-closed manifest compatibility gate (loader-transfer precedent —
/// see `escurel-loader::transfer`): the lake's pinned `schema_version`
/// and embedding space (`model_id` + `dim`) must equal this reader's,
/// or the adopt refuses before loading a single row.
fn check_manifest_compat(conn: &Connection, embedder: &dyn Embedder) -> Result<(), SnapshotError> {
    let (schema_version, model_id, dim): (i64, String, i64) = conn.query_row(
        &format!("SELECT schema_version, model_id, dim FROM {LAKE_ALIAS}.escurel_manifest"),
        [],
        |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
    )?;
    let adoptable_older = u32::try_from(schema_version)
        .map(|v| Migrator::LAKE_ADOPTS_FROM.contains(&v))
        .unwrap_or(false);
    if schema_version != i64::from(Migrator::SCHEMA_VERSION) && !adoptable_older {
        return Err(SnapshotError::LakeIncompatible(format!(
            "lake schema_version {schema_version} != reader schema_version {} \
             (run `escurel-server lake-upgrade` if the lake is one declared-compatible version behind)",
            Migrator::SCHEMA_VERSION
        )));
    }
    if model_id != embedder.model_id() {
        return Err(SnapshotError::LakeIncompatible(format!(
            "lake embedding model_id `{model_id}` != reader model_id `{}`",
            embedder.model_id()
        )));
    }
    if dim != BLOCKS_DENSE_VEC_DIM as i64 {
        return Err(SnapshotError::LakeIncompatible(format!(
            "lake embedding dim {dim} != reader dim {BLOCKS_DENSE_VEC_DIM}"
        )));
    }
    Ok(())
}

/// Adopt the newest lake snapshot into a FRESH in-memory indexer — the
/// reader half of the DuckLake snapshot cycle. `Ok(None)` when the
/// newest snapshot id equals `current` (already being served) or the
/// lake was never published.
///
/// The sequence (spike-verified, docs/notes/discovered/2026-07-17-*):
/// 1. `Connection::open_in_memory()` — MANDATORY: a file-backed DB
///    refuses `CREATE INDEX … USING HNSW` without the experimental
///    persistence flag, which readers must not rely on. `SET
///    temp_directory` points spill at a per-tenant tmp dir.
/// 2. Attach the lake `READ_ONLY` (no `DATA_INLINING_ROW_LIMIT` —
///    that's writer-side; readers must also read inlined rows).
/// 3. No-op gate (`current` == newest snapshot id), then the
///    fail-closed manifest gate ([`check_manifest_compat`]; data tables
///    without a manifest are refused too).
/// 4. Local schema: `Migrator::up` + the every-boot `ensure_*` set the
///    single-file boot runs (the DB is always fresh here, so `up`
///    always applies).
/// 5. [`Indexer::load_from_lake`]: bulk `INSERT … BY NAME` carrying
///    vectors verbatim with the `dense_vec::FLOAT[768]` cast-back,
///    HNSW built after the load, one FTS refresh; returns the snapshot
///    id read inside the SAME transaction as the copy.
/// 6. `DETACH` the lake — the adopted indexer keeps no catalog
///    connection open while serving.
///
/// The `store`/`embedder` are what [`Indexer::new`] needs at query time
/// (query embedding, blob reads); the embedder MUST be the same model
/// the writer publishes with — that is exactly what the manifest gate
/// enforces.
pub async fn adopt_lake(
    cfg: &LakeConfig,
    store: Arc<dyn LaneStore>,
    embedder: Arc<dyn Embedder>,
    tenant: &str,
    current: Option<i64>,
) -> Result<Option<AdoptedIndex>, SnapshotError> {
    let conn = Connection::open_in_memory_with_flags(Migrator::connection_config()?).map_err(
        |source| SnapshotError::DuckdbOpen {
            path: ":memory: (lake adopt)".to_owned(),
            source,
        },
    )?;
    set_spill_directory(&conn, tenant)?;
    // vss/fts before any DDL; the attach brings ducklake (+httpfs/postgres).
    Migrator::load_extensions(&conn)?;
    attach_lake(&conn, cfg, true)?;

    // Never-published lake: nothing to adopt — unless data tables exist
    // without a manifest, which is not "empty" but "unlabelled" → refuse.
    if !lake_table_exists(&conn, "escurel_manifest")? {
        if lake_table_exists(&conn, "pages")? {
            return Err(SnapshotError::LakeIncompatible(
                "lake has data tables but no escurel_manifest".to_owned(),
            ));
        }
        return Ok(None);
    }
    // No-op gate before the (heavier) local schema work.
    let latest = lake_latest_snapshot(&conn)?;
    if current == Some(latest) {
        return Ok(None);
    }
    check_manifest_compat(&conn, embedder.as_ref())?;

    // Local schema — mirror the single-file boot's every-boot set. The
    // DB is always fresh here so `up` always runs; NO
    // `enable_hnsw_persistence` beyond the one `up` itself sets
    // (harmless no-op in-memory), the reader never persists HNSW.
    Migrator::up(&conn)?;
    Migrator::ensure_reopen_tables(&conn)?;

    // `contextualize` is not mirrored: it is an INGEST-side knob and the
    // adopted indexer never ingests; the default mode is correct here.
    let indexer = Indexer::new(store, embedder, conn, tenant)?;
    let snapshot_id = indexer.load_from_lake(LAKE_ALIAS).await?;
    {
        let conn = indexer.conn.lock().await;
        conn.execute_batch(&format!("DETACH {LAKE_ALIAS};"))?;
    }
    Ok(Some(AdoptedIndex {
        indexer: Arc::new(indexer),
        snapshot_id,
    }))
}

/// #563: load an already-published lake's corpus into an ALREADY-BOOTED,
/// ALREADY-ATTACHED writer [`Indexer`] — the writer-boot counterpart to
/// [`adopt_lake`] (readers).
///
/// Unlike [`adopt_lake`], this does not build a fresh in-memory
/// connection or run migrations: the caller's `SingleFileStore::open`
/// already did both, and the lake is already attached on the indexer's
/// own connection (the writer's idempotent `ATTACH`,
/// [`Indexer::attach_lake`]). Must run before the writer starts serving
/// and before a periodic publish's first tick can fire — otherwise that
/// tick's `CREATE OR REPLACE TABLE lake.X AS SELECT * FROM X` treats
/// this pod's fresh, near-empty local corpus as the whole truth and
/// destroys everything only the lake remembers (#563's finding).
///
/// Returns `Ok(None)` when the lake has never been published — a
/// legitimate state on a brand-new cluster's very first writer boot,
/// not an error. Returns `Ok(Some(snapshot_id))` after a successful
/// load. Fails closed (`Err`) on anything else — incompatible schema or
/// embedding model, data tables with no manifest, or a hard lake error
/// — the same posture [`adopt_lake`] already takes for readers: a
/// writer that cannot verify what is already durable must not start
/// serving, or it repeats #563 rather than fixing it.
pub async fn adopt_lake_for_writer(
    indexer: &Indexer,
    embedder: &dyn Embedder,
) -> Result<Option<i64>, SnapshotError> {
    {
        let conn = indexer.conn.lock().await;
        if !lake_table_exists(&conn, "escurel_manifest")? {
            if lake_table_exists(&conn, "pages")? {
                return Err(SnapshotError::LakeIncompatible(
                    "lake has data tables but no escurel_manifest".to_owned(),
                ));
            }
            return Ok(None);
        }
        check_manifest_compat(&conn, embedder)?;
    }
    let snapshot_id = indexer.load_from_lake(LAKE_ALIAS).await?;
    // Reconstruct the SQL views (`vw_<skill>__<id>`) from their overlays'
    // `backend_ref.source`. Views are NOT durable — they exist only in this
    // process's local DuckDB, which is a fresh (often /tmp) database on every
    // writer boot — and `load_from_lake` restores only the corpus tables, not the
    // view objects. Without this a `sql_view` instance's overlay page survives a
    // restart while `SELECT … FROM vw_…` throws `Catalog Error: … does not exist`
    // until someone runs an admin Rebuild. This makes the writer-boot path
    // symmetric with the SingleFileStore fresh-boot path, whose `rebuild()` tail
    // already calls `rebuild_sql_views()`. Verified live 2026-09-11: a dz-escurel
    // restart lost `vw_supplier_deliveries__all`, breaking the `supplier_reliability`
    // query page (and every workflow step that reads it) until reconstruction.
    indexer.rebuild_sql_views().await?;
    Ok(Some(snapshot_id))
}

/// `SET temp_directory` so the in-memory reader can spill large
/// intermediates to disk instead of OOMing (nothing else in the
/// codebase sets one — file-backed DBs default to `<db>.tmp`, but an
/// in-memory DB has no default spill location). Per-tenant path under
/// the OS temp dir; fail-closed on a splice-unsafe path like every
/// other spliced literal in this module.
fn set_spill_directory(conn: &Connection, tenant: &str) -> Result<(), SnapshotError> {
    let dir = std::env::temp_dir().join(format!("escurel-adopt-{tenant}"));
    std::fs::create_dir_all(&dir).map_err(|source| SnapshotError::DataDir {
        path: dir.display().to_string(),
        source,
    })?;
    let dir = dir.display().to_string();
    if !is_safe_sql_fragment(&dir) {
        return Err(SnapshotError::InvalidLakeConfig(
            "temp_directory path contains a splice-unsafe character".to_owned(),
        ));
    }
    conn.execute_batch(&format!("SET temp_directory = '{dir}';"))?;
    Ok(())
}

/// Re-pin the lake's manifest to this build's [`Migrator::SCHEMA_VERSION`], WITHOUT loading or
/// publishing a single corpus row: the supported replacement for a hand-run
/// `UPDATE lake.escurel_manifest SET schema_version = ..`.
///
/// Accepts only what [`check_manifest_compat`] would also adopt as-is: the manifest already at
/// this version (a no-op, so it is idempotent), or at a version listed in
/// [`Migrator::LAKE_ADOPTS_FROM`]. Anything else (an unknown older version, which needs a real
/// migration, or a NEWER lake, which this build must not touch) is refused with
/// [`SnapshotError::LakeIncompatible`] and nothing is written. The embedding space is checked
/// by the adopt, not here: this changes the version pin and nothing else.
///
/// Stopped-writer semantics: a live writer republishes the manifest wholesale on its next
/// publish, so run this while no writer is up (the `escurel-server lake-upgrade` subcommand
/// takes the single-writer lease on a Postgres catalog to enforce that). `dry_run` attaches
/// read-only and reports what it would do.
pub async fn lake_upgrade(
    cfg: &LakeConfig,
    dry_run: bool,
) -> Result<LakeUpgradeReport, SnapshotError> {
    let to = i64::from(Migrator::SCHEMA_VERSION);
    let conn = Connection::open_in_memory_with_flags(Migrator::connection_config()?).map_err(
        |source| SnapshotError::DuckdbOpen {
            path: ":memory: (lake upgrade)".to_owned(),
            source,
        },
    )?;
    attach_lake(&conn, cfg, dry_run)?;
    if !lake_table_exists(&conn, "escurel_manifest")? {
        if lake_table_exists(&conn, "pages")? {
            return Err(SnapshotError::LakeIncompatible(
                "lake has data tables but no escurel_manifest".to_owned(),
            ));
        }
        return Ok(LakeUpgradeReport {
            action: LakeUpgradeAction::NoLake,
            from: 0,
            to,
        });
    }
    let from: i64 = conn.query_row(
        &format!("SELECT schema_version FROM {LAKE_ALIAS}.escurel_manifest"),
        [],
        |r| r.get(0),
    )?;
    if from == to {
        return Ok(LakeUpgradeReport {
            action: LakeUpgradeAction::AlreadyCurrent,
            from,
            to,
        });
    }
    let adoptable = u32::try_from(from)
        .map(|v| Migrator::LAKE_ADOPTS_FROM.contains(&v))
        .unwrap_or(false);
    if !adoptable {
        let why = if from > to {
            "the lake is NEWER than this build (never downgrade a lake)"
        } else {
            "no declared compatible path from that version (it needs a real migration)"
        };
        return Err(SnapshotError::LakeIncompatible(format!(
            "lake schema_version {from} cannot be upgraded to {to}: {why}"
        )));
    }
    if dry_run {
        return Ok(LakeUpgradeReport {
            action: LakeUpgradeAction::WouldUpgrade,
            from,
            to,
        });
    }
    conn.execute(
        &format!("UPDATE {LAKE_ALIAS}.escurel_manifest SET schema_version = ?"),
        params![to],
    )?;
    conn.execute_batch(&scrub_column_stats_sql(LAKE_ALIAS))?;
    Ok(LakeUpgradeReport {
        action: LakeUpgradeAction::Upgraded,
        from,
        to,
    })
}

/// The REVERSE of [`lake_upgrade`], for a compatible bump only: walk the manifest back from this build's
/// [`Migrator::SCHEMA_VERSION`] to `to`, which must be listed in [`Migrator::LAKE_ADOPTS_FROM`].
///
/// Why it exists: a publish (the migration's own, or any later one) re-pins the manifest to this build's
/// version, and the PREVIOUS release refuses a lake pinned at a version it does not know
/// (`lake schema_version 10 != reader schema_version 9`). A cutover that fails after that point would strand the
/// rolled-back release; this restores the pin so it boots again. It changes the version pin and nothing else:
/// it is only sound because every table the lake carries is still readable by the older build (the
/// [`Migrator::LAKE_ADOPTS_FROM`] contract). It cannot undo a migration of the CONTENT (`type:` -> `kind:`):
/// that is restored from the backup.
///
/// Idempotent (the manifest already at `to` is a no-op) and strict: a manifest that is neither this build's
/// version nor `to` (an unknown or newer lake) is refused, and nothing is written. Same stopped-writer semantics
/// as [`lake_upgrade`].
pub async fn lake_downgrade(
    cfg: &LakeConfig,
    to: u32,
    dry_run: bool,
) -> Result<LakeUpgradeReport, SnapshotError> {
    let target = i64::from(to);
    if !Migrator::LAKE_ADOPTS_FROM.contains(&to) {
        return Err(SnapshotError::LakeIncompatible(format!(
            "lake schema_version cannot be set to {to}: not a version this build declares compatible \
             (compatible older versions: {:?})",
            Migrator::LAKE_ADOPTS_FROM
        )));
    }
    let build = i64::from(Migrator::SCHEMA_VERSION);
    let conn = Connection::open_in_memory_with_flags(Migrator::connection_config()?).map_err(
        |source| SnapshotError::DuckdbOpen {
            path: ":memory: (lake downgrade)".to_owned(),
            source,
        },
    )?;
    attach_lake(&conn, cfg, dry_run)?;
    if !lake_table_exists(&conn, "escurel_manifest")? {
        return Ok(LakeUpgradeReport {
            action: LakeUpgradeAction::NoLake,
            from: 0,
            to: target,
        });
    }
    let from: i64 = conn.query_row(
        &format!("SELECT schema_version FROM {LAKE_ALIAS}.escurel_manifest"),
        [],
        |r| r.get(0),
    )?;
    if from == target {
        return Ok(LakeUpgradeReport {
            action: LakeUpgradeAction::AlreadyCurrent,
            from,
            to: target,
        });
    }
    if from != build {
        return Err(SnapshotError::LakeIncompatible(format!(
            "lake schema_version {from} is neither this build's {build} nor the target {target}: \
             refusing to rewrite the pin"
        )));
    }
    if dry_run {
        return Ok(LakeUpgradeReport {
            action: LakeUpgradeAction::WouldDowngrade,
            from,
            to: target,
        });
    }
    conn.execute(
        &format!("UPDATE {LAKE_ALIAS}.escurel_manifest SET schema_version = ?"),
        params![target],
    )?;
    conn.execute_batch(&scrub_column_stats_sql(LAKE_ALIAS))?;
    Ok(LakeUpgradeReport {
        action: LakeUpgradeAction::Downgraded,
        from,
        to: target,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local_cfg(dir: &std::path::Path) -> LakeConfig {
        LakeConfig {
            catalog_dsn: "/tmp/cat.ducklake".to_owned(),
            data_path: dir.to_str().unwrap().to_owned(),
            object_store: ObjectStoreSecret::None,
        }
    }

    fn pg_s3_cfg() -> LakeConfig {
        LakeConfig {
            catalog_dsn: "host=127.0.0.1 port=5432 user=u password=p dbname=d".to_owned(),
            data_path: "s3://lake/data/".to_owned(),
            object_store: ObjectStoreSecret::S3 {
                endpoint: "127.0.0.1:9000".to_owned(),
                access_key_id: "minioadmin".to_owned(),
                secret_access_key: "minioadmin".to_owned(),
                region: "us-east-1".to_owned(),
                use_ssl: false,
            },
        }
    }

    fn pg_gdrive_cfg() -> LakeConfig {
        LakeConfig {
            catalog_dsn: "host=127.0.0.1 port=5432 user=u password=p dbname=d".to_owned(),
            data_path: "gdrive://escurel/lake".to_owned(),
            object_store: ObjectStoreSecret::Gdrive {
                drive_id: "0AA5vtjzlyjnoUk9PVA".to_owned(),
                scope: "https://www.googleapis.com/auth/drive".to_owned(),
                extension_path: Some("/opt/gdrive.duckdb_extension".to_owned()),
                permanent_delete: false,
            },
        }
    }

    /// A DuckLake never rewrites a data file in place, so a gdrive lake declares its DATA_PATH immutable and the
    /// extension skips its ~270 ms per-open `files.get` revalidation. The declaration is scoped to the lake's own
    /// prefix: the lane store (rewritten in place) is another DuckDB instance and never sees it.
    #[test]
    fn a_gdrive_lake_declares_its_data_path_immutable() {
        let sql = install_load_sql(&pg_gdrive_cfg());
        assert!(
            sql.contains("SET GLOBAL gdrive_immutable_prefixes = 'gdrive://escurel/lake';"),
            "{sql}"
        );
        let after_load = sql.find("gdrive.duckdb_extension").unwrap();
        assert!(
            sql.find("gdrive_immutable_prefixes").unwrap() > after_load,
            "the option exists only once the extension is loaded: {sql}"
        );
    }

    #[test]
    fn a_quote_in_the_data_path_cannot_end_the_immutable_prefix_literal() {
        let mut cfg = pg_gdrive_cfg();
        cfg.data_path = "gdrive://es'; DROP TABLE x; --/lake".to_owned();
        let sql = install_load_sql(&cfg);
        assert!(
            sql.contains("'gdrive://es''; DROP TABLE x; --/lake'"),
            "the quote is doubled: {sql}"
        );
    }

    #[test]
    fn gdrive_permanent_delete_is_opt_in() {
        assert!(
            !install_load_sql(&pg_gdrive_cfg()).contains("gdrive_permanent_delete"),
            "the Drive trash (recoverable) stays the default"
        );
        let mut cfg = pg_gdrive_cfg();
        if let ObjectStoreSecret::Gdrive {
            permanent_delete, ..
        } = &mut cfg.object_store
        {
            *permanent_delete = true;
        }
        assert!(
            install_load_sql(&cfg).contains("SET GLOBAL gdrive_permanent_delete = true;"),
            "{}",
            install_load_sql(&cfg)
        );
    }

    #[test]
    fn a_lake_that_is_not_on_drive_sets_no_gdrive_option() {
        let sql = install_load_sql(&pg_s3_cfg());
        assert!(!sql.contains("gdrive"), "{sql}");
    }

    #[test]
    fn gdrive_data_path_loads_gdrive_and_not_httpfs() {
        let sql = install_load_sql(&pg_gdrive_cfg());
        assert!(sql.contains("INSTALL ducklake; LOAD ducklake;"), "{sql}");
        assert!(sql.contains("INSTALL postgres; LOAD postgres;"), "{sql}");
        // gdrive:// is remote but is NOT served by httpfs; loading httpfs
        // for it would be pure overhead, and the real requirement is that
        // the gdrive extension be loaded or the path cannot resolve at all.
        assert!(!sql.contains("httpfs"), "{sql}");
        assert!(
            sql.contains("LOAD '/opt/gdrive.duckdb_extension';"),
            "{sql}"
        );
    }

    #[test]
    fn gdrive_without_an_extension_path_installs_by_name() {
        // The shape this becomes once the extension is in the community
        // repository and no longer needs loading from a local build.
        let mut cfg = pg_gdrive_cfg();
        cfg.object_store = ObjectStoreSecret::Gdrive {
            drive_id: "0AA5vtjzlyjnoUk9PVA".to_owned(),
            scope: "https://www.googleapis.com/auth/drive".to_owned(),
            extension_path: None,
            permanent_delete: false,
        };
        assert!(install_load_sql(&cfg).contains("INSTALL gdrive; LOAD gdrive;"));
    }

    #[test]
    fn gdrive_secret_uses_drive_id_and_drive_scope() {
        let sql = secret_sql(&pg_gdrive_cfg()).unwrap().unwrap();
        assert!(sql.contains("TYPE gdrive"), "{sql}");
        assert!(sql.contains("PROVIDER credential_chain"), "{sql}");
        // Both of these are silent-failure traps if got wrong:
        // ROOT_FOLDER_ID would not set the shared-drive listing scope, and
        // a bare SCOPE clause is DuckDB's own path-scoping keyword, which
        // makes the secret match nothing.
        assert!(sql.contains("DRIVE_ID '0AA5vtjzlyjnoUk9PVA'"), "{sql}");
        assert!(!sql.contains("ROOT_FOLDER_ID"), "{sql}");
        assert!(
            sql.contains("DRIVE_SCOPE 'https://www.googleapis.com/auth/drive'"),
            "{sql}"
        );
        assert!(!sql.contains(", SCOPE '"), "{sql}");
    }

    #[test]
    fn gdrive_secret_requires_a_gdrive_data_path() {
        let mut cfg = pg_gdrive_cfg();
        cfg.data_path = "s3://lake/data/".to_owned();
        assert!(
            secret_sql(&cfg).is_err(),
            "secret/scheme mismatch must fail closed"
        );
    }

    #[test]
    fn gdrive_data_path_without_a_secret_is_rejected() {
        // Without this branch a gdrive:// path with no secret would fall
        // through to the local-directory arm and be rejected for the wrong
        // reason ("not an existing directory"), which is a confusing error.
        let mut cfg = pg_gdrive_cfg();
        cfg.object_store = ObjectStoreSecret::None;
        assert!(secret_sql(&cfg).is_err());
    }

    #[test]
    fn gdrive_splice_unsafe_values_are_rejected() {
        let mut cfg = pg_gdrive_cfg();
        cfg.object_store = ObjectStoreSecret::Gdrive {
            drive_id: "0AA5'; DROP TABLE x; --".to_owned(),
            scope: "https://www.googleapis.com/auth/drive".to_owned(),
            extension_path: None,
            permanent_delete: false,
        };
        assert!(secret_sql(&cfg).is_err());

        // The extension path is spliced into a LOAD, so it needs the same
        // guard as the credential literals.
        let mut cfg = pg_gdrive_cfg();
        cfg.object_store = ObjectStoreSecret::Gdrive {
            drive_id: "0AA5vtjzlyjnoUk9PVA".to_owned(),
            scope: "https://www.googleapis.com/auth/drive".to_owned(),
            extension_path: Some("/opt/x'; ATTACH 'evil".to_owned()),
            permanent_delete: false,
        };
        assert!(secret_sql(&cfg).is_err());
    }

    #[test]
    fn install_load_covers_every_branch() {
        let tmp = tempfile::tempdir().unwrap();
        // Local file catalog + local dir: ducklake only.
        let sql = install_load_sql(&local_cfg(tmp.path()));
        assert!(sql.contains("INSTALL ducklake; LOAD ducklake;"));
        assert!(!sql.contains("postgres"));
        assert!(!sql.contains("httpfs"));
        // PG catalog + s3 data: all three.
        let sql = install_load_sql(&pg_s3_cfg());
        assert!(sql.contains("INSTALL postgres; LOAD postgres;"));
        assert!(sql.contains("INSTALL httpfs; LOAD httpfs;"));
        // gs:// data path: httpfs, and gcs secret shape below.
        let gcs = LakeConfig {
            catalog_dsn: "host=h user=u".to_owned(),
            data_path: "gs://bucket/prefix/".to_owned(),
            object_store: ObjectStoreSecret::Gcs {
                key_id: "K".to_owned(),
                secret: "S".to_owned(),
            },
        };
        assert!(install_load_sql(&gcs).contains("httpfs"));
    }

    #[test]
    fn attach_sql_pg_vs_file_catalog_and_read_only() {
        let tmp = tempfile::tempdir().unwrap();
        let local = attach_sql(&local_cfg(tmp.path()), false).unwrap();
        assert!(
            local.starts_with("ATTACH IF NOT EXISTS 'ducklake:/tmp/cat.ducklake' AS lake"),
            "{local}"
        );
        assert!(!local.contains("READ_ONLY"));
        // Writers disable data inlining so Parquet always reaches the
        // DATA_PATH; readers must NOT carry the (write-side) option.
        assert!(local.contains("DATA_INLINING_ROW_LIMIT 0"), "{local}");

        let pg = attach_sql(&pg_s3_cfg(), true).unwrap();
        assert!(
            pg.contains("'ducklake:postgres:host=127.0.0.1 port=5432"),
            "{pg}"
        );
        assert!(
            pg.contains("DATA_PATH 's3://lake/data/', READ_ONLY"),
            "{pg}"
        );
    }

    #[test]
    fn secret_sql_per_scheme() {
        let tmp = tempfile::tempdir().unwrap();
        assert_eq!(secret_sql(&local_cfg(tmp.path())).unwrap(), None);

        let s3 = secret_sql(&pg_s3_cfg()).unwrap().unwrap();
        assert!(s3.contains("TYPE s3"), "{s3}");
        assert!(s3.contains("ENDPOINT '127.0.0.1:9000'"), "{s3}");
        assert!(s3.contains("URL_STYLE 'path'"), "{s3}");
        assert!(s3.contains("USE_SSL false"), "{s3}");
        assert!(s3.contains("REGION 'us-east-1'"), "{s3}");

        let gcs = LakeConfig {
            catalog_dsn: "host=h user=u".to_owned(),
            data_path: "gs://b/p/".to_owned(),
            object_store: ObjectStoreSecret::Gcs {
                key_id: "K".to_owned(),
                secret: "S".to_owned(),
            },
        };
        let sql = secret_sql(&gcs).unwrap().unwrap();
        assert!(sql.contains("TYPE gcs, KEY_ID 'K', SECRET 'S'"), "{sql}");
    }

    #[test]
    fn rejects_unsafe_and_inconsistent_configs() {
        let tmp = tempfile::tempdir().unwrap();
        let assert_rejected = |cfg: &LakeConfig, why: &str| {
            assert!(
                matches!(
                    attach_sql(cfg, false),
                    Err(SnapshotError::InvalidLakeConfig(_))
                ),
                "must reject: {why}"
            );
        };

        let mut cfg = local_cfg(tmp.path());
        cfg.catalog_dsn = String::new();
        assert_rejected(&cfg, "empty catalog_dsn");

        let mut cfg = local_cfg(tmp.path());
        cfg.catalog_dsn = "x'; DROP TABLE pages; --".to_owned();
        assert_rejected(&cfg, "splice-unsafe catalog_dsn");

        let mut cfg = local_cfg(tmp.path());
        cfg.data_path = String::new();
        assert_rejected(&cfg, "empty data_path");

        let mut cfg = local_cfg(tmp.path());
        cfg.data_path = "/x'; DROP TABLE pages; --".to_owned();
        assert_rejected(&cfg, "splice-unsafe data_path");

        let mut cfg = local_cfg(tmp.path());
        cfg.data_path = tmp.path().join("no-such-dir").to_str().unwrap().to_owned();
        assert_rejected(&cfg, "local data_path that is not a directory");

        let mut cfg = local_cfg(tmp.path());
        cfg.data_path = "s3://bucket/x/".to_owned();
        assert_rejected(&cfg, "remote data_path without a secret");

        let mut cfg = pg_s3_cfg();
        cfg.data_path = tmp.path().to_str().unwrap().to_owned();
        assert_rejected(&cfg, "S3 secret with a local data_path");

        let mut cfg = pg_s3_cfg();
        cfg.object_store = ObjectStoreSecret::Gcs {
            key_id: "K".to_owned(),
            secret: "S".to_owned(),
        };
        assert_rejected(&cfg, "Gcs secret with an s3:// data_path");

        let mut cfg = pg_s3_cfg();
        if let ObjectStoreSecret::S3 {
            secret_access_key, ..
        } = &mut cfg.object_store
        {
            *secret_access_key = "p'; DROP SECRET x; --".to_owned();
        }
        assert!(
            matches!(secret_sql(&cfg), Err(SnapshotError::InvalidLakeConfig(_))),
            "must reject a splice-unsafe s3 secret"
        );

        let gcs_empty = LakeConfig {
            catalog_dsn: "host=h".to_owned(),
            data_path: "gs://b/".to_owned(),
            object_store: ObjectStoreSecret::Gcs {
                key_id: String::new(),
                secret: "S".to_owned(),
            },
        };
        assert!(
            matches!(
                secret_sql(&gcs_empty),
                Err(SnapshotError::InvalidLakeConfig(_))
            ),
            "must reject an empty gcs key_id"
        );
    }

    #[test]
    fn publish_never_names_external_credentials() {
        // Belt-and-braces: the copy list must never grow the credential
        // registry (secrets never leave the writer).
        assert!(!PUBLISH_TABLES.contains(&"external_credentials"));
    }

    #[tokio::test]
    async fn adopt_creates_embedding_space_table() {
        let store_dir = tempfile::TempDir::new().unwrap();
        let db_dir = tempfile::TempDir::new().unwrap();
        let lake_dir = tempfile::TempDir::new().unwrap();
        std::fs::create_dir_all(lake_dir.path().join("data")).unwrap();

        let store: Arc<dyn LaneStore> = Arc::new(escurel_storage::FsStore::new(
            store_dir.path().to_path_buf(),
        ));
        let embedder: Arc<dyn Embedder> = Arc::new(escurel_embed::HashEmbedder::default());
        let conn = Connection::open(db_dir.path().join("escurel.duckdb")).unwrap();
        Migrator::up(&conn).unwrap();
        let writer = Arc::new(Indexer::new(Arc::clone(&store), embedder, conn, "acme").unwrap());
        writer
            .update_page(
                "markdown/skills/note.md",
                "---\nkind: skill\nid: note\ndescription: Note.\n---\n# note\n",
            )
            .await
            .unwrap();

        let cfg = LakeConfig {
            catalog_dsn: lake_dir
                .path()
                .join("catalog.ducklake")
                .to_str()
                .unwrap()
                .to_owned(),
            data_path: lake_dir.path().join("data").to_str().unwrap().to_owned(),
            object_store: ObjectStoreSecret::None,
        };
        publish_lake(&writer, &cfg, None).await.unwrap();

        let reader_embedder: Arc<dyn Embedder> = Arc::new(escurel_embed::HashEmbedder::default());
        let adopted = adopt_lake(&cfg, store, reader_embedder, "acme", None)
            .await
            .unwrap()
            .expect("adopted");

        let conn = adopted.indexer.conn.lock().await;
        let count: i64 = conn
            .query_row(
                "SELECT count(*) FROM information_schema.tables WHERE table_name = 'embedding_space'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert_eq!(
            count, 1,
            "adopt_lake must ensure embedding_space table exists"
        );
    }
}
