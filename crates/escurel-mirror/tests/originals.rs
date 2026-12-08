//! Original files (the retained blobs of document instances) written to the
//! remote store's `originals/` folder, against the fake remote store: the
//! write, a repeated upload, a name taken by another file, refusals, unclear
//! answers and crashes settled by recovery, and changes in the store that
//! become notices, never proposals.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use escurel_mirror::{
    Access, Mirror, MirrorError, MirrorOptions, MirrorScope, MirrorStep, OriginalNotice,
    OriginalUpload, OriginalWritten, StepHook, WorkingCopy, WorkingCopyError,
};
use escurel_storage::remote::fake::{FakeFault, FakeRemoteStore};
use escurel_storage::remote::sha256_hex;
use escurel_storage::{Key, StoreError};
use tokio::sync::Mutex;

const TENANT: &str = "acme";
const DOC: &str = "markdown/instances/contract/doc-0123456789ab.md";
const PDF: &str = "application/pdf";

fn key(p: &str) -> Key {
    Key::new(TENANT, p).unwrap()
}

/// A working copy without pages: originals never touch it.
struct NoPages;

#[async_trait]
impl WorkingCopy for NoPages {
    async fn apply(
        &self,
        _page_id: &str,
        _content: &str,
        _principal: Option<&str>,
    ) -> Result<(), WorkingCopyError> {
        Err("no page is written here".into())
    }

    async fn draft_open(&self, _draft_id: &str) -> Result<bool, WorkingCopyError> {
        Ok(false)
    }
}

fn options() -> MirrorOptions {
    MirrorOptions {
        remote_timeout: Duration::from_secs(5),
        service_editor: Some(FakeRemoteStore::SERVICE_EDITOR.to_owned()),
        instance_id: Some("inst-a".to_owned()),
        settle: Duration::ZERO,
        owner_recheck: Duration::ZERO,
        max_remote_bytes: 1024,
        ..MirrorOptions::default()
    }
}

struct Fx {
    dir: tempfile::TempDir,
    fake: Arc<FakeRemoteStore>,
    gate: Mutex<()>,
}

impl Fx {
    fn new() -> Self {
        Self {
            dir: tempfile::tempdir().unwrap(),
            fake: Arc::new(FakeRemoteStore::new()),
            gate: Mutex::new(()),
        }
    }

    fn open(&self) -> Mirror {
        Mirror::open(
            self.dir.path(),
            TENANT,
            MirrorScope::new(["customer"]).with_original_kinds(["contract"]),
            Arc::clone(&self.fake) as _,
            options(),
        )
        .unwrap()
    }

    async fn started(&self) -> Mirror {
        let m = self.open();
        let report = m.start().await.unwrap();
        assert_eq!(report.access, Access::Writable, "{report:?}");
        m
    }

    async fn upload(
        &self,
        m: &Mirror,
        page_id: &str,
        name: &str,
        body: &[u8],
    ) -> Result<OriginalWritten, MirrorError> {
        let blob = format!("sha256:{}", sha256_hex(body));
        m.write_original(
            &self.gate,
            &OriginalUpload {
                page_id,
                blob_id: &blob,
                name,
                content_type: PDF,
                body: Bytes::copy_from_slice(body),
                principal: Some("uploader"),
            },
        )
        .await
    }

    async fn sync(&self, m: &Mirror) -> escurel_mirror::SyncReport {
        m.sync(&NoPages, &self.gate).await.unwrap()
    }

    fn originals_paths(&self) -> Vec<String> {
        self.fake
            .paths()
            .into_iter()
            .filter(|p| p.starts_with("originals/"))
            .collect()
    }
}

/// A hook that parks the write at `step` for good and says so on `reached`.
fn park_at(step: MirrorStep, reached: Arc<tokio::sync::Notify>) -> StepHook {
    Arc::new(move |s| {
        let reached = Arc::clone(&reached);
        Box::pin(async move {
            if s == step {
                reached.notify_one();
                std::future::pending::<()>().await;
            }
        })
    })
}

