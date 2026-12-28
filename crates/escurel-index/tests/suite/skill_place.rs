//! Which skill page speaks for an id on the base timeline, and where the rule for a second
//! declaration is checked: at the commit, under the write lock.
//!
//! Real DuckDB and file store. The embedder only waits, so that two writers overlap.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use duckdb::Connection;
use escurel_embed::{EmbedError, Embedder};
use escurel_index::{Indexer, IndexerError, Migrator};
use escurel_storage::{FsStore, Key, LaneStore};
use tempfile::TempDir;

const TENANT: &str = "acme";

struct SlowEmbedder;

#[async_trait]
impl Embedder for SlowEmbedder {
    fn dim(&self) -> usize {
        768
    }

    fn model_id(&self) -> String {
        "slow-test".to_owned()
    }

    async fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, EmbedError> {
        tokio::time::sleep(Duration::from_millis(100)).await;
        Ok((0..texts.len()).map(|_| vec![0.0_f32; 768]).collect())
    }
}

struct Harness {
    store: Arc<dyn LaneStore>,
    indexer: Indexer,
    _dirs: (TempDir, TempDir),
}

fn fresh() -> Harness {
    let store_dir = TempDir::new().unwrap();
    let db_dir = TempDir::new().unwrap();
    let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
    let conn = Connection::open(db_dir.path().join("escurel.duckdb")).unwrap();
    Migrator::up(&conn).unwrap();
    let indexer = Indexer::new(Arc::clone(&store), Arc::new(SlowEmbedder), conn, TENANT).unwrap();
    Harness {
        store,
        indexer,
        _dirs: (store_dir, db_dir),
    }
}

fn skill(id: &str, description: &str) -> String {
    format!("---\nkind: skill\nid: {id}\ndescription: {description}\n---\n# {id}\n")
}

async fn in_lane(h: &Harness, page_id: &str) -> bool {
    let key = Key::new(TENANT, page_id.to_owned()).unwrap();
    h.store.read(&key).await.is_ok()
}

#[track_caller]
fn assert_refused<T: std::fmt::Debug>(r: Result<T, IndexerError>) -> String {
    match r {
        Err(IndexerError::SkillDefinedElsewhere { reason }) => reason,
        other => panic!("must be refused as a second declaration: {other:?}"),
    }
}

const A: &str = "markdown/notes/a.md";
const B: &str = "markdown/notes/b.md";
const OWN: &str = "markdown/skills/x.md";

#[tokio::test]
async fn of_two_writers_of_one_new_id_one_is_refused() {
    let h = fresh();
    let (one, two) = (skill("x", "one"), skill("x", "two"));
    let (a, b) = tokio::join!(
        h.indexer.update_page(A, &one),
        h.indexer.update_page(B, &two)
    );
    assert!(a.is_ok() != b.is_ok(), "{a:?} / {b:?}");
}

#[tokio::test]
async fn a_prepared_write_is_judged_again_when_it_is_applied() {
    let h = fresh();
    let prepared = h
        .indexer
        .prepare_page(A, &skill("x", "note"))
        .await
        .unwrap();
    h.indexer
        .update_page(OWN, &skill("x", "own"))
        .await
        .unwrap();
    assert_refused(h.indexer.apply_prepared(&prepared, None).await);
    assert!(!in_lane(&h, A).await);
}

#[tokio::test]
async fn a_move_is_judged_when_it_writes_its_destination() {
    let h = fresh();
    h.indexer.update_page(A, &skill("x", "note")).await.unwrap();
    let own = skill("x", "own");
    // The first writer holds the write lock while the move is being asked.
    let (written, moved) =
        tokio::join!(h.indexer.update_page(OWN, &own), h.indexer.move_page(A, B));
    written.unwrap();
    assert_refused(moved);
    assert!(in_lane(&h, A).await && !in_lane(&h, B).await);
}

