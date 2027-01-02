use std::io::{Read as _, Write as _};
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde_json::Value;
use tempfile::TempDir;

use super::*;

// --- should_skip_gui ---

#[test]
fn should_skip_gui_respects_no_tray_on_all_os() {
    let env = map_env(&[
        ("ESCUREL_NO_TRAY", "1"),
        ("DISPLAY", ":0"),
        ("WAYLAND_DISPLAY", "wayland-0"),
    ]);
    assert!(should_skip_gui(TargetOs::Linux, &env));
    assert!(should_skip_gui(TargetOs::MacOs, &env));
    assert!(should_skip_gui(TargetOs::Windows, &env));
}

#[test]
fn should_skip_gui_on_headless_linux() {
    let empty = map_env(&[]);
    assert!(should_skip_gui(TargetOs::Linux, &empty));

    let blank = map_env(&[("DISPLAY", "   "), ("WAYLAND_DISPLAY", "")]);
    assert!(should_skip_gui(TargetOs::Linux, &blank));
}

#[test]
fn should_skip_gui_allows_linux_with_x11_or_wayland() {
    let x11 = map_env(&[("DISPLAY", ":0")]);
    assert!(!should_skip_gui(TargetOs::Linux, &x11));

    let wayland = map_env(&[("WAYLAND_DISPLAY", "wayland-0")]);
    assert!(!should_skip_gui(TargetOs::Linux, &wayland));
}

#[test]
fn should_skip_gui_allows_macos_and_windows_without_display_env() {
    let empty = map_env(&[]);
    assert!(!should_skip_gui(TargetOs::MacOs, &empty));
    assert!(!should_skip_gui(TargetOs::Windows, &empty));

    let disabled_zero = map_env(&[("ESCUREL_NO_TRAY", "0")]);
    assert!(!should_skip_gui(TargetOs::MacOs, &disabled_zero));
    assert!(!should_skip_gui(TargetOs::Windows, &disabled_zero));
}

// --- default_escurel_root_for ---

#[test]
fn default_escurel_root_matches_os_conventions() {
    let unix = map_env(&[("HOME", "/home/alice")]);
    assert_eq!(
        default_escurel_root_for(TargetOs::Linux, &unix),
        Some(PathBuf::from("/home/alice/Escurel"))
    );
    assert_eq!(
        default_escurel_root_for(TargetOs::MacOs, &unix),
        Some(PathBuf::from("/home/alice/Escurel"))
    );

    let win = map_env(&[("USERPROFILE", r"C:\Users\alice")]);
    assert_eq!(
        default_escurel_root_for(TargetOs::Windows, &win),
        Some(PathBuf::from(r"C:\Users\alice").join("Escurel"))
    );
}

// --- parse_status_json ---

#[test]
fn parse_status_json_running_hybrid_with_conflicts() {
    let raw = r#"{
        "running": true,
        "stale_lock": false,
        "pid": 4242,
        "url": "http://127.0.0.1:8080",
        "config_path": "/home/alice/.config/escurel/config.toml",
        "data_dir": "/home/alice/.local/share/escurel",
        "default_workspace": "personal",
        "workspaces": [
            {
                "name": "personal",
                "default": true,
                "pack": "personal-kb",
                "db_bytes": 1024,
                "sync": { "kind": "local_folder", "path": "/home/alice/Escurel/personal" },
                "ready": true,
                "retrieval_mode": "hybrid",
                "sync_conflicts": [{"path": "a.conflict.md"}, {"path": "b.conflict.md"}]
            },
            {
                "name": "work",
                "default": false,
                "pack": "project-memory",
                "db_bytes": 0,
                "sync": { "kind": "local_folder", "path": "/home/alice/OneDrive/Escurel/work" },
                "ready": true,
                "retrieval_mode": "fts_only",
                "sync_conflicts": 1
            }
        ]
    }"#;

    let st = parse_status_json(raw).expect("valid status JSON");
    assert_eq!(st.state, DaemonState::Running);
    assert!(st.running);
    assert!(!st.stale_lock);
    assert_eq!(st.pid, Some(4242));
    assert_eq!(st.listen_url.as_deref(), Some("http://127.0.0.1:8080"));
    assert_eq!(st.active_workspace.as_deref(), Some("personal"));
    assert_eq!(st.retrieval_mode.as_deref(), Some("hybrid"));
    assert_eq!(st.sync_conflict_count, 3);
    assert!(st.initialized);
    assert_eq!(st.workspaces.len(), 2);
    assert!(st.workspaces[0].db_exists);
    assert!(!st.workspaces[1].db_exists);
    assert_eq!(
        st.workspaces[0].sync_path.as_deref(),
        Some("/home/alice/Escurel/personal")
    );
}

