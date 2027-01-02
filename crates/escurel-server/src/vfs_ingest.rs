//! Unified DuckDB VFS-backed artifact and document ingestion.
//!
//! Fetches raw bytes from local files (`file://`), HTTP/HTTPS endpoints (via
//! [`crate::egress::Egress`]), and DuckDB virtual filesystems (`s3://`, `gs://`,
//! `r2://`, `hf://`, `az://`, `gdrive://`, `sharepoint://`, `onedrive://`, and
//! operator-configured custom extensions).
//!
//! Security invariants:
//! - Empty, over-long (> 4096 chars), or control-character URIs are refused.
//! - `file://` paths are percent-decoded, canonicalized, and required to stay
//!   inside an operator-configured `allowed_file_dirs` directory (fail-closed
//!   when empty; symlink escapes are rejected).
//! - `http://` / `https://` fetches go through [`crate::egress::Egress`] for
//!   DNS pinning, SSRF blocking, no-redirect enforcement, rate limiting, and
//!   bounded streaming up to `max_bytes`.
//! - Cloud/custom DuckDB VFS URIs require either a clean-boundary prefix match
//!   in `allowed_prefixes` or `allow_cloud_vfs_in_local_mode`.
//! - DuckDB queries bind the URI via `read_blob(?)` — URIs are never spliced
//!   into SQL. Extension/secret prelude statements escape single quotes, reject
//!   control characters, and scrub all secrets from errors before returning.
#![forbid(unsafe_code)]

use std::fmt;
use std::path::PathBuf;

use axum::http::StatusCode;
use duckdb::Connection;
use escurel_storage::{SecretString, SharepointCredentials};
use serde::{Deserialize, Serialize};

use crate::egress::{Egress, EgressError};

/// Maximum accepted URI length in characters.
pub const MAX_URI_CHARS: usize = 4096;

/// DuckDB community extension repository keyword (must remain unquoted in SQL).
const COMMUNITY_REPO: &str = "community";

/// Operator-configured custom DuckDB VFS extension binding a URI scheme to an extension.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize, Serialize)]
pub struct VfsExtensionSpec {
    pub scheme: String,
    pub extension: String,
    #[serde(default)]
    pub repo: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
}

/// Configuration controlling which URIs may be fetched and how DuckDB VFS
/// extensions and credentials are loaded.
#[derive(Clone)]
pub struct VfsIngestConfig {
    pub allowed_prefixes: Vec<String>,
    pub allowed_file_dirs: Vec<PathBuf>,
    pub allow_http_in_local_mode: bool,
    pub allow_cloud_vfs_in_local_mode: bool,
    pub allow_unsigned_extensions: bool,
    pub auto_install_extensions: bool,
    pub extension_repo: Option<String>,
    pub gdrive_extension_path: Option<String>,
    pub gdrive_drive_id: Option<String>,
    pub sharepoint_extension_path: Option<String>,
    pub sharepoint: Option<SharepointCredentials>,
    pub custom_extensions: Vec<VfsExtensionSpec>,
    pub onedrive_oauth_token_path: Option<PathBuf>,
    pub s3_endpoint: Option<String>,
    pub s3_region: Option<String>,
    pub s3_access_key_id: Option<String>,
    pub s3_secret_access_key: Option<SecretString>,
    pub s3_use_ssl: Option<bool>,
    pub s3_url_style: Option<String>,
}

impl Default for VfsIngestConfig {
    fn default() -> Self {
        Self {
            allowed_prefixes: Vec::new(),
            allowed_file_dirs: Vec::new(),
            allow_http_in_local_mode: false,
            allow_cloud_vfs_in_local_mode: false,
            allow_unsigned_extensions: false,
            auto_install_extensions: true,
            extension_repo: None,
            gdrive_extension_path: None,
            gdrive_drive_id: None,
            sharepoint_extension_path: None,
            sharepoint: None,
            custom_extensions: Vec::new(),
            onedrive_oauth_token_path: None,
            s3_endpoint: None,
            s3_region: None,
            s3_access_key_id: None,
            s3_secret_access_key: None,
            s3_use_ssl: None,
            s3_url_style: None,
        }
    }
}

impl fmt::Debug for VfsIngestConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let redacted_key_id = self.s3_access_key_id.as_ref().map(|_| "<redacted>");
        let redacted_secret = self.s3_secret_access_key.as_ref().map(|_| "<redacted>");
        f.debug_struct("VfsIngestConfig")
            .field("allowed_prefixes", &self.allowed_prefixes)
            .field("allowed_file_dirs", &self.allowed_file_dirs)
            .field("allow_http_in_local_mode", &self.allow_http_in_local_mode)
            .field(
                "allow_cloud_vfs_in_local_mode",
                &self.allow_cloud_vfs_in_local_mode,
            )
            .field("allow_unsigned_extensions", &self.allow_unsigned_extensions)
            .field("auto_install_extensions", &self.auto_install_extensions)
            .field("extension_repo", &self.extension_repo)
            .field("gdrive_extension_path", &self.gdrive_extension_path)
            .field("gdrive_drive_id", &self.gdrive_drive_id)
            .field("sharepoint_extension_path", &self.sharepoint_extension_path)
            .field("sharepoint", &self.sharepoint)
            .field("custom_extensions", &self.custom_extensions)
            .field("onedrive_oauth_token_path", &self.onedrive_oauth_token_path)
            .field("s3_endpoint", &self.s3_endpoint)
            .field("s3_region", &self.s3_region)
            .field("s3_access_key_id", &redacted_key_id)
            .field("s3_secret_access_key", &redacted_secret)
            .field("s3_use_ssl", &self.s3_use_ssl)
            .field("s3_url_style", &self.s3_url_style)
            .finish()
    }
}

/// Canonical scheme classification for URI dispatch.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum VfsScheme {
    File,
    Http,
    Https,
    S3,
    Gcs,
    R2,
    HuggingFace,
    Azure,
    Gdrive,
    Sharepoint,
    OneDrive,
    Custom(String),
}

impl VfsScheme {
    /// Parse and validate the scheme of a URI string.
    ///
    /// # Errors
    /// Returns `invalid_uri` when the URI is empty, too long, contains control
    /// characters, or lacks a valid `scheme://` prefix.
    pub fn parse(uri: &str) -> Result<Self, VfsIngestError> {
        validate_uri_basics(uri)?;
        let (raw_scheme, _) = uri
            .split_once("://")
            .ok_or_else(|| VfsIngestError::invalid_uri("URI must contain `scheme://`"))?;
        let lower = raw_scheme.to_ascii_lowercase();
        let mut chars = lower.chars();
        let first_ok = chars.next().is_some_and(|c| c.is_ascii_alphabetic());
        let rest_ok = chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'));
        if !first_ok || !rest_ok {
            return Err(VfsIngestError::invalid_uri("invalid URI scheme"));
        }
        Ok(match lower.as_str() {
            "file" => Self::File,
            "http" => Self::Http,
            "https" => Self::Https,
            "s3" | "s3a" | "s3n" => Self::S3,
            "gs" | "gcs" => Self::Gcs,
            "r2" => Self::R2,
            "hf" => Self::HuggingFace,
            "az" | "azure" | "abfs" | "abfss" => Self::Azure,
            "gdrive" => Self::Gdrive,
            "sharepoint" => Self::Sharepoint,
            "onedrive" => Self::OneDrive,
            _ => Self::Custom(lower),
        })
    }
}

