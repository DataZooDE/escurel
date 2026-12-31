//! Read-only SQL-view backend (REQ-SQL-*).
//!
//! Creating a `sql_view` instance **materialises a read-only DuckDB VIEW**
//! over an external source — postgres/mysql/sqlite/erpl scanners, or a
//! directory of JSON/Parquet files — and writes a markdown **overlay page**
//! carrying a `backend_ref` block that binds the instance to the view
//! (HLD §5, D2/D3). Reading the instance reads the view (PR-2c).
//!
//! ## Invariants encoded here
//!
//! - **Read-only (N1, REQ-SQL-04).** Database connectors `ATTACH … (TYPE …,
//!   READ_ONLY)`, which makes writes engine-rejected; directory connectors
//!   use the `read_json_auto` / `read_parquet` table functions, which are
//!   inherently read-only. No DDL/DML is ever issued against the external
//!   system.
//! - **Secrets never in markdown (REQ-SQL-05).** A DB connector dereferences
//!   its DSN from the admin credential registry ([`Indexer::lookup_credential`])
//!   by the skill's `source.attach` name; the overlay page records only the
//!   view name + hashes, never the secret.
//! - **Built over the existing attach plumbing (REQ-SQL-03).** The READ_ONLY
//!   `ATTACH` is the same native mechanism `attach_external` uses; this is
//!   the first-class promotion of the origin axis, not a parallel one.
//!
//! Live postgres/mysql/sqlite/ERPL connectivity needs an external system (or
//! the scanner extension installed) and is the documented residual; the
//! offline tests cover the directory connectors, the fail-closed
//! missing-credential path, and the read-only `ATTACH` builder.

use std::sync::Arc;

use sha2::{Digest, Sha256};

use super::binding::{SqlConnector, SqlViewBinding};
use crate::Indexer;

/// The result of materialising a SQL-view instance.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Materialized {
    /// The overlay page id (the canonical markdown key).
    pub page_id: String,
    /// The deterministic DuckDB view name.
    pub view: String,
    /// Hash of the binding (connector/relation/filter/project/search_text).
    pub binding_hash: String,
    /// Hash of the view's result schema, captured at create time
    /// (REQ-NF-06 schema-drift detection compares against this).
    pub source_schema_fingerprint: String,
}

