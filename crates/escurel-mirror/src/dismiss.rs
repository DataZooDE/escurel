//! Rejecting a proposal for a new object: the file that appeared in the
//! remote store leaves the folder's live part.
//!
//! The reserve step journals a [`JournalKind::Dismiss`] entry (operation
//! `reject`, no bytes) conditional on the observed version the reviewer saw.
//! The remote step, without the gate:
//!
//! 1. The file's versions are read. Gone: nothing is left to move. Another
//!    version on top of the observed one: refused as *changed* (the sync job
//!    files that version as the proposal's replacement).
//! 2. The file is moved by id to `archive/<its path>`; when that name is
//!    taken, to `archive/<stem> (<id>).md`; when the store cannot move files
//!    (or both names are taken), it is deleted conditional on the observed
//!    version (the store's trash keeps it).
//!
//! The finalise step, under the gate: the draft decision is recorded
//! (`discarded`, with the reviewer's reason) and announced, the ledger row is
//! dropped and the file is recorded as a **rejected new file**. A later
//! version of it with other bytes is proposed again by the sync job.
//!
//! Recovery looks the file up by id: in `archive/`, outside the folder or
//! gone means the move landed, and the entry is finalised; still in the
//! folder's live part means it did not, and the entry is abandoned (the
//! proposal stays open). A move that lands after that is put back by the
//! sync job like any rename inside the folder; it is not watched.

use escurel_storage::{RemoteRef, StoreError};
use tokio::sync::MutexGuard;

use crate::db::{RejectedFile, now_ms};
use crate::{
    Decided, FileState, JournalEntry, Mirror, MirrorError, MirrorStep, RecoverySummary, Stage,
    Ticket, WorkingCopy, changed, same_entry,
};

/// The folder that keeps rejected and archived files.
pub(crate) const ARCHIVE_FOLDER: &str = "archive";

/// What the remote step of a dismissal did.
enum Dismissed {
    /// The file is out of the folder's live part: moved to this path, or
    /// deleted (`None`).
    Done(Option<String>),
    /// Another version is on top of the one the reviewer saw.
    Overtaken,
}

/// `archive/<stem> (<first 8 of id>).md`: the second name tried.
fn archive_alternative(path: &str, id: &str) -> String {
    let short: String = id
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(8)
        .collect();
    let (stem, ext) = path.rsplit_once('.').unwrap_or((path, "md"));
    format!("{ARCHIVE_FOLDER}/{stem} ({short}).{ext}")
}

fn unsupported(e: &StoreError) -> bool {
    matches!(e, StoreError::Io(io) if io.kind() == std::io::ErrorKind::Unsupported)
}

impl Mirror {
    /// The remote step (no lock held).
    async fn dismiss_remote(&self, ticket: &Ticket) -> Result<Dismissed, StoreError> {
        let entry = &ticket.entry;
        let file = RemoteRef {
            key: ticket.key.clone(),
            id: entry.remote_id.clone().unwrap_or_default(),
        };
        let expected = entry.expected_version.clone().unwrap_or_default();
        let versions = match self.bounded(self.remote.versions(&file)).await {
            Ok(v) => v,
            Err(StoreError::NotFound(_)) => return Ok(Dismissed::Done(None)),
            Err(e) => return Err(e),
        };
        if versions.last().is_some_and(|h| h.version != expected) {
            return Ok(Dismissed::Overtaken);
        }
        let first = format!("{ARCHIVE_FOLDER}/{}", entry.remote_path);
        let second = archive_alternative(&entry.remote_path, &file.id);
        for to in [first, second] {
            let key = self.remote_key(&to).map_err(|e| {
                StoreError::Io(std::io::Error::other(format!("archive path {to}: {e}")))
            })?;
            match self.bounded(self.remote.rename(&file, &key)).await {
                Ok(()) => return Ok(Dismissed::Done(Some(to))),
                Err(StoreError::Changed(_)) => {}
                Err(StoreError::NotFound(_)) => return Ok(Dismissed::Done(None)),
                Err(e) if unsupported(&e) => break,
                Err(e) => return Err(e),
            }
        }
        // The store cannot move it here: into its trash, conditional on the
        // version the reviewer saw.
        match self.bounded(self.remote.delete(&file, &expected)).await {
            Ok(()) | Err(StoreError::NotFound(_)) => Ok(Dismissed::Done(None)),
            Err(StoreError::Changed(_)) => Ok(Dismissed::Overtaken),
            Err(e) => Err(e),
        }
    }

