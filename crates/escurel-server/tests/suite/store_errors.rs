//! Typed store errors reach the caller as distinct, machine-readable codes.
//!
//! A lane store that answers "the value changed" (a failed precondition) or
//! "unavailable" (a transient failure that outlasted the retry budget) must
//! not collapse into an unclassified internal error: the first means re-read
//! and decide again, the second means try the same call later. The gateway
//! answers them as JSON-RPC errors with `data.code` `store_changed`
//! (`retryable: false`) and `store_unavailable` (`retryable: true`).
//!
//! Real gateway, real DuckDB, real `FsStore`, real OIDC. The lane store is the
//! real `FsStore` behind a switch that injects the store's own answer at the
//! `LaneStore` boundary; `Unavailable` comes from the production
//! `RetryingStore` giving up on a transient failure, not from the switch.

use std::sync::Arc;
use std::sync::atomic::{AtomicU8, Ordering};

use async_trait::async_trait;
use bytes::Bytes;
use duckdb::Connection;
use escurel_embed::{Embedder, ZeroEmbedder};
use escurel_index::{Indexer, Migrator};
use escurel_storage::{FsStore, Key, LaneStore, RetryPolicy, RetryingStore, StoreError, Version};
use escurel_test_support::{AuthMode, ConfigOverrides, EscurelProcess, Opts, Role};
use serde_json::{Value, json};
use tempfile::TempDir;
use url::Url;

const TENANT: &str = "acme";
const SKILL_PATH: &str = "markdown/skills/note.md";
const SKILL: &str =
    "---\nkind: skill\nid: note\ndescription: A note.\nvisibility: public\n---\n# note\n";
const PAGE: &str = "markdown/instances/note/n1.md";

fn note(text: &str) -> String {
    format!("---\nkind: instance\nskill: note\nid: n1\n---\n# Note\n{text}\n")
}

const PASS: u8 = 0;
const CHANGED: u8 = 1;
const TRANSIENT: u8 = 2;

/// A real `FsStore` whose writes can be switched to answer as a store that
/// detected a moved value, or as one that is failing transiently.
struct Switch {
    inner: FsStore,
    mode: AtomicU8,
}

#[async_trait]
impl LaneStore for Switch {
    async fn read(&self, key: &Key) -> Result<Bytes, StoreError> {
        self.inner.read(key).await
    }
    async fn write(&self, key: &Key, body: Bytes) -> Result<Version, StoreError> {
        match self.mode.load(Ordering::SeqCst) {
            CHANGED => Err(StoreError::Changed(key.clone())),
            TRANSIENT => Err(StoreError::Io(std::io::Error::other(
                "503 Service Unavailable",
            ))),
            _ => self.inner.write(key, body).await,
        }
    }
    async fn list(&self, prefix: &Key) -> Result<Vec<Key>, StoreError> {
        self.inner.list(prefix).await
    }
    async fn delete(&self, key: &Key) -> Result<(), StoreError> {
        self.inner.delete(key).await
    }
    fn url(&self, key: &Key) -> Result<Url, StoreError> {
        self.inner.url(key)
    }
}

struct Harness {
    process: EscurelProcess,
    switch: Arc<Switch>,
    _store: TempDir,
    _db: TempDir,
}

async fn start() -> Harness {
    let store_dir = TempDir::new().unwrap();
    let db_dir = TempDir::new().unwrap();
    let switch = Arc::new(Switch {
        inner: FsStore::new(store_dir.path().to_path_buf()),
        mode: AtomicU8::new(PASS),
    });
    let store: Arc<dyn LaneStore> = Arc::new(RetryingStore::new(
        Arc::clone(&switch) as Arc<dyn LaneStore>,
        RetryPolicy::none(),
    ));
    let conn = Connection::open(db_dir.path().join("escurel.duckdb")).unwrap();
    Migrator::up(&conn).unwrap();
    let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
    let indexer = Arc::new(Indexer::new(store, embedder, conn, TENANT).unwrap());
    indexer.update_page(SKILL_PATH, SKILL).await.unwrap();
    indexer
        .update_page(PAGE, &note("the accepted text"))
        .await
        .unwrap();
    let process = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: None,
        config_overrides: ConfigOverrides {
            indexer: Some(indexer),
            ..Default::default()
        },
    })
    .await;
    Harness {
        process,
        switch,
        _store: store_dir,
        _db: db_dir,
    }
}

async fn update_page(h: &Harness, text: &str) -> Value {
    let token = h.process.mint_token(TENANT, Role::Agent);
    reqwest::Client::new()
        .post(h.process.mcp_url())
        .header("authorization", format!("Bearer {token}"))
        .json(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": "update_page",
                        "arguments": { "page_id": PAGE, "content": note(text) } },
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

#[tokio::test]
async fn a_changed_store_value_is_answered_as_store_changed() {
    let h = start().await;
    h.switch.mode.store(CHANGED, Ordering::SeqCst);
    let out = update_page(&h, "a write the store refuses").await;
    assert_eq!(out["error"]["data"]["code"], "store_changed", "{out}");
    assert_eq!(out["error"]["data"]["retryable"], false, "{out}");
}

#[tokio::test]
async fn an_unavailable_store_is_answered_as_store_unavailable_and_retryable() {
    let h = start().await;
    h.switch.mode.store(TRANSIENT, Ordering::SeqCst);
    let out = update_page(&h, "a write while the store is down").await;
    assert_eq!(out["error"]["data"]["code"], "store_unavailable", "{out}");
    assert_eq!(out["error"]["data"]["retryable"], true, "{out}");

    // The same call succeeds once the store is back.
    h.switch.mode.store(PASS, Ordering::SeqCst);
    let out = update_page(&h, "the retry").await;
    assert_eq!(
        out["result"]["structuredContent"]["ok"], true,
        "the retry lands: {out}"
    );
}