/// Typed error returned by [`fetch_uri`] and [`build_vfs_prelude_sql`].
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{message}")]
pub struct VfsIngestError {
    pub status: StatusCode,
    pub code: &'static str,
    pub message: String,
}

impl VfsIngestError {
    pub fn invalid_uri(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_REQUEST,
            code: "invalid_uri",
            message: message.into(),
        }
    }

    pub fn uri_not_allowed(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::FORBIDDEN,
            code: "uri_not_allowed",
            message: message.into(),
        }
    }

    pub fn ssrf_blocked(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::FORBIDDEN,
            code: "ssrf_blocked",
            message: message.into(),
        }
    }

    pub fn payload_too_large(max_bytes: u64) -> Self {
        Self {
            status: StatusCode::PAYLOAD_TOO_LARGE,
            code: "payload_too_large",
            message: format!("fetched resource exceeds limit of {max_bytes} bytes"),
        }
    }

    pub fn extension_unavailable(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::NOT_IMPLEMENTED,
            code: "extension_unavailable",
            message: message.into(),
        }
    }

    pub fn fetch_failed(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::BAD_GATEWAY,
            code: "fetch_failed",
            message: message.into(),
        }
    }

    fn not_found(message: impl Into<String>) -> Self {
        Self {
            status: StatusCode::NOT_FOUND,
            code: "fetch_failed",
            message: message.into(),
        }
    }
}

/// Bytes retrieved from a URI plus an optional `Content-Type` header hint.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VfsFetched {
    pub bytes: Vec<u8>,
    pub content_type_hint: Option<String>,
}

/// Validate URI length, emptiness, and absence of control characters.
fn validate_uri_basics(uri: &str) -> Result<(), VfsIngestError> {
    if uri.trim().is_empty() {
        return Err(VfsIngestError::invalid_uri("URI must not be empty"));
    }
    if uri.chars().count() > MAX_URI_CHARS {
        return Err(VfsIngestError::invalid_uri(format!(
            "URI exceeds maximum length of {MAX_URI_CHARS} characters"
        )));
    }
    if uri.chars().any(char::is_control) {
        return Err(VfsIngestError::invalid_uri(
            "URI must not contain control characters",
        ));
    }
    Ok(())
}

/// Escape single quotes for a DuckDB SQL string literal.
fn escape_sql(raw: &str) -> String {
    raw.replace('\'', "''")
}

/// Validate that `val` contains no control characters and wrap it as a single-quoted SQL literal.
fn sql_literal(field: &str, val: &str) -> Result<String, VfsIngestError> {
    if val.chars().any(char::is_control) {
        return Err(VfsIngestError::invalid_uri(format!(
            "VFS config field `{field}` contains a control character"
        )));
    }
    Ok(format!("'{}'", escape_sql(val)))
}

/// Validate a DuckDB extension identifier so it cannot inject SQL syntax.
fn validate_extension_name<'a>(field: &str, name: &'a str) -> Result<&'a str, VfsIngestError> {
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return Err(VfsIngestError::invalid_uri(format!(
            "VFS extension name `{field}` must be ASCII alphanumeric/underscore"
        )));
    }
    Ok(name)
}

/// Scrub all secret values (raw and SQL-escaped) from error messages.
fn scrub_all_secrets(cfg: &VfsIngestConfig, text: &str) -> String {
    let mut out = text.to_owned();
    let scrub_secret = |buf: &mut String, secret: &SecretString| {
        if secret.is_empty() {
            return;
        }
        *buf = secret.scrub(buf);
        let escaped = escape_sql(secret.expose());
        if escaped != secret.expose() {
            *buf = buf.replace(&escaped, "<redacted>");
        }
    };
    if let Some(secret) = &cfg.s3_secret_access_key {
        scrub_secret(&mut out, secret);
    }
    if let Some(sp) = &cfg.sharepoint {
        scrub_secret(&mut out, &sp.client_secret);
    }
    out
}

/// Find a custom extension spec matching the given URI scheme (case-insensitive).
fn find_custom_extension<'a>(
    cfg: &'a VfsIngestConfig,
    scheme_name: &str,
) -> Option<&'a VfsExtensionSpec> {
    cfg.custom_extensions
        .iter()
        .find(|spec| spec.scheme.eq_ignore_ascii_case(scheme_name))
}

/// Build the `INSTALL` / `LOAD` SQL fragment for a DuckDB extension.
fn build_extension_load_sql(
    ext_name: &str,
    ext_path: Option<&str>,
    repo_override: Option<&str>,
    default_repo: Option<&str>,
    cfg: &VfsIngestConfig,
) -> Result<String, VfsIngestError> {
    let name = validate_extension_name("extension", ext_name)?;
    if let Some(path) = ext_path.map(str::trim).filter(|s| !s.is_empty()) {
        return Ok(format!("LOAD {};", sql_literal("extension_path", path)?));
    }
    let repo = repo_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .or_else(|| {
            cfg.extension_repo
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        })
        .or(default_repo);
    if cfg.auto_install_extensions {
        let install = match repo {
            Some(r) if r.eq_ignore_ascii_case(COMMUNITY_REPO) => {
                format!("INSTALL {name} FROM community;")
            }
            Some(r) => format!("INSTALL {name} FROM {};", sql_literal("extension_repo", r)?),
            None => format!("INSTALL {name};"),
        };
        Ok(format!("{install} LOAD {name};"))
    } else {
        Ok(format!("LOAD {name};"))
    }
}

