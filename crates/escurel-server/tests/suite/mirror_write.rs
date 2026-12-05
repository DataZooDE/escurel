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
    let out = update(&h, ACME, &one, Some("")).await;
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

/// A page id with an empty path segment names the mirrored file on disk but
/// not in the mirror's scope. It is refused, and neither the working copy nor
/// the remote store changes.
#[tokio::test]
async fn an_alias_of_a_mirrored_page_with_an_empty_segment_is_refused() {
    let h = start().await;
    let one = customer("acme", "one");
    assert!(ok(&update(&h, ACME, &one, Some("")).await));
    let before = remote_state(&h);
    for alias in [
        "markdown/instances/customer//acme.md",
        "markdown/instances//customer/acme.md",
    ] {
        let out = update(&h, alias, &customer("acme", "past the mirror"), None).await;
        assert!(!ok(&out), "{alias}: {out}");
        assert_eq!(
            working_copy(&h, ACME).await.as_deref(),
            Some(one.as_str()),
            "{alias}"
        );
        assert_eq!(remote_state(&h), before, "{alias}: the remote store");
    }
    assert!(h.mirror.journal().unwrap().is_empty());
}

#[tokio::test]
async fn a_direct_edit_answers_store_changed_and_keeps_the_working_copy() {
    let h = start().await;
    let one = customer("acme", "one");
    assert!(ok(&update(&h, ACME, &one, Some("")).await));
    h.remote.edit(
        &remote_key("customer/acme.md"),
        customer("acme", "edited in the remote store"),
        Some("someone"),
    );
    let out = update(&h, ACME, &customer("acme", "ours"), Some(&sha(&one))).await;
    assert_eq!(out["error"]["data"]["code"], "store_changed", "{out}");
    assert_eq!(out["error"]["data"]["retryable"], false, "{out}");
    assert_eq!(working_copy(&h, ACME).await.as_deref(), Some(one.as_str()));
    // The edit is recorded: the row is `edited`, and the next write is refused
    // without a round trip to the remote store.
    let row = h.mirror.ledger_entry(ACME).unwrap().unwrap();
    assert_eq!(row.state, FileState::Edited);
    assert_eq!(row.observed_version, "2");
    let calls = h.remote.write_calls();
    let out = update(&h, ACME, &customer("acme", "again"), Some(&sha(&one))).await;
    assert_eq!(out["error"]["data"]["code"], "store_changed", "{out}");
    assert_eq!(h.remote.write_calls(), calls);
}

