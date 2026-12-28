//! Tests verifying that backend bindings are server-managed across write
//! paths (update, draft, changeset, move, session commit, auto-merge) and that
//! read, search, blob, rebuild, and validation paths enforce ownership and
//! view-name uniqueness.

use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use duckdb::Connection;
use escurel_crdt::{CrdtBackend, DuckdbCrdtBackend};
use escurel_embed::{Embedder, ZeroEmbedder};
use escurel_index::backend::{SqlConnector, SqlViewBackend, SqlViewBinding};
use escurel_index::{Indexer, Migrator};
use escurel_storage::{FsStore, LaneStore};
use escurel_test_support::{AuthMode, ConfigOverrides, EscurelProcess, Opts, Role, WriteAclMode};
use loro::{ExportMode, LoroDoc};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::sync::Mutex;

const TENANT: &str = "acme";

struct Env {
    process: EscurelProcess,
    indexer: Arc<Indexer>,
    store: Arc<dyn LaneStore>,
    crdt_backend: Option<Arc<dyn CrdtBackend>>,
    record_dir: std::path::PathBuf,
    _dirs: Vec<TempDir>,
}

async fn setup(with_crdt: bool) -> Env {
    let store_dir = TempDir::new().unwrap();
    let db_dir = TempDir::new().unwrap();
    let crdt_dir = TempDir::new().unwrap();
    let rows_dir = TempDir::new().unwrap();
    let record_dir = TempDir::new().unwrap();

    // 120 rows owned by bob (with an unprojected column) + 1 row owned by alice.
    let mut orders = Vec::new();
    for i in 0..120 {
        orders.push(json!({
            "order_id": format!("o-{i:03}"),
            "owner": "bob",
            "amount": 100.0 + i as f64,
            "internal_note": format!("BOB-NOTE-{i:03}"),
        }));
    }
    orders.push(json!({
        "order_id": "o-alice",
        "owner": "alice",
        "amount": 42.0,
        "internal_note": "ALICE-NOTE",
    }));
    std::fs::write(
        rows_dir.path().join("orders.json"),
        serde_json::to_vec(&orders).unwrap(),
    )
    .unwrap();

    std::fs::write(
        record_dir.path().join("deal.json"),
        serde_json::to_vec(&json!([
            {"deal_id": "d-1", "title": "Private Deal", "value": 999999}
        ]))
        .unwrap(),
    )
    .unwrap();

    let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
    let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
    let conn = Connection::open(db_dir.path().join("escurel.duckdb")).unwrap();
    Migrator::up(&conn).unwrap();
    let indexer = Arc::new(Indexer::new(Arc::clone(&store), embedder, conn, TENANT).unwrap());

    // Owner-scoped rows skill.
    let orders_skill = format!(
        "---\n\
         kind: skill\n\
         id: private-orders\n\
         description: Orders with per-row owner ACL.\n\
         visibility: owner\n\
         owner_field: owner\n\
         acl:\n\
        \x20 read: [owner]\n\
        \x20 create: [owner]\n\
        \x20 update: [owner]\n\
         backend:\n\
        \x20 kind: sql_view\n\
        \x20 instances: rows\n\
        \x20 key: order_id\n\
        \x20 linked: markdown\n\
        \x20 source:\n\
        \x20   connector: json_dir\n\
        \x20   relation: \"{}\"\n\
        \x20 project:\n\
        \x20   order_id: order_id\n\
        \x20   owner: owner\n\
        \x20   amount: amount\n\
         ---\n\
         # private-orders\n",
        rows_dir.path().display()
    );
    indexer
        .update_page("markdown/skills/private-orders.md", &orders_skill)
        .await
        .unwrap();

    let src = indexer
        .rows_source("private-orders")
        .await
        .unwrap()
        .expect("rows source");
    SqlViewBackend::new(Arc::clone(&indexer))
        .materialise_view(&src.view, &src.sql)
        .await
        .unwrap();

    // Whole-view sql_view skill owned by bob.
    let deal_skill = format!(
        "---\n\
         kind: skill\n\
         id: private-deal\n\
         description: Private deal view.\n\
         visibility: owner\n\
         owner_field: owner\n\
         acl:\n\
        \x20 read: [owner]\n\
        \x20 create: [owner]\n\
        \x20 update: [owner]\n\
         backend:\n\
        \x20 kind: sql_view\n\
        \x20 source:\n\
        \x20   connector: json_dir\n\
        \x20   relation: \"{}\"\n\
        \x20 project:\n\
        \x20   title: title\n\
        \x20 search_text: [title]\n\
         ---\n\
         # private-deal\n",
        record_dir.path().display()
    );
    indexer
        .update_page("markdown/skills/private-deal.md", &deal_skill)
        .await
        .unwrap();
    let deal_binding = SqlViewBinding {
        connector: SqlConnector::JsonDir,
        attach: None,
        relation: record_dir.path().to_str().unwrap().to_owned(),
        filter: None,
        project: [("title".to_owned(), "title".to_owned())]
            .into_iter()
            .collect(),
        search_text: vec!["title".to_owned()],
    };
    let deal_m = SqlViewBackend::new(Arc::clone(&indexer))
        .create_instance("private-deal", &deal_binding, "bob-deal", "# Private deal")
        .await
        .unwrap();
    let bob_deal_md = format!(
        "---\n\
         kind: instance\n\
         skill: private-deal\n\
         id: bob-deal\n\
         owner: bob\n\
         backend_ref:\n\
        \x20 kind: sql_view\n\
        \x20 view: {}\n\
        \x20 binding_hash: {}\n\
        \x20 source_schema_fingerprint: {}\n\
        \x20 source:\n\
        \x20   connector: json_dir\n\
        \x20   relation: \"{}\"\n\
         ---\n\
         # Private deal\n",
        deal_m.view,
        deal_m.binding_hash,
        deal_m.source_schema_fingerprint,
        record_dir.path().display(),
    );
    indexer
        .update_page(&deal_m.page_id, &bob_deal_md)
        .await
        .unwrap();

    let note_skill = "---\n\
        kind: skill\n\
        id: note\n\
        description: Ordinary user note.\n\
        visibility: owner\n\
        owner_field: owner\n\
        acl:\n\
        \x20 read: [owner]\n\
        \x20 create: [owner]\n\
        \x20 update: [owner]\n\
        ---\n\
        # note\n";
    indexer
        .update_page("markdown/skills/note.md", note_skill)
        .await
        .unwrap();

    let query_skill = "---\n\
        kind: skill\n\
        id: query\n\
        description: Stored query.\n\
        visibility: owner\n\
        owner_field: owner\n\
        acl:\n\
        \x20 read: [owner]\n\
        \x20 create: [owner]\n\
        \x20 update: [owner]\n\
        ---\n\
        # query\n";
    indexer
        .update_page("markdown/skills/query.md", query_skill)
        .await
        .unwrap();

    let crdt_backend: Option<Arc<dyn CrdtBackend>> = if with_crdt {
        let crdt_conn = Connection::open(crdt_dir.path().join("crdt.duckdb")).unwrap();
        Migrator::up(&crdt_conn).unwrap();
        Some(Arc::new(DuckdbCrdtBackend::new(Arc::new(Mutex::new(
            crdt_conn,
        )))))
    } else {
        None
    };

    let process = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            indexer: Some(Arc::clone(&indexer)),
            crdt_backend: crdt_backend.clone(),
            write_acl: Some(WriteAclMode::Enforce),
            ..Default::default()
        },
        ..Default::default()
    })
    .await;

    let record_dir_path = record_dir.path().to_path_buf();
    Env {
        process,
        indexer,
        store,
        crdt_backend,
        record_dir: record_dir_path,
        _dirs: vec![store_dir, db_dir, crdt_dir, rows_dir, record_dir],
    }
}

