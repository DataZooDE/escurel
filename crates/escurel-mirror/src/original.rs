//! Original files: the retained blob of a document instance, written to the
//! remote store under `originals/` before the working copy keeps it.
//!
//! Only document instances of the kinds listed in
//! [`crate::MirrorScope::with_original_kinds`] have their original written,
//! and only when they are uploaded while the mirror is attached: originals
//! that existed before stay local (the first copy copies pages only).
//!
//! **The write** ([`Mirror::write_original`]) is one journalled operation
//! (`original`, [`JournalKind::Original`]):
//!
//! 1. **Reserve**, under the gate: an original the mirror already wrote for
//!    the page is answered again (the same bytes uploaded again write no
//!    second file); otherwise the mirror must be writable, the page is
//!    reserved and the journal entry records the remote path, the blob's
//!    SHA-256, its blob id and media type (no bytes: the working copy's
//!    inbox holds them).
//! 2. **Remote**, without a lock: the file is created at
//!    `originals/<name>` ([`crate::MirrorScope::original_path`]). A file
//!    already there with exactly these bytes is taken as the original only
//!    when the journal shows our own write to that path (a lost reply, an
//!    earlier attempt landed late) and no other page records it; any other
//!    file there moves the write to the second name,
//!    `originals/<stem> (<first 8 hex digits>).<ext>` (the journal entry
//!    names it before the write is tried); when both are taken by other
//!    files, the upload is refused as *changed*. An answer that leaves the
//!    outcome open is resolved by looking at the path.
//! 3. **Finalise**, under the gate: checked again that no other page
//!    recorded the file meanwhile, the originals row is recorded, the
//!    journal entry deleted, the page released. Then the caller lets the
//!    working copy keep the blob.
//!
//! **Recovery** ([`Mirror::recover`]) looks at the entry's path: a file with
//! the entry's bytes is recorded as the original (also when it landed after
//! the write was given up, within the day an abandoned entry is kept); no
//! file abandons the entry (watched for a late landing); someone else's file
//! abandons it for good. So a crash at any step leaves either no file or one
//! recorded file, never a second copy, and our own file is never taken for a
//! person's change.
//!
//! **Changes in the remote store** ([`Mirror::sync`]): a recorded original
//! that is edited, replaced, deleted, renamed or moved gets a **notice**
//! (`changed`, `deleted`, `moved`) shown by [`Mirror::status`]. Nothing is
//! proposed and nothing is written back; the working copy's original stays
//! the one in force. A notice clears when the file is back to the version the
//! mirror knows (the same bytes at the same path), or when an operator
//! acknowledges it ([`Mirror::ack_original`], which reads the file again).

use bytes::Bytes;
use escurel_storage::remote::sha256_hex;
use escurel_storage::{Key, RemoteEntry, RemoteMeta, RemoteRef, StoreError};
use serde::{Deserialize, Serialize};

use crate::db::{OriginalNotice, OriginalRow, now_ms};
use crate::{
    JournalEntry, JournalKind, Live, Mirror, MirrorError, MirrorScope, MirrorStep, Operation,
    Owner, RecoverySummary, Stage, SyncReport, changed, same_entry,
};

/// Whether `s` is a SHA-256 in lower-case hex: a client's marker for a
/// version it did not hash is not, and never counts as equal content.
fn is_sha256(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// How many notices [`Mirror::status`] lists (the counts cover all).
pub const ORIGINAL_NOTICES_LISTED: usize = 50;

/// One original file to write ([`Mirror::write_original`]).
#[derive(Debug, Clone)]
pub struct OriginalUpload<'a> {
    /// The document instance's page (`markdown/instances/<kind>/<id>.md`).
    pub page_id: &'a str,
    /// `sha256:<hex>` of `body`.
    pub blob_id: &'a str,
    /// The readable name it is filed under (the uploaded file's name or
    /// title); made safe and given the extension of its type when it has
    /// none.
    pub name: &'a str,
    pub content_type: &'a str,
    pub body: Bytes,
    /// The verified writer, for the journal.
    pub principal: Option<&'a str>,
}

/// What [`Mirror::write_original`] did.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OriginalWritten {
    /// The file was created (or found with exactly these bytes at its path)
    /// and recorded.
    Written(OriginalRow),
    /// The mirror had written this original before: nothing was written.
    Existing(OriginalRow),
}