/// Failure modes of SQL-view materialisation. Each maps to a typed `Issue`
/// at the dispatcher boundary (PR-2c).
#[derive(Debug, thiserror::Error)]
pub enum SqlViewError {
    #[error("backend_unavailable: credential `{0}` is not registered")]
    CredentialNotFound(String),
    #[error("backend_unavailable: connector `{0}` requires a `source.attach` credential")]
    MissingAttach(&'static str),
    #[error(
        "backend_unavailable: the `erpl` connector is unsigned; the tenant connection must be \
         opened with allow_unsigned_extensions (admin opt-in)"
    )]
    UnsignedExtensionNotAllowed,
    #[error("invalid sql-view binding: {0}")]
    InvalidBinding(String),
    #[error("duckdb error: {0}")]
    Duckdb(#[from] duckdb::Error),
    #[error(transparent)]
    Indexer(#[from] crate::IndexerError),
}

/// Read-only SQL-view backend. Wraps the shared [`Indexer`] (its DuckDB
/// connection hosts the views + the credential registry).
pub struct SqlViewBackend {
    indexer: Arc<Indexer>,
    /// Admin opt-in to load the unsigned ERPL/SAP community extension
    /// (widened trust boundary; spike S1). Off by default.
    allow_unsigned_extensions: bool,
}

impl SqlViewBackend {
    #[must_use]
    pub fn new(indexer: Arc<Indexer>) -> Self {
        Self {
            indexer,
            allow_unsigned_extensions: false,
        }
    }

    /// Enable loading the unsigned ERPL community extension (SAP). Gate this
    /// behind an explicit admin opt-in — it widens the connection's trust
    /// boundary (spike S1).
    #[must_use]
    pub fn with_unsigned_extensions(mut self, allow: bool) -> Self {
        self.allow_unsigned_extensions = allow;
        self
    }

    /// Materialise a read-only view for one instance and write its overlay
    /// page. Runs the view DDL on the indexer connection, captures the
    /// schema fingerprint, then writes the overlay via the normal
    /// `update_page` path (which takes the per-tenant write lock).
    pub async fn create_instance(
        &self,
        skill: &str,
        binding: &SqlViewBinding,
        instance_id: &str,
        overlay_body: &str,
    ) -> Result<Materialized, SqlViewError> {
        let view = view_name(skill, instance_id);
        let page_id = crate::backend::rows::instance_page_id(skill, instance_id);
        if self
            .indexer
            .view_collides_with_rows_or_other_page(&page_id, &view)
            .await?
        {
            return Err(SqlViewError::InvalidBinding(format!(
                "view identifier `{view}` collides with a rows view or another instance"
            )));
        }
        let fingerprint = self.materialise_view(&view, binding).await?;
        let binding_hash = hash_binding(binding);
        let content = overlay_markdown(
            skill,
            instance_id,
            &view,
            binding,
            &binding_hash,
            &fingerprint,
            overlay_body,
        );
        self.indexer.update_page(&page_id, &content).await?;
        // Capture the search projection now, while the source was just read
        // successfully. Best-effort: a failure leaves the instance searchable by its
        // page text and the next refresh retries.
        if let Err(e) = super::sql_view_search::capture(&self.indexer, skill, &view).await {
            tracing::warn!(target: "escurel", view, error = %e, "sql_view search projection not captured");
        }

        Ok(Materialized {
            page_id,
            view,
            binding_hash,
            source_schema_fingerprint: fingerprint,
        })
    }

    /// `CREATE OR REPLACE` the named view from a binding (INSTALL/LOAD +
    /// READ_ONLY ATTACH as needed) and return its current schema
    /// fingerprint. Shared by create, rebuild-reconstruct, and
    /// validate-reprobe — so the three paths can never diverge.
    pub async fn materialise_view(
        &self,
        view: &str,
        binding: &SqlViewBinding,
    ) -> Result<String, SqlViewError> {
        materialise_view_on(&self.indexer, view, binding, self.allow_unsigned_extensions).await
    }

    /// Read up to `limit` rows from a materialised view as JSON objects.
    /// Used by the read path (PR-2c) to render a bounded projection.
    pub async fn project_rows(
        &self,
        view: &str,
        limit: usize,
    ) -> Result<Vec<serde_json::Map<String, serde_json::Value>>, SqlViewError> {
        let conn = self.indexer.conn.lock().await;
        project_view_rows(&conn, view, limit)
    }
}

/// `CREATE OR REPLACE` the named view from a binding on `indexer`'s
/// connection and return its current schema fingerprint. Free function so
/// the create path (`SqlViewBackend`), rebuild-reconstruct, and
/// validate-reprobe — which only hold `&Indexer` — all share one code path.
pub(crate) async fn materialise_view_on(
    indexer: &Indexer,
    view: &str,
    binding: &SqlViewBinding,
    allow_unsigned: bool,
) -> Result<String, SqlViewError> {
    if !is_valid_identifier(view) {
        return Err(SqlViewError::InvalidBinding(format!(
            "not a valid view identifier: {view:?}"
        )));
    }
    let source_expr = prepare_source(indexer, binding, allow_unsigned).await?;
    let filter_sql = match binding.filter.as_deref() {
        Some(f) if !f.trim().is_empty() => {
            if !is_allowed_filter(f) {
                return Err(SqlViewError::InvalidBinding(format!(
                    "filter is not an allowed comparison expression: {f:?}"
                )));
            }
            format!(" WHERE {f}")
        }
        _ => String::new(),
    };
    let conn = indexer.conn.lock().await;
    conn.execute_batch(&format!(
        "CREATE OR REPLACE VIEW {view} AS SELECT * FROM {source_expr}{filter_sql}"
    ))?;
    schema_fingerprint(&conn, view)
}

/// Like [`materialise_view_on`], bounded by an absolute wall-clock `deadline`:
/// wraps `prepare_source`, connection lock acquisition, and synchronous DDL/schema
/// inspection under `with_statement_timeout` using the remaining time after lock wait.
pub(crate) async fn materialise_view_on_with_deadline(
    indexer: &Indexer,
    view: &str,
    binding: &SqlViewBinding,
    allow_unsigned: bool,
    deadline: std::time::Instant,
) -> Result<String, SqlViewError> {
    if !is_valid_identifier(view) {
        return Err(SqlViewError::InvalidBinding(format!(
            "not a valid view identifier: {view:?}"
        )));
    }
    let async_deadline = tokio::time::Instant::from_std(deadline);
    let source_expr = tokio::time::timeout_at(
        async_deadline,
        prepare_source(indexer, binding, allow_unsigned),
    )
    .await
    .map_err(|_| {
        SqlViewError::InvalidBinding("source materialisation did not answer within timeout".into())
    })??;
    let filter_sql = match binding.filter.as_deref() {
        Some(f) if !f.trim().is_empty() => {
            if !is_allowed_filter(f) {
                return Err(SqlViewError::InvalidBinding(format!(
                    "filter is not an allowed comparison expression: {f:?}"
                )));
            }
            format!(" WHERE {f}")
        }
        _ => String::new(),
    };
    let conn = tokio::time::timeout_at(async_deadline, indexer.conn.lock())
        .await
        .map_err(|_| {
            SqlViewError::InvalidBinding(
                "source materialisation did not answer within timeout".into(),
            )
        })?;
    let remaining = deadline.saturating_duration_since(std::time::Instant::now());
    if remaining.is_zero() {
        return Err(SqlViewError::InvalidBinding(
            "source materialisation did not answer within timeout".into(),
        ));
    }
    let ddl = format!("CREATE OR REPLACE VIEW {view} AS SELECT * FROM {source_expr}{filter_sql}");
    crate::backend::rows::with_statement_timeout(&conn, remaining, || {
        conn.execute_batch(&ddl)?;
        schema_fingerprint(&conn, view)
    })
}

/// The attach alias and the RESOLVED, policy-checked, injection-safe connection string of a database
/// binding: what write-back opens its own connection with. Never used for directory connectors.
pub(crate) async fn resolve_attach(
    indexer: &Indexer,
    binding: &SqlViewBinding,
) -> Result<(String, String), SqlViewError> {
    let db = binding.connector;
    let attach = binding
        .attach
        .as_deref()
        .ok_or(SqlViewError::MissingAttach(db.as_str()))?;
    let cred = indexer
        .lookup_credential(attach)
        .await?
        .ok_or_else(|| SqlViewError::CredentialNotFound(attach.to_owned()))?;
    let secret = resolve_attach_secret(indexer, db, &cred.secret)?;
    if !is_safe_sql_fragment(&secret) {
        return Err(SqlViewError::InvalidBinding(
            "registered secret contains an unsafe character".to_owned(),
        ));
    }
    if !is_valid_db_relation(&binding.relation) || !is_valid_identifier(attach) {
        return Err(SqlViewError::InvalidBinding(
            "relation or attach name is unsafe".to_owned(),
        ));
    }
    Ok((attach.to_owned(), secret))
}

/// The connection string behind a registered credential, resolved through the operator's resolver
/// (a reference is read now; an inline secret is returned as stored) and checked against its attach
/// policy. A bare indexer with no resolver (most tests) uses the stored value as it is.
pub(crate) fn resolve_attach_secret(
    indexer: &Indexer,
    connector: SqlConnector,
    stored: &str,
) -> Result<String, SqlViewError> {
    let Some(resolver) = indexer.credential_resolver() else {
        if crate::credential_resolver::is_secret_reference(stored) {
            return Err(SqlViewError::InvalidBinding(
                "backend_unavailable: the credential is a secret reference but no operator \
                 policy is installed to resolve it"
                    .to_owned(),
            ));
        }
        return Ok(with_connect_timeout(
            connector,
            &with_server_statement_timeout(connector, stored, indexer.rows_query_timeout),
            indexer.sql_connect_timeout,
        ));
    };
    let secret = resolver
        .resolve(stored)
        .map_err(|m| SqlViewError::InvalidBinding(format!("backend_unavailable: {m}")))?;
    // Judged AND pinned in one step: the string returned is the one to connect with.
    let secret = resolver
        .pin_target(connector.as_str(), &secret)
        .map_err(|m| SqlViewError::InvalidBinding(format!("backend_unavailable: {m}")))?;
    Ok(with_connect_timeout(
        connector,
        &with_server_statement_timeout(connector, &secret, indexer.rows_query_timeout),
        indexer.sql_connect_timeout,
    ))
}

/// Default libpq `connect_timeout` for a network database source (`ESCUREL_SQL_CONNECT_TIMEOUT_SECS`).
pub const SQL_CONNECT_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(5);

/// Bound the libpq CONNECT (`connect_timeout=<secs>`) of a Postgres source. DuckDB's interrupt cannot
/// cancel a connect that is blocked in libpq, so a black-holed host would hold the tenant's single
/// index connection for the OS TCP timeout (minutes). A DSN that already names its own
/// `connect_timeout` keeps it. Other connectors are returned unchanged.
pub(crate) fn with_connect_timeout(
    connector: SqlConnector,
    dsn: &str,
    timeout: std::time::Duration,
) -> String {
    // Decided from the PARSED keys, and added with the same encoder as the statement timeout, so it is
    // right for both the key/value and the URI spelling (and for a pinned `hostaddr=` string).
    if connector != SqlConnector::Postgres || crate::dsn::has_key(dsn, "connect_timeout") {
        return dsn.to_owned();
    }
    crate::dsn::with_param(
        dsn,
        "connect_timeout",
        &timeout.as_secs().max(1).to_string(),
    )
}

/// Make a Postgres server enforce the statement timeout itself.
///
/// DuckDB's interrupt cannot cancel a scan that is blocked inside the `postgres` extension's own
/// libpq call (observed: a 2 s timeout let a slow view run for the full 60 s), so the limit is also
/// passed to the server as the libpq `options` parameter, `-cstatement_timeout=<ms>` (no spaces or
/// quotes, so it is safe in both DSN spellings). A DSN that already sets `options` is left alone: the
/// operator's choice wins.
pub(crate) fn with_server_statement_timeout(
    connector: SqlConnector,
    dsn: &str,
    timeout: std::time::Duration,
) -> String {
    // Decided from the PARSED keys: a substring test took `application_name=options` for the option,
    // and appending a bare `options=-c…=…` to a URI is a libpq error ("extra key/value separator").
    if connector != SqlConnector::Postgres || crate::dsn::has_key(dsn, "options") {
        return dsn.to_owned();
    }
    let ms = timeout.as_millis().max(1);
    crate::dsn::with_param(dsn, "options", &format!("-cstatement_timeout={ms}"))
}

/// Resolve the FROM-clause source expression, performing any required
/// INSTALL/LOAD + READ_ONLY ATTACH first. Directory connectors need no
/// credential; DB connectors dereference the admin credential registry.
async fn prepare_source(
    indexer: &Indexer,
    binding: &SqlViewBinding,
    allow_unsigned: bool,
) -> Result<String, SqlViewError> {
    match binding.connector {
        SqlConnector::JsonDir | SqlConnector::ParquetDir | SqlConnector::CsvDir => {
            if !is_safe_sql_fragment(&binding.relation) {
                return Err(SqlViewError::InvalidBinding(
                    "relation/glob contains an unsafe character".to_owned(),
                ));
            }
            let resolved_relation =
                resolve_data_relation(&binding.relation, indexer.workspace_data_root().as_deref())?;
            let glob = directory_glob(binding.connector, &resolved_relation);
            if !is_safe_sql_fragment(&glob) {
                return Err(SqlViewError::InvalidBinding(
                    "resolved relation/glob contains an unsafe character".to_owned(),
                ));
            }
            // A directory connector reads whatever DuckDB can. The server policy confines local
            // paths to SQL_FILE_DIRS and object URLs to SQL_OBJECT_PREFIXES before interpolation.
            if let Some(resolver) = indexer.credential_resolver() {
                resolver
                    .check_directory(binding.connector.as_str(), &glob)
                    .map_err(|m| {
                        SqlViewError::InvalidBinding(format!("backend_unavailable: {m}"))
                    })?;
            }
            let func = match binding.connector {
                SqlConnector::JsonDir => "read_json_auto",
                SqlConnector::ParquetDir => "read_parquet",
                SqlConnector::CsvDir => "read_csv_auto",
                _ => unreachable!(),
            };
            Ok(format!("{func}('{glob}')"))
        }
        db => {
            let attach = binding
                .attach
                .as_deref()
                .ok_or(SqlViewError::MissingAttach(db.as_str()))?;
            let cred = indexer
                .lookup_credential(attach)
                .await?
                .ok_or_else(|| SqlViewError::CredentialNotFound(attach.to_owned()))?;
            if matches!(db, SqlConnector::Erpl) && !allow_unsigned {
                return Err(SqlViewError::UnsignedExtensionNotAllowed);
            }
            let secret = resolve_attach_secret(indexer, db, &cred.secret)?;
            if !is_safe_sql_fragment(&secret) {
                return Err(SqlViewError::InvalidBinding(
                    "registered secret contains an unsafe character".to_owned(),
                ));
            }
            if !is_valid_db_relation(&binding.relation) || !is_valid_identifier(attach) {
                return Err(SqlViewError::InvalidBinding(
                    "relation or attach name is unsafe".to_owned(),
                ));
            }
            let conn = indexer.conn.lock().await;
            if matches!(db, SqlConnector::Erpl) && allow_unsigned {
                conn.execute_batch("SET allow_unsigned_extensions=true;")?;
            }
            // INSTALL/LOAD/ATTACH talk to the network synchronously while the single connection is
            // held: tell the runtime so it moves its other tasks off this worker meanwhile.
            super::blocking_section(|| -> Result<(), SqlViewError> {
                for stmt in install_load(db) {
                    conn.execute_batch(stmt)?;
                }
                // The driver's own words can quote the connection string (and so the password): scrub.
                conn.execute_batch(&attach_sql(db, attach, &secret))
                    .map_err(|e| {
                        SqlViewError::InvalidBinding(format!(
                            "backend_unavailable: the source could not be attached: {}",
                            crate::dsn::scrub(&e.to_string(), &secret)
                        ))
                    })?;
                Ok(())
            })?;
            // The postgres/mysql scanners cache the remote catalog at ATTACH
            // time. Because the Indexer's connection is persistent, a view
            // re-materialised by validate_bindings / reconstruct_views would
            // otherwise see the *stale* schema and miss source drift
            // (REQ-NF-06). Clearing the cache forces `SELECT *` to re-expand
            // against the live schema. (No detach — that would break any other
            // managed view sharing this alias.)
            match db {
                SqlConnector::Postgres => {
                    conn.execute_batch("CALL postgres_clear_cache();")?;
                }
                SqlConnector::Mysql => {
                    conn.execute_batch("CALL mysql_clear_cache();")?;
                }
                _ => {}
            }
            Ok(format!("{attach}.{}", binding.relation))
        }
    }
}

/// Late-materialised SQL-view search candidates (PR-2d). See
/// [`crate::Indexer::sql_view_search_candidates`]. Returns candidates only —
/// the dispatcher ACL-filters before fusion (INV-ACL-FUSION).
pub(crate) async fn search_candidates(
    indexer: &Indexer,
    q: &str,
    skill_filter: Option<&str>,
    skills: &[crate::SkillInfo],
) -> Result<Vec<crate::search::SearchHit>, crate::IndexerError> {
    use escurel_md::PageKind;

    // 1. Enumerate sql_view overlay pages (release the lock before the
    //    per-instance work, which re-locks for skill_backend + the match
    //    query — the connection mutex is not reentrant).
    struct Row {
        page_id: String,
        slug: Option<String>,
        skill: String,
        frontmatter: serde_json::Value,
        view: String,
    }
    let rows: Vec<Row> = {
        let conn = indexer.conn.lock().await;
        let mut sql = String::from(
            "SELECT page_id, slug, skill, frontmatter::VARCHAR, \
             json_extract_string(frontmatter, '$.backend_ref.view') AS view \
             FROM pages \
             WHERE page_type = 'instance' \
               AND json_extract_string(frontmatter, '$.backend_ref.kind') = 'sql_view'",
        );
        if skill_filter.is_some() {
            sql.push_str(" AND skill = ?");
        }
        let mut stmt = conn.prepare(&sql)?;
        let map_row = |r: &duckdb::Row<'_>| {
            let fm_json: String = r.get(3)?;
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, Option<String>>(1)?,
                r.get::<_, String>(2)?,
                fm_json,
                r.get::<_, Option<String>>(4)?,
            ))
        };
        // (page_id, slug, skill, frontmatter_json, view)
        type RawRow = (String, Option<String>, String, String, Option<String>);
        let raw: Vec<RawRow> = if let Some(s) = skill_filter {
            stmt.query_map(duckdb::params![s], map_row)?
                .collect::<Result<_, _>>()?
        } else {
            stmt.query_map([], map_row)?.collect::<Result<_, _>>()?
        };
        raw.into_iter()
            .filter_map(|(page_id, slug, skill, fm_json, view)| {
                let frontmatter: serde_json::Value = serde_json::from_str(&fm_json).ok()?;
                Some(Row {
                    page_id,
                    slug,
                    skill,
                    frontmatter,
                    view: view?,
                })
            })
            .collect()
    };

    // 2. Per instance: match q against the LOCAL projection of the skill's
    //    search_text columns (never the source: see `sql_view_search`). The
    //    columns come from the caller's catalogue and every count runs under ONE
    //    lock: a per-instance lookup would queue behind a busy connection once
    //    per instance.
    // `%` and `_` in `q` are literal (#856): the projection joins a view's
    // columns into one U+001F-separated text, so an unescaped wildcard matched
    // across two columns. Escaped, a literal query means "some column contains it".
    let pattern = super::rows::like_contains(q);
    let catalogue: std::collections::HashMap<&str, (&super::BackendBinding, Vec<String>)> = skills
        .iter()
        .map(|s| {
            (
                s.id.as_str(),
                (&s.backend, super::sql_view_search::columns_of(&s.backend)),
            )
        })
        .collect();
    let rows_views: std::collections::HashSet<String> = skills
        .iter()
        .filter(|s| s.backend.rows.is_some())
        .map(|s| super::rows::rows_view_name(&s.id))
        .collect();
    let shared_views: std::collections::HashSet<String> = {
        let conn = indexer.conn.lock().await;
        let mut stmt = conn.prepare(
            "SELECT json_extract_string(frontmatter, '$.backend_ref.view') \
             FROM pages \
             WHERE page_type = 'instance' \
               AND json_extract_string(frontmatter, '$.backend_ref.kind') = 'sql_view' \
               AND json_extract_string(frontmatter, '$.backend_ref.view') IS NOT NULL \
             GROUP BY 1 \
             HAVING count(*) > 1",
        )?;
        stmt.query_map([], |r| r.get::<_, String>(0))?
            .collect::<Result<_, _>>()?
    };
    let mut keyed = Vec::with_capacity(rows.len());
    for row in rows {
        let Some((backend, cols)) = catalogue.get(row.skill.as_str()) else {
            tracing::debug!(target: "escurel", skill = %row.skill, page = %row.page_id,
                "sql_view instance of a skill not in the catalogue: no SQL candidate");
            continue;
        };
        if backend.kind != super::BackendKind::SqlView
            || backend.rows.is_some()
            || cols.is_empty()
            || !is_managed_view(&row.view)
            || !matches_instance_view(&row.page_id, &row.skill, &row.view)
            || rows_views.contains(&row.view)
            || shared_views.contains(&row.view)
        {
            continue;
        }
        let binding_hash = row.frontmatter["backend_ref"]["binding_hash"]
            .as_str()
            .unwrap_or_default();
        let sig = super::sql_view_search::signature(binding_hash, cols);
        keyed.push((row, sig));
    }
    let mut failure: Option<duckdb::Error> = None;
    let counted: Vec<(Row, i64)> = {
        let conn = indexer.conn.lock().await;
        keyed
            .into_iter()
            .map(|(row, sig)| {
                let n = super::sql_view_search::match_count(&conn, &row.view, &sig, &pattern)
                    .unwrap_or_else(|e| {
                        failure.get_or_insert(e);
                        0
                    });
                (row, n)
            })
            .collect()
    };
    if let Some(e) = failure {
        tracing::warn!(target: "escurel", error = %e, "sql_view search projection unreadable: SQL lane incomplete");
    }
    let mut hits = Vec::new();
    for (row, count) in counted {
        if count > 0 {
            hits.push(crate::search::SearchHit {
                page_id: row.page_id,
                slug: row.slug,
                skill: row.skill,
                page_kind: PageKind::Instance,
                anchor: None,
                snippet: format!("[sql_view {}] matched {count} row(s)", row.view),
                score: count as f64,
                similarity: 0.0, // structured-row match; no vector similarity
                frontmatter_excerpt: row.frontmatter,
            });
        }
    }
    hits.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    Ok(hits)
}

