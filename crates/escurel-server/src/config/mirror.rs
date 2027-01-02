//! Remote store mirror (`ESCUREL_MIRROR_*`) types, validation, and client builders.

use std::path::PathBuf;
use std::sync::Arc;

use serde::Deserialize;

use super::{ConfigError, EnvSource, IndexBackend, RebuildIndexOnBoot, StorageBackend};

#[derive(Debug, Default, Deserialize)]
pub(super) struct TomlMirror {
    pub(super) mode: Option<String>,
}

/// Concurrency and approval mode for the remote store mirror
/// (`ESCUREL_MIRROR_MODE`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum MirrorMode {
    /// Enterprise single-owner mode with store proposals and four-eyes approval
    /// (default, 100% backwards-compatible).
    #[default]
    FourEyes,
    /// Ownerless multi-peer sync with optimistic CAS and surfaced conflict files.
    /// Permitted ONLY when `ESCUREL_MODE=local`.
    Peer,
}

impl MirrorMode {
    /// Parse `ESCUREL_MIRROR_MODE` (`four-eyes` | `peer`).
    pub fn parse(raw: &str) -> Result<Self, &'static str> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "" | "four-eyes" | "four_eyes" => Ok(Self::FourEyes),
            "peer" => Ok(Self::Peer),
            _ => Err("expected `four-eyes` or `peer`"),
        }
    }
}

/// The remote store mirror (`ESCUREL_MIRROR_*`). Absent: the gateway keeps
/// every page in its own lane only, exactly as before.
#[derive(Debug, Clone)]
pub struct MirrorConfig {
    /// Mirror concurrency and approval mode (`ESCUREL_MIRROR_MODE`).
    pub mode: MirrorMode,
    /// The remote store client.
    pub remote: MirrorRemote,
    /// The instance kinds (skill ids) whose pages are mirrored
    /// (`ESCUREL_MIRROR_KINDS`, comma-separated). Everything else stays local.
    pub kinds: Vec<String>,
    /// The document kinds (skill ids) whose uploaded original files are
    /// written to the remote store's `originals/` folder
    /// (`ESCUREL_MIRROR_ORIGINAL_KINDS`, comma-separated; empty by default:
    /// no original leaves the gateway).
    pub original_kinds: Vec<String>,
    /// A remote version larger than this is not read; its page is recorded
    /// as a problem (`ESCUREL_MIRROR_MAX_FILE_BYTES`, default 8 MiB).
    pub max_file_bytes: u64,
    /// The remote store's account the gateway writes as
    /// (`ESCUREL_MIRROR_SERVICE_EDITOR`; the fake's own by default): never an
    /// editor of a store proposal.
    pub service_editor: Option<String>,
    /// The namespace of the remote store's accounts in the canonical identity
    /// form (`ESCUREL_MIRROR_IDENTITY_NAMESPACE`). Without it no store
    /// proposal can be accepted or filed.
    pub identity_namespace: Option<String>,
    /// Namespaces whose identity values keep their case
    /// (`ESCUREL_MIRROR_IDENTITY_CASE_SENSITIVE`, comma-separated); every
    /// other namespace's values are lowercased.
    pub identity_case_sensitive: Vec<String>,
    /// The file holding this deployment's instance id
    /// (`ESCUREL_MIRROR_INSTANCE_FILE`; `<data dir>/mirror-instance-id` by
    /// default, outside every tenant directory and so outside the backup
    /// bundle). Created with a random id when missing.
    pub instance_file: Option<PathBuf>,
    /// How often the sync job reads the remote store's change feed
    /// (`ESCUREL_MIRROR_SYNC_SECS`, default 60; `0` turns it off).
    pub sync_every: Option<std::time::Duration>,
    /// How long a direct edit stands still before it is filed
    /// (`ESCUREL_MIRROR_SETTLE_SECS`, default 300).
    pub settle: std::time::Duration,
    /// The identity directory asked before a store proposal nobody filed is
    /// accepted (`ESCUREL_MIRROR_DIRECTORY_URL` and
    /// `ESCUREL_MIRROR_DIRECTORY_TOKEN_FILE`, both or neither).
    pub directory: Option<MirrorDirectory>,
}

/// `ESCUREL_MIRROR_DIRECTORY_*` ([`crate::store_directory`]).
#[derive(Debug, Clone)]
pub struct MirrorDirectory {
    pub url: String,
    pub token_file: PathBuf,
}

/// Which remote store client the mirror uses (`ESCUREL_MIRROR_REMOTE`).
#[derive(Debug, Clone)]
pub enum MirrorRemote {
    /// The in-process fake with versions, keeping its state in a directory
    /// (`ESCUREL_MIRROR_FAKE_DIR`). For tests and local trials only.
    /// `hold` (`ESCUREL_MIRROR_FAKE_HOLD`) names a step of the write sequence
    /// at which every write stops for good after writing a marker file, so a
    /// test can kill the process there.
    Fake { dir: PathBuf, hold: Option<String> },
    /// A folder of a shared drive through the Google Drive API, signed in
    /// as a service account (`ESCUREL_MIRROR_DRIVE_*`; build feature
    /// `drive-store`). Pages are held with their fields in a fenced `yaml`
    /// block (the fenced-fields codec).
    Drive {
        /// The shared drive (`ESCUREL_MIRROR_DRIVE_ID`).
        drive_id: String,
        /// The mirrored folder (`ESCUREL_MIRROR_DRIVE_FOLDER_ID`; the
        /// drive's root by default).
        folder_id: String,
        /// The service account's JSON key file
        /// (`ESCUREL_MIRROR_DRIVE_KEY_FILE`, mode 600).
        key_file: PathBuf,
        /// Another API base URL (`ESCUREL_MIRROR_DRIVE_API_BASE`; tests).
        api_base: Option<String>,
    },
    /// A document library reached through Microsoft Graph
    /// (`ESCUREL_MIRROR_GRAPH_*`; feature `graph-store`).
    Graph(GraphRemote),
}

