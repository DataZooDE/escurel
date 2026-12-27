//! Integration tests for clean FTS-only fallback when `ZeroEmbedder` is active.
//!
//! Real DuckDB + real `FsStore` + realistic German & English documents.

use std::sync::Arc;

use bytes::Bytes;
use duckdb::Connection;
use escurel_embed::{Embedder, HashEmbedder, ReloadableEmbedder, ZeroEmbedder};
use escurel_index::backend::ContextualizeMode;
use escurel_index::{Granularity, IndexStore, Indexer, Migrator, RetrievalMode, SingleFileStore};
use escurel_storage::{FsStore, Key, LaneStore};
use tempfile::TempDir;

const TENANT: &str = "acme";

const SKILL_NOTE: (&str, &str) = (
    "markdown/skills/note.md",
    "---\nkind: skill\nid: note\ndescription: Personal and team notes.\n---\n# note\n",
);

const DOC_HEAT_HIGH: (&str, &str) = (
    "markdown/instances/note/waermepumpe-plan.md",
    "---\nkind: instance\nskill: note\nid: waermepumpe-plan\n---\n# Wärmepumpe Ausbau\n\n\
     Die Wärmepumpe im Hauptgebäude wird gefördert. Wartung der Wärmepumpe im Herbst; \
     Wärmepumpe ersetzt die alte Gasheizung.\n",
);

const DOC_HEAT_LOW: (&str, &str) = (
    "markdown/instances/note/keller-protokoll.md",
    "---\nkind: instance\nskill: note\nid: keller-protokoll\n---\n# Keller Protokoll\n\n\
     Kurze Notiz zur Wärmepumpe und den Zählerständen vom Dienstag.\n",
);

const DOC_ENGLISH_BUDGET: (&str, &str) = (
    "markdown/instances/note/q3-budget.md",
    "---\nkind: instance\nskill: note\nid: q3-budget\n---\n# Q3 Budget Review\n\n\
     Quarterly cloud expenditure and contractor invoices for Munich office.\n",
);

async fn setup_with(embedder: Arc<dyn Embedder>) -> (Indexer, TempDir, TempDir) {
    let store_dir = TempDir::new().expect("store");
    let db_dir = TempDir::new().expect("db");
    let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
    let conn = Connection::open(db_dir.path().join("escurel.duckdb")).expect("open");
    Migrator::up(&conn).expect("up");
    let indexer = Indexer::new(Arc::clone(&store), embedder, conn, TENANT).expect("indexer");

    for (path, body) in [SKILL_NOTE, DOC_HEAT_HIGH, DOC_HEAT_LOW, DOC_ENGLISH_BUDGET] {
        let key = Key::new(TENANT, path.to_owned()).unwrap();
        store
            .write(&key, Bytes::from_static(body.as_bytes()))
            .await
            .unwrap();
        indexer.update_page(path, body).await.unwrap();
    }
    indexer.refresh_fts().await.unwrap();
    (indexer, store_dir, db_dir)
}

