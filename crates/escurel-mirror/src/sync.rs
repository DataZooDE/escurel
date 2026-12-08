//! The sync job: direct edits found in the remote store, and the status.
//!
//! One run ([`Mirror::sync`]):
//!
//! 1. The ownership marker is read again. Not readable: the store is
//!    *unavailable*, not empty, and the run stops. Not ours: every change is
//!    refused ([`crate::Access::NotOwner`]).
//! 2. The change feed is read from the ledger's token (Drive: `changes` with
//!    `driveId`; Graph: `delta` on the folder). Without a token, or with an
//!    expired one, the folder is listed in full (the new token taken first).
//! 3. Each changed file of a ledger row is compared with the ledger. A new
//!    version is saved as an observation at once and recorded (`edited`,
//!    editors accumulating); it is filed as a store proposal
//!    ([`crate::WorkingCopy::file_proposal`]) once it has stood still for
//!    [`crate::MirrorOptions::settle`]. A version with the bytes the file was
//!    in step with (a metadata edit), or one that decodes to the accepted
//!    page, only advances the write base. One that cannot be read, or is
//!    larger than the read limit, makes the page a problem. A file renamed or
//!    moved inside the folder is the same page (by file id); its name is put
//!    back with a notice.
//! 4. A file counts as gone only when a full listing and a lookup by id
//!    agree. An unusual share of files gone in one run pauses the sync with
//!    an alert instead of filing anything. Otherwise each gone page gets a
//!    store proposal to archive it (accepting archives it, no remote write;
//!    rejecting writes it back as a new file).
//! 5. Original files the mirror wrote (`originals/`) are compared with what
//!    it knows: a change, a deletion, a rename or a move is a notice per
//!    original (nothing is proposed or written back; the copy here stays the
//!    one in force). Files that are not mirrored pages are ignored and
//!    counted: native documents, other file types, other files below
//!    `originals/`, the archive; a page of a kind that is not mirrored, or a
//!    new file at a page path, is on the problem list.
//!
//! The token advances only when every changed file was settled, so a file
//! skipped (a write held its page, a read failed) is seen again next run.
//! Every ledger change happens under the caller's gate and never while a
//! write holds the page.

use std::collections::{BTreeMap, HashMap, HashSet};

use escurel_storage::remote::sha256_hex;
use escurel_storage::{ChangesSince, EntryKind, RemoteEntry, RemoteMeta, RemoteRef, StoreError};
use serde::{Deserialize, Serialize};

use crate::db::now_ms;
use crate::owner::own_path;
use crate::{
    Access, FileState, Filed, LedgerEntry, Mirror, MirrorError, MirrorStep, ORIGINALS_FOLDER,
    StoreProposal, WorkingCopy,
};

/// Files of the folder that are not mirrored pages, counted.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ignored {
    /// Documents in the store's own formats.
    pub native: usize,
    /// Files that are not markdown.
    pub other_types: usize,
    /// Pages of kinds that are not mirrored (also on the problem list).
    pub unlisted: usize,
    /// Files below `originals/` that are not originals the mirror wrote.
    pub originals: usize,
    /// Files below `archive/`.
    pub archive: usize,
}

/// What one sync run did.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncReport {
    /// The folder was listed in full (first run, or an expired token).
    pub full_listing: bool,
    /// Mirrored files looked at.
    pub checked: usize,
    /// Pages with a new version recorded.
    pub observed: Vec<String>,
    /// Store proposals filed (draft ids).
    pub filed: Vec<String>,
    /// Pages found in step again (a metadata edit or a reformatting).
    pub in_step: Vec<String>,
    /// Pages whose file is gone.
    pub missing: Vec<String>,
    /// Pages whose file was renamed or moved inside the folder.
    pub renamed: Vec<String>,
    /// New files proposed as new objects (their page ids).
    #[serde(default)]
    pub new_objects: Vec<String>,
    /// `<page or path>: why`.
    pub problems: Vec<String>,
    pub ignored: Ignored,
    pub notices: Vec<String>,
    /// Why the sync is paused (an unusual share of files gone).
    pub paused: Option<String>,
    /// Files left for the next run.
    pub deferred: usize,
    /// Originals (their page ids) with a new notice: changed, deleted or
    /// moved in the remote store.
    #[serde(default)]
    pub originals: Vec<String>,
}

/// A direct edit waiting for a decision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WaitingEdit {
    pub page_id: String,
    /// The open store proposal, once filed.
    pub proposal: Option<String>,
    pub editors: Vec<String>,
    pub editors_complete: bool,
    /// When its newest version was first seen (ms); 0 when met by a write.
    pub since_ms: i64,
    /// A proposal for a new object (a file that appeared in the store).
    #[serde(default)]
    pub new_object: bool,
}

/// A page on the problem list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProblemPage {
    pub page_id: String,
    /// `problem` or `missing`.
    pub state: String,
    pub reason: Option<String>,
    /// An open store proposal (an archive proposal for a missing file).
    pub proposal: Option<String>,
}

/// [`Mirror::status`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StoreStatus {
    pub backend: String,
    pub target: String,
    /// [`Access::as_str`].
    pub access: String,
    /// Why changes are refused, when they are.
    pub reason: Option<String>,
    /// The store answered the last time it was asked.
    pub reachable: bool,
    /// This deployment claimed the folder.
    pub claimed: bool,
    pub generation: Option<i64>,
    pub last_sync_ms: Option<i64>,
    pub paused: Option<String>,
    /// Why the store client stopped writing on its own, if it did.
    pub halted: Option<String>,
    pub waiting: Vec<WaitingEdit>,
    pub problems: Vec<ProblemPage>,
    /// From the last run: files ignored, notices, problems not tied to a
    /// page.
    pub ignored: Ignored,
    pub notices: Vec<String>,
    pub folder_problems: Vec<String>,
    /// Writes whose outcome recovery still has to settle.
    pub pending_writes: usize,
    pub in_step: usize,
    /// The first copy of the working copy's pages into the folder, while
    /// it has not finished.
    #[serde(default)]
    pub seeding: Option<crate::SeedProgress>,
    /// Original files the mirror wrote, and the changes found to them in
    /// the remote store that nobody acknowledged yet.
    #[serde(default)]
    pub originals: crate::OriginalsStatus,
}

/// The newest entry per file id, in first-seen order.
fn dedupe(entries: Vec<RemoteEntry>) -> Vec<RemoteEntry> {
    let mut order: Vec<String> = Vec::new();
    let mut last: HashMap<String, RemoteEntry> = HashMap::new();
    for e in entries {
        if !last.contains_key(&e.id) {
            order.push(e.id.clone());
        }
        last.insert(e.id.clone(), e);
    }
    order
        .into_iter()
        .filter_map(|id| last.remove(&id))
        .collect()
}

