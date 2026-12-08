//! The mirror's error type.

use escurel_storage::StoreError;

/// What a mirror call can answer.
///
/// [`MirrorError::Store`] carries the answers a caller acts on: the remote
/// store's `Changed`, `NotFound` and `Unavailable`, and `Reserved` when
/// another write of the page is in flight. The other variants are the
/// mirror's own failures; a gateway answers them as internal errors.
#[derive(Debug, thiserror::Error)]
pub enum MirrorError {
    /// Changed, gone, unavailable or reserved (see [`StoreError`]).
    #[error(transparent)]
    Store(#[from] StoreError),
    /// The page is not in the mirror's scope.
    #[error("{0} is not a mirrored page")]
    NotMirrored(String),
    /// The ledger and journal database failed.
    #[error("mirror ledger: {0}")]
    Ledger(String),
    /// A file of the mirror's own directory (observations) failed.
    #[error("mirror files: {0}")]
    Io(#[from] std::io::Error),
    /// The remote store holds the write and the working copy could not take
    /// it. The journal entry stays; recovery applies it again.
    #[error("the remote store holds the write, the working copy failed: {0}")]
    WorkingCopy(String),
    /// The page cannot be held in the remote store's form (the store's
    /// codec refused it). Nothing was reserved or written.
    #[error("the page cannot be held in the remote store: {0}")]
    Codec(#[from] crate::CodecError),
    /// The start check (or adopt, take over, detach) refused: the mirror
    /// must not write to this folder as things are.
    #[error("the remote store mirror refused: {0}")]
    StartRefused(String),
    /// An original file larger than the remote store's read limit
    /// (`ESCUREL_MIRROR_MAX_FILE_BYTES`): refused before anything is written.
    #[error("the file is {size} bytes; the remote store takes files up to {limit} bytes")]
    TooLarge { size: u64, limit: u64 },
}

impl MirrorError {
    /// The [`StoreError`] inside, if this is one.
    #[must_use]
    pub fn as_store(&self) -> Option<&StoreError> {
        match self {
            Self::Store(e) => Some(e),
            _ => None,
        }
    }
}
