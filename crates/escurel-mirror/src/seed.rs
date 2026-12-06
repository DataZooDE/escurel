//! The first copy of the working copy's pages into an empty folder.
//!
//! A first start ([`Mirror::start_with_working_copy`]) that finds no ledger,
//! a folder holding only the mirror's own files and mirrored pages in the
//! working copy records the intent of a first copy (`seeding`, the number of
//! pages) in the store row **before** it creates the ownership marker, and
//! keeps it when it records the claim; a start that finds the marker ours and
//! no claim recorded (a crash or a lost reply in between) takes the intent
//! over, or works it out again from the working copy. The mirror is then
//! [`Access::Seeding`] (reading and searching go on, every change is refused)
//! until [`Mirror::seed`] copied every mirrored page:
//!
//! 1. The marker is read again: the folder must still be ours.
//! 2. Before each page the marker is looked at again (its version, or a full
//!    read when it changed): a folder that stopped being ours stops the copy
//!    at once, before anything more is written there. Each mirrored page
//!    without a ledger row is encoded with the codec and created at its
//!    remote path, read back, and compared (SHA-256) with the encoded bytes;
//!    then its ledger row is recorded, in step.
//! 3. A file already at the path (a copy killed between creating and
//!    recording) is recorded when its newest version holds exactly the
//!    encoded bytes; anything else there stops the copy with the reason.
//! 4. When every page has a ledger row, `seeding` is cleared and the mirror
//!    becomes writable. The next sync run lists the folder in full.
//!
//! A stopped copy keeps its reason in the store row and is resumed by every
//! sync run while `seeding` is set, and on request (`store_seed`). On request
//! a copy is also started for a folder this deployment claimed while it was
//! empty before first copies existed: no ledger row, and nothing in the
//! folder but the mirror's own files. Only pages are copied: original files
//! are not mirrored yet.

use bytes::Bytes;
use escurel_storage::remote::sha256_hex;
use escurel_storage::{RemoteMeta, StoreError};
use serde::{Deserialize, Serialize};

use crate::db::{StoreRow, now_ms};
use crate::owner::own_path;
use crate::{Access, FileState, LedgerEntry, Mirror, MirrorError, MirrorStep, WorkingCopy};

/// How far the first copy is ([`Mirror::seeding`], the status).
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeedProgress {
    /// Pages copied and recorded.
    pub done: usize,
    /// Pages the copy covers.
    pub total: usize,
    /// Why the copy stopped, until it is resumed.
    pub stopped: Option<String>,
}

/// What one run of [`Mirror::seed`] did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeedReport {
    /// No copy is unfinished any more (also when there was none).
    pub finished: bool,
    /// Another run of the copy (or of the sync job) holds it; nothing done.
    pub in_progress: bool,
    pub done: usize,
    pub total: usize,
    /// Pages created by this run.
    pub copied: Vec<String>,
    /// Pages whose file an earlier, interrupted run had created: recorded.
    pub recorded: Vec<String>,
    /// Why this run stopped; the copy is resumed later.
    pub stopped: Option<String>,
}

/// Why one page stopped the copy.
struct Stop(String);

impl From<MirrorError> for Stop {
    fn from(e: MirrorError) -> Self {
        Self(e.to_string())
    }
}

/// What copying one page did.
enum Seeded {
    Copied,
    Recorded,
    /// The working copy no longer holds it.
    Gone,
}

/// The progress of the copy `row` records, with `done` pages in the ledger.
pub(crate) fn seed_progress(row: &StoreRow, done: usize) -> SeedProgress {
    SeedProgress {
        done,
        total: usize::try_from(row.seed_total).unwrap_or(0),
        stopped: row.seed_stopped.clone(),
    }
}

impl From<SeedProgress> for Access {
    fn from(p: SeedProgress) -> Self {
        Access::Seeding {
            done: p.done,
            total: p.total,
            stopped: p.stopped,
        }
    }
}

