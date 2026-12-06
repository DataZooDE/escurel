//! The mirror's start check against the real stores: claim the ownership
//! marker in an empty folder, run the probe (write, read, conditional
//! replace, refused stale replace, move, delete), start again and claim the
//! next generation. Ignored unless asked for; the variables are those of
//! the clients' live suites (`crates/escurel-storage/tests/remote_*_live.rs`):
//!
//! * Graph: `ESCUREL_GRAPH_LIVE_TENANT_ID`, `_CLIENT_ID`, `_CERT_FILE` and
//!   `_KEY_FILE` (or `_CLIENT_SECRET_FILE`), `_DRIVE_ID`, `_FOLDER`.
//! * Shared drive: `ESCUREL_DRIVE_LIVE_DRIVE_ID`, `_KEY_FILE`, and
//!   `_FOLDER_ID` or `_FOLDER`.
//!
//! Each run works in a fresh folder below the scratch folder and deletes the
//! marker afterwards (the empty folders stay). `scripts/remote-store-live.sh`
//! runs it with the clients' suites.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use escurel_mirror::{Access, MARKER_PATH, Mirror, MirrorOptions, MirrorScope};
use escurel_storage::{Key, RemoteStore};

fn env(var: &str) -> Option<String> {
    std::env::var(var).ok().filter(|v| !v.trim().is_empty())
}

fn stamp() -> u128 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_millis()
}

fn graph() -> Option<Arc<dyn RemoteStore>> {
    use escurel_storage::remote::graph::{GraphCredentials, GraphStore, GraphStoreConfig};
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
            tenant_id: env("ESCUREL_GRAPH_LIVE_TENANT_ID")?,
            client_id: env("ESCUREL_GRAPH_LIVE_CLIENT_ID")?,
            certificate_file,
            private_key_file,
            client_secret_file,
        },
        env("ESCUREL_GRAPH_LIVE_DRIVE_ID")?,
        format!("{}/start-{}", env("ESCUREL_GRAPH_LIVE_FOLDER")?, stamp()),
    );
    if let Some(u) = env("ESCUREL_GRAPH_LIVE_URL") {
        cfg.graph_url = u;
    }
    if let Some(u) = env("ESCUREL_GRAPH_LIVE_LOGIN_URL") {
        cfg.login_url = u;
    }
    cfg.identity_namespace = Some("store".to_owned());
    Some(Arc::new(GraphStore::new(cfg).expect("client")))
}

async fn drive() -> Option<Arc<dyn RemoteStore>> {
    use escurel_storage::remote::drive::{DriveConfig, DriveStore};
    let drive = env("ESCUREL_DRIVE_LIVE_DRIVE_ID")?;
    let key = env("ESCUREL_DRIVE_LIVE_KEY_FILE")?;
    let ns = env("ESCUREL_DRIVE_LIVE_NAMESPACE").unwrap_or_else(|| "drive".to_owned());
    let parent = match (
        env("ESCUREL_DRIVE_LIVE_FOLDER_ID"),
        env("ESCUREL_DRIVE_LIVE_FOLDER"),
    ) {
        (Some(id), _) => id,
        (None, Some(path)) => {
            let root = DriveStore::open(DriveConfig::new(&drive, &drive, &key, &ns)).ok()?;
            root.ensure_folder(&path).await.expect("scratch folder")
        }
        (None, None) => return None,
    };
    let at = DriveStore::open(DriveConfig::new(&drive, &parent, &key, &ns)).expect("client");
    let folder = at
        .ensure_folder(&format!("start-{}", stamp()))
        .await
        .expect("a fresh folder");
    Some(Arc::new(
        DriveStore::open(DriveConfig::new(drive, folder, key, ns)).expect("client"),
    ))
}

async fn start_twice(remote: Arc<dyn RemoteStore>) {
    let dir = tempfile::tempdir().unwrap();
    let open = || {
        Mirror::open(
            &dir.path().join("tenant"),
            "live",
            MirrorScope::new(["customer"]),
            Arc::clone(&remote),
            MirrorOptions {
                instance_id: Some("live-start".to_owned()),
                ..MirrorOptions::default()
            },
        )
        .unwrap()
    };
    let first = open().start().await.unwrap();
    assert_eq!(first.access, Access::Writable, "{first:?}");
    let listed = remote.list_folder().await.unwrap();
    let paths: Vec<_> = listed.iter().filter_map(|e| e.path.clone()).collect();
    assert_eq!(paths, [MARKER_PATH], "only the marker is left: {paths:?}");
    let generation = open().status().unwrap().generation;
    let m = open();
    let second = m.start().await.unwrap();
    assert_eq!(second.access, Access::Writable, "{second:?}");
    assert!(
        m.status().unwrap().generation > generation,
        "a new claim takes a new generation"
    );
    let marker = remote
        .stat(&Key::new("live", MARKER_PATH).unwrap())
        .await
        .unwrap()
        .expect("the marker");
    remote.delete(&marker.file, &marker.version).await.unwrap();
}

#[tokio::test]
#[ignore = "needs a real document library (ESCUREL_GRAPH_LIVE_*)"]
async fn graph_start_check_claims_probes_and_claims_again() {
    let Some(remote) = graph() else {
        eprintln!("ESCUREL_GRAPH_LIVE_* not set: skipped");
        return;
    };
    start_twice(remote).await;
}

#[tokio::test]
#[ignore = "needs a real shared drive (ESCUREL_DRIVE_LIVE_*)"]
async fn drive_start_check_claims_probes_and_claims_again() {
    let Some(remote) = drive().await else {
        eprintln!("ESCUREL_DRIVE_LIVE_* not set: skipped");
        return;
    };
    start_twice(remote).await;
}
