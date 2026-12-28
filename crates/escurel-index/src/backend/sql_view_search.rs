//! The SQL lane's local search projection.
//!
//! `search` matches `q` against the `search_text` columns of every `sql_view`
//! instance. Those columns live in the EXTERNAL source behind the view (in
//! production: parquet on object storage). The lane used to run
//! `SELECT count(*) FROM vw_… WHERE col ILIKE ?` per instance, per query
//! variant, on every search — a full remote scan per view, serialised behind the
//! tenant's one connection. In the lab an unfiltered search took more than 90 s,
//! and every other tool on the tenant queued behind it for those scans.
//!
//! Instead, the distinct search texts of each view (with their row counts) are
//! captured into a LOCAL table when the view is created, rebuilt or refreshed,
//! and the lane reads only that table. The capture runs on a cloned connection —
//! the same database instance, so the same views, attachments and secrets — so
//! the source scan does not hold the shared connection.
//!
//! A projection is a snapshot: a change to the source is visible after the next
//! [`crate::Indexer::refresh_search_projections`] (a re-create, a rebuild, or a
//! writer boot). It is a derived cache, never published to the lake, and keyed by
//! a signature over the binding and the searched columns, so a projection captured
//! for other columns is never read.

use duckdb::Connection;
use sha2::{Digest, Sha256};

use super::sql_view::{is_managed_view, is_valid_identifier, quote_ident};
use crate::{Indexer, IndexerError};

/// Upper bound on the distinct search texts kept per view. Beyond it the
/// projection is partial (logged), so match counts become lower bounds.
pub const MAX_SEARCH_TEXTS: usize = 100_000;

/// What one [`crate::Indexer::refresh_search_projections`] pass did, per view.
/// A failed view keeps its previous projection.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct ProjectionRefresh {
    /// Views whose projection was (re)captured, with the distinct texts kept.
    pub captured: Vec<(String, usize)>,
    /// Views whose capture failed, with the error.
    pub failed: Vec<(String, String)>,
    /// Views with nothing to capture: their skill declares no `search_text`
    /// columns (or no overlay names them). Not searchable by content (#861).
    pub skipped: Vec<String>,
}

/// The skill's `search_text` columns that are safe identifiers (empty when the
/// skill is not a `sql_view` skill or declares none), read from the skill page.
/// The search lane derives the same columns from a `list_skills` row with
/// [`columns_of`]; both go through it, so the signatures agree.
pub(crate) async fn search_columns(indexer: &Indexer, skill: &str) -> Vec<String> {
    indexer
        .skill_backend(skill)
        .await
        .map(|b| columns_of(&b))
        .unwrap_or_default()
}

