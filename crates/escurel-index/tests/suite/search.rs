//! Integration tests for `Indexer::search` (vss + fts + RRF).
//!
//! Real DuckDB + real FsStore + `HashEmbedder` so the vector
//! side has deterministic, well-separated unit vectors per
//! distinct block body. Tests assert ranking and filter behaviour
//! at the API level; the ADR-0001 retrieval-quality gate (real
//! nDCG against a real model) is a separate exercise that
//! follows M2.2.

use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use duckdb::Connection;
use escurel_embed::{EmbedError, Embedder, HashEmbedder};
use escurel_index::{Granularity, Indexer, Migrator, RetrievalMode};
use escurel_md::PageKind;
use escurel_storage::{FsStore, Key, LaneStore};
use tempfile::TempDir;

const TENANT: &str = "acme";

const SKILL_CUSTOMER: (&str, &str) = (
    "markdown/skills/customer.md",
    "---\n\
     kind: skill\n\
     id: customer\n\
     description: A buying entity.\n\
     ---\n\
     # customer\n\
     \n\
     A customer is the unit of revenue.\n",
);

const ACME: (&str, &str) = (
    "markdown/instances/customer/acme-corp.md",
    "---\n\
     kind: instance\n\
     skill: customer\n\
     id: acme-corp\n\
     ---\n\
     # Acme Corp\n\
     \n\
     Industrial manufacturing conglomerate headquartered in Stuttgart.\n",
);

const GLOBEX: (&str, &str) = (
    "markdown/instances/customer/globex-llc.md",
    "---\n\
     kind: instance\n\
     skill: customer\n\
     id: globex-llc\n\
     ---\n\
     # Globex LLC\n\
     \n\
     Stuttgart-based fintech focused on payment infrastructure.\n",
);

const MEETING: (&str, &str) = (
    "markdown/instances/meeting/2026-04-12-acme-qbr.md",
    "---\n\
     kind: instance\n\
     skill: meeting\n\
     id: 2026-04-12-acme-qbr\n\
     at: 2026-04-12T10:00:00+02:00\n\
     ---\n\
     # Acme QBR\n\
     \n\
     Quarterly business review with Acme; renewal trajectory looks healthy.\n",
);

struct Harness {
    store: Arc<dyn LaneStore>,
    indexer: Indexer,
    _store_dir: TempDir,
    _db_dir: TempDir,
}

fn fresh_harness() -> Harness {
    let store_dir = TempDir::new().unwrap();
    let db_dir = TempDir::new().unwrap();
    let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
    let embedder: Arc<dyn Embedder> = Arc::new(HashEmbedder::default());
    let conn = Connection::open(db_dir.path().join("escurel.duckdb")).unwrap();
    Migrator::up(&conn).unwrap();
    let indexer = Indexer::new(Arc::clone(&store), embedder, conn, TENANT).unwrap();
    Harness {
        store,
        indexer,
        _store_dir: store_dir,
        _db_dir: db_dir,
    }
}

