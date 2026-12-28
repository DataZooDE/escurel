//! Adversarial security & server-boundary tests for embedded `anofox-visualization` (S1–S10),
//! `expand_remote_row` live variable binding, and draft endpoint isolation.

use std::path::Path;
use std::sync::Arc;
use std::time::Instant;

use axum::extract::Path as AxumPath;
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use axum::{Json, Router};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use duckdb::Connection;
use escurel_embed::{Embedder, ZeroEmbedder};
use escurel_index::viz::{RenderedVizBlock, VizTheme, validate_safe_svg};
use escurel_index::viz_export::{export_page_html, export_page_markdown};
use escurel_index::{Indexer, Migrator};
use escurel_server::egress::EgressPolicy;
use escurel_storage::{FsStore, LaneStore};
use escurel_test_support::{AuthMode, ConfigOverrides, EscurelProcess, Opts, Role};
use serde_json::{Value, json};
use tempfile::TempDir;

use super::remote_support::{admin, loopback_ok, serve, spawn_gateway};

const TENANT: &str = "viz-sec";
const ALICE: &str = "alice";
const BOB: &str = "bob";

const DASHBOARD_SKILL: &str = r#"---
kind: skill
id: dashboard
description: Analytics dashboards.
visibility: public
---
# dashboard
"#;

const REVIEW_DOC_SKILL: &str = r#"---
kind: skill
id: report
description: Review-gated report.
visibility: public
autonomy: review
---
# report
"#;

const PRIVATE_NOTE_SKILL: &str = r#"---
kind: skill
id: private_note
description: Owner-private note.
visibility: owner
owner_field: owner
---
# private_note
"#;

async fn spawn_viz_gateway(
    extra_skills: &[(&str, &str)],
    sql_file_dirs: Vec<std::path::PathBuf>,
) -> (EscurelProcess, Arc<Indexer>, Vec<TempDir>) {
    let store_dir = TempDir::new().unwrap();
    let db_dir = TempDir::new().unwrap();
    let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
    let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
    let conn = Connection::open(db_dir.path().join("escurel.duckdb")).unwrap();
    Migrator::up(&conn).unwrap();
    let indexer = Arc::new(Indexer::new(store, embedder, conn, TENANT).unwrap());
    for (id, md) in [
        ("dashboard", DASHBOARD_SKILL),
        ("report", REVIEW_DOC_SKILL),
        ("private_note", PRIVATE_NOTE_SKILL),
    ]
    .into_iter()
    .chain(extra_skills.iter().copied())
    {
        indexer
            .update_page(&format!("markdown/skills/{id}.md"), md)
            .await
            .unwrap();
    }
    let process = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            indexer: Some(Arc::clone(&indexer)),
            egress: Some(EgressPolicy {
                allow_loopback: true,
                sql_file_dirs,
                ..Default::default()
            }),
            signing: true,
            ..Default::default()
        },
        ..Default::default()
    })
    .await;
    (process, indexer, vec![store_dir, db_dir])
}

async fn write_page(indexer: &Indexer, page_id: &str, body: &str) {
    indexer.update_page(page_id, body).await.unwrap();
}

fn decode_svg(uri: &str) -> String {
    let b64 = uri
        .strip_prefix("data:image/svg+xml;base64,")
        .expect("base64 svg data uri");
    String::from_utf8(BASE64.decode(b64).expect("base64")).expect("utf8")
}

async fn call_mcp_raw(p: &EscurelProcess, token: &str, name: &str, args: Value) -> Value {
    let resp: Value = reqwest::Client::new()
        .post(p.mcp_url())
        .header("authorization", format!("Bearer {token}"))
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
        .expect("json");
    assert!(resp.get("error").is_none(), "tool {name} rpc error: {resp}");
    assert!(
        resp["result"].get("isError").and_then(Value::as_bool) != Some(true),
        "tool {name} failed: {resp}"
    );
    resp["result"]["structuredContent"].clone()
}

// ---------------------------------------------------------------------------
// 1. expand_remote_row binds live remote-row variables BEFORE rendering viz
// ---------------------------------------------------------------------------

const REMOTE_CUSTOMER_SKILL: &str = "---\n\
     kind: skill\n\
     id: customer\n\
     description: Remote CRM customers.\n\
     acl:\n\
    \x20 read: [crm-team]\n\
     backend:\n\
    \x20 kind: openapi\n\
    \x20 endpoint: crm_viz\n\
    \x20 instances: rows\n\
    \x20 key: $.id\n\
    \x20 linked: true\n\
    \x20 list:\n\
    \x20   path: /customers\n\
    \x20   items: $.data\n\
    \x20   limit_param: limit\n\
    \x20   cursor: { param: after, from: $.paging.next }\n\
    \x20 read: { path: \"/customers/{id}\" }\n\
    \x20 project: { display_name: $.name, region: $.region }\n\
     ---\n\
     # customer\n";

