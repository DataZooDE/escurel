//! The mirror's write sequence and its recovery, against the fake remote store
//! and a real `FsStore` working copy behind the sequencing guard.

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering::SeqCst;
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use escurel_mirror::{
    Decided, FileState, Filed, JournalEntry, JournalKind, Mirror, MirrorError, MirrorOptions,
    MirrorScope, MirrorStep, Operation, Stage, StepHook, StoreProposal, WorkingCopy,
    WorkingCopyError, WriteRequest,
};
use escurel_storage::remote::fake::{FakeFault, FakeRemoteStore, HoldPoint};
use escurel_storage::remote::sha256_hex;
use escurel_storage::{FsStore, Key, LaneStore, SequencedLaneStore, StoreError};
use tokio::sync::Mutex;

const TENANT: &str = "acme";
const PAGE: &str = "markdown/instances/customer/acme.md";
const OTHER: &str = "markdown/instances/customer/other.md";
const REMOTE: &str = "customer/acme.md";

fn remote_key(p: &str) -> Key {
    Key::new(TENANT, p).unwrap()
}

/// The working copy: a real `FsStore` lane behind the sequencing guard.
struct Lane {
    store: SequencedLaneStore,
    /// Draft decisions recorded: `(draft_id, reviewer, reason)`.
    decided: std::sync::Mutex<Vec<(String, String, String)>>,
    /// Drafts closed another way: their decision cannot be recorded.
    conflicting: std::sync::Mutex<Vec<String>>,
    /// How many of the next decisions fail operationally (the working
    /// copy's database, not a conflict).
    decide_failures: AtomicUsize,
    /// Drafts no longer open (discarded or rejected): `draft_open` says no.
    closed: std::sync::Mutex<Vec<String>>,
    /// Store proposals filed, in order: `(draft id, page, content, editors,
    /// editors complete, the proposal it replaced)`.
    proposals: std::sync::Mutex<Vec<Proposal>>,
    /// How many of the next filings fail operationally.
    file_failures: AtomicUsize,
    /// How many of the next announcements fail.
    announce_failures: AtomicUsize,
    /// Draft decisions announced, in order (repeats included).
    announced: std::sync::Mutex<Vec<String>>,
}

/// One store proposal [`Lane`] filed.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Proposal {
    id: String,
    page: String,
    content: String,
    editors: Vec<String>,
    complete: bool,
    authors: Vec<String>,
    replaced: Option<String>,
}

impl Lane {
    fn new(dir: &Path, scope: MirrorScope) -> Self {
        Self {
            store: SequencedLaneStore::new(
                Arc::new(FsStore::new(dir.to_path_buf())),
                scope.lane_guard(),
            ),
            decided: std::sync::Mutex::new(Vec::new()),
            conflicting: std::sync::Mutex::new(Vec::new()),
            decide_failures: AtomicUsize::new(0),
            closed: std::sync::Mutex::new(Vec::new()),
            proposals: std::sync::Mutex::new(Vec::new()),
            file_failures: AtomicUsize::new(0),
            announce_failures: AtomicUsize::new(0),
            announced: std::sync::Mutex::new(Vec::new()),
        }
    }

    fn proposals(&self) -> Vec<Proposal> {
        self.proposals.lock().unwrap().clone()
    }

    fn decided(&self) -> Vec<(String, String, String)> {
        self.decided.lock().unwrap().clone()
    }

    async fn read(&self, page: &str) -> Option<String> {
        self.store
            .read(&Key::new(TENANT, page).unwrap())
            .await
            .ok()
            .map(|b| String::from_utf8(b.to_vec()).unwrap())
    }

    async fn sha(&self, page: &str) -> Option<String> {
        self.read(page).await.map(|c| sha256_hex(c.as_bytes()))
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
            .write(
                &Key::new(TENANT, page_id).unwrap(),
                Bytes::from(content.to_owned()),
            )
            .await?;
        Ok(())
    }

    async fn decide(&self, entry: &JournalEntry) -> Result<Decided, WorkingCopyError> {
        let draft_id = entry.draft_id.clone().unwrap_or_default();
        if self.conflicting.lock().unwrap().contains(&draft_id) {
            return Ok(Decided::Conflict {
                status: "discarded".to_owned(),
            });
        }
        if self
            .decide_failures
            .fetch_update(SeqCst, SeqCst, |n| n.checked_sub(1))
            .is_ok()
        {
            return Err("the draft table is not reachable".into());
        }
        let decision = (
            entry.draft_id.clone().unwrap_or_default(),
            entry.reviewer.clone().unwrap_or_default(),
            entry.reason.clone().unwrap_or_default(),
        );
        let mut decided = self.decided.lock().unwrap();
        // Idempotent, like closing a draft that is already closed.
        if !decided.contains(&decision) {
            decided.push(decision);
        }
        Ok(Decided::Recorded)
    }

    async fn draft_open(&self, draft_id: &str) -> Result<bool, WorkingCopyError> {
        Ok(!self.closed.lock().unwrap().iter().any(|d| d == draft_id))
    }

    async fn announce(&self, entry: &JournalEntry) -> Result<(), WorkingCopyError> {
        if self
            .announce_failures
            .fetch_update(SeqCst, SeqCst, |n| n.checked_sub(1))
            .is_ok()
        {
            return Err("the event table is not reachable".into());
        }
        self.announced
            .lock()
            .unwrap()
            .push(entry.draft_id.clone().unwrap_or_default());
        Ok(())
    }

    async fn draft_people(&self, draft_id: &str) -> Result<Vec<String>, WorkingCopyError> {
        Ok(vec![format!("author-of-{draft_id}")])
    }

    async fn file_proposal(&self, p: &StoreProposal<'_>) -> Result<Filed, WorkingCopyError> {
        if self
            .file_failures
            .fetch_update(SeqCst, SeqCst, |n| n.checked_sub(1))
            .is_ok()
        {
            return Err("the draft table is not reachable".into());
        }
        let mut proposals = self.proposals.lock().unwrap();
        // Idempotent: the open proposal already holds these bytes.
        if let Some(open) = p.open
            && let Some(same) = proposals
                .iter()
                .find(|x| x.id == open && x.content == p.content)
        {
            return Ok(Filed::Draft(same.id.clone()));
        }
        if p.content.contains("not a page") {
            return Ok(Filed::Problem("unparsable".to_owned()));
        }
        // Replacing carries the old proposal's editors forward.
        let mut editors: Vec<String> = p
            .open
            .and_then(|o| proposals.iter().find(|x| x.id == o))
            .map(|x| x.editors.clone())
            .unwrap_or_default();
        for e in p.editors {
            if !editors.contains(e) {
                editors.push(e.clone());
            }
        }
        let id = format!("p{}", proposals.len() + 1);
        if let Some(open) = p.open {
            self.closed.lock().unwrap().push(open.to_owned());
        }
        proposals.push(Proposal {
            id: id.clone(),
            page: p.page_id.to_owned(),
            content: p.content.to_owned(),
            editors,
            complete: p.editors_complete,
            authors: p.authors.to_vec(),
            replaced: p.open.map(str::to_owned),
        });
        Ok(Filed::Draft(id))
    }
}

fn scope() -> MirrorScope {
    MirrorScope::new(["customer"])
}

fn options() -> MirrorOptions {
    MirrorOptions {
        remote_timeout: Duration::from_secs(5),
        retry_budget: Duration::from_millis(400),
        retry_backoff: Duration::from_millis(20),
        ..MirrorOptions::default()
    }
}

struct Fixture {
    dir: tempfile::TempDir,
    remote: Arc<FakeRemoteStore>,
    lane: Arc<Lane>,
    gate: Mutex<()>,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let lane = Arc::new(Lane::new(&dir.path().join("lane"), scope()));
        Self {
            dir,
            remote: Arc::new(FakeRemoteStore::new()),
            lane,
            gate: Mutex::new(()),
        }
    }

    fn tenant_dir(&self) -> std::path::PathBuf {
        self.dir.path().join("tenant")
    }

    fn mirror(&self) -> Mirror {
        self.mirror_with(options())
    }

    fn mirror_with(&self, options: MirrorOptions) -> Mirror {
        Mirror::open(
            &self.tenant_dir(),
            TENANT,
            scope(),
            Arc::clone(&self.remote) as _,
            options,
        )
        .unwrap()
    }

    fn mirror_with_hook(&self, hook: StepHook) -> Mirror {
        self.mirror().with_hook(hook)
    }

    /// One write of `content` to `page`, based on what the lane holds now.
    /// The mirror's own failures come back as `StoreError::Io`.
    async fn write(&self, mirror: &Mirror, page: &str, content: &str) -> Result<(), StoreError> {
        self.write_draft(mirror, page, content, None).await
    }

    /// [`Self::write`] as the promotion of draft `draft` by "reviewer".
    async fn write_draft(
        &self,
        mirror: &Mirror,
        page: &str,
        content: &str,
        draft: Option<&str>,
    ) -> Result<(), StoreError> {
        let base = self.lane.sha(page).await;
        let draft_sha = sha256_hex(content.as_bytes());
        let guard = self.gate.lock().await;
        let req = WriteRequest {
            page_id: page,
            content,
            base_sha256: base.as_deref(),
            principal: Some("writer"),
            operation: draft.map(|_| Operation::Accept),
            draft_id: draft,
            draft_sha256: draft.map(|_| draft_sha.as_str()),
            reviewer: draft.map(|_| "reviewer"),
            reason: draft.map(|_| "approved"),
            ..WriteRequest::default()
        };
        let (_guard, out) = mirror
            .write_sequence(&self.gate, guard, &req, self.lane.as_ref())
            .await;
        out.map(|_| ()).map_err(|e| match e {
            MirrorError::Store(e) => e,
            other => StoreError::Io(std::io::Error::other(other.to_string())),
        })
    }
}

/// The decision `write_draft` journals for `draft`.
fn decision(draft: &str) -> (String, String, String) {
    (
        draft.to_owned(),
        "reviewer".to_owned(),
        "approved".to_owned(),
    )
}

fn page(text: &str) -> String {
    format!("---\nkind: instance\nskill: customer\nid: acme\n---\n# Acme\n{text}\n")
}