#[test]
fn parse_status_json_running_fts_only_and_top_level_conflicts() {
    let raw = r#"{
        "running": true,
        "stale_lock": false,
        "url": "http://127.0.0.1:8080",
        "default_workspace": "personal",
        "embedding_provider": "zero",
        "version": "2026.12.20",
        "conflict_count": 4,
        "workspaces": [
            {
                "name": "personal",
                "default": true,
                "retrieval_mode": "fts_only",
                "ready": true
            }
        ]
    }"#;
    let st = parse_status_json(raw).expect("valid status JSON");
    assert_eq!(st.state, DaemonState::Running);
    assert_eq!(st.retrieval_mode.as_deref(), Some("fts_only"));
    assert_eq!(st.embedding_provider.as_deref(), Some("zero"));
    assert_eq!(st.version.as_deref(), Some("2026.12.20"));
    assert_eq!(st.sync_conflict_count, 4);
}

#[test]
fn parse_status_json_stale_and_stopped_and_uninitialized() {
    let stale = parse_status_json(
        r#"{
            "running": false,
            "stale_lock": true,
            "default_workspace": "personal",
            "workspaces": [{"name": "personal", "default": true}]
        }"#,
    )
    .expect("stale status");
    assert_eq!(stale.state, DaemonState::Stale);
    assert!(!stale.running);
    assert!(stale.stale_lock);
    assert!(stale.initialized);

    let stopped = parse_status_json(
        r#"{
            "running": false,
            "stale_lock": false,
            "default_workspace": "personal",
            "workspaces": [{"name": "personal", "default": true}]
        }"#,
    )
    .expect("stopped status");
    assert_eq!(stopped.state, DaemonState::Stopped);
    assert!(stopped.initialized);

    let uninit = parse_status_json(
        r#"{
            "running": false,
            "stale_lock": false,
            "config_exists": false,
            "default_workspace": null,
            "workspaces": []
        }"#,
    )
    .expect("uninit status");
    assert_eq!(uninit.state, DaemonState::Stopped);
    assert!(!uninit.config_exists);
    assert!(!uninit.initialized);

    let config_only = parse_status_json(
        r#"{
            "running": false,
            "stale_lock": false,
            "config_exists": true,
            "default_workspace": null,
            "workspaces": []
        }"#,
    )
    .expect("config_exists status");
    assert!(config_only.config_exists);
    assert!(config_only.initialized);

    let running_only = parse_status_json(
        r#"{
            "running": true,
            "stale_lock": false,
            "default_workspace": null,
            "workspaces": []
        }"#,
    )
    .expect("running status");
    assert!(running_only.running);
    assert!(running_only.initialized);
}

#[test]
fn replace_file_atomic_fallback_overwrites_and_rolls_back() {
    let tmp = TempDir::new().unwrap();
    let dst = tmp.path().join("openai.key");
    let src1 = tmp.path().join("src1.tmp");
    let src2 = tmp.path().join("src2.tmp");
    std::fs::write(&src1, "first\n").unwrap();
    replace_file_atomic_fallback(&src1, &dst).unwrap();
    assert_eq!(std::fs::read_to_string(&dst).unwrap(), "first\n");

    std::fs::write(&src2, "second\n").unwrap();
    replace_file_atomic_fallback(&src2, &dst).unwrap();
    assert_eq!(std::fs::read_to_string(&dst).unwrap(), "second\n");

    let missing = tmp.path().join("missing.tmp");
    let err = replace_file_atomic_fallback(&missing, &dst).unwrap_err();
    assert_eq!(err.kind(), std::io::ErrorKind::NotFound);
    assert_eq!(std::fs::read_to_string(&dst).unwrap(), "second\n");
}

#[test]
fn parse_status_json_rejects_malformed_json() {
    assert!(parse_status_json("{not valid").is_err());
    assert!(parse_status_json("42").is_err());
}

// --- parse_readyz_json ---

#[test]
fn parse_readyz_json_counts_watch_and_peer_conflicts() {
    let raw = r#"{
        "components": { "semantic_search": true },
        "watch": { "conflicts": [{"path": "a.md"}, {"path": "b.md"}] },
        "peer_sync": { "conflicts": [{"path": "c.md"}] }
    }"#;
    let rz = parse_readyz_json(raw).expect("valid readyz");
    assert_eq!(rz.retrieval_mode.as_deref(), Some("hybrid"));
    assert_eq!(rz.sync_conflict_count, 3);

    let fts = r#"{
        "components": { "semantic_search": false },
        "watch": { "conflicts": [] }
    }"#;
    let rz2 = parse_readyz_json(fts).expect("valid fts readyz");
    assert_eq!(rz2.retrieval_mode.as_deref(), Some("fts_only"));
    assert_eq!(rz2.sync_conflict_count, 0);
}

// --- parse_workspaces_json ---

#[test]
fn parse_workspaces_json_handles_object_and_array() {
    let obj = r#"{
        "default_workspace": "work",
        "workspaces": [
            {
                "name": "personal",
                "default": false,
                "pack": "personal-kb",
                "sync": { "kind": "local_folder", "path": "/home/alice/Escurel/personal" },
                "db_exists": true
            },
            {
                "name": "work",
                "default": true,
                "pack": "project-memory",
                "sync": null,
                "db_exists": false
            }
        ]
    }"#;
    let list = parse_workspaces_json(obj).expect("workspace object");
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].name, "personal");
    assert!(!list[0].is_default);
    assert_eq!(
        list[0].sync_path.as_deref(),
        Some("/home/alice/Escurel/personal")
    );
    assert_eq!(list[0].pack.as_deref(), Some("personal-kb"));
    assert!(list[0].db_exists);
    assert_eq!(list[1].name, "work");
    assert!(list[1].is_default);
    assert_eq!(list[1].sync_path, None);
    assert!(!list[1].db_exists);

    let arr = r#"[{"name": "solo", "default": true, "pack": "personal-kb"}]"#;
    let list2 = parse_workspaces_json(arr).expect("workspace array");
    assert_eq!(list2.len(), 1);
    assert_eq!(list2[0].name, "solo");
    assert!(list2[0].is_default);

    assert!(parse_workspaces_json("invalid").is_err());
}

