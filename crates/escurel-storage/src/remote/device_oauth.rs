//! OAuth 2.0 Device Authorization Grant (RFC 8628) token provider for
//! personal / small-team cloud storage (OneDrive / Microsoft Graph and Google
//! Drive).
//!
//! Tokens and client secrets are held in [`SecretString`] and are never
//! logged, printed in `Debug` output, or quoted in error messages. Persisted
//! tokens are written atomically to the caller-supplied device-local path with
//! Unix mode `0600`.

use std::fmt;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Deserializer, Serialize, Serializer};
use tokio::sync::Mutex;

use crate::{Result, SecretString, StoreError};

/// Microsoft Graph device authorization endpoint (`/common` supports both
/// personal Microsoft accounts and M365 accounts).
pub const MICROSOFT_DEVICE_AUTH_URL: &str =
    "https://login.microsoftonline.com/common/oauth2/v2.0/devicecode";
/// Microsoft Graph token endpoint.
pub const MICROSOFT_TOKEN_URL: &str = "https://login.microsoftonline.com/common/oauth2/v2.0/token";
/// Default Microsoft Graph scopes for personal / small-team OneDrive sync.
pub const MICROSOFT_SCOPES: &[&str] = &["Files.ReadWrite", "offline_access", "User.Read"];

/// Google OAuth 2.0 device authorization endpoint.
pub const GOOGLE_DEVICE_AUTH_URL: &str = "https://oauth2.googleapis.com/device/code";
/// Google OAuth 2.0 token endpoint.
pub const GOOGLE_TOKEN_URL: &str = "https://oauth2.googleapis.com/token";
/// Default Google Drive scope for personal My Drive file access.
pub const GOOGLE_DRIVE_SCOPE: &str = "https://www.googleapis.com/auth/drive.file";

/// Maximum OAuth JSON response size (1 MiB).
const MAX_OAUTH_RESPONSE_BYTES: usize = 1024 * 1024;

static TMP_COUNTER: AtomicU64 = AtomicU64::new(0);

/// Configuration for [`DeviceOAuthTokenProvider`].
#[derive(Clone)]
pub struct DeviceOAuthConfig {
    pub device_authorization_url: String,
    pub token_url: String,
    pub client_id: String,
    pub client_secret: Option<SecretString>,
    pub scopes: Vec<String>,
    /// Strictly device-local path where the token JSON is stored (mode 0600 on Unix).
    pub token_path: PathBuf,
    pub request_timeout: Duration,
    pub connect_timeout: Duration,
    pub refresh_leeway: Duration,
    pub slow_down_increment: Duration,
}

impl fmt::Debug for DeviceOAuthConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeviceOAuthConfig")
            .field("device_authorization_url", &self.device_authorization_url)
            .field("token_url", &self.token_url)
            .field("client_id", &self.client_id)
            .field(
                "client_secret",
                &self.client_secret.as_ref().map(|_| "<redacted>"),
            )
            .field("scopes", &self.scopes)
            .field("token_path", &self.token_path)
            .finish_non_exhaustive()
    }
}

impl DeviceOAuthConfig {
    /// Build a custom device OAuth configuration.
    #[must_use]
    pub fn new(
        device_authorization_url: impl Into<String>,
        token_url: impl Into<String>,
        client_id: impl Into<String>,
        scopes: Vec<String>,
        token_path: impl Into<PathBuf>,
    ) -> Self {
        Self {
            device_authorization_url: device_authorization_url.into(),
            token_url: token_url.into(),
            client_id: client_id.into(),
            client_secret: None,
            scopes,
            token_path: token_path.into(),
            request_timeout: Duration::from_secs(30),
            connect_timeout: Duration::from_secs(10),
            refresh_leeway: Duration::from_secs(30),
            slow_down_increment: Duration::from_secs(5),
        }
    }

    /// Preset for Microsoft Graph / OneDrive (`/common/oauth2/v2.0/...`).
    #[must_use]
    pub fn microsoft_graph(client_id: impl Into<String>, token_path: impl Into<PathBuf>) -> Self {
        Self::new(
            MICROSOFT_DEVICE_AUTH_URL,
            MICROSOFT_TOKEN_URL,
            client_id,
            MICROSOFT_SCOPES.iter().map(|s| (*s).to_owned()).collect(),
            token_path,
        )
    }

