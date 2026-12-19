//! Sign-in as a service account: a signed JWT assertion exchanged for an
//! access token (OAuth 2.0 JWT bearer grant), cached until shortly before it
//! expires.
//!
//! The key is read once from a JSON key file. Neither the key nor a token is
//! ever logged or put into an error message; `Debug` shows the account's
//! address only.

use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use jsonwebtoken::{Algorithm, EncodingKey, Header};
use serde::{Deserialize, Serialize};

use crate::remote::device_oauth::DeviceOAuthTokenProvider;
use crate::{Result, SecretString, StoreError};

/// The token endpoint used when the key file names none.
const DEFAULT_TOKEN_URI: &str = "https://oauth2.googleapis.com/token";

/// Full access to the files the account can reach: the shared drive it is a
/// member of. Narrower scopes do not reach a shared drive's files.
pub(crate) const SCOPE: &str = "https://www.googleapis.com/auth/drive";

/// A token is renewed this long before it expires.
const RENEW_BEFORE: Duration = Duration::from_secs(120);

/// The fields of a service account key file this client reads.
#[derive(Deserialize)]
struct KeyFile {
    client_email: String,
    private_key: String,
    #[serde(default)]
    private_key_id: Option<String>,
    #[serde(default)]
    token_uri: Option<String>,
}

#[derive(Serialize)]
struct Claims<'a> {
    iss: &'a str,
    scope: &'a str,
    aud: &'a str,
    iat: u64,
    exp: u64,
}

#[derive(Deserialize)]
struct TokenReply {
    access_token: String,
    #[serde(default)]
    expires_in: Option<u64>,
}

/// Authentication mechanism for [`super::DriveStore`].
pub(crate) enum DriveAuth {
    ServiceAccount(ServiceAccount),
    DeviceOAuth(Arc<DeviceOAuthTokenProvider>),
}

impl std::fmt::Debug for DriveAuth {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::ServiceAccount(sa) => sa.fmt(f),
            Self::DeviceOAuth(p) => p.fmt(f),
        }
    }
}

impl DriveAuth {
    pub(crate) async fn token(&self, http: &reqwest::Client) -> Result<SecretString> {
        match self {
            Self::ServiceAccount(sa) => sa.token(http).await.map(SecretString::new),
            Self::DeviceOAuth(p) => p.access_token().await,
        }
    }

    pub(crate) async fn invalidate(&self) {
        match self {
            Self::ServiceAccount(sa) => sa.invalidate().await,
            Self::DeviceOAuth(p) => p.invalidate().await,
        }
    }
}

/// A service account and its cached access token.
pub(crate) struct ServiceAccount {
    email: String,
    key: EncodingKey,
    key_id: Option<String>,
    token_uri: String,
    cached: tokio::sync::Mutex<Option<(String, Instant)>>,
}

impl std::fmt::Debug for ServiceAccount {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServiceAccount")
            .field("email", &self.email)
            .field("token_uri", &self.token_uri)
            .finish_non_exhaustive()
    }
}

fn config_error(what: &str) -> StoreError {
    StoreError::Io(std::io::Error::new(
        std::io::ErrorKind::InvalidInput,
        format!("service account key file: {what}"),
    ))
}

impl ServiceAccount {
    /// Read the key file at `path`.
    ///
    /// # Errors
    ///
    /// The file cannot be read, is not a service account key, or its key is
    /// not an RSA private key in PEM form. The message never quotes the
    /// file's content.
    pub(crate) fn from_key_file(path: &Path) -> Result<Self> {
        let raw = std::fs::read(path).map_err(|e| {
            StoreError::Io(std::io::Error::new(
                e.kind(),
                format!("service account key file {}: {e}", path.display()),
            ))
        })?;
        crate::remote::check_secret_mode(path)?;
        let file: KeyFile = serde_json::from_slice(&raw).map_err(|_| {
            config_error("not a service account key (JSON with client_email and private_key)")
        })?;
        let key = EncodingKey::from_rsa_pem(file.private_key.as_bytes())
            .map_err(|_| config_error("private_key is not an RSA private key in PEM form"))?;
        if file.client_email.trim().is_empty() {
            return Err(config_error("client_email is empty"));
        }
        Ok(Self {
            email: file.client_email.trim().to_owned(),
            key,
            key_id: file.private_key_id.filter(|k| !k.is_empty()),
            token_uri: {
                let uri = file
                    .token_uri
                    .filter(|u| !u.trim().is_empty())
                    .unwrap_or_else(|| DEFAULT_TOKEN_URI.to_owned());
                crate::remote::secure_url(&uri)
                    .map_err(|_| config_error("token_uri must be https (or http to loopback)"))?;
                uri
            },
            cached: tokio::sync::Mutex::new(None),
        })
    }

    /// The account's address.
    pub(crate) fn email(&self) -> &str {
        &self.email
    }

    /// A valid access token, from the cache or freshly signed in.
    ///
    /// # Errors
    ///
    /// [`StoreError::Unavailable`] when the token endpoint cannot be reached
    /// or fails; [`StoreError::Io`] (`PermissionDenied`) when it refuses the
    /// account (a revoked or wrong key).
    pub(crate) async fn token(&self, http: &reqwest::Client) -> Result<String> {
        let mut cached = self.cached.lock().await;
        if let Some((token, until)) = cached.as_ref()
            && Instant::now() + RENEW_BEFORE < *until
        {
            return Ok(token.clone());
        }
        let (token, lifetime) = self.sign_in(http).await?;
        *cached = Some((token.clone(), Instant::now() + lifetime));
        Ok(token)
    }

    /// Drop the cached token (the store answered 401 with it).
    pub(crate) async fn invalidate(&self) {
        *self.cached.lock().await = None;
    }

    async fn sign_in(&self, http: &reqwest::Client) -> Result<(String, Duration)> {
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let mut header = Header::new(Algorithm::RS256);
        header.kid.clone_from(&self.key_id);
        let assertion = jsonwebtoken::encode(
            &header,
            &Claims {
                iss: &self.email,
                scope: SCOPE,
                aud: &self.token_uri,
                iat: now,
                exp: now + 3600,
            },
            &self.key,
        )
        .map_err(|_| config_error("the key cannot sign"))?;
        let reply = http
            .post(&self.token_uri)
            .form(&[
                ("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer"),
                ("assertion", assertion.as_str()),
            ])
            .send()
            .await
            .map_err(|e| {
                StoreError::Unavailable(format!("service account sign-in: {}", e.without_url()))
            })?;
        let status = reply.status();
        if status.is_success() {
            let body: TokenReply = reply.json().await.map_err(|_| {
                StoreError::Unavailable("service account sign-in: unreadable reply".to_owned())
            })?;
            let lifetime = Duration::from_secs(body.expires_in.unwrap_or(3600).max(60));
            return Ok((body.access_token, lifetime));
        }
        if status.is_server_error() || status.as_u16() == 429 {
            return Err(StoreError::Unavailable(format!(
                "service account sign-in: {status}"
            )));
        }
        Err(StoreError::Io(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!("service account sign-in refused ({status}): check the key and its account"),
        )))
    }
}