#[tokio::test]
async fn an_upload_writes_its_original_once_with_its_type_and_records_it() {
    let f = Fx::new();
    let m = f.started().await;
    let written = f.upload(&m, DOC, "Contract", b"%PDF-1 one").await.unwrap();
    let OriginalWritten::Written(row) = written else {
        panic!("written: {written:?}")
    };
    assert_eq!(row.remote_path, "originals/Contract.pdf");
    assert_eq!(row.page_id, DOC);
    assert_eq!(row.size, 10);
    assert_eq!(row.sha256, sha256_hex(b"%PDF-1 one"));
    assert_eq!(
        f.fake.head_body(&key("originals/Contract.pdf")).unwrap(),
        Bytes::from_static(b"%PDF-1 one")
    );
    assert_eq!(
        f.fake
            .content_type(&key("originals/Contract.pdf"))
            .as_deref(),
        Some(PDF)
    );
    assert!(m.journal().unwrap().is_empty());
    // The same bytes again for the same page: nothing written.
    let writes = f.fake.write_calls();
    let again = f.upload(&m, DOC, "Contract", b"%PDF-1 one").await.unwrap();
    assert!(matches!(again, OriginalWritten::Existing(_)), "{again:?}");
    assert_eq!(f.fake.write_calls(), writes);
    assert_eq!(f.originals_paths(), ["originals/Contract.pdf"]);
    // The status counts it, without notices.
    let status = m.status().unwrap();
    assert_eq!(status.originals.files, 1);
    assert!(status.originals.notices.is_empty());
    // A page of a kind not listed has no original.
    assert!(!m.writes_original("markdown/instances/memo/doc-1.md"));
    assert!(matches!(
        f.upload(&m, "markdown/instances/memo/doc-1.md", "x", b"x")
            .await,
        Err(MirrorError::NotMirrored(_))
    ));
}

#[tokio::test]
async fn a_name_taken_by_another_file_moves_the_original_to_its_second_name() {
    let f = Fx::new();
    let m = f.started().await;
    f.fake.edit(
        &key("originals/Offer.pdf"),
        Bytes::from_static(b"someone else's"),
        Some("store:alice"),
    );
    let body = b"%PDF ours";
    let row = f.upload(&m, DOC, "Offer.pdf", body).await.unwrap();
    let short = &sha256_hex(body)[..8];
    assert_eq!(
        row.row().remote_path,
        format!("originals/Offer ({short}).pdf")
    );
    assert_eq!(
        f.fake.head_body(&key("originals/Offer.pdf")).unwrap(),
        Bytes::from_static(b"someone else's"),
        "the other file is untouched"
    );
    // Both names taken by other files: refused as changed.
    let other = "markdown/instances/contract/doc-other.md";
    let body2 = b"%PDF two";
    let short2 = &sha256_hex(body2)[..8];
    f.fake
        .edit(&key("originals/Two.pdf"), Bytes::from_static(b"a"), None);
    f.fake.edit(
        &key(&format!("originals/Two ({short2}).pdf")),
        Bytes::from_static(b"b"),
        None,
    );
    let refused = f.upload(&m, other, "Two.pdf", body2).await.unwrap_err();
    assert!(
        matches!(refused, MirrorError::Store(StoreError::Changed(_))),
        "{refused:?}"
    );
    assert!(m.original(other).unwrap().is_none());
    assert!(
        m.journal()
            .unwrap()
            .iter()
            .all(|e| e.result_version.is_some())
    );
}

#[tokio::test]
async fn the_same_bytes_put_there_by_someone_else_are_not_taken() {
    let f = Fx::new();
    let m = f.started().await;
    f.fake.edit(
        &key("originals/Same.pdf"),
        Bytes::from_static(b"%PDF same"),
        Some("store:alice"),
    );
    // The journal shows no write of ours to that path: the second name.
    let row = f.upload(&m, DOC, "Same.pdf", b"%PDF same").await.unwrap();
    let short = &sha256_hex(b"%PDF same")[..8];
    assert_eq!(
        row.row().remote_path,
        format!("originals/Same ({short}).pdf")
    );
    assert_eq!(
        f.fake.head_body(&key("originals/Same.pdf")).unwrap(),
        Bytes::from_static(b"%PDF same"),
        "the person's file is untouched"
    );
}