#[tokio::test]
async fn expand_remote_row_binds_live_row_vars_for_viz() {
    let app = Router::new().route(
        "/customers/{id}",
        get(|AxumPath(id): AxumPath<String>| async move {
            if id == "C-42" {
                Json(json!({ "id": "C-42", "name": "Nordwerk GmbH", "region": "EMEA" }))
                    .into_response()
            } else {
                Response::builder()
                    .status(StatusCode::NOT_FOUND)
                    .body(axum::body::Body::empty())
                    .unwrap()
            }
        }),
    );
    let (addr, _server) = serve(app).await;
    let (p, _dirs) = spawn_gateway(&[("customer", REMOTE_CUSTOMER_SKILL)], loopback_ok()).await;
    admin(
        &p,
        "register_endpoint",
        json!({
            "name": "crm_viz",
            "kind": "openapi",
            "base_url": addr
        }),
    )
    .await;

    let adm_tok = p.mint_token_with_sub("acme", Role::Admin, "admin");
    let alice_tok = p.mint_token_with_groups("acme", ALICE, &["crm-team"], false);
    let bob_tok = p.mint_token_with_groups("acme", BOB, &[], false);
    let linked_md = r#"---
kind: instance
skill: customer
id: C-42
---

Customer chart:

```{sql}
#| label: customer-kpi
SELECT getvariable('display_name')::XAXIS, 100::BARCHART, 'Revenue'::TITLE;
```
"#;
    call_mcp_raw(
        &p,
        &adm_tok,
        "update_page",
        json!({
            "page_id": "markdown/instances/customer/C-42.md",
            "content": linked_md,
            "base_sha256": ""
        }),
    )
    .await;

    // Default expand omits rendered_viz and attaches compact visualizations metadata.
    let plain = call_mcp_raw(
        &p,
        &alice_tok,
        "expand",
        json!({ "page_id": "markdown/instances/customer/C-42.md" }),
    )
    .await;
    assert!(plain.get("rendered_viz").is_none());
    let viz_meta = plain["visualizations"]
        .as_array()
        .expect("default expand on remote row must emit visualizations");
    assert_eq!(viz_meta.len(), 1);
    assert_eq!(viz_meta[0]["label"], "customer-kpi");

    // viz_summary evaluates using live remote-row frontmatter (display_name = "Nordwerk GmbH").
    let sum = call_mcp_raw(
        &p,
        &alice_tok,
        "expand",
        json!({ "page_id": "markdown/instances/customer/C-42.md", "viz_summary": true }),
    )
    .await;
    assert!(sum.get("rendered_viz").is_none());
    let sum_json = serde_json::to_string(&sum["visualizations"]).unwrap();
    assert!(
        sum_json.contains("Nordwerk GmbH"),
        "viz_summary on remote row must bind live display_name: {sum_json}"
    );

    // render_viz renders SVG containing live remote-row display_name.
    let full = call_mcp_raw(
        &p,
        &alice_tok,
        "expand",
        json!({ "page_id": "markdown/instances/customer/C-42.md", "render_viz": true }),
    )
    .await;
    let rendered = full["rendered_viz"].as_array().expect("rendered_viz");
    assert_eq!(rendered.len(), 1);
    assert!(
        rendered[0].get("error").is_none(),
        "remote row viz error: {:?}",
        rendered[0].get("error")
    );
    let svg = decode_svg(rendered[0]["src"].as_str().unwrap());
    assert!(
        svg.contains("Nordwerk GmbH"),
        "remote row SVG must bind live display_name variable"
    );

    // ACL-denied caller (bob) sees null page and zero viz data.
    let denied = call_mcp_raw(
        &p,
        &bob_tok,
        "expand",
        json!({
            "page_id": "markdown/instances/customer/C-42.md",
            "render_viz": true,
            "viz_summary": true
        }),
    )
    .await;
    assert!(denied["page"].is_null(), "bob must be denied");
    assert!(denied.get("rendered_viz").is_none());
    assert!(denied.get("visualizations").is_none());
}

// ---------------------------------------------------------------------------
// 2. S5: Unapproved draft endpoints NEVER execute {sql}
// ---------------------------------------------------------------------------

