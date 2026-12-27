//! Run transcripts (#822) at the gateway: `put_run_transcript` with a run's
//! own bearer, `fetch_blob{run_id}` through the run's `run-finished` event,
//! and the retention sweep (`ESCUREL_RUN_TRANSCRIPT_RETENTION_DAYS`) that
//! deletes them. The sweep runs on the minted-run tick; the test shortens
//! both the tick and the retention so a transcript expires in seconds.

use std::time::{Duration, Instant};

use escurel_test_support::{AuthMode, ConfigOverrides, EscurelProcess, FixtureBuilder, Opts, Role};
use serde_json::{Value, json};

const TENANT: &str = "carl";
const RUN: &str = "01HRUNTRANSCRIPT0000000000";
const KEPT: &str = "01HRUNTRANSCRIPTKEPT000000";
const ROOT: &str = "01HROOTTRANSCRIPT000000000";
const SKILL: &str = "---\nkind: skill\nid: note\ndescription: d.\n---\n# note\n";

async fn start(retention: Option<Duration>) -> EscurelProcess {
    EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            minted_run_sweep: Some(Duration::from_millis(200)),
            run_transcript_retention: retention,
            ..Default::default()
        },
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("note", SKILL)
                .done(),
        ),
    })
    .await
}

async fn rpc(p: &EscurelProcess, token: &str, name: &str, args: Value) -> Value {
    reqwest::Client::new()
        .post(p.mcp_url())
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

async fn call(p: &EscurelProcess, token: &str, name: &str, args: Value) -> Value {
    let body = rpc(p, token, name, args).await;
    assert!(body.get("error").is_none(), "{name}: {body}");
    body["result"]["structuredContent"].clone()
}

/// Store `records` as `run`'s transcript with its own bearer, then file the
/// `run-finished` that names it, as the runner does.
async fn finish_with_transcript(p: &EscurelProcess, run: &str, records: &str) -> Value {
    let own = p.mint_token_for_run(TENANT, Role::Agent, "agent:note", run, ROOT);
    let stored = call(
        p,
        &own,
        "put_run_transcript",
        json!({ "run_id": run, "records": records }),
    )
    .await;
    let admin = p.mint_token(TENANT, Role::Admin);
    call(
        p,
        &admin,
        "capture_event",
        json!({ "event_id": format!("run:{run}:finished"), "kind": "system",
                "source": "escurel-runner", "mime": "application/json",
                "label_skill": "escurel:run", "title": "run-finished",
                "body": json!({ "status": "processed", "transcript": stored }).to_string(),
                "provenance": { "runner": { "run_id": run, "root_event_id": ROOT } } }),
    )
    .await;
    stored
}

#[tokio::test]
async fn a_transcript_past_its_retention_is_swept_and_then_answers_expired() {
    let p = start(Some(Duration::from_secs(1))).await;
    let admin = p.mint_token(TENANT, Role::Admin);
    let stored =
        finish_with_transcript(&p, RUN, "{\"kind\":\"message\",\"summary\":\"hi\"}\n").await;
    assert_eq!(stored["records"], 1, "{stored}");

    let fetched = call(&p, &admin, "fetch_blob", json!({ "run_id": RUN })).await;
    assert_eq!(fetched["blob"]["size"], stored["bytes"], "{fetched}");

    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let r = rpc(&p, &admin, "fetch_blob", json!({ "run_id": RUN })).await;
        if r["error"]["data"]["code"] == "transcript_expired" {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the sweep never removed the transcript: {r}"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

#[tokio::test]
async fn transcripts_are_kept_forever_without_a_retention() {
    let p = start(None).await;
    let admin = p.mint_token(TENANT, Role::Admin);
    finish_with_transcript(&p, KEPT, "{\"kind\":\"message\"}\n").await;
    // Several sweep ticks.
    tokio::time::sleep(Duration::from_millis(1200)).await;
    let fetched = call(&p, &admin, "fetch_blob", json!({ "run_id": KEPT })).await;
    assert!(fetched["blob"]["bytes_base64"].is_string(), "{fetched}");
}

#[tokio::test]
async fn fetch_blob_names_one_target_and_says_why_a_run_has_no_transcript() {
    let p = start(None).await;
    let admin = p.mint_token(TENANT, Role::Admin);

    for args in [
        json!({}),
        json!({ "run_id": RUN, "page_id": "markdown/skills/note.md" }),
    ] {
        let r = rpc(&p, &admin, "fetch_blob", args.clone()).await;
        assert_eq!(r["error"]["code"], -32602, "{args}: {r}");
    }
    let unknown = rpc(&p, &admin, "fetch_blob", json!({ "run_id": "nope" })).await;
    assert_eq!(
        unknown["error"]["data"]["code"], "run_not_found",
        "{unknown}"
    );

    call(
        &p,
        &admin,
        "capture_event",
        json!({ "event_id": format!("run:{RUN}:finished"), "kind": "system",
                "source": "escurel-runner", "mime": "application/json",
                "label_skill": "escurel:run", "title": "run-finished",
                "body": json!({ "status": "processed", "transcript": null }).to_string() }),
    )
    .await;
    let absent = rpc(&p, &admin, "fetch_blob", json!({ "run_id": RUN })).await;
    assert_eq!(
        absent["error"]["data"]["code"], "transcript_absent",
        "{absent}"
    );

    // Not JSONL, or over the cap: refused before anything is stored.
    let own = p.mint_token_for_run(TENANT, Role::Agent, "agent:note", RUN, ROOT);
    let bad = rpc(
        &p,
        &own,
        "put_run_transcript",
        json!({ "run_id": RUN, "records": "not json\n" }),
    )
    .await;
    assert_eq!(
        bad["error"]["data"]["code"], "transcript_malformed",
        "{bad}"
    );
    let big = "x".repeat(2 * 1024 * 1024 + 1);
    let over = rpc(
        &p,
        &own,
        "put_run_transcript",
        json!({ "run_id": RUN, "records": big }),
    )
    .await;
    assert_eq!(
        over["error"]["data"]["code"], "transcript_too_large",
        "{over}"
    );
    // A runner on a static admin bearer (no run claim) may store any run's.
    let stored = call(
        &p,
        &admin,
        "put_run_transcript",
        json!({ "run_id": RUN, "records": "{\"kind\":\"message\"}\n" }),
    )
    .await;
    assert_eq!(stored["records"], 1, "{stored}");
}

/// `fetch_blob{run_id}` reads the run's OWN transcript key, never a blob id the `run-finished` body
/// names (crew review PR-1, F6/F3): a body pointing at a document's blob serves nothing of it. And a
/// transcript is written once: a second, different upload for the run is `transcript_exists`.
#[tokio::test]
async fn a_run_finished_body_cannot_point_fetch_blob_at_a_document_and_a_transcript_is_written_once()
 {
    let p = start(None).await;
    let admin = p.mint_token(TENANT, Role::Admin);
    // Any blob id at all: the body is informational, so it never reaches the store.
    let document_blob = format!("sha256:{}", "ab".repeat(32));
    call(
        &p,
        &admin,
        "capture_event",
        json!({ "event_id": format!("run:{RUN}:finished"), "kind": "system",
                "source": "escurel-runner", "mime": "application/json",
                "label_skill": "escurel:run", "title": "run-finished",
                "body": json!({ "status": "processed",
                                "transcript": { "blob_id": document_blob, "records": 1, "bytes": 3 } })
                    .to_string() }),
    )
    .await;
    let r = rpc(&p, &admin, "fetch_blob", json!({ "run_id": RUN })).await;
    assert_eq!(r["error"]["data"]["code"], "transcript_expired", "{r}");

    let own = p.mint_token_for_run(TENANT, Role::Agent, "agent:note", RUN, ROOT);
    let first = "{\"kind\":\"message\"}\n";
    call(
        &p,
        &own,
        "put_run_transcript",
        json!({ "run_id": RUN, "records": first }),
    )
    .await;
    // The same bytes again: a no-op.
    call(
        &p,
        &own,
        "put_run_transcript",
        json!({ "run_id": RUN, "records": first }),
    )
    .await;
    let other = rpc(
        &p,
        &admin,
        "put_run_transcript",
        json!({ "run_id": RUN, "records": "{\"kind\":\"forged\"}\n" }),
    )
    .await;
    assert_eq!(
        other["error"]["data"]["code"], "transcript_exists",
        "{other}"
    );
    let fetched = call(&p, &admin, "fetch_blob", json!({ "run_id": RUN })).await;
    assert_eq!(fetched["blob"]["size"], first.len(), "{fetched}");
}

/// #827: a tenant's own `transcript_retention_days` wins over the gateway's
/// `ESCUREL_RUN_TRANSCRIPT_RETENTION_DAYS`. A transcript stored two days ago
/// survives the gateway's 90 days and is swept once the tenant says 1 day; a
/// fresh one stays.
#[tokio::test]
async fn a_tenant_retention_overrides_the_gateway_default() {
    use escurel_admin::{FsTenantStore, TenantSpec, TenantStore};
    let tenants = tempfile::tempdir().unwrap();
    let store: std::sync::Arc<dyn TenantStore> =
        std::sync::Arc::new(FsTenantStore::new(tenants.path()));
    store
        .create(&TenantSpec {
            tenant_id: TENANT.to_owned(),
            display_name: "Carl".to_owned(),
            ..Default::default()
        })
        .await
        .unwrap();
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            minted_run_sweep: Some(Duration::from_millis(200)),
            run_transcript_retention: Some(Duration::from_secs(90 * 86_400)),
            tenant_store: Some(store),
            ..Default::default()
        },
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("note", SKILL)
                .done(),
        ),
    })
    .await;
    let admin = p.mint_token(TENANT, Role::Admin);
    let two_days_ago = std::time::SystemTime::now() - Duration::from_secs(2 * 86_400);
    p.indexer()
        .expect("the gateway's indexer")
        .store_run_transcript_at(
            RUN,
            bytes::Bytes::from_static(b"{\"kind\":\"message\"}\n"),
            1,
            1024,
            two_days_ago,
        )
        .await
        .unwrap();
    call(
        &p,
        &admin,
        "capture_event",
        json!({ "event_id": format!("run:{RUN}:finished"), "kind": "system",
                "source": "escurel-runner", "mime": "application/json",
                "label_skill": "escurel:run", "title": "run-finished",
                "body": json!({ "status": "processed", "transcript": { "records": 1 } }).to_string(),
                "provenance": { "runner": { "run_id": RUN, "root_event_id": ROOT } } }),
    )
    .await;
    finish_with_transcript(&p, KEPT, "{\"kind\":\"message\"}\n").await;

    // Several sweep ticks under the gateway's 90 days: both are kept.
    tokio::time::sleep(Duration::from_millis(1000)).await;
    call(&p, &admin, "fetch_blob", json!({ "run_id": RUN })).await;

    let op = p.mint_operator_token(TENANT);
    let updated = call(
        &p,
        &op,
        "tenant_update",
        json!({ "tenant_id": TENANT, "transcript_retention_days": 1 }),
    )
    .await;
    assert_eq!(updated["spec"]["transcript_retention_days"], 1, "{updated}");
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let r = rpc(&p, &admin, "fetch_blob", json!({ "run_id": RUN })).await;
        if r["error"]["data"]["code"] == "transcript_expired" {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the tenant's retention never applied: {r}"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    let kept = call(&p, &admin, "fetch_blob", json!({ "run_id": KEPT })).await;
    assert!(kept["blob"]["bytes_base64"].is_string(), "{kept}");
}

