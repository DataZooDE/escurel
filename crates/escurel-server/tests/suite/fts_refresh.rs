//! A page written while serving reaches lexical search (#868). Real gateway,
//! real HTTP: the BM25 index is rebuilt on the server's timer when stale.
//! A fixture seeded by the harness is in the lexical arm from the start, as a
//! page stored before boot is, with the timer off.

use std::sync::Arc;
use std::time::{Duration, Instant};

use duckdb::Connection;
use escurel_embed::{Embedder, HashEmbedder};
use escurel_index::{Indexer, Migrator};
use escurel_storage::{FsStore, LaneStore};
use escurel_test_support::{AuthMode, ConfigOverrides, EscurelProcess, FixtureBuilder, Opts, Role};
use serde_json::{Value, json};
use tempfile::TempDir;

const TENANT: &str = "acme";
const TOKEN: &str = "zyxquorbit";
/// Reciprocal-rank fusion: a hit one arm returns scores at most 1/61.
const ONE_ARM: f64 = 1.0 / 61.0 + 1e-9;

fn hybrid_indexer() -> (Arc<Indexer>, TempDir, TempDir) {
    let store_dir = TempDir::new().unwrap();
    let db_dir = TempDir::new().unwrap();
    let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
    let embedder: Arc<dyn Embedder> = Arc::new(HashEmbedder::default());
    let conn = Connection::open(db_dir.path().join("escurel.duckdb")).unwrap();
    Migrator::up(&conn).unwrap();
    let idx = Arc::new(Indexer::new(store, embedder, conn, TENANT).unwrap());
    (idx, store_dir, db_dir)
}

async fn rpc(p: &EscurelProcess, token: &str, name: &str, args: Value) -> Value {
    let v: Value = reqwest::Client::new()
        .post(p.mcp_url())
        .header("authorization", format!("Bearer {token}"))
        .json(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                       "params": { "name": name, "arguments": args } }))
        .send()
        .await
        .expect("post")
        .json()
        .await
        .expect("json");
    v["result"]["structuredContent"].clone()
}

async fn fresh_score(p: &EscurelProcess, token: &str) -> f64 {
    let s = rpc(p, token, "search", json!({ "q": TOKEN, "k": 5 })).await;
    s["hits"]
        .as_array()
        .and_then(|h| {
            h.iter()
                .find(|h| h["page_id"] == "markdown/instances/note/fresh.md")
        })
        .and_then(|h| h["score"].as_f64())
        .unwrap_or(0.0)
}

#[tokio::test]
async fn a_page_written_while_serving_reaches_lexical_search() {
    let (idx, _s, _d) = hybrid_indexer();
    idx.update_page(
        "markdown/skills/note.md",
        "---\nkind: skill\nid: note\ndescription: A note.\n---\n# note\n",
    )
    .await
    .unwrap();
    idx.refresh_fts().await.unwrap();

    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            indexer: Some(idx),
            fts_refresh: Some(Duration::from_secs(1)),
            ..Default::default()
        },
        fixtures: None,
    })
    .await;
    let admin = p.mint_token(TENANT, Role::Admin);
    let w = rpc(
        &p,
        &admin,
        "update_page",
        json!({ "page_id": "markdown/instances/note/fresh.md",
                "content": format!("---\nkind: instance\nskill: note\nid: fresh\n---\n# fresh\nThe {TOKEN} shipment.\n") }),
    )
    .await;
    assert_eq!(w["ok"], true, "{w}");
    let deadline = Instant::now() + Duration::from_secs(15);
    let mut score = fresh_score(&p, &admin).await;
    while score <= ONE_ARM && Instant::now() < deadline {
        tokio::time::sleep(Duration::from_millis(250)).await;
        score = fresh_score(&p, &admin).await;
    }
    assert!(
        score > ONE_ARM,
        "the page never reached the BM25 arm (score {score}): nothing rebuilt the index after the write"
    );
}

#[tokio::test]
async fn a_seeded_fixture_is_in_lexical_search_without_the_timer() {
    let (idx, _s, _d) = hybrid_indexer();
    idx.update_page(
        "markdown/skills/note.md",
        "---\nkind: skill\nid: note\ndescription: A note.\n---\n# note\n",
    )
    .await
    .unwrap();
    idx.update_page(
        "markdown/instances/note/fresh.md",
        &format!(
            "---\nkind: instance\nskill: note\nid: fresh\n---\n# fresh\nThe {TOKEN} shipment.\n"
        ),
    )
    .await
    .unwrap();
    idx.refresh_fts().await.unwrap();

    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            indexer: Some(idx),
            ..Default::default()
        },
        fixtures: None,
    })
    .await;
    let admin = p.mint_token(TENANT, Role::Admin);
    let score = fresh_score(&p, &admin).await;
    assert!(
        score > ONE_ARM,
        "a seeded page is missing from the BM25 arm (score {score}): the seed did not build the index"
    );
}

#[tokio::test]
async fn fts_only_search_honors_disabled_refresh_timer() {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            fts_refresh: None,
            ..Default::default()
        },
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill(
                    "note",
                    "---\nkind: skill\nid: note\ndescription: A note.\n---\n# note\n",
                )
                .done(),
        ),
    })
    .await;
    let admin = p.mint_token(TENANT, Role::Admin);
    let w = rpc(
        &p,
        &admin,
        "update_page",
        json!({ "page_id": "markdown/instances/note/fresh.md",
                "content": format!("---\nkind: instance\nskill: note\nid: fresh\n---\n# fresh\nThe {TOKEN} shipment.\n") }),
    )
    .await;
    assert_eq!(w["ok"], true, "{w}");
    assert_eq!(
        fresh_score(&p, &admin).await,
        0.0,
        "with fts_refresh=None (ESCUREL_FTS_REFRESH_SECS=0), FTS-only search must not auto-refresh on read"
    );
}