impl OriginalWritten {
    #[must_use]
    pub fn row(&self) -> &OriginalRow {
        match self {
            Self::Written(r) | Self::Existing(r) => r,
        }
    }
}

/// An original with a notice, for the status.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OriginalNoticeItem {
    pub page_id: String,
    /// Where the mirror wrote it (or last knew it).
    pub remote_path: String,
    /// `changed`, `deleted` or `moved`.
    pub notice: OriginalNotice,
    /// Where it is now (`moved`); `None` when gone or outside the folder.
    pub path: Option<String>,
    /// When the change was first found (ms since the epoch).
    pub since_ms: i64,
}

/// The originals part of [`crate::StoreStatus`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OriginalsStatus {
    /// Original files the mirror wrote and keeps track of.
    pub files: usize,
    pub changed: usize,
    pub deleted: usize,
    pub moved: usize,
    /// The originals with a notice, oldest first, at most
    /// [`ORIGINAL_NOTICES_LISTED`].
    pub notices: Vec<OriginalNoticeItem>,
}

/// What the remote store holds for a recorded original.
enum Found {
    /// The version the mirror knows, or the same bytes again (`version`).
    Known {
        version: String,
        sha256: String,
    },
    Changed {
        version: String,
        sha256: String,
    },
    Deleted,
    Moved(Option<String>),
}

/// How the remote step of an original ended.
enum Placed {
    /// Our bytes are at `meta`'s path (ours, or the same bytes found there).
    Written(RemoteMeta),
    /// Nothing of ours is there; `watch`: the write may still land late.
    NotWritten { error: StoreError, watch: bool },
    /// The store could not tell; recovery looks.
    Unknown(StoreError),
}

impl Mirror {
    /// `true` when the original file of the document instance `page_id` is
    /// written to the remote store.
    #[must_use]
    pub fn writes_original(&self, page_id: &str) -> bool {
        self.scope.has_original(page_id)
    }

    /// The refusals an upload of `size` bytes for `page_id` meets before
    /// anything is written: above the read limit
    /// ([`MirrorError::TooLarge`]), or the mirror not writable
    /// (`Unavailable`). A caller asks this before it keeps anything, so a
    /// refused upload leaves no trace; [`Self::write_original`] checks again.
    ///
    /// # Errors
    ///
    /// See above.
    pub fn check_original(&self, size: u64) -> Result<(), MirrorError> {
        if size > self.options.max_remote_bytes {
            return Err(MirrorError::TooLarge {
                size,
                limit: self.options.max_remote_bytes,
            });
        }
        let key = self.remote_key(crate::ORIGINALS_FOLDER)?;
        self.check_writable(&key)?;
        Ok(())
    }

    /// The original the mirror wrote for `page_id`, if any.
    ///
    /// # Errors
    ///
    /// The ledger cannot be read.
    pub fn original(&self, page_id: &str) -> Result<Option<OriginalRow>, MirrorError> {
        self.db.original_get(page_id)
    }

    /// Every original the mirror wrote.
    ///
    /// # Errors
    ///
    /// The ledger cannot be read.
    pub fn originals(&self) -> Result<Vec<OriginalRow>, MirrorError> {
        self.db.original_all()
    }

    /// A remote call of an original: [`crate::MirrorOptions::remote_timeout`]
    /// plus 5 s per MiB, so a large file has time to upload.
    async fn bounded_for<T>(
        &self,
        size: usize,
        call: impl std::future::Future<Output = Result<T, StoreError>>,
    ) -> Result<T, StoreError> {
        let mib = u32::try_from(size / (1024 * 1024)).unwrap_or(u32::MAX);
        let limit = self.options.remote_timeout + std::time::Duration::from_secs(5) * mib;
        match tokio::time::timeout(limit, call).await {
            Ok(r) => r,
            Err(_) => Err(StoreError::Unavailable(format!(
                "remote store did not answer within {limit:?}"
            ))),
        }
    }

