//! Original files through the real gateway: an upload of a document of a
//! kind listed for originals writes the original to the remote store's
//! `originals/` folder before the gateway keeps it; the same bytes again
//! write nothing; an upload the store cannot take is refused before anything
//! is kept (`store_unavailable`, `store_file_too_large`); a change in the
//! store is a notice in `store_status`, acknowledged with
//! `store_original_ack`; originals kept before the switch stay local; and
//! without listed kinds nothing changes. Real gateway, real DuckDB, real
//! `FsStore` working copy behind the sequencing guard; the remote store is
//! the in-process fake, its folder claimed before the gateway serves.

use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use bytes::Bytes;
use duckdb::Connection;
use escurel_embed::{Embedder, ZeroEmbedder};
use escurel_index::{Indexer, Migrator};
use escurel_mirror::{Access, Mirror, MirrorOptions, MirrorScope};
use escurel_server::WriteAclMode;
use escurel_storage::remote::fake::FakeRemoteStore;
use escurel_storage::{BlobId, FsStore, Key, LaneStore, SequencedLaneStore};
use escurel_test_support::{AuthMode, ConfigOverrides, EscurelProcess, Opts, Role};
use reqwest::StatusCode;
use serde_json::{Value, json};
use tempfile::TempDir;

const TENANT: &str = "acme";
const CONTRACT_SKILL: &str = "\
---
kind: skill
id: contract
description: Signed contracts, kept as uploaded.
backend:
  kind: document
  accepts: [application/pdf, text/plain, application/json]
  retain: [application/pdf]
---
# contract
";
const PDF: &str = "application/pdf";
const JSON: &str = "application/json";
/// Bytes a JSON extraction fails on: the document keeps its original and
/// reports `extraction_failed`.
const BAD_JSON: &[u8] = b"{ not json";
const BODY: &[u8] = b"%PDF-1.7 a signed contract \x00\x01\xff";

struct Harness {
    process: EscurelProcess,
    store: Arc<dyn LaneStore>,
    remote: Arc<FakeRemoteStore>,
    mirror: Arc<Mirror>,
    _dirs: (TempDir, TempDir),
}

/// A gateway whose mirror writes the originals of `original_kinds`; a store
/// that takes files up to `max_bytes`. `before`: uploads made through a
/// gateway without a mirror first (originals kept before the switch).
async fn start(original_kinds: &[&str], max_bytes: u64, before: &[&[u8]]) -> Harness {
    let store_dir = TempDir::new().unwrap();
    let db_dir = TempDir::new().unwrap();
    let scope = MirrorScope::new(["customer"]).with_original_kinds(original_kinds.iter().copied());
    let store: Arc<dyn LaneStore> = Arc::new(SequencedLaneStore::new(
        Arc::new(FsStore::new(store_dir.path().to_path_buf())),
        scope.lane_guard(),
    ));
    let conn = Connection::open(db_dir.path().join("escurel.duckdb")).unwrap();
    Migrator::up(&conn).unwrap();
    let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
    let indexer = Arc::new(Indexer::new(Arc::clone(&store), embedder, conn, TENANT).unwrap());
    indexer
        .update_page("markdown/skills/contract.md", CONTRACT_SKILL)
        .await
        .unwrap();
    if !before.is_empty() {
        let plain = EscurelProcess::spawn(Opts {
            auth: AuthMode::TestIssuer,
            fixtures: None,
            config_overrides: ConfigOverrides {
                indexer: Some(Arc::clone(&indexer)),
                ..Default::default()
            },
        })
        .await;
        let token = plain.mint_token(TENANT, Role::Admin);
        for body in before {
            let ct = if body.starts_with(b"{") { JSON } else { PDF };
            let (status, out) =
                post_upload_as(&plain, &token, body, Some("Before"), ct, None).await;
            assert!(status.is_success(), "{status} {out}");
        }
        drop(plain);
    }
    let remote = Arc::new(FakeRemoteStore::new());
    let mirror = Arc::new(
        Mirror::open(
            &db_dir.path().join("tenant"),
            TENANT,
            scope,
            Arc::clone(&remote) as _,
            MirrorOptions {
                service_editor: Some(FakeRemoteStore::SERVICE_EDITOR.to_owned()),
                identity_namespace: Some("store".to_owned()),
                instance_id: Some("instance-test".to_owned()),
                settle: Duration::ZERO,
                max_remote_bytes: max_bytes,
                ..MirrorOptions::default()
            },
        )
        .unwrap(),
    );
    assert_eq!(mirror.start().await.unwrap().access, Access::Writable);
    let process = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        fixtures: None,
        config_overrides: ConfigOverrides {
            indexer: Some(indexer),
            mirror: Some(Arc::clone(&mirror)),
            write_acl: Some(WriteAclMode::Enforce),
            ..Default::default()
        },
    })
    .await;
    Harness {
        process,
        store,
        remote,
        mirror,
        _dirs: (store_dir, db_dir),
    }
}