// --- build_init_args & resolve_workspace_folder ---

#[test]
fn build_init_args_and_folder_resolution() {
    assert_eq!(
        build_init_args("personal", "personal-kb", None),
        vec!["init", "--workspace", "personal", "--pack", "personal-kb"]
    );
    assert_eq!(
        build_init_args(
            "work",
            "project-memory",
            Some(Path::new("/home/alice/OneDrive/Escurel/work"))
        ),
        vec![
            "init",
            "--workspace",
            "work",
            "--pack",
            "project-memory",
            "--sync-dir",
            "/home/alice/OneDrive/Escurel/work",
        ]
    );

    let st = DaemonStatus {
        state: DaemonState::Running,
        running: true,
        stale_lock: false,
        listen_url: Some("http://127.0.0.1:8080".to_owned()),
        pid: Some(1),
        active_workspace: Some("personal".to_owned()),
        retrieval_mode: Some("fts_only".to_owned()),
        sync_conflict_count: 0,
        sync_conflict_paths: Vec::new(),
        embedding_provider: None,
        version: None,
        config_path: None,
        data_dir: None,
        config_exists: false,
        initialized: true,
        runner: None,
        workspaces: vec![
            WorkspaceSummary {
                name: "personal".to_owned(),
                is_default: true,
                sync_path: Some("/home/alice/Escurel/personal".to_owned()),
                sync_kind: Some("local_folder".to_owned()),
                pack: Some("personal-kb".to_owned()),
                db_exists: true,
                ready: Some(true),
                retrieval_mode: Some("fts_only".to_owned()),
                sync_conflict_count: 0,
                sync_conflict_paths: Vec::new(),
                ..Default::default()
            },
            WorkspaceSummary {
                name: "work".to_owned(),
                is_default: false,
                sync_path: Some("/home/alice/OneDrive/Escurel/work".to_owned()),
                sync_kind: Some("local_folder".to_owned()),
                pack: Some("project-memory".to_owned()),
                db_exists: true,
                ready: Some(true),
                retrieval_mode: Some("hybrid".to_owned()),
                sync_conflict_count: 0,
                sync_conflict_paths: Vec::new(),
                ..Default::default()
            },
        ],
    };
    assert_eq!(
        resolve_workspace_folder(&st, None),
        Some(PathBuf::from("/home/alice/Escurel/personal"))
    );
    assert_eq!(
        resolve_workspace_folder(&st, Some("work")),
        Some(PathBuf::from("/home/alice/OneDrive/Escurel/work"))
    );
    assert_eq!(resolve_workspace_folder(&st, Some("missing")), None);

    // Tilde expansion across Unix & Windows.
    let unix = map_env(&[("HOME", "/home/alice")]);
    assert_eq!(
        expand_tilde_for("~", TargetOs::Linux, &unix),
        PathBuf::from("/home/alice")
    );
    assert_eq!(
        expand_tilde_for("~/Escurel/personal", TargetOs::Linux, &unix),
        PathBuf::from("/home/alice/Escurel/personal")
    );
    assert_eq!(
        expand_tilde_for("~bob/Escurel", TargetOs::Linux, &unix),
        PathBuf::from("~bob/Escurel")
    );
    assert_eq!(
        expand_tilde_for("/abs/path", TargetOs::Linux, &unix),
        PathBuf::from("/abs/path")
    );
    let empty = map_env(&[]);
    assert_eq!(
        expand_tilde_for("~/Escurel/personal", TargetOs::Linux, &empty),
        PathBuf::from("~/Escurel/personal")
    );
    let win = map_env(&[("USERPROFILE", r"C:\Users\alice")]);
    assert_eq!(
        expand_tilde_for(r"~\Escurel\personal", TargetOs::Windows, &win),
        PathBuf::from(r"C:\Users\alice\Escurel\personal")
    );

    let mut tilde_st = st.clone();
    tilde_st.workspaces[0].sync_path = Some("~/Escurel/personal".to_owned());
    assert_eq!(
        resolve_workspace_folder_for(&tilde_st, Some("personal"), TargetOs::Linux, &unix),
        Some(PathBuf::from("/home/alice/Escurel/personal"))
    );
}