    /// Write the original file of `up.page_id` to the remote store before
    /// the working copy keeps it (see the module documentation). `gate` is
    /// the caller's write gate, taken for the reserve and finalise steps,
    /// never across a remote call.
    ///
    /// # Errors
    ///
    /// `NotMirrored` for a page whose kind is not listed; `TooLarge` above
    /// the read limit; `Store(Unavailable)` when the mirror is not writable
    /// or the store did not answer (the outcome may be open: recovery
    /// settles it, and a repeat upload waits for that); `Store(Reserved)`
    /// while another write of the page's original is in flight;
    /// `Store(Changed)` when both names are taken by other files, or the
    /// page's original was written with other bytes.
    pub async fn write_original(
        &self,
        gate: &tokio::sync::Mutex<()>,
        up: &OriginalUpload<'_>,
    ) -> Result<OriginalWritten, MirrorError> {
        if !self.scope.has_original(up.page_id) {
            return Err(MirrorError::NotMirrored(up.page_id.to_owned()));
        }
        let hex = up
            .blob_id
            .strip_prefix("sha256:")
            .unwrap_or(up.blob_id)
            .to_owned();
        if sha256_hex(&up.body) != hex {
            return Err(MirrorError::Io(std::io::Error::other(format!(
                "{}: the original's bytes are not those of {}",
                up.page_id, up.blob_id
            ))));
        }
        let size = up.body.len() as u64;
        if size > self.options.max_remote_bytes {
            return Err(MirrorError::TooLarge {
                size,
                limit: self.options.max_remote_bytes,
            });
        }
        let name = MirrorScope::original_name(up.name, up.content_type);
        let primary = MirrorScope::original_path(&name);
        let key = self.remote_key(&primary)?;
        // An earlier write whose outcome is open: settle it first.
        let held_for_recovery = |m: &Self| {
            m.owners()
                .pages
                .get(up.page_id)
                .is_some_and(|o| o.operation == crate::RECOVERY)
        };
        if held_for_recovery(self) {
            self.recover_originals_of(up.page_id, gate).await?;
            if held_for_recovery(self) {
                return Err(StoreError::Unavailable(format!(
                    "{primary}: an earlier write's outcome is still unknown; the remote store \
                     cannot be read yet"
                ))
                .into());
            }
        }
        let entry = {
            let _guard = gate.lock().await;
            if let Some(row) = self.db.original_get(up.page_id)? {
                if row.blob_id == up.blob_id {
                    return Ok(OriginalWritten::Existing(row));
                }
                return Err(changed(&key).into());
            }
            self.check_writable(&key)?;
            let mut owners = self.owners();
            if let Some(owner) = owners.pages.get(up.page_id) {
                return Err(StoreError::Reserved {
                    key,
                    operation: owner.operation.clone(),
                }
                .into());
            }
            let now = now_ms();
            let mut entry = JournalEntry {
                entry_id: 0,
                page_id: up.page_id.to_owned(),
                operation: Operation::Original,
                canonical: Vec::new(),
                encoded: Vec::new(),
                encoded_sha256: hex.clone(),
                remote_path: primary.clone(),
                remote_id: None,
                expected_version: None,
                draft_id: None,
                draft_sha256: None,
                reviewer: None,
                reason: None,
                editors: Vec::new(),
                principal: up.principal.map(str::to_owned),
                stage: Stage::Reserved,
                result_id: None,
                result_version: None,
                created_ms: now,
                updated_ms: now,
                kind: JournalKind::Original,
                blob_id: Some(up.blob_id.to_owned()),
                content_type: Some(up.content_type.to_owned()),
                size: i64::try_from(up.body.len()).ok(),
            };
            entry.entry_id = self.db.journal_insert(&entry)?;
            owners.pages.insert(
                up.page_id.to_owned(),
                Owner {
                    entry_id: entry.entry_id,
                    operation: Operation::Original.as_str().to_owned(),
                    live: true,
                    draft_id: None,
                },
            );
            entry
        };
        let mut live = Live {
            mirror: self,
            entry: entry.clone(),
            settled: false,
        };
        self.step(MirrorStep::Reserved).await;
        let placed = match self.ensure_owner(&key).await {
            Ok(()) => self.place_original(&entry, &up.body, up.content_type).await,
            Err(e) => Placed::NotWritten {
                error: e,
                watch: false,
            },
        };
        let result = match placed {
            Placed::Written(meta) => {
                self.note_reachable();
                if let Err(e) = self.db.journal_set_stage(
                    entry.entry_id,
                    Stage::RemoteDone,
                    Some((&meta.file.id, &meta.version)),
                ) {
                    tracing::warn!(error = %e, "mirror journal: could not record the original's remote result");
                }
                self.step(MirrorStep::RemoteDone).await;
                let _guard = gate.lock().await;
                // Checked again under the gate: a concurrent upload of
                // another page may have recorded this very file meanwhile.
                if self.original_of_another(&meta.file.id, &entry.page_id) {
                    return match self.abandon_entry(&entry, Some(("", ""))) {
                        Ok(()) => {
                            live.settled = true;
                            Err(StoreError::Changed(key.clone()).into())
                        }
                        Err(e) => {
                            self.hold_for_recovery(&entry);
                            live.settled = true;
                            Err(e)
                        }
                    };
                }
                match self.finalise_original(&entry, &meta, size) {
                    Ok(row) => Ok(OriginalWritten::Written(row)),
                    Err(e) => {
                        self.hold_for_recovery(&entry);
                        Err(e)
                    }
                }
            }
            Placed::NotWritten { error, watch } => {
                if matches!(error, StoreError::Unavailable(_)) {
                    self.note_unreachable(&error.to_string());
                }
                let _guard = gate.lock().await;
                let overtaken = (!watch).then_some(("", ""));
                match self.abandon_entry(&entry, overtaken) {
                    Ok(()) => Err(error.into()),
                    Err(e) => {
                        self.hold_for_recovery(&entry);
                        Err(e)
                    }
                }
            }
            Placed::Unknown(error) => {
                self.note_unreachable(&error.to_string());
                self.hold_for_recovery(&entry);
                Err(StoreError::Unavailable(format!(
                    "{}: whether the original file was written is not known yet; recovery \
                     settles it: {error}",
                    entry.remote_path
                ))
                .into())
            }
        };
        live.settled = true;
        if result.is_ok() {
            self.step(MirrorStep::OriginalRecorded).await;
        }
        result
    }

