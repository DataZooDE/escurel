use std::io::{Read as _, Write as _};
use std::time::Duration;

use serde_json::Value;
use tempfile::TempDir;

use super::*;

#[test]
fn validate_workspace_name_accepts_safe_and_rejects_traversal() {
    assert!(validate_workspace_name("personal").is_ok());
    assert!(validate_workspace_name("acme-team").is_ok());
    assert!(validate_workspace_name("ws_1").is_ok());

    for bad in [
        "", " ", "../etc", "foo/bar", "..", "a\\b", "ws?x=1", "a%2fb",
    ] {
        assert!(
            validate_workspace_name(bad).is_err(),
            "expected workspace {bad:?} to be rejected"
        );
    }
}

#[test]
fn call_local_mcp_rejects_non_loopback_and_non_http_urls() {
    let dir = TempDir::new().unwrap();
    let token_path = dir.path().join("token");
    write_test_token_0600(&token_path, "super-secret-token-xyz\n");

    for bad_url in [
        "https://evil.example.com",
        "http://evil.example.com:8080",
        "http://10.0.0.1:8080",
        "http://localhost@evil.example.com:8080",
    ] {
        write_test_server_lock(dir.path(), bad_url);
        let err = call_local_mcp(
            dir.path(),
            Some(&token_path),
            Some("personal"),
            "tools/list",
            None,
        )
        .expect_err("expected non-loopback URL to be rejected");
        assert!(
            !err.message.contains("super-secret-token-xyz"),
            "error leaked bearer token: {err}"
        );
    }
}

#[test]
fn call_local_mcp_roundtrips_json_with_bearer_token_and_unpacks_result() {
    let dir = TempDir::new().unwrap();
    let token = "tok_test_991122334455";
    let token_path = dir.path().join("token");
    write_test_token_0600(&token_path, &format!("{token}\n"));

    let rpc_resp = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "result": {
            "structuredContent": { "skills": [{ "id": "vendor" }] }
        }
    });
    let resp_body = serde_json::to_string(&rpc_resp).unwrap();
    let raw_resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        resp_body.len(),
        resp_body
    );
    let (url, rx, handle) = spawn_mock_mcp_server(raw_resp.into_bytes());
    write_test_server_lock(dir.path(), &url);

    let result = call_local_mcp(
        dir.path(),
        Some(&token_path),
        Some("personal"),
        "tools/call",
        Some(serde_json::json!({ "name": "list_skills", "arguments": {} })),
    )
    .expect("mcp roundtrip succeeds");

    handle.join().unwrap();
    let req = rx.recv().unwrap();
    assert!(
        req.starts_with("POST /w/personal/mcp HTTP/1.1\r\n"),
        "unexpected request line: {req}"
    );
    assert!(
        req.to_ascii_lowercase()
            .contains(&format!("authorization: bearer {token}")),
        "missing bearer header in request: {req}"
    );
    assert!(
        req.contains("\"method\":\"tools/call\""),
        "missing jsonrpc method: {req}"
    );
    assert_eq!(
        result,
        serde_json::json!({ "structuredContent": { "skills": [{ "id": "vendor" }] } })
    );
}

#[test]
fn call_local_mcp_handles_none_workspace_and_chunked_sse_response() {
    let dir = TempDir::new().unwrap();
    let token = "tok_sse_778899";
    let token_path = dir.path().join("token");
    write_test_token_0600(&token_path, token);

    let sse_event = "event: message\r\ndata: {\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{\"tools\":[{\"name\":\"whoami\"}]}}\r\n\r\n";
    let chunk = format!("{:x}\r\n{}\r\n0\r\n\r\n", sse_event.len(), sse_event);
    let raw_resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n{chunk}"
    );
    let (url, rx, handle) = spawn_mock_mcp_server(raw_resp.into_bytes());
    write_test_server_lock(dir.path(), &url);

    let result = call_local_mcp(dir.path(), Some(&token_path), None, "tools/list", None)
        .expect("chunked SSE roundtrip succeeds");

    handle.join().unwrap();
    let req = rx.recv().unwrap();
    assert!(
        req.starts_with("POST /mcp HTTP/1.1\r\n"),
        "expected /mcp path when workspace is None: {req}"
    );
    assert_eq!(
        result,
        serde_json::json!({ "tools": [{ "name": "whoami" }] })
    );
}

