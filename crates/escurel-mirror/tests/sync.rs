//! The sync job, the start check and the folder's ownership, against the
//! fake remote store (and, at the end, both store clients against their
//! local test servers): direct edits found in the store, deletions,
//! renames, ignored files, the problem list and its restore, the store-down
//! breaker, the ownership marker, adopt, take over and detach, and crashes
//! (a dropped future, the process gone) in the middle of a sync run and of
//! the start probe.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use escurel_mirror::{
    Access, Decided, FencedFieldsCodec, FileState, Filed, JournalEntry, JournalKind, MARKER_PATH,
    Mirror, MirrorError, MirrorOptions, MirrorScope, MirrorStep, Operation, StepHook,
    StoreProposal, WorkingCopy, WorkingCopyError, WriteRequest,
};
use escurel_storage::remote::fake::{FakeFault, FakeRemoteStore, HoldPoint};
use escurel_storage::remote::sha256_hex;
use escurel_storage::{FsStore, Key, LaneStore, RemoteStore, SequencedLaneStore, StoreError};
use tokio::sync::Mutex;

const TENANT: &str = "acme";
const PAGE: &str = "markdown/instances/customer/acme.md";
const REMOTE: &str = "customer/acme.md";
const OTHER: &str = "markdown/instances/customer/beta.md";
const OTHER_REMOTE: &str = "customer/beta.md";
const NEW_PAGE: &str = "markdown/instances/customer/new.md";
const NEW_REMOTE: &str = "customer/new.md";

fn key(p: &str) -> Key {
    Key::new(TENANT, p).unwrap()
}

fn page(id: &str, text: &str) -> String {
    format!("---\nkind: instance\nskill: customer\nid: {id}\n---\n# {id}\n{text}\n")
}

/// One store proposal the working copy filed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Proposal {
    id: String,
    page: String,
    content: String,
    notices: Vec<String>,
    editors: Vec<String>,
    complete: bool,
    replaced: Option<String>,
    new_object: bool,
}

/// The working copy: a real `FsStore` lane behind the sequencing guard.
struct Lane {
    store: SequencedLaneStore,
    proposals: std::sync::Mutex<Vec<Proposal>>,
    closed: std::sync::Mutex<Vec<String>>,
    /// While set, filing fails (the draft table is not reachable).
    fail_filing: std::sync::atomic::AtomicBool,
    /// Pages listed but answered as not there (`accepted` is `None`).
    unreadable: std::sync::Mutex<Vec<String>>,
}

impl Lane {
    fn new(dir: &Path) -> Self {
        Self {
            store: SequencedLaneStore::new(
                Arc::new(FsStore::new(dir.to_path_buf())),
                scope().lane_guard(),
            ),
            proposals: std::sync::Mutex::new(Vec::new()),
            closed: std::sync::Mutex::new(Vec::new()),
            fail_filing: std::sync::atomic::AtomicBool::new(false),
            unreadable: std::sync::Mutex::new(Vec::new()),
        }
    }

    fn proposals(&self) -> Vec<Proposal> {
        self.proposals.lock().unwrap().clone()
    }

    async fn read(&self, page: &str) -> Option<String> {
        self.store
            .read(&key(page))
            .await
            .ok()
            .map(|b| String::from_utf8(b.to_vec()).unwrap())
    }
}

#[async_trait]
impl WorkingCopy for Lane {
    async fn apply(
        &self,
        page_id: &str,
        content: &str,
        _principal: Option<&str>,
    ) -> Result<(), WorkingCopyError> {
        self.store
            .write(&key(page_id), Bytes::from(content.to_owned()))
            .await?;
        Ok(())
    }

    async fn decide(&self, _entry: &JournalEntry) -> Result<Decided, WorkingCopyError> {
        Ok(Decided::Recorded)
    }

    async fn draft_open(&self, draft_id: &str) -> Result<bool, WorkingCopyError> {
        Ok(!self.closed.lock().unwrap().iter().any(|d| d == draft_id))
    }

    async fn accepted(&self, page_id: &str) -> Result<Option<String>, WorkingCopyError> {
        if self.unreadable.lock().unwrap().iter().any(|p| p == page_id) {
            return Ok(None);
        }
        Ok(self.read(page_id).await)
    }

    async fn archived(&self, content: &str) -> Result<Option<String>, WorkingCopyError> {
        Ok(content
            .strip_prefix("---\n")
            .map(|rest| format!("---\narchived: true\n{rest}")))
    }

    async fn file_proposal(&self, p: &StoreProposal<'_>) -> Result<Filed, WorkingCopyError> {
        if self.fail_filing.load(std::sync::atomic::Ordering::SeqCst) {
            return Err("the draft table is not reachable".into());
        }
        let mut proposals = self.proposals.lock().unwrap();
        if let Some(open) = p.open
            && let Some(same) = proposals
                .iter()
                .find(|x| x.id == open && x.content == p.content)
        {
            return Ok(Filed::Draft(same.id.clone()));
        }
        if !p.content.starts_with("---\n") {
            return Ok(Filed::Problem("the header cannot be read".to_owned()));
        }
        let id = format!("p{}", proposals.len() + 1);
        if let Some(open) = p.open {
            self.closed.lock().unwrap().push(open.to_owned());
        }
        proposals.push(Proposal {
            id: id.clone(),
            page: p.page_id.to_owned(),
            content: p.content.to_owned(),
            notices: p.notices.to_vec(),
            editors: p.editors.to_vec(),
            complete: p.editors_complete,
            replaced: p.open.map(str::to_owned),
            new_object: p.new_object,
        });
        Ok(Filed::Draft(id))
    }

    async fn withdraw_proposal(
        &self,
        draft_id: &str,
        _reason: &str,
    ) -> Result<(), WorkingCopyError> {
        self.closed.lock().unwrap().push(draft_id.to_owned());
        Ok(())
    }

    async fn mirrored_pages(&self) -> Result<Vec<String>, WorkingCopyError> {
        Ok(self
            .store
            .list(&key("markdown/instances/"))
            .await
            .unwrap_or_default()
            .into_iter()
            .map(|k| k.path().to_owned())
            .collect())
    }
}

fn scope() -> MirrorScope {
    MirrorScope::new(["customer"])
}

fn options(instance: &str) -> MirrorOptions {
    MirrorOptions {
        remote_timeout: Duration::from_secs(5),
        retry_budget: Duration::from_millis(200),
        retry_backoff: Duration::from_millis(20),
        service_editor: Some(FakeRemoteStore::SERVICE_EDITOR.to_owned()),
        instance_id: Some(instance.to_owned()),
        settle: Duration::ZERO,
        owner_recheck: Duration::ZERO,
        ..MirrorOptions::default()
    }
}

struct Fx {
    dir: tempfile::TempDir,
    fake: Arc<FakeRemoteStore>,
    lane: Arc<Lane>,
    gate: Mutex<()>,
}

impl Fx {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let lane = Arc::new(Lane::new(&dir.path().join("lane")));
        Self {
            dir,
            fake: Arc::new(FakeRemoteStore::new()),
            lane,
            gate: Mutex::new(()),
        }
    }

    fn tenant_dir(&self) -> std::path::PathBuf {
        self.dir.path().join("tenant")
    }

    fn open(&self, opts: MirrorOptions) -> Mirror {
        Mirror::open(
            &self.tenant_dir(),
            TENANT,
            scope(),
            Arc::clone(&self.fake) as _,
            opts,
        )
        .unwrap()
    }

    /// A started mirror (an empty folder claimed) with `PAGE` written.
    async fn started(&self) -> Mirror {
        let m = self.open(options("inst-a"));
        let report = m.start().await.unwrap();
        assert_eq!(report.access, Access::Writable, "{report:?}");
        self.write(&m, PAGE, &page("acme", "one")).await.unwrap();
        m
    }

    async fn sync(&self, m: &Mirror) -> escurel_mirror::SyncReport {
        m.sync(self.lane.as_ref(), &self.gate).await.unwrap()
    }

    async fn write(&self, m: &Mirror, page_id: &str, content: &str) -> Result<(), StoreError> {
        let base = self
            .lane
            .read(page_id)
            .await
            .map(|c| sha256_hex(c.as_bytes()));
        let req = WriteRequest {
            page_id,
            content,
            base_sha256: base.as_deref(),
            principal: Some("writer"),
            ..WriteRequest::default()
        };
        self.run(m, &req).await
    }

    async fn run(&self, m: &Mirror, req: &WriteRequest<'_>) -> Result<(), StoreError> {
        let guard = self.gate.lock().await;
        let (_g, out) = m
            .write_sequence(&self.gate, guard, req, self.lane.as_ref())
            .await;
        out.map(|_| ()).map_err(as_store)
    }

    /// Accept store proposal `p` unchanged.
    async fn accept(&self, m: &Mirror, p: &Proposal) -> Result<(), StoreError> {
        let base = self
            .lane
            .read(&p.page)
            .await
            .map(|c| sha256_hex(c.as_bytes()));
        let sha = sha256_hex(p.content.as_bytes());
        let req = WriteRequest {
            page_id: &p.page,
            content: &p.content,
            base_sha256: base.as_deref(),
            operation: Some(Operation::Accept),
            principal: Some("reviewer"),
            draft_id: Some(&p.id),
            draft_sha256: Some(&sha),
            reviewer: Some("reviewer"),
            kind: JournalKind::Adopt,
            ..WriteRequest::default()
        };
        self.run(m, &req).await
    }

    /// Reject store proposal `p`: the accepted page written back.
    async fn reject(&self, m: &Mirror, p: &Proposal) -> Result<(), StoreError> {
        let accepted = self.lane.read(&p.page).await.unwrap();
        let base = sha256_hex(accepted.as_bytes());
        let sha = sha256_hex(p.content.as_bytes());
        let req = WriteRequest {
            page_id: &p.page,
            content: &accepted,
            base_sha256: Some(&base),
            operation: Some(Operation::Reject),
            principal: Some("reviewer"),
            draft_id: Some(&p.id),
            draft_sha256: Some(&sha),
            reviewer: Some("reviewer"),
            kind: JournalKind::Proposal,
            ..WriteRequest::default()
        };
        self.run(m, &req).await
    }

    /// Reject proposal `p` for a new object: its file leaves the folder.
    async fn dismiss(&self, m: &Mirror, p: &Proposal) -> Result<(), StoreError> {
        let sha = sha256_hex(p.content.as_bytes());
        let req = WriteRequest {
            page_id: &p.page,
            content: "",
            base_sha256: None,
            operation: Some(Operation::Reject),
            principal: Some("reviewer"),
            draft_id: Some(&p.id),
            draft_sha256: Some(&sha),
            reviewer: Some("reviewer"),
            reason: Some("not wanted"),
            kind: JournalKind::Dismiss,
            ..WriteRequest::default()
        };
        self.run(m, &req).await
    }

    fn row(&self, m: &Mirror, page_id: &str) -> escurel_mirror::LedgerEntry {
        m.ledger_entry(page_id).unwrap().expect("a ledger row")
    }
}

fn as_store(e: MirrorError) -> StoreError {
    match e {
        MirrorError::Store(e) => e,
        other => StoreError::Io(std::io::Error::other(other.to_string())),
    }
}

fn park_at(step: MirrorStep) -> StepHook {
    Arc::new(move |s| {
        Box::pin(async move {
            if s == step {
                std::future::pending::<()>().await;
            }
        })
    })
}

// ---- direct edits --------------------------------------------------------

#[tokio::test]
async fn a_direct_edit_is_filed_once_it_stood_still_and_editors_accumulate() {
    let f = Fx::new();
    let m = f.open(MirrorOptions {
        settle: Duration::from_millis(300),
        ..options("inst-a")
    });
    m.start().await.unwrap();
    f.write(&m, PAGE, &page("acme", "one")).await.unwrap();
    f.sync(&m).await;

    f.fake.edit(
        &key(REMOTE),
        page("acme", "alice typing"),
        Some("store:alice"),
    );
    let r = f.sync(&m).await;
    assert_eq!(r.observed, [PAGE]);
    assert!(r.filed.is_empty(), "still being typed: {r:?}");
    assert_eq!(f.row(&m, PAGE).state, FileState::Edited, "locked at once");
    f.fake
        .edit(&key(REMOTE), page("acme", "bob too"), Some("store:bob"));
    f.sync(&m).await;
    assert!(f.lane.proposals().is_empty(), "still being typed");
    tokio::time::sleep(Duration::from_millis(350)).await;
    let r = f.sync(&m).await;
    assert_eq!(r.filed, ["p1"], "{r:?}");
    let p = f.lane.proposals()[0].clone();
    assert_eq!(p.content, page("acme", "bob too"));
    assert_eq!(p.editors, ["store:alice", "store:bob"]);
    assert!(p.complete);
    assert_eq!(f.row(&m, PAGE).open_proposal.as_deref(), Some("p1"));
    // Nothing new: the next run files nothing again.
    assert!(f.sync(&m).await.filed.is_empty());

    // Accepting it unchanged takes it over without a remote write.
    let writes = f.fake.write_calls();
    f.accept(&m, &p).await.unwrap();
    assert_eq!(f.fake.write_calls(), writes);
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("acme", "bob too"));
    assert_eq!(f.row(&m, PAGE).state, FileState::InStep);
}

