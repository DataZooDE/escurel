//! The Graph remote store client against a real document library.
//!
//! Ignored unless asked for: it needs an app registration with write access
//! to one site, its certificate and key (or a client secret), and a drive.
//! Run with
//!
//! ```text
//! ESCUREL_GRAPH_LIVE_TENANT_ID=<directory id> \
//! ESCUREL_GRAPH_LIVE_CLIENT_ID=<application id> \
//! ESCUREL_GRAPH_LIVE_CERT_FILE=<cert.pem> ESCUREL_GRAPH_LIVE_KEY_FILE=<key.pem> \
//! ESCUREL_GRAPH_LIVE_DRIVE_ID=<drive id> \
//! ESCUREL_GRAPH_LIVE_FOLDER=<scratch folder, e.g. escurel-live> \
//! cargo test -p escurel-storage --features graph-store --test remote_graph_live -- --ignored
//! ```
//!
//! Instead of the certificate, `ESCUREL_GRAPH_LIVE_CLIENT_SECRET_FILE=<file,
//! mode 600>` signs in with a client secret. Optional:
//! `ESCUREL_GRAPH_LIVE_URL`, `ESCUREL_GRAPH_LIVE_LOGIN_URL` (other clouds).
//! Each run writes below `<folder>/run-<random>/` and deletes what it
//! created (the empty folders stay). Direct edits by a person cannot be
//! automated with app-only credentials; the client's view of them is
//! covered by the mock tests. `scripts/remote-store-live.sh` runs this suite
//! with the shared-drive one and the start probe.
#![cfg(feature = "graph-store")]

use bytes::Bytes;
use escurel_storage::remote::graph::{GraphCredentials, GraphStore, GraphStoreConfig};
use escurel_storage::remote::sha256_hex;
use escurel_storage::{ChangesSince, EntryKind, Key, RemoteStore, StoreError};

fn env(var: &str) -> Option<String> {
    std::env::var(var).ok().filter(|v| !v.trim().is_empty())
}

/// The live store, or `None` (the test then passes vacuously and says so).
fn live() -> Option<(GraphStore, String)> {
    let tenant_id = env("ESCUREL_GRAPH_LIVE_TENANT_ID")?;
    let run = format!(
        "run-{}",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    );
    let client_secret_file = env("ESCUREL_GRAPH_LIVE_CLIENT_SECRET_FILE").map(Into::into);
    let (certificate_file, private_key_file) = if client_secret_file.is_some() {
        (Default::default(), Default::default())
    } else {
        (
            env("ESCUREL_GRAPH_LIVE_CERT_FILE")?.into(),
            env("ESCUREL_GRAPH_LIVE_KEY_FILE")?.into(),
        )
    };
    let mut cfg = GraphStoreConfig::new(
        GraphCredentials {
            tenant_id,
            client_id: env("ESCUREL_GRAPH_LIVE_CLIENT_ID")?,
            certificate_file,
            private_key_file,
            client_secret_file,
        },
        env("ESCUREL_GRAPH_LIVE_DRIVE_ID")?,
        format!("{}/{run}", env("ESCUREL_GRAPH_LIVE_FOLDER")?),
    );
    if let Some(u) = env("ESCUREL_GRAPH_LIVE_URL") {
        cfg.graph_url = u;
    }
    if let Some(u) = env("ESCUREL_GRAPH_LIVE_LOGIN_URL") {
        cfg.login_url = u;
    }
    cfg.identity_namespace = Some("store".to_owned());
    Some((GraphStore::new(cfg).expect("client"), run))
}

fn key(p: &str) -> Key {
    Key::new("live", p).unwrap()
}