async fn post_upload(
    p: &EscurelProcess,
    token: &str,
    body: &[u8],
    title: Option<&str>,
) -> (StatusCode, Value) {
    post_upload_as(p, token, body, title, PDF, None).await
}

async fn post_upload_as(
    p: &EscurelProcess,
    token: &str,
    body: &[u8],
    title: Option<&str>,
    content_type: &str,
    event_id: Option<&str>,
) -> (StatusCode, Value) {
    let resp = reqwest::Client::new()
        .post(format!("{}/ingest/upload", p.base_url()))
        .header("authorization", format!("Bearer {token}"))
        .json(&json!({
            "content_type": content_type,
            "bytes_b64": B64.encode(body),
            "skill": "contract",
            "title": title,
            "event_id": event_id,
        }))
        .send()
        .await
        .expect("post");
    let status = resp.status();
    (status, resp.json().await.unwrap_or(Value::Null))
}

impl Harness {
    fn admin(&self) -> String {
        self.process.mint_token(TENANT, Role::Admin)
    }

    async fn upload(&self, body: &[u8], title: &str) -> (StatusCode, Value) {
        post_upload(&self.process, &self.admin(), body, Some(title)).await
    }

    async fn rpc(&self, token: &str, tool: &str, args: Value) -> Value {
        reqwest::Client::new()
            .post(self.process.mcp_url())
            .header("authorization", format!("Bearer {token}"))
            .json(&json!({
                "jsonrpc": "2.0", "id": 1, "method": "tools/call",
                "params": { "name": tool, "arguments": args },
            }))
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap()
    }

    /// How many events the tenant holds.
    async fn events(&self) -> usize {
        let out = self
            .rpc(
                &self.admin(),
                "list_events",
                json!({"label_skill": "contract", "include_system": true, "limit": 500}),
            )
            .await;
        out["result"]["structuredContent"]["events"]
            .as_array()
            .unwrap_or_else(|| panic!("list_events: {out}"))
            .len()
    }

    async fn page_exists(&self, body: &[u8]) -> bool {
        let page = self
            .rpc(&self.admin(), "expand", json!({"page_id": page_of(body)}))
            .await;
        !page["result"]["structuredContent"]["content_sha256"].is_null()
    }

    async fn status(&self) -> Value {
        let out = self.rpc(&self.admin(), "store_status", json!({})).await;
        out["result"]["structuredContent"].clone()
    }

    fn originals(&self) -> Vec<String> {
        let mut paths: Vec<String> = self
            .remote
            .paths()
            .into_iter()
            .filter(|p| p.starts_with("originals/"))
            .collect();
        paths.sort();
        paths
    }

    async fn kept_locally(&self, body: &[u8]) -> bool {
        self.store.get_blob(TENANT, &BlobId::of(body)).await.is_ok()
    }

    async fn deposited(&self, body: &[u8]) -> bool {
        self.store
            .get_inbox_blob(TENANT, &BlobId::of(body))
            .await
            .is_ok()
    }
}

fn page_of(body: &[u8]) -> String {
    let hex = BlobId::of(body).hex().to_owned();
    format!("markdown/instances/contract/doc-{}.md", &hex[..12])
}