#[tokio::test]
async fn zero_embedder_skips_vector_arm_and_avoids_constant_vector_pollution() {
    let (indexer, _s, _d) = setup_with(Arc::new(ZeroEmbedder::default())).await;
    assert_eq!(indexer.retrieval_mode(), RetrievalMode::FtsOnly);
    assert_eq!(indexer.retrieval_mode().as_str(), "fts_only");

    // 1. A term present in NO document must yield zero hits (no constant-vector
    //    nearest-neighbour padding from the vector arm).
    let miss = indexer
        .search_with_mode(
            "nonexistent-quantum-flux-token",
            10,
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
    assert_eq!(miss.retrieval_mode, RetrievalMode::FtsOnly);
    assert_eq!(miss.retrieval_mode.as_str(), "fts_only");
    assert!(
        miss.hits.is_empty(),
        "ZeroEmbedder must skip the vector arm so unmatched queries return empty, got: {:?}",
        miss.hits
    );

    // 2. A German query must return ONLY matching BM25 documents in pure BM25 order,
    //    excluding the unrelated English budget note, with similarity == 0.0.
    let res = indexer
        .search_with_mode(
            "Wärmepumpe",
            10,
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
    assert_eq!(res.retrieval_mode.as_str(), "fts_only");
    let ids: Vec<&str> = res.hits.iter().map(|h| h.page_id.as_str()).collect();
    assert_eq!(
        ids,
        vec![DOC_HEAT_HIGH.0, DOC_HEAT_LOW.0],
        "expected pure BM25 ranking without unrelated docs: {ids:?}"
    );
    assert!(
        res.hits.iter().all(|h| h.similarity == 0.0),
        "FTS-only hits must not fabricate vector similarity: {:?}",
        res.hits
    );
}

#[tokio::test]
async fn hash_embedder_still_runs_hybrid_search_with_vector_similarity() {
    let (indexer, _s, _d) = setup_with(Arc::new(HashEmbedder::default())).await;
    assert_eq!(indexer.retrieval_mode(), RetrievalMode::Hybrid);
    assert_eq!(indexer.retrieval_mode().as_str(), "hybrid");

    let res = indexer
        .search_with_mode(
            "Munich budget",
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
    assert_eq!(res.retrieval_mode, RetrievalMode::Hybrid);
    assert_eq!(res.retrieval_mode.as_str(), "hybrid");
    assert!(!res.hits.is_empty());
    assert!(
        res.hits.iter().any(|h| h.similarity > 0.0),
        "hybrid search with a real embedder must surface positive vector similarity"
    );
}

#[tokio::test]
async fn reloadable_embedder_switches_between_fts_only_and_hybrid() {
    let reloadable = Arc::new(ReloadableEmbedder::degraded(768));
    let embedder: Arc<dyn Embedder> = reloadable.clone();
    let (indexer, _s, _d) = setup_with(embedder).await;

    let degraded = indexer
        .search_with_mode(
            "nonexistent-quantum-flux-token",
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
    assert_eq!(degraded.retrieval_mode.as_str(), "fts_only");
    assert!(degraded.hits.is_empty());

    reloadable.reload(Arc::new(HashEmbedder::default()));
    let upgraded = indexer
        .search_with_mode(
            "Munich",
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
    assert_eq!(upgraded.retrieval_mode.as_str(), "hybrid");
    assert!(!upgraded.hits.is_empty());
}

#[tokio::test]
async fn fresh_single_file_store_open_with_zero_embedder_returns_german_and_english_hits_without_manual_refresh()
 {
    let store_dir = TempDir::new().unwrap();
    let tenant_dir = TempDir::new().unwrap();
    let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));

    for (path, body) in [SKILL_NOTE, DOC_HEAT_HIGH, DOC_ENGLISH_BUDGET] {
        let key = Key::new(TENANT, path.to_owned()).unwrap();
        store
            .write(&key, Bytes::from_static(body.as_bytes()))
            .await
            .unwrap();
    }

    let opened = SingleFileStore {
        tenant_dir: tenant_dir.path().to_path_buf(),
        rebuild_on_boot: false,
        store: Arc::clone(&store),
        embedder: Arc::new(ZeroEmbedder::default()),
        tenant: TENANT.to_owned(),
        contextualize: ContextualizeMode::Off,
        attach_retrieval: None,
        seed_dir: None,
    }
    .open()
    .await
    .expect("fresh SingleFileStore::open succeeds");

    // Reopen with rebuild_on_boot=true (system skills are already in LaneStore, so
    // ensure_system_skills is a no-op; only rebuild_inner runs).
    drop(opened);
    let reopened = SingleFileStore {
        tenant_dir: tenant_dir.path().to_path_buf(),
        rebuild_on_boot: true,
        store,
        embedder: Arc::new(ZeroEmbedder::default()),
        tenant: TENANT.to_owned(),
        contextualize: ContextualizeMode::Off,
        attach_retrieval: None,
        seed_dir: None,
    }
    .open()
    .await
    .expect("rebuild_on_boot SingleFileStore::open succeeds");

    let de = reopened
        .indexer
        .search_with_mode(
            "Wärmepumpe",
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
    assert_eq!(de.retrieval_mode, RetrievalMode::FtsOnly);
    assert!(
        de.hits.iter().any(|h| h.page_id == DOC_HEAT_HIGH.0),
        "German query must immediately find DOC_HEAT_HIGH without manual refresh_fts: {:?}",
        de.hits
    );

    let en = reopened
        .indexer
        .search_with_mode(
            "contractor invoices",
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
    assert_eq!(en.retrieval_mode, RetrievalMode::FtsOnly);
    assert!(
        en.hits.iter().any(|h| h.page_id == DOC_ENGLISH_BUDGET.0),
        "English query must immediately find DOC_ENGLISH_BUDGET without manual refresh_fts: {:?}",
        en.hits
    );
    assert!(
        !reopened.indexer.refresh_fts_if_stale().await.unwrap(),
        "FTS must already be up to date after rebuild_inner"
    );
}