/// A write that runs into an edit the sync job noted but did not file yet
/// files it at once: the writer gets something to decide.
#[tokio::test]
async fn a_write_that_meets_a_settling_edit_files_it_at_once() {
    let f = Fx::new();
    let m = f.open(MirrorOptions {
        settle: Duration::from_secs(3600),
        ..options("inst-a")
    });
    m.start().await.unwrap();
    f.write(&m, PAGE, &page("acme", "one")).await.unwrap();
    f.sync(&m).await;
    f.fake
        .edit(&key(REMOTE), page("acme", "alice"), Some("store:alice"));
    assert!(f.sync(&m).await.filed.is_empty());
    let refused = f.write(&m, PAGE, &page("acme", "mine")).await;
    assert!(
        matches!(refused, Err(StoreError::Changed(_))),
        "{refused:?}"
    );
    assert_eq!(f.lane.proposals().len(), 1);
    assert_eq!(f.row(&m, PAGE).open_proposal.as_deref(), Some("p1"));
}

#[tokio::test]
async fn a_version_with_the_same_bytes_or_the_accepted_page_only_moves_the_write_base() {
    let f = Fx::new();
    let m = f.started().await;
    f.sync(&m).await;
    let before = f.row(&m, PAGE);
    // A metadata edit: a new version with the very same bytes.
    let meta = f
        .fake
        .edit(&key(REMOTE), page("acme", "one"), Some("store:alice"));
    let r = f.sync(&m).await;
    assert_eq!(r.in_step, [PAGE]);
    assert!(r.filed.is_empty() && r.observed.is_empty());
    let row = f.row(&m, PAGE);
    assert_eq!(row.state, FileState::InStep);
    assert_eq!(row.write_base, meta.version);
    assert_eq!(row.accepted_version, before.accepted_version);
    // An edit undone before anyone decided it: nothing to decide either.
    f.fake
        .edit(&key(REMOTE), page("acme", "oops"), Some("store:alice"));
    let undo = f
        .fake
        .edit(&key(REMOTE), page("acme", "one"), Some("store:alice"));
    let r = f.sync(&m).await;
    assert!(r.filed.is_empty(), "{r:?}");
    assert_eq!(f.row(&m, PAGE).write_base, undo.version);
    assert!(f.lane.proposals().is_empty());
    // The next write expects the moved write base and lands.
    f.write(&m, PAGE, &page("acme", "two")).await.unwrap();
}

#[tokio::test]
async fn a_metadata_version_met_by_a_write_is_no_edit() {
    let f = Fx::new();
    let m = f.started().await;
    f.fake
        .edit(&key(REMOTE), page("acme", "one"), Some("store:alice"));
    // The write is refused (the head moved), but nothing is locked: the
    // retry, based on the same page, lands.
    let first = f.write(&m, PAGE, &page("acme", "two")).await;
    assert!(matches!(first, Err(StoreError::Changed(_))), "{first:?}");
    assert_eq!(f.row(&m, PAGE).state, FileState::InStep);
    assert!(f.lane.proposals().is_empty());
    f.write(&m, PAGE, &page("acme", "two")).await.unwrap();
}

#[tokio::test]
async fn an_unreadable_version_is_a_problem_until_the_accepted_version_is_restored() {
    let f = Fx::new();
    let m = f.started().await;
    f.sync(&m).await;
    f.fake.edit(
        &key(REMOTE),
        Bytes::from_static(&[0xff, 0xfe, 0x00]),
        Some("store:alice"),
    );
    let r = f.sync(&m).await;
    assert_eq!(r.problems.len(), 1, "{r:?}");
    let row = f.row(&m, PAGE);
    assert_eq!(row.state, FileState::Problem);
    assert!(row.problem.as_deref().unwrap().contains("UTF-8"));
    let status = m.status().unwrap();
    assert_eq!(status.problems.len(), 1);
    // A header that cannot be read: a problem too (the working copy says so).
    f.fake
        .edit(&key(REMOTE), "no header at all\n", Some("store:alice"));
    f.sync(&m).await;
    let row = f.row(&m, PAGE);
    assert_eq!(row.state, FileState::Problem, "{row:?}");
    assert_eq!(row.problem.as_deref(), Some("the header cannot be read"));
    assert!(
        f.write(&m, PAGE, &page("acme", "x")).await.is_err(),
        "locked"
    );

    let accepted = f.lane.read(PAGE).await.unwrap();
    let guard = f.gate.lock().await;
    let (_g, out) = m
        .restore(&f.gate, guard, PAGE, &accepted, Some("op"), f.lane.as_ref())
        .await;
    drop(_g);
    out.unwrap();
    assert_eq!(
        f.fake.head_body(&key(REMOTE)).unwrap(),
        Bytes::from(accepted)
    );
    assert_eq!(f.row(&m, PAGE).state, FileState::InStep);
    f.write(&m, PAGE, &page("acme", "two")).await.unwrap();
}

// ---- deletions, moves, renames -------------------------------------------

#[tokio::test]
async fn a_deleted_file_becomes_an_archive_proposal_accepting_writes_nothing() {
    let f = Fx::new();
    let m = f.started().await;
    f.sync(&m).await;
    assert!(f.fake.remove(&key(REMOTE)));
    let r = f.sync(&m).await;
    assert_eq!(r.missing, [PAGE], "{r:?}");
    let p = f.lane.proposals()[0].clone();
    assert!(p.content.contains("archived: true"), "{}", p.content);
    assert!(!p.complete, "nobody is known to have deleted it");
    assert!(p.notices[0].contains("deleted"));
    assert_eq!(f.row(&m, PAGE).state, FileState::Missing);

    let writes = f.fake.write_calls();
    f.accept(&m, &p).await.unwrap();
    assert_eq!(f.fake.write_calls(), writes, "no remote write");
    assert!(f.lane.read(PAGE).await.unwrap().contains("archived: true"));
    assert!(
        m.ledger_entry(PAGE).unwrap().is_none(),
        "the store holds nothing of it"
    );
}

#[tokio::test]
async fn a_file_moved_out_becomes_an_archive_proposal_and_rejecting_writes_it_back() {
    let f = Fx::new();
    let m = f.started().await;
    f.sync(&m).await;
    let old_id = f.row(&m, PAGE).remote_id;
    assert!(f.fake.move_out(&key(REMOTE)));
    let r = f.sync(&m).await;
    assert_eq!(r.missing, [PAGE]);
    let p = f.lane.proposals()[0].clone();
    f.reject(&m, &p).await.unwrap();
    // A new file at the page's path, with the accepted page.
    let row = f.row(&m, PAGE);
    assert_eq!(row.state, FileState::InStep);
    assert_ne!(row.remote_id, old_id, "a new file");
    assert_eq!(
        f.fake.head_body(&key(REMOTE)).unwrap(),
        Bytes::from(page("acme", "one"))
    );
}

#[tokio::test]
async fn a_file_renamed_inside_the_folder_is_the_same_page_and_its_name_is_put_back() {
    let f = Fx::new();
    let m = f.started().await;
    f.sync(&m).await;
    let id = f.row(&m, PAGE).remote_id;
    assert!(
        f.fake
            .rename_direct(&key(REMOTE), "customer/Acme (renamed).md")
    );
    let r = f.sync(&m).await;
    assert_eq!(r.renamed, [PAGE], "{r:?}");
    assert!(r.missing.is_empty());
    assert!(r.notices.iter().any(|n| n.contains("put back")));
    assert_eq!(f.fake.paths(), [REMOTE.to_owned(), MARKER_PATH.to_owned()]);
    assert_eq!(f.row(&m, PAGE).remote_id, id);
    f.write(&m, PAGE, &page("acme", "two")).await.unwrap();
}

#[tokio::test]
async fn many_files_gone_at_once_pause_the_sync_instead_of_filing() {
    let f = Fx::new();
    let m = f.open(MirrorOptions {
        mass_deletion_min: 3,
        ..options("inst-a")
    });
    m.start().await.unwrap();
    for i in 0..6 {
        let id = format!("c{i}");
        f.write(
            &m,
            &format!("markdown/instances/customer/{id}.md"),
            &page(&id, "x"),
        )
        .await
        .unwrap();
    }
    f.sync(&m).await;
    for i in 0..3 {
        f.fake.remove(&key(&format!("customer/c{i}.md")));
    }
    let r = f.sync(&m).await;
    assert!(r.paused.is_some(), "{r:?}");
    assert!(f.lane.proposals().is_empty(), "nothing filed");
    assert!(m.status().unwrap().paused.is_some());
    assert!(f.sync(&m).await.paused.is_some(), "stays paused");
    assert_eq!(m.resume(false).unwrap(), (true, false));
    let r = f.sync(&m).await;
    // Resumed with the same unusual share: it pauses again.
    assert!(r.paused.is_some());
    // The operator accepts the deletions: the next run files them, once.
    m.resume(true).unwrap();
    let r = f.sync(&m).await;
    assert!(r.paused.is_none(), "{r:?}");
    assert_eq!(r.missing.len(), 3, "{r:?}");
    assert_eq!(f.lane.proposals().len(), 3);
}

#[tokio::test]
async fn a_small_folder_emptied_completely_pauses_too() {
    let f = Fx::new();
    let m = f.started().await;
    f.write(&m, OTHER, &page("beta", "b")).await.unwrap();
    f.sync(&m).await;
    f.fake.remove(&key(REMOTE));
    f.fake.remove(&key(OTHER_REMOTE));
    assert!(f.sync(&m).await.paused.is_some());
    assert!(f.lane.proposals().is_empty());
}

#[tokio::test]
async fn revoked_folder_access_makes_the_store_unavailable_not_empty() {
    let f = Fx::new();
    let m = f.started().await;
    f.write(&m, OTHER, &page("beta", "b")).await.unwrap();
    f.sync(&m).await;
    f.fake.revoke_access(true);
    let r = f.sync(&m).await;
    assert!(r.missing.is_empty() && r.paused.is_none(), "{r:?}");
    assert!(f.lane.proposals().is_empty(), "no archive proposals");
    let status = m.status().unwrap();
    assert_eq!(status.access, "unavailable", "{status:?}");
    assert!(status.reason.unwrap().contains("access revoked"));
    assert!(f.write(&m, PAGE, &page("acme", "two")).await.is_err());
    f.fake.revoke_access(false);
    f.sync(&m).await;
    assert_eq!(m.access(), Access::Writable);
    f.write(&m, PAGE, &page("acme", "two")).await.unwrap();
}

// ---- files that are not pages --------------------------------------------

#[tokio::test]
async fn other_files_are_ignored_and_counted_and_foreign_pages_are_problems() {
    let f = Fx::new();
    let m = f.started().await;
    f.sync(&m).await;
    f.fake.create_native(&key("customer/Notes"), "document");
    f.fake
        .edit(&key("customer/logo.png"), "png", Some("store:alice"));
    f.fake
        .edit(&key("supplier/s1.md"), page("s1", "x"), Some("store:alice"));
    f.fake
        .edit(&key("originals/contract.pdf"), "pdf", Some("store:alice"));
    f.fake.edit(
        &key("customer/new.md"),
        page("new", "x"),
        Some("store:alice"),
    );
    let r = f.sync(&m).await;
    assert_eq!(r.ignored.native, 1, "{r:?}");
    assert_eq!(r.ignored.other_types, 1);
    assert_eq!(r.ignored.unlisted, 1);
    assert_eq!(r.ignored.originals, 1);
    assert!(
        r.notices
            .iter()
            .any(|n| n.contains("original file changed"))
    );
    assert_eq!(r.problems.len(), 1, "{:?}", r.problems);
    // The new file at a page path is a proposal for a new object.
    assert_eq!(r.new_objects, [NEW_PAGE], "{r:?}");
    assert_eq!(f.lane.proposals().len(), 1);
    let status = m.status().unwrap();
    assert_eq!(status.ignored.native, 1);
    assert_eq!(status.folder_problems.len(), 1);
}

#[tokio::test]
async fn an_expired_token_lists_the_folder_in_full() {
    let f = Fx::new();
    let m = f.started().await;
    assert!(f.sync(&m).await.full_listing, "the first run lists");
    f.fake
        .edit(&key(REMOTE), page("acme", "edited"), Some("store:alice"));
    f.fake.expire_changes();
    let r = f.sync(&m).await;
    assert!(r.full_listing);
    assert_eq!(r.observed, [PAGE]);
    assert!(!f.sync(&m).await.full_listing, "the feed again");
}

