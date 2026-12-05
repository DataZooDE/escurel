//! The Graph remote store client against a real document library.
//!
//! Ignored unless asked for: it needs an app registration with write access
//! to one site, its certificate and key, and a drive. Run with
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
//! Optional: `ESCUREL_GRAPH_LIVE_URL`, `ESCUREL_GRAPH_LIVE_LOGIN_URL` (other
//! clouds). Each run writes below `<folder>/run-<random>/` and deletes what
//! it created. Direct edits by a person cannot be automated with app-only
//! credentials; the client's view of them is covered by the mock tests.
#![cfg(feature = "graph-store")]

use bytes::Bytes;
use escurel_storage::remote::graph::{GraphCredentials, GraphStore, GraphStoreConfig};
use escurel_storage::remote::sha256_hex;
use escurel_storage::{Key, RemoteStore, StoreError};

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
    let mut cfg = GraphStoreConfig::new(
        GraphCredentials {
            tenant_id,
            client_id: env("ESCUREL_GRAPH_LIVE_CLIENT_ID")?,
            certificate_file: env("ESCUREL_GRAPH_LIVE_CERT_FILE")?.into(),
            private_key_file: env("ESCUREL_GRAPH_LIVE_KEY_FILE")?.into(),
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
