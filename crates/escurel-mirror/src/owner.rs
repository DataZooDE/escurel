//! Who owns the remote folder, and the start check.
//!
//! Each deployment has an instance id kept **outside** its backup bundle
//! ([`crate::MirrorOptions::instance_id`]). The folder holds an ownership
//! marker ([`MARKER_PATH`]) naming the instance and a generation. The marker
//! is claimed with a conditional write before recovery, probes or sync, read
//! again on each sync run and before a write after a pause; when it names
//! another instance, every change is refused. A restored copy of a system
//! therefore finds a foreign owner and stays read only, until an operator
//! takes over ([`Mirror::take_over`]), which raises the generation.
//!
//! [`Mirror::start`] runs the start check: the target is the one the ledger
//! was written for, the marker is ours (or claimed for a first start in an
//! empty folder), and a probe in a folder of its own writes, reads, replaces
//! if unchanged, is refused when changed, moves and deletes a test file.
//! Wrong credentials or a different target stop the start
//! ([`MirrorError::StartRefused`]); a store that is only unreachable while a
//! ledger exists starts read only.

use bytes::Bytes;
use escurel_storage::{RemoteMeta, RemoteRef, StoreError};
use serde::{Deserialize, Serialize};

use crate::db::{StoreRow, now_ms};
use crate::{Access, FileState, LedgerEntry, Mirror, MirrorError, MirrorStep, WorkingCopy};

/// The ownership marker's path in the remote folder.
pub const MARKER_PATH: &str = "escurel-owner.json";

/// The folder the start probe writes its test file in.
pub const PROBE_FOLDER: &str = "escurel-probe";

/// A marker larger than this is not read.
const MARKER_MAX_BYTES: u64 = 4096;

/// What the ownership marker holds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Marker {
    pub instance_id: String,
    pub generation: i64,
    /// When it was last claimed (ms since the epoch); informational.
    #[serde(default)]
    pub claimed_ms: i64,
}

/// What [`Mirror::start`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StartReport {
    pub access: Access,
    /// What an operator should know (read only because ..., leftovers of an
    /// earlier probe removed, ...).
    pub notices: Vec<String>,
}

/// `true` for a path the mirror keeps for itself in the folder (the marker,
/// the probe's files): never a page, never counted.
#[must_use]
pub(crate) fn own_path(path: &str) -> bool {
    path == MARKER_PATH || path.starts_with(&format!("{PROBE_FOLDER}/"))
}

fn refused(why: impl Into<String>) -> MirrorError {
    MirrorError::StartRefused(why.into())
}

impl Mirror {
    fn instance_id(&self) -> Result<String, MirrorError> {
        self.options
            .instance_id
            .clone()
            .filter(|i| !i.trim().is_empty())
            .ok_or_else(|| refused("no instance id is configured for this deployment"))
    }

    /// The marker's newest version and what it says. `Ok(None)`: there is
    /// none. A marker that cannot be read as one counts as foreign.
    pub(crate) async fn read_marker(&self) -> Result<Option<(RemoteMeta, Marker)>, StoreError> {
        self.prober().read_marker().await
    }