impl Mirror {
    /// The first copy's progress, `None` when no copy is unfinished.
    ///
    /// # Errors
    ///
    /// The ledger cannot be read.
    pub fn seeding(&self) -> Result<Option<SeedProgress>, MirrorError> {
        let Some(row) = self.db.store_get()?.filter(|r| r.seeding) else {
            return Ok(None);
        };
        Ok(Some(seed_progress(&row, self.db.ledger_all()?.len())))
    }

    /// The access of a claimed folder that passed its checks: [`Access::Seeding`]
    /// while a first copy has not finished, otherwise writable.
    pub(crate) fn settled_access(&self) -> Result<Access, MirrorError> {
        Ok(match self.seeding()? {
            Some(p) => p.into(),
            None => Access::Writable,
        })
    }

    /// Mirrored pages of the working copy, sorted, without duplicates.
    pub(crate) async fn seed_pages(
        &self,
        wc: &dyn WorkingCopy,
    ) -> Result<Vec<String>, MirrorError> {
        let mut pages: Vec<String> = wc
            .mirrored_pages()
            .await
            .map_err(|e| MirrorError::WorkingCopy(e.to_string()))?
            .into_iter()
            .filter(|p| self.scope.is_mirrored(p))
            .collect();
        pages.sort();
        pages.dedup();
        Ok(pages)
    }

    /// Run (or resume) the first copy of the working copy's pages into the
    /// folder (see the module documentation). One run at a time, never
    /// together with a sync run: a run that finds one going answers
    /// `in_progress`. `gate` is the caller's write gate, taken for each
    /// ledger row, never across a remote call.
    ///
    /// # Errors
    ///
    /// The ledger or the working copy fails. A page that cannot be copied
    /// is not an error: the run stops and says why (also in the status).
    pub async fn seed(
        &self,
        wc: &dyn WorkingCopy,
        gate: &tokio::sync::Mutex<()>,
    ) -> Result<SeedReport, MirrorError> {
        let Ok(_running) = self.sync_running.try_lock() else {
            return Ok(SeedReport {
                in_progress: true,
                ..SeedReport::default()
            });
        };
        self.start_late_seed(wc).await?;
        self.seed_locked(wc, gate).await
    }

    /// A folder claimed while it was empty, before first copies existed: no
    /// ledger row, nothing in the folder but the mirror's own files, and
    /// mirrored pages in the working copy. Records the intent of a copy
    /// (which [`Self::seed_locked`] then runs); anything else is left alone.
    async fn start_late_seed(&self, wc: &dyn WorkingCopy) -> Result<(), MirrorError> {
        let Some(mut row) = self.db.store_get()? else {
            return Ok(());
        };
        if row.seeding
            || row.adopting
            || row.marker_id.is_none()
            || !self.claimed()
            || self.access() != Access::Writable
            || !self.db.ledger_all()?.is_empty()
        {
            return Ok(());
        }
        let pages = self.seed_pages(wc).await?;
        if pages.is_empty() {
            return Ok(());
        }
        let listing = self.bounded(self.remote.list_folder()).await?;
        if listing
            .iter()
            .any(|e| e.path.as_deref().is_some_and(|p| !own_path(p)))
        {
            return Ok(());
        }
        row.seeding = true;
        row.seed_total = i64::try_from(pages.len()).unwrap_or(i64::MAX);
        row.seed_stopped = None;
        self.db.store_put(&row)?;
        tracing::info!(
            pages = pages.len(),
            "mirror: copying the pages into the folder claimed while it was empty"
        );
        Ok(())
    }

