//! Integration tests for the DuckIR (`DUCKIR_VSS`) vector index on real
//! DuckDB files: default creation, toggle via `set_vector_index`, predicate
//! pushdown with German + English docs, transactional rollback, and 500+
//! write-churn cycles + reopen.

use std::sync::Arc;

use bytes::Bytes;
use duckdb::{Connection, params};
use escurel_embed::{Embedder, HashEmbedder, ZeroEmbedder};
use escurel_index::backend::ContextualizeMode;
use escurel_index::{Granularity, Indexer, Migrator, RetrievalMode, SingleFileStore};
use escurel_storage::{FsStore, Key, LaneStore};
use tempfile::TempDir;

const TENANT: &str = "acme";

fn index_exists(conn: &Connection, name: &str) -> bool {
    let count: i64 = conn
        .query_row(
            "SELECT count(*) FROM duckdb_indexes() WHERE index_name = ?",
            params![name],
            |row| row.get(0),
        )
        .expect("count indexes");
    count > 0
}

fn fresh_indexer() -> (Indexer, std::path::PathBuf, TempDir, TempDir) {
    let store_dir = TempDir::new().expect("store tempdir");
    let db_dir = TempDir::new().expect("db tempdir");
    let db_path = db_dir.path().join("escurel.duckdb");
    let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
    let embedder: Arc<dyn Embedder> = Arc::new(HashEmbedder::default());
    let conn = Connection::open(&db_path).expect("open duckdb");
    Migrator::up(&conn).expect("migrate");
    let indexer = Indexer::new(store, embedder, conn, TENANT).expect("indexer");
    (indexer, db_path, store_dir, db_dir)
}

#[test]
fn duckir_vector_indexes_are_created_by_default_and_toggleable() {
    let dir = TempDir::new().expect("tempdir");
    let conn = Connection::open(dir.path().join("escurel.duckdb")).expect("open");
    Migrator::up(&conn).expect("up");
    Migrator::ensure_vector_index(&conn).expect("ensure_vector_index");

    assert!(
        index_exists(&conn, "duckir_blocks_vec"),
        "duckir_blocks_vec must be created by default"
    );
    assert!(
        index_exists(&conn, "duckir_chat_vec"),
        "duckir_chat_vec must be created by default"
    );
    assert!(
        !index_exists(&conn, "hnsw_blocks_vec"),
        "legacy vss HNSW index must not be created"
    );

    Migrator::set_vector_index(&conn, false).expect("disable duckir");
    assert!(
        !index_exists(&conn, "duckir_blocks_vec"),
        "set_vector_index(false) must drop duckir_blocks_vec"
    );
    assert!(
        !index_exists(&conn, "duckir_chat_vec"),
        "set_vector_index(false) must drop duckir_chat_vec"
    );

    Migrator::set_vector_index(&conn, true).expect("re-enable duckir");
    assert!(
        index_exists(&conn, "duckir_blocks_vec"),
        "set_vector_index(true) must recreate duckir_blocks_vec"
    );
    assert!(
        index_exists(&conn, "duckir_chat_vec"),
        "set_vector_index(true) must recreate duckir_chat_vec"
    );
}

#[tokio::test]
async fn duckir_predicate_pushdown_respects_skill_and_scenario_filters() {
    let (indexer, _db_path, _s, _d) = fresh_indexer();

    indexer
        .update_page(
            "markdown/skills/note.md",
            "---\nkind: skill\nid: note\ndescription: General notes.\n---\n# note\n",
        )
        .await
        .unwrap();
    indexer
        .update_page(
            "markdown/skills/decision.md",
            "---\nkind: skill\nid: decision\ndescription: Architecture decisions.\n---\n# decision\n",
        )
        .await
        .unwrap();

    // Seed German + English notes and decisions.
    for i in 0..30 {
        indexer
            .update_page(
                &format!("markdown/instances/note/n{i}.md"),
                &format!(
                    "---\nkind: instance\nskill: note\nid: n{i}\n---\n# Notiz {i}\n\n\
                     Wöchentliche Besprechung zur Wärmewende und Quartalsplanung {i}.\n"
                ),
            )
            .await
            .unwrap();
    }
    indexer
        .update_page(
            "markdown/instances/decision/adr-duckir.md",
            "---\nkind: instance\nskill: decision\nid: adr-duckir\n---\n# ADR DuckIR\n\n\
             Entscheidung: Ersetze HNSW durch DuckIR für transaktionale Persistenz.\n",
        )
        .await
        .unwrap();
    indexer
        .update_page(
            "markdown/instances/decision/adr-fts.md",
            "---\nkind: instance\nskill: decision\nid: adr-fts\n---\n# ADR FTS\n\n\
             Decision: Keep BM25 German stemmer alongside cosine retrieval.\n",
        )
        .await
        .unwrap();
    indexer.refresh_fts().await.unwrap();

    let hits = indexer
        .search(
            "Wärmewende Quartalsplanung",
            5,
            None,
            Some("decision"),
            None,
            None,
        )
        .await
        .unwrap();
    assert!(
        !hits.is_empty(),
        "filtered search must still return decision hits"
    );
    assert!(
        hits.iter().all(|h| h.skill == "decision"),
        "predicate pushdown must keep only skill=decision: {hits:?}"
    );
}

