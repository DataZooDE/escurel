//! An in-process [`RemoteStore`] with versions, for tests.
//!
//! It behaves like a remote store that other people edit as well:
//!
//! * every file keeps all of its versions, numbered per file;
//! * [`RemoteStore::replace`] and [`RemoteStore::delete`] honour the expected
//!   version, [`RemoteStore::create`] refuses an existing path;
//! * [`FakeRemoteStore::edit`] saves a version the way a person in the store's
//!   own editor would (a *direct edit*);
//! * faults are queued per write: a refused precondition, an unreachable store,
//!   throttling, a **lost reply** (the write is applied, the caller is told
//!   the store is unavailable) and a **late commit** (the caller is told the
//!   store is unavailable, and the write is applied afterwards, as a request
//!   that timed out on our side can still commit on the store's side);
//! * reads can **hang** ([`FakeRemoteStore::hang_reads`]), as a store that
//!   accepts the connection and never answers;
//! * a write can be **held** before or after it is applied, so a test can act
//!   while it is in flight, or kill the process at that point.
//!
//! [`FakeRemoteStore::open_dir`] keeps the state in a directory, so that a
//! second process (or a restarted one) sees the same files and versions. That
//! is what the `kill -9` tests of the mirror use.

use std::collections::{BTreeMap, VecDeque};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use async_trait::async_trait;
use bytes::Bytes;
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;

use super::{
    Changes, ChangesSince, EntryKind, RemoteEntry, RemoteFile, RemoteMeta, RemoteRef, RemoteStore,
    RemoteVersion, sha256_hex,
};
use crate::{Key, Result, StoreError};

/// What the next write answers instead of (or in addition to) applying.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FakeFault {
    /// The precondition fails; nothing is written.
    Changed,
    /// The store cannot be reached; nothing is written.
    Unavailable,
    /// The store refuses for now (rate limit); nothing is written.
    Throttled,
    /// The write is applied, but the reply never arrives: the caller sees
    /// [`StoreError::Unavailable`].
    LoseReply,
    /// The caller sees [`StoreError::Unavailable`] and nothing is applied
    /// yet; the write commits later, at the start of the next write call or
    /// at [`FakeRemoteStore::land_late`], whichever comes first. It commits
    /// on the same condition the call had (the expected version, or no file
    /// at the path), so a late commit that lost a race is dropped.
    CommitLate,
}

/// Where a held write waits.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoldPoint {
    /// Before anything is written.
    BeforeApply,
    /// After the write is applied, before the reply.
    AfterApply,
}

impl HoldPoint {
    /// The name used in marker files and settings.
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::BeforeApply => "remote-before-apply",
            Self::AfterApply => "remote-after-apply",
        }
    }
}

/// A test's handle on a held write.
#[derive(Clone)]
pub struct HoldHandle {
    arrived: Arc<Notify>,
    arrived_flag: Arc<AtomicBool>,
    release: Arc<Notify>,
}

impl HoldHandle {
    /// Wait until a write reached the hold point.
    pub async fn arrived(&self) {
        loop {
            let notified = self.arrived.notified();
            if self.arrived_flag.load(Ordering::SeqCst) {
                return;
            }
            notified.await;
        }
    }

    /// Let the held write continue.
    pub fn release(&self) {
        self.release.notify_one();
    }
}

enum Hold {
    /// Wait for [`HoldHandle::release`].
    Handle(HoldPoint, HoldHandle),
    /// Write a marker file, then wait forever: the test kills the process.
    Park(HoldPoint, PathBuf),
}

/// A write that answered [`FakeFault::CommitLate`] and has not landed yet.
enum LateWrite {
    Create {
        path: Key,
        body: Bytes,
        content_type: Option<String>,
    },
    Replace {
        file: RemoteRef,
        body: Bytes,
        expected: RemoteVersion,
    },
}