#[tokio::test]
async fn an_upload_is_refused_when_the_store_cannot_take_it() {
    let f = Fx::new();
    let m = f.started().await;
    // Above the limit: refused before anything is written.
    let writes = f.fake.write_calls();
    let big = vec![b'x'; 2048];
    assert!(matches!(
        m.check_original(2048),
        Err(MirrorError::TooLarge {
            size: 2048,
            limit: 1024
        })
    ));
    assert!(matches!(
        f.upload(&m, DOC, "Big.pdf", &big).await,
        Err(MirrorError::TooLarge { .. })
    ));
    assert_eq!(f.fake.write_calls(), writes);
    assert!(m.journal().unwrap().is_empty());
    // Unreachable: the write answers unavailable and nothing is recorded.
    f.fake.push_fault(FakeFault::Unavailable);
    let e = f.upload(&m, DOC, "A.pdf", b"%PDF a").await.unwrap_err();
    assert!(
        matches!(e, MirrorError::Store(StoreError::Unavailable(_))),
        "{e:?}"
    );
    assert!(m.original(DOC).unwrap().is_none());
    // A store that is down (the breaker open) refuses before writing.
    f.fake.set_reachable(false);
    for _ in 0..3 {
        let _ = f.upload(&m, DOC, "A.pdf", b"%PDF a").await;
    }
    assert!(matches!(m.access(), Access::Unavailable { .. }));
    assert!(matches!(
        m.check_original(10),
        Err(MirrorError::Store(StoreError::Unavailable(_)))
    ));
    f.fake.set_reachable(true);
    f.sync(&m).await;
    assert_eq!(m.access(), Access::Writable);
    f.upload(&m, DOC, "A.pdf", b"%PDF a").await.unwrap();
    // Detached: refused, and the originals are forgotten, the files stay.
    m.detach(&f.gate).await.unwrap();
    assert!(m.originals().unwrap().is_empty());
    assert_eq!(f.originals_paths(), ["originals/A.pdf"]);
    assert!(matches!(
        m.check_original(10),
        Err(MirrorError::Store(StoreError::Unavailable(_)))
    ));
}

#[tokio::test]
async fn a_lost_reply_is_resolved_by_looking_at_the_path() {
    let f = Fx::new();
    let m = f.started().await;
    f.fake.push_fault(FakeFault::LoseReply);
    let row = f.upload(&m, DOC, "Lost.pdf", b"%PDF lost").await.unwrap();
    assert_eq!(row.row().remote_path, "originals/Lost.pdf");
    assert_eq!(f.originals_paths(), ["originals/Lost.pdf"]);
    assert!(m.journal().unwrap().is_empty());
}

#[tokio::test]
async fn a_write_that_lands_late_is_recorded_by_recovery_and_never_copied_twice() {
    let f = Fx::new();
    let m = f.started().await;
    f.fake.push_fault(FakeFault::CommitLate);
    let e = f
        .upload(&m, DOC, "Late.pdf", b"%PDF late")
        .await
        .unwrap_err();
    assert!(
        matches!(e, MirrorError::Store(StoreError::Unavailable(_))),
        "{e:?}"
    );
    assert!(m.original(DOC).unwrap().is_none());
    // The write commits afterwards; recovery finds it within the day.
    assert_eq!(f.fake.land_late(), 1);
    let summary = m.recover(&NoPages, &f.gate).await.unwrap();
    assert_eq!(summary.finalised, [DOC], "{summary:?}");
    assert_eq!(
        m.original(DOC).unwrap().unwrap().remote_path,
        "originals/Late.pdf"
    );
    // The upload repeated: nothing more is written.
    let again = f.upload(&m, DOC, "Late.pdf", b"%PDF late").await.unwrap();
    assert!(matches!(again, OriginalWritten::Existing(_)));
    assert_eq!(f.originals_paths(), ["originals/Late.pdf"]);
    assert!(m.journal().unwrap().is_empty());
}

#[tokio::test]
async fn a_repeat_after_a_late_commit_lands_takes_the_file_instead_of_copying_it() {
    let f = Fx::new();
    let m = f.started().await;
    f.fake.push_fault(FakeFault::CommitLate);
    assert!(f.upload(&m, DOC, "Late.pdf", b"%PDF late").await.is_err());
    // The repeated upload lands the late write first (the fake commits it at
    // the start of the next write), finds these bytes at the name, takes them.
    let row = f.upload(&m, DOC, "Late.pdf", b"%PDF late").await.unwrap();
    assert_eq!(row.row().remote_path, "originals/Late.pdf");
    assert_eq!(f.originals_paths(), ["originals/Late.pdf"]);
    // The abandoned entry it leaves is settled without a second file.
    m.recover(&NoPages, &f.gate).await.unwrap();
    assert_eq!(f.originals_paths(), ["originals/Late.pdf"]);
}

