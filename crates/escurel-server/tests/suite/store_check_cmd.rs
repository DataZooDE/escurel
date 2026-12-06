//! `escurel-server store-check`: the check of a remote folder before a
//! deployment switches to it. Through the real binary against the fake
//! remote store (exit codes, the one JSON line, nothing claimed, no data
//! directory), and in-process against both store clients' local test servers
//! (with `--features graph-store` / `drive-store`).

use std::path::Path;
use std::process::Command;
use std::sync::Arc;

use escurel_mirror::{Mirror, MirrorOptions, MirrorScope};
use escurel_storage::remote::fake::FakeRemoteStore;
use escurel_storage::{Key, RemoteStore};
use serde_json::Value;

/// Run the binary with exactly `env` (and `args` after `store-check`):
/// exit code and the parsed stdout line.
fn store_check(env: &[(&str, &str)], args: &[&str]) -> (i32, Value) {
    use assert_cmd::cargo::CommandCargoExt as _;
    let mut cmd = Command::cargo_bin("escurel-server").unwrap();
    // Only the server's own settings are cleared: the rest of the
    // environment stays (a build linked against a downloaded shared
    // library finds it through `LD_LIBRARY_PATH`).
    for (k, _) in std::env::vars_os() {
        if k.to_string_lossy().starts_with("ESCUREL_") {
            cmd.env_remove(k);
        }
    }
    cmd.arg("store-check").args(args);
    for (k, v) in env {
        cmd.env(k, v);
    }
    let out = cmd.output().unwrap();
    let stdout = String::from_utf8(out.stdout).unwrap();
    let lines: Vec<&str> = stdout.lines().collect();
    assert_eq!(
        lines.len(),
        1,
        "exactly one line, got {stdout:?} (exit {:?}, stderr {:?})",
        out.status.code(),
        String::from_utf8_lossy(&out.stderr)
    );
    let json: Value = serde_json::from_str(lines[0]).unwrap();
    for key in [
        "ok",
        "target",
        "folder",
        "foreign_files",
        "probe",
        "code",
        "message",
    ] {
        assert!(json.get(key).is_some(), "{key} missing in {json}");
    }
    (out.status.code().unwrap(), json)
}

/// Claim the fake folder at `dir` for `instance`, as a server start would.
async fn claim(fake_dir: &Path, tenant_dir: &Path, instance: &str) {
    let remote: Arc<dyn RemoteStore> = Arc::new(FakeRemoteStore::open_dir(fake_dir).unwrap());
    let m = Mirror::open(
        tenant_dir,
        "default",
        MirrorScope::new(["customer"]),
        remote,
        MirrorOptions {
            service_editor: Some(FakeRemoteStore::SERVICE_EDITOR.to_owned()),
            instance_id: Some(instance.to_owned()),
            ..MirrorOptions::default()
        },
    )
    .unwrap();
    m.start().await.unwrap();
}

