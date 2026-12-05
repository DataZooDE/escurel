//! Page writes of a mirrored kind go through the mirror's write sequence:
//! reserve, conditional remote write with no lock held, finalise.
//!
//! Real gateway, real DuckDB, real `FsStore` working copy behind the
//! sequencing guard, real OIDC. The remote store is the in-process fake with
//! versions; a "direct edit" is a version saved in it by someone else.

use std::sync::Arc;
use std::time::Duration;

use duckdb::Connection;
use escurel_embed::{Embedder, ZeroEmbedder};
use escurel_index::{Indexer, Migrator};
use escurel_mirror::{FileState, Mirror, MirrorOptions, MirrorScope};
use escurel_storage::remote::fake::{FakeRemoteStore, HoldPoint};
use escurel_storage::{FsStore, Key, LaneStore, SequencedLaneStore};
use escurel_test_support::{AuthMode, ConfigOverrides, EscurelProcess, Opts, Role};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

const TENANT: &str = "acme";
const CUSTOMER_SKILL: &str = "---\nkind: skill\nid: customer\ndescription: A customer.\n\
    visibility: public\n---\n# customer\n";
const NOTE_SKILL: &str =
    "---\nkind: skill\nid: note\ndescription: A note.\nvisibility: public\n---\n# note\n";
const ACME: &str = "markdown/instances/customer/acme.md";
const BETA: &str = "markdown/instances/customer/beta.md";
const NOTE: &str = "markdown/instances/note/n1.md";

fn customer(id: &str, text: &str) -> String {
    format!("---\nkind: instance\nskill: customer\nid: {id}\n---\n# {id}\n{text}\n")
}

fn sha(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
}

fn remote_key(path: &str) -> Key {
    Key::new(TENANT, path).unwrap()
}

struct Harness {
    process: EscurelProcess,
    indexer: Arc<Indexer>,
    remote: Arc<FakeRemoteStore>,
    mirror: Arc<Mirror>,
    _dirs: (TempDir, TempDir),
}

async fn start() -> Harness {
    start_with(false).await
}

async fn start_with(live_crdt: bool) -> Harness {
    let store_dir = TempDir::new().unwrap();
    let db_dir = TempDir::new().unwrap();
    let scope = MirrorScope::new(["customer"]);
    let guard_scope = scope.clone();
    let store: Arc<dyn LaneStore> = Arc::new(SequencedLaneStore::new(
        Arc::new(FsStore::new(store_dir.path().to_path_buf())),
        Arc::new(move |p: &str| guard_scope.is_mirrored(p)),
    ));
    let conn = Connection::open(db_dir.path().join("escurel.duckdb")).unwrap();
    Migrator::up(&conn).unwrap();
    let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
    let indexer = Arc::new(Indexer::new(store, embedder, conn, TENANT).unwrap());
    indexer
        .update_page("markdown/skills/customer.md", CUSTOMER_SKILL)
        .await
        .unwrap();
    indexer
        .update_page("markdown/skills/note.md", NOTE_SKILL)
        .await
        .unwrap();
    let remote = Arc::new(FakeRemoteStore::new());
    let mirror = Arc::new(
        Mirror::open(
            &db_dir.path().join("tenant"),
            TENANT,
            scope,
            Arc::clone(&remote) as _,
            MirrorOptions {
                retry_budget: Duration::from_millis(200),
                retry_backoff: Duration::from_millis(20),
                ..MirrorOptions::default()
            },
        )
        .unwrap(),
    );
    let process = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: None,
        config_overrides: ConfigOverrides {
            indexer: Some(Arc::clone(&indexer)),
            mirror: Some(Arc::clone(&mirror)),
            live_crdt,
            ..Default::default()
        },
    })
    .await;
    Harness {
        process,
        indexer,
        remote,
        mirror,
        _dirs: (store_dir, db_dir),
    }
}

async fn rpc(h: &Harness, token: &str, tool: &str, args: Value) -> Value {
    reqwest::Client::new()
        .post(h.process.mcp_url())
        .header("authorization", format!("Bearer {token}"))
        .json(&json!({
            "jsonrpc": "2.0", "id": 1, "method": "tools/call",
            "params": { "name": tool, "arguments": args },
        }))
        .timeout(Duration::from_secs(60))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap()
}

async fn update(h: &Harness, page: &str, content: &str, base: Option<&str>) -> Value {
    let token = h.process.mint_token(TENANT, Role::Agent);
    let mut args = json!({ "page_id": page, "content": content });
    if let Some(b) = base {
        args["base_sha256"] = json!(b);
    }
    rpc(h, &token, "update_page", args).await
}

fn ok(out: &Value) -> bool {
    out["result"]["structuredContent"]["ok"] == json!(true)
}