/// What a write does after [`FakeRemoteStore::begin_write`].
enum WriteMode {
    Apply,
    RefusePrecondition,
    LoseReply,
    Late,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct FakeVersion {
    version: String,
    sha256: String,
    /// `None` also for versions persisted before sizes were recorded.
    #[serde(default)]
    size: Option<u64>,
    editor: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct FakeFile {
    tenant: String,
    path: String,
    versions: Vec<FakeVersion>,
    deleted: bool,
    /// Moved out of the mirrored folder by someone (still exists).
    #[serde(default)]
    outside: bool,
    /// A document in the store's own format (its type): not a mirrored file.
    #[serde(default)]
    native: Option<String>,
    /// The media type a file was created with ([`RemoteStore::create_file`]).
    #[serde(default)]
    content_type: Option<String>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct FakeState {
    next_id: u64,
    /// The change feed: file ids in the order they changed. A token is a
    /// position in it.
    #[serde(default)]
    changes: Vec<String>,
    /// Positions below this are forgotten: an older token has expired.
    #[serde(default)]
    changes_floor: usize,
    /// By file id.
    files: BTreeMap<String, FakeFile>,
    /// A slip set through another instance on the same directory
    /// ([`FakeRemoteStore::slip_next`]): taken over by the next
    /// [`FakeRemoteStore::open_dir`], so a test can make a server process's
    /// next replace slip.
    #[serde(default)]
    slip_next: Option<(String, Option<String>)>,
    /// Bodies by SHA-256 (in memory; on disk under `bodies/`).
    #[serde(skip)]
    bodies: BTreeMap<String, Bytes>,
}

/// See the module documentation.
pub struct FakeRemoteStore {
    state: Mutex<FakeState>,
    dir: Option<PathBuf>,
    faults: Mutex<VecDeque<FakeFault>>,
    hold: Mutex<Option<Hold>>,
    late: Mutex<Vec<LateWrite>>,
    reachable: AtomicBool,
    hang_reads: AtomicBool,
    /// Wakes the reads that hang when [`Self::hang_reads`] is cleared.
    reads_resumed: Notify,
    writes: AtomicUsize,
    /// The editor the gateway's own writes are attributed to.
    service_editor: String,
    /// What [`RemoteStore::target`] answers.
    target: Mutex<String>,
    /// Why writes are stopped ([`RemoteStore::halt`]).
    halted: Mutex<Option<String>>,
    /// While `true`, every write answers `PermissionDenied`: credentials
    /// the store refuses.
    refuse_writes: AtomicBool,
    /// While `true`, a replace conditional on an old version is applied
    /// anyway: a store that does not honour preconditions.
    ignore_preconditions: AtomicBool,
    /// A version that slips in before the next replace ([`Self::slip_next`]).
    slip: Mutex<Option<(Bytes, Option<String>)>>,
    /// While `true`, the account sees nothing of the folder (its access was
    /// revoked): lookups find nothing, listings are empty, reads answer
    /// `NotFound`, writes `PermissionDenied`.
    revoked: AtomicBool,
    /// While `true`, renames and moves answer *unsupported*: a store that
    /// cannot move files.
    no_moves: AtomicBool,
}

impl Default for FakeRemoteStore {
    fn default() -> Self {
        Self::new()
    }
}

impl FakeRemoteStore {
    /// The account the fake attributes the gateway's own writes to.
    pub const SERVICE_EDITOR: &'static str = "service";

    /// An empty store in memory.
    #[must_use]
    pub fn new() -> Self {
        Self {
            state: Mutex::new(FakeState::default()),
            dir: None,
            faults: Mutex::new(VecDeque::new()),
            hold: Mutex::new(None),
            late: Mutex::new(Vec::new()),
            reachable: AtomicBool::new(true),
            hang_reads: AtomicBool::new(false),
            reads_resumed: Notify::new(),
            writes: AtomicUsize::new(0),
            service_editor: Self::SERVICE_EDITOR.to_owned(),
            target: Mutex::new("fake".to_owned()),
            halted: Mutex::new(None),
            refuse_writes: AtomicBool::new(false),
            ignore_preconditions: AtomicBool::new(false),
            slip: Mutex::new(None),
            revoked: AtomicBool::new(false),
            no_moves: AtomicBool::new(false),
        }
    }

    /// While `refuse`, renames and moves answer *unsupported*, as a store
    /// that cannot move files.
    pub fn refuse_moves(&self, refuse: bool) {
        self.no_moves.store(refuse, Ordering::SeqCst);
    }

    /// While `revoked`, the account sees nothing of the folder.
    pub fn revoke_access(&self, revoked: bool) {
        self.revoked.store(revoked, Ordering::SeqCst);
    }

    fn is_revoked(&self) -> bool {
        self.revoked.load(Ordering::SeqCst)
    }

    /// The next replace finds that `body` (saved by `editor`) slipped in
    /// right before it although the precondition held: both versions land,
    /// the call answers [`StoreError::Slipped`] and every later write is
    /// refused until [`RemoteStore::clear_halt`], as a client that checks
    /// the version history after its write does.
    ///
    /// In directory mode the slip is also kept in the directory, for the
    /// next process that opens it ([`Self::open_dir`]); text bodies only.
    ///
    /// # Panics
    ///
    /// When the state cannot be persisted (dir mode).
    pub fn slip_next(&self, body: impl Into<Bytes>, editor: Option<&str>) {
        let body = body.into();
        if self.dir.is_some() {
            let mut st = self.state.lock().unwrap();
            st.slip_next = Some((
                String::from_utf8_lossy(&body).into_owned(),
                editor.map(str::to_owned),
            ));
            self.persist(&st, None).unwrap();
        }
        *self.slip.lock().unwrap() = Some((body, editor.map(str::to_owned)));
    }

    /// Set what [`RemoteStore::target`] answers (another folder, for a
    /// test of a start against a different target).
    pub fn set_target(&self, target: &str) {
        target.clone_into(&mut self.target.lock().unwrap());
    }

    /// While `refuse`, every write is refused as with wrong credentials.
    pub fn refuse_writes(&self, refuse: bool) {
        self.refuse_writes.store(refuse, Ordering::SeqCst);
    }

    /// While `ignore`, a replace or delete expecting an old version is
    /// applied anyway, as a store that does not honour preconditions.
    pub fn ignore_preconditions(&self, ignore: bool) {
        self.ignore_preconditions.store(ignore, Ordering::SeqCst);
    }

    /// Forget the change feed so far: every token given out has expired.
    ///
    /// # Panics
    ///
    /// When the state cannot be persisted (dir mode).
    pub fn expire_changes(&self) {
        let mut st = self.state.lock().unwrap();
        st.changes_floor = st.changes.len();
        self.persist(&st, None).unwrap();
    }

    /// Someone deletes the file at `path` in the store (to the trash).
    /// Returns whether there was one.
    ///
    /// # Panics
    ///
    /// When the state cannot be persisted (dir mode).
    pub fn remove(&self, path: &Key) -> bool {
        self.mutate(path, |f| f.deleted = true)
    }

    /// Someone moves the file at `path` out of the mirrored folder.
    ///
    /// # Panics
    ///
    /// When the state cannot be persisted (dir mode).
    pub fn move_out(&self, path: &Key) -> bool {
        self.mutate(path, |f| f.outside = true)
    }

    /// Someone renames or moves the file at `path` to `to`, inside the
    /// folder. Adds no version.
    ///
    /// # Panics
    ///
    /// When the state cannot be persisted (dir mode).
    pub fn rename_direct(&self, path: &Key, to: &str) -> bool {
        let to = to.to_owned();
        self.mutate(path, move |f| f.path.clone_from(&to))
    }

    /// Someone makes a document of the store's own format (`kind`) at `path`.
    ///
    /// # Panics
    ///
    /// When the state cannot be persisted (dir mode).
    pub fn create_native(&self, path: &Key, kind: &str) {
        let mut st = self.state.lock().unwrap();
        let id = new_file(&mut st, path);
        if let Some(f) = st.files.get_mut(&id) {
            f.native = Some(kind.to_owned());
        }
        st.changes.push(id);
        self.persist(&st, None).unwrap();
    }

    fn mutate(&self, path: &Key, change: impl FnOnce(&mut FakeFile)) -> bool {
        let mut st = self.state.lock().unwrap();
        let Some(id) = find_by_path(&st, path) else {
            return false;
        };
        if let Some(f) = st.files.get_mut(&id) {
            change(f);
        }
        st.changes.push(id);
        self.persist(&st, None).unwrap();
        true
    }

    /// A store whose files and versions live in `dir` (created if missing), so
    /// another process sees them.
    ///
    /// # Errors
    ///
    /// The directory cannot be created or its state file cannot be read.
    pub fn open_dir(dir: impl Into<PathBuf>) -> Result<Self> {
        let dir = dir.into();
        std::fs::create_dir_all(dir.join("bodies"))?;
        let mut state = match std::fs::read(dir.join("state.json")) {
            Ok(raw) => serde_json::from_slice::<FakeState>(&raw)
                .map_err(|e| StoreError::Io(std::io::Error::other(e)))?,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => FakeState::default(),
            Err(e) => return Err(e.into()),
        };
        for entry in std::fs::read_dir(dir.join("bodies"))? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            state
                .bodies
                .insert(name, Bytes::from(std::fs::read(entry.path())?));
        }
        let mut store = Self::new();
        if let Some((body, editor)) = state.slip_next.take() {
            store.slip = Mutex::new(Some((Bytes::from(body), editor)));
        }
        store.state = Mutex::new(state);
        store.dir = Some(dir);
        Ok(store)
    }

    /// Queue a fault for the next write (create, replace or delete).
    pub fn push_fault(&self, fault: FakeFault) {
        self.faults.lock().unwrap().push_back(fault);
    }

    /// While `false`, every call answers [`StoreError::Unavailable`].
    pub fn set_reachable(&self, reachable: bool) {
        self.reachable.store(reachable, Ordering::SeqCst);
    }

    /// While `true`, every read (`stat`, `read`, `versions`, `read_version`)
    /// waits: a store that accepts the call and does not answer. Clearing it
    /// lets the waiting reads go on (a caller's own timeout may have given up
    /// on them already).
    pub fn hang_reads(&self, hang: bool) {
        self.hang_reads.store(hang, Ordering::SeqCst);
        if !hang {
            self.reads_resumed.notify_waiters();
        }
    }

    /// Commit every write that answered [`FakeFault::CommitLate`] and has not
    /// landed yet. Returns how many of them were applied (a late commit whose
    /// condition no longer holds is dropped).
    ///
    /// # Panics
    ///
    /// When the state cannot be persisted (dir mode).
    pub fn land_late(&self) -> usize {
        let late = std::mem::take(&mut *self.late.lock().unwrap());
        let mut landed = 0;
        for write in late {
            let mut st = self.state.lock().unwrap();
            let applied = match write {
                LateWrite::Create {
                    path,
                    body,
                    content_type,
                } => {
                    if find_by_path(&st, &path).is_some() {
                        None
                    } else {
                        let id = new_file(&mut st, &path);
                        if let Some(f) = st.files.get_mut(&id) {
                            f.content_type = content_type;
                        }
                        Some((
                            append_version(&mut st, &id, &body, Some(self.service_editor.clone())),
                            body,
                        ))
                    }
                }
                LateWrite::Replace {
                    file,
                    body,
                    expected,
                } => {
                    let head = self
                        .file(&st, &file)
                        .ok()
                        .and_then(|f| f.versions.last().map(|v| v.version.clone()));
                    (head.as_ref() == Some(&expected)).then(|| {
                        (
                            append_version(
                                &mut st,
                                &file.id,
                                &body,
                                Some(self.service_editor.clone()),
                            ),
                            body,
                        )
                    })
                }
            };
            if let Some((meta, body)) = applied {
                self.persist(&st, Some((&meta.sha256, &body))).unwrap();
                landed += 1;
            }
        }
        landed
    }

    /// Hold the next write at `point` until the returned handle releases it.
    #[must_use]
    pub fn hold_next(&self, point: HoldPoint) -> HoldHandle {
        let handle = HoldHandle {
            arrived: Arc::new(Notify::new()),
            arrived_flag: Arc::new(AtomicBool::new(false)),
            release: Arc::new(Notify::new()),
        };
        *self.hold.lock().unwrap() = Some(Hold::Handle(point, handle.clone()));
        handle
    }

    /// Hold every write at `point` forever, after writing the file `marker`.
    /// For a test that kills the process while the write is in flight.
    pub fn park_at(&self, point: HoldPoint, marker: PathBuf) {
        *self.hold.lock().unwrap() = Some(Hold::Park(point, marker));
    }

    /// Drop any hold set by [`Self::hold_next`] or [`Self::park_at`].
    pub fn clear_hold(&self) {
        *self.hold.lock().unwrap() = None;
    }

    /// How many writes (create, replace, delete) reached the store, faults
    /// included.
    #[must_use]
    pub fn write_calls(&self) -> usize {
        self.writes.load(Ordering::SeqCst)
    }

    /// A direct edit: someone saves `body` at `path` in the store's own
    /// editor. Creates the file when it does not exist. Returns the new
    /// version.
    ///
    /// # Panics
    ///
    /// When the state cannot be persisted (dir mode).
    pub fn edit(&self, path: &Key, body: impl Into<Bytes>, editor: Option<&str>) -> RemoteMeta {
        self.edit_sized(path, body, editor, true)
    }

    /// [`Self::edit`], but the store reports no size for the new version, as
    /// some stores do for some files.
    ///
    /// # Panics
    ///
    /// When the state cannot be persisted (dir mode).
    pub fn edit_without_size(
        &self,
        path: &Key,
        body: impl Into<Bytes>,
        editor: Option<&str>,
    ) -> RemoteMeta {
        self.edit_sized(path, body, editor, false)
    }

    /// Someone saves `body` at `path`, and the store reports `marker`
    /// instead of the version's SHA-256, as a client does for a version
    /// above its read limit (never a real hash).
    ///
    /// # Panics
    ///
    /// When the state cannot be persisted (dir mode).
    pub fn edit_unhashed(
        &self,
        path: &Key,
        body: impl Into<Bytes>,
        editor: Option<&str>,
        marker: &str,
    ) -> RemoteMeta {
        let body = body.into();
        let mut st = self.state.lock().unwrap();
        let id = match find_by_path(&st, path) {
            Some(id) => id,
            None => new_file(&mut st, path),
        };
        let mut meta = append_version(&mut st, &id, &body, editor.map(str::to_owned));
        st.bodies.insert(marker.to_owned(), body.clone());
        let f = st.files.get_mut(&id).expect("file exists");
        if let Some(v) = f.versions.last_mut() {
            marker.clone_into(&mut v.sha256);
        }
        marker.clone_into(&mut meta.sha256);
        self.persist(&st, Some((&meta.sha256, &body))).unwrap();
        meta
    }

    fn edit_sized(
        &self,
        path: &Key,
        body: impl Into<Bytes>,
        editor: Option<&str>,
        sized: bool,
    ) -> RemoteMeta {
        let body = body.into();
        let mut st = self.state.lock().unwrap();
        let id = match find_by_path(&st, path) {
            Some(id) => id,
            None => new_file(&mut st, path),
        };
        let mut meta = append_version(&mut st, &id, &body, editor.map(str::to_owned));
        if !sized {
            let f = st.files.get_mut(&id).expect("file exists");
            if let Some(v) = f.versions.last_mut() {
                v.size = None;
            }
            meta.size = None;
        }
        self.persist(&st, Some((&meta.sha256, &body))).unwrap();
        meta
    }

    /// The newest bytes at `path`, if a file is there.
    #[must_use]
    pub fn head_body(&self, path: &Key) -> Option<Bytes> {
        let st = self.state.lock().unwrap();
        let id = find_by_path(&st, path)?;
        let v = st.files[&id].versions.last()?;
        st.bodies.get(&v.sha256).cloned()
    }

    /// The media type the file at `path` was created with, if any.
    #[must_use]
    pub fn content_type(&self, path: &Key) -> Option<String> {
        let st = self.state.lock().unwrap();
        let id = find_by_path(&st, path)?;
        st.files[&id].content_type.clone()
    }

    /// How many versions the file at `path` has (0 when there is none).
    #[must_use]
    pub fn version_count(&self, path: &Key) -> usize {
        let st = self.state.lock().unwrap();
        find_by_path(&st, path).map_or(0, |id| st.files[&id].versions.len())
    }

    /// Every live path, sorted.
    #[must_use]
    pub fn paths(&self) -> Vec<String> {
        let st = self.state.lock().unwrap();
        let mut out: Vec<String> = st
            .files
            .values()
            .filter(|f| !f.deleted)
            .map(|f| f.path.clone())
            .collect();
        out.sort();
        out
    }

    async fn create_typed(
        &self,
        path: &Key,
        body: Bytes,
        content_type: Option<String>,
    ) -> Result<RemoteMeta> {
        let mode = self.begin_write(path).await?;
        if matches!(mode, WriteMode::Late) {
            return self.defer(LateWrite::Create {
                path: path.clone(),
                body,
                content_type,
            });
        }
        let refused = matches!(mode, WriteMode::RefusePrecondition);
        let lose_reply = matches!(mode, WriteMode::LoseReply);
        let meta = {
            let mut st = self.state.lock().unwrap();
            if refused || find_by_path(&st, path).is_some() {
                return Err(StoreError::Changed(path.clone()));
            }
            let id = new_file(&mut st, path);
            if let Some(f) = st.files.get_mut(&id) {
                f.content_type = content_type;
            }
            let meta = append_version(&mut st, &id, &body, Some(self.service_editor.clone()));
            self.persist(&st, Some((&meta.sha256, &body)))?;
            meta
        };
        self.end_write(meta, lose_reply).await
    }

    fn check_reachable(&self) -> Result<()> {
        if self.reachable.load(Ordering::SeqCst) {
            Ok(())
        } else {
            Err(StoreError::Unavailable(
                "fake remote store: unreachable".to_owned(),
            ))
        }
    }

    /// A read: reachable, and not hanging.
    async fn begin_read(&self) -> Result<()> {
        self.check_reachable()?;
        loop {
            let resumed = self.reads_resumed.notified();
            if !self.hang_reads.load(Ordering::SeqCst) {
                break;
            }
            resumed.await;
        }
        Ok(())
    }

    async fn wait_at(&self, point: HoldPoint) {
        let hold = {
            let mut slot = self.hold.lock().unwrap();
            match slot.as_ref() {
                Some(Hold::Handle(p, _)) if *p == point => match slot.take() {
                    Some(Hold::Handle(_, h)) => Some(Ok(h)),
                    _ => None,
                },
                Some(Hold::Park(p, marker)) if *p == point => Some(Err(marker.clone())),
                _ => None,
            }
        };
        match hold {
            Some(Ok(h)) => {
                h.arrived_flag.store(true, Ordering::SeqCst);
                h.arrived.notify_waiters();
                h.release.notified().await;
            }
            Some(Err(marker)) => {
                let _ = std::fs::write(&marker, point.as_str());
                std::future::pending::<()>().await;
            }
            None => {}
        }
    }

    /// Start a write: count it, check reachability, land earlier late
    /// commits, wait at a hold, and take the queued fault. `Err` means the
    /// write is refused before anything is applied.
    async fn begin_write(&self, key: &Key) -> Result<WriteMode> {
        self.writes.fetch_add(1, Ordering::SeqCst);
        self.check_reachable()?;
        if self.refuse_writes.load(Ordering::SeqCst) || self.is_revoked() {
            return Err(StoreError::Io(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "fake remote store: write refused (403)",
            )));
        }
        if let Some(why) = self.halted.lock().unwrap().as_ref() {
            return Err(StoreError::Unavailable(format!(
                "fake remote store: writes are stopped until an operator clears them: {why}"
            )));
        }
        self.land_late();
        // A hold stops page writes; the mirror's own files (its ownership
        // marker and start probe, `escurel-*`) pass, so a process can start
        // and be stopped at a page write.
        let own = key.path().starts_with("escurel-");
        if !own {
            self.wait_at(HoldPoint::BeforeApply).await;
        }
        let fault = self.faults.lock().unwrap().pop_front();
        match fault {
            Some(FakeFault::Unavailable) => Err(StoreError::Unavailable(
                "fake remote store: injected unavailable".to_owned(),
            )),
            Some(FakeFault::Throttled) => Err(StoreError::Unavailable(
                "fake remote store: throttled (429), retry later".to_owned(),
            )),
            Some(FakeFault::Changed) => Ok(WriteMode::RefusePrecondition),
            Some(FakeFault::LoseReply) => Ok(WriteMode::LoseReply),
            Some(FakeFault::CommitLate) => Ok(WriteMode::Late),
            None => Ok(WriteMode::Apply),
        }
    }

    fn defer(&self, write: LateWrite) -> Result<RemoteMeta> {
        self.late.lock().unwrap().push(write);
        Err(StoreError::Unavailable(
            "fake remote store: no answer in time (the write commits later)".to_owned(),
        ))
    }

    /// Finish an applied write: hold if asked, then lose the reply if asked.
    async fn end_write(&self, meta: RemoteMeta, lose_reply: bool) -> Result<RemoteMeta> {
        if !meta.file.key.path().starts_with("escurel-") {
            self.wait_at(HoldPoint::AfterApply).await;
        }
        if lose_reply {
            return Err(StoreError::Unavailable(
                "fake remote store: the reply was lost".to_owned(),
            ));
        }
        Ok(meta)
    }

    fn persist(&self, st: &FakeState, body: Option<(&str, &Bytes)>) -> std::io::Result<()> {
        let Some(dir) = &self.dir else {
            return Ok(());
        };
        if let Some((sha, bytes)) = body {
            let path = dir.join("bodies").join(sha);
            if !path.exists() {
                write_atomic(&path, bytes)?;
            }
        }
        let raw = serde_json::to_vec_pretty(st).map_err(std::io::Error::other)?;
        write_atomic(&dir.join("state.json"), &raw)
    }

    fn file(&self, st: &FakeState, file: &RemoteRef) -> Result<FakeFile> {
        match st.files.get(&file.id) {
            Some(f) if !f.deleted && !f.outside && f.native.is_none() && !self.is_revoked() => {
                Ok(f.clone())
            }
            _ => Err(StoreError::NotFound(file.key.clone())),
        }
    }
}

fn write_atomic(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes)?;
    std::fs::rename(tmp, path)
}