// ---- the breaker -----------------------------------------------------------

#[tokio::test]
async fn a_store_that_is_down_refuses_every_change_at_once_until_a_sync_reaches_it() {
    let f = Fx::new();
    let m = f.started().await;
    f.fake.set_reachable(false);
    for _ in 0..3 {
        let r = f.write(&m, PAGE, &page("acme", "two")).await;
        assert!(matches!(r, Err(StoreError::Unavailable(_))), "{r:?}");
    }
    assert!(matches!(m.access(), Access::Unavailable { .. }));
    let calls = f.fake.write_calls();
    let r = f.write(&m, PAGE, &page("acme", "two")).await;
    assert!(matches!(r, Err(StoreError::Unavailable(_))), "{r:?}");
    assert_eq!(f.fake.write_calls(), calls, "refused before the store");
    assert!(!m.status().unwrap().reachable);
    // The working copy still reads.
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("acme", "one"));
    // A sync run while it is down changes nothing.
    let r = f.sync(&m).await;
    assert!(r.notices.iter().any(|n| n.contains("unavailable")), "{r:?}");
    f.fake.set_reachable(true);
    f.sync(&m).await;
    assert_eq!(m.access(), Access::Writable);
    f.write(&m, PAGE, &page("acme", "two")).await.unwrap();
}

// ---- a version that slipped in (point 1) -----------------------------------

#[tokio::test]
async fn a_version_that_slipped_in_is_saved_and_filed_as_a_direct_edit() {
    let f = Fx::new();
    let m = f.started().await;
    f.fake
        .slip_next(page("acme", "alice slipped in"), Some("store:alice"));
    f.write(&m, PAGE, &page("acme", "two")).await.unwrap();
    // Ours is accepted; the slipped version is a proposal nobody saw.
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("acme", "two"));
    let row = f.row(&m, PAGE);
    assert_eq!(row.state, FileState::Edited);
    let p = f.lane.proposals()[0].clone();
    assert_eq!(p.content, page("acme", "alice slipped in"));
    assert_eq!(p.editors, ["store:alice"]);
    // The client stopped writing; the status says so, and resume clears it.
    assert!(m.status().unwrap().halted.is_some());
    let refused = f.accept(&m, &p).await;
    assert!(
        matches!(refused, Err(StoreError::Unavailable(_))),
        "{refused:?}"
    );
    assert_eq!(m.resume(false).unwrap(), (false, true));
    // Accepting it writes its bytes over ours (the store holds ours).
    let p = f.lane.proposals().last().unwrap().clone();
    f.accept(&m, &p).await.unwrap();
    assert_eq!(
        f.fake.head_body(&key(REMOTE)).unwrap(),
        Bytes::from(page("acme", "alice slipped in"))
    );
    assert_eq!(f.row(&m, PAGE).state, FileState::InStep);
}

#[tokio::test]
async fn the_sync_job_finds_a_version_that_slipped_in_unnoticed() {
    let f = Fx::new();
    let m = f.started().await;
    f.sync(&m).await;
    // A store that did not honour the precondition and whose client did
    // not see it: someone's version lies between our base and our write.
    f.fake
        .edit(&key(REMOTE), page("acme", "alice"), Some("store:alice"));
    f.fake.ignore_preconditions(true);
    let base = f.lane.read(PAGE).await.map(|c| sha256_hex(c.as_bytes()));
    // The ledger still expects the version before alice's.
    let two = page("acme", "two");
    let req = WriteRequest {
        page_id: PAGE,
        content: &two,
        base_sha256: base.as_deref(),
        ..WriteRequest::default()
    };
    f.run(&m, &req).await.unwrap();
    f.fake.ignore_preconditions(false);
    let r = f.sync(&m).await;
    assert_eq!(r.observed, [PAGE], "{r:?}");
    assert!(f.fake.halted().is_some(), "writes stop");
    let p = f.lane.proposals()[0].clone();
    assert_eq!(p.content, page("acme", "alice"));
}

// ---- start check and ownership --------------------------------------------

#[tokio::test]
async fn the_start_check_claims_an_empty_folder_and_probes_it() {
    let f = Fx::new();
    let m = f.open(options("inst-a"));
    let r = m.start().await.unwrap();
    assert_eq!(r.access, Access::Writable);
    assert!(m.claimed());
    assert_eq!(f.fake.paths(), [MARKER_PATH], "the probe cleaned up");
    let s = m.status().unwrap();
    assert_eq!(s.generation, Some(1));
    // A restart claims it again (same instance).
    drop(m);
    let m = f.open(options("inst-a"));
    assert_eq!(m.start().await.unwrap().access, Access::Writable);
}

#[tokio::test]
async fn wrong_credentials_a_different_target_or_ignored_preconditions_stop_the_start() {
    let f = Fx::new();
    let m = f.open(options("inst-a"));
    f.fake.refuse_writes(true);
    assert!(matches!(m.start().await, Err(MirrorError::StartRefused(_))));
    f.fake.refuse_writes(false);
    m.start().await.unwrap();
    drop(m);
    f.fake.set_target("fake:another-folder");
    let m = f.open(options("inst-a"));
    let r = m.start().await;
    assert!(
        matches!(&r, Err(MirrorError::StartRefused(why)) if why.contains("ledger was written for")),
        "{r:?}"
    );
    f.fake.set_target("fake");
    f.fake.ignore_preconditions(true);
    let r = m.start().await;
    assert!(
        matches!(&r, Err(MirrorError::StartRefused(why)) if why.contains("old version")),
        "{r:?}"
    );
}

#[tokio::test]
async fn an_unreachable_store_starts_read_only_with_a_ledger_and_not_at_all_without() {
    let f = Fx::new();
    f.fake.set_reachable(false);
    let m = f.open(options("inst-a"));
    assert!(matches!(m.start().await, Err(MirrorError::StartRefused(_))));
    f.fake.set_reachable(true);
    let m = f.started().await;
    drop(m);
    f.fake.set_reachable(false);
    let m = f.open(options("inst-a"));
    let r = m.start().await.unwrap();
    assert!(
        matches!(r.access, Access::Unavailable { claimed: false, .. }),
        "{r:?}"
    );
    assert!(f.write(&m, PAGE, &page("acme", "two")).await.is_err());
    f.fake.set_reachable(true);
    // The sync job runs the whole start check once the store answers.
    f.sync(&m).await;
    assert_eq!(m.access(), Access::Writable);
    f.write(&m, PAGE, &page("acme", "two")).await.unwrap();
}

#[tokio::test]
async fn a_restored_copy_finds_a_foreign_owner_and_cannot_write_until_it_takes_over() {
    let f = Fx::new();
    let original = f.started().await;
    // The restored copy: the same ledger (a backup), another instance id.
    let copy_dir = f.dir.path().join("restored");
    copy_dir_all(&f.tenant_dir(), &copy_dir);
    let copy = Mirror::open(
        &copy_dir,
        TENANT,
        scope(),
        Arc::clone(&f.fake) as _,
        options("inst-b"),
    )
    .unwrap();
    let r = copy.start().await.unwrap();
    assert!(matches!(r.access, Access::NotOwner(_)), "{r:?}");
    let refused = f.write(&copy, PAGE, &page("acme", "from the copy")).await;
    assert!(
        matches!(refused, Err(StoreError::Unavailable(_))),
        "{refused:?}"
    );
    // The original goes on.
    f.write(&original, PAGE, &page("acme", "two"))
        .await
        .unwrap();

    // The copy takes over: the original's next write is refused.
    let r = copy.take_over().await.unwrap();
    assert_eq!(r.access, Access::Writable);
    assert_eq!(copy.status().unwrap().generation, Some(2));
    let refused = f.write(&original, PAGE, &page("acme", "three")).await;
    assert!(
        matches!(refused, Err(StoreError::Unavailable(_))),
        "{refused:?}"
    );
    assert!(matches!(original.access(), Access::NotOwner(_)));
    assert!(
        f.sync(&original)
            .await
            .notices
            .iter()
            .any(|n| n.contains("not synced"))
    );
}

#[tokio::test]
async fn a_folder_with_files_is_adopted_only_on_request() {
    // The working copy holds two pages; the folder holds one of them as is,
    // the other edited, and a page the working copy does not have.
    let fresh = Fx::new();
    let acme = page("acme", "one");
    fresh
        .fake
        .edit(&key(REMOTE), acme.clone(), Some("store:alice"));
    fresh.fake.edit(
        &key(OTHER_REMOTE),
        page("beta", "edited there"),
        Some("store:alice"),
    );
    fresh.fake.edit(
        &key("customer/gamma.md"),
        page("gamma", "x"),
        Some("store:alice"),
    );
    for (p, c) in [(PAGE, acme.clone()), (OTHER, page("beta", "b"))] {
        escurel_storage::sequenced::sequenced(p, fresh.lane.apply(p, &c, None))
            .await
            .unwrap();
    }
    let m = fresh.open(options("inst-a"));
    let r = m.start().await.unwrap();
    assert!(matches!(r.access, Access::Unclaimed(_)), "{r:?}");
    assert!(fresh.write(&m, PAGE, &page("acme", "x")).await.is_err());
    let report = m.adopt(fresh.lane.as_ref(), &fresh.gate).await.unwrap();
    assert_eq!(report.in_step, [PAGE]);
    assert_eq!(report.observed, [OTHER]);
    assert_eq!(report.problems.len(), 1, "{report:?}");
    assert_eq!(
        fresh.lane.proposals()[0].content,
        page("beta", "edited there")
    );
    assert_eq!(m.access(), Access::Writable);
    fresh.write(&m, PAGE, &page("acme", "two")).await.unwrap();
    // Adopting twice is refused.
    assert!(m.adopt(fresh.lane.as_ref(), &fresh.gate).await.is_err());
}

#[tokio::test]
async fn detach_needs_everything_decided_then_releases_the_folder() {
    let f = Fx::new();
    let m = f.started().await;
    f.sync(&m).await;
    f.fake
        .edit(&key(REMOTE), page("acme", "edited"), Some("store:alice"));
    f.sync(&m).await;
    assert!(matches!(
        m.detach(&f.gate).await,
        Err(MirrorError::StartRefused(_))
    ));
    let p = f.lane.proposals()[0].clone();
    f.reject(&m, &p).await.unwrap();
    m.detach(&f.gate).await.unwrap();
    assert_eq!(m.access(), Access::Detached);
    assert!(!f.fake.paths().contains(&MARKER_PATH.to_owned()));
    assert!(m.ledger().unwrap().is_empty());
    assert!(f.write(&m, PAGE, &page("acme", "x")).await.is_err());
}

/// Two processes with the same instance id (a copy restored together with
/// its instance file): the later claim wins, the earlier one stops writing.
#[tokio::test]
async fn two_processes_with_one_instance_id_are_never_both_owners() {
    let f = Fx::new();
    let first = f.started().await;
    let copy_dir = f.dir.path().join("restored");
    copy_dir_all(&f.tenant_dir(), &copy_dir);
    let second = Mirror::open(
        &copy_dir,
        TENANT,
        scope(),
        Arc::clone(&f.fake) as _,
        options("inst-a"),
    )
    .unwrap();
    assert_eq!(second.start().await.unwrap().access, Access::Writable);
    let refused = f.write(&first, PAGE, &page("acme", "from the first")).await;
    assert!(
        matches!(refused, Err(StoreError::Unavailable(_))),
        "{refused:?}"
    );
    assert!(matches!(first.access(), Access::NotOwner(_)));
}

/// A supersede whose filing failed is filed again: the newest edit is never
/// left unfiled behind an older open proposal.
#[tokio::test]
async fn a_failed_supersede_is_filed_again_by_the_next_run() {
    let f = Fx::new();
    let m = f.started().await;
    f.sync(&m).await;
    f.fake.edit(
        &key(REMOTE),
        page("acme", "first edit"),
        Some("store:alice"),
    );
    f.sync(&m).await;
    assert_eq!(f.lane.proposals().len(), 1);
    f.fake.edit(
        &key(REMOTE),
        page("acme", "second edit"),
        Some("store:alice"),
    );
    f.lane
        .fail_filing
        .store(true, std::sync::atomic::Ordering::SeqCst);
    f.sync(&m).await;
    assert_eq!(f.lane.proposals().len(), 1, "not filed");
    // The older proposal no longer matches what the store holds.
    let old = f.lane.proposals()[0].clone();
    assert!(f.accept(&m, &old).await.is_err());
    f.lane
        .fail_filing
        .store(false, std::sync::atomic::Ordering::SeqCst);
    let r = f.sync(&m).await;
    assert_eq!(r.filed, ["p2"], "{r:?}");
    let p = f.lane.proposals()[1].clone();
    assert_eq!(p.content, page("acme", "second edit"));
    assert_eq!(p.replaced.as_deref(), Some("p1"));
    f.accept(&m, &p).await.unwrap();
}