#[test]
fn connect_first_loopback_skips_non_loopback_and_falls_back() {
    use std::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let port = listener.local_addr().unwrap().port();
    let closed_listener = TcpListener::bind("127.0.0.1:0").expect("bind temp");
    let closed_port = closed_listener.local_addr().unwrap().port();
    drop(closed_listener);

    let non_loopback: SocketAddr = "10.0.0.1:8080".parse().unwrap();
    let closed_loopback: SocketAddr = format!("127.0.0.1:{closed_port}").parse().unwrap();
    let live_loopback: SocketAddr = format!("127.0.0.1:{port}").parse().unwrap();

    // Rejects non-loopback-only list.
    assert!(connect_first_loopback([non_loopback], Duration::from_millis(200)).is_none());

    // Skips non-loopback and closed loopback, connects to live loopback.
    let stream = connect_first_loopback(
        [non_loopback, closed_loopback, live_loopback],
        Duration::from_millis(300),
    );
    assert!(stream.is_some(), "expected fallback to live loopback addr");
}

#[cfg(unix)]
#[test]
fn cli_runners_execute_binary_and_parse_output() {
    use std::os::unix::fs::PermissionsExt as _;
    let _guard = CLI_SCRIPT_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());

    let tmp = TempDir::new().expect("tempdir");
    let bin = tmp.path().join("escurel");
    let script = r#"#!/bin/sh
case "$1" in
  status)
echo '{"running":true,"stale_lock":false,"url":"http://127.0.0.1:8080","default_workspace":"personal","workspaces":[{"name":"personal","default":true,"pack":"personal-kb","retrieval_mode":"fts_only","sync":{"kind":"local_folder","path":"/tmp/Escurel/personal"}}]}'
;;
  workspace)
if [ "$2" = "list" ]; then
  echo '{"default_workspace":"personal","workspaces":[{"name":"personal","default":true,"pack":"personal-kb"}]}'
elif [ "$2" = "use" ]; then
  echo "{\"status\":\"ok\",\"active\":\"$3\"}"
fi
;;
  doctor)
echo '{"ok":true,"checks":[{"name":"config","ok":true}]}'
;;
  init)
echo '{"status":"initialized","default_workspace":"personal"}'
;;
  up)
echo '{"status":"started","url":"http://127.0.0.1:8080"}'
;;
  down)
echo '{"status":"stopped"}'
;;
  connect)
echo "{\"status\":\"connected\",\"client\":\"$2\"}"
;;
  backup)
echo '{"status":"backed_up","archive":"/tmp/backup.tar.gz"}'
;;
  --workspace)
if [ "$3" = "backup" ]; then
  echo "{\"status\":\"backed_up\",\"workspace\":\"$2\",\"archive\":\"/tmp/backup.tar.gz\"}"
else
  echo '{"error":"unknown"}' >&2
  exit 1
fi
;;
  *)
echo '{"error":"unknown"}' >&2
exit 1
;;
esac
"#;
    std::fs::write(&bin, script).unwrap();
    let mut perms = std::fs::metadata(&bin).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&bin, perms).unwrap();

    let st = run_status(&bin).expect("run_status");
    assert_eq!(st.state, DaemonState::Running);
    assert_eq!(st.active_workspace.as_deref(), Some("personal"));

    let ws = run_workspaces(&bin).expect("run_workspaces");
    assert_eq!(ws.len(), 1);
    assert_eq!(ws[0].name, "personal");

    assert_eq!(run_workspace_use(&bin, "work").unwrap()["active"], "work");
    assert_eq!(run_doctor(&bin).unwrap()["ok"], true);
    assert_eq!(
        run_init(&bin, "personal", "personal-kb", None).unwrap()["status"],
        "initialized"
    );
    assert_eq!(run_up(&bin).unwrap()["status"], "started");
    assert_eq!(run_down(&bin).unwrap()["status"], "stopped");
    assert_eq!(
        run_connect(&bin, ClientTarget::Vscode).unwrap()["client"],
        "vscode"
    );
    let backup = run_backup(&bin, Some("personal")).unwrap();
    assert_eq!(backup["status"], "backed_up");
    assert_eq!(backup["workspace"], "personal");
    assert!(run_cli(&bin, &["bogus".to_owned()]).is_err());
}

#[test]
fn enrich_status_with_readyz_fetches_loopback_conflicts() {
    use std::net::TcpListener;
    use std::thread;

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let port = listener.local_addr().unwrap().port();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let mut req = [0u8; 512];
        let _ = stream.read(&mut req);
        let body = r#"{"components":{"semantic_search":true},"watch":{"conflicts":[{"path":"conflict1.md"}]},"peer_sync":{"conflicts":[{"path":"conflict2.md"}]}}"#;
        let resp = format!(
            "HTTP/1.0 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(resp.as_bytes()).unwrap();
    });

    let mut st = DaemonStatus {
        state: DaemonState::Running,
        running: true,
        stale_lock: false,
        listen_url: Some(format!("http://127.0.0.1:{port}")),
        pid: Some(99),
        active_workspace: Some("personal".to_owned()),
        retrieval_mode: None,
        sync_conflict_count: 0,
        sync_conflict_paths: Vec::new(),
        embedding_provider: None,
        version: None,
        config_path: None,
        data_dir: None,
        config_exists: false,
        initialized: true,
        runner: None,
        workspaces: vec![WorkspaceSummary {
            name: "personal".to_owned(),
            is_default: true,
            sync_path: None,
            sync_kind: None,
            pack: Some("personal-kb".to_owned()),
            db_exists: true,
            ready: Some(true),
            retrieval_mode: None,
            sync_conflict_count: 0,
            sync_conflict_paths: Vec::new(),
            ..Default::default()
        }],
    };

    enrich_status_with_readyz(&mut st);
    server.join().unwrap();
    assert_eq!(st.sync_conflict_count, 2);
    assert_eq!(st.workspaces[0].sync_conflict_count, 2);
    assert_eq!(st.retrieval_mode.as_deref(), Some("hybrid"));

    // Non-loopback URL must be skipped cleanly.
    assert!(parse_loopback_http_host_port("https://escurel.example.com").is_none());
    assert!(parse_loopback_http_host_port("http://10.0.0.1:8080").is_none());
    assert_eq!(
        parse_loopback_http_host_port("http://127.0.0.1:8080"),
        Some(("127.0.0.1".to_owned(), 8080))
    );
    assert_eq!(
        parse_loopback_http_host_port("http://[::1]:8080"),
        Some(("::1".to_owned(), 8080))
    );
}