    /// [`Self::seed`] with the sync lock held by the caller.
    pub(crate) async fn seed_locked(
        &self,
        wc: &dyn WorkingCopy,
        gate: &tokio::sync::Mutex<()>,
    ) -> Result<SeedReport, MirrorError> {
        let Some(row) = self.db.store_get()?.filter(|r| r.seeding) else {
            return Ok(SeedReport {
                finished: true,
                ..SeedReport::default()
            });
        };
        let mut report = SeedReport::default();
        if !self.claimed() {
            report.stopped = Some(
                "the folder is not claimed yet (the start check did not reach the store)"
                    .to_owned(),
            );
            return Ok(report);
        }
        // Never into a folder that is not ours (any more).
        if let Err(e) = self.check_owner().await {
            report.stopped = Some(e.to_string());
            self.note_seed_stop(&e.to_string())?;
            return Ok(report);
        }
        let pages = self.seed_pages(wc).await?;
        report.total = pages.len();
        let mut row = row;
        if i64::try_from(pages.len()).ok() != Some(row.seed_total) || row.seed_stopped.is_some() {
            row = self.db.store_get()?.unwrap_or_default();
            row.seed_total = i64::try_from(pages.len()).unwrap_or(i64::MAX);
            row.seed_stopped = None;
            self.db.store_put(&row)?;
        }
        let mut done = self.db.ledger_all()?.len();
        self.set_access(seed_progress(&row, done).into());
        for page_id in &pages {
            if self.db.ledger_get(page_id)?.is_some() {
                report.done += 1;
                continue;
            }
            // Before anything is written: the folder is still ours.
            if let Err(why) = self.still_ours().await {
                tracing::error!(reason = %why, "mirror: the copy of the pages to the remote store stopped");
                self.note_seed_stop(&why)?;
                report.stopped = Some(why);
                return Ok(report);
            }
            match self.seed_page(page_id, wc, gate).await {
                Ok(Seeded::Copied) => {
                    report.done += 1;
                    report.copied.push(page_id.clone());
                }
                Ok(Seeded::Recorded) => {
                    report.done += 1;
                    report.recorded.push(page_id.clone());
                }
                Ok(Seeded::Gone) => {}
                Err(Stop(why)) => {
                    tracing::error!(page_id = %page_id, reason = %why, "mirror: the copy of the pages to the remote store stopped");
                    self.note_seed_stop(&why)?;
                    report.stopped = Some(why);
                    return Ok(report);
                }
            }
            done = self.db.ledger_all()?.len();
            self.set_access(seed_progress(&row, done).into());
        }
        // Every page is copied: the folder is attached.
        if let Err(e) = self.check_owner().await {
            report.stopped = Some(e.to_string());
            self.note_seed_stop(&e.to_string())?;
            return Ok(report);
        }
        let mut finished = self.db.store_get()?.unwrap_or_default();
        finished.seeding = false;
        finished.seed_stopped = None;
        // The next sync run lists the folder in full.
        finished.change_token = None;
        self.db.store_put(&finished)?;
        self.set_access(Access::Writable);
        self.note_reachable();
        tracing::info!(
            pages = report.done,
            "mirror: every page is copied to the remote store"
        );
        report.finished = true;
        Ok(report)
    }

    /// The marker is still the one we claimed (same id and version; a full
    /// read when it changed). `Err` says why the copy must stop; a folder
    /// another deployment took over is then [`Access::NotOwner`].
    async fn still_ours(&self) -> Result<(), String> {
        let row = self
            .db
            .store_get()
            .map_err(|e| e.to_string())?
            .unwrap_or_default();
        let key = self.marker_key().map_err(|e| e.to_string())?;
        if let Ok(Some(meta)) = self.bounded(self.remote.stat(&key)).await
            && row.marker_id.as_deref() == Some(meta.file.id.as_str())
            && row.marker_version.as_deref() == Some(meta.version.as_str())
        {
            return Ok(());
        }
        self.check_owner().await.map_err(|e| e.to_string())
    }

    /// Keep why the copy stopped, in the store row and, while the copy is
    /// what holds changes back, in the access (a folder that is not ours any
    /// more keeps [`Access::NotOwner`]).
    fn note_seed_stop(&self, why: &str) -> Result<(), MirrorError> {
        if let Some(mut r) = self.db.store_get()?.filter(|r| r.seeding) {
            r.seed_stopped = Some(why.to_owned());
            self.db.store_put(&r)?;
            if matches!(self.access(), Access::Seeding { .. }) {
                self.set_access(seed_progress(&r, self.db.ledger_all()?.len()).into());
            }
        }
        Ok(())
    }

