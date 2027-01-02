//! Lane-store backends (`fs`, `s3`, `gcs`, `duckvfs`), DuckLake config, and VFS ingest config.

use std::sync::Arc;

use escurel_index::snapshot::{LakeConfig, ObjectStoreSecret};
use escurel_storage::{FsStore, LaneStore};
use serde::Deserialize;

use super::env::pick_env;
use super::{ConfigError, EnvSource, EscurelConfig, StorageBackend};

#[derive(Debug, Default, Deserialize)]
pub(super) struct TomlStorage {
    backend: Option<String>,
    s3_bucket: Option<String>,
    s3_endpoint: Option<String>,
    s3_prefix: Option<String>,
    s3_region: Option<String>,
}

/// S3 storage config (present only when backend == s3).
#[derive(Debug, Clone)]
pub struct S3Config {
    pub bucket: String,
    pub endpoint: String,
    pub prefix: String,
    pub region: String,
    pub access_key_id: String,
    pub secret_access_key: String,
}

/// GCS lane-store settings. No key/secret fields: credentials are
/// Application Default Credentials, so the only credential knob is which
/// ADC source to use (`credentials_path` for the off-GCP key-file path).
#[derive(Debug, Clone)]
pub struct GcsConfig {
    pub bucket: String,
    pub prefix: String,
    pub credentials_path: Option<String>,
    pub endpoint: Option<String>,
}

/// DuckDB-VFS lane-store settings.
///
/// No credential fields for the same reason [`GcsConfig`] has almost none:
/// the Drive secret uses Application Default Credentials, so `gcloud auth
/// application-default login` off GCP and workload identity on it both work
/// with no config difference.
#[derive(Debug, Clone)]
pub struct DuckVfsConfig {
    /// Root URL every key hangs off, e.g. `gdrive://escurel/lanes`. Its
    /// scheme picks the filesystem.
    pub root: String,
    /// Path to a built `gdrive.duckdb_extension`. Required until the
    /// extension ships via the community repository — the write/delete/stat
    /// SQL functions the store needs live in it, for every scheme and not
    /// only `gdrive://`.
    pub extension_path: Option<String>,
    /// Repository to INSTALL the extension from when `extension_path` is
    /// unset: `community`, or a repository URL. This is what makes the
    /// backend deployable — a path names a local build, which a container
    /// does not have, and leaving both unset skips the load rather than
    /// failing, so the store opens and the first WRITE fails instead.
    pub extension_repo: Option<String>,
    /// Shared Drive id (`0A…`) for a `gdrive://` root.
    pub drive_id: Option<String>,
    /// OAuth scope override; defaults to read/write `drive`.
    pub drive_scope: Option<String>,
    /// How the lane store repeats a transient error (a Drive `temporary Drive API failure`, a rate
    /// limit, a 5xx or a timeout). The defaults are `RetryPolicy::default()`.
    pub retry: escurel_storage::RetryPolicy,
    /// App-registration credentials for a `sharepoint://` root. Set exactly
    /// when the root's scheme is `sharepoint://`; its client secret prints as
    /// `<redacted>` in `Debug`.
    pub sharepoint: Option<escurel_storage::SharepointCredentials>,
}

pub(super) struct ParsedStorage {
    pub(super) storage_backend: StorageBackend,
    pub(super) s3: Option<S3Config>,
    pub(super) gcs: Option<GcsConfig>,
    pub(super) duckvfs: Option<DuckVfsConfig>,
}

