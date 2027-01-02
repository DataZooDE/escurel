//! Local-mode boot ([`EscurelConfig::build_local`]), starter-pack materialization, and peer sync.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use escurel_admin::FsTenantStore;
use escurel_crdt::{CrdtBackend, DuckdbCrdtBackend};
use escurel_embed::Embedder;
use escurel_index::snapshot::{AttachRetrievalFn, SingleFileStore};
use escurel_index::{Indexer, IndexerHandle};
use escurel_quota::{QuotaConfig, QuotaManager};
use escurel_storage::{FsStore, LaneStore};
use serde::Deserialize;
use tokio::sync::Mutex;

use crate::ServerConfig;
use crate::config_probe::DependencyProbe;

use super::{BootedServer, ConfigError, EnvSource, EscurelConfig, RebuildIndexOnBoot};

#[derive(Debug, Default, Deserialize)]
pub(super) struct TomlWorkspace {
    pack: Option<String>,
    seed_dir: Option<String>,
    sync: Option<TomlWorkspaceSync>,
}

#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct TomlWorkspaceSync {
    kind: Option<String>,
    path: Option<String>,
    folder: Option<String>,
    folder_id: Option<String>,
    mode: Option<String>,
    client_id: Option<String>,
    device_name: Option<String>,
    sync_secs: Option<u64>,
    kinds: Option<Vec<String>>,
    device_code_url: Option<String>,
    token_url: Option<String>,
    api_base: Option<String>,
    debounce_ms: Option<u64>,
    ignore: Option<Vec<String>>,
}

impl From<&TomlWorkspaceSync> for escurel_local::SyncSection {
    fn from(s: &TomlWorkspaceSync) -> Self {
        Self {
            kind: s.kind.clone(),
            path: s.path.clone(),
            folder: s.folder.clone(),
            folder_id: s.folder_id.clone(),
            mode: s.mode.clone(),
            client_id: s.client_id.clone(),
            device_name: s.device_name.clone(),
            sync_secs: s.sync_secs,
            kinds: s.kinds.clone(),
            device_code_url: s.device_code_url.clone(),
            token_url: s.token_url.clone(),
            api_base: s.api_base.clone(),
            debounce_ms: s.debounce_ms,
            ignore: s.ignore.clone(),
            extra: toml::Table::new(),
        }
    }
}

struct ConfigEnvLookup<'a>(&'a dyn EnvSource);

impl escurel_local::EnvLookup for ConfigEnvLookup<'_> {
    fn get_env(&self, key: &str) -> Option<String> {
        self.0.get(key)
    }
}

pub(super) fn parse_local_workspaces(
    env: &dyn EnvSource,
    toml_workspaces: &BTreeMap<String, TomlWorkspace>,
    default_workspace: Option<String>,
    data_dir: &Path,
    tenant: &str,
) -> Result<(Option<String>, Vec<crate::local_mode::WorkspaceConfig>), ConfigError> {
    let mut parsed = Vec::new();
    let env_lookup = ConfigEnvLookup(env);
    for (name, ws) in toml_workspaces {
        escurel_admin::validate_tenant_id(name).map_err(|_| ConfigError::InvalidValue {
            var: "ESCUREL_TENANT",
            value: name.clone(),
            reason: "invalid workspace name (must be lowercase ascii / digit / '-' / '_', 1-64 chars)",
        })?;

        let (sync_kind, sync_path, sync_debounce_ms, sync_ignore, peer_sync) =
            if let Some(raw_sync) = ws.sync.as_ref() {
                let sync_section = escurel_local::SyncSection::from(raw_sync);
                let validated = escurel_local::validate_sync_section_with_env(
                    name,
                    &sync_section,
                    data_dir,
                    true,
                    &env_lookup,
                )
                .map_err(|err| ConfigError::InvalidValue {
                    var: "ESCUREL_CONFIG",
                    value: format!("{name}: {err}"),
                    reason: "invalid `[workspaces.<name>.sync]` configuration",
                })?;

                let sync_path = validated
                    .path
                    .as_deref()
                    .map(|p| crate::local_mode::expand_tilde(p, env));
                let peer_sync = validated.kind.provider_name().map(|provider| {
                    crate::local_mode::WorkspacePeerConfig {
                        provider: provider.to_owned(),
                        folder: validated.folder.clone(),
                        folder_id: validated.folder_id.clone(),
                        client_id: validated.client_id.clone().unwrap_or_default(),
                        device_name: validated.device_name.clone(),
                        sync_secs: validated.sync_secs,
                        kinds: validated.kinds.clone(),
                        device_code_url: validated.device_code_url.clone(),
                        token_url: validated.token_url.clone(),
                        api_base: validated.api_base.clone(),
                    }
                });
                (
                    Some(validated.kind.canonical().to_owned()),
                    sync_path,
                    validated
                        .debounce_ms
                        .unwrap_or(crate::local_watch::DEFAULT_DEBOUNCE_MS),
                    validated.ignore,
                    peer_sync,
                )
            } else {
                (
                    None,
                    None,
                    crate::local_watch::DEFAULT_DEBOUNCE_MS,
                    Vec::new(),
                    None,
                )
            };

        parsed.push(crate::local_mode::WorkspaceConfig {
            name: name.clone(),
            pack: ws.pack.clone(),
            seed_dir: ws
                .seed_dir
                .as_deref()
                .filter(|p| !p.trim().is_empty())
                .map(|p| crate::local_mode::expand_tilde(p, env)),
            sync_kind,
            sync_path,
            sync_debounce_ms,
            sync_ignore,
            peer_sync,
        });
    }
    if parsed.is_empty() {
        let name = default_workspace.unwrap_or_else(|| tenant.to_owned());
        parsed.push(crate::local_mode::WorkspaceConfig {
            name: name.clone(),
            pack: None,
            seed_dir: None,
            sync_kind: None,
            sync_path: None,
            sync_debounce_ms: crate::local_watch::DEFAULT_DEBOUNCE_MS,
            sync_ignore: Vec::new(),
            peer_sync: None,
        });
        Ok((Some(name), parsed))
    } else {
        let dw = match default_workspace {
            Some(dw) => {
                if !parsed.iter().any(|w| w.name == dw) {
                    return Err(ConfigError::InvalidValue {
                        var: "ESCUREL_CONFIG",
                        value: dw,
                        reason: "default_workspace does not match any `[workspaces.<name>]` entry",
                    });
                }
                dw
            }
            None => parsed[0].name.clone(),
        };
        Ok((Some(dw), parsed))
    }
}