impl Mirror {
    /// The lane path of the mirrored page at remote `path`, or `None` for a
    /// file that is not one (counted in `report`).
    pub(crate) fn page_of(
        &self,
        path: &str,
        kind: &EntryKind,
        report: &mut SyncReport,
    ) -> Option<String> {
        if own_path(path) {
            return None;
        }
        match kind {
            EntryKind::Folder => return None,
            EntryKind::Native(_) => {
                report.ignored.native += 1;
                return None;
            }
            EntryKind::File => {}
        }
        if path.starts_with(&format!("{ORIGINALS_FOLDER}/")) {
            report.ignored.originals += 1;
            return None;
        }
        if path.starts_with("archive/") {
            report.ignored.archive += 1;
            return None;
        }
        if !path.ends_with(".md") {
            report.ignored.other_types += 1;
            return None;
        }
        let lane = format!("markdown/instances/{path}");
        if self.scope.is_mirrored(&lane) {
            Some(lane)
        } else {
            report.ignored.unlisted += 1;
            report
                .problems
                .push(format!("{path}: not a page of a mirrored kind"));
            None
        }
    }

    /// Save the newest slipped version's bytes as the observation of the
    /// page's head (`ours`): the ledger observes the head (the version a
    /// decision is conditional on), the proposal holds the slipped bytes.
    /// `false` when they cannot be read.
    pub(crate) async fn observe_slipped(
        &self,
        page_id: &str,
        ours: &RemoteMeta,
        slipped: &[RemoteMeta],
    ) -> bool {
        let Some(last) = slipped.last() else {
            return false;
        };
        if self.too_large(last) {
            return false;
        }
        match self
            .bounded(self.remote.read_version(&ours.file, &last.version))
            .await
        {
            Ok(body) => match self
                .observations
                .save(page_id, &ours.file.id, &ours.version, &body)
            {
                Ok(_) => true,
                Err(e) => {
                    tracing::error!(page_id, error = %e, "mirror: the slipped version cannot be saved");
                    false
                }
            },
            Err(e) => {
                tracing::error!(page_id, error = %e, "mirror: the slipped version cannot be read");
                false
            }
        }
    }

    /// Record versions that slipped in before our accepted write `ours` as a
    /// direct edit (filed at once). Under the gate.
    pub(crate) fn note_slipped(
        &self,
        page_id: &str,
        ours: &RemoteMeta,
        slipped: &[RemoteMeta],
        saved: bool,
    ) -> Result<(), MirrorError> {
        let Some(mut row) = self.db.ledger_get(page_id)? else {
            return Ok(());
        };
        if row.observed_version != ours.version || row.remote_id != ours.file.id {
            return Ok(());
        }
        let (editors, complete) = self.editors_of(slipped);
        row.state = if saved {
            FileState::Edited
        } else {
            FileState::Problem
        };
        row.problem =
            (!saved).then(|| "a version slipped in before our write and cannot be read".to_owned());
        row.editors = editors;
        row.editors_complete = complete;
        row.authors = Vec::new();
        row.observed_sha256.clone_from(&ours.sha256);
        row.observed_decoded_sha256 = None;
        row.observed_ms = 0;
        row.accepted_base = None;
        row.open_proposal = None;
        row.updated_ms = now_ms();
        self.db.ledger_upsert(&row)?;
        tracing::error!(page_id, slipped = ?slipped.iter().map(|v| v.version.as_str()).collect::<Vec<_>>(), "mirror: a version slipped in before our write; it is filed as a direct edit");
        Ok(())
    }

    /// Keep why the client's writes are stopped in the store row, so a
    /// restart does not resume them silently.
    pub(crate) fn persist_halt(&self, why: Option<String>) -> Result<(), MirrorError> {
        if let Some(mut store) = self.db.store_get()?
            && store.halted != why
        {
            store.halted = why;
            self.db.store_put(&store)?;
        }
        Ok(())
    }

    /// The page's archive proposal: the accepted page with `archived: true`,
    /// filed when its file is gone. Under the gate.
    async fn file_archive_locked(
        &self,
        page_id: &str,
        wc: &dyn WorkingCopy,
    ) -> Result<Option<String>, MirrorError> {
        let Some(mut row) = self.db.ledger_get(page_id)? else {
            return Ok(None);
        };
        if row.state != FileState::Missing || self.owners().pages.contains_key(page_id) {
            return Ok(None);
        }
        let wc_err = |e: crate::WorkingCopyError| MirrorError::WorkingCopy(e.to_string());
        let Some(accepted) = wc
            .accepted(page_id)
            .await
            .map_err(wc_err)?
            .filter(|a| sha256_hex(a.as_bytes()) == row.accepted_sha256)
        else {
            return Ok(None);
        };
        let Some(archived) = wc.archived(&accepted).await.map_err(wc_err)? else {
            return Ok(None);
        };
        let sha = sha256_hex(archived.as_bytes());
        if row.observed_decoded_sha256.as_deref() != Some(sha.as_str()) {
            row.observed_decoded_sha256 = Some(sha);
            row.updated_ms = now_ms();
            self.db.ledger_upsert(&row)?;
        }
        let notices = vec![
            "the file was deleted or moved out of the remote folder: accepting archives the page \
             (nothing is written to the store); rejecting writes the accepted page back as a new file"
                .to_owned(),
        ];
        let filed = wc
            .file_proposal(&StoreProposal {
                page_id,
                content: &archived,
                notices: &notices,
                base_sha256: &row.accepted_sha256,
                editors: &row.editors,
                editors_complete: false,
                authors: &row.authors,
                open: row.open_proposal.as_deref(),
                new_object: false,
            })
            .await
            .map_err(wc_err)?;
        match filed {
            Filed::Draft(id) => {
                if row.open_proposal.as_deref() != Some(id.as_str()) {
                    row.open_proposal = Some(id.clone());
                    row.updated_ms = now_ms();
                    self.db.ledger_upsert(&row)?;
                }
                Ok(Some(id))
            }
            Filed::Problem(reason) => {
                row.problem = Some(format!("the file is gone; no archive proposal: {reason}"));
                row.updated_ms = now_ms();
                self.db.ledger_upsert(&row)?;
                Ok(None)
            }
            Filed::NotFiled => Ok(row.open_proposal),
        }
    }