/// The settings of `ESCUREL_MIRROR_REMOTE=graph`. No secret is held here:
/// the private key stays in its file and is read when the client signs in.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GraphRemote {
    /// Directory (tenant) id, a GUID; also part of every editor identity.
    pub tenant_id: String,
    /// The app registration's client id.
    pub client_id: String,
    /// The document library's drive id.
    pub drive_id: String,
    /// The folder in the drive the pages are mirrored to; `{tenant}` is
    /// replaced by the escurel tenant.
    pub folder: String,
    /// PEM file with the app's certificate (empty when a client secret is
    /// configured instead).
    pub certificate_file: PathBuf,
    /// PEM file with the certificate's private key (may be the same file;
    /// empty with a client secret).
    pub private_key_file: PathBuf,
    /// File with the app's client secret
    /// (`ESCUREL_MIRROR_GRAPH_CLIENT_SECRET_FILE`), instead of the
    /// certificate. Exactly one of the two; a certificate is recommended
    /// for production.
    pub client_secret_file: Option<PathBuf>,
    /// Graph base URL (`ESCUREL_MIRROR_GRAPH_URL`), for tests and other
    /// clouds; `None`: the public endpoint.
    pub graph_url: Option<String>,
    /// Sign-in authority (`ESCUREL_MIRROR_GRAPH_LOGIN_URL`); `None`: the
    /// public one.
    pub login_url: Option<String>,
}

/// The step names `ESCUREL_MIRROR_FAKE_HOLD` accepts.
pub const MIRROR_HOLD_STEPS: [&str; 13] = [
    "after-reserve",
    "remote-before-apply",
    "remote-after-apply",
    "after-remote",
    "after-working-copy",
    "after-decide",
    "sync-observed",
    "sync-noted",
    "marker-claimed",
    "probe-created",
    "marker-created",
    "seed-created",
    "original-recorded",
];

/// Open the mirror of `tenant` with the configured remote store client.
pub(super) fn build_mirror(
    cfg: &MirrorConfig,
    tenant_dir: &std::path::Path,
    tenant: &str,
) -> Result<Arc<escurel_mirror::Mirror>, ConfigError> {
    use escurel_mirror::{Mirror, MirrorOptions, MirrorScope, MirrorStep};
    use escurel_storage::remote::fake::{FakeRemoteStore, HoldPoint};
    let open_err = |reason: &'static str| ConfigError::InvalidValue {
        var: "ESCUREL_MIRROR_REMOTE",
        value: "fake".to_owned(),
        reason,
    };
    let scope = MirrorScope::new(cfg.kinds.iter().cloned())
        .with_original_kinds(cfg.original_kinds.iter().cloned());
    match &cfg.remote {
        MirrorRemote::Drive { .. } => build_drive_mirror(cfg, tenant_dir, tenant, scope),
        MirrorRemote::Fake { dir, hold } => {
            let remote = FakeRemoteStore::open_dir(dir.clone())
                .map_err(|_| open_err("the fake remote store directory cannot be opened"))?;
            let marker = |step: &str| dir.join(format!("held-{step}"));
            match hold.as_deref() {
                Some("remote-before-apply") => {
                    remote.park_at(HoldPoint::BeforeApply, marker("remote-before-apply"));
                }
                Some("remote-after-apply") => {
                    remote.park_at(HoldPoint::AfterApply, marker("remote-after-apply"));
                }
                _ => {}
            }
            let mut mirror = Mirror::open(
                tenant_dir,
                tenant,
                scope,
                Arc::new(remote),
                MirrorOptions {
                    max_remote_bytes: cfg.max_file_bytes,
                    service_editor: Some(
                        cfg.service_editor
                            .clone()
                            .unwrap_or_else(|| FakeRemoteStore::SERVICE_EDITOR.to_owned()),
                    ),
                    identity_namespace: cfg.identity_namespace.clone(),
                    identity_rules: escurel_mirror::IdentityRules::with_case_sensitive(
                        &cfg.identity_case_sensitive,
                    ),
                    instance_id: Some(mirror_instance_id(cfg, tenant_dir)?),
                    settle: cfg.settle,
                    ..MirrorOptions::default()
                },
            )
            .map_err(|_| open_err("the mirror's ledger cannot be opened"))?;
            if let Some(at) = hold.as_deref().and_then(MirrorStep::parse) {
                let marker = marker(at.as_str());
                mirror = mirror.with_hook(Arc::new(move |step| {
                    let marker = marker.clone();
                    Box::pin(async move {
                        if step == at {
                            let _ = std::fs::write(&marker, step.as_str());
                            std::future::pending::<()>().await;
                        }
                    })
                }));
            }
            tracing::warn!(
                target: "escurel",
                kinds = ?cfg.kinds,
                "mirroring pages to the FAKE remote store (ESCUREL_MIRROR_REMOTE=fake): for tests only"
            );
            Ok(Arc::new(mirror))
        }
        MirrorRemote::Graph(graph) => graph_mirror(cfg, graph, tenant_dir, tenant, scope),
    }
}