    /// Preset for Google Drive (`oauth2.googleapis.com/device/code` + `drive.file`).
    #[must_use]
    pub fn google_drive(client_id: impl Into<String>, token_path: impl Into<PathBuf>) -> Self {
        Self::new(
            GOOGLE_DEVICE_AUTH_URL,
            GOOGLE_TOKEN_URL,
            client_id,
            vec![GOOGLE_DRIVE_SCOPE.to_owned()],
            token_path,
        )
    }
}

/// Response from the device authorization endpoint (RFC 8628 §3.2).
#[derive(Clone, PartialEq, Eq, Deserialize)]
pub struct DeviceCodeResponse {
    pub user_code: String,
    #[serde(alias = "verification_url")]
    pub verification_uri: String,
    #[serde(default)]
    pub verification_uri_complete: Option<String>,
    pub device_code: String,
    #[serde(rename = "interval", default = "default_interval_secs")]
    pub interval_secs: u64,
    #[serde(rename = "expires_in")]
    pub expires_in_secs: u64,
    #[serde(default)]
    pub message: Option<String>,
}

const fn default_interval_secs() -> u64 {
    5
}

impl fmt::Debug for DeviceCodeResponse {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeviceCodeResponse")
            .field("user_code", &self.user_code)
            .field("verification_uri", &self.verification_uri)
            .field("device_code", &"<redacted>")
            .field("interval_secs", &self.interval_secs)
            .field("expires_in_secs", &self.expires_in_secs)
            .finish_non_exhaustive()
    }
}

mod secret_serde {
    use super::*;

    pub fn serialize<S: Serializer>(
        val: &SecretString,
        s: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        s.serialize_str(val.expose())
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> std::result::Result<SecretString, D::Error> {
        String::deserialize(d).map(SecretString::new)
    }
}

mod opt_secret_serde {
    use super::*;

    pub fn serialize<S: Serializer>(
        val: &Option<SecretString>,
        s: S,
    ) -> std::result::Result<S::Ok, S::Error> {
        match val {
            Some(v) => s.serialize_some(v.expose()),
            None => s.serialize_none(),
        }
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        d: D,
    ) -> std::result::Result<Option<SecretString>, D::Error> {
        Option::<String>::deserialize(d).map(|opt| opt.map(SecretString::new))
    }
}

/// Persisted OAuth token bundle stored strictly in a device-local path.
#[derive(Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct StoredToken {
    #[serde(with = "secret_serde")]
    pub access_token: SecretString,
    #[serde(default, with = "opt_secret_serde")]
    pub refresh_token: Option<SecretString>,
    pub expires_at_unix: u64,
    #[serde(default)]
    pub token_type: Option<String>,
    #[serde(default)]
    pub scope: Option<String>,
}

impl fmt::Debug for StoredToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StoredToken")
            .field("access_token", &self.access_token)
            .field(
                "refresh_token",
                &self.refresh_token.as_ref().map(|_| "<redacted>"),
            )
            .field("expires_at_unix", &self.expires_at_unix)
            .field("token_type", &self.token_type)
            .field("scope", &self.scope)
            .finish()
    }
}

impl StoredToken {
    /// Whether this token is expired or within `leeway` of expiry.
    #[must_use]
    pub fn is_expired(&self, leeway: Duration) -> bool {
        self.is_expired_at(now_unix(), leeway)
    }

    /// Whether this token is expired at `now_unix` within `leeway`.
    #[must_use]
    pub const fn is_expired_at(&self, now_unix: u64, leeway: Duration) -> bool {
        now_unix.saturating_add(leeway.as_secs()) >= self.expires_at_unix
    }
}

#[derive(Deserialize)]
struct TokenReply {
    access_token: Option<String>,
    #[serde(default)]
    refresh_token: Option<String>,
    #[serde(default)]
    expires_in: Option<u64>,
    #[serde(default)]
    token_type: Option<String>,
    #[serde(default)]
    scope: Option<String>,
}