    /// One sync run (see the module documentation). `gate` is the caller's
    /// write gate: taken for each ledger change, never across a remote call.
    ///
    /// # Errors
    ///
    /// The mirror is detached or never claimed its folder, or the ledger
    /// fails. A store that cannot be reached is not an error: the run stops
    /// and says so in its report.
    pub async fn sync(
        &self,
        wc: &dyn WorkingCopy,
        gate: &tokio::sync::Mutex<()>,
    ) -> Result<SyncReport, MirrorError> {
        let Ok(_running) = self.sync_running.try_lock() else {
            return Ok(SyncReport {
                notices: vec!["a sync run is in progress".to_owned()],
                ..SyncReport::default()
            });
        };
        let mut report = SyncReport::default();
        // A first copy into the folder that has not finished: this run
        // resumes it instead of syncing (the next run syncs).
        if self.db.store_get()?.is_some_and(|r| r.seeding)
            && !matches!(
                self.access(),
                Access::Detached | Access::NotOwner(_) | Access::Unclaimed(_)
            )
        {
            if matches!(self.access(), Access::Unavailable { claimed: false, .. }) {
                let started = self.start_with(Some(wc)).await?;
                report.notices.extend(started.notices);
                if !matches!(started.access, Access::Seeding { .. } | Access::Writable) {
                    report.notices.push(format!(
                        "not synced: {}",
                        started.access.reason().unwrap_or_default()
                    ));
                    return Ok(report);
                }
            }
            let seeded = self.seed_locked(wc, gate).await?;
            report.notices.push(match &seeded.stopped {
                Some(why) => format!(
                    "not synced: the copy of the pages to the remote store stopped at {} of {}: \
                     {why}",
                    seeded.done, seeded.total
                ),
                None => format!(
                    "not synced: copied the pages to the remote store ({} of {})",
                    seeded.done, seeded.total
                ),
            });
            return Ok(report);
        }
        match self.access() {
            Access::Detached => {
                return Err(MirrorError::StartRefused(
                    "the mirror is detached".to_owned(),
                ));
            }
            Access::NotOwner(why) | Access::Unclaimed(why) => {
                report.notices.push(format!("not synced: {why}"));
                return Ok(report);
            }
            access @ Access::Seeding { .. } => {
                report.notices.push(format!(
                    "not synced: {}",
                    access.reason().unwrap_or_default()
                ));
                return Ok(report);
            }
            Access::Unavailable { claimed: false, .. } => {
                // Down at the start: the whole start check, now.
                let started = self.start_with(Some(wc)).await?;
                if started.access != Access::Writable {
                    report.notices.extend(started.notices);
                    report
                        .notices
                        .push(format!("not synced: {}", started.access.as_str()));
                    return Ok(report);
                }
            }
            Access::Unavailable { claimed: true, .. } | Access::Writable => {}
        }
        if !self.claimed() {
            return Err(MirrorError::StartRefused(
                "the folder is not claimed; run the start check first".to_owned(),
            ));
        }
        let Some(mut store) = self.db.store_get()? else {
            return Err(MirrorError::StartRefused(
                "the ledger has no store row; run the start check first".to_owned(),
            ));
        };
        if let Some(why) = &store.paused {
            report.paused = Some(why.clone());
            return Ok(report);
        }
        // 1. The marker: readable and ours, or the run stops.
        match self.check_owner().await {
            Ok(()) => {
                if matches!(self.access(), Access::Unavailable { .. }) {
                    self.set_access(Access::Writable);
                }
                self.note_reachable();
            }
            Err(StoreError::Unavailable(why)) => {
                if self.access() == Access::Writable {
                    self.set_access(Access::Unavailable {
                        reason: why.clone(),
                        claimed: true,
                    });
                }
                report
                    .notices
                    .push(format!("the remote store is unavailable: {why}"));
                return Ok(report);
            }
            Err(e) => {
                report.notices.push(format!("not synced: {e}"));
                return Ok(report);
            }
        }
        // 2. The feed, or a full listing.
        let feed = match &store.change_token {
            Some(token) => match self.bounded(self.remote.changes(token)).await {
                Ok(ChangesSince::Changes(c)) => Some((c.entries, c.token)),
                Ok(ChangesSince::Expired) => None,
                Err(e) => return Ok(self.unreachable_run(report, &e)),
            },
            None => None,
        };
        let (entries, token) = match feed {
            Some(f) => f,
            None => {
                report.full_listing = true;
                let token = match self.bounded(self.remote.change_token()).await {
                    Ok(t) => t,
                    Err(e) => return Ok(self.unreachable_run(report, &e)),
                };
                match self.bounded(self.remote.list_folder()).await {
                    Ok(l) => (l, token),
                    Err(e) => return Ok(self.unreachable_run(report, &e)),
                }
            }
        };
        let entries = dedupe(entries);
        // 3. Which ledger rows changed.
        let ledger = self.db.ledger_all()?;
        let by_id: HashMap<&str, &LedgerEntry> =
            ledger.iter().map(|r| (r.remote_id.as_str(), r)).collect();
        let by_page: HashSet<&str> = ledger.iter().map(|r| r.page_id.as_str()).collect();
        let mut present: BTreeMap<String, RemoteEntry> = BTreeMap::new();
        let mut gone: Vec<String> = Vec::new();
        let listed: HashSet<&str> = entries.iter().map(|e| e.id.as_str()).collect();
        // Original files the mirror wrote: looked at below, by file id.
        let originals = self.db.original_all()?;
        let mut originals_reported: Vec<(crate::OriginalRow, Option<RemoteEntry>)> = Vec::new();
        {
            let by_original: HashMap<&str, &crate::OriginalRow> = originals
                .iter()
                .map(|r| (r.remote_id.as_str(), r))
                .collect();
            for e in &entries {
                if let Some(r) = by_original.get(e.id.as_str()) {
                    originals_reported.push(((*r).clone(), Some(e.clone())));
                }
            }
            if report.full_listing {
                for r in &originals {
                    if !listed.contains(r.remote_id.as_str()) {
                        originals_reported.push((r.clone(), None));
                    }
                }
            }
        }
        let original_ids: HashSet<&str> = originals.iter().map(|r| r.remote_id.as_str()).collect();
        let rejected: HashMap<String, crate::RejectedFile> = self
            .db
            .rejected_all()?
            .into_iter()
            .map(|r| (r.remote_id.clone(), r))
            .collect();
        // New files at page paths, and rejected new files seen again.
        let mut new_files: Vec<(String, RemoteEntry)> = Vec::new();
        let mut rejected_seen: Vec<(crate::RejectedFile, RemoteEntry)> = Vec::new();
        for e in &entries {
            if original_ids.contains(e.id.as_str()) {
                continue;
            }
            if !by_id.contains_key(e.id.as_str())
                && let Some(r) = rejected.get(&e.id)
            {
                if e.path.is_some() {
                    rejected_seen.push((r.clone(), e.clone()));
                } else {
                    // Deleted, trashed or moved out: nothing to watch.
                    self.db.rejected_delete(&e.id)?;
                }
                continue;
            }
            if let Some(row) = by_id.get(e.id.as_str()) {
                if e.path.is_some() {
                    present.insert(row.page_id.clone(), e.clone());
                } else {
                    gone.push(row.page_id.clone());
                }
                continue;
            }
            let Some(path) = e.path.as_deref() else {
                continue;
            };
            if !report.full_listing && path.starts_with(&format!("{ORIGINALS_FOLDER}/")) {
                report.notices.push(format!(
                    "an original file changed in the remote store: {path}; the copy here stays"
                ));
            }
            if let Some(page) = self.page_of(path, &e.kind, &mut report) {
                if by_page.contains(page.as_str()) {
                    report.problems.push(format!(
                        "{path}: another file is at the path of a mirrored page"
                    ));
                } else {
                    new_files.push((page, e.clone()));
                }
            }
        }
        if report.full_listing {
            for row in &ledger {
                if !listed.contains(row.remote_id.as_str()) {
                    gone.push(row.page_id.clone());
                }
            }
        }
        // 4. Gone only when a full listing and a lookup by id agree.
        let gone_rows: Vec<&LedgerEntry> = ledger
            .iter()
            .filter(|r| gone.contains(&r.page_id) && r.state != FileState::Missing)
            .collect();
        let mut confirmed: Vec<&LedgerEntry> = Vec::new();
        if !gone_rows.is_empty() {
            let full: HashMap<String, RemoteEntry> = if report.full_listing {
                entries.iter().map(|e| (e.id.clone(), e.clone())).collect()
            } else {
                match self.bounded(self.remote.list_folder()).await {
                    Ok(l) => l.into_iter().map(|e| (e.id.clone(), e)).collect(),
                    Err(e) => return Ok(self.unreachable_run(report, &e)),
                }
            };
            for row in gone_rows {
                if let Some(e) = full.get(&row.remote_id).filter(|e| e.path.is_some()) {
                    present.insert(row.page_id.clone(), e.clone());
                    continue;
                }
                match self.bounded(self.remote.lookup(&row.remote_id)).await {
                    Ok(Some(e)) if e.path.is_some() => {
                        present.insert(row.page_id.clone(), e);
                    }
                    Ok(_) => confirmed.push(row),
                    Err(e) => return Ok(self.unreachable_run(report, &e)),
                }
            }
        }
        // A new file that went away withdraws its proposal; it never counts
        // towards a mass deletion (nothing accepted is lost).
        let (gone_new, confirmed): (Vec<&LedgerEntry>, Vec<&LedgerEntry>) = confirmed
            .into_iter()
            .partition(|r| r.state == FileState::New);
        let live = ledger
            .iter()
            .filter(|r| !matches!(r.state, FileState::Missing | FileState::New))
            .count();
        #[allow(clippy::cast_precision_loss)]
        let unusual = (confirmed.len() >= self.options.mass_deletion_min
            && confirmed.len() as f64 > self.options.mass_deletion_share * live as f64)
            // A small folder emptied completely is unusual too.
            || (live >= 2 && confirmed.len() == live);
        if unusual && store.accept_deletions {
            tracing::warn!(
                gone = confirmed.len(),
                live,
                "mirror: an operator accepted these deletions; archive proposals are filed"
            );
            store.accept_deletions = false;
            store.paused = None;
            self.db.store_put(&store)?;
        } else if unusual {
            let why = format!(
                "{} of {live} mirrored files are gone at once; the sync is paused until an \
                 operator looks (folder access revoked, or a mass deletion)",
                confirmed.len()
            );
            tracing::error!(gone = confirmed.len(), live, "mirror: {why}");
            store.paused = Some(why.clone());
            self.db.store_put(&store)?;
            report.paused = Some(why);
            return Ok(report);
        }
        // 5. Changed files.
        for (page_id, entry) in &present {
            let Some(row) = ledger.iter().find(|r| &r.page_id == page_id) else {
                continue;
            };
            report.checked += 1;
            match self.sync_file(row, entry, wc, gate, &mut report).await {
                Ok(true) => {}
                Ok(false) => report.deferred += 1,
                Err(MirrorError::Store(e @ StoreError::Unavailable(_))) => {
                    report.deferred += 1;
                    return Ok(self.unreachable_run(report, &e));
                }
                Err(MirrorError::Store(StoreError::NotFound(_))) => {
                    // Gone between the feed and the read: next run.
                    report.deferred += 1;
                }
                Err(e) => {
                    tracing::warn!(page_id, error = %e, "mirror sync: a file could not be settled; tried again next run");
                    report.deferred += 1;
                }
            }
        }
        // 5b. Original files: notices only.
        if let Err(e) = self
            .sync_originals(originals_reported, gate, &mut report)
            .await
        {
            return Ok(self.unreachable_run(report, &e));
        }
        // 6. Gone files.
        for row in confirmed {
            if !self.sync_gone(row, wc, gate, &mut report).await? {
                report.deferred += 1;
            }
        }
        for row in gone_new {
            if !self.sync_gone_new(row, wc, gate, &mut report).await? {
                report.deferred += 1;
            }
        }
        // 6b. New files: proposals for new objects; rejected new files that
        // changed since are proposed again.
        for (r, e) in rejected_seen {
            match self.sync_rejected(&r, &e, wc, gate, &mut report).await {
                Ok(true) => {}
                Ok(false) => report.deferred += 1,
                Err(MirrorError::Store(err @ StoreError::Unavailable(_))) => {
                    report.deferred += 1;
                    return Ok(self.unreachable_run(report, &err));
                }
                Err(err) => {
                    tracing::warn!(remote_id = %r.remote_id, error = %err, "mirror sync: a rejected new file could not be looked at; tried again next run");
                    report.deferred += 1;
                }
            }
        }
        for (page, e) in new_files {
            match self.sync_new(&page, &e, None, wc, gate, &mut report).await {
                Ok(true) => {}
                Ok(false) => report.deferred += 1,
                Err(MirrorError::Store(err @ StoreError::Unavailable(_))) => {
                    report.deferred += 1;
                    return Ok(self.unreachable_run(report, &err));
                }
                Err(err) => {
                    tracing::warn!(page_id = %page, error = %err, "mirror sync: a new file could not be looked at; tried again next run");
                    report.deferred += 1;
                }
            }
        }
        // 7. Edits that stood still long enough, new files and archive
        // proposals not filed yet.
        for row in self.db.ledger_all()? {
            let due = match row.state {
                FileState::Edited => {
                    self.settled(&row)
                        && (row.open_proposal.is_none() || row.observed_decoded_sha256.is_none())
                }
                FileState::New => {
                    self.settled(&row)
                        && row.problem.is_none()
                        && (row.open_proposal.is_none() || row.observed_decoded_sha256.is_none())
                }
                FileState::Missing => row.open_proposal.is_none(),
                _ => false,
            };
            if !due {
                continue;
            }
            let _guard = gate.lock().await;
            if row.state == FileState::New {
                match self.file_new_locked(&row.page_id, wc).await {
                    Ok(NewFiled::Draft(id)) => report.filed.push(id),
                    Ok(NewFiled::Problem(why)) => {
                        report.problems.push(format!("{}: {why}", row.remote_path))
                    }
                    Ok(NewFiled::Pending) => {}
                    Err(e) => {
                        tracing::warn!(page_id = %row.page_id, error = %e, "mirror sync: the proposal for a new object is not filed yet");
                    }
                }
                continue;
            }
            let filed = if row.state == FileState::Missing {
                self.file_archive_locked(&row.page_id, wc).await
            } else {
                self.file_proposal_locked(&row.page_id, wc).await
            };
            match filed {
                Ok(Some(id)) => report.filed.push(id),
                Ok(None) => {}
                Err(e) => {
                    tracing::warn!(page_id = %row.page_id, error = %e, "mirror sync: the store proposal is not filed yet");
                }
            }
        }
        // 8. Done: the token advances only when nothing was left over.
        if report.deferred == 0 {
            store.change_token = Some(token);
        }
        store.last_sync_ms = Some(now_ms());
        store.last_report = serde_json::to_string(&report).ok();
        self.db.store_put(&store)?;
        if !report.observed.is_empty() || !report.missing.is_empty() || !report.problems.is_empty()
        {
            tracing::info!(observed = ?report.observed, missing = ?report.missing, problems = ?report.problems, filed = ?report.filed, "mirror sync");
        }
        Ok(report)
    }