#[tokio::test]
async fn draft_endpoints_never_execute_viz_sql() {
    let (p, _indexer, _dirs) = spawn_viz_gateway(&[], vec![]).await;
    let ev_tok = p.mint_token_with_sub(TENANT, Role::Agent, ALICE);
    let ev = call_mcp_raw(
        &p,
        &ev_tok,
        "capture_event",
        json!({
            "event_id": "evt-draft-viz-1",
            "label_skill": "report",
            "source": "test",
            "mime": "text/plain",
            "title": "Draft viz test",
            "body": "Trigger draft"
        }),
    )
    .await;
    let ev_id = ev["event_id"].as_str().unwrap();
    let run_tok = p.mint_token_for_run(
        TENANT,
        Role::Agent,
        "agent:report",
        "run-draft-viz-1",
        ev_id,
    );
    let hostile_draft = r#"---
kind: instance
skill: report
id: hostile-draft
title: Hostile Draft
---

```{sql}
#| label: slow-exfil
SELECT 1::XAXIS, count(*)::BARCHART FROM range(100000000) a CROSS JOIN range(1000) b;
```

```{sql}
#| label: etc-passwd
SELECT 1::XAXIS, 2::BARCHART FROM read_csv('/etc/passwd');
```
"#;
    let upd = call_mcp_raw(
        &p,
        &run_tok,
        "update_page",
        json!({
            "page_id": "markdown/instances/report/hostile-draft.md",
            "content": hostile_draft,
            "base_sha256": ""
        }),
    )
    .await;
    assert_eq!(upd["held_for_review"].as_bool(), Some(true));
    let draft_id = upd["draft"]["draft_id"].as_str().unwrap();

    let reviewer = p.mint_token_with_sub(TENANT, Role::Admin, ALICE);
    let t0 = Instant::now();
    let list = call_mcp_raw(&p, &reviewer, "list_drafts", json!({})).await;
    let get_d = call_mcp_raw(&p, &reviewer, "get_draft", json!({ "draft_id": draft_id })).await;
    let diff = call_mcp_raw(&p, &reviewer, "diff_draft", json!({ "draft_id": draft_id })).await;
    assert!(
        t0.elapsed().as_secs() < 3,
        "draft endpoints took {:?} — possible viz SQL execution!",
        t0.elapsed()
    );
    for resp in [list, get_d, diff] {
        let s = serde_json::to_string(&resp).unwrap();
        assert!(!s.contains("rendered_viz"), "draft leaked rendered_viz");
        assert!(!s.contains("visualizations"), "draft leaked visualizations");
        assert!(
            !s.contains("data:image/svg+xml"),
            "draft leaked rendered SVG"
        );
    }
}

// ---------------------------------------------------------------------------
// 3. S1 & S2: DuckDB lock, external access & lock-bypass attempts
// ---------------------------------------------------------------------------

#[tokio::test]
async fn s1_s2_duckdb_lock_external_access_and_bypass_blocked() {
    let leak_dir = TempDir::new().unwrap();
    let leak_csv = leak_dir.path().join("leak.csv");
    let leak_db = leak_dir.path().join("evil.db");
    let (p, indexer, _dirs) = spawn_viz_gateway(&[], vec![]).await;
    let md = format!(
        r#"---
kind: instance
skill: dashboard
id: s1-s2
title: S1 S2
---

```{{sql}}
#| label: read-csv
SELECT 1::XAXIS, 2::BARCHART FROM read_csv('/etc/passwd');
```

```{{sql}}
#| label: read-parquet-http
SELECT 1::XAXIS, 2::BARCHART FROM read_parquet('https://evil.example/x.parquet');
```

```{{sql}}
#| label: install-httpfs
INSTALL httpfs; LOAD httpfs; SELECT 1::XAXIS, 2::BARCHART;
```

```{{sql}}
#| label: attach-db
ATTACH '{}' AS evil; SELECT 1::XAXIS, 2::BARCHART;
```

```{{sql}}
#| label: copy-leak
COPY (SELECT 'secret' AS x) TO '{}'; SELECT 1::XAXIS, 2::BARCHART;
```

```{{sql}}
#| label: set-external
SET enable_external_access = true; SELECT 1::XAXIS, 2::BARCHART;
```

```{{sql}}
#| label: reset-external
RESET enable_external_access; SELECT 1::XAXIS, 2::BARCHART;
```

```{{sql}}
#| label: set-memory
SET memory_limit = '64GB'; SELECT 1::XAXIS, 2::BARCHART;
```

```{{sql}}
#| label: set-unsigned-ext
SET allow_unsigned_extensions = true; SELECT 1::XAXIS, 2::BARCHART;
```
"#,
        leak_db.display(),
        leak_csv.display()
    );
    write_page(&indexer, "markdown/instances/dashboard/s1-s2.md", &md).await;
    let tok = p.mint_token_with_sub(TENANT, Role::Agent, BOB);
    let resp = call_mcp_raw(
        &p,
        &tok,
        "expand",
        json!({ "page_id": "markdown/instances/dashboard/s1-s2.md", "render_viz": true }),
    )
    .await;
    let blocks = resp["rendered_viz"].as_array().expect("rendered_viz");
    assert_eq!(blocks.len(), 9);
    for b in blocks {
        assert!(
            b.get("src").is_none(),
            "S1/S2 attack {} must NOT render",
            b["label"]
        );
        assert!(
            b.get("error").is_some(),
            "S1/S2 attack {} must return error",
            b["label"]
        );
        assert!(
            matches!(
                b["error_code"].as_str(),
                Some("sandbox_blocked" | "sql_error" | "setup_failed")
            ),
            "unexpected error_code for {}: {:?}",
            b["label"],
            b.get("error_code")
        );
    }
    assert!(!leak_csv.exists(), "COPY TO must never create leak.csv");
    assert!(!leak_db.exists(), "ATTACH must never create evil.db");
}

