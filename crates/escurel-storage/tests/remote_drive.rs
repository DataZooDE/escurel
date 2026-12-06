//! The shared-drive client against a local server speaking the same API
//! subset (`remote::drive::mock`): conditional writes, versions, editors,
//! sizes, native documents, rate limits, lost replies, sign-in.
//!
//! Run with `--features drive-mock`.
#![cfg(feature = "drive-mock")]

use std::time::Duration;

use bytes::Bytes;
use escurel_storage::remote::drive::mock::{
    Author, FOLDER_ID, MockDrive, MockFault, NAMESPACE, SERVICE_EMAIL,
};
use escurel_storage::remote::drive::{DriveStore, EntryKind};
use escurel_storage::remote::sha256_hex;
use escurel_storage::{ChangesSince, Key, RemoteStore, StoreError};

fn path(p: &str) -> Key {
    Key::new("t", p).unwrap()
}

fn service() -> String {
    format!("{NAMESPACE}:{SERVICE_EMAIL}")
}

async fn setup() -> (tempfile::TempDir, MockDrive, DriveStore) {
    let dir = tempfile::tempdir().unwrap();
    let mock = MockDrive::start(dir.path()).await;
    let store = DriveStore::open(mock.config()).unwrap();
    (dir, mock, store)
}

#[tokio::test]
async fn create_makes_the_folders_and_the_file_reads_back_with_one_version() {
    let (_dir, mock, store) = setup().await;
    assert_eq!(store.service_editor(), service());
    store.probe().await.unwrap();
    assert_eq!(store.stat(&path("agent/a.md")).await.unwrap(), None);

    let made = store
        .create(&path("agent/a.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    assert_eq!(made.sha256, sha256_hex(b"one"));
    assert_eq!(made.size, Some(3));
    assert_eq!(made.editor.as_deref(), Some(service().as_str()));
    assert_eq!(
        mock.find("agent/a.md").as_deref(),
        Some(made.file.id.as_str())
    );

    let stat = store.stat(&path("agent/a.md")).await.unwrap().unwrap();
    assert_eq!(stat, made);
    let read = store.read(&made.file).await.unwrap();
    assert_eq!(read.body, Bytes::from_static(b"one"));
    assert_eq!(read.meta, made);
    let versions = store.versions(&made.file).await.unwrap();
    assert_eq!(versions, vec![made.clone()]);
    // A second file in the same folder reuses it.
    store
        .create(&path("agent/b.md"), Bytes::from_static(b"b"))
        .await
        .unwrap();
    let agent = mock.find("agent").unwrap();
    assert_eq!(store.list_children(&agent).await.unwrap().len(), 2);
}

#[tokio::test]
async fn create_refuses_a_path_that_holds_a_file() {
    let (_dir, _mock, store) = setup().await;
    store
        .create(&path("a.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    let again = store
        .create(&path("a.md"), Bytes::from_static(b"two"))
        .await;
    assert!(matches!(again, Err(StoreError::Changed(_))), "{again:?}");
}

#[tokio::test]
async fn a_file_of_the_same_name_made_at_the_same_time_wins_and_ours_goes_to_the_trash() {
    let (_dir, mock, store) = setup().await;
    mock.push_fault(MockFault::SameNameBeforeCreate);
    let r = store
        .create(&path("a.md"), Bytes::from_static(b"ours"))
        .await;
    assert!(matches!(r, Err(StoreError::Changed(_))), "{r:?}");
    let head = store.stat(&path("a.md")).await.unwrap().unwrap();
    let theirs = store.read(&head.file).await.unwrap();
    assert_eq!(theirs.body, Bytes::from_static(b"theirs"));
    let agent = store.list_children(FOLDER_ID).await.unwrap();
    assert_eq!(agent.len(), 1, "ours is in the trash: {agent:?}");
}

#[tokio::test]
async fn replace_is_conditional_on_the_expected_version() {
    let (_dir, mock, store) = setup().await;
    let v1 = store
        .create(&path("a.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    let v2 = store
        .replace(&v1.file, Bytes::from_static(b"two"), &v1.version)
        .await
        .unwrap();
    assert_ne!(v2.version, v1.version);
    assert_eq!(v2.sha256, sha256_hex(b"two"));
    let stale = store
        .replace(&v1.file, Bytes::from_static(b"stale"), &v1.version)
        .await;
    assert!(matches!(stale, Err(StoreError::Changed(_))), "{stale:?}");
    assert_eq!(mock.revisions(&v1.file.id).len(), 2);
    let versions = store.versions(&v1.file).await.unwrap();
    assert_eq!(
        versions.iter().map(|v| &v.version).collect::<Vec<_>>(),
        [&v1.version, &v2.version]
    );
    assert_eq!(
        store.read_version(&v1.file, &v1.version).await.unwrap(),
        Bytes::from_static(b"one")
    );
}

#[tokio::test]
async fn an_edit_landing_before_the_write_refuses_it_and_keeps_the_person_s_text() {
    let (_dir, mock, store) = setup().await;
    mock.add_member("perm-alice", "Alice@Example.ORG");
    let v1 = store
        .create(&path("a.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    mock.push_fault(MockFault::EditBeforeWrite(
        b"alice".to_vec(),
        Author::Person("perm-alice".to_owned()),
    ));
    let r = store
        .replace(&v1.file, Bytes::from_static(b"ours"), &v1.version)
        .await;
    assert!(matches!(r, Err(StoreError::Changed(_))), "{r:?}");
    let head = store.read(&v1.file).await.unwrap();
    assert_eq!(head.body, Bytes::from_static(b"alice"));
    assert_eq!(head.meta.editor.as_deref(), Some("drive:alice@example.org"));
}

#[tokio::test]
async fn a_metadata_change_moves_the_etag_only_and_the_write_is_tried_again() {
    let (_dir, mock, store) = setup().await;
    let v1 = store
        .create(&path("a.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    mock.push_fault(MockFault::TouchBeforeWrite);
    let v2 = store
        .replace(&v1.file, Bytes::from_static(b"two"), &v1.version)
        .await
        .unwrap();
    assert_eq!(store.read(&v1.file).await.unwrap().meta.version, v2.version);
}

#[tokio::test]
async fn a_version_that_slipped_in_is_reported_and_stops_all_writes() {
    let (_dir, mock, store) = setup().await;
    mock.add_member("perm-alice", "alice@example.org");
    let v1 = store
        .create(&path("a.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    mock.push_fault(MockFault::SlipBeforeWrite(
        b"alice".to_vec(),
        Author::Person("perm-alice".to_owned()),
    ));
    let r = store
        .replace(&v1.file, Bytes::from_static(b"ours"), &v1.version)
        .await;
    // A dedicated outcome: our write landed, and the slipped version is
    // named with its bytes' hash and its editor, so the mirror can file it.
    let Err(StoreError::Slipped { ours, slipped, .. }) = r else {
        panic!("expected a slipped version, got {r:?}");
    };
    assert_eq!(ours.sha256, sha256_hex(b"ours"));
    assert_eq!(slipped.len(), 1);
    assert_eq!(slipped[0].sha256, sha256_hex(b"alice"));
    assert_eq!(
        slipped[0].editor.as_deref(),
        Some("drive:alice@example.org")
    );
    let why = store.halted().expect("writes are stopped");
    assert!(why.contains("unexplained version"), "{why}");
    // The slipped version is in the history, with its editor and bytes.
    let versions = store.versions(&v1.file).await.unwrap();
    assert_eq!(versions.len(), 3);
    assert_eq!(
        versions[1].editor.as_deref(),
        Some("drive:alice@example.org")
    );
    assert_eq!(versions[1].sha256, sha256_hex(b"alice"));
    assert_eq!(versions[2].sha256, sha256_hex(b"ours"));
    // Every write is refused until an operator clears it.
    let blocked = store.create(&path("b.md"), Bytes::from_static(b"b")).await;
    assert!(
        matches!(blocked, Err(StoreError::Unavailable(_))),
        "{blocked:?}"
    );
    assert!(store.clear_halt(), "it was halted");
    assert!(!store.clear_halt(), "cleared once");
    store
        .create(&path("b.md"), Bytes::from_static(b"b"))
        .await
        .unwrap();
}

#[tokio::test]
async fn editors_come_from_the_member_list_and_unknown_authors_are_none() {
    let (_dir, mock, store) = setup().await;
    let v1 = store
        .create(&path("a.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    // A member who joined after the list was first read: a miss refreshes it.
    let _ = store.versions(&v1.file).await.unwrap();
    mock.add_member("perm-bob", "BOB@example.org");
    mock.edit(&v1.file.id, "bob", Author::Person("perm-bob".to_owned()));
    // Saved by the web editor without author.
    mock.edit(&v1.file.id, "docs", Author::Nobody);
    // Someone who is not a member (access through a group).
    mock.edit(
        &v1.file.id,
        "group",
        Author::Person("perm-group".to_owned()),
    );
    let editors: Vec<Option<String>> = store
        .versions(&v1.file)
        .await
        .unwrap()
        .into_iter()
        .map(|v| v.editor)
        .collect();
    assert_eq!(
        editors,
        [
            Some(service()),
            Some("drive:bob@example.org".to_owned()),
            None,
            None
        ]
    );
}

#[tokio::test]
async fn an_absent_size_is_none_and_such_a_version_is_not_hashed() {
    let (_dir, mock, store) = setup().await;
    let v1 = store
        .create(&path("a.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    mock.edit(&v1.file.id, "two", Author::Nobody);
    mock.omit_size(&v1.file.id);
    let versions = store.versions(&v1.file).await.unwrap();
    assert!(versions.iter().all(|v| v.size.is_none()), "{versions:?}");
    // Our own version's hash is known from the write; the head's from the
    // file's metadata.
    assert_eq!(versions[0].sha256, sha256_hex(b"one"));
    assert_eq!(versions[1].sha256, sha256_hex(b"two"));
    let stat = store.stat(&path("a.md")).await.unwrap().unwrap();
    assert_eq!(stat.size, None);
}

#[tokio::test]
async fn a_foreign_version_is_hashed_from_its_bytes_unless_it_is_too_large() {
    let dir = tempfile::tempdir().unwrap();
    let mock = MockDrive::start(dir.path()).await;
    let mut cfg = mock.config();
    cfg.max_hash_bytes = 4;
    let store = DriveStore::open(cfg).unwrap();
    let v1 = store
        .create(&path("a.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    mock.edit(&v1.file.id, "two", Author::Nobody);
    mock.edit(&v1.file.id, "a longer text", Author::Nobody);
    mock.edit(&v1.file.id, "head", Author::Nobody);
    let versions = store.versions(&v1.file).await.unwrap();
    assert_eq!(versions[1].sha256, sha256_hex(b"two"));
    assert_eq!(versions[2].sha256, "", "too large to read for its hash");
    assert_eq!(versions[3].sha256, sha256_hex(b"head"));
}

#[tokio::test]
async fn the_head_is_last_even_when_the_revision_list_trails() {
    let (_dir, mock, store) = setup().await;
    let v1 = store
        .create(&path("a.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    let head = mock.edit(&v1.file.id, "two", Author::Nobody);
    mock.trail_revisions(true);
    let versions = store.versions(&v1.file).await.unwrap();
    assert_eq!(versions.len(), 2);
    assert_eq!(versions[1].version, head);
}

#[tokio::test]
async fn native_documents_are_not_mirrored_files() {
    let (_dir, mock, store) = setup().await;
    let doc = mock.make_file(
        FOLDER_ID,
        "a.md",
        "application/vnd.google-apps.document",
        "",
        Author::Nobody,
    );
    assert_eq!(store.stat(&path("a.md")).await.unwrap(), None);
    let made = store
        .create(&path("a.md"), Bytes::from_static(b"ours"))
        .await
        .unwrap();
    assert_ne!(made.file.id, doc);
    let as_file = escurel_storage::RemoteRef {
        key: path("a.md"),
        id: doc.clone(),
    };
    let r = store.read(&as_file).await;
    assert!(
        matches!(&r, Err(StoreError::Io(e)) if e.kind() == std::io::ErrorKind::Unsupported),
        "{r:?}"
    );
    let kinds: Vec<EntryKind> = store
        .list_children(FOLDER_ID)
        .await
        .unwrap()
        .into_iter()
        .map(|e| e.kind)
        .collect();
    assert_eq!(
        kinds,
        [
            EntryKind::Native("application/vnd.google-apps.document".to_owned()),
            EntryKind::File
        ]
    );
}

#[tokio::test]
async fn a_rate_limit_is_waited_out_and_then_answers_unavailable() {
    let (_dir, mock, store) = setup().await;
    let v1 = store
        .create(&path("a.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    mock.push_fault(MockFault::RateLimited);
    mock.push_fault(MockFault::Throttled(None));
    store.read(&v1.file).await.unwrap();
    // A Retry-After is honoured.
    mock.push_fault(MockFault::Throttled(Some(1)));
    let t = std::time::Instant::now();
    store.read(&v1.file).await.unwrap();
    assert!(t.elapsed() >= Duration::from_secs(1));
    // More than the retries: unavailable, nothing written.
    for _ in 0..3 {
        mock.push_fault(MockFault::RateLimited);
    }
    let r = store
        .replace(&v1.file, Bytes::from_static(b"two"), &v1.version)
        .await;
    assert!(
        matches!(&r, Err(StoreError::Unavailable(m)) if m.contains("throttled")),
        "{r:?}"
    );
    assert_eq!(mock.revisions(&v1.file.id).len(), 1);
}

#[tokio::test]
async fn a_lost_reply_is_unavailable_and_the_write_is_in_the_versions() {
    let (_dir, mock, store) = setup().await;
    let v1 = store
        .create(&path("a.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    mock.push_fault(MockFault::LoseReply);
    let r = store
        .replace(&v1.file, Bytes::from_static(b"two"), &v1.version)
        .await;
    assert!(matches!(r, Err(StoreError::Unavailable(_))), "{r:?}");
    let versions = store.versions(&v1.file).await.unwrap();
    assert_eq!(versions.len(), 2);
    assert_eq!(versions[1].sha256, sha256_hex(b"two"));
    assert_eq!(versions[1].editor.as_deref(), Some(service().as_str()));

    mock.push_fault(MockFault::LoseReply);
    let r = store.create(&path("b.md"), Bytes::from_static(b"b")).await;
    assert!(matches!(r, Err(StoreError::Unavailable(_))), "{r:?}");
    let found = store.stat(&path("b.md")).await.unwrap().unwrap();
    assert_eq!(found.sha256, sha256_hex(b"b"));
}

#[tokio::test]
async fn a_hanging_store_and_a_server_error_are_unavailable() {
    let (_dir, mock, store) = setup().await;
    let v1 = store
        .create(&path("a.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    mock.push_fault(MockFault::Hang(Duration::from_secs(5)));
    mock.push_fault(MockFault::Hang(Duration::from_secs(5)));
    mock.push_fault(MockFault::Hang(Duration::from_secs(5)));
    let r = store.read(&v1.file).await;
    assert!(matches!(r, Err(StoreError::Unavailable(_))), "{r:?}");
    // A write is not repeated after a server error: it may have landed.
    let v = store.read(&v1.file).await.unwrap();
    mock.push_fault(MockFault::FailWrite);
    let r = store.delete(&v.meta.file, &v.meta.version).await;
    assert!(matches!(r, Err(StoreError::Unavailable(_))), "{r:?}");
    // A read is: one server error is waited out.
    mock.push_fault(MockFault::ServerError);
    store.read(&v1.file).await.unwrap();
}

#[tokio::test]
async fn delete_moves_to_the_trash_only_at_the_expected_version() {
    let (_dir, mock, store) = setup().await;
    let v1 = store
        .create(&path("a.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    mock.edit(&v1.file.id, "two", Author::Nobody);
    let stale = store.delete(&v1.file, &v1.version).await;
    assert!(matches!(stale, Err(StoreError::Changed(_))), "{stale:?}");
    assert!(!mock.trashed(&v1.file.id));
    let head = store.read(&v1.file).await.unwrap().meta;
    mock.push_fault(MockFault::TouchBeforeWrite);
    store.delete(&v1.file, &head.version).await.unwrap();
    assert!(mock.trashed(&v1.file.id));
    // A trashed file is gone for every call.
    let r = store.read(&v1.file).await;
    assert!(matches!(r, Err(StoreError::NotFound(_))), "{r:?}");
    let r = store
        .replace(&v1.file, Bytes::from_static(b"x"), &head.version)
        .await;
    assert!(matches!(r, Err(StoreError::NotFound(_))), "{r:?}");
    assert_eq!(store.stat(&path("a.md")).await.unwrap(), None);
}

#[tokio::test]
async fn the_token_is_cached_and_renewed_after_a_401() {
    let (_dir, mock, store) = setup().await;
    let v1 = store
        .create(&path("a.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    for _ in 0..5 {
        store.read(&v1.file).await.unwrap();
    }
    assert_eq!(mock.token_requests(), 1);
    mock.revoke_tokens();
    store.read(&v1.file).await.unwrap();
    assert_eq!(mock.token_requests(), 2);
}

#[tokio::test]
async fn the_configured_service_editor_must_be_the_service_account() {
    let dir = tempfile::tempdir().unwrap();
    let mock = MockDrive::start(dir.path()).await;
    let mut cfg = mock.config();
    cfg.service_editor = Some("drive:someone@example.org".to_owned());
    let e = DriveStore::open(cfg).unwrap_err();
    assert!(e.to_string().contains("not the service account"), "{e}");
    let mut cfg = mock.config();
    cfg.service_editor = Some(format!("DRIVE:{}", SERVICE_EMAIL.to_uppercase()));
    DriveStore::open(cfg).unwrap();
}

#[tokio::test]
async fn a_broken_key_file_is_refused_without_quoting_it() {
    let dir = tempfile::tempdir().unwrap();
    let mock = MockDrive::start(dir.path()).await;
    let key = dir.path().join("bad.json");
    std::fs::write(
        &key,
        br#"{"client_email":"x@y","private_key":"-----BEGIN PRIVATE KEY-----\nSECRETSTUFF\n-----END PRIVATE KEY-----\n"}"#,
    )
    .unwrap();
    let mut cfg = mock.config();
    cfg.key_file = key.clone();
    // Readable by others: refused before it is read (mode 600 required).
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o644)).unwrap();
        let e = DriveStore::open(cfg.clone()).unwrap_err().to_string();
        assert!(e.contains("mode 600") && !e.contains("SECRETSTUFF"), "{e}");
        std::fs::set_permissions(&key, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let e = DriveStore::open(cfg).unwrap_err().to_string();
    assert!(e.contains("not an RSA private key"), "{e}");
    assert!(!e.contains("SECRETSTUFF"), "{e}");
}

/// The change feed (`changes` with `driveId`), the folder listing, a lookup
/// by id and a rename by id: what the sync job reads and does.
#[tokio::test]
async fn the_change_feed_listing_lookup_and_rename_follow_the_folder() {
    let (_dir, mock, store) = setup().await;
    assert_eq!(store.target(), format!("drive:drive-1/{FOLDER_ID}"));
    let a = store
        .create(&path("agent/a.md"), Bytes::from_static(b"a"))
        .await
        .unwrap();
    let b = store
        .create(&path("agent/b.md"), Bytes::from_static(b"b"))
        .await
        .unwrap();
    let doc = mock.make_file(
        &mock.find("agent").unwrap(),
        "Notes",
        "application/vnd.google-apps.document",
        Bytes::new(),
        Author::Nobody,
    );
    let mut listed = store.list_folder().await.unwrap();
    listed.sort_by(|x, y| x.path.cmp(&y.path));
    let paths: Vec<(Option<&str>, &EntryKind)> = listed
        .iter()
        .map(|e| (e.path.as_deref(), &e.kind))
        .collect();
    assert_eq!(
        paths,
        [
            (
                Some("agent/Notes"),
                &EntryKind::Native("application/vnd.google-apps.document".to_owned())
            ),
            (Some("agent/a.md"), &EntryKind::File),
            (Some("agent/b.md"), &EntryKind::File),
        ]
    );
    assert_eq!(listed[0].id, doc);

    let token = store.change_token().await.unwrap();
    mock.edit(&a.file.id, "a2", Author::Nobody);
    mock.trash(&b.file.id);
    let outside = mock.make_file(
        "drive-1",
        "elsewhere",
        FOLDER_MIME_TEST,
        Bytes::new(),
        Author::Nobody,
    );
    let ChangesSince::Changes(changes) = store.changes(&token).await.unwrap() else {
        panic!("the token is fresh");
    };
    let seen: Vec<(&str, Option<&str>)> = changes
        .entries
        .iter()
        .filter(|e| e.id != outside)
        .map(|e| (e.id.as_str(), e.path.as_deref()))
        .collect();
    assert_eq!(
        seen,
        [
            (a.file.id.as_str(), Some("agent/a.md")),
            (b.file.id.as_str(), None)
        ]
    );
    // A move out of the mirrored folder: the file exists, without a path.
    mock.move_file(&a.file.id, &outside, "a.md");
    let ChangesSince::Changes(next) = store.changes(&changes.token).await.unwrap() else {
        panic!("fresh");
    };
    assert_eq!(next.entries.last().map(|e| e.path.clone()), Some(None));
    assert_eq!(
        store.lookup(&a.file.id).await.unwrap().map(|e| e.path),
        Some(None),
        "outside the folder"
    );
    assert_eq!(
        store.lookup(&b.file.id).await.unwrap(),
        None,
        "in the trash"
    );

    // Moved back in under another name, then renamed back by id.
    mock.move_file(&a.file.id, &mock.find("agent").unwrap(), "renamed.md");
    assert_eq!(
        store
            .lookup(&a.file.id)
            .await
            .unwrap()
            .and_then(|e| e.path)
            .as_deref(),
        Some("agent/renamed.md")
    );
    store.rename(&a.file, &path("agent/a.md")).await.unwrap();
    assert_eq!(mock.find("agent/a.md").as_deref(), Some(a.file.id.as_str()));
    // A rename onto a taken name is refused as changed.
    let c = store
        .create(&path("agent/c.md"), Bytes::from_static(b"c"))
        .await
        .unwrap();
    let taken = store.rename(&c.file, &path("agent/a.md")).await;
    assert!(matches!(taken, Err(StoreError::Changed(_))), "{taken:?}");

    mock.expire_changes();
    assert_eq!(
        store.changes(&next.token).await.unwrap(),
        ChangesSince::Expired
    );
}

const FOLDER_MIME_TEST: &str = "application/vnd.google-apps.folder";