    /// Whether the ledger still holds the new file `entry` dismisses, with
    /// the proposal it decides open.
    fn dismiss_admitted(&self, entry: &JournalEntry) -> Result<bool, MirrorError> {
        Ok(self.db.ledger_get(&entry.page_id)?.is_some_and(|row| {
            row.state == FileState::New
                && Some(row.remote_id.as_str()) == entry.remote_id.as_deref()
                && row.open_proposal.is_some()
                && row.open_proposal == entry.draft_id
        }))
    }

    /// The finalise step of a dismissal, under the gate: the draft decision,
    /// the ledger row dropped, the file recorded as rejected, the journal
    /// entry closed. `online` as in `finalise_entry`.
    async fn finalise_dismiss(
        &self,
        entry: &JournalEntry,
        wc: &dyn WorkingCopy,
        online: bool,
    ) -> Result<(), MirrorError> {
        let Some(row) = self.db.ledger_get(&entry.page_id)? else {
            return Err(MirrorError::Ledger(format!(
                "{}: the new file's ledger row is gone",
                entry.page_id
            )));
        };
        let mut announce_pending = false;
        match wc.decide(entry).await {
            Ok(Decided::Recorded) => {
                self.step(MirrorStep::DraftDecided).await;
                if let Err(e) = wc.announce(entry).await {
                    tracing::warn!(page_id = %entry.page_id, error = %e, "mirror: the rejection is recorded but not announced yet; recovery announces it");
                    announce_pending = true;
                }
            }
            Ok(Decided::Conflict { status }) => {
                let e = MirrorError::WorkingCopy(format!(
                    "the rejected proposal is {status}, not open; its file was moved already"
                ));
                if online {
                    return Err(e);
                }
                tracing::error!(page_id = %entry.page_id, error = %e, "mirror recovery: finalised a dismissal whose draft decision conflicts");
            }
            Err(e) => {
                return Err(MirrorError::WorkingCopy(format!(
                    "the draft decision could not be recorded yet, recovery tries again: {e}"
                )));
            }
        }
        self.db.reject_new(&RejectedFile {
            remote_id: row.remote_id.clone(),
            page_id: row.page_id.clone(),
            remote_path: row.remote_path.clone(),
            version: row.observed_version.clone(),
            sha256: row.observed_sha256.clone(),
            rejected_ms: now_ms(),
        })?;
        if announce_pending {
            self.db.journal_set_stage(
                entry.entry_id,
                Stage::Decided,
                Some((&row.remote_id, &row.observed_version)),
            )?;
        } else {
            self.db.journal_delete(entry.entry_id)?;
        }
        self.release(entry);
        tracing::info!(page_id = %entry.page_id, draft_id = ?entry.draft_id, "mirror: a proposal for a new object was rejected; its file left the folder");
        Ok(())
    }