#[tokio::test]
#[ignore = "needs a real document library (ESCUREL_GRAPH_LIVE_*)"]
async fn live_conditional_writes_versions_and_editors() {
    let Some((store, run)) = live() else {
        eprintln!("ESCUREL_GRAPH_LIVE_* not set: skipped");
        return;
    };
    eprintln!("writing below {run}");
    let p = key("customer/live.md");
    assert!(store.stat(&p).await.unwrap().is_none());
    let v1 = store
        .create(&p, Bytes::from_static(b"# one\n"))
        .await
        .unwrap();
    assert_eq!(v1.sha256, sha256_hex(b"# one\n"));
    assert_eq!(v1.size, Some(6));
    assert_eq!(v1.editor, None, "an app-only write carries no user id");
    let again = store.create(&p, Bytes::from_static(b"# other\n")).await;
    assert!(matches!(again, Err(StoreError::Changed(_))), "{again:?}");

    let v2 = store
        .replace(&v1.file, Bytes::from_static(b"# two\n"), &v1.version)
        .await
        .unwrap();
    assert_ne!(v2.version, v1.version);
    let stale = store
        .replace(&v1.file, Bytes::from_static(b"# stale\n"), &v1.version)
        .await;
    assert!(matches!(stale, Err(StoreError::Changed(_))), "{stale:?}");

    let head = store.read(&v1.file).await.unwrap();
    assert_eq!(head.body, Bytes::from_static(b"# two\n"));
    assert_eq!(head.meta.version, v2.version);
    let all = store.versions(&v1.file).await.unwrap();
    assert_eq!(
        all.iter().map(|v| v.version.clone()).collect::<Vec<_>>(),
        [v1.version.clone(), v2.version.clone()]
    );
    assert!(all.iter().all(|v| v.editor.is_none()));
    assert_eq!(
        store.read_version(&v1.file, &v1.version).await.unwrap(),
        Bytes::from_static(b"# one\n")
    );

    // Concurrent conditional writes on the same version: at most one lands.
    let body = |i: u8| Bytes::from(format!("# racer {i}\n"));
    let (a, b, c, d) = tokio::join!(
        store.replace(&v1.file, body(0), &v2.version),
        store.replace(&v1.file, body(1), &v2.version),
        store.replace(&v1.file, body(2), &v2.version),
        store.replace(&v1.file, body(3), &v2.version),
    );
    let results = [a, b, c, d];
    let won = results.iter().filter(|r| r.is_ok()).count();
    assert!(won <= 1, "{results:?}");
    assert!(
        results.iter().all(|r| matches!(
            r,
            Ok(_) | Err(StoreError::Changed(_) | StoreError::Unavailable(_))
        )),
        "{results:?}"
    );

    let head = store.stat(&p).await.unwrap().unwrap();
    let stale = store.delete(&v1.file, &v1.version).await;
    assert!(matches!(stale, Err(StoreError::Changed(_))), "{stale:?}");
    store.delete(&v1.file, &head.version).await.unwrap();
    assert!(store.stat(&p).await.unwrap().is_none());
}

/// Poll the change feed from `token` until `id` shows up with `path`.
async fn feed_shows(store: &GraphStore, token: &str, id: &str, path: &str) -> String {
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
            ChangesSince::Expired => panic!("a fresh delta token expired"),
        }
        assert!(
            started.elapsed() < std::time::Duration::from_secs(90),
            "the change feed never showed {path}"
        );
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    }
}

#[tokio::test]
#[ignore = "needs a real document library (ESCUREL_GRAPH_LIVE_*)"]
async fn live_change_feed_listing_lookup_and_rename() {
    let Some((store, run)) = live() else {
        eprintln!("ESCUREL_GRAPH_LIVE_* not set: skipped");
        return;
    };
    eprintln!("writing below {run}");
    // A first file makes the run folder, so the feed can start there.
    let seed = store
        .create(&key("customer/seed.md"), Bytes::from_static(b"# seed\n"))
        .await
        .unwrap();
    let token = store.change_token().await.unwrap();
    let made = store
        .create(&key("customer/feed.md"), Bytes::from_static(b"# feed\n"))
        .await
        .unwrap();
    let token = feed_shows(&store, &token, &made.file.id, "customer/feed.md").await;
    let (with, without) = store.delta_path_counts();
    eprintln!("delta items with parentReference.path: {with}, without (read by id): {without}");
    let listed = store.list_folder().await.unwrap();
    assert!(
        listed
            .iter()
            .any(|e| e.id == made.file.id && e.path.as_deref() == Some("customer/feed.md")),
        "{listed:?}"
    );
    // A rename by id keeps the id and its versions.
    store
        .rename(&made.file, &key("customer/feed-renamed.md"))
        .await
        .unwrap();
    let found = store.lookup(&made.file.id).await.unwrap().expect("found");
    assert_eq!(found.path.as_deref(), Some("customer/feed-renamed.md"));
    assert_eq!(found.kind, EntryKind::File);
    feed_shows(&store, &token, &made.file.id, "customer/feed-renamed.md").await;
    // Onto a taken name: refused as changed.
    let taken = store.rename(&made.file, &key("customer/seed.md")).await;
    assert!(matches!(taken, Err(StoreError::Changed(_))), "{taken:?}");
    let renamed = store
        .stat(&key("customer/feed-renamed.md"))
        .await
        .unwrap()
        .expect("at the new name");
    assert_eq!(renamed.file.id, made.file.id);
    // Whether a rename adds a version (the mirror treats a version with the
    // same bytes as no edit either way).
    let versions = store.versions(&renamed.file).await.unwrap();
    eprintln!("versions after a rename: {}", versions.len());
    assert!(versions.iter().all(|v| v.sha256 == made.sha256));
    store.delete(&renamed.file, &renamed.version).await.unwrap();
    assert!(store.lookup(&made.file.id).await.unwrap().is_none());
    store.delete(&seed.file, &seed.version).await.unwrap();
}