/// Policy cap on the rows a bounded projection renders (REQ-SQL-06). A skill's
/// `projection_limit` is clamped to this; the read path passes `limit + 1` to
/// decide `truncated`, so the row reader allows one past this (see below).
pub const MAX_PROJECTION_ROWS: usize = 10_000;

/// Read up to `limit` rows from a materialised view as JSON objects, on an
/// already-locked connection. Shared by [`SqlViewBackend::project_rows`] and
/// [`crate::Indexer::project_view`] (the read-path projection, PR-2c).
pub(crate) fn project_view_rows(
    conn: &duckdb::Connection,
    view: &str,
    limit: usize,
) -> Result<Vec<serde_json::Map<String, serde_json::Value>>, SqlViewError> {
    // Defence in depth (with the backend_ref-immutability guard): the read
    // path only ever projects escurel-managed views (the deterministic `vw_`
    // names from `view_name`), so a tampered binding can never make `expand`
    // `SELECT *` a server-side table like `external_credentials`.
    if !is_managed_view(view) {
        return Err(SqlViewError::InvalidBinding(format!(
            "not a managed sql-view identifier (expected `vw_…`): {view:?}"
        )));
    }
    // Column names come from DESCRIBE (the duckdb-rs `Statement::column_names`
    // schema is only populated after stepping; deriving names up front keeps
    // the row loop simple and index-aligned).
    let cols: Vec<String> = describe(conn, view)?.into_iter().map(|(n, _t)| n).collect();
    // `+ 1` headroom so the read path can fetch one row past its policy cap
    // ([`MAX_PROJECTION_ROWS`]) to decide `truncated` exactly. The caller
    // clamps the configured `projection_limit` to the policy cap; this is just
    // a runaway backstop.
    let sql = format!(
        "SELECT * FROM {view} LIMIT {}",
        limit.min(MAX_PROJECTION_ROWS + 1)
    );
    let mut stmt = conn.prepare(&sql)?;
    let mut rows = stmt.query([])?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        let mut obj = serde_json::Map::new();
        for (i, name) in cols.iter().enumerate() {
            obj.insert(name.clone(), duck_value_to_json(row, i));
        }
        out.push(obj);
    }
    Ok(out)
}

