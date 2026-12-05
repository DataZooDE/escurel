//! The remote store mirror's sync job and operator tools through the real
//! gateway: `store_status`, `store_sync` (a direct edit found and filed, a
//! deleted file proposed for archiving and accepted without a remote write),
//! `store_restore_page`, `store_resume`, the admin gate, and the notices a
//! store proposal carries. Real gateway, real DuckDB, real `FsStore` working copy behind the
//! sequencing guard; the remote store is the in-process fake, started (its
//! folder claimed) before the gateway serves.

use std::sync::Arc;
use std::time::Duration;

use duckdb::Connection;
use escurel_embed::{Embedder, ZeroEmbedder};
use escurel_index::{Indexer, Migrator};
use escurel_mirror::{Access, Codec, Mirror, MirrorOptions, MirrorScope};
use escurel_server::WriteAclMode;
use escurel_storage::remote::fake::FakeRemoteStore;
use escurel_storage::{FsStore, Key, LaneStore, SequencedLaneStore};
use escurel_test_support::{AuthMode, ConfigOverrides, EscurelProcess, Opts, Role};
use serde_json::{Value, json};
use tempfile::TempDir;

const TENANT: &str = "acme";
const CUSTOMER_SKILL: &str = "---\nkind: skill\nid: customer\ndescription: A customer.\n\
    acl:\n  read: [public]\n  create: [editors]\n  update: [editors]\n---\n# customer\n";
const ACME: &str = "markdown/instances/customer/acme.md";
const REMOTE: &str = "customer/acme.md";
const ALICE: &str = "store:t1:alice";
const BOB: &str = "store:t1:bob";

fn customer(text: &str) -> String {
    format!("---\nkind: instance\nskill: customer\nid: acme\n---\n# acme\n{text}\n")
}

fn remote_key() -> Key {
    Key::new(TENANT, REMOTE).unwrap()
}

struct Harness {
    process: EscurelProcess,
    indexer: Arc<Indexer>,
    remote: Arc<FakeRemoteStore>,
    mirror: Arc<Mirror>,
    _dirs: (TempDir, TempDir),
}