async fn call_as(p: &EscurelProcess, token: &str, name: &str, args: Value) -> Value {
    reqwest::Client::new()
        .post(p.mcp_url())
        .bearer_auth(token)
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": name, "arguments": args },
        }))
        .send()
        .await
        .expect("post")
        .json()
        .await
        .expect("json")
}

#[tokio::test]
async fn non_admin_cannot_write_backend_ref_on_markdown_skill() {
    let env = setup(false).await;
    let alice = env
        .process
        .mint_token_with_sub(TENANT, Role::Agent, "alice");

    // Baseline: alice cannot read bob's row or bob's whole-view instance.
    let bob_row = call_as(
        &env.process,
        &alice,
        "expand",
        json!({ "page_id": "markdown/instances/private-orders/o-000.md" }),
    )
    .await;
    assert!(
        bob_row["result"]["structuredContent"]["page"].is_null(),
        "baseline bob row must be hidden: {bob_row}"
    );
    let bob_deal = call_as(
        &env.process,
        &alice,
        "expand",
        json!({ "page_id": "markdown/instances/private-deal/bob-deal.md" }),
    )
    .await;
    assert!(
        bob_deal["result"]["structuredContent"]["page"].is_null(),
        "baseline bob deal must be hidden: {bob_deal}"
    );

    let note_rows_md = "---\n\
        kind: instance\n\
        skill: note\n\
        id: note-rows\n\
        owner: alice\n\
        backend_ref:\n\
        \x20 kind: sql_view\n\
        \x20 view: vw_private_orders__rows\n\
        ---\n\
        # Note\n";
    let wr = call_as(
        &env.process,
        &alice,
        "update_page",
        json!({
            "page_id": "markdown/instances/note/note-rows.md",
            "content": note_rows_md,
        }),
    )
    .await;
    let wr_sc = &wr["result"]["structuredContent"];
    assert_eq!(wr_sc["ok"], false, "backend_ref must be rejected: {wr}");
    assert_eq!(wr_sc["issues"][0]["code"], "backend_read_only", "{wr}");

    let note_view_md = "---\n\
        kind: instance\n\
        skill: note\n\
        id: note-deal\n\
        owner: alice\n\
        backend_ref:\n\
        \x20 kind: sql_view\n\
        \x20 view: vw_private_deal__bob_deal\n\
        ---\n\
        # Note\n";
    let dwr = call_as(
        &env.process,
        &alice,
        "update_page",
        json!({
            "page_id": "markdown/instances/note/note-deal.md",
            "content": note_view_md,
        }),
    )
    .await;
    let dwr_sc = &dwr["result"]["structuredContent"];
    assert_eq!(dwr_sc["ok"], false, "backend_ref must be rejected: {dwr}");
    assert_eq!(dwr_sc["issues"][0]["code"], "backend_read_only", "{dwr}");

    let dr = call_as(
        &env.process,
        &alice,
        "create_draft",
        json!({
            "target_page_id": "markdown/instances/note/draft-note.md",
            "content": note_rows_md,
            "base_sha256": "",
        }),
    )
    .await;
    let dr_sc = &dr["result"]["structuredContent"];
    assert_eq!(
        dr_sc["ok"], false,
        "draft with backend_ref must be rejected: {dr}"
    );
    assert_eq!(dr_sc["issues"][0]["code"], "backend_read_only", "{dr}");

    // Moving a plain note into a backend-managed skill folder must also be rejected.
    let plain_note = "---\nkind: instance\nskill: note\nid: movable\nowner: alice\n---\n# Note\n";
    let ok_note = call_as(
        &env.process,
        &alice,
        "update_page",
        json!({
            "page_id": "markdown/instances/note/movable.md",
            "content": plain_note,
        }),
    )
    .await;
    assert_eq!(
        ok_note["result"]["structuredContent"]["ok"], true,
        "{ok_note}"
    );
    let mv = call_as(
        &env.process,
        &alice,
        "move_page",
        json!({
            "from": "markdown/instances/note/movable.md",
            "to": "markdown/instances/private-deal/movable.md",
        }),
    )
    .await;
    let mv_sc = &mv["result"]["structuredContent"];
    assert_eq!(
        mv_sc["ok"], false,
        "move into sql_view skill folder must be rejected: {mv}"
    );
    assert_eq!(mv_sc["issues"][0]["code"], "backend_read_only", "{mv}");

    env.process.shutdown().await;
}