/// A write whose future is dropped at `step` (the process gone there),
/// then recovery in a new process over the same directories.
async fn crash_at(step: MirrorStep, expect_file: bool) {
    let f = Fx::new();
    {
        let reached = Arc::new(tokio::sync::Notify::new());
        let m = f
            .started()
            .await
            .with_hook(park_at(step, Arc::clone(&reached)));
        let up = f.upload(&m, DOC, "Crash.pdf", b"%PDF crash");
        // The write runs until it parks at the step; then it is dropped
        // there, as a process killed at that point.
        tokio::select! {
            out = up => panic!("[{step:?}] the write must stop at the step: {out:?}"),
            () = reached.notified() => {}
            () = tokio::time::sleep(Duration::from_secs(30)) => {
                panic!("[{step:?}] the step was never reached")
            }
        }
    }
    let m = f.started().await;
    let summary = m.recover(&NoPages, &f.gate).await.unwrap();
    let paths = f.originals_paths();
    if expect_file {
        assert_eq!(paths, ["originals/Crash.pdf"], "[{step:?}] {summary:?}");
        assert!(m.original(DOC).unwrap().is_some(), "[{step:?}] recorded");
    } else {
        assert!(paths.is_empty(), "[{step:?}] {paths:?}");
        assert!(m.original(DOC).unwrap().is_none());
    }
    // The upload repeated after the restart: exactly one file, recorded,
    // nothing left in the journal that recovery still has to settle.
    f.upload(&m, DOC, "Crash.pdf", b"%PDF crash").await.unwrap();
    assert_eq!(f.originals_paths(), ["originals/Crash.pdf"], "[{step:?}]");
    assert_eq!(m.pending_count().unwrap(), 0, "[{step:?}]");
}

#[tokio::test]
async fn a_crash_at_each_step_of_an_original_write_is_settled_by_recovery() {
    crash_at(MirrorStep::Reserved, false).await;
    crash_at(MirrorStep::RemoteDone, true).await;
    crash_at(MirrorStep::OriginalRecorded, true).await;
}

#[tokio::test]
async fn changes_in_the_store_are_notices_never_proposals_and_nothing_is_written_back() {
    let f = Fx::new();
    let m = f.started().await;
    f.upload(&m, DOC, "Kept.pdf", b"%PDF kept").await.unwrap();
    let second = "markdown/instances/contract/doc-second.md";
    f.upload(&m, second, "Gone.pdf", b"%PDF gone")
        .await
        .unwrap();
    let third = "markdown/instances/contract/doc-third.md";
    f.upload(&m, third, "Moved.pdf", b"%PDF moved")
        .await
        .unwrap();
    f.sync(&m).await; // the token
    // Someone edits one, deletes one, renames one, and drops an unknown file.
    f.fake.edit(
        &key("originals/Kept.pdf"),
        Bytes::from_static(b"%PDF edited"),
        Some("store:alice"),
    );
    f.fake.remove(&key("originals/Gone.pdf"));
    f.fake
        .rename_direct(&key("originals/Moved.pdf"), "originals/Renamed.pdf");
    f.fake.edit(
        &key("originals/unknown.pdf"),
        Bytes::from_static(b"x"),
        Some("store:alice"),
    );
    let writes = f.fake.write_calls();
    let report = f.sync(&m).await;
    assert_eq!(f.fake.write_calls(), writes, "nothing is written back");
    assert!(
        report.filed.is_empty() && report.observed.is_empty(),
        "{report:?}"
    );
    assert_eq!(report.ignored.originals, 1, "the unknown file: {report:?}");
    let mut noted = report.originals.clone();
    noted.sort();
    let mut expected = vec![DOC.to_owned(), second.to_owned(), third.to_owned()];
    expected.sort();
    assert_eq!(noted, expected);
    let status = m.status().unwrap();
    assert_eq!(
        (
            status.originals.changed,
            status.originals.deleted,
            status.originals.moved
        ),
        (1, 1, 1),
        "{status:?}"
    );
    assert!(status.waiting.is_empty() && status.problems.is_empty());
    let moved = status
        .originals
        .notices
        .iter()
        .find(|n| n.page_id == third)
        .unwrap();
    assert_eq!(moved.notice, OriginalNotice::Moved);
    assert_eq!(moved.path.as_deref(), Some("originals/Renamed.pdf"));
    assert!(moved.since_ms > 0);
    // A second run changes nothing.
    let again = f.sync(&m).await;
    assert!(again.originals.is_empty(), "{again:?}");
    // The edit undone (our bytes again): the notice clears by itself.
    f.fake.edit(
        &key("originals/Kept.pdf"),
        Bytes::from_static(b"%PDF kept"),
        Some("store:alice"),
    );
    f.sync(&m).await;
    assert!(m.original(DOC).unwrap().unwrap().notice.is_none());
    // Acknowledged: the moved file's new path is the one known; the deleted
    // one is no longer tracked.
    assert_eq!(
        m.ack_original(&f.gate, third).await.unwrap(),
        Some(OriginalNotice::Moved)
    );
    assert_eq!(
        m.original(third).unwrap().unwrap().remote_path,
        "originals/Renamed.pdf"
    );
    assert_eq!(
        m.ack_original(&f.gate, second).await.unwrap(),
        Some(OriginalNotice::Deleted)
    );
    assert!(m.original(second).unwrap().is_none());
    assert_eq!(m.ack_original(&f.gate, DOC).await.unwrap(), None);
    let status = m.status().unwrap();
    assert_eq!(status.originals.files, 2);
    assert!(status.originals.notices.is_empty(), "{status:?}");
    // Edited again and acknowledged: the version found becomes the known one,
    // so the next run does not raise it again.
    f.fake.edit(
        &key("originals/Kept.pdf"),
        Bytes::from_static(b"%PDF v3"),
        Some("store:alice"),
    );
    f.sync(&m).await;
    assert_eq!(
        m.ack_original(&f.gate, DOC).await.unwrap(),
        Some(OriginalNotice::Changed)
    );
    f.fake.edit(
        &key("originals/unknown.pdf"),
        Bytes::from_static(b"y"),
        None,
    );
    f.fake.expire_changes();
    let full = f.sync(&m).await;
    assert!(full.full_listing && full.originals.is_empty(), "{full:?}");
    assert!(m.original(DOC).unwrap().unwrap().notice.is_none());
}

