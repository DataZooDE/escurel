//! The shared-drive client against the real service. Ignored by default;
//! run explicitly when the target is configured:
//!
//! ```text
//! ESCUREL_DRIVE_LIVE_DRIVE_ID=<shared drive id> \
//! ESCUREL_DRIVE_LIVE_FOLDER_ID=<a scratch folder of that drive> \
//! ESCUREL_DRIVE_LIVE_KEY_FILE=<service account key file, mode 600> \
//! cargo test -p escurel-storage --features drive-store --test remote_drive_live -- --ignored
//! ```
//!
//! Instead of `ESCUREL_DRIVE_LIVE_FOLDER_ID`, `ESCUREL_DRIVE_LIVE_FOLDER=<path
//! from the drive's root>` names a scratch folder that is made when missing.
//! `ESCUREL_DRIVE_LIVE_NAMESPACE` (default `drive`) is the identity namespace.
//! `scripts/remote-store-live.sh` runs this suite with the Graph one and the
//! start probe.
//! The account must be a content manager of the drive. Each test works in a
//! folder of its own below the scratch folder and moves its files to the
//! trash afterwards. A test whose variables are missing passes without doing
//! anything (it says so on stderr).
//!
//! What these check is what the client relies on and the service does not
//! document: that the previous API version still refuses a write whose
//! `If-Match` is stale (`v2_if_match_still_refuses_a_stale_write` is the test
//! that has to alert when that changes), that the account's own revisions
//! carry its address, and that sizes and hashes are reported.
#![cfg(feature = "drive-store")]

use std::time::{SystemTime, UNIX_EPOCH};

use bytes::Bytes;
use escurel_storage::remote::drive::{DriveConfig, DriveStore};
use escurel_storage::remote::sha256_hex;
use escurel_storage::{ChangesSince, EntryKind, Key, RemoteStore, StoreError};

async fn live() -> Option<DriveStore> {
    let var = |n: &str| std::env::var(n).ok().filter(|v| !v.trim().is_empty());
    let (Some(drive), Some(key)) = (
        var("ESCUREL_DRIVE_LIVE_DRIVE_ID"),
        var("ESCUREL_DRIVE_LIVE_KEY_FILE"),
    ) else {
        eprintln!("skipped: ESCUREL_DRIVE_LIVE_DRIVE_ID and _KEY_FILE are not both set");
        return None;
    };
    let ns = var("ESCUREL_DRIVE_LIVE_NAMESPACE").unwrap_or_else(|| "drive".to_owned());
    let folder = match (
        var("ESCUREL_DRIVE_LIVE_FOLDER_ID"),
        var("ESCUREL_DRIVE_LIVE_FOLDER"),
    ) {
        (Some(id), _) => id,
        (None, Some(path)) => {
            let root =
                DriveStore::open(DriveConfig::new(&drive, &drive, &key, &ns)).expect("client");
            root.ensure_folder(&path).await.expect("scratch folder")
        }
        (None, None) => {
            eprintln!("skipped: neither ESCUREL_DRIVE_LIVE_FOLDER_ID nor _FOLDER is set");
            return None;
        }
    };
    Some(DriveStore::open(DriveConfig::new(drive, folder, key, ns)).expect("client"))
}

/// A path in a folder of the test's own.
fn path(test: &str, name: &str) -> Key {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis();
    Key::new("live", format!("escurel-live-{test}-{stamp}/{name}")).unwrap()
}

#[tokio::test]
#[ignore = "live: needs ESCUREL_DRIVE_LIVE_* (see the module documentation)"]
async fn a_file_is_created_read_and_versioned_with_the_service_account_as_editor() {
    let Some(store) = live().await else { return };
    store.probe().await.unwrap();
    let p = path("basic", "a.md");
    let made = store
        .create(&p, Bytes::from_static(b"one\n"))
        .await
        .unwrap();
    assert_eq!(made.editor.as_deref(), Some(store.service_editor()));
    let again = store.create(&p, Bytes::from_static(b"two\n")).await;
    assert!(matches!(again, Err(StoreError::Changed(_))), "{again:?}");
    let stat = store.stat(&p).await.unwrap().expect("found by path");
    assert_eq!(stat.file.id, made.file.id);
    assert_eq!(stat.sha256, sha256_hex(b"one\n"));
    assert_eq!(stat.size, Some(4));
    let v2 = store
        .replace(&made.file, Bytes::from_static(b"two\n"), &made.version)
        .await
        .unwrap();
    let versions = store.versions(&made.file).await.unwrap();
    assert_eq!(
        versions
            .iter()
            .map(|v| v.version.as_str())
            .collect::<Vec<_>>(),
        [made.version.as_str(), v2.version.as_str()]
    );
    assert!(
        versions
            .iter()
            .all(|v| v.editor.as_deref() == Some(store.service_editor()))
    );
    assert_eq!(versions[0].sha256, sha256_hex(b"one\n"));
    assert_eq!(
        store.read_version(&made.file, &made.version).await.unwrap(),
        Bytes::from_static(b"one\n")
    );
    store.delete(&made.file, &v2.version).await.unwrap();
    assert_eq!(store.stat(&p).await.unwrap(), None);
}