#[tokio::test]
async fn a_create_then_an_update_land_in_the_remote_store_the_working_copy_and_the_ledger() {
    let f = Fixture::new();
    let m = f.mirror();
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.write(&m, PAGE, &page("two")).await.unwrap();

    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("two"));
    assert_eq!(
        f.remote.head_body(&remote_key(REMOTE)),
        Some(Bytes::from(page("two")))
    );
    assert_eq!(f.remote.version_count(&remote_key(REMOTE)), 2);
    let row = m.ledger_entry(PAGE).unwrap().expect("ledger row");
    assert_eq!(row.remote_path, REMOTE);
    assert_eq!(row.accepted_version, "2");
    assert_eq!(row.write_base, "2");
    assert_eq!(row.observed_version, "2");
    assert_eq!(row.accepted_sha256, sha256_hex(page("two").as_bytes()));
    assert_eq!(row.state, FileState::InStep);
    assert!(row.editors.is_empty() && row.editors_complete);
    assert!(
        m.journal().unwrap().is_empty(),
        "finished entries are closed"
    );
    // The mirror's files are outside the lane's markdown tree.
    assert!(f.tenant_dir().join("mirror/mirror.duckdb").exists());
}

#[tokio::test]
async fn the_expected_version_belongs_to_the_page_the_caller_checked_against() {
    let f = Fixture::new();
    let m = f.mirror();
    f.write(&m, PAGE, &page("one")).await.unwrap();
    // A write checked against a page the ledger does not hold.
    let guard = f.gate.lock().await;
    let req = WriteRequest {
        page_id: PAGE,
        content: &page("blind"),
        base_sha256: Some("0000"),
        ..WriteRequest::default()
    };
    let (_g, out) = m
        .write_sequence(&f.gate, guard, &req, f.lane.as_ref())
        .await;
    assert!(
        matches!(out, Err(MirrorError::Store(StoreError::Changed(_)))),
        "{out:?}"
    );
    assert_eq!(f.remote.version_count(&remote_key(REMOTE)), 1);
    assert!(
        m.journal().unwrap().is_empty(),
        "refused before journalling"
    );
}

#[tokio::test]
async fn a_direct_edit_in_the_remote_store_refuses_the_write_and_keeps_the_working_copy() {
    let f = Fixture::new();
    let m = f.mirror();
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.remote.edit(
        &remote_key(REMOTE),
        page("edited remotely"),
        Some("store:someone"),
    );
    let out = f.write(&m, PAGE, &page("ours")).await;
    assert!(matches!(out, Err(StoreError::Changed(_))), "{out:?}");
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("one"));
    let journal = m.journal().unwrap();
    assert_eq!(journal.len(), 1);
    assert_eq!(journal[0].stage, Stage::Abandoned, "kept, marked abandoned");
    assert_eq!(journal[0].canonical, page("ours").into_bytes());
    // The reservation was released; the edit is recorded, so the next write
    // is refused by the ledger (an undecided direct edit), not by a
    // reservation.
    let out = f.write(&m, PAGE, &page("ours")).await;
    assert!(matches!(out, Err(StoreError::Changed(_))), "{out:?}");
}

#[tokio::test]
async fn throttling_is_retried_when_the_write_provably_did_not_land() {
    let f = Fixture::new();
    let m = f.mirror();
    f.remote.push_fault(FakeFault::Throttled);
    f.remote.push_fault(FakeFault::Unavailable);
    f.write(&m, PAGE, &page("one")).await.unwrap();
    assert_eq!(f.remote.write_calls(), 3);
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("one"));
}

#[tokio::test]
async fn a_store_that_stays_unavailable_is_answered_unavailable_and_nothing_changes() {
    let f = Fixture::new();
    let m = f.mirror();
    f.write(&m, PAGE, &page("one")).await.unwrap();
    for _ in 0..20 {
        f.remote.push_fault(FakeFault::Unavailable);
    }
    let out = f.write(&m, PAGE, &page("two")).await;
    assert!(matches!(out, Err(StoreError::Unavailable(_))), "{out:?}");
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("one"));
    assert_eq!(f.remote.version_count(&remote_key(REMOTE)), 1);
}

#[tokio::test]
async fn a_lost_reply_is_resolved_by_reading_the_versions() {
    let f = Fixture::new();
    let m = f.mirror();
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.remote.push_fault(FakeFault::LoseReply);
    f.write(&m, PAGE, &page("two")).await.unwrap();
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("two"));
    assert_eq!(
        f.remote.version_count(&remote_key(REMOTE)),
        2,
        "written once"
    );
    assert_eq!(m.ledger_entry(PAGE).unwrap().unwrap().accepted_version, "2");
}

#[tokio::test]
async fn an_unknown_outcome_keeps_the_entry_and_the_reservation_until_recovery() {
    let f = Fixture::new();
    let m = f.mirror();
    f.write(&m, PAGE, &page("one")).await.unwrap();
    // The reply is lost and the store is unreachable right after: nobody can
    // tell whether the write landed.
    f.remote.push_fault(FakeFault::LoseReply);
    let hold = f.remote.hold_next(HoldPoint::AfterApply);
    let remote = Arc::clone(&f.remote);
    tokio::spawn(async move {
        hold.arrived().await;
        remote.set_reachable(false);
        hold.release();
    });
    let out = f.write(&m, PAGE, &page("two")).await;
    assert!(matches!(out, Err(StoreError::Unavailable(_))), "{out:?}");
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("one"));
    assert_eq!(m.pending_count().unwrap(), 1);
    // The page stays reserved: the next write first tries to settle the
    // earlier one, cannot read the store either, and is answered unavailable.
    let out = f.write(&m, PAGE, &page("three")).await;
    assert!(
        matches!(&out, Err(StoreError::Unavailable(msg)) if msg.contains("still unknown")),
        "the page stays reserved: {out:?}"
    );
    assert_eq!(m.pending_count().unwrap(), 1);

    f.remote.set_reachable(true);
    let summary = m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    assert_eq!(summary.finalised, [PAGE]);
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("two"));
    f.write(&m, PAGE, &page("three")).await.unwrap();
}

#[tokio::test]
async fn the_gate_is_released_during_the_remote_call_and_the_page_is_reserved() {
    let f = Arc::new(Fixture::new());
    let m = Arc::new(f.mirror());
    f.write(&m, PAGE, &page("one")).await.unwrap();
    let hold = f.remote.hold_next(HoldPoint::BeforeApply);
    let (f2, m2) = (Arc::clone(&f), Arc::clone(&m));
    let held = tokio::spawn(async move { f2.write(&m2, PAGE, &page("two")).await });
    hold.arrived().await;
    // Another page writes while the first write is in flight: no lock is held.
    tokio::time::timeout(Duration::from_secs(5), f.write(&m, OTHER, &page("other")))
        .await
        .expect("the gate is free during the remote call")
        .unwrap();
    // The same page answers "reserved", naming the operation.
    let out = f.write(&m, PAGE, &page("three")).await;
    match out {
        Err(StoreError::Reserved { operation, .. }) => assert_eq!(operation, "update"),
        other => panic!("expected reserved, got {other:?}"),
    }
    hold.release();
    held.await.unwrap().unwrap();
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("two"));
}

#[tokio::test]
async fn pages_outside_the_scope_are_refused_by_the_mirror() {
    let f = Fixture::new();
    let m = f.mirror();
    let guard = f.gate.lock().await;
    let req = WriteRequest {
        page_id: "markdown/skills/customer.md",
        content: "---\nkind: skill\n---\n",
        ..WriteRequest::default()
    };
    let (_g, out) = m
        .write_sequence(&f.gate, guard, &req, f.lane.as_ref())
        .await;
    assert!(matches!(out, Err(MirrorError::NotMirrored(_))), "{out:?}");
}

/// A hook that parks forever at `at`, so the write's task can be dropped
/// there, as a crash would stop it.
fn park_at(at: MirrorStep) -> StepHook {
    Arc::new(move |step| {
        Box::pin(async move {
            if step == at {
                std::future::pending::<()>().await;
            }
        })
    })
}

#[derive(Debug, Clone, Copy)]
enum Crash {
    Step(MirrorStep),
    RemoteAfterApply,
}

/// Write "one" cleanly, then crash a write of "two" at `crash`, run `between`,
/// reopen the mirror and recover.
async fn crash_and_recover(
    crash: Crash,
    between: impl FnOnce(&FakeRemoteStore),
) -> (Fixture, Mirror, escurel_mirror::RecoverySummary) {
    crash_and_recover_with(crash, None, between).await
}

/// [`crash_and_recover`], the killed write being the promotion of `draft`
/// when given.
async fn crash_and_recover_with(
    crash: Crash,
    draft: Option<&str>,
    between: impl FnOnce(&FakeRemoteStore),
) -> (Fixture, Mirror, escurel_mirror::RecoverySummary) {
    let f = Fixture::new();
    {
        let m = f.mirror();
        f.write(&m, PAGE, &page("one")).await.unwrap();
    }
    {
        let m = match crash {
            Crash::Step(step) => f.mirror_with_hook(park_at(step)),
            Crash::RemoteAfterApply => {
                f.remote
                    .park_at(HoldPoint::AfterApply, f.dir.path().join("parked"));
                f.mirror()
            }
        };
        let two = page("two");
        let write = f.write_draft(&m, PAGE, &two, draft);
        let out = tokio::time::timeout(Duration::from_millis(500), write).await;
        assert!(out.is_err(), "the write must be stopped mid-sequence");
    }
    // The process is gone: the remote store answers normally again, and a
    // fresh mirror opens the same ledger and journal.
    f.remote.clear_hold();
    between(&f.remote);
    let m = Mirror::open(
        &f.tenant_dir(),
        TENANT,
        scope(),
        Arc::clone(&f.remote) as _,
        options(),
    )
    .unwrap();
    let summary = m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    (f, m, summary)
}