/// [`search_columns`] from a binding already in hand (a `list_skills` row).
pub(crate) fn columns_of(binding: &super::BackendBinding) -> Vec<String> {
    binding
        .sql_view
        .as_ref()
        .map(|sv| {
            sv.search_text
                .iter()
                .filter(|c| is_valid_identifier(c))
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// The projection key: the overlay's binding hash plus the searched columns.
/// Default budget of one projection capture (#855): a full scan of the source,
/// so generous, but finite: a hung S3 or database read must not pin a worker.
pub const CAPTURE_TIMEOUT: std::time::Duration = std::time::Duration::from_secs(300);

pub(crate) fn signature(binding_hash: &str, cols: &[String]) -> String {
    let mut h = Sha256::new();
    h.update(binding_hash.as_bytes());
    for c in cols {
        h.update(b"\0");
        h.update(c.as_bytes());
    }
    format!("{:x}", h.finalize())
}

/// Capture `view`'s search texts, replacing whatever it held, and return how
/// many distinct texts were kept. On a failure (source unreachable) the
/// previous projection is kept.
///
/// The key is derived HERE, under the view's capture lock, from the overlay's
/// CURRENT binding hash and the skill's CURRENT columns — never from a value
/// the caller read earlier. Captures of one view are serialised, so the last
/// one reflects the latest binding; a refresh that read an overlay before a
/// re-create can no longer publish the old key over the new projection.
/// Different views capture at once (#855); `prune_orphans` excludes them all.
///
/// The scan has a budget ([`Indexer::sql_view_capture_timeout`]): one past it
/// is interrupted, rolled back, and reported, and the previous projection stays.
pub(crate) async fn capture(
    indexer: &Indexer,
    skill: &str,
    view: &str,
) -> Result<Option<usize>, IndexerError> {
    let _all = indexer.projection_lock.read().await;
    let view_lock = indexer.projection_view_lock(view);
    let _serial = view_lock.lock().await;
    let cols = search_columns(indexer, skill).await;
    if cols.is_empty() || !is_managed_view(view) {
        tracing::debug!(target: "escurel", view, "sql_view search projection skipped: no searchable columns");
        return Ok(None);
    }
    let Some(binding_hash) = current_binding_hash(indexer, view).await? else {
        tracing::debug!(target: "escurel", view, "sql_view search projection skipped: no overlay names the view");
        return Ok(None);
    };
    let sig = signature(&binding_hash, &cols);
    let conn = indexer.conn.lock().await.try_clone()?;
    let texts = match indexer.sql_view_capture_timeout() {
        None => super::blocking_section(|| capture_on(&conn, view, &sig, &cols))?,
        Some(budget) => {
            let started = std::time::Instant::now();
            super::rows::with_statement_timeout(&conn, budget, || {
                capture_on(&conn, view, &sig, &cols).map_err(super::SqlViewError::from)
            })
            // `capture_on` fails only with a DuckDB error; anything else is the
            // helper's own timeout verdict.
            .map_err(|e| match e {
                super::SqlViewError::Duckdb(d) if started.elapsed() < budget => {
                    IndexerError::Duckdb(d)
                }
                _ => IndexerError::CaptureTimedOut {
                    view: view.to_owned(),
                    secs: budget.as_secs().max(1),
                },
            })?
        }
    };
    if texts >= MAX_SEARCH_TEXTS {
        tracing::warn!(
            target: "escurel",
            view,
            cap = MAX_SEARCH_TEXTS,
            "sql_view search projection truncated: search match counts are lower bounds"
        );
    }
    Ok(Some(texts))
}

/// The `backend_ref.binding_hash` of the unique owning `sql_view` overlay for `view`.
async fn current_binding_hash(
    indexer: &Indexer,
    view: &str,
) -> Result<Option<String>, IndexerError> {
    let candidates: Vec<(String, String, String)> = {
        let conn = indexer.conn.lock().await;
        let mut stmt = conn.prepare(
            "SELECT page_id, skill, json_extract_string(frontmatter, '$.backend_ref.binding_hash') \
             FROM pages \
             WHERE page_type = 'instance' \
               AND json_extract_string(frontmatter, '$.backend_ref.kind') = 'sql_view' \
               AND json_extract_string(frontmatter, '$.backend_ref.view') = ?",
        )?;
        stmt.query_map([view], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, Option<String>>(2)?.unwrap_or_default(),
            ))
        })?
        .collect::<Result<Vec<_>, _>>()?
    };
    if candidates.len() != 1 {
        return Ok(None);
    }
    let (page_id, skill, binding_hash) = candidates.into_iter().next().unwrap();
    if !indexer.is_owned_sql_view(&page_id, &skill, view).await? {
        return Ok(None);
    }
    Ok(Some(binding_hash))
}

/// Drop the projection of every view no sql_view overlay names any more (an
/// instance deleted by a path that did not prune, or a rebuild that lost it).
pub(crate) async fn prune_orphans(indexer: &Indexer) -> Result<usize, IndexerError> {
    let _all = indexer.projection_lock.write().await;
    let conn = indexer.conn.lock().await;
    Ok(conn.execute(
        "DELETE FROM sql_view_search_text WHERE view NOT IN (\
           SELECT json_extract_string(frontmatter, '$.backend_ref.view') FROM pages \
           WHERE page_type = 'instance' \
             AND json_extract_string(frontmatter, '$.backend_ref.kind') = 'sql_view' \
             AND json_extract_string(frontmatter, '$.backend_ref.view') IS NOT NULL)",
        [],
    )?)
}