/// Build the deterministic DuckDB SQL prelude (extension loading + `CREATE OR REPLACE SECRET`)
/// required to read a URI of `scheme`.
///
/// # Errors
/// Returns `invalid_uri` on control characters or malformed identifiers, or
/// `extension_unavailable` when a scheme requires configuration that is absent.
pub fn build_vfs_prelude_sql(
    scheme: &VfsScheme,
    cfg: &VfsIngestConfig,
) -> Result<String, VfsIngestError> {
    match scheme {
        VfsScheme::File | VfsScheme::Http | VfsScheme::Https => Ok(String::new()),
        VfsScheme::S3 => {
            let mut stmts = vec![build_extension_load_sql("httpfs", None, None, None, cfg)?];
            if cfg.s3_access_key_id.is_some()
                || cfg.s3_secret_access_key.is_some()
                || cfg.s3_endpoint.is_some()
                || cfg.s3_region.is_some()
                || cfg.s3_use_ssl.is_some()
                || cfg.s3_url_style.is_some()
            {
                let mut parts = vec!["TYPE s3".to_owned()];
                if let Some(key_id) = cfg.s3_access_key_id.as_deref().filter(|s| !s.is_empty()) {
                    parts.push(format!(
                        "KEY_ID {}",
                        sql_literal("s3_access_key_id", key_id)?
                    ));
                }
                if let Some(secret) = cfg.s3_secret_access_key.as_ref().filter(|s| !s.is_empty()) {
                    parts.push(format!(
                        "SECRET {}",
                        sql_literal("s3_secret_access_key", secret.expose())?
                    ));
                }
                if let Some(region) = cfg.s3_region.as_deref().filter(|s| !s.is_empty()) {
                    parts.push(format!("REGION {}", sql_literal("s3_region", region)?));
                }
                if let Some(endpoint) = cfg.s3_endpoint.as_deref().filter(|s| !s.is_empty()) {
                    parts.push(format!(
                        "ENDPOINT {}",
                        sql_literal("s3_endpoint", endpoint)?
                    ));
                }
                if let Some(use_ssl) = cfg.s3_use_ssl {
                    parts.push(format!("USE_SSL {use_ssl}"));
                }
                if let Some(style) = cfg.s3_url_style.as_deref().filter(|s| !s.is_empty()) {
                    parts.push(format!("URL_STYLE {}", sql_literal("s3_url_style", style)?));
                }
                stmts.push(format!(
                    "CREATE OR REPLACE SECRET escurel_vfs_s3 ({});",
                    parts.join(", ")
                ));
            }
            Ok(stmts.join(" "))
        }
        VfsScheme::R2 => {
            let mut stmts = vec![build_extension_load_sql("httpfs", None, None, None, cfg)?];
            if cfg.s3_access_key_id.is_some()
                || cfg.s3_secret_access_key.is_some()
                || cfg.s3_endpoint.is_some()
            {
                let secret_type = if cfg.s3_endpoint.as_deref().is_some_and(|s| !s.is_empty()) {
                    "s3"
                } else {
                    "r2"
                };
                let mut parts = vec![format!("TYPE {secret_type}")];
                if let Some(key_id) = cfg.s3_access_key_id.as_deref().filter(|s| !s.is_empty()) {
                    parts.push(format!(
                        "KEY_ID {}",
                        sql_literal("s3_access_key_id", key_id)?
                    ));
                }
                if let Some(secret) = cfg.s3_secret_access_key.as_ref().filter(|s| !s.is_empty()) {
                    parts.push(format!(
                        "SECRET {}",
                        sql_literal("s3_secret_access_key", secret.expose())?
                    ));
                }
                if let Some(region) = cfg.s3_region.as_deref().filter(|s| !s.is_empty()) {
                    parts.push(format!("REGION {}", sql_literal("s3_region", region)?));
                }
                if let Some(endpoint) = cfg.s3_endpoint.as_deref().filter(|s| !s.is_empty()) {
                    parts.push(format!(
                        "ENDPOINT {}",
                        sql_literal("s3_endpoint", endpoint)?
                    ));
                }
                if let Some(use_ssl) = cfg.s3_use_ssl {
                    parts.push(format!("USE_SSL {use_ssl}"));
                }
                if let Some(style) = cfg.s3_url_style.as_deref().filter(|s| !s.is_empty()) {
                    parts.push(format!("URL_STYLE {}", sql_literal("s3_url_style", style)?));
                }
                stmts.push(format!(
                    "CREATE OR REPLACE SECRET escurel_vfs_r2 ({});",
                    parts.join(", ")
                ));
            }
            Ok(stmts.join(" "))
        }
        VfsScheme::Gcs => {
            let mut stmts = vec![build_extension_load_sql("httpfs", None, None, None, cfg)?];
            if let (Some(key_id), Some(secret)) = (
                cfg.s3_access_key_id.as_deref().filter(|s| !s.is_empty()),
                cfg.s3_secret_access_key.as_ref().filter(|s| !s.is_empty()),
            ) {
                stmts.push(format!(
                    "CREATE OR REPLACE SECRET escurel_vfs_gcs (TYPE gcs, KEY_ID {}, SECRET {});",
                    sql_literal("s3_access_key_id", key_id)?,
                    sql_literal("s3_secret_access_key", secret.expose())?
                ));
            }
            Ok(stmts.join(" "))
        }
        VfsScheme::HuggingFace => build_extension_load_sql("httpfs", None, None, None, cfg),
        VfsScheme::Azure => build_extension_load_sql("azure", None, None, None, cfg),
        VfsScheme::Gdrive => {
            let custom = find_custom_extension(cfg, "gdrive");
            let load = if let Some(spec) = custom {
                build_extension_load_sql(
                    &spec.extension,
                    spec.path
                        .as_deref()
                        .or(cfg.gdrive_extension_path.as_deref()),
                    spec.repo.as_deref(),
                    Some(COMMUNITY_REPO),
                    cfg,
                )?
            } else {
                build_extension_load_sql(
                    "gdrive",
                    cfg.gdrive_extension_path.as_deref(),
                    None,
                    Some(COMMUNITY_REPO),
                    cfg,
                )?
            };
            let mut secret = String::from(
                "CREATE OR REPLACE SECRET escurel_vfs_gdrive (TYPE gdrive, PROVIDER credential_chain",
            );
            if let Some(drive_id) = cfg.gdrive_drive_id.as_deref().filter(|s| !s.is_empty()) {
                secret.push_str(&format!(
                    ", DRIVE_ID {}",
                    sql_literal("gdrive_drive_id", drive_id)?
                ));
            }
            secret.push_str(");");
            Ok(format!("{load} {secret}"))
        }
        VfsScheme::Sharepoint => build_sharepoint_prelude(cfg, "sharepoint"),
        VfsScheme::OneDrive => {
            if let Some(spec) = find_custom_extension(cfg, "onedrive") {
                return build_extension_load_sql(
                    &spec.extension,
                    spec.path.as_deref(),
                    spec.repo.as_deref(),
                    Some(COMMUNITY_REPO),
                    cfg,
                );
            }
            if cfg.sharepoint_extension_path.is_some() || cfg.sharepoint.is_some() {
                return build_sharepoint_prelude(cfg, "onedrive");
            }
            Err(VfsIngestError::extension_unavailable(
                "onedrive:// ingestion is not configured: set ESCUREL_INGEST_VFS_EXTENSIONS \
                 with an onedrive DuckDB extension, ESCUREL_INGEST_VFS_SHAREPOINT_EXTENSION_PATH \
                 with SharePoint credentials, or configure onedrive_oauth_token_path",
            ))
        }
        VfsScheme::Custom(raw_scheme) => {
            let Some(spec) = find_custom_extension(cfg, raw_scheme) else {
                return Err(VfsIngestError::extension_unavailable(format!(
                    "no DuckDB VFS extension registered for scheme `{raw_scheme}://`; \
                     configure it via ESCUREL_INGEST_VFS_EXTENSIONS"
                )));
            };
            build_extension_load_sql(
                &spec.extension,
                spec.path.as_deref(),
                spec.repo.as_deref(),
                Some(COMMUNITY_REPO),
                cfg,
            )
        }
    }
}

fn build_sharepoint_prelude(
    cfg: &VfsIngestConfig,
    scheme_name: &str,
) -> Result<String, VfsIngestError> {
    let custom = find_custom_extension(cfg, scheme_name);
    let load = if let Some(spec) = custom {
        build_extension_load_sql(
            &spec.extension,
            spec.path
                .as_deref()
                .or(cfg.sharepoint_extension_path.as_deref()),
            spec.repo.as_deref(),
            Some(COMMUNITY_REPO),
            cfg,
        )?
    } else {
        build_extension_load_sql(
            "sharepoint",
            cfg.sharepoint_extension_path.as_deref(),
            None,
            Some(COMMUNITY_REPO),
            cfg,
        )?
    };
    let Some(creds) = &cfg.sharepoint else {
        return Ok(load);
    };
    creds
        .validate()
        .map_err(|e| VfsIngestError::invalid_uri(scrub_all_secrets(cfg, &e.to_string())))?;
    let mut parts = vec![
        "TYPE sharepoint".to_owned(),
        "PROVIDER client_credentials".to_owned(),
        format!("TENANT_ID {}", sql_literal("tenant_id", &creds.tenant_id)?),
        format!("CLIENT_ID {}", sql_literal("client_id", &creds.client_id)?),
        format!(
            "CLIENT_SECRET {}",
            sql_literal("client_secret", creds.client_secret.expose())?
        ),
    ];
    if let Some(drive_id) = &creds.drive_id {
        parts.push(format!("DRIVE_ID {}", sql_literal("drive_id", drive_id)?));
    }
    if let Some(site_id) = &creds.site_id {
        parts.push(format!("SITE_ID {}", sql_literal("site_id", site_id)?));
    }
    if let Some(scope) = &creds.graph_scope {
        parts.push(format!(
            "GRAPH_SCOPE {}",
            sql_literal("graph_scope", scope)?
        ));
    }
    Ok(format!(
        "{load} CREATE OR REPLACE SECRET escurel_vfs_sharepoint ({});",
        parts.join(", ")
    ))
}

