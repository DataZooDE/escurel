//! End-to-end acceptance test for Direction 1 (`examples/supplier-lead-times/`):
//! - Live `csv_dir` `sql_view` rows (6 suppliers, 15 SKUs, PO history, receipts, disruptions, CUSUM monitor, proposals)
//! - Embedded `anofox-visualization` rendering (`expand(render_viz: true)`) on dashboards AND linked row overlay (`supplier/SUP-04.md`)
//! - `expand(render_viz: false)` omits `rendered_viz` (compact LLM context)
//! - Hostile SQL inside a Markdown page fails safely inside `rendered_viz[i].error`
//! - German Windows-1252 `Prüfbericht` upload decodes umlauts cleanly and is found by `search`
//! - ADR-0010 expectation drift (`provenance_report(kind: "drift")`) flags `castings-q1-reorder-policy`
//! - Human-gated `autonomy: review` `decision` write creates a pending draft + `diff_draft`
//! - `capture_event` + `list_inbox` records a CUSUM drift alarm event

use std::path::PathBuf;
use std::sync::Arc;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use duckdb::Connection;
use escurel_embed::{Embedder, ZeroEmbedder};
use escurel_index::{Indexer, Migrator};
use escurel_storage::{FsStore, LaneStore};
use escurel_test_support::{AuthMode, ConfigOverrides, EscurelProcess, Opts, Role};
use serde_json::{Value, json};
use tempfile::TempDir;

const TENANT: &str = "supplier-lead-times";

fn example_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/supplier-lead-times")
        .canonicalize()
        .expect("examples/supplier-lead-times exists")
}

async fn spawn_supplier_gateway() -> (EscurelProcess, Arc<Indexer>, Vec<TempDir>) {
    let store_dir = TempDir::new().unwrap();
    let db_dir = TempDir::new().unwrap();
    let data_dir = example_dir().join("data");
    let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
    let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
    let conn = Connection::open(db_dir.path().join("escurel.duckdb")).unwrap();
    Migrator::up(&conn).unwrap();
    let indexer = Arc::new(Indexer::new(store, embedder, conn, TENANT).unwrap());
    indexer.set_workspace_data_root(data_dir.clone());
    indexer
        .seed_from_dir(&example_dir())
        .await
        .expect("seed examples/supplier-lead-times");

    let process = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            egress: Some(escurel_server::egress::EgressPolicy {
                allow_loopback: true,
                sql_file_dirs: vec![data_dir],
                ..Default::default()
            }),
            indexer: Some(Arc::clone(&indexer)),
            ..Default::default()
        },
        ..Default::default()
    })
    .await;
    (process, indexer, vec![store_dir, db_dir])
}

async fn call_tool(p: &EscurelProcess, name: &str, args: Value) -> Value {
    let token = match name {
        "ingest_upload" => p.mint_token_with_sub(TENANT, Role::Admin, "purchasing-lead"),
        _ => p.mint_token_with_sub(TENANT, Role::Agent, "purchasing-agent"),
    };
    call_tool_with_token(p, &token, name, args).await
}

async fn call_tool_with_token(p: &EscurelProcess, token: &str, name: &str, args: Value) -> Value {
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
    let result = &resp["result"];
    assert!(
        resp.get("error").is_none(),
        "tool {name} returned JSON-RPC error: {resp}"
    );
    assert!(
        result.get("isError").and_then(Value::as_bool) != Some(true),
        "tool {name} returned error: {resp}"
    );
    if let Some(sc) = result.get("structuredContent") {
        return sc.clone();
    }
    let text = result["content"][0]["text"]
        .as_str()
        .unwrap_or_else(|| panic!("tool {name} missing text payload: {resp}"));
    serde_json::from_str(text).expect("json payload")
}

fn decode_svg(uri: &str) -> String {
    let b64 = uri
        .strip_prefix("data:image/svg+xml;base64,")
        .expect("base64 svg data uri");
    String::from_utf8(BASE64.decode(b64).expect("base64")).expect("utf8")
}

