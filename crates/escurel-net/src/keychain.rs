//! OS keychain storage for manual HTTP proxy passwords (`service = "io.escurel.proxy"`,
//! `account = "manual-proxy"`). Never falls back to plaintext files on disk.

use std::sync::Arc;

use datazoo_link_node::PasswordProvider;
use thiserror::Error;
use zeroize::Zeroizing;

/// Keychain service identifier shared by CLI and Desktop.
pub const KEYRING_SERVICE: &str = "io.escurel.proxy";

/// Keychain account identifier for the manual proxy password.
pub const KEYRING_ACCOUNT: &str = "manual-proxy";

/// Errors returned when interacting with the OS keychain.
#[derive(Debug, Error)]
pub enum KeychainError {
    #[error("OS keychain is unavailable or locked: {0}")]
    Unavailable(String),
    #[error("proxy password must not be empty")]
    EmptyPassword,
    #[error("OS keychain support is disabled in this build")]
    Disabled,
}

#[cfg(feature = "keychain")]
fn entry() -> Result<keyring::Entry, KeychainError> {
    keyring::Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT)
        .map_err(|e| KeychainError::Unavailable(e.to_string()))
}

/// Run a blocking keychain operation on a dedicated OS thread when inside a Tokio runtime
/// so `zbus`/`secret-service` never panics by re-entering the current runtime.
#[cfg(feature = "keychain")]
fn run_isolated<T, F>(op: F) -> Result<T, KeychainError>
where
    T: Send + 'static,
    F: FnOnce() -> Result<T, KeychainError> + Send + 'static,
{
    if tokio::runtime::Handle::try_current().is_ok() {
        std::thread::spawn(op)
            .join()
            .map_err(|_| KeychainError::Unavailable("keychain worker thread panicked".to_owned()))?
    } else {
        op()
    }
}

/// Store the manual proxy password in the OS keychain (fails closed if unavailable).
pub fn store_proxy_password(password: &str) -> Result<(), KeychainError> {
    let pw = Zeroizing::new(password.to_owned());
    if pw.is_empty() {
        return Err(KeychainError::EmptyPassword);
    }
    #[cfg(feature = "keychain")]
    {
        run_isolated(move || {
            let e = entry()?;
            e.set_password(pw.as_str())
                .map_err(|err| KeychainError::Unavailable(err.to_string()))
        })
    }
    #[cfg(not(feature = "keychain"))]
    {
        let _ = pw;
        Err(KeychainError::Disabled)
    }
}

/// Load the manual proxy password from the OS keychain, returning `None` if absent or locked.
#[must_use]
pub fn load_proxy_password() -> Option<Zeroizing<String>> {
    #[cfg(feature = "keychain")]
    {
        let res = run_isolated(|| {
            let e = entry()?;
            match e.get_password() {
                Ok(pw) if !pw.is_empty() => Ok(Some(Zeroizing::new(pw))),
                Ok(_) => Ok(None),
                Err(keyring::Error::NoEntry) => Ok(None),
                Err(err) => Err(KeychainError::Unavailable(err.to_string())),
            }
        });
        res.ok().flatten()
    }
    #[cfg(not(feature = "keychain"))]
    {
        None
    }
}

/// Return `true` if a manual proxy password is currently stored in the OS keychain.
#[must_use]
pub fn has_proxy_password() -> bool {
    load_proxy_password().is_some()
}

/// Delete any stored manual proxy password from the OS keychain.
pub fn delete_proxy_password() -> Result<bool, KeychainError> {
    #[cfg(feature = "keychain")]
    {
        run_isolated(|| {
            let e = entry()?;
            match e.delete_credential() {
                Ok(()) => Ok(true),
                Err(keyring::Error::NoEntry) => Ok(false),
                Err(err) => Err(KeychainError::Unavailable(err.to_string())),
            }
        })
    }
    #[cfg(not(feature = "keychain"))]
    {
        Err(KeychainError::Disabled)
    }
}

/// Construct a lazy [`PasswordProvider`] backed by the OS keychain.
#[must_use]
pub fn keychain_password_provider() -> PasswordProvider {
    Arc::new(load_proxy_password)
}