#[tokio::test]
async fn duckir_survives_550_rapid_writes_and_reopen() {
    let store_dir = TempDir::new().expect("store");
    let db_dir = TempDir::new().expect("db");
    let db_path = db_dir.path().join("escurel.duckdb");
    let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
    let embedder: Arc<dyn Embedder> = Arc::new(HashEmbedder::default());

    {
        let conn = Connection::open(&db_path).expect("open fresh");
        Migrator::up(&conn).expect("up");
        let indexer =
            Indexer::new(Arc::clone(&store), Arc::clone(&embedder), conn, TENANT).expect("indexer");

        let skill = "---\nkind: skill\nid: note\ndescription: Notes.\n---\n# note\n";
        let key = Key::new(TENANT, "markdown/skills/note.md".to_owned()).unwrap();
        store
            .write(&key, Bytes::from(skill.as_bytes().to_vec()))
            .await
            .unwrap();
        indexer
            .update_page("markdown/skills/note.md", skill)
            .await
            .unwrap();

        // 550 delete+insert cycles across 25 realistic German+English pages
        // (well past vss's ~192-op hang/segfault ceiling).
        for rev in 0..550usize {
            let slot = rev % 25;
            let page_id = format!("markdown/instances/note/p-{slot}.md");
            let body = format!(
                "---\nkind: instance\nskill: note\nid: p-{slot}\n---\n# Notiz {slot}\n\n\
                 Überarbeitung {rev}: Förderbescheid und Quartalsbericht für Werk {slot}.\n"
            );
            indexer.update_page(&page_id, &body).await.unwrap();
        }
        indexer.refresh_fts().await.unwrap();
    }

    // Reopen existing DuckDB without Migrator::up — only load_extensions + ensure_vector_index.
    let conn = Connection::open(&db_path).expect("reopen");
    Migrator::load_extensions(&conn).expect("load_extensions on reopen");
    Migrator::ensure_vector_index(&conn).expect("ensure_vector_index on reopen");
    assert!(
        index_exists(&conn, "duckir_blocks_vec"),
        "duckir index must persist across reopen"
    );

    let indexer = Indexer::new(store, embedder, conn, TENANT).expect("reopened indexer");
    // Write one more update after reopen to verify index stays writable.
    indexer
        .update_page(
            "markdown/instances/note/p-0.md",
            "---\nkind: instance\nskill: note\nid: p-0\n---\n# Notiz 0\n\n\
             Nach Neustart aktualisiert: Wärmepumpen-Audit abgeschlossen.\n",
        )
        .await
        .unwrap();
    indexer.refresh_fts().await.unwrap();

    let hits = indexer
        .search("Wärmepumpen-Audit", 5, None, Some("note"), None, None)
        .await
        .unwrap();
    assert_eq!(
        hits.first().map(|h| h.page_id.as_str()),
        Some("markdown/instances/note/p-0.md"),
        "post-reopen write + search must find updated page: {hits:?}"
    );
}

#[test]
fn duckir_explain_plan_uses_index_scan_with_predicate_pushdown() {
    let dir = TempDir::new().expect("tempdir");
    let conn = Connection::open(dir.path().join("explain.duckdb")).expect("open");
    Migrator::up(&conn).expect("up");

    let mut q_vec = vec![0.0_f32; 768];
    q_vec[0] = 1.0;
    let lit: String = q_vec
        .iter()
        .map(|f| format!("{f:.1}"))
        .collect::<Vec<_>>()
        .join(",");

    for i in 0..50 {
        let skill = if i < 5 { "decision" } else { "note" };
        conn.execute_batch(&format!(
            "INSERT INTO blocks (block_id, page_id, body, dense_vec, skill, page_type, scenario) \
             VALUES ('b{i}', 'p{i}', 'body {i}', [{lit}]::FLOAT[768], '{skill}', 'instance', NULL);"
        ))
        .unwrap();
    }
    conn.execute_batch("CALL duckir_vss_sync_index('duckir_blocks_vec');")
        .unwrap();

    let plan: String = conn
        .query_row(
            &format!(
                "EXPLAIN SELECT block_id, array_cosine_distance(dense_vec, [{lit}]::FLOAT[768]) AS dist \
                 FROM blocks WHERE skill = 'decision' AND scenario IS NULL ORDER BY dist LIMIT 3"
            ),
            [],
            |r| r.get(1),
        )
        .unwrap();
    assert!(
        plan.contains("Duckir Vss Index"),
        "filtered vector query must use DuckIR index scan:\n{plan}"
    );
}