// --- P1 #2: workspace add, ingest, embedding set ---

#[test]
fn build_workspace_add_args_with_and_without_sync_dir() {
    assert_eq!(
        build_workspace_add_args("work", "project-memory", None),
        vec!["workspace", "add", "work", "--pack", "project-memory"]
    );
    assert_eq!(
        build_workspace_add_args(
            "notes",
            "personal-kb",
            Some(Path::new("/home/alice/OneDrive/Escurel/notes"))
        ),
        vec![
            "workspace",
            "add",
            "notes",
            "--pack",
            "personal-kb",
            "--sync-dir",
            "/home/alice/OneDrive/Escurel/notes",
        ]
    );
}

// --- P1 #2: clickable sync conflict paths ---

#[test]
fn parse_readyz_json_extracts_sync_conflict_paths() {
    let raw = r#"{
        "components": { "semantic_search": true },
        "watch": {
            "conflicts": [
                { "path": "markdown/instances/note/a.conflict.md", "base_path": "markdown/instances/note/a.md", "kind": "onedrive" },
                { "path": "markdown/instances/note/b.conflict.md", "kind": "dropbox" }
            ]
        },
        "peer_sync": {
            "conflicts": [
                { "conflict_remote_path": "markdown/instances/decision/c.conflict-mac.md", "remote_path": "markdown/instances/decision/c.md" },
                { "path": "markdown/instances/note/a.conflict.md" }
            ]
        }
    }"#;
    let rz = parse_readyz_json(raw).expect("valid readyz with conflict paths");
    assert_eq!(rz.retrieval_mode.as_deref(), Some("hybrid"));
    assert_eq!(rz.sync_conflict_count, 4);
    assert_eq!(
        rz.sync_conflict_paths,
        vec![
            "markdown/instances/note/a.conflict.md",
            "markdown/instances/note/b.conflict.md",
            "markdown/instances/decision/c.conflict-mac.md",
        ]
    );
}

#[test]
fn enrich_status_with_readyz_merges_conflict_paths() {
    use std::net::TcpListener;
    use std::thread;

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let port = listener.local_addr().unwrap().port();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let mut req = [0u8; 512];
        let _ = stream.read(&mut req);
        let body = r#"{"components":{"semantic_search":false},"watch":{"conflicts":[{"path":"notes/alpha.conflict.md"}]},"peer_sync":{"conflicts":[{"conflict_remote_path":"notes/beta.conflict.md"}]}}"#;
        let resp = format!(
            "HTTP/1.0 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(resp.as_bytes()).unwrap();
    });

    let mut st = DaemonStatus {
        state: DaemonState::Running,
        running: true,
        stale_lock: false,
        listen_url: Some(format!("http://127.0.0.1:{port}")),
        pid: Some(42),
        active_workspace: Some("personal".to_owned()),
        retrieval_mode: None,
        sync_conflict_count: 0,
        sync_conflict_paths: Vec::new(),
        embedding_provider: None,
        version: None,
        config_path: None,
        data_dir: None,
        config_exists: false,
        initialized: true,
        runner: None,
        workspaces: vec![WorkspaceSummary {
            name: "personal".to_owned(),
            is_default: true,
            sync_path: Some("/home/alice/Escurel/personal".to_owned()),
            sync_kind: Some("local_folder".to_owned()),
            pack: Some("personal-kb".to_owned()),
            db_exists: true,
            ready: Some(true),
            retrieval_mode: None,
            sync_conflict_count: 0,
            sync_conflict_paths: Vec::new(),
            ..Default::default()
        }],
    };

    enrich_status_with_readyz(&mut st);
    server.join().unwrap();
    assert_eq!(st.sync_conflict_count, 2);
    assert_eq!(
        st.workspaces[0].sync_conflict_paths,
        vec!["notes/alpha.conflict.md", "notes/beta.conflict.md"]
    );
    assert_eq!(
        st.sync_conflict_paths,
        vec!["notes/alpha.conflict.md", "notes/beta.conflict.md"]
    );
}

// --- P1 #5 / P2 #1: version comparison & update check ---