/// The remote store client of `cfg` for `tenant`, without a mirror: no
/// ledger is opened and nothing is claimed (`escurel-server store-check`).
///
/// # Errors
///
/// The client cannot be built (a key file, a build without the client).
pub fn mirror_remote_client(
    cfg: &MirrorConfig,
    tenant: &str,
) -> Result<Arc<dyn escurel_storage::RemoteStore>, ConfigError> {
    match &cfg.remote {
        MirrorRemote::Fake { dir, .. } => {
            escurel_storage::remote::fake::FakeRemoteStore::open_dir(dir.clone())
                .map(|r| Arc::new(r) as Arc<dyn escurel_storage::RemoteStore>)
                .map_err(|_| ConfigError::InvalidValue {
                    var: "ESCUREL_MIRROR_FAKE_DIR",
                    value: dir.display().to_string(),
                    reason: "the fake remote store directory cannot be opened",
                })
        }
        MirrorRemote::Graph(graph) => graph_remote_client(cfg, graph, tenant),
        MirrorRemote::Drive { .. } => drive_remote_client(cfg),
    }
}

#[cfg(feature = "graph-store")]
fn graph_remote_client(
    cfg: &MirrorConfig,
    graph: &GraphRemote,
    tenant: &str,
) -> Result<Arc<dyn escurel_storage::RemoteStore>, ConfigError> {
    Ok(Arc::new(graph_client(cfg, graph, tenant)?.0))
}

#[cfg(not(feature = "graph-store"))]
fn graph_remote_client(
    _cfg: &MirrorConfig,
    _graph: &GraphRemote,
    _tenant: &str,
) -> Result<Arc<dyn escurel_storage::RemoteStore>, ConfigError> {
    Err(ConfigError::InvalidValue {
        var: "ESCUREL_MIRROR_REMOTE",
        value: "graph".to_owned(),
        reason: "this build has no Graph client (build escurel-server with --features graph-store)",
    })
}

#[cfg(feature = "drive-store")]
fn drive_remote_client(
    cfg: &MirrorConfig,
) -> Result<Arc<dyn escurel_storage::RemoteStore>, ConfigError> {
    Ok(Arc::new(drive_client(cfg)?))
}

#[cfg(not(feature = "drive-store"))]
fn drive_remote_client(
    _cfg: &MirrorConfig,
) -> Result<Arc<dyn escurel_storage::RemoteStore>, ConfigError> {
    Err(ConfigError::InvalidValue {
        var: "ESCUREL_MIRROR_REMOTE",
        value: "drive".to_owned(),
        reason: "this build has no shared drive client (build feature `drive-store`)",
    })
}

/// This deployment's instance id as `escurel-server store-check` sees it:
/// read from `ESCUREL_MIRROR_INSTANCE_FILE` (or `<data_dir>/mirror-instance-id`),
/// never made. `Ok(None)`: no file (or an empty one), so no instance yet.
///
/// # Errors
///
/// The file exists but cannot be read.
pub fn mirror_instance_id_if_any(
    cfg: &MirrorConfig,
    data_dir: &std::path::Path,
) -> Result<Option<String>, ConfigError> {
    let path = cfg
        .instance_file
        .clone()
        .unwrap_or_else(|| data_dir.join("mirror-instance-id"));
    match std::fs::read_to_string(&path) {
        Ok(raw) => Ok(Some(raw.trim().to_owned()).filter(|id| !id.is_empty())),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err(ConfigError::InvalidValue {
            var: "ESCUREL_MIRROR_INSTANCE_FILE",
            value: path.display().to_string(),
            reason: "the instance id file cannot be read",
        }),
    }
}

/// The mirror of `tenant` over the Graph client. Signs in on first use, not
/// here: an unreachable store does not stop the start.
#[cfg(feature = "graph-store")]
fn graph_mirror(
    cfg: &MirrorConfig,
    graph: &GraphRemote,
    tenant_dir: &std::path::Path,
    tenant: &str,
    scope: escurel_mirror::MirrorScope,
) -> Result<Arc<escurel_mirror::Mirror>, ConfigError> {
    let refuse = |reason: &'static str| ConfigError::InvalidValue {
        var: "ESCUREL_MIRROR_REMOTE",
        value: "graph".to_owned(),
        reason,
    };
    let (remote, folder) = graph_client(cfg, graph, tenant)?;
    let mirror = escurel_mirror::Mirror::open(
        tenant_dir,
        tenant,
        scope,
        Arc::new(remote),
        escurel_mirror::MirrorOptions {
            max_remote_bytes: cfg.max_file_bytes,
            // The gateway's own writes carry no user id, so they have no
            // editor anyway; a configured account is honoured as well.
            service_editor: cfg.service_editor.clone(),
            identity_namespace: cfg.identity_namespace.clone(),
            identity_rules: escurel_mirror::IdentityRules::with_case_sensitive(
                &cfg.identity_case_sensitive,
            ),
            instance_id: Some(mirror_instance_id(cfg, tenant_dir)?),
            settle: cfg.settle,
            ..escurel_mirror::MirrorOptions::default()
        },
    )
    .map_err(|_| refuse("the mirror's ledger cannot be opened"))?;
    tracing::info!(
        target: "escurel",
        kinds = ?cfg.kinds,
        folder = %folder,
        "mirroring pages to a document library through Microsoft Graph"
    );
    Ok(Arc::new(mirror))
}