    /// A run that met an unreachable store: the breaker opens; nothing is
    /// lost (the token did not advance).
    fn unreachable_run(&self, mut report: SyncReport, e: &StoreError) -> SyncReport {
        if matches!(e, StoreError::Unavailable(_)) && self.access() == Access::Writable {
            self.set_access(Access::Unavailable {
                reason: e.to_string(),
                claimed: self.claimed(),
            });
        }
        report.notices.push(format!("the sync run stopped: {e}"));
        report
    }

    /// One changed file of ledger row `row`. `Ok(false)`: left for the next
    /// run.
    async fn sync_file(
        &self,
        row: &LedgerEntry,
        entry: &RemoteEntry,
        wc: &dyn WorkingCopy,
        gate: &tokio::sync::Mutex<()>,
        report: &mut SyncReport,
    ) -> Result<bool, MirrorError> {
        let page_id = row.page_id.as_str();
        let file = RemoteRef {
            key: self.remote_key(&row.remote_path)?,
            id: row.remote_id.clone(),
        };
        // Renamed or moved inside the folder: the same page; the name is put
        // back so the folder keeps its layout.
        if let Some(path) = entry.path.as_deref()
            && path != row.remote_path
        {
            // A rename adds no content version; it is skipped while a write
            // holds the page, and a failure leaves this one file for the next
            // run instead of stopping the run.
            if self.owners().pages.contains_key(page_id) {
                return Ok(false);
            }
            if self.access() == Access::Writable && self.remote.halted().is_none() {
                let at = RemoteRef {
                    key: self.remote_key(path)?,
                    id: row.remote_id.clone(),
                };
                match self.bounded(self.remote.rename(&at, &file.key)).await {
                    Ok(()) => {
                        report.renamed.push(page_id.to_owned());
                        report.notices.push(format!(
                            "{page_id}: its file was renamed to {path}; the name was put back"
                        ));
                    }
                    Err(StoreError::Changed(_)) => report.problems.push(format!(
                        "{page_id}: its file was renamed to {path}, and its own name is taken"
                    )),
                    Err(e) => {
                        tracing::warn!(page_id, error = %e, "mirror sync: the file's name could not be put back; tried again next run");
                        return Ok(false);
                    }
                }
            } else {
                report.notices.push(format!(
                    "{page_id}: its file was renamed to {path}; the name is put back once the store is writable"
                ));
            }
        }
        let versions = self.bounded(self.remote.versions(&file)).await?;
        let Some(head) = versions.last().cloned() else {
            return Ok(true);
        };
        let pos = |v: &str| versions.iter().position(|m| m.version == v);
        // A version that slipped in before our accepted write and was not
        // listed when the write checked: a direct edit nobody saw.
        if row.state == FileState::InStep
            && let Some(base) = row.accepted_base.as_deref()
            && let (Some(i), Some(j)) = (pos(base), pos(&row.accepted_version))
        {
            if j > i + 1 {
                let slipped = versions[i + 1..j].to_vec();
                let ours = versions[j].clone();
                let why = format!(
                    "versions {:?} of {} slipped in before our write {}",
                    slipped
                        .iter()
                        .map(|v| v.version.as_str())
                        .collect::<Vec<_>>(),
                    row.remote_path,
                    ours.version
                );
                self.remote.halt(why.clone());
                self.persist_halt(Some(why))?;
                if head.version == ours.version {
                    let saved = self.observe_slipped(page_id, &ours, &slipped).await;
                    let _guard = gate.lock().await;
                    if !self.unchanged(row)? {
                        return Ok(false);
                    }
                    self.note_slipped(page_id, &ours, &slipped, saved)?;
                    report.observed.push(page_id.to_owned());
                    return Ok(true);
                }
                // Later versions on top: they are filed as edits below, the
                // slipped ones' editors with them.
            } else {
                let _guard = gate.lock().await;
                if self.unchanged(row)? {
                    let Some(mut r) = self.db.ledger_get(&row.page_id)? else {
                        return Ok(false);
                    };
                    r.accepted_base = None;
                    self.db.ledger_upsert(&r)?;
                }
            }
        }
        if head.version == row.observed_version {
            return Ok(true);
        }
        let (later, gap) = match pos(&row.observed_version) {
            Some(i) => (versions[i + 1..].to_vec(), false),
            None => match pos(&row.accepted_version) {
                Some(i) => (versions[i + 1..].to_vec(), true),
                None => (versions.clone(), true),
            },
        };
        // Versions with the bytes the file was in step with: a metadata edit.
        if row.state == FileState::InStep
            && !gap
            && !row.observed_sha256.is_empty()
            && later.iter().all(|v| v.sha256 == row.observed_sha256)
        {
            let _guard = gate.lock().await;
            if !self.unchanged(row)? {
                return Ok(false);
            }
            let Some(mut r) = self.db.ledger_get(&row.page_id)? else {
                return Ok(false);
            };
            r.write_base.clone_from(&head.version);
            r.observed_version.clone_from(&head.version);
            r.updated_ms = now_ms();
            self.db.ledger_upsert(&r)?;
            report.in_step.push(page_id.to_owned());
            return Ok(true);
        }
        let (editors, complete) = self.editors_of(&later);
        let body = if self.too_large(&head) {
            None
        } else {
            let b = self
                .bounded(self.remote.read_version(&file, &head.version))
                .await?;
            self.observations
                .save(page_id, &file.id, &head.version, &b)?;
            self.step(MirrorStep::SyncObserved).await;
            Some(b)
        };
        // Decodes to the accepted page: nothing to decide.
        let accepted = wc
            .accepted(page_id)
            .await
            .map_err(|e| MirrorError::WorkingCopy(e.to_string()))?
            .filter(|a| sha256_hex(a.as_bytes()) == row.accepted_sha256);
        let same_as_accepted = match (&body, &accepted) {
            (Some(b), Some(a)) => self
                .options
                .codec
                .decode(b, Some(a))
                .is_ok_and(|d| d.notices.is_empty() && d.content == *a),
            _ => false,
        };
        let _guard = gate.lock().await;
        if !self.unchanged(row)? {
            return Ok(false);
        }
        let Some(mut r) = self.db.ledger_get(&row.page_id)? else {
            return Ok(false);
        };
        if same_as_accepted && r.open_proposal.is_none() {
            r.write_base.clone_from(&head.version);
            r.observed_version.clone_from(&head.version);
            r.observed_sha256.clone_from(&head.sha256);
            r.observed_decoded_sha256 = Some(r.accepted_sha256.clone());
            r.state = FileState::InStep;
            r.editors = Vec::new();
            r.editors_complete = true;
            r.authors = Vec::new();
            r.problem = None;
            r.updated_ms = now_ms();
            self.db.ledger_upsert(&r)?;
            report.in_step.push(page_id.to_owned());
            return Ok(true);
        }
        // Edits since the accepted version accumulate while undecided.
        let new_object = r.state == FileState::New;
        if matches!(
            r.state,
            FileState::Edited | FileState::Problem | FileState::Missing | FileState::New
        ) {
            for e in editors {
                if !r.editors.contains(&e) {
                    r.editors.push(e);
                }
            }
            r.editors_complete = r.editors_complete && complete && !gap;
        } else {
            r.editors = editors;
            r.authors = Vec::new();
            r.editors_complete = complete && !gap;
        }
        r.observed_version.clone_from(&head.version);
        r.observed_sha256.clone_from(&head.sha256);
        r.observed_decoded_sha256 = None;
        r.observed_ms = now_ms();
        let readable = body
            .as_ref()
            .is_some_and(|b| std::str::from_utf8(b).is_ok());
        if readable {
            r.state = if new_object {
                FileState::New
            } else {
                FileState::Edited
            };
            r.problem = None;
        } else {
            // A new object stays one (it has no accepted page to restore);
            // its proposal cannot be accepted until a readable version comes.
            r.state = if new_object {
                FileState::New
            } else {
                FileState::Problem
            };
            r.problem = Some(if body.is_none() {
                "the newest version is larger than the read limit".to_owned()
            } else {
                "the newest version is not UTF-8 text".to_owned()
            });
            report.problems.push(format!(
                "{page_id}: {}",
                r.problem.clone().unwrap_or_default()
            ));
        }
        r.updated_ms = now_ms();
        self.db.ledger_upsert(&r)?;
        self.step(MirrorStep::SyncNoted).await;
        report.observed.push(page_id.to_owned());
        Ok(true)
    }

