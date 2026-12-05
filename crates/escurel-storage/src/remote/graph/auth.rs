//! App-only sign-in with a certificate (OAuth 2.0 client credentials with a
//! signed JWT assertion), and the cached access token.
//!
//! The certificate and its private key are read from files on every token
//! refresh, so a rotated key is picked up without a restart. Neither the key,
//! the assertion nor the token is ever logged or put into an error: errors
//! name the file and what was wrong with it, never its content.

use std::path::PathBuf;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine;
use serde::{Deserialize, Serialize};
use tokio::sync::Mutex;

use crate::{SecretString, StoreError};

/// The app registration the client signs in as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphCredentials {
    /// Directory (tenant) id. Also the middle part of every editor identity
    /// (`<namespace>:<tenant id>:<object id>`).
    pub tenant_id: String,
    /// Application (client) id.
    pub client_id: String,
    /// PEM file holding the app's certificate (its SHA-1 thumbprint goes
    /// into the assertion as `x5t`). May be the same file as the key.
    pub certificate_file: PathBuf,
    /// PEM file holding the certificate's RSA private key (PKCS#1 or
    /// PKCS#8). Mode 600; read on every refresh, never logged.
    pub private_key_file: PathBuf,
}

/// How long an assertion is valid. Short: it is used at once.
const ASSERTION_LIFETIME: u64 = 600;

/// Refresh this long before the token expires.
const REFRESH_MARGIN: Duration = Duration::from_secs(300);

#[derive(Serialize)]
struct AssertionClaims<'a> {
    aud: &'a str,
    iss: &'a str,
    sub: &'a str,
    jti: String,
    nbf: u64,
    iat: u64,
    exp: u64,
}

#[derive(Deserialize)]
struct TokenReply {
    access_token: Option<String>,
    expires_in: Option<u64>,
    error: Option<String>,
}

struct Cached {
    token: SecretString,
    refresh_at: Instant,
}

/// The access token for the configured scope, cached until shortly before it
/// expires. One refresh at a time; concurrent callers wait for it.
pub(super) struct TokenSource {
    http: reqwest::Client,
    token_url: String,
    scope: String,
    creds: GraphCredentials,
    cached: Mutex<Option<Cached>>,
}

impl TokenSource {
    pub(super) fn new(
        http: reqwest::Client,
        token_url: String,
        scope: String,
        creds: GraphCredentials,
    ) -> Self {
        Self {
            http,
            token_url,
            scope,
            creds,
            cached: Mutex::new(None),
        }
    }

    pub(super) fn credentials(&self) -> &GraphCredentials {
        &self.creds
    }

    /// A valid access token, refreshed when needed.
    pub(super) async fn token(&self) -> crate::Result<SecretString> {
        let mut slot = self.cached.lock().await;
        if let Some(c) = slot.as_ref()
            && Instant::now() < c.refresh_at
        {
            return Ok(c.token.clone());
        }
        let (token, lifetime) = self.fetch().await?;
        let refresh_in = lifetime.checked_sub(REFRESH_MARGIN).unwrap_or(lifetime / 2);
        *slot = Some(Cached {
            token: token.clone(),
            refresh_at: Instant::now() + refresh_in,
        });
        Ok(token)
    }

    /// Drop the cached token (the API answered 401 with it).
    pub(super) async fn invalidate(&self) {
        *self.cached.lock().await = None;
    }