/// The Graph client of `cfg` for `tenant`, and its folder. Signs in on
/// first use, not here.
#[cfg(feature = "graph-store")]
fn graph_client(
    cfg: &MirrorConfig,
    graph: &GraphRemote,
    tenant: &str,
) -> Result<(escurel_storage::remote::graph::GraphStore, String), ConfigError> {
    use escurel_storage::remote::graph::{GraphCredentials, GraphStore, GraphStoreConfig};
    let refuse = |reason: &'static str| ConfigError::InvalidValue {
        var: "ESCUREL_MIRROR_REMOTE",
        value: "graph".to_owned(),
        reason,
    };
    let folder = graph.folder.replace("{tenant}", tenant);
    let mut store = GraphStoreConfig::new(
        GraphCredentials {
            tenant_id: graph.tenant_id.clone(),
            client_id: graph.client_id.clone(),
            certificate_file: graph.certificate_file.clone(),
            private_key_file: graph.private_key_file.clone(),
            client_secret_file: graph.client_secret_file.clone(),
        },
        graph.drive_id.clone(),
        folder.clone(),
    );
    if let Some(url) = &graph.graph_url {
        store.graph_url = url.clone();
    }
    if let Some(url) = &graph.login_url {
        store.login_url = url.clone();
    }
    store.identity_namespace = cfg.identity_namespace.clone();
    store.max_read_bytes = cfg.max_file_bytes;
    let remote = GraphStore::new(store).map_err(|_| refuse("the Graph client cannot be built"))?;
    Ok((remote, folder))
}

/// Refused at configuration already ([`graph_remote`]).
#[cfg(not(feature = "graph-store"))]
fn graph_mirror(
    _cfg: &MirrorConfig,
    _graph: &GraphRemote,
    _tenant_dir: &std::path::Path,
    _tenant: &str,
    _scope: escurel_mirror::MirrorScope,
) -> Result<Arc<escurel_mirror::Mirror>, ConfigError> {
    Err(ConfigError::InvalidValue {
        var: "ESCUREL_MIRROR_REMOTE",
        value: "graph".to_owned(),
        reason: "this build has no Graph client (build escurel-server with --features graph-store)",
    })
}

/// Open the mirror of `tenant` on a shared drive (`ESCUREL_MIRROR_REMOTE=drive`).
#[cfg(feature = "drive-store")]
fn build_drive_mirror(
    cfg: &MirrorConfig,
    tenant_dir: &std::path::Path,
    tenant: &str,
    scope: escurel_mirror::MirrorScope,
) -> Result<Arc<escurel_mirror::Mirror>, ConfigError> {
    use escurel_mirror::{FencedFieldsCodec, Mirror, MirrorOptions};
    let MirrorRemote::Drive {
        drive_id,
        folder_id,
        ..
    } = &cfg.remote
    else {
        unreachable!("called for the drive remote only");
    };
    let refuse = |reason: &'static str| ConfigError::InvalidValue {
        var: "ESCUREL_MIRROR_REMOTE",
        value: "drive".to_owned(),
        reason,
    };
    let store = drive_client(cfg)?;
    let service_editor = store.service_editor().to_owned();
    let mirror = Mirror::open(
        tenant_dir,
        tenant,
        scope,
        Arc::new(store),
        MirrorOptions {
            max_remote_bytes: cfg.max_file_bytes,
            service_editor: Some(service_editor.clone()),
            identity_namespace: cfg.identity_namespace.clone(),
            identity_rules: escurel_mirror::IdentityRules::with_case_sensitive(
                &cfg.identity_case_sensitive,
            ),
            codec: Arc::new(FencedFieldsCodec),
            instance_id: Some(mirror_instance_id(cfg, tenant_dir)?),
            settle: cfg.settle,
            ..MirrorOptions::default()
        },
    )
    .map_err(|_| refuse("the mirror's ledger cannot be opened"))?;
    tracing::info!(
        target: "escurel",
        kinds = ?cfg.kinds,
        drive_id = %drive_id,
        folder_id = %folder_id,
        service_editor = %service_editor,
        "mirroring pages to a shared drive"
    );
    Ok(Arc::new(mirror))
}

/// The shared drive client of `cfg` (`ESCUREL_MIRROR_REMOTE=drive`). Signs in
/// on first use, not here.
#[cfg(feature = "drive-store")]
fn drive_client(
    cfg: &MirrorConfig,
) -> Result<escurel_storage::remote::drive::DriveStore, ConfigError> {
    use escurel_storage::remote::drive::{DriveConfig, DriveStore};
    let MirrorRemote::Drive {
        drive_id,
        folder_id,
        key_file,
        api_base,
    } = &cfg.remote
    else {
        unreachable!("called for the drive remote only");
    };
    let refuse = |reason: &'static str| ConfigError::InvalidValue {
        var: "ESCUREL_MIRROR_REMOTE",
        value: "drive".to_owned(),
        reason,
    };
    let namespace = cfg
        .identity_namespace
        .clone()
        .ok_or_else(|| refuse("needs ESCUREL_MIRROR_IDENTITY_NAMESPACE"))?;
    let mut drive = DriveConfig::new(drive_id, folder_id, key_file, namespace);
    drive.service_editor.clone_from(&cfg.service_editor);
    if let Some(base) = api_base {
        drive.api_base = base.trim_end_matches('/').to_owned();
    }
    let store = DriveStore::open(drive).map_err(|e| {
        // The error names the file and what is wrong with it, never its content.
        tracing::error!(target: "escurel", error = %e, "the shared drive client cannot be set up");
        refuse(
            "the shared drive client cannot be set up (key file, identity namespace or service \
             editor; see the log)",
        )
    })?;
    Ok(store)
}

