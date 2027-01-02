use tempfile::TempDir;

use super::*;

#[test]
fn parse_status_json_parses_runner_running_stopped_and_absent() {
    let running_raw = r#"{
        "running": true,
        "stale_lock": false,
        "url": "http://127.0.0.1:18420",
        "pid": 4201,
        "default_workspace": "personal",
        "workspaces": [{"name": "personal", "default": true}],
        "runner": {
            "running": true,
            "stale_lock": false,
            "pid": 4302,
            "url": "http://127.0.0.1:18520",
            "workspace": "personal",
            "default_harness": "claude",
            "allowed_harnesses": ["claude", "codex"],
            "runner_id": "solo:workstation",
            "started_at": "2026-12-21T10:00:00Z",
            "log_file": "/data/escurel/runner.log",
            "ledger_path": "/data/escurel/workspaces/personal/runner-ledger.sqlite",
            "detected_harnesses": [
                {"name": "claude", "path": "/opt/homebrew/bin/claude"},
                {"name": "codex", "path": "/usr/local/bin/codex"}
            ]
        }
    }"#;
    let running = parse_status_json(running_raw).unwrap();
    let runner: RunnerStatus = running.runner.expect("runner status present");
    assert!(runner.running);
    assert!(!runner.stale_lock);
    assert_eq!(runner.pid, Some(4302));
    assert_eq!(runner.url.as_deref(), Some("http://127.0.0.1:18520"));
    assert_eq!(runner.workspace.as_deref(), Some("personal"));
    assert_eq!(runner.default_harness.as_deref(), Some("claude"));
    assert_eq!(runner.allowed_harnesses, vec!["claude", "codex"]);
    assert_eq!(runner.runner_id.as_deref(), Some("solo:workstation"));
    assert_eq!(runner.detected_harnesses.len(), 2);
    assert_eq!(runner.detected_harnesses[0].name, "claude");
    assert_eq!(
        runner.detected_harnesses[0].path,
        "/opt/homebrew/bin/claude"
    );

    let stopped_raw = r#"{
        "running": true,
        "stale_lock": false,
        "default_workspace": "personal",
        "workspaces": [{"name": "personal", "default": true}],
        "runner": {
            "running": false,
            "stale_lock": true,
            "pid": null,
            "url": null,
            "workspace": "personal",
            "default_harness": null,
            "allowed_harnesses": [],
            "detected_harnesses": [
                {"name": "agy", "path": "/Users/me/.local/bin/agy"}
            ]
        }
    }"#;
    let stopped = parse_status_json(stopped_raw).unwrap();
    let stopped_runner = stopped.runner.expect("stopped runner present");
    assert!(!stopped_runner.running);
    assert!(stopped_runner.stale_lock);
    assert_eq!(stopped_runner.pid, None);
    assert_eq!(stopped_runner.detected_harnesses.len(), 1);
    assert_eq!(stopped_runner.detected_harnesses[0].name, "agy");

    let absent_raw = r#"{
        "running": false,
        "stale_lock": false,
        "workspaces": []
    }"#;
    let absent = parse_status_json(absent_raw).unwrap();
    assert!(absent.runner.is_none());
}

#[test]
fn build_runner_start_and_stop_args_and_detect_parser() {
    let start_args = build_runner_start_args(
        Some(" personal "),
        Some("claude"),
        Some(&["claude".to_owned(), " codex ".to_owned(), "".to_owned()]),
    );
    assert_eq!(
        start_args,
        vec![
            "--workspace",
            "personal",
            "runner",
            "up",
            "--json",
            "--harness",
            "claude",
            "--allow-harness",
            "claude,codex",
        ]
    );

    let minimal_start = build_runner_start_args(None, None, Some(&[]));
    assert_eq!(minimal_start, vec!["runner", "up", "--json"]);

    let stop_graceful = build_runner_stop_args(false);
    assert_eq!(stop_graceful, vec!["runner", "down", "--json"]);
    let stop_forced = build_runner_stop_args(true);
    assert_eq!(stop_forced, vec!["runner", "down", "--json", "--force"]);

    let detected = parse_runner_detect_json(
        r#"[{"name":"claude","path":"/usr/local/bin/claude"},{"name":"echo","path":"/bin/echo"}]"#,
    )
    .unwrap();
    assert_eq!(detected.len(), 2);
    assert_eq!(detected[0].name, "claude");
    assert_eq!(detected[1].name, "echo");
}