#[test]
fn call_local_mcp_propagates_errors_and_redacts_bearer_token() {
    let dir = TempDir::new().unwrap();
    let token = "tok_secret_redact_me";
    let token_path = dir.path().join("token");
    write_test_token_0600(&token_path, token);

    // JSON-RPC error echoing the token
    let rpc_err = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "error": {
            "code": -32001,
            "message": format!("bad token {token}")
        }
    });
    let err_body = serde_json::to_string(&rpc_err).unwrap();
    let raw_resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        err_body.len(),
        err_body
    );
    let (url, _rx, handle) = spawn_mock_mcp_server(raw_resp.into_bytes());
    write_test_server_lock(dir.path(), &url);

    let err = call_local_mcp(
        dir.path(),
        Some(&token_path),
        Some("acme-team"),
        "tools/list",
        None,
    )
    .expect_err("expected json-rpc error");
    handle.join().unwrap();
    assert!(err.message.contains("-32001"), "missing error code: {err}");
    assert!(
        !err.message.contains(token),
        "token leaked in json-rpc error: {err}"
    );

    // HTTP 401 echoing the token
    let http_err_body = format!("unauthorized: {token}");
    let raw_401 = format!(
        "HTTP/1.1 401 Unauthorized\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        http_err_body.len(),
        http_err_body
    );
    let (url2, _rx2, handle2) = spawn_mock_mcp_server(raw_401.into_bytes());
    write_test_server_lock(dir.path(), &url2);

    let err2 = call_local_mcp(
        dir.path(),
        Some(&token_path),
        Some("acme-team"),
        "tools/list",
        None,
    )
    .expect_err("expected http 401 error");
    handle2.join().unwrap();
    assert!(err2.message.contains("401"), "missing status code: {err2}");
    assert!(
        !err2.message.contains(token),
        "token leaked in http error: {err2}"
    );
}

// --- Phase 2B: Remote gateways & unified MCP routing (RED tests) ---

#[test]
fn validate_remote_gateway_url_accepts_https_and_loopback_http_only() {
    assert!(validate_remote_gateway_url("https://escurel.team.internal").is_ok());
    assert!(validate_remote_gateway_url("https://escurel.team.internal:8443/api").is_ok());
    assert!(validate_remote_gateway_url("http://127.0.0.1:18420").is_ok());
    assert!(validate_remote_gateway_url("http://localhost:8080").is_ok());
    assert!(validate_remote_gateway_url("http://[::1]:18420").is_ok());

    for bad in [
        "",
        "   ",
        "http://evil.example.com",
        "http://10.0.0.5:8080",
        "https://user@escurel.team.internal",
        "https://user:pass@escurel.team.internal",
        "http://localhost@evil.example.com:8080",
        "https://escurel.team.internal/has space",
        "https://escurel.team.internal/\nbad",
        "ftp://escurel.team.internal",
        "escurel.team.internal",
        "https://escurel.team.internal?x=1",
        "https://escurel.team.internal#frag",
    ] {
        assert!(
            validate_remote_gateway_url(bad).is_err(),
            "expected remote URL {bad:?} to be rejected"
        );
    }
}

#[test]
fn remote_gateway_config_saves_loads_0600_and_hides_token_in_metadata() {
    let dir = TempDir::new().unwrap();
    let data_dir = dir.path().join("app-data");
    let token_file = dir.path().join("team.token");
    write_test_token_0600(&token_file, "tok_team_secret_never_expose\n");

    // Initially empty config.
    let empty = load_remote_gateways(&data_dir).unwrap();
    assert!(empty.is_empty());

    let profile = RemoteGatewayProfile {
        name: "acme-org".to_owned(),
        url: "https://escurel.team.internal".to_owned(),
        workspace: Some("ops".to_owned()),
        token_file: Some(token_file.to_string_lossy().into_owned()),
    };
    let saved = upsert_remote_gateway(&data_dir, profile).expect("save remote gateway");
    assert_eq!(saved.len(), 1);
    assert_eq!(saved[0].name, "acme-org");

    let cfg_path = remote_gateways_config_path(&data_dir);
    assert!(cfg_path.is_file());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&cfg_path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600, "remote_gateways.json must be 0600");
    }

    // Raw file must NOT contain the token string.
    let raw_json = std::fs::read_to_string(&cfg_path).unwrap();
    assert!(!raw_json.contains("tok_team_secret_never_expose"));

    // Metadata conversion MUST NOT contain token_file contents or path secret.
    let meta = saved[0].to_metadata();
    let meta_json = serde_json::to_string(&meta).unwrap();
    assert_eq!(meta.name, "acme-org");
    assert_eq!(meta.url, "https://escurel.team.internal");
    assert_eq!(meta.workspace.as_deref(), Some("ops"));
    assert!(meta.has_token_file);
    assert!(!meta_json.contains("tok_team_secret_never_expose"));
    assert!(!meta_json.contains("\"token_file\""));
    assert!(!meta_json.contains("team.token"));

    // Round-trip reload & remove.
    let loaded = load_remote_gateways(&data_dir).unwrap();
    assert_eq!(loaded, saved);
    let after_remove = remove_remote_gateway(&data_dir, "acme-org").unwrap();
    assert!(after_remove.is_empty());
    assert!(load_remote_gateways(&data_dir).unwrap().is_empty());

    // Rejects invalid URL or name.
    assert!(
        upsert_remote_gateway(
            &data_dir,
            RemoteGatewayProfile {
                name: "bad-http".to_owned(),
                url: "http://evil.example.com".to_owned(),
                workspace: None,
                token_file: None,
            },
        )
        .is_err()
    );
    assert!(
        upsert_remote_gateway(
            &data_dir,
            RemoteGatewayProfile {
                name: "../bad".to_owned(),
                url: "https://escurel.team.internal".to_owned(),
                workspace: None,
                token_file: None,
            },
        )
        .is_err()
    );
}