#[test]
fn compare_versions_handles_calver_semver_and_v_prefix() {
    use std::cmp::Ordering;

    assert_eq!(compare_versions("2026.12.19", "2026.12.20"), Ordering::Less);
    assert_eq!(
        compare_versions("2026.12.20", "2026.12.19"),
        Ordering::Greater
    );
    assert_eq!(
        compare_versions("v2026.12.20", "2026.12.20"),
        Ordering::Equal
    );
    assert_eq!(compare_versions("1.0.0", "2026.12.20"), Ordering::Less);
    assert_eq!(compare_versions("2026.12.20", "v1.0.0"), Ordering::Greater);
    assert_eq!(compare_versions("v1.0", "1.0.0"), Ordering::Equal);
    assert_eq!(compare_versions("1.0.0-rc.1", "1.0.0"), Ordering::Less);
    assert_eq!(compare_versions("1.0.0", "1.0.0-rc.1"), Ordering::Greater);
    assert_eq!(compare_versions("1.2.9", "1.2.10"), Ordering::Less);
}

#[test]
fn check_latest_release_version_loopback_mock_and_offline() {
    use std::net::TcpListener;
    use std::thread;

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback");
    let port = listener.local_addr().unwrap().port();
    let server = thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("accept");
        let mut req = [0u8; 512];
        let _ = stream.read(&mut req);
        let body = r#"{"tag_name":"v2026.12.20","html_url":"https://github.com/DataZooDE/escurel/releases/tag/v2026.12.20"}"#;
        let resp = format!(
            "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
            body.len()
        );
        stream.write_all(resp.as_bytes()).unwrap();
    });

    let url = format!("http://127.0.0.1:{port}/repos/DataZooDE/escurel/releases/latest");
    let res = check_latest_release_version_with_current("1.0.0", Some(&url));
    server.join().unwrap();
    assert_eq!(res.current_version, "1.0.0");
    assert_eq!(res.latest_version.as_deref(), Some("v2026.12.20"));
    assert!(res.update_available);
    assert_eq!(
        res.release_url.as_deref(),
        Some("https://github.com/DataZooDE/escurel/releases/tag/v2026.12.20")
    );
    assert!(res.error.is_none());

    // Offline / unreachable port returns graceful error without panicking.
    let closed_listener = TcpListener::bind("127.0.0.1:0").expect("bind temp");
    let closed_port = closed_listener.local_addr().unwrap().port();
    drop(closed_listener);
    let offline_url = format!("http://127.0.0.1:{closed_port}/latest");
    let offline = check_latest_release_version_with_current("1.0.0", Some(&offline_url));
    assert!(!offline.update_available);
    assert!(offline.latest_version.is_none());
    assert!(offline.error.is_some());
}

#[cfg(unix)]
#[test]
fn cli_runners_workspace_add_ingest_and_embedding_fallback() {
    use std::os::unix::fs::PermissionsExt as _;
    let _guard = CLI_SCRIPT_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());

    let tmp = TempDir::new().expect("tempdir");
    let bin = tmp.path().join("escurel");
    let script = r#"#!/bin/sh
case "$1" in
  workspace)
if [ "$2" = "add" ]; then
  echo "{\"status\":\"added\",\"workspace\":\"$3\"}"
fi
;;
  ingest)
echo '{"ingested":2,"failed":0}'
;;
  embedding)
if [ "$2" = "set" ]; then
  echo '{"provider":"gemini","restart_required":true}'
fi
;;
  *)
echo "error: unrecognized subcommand '$1'" >&2
exit 2
;;
esac
"#;
    std::fs::write(&bin, script).unwrap();
    let mut perms = std::fs::metadata(&bin).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&bin, perms).unwrap();

    let added = run_workspace_add(&bin, "work", "project-memory", None).unwrap();
    assert_eq!(added["workspace"], "work");

    let ing = run_ingest(&bin, &[PathBuf::from("/tmp/a.md")]).unwrap();
    assert_eq!(ing["ingested"], 2);
    assert!(run_ingest(&bin, &[]).is_err());

    let emb = run_embedding_set(&bin, "gemini", None, None).unwrap();
    assert_eq!(emb["provider"], "gemini");

    // Older CLI lacking `embedding` subcommand yields a clear friendly fallback error.
    let old_bin = tmp.path().join("escurel-old");
    std::fs::write(
        &old_bin,
        "#!/bin/sh\necho \"error: unrecognized subcommand 'embedding'\" >&2\nexit 2\n",
    )
    .unwrap();
    let mut perms2 = std::fs::metadata(&old_bin).unwrap().permissions();
    perms2.set_mode(0o755);
    std::fs::set_permissions(&old_bin, perms2).unwrap();
    let err = run_embedding_set(&old_bin, "openai", None, None).unwrap_err();
    assert!(
        err.message.to_ascii_lowercase().contains("upgrade")
            || err.message.to_ascii_lowercase().contains("config.toml"),
        "expected friendly fallback message, got: {}",
        err.message
    );
}

// --- P0-5: launch-at-login daemon autostart ---