#[tokio::test]
async fn a_full_listing_finds_an_original_gone_while_the_token_was_lost() {
    let f = Fx::new();
    let m = f.started().await;
    f.upload(&m, DOC, "Kept.pdf", b"%PDF kept").await.unwrap();
    f.sync(&m).await;
    f.fake.remove(&key("originals/Kept.pdf"));
    f.fake.expire_changes();
    let report = f.sync(&m).await;
    assert!(report.full_listing);
    assert_eq!(report.originals, [DOC]);
    assert_eq!(
        m.original(DOC).unwrap().unwrap().notice,
        Some(OriginalNotice::Deleted)
    );
}

// ---- the store clients ----------------------------------------------------

mod clients {
    use super::*;
    use escurel_storage::RemoteStore;
    use escurel_storage::remote::drive::DriveStore;
    use escurel_storage::remote::drive::mock::{Author, MockDrive};
    use escurel_storage::remote::graph::GraphStore;
    use escurel_storage::remote::graph::mock::MockGraph;

    const PERSON: &str = "6F1D2A00-AAAA-4BBB-8CCC-0000000000E1";
    const BODY: &[u8] = b"%PDF-1.7\n\x00\x01\x02\xff binary";

    async fn started(
        dir: &std::path::Path,
        remote: Arc<dyn RemoteStore>,
        ns: &str,
        service: Option<String>,
    ) -> Mirror {
        let m = Mirror::open(
            &dir.join("tenant"),
            TENANT,
            MirrorScope::new(["customer"]).with_original_kinds(["contract"]),
            remote,
            MirrorOptions {
                identity_namespace: Some(ns.to_owned()),
                service_editor: service,
                ..options()
            },
        )
        .unwrap();
        assert_eq!(m.start().await.unwrap().access, Access::Writable);
        m
    }

    async fn upload(m: &Mirror, gate: &Mutex<()>) -> OriginalWritten {
        m.write_original(
            gate,
            &OriginalUpload {
                page_id: DOC,
                blob_id: &format!("sha256:{}", sha256_hex(BODY)),
                name: "Signed contract",
                content_type: PDF,
                body: Bytes::from_static(BODY),
                principal: None,
            },
        )
        .await
        .unwrap()
    }