fn capture_on(
    conn: &Connection,
    view: &str,
    sig: &str,
    cols: &[String],
) -> Result<usize, duckdb::Error> {
    let text = cols
        .iter()
        .map(|c| format!("CAST({} AS VARCHAR)", quote_ident(c)))
        .collect::<Vec<_>>()
        .join(", ");
    // One row per distinct text, weighted by how many source rows carry it, so the
    // lane's score (rows matched) is unchanged. U+001F keeps columns apart.
    let insert = format!(
        "INSERT INTO sql_view_search_text \
         SELECT ?, ?, text, n FROM (\
           SELECT concat_ws(chr(31), {text}) AS text, count(*) AS n FROM {view} GROUP BY 1\
         ) WHERE text <> '' LIMIT {MAX_SEARCH_TEXTS}"
    );
    conn.execute_batch("BEGIN TRANSACTION")?;
    let r = conn
        .execute("DELETE FROM sql_view_search_text WHERE view = ?", [view])
        .and_then(|_| conn.execute(&insert, [view, sig]));
    match r {
        Ok(n) => conn.execute_batch("COMMIT").map(|()| n),
        Err(e) => {
            let _ = conn.execute_batch("ROLLBACK");
            Err(e)
        }
    }
}

/// Source rows of `view` whose search text contains `pattern` (an ILIKE
/// pattern), read from the local projection only. `0` when none was captured;
/// an error is the caller's to report (it must not read as "no match").
pub(crate) fn match_count(
    conn: &Connection,
    view: &str,
    sig: &str,
    pattern: &str,
) -> Result<i64, duckdb::Error> {
    conn.query_row(
        "SELECT coalesce(sum(n), 0)::BIGINT FROM sql_view_search_text \
         WHERE view = ? AND sig = ? AND text ILIKE ? ESCAPE '\\'",
        [view, sig, pattern],
        |r| r.get(0),
    )
}