#[test]
fn call_mcp_for_target_routes_remote_loopback_with_bearer_and_redacts_errors() {
    let dir = TempDir::new().unwrap();
    let data_dir = dir.path().join("app-data");
    let token = "tok_remote_loopback_445566";
    let token_file = dir.path().join("remote.token");
    write_test_token_0600(&token_file, &format!("{token}\n"));

    // 1. /w/<ws>/mcp roundtrip
    let rpc_resp = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "result": {
            "structuredContent": { "subject": "admin@team", "is_admin": true }
        }
    });
    let resp_body = serde_json::to_string(&rpc_resp).unwrap();
    let raw_resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        resp_body.len(),
        resp_body
    );
    let (url, rx, handle) = spawn_mock_mcp_server(raw_resp.into_bytes());
    let remote_target = GatewayTarget::Remote(RemoteGatewayProfile {
        name: "team-dev".to_owned(),
        url: url.clone(),
        workspace: Some("ops".to_owned()),
        token_file: Some(token_file.to_string_lossy().into_owned()),
    });

    let result = call_mcp_for_target(
        &data_dir,
        None,
        &remote_target,
        None,
        "tools/call",
        Some(serde_json::json!({ "name": "whoami", "arguments": {} })),
    )
    .expect("remote loopback mcp succeeds");
    handle.join().unwrap();

    let req = rx.recv().unwrap();
    assert!(
        req.starts_with("POST /w/ops/mcp HTTP/1.1\r\n"),
        "unexpected path in request: {req}"
    );
    assert!(
        req.to_ascii_lowercase()
            .contains(&format!("authorization: bearer {token}")),
        "missing bearer header in request: {req}"
    );
    assert_eq!(
        result,
        serde_json::json!({ "structuredContent": { "subject": "admin@team", "is_admin": true } })
    );

    // 2. Fallback to /mcp when no workspace is specified on profile or call
    let raw_resp2 = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        resp_body.len(),
        resp_body
    );
    let (url2, rx2, handle2) = spawn_mock_mcp_server(raw_resp2.into_bytes());
    let root_target = GatewayTarget::Remote(RemoteGatewayProfile {
        name: "team-root".to_owned(),
        url: url2,
        workspace: None,
        token_file: Some(token_file.to_string_lossy().into_owned()),
    });
    call_mcp_for_target(&data_dir, None, &root_target, None, "tools/list", None)
        .expect("remote /mcp succeeds");
    handle2.join().unwrap();
    let req2 = rx2.recv().unwrap();
    assert!(
        req2.starts_with("POST /mcp HTTP/1.1\r\n"),
        "expected /mcp path: {req2}"
    );

    // 3. Redacts bearer token on remote HTTP error
    let err_body = format!("denied for {token}");
    let raw_err = format!(
        "HTTP/1.1 403 Forbidden\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        err_body.len(),
        err_body
    );
    let (url3, _rx3, handle3) = spawn_mock_mcp_server(raw_err.into_bytes());
    let err_target = GatewayTarget::Remote(RemoteGatewayProfile {
        name: "team-err".to_owned(),
        url: url3,
        workspace: Some("ops".to_owned()),
        token_file: Some(token_file.to_string_lossy().into_owned()),
    });
    let err = call_mcp_for_target(&data_dir, None, &err_target, None, "tools/list", None)
        .expect_err("expected 403 error");
    handle3.join().unwrap();
    assert!(err.message.contains("403"));
    assert!(
        !err.message.contains(token),
        "token leaked in remote error: {err}"
    );
}

#[test]
fn compute_live_digest_changes_on_event_or_draft_updates_and_ignores_errors() {
    let e1 = serde_json::json!({ "events": [{ "event_id": "evt-1", "status": "running" }] });
    let e2 = serde_json::json!({ "events": [{ "event_id": "evt-1", "status": "succeeded" }] });
    let d1 = serde_json::json!({ "drafts": [{ "id": "drf-1" }] });
    let d2 = serde_json::json!({ "drafts": [{ "id": "drf-1" }, { "id": "drf-2" }] });

    let a = compute_live_digest(Some(&e1), Some(&d1));
    let b = compute_live_digest(Some(&e1), Some(&d1));
    let c = compute_live_digest(Some(&e2), Some(&d1));
    let d = compute_live_digest(Some(&e1), Some(&d2));

    assert_eq!(a, b);
    assert_ne!(a, c);
    assert_ne!(a, d);
    assert_eq!(compute_live_digest(None, None), None);
}