#[tokio::test]
async fn recovery_abandons_a_write_that_never_reached_the_remote_store() {
    let (f, m, s) = crash_and_recover(Crash::Step(MirrorStep::Reserved), |_| {}).await;
    assert_eq!(s.abandoned, [PAGE]);
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("one"));
    assert_eq!(f.remote.version_count(&remote_key(REMOTE)), 1);
    assert_eq!(m.journal().unwrap()[0].stage, Stage::Abandoned);
    // Watched for a late landing until the page moves on or a day passes.
    assert_eq!(m.pending_count().unwrap(), 1);
    f.write(&m, PAGE, &page("three")).await.unwrap();
    assert_eq!(m.pending_count().unwrap(), 0, "the page moved on");
}

#[tokio::test]
async fn recovery_finalises_a_write_whose_reply_never_arrived() {
    let (f, m, s) = crash_and_recover(Crash::RemoteAfterApply, |_| {}).await;
    assert_eq!(s.finalised, [PAGE]);
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("two"));
    let row = m.ledger_entry(PAGE).unwrap().unwrap();
    assert_eq!(
        (row.accepted_version.as_str(), row.state),
        ("2", FileState::InStep)
    );
    assert!(m.journal().unwrap().is_empty());
}

#[tokio::test]
async fn recovery_finalises_after_the_remote_step_and_after_the_working_copy() {
    for step in [MirrorStep::RemoteDone, MirrorStep::WorkingCopyApplied] {
        let (f, m, s) = crash_and_recover(Crash::Step(step), |_| {}).await;
        assert_eq!(s.finalised, [PAGE], "{step:?}");
        assert_eq!(f.lane.read(PAGE).await.unwrap(), page("two"), "{step:?}");
        assert_eq!(
            m.ledger_entry(PAGE).unwrap().unwrap().accepted_version,
            "2",
            "{step:?}"
        );
    }
}

#[tokio::test]
async fn recovery_finalises_ours_and_observes_later_versions_on_top() {
    let (f, m, s) = crash_and_recover(Crash::RemoteAfterApply, |remote| {
        remote.edit(
            &remote_key(REMOTE),
            page("edited after ours"),
            Some("store:someone"),
        );
    })
    .await;
    assert_eq!(s.finalised, [PAGE]);
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("two"));
    let row = m.ledger_entry(PAGE).unwrap().unwrap();
    assert_eq!(row.accepted_version, "2");
    assert_eq!(row.observed_version, "3");
    assert_eq!(row.state, FileState::Edited);
    assert_eq!(row.editors, ["store:someone"]);
    assert!(row.editors_complete);
    assert_eq!(
        m.observations().load(PAGE, &row.remote_id, "3").unwrap(),
        Some(page("edited after ours").into_bytes())
    );
    // An undecided direct edit locks the page.
    let out = f.write(&m, PAGE, &page("three")).await;
    assert!(matches!(out, Err(StoreError::Changed(_))), "{out:?}");
}

#[tokio::test]
async fn recovery_abandons_when_someone_else_wrote_first_and_observes_the_head() {
    let (f, m, s) = crash_and_recover(Crash::Step(MirrorStep::Reserved), |remote| {
        remote.edit(&remote_key(REMOTE), page("theirs"), None);
    })
    .await;
    assert_eq!(s.abandoned, [PAGE]);
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("one"));
    let row = m.ledger_entry(PAGE).unwrap().unwrap();
    assert_eq!(row.accepted_version, "1");
    assert_eq!(row.observed_version, "2");
    assert_eq!(row.state, FileState::Edited);
    assert!(!row.editors_complete, "a version without an author");
    assert!(
        m.observations()
            .root()
            .starts_with(f.tenant_dir().join("mirror"))
    );
    assert_eq!(m.observations().count(PAGE, &row.remote_id), 1);
}

#[tokio::test]
async fn a_promotion_journals_its_draft_and_records_the_decision_in_finalise() {
    let f = Fixture::new();
    let m = f.mirror();
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.write_draft(&m, PAGE, &page("two"), Some("d1"))
        .await
        .unwrap();
    assert_eq!(f.lane.decided(), [decision("d1")]);
    assert_settled_at(&f, &m, &page("two")).await;
}

/// A promotion whose draft decision cannot be recorded (the draft was closed
/// another way) is not answered as a success; recovery then finalises the
/// landed bytes, so the page is not held for ever.
#[tokio::test]
async fn a_conflicting_draft_decision_fails_the_write_and_recovery_finalises() {
    let f = Fixture::new();
    let m = f.mirror();
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.lane.conflicting.lock().unwrap().push("d9".to_owned());
    let out = f.write_draft(&m, PAGE, &page("two"), Some("d9")).await;
    assert!(out.is_err(), "{out:?}");
    let summary = m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    assert_eq!(summary.finalised, [PAGE], "{summary:?}");
    assert_settled_at(&f, &m, &page("two")).await;
    f.write(&m, PAGE, &page("three")).await.unwrap();
}

/// A draft decision that fails operationally (the working copy's database,
/// not a conflict) is retried, never skipped: recovery keeps the journal
/// entry and the page until the decision is recorded, with the reviewer and
/// the reason the entry journalled.
#[tokio::test]
async fn an_operational_decide_failure_keeps_the_entry_until_the_decision_is_recorded() {
    let f = Fixture::new();
    let m = f.mirror();
    f.write(&m, PAGE, &page("one")).await.unwrap();
    // The online write's decision fails, and so does the first recovery's.
    f.lane.decide_failures.store(2, SeqCst);
    let out = f.write_draft(&m, PAGE, &page("two"), Some("d5")).await;
    assert!(out.is_err(), "{out:?}");
    let summary = m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    assert_eq!(summary.pending, [PAGE], "{summary:?}");
    assert!(summary.finalised.is_empty(), "{summary:?}");
    let journal = m.journal().unwrap();
    assert_eq!(journal.len(), 1, "the journal entry stays");
    assert_eq!(journal[0].draft_id.as_deref(), Some("d5"));
    assert!(f.lane.decided().is_empty());
    let summary = m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    assert_eq!(summary.finalised, [PAGE], "{summary:?}");
    assert_eq!(f.lane.decided(), [decision("d5")]);
    assert_settled_at(&f, &m, &page("two")).await;
}

#[tokio::test]
async fn recovery_records_the_draft_decision_of_a_killed_promotion() {
    for crash in [
        Crash::RemoteAfterApply,
        Crash::Step(MirrorStep::RemoteDone),
        Crash::Step(MirrorStep::WorkingCopyApplied),
    ] {
        let (f, m, s) = crash_and_recover_with(crash, Some("d2"), |_| {}).await;
        assert_eq!(s.finalised, [PAGE]);
        assert_eq!(f.lane.decided(), [decision("d2")]);
        assert_settled_at(&f, &m, &page("two")).await;
    }
    // Killed before the remote store applied it: the draft stays undecided.
    let (f, m, s) =
        crash_and_recover_with(Crash::Step(MirrorStep::Reserved), Some("d3"), |_| {}).await;
    assert_eq!(s.abandoned, [PAGE]);
    assert!(f.lane.decided().is_empty());
    let entry = &m.journal().unwrap()[0];
    assert_eq!(entry.operation, Operation::Accept);
    assert_eq!(entry.draft_id.as_deref(), Some("d3"));
    assert_eq!(entry.reviewer.as_deref(), Some("reviewer"));
    assert_eq!(
        entry.draft_sha256.as_deref(),
        Some(sha256_hex(page("two").as_bytes()).as_str())
    );
}

/// A write of "two" whose outcome stays unknown: the reply is lost and the
/// store is unreachable right after, so the entry and the reservation stay.
async fn leave_an_unknown_outcome(f: &Fixture, m: &Mirror) {
    f.remote.push_fault(FakeFault::LoseReply);
    let hold = f.remote.hold_next(HoldPoint::AfterApply);
    let remote = Arc::clone(&f.remote);
    tokio::spawn(async move {
        hold.arrived().await;
        remote.set_reachable(false);
        hold.release();
    });
    let out = f.write(m, PAGE, &page("two")).await;
    assert!(matches!(out, Err(StoreError::Unavailable(_))), "{out:?}");
    f.remote.set_reachable(true);
}

/// The working copy, the remote head and the ledger agree on `content`, and
/// no journal entry is left unfinished.
async fn assert_settled_at(f: &Fixture, m: &Mirror, content: &str) {
    assert_eq!(f.lane.read(PAGE).await.as_deref(), Some(content));
    assert_eq!(
        f.remote.head_body(&remote_key(REMOTE)),
        Some(Bytes::from(content.to_owned()))
    );
    let row = m.ledger_entry(PAGE).unwrap().expect("ledger row");
    assert_eq!(row.accepted_sha256, sha256_hex(content.as_bytes()));
    assert_eq!(row.state, FileState::InStep);
    let journal = m.journal().unwrap();
    assert!(
        journal.iter().all(|e| e.stage == Stage::Abandoned),
        "{journal:?}"
    );
}

#[tokio::test]
async fn recovery_leaves_a_write_in_flight_alone_and_a_newer_write_survives() {
    let f = Arc::new(Fixture::new());
    let m = Arc::new(f.mirror());
    f.write(&m, PAGE, &page("one")).await.unwrap();
    // Write A is applied in the remote store; its reply is on its way.
    let hold = f.remote.hold_next(HoldPoint::AfterApply);
    let (f2, m2) = (Arc::clone(&f), Arc::clone(&m));
    let a = tokio::spawn(async move { f2.write(&m2, PAGE, &page("A")).await });
    hold.arrived().await;
    // The sweep runs now. A's entry belongs to A's write, not to recovery.
    let summary = m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    assert!(
        summary.finalised.is_empty() && summary.abandoned.is_empty(),
        "recovery acted on a write in flight: {summary:?}"
    );
    // B is refused while A holds the page.
    match f.write(&m, PAGE, &page("B")).await {
        Err(StoreError::Reserved { operation, .. }) => assert_eq!(operation, "update"),
        other => panic!("expected reserved, got {other:?}"),
    }
    hold.release();
    a.await.unwrap().unwrap();
    // B, based on A, lands; A's reply cannot roll it back any more.
    f.write(&m, PAGE, &page("B")).await.unwrap();
    assert_settled_at(&f, &m, &page("B")).await;
    assert_eq!(f.remote.version_count(&remote_key(REMOTE)), 3);
}