/// A tenant's `0` keeps its transcripts forever over a gateway retention of
/// one second; clearing it (`transcript_retention_days: null`) hands the
/// tenant back to the gateway's, and the next sweep removes them.
#[tokio::test]
async fn a_tenant_zero_keeps_transcripts_and_clearing_it_inherits_the_gateway() {
    use escurel_admin::{FsTenantStore, TenantSpec, TenantStore};
    let tenants = tempfile::tempdir().unwrap();
    let store: std::sync::Arc<dyn TenantStore> =
        std::sync::Arc::new(FsTenantStore::new(tenants.path()));
    store
        .create(&TenantSpec {
            tenant_id: TENANT.to_owned(),
            display_name: "Carl".to_owned(),
            transcript_retention_days: Some(0),
            ..Default::default()
        })
        .await
        .unwrap();
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::TestIssuer,
        config_overrides: ConfigOverrides {
            minted_run_sweep: Some(Duration::from_millis(200)),
            run_transcript_retention: Some(Duration::from_secs(1)),
            tenant_store: Some(store),
            ..Default::default()
        },
        fixtures: Some(
            FixtureBuilder::new()
                .tenant(TENANT)
                .skill("note", SKILL)
                .done(),
        ),
    })
    .await;
    let admin = p.mint_token(TENANT, Role::Admin);
    finish_with_transcript(&p, KEPT, "{\"kind\":\"message\"}\n").await;
    // Past the gateway's second, several sweeps: the tenant's 0 keeps it.
    tokio::time::sleep(Duration::from_millis(2500)).await;
    let kept = call(&p, &admin, "fetch_blob", json!({ "run_id": KEPT })).await;
    assert!(kept["blob"]["bytes_base64"].is_string(), "{kept}");

    let op = p.mint_operator_token(TENANT);
    let cleared = call(
        &p,
        &op,
        "tenant_update",
        json!({ "tenant_id": TENANT, "transcript_retention_days": null }),
    )
    .await;
    assert!(
        cleared["spec"]["transcript_retention_days"].is_null(),
        "{cleared}"
    );
    let deadline = Instant::now() + Duration::from_secs(15);
    loop {
        let r = rpc(&p, &admin, "fetch_blob", json!({ "run_id": KEPT })).await;
        if r["error"]["data"]["code"] == "transcript_expired" {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "cleared, the gateway's retention never applied: {r}"
        );
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
}