pub(super) fn parse_storage(
    env: &dyn EnvSource,
    toml_storage: TomlStorage,
) -> Result<ParsedStorage, ConfigError> {
    let backend_str = pick_env(env, "ESCUREL_STORAGE_BACKEND", toml_storage.backend, "fs");
    let storage_backend = match backend_str.as_str() {
        "fs" => StorageBackend::Fs,
        "s3" => StorageBackend::S3,
        "gcs" => StorageBackend::Gcs,
        "duckvfs" => StorageBackend::DuckVfs,
        other => {
            return Err(ConfigError::InvalidValue {
                var: "ESCUREL_STORAGE_BACKEND",
                value: other.to_owned(),
                reason: "expected `fs`, `s3`, `gcs` or `duckvfs`",
            });
        }
    };
    let s3 = if storage_backend == StorageBackend::S3 {
        Some(S3Config {
            bucket: require_s3(env, "ESCUREL_STORAGE_S3_BUCKET", toml_storage.s3_bucket)?,
            endpoint: require_s3(env, "ESCUREL_STORAGE_S3_ENDPOINT", toml_storage.s3_endpoint)?,
            prefix: env
                .get("ESCUREL_STORAGE_S3_PREFIX")
                .or(toml_storage.s3_prefix)
                .unwrap_or_default(),
            region: env
                .get("ESCUREL_STORAGE_S3_REGION")
                .or(toml_storage.s3_region)
                .unwrap_or_else(|| "us-east-1".to_owned()),
            access_key_id: require_s3(env, "ESCUREL_STORAGE_S3_ACCESS_KEY_ID", None)?,
            secret_access_key: require_s3(env, "ESCUREL_STORAGE_S3_SECRET_ACCESS_KEY", None)?,
        })
    } else {
        None
    };
    let gcs = if storage_backend == StorageBackend::Gcs {
        Some(GcsConfig {
            bucket: env
                .get("ESCUREL_STORAGE_GCS_BUCKET")
                .filter(|v| !v.is_empty())
                .ok_or(ConfigError::MissingStorageField {
                    var: "ESCUREL_STORAGE_GCS_BUCKET",
                    backend: "gcs",
                })?,
            prefix: env.get("ESCUREL_STORAGE_GCS_PREFIX").unwrap_or_default(),
            // Both optional: absent means ADC (metadata server on GCP)
            // and the real GCS endpoint.
            credentials_path: env
                .get("ESCUREL_STORAGE_GCS_CREDENTIALS_PATH")
                .filter(|v| !v.is_empty()),
            endpoint: env
                .get("ESCUREL_STORAGE_GCS_ENDPOINT")
                .filter(|v| !v.is_empty()),
        })
    } else {
        None
    };
    let duckvfs = if storage_backend == StorageBackend::DuckVfs {
        let root = env
            .get("ESCUREL_STORAGE_DUCKVFS_ROOT")
            .filter(|v| !v.is_empty())
            .ok_or(ConfigError::MissingStorageField {
                var: "ESCUREL_STORAGE_DUCKVFS_ROOT",
                backend: "duckvfs",
            })?;
        // A gdrive:// root without a DRIVE_ID would resolve against the
        // credential's "My Drive" instead of the intended Shared Drive
        // — a silent wrong-target rather than an error, so fail closed
        // here instead.
        let drive_id = env
            .get("ESCUREL_STORAGE_DUCKVFS_DRIVE_ID")
            .filter(|v| !v.is_empty());
        if root.starts_with("gdrive://") && drive_id.is_none() {
            return Err(ConfigError::MissingStorageField {
                var: "ESCUREL_STORAGE_DUCKVFS_DRIVE_ID",
                backend: "duckvfs",
            });
        }
        let sharepoint = parse_sharepoint_credentials(env, &root)?;
        Some(DuckVfsConfig {
            root,
            extension_path: env
                .get("ESCUREL_STORAGE_DUCKVFS_EXTENSION")
                .filter(|v| !v.is_empty()),
            extension_repo: env
                .get("ESCUREL_STORAGE_DUCKVFS_EXTENSION_REPO")
                .filter(|v| !v.is_empty()),
            drive_id,
            drive_scope: env
                .get("ESCUREL_STORAGE_DUCKVFS_DRIVE_SCOPE")
                .filter(|v| !v.is_empty()),
            sharepoint,
            retry: parse_duckvfs_retry(env)?,
        })
    } else {
        None
    };

    Ok(ParsedStorage {
        storage_backend,
        s3,
        gcs,
        duckvfs,
    })
}