fn find_by_path(st: &FakeState, path: &Key) -> Option<String> {
    st.files
        .iter()
        .find(|(_, f)| {
            !f.deleted && !f.outside && f.tenant == path.tenant() && f.path == path.path()
        })
        .map(|(id, _)| id.clone())
}

fn new_file(st: &mut FakeState, path: &Key) -> String {
    st.next_id += 1;
    let id = format!("file-{}", st.next_id);
    st.files.insert(
        id.clone(),
        FakeFile {
            tenant: path.tenant().to_owned(),
            path: path.path().to_owned(),
            versions: Vec::new(),
            deleted: false,
            outside: false,
            native: None,
            content_type: None,
        },
    );
    id
}

fn meta_of(f: &FakeFile, id: &str, v: &FakeVersion) -> RemoteMeta {
    RemoteMeta {
        file: RemoteRef {
            key: Key::new(f.tenant.clone(), f.path.clone()).expect("stored keys are valid"),
            id: id.to_owned(),
        },
        version: v.version.clone(),
        sha256: v.sha256.clone(),
        size: v.size,
        editor: v.editor.clone(),
    }
}

fn append_version(
    st: &mut FakeState,
    id: &str,
    body: &Bytes,
    editor: Option<String>,
) -> RemoteMeta {
    let sha256 = sha256_hex(body);
    st.bodies.insert(sha256.clone(), body.clone());
    let f = st.files.get_mut(id).expect("file exists");
    let v = FakeVersion {
        version: (f.versions.len() + 1).to_string(),
        sha256,
        size: Some(body.len() as u64),
        editor,
    };
    f.versions.push(v.clone());
    let meta = meta_of(f, id, &v);
    st.changes.push(id.to_owned());
    meta
}