#[tokio::test]
#[ignore = "live: needs ESCUREL_DRIVE_LIVE_* (see the module documentation)"]
async fn v2_if_match_still_refuses_a_stale_write() {
    let Some(store) = live().await else { return };
    let store = std::sync::Arc::new(store);
    let p = path("ifmatch", "a.md");
    let made = store
        .create(&p, Bytes::from_static(b"start\n"))
        .await
        .unwrap();
    let mut head = made.clone();
    // Five writers on the same version at once, several rounds: each round
    // exactly one lands; the others are refused and leave nothing behind.
    for round in 0..5 {
        let writes = (0..5).map(|w| {
            let store = store.clone();
            let file = head.file.clone();
            let expected = head.version.clone();
            tokio::spawn(async move {
                let body = Bytes::from(format!("round {round} writer {w}\n"));
                store.replace(&file, body, &expected).await
            })
        });
        let results: Vec<_> = futures_join(writes.collect()).await;
        let won: Vec<_> = results.iter().filter_map(|r| r.as_ref().ok()).collect();
        assert_eq!(won.len(), 1, "round {round}: {results:?}");
        assert!(
            results
                .iter()
                .filter(|r| r.is_err())
                .all(|r| matches!(r, Err(StoreError::Changed(_)))),
            "round {round}: {results:?}"
        );
        let versions = store.versions(&head.file).await.unwrap();
        let after: Vec<_> = versions
            .iter()
            .skip_while(|v| v.version != head.version)
            .skip(1)
            .collect();
        assert_eq!(after.len(), 1, "round {round}: exactly the winner is new");
        assert_eq!(after[0].version, won[0].version);
        head = won[0].clone();
    }
    assert!(store.halted().is_none(), "no version slipped in");
    store.delete(&head.file, &head.version).await.unwrap();
}

async fn futures_join<T>(handles: Vec<tokio::task::JoinHandle<T>>) -> Vec<T> {
    let mut out = Vec::with_capacity(handles.len());
    for h in handles {
        out.push(h.await.unwrap());
    }
    out
}

/// Poll the change feed from `token` until `id` shows up with `path`.
async fn feed_shows(store: &DriveStore, token: &str, id: &str, path: &str) -> String {
    let started = std::time::Instant::now();
    loop {
        match store.changes(token).await.unwrap() {
            ChangesSince::Changes(c) => {
                if c.entries
                    .iter()
                    .rev()
                    .find(|e| e.id == id)
                    .is_some_and(|e| e.path.as_deref() == Some(path))
                {
                    return c.token;
                }
            }
            ChangesSince::Expired => panic!("a fresh change token expired"),
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(90),
            "the change feed never showed {path}"
        );
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    }
}

#[tokio::test]
#[ignore = "live: needs ESCUREL_DRIVE_LIVE_* (see the module documentation)"]
async fn the_change_feed_listing_lookup_and_rename_follow_the_folder() {
    let Some(store) = live().await else { return };
    let seed_path = path("feed", "seed.md");
    let dir = seed_path.path().rsplit_once('/').unwrap().0.to_owned();
    let seed = store
        .create(&seed_path, Bytes::from_static(b"seed\n"))
        .await
        .unwrap();
    let token = store.change_token().await.unwrap();
    let at = format!("{dir}/feed.md");
    let made = store
        .create(
            &Key::new("live", &at).unwrap(),
            Bytes::from_static(b"feed\n"),
        )
        .await
        .unwrap();
    let token = feed_shows(&store, &token, &made.file.id, &at).await;
    let listed = store.list_folder().await.unwrap();
    assert!(
        listed
            .iter()
            .any(|e| e.id == made.file.id && e.path.as_deref() == Some(at.as_str())),
        "listed"
    );
    let renamed_at = format!("{dir}/feed renamed.md");
    store
        .rename(&made.file, &Key::new("live", &renamed_at).unwrap())
        .await
        .unwrap();
    let found = store.lookup(&made.file.id).await.unwrap().expect("found");
    assert_eq!(found.path.as_deref(), Some(renamed_at.as_str()));
    assert_eq!(found.kind, EntryKind::File);
    feed_shows(&store, &token, &made.file.id, &renamed_at).await;
    let taken = store.rename(&made.file, &seed_path).await;
    assert!(matches!(taken, Err(StoreError::Changed(_))), "{taken:?}");
    let versions = store.versions(&made.file).await.unwrap();
    eprintln!("revisions after a rename: {}", versions.len());
    let head = versions.last().unwrap();
    store.delete(&made.file, &head.version).await.unwrap();
    assert!(store.lookup(&made.file.id).await.unwrap().is_none());
    store.delete(&seed.file, &seed.version).await.unwrap();
}