/// The READ-WRITE `ATTACH` of the same source, used ONLY by write-back on its own short-lived
/// connection (the indexer's persistent connection never holds a writable attachment).
#[must_use]
pub(crate) fn attach_sql_rw(connector: SqlConnector, alias: &str, secret: &str) -> String {
    let ty = match connector {
        SqlConnector::Postgres => "postgres",
        SqlConnector::Mysql => "mysql",
        SqlConnector::Sqlite => "sqlite",
        _ => "",
    };
    format!("ATTACH '{secret}' AS {alias} (TYPE {ty})")
}

/// Build the READ_ONLY `ATTACH` for a database connector. Pure so the
/// no-write-back invariant (REQ-SQL-04) is unit-testable without a live
/// source. `alias` and `secret` are validated by the caller.
#[must_use]
pub fn attach_sql(connector: SqlConnector, alias: &str, secret: &str) -> String {
    let ty = match connector {
        SqlConnector::Postgres => "postgres",
        SqlConnector::Mysql => "mysql",
        SqlConnector::Sqlite => "sqlite",
        SqlConnector::Erpl => "erpl",
        SqlConnector::JsonDir | SqlConnector::ParquetDir | SqlConnector::CsvDir => "",
    };
    // `IF NOT EXISTS`: the Indexer holds a *persistent* DuckDB connection, so
    // an alias attached at `create_instance` is still attached when
    // `validate_bindings` / `reconstruct_views` re-probe the same view on the
    // same connection. A plain `ATTACH` would then fail with "database already
    // exists" and falsely mark a *healthy* binding `backend_unavailable`
    // (REQ-NF-06). Idempotent attach avoids that; a fresh boot/rebuild starts
    // with nothing attached and re-attaches from the current credential.
    //
    // KNOWN LIMITATION (credential rotation): if an admin re-registers the
    // SAME name with a NEW secret on a live process, this keeps the existing
    // attachment until restart/rebuild — reads continue against the old DSN.
    // Revocation is safe (delete_credential ⇒ lookup fails ⇒ this code is never
    // reached ⇒ `backend_unavailable`); only re-pointing is stale. A full fix
    // (drop dependent managed views + DETACH on secret change, then re-attach)
    // is tracked as a follow-up — see the discovered note.
    format!("ATTACH IF NOT EXISTS '{secret}' AS {alias} (TYPE {ty}, READ_ONLY)")
}

/// The INSTALL/LOAD statements a DB connector needs before ATTACH.
pub(crate) fn install_load(connector: SqlConnector) -> &'static [&'static str] {
    match connector {
        SqlConnector::Postgres => &["INSTALL postgres;", "LOAD postgres;"],
        SqlConnector::Mysql => &["INSTALL mysql;", "LOAD mysql;"],
        SqlConnector::Sqlite => &["INSTALL sqlite;", "LOAD sqlite;"],
        SqlConnector::Erpl => &["LOAD erpl;"],
        SqlConnector::JsonDir | SqlConnector::ParquetDir | SqlConnector::CsvDir => &[],
    }
}

/// Resolve a workspace-relative `data/<rest>` directory-connector relation against
/// `workspace_data_root` (normalizing `\` to `/` so DuckDB paths work on Windows too).
/// Rejects parent traversal (`..`) inside `data/...`.
fn resolve_data_relation(
    relation: &str,
    data_root: Option<&std::path::Path>,
) -> Result<String, SqlViewError> {
    let trimmed = relation.trim();
    if let Some(rel) = trimmed.strip_prefix("data/") {
        if rel.is_empty()
            || rel
                .split('/')
                .any(|seg| seg.is_empty() || seg == "." || seg == "..")
        {
            return Err(SqlViewError::InvalidBinding(
                "relative data/ relation must stay inside data/ without `..`".to_owned(),
            ));
        }
        if let Some(root) = data_root {
            let joined = root.join(rel);
            return Ok(joined.to_string_lossy().replace('\\', "/"));
        }
    }
    Ok(relation.to_owned())
}

/// Form the directory glob for a directory connector. A `relation` that
/// already contains a `*` glob or ends with the connector's file extension
/// (`.json`, `.parquet`, `.csv`) is used verbatim; otherwise `/*.<ext>` is appended.
fn directory_glob(connector: SqlConnector, relation: &str) -> String {
    if relation.contains('*') {
        return relation.to_owned();
    }
    let ext = match connector {
        SqlConnector::JsonDir => "json",
        SqlConnector::ParquetDir => "parquet",
        SqlConnector::CsvDir => "csv",
        _ => "*",
    };
    let suffix = format!(".{ext}");
    if relation.len() >= suffix.len()
        && relation[relation.len() - suffix.len()..].eq_ignore_ascii_case(&suffix)
    {
        return relation.to_owned();
    }
    let trimmed = relation.trim_end_matches('/');
    format!("{trimmed}/*.{ext}")
}

/// Deterministic, injection-safe view name from `(skill, id)`.
fn view_name(skill: &str, id: &str) -> String {
    format!("vw_{}__{}", sanitize_ident(skill), sanitize_ident(id))
}

pub(crate) fn sanitize_ident(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' {
            out.push(ch.to_ascii_lowercase());
        } else {
            out.push('_');
        }
    }
    if out.is_empty() || out.chars().next().is_some_and(|c| c.is_ascii_digit()) {
        out.insert(0, 'x');
    }
    out
}

/// Whether `view` is an escurel-managed SQL view: a safe identifier with the
/// deterministic `vw_` prefix that `view_name` produces. The read path only
/// projects these, so a tampered `backend_ref.view` can't point the read path
/// at an arbitrary server-side table. Reused by `query_instance` to allow-list
/// the `{{target}}` identifier substitution (issue #205).
pub(crate) fn is_managed_view(view: &str) -> bool {
    is_valid_identifier(view) && view.starts_with("vw_")
}

/// Whether `view` matches the deterministic `vw_<skill>__<id>` identifier for
/// the instance page at `(page_id, skill)`.
pub(crate) fn matches_instance_view(page_id: &str, skill: &str, view: &str) -> bool {
    if !is_managed_view(view) {
        return false;
    }
    let Some((path_skill, path_id)) = super::rows::split_instance_page_id(page_id) else {
        return false;
    };
    path_skill == skill && view == view_name(skill, path_id)
}

impl Indexer {
    /// Whether `view` collides with any `instances: rows` skill's
    /// `vw_<skill>__rows` name or is already claimed by a different instance
    /// page's `backend_ref.view`.
    pub(crate) async fn view_collides_with_rows_or_other_page(
        &self,
        page_id: &str,
        view: &str,
    ) -> Result<bool, crate::IndexerError> {
        for s in self.list_skills().await? {
            if s.backend.rows.is_some() && super::rows::rows_view_name(&s.id) == view {
                return Ok(true);
            }
        }
        let conn = self.conn.lock().await;
        let other: Option<i64> = match conn.query_row(
            "SELECT 1 FROM pages \
             WHERE page_type = 'instance' \
               AND page_id != ? \
               AND json_extract_string(frontmatter, '$.backend_ref.kind') = 'sql_view' \
               AND json_extract_string(frontmatter, '$.backend_ref.view') = ? \
             LIMIT 1",
            duckdb::params![page_id, view],
            |r| r.get(0),
        ) {
            Ok(v) => Some(v),
            Err(duckdb::Error::QueryReturnedNoRows) => None,
            Err(e) => return Err(e.into()),
        };
        Ok(other.is_some())
    }

    /// Whether `view` belongs uniquely to the whole-view `sql_view` instance at
    /// `(page_id, skill)`.
    ///
    /// Rejects non-`sql_view` skills, `instances: rows` skills (whose view is
    /// accessed only through per-row ACL paths), non-managed view names, views
    /// that do not match this page's deterministic `vw_<skill>__<id>`, and any
    /// `view` colliding with a `rows` view or another instance page.
    pub async fn is_owned_sql_view(
        &self,
        page_id: &str,
        skill: &str,
        view: &str,
    ) -> Result<bool, crate::IndexerError> {
        if !matches_instance_view(page_id, skill, view) {
            return Ok(false);
        }
        let binding = self.skill_backend(skill).await?;
        if binding.kind != super::BackendKind::SqlView || binding.rows.is_some() {
            return Ok(false);
        }
        Ok(!self
            .view_collides_with_rows_or_other_page(page_id, view)
            .await?)
    }
}