impl EscurelConfig {
    pub(super) async fn build_local(
        &self,
        telemetry_guard: Option<escurel_obs::TelemetryGuard>,
    ) -> Result<BootedServer, ConfigError> {
        self.ensure_data_dir()?;

        let ws_names: Vec<String> = self.workspaces.iter().map(|w| w.name.clone()).collect();
        let lock_path = self.data_dir.join("server.lock");
        // Acquire with placeholder `:0` so a foreign process squatting on
        // `self.listen_http` can never fool `escurel up` / `mcp --autostart`.
        let mut local_lock = crate::local_mode::LocalInstanceLock::acquire(
            &lock_path,
            "http://127.0.0.1:0",
            &ws_names,
        )?;

        // Bind the HTTP listener BEFORE opening DuckDB/watchers so port
        // conflicts fail fast and `server.lock` never advertises an unbound port.
        // When using an auto-managed local port (neither `listen_explicit = true`
        // nor an `ESCUREL_SERVER_LISTEN_HTTP` env override) and another process
        // already owns it, fall back cleanly to a free loopback port in
        // `FALLBACK_LOCAL_PORT_RANGE` (skipping the occupied port, then `:0`)
        // and persist the healed port back to `config.toml`.
        let explicit_listen_env = std::env::var("ESCUREL_SERVER_LISTEN_HTTP")
            .ok()
            .is_some_and(|v| !v.trim().is_empty());
        let (listener, actual_listen, fell_back) = match tokio::net::TcpListener::bind(
            &self.listen_http,
        )
        .await
        {
            Ok(l) => (l, self.listen_http.clone(), false),
            Err(e)
                if e.kind() == std::io::ErrorKind::AddrInUse
                    && !self.listen_explicit
                    && !explicit_listen_env =>
            {
                let busy_port = self
                    .listen_http
                    .rsplit_once(':')
                    .and_then(|(_, p)| p.parse::<u16>().ok());
                let mut bound = None;
                for port in escurel_local::FALLBACK_LOCAL_PORT_RANGE {
                    if busy_port == Some(port) {
                        continue;
                    }
                    let cand = format!("127.0.0.1:{port}");
                    if let Ok(l) = tokio::net::TcpListener::bind(&cand).await {
                        bound = Some((l, cand));
                        break;
                    }
                }
                let (l, chosen) = match bound {
                    Some(pair) => pair,
                    None => {
                        let l =
                            tokio::net::TcpListener::bind("127.0.0.1:0")
                                .await
                                .map_err(|err| ConfigError::InvalidValue {
                                    var: "ESCUREL_SERVER_LISTEN_HTTP",
                                    value: format!("127.0.0.1:0: {err}"),
                                    reason: "failed to bind fallback local HTTP listener",
                                })?;
                        let addr = l.local_addr().map_err(|err| ConfigError::InvalidValue {
                            var: "ESCUREL_SERVER_LISTEN_HTTP",
                            value: format!("127.0.0.1:0: {err}"),
                            reason: "failed to inspect bound fallback local HTTP listener",
                        })?;
                        (l, addr.to_string())
                    }
                };
                tracing::warn!(
                    requested = %self.listen_http,
                    bound = %chosen,
                    "managed local port is in use by another process; bound on fallback loopback port"
                );
                (l, chosen, true)
            }
            Err(e) => {
                return Err(ConfigError::InvalidValue {
                    var: "ESCUREL_SERVER_LISTEN_HTTP",
                    value: format!("{}: {e}", self.listen_http),
                    reason: "failed to bind local HTTP listener (is another process using this port?)",
                });
            }
        };

        // Refuse API key files placed inside any synced workspace folder.
        for key_file in [
            self.gemini_api_key_file.as_deref(),
            self.embedding_openai_api_key_file.as_deref(),
        ]
        .into_iter()
        .flatten()
        {
            let key_path = std::path::Path::new(key_file);
            for ws in &self.workspaces {
                if let Some(sync_path) = ws.sync_path.as_deref()
                    && escurel_local::paths_overlap(key_path, sync_path)
                {
                    return Err(ConfigError::InvalidValue {
                        var: "ESCUREL_EMBEDDING_API_KEY_FILE",
                        value: key_file.to_owned(),
                        reason: "API key file must live in OS app data, never inside a synced workspace folder",
                    });
                }
            }
        }

        let preflight = crate::local_mode::preflight_local_workspaces(
            self,
            self.local_config_path.as_deref(),
            self.local_confirm_reembed,
        )?;

        let local_token = if self.auth.is_none() {
            let default_tok = self.data_dir.join("token");
            Some(Arc::new(
                crate::local_mode::LocalBearerToken::load_or_generate(
                    self.local_token_file.as_deref(),
                    &default_tok,
                )?,
            ))
        } else {
            None
        };

        let companion_store_path = escurel_local::companion_token_store_path(
            self.local_token_file.as_deref(),
            &self.data_dir,
        );
        let pairing_codes_path = escurel_local::pairing_code_store_path(
            self.local_token_file.as_deref(),
            &self.data_dir,
        );
        let companion_tokens = if self.auth.is_none() {
            Some(Arc::new(escurel_local::CompanionTokenVerifier::new(
                &companion_store_path,
            )))
        } else {
            None
        };
        let companion_token_store = if self.auth.is_none() {
            Some(Arc::new(escurel_local::CompanionTokenStore::new(
                &companion_store_path,
            )))
        } else {
            None
        };
        let pairing_codes = if self.auth.is_none() {
            Some(Arc::new(escurel_local::PairingCodeStore::new(
                &pairing_codes_path,
            )))
        } else {
            None
        };

        let embedder = Arc::new(self.build_embedder().await?);
        // Before any workspace is indexed: a key the provider rejects would
        // otherwise end the boot at the first page.
        let provider = self.embedding_provider.name();
        let embedding_diagnostic =
            match crate::embedding_probe::probe(provider, embedder.as_ref()).await {
                Ok(()) => None,
                Err(d) => {
                    tracing::error!(
                        target: "escurel",
                        code = d.code,
                        provider = %d.provider,
                        http_status = d.http_status,
                        required = self.embedder_required,
                        "{}", d.hint()
                    );
                    if self.embedder_required {
                        return Err(ConfigError::InvalidValue {
                            var: "ESCUREL_EMBEDDER_REQUIRED",
                            value: format!("{} ({})", d.code, d.provider),
                            reason: "the required embedder failed its boot probe",
                        });
                    }
                    embedder.degrade(self.embedding_dim);
                    Some(d)
                }
            };
        let verifier = self.build_verifier();
        let signer = self.build_signer()?;
        let local_signing_pem = if signer.is_none() {
            let signing_key_path = self.data_dir.join("signing.key");
            Some(super::auth::load_or_generate_local_signing_key(
                &signing_key_path,
            )?)
        } else {
            None
        };
        let default_ws = self
            .default_workspace
            .clone()
            .or_else(|| ws_names.first().cloned())
            .unwrap_or_else(|| self.tenant.clone());

        let mut ws_configs = std::collections::BTreeMap::new();
        let mut watch_configs = Vec::new();
        let mut peer_sync_configs = Vec::new();
        let mut reembed_outcomes = std::collections::BTreeMap::new();
        for ws in &self.workspaces {
            escurel_admin::validate_tenant_id(&ws.name).map_err(|_| ConfigError::InvalidValue {
                var: "ESCUREL_TENANT",
                value: ws.name.clone(),
                reason: "invalid workspace id (must be lowercase ascii / digit / '-' / '_', 1-64 chars)",
            })?;

            let ws_dir = self.data_dir.join("workspaces").join(&ws.name);
            let mut db_builder = std::fs::DirBuilder::new();
            db_builder.recursive(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt as _;
                db_builder.mode(0o700);
            }
            db_builder
                .create(&ws_dir)
                .map_err(|source| ConfigError::DataDir {
                    path: ws_dir.display().to_string(),
                    source,
                })?;

            let fs_store = if ws.sync_kind.as_deref() == Some("local_folder")
                && let Some(sync_path) = ws.sync_path.as_ref()
            {
                FsStore::new_direct_with_internal(sync_path.clone(), ws_dir.join("internal"))
            } else {
                FsStore::new(ws_dir.clone())
            };
            let _ = fs_store.sweep_orphan_temp_files(&ws.name);
            let store: Arc<dyn LaneStore> = Arc::new(fs_store);

            let attach_cfg = self.clone();
            let ws_name_for_attach = ws.name.clone();
            let ws_data_root = if ws.sync_kind.as_deref() == Some("local_folder")
                && let Some(sync_path) = ws.sync_path.as_ref()
            {
                sync_path.join("data")
            } else {
                ws_dir.join("data")
            };
            let ws_extra_data_dir = ws_dir.join("data");
            let mut ws_server_egress = self.egress.clone();
            ws_server_egress.sql_file_dirs.push(ws_data_root.clone());
            if ws_extra_data_dir != ws_data_root {
                ws_server_egress
                    .sql_file_dirs
                    .push(ws_extra_data_dir.clone());
            }
            let attach: AttachRetrievalFn = Arc::new(move |base: Indexer| {
                let cfg = attach_cfg.clone();
                let ws_name = ws_name_for_attach.clone();
                let data_root = ws_data_root.clone();
                let extra_dir = ws_extra_data_dir.clone();
                Box::pin(async move {
                    let base = base
                        .with_rows_query_timeout(cfg.rows_query_timeout)
                        .with_sql_connect_timeout(cfg.sql_connect_timeout);
                    let mut ws_egress = cfg.egress.clone();
                    ws_egress.sql_file_dirs.push(data_root.clone());
                    if extra_dir != data_root {
                        ws_egress.sql_file_dirs.push(extra_dir);
                    }
                    base.set_workspace_data_root(data_root);
                    base.set_credential_resolver(Arc::new(
                        crate::credential_policy::ServerCredentialPolicy::new(ws_egress, &ws_name),
                    ));
                    cfg.attach_retrieval(base).await
                })
            });

            let seed_dir = resolve_or_materialize_workspace_seed_dir(
                ws,
                self.seed_dir.as_ref(),
                &self.data_dir,
            );
            let single_file = SingleFileStore {
                tenant_dir: ws_dir.clone(),
                rebuild_on_boot: self.rebuild_index_on_boot == RebuildIndexOnBoot::Always,
                store: Arc::clone(&store),
                embedder: Arc::clone(&embedder) as Arc<dyn Embedder>,
                tenant: ws.name.clone(),
                contextualize: self.ingest_contextualize,
                attach_retrieval: Some(attach),
                seed_dir: seed_dir.clone(),
            };

            let opened = crate::boot_progress::open_index(&single_file).await?;
            let indexer = opened.indexer;
            let rebuild_marker = ws_dir.join(escurel_local::REBUILD_CORPUS_MARKER);
            if rebuild_marker.exists() {
                indexer.rebuild().await?;
                let _ = indexer.refresh_fts_if_stale().await;
                std::fs::remove_file(&rebuild_marker).map_err(|source| ConfigError::ReadFile {
                    path: rebuild_marker.display().to_string(),
                    source,
                })?;
            }
            if indexer.legacy_quarantine().is_none() {
                match indexer.reconcile_embedding_space().await {
                    Ok(outcome) => {
                        super::embedding::log_embedding_space(&indexer, &outcome);
                        reembed_outcomes.insert(ws.name.clone(), outcome);
                    }
                    Err(error) => {
                        if self.embedder_required {
                            return Err(error.into());
                        }
                        embedder.degrade(self.embedding_dim);
                        tracing::error!(
                            target: "escurel",
                            workspace = %ws.name,
                            %error,
                            "re-embedding into the configured model failed; embedder is DEGRADED"
                        );
                    }
                }
            }
            let crdt_conn = opened
                .crdt_conn
                .expect("SingleFileStore::open always returns a CRDT connection");
            let crdt_backend: Arc<dyn CrdtBackend> =
                Arc::new(DuckdbCrdtBackend::new(Arc::new(Mutex::new(crdt_conn))));

            let indexer_handle = IndexerHandle::fixed(indexer);
            let quota = Some(Arc::new(QuotaManager::new(QuotaConfig::defaults())));
            let tenant_store = Arc::new(FsTenantStore::new(ws_dir.join("tenants")));
            let tenant_suspended = Arc::new(std::sync::atomic::AtomicBool::new(false));
            let readiness = Arc::new(
                DependencyProbe::new(Arc::clone(&store), Arc::clone(&embedder), ws.name.clone())
                    .with_indexer(indexer_handle.clone())
                    .with_embedding_provider(self.embedding_provider.name())
                    .with_embedding_diagnostic(embedding_diagnostic.clone())
                    .with_unauthenticated_exposed(false),
            );

            let mut ws_vfs_ingest = self.vfs_ingest.clone();
            ws_vfs_ingest.allow_http_in_local_mode = true;
            ws_vfs_ingest.allow_cloud_vfs_in_local_mode = true;
            if let Some(sync_path) = ws.sync_path.as_ref()
                && !ws_vfs_ingest
                    .allowed_file_dirs
                    .iter()
                    .any(|p| p == sync_path)
            {
                ws_vfs_ingest.allowed_file_dirs.push(sync_path.clone());
            }
            if ws_vfs_ingest.onedrive_oauth_token_path.is_none() {
                let tok_path = escurel_local::WorkspaceLayout::new(&self.data_dir, &ws.name)
                    .oauth_provider_token_path("onedrive");
                if tok_path.exists() {
                    ws_vfs_ingest.onedrive_oauth_token_path = Some(tok_path);
                }
            }

            let ws_server_cfg = ServerConfig {
                write_acl: self.write_acl,
                skill_write_policy: self.skill_write_policy.clone(),
                event_acl: crate::EventAclMode::from_env(),
                role_tools: self
                    .auth
                    .as_ref()
                    .map(|a| a.role_tools.clone())
                    .unwrap_or_default(),
                bridge_chat_skill: self.auth.as_ref().map_or_else(
                    || escurel_types::bridge::DEFAULT_CHAT_SKILL.to_owned(),
                    |a| a.bridge_chat_skill.clone(),
                ),
                toolcall_detail: crate::ToolcallDetailMode::from_env(),
                autonomy_lint: crate::AutonomyLintMode::from_env(),
                egress: ws_server_egress,
                listen: actual_listen.clone(),
                version: self.version.clone(),
                readiness,
                served_tenant: Some(ws.name.clone()),
                indexer: Some(indexer_handle),
                mirror: None,
                mirror_sync: None,
                mirror_directory: None,
                verifier: verifier.clone(),
                signer: match (&signer, &local_signing_pem) {
                    (Some(s), _) => Some(Arc::clone(s)),
                    (None, Some(pem)) => {
                        let ws_signer = escurel_auth::Signer::build(
                            "escurel-local".to_owned(),
                            "escurel".to_owned(),
                            ws.name.clone(),
                            None,
                            pem,
                        )
                        .map_err(|_| ConfigError::InvalidValue {
                            var: "ESCUREL_AUTH_SIGNING_KEY",
                            value: "<redacted>".to_owned(),
                            reason: "failed to build local signing identity",
                        })?;
                        tracing::debug!(workspace = %ws.name, reason = "auto-provisioned", "local signing identity ready");
                        Some(Arc::new(ws_signer))
                    }
                    (None, None) => None,
                },
                bridge_mint: self.bridge_mint.clone(),
                minted_run_sweep: None,
                quota,
                tenant_store: Some(tenant_store),
                crdt_backend: Some(crdt_backend),
                reader_mode: false,
                lake: None,
                snapshot_keep: self.snapshot_keep,
                last_published_epoch: Arc::new(std::sync::Mutex::new(None)),
                embedder_reload: Some(Arc::clone(&embedder)),
                embedder_factory: Some(self.embedder_factory()),
                tenant_suspended,
                emit_edit_events: false,
                run_progress_keep: crate::mcp::DEFAULT_RUN_PROGRESS_KEEP,
                run_transcript_retention: None,
                fts_refresh: self.fts_refresh,
                shutdown_drain: crate::server::DEFAULT_SHUTDOWN_DRAIN,
                event_claim_boot_grace: match std::env::var("ESCUREL_EVENT_CLAIM_BOOT_GRACE_SECS") {
                    Ok(raw) if !raw.trim().is_empty() => {
                        std::time::Duration::from_secs(raw.trim().parse::<u64>().map_err(|_| {
                            ConfigError::InvalidValue {
                                var: "ESCUREL_EVENT_CLAIM_BOOT_GRACE_SECS",
                                value: raw,
                                reason: "expected a whole number of seconds (0 = off)",
                            }
                        })?)
                    }
                    // Solo local mode runs a single local daemon with a durable ledger;
                    // withholding pre-restart inbox events for an hour freezes the user's inbox.
                    _ => std::time::Duration::ZERO,
                },
                demo_dir: self.demo_dir.clone(),
                mcp_max_body_bytes: self.mcp_max_body_bytes,
                mcp_tool_profile: self.mcp_tool_profile,
                ingest_max_body_bytes: self.ingest_max_body_bytes,
                vfs_ingest: ws_vfs_ingest,
                webhook_url: self.webhook_url.clone(),
                webhook_secret: self.webhook_secret.clone(),
                schedule_webhook_secret: self.schedule_webhook_secret.clone(),
                pack_secret: self.pack_secret.clone(),
                operation_slug_secret: self.operation_slug_secret.clone(),
                metrics_listen: None,
            };
            ws_configs.insert(ws.name.clone(), ws_server_cfg);
            if ws.sync_kind.as_deref() == Some("local_folder")
                && let Some(sync_path) = ws.sync_path.as_ref()
            {
                watch_configs.push(crate::local_watch::LocalWatchConfig {
                    workspace: ws.name.clone(),
                    ws_dir,
                    sync_path: sync_path.clone(),
                    debounce_ms: ws.sync_debounce_ms,
                    ignore: ws.sync_ignore.clone(),
                    seed_dir,
                });
            } else if let Some(peer_cfg) = ws.peer_sync.as_ref() {
                let peer_mirror =
                    build_workspace_peer_mirror(&self.data_dir, &ws_dir, ws, peer_cfg)?;
                let status = crate::local_mode::initial_peer_sync_status(peer_cfg, &peer_mirror);
                peer_sync_configs.push(crate::local_mode::PeerSyncWorkerConfig {
                    workspace: ws.name.clone(),
                    provider: peer_cfg.provider.clone(),
                    sync_secs: peer_cfg.sync_secs,
                    peer_mirror,
                    status,
                });
            }
        }

        let local_serve_cfg = crate::local_mode::LocalServeConfig {
            listen: actual_listen,
            prebound_listener: Some(listener),
            version: self.version.clone(),
            default_workspace: default_ws,
            workspaces: ws_configs,
            watch_configs,
            peer_sync_configs,
            local_token,
            companion_tokens,
            companion_token_store,
            pairing_codes,
            allow_legacy_non_pop_exchange: std::env::var("ESCUREL_ALLOW_LEGACY_NON_POP_PAIRING")
                .is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true")),
            recovery_notices: preflight.recovery_notices,
            reembed_outcomes,
            fts_refresh: self.fts_refresh,
            shutdown_drain: crate::server::DEFAULT_SHUTDOWN_DRAIN,
            mcp_max_body_bytes: self.mcp_max_body_bytes,
            ingest_max_body_bytes: self.ingest_max_body_bytes,
            metrics_listen: self.metrics_listen.clone(),
            demo_dir: self.demo_dir.clone(),
        };

        let handle = crate::local_mode::serve_local(
            local_serve_cfg,
            telemetry_guard,
            self.resolve_json_logs(),
        )
        .await
        .map_err(|e| ConfigError::InvalidValue {
            var: match &e {
                crate::ServerError::MetricsBind { .. } => "ESCUREL_OBSERVABILITY_METRICS_LISTEN",
                _ => "ESCUREL_SERVER_LISTEN_HTTP",
            },
            value: e.to_string(),
            reason: "failed to bind / serve",
        })?;

        if fell_back
            && let Some(cfg_path) = self.local_config_path.as_deref()
            && let Err(err) = persist_healed_listen_http(cfg_path, &handle.local_addr.to_string())
        {
            tracing::warn!(
                path = %cfg_path.display(),
                listen = %handle.local_addr,
                error = %err,
                "failed to persist healed listen_http to config.toml"
            );
        }

        local_lock.update_url(&format!("http://{}", handle.local_addr))?;

        Ok(BootedServer {
            handle,
            embedder,
            refresh_handle: None,
            publish_handle: None,
            writer_lease: None,
            local_lock: Some(local_lock),
        })
    }
}

