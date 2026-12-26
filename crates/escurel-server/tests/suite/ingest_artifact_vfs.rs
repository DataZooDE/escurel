//! Integration tests for upgraded `ingest_upload` artifact forwarding,
//! `park_in_inbox` + SSE resource notifications, DuckDB VFS `file://` and
//! `http://` `source_uri` fetching, MIME/title inference, source exclusivity,
//! and legacy `bytes_b64` compatibility.

use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use duckdb::Connection;
use escurel_embed::{Embedder, ZeroEmbedder};
use escurel_index::{Indexer, Migrator};
use escurel_server::egress::EgressPolicy;
use escurel_server::vfs_ingest::VfsIngestConfig;
use escurel_storage::{FsStore, LaneStore};
use escurel_test_support::{ConfigOverrides, EscurelProcess, Opts};
use reqwest::StatusCode;
use serde_json::{Value, json};
use tempfile::TempDir;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const TENANT: &str = "artifact-vfs";
const DOC_SKILL: &str = "\
---
kind: skill
id: document
description: Uploaded artifacts and documents.
backend:
  kind: document
  accepts:
    - text/plain
    - text/markdown
    - text/html
    - text/csv
    - application/json
    - image/svg+xml
    - application/octet-stream
---
# document
";

struct Setup {
    process: EscurelProcess,
    _dirs: Vec<TempDir>,
}

async fn setup(vfs_ingest: VfsIngestConfig, egress: EgressPolicy) -> Setup {
    let store_dir = TempDir::new().unwrap();
    let db_dir = TempDir::new().unwrap();
    let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
    let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
    let conn = Connection::open(db_dir.path().join("escurel.duckdb")).unwrap();
    Migrator::up(&conn).unwrap();
    let indexer = Arc::new(Indexer::new(Arc::clone(&store), embedder, conn, TENANT).unwrap());
    indexer
        .update_page("markdown/skills/document.md", DOC_SKILL)
        .await
        .unwrap();

    let process = EscurelProcess::spawn(Opts {
        config_overrides: ConfigOverrides {
            indexer: Some(indexer),
            vfs_ingest: Some(vfs_ingest),
            egress: Some(egress),
            ..Default::default()
        },
        ..Default::default()
    })
    .await;

    Setup {
        process,
        _dirs: vec![store_dir, db_dir],
    }
}

async fn post_upload_rest(p: &EscurelProcess, body: Value) -> (StatusCode, Value) {
    let resp = reqwest::Client::new()
        .post(format!("{}/ingest/upload", p.base_url()))
        .json(&body)
        .send()
        .await
        .expect("POST /ingest/upload");
    let status = resp.status();
    let payload: Value = resp.json().await.unwrap_or(Value::Null);
    (status, payload)
}

async fn call_tool(p: &EscurelProcess, name: &str, args: Value) -> Value {
    let resp = reqwest::Client::new()
        .post(p.mcp_url())
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": { "name": name, "arguments": args }
        }))
        .send()
        .await
        .expect("POST /mcp");
    let payload: Value = resp.json().await.expect("decode JSON-RPC");
    payload["result"]["structuredContent"].clone()
}

async fn init_and_subscribe(p: &EscurelProcess, uri: &str) -> String {
    let client = reqwest::Client::new();
    let init = client
        .post(p.mcp_url())
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "initialize",
            "params": {
                "protocolVersion": "2025-06-18",
                "capabilities": {},
                "clientInfo": { "name": "artifact-vfs-test", "version": "1.0" }
            }
        }))
        .send()
        .await
        .expect("initialize");
    let sid = init
        .headers()
        .get("mcp-session-id")
        .and_then(|v| v.to_str().ok())
        .expect("Mcp-Session-Id header")
        .to_owned();
    let _ = init.json::<Value>().await.unwrap();

    let sub = client
        .post(p.mcp_url())
        .header("mcp-session-id", &sid)
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 2,
            "method": "resources/subscribe",
            "params": { "uri": uri }
        }))
        .send()
        .await
        .expect("resources/subscribe");
    assert_eq!(sub.status(), StatusCode::OK);
    let _ = sub.json::<Value>().await.unwrap();
    sid
}

async fn read_next_sse_json(resp: &mut reqwest::Response) -> Value {
    let mut buf = String::new();
    loop {
        let chunk = tokio::time::timeout(Duration::from_secs(3), resp.chunk())
            .await
            .expect("timed out waiting for SSE notification")
            .expect("SSE stream error")
            .expect("SSE stream closed early");
        buf.push_str(&String::from_utf8_lossy(&chunk));
        while let Some(pos) = buf.find("\n\n") {
            let block = buf[..pos].to_owned();
            buf = buf[pos + 2..].to_owned();
            let data: Vec<&str> = block
                .lines()
                .filter_map(|l| l.strip_prefix("data:"))
                .map(|s| s.strip_prefix(' ').unwrap_or(s))
                .collect();
            if !data.is_empty() {
                let joined = data.join("\n");
                return serde_json::from_str(&joined)
                    .unwrap_or_else(|e| panic!("invalid SSE JSON `{joined}`: {e}"));
            }
        }
    }
}