    /// Graph: a binary original lands in `originals/` (the folder made on
    /// the way), named with its type's extension; a person's edit and a
    /// deletion are notices.
    #[tokio::test]
    async fn graph_writes_a_binary_original_and_notes_changes_to_it() {
        let dir = tempfile::tempdir().unwrap();
        let graph = MockGraph::start().await;
        let remote: Arc<dyn RemoteStore> =
            Arc::new(GraphStore::new(graph.config(dir.path())).unwrap());
        let gate = Mutex::new(());
        let m = started(dir.path(), remote, "store", None).await;
        m.sync(&NoPages, &gate).await.unwrap();
        let row = upload(&m, &gate).await;
        let path = MockGraph::in_folder("originals/Signed contract.pdf");
        assert_eq!(row.row().remote_path, "originals/Signed contract.pdf");
        assert_eq!(graph.head_body(&path).unwrap(), Bytes::from_static(BODY));
        assert!(matches!(
            upload(&m, &gate).await,
            OriginalWritten::Existing(_)
        ));
        assert_eq!(graph.version_count(&path), 1);
        // Our own write is nobody's change.
        let r = m.sync(&NoPages, &gate).await.unwrap();
        assert!(r.originals.is_empty(), "{r:?}");
        graph.edit(&path, Bytes::from_static(b"%PDF other"), Some(PERSON));
        let r = m.sync(&NoPages, &gate).await.unwrap();
        assert_eq!(r.originals, [DOC], "{r:?}");
        assert_eq!(
            m.original(DOC).unwrap().unwrap().notice,
            Some(OriginalNotice::Changed)
        );
        graph.delete(&path);
        m.sync(&NoPages, &gate).await.unwrap();
        assert_eq!(
            m.original(DOC).unwrap().unwrap().notice,
            Some(OriginalNotice::Deleted)
        );
        assert!(r.filed.is_empty());
    }

    /// Drive: the original is created with its media type in the
    /// `originals` sub-folder; a person's edit and trashing are notices.
    #[tokio::test]
    async fn drive_writes_a_binary_original_with_its_type_and_notes_changes_to_it() {
        let dir = tempfile::tempdir().unwrap();
        let mock = MockDrive::start(dir.path()).await;
        mock.add_member("perm-alice", "alice@example.org");
        let store = DriveStore::open(mock.config()).unwrap();
        let service = store.service_editor().to_owned();
        let remote: Arc<dyn RemoteStore> = Arc::new(store);
        let gate = Mutex::new(());
        let m = started(dir.path(), remote, "drive", Some(service)).await;
        m.sync(&NoPages, &gate).await.unwrap();
        let row = upload(&m, &gate).await;
        assert_eq!(row.row().remote_path, "originals/Signed contract.pdf");
        let id = mock
            .find("originals/Signed contract.pdf")
            .expect("the file");
        assert_eq!(row.row().remote_id, id);
        assert_eq!(mock.mime(&id).as_deref(), Some(PDF));
        assert_eq!(
            mock.revisions(&id).last().unwrap().1,
            Bytes::from_static(BODY)
        );
        assert!(mock.find("originals").is_some(), "the sub-folder");
        let r = m.sync(&NoPages, &gate).await.unwrap();
        assert!(r.originals.is_empty(), "{r:?}");
        mock.edit(
            &id,
            Bytes::from_static(b"%PDF other"),
            Author::Person("perm-alice".to_owned()),
        );
        let r = m.sync(&NoPages, &gate).await.unwrap();
        assert_eq!(r.originals, [DOC], "{r:?}");
        mock.trash(&id);
        m.sync(&NoPages, &gate).await.unwrap();
        assert_eq!(
            m.original(DOC).unwrap().unwrap().notice,
            Some(OriginalNotice::Deleted)
        );
        assert_eq!(mock.revisions(&id).len(), 2, "nothing written back");
    }
}