#[tokio::test]
async fn supplier_lead_times_end_to_end_viz_csv_drift_umlauts_and_review() {
    let (p, indexer, _dirs) = spawn_supplier_gateway().await;

    // 1. Live CSV `sql_view` rows: 6 suppliers and 15 SKUs.
    let suppliers = call_tool(&p, "list_instances", json!({ "skill_id": "supplier" })).await;
    assert_eq!(suppliers["instances"].as_array().unwrap().len(), 6);

    let skus = call_tool(&p, "list_instances", json!({ "skill_id": "sku" })).await;
    assert_eq!(skus["instances"].as_array().unwrap().len(), 15);

    // 2. Default expand omits rendered_viz (keeps agent context compact).
    let rel_plain = call_tool(
        &p,
        "expand",
        json!({ "page_id": "markdown/instances/dashboard/q3-2026-supplier-reliability.md" }),
    )
    .await;
    assert!(rel_plain.get("rendered_viz").is_none());

    // 3. expand(render_viz: true) renders every chart, KPI strip, and sparkline table on BOTH dashboards.
    let rel = call_tool(
        &p,
        "expand",
        json!({
            "page_id": "markdown/instances/dashboard/q3-2026-supplier-reliability.md",
            "render_viz": true,
            "viz_width": 920
        }),
    )
    .await;
    let rel_viz = rel["rendered_viz"].as_array().expect("rendered_viz array");
    assert_eq!(
        rel_viz.len(),
        5,
        "expected KPI + boxplot + scatter + table + bar"
    );
    for block in rel_viz {
        assert!(
            block.get("error").is_none(),
            "reliability viz {} failed: {}",
            block["label"],
            block["error"]
        );
        let svg = decode_svg(block["src"].as_str().expect("svg src"));
        assert!(svg.contains("<svg"), "missing <svg in {}", block["label"]);
        assert!(!svg.to_ascii_lowercase().contains("<script"));
        assert!(
            block["text_summary"]
                .as_str()
                .is_some_and(|s| !s.trim().is_empty()),
            "Q3 reliability block {} missing text_summary: {block}",
            block["label"]
        );
    }
    let scorecard_svg = decode_svg(rel_viz[3]["src"].as_str().unwrap());
    assert!(
        scorecard_svg.contains("Castings"),
        "scorecard missing Castings"
    );
    assert!(
        scorecard_svg.contains("polyline") || scorecard_svg.contains("path"),
        "scorecard missing monthly sparkline"
    );

    let drift_dash = call_tool(
        &p,
        "expand",
        json!({
            "page_id": "markdown/instances/dashboard/castings-drift-investigation.md",
            "render_viz": true,
            "viz_width": 920
        }),
    )
    .await;
    let drift_viz = drift_dash["rendered_viz"]
        .as_array()
        .expect("drift rendered_viz");
    assert_eq!(
        drift_viz.len(),
        3,
        "expected fan chart + CUSUM + proposals table"
    );
    for block in drift_viz {
        assert!(
            block.get("error").is_none(),
            "drift viz {} failed: {}",
            block["label"],
            block["error"]
        );
        let svg = decode_svg(block["src"].as_str().expect("svg src"));
        assert!(svg.contains("<svg"));
    }

    // 4. Linked row overlay (`supplier/SUP-04.md`) renders supplier-scoped scatter using getvariable('supplier_id').
    let sup04 = call_tool(
        &p,
        "expand",
        json!({
            "page_id": "markdown/instances/supplier/SUP-04.md",
            "render_viz": true
        }),
    )
    .await;
    let sup_viz = sup04["rendered_viz"].as_array().expect("sup04 viz");
    assert_eq!(sup_viz.len(), 1);
    assert!(
        sup_viz[0].get("error").is_none(),
        "SUP-04 viz failed: {:?}",
        sup_viz[0].get("error")
    );
    let sup_svg = decode_svg(sup_viz[0]["src"].as_str().unwrap());
    assert!(
        sup_svg.contains("Castings"),
        "SUP-04 chart should interpolate supplier name"
    );

    // 5. Hostile SQL in a dashboard page fails safely inside rendered_viz[i].error.
    let hostile_md = r#"---
kind: instance
id: hostile-probe
skill: dashboard
title: Hostile Probe
---

```{sql}
#| label: read-etc
SELECT 1::XAXIS, 2::BARCHART FROM read_csv('/etc/passwd');
```

```{sql}
#| label: read-pages
SELECT page_id::XAXIS, 1::BARCHART FROM pages;
```
"#;
    call_tool(
        &p,
        "update_page",
        json!({
            "page_id": "markdown/instances/dashboard/hostile-probe.md",
            "content": hostile_md,
            "base_sha256": ""
        }),
    )
    .await;
    let hostile = call_tool(
        &p,
        "expand",
        json!({
            "page_id": "markdown/instances/dashboard/hostile-probe.md",
            "render_viz": true
        }),
    )
    .await;
    for b in hostile["rendered_viz"].as_array().unwrap() {
        assert!(b.get("src").is_none(), "{} must not render", b["label"]);
        assert!(b.get("error").is_some(), "{} must report error", b["label"]);
    }

    // 6. German Windows-1252 inspection report preserves umlauts & is searchable.
    let doc_utf8 = std::fs::read_to_string(
        example_dir().join("seed_docs/castings-ofen-neuzustellung-pruefbericht.txt"),
    )
    .unwrap();
    // Encode the German characters used in the fixture into Windows-1252 bytes.
    let cp1252_bytes: Vec<u8> = doc_utf8
        .chars()
        .map(|ch| match ch {
            'ü' => 0xFC,
            'Ü' => 0xDC,
            'ä' => 0xE4,
            'Ä' => 0xC4,
            'ö' => 0xF6,
            'Ö' => 0xD6,
            'ß' => 0xDF,
            '€' => 0x80,
            '—' => 0x97,
            '&' => b'&',
            c if c.is_ascii() => c as u8,
            _ => b'?',
        })
        .collect();
    let uploaded = call_tool(
        &p,
        "ingest_upload",
        json!({
            "content_type": "text/plain",
            "bytes_b64": BASE64.encode(&cp1252_bytes),
            "title": "Prüfbericht Ofen-Neuzustellung & Übermaß",
            "skill": "document",
            "event_id": "slt-german-doc-1"
        }),
    )
    .await;
    let doc_page_id = uploaded["page_id"].as_str().expect("doc page_id");
    let doc_exp = call_tool(
        &p,
        "expand",
        json!({ "page_id": doc_page_id, "full": true }),
    )
    .await;
    let doc_body = doc_exp["body"].as_str().unwrap();
    assert!(
        doc_body.contains("Prüfbericht"),
        "missing Prüfbericht: {doc_body}"
    );
    assert!(doc_body.contains("Übermaß"), "missing Übermaß: {doc_body}");
    assert!(doc_body.contains("€"), "missing €: {doc_body}");

    // Production refreshes FTS on ESCUREL_FTS_REFRESH_SECS (30s); flush immediately for the test.
    indexer.refresh_fts().await.expect("refresh_fts");

    let search = call_tool(&p, "search", json!({ "q": "Übermaß Prüfbericht Ofen" })).await;
    let hits = search["hits"].as_array().expect("hits");
    assert!(
        hits.iter()
            .any(|h| h["page_id"].as_str() == Some(doc_page_id)),
        "expected German doc in search hits: {hits:?}"
    );

    // 7. ADR-0010 expectation drift report flags castings-q1-reorder-policy.
    let drift = call_tool(&p, "provenance_report", json!({ "kind": "drift" })).await;
    let rows = drift["rows"].as_array().expect("drift rows");
    assert!(
        rows.iter().any(|r| {
            r["decision_page_id"].as_str()
                == Some("markdown/instances/decision/castings-q1-reorder-policy.md")
        }),
        "expected castings-q1-reorder-policy in drift rows: {rows:?}"
    );

    // 8. Inbox event capture & listing (CUSUM drift alarm triggers the agent run).
    let ev = call_tool(
        &p,
        "capture_event",
        json!({
            "event_id": "evt-slt-1",
            "label_skill": "triage_drift_alarm",
            "instance_page_id": "markdown/instances/supplier/SUP-04.md",
            "source": "lead_time_monitor",
            "mime": "text/plain",
            "title": "CUSUM alarm: Castings (SUP-04) reached 5.8",
            "body": "PO-26412 took 21.4 days against 14.6 planned; escalate recalibration."
        }),
    )
    .await;
    let ev_id = ev["event_id"].as_str().expect("event_id");
    let inbox = call_tool(&p, "list_inbox", json!({})).await;
    assert!(
        inbox["events"]
            .as_array()
            .unwrap()
            .iter()
            .any(|e| e["event_id"].as_str() == Some(ev_id)),
        "captured CUSUM alarm must appear in inbox"
    );

    // 9. Human-review decision draft & diff_draft (agent-run token triggers `autonomy: review`).
    let proposed_decision = r#"---
kind: instance
id: castings-q3-recalibration
skill: decision
title: Approve Castings lead time 18.1 d (safety stock +€12.4k)
at: "2026-09-30"
status: proposed
supplier: "[[supplier::SUP-04]]"
motivated_by: "[[expectation::castings-lt-18d]]"
justified_by: "[[dashboard::castings-drift-investigation]]"
impact_eur: 12400
summary: Raise planned lead time from 14.6 d to 18.1 d following furnace relining CUSUM alarm.
---

## Proposal

Approve calibration proposal `SUP-04:2026-05-27:12` moving `supplier.lead_time_mean` from
**14.6 days** to **18.1 days** for `SUP-04` (Castings).
"#;
    let run_token = p.mint_token_for_run(TENANT, Role::Agent, "agent:decision", "run-slt-1", ev_id);
    let upd = call_tool_with_token(
        &p,
        &run_token,
        "update_page",
        json!({
            "page_id": "markdown/instances/decision/castings-q3-recalibration.md",
            "content": proposed_decision,
            "base_sha256": ""
        }),
    )
    .await;
    assert_eq!(upd["held_for_review"].as_bool(), Some(true));
    let draft_id = upd["draft"]["draft_id"].as_str().expect("draft.draft_id");
    let diff = call_tool(&p, "diff_draft", json!({ "draft_id": draft_id })).await;
    assert_eq!(diff["draft_id"].as_str(), Some(draft_id));
}

