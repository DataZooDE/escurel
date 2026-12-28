//! The review rule at every door a run can write through, and at the moment the write is committed.
//!
//! Real gateway, real DuckDB, real OIDC. The embedder only waits, when asked to, so that a
//! person's save is still in flight while a run's write is being judged.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use base64::Engine as _;
use duckdb::Connection;
use escurel_crdt::{CrdtBackend, DuckdbCrdtBackend};
use escurel_embed::{EmbedError, Embedder};
use escurel_index::{Indexer, Migrator};
use escurel_storage::{FsStore, LaneStore};
use escurel_test_support::{AuthMode, ConfigOverrides, EscurelProcess, Opts, Role};
use serde_json::{Value, json};
use sha2::Digest as _;
use tempfile::TempDir;

const TENANT: &str = "acme";

struct Waiting(Arc<AtomicU64>);

#[async_trait]
impl Embedder for Waiting {
    fn dim(&self) -> usize {
        768
    }

    fn model_id(&self) -> String {
        "waiting-test".to_owned()
    }

    async fn embed(&self, texts: &[&str]) -> Result<Vec<Vec<f32>>, EmbedError> {
        let ms = self.0.load(Ordering::SeqCst);
        tokio::time::sleep(Duration::from_millis(ms)).await;
        Ok((0..texts.len()).map(|_| vec![0.0_f32; 768]).collect())
    }
}

struct Gateway {
    p: EscurelProcess,
    wait_ms: Arc<AtomicU64>,
    _dirs: (TempDir, TempDir),
}

fn skill(id: &str, extra: &str) -> String {
    format!("---\nkind: skill\nid: {id}\ndescription: {id}.\n{extra}---\n# {id}\n")
}

fn instance(skill: &str, id: &str, note: &str) -> String {
    format!("---\nkind: instance\nskill: {skill}\nid: {id}\n---\n# {id}\n\n{note}\n")
}

fn page(folder: &str, id: &str) -> String {
    format!("markdown/instances/{folder}/{id}.md")
}

async fn start(pages: &[(String, String)]) -> Gateway {
    let store_dir = TempDir::new().unwrap();
    let db_dir = TempDir::new().unwrap();
    let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
    let wait_ms = Arc::new(AtomicU64::new(0));
    let embedder: Arc<dyn Embedder> = Arc::new(Waiting(Arc::clone(&wait_ms)));
    let conn = Connection::open(db_dir.path().join("escurel.duckdb")).unwrap();
    Migrator::up(&conn).unwrap();
    let indexer = Arc::new(Indexer::new(store, embedder, conn, TENANT).unwrap());
    for (page_id, content) in pages {
        indexer.update_page(page_id, content).await.unwrap();
    }
    let crdt = Connection::open(db_dir.path().join("crdt.duckdb")).unwrap();
    Migrator::up(&crdt).unwrap();
    let crdt: Arc<dyn CrdtBackend> = Arc::new(DuckdbCrdtBackend::new(Arc::new(
        tokio::sync::Mutex::new(crdt),
    )));
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            indexer: Some(indexer),
            crdt_backend: Some(crdt),
            egress: Some(escurel_server::egress::EgressPolicy {
                allow_loopback: true,
                ..Default::default()
            }),
            ..Default::default()
        },
        ..Default::default()
    })
    .await;
    p.capture_run_roots(TENANT, "test:requester", &["root-1"])
        .await;
    Gateway {
        p,
        wait_ms,
        _dirs: (store_dir, db_dir),
    }
}

/// The token the runner hands an agent run: a machine, with the admin role.
fn run(g: &Gateway) -> String {
    g.p.mint_token_for_run(TENANT, Role::Admin, "agent:ops", "run-1", "root-1")
}

fn person(g: &Gateway) -> String {
    g.p.mint_token(TENANT, Role::Admin)
}

async fn rpc(g: &Gateway, token: &str, name: &str, args: Value) -> Value {
    reqwest::Client::new()
        .post(g.p.mcp_url())
        .header("authorization", format!("Bearer {token}"))
        .json(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                       "params": { "name": name, "arguments": args } }))
        .send()
        .await
        .expect("post")
        .json()
        .await
        .expect("json")
}