/// Seeding goes on past a second declaration; which file is left out does not depend on how the
/// files are named.
#[tokio::test]
async fn seeding_leaves_a_second_declaration_out_whatever_the_order() {
    for (kept, left_out) in [
        (OWN, "markdown/zz/x.md"),
        (OWN, "markdown/aaa/x.md"),
        (A, "markdown/zz/x.md"),
    ] {
        let h = fresh();
        let dir = TempDir::new().unwrap();
        for page_id in [kept, left_out] {
            let file = dir.path().join(page_id.strip_prefix("markdown/").unwrap());
            std::fs::create_dir_all(file.parent().unwrap()).unwrap();
            std::fs::write(file, skill("x", page_id)).unwrap();
        }
        h.indexer.seed_from_dir(dir.path()).await.unwrap();
        assert!(in_lane(&h, kept).await, "{kept}");
        assert!(!in_lane(&h, left_out).await, "{left_out}");
    }
}

/// The refusal names only what the writer can do about the page that holds the id.
#[tokio::test]
async fn the_refusal_fits_where_the_id_is_declared() {
    let h = fresh();
    let pack = "markdown/base/p/skills/x.md";
    for (other, id) in [(pack, "x"), ("markdown/skills/y.md", "y"), (B, "z")] {
        let key = Key::new(TENANT, other.to_owned()).unwrap();
        h.store
            .write(&key, Bytes::from(skill(id, "first")))
            .await
            .unwrap();
    }
    h.indexer.rebuild().await.unwrap();
    let reason = async |id: &str| {
        assert_refused(
            h.indexer
                .update_page("markdown/zz/new.md", &skill(id, "second"))
                .await,
        )
    };
    let from_pack = reason("x").await;
    assert!(from_pack.contains("read-only"), "{from_pack}");
    assert!(from_pack.contains("`acl`"), "{from_pack}");
    assert!(
        !from_pack.contains(&format!("Edit `{pack}`")),
        "{from_pack}"
    );
    assert!(!from_pack.contains("delete"), "{from_pack}");
    let own = reason("y").await;
    assert_eq!(own.matches("markdown/skills/y.md").count(), 2, "{own}");
    assert!(!own.contains("write the skill at"), "{own}");
    let stray = reason("z").await;
    assert!(stray.contains("markdown/skills/z.md"), "{stray}");
}

/// Two pages that were stored side by side, neither where a skill is defined: the first by page id
/// speaks for the id, and stays editable.
#[tokio::test]
async fn of_two_stored_pages_the_one_that_speaks_can_be_edited() {
    let h = fresh();
    for (page_id, description) in [(A, "first"), (B, "second")] {
        let key = Key::new(TENANT, page_id.to_owned()).unwrap();
        h.store
            .write(&key, Bytes::from(skill("x", description)))
            .await
            .unwrap();
    }
    h.indexer.rebuild().await.unwrap();

    h.indexer
        .update_page(A, &skill("x", "edited"))
        .await
        .unwrap();
    let reason = assert_refused(h.indexer.update_page(B, &skill("x", "edited")).await);
    for way_out in [A, "`id:`", "delete", "markdown/skills/x.md"] {
        assert!(reason.contains(way_out), "{way_out}: {reason}");
    }
    // A third page is a new declaration, whatever its name.
    let reason = assert_refused(
        h.indexer
            .update_page("markdown/aaa/x.md", &skill("x", "third"))
            .await,
    );
    assert!(!reason.contains("is defined only there"), "{reason}");
}

#[tokio::test]
async fn the_catalogue_names_one_page_per_id() {
    let h = fresh();
    for (page_id, description) in [
        ("markdown/skills/a.md", "first"),
        ("markdown/skills/b.md", "second"),
    ] {
        h.indexer
            .update_page(page_id, &skill("report", description))
            .await
            .unwrap();
    }
    let listed = h.indexer.list_skills().await.unwrap();
    let described: Vec<&str> = listed.iter().map(|s| s.description.as_str()).collect();
    assert_eq!(described, ["first"]);
}