#[tokio::test]
async fn recovery_does_not_abandon_a_write_waiting_to_retry() {
    let f = Arc::new(Fixture::new());
    let m = Arc::new(f.mirror_with(MirrorOptions {
        retry_budget: Duration::from_secs(5),
        retry_backoff: Duration::from_millis(300),
        ..options()
    }));
    f.write(&m, PAGE, &page("one")).await.unwrap();
    // A's first attempt is refused for now; A waits to retry.
    f.remote.push_fault(FakeFault::Unavailable);
    let (f2, m2) = (Arc::clone(&f), Arc::clone(&m));
    let a = tokio::spawn(async move { f2.write(&m2, PAGE, &page("A")).await });
    while f.remote.write_calls() < 2 {
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    let summary = m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    assert!(
        summary.abandoned.is_empty(),
        "recovery abandoned a write in flight: {summary:?}"
    );
    a.await.unwrap().unwrap();
    assert_settled_at(&f, &m, &page("A")).await;
}

#[tokio::test]
async fn two_concurrent_recoveries_settle_an_entry_once() {
    let f = Arc::new(Fixture::new());
    let m = Arc::new(f.mirror());
    f.write(&m, PAGE, &page("one")).await.unwrap();
    leave_an_unknown_outcome(&f, &m).await;
    // Both recoveries read the remote store before either gets the gate.
    let gate = f.gate.lock().await;
    let spawn = || {
        let (f, m) = (Arc::clone(&f), Arc::clone(&m));
        tokio::spawn(async move { m.recover(f.lane.as_ref(), &f.gate).await.unwrap() })
    };
    let (r1, r2) = (spawn(), spawn());
    tokio::time::sleep(Duration::from_millis(200)).await;
    drop(gate);
    let (s1, s2) = (r1.await.unwrap(), r2.await.unwrap());
    assert_eq!(
        s1.finalised.len() + s2.finalised.len(),
        1,
        "{s1:?} / {s2:?}"
    );
    assert_settled_at(&f, &m, &page("two")).await;
    f.write(&m, PAGE, &page("three")).await.unwrap();
    assert_settled_at(&f, &m, &page("three")).await;
}

#[tokio::test]
async fn a_late_create_after_an_unclear_attempt_is_resolved_not_refused() {
    let f = Fixture::new();
    let m = f.mirror();
    // Attempt 1 times out on our side and commits on the store's side just
    // before attempt 2, which then finds the file there.
    f.remote.push_fault(FakeFault::CommitLate);
    f.write(&m, PAGE, &page("one")).await.unwrap();
    assert_eq!(f.remote.version_count(&remote_key(REMOTE)), 1);
    assert_settled_at(&f, &m, &page("one")).await;
    f.write(&m, PAGE, &page("two")).await.unwrap();
    assert_settled_at(&f, &m, &page("two")).await;
}

#[tokio::test]
async fn a_late_replace_after_an_unclear_attempt_is_resolved_not_refused() {
    let f = Fixture::new();
    let m = f.mirror();
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.remote.push_fault(FakeFault::CommitLate);
    f.write(&m, PAGE, &page("two")).await.unwrap();
    assert_eq!(f.remote.version_count(&remote_key(REMOTE)), 2);
    assert_settled_at(&f, &m, &page("two")).await;
    assert_eq!(m.ledger_entry(PAGE).unwrap().unwrap().accepted_version, "2");
}

/// No retry: the first unclear attempt is resolved "not written" and the
/// write is abandoned at once.
fn no_retry() -> MirrorOptions {
    MirrorOptions {
        retry_budget: Duration::ZERO,
        ..options()
    }
}

#[tokio::test]
async fn recovery_finalises_an_abandoned_replace_that_landed_late() {
    let f = Fixture::new();
    let m = f.mirror_with(no_retry());
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.remote.push_fault(FakeFault::CommitLate);
    let out = f.write(&m, PAGE, &page("two")).await;
    assert!(matches!(out, Err(StoreError::Unavailable(_))), "{out:?}");
    assert_eq!(m.journal().unwrap()[0].stage, Stage::Abandoned);
    assert_eq!(
        m.pending_count().unwrap(),
        1,
        "an abandoned write that can still land is watched"
    );
    assert_eq!(f.remote.land_late(), 1);
    let summary = m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    assert_eq!(summary.finalised, [PAGE]);
    assert_settled_at(&f, &m, &page("two")).await;
    assert!(m.journal().unwrap().is_empty());
    assert_eq!(m.pending_count().unwrap(), 0);
    f.write(&m, PAGE, &page("three")).await.unwrap();
    assert_settled_at(&f, &m, &page("three")).await;
}

#[tokio::test]
async fn recovery_finalises_an_abandoned_create_that_landed_late() {
    let f = Fixture::new();
    let m = f.mirror_with(no_retry());
    f.remote.push_fault(FakeFault::CommitLate);
    let out = f.write(&m, PAGE, &page("one")).await;
    assert!(matches!(out, Err(StoreError::Unavailable(_))), "{out:?}");
    assert_eq!(m.pending_count().unwrap(), 1);
    assert_eq!(f.remote.land_late(), 1);
    let summary = m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    assert_eq!(summary.finalised, [PAGE]);
    assert_settled_at(&f, &m, &page("one")).await;
    // The page is not answered "changed" for ever: it has a ledger row now.
    f.write(&m, PAGE, &page("two")).await.unwrap();
    assert_settled_at(&f, &m, &page("two")).await;
}

#[tokio::test]
async fn a_late_commit_a_later_write_runs_into_is_finalised_by_recovery() {
    let f = Fixture::new();
    let m = f.mirror_with(no_retry());
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.remote.push_fault(FakeFault::CommitLate);
    assert!(f.write(&m, PAGE, &page("two")).await.is_err());
    // "two" commits just before the next write, which expects version 1.
    let out = f.write(&m, PAGE, &page("three")).await;
    assert!(matches!(out, Err(StoreError::Changed(_))), "{out:?}");
    let summary = m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    assert_eq!(summary.finalised, [PAGE]);
    assert_settled_at(&f, &m, &page("two")).await;
    assert_eq!(m.pending_count().unwrap(), 0);
}

#[tokio::test]
async fn an_abandoned_write_overtaken_by_someone_else_is_not_watched() {
    let f = Fixture::new();
    let m = f.mirror_with(no_retry());
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.remote.push_fault(FakeFault::CommitLate);
    assert!(f.write(&m, PAGE, &page("two")).await.is_err());
    // Someone saves first; the late commit then finds its condition gone.
    f.remote
        .edit(&remote_key(REMOTE), page("theirs"), Some("store:someone"));
    assert_eq!(f.remote.land_late(), 0);
    let summary = m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    assert!(summary.finalised.is_empty(), "{summary:?}");
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("one"));
    let row = m.ledger_entry(PAGE).unwrap().unwrap();
    assert_eq!(
        (row.state, row.observed_version.as_str()),
        (FileState::Edited, "2")
    );
    assert_eq!(
        m.pending_count().unwrap(),
        0,
        "settled: nothing left to watch"
    );
}

#[tokio::test]
async fn a_direct_edit_found_online_is_recorded_and_locks_the_page() {
    let f = Fixture::new();
    let m = f.mirror();
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.remote.edit(
        &remote_key(REMOTE),
        page("edited remotely"),
        Some("store:someone"),
    );
    let out = f.write(&m, PAGE, &page("ours")).await;
    assert!(matches!(out, Err(StoreError::Changed(_))), "{out:?}");
    let row = m.ledger_entry(PAGE).unwrap().unwrap();
    assert_eq!(row.state, FileState::Edited);
    assert_eq!(row.accepted_version, "1");
    assert_eq!(row.observed_version, "2");
    assert_eq!(row.editors, ["store:someone"]);
    assert_eq!(
        m.observations().load(PAGE, &row.remote_id, "2").unwrap(),
        Some(page("edited remotely").into_bytes())
    );
    // The next write is refused before it reaches the remote store.
    let calls = f.remote.write_calls();
    let out = f.write(&m, PAGE, &page("ours")).await;
    assert!(matches!(out, Err(StoreError::Changed(_))), "{out:?}");
    assert_eq!(f.remote.write_calls(), calls);
}

#[tokio::test]
async fn a_hanging_store_answers_unknown_in_bounded_time_and_keeps_the_entry() {
    let f = Fixture::new();
    let m = f.mirror_with(MirrorOptions {
        remote_timeout: Duration::from_millis(200),
        ..options()
    });
    f.write(&m, PAGE, &page("one")).await.unwrap();
    // The write lands, its reply is lost, and every read hangs.
    f.remote.push_fault(FakeFault::LoseReply);
    f.remote.hang_reads(true);
    let bounded = Duration::from_secs(5);
    let out = tokio::time::timeout(bounded, f.write(&m, PAGE, &page("two")))
        .await
        .expect("the write must not hang on the reads");
    assert!(matches!(out, Err(StoreError::Unavailable(_))), "{out:?}");
    assert_eq!(m.journal().unwrap()[0].stage, Stage::Reserved);
    // The page stays reserved; the next write's settling is bounded too.
    let out = tokio::time::timeout(bounded, f.write(&m, PAGE, &page("three")))
        .await
        .expect("the write must not hang on the reads");
    assert!(
        matches!(&out, Err(StoreError::Unavailable(msg)) if msg.contains("still unknown")),
        "{out:?}"
    );
    let summary = tokio::time::timeout(bounded, m.recover(f.lane.as_ref(), &f.gate))
        .await
        .expect("recovery must not hang on the reads")
        .unwrap();
    assert_eq!(summary.pending, [PAGE]);
    f.remote.hang_reads(false);
    let summary = m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    assert_eq!(summary.finalised, [PAGE]);
    assert_settled_at(&f, &m, &page("two")).await;
}

#[tokio::test]
async fn relation_targets_are_not_reserved_yet() {
    // Pins the current behaviour (docs/spec/storage.md, "Not built yet"):
    // only the written page is reserved, not the pages its relations name.
    let f = Arc::new(Fixture::new());
    let m = Arc::new(f.mirror());
    f.write(&m, OTHER, &page("other")).await.unwrap();
    f.write(&m, PAGE, &page("one")).await.unwrap();
    let hold = f.remote.hold_next(HoldPoint::BeforeApply);
    let (f2, m2) = (Arc::clone(&f), Arc::clone(&m));
    let linking = page("links to [[customer::other]]");
    let a = tokio::spawn(async move { f2.write(&m2, PAGE, &linking).await });
    hold.arrived().await;
    f.write(&m, OTHER, &page("other, changed")).await.unwrap();
    hold.release();
    a.await.unwrap().unwrap();
}