#[derive(Default, Deserialize)]
struct OAuthErrorBody {
    #[serde(default)]
    error: Option<String>,
    #[serde(default)]
    error_description: Option<String>,
}

impl OAuthErrorBody {
    fn detail(&self) -> String {
        let code = self
            .error
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or("unknown_error");
        match self
            .error_description
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            Some(desc) => format!("{code}: {desc}"),
            None => code.to_owned(),
        }
    }
}

/// Shared in-memory cache for expiring bearer tokens (`drive::auth` and
/// `graph::auth`), refreshing safely ahead of expiry with single-flight locking.
#[derive(Default)]
pub(crate) struct TokenCache {
    slot: Mutex<Option<(SecretString, Instant)>>,
}

impl TokenCache {
    pub(crate) async fn get_or_fetch<F, Fut>(
        &self,
        refresh_margin: Duration,
        fetch: F,
    ) -> Result<SecretString>
    where
        F: FnOnce() -> Fut,
        Fut: std::future::Future<Output = Result<(SecretString, Duration)>>,
    {
        let mut slot = self.slot.lock().await;
        if let Some((token, refresh_at)) = slot.as_ref()
            && Instant::now() < *refresh_at
        {
            return Ok(token.clone());
        }
        let (token, lifetime) = fetch().await?;
        let refresh_in = lifetime.checked_sub(refresh_margin).unwrap_or(lifetime / 2);
        *slot = Some((token.clone(), Instant::now() + refresh_in));
        Ok(token)
    }

    pub(crate) async fn invalidate(&self) {
        *self.slot.lock().await = None;
    }
}

/// Open `path` once, verify via `fstat`/handle metadata that it is a regular
/// file with Unix mode `0600` (no group/other bits), and read its bytes from the
/// same open handle (no metadata-vs-open TOCTOU).
pub(crate) fn read_secret_file_checked(path: &Path, label: &str) -> Result<Vec<u8>> {
    use std::io::Read as _;
    let mut file = std::fs::OpenOptions::new()
        .read(true)
        .open(path)
        .map_err(|e| {
            StoreError::Io(std::io::Error::new(
                e.kind(),
                format!("{label}: cannot read file {}: {}", path.display(), e.kind()),
            ))
        })?;
    let meta = file.metadata().map_err(|e| {
        StoreError::Io(std::io::Error::new(
            e.kind(),
            format!("{label}: cannot stat file {}: {}", path.display(), e.kind()),
        ))
    })?;
    if !meta.is_file() {
        return Err(StoreError::Io(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("{label}: {} is not a regular file", path.display()),
        )));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if meta.permissions().mode() & 0o077 != 0 {
            return Err(StoreError::Io(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!(
                    "the secret file {} can be read by other users; give it mode 600",
                    path.display()
                ),
            )));
        }
    }
    let mut raw = Vec::new();
    file.read_to_end(&mut raw).map_err(|e| {
        StoreError::Io(std::io::Error::new(
            e.kind(),
            format!("{label}: cannot read file {}: {}", path.display(), e.kind()),
        ))
    })?;
    Ok(raw)
}

#[derive(Default)]
struct ProviderState {
    cached: Option<StoredToken>,
    force_refresh: bool,
}

/// Token provider for RFC 8628 Device Authorization Grant with atomic local
/// persistence and automatic refresh.
pub struct DeviceOAuthTokenProvider {
    config: DeviceOAuthConfig,
    http: reqwest::Client,
    state: Mutex<ProviderState>,
}

impl fmt::Debug for DeviceOAuthTokenProvider {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("DeviceOAuthTokenProvider")
            .field("config", &self.config)
            .finish_non_exhaustive()
    }
}

fn now_unix() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn invalid_input(msg: impl Into<String>) -> StoreError {
    StoreError::Io(std::io::Error::new(
        std::io::ErrorKind::InvalidInput,
        msg.into(),
    ))
}

fn format_body_read_error(err: escurel_net::BodyReadError) -> String {
    match err {
        escurel_net::BodyReadError::Transport(e) => e.without_url().to_string(),
        other => other.to_string(),
    }
}

