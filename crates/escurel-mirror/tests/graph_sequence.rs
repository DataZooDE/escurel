//! The mirror's write sequence and recovery against the Graph remote store
//! client, talking HTTP to the in-process mock Graph server
//! (`escurel_storage::remote::graph::mock`): the scenarios of `sequence.rs`
//! that depend on how a real document library answers (versions, editors,
//! refused commits, throttling, lost replies).

use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering::SeqCst;
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use escurel_mirror::{
    Decided, FileState, Filed, JournalEntry, Mirror, MirrorError, MirrorOptions, MirrorScope,
    StoreProposal, WorkingCopy, WorkingCopyError, WriteRequest,
};
use escurel_storage::remote::graph::GraphStore;
use escurel_storage::remote::graph::mock::{MockFault, MockGraph};
use escurel_storage::remote::sha256_hex;
use escurel_storage::{FsStore, Key, LaneStore, RemoteStore, SequencedLaneStore, StoreError};
use tokio::sync::Mutex;

const TENANT: &str = "acme";
const PAGE: &str = "markdown/instances/customer/acme.md";
const REMOTE: &str = "customer/acme.md";

fn drive_path() -> String {
    MockGraph::in_folder(REMOTE)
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
        identity_namespace: Some("store".to_owned()),
        ..MirrorOptions::default()
    }
}

struct Fixture {
    dir: tempfile::TempDir,
    graph: MockGraph,
    remote: Arc<GraphStore>,
    lane: Arc<Lane>,
    gate: Mutex<()>,
}

impl Fixture {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let graph = MockGraph::start().await;
        let remote = Arc::new(GraphStore::new(graph.config(dir.path())).unwrap());
        let lane = Arc::new(Lane::new(&dir.path().join("lane"), scope()));
        Self {
            dir,
            graph,
            remote,
            lane,
            gate: Mutex::new(()),
        }
    }

    fn mirror(&self) -> Mirror {
        Mirror::open(
            &self.dir.path().join("tenant"),
            TENANT,
            scope(),
            Arc::clone(&self.remote) as Arc<dyn RemoteStore>,
            options(),
        )
        .unwrap()
    }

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
        out.map(|_| ()).map_err(|e| match e {
            MirrorError::Store(e) => e,
            other => StoreError::Io(std::io::Error::other(other.to_string())),
        })
    }
}

fn page(text: &str) -> String {
    format!("---\nkind: instance\nskill: customer\nid: acme\n---\n# Acme\n{text}\n")
}

const PERSON: &str = "6F1D2A00-AAAA-4BBB-8CCC-0000000000E1";

#[tokio::test]
async fn a_create_then_an_update_land_in_the_library_and_are_nobodys_edit() {
    let f = Fixture::new().await;
    let m = f.mirror();
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.write(&m, PAGE, &page("two")).await.unwrap();
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("two"));
    assert_eq!(
        f.graph.head_body(&drive_path()),
        Some(Bytes::from(page("two")))
    );
    assert_eq!(f.graph.version_count(&drive_path()), 2);
    let row = m.ledger_entry(PAGE).unwrap().expect("ledger row");
    assert_eq!(row.remote_path, REMOTE);
    assert_eq!(row.accepted_version, "2.0");
    assert_eq!(row.write_base, "2.0");
    assert_eq!(row.accepted_sha256, sha256_hex(page("two").as_bytes()));
    assert_eq!(row.state, FileState::InStep);
    assert!(row.editors.is_empty());
    assert!(m.journal().unwrap().is_empty());
}

#[tokio::test]
async fn a_persons_direct_edit_refuses_the_write_and_is_filed_with_their_identity() {
    let f = Fixture::new().await;
    let m = f.mirror();
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.graph
        .edit(&drive_path(), page("edited in the library"), Some(PERSON));
    let out = f.write(&m, PAGE, &page("ours")).await;
    assert!(matches!(out, Err(StoreError::Changed(_))), "{out:?}");
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("one"));
    let row = m.ledger_entry(PAGE).unwrap().unwrap();
    assert_eq!(row.state, FileState::Edited);
    assert_eq!(row.editors, [MockGraph::identity(PERSON)]);
    assert!(row.editors_complete);
    let proposals = f.lane.proposals();
    assert_eq!(proposals.len(), 1, "{proposals:?}");
    assert_eq!(proposals[0].content, page("edited in the library"));
    assert_eq!(proposals[0].editors, [MockGraph::identity(PERSON)]);
    assert!(proposals[0].complete);
}