async fn working_copy(h: &Harness, page: &str) -> Option<String> {
    h.indexer.read_page_markdown(page).await.unwrap()
}

#[tokio::test]
async fn update_page_of_a_mirrored_kind_lands_in_the_remote_store_and_the_ledger() {
    let h = start().await;
    let one = customer("acme", "one");
    let out = update(&h, ACME, &one, None).await;
    assert!(ok(&out), "{out}");
    assert_eq!(
        h.remote
            .head_body(&remote_key("customer/acme.md"))
            .as_deref(),
        Some(one.as_bytes())
    );
    let two = customer("acme", "two");
    let out = update(&h, ACME, &two, Some(&sha(&one))).await;
    assert!(ok(&out), "{out}");
    assert_eq!(working_copy(&h, ACME).await.as_deref(), Some(two.as_str()));
    assert_eq!(h.remote.version_count(&remote_key("customer/acme.md")), 2);
    let row = h.mirror.ledger_entry(ACME).unwrap().expect("ledger row");
    assert_eq!(row.accepted_version, "2");
    assert_eq!(row.write_base, "2");
    assert_eq!(row.accepted_sha256, sha(&two));
    assert_eq!(row.state, FileState::InStep);
    assert!(h.mirror.journal().unwrap().is_empty());
    // The page is indexed: search and expand serve the new text.
    let token = h.process.mint_token(TENANT, Role::Agent);
    let expanded = rpc(&h, &token, "expand", json!({ "page_id": ACME })).await;
    assert_eq!(
        expanded["result"]["structuredContent"]["content_sha256"],
        json!(sha(&two)),
        "{expanded}"
    );
}

#[tokio::test]
async fn a_page_of_an_unlisted_kind_and_a_skill_page_stay_local() {
    let h = start().await;
    let note = "---\nkind: instance\nskill: note\nid: n1\n---\n# n1\nlocal\n";
    let out = update(&h, NOTE, note, None).await;
    assert!(ok(&out), "{out}");
    assert_eq!(working_copy(&h, NOTE).await.as_deref(), Some(note));
    assert!(h.remote.paths().is_empty(), "{:?}", h.remote.paths());
    assert_eq!(h.remote.write_calls(), 0);
}

#[tokio::test]
async fn a_direct_edit_answers_store_changed_and_keeps_the_working_copy() {
    let h = start().await;
    let one = customer("acme", "one");
    assert!(ok(&update(&h, ACME, &one, None).await));
    h.remote.edit(
        &remote_key("customer/acme.md"),
        customer("acme", "edited in the remote store"),
        Some("someone"),
    );
    let out = update(&h, ACME, &customer("acme", "ours"), Some(&sha(&one))).await;
    assert_eq!(out["error"]["data"]["code"], "store_changed", "{out}");
    assert_eq!(out["error"]["data"]["retryable"], false, "{out}");
    assert_eq!(working_copy(&h, ACME).await.as_deref(), Some(one.as_str()));
}

#[tokio::test]
async fn an_unreachable_store_answers_store_unavailable_and_the_next_write_recovers() {
    let h = start().await;
    let one = customer("acme", "one");
    assert!(ok(&update(&h, ACME, &one, None).await));
    h.remote.set_reachable(false);
    let out = update(&h, ACME, &customer("acme", "two"), Some(&sha(&one))).await;
    assert_eq!(out["error"]["data"]["code"], "store_unavailable", "{out}");
    assert_eq!(out["error"]["data"]["retryable"], true, "{out}");
    assert_eq!(working_copy(&h, ACME).await.as_deref(), Some(one.as_str()));

    h.remote.set_reachable(true);
    let three = customer("acme", "three");
    let out = update(&h, ACME, &three, Some(&sha(&one))).await;
    assert!(ok(&out), "the retry lands once the store is back: {out}");
    assert_eq!(
        working_copy(&h, ACME).await.as_deref(),
        Some(three.as_str())
    );
    assert_eq!(
        h.remote
            .head_body(&remote_key("customer/acme.md"))
            .as_deref(),
        Some(three.as_bytes())
    );
}

