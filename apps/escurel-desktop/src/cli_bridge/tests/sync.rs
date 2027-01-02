use std::path::PathBuf;

use tempfile::TempDir;

use super::*;

// --- Per-KB Sync Configuration, Migration & Health Bridge Tests ---

#[test]
fn parse_status_and_readyz_extract_sync_folder_and_health() {
    let status_json = r#"{
        "running": true,
        "pid": 1234,
        "url": "http://127.0.0.1:18420",
        "default_workspace": "personal",
        "config_exists": true,
        "workspaces": [
            {
                "name": "personal",
                "default": true,
                "pack": "personal-kb",
                "db_exists": true,
                "sync": {
                    "kind": "gdrive",
                    "folder": "Escurel/personal",
                    "folder_id": "gd-folder-99",
                    "client_id": "google-client-123",
                    "device_name": "MacBook",
                    "sync_secs": 45
                }
            }
        ]
    }"#;
    let st = parse_status_json(status_json).unwrap();
    assert_eq!(st.workspaces.len(), 1);
    let ws = &st.workspaces[0];
    assert_eq!(ws.sync_kind.as_deref(), Some("gdrive"));
    assert_eq!(ws.sync_folder.as_deref(), Some("Escurel/personal"));
    assert_eq!(ws.sync_folder_id.as_deref(), Some("gd-folder-99"));
    assert_eq!(ws.sync_client_id.as_deref(), Some("google-client-123"));
    assert_eq!(ws.sync_device_name.as_deref(), Some("MacBook"));
    assert_eq!(ws.sync_secs, Some(45));

    let readyz_json = r#"{
        "components": { "semantic_search": true },
        "sync_health": {
            "kind": "gdrive",
            "state": "degraded",
            "target": "Escurel/personal",
            "folder_id": "gd-folder-99",
            "device_name": "MacBook",
            "sync_secs": 45,
            "syncing": false,
            "last_sync_at": "2026-12-26T06:00:00Z",
            "stale": false,
            "auth_state": "ok",
            "synced_count": 42,
            "conflict_count": 1,
            "error_count": 0,
            "conflicts": [
                {
                    "path": "markdown/instances/note/n1.conflict-mac-123.md",
                    "base_path": "markdown/instances/note/n1.md",
                    "kind": "escurel_conflict",
                    "page_id": "markdown/instances/note/n1.conflict-mac-123.md",
                    "detected_at": "2026-12-26T05:59:00Z"
                }
            ],
            "errors": [],
            "notices": ["peer_conflicts"],
            "remediation": "Review conflict copy in Explore."
        }
    }"#;
    let rz = parse_readyz_json(readyz_json).unwrap();
    let sh = rz.sync_health.expect("expected sync_health");
    assert_eq!(sh.kind, "gdrive");
    assert_eq!(sh.state, "degraded");
    assert_eq!(sh.folder_id.as_deref(), Some("gd-folder-99"));
    assert_eq!(sh.synced_count, 42);
    assert_eq!(sh.conflict_count, 1);
    assert_eq!(sh.conflicts.len(), 1);
    assert_eq!(
        sh.conflicts[0].page_id.as_deref(),
        Some("markdown/instances/note/n1.conflict-mac-123.md")
    );
    assert_eq!(rz.sync_conflict_count, 1);
    assert_eq!(
        rz.sync_conflict_paths,
        vec!["markdown/instances/note/n1.conflict-mac-123.md"]
    );
}