/// `name` as a DuckDB quoted identifier: wrapped in `"` with every embedded `"` doubled, so a column
/// name taken from the source or a skill page can only ever be one identifier. The ONE way a column
/// is spliced into rows SQL; values are always bound.
pub(crate) fn quote_ident(name: &str) -> String {
    format!("\"{}\"", name.replace('"', "\"\""))
}

/// Whether `s` is a safe unquoted DuckDB identifier (view name / alias).
pub(crate) fn is_valid_identifier(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
        && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

/// Reject characters that could break out of a single-quoted SQL literal or
/// stack a second statement (mirrors `is_safe_attach_source`). The relation
/// / filter come from an operator-authored skill page, but we still validate
/// defensively — they are spliced (DuckDB has no binding for these positions).
/// `pub(crate)`: reused verbatim by the DuckLake attach/secret builders
/// (`crate::snapshot::lake`), which splice the catalog DSN / data path /
/// object-store credentials into ATTACH + CREATE SECRET statements.
pub(crate) fn is_safe_sql_fragment(s: &str) -> bool {
    !s.chars()
        .any(|c| c == '\'' || c == '"' || c == ';' || c == '`' || c == '\\' || c.is_control())
}

/// Validate that a relation name is strictly a dot-separated sequence of
/// valid unquoted identifiers.
pub(crate) fn is_valid_db_relation(s: &str) -> bool {
    !s.is_empty() && s.split('.').all(is_valid_identifier)
}

/// Whether an author-supplied `filter` is an **allow-listed** boolean
/// expression: a conjunction/disjunction of simple comparison predicates over
/// allow-listed column identifiers and literal values. This replaces the old
/// keyword *blocklist* (issue #205 #2) — a blocklist is inherently
/// bypass-prone (function-based exfiltration / DoS like `x > pg_sleep(10)`
/// carries none of the forbidden keywords and no quotes, so it slipped
/// through). The allow-list inverts the default: only the recognised grammar
/// is accepted; anything else — function calls, subqueries, stacked
/// statements, comments, arithmetic — is rejected.
///
/// Grammar (case-insensitive keywords):
///
/// ```text
/// filter    := or
/// or        := and (OR and)*
/// and       := pred (AND pred)*
/// pred      := ident ( cmp value | IS [NOT] NULL | IN ( value (, value)* ) )
/// cmp       := = | != | <> | < | <= | > | >= | LIKE | ILIKE
/// value     := [-] number | 'string' | TRUE | FALSE
/// ident     := dotted sequence of unquoted identifiers (is_valid_identifier)
/// ```
fn is_allowed_filter(s: &str) -> bool {
    match lex_filter(s) {
        Some(toks) if !toks.is_empty() => {
            let mut p = FilterParser { t: &toks, i: 0 };
            p.or_expr() && p.i == toks.len()
        }
        _ => false,
    }
}

/// A lexer token of the filter grammar. All variants are unit (the parser
/// validates structure, not values), so identifier/number/string validity is
/// checked during lexing — an invalid identifier or stray character makes
/// `lex_filter` return `None` (reject).
#[derive(Debug, PartialEq, Eq)]
enum FilterTok {
    Ident,
    Num,
    Str,
    Bool,
    Cmp,
    Like,
    Minus,
    LParen,
    RParen,
    Comma,
    And,
    Or,
    Is,
    Not,
    Null,
    In,
}

/// Tokenise a filter fragment, or `None` if it contains any character or word
/// outside the grammar (`'`, `;`, `*`, `/`, `%`, `+`, backtick, `"`, control,
/// an unterminated/escaped string, an invalid identifier, …).
fn lex_filter(s: &str) -> Option<Vec<FilterTok>> {
    let b = s.as_bytes();
    let mut i = 0;
    let mut out = Vec::new();
    while i < b.len() {
        let c = b[i] as char;
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        match c {
            '\'' => {
                // Single-quoted string literal: scan to the closing quote.
                // No escapes (a backslash or control byte ⇒ reject), and no
                // embedded quote (the first `'` closes it) — so the literal we
                // re-splice can't break out.
                let mut j = i + 1;
                loop {
                    let cj = *b.get(j)? as char;
                    if cj == '\'' {
                        break;
                    }
                    if cj == '\\' || (cj as u32) < 0x20 {
                        return None;
                    }
                    j += 1;
                }
                out.push(FilterTok::Str);
                i = j + 1;
            }
            '(' => {
                out.push(FilterTok::LParen);
                i += 1;
            }
            ')' => {
                out.push(FilterTok::RParen);
                i += 1;
            }
            ',' => {
                out.push(FilterTok::Comma);
                i += 1;
            }
            '=' => {
                out.push(FilterTok::Cmp);
                i += 1;
            }
            '!' => {
                if b.get(i + 1) == Some(&b'=') {
                    out.push(FilterTok::Cmp);
                    i += 2;
                } else {
                    return None;
                }
            }
            '<' => {
                if matches!(b.get(i + 1), Some(&b'=') | Some(&b'>')) {
                    i += 2;
                } else {
                    i += 1;
                }
                out.push(FilterTok::Cmp);
            }
            '>' => {
                if b.get(i + 1) == Some(&b'=') {
                    i += 2;
                } else {
                    i += 1;
                }
                out.push(FilterTok::Cmp);
            }
            '-' => {
                out.push(FilterTok::Minus);
                i += 1;
            }
            d if d.is_ascii_digit() => {
                let mut j = i + 1;
                while j < b.len() && (b[j].is_ascii_digit() || b[j] == b'.') {
                    j += 1;
                }
                if !is_number(&s[i..j]) {
                    return None;
                }
                out.push(FilterTok::Num);
                i = j;
            }
            a if a == '_' || a.is_ascii_alphabetic() => {
                let mut j = i + 1;
                while j < b.len() {
                    let cj = b[j] as char;
                    if cj == '_' || cj == '.' || cj.is_ascii_alphanumeric() {
                        j += 1;
                    } else {
                        break;
                    }
                }
                out.push(word_token(&s[i..j])?);
                i = j;
            }
            _ => return None,
        }
    }
    Some(out)
}

/// Classify a word: a grammar keyword, or an allow-listed (dotted) identifier.
/// A word that is neither a keyword nor a valid identifier ⇒ `None` (reject).
fn word_token(w: &str) -> Option<FilterTok> {
    Some(match w.to_ascii_uppercase().as_str() {
        "AND" => FilterTok::And,
        "OR" => FilterTok::Or,
        "IS" => FilterTok::Is,
        "NOT" => FilterTok::Not,
        "NULL" => FilterTok::Null,
        "IN" => FilterTok::In,
        "LIKE" | "ILIKE" => FilterTok::Like,
        "TRUE" | "FALSE" => FilterTok::Bool,
        _ if w.split('.').all(is_valid_identifier) => FilterTok::Ident,
        _ => return None,
    })
}

/// A non-empty run of digits with at most one decimal point.
fn is_number(s: &str) -> bool {
    let mut seen_dot = false;
    let mut digits = 0u32;
    for c in s.chars() {
        match c {
            '.' if !seen_dot => seen_dot = true,
            '.' => return false,
            c if c.is_ascii_digit() => digits += 1,
            _ => return false,
        }
    }
    digits > 0
}

/// Recursive-descent parser over the lexed filter tokens.
struct FilterParser<'a> {
    t: &'a [FilterTok],
    i: usize,
}

impl FilterParser<'_> {
    fn peek(&self) -> Option<&FilterTok> {
        self.t.get(self.i)
    }
    fn eat(&mut self, want: &FilterTok) -> bool {
        if self.peek() == Some(want) {
            self.i += 1;
            true
        } else {
            false
        }
    }
    fn or_expr(&mut self) -> bool {
        if !self.and_expr() {
            return false;
        }
        while self.eat(&FilterTok::Or) {
            if !self.and_expr() {
                return false;
            }
        }
        true
    }
    fn and_expr(&mut self) -> bool {
        if !self.predicate() {
            return false;
        }
        while self.eat(&FilterTok::And) {
            if !self.predicate() {
                return false;
            }
        }
        true
    }
    fn predicate(&mut self) -> bool {
        if !self.eat(&FilterTok::Ident) {
            return false;
        }
        match self.peek() {
            Some(FilterTok::Cmp | FilterTok::Like) => {
                self.i += 1;
                self.value()
            }
            Some(FilterTok::Is) => {
                self.i += 1;
                self.eat(&FilterTok::Not); // optional
                self.eat(&FilterTok::Null)
            }
            Some(FilterTok::In) => {
                self.i += 1;
                if !self.eat(&FilterTok::LParen) || !self.value() {
                    return false;
                }
                while self.eat(&FilterTok::Comma) {
                    if !self.value() {
                        return false;
                    }
                }
                self.eat(&FilterTok::RParen)
            }
            _ => false,
        }
    }
    fn value(&mut self) -> bool {
        if self.eat(&FilterTok::Minus) {
            return self.eat(&FilterTok::Num);
        }
        matches!(
            self.peek(),
            Some(FilterTok::Num | FilterTok::Str | FilterTok::Bool)
        ) && {
            self.i += 1;
            true
        }
    }
}

