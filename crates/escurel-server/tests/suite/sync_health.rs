//! Red -> Green integration tests for unified `SyncHealthReport` in `/readyz` &
//! `/w/{ws}/readyz`, unfinished sync migration journal boot guard,
//! `POST /w/{ws}/sync/trigger` + `POST /sync/trigger`, missing/unmounted watched
//! folder error detection, and live `escurel:sync` WS push notifications.

use std::collections::HashMap;
use std::time::Duration;

use escurel_local::{
    ConflictPolicy, MigrationPhase, SourcePolicy, SyncEndpointSpec, SyncMigrationJournal,
    WorkspaceLayout, clear_migration_journal, write_migration_journal,
};
use escurel_server::local_mode::workspace_readyz_status_for_test;
use escurel_server::{EscurelConfig, PeerSyncStatus, WatchConflict, WatchError, WatchStatus};
use futures::{SinkExt as _, StreamExt as _};
use serde_json::{Value, json};
use tempfile::TempDir;
use tokio_tungstenite::tungstenite::Message;
use tokio_tungstenite::tungstenite::client::IntoClientRequest as _;

fn env_map(pairs: &[(&str, &str)]) -> HashMap<String, String> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
        .collect()
}

fn source(map: HashMap<String, String>) -> impl Fn(&str) -> Option<String> {
    move |k: &str| map.get(k).cloned()
}