/// The `ESCUREL_STORAGE_DUCKVFS_SHAREPOINT_*` variables for a `sharepoint://`
/// root. `Ok(None)` for any other root, which must not carry them: a
/// credential that is set but never used is a misconfiguration, and refusing
/// it keeps a stray client secret from sitting unnoticed in a pod's
/// environment.
///
/// The client secret comes from `…_CLIENT_SECRET` or, so a pod can mount it
/// instead of exporting it, from the file named by `…_CLIENT_SECRET_FILE`
/// (surrounding whitespace trimmed). Both set is refused as ambiguous. No
/// error from here carries the secret, only the variable names.
/// `ESCUREL_STORAGE_DUCKVFS_RETRY_ATTEMPTS` / `…_RETRY_MAX_BACKOFF_MS` / `…_RETRY_TOTAL_MS` over the
/// defaults of [`escurel_storage::RetryPolicy`]. Attempts count the first try, so `1` turns retrying off.
fn parse_duckvfs_retry<E: EnvSource + ?Sized>(
    env: &E,
) -> Result<escurel_storage::RetryPolicy, ConfigError> {
    let mut policy = escurel_storage::RetryPolicy::default();
    if let Some(raw) = env.get("ESCUREL_STORAGE_DUCKVFS_RETRY_ATTEMPTS") {
        policy.attempts = match raw.parse::<u32>() {
            Ok(n) if n >= 1 => n,
            _ => {
                return Err(ConfigError::InvalidValue {
                    var: "ESCUREL_STORAGE_DUCKVFS_RETRY_ATTEMPTS",
                    value: raw,
                    reason: "expected an integer of at least 1 (1 = no retry)",
                });
            }
        };
    }
    for (var, slot) in [
        (
            "ESCUREL_STORAGE_DUCKVFS_RETRY_MAX_BACKOFF_MS",
            &mut policy.max_backoff,
        ),
        ("ESCUREL_STORAGE_DUCKVFS_RETRY_TOTAL_MS", &mut policy.total),
    ] {
        if let Some(raw) = env.get(var) {
            let ms = raw.parse::<u64>().map_err(|_| ConfigError::InvalidValue {
                var,
                value: raw,
                reason: "expected a non-negative integer (milliseconds)",
            })?;
            *slot = std::time::Duration::from_millis(ms);
        }
    }
    Ok(policy)
}

fn parse_sharepoint_credentials<E: EnvSource + ?Sized>(
    env: &E,
    root: &str,
) -> Result<Option<escurel_storage::SharepointCredentials>, ConfigError> {
    const VARS: [&str; 7] = [
        "ESCUREL_STORAGE_DUCKVFS_SHAREPOINT_TENANT_ID",
        "ESCUREL_STORAGE_DUCKVFS_SHAREPOINT_CLIENT_ID",
        "ESCUREL_STORAGE_DUCKVFS_SHAREPOINT_CLIENT_SECRET",
        "ESCUREL_STORAGE_DUCKVFS_SHAREPOINT_CLIENT_SECRET_FILE",
        "ESCUREL_STORAGE_DUCKVFS_SHAREPOINT_DRIVE_ID",
        "ESCUREL_STORAGE_DUCKVFS_SHAREPOINT_SITE_ID",
        "ESCUREL_STORAGE_DUCKVFS_SHAREPOINT_GRAPH_SCOPE",
    ];
    let get = |name: &str| env.get(name).filter(|v| !v.is_empty());
    if !root.starts_with("sharepoint://") {
        if let Some(var) = VARS.iter().find(|v| get(v).is_some()) {
            return Err(ConfigError::InvalidValue {
                var,
                value: "<redacted>".to_owned(),
                reason: "only valid with a sharepoint:// ESCUREL_STORAGE_DUCKVFS_ROOT",
            });
        }
        return Ok(None);
    }
    let required = |name: &'static str| {
        get(name).ok_or(ConfigError::MissingStorageField {
            var: name,
            backend: "duckvfs",
        })
    };
    let tenant_id = required("ESCUREL_STORAGE_DUCKVFS_SHAREPOINT_TENANT_ID")?;
    let client_id = required("ESCUREL_STORAGE_DUCKVFS_SHAREPOINT_CLIENT_ID")?;
    let secret = match (
        get("ESCUREL_STORAGE_DUCKVFS_SHAREPOINT_CLIENT_SECRET"),
        get("ESCUREL_STORAGE_DUCKVFS_SHAREPOINT_CLIENT_SECRET_FILE"),
    ) {
        (Some(_), Some(_)) => {
            return Err(ConfigError::InvalidValue {
                var: "ESCUREL_STORAGE_DUCKVFS_SHAREPOINT_CLIENT_SECRET_FILE",
                value: "<redacted>".to_owned(),
                reason: "set either …_CLIENT_SECRET or …_CLIENT_SECRET_FILE, not both",
            });
        }
        (Some(secret), None) => secret,
        (None, Some(path)) => std::fs::read_to_string(&path)
            .map(|raw| raw.trim().to_owned())
            .map_err(|_| ConfigError::InvalidValue {
                var: "ESCUREL_STORAGE_DUCKVFS_SHAREPOINT_CLIENT_SECRET_FILE",
                value: path,
                reason: "could not read the client secret file",
            })?,
        (None, None) => {
            return Err(ConfigError::MissingStorageField {
                var: "ESCUREL_STORAGE_DUCKVFS_SHAREPOINT_CLIENT_SECRET",
                backend: "duckvfs",
            });
        }
    };
    let drive_id = get("ESCUREL_STORAGE_DUCKVFS_SHAREPOINT_DRIVE_ID");
    let site_id = get("ESCUREL_STORAGE_DUCKVFS_SHAREPOINT_SITE_ID");
    // Without a target the extension has no library to root the paths in
    // (and the failure would come on the first read); both is ambiguous.
    match (&drive_id, &site_id) {
        (None, None) => {
            return Err(ConfigError::MissingStorageField {
                var: "ESCUREL_STORAGE_DUCKVFS_SHAREPOINT_DRIVE_ID (or …_SITE_ID)",
                backend: "duckvfs",
            });
        }
        (Some(_), Some(_)) => {
            return Err(ConfigError::InvalidValue {
                var: "ESCUREL_STORAGE_DUCKVFS_SHAREPOINT_SITE_ID",
                value: "<redacted>".to_owned(),
                reason: "set either …_DRIVE_ID or …_SITE_ID, not both",
            });
        }
        _ => {}
    }
    let creds = escurel_storage::SharepointCredentials {
        tenant_id,
        client_id,
        client_secret: escurel_storage::SecretString::new(secret),
        drive_id,
        site_id,
        graph_scope: get("ESCUREL_STORAGE_DUCKVFS_SHAREPOINT_GRAPH_SCOPE"),
    };
    creds.validate().map_err(|e| ConfigError::InvalidValue {
        var: "ESCUREL_STORAGE_DUCKVFS_SHAREPOINT_CLIENT_SECRET",
        value: "<redacted>".to_owned(),
        reason: match e {
            escurel_storage::CredentialError::Empty(_) => "a required sharepoint field is blank",
            _ => "a sharepoint field contains a control character",
        },
    })?;
    Ok(Some(creds))
}