#[tokio::test]
async fn one_file_is_the_original_of_one_page_only() {
    let f = Fx::new();
    let m = Mirror::open(
        f.dir.path(),
        TENANT,
        MirrorScope::new(["customer"]).with_original_kinds(["contract", "offer"]),
        Arc::clone(&f.fake) as _,
        options(),
    )
    .unwrap();
    assert_eq!(m.start().await.unwrap().access, Access::Writable);
    let offer = "markdown/instances/offer/doc-0123456789ab.md";
    let body = b"%PDF the same bytes";
    f.upload(&m, DOC, "Same", body).await.unwrap();
    // The same bytes and name under another kind: not taken from the first
    // page; the second name.
    let row = f.upload(&m, offer, "Same", body).await.unwrap();
    let short = &sha256_hex(body)[..8];
    assert_eq!(
        row.row().remote_path,
        format!("originals/Same ({short}).pdf")
    );
    assert_ne!(
        row.row().remote_id,
        m.original(DOC).unwrap().unwrap().remote_id
    );
    f.sync(&m).await;
    // A change to the first page's file is that page's notice only.
    f.fake.edit(
        &key("originals/Same.pdf"),
        Bytes::from_static(b"%PDF edited"),
        Some("store:alice"),
    );
    let r = f.sync(&m).await;
    assert_eq!(r.originals, [DOC], "{r:?}");
    assert!(m.original(offer).unwrap().unwrap().notice.is_none());
    f.fake.edit(
        &key(&format!("originals/Same ({short}).pdf")),
        Bytes::from_static(b"%PDF edited too"),
        Some("store:alice"),
    );
    f.fake.expire_changes();
    let r = f.sync(&m).await;
    assert!(r.full_listing);
    assert_eq!(r.originals, [offer], "only the new notice: {r:?}");
}

#[tokio::test]
async fn a_version_the_store_did_not_hash_never_counts_as_the_known_bytes() {
    let f = Fx::new();
    let m = f.started().await;
    f.upload(&m, DOC, "Large", b"%PDF large").await.unwrap();
    f.sync(&m).await;
    const MARKER: &str = "unread:larger-than-limit";
    f.fake.edit_unhashed(
        &key("originals/Large.pdf"),
        Bytes::from_static(b"%PDF replaced once"),
        Some("store:alice"),
        MARKER,
    );
    assert_eq!(f.sync(&m).await.originals, [DOC]);
    assert_eq!(
        m.ack_original(&f.gate, DOC).await.unwrap(),
        Some(OriginalNotice::Changed)
    );
    let row = m.original(DOC).unwrap().unwrap();
    assert_ne!(row.sha256, MARKER, "a marker is never kept as the hash");
    // A full listing of the same version: the marker is not taken as the
    // hash on the known path either.
    f.fake.expire_changes();
    assert!(f.sync(&m).await.originals.is_empty());
    assert_ne!(m.original(DOC).unwrap().unwrap().sha256, MARKER);
    // Replaced again, also unhashed: a notice again.
    f.fake.edit_unhashed(
        &key("originals/Large.pdf"),
        Bytes::from_static(b"%PDF replaced twice"),
        Some("store:alice"),
        MARKER,
    );
    assert_eq!(f.sync(&m).await.originals, [DOC]);
}

/// A hook that stops the first write to reach `step` until `go` is
/// notified, and says so on `reached`; later writes pass.
fn hold_at(
    step: MirrorStep,
    reached: Arc<tokio::sync::Notify>,
    go: Arc<tokio::sync::Notify>,
) -> StepHook {
    let first = Arc::new(std::sync::atomic::AtomicBool::new(true));
    Arc::new(move |s| {
        let (reached, go, first) = (Arc::clone(&reached), Arc::clone(&go), Arc::clone(&first));
        Box::pin(async move {
            if s == step && first.swap(false, std::sync::atomic::Ordering::SeqCst) {
                reached.notify_one();
                go.notified().await;
            }
        })
    })
}