/// Without the `drive-store` feature there is no client for a shared drive.
#[cfg(not(feature = "drive-store"))]
fn build_drive_mirror(
    _cfg: &MirrorConfig,
    _tenant_dir: &std::path::Path,
    _tenant: &str,
    _scope: escurel_mirror::MirrorScope,
) -> Result<Arc<escurel_mirror::Mirror>, ConfigError> {
    Err(ConfigError::InvalidValue {
        var: "ESCUREL_MIRROR_REMOTE",
        value: "drive".to_owned(),
        reason: "this build has no shared drive client (build feature `drive-store`)",
    })
}

/// The rest of the configuration a remote store mirror depends on.
pub(super) struct MirrorPreconditions {
    pub(super) server_mode: crate::local_mode::ServerMode,
    pub(super) mirror_mode: MirrorMode,
    pub(super) storage_backend: StorageBackend,
    pub(super) index_backend: IndexBackend,
    pub(super) rebuild_index_on_boot: RebuildIndexOnBoot,
    /// A token verifier is configured (`ESCUREL_AUTH_OIDC_ISSUER`).
    pub(super) verifier: bool,
    pub(super) write_acl: crate::WriteAclMode,
}

/// `ESCUREL_MIRROR_*`, with the combinations the mirror cannot work with
/// refused: a lane that is not the local filesystem (the older remote lanes
/// write unconditionally), the DuckLake index, dropping the index on every
/// boot, and (in `four-eyes` mode) a gateway that does not verify tokens or
/// does not enforce the write ACL (pages written by anyone would land in a
/// store other people read and edit).
pub(super) fn mirror_config(
    env: &dyn EnvSource,
    pre: MirrorPreconditions,
) -> Result<Option<MirrorConfig>, ConfigError> {
    let MirrorPreconditions {
        server_mode,
        mirror_mode,
        storage_backend,
        index_backend,
        rebuild_index_on_boot,
        verifier,
        write_acl,
    } = pre;
    if mirror_mode == MirrorMode::Peer && server_mode == crate::local_mode::ServerMode::Server {
        return Err(ConfigError::InvalidValue {
            var: "ESCUREL_MIRROR_MODE",
            value: "peer".to_owned(),
            reason: "peer mirror mode is only permitted when ESCUREL_MODE=local (refused in ESCUREL_MODE=server)",
        });
    }
    let Some(remote) = env
        .get("ESCUREL_MIRROR_REMOTE")
        .map(|v| v.trim().to_ascii_lowercase())
        .filter(|v| !v.is_empty() && v != "none")
    else {
        return Ok(None);
    };
    let refuse = |reason: &'static str| ConfigError::InvalidValue {
        var: "ESCUREL_MIRROR_REMOTE",
        value: remote.clone(),
        reason,
    };
    if storage_backend != StorageBackend::Fs {
        return Err(refuse(
            "a remote store mirror needs ESCUREL_STORAGE_BACKEND=fs",
        ));
    }
    if index_backend != IndexBackend::SingleFile {
        return Err(refuse(
            "a remote store mirror needs ESCUREL_INDEX_BACKEND=single-file",
        ));
    }
    if rebuild_index_on_boot == RebuildIndexOnBoot::Always {
        return Err(refuse(
            "a remote store mirror cannot run with ESCUREL_REBUILD_INDEX_ON_BOOT=always",
        ));
    }
    if mirror_mode == MirrorMode::FourEyes {
        if !verifier {
            return Err(refuse(
                "a remote store mirror needs a token verifier (ESCUREL_AUTH_OIDC_ISSUER)",
            ));
        }
        if write_acl != crate::WriteAclMode::Enforce {
            return Err(refuse(
                "a remote store mirror needs ESCUREL_WRITE_ACL=enforce",
            ));
        }
    }
    mirror_settings(env, &remote, mirror_mode).map(Some)
}

/// `ESCUREL_MIRROR_*` alone, without the rest of the gateway's configuration
/// (`escurel-server store-check`): `None` when `ESCUREL_MIRROR_REMOTE` is
/// unset or `none`.
///
/// # Errors
///
/// A `ESCUREL_MIRROR_*` value is refused.
pub fn mirror_config_alone(env: &dyn EnvSource) -> Result<Option<MirrorConfig>, ConfigError> {
    let server_mode_raw = env
        .get("ESCUREL_MODE")
        .unwrap_or_else(|| "server".to_owned());
    let server_mode = crate::local_mode::ServerMode::parse(&server_mode_raw).map_err(|reason| {
        ConfigError::InvalidValue {
            var: "ESCUREL_MODE",
            value: server_mode_raw,
            reason,
        }
    })?;
    let mirror_mode_raw = env
        .get("ESCUREL_MIRROR_MODE")
        .unwrap_or_else(|| "four-eyes".to_owned());
    let mirror_mode =
        MirrorMode::parse(&mirror_mode_raw).map_err(|reason| ConfigError::InvalidValue {
            var: "ESCUREL_MIRROR_MODE",
            value: mirror_mode_raw,
            reason,
        })?;
    if mirror_mode == MirrorMode::Peer && server_mode == crate::local_mode::ServerMode::Server {
        return Err(ConfigError::InvalidValue {
            var: "ESCUREL_MIRROR_MODE",
            value: "peer".to_owned(),
            reason: "peer mirror mode is only permitted when ESCUREL_MODE=local (refused in ESCUREL_MODE=server)",
        });
    }
    match env
        .get("ESCUREL_MIRROR_REMOTE")
        .map(|v| v.trim().to_ascii_lowercase())
        .filter(|v| !v.is_empty() && v != "none")
    {
        Some(remote) => mirror_settings(env, &remote, mirror_mode).map(Some),
        None => Ok(None),
    }
}