#[test]
fn parse_status_json_and_builders_support_runner_profile_and_config_cmd() {
    let raw = r#"{
        "running": true,
        "stale_lock": false,
        "default_workspace": "personal",
        "workspaces": [{"name": "personal", "default": true}],
        "runner": {
            "running": true,
            "stale_lock": false,
            "pid": 4302,
            "url": "http://127.0.0.1:18520",
            "workspace": "personal",
            "name": "MacBook Air",
            "hostname": "air.local",
            "default_harness": "claude",
            "allowed_harnesses": ["claude", "codex"],
            "default_model": "opus",
            "default_thinking": "high",
            "allowed_models": ["opus", "sonnet"],
            "labels": ["host:mac", "tier:deep"],
            "exclusive": true,
            "runner_id": "solo:air"
        }
    }"#;
    let parsed = parse_status_json(raw).unwrap();
    let runner = parsed.runner.expect("runner");
    assert_eq!(runner.name.as_deref(), Some("MacBook Air"));
    assert_eq!(runner.hostname.as_deref(), Some("air.local"));
    assert_eq!(runner.default_model.as_deref(), Some("opus"));
    assert_eq!(runner.default_thinking.as_deref(), Some("high"));
    assert_eq!(
        runner.allowed_models,
        Some(vec!["opus".to_owned(), "sonnet".to_owned()])
    );
    assert_eq!(runner.labels, vec!["host:mac", "tier:deep"]);
    assert!(runner.exclusive);

    let profile = RunnerProfileArgs {
        name: Some("MacBook Air".to_owned()),
        harness: Some("claude".to_owned()),
        allowed: Some(vec!["claude".to_owned(), "codex".to_owned()]),
        model: Some("opus".to_owned()),
        thinking: Some("high".to_owned()),
        labels: Some(vec!["host:mac".to_owned(), "tier:deep".to_owned()]),
        exclusive: Some(true),
        allowed_models: Some(vec!["*".to_owned()]),
    };
    assert_eq!(
        build_runner_config_args(&profile),
        vec![
            "runner",
            "config",
            "--json",
            "--name",
            "MacBook Air",
            "--harness",
            "claude",
            "--allow-harness",
            "claude,codex",
            "--model",
            "opus",
            "--thinking",
            "high",
            "--labels",
            "host:mac,tier:deep",
            "--exclusive",
            "--allow-model",
            "*",
        ]
    );

    let clearing = RunnerProfileArgs {
        name: Some(String::new()),
        model: Some(String::new()),
        thinking: Some(String::new()),
        labels: Some(Vec::new()),
        exclusive: Some(false),
        ..Default::default()
    };
    assert_eq!(
        build_runner_config_args(&clearing),
        vec![
            "runner",
            "config",
            "--json",
            "--name",
            "",
            "--model",
            "",
            "--thinking",
            "",
            "--labels",
            "",
            "--no-exclusive",
        ]
    );

    assert_eq!(
        build_runner_start_args_with_profile(Some("personal"), &profile),
        vec![
            "--workspace",
            "personal",
            "runner",
            "up",
            "--json",
            "--harness",
            "claude",
            "--allow-harness",
            "claude,codex",
            "--name",
            "MacBook Air",
            "--model",
            "opus",
            "--thinking",
            "high",
            "--labels",
            "host:mac,tier:deep",
            "--exclusive",
            "--allow-model",
            "*",
        ]
    );
}