impl DeviceOAuthTokenProvider {
    /// Construct a provider for `config`. Validates endpoint URLs and builds
    /// the HTTP client without reading or modifying `token_path` yet.
    pub fn new(config: DeviceOAuthConfig) -> Result<Self> {
        if config.client_id.trim().is_empty() {
            return Err(invalid_input("device oauth: client_id must not be empty"));
        }
        if config.token_path.as_os_str().is_empty() {
            return Err(invalid_input("device oauth: token_path must not be empty"));
        }
        super::secure_url(&config.device_authorization_url)
            .map_err(|why| invalid_input(format!("device oauth authorization URL: {why}")))?;
        super::secure_url(&config.token_url)
            .map_err(|why| invalid_input(format!("device oauth token URL: {why}")))?;
        let opts = escurel_net::OutboundClientOptions::from_effective_config(None)
            .map_err(|e| {
                StoreError::Io(std::io::Error::other(format!(
                    "device oauth proxy config: {e}"
                )))
            })?
            .with_timeout(Some(config.request_timeout))
            .with_connect_timeout(config.connect_timeout);
        let http =
            escurel_net::build_outbound_client(Some(&config.token_url), opts).map_err(|e| {
                StoreError::Io(std::io::Error::other(format!(
                    "device oauth HTTP client: {e}"
                )))
            })?;
        Ok(Self {
            config,
            http,
            state: Mutex::new(ProviderState::default()),
        })
    }

    #[must_use]
    pub fn config(&self) -> &DeviceOAuthConfig {
        &self.config
    }

    #[must_use]
    pub fn token_path(&self) -> &Path {
        &self.config.token_path
    }