    /// Whether `row` is still what the ledger holds and no write holds its
    /// page. Under the gate.
    fn unchanged(&self, row: &LedgerEntry) -> Result<bool, MirrorError> {
        if self.owners().pages.contains_key(&row.page_id) {
            return Ok(false);
        }
        Ok(self.db.ledger_get(&row.page_id)?.is_some_and(|now| {
            now.observed_version == row.observed_version
                && now.state == row.state
                && now.remote_id == row.remote_id
                && now.open_proposal == row.open_proposal
        }))
    }

    /// A page whose file is confirmed gone: missing, with an archive
    /// proposal. `Ok(false)`: left for the next run.
    async fn sync_gone(
        &self,
        row: &LedgerEntry,
        wc: &dyn WorkingCopy,
        gate: &tokio::sync::Mutex<()>,
        report: &mut SyncReport,
    ) -> Result<bool, MirrorError> {
        let _guard = gate.lock().await;
        if !self.unchanged(row)? {
            return Ok(false);
        }
        let Some(mut r) = self.db.ledger_get(&row.page_id)? else {
            return Ok(false);
        };
        r.state = FileState::Missing;
        r.problem = Some("the file was deleted or moved out of the remote folder".to_owned());
        r.observed_version = String::new();
        r.observed_sha256 = String::new();
        r.observed_decoded_sha256 = None;
        r.editors_complete = false;
        r.observed_ms = 0;
        r.updated_ms = now_ms();
        self.db.ledger_upsert(&r)?;
        report.missing.push(r.page_id.clone());
        match self.file_archive_locked(&r.page_id, wc).await {
            Ok(Some(id)) => report.filed.push(id),
            Ok(None) => {}
            Err(e) => {
                tracing::warn!(page_id = %r.page_id, error = %e, "mirror sync: the archive proposal is not filed yet");
            }
        }
        Ok(true)
    }

