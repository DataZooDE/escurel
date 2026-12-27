//! A first index build that did not finish is started over on the next open,
//! instead of being served as if it were complete.

use std::sync::Arc;

use async_trait::async_trait;
use bytes::Bytes;
use escurel_embed::{EmbedError, Embedder, ZeroEmbedder};
use escurel_index::snapshot::{IndexStore, SingleFileStore};
use escurel_storage::{FsStore, Key, LaneStore};
use tempfile::TempDir;

const TENANT: &str = "acme";

/// Fault injection: a provider that rejects every page naming `poison`.
struct Rejecting(ZeroEmbedder);

#[async_trait]
impl Embedder for Rejecting {
    async fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, EmbedError> {
        if texts.iter().any(|t| t.contains("poison")) {
            return Err(EmbedError::Backend("rejected".to_owned()));
        }
        self.0.embed(texts).await
    }
    fn dim(&self) -> usize {
        self.0.dim()
    }
    fn model_id(&self) -> String {
        self.0.model_id()
    }
}

#[tokio::test]
async fn an_interrupted_first_build_is_rebuilt_on_the_next_open() {
    let lane = TempDir::new().unwrap();
    let tenant_dir = TempDir::new().unwrap();
    let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(lane.path().to_path_buf()));
    let ids = ["a", "b", "z"];
    for id in ids {
        let key = Key::new(TENANT, format!("markdown/instances/note/{id}.md")).unwrap();
        let word = if id == "z" { "poison" } else { "fine" };
        let page = format!("---\nkind: instance\nskill: note\nid: {id}\n---\n{word}\n");
        store.write(&key, Bytes::from(page)).await.unwrap();
    }
    let open = |embedder: Arc<dyn Embedder>| SingleFileStore {
        tenant_dir: tenant_dir.path().to_path_buf(),
        rebuild_on_boot: false,
        store: Arc::clone(&store),
        embedder,
        tenant: TENANT.to_owned(),
        contextualize: Default::default(),
        attach_retrieval: None,
        seed_dir: None,
    };
    let marker = tenant_dir.path().join("escurel.duckdb.building");

    let failed = open(Arc::new(Rejecting(ZeroEmbedder::default())))
        .open()
        .await;
    assert!(failed.is_err());
    assert!(tenant_dir.path().join("escurel.duckdb").exists());
    assert!(marker.exists(), "an unfinished build is marked");

    let opened = open(Arc::new(ZeroEmbedder::default()))
        .open()
        .await
        .unwrap();
    assert!(!marker.exists(), "a finished build is not");
    for id in ids {
        let page = format!("markdown/instances/note/{id}.md");
        assert!(
            opened
                .indexer
                .expand(&page, None, None)
                .await
                .unwrap()
                .is_some(),
            "{page} is indexed"
        );
    }
}