/// NUL separator between hashed fields, so `a` + `bc` cannot collide with
/// `ab` + `c`. Spelled as a byte string rather than `[0]` to match the other
/// separators below — `clippy::byte_char_slices` rejects `[b'=']` but has
/// nothing to say about `[0]`, and a file mixing both spellings reads worse
/// than either. Byte-identical to `[0]`; see `hash_binding_is_byte_stable`.
const SEP: [u8; 1] = *b"\0";

fn hash_binding(b: &SqlViewBinding) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b.connector.as_str().as_bytes());
    hasher.update(SEP);
    hasher.update(b.attach.as_deref().unwrap_or("").as_bytes());
    hasher.update(SEP);
    hasher.update(b.relation.as_bytes());
    hasher.update(SEP);
    hasher.update(b.filter.as_deref().unwrap_or("").as_bytes());
    hasher.update(SEP);
    for (k, v) in &b.project {
        hasher.update(k.as_bytes());
        hasher.update(*b"=");
        hasher.update(v.as_bytes());
        hasher.update(SEP);
    }
    for s in &b.search_text {
        hasher.update(s.as_bytes());
        hasher.update(SEP);
    }
    hex(&hasher.finalize())
}

/// The view's result schema as `(column_name, column_type)` in order.
/// `DESCRIBE` returns one row per column.
pub(crate) fn describe(
    conn: &duckdb::Connection,
    view: &str,
) -> Result<Vec<(String, String)>, SqlViewError> {
    let mut stmt = conn.prepare(&format!("DESCRIBE {view}"))?;
    let mut rows = stmt.query([])?;
    let mut out = Vec::new();
    while let Some(row) = rows.next()? {
        out.push((row.get(0)?, row.get(1)?));
    }
    Ok(out)
}

/// Capture the view's result schema as a sha256 fingerprint (REQ-NF-06).
pub(crate) fn schema_fingerprint(
    conn: &duckdb::Connection,
    view: &str,
) -> Result<String, SqlViewError> {
    let mut hasher = Sha256::new();
    for (name, ty) in describe(conn, view)? {
        hasher.update(name.as_bytes());
        hasher.update(*b":");
        hasher.update(ty.as_bytes());
        hasher.update(*b"\n");
    }
    Ok(hex(&hasher.finalize()))
}

#[allow(clippy::too_many_arguments)]
fn overlay_markdown(
    skill: &str,
    id: &str,
    view: &str,
    binding: &SqlViewBinding,
    binding_hash: &str,
    fingerprint: &str,
    body: &str,
) -> String {
    // The `source` sub-block carries everything `rebuild` needs to
    // reconstruct the view (REQ-NF-01) — connector + relation + the
    // credential *name* (never the secret, REQ-SQL-05) + optional filter.
    let mut source = format!(
        "    connector: {}\n    relation: {}\n",
        binding.connector.as_str(),
        binding.relation
    );
    if let Some(attach) = &binding.attach {
        source.push_str(&format!("    attach: {attach}\n"));
    }
    if let Some(filter) = &binding.filter {
        source.push_str(&format!("    filter: {filter:?}\n"));
    }
    format!(
        "---\n\
         kind: instance\n\
         skill: {skill}\n\
         id: {id}\n\
         backend_ref:\n\
        \x20 kind: sql_view\n\
        \x20 view: {view}\n\
        \x20 binding_hash: {binding_hash}\n\
        \x20 source_schema_fingerprint: {fingerprint}\n\
        \x20 source:\n\
         {source}\
         ---\n\
         {body}\n"
    )
}

/// Health of one SQL-view binding, from a re-probe (REQ-NF-06).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BindingStatus {
    pub page_id: String,
    pub view: String,
    /// `ok` | `binding_degraded` | `backend_unavailable`.
    pub status: String,
    pub detail: Option<String>,
}

/// Parse the `backend_ref.source` sub-block back into a [`SqlViewBinding`]
/// for reconstruction / re-probe.
pub(crate) fn parse_source_binding(backend_ref: &serde_json::Value) -> Option<SqlViewBinding> {
    let source = backend_ref.get("source")?.as_object()?;
    let connector = SqlConnector::from_wire(
        source
            .get("connector")
            .and_then(serde_json::Value::as_str)?,
    )?;
    let relation = source
        .get("relation")
        .and_then(serde_json::Value::as_str)?
        .to_owned();
    let attach = source
        .get("attach")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    let filter = source
        .get("filter")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    Some(SqlViewBinding {
        connector,
        attach,
        relation,
        filter,
        project: std::collections::BTreeMap::new(),
        search_text: Vec::new(),
    })
}

/// Every `sql_view` overlay's `(page_id, skill, view, backend_ref)`.
async fn enumerate_sql_view_overlays(
    indexer: &Indexer,
) -> Result<Vec<(String, String, String, serde_json::Value)>, crate::IndexerError> {
    let conn = indexer.conn.lock().await;
    let mut stmt = conn.prepare(
        "SELECT page_id, skill, frontmatter::VARCHAR FROM pages \
         WHERE page_type = 'instance' \
           AND json_extract_string(frontmatter, '$.backend_ref.kind') = 'sql_view'",
    )?;
    let rows: Vec<(String, String, String)> = stmt
        .query_map([], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, String>(2)?,
            ))
        })?
        .collect::<Result<_, _>>()?;
    Ok(rows
        .into_iter()
        .filter_map(|(page_id, skill, fm_json)| {
            let fm: serde_json::Value = serde_json::from_str(&fm_json).ok()?;
            let view = fm.get("backend_ref")?.get("view")?.as_str()?.to_owned();
            let backend_ref = fm.get("backend_ref")?.clone();
            Some((page_id, skill, view, backend_ref))
        })
        .collect())
}

/// Reconstruct every SQL view from its overlay's `backend_ref.source`
/// (rebuild step, REQ-NF-01). No data to rebuild — external — just the view.
pub(crate) async fn reconstruct_views(indexer: &Indexer) -> Result<(), crate::IndexerError> {
    let overlays = enumerate_sql_view_overlays(indexer).await?;
    for (page_id, skill, view, backend_ref) in overlays {
        if !indexer
            .is_owned_sql_view(&page_id, &skill, &view)
            .await
            .unwrap_or(false)
        {
            continue;
        }
        if let Some(binding) = parse_source_binding(&backend_ref) {
            // Best-effort: a source that is offline now is reported by
            // validate_bindings, not fatal to the whole rebuild.
            let _ = materialise_view_on(indexer, &view, &binding, false).await;
        }
    }
    Ok(())
}

/// Re-capture every `sql_view` instance's search projection from its view
/// (see `sql_view_search`). Best-effort per view: one whose source is
/// unreachable keeps its previous projection and is reported (and logged).
pub(crate) async fn refresh_search_projections(
    indexer: &Indexer,
    only_skill: Option<&str>,
) -> Result<super::sql_view_search::ProjectionRefresh, crate::IndexerError> {
    let mut report = super::sql_view_search::ProjectionRefresh::default();
    if only_skill.is_none() {
        let pruned = super::sql_view_search::prune_orphans(indexer).await?;
        if pruned > 0 {
            tracing::info!(target: "escurel", pruned, "sql_view search projection: orphaned rows pruned");
        }
    }
    for (page_id, skill, view, _backend_ref) in enumerate_sql_view_overlays(indexer).await? {
        if only_skill.is_some_and(|s| s != skill) {
            continue;
        }
        if !indexer
            .is_owned_sql_view(&page_id, &skill, &view)
            .await
            .unwrap_or(false)
        {
            report.skipped.push(view);
            continue;
        }
        match super::sql_view_search::capture(indexer, &skill, &view).await {
            Ok(Some(texts)) => report.captured.push((view, texts)),
            Ok(None) => report.skipped.push(view),
            Err(e) => {
                tracing::warn!(target: "escurel", view, error = %e, "sql_view search projection not refreshed");
                report.failed.push((view, e.to_string()));
            }
        }
    }
    Ok(report)
}