fn entry_of(id: &str, f: &FakeFile) -> RemoteEntry {
    RemoteEntry {
        id: id.to_owned(),
        path: (!f.deleted && !f.outside).then(|| f.path.clone()),
        kind: match &f.native {
            Some(kind) => EntryKind::Native(kind.clone()),
            None => EntryKind::File,
        },
    }
}

#[async_trait]
impl RemoteStore for FakeRemoteStore {
    fn backend(&self) -> &'static str {
        "fake"
    }

    async fn stat(&self, path: &Key) -> Result<Option<RemoteMeta>> {
        self.begin_read().await?;
        if self.is_revoked() {
            return Ok(None);
        }
        let st = self.state.lock().unwrap();
        Ok(find_by_path(&st, path).and_then(|id| {
            let f = &st.files[&id];
            if f.native.is_some() {
                return None;
            }
            f.versions.last().map(|v| meta_of(f, &id, v))
        }))
    }

    async fn create(&self, path: &Key, body: Bytes) -> Result<RemoteMeta> {
        self.create_typed(path, body, None).await
    }

    async fn create_file(&self, path: &Key, body: Bytes, content_type: &str) -> Result<RemoteMeta> {
        self.create_typed(path, body, Some(content_type.to_owned()))
            .await
    }

    async fn replace(
        &self,
        file: &RemoteRef,
        body: Bytes,
        expected: &RemoteVersion,
    ) -> Result<RemoteMeta> {
        let mode = self.begin_write(&file.key).await?;
        if matches!(mode, WriteMode::Late) {
            return self.defer(LateWrite::Replace {
                file: file.clone(),
                body,
                expected: expected.clone(),
            });
        }
        let refused = matches!(mode, WriteMode::RefusePrecondition);
        let lose_reply = matches!(mode, WriteMode::LoseReply);
        let (meta, slip_answer) = {
            let mut st = self.state.lock().unwrap();
            let f = self.file(&st, file)?;
            let head = f.versions.last().map(|v| v.version.as_str());
            let honoured = !self.ignore_preconditions.load(Ordering::SeqCst);
            if refused || (honoured && head != Some(expected.as_str())) {
                return Err(StoreError::Changed(file.key.clone()));
            }
            // Only a page write slips (the mirror's own files pass).
            let own = file.key.path().starts_with("escurel-");
            let slip = if own {
                None
            } else {
                self.slip.lock().unwrap().take()
            };
            let slipped = slip.map(|(b, editor)| {
                let m = append_version(&mut st, &file.id, &b, editor);
                (m, b)
            });
            let meta = append_version(&mut st, &file.id, &body, Some(self.service_editor.clone()));
            if let Some((m, b)) = &slipped {
                self.persist(&st, Some((&m.sha256, b)))?;
            }
            self.persist(&st, Some((&meta.sha256, &body)))?;
            if let Some((m, _)) = slipped {
                let why = format!(
                    "version {} of file {} slipped in before our write {}",
                    m.version, file.id, meta.version
                );
                *self.halted.lock().unwrap() = Some(why);
                let answer = StoreError::Slipped {
                    key: file.key.clone(),
                    ours: Box::new(meta.clone()),
                    slipped: vec![m],
                };
                (meta, Some(answer))
            } else {
                (meta, None)
            }
        };
        if let Some(answer) = slip_answer {
            // Applied: a test can stop the process here too.
            if !meta.file.key.path().starts_with("escurel-") {
                self.wait_at(HoldPoint::AfterApply).await;
            }
            return Err(answer);
        }
        self.end_write(meta, lose_reply).await
    }

    async fn read(&self, file: &RemoteRef) -> Result<RemoteFile> {
        self.begin_read().await?;
        let st = self.state.lock().unwrap();
        let f = self.file(&st, file)?;
        let v = f
            .versions
            .last()
            .ok_or_else(|| StoreError::NotFound(file.key.clone()))?;
        Ok(RemoteFile {
            meta: meta_of(&f, &file.id, v),
            body: st.bodies[&v.sha256].clone(),
        })
    }

    async fn versions(&self, file: &RemoteRef) -> Result<Vec<RemoteMeta>> {
        self.begin_read().await?;
        let st = self.state.lock().unwrap();
        let f = self.file(&st, file)?;
        Ok(f.versions
            .iter()
            .map(|v| meta_of(&f, &file.id, v))
            .collect())
    }

    async fn read_version(&self, file: &RemoteRef, version: &RemoteVersion) -> Result<Bytes> {
        self.begin_read().await?;
        let st = self.state.lock().unwrap();
        let f = self.file(&st, file)?;
        let v = f
            .versions
            .iter()
            .find(|v| &v.version == version)
            .ok_or_else(|| StoreError::NotFound(file.key.clone()))?;
        Ok(st.bodies[&v.sha256].clone())
    }

    async fn delete(&self, file: &RemoteRef, expected: &RemoteVersion) -> Result<()> {
        let mode = self.begin_write(&file.key).await?;
        // A late delete is not modelled: nothing writes deletes yet.
        let refused = matches!(mode, WriteMode::RefusePrecondition);
        let lose_reply = matches!(mode, WriteMode::LoseReply | WriteMode::Late);
        let meta = {
            let mut st = self.state.lock().unwrap();
            let f = self.file(&st, file)?;
            let head = f.versions.last().expect("a live file has a version");
            if refused || &head.version != expected {
                return Err(StoreError::Changed(file.key.clone()));
            }
            let meta = meta_of(&f, &file.id, head);
            st.files.get_mut(&file.id).expect("exists").deleted = true;
            st.changes.push(file.id.clone());
            self.persist(&st, None)?;
            meta
        };
        self.end_write(meta, lose_reply).await.map(|_| ())
    }

    fn target(&self) -> String {
        self.target.lock().unwrap().clone()
    }

    async fn change_token(&self) -> Result<String> {
        self.begin_read().await?;
        Ok(self.state.lock().unwrap().changes.len().to_string())
    }

    async fn changes(&self, token: &str) -> Result<ChangesSince> {
        self.begin_read().await?;
        let st = self.state.lock().unwrap();
        let Some(from) = token
            .parse::<usize>()
            .ok()
            .filter(|from| *from >= st.changes_floor && *from <= st.changes.len())
        else {
            return Ok(ChangesSince::Expired);
        };
        let entries = st.changes[from..]
            .iter()
            .filter_map(|id| st.files.get(id).map(|f| entry_of(id, f)))
            .collect();
        Ok(ChangesSince::Changes(Changes {
            entries,
            token: st.changes.len().to_string(),
        }))
    }

    async fn list_folder(&self) -> Result<Vec<RemoteEntry>> {
        self.begin_read().await?;
        if self.is_revoked() {
            return Ok(Vec::new());
        }
        let st = self.state.lock().unwrap();
        Ok(st
            .files
            .iter()
            .filter(|(_, f)| !f.deleted && !f.outside)
            .map(|(id, f)| entry_of(id, f))
            .collect())
    }

    async fn lookup(&self, id: &str) -> Result<Option<RemoteEntry>> {
        self.begin_read().await?;
        if self.is_revoked() {
            return Ok(None);
        }
        let st = self.state.lock().unwrap();
        Ok(st
            .files
            .get(id)
            .filter(|f| !f.deleted)
            .map(|f| entry_of(id, f)))
    }

    async fn rename(&self, file: &RemoteRef, to: &Key) -> Result<()> {
        if self.no_moves.load(Ordering::SeqCst) {
            return Err(StoreError::Io(std::io::Error::new(
                std::io::ErrorKind::Unsupported,
                "remote store fake: moving files is not supported",
            )));
        }
        let mode = self.begin_write(&file.key).await?;
        {
            let mut st = self.state.lock().unwrap();
            self.file(&st, file)?;
            if matches!(mode, WriteMode::RefusePrecondition) || find_by_path(&st, to).is_some() {
                return Err(StoreError::Changed(to.clone()));
            }
            if let Some(f) = st.files.get_mut(&file.id) {
                to.path().clone_into(&mut f.path);
            }
            st.changes.push(file.id.clone());
            self.persist(&st, None)?;
        }
        // A test can stop the process after a page file was moved.
        if !file.key.path().starts_with("escurel-") {
            self.wait_at(HoldPoint::AfterApply).await;
        }
        Ok(())
    }

    fn halted(&self) -> Option<String> {
        self.halted.lock().unwrap().clone()
    }

    fn halt(&self, why: String) {
        *self.halted.lock().unwrap() = Some(why);
    }

    fn clear_halt(&self) -> bool {
        self.halted.lock().unwrap().take().is_some()
    }
}
