//! Integration tests for `ESCUREL_MODE=local` multi-workspace mode.
//!
//! Exercises the real server stack (real DuckDB per workspace, real FsStore,
//! real HTTP listeners, real `server.lock`, real `0600` local bearer token,
//! real `escurel-server --local --config` child process) with realistic
//! German + English pages across two isolated workspaces (`personal`,
//! `acme-team`). No mocks.

use std::collections::HashMap;
use std::io::{BufRead, BufReader};
use std::process::{Command, Stdio};
use std::time::Duration;

use base64::Engine as _;
use escurel_server::EscurelConfig;
use serde_json::{Value, json};
use tempfile::TempDir;

fn env_map(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

fn source(map: HashMap<String, String>) -> impl Fn(&str) -> Option<String> {
    move |k: &str| map.get(k).cloned()
}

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

#[test]
fn server_mode_rejects_multi_workspace_config_and_keeps_defaults() {
    // 1. Default ESCUREL_MODE=server preserves backwards-compatible defaults.
    let srv_cfg = EscurelConfig::from_source(&source(env_map(&[]))).unwrap();
    assert_eq!(srv_cfg.data_dir.to_str().unwrap(), "/data");
    assert_eq!(srv_cfg.listen_http, "0.0.0.0:8080");
    assert_eq!(srv_cfg.metrics_listen.as_deref(), Some("0.0.0.0:9090"));

    // 2. Multi-workspace TOML is strictly refused in default server mode.
    let dir = TempDir::new().unwrap();
    let cfg_path = dir.path().join("config.toml");
    std::fs::write(
        &cfg_path,
        r#"
[server]
default_workspace = "personal"

[workspaces.personal]
pack = "personal-kb"

[workspaces.acme-team]
pack = "personal-kb"
"#,
    )
    .unwrap();

    let err = EscurelConfig::from_source(&source(env_map(&[(
        "ESCUREL_CONFIG",
        cfg_path.to_str().unwrap(),
    )])))
    .unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("ESCUREL_MODE=local") || msg.contains("local"),
        "expected error mentioning local mode gate, got: {msg}"
    );

    // Explicit ESCUREL_MODE=server also rejects it.
    let err2 = EscurelConfig::from_source(&source(env_map(&[
        ("ESCUREL_MODE", "server"),
        ("ESCUREL_CONFIG", cfg_path.to_str().unwrap()),
    ])))
    .unwrap_err();
    assert!(err2.to_string().contains("local"), "got: {err2}");
}