#[test]
fn collect_runtime_details_reports_processes_databases_and_mcp_endpoints() {
    let dir = TempDir::new().unwrap();
    let data_dir = dir.path().join("escurel");
    let ws_dir = data_dir.join("workspaces").join("personal");
    std::fs::create_dir_all(&ws_dir).unwrap();

    let duckdb_path = ws_dir.join("escurel.duckdb");
    let wal_path = ws_dir.join("escurel.duckdb.wal");
    let ledger_path = ws_dir.join("runner-ledger.sqlite");
    let config_path = data_dir.join("config.toml");
    let server_log_path = data_dir.join("server.log");
    let runner_log_path = data_dir.join("runner.log");

    std::fs::write(&duckdb_path, vec![b'd'; 2048]).unwrap();
    std::fs::write(&wal_path, vec![b'w'; 512]).unwrap();
    std::fs::write(&ledger_path, vec![b'l'; 1024]).unwrap();
    std::fs::write(&config_path, "default_workspace = \"personal\"\n").unwrap();
    std::fs::write(&server_log_path, "server boot\n").unwrap();
    std::fs::write(&runner_log_path, "runner boot\n").unwrap();

    let server_lock = serde_json::json!({
        "pid": 4201,
        "url": "http://127.0.0.1:18420",
        "workspaces": ["personal"],
        "started_at": "2026-12-21T09:00:00Z"
    });
    std::fs::write(
        data_dir.join("server.lock"),
        serde_json::to_string(&server_lock).unwrap(),
    )
    .unwrap();

    let status = DaemonStatus {
        state: DaemonState::Running,
        running: true,
        stale_lock: false,
        listen_url: Some("http://127.0.0.1:18420".to_owned()),
        pid: Some(4201),
        active_workspace: Some("personal".to_owned()),
        retrieval_mode: Some("fts_only".to_owned()),
        sync_conflict_count: 0,
        sync_conflict_paths: Vec::new(),
        embedding_provider: Some("zero".to_owned()),
        version: Some("1.0.0".to_owned()),
        config_path: Some(config_path.to_string_lossy().into_owned()),
        data_dir: Some(data_dir.to_string_lossy().into_owned()),
        config_exists: true,
        initialized: true,
        workspaces: vec![WorkspaceSummary {
            name: "personal".to_owned(),
            is_default: true,
            sync_path: Some(
                dir.path()
                    .join("Escurel/personal")
                    .to_string_lossy()
                    .into_owned(),
            ),
            sync_kind: Some("local".to_owned()),
            pack: Some("personal-kb".to_owned()),
            db_exists: true,
            ready: Some(true),
            retrieval_mode: Some("fts_only".to_owned()),
            sync_conflict_count: 0,
            sync_conflict_paths: Vec::new(),
            ..Default::default()
        }],
        runner: Some(RunnerStatus {
            running: true,
            stale_lock: false,
            pid: Some(4302),
            url: Some("http://127.0.0.1:18520".to_owned()),
            workspace: Some("personal".to_owned()),
            default_harness: Some("claude".to_owned()),
            allowed_harnesses: vec!["claude".to_owned(), "codex".to_owned()],
            runner_id: Some("solo:dev".to_owned()),
            started_at: Some("2026-12-21T09:05:00Z".to_owned()),
            log_file: Some(runner_log_path.to_string_lossy().into_owned()),
            ledger_path: Some(ledger_path.to_string_lossy().into_owned()),
            detected_harnesses: Vec::new(),
            macos_session: None,
            session_warning: None,
            ..Default::default()
        }),
    };

    let server_bin = dir.path().join("escurel");
    let runner_bin = dir.path().join("escurel-runner");
    let details = collect_runtime_details(
        &data_dir,
        Some(&status),
        None,
        Some(&server_bin),
        Some(&runner_bin),
    );

    assert_eq!(details.workspace.as_deref(), Some("personal"));
    assert_eq!(details.processes.len(), 2);

    let srv = &details.processes[0];
    assert_eq!(srv.name, "escurel-server");
    assert!(srv.running);
    assert_eq!(srv.pid, Some(4201));
    assert_eq!(srv.url.as_deref(), Some("http://127.0.0.1:18420"));
    assert_eq!(srv.embedding_provider.as_deref(), Some("zero"));
    assert_eq!(
        srv.binary_path.as_deref(),
        Some(server_bin.to_string_lossy().as_ref())
    );

    let run = &details.processes[1];
    assert_eq!(run.name, "escurel-runner");
    assert!(run.running);
    assert_eq!(run.pid, Some(4302));
    assert_eq!(run.url.as_deref(), Some("http://127.0.0.1:18520"));
    assert_eq!(run.default_harness.as_deref(), Some("claude"));
    assert_eq!(run.allowed_harnesses, vec!["claude", "codex"]);
    assert_eq!(
        run.binary_path.as_deref(),
        Some(runner_bin.to_string_lossy().as_ref())
    );

    let find_db = |expected_path: &Path| {
        details
            .databases
            .iter()
            .find(|d| d.path == expected_path.to_string_lossy())
            .unwrap_or_else(|| panic!("missing database entry for {}", expected_path.display()))
    };
    let db = find_db(&duckdb_path);
    assert!(db.exists);
    assert_eq!(db.bytes, 2048);
    let wal = find_db(&wal_path);
    assert!(wal.exists);
    assert_eq!(wal.bytes, 512);
    let ledger = find_db(&ledger_path);
    assert!(ledger.exists);
    assert_eq!(ledger.bytes, 1024);
    let cfg = find_db(&config_path);
    assert!(cfg.exists);
    assert_eq!(cfg.bytes, "default_workspace = \"personal\"\n".len() as u64);
    let srv_log = find_db(&server_log_path);
    assert!(srv_log.exists);
    assert_eq!(srv_log.bytes, "server boot\n".len() as u64);
    let run_log = find_db(&runner_log_path);
    assert!(run_log.exists);
    assert_eq!(run_log.bytes, "runner boot\n".len() as u64);

    let urls: Vec<&str> = details
        .mcp_endpoints
        .iter()
        .map(|e| e.url.as_str())
        .collect();
    assert!(
        urls.contains(&"http://127.0.0.1:18420/w/personal/mcp"),
        "missing workspace MCP endpoint: {urls:?}"
    );
    assert!(
        urls.contains(&"http://127.0.0.1:18420/w/personal/mcp?profile=personal"),
        "missing personal profile MCP endpoint: {urls:?}"
    );
}

