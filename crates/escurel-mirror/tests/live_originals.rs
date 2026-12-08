//! Original files against the real stores: a binary original is created in
//! `originals/` with its media type, one above 5 MB as well (larger than a
//! single multipart request should carry), the same bytes again write no
//! second file, a name taken by another file moves the original to its
//! second name, and a change and a deletion of an original in the store are
//! notices that an operator acknowledges. Ignored unless asked for; the
//! variables are those of `live_start.rs` (`ESCUREL_GRAPH_LIVE_*`,
//! `ESCUREL_DRIVE_LIVE_*`).
//!
//! Each run works in a fresh folder below the scratch folder, named by
//! `ESCUREL_LIVE_RUN_FOLDER` (default `e2e-orig-<millis>`), and deletes the
//! files it wrote; the run folder itself is left for the caller to remove.
//! `scripts/remote-store-live.sh` runs it with the clients' suites.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use bytes::Bytes;
use escurel_mirror::{
    Access, MARKER_PATH, Mirror, MirrorOptions, MirrorScope, OriginalNotice, OriginalUpload,
    OriginalWritten, WorkingCopy, WorkingCopyError,
};
use escurel_storage::remote::sha256_hex;
use escurel_storage::{Key, RemoteStore};
use tokio::sync::Mutex;

const TENANT: &str = "live";

fn env(var: &str) -> Option<String> {
    std::env::var(var).ok().filter(|v| !v.trim().is_empty())
}

fn run_folder() -> String {
    env("ESCUREL_LIVE_RUN_FOLDER").unwrap_or_else(|| {
        let ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_millis();
        format!("e2e-orig-{ms}")
    })
}