    /// The remote step: create the file at the entry's path, or at the
    /// second name when another file holds the first.
    async fn place_original(
        &self,
        entry: &JournalEntry,
        body: &Bytes,
        content_type: &str,
    ) -> Placed {
        let mut path = entry.remote_path.clone();
        for attempt in 0..2 {
            let key = match self.remote_key(&path) {
                Ok(k) => k,
                Err(e) => {
                    return Placed::NotWritten {
                        error: StoreError::Io(std::io::Error::other(e.to_string())),
                        watch: false,
                    };
                }
            };
            let created = self
                .bounded_for(
                    body.len(),
                    self.remote.create_file(&key, body.clone(), content_type),
                )
                .await;
            let unclear = match created {
                Ok(meta) => return Placed::Written(meta),
                Err(StoreError::Changed(_)) => None,
                Err(e @ StoreError::Unavailable(_)) => Some(e),
                Err(e) => {
                    return Placed::NotWritten {
                        error: e,
                        watch: false,
                    };
                }
            };
            // Something is at the path, or the answer was unclear: look.
            let there = match self.bounded(self.remote.stat(&key)).await {
                Ok(m) => m,
                Err(e) => {
                    return match unclear {
                        Some(_) => Placed::Unknown(e),
                        // Refused: nothing of ours was written.
                        None => Placed::NotWritten {
                            error: e,
                            watch: false,
                        },
                    };
                }
            };
            let was_unclear = unclear.is_some();
            match (there, unclear) {
                // Exactly these bytes, and the journal shows our own write to
                // this path (this call's reply lost, or an earlier attempt of
                // this original that landed late): ours, no second copy. The
                // same bytes put there by someone else are not taken: the
                // second name is used.
                (Some(m), _)
                    if m.sha256 == entry.encoded_sha256
                        && (was_unclear || self.journal_wrote(entry, &path))
                        && !self.original_of_another(&m.file.id, &entry.page_id) =>
                {
                    return Placed::Written(m);
                }
                // Unclear and nothing there: it may still land.
                (None, Some(e)) => {
                    return Placed::NotWritten {
                        error: e,
                        watch: true,
                    };
                }
                // Another file holds the name.
                _ if attempt == 0 => {
                    let second = MirrorScope::original_alternative(&path, &entry.encoded_sha256);
                    if let Err(e) = self.db.journal_set_path(entry.entry_id, &second) {
                        return Placed::NotWritten {
                            error: StoreError::Io(std::io::Error::other(e.to_string())),
                            watch: false,
                        };
                    }
                    tracing::info!(page_id = %entry.page_id, taken = %path, to = %second, "mirror: another file has the original's name; the second name is used");
                    path = second;
                }
                _ => {}
            }
        }
        Placed::NotWritten {
            error: StoreError::Changed(
                self.remote_key(&path)
                    .unwrap_or_else(|_| Key::new("_", "originals").expect("a valid key")),
            ),
            watch: false,
        }
    }