async fn call(g: &Gateway, token: &str, name: &str, args: Value) -> Value {
    let body = rpc(g, token, name, args).await;
    assert!(body.get("error").is_none(), "{name}: {body}");
    body["result"]["structuredContent"].clone()
}

async fn text(g: &Gateway, page_id: &str) -> String {
    call(g, &person(g), "expand", json!({ "page_id": page_id }))
        .await
        .to_string()
}

async fn drafts(g: &Gateway) -> usize {
    call(g, &person(g), "list_drafts", json!({})).await["drafts"]
        .as_array()
        .map_or(0, Vec::len)
}

/// While a person's save that makes `claim` a review skill is still being embedded, the run does
/// `name`; the answer to the run is returned.
async fn during_the_switch_to_review(g: &Gateway, name: &str, args: Value) -> Value {
    let (run, person) = (run(g), person(g));
    g.wait_ms.store(2_000, Ordering::SeqCst);
    let switch = call(
        g,
        &person,
        "update_page",
        json!({ "page_id": "markdown/skills/claim.md",
                "content": skill("claim", "autonomy: review\n") }),
    );
    let by_run = async {
        tokio::time::sleep(Duration::from_millis(500)).await;
        rpc(g, &run, name, args).await
    };
    let (switched, answered) = tokio::join!(switch, by_run);
    g.wait_ms.store(0, Ordering::SeqCst);
    assert_eq!(switched["ok"], true, "{switched}");
    answered["result"]["structuredContent"].clone()
}

fn claim_pages() -> Vec<(String, String)> {
    vec![
        ("markdown/skills/claim.md".to_owned(), skill("claim", "")),
        (page("claim", "c1"), instance("claim", "c1", "BEFORE")),
    ]
}