    /// What the product shows: last sync, reachability, edits waiting for a
    /// decision, the problem list, files ignored.
    ///
    /// # Errors
    ///
    /// The ledger cannot be read.
    pub fn status(&self) -> Result<StoreStatus, MirrorError> {
        let store = self.db.store_get()?;
        let access = self.access();
        let last: SyncReport = store
            .as_ref()
            .and_then(|s| s.last_report.as_deref())
            .and_then(|r| serde_json::from_str(r).ok())
            .unwrap_or_default();
        let ledger = self.db.ledger_all()?;
        Ok(StoreStatus {
            backend: self.remote.backend().to_owned(),
            target: self.remote.target(),
            access: access.as_str().to_owned(),
            reason: access.reason(),
            reachable: !matches!(access, Access::Unavailable { .. }),
            claimed: self.claimed(),
            generation: store.as_ref().map(|s| s.generation),
            last_sync_ms: store.as_ref().and_then(|s| s.last_sync_ms),
            paused: store.as_ref().and_then(|s| s.paused.clone()),
            halted: self
                .remote
                .halted()
                .or_else(|| store.as_ref().and_then(|s| s.halted.clone())),
            waiting: ledger
                .iter()
                .filter(|r| matches!(r.state, FileState::Edited | FileState::New))
                .map(|r| WaitingEdit {
                    page_id: r.page_id.clone(),
                    proposal: r.open_proposal.clone(),
                    editors: r.editors.clone(),
                    editors_complete: r.editors_complete,
                    since_ms: r.observed_ms,
                    new_object: r.state == FileState::New,
                })
                .collect(),
            problems: ledger
                .iter()
                .filter(|r| {
                    matches!(r.state, FileState::Problem | FileState::Missing)
                        || (r.state == FileState::New && r.problem.is_some())
                })
                .map(|r| ProblemPage {
                    page_id: r.page_id.clone(),
                    state: r.state.as_str().to_owned(),
                    reason: r.problem.clone(),
                    proposal: r.open_proposal.clone(),
                })
                .collect(),
            ignored: last.ignored,
            notices: last.notices,
            folder_problems: last.problems,
            pending_writes: self.pending_count()?,
            in_step: ledger
                .iter()
                .filter(|r| r.state == FileState::InStep)
                .count(),
            seeding: store
                .as_ref()
                .filter(|s| s.seeding)
                .map(|s| crate::seed::seed_progress(s, ledger.len())),
            originals: self.originals_status()?,
        })
    }

    /// An operator looked: the paused sync runs again, and the store client
    /// writes again after it stopped on its own. With `accept_deletions`
    /// the next run files the archive proposals of the deletions it would
    /// pause on (once). Answers `(was paused, was halted)`.
    ///
    /// # Errors
    ///
    /// The ledger cannot be written.
    pub fn resume(&self, accept_deletions: bool) -> Result<(bool, bool), MirrorError> {
        let mut paused = false;
        let mut halted = self.remote.clear_halt();
        if let Some(mut store) = self.db.store_get()? {
            paused = store.paused.take().is_some();
            halted |= store.halted.take().is_some();
            store.accept_deletions = accept_deletions;
            self.db.store_put(&store)?;
        }
        if paused || halted {
            tracing::warn!(paused, halted, "mirror: resumed by an operator");
        }
        Ok((paused, halted))
    }