/// Writes stopped after a slipped version stay stopped across a restart
/// until an operator resumes them.
#[tokio::test]
async fn a_halt_survives_a_restart_until_resumed() {
    let f = Fx::new();
    {
        let m = f.started().await;
        f.fake
            .slip_next(page("acme", "slipped"), Some("store:alice"));
        f.write(&m, PAGE, &page("acme", "two")).await.unwrap();
    }
    // A new process with a fresh client (the halt was in memory only).
    f.fake.clear_halt();
    let m = f.open(options("inst-a"));
    let r = m.start().await.unwrap();
    assert!(
        r.notices.iter().any(|n| n.contains("stay stopped")),
        "{r:?}"
    );
    assert!(m.status().unwrap().halted.is_some());
    let p = f.lane.proposals()[0].clone();
    let refused = f.accept(&m, &p).await;
    assert!(
        matches!(refused, Err(StoreError::Unavailable(_))),
        "{refused:?}"
    );
    assert!(m.resume(false).unwrap().1);
    f.accept(&m, &p).await.unwrap();
}

/// An adoption stopped part-way leaves the mirror unclaimed; running it
/// again finishes it.
#[tokio::test]
async fn an_adoption_stopped_part_way_is_finished_by_running_it_again() {
    let f = Fx::new();
    let acme = page("acme", "one");
    f.fake.edit(&key(REMOTE), acme.clone(), Some("store:alice"));
    escurel_storage::sequenced::sequenced(PAGE, f.lane.apply(PAGE, &acme, None))
        .await
        .unwrap();
    {
        let m = f
            .open(options("inst-a"))
            .with_hook(park_at(MirrorStep::ProbeCreated));
        assert!(matches!(
            m.start().await.unwrap().access,
            Access::Unclaimed(_)
        ));
        let adopt = m.adopt(f.lane.as_ref(), &f.gate);
        assert!(
            tokio::time::timeout(Duration::from_millis(300), adopt)
                .await
                .is_err()
        );
    }
    let m = f.open(options("inst-a"));
    let r = m.start().await.unwrap();
    assert!(matches!(r.access, Access::Unclaimed(_)), "{r:?}");
    let report = m.adopt(f.lane.as_ref(), &f.gate).await.unwrap();
    assert_eq!(report.in_step, [PAGE]);
    assert_eq!(m.access(), Access::Writable);
    f.write(&m, PAGE, &page("acme", "two")).await.unwrap();
}

// ---- crashes ---------------------------------------------------------------

/// A process killed after the sync job saved a version, or after it noted it
/// in the ledger: the next process files it exactly once.
#[tokio::test]
async fn a_sync_run_killed_mid_way_files_the_edit_exactly_once_after_a_restart() {
    for step in [MirrorStep::SyncObserved, MirrorStep::SyncNoted] {
        let f = Fx::new();
        {
            let m = f.started().await;
            f.sync(&m).await;
        }
        f.fake
            .edit(&key(REMOTE), page("acme", "edited"), Some("store:alice"));
        {
            let m = f.open(options("inst-a")).with_hook(park_at(step));
            m.start().await.unwrap();
            let run = m.sync(f.lane.as_ref(), &f.gate);
            assert!(
                tokio::time::timeout(Duration::from_millis(300), run)
                    .await
                    .is_err(),
                "{step:?}: the run must stop there"
            );
        }
        let m = f.open(options("inst-a"));
        m.start().await.unwrap();
        m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
        f.sync(&m).await;
        f.sync(&m).await;
        let filed = f.lane.proposals();
        assert_eq!(filed.len(), 1, "{step:?}: {filed:?}");
        assert_eq!(filed[0].content, page("acme", "edited"));
        assert_eq!(f.row(&m, PAGE).open_proposal.as_deref(), Some("p1"));
    }
}

/// A process killed after it claimed the marker, or in the middle of the
/// probe: the next start claims again and removes the probe's leftovers.
#[tokio::test]
async fn a_start_killed_mid_probe_leaves_nothing_the_next_start_cannot_handle() {
    for step in [MirrorStep::MarkerClaimed, MirrorStep::ProbeCreated] {
        let f = Fx::new();
        {
            let m = f.open(options("inst-a")).with_hook(park_at(step));
            let start = m.start();
            assert!(
                tokio::time::timeout(Duration::from_millis(300), start)
                    .await
                    .is_err(),
                "{step:?}"
            );
        }
        let m = f.open(options("inst-a"));
        let r = m.start().await.unwrap();
        assert_eq!(r.access, Access::Writable, "{step:?}: {r:?}");
        assert_eq!(f.fake.paths(), [MARKER_PATH], "{step:?}");
        if step == MirrorStep::ProbeCreated {
            assert!(
                r.notices.iter().any(|n| n.contains("earlier start")),
                "{r:?}"
            );
        }
        f.write(&m, PAGE, &page("acme", "one")).await.unwrap();
    }
}

// ---- the first copy into an empty folder ------------------------------------

impl Fx {
    /// Put `content` into the working copy as if it had always been there.
    async fn hold(&self, page_id: &str, content: &str) {
        escurel_storage::sequenced::sequenced(page_id, self.lane.apply(page_id, content, None))
            .await
            .unwrap();
    }

    async fn seed(&self, m: &Mirror) -> escurel_mirror::SeedReport {
        m.seed(self.lane.as_ref(), &self.gate).await.unwrap()
    }

    /// Take `page_id` out of the working copy.
    async fn unhold(&self, page_id: &str) {
        escurel_storage::sequenced::sequenced(page_id, self.lane.store.delete(&key(page_id)))
            .await
            .unwrap();
    }
}

/// Put `content` into `lane` as if it had always been there.
async fn hold_in(lane: &Lane, page_id: &str, content: &str) {
    escurel_storage::sequenced::sequenced(page_id, lane.apply(page_id, content, None))
        .await
        .unwrap();
}

/// A first start with an empty folder and pages in the working copy: the
/// folder is claimed, every change is refused while the pages are copied,
/// then each page is in step and writes go on.
#[tokio::test]
async fn a_first_start_copies_the_working_copy_into_an_empty_folder() {
    let f = Fx::new();
    let acme = page("acme", "one");
    let beta = page("beta", "two");
    f.hold(PAGE, &acme).await;
    f.hold(OTHER, &beta).await;
    let m = f.open(options("inst-a"));
    let r = m.start_with_working_copy(f.lane.as_ref()).await.unwrap();
    assert!(
        matches!(
            &r.access,
            Access::Seeding {
                done: 0,
                total: 2,
                stopped: None
            }
        ),
        "{r:?}"
    );
    assert!(m.claimed());
    let s = m.status().unwrap();
    let seeding = s.seeding.expect("seeding in the status");
    assert_eq!((seeding.done, seeding.total), (0, 2));
    // Every change is refused while the copy runs.
    let refused = f.write(&m, PAGE, &page("acme", "too early")).await;
    assert!(
        matches!(refused, Err(StoreError::Unavailable(_))),
        "{refused:?}"
    );

    let report = f.seed(&m).await;
    assert!(report.finished, "{report:?}");
    assert_eq!(report.copied, [PAGE, OTHER]);
    assert_eq!(m.access(), Access::Writable);
    assert!(m.status().unwrap().seeding.is_none());
    assert_eq!(f.fake.paths(), [REMOTE, OTHER_REMOTE, MARKER_PATH]);
    assert_eq!(f.fake.head_body(&key(REMOTE)).unwrap(), acme.as_bytes());
    for (p, content) in [(PAGE, &acme), (OTHER, &beta)] {
        let row = f.row(&m, p);
        assert_eq!(row.state, FileState::InStep);
        assert_eq!(row.accepted_sha256, sha256_hex(content.as_bytes()));
        assert_eq!(row.accepted_version, row.write_base);
    }
    // The next sync run lists the folder and finds everything in step.
    let r = f.sync(&m).await;
    assert!(
        r.full_listing && r.filed.is_empty() && r.problems.is_empty(),
        "{r:?}"
    );
    f.write(&m, PAGE, &page("acme", "two")).await.unwrap();
    // A second copy has nothing to do.
    assert!(f.seed(&m).await.finished);
}

/// The copy killed after it created a file, or with the store's reply to a
/// create lost: the next process finds the file at its path, records it
/// because its bytes are the page's, and copies the rest.
#[tokio::test]
async fn a_copy_killed_after_a_create_records_the_file_on_resume() {
    let f = Fx::new();
    f.hold(PAGE, &page("acme", "one")).await;
    f.hold(OTHER, &page("beta", "two")).await;
    {
        let m = f
            .open(options("inst-a"))
            .with_hook(park_at(MirrorStep::SeedCreated));
        m.start_with_working_copy(f.lane.as_ref()).await.unwrap();
        let seed = m.seed(f.lane.as_ref(), &f.gate);
        assert!(
            tokio::time::timeout(Duration::from_millis(300), seed)
                .await
                .is_err()
        );
    }
    assert_eq!(
        f.fake.paths(),
        [REMOTE, MARKER_PATH],
        "created, not recorded"
    );
    let m = f.open(options("inst-a"));
    // A restart (also one that is not told about the working copy) keeps
    // the copy unfinished.
    let r = m.start().await.unwrap();
    assert!(matches!(r.access, Access::Seeding { .. }), "{r:?}");
    assert_eq!(r.access.as_str(), "seeding");
    assert!(m.ledger_entry(PAGE).unwrap().is_none());
    let report = f.seed(&m).await;
    assert_eq!(report.recorded, [PAGE], "{report:?}");
    assert_eq!(report.copied, [OTHER], "{report:?}");
    assert!(report.finished, "{report:?}");
    assert_eq!(m.access(), Access::Writable);
    assert_eq!(f.fake.version_count(&key(REMOTE)), 1, "no second version");
    f.write(&m, OTHER, &page("beta", "three")).await.unwrap();

    // The reply to a create is lost: the file exists, nothing knows it.
    let f = Fx::new();
    f.hold(PAGE, &page("acme", "one")).await;
    let m = f.open(options("inst-a"));
    m.start_with_working_copy(f.lane.as_ref()).await.unwrap();
    f.fake.push_fault(FakeFault::LoseReply);
    let report = f.seed(&m).await;
    assert!(report.stopped.is_some() && !report.finished, "{report:?}");
    assert_eq!(f.fake.paths(), [REMOTE, MARKER_PATH]);
    let report = f.seed(&m).await;
    assert_eq!(report.recorded, [PAGE], "{report:?}");
    assert!(report.finished, "{report:?}");
    f.write(&m, PAGE, &page("acme", "two")).await.unwrap();
}

/// A file somebody put at a page's path while the copy ran stops the copy
/// with the reason; nothing is overwritten. Once it is removed, the sync
/// job resumes the copy and attaches the folder.
#[tokio::test]
async fn a_foreign_file_at_a_page_path_stops_the_copy_until_it_is_removed() {
    let f = Fx::new();
    f.hold(PAGE, &page("acme", "one")).await;
    let m = f.open(options("inst-a"));
    m.start_with_working_copy(f.lane.as_ref()).await.unwrap();
    f.fake.edit(
        &key(REMOTE),
        page("acme", "somebody else's"),
        Some("store:alice"),
    );
    let report = f.seed(&m).await;
    let why = report.stopped.clone().expect("stopped");
    assert!(
        why.contains("saved by store:alice") && why.contains("someone else"),
        "somebody else's file is not called a leftover: {why}"
    );
    assert!(m.ledger_entry(PAGE).unwrap().is_none());
    assert_eq!(
        f.fake.head_body(&key(REMOTE)).unwrap(),
        page("acme", "somebody else's").as_bytes(),
        "nothing overwritten"
    );
    let s = m.status().unwrap();
    assert_eq!(s.seeding.unwrap().stopped.as_deref(), Some(why.as_str()));
    assert!(matches!(
        m.access(),
        Access::Seeding {
            stopped: Some(_),
            ..
        }
    ));
    // The sync job tries again each run, and stops again.
    let r = f.sync(&m).await;
    assert!(r.notices.iter().any(|n| n.contains("stopped")), "{r:?}");
    f.fake.remove(&key(REMOTE));
    let r = f.sync(&m).await;
    assert!(r.notices.iter().any(|n| n.contains("copied")), "{r:?}");
    assert_eq!(m.access(), Access::Writable);
    assert!(m.status().unwrap().seeding.is_none());
}