    /// The probe and the marker's reader over this mirror's store.
    pub(crate) fn prober(&self) -> Prober<'_> {
        Prober {
            remote: self.remote.as_ref(),
            tenant: &self.tenant,
            timeout: self.options.remote_timeout,
            hook: self.hook.as_ref(),
        }
    }

    pub(crate) fn marker_key(&self) -> Result<escurel_storage::Key, StoreError> {
        escurel_storage::Key::new(self.tenant.clone(), MARKER_PATH)
            .map_err(|e| StoreError::Io(std::io::Error::other(e.to_string())))
    }

    /// One remote call within [`crate::MirrorOptions::remote_timeout`].
    pub(crate) async fn bounded<T>(
        &self,
        call: impl std::future::Future<Output = Result<T, StoreError>>,
    ) -> Result<T, StoreError> {
        match tokio::time::timeout(self.options.remote_timeout, call).await {
            Ok(r) => r,
            Err(_) => Err(StoreError::Unavailable(format!(
                "remote store did not answer within {:?}",
                self.options.remote_timeout
            ))),
        }
    }

    fn marker_body(instance_id: &str, generation: i64) -> Bytes {
        let marker = Marker {
            instance_id: instance_id.to_owned(),
            generation,
            claimed_ms: now_ms(),
        };
        Bytes::from(serde_json::to_vec_pretty(&marker).unwrap_or_default())
    }

    /// Record a claimed marker in the store row and in memory. Only the
    /// claim's fields change, in the row as it is now (`row` only when there
    /// is none): a copy or a sync run that wrote the row meanwhile keeps
    /// what it wrote.
    fn record_claim(
        &self,
        row: Option<StoreRow>,
        instance_id: &str,
        generation: i64,
        meta: &RemoteMeta,
    ) -> Result<(), MirrorError> {
        let mut row = self.db.store_get()?.or(row).unwrap_or_default();
        row.target = self.remote.target();
        instance_id.clone_into(&mut row.instance_id);
        row.generation = generation;
        row.marker_id = Some(meta.file.id.clone());
        row.marker_version = Some(meta.version.clone());
        self.db.store_put(&row)?;
        self.claimed
            .store(true, std::sync::atomic::Ordering::SeqCst);
        *self
            .owner_checked
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(std::time::Instant::now());
        Ok(())
    }

    /// Write our claim over the marker `meta` (ours, or one we take over),
    /// conditional on its version.
    async fn claim_marker(
        &self,
        row: Option<StoreRow>,
        meta: &RemoteMeta,
        instance_id: &str,
        generation: i64,
    ) -> Result<RemoteMeta, StoreError> {
        let claimed = self
            .bounded(self.remote.replace(
                &meta.file,
                Self::marker_body(instance_id, generation),
                &meta.version,
            ))
            .await?;
        self.record_claim(row, instance_id, generation, &claimed)
            .map_err(|e| StoreError::Io(std::io::Error::other(e.to_string())))?;
        self.step(MirrorStep::MarkerClaimed).await;
        Ok(claimed)
    }

    /// The start check (see the module documentation). Sets
    /// [`Mirror::access`] and answers what it found.
    ///
    /// # Errors
    ///
    /// [`MirrorError::StartRefused`] when the deployment must not start:
    /// wrong credentials, a different target than the ledger's, a store that
    /// does not honour conditional writes, or one that is unreachable at a
    /// first start (no ledger yet).
    pub async fn start(&self) -> Result<StartReport, MirrorError> {
        self.start_with(None).await
    }

    /// [`Self::start`] that also looks at the working copy: a first start
    /// with an empty folder and mirrored pages in the working copy claims
    /// the folder for a first copy of those pages ([`Self::seed`], run by
    /// the caller afterwards); the mirror stays [`Access::Seeding`] until
    /// the copy is done.
    ///
    /// # Errors
    ///
    /// As [`Self::start`]; also when the working copy cannot list its pages.
    pub async fn start_with_working_copy(
        &self,
        wc: &dyn WorkingCopy,
    ) -> Result<StartReport, MirrorError> {
        self.start_with(Some(wc)).await
    }

    pub(crate) async fn start_with(
        &self,
        wc: Option<&dyn WorkingCopy>,
    ) -> Result<StartReport, MirrorError> {
        let instance_id = self.instance_id()?;
        let target = self.remote.target();
        let row = self.db.store_get()?;
        // A row that records no claim holds only the intent of a first copy
        // (written before the marker is created): still a first start.
        let has_ledger = row.as_ref().is_some_and(|r| r.marker_id.is_some())
            || !self.db.ledger_all()?.is_empty();
        if let Some(r) = &row
            && r.target != target
        {
            return Err(refused(format!(
                "the remote store is {target}, but the ledger was written for {}",
                r.target
            )));
        }
        let mut notices = Vec::new();
        let unreachable = |e: StoreError, notices: Vec<String>| {
            if has_ledger {
                let access = Access::Unavailable {
                    reason: e.to_string(),
                    claimed: false,
                };
                self.set_access(access.clone());
                let mut notices = notices;
                notices.push(format!(
                    "the remote store is unreachable; started read only ({e})"
                ));
                Ok(StartReport { access, notices })
            } else {
                Err(refused(format!(
                    "the remote store is unreachable at the first start: {e}"
                )))
            }
        };
        let found = match self.read_marker().await {
            Ok(found) => found,
            Err(e @ StoreError::Unavailable(_)) => return unreachable(e, notices),
            Err(e) => return Err(refused(format!("the remote store refused to read: {e}"))),
        };
        match found {
            None if has_ledger => {
                // A folder that shows nothing at all is most likely one this
                // account can no longer see (access revoked): unavailable,
                // not taken over by somebody else.
                match self.marker_gone_access().await {
                    Access::Unavailable { reason, .. } => {
                        return unreachable(StoreError::Unavailable(reason), notices);
                    }
                    access => {
                        self.set_access(access.clone());
                        return Ok(StartReport { access, notices });
                    }
                }
            }
            None => {
                // A first start: the folder must be empty, or be adopted.
                let listing = match self.bounded(self.remote.list_folder()).await {
                    Ok(l) => l,
                    Err(e @ StoreError::Unavailable(_)) => return unreachable(e, notices),
                    Err(e) => {
                        return Err(refused(format!("the remote folder cannot be listed: {e}")));
                    }
                };
                let foreign = listing
                    .iter()
                    .filter(|e| e.path.as_deref().is_some_and(|p| !own_path(p)))
                    .count();
                if foreign > 0 {
                    // Adopted or emptied, not copied into.
                    self.clear_seed_intent()?;
                    let access = Access::Unclaimed(format!(
                        "the folder holds {foreign} file(s); adopt it or empty it"
                    ));
                    self.set_access(access.clone());
                    return Ok(StartReport { access, notices });
                }
                // Pages the working copy holds already are copied into the
                // empty folder before anything changes. The intent is
                // recorded before the marker is created, so a crash or a lost
                // reply between creating and recording still copies them.
                let row = self.seed_intent(row, wc).await?;
                let pages = row
                    .as_ref()
                    .filter(|r| r.seeding)
                    .map_or(0, |r| r.seed_total);
                let key = self.marker_key()?;
                match self
                    .bounded(self.remote.create(&key, Self::marker_body(&instance_id, 1)))
                    .await
                {
                    Ok(meta) => {
                        self.step(MirrorStep::MarkerCreated).await;
                        self.record_claim(row, &instance_id, 1, &meta)?;
                        if pages == 0 && wc.is_some() {
                            // Claimed empty with nothing to copy: no copy is
                            // owed later either.
                            self.settle_seed()?;
                        }
                        self.step(MirrorStep::MarkerClaimed).await;
                        if pages > 0 {
                            notices.push(format!(
                                "the folder is empty: {pages} page(s) of the working copy are \
                                 copied to it before changes are accepted"
                            ));
                        }
                    }
                    Err(StoreError::Changed(_)) => {
                        // Not ours: no copy is owed to that folder.
                        self.clear_seed_intent()?;
                        return Err(refused(
                            "another deployment claimed the folder at the same time",
                        ));
                    }
                    Err(e @ StoreError::Unavailable(_)) => return unreachable(e, notices),
                    Err(e) => {
                        return Err(refused(format!("the remote store refused to write: {e}")));
                    }
                }
            }
            Some((meta, marker)) if marker.instance_id == instance_id => {
                // Ours (also after a crash between claiming and recording).
                // Every claim takes a new generation, so that a second process
                // with the same instance id (a copy restored with its instance
                // file) makes the first one see a marker that is not its own.
                let generation = marker
                    .generation
                    .max(row.as_ref().map_or(0, |r| r.generation))
                    .saturating_add(1);
                let adopting = row.as_ref().is_some_and(|r| r.adopting);
                // A claim that was never recorded (a crash or a lost reply
                // right after the marker was created): a first copy is owed
                // when the working copy holds pages, also when its intent was
                // not recorded either.
                let row = if has_ledger {
                    row
                } else {
                    self.seed_intent(row, wc).await?
                };
                match self
                    .claim_marker(row, &meta, &instance_id, generation)
                    .await
                {
                    Ok(_) if adopting => {
                        let access = Access::Unclaimed(
                            "an adoption of the folder did not finish; run it again".to_owned(),
                        );
                        self.set_access(access.clone());
                        return Ok(StartReport { access, notices });
                    }
                    Ok(_) => {}
                    Err(StoreError::Changed(_)) => {
                        let access = Access::NotOwner(
                            "the ownership marker changed while it was claimed".to_owned(),
                        );
                        self.set_access(access.clone());
                        return Ok(StartReport { access, notices });
                    }
                    Err(e @ StoreError::Unavailable(_)) => return unreachable(e, notices),
                    Err(e) => {
                        return Err(refused(format!("the remote store refused to write: {e}")));
                    }
                }
            }
            Some((_, marker)) => {
                if !has_ledger {
                    self.clear_seed_intent()?;
                }
                let access = Access::NotOwner(format!(
                    "the folder is owned by another deployment (generation {})",
                    marker.generation
                ));
                self.set_access(access.clone());
                return Ok(StartReport { access, notices });
            }
        }
        let halted = self.db.store_get()?.and_then(|r| r.halted);
        let probed = self.probe(&mut notices).await;
        // A stop of page writes an operator has not lifted yet holds across
        // restarts (the probe's own test file is not a page write).
        if let Some(why) = halted {
            self.remote.halt(why.clone());
            notices.push(format!(
                "remote writes stay stopped until an operator resumes them: {why}"
            ));
        }
        match probed {
            Ok(()) => {
                // A first copy that has not finished keeps every change
                // refused until it has.
                let access = self.settled_access()?;
                self.set_access(access.clone());
                self.note_reachable();
                Ok(StartReport { access, notices })
            }
            Err(e @ StoreError::Unavailable(_)) => {
                let access = Access::Unavailable {
                    reason: e.to_string(),
                    claimed: true,
                };
                self.set_access(access.clone());
                notices.push(format!("the start probe found the store unavailable ({e})"));
                Ok(StartReport { access, notices })
            }
            Err(e) => Err(refused(format!("the start probe failed: {e}"))),
        }
    }

    /// Record that no first copy is owed any more.
    pub(crate) fn settle_seed(&self) -> Result<(), MirrorError> {
        if let Some(mut r) = self.db.store_get()?.filter(|r| !r.seed_settled) {
            r.seed_settled = true;
            self.db.store_put(&r)?;
        }
        Ok(())
    }

    /// Forget the intent of a first copy that no claim was recorded for (a
    /// first start that found the folder someone else's, or not empty).
    pub(crate) fn clear_seed_intent(&self) -> Result<(), MirrorError> {
        if let Some(mut r) = self
            .db
            .store_get()?
            .filter(|r| r.marker_id.is_none() && r.seeding)
        {
            r.seeding = false;
            r.seed_total = 0;
            r.seed_stopped = None;
            self.db.store_put(&r)?;
        }
        Ok(())
    }

    /// At a first start: when the working copy holds mirrored pages, the
    /// intent of a first copy (`seeding`, their number), written to the store
    /// row now and answered for the claim to keep. `row` unchanged without a
    /// working copy or pages, or when it records the intent already.
    async fn seed_intent(
        &self,
        row: Option<StoreRow>,
        wc: Option<&dyn WorkingCopy>,
    ) -> Result<Option<StoreRow>, MirrorError> {
        if row.as_ref().is_some_and(|r| r.seeding) {
            return Ok(row);
        }
        let pages = match wc {
            Some(wc) => self.seed_pages(wc).await?.len(),
            None => 0,
        };
        if pages == 0 {
            return Ok(row);
        }
        let intent = StoreRow {
            target: self.remote.target(),
            seeding: true,
            seed_total: i64::try_from(pages).unwrap_or(i64::MAX),
            seed_stopped: None,
            ..row.unwrap_or_default()
        };
        self.db.store_put(&intent)?;
        Ok(Some(intent))
    }

    /// Write, read, replace if unchanged, be refused when changed, move and
    /// delete a test file in [`PROBE_FOLDER`]. Leftovers of an earlier probe
    /// (a process killed mid-probe) are removed first.
    async fn probe(&self, notices: &mut Vec<String>) -> Result<(), StoreError> {
        Ok(self.prober().probe(notices, true).await?)
    }

    fn key_or_io(&self, path: &str) -> Result<escurel_storage::Key, StoreError> {
        escurel_storage::Key::new(self.tenant.clone(), path.to_owned())
            .map_err(|e| StoreError::Io(std::io::Error::other(e.to_string())))
    }

    /// Before a write: when the folder was claimed and the marker was last
    /// found ours longer ago than [`crate::MirrorOptions::owner_recheck`],
    /// read it again. A marker that is no longer ours makes the mirror read
    /// only.
    pub(crate) async fn ensure_owner(&self, key: &escurel_storage::Key) -> Result<(), StoreError> {
        if !self.claimed() {
            return Ok(());
        }
        let fresh = self
            .owner_checked
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_some_and(|t| t.elapsed() < self.options.owner_recheck);
        if fresh {
            return Ok(());
        }
        self.check_owner().await?;
        self.check_writable(key)
    }

    /// Read the marker and compare it with our claim; a mismatch sets
    /// [`Access::NotOwner`]. `Err(Unavailable)` when it cannot be read: the
    /// store is unavailable, not empty.
    pub(crate) async fn check_owner(&self) -> Result<(), StoreError> {
        let instance_id = self
            .instance_id()
            .map_err(|e| StoreError::Io(std::io::Error::other(e.to_string())))?;
        let row = self
            .db
            .store_get()
            .map_err(|e| StoreError::Io(std::io::Error::other(e.to_string())))?;
        let found = self.read_marker().await?;
        let ours = match (&found, &row) {
            (Some((meta, marker)), Some(row)) => {
                marker.instance_id == instance_id
                    && marker.generation == row.generation
                    && row.marker_id.as_deref() == Some(meta.file.id.as_str())
            }
            _ => false,
        };
        if ours {
            *self
                .owner_checked
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) =
                Some(std::time::Instant::now());
            return Ok(());
        }
        let access = match found {
            None => self.marker_gone_access().await,
            Some((_, m)) => Access::NotOwner(format!(
                "the folder is now owned by another deployment (generation {})",
                m.generation
            )),
        };
        let why = access.reason().unwrap_or_default();
        if let Access::Unavailable { reason, .. } = &access {
            tracing::warn!(reason = %reason, "mirror: the remote folder cannot be seen; changes are refused until it can");
            return Err(StoreError::Unavailable(reason.clone()));
        }
        tracing::error!(reason = %why, "mirror: the remote folder is not ours any more; every change is refused");
        self.set_access(access);
        Err(StoreError::Unavailable(why))
    }

    /// The marker is not there although a ledger exists: when the folder
    /// shows no file at all (or cannot be listed), the account most likely
    /// lost access to it: unavailable. When it shows files, someone removed
    /// the marker: not ours until an operator takes over.
    async fn marker_gone_access(&self) -> Access {
        match self.bounded(self.remote.list_folder()).await {
            Ok(l) if l.iter().any(|e| e.path.is_some()) => Access::NotOwner(
                "the ownership marker is missing from the folder; an operator takes over"
                    .to_owned(),
            ),
            Ok(_) => Access::Unavailable {
                reason: "the remote folder shows no file and no ownership marker (access \
                         revoked, or another folder)"
                    .to_owned(),
                claimed: self.claimed(),
            },
            Err(e) => Access::Unavailable {
                reason: e.to_string(),
                claimed: self.claimed(),
            },
        }
    }

    /// Take over a folder another deployment owns (a restored copy that is
    /// to replace the original, or a lost marker): the marker is written with
    /// our instance id and the next generation, conditional on the version
    /// read, then the probe runs. The old process must be stopped (an
    /// upload it issued before may still commit).
    ///
    /// # Errors
    ///
    /// The marker cannot be read or written, or the probe fails.
    pub async fn take_over(&self) -> Result<StartReport, MirrorError> {
        // Never while a copy or a sync run writes the store row.
        let Ok(_running) = self.sync_running.try_lock() else {
            return Err(refused(
                "a sync run or a copy is in progress; try again shortly",
            ));
        };
        let instance_id = self.instance_id()?;
        // A copy intent no claim was recorded for was meant for an empty
        // folder at a first start, not for the folder taken over.
        self.clear_seed_intent()?;
        let row = self.db.store_get()?;
        let target = self.remote.target();
        if let Some(r) = &row
            && r.target != target
        {
            return Err(refused(format!(
                "the remote store is {target}, but the ledger was written for {}",
                r.target
            )));
        }
        let found = self.read_marker().await.map_err(MirrorError::Store)?;
        let generation = found
            .as_ref()
            .map_or(0, |(_, m)| m.generation.min(i64::MAX - 1))
            .max(row.as_ref().map_or(0, |r| r.generation))
            + 1;
        let claimed = match &found {
            Some((meta, _)) => self
                .claim_marker(row, meta, &instance_id, generation)
                .await
                .map_err(MirrorError::Store)?,
            None => {
                let key = self.marker_key()?;
                let meta = self
                    .bounded(
                        self.remote
                            .create(&key, Self::marker_body(&instance_id, generation)),
                    )
                    .await?;
                self.record_claim(row, &instance_id, generation, &meta)?;
                meta
            }
        };
        tracing::warn!(generation, marker_version = %claimed.version, "mirror: took over the remote folder");
        let mut notices = vec![format!("took over the folder (generation {generation})")];
        self.probe(&mut notices).await.map_err(MirrorError::Store)?;
        let access = self.settled_access()?;
        self.set_access(access.clone());
        self.note_reachable();
        Ok(StartReport { access, notices })
    }

    /// Attach a folder that already holds files: the start conditions are
    /// checked (the probe), the marker is claimed, and every file of a
    /// mirrored page is taken into the ledger. A file that holds the page the
    /// working copy has is in step; one that holds something else is a
    /// direct edit (filed as a store proposal, nothing is accepted silently);
    /// a file of a page the working copy does not have, or that cannot be
    /// read, is a problem. Only for a mirror without a ledger.
    ///
    /// # Errors
    ///
    /// A ledger exists already, the folder is owned by another deployment,
    /// or the store fails.
    pub async fn adopt(
        &self,
        wc: &dyn WorkingCopy,
        gate: &tokio::sync::Mutex<()>,
    ) -> Result<crate::SyncReport, MirrorError> {
        let Ok(_running) = self.sync_running.try_lock() else {
            return Err(refused(
                "a sync run or a copy is in progress; try again shortly",
            ));
        };
        let instance_id = self.instance_id()?;
        // A first start (a row that records no claim holds at most the
        // intent of a first copy, as for `start`), or an adoption that did
        // not finish (resumed: the files already taken in are skipped).
        let row = self.db.store_get()?;
        let resuming = row.as_ref().is_some_and(|r| r.adopting);
        let first =
            row.as_ref().is_none_or(|r| r.marker_id.is_none()) && self.db.ledger_all()?.is_empty();
        if !resuming && !first {
            return Err(refused(
                "this mirror has a ledger already; adopting is for a first start",
            ));
        }
        match self.read_marker().await? {
            Some((_, m)) if m.instance_id != instance_id => {
                return Err(refused(format!(
                    "the folder is owned by another deployment (generation {}); take over instead",
                    m.generation
                )));
            }
            Some((meta, m)) => {
                let generation = m
                    .generation
                    .max(row.as_ref().map_or(0, |r| r.generation))
                    .saturating_add(1);
                self.claim_marker(row, &meta, &instance_id, generation)
                    .await?;
            }
            None => {
                let key = self.marker_key()?;
                let meta = self
                    .bounded(self.remote.create(&key, Self::marker_body(&instance_id, 1)))
                    .await?;
                self.record_claim(row, &instance_id, 1, &meta)?;
            }
        }
        // Unclaimed until every file is taken in: a failure part-way leaves
        // the mirror read only, and `adopt` runs again.
        let mut started = self.db.store_get()?.unwrap_or_default();
        started.adopting = true;
        // An adopted folder is taken in, not copied into: the intent of a
        // first copy ends with the claim the adoption records, not before
        // (a refused adoption keeps it).
        started.seeding = false;
        started.seed_total = 0;
        started.seed_stopped = None;
        self.db.store_put(&started)?;
        self.set_access(Access::Unclaimed("the folder is being adopted".to_owned()));
        let mut notices = Vec::new();
        self.probe(&mut notices).await?;
        // The feed from before the listing on: nothing changed during the
        // listing is missed.
        let token = self.bounded(self.remote.change_token()).await?;
        let listing = self.bounded(self.remote.list_folder()).await?;
        let mut report = crate::SyncReport {
            full_listing: true,
            notices,
            ..crate::SyncReport::default()
        };
        for entry in listing {
            let Some(path) = entry.path.clone() else {
                continue;
            };
            let Some(page_id) = self.page_of(&path, &entry.kind, &mut report) else {
                continue;
            };
            if self.db.ledger_get(&page_id)?.is_some() {
                continue;
            }
            let file = RemoteRef {
                key: self.key_or_io(&path)?,
                id: entry.id.clone(),
            };
            let versions = self.bounded(self.remote.versions(&file)).await?;
            let Some(head) = versions.last().cloned() else {
                continue;
            };
            let (editors, complete) = self.editors_of(&versions);
            let accepted = wc
                .accepted(&page_id)
                .await
                .map_err(|e| MirrorError::WorkingCopy(e.to_string()))?;
            let body = if self.too_large(&head) {
                None
            } else {
                Some(
                    self.bounded(self.remote.read_version(&file, &head.version))
                        .await?,
                )
            };
            if let Some(b) = &body {
                self.observations
                    .save(&page_id, &file.id, &head.version, b)?;
            }
            let decoded = body
                .as_ref()
                .map(|b| self.options.codec.decode(b, accepted.as_deref()));
            let (state, problem) = match (&accepted, &decoded) {
                (None, _) => (
                    FileState::Problem,
                    Some("a file of a page the working copy does not have".to_owned()),
                ),
                (_, None) => (
                    FileState::Problem,
                    Some("the file is larger than the read limit".to_owned()),
                ),
                (_, Some(Err(e))) => (
                    FileState::Problem,
                    Some(format!("the file cannot be read as a page: {e}")),
                ),
                (Some(a), Some(Ok(d))) if d.content == *a && d.notices.is_empty() => {
                    (FileState::InStep, None)
                }
                _ => (FileState::Edited, None),
            };
            let accepted_sha = accepted
                .as_deref()
                .map(|a| escurel_storage::remote::sha256_hex(a.as_bytes()))
                .unwrap_or_default();
            let _guard = gate.lock().await;
            self.db.ledger_upsert(&LedgerEntry {
                page_id: page_id.clone(),
                remote_id: file.id.clone(),
                remote_path: path.clone(),
                accepted_sha256: accepted_sha,
                // The store never held the accepted page as a version of
                // ours; the head is where the next write starts.
                accepted_version: if state == FileState::InStep {
                    head.version.clone()
                } else {
                    String::new()
                },
                write_base: head.version.clone(),
                observed_version: head.version.clone(),
                observed_sha256: head.sha256.clone(),
                observed_decoded_sha256: match &decoded {
                    Some(Ok(d)) => Some(escurel_storage::remote::sha256_hex(d.content.as_bytes())),
                    _ => None,
                },
                editors: if state == FileState::InStep {
                    Vec::new()
                } else {
                    editors
                },
                editors_complete: state == FileState::InStep || complete,
                authors: Vec::new(),
                state,
                open_proposal: None,
                updated_ms: now_ms(),
                observed_ms: 0,
                accepted_base: None,
                problem: problem.clone(),
            })?;
            match state {
                FileState::InStep => report.in_step.push(page_id.clone()),
                FileState::Edited => {
                    report.observed.push(page_id.clone());
                    if let Some(id) = self.file_proposal_locked(&page_id, wc).await? {
                        report.filed.push(id);
                    }
                }
                _ => report
                    .problems
                    .push(format!("{page_id}: {}", problem.unwrap_or_default())),
            }
        }
        let mut row = self.db.store_get()?.unwrap_or_default();
        row.adopting = false;
        row.seed_settled = true;
        row.change_token = Some(token);
        row.last_sync_ms = Some(now_ms());
        row.last_report = serde_json::to_string(&report).ok();
        self.db.store_put(&row)?;
        self.set_access(Access::Writable);
        self.note_reachable();
        Ok(report)
    }

    /// Detach the mirror from its folder: allowed only when nothing is
    /// undecided (no direct edit, problem or missing file, no unfinished
    /// write). The marker is deleted, the ledger, journal and store row are
    /// cleared, and every further change of a mirrored page is refused
    /// until the deployment restarts without the mirror. The files stay in
    /// the folder; observations stay on disk until the tenant is removed.
    ///
    /// # Errors
    ///
    /// Something is undecided, or the store fails.
    pub async fn detach(&self, gate: &tokio::sync::Mutex<()>) -> Result<(), MirrorError> {
        // No sync run in between, and no write: the access is `Detached`
        // (every change refused) from the first check on, put back when
        // detaching fails. No lock is held across the remote call.
        let _sync = self.sync_running.lock().await;
        let before = {
            let _guard = gate.lock().await;
            self.detachable()?;
            let before = self.access();
            self.set_access(Access::Detached);
            before
        };
        let undo = |e: MirrorError| {
            self.set_access(before.clone());
            e
        };
        if self.claimed()
            && let Some((meta, marker)) = self.read_marker().await.map_err(|e| undo(e.into()))?
            && Some(marker.instance_id.as_str()) == self.options.instance_id.as_deref()
        {
            match self
                .bounded(self.remote.delete(&meta.file, &meta.version))
                .await
            {
                Ok(()) | Err(StoreError::NotFound(_)) => {}
                Err(e) => return Err(undo(e.into())),
            }
        }
        let _guard = gate.lock().await;
        self.db.clear_all()?;
        self.claimed
            .store(false, std::sync::atomic::Ordering::SeqCst);
        tracing::warn!("mirror: detached from the remote folder");
        Ok(())
    }

    /// Nothing undecided and nothing in flight. Under the gate.
    fn detachable(&self) -> Result<(), MirrorError> {
        let undecided: Vec<String> = self
            .db
            .ledger_all()?
            .into_iter()
            .filter(|r| r.state != FileState::InStep)
            .map(|r| format!("{} ({})", r.page_id, r.state.as_str()))
            .collect();
        if !undecided.is_empty() {
            return Err(refused(format!(
                "decide these first: {}",
                undecided.join(", ")
            )));
        }
        if self.db.journal_recoverable_count(self.keep_cutoff())? > 0
            || !self.owners().pages.is_empty()
        {
            return Err(refused("a write is still unfinished; try again shortly"));
        }
        Ok(())
    }
}