#[tokio::test]
async fn an_app_only_edit_has_no_author_so_the_editor_list_is_incomplete() {
    let f = Fixture::new().await;
    let m = f.mirror();
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.graph
        .edit(&drive_path(), page("written by another app"), None);
    let out = f.write(&m, PAGE, &page("ours")).await;
    assert!(matches!(out, Err(StoreError::Changed(_))), "{out:?}");
    let row = m.ledger_entry(PAGE).unwrap().unwrap();
    assert_eq!(row.state, FileState::Edited);
    assert!(row.editors.is_empty());
    assert!(!row.editors_complete);
}

#[tokio::test]
async fn an_edit_between_the_session_and_its_commit_is_a_change_not_an_overwrite() {
    let f = Fixture::new().await;
    let m = f.mirror();
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.graph.push_fault(MockFault::EditBeforeCommit {
        user: PERSON.to_owned(),
        body: Bytes::from(page("typed meanwhile")),
    });
    let out = f.write(&m, PAGE, &page("ours")).await;
    assert!(matches!(out, Err(StoreError::Changed(_))), "{out:?}");
    assert_eq!(
        f.graph.head_body(&drive_path()),
        Some(Bytes::from(page("typed meanwhile")))
    );
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("one"));
    assert_eq!(f.lane.proposals().len(), 1);
}

#[tokio::test]
async fn throttling_with_retry_after_is_waited_out() {
    let f = Fixture::new().await;
    let m = f.mirror();
    f.graph.push_fault(MockFault::Throttle {
        status: 429,
        retry_after: Some(1),
        times: 1,
    });
    f.write(&m, PAGE, &page("one")).await.unwrap();
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("one"));
}

#[tokio::test]
async fn a_lost_commit_reply_is_resolved_by_reading_the_versions() {
    let f = Fixture::new().await;
    let m = f.mirror();
    f.write(&m, PAGE, &page("one")).await.unwrap();
    f.graph.push_fault(MockFault::LoseCommitReply);
    f.write(&m, PAGE, &page("two")).await.unwrap();
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("two"));
    assert_eq!(f.graph.version_count(&drive_path()), 2, "written once");
    assert_eq!(
        m.ledger_entry(PAGE).unwrap().unwrap().accepted_version,
        "2.0"
    );
}

#[tokio::test]
async fn a_lost_create_reply_is_resolved_too() {
    let f = Fixture::new().await;
    let m = f.mirror();
    f.graph.push_fault(MockFault::LoseCommitReply);
    f.write(&m, PAGE, &page("one")).await.unwrap();
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("one"));
    assert_eq!(f.graph.version_count(&drive_path()), 1);
}

#[tokio::test]
async fn an_unknown_outcome_waits_for_recovery() {
    let f = Fixture::new().await;
    let m = f.mirror();
    f.write(&m, PAGE, &page("one")).await.unwrap();
    // The reply is lost and every read hangs: nobody can tell whether the
    // write landed.
    f.graph.push_fault(MockFault::LoseCommitReplyAndHangReads);
    let out = f.write(&m, PAGE, &page("two")).await;
    assert!(matches!(out, Err(StoreError::Unavailable(_))), "{out:?}");
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("one"));
    assert_eq!(m.pending_count().unwrap(), 1);
    f.graph.hang_reads(false);
    let summary = m.recover(f.lane.as_ref(), &f.gate).await.unwrap();
    assert_eq!(summary.finalised, [PAGE]);
    assert_eq!(f.lane.read(PAGE).await.unwrap(), page("two"));
    f.write(&m, PAGE, &page("three")).await.unwrap();
    assert_eq!(f.graph.version_count(&drive_path()), 3);
}
