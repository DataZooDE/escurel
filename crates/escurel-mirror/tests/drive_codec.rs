//! The mirror with the fenced-fields codec on the shared-drive client,
//! against its local test server: a page lands in its remote form, an edit
//! made in the store's web editor becomes a decoded store proposal, a file
//! the editor only reformatted moves the write base, and accepting a
//! proposal unchanged writes the clean remote form back.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use bytes::Bytes;
use escurel_mirror::{
    Codec, FencedFieldsCodec, FileState, Filed, JournalKind, Mirror, MirrorError, MirrorOptions,
    MirrorScope, Operation, StoreProposal, WorkingCopy, WorkingCopyError, WriteRequest,
};
use escurel_storage::remote::drive::DriveStore;
use escurel_storage::remote::drive::mock::{Author, MockDrive, NAMESPACE};
use escurel_storage::remote::sha256_hex;
use escurel_storage::{FsStore, Key, LaneStore, SequencedLaneStore, StoreError};
use tokio::sync::Mutex;

const TENANT: &str = "t";
const PAGE_ID: &str = "markdown/instances/agent/test-agent.md";
const REMOTE_PATH: &str = "agent/test-agent.md";

const PAGE: &str = include_str!("fixtures/fenced/page.md");
const REMOTE: &str = include_str!("fixtures/fenced/page.remote.md");
const AFTER_EDITOR: &str = include_str!("fixtures/fenced/page.after-editor.md");
const EDITED_LAST_LINE: &str = "Last line without a trailing blank. Edited in the web editor.";

#[derive(Debug, Clone)]
struct Filing {
    id: String,
    content: String,
    notices: Vec<String>,
    editors: Vec<String>,
    complete: bool,
}

struct Lane {
    store: SequencedLaneStore,
    filed: std::sync::Mutex<Vec<Filing>>,
}

impl Lane {
    fn new(dir: &Path, scope: &MirrorScope) -> Self {
        Self {
            store: SequencedLaneStore::new(
                Arc::new(FsStore::new(dir.to_path_buf())),
                scope.lane_guard(),
            ),
            filed: std::sync::Mutex::new(Vec::new()),
        }
    }

    async fn read(&self) -> Option<String> {
        self.store
            .read(&Key::new(TENANT, PAGE_ID).unwrap())
            .await
            .ok()
            .map(|b| String::from_utf8(b.to_vec()).unwrap())
    }

    fn filed(&self) -> Vec<Filing> {
        self.filed.lock().unwrap().clone()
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

    async fn draft_open(&self, _draft_id: &str) -> Result<bool, WorkingCopyError> {
        Ok(true)
    }

    async fn accepted(&self, _page_id: &str) -> Result<Option<String>, WorkingCopyError> {
        Ok(self.read().await)
    }

    async fn file_proposal(&self, p: &StoreProposal<'_>) -> Result<Filed, WorkingCopyError> {
        let mut filed = self.filed.lock().unwrap();
        let id = format!("p{}", filed.len() + 1);
        filed.push(Filing {
            id: id.clone(),
            content: p.content.to_owned(),
            notices: p.notices.to_vec(),
            editors: p.editors.to_vec(),
            complete: p.editors_complete,
        });
        Ok(Filed::Draft(id))
    }
}

struct Fixture {
    _dir: tempfile::TempDir,
    mock: MockDrive,
    lane: Lane,
    mirror: Mirror,
    gate: Mutex<()>,
}

impl Fixture {
    async fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let mock = MockDrive::start(dir.path()).await;
        mock.add_member("perm-alice", "Alice@Example.org");
        let store = DriveStore::open(mock.config()).unwrap();
        let scope = MirrorScope::new(["agent"]);
        let lane = Lane::new(&dir.path().join("lane"), &scope);
        let mirror = Mirror::open(
            &dir.path().join("tenant"),
            TENANT,
            scope,
            Arc::new(DriveStore::open(mock.config()).unwrap()),
            MirrorOptions {
                remote_timeout: Duration::from_secs(10),
                retry_budget: Duration::from_millis(300),
                retry_backoff: Duration::from_millis(20),
                service_editor: Some(store.service_editor().to_owned()),
                identity_namespace: Some(NAMESPACE.to_owned()),
                codec: Arc::new(FencedFieldsCodec),
                ..MirrorOptions::default()
            },
        )
        .unwrap();
        Self {
            _dir: dir,
            mock,
            lane,
            mirror,
            gate: Mutex::new(()),
        }
    }

    async fn write(&self, req: WriteRequest<'_>) -> Result<(), MirrorError> {
        let guard = self.gate.lock().await;
        let (_guard, out) = self
            .mirror
            .write_sequence(&self.gate, guard, &req, &self.lane)
            .await;
        out.map(|_| ())
    }

    async fn update(&self, content: &str) -> Result<(), MirrorError> {
        let base = self.lane.read().await.map(|c| sha256_hex(c.as_bytes()));
        self.write(WriteRequest {
            page_id: PAGE_ID,
            content,
            base_sha256: base.as_deref(),
            principal: Some("writer"),
            ..WriteRequest::default()
        })
        .await
    }

