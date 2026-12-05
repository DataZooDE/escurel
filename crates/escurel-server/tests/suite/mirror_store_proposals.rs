//! Store proposals: a direct edit of a mirrored page in the remote store is a
//! draft of origin `store`, decided in review like any other proposal, under
//! the one four-eyes rule (`docs/spec/storage.md` §"Store proposals").
//!
//! * The edit is found where a write runs into it, saved, and filed with its
//!   editors and whether they are complete; the page stays locked until it is
//!   decided.
//! * Accepting it unchanged makes the working copy take it over, with no
//!   remote write; accepting with changes writes the correction back,
//!   conditional on the version the reviewer saw; rejecting it writes the
//!   accepted version back.
//! * Whoever edited may not accept the edit: editors are matched against the
//!   reviewer's verified identities (a signed claim). Without them, or with an
//!   incomplete editor list that no member filed, the edit cannot be
//!   accepted.
//! * A write of a mirrored page needs a base.
//!
//! Real gateway, real DuckDB, real `FsStore` working copy behind the
//! sequencing guard, real OIDC. The remote store is the in-process fake.

use std::sync::Arc;
use std::time::Duration;

use duckdb::Connection;
use escurel_embed::{Embedder, ZeroEmbedder};
use escurel_index::{Indexer, Migrator};
use escurel_mirror::{FileState, Mirror, MirrorOptions, MirrorScope};
use escurel_server::WriteAclMode;
use escurel_storage::remote::fake::FakeRemoteStore;
use escurel_storage::{FsStore, Key, LaneStore, SequencedLaneStore};
use escurel_test_support::{AuthMode, ConfigOverrides, EscurelProcess, Opts};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tempfile::TempDir;

const TENANT: &str = "acme";
const CUSTOMER_SKILL: &str = "---\nkind: skill\nid: customer\ndescription: A customer.\n\
    acl:\n  read: [public]\n  create: [editors]\n  update: [editors]\n---\n# customer\n";
const ACME: &str = "markdown/instances/customer/acme.md";
const REMOTE: &str = "customer/acme.md";
const ALICE: &str = "store:t1:alice";
const BOB: &str = "store:t1:bob";
const CAROL: &str = "store:t1:carol";

fn customer(text: &str) -> String {
    format!("---\nkind: instance\nskill: customer\nid: acme\n---\n# acme\n{text}\n")
}