    /// Copy one page: create its file (or find the one an interrupted run
    /// created), check the bytes, record the ledger row.
    async fn seed_page(
        &self,
        page_id: &str,
        wc: &dyn WorkingCopy,
        gate: &tokio::sync::Mutex<()>,
    ) -> Result<Seeded, Stop> {
        let Some(content) = wc
            .accepted(page_id)
            .await
            .map_err(|e| Stop(format!("{page_id} cannot be read here: {e}")))?
        else {
            return Ok(Seeded::Gone);
        };
        let remote_path = self
            .scope
            .remote_path(page_id)
            .ok_or_else(|| Stop(format!("{page_id} is not a mirrored page")))?;
        let key = self.remote_key(&remote_path)?;
        let encoded = self.options.codec.encode(&content).map_err(|e| {
            Stop(format!(
                "{page_id} cannot be held in the remote store ({e}); correct the page"
            ))
        })?;
        let sha = sha256_hex(&encoded);
        let (meta, how) = match self
            .bounded(self.remote.create(&key, Bytes::from(encoded)))
            .await
        {
            Ok(meta) => {
                self.step(MirrorStep::SeedCreated).await;
                (meta, Seeded::Copied)
            }
            // Something is at the path: our own file from a run that was
            // interrupted before it recorded it, or somebody else's.
            Err(StoreError::Changed(_)) => match self.bounded(self.remote.stat(&key)).await {
                Ok(Some(meta)) => (meta, Seeded::Recorded),
                Ok(None) => {
                    return Err(Stop(format!(
                        "{remote_path}: the store refused to create the file, but there is none"
                    )));
                }
                Err(e) => return Err(Stop(format!("{remote_path}: {e}"))),
            },
            // Possibly created: the next run finds it at its path.
            Err(e) => return Err(Stop(format!("{remote_path} could not be created: {e}"))),
        };
        self.seed_check(&remote_path, &meta, &sha).await?;
        let _guard = gate.lock().await;
        if self.db.ledger_get(page_id)?.is_none() {
            self.db.ledger_upsert(&LedgerEntry {
                page_id: page_id.to_owned(),
                remote_id: meta.file.id.clone(),
                remote_path: meta.file.key.path().to_owned(),
                accepted_sha256: sha256_hex(content.as_bytes()),
                accepted_version: meta.version.clone(),
                write_base: meta.version.clone(),
                observed_version: meta.version.clone(),
                observed_sha256: sha,
                observed_decoded_sha256: Some(sha256_hex(content.as_bytes())),
                editors: Vec::new(),
                editors_complete: true,
                authors: Vec::new(),
                state: FileState::InStep,
                open_proposal: None,
                updated_ms: now_ms(),
                observed_ms: 0,
                accepted_base: None,
                problem: None,
            })?;
        }
        Ok(how)
    }

    /// The file's version `meta` holds exactly the bytes with hash `sha`.
    async fn seed_check(
        &self,
        remote_path: &str,
        meta: &RemoteMeta,
        sha: &str,
    ) -> Result<(), Stop> {
        if self.too_large(meta) {
            return Err(Stop(format!(
                "{remote_path} already exists in the folder and is larger than the read limit; \
                 remove it from the folder and resume the copy"
            )));
        }
        let body = self
            .bounded(self.remote.read_version(&meta.file, &meta.version))
            .await
            .map_err(|e| Stop(format!("{remote_path} cannot be read back: {e}")))?;
        if sha256_hex(&body) != sha {
            return Err(Stop(format!(
                "{remote_path} holds other bytes than the page here (a file somebody else put \
                 there, or changed); remove it from the folder and resume the copy"
            )));
        }
        Ok(())
    }
}