fn persist_healed_listen_http(path: &std::path::Path, new_listen: &str) -> Result<(), String> {
    let raw = std::fs::read_to_string(path).map_err(|e| format!("read {}: {e}", path.display()))?;
    let mut cfg = escurel_local::LocalConfig::from_toml_str(&raw)
        .map_err(|e| format!("parse {}: {e}", path.display()))?;
    cfg.server.listen_http = Some(new_listen.to_owned());
    cfg.server.listen_explicit = None;
    let body = cfg
        .to_toml_pretty()
        .map_err(|e| format!("serialize {}: {e}", path.display()))?;
    escurel_local::write_file_atomic(path, body.as_bytes())
        .map_err(|e| format!("write {}: {e}", path.display()))?;
    Ok(())
}

#[cfg(any(feature = "graph-store", feature = "drive-store"))]
fn build_peer_oauth_provider(
    workspace: &str,
    peer: &crate::local_mode::WorkspacePeerConfig,
    token_path: &std::path::Path,
) -> Result<Arc<escurel_storage::remote::device_oauth::DeviceOAuthTokenProvider>, ConfigError> {
    let mut oauth_cfg = match peer.provider.as_str() {
        "onedrive" => escurel_storage::remote::device_oauth::DeviceOAuthConfig::microsoft_graph(
            &peer.client_id,
            token_path,
        ),
        _ => {
            let mut cfg = escurel_storage::remote::device_oauth::DeviceOAuthConfig::google_drive(
                &peer.client_id,
                token_path,
            );
            let secret = escurel_local::read_oauth_client_secret_file(
                &token_path.with_extension("client-secret"),
            )
            .or_else(|| {
                escurel_local::default_oauth_client_secret(
                    escurel_local::WorkspaceSyncKind::GoogleDrive,
                )
            });
            cfg.client_secret = secret.map(escurel_storage::SecretString::new);
            cfg
        }
    };
    if let Some(u) = peer.device_code_url.as_deref() {
        oauth_cfg.device_authorization_url = u.to_owned();
    }
    if let Some(u) = peer.token_url.as_deref() {
        oauth_cfg.token_url = u.to_owned();
    }
    escurel_storage::remote::device_oauth::DeviceOAuthTokenProvider::new(oauth_cfg)
        .map(Arc::new)
        .map_err(|e| ConfigError::InvalidValue {
            var: "ESCUREL_CONFIG",
            value: format!("{workspace}: {e}"),
            reason: "invalid cloud peer OAuth configuration",
        })
}