fn require_s3(
    env: &dyn EnvSource,
    var: &'static str,
    toml_val: Option<String>,
) -> Result<String, ConfigError> {
    env.get(var)
        .or(toml_val)
        .filter(|v| !v.is_empty())
        .ok_or(ConfigError::MissingStorageField { var, backend: "s3" })
}

/// Required-when-ducklake env lookup, mirroring [`require_s3`].
fn require_lake(env: &dyn EnvSource, var: &'static str) -> Result<String, ConfigError> {
    env.get(var)
        .filter(|v| !v.is_empty())
        .ok_or(ConfigError::MissingLakeField { var })
}

/// Build a [`crate::vfs_ingest::VfsIngestConfig`] from `ESCUREL_INGEST_VFS_*`
/// env keys, inheriting file dirs, object prefixes, DuckVFS extension/drive/sharepoint
/// credentials, and S3/GCS/GDrive secrets from the already-parsed config sections.
pub(super) fn build_vfs_ingest_config(
    env: &dyn EnvSource,
    mode: crate::local_mode::ServerMode,
    egress: &crate::egress::EgressPolicy,
    s3: Option<&S3Config>,
    duckvfs: Option<&DuckVfsConfig>,
    lake: Option<&LakeConfig>,
) -> Result<crate::vfs_ingest::VfsIngestConfig, ConfigError> {
    let mut cfg = crate::vfs_ingest::VfsIngestConfig {
        allowed_file_dirs: egress.sql_file_dirs.clone(),
        allowed_prefixes: egress.sql_object_prefixes.clone(),
        allow_http_in_local_mode: mode == crate::local_mode::ServerMode::Local,
        allow_cloud_vfs_in_local_mode: mode == crate::local_mode::ServerMode::Local,
        ..crate::vfs_ingest::VfsIngestConfig::default()
    };

    if let Some(raw) = env.get("ESCUREL_INGEST_VFS_ALLOWED_PREFIXES") {
        for entry in raw.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            if entry.chars().any(char::is_control)
                || !entry
                    .split_once("://")
                    .is_some_and(|(s, r)| !s.is_empty() && !r.is_empty())
            {
                return Err(ConfigError::InvalidValue {
                    var: "ESCUREL_INGEST_VFS_ALLOWED_PREFIXES",
                    value: "<invalid prefix>".to_owned(),
                    reason: "expected comma-separated `scheme://...` prefixes without control characters",
                });
            }
            if !cfg.allowed_prefixes.iter().any(|p| p == entry) {
                cfg.allowed_prefixes.push(entry.to_owned());
            }
        }
    }

    if let Some(raw) = env.get("ESCUREL_INGEST_VFS_ALLOW_UNSIGNED") {
        cfg.allow_unsigned_extensions = match raw.trim().to_ascii_lowercase().as_str() {
            "1" | "true" | "yes" | "on" => true,
            "0" | "false" | "no" | "off" => false,
            _ => {
                return Err(ConfigError::InvalidValue {
                    var: "ESCUREL_INGEST_VFS_ALLOW_UNSIGNED",
                    value: raw,
                    reason: "expected 1, true, yes, on, 0, false, no, or off",
                });
            }
        };
    }

    // Inherit from DuckVFS first, then let explicit ESCUREL_INGEST_VFS_* override.
    if let Some(dv) = duckvfs {
        cfg.extension_repo.clone_from(&dv.extension_repo);
        cfg.gdrive_drive_id.clone_from(&dv.drive_id);
        cfg.sharepoint.clone_from(&dv.sharepoint);
        if dv.root.starts_with("gdrive://") {
            cfg.gdrive_extension_path.clone_from(&dv.extension_path);
        } else if dv.root.starts_with("sharepoint://") {
            cfg.sharepoint_extension_path.clone_from(&dv.extension_path);
        }
    }

    // Inherit from S3 storage backend when configured.
    if let Some(s3_cfg) = s3 {
        let (use_ssl, endpoint_host) = if let Some(rest) = s3_cfg.endpoint.strip_prefix("https://")
        {
            (true, rest)
        } else if let Some(rest) = s3_cfg.endpoint.strip_prefix("http://") {
            (false, rest)
        } else {
            (true, s3_cfg.endpoint.as_str())
        };
        let endpoint_host = endpoint_host.trim_end_matches('/');
        if !endpoint_host.is_empty() {
            cfg.s3_endpoint = Some(endpoint_host.to_owned());
        }
        cfg.s3_region = Some(s3_cfg.region.clone());
        cfg.s3_access_key_id = Some(s3_cfg.access_key_id.clone());
        cfg.s3_secret_access_key = Some(escurel_storage::SecretString::new(
            s3_cfg.secret_access_key.clone(),
        ));
        cfg.s3_use_ssl = Some(use_ssl);
        cfg.s3_url_style = Some("path".to_owned());
    }

    // Inherit from DuckLake object-store secrets when not already provided by S3/DuckVFS.
    if let Some(lake_cfg) = lake {
        match &lake_cfg.object_store {
            ObjectStoreSecret::S3 {
                endpoint,
                access_key_id,
                secret_access_key,
                region,
                use_ssl,
            } if cfg.s3_secret_access_key.is_none() => {
                cfg.s3_endpoint = Some(endpoint.clone());
                cfg.s3_region = Some(region.clone());
                cfg.s3_access_key_id = Some(access_key_id.clone());
                cfg.s3_secret_access_key = Some(escurel_storage::SecretString::new(
                    secret_access_key.clone(),
                ));
                cfg.s3_use_ssl = Some(*use_ssl);
                cfg.s3_url_style = Some("path".to_owned());
            }
            ObjectStoreSecret::Gcs { key_id, secret } if cfg.s3_secret_access_key.is_none() => {
                cfg.s3_access_key_id = Some(key_id.clone());
                cfg.s3_secret_access_key = Some(escurel_storage::SecretString::new(secret.clone()));
            }
            ObjectStoreSecret::Gdrive {
                drive_id,
                extension_path,
                ..
            } => {
                if cfg.gdrive_drive_id.is_none() {
                    cfg.gdrive_drive_id = Some(drive_id.clone());
                }
                if cfg.gdrive_extension_path.is_none() {
                    cfg.gdrive_extension_path.clone_from(extension_path);
                }
            }
            _ => {}
        }
    }

    if let Some(repo) = env
        .get("ESCUREL_INGEST_VFS_EXTENSION_REPO")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
    {
        cfg.extension_repo = Some(repo);
    }
    if let Some(path) = env
        .get("ESCUREL_INGEST_VFS_GDRIVE_EXTENSION_PATH")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
    {
        cfg.gdrive_extension_path = Some(path);
    }
    if let Some(path) = env
        .get("ESCUREL_INGEST_VFS_SHAREPOINT_EXTENSION_PATH")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
    {
        cfg.sharepoint_extension_path = Some(path);
    }
    if let Some(raw) = env
        .get("ESCUREL_INGEST_VFS_EXTENSIONS")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
    {
        let specs: Vec<crate::vfs_ingest::VfsExtensionSpec> =
            serde_json::from_str(&raw).map_err(|_| ConfigError::InvalidValue {
                var: "ESCUREL_INGEST_VFS_EXTENSIONS",
                value: "<invalid JSON>".to_owned(),
                reason: "expected a JSON array of {scheme, extension, repo?, path?}",
            })?;
        for spec in &specs {
            if spec.scheme.trim().is_empty()
                || spec.extension.trim().is_empty()
                || spec.scheme.chars().any(char::is_control)
                || spec.extension.chars().any(char::is_control)
                || !spec
                    .extension
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b == b'_')
            {
                return Err(ConfigError::InvalidValue {
                    var: "ESCUREL_INGEST_VFS_EXTENSIONS",
                    value: "<invalid extension spec>".to_owned(),
                    reason: "each spec needs non-empty scheme and ASCII alphanumeric/underscore extension",
                });
            }
        }
        cfg.custom_extensions = specs;
    }

    Ok(cfg)
}