fn sha(s: &str) -> String {
    format!("{:x}", Sha256::digest(s.as_bytes()))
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

async fn start() -> Harness {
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
            write_acl: Some(WriteAclMode::Enforce),
            // Sessions exist (a draft session on a store proposal is refused).
            live_crdt: true,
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
    /// A member of `editors` named `subject`, with verified identities `ids`
    /// in the remote store when given.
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

    /// The tool's structured result; panics on a JSON-RPC error.
    async fn call(&self, token: &str, tool: &str, args: Value) -> Value {
        let out = self.rpc(token, tool, args).await;
        assert!(out.get("error").is_none(), "{tool}: {out}");
        out["result"]["structuredContent"].clone()
    }

    async fn working_copy(&self) -> Option<String> {
        self.indexer.read_page_markdown(ACME).await.unwrap()
    }

    /// "one" accepted (written by a member), then a direct edit "theirs" by
    /// `editor`, found by the member's next write, which is refused.
    async fn edited(&self, editor: Option<&str>) {
        let writer = self.member("user:writer", None);
        let one = customer("one");
        let out = self
            .call(
                &writer,
                "update_page",
                json!({ "page_id": ACME, "content": one, "base_sha256": "" }),
            )
            .await;
        assert_eq!(out["ok"], json!(true), "{out}");
        self.remote.edit(&remote_key(), customer("theirs"), editor);
        let out = self
            .rpc(
                &writer,
                "update_page",
                json!({ "page_id": ACME, "content": customer("ours"), "base_sha256": sha(&one) }),
            )
            .await;
        assert_eq!(
            out["error"]["data"]["code"],
            json!("store_changed"),
            "{out}"
        );
    }

    /// The open store proposal of the page, as `list_drafts` shows it.
    async fn proposal(&self) -> Value {
        let token = self.member("user:viewer", None);
        let listed = self.call(&token, "list_drafts", json!({})).await;
        let found: Vec<Value> = listed["drafts"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|d| d["origin"] == json!("store") && d["target_page_id"] == json!(ACME))
            .cloned()
            .collect();
        assert_eq!(found.len(), 1, "one open store proposal: {listed}");
        found[0].clone()
    }
}

fn issue_code(out: &Value) -> Option<&str> {
    out["issues"][0]["code"].as_str()
}

#[tokio::test]
async fn a_direct_edit_becomes_a_store_proposal_with_its_editors() {
    let h = start().await;
    h.edited(Some(ALICE)).await;
    let p = h.proposal().await;
    assert_eq!(p["content"], json!(customer("theirs")));
    assert_eq!(p["editors"], json!([ALICE]));
    assert_eq!(p["editors_complete"], json!(true));
    assert_eq!(p["base_sha256"], json!(sha(&customer("one"))));
    // The reviewer is told before that rejecting writes back.
    assert!(
        p["on_discard"]
            .as_str()
            .is_some_and(|s| s.contains("written back")),
        "{p}"
    );
    assert_eq!(h.working_copy().await, Some(customer("one")));
    let row = h.mirror.ledger_entry(ACME).unwrap().unwrap();
    assert_eq!(row.state, FileState::Edited);
    assert_eq!(row.open_proposal.as_deref(), p["draft_id"].as_str());
}

#[tokio::test]
async fn the_editor_may_not_accept_their_own_edit_and_another_person_takes_it_over() {
    let h = start().await;
    h.edited(Some(ALICE)).await;
    let id = h.proposal().await["draft_id"].as_str().unwrap().to_owned();
    // Alice, under another subject, is still the editor: her verified
    // identity is matched, not her subject.
    let alice = h.member("user:alice-2", Some(&[ALICE]));
    let out = h
        .call(&alice, "promote_draft", json!({ "draft_id": id }))
        .await;
    assert_eq!(issue_code(&out), Some("store_editor"), "{out}");
    // A member without verified identities cannot accept a store proposal.
    let anonymous = h.member("user:dave", None);
    let out = h
        .call(&anonymous, "promote_draft", json!({ "draft_id": id }))
        .await;
    assert_eq!(issue_code(&out), Some("identities_required"), "{out}");

    let writes = h.remote.write_calls();
    let bob = h.member("user:bob", Some(&[BOB]));
    let out = h
        .call(&bob, "promote_draft", json!({ "draft_id": id }))
        .await;
    assert_eq!(out["ok"], json!(true), "{out}");
    assert_eq!(h.remote.write_calls(), writes, "no remote write");
    assert_eq!(h.working_copy().await, Some(customer("theirs")));
    let row = h.mirror.ledger_entry(ACME).unwrap().unwrap();
    assert_eq!(row.state, FileState::InStep);
    assert_eq!(row.accepted_sha256, sha(&customer("theirs")));
    assert_eq!(row.accepted_version, "2");
    assert!(row.open_proposal.is_none());
    let draft = h.call(&bob, "get_draft", json!({ "draft_id": id })).await;
    assert_eq!(draft["draft"]["status"], json!("promoted"), "{draft}");
    // The page is writable again on the accepted version.
    let out = h
        .call(
            &bob,
            "update_page",
            json!({ "page_id": ACME, "content": customer("three"),
                    "base_sha256": sha(&customer("theirs")) }),
        )
        .await;
    assert_eq!(out["ok"], json!(true), "{out}");
}

#[tokio::test]
async fn an_edit_with_unknown_editors_is_filed_by_a_member_and_accepted_by_another() {
    let h = start().await;
    h.edited(None).await;
    let p = h.proposal().await;
    assert_eq!(p["editors_complete"], json!(false), "{p}");
    let id = p["draft_id"].as_str().unwrap().to_owned();
    let bob = h.member("user:bob", Some(&[BOB]));
    let out = h
        .call(&bob, "promote_draft", json!({ "draft_id": id }))
        .await;
    assert_eq!(issue_code(&out), Some("store_editors_incomplete"), "{out}");

    let carol = h.member("user:carol", Some(&[CAROL]));
    let filed = h
        .call(&carol, "file_store_proposal", json!({ "draft_id": id }))
        .await;
    assert_eq!(filed["ok"], json!(true), "{filed}");
    assert_eq!(filed["draft"]["filed_by"], json!("user:carol"));
    assert_eq!(filed["draft"]["editors"], json!([CAROL]));
    // The member who filed it is one of the people involved.
    let out = h
        .call(&carol, "promote_draft", json!({ "draft_id": id }))
        .await;
    assert!(
        matches!(issue_code(&out), Some("self_review" | "store_editor")),
        "{out}"
    );
    let out = h
        .call(&bob, "promote_draft", json!({ "draft_id": id }))
        .await;
    assert_eq!(out["ok"], json!(true), "{out}");
    assert_eq!(h.working_copy().await, Some(customer("theirs")));
}

#[tokio::test]
async fn rejecting_writes_the_accepted_version_back_and_needs_review_authority() {
    let h = start().await;
    h.edited(Some(ALICE)).await;
    let id = h.proposal().await["draft_id"].as_str().unwrap().to_owned();
    // Someone who may read the page but not write it may not reject.
    let reader = h
        .process
        .mint_token_with_groups(TENANT, "user:reader", &["readers"], false);
    let out = h
        .call(
            &reader,
            "discard_draft",
            json!({ "draft_id": id, "reason": "no" }),
        )
        .await;
    assert_eq!(out["ok"], json!(false), "{out}");
    assert_eq!(issue_code(&out), Some("not_reviewer"), "{out}");
    assert_eq!(
        h.remote.head_body(&remote_key()).as_deref(),
        Some(customer("theirs").as_bytes())
    );
    // Anyone who may review the page may restore its accepted version, the
    // editor too.
    let alice = h.member("user:alice", Some(&[ALICE]));
    let out = h
        .call(
            &alice,
            "discard_draft",
            json!({ "draft_id": id, "reason": "wrong file" }),
        )
        .await;
    assert_eq!(out["ok"], json!(true), "{out}");
    assert_eq!(out["written_back"], json!(true), "{out}");
    assert_eq!(
        h.remote.head_body(&remote_key()).as_deref(),
        Some(customer("one").as_bytes()),
        "the accepted version is written back"
    );
    assert_eq!(h.remote.version_count(&remote_key()), 3);
    assert_eq!(h.working_copy().await, Some(customer("one")));
    let row = h.mirror.ledger_entry(ACME).unwrap().unwrap();
    assert_eq!(row.state, FileState::InStep);
    assert_eq!(row.accepted_version, "3");
    let draft = h.call(&alice, "get_draft", json!({ "draft_id": id })).await;
    assert_eq!(draft["draft"]["status"], json!("discarded"), "{draft}");
    assert_eq!(draft["draft"]["reason"], json!("wrong file"));
}

#[tokio::test]
async fn accepting_with_changes_writes_the_correction_back() {
    let h = start().await;
    h.edited(Some(ALICE)).await;
    let id = h.proposal().await["draft_id"].as_str().unwrap().to_owned();
    let bob = h.member("user:bob", Some(&[BOB]));
    let corrected = customer("theirs, corrected");
    let out = h
        .call(
            &bob,
            "promote_draft",
            json!({ "draft_id": id, "content": corrected }),
        )
        .await;
    assert_eq!(out["ok"], json!(true), "{out}");
    assert_eq!(
        h.remote.head_body(&remote_key()).as_deref(),
        Some(corrected.as_bytes())
    );
    assert_eq!(h.working_copy().await, Some(corrected.clone()));
    let row = h.mirror.ledger_entry(ACME).unwrap().unwrap();
    assert_eq!(row.state, FileState::InStep);
    assert_eq!(row.accepted_sha256, sha(&corrected));
}

#[tokio::test]
async fn a_proposal_changed_again_before_review_is_replaced_with_every_editor() {
    let h = start().await;
    h.edited(Some(ALICE)).await;
    let first = h.proposal().await["draft_id"].as_str().unwrap().to_owned();
    h.remote
        .edit(&remote_key(), customer("theirs again"), Some(CAROL));
    // The rejection runs into the newer version: nothing is written back.
    let bob = h.member("user:bob", Some(&[BOB]));
    let out = h
        .rpc(&bob, "discard_draft", json!({ "draft_id": first }))
        .await;
    assert_eq!(
        out["error"]["data"]["code"],
        json!("store_changed"),
        "{out}"
    );
    assert_eq!(
        h.remote.head_body(&remote_key()).as_deref(),
        Some(customer("theirs again").as_bytes())
    );
    let p = h.proposal().await;
    assert_ne!(p["draft_id"], json!(first), "replaced");
    assert_eq!(p["content"], json!(customer("theirs again")));
    assert_eq!(p["editors"], json!([ALICE, CAROL]), "{p}");
    let old = h
        .call(&bob, "get_draft", json!({ "draft_id": first }))
        .await;
    assert_eq!(old["draft"]["status"], json!("discarded"), "{old}");
    // Alice edited the first version: she may not accept the second either.
    let alice = h.member("user:alice", Some(&[ALICE]));
    let out = h
        .call(
            &alice,
            "promote_draft",
            json!({ "draft_id": p["draft_id"] }),
        )
        .await;
    assert_eq!(issue_code(&out), Some("store_editor"), "{out}");
    let out = h
        .call(&bob, "promote_draft", json!({ "draft_id": p["draft_id"] }))
        .await;
    assert_eq!(out["ok"], json!(true), "{out}");
    assert_eq!(h.working_copy().await, Some(customer("theirs again")));
}

#[tokio::test]
async fn a_member_draft_stays_open_beside_a_store_proposal_and_waits_for_it() {
    let h = start().await;
    let writer = h.member("user:writer", None);
    let one = customer("one");
    let out = h
        .call(
            &writer,
            "update_page",
            json!({ "page_id": ACME, "content": one, "base_sha256": "" }),
        )
        .await;
    assert_eq!(out["ok"], json!(true), "{out}");
    let made = h
        .call(
            &writer,
            "create_draft",
            json!({ "target_page_id": ACME, "content": customer("member"),
                    "base_sha256": sha(&one) }),
        )
        .await;
    assert_eq!(made["ok"], json!(true), "{made}");
    assert_eq!(made["draft"]["origin"], json!("member"));
    let member_draft = made["draft"]["draft_id"].as_str().unwrap().to_owned();
    h.remote
        .edit(&remote_key(), customer("theirs"), Some(ALICE));
    // The member draft runs into the edit and cannot land while it is undecided.
    let bob = h.member("user:bob", Some(&[BOB]));
    let out = h
        .rpc(&bob, "promote_draft", json!({ "draft_id": member_draft }))
        .await;
    assert_eq!(
        out["error"]["data"]["code"],
        json!("store_changed"),
        "{out}"
    );
    let p = h.proposal().await;
    let draft = h
        .call(&bob, "get_draft", json!({ "draft_id": member_draft }))
        .await;
    assert_eq!(draft["draft"]["status"], json!("open"), "both stay open");
    // A draft session on a store proposal is refused: corrections go through
    // accepting with changes.
    let out = h
        .rpc(&bob, "open_session", json!({ "draft_id": p["draft_id"] }))
        .await;
    assert!(out.get("error").is_some(), "{out}");
    assert!(out.to_string().contains("store proposal"), "{out}");
}

#[tokio::test]
async fn a_write_of_a_mirrored_page_without_a_base_is_refused() {
    let h = start().await;
    let writer = h.member("user:writer", None);
    let out = h
        .call(
            &writer,
            "update_page",
            json!({ "page_id": ACME, "content": customer("one") }),
        )
        .await;
    assert_eq!(out["ok"], json!(false), "{out}");
    assert_eq!(issue_code(&out), Some("base_required"), "{out}");
    assert_eq!(h.working_copy().await, None);
    assert_eq!(h.remote.write_calls(), 0);
    // The create sentinel is a base.
    let out = h
        .call(
            &writer,
            "update_page",
            json!({ "page_id": ACME, "content": customer("one"), "base_sha256": "" }),
        )
        .await;
    assert_eq!(out["ok"], json!(true), "{out}");
}