#[cfg(feature = "graph-store")]
fn build_onedrive_peer_remote(
    workspace: &str,
    peer: &crate::local_mode::WorkspacePeerConfig,
    token_path: &std::path::Path,
) -> Result<Arc<dyn escurel_storage::RemoteStore>, ConfigError> {
    let provider = build_peer_oauth_provider(workspace, peer, token_path)?;
    let mut graph_cfg =
        escurel_storage::remote::graph::GraphStoreConfig::personal_onedrive(provider, &peer.folder);
    if let Some(base) = peer.api_base.as_deref() {
        graph_cfg.graph_url = base.trim_end_matches('/').to_owned();
    }
    let store = escurel_storage::remote::graph::GraphStore::new(graph_cfg).map_err(|e| {
        ConfigError::InvalidValue {
            var: "ESCUREL_CONFIG",
            value: format!("{workspace}: {e}"),
            reason: "failed to initialize OneDrive GraphStore",
        }
    })?;
    Ok(Arc::new(store))
}

#[cfg(not(feature = "graph-store"))]
fn build_onedrive_peer_remote(
    workspace: &str,
    _peer: &crate::local_mode::WorkspacePeerConfig,
    _token_path: &std::path::Path,
) -> Result<Arc<dyn escurel_storage::RemoteStore>, ConfigError> {
    Err(ConfigError::InvalidValue {
        var: "ESCUREL_CONFIG",
        value: workspace.to_owned(),
        reason: "this build has no Graph client (build escurel-server with --features graph-store)",
    })
}

