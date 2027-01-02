//! App-only sign-in (OAuth 2.0 client credentials) with a certificate (a
//! signed JWT assertion, recommended for production) or a client secret, and
//! the cached access token.
//!
//! The certificate and its private key, or the secret, are read from files on
//! every token refresh, so a rotated key or secret is picked up without a
//! restart. Neither the key, the secret, the assertion nor the token is ever
//! logged or put into an error: errors name the file and what was wrong with
//! it, never its content.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::Engine;
use serde::{Deserialize, Serialize};

use crate::remote::device_oauth::{DeviceOAuthTokenProvider, TokenCache, read_secret_file_checked};
use crate::{SecretString, StoreError};

/// The app registration the client signs in as.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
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
    /// A file holding the app's client secret (mode 600), instead of the
    /// certificate: then `certificate_file` and `private_key_file` are
    /// empty. Exactly one of the two must be configured. A certificate is
    /// recommended for production (a secret is a password that travels with
    /// every sign-in).
    pub client_secret_file: Option<PathBuf>,
}

impl GraphCredentials {
    /// Whether exactly one way to sign in is configured.
    #[must_use]
    pub fn one_way_to_sign_in(&self) -> bool {
        let cert = !self.certificate_file.as_os_str().is_empty()
            && !self.private_key_file.as_os_str().is_empty();
        let partial_cert = !self.certificate_file.as_os_str().is_empty()
            || !self.private_key_file.as_os_str().is_empty();
        match &self.client_secret_file {
            Some(f) => !f.as_os_str().is_empty() && !partial_cert,
            None => cert,
        }
    }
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

pub(super) struct ClientCredentialsSource {
    http: reqwest::Client,
    token_url: String,
    scope: String,
    creds: GraphCredentials,
    cached: TokenCache,
}

/// The access token for the configured scope, cached until shortly before it
/// expires. One refresh at a time; concurrent callers wait for it.
pub(super) enum TokenSource {
    ClientCredentials(Box<ClientCredentialsSource>),
    DeviceOAuth {
        provider: Arc<DeviceOAuthTokenProvider>,
        tenant_id: String,
    },
}

impl TokenSource {
    pub(super) fn new(
        http: reqwest::Client,
        token_url: String,
        scope: String,
        creds: GraphCredentials,
    ) -> Self {
        Self::ClientCredentials(Box::new(ClientCredentialsSource {
            http,
            token_url,
            scope,
            creds,
            cached: TokenCache::default(),
        }))
    }

    pub(super) fn from_device_oauth(
        provider: Arc<DeviceOAuthTokenProvider>,
        tenant_id: String,
    ) -> Self {
        Self::DeviceOAuth {
            provider,
            tenant_id,
        }
    }

    pub(super) fn tenant_id(&self) -> &str {
        match self {
            Self::ClientCredentials(s) => s.creds.tenant_id.trim(),
            Self::DeviceOAuth { tenant_id, .. } => tenant_id.trim(),
        }
    }

    /// A valid access token, refreshed when needed.
    pub(super) async fn token(&self) -> crate::Result<SecretString> {
        match self {
            Self::ClientCredentials(s) => s.token().await,
            Self::DeviceOAuth { provider, .. } => provider.access_token().await,
        }
    }

    /// Drop the cached token (the API answered 401 with it).
    pub(super) async fn invalidate(&self) {
        match self {
            Self::ClientCredentials(s) => s.invalidate().await,
            Self::DeviceOAuth { provider, .. } => provider.invalidate().await,
        }
    }
}

impl ClientCredentialsSource {
    /// A valid access token, refreshed when needed.
    async fn token(&self) -> crate::Result<SecretString> {
        self.cached
            .get_or_fetch(REFRESH_MARGIN, || self.fetch())
            .await
    }

    /// Drop the cached token (the API answered 401 with it).
    async fn invalidate(&self) {
        self.cached.invalidate().await;
    }

    async fn fetch(&self) -> crate::Result<(SecretString, Duration)> {
        let (proof_key, proof) = match &self.creds.client_secret_file {
            Some(file) => ("client_secret", self.secret(file).await?),
            None => ("client_assertion", self.assertion().await?),
        };
        let mut form = vec![
            ("client_id", self.creds.client_id.as_str()),
            ("scope", self.scope.as_str()),
            ("grant_type", "client_credentials"),
        ];
        if proof_key == "client_assertion" {
            form.push((
                "client_assertion_type",
                "urn:ietf:params:oauth:client-assertion-type:jwt-bearer",
            ));
        }
        form.push((proof_key, proof.expose()));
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
        let body: TokenReply = escurel_net::read_body_limited(reply, 1024 * 1024)
            .await
            .ok()
            .and_then(|raw| serde_json::from_slice(&raw).ok())
            .unwrap_or(TokenReply {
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
            "graph sign-in refused: {status} ({code}); check the tenant id, client id and {}",
            if self.creds.client_secret_file.is_some() {
                "client secret"
            } else {
                "certificate"
            }
        ))))
    }

    /// The client secret from its file (mode 600), trimmed.
    async fn secret(&self, file: &std::path::Path) -> crate::Result<SecretString> {
        let path = file.to_path_buf();
        let raw =
            tokio::task::spawn_blocking(move || read_secret_file_checked(&path, "graph sign-in"))
                .await
                .map_err(|e| {
                    StoreError::Io(std::io::Error::other(format!("graph sign-in: {e}")))
                })??;
        let text = String::from_utf8(raw).map_err(|_| bad_file(file, "is not UTF-8 text"))?;
        let secret = text.trim();
        if secret.is_empty() {
            return Err(bad_file(file, "is empty"));
        }
        Ok(SecretString::new(secret.to_owned()))
    }

    /// The signed client assertion, from the key and certificate files.
    async fn assertion(&self) -> crate::Result<SecretString> {
        let cert_raw = read_file(&self.creds.certificate_file, "certificate").await?;
        let key_raw = if self.creds.private_key_file == self.creds.certificate_file {
            let path = self.creds.private_key_file.clone();
            tokio::task::spawn_blocking(move || read_secret_file_checked(&path, "graph sign-in"))
                .await
                .map_err(|e| {
                    StoreError::Io(std::io::Error::other(format!("graph sign-in: {e}")))
                })??
        } else {
            let path = self.creds.private_key_file.clone();
            tokio::task::spawn_blocking(move || read_secret_file_checked(&path, "graph sign-in"))
                .await
                .map_err(|e| {
                    StoreError::Io(std::io::Error::other(format!("graph sign-in: {e}")))
                })??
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