#[test]
fn sync_cli_arg_builders_match_frozen_contract_and_validate() {
    assert_eq!(
        build_sync_status_args(Some("personal")).unwrap(),
        vec!["--workspace", "personal", "sync", "status", "--json"]
    );
    assert_eq!(
        build_sync_status_args(None).unwrap(),
        vec!["sync", "status", "--json"]
    );
    assert!(build_sync_status_args(Some("../evil")).is_err());

    assert_eq!(
        build_sync_now_args(Some("work"), Some(15000)).unwrap(),
        vec![
            "--workspace",
            "work",
            "sync",
            "now",
            "--timeout-ms",
            "15000",
            "--json"
        ]
    );

    let login_args = build_sync_login_args(&SyncLoginArgs {
        provider: "onedrive".to_owned(),
        workspace: Some("personal".to_owned()),
        client_id: Some("cid-1".to_owned()),
        client_secret_file: None,
        folder: Some("Escurel/personal".to_owned()),
        device_name: Some("MacBook".to_owned()),
        sync_secs: Some(30),
        apply_config: Some(false),
    })
    .unwrap();
    assert_eq!(
        login_args,
        vec![
            "sync",
            "login",
            "onedrive",
            "--workspace",
            "personal",
            "--client-id",
            "cid-1",
            "--folder",
            "Escurel/personal",
            "--device-name",
            "MacBook",
            "--sync-secs",
            "30",
            "--emit-device-code-json"
        ]
    );
    let gd_tmp = tempfile::TempDir::new().unwrap();
    let saved_secret =
        save_oauth_client_secret_file(gd_tmp.path(), "personal", "gdrive", "  gd-secret-xyz \n")
            .unwrap();
    assert_eq!(
        saved_secret,
        gd_tmp
            .path()
            .join("oauth")
            .join("personal-gdrive.client-secret")
    );
    assert_eq!(
        std::fs::read_to_string(&saved_secret).unwrap(),
        "gd-secret-xyz\n"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(&saved_secret)
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }
    let gd_args = build_sync_login_args(&SyncLoginArgs {
        provider: "gdrive".to_owned(),
        workspace: Some("personal".to_owned()),
        client_id: Some("gd-cid".to_owned()),
        client_secret_file: Some(saved_secret.to_string_lossy().into_owned()),
        folder: Some("Escurel/personal".to_owned()),
        device_name: None,
        sync_secs: Some(30),
        apply_config: Some(false),
    })
    .unwrap();
    assert!(gd_args.windows(2).any(|w| w
        == [
            "--client-secret-file",
            saved_secret.to_string_lossy().as_ref()
        ]));
    assert!(
        build_sync_login_args(&SyncLoginArgs {
            provider: "dropbox".to_owned(),
            ..Default::default()
        })
        .is_err()
    );

    let env = map_env(&[("HOME", "/home/alice")]);
    assert_eq!(
        expand_tilde_for("~/iCloud/Escurel/personal", TargetOs::Linux, &env),
        PathBuf::from("/home/alice/iCloud/Escurel/personal")
    );
    let win_env = map_env(&[("USERPROFILE", r"C:\Users\alice")]);
    assert_eq!(
        expand_tilde_for("~/Escurel/personal", TargetOs::Windows, &win_env),
        PathBuf::from(r"C:\Users\alice\Escurel\personal")
    );
    let set_args = build_sync_set_args_with_env(
        &SyncSetArgs {
            workspace: Some("personal".to_owned()),
            kind: "local_folder".to_owned(),
            path: Some("~/iCloud/Escurel/personal".to_owned()),
            source_policy: Some("move".to_owned()),
            conflict_policy: Some("keep_both".to_owned()),
            ..Default::default()
        },
        true,
        false,
        TargetOs::Linux,
        &env,
    )
    .unwrap();
    assert_eq!(
        set_args,
        vec![
            "sync",
            "set",
            "--kind",
            "local_folder",
            "--workspace",
            "personal",
            "--path",
            "/home/alice/iCloud/Escurel/personal",
            "--source-policy",
            "move",
            "--conflict-policy",
            "keep-both",
            "--dry-run",
            "--json"
        ]
    );

    let progress_args = build_sync_set_args_with_env(
        &SyncSetArgs {
            workspace: Some("personal".to_owned()),
            kind: "gdrive".to_owned(),
            folder: Some("Escurel/personal".to_owned()),
            folder_id: Some("gd-1".to_owned()),
            client_id: Some("gc-1".to_owned()),
            device_name: Some("Air".to_owned()),
            sync_secs: Some(60),
            skip_final_pull: Some(true),
            ..Default::default()
        },
        false,
        true,
        TargetOs::Linux,
        &env,
    )
    .unwrap();
    assert_eq!(
        progress_args,
        vec![
            "sync",
            "set",
            "--kind",
            "gdrive",
            "--workspace",
            "personal",
            "--folder",
            "Escurel/personal",
            "--folder-id",
            "gd-1",
            "--client-id",
            "gc-1",
            "--device-name",
            "Air",
            "--sync-secs",
            "60",
            "--skip-final-pull",
            "--emit-progress-json"
        ]
    );

    assert_eq!(
        build_sync_recover_args(Some("personal"), "rollback", false).unwrap(),
        vec![
            "sync",
            "recover",
            "--workspace",
            "personal",
            "--rollback",
            "--json"
        ]
    );
    assert_eq!(
        build_sync_recover_args(Some("personal"), "resume", false).unwrap(),
        vec![
            "sync",
            "recover",
            "--workspace",
            "personal",
            "--resume",
            "--json"
        ]
    );
    assert!(build_sync_recover_args(Some("personal"), "delete", false).is_err());
}