/// The `ESCUREL_MIRROR_*` settings of the remote store `remote`.
fn mirror_settings(
    env: &dyn EnvSource,
    remote: &str,
    mode: MirrorMode,
) -> Result<MirrorConfig, ConfigError> {
    let refuse = |reason: &'static str| ConfigError::InvalidValue {
        var: "ESCUREL_MIRROR_REMOTE",
        value: remote.to_owned(),
        reason,
    };
    let kinds: Vec<String> = env
        .get("ESCUREL_MIRROR_KINDS")
        .unwrap_or_default()
        .split(',')
        .map(|k| k.trim().to_owned())
        .filter(|k| !k.is_empty())
        .collect();
    if kinds.is_empty() {
        return Err(ConfigError::InvalidValue {
            var: "ESCUREL_MIRROR_KINDS",
            value: String::new(),
            reason: "name the mirrored instance kinds (comma-separated skill ids)",
        });
    }
    let original_kinds: Vec<String> = env
        .get("ESCUREL_MIRROR_ORIGINAL_KINDS")
        .unwrap_or_default()
        .split(',')
        .map(|k| k.trim().to_owned())
        .filter(|k| !k.is_empty())
        .collect();
    // Parsed like `ESCUREL_MIRROR_KINDS`; a name that cannot be a skill id
    // would never match a page, so it is refused rather than ignored.
    if let Some(bad) = original_kinds
        .iter()
        .find(|k| k.contains(['/', '\\', '@']) || k.chars().any(char::is_whitespace))
    {
        return Err(ConfigError::InvalidValue {
            var: "ESCUREL_MIRROR_ORIGINAL_KINDS",
            value: bad.clone(),
            reason: "expected skill ids (no `/`, `\\`, `@` or blanks), comma-separated",
        });
    }
    // A kind is mirrored as pages or has its originals written, not both: a
    // document page of a mirrored kind could not be kept outside the write
    // sequence, and the two journal operations would share its page.
    if let Some(both) = original_kinds.iter().find(|k| kinds.contains(k)) {
        return Err(ConfigError::InvalidValue {
            var: "ESCUREL_MIRROR_ORIGINAL_KINDS",
            value: both.clone(),
            reason: "a kind listed in ESCUREL_MIRROR_KINDS cannot also have its originals written",
        });
    }
    let remote = match remote {
        "fake" => {
            let dir = env
                .get("ESCUREL_MIRROR_FAKE_DIR")
                .filter(|d| !d.trim().is_empty())
                .ok_or(ConfigError::InvalidValue {
                    var: "ESCUREL_MIRROR_FAKE_DIR",
                    value: String::new(),
                    reason: "required when ESCUREL_MIRROR_REMOTE=fake",
                })?;
            let hold = env
                .get("ESCUREL_MIRROR_FAKE_HOLD")
                .filter(|h| !h.is_empty());
            if let Some(h) = &hold
                && !MIRROR_HOLD_STEPS.contains(&h.as_str())
            {
                return Err(ConfigError::InvalidValue {
                    var: "ESCUREL_MIRROR_FAKE_HOLD",
                    value: h.clone(),
                    reason: "expected one of the hold steps listed for ESCUREL_MIRROR_FAKE_HOLD",
                });
            }
            MirrorRemote::Fake {
                dir: PathBuf::from(dir),
                hold,
            }
        }
        "graph" => MirrorRemote::Graph(graph_remote(env)?),
        "drive" => {
            let required = |var: &'static str| {
                env.get(var)
                    .map(|v| v.trim().to_owned())
                    .filter(|v| !v.is_empty())
                    .ok_or(ConfigError::InvalidValue {
                        var,
                        value: String::new(),
                        reason: "required when ESCUREL_MIRROR_REMOTE=drive",
                    })
            };
            let drive_id = required("ESCUREL_MIRROR_DRIVE_ID")?;
            let key_file = PathBuf::from(required("ESCUREL_MIRROR_DRIVE_KEY_FILE")?);
            let folder_id = env
                .get("ESCUREL_MIRROR_DRIVE_FOLDER_ID")
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| drive_id.clone());
            let api_base = env
                .get("ESCUREL_MIRROR_DRIVE_API_BASE")
                .map(|v| v.trim().to_owned())
                .filter(|v| !v.is_empty());
            MirrorRemote::Drive {
                drive_id,
                folder_id,
                key_file,
                api_base,
            }
        }
        _ => {
            return Err(refuse("expected `fake`, `graph` or `drive`"));
        }
    };
    let max_file_bytes =
        match env
            .get("ESCUREL_MIRROR_MAX_FILE_BYTES")
            .filter(|v| !v.trim().is_empty())
        {
            None => escurel_mirror::DEFAULT_MAX_REMOTE_BYTES,
            Some(raw) => raw.trim().parse::<u64>().ok().filter(|n| *n > 0).ok_or(
                ConfigError::InvalidValue {
                    var: "ESCUREL_MIRROR_MAX_FILE_BYTES",
                    value: raw,
                    reason: "expected a positive number of bytes",
                },
            )?,
        };
    let service_editor = env
        .get("ESCUREL_MIRROR_SERVICE_EDITOR")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let identity_namespace = match env
        .get("ESCUREL_MIRROR_IDENTITY_NAMESPACE")
        .map(|s| s.trim().to_ascii_lowercase())
        .filter(|s| !s.is_empty())
    {
        Some(ns) if !escurel_mirror::namespace_ok(&ns) => {
            return Err(ConfigError::InvalidValue {
                var: "ESCUREL_MIRROR_IDENTITY_NAMESPACE",
                value: ns,
                reason: "expected 1 to 64 ASCII letters, digits, `.`, `_` or `-`",
            });
        }
        other => other,
    };
    if mode == MirrorMode::FourEyes
        && identity_namespace.is_none()
        && matches!(remote, MirrorRemote::Graph(_) | MirrorRemote::Drive { .. })
    {
        // Every editor would be nameless: no direct edit could be accepted.
        return Err(ConfigError::InvalidValue {
            var: "ESCUREL_MIRROR_IDENTITY_NAMESPACE",
            value: String::new(),
            reason: "required when ESCUREL_MIRROR_REMOTE is graph or drive (editors are named in it)",
        });
    }
    let identity_case_sensitive = env
        .get("ESCUREL_MIRROR_IDENTITY_CASE_SENSITIVE")
        .unwrap_or_default()
        .split(',')
        .map(|n| n.trim().to_ascii_lowercase())
        .filter(|n| !n.is_empty())
        .collect();
    let secs = |var: &'static str, default: u64| -> Result<u64, ConfigError> {
        match env.get(var).filter(|v| !v.trim().is_empty()) {
            None => Ok(default),
            Some(raw) => raw
                .trim()
                .parse::<u64>()
                .map_err(|_| ConfigError::InvalidValue {
                    var,
                    value: raw,
                    reason: "expected a whole number of seconds",
                }),
        }
    };
    let sync_secs = secs("ESCUREL_MIRROR_SYNC_SECS", 60)?;
    let settle = std::time::Duration::from_secs(secs("ESCUREL_MIRROR_SETTLE_SECS", 300)?);
    let instance_file = env
        .get("ESCUREL_MIRROR_INSTANCE_FILE")
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
        .map(PathBuf::from);
    let directory = mirror_directory(env)?;
    Ok(MirrorConfig {
        mode,
        remote,
        kinds,
        original_kinds,
        max_file_bytes,
        service_editor,
        identity_namespace,
        identity_case_sensitive,
        instance_file,
        sync_every: (sync_secs > 0).then(|| std::time::Duration::from_secs(sync_secs)),
        settle,
        directory,
    })
}