#[tokio::test]
async fn a_branchs_pages_say_nothing_about_the_base_timelines_skills() {
    let h = fresh();
    h.indexer
        .update_page("markdown/skills/x.md", &skill("x", "base"))
        .await
        .unwrap();
    // Sorts before the base page, and declares the same id and one of its own.
    for (page_id, id) in [
        ("markdown/skills/a@wip.md", "x"),
        ("markdown/skills/only@wip.md", "only"),
    ] {
        let copy = format!(
            "---\nkind: skill\nid: {id}\ndescription: branch\nscenario: wip\n\
             backend: {{kind: document, accepts: [text/plain]}}\n---\n# {id}\n"
        );
        h.indexer.update_page(page_id, &copy).await.unwrap();
    }
    let listed = h.indexer.list_skills().await.unwrap();
    let described: Vec<&str> = listed.iter().map(|s| s.description.as_str()).collect();
    assert_eq!(described, ["base"]);
    assert_eq!(
        h.indexer.skill("x").await.unwrap().unwrap().description,
        "base"
    );
    assert!(h.indexer.skill("only").await.unwrap().is_none());
    for id in ["x", "only"] {
        assert!(
            h.indexer
                .skill_backend(id)
                .await
                .unwrap()
                .document
                .is_none(),
            "{id}"
        );
    }
}

#[tokio::test]
async fn the_skill_pages_without_effect_can_be_listed() {
    let h = fresh();
    for (page_id, id) in [
        ("markdown/base/p/skills/x.md", "x"),
        // An overlay over the pack's page is not listed.
        ("markdown/skills/x.md", "x"),
        ("markdown/base/p/skills/y.md", "y"),
    ] {
        let key = Key::new(TENANT, page_id.to_owned()).unwrap();
        h.store
            .write(&key, Bytes::from(skill(id, "kept")))
            .await
            .unwrap();
    }
    let key = Key::new(TENANT, "markdown/notes/y.md".to_owned()).unwrap();
    h.store
        .write(&key, Bytes::from(skill("y", "hidden")))
        .await
        .unwrap();
    h.indexer.rebuild().await.unwrap();

    let listed = h.indexer.overridden_skill_pages().await.unwrap();

    assert_eq!(listed.len(), 1, "{listed:?}");
    assert_eq!(listed[0].page_id, "markdown/notes/y.md");
    assert_eq!(listed[0].by, "markdown/base/p/skills/y.md");
}

#[tokio::test]
async fn an_unedited_meta_skill_of_the_earlier_release_gets_the_current_guidance() {
    let h = fresh();
    let current = escurel_index::META_SKILL_MD;
    let (_, rest) = current
        .split_once("declaring the same skill id.")
        .expect("the overlay paragraph");
    let (sentences, _) = rest
        .split_once(" `resolve` prefers the overlay;")
        .expect("the sentence after them");
    let earlier = current.replacen(sentences, "", 1);
    let page_id = escurel_index::META_SKILL_PAGE_ID;
    h.indexer.update_page(page_id, &earlier).await.unwrap();
    h.indexer.ensure_system_skills().await.unwrap();
    let stored = h.indexer.read_page_markdown(page_id).await.unwrap();
    assert_eq!(stored.as_deref(), Some(current));
}

#[tokio::test]
async fn a_stray_page_archived_by_a_write_speaks_for_nothing() {
    let h = fresh();
    h.indexer.update_page(A, &skill("x", "note")).await.unwrap();
    let archived = skill("x", "note").replace("kind: skill\n", "kind: skill\narchived: true\n");
    h.indexer.update_page(A, &archived).await.unwrap();
    assert!(
        h.indexer
            .list_skills()
            .await
            .unwrap()
            .iter()
            .all(|s| s.id != "x")
    );
    h.indexer
        .update_page(B, &skill("x", "successor"))
        .await
        .unwrap();
}