async fn start(codec: Option<Arc<dyn Codec>>) -> Harness {
    let store_dir = TempDir::new().unwrap();
    let db_dir = TempDir::new().unwrap();
    let scope = MirrorScope::new(["customer"]);
    let store: Arc<dyn LaneStore> = Arc::new(SequencedLaneStore::new(
        Arc::new(FsStore::new(store_dir.path().to_path_buf())),
        scope.lane_guard(),
    ));
    let conn = Connection::open(db_dir.path().join("escurel.duckdb")).unwrap();
    Migrator::up(&conn).unwrap();
    let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
    let indexer = Arc::new(Indexer::new(store, embedder, conn, TENANT).unwrap());
    indexer
        .update_page("markdown/skills/customer.md", CUSTOMER_SKILL)
        .await
        .unwrap();
    let remote = Arc::new(FakeRemoteStore::new());
    let mut options = MirrorOptions {
        retry_budget: Duration::from_millis(200),
        retry_backoff: Duration::from_millis(20),
        service_editor: Some(FakeRemoteStore::SERVICE_EDITOR.to_owned()),
        identity_namespace: Some("store".to_owned()),
        instance_id: Some("instance-test".to_owned()),
        settle: Duration::ZERO,
        ..MirrorOptions::default()
    };
    if let Some(codec) = codec {
        options.codec = codec;
    }
    let mirror = Arc::new(
        Mirror::open(
            &db_dir.path().join("tenant"),
            TENANT,
            scope,
            Arc::clone(&remote) as _,
            options,
        )
        .unwrap(),
    );
    assert_eq!(mirror.start().await.unwrap().access, Access::Writable);
    let process = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: None,
        config_overrides: ConfigOverrides {
            indexer: Some(Arc::clone(&indexer)),
            mirror: Some(Arc::clone(&mirror)),
            write_acl: Some(WriteAclMode::Enforce),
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

impl Harness {
    fn member(&self, subject: &str, ids: Option<&[&str]>) -> String {
        let token = self
            .process
            .mint_token_with_groups(TENANT, subject, &["editors"], false);
        match ids {
            Some(ids) => {
                self.process
                    .resign_token_with_claim(&token, "verified_identities", json!(ids))
            }
            None => token,
        }
    }

    fn admin(&self) -> String {
        self.process.mint_token(TENANT, Role::Admin)
    }

    async fn rpc(&self, token: &str, tool: &str, args: Value) -> Value {
        reqwest::Client::new()
            .post(self.process.mcp_url())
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

    async fn call(&self, token: &str, tool: &str, args: Value) -> Value {
        let out = self.rpc(token, tool, args).await;
        assert!(out.get("error").is_none(), "{tool}: {out}");
        out["result"]["structuredContent"].clone()
    }

    async fn write_one(&self) {
        let writer = self.member("user:writer", None);
        let out = self
            .call(
                &writer,
                "update_page",
                json!({ "page_id": ACME, "content": customer("one"), "base_sha256": "" }),
            )
            .await;
        assert_eq!(out["ok"], json!(true), "{out}");
    }

    async fn store_proposals(&self) -> Vec<Value> {
        let token = self.member("user:viewer", None);
        let listed = self.call(&token, "list_drafts", json!({})).await;
        listed["drafts"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|d| d["origin"] == json!("store"))
            .cloned()
            .collect()
    }
}

#[tokio::test]
async fn store_status_and_sync_find_a_direct_edit_and_file_it() {
    let h = start(None).await;
    h.write_one().await;
    let admin = h.admin();
    let status = h.call(&admin, "store_status", json!({})).await;
    assert_eq!(status["mirrored"], json!(true), "{status}");
    assert_eq!(status["access"], json!("writable"));
    assert_eq!(status["claimed"], json!(true));
    assert_eq!(status["in_step"], json!(1));

    // Not for a member.
    let member = h.member("user:writer", None);
    let refused = h.rpc(&member, "store_status", json!({})).await;
    assert!(refused.get("error").is_some(), "{refused}");

    h.call(&admin, "store_sync", json!({})).await;
    h.remote
        .edit(&remote_key(), customer("edited in the store"), Some(ALICE));
    let report = h.call(&admin, "store_sync", json!({})).await;
    assert_eq!(report["observed"], json!([ACME]), "{report}");
    assert_eq!(report["filed"].as_array().unwrap().len(), 1, "{report}");
    let proposals = h.store_proposals().await;
    assert_eq!(proposals.len(), 1);
    assert_eq!(
        proposals[0]["content"],
        json!(customer("edited in the store"))
    );
    assert_eq!(proposals[0]["editors"], json!([ALICE]));
    assert_eq!(proposals[0]["notices"], json!([]));
    let status = h.call(&admin, "store_status", json!({})).await;
    assert_eq!(status["waiting"][0]["page_id"], json!(ACME), "{status}");

    // A member's write meets the lock.
    let out = h
        .rpc(
            &member,
            "update_page",
            json!({ "page_id": ACME, "content": customer("mine"),
                    "base_sha256": format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(customer("one").as_bytes())) }),
        )
        .await;
    assert_eq!(
        out["error"]["data"]["code"],
        json!("store_changed"),
        "{out}"
    );
}

#[tokio::test]
async fn a_deleted_file_is_proposed_for_archiving_and_accepting_writes_nothing_remote() {
    let h = start(None).await;
    h.write_one().await;
    let admin = h.admin();
    h.call(&admin, "store_sync", json!({})).await;
    assert!(h.remote.remove(&remote_key()));
    let report = h.call(&admin, "store_sync", json!({})).await;
    assert_eq!(report["missing"], json!([ACME]), "{report}");
    let p = h.store_proposals().await[0].clone();
    assert!(
        p["content"].as_str().unwrap().contains("archived: true"),
        "{p}"
    );
    assert_eq!(p["notices"].as_array().unwrap().len(), 1, "{p}");
    assert_eq!(p["editors_complete"], json!(false));
    // Editors unknown: a member files it, another accepts.
    let bob = h.member("user:bob", Some(&[BOB]));
    let carol = h.member("user:carol", Some(&["store:t1:carol"]));
    let id = p["draft_id"].as_str().unwrap();
    let out = h
        .call(&bob, "file_store_proposal", json!({ "draft_id": id }))
        .await;
    assert_eq!(out["ok"], json!(true), "{out}");
    let writes = h.remote.write_calls();
    let out = h
        .call(&carol, "promote_draft", json!({ "draft_id": id }))
        .await;
    assert_eq!(out["ok"], json!(true), "{out}");
    assert_eq!(h.remote.write_calls(), writes, "no remote write");
    let page = h.indexer.read_page_markdown(ACME).await.unwrap().unwrap();
    assert!(page.contains("archived: true"), "{page}");
    assert!(h.mirror.ledger_entry(ACME).unwrap().is_none());
}

#[tokio::test]
async fn a_problem_page_is_restored_and_a_halted_client_resumed() {
    let h = start(None).await;
    h.write_one().await;
    let admin = h.admin();
    h.call(&admin, "store_sync", json!({})).await;
    h.remote.edit(&remote_key(), "no header\n", Some(ALICE));
    h.call(&admin, "store_sync", json!({})).await;
    let status = h.call(&admin, "store_status", json!({})).await;
    assert_eq!(status["problems"][0]["page_id"], json!(ACME), "{status}");
    assert_eq!(status["problems"][0]["state"], json!("problem"));
    let out = h
        .call(&admin, "store_restore_page", json!({ "page_id": ACME }))
        .await;
    assert_eq!(out["restored"], json!(true), "{out}");
    assert_eq!(
        h.remote.head_body(&remote_key()).unwrap(),
        bytes::Bytes::from(customer("one"))
    );
    let status = h.call(&admin, "store_status", json!({})).await;
    assert_eq!(status["problems"], json!([]), "{status}");
    assert!(h.store_proposals().await.is_empty(), "nothing left open");

    // A version that slipped in before a write: filed, the client halted
    // until an operator resumes it.
    h.remote.slip_next(customer("slipped"), Some(ALICE));
    let writer = h.member("user:writer", None);
    let base = format!(
        "{:x}",
        <sha2::Sha256 as sha2::Digest>::digest(customer("one").as_bytes())
    );
    let out = h
        .call(
            &writer,
            "update_page",
            json!({ "page_id": ACME, "content": customer("two"), "base_sha256": base }),
        )
        .await;
    assert_eq!(out["ok"], json!(true), "{out}");
    let status = h.call(&admin, "store_status", json!({})).await;
    assert!(status["halted"].is_string(), "{status}");
    assert_eq!(
        h.store_proposals().await[0]["content"],
        json!(customer("slipped"))
    );
    let out = h.call(&admin, "store_resume", json!({})).await;
    assert_eq!(out["resumed_writes"], json!(true), "{out}");
    let status = h.call(&admin, "store_status", json!({})).await;
    assert!(status["halted"].is_null(), "{status}");
}

#[tokio::test]
async fn the_operator_tools_refuse_their_preconditions() {
    let h = start(None).await;
    h.write_one().await;
    let admin = h.admin();
    let out = h.rpc(&admin, "store_adopt", json!({})).await;
    assert_eq!(
        out["error"]["data"]["code"],
        json!("store_refused"),
        "{out}"
    );
    let out = h.rpc(&admin, "store_take_over", json!({})).await;
    assert!(out.get("error").is_some(), "confirm_stopped needed: {out}");
    let out = h.rpc(&admin, "store_detach", json!({})).await;
    assert!(out.get("error").is_some(), "confirm needed: {out}");
    h.remote
        .edit(&remote_key(), customer("edited"), Some(ALICE));
    h.call(&admin, "store_sync", json!({})).await;
    h.call(&admin, "store_sync", json!({})).await;
    let out = h
        .rpc(&admin, "store_detach", json!({ "confirm": "detach" }))
        .await;
    assert_eq!(
        out["error"]["data"]["code"],
        json!("store_refused"),
        "{out}"
    );
}