#[cfg(feature = "drive-store")]
fn build_gdrive_peer_remote(
    workspace: &str,
    peer: &crate::local_mode::WorkspacePeerConfig,
    token_path: &std::path::Path,
) -> Result<Arc<dyn escurel_storage::RemoteStore>, ConfigError> {
    let provider = build_peer_oauth_provider(workspace, peer, token_path)?;
    let folder_id = peer.folder_id.as_deref().unwrap_or("");
    let mut drive_cfg =
        escurel_storage::remote::drive::DriveConfig::my_drive(folder_id, provider, "drive");
    if let Some(base) = peer.api_base.as_deref() {
        drive_cfg.api_base = base.trim_end_matches('/').to_owned();
    }
    let store = escurel_storage::remote::drive::DriveStore::open(drive_cfg).map_err(|e| {
        ConfigError::InvalidValue {
            var: "ESCUREL_CONFIG",
            value: format!("{workspace}: {e}"),
            reason: "failed to initialize Google Drive DriveStore",
        }
    })?;
    Ok(Arc::new(store))
}

#[cfg(not(feature = "drive-store"))]
fn build_gdrive_peer_remote(
    workspace: &str,
    _peer: &crate::local_mode::WorkspacePeerConfig,
    _token_path: &std::path::Path,
) -> Result<Arc<dyn escurel_storage::RemoteStore>, ConfigError> {
    Err(ConfigError::InvalidValue {
        var: "ESCUREL_CONFIG",
        value: workspace.to_owned(),
        reason: "this build has no Drive client (build escurel-server with --features drive-store)",
    })
}