    /// The whole sequence of a dismissal after the reservation. Every exit
    /// settles the entry or hands it to recovery.
    pub(crate) async fn dismiss_sequence<'g>(
        &self,
        gate: &'g tokio::sync::Mutex<()>,
        guard: MutexGuard<'g, ()>,
        ticket: &Ticket,
        wc: &dyn WorkingCopy,
    ) -> (
        MutexGuard<'g, ()>,
        Result<escurel_storage::RemoteMeta, MirrorError>,
    ) {
        let entry = &ticket.entry;
        drop(guard);
        let outcome = match self.ensure_owner(&ticket.key).await {
            Ok(()) => self.dismiss_remote(ticket).await,
            Err(e) => {
                let guard = gate.lock().await;
                let closed = self.abandon_entry(entry, Some(("", "")));
                if let Err(c) = closed {
                    self.hold_for_recovery(entry);
                    return (guard, Err(c));
                }
                return (guard, Err(e.into()));
            }
        };
        if matches!(outcome, Ok(Dismissed::Done(_))) {
            if let Err(e) = self.db.journal_set_stage(
                entry.entry_id,
                Stage::RemoteDone,
                Some((
                    entry.remote_id.as_deref().unwrap_or_default(),
                    entry.expected_version.as_deref().unwrap_or_default(),
                )),
            ) {
                tracing::warn!(error = %e, "mirror journal: could not record the dismissal's remote result");
            }
            self.step(MirrorStep::RemoteDone).await;
        }
        let guard = gate.lock().await;
        let meta = escurel_storage::RemoteMeta {
            file: RemoteRef {
                key: ticket.key.clone(),
                id: entry.remote_id.clone().unwrap_or_default(),
            },
            version: entry.expected_version.clone().unwrap_or_default(),
            sha256: String::new(),
            size: None,
            editor: None,
        };
        let result = match outcome {
            Ok(Dismissed::Done(to)) => {
                self.note_reachable();
                tracing::info!(page_id = %entry.page_id, moved_to = ?to, "mirror: a rejected new file left the folder (moved, or trashed when `None`)");
                match self.finalise_dismiss(entry, wc, true).await {
                    Ok(()) => Ok(meta),
                    Err(e) => {
                        self.hold_for_recovery(entry);
                        Err(e)
                    }
                }
            }
            Ok(Dismissed::Overtaken) => match self.abandon_entry(entry, Some(("", ""))) {
                Ok(()) => Err(changed(&ticket.key).into()),
                Err(e) => {
                    self.hold_for_recovery(entry);
                    Err(e)
                }
            },
            Err(e) => {
                // A move or a delete may have landed: recovery looks.
                self.note_unreachable(&e.to_string());
                self.hold_for_recovery(entry);
                Err(e.into())
            }
        };
        (guard, result)
    }

    /// Recovery of a dismissal: the file looked up by id.
    pub(crate) async fn recover_dismiss(
        &self,
        entry: &JournalEntry,
        wc: &dyn WorkingCopy,
        gate: &tokio::sync::Mutex<()>,
        summary: &mut RecoverySummary,
    ) -> Result<(), MirrorError> {
        let id = entry.remote_id.clone().unwrap_or_default();
        let found = self.bounded(self.remote.lookup(&id)).await;
        let _guard = gate.lock().await;
        if !self
            .db
            .journal_get(entry.entry_id)?
            .is_some_and(|now| same_entry(&now, entry))
        {
            self.release(entry);
            return Ok(());
        }
        let landed = match found {
            Ok(None) => true,
            Ok(Some(e)) => e
                .path
                .as_deref()
                .is_none_or(|p| p.starts_with(&format!("{ARCHIVE_FOLDER}/"))),
            Err(e) => {
                tracing::warn!(page_id = %entry.page_id, error = %e, "mirror recovery: remote store unreadable; the dismissal is kept");
                self.hold_for_recovery(entry);
                summary.pending.push(entry.page_id.clone());
                return Ok(());
            }
        };
        if !landed || !self.dismiss_admitted(entry)? {
            if landed {
                tracing::warn!(page_id = %entry.page_id, "mirror recovery: the new file a dismissal was for is no longer proposed; abandoned");
            }
            self.abandon_entry(entry, Some(("", "")))?;
            summary.abandoned.push(entry.page_id.clone());
            return Ok(());
        }
        match self.finalise_dismiss(entry, wc, false).await {
            Ok(()) => summary.finalised.push(entry.page_id.clone()),
            Err(e) => {
                tracing::warn!(page_id = %entry.page_id, error = %e, "mirror recovery could not finalise a dismissal");
                self.hold_for_recovery(entry);
                summary.pending.push(entry.page_id.clone());
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_second_archive_name_carries_part_of_the_id() {
        assert_eq!(
            archive_alternative("customer/new.md", "01ABC-def_ghij"),
            "archive/customer/new (01ABCdef).md"
        );
    }
}