#[test]
fn resolve_target_id_supports_local_and_remote_profiles() {
    let profiles = vec![RemoteGatewayProfile {
        name: "acme".to_owned(),
        url: "https://escurel.team.internal".to_owned(),
        workspace: Some("ops".to_owned()),
        token_file: None,
    }];
    assert_eq!(
        resolve_gateway_target("local", &profiles).unwrap(),
        GatewayTarget::Local
    );
    assert_eq!(
        resolve_gateway_target("remote:acme", &profiles).unwrap(),
        GatewayTarget::Remote(profiles[0].clone())
    );
    assert_eq!(
        resolve_gateway_target("acme", &profiles).unwrap(),
        GatewayTarget::Remote(profiles[0].clone())
    );
    assert!(resolve_gateway_target("remote:missing", &profiles).is_err());
}

#[test]
fn normalize_remote_mcp_url_avoids_double_mcp_suffix_and_uses_pure_rust_http_client() {
    let (base1, suf1) = normalize_remote_base_and_suffix("https://team.example/mcp", None).unwrap();
    assert_eq!(format!("{base1}{suf1}"), "https://team.example/mcp");

    let (base2, suf2) =
        normalize_remote_base_and_suffix("https://team.example/mcp", Some("ops")).unwrap();
    assert_eq!(format!("{base2}{suf2}"), "https://team.example/w/ops/mcp");

    let (base3, suf3) =
        normalize_remote_base_and_suffix("https://team.example/api", Some("ops")).unwrap();
    assert_eq!(
        format!("{base3}{suf3}"),
        "https://team.example/api/w/ops/mcp"
    );

    // Loopback round-trip through pure-Rust EscurelHttpClient preserves bearer and code.
    let dir = TempDir::new().unwrap();
    let data_dir = dir.path().join("app-data");
    let rpc_resp = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "result": { "tools": [] }
    });
    let resp_body = serde_json::to_string(&rpc_resp).unwrap();
    let raw_resp = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        resp_body.len(),
        resp_body
    );
    let (url, rx, handle) = spawn_mock_mcp_server(raw_resp.into_bytes());
    send_http_mcp_post(
        &url,
        Some("ops"),
        Some("tok_pure_rust"),
        &serde_json::json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} }),
    )
    .expect("pure-Rust HTTP MCP call succeeds");
    handle.join().unwrap();
    let req = rx.recv().unwrap();
    assert!(
        req.starts_with("POST /w/ops/mcp HTTP/1.1\r\n"),
        "got: {req}"
    );
    assert!(
        req.to_ascii_lowercase()
            .contains("authorization: bearer tok_pure_rust")
    );

    // Trailing /mcp on profile URL must NOT send /mcp/mcp.
    let resp_body2 = serde_json::to_string(&rpc_resp).unwrap();
    let raw_resp2 = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        resp_body2.len(),
        resp_body2
    );
    let (url2, rx2, handle2) = spawn_mock_mcp_server(raw_resp2.into_bytes());
    let target = GatewayTarget::Remote(RemoteGatewayProfile {
        name: "trailing-mcp".to_owned(),
        url: format!("{url2}/mcp"),
        workspace: None,
        token_file: None,
    });
    call_mcp_for_target(&data_dir, None, &target, None, "tools/list", None)
        .expect("trailing /mcp roundtrip succeeds");
    handle2.join().unwrap();
    let req2 = rx2.recv().unwrap();
    assert!(
        req2.starts_with("POST /mcp HTTP/1.1\r\n"),
        "double /mcp appended: {req2}"
    );

    // Error code and token redaction survive HttpMcpError -> McpCallError conversion.
    let err_rpc = serde_json::json!({
        "jsonrpc": "2.0",
        "id": 1,
        "error": {
            "code": -32001,
            "message": "bad secret tok_redact_me",
            "data": { "code": "transcript_absent" }
        }
    });
    let err_body = serde_json::to_string(&err_rpc).unwrap();
    let raw_err = format!(
        "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
        err_body.len(),
        err_body
    );
    let (url3, _rx3, handle3) = spawn_mock_mcp_server(raw_err.into_bytes());
    let err = send_http_mcp_post(
        &url3,
        None,
        Some("tok_redact_me"),
        &serde_json::json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list", "params": {} }),
    )
    .expect_err("expected RPC error");
    handle3.join().unwrap();
    assert_eq!(err.code.as_deref(), Some("transcript_absent"));
    assert!(!err.message.contains("tok_redact_me"));
    assert!(err.message.contains("[REDACTED]"));
}