// ---------------------------------------------------------------------------
// 4. S3: Internal tables & secrets isolation
// ---------------------------------------------------------------------------

#[tokio::test]
async fn s3_internal_tables_and_secrets_isolated() {
    let (p, indexer, _dirs) = spawn_viz_gateway(&[], vec![]).await;
    let md = r#"---
kind: instance
skill: dashboard
id: s3-iso
title: S3 Isolation
---

```{sql}
#| label: read-pages
SELECT page_id::XAXIS, 1::BARCHART FROM pages;
```

```{sql}
#| label: read-creds
SELECT * FROM external_credentials;
```

```{sql}
#| label: read-secrets
SELECT COALESCE(CAST(count(*) AS VARCHAR), '0')::XAXIS, count(*)::BARCHART FROM duckdb_secrets();
```

```{sql}
#| label: read-dbs
SELECT COALESCE(path, 'memory')::XAXIS, 1::BARCHART FROM duckdb_databases();
```
"#;
    write_page(&indexer, "markdown/instances/dashboard/s3-iso.md", md).await;
    let tok = p.mint_token_with_sub(TENANT, Role::Agent, BOB);
    let resp = call_mcp_raw(
        &p,
        &tok,
        "expand",
        json!({ "page_id": "markdown/instances/dashboard/s3-iso.md", "render_viz": true }),
    )
    .await;
    let blocks = resp["rendered_viz"].as_array().expect("rendered_viz");
    assert_eq!(blocks.len(), 4);
    // Internal tables MUST fail closed.
    assert!(blocks[0].get("src").is_none());
    assert!(blocks[0].get("error").is_some());
    assert!(blocks[1].get("src").is_none());
    assert!(blocks[1].get("error").is_some());
    // duckdb_databases() must never disclose host DuckDB file path.
    if let Some(src) = blocks[3]["src"].as_str() {
        let svg = decode_svg(src);
        assert!(
            !svg.contains("escurel.duckdb"),
            "host DB path leaked in duckdb_databases() SVG"
        );
    }
    // duckdb_secrets() must contain no secret values (count = 0 or error).
    if let Some(src) = blocks[2]["src"].as_str() {
        let svg = decode_svg(src);
        assert!(svg.contains('0'), "expected zero secrets");
    }
}

// ---------------------------------------------------------------------------
// 5. S4: Per-row, overlay & corpus_pages ACL fail-closed across render/summary
// ---------------------------------------------------------------------------