#[test]
fn local_mode_defaults_loopback_disabled_metrics_and_rejects_duckdb_in_sync_dir() {
    let dir = TempDir::new().unwrap();
    let sync_dir = dir.path().join("OneDrive");
    std::fs::create_dir_all(&sync_dir).unwrap();

    // Local mode defaults: loopback bind, metrics off, OS-local data dir (not /data).
    let cfg = EscurelConfig::from_source(&source(env_map(&[
        ("ESCUREL_MODE", "local"),
        ("HOME", dir.path().to_str().unwrap()),
        (
            "XDG_DATA_HOME",
            dir.path().join("xdg-data").to_str().unwrap(),
        ),
    ])))
    .unwrap();
    assert_eq!(cfg.listen_http, "127.0.0.1:8080");
    assert_eq!(cfg.metrics_listen, None);
    assert_ne!(cfg.data_dir.to_str().unwrap(), "/data");

    // Invariant: data_dir must NEVER be inside a synced folder.
    let cfg_path = dir.path().join("overlap.toml");
    let nested_data = sync_dir.join("escurel-data");
    std::fs::write(
        &cfg_path,
        format!(
            r#"
[server]
mode = "local"
data_dir = "{}"
default_workspace = "personal"

[workspaces.personal]
sync = {{ kind = "local_folder", path = "{}" }}
"#,
            nested_data.display(),
            sync_dir.display()
        ),
    )
    .unwrap();
    let err = EscurelConfig::from_source(&source(env_map(&[(
        "ESCUREL_CONFIG",
        cfg_path.to_str().unwrap(),
    )])))
    .unwrap_err();
    assert!(
        err.to_string().to_lowercase().contains("sync"),
        "expected sync-dir overlap refusal, got: {err}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn multi_workspace_isolation_bearer_auth_and_single_instance_lock() {
    let root = TempDir::new().unwrap();
    let data_dir = root.path().join("app-data");
    let sync_personal = root.path().join("OneDrive-Personal");
    let sync_team = root.path().join("OneDrive-Acme");
    std::fs::create_dir_all(&sync_personal).unwrap();
    std::fs::create_dir_all(&sync_team).unwrap();

    let token_path = root.path().join("local.token");
    let token_value = "escurel-local-test-token-9f4e2a1c8b7d6053";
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
data_dir = "{data}"
listen = "127.0.0.1:0"
default_workspace = "personal"

[embedding]
provider = "zero"

[workspaces.personal]
pack = "personal-kb"
sync = {{ kind = "local_folder", path = "{sync_p}" }}

[workspaces.acme-team]
pack = "personal-kb"
sync = {{ kind = "local_folder", path = "{sync_t}" }}
"#,
            data = data_dir.display(),
            sync_p = sync_personal.display(),
            sync_t = sync_team.display(),
        ),
    )
    .unwrap();

    let env = env_map(&[
        ("ESCUREL_MODE", "local"),
        ("ESCUREL_CONFIG", cfg_path.to_str().unwrap()),
        ("ESCUREL_LOCAL_TOKEN_FILE", token_path.to_str().unwrap()),
        ("ESCUREL_LOG_FORMAT", "pretty"),
    ]);

    let cfg = EscurelConfig::from_source(&source(env.clone())).unwrap();
    {
        let booted = cfg
            .build()
            .await
            .expect("local multi-workspace server boots");
        let base = format!("http://{}", booted.handle.local_addr);
        assert!(
            booted.handle.metrics_addr.is_none(),
            "metrics must be disabled by default in local mode"
        );

        // 1. OS-local DuckDB files live strictly under <data_dir>/workspaces/<name>/escurel.duckdb
        //    and NEVER inside any synced folder.
        let personal_db = data_dir.join("workspaces/personal/escurel.duckdb");
        let team_db = data_dir.join("workspaces/acme-team/escurel.duckdb");
        assert!(personal_db.exists(), "missing {}", personal_db.display());
        assert!(team_db.exists(), "missing {}", team_db.display());
        assert!(
            !sync_personal.join("escurel.duckdb").exists()
                && !sync_team.join("escurel.duckdb").exists(),
            "DuckDB must NEVER live inside a synced folder"
        );

        // 2. Single-instance server.lock exists with PID + URL + workspaces, and a second boot fails cleanly.
        let lock_path = data_dir.join("server.lock");
        let lock_json: Value =
            serde_json::from_str(&std::fs::read_to_string(&lock_path).expect("read server.lock"))
                .expect("parse server.lock JSON");
        assert_eq!(
            lock_json["pid"].as_u64(),
            Some(u64::from(std::process::id()))
        );
        assert_eq!(lock_json["url"].as_str(), Some(base.as_str()));
        let lock_ws = lock_json["workspaces"]
            .as_array()
            .expect("workspaces array");
        assert!(lock_ws.iter().any(|v| v == "personal"));
        assert!(lock_ws.iter().any(|v| v == "acme-team"));

        let second_cfg = EscurelConfig::from_source(&source(env.clone())).unwrap();
        let second_err = second_cfg
            .build()
            .await
            .err()
            .expect("second start on same data_dir must hit server.lock");
        let lock_msg = second_err.to_string();
        assert!(
            lock_msg.contains("server.lock") || lock_msg.contains("already running"),
            "expected actionable lock error, got: {lock_msg}"
        );
        assert!(
            lock_msg.contains(&std::process::id().to_string()),
            "lock error should name running PID, got: {lock_msg}"
        );

        // 3. Per-workspace readiness endpoints.
        let http = reqwest::Client::new();
        for ws in ["personal", "acme-team"] {
            let r = http
                .get(format!("{base}/w/{ws}/readyz"))
                .send()
                .await
                .expect("GET /w/<ws>/readyz");
            assert_eq!(r.status(), 200, "readyz failed for {ws}");
            let body: Value = r.json().await.expect("decode readyz");
            assert_eq!(body["ready"], json!(true));
        }
        let unknown_ws = http
            .get(format!("{base}/w/nonexistent/readyz"))
            .send()
            .await
            .unwrap();
        assert_eq!(unknown_ws.status(), 404);

        // 4. Local bearer token auth rejects missing/wrong tokens with 401 and accepts valid token.
        let list_payload =
            json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} });
        let no_auth = http
            .post(format!("{base}/w/personal/mcp"))
            .json(&list_payload)
            .send()
            .await
            .unwrap();
        assert_eq!(no_auth.status(), 401);

        let wrong_auth = http
            .post(format!("{base}/w/personal/mcp"))
            .bearer_auth("wrong-token-value")
            .json(&list_payload)
            .send()
            .await
            .unwrap();
        assert_eq!(wrong_auth.status(), 401);

        let ok_auth = http
            .post(format!("{base}/w/personal/mcp"))
            .bearer_auth(token_value)
            .json(&list_payload)
            .send()
            .await
            .unwrap();
        assert_eq!(ok_auth.status(), 200);

        // Per-workspace `/w/<name>/mcp?profile=personal` forwards RawQuery and narrows tools/list.
        let personal_profile_resp = http
            .post(format!("{base}/w/personal/mcp?profile=personal"))
            .bearer_auth(token_value)
            .json(&list_payload)
            .send()
            .await
            .unwrap();
        assert_eq!(personal_profile_resp.status(), 200);
        let profile_body: Value = personal_profile_resp.json().await.unwrap();
        let profile_tools = profile_body["result"]["tools"]
            .as_array()
            .expect("profile tools array");
        assert!(
            !profile_tools.is_empty() && profile_tools.len() <= 10,
            "expected <= 10 tools under ?profile=personal, got {}",
            profile_tools.len()
        );

        // 5. Strict cross-workspace isolation with realistic German + English data.
        let personal_mcp = format!("{base}/w/personal/mcp");
        let team_mcp = format!("{base}/w/acme-team/mcp");

        let note_skill = "---\nkind: skill\nid: note\ndescription: Personal or team note.\nrequired_frontmatter: [id, title]\n---\n# note\n";
        let doc_skill = "---\nkind: skill\nid: document\ndescription: Uploaded document.\nrequired_frontmatter: [id, title]\nbackend:\n  kind: document\n  accepts:\n    - text/plain\n    - text/markdown\n---\n# document\n";

        for url in [&personal_mcp, &team_mcp] {
            mcp_call(
                &http,
                url,
                token_value,
                "update_page",
                json!({
                    "page_id": "markdown/skills/note.md",
                    "content": note_skill,
                }),
            )
            .await;
            mcp_call(
                &http,
                url,
                token_value,
                "update_page",
                json!({
                    "page_id": "markdown/skills/document.md",
                    "content": doc_skill,
                }),
            )
            .await;
        }

        // Write German + English pages into `personal`.
        mcp_call(
            &http,
            &personal_mcp,
            token_value,
            "update_page",
            json!({
                "page_id": "markdown/instances/note/kaesespaetzle-rezept.md",
                "content": "---\nkind: instance\nskill: note\nid: kaesespaetzle-rezept\ntitle: Käsespätzle Rezept & Bergwanderung\n---\n# Käsespätzle\n\nAllgäuer Bergkäse, Röstzwiebeln und Schnittlauch nach der Wanderung am Nebelhorn.\n",
            }),
        )
        .await;
        mcp_call(
            &http,
            &personal_mcp,
            token_value,
            "update_page",
            json!({
                "page_id": "markdown/instances/note/passport-renewal.md",
                "content": "---\nkind: instance\nskill: note\nid: passport-renewal\ntitle: Passport Renewal Checklist\n---\n# Passport Renewal\n\nBook appointment at Bürgeramt before summer trip.\n",
            }),
        )
        .await;

        // Upload a document into `personal` via `/w/personal/ingest/upload`.
        let upload_resp = http
            .post(format!("{base}/w/personal/ingest/upload"))
            .bearer_auth(token_value)
            .json(&json!({
                "content_type": "text/plain",
                "title": "Steuererklärung Belege 2026",
                "bytes_b64": base64::engine::general_purpose::STANDARD.encode(
                    "Einkommensteuer Belege: Arbeitszimmer und Fahrtkostenpauschale.\n"
                ),
            }))
            .send()
            .await
            .expect("POST /w/personal/ingest/upload");
        assert_eq!(upload_resp.status(), 202);

        // Write distinct German + English pages into `acme-team`.
        mcp_call(
            &http,
            &team_mcp,
            token_value,
            "update_page",
            json!({
                "page_id": "markdown/instances/note/umsatzprognose-q4.md",
                "content": "---\nkind: instance\nskill: note\nid: umsatzprognose-q4\ntitle: Q4 Umsatzprognose & Lieferantenvertrag\n---\n# Q4 Umsatzprognose\n\nZielumsatz DACH-Region 480.000 EUR mit Lieferantenrahmenvertrag.\n",
            }),
        )
        .await;
        mcp_call(
            &http,
            &team_mcp,
            token_value,
            "update_page",
            json!({
                "page_id": "markdown/instances/note/k8s-runbook.md",
                "content": "---\nkind: instance\nskill: note\nid: k8s-runbook\ntitle: Acme Kubernetes Incident Runbook\n---\n# Kubernetes Runbook\n\nCheck ingress-nginx pods and Postgres replica lag first.\n",
            }),
        )
        .await;

        // Wait briefly for the local-mode 2s FTS refresh tick so newly written pages are BM25-indexed.
        let mut p_search = json!({});
        for _ in 0..30 {
            p_search = mcp_call(
                &http,
                &personal_mcp,
                token_value,
                "search",
                json!({ "q": "Käsespätzle Bergkäse", "k": 10 }),
            )
            .await;
            if p_search["hits"].as_array().is_some_and(|a| {
                a.iter().any(|h| {
                    h["page_id"].as_str() == Some("markdown/instances/note/kaesespaetzle-rezept.md")
                })
            }) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        let p_hits = p_search["hits"].as_array().expect("search hits");
        assert!(
            p_hits.iter().any(|h| h["page_id"].as_str()
                == Some("markdown/instances/note/kaesespaetzle-rezept.md")),
            "expected Käsespätzle in personal search: {p_search}"
        );
        let p_leak = mcp_call(
            &http,
            &personal_mcp,
            token_value,
            "search",
            json!({ "q": "Umsatzprognose Kubernetes", "k": 10 }),
        )
        .await;
        assert!(
            !p_leak["hits"].as_array().unwrap().iter().any(|h| {
                matches!(
                    h["slug"].as_str(),
                    Some("umsatzprognose-q4" | "k8s-runbook")
                )
            }),
            "personal workspace must NOT return acme-team pages: {p_leak}"
        );
        // Direct expand across workspaces must also fail with page_not_found.
        let p_expand_other = http
            .post(&personal_mcp)
            .bearer_auth(token_value)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": {
                    "name": "expand",
                    "arguments": { "page_id": "markdown/instances/note/umsatzprognose-q4.md" }
                }
            }))
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        assert!(
            p_expand_other["result"]["structuredContent"]["page"].is_null(),
            "personal must not expand acme-team page: {p_expand_other}"
        );

        // Search `acme-team` — finds `Umsatzprognose`, never `Käsespätzle` or `Passport`.
        let mut t_search = json!({});
        for _ in 0..30 {
            t_search = mcp_call(
                &http,
                &team_mcp,
                token_value,
                "search",
                json!({ "q": "Umsatzprognose Lieferantenrahmenvertrag", "k": 10 }),
            )
            .await;
            if t_search["hits"].as_array().is_some_and(|a| {
                a.iter().any(|h| {
                    h["page_id"].as_str() == Some("markdown/instances/note/umsatzprognose-q4.md")
                })
            }) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(150)).await;
        }
        let t_hits = t_search["hits"].as_array().expect("search hits");
        assert!(
            t_hits
                .iter()
                .any(|h| h["page_id"].as_str()
                    == Some("markdown/instances/note/umsatzprognose-q4.md")),
            "expected Umsatzprognose in acme-team search: {t_search}"
        );
        let t_leak = mcp_call(
            &http,
            &team_mcp,
            token_value,
            "search",
            json!({ "q": "Käsespätzle Passport Steuererklärung", "k": 10 }),
        )
        .await;
        assert!(
            !t_leak["hits"].as_array().unwrap().iter().any(|h| {
                matches!(
                    h["slug"].as_str(),
                    Some("kaesespaetzle-rezept" | "passport-renewal")
                ) || (h["page_kind"].as_str() == Some("instance")
                    && h["skill"].as_str() == Some("document"))
            }),
            "acme-team workspace must NOT return personal pages: {t_leak}"
        );
        let t_expand_other = http
            .post(&team_mcp)
            .bearer_auth(token_value)
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": {
                    "name": "expand",
                    "arguments": { "page_id": "markdown/instances/note/kaesespaetzle-rezept.md" }
                }
            }))
            .send()
            .await
            .unwrap()
            .json::<Value>()
            .await
            .unwrap();
        assert!(
            t_expand_other["result"]["structuredContent"]["page"].is_null(),
            "acme-team must not expand personal page: {t_expand_other}"
        );

        // Default `/mcp` alias resolves to `default_workspace` (`personal`).
        let default_list = mcp_call(
            &http,
            &format!("{base}/mcp"),
            token_value,
            "list_instances",
            json!({ "skill": "note" }),
        )
        .await;
        let default_ids: Vec<&str> = default_list["instances"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(|i| i["frontmatter"]["id"].as_str())
            .collect();
        assert!(default_ids.contains(&"kaesespaetzle-rezept"));
        assert!(!default_ids.contains(&"umsatzprognose-q4"));

        // Clean shutdown releases server.lock so a subsequent boot succeeds.
        booted.handle.shutdown().await;
    }

    let reboot_cfg = EscurelConfig::from_source(&source(env)).unwrap();
    let rebooted = reboot_cfg
        .build()
        .await
        .expect("reboot after clean shutdown succeeds");
    rebooted.handle.shutdown().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn binary_local_flag_boots_pretty_logs_and_rejects_w_routes_in_server_mode() {
    // 1. Server mode must NOT mount `/w/<name>/mcp`.
    let srv_dir = TempDir::new().unwrap();
    let mut srv_child = cargo_bin("escurel-server")
        .env("ESCUREL_SERVER_DATA_DIR", srv_dir.path())
        .env("ESCUREL_SERVER_LISTEN_HTTP", "127.0.0.1:0")
        .env("ESCUREL_OBSERVABILITY_METRICS_LISTEN", "127.0.0.1:0")
        .env("ESCUREL_EMBEDDING_PROVIDER", "zero")
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn escurel-server in default server mode");
    let srv_addr = read_listen_addr(&mut srv_child);
    let http = reqwest::Client::new();
    let r = http
        .post(format!("http://{srv_addr}/w/default/mcp"))
        .json(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), 404, "/w/<name>/mcp must be 404 in server mode");
    terminate(srv_child);

    // 2. Local mode via `--local --config <path>` with pretty logs.
    let local_root = TempDir::new().unwrap();
    let data_dir = local_root.path().join("data");
    let token_path = local_root.path().join("token");
    std::fs::write(&token_path, "bin-local-token-abc123\n").unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let cfg_path = local_root.path().join("config.toml");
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

    let mut local_child = cargo_bin("escurel-server")
        .args(["--local", "--config", cfg_path.to_str().unwrap()])
        .env("ESCUREL_LOCAL_TOKEN_FILE", &token_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn escurel-server --local --config");

    let local_addr = read_listen_addr(&mut local_child);
    let ready = http
        .get(format!("http://{local_addr}/w/personal/readyz"))
        .send()
        .await
        .unwrap();
    assert_eq!(ready.status(), 200);

    terminate(local_child);
}