#[tokio::test]
async fn content_utf8_artifacts_infer_mime_and_roundtrip_via_fetch_blob() {
    let s = setup(VfsIngestConfig::default(), EgressPolicy::default()).await;

    let cases = [
        (
            "notes.md",
            "# Artifact Note\n\nPlain UTF-8 markdown.",
            "text/markdown",
        ),
        (
            "report.html",
            "<!doctype html><html><body><h1>Hello</h1></body></html>",
            "text/html",
        ),
        ("metrics.csv", "name,value\nalpha,42\n", "text/csv"),
        ("payload.json", "{\"hello\":\"world\"}", "application/json"),
        (
            "diagram.svg",
            "<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"10\" height=\"10\"></svg>",
            "image/svg+xml",
        ),
    ];

    for (filename, content, expected_mime) in cases {
        let (status, uploaded) = post_upload_rest(
            &s.process,
            json!({
                "content": content,
                "filename": filename,
            }),
        )
        .await;
        assert_eq!(
            status,
            StatusCode::ACCEPTED,
            "upload `{filename}` failed: {uploaded}"
        );
        assert_eq!(uploaded["status"], "materialised", "{filename}: {uploaded}");
        let page_id = uploaded["page_id"].as_str().expect("page_id");

        let blob = call_tool(&s.process, "fetch_blob", json!({ "page_id": page_id })).await;
        assert_eq!(
            blob["blob"]["content_type"], expected_mime,
            "MIME mismatch for `{filename}`: {blob}"
        );
        let decoded = B64
            .decode(blob["blob"]["bytes_base64"].as_str().expect("bytes_base64"))
            .expect("decode base64");
        assert_eq!(
            String::from_utf8(decoded).unwrap(),
            content,
            "roundtrip content mismatch for `{filename}`"
        );
    }

    s.process.shutdown().await;
}

#[tokio::test]
async fn park_in_inbox_stores_event_and_notifies_sse_subscriber() {
    let s = setup(VfsIngestConfig::default(), EgressPolicy::default()).await;
    let sid = init_and_subscribe(&s.process, "escurel://inbox/pending").await;

    let mut sse = reqwest::Client::new()
        .get(s.process.mcp_url())
        .header("accept", "text/event-stream")
        .header("mcp-session-id", &sid)
        .send()
        .await
        .expect("GET /mcp SSE");
    assert_eq!(sse.status(), StatusCode::OK);

    let (status, uploaded) = post_upload_rest(
        &s.process,
        json!({
            "content": "Hold this artifact for triage.",
            "filename": "hold-me.md",
            "park_in_inbox": true,
        }),
    )
    .await;
    assert_eq!(status, StatusCode::ACCEPTED, "park failed: {uploaded}");
    assert_eq!(uploaded["ok"], true);
    assert_eq!(uploaded["status"], "inbox");
    assert_eq!(uploaded["content_type"], "text/markdown");
    assert_eq!(uploaded["title"], "hold-me");
    assert!(uploaded.get("page_id").is_none(), "{uploaded}");
    let event_id = uploaded["event_id"].as_str().expect("event_id");
    let blob_id = uploaded["blob_id"].as_str().expect("blob_id");

    // SSE notification fires immediately for escurel://inbox/pending.
    let notif = read_next_sse_json(&mut sse).await;
    assert_eq!(notif["method"], "notifications/resources/updated");
    assert_eq!(notif["params"]["uri"], "escurel://inbox/pending");

    // Visible in list_inbox with provenance carrying blob_id/content_type/filename.
    let inbox = call_tool(&s.process, "list_inbox", json!({})).await;
    let events = inbox["events"].as_array().expect("events array");
    let ev = events
        .iter()
        .find(|e| e["event_id"] == event_id)
        .unwrap_or_else(|| panic!("parked event `{event_id}` missing from inbox: {inbox}"));
    assert_eq!(ev["status"], "inbox");
    assert_eq!(ev["label_skill"], "document");
    assert_eq!(ev["provenance"]["blob_id"], blob_id);
    assert_eq!(ev["provenance"]["content_type"], "text/markdown");
    assert_eq!(ev["provenance"]["filename"], "hold-me.md");

    // Idempotent replay with same event_id does not fail or create duplicates.
    let (dup_status, dup) = post_upload_rest(
        &s.process,
        json!({
            "content": "Hold this artifact for triage.",
            "filename": "hold-me.md",
            "event_id": event_id,
            "park_in_inbox": true,
        }),
    )
    .await;
    assert_eq!(dup_status, StatusCode::OK, "idempotent replay: {dup}");
    assert_eq!(dup["event_id"], event_id);

    s.process.shutdown().await;
}