/// Check whether `uri` matches any configured allowlist prefix on a clean path boundary.
pub fn matches_allowed_prefix(uri: &str, prefixes: &[String]) -> bool {
    let Some((scheme, rest)) = uri.split_once("://") else {
        return false;
    };
    // Reject traversal or encoded separator smuggling in path checks.
    let path_part = rest.split(['?', '#']).next().unwrap_or("");
    let path_lower = path_part.to_ascii_lowercase();
    if path_lower.contains("%2f") || path_lower.contains("%5c") {
        return false;
    }
    let Ok(decoded) = percent_decode_path(path_part) else {
        return false;
    };
    if decoded.contains('\\') || decoded.split('/').any(|seg| seg == "..") {
        return false;
    }
    prefixes.iter().any(|prefix| {
        let prefix = prefix.trim();
        let Some((p_scheme, p_rest)) = prefix.split_once("://") else {
            return false;
        };
        if !scheme.eq_ignore_ascii_case(p_scheme) {
            return false;
        }
        if p_rest.ends_with('/') {
            rest.starts_with(p_rest)
        } else if let Some(tail) = rest.strip_prefix(p_rest) {
            tail.is_empty() || tail.starts_with(['/', '?', '#'])
        } else {
            false
        }
    })
}

/// Fetch raw bytes from `uri` according to `cfg` and `egress`, enforcing `max_bytes`.
///
/// # Errors
/// Returns a typed [`VfsIngestError`] whose message never exposes secrets or URL queries.
pub async fn fetch_uri(
    cfg: &VfsIngestConfig,
    egress: &Egress,
    uri: &str,
    max_bytes: u64,
) -> Result<VfsFetched, VfsIngestError> {
    let scheme = VfsScheme::parse(uri)?;
    match scheme {
        VfsScheme::File => fetch_file(cfg, uri, max_bytes).await,
        VfsScheme::Http | VfsScheme::Https => fetch_http(cfg, egress, uri, max_bytes).await,
        VfsScheme::OneDrive => fetch_onedrive(cfg, egress, uri, max_bytes).await,
        other => fetch_duckdb_vfs(cfg, other, uri, max_bytes).await,
    }
}

/// Percent-decode a UTF-8 path string, rejecting malformed escapes and control characters.
fn percent_decode_path(raw: &str) -> Result<String, VfsIngestError> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err(VfsIngestError::invalid_uri(
                    "invalid percent-encoding in file URI",
                ));
            }
            let hi = from_hex(bytes[i + 1]).ok_or_else(|| {
                VfsIngestError::invalid_uri("invalid percent-encoding in file URI")
            })?;
            let lo = from_hex(bytes[i + 2]).ok_or_else(|| {
                VfsIngestError::invalid_uri("invalid percent-encoding in file URI")
            })?;
            let val = (hi << 4) | lo;
            if val < 0x20 || val == 0x7f {
                return Err(VfsIngestError::invalid_uri(
                    "decoded file URI path contains a control character",
                ));
            }
            out.push(val);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let decoded = String::from_utf8(out)
        .map_err(|_| VfsIngestError::invalid_uri("file URI path is not valid UTF-8"))?;
    if decoded.chars().any(char::is_control) {
        return Err(VfsIngestError::invalid_uri(
            "decoded file URI path contains a control character",
        ));
    }
    Ok(decoded)
}

fn from_hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Resolve and validate a `file://` URI against `allowed_file_dirs`.
async fn resolve_allowed_file_path(
    cfg: &VfsIngestConfig,
    uri: &str,
) -> Result<PathBuf, VfsIngestError> {
    let (_, rest) = uri
        .split_once("://")
        .ok_or_else(|| VfsIngestError::invalid_uri("invalid file:// URI"))?;
    if rest.contains(['?', '#']) {
        return Err(VfsIngestError::invalid_uri(
            "file:// URI must not contain query or fragment components",
        ));
    }
    let raw_path = if let Some(stripped) = rest.strip_prefix("localhost/") {
        format!("/{stripped}")
    } else if rest.starts_with('/') {
        rest.to_owned()
    } else {
        return Err(VfsIngestError::invalid_uri(
            "file:// URI must use an empty or localhost authority with an absolute path",
        ));
    };
    let decoded = percent_decode_path(&raw_path)?;
    if cfg.allowed_file_dirs.is_empty() {
        return Err(VfsIngestError::uri_not_allowed(
            "file:// ingestion is disabled (allowed_file_dirs is empty)",
        ));
    }
    #[cfg(windows)]
    let candidate = {
        let trimmed = decoded.strip_prefix('/').unwrap_or(&decoded);
        PathBuf::from(trimmed)
    };
    #[cfg(not(windows))]
    let candidate = PathBuf::from(&decoded);

    let mut allowed_canon = Vec::with_capacity(cfg.allowed_file_dirs.len());
    for dir in &cfg.allowed_file_dirs {
        if let Ok(canon) = tokio::fs::canonicalize(dir).await {
            allowed_canon.push(canon);
        }
    }
    if allowed_canon.is_empty() {
        return Err(VfsIngestError::uri_not_allowed(
            "file:// ingestion is disabled (no allowed_file_dirs entry exists)",
        ));
    }
    let target_canon = tokio::fs::canonicalize(&candidate).await.map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            VfsIngestError::not_found("file not found")
        } else {
            VfsIngestError::fetch_failed(format!("cannot access file: {e}"))
        }
    })?;
    if !allowed_canon
        .iter()
        .any(|dir| target_canon.starts_with(dir))
    {
        return Err(VfsIngestError::uri_not_allowed(
            "file:// path is outside allowed_file_dirs",
        ));
    }
    Ok(target_canon)
}

async fn fetch_file(
    cfg: &VfsIngestConfig,
    uri: &str,
    max_bytes: u64,
) -> Result<VfsFetched, VfsIngestError> {
    let target = resolve_allowed_file_path(cfg, uri).await?;
    let meta = tokio::fs::metadata(&target).await.map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            VfsIngestError::not_found("file not found")
        } else {
            VfsIngestError::fetch_failed(format!("cannot stat file: {e}"))
        }
    })?;
    if !meta.is_file() {
        return Err(VfsIngestError::invalid_uri(
            "file:// URI must point to a regular file",
        ));
    }
    if meta.len() > max_bytes {
        return Err(VfsIngestError::payload_too_large(max_bytes));
    }
    let path_str = target
        .to_str()
        .ok_or_else(|| VfsIngestError::invalid_uri("file path is not valid UTF-8"))?
        .to_owned();
    let bytes =
        tokio::task::spawn_blocking(move || read_blob_duckdb(None, false, &path_str, max_bytes))
            .await
            .map_err(|e| VfsIngestError::fetch_failed(format!("blocking read failed: {e}")))??;
    Ok(VfsFetched {
        bytes,
        content_type_hint: None,
    })
}