    /// Initiate the RFC 8628 device authorization flow by posting to the
    /// configured device authorization endpoint.
    pub async fn start_device_flow(&self) -> Result<DeviceCodeResponse> {
        let scope_str = self.config.scopes.join(" ");
        let mut form: Vec<(&str, &str)> = vec![("client_id", self.config.client_id.trim())];
        if !scope_str.trim().is_empty() {
            form.push(("scope", scope_str.trim()));
        }
        let resp = self
            .http
            .post(&self.config.device_authorization_url)
            .form(&form)
            .send()
            .await
            .map_err(|e| {
                StoreError::Unavailable(format!(
                    "device oauth authorization request failed ({})",
                    e.without_url()
                ))
            })?;
        let status = resp.status();
        let body = escurel_net::read_body_limited(resp, MAX_OAUTH_RESPONSE_BYTES)
            .await
            .map_err(|e| {
                StoreError::Unavailable(format!(
                    "device oauth authorization reply invalid ({})",
                    format_body_read_error(e)
                ))
            })?;
        if !status.is_success() {
            let err_body: OAuthErrorBody = serde_json::from_slice(&body).unwrap_or_default();
            let detail = err_body.detail();
            if status.as_u16() == 429 || status.is_server_error() {
                return Err(StoreError::Unavailable(format!(
                    "device oauth authorization endpoint answered {status} ({detail})"
                )));
            }
            return Err(StoreError::Io(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                format!("device oauth authorization refused ({status} {detail})"),
            )));
        }
        let parsed: DeviceCodeResponse = serde_json::from_slice(&body).map_err(|e| {
            StoreError::Unavailable(format!(
                "device oauth authorization reply could not be parsed: {e}"
            ))
        })?;
        if parsed.device_code.is_empty()
            || parsed.user_code.is_empty()
            || parsed.verification_uri.is_empty()
        {
            return Err(StoreError::Unavailable(
                "device oauth authorization reply omitted required fields".to_owned(),
            ));
        }
        Ok(parsed)
    }

    /// Poll the token endpoint per RFC 8628 §3.4–3.5 until a token is issued,
    /// the user denies access, or the device code expires.
    pub async fn poll_for_token(&self, flow: &DeviceCodeResponse) -> Result<StoredToken> {
        let deadline = Instant::now() + Duration::from_secs(flow.expires_in_secs.max(1));
        let mut interval = Duration::from_secs(flow.interval_secs);

        loop {
            let mut form: Vec<(&str, &str)> = vec![
                ("grant_type", "urn:ietf:params:oauth:grant-type:device_code"),
                ("device_code", flow.device_code.as_str()),
                ("client_id", self.config.client_id.trim()),
            ];
            if let Some(secret) = &self.config.client_secret {
                form.push(("client_secret", secret.expose()));
            }

            let resp = self
                .http
                .post(&self.config.token_url)
                .form(&form)
                .send()
                .await
                .map_err(|e| {
                    StoreError::Unavailable(format!(
                        "device oauth token poll failed ({})",
                        e.without_url()
                    ))
                })?;
            let status = resp.status();
            let body = escurel_net::read_body_limited(resp, MAX_OAUTH_RESPONSE_BYTES)
                .await
                .map_err(|e| {
                    StoreError::Unavailable(format!(
                        "device oauth token reply invalid ({})",
                        format_body_read_error(e)
                    ))
                })?;

            if status.is_success() {
                let reply: TokenReply = serde_json::from_slice(&body).map_err(|e| {
                    StoreError::Unavailable(format!("device oauth token reply unreadable: {e}"))
                })?;
                let access = reply
                    .access_token
                    .filter(|t| !t.is_empty())
                    .ok_or_else(|| {
                        StoreError::Unavailable(
                            "device oauth token reply omitted access_token".to_owned(),
                        )
                    })?;
                let stored = StoredToken {
                    access_token: SecretString::new(access),
                    refresh_token: reply
                        .refresh_token
                        .filter(|t| !t.is_empty())
                        .map(SecretString::new),
                    expires_at_unix: now_unix().saturating_add(reply.expires_in.unwrap_or(3600)),
                    token_type: reply.token_type,
                    scope: reply.scope,
                };
                self.persist_token(&stored).await?;
                let mut state = self.state.lock().await;
                state.cached = Some(stored.clone());
                state.force_refresh = false;
                return Ok(stored);
            }

            let err_body: OAuthErrorBody = serde_json::from_slice(&body).unwrap_or_default();
            let code = err_body.error.as_deref().unwrap_or("unknown_error");
            let detail = err_body.detail();
            match code {
                "authorization_pending" => {}
                "slow_down" => {
                    interval = interval.saturating_add(self.config.slow_down_increment);
                }
                "expired_token" => {
                    return Err(StoreError::Io(std::io::Error::new(
                        std::io::ErrorKind::TimedOut,
                        format!("device oauth: {detail}"),
                    )));
                }
                "access_denied" => {
                    return Err(StoreError::Io(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        format!("device oauth: {detail}"),
                    )));
                }
                _ if status.as_u16() == 429 || status.is_server_error() => {
                    return Err(StoreError::Unavailable(format!(
                        "device oauth token endpoint answered {status} ({detail})"
                    )));
                }
                _ => {
                    return Err(StoreError::Io(std::io::Error::new(
                        std::io::ErrorKind::PermissionDenied,
                        format!("device oauth token poll refused ({status} {detail})"),
                    )));
                }
            }

            if Instant::now()
                .checked_add(interval)
                .is_none_or(|next| next >= deadline)
            {
                return Err(StoreError::Io(std::io::Error::new(
                    std::io::ErrorKind::TimedOut,
                    "device oauth: expired_token before authorization completed",
                )));
            }
            if !interval.is_zero() {
                tokio::time::sleep(interval).await;
            }
        }
    }

    /// Return a valid access token from memory/disk cache, automatically
    /// refreshing via `refresh_token` if expired or invalidated and persisting
    /// any rotated refresh token atomically with mode `0600`.
    pub async fn access_token(&self) -> Result<SecretString> {
        let mut state = self.state.lock().await;
        if state.cached.is_none() {
            let loaded = self.load_token().await?;
            state.cached = Some(loaded);
        }

        let current = state.cached.as_ref().expect("token loaded");
        if !state.force_refresh && !current.is_expired(self.config.refresh_leeway) {
            return Ok(current.access_token.clone());
        }

        let refresh_tok = current.refresh_token.as_ref().ok_or_else(|| {
            StoreError::Io(std::io::Error::new(
                std::io::ErrorKind::PermissionDenied,
                "device oauth: access token expired and no refresh token is available",
            ))
        })?;

        let refreshed = self.refresh_with(current, refresh_tok).await?;
        self.persist_token(&refreshed).await?;
        let access = refreshed.access_token.clone();
        state.cached = Some(refreshed);
        state.force_refresh = false;
        Ok(access)
    }

    /// Force the next [`Self::access_token`] call to refresh via the stored
    /// `refresh_token` (used after an upstream `401 Unauthorized`).
    pub async fn invalidate(&self) {
        let mut state = self.state.lock().await;
        state.force_refresh = true;
    }

    async fn refresh_with(
        &self,
        previous: &StoredToken,
        refresh_token: &SecretString,
    ) -> Result<StoredToken> {
        let mut form: Vec<(&str, &str)> = vec![
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh_token.expose()),
            ("client_id", self.config.client_id.trim()),
        ];
        if let Some(secret) = &self.config.client_secret {
            form.push(("client_secret", secret.expose()));
        }

        let resp = self
            .http
            .post(&self.config.token_url)
            .form(&form)
            .send()
            .await
            .map_err(|e| {
                StoreError::Unavailable(format!(
                    "device oauth token refresh failed ({})",
                    e.without_url()
                ))
            })?;
        let status = resp.status();
        let body = escurel_net::read_body_limited(resp, MAX_OAUTH_RESPONSE_BYTES)
            .await
            .map_err(|e| {
                StoreError::Unavailable(format!(
                    "device oauth token refresh reply invalid ({})",
                    format_body_read_error(e)
                ))
            })?;

        if status.is_success() {
            let reply: TokenReply = serde_json::from_slice(&body).map_err(|e| {
                StoreError::Unavailable(format!("device oauth refresh reply unreadable: {e}"))
            })?;
            let access = reply
                .access_token
                .filter(|t| !t.is_empty())
                .ok_or_else(|| {
                    StoreError::Unavailable(
                        "device oauth refresh reply omitted access_token".to_owned(),
                    )
                })?;
            let rotated_refresh = reply
                .refresh_token
                .filter(|t| !t.is_empty())
                .map(SecretString::new)
                .or_else(|| previous.refresh_token.clone());
            return Ok(StoredToken {
                access_token: SecretString::new(access),
                refresh_token: rotated_refresh,
                expires_at_unix: now_unix().saturating_add(reply.expires_in.unwrap_or(3600)),
                token_type: reply.token_type.or_else(|| previous.token_type.clone()),
                scope: reply.scope.or_else(|| previous.scope.clone()),
            });
        }

        let err_body: OAuthErrorBody = serde_json::from_slice(&body).unwrap_or_default();
        let detail = err_body.detail();
        if status.as_u16() == 429 || status.is_server_error() {
            return Err(StoreError::Unavailable(format!(
                "device oauth token refresh answered {status} ({detail})"
            )));
        }
        Err(StoreError::Io(std::io::Error::new(
            std::io::ErrorKind::PermissionDenied,
            format!("device oauth token refresh refused ({status} {detail})"),
        )))
    }

    async fn load_token(&self) -> Result<StoredToken> {
        let path = self.config.token_path.clone();
        let raw =
            tokio::task::spawn_blocking(move || read_secret_file_checked(&path, "device oauth"))
                .await
                .map_err(|e| {
                    StoreError::Io(std::io::Error::other(format!("device oauth: {e}")))
                })??;
        serde_json::from_slice::<StoredToken>(&raw).map_err(|_| {
            StoreError::Io(std::io::Error::new(
                std::io::ErrorKind::InvalidData,
                format!(
                    "device oauth: token file {} is not valid token JSON",
                    self.config.token_path.display()
                ),
            ))
        })
    }

    async fn persist_token(&self, token: &StoredToken) -> Result<()> {
        let path = self.config.token_path.clone();
        let bytes = serde_json::to_vec_pretty(token).map_err(|e| {
            StoreError::Io(std::io::Error::other(format!(
                "device oauth: serialize token failed: {e}"
            )))
        })?;
        tokio::task::spawn_blocking(move || write_secret_file_atomic(&path, &bytes))
            .await
            .map_err(|e| StoreError::Io(std::io::Error::other(format!("device oauth: {e}"))))?
    }
}