    /// Whether remote file `remote_id` is recorded as the original of a page
    /// other than `page_id`: one file is the original of one page only, so
    /// a page's notices are never another's. A ledger that cannot be read
    /// counts as yes (the file is not taken).
    fn original_of_another(&self, remote_id: &str, page_id: &str) -> bool {
        self.db.original_all().map_or(true, |rows| {
            rows.iter()
                .any(|r| r.remote_id == remote_id && r.page_id != page_id)
        })
    }

    /// Whether the journal holds another attempt of `entry`'s original (the
    /// same page) at `path`: a file there with its bytes is that attempt's
    /// write, landed late.
    fn journal_wrote(&self, entry: &JournalEntry, path: &str) -> bool {
        self.db.journal_all().is_ok_and(|all| {
            all.iter().any(|e| {
                e.entry_id != entry.entry_id
                    && e.kind == JournalKind::Original
                    && e.page_id == entry.page_id
                    && e.remote_path == path
            })
        })
    }

    /// Whether `path` (as the store reports a moved file) names a place in
    /// the mirrored folder.
    fn inside_folder(path: &str) -> bool {
        !path.starts_with('/')
            && !path
                .split('/')
                .any(|p| p.is_empty() || p == "." || p == "..")
    }

    /// Record the original `meta` for `entry` and close the entry. Under the
    /// gate.
    fn finalise_original(
        &self,
        entry: &JournalEntry,
        meta: &RemoteMeta,
        size: u64,
    ) -> Result<OriginalRow, MirrorError> {
        let row = OriginalRow {
            page_id: entry.page_id.clone(),
            blob_id: entry.blob_id.clone().unwrap_or_default(),
            remote_id: meta.file.id.clone(),
            remote_path: meta.file.key.path().to_owned(),
            version: meta.version.clone(),
            sha256: entry.encoded_sha256.clone(),
            size: meta.size.unwrap_or(size),
            content_type: entry.content_type.clone().unwrap_or_default(),
            created_ms: now_ms(),
            notice: None,
            notice_path: None,
            notice_version: None,
            notice_sha256: None,
            notice_ms: None,
        };
        self.db.original_upsert(&row)?;
        self.db.journal_delete(entry.entry_id)?;
        self.release(entry);
        // Earlier attempts of this original that are watched for a late
        // landing: the original is recorded now, nothing of theirs is taken
        // any more (one that lands is left in the folder, logged).
        for other in self.db.journal_all()? {
            if other.page_id == entry.page_id
                && other.kind == JournalKind::Original
                && other.stage == Stage::Abandoned
                && other.result_version.is_none()
            {
                self.db
                    .journal_set_stage(other.entry_id, Stage::Abandoned, Some(("", "")))?;
            }
        }
        tracing::info!(page_id = %row.page_id, remote_path = %row.remote_path, "mirror: wrote an original file to the remote store");
        Ok(row)
    }

    /// Recovery of the `original` entries of `page_id` (before a new write
    /// of its original).
    async fn recover_originals_of(
        &self,
        page_id: &str,
        gate: &tokio::sync::Mutex<()>,
    ) -> Result<(), MirrorError> {
        let mut summary = RecoverySummary::default();
        for entry in self.db.journal_recoverable(self.keep_cutoff())? {
            if entry.page_id != page_id || entry.kind != JournalKind::Original {
                continue;
            }
            let Some(claim) = self.claim(&entry)? else {
                continue;
            };
            let settled = self.recover_original(&entry, gate, &mut summary).await;
            drop(claim);
            settled?;
        }
        Ok(())
    }

