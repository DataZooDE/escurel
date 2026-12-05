//! The fake remote store behaves like a store that other people edit too:
//! versions, preconditions, direct edits, faults, held writes, and state that
//! a second instance over the same directory sees.

use bytes::Bytes;
use escurel_storage::remote::fake::{FakeFault, FakeRemoteStore, HoldPoint};
use escurel_storage::{Key, RemoteStore, StoreError};
use std::sync::Arc;

fn path(p: &str) -> Key {
    Key::new("t", p).unwrap()
}

#[tokio::test]
async fn create_refuses_an_existing_path_and_replace_honours_the_expected_version() {
    let store = FakeRemoteStore::new();
    let created = store
        .create(&path("customer/acme.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    assert_eq!(created.version, "1");
    let again = store
        .create(&path("customer/acme.md"), Bytes::from_static(b"other"))
        .await;
    assert!(matches!(again, Err(StoreError::Changed(_))), "{again:?}");

    let second = store
        .replace(&created.file, Bytes::from_static(b"two"), &created.version)
        .await
        .unwrap();
    assert_eq!(second.version, "2");
    // A write based on the first version is refused and changes nothing.
    let stale = store
        .replace(
            &created.file,
            Bytes::from_static(b"stale"),
            &created.version,
        )
        .await;
    assert!(matches!(stale, Err(StoreError::Changed(_))), "{stale:?}");
    let head = store.read(&created.file).await.unwrap();
    assert_eq!(head.body, Bytes::from_static(b"two"));
    assert_eq!(head.meta.version, "2");
    let versions = store.versions(&created.file).await.unwrap();
    assert_eq!(
        versions
            .iter()
            .map(|v| v.version.as_str())
            .collect::<Vec<_>>(),
        ["1", "2"]
    );
    assert_eq!(
        store
            .read_version(&created.file, &"1".to_owned())
            .await
            .unwrap(),
        Bytes::from_static(b"one")
    );
}

#[tokio::test]
async fn a_direct_edit_moves_the_head_so_the_next_conditional_write_is_refused() {
    let store = FakeRemoteStore::new();
    let created = store
        .create(&path("customer/acme.md"), Bytes::from_static(b"one"))
        .await
        .unwrap();
    let edit = store.edit(&path("customer/acme.md"), "edited", Some("someone"));
    assert_eq!(edit.version, "2");
    assert_eq!(edit.editor.as_deref(), Some("someone"));
    let out = store
        .replace(&created.file, Bytes::from_static(b"ours"), &created.version)
        .await;
    assert!(matches!(out, Err(StoreError::Changed(_))), "{out:?}");
    let deleted = store.delete(&created.file, &created.version).await;
    assert!(
        matches!(deleted, Err(StoreError::Changed(_))),
        "{deleted:?}"
    );
    store.delete(&created.file, &edit.version).await.unwrap();
    assert!(matches!(
        store.read(&created.file).await,
        Err(StoreError::NotFound(_))
    ));
}

#[tokio::test]
async fn injected_faults_refuse_or_apply_as_documented() {
    let store = FakeRemoteStore::new();
    let p = path("customer/acme.md");
    store.push_fault(FakeFault::Unavailable);
    assert!(matches!(
        store.create(&p, Bytes::from_static(b"x")).await,
        Err(StoreError::Unavailable(_))
    ));
    store.push_fault(FakeFault::Throttled);
    assert!(matches!(
        store.create(&p, Bytes::from_static(b"x")).await,
        Err(StoreError::Unavailable(_))
    ));
    store.push_fault(FakeFault::Changed);
    assert!(matches!(
        store.create(&p, Bytes::from_static(b"x")).await,
        Err(StoreError::Changed(_))
    ));
    assert_eq!(store.version_count(&p), 0, "refused writes apply nothing");

    // A lost reply: applied, but the caller is told the store is unavailable.
    store.push_fault(FakeFault::LoseReply);
    assert!(matches!(
        store.create(&p, Bytes::from_static(b"landed")).await,
        Err(StoreError::Unavailable(_))
    ));
    assert_eq!(store.head_body(&p), Some(Bytes::from_static(b"landed")));
    assert_eq!(store.write_calls(), 4);

    store.set_reachable(false);
    assert!(matches!(
        store.stat(&p).await,
        Err(StoreError::Unavailable(_))
    ));
}

#[tokio::test]
async fn a_held_write_waits_before_or_after_it_is_applied() {
    let store = Arc::new(FakeRemoteStore::new());
    let p = path("customer/acme.md");
    let hold = store.hold_next(HoldPoint::AfterApply);
    let s = Arc::clone(&store);
    let p2 = p.clone();
    let task = tokio::spawn(async move { s.create(&p2, Bytes::from_static(b"held")).await });
    hold.arrived().await;
    assert_eq!(store.head_body(&p), Some(Bytes::from_static(b"held")));
    assert!(!task.is_finished());
    hold.release();
    task.await.unwrap().unwrap();

    let hold = store.hold_next(HoldPoint::BeforeApply);
    let s = Arc::clone(&store);
    let p3 = path("customer/other.md");
    let p4 = p3.clone();
    let task = tokio::spawn(async move { s.create(&p4, Bytes::from_static(b"later")).await });
    hold.arrived().await;
    assert_eq!(store.head_body(&p3), None);
    hold.release();
    task.await.unwrap().unwrap();
    assert_eq!(store.head_body(&p3), Some(Bytes::from_static(b"later")));
}

#[tokio::test]
async fn a_store_over_a_directory_is_seen_by_a_second_instance() {
    let dir = tempfile::tempdir().unwrap();
    let p = path("customer/acme.md");
    {
        let store = FakeRemoteStore::open_dir(dir.path()).unwrap();
        let m = store.create(&p, Bytes::from_static(b"one")).await.unwrap();
        store
            .replace(&m.file, Bytes::from_static(b"two"), &m.version)
            .await
            .unwrap();
    }
    let reopened = FakeRemoteStore::open_dir(dir.path()).unwrap();
    let meta = reopened.stat(&p).await.unwrap().expect("file persisted");
    assert_eq!(meta.version, "2");
    assert_eq!(
        reopened
            .read_version(&meta.file, &"1".to_owned())
            .await
            .unwrap(),
        Bytes::from_static(b"one")
    );
}

#[tokio::test]
async fn a_late_commit_answers_unavailable_and_lands_afterwards_on_its_condition() {
    let store = FakeRemoteStore::new();
    let p = path("customer/acme.md");
    store.push_fault(FakeFault::CommitLate);
    let out = store.create(&p, Bytes::from_static(b"one")).await;
    assert!(matches!(out, Err(StoreError::Unavailable(_))), "{out:?}");
    assert_eq!(store.version_count(&p), 0, "nothing applied yet");
    assert_eq!(store.land_late(), 1);
    assert_eq!(store.head_body(&p), Some(Bytes::from_static(b"one")));

    // A late replace lands at the start of the next write call.
    let head = store.stat(&p).await.unwrap().unwrap();
    store.push_fault(FakeFault::CommitLate);
    let late = store
        .replace(&head.file, Bytes::from_static(b"two"), &head.version)
        .await;
    assert!(matches!(late, Err(StoreError::Unavailable(_))), "{late:?}");
    let next = store
        .replace(&head.file, Bytes::from_static(b"three"), &head.version)
        .await;
    assert!(matches!(next, Err(StoreError::Changed(_))), "{next:?}");
    assert_eq!(store.head_body(&p), Some(Bytes::from_static(b"two")));

    // One whose condition is gone by then is dropped.
    let head = store.stat(&p).await.unwrap().unwrap();
    store.push_fault(FakeFault::CommitLate);
    let _ = store
        .replace(&head.file, Bytes::from_static(b"lost"), &head.version)
        .await;
    store.edit(&p, Bytes::from_static(b"theirs"), Some("someone"));
    assert_eq!(store.land_late(), 0);
    assert_eq!(store.head_body(&p), Some(Bytes::from_static(b"theirs")));
}

#[tokio::test]
async fn hanging_reads_never_answer_and_writes_are_unaffected() {
    let store = FakeRemoteStore::new();
    let p = path("customer/acme.md");
    let meta = store.create(&p, Bytes::from_static(b"one")).await.unwrap();
    store.hang_reads(true);
    let wait = std::time::Duration::from_millis(100);
    assert!(tokio::time::timeout(wait, store.stat(&p)).await.is_err());
    assert!(
        tokio::time::timeout(wait, store.versions(&meta.file))
            .await
            .is_err()
    );
    store
        .replace(&meta.file, Bytes::from_static(b"two"), &meta.version)
        .await
        .unwrap();
    store.hang_reads(false);
    assert_eq!(store.stat(&p).await.unwrap().unwrap().version, "2");
}