const BETA: &str = "markdown/instances/customer/beta.md";

/// [`leave_an_unknown_outcome`] for a write of `content` to `page`.
async fn leave_an_unknown_outcome_of(f: &Fixture, m: &Mirror, page_id: &str, content: &str) {
    f.remote.push_fault(FakeFault::LoseReply);
    let hold = f.remote.hold_next(HoldPoint::AfterApply);
    let remote = Arc::clone(&f.remote);
    tokio::spawn(async move {
        hold.arrived().await;
        remote.set_reachable(false);
        hold.release();
    });
    let out = f.write(m, page_id, content).await;
    assert!(matches!(out, Err(StoreError::Unavailable(_))), "{out:?}");
    f.remote.set_reachable(true);
}

/// A recovery takes its list of entries once. Entry X (another page, outcome
/// unknown) is first and its versions read hangs; meanwhile the live write P
/// in the same list finishes and deletes its row. Recovery must not reserve
/// P's page for the finished entry (the page would answer "still unknown"
/// until a restart).
#[tokio::test]
async fn a_recovery_with_a_stale_list_leaves_a_finished_write_s_page_writable() {
    let f = Arc::new(Fixture::new());
    let m = Arc::new(f.mirror_with(MirrorOptions {
        remote_timeout: Duration::from_millis(800),
        ..options()
    }));
    f.write(&m, OTHER, &page("other")).await.unwrap();
    leave_an_unknown_outcome_of(&f, &m, OTHER, &page("other, two")).await;
    let hold = f.remote.hold_next(HoldPoint::BeforeApply);
    let (f2, m2) = (Arc::clone(&f), Arc::clone(&m));
    let p = tokio::spawn(async move { f2.write(&m2, PAGE, &page("P")).await });
    hold.arrived().await;
    f.remote.hang_reads(true);
    let (f3, m3) = (Arc::clone(&f), Arc::clone(&m));
    let recovery = tokio::spawn(async move { m3.recover(f3.lane.as_ref(), &f3.gate).await });
    tokio::time::sleep(Duration::from_millis(150)).await;
    hold.release();
    p.await.unwrap().unwrap();
    f.remote.hang_reads(false);
    recovery.await.unwrap().unwrap();
    f.write(&m, PAGE, &page("after"))
        .await
        .expect("the page of a finished write stays writable");
    assert_eq!(
        f.lane.read(PAGE).await.as_deref(),
        Some(page("after").as_str())
    );
    assert_eq!(
        f.remote.head_body(&remote_key(REMOTE)),
        Some(Bytes::from(page("after")))
    );
}

/// The same stale list, and a new write of a third page takes the next entry
/// id. Recovery must not take that write's journal row for the finished
/// entry it listed: the row stays until its own write settles it.
#[tokio::test]
async fn a_recovery_with_a_stale_list_never_settles_another_write_s_entry() {
    let f = Arc::new(Fixture::new());
    let m = Arc::new(f.mirror_with(MirrorOptions {
        remote_timeout: Duration::from_millis(800),
        ..options()
    }));
    f.write(&m, OTHER, &page("other")).await.unwrap();
    leave_an_unknown_outcome_of(&f, &m, OTHER, &page("other, two")).await;
    let hold = f.remote.hold_next(HoldPoint::BeforeApply);
    let (f2, m2) = (Arc::clone(&f), Arc::clone(&m));
    let p = tokio::spawn(async move { f2.write(&m2, PAGE, &page("P")).await });
    hold.arrived().await;
    f.remote.hang_reads(true);
    let (f3, m3) = (Arc::clone(&f), Arc::clone(&m));
    let recovery = tokio::spawn(async move { m3.recover(f3.lane.as_ref(), &f3.gate).await });
    tokio::time::sleep(Duration::from_millis(150)).await;
    hold.release();
    p.await.unwrap().unwrap();
    // Q, a write of a third page, is in flight when recovery reaches P.
    let hold_q = f.remote.hold_next(HoldPoint::BeforeApply);
    let (f4, m4) = (Arc::clone(&f), Arc::clone(&m));
    let q = tokio::spawn(async move { f4.write(&m4, BETA, &page("Q")).await });
    hold_q.arrived().await;
    let q_entry = m
        .journal()
        .unwrap()
        .into_iter()
        .find(|e| e.page_id == BETA)
        .expect("Q's journal entry");
    f.remote.hang_reads(false);
    recovery.await.unwrap().unwrap();
    assert_eq!(
        m.journal().unwrap().into_iter().find(|e| e.page_id == BETA),
        Some(q_entry),
        "recovery settled or changed the entry of a write in flight"
    );
    hold_q.release();
    q.await.unwrap().unwrap();
    assert_eq!(f.lane.read(BETA).await.as_deref(), Some(page("Q").as_str()));
    assert_eq!(f.lane.read(PAGE).await.as_deref(), Some(page("P").as_str()));
}

/// Entry ids are never reused, even after the newest entry was deleted.
#[tokio::test]
async fn journal_entry_ids_are_never_reused() {
    let f = Fixture::new();
    let m = f.mirror();
    f.write(&m, PAGE, &page("one")).await.unwrap();
    leave_an_unknown_outcome(&f, &m).await;
    let first = m.journal().unwrap()[0].entry_id;
    m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    assert!(m.journal().unwrap().is_empty());
    leave_an_unknown_outcome_of(&f, &m, PAGE, &page("three")).await;
    let second = m.journal().unwrap()[0].entry_id;
    assert!(second > first, "{second} reuses an id at or below {first}");
    // And across a reopen.
    drop(m);
    let m = f.mirror();
    m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    leave_an_unknown_outcome_of(&f, &m, PAGE, &page("four")).await;
    let third = m.journal().unwrap()[0].entry_id;
    assert!(third > second, "{third} reuses an id at or below {second}");
}

/// A late landing whose finalise fails part-way (after the ledger, before
/// the journal entry is closed) keeps its page reserved; a newer write then
/// settles it first, and the accepted state never moves backwards.
#[tokio::test]
async fn a_failed_finalise_of_a_late_landing_never_rolls_a_newer_write_back() {
    let f = Fixture::new();
    let m = f.mirror_with(no_retry());
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.remote.push_fault(FakeFault::CommitLate);
    assert!(f.write(&m, PAGE, &page("two")).await.is_err());
    assert_eq!(f.remote.land_late(), 1);
    m.fail_next_journal_close();
    let summary = m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    assert_eq!(summary.pending, [PAGE], "{summary:?}");
    // The newer write lands on top of "two".
    f.write(&m, PAGE, &page("three"))
        .await
        .expect("the newer write lands once the late landing is settled");
    m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    assert_settled_at(&f, &m, &page("three")).await;
    assert!(m.journal().unwrap().is_empty());
}

/// A recovered entry is finalised only while the ledger still stands at its
/// base (or already at its result). Here the ledger moved on behind the
/// entry's back (reservations live in memory: a reopened mirror has none
/// until it recovers): it is abandoned as overtaken, not applied.
#[tokio::test]
async fn recovery_does_not_finalise_an_entry_whose_base_the_ledger_left() {
    let f = Fixture::new();
    let m = f.mirror_with(no_retry());
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.remote.push_fault(FakeFault::CommitLate);
    assert!(f.write(&m, PAGE, &page("two")).await.is_err());
    assert_eq!(f.remote.land_late(), 1);
    m.fail_next_journal_close();
    m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    drop(m);
    // Reopened, and "three" lands before the reopened mirror recovers.
    let m = f.mirror_with(no_retry());
    f.write(&m, PAGE, &page("three")).await.unwrap();
    m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    assert_settled_at(&f, &m, &page("three")).await;
}

/// A write whose future is dropped (a client that disconnects) after the
/// remote store applied it hands its entry to recovery: no restart needed.
#[tokio::test]
async fn a_cancelled_write_is_settled_by_recovery_without_a_restart() {
    let f = Arc::new(Fixture::new());
    let m = Arc::new(f.mirror());
    f.write(&m, PAGE, &page("one")).await.unwrap();
    let hold = f.remote.hold_next(HoldPoint::AfterApply);
    let (f2, m2) = (Arc::clone(&f), Arc::clone(&m));
    let write = tokio::spawn(async move { f2.write(&m2, PAGE, &page("two")).await });
    hold.arrived().await;
    write.abort();
    assert!(write.await.unwrap_err().is_cancelled());
    let summary = m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    assert_eq!(summary.finalised, [PAGE], "{summary:?}");
    assert_settled_at(&f, &m, &page("two")).await;
    f.write(&m, PAGE, &page("three")).await.unwrap();
    assert_settled_at(&f, &m, &page("three")).await;
}

/// A recovery whose future is dropped mid-way releases its claim.
#[tokio::test]
async fn a_cancelled_recovery_releases_its_claim() {
    let f = Arc::new(Fixture::new());
    let m = Arc::new(f.mirror());
    f.write(&m, PAGE, &page("one")).await.unwrap();
    leave_an_unknown_outcome(&f, &m).await;
    f.remote.hang_reads(true);
    let (f2, m2) = (Arc::clone(&f), Arc::clone(&m));
    let recovery = tokio::spawn(async move { m2.recover(f2.lane.as_ref(), &f2.gate).await });
    tokio::time::sleep(Duration::from_millis(150)).await;
    recovery.abort();
    let _ = recovery.await;
    f.remote.hang_reads(false);
    let summary = m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    assert_eq!(summary.finalised, [PAGE], "{summary:?}");
    assert_settled_at(&f, &m, &page("two")).await;
}

