//! The check of a remote folder before a deployment switches to it
//! (`check_folder`, behind `escurel-server store-check`): whose the folder
//! is, the probe, and that the check changes nothing but its own test file.
//! Against the fake, and against both store clients' local test servers.

use std::sync::Arc;
use std::time::Duration;

use escurel_mirror::{
    Access, FolderState, MARKER_PATH, Mirror, MirrorOptions, MirrorScope, ProbeState, check_folder,
};
use escurel_storage::remote::fake::FakeRemoteStore;
use escurel_storage::{Key, RemoteStore};

const TENANT: &str = "acme";
const TIMEOUT: Duration = Duration::from_secs(5);

fn options(instance: &str) -> MirrorOptions {
    MirrorOptions {
        remote_timeout: TIMEOUT,
        service_editor: Some(FakeRemoteStore::SERVICE_EDITOR.to_owned()),
        instance_id: Some(instance.to_owned()),
        ..MirrorOptions::default()
    }
}

async fn claim(dir: &std::path::Path, remote: Arc<dyn RemoteStore>, opts: MirrorOptions) {
    let m = Mirror::open(dir, TENANT, MirrorScope::new(["customer"]), remote, opts).unwrap();
    assert_eq!(m.start().await.unwrap().access, Access::Writable);
}

#[tokio::test]
async fn an_empty_folder_is_ready_and_the_check_leaves_nothing_behind() {
    let fake = FakeRemoteStore::new();
    let c = check_folder(&fake, TENANT, None, TIMEOUT).await;
    assert!(c.ok, "{c:?}");
    assert_eq!(
        (c.folder, c.probe, c.code.as_str()),
        (FolderState::Empty, ProbeState::Passed, "ready")
    );
    assert_eq!(c.foreign_files, 0);
    assert!(fake.paths().is_empty(), "no marker, no test file");
    let json = serde_json::to_value(&c).unwrap();
    assert_eq!(json["folder"], "empty");
    assert_eq!(json["probe"], "passed");
}

#[tokio::test]
async fn a_folder_this_deployment_owns_is_ready_and_its_marker_stays_as_it_is() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Arc::new(FakeRemoteStore::new());
    claim(dir.path(), Arc::clone(&fake) as _, options("inst-a")).await;
    let marker = Key::new(TENANT, MARKER_PATH).unwrap();
    let before = fake.head_body(&marker).unwrap();
    let versions = fake.version_count(&marker);
    fake.edit(
        &Key::new(TENANT, "customer/acme.md").unwrap(),
        "---\nid: acme\n---\n",
        None,
    );

    let c = check_folder(fake.as_ref(), TENANT, Some("inst-a"), TIMEOUT).await;
    assert!(c.ok, "{c:?}");
    assert_eq!((c.folder, c.code.as_str()), (FolderState::Ours, "ready"));
    assert_eq!(c.foreign_files, 1, "its pages count as files");
    assert_eq!(fake.head_body(&marker).unwrap(), before, "not claimed");
    assert_eq!(fake.version_count(&marker), versions);
    assert_eq!(fake.paths(), ["customer/acme.md", MARKER_PATH]);
}

#[tokio::test]
async fn another_deployments_folder_is_not_usable_and_is_not_written_to() {
    let dir = tempfile::tempdir().unwrap();
    let fake = Arc::new(FakeRemoteStore::new());
    claim(dir.path(), Arc::clone(&fake) as _, options("inst-a")).await;
    let writes = fake.write_calls();
    for instance in [Some("inst-b"), None] {
        let c = check_folder(fake.as_ref(), TENANT, instance, TIMEOUT).await;
        assert!(!c.ok, "{c:?}");
        assert_eq!(
            (c.folder, c.probe, c.code.as_str()),
            (FolderState::OtherOwner, ProbeState::Skipped, "other_owner")
        );
        assert!(c.message.contains("another installation"), "{c:?}");
    }
    assert_eq!(fake.write_calls(), writes, "the probe never ran there");
}

#[tokio::test]
async fn a_folder_with_files_and_no_marker_is_not_usable_and_not_written_to() {
    let fake = FakeRemoteStore::new();
    fake.edit(&Key::new(TENANT, "notes.txt").unwrap(), "a note", None);
    fake.edit(&Key::new(TENANT, "customer/x.md").unwrap(), "x", None);
    let writes = fake.write_calls();
    let c = check_folder(&fake, TENANT, Some("inst-a"), TIMEOUT).await;
    assert!(!c.ok, "{c:?}");
    assert_eq!(
        (c.folder, c.probe, c.code.as_str()),
        (
            FolderState::ForeignFiles,
            ProbeState::Skipped,
            "foreign_files"
        )
    );
    assert_eq!(c.foreign_files, 2);
    assert!(c.message.contains("2 file(s)"), "{c:?}");
    assert_eq!(fake.paths(), ["customer/x.md", "notes.txt"]);
    assert_eq!(fake.write_calls(), writes, "nothing written");
}

