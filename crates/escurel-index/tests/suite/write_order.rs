//! The order inside one page write: parse, validate and embed run BEFORE the
//! lane write, so a failure in any of them leaves the lane and the index
//! exactly as they were.
//!
//! The old order was lane write, embed, index transaction. An embedder that
//! failed after the lane write left the canonical markdown holding the new
//! text while the index (search, `expand`) still served the old one. A retry
//! of the same write then met a hash guard that saw the new bytes and refused,
//! so nothing ever re-indexed the page until a full rebuild.
//!
//! Real DuckDB and a real `FsStore`. The embedder is the only seam: a test
//! embedder that can be switched to fail (the same kind of double as
//! `SlowEmbedder` in `embed_lock.rs`), because making a real embedder fail on
//! demand is not deterministic.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use async_trait::async_trait;
use duckdb::Connection;
use escurel_embed::{EmbedError, Embedder};
use escurel_index::{Indexer, Migrator};
use escurel_storage::{FsStore, Key, LaneStore, StoreError};
use tempfile::TempDir;

const TENANT: &str = "acme";
const DIM: usize = 768;
const SKILL_ID: &str = "markdown/skills/note.md";
const SKILL: &str = "---\nkind: skill\nid: note\ndescription: d\n---\n# note\n";
const PAGE: &str = "markdown/instances/note/n1.md";

fn note(text: &str) -> String {
    format!("---\nkind: instance\nskill: note\nid: n1\n---\n# Note\n{text}\n")
}

/// Answers zero vectors until `fail` is set, then refuses every batch.
struct SwitchableEmbedder {
    fail: AtomicBool,
}

#[async_trait]
impl Embedder for SwitchableEmbedder {
    fn dim(&self) -> usize {
        DIM
    }

    fn model_id(&self) -> String {
        "switchable-test".to_owned()
    }

    async fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, EmbedError> {
        if self.fail.load(Ordering::SeqCst) {
            return Err(EmbedError::Backend("embedding service down".to_owned()));
        }
        Ok((0..texts.len()).map(|_| vec![0.0_f32; DIM]).collect())
    }
}

struct Fixture {
    store: Arc<dyn LaneStore>,
    embedder: Arc<SwitchableEmbedder>,
    indexer: Indexer,
    _store_dir: TempDir,
    _db_dir: TempDir,
}

async fn fixture() -> Fixture {
    let store_dir = TempDir::new().unwrap();
    let db_dir = TempDir::new().unwrap();
    let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
    let embedder = Arc::new(SwitchableEmbedder {
        fail: AtomicBool::new(false),
    });
    let conn = Connection::open(db_dir.path().join("escurel.duckdb")).unwrap();
    Migrator::up(&conn).unwrap();
    let indexer = Indexer::new(
        Arc::clone(&store),
        Arc::clone(&embedder) as Arc<dyn Embedder>,
        conn,
        TENANT,
    )
    .unwrap();
    indexer.update_page(SKILL_ID, SKILL).await.unwrap();
    Fixture {
        store,
        embedder,
        indexer,
        _store_dir: store_dir,
        _db_dir: db_dir,
    }
}

async fn lane_text(store: &Arc<dyn LaneStore>, page_id: &str) -> Option<String> {
    match store
        .read(&Key::new(TENANT, page_id.to_owned()).unwrap())
        .await
    {
        Ok(b) => Some(String::from_utf8(b.to_vec()).unwrap()),
        Err(StoreError::NotFound(_)) => None,
        Err(e) => panic!("lane read: {e}"),
    }
}

#[tokio::test]
async fn an_embedding_failure_on_an_update_leaves_lane_and_index_at_the_old_text() {
    let f = fixture().await;
    let old = note("the accepted text");
    f.indexer.update_page(PAGE, &old).await.unwrap();

    f.embedder.fail.store(true, Ordering::SeqCst);
    let err = f
        .indexer
        .update_page(PAGE, &note("the new text"))
        .await
        .expect_err("the embedder is down, so the write must fail");
    assert!(err.to_string().contains("embedding service down"), "{err}");

    assert_eq!(
        lane_text(&f.store, PAGE).await.as_deref(),
        Some(old.as_str()),
        "the lane must not hold text the index never saw"
    );
    let indexed = f.indexer.expand(PAGE, None, None).await.unwrap().unwrap();
    assert!(
        indexed.body.contains("the accepted text"),
        "the index keeps serving the accepted text: {}",
        indexed.body
    );

    // A retry once the embedder is back writes both, in step.
    f.embedder.fail.store(false, Ordering::SeqCst);
    let new = note("the new text");
    f.indexer.update_page(PAGE, &new).await.unwrap();
    assert_eq!(
        lane_text(&f.store, PAGE).await.as_deref(),
        Some(new.as_str())
    );
    let indexed = f.indexer.expand(PAGE, None, None).await.unwrap().unwrap();
    assert!(indexed.body.contains("the new text"), "{}", indexed.body);
}

#[tokio::test]
async fn an_embedding_failure_on_a_create_leaves_no_lane_file() {
    let f = fixture().await;
    f.embedder.fail.store(true, Ordering::SeqCst);
    f.indexer
        .update_page(PAGE, &note("never landed"))
        .await
        .expect_err("the embedder is down, so the create must fail");

    assert_eq!(
        lane_text(&f.store, PAGE).await,
        None,
        "a failed create must not leave a page in the lane that a rebuild would index"
    );
    assert!(f.indexer.expand(PAGE, None, None).await.unwrap().is_none());
}

#[tokio::test]
async fn content_whose_frontmatter_does_not_parse_never_reaches_the_lane() {
    let f = fixture().await;
    let old = note("the accepted text");
    f.indexer.update_page(PAGE, &old).await.unwrap();

    f.indexer
        .update_page(
            PAGE,
            "---\nkind: instance\nskill: [unclosed\n---\n# broken\n",
        )
        .await
        .expect_err("unparsable frontmatter is refused");
    assert_eq!(
        lane_text(&f.store, PAGE).await.as_deref(),
        Some(old.as_str())
    );
}

/// The repair path the gateway's interrupted-promotion branch relies on: the
/// lane holds bytes the index never saw (the process died between the two),
/// and `reindex_if_stale` brings the index up to the lane without writing the
/// lane again.
#[tokio::test]
async fn reindex_if_stale_indexes_lane_bytes_the_index_never_saw() {
    let f = fixture().await;
    f.indexer
        .update_page(PAGE, &note("the accepted text"))
        .await
        .unwrap();

    // The lane moved without the index: the first half of a write that died.
    let landed = note("landed but never indexed");
    f.store
        .write(
            &Key::new(TENANT, PAGE.to_owned()).unwrap(),
            bytes::Bytes::from(landed.clone()),
        )
        .await
        .unwrap();

    assert!(
        f.indexer.reindex_if_stale(PAGE, None).await.unwrap(),
        "a stale index must be repaired"
    );
    let indexed = f.indexer.expand(PAGE, None, None).await.unwrap().unwrap();
    assert!(
        indexed.body.contains("landed but never indexed"),
        "{}",
        indexed.body
    );

    assert!(
        !f.indexer.reindex_if_stale(PAGE, None).await.unwrap(),
        "an index that already matches the lane is left alone"
    );
    assert!(
        !f.indexer
            .reindex_if_stale("markdown/instances/note/absent.md", None)
            .await
            .unwrap(),
        "no lane page, nothing to index"
    );
}