#[test]
fn read_log_tail_strips_ansi_caps_lines_and_redacts_secrets() {
    let dir = TempDir::new().unwrap();
    let data_dir = dir.path().join("escurel");
    std::fs::create_dir_all(&data_dir).unwrap();

    let local_secret = "super-secret-local-bearer-token-998877";
    std::fs::write(data_dir.join("token"), format!("{local_secret}\n")).unwrap();

    let log_lines = [
        "\x1b[32mINFO\x1b[0m line-1 old entry",
        "\x1b[33mWARN\x1b[0m line-2 older entry",
        "\x1b[1;31mERROR\x1b[0m line-3 auth=Bearer eyJhbGciOiJIUzI1NiJ9.secret.sig",
        &format!(
            "\x1b[36mDEBUG\x1b[0m line-4 gemini=AIzaSyDummySecretKey1234567890 openai=sk-proj-abc123456789 openrouter=sk-or-v1-xyz987654321 tok={local_secret}"
        ),
        "INFO line-5 plain newest line",
    ];
    std::fs::write(data_dir.join("server.log"), log_lines.join("\n")).unwrap();

    let resp = read_plain_log_tail(&data_dir, None, "server", Some(3)).unwrap();
    assert_eq!(resp.kind, "server");
    assert!(resp.exists);
    assert!(resp.truncated);
    assert_eq!(resp.total_lines_returned, 3);
    assert!(
        !resp.content.contains("\x1b["),
        "ANSI leaked: {:?}",
        resp.content
    );
    assert!(
        !resp.content.contains("line-1"),
        "line cap failed: {:?}",
        resp.content
    );
    assert!(
        !resp.content.contains("line-2"),
        "line cap failed: {:?}",
        resp.content
    );
    assert!(resp.content.contains("line-3"));
    assert!(resp.content.contains("line-4"));
    assert!(resp.content.contains("line-5"));
    assert!(!resp.content.contains("eyJhbGciOiJIUzI1NiJ9.secret.sig"));
    assert!(!resp.content.contains("AIzaSyDummySecretKey1234567890"));
    assert!(!resp.content.contains("sk-proj-abc123456789"));
    assert!(!resp.content.contains("sk-or-v1-xyz987654321"));
    assert!(!resp.content.contains(local_secret));
    assert!(resp.content.contains("[REDACTED]"));
}

#[test]
fn read_log_tail_rejects_unknown_log_kind() {
    let dir = TempDir::new().unwrap();
    let data_dir = dir.path().join("escurel");
    std::fs::create_dir_all(&data_dir).unwrap();
    std::fs::write(data_dir.join("token"), "secret").unwrap();

    for bad in ["../token", "", "etc", "server.log", "/etc/passwd", "Server"] {
        let err = read_plain_log_tail(&data_dir, None, bad, Some(50));
        assert!(err.is_err(), "expected Err for log kind {bad:?}");
    }
}