    /// Recovery of one `original` entry: the entry's path is looked at.
    pub(crate) async fn recover_original(
        &self,
        entry: &JournalEntry,
        gate: &tokio::sync::Mutex<()>,
        summary: &mut RecoverySummary,
    ) -> Result<(), MirrorError> {
        let key = self.remote_key(&entry.remote_path)?;
        let found = self.bounded(self.remote.stat(&key)).await;
        let _guard = gate.lock().await;
        if !self
            .db
            .journal_get(entry.entry_id)?
            .is_some_and(|now| same_entry(&now, entry))
        {
            self.release(entry);
            return Ok(());
        }
        let abandoned = entry.stage == Stage::Abandoned;
        let meta = match found {
            Err(e) => {
                tracing::warn!(page_id = %entry.page_id, error = %e, "mirror recovery: remote store unreadable; the original's entry is kept");
                if !abandoned {
                    self.hold_for_recovery(entry);
                }
                summary.pending.push(entry.page_id.clone());
                return Ok(());
            }
            Ok(None) if entry.stage == Stage::RemoteDone => {
                // Written and gone since: recorded, the next sync notes it.
                RemoteMeta {
                    file: RemoteRef {
                        key: key.clone(),
                        id: entry.result_id.clone().unwrap_or_default(),
                    },
                    version: entry.result_version.clone().unwrap_or_default(),
                    sha256: entry.encoded_sha256.clone(),
                    size: None,
                    editor: None,
                }
            }
            Ok(None) => {
                if !abandoned {
                    // Not written; it may still land: watched for a day.
                    self.abandon_entry(entry, None)?;
                    summary.abandoned.push(entry.page_id.clone());
                }
                return Ok(());
            }
            // The file our finished write made, edited since: ours all the
            // same, recorded at the version we wrote, so the next sync run
            // raises the change as a notice.
            Ok(Some(m))
                if entry.stage == Stage::RemoteDone
                    && entry.result_id.as_deref() == Some(m.file.id.as_str())
                    && m.sha256 != entry.encoded_sha256
                    && !self.original_of_another(&m.file.id, &entry.page_id) =>
            {
                RemoteMeta {
                    file: m.file,
                    version: entry.result_version.clone().unwrap_or_default(),
                    sha256: entry.encoded_sha256.clone(),
                    size: entry.size.and_then(|n| u64::try_from(n).ok()),
                    editor: None,
                }
            }
            Ok(Some(m))
                if m.sha256 != entry.encoded_sha256
                    || self.original_of_another(&m.file.id, &entry.page_id) =>
            {
                // Someone else's file holds the path: ours cannot land there.
                self.abandon_entry(entry, Some(("", "")))?;
                summary.abandoned.push(entry.page_id.clone());
                return Ok(());
            }
            Ok(Some(m)) => m,
        };
        if abandoned {
            if !self.take_for_late_landing(entry) {
                return Ok(()); // another write holds the page: next time
            }
            // Durably out of `Abandoned` before anything else can fail: an
            // entry that holds its page never expires (the expiry does not
            // take the gate). Gone meanwhile: nothing is left to record.
            let moved = self.db.journal_set_stage(
                entry.entry_id,
                Stage::RemoteDone,
                Some((&meta.file.id, &meta.version)),
            );
            match moved {
                Ok(true) => {}
                Ok(false) => {
                    tracing::warn!(page_id = %entry.page_id, entry_id = entry.entry_id, "mirror recovery: an abandoned original entry expired before its late landing was recorded; the page is let go");
                    self.release(entry);
                    return Ok(());
                }
                Err(e) => {
                    self.release(entry);
                    return Err(e);
                }
            }
        }
        if let Some(row) = self.db.original_get(&entry.page_id)? {
            // Recorded already (another upload of the page finished first).
            if row.remote_id != meta.file.id {
                tracing::error!(page_id = %entry.page_id, ours = %row.remote_path, late = %entry.remote_path, "mirror recovery: an original landed late next to the one recorded; it is left in the folder");
            }
            self.abandon_entry(entry, Some(("", "")))?;
            summary.abandoned.push(entry.page_id.clone());
            return Ok(());
        }
        let size = entry
            .size
            .and_then(|n| u64::try_from(n).ok())
            .unwrap_or_default();
        match self.finalise_original(entry, &meta, size) {
            Ok(_) => summary.finalised.push(entry.page_id.clone()),
            Err(e) => {
                tracing::warn!(page_id = %entry.page_id, error = %e, "mirror recovery could not record an original");
                self.hold_for_recovery(entry);
                summary.pending.push(entry.page_id.clone());
            }
        }
        Ok(())
    }