#[test]
fn poll_live_digest_sends_label_skill_escurel_run_selector() {
    let dir = TempDir::new().unwrap();
    let data_dir = dir.path().join("app-data");
    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = std::sync::mpsc::channel::<String>();

    let handle = std::thread::spawn(move || {
        for _ in 0..3 {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut buf = vec![0u8; 8192];
            let n = stream.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]).into_owned();
            tx.send(req).unwrap();
            let body = r#"{"jsonrpc":"2.0","id":1,"result":{"events":[],"drafts":[]}}"#;
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        }
    });

    let target = GatewayTarget::Remote(RemoteGatewayProfile {
        name: "poll-test".to_owned(),
        url: format!("http://{addr}"),
        workspace: None,
        token_file: None,
    });
    let digest = poll_live_digest_for_target(&data_dir, None, &target, None);
    handle.join().unwrap();
    assert!(digest.is_some());

    let events_req = rx.recv().unwrap();
    let body_str = events_req.split("\r\n\r\n").nth(1).unwrap_or("");
    let parsed: Value = serde_json::from_str(body_str).unwrap();
    assert_eq!(parsed["params"]["name"], "list_events");
    assert_eq!(parsed["params"]["arguments"]["label_skill"], "escurel:run");
    assert_eq!(parsed["params"]["arguments"]["newest_first"], true);
    assert_eq!(parsed["params"]["arguments"]["limit"], 10);
}

#[test]
fn poll_live_digest_includes_list_inbox_and_changes_on_new_inbox_item() {
    let dir = TempDir::new().unwrap();
    let data_dir = dir.path().join("app-data");
    let events = serde_json::json!({"events": []});
    let drafts = serde_json::json!({"drafts": []});
    let inbox_empty = serde_json::json!({"events": []});
    let inbox_one = serde_json::json!({"events": [{"event_id": "evt_inbox_1"}]});

    let d0 = compute_live_digest_with_inbox(Some(&events), Some(&drafts), Some(&inbox_empty));
    let d1 = compute_live_digest_with_inbox(Some(&events), Some(&drafts), Some(&inbox_one));
    assert!(d0.is_some());
    assert_ne!(d0, d1, "digest must change when an inbox item arrives");

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = std::sync::mpsc::channel::<String>();

    let handle = std::thread::spawn(move || {
        for idx in 0..3 {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut buf = vec![0u8; 8192];
            let n = stream.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]).into_owned();
            tx.send(req).unwrap();
            let body = if idx == 2 {
                r#"{"jsonrpc":"2.0","id":1,"result":{"events":[{"event_id":"evt_inbox_1"}]}}"#
            } else {
                r#"{"jsonrpc":"2.0","id":1,"result":{"events":[],"drafts":[]}}"#
            };
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(resp.as_bytes());
            let _ = stream.flush();
        }
    });

    let target = GatewayTarget::Remote(RemoteGatewayProfile {
        name: "poll-inbox-test".to_owned(),
        url: format!("http://{addr}"),
        workspace: None,
        token_file: None,
    });
    let digest = poll_live_digest_for_target(&data_dir, None, &target, None);
    handle.join().unwrap();
    assert!(digest.is_some());

    let mut names = Vec::new();
    for _ in 0..3 {
        let req = rx.recv().unwrap();
        let body_str = req.split("\r\n\r\n").nth(1).unwrap_or("");
        let parsed: Value = serde_json::from_str(body_str).unwrap();
        let tool = parsed["params"]["name"].as_str().unwrap_or("").to_owned();
        if tool == "list_inbox" {
            assert_eq!(parsed["params"]["arguments"]["limit"], 10);
        }
        names.push(tool);
    }
    assert_eq!(names, vec!["list_events", "list_drafts", "list_inbox"]);
}

// --- MCP error codes (UI-11) ---

#[test]
fn mcp_error_keeps_the_structured_code() {
    let body = r#"{"jsonrpc":"2.0","id":1,"error":{"code":-32000,"message":"no transcript for tok-1","data":{"code":"transcript_absent"}}}"#;
    let err = parse_mcp_http_response(200, "application/json", body, Some("tok-1")).unwrap_err();
    assert_eq!(err.code.as_deref(), Some("transcript_absent"));
    assert!(!err.message.contains("tok-1"));
    assert_eq!(
        serde_json::to_value(&err).unwrap()["code"],
        "transcript_absent"
    );
}