    /// The accepted bytes of a problem page written back over its file (or
    /// as a new file when it is gone), conditional on the observed version.
    /// The caller passes the accepted page (what the working copy holds);
    /// any open store proposal of the page stays for the caller to close.
    ///
    /// # Errors
    ///
    /// The page is not a problem, or the write fails.
    pub async fn restore<'g>(
        &self,
        gate: &'g tokio::sync::Mutex<()>,
        guard: tokio::sync::MutexGuard<'g, ()>,
        page_id: &str,
        accepted: &str,
        principal: Option<&str>,
        wc: &dyn WorkingCopy,
    ) -> (
        tokio::sync::MutexGuard<'g, ()>,
        Result<RemoteMeta, MirrorError>,
    ) {
        let base = sha256_hex(accepted.as_bytes());
        let req = crate::WriteRequest {
            page_id,
            content: accepted,
            base_sha256: Some(&base),
            operation: Some(crate::Operation::Restore),
            principal,
            kind: crate::JournalKind::Restore,
            ..crate::WriteRequest::default()
        };
        self.write_sequence(gate, guard, &req, wc).await
    }
}

/// What filing a proposal for a new object did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum NewFiled {
    /// The open proposal is this draft.
    Draft(String),
    /// The file cannot be a new object (why). Without an open proposal its
    /// ledger row is dropped: the file is on the run's problem list only.
    Problem(String),
    /// Not filed now (still settling, a write holds the page, the
    /// observation is not saved, or the working copy files nothing).
    Pending,
}

/// A top-level string field of a page's header, read with the parser the
/// gateway validates with. `None` when the page has no parseable header or
/// the field is not a non-empty string.
fn front_matter_field(content: &str, key: &str) -> Option<String> {
    let page = escurel_md::parse(content).ok()?;
    page.frontmatter
        .fields
        .get(key)
        .and_then(escurel_md::YamlValue::as_str)
        .filter(|v| !v.is_empty())
        .map(str::to_owned)
}

impl Mirror {
    /// Why the decoded `content` of a new file at page `page_id` cannot be
    /// proposed as a new object, or `None`: no page may exist at its path
    /// here, and the header must name a mirrored kind that is the kind of
    /// its folder and an id that is the file's name.
    async fn new_object_problem(
        &self,
        page_id: &str,
        content: &str,
        wc: &dyn WorkingCopy,
    ) -> Result<Option<String>, MirrorError> {
        let wc_err = |e: crate::WorkingCopyError| MirrorError::WorkingCopy(e.to_string());
        if wc.accepted(page_id).await.map_err(wc_err)?.is_some() {
            return Ok(Some(format!(
                "a page {page_id} already exists here; the new file is not taken"
            )));
        }
        let folder_kind = page_id
            .strip_prefix("markdown/instances/")
            .and_then(|r| r.split_once('/'))
            .map(|(k, _)| k.to_owned())
            .unwrap_or_default();
        let Some(kind) = front_matter_field(content, "skill") else {
            return Ok(Some(
                "the file has no header naming its kind (`skill`)".to_owned(),
            ));
        };
        if !self.scope.kinds().any(|k| k == kind) {
            return Ok(Some(format!("the header's kind `{kind}` is not mirrored")));
        }
        if kind != folder_kind {
            return Ok(Some(format!(
                "the header's kind `{kind}` is not the kind of its folder `{folder_kind}`"
            )));
        }
        let Some(id) = front_matter_field(content, "id") else {
            return Ok(Some("the header names no `id`".to_owned()));
        };
        // The id is the file's name, as for every page here
        // (`<kind>/<id>.md`): two files cannot then claim one id, and an id
        // that exists here is the page path checked above.
        let stem = page_id
            .rsplit('/')
            .next()
            .and_then(|n| n.strip_suffix(".md"))
            .unwrap_or_default();
        if id != stem {
            return Ok(Some(format!(
                "the header's id `{id}` is not the file's name `{stem}`"
            )));
        }
        Ok(None)
    }

    /// File the `new` ledger row of `page_id` as a proposal for a new
    /// object (or supersede its open one). Under the gate; nothing while a
    /// write holds the page or the version still settles.
    pub(crate) async fn file_new_locked(
        &self,
        page_id: &str,
        wc: &dyn WorkingCopy,
    ) -> Result<NewFiled, MirrorError> {
        let Some(mut row) = self.db.ledger_get(page_id)? else {
            return Ok(NewFiled::Pending);
        };
        if row.state != FileState::New || self.owners().pages.contains_key(page_id) {
            return Ok(NewFiled::Pending);
        }
        if !self.settled(&row) {
            return Ok(row.open_proposal.map_or(NewFiled::Pending, NewFiled::Draft));
        }
        let Some(body) = self
            .observations
            .load(page_id, &row.remote_id, &row.observed_version)?
        else {
            tracing::warn!(page_id, version = %row.observed_version, "mirror: the new file's version is not saved; no proposal filed yet");
            return Ok(NewFiled::Pending);
        };
        let decoded = match self.options.codec.decode(&body, None) {
            Ok(d) => Ok(d),
            Err(e) => Err(format!("the file cannot be read as a page: {e}")),
        };
        let problem = match &decoded {
            Ok(d) => self.new_object_problem(page_id, &d.content, wc).await?,
            Err(why) => Some(why.clone()),
        };
        let filed = match (&decoded, problem) {
            (_, Some(why)) => Filed::Problem(why),
            (Ok(d), None) => wc
                .file_proposal(&StoreProposal {
                    page_id,
                    content: &d.content,
                    notices: &d.notices,
                    base_sha256: "",
                    editors: &row.editors,
                    editors_complete: row.editors_complete,
                    authors: &row.authors,
                    open: row.open_proposal.as_deref(),
                    new_object: true,
                })
                .await
                .map_err(|e| MirrorError::WorkingCopy(e.to_string()))?,
            (Err(_), None) => unreachable!("an undecodable file is a problem"),
        };
        let decoded_sha = decoded.as_ref().map_or_else(
            |_| row.observed_sha256.clone(),
            |d| sha256_hex(d.content.as_bytes()),
        );
        match filed {
            Filed::Draft(id) => {
                if row.open_proposal.as_deref() != Some(id.as_str())
                    || row.observed_decoded_sha256.as_deref() != Some(decoded_sha.as_str())
                    || row.problem.is_some()
                {
                    row.open_proposal = Some(id.clone());
                    row.observed_decoded_sha256 = Some(decoded_sha);
                    row.problem = None;
                    row.updated_ms = now_ms();
                    self.db.ledger_upsert(&row)?;
                }
                tracing::info!(page_id, draft_id = %id, "mirror: a new file in the remote store is proposed as a new object");
                Ok(NewFiled::Draft(id))
            }
            Filed::Problem(why) => {
                if row.open_proposal.is_none() {
                    // Nothing proposed yet: the file is no object of ours.
                    self.db.ledger_delete(page_id)?;
                } else {
                    // The open proposal stays (it can still be rejected);
                    // it cannot be accepted until a version is fine again.
                    row.problem = Some(why.clone());
                    row.observed_decoded_sha256 = Some(decoded_sha);
                    row.updated_ms = now_ms();
                    self.db.ledger_upsert(&row)?;
                }
                tracing::warn!(page_id, reason = %why, "mirror: a new file in the remote store cannot be proposed");
                Ok(NewFiled::Problem(why))
            }
            Filed::NotFiled => Ok(NewFiled::Pending),
        }
    }