    /// Acknowledge the notice of `page_id`'s original: the remote store's
    /// state of the file becomes the one the mirror knows (a changed file:
    /// its version found; a moved file: its new path), and the notice is
    /// cleared. A file that is gone or outside the folder is no longer
    /// tracked. The working copy's original is untouched. `None` when the
    /// page has no original with a notice.
    ///
    /// # Errors
    ///
    /// The ledger fails.
    pub async fn ack_original(
        &self,
        gate: &tokio::sync::Mutex<()>,
        page_id: &str,
    ) -> Result<Option<OriginalNotice>, MirrorError> {
        let Some(row) = self.db.original_get(page_id)? else {
            return Ok(None);
        };
        let Some(notice) = row.notice else {
            return Ok(None);
        };
        // What the store holds now, not what the last run found: the file
        // may have changed again, or be back, since.
        let found = self.look_at_original(&row, None).await?;
        let _guard = gate.lock().await;
        let Some(mut now) = self.db.original_get(page_id)? else {
            return Ok(None);
        };
        if now != row {
            return Err(StoreError::Changed(self.remote_key(&row.remote_path)?).into());
        }
        match found {
            Found::Known { version, sha256 } | Found::Changed { version, sha256 } => {
                now.version = version;
                // A client's marker for an unread version is never kept as
                // the hash: it would match every later unread version.
                now.sha256 = if is_sha256(&sha256) {
                    sha256
                } else {
                    String::new()
                };
                clear_notice(&mut now);
                self.db.original_upsert(&now)?;
            }
            Found::Moved(Some(path)) if Self::inside_folder(&path) => {
                now.remote_path = path;
                clear_notice(&mut now);
                self.db.original_upsert(&now)?;
            }
            Found::Deleted | Found::Moved(_) => {
                self.db.original_delete(page_id)?;
            }
        }
        tracing::info!(
            page_id,
            notice = notice.as_str(),
            "mirror: a change to an original in the remote store was acknowledged"
        );
        Ok(Some(notice))
    }

    /// What the remote store holds for `row`; `entry` is what the feed or
    /// the listing reported (`None`: not listed in a full listing).
    async fn look_at_original(
        &self,
        row: &OriginalRow,
        entry: Option<&RemoteEntry>,
    ) -> Result<Found, StoreError> {
        let path = match entry.and_then(|e| e.path.clone()) {
            Some(p) => Some(p),
            None => match self.bounded(self.remote.lookup(&row.remote_id)).await? {
                None => return Ok(Found::Deleted),
                Some(e) => match e.path {
                    None => return Ok(Found::Moved(None)),
                    Some(p) => Some(p),
                },
            },
        };
        if path.as_deref() != Some(row.remote_path.as_str()) {
            return Ok(Found::Moved(path));
        }
        let file = RemoteRef {
            key: Key::new(self.tenant.clone(), row.remote_path.clone())
                .map_err(|e| StoreError::Io(std::io::Error::other(e.to_string())))?,
            id: row.remote_id.clone(),
        };
        let versions = match self.bounded(self.remote.versions(&file)).await {
            Ok(v) => v,
            Err(StoreError::NotFound(_)) => return Ok(Found::Deleted),
            Err(e) => return Err(e),
        };
        let Some(head) = versions.last() else {
            return Ok(Found::Deleted);
        };
        if head.version == row.version || (is_sha256(&head.sha256) && head.sha256 == row.sha256) {
            Ok(Found::Known {
                version: head.version.clone(),
                sha256: head.sha256.clone(),
            })
        } else {
            Ok(Found::Changed {
                version: head.version.clone(),
                sha256: head.sha256.clone(),
            })
        }
    }

