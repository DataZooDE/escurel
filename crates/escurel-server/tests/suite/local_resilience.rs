//! Integration tests for Phase 4A local resilience:
//! 1. Self-healing corrupted local `escurel.duckdb` (+ `.wal`) in `ESCUREL_MODE=local`,
//!    preserving canonical `markdown/` and `blobs/` and surfacing `rebuilt_from_corruption`
//!    in `/w/<ws>/readyz`.
//! 2. Re-embed cost guard in `local` mode when switching to a different non-zero embedding
//!    model above `[embedding] reembed_confirm_threshold`, refusing silent paid re-embedding
//!    unless `--confirm-reembed` (or `confirm_reembed = true`) is provided.

use std::io::{BufRead, BufReader};
use std::net::SocketAddr;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use axum::extract::State;
use axum::routing::post;
use axum::{Json, Router};
use base64::Engine as _;
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio::net::TcpListener;

fn cargo_bin(name: &str) -> Command {
    use assert_cmd::cargo::CommandCargoExt as _;
    Command::cargo_bin(name).expect("locate binary")
}

fn read_listen_addr(child: &mut std::process::Child) -> String {
    let stdout = child.stdout.take().expect("child stdout piped");
    let mut reader = BufReader::new(stdout);
    let mut line = String::new();
    loop {
        line.clear();
        let n = reader.read_line(&mut line).expect("read child stdout");
        assert!(
            n != 0,
            "escurel-server exited before printing its listen address"
        );
        if let Some(rest) = line.trim().strip_prefix("escurel-server listening http=") {
            return rest.to_owned();
        }
    }
}

fn terminate(mut child: std::process::Child) {
    #[cfg(unix)]
    {
        use std::os::unix::process::ExitStatusExt as _;
        let pid = child.id();
        let _ = Command::new("kill")
            .arg("-TERM")
            .arg(pid.to_string())
            .status();
        for _ in 0..50 {
            match child.try_wait().expect("try_wait") {
                Some(status) => {
                    assert!(
                        status.success() || status.signal() == Some(15),
                        "escurel-server exited uncleanly: {status:?}"
                    );
                    return;
                }
                None => std::thread::sleep(Duration::from_millis(100)),
            }
        }
        let _ = child.kill();
        let _ = child.wait();
    }
    #[cfg(not(unix))]
    {
        let _ = child.kill();
        let _ = child.wait();
    }
}

async fn mcp_call(
    http: &reqwest::Client,
    mcp_url: &str,
    token: &str,
    tool: &str,
    arguments: Value,
) -> Value {
    let resp = http
        .post(mcp_url)
        .bearer_auth(token)
        .json(&json!({
            "jsonrpc": "2.0",
            "id": 1,
            "method": "tools/call",
            "params": {
                "name": tool,
                "arguments": arguments,
            }
        }))
        .send()
        .await
        .expect("POST /mcp");
    assert_eq!(resp.status(), 200, "unexpected HTTP status calling {tool}");
    let body: Value = resp.json().await.expect("decode JSON-RPC response");
    assert!(
        body.get("error").is_none(),
        "unexpected JSON-RPC error calling {tool}: {body}"
    );
    assert_ne!(
        body["result"]["isError"],
        json!(true),
        "tool {tool} returned error: {body}"
    );
    body["result"]["structuredContent"].clone()
}