#[tokio::test]
async fn the_fake_folder_is_checked_without_claiming_it() {
    let tmp = tempfile::tempdir().unwrap();
    let fake = tmp.path().join("remote");
    std::fs::create_dir_all(&fake).unwrap();
    let fake_s = fake.to_str().unwrap().to_owned();
    let data = tmp.path().join("no-data-dir");
    let data_s = data.to_str().unwrap().to_owned();
    let base = [
        ("ESCUREL_MIRROR_REMOTE", "fake"),
        ("ESCUREL_MIRROR_KINDS", "customer"),
        ("ESCUREL_MIRROR_FAKE_DIR", fake_s.as_str()),
        ("ESCUREL_SERVER_DATA_DIR", data_s.as_str()),
    ];

    let (code, json) = store_check(&base, &[]);
    assert_eq!(code, 0, "{json}");
    assert_eq!(json["ok"], true);
    assert_eq!(json["folder"], "empty");
    assert_eq!(json["probe"], "passed");
    assert_eq!(json["code"], "ready");
    assert!(!data.exists(), "no data directory is made");
    let remote = FakeRemoteStore::open_dir(&fake).unwrap();
    assert!(
        remote.paths().is_empty(),
        "nothing claimed, the probe cleaned up"
    );

    // Another deployment claims the folder; this one has no instance yet.
    claim(&fake, &tmp.path().join("other"), "inst-other").await;
    let (code, json) = store_check(&base, &[]);
    assert_eq!(code, 1, "{json}");
    assert_eq!(json["folder"], "other_owner");
    assert_eq!(json["probe"], "skipped");
    assert_eq!(json["code"], "other_owner");

    // With that deployment's instance file it is ours, and stays as it was.
    let id_file = tmp.path().join("instance-id");
    std::fs::write(&id_file, "inst-other\n").unwrap();
    let id_s = id_file.to_str().unwrap().to_owned();
    let mut ours = base.to_vec();
    ours.push(("ESCUREL_MIRROR_INSTANCE_FILE", id_s.as_str()));
    let marker = Key::new("default", escurel_mirror::MARKER_PATH).unwrap();
    let before = FakeRemoteStore::open_dir(&fake).unwrap().head_body(&marker);
    let (code, json) = store_check(&ours, &[]);
    assert_eq!(code, 0, "{json}");
    assert_eq!(json["folder"], "ours");
    assert_eq!(
        FakeRemoteStore::open_dir(&fake).unwrap().head_body(&marker),
        before
    );

    // A foreign file in a folder nobody claimed.
    let fresh = tmp.path().join("fresh");
    std::fs::create_dir_all(&fresh).unwrap();
    FakeRemoteStore::open_dir(&fresh).unwrap().edit(
        &Key::new("default", "notes.txt").unwrap(),
        "a note",
        None,
    );
    let fresh_s = fresh.to_str().unwrap().to_owned();
    let mut foreign = base.to_vec();
    foreign[2] = ("ESCUREL_MIRROR_FAKE_DIR", fresh_s.as_str());
    let (code, json) = store_check(&foreign, &[]);
    assert_eq!(code, 1, "{json}");
    assert_eq!(json["folder"], "foreign_files");
    assert_eq!(json["foreign_files"], 1);
    assert_eq!(json["probe"], "skipped", "nothing written there");
}

#[test]
fn usage_and_configuration_errors_exit_2() {
    let (code, json) = store_check(&[], &[]);
    assert_eq!((code, json["code"].as_str()), (2, Some("config")), "{json}");
    assert!(
        json["message"]
            .as_str()
            .unwrap()
            .contains("ESCUREL_MIRROR_REMOTE")
    );
    let (code, json) = store_check(
        &[
            ("ESCUREL_MIRROR_REMOTE", "fake"),
            ("ESCUREL_MIRROR_KINDS", "customer"),
        ],
        &[],
    );
    assert_eq!((code, json["code"].as_str()), (2, Some("config")), "{json}");
    assert!(
        json["message"]
            .as_str()
            .unwrap()
            .contains("ESCUREL_MIRROR_FAKE_DIR")
    );
    let (code, json) = store_check(&[], &["--folder", "x"]);
    assert_eq!((code, json["code"].as_str()), (2, Some("usage")), "{json}");
}

/// The in-process check with `env`.
#[cfg(any(feature = "graph-store", feature = "drive-store"))]
async fn run(env: &[(&str, String)]) -> (u8, Value) {
    let map: std::collections::HashMap<String, String> = env
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect();
    let env = move |k: &str| map.get(k).cloned();
    escurel_server::store_check::run(&[], &env).await
}