#[tokio::test]
async fn an_upload_writes_its_original_first_and_the_same_bytes_again_write_nothing() {
    let h = start(&["contract"], escurel_mirror::DEFAULT_MAX_REMOTE_BYTES, &[]).await;
    let (status, out) = h.upload(BODY, "Signed").await;
    assert_eq!(status, StatusCode::ACCEPTED, "{out}");
    assert_eq!(out["status"], "materialised", "{out}");
    assert_eq!(out["page_id"], page_of(BODY));
    assert_eq!(h.originals(), ["originals/Signed.pdf"]);
    let key = Key::new(TENANT, "originals/Signed.pdf").unwrap();
    assert_eq!(h.remote.head_body(&key).unwrap(), Bytes::from_static(BODY));
    assert_eq!(h.remote.content_type(&key).as_deref(), Some(PDF));
    assert!(h.kept_locally(BODY).await, "the working copy keeps it too");
    let row = h.mirror.original(&page_of(BODY)).unwrap().unwrap();
    assert_eq!(row.blob_id, BlobId::of(BODY).as_str());
    assert_eq!(row.content_type, PDF);
    // The same bytes again: no second file, no write.
    let writes = h.remote.write_calls();
    let (status, out) = h.upload(BODY, "Signed again").await;
    assert!(status.is_success(), "{status} {out}");
    assert_eq!(h.remote.write_calls(), writes);
    assert_eq!(h.originals(), ["originals/Signed.pdf"]);
    // Another file under the same name: the second name, by its hash.
    let other = b"%PDF-1.7 another contract";
    let (status, out) = h.upload(other, "Signed").await;
    assert_eq!(status, StatusCode::ACCEPTED, "{out}");
    let other_id = BlobId::of(other);
    let short = &other_id.hex()[..8];
    assert_eq!(
        h.originals(),
        [
            format!("originals/Signed ({short}).pdf"),
            "originals/Signed.pdf".to_owned()
        ]
    );
    let status = h.status().await;
    assert_eq!(status["originals"]["files"], 2, "{status}");
    assert_eq!(status["pending_writes"], 0, "{status}");
}

#[tokio::test]
async fn an_upload_the_store_cannot_take_is_refused_before_anything_is_kept() {
    let h = start(&["contract"], 64, &[]).await;
    // Above the store's limit: 413 `store_file_too_large`, nothing deposited.
    let big = [b'x'; 200];
    let (status, out) = h.upload(&big, "Big").await;
    assert_eq!(status, StatusCode::PAYLOAD_TOO_LARGE, "{out}");
    assert_eq!(out["error"], "store_file_too_large", "{out}");
    assert_eq!(out["max_bytes"], 64, "{out}");
    assert!(!h.deposited(&big).await, "refused before the deposit");
    assert!(h.originals().is_empty());
    // The MCP tool answers the same code.
    let tool = h
        .rpc(
            &h.admin(),
            "ingest_upload",
            json!({"content_type": PDF, "bytes_b64": B64.encode(big), "skill": "contract"}),
        )
        .await;
    let issue = &tool["result"]["structuredContent"]["issues"][0];
    assert_eq!(issue["code"], "store_file_too_large", "{tool}");
    // The store unreachable: 503 `store_unavailable`, nothing kept.
    h.remote.set_reachable(false);
    let small = b"%PDF small";
    let (status, out) = h.upload(small, "Small").await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{out}");
    assert_eq!(out["error"], "store_unavailable", "{out}");
    assert_eq!(out["retryable"], true, "{out}");
    assert!(!h.kept_locally(small).await);
    let page = h
        .rpc(&h.admin(), "expand", json!({"page_id": page_of(small)}))
        .await;
    assert!(
        page["result"]["structuredContent"]["content_sha256"].is_null(),
        "no document page: {page}"
    );
    // Reachable again: the repeat lands.
    h.remote.set_reachable(true);
    let (status, out) = h.upload(small, "Small").await;
    assert_eq!(status, StatusCode::ACCEPTED, "{out}");
    assert_eq!(h.originals(), ["originals/Small.pdf"]);
}