#[test]
fn should_autostart_daemon_starts_only_when_initialized_enabled_and_not_running() {
    let mk = |initialized: bool, state: DaemonState| DaemonStatus {
        state,
        running: state == DaemonState::Running,
        stale_lock: state == DaemonState::Stale,
        listen_url: None,
        pid: None,
        active_workspace: initialized.then(|| "personal".to_owned()),
        retrieval_mode: None,
        sync_conflict_count: 0,
        sync_conflict_paths: Vec::new(),
        embedding_provider: None,
        version: None,
        config_path: None,
        data_dir: None,
        config_exists: false,
        initialized,
        workspaces: Vec::new(),
        runner: None,
    };

    let stopped = mk(true, DaemonState::Stopped);
    let stale = mk(true, DaemonState::Stale);
    let running = mk(true, DaemonState::Running);
    let uninit = mk(false, DaemonState::Stopped);

    assert!(should_autostart_daemon(Some(&stopped), true));
    assert!(should_autostart_daemon(Some(&stale), true));
    assert!(!should_autostart_daemon(Some(&running), true));
    assert!(!should_autostart_daemon(Some(&uninit), true));
    assert!(!should_autostart_daemon(Some(&stopped), false));
    assert!(!should_autostart_daemon(None, true));
}

#[test]
fn default_data_dir_for_matches_os_conventions() {
    let mac = map_env(&[("HOME", "/Users/alice")]);
    assert_eq!(
        default_data_dir_for(TargetOs::MacOs, &mac),
        Some(PathBuf::from(
            "/Users/alice/Library/Application Support/escurel"
        ))
    );

    let linux_xdg = map_env(&[("XDG_DATA_HOME", "/custom/xdg"), ("HOME", "/home/alice")]);
    assert_eq!(
        default_data_dir_for(TargetOs::Linux, &linux_xdg),
        Some(PathBuf::from("/custom/xdg/escurel"))
    );

    let linux_home = map_env(&[("HOME", "/home/alice")]);
    assert_eq!(
        default_data_dir_for(TargetOs::Linux, &linux_home),
        Some(PathBuf::from("/home/alice/.local/share/escurel"))
    );

    let win = map_env(&[("LOCALAPPDATA", r"C:\Users\alice\AppData\Local")]);
    assert_eq!(
        default_data_dir_for(TargetOs::Windows, &win),
        Some(PathBuf::from(r"C:\Users\alice\AppData\Local").join("escurel"))
    );

    let empty = map_env(&[]);
    assert_eq!(default_data_dir_for(TargetOs::MacOs, &empty), None);
    assert_eq!(default_data_dir_for(TargetOs::Linux, &empty), None);
    assert_eq!(default_data_dir_for(TargetOs::Windows, &empty), None);
}

#[test]
fn build_restore_and_uninstall_dry_run_args() {
    let archive = Path::new("/tmp/backup.tar.gz");
    assert_eq!(
        build_restore_args(archive, None, false),
        vec!["restore", "/tmp/backup.tar.gz"]
    );
    assert_eq!(
        build_restore_args(archive, Some("work"), true),
        vec![
            "--workspace",
            "work",
            "restore",
            "/tmp/backup.tar.gz",
            "--force",
        ]
    );
    assert_eq!(
        build_uninstall_dry_run_args(),
        vec!["uninstall", "--dry-run"]
    );
}

#[cfg(unix)]
#[test]
fn cli_runners_embedding_api_key_file_restore_and_uninstall_dry_run() {
    use std::os::unix::fs::PermissionsExt as _;
    let _guard = CLI_SCRIPT_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());

    let tmp = TempDir::new().expect("tempdir");
    let bin = tmp.path().join("escurel");
    let script = r#"#!/bin/sh
echo "{\"args\":\"$*\"}"
"#;
    std::fs::write(&bin, script).unwrap();
    let mut perms = std::fs::metadata(&bin).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&bin, perms).unwrap();

    let key = Path::new("/tmp/gemini.key");
    let emb = run_embedding_set(&bin, "gemini", Some("text-embedding-004"), Some(key)).unwrap();
    assert_eq!(
        emb["args"],
        "embedding set --provider gemini --model text-embedding-004 --api-key-file /tmp/gemini.key"
    );

    let rest = run_restore(&bin, Path::new("/tmp/b.tar.gz"), Some("work"), true).unwrap();
    assert_eq!(
        rest["args"],
        "--workspace work restore /tmp/b.tar.gz --force"
    );

    let uninst = run_uninstall_dry_run(&bin).unwrap();
    assert_eq!(uninst["args"], "uninstall --dry-run");
}

#[test]
fn nearest_existing_path_walks_up_to_existing_ancestor() {
    let tmp = TempDir::new().expect("tempdir");
    let existing_dir = tmp.path().join("markdown/instances");
    std::fs::create_dir_all(&existing_dir).unwrap();
    let existing_file = existing_dir.join("a.md");
    std::fs::write(&existing_file, "ok").unwrap();

    assert_eq!(
        nearest_existing_path(&existing_file),
        Some(existing_file.clone())
    );
    let vanished_conflict = existing_dir.join("sub/resolved.conflict.md");
    assert_eq!(
        nearest_existing_path(&vanished_conflict),
        Some(existing_dir)
    );
    assert_eq!(
        nearest_existing_path(Path::new("nonexistent-rel/file.md")),
        None
    );
}