fn write_0600_token(path: &std::path::Path, token: &str) {
    if let Some(p) = path.parent() {
        std::fs::create_dir_all(p).unwrap();
    }
    std::fs::write(path, format!("{token}\n")).unwrap();
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn readyz_exposes_canonical_sync_health_for_all_modes_and_failures() {
    // 1. Local only
    let (ready, body) = workspace_readyz_status_for_test(None, None).await;
    assert!(ready);
    assert_eq!(body["sync_health"]["kind"], json!("local"));
    assert_eq!(body["sync_health"]["state"], json!("local_only"));

    // 2. Active watcher syncing -> state = "syncing"
    let syncing_watch = WatchStatus {
        path: "/tmp/synced".to_owned(),
        indexed_files: 3,
        last_sync_at: Some(chrono::Utc::now().to_rfc3339()),
        conflicts: Vec::new(),
        errors: Vec::new(),
        syncing: true,
        auth_state: None,
    };
    let (ready, body) = workspace_readyz_status_for_test(Some(syncing_watch), None).await;
    assert!(ready);
    assert_eq!(body["sync_health"]["state"], json!("syncing"));
    assert_eq!(body["sync_health"]["syncing"], json!(true));

    // 3. Stale cloud sync (> 120s for default 30s) -> degraded + notice peer_sync_stale
    let stale_at = (chrono::Utc::now() - chrono::Duration::seconds(300)).to_rfc3339();
    let stale_peer = PeerSyncStatus {
        provider: "onedrive".to_owned(),
        folder: "Escurel/personal".to_owned(),
        folder_id: None,
        device_name: "MacBook".to_owned(),
        synced_pages: 9,
        conflicts: Vec::new(),
        last_sync_at: Some(stale_at),
        errors: Vec::new(),
        syncing: false,
        auth_state: Some("ok".to_owned()),
    };
    let (ready, body) = workspace_readyz_status_for_test(None, Some(stale_peer)).await;
    assert!(ready);
    assert_eq!(body["sync_health"]["state"], json!("degraded"));
    assert_eq!(body["sync_health"]["stale"], json!(true));
    assert!(
        body["notices"]
            .as_array()
            .is_some_and(|n| n.iter().any(|v| v == "peer_sync_stale")),
        "expected peer_sync_stale in notices: {body}"
    );

    // 4. Cloud 401 OAuth error -> auth_required + notice peer_auth_required
    let auth_peer = PeerSyncStatus {
        provider: "gdrive".to_owned(),
        folder: "Escurel/work".to_owned(),
        folder_id: Some("fid-1".to_owned()),
        device_name: "MacBook".to_owned(),
        synced_pages: 4,
        conflicts: Vec::new(),
        last_sync_at: Some(chrono::Utc::now().to_rfc3339()),
        errors: vec![WatchError {
            path: "pull".to_owned(),
            message: "HTTP 401 Unauthorized: invalid_grant".to_owned(),
            at: chrono::Utc::now().to_rfc3339(),
        }],
        syncing: false,
        auth_state: None,
    };
    let (_ready, body) = workspace_readyz_status_for_test(None, Some(auth_peer)).await;
    assert_eq!(body["sync_health"]["state"], json!("auth_required"));
    assert_eq!(body["sync_health"]["auth_state"], json!("revoked"));
    assert!(
        body["notices"]
            .as_array()
            .is_some_and(|n| n.iter().any(|v| v == "peer_auth_required")),
        "expected peer_auth_required in notices: {body}"
    );

    // 5. Watch conflict -> degraded
    let conflict_watch = WatchStatus {
        path: "/tmp/synced".to_owned(),
        indexed_files: 2,
        last_sync_at: Some(chrono::Utc::now().to_rfc3339()),
        conflicts: vec![WatchConflict {
            path: "note.conflict-mac-1.md".to_owned(),
            base_path: Some("note.md".to_owned()),
            kind: "escurel_conflict".to_owned(),
            page_id: Some("markdown/instances/note/note-conflict.md".to_owned()),
            detected_at: chrono::Utc::now().to_rfc3339(),
        }],
        errors: Vec::new(),
        syncing: false,
        auth_state: None,
    };
    let (_ready, body) = workspace_readyz_status_for_test(Some(conflict_watch), None).await;
    assert_eq!(body["sync_health"]["state"], json!("degraded"));
    assert_eq!(body["sync_health"]["conflict_count"], json!(1));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn boot_refuses_unfinished_sync_migration_journal_with_recover_command() {
    let root = TempDir::new().unwrap();
    let data_dir = root.path().join("data");
    let token_path = root.path().join("local.token");
    write_0600_token(&token_path, "test-token-boot-guard-123456");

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

    let ws_dir = WorkspaceLayout::new(&data_dir, "personal").ws_dir();
    let journal = SyncMigrationJournal {
        version: 1,
        workspace: "personal".to_owned(),
        phase: MigrationPhase::CopyingFiles,
        source_policy: SourcePolicy::Keep,
        conflict_policy: ConflictPolicy::KeepBoth,
        from_sync: SyncEndpointSpec::local(),
        to_sync: SyncEndpointSpec {
            kind: "onedrive".to_owned(),
            folder: Some("Escurel/personal".to_owned()),
            ..Default::default()
        },
        backup_archive: Some("/tmp/pre-sync-migrate-personal.tar.gz".to_owned()),
        files_total: 10,
        files_copied: 3,
        bytes_total: 4096,
        bytes_copied: 1024,
        conflicts_created: Vec::new(),
        was_server_running: true,
        was_runner_running: false,
        started_at: "2026-12-26T06:00:00Z".to_owned(),
        updated_at: "2026-12-26T06:00:05Z".to_owned(),
        last_error: Some("interrupted".to_owned()),
    };
    write_migration_journal(&ws_dir, &journal).unwrap();

    let env = env_map(&[
        ("ESCUREL_MODE", "local"),
        ("ESCUREL_CONFIG", cfg_path.to_str().unwrap()),
        ("ESCUREL_LOCAL_TOKEN_FILE", token_path.to_str().unwrap()),
    ]);
    let cfg = EscurelConfig::from_source(&source(env.clone())).unwrap();
    let err = match cfg.build().await {
        Ok(_) => panic!("boot MUST fail closed when unfinished migration journal exists"),
        Err(err) => err,
    };
    let msg = err.to_string();
    assert!(
        msg.contains("escurel sync recover --workspace personal --rollback")
            && msg.contains("--resume"),
        "expected exact recovery remediation in boot error, got: {msg}"
    );

    // Clearing the journal allows boot to succeed cleanly.
    clear_migration_journal(&ws_dir).unwrap();
    let cfg_ok = EscurelConfig::from_source(&source(env)).unwrap();
    let booted = cfg_ok
        .build()
        .await
        .expect("clean boot after journal cleared");
    booted.handle.shutdown().await;
}

async fn recv_sync_event(
    ws: &mut tokio_tungstenite::WebSocketStream<
        tokio_tungstenite::MaybeTlsStream<tokio::net::TcpStream>,
    >,
    expected_status: &str,
) -> Value {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(5);
    loop {
        let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
        assert!(
            !remaining.is_zero(),
            "timed out waiting for escurel:sync WS frame with status={expected_status}"
        );
        let next = tokio::time::timeout(remaining, ws.next())
            .await
            .expect("WS timeout")
            .expect("WS stream ended")
            .expect("WS error");
        let Message::Text(txt) = next else {
            continue;
        };
        let frame: Value = serde_json::from_str(&txt).unwrap();
        if frame["type"] == "event"
            && frame["event"]["label_skill"] == "escurel:sync"
            && frame["event"]["status"] == expected_status
        {
            return frame;
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn trigger_sync_missing_folder_error_recovery_and_ws_push_events() {
    let root = TempDir::new().unwrap();
    let data_dir = root.path().join("data");
    let sync_dir = root.path().join("SyncedKB");
    std::fs::create_dir_all(&sync_dir).unwrap();
    std::fs::write(sync_dir.join("alpha.md"), "# Alpha\n\nInitial note.\n").unwrap();

    let token_path = root.path().join("local.token");
    let token = "escurel-sync-trigger-token-8a7b6c5d";
    write_0600_token(&token_path, token);

    let cfg_path = root.path().join("config.toml");
    std::fs::write(
        &cfg_path,
        format!(
            r#"
[server]
mode = "local"
data_dir = "{data}"
listen = "127.0.0.1:0"
default_workspace = "synced"

[embedding]
provider = "zero"

[workspaces.synced]
pack = "personal-kb"
sync = {{ kind = "local_folder", path = "{sync}", debounce_ms = 5000 }}

[workspaces.localonly]
pack = "personal-kb"
"#,
            data = data_dir.display(),
            sync = sync_dir.display(),
        ),
    )
    .unwrap();

    let env = env_map(&[
        ("ESCUREL_MODE", "local"),
        ("ESCUREL_CONFIG", cfg_path.to_str().unwrap()),
        ("ESCUREL_LOCAL_TOKEN_FILE", token_path.to_str().unwrap()),
    ]);
    let cfg = EscurelConfig::from_source(&source(env)).unwrap();
    let booted = cfg.build().await.expect("local server boots");
    let base = format!("http://{}", booted.handle.local_addr);
    let ws_url = format!("ws://{}/w/synced/ws", booted.handle.local_addr);
    let http = reqwest::Client::new();

    // Connect real WS subscriber to /w/synced/ws with include_system: true.
    let mut req = ws_url.into_client_request().unwrap();
    req.headers_mut()
        .insert("authorization", format!("Bearer {token}").parse().unwrap());
    let (mut ws, _) = tokio_tungstenite::connect_async(req)
        .await
        .expect("connect WS");
    ws.send(Message::Text(
        json!({"type": "hello", "presence_only": true}).to_string(),
    ))
    .await
    .unwrap();
    ws.send(Message::Text(
        json!({
            "type": "event_subscribe",
            "subscription_id": "sync-test",
            "include_system": true
        })
        .to_string(),
    ))
    .await
    .unwrap();
    // Drain subscribe ack.
    let ack = ws.next().await.unwrap().unwrap();
    let ack_val: Value = serde_json::from_str(ack.to_text().unwrap()).unwrap();
    assert_eq!(ack_val["type"], "event_subscribe_ack");

    // 1. Unauthenticated POST /w/synced/sync/trigger must be rejected with 401.
    let unauth = http
        .post(format!("{base}/w/synced/sync/trigger"))
        .send()
        .await
        .unwrap();
    assert_eq!(unauth.status(), 401);

    // 2. Local-only workspace reports local_only and trigger returns triggered=false.
    let local_readyz: Value = http
        .get(format!("{base}/w/localonly/readyz"))
        .bearer_auth(token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(local_readyz["sync_health"]["state"], json!("local_only"));

    let local_trig = http
        .post(format!("{base}/w/localonly/sync/trigger"))
        .bearer_auth(token)
        .send()
        .await
        .unwrap();
    assert_eq!(local_trig.status(), 200);
    let local_trig_body: Value = local_trig.json().await.unwrap();
    assert_eq!(local_trig_body["triggered"], json!(false));
    assert_eq!(local_trig_body["sync_health"]["state"], json!("local_only"));

    // 3. Add a file and trigger immediately via POST /sync/trigger (default workspace alias)
    //    despite the long 5000ms debounce window!
    std::fs::write(sync_dir.join("beta.md"), "# Beta\n\nTriggered scan note.\n").unwrap();
    let trig_resp = http
        .post(format!("{base}/sync/trigger"))
        .bearer_auth(token)
        .json(&json!({"timeout_ms": 10000}))
        .send()
        .await
        .unwrap();
    assert_eq!(trig_resp.status(), 200);
    let trig_body: Value = trig_resp.json().await.unwrap();
    assert_eq!(trig_body["workspace"], json!("synced"));
    assert_eq!(trig_body["triggered"], json!(true));
    assert_eq!(trig_body["completed"], json!(true));
    assert_eq!(trig_body["timed_out"], json!(false));
    assert_eq!(trig_body["sync_health"]["state"], json!("healthy"));
    assert!(
        trig_body["sync_health"]["synced_count"].as_u64().unwrap() >= 2,
        "expected >= 2 indexed files after manual trigger: {trig_body}"
    );

    // 4. Introduce a conflict file -> trigger -> state transitions to degraded AND WS emits escurel:sync!
    std::fs::write(
        sync_dir.join("alpha.conflict-macbook-20261226.md"),
        "# Alpha conflict\n\nConflicting edit.\n",
    )
    .unwrap();
    let conflict_trig: Value = http
        .post(format!("{base}/w/synced/sync/trigger"))
        .bearer_auth(token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(conflict_trig["sync_health"]["state"], json!("degraded"));
    assert_eq!(conflict_trig["sync_health"]["conflict_count"], json!(1));
    let ws_degraded = recv_sync_event(&mut ws, "degraded").await;
    assert_eq!(ws_degraded["event"]["kind"], json!("system"));
    assert_eq!(
        ws_degraded["event"]["provenance"]["workspace"],
        json!("synced")
    );
    assert_eq!(
        ws_degraded["event"]["provenance"]["conflict_count"],
        json!(1)
    );

    // 5. Simulate unmounted / removed watched folder -> trigger -> state = error, readyz = 503, WS emits error!
    let moved_away = root.path().join("SyncedKB-unmounted");
    std::fs::rename(&sync_dir, &moved_away).unwrap();
    let missing_trig: Value = http
        .post(format!("{base}/w/synced/sync/trigger"))
        .bearer_auth(token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(missing_trig["sync_health"]["state"], json!("error"));
    assert!(
        missing_trig["sync_health"]["notices"]
            .as_array()
            .is_some_and(|n| n.iter().any(|v| v == "watch_degraded")),
        "expected watch_degraded notice on missing folder: {missing_trig}"
    );
    let readyz_missing = http
        .get(format!("{base}/w/synced/readyz"))
        .bearer_auth(token)
        .send()
        .await
        .unwrap();
    assert_eq!(readyz_missing.status(), 503);
    let readyz_missing_body: Value = readyz_missing.json().await.unwrap();
    assert_eq!(readyz_missing_body["watch_degraded"], json!(true));
    assert_eq!(readyz_missing_body["sync_health"]["state"], json!("error"));
    let _ws_error = recv_sync_event(&mut ws, "error").await;

    // 6. Remount folder (remove conflict too) -> trigger -> recovers cleanly to healthy & 200 OK!
    std::fs::rename(&moved_away, &sync_dir).unwrap();
    std::fs::remove_file(sync_dir.join("alpha.conflict-macbook-20261226.md")).unwrap();
    let recovered_trig: Value = http
        .post(format!("{base}/w/synced/sync/trigger"))
        .bearer_auth(token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(recovered_trig["sync_health"]["state"], json!("healthy"));
    let readyz_ok = http
        .get(format!("{base}/w/synced/readyz"))
        .send()
        .await
        .unwrap();
    assert_eq!(readyz_ok.status(), 200);
    let _ws_healthy = recv_sync_event(&mut ws, "healthy").await;

    // 7. Aggregate /readyz includes sync_health on every workspace.
    let agg: Value = http
        .get(format!("{base}/readyz"))
        .bearer_auth(token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        agg["workspaces"]["synced"]["sync_health"]["state"],
        json!("healthy")
    );
    assert_eq!(
        agg["workspaces"]["localonly"]["sync_health"]["state"],
        json!("local_only")
    );

    booted.handle.shutdown().await;
}

/// Regression: a canonical `markdown/instances/.../*.conflict-*.md` copy (as written
/// by `keep-both` migration or cloud sync) is mapped to a distinct conflict mirror
/// `page_id`; `local_watch` must treat that mirror as owned so rescans never
/// double-track/amplify conflicts and deleting the conflict restores `healthy`.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn canonical_conflict_copy_does_not_amplify_and_clears_on_removal() {
    let root = TempDir::new().unwrap();
    let data_dir = root.path().join("data");
    let sync_dir = root.path().join("SyncedKB");
    let notes_dir = sync_dir.join("markdown/instances/note");
    std::fs::create_dir_all(&data_dir).unwrap();
    std::fs::create_dir_all(&notes_dir).unwrap();
    std::fs::write(
        notes_dir.join("budget.md"),
        "---\nkind: instance\nskill: note\nid: budget\ntitle: Budget\n---\n# Budget\n\nBaseline.\n",
    )
    .unwrap();

    let token_path = root.path().join("local.token");
    let token = "test-canonical-conflict-token-1234";
    write_0600_token(&token_path, token);

    let cfg_path = root.path().join("config.toml");
    std::fs::write(
        &cfg_path,
        format!(
            r#"
[server]
mode = "local"
data_dir = "{data}"
listen = "127.0.0.1:0"
default_workspace = "synced"

[embedding]
provider = "zero"

[workspaces.synced]
pack = "personal-kb"
sync = {{ kind = "local_folder", path = "{sync}", debounce_ms = 5000 }}
"#,
            data = data_dir.display(),
            sync = sync_dir.display(),
        ),
    )
    .unwrap();

    let env = env_map(&[
        ("ESCUREL_MODE", "local"),
        ("ESCUREL_CONFIG", cfg_path.to_str().unwrap()),
        ("ESCUREL_LOCAL_TOKEN_FILE", token_path.to_str().unwrap()),
    ]);
    let cfg = EscurelConfig::from_source(&source(env)).unwrap();
    let booted = cfg.build().await.expect("local server boots");
    let base = format!("http://{}", booted.handle.local_addr);
    let http = reqwest::Client::new();

    // Baseline healthy.
    let trig0: Value = http
        .post(format!("{base}/w/synced/sync/trigger"))
        .bearer_auth(token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(trig0["sync_health"]["state"], json!("healthy"));
    assert_eq!(trig0["sync_health"]["conflict_count"], json!(0));

    // Drop a canonical conflict copy beside `markdown/instances/note/budget.md`.
    let conflict_path = notes_dir.join("budget.conflict-macbook-20261226.md");
    std::fs::write(
        &conflict_path,
        "---\nkind: instance\nskill: note\nid: budget\ntitle: Budget\n---\n# Budget\n\nRemote edit.\n",
    )
    .unwrap();

    // Two consecutive sync triggers must report exactly 1 conflict (`escurel_conflict`), never amplifying.
    for pass in 1..=2 {
        let trig: Value = http
            .post(format!("{base}/w/synced/sync/trigger"))
            .bearer_auth(token)
            .send()
            .await
            .unwrap()
            .json()
            .await
            .unwrap();
        assert_eq!(
            trig["sync_health"]["state"],
            json!("degraded"),
            "pass {pass}: {trig}"
        );
        assert_eq!(
            trig["sync_health"]["conflict_count"],
            json!(1),
            "pass {pass}: conflict mirror must not be double-tracked: {trig}"
        );
        assert_eq!(
            trig["sync_health"]["conflicts"][0]["path"],
            json!("markdown/instances/note/budget.conflict-macbook-20261226.md"),
            "pass {pass}: {trig}"
        );
    }

    // Removing the conflict copy must cleanly restore `healthy` with 0 conflicts.
    std::fs::remove_file(&conflict_path).unwrap();
    let trig_clean: Value = http
        .post(format!("{base}/w/synced/sync/trigger"))
        .bearer_auth(token)
        .send()
        .await
        .unwrap()
        .json()
        .await
        .unwrap();
    assert_eq!(
        trig_clean["sync_health"]["state"],
        json!("healthy"),
        "expected healthy after removing canonical conflict copy: {trig_clean}"
    );
    assert_eq!(
        trig_clean["sync_health"]["conflict_count"],
        json!(0),
        "expected 0 conflicts after removal: {trig_clean}"
    );

    booted.handle.shutdown().await;
}