/// An empty working copy, or a folder with files: no copy. A store that
/// refuses writes during the copy stops it; the sync job resumes it.
#[tokio::test]
async fn no_copy_without_pages_and_a_refusing_store_only_stops_it() {
    let f = Fx::new();
    let m = f.open(options("inst-a"));
    let r = m.start_with_working_copy(f.lane.as_ref()).await.unwrap();
    assert_eq!(r.access, Access::Writable);
    assert!(m.status().unwrap().seeding.is_none());

    let f = Fx::new();
    f.hold(PAGE, &page("acme", "one")).await;
    f.fake
        .edit(&key("notes.txt"), "a note", Some("store:alice"));
    let m = f.open(options("inst-a"));
    let r = m.start_with_working_copy(f.lane.as_ref()).await.unwrap();
    assert!(
        matches!(&r.access, Access::Unclaimed(why) if why.contains("adopt")),
        "a folder with files is adopted, not copied into: {r:?}"
    );
    assert!(!m.claimed());

    let f = Fx::new();
    f.hold(PAGE, &page("acme", "one")).await;
    let m = f.open(options("inst-a"));
    m.start_with_working_copy(f.lane.as_ref()).await.unwrap();
    f.fake.push_fault(FakeFault::Unavailable);
    let report = f.seed(&m).await;
    assert!(report.stopped.is_some(), "{report:?}");
    let r = f.sync(&m).await;
    assert!(r.notices.iter().any(|n| n.contains("copied")), "{r:?}");
    assert_eq!(m.access(), Access::Writable);
}

/// The reply to the marker's create is lost at a first start, or the
/// process stops right after the create: the intent of the copy was
/// recorded before, so the next start (also one not told about the working
/// copy) finds the marker ours and the copy owed, and nothing becomes
/// writable before the pages are copied.
#[tokio::test]
async fn a_lost_claim_keeps_the_first_copy_owed() {
    let f = Fx::new();
    f.hold(PAGE, &page("acme", "one")).await;
    f.hold(OTHER, &page("beta", "two")).await;
    f.fake.push_fault(FakeFault::LoseReply);
    let m = f.open(options("inst-a"));
    let first = m.start_with_working_copy(f.lane.as_ref()).await;
    assert!(first.is_err(), "unreachable at the first start: {first:?}");
    assert_eq!(f.fake.paths(), [MARKER_PATH], "the marker landed");
    drop(m);
    let m = f.open(options("inst-a"));
    let r = m.start().await.unwrap();
    assert_eq!(
        r.access,
        Access::Seeding {
            done: 0,
            total: 2,
            stopped: None
        },
        "{r:?}"
    );
    assert!(matches!(
        f.write(&m, PAGE, &page("acme", "too early")).await,
        Err(StoreError::Unavailable(_))
    ));
    let report = f.seed(&m).await;
    assert!(report.finished, "{report:?}");
    assert_eq!(report.copied, [PAGE, OTHER]);
    assert_eq!(m.access(), Access::Writable);

    // Stopped between the create and recording the claim.
    let f = Fx::new();
    f.hold(PAGE, &page("acme", "one")).await;
    {
        let m = f
            .open(options("inst-a"))
            .with_hook(park_at(MirrorStep::MarkerCreated));
        let start = m.start_with_working_copy(f.lane.as_ref());
        assert!(
            tokio::time::timeout(Duration::from_millis(300), start)
                .await
                .is_err()
        );
    }
    let m = f.open(options("inst-a"));
    let r = m.start().await.unwrap();
    assert!(
        matches!(r.access, Access::Seeding { total: 1, .. }),
        "{r:?}"
    );
    assert!(f.seed(&m).await.finished);
    assert_eq!(f.fake.paths(), [REMOTE, MARKER_PATH]);
}

/// Another deployment takes the folder over while the copy runs: the copy
/// stops before the next page, writes nothing more there, and the mirror is
/// not the owner.
#[tokio::test]
async fn a_takeover_during_the_copy_stops_it_before_the_next_page() {
    let f = Fx::new();
    f.hold(PAGE, &page("acme", "one")).await;
    f.hold(OTHER, &page("beta", "two")).await;
    let fake = Arc::clone(&f.fake);
    let hook: StepHook = Arc::new(move |s| {
        let fake = Arc::clone(&fake);
        Box::pin(async move {
            if s == MirrorStep::SeedCreated {
                let marker = serde_json::json!({
                    "instance_id": "inst-b", "generation": 7, "claimed_ms": 1,
                });
                fake.edit(&key(MARKER_PATH), marker.to_string(), Some("store:other"));
            }
        })
    });
    let m = f.open(options("inst-a")).with_hook(hook);
    m.start_with_working_copy(f.lane.as_ref()).await.unwrap();
    let report = f.seed(&m).await;
    assert!(!report.finished && report.stopped.is_some(), "{report:?}");
    assert_eq!(report.copied, [PAGE], "{report:?}");
    assert_eq!(
        f.fake.paths(),
        [REMOTE, MARKER_PATH],
        "page two not written"
    );
    assert!(
        matches!(m.access(), Access::NotOwner(_)),
        "{:?}",
        m.access()
    );
    assert!(m.ledger_entry(OTHER).unwrap().is_none());
}

/// A folder claimed while it was empty before first copies existed (a store
/// row, no ledger row, only the marker): `seed` starts the copy on request;
/// a folder with somebody else's files is left alone.
#[tokio::test]
async fn store_seed_copies_into_a_folder_claimed_empty_before() {
    let f = Fx::new();
    let m = f.open(options("inst-a"));
    assert_eq!(m.start().await.unwrap().access, Access::Writable);
    f.hold(PAGE, &page("acme", "one")).await;
    let report = f.seed(&m).await;
    assert!(report.finished, "{report:?}");
    assert_eq!(report.copied, [PAGE], "{report:?}");
    assert_eq!(f.fake.paths(), [REMOTE, MARKER_PATH]);
    assert_eq!(m.access(), Access::Writable);

    let f = Fx::new();
    let m = f.open(options("inst-a"));
    m.start().await.unwrap();
    f.hold(PAGE, &page("acme", "one")).await;
    f.fake
        .edit(&key("notes.txt"), "a note", Some("store:alice"));
    let report = f.seed(&m).await;
    assert!(report.copied.is_empty(), "{report:?}");
    assert_eq!(f.fake.paths(), [MARKER_PATH, "notes.txt"]);
}

/// A first start whose marker could not be created (the store refused),
/// then somebody put a file into the folder: the intent of the copy is
/// forgotten, the folder is adopted, not copied into.
#[tokio::test]
async fn an_intent_without_a_claim_does_not_block_adopting() {
    let f = Fx::new();
    f.hold(PAGE, &page("acme", "one")).await;
    f.fake.push_fault(FakeFault::Unavailable);
    let m = f.open(options("inst-a"));
    assert!(m.start_with_working_copy(f.lane.as_ref()).await.is_err());
    drop(m);
    f.fake
        .edit(&key("notes.txt"), "a note", Some("store:alice"));
    let m = f.open(options("inst-a"));
    let r = m.start_with_working_copy(f.lane.as_ref()).await.unwrap();
    assert!(
        matches!(&r.access, Access::Unclaimed(why) if why.contains("adopt")),
        "{r:?}"
    );
    assert!(m.status().unwrap().seeding.is_none(), "no stale copy shown");
    let r = f.sync(&m).await;
    assert!(r.notices.iter().any(|n| n.contains("adopt")), "{r:?}");
    m.adopt(f.lane.as_ref(), &f.gate).await.unwrap();
    assert_eq!(m.access(), Access::Writable);
    assert!(m.status().unwrap().seeding.is_none());
    assert!(m.ledger_entry(PAGE).is_ok());
}

/// Another deployment wins the marker at the same time: the start is
/// refused and the intent of the copy forgotten, so a later take-over does
/// not copy into that deployment's folder.
#[tokio::test]
async fn a_lost_marker_race_leaves_no_copy_for_a_take_over() {
    let f = Fx::new();
    f.hold(PAGE, &page("acme", "one")).await;
    f.fake.push_fault(FakeFault::Changed);
    let m = f.open(options("inst-a"));
    assert!(m.start_with_working_copy(f.lane.as_ref()).await.is_err());
    drop(m);
    let marker = serde_json::json!({ "instance_id": "inst-b", "generation": 3, "claimed_ms": 1 });
    f.fake
        .edit(&key(MARKER_PATH), marker.to_string(), Some("store:other"));
    f.fake.edit(
        &key(OTHER_REMOTE),
        page("beta", "theirs"),
        Some("store:other"),
    );
    let m = f.open(options("inst-a"));
    let r = m.start_with_working_copy(f.lane.as_ref()).await.unwrap();
    assert!(matches!(r.access, Access::NotOwner(_)), "{r:?}");
    assert!(m.status().unwrap().seeding.is_none());
    let writes = f.fake.write_calls();
    let taken = m.take_over().await.unwrap();
    assert_eq!(taken.access, Access::Writable, "{taken:?}");
    assert!(m.status().unwrap().seeding.is_none());
    assert_eq!(
        f.fake.paths(),
        [OTHER_REMOTE, MARKER_PATH],
        "nothing copied there"
    );
    assert!(f.fake.write_calls() > writes, "the marker was claimed");
}

/// A copy or a sync run holds the copy: a second one answers in_progress,
/// a sync run says so, and take-over and adopt wait for it.
#[tokio::test]
async fn a_copy_in_progress_is_not_run_twice() {
    let f = Fx::new();
    f.hold(PAGE, &page("acme", "one")).await;
    let m = f
        .open(options("inst-a"))
        .with_hook(park_at(MirrorStep::SeedCreated));
    m.start_with_working_copy(f.lane.as_ref()).await.unwrap();
    let first = m.seed(f.lane.as_ref(), &f.gate);
    tokio::pin!(first);
    assert!(
        tokio::time::timeout(Duration::from_millis(300), &mut first)
            .await
            .is_err()
    );
    let second = m.seed(f.lane.as_ref(), &f.gate).await.unwrap();
    assert!(second.in_progress && !second.finished, "{second:?}");
    let r = m.sync(f.lane.as_ref(), &f.gate).await.unwrap();
    assert!(r.notices.iter().any(|n| n.contains("in progress")), "{r:?}");
    assert!(m.take_over().await.is_err());
    let adopt = tokio::time::timeout(Duration::from_secs(5), m.adopt(f.lane.as_ref(), &f.gate))
        .await
        .expect("adopt answers at once");
    assert!(
        adopt
            .as_ref()
            .is_err_and(|e| e.to_string().contains("in progress")),
        "{adopt:?}"
    );
}

/// The store was down when the deployment started during a copy: the next
/// sync run runs the start check and resumes the copy.
#[tokio::test]
async fn a_sync_run_resumes_a_copy_after_the_store_was_down_at_start() {
    let f = Fx::new();
    f.hold(PAGE, &page("acme", "one")).await;
    {
        let m = f.open(options("inst-a"));
        m.start_with_working_copy(f.lane.as_ref()).await.unwrap();
    }
    f.fake.set_reachable(false);
    let m = f.open(options("inst-a"));
    let r = m.start().await.unwrap();
    assert!(
        matches!(r.access, Access::Unavailable { claimed: false, .. }),
        "{r:?}"
    );
    f.fake.set_reachable(true);
    let r = f.sync(&m).await;
    assert!(r.notices.iter().any(|n| n.contains("copied")), "{r:?}");
    assert_eq!(m.access(), Access::Writable);
    assert_eq!(f.fake.paths(), [REMOTE, MARKER_PATH]);
}

/// A folder another deployment took over before the copy resumed: neither a
/// sync run nor `store_seed` writes there.
#[tokio::test]
async fn nothing_is_copied_into_a_folder_that_is_not_ours() {
    let f = Fx::new();
    f.hold(PAGE, &page("acme", "one")).await;
    {
        let m = f.open(options("inst-a"));
        m.start_with_working_copy(f.lane.as_ref()).await.unwrap();
    }
    let marker = serde_json::json!({ "instance_id": "inst-b", "generation": 9, "claimed_ms": 1 });
    f.fake
        .edit(&key(MARKER_PATH), marker.to_string(), Some("store:other"));
    let m = f.open(options("inst-a"));
    assert!(matches!(
        m.start().await.unwrap().access,
        Access::NotOwner(_)
    ));
    let writes = f.fake.write_calls();
    let r = f.sync(&m).await;
    assert!(r.notices.iter().any(|n| n.contains("not synced")), "{r:?}");
    let report = f.seed(&m).await;
    assert!(report.skipped.is_some() && !report.finished, "{report:?}");
    assert_eq!(f.fake.write_calls(), writes, "nothing written");
    assert_eq!(f.fake.paths(), [MARKER_PATH]);
}