/// A write of a page whose earlier entry the sweep holds claimed (its read
/// hangs) does not settle it twice: it is answered "still unknown".
#[tokio::test]
async fn a_write_while_the_sweep_holds_the_claim_is_answered_still_unknown() {
    let f = Arc::new(Fixture::new());
    let m = Arc::new(f.mirror_with(MirrorOptions {
        remote_timeout: Duration::from_secs(2),
        ..options()
    }));
    f.write(&m, PAGE, &page("one")).await.unwrap();
    leave_an_unknown_outcome(&f, &m).await;
    f.remote.hang_reads(true);
    let (f2, m2) = (Arc::clone(&f), Arc::clone(&m));
    let sweep = tokio::spawn(async move { m2.recover(f2.lane.as_ref(), &f2.gate).await });
    tokio::time::sleep(Duration::from_millis(150)).await;
    let out = f.write(&m, PAGE, &page("three")).await;
    assert!(
        matches!(&out, Err(StoreError::Unavailable(msg)) if msg.contains("still unknown")),
        "{out:?}"
    );
    // The sweep's read times out while the store still hangs.
    let summary = sweep.await.unwrap().unwrap();
    assert_eq!(summary.pending, [PAGE], "{summary:?}");
    f.remote.hang_reads(false);
    let summary = m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    assert_eq!(summary.finalised, [PAGE], "{summary:?}");
    assert_settled_at(&f, &m, &page("two")).await;
}

/// A create that finds a file someone else made at the path records the
/// page as a problem in the ledger instead of leaving no trace.
#[tokio::test]
async fn a_create_colliding_with_someone_else_s_file_is_recorded_as_a_problem() {
    let f = Fixture::new();
    let m = f.mirror();
    f.remote
        .edit(&remote_key(REMOTE), page("theirs"), Some("store:someone"));
    let out = f.write(&m, PAGE, &page("ours")).await;
    assert!(matches!(out, Err(StoreError::Changed(_))), "{out:?}");
    let row = m.ledger_entry(PAGE).unwrap().expect("a ledger row");
    assert_eq!(row.state, FileState::Problem);
    assert_eq!(row.observed_version, "1");
    assert_eq!(row.observed_sha256, sha256_hex(page("theirs").as_bytes()));
    assert_eq!(f.lane.read(PAGE).await, None);
    let out = f.write(&m, PAGE, &page("ours")).await;
    assert!(matches!(out, Err(StoreError::Changed(_))), "{out:?}");
}

/// A remote version larger than the configured limit is not read: the page
/// is recorded as a problem and nothing is saved as an observation.
#[tokio::test]
async fn a_remote_version_above_the_size_limit_is_not_read() {
    let f = Fixture::new();
    let m = f.mirror_with(MirrorOptions {
        max_remote_bytes: 256,
        ..options()
    });
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.remote
        .edit(&remote_key(REMOTE), "x".repeat(4096), Some("store:someone"));
    let out = f.write(&m, PAGE, &page("ours")).await;
    assert!(matches!(out, Err(StoreError::Changed(_))), "{out:?}");
    let row = m.ledger_entry(PAGE).unwrap().unwrap();
    assert_eq!(row.state, FileState::Problem);
    assert_eq!(row.observed_version, "2");
    assert_eq!(m.observations().count(PAGE, &row.remote_id), 0);
}

/// A remote version whose size the store does not report is treated as
/// above the limit (fail closed): not read, the page is recorded as a
/// problem, and nothing is saved as an observation.
#[tokio::test]
async fn a_remote_version_without_a_size_is_not_read() {
    let f = Fixture::new();
    let m = f.mirror();
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.remote
        .edit_without_size(&remote_key(REMOTE), page("theirs"), Some("store:someone"));
    let out = f.write(&m, PAGE, &page("ours")).await;
    assert!(matches!(out, Err(StoreError::Changed(_))), "{out:?}");
    let row = m.ledger_entry(PAGE).unwrap().unwrap();
    assert_eq!(row.state, FileState::Problem);
    assert_eq!(row.observed_version, "2");
    assert_eq!(m.observations().count(PAGE, &row.remote_id), 0);
}

/// A late landing whose finalise fails before it moved the entry (here: the
/// later version's bytes cannot be saved as an observation) keeps its page
/// reserved. The entry must not expire with the page still reserved: once
/// the fault is gone, recovery settles it and the page answers like any
/// other, not "still unknown" until a restart.
#[tokio::test]
async fn a_late_landing_that_holds_its_page_never_outlives_its_journal_row() {
    let f = Fixture::new();
    let keep = Duration::from_millis(1500);
    let m = f.mirror_with(MirrorOptions {
        abandoned_keep: keep,
        ..no_retry()
    });
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.remote.push_fault(FakeFault::CommitLate);
    assert!(f.write(&m, PAGE, &page("two")).await.is_err());
    assert_eq!(m.journal().unwrap()[0].stage, Stage::Abandoned);
    assert_eq!(f.remote.land_late(), 1);
    // Someone edits on top of the late landing: recovery saves that version
    // as an observation before it finalises, and the save fails.
    f.remote
        .edit(&remote_key(REMOTE), page("theirs"), Some("store:someone"));
    let observations = m.observations().root().to_path_buf();
    std::fs::create_dir_all(observations.parent().unwrap()).unwrap();
    std::fs::write(&observations, b"not a directory").unwrap();
    let summary = m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    assert_eq!(summary.pending, [PAGE], "{summary:?}");
    // Past the abandoned entries' keep time, with the fault gone.
    tokio::time::sleep(keep + Duration::from_millis(200)).await;
    std::fs::remove_file(&observations).unwrap();
    let summary = m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    assert_eq!(summary.finalised, [PAGE], "{summary:?}");
    assert!(m.journal().unwrap().is_empty());
    assert_eq!(
        f.lane.read(PAGE).await.as_deref(),
        Some(page("two").as_str())
    );
    let row = m.ledger_entry(PAGE).unwrap().unwrap();
    assert_eq!(row.state, FileState::Edited);
    assert_eq!(row.observed_version, "3");
    // The direct edit locks the page (changed); it is not "still unknown".
    let out = f.write(&m, PAGE, &page("three")).await;
    assert!(matches!(out, Err(StoreError::Changed(_))), "{out:?}");
}

/// A concurrent recovery expires an abandoned entry (its expiry does not
/// take the gate) after another recovery checked the row and took the page
/// for its late landing, before it moved the entry out of `Abandoned`. The
/// late landing then finds no row to move: it lets go of the page instead of
/// holding it for a row that no longer exists, and the page answers like any
/// other, not "still unknown" until a restart.
#[tokio::test]
async fn a_late_landing_whose_row_expires_after_the_take_lets_go_of_its_page() {
    let f = Arc::new(Fixture::new());
    let keep = Duration::from_millis(1500);
    let taken = Arc::new(tokio::sync::Notify::new());
    let go = Arc::new(tokio::sync::Notify::new());
    let hook: StepHook = {
        let (taken, go) = (Arc::clone(&taken), Arc::clone(&go));
        Arc::new(move |step| {
            let (taken, go) = (Arc::clone(&taken), Arc::clone(&go));
            Box::pin(async move {
                if step == MirrorStep::LateLandingTaken {
                    taken.notify_one();
                    go.notified().await;
                }
            })
        })
    };
    let m = Arc::new(
        f.mirror_with(MirrorOptions {
            abandoned_keep: keep,
            ..no_retry()
        })
        .with_hook(hook),
    );
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.remote.push_fault(FakeFault::CommitLate);
    assert!(f.write(&m, PAGE, &page("two")).await.is_err());
    assert_eq!(m.journal().unwrap()[0].stage, Stage::Abandoned);
    assert_eq!(f.remote.land_late(), 1);
    // A later version on top, whose bytes cannot be saved: the late
    // landing's finalise fails after the take.
    f.remote
        .edit(&remote_key(REMOTE), page("theirs"), Some("store:someone"));
    let observations = m.observations().root().to_path_buf();
    std::fs::create_dir_all(observations.parent().unwrap()).unwrap();
    std::fs::write(&observations, b"not a directory").unwrap();
    // Recovery A lists the entry inside its keep time and stops after the
    // take, holding the gate.
    let (f2, m2) = (Arc::clone(&f), Arc::clone(&m));
    let a = tokio::spawn(async move { m2.recover(f2.lane.as_ref(), &f2.gate).await });
    taken.notified().await;
    // Past the keep time, recovery B expires the row without the gate.
    tokio::time::sleep(keep + Duration::from_millis(200)).await;
    let summary = m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    assert_eq!(summary.expired, 1, "{summary:?}");
    assert!(m.journal().unwrap().is_empty());
    go.notify_one();
    let summary = a.await.unwrap().unwrap();
    assert!(summary.pending.is_empty(), "{summary:?}");
    std::fs::remove_file(&observations).unwrap();
    // The page is not held for the vanished row.
    let out = f.write(&m, PAGE, &page("three")).await;
    assert!(matches!(out, Err(StoreError::Changed(_))), "{out:?}");
}

// ── Store proposals ──────────────────────────────────────────────────────

impl Fixture {
    /// A decision on the open store proposal `draft` of `PAGE`: accept
    /// unchanged (`Adopt`), accept with `changed` bytes, or reject (the lane's
    /// accepted bytes written back).
    async fn decide_proposal(
        &self,
        mirror: &Mirror,
        draft: &str,
        decision: Decision<'_>,
    ) -> Result<(), StoreError> {
        let proposal = self
            .lane
            .proposals()
            .into_iter()
            .find(|p| p.id == draft)
            .expect("a filed proposal");
        let base = self.lane.sha(PAGE).await;
        let accepted = self.lane.read(PAGE).await.unwrap_or_default();
        let draft_sha = sha256_hex(proposal.content.as_bytes());
        let (content, operation, kind) = match decision {
            Decision::Accept => (
                proposal.content.clone(),
                Operation::Accept,
                JournalKind::Adopt,
            ),
            Decision::AcceptWith(c) => (
                c.to_owned(),
                Operation::AcceptWithChanges,
                JournalKind::Proposal,
            ),
            Decision::Reject => (accepted, Operation::Reject, JournalKind::Proposal),
        };
        let guard = self.gate.lock().await;
        let req = WriteRequest {
            page_id: PAGE,
            content: &content,
            base_sha256: base.as_deref(),
            principal: Some("reviewer"),
            operation: Some(operation),
            draft_id: Some(draft),
            draft_sha256: Some(&draft_sha),
            reviewer: Some("reviewer"),
            reason: Some("approved"),
            kind,
            ..WriteRequest::default()
        };
        let (_guard, out) = mirror
            .write_sequence(&self.gate, guard, &req, self.lane.as_ref())
            .await;
        out.map(|_| ()).map_err(|e| match e {
            MirrorError::Store(e) => e,
            other => StoreError::Io(std::io::Error::other(other.to_string())),
        })
    }
}