#[tokio::test]
async fn expand_default_stays_compact_and_notes_visualizations() {
    let (p, _indexer, _dirs) = spawn_supplier_gateway().await;

    let rel_plain = call_tool(
        &p,
        "expand",
        json!({ "page_id": "markdown/instances/dashboard/q3-2026-supplier-reliability.md" }),
    )
    .await;
    assert!(
        rel_plain.get("rendered_viz").is_none(),
        "default expand must omit rendered_viz"
    );
    let viz_meta = rel_plain["visualizations"]
        .as_array()
        .expect("default expand on viz page must emit compact visualizations array");
    assert_eq!(viz_meta.len(), 5, "expected 5 visualization entries");
    let serialized = serde_json::to_string(viz_meta).expect("serialize visualizations");
    assert!(
        serialized.len() < 2048,
        "visualizations metadata must stay compact (< 2 KiB), got {} bytes: {serialized}",
        serialized.len()
    );
    assert!(
        !serialized.contains("data:image/svg+xml"),
        "default expand must never contain base64 SVG"
    );
    for (idx, item) in viz_meta.iter().enumerate() {
        assert_eq!(item["index"].as_u64(), Some(idx as u64));
        assert!(item["label"].as_str().is_some_and(|s| !s.is_empty()));
        assert!(item["kind"].as_str().is_some_and(|s| !s.is_empty()));
        assert!(item["hint"].as_str().is_some_and(|s| !s.is_empty()));
        assert!(item.get("src").is_none());
        assert!(item.get("text_summary").is_none());
        assert!(item.get("data_preview").is_none());
    }
}