/// Pages that come into and leave the working copy while the copy runs: the
/// copy ends only when every page there has its file, and counts them.
#[tokio::test]
async fn pages_added_and_removed_during_the_copy_are_followed() {
    let f = Fx::new();
    f.hold(PAGE, &page("acme", "one")).await;
    f.hold(OTHER, &page("beta", "two")).await;
    let lane = Arc::clone(&f.lane);
    let once = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let hook: StepHook = Arc::new(move |s| {
        let lane = Arc::clone(&lane);
        let once = Arc::clone(&once);
        Box::pin(async move {
            if s == MirrorStep::SeedCreated && !once.swap(true, std::sync::atomic::Ordering::SeqCst)
            {
                hold_in(&lane, NEW_PAGE, &page("new", "came in")).await;
                escurel_storage::sequenced::sequenced(OTHER, lane.store.delete(&key(OTHER)))
                    .await
                    .unwrap();
            }
        })
    });
    let m = f.open(options("inst-a")).with_hook(hook);
    let r = m.start_with_working_copy(f.lane.as_ref()).await.unwrap();
    assert!(
        matches!(r.access, Access::Seeding { total: 2, .. }),
        "{r:?}"
    );
    let report = f.seed(&m).await;
    assert!(report.finished, "{report:?}");
    assert_eq!((report.done, report.total), (2, 2), "{report:?}");
    assert_eq!(report.copied, [PAGE, NEW_PAGE], "{report:?}");
    assert_eq!(f.fake.paths(), [REMOTE, NEW_REMOTE, MARKER_PATH]);
    assert!(m.ledger_entry(OTHER).unwrap().is_none());
    f.unhold(NEW_PAGE).await;
}

/// `store_seed` on a folder claimed empty before, while a write is in
/// flight: the copy does not start (nothing changes), and starts once the
/// write is done.
#[tokio::test]
async fn a_late_copy_waits_for_writes_in_flight() {
    let f = Fx::new();
    let m = f.open(options("inst-a"));
    assert_eq!(m.start().await.unwrap().access, Access::Writable);
    f.hold(PAGE, &page("acme", "one")).await;
    let beta = page("beta", "new");
    let held = f.fake.hold_next(HoldPoint::BeforeApply);
    let during = async {
        held.arrived().await;
        let report = f.seed(&m).await;
        held.release();
        report
    };
    let (written, report) = tokio::join!(f.write(&m, OTHER, &beta), during);
    written.unwrap();
    let why = report.skipped.clone().expect("skipped");
    assert!(why.contains("unfinished"), "{why}");
    assert_eq!(m.access(), Access::Writable);
    assert!(m.status().unwrap().seeding.is_none());
    // The write is done: the copy starts now and copies the page that has
    // no file, next to the one the write created.
    let report = f.seed(&m).await;
    assert!(report.finished && report.skipped.is_none(), "{report:?}");
    assert_eq!(report.copied, [PAGE], "{report:?}");
    assert_eq!(f.fake.paths(), [REMOTE, OTHER_REMOTE, MARKER_PATH]);
    // Settled: nothing is owed any more.
    let report = f.seed(&m).await;
    assert!(
        report.finished
            && report
                .skipped
                .as_ref()
                .is_some_and(|w| w.contains("first copy is done")),
        "{report:?}"
    );
}

/// A copy resumed after a take-over of a folder the other deployment wrote
/// to: it stops and points to adopting, and creates nothing.
#[tokio::test]
async fn a_copy_resumed_after_a_take_over_never_writes_next_to_foreign_files() {
    let f = Fx::new();
    f.hold(PAGE, &page("acme", "one")).await;
    {
        let m = f.open(options("inst-a"));
        let r = m.start_with_working_copy(f.lane.as_ref()).await.unwrap();
        assert!(matches!(r.access, Access::Seeding { .. }), "{r:?}");
    }
    let marker = serde_json::json!({ "instance_id": "inst-b", "generation": 7, "claimed_ms": 1 });
    f.fake
        .edit(&key(MARKER_PATH), marker.to_string(), Some("store:other"));
    f.fake.edit(
        &key("customer/gamma.md"),
        page("gamma", "theirs"),
        Some("store:other"),
    );
    let m = f.open(options("inst-a"));
    assert!(matches!(
        m.start().await.unwrap().access,
        Access::NotOwner(_)
    ));
    m.take_over().await.unwrap();
    let writes = f.fake.write_calls();
    let report = f.seed(&m).await;
    let why = report.stopped.clone().expect("stopped");
    assert!(
        why.contains("adopt") && why.contains("customer/gamma.md"),
        "{why}"
    );
    let r = f.sync(&m).await;
    assert!(r.notices.iter().any(|n| n.contains("adopt")), "{r:?}");
    assert_eq!(f.fake.write_calls(), writes, "nothing created");
    assert!(f.fake.head_body(&key(REMOTE)).is_none());
}

/// A page the working copy lists but cannot read: the copy does not end,
/// and says which page holds it up.
#[tokio::test]
async fn an_unreadable_page_is_named_when_the_copy_cannot_end() {
    let f = Fx::new();
    f.hold(PAGE, &page("acme", "one")).await;
    f.hold(OTHER, &page("beta", "two")).await;
    f.lane.unreadable.lock().unwrap().push(OTHER.to_owned());
    let m = f.open(options("inst-a"));
    m.start_with_working_copy(f.lane.as_ref()).await.unwrap();
    let report = f.seed(&m).await;
    let why = report.stopped.clone().expect("stopped");
    assert!(
        why.contains("cannot be read") && why.contains(OTHER),
        "{why}"
    );
    assert_eq!(report.copied, [PAGE], "{report:?}");
    f.lane.unreadable.lock().unwrap().clear();
    let report = f.seed(&m).await;
    assert!(report.finished, "{report:?}");
    assert_eq!(m.access(), Access::Writable);
}

/// Detaching while a copy is unfinished is allowed: the folder keeps the
/// pages copied so far, and the next attach has to adopt or empty it.
#[tokio::test]
async fn detaching_during_a_copy_leaves_a_partly_copied_folder() {
    let f = Fx::new();
    f.hold(PAGE, &page("acme", "one")).await;
    f.hold(OTHER, &page("beta", "two")).await;
    let m = f.open(options("inst-a"));
    m.start_with_working_copy(f.lane.as_ref()).await.unwrap();
    f.fake.edit(
        &key(OTHER_REMOTE),
        page("beta", "in the way"),
        Some("store:alice"),
    );
    let report = f.seed(&m).await;
    assert!(report.stopped.is_some(), "{report:?}");
    m.detach(&f.gate).await.unwrap();
    assert_eq!(m.access(), Access::Detached);
    assert_eq!(f.fake.paths(), [REMOTE, OTHER_REMOTE], "the marker is gone");
    let m = f.open(options("inst-a"));
    let r = m.start_with_working_copy(f.lane.as_ref()).await.unwrap();
    assert!(
        matches!(&r.access, Access::Unclaimed(why) if why.contains("adopt")),
        "{r:?}"
    );
}

// ---- new files: proposals for new objects --------------------------------

#[tokio::test]
async fn a_new_file_with_a_valid_header_is_proposed_as_a_new_object_and_accepting_adopts_it() {
    let f = Fx::new();
    let m = f.started().await;
    f.sync(&m).await;
    f.fake.edit(
        &key(NEW_REMOTE),
        page("new", "by alice"),
        Some("store:alice"),
    );
    f.fake
        .edit(&key(NEW_REMOTE), page("new", "and bob"), Some("store:bob"));
    let r = f.sync(&m).await;
    assert_eq!(r.new_objects, [NEW_PAGE], "{r:?}");
    assert_eq!(r.filed, ["p1"], "{r:?}");
    let p = f.lane.proposals()[0].clone();
    assert!(p.new_object);
    assert_eq!(p.page, NEW_PAGE);
    assert_eq!(p.content, page("new", "and bob"));
    assert_eq!(
        p.editors,
        ["store:alice", "store:bob"],
        "every version's editor"
    );
    assert!(p.complete);
    let row = f.row(&m, NEW_PAGE);
    assert_eq!(row.state, FileState::New);
    assert_eq!(row.open_proposal.as_deref(), Some("p1"));
    let file_id = row.remote_id.clone();
    let status = m.status().unwrap();
    assert!(
        status
            .waiting
            .iter()
            .any(|w| w.page_id == NEW_PAGE && w.new_object)
    );
    // The page is locked: nobody writes it while the proposal is open.
    assert!(matches!(
        f.write(&m, NEW_PAGE, &page("new", "mine")).await,
        Err(StoreError::Changed(_))
    ));
    // Nothing new: nothing filed again.
    assert!(f.sync(&m).await.filed.is_empty());

    // Accepting creates the page; the ledger adopts the existing file.
    let writes = f.fake.write_calls();
    f.accept(&m, &p).await.unwrap();
    assert_eq!(f.fake.write_calls(), writes, "no remote write");
    assert_eq!(f.lane.read(NEW_PAGE).await.unwrap(), page("new", "and bob"));
    let row = f.row(&m, NEW_PAGE);
    assert_eq!(row.state, FileState::InStep);
    assert_eq!(row.remote_id, file_id, "the same remote file");
    assert_eq!(
        f.fake.paths(),
        [
            NEW_REMOTE.to_owned(),
            REMOTE.to_owned(),
            MARKER_PATH.to_owned()
        ]
        .into_iter()
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>(),
        "no second file"
    );
    // And it is an ordinary mirrored page from now on.
    f.write(&m, NEW_PAGE, &page("new", "edited here"))
        .await
        .unwrap();
    assert_eq!(
        f.fake.head_body(&key(NEW_REMOTE)).unwrap(),
        Bytes::from(page("new", "edited here"))
    );
}

#[tokio::test]
async fn a_new_file_settles_before_it_is_proposed_and_a_newer_version_supersedes() {
    let f = Fx::new();
    let m = f.open(MirrorOptions {
        settle: Duration::from_millis(300),
        ..options("inst-a")
    });
    m.start().await.unwrap();
    f.sync(&m).await;
    f.fake
        .edit(&key(NEW_REMOTE), page("new", "typing"), Some("store:alice"));
    let r = f.sync(&m).await;
    assert!(r.filed.is_empty(), "still being typed: {r:?}");
    assert_eq!(f.row(&m, NEW_PAGE).state, FileState::New, "locked at once");
    tokio::time::sleep(Duration::from_millis(350)).await;
    assert_eq!(f.sync(&m).await.filed, ["p1"]);
    f.fake
        .edit(&key(NEW_REMOTE), page("new", "more"), Some("store:bob"));
    f.sync(&m).await;
    tokio::time::sleep(Duration::from_millis(350)).await;
    let r = f.sync(&m).await;
    assert_eq!(r.filed, ["p2"], "{r:?}");
    let p = f.lane.proposals()[1].clone();
    assert_eq!(p.replaced.as_deref(), Some("p1"));
    assert!(p.new_object);
    assert_eq!(p.editors, ["store:alice", "store:bob"]);
    // The older proposal no longer matches.
    let old = f.lane.proposals()[0].clone();
    assert!(f.accept(&m, &old).await.is_err());
    f.accept(&m, &p).await.unwrap();
    assert_eq!(f.lane.read(NEW_PAGE).await.unwrap(), page("new", "more"));
}

#[tokio::test]
async fn rejecting_a_new_object_moves_its_file_to_the_archive_and_a_later_edit_files_again() {
    let f = Fx::new();
    let m = f.started().await;
    f.sync(&m).await;
    f.fake
        .edit(&key(NEW_REMOTE), page("new", "x"), Some("store:alice"));
    f.sync(&m).await;
    let p = f.lane.proposals()[0].clone();
    f.dismiss(&m, &p).await.unwrap();
    assert!(m.ledger_entry(NEW_PAGE).unwrap().is_none(), "no ledger row");
    assert!(f.lane.read(NEW_PAGE).await.is_none(), "no page");
    assert!(f.fake.head_body(&key(NEW_REMOTE)).is_none());
    assert_eq!(
        f.fake.head_body(&key("archive/customer/new.md")).unwrap(),
        Bytes::from(page("new", "x"))
    );
    assert!(m.journal().unwrap().is_empty());
    // The archive is not proposed again while nobody edits it.
    let r = f.sync(&m).await;
    assert!(r.filed.is_empty() && r.problems.is_empty(), "{r:?}");
    assert!(f.sync(&m).await.filed.is_empty());
    // Someone edits the rejected file: it is proposed again.
    f.fake.edit(
        &key("archive/customer/new.md"),
        page("new", "better"),
        Some("store:carol"),
    );
    let r = f.sync(&m).await;
    assert_eq!(r.filed, ["p2"], "{r:?}");
    let p2 = f.lane.proposals()[1].clone();
    assert_eq!(p2.page, NEW_PAGE);
    assert!(p2.new_object);
    assert_eq!(p2.content, page("new", "better"));
    // It is moved back to its page path, and accepting adopts it.
    assert_eq!(r.renamed, [NEW_PAGE], "{r:?}");
    f.accept(&m, &p2).await.unwrap();
    assert_eq!(f.row(&m, NEW_PAGE).state, FileState::InStep);
    assert!(f.fake.head_body(&key(NEW_REMOTE)).is_some());
}

