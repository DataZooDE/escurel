//! The mirror's write sequence and its recovery, against the fake remote store
//! and a real `FsStore` working copy behind the sequencing guard.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use escurel_mirror::{
    FileState, Mirror, MirrorOptions, MirrorScope, MirrorStep, Operation, Stage, StepHook,
    WorkingCopy, WorkingCopyError, WriteRequest,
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
}

impl Lane {
    fn new(dir: &Path, scope: MirrorScope) -> Self {
        Self {
            store: SequencedLaneStore::new(
                Arc::new(FsStore::new(dir.to_path_buf())),
                Arc::new(move |p: &str| scope.is_mirrored(p)),
            ),
        }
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
        Mirror::open(
            &self.tenant_dir(),
            TENANT,
            scope(),
            Arc::clone(&self.remote) as _,
            options(),
        )
        .unwrap()
    }

    fn mirror_with_hook(&self, hook: StepHook) -> Mirror {
        self.mirror().with_hook(hook)
    }

    /// One write of `content` to `page`, based on what the lane holds now.
    async fn write(&self, mirror: &Mirror, page: &str, content: &str) -> Result<(), StoreError> {
        let base = self.lane.sha(page).await;
        let guard = self.gate.lock().await;
        let req = WriteRequest {
            page_id: page,
            content,
            base_sha256: base.as_deref(),
            principal: Some("writer"),
            ..WriteRequest::default()
        };
        let (_guard, out) = mirror
            .write_sequence(&self.gate, guard, &req, self.lane.as_ref())
            .await;
        out.map(|_| ())
    }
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
    assert!(matches!(out, Err(StoreError::Changed(_))), "{out:?}");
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
        Some("someone"),
    );
    let out = f.write(&m, PAGE, &page("ours")).await;
    assert!(matches!(out, Err(StoreError::Changed(_))), "{out:?}");
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("one"));
    let journal = m.journal().unwrap();
    assert_eq!(journal.len(), 1);
    assert_eq!(journal[0].stage, Stage::Abandoned, "kept, marked abandoned");
    assert_eq!(journal[0].canonical, page("ours").into_bytes());
    // The reservation was released: the next write is refused by the store
    // again, not by a reservation.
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
    assert_eq!(m.pending_count(), 1);
    // The page stays reserved: the next write first tries to settle the
    // earlier one, cannot read the store either, and is answered unavailable.
    let out = f.write(&m, PAGE, &page("three")).await;
    assert!(
        matches!(&out, Err(StoreError::Unavailable(msg)) if msg.contains("still unknown")),
        "the page stays reserved: {out:?}"
    );
    assert_eq!(m.pending_count(), 1);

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
    let out = f
        .write(&m, "markdown/skills/customer.md", "---\nkind: skill\n---\n")
        .await;
    assert!(matches!(out, Err(StoreError::Io(_))), "{out:?}");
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
        let write = f.write(&m, PAGE, &two);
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
    assert_eq!(m.pending_count(), 0);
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
            Some("someone"),
        );
    })
    .await;
    assert_eq!(s.finalised, [PAGE]);
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("two"));
    let row = m.ledger_entry(PAGE).unwrap().unwrap();
    assert_eq!(row.accepted_version, "2");
    assert_eq!(row.observed_version, "3");
    assert_eq!(row.state, FileState::Edited);
    assert_eq!(row.editors, ["someone"]);
    assert!(row.editors_complete);
    assert_eq!(
        m.observations().load(PAGE, "3").unwrap(),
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
    assert_eq!(m.observations().count(PAGE), 1);
}

#[tokio::test]
async fn an_original_file_is_created_once_under_originals() {
    let f = Fixture::new();
    let m = f.mirror();
    let meta = m
        .put_original(PAGE, "offer:v1.pdf", Bytes::from_static(b"%PDF"), None)
        .await
        .unwrap();
    assert_eq!(meta.file.key.path(), "originals/offer_v1.pdf");
    let rows = m.ledger().unwrap();
    assert_eq!(rows.len(), 1);
    assert!(rows[0].page_id.starts_with(PAGE));
    assert_eq!(m.journal().unwrap().len(), 0);
    let again = m
        .put_original(PAGE, "offer:v1.pdf", Bytes::from_static(b"%PDF2"), None)
        .await;
    assert!(matches!(again, Err(StoreError::Changed(_))), "{again:?}");
    assert_eq!(m.journal().unwrap()[0].operation, Operation::Original);
}