#[test]
fn ensure_fresh_remote_token_typed_preserves_concurrent_profile_and_types_401() {
    let tmp = tempfile::TempDir::new().unwrap();
    let data_dir = tmp.path().to_path_buf();
    let tok_file = data_dir.join("mac.tok");
    std::fs::write(&tok_file, "old-tok").unwrap();

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let dd_srv = data_dir.clone();
    let srv = std::thread::spawn(move || {
        use std::io::{Read as _, Write as _};
        // First request: add a concurrent profile while refresh is in flight, then reply 200 OK.
        let (mut s1, _) = listener.accept().unwrap();
        let mut buf = [0u8; 4096];
        let _ = s1.read(&mut buf);
        upsert_remote_gateway(
            &dd_srv,
            RemoteGatewayProfile {
                name: "other-laptop".to_owned(),
                url: "https://other.ts.net".to_owned(),
                workspace: Some("work".to_owned()),
                token_file: None,
            },
        )
        .unwrap();
        let body = serde_json::json!({
            "id": "dev-r1",
            "label": "Phone",
            "workspace": "personal",
            "role": "device",
            "expires_at_unix": 4_102_444_800u64,
            "token": "new-tok",
            "refresh_supported": true
        })
        .to_string();
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = s1.write_all(resp.as_bytes());

        // Second request: definitive 401 rejection.
        let (mut s2, _) = listener.accept().unwrap();
        let _ = s2.read(&mut buf);
        let r401 = "{\"error\":\"unauthorized\",\"message\":\"revoked\"}";
        let resp2 = format!(
            "HTTP/1.1 401 Unauthorized\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{r401}",
            r401.len()
        );
        let _ = s2.write_all(resp2.as_bytes());
    });

    let store = crate::profiles::ProfileStore::new(data_dir.clone());
    store
        .upsert(crate::profiles::ProfileRecord {
            name: "mac".to_owned(),
            url: format!("http://{addr}"),
            workspace: Some("personal".to_owned()),
            token_file: Some(tok_file.to_string_lossy().into_owned()),
            label: Some("Mac".to_owned()),
            token_id: Some("dev-r1".to_owned()),
            owner_node: Some("node-1".to_owned()),
            owner_signing_pubkey_b64: Some("pub".to_owned()),
            hpke_public_key_b64: None,
            hpke_thumbprint: None,
            expires_at_unix: Some(1),
            refresh_supported: true,
        })
        .unwrap();

    let fresh =
        ensure_fresh_remote_token_typed(&data_dir, "mac", Some("personal"), None, true).unwrap();
    assert_eq!(fresh.as_deref(), Some("new-tok"));
    let profiles = load_remote_gateways(&data_dir).unwrap();
    assert!(
        profiles.iter().any(|p| p.name == "other-laptop"),
        "concurrently added profile must NOT be clobbered by token refresh"
    );

    let err =
        ensure_fresh_remote_token_typed(&data_dir, "mac", Some("personal"), Some("new-tok"), true)
            .unwrap_err();
    assert!(matches!(err, RefreshError::Rejected(401, _)));
    srv.join().unwrap();
}

#[test]
fn stale_refresh_does_not_overwrite_repaired_profile_with_new_token_id() {
    let tmp = tempfile::TempDir::new().unwrap();
    let data_dir = tmp.path().to_path_buf();
    let tok_file = data_dir.join("mac.tok");
    std::fs::write(&tok_file, "old-tok").unwrap();

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let dd_srv = data_dir.clone();
    let tf_srv = tok_file.clone();
    let srv = std::thread::spawn(move || {
        use std::io::{Read as _, Write as _};
        let (mut s1, _) = listener.accept().unwrap();
        let mut buf = [0u8; 4096];
        let _ = s1.read(&mut buf);
        // Simulate concurrent re-pairing to the SAME profile name with a new token_id & token!
        let store_lock = crate::profiles::profile_store_lock(&dd_srv);
        {
            let _g = store_lock.lock().unwrap();
            crate::outbox::write_atomic_0600(&tf_srv, b"new-paired-tok").unwrap();
            let store = crate::profiles::ProfileStore::new(dd_srv.clone());
            store
                .upsert(crate::profiles::ProfileRecord {
                    name: "mac".to_owned(),
                    url: format!("http://{addr}"),
                    workspace: Some("personal".to_owned()),
                    token_file: Some(tf_srv.to_string_lossy().into_owned()),
                    label: Some("Mac".to_owned()),
                    token_id: Some("dev-new".to_owned()),
                    owner_node: Some("node-2".to_owned()),
                    owner_signing_pubkey_b64: Some("pub-new".to_owned()),
                    hpke_public_key_b64: None,
                    hpke_thumbprint: None,
                    expires_at_unix: Some(4_102_444_999),
                    refresh_supported: true,
                })
                .unwrap();
        }
        let body = serde_json::json!({
            "id": "dev-old",
            "label": "Phone",
            "workspace": "personal",
            "role": "device",
            "expires_at_unix": 4_102_444_111u64,
            "token": "stale-refreshed-tok",
            "refresh_supported": true
        })
        .to_string();
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = s1.write_all(resp.as_bytes());
    });

    let store = crate::profiles::ProfileStore::new(data_dir.clone());
    store
        .upsert(crate::profiles::ProfileRecord {
            name: "mac".to_owned(),
            url: format!("http://{addr}"),
            workspace: Some("personal".to_owned()),
            token_file: Some(tok_file.to_string_lossy().into_owned()),
            label: Some("Mac".to_owned()),
            token_id: Some("dev-old".to_owned()),
            owner_node: Some("node-1".to_owned()),
            owner_signing_pubkey_b64: Some("pub-old".to_owned()),
            hpke_public_key_b64: None,
            hpke_thumbprint: None,
            expires_at_unix: Some(1),
            refresh_supported: true,
        })
        .unwrap();

    let res =
        ensure_fresh_remote_token_typed(&data_dir, "mac", Some("personal"), None, true).unwrap();
    assert_eq!(res, None, "stale refresh must discard itself after re-pair");
    assert_eq!(
        std::fs::read_to_string(&tok_file).unwrap().trim(),
        "new-paired-tok",
        "new paired token file must NOT be overwritten by stale refresh"
    );
    let reloaded = store.load().unwrap();
    let rec = reloaded.iter().find(|p| p.name == "mac").unwrap();
    assert_eq!(rec.token_id.as_deref(), Some("dev-new"));
    assert_eq!(rec.expires_at_unix, Some(4_102_444_999));
    srv.join().unwrap();
}