#[cfg(test)]
mod tests {
    //! In-crate because the neighbour below must hold `Indexer::conn` itself
    //! (crate-private): that is the contention these tests are about.
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};

    use escurel_embed::{Embedder, ZeroEmbedder};
    use escurel_storage::{FsStore, LaneStore};
    use serde_json::json;

    use crate::backend::{SqlConnector, SqlViewBackend, SqlViewBinding};
    use crate::{AclCaller, Indexer, Migrator};

    const SKILLS: usize = 120;
    const INSTANCES: usize = 12;
    const HITS: usize = 120;
    const HOLD: Duration = Duration::from_millis(25);
    /// Well under one wait per skill / instance / hit (each ≥ `HOLD`), well over
    /// a handful of waits plus the work.
    const BOUND: Duration = Duration::from_millis(800);

    struct Fixture {
        idx: Arc<Indexer>,
        _dirs: Vec<tempfile::TempDir>,
    }

    fn fixture() -> Fixture {
        let store_dir = tempfile::TempDir::new().unwrap();
        let db_dir = tempfile::TempDir::new().unwrap();
        let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
        let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
        let conn = duckdb::Connection::open(db_dir.path().join("escurel.duckdb")).unwrap();
        Migrator::up(&conn).unwrap();
        let idx = Arc::new(Indexer::new(store, embedder, conn, "acme").unwrap());
        Fixture {
            idx,
            _dirs: vec![store_dir, db_dir],
        }
    }

    /// The lab's async runner, modelled: take the connection, hold it for
    /// `HOLD`, release, repeat. Returns once the neighbour has held it once, so
    /// the measured section always starts against a busy connection.
    async fn busy_neighbour(idx: &Arc<Indexer>) -> (Arc<AtomicBool>, tokio::task::JoinHandle<()>) {
        let stop = Arc::new(AtomicBool::new(false));
        let (started_tx, started_rx) = tokio::sync::oneshot::channel();
        let handle = {
            let (idx, stop) = (Arc::clone(idx), Arc::clone(&stop));
            tokio::spawn(async move {
                let mut started = Some(started_tx);
                while !stop.load(Ordering::SeqCst) {
                    let guard = idx.conn.lock().await;
                    if let Some(tx) = started.take() {
                        let _ = tx.send(());
                    }
                    std::thread::sleep(HOLD);
                    drop(guard);
                    tokio::task::yield_now().await;
                }
            })
        };
        started_rx.await.unwrap();
        (stop, handle)
    }

    /// In the lab the async runner keeps the tenant's one connection busy
    /// (`list_events` holds it ~1.4 s per call). A lane that takes the
    /// connection once per skill or per instance queues behind that neighbour
    /// each time, so an unfiltered search over 56 skills waited for minutes. The
    /// lanes must take it a bounded number of times, independent of the number
    /// of skills and instances (per-skill locking needs ≥ `SKILLS` waits, ≥ 3 s).
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_search_lanes_take_the_connection_a_bounded_number_of_times() {
        let f = fixture();
        let idx = &f.idx;
        for i in 0..SKILLS {
            idx.update_page(
                &format!("markdown/skills/s{i}.md"),
                &format!("---\nkind: skill\nid: s{i}\ndescription: x\n---\n# s{i}\n"),
            )
            .await
            .unwrap();
        }
        idx.update_page(
            "markdown/skills/customers.md",
            "---\nkind: skill\nid: customers\ndescription: x\nbackend:\n  kind: sql_view\n  \
             source: { connector: json_dir, relation: /unused }\n  search_text: [title]\n---\n# c\n",
        )
        .await
        .unwrap();
        let data = tempfile::TempDir::new().unwrap();
        std::fs::write(data.path().join("a.json"), br#"{"title":"widget"}"#).unwrap();
        let binding = SqlViewBinding {
            connector: SqlConnector::JsonDir,
            attach: None,
            relation: data.path().to_str().unwrap().to_owned(),
            filter: None,
            project: Default::default(),
            search_text: vec!["title".to_owned()],
        };
        let backend = SqlViewBackend::new(Arc::clone(idx));
        let mut pages = Vec::new();
        for i in 0..INSTANCES {
            let m = backend
                .create_instance("customers", &binding, &format!("eu{i}"), "# eu")
                .await
                .unwrap();
            pages.push(m.page_id);
        }
        let skills = idx.list_skills().await.unwrap();

        let (stop, neighbour) = busy_neighbour(idx).await;
        let t = Instant::now();
        let sql = idx
            .sql_view_search_candidates_with("widget", None, &skills)
            .await
            .unwrap();
        let rows = idx
            .rows_search_candidates_with("widget", None, &skills)
            .await
            .unwrap();
        let elapsed = t.elapsed();
        stop.store(true, Ordering::SeqCst);
        neighbour.await.unwrap();

        let mut found: Vec<String> = sql.into_iter().map(|h| h.page_id).collect();
        found.sort();
        pages.sort();
        assert_eq!(found, pages);
        assert!(rows.is_empty());
        assert!(
            elapsed < BOUND,
            "lanes took {elapsed:?} behind a busy connection \
             ({SKILLS} skills, {INSTANCES} instances, {HOLD:?} holds)"
        );
    }

    /// The same contention on the ACL filter: for a non-admin caller every hit
    /// used to cost three or more acquisitions (the skill's ACL, the tenant
    /// defaults, the caller's groups), per lane, per query variant. Decided
    /// against one `AclContext`, a batch of hits takes a bounded number.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn deciding_many_hits_for_a_non_admin_takes_the_connection_a_bounded_number_of_times() {
        let f = fixture();
        let idx = &f.idx;
        idx.update_page(
            "markdown/skills/note.md",
            "---\nkind: skill\nid: note\ndescription: x\nacl:\n  read: [team]\n---\n# note\n",
        )
        .await
        .unwrap();
        let team = vec!["team".to_owned()];
        let member = AclCaller {
            subject: "u1",
            token_groups: &team,
            ..AclCaller::default()
        };
        let outsider = AclCaller {
            subject: "u2",
            ..AclCaller::default()
        };
        let fm = json!({"id": "n1", "skill": "note"});
        let skills = idx.list_skills().await.unwrap();

        let (stop, neighbour) = busy_neighbour(idx).await;
        let t = Instant::now();
        let ctx = idx.acl_context(&member, &skills).await.unwrap();
        let out = idx.acl_context(&outsider, &skills).await.unwrap();
        for _ in 0..HITS {
            assert!(
                idx.may_read_instance_in(&ctx, &member, "note", &fm)
                    .await
                    .unwrap()
            );
            assert!(
                !idx.may_read_instance_in(&out, &outsider, "note", &fm)
                    .await
                    .unwrap()
            );
        }
        let elapsed = t.elapsed();
        stop.store(true, Ordering::SeqCst);
        neighbour.await.unwrap();

        // Same answers as the one-hit path.
        assert!(idx.may_read_instance(&member, "note", &fm).await.unwrap());
        assert!(!idx.may_read_instance(&outsider, "note", &fm).await.unwrap());
        assert!(
            elapsed < BOUND,
            "{} decisions took {elapsed:?} behind a busy connection ({HOLD:?} holds)",
            2 * HITS
        );
    }

    /// The list tools (`list_instances`, rows, `neighbours`, provenance) filter
    /// a whole page by ACL. Item by item, a non-admin page of N items queued
    /// behind a busy connection ≥ 3·N times (#858). `readable_mask` decides the
    /// page against one `AclContext`, with the same answers as the one-item path.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn filtering_a_page_by_acl_takes_the_connection_a_bounded_number_of_times() {
        let f = fixture();
        let idx = &f.idx;
        idx.update_page(
            "markdown/skills/note.md",
            "---\nkind: skill\nid: note\ndescription: x\nacl:\n  read: [team]\n---\n# note\n",
        )
        .await
        .unwrap();
        idx.update_page(
            "markdown/skills/diary.md",
            "---\nkind: skill\nid: diary\ndescription: x\nvisibility: owner\nowner_field: author\n---\n# diary\n",
        )
        .await
        .unwrap();
        let team = vec!["team".to_owned()];
        let member = AclCaller {
            subject: "u1",
            token_groups: &team,
            ..AclCaller::default()
        };
        let admin = AclCaller {
            subject: "root",
            is_admin: true,
            ..AclCaller::default()
        };
        let mut items: Vec<(String, serde_json::Value)> = Vec::new();
        for i in 0..HITS {
            items.push((
                "note".to_owned(),
                json!({"id": format!("n{i}"), "skill": "note"}),
            ));
            let author = if i % 2 == 0 { "u1" } else { "u2" };
            items.push((
                "diary".to_owned(),
                json!({"id": format!("d{i}"), "skill": "diary", "author": author}),
            ));
        }
        let refs: Vec<(&str, &serde_json::Value)> =
            items.iter().map(|(s, fm)| (s.as_str(), fm)).collect();

        let (stop, neighbour) = busy_neighbour(idx).await;
        let t = Instant::now();
        let mask = idx.readable_mask(&member, &refs).await.unwrap();
        let elapsed = t.elapsed();
        stop.store(true, Ordering::SeqCst);
        neighbour.await.unwrap();

        assert_eq!(mask.len(), refs.len());
        for ((skill, fm), got) in refs.iter().zip(&mask) {
            let want = idx.may_read_instance(&member, skill, fm).await.unwrap();
            assert_eq!(*got, want, "{skill} {fm}");
        }
        assert_eq!(mask.iter().filter(|b| **b).count(), HITS + HITS / 2);
        assert!(
            idx.readable_mask(&admin, &refs)
                .await
                .unwrap()
                .iter()
                .all(|b| *b)
        );
        assert!(
            elapsed < BOUND,
            "a page of {} items took {elapsed:?} behind a busy connection ({HOLD:?} holds)",
            refs.len()
        );
    }

    /// A `customers` sql_view skill with `n` instances over one json file
    /// (`title: widget`); returns each instance's managed view name.
    async fn customers(idx: &Arc<Indexer>, n: usize, data: &tempfile::TempDir) -> Vec<String> {
        idx.update_page(
            "markdown/skills/customers.md",
            "---\nkind: skill\nid: customers\ndescription: x\nbackend:\n  kind: sql_view\n  \
             source: { connector: json_dir, relation: /unused }\n  search_text: [title]\n---\n# c\n",
        )
        .await
        .unwrap();
        std::fs::write(data.path().join("a.json"), br#"{"title":"widget"}"#).unwrap();
        let binding = SqlViewBinding {
            connector: SqlConnector::JsonDir,
            attach: None,
            relation: data.path().to_str().unwrap().to_owned(),
            filter: None,
            project: Default::default(),
            search_text: vec!["title".to_owned()],
        };
        let backend = SqlViewBackend::new(Arc::clone(idx));
        let mut views = Vec::new();
        for i in 0..n {
            let m = backend
                .create_instance("customers", &binding, &format!("c{i}"), "# c")
                .await
                .unwrap();
            let conn = idx.conn.lock().await;
            views.push(
                conn.query_row(
                    "SELECT json_extract_string(frontmatter, '$.backend_ref.view') FROM pages WHERE page_id = ?",
                    [&m.page_id],
                    |r| r.get::<_, String>(0),
                )
                .unwrap(),
            );
        }
        views
    }

    /// Make `view` a source whose capture scan runs for many seconds (a hung S3
    /// or database read, modelled), with the same `title` column.
    async fn make_slow(idx: &Indexer, view: &str) {
        idx.conn
            .lock()
            .await
            .execute_batch(&format!(
                "CREATE OR REPLACE VIEW {view} AS \
                 SELECT CASE WHEN i < 0 THEN 'never' ELSE 'widget' END AS title FROM range(5000000000) t(i)"
            ))
            .unwrap();
    }

    const BUDGET: Duration = Duration::from_millis(600);

    /// A capture has a budget (#855). One that runs past it is interrupted,
    /// reported as failed, and the previous projection stays searchable.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_capture_past_its_budget_is_cut_and_keeps_the_previous_projection() {
        let f = fixture();
        let idx = &f.idx;
        let data = tempfile::TempDir::new().unwrap();
        let views = customers(idx, 1, &data).await;
        assert!(projected_rows(idx, &views[0]).await > 0);
        idx.set_sql_view_capture_timeout(BUDGET);
        make_slow(idx, &views[0]).await;

        let t = Instant::now();
        let report = idx
            .refresh_search_projections_for_skill("customers")
            .await
            .unwrap();
        let took = t.elapsed();
        assert!(
            took < BUDGET * 4,
            "a capture past its {BUDGET:?} budget took {took:?}"
        );
        assert_eq!(report.failed.len(), 1, "{report:?}");
        assert!(
            projected_rows(idx, &views[0]).await > 0,
            "the previous projection was lost"
        );
    }

    /// The boot warm-up captures several views at once (#855): two slow views
    /// cost about one budget, not one each, and a fast view is not held up.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn the_warm_up_captures_views_concurrently() {
        let f = fixture();
        let idx = &f.idx;
        let data = tempfile::TempDir::new().unwrap();
        let views = customers(idx, 3, &data).await;
        idx.set_sql_view_capture_timeout(BUDGET);
        make_slow(idx, &views[0]).await;
        make_slow(idx, &views[1]).await;

        let t = Instant::now();
        let report = idx.refresh_search_projections_concurrent(3).await.unwrap();
        let took = t.elapsed();
        assert_eq!(report.failed.len(), 2, "{report:?}");
        assert_eq!(report.captured.len(), 1, "{report:?}");
        assert!(
            took < BUDGET * 2,
            "two slow views and one fast took {took:?}; serially that is two budgets ({BUDGET:?} each)"
        );
    }

    /// A sql_view instance of `skill` (columns `title`, `note`) over `rows`.
    async fn notes_instance(
        idx: &Arc<Indexer>,
        skill: &str,
        id: &str,
        rows: &[&str],
    ) -> tempfile::TempDir {
        let data = tempfile::TempDir::new().unwrap();
        for (i, r) in rows.iter().enumerate() {
            std::fs::write(data.path().join(format!("{i}.json")), r.as_bytes()).unwrap();
        }
        let binding = SqlViewBinding {
            connector: SqlConnector::JsonDir,
            attach: None,
            relation: data.path().to_str().unwrap().to_owned(),
            filter: None,
            project: Default::default(),
            search_text: vec!["title".to_owned(), "note".to_owned()],
        };
        SqlViewBackend::new(Arc::clone(idx))
            .create_instance(skill, &binding, id, "# n")
            .await
            .unwrap();
        data
    }

    /// #856: `%` and `_` in `q` are literal characters. Since #849 a view's
    /// search columns are matched as ONE text joined by U+001F, so an unescaped
    /// `a%b` also matched a row whose `title` is `a` and `note` is `b`, and `a_b`
    /// matched it too (`_` is any one character, the separator included).
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn like_wildcards_in_the_query_are_literal() {
        let f = fixture();
        let idx = &f.idx;
        idx.update_page(
            "markdown/skills/notes.md",
            "---\nkind: skill\nid: notes\ndescription: x\nbackend:\n  kind: sql_view\n  \
             source: { connector: json_dir, relation: /unused }\n  search_text: [title, note]\n---\n# n\n",
        )
        .await
        .unwrap();
        let _split = notes_instance(idx, "notes", "split", &[r#"{"title":"a","note":"b"}"#]).await;
        let _lit =
            notes_instance(idx, "notes", "literal", &[r#"{"title":"a%b","note":"x"}"#]).await;
        let skills = idx.list_skills().await.unwrap();
        let ids = |hits: Vec<crate::search::SearchHit>| {
            let mut v: Vec<String> = hits.into_iter().map(|h| h.page_id).collect();
            v.sort();
            v
        };
        let pct = idx
            .sql_view_search_candidates_with("a%b", None, &skills)
            .await
            .unwrap();
        assert_eq!(
            ids(pct),
            vec!["markdown/instances/notes/literal.md".to_owned()]
        );
        let und = idx
            .sql_view_search_candidates_with("a_b", None, &skills)
            .await
            .unwrap();
        assert!(und.is_empty(), "`_` matched across columns: {:?}", ids(und));
        // An ordinary query still matches within one column.
        let plain = idx
            .sql_view_search_candidates_with("a", None, &skills)
            .await
            .unwrap();
        assert_eq!(ids(plain).len(), 2);
    }

    /// #861: a view whose skill declares no `search_text` columns is SKIPPED,
    /// not captured: the boot log's `captured=9` once meant nine empty views.
    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn a_view_without_search_columns_is_reported_as_skipped() {
        let f = fixture();
        let idx = &f.idx;
        let data = tempfile::TempDir::new().unwrap();
        let views = customers(idx, 1, &data).await;
        idx.update_page(
            "markdown/skills/plain.md",
            "---\nkind: skill\nid: plain\ndescription: x\nbackend:\n  kind: sql_view\n  \
             source: { connector: json_dir, relation: /unused }\n---\n# p\n",
        )
        .await
        .unwrap();
        let _p = notes_instance(idx, "plain", "all", &[r#"{"title":"t","note":"n"}"#]).await;
        let report = idx.refresh_search_projections().await.unwrap();
        assert_eq!(
            report
                .captured
                .iter()
                .map(|(v, _)| v.clone())
                .collect::<Vec<_>>(),
            views
        );
        assert_eq!(report.skipped.len(), 1, "{report:?}");
        assert!(report.skipped[0].starts_with("vw_plain"), "{report:?}");
    }

    async fn projected_rows(idx: &Indexer, view: &str) -> i64 {
        idx.conn
            .lock()
            .await
            .query_row(
                "SELECT count(*) FROM sql_view_search_text WHERE view = ?",
                [view],
                |r| r.get(0),
            )
            .unwrap()
    }

    /// The projection holds raw source text: it must not outlive the instance
    /// (retracting the instance prunes it), and a refresh drops rows no overlay
    /// names any more.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_projection_does_not_outlive_its_instance() {
        let f = fixture();
        let idx = &f.idx;
        idx.update_page(
            "markdown/skills/customers.md",
            "---\nkind: skill\nid: customers\ndescription: x\nbackend:\n  kind: sql_view\n  \
             source: { connector: json_dir, relation: /unused }\n  search_text: [title]\n---\n# c\n",
        )
        .await
        .unwrap();
        let data = tempfile::TempDir::new().unwrap();
        std::fs::write(data.path().join("a.json"), br#"{"title":"secret widget"}"#).unwrap();
        let binding = SqlViewBinding {
            connector: SqlConnector::JsonDir,
            attach: None,
            relation: data.path().to_str().unwrap().to_owned(),
            filter: None,
            project: Default::default(),
            search_text: vec!["title".to_owned()],
        };
        let m = SqlViewBackend::new(Arc::clone(idx))
            .create_instance("customers", &binding, "eu", "# eu")
            .await
            .unwrap();
        assert_eq!(projected_rows(idx, &m.view).await, 1);

        assert!(idx.delete_page(&m.page_id).await.unwrap());
        assert_eq!(
            projected_rows(idx, &m.view).await,
            0,
            "retracting the instance prunes its projection"
        );

        idx.conn
            .lock()
            .await
            .execute(
                "INSERT INTO sql_view_search_text VALUES ('vw_gone__x', 's', 'stale text', 1)",
                [],
            )
            .unwrap();
        idx.refresh_search_projections().await.unwrap();
        assert_eq!(
            projected_rows(idx, "vw_gone__x").await,
            0,
            "a refresh prunes orphans"
        );
    }
}
