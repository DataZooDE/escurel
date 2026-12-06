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
    acl:\n  read: [public]\n  create: [editors]\n  update: [editors, auditors]\n---\n# customer\n";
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
    start_with(codec, None).await
}

async fn start_with(
    codec: Option<Arc<dyn Codec>>,
    directory: Option<Arc<dyn escurel_server::store_directory::MembershipDirectory>>,
) -> Harness {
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
            mirror_directory: directory,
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

// ---- new files: proposals for new objects -----------------------------------

const NEW: &str = "markdown/instances/customer/newco.md";
const NEW_REMOTE: &str = "customer/newco.md";

fn newco(text: &str) -> String {
    format!("---\nkind: instance\nskill: customer\nid: newco\n---\n# newco\n{text}\n")
}

impl Harness {
    /// An admin with verified identities `ids` in the store's namespace.
    fn admin_as(&self, subject: &str, ids: &[&str]) -> String {
        let token = self
            .process
            .mint_token_with_groups(TENANT, subject, &["editors"], true);
        self.process
            .resign_token_with_claim(&token, "verified_identities", json!(ids))
    }

    /// The open proposal for `NEW`, as an admin lists it.
    async fn new_proposal(&self, admin: &str) -> Value {
        let listed = self.call(admin, "list_drafts", json!({})).await;
        let found: Vec<Value> = listed["drafts"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|d| d["origin"] == json!("store") && d["target_page_id"] == json!(NEW))
            .cloned()
            .collect();
        assert_eq!(
            found.len(),
            1,
            "one open proposal for the new object: {listed}"
        );
        found[0].clone()
    }
}

#[tokio::test]
async fn a_new_file_in_the_store_is_a_proposal_for_a_new_object_under_the_four_eyes_rule() {
    let h = start(None).await;
    h.write_one().await;
    let admin = h.admin();
    h.call(&admin, "store_sync", json!({})).await;
    h.remote.edit(
        &Key::new(TENANT, NEW_REMOTE).unwrap(),
        newco("made in the store"),
        Some(ALICE),
    );
    let report = h.call(&admin, "store_sync", json!({})).await;
    assert_eq!(report["new_objects"], json!([NEW]), "{report}");
    let alice = h.admin_as("user:alice", &[ALICE]);
    let p = h.new_proposal(&alice).await;
    assert_eq!(p["content"], json!(newco("made in the store")));
    assert_eq!(p["editors"], json!([ALICE]));
    assert_eq!(p["base_sha256"], json!(""), "the create sentinel: {p}");
    assert!(
        p["on_discard"]
            .as_str()
            .is_some_and(|s| s.contains("archive/")),
        "{p}"
    );
    // Without an accepted page it is seen by whoever may review pages of its
    // kind (`customer`: the `editors` group), and by nobody else.
    let outsider = h.member_of("user:outsider", &["staff"], &[]);
    let listed = h.call(&outsider, "list_drafts", json!({})).await;
    assert!(
        !listed["drafts"]
            .as_array()
            .unwrap()
            .iter()
            .any(|d| d["target_page_id"] == json!(NEW)),
        "{listed}"
    );
    let id = p["draft_id"].as_str().unwrap().to_owned();
    // The person who made the file may not accept it.
    let out = h
        .call(&alice, "promote_draft", json!({ "draft_id": id }))
        .await;
    assert_eq!(out["issues"][0]["code"], json!("store_editor"), "{out}");
    assert!(h.indexer.read_page_markdown(NEW).await.unwrap().is_none());
    // Another person accepts: the page is created, the file adopted.
    let writes = h.remote.write_calls();
    let bob = h.admin_as("user:bob", &[BOB]);
    let out = h
        .call(&bob, "promote_draft", json!({ "draft_id": id }))
        .await;
    assert_eq!(out["ok"], json!(true), "{out}");
    assert_eq!(h.remote.write_calls(), writes, "no remote write");
    assert_eq!(
        h.indexer.read_page_markdown(NEW).await.unwrap(),
        Some(newco("made in the store"))
    );
    let row = h.mirror.ledger_entry(NEW).unwrap().unwrap();
    assert_eq!(row.state, escurel_mirror::FileState::InStep);
    assert_eq!(
        h.remote
            .paths()
            .iter()
            .filter(|p| p.contains("newco"))
            .count(),
        1
    );
}

#[tokio::test]
async fn rejecting_a_new_object_moves_its_file_to_the_archive() {
    let h = start(None).await;
    h.write_one().await;
    let admin = h.admin();
    h.call(&admin, "store_sync", json!({})).await;
    h.remote.edit(
        &Key::new(TENANT, NEW_REMOTE).unwrap(),
        newco("unwanted"),
        Some(ALICE),
    );
    h.call(&admin, "store_sync", json!({})).await;
    let bob = h.admin_as("user:bob", &[BOB]);
    let id = h.new_proposal(&bob).await["draft_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let out = h
        .call(
            &bob,
            "discard_draft",
            json!({ "draft_id": id, "reason": "not a customer" }),
        )
        .await;
    assert_eq!(out["ok"], json!(true), "{out}");
    assert_eq!(out["file_archived"], json!(true), "{out}");
    assert!(
        h.remote
            .head_body(&Key::new(TENANT, "archive/customer/newco.md").unwrap())
            .is_some()
    );
    assert!(
        h.remote
            .head_body(&Key::new(TENANT, NEW_REMOTE).unwrap())
            .is_none()
    );
    assert!(h.mirror.ledger_entry(NEW).unwrap().is_none());
    assert!(h.indexer.read_page_markdown(NEW).await.unwrap().is_none());
    let draft = h.call(&bob, "get_draft", json!({ "draft_id": id })).await;
    assert_eq!(draft["draft"]["status"], json!("discarded"), "{draft}");
    assert_eq!(draft["draft"]["reason"], json!("not a customer"));
    // The archive is not proposed again until someone edits the file.
    let report = h.call(&admin, "store_sync", json!({})).await;
    assert_eq!(report["filed"], json!([]), "{report}");
}

impl Harness {
    /// A member of `groups` (not an admin) with verified identities `ids`.
    fn member_of(&self, subject: &str, groups: &[&str], ids: &[&str]) -> String {
        let token = self
            .process
            .mint_token_with_groups(TENANT, subject, groups, false);
        self.process
            .resign_token_with_claim(&token, "verified_identities", json!(ids))
    }
}

/// Author decision 2026-12-05: a proposal for a new object is visible to and
/// decided by whoever may review pages of its kind (the kind's write ACL),
/// not only an admin. The four-eyes rule is unchanged.
#[tokio::test]
async fn a_new_object_is_seen_and_decided_by_the_reviewers_of_its_kind() {
    let h = start(None).await;
    h.write_one().await;
    let admin = h.admin();
    h.call(&admin, "store_sync", json!({})).await;
    h.remote.edit(
        &Key::new(TENANT, NEW_REMOTE).unwrap(),
        newco("made in the store"),
        Some(ALICE),
    );
    h.call(&admin, "store_sync", json!({})).await;
    let id = h.new_proposal(&admin).await["draft_id"]
        .as_str()
        .unwrap()
        .to_owned();

    // Someone who may update customers but not create them does not see it.
    let auditor = h.member_of("user:auditor", &["auditors"], &["store:t1:dave"]);
    let got = h
        .call(&auditor, "get_draft", json!({ "draft_id": id }))
        .await;
    assert_eq!(got["issues"][0]["code"], json!("not_found"), "{got}");
    // Someone who may not write customers neither sees nor decides it.
    let outsider = h.member_of("user:outsider", &["staff"], &["store:t1:carol"]);
    let got = h
        .call(&outsider, "get_draft", json!({ "draft_id": id }))
        .await;
    assert_eq!(got["issues"][0]["code"], json!("not_found"), "{got}");
    let out = h
        .call(&outsider, "promote_draft", json!({ "draft_id": id }))
        .await;
    assert_eq!(out["issues"][0]["code"], json!("not_found"), "{out}");
    let out = h
        .call(
            &outsider,
            "discard_draft",
            json!({ "draft_id": id, "reason": "no" }),
        )
        .await;
    assert_ne!(out["ok"], json!(true), "{out}");
    assert!(h.mirror.ledger_entry(NEW).unwrap().is_some());

    // A reviewer of the kind who is not an admin sees it ...
    let alice = h.member_of("user:alice", &["editors"], &[ALICE]);
    let bob = h.member_of("user:bob", &["editors"], &[BOB]);
    assert_eq!(h.new_proposal(&bob).await["draft_id"], json!(id));
    // ... the editor of the file still may not accept it ...
    assert_eq!(h.new_proposal(&alice).await["draft_id"], json!(id));
    let out = h
        .call(&alice, "promote_draft", json!({ "draft_id": id }))
        .await;
    assert_eq!(out["issues"][0]["code"], json!("store_editor"), "{out}");
    // ... and another reviewer of the kind accepts it.
    let out = h
        .call(&bob, "promote_draft", json!({ "draft_id": id }))
        .await;
    assert_eq!(out["ok"], json!(true), "{out}");
    assert_eq!(
        h.indexer.read_page_markdown(NEW).await.unwrap(),
        Some(newco("made in the store"))
    );
}

/// A kind reviewer who is not an admin may also reject a new object.
#[tokio::test]
async fn a_reviewer_of_the_kind_rejects_a_new_object() {
    let h = start(None).await;
    h.write_one().await;
    let admin = h.admin();
    h.call(&admin, "store_sync", json!({})).await;
    h.remote.edit(
        &Key::new(TENANT, NEW_REMOTE).unwrap(),
        newco("unwanted"),
        Some(ALICE),
    );
    h.call(&admin, "store_sync", json!({})).await;
    let bob = h.member_of("user:bob", &["editors"], &[BOB]);
    let id = h.new_proposal(&bob).await["draft_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let out = h
        .call(
            &bob,
            "discard_draft",
            json!({ "draft_id": id, "reason": "not a customer" }),
        )
        .await;
    assert_eq!(out["ok"], json!(true), "{out}");
    assert_eq!(out["file_archived"], json!(true), "{out}");
    assert!(h.mirror.ledger_entry(NEW).unwrap().is_none());
}

/// Whoever may review a page may restore it (author decision): a member who
/// may write the page restores it without the admin role; somebody who may
/// not write it is refused (`forbidden`) and nothing is written.
#[tokio::test]
async fn a_reviewer_of_the_page_restores_it_and_nobody_else_does() {
    let h = start(None).await;
    h.write_one().await;
    let admin = h.admin();
    h.call(&admin, "store_sync", json!({})).await;
    h.remote.edit(&remote_key(), "no header\n", Some(ALICE));
    h.call(&admin, "store_sync", json!({})).await;

    let outsider = h.member_of("user:outsider", &["staff"], &[]);
    let out = h
        .rpc(&outsider, "store_restore_page", json!({ "page_id": ACME }))
        .await;
    assert_eq!(out["error"]["data"]["code"], json!("forbidden"), "{out}");
    assert_eq!(
        h.remote.head_body(&remote_key()).unwrap(),
        bytes::Bytes::from_static(b"no header\n"),
        "nothing written"
    );

    // The person who broke the file may restore it too: restoring is not an
    // acceptance.
    let auditor = h.member_of("user:auditor", &["auditors"], &[ALICE]);
    let out = h
        .call(&auditor, "store_restore_page", json!({ "page_id": ACME }))
        .await;
    assert_eq!(out["restored"], json!(true), "{out}");
    assert_eq!(
        h.remote.head_body(&remote_key()).unwrap(),
        bytes::Bytes::from(customer("one"))
    );
    let status = h.call(&admin, "store_status", json!({})).await;
    assert_eq!(status["problems"], json!([]), "{status}");
}

// ---- the identity directory ---------------------------------------------------

/// The questions a [`Directory`] was asked: the bearer and the body.
type Asked = Arc<std::sync::Mutex<Vec<(Option<String>, Value)>>>;

/// A local stand-in for the identity directory: answers each question from
/// `members` (or with `status`, or with a body that is not an answer), and
/// records what it was asked and with which bearer.
#[derive(Clone, Default)]
struct Directory {
    members: Arc<std::sync::Mutex<std::collections::HashMap<String, bool>>>,
    status: Arc<std::sync::Mutex<Option<u16>>>,
    malformed: Arc<std::sync::atomic::AtomicBool>,
    asked: Asked,
}

impl Directory {
    async fn serve(&self) -> String {
        use axum::extract::State;
        use axum::http::{HeaderMap, StatusCode};
        async fn answer(
            State(d): State<Directory>,
            headers: HeaderMap,
            axum::Json(body): axum::Json<Value>,
        ) -> (StatusCode, String) {
            let bearer = headers
                .get("authorization")
                .and_then(|v| v.to_str().ok())
                .map(str::to_owned);
            d.asked.lock().unwrap().push((bearer, body.clone()));
            if let Some(code) = *d.status.lock().unwrap() {
                return (StatusCode::from_u16(code).unwrap(), String::new());
            }
            if d.malformed.load(std::sync::atomic::Ordering::SeqCst) {
                return (StatusCode::OK, "{\"members\": [\"not a map\"]}".to_owned());
            }
            let known = d.members.lock().unwrap().clone();
            let members: serde_json::Map<String, Value> = body["identities"]
                .as_array()
                .unwrap()
                .iter()
                .filter_map(|id| {
                    let id = id.as_str().unwrap();
                    known.get(id).map(|m| (id.to_owned(), json!(m)))
                })
                .collect();
            (StatusCode::OK, json!({ "members": members }).to_string())
        }
        let app = axum::Router::new()
            .route("/members", axum::routing::post(answer))
            .with_state(self.clone());
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
        format!("http://{addr}/members")
    }

    fn set(&self, id: &str, member: bool) {
        self.members.lock().unwrap().insert(id.to_owned(), member);
    }
}

/// With an identity directory configured, an edit nobody filed is accepted
/// only when every editor is a member; a non-member's edit needs a member
/// to file it first; a directory that cannot answer refuses (fail closed,
/// retryable). The bearer comes from the token file and the question names
/// the editors' canonical identities.
#[tokio::test]
async fn the_identity_directory_keeps_edits_of_non_members_from_direct_acceptance() {
    let dir = Directory::default();
    let url = dir.serve().await;
    let token_dir = TempDir::new().unwrap();
    let token_file = token_dir.path().join("directory-token");
    std::fs::write(&token_file, "directory-bearer\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&token_file, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let directory: Arc<dyn escurel_server::store_directory::MembershipDirectory> =
        Arc::new(escurel_server::store_directory::StoreDirectory::new(&url, &token_file).unwrap());
    let h = start_with(None, Some(directory)).await;
    h.write_one().await;
    let admin = h.admin();
    h.call(&admin, "store_sync", json!({})).await;
    h.remote
        .edit(&remote_key(), customer("edited by a guest"), Some(ALICE));
    h.call(&admin, "store_sync", json!({})).await;
    let id = h.store_proposals().await[0]["draft_id"]
        .as_str()
        .unwrap()
        .to_owned();
    let bob = h.member_of("user:bob", &["editors"], &[BOB]);

    // Not a member: refused, whatever the reviewer.
    dir.set(ALICE, false);
    let out = h
        .call(&bob, "promote_draft", json!({ "draft_id": id }))
        .await;
    assert_eq!(
        out["issues"][0]["code"],
        json!("store_editor_not_member"),
        "{out}"
    );
    assert_eq!(out["issues"][0]["retryable"], json!(false), "{out}");
    let (bearer, asked) = dir.asked.lock().unwrap().last().cloned().unwrap();
    assert_eq!(bearer.as_deref(), Some("Bearer directory-bearer"));
    assert_eq!(asked, json!({ "identities": [ALICE] }));

    // The directory down, answering nonsense, or leaving an editor out:
    // refused as unavailable, retryable.
    *dir.status.lock().unwrap() = Some(503);
    let out = h
        .call(&bob, "promote_draft", json!({ "draft_id": id }))
        .await;
    assert_eq!(
        out["issues"][0]["code"],
        json!("store_directory_unavailable"),
        "{out}"
    );
    assert_eq!(out["issues"][0]["retryable"], json!(true), "{out}");
    // A redirect is not followed: the bearer goes to the configured URL only.
    *dir.status.lock().unwrap() = Some(302);
    let out = h
        .call(&bob, "promote_draft", json!({ "draft_id": id }))
        .await;
    assert_eq!(
        out["issues"][0]["code"],
        json!("store_directory_unavailable"),
        "{out}"
    );
    *dir.status.lock().unwrap() = None;
    dir.malformed
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let out = h
        .call(&bob, "promote_draft", json!({ "draft_id": id }))
        .await;
    assert_eq!(
        out["issues"][0]["code"],
        json!("store_directory_unavailable"),
        "{out}"
    );
    dir.malformed
        .store(false, std::sync::atomic::Ordering::SeqCst);
    dir.members.lock().unwrap().clear();
    let out = h
        .call(&bob, "promote_draft", json!({ "draft_id": id }))
        .await;
    assert_eq!(
        out["issues"][0]["code"],
        json!("store_directory_unavailable"),
        "{out}"
    );

    // A member files it under their own name; then another member accepts
    // it, and the directory is not asked again.
    let carol = h.member_of("user:carol", &["editors"], &["store:t1:carol"]);
    let filed = h
        .call(&carol, "file_store_proposal", json!({ "draft_id": id }))
        .await;
    assert_eq!(filed["ok"], json!(true), "{filed}");
    let filed_id = filed["draft"]["draft_id"].as_str().unwrap().to_owned();
    let asked_before = dir.asked.lock().unwrap().len();
    *dir.status.lock().unwrap() = Some(503);
    let out = h
        .call(&bob, "promote_draft", json!({ "draft_id": filed_id }))
        .await;
    assert_eq!(out["ok"], json!(true), "{out}");
    assert_eq!(dir.asked.lock().unwrap().len(), asked_before);
    *dir.status.lock().unwrap() = None;

    // A member's own edit is accepted directly by another member.
    h.remote
        .edit(&remote_key(), customer("edited by a member"), Some(ALICE));
    h.call(&admin, "store_sync", json!({})).await;
    let id = h
        .store_proposals()
        .await
        .into_iter()
        .find(|d| d["status"] == json!("open"))
        .unwrap()["draft_id"]
        .as_str()
        .unwrap()
        .to_owned();
    dir.set(ALICE, true);
    let out = h
        .call(&bob, "promote_draft", json!({ "draft_id": id }))
        .await;
    assert_eq!(out["ok"], json!(true), "{out}");
    assert_eq!(
        h.indexer.read_page_markdown(ACME).await.unwrap(),
        Some(customer("edited by a member"))
    );
}

/// A store proposal as the sync job files it, written straight into the
/// draft table: `editors` named by the store, complete or not.
async fn store_draft(h: &Harness, editors: &[&str], changeset: Option<&str>) -> String {
    let draft = h
        .indexer
        .create_draft(escurel_index::drafts::NewDraft {
            target_page_id: ACME.to_owned(),
            content: customer("from the store"),
            base_sha256: Some(escurel_index::drafts::content_hash(&customer("one"))),
            author: "escurel:store".to_owned(),
            origin: Some(escurel_index::drafts::ORIGIN_STORE.to_owned()),
            editors: editors.iter().map(|e| (*e).to_owned()).collect(),
            editors_complete: true,
            changeset_id: changeset.map(str::to_owned),
            ..escurel_index::drafts::NewDraft::default()
        })
        .await
        .unwrap();
    draft.draft_id
}

/// With a directory configured, a store proposal that names no editor at
/// all is not accepted directly: nobody can be confirmed as a member.
#[tokio::test]
async fn a_store_proposal_naming_no_editor_is_refused_with_a_directory() {
    let dir = Directory::default();
    let url = dir.serve().await;
    let token_dir = TempDir::new().unwrap();
    let token_file = token_dir.path().join("directory-token");
    std::fs::write(&token_file, "directory-bearer\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&token_file, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let directory: Arc<dyn escurel_server::store_directory::MembershipDirectory> =
        Arc::new(escurel_server::store_directory::StoreDirectory::new(&url, &token_file).unwrap());
    let h = start_with(None, Some(directory)).await;
    h.write_one().await;
    let id = store_draft(&h, &[], None).await;
    let bob = h.member_of("user:bob", &["editors"], &[BOB]);
    let out = h
        .call(&bob, "promote_draft", json!({ "draft_id": id }))
        .await;
    assert_eq!(
        out["issues"][0]["code"],
        json!("store_editors_incomplete"),
        "{out}"
    );
    assert!(dir.asked.lock().unwrap().is_empty(), "nobody to ask about");
    assert_eq!(
        h.indexer.read_page_markdown(ACME).await.unwrap(),
        Some(customer("one"))
    );
}

/// An open store proposal is decided on its own: a changeset that holds one
/// is neither promoted nor discarded as a whole. Decided alone, it no longer
/// holds the changeset up, and a retry answers `already_decided`.
#[tokio::test]
async fn a_changeset_holding_a_store_proposal_is_refused_until_it_is_decided() {
    let h = start(None).await;
    h.write_one().await;
    let store = store_draft(&h, &[ALICE], Some("cs-store")).await;
    let member = h
        .indexer
        .create_draft(escurel_index::drafts::NewDraft {
            target_page_id: NEW.to_owned(),
            content: newco("from a run"),
            base_sha256: Some(String::new()),
            author: "user:writer".to_owned(),
            changeset_id: Some("cs-store".to_owned()),
            ..escurel_index::drafts::NewDraft::default()
        })
        .await
        .unwrap();
    let bob = h.member_of("user:bob", &["editors"], &[BOB]);
    for tool in ["promote_changeset", "discard_changeset"] {
        let out = h
            .call(
                &bob,
                tool,
                json!({ "changeset_id": "cs-store", "reason": "no" }),
            )
            .await;
        assert_eq!(
            out["issues"][0]["code"],
            json!("store_proposal_in_changeset"),
            "{tool}: {out}"
        );
    }
    assert_eq!(
        h.indexer.read_page_markdown(ACME).await.unwrap(),
        Some(customer("one"))
    );

    // Decided alone, as the refusal suggests (recorded straight in the
    // draft table: no store edit backs this proposal, and no tool puts a
    // store proposal into a changeset): the changeset goes through.
    assert!(
        h.indexer
            .close_draft(&store, "discarded", "user:bob", "not now")
            .await
            .unwrap()
    );
    let out = h
        .call(
            &bob,
            "promote_changeset",
            json!({ "changeset_id": "cs-store" }),
        )
        .await;
    assert_eq!(out["ok"], json!(true), "{out}");
    assert_eq!(
        h.indexer.read_page_markdown(NEW).await.unwrap(),
        Some(newco("from a run")),
        "{}",
        member.draft_id
    );
    // A retry answers as for any decided changeset.
    let out = h
        .call(
            &bob,
            "promote_changeset",
            json!({ "changeset_id": "cs-store" }),
        )
        .await;
    assert_eq!(out["ok"], json!(true), "{out}");
    assert_eq!(out["already_decided"], json!(true), "{out}");
    let out = h
        .call(
            &bob,
            "discard_changeset",
            json!({ "changeset_id": "cs-store", "reason": "again" }),
        )
        .await;
    assert_eq!(out["ok"], json!(true), "{out}");
    assert_eq!(out["discarded"], json!(0), "{out}");
}

/// `store_seed` is an admin tool. Its answer says what was copied, and why
/// nothing was when no copy is owed (`skipped`).
#[tokio::test]
async fn store_seed_answers_for_an_admin_only() {
    let h = start(None).await;
    let member = h.member("user:writer", None);
    let refused = h.rpc(&member, "store_seed", json!({})).await;
    assert!(refused.get("error").is_some(), "{refused}");

    // A page that came into the working copy without a write (a folder
    // claimed while the working copy was empty): the copy takes it over.
    escurel_storage::sequenced::sequenced(ACME, h.indexer.update_page(ACME, &customer("one")))
        .await
        .unwrap();
    let admin = h.admin();
    let out = h.call(&admin, "store_seed", json!({})).await;
    assert_eq!(out["finished"], json!(true), "{out}");
    assert_eq!(out["copied"], json!([ACME]), "{out}");
    assert_eq!(out["in_progress"], json!(false), "{out}");
    assert!(out["skipped"].is_null(), "{out}");
    assert_eq!(
        h.remote.head_body(&remote_key()).unwrap(),
        bytes::Bytes::from(customer("one"))
    );
    let out = h.call(&admin, "store_seed", json!({})).await;
    assert_eq!(out["finished"], json!(true), "{out}");
    assert!(
        out["skipped"]
            .as_str()
            .is_some_and(|w| w.contains("no first copy is owed")),
        "{out}"
    );
}

/// A machine token is never a reviewer: even one that may write the page
/// may not restore it without the admin role.
#[tokio::test]
async fn a_machine_token_that_may_write_the_page_may_not_restore_it() {
    let h = start(None).await;
    h.write_one().await;
    let admin = h.admin();
    h.call(&admin, "store_sync", json!({})).await;
    h.remote.edit(&remote_key(), "no header\n", Some(ALICE));
    h.call(&admin, "store_sync", json!({})).await;
    let agent = h
        .process
        .mint_token_narrowed(TENANT, "customer", &["editors"]);
    let out = h
        .rpc(&agent, "store_restore_page", json!({ "page_id": ACME }))
        .await;
    assert_eq!(out["error"]["data"]["code"], json!("forbidden"), "{out}");
    assert_eq!(
        h.remote.head_body(&remote_key()).unwrap(),
        bytes::Bytes::from_static(b"no header\n"),
        "nothing written"
    );
}

/// The recovery the refusal of a store proposal with no known editor
/// names: a member files it under their own name, another member accepts
/// it, and the directory is not asked.
#[tokio::test]
async fn an_editorless_store_proposal_is_accepted_once_a_member_files_it() {
    let dir = Directory::default();
    let url = dir.serve().await;
    let token_dir = TempDir::new().unwrap();
    let token_file = token_dir.path().join("directory-token");
    std::fs::write(&token_file, "directory-bearer\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&token_file, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let directory: Arc<dyn escurel_server::store_directory::MembershipDirectory> =
        Arc::new(escurel_server::store_directory::StoreDirectory::new(&url, &token_file).unwrap());
    let h = start_with(None, Some(directory)).await;
    h.write_one().await;
    let admin = h.admin();
    h.call(&admin, "store_sync", json!({})).await;
    h.remote
        .edit(&remote_key(), customer("edited by nobody known"), None);
    h.call(&admin, "store_sync", json!({})).await;
    let proposal = h.store_proposals().await[0].clone();
    assert_eq!(proposal["editors"], json!([]), "{proposal}");
    let id = proposal["draft_id"].as_str().unwrap().to_owned();
    let bob = h.member_of("user:bob", &["editors"], &[BOB]);
    let out = h
        .call(&bob, "promote_draft", json!({ "draft_id": id }))
        .await;
    assert_eq!(
        out["issues"][0]["code"],
        json!("store_editors_incomplete"),
        "{out}"
    );
    let carol = h.member_of("user:carol", &["editors"], &["store:t1:carol"]);
    let filed = h
        .call(&carol, "file_store_proposal", json!({ "draft_id": id }))
        .await;
    assert_eq!(filed["ok"], json!(true), "{filed}");
    let filed_id = filed["draft"]["draft_id"].as_str().unwrap().to_owned();
    let out = h
        .call(&bob, "promote_draft", json!({ "draft_id": filed_id }))
        .await;
    assert_eq!(out["ok"], json!(true), "{out}");
    assert!(dir.asked.lock().unwrap().is_empty(), "nobody to ask about");
    assert_eq!(
        h.indexer.read_page_markdown(ACME).await.unwrap(),
        Some(customer("edited by nobody known"))
    );
}