#[tokio::test]
async fn a_store_that_ignores_preconditions_or_cannot_be_reached_is_not_usable() {
    let fake = FakeRemoteStore::new();
    fake.ignore_preconditions(true);
    let c = check_folder(&fake, TENANT, None, TIMEOUT).await;
    assert!(!c.ok, "{c:?}");
    assert_eq!(
        (c.folder, c.probe, c.code.as_str()),
        (FolderState::Empty, ProbeState::Failed, "probe_failed")
    );
    assert!(c.message.contains("old version"), "{c:?}");
    assert!(fake.paths().is_empty(), "the failed probe removed its file");

    let fake = FakeRemoteStore::new();
    fake.set_reachable(false);
    let c = check_folder(&fake, TENANT, None, TIMEOUT).await;
    assert!(!c.ok, "{c:?}");
    assert_eq!(
        (c.folder, c.probe, c.code.as_str()),
        (
            FolderState::Unknown,
            ProbeState::Skipped,
            "store_unavailable"
        )
    );

    let fake = FakeRemoteStore::new();
    fake.refuse_writes(true);
    let c = check_folder(&fake, TENANT, None, TIMEOUT).await;
    assert!(!c.ok, "{c:?}");
    assert_eq!(
        (c.probe, c.code.as_str()),
        (ProbeState::Failed, "store_refused")
    );
}

/// A probe that fails part-way removes the file it created and nothing
/// else: another process's probe file stays.
#[tokio::test]
async fn a_failed_probe_leaves_another_processs_probe_file_alone() {
    let fake = FakeRemoteStore::new();
    let theirs = Key::new(TENANT, "escurel-probe/probe-1-theirs.txt").unwrap();
    fake.edit(&theirs, "probe 1\n", None);
    fake.ignore_preconditions(true);
    let c = check_folder(&fake, TENANT, None, TIMEOUT).await;
    assert_eq!(c.probe, ProbeState::Failed, "{c:?}");
    assert_eq!(fake.paths(), ["escurel-probe/probe-1-theirs.txt"]);
}

mod clients {
    use super::*;
    use escurel_mirror::FencedFieldsCodec;
    use escurel_storage::remote::drive::DriveStore;
    use escurel_storage::remote::drive::mock::MockDrive;
    use escurel_storage::remote::graph::GraphStore;
    use escurel_storage::remote::graph::mock::MockGraph;

    #[tokio::test]
    async fn graph_an_empty_folder_is_ready_then_ours_then_anothers() {
        let dir = tempfile::tempdir().unwrap();
        let graph = MockGraph::start().await;
        let remote: Arc<dyn RemoteStore> =
            Arc::new(GraphStore::new(graph.config(dir.path())).unwrap());
        let c = check_folder(remote.as_ref(), TENANT, None, TIMEOUT).await;
        assert!(c.ok && c.folder == FolderState::Empty, "{c:?}");
        claim(
            &dir.path().join("tenant"),
            Arc::clone(&remote),
            MirrorOptions {
                identity_namespace: Some("store".to_owned()),
                service_editor: None,
                ..options("inst-g")
            },
        )
        .await;
        let c = check_folder(remote.as_ref(), TENANT, Some("inst-g"), TIMEOUT).await;
        assert!(c.ok && c.folder == FolderState::Ours, "{c:?}");
        let c = check_folder(remote.as_ref(), TENANT, Some("inst-x"), TIMEOUT).await;
        assert!(!c.ok && c.folder == FolderState::OtherOwner, "{c:?}");
    }

    #[tokio::test]
    async fn drive_an_empty_folder_is_ready_then_ours_then_anothers() {
        let dir = tempfile::tempdir().unwrap();
        let mock = MockDrive::start(dir.path()).await;
        let store = DriveStore::open(mock.config()).unwrap();
        let service = store.service_editor().to_owned();
        let remote: Arc<dyn RemoteStore> = Arc::new(store);
        let c = check_folder(remote.as_ref(), TENANT, None, TIMEOUT).await;
        assert!(c.ok && c.folder == FolderState::Empty, "{c:?}");
        claim(
            &dir.path().join("tenant"),
            Arc::clone(&remote),
            MirrorOptions {
                identity_namespace: Some("drive".to_owned()),
                service_editor: Some(service),
                codec: Arc::new(FencedFieldsCodec),
                ..options("inst-d")
            },
        )
        .await;
        let c = check_folder(remote.as_ref(), TENANT, Some("inst-d"), TIMEOUT).await;
        assert!(c.ok && c.folder == FolderState::Ours, "{c:?}");
        let c = check_folder(remote.as_ref(), TENANT, None, TIMEOUT).await;
        assert!(!c.ok && c.folder == FolderState::OtherOwner, "{c:?}");
    }
}