fn create_dir_0700(dir: &Path) -> std::io::Result<()> {
    if dir.as_os_str().is_empty() || dir == Path::new(".") {
        return Ok(());
    }
    if dir.is_dir() {
        return Ok(());
    }
    if let Some(parent) = dir.parent() {
        create_dir_0700(parent)?;
    }
    #[cfg_attr(not(unix), allow(unused_mut))]
    let mut builder = std::fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        builder.mode(0o700);
    }
    match builder.create(dir) {
        Ok(()) => {
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700))?;
            }
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists && dir.is_dir() => Ok(()),
        Err(e) => Err(e),
    }
}

fn write_secret_file_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    create_dir_0700(parent)?;

    let pid = std::process::id();
    let (mut file, tmp_path) = loop {
        let n = TMP_COUNTER.fetch_add(1, Ordering::Relaxed);
        let name = format!(".oauth-token.tmp.{pid}.{n}");
        let candidate = parent.join(name);
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        match opts.open(&candidate) {
            Ok(f) => break (f, candidate),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(StoreError::Io(e)),
        }
    };

    let write_res = (|| -> std::io::Result<()> {
        file.write_all(bytes)?;
        file.sync_all()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&tmp_path, std::fs::Permissions::from_mode(0o600))?;
        }
        drop(file);
        std::fs::rename(&tmp_path, path)?;
        Ok(())
    })();

    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(StoreError::Io(e));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    use super::*;

    #[tokio::test]
    async fn device_oauth_refuses_302_redirect_and_oversized_response() {
        let spy = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let spy_addr = spy.local_addr().unwrap();
        let spy_hits = Arc::new(AtomicUsize::new(0));
        let spy_hits_task = Arc::clone(&spy_hits);
        let spy_handle = tokio::spawn(async move {
            if let Ok((mut sock, _)) = spy.accept().await {
                spy_hits_task.fetch_add(1, Ordering::SeqCst);
                let mut buf = [0u8; 2048];
                let _ = sock.read(&mut buf).await;
                let _ = sock
                    .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n{}")
                    .await;
            }
        });

        let primary = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let primary_addr = primary.local_addr().unwrap();
        let primary_handle = tokio::spawn(async move {
            // Request 1: 302 redirect on device authorization endpoint.
            let (mut sock, _) = primary.accept().await.unwrap();
            let mut buf = [0u8; 4096];
            let _ = sock.read(&mut buf).await;
            let resp = format!(
                "HTTP/1.1 302 Found\r\nLocation: http://{spy_addr}/steal\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
            );
            let _ = sock.write_all(resp.as_bytes()).await;

            // Request 2: oversized Content-Length (> 1 MiB) on device authorization endpoint.
            let (mut sock2, _) = primary.accept().await.unwrap();
            let _ = sock2.read(&mut buf).await;
            let _ = sock2
                .write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2097152\r\n\r\n")
                .await;
            tokio::time::sleep(Duration::from_millis(300)).await;
        });

        let dir = tempfile::TempDir::new().unwrap();
        let cfg = DeviceOAuthConfig::new(
            format!("http://{primary_addr}/devicecode"),
            format!("http://{primary_addr}/token"),
            "client-id-test",
            vec!["Files.ReadWrite".to_owned()],
            dir.path().join("token.json"),
        );
        let provider = DeviceOAuthTokenProvider::new(cfg).unwrap();

        let err_redir = provider
            .start_device_flow()
            .await
            .expect_err("302 redirect must be rejected");
        assert!(
            err_redir.to_string().contains("302"),
            "expected 302 refusal, got: {err_redir}"
        );

        let err_big = provider
            .start_device_flow()
            .await
            .expect_err("oversized OAuth reply must be rejected");
        assert!(
            err_big.to_string().contains("exceeded limit"),
            "expected size-cap error, got: {err_big}"
        );

        primary_handle.abort();
        tokio::time::sleep(Duration::from_millis(50)).await;
        spy_handle.abort();
        assert_eq!(
            spy_hits.load(Ordering::SeqCst),
            0,
            "spy server must receive 0 hits on 302 redirect"
        );
    }
}