async fn fetch_http(
    cfg: &VfsIngestConfig,
    egress: &Egress,
    uri: &str,
    max_bytes: u64,
) -> Result<VfsFetched, VfsIngestError> {
    if !cfg.allow_http_in_local_mode && !matches_allowed_prefix(uri, &cfg.allowed_prefixes) {
        return Err(VfsIngestError::uri_not_allowed(
            "HTTP/HTTPS URI is not permitted by VFS allowlist",
        ));
    }
    let (client, parsed) = egress.client_for(uri).await.map_err(map_egress_err)?;
    let host = parsed.host_str().unwrap_or("unknown");
    let _permit = egress
        .admit(&format!("vfs-ingest://{host}"))
        .map_err(map_egress_err)?;
    let req = client.get(parsed);
    send_and_stream_capped(req, max_bytes, None).await
}

async fn send_and_stream_capped(
    req: reqwest::RequestBuilder,
    max_bytes: u64,
    secret_to_scrub: Option<&SecretString>,
) -> Result<VfsFetched, VfsIngestError> {
    let scrub = |s: String| match secret_to_scrub {
        Some(secret) => secret.scrub(&s),
        None => s,
    };
    let mut resp = req
        .send()
        .await
        .map_err(|e| VfsIngestError::fetch_failed(scrub(sanitize_reqwest_err(&e))))?;
    let status = resp.status();
    if status.is_redirection() {
        return Err(VfsIngestError::ssrf_blocked(format!(
            "upstream attempted redirect (status {}); redirects are refused",
            status.as_u16()
        )));
    }
    if !status.is_success() {
        return Err(VfsIngestError::fetch_failed(format!(
            "upstream returned HTTP status {}",
            status.as_u16()
        )));
    }
    let content_type_hint = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    if resp.content_length().is_some_and(|n| n > max_bytes) {
        return Err(VfsIngestError::payload_too_large(max_bytes));
    }
    let mut body = Vec::new();
    while let Some(chunk) = resp
        .chunk()
        .await
        .map_err(|e| VfsIngestError::fetch_failed(scrub(sanitize_reqwest_err(&e))))?
    {
        if (body.len() as u64).saturating_add(chunk.len() as u64) > max_bytes {
            return Err(VfsIngestError::payload_too_large(max_bytes));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(VfsFetched {
        bytes: body,
        content_type_hint,
    })
}

fn map_egress_err(err: EgressError) -> VfsIngestError {
    match err {
        EgressError::BadUrl(reason) => {
            VfsIngestError::invalid_uri(format!("invalid URL: {reason}"))
        }
        EgressError::SchemeNotAllowed => {
            VfsIngestError::ssrf_blocked("only https endpoints are allowed")
        }
        EgressError::AddressNotAllowed => {
            VfsIngestError::ssrf_blocked("endpoint resolves to a non-public address")
        }
        EgressError::Redirect(code) => {
            VfsIngestError::ssrf_blocked(format!("redirect refused (status {code})"))
        }
        EgressError::TooLarge(cap) => VfsIngestError::payload_too_large(cap as u64),
        other => VfsIngestError::fetch_failed(other.to_string()),
    }
}

fn sanitize_reqwest_err(e: &reqwest::Error) -> String {
    let mut s = e.to_string();
    if let Some(url) = e.url() {
        s = s.replace(url.as_str(), "<endpoint>");
        if let Some(q) = url.query() {
            s = s.replace(q, "<query>");
        }
    }
    s
}

async fn fetch_onedrive(
    cfg: &VfsIngestConfig,
    egress: &Egress,
    uri: &str,
    max_bytes: u64,
) -> Result<VfsFetched, VfsIngestError> {
    if !cfg.allow_cloud_vfs_in_local_mode && !matches_allowed_prefix(uri, &cfg.allowed_prefixes) {
        return Err(VfsIngestError::uri_not_allowed(
            "onedrive:// URI is not permitted by VFS allowlist",
        ));
    }
    if find_custom_extension(cfg, "onedrive").is_some()
        || cfg.sharepoint_extension_path.is_some()
        || cfg.sharepoint.is_some()
    {
        return fetch_duckdb_vfs(cfg, VfsScheme::OneDrive, uri, max_bytes).await;
    }
    let Some(token_path) = &cfg.onedrive_oauth_token_path else {
        return Err(VfsIngestError::extension_unavailable(
            "onedrive:// ingestion is not configured: set ESCUREL_INGEST_VFS_EXTENSIONS \
             with an onedrive DuckDB extension, ESCUREL_INGEST_VFS_SHAREPOINT_EXTENSION_PATH \
             with SharePoint credentials, or configure onedrive_oauth_token_path",
        ));
    };
    let token_raw = tokio::fs::read_to_string(token_path).await.map_err(|_| {
        VfsIngestError::extension_unavailable(
            "onedrive:// OAuth token file could not be read; verify onedrive_oauth_token_path",
        )
    })?;
    let token = SecretString::new(token_raw.trim().to_owned());
    if token.is_empty() || token.expose().chars().any(char::is_control) {
        return Err(VfsIngestError::extension_unavailable(
            "onedrive:// OAuth token file is empty or invalid",
        ));
    }
    let (_, rest) = uri
        .split_once("://")
        .ok_or_else(|| VfsIngestError::invalid_uri("invalid onedrive:// URI"))?;
    let path_part = rest
        .split(['?', '#'])
        .next()
        .unwrap_or("")
        .trim_start_matches('/');
    if path_part.is_empty()
        || path_part.contains('\\')
        || path_part.split('/').any(|s| s == ".." || s.is_empty())
    {
        return Err(VfsIngestError::invalid_uri("invalid onedrive:// item path"));
    }
    let encoded_segments: Vec<String> = path_part.split('/').map(percent_encode_segment).collect();
    let graph_url = format!(
        "https://graph.microsoft.com/v1.0/me/drive/root:/{}:/content",
        encoded_segments.join("/")
    );
    let (client, parsed) = egress
        .client_for(&graph_url)
        .await
        .map_err(map_egress_err)?;
    let _permit = egress
        .admit("vfs-ingest://graph.microsoft.com")
        .map_err(map_egress_err)?;
    let req = client.get(parsed).bearer_auth(token.expose());
    send_and_stream_capped(req, max_bytes, Some(&token)).await
}

fn percent_encode_segment(seg: &str) -> String {
    let mut out = String::with_capacity(seg.len());
    for b in seg.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            use std::fmt::Write;
            let _ = write!(out, "%{b:02X}");
        }
    }
    out
}

async fn fetch_duckdb_vfs(
    cfg: &VfsIngestConfig,
    scheme: VfsScheme,
    uri: &str,
    max_bytes: u64,
) -> Result<VfsFetched, VfsIngestError> {
    if !cfg.allow_cloud_vfs_in_local_mode && !matches_allowed_prefix(uri, &cfg.allowed_prefixes) {
        return Err(VfsIngestError::uri_not_allowed(
            "VFS URI is not permitted by allowed_prefixes",
        ));
    }
    let prelude = build_vfs_prelude_sql(&scheme, cfg)?;
    let allow_unsigned = cfg.allow_unsigned_extensions;
    let uri_owned = uri.to_owned();
    let cfg_for_scrub = cfg.clone();
    let bytes = tokio::task::spawn_blocking(move || {
        read_blob_duckdb(Some(&prelude), allow_unsigned, &uri_owned, max_bytes).map_err(|err| {
            VfsIngestError {
                status: err.status,
                code: err.code,
                message: scrub_all_secrets(&cfg_for_scrub, &err.message),
            }
        })
    })
    .await
    .map_err(|e| VfsIngestError::fetch_failed(format!("blocking VFS read failed: {e}")))??;
    Ok(VfsFetched {
        bytes,
        content_type_hint: None,
    })
}