#[tokio::test]
async fn a_change_in_the_store_is_a_notice_until_an_admin_acknowledges_it() {
    let h = start(&["contract"], escurel_mirror::DEFAULT_MAX_REMOTE_BYTES, &[]).await;
    let (status, out) = h.upload(BODY, "Signed").await;
    assert_eq!(status, StatusCode::ACCEPTED, "{out}");
    let admin = h.admin();
    h.rpc(&admin, "store_sync", json!({})).await;
    h.remote.edit(
        &Key::new(TENANT, "originals/Signed.pdf").unwrap(),
        Bytes::from_static(b"%PDF someone's version"),
        Some("store:alice"),
    );
    let run = h.rpc(&admin, "store_sync", json!({})).await;
    let run = &run["result"]["structuredContent"];
    assert_eq!(run["originals"], json!([page_of(BODY)]), "{run}");
    assert_eq!(run["filed"], json!([]), "no proposal: {run}");
    let status = h.status().await;
    let originals = &status["originals"];
    assert_eq!(originals["changed"], 1, "{status}");
    assert_eq!(originals["notices"][0]["page_id"], page_of(BODY));
    assert_eq!(originals["notices"][0]["notice"], "changed");
    assert_eq!(
        originals["notices"][0]["remote_path"],
        "originals/Signed.pdf"
    );
    assert!(originals["notices"][0]["since_ms"].as_i64().unwrap() > 0);
    // The original here is still the one served.
    assert!(h.kept_locally(BODY).await);
    // Only an admin acknowledges.
    let member = h
        .process
        .mint_token_with_groups(TENANT, "bob", &["editors"], false);
    let refused = h
        .rpc(
            &member,
            "store_original_ack",
            json!({"page_id": page_of(BODY)}),
        )
        .await;
    assert!(refused.get("error").is_some(), "{refused}");
    let acked = h
        .rpc(
            &admin,
            "store_original_ack",
            json!({"page_id": page_of(BODY)}),
        )
        .await;
    let acked = &acked["result"]["structuredContent"];
    assert_eq!(acked["acknowledged"], true, "{acked}");
    assert_eq!(acked["notice"], "changed", "{acked}");
    let status = h.status().await;
    assert_eq!(status["originals"]["changed"], 0, "{status}");
    assert_eq!(status["originals"]["files"], 1, "{status}");
    let again = h
        .rpc(
            &admin,
            "store_original_ack",
            json!({"page_id": page_of(BODY)}),
        )
        .await;
    assert_eq!(
        again["result"]["structuredContent"]["acknowledged"], false,
        "{again}"
    );
}

#[tokio::test]
async fn originals_kept_before_the_switch_stay_local() {
    let h = start(
        &["contract"],
        escurel_mirror::DEFAULT_MAX_REMOTE_BYTES,
        &[BODY],
    )
    .await;
    assert!(h.kept_locally(BODY).await);
    // The first copy wrote pages only, and the upload again writes nothing.
    assert!(h.originals().is_empty(), "{:?}", h.remote.paths());
    let (status, out) = h.upload(BODY, "Before").await;
    assert!(status.is_success(), "{status} {out}");
    assert_eq!(out["status"], "existing_document", "{out}");
    assert!(h.originals().is_empty());
    assert_eq!(h.status().await["originals"]["files"], 0);
}

#[tokio::test]
async fn without_listed_kinds_no_original_leaves_the_gateway() {
    let h = start(&[], escurel_mirror::DEFAULT_MAX_REMOTE_BYTES, &[]).await;
    let (status, out) = h.upload(BODY, "Signed").await;
    assert_eq!(status, StatusCode::ACCEPTED, "{out}");
    assert!(h.originals().is_empty());
    assert!(h.kept_locally(BODY).await);
    // A store that is down does not matter to an upload then.
    h.remote.set_reachable(false);
    let (status, out) = h.upload(b"%PDF another", "Other").await;
    assert_eq!(status, StatusCode::ACCEPTED, "{out}");
    let status = h.status().await;
    assert_eq!(status["originals"]["files"], 0, "{status}");
}

