//! The check of a remote folder before a deployment switches to it
//! (`escurel-server store-check`): whose the folder is, and whether the store
//! behaves as the mirror needs. It opens no ledger, claims no marker and
//! writes nothing but the probe's own test file, which it removes again.
//!
//! The folder is **empty** (nothing but the mirror's own files), **ours**
//! (the ownership marker names this deployment's instance), owned by
//! **another** deployment (any other marker, also when this deployment has
//! no instance id yet), or holds **foreign files** without a marker. The
//! probe is the start check's ([`crate::Mirror::start`]); it is skipped for a
//! folder another deployment owns or that holds foreign files, so a check
//! never writes there. The folder is usable when it is empty or ours and the
//! probe passed. "Ours" compares the instance id only: a restored copy with
//! the same instance file sees the original's folder as ours.

use std::time::Duration;

use escurel_storage::{RemoteStore, StoreError};
use serde::{Deserialize, Serialize};

use crate::owner::{ProbeError, Prober, own_path};

/// Whose the folder is ([`FolderCheck::folder`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FolderState {
    /// Nothing but the mirror's own files.
    Empty,
    /// The ownership marker names this deployment.
    Ours,
    /// The ownership marker names another deployment (or cannot be read).
    OtherOwner,
    /// Files and no ownership marker.
    ForeignFiles,
    /// The folder could not be listed.
    Unknown,
}

/// How the probe went ([`FolderCheck::probe`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProbeState {
    Passed,
    Failed,
    /// Not run: the folder could not be listed, another deployment owns it,
    /// or it holds foreign files.
    Skipped,
}

/// What [`check_folder`] found. `code` and `message` say the one thing to
/// act on, `message` in words an end user understands.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct FolderCheck {
    /// The folder is usable for this deployment: empty or ours, and the
    /// probe passed.
    pub ok: bool,
    /// What the client is attached to ([`RemoteStore::target`]).
    pub target: String,
    pub folder: FolderState,
    /// Files in the folder that are not the mirror's own.
    pub foreign_files: usize,
    pub probe: ProbeState,
    /// `ready`, `other_owner`, `foreign_files`, `store_unavailable`,
    /// `store_refused` or `probe_failed`.
    pub code: String,
    pub message: String,
}

/// Check the folder `remote` is attached to for the deployment whose
/// instance id is `instance_id` (`None`: it has none yet). Each remote call
/// is bounded by `timeout`. See the module documentation.
pub async fn check_folder(
    remote: &dyn RemoteStore,
    tenant: &str,
    instance_id: Option<&str>,
    timeout: Duration,
) -> FolderCheck {
    let prober = Prober {
        remote,
        tenant,
        timeout,
        hook: None,
    };
    let mut out = FolderCheck {
        ok: false,
        target: remote.target(),
        folder: FolderState::Unknown,
        foreign_files: 0,
        probe: ProbeState::Skipped,
        code: String::new(),
        message: String::new(),
    };
    let listing = match tokio::time::timeout(timeout, remote.list_folder()).await {
        Ok(Ok(l)) => l,
        Ok(Err(e)) => return refused(out, &e, "list the folder"),
        Err(_) => {
            return refused(
                out,
                &StoreError::Unavailable(format!("no answer within {timeout:?}")),
                "list the folder",
            );
        }
    };
    out.foreign_files = listing
        .iter()
        .filter(|e| e.path.as_deref().is_some_and(|p| !own_path(p)))
        .count();
    let marker = match prober.read_marker().await {
        Ok(m) => m,
        Err(e) => return refused(out, &e, "read the folder's ownership marker"),
    };
    out.folder = match (&marker, instance_id) {
        (Some((_, m)), Some(id)) if m.instance_id == id => FolderState::Ours,
        (Some(_), _) => FolderState::OtherOwner,
        (None, _) if out.foreign_files > 0 => FolderState::ForeignFiles,
        (None, _) => FolderState::Empty,
    };
    if out.folder == FolderState::OtherOwner {
        out.code = "other_owner".to_owned();
        out.message = "This folder is already used by another installation. Choose a \
                       different folder, or move that installation away from it first."
            .to_owned();
        return out;
    }
    // A folder with somebody else's files is not usable whatever the probe
    // would show: nothing is written there.
    if out.folder == FolderState::ForeignFiles {
        out.code = "foreign_files".to_owned();
        out.message = format!(
            "This folder already contains {} file(s) that were not written by this \
             installation. Choose an empty folder.",
            out.foreign_files
        );
        return out;
    }
    let mut notices = Vec::new();
    match prober.probe(&mut notices, false).await {
        Ok(()) => out.probe = ProbeState::Passed,
        Err(ProbeError::Behaviour(why)) => {
            out.probe = ProbeState::Failed;
            "probe_failed".clone_into(&mut out.code);
            out.message =
                format!("The storage does not work as needed: {why}. This storage cannot be used.");
            return out;
        }
        Err(ProbeError::Store(e)) => {
            out.probe = ProbeState::Failed;
            return refused(out, &e, "write a test file");
        }
    }
    match out.folder {
        FolderState::Ours => {
            out.ok = true;
            "ready".clone_into(&mut out.code);
            out.message = "This folder carries this installation's ownership marker, and the \
                           storage works as needed. If this installation was restored from a \
                           copy, make sure the original no longer uses the folder."
                .to_owned();
        }
        _ => {
            out.ok = true;
            "ready".clone_into(&mut out.code);
            out.message =
                "The folder is empty and the storage works as needed. It can be used.".to_owned();
        }
    }
    out
}

/// `out` for a store that failed while the check tried to `what`.
fn refused(mut out: FolderCheck, e: &StoreError, what: &str) -> FolderCheck {
    out.ok = false;
    let (code, message) = match e {
        StoreError::Unavailable(why) => (
            "store_unavailable",
            format!(
                "The storage could not be reached while trying to {what} ({why}). Check the \
                 connection and try again."
            ),
        ),
        StoreError::Changed(_) | StoreError::Slipped { .. } => (
            "probe_failed",
            format!(
                "The storage did not handle a test file as needed while trying to {what}. This \
                 storage cannot be used."
            ),
        ),
        other => (
            "store_refused",
            format!(
                "The storage refused to {what} ({other}). Check that the folder exists and \
                 that the account has permission to edit it."
            ),
        ),
    };
    code.clone_into(&mut out.code);
    out.message = message;
    out
}