fn read_blob_duckdb(
    prelude: Option<&str>,
    allow_unsigned: bool,
    target: &str,
    max_bytes: u64,
) -> Result<Vec<u8>, VfsIngestError> {
    let conn = if allow_unsigned {
        let db_cfg = duckdb::Config::default()
            .allow_unsigned_extensions()
            .map_err(|e| VfsIngestError::fetch_failed(format!("DuckDB config failed: {e}")))?;
        Connection::open_in_memory_with_flags(db_cfg)
    } else {
        Connection::open_in_memory()
    }
    .map_err(|e| VfsIngestError::fetch_failed(format!("DuckDB open failed: {e}")))?;

    if let Some(sql) = prelude.filter(|s| !s.is_empty()) {
        conn.execute_batch(sql)
            .map_err(|e| classify_duckdb_prelude_error(&e.to_string()))?;
    }

    let mut stmt = conn
        .prepare("SELECT content FROM read_blob(?)")
        .map_err(|e| VfsIngestError::fetch_failed(format!("prepare read_blob failed: {e}")))?;
    let mut rows = stmt
        .query([target])
        .map_err(|e| VfsIngestError::fetch_failed(format!("read_blob failed: {e}")))?;
    let Some(row) = rows
        .next()
        .map_err(|e| VfsIngestError::fetch_failed(format!("read_blob row failed: {e}")))?
    else {
        return Err(VfsIngestError::not_found("resource not found"));
    };
    let blob: Vec<u8> = row
        .get(0)
        .map_err(|e| VfsIngestError::fetch_failed(format!("decode blob failed: {e}")))?;
    if (blob.len() as u64) > max_bytes {
        return Err(VfsIngestError::payload_too_large(max_bytes));
    }
    Ok(blob)
}

fn classify_duckdb_prelude_error(msg: &str) -> VfsIngestError {
    let lower = msg.to_ascii_lowercase();
    if lower.contains("extension")
        && (lower.contains("not found")
            || lower.contains("not installed")
            || lower.contains("cannot open")
            || lower.contains("does not exist")
            || lower.contains("autoinstall")
            || lower.contains("failed to load")
            || lower.contains("unsigned"))
    {
        VfsIngestError::extension_unavailable(msg.to_owned())
    } else {
        VfsIngestError::fetch_failed(msg.to_owned())
    }
}