    fn file_id(&self) -> String {
        self.mock.find(REMOTE_PATH).unwrap()
    }

    fn remote_head(&self) -> Bytes {
        self.mock
            .revisions(&self.file_id())
            .last()
            .unwrap()
            .1
            .clone()
    }
}

fn changed_page() -> String {
    PAGE.replace("A paragraph with", "A changed paragraph with")
}

fn page_with_edit() -> String {
    let at = PAGE.find("# ").unwrap();
    let (head, body) = PAGE.split_at(at);
    let body = body.replace(
        "<!-- a comment -->\nLast line without a trailing blank.\n",
        &format!("<!-- a comment -->\n\n{EDITED_LAST_LINE}\n"),
    );
    format!("{head}{body}")
}

#[tokio::test]
async fn an_edit_in_the_web_editor_becomes_a_decoded_proposal_and_accepting_it_writes_the_clean_form()
 {
    let f = Fixture::new().await;
    f.update(PAGE).await.unwrap();
    assert_eq!(f.remote_head(), Bytes::from(REMOTE));
    assert_eq!(f.lane.read().await.as_deref(), Some(PAGE));

    f.mock.edit(
        &f.file_id(),
        AFTER_EDITOR,
        Author::Person("perm-alice".to_owned()),
    );
    let r = f.update(&changed_page()).await;
    assert!(
        matches!(r, Err(MirrorError::Store(StoreError::Changed(_)))),
        "{r:?}"
    );
    let filed = f.lane.filed();
    assert_eq!(filed.len(), 1, "{filed:?}");
    assert_eq!(filed[0].id, "p1");
    assert_eq!(filed[0].content, page_with_edit());
    assert!(filed[0].notices.is_empty());
    assert_eq!(filed[0].editors, ["drive:alice@example.org"]);
    assert!(filed[0].complete);
    let row = f.mirror.ledger_entry(PAGE_ID).unwrap().unwrap();
    assert_eq!(row.state, FileState::Edited);
    assert_eq!(
        row.proposal_sha256(),
        sha256_hex(page_with_edit().as_bytes())
    );

    // Accepted unchanged: its remote form is not what the editor left, so
    // the clean form is written back, conditional on the observed version.
    let content = page_with_edit();
    let draft_sha = sha256_hex(content.as_bytes());
    let base = sha256_hex(PAGE.as_bytes());
    let editors = filed[0].editors.clone();
    f.write(WriteRequest {
        page_id: PAGE_ID,
        content: &content,
        base_sha256: Some(&base),
        operation: Some(Operation::Accept),
        principal: Some("reviewer"),
        draft_id: Some("p1"),
        draft_sha256: Some(&draft_sha),
        reviewer: Some("reviewer"),
        editors,
        kind: JournalKind::Adopt,
        ..WriteRequest::default()
    })
    .await
    .unwrap();
    assert_eq!(f.lane.read().await.as_deref(), Some(content.as_str()));
    assert_eq!(
        f.remote_head(),
        Bytes::from(FencedFieldsCodec.encode(&content).unwrap())
    );
    let row = f.mirror.ledger_entry(PAGE_ID).unwrap().unwrap();
    assert_eq!(row.state, FileState::InStep);
    assert_eq!(f.mock.revisions(&f.file_id()).len(), 3);
}

#[tokio::test]
async fn a_file_the_editor_only_reformatted_moves_the_write_base_and_files_nothing() {
    let f = Fixture::new().await;
    f.update(PAGE).await.unwrap();
    let reformatted = AFTER_EDITOR.replace(EDITED_LAST_LINE, "Last line without a trailing blank.");
    let version = f.mock.edit(
        &f.file_id(),
        reformatted,
        Author::Person("perm-alice".to_owned()),
    );
    // The write expected our version and is refused; the reformatting is
    // recognised and nothing is proposed.
    let r = f.update(&changed_page()).await;
    assert!(
        matches!(r, Err(MirrorError::Store(StoreError::Changed(_)))),
        "{r:?}"
    );
    assert!(f.lane.filed().is_empty());
    let row = f.mirror.ledger_entry(PAGE_ID).unwrap().unwrap();
    assert_eq!(row.state, FileState::InStep);
    assert_eq!(row.write_base, version);
    assert_eq!(f.lane.read().await.as_deref(), Some(PAGE));
    // The next write expects the reformatted version and lands.
    f.update(&changed_page()).await.unwrap();
    assert_eq!(
        f.remote_head(),
        Bytes::from(FencedFieldsCodec.encode(&changed_page()).unwrap())
    );
}

#[tokio::test]
async fn a_page_the_codec_cannot_hold_is_refused_before_anything_is_reserved() {
    let f = Fixture::new().await;
    let r = f.update("# no fields\n").await;
    assert!(matches!(r, Err(MirrorError::Codec(_))), "{r:?}");
    assert!(f.mock.find(REMOTE_PATH).is_none());
    assert!(f.mirror.journal().unwrap().is_empty());
    assert_eq!(f.lane.read().await, None);
}