    /// A new file at page path `page_id` (no ledger row): its newest version
    /// is saved, a `new` ledger row recorded and, once settled, filed.
    /// `Ok(false)`: left for the next run.
    async fn sync_new(
        &self,
        page_id: &str,
        entry: &RemoteEntry,
        // The rejected-file record of `entry`, when it is a rejected new file
        // edited again: dropped once the file is at its page path.
        rejected: Option<&str>,
        wc: &dyn WorkingCopy,
        gate: &tokio::sync::Mutex<()>,
        report: &mut SyncReport,
    ) -> Result<bool, MirrorError> {
        let Some(path) = entry.path.as_deref() else {
            return Ok(true);
        };
        let Some(remote_path) = self.scope.remote_path(page_id) else {
            return Ok(true);
        };
        let mut file = RemoteRef {
            key: self.remote_key(path)?,
            id: entry.id.clone(),
        };
        // A rejected file edited in the archive: back to its page path, so
        // that accepting it adopts it where the page lives.
        if path != remote_path {
            let to = self.remote_key(&remote_path)?;
            match self.bounded(self.remote.rename(&file, &to)).await {
                Ok(()) => {
                    report.renamed.push(page_id.to_owned());
                    file.key = to;
                }
                Err(StoreError::Changed(_)) => {
                    report.problems.push(format!(
                        "{path}: proposed again as {page_id}, but its path is taken"
                    ));
                    return Ok(true);
                }
                Err(e) => return Err(e.into()),
            }
        }
        // At its page path from here on: a failure below leaves a new file
        // there, which the next run proposes like any other.
        if let Some(id) = rejected {
            self.db.rejected_delete(id)?;
        }
        let versions = self.bounded(self.remote.versions(&file)).await?;
        let Some(head) = versions.last().cloned() else {
            return Ok(true);
        };
        if self.too_large(&head) {
            report.problems.push(format!(
                "{path}: a new file larger than the read limit; not proposed"
            ));
            return Ok(true);
        }
        let body = self
            .bounded(self.remote.read_version(&file, &head.version))
            .await?;
        self.observations
            .save(page_id, &file.id, &head.version, &body)?;
        let (editors, complete) = self.editors_of(&versions);
        let _guard = gate.lock().await;
        if self.owners().pages.contains_key(page_id) {
            return Ok(false);
        }
        if self.db.ledger_get(page_id)?.is_some() {
            report.problems.push(format!(
                "{path}: another file is at the path of a mirrored page"
            ));
            return Ok(true);
        }
        self.db.ledger_upsert(&LedgerEntry {
            page_id: page_id.to_owned(),
            remote_id: file.id.clone(),
            remote_path,
            accepted_sha256: String::new(),
            accepted_version: String::new(),
            write_base: String::new(),
            observed_version: head.version.clone(),
            observed_sha256: head.sha256.clone(),
            observed_decoded_sha256: None,
            editors,
            editors_complete: complete,
            authors: Vec::new(),
            state: FileState::New,
            open_proposal: None,
            updated_ms: now_ms(),
            observed_ms: now_ms(),
            accepted_base: None,
            problem: None,
        })?;
        match self.file_new_locked(page_id, wc).await? {
            NewFiled::Draft(id) => {
                report.new_objects.push(page_id.to_owned());
                report.filed.push(id);
            }
            NewFiled::Problem(why) => report.problems.push(format!("{path}: {why}")),
            NewFiled::Pending => report.new_objects.push(page_id.to_owned()),
        }
        Ok(true)
    }

    /// A rejected new file seen again: proposed again when it holds other
    /// bytes than the version rejected, otherwise left alone.
    async fn sync_rejected(
        &self,
        rejected: &crate::RejectedFile,
        entry: &RemoteEntry,
        wc: &dyn WorkingCopy,
        gate: &tokio::sync::Mutex<()>,
        report: &mut SyncReport,
    ) -> Result<bool, MirrorError> {
        let Some(path) = entry.path.as_deref() else {
            return Ok(true);
        };
        let file = RemoteRef {
            key: self.remote_key(path)?,
            id: entry.id.clone(),
        };
        let versions = self.bounded(self.remote.versions(&file)).await?;
        let Some(head) = versions.last() else {
            return Ok(true);
        };
        if head.version == rejected.version
            || (!head.sha256.is_empty() && head.sha256 == rejected.sha256)
        {
            return Ok(true);
        }
        // Where it is now, when that is a page path; else where it was.
        let page = if path.starts_with(&format!("{}/", crate::dismiss::ARCHIVE_FOLDER)) {
            rejected.page_id.clone()
        } else {
            let mut scratch = SyncReport::default();
            self.page_of(path, &entry.kind, &mut scratch)
                .unwrap_or_else(|| rejected.page_id.clone())
        };
        // The rejected record is kept until the file is back at its page
        // path (`sync_new` drops it there): a run that cannot move it back
        // leaves it for the next run instead of forgetting it.
        if self.db.ledger_get(&page)?.is_some() {
            report.problems.push(format!(
                "{path}: a rejected new file changed, and its page path is taken"
            ));
            return Ok(true);
        }
        report.notices.push(format!(
            "{path}: a rejected new file was edited again; it is proposed again"
        ));
        self.sync_new(&page, entry, Some(&rejected.remote_id), wc, gate, report)
            .await
    }

    /// A new file confirmed gone before anyone decided it: its proposal is
    /// withdrawn and its ledger row dropped. `Ok(false)`: left for the next
    /// run.
    async fn sync_gone_new(
        &self,
        row: &LedgerEntry,
        wc: &dyn WorkingCopy,
        gate: &tokio::sync::Mutex<()>,
        report: &mut SyncReport,
    ) -> Result<bool, MirrorError> {
        let _guard = gate.lock().await;
        if !self.unchanged(row)? {
            return Ok(false);
        }
        if let Some(id) = row.open_proposal.as_deref() {
            wc.withdraw_proposal(
                id,
                "withdrawn: the new file was deleted or moved out of the remote folder",
            )
            .await
            .map_err(|e| MirrorError::WorkingCopy(e.to_string()))?;
        }
        self.db.ledger_delete(&row.page_id)?;
        report.notices.push(format!(
            "{}: a new file left the remote folder before a decision; its proposal is withdrawn",
            row.page_id
        ));
        Ok(true)
    }
}

#[cfg(test)]
mod new_object_tests {
    use super::front_matter_field;

    #[test]
    fn front_matter_fields_are_read_at_the_top_level_only() {
        let page = "---\nkind: instance\nskill: \"customer\"\nnested:\n  id: no\nid: acme\n---\nid: body\n";
        assert_eq!(
            front_matter_field(page, "skill").as_deref(),
            Some("customer")
        );
        assert_eq!(front_matter_field(page, "id").as_deref(), Some("acme"));
        assert_eq!(front_matter_field(page, "owner"), None);
        assert_eq!(front_matter_field("# no header\nid: x\n", "id"), None);
        assert_eq!(
            front_matter_field("---\nkind: instance\nid: [a]\n---\n", "id"),
            None
        );
    }
}