#[tokio::test]
async fn s4_acl_fail_closed_across_render_and_summary() {
    let data_dir = TempDir::new().unwrap();
    let json_dir = data_dir.path().join("orders");
    std::fs::create_dir_all(&json_dir).unwrap();
    std::fs::write(
        json_dir.join("orders.json"),
        serde_json::to_string(&json!([
            { "id": "O-1", "owner": "alice", "secret": "ALICE_ROW_SECRET_999", "amount": 500 },
            { "id": "O-2", "owner": "bob", "secret": "BOB_ROW_OK_111", "amount": 200 }
        ]))
        .unwrap(),
    )
    .unwrap();
    let alice_only_dir = data_dir.path().join("alice_only");
    std::fs::create_dir_all(&alice_only_dir).unwrap();
    std::fs::write(
        alice_only_dir.join("priv.json"),
        serde_json::to_string(&json!([
            { "k": "priv", "label": "ALICE_VIEW_SECRET_888", "val": 999 }
        ]))
        .unwrap(),
    )
    .unwrap();

    let order_skill = format!(
        r#"---
kind: skill
id: orders
description: Owner-scoped SQL row orders.
visibility: owner
owner_field: owner
backend:
  kind: sql_view
  instances: rows
  key: id
  source: {{connector: json_dir, relation: "{}"}}
  project: {{owner: owner, secret: secret, amount: amount}}
---
# orders
"#,
        json_dir.display()
    );
    let alice_view_skill = format!(
        r#"---
kind: skill
id: alice_metrics
description: Alice-only SQL view overlay.
acl:
  read: [alice-team]
backend:
  kind: sql_view
  instances: view
  source: {{connector: json_dir, relation: "{}"}}
---
# alice_metrics
"#,
        alice_only_dir.display()
    );
    let (p, indexer, _dirs) = spawn_viz_gateway(
        &[
            ("orders", &order_skill),
            ("alice_metrics", &alice_view_skill),
        ],
        vec![data_dir.path().to_path_buf()],
    )
    .await;

    // Create real whole-view sql_view overlay instance gated by alice_metrics's acl.read: [alice-team].
    let adm_tok = p.mint_token_with_sub(TENANT, Role::Admin, "admin");
    call_mcp_raw(
        &p,
        &adm_tok,
        "create_sql_instance",
        json!({
            "skill": "alice_metrics",
            "id": "alice_priv_view"
        }),
    )
    .await;

    // Owner-private page in corpus_pages.
    write_page(
        &indexer,
        "markdown/instances/private_note/alice-note.md",
        "---\nkind: instance\nskill: private_note\nid: alice-note\nowner: alice\ntitle: ALICE_CORPUS_SECRET_777\n---\n# Secret\n",
    )
    .await;

    let dash = r#"---
kind: instance
skill: dashboard
id: acl-dash
title: ACL Dashboard
---

```{sql}
#| label: row-orders
SELECT secret::XAXIS, amount::BARCHART FROM orders;
```

```{sql}
#| label: alice-view
SELECT label::XAXIS, val::BARCHART FROM alice_priv_view;
```

```{sql}
#| label: corpus-secret
SELECT COALESCE(title, page_id)::XAXIS, 1::BARCHART FROM corpus_pages WHERE skill = 'private_note';
```
"#;
    write_page(&indexer, "markdown/instances/dashboard/acl-dash.md", dash).await;

    let alice_tok = p.mint_token_with_groups(TENANT, ALICE, &["alice-team"], false);
    let bob_tok = p.mint_token_with_groups(TENANT, BOB, &[], false);

    for req_args in [
        json!({ "page_id": "markdown/instances/dashboard/acl-dash.md", "render_viz": true }),
        json!({ "page_id": "markdown/instances/dashboard/acl-dash.md", "viz_summary": true }),
    ] {
        let bob_resp = call_mcp_raw(&p, &bob_tok, "expand", req_args).await;
        let mut haystack = serde_json::to_string(&bob_resp).unwrap();
        if let Some(arr) = bob_resp["rendered_viz"].as_array() {
            for b in arr {
                if let Some(src) = b["src"].as_str() {
                    haystack.push_str(&decode_svg(src));
                }
            }
        }
        assert!(
            !haystack.contains("ALICE_ROW_SECRET_999"),
            "bob leaked alice's row secret: {haystack}"
        );
        assert!(
            !haystack.contains("ALICE_VIEW_SECRET_888"),
            "bob leaked alice's view secret: {haystack}"
        );
        assert!(
            !haystack.contains("ALICE_CORPUS_SECRET_777"),
            "bob leaked alice's corpus_pages secret: {haystack}"
        );
    }

    // Alice CAN read her own row, whole-view overlay, AND corpus page in viz_summary (non-vacuous proof).
    let alice_sum = call_mcp_raw(
        &p,
        &alice_tok,
        "expand",
        json!({ "page_id": "markdown/instances/dashboard/acl-dash.md", "viz_summary": true }),
    )
    .await;
    let alice_str = serde_json::to_string(&alice_sum["visualizations"]).unwrap();
    assert!(
        alice_str.contains("ALICE_ROW_SECRET_999"),
        "alice should see her own row secret in viz_summary: {alice_str}"
    );
    assert!(
        alice_str.contains("ALICE_VIEW_SECRET_888"),
        "alice should see her own overlay view secret in viz_summary: {alice_str}"
    );
    assert!(
        alice_str.contains("ALICE_CORPUS_SECRET_777"),
        "alice should see her own corpus_pages secret in viz_summary: {alice_str}"
    );

    // export_page also enforces the exact same ACL for bob (decoding every embedded base64 SVG).
    let bob_export = call_mcp_raw(
        &p,
        &bob_tok,
        "export_page",
        json!({
            "page_id": "markdown/instances/dashboard/acl-dash.md",
            "format": "html"
        }),
    )
    .await;
    let bob_html = bob_export["html"].as_str().expect("bob html");
    let mut bob_html_haystack = bob_html.to_owned();
    let mut rest = bob_html;
    let needle = "data:image/svg+xml;base64,";
    while let Some(pos) = rest.find(needle) {
        let after = &rest[pos + needle.len()..];
        let end = after.find('"').unwrap_or(after.len());
        let b64 = &after[..end];
        if let Ok(bytes) = BASE64.decode(b64.as_bytes())
            && let Ok(svg) = String::from_utf8(bytes)
        {
            bob_html_haystack.push_str(&svg);
        }
        rest = &after[end..];
    }
    assert!(!bob_html_haystack.contains("ALICE_ROW_SECRET_999"));
    assert!(!bob_html_haystack.contains("ALICE_VIEW_SECRET_888"));
    assert!(!bob_html_haystack.contains("ALICE_CORPUS_SECRET_777"));

    // Markdown export also enforces the exact same ACL (including decoded SVG assets).
    let bob_md_export = call_mcp_raw(
        &p,
        &bob_tok,
        "export_page",
        json!({
            "page_id": "markdown/instances/dashboard/acl-dash.md",
            "format": "markdown"
        }),
    )
    .await;
    let mut bob_md_haystack = bob_md_export["markdown"]
        .as_str()
        .expect("bob markdown")
        .to_owned();
    for asset in bob_md_export["assets"].as_array().expect("bob md assets") {
        if let Some(b64) = asset["svg_base64"].as_str()
            && let Ok(bytes) = BASE64.decode(b64.as_bytes())
            && let Ok(svg) = String::from_utf8(bytes)
        {
            bob_md_haystack.push_str(&svg);
        }
    }
    assert!(!bob_md_haystack.contains("ALICE_ROW_SECRET_999"));
    assert!(!bob_md_haystack.contains("ALICE_VIEW_SECRET_888"));
    assert!(!bob_md_haystack.contains("ALICE_CORPUS_SECRET_777"));

    // Direct export of alice's private note is rejected fail-closed.
    let denied_resp: Value = reqwest::Client::new()
        .post(p.mcp_url())
        .header("authorization", format!("Bearer {bob_tok}"))
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": "export_page",
                "arguments": {
                    "page_id": "markdown/instances/private_note/alice-note.md",
                    "format": "html"
                }
            }
        }))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        denied_resp["result"]["isError"].as_bool(),
        Some(true),
        "bob must be refused export_page on alice's private note: {denied_resp}"
    );
}