#[tokio::test]
async fn read_paths_ignore_mismatched_stored_backend_ref() {
    let env = setup(false).await;
    let alice = env
        .process
        .mint_token_with_sub(TENANT, Role::Agent, "alice");

    // Seed a tenant blob so fetch_blob can be checked against a mismatched ref.
    let blob_id = env
        .store
        .put_blob(
            TENANT,
            bytes::Bytes::from_static(b"OTHER-TENANT-BLOB"),
            None,
        )
        .await
        .unwrap();

    let note_md = "---\n\
        kind: instance\n\
        skill: note\n\
        id: stored-ref\n\
        owner: alice\n\
        backend_ref:\n\
        \x20 kind: sql_view\n\
        \x20 view: vw_private_orders__rows\n\
        ---\n\
        # Note\n\n\
        ```{sql}\n\
        SELECT internal_note AS \"Note\"::TABLE, amount AS \"Amt\" FROM vw_private_orders__rows WHERE order_id = 'o-119'\n\
        ```\n";
    env.indexer
        .update_page("markdown/instances/note/stored-ref.md", note_md)
        .await
        .unwrap();

    let ex = call_as(
        &env.process,
        &alice,
        "expand",
        json!({
            "page_id": "markdown/instances/note/stored-ref.md",
            "render_viz": true,
        }),
    )
    .await;
    let sc = &ex["result"]["structuredContent"];
    assert!(
        sc["backend_projection"].is_null(),
        "expand must not project mismatched view: {}",
        sc["backend_projection"]
    );
    if let Some(src) = sc["rendered_viz"][0]["src"].as_str()
        && let Some(b64) = src.strip_prefix("data:image/svg+xml;base64,")
        && let Ok(bytes) = B64.decode(b64)
    {
        let svg = String::from_utf8_lossy(&bytes);
        assert!(
            !svg.contains("BOB-NOTE-119"),
            "render_viz SVG must not include mismatched view rows: {svg}"
        );
    }

    // Positive baseline: owner bob reads bob-deal before any collision exists.
    let bob = env.process.mint_token_with_sub(TENANT, Role::Agent, "bob");
    let legit_before = call_as(
        &env.process,
        &bob,
        "expand",
        json!({ "page_id": "markdown/instances/private-deal/bob-deal.md" }),
    )
    .await;
    assert_eq!(
        legit_before["result"]["structuredContent"]["backend_projection"]["rows"]
            .as_array()
            .map(Vec::len),
        Some(1),
        "owner read must project: {legit_before}"
    );

    // Same sql_view skill, different instance id (alice-deal naming bob-deal's view).
    let cross_inst_md = "---\n\
        kind: instance\n\
        skill: private-deal\n\
        id: alice-deal\n\
        owner: alice\n\
        backend_ref:\n\
        \x20 kind: sql_view\n\
        \x20 view: vw_private_deal__bob_deal\n\
        ---\n\
        # Alice deal\n";
    env.indexer
        .update_page(
            "markdown/instances/private-deal/alice-deal.md",
            cross_inst_md,
        )
        .await
        .unwrap();
    let cex = call_as(
        &env.process,
        &alice,
        "expand",
        json!({ "page_id": "markdown/instances/private-deal/alice-deal.md" }),
    )
    .await;
    assert!(
        cex["result"]["structuredContent"]["backend_projection"].is_null(),
        "cross-instance backend_ref must not project: {cex}"
    );

    let q_md = "---\n\
        kind: instance\n\
        skill: query\n\
        id: q-stored\n\
        owner: alice\n\
        target: \"[[note::stored-ref]]\"\n\
        sql: \"SELECT order_id, owner, amount, internal_note FROM {{target}}\"\n\
        ---\n\
        # q-stored\n";
    env.indexer
        .update_page("markdown/instances/query/q-stored.md", q_md)
        .await
        .unwrap();
    let qr = call_as(
        &env.process,
        &alice,
        "query_instance",
        json!({ "query_id": "q-stored", "params": {} }),
    )
    .await;
    assert!(
        qr["result"]["structuredContent"]["rows"].is_null(),
        "query_instance must not read mismatched view: {qr}"
    );

    // Document backend_ref on a markdown skill must not read blobs.
    let note_doc_md = format!(
        "---\n\
         kind: instance\n\
         skill: note\n\
         id: note-doc\n\
         owner: alice\n\
         backend_ref:\n\
        \x20 kind: document\n\
        \x20 blob_id: {}\n\
        \x20 content_type: text/plain\n\
        \x20 status: ok\n\
         ---\n\
         # note doc\n",
        blob_id.as_str()
    );
    env.indexer
        .update_page("markdown/instances/note/note-doc.md", &note_doc_md)
        .await
        .unwrap();
    let fb = call_as(
        &env.process,
        &alice,
        "fetch_blob",
        json!({ "page_id": "markdown/instances/note/note-doc.md" }),
    )
    .await;
    assert!(
        fb["result"]["structuredContent"]["blob"].is_null(),
        "fetch_blob must refuse mismatched document backend_ref: {fb}"
    );

    // After removing the conflicting page, owner bob reads bob-deal again.
    let admin = env
        .process
        .mint_token_with_sub(TENANT, Role::Admin, "admin");
    let del = call_as(
        &env.process,
        &admin,
        "delete_page",
        json!({ "page_id": "markdown/instances/private-deal/alice-deal.md" }),
    )
    .await;
    assert_eq!(del["result"]["structuredContent"]["ok"], true, "{del}");
    let legit = call_as(
        &env.process,
        &bob,
        "expand",
        json!({ "page_id": "markdown/instances/private-deal/bob-deal.md" }),
    )
    .await;
    assert_eq!(
        legit["result"]["structuredContent"]["backend_projection"]["rows"]
            .as_array()
            .map(Vec::len),
        Some(1),
        "owner read must project again after cleanup: {legit}"
    );

    env.process.shutdown().await;
}