    async fn fetch(&self) -> crate::Result<(SecretString, Duration)> {
        let assertion = self.assertion().await?;
        let form = [
            ("client_id", self.creds.client_id.as_str()),
            ("scope", self.scope.as_str()),
            ("grant_type", "client_credentials"),
            (
                "client_assertion_type",
                "urn:ietf:params:oauth:client-assertion-type:jwt-bearer",
            ),
            ("client_assertion", assertion.expose()),
        ];
        let reply = self
            .http
            .post(&self.token_url)
            .form(&form)
            .send()
            .await
            .map_err(|e| {
                StoreError::Unavailable(format!(
                    "graph sign-in: the token endpoint did not answer ({})",
                    super::transport_kind(&e)
                ))
            })?;
        let status = reply.status();
        let body: TokenReply = reply.json().await.unwrap_or(TokenReply {
            access_token: None,
            expires_in: None,
            error: None,
        });
        if status.is_success()
            && let Some(token) = body.access_token.filter(|t| !t.is_empty())
        {
            let lifetime = Duration::from_secs(body.expires_in.unwrap_or(3600).max(60));
            return Ok((SecretString::new(token), lifetime));
        }
        let code = body.error.unwrap_or_else(|| "no error code".to_owned());
        if status.as_u16() == 429 || status.is_server_error() {
            return Err(StoreError::Unavailable(format!(
                "graph sign-in: the token endpoint answered {status} ({code})"
            )));
        }
        Err(StoreError::Io(std::io::Error::other(format!(
            "graph sign-in refused: {status} ({code}); check the tenant id, client id and certificate"
        ))))
    }

    /// The signed client assertion, from the key and certificate files.
    async fn assertion(&self) -> crate::Result<SecretString> {
        let cert_raw = read_file(&self.creds.certificate_file, "certificate").await?;
        crate::remote::check_secret_mode(&self.creds.private_key_file)?;
        let key_raw = if self.creds.private_key_file == self.creds.certificate_file {
            cert_raw.clone()
        } else {
            read_file(&self.creds.private_key_file, "private key").await?
        };
        let cert_der = pem::parse_many(&cert_raw)
            .ok()
            .and_then(|blocks| blocks.into_iter().find(|b| b.tag() == "CERTIFICATE"))
            .map(pem::Pem::into_contents)
            .ok_or_else(|| {
                bad_file(
                    &self.creds.certificate_file,
                    "holds no PEM CERTIFICATE block",
                )
            })?;
        let key_block = pem::parse_many(&key_raw)
            .ok()
            .and_then(|blocks| {
                blocks
                    .into_iter()
                    .find(|b| matches!(b.tag(), "PRIVATE KEY" | "RSA PRIVATE KEY"))
            })
            .ok_or_else(|| {
                bad_file(
                    &self.creds.private_key_file,
                    "holds no PEM RSA private key block",
                )
            })?;
        let key = jsonwebtoken::EncodingKey::from_rsa_pem(pem::encode(&key_block).as_bytes())
            .map_err(|_| {
                bad_file(
                    &self.creds.private_key_file,
                    "is not a usable RSA private key",
                )
            })?;
        let thumbprint = {
            use sha1::Digest;
            base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(sha1::Sha1::digest(&cert_der))
        };
        let mut header = jsonwebtoken::Header::new(jsonwebtoken::Algorithm::RS256);
        header.x5t = Some(thumbprint);
        let now = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let claims = AssertionClaims {
            aud: &self.token_url,
            iss: &self.creds.client_id,
            sub: &self.creds.client_id,
            jti: uuid::Uuid::new_v4().to_string(),
            nbf: now.saturating_sub(5),
            iat: now,
            exp: now + ASSERTION_LIFETIME,
        };
        jsonwebtoken::encode(&header, &claims, &key)
            .map(SecretString::new)
            .map_err(|_| {
                bad_file(
                    &self.creds.private_key_file,
                    "could not sign the client assertion",
                )
            })
    }
}

async fn read_file(path: &std::path::Path, what: &str) -> crate::Result<Vec<u8>> {
    tokio::fs::read(path).await.map_err(|e| {
        StoreError::Io(std::io::Error::new(
            e.kind(),
            format!(
                "graph sign-in: the {what} file {} cannot be read: {}",
                path.display(),
                e.kind()
            ),
        ))
    })
}

fn bad_file(path: &std::path::Path, what: &str) -> StoreError {
    StoreError::Io(std::io::Error::other(format!(
        "graph sign-in: {} {what}",
        path.display()
    )))
}