#[tokio::test]
async fn a_refusal_found_while_writing_records_no_event_and_keeps_no_document() {
    let h = start(&["contract"], escurel_mirror::DEFAULT_MAX_REMOTE_BYTES, &[]).await;
    let before = h.events().await;
    // Both names taken by other files: 409 `store_changed`.
    let body = b"%PDF-1.7 names taken";
    let short = &BlobId::of(body).hex()[..8].to_owned();
    for path in [
        "originals/Taken.pdf".to_owned(),
        format!("originals/Taken ({short}).pdf"),
    ] {
        h.remote.edit(
            &Key::new(TENANT, &path).unwrap(),
            Bytes::from_static(b"someone else's"),
            Some("store:alice"),
        );
    }
    let (status, out) = h.upload(body, "Taken").await;
    assert_eq!(status, StatusCode::CONFLICT, "{out}");
    assert_eq!(out["error"], "store_changed", "{out}");
    assert_eq!(h.events().await, before, "no ingest event");
    assert!(!h.page_exists(body).await, "no document page");
    assert!(!h.kept_locally(body).await);
    // The store stops answering after the check passed: 503, nothing kept.
    let other = b"%PDF-1.7 store gone while writing";
    h.remote.set_reachable(false);
    let (status, out) = h.upload(other, "Gone").await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{out}");
    assert_eq!(out["error"], "store_unavailable", "{out}");
    assert_eq!(h.events().await, before, "no ingest event");
    assert!(!h.page_exists(other).await, "no document page");
    // Back: the repeat lands once.
    h.remote.set_reachable(true);
    let (status, out) = h.upload(other, "Gone").await;
    assert_eq!(status, StatusCode::ACCEPTED, "{out}");
    assert!(h.page_exists(other).await);
    assert_eq!(h.events().await, before + 1, "the landed upload's event");
    assert_eq!(
        h.originals(),
        [
            format!("originals/Taken ({short}).pdf"),
            "originals/Gone.pdf".to_owned(),
            "originals/Taken.pdf".to_owned(),
        ]
        .into_iter()
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>()
    );
}

#[tokio::test]
async fn a_reused_event_id_with_other_bytes_writes_no_original() {
    let h = start(&["contract"], escurel_mirror::DEFAULT_MAX_REMOTE_BYTES, &[]).await;
    let token = h.admin();
    let (status, out) =
        post_upload_as(&h.process, &token, BODY, Some("First"), PDF, Some("evt-1")).await;
    assert_eq!(status, StatusCode::ACCEPTED, "{out}");
    let other = b"%PDF-1.7 other bytes under the same key";
    let (status, out) =
        post_upload_as(&h.process, &token, other, Some("Other"), PDF, Some("evt-1")).await;
    assert!(!status.is_success(), "{status} {out}");
    assert_eq!(h.originals(), ["originals/First.pdf"], "nothing written");
    assert!(h.mirror.original(&page_of(other)).unwrap().is_none());
}

#[tokio::test]
async fn a_retried_failed_extraction_of_a_document_kept_before_stays_local() {
    let h = start(
        &["contract"],
        escurel_mirror::DEFAULT_MAX_REMOTE_BYTES,
        &[BAD_JSON],
    )
    .await;
    assert!(h.page_exists(BAD_JSON).await, "kept before the switch");
    let token = h.admin();
    // Store up: the retry writes no original.
    let (status, out) =
        post_upload_as(&h.process, &token, BAD_JSON, Some("Before"), JSON, None).await;
    assert!(status.is_success(), "{status} {out}");
    assert!(h.originals().is_empty(), "{:?}", h.remote.paths());
    // Store down: the retry does not depend on it.
    h.remote.set_reachable(false);
    let (status, out) =
        post_upload_as(&h.process, &token, BAD_JSON, Some("Before"), JSON, None).await;
    assert!(status.is_success(), "{status} {out}");
    assert!(h.originals().is_empty());
    assert_eq!(h.status().await["originals"]["files"], 0);
}