#[tokio::test]
async fn session_commit_and_automerge_reject_backend_ref() {
    let env = setup(true).await;
    let alice = env
        .process
        .mint_token_with_sub(TENANT, Role::Agent, "alice");
    let page_id = "markdown/instances/note/sess-note.md";
    let base_md = "---\nkind: instance\nskill: note\nid: sess-note\nowner: alice\n---\n# Clean\n";

    let w1 = call_as(
        &env.process,
        &alice,
        "update_page",
        json!({ "page_id": page_id, "content": base_md }),
    )
    .await;
    assert_eq!(w1["result"]["structuredContent"]["ok"], true, "{w1}");
    let v1 = w1["result"]["structuredContent"]["new_version"]
        .as_str()
        .unwrap()
        .to_owned();

    // Open a CRDT session and insert backend_ref into the live doc text.
    let opened = call_as(
        &env.process,
        &alice,
        "open_session",
        json!({ "page_id": page_id }),
    )
    .await;
    let session = opened["result"]["structuredContent"]["session"]
        .as_str()
        .expect("session id")
        .to_owned();

    let doc = LoroDoc::new();
    let snap = env
        .crdt_backend
        .as_ref()
        .unwrap()
        .snapshot_at(page_id, 1)
        .await
        .unwrap()
        .expect("v1 snapshot");
    doc.import(&snap).unwrap();
    let vv = doc.oplog_vv();
    let text = doc.get_text("body");
    let current = text.to_string();
    let insert_at = current
        .find("\n---\n")
        .expect("closing frontmatter delimiter");
    text.insert(
        insert_at,
        "\nbackend_ref:\n  kind: sql_view\n  view: vw_private_orders__rows",
    )
    .unwrap();
    doc.commit();
    let op_bytes = doc.export(ExportMode::updates(&vv)).unwrap();
    let applied = call_as(
        &env.process,
        &alice,
        "apply_op",
        json!({ "session": session, "op": B64.encode(&op_bytes) }),
    )
    .await;
    assert_eq!(
        applied["result"]["structuredContent"]["ok"], true,
        "{applied}"
    );

    // close_session commit must reject backend_ref.
    let closed = call_as(
        &env.process,
        &alice,
        "close_session",
        json!({ "session": session, "commit": true }),
    )
    .await;
    let csc = &closed["result"]["structuredContent"];
    assert_eq!(
        csc["ok"], false,
        "close_session must reject backend_ref: {closed}"
    );
    assert_eq!(csc["issues"][0]["code"], "backend_read_only", "{closed}");

    // Stale-base auto-merge carrying backend_ref from CRDT head must be rejected.
    let clean_edit = "---\nkind: instance\nskill: note\nid: sess-note\nowner: alice\n---\n# Clean\n\nBody edit.\n";
    let merged = call_as(
        &env.process,
        &alice,
        "update_page",
        json!({
            "page_id": page_id,
            "content": clean_edit,
            "base_version": v1,
        }),
    )
    .await;
    let msc = &merged["result"]["structuredContent"];
    if msc["ok"] == true {
        let ex = call_as(
            &env.process,
            &alice,
            "expand",
            json!({ "page_id": page_id }),
        )
        .await;
        assert!(
            ex["result"]["structuredContent"]["frontmatter"]
                .get("backend_ref")
                .is_none(),
            "auto-merge must not persist backend_ref: {ex}"
        );
        assert!(
            ex["result"]["structuredContent"]["backend_projection"].is_null(),
            "auto-merge must not project mismatched view: {ex}"
        );
    } else {
        assert_eq!(
            msc["issues"][0]["code"], "backend_read_only",
            "rejected auto-merge must report backend_read_only: {merged}"
        );
    }

    env.process.shutdown().await;
}