    /// The sync job's share: every recorded original the feed reports (or,
    /// after a full listing, every one), compared with what the mirror
    /// knows. Notices are recorded under the gate; nothing is written to the
    /// remote store or the working copy. `Err` only for a store that stopped
    /// answering (the run stops there).
    pub(crate) async fn sync_originals(
        &self,
        reported: Vec<(OriginalRow, Option<RemoteEntry>)>,
        gate: &tokio::sync::Mutex<()>,
        report: &mut SyncReport,
    ) -> Result<(), StoreError> {
        for (row, entry) in reported {
            if self.owners().pages.contains_key(&row.page_id) {
                report.deferred += 1;
                continue;
            }
            let found = match self.look_at_original(&row, entry.as_ref()).await {
                Ok(f) => f,
                Err(e @ StoreError::Unavailable(_)) => {
                    report.deferred += 1;
                    return Err(e);
                }
                Err(e) => {
                    tracing::warn!(page_id = %row.page_id, error = %e, "mirror sync: an original could not be looked at; tried again next run");
                    report.deferred += 1;
                    continue;
                }
            };
            let _guard = gate.lock().await;
            let mut now = match self.db.original_get(&row.page_id) {
                Ok(Some(now)) => now,
                // Acknowledged as gone meanwhile.
                Ok(None) => continue,
                Err(e) => {
                    tracing::warn!(page_id = %row.page_id, error = %e, "mirror sync: an original's row could not be read; tried again next run");
                    report.deferred += 1;
                    continue;
                }
            };
            if now != row {
                report.deferred += 1; // acknowledged or changed meanwhile
                continue;
            }
            let (notice, path, version, sha) = match found {
                Found::Known { version, sha256 } => {
                    if now.notice.is_some() || now.version != version {
                        if now.notice.is_some() {
                            report.notices.push(format!(
                                "the original {} is back to the version written here",
                                now.remote_path
                            ));
                        }
                        now.version = version;
                        // A client's marker for an unread version is no
                        // hash: the bytes known stay the ones recorded.
                        if is_sha256(&sha256) {
                            now.sha256 = sha256;
                        }
                        clear_notice(&mut now);
                        if let Err(e) = self.db.original_upsert(&now) {
                            tracing::warn!(page_id = %now.page_id, error = %e, "mirror sync: an original's row could not be updated");
                            report.deferred += 1;
                        }
                    }
                    continue;
                }
                Found::Changed { version, sha256 } => (
                    OriginalNotice::Changed,
                    Some(now.remote_path.clone()),
                    Some(version),
                    Some(sha256),
                ),
                Found::Deleted => (OriginalNotice::Deleted, None, None, None),
                Found::Moved(p) => (OriginalNotice::Moved, p, None, None),
            };
            if now.notice == Some(notice)
                && now.notice_path == path
                && now.notice_version == version
            {
                continue;
            }
            if now.notice != Some(notice) || now.notice_ms.is_none() {
                now.notice_ms = Some(now_ms());
            }
            now.notice = Some(notice);
            now.notice_path = path;
            now.notice_version = version;
            now.notice_sha256 = sha;
            if let Err(e) = self.db.original_upsert(&now) {
                tracing::warn!(page_id = %now.page_id, error = %e, "mirror sync: an original's notice could not be recorded");
                report.deferred += 1;
                continue;
            }
            report.originals.push(now.page_id.clone());
            report.notices.push(format!(
                "the original {} was {} in the remote store; the copy here stays the one in force",
                now.remote_path,
                match notice {
                    OriginalNotice::Changed => "changed",
                    OriginalNotice::Deleted => "deleted",
                    OriginalNotice::Moved => "moved or renamed",
                }
            ));
            tracing::warn!(page_id = %now.page_id, remote_path = %now.remote_path, notice = notice.as_str(), "mirror sync: an original file changed in the remote store; nothing is written back");
        }
        Ok(())
    }

    /// The originals part of the status.
    pub(crate) fn originals_status(&self) -> Result<OriginalsStatus, MirrorError> {
        let rows = self.db.original_all()?;
        let mut out = OriginalsStatus {
            files: rows.len(),
            ..OriginalsStatus::default()
        };
        let mut items: Vec<OriginalNoticeItem> = Vec::new();
        for r in rows {
            let Some(notice) = r.notice else { continue };
            match notice {
                OriginalNotice::Changed => out.changed += 1,
                OriginalNotice::Deleted => out.deleted += 1,
                OriginalNotice::Moved => out.moved += 1,
            }
            items.push(OriginalNoticeItem {
                page_id: r.page_id,
                remote_path: r.remote_path,
                notice,
                path: r.notice_path,
                since_ms: r.notice_ms.unwrap_or_default(),
            });
        }
        items.sort_by(|a, b| a.since_ms.cmp(&b.since_ms).then(a.page_id.cmp(&b.page_id)));
        items.truncate(ORIGINAL_NOTICES_LISTED);
        out.notices = items;
        Ok(out)
    }
}

fn clear_notice(row: &mut OriginalRow) {
    row.notice = None;
    row.notice_path = None;
    row.notice_version = None;
    row.notice_sha256 = None;
    row.notice_ms = None;
}