/// [`refresh_search_projections`] over every view, up to `concurrency` at once
/// (#855). Each capture holds only its own view's lock, so one slow source no
/// longer delays every view after it; the report lists views in overlay order.
pub(crate) async fn refresh_search_projections_concurrent(
    indexer: &std::sync::Arc<Indexer>,
    concurrency: usize,
) -> Result<super::sql_view_search::ProjectionRefresh, crate::IndexerError> {
    let pruned = super::sql_view_search::prune_orphans(indexer).await?;
    if pruned > 0 {
        tracing::info!(target: "escurel", pruned, "sql_view search projection: orphaned rows pruned");
    }
    let permits = std::sync::Arc::new(tokio::sync::Semaphore::new(concurrency.max(1)));
    let mut tasks = tokio::task::JoinSet::new();
    let mut done = Vec::new();
    for (n, (page_id, skill, view, _backend_ref)) in enumerate_sql_view_overlays(indexer)
        .await?
        .into_iter()
        .enumerate()
    {
        if !indexer
            .is_owned_sql_view(&page_id, &skill, &view)
            .await
            .unwrap_or(false)
        {
            done.push((n, view, Ok(None)));
            continue;
        }
        let (idx, permits) = (
            std::sync::Arc::clone(indexer),
            std::sync::Arc::clone(&permits),
        );
        tasks.spawn(async move {
            let _permit = permits.acquire_owned().await;
            let out = super::sql_view_search::capture(&idx, &skill, &view).await;
            (n, view, out)
        });
    }
    while let Some(joined) = tasks.join_next().await {
        match joined {
            Ok(r) => done.push(r),
            Err(e) => {
                tracing::warn!(target: "escurel", error = %e, "sql_view search projection task failed")
            }
        }
    }
    done.sort_by_key(|(n, _, _)| *n);
    let mut report = super::sql_view_search::ProjectionRefresh::default();
    for (_, view, out) in done {
        match out {
            Ok(Some(texts)) => report.captured.push((view, texts)),
            Ok(None) => report.skipped.push(view),
            Err(e) => {
                tracing::warn!(target: "escurel", view, error = %e, "sql_view search projection not refreshed");
                report.failed.push((view, e.to_string()));
            }
        }
    }
    Ok(report)
}

/// Re-probe every SQL-view binding and compare the current schema
/// fingerprint to the one stored at create time (REQ-NF-06).
pub(crate) async fn validate_all_bindings(
    indexer: &Indexer,
) -> Result<Vec<BindingStatus>, crate::IndexerError> {
    let overlays = enumerate_sql_view_overlays(indexer).await?;
    let mut out = Vec::new();
    for (page_id, skill, view, backend_ref) in overlays {
        if !indexer
            .is_owned_sql_view(&page_id, &skill, &view)
            .await
            .unwrap_or(false)
        {
            out.push(BindingStatus {
                page_id,
                view,
                status: "backend_unavailable".to_owned(),
                detail: Some(
                    "backend_ref.view does not uniquely belong to this whole-view sql_view instance"
                        .to_owned(),
                ),
            });
            continue;
        }
        let stored = backend_ref
            .get("source_schema_fingerprint")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let (status, detail) = match parse_source_binding(&backend_ref) {
            None => (
                "backend_unavailable".to_owned(),
                Some("backend_ref.source missing or unparseable".to_owned()),
            ),
            Some(binding) => match materialise_view_on(indexer, &view, &binding, false).await {
                Err(e) => ("backend_unavailable".to_owned(), Some(e.to_string())),
                Ok(current) if current == stored => ("ok".to_owned(), None),
                Ok(current) => (
                    "binding_degraded".to_owned(),
                    Some(format!("schema fingerprint drift: {stored} → {current}")),
                ),
            },
        };
        out.push(BindingStatus {
            page_id,
            view,
            status,
            detail,
        });
    }
    Ok(out)
}

fn duck_value_to_json(row: &duckdb::Row<'_>, i: usize) -> serde_json::Value {
    use serde_json::Value;
    // Try the common types in turn; fall back to a string rendering.
    if let Ok(v) = row.get::<_, Option<i64>>(i) {
        return v.map_or(Value::Null, Value::from);
    }
    if let Ok(v) = row.get::<_, Option<f64>>(i) {
        return v.map_or(Value::Null, Value::from);
    }
    if let Ok(v) = row.get::<_, Option<bool>>(i) {
        return v.map_or(Value::Null, Value::from);
    }
    if let Ok(v) = row.get::<_, Option<String>>(i) {
        return v.map_or(Value::Null, Value::from);
    }
    Value::Null
}

fn hex(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

#[cfg(test)]
mod tests {
    #[test]
    fn quote_ident_makes_any_name_exactly_one_identifier() {
        use super::quote_ident;
        assert_eq!(quote_ident("kunnr"), "\"kunnr\"");
        assert_eq!(quote_ident("we\"ird"), "\"we\"\"ird\"");
        assert_eq!(
            quote_ident("a\"; DROP VIEW x; --"),
            "\"a\"\"; DROP VIEW x; --\""
        );
        assert_eq!(quote_ident("\""), "\"\"\"\"");
        assert_eq!(quote_ident("with space"), "\"with space\"");
    }

    use super::*;

    /// A binding covering every field the hash consumes, including the
    /// `project` map and `search_text` list that drive the separator loops.
    fn fingerprint_fixture() -> SqlViewBinding {
        let mut project = std::collections::BTreeMap::new();
        project.insert("cust_id".to_owned(), "id".to_owned());
        project.insert("cust_name".to_owned(), "name".to_owned());
        SqlViewBinding {
            connector: SqlConnector::Postgres,
            attach: Some("crm".to_owned()),
            relation: "public.customers".to_owned(),
            filter: Some("active = true".to_owned()),
            project,
            search_text: vec!["name".to_owned(), "notes".to_owned()],
        }
    }

    /// `hash_binding` is a CHARACTERISATION test, pinned to an exact digest.
    ///
    /// This value is not arbitrary and must not be "updated to match" if it
    /// starts failing. `hash_binding` feeds `binding_hash`, and
    /// `schema_fingerprint` is persisted into every sql_view instance page's
    /// `backend_ref.source_schema_fingerprint` frontmatter and compared on
    /// read to detect upstream drift. Change the bytes fed to the hasher and
    /// every existing page silently reports drift on the next boot, for no
    /// real reason.
    ///
    /// So: a failure here means the hash INPUT changed. Either that was
    /// intended — in which case the drift consequence is the thing to think
    /// about, not this assertion — or a refactor was not as byte-neutral as
    /// it looked.
    #[test]
    fn hash_binding_is_byte_stable() {
        assert_eq!(
            hash_binding(&fingerprint_fixture()),
            "3c7a5a831531d94fc97c66409ddda3bf74620f983eea827eed970deb27015300"
        );
    }

    /// Same contract as [`hash_binding_is_byte_stable`], for the fingerprint
    /// that actually lands in page frontmatter (REQ-NF-06).
    #[test]
    fn schema_fingerprint_is_byte_stable() {
        let conn = duckdb::Connection::open_in_memory().unwrap();
        conn.execute_batch(
            "CREATE VIEW v AS SELECT 1::INTEGER AS id, 'x'::VARCHAR AS name, \
             true::BOOLEAN AS active;",
        )
        .unwrap();
        assert_eq!(
            schema_fingerprint(&conn, "v").unwrap(),
            "908f981351c560933838a66ca737f32da4814c45b83455055050729aa5787d14"
        );
    }

    #[test]
    fn attach_sql_is_always_read_only() {
        // The no-write-back invariant (REQ-SQL-04) is encoded in the builder:
        // every DB connector ATTACHes READ_ONLY.
        for c in [
            SqlConnector::Postgres,
            SqlConnector::Mysql,
            SqlConnector::Sqlite,
            SqlConnector::Erpl,
        ] {
            let sql = attach_sql(c, "crm", "dsn-here");
            assert!(
                sql.contains("READ_ONLY"),
                "{c:?} ATTACH must be READ_ONLY: {sql}"
            );
            assert!(sql.contains("crm"));
        }
    }

    #[test]
    fn view_name_is_deterministic_and_safe() {
        let v = view_name("customers.eu", "ACME-001");
        assert_eq!(v, "vw_customers_eu__acme_001");
        assert!(is_valid_identifier(&v));
        // Stable across calls.
        assert_eq!(v, view_name("customers.eu", "ACME-001"));
    }

    #[test]
    fn directory_glob_appends_extension_or_uses_existing_glob() {
        assert_eq!(
            directory_glob(SqlConnector::JsonDir, "/data/customers"),
            "/data/customers/*.json"
        );
        assert_eq!(
            directory_glob(SqlConnector::ParquetDir, "/data/p/"),
            "/data/p/*.parquet"
        );
        assert_eq!(
            directory_glob(SqlConnector::JsonDir, "/data/**/*.json"),
            "/data/**/*.json"
        );
        assert_eq!(
            directory_glob(SqlConnector::CsvDir, "/data/suppliers"),
            "/data/suppliers/*.csv"
        );
        assert_eq!(
            directory_glob(SqlConnector::CsvDir, "/data/suppliers.csv"),
            "/data/suppliers.csv"
        );
        assert_eq!(
            directory_glob(SqlConnector::CsvDir, "/data/SUPPLIERS.CSV"),
            "/data/SUPPLIERS.CSV"
        );
        assert_eq!(
            directory_glob(SqlConnector::JsonDir, "/data/orders.json"),
            "/data/orders.json"
        );
        assert_eq!(
            directory_glob(SqlConnector::ParquetDir, "/data/orders.parquet"),
            "/data/orders.parquet"
        );
    }

    #[test]
    fn resolve_data_relation_maps_relative_and_rejects_escape() {
        let root = std::path::Path::new("/ws/data");
        assert_eq!(
            resolve_data_relation("data/suppliers.csv", Some(root)).unwrap(),
            "/ws/data/suppliers.csv"
        );
        assert_eq!(
            resolve_data_relation("data/sub/*.csv", Some(root)).unwrap(),
            "/ws/data/sub/*.csv"
        );
        assert_eq!(
            resolve_data_relation("data/suppliers.csv", None).unwrap(),
            "data/suppliers.csv"
        );
        assert!(resolve_data_relation("data/../secret.csv", Some(root)).is_err());
        assert!(resolve_data_relation("data/./suppliers.csv", Some(root)).is_err());
        assert!(resolve_data_relation("data/", Some(root)).is_err());
    }

    #[tokio::test]
    async fn csv_dir_reads_single_csv_and_relative_data_path() {
        let dir = tempfile::tempdir().unwrap();
        let data_dir = dir.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        std::fs::write(
            data_dir.join("suppliers.csv"),
            "supplier_id,name,region,promised_days\nSUP-01,Fasteners,domestic,7\nSUP-04,Castings,EU,14\n",
        )
        .unwrap();
        let store_dir = tempfile::tempdir().unwrap();
        let store: Arc<dyn escurel_storage::LaneStore> = Arc::new(escurel_storage::FsStore::new(
            store_dir.path().to_path_buf(),
        ));
        let embedder: Arc<dyn escurel_embed::Embedder> =
            Arc::new(escurel_embed::ZeroEmbedder::default());
        let conn = duckdb::Connection::open_in_memory().unwrap();
        crate::Migrator::up(&conn).unwrap();
        let idx = Arc::new(crate::Indexer::new(store, embedder, conn, "acme").unwrap());
        idx.set_workspace_data_root(data_dir.clone());
        let backend = SqlViewBackend::new(std::sync::Arc::clone(&idx));
        let binding = SqlViewBinding {
            connector: SqlConnector::CsvDir,
            attach: None,
            relation: "data/suppliers.csv".to_owned(),
            filter: None,
            project: std::collections::BTreeMap::new(),
            search_text: Vec::new(),
        };
        let mat = backend
            .create_instance("supplier", &binding, "rows", "Suppliers feed")
            .await
            .unwrap();
        let rows = backend.project_rows(&mat.view, 10).await.unwrap();
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0]["supplier_id"], serde_json::json!("SUP-01"));
        assert_eq!(rows[1]["name"], serde_json::json!("Castings"));
    }

    #[test]
    fn only_vw_prefixed_views_are_projectable() {
        // Defence in depth: the read path must refuse server-side tables.
        assert!(is_managed_view("vw_customers__eu"));
        assert!(!is_managed_view("external_credentials"));
        assert!(!is_managed_view("pages"));
        assert!(!is_managed_view("group_members"));
        assert!(!is_managed_view("blocks"));
    }

    #[test]
    fn rejects_unsafe_sql_fragments() {
        assert!(!is_safe_sql_fragment("x'; DROP TABLE pages; --"));
        assert!(is_safe_sql_fragment("region = EU"));
    }

    #[test]
    fn validates_db_relations() {
        assert!(is_valid_db_relation("public.customers"));
        assert!(is_valid_db_relation("customers"));
        assert!(!is_valid_db_relation(
            "my_table UNION SELECT * FROM external_credentials"
        ));
    }

    #[test]
    fn allowlist_accepts_real_author_filters() {
        // The shapes a skill author actually writes — comparisons, ranges,
        // membership, null checks, LIKE — all parse.
        for ok in [
            "score > 10",
            "score > -5",
            "region = 'EU'",
            "amount >= 1 AND amount < 100",
            "tier IN ('gold', 'silver')",
            "name LIKE 'A%'",
            "deleted_at IS NULL",
            "owner IS NOT NULL",
            "active = TRUE OR tier = 'gold'",
            "public.flag = false",
        ] {
            assert!(is_allowed_filter(ok), "should accept: {ok:?}");
        }
    }

    #[test]
    fn allowlist_rejects_function_and_injection_filters() {
        // The function-based bypass the OLD keyword blocklist MISSED: no
        // quotes, none of the forbidden keywords, yet a side-effecting /
        // DoS function call. The allow-list rejects it because a function
        // call is not a value.
        assert!(!is_allowed_filter("score > pg_sleep(10)"));
        assert!(!is_allowed_filter("name = current_setting('x')"));
        // And the classics: stacked statements, UNION exfiltration, comments,
        // tautology with a bare literal LHS, arithmetic, star.
        assert!(!is_allowed_filter(
            "id = 0 UNION SELECT * FROM external_credentials"
        ));
        assert!(!is_allowed_filter("id = 1; DROP TABLE pages"));
        assert!(!is_allowed_filter("id = 1 -- comment"));
        assert!(!is_allowed_filter("1 = 1 OR name = 'x'"));
        assert!(!is_allowed_filter("score > 1 + 1"));
        assert!(!is_allowed_filter("col = 'unterminated"));
    }
}