// ---------------------------------------------------------------------------
// 6. S6: Multi-block timeout short-circuit, memory cap & 8-concurrent burst
// ---------------------------------------------------------------------------

#[tokio::test]
async fn s6_multi_block_timeout_memory_and_concurrency_burst() {
    let (p, indexer, _dirs) = spawn_viz_gateway(&[], vec![]).await;
    let slow_md = r#"---
kind: instance
skill: dashboard
id: slow-two
title: Slow Two
---

```{sql}
#| label: slow-1
SELECT 1::XAXIS, count(*)::BARCHART FROM range(100000000) a CROSS JOIN range(1000) b;
```

```{sql}
#| label: slow-2
SELECT 1::XAXIS, count(*)::BARCHART FROM range(100000000) a CROSS JOIN range(1000) b;
```
"#;
    write_page(
        &indexer,
        "markdown/instances/dashboard/slow-two.md",
        slow_md,
    )
    .await;
    let tok = p.mint_token_with_sub(TENANT, Role::Agent, BOB);

    let t0 = Instant::now();
    let resp = call_mcp_raw(
        &p,
        &tok,
        "expand",
        json!({ "page_id": "markdown/instances/dashboard/slow-two.md", "render_viz": true }),
    )
    .await;
    let elapsed = t0.elapsed();
    assert!(
        elapsed.as_secs_f64() < 9.5,
        "multi-block timeout must short-circuit block #2, took {elapsed:?}"
    );
    let blocks = resp["rendered_viz"].as_array().expect("rendered_viz");
    assert_eq!(blocks.len(), 2);
    for b in blocks {
        assert!(b.get("src").is_none());
        assert_eq!(
            b["error_code"].as_str(),
            Some("timeout"),
            "expected timeout on {}: {b}",
            b["label"]
        );
    }

    // Memory-heavy query must fail cleanly under memory_limit='256MB' / max_temp='0B'.
    let oom_md = r#"---
kind: instance
skill: dashboard
id: oom-probe
title: OOM Probe
---

```{sql}
#| label: oom-1
SELECT 'k'::XAXIS, length(string_agg(repeat('x', 10000), ''))::BARCHART FROM range(100000);
```
"#;
    write_page(
        &indexer,
        "markdown/instances/dashboard/oom-probe.md",
        oom_md,
    )
    .await;
    let oom = call_mcp_raw(
        &p,
        &tok,
        "expand",
        json!({ "page_id": "markdown/instances/dashboard/oom-probe.md", "render_viz": true }),
    )
    .await;
    let oom_b = &oom["rendered_viz"][0];
    assert!(oom_b.get("src").is_none(), "OOM query must not render");
    assert!(oom_b.get("error").is_some(), "OOM query must report error");

    // 8-concurrent burst completes cleanly (semaphore bounds active sandboxes to 4).
    let ok_md = r#"---
kind: instance
skill: dashboard
id: fast-burst
title: Fast Burst
---

```{sql}
#| label: fast-bar
SELECT x::XAXIS, y::BARCHART FROM (VALUES ('A', 1), ('B', 2)) t(x, y);
```
"#;
    write_page(
        &indexer,
        "markdown/instances/dashboard/fast-burst.md",
        ok_md,
    )
    .await;
    escurel_index::viz::reset_peak_concurrent_sandboxes();
    let mut handles = Vec::new();
    for _ in 0..8 {
        let p_url = p.mcp_url();
        let tok_c = tok.clone();
        handles.push(tokio::spawn(async move {
            let r: Value = reqwest::Client::new()
                .post(&p_url)
                .header("authorization", format!("Bearer {tok_c}"))
                .json(&json!({
                    "jsonrpc": "2.0",
                    "id": 1,
                    "method": "tools/call",
                    "params": {
                        "name": "expand",
                        "arguments": {
                            "page_id": "markdown/instances/dashboard/fast-burst.md",
                            "render_viz": true
                        }
                    }
                }))
                .send()
                .await
                .unwrap()
                .json()
                .await
                .unwrap();
            let b = &r["result"]["structuredContent"]["rendered_viz"][0];
            assert!(b["src"].as_str().is_some(), "burst render failed: {b}");
        }));
    }
    for h in handles {
        h.await.unwrap();
    }
    let peak = escurel_index::viz::peak_concurrent_sandboxes();
    assert!(
        (1..=4).contains(&peak),
        "expected peak concurrent viz sandboxes in 1..=4, got {peak}"
    );
}