#[test]
fn redact_sync_secrets_strips_oauth_tokens_but_keeps_safe_fields() {
    let mut val = serde_json::json!({
        "event": "authenticated",
        "provider": "onedrive",
        "client_id": "pub-cid",
        "token_path": "/data/oauth/personal-onedrive.json",
        "access_token": "secret-access-token",
        "refresh_token": "secret-refresh-token",
        "oauth": {
            "has_refresh_token": true,
            "id_token": "secret-id-token",
            "state": "ok"
        }
    });
    redact_sync_secrets(&mut val);
    assert!(val.get("access_token").is_none());
    assert!(val.get("refresh_token").is_none());
    assert!(val["oauth"].get("id_token").is_none());
    assert_eq!(val["client_id"], "pub-cid");
    assert_eq!(val["token_path"], "/data/oauth/personal-onedrive.json");
    assert_eq!(val["oauth"]["has_refresh_token"], true);
    assert_eq!(val["oauth"]["state"], "ok");
}

#[test]
fn validate_https_verification_url_enforces_https() {
    assert_eq!(
        validate_https_verification_url("https://microsoft.com/devicelogin").unwrap(),
        "https://microsoft.com/devicelogin"
    );
    assert!(validate_https_verification_url("http://microsoft.com/devicelogin").is_err());
    assert!(validate_https_verification_url("file:///etc/passwd").is_err());
    assert!(validate_https_verification_url("javascript:alert(1)").is_err());
    assert!(validate_https_verification_url("https://bad host/path").is_err());
}