/// Build a [`LakeConfig`] from the `ESCUREL_DUCKLAKE_*` vars. The catalog
/// DSN and DATA_PATH are always required; the object-store credential set
/// is picked from the `DATA_PATH` scheme — `gs://` needs the GCS pair,
/// `s3://` needs the S3 quadruple, anything else (a local directory) needs
/// neither. Splice/shape validation (safe characters, local-dir
/// existence, secret/scheme agreement) happens later, in
/// `escurel_index::snapshot::lake::validate` — this function only decides
/// WHICH fields are required, not whether their values are well-formed.
pub(super) fn build_lake_config(env: &dyn EnvSource) -> Result<LakeConfig, ConfigError> {
    let catalog_dsn = require_lake(env, "ESCUREL_DUCKLAKE_CATALOG_DSN")?;
    let data_path = require_lake(env, "ESCUREL_DUCKLAKE_DATA_PATH")?;
    let object_store = if data_path.starts_with("gs://") {
        ObjectStoreSecret::Gcs {
            key_id: require_lake(env, "ESCUREL_DUCKLAKE_GCS_KEY_ID")?,
            secret: require_lake(env, "ESCUREL_DUCKLAKE_GCS_SECRET")?,
        }
    } else if data_path.starts_with("s3://") {
        let use_ssl = match env.get("ESCUREL_DUCKLAKE_S3_USE_SSL") {
            Some(raw) => matches!(
                raw.trim().to_ascii_lowercase().as_str(),
                "true" | "1" | "yes" | "on"
            ),
            None => true,
        };
        ObjectStoreSecret::S3 {
            endpoint: require_lake(env, "ESCUREL_DUCKLAKE_S3_ENDPOINT")?,
            access_key_id: require_lake(env, "ESCUREL_DUCKLAKE_S3_ACCESS_KEY_ID")?,
            secret_access_key: require_lake(env, "ESCUREL_DUCKLAKE_S3_SECRET_ACCESS_KEY")?,
            region: env
                .get("ESCUREL_DUCKLAKE_S3_REGION")
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| "us-east-1".to_owned()),
            use_ssl,
        }
    } else if data_path.starts_with("gdrive://") {
        ObjectStoreSecret::Gdrive {
            drive_id: require_lake(env, "ESCUREL_DUCKLAKE_GDRIVE_DRIVE_ID")?,
            // Read/write, unlike the extension's `drive.readonly` default:
            // a lake that cannot be written to is not a lake.
            scope: env
                .get("ESCUREL_DUCKLAKE_GDRIVE_SCOPE")
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| "https://www.googleapis.com/auth/drive".to_owned()),
            extension_path: env
                .get("ESCUREL_DUCKLAKE_GDRIVE_EXTENSION")
                .filter(|v| !v.is_empty()),
            permanent_delete: env
                .get("ESCUREL_DUCKLAKE_GDRIVE_PERMANENT_DELETE")
                .is_some_and(|raw| {
                    matches!(
                        raw.trim().to_ascii_lowercase().as_str(),
                        "true" | "1" | "yes" | "on"
                    )
                }),
        }
    } else {
        ObjectStoreSecret::None
    };
    Ok(LakeConfig {
        catalog_dsn,
        data_path,
        object_store,
    })
}