fn build_workspace_peer_mirror(
    data_dir: &std::path::Path,
    ws_dir: &std::path::Path,
    ws: &crate::local_mode::WorkspaceConfig,
    peer: &crate::local_mode::WorkspacePeerConfig,
) -> Result<Arc<escurel_mirror::PeerMirror>, ConfigError> {
    let token_path = escurel_local::WorkspaceLayout::new(data_dir, &ws.name)
        .oauth_provider_token_path(&peer.provider);
    let remote = match peer.provider.as_str() {
        "onedrive" => build_onedrive_peer_remote(&ws.name, peer, &token_path)?,
        "gdrive" => build_gdrive_peer_remote(&ws.name, peer, &token_path)?,
        other => {
            return Err(ConfigError::InvalidValue {
                var: "ESCUREL_CONFIG",
                value: format!("{}: unsupported peer provider `{other}`", ws.name),
                reason: "invalid `[workspaces.<name>.sync]` configuration",
            });
        }
    };
    let scope = escurel_mirror::MirrorScope::new(peer.kinds.iter().cloned());
    let peer_mirror = escurel_mirror::PeerMirror::open(
        ws_dir,
        &ws.name,
        &peer.device_name,
        scope,
        remote,
        escurel_mirror::PeerOptions {
            sync_path: ws.sync_path.clone(),
            ..escurel_mirror::PeerOptions::default()
        },
    )
    .map_err(|e| ConfigError::InvalidValue {
        var: "ESCUREL_CONFIG",
        value: format!("{}: {e}", ws.name),
        reason: "failed to open workspace PeerMirror",
    })?;
    Ok(Arc::new(peer_mirror))
}