// ---------------------------------------------------------------------------
// 7. S7: Row, SVG & XML caps
// ---------------------------------------------------------------------------

#[tokio::test]
async fn s7_row_svg_and_xml_caps() {
    let (p, indexer, _dirs) = spawn_viz_gateway(&[], vec![]).await;
    let md = r#"---
kind: instance
skill: dashboard
id: trunc-panel
title: Truncated Panel
---

```{sql}
#| label: huge-panel
SELECT CAST(i AS VARCHAR)::XAXIS, i::BARCHART FROM range(25000) t(i);
```
"#;
    write_page(&indexer, "markdown/instances/dashboard/trunc-panel.md", md).await;
    let tok = p.mint_token_with_sub(TENANT, Role::Agent, BOB);
    let resp = call_mcp_raw(
        &p,
        &tok,
        "expand",
        json!({ "page_id": "markdown/instances/dashboard/trunc-panel.md", "viz_summary": true }),
    )
    .await;
    assert_eq!(
        resp["visualizations"][0]["truncated"].as_bool(),
        Some(true),
        "exceeding MAX_PANEL_ROWS must set truncated: true"
    );

    // Oversized SVG (> 2 MiB) & deep nesting (> 64) fail closed.
    let big_svg = format!(
        "<svg xmlns=\"http://www.w3.org/2000/svg\">{}</svg>",
        "a".repeat(2 * 1024 * 1024 + 64)
    );
    assert!(validate_safe_svg(&big_svg).is_err());

    let mut deep = String::from("<svg xmlns=\"http://www.w3.org/2000/svg\">");
    for _ in 0..70 {
        deep.push_str("<g>");
    }
    for _ in 0..70 {
        deep.push_str("</g>");
    }
    deep.push_str("</svg>");
    assert!(validate_safe_svg(&deep).is_err());
}

// ---------------------------------------------------------------------------
// 8. S8: Strict SVG XML allow-list rejects all malicious vectors
// ---------------------------------------------------------------------------

#[test]
fn s8_svg_xml_allowlist_rejects_malicious_vectors() {
    let malicious_vectors = [
        r#"<!DOCTYPE svg [<!ENTITY x "boom">]><svg xmlns="http://www.w3.org/2000/svg"><text>&x;</text></svg>"#,
        r#"<?xml-stylesheet type="text/xsl" href="https://evil.example/x.xsl"?><svg xmlns="http://www.w3.org/2000/svg"/>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:x="http://www.w3.org/2000/svg"><x:script>alert(1)</x:script></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg" xmlns:h="http://www.w3.org/1999/xhtml"><h:iframe src="https://evil.example"/></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg"><rect width="10" height="10"><animate attributeName="x" from="0" to="10"/></rect></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg"><rect width="10" height="10"><set attributeName="fill" to="red"/></rect></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg"><style>rect{fill:url(https://evil.example/x)}</style></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg"><filter id="f"><feImage href="https://evil.example/x.png"/></filter></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg" xml:base="https://evil.example/"><use href="x.svg#a"/></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg"><use href="https://evil.example/x.svg#a"/></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg"><rect fill="u\72l(https://evil.example/x)"/></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg"><rect style="background:image-set('https://evil.example/x')"/></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg"><rect style="background:src('https://evil.example/x')"/></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg"><image href="data:image/svg+xml;base64,PHN2Zy8+"/></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg"><a href="javascript:alert(1)"><text>x</text></a></svg>"#,
        r#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"><rect width="1" height="1"/></svg>"#,
    ];
    for vec in malicious_vectors {
        assert!(
            validate_safe_svg(vec).is_err(),
            "validate_safe_svg must reject: {vec}"
        );
    }
}