#[tokio::test]
async fn expand_viz_summary_returns_evaluated_data_without_svg() {
    let (p, _indexer, _dirs) = spawn_supplier_gateway().await;

    let summary_resp = call_tool(
        &p,
        "expand",
        json!({
            "page_id": "markdown/instances/dashboard/q3-2026-supplier-reliability.md",
            "render_viz": false,
            "viz_summary": true,
            "viz_width": 920
        }),
    )
    .await;
    assert!(
        summary_resp.get("rendered_viz").is_none(),
        "viz_summary must omit rendered_viz"
    );
    let viz = summary_resp["visualizations"]
        .as_array()
        .expect("viz_summary must return visualizations array");
    assert_eq!(viz.len(), 5, "expected 5 visualization summaries");
    let serialized = serde_json::to_string(viz).expect("serialize viz summaries");
    assert!(
        !serialized.contains("data:image/svg+xml"),
        "viz_summary must contain zero SVG bytes"
    );
    let mut saw_text_summary = false;
    let mut saw_data_preview = false;
    for item in viz {
        assert!(item.get("src").is_none(), "viz_summary must omit src");
        assert!(
            item.get("error").is_none(),
            "unexpected error on {}: {:?}",
            item["label"],
            item.get("error")
        );
        if item["text_summary"].as_str().is_some_and(|s| !s.is_empty()) {
            saw_text_summary = true;
        }
        if let Some(preview) = item.get("data_preview") {
            saw_data_preview = true;
            let cols = preview["columns"].as_array().expect("preview columns");
            let rows = preview["rows"].as_array().expect("preview rows");
            assert!(cols.len() <= 8, "data_preview columns exceed cap of 8");
            assert!(rows.len() <= 10, "data_preview rows exceed cap of 10");
            assert!(preview["shown_rows"].as_u64().unwrap() <= 10);
            assert!(preview["truncated"].is_boolean());
        }
    }
    assert!(saw_text_summary, "expected at least one text_summary");
    assert!(saw_data_preview, "expected at least one data_preview");

    // Precedence: render_viz: true + viz_summary: true => render_viz wins!
    let both = call_tool(
        &p,
        "expand",
        json!({
            "page_id": "markdown/instances/dashboard/q3-2026-supplier-reliability.md",
            "render_viz": true,
            "viz_summary": true,
            "viz_width": 920
        }),
    )
    .await;
    let rendered = both["rendered_viz"]
        .as_array()
        .expect("render_viz: true must win over viz_summary: true");
    assert_eq!(rendered.len(), 5);
    assert!(
        both.get("visualizations").is_none(),
        "when render_viz: true wins, visualizations must be omitted"
    );
    for b in rendered {
        assert!(
            b["src"]
                .as_str()
                .is_some_and(|s| s.starts_with("data:image/svg+xml;base64,"))
        );
    }
}