/// Embedded files for the built-in `personal-kb` starter pack so local
/// `--auto-init` works outside the repository without `<exe_dir>/packs/personal-kb`.
const EMBEDDED_PERSONAL_KB_FILES: &[(&str, &str)] = &[
    (
        "README.md",
        include_str!("../../../../examples/personal-kb/README.md"),
    ),
    (
        "skills/decision.md",
        include_str!("../../../../examples/personal-kb/skills/decision.md"),
    ),
    (
        "skills/document.md",
        include_str!("../../../../examples/personal-kb/skills/document.md"),
    ),
    (
        "skills/note.md",
        include_str!("../../../../examples/personal-kb/skills/note.md"),
    ),
    (
        "skills/person.md",
        include_str!("../../../../examples/personal-kb/skills/person.md"),
    ),
    (
        "skills/project.md",
        include_str!("../../../../examples/personal-kb/skills/project.md"),
    ),
];

/// Materialize the embedded `personal-kb` starter pack under
/// `<data_dir>/embedded-packs/personal-kb` (idempotent; only rewrites files
/// whose bytes differ).
fn materialize_embedded_personal_kb(data_dir: &std::path::Path) -> Result<PathBuf, std::io::Error> {
    let root = data_dir.join("embedded-packs").join("personal-kb");
    for (rel, contents) in EMBEDDED_PERSONAL_KB_FILES {
        let dest = root.join(rel);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let current = std::fs::read_to_string(&dest).ok();
        if current.as_deref() != Some(*contents) {
            std::fs::write(&dest, contents)?;
        }
    }
    Ok(root)
}

fn resolve_or_materialize_workspace_seed_dir(
    ws: &crate::local_mode::WorkspaceConfig,
    global_seed: Option<&PathBuf>,
    data_dir: &std::path::Path,
) -> Option<PathBuf> {
    if let Some(dir) = resolve_workspace_seed_dir(ws, global_seed) {
        return Some(dir);
    }
    match ws.pack.as_deref() {
        Some("personal-kb") => match materialize_embedded_personal_kb(data_dir) {
            Ok(dir) => Some(dir),
            Err(error) => {
                tracing::warn!(
                    workspace = %ws.name,
                    %error,
                    "failed to materialize embedded personal-kb starter pack"
                );
                None
            }
        },
        Some(pack) => {
            tracing::warn!(
                workspace = %ws.name,
                pack,
                "configured starter pack directory was not found and no built-in fallback exists"
            );
            None
        }
        None => None,
    }
}