#[test]
fn mcp_403_and_profile_removal_wipe_cache() {
    let tmp = tempfile::TempDir::new().unwrap();
    let data_dir = tmp.path().to_path_buf();
    let tok_file = data_dir.join("mac.tok");
    std::fs::write(&tok_file, "tok-403").unwrap();

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let srv = std::thread::spawn(move || {
        use std::io::{Read as _, Write as _};
        let (mut s, _) = listener.accept().unwrap();
        let mut buf = [0u8; 4096];
        let _ = s.read(&mut buf);
        let body = "{\"error\":\"tenant_suspended\",\"message\":\"suspended\"}";
        let resp = format!(
            "HTTP/1.1 403 Forbidden\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        let _ = s.write_all(resp.as_bytes());
    });

    let cache = crate::read_cache::EncryptedReadCache::open(data_dir.clone()).unwrap();
    cache
        .put(
            "personal",
            "remote:mac#deadbeef0000",
            "delta:inbox",
            serde_json::json!([{ "event_id": "evt-priv" }]),
            1,
            1,
            None,
        )
        .unwrap();
    let prof = RemoteGatewayProfile {
        name: "mac".to_owned(),
        url: format!("http://{addr}"),
        workspace: Some("personal".to_owned()),
        token_file: Some(tok_file.to_string_lossy().into_owned()),
    };
    let err = call_mcp_for_target(
        &data_dir,
        None,
        &GatewayTarget::Remote(prof),
        Some("personal"),
        "tools/list",
        None,
    )
    .unwrap_err();
    assert_eq!(err.status, Some(403));
    assert!(
        cache
            .get_latest_offline("personal", "remote:mac#deadbeef0000", "delta:inbox")
            .is_none(),
        "structured 403 from remote MCP must wipe cache immediately"
    );
    srv.join().unwrap();

    // Profile removal also wipes gateway cache.
    cache
        .put(
            "personal",
            "remote:other#111122223333",
            "delta:inbox",
            serde_json::json!([{ "event_id": "evt-other" }]),
            1,
            1,
            None,
        )
        .unwrap();
    upsert_remote_gateway(
        &data_dir,
        RemoteGatewayProfile {
            name: "other".to_owned(),
            url: "https://other.ts.net".to_owned(),
            workspace: Some("personal".to_owned()),
            token_file: None,
        },
    )
    .unwrap();
    remove_remote_gateway(&data_dir, "other").unwrap();
    assert!(
        cache
            .get_latest_offline("personal", "remote:other#111122223333", "delta:inbox")
            .is_none(),
        "removing profile must wipe its cached entries"
    );

    // Changing token_file at the same URL/workspace also wipes cache after save.
    upsert_remote_gateway(
        &data_dir,
        RemoteGatewayProfile {
            name: "shared".to_owned(),
            url: "https://shared.ts.net".to_owned(),
            workspace: Some("personal".to_owned()),
            token_file: Some(data_dir.join("a.tok").to_string_lossy().into_owned()),
        },
    )
    .unwrap();
    cache
        .put(
            "personal",
            "remote:shared#aaaa11112222",
            "delta:inbox",
            serde_json::json!([{ "event_id": "evt-acct-a" }]),
            1,
            1,
            None,
        )
        .unwrap();
    upsert_remote_gateway(
        &data_dir,
        RemoteGatewayProfile {
            name: "shared".to_owned(),
            url: "https://shared.ts.net".to_owned(),
            workspace: Some("personal".to_owned()),
            token_file: Some(data_dir.join("b.tok").to_string_lossy().into_owned()),
        },
    )
    .unwrap();
    assert!(
        cache
            .get_latest_offline("personal", "remote:shared#aaaa11112222", "delta:inbox")
            .is_none(),
        "changing token_file at same URL/workspace must wipe previous account cache"
    );
}

#[test]
fn remove_remote_gateway_revokes_oauth_token_best_effort_before_deleting() {
    let dir = TempDir::new().unwrap();
    let data_dir = dir.path().to_path_buf();

    let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let captured = std::sync::Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let cap_clone = std::sync::Arc::clone(&captured);
    let srv = std::thread::spawn(move || {
        listener.set_nonblocking(false).unwrap();
        if let Ok((mut stream, _)) = listener.accept() {
            stream
                .set_read_timeout(Some(Duration::from_secs(3)))
                .unwrap();
            let mut buf = vec![0u8; 4096];
            let n = stream.read(&mut buf).unwrap_or(0);
            cap_clone
                .lock()
                .unwrap()
                .push(String::from_utf8_lossy(&buf[..n]).into_owned());
            let _ = stream.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{}",
            );
        }
    });

    let gw_url = format!("http://{addr}");
    let tok_path = data_dir.join("token-gw-revoke.txt");
    let oauth_path = data_dir.join("oauth-gw-revoke.json");
    std::fs::write(&tok_path, "acc-tok-1").unwrap();
    let session = crate::gateway_client::StoredOAuthSession {
        gateway_url: gw_url.clone(),
        workspace: "personal".to_owned(),
        client_id: "cli-revoke-1".to_owned(),
        access_token: "acc-tok-1".to_owned(),
        refresh_token: Some("t1.fam1.secretrefresh".to_owned()),
        expires_at_unix: Some(4_102_444_800),
        ca_bundle_path: None,
        drop_target: None,
        owner_signing_pubkey_b64: None,
        account_sub: Some("u_alice".to_owned()),
        sender_registered_for_gen: None,
    };
    session.save_0600(&oauth_path).unwrap();
    upsert_remote_gateway(
        &data_dir,
        RemoteGatewayProfile {
            name: "gw-revoke".to_owned(),
            url: gw_url,
            workspace: Some("personal".to_owned()),
            token_file: Some(tok_path.display().to_string()),
        },
    )
    .unwrap();

    let remaining = remove_remote_gateway(&data_dir, "gw-revoke").unwrap();
    assert!(remaining.is_empty());
    assert!(!oauth_path.exists());
    assert!(!tok_path.exists());

    // Poke listener if remove_remote_gateway didn't connect (so RED test doesn't hang!).
    if captured.lock().unwrap().is_empty() {
        let _ = std::net::TcpStream::connect(addr);
    }
    srv.join().unwrap();

    let reqs = captured.lock().unwrap();
    assert_eq!(
        reqs.len(),
        1,
        "remove_remote_gateway must call POST /oauth/revoke before deleting local OAuth session"
    );
    assert!(
        reqs[0].starts_with("POST /oauth/revoke "),
        "expected POST /oauth/revoke, got: {}",
        reqs[0]
    );
    assert!(
        reqs[0].contains("token=t1.fam1.secretrefresh")
            && reqs[0].contains("client_id=cli-revoke-1"),
        "expected RFC 7009 token & client_id form params, got: {}",
        reqs[0]
    );
}