#[tokio::test]
async fn an_unreachable_store_answers_store_unavailable_and_the_next_write_recovers() {
    let h = start().await;
    let one = customer("acme", "one");
    assert!(ok(&update(&h, ACME, &one, Some("")).await));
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
    assert!(ok(&update(&h, ACME, &one, Some("")).await));
    let hold = h.remote.hold_next(HoldPoint::BeforeApply);
    let h2 = Arc::clone(&h);
    let base = sha(&one);
    let held =
        tokio::spawn(async move { update(&h2, ACME, &customer("acme", "two"), Some(&base)).await });
    hold.arrived().await;
    // Another page writes while the first write waits in the remote store.
    let beta = tokio::time::timeout(
        Duration::from_secs(20),
        update(&h, BETA, &customer("beta", "b"), Some("")),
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

/// What the remote store holds: every path with its newest bytes, and how
/// many writes reached it.
type RemoteState = (Vec<(String, Option<Vec<u8>>)>, usize);

fn remote_state(h: &Harness) -> RemoteState {
    let files = h
        .remote
        .paths()
        .into_iter()
        .map(|p| {
            let body = h.remote.head_body(&remote_key(&p)).map(|b| b.to_vec());
            (p, body)
        })
        .collect();
    (files, h.remote.write_calls())
}

/// A gzipped tar of `entries` (paths relative to the tenant's `markdown/`),
/// base64, as `tenant_export` makes it.
fn tarball(entries: &[(&str, &str)]) -> String {
    use base64::Engine as _;
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    {
        let mut tar = tar::Builder::new(&mut gz);
        for (path, body) in entries {
            let mut header = tar::Header::new_gnu();
            header.set_size(body.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            tar.append_data(&mut header, path, body.as_bytes()).unwrap();
        }
        tar.finish().unwrap();
    }
    base64::engine::general_purpose::STANDARD.encode(gz.finish().unwrap())
}

/// Every operation that is not on the write sequence yet refuses a mirrored
/// page with `store_unsequenced` before it writes anything: the working copy
/// and the remote store are both unchanged afterwards.
#[tokio::test]
async fn a_mirrored_page_written_outside_the_sequence_is_refused() {
    let h = start().await;
    let one = customer("acme", "one");
    assert!(ok(&update(&h, ACME, &one, Some("")).await));
    let note = "---\nkind: instance\nskill: note\nid: n1\n---\n# n1\nlocal\n";
    assert!(ok(&update(&h, NOTE, note, None).await));
    let admin = h
        .process
        .mint_token_with_sub(TENANT, Role::Admin, "test-admin");
    let moved_out = "markdown/instances/note/moved.md";
    let moved_in = "markdown/instances/customer/gamma.md";
    let before = remote_state(&h);

    for (tool, args) in [
        ("delete_page", json!({ "page_id": ACME })),
        // A move writes both ends: refused when either is mirrored, before
        // the destination is written.
        ("move_page", json!({ "from": ACME, "to": moved_out })),
        ("move_page", json!({ "from": NOTE, "to": moved_in })),
        ("migrate_kind", json!({ "apply": true })),
        (
            "tenant_import",
            json!({
                "tenant_id": TENANT,
                "tarball_b64": tarball(&[(
                    "instances/customer/acme.md",
                    &customer("acme", "imported"),
                )]),
            }),
        ),
    ] {
        let out = rpc(&h, &admin, tool, args).await;
        assert_eq!(
            out["error"]["data"]["code"], "store_unsequenced",
            "{tool}: {out}"
        );
        assert_eq!(
            working_copy(&h, ACME).await.as_deref(),
            Some(one.as_str()),
            "{tool}"
        );
        assert_eq!(
            working_copy(&h, NOTE).await.as_deref(),
            Some(note),
            "{tool}"
        );
        assert_eq!(working_copy(&h, moved_out).await, None, "{tool}");
        assert_eq!(working_copy(&h, moved_in).await, None, "{tool}");
        assert_eq!(remote_state(&h), before, "{tool}: the remote store");
    }
    // A dry run of `migrate_kind` only reads: answered as before.
    let dry = rpc(&h, &admin, "migrate_kind", json!({ "apply": false })).await;
    assert!(dry.get("error").is_none(), "{dry}");

    // `purge_page` of an archived mirrored page: the archive is a write
    // through the sequence, the purge is not.
    let archived = one.replace("id: acme\n", "id: acme\narchived: true\n");
    assert!(ok(&update(&h, ACME, &archived, Some(&sha(&one))).await));
    let before = remote_state(&h);
    let out = rpc(&h, &admin, "purge_page", json!({ "page_id": ACME })).await;
    assert_eq!(out["error"]["data"]["code"], "store_unsequenced", "{out}");
    assert_eq!(
        working_copy(&h, ACME).await.as_deref(),
        Some(archived.as_str())
    );
    assert_eq!(remote_state(&h), before, "purge_page: the remote store");
}

/// A branch merge whose tombstone would delete a mirrored page is refused
/// before any of the branch lands, not after its edits did.
#[tokio::test]
async fn a_branch_merge_deleting_a_mirrored_page_is_refused_before_anything_lands() {
    let h = start_with(true).await;
    let acme = customer("acme", "one");
    let beta = customer("beta", "b");
    assert!(ok(&update(&h, ACME, &acme, Some("")).await));
    assert!(ok(&update(&h, BETA, &beta, Some("")).await));
    let token = h.process.mint_token(TENANT, Role::Agent);
    let made = rpc(&h, &token, "create_branch", json!({ "name": "ready" })).await;
    assert!(made.get("error").is_none(), "{made}");
    let edit = rpc(
        &h,
        &token,
        "update_page",
        json!({ "page_id": ACME, "content": customer("acme", "merged"), "branch": "ready" }),
    )
    .await;
    assert!(ok(&edit), "{edit}");
    let tomb = rpc(
        &h,
        &token,
        "delete_page",
        json!({ "page_id": BETA, "branch": "ready" }),
    )
    .await;
    assert!(ok(&tomb), "{tomb}");
    let before = remote_state(&h);
    let reviewer = h
        .process
        .mint_token_with_sub(TENANT, Role::Admin, "test-reviewer");
    let merged = rpc(&h, &reviewer, "merge_branch", json!({ "name": "ready" })).await;
    assert_eq!(
        merged["error"]["data"]["code"], "store_unsequenced",
        "{merged}"
    );
    assert_eq!(working_copy(&h, ACME).await.as_deref(), Some(acme.as_str()));
    assert_eq!(working_copy(&h, BETA).await.as_deref(), Some(beta.as_str()));
    assert_eq!(remote_state(&h), before);
}

/// A branch merge edits and creates mirrored pages through the write
/// sequence: every member write names its base (a version to merge on, or the
/// page as it stands), so a mirrored page's base requirement never refuses a
/// merge half-way.
#[tokio::test]
async fn a_branch_merge_editing_and_creating_mirrored_pages_lands_through_the_sequence() {
    for live_crdt in [false, true] {
        let h = start_with(live_crdt).await;
        let acme = customer("acme", "one");
        assert!(ok(&update(&h, ACME, &acme, Some("")).await));
        let token = h.process.mint_token(TENANT, Role::Agent);
        let made = rpc(&h, &token, "create_branch", json!({ "name": "ready" })).await;
        assert!(made.get("error").is_none(), "{made}");
        for (page, content) in [
            (ACME, customer("acme", "merged")),
            (BETA, customer("beta", "new")),
        ] {
            let edit = rpc(
                &h,
                &token,
                "update_page",
                json!({ "page_id": page, "content": content, "branch": "ready" }),
            )
            .await;
            assert!(ok(&edit), "{edit}");
        }
        let reviewer = h
            .process
            .mint_token_with_sub(TENANT, Role::Admin, "test-reviewer");
        let merged = rpc(&h, &reviewer, "merge_branch", json!({ "name": "ready" })).await;
        assert!(ok(&merged), "live_crdt={live_crdt}: {merged}");
        for (page, path, text) in [
            (ACME, "customer/acme.md", "merged"),
            (BETA, "customer/beta.md", "new"),
        ] {
            let landed = working_copy(&h, page).await.unwrap_or_default();
            assert!(landed.contains(text), "live_crdt={live_crdt}: {landed}");
            assert_eq!(
                h.remote.head_body(&remote_key(path)).as_deref(),
                Some(landed.as_bytes()),
                "live_crdt={live_crdt}: the remote store holds what landed"
            );
        }
    }
}

/// A changeset's members are promoted one by one through `promote_draft`,
/// so a mirrored member lands through the write sequence.
#[tokio::test]
async fn a_changeset_member_of_a_mirrored_kind_lands_through_the_sequence() {
    let h = start().await;
    let one = customer("acme", "one");
    assert!(ok(&update(&h, ACME, &one, Some("")).await));
    let author = h.process.mint_token(TENANT, Role::Agent);
    let drafted = customer("acme", "from a changeset");
    let created = rpc(
        &h,
        &author,
        "create_draft",
        json!({
            "target_page_id": ACME,
            "content": drafted,
            "base_sha256": sha(&one),
            "new_changeset": true,
        }),
    )
    .await;
    let changeset = created["result"]["structuredContent"]["draft"]["changeset_id"]
        .as_str()
        .unwrap_or_else(|| panic!("create_draft: {created}"))
        .to_owned();
    let reviewer = h
        .process
        .mint_token_with_sub(TENANT, Role::Agent, "test-reviewer");
    let promoted = rpc(
        &h,
        &reviewer,
        "promote_changeset",
        json!({ "changeset_id": changeset }),
    )
    .await;
    assert!(ok(&promoted), "{promoted}");
    assert_eq!(
        h.remote
            .head_body(&remote_key("customer/acme.md"))
            .as_deref(),
        Some(drafted.as_bytes())
    );
    assert_eq!(
        working_copy(&h, ACME).await.as_deref(),
        Some(drafted.as_str())
    );
}

#[tokio::test]
async fn a_promoted_draft_of_a_mirrored_page_lands_through_the_sequence() {
    let h = start().await;
    let one = customer("acme", "one");
    assert!(ok(&update(&h, ACME, &one, Some("")).await));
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
    assert!(ok(&update(&h, ACME, base, Some("")).await));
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

/// A draft whose promotion is in its remote step cannot be discarded: the
/// discard is answered `store_changed`, the promotion lands and closes the
/// draft as promoted. No "discarded but landed" record.
#[tokio::test]
async fn a_draft_cannot_be_discarded_while_its_promotion_is_in_flight() {
    let h = Arc::new(start().await);
    let one = customer("acme", "one");
    assert!(ok(&update(&h, ACME, &one, Some("")).await));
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
    let hold = h.remote.hold_next(HoldPoint::BeforeApply);
    let promotion = {
        let (h, reviewer, draft_id) = (Arc::clone(&h), reviewer.clone(), draft_id.clone());
        tokio::spawn(async move {
            rpc(
                &h,
                &reviewer,
                "promote_draft",
                json!({ "draft_id": draft_id }),
            )
            .await
        })
    };
    hold.arrived().await;
    let discarded = rpc(
        &h,
        &author,
        "discard_draft",
        json!({ "draft_id": draft_id, "reason": "changed my mind" }),
    )
    .await;
    assert_eq!(
        discarded["error"]["data"]["code"], "store_changed",
        "{discarded}"
    );
    hold.release();
    let promoted = promotion.await.unwrap();
    assert!(ok(&promoted), "{promoted}");
    let got = rpc(&h, &author, "get_draft", json!({ "draft_id": draft_id })).await;
    assert_eq!(
        got["result"]["structuredContent"]["draft"]["status"], "promoted",
        "{got}"
    );
    assert_eq!(
        working_copy(&h, ACME).await.as_deref(),
        Some(proposed.as_str())
    );
}

/// A draft discarded before its promotion reserved the page is not written:
/// the promotion re-reads the draft under the write gate.
#[tokio::test]
async fn a_discarded_draft_is_not_promoted_to_a_mirrored_page() {
    let h = start().await;
    let one = customer("acme", "one");
    assert!(ok(&update(&h, ACME, &one, Some("")).await));
    let author = h.process.mint_token(TENANT, Role::Agent);
    let created = rpc(
        &h,
        &author,
        "create_draft",
        json!({ "target_page_id": ACME, "content": customer("acme", "drafted"), "base_sha256": sha(&one) }),
    )
    .await;
    let draft_id = created["result"]["structuredContent"]["draft"]["draft_id"]
        .as_str()
        .unwrap_or_else(|| panic!("create_draft: {created}"))
        .to_owned();
    let discarded = rpc(
        &h,
        &author,
        "discard_draft",
        json!({ "draft_id": draft_id }),
    )
    .await;
    assert!(ok(&discarded), "{discarded}");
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
    assert!(!ok(&promoted), "{promoted}");
    assert_eq!(working_copy(&h, ACME).await.as_deref(), Some(one.as_str()));
    assert_eq!(h.remote.version_count(&remote_key("customer/acme.md")), 1);
}

/// A promotion meets an earlier write of the page whose outcome is unknown,
/// so it settles that write first (remote reads, with the write gate
/// released) and then reserves. A discard of the promoted draft in that
/// window wins: the promotion re-checks the draft before it reserves and is
/// refused. No "discarded but landed" record.
#[tokio::test]
async fn a_discard_while_a_promotion_settles_an_earlier_write_wins() {
    let h = Arc::new(start().await);
    let one = customer("acme", "one");
    assert!(ok(&update(&h, ACME, &one, Some("")).await));
    // An earlier write whose outcome is unknown (it did not land).
    h.remote.set_reachable(false);
    let out = update(&h, ACME, &customer("acme", "two"), Some(&sha(&one))).await;
    assert_eq!(out["error"]["data"]["code"], "store_unavailable", "{out}");
    h.remote.set_reachable(true);
    let author = h.process.mint_token(TENANT, Role::Agent);
    let created = rpc(
        &h,
        &author,
        "create_draft",
        json!({ "target_page_id": ACME, "content": customer("acme", "drafted"), "base_sha256": sha(&one) }),
    )
    .await;
    let draft_id = created["result"]["structuredContent"]["draft"]["draft_id"]
        .as_str()
        .unwrap_or_else(|| panic!("create_draft: {created}"))
        .to_owned();
    let reviewer = h
        .process
        .mint_token_with_sub(TENANT, Role::Agent, "test-reviewer");
    h.remote.hang_reads(true);
    let promotion = {
        let (h, reviewer, draft_id) = (Arc::clone(&h), reviewer.clone(), draft_id.clone());
        tokio::spawn(async move {
            rpc(
                &h,
                &reviewer,
                "promote_draft",
                json!({ "draft_id": draft_id }),
            )
            .await
        })
    };
    // The promotion's recovery of the earlier write is reading.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let discarded = rpc(
        &h,
        &author,
        "discard_draft",
        json!({ "draft_id": draft_id, "reason": "changed my mind" }),
    )
    .await;
    assert!(ok(&discarded), "{discarded}");
    h.remote.hang_reads(false);
    let promoted = promotion.await.unwrap();
    assert!(!ok(&promoted), "a discarded draft was promoted: {promoted}");
    assert_eq!(working_copy(&h, ACME).await.as_deref(), Some(one.as_str()));
    assert_eq!(h.remote.version_count(&remote_key("customer/acme.md")), 1);
    let got = rpc(&h, &author, "get_draft", json!({ "draft_id": draft_id })).await;
    assert_eq!(
        got["result"]["structuredContent"]["draft"]["status"], "discarded",
        "{got}"
    );
}

/// `discard_changeset` with a lease fence takes the write gate for the fence
/// and, with a mirror, needs the same gate for its in-flight check: it must
/// use the one guard, not wait for itself.
#[tokio::test]
async fn discard_changeset_with_a_lease_fence_completes_with_a_mirror() {
    let h = start().await;
    let job_skill = "---\nkind: skill\nid: job\ndescription: A unit of work with a lease.\n\
        visibility: public\n\
        lease:\n  holder: attempt\n  expires: lease_until\n---\n# job\n";
    h.indexer
        .update_page("markdown/skills/job.md", job_skill)
        .await
        .unwrap();
    let until = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
        + 600;
    let job_page = "markdown/instances/job/j1.md";
    h.indexer
        .update_page(
            job_page,
            &format!(
                "---\nkind: instance\nskill: job\nid: j1\nattempt: h1\nlease_until: {until}\n---\n# Job\n"
            ),
        )
        .await
        .unwrap();
    let token = h.process.mint_token(TENANT, Role::Agent);
    let created = rpc(
        &h,
        &token,
        "create_draft",
        json!({
            "target_page_id": NOTE,
            "content": "---\nkind: instance\nskill: note\nid: n1\n---\n# n1\n",
            "base_sha256": "",
            "new_changeset": true,
            "lease": {"page_id": job_page, "holder": "h1"},
        }),
    )
    .await;
    let changeset = created["result"]["structuredContent"]["draft"]["changeset_id"]
        .as_str()
        .unwrap_or_else(|| panic!("create_draft: {created}"))
        .to_owned();
    let discarded = tokio::time::timeout(
        Duration::from_secs(15),
        rpc(
            &h,
            &token,
            "discard_changeset",
            json!({
                "changeset_id": changeset, "reason": "done",
                "lease": {"page_id": job_page, "holder": "h1"},
            }),
        ),
    )
    .await
    .expect("discard_changeset waited for its own write gate");
    assert!(ok(&discarded), "{discarded}");
}

/// A page in a sub-folder of a mirrored kind is indexed as an instance of
/// that kind but has no remote path: it would be a local-only page of a
/// mirrored kind. It is refused (fail closed), and nothing changes.
#[tokio::test]
async fn a_page_in_a_sub_folder_of_a_mirrored_kind_is_refused() {
    let h = start().await;
    let nested = "markdown/instances/customer/sub/x.md";
    let before = remote_state(&h);
    let out = update(&h, nested, &customer("x", "nested"), None).await;
    assert_eq!(out["error"]["data"]["code"], "store_unsequenced", "{out}");
    assert_eq!(working_copy(&h, nested).await, None);
    assert_eq!(remote_state(&h), before);
    assert!(h.mirror.journal().unwrap().is_empty());
    // CONTROL: a sub-folder of a kind that is not mirrored stays writable.
    let note = "---\nkind: instance\nskill: note\nid: n2\n---\n# n2\n";
    let out = update(&h, "markdown/instances/note/sub/n2.md", note, None).await;
    assert!(ok(&out), "{out}");
}

/// `tenant_import` naming a tenant the caller may not reach is refused by
/// the tenant check, before the mirror's refusal could tell it anything.
#[tokio::test]
async fn tenant_import_of_another_tenant_is_refused_by_the_tenant_check_first() {
    let h = start().await;
    let admin = h
        .process
        .mint_token_with_sub(TENANT, Role::Admin, "test-admin");
    let out = rpc(
        &h,
        &admin,
        "tenant_import",
        json!({ "tenant_id": "elsewhere", "tarball_b64": tarball(&[]) }),
    )
    .await;
    assert!(out.get("error").is_some(), "{out}");
    assert_ne!(out["error"]["data"]["code"], "store_unsequenced", "{out}");
}

/// `close_session` of a mirrored page: open a session, edit the document as
/// a peer of its snapshot, commit.
async fn session_commit(h: &Harness, page: &str, text: &str) -> Value {
    let token = h.process.mint_token(TENANT, Role::Agent);
    let opened = rpc(h, &token, "open_session", json!({ "page_id": page })).await;
    let session = opened["result"]["structuredContent"]["session"]
        .as_str()
        .unwrap_or_else(|| panic!("open_session: {opened}"))
        .to_owned();
    commit_session(h, &session, &opened, text).await
}

/// Replace the session's text with `text` and close it with a commit.
async fn commit_session(h: &Harness, session: &str, opened: &Value, text: &str) -> Value {
    use base64::Engine as _;
    let token = h.process.mint_token(TENANT, Role::Agent);
    let b64 = base64::engine::general_purpose::STANDARD;
    let snapshot = opened["result"]["structuredContent"]["snapshot"]
        .as_str()
        .unwrap_or_else(|| panic!("open_session snapshot: {opened}"));
    let doc = loro::LoroDoc::new();
    doc.import(&b64.decode(snapshot).unwrap()).unwrap();
    let vv = doc.oplog_vv();
    let body = doc.get_text("body");
    let len = body.len_unicode();
    if len > 0 {
        body.delete(0, len).unwrap();
    }
    body.insert(0, text).unwrap();
    doc.commit();
    let op = doc.export(loro::ExportMode::updates(&vv)).unwrap();
    let applied = rpc(
        h,
        &token,
        "apply_op",
        json!({ "session": session, "op": b64.encode(op) }),
    )
    .await;
    assert!(applied.get("error").is_none(), "apply_op: {applied}");
    rpc(
        h,
        &token,
        "close_session",
        json!({ "session": session, "commit": true }),
    )
    .await
}

#[tokio::test]
async fn close_session_of_a_mirrored_page_lands_through_the_sequence() {
    let h = start_with(true).await;
    let one = customer("acme", "one");
    assert!(ok(&update(&h, ACME, &one, Some("")).await));
    let edited = customer("acme", "edited in a session");
    let out = session_commit(&h, ACME, &edited).await;
    assert!(ok(&out), "{out}");
    assert_eq!(
        working_copy(&h, ACME).await.as_deref(),
        Some(edited.as_str())
    );
    assert_eq!(
        h.remote
            .head_body(&remote_key("customer/acme.md"))
            .as_deref(),
        Some(edited.as_bytes())
    );
    let row = h.mirror.ledger_entry(ACME).unwrap().unwrap();
    assert_eq!(row.accepted_sha256, sha(&edited));
    assert_eq!(row.state, FileState::InStep);
    assert!(h.mirror.journal().unwrap().is_empty());
}

/// The page moved after the session was opened: the commit is refused as a
/// conflict and nothing reaches the remote store.
#[tokio::test]
async fn close_session_after_the_page_moved_is_refused_and_writes_nothing() {
    let h = start_with(true).await;
    let one = customer("acme", "one");
    assert!(ok(&update(&h, ACME, &one, Some("")).await));
    let token = h.process.mint_token(TENANT, Role::Agent);
    let opened = rpc(&h, &token, "open_session", json!({ "page_id": ACME })).await;
    let session = opened["result"]["structuredContent"]["session"]
        .as_str()
        .unwrap_or_else(|| panic!("open_session: {opened}"))
        .to_owned();
    let moved = customer("acme", "moved meanwhile");
    assert!(ok(&update(&h, ACME, &moved, Some(&sha(&one))).await));
    let before = remote_state(&h);
    let out = commit_session(&h, &session, &opened, &customer("acme", "session")).await;
    assert!(!ok(&out), "{out}");
    assert_eq!(
        out["result"]["structuredContent"]["issues"][0]["code"], "conflict",
        "{out}"
    );
    assert_eq!(
        working_copy(&h, ACME).await.as_deref(),
        Some(moved.as_str())
    );
    assert_eq!(remote_state(&h), before);
}

/// The remote file was edited directly after the session was opened: the
/// commit is answered `store_changed` and the working copy keeps its page.
#[tokio::test]
async fn close_session_over_a_direct_edit_answers_store_changed() {
    let h = start_with(true).await;
    let one = customer("acme", "one");
    assert!(ok(&update(&h, ACME, &one, Some("")).await));
    h.remote.edit(
        &remote_key("customer/acme.md"),
        customer("acme", "edited in the remote store"),
        Some("someone"),
    );
    let out = session_commit(&h, ACME, &customer("acme", "session")).await;
    assert_eq!(out["error"]["data"]["code"], "store_changed", "{out}");
    assert_eq!(working_copy(&h, ACME).await.as_deref(), Some(one.as_str()));
    assert_eq!(
        h.mirror.ledger_entry(ACME).unwrap().unwrap().state,
        FileState::Edited
    );
}