impl EscurelConfig {
    pub(super) async fn build_lane_store(&self) -> Result<Arc<dyn LaneStore>, ConfigError> {
        match self.storage_backend {
            StorageBackend::Fs => {
                let store = FsStore::new(self.data_dir.clone());
                // A write killed between its temp file and the rename leaves `<page>.md.tmp`
                // behind. Nothing is writing yet: sweep and report.
                match store.sweep_orphan_temp_files(&self.tenant) {
                    Ok(0) => {}
                    Ok(n) => tracing::warn!(
                        target: "escurel",
                        tenant = %self.tenant,
                        swept = n,
                        "removed {n} orphan *.md.tmp file(s) a killed write left in the lane"
                    ),
                    Err(e) => tracing::warn!(
                        target: "escurel", error = %e, "could not sweep orphan temp files"
                    ),
                }
                Ok(Arc::new(store))
            }
            StorageBackend::S3 => self.build_s3_store().await,
            StorageBackend::Gcs => self.build_gcs_store().await,
            StorageBackend::DuckVfs => self.build_duckvfs_store(),
        }
    }

    #[cfg(feature = "s3")]
    async fn build_s3_store(&self) -> Result<Arc<dyn LaneStore>, ConfigError> {
        let s3 = self.s3.as_ref().ok_or(ConfigError::MissingStorageField {
            var: "ESCUREL_STORAGE_S3_BUCKET",
            backend: "s3",
        })?;
        let store = escurel_storage::S3Store::new(escurel_storage::S3StoreConfig {
            bucket: s3.bucket.clone(),
            prefix: s3.prefix.clone(),
            endpoint_url: s3.endpoint.clone(),
            region: s3.region.clone(),
            access_key_id: s3.access_key_id.clone(),
            secret_access_key: s3.secret_access_key.clone(),
        })
        .await
        .map_err(|e| ConfigError::InvalidValue {
            var: "ESCUREL_STORAGE_S3_ENDPOINT",
            value: e.to_string(),
            reason: "failed to build S3 client",
        })?;
        Ok(Arc::new(store))
    }