#[tokio::test]
async fn maintenance_paths_collisions_and_admin_cleanup() {
    let env = setup(false).await;
    let admin = env
        .process
        .mint_token_with_sub(TENANT, Role::Admin, "admin");
    let other_dir = TempDir::new().unwrap();
    std::fs::write(
        other_dir.path().join("other.json"),
        br#"[{"deal_id":"other","title":"OTHER"}]"#,
    )
    .unwrap();

    // Colliding instance id `bob_deal` vs existing `bob-deal` is rejected by create_instance.
    let other_binding = SqlViewBinding {
        connector: SqlConnector::JsonDir,
        attach: None,
        relation: other_dir.path().to_str().unwrap().to_owned(),
        filter: None,
        project: Default::default(),
        search_text: Vec::new(),
    };
    let collide = SqlViewBackend::new(Arc::clone(&env.indexer))
        .create_instance("private-deal", &other_binding, "bob_deal", "# collide")
        .await;
    assert!(
        collide.is_err(),
        "colliding view identifier must be rejected: {collide:?}"
    );

    // Pre-existing page claiming another view with a different source.
    let dup_page_id = "markdown/instances/private-deal/bob_deal.md";
    let dup_md = format!(
        "---\n\
         kind: instance\n\
         skill: private-deal\n\
         id: bob_deal\n\
         owner: alice\n\
         backend_ref:\n\
        \x20 kind: sql_view\n\
        \x20 view: vw_private_deal__bob_deal\n\
        \x20 source_schema_fingerprint: mismatch\n\
        \x20 source:\n\
        \x20   connector: json_dir\n\
        \x20   relation: \"{}\"\n\
         ---\n\
         # duplicate\n",
        other_dir.path().display()
    );
    env.indexer.update_page(dup_page_id, &dup_md).await.unwrap();

    let statuses = env.indexer.validate_bindings().await.unwrap();
    let dup_status = statuses
        .iter()
        .find(|s| s.page_id == dup_page_id)
        .expect("duplicate page status");
    assert_eq!(
        dup_status.status, "backend_unavailable",
        "validate_bindings must refuse colliding/unowned binding: {dup_status:?}"
    );
    // Original view must NOT have been overwritten with other_dir's row.
    let rows = env
        .indexer
        .project_view("vw_private_deal__bob_deal", 10)
        .await
        .unwrap();
    assert_eq!(
        rows[0]["title"], "Private Deal",
        "validate_bindings must not overwrite existing view: {rows:?}"
    );

    // Search must not surface hits for the colliding duplicate page.
    let alice = env
        .process
        .mint_token_with_sub(TENANT, Role::Agent, "alice");
    let dup_search = call_as(
        &env.process,
        &alice,
        "search",
        json!({ "q": "Private Deal", "k": 10 }),
    )
    .await;
    let dup_hit_ids: Vec<&str> = dup_search["result"]["structuredContent"]["hits"]
        .as_array()
        .map(|arr| arr.iter().filter_map(|h| h["page_id"].as_str()).collect())
        .unwrap_or_default();
    assert!(
        !dup_hit_ids.contains(&dup_page_id),
        "colliding duplicate must not receive search hits from shared view: {dup_search}"
    );

    // Admin delete_page can remove a stored page carrying an invalid backend_ref.
    let del = call_as(
        &env.process,
        &admin,
        "delete_page",
        json!({ "page_id": dup_page_id }),
    )
    .await;
    assert_eq!(
        del["result"]["structuredContent"]["ok"], true,
        "admin must be able to delete invalid page: {del}"
    );

    // Owner bob-deal remains accessible and its search projection stays intact.
    let bob = env.process.mint_token_with_sub(TENANT, Role::Agent, "bob");
    let legit = call_as(
        &env.process,
        &bob,
        "expand",
        json!({ "page_id": "markdown/instances/private-deal/bob-deal.md" }),
    )
    .await;
    assert_eq!(
        legit["result"]["structuredContent"]["backend_projection"]["rows"][0]["title"],
        "Private Deal",
        "owner instance must remain intact after cleanup: {legit}"
    );
    let search_hits = call_as(
        &env.process,
        &bob,
        "search",
        json!({ "q": "Private Deal", "k": 10 }),
    )
    .await;
    let hit_ids: Vec<&str> = search_hits["result"]["structuredContent"]["hits"]
        .as_array()
        .map(|arr| arr.iter().filter_map(|h| h["page_id"].as_str()).collect())
        .unwrap_or_default();
    assert!(
        hit_ids.contains(&"markdown/instances/private-deal/bob-deal.md"),
        "deleting duplicate must not wipe owner search projection: {search_hits}"
    );

    assert!(env.record_dir.join("deal.json").exists());

    // Changeset pre-flight rejects any member carrying backend_ref before siblings land.
    let sibling_id = "markdown/instances/note/cs-sibling.md";
    let bad_id = "markdown/instances/note/cs-with-ref.md";
    let cs_id = "cs-backend-check";
    let make_draft = |target: &str, content: &str| escurel_index::drafts::NewDraft {
        target_page_id: target.to_owned(),
        content: content.to_owned(),
        base_sha256: Some(String::new()),
        author: "alice".to_owned(),
        event_id: None,
        changeset_id: Some(cs_id.to_owned()),
        base_version: None,
        run_id: None,
        root_event_id: None,
        minted_by: None,
        requested_by: None,
        origin: None,
        editors: Vec::new(),
        editors_complete: false,
        filed_by: Vec::new(),
        authors: Vec::new(),
        notices: Vec::new(),
    };
    env.indexer
        .create_draft(make_draft(
            sibling_id,
            "---\nkind: instance\nskill: note\nid: cs-sibling\nowner: alice\n---\n# Sibling\n",
        ))
        .await
        .unwrap();
    env.indexer
        .create_draft(make_draft(
            bad_id,
            "---\nkind: instance\nskill: note\nid: cs-with-ref\nowner: alice\nbackend_ref:\n  kind: sql_view\n  view: vw_private_orders__rows\n---\n# Ref\n",
        ))
        .await
        .unwrap();
    let promoted = call_as(
        &env.process,
        &admin,
        "promote_changeset",
        json!({ "changeset_id": cs_id }),
    )
    .await;
    let psc = &promoted["result"]["structuredContent"];
    assert_eq!(
        psc["ok"], false,
        "promote_changeset must refuse backend_ref member: {promoted}"
    );
    assert_eq!(psc["issues"][0]["code"], "backend_read_only", "{promoted}");
    assert!(
        env.indexer
            .read_page_markdown(sibling_id)
            .await
            .unwrap()
            .is_none(),
        "sibling draft in refused changeset must not land"
    );

    env.process.shutdown().await;
}