#[test]
fn call_remote_mcp_prefers_workspace_override_over_profile_default() {
    let dir = TempDir::new().unwrap();
    let data_dir = dir.path().join("app-data");
    let token = "tok_multi_kb_switch_778899";
    let token_file = dir.path().join("remote.token");
    write_test_token_0600(&token_file, &format!("{token}\n"));

    let ok_resp = |ws: &str| {
        let rpc_resp = serde_json::json!({
            "jsonrpc": "2.0",
            "id": 1,
            "result": { "structuredContent": { "workspace": ws } }
        });
        let body = serde_json::to_string(&rpc_resp).unwrap();
        format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        )
        .into_bytes()
    };

    // 1) Explicit workspace_override ("supplier-lead-times") MUST override profile.workspace ("personal").
    let (url1, rx1, h1) = spawn_mock_mcp_server(ok_resp("supplier-lead-times"));
    let target1 = GatewayTarget::Remote(RemoteGatewayProfile {
        name: "gw-multi".to_owned(),
        url: url1,
        workspace: Some("personal".to_owned()),
        token_file: Some(token_file.to_string_lossy().into_owned()),
    });
    let res1 = call_mcp_for_target(
        &data_dir,
        None,
        &target1,
        Some("supplier-lead-times"),
        "tools/call",
        Some(serde_json::json!({ "name": "list_skills", "arguments": {} })),
    )
    .expect("switched workspace call succeeds");
    h1.join().unwrap();
    let req1 = rx1.recv().unwrap();
    assert!(
        req1.starts_with("POST /w/supplier-lead-times/mcp HTTP/1.1\r\n"),
        "workspace_override MUST take precedence over profile.workspace, got: {req1}"
    );
    assert_eq!(
        res1["structuredContent"]["workspace"],
        "supplier-lead-times"
    );

    // 2) None / blank workspace_override falls back cleanly to profile.workspace ("personal").
    let (url2, rx2, h2) = spawn_mock_mcp_server(ok_resp("personal"));
    let target2 = GatewayTarget::Remote(RemoteGatewayProfile {
        name: "gw-multi".to_owned(),
        url: url2,
        workspace: Some("personal".to_owned()),
        token_file: Some(token_file.to_string_lossy().into_owned()),
    });
    let _ = call_mcp_for_target(
        &data_dir,
        None,
        &target2,
        Some("   "),
        "tools/call",
        Some(serde_json::json!({ "name": "list_skills", "arguments": {} })),
    )
    .expect("blank override falls back to profile workspace");
    h2.join().unwrap();
    let req2 = rx2.recv().unwrap();
    assert!(
        req2.starts_with("POST /w/personal/mcp HTTP/1.1\r\n"),
        "blank workspace_override must fall back to profile.workspace, got: {req2}"
    );
}
