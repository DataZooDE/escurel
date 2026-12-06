//! The Graph remote store client against the in-process mock Graph server:
//! sign-in, conditional writes by upload session, versions with editors,
//! sizes and hashes, throttling, refused and lost commits.
#![cfg(feature = "graph-store-mock")]

use std::time::{Duration, Instant};

use bytes::Bytes;
use escurel_storage::remote::graph::mock::{MockFault, MockGraph};
use escurel_storage::remote::graph::{GraphStore, UNREAD_SHA256};
use escurel_storage::remote::sha256_hex;
use escurel_storage::{ChangesSince, EntryKind, Key, RemoteStore, StoreError};

const PERSON: &str = "6F1D2A00-AAAA-4BBB-8CCC-0000000000E1";

fn path(p: &str) -> Key {
    Key::new("t", p).unwrap()
}

async fn setup() -> (MockGraph, GraphStore, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let graph = MockGraph::start().await;
    let store = GraphStore::new(graph.config(dir.path())).unwrap();
    (graph, store, dir)
}

#[tokio::test]
async fn create_read_and_versions_carry_hash_size_and_no_editor_for_our_writes() {
    let (graph, store, _dir) = setup().await;
    assert!(
        store
            .stat(&path("customer/acme.md"))
            .await
            .unwrap()
            .is_none()
    );
    let created = store
        .create(&path("customer/acme.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    assert_eq!(created.version, "1.0");
    assert_eq!(created.sha256, sha256_hex(b"one"));
    assert_eq!(created.size, Some(3));
    assert_eq!(created.editor, None, "app-only writes carry no user id");
    assert_eq!(
        graph.paths(),
        [MockGraph::in_folder("customer/acme.md")],
        "under the configured folder"
    );
    let stat = store
        .stat(&path("customer/acme.md"))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stat, created);
    let head = store.read(&created.file).await.unwrap();
    assert_eq!(head.body, Bytes::from_static(b"one"));
    assert_eq!(head.meta, created);
    assert_eq!(graph.token_requests(), 1, "the token is cached");
}

#[tokio::test]
async fn create_refuses_an_existing_path_also_in_other_case() {
    let (_graph, store, _dir) = setup().await;
    store
        .create(&path("customer/acme.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    for p in ["customer/acme.md", "customer/ACME.md"] {
        let again = store.create(&path(p), Bytes::from_static(b"two")).await;
        assert!(matches!(again, Err(StoreError::Changed(_))), "{again:?}");
    }
}

#[tokio::test]
async fn replace_honours_the_expected_version_and_lists_every_version_oldest_first() {
    let (graph, store, _dir) = setup().await;
    let v1 = store
        .create(&path("customer/acme.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    let v2 = store
        .replace(&v1.file, Bytes::from_static(b"two"), &v1.version)
        .await
        .unwrap();
    assert_eq!(v2.version, "2.0");
    assert_eq!(v2.sha256, sha256_hex(b"two"));
    let stale = store
        .replace(&v1.file, Bytes::from_static(b"stale"), &v1.version)
        .await;
    assert!(matches!(stale, Err(StoreError::Changed(_))), "{stale:?}");
    let v3 = store
        .replace(&v1.file, Bytes::from_static(b"three"), &v2.version)
        .await
        .unwrap();
    assert_eq!(v3.version, "3.0");
    // Five versions: the mock lists two per page, so this follows links.
    let v4 = store
        .replace(&v1.file, Bytes::from_static(b"four"), &v3.version)
        .await
        .unwrap();
    store
        .replace(&v1.file, Bytes::from_static(b"five"), &v4.version)
        .await
        .unwrap();
    let all = store.versions(&v1.file).await.unwrap();
    assert_eq!(
        all.iter().map(|v| v.version.as_str()).collect::<Vec<_>>(),
        ["1.0", "2.0", "3.0", "4.0", "5.0"]
    );
    assert_eq!(all[0].sha256, sha256_hex(b"one"));
    assert_eq!(all[4].sha256, sha256_hex(b"five"));
    assert_eq!(
        store
            .read_version(&v1.file, &"1.0".to_owned())
            .await
            .unwrap(),
        Bytes::from_static(b"one")
    );
    assert_eq!(
        store
            .read_version(&v1.file, &"5.0".to_owned())
            .await
            .unwrap(),
        Bytes::from_static(b"five"),
        "the current version, read through the item"
    );
    assert_eq!(
        graph.version_count(&MockGraph::in_folder("customer/acme.md")),
        5
    );
}

#[tokio::test]
async fn a_persons_edit_names_them_as_a_canonical_identity() {
    let (graph, store, _dir) = setup().await;
    let v1 = store
        .create(&path("customer/acme.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    graph.edit(
        &MockGraph::in_folder("customer/acme.md"),
        "edited",
        Some(PERSON),
    );
    let out = store
        .replace(&v1.file, Bytes::from_static(b"ours"), &v1.version)
        .await;
    assert!(matches!(out, Err(StoreError::Changed(_))), "{out:?}");
    let all = store.versions(&v1.file).await.unwrap();
    assert_eq!(all[0].editor, None, "ours");
    let expected = format!(
        "store:{}:{}",
        escurel_storage::remote::graph::mock::TENANT_ID,
        PERSON
    )
    .to_lowercase();
    assert_eq!(all[1].editor.as_deref(), Some(expected.as_str()));
    assert_eq!(all[1].sha256, sha256_hex(b"edited"));
    // Another app's write has no user id either.
    graph.edit(&MockGraph::in_folder("customer/acme.md"), "by an app", None);
    let all = store.versions(&v1.file).await.unwrap();
    assert_eq!(all[2].editor, None);
    assert_eq!(
        all[1].editor.as_deref(),
        Some(expected.as_str()),
        "the per-version application quirk does not touch the user"
    );
}

#[tokio::test]
async fn an_edit_between_opening_the_session_and_committing_is_refused_as_changed() {
    let (graph, store, _dir) = setup().await;
    let v1 = store
        .create(&path("customer/acme.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    graph.push_fault(MockFault::EditBeforeCommit {
        user: PERSON.to_owned(),
        body: Bytes::from_static(b"typed meanwhile"),
    });
    let out = store
        .replace(&v1.file, Bytes::from_static(b"ours"), &v1.version)
        .await;
    assert!(matches!(out, Err(StoreError::Changed(_))), "{out:?}");
    assert_eq!(
        graph.head_body(&MockGraph::in_folder("customer/acme.md")),
        Some(Bytes::from_static(b"typed meanwhile"))
    );
}

#[tokio::test]
async fn a_metadata_edit_adds_a_version_that_the_expected_version_sees() {
    let (graph, store, _dir) = setup().await;
    let v1 = store
        .create(&path("customer/acme.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    let touched = graph.touch_metadata(&MockGraph::in_folder("customer/acme.md"), PERSON);
    assert_eq!(touched, "2.0");
    let out = store
        .replace(&v1.file, Bytes::from_static(b"ours"), &v1.version)
        .await;
    assert!(matches!(out, Err(StoreError::Changed(_))), "{out:?}");
    let all = store.versions(&v1.file).await.unwrap();
    assert_eq!(all[1].sha256, all[0].sha256, "same bytes");
    let v3 = store
        .replace(&v1.file, Bytes::from_static(b"ours"), &touched)
        .await
        .unwrap();
    assert_eq!(v3.version, "3.0");
}

#[tokio::test]
async fn delete_is_conditional_and_a_deleted_file_is_gone() {
    let (graph, store, _dir) = setup().await;
    let v1 = store
        .create(&path("customer/acme.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    let v2 = store
        .replace(&v1.file, Bytes::from_static(b"two"), &v1.version)
        .await
        .unwrap();
    let stale = store.delete(&v1.file, &v1.version).await;
    assert!(matches!(stale, Err(StoreError::Changed(_))), "{stale:?}");
    store.delete(&v1.file, &v2.version).await.unwrap();
    assert!(
        store
            .stat(&path("customer/acme.md"))
            .await
            .unwrap()
            .is_none()
    );
    let gone = store
        .replace(&v1.file, Bytes::from_static(b"three"), &v2.version)
        .await;
    assert!(matches!(gone, Err(StoreError::NotFound(_))), "{gone:?}");
    let gone = store.versions(&v1.file).await;
    assert!(matches!(gone, Err(StoreError::NotFound(_))), "{gone:?}");
    // Someone else deleting it: the same.
    let again = store
        .create(&path("customer/acme.md"), Bytes::from_static(b"new"))
        .await
        .unwrap();
    assert_ne!(again.file.id, v1.file.id);
    graph.delete(&MockGraph::in_folder("customer/acme.md"));
    let gone = store.read(&again.file).await;
    assert!(matches!(gone, Err(StoreError::NotFound(_))), "{gone:?}");
}

#[tokio::test]
async fn throttling_is_waited_out_within_the_budget_then_answered_unavailable() {
    let (graph, store, _dir) = setup().await;
    graph.push_fault(MockFault::Throttle {
        status: 429,
        retry_after: Some(1),
        times: 1,
    });
    let started = Instant::now();
    let v1 = store
        .create(&path("customer/acme.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    assert!(
        started.elapsed() >= Duration::from_secs(1),
        "Retry-After honoured"
    );

    // A Retry-After beyond the budget is not waited for.
    graph.push_fault(MockFault::Throttle {
        status: 429,
        retry_after: Some(120),
        times: 1,
    });
    let started = Instant::now();
    let out = store.read(&v1.file).await;
    assert!(
        matches!(&out, Err(StoreError::Unavailable(m)) if m.contains("429")),
        "{out:?}"
    );
    assert!(started.elapsed() < Duration::from_secs(2));

    // 503 that does not stop: retried, then unavailable.
    graph.push_fault(MockFault::Throttle {
        status: 503,
        retry_after: None,
        times: 10,
    });
    let out = store.stat(&path("customer/acme.md")).await;
    assert!(matches!(out, Err(StoreError::Unavailable(_))), "{out:?}");
    // Drain the rest of the fault.
    graph.push_fault(MockFault::Throttle {
        status: 503,
        retry_after: None,
        times: 1,
    });
    while store.stat(&path("customer/acme.md")).await.is_err() {}

    // A throttled upload chunk is refused before processing: retried.
    graph.push_fault(MockFault::ThrottleUpload { retry_after: 1 });
    store
        .replace(&v1.file, Bytes::from_static(b"two"), &v1.version)
        .await
        .unwrap();
}

#[tokio::test]
async fn a_lost_commit_reply_is_unavailable_and_the_write_is_in_the_versions() {
    let (graph, store, _dir) = setup().await;
    let v1 = store
        .create(&path("customer/acme.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    graph.push_fault(MockFault::LoseCommitReply);
    let out = store
        .replace(&v1.file, Bytes::from_static(b"two"), &v1.version)
        .await;
    assert!(matches!(out, Err(StoreError::Unavailable(_))), "{out:?}");
    let all = store.versions(&v1.file).await.unwrap();
    assert_eq!(all.len(), 2);
    assert_eq!(all[1].sha256, sha256_hex(b"two"));
    assert_eq!(graph.commits(), 2, "the commit was not repeated");
}

#[tokio::test]
async fn a_failed_commit_writes_nothing_and_is_unavailable() {
    let (graph, store, _dir) = setup().await;
    let v1 = store
        .create(&path("customer/acme.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    graph.push_fault(MockFault::FailCommit(500));
    let out = store
        .replace(&v1.file, Bytes::from_static(b"two"), &v1.version)
        .await;
    assert!(matches!(out, Err(StoreError::Unavailable(_))), "{out:?}");
    assert_eq!(
        graph.version_count(&MockGraph::in_folder("customer/acme.md")),
        1
    );
}

#[tokio::test]
async fn hanging_reads_time_out_as_unavailable() {
    let (graph, store, _dir) = setup().await;
    store
        .create(&path("customer/acme.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    graph.hang_reads(true);
    let out = store.stat(&path("customer/acme.md")).await;
    graph.hang_reads(false);
    assert!(matches!(out, Err(StoreError::Unavailable(_))), "{out:?}");
}

#[tokio::test]
async fn an_absent_size_stays_none() {
    let (graph, store, _dir) = setup().await;
    graph.omit_sizes(true);
    let v1 = store
        .create(&path("customer/acme.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    assert_eq!(v1.size, None);
    assert_eq!(v1.sha256, sha256_hex(b"one"));
    let all = store.versions(&v1.file).await.unwrap();
    assert_eq!(all[0].size, None);
}

#[tokio::test]
async fn bytes_the_store_rewrote_are_hashed_as_stored() {
    let (graph, store, _dir) = setup().await;
    graph.rewrite_uploads(true);
    let v1 = store
        .create(&path("customer/acme.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    let stored = graph
        .head_body(&MockGraph::in_folder("customer/acme.md"))
        .unwrap();
    assert_ne!(stored, Bytes::from_static(b"one"));
    assert_eq!(v1.sha256, sha256_hex(&stored));
    let v2 = store
        .replace(&v1.file, Bytes::from_static(b"two"), &v1.version)
        .await
        .unwrap();
    let stored = graph
        .head_body(&MockGraph::in_folder("customer/acme.md"))
        .unwrap();
    assert_eq!(v2.sha256, sha256_hex(&stored));
}

#[tokio::test]
async fn versions_above_the_read_limit_are_not_downloaded() {
    let dir = tempfile::tempdir().unwrap();
    let graph = MockGraph::start().await;
    let mut cfg = graph.config(dir.path());
    cfg.max_read_bytes = 8;
    let store = GraphStore::new(cfg).unwrap();
    let v1 = store
        .create(&path("customer/acme.md"), Bytes::from_static(b"small"))
        .await
        .unwrap();
    graph.edit(
        &MockGraph::in_folder("customer/acme.md"),
        "a version that is far too large",
        Some(PERSON),
    );
    let all = store.versions(&v1.file).await.unwrap();
    assert_eq!(all[0].sha256, sha256_hex(b"small"));
    assert_eq!(all[1].sha256, UNREAD_SHA256);
    assert_eq!(all[1].size, Some(31));
    let out = store.read(&v1.file).await;
    assert!(
        matches!(out, Err(StoreError::BlobTooLarge { .. })),
        "{out:?}"
    );
}

#[tokio::test]
async fn a_revoked_token_is_replaced_by_signing_in_again() {
    let (graph, store, _dir) = setup().await;
    let v1 = store
        .create(&path("customer/acme.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    graph.revoke_tokens();
    store.read(&v1.file).await.unwrap();
    assert_eq!(graph.token_requests(), 2);
}

#[tokio::test]
async fn missing_folders_are_created_and_an_empty_file_can_be_created() {
    let (graph, store, _dir) = setup().await;
    graph.strict_folders(true);
    let v1 = store
        .create(&path("customer/acme.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    assert_eq!(
        graph.folders(),
        ["mirror", "mirror/pages", "mirror/pages/customer"]
    );
    let empty = store
        .create(&path("customer/empty.md"), Bytes::new())
        .await
        .unwrap();
    assert_eq!(empty.sha256, sha256_hex(b""));
    assert_eq!(empty.size, Some(0));
    let refused = store.replace(&v1.file, Bytes::new(), &v1.version).await;
    assert!(matches!(refused, Err(StoreError::Io(_))), "{refused:?}");
}

#[tokio::test]
async fn the_current_version_served_through_the_version_endpoint_is_used_too() {
    let (graph, store, _dir) = setup().await;
    graph.serve_current_version(true);
    let v1 = store
        .create(&path("customer/acme.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    let head = store.read(&v1.file).await.unwrap();
    assert_eq!(head.body, Bytes::from_static(b"one"));
}

#[tokio::test]
async fn a_bad_key_file_is_refused_without_its_content_in_the_error() {
    let dir = tempfile::tempdir().unwrap();
    let graph = MockGraph::start().await;
    let cfg = graph.config(dir.path());
    std::fs::write(
        &cfg.credentials.private_key_file,
        "SECRET-MATERIAL-NOT-A-KEY",
    )
    .unwrap();
    let store = GraphStore::new(cfg).unwrap();
    let out = store.stat(&path("customer/acme.md")).await;
    let msg = format!("{out:?}");
    assert!(matches!(out, Err(StoreError::Io(_))), "{msg}");
    assert!(!msg.contains("SECRET-MATERIAL"), "{msg}");
    assert!(!format!("{store:?}").contains("SECRET"));
}

#[tokio::test]
async fn a_wrong_certificate_is_refused_by_sign_in() {
    let dir = tempfile::tempdir().unwrap();
    let graph = MockGraph::start().await;
    let cfg = graph.config(dir.path());
    std::fs::write(
        &cfg.credentials.certificate_file,
        pem::encode(&pem::Pem::new(
            "CERTIFICATE",
            b"another certificate".to_vec(),
        )),
    )
    .unwrap();
    let store = GraphStore::new(cfg).unwrap();
    let out = store.stat(&path("customer/acme.md")).await;
    assert!(
        matches!(&out, Err(StoreError::Io(e)) if e.to_string().contains("sign-in refused")),
        "{out:?}"
    );
}

/// The change feed (`delta` on the folder), the folder listing, a lookup by
/// id and a rename by id: what the sync job reads and does.
#[tokio::test]
async fn the_delta_feed_listing_lookup_and_rename_follow_the_folder() {
    let (graph, store, _dir) = setup().await;
    assert!(store.target().starts_with("graph:"), "{}", store.target());
    let a = store
        .create(&path("customer/a.md"), Bytes::from_static(b"a"))
        .await
        .unwrap();
    let b = store
        .create(&path("customer/b.md"), Bytes::from_static(b"b"))
        .await
        .unwrap();
    graph.edit("elsewhere/x.md", "x", Some(PERSON));
    let mut listed = store.list_folder().await.unwrap();
    listed.sort_by(|x, y| x.path.cmp(&y.path));
    let paths: Vec<(Option<&str>, &EntryKind)> = listed
        .iter()
        .map(|e| (e.path.as_deref(), &e.kind))
        .collect();
    assert_eq!(
        paths,
        [
            (Some("customer/a.md"), &EntryKind::File),
            (Some("customer/b.md"), &EntryKind::File),
        ],
        "only below the folder"
    );

    let token = store.change_token().await.unwrap();
    graph.edit(&MockGraph::in_folder("customer/a.md"), "a2", Some(PERSON));
    graph.delete(&MockGraph::in_folder("customer/b.md"));
    graph.edit("elsewhere/x.md", "x2", Some(PERSON));
    let ChangesSince::Changes(changes) = store.changes(&token).await.unwrap() else {
        panic!("the token is fresh");
    };
    let seen: Vec<(&str, Option<&str>)> = changes
        .entries
        .iter()
        .map(|e| (e.id.as_str(), e.path.as_deref()))
        .collect();
    assert_eq!(
        seen,
        [
            (a.file.id.as_str(), Some("customer/a.md")),
            (b.file.id.as_str(), None)
        ]
    );
    // Moved out of the folder: reported without a path.
    graph.move_item(&MockGraph::in_folder("customer/a.md"), "elsewhere/a.md");
    let ChangesSince::Changes(next) = store.changes(&changes.token).await.unwrap() else {
        panic!("fresh");
    };
    assert_eq!(next.entries.last().map(|e| e.path.clone()), Some(None));
    assert_eq!(
        store.lookup(&a.file.id).await.unwrap().map(|e| e.path),
        Some(None),
        "outside the folder"
    );
    assert_eq!(store.lookup(&b.file.id).await.unwrap(), None, "deleted");

    graph.move_item(
        "elsewhere/a.md",
        &MockGraph::in_folder("customer/renamed.md"),
    );
    assert_eq!(
        store
            .lookup(&a.file.id)
            .await
            .unwrap()
            .and_then(|e| e.path)
            .as_deref(),
        Some("customer/renamed.md")
    );
    store.rename(&a.file, &path("customer/a.md")).await.unwrap();
    assert_eq!(
        graph.head_body(&MockGraph::in_folder("customer/a.md")),
        Some(Bytes::from_static(b"a2"))
    );
    let c = store
        .create(&path("customer/c.md"), Bytes::from_static(b"c"))
        .await
        .unwrap();
    let taken = store.rename(&c.file, &path("customer/a.md")).await;
    assert!(matches!(taken, Err(StoreError::Changed(_))), "{taken:?}");

    graph.expire_delta();
    assert_eq!(
        store.changes(&next.token).await.unwrap(),
        ChangesSince::Expired
    );
}

#[tokio::test]
async fn a_client_secret_signs_in_instead_of_the_certificate() {
    let dir = tempfile::tempdir().unwrap();
    let graph = MockGraph::start().await;
    let store = GraphStore::new(graph.secret_config(dir.path())).unwrap();
    let made = store
        .create(&path("customer/acme.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    assert_eq!(made.version, "1.0");
    assert_eq!(graph.token_requests(), 1);
}

#[tokio::test]
async fn a_wrong_or_exposed_client_secret_is_refused_without_its_content() {
    use std::os::unix::fs::PermissionsExt;
    let dir = tempfile::tempdir().unwrap();
    let graph = MockGraph::start().await;
    let cfg = graph.secret_config(dir.path());
    let secret = cfg.credentials.client_secret_file.clone().unwrap();
    // Readable by others: refused before it is read.
    std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o644)).unwrap();
    let store = GraphStore::new(cfg.clone()).unwrap();
    let err = store
        .stat(&path("customer/acme.md"))
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("mode 600"), "{err}");
    assert!(!err.contains("mock-client-secret"), "{err}");
    // A wrong secret: sign-in refused, the secret not quoted.
    std::fs::write(&secret, "wrong-secret-value\n").unwrap();
    std::fs::set_permissions(&secret, std::fs::Permissions::from_mode(0o600)).unwrap();
    let store = GraphStore::new(cfg).unwrap();
    let err = store
        .stat(&path("customer/acme.md"))
        .await
        .unwrap_err()
        .to_string();
    assert!(err.contains("client secret"), "{err}");
    assert!(!err.contains("wrong-secret-value"), "{err}");
}

#[tokio::test]
async fn exactly_one_way_to_sign_in_must_be_configured() {
    let dir = tempfile::tempdir().unwrap();
    let graph = MockGraph::start().await;
    // Both a certificate and a secret.
    let mut both = graph.config(dir.path());
    both.credentials.client_secret_file = graph
        .secret_config(dir.path())
        .credentials
        .client_secret_file;
    assert!(GraphStore::new(both).is_err());
    // Neither.
    let mut neither = graph.config(dir.path());
    neither.credentials.certificate_file = std::path::PathBuf::new();
    neither.credentials.private_key_file = std::path::PathBuf::new();
    assert!(GraphStore::new(neither).is_err());
}

#[tokio::test]
async fn a_folder_that_does_not_exist_yet_lists_as_empty() {
    // Measured on a real library: `children` of a missing folder is 404
    // itemNotFound. A first start in a fresh folder must find it empty.
    let (graph, store, _dir) = setup().await;
    graph.strict_folders(true);
    assert!(graph.folders().is_empty());
    assert_eq!(store.list_folder().await.unwrap(), Vec::new());
}