#[test]
fn inspect_maintenance_lock_and_pending_journal_detect_active_states() {
    let tmp = TempDir::new().unwrap();
    let data_dir = tmp.path();

    // Initially none.
    assert!(inspect_maintenance_lock(data_dir).is_none());
    assert!(inspect_pending_migration_journal(data_dir, "personal").is_none());

    // Active maintenance lock held via server.lock.guard.
    let lock_path = data_dir.join("server.lock");
    let guard_path = data_dir.join("server.lock.guard");
    std::fs::write(
        &lock_path,
        r#"{"pid":4242,"url":"maintenance://sync-migrate","workspaces":["personal"],"started_at":"2026-12-26T06:00:00Z"}"#,
    )
    .unwrap();
    let guard_file = std::fs::OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(&guard_path)
        .unwrap();
    guard_file.try_lock().unwrap();

    let ml = inspect_maintenance_lock(data_dir).expect("active maintenance lock");
    assert!(ml.active);
    assert_eq!(ml.purpose, "sync-migrate");
    assert_eq!(ml.pid, 4242);
    assert_eq!(ml.workspaces, vec!["personal"]);

    // Once unlocked, stale file is NOT reported as active maintenance.
    guard_file.unlock().unwrap();
    assert!(inspect_maintenance_lock(data_dir).is_none());

    // Pending migration journal detection.
    let ws_dir = data_dir.join("workspaces").join("personal");
    std::fs::create_dir_all(&ws_dir).unwrap();
    let journal_path = ws_dir.join("sync-migration.journal.json");
    std::fs::write(
        &journal_path,
        r#"{"version":1,"workspace":"personal","phase":"copying_files","files_total":10,"files_copied":4}"#,
    )
    .unwrap();
    let pending = inspect_pending_migration_journal(data_dir, "personal")
        .expect("unfinished journal detected");
    assert_eq!(pending["phase"], "copying_files");

    // Completed journal is ignored.
    std::fs::write(
        &journal_path,
        r#"{"version":1,"workspace":"personal","phase":"completed"}"#,
    )
    .unwrap();
    assert!(inspect_pending_migration_journal(data_dir, "personal").is_none());
}

#[cfg(unix)]
#[test]
fn stream_cli_ndjson_streams_events_redacts_secrets_and_supports_cancel() {
    use serde_json::Value;
    use std::os::unix::fs::PermissionsExt as _;
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    let tmp = TempDir::new().unwrap();
    let script = tmp.path().join("fake-sync.sh");
    std::fs::write(
        &script,
        "#!/bin/sh\n\
printf '{\"event\":\"step\",\"step\":\"stopping_services\",\"status\":\"completed\"}\\n'\n\
printf '{\"event\":\"step\",\"step\":\"copying_files\",\"status\":\"in_progress\",\"files_copied\":4,\"files_total\":10,\"access_token\":\"leak-me\"}\\n'\n\
sleep 10 &\n\
printf '{\"event\":\"completed\",\"workspace\":\"personal\",\"files_copied\":10}\\n'\n\
exit 0\n",
    )
    .unwrap();
    let mut perms = std::fs::metadata(&script).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&script, perms).unwrap();

    let mut seen = Vec::new();
    let started = std::time::Instant::now();
    let last = stream_cli_ndjson(&script, &[], Duration::from_secs(10), None, |ev| {
        seen.push(ev);
    })
    .unwrap();
    assert!(started.elapsed() < Duration::from_secs(3));
    assert_eq!(seen.len(), 3);
    assert_eq!(seen[0]["step"], "stopping_services");
    assert!(seen[1].get("access_token").is_none());
    assert_eq!(last.unwrap()["event"], "completed");

    // Cancellation test.
    let slow = tmp.path().join("slow-login.sh");
    std::fs::write(
        &slow,
        "#!/bin/sh\n\
printf '{\"event\":\"device_code\",\"user_code\":\"ABCD-1234\",\"verification_uri\":\"https://microsoft.com/devicelogin\"}\\n'\n\
sleep 30\n",
    )
    .unwrap();
    let mut perms2 = std::fs::metadata(&slow).unwrap().permissions();
    perms2.set_mode(0o755);
    std::fs::set_permissions(&slow, perms2).unwrap();

    let cancel = std::sync::Arc::new(AtomicBool::new(false));
    let cancel_on_code = std::sync::Arc::clone(&cancel);
    let mut login_events = Vec::new();
    let res = stream_cli_ndjson(
        &slow,
        &[],
        Duration::from_secs(10),
        Some(cancel.as_ref()),
        |ev| {
            if ev.get("event").and_then(Value::as_str) == Some("device_code") {
                cancel_on_code.store(true, std::sync::atomic::Ordering::SeqCst);
            }
            login_events.push(ev);
        },
    );
    assert!(res.is_err());
    assert_eq!(login_events.len(), 1);
    assert_eq!(login_events[0]["user_code"], "ABCD-1234");
}