/// `ESCUREL_MIRROR_DIRECTORY_URL` and `ESCUREL_MIRROR_DIRECTORY_TOKEN_FILE`:
/// both or neither, the URL `https` (or plain `http` to a loopback or
/// private address). The token file is checked when the directory is built.
fn mirror_directory(env: &dyn EnvSource) -> Result<Option<MirrorDirectory>, ConfigError> {
    let get = |var: &str| {
        env.get(var)
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
    };
    match (
        get("ESCUREL_MIRROR_DIRECTORY_URL"),
        get("ESCUREL_MIRROR_DIRECTORY_TOKEN_FILE"),
    ) {
        (None, None) => Ok(None),
        (Some(url), Some(token_file)) => {
            if crate::store_directory::directory_url(&url).is_err() {
                return Err(ConfigError::InvalidValue {
                    var: "ESCUREL_MIRROR_DIRECTORY_URL",
                    value: url,
                    reason: "expected an https URL (plain http only to a loopback or private IP \
                             address)",
                });
            }
            Ok(Some(MirrorDirectory {
                url,
                token_file: PathBuf::from(token_file),
            }))
        }
        (Some(_), None) => Err(ConfigError::InvalidValue {
            var: "ESCUREL_MIRROR_DIRECTORY_TOKEN_FILE",
            value: String::new(),
            reason: "required with ESCUREL_MIRROR_DIRECTORY_URL",
        }),
        (None, Some(_)) => Err(ConfigError::InvalidValue {
            var: "ESCUREL_MIRROR_DIRECTORY_URL",
            value: String::new(),
            reason: "required with ESCUREL_MIRROR_DIRECTORY_TOKEN_FILE",
        }),
    }
}

/// The identity directory of `cfg`, built (its token file checked: readable,
/// not empty, mode 600).
pub(super) fn build_directory(
    cfg: &MirrorConfig,
) -> Result<Option<Arc<dyn crate::store_directory::MembershipDirectory>>, ConfigError> {
    let Some(d) = cfg.directory.as_ref() else {
        return Ok(None);
    };
    crate::store_directory::StoreDirectory::new(&d.url, &d.token_file)
        .map(|dir| Some(Arc::new(dir) as Arc<dyn crate::store_directory::MembershipDirectory>))
        .map_err(|why| {
            tracing::error!(target: "escurel", reason = %why, "the identity directory cannot be set up");
            ConfigError::InvalidValue {
                var: "ESCUREL_MIRROR_DIRECTORY_TOKEN_FILE",
                value: d.token_file.display().to_string(),
                reason: "the token file cannot be read, is empty, or can be read by other users \
                         (mode 600); see the log",
            }
        })
}