fn graph(run: &str) -> Option<Arc<dyn RemoteStore>> {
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
        format!("{}/{run}", env("ESCUREL_GRAPH_LIVE_FOLDER")?),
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

async fn drive(run: &str) -> Option<(Arc<dyn RemoteStore>, String)> {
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
    let folder = at.ensure_folder(run).await.expect("a fresh folder");
    let store = DriveStore::open(DriveConfig::new(drive, folder, key, ns)).expect("client");
    let service = store.service_editor().to_owned();
    Some((Arc::new(store), service))
}

/// No pages: only originals are written here.
struct NoPages;

#[async_trait::async_trait]
impl WorkingCopy for NoPages {
    async fn apply(&self, _: &str, _: &str, _: Option<&str>) -> Result<(), WorkingCopyError> {
        Err("no page is written here".into())
    }

    async fn draft_open(&self, _: &str) -> Result<bool, WorkingCopyError> {
        Ok(false)
    }
}

/// Bytes that do not compress and are not text.
fn binary(len: usize, seed: u8) -> Bytes {
    let mut out = Vec::with_capacity(len + 32);
    let mut block = sha256_hex(&[seed]).into_bytes();
    while out.len() < len {
        let digest = <sha2::Sha256 as sha2::Digest>::digest(&block);
        out.extend_from_slice(&digest);
        block = digest.to_vec();
    }
    out.truncate(len);
    Bytes::from(out)
}

async fn upload(
    m: &Mirror,
    gate: &Mutex<()>,
    page_id: &str,
    name: &str,
    content_type: &str,
    body: &Bytes,
) -> OriginalWritten {
    m.write_original(
        gate,
        &OriginalUpload {
            page_id,
            blob_id: &format!("sha256:{}", sha256_hex(body)),
            name,
            content_type,
            body: body.clone(),
            principal: Some("live"),
        },
    )
    .await
    .unwrap_or_else(|e| panic!("{name}: {e}"))
}

async fn originals_round(remote: Arc<dyn RemoteStore>, service: Option<String>) {
    let dir = tempfile::tempdir().unwrap();
    let gate = Mutex::new(());
    let m = Mirror::open(
        &dir.path().join("tenant"),
        TENANT,
        MirrorScope::new(["customer"]).with_original_kinds(["contract"]),
        Arc::clone(&remote),
        MirrorOptions {
            instance_id: Some("live-originals".to_owned()),
            service_editor: service,
            settle: std::time::Duration::ZERO,
            ..MirrorOptions::default()
        },
    )
    .unwrap();
    assert_eq!(m.start().await.unwrap().access, Access::Writable);
    m.sync(&NoPages, &gate).await.unwrap();

    // A small binary original.
    let small = binary(40_000, 1);
    let page = "markdown/instances/contract/doc-000000000001.md";
    let row = upload(
        &m,
        &gate,
        page,
        "Signed contract",
        "application/pdf",
        &small,
    )
    .await;
    assert!(matches!(row, OriginalWritten::Written(_)), "{row:?}");
    assert_eq!(row.row().remote_path, "originals/Signed contract.pdf");
    let at = Key::new(TENANT, "originals/Signed contract.pdf").unwrap();
    let meta = remote.stat(&at).await.unwrap().expect("the file");
    let read = remote.read(&meta.file).await.unwrap();
    assert_eq!(read.body, small, "the bytes as uploaded");
    eprintln!(
        "small original: {} bytes at {}",
        small.len(),
        row.row().remote_path
    );

    // The same bytes again: nothing written.
    let again = upload(
        &m,
        &gate,
        page,
        "Signed contract",
        "application/pdf",
        &small,
    )
    .await;
    assert!(matches!(again, OriginalWritten::Existing(_)), "{again:?}");

    // Above 5 MB.
    let large = binary(6 * 1024 * 1024 + 123, 2);
    let big_page = "markdown/instances/contract/doc-000000000002.md";
    let started = std::time::Instant::now();
    let row = upload(&m, &gate, big_page, "Large scan", "image/tiff", &large).await;
    assert_eq!(row.row().remote_path, "originals/Large scan.tiff");
    let meta = remote
        .stat(&Key::new(TENANT, "originals/Large scan.tiff").unwrap())
        .await
        .unwrap()
        .expect("the large file");
    assert_eq!(meta.size, Some(large.len() as u64));
    let read = remote.read(&meta.file).await.unwrap();
    assert!(read.body == large, "the large file's bytes as uploaded");
    eprintln!(
        "large original: {} bytes in {:.1}s",
        large.len(),
        started.elapsed().as_secs_f32()
    );

    // The name taken by another file: the second name.
    let other = binary(1000, 3);
    let third = "markdown/instances/contract/doc-000000000003.md";
    let row = upload(
        &m,
        &gate,
        third,
        "Signed contract",
        "application/pdf",
        &other,
    )
    .await;
    let short = &sha256_hex(&other)[..8];
    assert_eq!(
        row.row().remote_path,
        format!("originals/Signed contract ({short}).pdf")
    );

    // Our own writes are nobody's change.
    let r = m.sync(&NoPages, &gate).await.unwrap();
    assert!(r.originals.is_empty() && r.filed.is_empty(), "{r:?}");

    // A change and a deletion in the store: notices, nothing written back.
    let meta = remote.stat(&at).await.unwrap().unwrap();
    remote
        .replace(&meta.file, binary(500, 4), &meta.version)
        .await
        .unwrap();
    let second = Key::new(TENANT, format!("originals/Signed contract ({short}).pdf")).unwrap();
    let gone = remote.stat(&second).await.unwrap().unwrap();
    remote.delete(&gone.file, &gone.version).await.unwrap();
    // The change feed may lag a little behind.
    let mut noted = Vec::new();
    for _ in 0..20 {
        let r = m.sync(&NoPages, &gate).await.unwrap();
        noted.extend(r.originals);
        if noted.len() >= 2 {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_secs(3)).await;
    }
    noted.sort();
    assert_eq!(noted, [page, third], "notices");
    let status = m.status().unwrap();
    assert_eq!(
        (status.originals.changed, status.originals.deleted),
        (1, 1),
        "{status:?}"
    );
    assert_eq!(
        m.ack_original(&gate, page).await.unwrap(),
        Some(OriginalNotice::Changed)
    );
    assert_eq!(
        m.ack_original(&gate, third).await.unwrap(),
        Some(OriginalNotice::Deleted)
    );
    let status = m.status().unwrap();
    assert!(status.originals.notices.is_empty(), "{status:?}");
    assert_eq!(status.originals.files, 2);
    eprintln!("notices raised and acknowledged");

    // Clean up the files of this run (the run folder is removed by the caller).
    for path in [
        "originals/Signed contract.pdf",
        "originals/Large scan.tiff",
        MARKER_PATH,
    ] {
        if let Some(meta) = remote.stat(&Key::new(TENANT, path).unwrap()).await.unwrap() {
            remote.delete(&meta.file, &meta.version).await.unwrap();
        }
    }
}

#[tokio::test]
#[ignore = "needs a real document library (ESCUREL_GRAPH_LIVE_*)"]
async fn graph_writes_originals_and_notes_changes_to_them() {
    let run = run_folder();
    let Some(remote) = graph(&run) else {
        eprintln!("ESCUREL_GRAPH_LIVE_* not set: skipped");
        return;
    };
    eprintln!("graph run folder: {run}");
    originals_round(remote, None).await;
}

#[tokio::test]
#[ignore = "needs a real shared drive (ESCUREL_DRIVE_LIVE_*)"]
async fn drive_writes_originals_and_notes_changes_to_them() {
    let run = run_folder();
    let Some((remote, service)) = drive(&run).await else {
        eprintln!("ESCUREL_DRIVE_LIVE_* not set: skipped");
        return;
    };
    eprintln!("drive run folder: {run}");
    originals_round(remote, Some(service)).await;
}