/// Solo local mode (`escurel-server --local` with `local.token`, no OIDC verifier/signing key,
/// `ESCUREL_EVENT_ACL=enforce`): both `local.token` (runner fallback credential) and local-mode
/// `mint_run_token` JWTs can persist run transcripts via `put_run_transcript`, and a Solo local
/// caller (Desktop `TauriTransport`) can read transcripts via `fetch_blob{run_id}` for BOTH
/// successful `processed` and `planned` runs.
#[tokio::test]
async fn solo_local_mode_successful_runs_persist_and_serve_transcripts_without_oidc_key() {
    use assert_cmd::cargo::CommandCargoExt as _;
    use base64::Engine as _;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};

    struct Guard(Child);
    impl Drop for Guard {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    async fn local_call(mcp_url: &str, token: &str, name: &str, args: Value) -> Value {
        let body: Value = reqwest::Client::new()
            .post(mcp_url)
            .header("authorization", format!("Bearer {token}"))
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": { "name": name, "arguments": args }
            }))
            .send()
            .await
            .expect("post /mcp")
            .json()
            .await
            .expect("json");
        assert!(body.get("error").is_none(), "{name}: {body}");
        assert_eq!(body["result"]["isError"], false, "{name}: {body}");
        body["result"]["structuredContent"].clone()
    }

    let root = escurel_test_support::private_tempdir().unwrap();
    let data_dir = root.path().join("data");
    let token_path = root.path().join("local.token");
    let local_token = "solo-local-bearer-secret-token-42";
    std::fs::write(&token_path, format!("{local_token}\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }

    let cfg_path = root.path().join("config.toml");
    std::fs::write(
        &cfg_path,
        format!(
            r#"
[server]
data_dir = "{}"
listen = "127.0.0.1:0"
default_workspace = "personal"

[embedding]
provider = "zero"

[workspaces.personal]
pack = "personal-kb"
"#,
            data_dir.display()
        ),
    )
    .unwrap();

    let mut srv = Command::cargo_bin("escurel-server")
        .expect("locate escurel-server")
        .current_dir(root.path())
        .args(["--local", "--config", cfg_path.to_str().unwrap()])
        .env("ESCUREL_LOCAL_TOKEN_FILE", &token_path)
        .env("ESCUREL_EVENT_ACL", "enforce")
        .env_remove("ESCUREL_AUTH_SIGNING_KEY")
        .env_remove("ESCUREL_CURSOR_KEY")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn escurel-server --local");

    let stdout = srv.stdout.take().expect("stdout");
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    let addr = loop {
        line.clear();
        let n = reader.read_line(&mut line).expect("read stdout");
        assert!(n != 0, "escurel-server --local exited before listening");
        if let Some(rest) = line.trim().strip_prefix("escurel-server listening http=") {
            break rest.to_owned();
        }
    };
    let _srv_guard = Guard(srv);

    let mcp_url = format!("http://{addr}/w/personal/mcp");

    // 1. Successful `processed` run stored via local-mode `mint_run_token` JWT and read via `local.token`.
    let run_processed = "01HSOLOPROCESSED0000000001";
    let minted = local_call(
        &mcp_url,
        local_token,
        "mint_run_token",
        json!({ "run_id": run_processed, "skill": "note" }),
    )
    .await;
    let run_jwt = minted["token"].as_str().expect("minted run jwt");
    let processed_jsonl = concat!(
        "{\"ts\":\"2026-12-26T05:00:00.000000Z\",\"attempt\":1,\"kind\":\"message\",\"name\":\"thinking\",\"summary\":\"Inspecting note\"}\n",
        "{\"ts\":\"2026-12-26T05:00:01.000000Z\",\"attempt\":1,\"kind\":\"tool_call\",\"name\":\"mcp__escurel__update_page\",\"args_digest\":\"sha256:abc\",\"summary\":\"\"}\n",
        "{\"ts\":\"2026-12-26T05:00:02.000000Z\",\"attempt\":1,\"kind\":\"tool_result\",\"name\":\"mcp__escurel__update_page\",\"summary\":\"ok\"}\n",
        "{\"ts\":\"2026-12-26T05:00:03.000000Z\",\"attempt\":1,\"kind\":\"message\",\"name\":\"result\",\"summary\":\"Folded cleanly.\",\"text\":\"Folded cleanly.\\nFull multi-line details.\"}\n"
    );
    let stored_processed = local_call(
        &mcp_url,
        run_jwt,
        "put_run_transcript",
        json!({ "run_id": run_processed, "records": processed_jsonl }),
    )
    .await;
    assert_eq!(stored_processed["records"], 4, "{stored_processed}");
    local_call(
        &mcp_url,
        local_token,
        "capture_event",
        json!({
            "event_id": format!("run:{run_processed}:finished"),
            "kind": "system",
            "source": "escurel-runner",
            "mime": "application/json",
            "label_skill": "escurel:run",
            "title": "run-finished",
            "body": json!({ "status": "processed", "transcript": stored_processed }).to_string(),
            "provenance": { "runner": { "run_id": run_processed, "root_event_id": ROOT } }
        }),
    )
    .await;
    let fetched_processed = local_call(
        &mcp_url,
        local_token,
        "fetch_blob",
        json!({ "run_id": run_processed }),
    )
    .await;
    assert_eq!(fetched_processed["blob"]["run_id"], run_processed);
    assert_eq!(
        fetched_processed["blob"]["content_type"],
        "application/x-ndjson"
    );
    let decoded_processed = String::from_utf8(
        base64::engine::general_purpose::STANDARD
            .decode(fetched_processed["blob"]["bytes_base64"].as_str().unwrap())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(decoded_processed, processed_jsonl);

    // 2. Successful `planned` run stored directly via `local.token` (fallback path without run JWT)
    //    and read via `local.token` even when `ESCUREL_EVENT_ACL=enforce`.
    let run_planned = "01HSOLOPLANNED000000000002";
    let planned_jsonl = concat!(
        "{\"ts\":\"2026-12-26T05:01:00.000000Z\",\"attempt\":1,\"kind\":\"tool_call\",\"name\":\"mcp__escurel__report_progress\",\"args_digest\":\"sha256:def\",\"summary\":\"\"}\n",
        "{\"ts\":\"2026-12-26T05:01:01.000000Z\",\"attempt\":1,\"kind\":\"tool_result\",\"name\":\"mcp__escurel__report_progress\",\"summary\":\"{\\\"ok\\\":true}\"}\n",
        "{\"ts\":\"2026-12-26T05:01:02.000000Z\",\"attempt\":1,\"kind\":\"message\",\"name\":\"result\",\"summary\":\"Solo plan ready.\"}\n"
    );
    let stored_planned = local_call(
        &mcp_url,
        local_token,
        "put_run_transcript",
        json!({ "run_id": run_planned, "records": planned_jsonl }),
    )
    .await;
    assert_eq!(stored_planned["records"], 3, "{stored_planned}");
    local_call(
        &mcp_url,
        local_token,
        "capture_event",
        json!({
            "event_id": format!("run:{run_planned}:finished"),
            "kind": "system",
            "source": "escurel-runner",
            "mime": "application/json",
            "label_skill": "escurel:run",
            "title": "run-finished",
            "body": json!({ "status": "planned", "transcript": stored_planned }).to_string(),
            "provenance": { "runner": { "run_id": run_planned, "root_event_id": ROOT } }
        }),
    )
    .await;
    let fetched_planned = local_call(
        &mcp_url,
        local_token,
        "fetch_blob",
        json!({ "run_id": run_planned }),
    )
    .await;
    assert_eq!(fetched_planned["blob"]["run_id"], run_planned);
    assert_eq!(
        fetched_planned["blob"]["content_type"],
        "application/x-ndjson"
    );
    let decoded_planned = String::from_utf8(
        base64::engine::general_purpose::STANDARD
            .decode(fetched_planned["blob"]["bytes_base64"].as_str().unwrap())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(decoded_planned, planned_jsonl);
}