fn find_corrupt_files(dir: &Path, prefix: &str) -> Vec<String> {
    std::fs::read_dir(dir)
        .expect("read workspace dir")
        .filter_map(|e| e.ok())
        .filter_map(|e| e.file_name().into_string().ok())
        .filter(|name| name.starts_with(prefix))
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn corrupt_local_duckdb_is_quarantined_and_rebuilt_from_canonical_lanes() {
    let root = TempDir::new().unwrap();
    let data_dir = root.path().join("app-data");
    let token_path = root.path().join("token");
    let token_value = "resilience-test-token-123456";
    std::fs::write(&token_path, format!("{token_value}\n")).unwrap();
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
mode = "local"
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

    // 1. Boot local server and seed realistic German + English pages + a blob document.
    let mut child = cargo_bin("escurel-server")
        .args(["--local", "--config", cfg_path.to_str().unwrap()])
        .env("ESCUREL_LOCAL_TOKEN_FILE", &token_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn escurel-server --local");
    let addr = read_listen_addr(&mut child);
    let base = format!("http://{addr}");
    let mcp_url = format!("{base}/w/personal/mcp");
    let http = reqwest::Client::new();

    let note_skill = "---\nkind: skill\nid: note\ndescription: Personal note.\nrequired_frontmatter: [id, title]\n---\n# note\n";
    let doc_skill = "---\nkind: skill\nid: document\ndescription: Uploaded document.\nrequired_frontmatter: [id, title]\nbackend:\n  kind: document\n  accepts:\n    - text/plain\n    - text/markdown\n---\n# document\n";
    mcp_call(
        &http,
        &mcp_url,
        token_value,
        "update_page",
        json!({ "page_id": "markdown/skills/note.md", "content": note_skill }),
    )
    .await;
    mcp_call(
        &http,
        &mcp_url,
        token_value,
        "update_page",
        json!({ "page_id": "markdown/skills/document.md", "content": doc_skill }),
    )
    .await;

    mcp_call(
        &http,
        &mcp_url,
        token_value,
        "update_page",
        json!({
            "page_id": "markdown/instances/note/alpen-huettentour.md",
            "content": "---\nkind: instance\nskill: note\nid: alpen-huettentour\ntitle: Alpen Hüttentour & Ausrüstung\n---\n# Hüttentour\n\nSteigeisen, Hüttenschlafsack und Kaiserschmarrn auf der Zugspitze.\n",
        }),
    )
    .await;
    mcp_call(
        &http,
        &mcp_url,
        token_value,
        "update_page",
        json!({
            "page_id": "markdown/instances/note/disaster-recovery-runbook.md",
            "content": "---\nkind: instance\nskill: note\nid: disaster-recovery-runbook\ntitle: Disaster Recovery Runbook\n---\n# Recovery\n\nQuarantine corrupted index caches and rebuild from canonical markdown.\n",
        }),
    )
    .await;

    let upload_resp = http
        .post(format!("{base}/w/personal/ingest/upload"))
        .bearer_auth(token_value)
        .json(&json!({
            "content_type": "text/plain",
            "title": "Betriebskostenabrechnung 2026",
            "bytes_b64": base64::engine::general_purpose::STANDARD.encode(
                "Heizkosten und Grundsteuer Abrechnung für das Büro München.\n"
            ),
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(upload_resp.status(), 202);

    // Wait for FTS index to include all seeded docs before clean stop.
    for _ in 0..30 {
        let s = mcp_call(
            &http,
            &mcp_url,
            token_value,
            "search",
            json!({ "q": "Kaiserschmarrn Betriebskostenabrechnung", "k": 10 }),
        )
        .await;
        if s["hits"].as_array().is_some_and(|h| h.len() >= 2) {
            break;
        }
        tokio::time::sleep(Duration::from_millis(150)).await;
    }

    terminate(child);

    // 2. Simulate hard power loss by corrupting `escurel.duckdb` + `.wal` with garbage bytes.
    let ws_dir = data_dir.join("workspaces").join("personal");
    let db_path = ws_dir.join("escurel.duckdb");
    let wal_path = ws_dir.join("escurel.duckdb.wal");
    assert!(db_path.exists(), "expected {}", db_path.display());
    std::fs::write(&db_path, b"NOT-A-VALID-DUCKDB-HEADER-CORRUPT-BYTES-00000").unwrap();
    std::fs::write(&wal_path, b"CORRUPT-WAL-GARBAGE").unwrap();

    // 3. Reboot `escurel-server --local` -> must auto-quarantine and rebuild cleanly.
    let mut reboot_child = cargo_bin("escurel-server")
        .args(["--local", "--config", cfg_path.to_str().unwrap()])
        .env("ESCUREL_LOCAL_TOKEN_FILE", &token_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("reboot escurel-server --local after DuckDB corruption");
    let reboot_addr = read_listen_addr(&mut reboot_child);
    let reboot_base = format!("http://{reboot_addr}");
    let reboot_mcp = format!("{reboot_base}/w/personal/mcp");

    // Verify quarantine files exist.
    let corrupt_files = find_corrupt_files(&ws_dir, "escurel.duckdb.corrupt.");
    assert!(
        corrupt_files.iter().any(|n| !n.ends_with(".wal")),
        "expected quarantined escurel.duckdb.corrupt.<ts> in {}, got: {:?}",
        ws_dir.display(),
        corrupt_files
    );
    assert!(
        corrupt_files.iter().any(|n| n.ends_with(".wal")),
        "expected quarantined .wal alongside corrupt DuckDB, got: {:?}",
        corrupt_files
    );

    // Verify `/w/personal/readyz` surfaces `rebuilt_from_corruption`.
    let ready: Value = http
        .get(format!("{reboot_base}/w/personal/readyz"))
        .bearer_auth(token_value)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(ready["ready"], json!(true), "readyz: {ready}");
    let notices = ready["notices"].as_array().expect("notices array");
    assert!(
        notices.iter().any(|n| n == "rebuilt_from_corruption"),
        "expected rebuilt_from_corruption in readyz notices: {ready}"
    );

    // Verify all German+English pages and blob document are immediately searchable again.
    let search_de = mcp_call(
        &http,
        &reboot_mcp,
        token_value,
        "search",
        json!({ "q": "Kaiserschmarrn Zugspitze", "k": 10 }),
    )
    .await;
    assert!(
        search_de["hits"]
            .as_array()
            .unwrap()
            .iter()
            .any(|h| h["page_id"].as_str() == Some("markdown/instances/note/alpen-huettentour.md")),
        "German page missing after corruption rebuild: {search_de}"
    );

    let search_en = mcp_call(
        &http,
        &reboot_mcp,
        token_value,
        "search",
        json!({ "q": "Quarantine corrupted index", "k": 10 }),
    )
    .await;
    assert!(
        search_en["hits"].as_array().unwrap().iter().any(|h| {
            h["page_id"].as_str() == Some("markdown/instances/note/disaster-recovery-runbook.md")
        }),
        "English page missing after corruption rebuild: {search_en}"
    );

    let search_blob = mcp_call(
        &http,
        &reboot_mcp,
        token_value,
        "search",
        json!({ "q": "Heizkosten Grundsteuer München", "k": 10 }),
    )
    .await;
    assert!(
        search_blob["hits"]
            .as_array()
            .unwrap()
            .iter()
            .any(|h| h["skill"].as_str() == Some("document")),
        "retained blob document missing after corruption rebuild: {search_blob}"
    );

    terminate(reboot_child);
}

#[derive(Clone)]
struct MockEmbedState {
    calls: Arc<AtomicUsize>,
}

async fn handle_embeddings(
    State(st): State<MockEmbedState>,
    Json(req): Json<Value>,
) -> Json<Value> {
    st.calls.fetch_add(1, Ordering::SeqCst);
    let inputs = req["input"].as_array().map(|a| a.len()).unwrap_or(1);
    let data: Vec<Value> = (0..inputs)
        .map(|i| {
            let mut vec = vec![0.0_f32; 768];
            vec[0] = 0.75;
            vec[1] = 0.25;
            json!({
                "object": "embedding",
                "index": i,
                "embedding": vec,
            })
        })
        .collect();
    Json(json!({
        "object": "list",
        "data": data,
        "model": req["model"].clone(),
    }))
}

async fn spawn_mock_openai_server() -> (SocketAddr, Arc<AtomicUsize>, tokio::task::JoinHandle<()>) {
    let calls = Arc::new(AtomicUsize::new(0));
    let app = Router::new()
        .route("/v1/embeddings", post(handle_embeddings))
        .with_state(MockEmbedState {
            calls: Arc::clone(&calls),
        });
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let handle = tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (addr, calls, handle)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reembed_cost_guard_blocks_above_threshold_and_allows_with_confirm_reembed() {
    let (embed_addr, embed_calls, embed_server) = spawn_mock_openai_server().await;
    let openai_base = format!("http://{embed_addr}/v1");

    let root = TempDir::new().unwrap();
    let data_dir = root.path().join("app-data");
    let token_path = root.path().join("token");
    let token_value = "reembed-guard-token-abcdef";
    std::fs::write(&token_path, format!("{token_value}\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let cfg_path = root.path().join("config.toml");

    let write_cfg = |model: &str, threshold: u64, confirm: Option<bool>| {
        let confirm_line = confirm
            .map(|b| format!("confirm_reembed = {b}\n"))
            .unwrap_or_default();
        std::fs::write(
            &cfg_path,
            format!(
                r#"
[server]
mode = "local"
data_dir = "{}"
listen = "127.0.0.1:0"
default_workspace = "personal"

[embedding]
provider = "openai"
model = "{model}"
reembed_confirm_threshold = {threshold}
{confirm_line}
[workspaces.personal]
"#,
                data_dir.display(),
            ),
        )
        .unwrap();
    };

    // 1. Boot with `text-embedding-3-small` and threshold=4, ingest 8 distinct German+English pages.
    write_cfg("text-embedding-3-small", 4, None);
    let mut child = cargo_bin("escurel-server")
        .args(["--local", "--config", cfg_path.to_str().unwrap()])
        .env("ESCUREL_LOCAL_TOKEN_FILE", &token_path)
        .env("OPENAI_API_KEY", "sk-test-local-mock")
        .env("ESCUREL_EMBEDDING_OPENAI_BASE_URL", &openai_base)
        .env("ESCUREL_EGRESS_ALLOW_LOOPBACK", "true")
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("boot initial local server");
    let addr = read_listen_addr(&mut child);
    let mcp_url = format!("http://{addr}/w/personal/mcp");
    let http = reqwest::Client::new();

    let note_skill = "---\nkind: skill\nid: note\ndescription: Note.\nrequired_frontmatter: [id, title]\n---\n# note\n";
    mcp_call(
        &http,
        &mcp_url,
        token_value,
        "update_page",
        json!({ "page_id": "markdown/skills/note.md", "content": note_skill }),
    )
    .await;

    for idx in 1..=8 {
        mcp_call(
            &http,
            &mcp_url,
            token_value,
            "update_page",
            json!({
                "page_id": format!("markdown/instances/note/notiz-{idx}.md"),
                "content": format!(
                    "---\nkind: instance\nskill: note\nid: notiz-{idx}\ntitle: Notiz Nummer {idx} — Projektplanung\n---\n# Notiz {idx}\n\nWichtiger Meilenstein {idx} für das DACH-Team and English engineering notes.\n"
                ),
            }),
        )
        .await;
    }

    terminate(child);

    // 2. Switch configured model to `text-embedding-3-large` (different non-zero model, >4 chunks).
    //    Boot WITHOUT `--confirm-reembed` MUST fail cleanly and call /v1/embeddings ZERO times.
    write_cfg("text-embedding-3-large", 4, None);
    let calls_before_refusal = embed_calls.load(Ordering::SeqCst);

    let mut refused_child = cargo_bin("escurel-server")
        .args(["--local", "--config", cfg_path.to_str().unwrap()])
        .env("ESCUREL_LOCAL_TOKEN_FILE", &token_path)
        .env("OPENAI_API_KEY", "sk-test-local-mock")
        .env("ESCUREL_EMBEDDING_OPENAI_BASE_URL", &openai_base)
        .env("ESCUREL_EGRESS_ALLOW_LOOPBACK", "true")
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("spawn escurel-server without --confirm-reembed");
    let refused_deadline = std::time::Instant::now() + Duration::from_secs(10);
    let refused_status = loop {
        if let Some(status) = refused_child.try_wait().unwrap() {
            break status;
        }
        if std::time::Instant::now() >= refused_deadline {
            terminate(refused_child);
            panic!(
                "escurel-server booted instead of refusing when re-embed cost guard should trigger"
            );
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    let refused = refused_child.wait_with_output().unwrap();
    assert!(
        !refused_status.success(),
        "expected re-embed cost guard to refuse boot without --confirm-reembed"
    );
    let stderr = String::from_utf8_lossy(&refused.stderr);
    assert!(
        stderr.contains("text-embedding-3-small"),
        "error should name old model: {stderr}"
    );
    assert!(
        stderr.contains("text-embedding-3-large"),
        "error should name new model: {stderr}"
    );
    assert!(
        stderr.contains("--confirm-reembed"),
        "error should instruct `--confirm-reembed`: {stderr}"
    );
    assert_eq!(
        embed_calls.load(Ordering::SeqCst),
        calls_before_refusal,
        "cost guard must refuse BEFORE calling paid embedding API"
    );

    // 3. Boot WITH `--confirm-reembed` -> must succeed and re-embed into the new model!
    let mut confirmed_child = cargo_bin("escurel-server")
        .args([
            "--local",
            "--config",
            cfg_path.to_str().unwrap(),
            "--confirm-reembed",
        ])
        .env("ESCUREL_LOCAL_TOKEN_FILE", &token_path)
        .env("OPENAI_API_KEY", "sk-test-local-mock")
        .env("ESCUREL_EMBEDDING_OPENAI_BASE_URL", &openai_base)
        .env("ESCUREL_EGRESS_ALLOW_LOOPBACK", "true")
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("boot escurel-server with --confirm-reembed");
    let confirmed_addr = read_listen_addr(&mut confirmed_child);
    let ready: Value = http
        .get(format!("http://{confirmed_addr}/w/personal/readyz"))
        .bearer_auth(token_value)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(ready["ready"], json!(true));
    assert!(
        embed_calls.load(Ordering::SeqCst) > calls_before_refusal,
        "expected paid embedding API to be called after --confirm-reembed"
    );
    terminate(confirmed_child);

    // 4. Verify `embedding_space` now records `openai:text-embedding-3-large` so a normal
    //    subsequent reboot without `--confirm-reembed` succeeds cleanly without re-embedding.
    let calls_after_confirm = embed_calls.load(Ordering::SeqCst);
    let mut steady_child = cargo_bin("escurel-server")
        .args(["--local", "--config", cfg_path.to_str().unwrap()])
        .env("ESCUREL_LOCAL_TOKEN_FILE", &token_path)
        .env("OPENAI_API_KEY", "sk-test-local-mock")
        .env("ESCUREL_EMBEDDING_OPENAI_BASE_URL", &openai_base)
        .env("ESCUREL_EGRESS_ALLOW_LOOPBACK", "true")
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("steady reboot after model updated");
    let _steady_addr = read_listen_addr(&mut steady_child);
    assert_eq!(
        embed_calls.load(Ordering::SeqCst),
        calls_after_confirm + 1,
        "a steady reboot with a matching model embeds only its boot probe"
    );
    terminate(steady_child);

    // 5. Verify `confirm_reembed = true` in config.toml also permits switching models.
    write_cfg("text-embedding-3-small", 4, Some(true));
    let mut cfg_confirm_child = cargo_bin("escurel-server")
        .args(["--local", "--config", cfg_path.to_str().unwrap()])
        .env("ESCUREL_LOCAL_TOKEN_FILE", &token_path)
        .env("OPENAI_API_KEY", "sk-test-local-mock")
        .env("ESCUREL_EMBEDDING_OPENAI_BASE_URL", &openai_base)
        .env("ESCUREL_EGRESS_ALLOW_LOOPBACK", "true")
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("boot with confirm_reembed = true in config.toml");
    let _cfg_confirm_addr = read_listen_addr(&mut cfg_confirm_child);
    assert!(
        embed_calls.load(Ordering::SeqCst) > calls_after_confirm,
        "expected re-embed when confirm_reembed = true in config.toml"
    );
    terminate(cfg_confirm_child);

    embed_server.abort();
}

#[test]
fn server_mode_does_not_auto_quarantine_corrupt_duckdb() {
    let dir = TempDir::new().unwrap();
    let tenant_dir = dir.path().join("tenants").join("default");
    std::fs::create_dir_all(&tenant_dir).unwrap();
    let db_path = tenant_dir.join("escurel.duckdb");
    std::fs::write(&db_path, b"CORRUPT-SERVER-MODE-DB").unwrap();

    let out = cargo_bin("escurel-server")
        .env("ESCUREL_SERVER_DATA_DIR", dir.path())
        .env("ESCUREL_SERVER_LISTEN_HTTP", "127.0.0.1:0")
        .env("ESCUREL_OBSERVABILITY_METRICS_LISTEN", "127.0.0.1:0")
        .env("ESCUREL_EMBEDDING_PROVIDER", "zero")
        .output()
        .expect("run escurel-server in server mode");
    assert!(!out.status.success());
    assert!(
        find_corrupt_files(&tenant_dir, "escurel.duckdb.corrupt.").is_empty(),
        "server mode must NEVER auto-quarantine escurel.duckdb"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn corruption_quarantine_caps_corrupt_backups_at_three() {
    let root = TempDir::new().unwrap();
    let data_dir = root.path().join("app-data");
    let token_path = root.path().join("token");
    std::fs::write(&token_path, "cap-test-token-123\n").unwrap();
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
mode = "local"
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

    let ws_dir = data_dir.join("workspaces").join("personal");
    std::fs::create_dir_all(&ws_dir).unwrap();
    for ts in [1000_u64, 2000, 3000, 4000] {
        std::fs::write(ws_dir.join(format!("escurel.duckdb.corrupt.{ts}")), b"old").unwrap();
        std::fs::write(
            ws_dir.join(format!("escurel.duckdb.corrupt.{ts}.wal")),
            b"old-wal",
        )
        .unwrap();
    }
    std::fs::write(ws_dir.join("escurel.duckdb"), b"").unwrap();
    std::fs::write(ws_dir.join("escurel.duckdb.wal"), b"bad-wal").unwrap();

    let mut child = cargo_bin("escurel-server")
        .args(["--local", "--config", cfg_path.to_str().unwrap()])
        .env("ESCUREL_LOCAL_TOKEN_FILE", &token_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("boot local server with 0-byte corrupt db");
    let _addr = read_listen_addr(&mut child);
    terminate(child);

    let corrupt_stems: Vec<String> = find_corrupt_files(&ws_dir, "escurel.duckdb.corrupt.")
        .into_iter()
        .filter(|n| !n.ends_with(".wal"))
        .collect();
    assert!(
        corrupt_stems.len() <= 3,
        "expected at most 3 .corrupt.* backups retained, got {}: {:?}",
        corrupt_stems.len(),
        corrupt_stems
    );
    assert!(
        !ws_dir.join("escurel.duckdb.corrupt.1000").exists(),
        "oldest .corrupt.1000 should have been pruned"
    );
    assert!(
        !ws_dir.join("escurel.duckdb.corrupt.1000.wal").exists(),
        "oldest .corrupt.1000.wal should have been pruned"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rebuild_index_always_still_enforces_reembed_cost_guard() {
    let (embed_addr, embed_calls, embed_server) = spawn_mock_openai_server().await;
    let openai_base = format!("http://{embed_addr}/v1");

    let root = TempDir::new().unwrap();
    let data_dir = root.path().join("app-data");
    let token_path = root.path().join("token");
    let token_value = "always-rebuild-guard-token";
    std::fs::write(&token_path, format!("{token_value}\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let cfg_path = root.path().join("config.toml");

    let write_cfg = |model: &str| {
        std::fs::write(
            &cfg_path,
            format!(
                r#"
[server]
mode = "local"
data_dir = "{}"
listen = "127.0.0.1:0"
default_workspace = "personal"

[embedding]
provider = "openai"
model = "{model}"
reembed_confirm_threshold = 4

[workspaces.personal]
"#,
                data_dir.display(),
            ),
        )
        .unwrap();
    };

    write_cfg("text-embedding-3-small");
    let mut child = cargo_bin("escurel-server")
        .args(["--local", "--config", cfg_path.to_str().unwrap()])
        .env("ESCUREL_LOCAL_TOKEN_FILE", &token_path)
        .env("OPENAI_API_KEY", "sk-test-local-mock")
        .env("ESCUREL_EMBEDDING_OPENAI_BASE_URL", &openai_base)
        .env("ESCUREL_EGRESS_ALLOW_LOOPBACK", "true")
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("boot initial local server");
    let addr = read_listen_addr(&mut child);
    let mcp_url = format!("http://{addr}/w/personal/mcp");
    let http = reqwest::Client::new();

    mcp_call(
        &http,
        &mcp_url,
        token_value,
        "update_page",
        json!({
            "page_id": "markdown/skills/note.md",
            "content": "---\nkind: skill\nid: note\ndescription: Note.\nrequired_frontmatter: [id, title]\n---\n# note\n"
        }),
    )
    .await;
    for idx in 1..=6 {
        mcp_call(
            &http,
            &mcp_url,
            token_value,
            "update_page",
            json!({
                "page_id": format!("markdown/instances/note/doc-{idx}.md"),
                "content": format!("---\nkind: instance\nskill: note\nid: doc-{idx}\ntitle: Doc {idx}\n---\n# Doc {idx}\n\nBody {idx}.\n"),
            }),
        )
        .await;
    }
    terminate(child);

    // Switch model AND set ESCUREL_REBUILD_INDEX_ON_BOOT=always: must STILL block without --confirm-reembed!
    write_cfg("text-embedding-3-large");
    let calls_before = embed_calls.load(Ordering::SeqCst);
    let out = cargo_bin("escurel-server")
        .args(["--local", "--config", cfg_path.to_str().unwrap()])
        .env("ESCUREL_LOCAL_TOKEN_FILE", &token_path)
        .env("ESCUREL_REBUILD_INDEX_ON_BOOT", "always")
        .env("OPENAI_API_KEY", "sk-test-local-mock")
        .env("ESCUREL_EMBEDDING_OPENAI_BASE_URL", &openai_base)
        .env("ESCUREL_EGRESS_ALLOW_LOOPBACK", "true")
        .output()
        .expect("run escurel-server");
    assert!(
        !out.status.success(),
        "RebuildIndexOnBoot::Always must NOT bypass re-embed cost guard"
    );
    assert_eq!(
        embed_calls.load(Ordering::SeqCst),
        calls_before,
        "cost guard must refuse before calling embedding API"
    );
    embed_server.abort();
}

const REJECTED_KEY: &str = "sk-test-rejected-key-0123456789";

/// A provider whose verdict on the key can change while it runs; its refusals
/// quote the key, as a careless one would.
async fn spawn_gated_openai_server() -> (SocketAddr, Arc<std::sync::atomic::AtomicU16>) {
    use axum::response::IntoResponse as _;
    let status = Arc::new(std::sync::atomic::AtomicU16::new(401));
    let gate = Arc::clone(&status);
    let app = Router::new().route(
        "/v1/embeddings",
        post(move |Json(req): Json<Value>| {
            let gate = Arc::clone(&gate);
            async move {
                match gate.load(Ordering::SeqCst) {
                    200 => {
                        let st = MockEmbedState {
                            calls: Arc::new(AtomicUsize::new(0)),
                        };
                        handle_embeddings(State(st), Json(req))
                            .await
                            .into_response()
                    }
                    code => (
                        axum::http::StatusCode::from_u16(code).unwrap(),
                        format!("PROVIDERBODY incorrect API key {REJECTED_KEY}"),
                    )
                        .into_response(),
                }
            }
        }),
    );
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move {
        let _ = axum::serve(listener, app).await;
    });
    (addr, status)
}

/// A local install configured for a hosted embedder.
struct Hosted {
    root: TempDir,
    embed: SocketAddr,
}

const HOSTED_TOKEN: &str = "hosted-embed-token-abcdef";

impl Hosted {
    fn new(embed: SocketAddr) -> Self {
        let root = TempDir::new().unwrap();
        let token = root.path().join("token");
        std::fs::write(&token, format!("{HOSTED_TOKEN}\n")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&token, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        std::fs::write(
            root.path().join("config.toml"),
            format!(
                "[server]\nmode = \"local\"\ndata_dir = \"{}\"\nlisten = \"127.0.0.1:0\"\n\
                 default_workspace = \"personal\"\n\n[embedding]\nprovider = \"openai\"\n\
                 model = \"text-embedding-3-small\"\nreembed_confirm_threshold = 1\n\n\
                 [workspaces.personal]\n",
                root.path().join("app-data").display()
            ),
        )
        .unwrap();
        Self { root, embed }
    }

    fn command(&self) -> Command {
        let mut cmd = cargo_bin("escurel-server");
        cmd.args(["--local", "--config"])
            .arg(self.root.path().join("config.toml"))
            .env("ESCUREL_LOCAL_TOKEN_FILE", self.root.path().join("token"))
            .env("OPENAI_API_KEY", REJECTED_KEY)
            .env(
                "ESCUREL_EMBEDDING_OPENAI_BASE_URL",
                format!("http://{}/v1", self.embed),
            )
            .env("ESCUREL_EGRESS_ALLOW_LOOPBACK", "true")
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit());
        cmd
    }

    fn boot(&self) -> (std::process::Child, String) {
        let mut child = self.command().spawn().expect("boot");
        let addr = read_listen_addr(&mut child);
        (child, format!("http://{addr}/w/personal"))
    }
}

async fn readyz(base: &str) -> (u16, String, Value) {
    let resp = reqwest::Client::new()
        .get(format!("{base}/readyz"))
        .bearer_auth(HOSTED_TOKEN)
        .send()
        .await
        .unwrap();
    let status = resp.status().as_u16();
    let text = resp.text().await.unwrap();
    let json = serde_json::from_str(&text).unwrap();
    (status, text, json)
}

async fn write_note(base: &str, id: &str, word: &str) {
    let http = reqwest::Client::new();
    let r = mcp_call(
        &http,
        &format!("{base}/mcp"),
        HOSTED_TOKEN,
        "update_page",
        json!({ "page_id": format!("markdown/instances/note/{id}.md"),
                "content": format!("---\nkind: instance\nskill: note\nid: {id}\ntitle: {word}\n---\n# {word}\n") }),
    )
    .await;
    assert_eq!(r["ok"], true, "{r}");
}

async fn finds(base: &str, word: &str) -> bool {
    let http = reqwest::Client::new();
    for _ in 0..50 {
        let r = mcp_call(
            &http,
            &format!("{base}/mcp"),
            HOSTED_TOKEN,
            "search",
            json!({ "q": word, "k": 5 }),
        )
        .await;
        if r["hits"].as_array().is_some_and(|h| !h.is_empty()) {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    false
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn local_boot_with_rejected_key_serves_fts_only() {
    let (embed, gate) = spawn_gated_openai_server().await;
    let install = Hosted::new(embed);
    let (child, base) = install.boot();

    let (status, text, ready) = readyz(&base).await;
    assert_eq!(status, 200, "`escurel up` waits for this: {text}");
    let components = &ready["components"];
    assert_eq!(components["embedder"], false, "{text}");
    assert_eq!(components["semantic_search"], false, "{text}");
    let d = &components["embedding_diagnostic"];
    assert_eq!(d["code"], "embedding_auth_failed", "{text}");
    assert_eq!(d["provider"], "openai", "{text}");
    assert_eq!(d["http_status"], 401, "{text}");
    assert!(
        !text.contains(REJECTED_KEY) && !text.contains("PROVIDERBODY"),
        "{text}"
    );

    // Writes and lexical search work without it.
    for (id, word) in [("a", "Quittenmus"), ("b", "Zwetschge"), ("c", "Holunder")] {
        write_note(&base, id, word).await;
    }
    assert!(finds(&base, "Quittenmus").await);

    // A working key later is not a paid re-embed to confirm, although the
    // corpus is above the threshold.
    terminate(child);
    gate.store(200, Ordering::SeqCst);
    let (child, base) = install.boot();
    let (status, text, ready) = readyz(&base).await;
    assert_eq!(status, 200, "{text}");
    assert_eq!(ready["components"]["semantic_search"], true, "{text}");
    assert!(
        ready["components"].get("embedding_diagnostic").is_none(),
        "{text}"
    );
    assert!(finds(&base, "Zwetschge").await);
    terminate(child);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn writes_succeed_after_degraded_boot_over_an_existing_index() {
    let (embed, gate) = spawn_gated_openai_server().await;
    gate.store(200, Ordering::SeqCst);
    let install = Hosted::new(embed);
    let (child, base) = install.boot();
    write_note(&base, "a", "Quittenmus").await;
    terminate(child);

    // The key is revoked between two boots.
    gate.store(403, Ordering::SeqCst);
    let (child, base) = install.boot();
    write_note(&base, "b", "Zwetschge").await;
    assert!(finds(&base, "Zwetschge").await);
    let (_, text, ready) = readyz(&base).await;
    assert_eq!(
        ready["components"]["embedding_diagnostic"]["http_status"], 403,
        "{text}"
    );
    terminate(child);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn reload_with_rejected_key_keeps_previous_embedder() {
    let (embed, gate) = spawn_gated_openai_server().await;
    gate.store(200, Ordering::SeqCst);
    let install = Hosted::new(embed);
    let (child, base) = install.boot();
    write_note(&base, "a", "Quittenmus").await;

    gate.store(401, Ordering::SeqCst);
    let body: Value = reqwest::Client::new()
        .post(format!("{base}/mcp"))
        .bearer_auth(HOSTED_TOKEN)
        .json(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call",
                      "params": {"name": "embedding_reload", "arguments": {}}}))
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(body["result"]["isError"], true, "{body}");
    let r = &body["result"]["structuredContent"];
    assert_eq!(r["issues"][0]["code"], "embedding_auth_failed", "{body}");
    let text = body.to_string();
    assert!(
        !text.contains(REJECTED_KEY) && !text.contains("PROVIDERBODY"),
        "{text}"
    );

    // The embedder in use is still the real one, and works again with it.
    gate.store(200, Ordering::SeqCst);
    let (_, text, ready) = readyz(&base).await;
    assert_eq!(ready["components"]["semantic_search"], true, "{text}");
    write_note(&base, "b", "Zwetschge").await;
    terminate(child);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_required_embedder_still_aborts_on_a_rejected_key() {
    let (embed, _gate) = spawn_gated_openai_server().await;
    let install = Hosted::new(embed);
    let out = tokio::task::spawn_blocking(move || {
        install
            .command()
            .env("ESCUREL_EMBEDDER_REQUIRED", "true")
            .stderr(Stdio::piped())
            .output()
            .unwrap()
    })
    .await
    .unwrap();
    assert!(!out.status.success());
    let all = [out.stdout, out.stderr].concat();
    let all = String::from_utf8_lossy(&all);
    assert!(all.contains("embedding_auth_failed"), "{all}");
    assert!(
        !all.contains(REJECTED_KEY) && !all.contains("PROVIDERBODY"),
        "{all}"
    );
}