    #[cfg(not(feature = "s3"))]
    async fn build_s3_store(&self) -> Result<Arc<dyn LaneStore>, ConfigError> {
        // Was `EmbedderFeatureDisabled`, which told the operator their
        // EMBEDDING PROVIDER was misconfigured when in fact the binary was
        // built without the storage backend they selected.
        Err(ConfigError::StorageFeatureDisabled {
            backend: "s3",
            feature: "s3",
        })
    }

    #[cfg(feature = "gcs")]
    async fn build_gcs_store(&self) -> Result<Arc<dyn LaneStore>, ConfigError> {
        let gcs = self.gcs.as_ref().ok_or(ConfigError::MissingStorageField {
            var: "ESCUREL_STORAGE_GCS_BUCKET",
            backend: "gcs",
        })?;
        let store = escurel_storage::GcsStore::new(escurel_storage::GcsStoreConfig {
            bucket: gcs.bucket.clone(),
            prefix: gcs.prefix.clone(),
            credentials_path: gcs.credentials_path.clone(),
            endpoint: gcs.endpoint.clone(),
        })
        .await
        .map_err(|e| ConfigError::InvalidValue {
            var: "ESCUREL_STORAGE_GCS_BUCKET",
            value: e.to_string(),
            reason: "failed to build GCS client",
        })?;
        Ok(Arc::new(store))
    }

    #[cfg(not(feature = "gcs"))]
    async fn build_gcs_store(&self) -> Result<Arc<dyn LaneStore>, ConfigError> {
        Err(ConfigError::StorageFeatureDisabled {
            backend: "gcs",
            feature: "gcs",
        })
    }

    // Not `async`, unlike the S3/GCS builders: constructing the store opens
    // an in-memory DuckDB and registers a secret, neither of which touches
    // the network. A bad credential surfaces on first use.
    #[cfg(feature = "duckvfs")]
    fn build_duckvfs_store(&self) -> Result<Arc<dyn LaneStore>, ConfigError> {
        let cfg = self
            .duckvfs
            .as_ref()
            .ok_or(ConfigError::MissingStorageField {
                var: "ESCUREL_STORAGE_DUCKVFS_ROOT",
                backend: "duckvfs",
            })?;
        let store = escurel_storage::DuckVfsStore::new(&escurel_storage::DuckVfsStoreConfig {
            root: cfg.root.clone(),
            extension_path: cfg.extension_path.clone(),
            extension_repo: cfg.extension_repo.clone(),
            drive_id: cfg.drive_id.clone(),
            drive_scope: cfg.drive_scope.clone(),
            sharepoint: cfg.sharepoint.clone(),
        })
        .map_err(|e| ConfigError::InvalidValue {
            var: "ESCUREL_STORAGE_DUCKVFS_ROOT",
            value: e.to_string(),
            reason: "failed to open the DuckDB VFS store",
        })?;
        // One transient Drive error must not fail a boot that touches hundreds of lane objects.
        Ok(Arc::new(escurel_storage::RetryingStore::new(
            Arc::new(store),
            cfg.retry,
        )))
    }