#[tokio::test]
async fn rejecting_a_new_object_trashes_its_file_where_the_store_cannot_move_it() {
    let f = Fx::new();
    let m = f.started().await;
    f.sync(&m).await;
    f.fake
        .edit(&key(NEW_REMOTE), page("new", "x"), Some("store:alice"));
    f.sync(&m).await;
    let p = f.lane.proposals()[0].clone();
    f.fake.refuse_moves(true);
    f.dismiss(&m, &p).await.unwrap();
    assert!(m.ledger_entry(NEW_PAGE).unwrap().is_none());
    assert!(
        !f.fake.paths().iter().any(|p| p.contains("new")),
        "{:?}",
        f.fake.paths()
    );
    assert!(f.sync(&m).await.filed.is_empty());
}

#[tokio::test]
async fn rejecting_a_new_object_that_changed_meanwhile_answers_changed() {
    let f = Fx::new();
    let m = f.started().await;
    f.sync(&m).await;
    f.fake
        .edit(&key(NEW_REMOTE), page("new", "x"), Some("store:alice"));
    f.sync(&m).await;
    let p = f.lane.proposals()[0].clone();
    f.fake
        .edit(&key(NEW_REMOTE), page("new", "y"), Some("store:bob"));
    assert!(matches!(
        f.dismiss(&m, &p).await,
        Err(StoreError::Changed(_))
    ));
    assert!(f.fake.head_body(&key(NEW_REMOTE)).is_some(), "not moved");
    assert_eq!(f.row(&m, NEW_PAGE).state, FileState::New);
    // The next run proposes the newer version instead.
    let r = f.sync(&m).await;
    assert_eq!(r.filed, ["p2"], "{r:?}");
}

/// The reviewer rejected the version filed; a newer one still settling is not
/// it, so the rejection answers `changed` and nothing moves.
#[tokio::test]
async fn rejecting_a_new_object_while_a_newer_version_settles_answers_changed() {
    let f = Fx::new();
    let m = f.open(MirrorOptions {
        settle: Duration::from_millis(300),
        ..options("inst-a")
    });
    m.start().await.unwrap();
    f.sync(&m).await;
    f.fake
        .edit(&key(NEW_REMOTE), page("new", "x"), Some("store:alice"));
    f.sync(&m).await;
    tokio::time::sleep(Duration::from_millis(350)).await;
    assert_eq!(f.sync(&m).await.filed, ["p1"]);
    let p1 = f.lane.proposals()[0].clone();
    f.fake
        .edit(&key(NEW_REMOTE), page("new", "y"), Some("store:bob"));
    let r = f.sync(&m).await;
    assert!(r.filed.is_empty(), "still settling: {r:?}");
    assert_eq!(f.row(&m, NEW_PAGE).open_proposal.as_deref(), Some("p1"));
    assert!(matches!(
        f.dismiss(&m, &p1).await,
        Err(StoreError::Changed(_))
    ));
    assert_eq!(
        f.fake.head_body(&key(NEW_REMOTE)).unwrap(),
        Bytes::from(page("new", "y")),
        "not moved"
    );
    assert_eq!(f.row(&m, NEW_PAGE).state, FileState::New);
    tokio::time::sleep(Duration::from_millis(350)).await;
    assert_eq!(f.sync(&m).await.filed, ["p2"]);
}

/// The store's move has no precondition: an edit that lands between the
/// version check and the move is archived with the file, but the rejection
/// records the version the reviewer saw, so the next run proposes the edit.
#[tokio::test]
async fn an_edit_slipped_in_before_the_archive_move_is_proposed_again() {
    let f = Fx::new();
    let m = f.started().await;
    f.sync(&m).await;
    f.fake
        .edit(&key(NEW_REMOTE), page("new", "x"), Some("store:alice"));
    f.sync(&m).await;
    let p = f.lane.proposals()[0].clone();
    let held = f.fake.hold_next(HoldPoint::BeforeApply);
    let slip = async {
        held.arrived().await;
        f.fake
            .edit(&key(NEW_REMOTE), page("new", "slipped"), Some("store:bob"));
        held.release();
    };
    let (dismissed, ()) = tokio::join!(f.dismiss(&m, &p), slip);
    dismissed.unwrap();
    assert_eq!(
        f.fake.head_body(&key("archive/customer/new.md")).unwrap(),
        Bytes::from(page("new", "slipped"))
    );
    let r = f.sync(&m).await;
    assert_eq!(r.filed, ["p2"], "{r:?}");
    let p2 = f.lane.proposals()[1].clone();
    assert_eq!(p2.content, page("new", "slipped"));
    assert!(p2.editors.contains(&"store:bob".to_owned()), "{p2:?}");
}

/// A rejected file edited again keeps its record until it is back at its
/// page path: a run that cannot move it back leaves it for the next run.
#[tokio::test]
async fn a_rejected_file_that_cannot_be_moved_back_is_tried_again() {
    let f = Fx::new();
    let m = f.started().await;
    f.sync(&m).await;
    f.fake
        .edit(&key(NEW_REMOTE), page("new", "x"), Some("store:alice"));
    f.sync(&m).await;
    let p = f.lane.proposals()[0].clone();
    f.dismiss(&m, &p).await.unwrap();
    f.fake.edit(
        &key("archive/customer/new.md"),
        page("new", "better"),
        Some("store:carol"),
    );
    f.fake.push_fault(FakeFault::Throttled);
    let r = f.sync(&m).await;
    assert!(r.filed.is_empty(), "{r:?}");
    assert!(f.fake.head_body(&key("archive/customer/new.md")).is_some());
    let r = f.sync(&m).await;
    assert_eq!(r.filed, ["p2"], "{r:?}");
    assert_eq!(f.lane.proposals()[1].content, page("new", "better"));
}

#[tokio::test]
async fn two_new_files_cannot_claim_one_id() {
    let f = Fx::new();
    let m = f.started().await;
    f.sync(&m).await;
    f.fake.edit(
        &key("customer/first.md"),
        page("shared", "one"),
        Some("store:alice"),
    );
    f.fake.edit(
        &key("customer/second.md"),
        page("shared", "two"),
        Some("store:alice"),
    );
    let r = f.sync(&m).await;
    assert!(f.lane.proposals().is_empty(), "{:?}", f.lane.proposals());
    let joined = r.problems.join("\n");
    for name in ["first", "second"] {
        assert!(
            joined.contains(&format!(
                "customer/{name}.md: the header's id `shared` is not the file's name `{name}`"
            )),
            "{joined}"
        );
    }
}

#[tokio::test]
async fn a_new_file_whose_id_exists_or_whose_kind_is_not_mirrored_is_a_problem() {
    let f = Fx::new();
    let m = f.started().await;
    f.sync(&m).await;
    // Another file claims the id of a page we hold.
    f.fake.edit(
        &key("customer/acme-copy.md"),
        page("acme", "copy"),
        Some("store:alice"),
    );
    // A header naming a kind that is not mirrored.
    f.fake.edit(
        &key("customer/odd.md"),
        "---
kind: instance
skill: supplier
id: odd
---
# odd
",
        Some("store:alice"),
    );
    // No header at all.
    f.fake.edit(
        &key("customer/plain.md"),
        "# just text
",
        Some("store:alice"),
    );
    let r = f.sync(&m).await;
    assert!(f.lane.proposals().is_empty(), "{:?}", f.lane.proposals());
    let joined = r.problems.join("\n");
    assert!(
        joined.contains(
            "customer/acme-copy.md: the header's id `acme` is not the file's name `acme-copy`"
        ),
        "{joined}"
    );
    assert!(
        joined.contains("customer/odd.md: the header's kind `supplier` is not mirrored"),
        "{joined}"
    );
    assert!(
        joined.contains("customer/plain.md: the file has no header"),
        "{joined}"
    );
    for p in ["acme-copy", "odd", "plain"] {
        assert!(
            m.ledger_entry(&format!("markdown/instances/customer/{p}.md"))
                .unwrap()
                .is_none()
        );
    }
    assert_eq!(m.status().unwrap().folder_problems.len(), 3);
}

#[tokio::test]
async fn a_new_file_that_goes_away_before_a_decision_withdraws_its_proposal() {
    let f = Fx::new();
    let m = f.started().await;
    f.sync(&m).await;
    f.fake
        .edit(&key(NEW_REMOTE), page("new", "x"), Some("store:alice"));
    f.sync(&m).await;
    assert!(f.fake.remove(&key(NEW_REMOTE)));
    let r = f.sync(&m).await;
    assert!(r.paused.is_none() && r.missing.is_empty(), "{r:?}");
    assert!(m.ledger_entry(NEW_PAGE).unwrap().is_none());
    assert!(f.lane.closed.lock().unwrap().contains(&"p1".to_owned()));
}

#[tokio::test]
async fn a_new_file_with_editors_unknown_is_not_complete() {
    let f = Fx::new();
    let m = f.started().await;
    f.sync(&m).await;
    f.fake.edit(&key(NEW_REMOTE), page("new", "x"), None);
    f.sync(&m).await;
    let p = f.lane.proposals()[0].clone();
    assert!(!p.complete, "a version without an author");
}

fn copy_dir_all(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    for entry in std::fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let target = to.join(entry.file_name());
        if entry.file_type().unwrap().is_dir() {
            copy_dir_all(&entry.path(), &target);
        } else {
            std::fs::copy(entry.path(), target).unwrap();
        }
    }
}

// ---- the store clients ----------------------------------------------------

mod clients {
    use super::*;
    use escurel_storage::remote::drive::DriveStore;
    use escurel_storage::remote::drive::mock::{Author, MockDrive};
    use escurel_storage::remote::graph::GraphStore;
    use escurel_storage::remote::graph::mock::MockGraph;

    const PERSON: &str = "6F1D2A00-AAAA-4BBB-8CCC-0000000000E1";

    async fn run_write(
        m: &Mirror,
        lane: &Lane,
        gate: &Mutex<()>,
        content: &str,
    ) -> Result<(), StoreError> {
        let base = lane.read(PAGE).await.map(|c| sha256_hex(c.as_bytes()));
        let req = WriteRequest {
            page_id: PAGE,
            content,
            base_sha256: base.as_deref(),
            ..WriteRequest::default()
        };
        let guard = gate.lock().await;
        let (_g, out) = m.write_sequence(gate, guard, &req, lane).await;
        out.map(|_| ()).map_err(as_store)
    }

    /// Graph: a person's edit is filed with the person's identity; a
    /// metadata-only version is no edit; a delete is an archive proposal.
    #[tokio::test]
    async fn graph_direct_edits_metadata_versions_and_deletions() {
        let dir = tempfile::tempdir().unwrap();
        let graph = MockGraph::start().await;
        let remote: Arc<dyn RemoteStore> =
            Arc::new(GraphStore::new(graph.config(dir.path())).unwrap());
        let lane = Lane::new(&dir.path().join("lane"));
        let gate = Mutex::new(());
        let m = Mirror::open(
            &dir.path().join("tenant"),
            TENANT,
            scope(),
            remote,
            MirrorOptions {
                identity_namespace: Some("store".to_owned()),
                service_editor: None,
                ..options("inst-g")
            },
        )
        .unwrap();
        assert_eq!(m.start().await.unwrap().access, Access::Writable);
        run_write(&m, &lane, &gate, &page("acme", "one"))
            .await
            .unwrap();
        m.sync(&lane, &gate).await.unwrap();

        graph.touch_metadata(&MockGraph::in_folder(REMOTE), PERSON);
        let r = m.sync(&lane, &gate).await.unwrap();
        assert_eq!(r.in_step, [PAGE], "a metadata version is no edit: {r:?}");
        assert!(lane.proposals().is_empty());
        run_write(&m, &lane, &gate, &page("acme", "two"))
            .await
            .unwrap();

        graph.edit(
            &MockGraph::in_folder(REMOTE),
            page("acme", "by a person"),
            Some(PERSON),
        );
        let r = m.sync(&lane, &gate).await.unwrap();
        assert_eq!(r.filed, ["p1"], "{r:?}");
        let p = lane.proposals()[0].clone();
        assert_eq!(
            p.editors,
            [format!("store:{}:{}", graph_tenant(), PERSON).to_lowercase()]
        );

        graph.delete(&MockGraph::in_folder(REMOTE));
        let r = m.sync(&lane, &gate).await.unwrap();
        assert_eq!(r.missing, [PAGE], "{r:?}");
        assert!(
            lane.proposals()
                .last()
                .unwrap()
                .content
                .contains("archived: true")
        );
    }