#[tokio::test]
async fn a_file_another_page_recorded_meanwhile_is_not_recorded_twice() {
    let f = Fx::new();
    let scope = MirrorScope::new(["customer"]).with_original_kinds(["contract", "offer"]);
    let (reached, go) = (
        Arc::new(tokio::sync::Notify::new()),
        Arc::new(tokio::sync::Notify::new()),
    );
    let m = Mirror::open(
        f.dir.path(),
        TENANT,
        scope,
        Arc::clone(&f.fake) as _,
        options(),
    )
    .unwrap()
    .with_hook(hold_at(
        MirrorStep::RemoteDone,
        Arc::clone(&reached),
        Arc::clone(&go),
    ));
    assert_eq!(m.start().await.unwrap().access, Access::Writable);
    let offer = "markdown/instances/offer/doc-0123456789ab.md";
    let body = b"%PDF the same bytes";
    // The offer's first attempt fails unclear with nothing written: its
    // entry is watched for a late landing at `originals/Same.pdf`.
    f.fake.push_fault(FakeFault::Unavailable);
    assert!(f.upload(&m, offer, "Same", body).await.is_err());
    // The contract's write creates `originals/Same.pdf` and stops before it
    // is recorded; meanwhile the offer's repeat finds its bytes at the path
    // its journal names and takes the file. The contract, recorded after,
    // must not record the same file.
    let contract = f.upload(&m, DOC, "Same", body);
    let other = async {
        reached.notified().await;
        let taken = f.upload(&m, offer, "Same", body).await;
        go.notify_one();
        taken
    };
    let (contract, taken) = tokio::join!(contract, other);
    let taken = taken.unwrap();
    assert_eq!(taken.row().remote_path, "originals/Same.pdf");
    assert!(
        matches!(contract, Err(MirrorError::Store(StoreError::Changed(_)))),
        "{contract:?}"
    );
    let rows = m.originals().unwrap();
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(m.pending_count().unwrap(), 0);
}

#[tokio::test]
async fn recovery_records_a_finished_write_whose_file_was_edited_since() {
    let f = Fx::new();
    {
        let reached = Arc::new(tokio::sync::Notify::new());
        let m = f
            .started()
            .await
            .with_hook(park_at(MirrorStep::RemoteDone, Arc::clone(&reached)));
        let up = f.upload(&m, DOC, "Edited.pdf", b"%PDF ours");
        tokio::select! {
            out = up => panic!("the write must stop: {out:?}"),
            () = reached.notified() => {}
        }
    }
    // Someone edits the file before the gateway comes back.
    f.fake.edit(
        &key("originals/Edited.pdf"),
        Bytes::from_static(b"%PDF someone's edit"),
        Some("store:alice"),
    );
    let m = f.started().await;
    let summary = m.recover(&NoPages, &f.gate).await.unwrap();
    assert_eq!(summary.finalised, [DOC], "{summary:?}");
    let row = m.original(DOC).unwrap().expect("recorded");
    assert_eq!(
        row.sha256,
        sha256_hex(b"%PDF ours"),
        "at the version we wrote"
    );
    // The edit is a notice at the next full run.
    f.fake.expire_changes();
    assert_eq!(f.sync(&m).await.originals, [DOC]);
    assert_eq!(
        m.original(DOC).unwrap().unwrap().notice,
        Some(OriginalNotice::Changed)
    );
}

#[tokio::test]
async fn acknowledging_reads_the_file_again() {
    let f = Fx::new();
    let m = f.started().await;
    f.upload(&m, DOC, "Kept.pdf", b"%PDF kept").await.unwrap();
    f.sync(&m).await;
    f.fake.edit(
        &key("originals/Kept.pdf"),
        Bytes::from_static(b"%PDF v2"),
        None,
    );
    assert_eq!(f.sync(&m).await.originals, [DOC]);
    // Edited again after the notice: acknowledging takes the newest version.
    let v3 = f.fake.edit(
        &key("originals/Kept.pdf"),
        Bytes::from_static(b"%PDF v3"),
        None,
    );
    assert_eq!(
        m.ack_original(&f.gate, DOC).await.unwrap(),
        Some(OriginalNotice::Changed)
    );
    let row = m.original(DOC).unwrap().unwrap();
    assert_eq!(row.version, v3.version);
    assert!(row.notice.is_none());
    assert!(
        f.sync(&m).await.originals.is_empty(),
        "nothing raised again"
    );
    // Unreachable: the acknowledgement is refused and the notice stays.
    f.fake.remove(&key("originals/Kept.pdf"));
    f.sync(&m).await;
    f.fake.set_reachable(false);
    assert!(matches!(
        m.ack_original(&f.gate, DOC).await,
        Err(MirrorError::Store(StoreError::Unavailable(_)))
    ));
    assert!(m.original(DOC).unwrap().unwrap().notice.is_some());
}

#[test]
fn a_kind_cannot_be_mirrored_and_have_its_originals_written() {
    let f = Fx::new();
    let refused = Mirror::open(
        f.dir.path(),
        TENANT,
        MirrorScope::new(["customer"]).with_original_kinds(["customer"]),
        Arc::clone(&f.fake) as _,
        options(),
    );
    assert!(matches!(refused, Err(MirrorError::StartRefused(_))));
}