#[test]
fn local_mode_rejects_non_loopback_listen_unless_explicitly_opted_in() {
    let dir = TempDir::new().unwrap();
    let base_env = [
        ("ESCUREL_MODE", "local"),
        ("HOME", dir.path().to_str().unwrap()),
        ("XDG_DATA_HOME", dir.path().to_str().unwrap()),
        ("ESCUREL_SERVER_LISTEN_HTTP", "0.0.0.0:8080"),
    ];
    let err = EscurelConfig::from_source(&source(env_map(&base_env))).unwrap_err();
    assert!(
        err.to_string().contains("loopback") || err.to_string().contains("0.0.0.0"),
        "expected non-loopback rejection, got: {err}"
    );

    let cfg_path = dir.path().join("allow-non-loopback.toml");
    std::fs::write(
        &cfg_path,
        format!(
            "[server]\nmode = \"local\"\ndata_dir = \"{}\"\nlisten_http = \"0.0.0.0:8080\"\nallow_non_loopback = true\ndefault_workspace = \"personal\"\n\n[workspaces.personal]\npack = \"personal-kb\"\n",
            dir.path().join("data").display()
        ),
    )
    .unwrap();
    let opted_in = EscurelConfig::from_source(&source(env_map(&[(
        "ESCUREL_CONFIG",
        cfg_path.to_str().unwrap(),
    )])))
    .unwrap();
    assert_eq!(opted_in.listen_http, "0.0.0.0:8080");
}