async fn seed(h: &Harness, pages: &[(&str, &'static str)]) {
    for (path, body) in pages {
        let key = Key::new(TENANT, path.to_owned()).unwrap();
        h.store
            .write(&key, Bytes::from_static(body.as_bytes()))
            .await
            .unwrap();
        h.indexer.update_page(path, body).await.unwrap();
    }
    // FTS needs an explicit rebuild after bulk inserts; the
    // extension has no incremental refresh.
    h.indexer.refresh_fts().await.unwrap();
}

#[tokio::test]
async fn search_with_k_zero_returns_empty() {
    let h = fresh_harness();
    seed(&h, &[SKILL_CUSTOMER, ACME]).await;
    let hits = h
        .indexer
        .search("anything", 0, None, None, None, None)
        .await
        .unwrap();
    assert!(hits.is_empty());
}

#[tokio::test]
async fn search_on_empty_index_returns_empty() {
    let h = fresh_harness();
    // No seed, but FTS index still needs a rebuild after migrate
    // because the migration's create_fts_index was over an empty
    // table.
    h.indexer.refresh_fts().await.unwrap();
    let hits = h
        .indexer
        .search("acme", 10, None, None, None, None)
        .await
        .unwrap();
    assert!(hits.is_empty());
}

#[tokio::test]
async fn search_returns_top_k_blocks_with_metadata() {
    let h = fresh_harness();
    seed(&h, &[SKILL_CUSTOMER, ACME, GLOBEX, MEETING]).await;

    let hits = h
        .indexer
        .search("Acme", 3, None, None, None, None)
        .await
        .unwrap();
    assert!(!hits.is_empty(), "search must return at least one hit");
    assert!(hits.len() <= 3, "must respect k = 3");

    // Every hit must carry full metadata.
    for h in &hits {
        assert!(!h.page_id.is_empty());
        assert!(!h.skill.is_empty());
        assert!(h.score > 0.0, "RRF score must be positive");
        assert!(!h.snippet.is_empty());
    }
}

#[tokio::test]
async fn search_fts_ranks_keyword_match_above_unrelated() {
    let h = fresh_harness();
    seed(&h, &[SKILL_CUSTOMER, ACME, GLOBEX, MEETING]).await;

    // "manufacturing" is in Acme only; with both vector and FTS
    // contributing, Acme should land in the top-2.
    let hits = h
        .indexer
        .search("manufacturing", 4, None, None, None, None)
        .await
        .unwrap();
    let top_pages: Vec<_> = hits.iter().map(|h| h.page_id.as_str()).collect();
    assert!(
        top_pages.contains(&ACME.0),
        "Acme (only block containing 'manufacturing') must rank in top-4: {top_pages:?}",
    );
}

#[tokio::test]
async fn search_filters_by_page_kind() {
    let h = fresh_harness();
    seed(&h, &[SKILL_CUSTOMER, ACME, GLOBEX, MEETING]).await;

    let only_skills = h
        .indexer
        .search("customer", 10, Some(PageKind::Skill), None, None, None)
        .await
        .unwrap();
    for hit in &only_skills {
        assert_eq!(hit.page_kind, PageKind::Skill);
    }

    let only_instances = h
        .indexer
        .search("customer", 10, Some(PageKind::Instance), None, None, None)
        .await
        .unwrap();
    for hit in &only_instances {
        assert_eq!(hit.page_kind, PageKind::Instance);
    }

    // And the two together cover what the unfiltered call returns.
    let unfiltered = h
        .indexer
        .search("customer", 10, None, None, None, None)
        .await
        .unwrap();
    let unfiltered_pages: std::collections::HashSet<_> =
        unfiltered.iter().map(|h| h.page_id.clone()).collect();
    let union_pages: std::collections::HashSet<_> = only_skills
        .iter()
        .chain(&only_instances)
        .map(|h| h.page_id.clone())
        .collect();
    assert_eq!(
        unfiltered_pages, union_pages,
        "skill-filter ∪ instance-filter must equal the unfiltered set",
    );
}

#[tokio::test]
async fn search_filters_by_skill() {
    let h = fresh_harness();
    seed(&h, &[SKILL_CUSTOMER, ACME, GLOBEX, MEETING]).await;

    let only_meetings = h
        .indexer
        .search("Acme", 10, None, Some("meeting"), None, None)
        .await
        .unwrap();
    for hit in &only_meetings {
        assert_eq!(hit.skill, "meeting");
    }
    // The QBR is the only meeting block; it should be present.
    assert!(only_meetings.iter().any(|h| h.page_id == MEETING.0));
}

#[tokio::test]
async fn search_hits_carry_frontmatter_excerpt() {
    let h = fresh_harness();
    seed(&h, &[SKILL_CUSTOMER, ACME]).await;
    let hits = h
        .indexer
        .search("Acme", 5, None, None, None, None)
        .await
        .unwrap();
    let acme_hit = hits
        .iter()
        .find(|h| h.page_id == ACME.0)
        .expect("acme must appear");
    assert_eq!(
        acme_hit
            .frontmatter_excerpt
            .get("id")
            .and_then(|v| v.as_str()),
        Some("acme-corp"),
    );
    assert_eq!(acme_hit.slug.as_deref(), Some("acme-corp"));
}

#[tokio::test]
async fn search_bulk_hydration_preserves_rank_order_and_fields() {
    // Pins the bulk-hydrate-then-assemble-in-rank-order path: a query
    // returning multiple hits must surface the same page_ids in the
    // same (descending-score) order, with every field populated, as
    // the prior per-candidate hydration did.
    let h = fresh_harness();
    seed(&h, &[SKILL_CUSTOMER, ACME, GLOBEX, MEETING]).await;

    let hits = h
        .indexer
        .search("Stuttgart customer", 4, None, None, None, None)
        .await
        .unwrap();

    assert!(hits.len() >= 2, "expected multiple hits: {hits:?}");

    // Order matches descending score (assembly walks ranked order).
    for w in hits.windows(2) {
        assert!(
            w[0].score >= w[1].score,
            "rank order must be score-descending: {} then {}",
            w[0].score,
            w[1].score,
        );
    }

    // Both Stuttgart instances are present.
    let page_ids: std::collections::HashSet<&str> =
        hits.iter().map(|h| h.page_id.as_str()).collect();
    assert!(page_ids.contains(ACME.0), "{page_ids:?}");
    assert!(page_ids.contains(GLOBEX.0), "{page_ids:?}");

    // Every hydrated field is populated exactly as before.
    for hit in &hits {
        assert!(!hit.page_id.is_empty());
        assert!(!hit.skill.is_empty());
        assert!(hit.slug.is_some(), "slug must hydrate: {hit:?}");
        assert!(!hit.snippet.is_empty());
        assert!(hit.score > 0.0);
        assert!(hit.frontmatter_excerpt.is_object());
    }
}

#[tokio::test]
async fn search_scores_are_monotonic_decreasing() {
    let h = fresh_harness();
    seed(&h, &[SKILL_CUSTOMER, ACME, GLOBEX, MEETING]).await;
    let hits = h
        .indexer
        .search("Stuttgart", 4, None, None, None, None)
        .await
        .unwrap();
    for w in hits.windows(2) {
        assert!(
            w[0].score >= w[1].score,
            "scores must be non-increasing: {} then {}",
            w[0].score,
            w[1].score,
        );
    }
}

// A German instance whose distinctive terms are an umlaut word ("Wärmewende")
// and an inflected one ("Förderungen", plural). Drives the German-FTS tests.
const FOERDER: (&str, &str) = (
    "markdown/instances/customer/foerderprogramm.md",
    "---\n\
     kind: instance\n\
     skill: customer\n\
     id: foerderprogramm\n\
     ---\n\
     # Förderprogramm\n\
     \n\
     Die Wärmewende erhält mehrere Förderungen vom Land Baden-Württemberg.\n",
);

#[tokio::test]
async fn page_scoped_search_is_confined_to_one_page() {
    let h = fresh_harness();
    seed(&h, &[SKILL_CUSTOMER, ACME, GLOBEX, MEETING]).await;

    // "Stuttgart" is in BOTH Acme and Globex. Scoped to Globex, the result set
    // must contain ONLY Globex's block — the relevance heatmap scores one chosen
    // document and never leaks other pages.
    let scoped = h
        .indexer
        .search_with(
            "Stuttgart",
            20,
            None,
            None,
            None,
            None,
            Granularity::Block,
            None,
            Some(GLOBEX.0),
            &[],
        )
        .await
        .unwrap();
    assert!(
        !scoped.is_empty(),
        "page-scoped search returns the page's blocks"
    );
    assert!(
        scoped.iter().all(|x| x.page_id == GLOBEX.0),
        "scoped search must not leak other pages: {:?}",
        scoped.iter().map(|x| x.page_id.clone()).collect::<Vec<_>>()
    );

    // And it returns the chosen page's blocks EVEN when another page is the
    // better global match ("manufacturing" is Acme-only) — the heatmap needs
    // every block of the page scored regardless of global ranking (guards the
    // page-scoped brute-force / floor bypass).
    let off_global = h
        .indexer
        .search_with(
            "manufacturing",
            20,
            None,
            None,
            None,
            None,
            Granularity::Block,
            None,
            Some(GLOBEX.0),
            &[],
        )
        .await
        .unwrap();
    assert!(
        !off_global.is_empty() && off_global.iter().all(|x| x.page_id == GLOBEX.0),
        "page-scoped search returns the chosen page regardless of global ranking: {:?}",
        off_global
            .iter()
            .map(|x| x.page_id.clone())
            .collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn german_fts_stems_inflections_and_keeps_umlauts() {
    let h = fresh_harness();
    seed(&h, &[SKILL_CUSTOMER, FOERDER, ACME, GLOBEX]).await;

    // The German config must (a) stem inflections — the singular query
    // "Förderung" finds the plural "Förderungen" (porter/English would not) —
    // and (b) keep umlauts — "Wärmewende" tokenises intact (the old `[^a-z]`
    // ignore deleted ä/ö/ü). The umlaut word is unique to FOERDER, so an FTS
    // hit ranks it first; a mangled tokenizer would not.
    for q in ["Förderung", "Wärmewende"] {
        let hits = h
            .indexer
            .search(q, 5, None, None, None, None)
            .await
            .unwrap();
        assert_eq!(
            hits.first().map(|x| x.page_id.as_str()),
            Some(FOERDER.0),
            "German FTS must rank the Förder/Wärme document first for {q:?}: {:?}",
            hits.iter().map(|x| x.page_id.clone()).collect::<Vec<_>>()
        );
    }
}

struct FailingQueryEmbedder;

#[async_trait]
impl Embedder for FailingQueryEmbedder {
    fn dim(&self) -> usize {
        768
    }

    fn model_id(&self) -> String {
        "failing-query-test".to_owned()
    }

    async fn embed(&self, _texts: &[&str]) -> Result<Vec<Vec<f32>>, EmbedError> {
        Err(EmbedError::Backend("upstream 503 unavailable".to_owned()))
    }
}

#[tokio::test]
async fn search_degrades_to_fts_only_when_query_embed_fails() {
    let store_dir = TempDir::new().unwrap();
    let db_dir = TempDir::new().unwrap();
    let db_path = db_dir.path().join("escurel.duckdb");
    let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));

    {
        let conn = Connection::open(&db_path).unwrap();
        Migrator::up(&conn).unwrap();
        let ix = Indexer::new(
            Arc::clone(&store),
            Arc::new(HashEmbedder::default()),
            conn,
            TENANT,
        )
        .unwrap();
        for (path, body) in [SKILL_CUSTOMER, FOERDER, ACME] {
            let key = Key::new(TENANT, path.to_owned()).unwrap();
            store
                .write(&key, Bytes::from_static(body.as_bytes()))
                .await
                .unwrap();
            ix.update_page(path, body).await.unwrap();
        }
        ix.refresh_fts().await.unwrap();
    }

    let conn = Connection::open(&db_path).unwrap();
    Migrator::load_extensions(&conn).unwrap();
    let ix = Indexer::new(store, Arc::new(FailingQueryEmbedder), conn, TENANT).unwrap();

    let res = ix
        .search_with_mode(
            "Wärmewende",
            5,
            None,
            None,
            None,
            None,
            Granularity::Block,
            None,
            None,
            &[],
        )
        .await
        .expect("query embed failure must degrade to FTS-only rather than aborting search");
    assert_eq!(res.retrieval_mode, RetrievalMode::FtsOnly);
    assert_eq!(
        res.hits.first().map(|h| h.page_id.as_str()),
        Some(FOERDER.0)
    );
}