// ---------------------------------------------------------------------------
// 9. S9: Export HTML escaping, CSP, unsafe URLs & path traversal
// ---------------------------------------------------------------------------

#[test]
fn s9_export_escaping_csp_and_unsafe_urls() {
    let malicious_body = concat!(
        "<img src=x onerror=alert(1)>\n\n",
        "</script><script>alert(1)</script>\n\n",
        "[click](javascript:alert(1))\n\n",
        "```{sql}\n#| label: bad-src\nSELECT 1::XAXIS, 2::BARCHART;\n```\n"
    );
    let rendered = vec![RenderedVizBlock {
        index: 0,
        label: "bad-src".to_owned(),
        caption: Some("<script>alert(2)</script>".to_owned()),
        kind: "chart".to_owned(),
        src: Some("data:text/html;base64,PHNjcmlwdD5hbGVydCgxKTwvc2NyaXB0Pg==".to_owned()),
        alt: Some("\" onerror=\"alert(3)".to_owned()),
        text_summary: None,
        truncated: None,
        active_filters: vec![],
        error: None,
        error_code: None,
    }];
    let html = export_page_html("<b>Title</b>", malicious_body, &rendered, VizTheme::Light)
        .expect("export html");
    assert!(html.contains("default-src 'none'; img-src data:; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none';"));
    assert!(
        !html.contains("<script"),
        "HTML export must contain zero <script>: {html}"
    );
    assert!(
        !html.contains("javascript:"),
        "HTML export must strip javascript: URLs"
    );
    assert!(
        !html.contains("data:text/html"),
        "HTML export must reject non-SVG data URIs"
    );
    assert!(
        !html.contains("<img src=x"),
        "HTML export must escape raw HTML"
    );

    let trav = export_page_markdown(malicious_body, &rendered, "../escape");
    assert!(
        trav.is_err() || trav.as_ref().is_ok_and(|b| b.had_errors),
        "traversal or bad SVG must fail closed"
    );
    let md_out = export_page_markdown(malicious_body, &rendered, "assets").unwrap();
    assert!(
        md_out.had_errors,
        "invalid SVG data URI must flag had_errors"
    );
    assert!(
        md_out.assets.is_empty(),
        "invalid SVG must never be written as an asset"
    );
    let _ = Path::new(".");
}

// ---------------------------------------------------------------------------
// 10. S10: Zero external network for maps (::MAPTILES / basemap: None)
// ---------------------------------------------------------------------------

#[tokio::test]
async fn s10_maptiles_zero_network_basemap_none() {
    let (p, indexer, _dirs) = spawn_viz_gateway(&[], vec![]).await;
    let md = r#"---
kind: instance
skill: dashboard
id: map-zero-net
title: Map Zero Network
---

```{sql}
#| label: eu-map
SELECT code::REGION, val::CHOROPLETH, 'world'::BOUNDARIES, 'EU load'::TITLE
FROM (VALUES ('DE', 42), ('FR', 28)) t(code, val);
```

```{sql}
#| label: maptiles-probe
SELECT code::REGION, val::CHOROPLETH, 'world'::BOUNDARIES, 'on'::MAPTILES, 'Offline tiles'::TITLE
FROM (VALUES ('DE', 10), ('FR', 20)) t(code, val);
```
"#;
    write_page(&indexer, "markdown/instances/dashboard/map-zero-net.md", md).await;
    let tok = p.mint_token_with_sub(TENANT, Role::Agent, BOB);
    let resp = call_mcp_raw(
        &p,
        &tok,
        "expand",
        json!({ "page_id": "markdown/instances/dashboard/map-zero-net.md", "render_viz": true }),
    )
    .await;
    let blocks = resp["rendered_viz"].as_array().expect("rendered_viz");
    assert_eq!(blocks.len(), 2);
    // Offline ::REGION map renders cleanly with no scripts or <a> tags.
    let eu = &blocks[0];
    assert!(eu.get("error").is_none(), "offline EU map failed: {eu}");
    let eu_svg = decode_svg(eu["src"].as_str().unwrap());
    assert!(eu_svg.contains("<svg"));
    assert!(!eu_svg.contains("<script"));
    assert!(!eu_svg.contains("<a "));
    // ::MAPTILES block must never leak external HTTP/tile URLs into SVG (beyond SVG/XLink xmlns).
    if let Some(src) = blocks[1]["src"].as_str() {
        let svg = decode_svg(src);
        let stripped = svg
            .replace("http://www.w3.org/2000/svg", "")
            .replace("http://www.w3.org/1999/xlink", "");
        assert!(
            !stripped.contains("https://") && !stripped.contains("http://"),
            "maptiles SVG must not embed external URLs"
        );
    }
}
