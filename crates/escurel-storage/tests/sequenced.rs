//! A mirrored page can only be written inside the mirror's write sequence.

use std::sync::Arc;

use bytes::Bytes;
use escurel_storage::sequenced::sequenced;
use escurel_storage::{FsStore, Key, LaneStore, SequencedLaneStore, StoreError};

const MIRRORED: &str = "markdown/instances/customer/acme.md";
const LOCAL: &str = "markdown/skills/customer.md";

fn store(dir: &std::path::Path) -> SequencedLaneStore {
    SequencedLaneStore::new(
        Arc::new(FsStore::new(dir.to_path_buf())),
        Arc::new(|p: &str| p.starts_with("markdown/instances/customer/")),
    )
}

#[tokio::test]
async fn a_mirrored_key_is_refused_outside_the_sequence() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(dir.path());
    let key = Key::new("t", MIRRORED).unwrap();
    let out = s.write(&key, Bytes::from_static(b"x")).await;
    assert!(matches!(out, Err(StoreError::Unsequenced(_))), "{out:?}");
    let out = s.create_if_absent(&key, Bytes::from_static(b"x")).await;
    assert!(matches!(out, Err(StoreError::Unsequenced(_))), "{out:?}");
    assert!(matches!(s.read(&key).await, Err(StoreError::NotFound(_))));
}

#[tokio::test]
async fn inside_the_sequence_only_that_key_is_let_through() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(dir.path());
    let key = Key::new("t", MIRRORED).unwrap();
    let other = Key::new("t", "markdown/instances/customer/other.md").unwrap();
    sequenced(MIRRORED, async {
        s.write(&key, Bytes::from_static(b"x")).await.unwrap();
        let out = s.write(&other, Bytes::from_static(b"y")).await;
        assert!(matches!(out, Err(StoreError::Unsequenced(_))), "{out:?}");
    })
    .await;
    assert_eq!(s.read(&key).await.unwrap(), Bytes::from_static(b"x"));
    let out = s.delete(&key).await;
    assert!(matches!(out, Err(StoreError::Unsequenced(_))), "{out:?}");
}

#[tokio::test]
async fn keys_that_are_not_mirrored_pass_through() {
    let dir = tempfile::tempdir().unwrap();
    let s = store(dir.path());
    let key = Key::new("t", LOCAL).unwrap();
    s.write(&key, Bytes::from_static(b"skill")).await.unwrap();
    s.delete(&key).await.unwrap();
    assert_eq!(s.backend(), "fs");
}