fn resolve_workspace_seed_dir(
    ws: &crate::local_mode::WorkspaceConfig,
    global_seed: Option<&PathBuf>,
) -> Option<PathBuf> {
    if let Some(dir) = ws.seed_dir.as_ref() {
        return Some(dir.clone());
    }
    if let Some(pack) = ws.pack.as_deref() {
        let pack_path = std::path::Path::new(pack);
        if pack_path.is_dir() {
            return Some(pack_path.to_path_buf());
        }
        if let Ok(exe) = std::env::current_exe()
            && let Some(exe_dir) = exe.parent()
        {
            let bundled = exe_dir.join("packs").join(pack);
            if bundled.is_dir() {
                return Some(bundled);
            }
        }
        if let Ok(mut cur) = std::env::current_dir() {
            for _ in 0..5 {
                let candidate = cur.join("examples").join(pack);
                if candidate.is_dir() {
                    return Some(candidate);
                }
                if !cur.pop() {
                    break;
                }
            }
        }
    }
    global_seed.cloned()
}

#[cfg(test)]
mod tests {
    use std::collections::HashMap;

    use super::*;
    use crate::config::EscurelConfig;

    fn cfg_from(vars: &[(&str, &str)]) -> EscurelConfig {
        let map: HashMap<String, String> = vars
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        EscurelConfig::from_source(&|k: &str| map.get(k).cloned()).unwrap()
    }

    #[test]
    fn listen_explicit_tracks_toml_flag_and_env_override() {
        let dir = tempfile::tempdir().unwrap();
        let data_dir = dir.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();

        let managed_path = dir.path().join("managed.toml");
        std::fs::write(
            &managed_path,
            format!(
                "[server]\nmode = \"local\"\ndata_dir = \"{}\"\nlisten_http = \"127.0.0.1:18420\"\n",
                data_dir.display()
            ),
        )
        .unwrap();
        let managed = cfg_from(&[("ESCUREL_CONFIG", managed_path.to_str().unwrap())]);
        assert!(!managed.listen_explicit);

        // Non-empty env override marks listen_explicit = true even when TOML omits it.
        let env_override = cfg_from(&[
            ("ESCUREL_CONFIG", managed_path.to_str().unwrap()),
            ("ESCUREL_SERVER_LISTEN_HTTP", "127.0.0.1:18450"),
        ]);
        assert!(env_override.listen_explicit);
        assert_eq!(env_override.listen_http, "127.0.0.1:18450");

        // Whitespace-only env override is treated as unset.
        let blank_env = cfg_from(&[
            ("ESCUREL_CONFIG", managed_path.to_str().unwrap()),
            ("ESCUREL_SERVER_LISTEN_HTTP", "   "),
        ]);
        assert!(!blank_env.listen_explicit);

        let explicit_path = dir.path().join("explicit.toml");
        std::fs::write(
            &explicit_path,
            format!(
                "[server]\nmode = \"local\"\ndata_dir = \"{}\"\nlisten_http = \"127.0.0.1:18420\"\nlisten_explicit = true\n",
                data_dir.display()
            ),
        )
        .unwrap();
        let explicit = cfg_from(&[("ESCUREL_CONFIG", explicit_path.to_str().unwrap())]);
        assert!(explicit.listen_explicit);
    }

    #[test]
    fn persist_healed_listen_http_updates_port_and_preserves_unknown_keys() {
        let dir = tempfile::tempdir().unwrap();
        let cfg_path = dir.path().join("config.toml");
        std::fs::write(
            &cfg_path,
            "[server]\nmode = \"local\"\nlisten_http = \"127.0.0.1:18420\"\nrebuild_index_on_boot = \"if-missing\"\n\n[storage]\nbackend = \"fs\"\n",
        )
        .unwrap();

        persist_healed_listen_http(&cfg_path, "127.0.0.1:18421").unwrap();
        let updated = std::fs::read_to_string(&cfg_path).unwrap();
        let parsed: toml::Value = toml::from_str(&updated).unwrap();
        assert_eq!(
            parsed["server"]["listen_http"].as_str(),
            Some("127.0.0.1:18421")
        );
        assert!(parsed["server"].get("listen_explicit").is_none());
        assert_eq!(
            parsed["server"]["rebuild_index_on_boot"].as_str(),
            Some("if-missing")
        );
        assert_eq!(parsed["storage"]["backend"].as_str(), Some("fs"));
    }

    #[test]
    fn embedded_personal_kb_materializes_with_document_title() {
        let dir = tempfile::TempDir::new().unwrap();
        let seed = materialize_embedded_personal_kb(dir.path()).unwrap();
        for skill in ["document", "note", "decision", "person", "project"] {
            let p = seed.join("skills").join(format!("{skill}.md"));
            assert!(p.is_file(), "missing embedded skill {}", p.display());
            let title = format!("\ntitle: {}{}\n", skill[..1].to_uppercase(), &skill[1..]);
            let page = std::fs::read_to_string(&p).unwrap();
            assert!(
                page.contains(&title),
                "{skill}.md should declare{title}{page}"
            );
        }
        // Second call is idempotent.
        let seed2 = materialize_embedded_personal_kb(dir.path()).unwrap();
        assert_eq!(seed, seed2);
    }
}