/// Convert a local filesystem path into a canonical `file://` URI (test helper / utility).
#[cfg(test)]
fn path_to_file_uri(path: &std::path::Path) -> String {
    let raw = path.to_string_lossy().replace('\\', "/");
    if raw.starts_with('/') {
        format!("file://{raw}")
    } else {
        format!("file:///{raw}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::egress::EgressPolicy;
    use tempfile::TempDir;
    use wiremock::matchers::{method, path};
    use wiremock::{Mock, MockServer, ResponseTemplate};

    fn strict_egress() -> Egress {
        Egress::new(EgressPolicy::default())
    }

    fn loopback_egress() -> Egress {
        Egress::new(EgressPolicy {
            allow_loopback: true,
            ..EgressPolicy::default()
        })
    }

    #[tokio::test]
    async fn file_uri_reads_pdf_md_csv_via_duckdb_read_blob() {
        let dir = TempDir::new().unwrap();
        let samples = [
            ("doc.pdf", b"%PDF-1.7\nhello world\n".as_slice()),
            ("note.md", b"# Heading\nbody text\n".as_slice()),
            ("table.csv", b"a,b\n1,2\n".as_slice()),
        ];
        let cfg = VfsIngestConfig {
            allowed_file_dirs: vec![dir.path().to_path_buf()],
            auto_install_extensions: false,
            ..VfsIngestConfig::default()
        };
        let egress = strict_egress();
        for (name, content) in samples {
            let file_path = dir.path().join(name);
            std::fs::write(&file_path, content).unwrap();
            let uri = path_to_file_uri(&file_path);
            let fetched = fetch_uri(&cfg, &egress, &uri, 1024 * 1024).await.unwrap();
            assert_eq!(fetched.bytes, content, "file {name}");
            assert_eq!(fetched.content_type_hint, None);
        }
    }

    #[tokio::test]
    async fn file_uri_decodes_percent_encoded_spaces() {
        let dir = TempDir::new().unwrap();
        let file_path = dir.path().join("my report.txt");
        std::fs::write(&file_path, b"space ok").unwrap();
        let encoded_uri = format!("file://{}/my%20report.txt", dir.path().to_string_lossy());
        let cfg = VfsIngestConfig {
            allowed_file_dirs: vec![dir.path().to_path_buf()],
            auto_install_extensions: false,
            ..VfsIngestConfig::default()
        };
        let fetched = fetch_uri(&cfg, &strict_egress(), &encoded_uri, 1024)
            .await
            .unwrap();
        assert_eq!(fetched.bytes, b"space ok");
    }

    #[tokio::test]
    async fn file_uri_fails_closed_for_empty_allowlist_outside_dir_and_symlink_escape() {
        let allowed = TempDir::new().unwrap();
        let outside = TempDir::new().unwrap();
        let secret_file = outside.path().join("secret.txt");
        std::fs::write(&secret_file, b"nope").unwrap();

        let empty_cfg = VfsIngestConfig {
            allowed_file_dirs: Vec::new(),
            auto_install_extensions: false,
            ..VfsIngestConfig::default()
        };
        let err = fetch_uri(
            &empty_cfg,
            &strict_egress(),
            &path_to_file_uri(&secret_file),
            1024,
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, "uri_not_allowed");

        let cfg = VfsIngestConfig {
            allowed_file_dirs: vec![allowed.path().to_path_buf()],
            auto_install_extensions: false,
            ..VfsIngestConfig::default()
        };
        let err = fetch_uri(&cfg, &strict_egress(), "file:///etc/passwd", 1024 * 1024)
            .await
            .unwrap_err();
        assert_eq!(err.code, "uri_not_allowed");

        #[cfg(unix)]
        {
            let link = allowed.path().join("escape.txt");
            std::os::unix::fs::symlink(&secret_file, &link).unwrap();
            let err = fetch_uri(&cfg, &strict_egress(), &path_to_file_uri(&link), 1024)
                .await
                .unwrap_err();
            assert_eq!(err.code, "uri_not_allowed");
        }
    }

    #[tokio::test]
    async fn file_uri_enforces_max_bytes_before_reading() {
        let dir = TempDir::new().unwrap();
        let file_path = dir.path().join("big.bin");
        std::fs::write(&file_path, vec![b'x'; 2048]).unwrap();
        let cfg = VfsIngestConfig {
            allowed_file_dirs: vec![dir.path().to_path_buf()],
            auto_install_extensions: false,
            ..VfsIngestConfig::default()
        };
        let err = fetch_uri(&cfg, &strict_egress(), &path_to_file_uri(&file_path), 1024)
            .await
            .unwrap_err();
        assert_eq!(err.code, "payload_too_large");
        assert_eq!(err.status, StatusCode::PAYLOAD_TOO_LARGE);
    }

    #[tokio::test]
    async fn invalid_uris_are_rejected() {
        let cfg = VfsIngestConfig::default();
        let egress = strict_egress();
        let too_long = format!("https://example.com/{}", "a".repeat(MAX_URI_CHARS));
        for bad in [
            "",
            "   ",
            "not-a-uri",
            "https://example.com/a\0b",
            "https://example.com/a\nb",
            "file:///tmp/a%00b",
            too_long.as_str(),
        ] {
            let err = fetch_uri(&cfg, &egress, bad, 1024).await.unwrap_err();
            assert_eq!(err.code, "invalid_uri", "uri: {bad:?}");
        }
    }

    #[tokio::test]
    async fn http_fetch_works_on_loopback_when_allowed_and_blocks_ssrf_otherwise() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/doc.md"))
            .respond_with(
                ResponseTemplate::new(200)
                    .insert_header("content-type", "text/markdown; charset=utf-8")
                    .set_body_bytes(b"# From HTTP\n"),
            )
            .mount(&server)
            .await;

        let url = format!("{}/doc.md", server.uri());
        let cfg = VfsIngestConfig {
            allow_http_in_local_mode: true,
            auto_install_extensions: false,
            ..VfsIngestConfig::default()
        };
        let fetched = fetch_uri(&cfg, &loopback_egress(), &url, 1024)
            .await
            .unwrap();
        assert_eq!(fetched.bytes, b"# From HTTP\n");
        assert_eq!(
            fetched.content_type_hint.as_deref(),
            Some("text/markdown; charset=utf-8")
        );

        // max_bytes enforcement
        let err = fetch_uri(&cfg, &loopback_egress(), &url, 4)
            .await
            .unwrap_err();
        assert_eq!(err.code, "payload_too_large");

        // SSRF blocked when allow_loopback = false
        for blocked in [
            url.as_str(),
            "http://169.254.169.254/latest/meta-data/",
            "http://10.0.0.1/secret",
        ] {
            let err = fetch_uri(&cfg, &strict_egress(), blocked, 1024)
                .await
                .unwrap_err();
            assert_eq!(err.code, "ssrf_blocked", "blocked: {blocked}");
        }

        // Redirects refused
        Mock::given(method("GET"))
            .and(path("/redir"))
            .respond_with(
                ResponseTemplate::new(302).insert_header("location", "http://169.254.169.254/"),
            )
            .mount(&server)
            .await;
        let err = fetch_uri(
            &cfg,
            &loopback_egress(),
            &format!("{}/redir", server.uri()),
            1024,
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, "ssrf_blocked");
    }

    #[test]
    fn scheme_dispatch_covers_all_supported_schemes() {
        for (uri, expected) in [
            ("file:///tmp/a.pdf", VfsScheme::File),
            ("http://example.com/a", VfsScheme::Http),
            ("https://example.com/a", VfsScheme::Https),
            ("s3://b/k", VfsScheme::S3),
            ("s3a://b/k", VfsScheme::S3),
            ("s3n://b/k", VfsScheme::S3),
            ("gs://b/k", VfsScheme::Gcs),
            ("gcs://b/k", VfsScheme::Gcs),
            ("r2://b/k", VfsScheme::R2),
            ("hf://datasets/org/repo/file", VfsScheme::HuggingFace),
            ("az://c/p", VfsScheme::Azure),
            ("azure://c/p", VfsScheme::Azure),
            ("abfs://c@a/p", VfsScheme::Azure),
            ("abfss://c@a/p", VfsScheme::Azure),
            ("gdrive://drive/file.pdf", VfsScheme::Gdrive),
            ("sharepoint://site/file.pdf", VfsScheme::Sharepoint),
            ("onedrive://folder/file.pdf", VfsScheme::OneDrive),
            ("box://folder/file.pdf", VfsScheme::Custom("box".to_owned())),
        ] {
            assert_eq!(VfsScheme::parse(uri).unwrap(), expected, "uri: {uri}");
        }
    }

    #[test]
    fn prefix_allowlist_enforces_clean_path_boundaries() {
        let prefixes = vec![
            "s3://bucket/allowed".to_owned(),
            "gs://other/dir/".to_owned(),
        ];
        assert!(matches_allowed_prefix(
            "s3://bucket/allowed/file.pdf",
            &prefixes
        ));
        assert!(matches_allowed_prefix("s3://bucket/allowed", &prefixes));
        assert!(matches_allowed_prefix(
            "s3://bucket/allowed/my%20doc.pdf",
            &prefixes
        ));
        assert!(matches_allowed_prefix(
            "s3://bucket/allowed/v1..v2.pdf",
            &prefixes
        ));
        assert!(!matches_allowed_prefix(
            "s3://bucket/allowed-evil/file.pdf",
            &prefixes
        ));
        assert!(!matches_allowed_prefix(
            "s3://bucket/allowed/../secret.pdf",
            &prefixes
        ));
        assert!(!matches_allowed_prefix(
            "s3://bucket/allowed/%2e%2e/secret.pdf",
            &prefixes
        ));
        assert!(!matches_allowed_prefix(
            "s3://bucket/allowed/%2e./secret.pdf",
            &prefixes
        ));
        assert!(!matches_allowed_prefix(
            "s3://bucket/allowed/.%2e/secret.pdf",
            &prefixes
        ));
        assert!(!matches_allowed_prefix(
            "s3://bucket/allowed/%2E%2e/secret.pdf",
            &prefixes
        ));
        assert!(!matches_allowed_prefix(
            "s3://bucket/allowed/%2e%2E/secret.pdf",
            &prefixes
        ));
        assert!(!matches_allowed_prefix(
            "s3://bucket/allowed/%5C../secret.pdf",
            &prefixes
        ));
        assert!(!matches_allowed_prefix(
            "s3://bucket/allowed/..%5csecret.pdf",
            &prefixes
        ));
        assert!(!matches_allowed_prefix(
            "s3://bucket/allowed/a%2fb.pdf",
            &prefixes
        ));
        assert!(!matches_allowed_prefix(
            "s3://bucket/allowed/a%2Fb.pdf",
            &prefixes
        ));
        assert!(!matches_allowed_prefix(
            "s3://bucket/allowed/%ZZ/file.pdf",
            &prefixes
        ));
        assert!(matches_allowed_prefix("gs://other/dir/a/b.csv", &prefixes));
        assert!(!matches_allowed_prefix("gs://other/dir2/a.csv", &prefixes));
    }

    #[test]
    fn prelude_sql_builds_deterministically_and_escapes_quotes() {
        let sp = SharepointCredentials {
            tenant_id: "t'id".to_owned(),
            client_id: "c'id".to_owned(),
            client_secret: SecretString::new("sec'ret"),
            drive_id: Some("b!drv'1".to_owned()),
            site_id: None,
            graph_scope: None,
        };
        let cfg = VfsIngestConfig {
            auto_install_extensions: true,
            gdrive_drive_id: Some("0A'drive".to_owned()),
            s3_endpoint: Some("s3.local:9000".to_owned()),
            s3_region: Some("eu-central-1".to_owned()),
            s3_access_key_id: Some("ak'id".to_owned()),
            s3_secret_access_key: Some(SecretString::new("sk'val")),
            s3_use_ssl: Some(false),
            s3_url_style: Some("path".to_owned()),
            sharepoint: Some(sp),
            custom_extensions: vec![VfsExtensionSpec {
                scheme: "box".to_owned(),
                extension: "boxfs".to_owned(),
                repo: Some("https://repo.example/o'ne".to_owned()),
                path: None,
            }],
            ..VfsIngestConfig::default()
        };

        let s3_sql = build_vfs_prelude_sql(&VfsScheme::S3, &cfg).unwrap();
        assert!(s3_sql.contains("INSTALL httpfs; LOAD httpfs;"));
        assert!(s3_sql.contains("KEY_ID 'ak''id'"));
        assert!(s3_sql.contains("SECRET 'sk''val'"));
        assert!(s3_sql.contains("USE_SSL false"));
        assert!(s3_sql.contains("URL_STYLE 'path'"));

        let gcs_sql = build_vfs_prelude_sql(&VfsScheme::Gcs, &cfg).unwrap();
        assert!(gcs_sql.contains("TYPE gcs"));
        assert!(gcs_sql.contains("SECRET 'sk''val'"));

        let r2_sql = build_vfs_prelude_sql(&VfsScheme::R2, &cfg).unwrap();
        assert!(r2_sql.contains("INSTALL httpfs; LOAD httpfs;"));

        let hf_sql = build_vfs_prelude_sql(&VfsScheme::HuggingFace, &cfg).unwrap();
        assert_eq!(hf_sql, "INSTALL httpfs; LOAD httpfs;");

        let az_sql = build_vfs_prelude_sql(&VfsScheme::Azure, &cfg).unwrap();
        assert_eq!(az_sql, "INSTALL azure; LOAD azure;");

        let gdrive_sql = build_vfs_prelude_sql(&VfsScheme::Gdrive, &cfg).unwrap();
        assert!(gdrive_sql.contains("INSTALL gdrive FROM community; LOAD gdrive;"));
        assert!(gdrive_sql.contains("DRIVE_ID '0A''drive'"));

        let sp_sql = build_vfs_prelude_sql(&VfsScheme::Sharepoint, &cfg).unwrap();
        assert!(sp_sql.contains("INSTALL sharepoint FROM community; LOAD sharepoint;"));
        assert!(sp_sql.contains("CLIENT_SECRET 'sec''ret'"));
        assert!(sp_sql.contains("TENANT_ID 't''id'"));

        let od_sql = build_vfs_prelude_sql(&VfsScheme::OneDrive, &cfg).unwrap();
        assert!(od_sql.contains("TYPE sharepoint"));

        let custom_sql = build_vfs_prelude_sql(&VfsScheme::Custom("box".to_owned()), &cfg).unwrap();
        assert!(
            custom_sql.contains("INSTALL boxfs FROM 'https://repo.example/o''ne'; LOAD boxfs;")
        );

        let missing_custom =
            build_vfs_prelude_sql(&VfsScheme::Custom("unknown".to_owned()), &cfg).unwrap_err();
        assert_eq!(missing_custom.code, "extension_unavailable");

        // Debug must redact secrets.
        let dbg = format!("{cfg:?}");
        assert!(!dbg.contains("sk'val"));
        assert!(!dbg.contains("sec'ret"));
        assert!(!dbg.contains("ak'id"));

        // Control chars in config fields are rejected and scrubbed.
        let bad_cfg = VfsIngestConfig {
            s3_secret_access_key: Some(SecretString::new("top\nsecret")),
            ..VfsIngestConfig::default()
        };
        let err = build_vfs_prelude_sql(&VfsScheme::S3, &bad_cfg).unwrap_err();
        assert_eq!(err.code, "invalid_uri");
        assert!(!err.message.contains("top\nsecret"));

        // Secret scrubbing covers both raw and SQL-escaped forms.
        let scrubbed =
            scrub_all_secrets(&cfg, "boom 'sk''val' and sk'val and sec'ret and sec''ret");
        assert!(!scrubbed.contains("sk'val"));
        assert!(!scrubbed.contains("sk''val"));
        assert!(!scrubbed.contains("sec'ret"));
        assert!(!scrubbed.contains("sec''ret"));
    }

    #[tokio::test]
    async fn cloud_vfs_denies_unlisted_prefix_and_onedrive_reports_actionable_error() {
        let cfg = VfsIngestConfig {
            auto_install_extensions: false,
            allow_cloud_vfs_in_local_mode: false,
            allowed_prefixes: vec!["s3://allowed-bucket/docs/".to_owned()],
            ..VfsIngestConfig::default()
        };
        let err = fetch_uri(&cfg, &strict_egress(), "s3://other/secret.pdf", 1024)
            .await
            .unwrap_err();
        assert_eq!(err.code, "uri_not_allowed");

        let local_cfg = VfsIngestConfig {
            auto_install_extensions: false,
            allow_cloud_vfs_in_local_mode: true,
            ..VfsIngestConfig::default()
        };
        let err = fetch_uri(&local_cfg, &strict_egress(), "onedrive://Docs/a.pdf", 1024)
            .await
            .unwrap_err();
        assert_eq!(err.code, "extension_unavailable");
        assert!(err.message.contains("onedrive_oauth_token_path"));
    }

    #[test]
    fn custom_extension_name_rejects_sql_injection() {
        let cfg = VfsIngestConfig {
            custom_extensions: vec![VfsExtensionSpec {
                scheme: "evil".to_owned(),
                extension: "httpfs; DROP TABLE x; --".to_owned(),
                repo: None,
                path: None,
            }],
            ..VfsIngestConfig::default()
        };
        let err = build_vfs_prelude_sql(&VfsScheme::Custom("evil".to_owned()), &cfg).unwrap_err();
        assert_eq!(err.code, "invalid_uri");
    }

    #[tokio::test]
    async fn onedrive_token_file_errors_are_handled_asynchronously() {
        let dir = TempDir::new().unwrap();
        let missing = dir.path().join("missing.tok");
        let cfg_missing = VfsIngestConfig {
            allow_cloud_vfs_in_local_mode: true,
            onedrive_oauth_token_path: Some(missing),
            ..VfsIngestConfig::default()
        };
        let err = fetch_uri(
            &cfg_missing,
            &strict_egress(),
            "onedrive://Docs/a.pdf",
            1024,
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, "extension_unavailable");

        let empty_tok = dir.path().join("empty.tok");
        tokio::fs::write(&empty_tok, "   \n").await.unwrap();
        let cfg_empty = VfsIngestConfig {
            allow_cloud_vfs_in_local_mode: true,
            onedrive_oauth_token_path: Some(empty_tok),
            ..VfsIngestConfig::default()
        };
        let err = fetch_uri(&cfg_empty, &strict_egress(), "onedrive://Docs/a.pdf", 1024)
            .await
            .unwrap_err();
        assert_eq!(err.code, "extension_unavailable");

        let valid_tok = dir.path().join("valid.tok");
        tokio::fs::write(&valid_tok, "secret-token-value\n")
            .await
            .unwrap();
        let cfg_valid = VfsIngestConfig {
            allow_cloud_vfs_in_local_mode: true,
            onedrive_oauth_token_path: Some(valid_tok),
            ..VfsIngestConfig::default()
        };
        // Traversal in onedrive path is rejected after async token read without leaking the token.
        let err = fetch_uri(
            &cfg_valid,
            &strict_egress(),
            "onedrive://Docs/../secret.pdf",
            1024,
        )
        .await
        .unwrap_err();
        assert_eq!(err.code, "invalid_uri");
        assert!(!err.message.contains("secret-token-value"));
    }
}