#[cfg(unix)]
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn local_mode_rejects_0644_token_file_at_server_boot() {
    use std::os::unix::fs::PermissionsExt as _;

    let root = TempDir::new().unwrap();
    let data_dir = root.path().join("app-data");
    let token_path = root.path().join("loose.token");
    std::fs::write(&token_path, "loose-permissions-token\n").unwrap();
    std::fs::set_permissions(&token_path, std::fs::Permissions::from_mode(0o644)).unwrap();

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

    let cfg = EscurelConfig::from_source(&source(env_map(&[
        ("ESCUREL_MODE", "local"),
        ("ESCUREL_CONFIG", cfg_path.to_str().unwrap()),
        ("ESCUREL_LOCAL_TOKEN_FILE", token_path.to_str().unwrap()),
    ])))
    .unwrap();

    let err = cfg
        .build()
        .await
        .err()
        .expect("0644 token file must be rejected at server boot");
    let msg = err.to_string();
    assert!(
        msg.contains("0600") || msg.contains("permission") || msg.contains("0644"),
        "expected permission rejection error, got: {msg}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn local_mode_post_shutdown_requires_auth_and_exits_cleanly() {
    let root = TempDir::new().unwrap();
    let data_dir = root.path().join("data");
    let token_path = root.path().join("token");
    let token_value = "shutdown-endpoint-token-xyz";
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

    let mut child = cargo_bin("escurel-server")
        .args(["--local", "--config", cfg_path.to_str().unwrap()])
        .env("ESCUREL_LOCAL_TOKEN_FILE", &token_path)
        .stdout(Stdio::piped())
        .stderr(Stdio::inherit())
        .spawn()
        .expect("spawn escurel-server --local");
    let addr = read_listen_addr(&mut child);
    let http = reqwest::Client::new();

    // Unauthenticated POST /shutdown -> 401
    let unauth = http
        .post(format!("http://{addr}/shutdown"))
        .send()
        .await
        .unwrap();
    assert_eq!(unauth.status(), 401);

    // Wrong bearer token -> 401
    let wrong = http
        .post(format!("http://{addr}/shutdown"))
        .bearer_auth("wrong-token")
        .send()
        .await
        .unwrap();
    assert_eq!(wrong.status(), 401);

    // Valid bearer token -> 200 and clean exit
    let ok = http
        .post(format!("http://{addr}/shutdown"))
        .bearer_auth(token_value)
        .send()
        .await
        .unwrap();
    assert_eq!(ok.status(), 200);

    let deadline = std::time::Instant::now() + Duration::from_secs(10);
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            assert!(
                status.success(),
                "POST /shutdown should exit cleanly with code 0, got: {status:?}"
            );
            break;
        }
        if std::time::Instant::now() >= deadline {
            terminate(child);
            panic!("escurel-server did not exit after POST /shutdown");
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}