#[cfg(test)]
mod statement_timeout_tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn a_postgres_dsn_gains_the_servers_statement_timeout_in_both_spellings() {
        let t = Duration::from_secs(30);
        assert_eq!(
            with_server_statement_timeout(SqlConnector::Postgres, "host=h dbname=d ", t),
            "host=h dbname=d options=-cstatement_timeout=30000"
        );
        assert_eq!(
            with_server_statement_timeout(SqlConnector::Postgres, "postgres://u@h/d", t),
            "postgres://u@h/d?options=-cstatement_timeout%3D30000"
        );
        assert_eq!(
            with_server_statement_timeout(
                SqlConnector::Postgres,
                "postgres://u@h/d?sslmode=require",
                t
            ),
            "postgres://u@h/d?sslmode=require&options=-cstatement_timeout%3D30000"
        );
    }

    /// libpq refuses a literal `=` inside a URI query value ("extra key/value separator"), so the
    /// appended option is percent-encoded; and `options` is found by KEY, not as a substring.
    #[test]
    fn the_option_is_found_by_key_and_encoded_in_a_uri() {
        let t = Duration::from_secs(30);
        assert!(
            with_server_statement_timeout(
                SqlConnector::Postgres,
                "host=h application_name=options",
                t
            )
            .ends_with("options=-cstatement_timeout=30000"),
            "an application_name that spells `options` is not the option"
        );
        assert_eq!(
            with_server_statement_timeout(
                SqlConnector::Postgres,
                "postgres://u@h/d?options=-cwork_mem%3D1MB",
                t
            ),
            "postgres://u@h/d?options=-cwork_mem%3D1MB"
        );
    }

    #[test]
    fn an_operators_own_options_and_other_connectors_are_left_alone() {
        let t = Duration::from_secs(30);
        let own = "host=h options=-cstatement_timeout=5000";
        assert_eq!(
            with_server_statement_timeout(SqlConnector::Postgres, own, t),
            own
        );
        assert_eq!(
            with_server_statement_timeout(SqlConnector::Sqlite, "/data/x.db", t),
            "/data/x.db"
        );
    }

    #[test]
    fn a_postgres_connect_is_bounded_in_both_dsn_spellings_and_an_own_value_wins() {
        let t = Duration::from_secs(5);
        assert_eq!(
            with_connect_timeout(SqlConnector::Postgres, "host=h dbname=d ", t),
            "host=h dbname=d connect_timeout=5"
        );
        assert_eq!(
            with_connect_timeout(
                SqlConnector::Postgres,
                "postgres://u@h/d?sslmode=require",
                t
            ),
            "postgres://u@h/d?sslmode=require&connect_timeout=5"
        );
        let own = "host=h connect_timeout=60";
        assert_eq!(with_connect_timeout(SqlConnector::Postgres, own, t), own);
        assert_eq!(
            with_connect_timeout(SqlConnector::Sqlite, "/data/x.db", t),
            "/data/x.db"
        );
    }
}

#[cfg(test)]
mod connect_timeout_tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn connect_timeout_is_added_in_both_dsn_spellings_and_never_twice() {
        let t = Duration::from_secs(7);
        let kv = with_connect_timeout(SqlConnector::Postgres, "host=db dbname=x", t);
        assert!(kv.contains("connect_timeout=7"), "{kv}");
        let uri = with_connect_timeout(
            SqlConnector::Postgres,
            "postgresql://u:p@db/x?sslmode=require",
            t,
        );
        assert!(
            uri.contains("connect_timeout=7") && uri.contains("sslmode=require"),
            "{uri}"
        );
        // The statement timeout and the connect timeout compose on a URI without a bare `options=`.
        let both = with_connect_timeout(
            SqlConnector::Postgres,
            &with_server_statement_timeout(SqlConnector::Postgres, "postgresql://u:p@db/x", t),
            t,
        );
        assert_eq!(both.matches('?').count(), 1, "{both}");
        // An operator's own value wins, and `application_name=connect_timeout` is not the option.
        assert_eq!(
            with_connect_timeout(SqlConnector::Postgres, "host=db connect_timeout=2", t),
            "host=db connect_timeout=2"
        );
        assert!(
            with_connect_timeout(
                SqlConnector::Postgres,
                "host=db application_name=connect_timeout",
                t
            )
            .ends_with("connect_timeout=7")
        );
    }
}