/// The start probe and the marker's reader over a remote store, without a
/// mirror (the start check uses it, and so does the check of a folder before
/// a deployment switches to it, [`crate::check_folder`]).
pub(crate) struct Prober<'a> {
    pub(crate) remote: &'a dyn escurel_storage::RemoteStore,
    pub(crate) tenant: &'a str,
    pub(crate) timeout: std::time::Duration,
    pub(crate) hook: Option<&'a crate::StepHook>,
}

impl Prober<'_> {
    async fn bounded<T>(
        &self,
        call: impl std::future::Future<Output = Result<T, StoreError>>,
    ) -> Result<T, StoreError> {
        match tokio::time::timeout(self.timeout, call).await {
            Ok(r) => r,
            Err(_) => Err(StoreError::Unavailable(format!(
                "remote store did not answer within {:?}",
                self.timeout
            ))),
        }
    }

    fn key(&self, path: &str) -> Result<escurel_storage::Key, StoreError> {
        escurel_storage::Key::new(self.tenant.to_owned(), path.to_owned())
            .map_err(|e| StoreError::Io(std::io::Error::other(e.to_string())))
    }

    /// The marker's newest version and what it says. `Ok(None)`: there is
    /// none. A marker that cannot be read as one counts as foreign.
    pub(crate) async fn read_marker(&self) -> Result<Option<(RemoteMeta, Marker)>, StoreError> {
        let key = self.key(MARKER_PATH)?;
        let Some(meta) = self.bounded(self.remote.stat(&key)).await? else {
            return Ok(None);
        };
        // Anyone who can edit the folder can replace the marker: a large one
        // is not read, and counts as foreign.
        if meta.size.is_none_or(|n| n > MARKER_MAX_BYTES) {
            return Ok(Some((
                meta,
                Marker {
                    instance_id: "(marker too large or of unknown size)".to_owned(),
                    generation: i64::MAX,
                    claimed_ms: 0,
                },
            )));
        }
        let body = self
            .bounded(self.remote.read_version(&meta.file, &meta.version))
            .await?;
        let marker = serde_json::from_slice::<Marker>(&body).unwrap_or(Marker {
            instance_id: "(unreadable marker)".to_owned(),
            generation: i64::MAX,
            claimed_ms: 0,
        });
        Ok(Some((meta, marker)))
    }

    /// Write, read, replace if unchanged, be refused when changed, move and
    /// delete a test file in [`PROBE_FOLDER`], under a random name. With
    /// `clean_leftovers`, leftovers of an earlier probe (a process killed
    /// mid-probe) are removed first (the start check: the folder is ours);
    /// without it, a probe that fails part-way removes only the file it
    /// created itself, recognised by its id (a check of a folder that may be
    /// another deployment's).
    pub(crate) async fn probe(
        &self,
        notices: &mut Vec<String>,
        clean_leftovers: bool,
    ) -> Result<(), ProbeError> {
        if clean_leftovers {
            let listing = self.bounded(self.remote.list_folder()).await?;
            for left in listing.iter().filter(|e| {
                e.path
                    .as_deref()
                    .is_some_and(|p| p.starts_with(&format!("{PROBE_FOLDER}/")))
            }) {
                let key = self.key(left.path.as_deref().unwrap_or_default())?;
                if let Some(meta) = self.bounded(self.remote.stat(&key)).await? {
                    match self
                        .bounded(self.remote.delete(&meta.file, &meta.version))
                        .await
                    {
                        Ok(()) | Err(StoreError::NotFound(_) | StoreError::Changed(_)) => {}
                        Err(e) => return Err(e.into()),
                    }
                    notices.push(format!(
                        "removed a test file of an earlier start: {}",
                        key.path()
                    ));
                }
            }
        }
        let n = format!("{}-{:016x}", now_ms(), rand::random::<u64>());
        let key = self.key(&format!("{PROBE_FOLDER}/probe-{n}.txt"))?;
        let moved = self.key(&format!("{PROBE_FOLDER}/moved-{n}.txt"))?;
        let mut created = None;
        let probed = self.probe_file(&key, &moved, &mut created).await;
        if probed.is_err()
            && !clean_leftovers
            && let Some(id) = created
        {
            for at in [&key, &moved] {
                self.remove_if_ours(at, &id).await;
            }
        }
        probed
    }

    /// The probe's steps; `created` gets the id of the test file as soon as
    /// it exists.
    async fn probe_file(
        &self,
        key: &escurel_storage::Key,
        moved: &escurel_storage::Key,
        created_id: &mut Option<String>,
    ) -> Result<(), ProbeError> {
        let created = self
            .bounded(self.remote.create(key, Bytes::from_static(b"probe 1\n")))
            .await?;
        *created_id = Some(created.file.id.clone());
        if let Some(hook) = self.hook {
            hook(MirrorStep::ProbeCreated).await;
        }
        let read = self.bounded(self.remote.read(&created.file)).await?;
        if read.body != Bytes::from_static(b"probe 1\n") {
            return Err(ProbeError::Behaviour(
                "the test file reads back other bytes",
            ));
        }
        let second = self
            .bounded(self.remote.replace(
                &created.file,
                Bytes::from_static(b"probe 2\n"),
                &created.version,
            ))
            .await?;
        match self
            .bounded(self.remote.replace(
                &created.file,
                Bytes::from_static(b"probe 3\n"),
                &created.version,
            ))
            .await
        {
            Err(StoreError::Changed(_)) => {}
            Ok(_) | Err(StoreError::Slipped { .. }) => {
                return Err(ProbeError::Behaviour(
                    "the store applied a write conditional on an old version",
                ));
            }
            Err(e) => return Err(e.into()),
        }
        self.bounded(self.remote.rename(&second.file, moved))
            .await?;
        let head = self
            .bounded(self.remote.stat(moved))
            .await?
            .ok_or(ProbeError::Behaviour(
                "the moved test file is not at its new path",
            ))?;
        if head.file.id != created.file.id {
            return Err(ProbeError::Behaviour(
                "a move by id gave the file another id",
            ));
        }
        let file = RemoteRef {
            key: moved.clone(),
            id: head.file.id.clone(),
        };
        self.bounded(self.remote.delete(&file, &head.version))
            .await?;
        Ok(())
    }

    /// Delete the file at `key` when it is the one with id `id`; failures
    /// are ignored.
    async fn remove_if_ours(&self, key: &escurel_storage::Key, id: &str) {
        if let Ok(Some(meta)) = self.bounded(self.remote.stat(key)).await
            && meta.file.id == id
        {
            let _ = self
                .bounded(self.remote.delete(&meta.file, &meta.version))
                .await;
        }
    }
}

/// Why the probe failed: the store failed a call, or it answered in a way
/// the mirror cannot work with.
#[derive(Debug)]
pub(crate) enum ProbeError {
    Store(StoreError),
    Behaviour(&'static str),
}

impl From<StoreError> for ProbeError {
    fn from(e: StoreError) -> Self {
        Self::Store(e)
    }
}

impl From<ProbeError> for StoreError {
    fn from(e: ProbeError) -> Self {
        match e {
            ProbeError::Store(e) => e,
            ProbeError::Behaviour(why) => probe_failed(why),
        }
    }
}

fn probe_failed(why: &str) -> StoreError {
    StoreError::Io(std::io::Error::other(format!("start probe: {why}")))
}