    /// Both clients: the first copy into an empty folder writes each page
    /// in the store's form, reads it back and records it in step.
    #[tokio::test]
    async fn both_clients_copy_the_working_copy_into_an_empty_folder() {
        let acme = "---\nkind: instance\nskill: customer\nid: acme\n---\n# Acme\n\nSee [[beta]].\n";
        // Graph, plain codec.
        let dir = tempfile::tempdir().unwrap();
        let graph = MockGraph::start().await;
        let remote: Arc<dyn RemoteStore> =
            Arc::new(GraphStore::new(graph.config(dir.path())).unwrap());
        let lane = Lane::new(&dir.path().join("lane"));
        escurel_storage::sequenced::sequenced(PAGE, lane.apply(PAGE, acme, None))
            .await
            .unwrap();
        let gate = Mutex::new(());
        let m = Mirror::open(
            &dir.path().join("tenant"),
            TENANT,
            scope(),
            remote,
            MirrorOptions {
                identity_namespace: Some("store".to_owned()),
                service_editor: None,
                ..options("inst-g")
            },
        )
        .unwrap();
        let r = m.start_with_working_copy(&lane).await.unwrap();
        assert!(matches!(r.access, Access::Seeding { .. }), "{r:?}");
        let report = m.seed(&lane, &gate).await.unwrap();
        assert!(report.finished && report.copied == [PAGE], "{report:?}");
        assert_eq!(m.access(), Access::Writable);
        let r = m.sync(&lane, &gate).await.unwrap();
        assert!(r.filed.is_empty() && r.problems.is_empty(), "{r:?}");
        run_write(&m, &lane, &gate, &page("acme", "two"))
            .await
            .unwrap();

        // Drive, fenced-fields codec.
        let dir = tempfile::tempdir().unwrap();
        let mock = MockDrive::start(dir.path()).await;
        let store = DriveStore::open(mock.config()).unwrap();
        let service = store.service_editor().to_owned();
        let remote: Arc<dyn RemoteStore> = Arc::new(store);
        let lane = Lane::new(&dir.path().join("lane"));
        escurel_storage::sequenced::sequenced(PAGE, lane.apply(PAGE, acme, None))
            .await
            .unwrap();
        let m = Mirror::open(
            &dir.path().join("tenant"),
            TENANT,
            scope(),
            remote,
            MirrorOptions {
                identity_namespace: Some("drive".to_owned()),
                service_editor: Some(service),
                codec: Arc::new(FencedFieldsCodec),
                ..options("inst-d")
            },
        )
        .unwrap();
        m.start_with_working_copy(&lane).await.unwrap();
        let report = m.seed(&lane, &gate).await.unwrap();
        assert!(report.finished && report.copied == [PAGE], "{report:?}");
        let id = mock.find(REMOTE).unwrap();
        let head = mock.revisions(&id).last().unwrap().1.clone();
        assert!(
            String::from_utf8(head.to_vec())
                .unwrap()
                .starts_with("```yaml"),
            "held in the store's form"
        );
        let r = m.sync(&lane, &gate).await.unwrap();
        assert!(r.filed.is_empty() && r.problems.is_empty(), "{r:?}");
        assert_eq!(m.access(), Access::Writable);
    }

    fn graph_tenant() -> &'static str {
        escurel_storage::remote::graph::mock::TENANT_ID
    }

    /// Drive with the fenced-fields codec: a reformatting is no edit, a real
    /// edit is filed with its notices, a rename inside is put back.
    #[tokio::test]
    async fn drive_reformatting_edits_and_renames() {
        let dir = tempfile::tempdir().unwrap();
        let mock = MockDrive::start(dir.path()).await;
        mock.add_member("perm-alice", "alice@example.org");
        let store = DriveStore::open(mock.config()).unwrap();
        let service = store.service_editor().to_owned();
        let remote: Arc<dyn RemoteStore> = Arc::new(store);
        let lane = Lane::new(&dir.path().join("lane"));
        let gate = Mutex::new(());
        let m = Mirror::open(
            &dir.path().join("tenant"),
            TENANT,
            scope(),
            Arc::clone(&remote),
            MirrorOptions {
                identity_namespace: Some("drive".to_owned()),
                service_editor: Some(service),
                codec: Arc::new(FencedFieldsCodec),
                ..options("inst-d")
            },
        )
        .unwrap();
        assert_eq!(m.start().await.unwrap().access, Access::Writable);
        let one = "---\nkind: instance\nskill: customer\nid: acme\n---\n# Acme\n\nSee [[beta]].\n"
            .to_owned();
        run_write(&m, &lane, &gate, &one).await.unwrap();
        m.sync(&lane, &gate).await.unwrap();
        let id = mock.find(REMOTE).unwrap();
        let head = mock.revisions(&id).last().unwrap().1.clone();
        // The web editor escapes the link: only reformatted.
        let reformatted = String::from_utf8(head.to_vec())
            .unwrap()
            .replace("[[beta]]", "\\[\\[beta\\]\\]");
        mock.edit(&id, reformatted, Author::Person("perm-alice".to_owned()));
        let r = m.sync(&lane, &gate).await.unwrap();
        assert_eq!(r.in_step, [PAGE], "{r:?}");
        assert!(lane.proposals().is_empty());

        let edited = String::from_utf8(head.to_vec())
            .unwrap()
            .replace("See [[beta]].", "See [[beta]] and [[gamma]].");
        mock.edit(&id, edited, Author::Person("perm-alice".to_owned()));
        let r = m.sync(&lane, &gate).await.unwrap();
        assert_eq!(r.filed, ["p1"], "{r:?}");
        let p = lane.proposals()[0].clone();
        assert!(p.content.contains("[[gamma]]"));
        assert_eq!(p.editors, ["drive:alice@example.org"]);

        let folder = mock.find("customer").unwrap();
        mock.move_file(&id, &folder, "Acme renamed.md");
        let r = m.sync(&lane, &gate).await.unwrap();
        assert_eq!(r.renamed, [PAGE], "{r:?}");
        assert_eq!(mock.find(REMOTE).as_deref(), Some(id.as_str()));
    }

    /// Accept a proposal (a new object: no page yet) unchanged.
    async fn accept_new(m: &Mirror, lane: &Lane, gate: &Mutex<()>, p: &Proposal) {
        let sha = sha256_hex(p.content.as_bytes());
        let req = WriteRequest {
            page_id: &p.page,
            content: &p.content,
            operation: Some(Operation::Accept),
            draft_id: Some(&p.id),
            draft_sha256: Some(&sha),
            reviewer: Some("reviewer"),
            kind: JournalKind::Adopt,
            ..WriteRequest::default()
        };
        let guard = gate.lock().await;
        let (_g, out) = m.write_sequence(gate, guard, &req, lane).await;
        out.unwrap();
    }

    async fn dismiss_new(m: &Mirror, lane: &Lane, gate: &Mutex<()>, p: &Proposal) {
        let sha = sha256_hex(p.content.as_bytes());
        let req = WriteRequest {
            page_id: &p.page,
            content: "",
            operation: Some(Operation::Reject),
            draft_id: Some(&p.id),
            draft_sha256: Some(&sha),
            reviewer: Some("reviewer"),
            reason: Some("not wanted"),
            kind: JournalKind::Dismiss,
            ..WriteRequest::default()
        };
        let guard = gate.lock().await;
        let (_g, out) = m.write_sequence(gate, guard, &req, lane).await;
        out.unwrap();
    }

    /// Graph: a new file a person made is proposed as a new object with
    /// the person's identity; accepting adopts the file; rejecting another
    /// moves it to `archive/`.
    #[tokio::test]
    async fn graph_new_files_are_proposed_adopted_and_archived() {
        let dir = tempfile::tempdir().unwrap();
        let graph = MockGraph::start().await;
        let remote: Arc<dyn RemoteStore> =
            Arc::new(GraphStore::new(graph.config(dir.path())).unwrap());
        let lane = Lane::new(&dir.path().join("lane"));
        let gate = Mutex::new(());
        let m = Mirror::open(
            &dir.path().join("tenant"),
            TENANT,
            scope(),
            remote,
            MirrorOptions {
                identity_namespace: Some("store".to_owned()),
                service_editor: None,
                ..options("inst-g")
            },
        )
        .unwrap();
        assert_eq!(m.start().await.unwrap().access, Access::Writable);
        m.sync(&lane, &gate).await.unwrap();
        graph.edit(
            &MockGraph::in_folder(NEW_REMOTE),
            page("new", "by a person"),
            Some(PERSON),
        );
        let r = m.sync(&lane, &gate).await.unwrap();
        assert_eq!(r.new_objects, [NEW_PAGE], "{r:?}");
        let p = lane.proposals()[0].clone();
        assert!(p.new_object);
        assert_eq!(
            p.editors,
            [format!("store:{}:{}", graph_tenant(), PERSON).to_lowercase()]
        );
        let commits = graph.commits();
        accept_new(&m, &lane, &gate, &p).await;
        assert_eq!(graph.commits(), commits, "no remote write");
        assert_eq!(
            lane.read(NEW_PAGE).await.unwrap(),
            page("new", "by a person")
        );
        assert_eq!(
            m.ledger_entry(NEW_PAGE).unwrap().unwrap().state,
            FileState::InStep
        );
        assert_eq!(graph.version_count(&MockGraph::in_folder(NEW_REMOTE)), 1);

        graph.edit(
            &MockGraph::in_folder("customer/other.md"),
            page("other", "x"),
            Some(PERSON),
        );
        m.sync(&lane, &gate).await.unwrap();
        let p = lane.proposals().last().unwrap().clone();
        assert_eq!(p.page, "markdown/instances/customer/other.md");
        dismiss_new(&m, &lane, &gate, &p).await;
        assert!(
            graph
                .head_body(&MockGraph::in_folder("customer/other.md"))
                .is_none()
        );
        assert!(
            graph
                .head_body(&MockGraph::in_folder("archive/customer/other.md"))
                .is_some()
        );
        assert!(m.sync(&lane, &gate).await.unwrap().filed.is_empty());
    }

    /// Drive with the fenced-fields codec: a new file with a readable field
    /// block is proposed and adopted; one without is a problem; rejecting
    /// moves the file to `archive/`.
    #[tokio::test]
    async fn drive_new_files_are_proposed_adopted_and_archived() {
        let dir = tempfile::tempdir().unwrap();
        let mock = MockDrive::start(dir.path()).await;
        mock.add_member("perm-alice", "alice@example.org");
        let store = DriveStore::open(mock.config()).unwrap();
        let service = store.service_editor().to_owned();
        let remote: Arc<dyn RemoteStore> = Arc::new(store);
        let lane = Lane::new(&dir.path().join("lane"));
        let gate = Mutex::new(());
        let codec = FencedFieldsCodec;
        let m = Mirror::open(
            &dir.path().join("tenant"),
            TENANT,
            scope(),
            Arc::clone(&remote),
            MirrorOptions {
                identity_namespace: Some("drive".to_owned()),
                service_editor: Some(service),
                codec: Arc::new(FencedFieldsCodec),
                ..options("inst-d")
            },
        )
        .unwrap();
        assert_eq!(m.start().await.unwrap().access, Access::Writable);
        // The kind's folder exists once a page was written.
        run_write(&m, &lane, &gate, &page("acme", "one"))
            .await
            .unwrap();
        m.sync(&lane, &gate).await.unwrap();
        let folder = mock.find("customer").unwrap();
        let body = escurel_mirror::Codec::encode(&codec, &page("new", "by alice")).unwrap();
        let id = mock.make_file(
            &folder,
            "new.md",
            "text/markdown",
            body,
            Author::Person("perm-alice".to_owned()),
        );
        mock.make_file(
            &folder,
            "plain.md",
            "text/markdown",
            "just text, no field block\n",
            Author::Person("perm-alice".to_owned()),
        );
        let r = m.sync(&lane, &gate).await.unwrap();
        assert_eq!(r.new_objects, [NEW_PAGE], "{r:?}");
        assert!(
            r.problems
                .iter()
                .any(|p| p.starts_with("customer/plain.md:")),
            "{r:?}"
        );
        let p = lane.proposals()[0].clone();
        assert_eq!(p.content, page("new", "by alice"));
        assert_eq!(p.editors, ["drive:alice@example.org"]);
        accept_new(&m, &lane, &gate, &p).await;
        assert_eq!(m.ledger_entry(NEW_PAGE).unwrap().unwrap().remote_id, id);
        assert_eq!(
            mock.revisions(&id).len(),
            1,
            "no second revision, no second file"
        );

        let other = mock.make_file(
            &folder,
            "other.md",
            "text/markdown",
            escurel_mirror::Codec::encode(&codec, &page("other", "x")).unwrap(),
            Author::Person("perm-alice".to_owned()),
        );
        m.sync(&lane, &gate).await.unwrap();
        let p = lane.proposals().last().unwrap().clone();
        dismiss_new(&m, &lane, &gate, &p).await;
        let archive = mock.find("archive/customer").unwrap();
        assert_eq!(mock.place(&other), Some((archive, "other.md".to_owned())));
    }
}
