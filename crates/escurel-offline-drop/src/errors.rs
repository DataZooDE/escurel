use thiserror::Error;

#[derive(Debug, Error, Clone, PartialEq, Eq)]
pub enum DropError {
    #[error("invalid input: {0}")]
    InvalidInput(String),
    #[error("key mismatch or invalid key: {0}")]
    InvalidKey(String),
    #[error("AAD mismatch or invalid AAD: {0}")]
    InvalidAad(String),
    #[error("invalid inner sender signature: {0}")]
    InvalidSignature(String),
    #[error("drop envelope expired")]
    Expired,
    #[error("chunk integrity error: {0}")]
    ChunkError(String),
    #[error("HPKE crypto failure: {0}")]
    CryptoError(String),
    #[error("I/O error: {0}")]
    IoError(String),
    #[error("insecure file permissions: {0}")]
    PermissionError(String),
}

pub type Result<T> = std::result::Result<T, DropError>;