// --- CLI failure text (UI-03) ---

#[test]
fn sanitize_cli_failure_decodes_strips_redacts_and_caps() {
    let raw = "{\"error\":\"\\u001b[31mserver did not start\\u001b[0m\\nmore log\\nError: provider rejected sk-abcdefghijklmnop\"}";
    let msg = sanitize_cli_failure(raw);
    assert_eq!(
        msg,
        "server did not start — Error: provider rejected [REDACTED]"
    );

    let nested = sanitize_cli_failure("noise line\n{\"error\":{\"message\":\"port in use\"}}");
    assert_eq!(nested, "port in use");

    let long = sanitize_cli_failure(&"é".repeat(5_000));
    assert_eq!(long.chars().count(), CLI_FAILURE_MAX_CHARS);
    assert!(long.ends_with('…'));

    assert_eq!(
        sanitize_cli_failure("boom\nCaused by:\n    0: address in use"),
        "boom — 0: address in use"
    );
    assert_eq!(
        sanitize_cli_failure(
            "escurel-server exited prematurely (exit 1):\nstarting\n{\"level\":\"ERROR\",\"msg\":\"unknown model\"}"
        ),
        "escurel-server exited prematurely (exit 1): unknown model"
    );
    assert!(!sanitize_cli_failure(" \n ").is_empty());
}

#[cfg(unix)]
#[test]
fn failing_cli_returns_a_sanitized_message() {
    let _guard = CLI_SCRIPT_TEST_LOCK
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let tmp = TempDir::new().unwrap();
    let bin = tmp.path().join("escurel");
    write_script(
        &bin,
        "#!/bin/sh\nprintf '{\"error\":\"\\\\u001b[31mcannot start\\\\u001b[0m\\\\nlog line\"}' >&2\nexit 1\n",
    );
    assert_eq!(run_up(&bin).unwrap_err().message, "cannot start");
}

// --- WebView privileges (UI-37) ---

#[test]
fn webview_capabilities_and_csp_are_minimal() {
    let caps: Value =
        serde_json::from_str(include_str!("../../../capabilities/default.json")).unwrap();
    assert_eq!(caps["permissions"], serde_json::json!(["core:default"]));
    let conf: Value = serde_json::from_str(include_str!("../../../tauri.conf.json")).unwrap();
    let csp = conf["app"]["security"]["csp"].as_str().unwrap();
    for directive in [
        "object-src 'none'",
        "base-uri 'none'",
        "form-action 'none'",
        "frame-ancestors 'none'",
    ] {
        assert!(csp.contains(directive), "missing {directive}");
    }
    assert!(!csp.contains("unsafe"));
}

#[cfg(unix)]
#[test]
fn open_path_accepts_only_known_roots() {
    let tmp = TempDir::new().unwrap();
    let root = tmp.path().join("data");
    let outside = tmp.path().join("outside");
    std::fs::create_dir_all(root.join("logs")).unwrap();
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::write(root.join("logs/server.log"), "x").unwrap();
    std::fs::write(outside.join("run.sh"), "x").unwrap();
    std::os::unix::fs::symlink(&outside, root.join("link")).unwrap();
    let roots = vec![root.clone()];

    let log = root.join("logs/server.log");
    assert_eq!(resolve_openable_path(&log, &roots).unwrap(), log);
    // A missing file falls back to the closest folder inside the root.
    assert_eq!(
        resolve_openable_path(&root.join("logs/gone.log"), &roots).unwrap(),
        root.join("logs")
    );
    for bad in [
        outside.join("run.sh"),
        root.join("../outside/run.sh"),
        root.join("link/run.sh"),
        PathBuf::from("relative"),
        tmp.path().join("nowhere"),
    ] {
        assert!(
            resolve_openable_path(&bad, &roots).is_err(),
            "{}",
            bad.display()
        );
    }
    assert!(resolve_openable_path(&log, &[PathBuf::from("/")]).is_err());

    assert!(resolve_openable_folder(&root.join("logs"), &roots).is_ok());
    assert!(resolve_openable_folder(&log, &roots).is_err());
    assert!(resolve_openable_folder(&root.join("logs/gone"), &roots).is_err());
}

#[cfg(unix)]
#[test]
fn run_cli_returns_promptly_when_grandchild_keeps_stdio_open() {
    use std::os::unix::fs::PermissionsExt as _;

    let tmp = TempDir::new().unwrap();
    let script = tmp.path().join("fake-escurel.sh");
    std::fs::write(&script, "#!/bin/sh\nsleep 15 &\necho ok\nexit 0\n").unwrap();
    let mut perms = std::fs::metadata(&script).unwrap().permissions();
    perms.set_mode(0o755);
    std::fs::set_permissions(&script, perms).unwrap();

    let started = std::time::Instant::now();
    let out = run_cli(&script, &[]).unwrap();
    assert_eq!(out, "ok\n");
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "run_cli blocked on grandchild holding stdio open ({:?})",
        started.elapsed()
    );
}