#[derive(Clone, Copy)]
enum Decision<'a> {
    Accept,
    AcceptWith(&'a str),
    Reject,
}

/// "one" accepted, then a direct edit by `editor` found online by a write.
async fn edited(f: &Fixture, m: &Mirror, editor: Option<&str>) {
    f.write(m, PAGE, &page("one")).await.unwrap();
    f.remote.edit(&remote_key(REMOTE), page("theirs"), editor);
    let out = f.write(m, PAGE, &page("ours")).await;
    assert!(matches!(out, Err(StoreError::Changed(_))), "{out:?}");
}

#[tokio::test]
async fn a_direct_edit_found_online_is_filed_as_a_store_proposal_with_its_editors() {
    let f = Fixture::new();
    let m = f.mirror();
    edited(&f, &m, Some("store:someone")).await;
    let proposals = f.lane.proposals();
    assert_eq!(proposals.len(), 1, "{proposals:?}");
    let p = &proposals[0];
    assert_eq!(
        (p.page.as_str(), p.content.as_str()),
        (PAGE, page("theirs").as_str())
    );
    assert_eq!(p.editors, ["store:someone"]);
    assert!(p.complete);
    let row = m.ledger_entry(PAGE).unwrap().unwrap();
    assert_eq!(row.open_proposal.as_deref(), Some("p1"));
    assert_eq!(row.state, FileState::Edited);
    // Filing again is idempotent: the open proposal holds these bytes.
    assert_eq!(
        m.file_proposal(&f.gate, PAGE, f.lane.as_ref())
            .await
            .unwrap()
            .as_deref(),
        Some("p1")
    );
    assert_eq!(f.lane.proposals().len(), 1);
}

#[tokio::test]
async fn accepting_a_store_proposal_unchanged_takes_it_over_without_a_remote_write() {
    let f = Fixture::new();
    let m = f.mirror();
    edited(&f, &m, Some("store:someone")).await;
    let calls = f.remote.write_calls();
    f.decide_proposal(&m, "p1", Decision::Accept).await.unwrap();
    assert_eq!(f.remote.write_calls(), calls, "no remote write");
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("theirs"));
    assert_eq!(f.lane.decided(), [decision("p1")]);
    let row = m.ledger_entry(PAGE).unwrap().unwrap();
    assert_eq!(row.state, FileState::InStep);
    assert_eq!(row.accepted_version, "2");
    assert_eq!(row.write_base, "2");
    assert_eq!(row.accepted_sha256, sha256_hex(page("theirs").as_bytes()));
    assert!(row.open_proposal.is_none() && row.editors.is_empty());
    assert!(
        m.journal()
            .unwrap()
            .iter()
            .all(|e| e.stage == Stage::Abandoned),
        "only the refused write's entry is kept"
    );
    // The page is writable again, based on the accepted version.
    f.write(&m, PAGE, &page("three")).await.unwrap();
    assert_settled_at(&f, &m, &page("three")).await;
}

#[tokio::test]
async fn accepting_with_changes_writes_back_conditional_on_the_version_the_reviewer_saw() {
    let f = Fixture::new();
    let m = f.mirror();
    edited(&f, &m, Some("store:someone")).await;
    f.decide_proposal(&m, "p1", Decision::AcceptWith(&page("corrected")))
        .await
        .unwrap();
    assert_eq!(
        f.remote.head_body(&remote_key(REMOTE)),
        Some(Bytes::from(page("corrected")))
    );
    assert_eq!(f.remote.version_count(&remote_key(REMOTE)), 3);
    assert_settled_at(&f, &m, &page("corrected")).await;
    assert_eq!(f.lane.decided(), [decision("p1")]);
    let row = m.ledger_entry(PAGE).unwrap().unwrap();
    assert!(row.open_proposal.is_none());
}

#[tokio::test]
async fn rejecting_a_store_proposal_writes_the_accepted_version_back() {
    let f = Fixture::new();
    let m = f.mirror();
    edited(&f, &m, Some("store:someone")).await;
    f.decide_proposal(&m, "p1", Decision::Reject).await.unwrap();
    assert_eq!(
        f.remote.head_body(&remote_key(REMOTE)),
        Some(Bytes::from(page("one"))),
        "the accepted version is the remote head again"
    );
    assert_eq!(f.remote.version_count(&remote_key(REMOTE)), 3);
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("one"));
    let journal_decisions = f.lane.decided();
    assert_eq!(journal_decisions, [decision("p1")]);
    let row = m.ledger_entry(PAGE).unwrap().unwrap();
    assert_eq!(row.state, FileState::InStep);
    assert_eq!(row.accepted_version, "3");
    assert_eq!(row.accepted_sha256, sha256_hex(page("one").as_bytes()));
    assert!(row.open_proposal.is_none());
    f.write(&m, PAGE, &page("two")).await.unwrap();
    assert_settled_at(&f, &m, &page("two")).await;
}

/// The file changed again before the reviewer decided: the decision is
/// refused (nothing written), the newer version replaces the proposal and the
/// editors of both versions are kept.
#[tokio::test]
async fn a_proposal_changed_again_before_review_is_replaced_and_keeps_every_editor() {
    for decision in [Decision::Reject, Decision::AcceptWith("x")] {
        let f = Fixture::new();
        let m = f.mirror();
        edited(&f, &m, Some("store:alice")).await;
        f.remote
            .edit(&remote_key(REMOTE), page("theirs again"), None);
        let out = f.decide_proposal(&m, "p1", decision).await;
        assert!(matches!(out, Err(StoreError::Changed(_))), "{out:?}");
        assert_eq!(f.lane.read(PAGE).await.unwrap(), page("one"));
        assert_eq!(f.remote.version_count(&remote_key(REMOTE)), 3);
        let proposals = f.lane.proposals();
        assert_eq!(proposals.len(), 2, "{proposals:?}");
        assert_eq!(proposals[1].content, page("theirs again"));
        assert_eq!(proposals[1].replaced.as_deref(), Some("p1"));
        assert_eq!(proposals[1].editors, ["store:alice"]);
        assert!(!proposals[1].complete, "the second version has no author");
        let row = m.ledger_entry(PAGE).unwrap().unwrap();
        assert_eq!(row.observed_version, "3");
        assert_eq!(row.editors, ["store:alice"]);
        assert!(!row.editors_complete);
        assert_eq!(row.open_proposal.as_deref(), Some("p2"));
        // The replaced proposal can no longer be decided.
        let out = f.decide_proposal(&m, "p1", Decision::Accept).await;
        assert!(matches!(out, Err(StoreError::Changed(_))), "{out:?}");
        f.decide_proposal(&m, "p2", Decision::Accept).await.unwrap();
        assert_settled_at(&f, &m, &page("theirs again")).await;
    }
}

#[tokio::test]
async fn a_decision_on_a_proposal_the_page_is_not_locked_by_is_refused() {
    let f = Fixture::new();
    let m = f.mirror();
    f.write(&m, PAGE, &page("one")).await.unwrap();
    let guard = f.gate.lock().await;
    let content = page("one");
    let req = WriteRequest {
        page_id: PAGE,
        content: &content,
        base_sha256: Some(&sha256_hex(content.as_bytes())),
        operation: Some(Operation::Accept),
        draft_id: Some("p1"),
        draft_sha256: Some(&sha256_hex(content.as_bytes())),
        kind: JournalKind::Adopt,
        ..WriteRequest::default()
    };
    let (_g, out) = m
        .write_sequence(&f.gate, guard, &req, f.lane.as_ref())
        .await;
    assert!(
        matches!(out, Err(MirrorError::Store(StoreError::Changed(_)))),
        "{out:?}"
    );
    assert!(m.journal().unwrap().is_empty());
}

#[tokio::test]
async fn bytes_that_are_not_a_page_make_the_row_a_problem() {
    let f = Fixture::new();
    let m = f.mirror();
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.remote
        .edit(&remote_key(REMOTE), "not a page", Some("store:someone"));
    assert!(f.write(&m, PAGE, &page("ours")).await.is_err());
    assert!(f.lane.proposals().is_empty());
    assert_eq!(
        m.ledger_entry(PAGE).unwrap().unwrap().state,
        FileState::Problem
    );
    let f = Fixture::new();
    let m = f.mirror();
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.remote.edit(
        &remote_key(REMOTE),
        vec![0xff_u8, 0xfe, 0x00],
        Some("store:someone"),
    );
    assert!(f.write(&m, PAGE, &page("ours")).await.is_err());
    assert_eq!(
        m.ledger_entry(PAGE).unwrap().unwrap().state,
        FileState::Problem,
        "not text"
    );
}