#[tokio::test]
async fn source_uri_file_enforces_allowed_file_dirs() {
    let allowed_dir = TempDir::new().unwrap();
    let outside_dir = TempDir::new().unwrap();
    let allowed_file = allowed_dir.path().join("inside.md");
    let outside_file = outside_dir.path().join("secret.md");
    std::fs::write(&allowed_file, "# Inside\n\nAllowed via DuckDB read_blob.").unwrap();
    std::fs::write(&outside_file, "# Outside\n\nShould be refused.").unwrap();

    let s = setup(
        VfsIngestConfig {
            allowed_file_dirs: vec![allowed_dir.path().to_path_buf()],
            ..VfsIngestConfig::default()
        },
        EgressPolicy::default(),
    )
    .await;

    let allowed_uri = format!("file://{}", allowed_file.display());
    let (ok_status, ok_body) =
        post_upload_rest(&s.process, json!({ "source_uri": allowed_uri })).await;
    assert_eq!(ok_status, StatusCode::ACCEPTED, "allowed file: {ok_body}");
    assert_eq!(ok_body["status"], "materialised");

    let page_id = ok_body["page_id"].as_str().expect("page_id");
    let blob = call_tool(&s.process, "fetch_blob", json!({ "page_id": page_id })).await;
    assert_eq!(blob["blob"]["content_type"], "text/markdown");

    let outside_uri = format!("file://{}", outside_file.display());
    let (bad_status, bad_body) =
        post_upload_rest(&s.process, json!({ "source_uri": outside_uri })).await;
    assert_eq!(
        bad_status,
        StatusCode::FORBIDDEN,
        "outside file must be refused: {bad_body}"
    );
    assert_eq!(bad_body["error"], "uri_not_allowed");

    s.process.shutdown().await;
}

#[tokio::test]
async fn source_uri_http_respects_allow_loopback_and_infers_mime() {
    let mock = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/artifact-no-ext"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            "<html><body>Remote Artifact</body></html>",
            "text/html; charset=utf-8",
        ))
        .mount(&mock)
        .await;
    let uri = format!("{}/artifact-no-ext", mock.uri());

    // 1. allow_loopback = true -> succeeds and infers MIME from Content-Type hint.
    let s_allow = setup(
        VfsIngestConfig {
            allow_http_in_local_mode: true,
            ..VfsIngestConfig::default()
        },
        EgressPolicy {
            allow_loopback: true,
            ..EgressPolicy::default()
        },
    )
    .await;
    let (status, body) = post_upload_rest(&s_allow.process, json!({ "source_uri": uri })).await;
    assert_eq!(status, StatusCode::ACCEPTED, "http allow: {body}");
    assert_eq!(body["status"], "materialised");
    let page_id = body["page_id"].as_str().expect("page_id");
    let blob = call_tool(
        &s_allow.process,
        "fetch_blob",
        json!({ "page_id": page_id }),
    )
    .await;
    assert_eq!(blob["blob"]["content_type"], "text/html");
    s_allow.process.shutdown().await;

    // 2. allow_loopback = false -> refused with 403.
    let s_deny = setup(
        VfsIngestConfig {
            allow_http_in_local_mode: true,
            ..VfsIngestConfig::default()
        },
        EgressPolicy {
            allow_loopback: false,
            ..EgressPolicy::default()
        },
    )
    .await;
    let (deny_status, deny_body) =
        post_upload_rest(&s_deny.process, json!({ "source_uri": uri })).await;
    assert_eq!(
        deny_status,
        StatusCode::FORBIDDEN,
        "http loopback deny: {deny_body}"
    );
    s_deny.process.shutdown().await;
}

#[tokio::test]
async fn source_exclusivity_missing_content_type_and_legacy_bytes_b64() {
    let s = setup(VfsIngestConfig::default(), EgressPolicy::default()).await;

    for bad_body in [
        json!({}),
        json!({ "bytes_b64": B64.encode(b"a"), "content": "b" }),
        json!({ "source_uri": "file:///tmp/a.md", "content": "b" }),
        json!({ "bytes_b64": B64.encode(b"a"), "source_uri": "file:///tmp/a.md" }),
        json!({ "bytes_b64": B64.encode(b"a"), "content": "b", "source_uri": "file:///tmp/a.md" }),
    ] {
        let (status, body) = post_upload_rest(&s.process, bad_body.clone()).await;
        assert_eq!(
            status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "expected 422 for {bad_body}: {body}"
        );
        assert_eq!(body["error"], "invalid_upload_source", "{body}");
    }

    // Raw uninferrable bytes_b64 without content_type/filename -> 422 missing_content_type.
    let (ct_status, ct_body) = post_upload_rest(
        &s.process,
        json!({ "bytes_b64": B64.encode([0x01u8, 0x02, 0x03, 0x04]) }),
    )
    .await;
    assert_eq!(ct_status, StatusCode::UNPROCESSABLE_ENTITY, "{ct_body}");
    assert_eq!(ct_body["error"], "missing_content_type", "{ct_body}");

    // Legacy bytes_b64 + content_type remains 100% compatible.
    let (leg_status, leg_body) = post_upload_rest(
        &s.process,
        json!({
            "content_type": "text/plain",
            "bytes_b64": B64.encode(b"legacy payload"),
            "title": "Legacy Upload",
        }),
    )
    .await;
    assert_eq!(leg_status, StatusCode::ACCEPTED, "{leg_body}");
    assert_eq!(leg_body["status"], "materialised");

    s.process.shutdown().await;
}