/// This deployment's instance id: read from the instance file, or made and
/// written there (mode 600) on the first start. The file lies outside every
/// tenant directory, so a restored backup of a tenant does not carry it.
fn mirror_instance_id(
    cfg: &MirrorConfig,
    tenant_dir: &std::path::Path,
) -> Result<String, ConfigError> {
    let refuse = |reason: &'static str| ConfigError::InvalidValue {
        var: "ESCUREL_MIRROR_INSTANCE_FILE",
        value: String::new(),
        reason,
    };
    let path = match &cfg.instance_file {
        Some(p) => p.clone(),
        // <data dir>/tenants/<tenant> → <data dir>/mirror-instance-id
        None => tenant_dir
            .parent()
            .and_then(std::path::Path::parent)
            .unwrap_or(tenant_dir)
            .join("mirror-instance-id"),
    };
    match std::fs::read_to_string(&path) {
        Ok(raw) if !raw.trim().is_empty() => return Ok(raw.trim().to_owned()),
        Ok(_) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(_) => return Err(refuse("the instance id file cannot be read")),
    }
    let id = ulid::Ulid::new().to_string().to_ascii_lowercase();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|_| refuse("the instance id file's directory cannot be made"))?;
    }
    // Made at once with mode 600 and only if absent: two processes that
    // start together end with one id.
    let mut open = std::fs::OpenOptions::new();
    open.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        open.mode(0o600);
    }
    match open.open(&path) {
        Ok(mut f) => {
            use std::io::Write;
            f.write_all(format!("{id}\n").as_bytes())
                .and_then(|()| f.sync_all())
                .map_err(|_| refuse("the instance id file cannot be written"))?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
            return std::fs::read_to_string(&path)
                .ok()
                .map(|raw| raw.trim().to_owned())
                .filter(|raw| !raw.is_empty())
                .ok_or_else(|| refuse("the instance id file cannot be read"));
        }
        Err(_) => return Err(refuse("the instance id file cannot be written")),
    }
    tracing::info!(target: "escurel", path = %path.display(), "mirror: made this deployment's instance id");
    Ok(id)
}

/// `ESCUREL_MIRROR_GRAPH_*`: every setting present, the tenant a GUID, and
/// a build that has the client.
fn graph_remote(env: &dyn EnvSource) -> Result<GraphRemote, ConfigError> {
    let required = |var: &'static str| {
        env.get(var)
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
            .ok_or(ConfigError::InvalidValue {
                var,
                value: String::new(),
                reason: "required when ESCUREL_MIRROR_REMOTE=graph",
            })
    };
    let optional = |var: &'static str| {
        env.get(var)
            .map(|v| v.trim().trim_end_matches('/').to_owned())
            .filter(|v| !v.is_empty())
    };
    let tenant_id = required("ESCUREL_MIRROR_GRAPH_TENANT_ID")?;
    let guid = tenant_id.len() == 36
        && tenant_id.char_indices().all(|(i, c)| {
            if matches!(i, 8 | 13 | 18 | 23) {
                c == '-'
            } else {
                c.is_ascii_hexdigit()
            }
        });
    if !guid {
        return Err(ConfigError::InvalidValue {
            var: "ESCUREL_MIRROR_GRAPH_TENANT_ID",
            value: tenant_id,
            reason: "expected the directory (tenant) id, a GUID",
        });
    }
    let folder = required("ESCUREL_MIRROR_GRAPH_FOLDER")?
        .trim_matches('/')
        .to_owned();
    if folder.is_empty()
        || folder
            .split('/')
            .any(|s| s.is_empty() || s == "." || s == "..")
    {
        return Err(ConfigError::InvalidValue {
            var: "ESCUREL_MIRROR_GRAPH_FOLDER",
            value: folder,
            reason: "expected a folder path like `escurel/{tenant}` (not the drive's root)",
        });
    }
    // Exactly one way to sign in: a certificate and its key (recommended
    // for production), or a client secret.
    let client_secret_file = optional("ESCUREL_MIRROR_GRAPH_CLIENT_SECRET_FILE").map(PathBuf::from);
    let (certificate_file, private_key_file) = match &client_secret_file {
        Some(_) => {
            for var in [
                "ESCUREL_MIRROR_GRAPH_CERT_FILE",
                "ESCUREL_MIRROR_GRAPH_KEY_FILE",
            ] {
                if let Some(value) = optional(var) {
                    return Err(ConfigError::InvalidValue {
                        var,
                        value,
                        reason: "a client secret file is configured too; configure either the \
                                 certificate and its key or the client secret, not both",
                    });
                }
            }
            (PathBuf::new(), PathBuf::new())
        }
        None => (
            PathBuf::from(required("ESCUREL_MIRROR_GRAPH_CERT_FILE")?),
            PathBuf::from(required("ESCUREL_MIRROR_GRAPH_KEY_FILE")?),
        ),
    };
    let graph = GraphRemote {
        tenant_id,
        client_id: required("ESCUREL_MIRROR_GRAPH_CLIENT_ID")?,
        drive_id: required("ESCUREL_MIRROR_GRAPH_DRIVE_ID")?,
        folder,
        certificate_file,
        private_key_file,
        client_secret_file,
        graph_url: optional("ESCUREL_MIRROR_GRAPH_URL"),
        login_url: optional("ESCUREL_MIRROR_GRAPH_LOGIN_URL"),
    };
    if cfg!(not(feature = "graph-store")) {
        return Err(ConfigError::InvalidValue {
            var: "ESCUREL_MIRROR_REMOTE",
            value: "graph".to_owned(),
            reason: "this build has no Graph client (build escurel-server with --features graph-store)",
        });
    }
    Ok(graph)
}

#[cfg(test)]
#[path = "mirror_tests.rs"]
mod tests;