/// A kill at each step of accepting (unchanged, with changes) and of
/// rejecting a store proposal is finished or abandoned by recovery, never
/// half-done.
#[tokio::test]
async fn recovery_finishes_or_abandons_a_killed_decision_on_a_store_proposal() {
    #[derive(Clone, Copy, Debug)]
    enum Want {
        Undecided,
        Decided,
    }
    let cases: Vec<(&str, Decision<'static>, Crash, Want)> = vec![
        (
            "accept",
            Decision::Accept,
            Crash::Step(MirrorStep::Reserved),
            Want::Decided,
        ),
        (
            "accept",
            Decision::Accept,
            Crash::Step(MirrorStep::WorkingCopyApplied),
            Want::Decided,
        ),
        (
            "reject",
            Decision::Reject,
            Crash::Step(MirrorStep::Reserved),
            Want::Undecided,
        ),
        (
            "reject",
            Decision::Reject,
            Crash::RemoteAfterApply,
            Want::Decided,
        ),
        (
            "reject",
            Decision::Reject,
            Crash::Step(MirrorStep::RemoteDone),
            Want::Decided,
        ),
        (
            "reject",
            Decision::Reject,
            Crash::Step(MirrorStep::WorkingCopyApplied),
            Want::Decided,
        ),
        (
            "with",
            Decision::AcceptWith("fixed"),
            Crash::Step(MirrorStep::Reserved),
            Want::Undecided,
        ),
        (
            "with",
            Decision::AcceptWith("fixed"),
            Crash::RemoteAfterApply,
            Want::Decided,
        ),
        (
            "with",
            Decision::AcceptWith("fixed"),
            Crash::Step(MirrorStep::WorkingCopyApplied),
            Want::Decided,
        ),
    ];
    for (name, decision, crash, want) in cases {
        let f = Fixture::new();
        {
            let m = f.mirror();
            edited(&f, &m, Some("store:someone")).await;
        }
        {
            let m = match crash {
                Crash::Step(step) => f.mirror_with_hook(park_at(step)),
                Crash::RemoteAfterApply => {
                    f.remote
                        .park_at(HoldPoint::AfterApply, f.dir.path().join("parked"));
                    f.mirror()
                }
            };
            let out = tokio::time::timeout(
                Duration::from_millis(500),
                f.decide_proposal(&m, "p1", decision),
            )
            .await;
            assert!(out.is_err(), "[{name} {crash:?}] stopped mid-sequence");
        }
        f.remote.clear_hold();
        let m = f.mirror();
        m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
        let row = m.ledger_entry(PAGE).unwrap().unwrap();
        let lane = f.lane.read(PAGE).await.unwrap();
        match want {
            Want::Undecided => {
                assert_eq!(lane, page("one"), "[{name} {crash:?}]");
                assert_eq!(row.state, FileState::Edited, "[{name} {crash:?}]");
                assert_eq!(
                    row.open_proposal.as_deref(),
                    Some("p1"),
                    "[{name} {crash:?}]"
                );
                assert!(f.lane.decided().is_empty(), "[{name} {crash:?}]");
            }
            Want::Decided => {
                let expect = match decision {
                    Decision::Accept => page("theirs"),
                    Decision::AcceptWith(c) => c.to_owned(),
                    Decision::Reject => page("one"),
                };
                assert_eq!(lane, expect, "[{name} {crash:?}]");
                assert_eq!(row.state, FileState::InStep, "[{name} {crash:?}]");
                assert!(row.open_proposal.is_none(), "[{name} {crash:?}]");
                assert_eq!(f.lane.decided(), [decision_of("p1")], "[{name} {crash:?}]");
                assert_eq!(
                    f.remote.head_body(&remote_key(REMOTE)),
                    Some(Bytes::from(expect.clone())),
                    "[{name} {crash:?}]"
                );
                assert!(
                    m.journal()
                        .unwrap()
                        .iter()
                        .all(|e| e.stage == Stage::Abandoned),
                    "[{name} {crash:?}]"
                );
            }
        }
    }
}

fn decision_of(draft: &str) -> (String, String, String) {
    decision(draft)
}

/// Decision 2: a write whose draft was discarded (or rejected) after it was
/// abandoned, and that then lands late, is not finalised as accepted: it is a
/// direct edit and becomes a store proposal.
#[tokio::test]
async fn a_late_landing_of_a_discarded_draft_becomes_a_store_proposal() {
    let f = Fixture::new();
    let m = f.mirror_with(no_retry());
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.remote.push_fault(FakeFault::CommitLate);
    let out = f.write_draft(&m, PAGE, &page("two"), Some("d7")).await;
    assert!(matches!(out, Err(StoreError::Unavailable(_))), "{out:?}");
    // The reviewer discards the draft; then the write lands.
    f.lane.closed.lock().unwrap().push("d7".to_owned());
    assert_eq!(f.remote.land_late(), 1);
    let summary = m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    assert!(summary.finalised.is_empty(), "{summary:?}");
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("one"));
    assert!(f.lane.decided().is_empty(), "the discard stands");
    let row = m.ledger_entry(PAGE).unwrap().unwrap();
    assert_eq!(row.state, FileState::Edited);
    assert_eq!(row.accepted_version, "1");
    assert_eq!(row.observed_version, "2");
    let proposals = f.lane.proposals();
    assert_eq!(proposals.len(), 1, "{proposals:?}");
    assert_eq!(proposals[0].content, page("two"));
    assert_eq!(row.open_proposal.as_deref(), Some("p1"));
    assert_eq!(m.pending_count().unwrap(), 0, "nothing left to watch");
}

/// The gateway's own write is attributed to its own account in the remote
/// store: that is nobody's edit. A late landing of a discarded draft is a
/// proposal whose editors are not complete.
#[tokio::test]
async fn the_gateway_s_own_account_is_never_counted_as_an_editor() {
    let f = Fixture::new();
    let m = f.mirror_with(no_retry());
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.remote.push_fault(FakeFault::CommitLate);
    let out = f.write_draft(&m, PAGE, &page("two"), Some("d7")).await;
    assert!(matches!(out, Err(StoreError::Unavailable(_))), "{out:?}");
    f.lane.closed.lock().unwrap().push("d7".to_owned());
    assert_eq!(f.remote.land_late(), 1);
    m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    let proposals = f.lane.proposals();
    assert_eq!(proposals.len(), 1, "{proposals:?}");
    assert!(proposals[0].editors.is_empty(), "{proposals:?}");
    assert!(!proposals[0].complete, "{proposals:?}");
    // The refused draft's people and the write's principal are its authors.
    assert_eq!(proposals[0].authors, ["author-of-d7", "writer"]);
    let row = m.ledger_entry(PAGE).unwrap().unwrap();
    assert!(!row.editors_complete, "{row:?}");
    assert_eq!(row.authors, ["author-of-d7", "writer"]);
}

/// Recovery asks whether the late landing's draft is still open under the
/// gate: a discard that held the gate meanwhile wins.
#[tokio::test]
async fn a_discard_while_recovery_waits_for_the_gate_wins_over_the_late_landing() {
    let f = Fixture::new();
    let m = f.mirror_with(no_retry());
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.remote.push_fault(FakeFault::CommitLate);
    let out = f.write_draft(&m, PAGE, &page("two"), Some("d7")).await;
    assert!(matches!(out, Err(StoreError::Unavailable(_))), "{out:?}");
    assert_eq!(f.remote.land_late(), 1);
    // The discard holds the gate while recovery reads the remote store.
    let guard = f.gate.lock().await;
    let discard = async {
        tokio::time::sleep(Duration::from_millis(300)).await;
        f.lane.closed.lock().unwrap().push("d7".to_owned());
        drop(guard);
    };
    let (summary, ()) = tokio::join!(m.recover(f.lane.as_ref(), &f.gate), discard);
    let summary = summary.unwrap();
    assert!(summary.finalised.is_empty(), "{summary:?}");
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("one"));
    assert!(f.lane.decided().is_empty(), "the discard stands");
    let proposals = f.lane.proposals();
    assert_eq!(proposals.len(), 1, "{proposals:?}");
    assert_eq!(proposals[0].content, page("two"));
}

/// A direct edit whose filing failed leaves its page locked with no
/// proposal: the recovery sweep files it.
#[tokio::test]
async fn recovery_files_an_edited_page_that_has_no_proposal() {
    let f = Fixture::new();
    let m = f.mirror();
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.remote
        .edit(&remote_key(REMOTE), page("theirs"), Some("store:someone"));
    f.lane.file_failures.store(1, SeqCst);
    let out = f.write(&m, PAGE, &page("ours")).await;
    assert!(matches!(out, Err(StoreError::Changed(_))), "{out:?}");
    let row = m.ledger_entry(PAGE).unwrap().unwrap();
    assert_eq!(row.state, FileState::Edited);
    assert!(row.open_proposal.is_none(), "{row:?}");
    m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    let row = m.ledger_entry(PAGE).unwrap().unwrap();
    assert_eq!(row.open_proposal.as_deref(), Some("p1"), "{row:?}");
    assert_eq!(f.lane.proposals().len(), 1);
}

/// Announcing a decision fails after the page and the decision landed: the
/// write still answers success, the journal entry stays `decided` (holding no
/// page), and recovery announces it and deletes the entry.
#[tokio::test]
async fn a_decision_that_could_not_be_announced_lands_and_is_announced_by_recovery() {
    let f = Fixture::new();
    let m = f.mirror();
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.lane.announce_failures.store(1, SeqCst);
    f.write_draft(&m, PAGE, &page("two"), Some("d1"))
        .await
        .expect("the write and the decision stand");
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("two"));
    assert_eq!(f.lane.decided(), [decision("d1")]);
    assert!(f.lane.announced.lock().unwrap().is_empty());
    let journal = m.journal().unwrap();
    assert_eq!(journal.len(), 1, "{journal:?}");
    assert_eq!(journal[0].stage, Stage::Decided);
    assert_eq!(
        m.ledger_entry(PAGE).unwrap().unwrap().state,
        FileState::InStep
    );
    // The page is free: the next write lands.
    f.write(&m, PAGE, &page("three")).await.unwrap();
    let summary = m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    assert_eq!(summary.finalised, [PAGE], "{summary:?}");
    assert_eq!(*f.lane.announced.lock().unwrap(), ["d1"]);
    assert!(m.journal().unwrap().is_empty());
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("three"));
}

/// A version with the very bytes the file was in step with (a metadata edit
/// in the store) is no edit: a write that meets it is refused once (the head
/// moved), nothing is locked or filed, and the retry on the same base lands.
#[tokio::test]
async fn a_metadata_only_version_met_by_a_write_is_no_edit() {
    let f = Fixture::new();
    let m = f.mirror();
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.remote
        .edit(&remote_key(REMOTE), page("one"), Some("store:alice"));
    let first = f.write(&m, PAGE, &page("two")).await;
    assert!(matches!(first, Err(StoreError::Changed(_))), "{first:?}");
    let row = m.ledger_entry(PAGE).unwrap().unwrap();
    assert_eq!(row.state, FileState::InStep, "{row:?}");
    assert!(f.lane.proposals().is_empty());
    f.write(&m, PAGE, &page("two")).await.unwrap();
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("two"));
}