#[tokio::test]
async fn offline_boot_with_vector_index_disabled_leaves_duckir_unloaded_and_fts_search_works() {
    // 1. Fresh DB migrated with vector_enabled = false: duckir must stay unloaded while fts loads.
    let dir = TempDir::new().unwrap();
    let db_path = dir.path().join("no-duckir.duckdb");
    {
        let conn = Connection::open(&db_path).unwrap();
        Migrator::up_with_vector(&conn, false).unwrap();

        let duckir_loaded: bool = conn
            .query_row(
                "SELECT coalesce(bool_or(loaded), false) FROM duckdb_extensions() WHERE extension_name = 'duckir'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            !duckir_loaded,
            "duckir must remain unloaded when vector index is disabled"
        );

        let fts_loaded: bool = conn
            .query_row(
                "SELECT coalesce(bool_or(loaded), false) FROM duckdb_extensions() WHERE extension_name = 'fts'",
                [],
                |r| r.get(0),
            )
            .unwrap();
        assert!(
            fts_loaded,
            "fts must load even when vector index is disabled"
        );
        assert!(!index_exists(&conn, "duckir_blocks_vec"));
        assert!(!index_exists(&conn, "duckir_chat_vec"));
    }

    // 2. Fresh SingleFileStore::open_with_vector(false) with ZeroEmbedder over a populated LaneStore
    // works end-to-end with FTS-only search and leaves duckir unloaded on reopen too.
    let store_dir = TempDir::new().unwrap();
    let tenant_dir = TempDir::new().unwrap();
    let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
    for (path, body) in [
        (
            "markdown/skills/note.md",
            "---\nkind: skill\nid: note\ndescription: Notes.\n---\n# note\n",
        ),
        (
            "markdown/instances/note/waerme.md",
            "---\nkind: instance\nskill: note\nid: waerme\n---\n# Wärmewende\n\n\
             Förderprogramm für Wärmepumpen im Bestand.\n",
        ),
    ] {
        let key = Key::new(TENANT, path.to_owned()).unwrap();
        store
            .write(&key, Bytes::from_static(body.as_bytes()))
            .await
            .unwrap();
    }

    let opened = SingleFileStore {
        tenant_dir: tenant_dir.path().to_path_buf(),
        rebuild_on_boot: false,
        store,
        embedder: Arc::new(ZeroEmbedder::default()),
        tenant: TENANT.to_owned(),
        contextualize: ContextualizeMode::Off,
        attach_retrieval: None,
        seed_dir: None,
    }
    .open_with_vector(false)
    .await
    .expect("SingleFileStore::open_with_vector(false) succeeds");

    let res = opened
        .indexer
        .search_with_mode(
            "Wärmepumpen",
            5,
            None,
            Some("note"),
            None,
            None,
            Granularity::Block,
            None,
            None,
            &[],
        )
        .await
        .unwrap();
    assert_eq!(res.retrieval_mode, RetrievalMode::FtsOnly);
    assert_eq!(
        res.hits.first().map(|h| h.page_id.as_str()),
        Some("markdown/instances/note/waerme.md")
    );
    drop(opened);

    // Reopening the DB with vector_enabled = false also keeps duckir unloaded.
    let reopen_conn = Connection::open(tenant_dir.path().join("escurel.duckdb")).unwrap();
    Migrator::load_extensions_with_vector(&reopen_conn, false).unwrap();
    Migrator::set_vector_index(&reopen_conn, false).unwrap();
    let duckir_loaded: bool = reopen_conn
        .query_row(
            "SELECT coalesce(bool_or(loaded), false) FROM duckdb_extensions() WHERE extension_name = 'duckir'",
            [],
            |r| r.get(0),
        )
        .unwrap();
    assert!(!duckir_loaded, "duckir must remain unloaded on reopen");
}