#[track_caller]
fn assert_refused_for_review(r: &Value) {
    assert_eq!(r["ok"], false, "{r}");
    assert_eq!(r["issues"][0]["code"], "review_required", "{r}");
    assert_eq!(r["issues"][0]["retryable"], true, "{r}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_write_judged_before_the_skill_asked_for_review_does_not_land_after() {
    let g = start(&claim_pages()).await;
    let r = during_the_switch_to_review(
        &g,
        "update_page",
        json!({ "page_id": page("claim", "c1"), "content": instance("claim", "c1", "BY-RUN") }),
    )
    .await;
    assert_refused_for_review(&r);
    assert!(!text(&g, &page("claim", "c1")).await.contains("BY-RUN"));
    assert_eq!(drafts(&g).await, 0, "no draft is filed at that point");
    g.p.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_removal_judged_before_the_skill_asked_for_review_does_not_happen_after() {
    let g = start(&claim_pages()).await;
    let r =
        during_the_switch_to_review(&g, "delete_page", json!({ "page_id": page("claim", "c1") }))
            .await;
    assert_refused_for_review(&r);
    assert!(text(&g, &page("claim", "c1")).await.contains("BEFORE"));
    g.p.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_session_commit_judged_before_the_skill_asked_for_review_does_not_land_after() {
    let g = start(&claim_pages()).await;
    let agent = run(&g);
    let opened = call(
        &g,
        &agent,
        "open_session",
        json!({ "page_id": page("claim", "c1") }),
    )
    .await;
    let session = opened["session"].as_str().expect("session").to_owned();
    let doc = loro::LoroDoc::new();
    let snapshot = base64::engine::general_purpose::STANDARD
        .decode(opened["snapshot"].as_str().expect("snapshot"))
        .unwrap();
    doc.import(&snapshot).unwrap();
    let vv = doc.oplog_vv();
    let body = doc.get_text("body");
    body.insert(body.len_unicode(), "BY-RUN\n").unwrap();
    doc.commit();
    let op = base64::engine::general_purpose::STANDARD
        .encode(doc.export(loro::ExportMode::updates(&vv)).unwrap());
    call(
        &g,
        &agent,
        "apply_op",
        json!({ "session": session, "op": op }),
    )
    .await;

    let r = during_the_switch_to_review(
        &g,
        "close_session",
        json!({ "session": session, "commit": true }),
    )
    .await;
    assert_refused_for_review(&r);
    assert!(!text(&g, &page("claim", "c1")).await.contains("BY-RUN"));
    g.p.shutdown().await;
}

const CUSTOMER: &str = "---\nkind: skill\nid: customer\ndescription: Proxied.\nbackend:\n  kind: openapi\n  endpoint: crm\n  read: { path: \"/c/{id}\" }\n  write: { method: PATCH, path: \"/c/{id}\" }\n---\n# customer\n";

/// An external write has no draft, so the folder's skill and the named one both count; so does a
/// tool that creates a page over whatever lies at its path.
#[tokio::test]
async fn the_remote_instance_tools_answer_to_the_folder_and_to_the_named_skill() {
    let filed = page("claim", "c1");
    let g = start(&[
        (
            "markdown/skills/claim.md".to_owned(),
            skill("claim", "autonomy: review\n"),
        ),
        (
            "markdown/skills/customer.md".to_owned(),
            CUSTOMER.to_owned(),
        ),
        (
            "markdown/skills/ticket.md".to_owned(),
            CUSTOMER
                .replace("id: customer", "id: ticket\nautonomy: review")
                .replace("# customer", "# ticket"),
        ),
        (filed.clone(), instance("customer", "c1", "")),
    ])
    .await;
    call(
        &g,
        &person(&g),
        "register_endpoint",
        json!({ "name": "crm", "kind": "openapi", "base_url": "http://127.0.0.1:1" }),
    )
    .await;
    let agent = run(&g);

    let r = rpc(
        &g,
        &agent,
        "write_instance",
        json!({ "ref": "customer::c1", "payload": { "name": "x" } }),
    )
    .await;
    assert!(r.to_string().contains("review_required"), "{r}");

    let r = rpc(
        &g,
        &agent,
        "create_remote_instance",
        json!({ "skill": "ticket", "id": "t1" }),
    )
    .await;
    assert!(r.to_string().contains("review_required"), "{r}");
    let read = rpc(
        &g,
        &person(&g),
        "expand",
        json!({ "page_id": page("ticket", "t1") }),
    )
    .await;
    assert!(!read.to_string().contains("backend_ref"), "{read}");
    g.p.shutdown().await;
}

const MEMO: &str = "---\nkind: skill\nid: memo\ndescription: Memos.\nbackend:\n  kind: document\n  accepts: [text/plain]\n  chunk: { max_chars: 800, overlap: 100 }\n  retrieval: duckdb\n---\n# memo\n";

async fn upload(g: &Gateway, token: &str, bytes: &[u8]) -> (u16, Value) {
    let r = reqwest::Client::new()
        .post(format!("{}/ingest/upload", g.p.base_url()))
        .header("authorization", format!("Bearer {token}"))
        .json(&json!({ "content_type": "text/plain",
                       "bytes_b64": base64::engine::general_purpose::STANDARD.encode(bytes) }))
        .send()
        .await
        .unwrap();
    (r.status().as_u16(), r.json().await.unwrap())
}

/// An upload writes over a failed extraction's page; what that page names counts too.
#[tokio::test]
async fn an_upload_answers_to_the_skill_the_page_it_would_rewrite_names() {
    let bytes = b"a memo that failed once";
    let hex = format!("{:x}", sha2::Sha256::digest(bytes));
    let target = page("memo", &format!("doc-{}", &hex[..12]));
    let stored = format!(
        "---\nkind: instance\nskill: claim\nid: doc-{}\nbackend_ref:\n  kind: document\n  \
         blob_id: sha256:{hex}\n  content_type: text/plain\n  status: extraction_failed\n---\n\
         # NOTE-BY-A-PERSON\n",
        &hex[..12]
    );
    let g = start(&[
        (
            "markdown/skills/claim.md".to_owned(),
            skill("claim", "autonomy: review\n"),
        ),
        ("markdown/skills/memo.md".to_owned(), MEMO.to_owned()),
        (target.clone(), stored),
    ])
    .await;
    let (status, body) = upload(&g, &run(&g), bytes).await;
    assert_eq!(body["error"], "review_required", "{status} {body}");
    assert!(text(&g, &target).await.contains("NOTE-BY-A-PERSON"));
    g.p.shutdown().await;
}

/// The event and chat tools name pages but write none.
#[tokio::test]
async fn the_event_and_chat_tools_write_no_page_of_a_review_skill() {
    let g = start(&claim_pages()).await;
    let switch = call(
        &g,
        &person(&g),
        "update_page",
        json!({ "page_id": "markdown/skills/claim.md",
                "content": skill("claim", "autonomy: review\n") }),
    )
    .await;
    assert_eq!(switch["ok"], true, "{switch}");
    let agent = run(&g);
    let target = page("claim", "new");
    let captured = rpc(
        &g,
        &agent,
        "capture_event",
        json!({ "label_skill": "claim", "title": "t", "body": instance("claim", "new", "BY-RUN"),
                "instance_page_id": target }),
    )
    .await;
    assert!(captured.get("error").is_none(), "{captured}");
    let second = call(
        &g,
        &agent,
        "capture_event",
        json!({ "label_skill": "claim", "title": "u", "body": "u" }),
    )
    .await;
    let assigned = rpc(
        &g,
        &agent,
        "assign_event",
        json!({ "event_id": second["event_id"], "instance_page_id": target }),
    )
    .await;
    assert!(assigned.get("error").is_none(), "{assigned}");
    let appended = rpc(
        &g,
        &agent,
        "append_message",
        json!({ "chat_group_id": "claim::new", "role": "assistant",
                "content": instance("claim", "new", "BY-RUN") }),
    )
    .await;
    assert!(appended.get("error").is_none(), "{appended}");
    let listed = call(
        &g,
        &person(&g),
        "list_instances",
        json!({ "skill": "claim" }),
    )
    .await;
    assert!(!listed.to_string().contains(&target), "{listed}");
    let read = rpc(&g, &person(&g), "expand", json!({ "page_id": target })).await;
    assert!(
        !read.to_string().contains("\"skill\\\":\\\"claim"),
        "{read}"
    );
    g.p.shutdown().await;
}

#[tokio::test]
async fn a_run_can_tombstone_an_untouched_page_of_a_review_skill_on_a_branch() {
    let pages = vec![
        (
            "markdown/skills/claim.md".to_owned(),
            skill("claim", "autonomy: review\n"),
        ),
        (page("claim", "c1"), instance("claim", "c1", "BEFORE")),
    ];
    let g = start(&pages).await;
    let agent = run(&g);
    let created = call(&g, &agent, "create_branch", json!({ "name": "del-wip" })).await;
    assert_eq!(created["ok"], true, "{created}");
    let deleted = call(
        &g,
        &agent,
        "delete_page",
        json!({ "page_id": page("claim", "c1"), "branch": "del-wip" }),
    )
    .await;
    assert_eq!(deleted["ok"], true, "{deleted}");
    assert_eq!(deleted["tombstoned"], true, "{deleted}");
    g.p.shutdown().await;
}

#[tokio::test]
async fn an_archived_tenant_skill_page_does_not_mask_a_pack_review_skill() {
    let pages = vec![
        (
            "markdown/base/pack/skills/claim.md".to_owned(),
            skill("claim", "autonomy: review\n"),
        ),
        (
            "markdown/skills/claim.md".to_owned(),
            skill("claim", "autonomy: auto\narchived: true\n"),
        ),
        (page("claim", "c1"), instance("claim", "c1", "BEFORE")),
    ];
    let g = start(&pages).await;
    let wrote = call(
        &g,
        &run(&g),
        "update_page",
        json!({ "page_id": page("claim", "c1"), "content": instance("claim", "c1", "AFTER") }),
    )
    .await;
    assert_eq!(wrote["held_for_review"], true, "{wrote}");
    g.p.shutdown().await;
}