    #[cfg(not(feature = "duckvfs"))]
    fn build_duckvfs_store(&self) -> Result<Arc<dyn LaneStore>, ConfigError> {
        Err(ConfigError::StorageFeatureDisabled {
            backend: "duckvfs",
            feature: "duckvfs",
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;
    use std::path::PathBuf;

    use crate::config::{ConfigError, EscurelConfig};

    fn cfg_from(pairs: &[(&str, &str)]) -> Result<EscurelConfig, ConfigError> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        EscurelConfig::from_source(&move |k: &str| map.get(k).cloned())
    }

    #[test]
    fn vfs_ingest_config_parses_env_and_inherits_storage_settings() {
        let cfg = cfg_from(&[
            ("ESCUREL_MODE", "local"),
            ("ESCUREL_SQL_FILE_DIRS", "/tmp/a:/tmp/b"),
            ("ESCUREL_SQL_OBJECT_PREFIXES", "s3://bucket/base"),
            (
                "ESCUREL_INGEST_VFS_ALLOWED_PREFIXES",
                "s3://bucket/base/,gs://other/docs/",
            ),
            ("ESCUREL_INGEST_VFS_ALLOW_UNSIGNED", "true"),
            ("ESCUREL_INGEST_VFS_EXTENSION_REPO", "community"),
            (
                "ESCUREL_INGEST_VFS_GDRIVE_EXTENSION_PATH",
                "/opt/gdrive.duckdb_extension",
            ),
            (
                "ESCUREL_INGEST_VFS_SHAREPOINT_EXTENSION_PATH",
                "/opt/sharepoint.duckdb_extension",
            ),
            (
                "ESCUREL_INGEST_VFS_EXTENSIONS",
                r#"[{"scheme":"box","extension":"boxfs","repo":"community"}]"#,
            ),
            ("ESCUREL_STORAGE_BACKEND", "s3"),
            ("ESCUREL_STORAGE_S3_BUCKET", "b"),
            ("ESCUREL_STORAGE_S3_ENDPOINT", "http://127.0.0.1:9000/"),
            ("ESCUREL_STORAGE_S3_REGION", "eu-central-1"),
            ("ESCUREL_STORAGE_S3_ACCESS_KEY_ID", "ak"),
            ("ESCUREL_STORAGE_S3_SECRET_ACCESS_KEY", "sk-secret"),
        ])
        .unwrap();
        let vfs = &cfg.vfs_ingest;
        assert_eq!(
            vfs.allowed_file_dirs,
            vec![PathBuf::from("/tmp/a"), PathBuf::from("/tmp/b")]
        );
        assert!(
            vfs.allowed_prefixes
                .contains(&"s3://bucket/base/".to_owned())
        );
        assert!(
            vfs.allowed_prefixes
                .contains(&"gs://other/docs/".to_owned())
        );
        assert_eq!(
            vfs.allowed_prefixes
                .iter()
                .filter(|p| p.as_str() == "s3://bucket/base/")
                .count(),
            1
        );
        assert!(vfs.allow_http_in_local_mode);
        assert!(vfs.allow_cloud_vfs_in_local_mode);
        assert!(vfs.allow_unsigned_extensions);
        assert_eq!(vfs.extension_repo.as_deref(), Some("community"));
        assert_eq!(
            vfs.gdrive_extension_path.as_deref(),
            Some("/opt/gdrive.duckdb_extension")
        );
        assert_eq!(
            vfs.sharepoint_extension_path.as_deref(),
            Some("/opt/sharepoint.duckdb_extension")
        );
        assert_eq!(vfs.custom_extensions.len(), 1);
        assert_eq!(vfs.custom_extensions[0].scheme, "box");
        assert_eq!(vfs.s3_endpoint.as_deref(), Some("127.0.0.1:9000"));
        assert_eq!(vfs.s3_use_ssl, Some(false));
        assert_eq!(vfs.s3_region.as_deref(), Some("eu-central-1"));
        assert!(!format!("{vfs:?}").contains("sk-secret"));
    }

    #[test]
    fn vfs_ingest_config_rejects_invalid_env_values() {
        for (k, v) in [
            ("ESCUREL_INGEST_VFS_ALLOWED_PREFIXES", "not-a-prefix"),
            ("ESCUREL_INGEST_VFS_ALLOW_UNSIGNED", "maybe"),
            ("ESCUREL_INGEST_VFS_EXTENSIONS", "{bad json"),
            (
                "ESCUREL_INGEST_VFS_EXTENSIONS",
                r#"[{"scheme":"x","extension":"bad;sql"}]"#,
            ),
        ] {
            let err = cfg_from(&[(k, v)]).unwrap_err();
            match err {
                ConfigError::InvalidValue { var, .. } => assert_eq!(var, k),
                other => panic!("expected InvalidValue for {k}, got {other:?}"),
            }
        }
    }
}