#[cfg(feature = "graph-store")]
#[tokio::test]
async fn graph_the_mock_document_library_is_empty_then_another_deployments() {
    use escurel_storage::remote::graph::GraphStore;
    use escurel_storage::remote::graph::mock::{self, MockGraph};
    let graph = MockGraph::start().await;
    let dir = tempfile::tempdir().unwrap();
    let client = graph.config(dir.path());
    let env = vec![
        ("ESCUREL_MIRROR_REMOTE", "graph".to_owned()),
        ("ESCUREL_MIRROR_KINDS", "customer".to_owned()),
        (
            "ESCUREL_MIRROR_IDENTITY_NAMESPACE",
            mock::NAMESPACE.to_owned(),
        ),
        ("ESCUREL_MIRROR_GRAPH_TENANT_ID", mock::TENANT_ID.to_owned()),
        ("ESCUREL_MIRROR_GRAPH_CLIENT_ID", mock::CLIENT_ID.to_owned()),
        ("ESCUREL_MIRROR_GRAPH_DRIVE_ID", mock::DRIVE_ID.to_owned()),
        ("ESCUREL_MIRROR_GRAPH_FOLDER", mock::FOLDER.to_owned()),
        (
            "ESCUREL_MIRROR_GRAPH_CERT_FILE",
            client.credentials.certificate_file.display().to_string(),
        ),
        (
            "ESCUREL_MIRROR_GRAPH_KEY_FILE",
            client.credentials.private_key_file.display().to_string(),
        ),
        ("ESCUREL_MIRROR_GRAPH_URL", client.graph_url.clone()),
        ("ESCUREL_MIRROR_GRAPH_LOGIN_URL", client.login_url.clone()),
        (
            "ESCUREL_SERVER_DATA_DIR",
            dir.path().join("data").display().to_string(),
        ),
    ];
    let (code, json) = run(&env).await;
    assert_eq!(code, 0, "{json}");
    assert_eq!(
        (json["folder"].as_str(), json["probe"].as_str()),
        (Some("empty"), Some("passed"))
    );

    let remote: Arc<dyn RemoteStore> = Arc::new(GraphStore::new(client).unwrap());
    let m = Mirror::open(
        &dir.path().join("other"),
        "default",
        MirrorScope::new(["customer"]),
        remote,
        MirrorOptions {
            identity_namespace: Some(mock::NAMESPACE.to_owned()),
            instance_id: Some("inst-other".to_owned()),
            ..MirrorOptions::default()
        },
    )
    .unwrap();
    m.start().await.unwrap();
    let (code, json) = run(&env).await;
    assert_eq!(code, 1, "{json}");
    assert_eq!(json["folder"], "other_owner");
}

#[cfg(feature = "drive-store")]
#[tokio::test]
async fn drive_the_mock_shared_drive_is_empty_then_another_deployments() {
    use escurel_storage::remote::drive::DriveStore;
    use escurel_storage::remote::drive::mock::{self, MockDrive};
    let dir = tempfile::tempdir().unwrap();
    let drive = MockDrive::start(dir.path()).await;
    let client = drive.config();
    let env = vec![
        ("ESCUREL_MIRROR_REMOTE", "drive".to_owned()),
        ("ESCUREL_MIRROR_KINDS", "customer".to_owned()),
        (
            "ESCUREL_MIRROR_IDENTITY_NAMESPACE",
            mock::NAMESPACE.to_owned(),
        ),
        ("ESCUREL_MIRROR_DRIVE_ID", mock::DRIVE_ID.to_owned()),
        ("ESCUREL_MIRROR_DRIVE_FOLDER_ID", mock::FOLDER_ID.to_owned()),
        (
            "ESCUREL_MIRROR_DRIVE_KEY_FILE",
            drive.key_file().display().to_string(),
        ),
        ("ESCUREL_MIRROR_DRIVE_API_BASE", client.api_base.clone()),
        (
            "ESCUREL_SERVER_DATA_DIR",
            dir.path().join("data").display().to_string(),
        ),
    ];
    let (code, json) = run(&env).await;
    assert_eq!(code, 0, "{json}");
    assert_eq!(
        (json["folder"].as_str(), json["probe"].as_str()),
        (Some("empty"), Some("passed"))
    );

    let store = DriveStore::open(client).unwrap();
    let service = store.service_editor().to_owned();
    let m = Mirror::open(
        &dir.path().join("other"),
        "default",
        MirrorScope::new(["customer"]),
        Arc::new(store),
        MirrorOptions {
            identity_namespace: Some(mock::NAMESPACE.to_owned()),
            service_editor: Some(service),
            codec: Arc::new(escurel_mirror::FencedFieldsCodec),
            instance_id: Some("inst-other".to_owned()),
            ..MirrorOptions::default()
        },
    )
    .unwrap();
    m.start().await.unwrap();
    let (code, json) = run(&env).await;
    assert_eq!(code, 1, "{json}");
    assert_eq!(json["folder"], "other_owner");
}