#[tokio::test]
async fn the_gate_is_free_while_a_remote_write_is_in_flight() {
    let h = Arc::new(start().await);
    let one = customer("acme", "one");
    assert!(ok(&update(&h, ACME, &one, None).await));
    let hold = h.remote.hold_next(HoldPoint::BeforeApply);
    let h2 = Arc::clone(&h);
    let base = sha(&one);
    let held =
        tokio::spawn(async move { update(&h2, ACME, &customer("acme", "two"), Some(&base)).await });
    hold.arrived().await;
    // Another page writes while the first write waits in the remote store.
    let beta = tokio::time::timeout(
        Duration::from_secs(20),
        update(&h, BETA, &customer("beta", "b"), None),
    )
    .await
    .expect("no lock is held across the remote call");
    assert!(ok(&beta), "{beta}");
    // The same page is reserved: answered as changed, naming the operation.
    let out = update(&h, ACME, &customer("acme", "three"), Some(&sha(&one))).await;
    assert_eq!(out["error"]["data"]["code"], "store_changed", "{out}");
    assert!(
        out["error"]["message"]
            .as_str()
            .unwrap_or_default()
            .contains("pending update"),
        "{out}"
    );
    hold.release();
    let first = held.await.unwrap();
    assert!(ok(&first), "{first}");
    assert_eq!(
        working_copy(&h, ACME).await.as_deref(),
        Some(customer("acme", "two").as_str())
    );
}

#[tokio::test]
async fn a_mirrored_page_written_outside_the_sequence_is_refused() {
    let h = start().await;
    let one = customer("acme", "one");
    assert!(ok(&update(&h, ACME, &one, None).await));
    // `delete_page` (archive) is not on the write sequence yet: it must refuse
    // rather than change the working copy behind the remote store's back.
    let token = h.process.mint_token(TENANT, Role::Agent);
    let out = rpc(&h, &token, "delete_page", json!({ "page_id": ACME })).await;
    assert_eq!(out["error"]["data"]["code"], "store_unsequenced", "{out}");
    assert_eq!(working_copy(&h, ACME).await.as_deref(), Some(one.as_str()));
}

#[tokio::test]
async fn a_promoted_draft_of_a_mirrored_page_lands_through_the_sequence() {
    let h = start().await;
    let one = customer("acme", "one");
    assert!(ok(&update(&h, ACME, &one, None).await));
    let author = h.process.mint_token(TENANT, Role::Agent);
    let proposed = customer("acme", "drafted");
    let created = rpc(
        &h,
        &author,
        "create_draft",
        json!({ "target_page_id": ACME, "content": proposed, "base_sha256": sha(&one) }),
    )
    .await;
    let draft_id = created["result"]["structuredContent"]["draft"]["draft_id"]
        .as_str()
        .unwrap_or_else(|| panic!("create_draft: {created}"))
        .to_owned();
    let reviewer = h
        .process
        .mint_token_with_sub(TENANT, Role::Agent, "test-reviewer");
    let promoted = rpc(
        &h,
        &reviewer,
        "promote_draft",
        json!({ "draft_id": draft_id }),
    )
    .await;
    assert!(ok(&promoted), "{promoted}");
    assert_eq!(
        h.remote
            .head_body(&remote_key("customer/acme.md"))
            .as_deref(),
        Some(proposed.as_bytes())
    );
    assert_eq!(
        h.mirror
            .ledger_entry(ACME)
            .unwrap()
            .unwrap()
            .accepted_sha256,
        sha(&proposed)
    );
}

#[tokio::test]
async fn an_out_of_date_draft_of_a_mirrored_page_is_refused_not_merged() {
    let h = start_with(true).await;
    let base = "---\nkind: instance\nskill: customer\nid: acme\nowner: mara\nstatus: open\n---\n# acme\nbody\n";
    assert!(ok(&update(&h, ACME, base, None).await));
    let author = h.process.mint_token(TENANT, Role::Agent);
    let drafted = base.replace("status: open", "status: closed");
    let created = rpc(
        &h,
        &author,
        "create_draft",
        json!({ "target_page_id": ACME, "content": drafted, "base_sha256": sha(base) }),
    )
    .await;
    let draft_id = created["result"]["structuredContent"]["draft"]["draft_id"]
        .as_str()
        .unwrap_or_else(|| panic!("create_draft: {created}"))
        .to_owned();
    // The page moves on a different key; hosted mode would merge the two.
    let moved = base.replace("owner: mara", "owner: jon");
    assert!(ok(&update(&h, ACME, &moved, Some(&sha(base))).await));
    let reviewer = h
        .process
        .mint_token_with_sub(TENANT, Role::Agent, "test-reviewer");
    let promoted = rpc(
        &h,
        &reviewer,
        "promote_draft",
        json!({ "draft_id": draft_id }),
    )
    .await;
    let out = &promoted["result"]["structuredContent"];
    assert_eq!(out["ok"], json!(false), "{promoted}");
    assert_eq!(out["issues"][0]["code"], json!("conflict"), "{promoted}");
    assert_eq!(
        working_copy(&h, ACME).await.as_deref(),
        Some(moved.as_str())
    );
    assert_eq!(
        h.remote
            .head_body(&remote_key("customer/acme.md"))
            .as_deref(),
        Some(moved.as_bytes())
    );
}
