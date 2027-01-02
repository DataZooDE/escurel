//! Environment and TOML configuration parsing for [`EscurelConfig`].

use std::path::PathBuf;

use escurel_index::backend::ContextualizeMode;
use serde::Deserialize;

use super::{
    AppendBackend, ConfigError, EscurelConfig, IndexBackend, MirrorMode, RebuildIndexOnBoot,
    ServerRole,
};

/// Compaction interval used when an append surface is lake-backed and the
/// operator set no explicit `ESCUREL_SNAPSHOT_PUBLISH_SECS`.
///
/// Five minutes. The documented per-tenant write quota is 120/min, so this
/// bounds the table at roughly 600 Parquet files between compactions —
/// small enough that a listing stays cheap, long enough that the O(rows)
/// rewrite is not running constantly. Operators tune it with the same
/// variable that controls corpus publishing.
pub const DEFAULT_APPEND_COMPACTION_SECS: u64 = 300;

/// Effective periodic-publish interval from the operator's explicit
/// choice and whether a lake-backed append surface needs the same task
/// for compaction. `0` means "no task".
///
/// The contract (#372): an EXPLICIT `ESCUREL_SNAPSHOT_PUBLISH_SECS=0`
/// disables the task unconditionally — the docs promise "0 disables it",
/// and publish cadence is one of the two factors in lake parquet
/// retention (`ESCUREL_SNAPSHOT_KEEP × interval`), so a silent override
/// here quietly rewrites an operator's retention math. Only when the
/// variable is UNSET may a lake-backed append surface fall back to
/// [`DEFAULT_APPEND_COMPACTION_SECS`] rather than silently never
/// compacting.
pub(super) fn resolve_publish_secs(explicit: Option<u64>, needs_compaction: bool) -> u64 {
    match explicit {
        Some(n) => n,
        None if needs_compaction => DEFAULT_APPEND_COMPACTION_SECS,
        None => 0,
    }
}

/// TOML base layer. Every field is optional; env vars overlay it.
/// The shape mirrors the spec's example TOML but only the keys the
/// binary actually consumes are modelled.
#[derive(Debug, Default, Deserialize)]
struct TomlConfig {
    #[serde(default)]
    server: TomlServer,
    #[serde(default)]
    auth: super::auth::TomlAuth,
    #[serde(default)]
    storage: super::storage::TomlStorage,
    #[serde(default)]
    embedding: super::embedding::TomlEmbedding,
    #[serde(default)]
    retrieval: super::embedding::TomlRetrieval,
    #[serde(default)]
    observability: TomlObservability,
    #[serde(default)]
    ingest: TomlIngest,
    #[serde(default)]
    mirror: super::mirror::TomlMirror,
    #[serde(default)]
    workspaces: std::collections::BTreeMap<String, super::local::TomlWorkspace>,
}

#[derive(Debug, Default, Deserialize)]
struct TomlServer {
    mode: Option<String>,
    log_format: Option<String>,
    data_dir: Option<String>,
    #[serde(alias = "listen")]
    listen_http: Option<String>,
    listen_explicit: Option<bool>,
    allow_non_loopback: Option<bool>,
    tenant: Option<String>,
    default_workspace: Option<String>,
    version: Option<String>,
    env: Option<String>,
    rebuild_index_on_boot: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct TomlObservability {
    metrics_listen: Option<String>,
}

/// `[ingest]` TOML section. Document-ingest knobs. Only the contextual
/// retrieval mode (GH #216, Variant A) is modelled today.
#[derive(Debug, Default, Deserialize)]
struct TomlIngest {
    /// `"off"` | `"structural"`. Overlaid by `ESCUREL_INGEST_CONTEXTUALIZE`.
    contextualize: Option<String>,
}

/// Source of an environment lookup — abstracted so `from_env` is
/// testable with an in-memory map (no `std::env` mutation, which is
/// process-global and races concurrent tests).
pub trait EnvSource {
    fn get(&self, key: &str) -> Option<String>;
}

/// `std::env`-backed source used by the binary.
pub struct OsEnv;

impl EnvSource for OsEnv {
    fn get(&self, key: &str) -> Option<String> {
        std::env::var(key).ok()
    }
}

impl<F> EnvSource for F
where
    F: Fn(&str) -> Option<String>,
{
    fn get(&self, key: &str) -> Option<String> {
        self(key)
    }
}

/// Env var, then TOML fallback, then literal default.
pub(super) fn pick_env(
    env: &dyn EnvSource,
    var: &str,
    toml_val: Option<String>,
    default: &str,
) -> String {
    env.get(var)
        .or(toml_val)
        .unwrap_or_else(|| default.to_owned())
}

impl EscurelConfig {
    /// Load config from the process environment (the binary's entry
    /// point).
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] when a TOML base file is unreadable /
    /// malformed, a value fails to parse, or a required field for the
    /// selected backend is missing.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_source(&OsEnv)
    }

    /// Load config from an arbitrary [`EnvSource`]. The TOML base file
    /// (if `ESCUREL_CONFIG` is set in the source) is read from disk;
    /// env values from the source overlay it.
    ///
    /// # Errors
    ///
    /// See [`from_env`](Self::from_env).
    pub fn from_source(env: &dyn EnvSource) -> Result<Self, ConfigError> {
        let local_config_path = env
            .get("ESCUREL_CONFIG")
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from);
        let mut toml_cfg = match local_config_path.as_ref() {
            Some(path) => {
                let raw =
                    std::fs::read_to_string(path).map_err(|source| ConfigError::ReadFile {
                        path: path.display().to_string(),
                        source,
                    })?;
                toml::from_str::<TomlConfig>(&raw).map_err(|source| ConfigError::ParseToml {
                    path: path.display().to_string(),
                    source,
                })?
            }
            None => TomlConfig::default(),
        };
        let local_confirm_reembed = false;

        // Helper: env var, then TOML fallback, then literal default.
        let pick = |var: &str, toml_val: Option<String>, default: &str| -> String {
            pick_env(env, var, toml_val, default)
        };

        let mode_raw = pick("ESCUREL_MODE", toml_cfg.server.mode, "server");
        let mode = crate::local_mode::ServerMode::parse(&mode_raw).map_err(|reason| {
            ConfigError::InvalidValue {
                var: "ESCUREL_MODE",
                value: mode_raw.clone(),
                reason,
            }
        })?;
        let mirror_mode_raw = pick("ESCUREL_MIRROR_MODE", toml_cfg.mirror.mode, "four-eyes");
        let mirror_mode =
            MirrorMode::parse(&mirror_mode_raw).map_err(|reason| ConfigError::InvalidValue {
                var: "ESCUREL_MIRROR_MODE",
                value: mirror_mode_raw.clone(),
                reason,
            })?;
        if mirror_mode == MirrorMode::Peer && mode == crate::local_mode::ServerMode::Server {
            return Err(ConfigError::InvalidValue {
                var: "ESCUREL_MIRROR_MODE",
                value: "peer".to_owned(),
                reason: "peer mirror mode is only permitted when ESCUREL_MODE=local (refused in ESCUREL_MODE=server)",
            });
        }
        let log_format_raw = pick("ESCUREL_LOG_FORMAT", toml_cfg.server.log_format, "auto");
        let log_format =
            crate::local_mode::LogFormat::parse(&log_format_raw).map_err(|reason| {
                ConfigError::InvalidValue {
                    var: "ESCUREL_LOG_FORMAT",
                    value: log_format_raw.clone(),
                    reason,
                }
            })?;

        let local_token_file = env
            .get("ESCUREL_LOCAL_TOKEN_FILE")
            .filter(|s| !s.trim().is_empty())
            .or_else(|| toml_cfg.auth.local_token_file.take())
            .map(|p| crate::local_mode::expand_tilde(&p, env));

        if mode == crate::local_mode::ServerMode::Server {
            if !toml_cfg.workspaces.is_empty() || toml_cfg.server.default_workspace.is_some() {
                return Err(ConfigError::InvalidValue {
                    var: "ESCUREL_MODE",
                    value: "server".to_owned(),
                    reason: "multi-workspace `[workspaces.*]` config is only permitted when ESCUREL_MODE=local",
                });
            }
            if let Some(tok_path) = local_token_file.as_ref() {
                return Err(ConfigError::InvalidValue {
                    var: "ESCUREL_LOCAL_TOKEN_FILE",
                    value: tok_path.display().to_string(),
                    reason: "local bearer token file is only supported when ESCUREL_MODE=local",
                });
            }
        }

        let version = env
            .get("VERSION")
            .or_else(|| env.get("ESCUREL_VERSION"))
            .or(toml_cfg.server.version)
            .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned());
        let server_env = env
            .get("ENV")
            .or_else(|| env.get("ESCUREL_ENV"))
            .or(toml_cfg.server.env)
            .unwrap_or_else(|| "dev".to_owned());

        let data_dir = match env
            .get("ESCUREL_SERVER_DATA_DIR")
            .filter(|s| !s.trim().is_empty())
            .or(toml_cfg.server.data_dir)
        {
            Some(p) => crate::local_mode::expand_tilde(&p, env),
            None => match mode {
                crate::local_mode::ServerMode::Server => PathBuf::from("/data"),
                crate::local_mode::ServerMode::Local => crate::local_mode::default_data_dir(env),
            },
        };
        // Optional static demo bundle served at `/`. Empty / unset →
        // no static serving (the gateway stays bare-API).
        let demo_dir = env
            .get("ESCUREL_SERVE_DEMO_DIR")
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from);
        // Optional markdown corpus seeded into the tenant at boot.
        let seed_dir = env
            .get("ESCUREL_SEED_DIR")
            .filter(|s| !s.trim().is_empty())
            .map(PathBuf::from);
        // Optional outbound capture webhook (fire-and-forget POST).
        let webhook_url = env
            .get("ESCUREL_WEBHOOK_URL")
            .filter(|s| !s.trim().is_empty());
        // Optional shared secret authenticating the capture webhook
        // (HMAC-SHA256 over the POST body). An empty value is treated
        // as unset — an unsigned webhook.
        let webhook_secret = env
            .get("ESCUREL_WEBHOOK_SECRET")
            .filter(|s| !s.trim().is_empty());
        // Optional shared secret signing/verifying skill packs. An
        // empty value is treated as unset — the pack surface stays off.
        let pack_secret = env
            .get("ESCUREL_PACK_SECRET")
            .filter(|s| !s.trim().is_empty());
        let schedule_webhook_secret = schedule_webhook_secret(
            env.get("ESCUREL_SCHEDULE_WEBHOOK_SECRET"),
            env.get("ESCUREL_SCHEDULE_WEBHOOK_SECRET_FILE"),
        )?;
        // Optional per-tenant secret keying the async-operation slug (F-4). An
        // empty value is unset — the slug degrades to a peer-computable hash.
        let operation_slug_secret = env
            .get("ESCUREL_OPERATION_SLUG_SECRET")
            .filter(|s| !s.trim().is_empty());
        // Dedicated Prometheus `/metrics` listener. Default `0.0.0.0:9090` in
        // server mode; disabled (`None`) by default in local mode unless
        // explicitly set non-empty.
        let metrics_listen = match env
            .get("ESCUREL_OBSERVABILITY_METRICS_LISTEN")
            .or(toml_cfg.observability.metrics_listen)
        {
            Some(raw) => {
                if raw.trim().is_empty() {
                    None
                } else {
                    Some(raw)
                }
            }
            None => match mode {
                crate::local_mode::ServerMode::Server => Some("0.0.0.0:9090".to_owned()),
                crate::local_mode::ServerMode::Local => None,
            },
        };
        // Derived-index boot policy. `if-missing` (default) reuses an existing
        // DuckDB; `always` drops it and rebuilds from the LaneStore (the
        // container default — HNSW-persistence-reload segfault workaround).
        let rebuild_raw = pick(
            "ESCUREL_REBUILD_INDEX_ON_BOOT",
            toml_cfg.server.rebuild_index_on_boot,
            "if-missing",
        );
        let rebuild_index_on_boot = match rebuild_raw.trim().to_ascii_lowercase().as_str() {
            "always" => RebuildIndexOnBoot::Always,
            "if-missing" | "if_missing" | "missing" => RebuildIndexOnBoot::IfMissing,
            other => {
                return Err(ConfigError::InvalidValue {
                    var: "ESCUREL_REBUILD_INDEX_ON_BOOT",
                    value: other.to_owned(),
                    reason: "must be `always` or `if-missing`",
                });
            }
        };
        let default_listen = match mode {
            crate::local_mode::ServerMode::Server => "0.0.0.0:8080",
            crate::local_mode::ServerMode::Local => crate::local_mode::DEFAULT_LOCAL_LISTEN_HTTP,
        };
        let env_listen_http = env
            .get("ESCUREL_SERVER_LISTEN_HTTP")
            .filter(|v| !v.trim().is_empty());
        let listen_explicit =
            env_listen_http.is_some() || toml_cfg.server.listen_explicit.unwrap_or(false);
        let listen_http = env_listen_http
            .or(toml_cfg.server.listen_http)
            .unwrap_or_else(|| default_listen.to_owned());
        if mode == crate::local_mode::ServerMode::Local
            && !crate::local_mode::local_listen_is_allowed(
                &listen_http,
                toml_cfg.server.allow_non_loopback,
            )
        {
            return Err(ConfigError::InvalidValue {
                var: "ESCUREL_SERVER_LISTEN_HTTP",
                value: listen_http,
                reason: "ESCUREL_MODE=local requires a loopback listen address (127.0.0.1, [::1], or localhost) unless `[server] allow_non_loopback = true` is explicitly set in config.toml",
            });
        }
        let tenant = pick("ESCUREL_TENANT", toml_cfg.server.tenant, "default");

        let fts_refresh = fts_refresh_with_default(
            env.get("ESCUREL_FTS_REFRESH_SECS"),
            match mode {
                crate::local_mode::ServerMode::Server => DEFAULT_FTS_REFRESH_SECS,
                crate::local_mode::ServerMode::Local => {
                    crate::local_mode::DEFAULT_LOCAL_FTS_REFRESH_SECS
                }
            },
        )?;

        let (default_workspace, workspaces) = if mode == crate::local_mode::ServerMode::Local {
            super::local::parse_local_workspaces(
                env,
                &toml_cfg.workspaces,
                toml_cfg.server.default_workspace,
                &data_dir,
                &tenant,
            )?
        } else {
            (None, Vec::new())
        };

        // --- storage ---
        let super::storage::ParsedStorage {
            storage_backend,
            s3,
            gcs,
            duckvfs,
        } = super::storage::parse_storage(env, toml_cfg.storage)?;

        // --- auth (optional) ---
        let auth = super::auth::parse_auth(env, toml_cfg.auth, &tenant)?;

        // --- signing (optional; workbench backend P2-6) ---
        let signing = super::auth::parse_signing(env, auth.as_ref())?;

        // The outbound-call policy: read before the group directories, whose plain-http
        // stand-in URLs only its loopback dev flag admits (#835).
        let egress =
            crate::egress::EgressPolicy::from_source(&|k: &str| env.get(k)).map_err(|e| {
                ConfigError::InvalidValue {
                    var: e.var,
                    value: e.value,
                    reason: e.reason,
                }
            })?;

        // --- the chat bridge's minting (#830): principal template + group directories ---
        let bridge_mint = crate::group_directory::config::bridge_mint_from(
            env,
            auth.as_ref(),
            signing.as_ref(),
            egress.allow_loopback,
        )?;

        // --- embedding ---
        let super::embedding::ParsedEmbedding {
            embedding_provider,
            embedding_model,
            embedding_device,
            embedding_dim,
            embedder_required,
            gemini_api_key,
            gemini_api_key_file,
            embedding_openai_base_url,
            embedding_openai_api_key_file,
            embedding_openai_api_key,
            embedding_openrouter_api_key,
            embedding_openai_batch,
            embedding_openai_send_dimensions,
        } = super::embedding::parse_embedding(env, toml_cfg.embedding)?;

        // --- ingest (GH #216, Variant A) ---
        // Default `structural`; `off` restores verbatim chunk text. Unknown
        // values fall back to the default (parse is lenient by design).
        let ingest_contextualize = ContextualizeMode::parse(&pick(
            "ESCUREL_INGEST_CONTEXTUALIZE",
            toml_cfg.ingest.contextualize,
            "structural",
        ));

        // Fail closed: unset or a typo enforces (`WriteAclMode::parse`).
        let write_acl =
            crate::WriteAclMode::parse(&env.get("ESCUREL_WRITE_ACL").unwrap_or_default());
        let skill_write_policy = escurel_index::SkillWritePolicy::parse(
            &env.get("ESCUREL_SKILL_ADMIN_GROUPS").unwrap_or_default(),
        )
        .map_err(ConfigError::SkillAdminGroups)?;

        let secs_knob = |var: &'static str,
                         default: std::time::Duration|
         -> Result<std::time::Duration, ConfigError> {
            match env.get(var) {
                Some(raw) => raw
                    .trim()
                    .parse::<u64>()
                    .ok()
                    .filter(|n| *n >= 1)
                    .map(std::time::Duration::from_secs)
                    .ok_or(ConfigError::InvalidValue {
                        var,
                        value: raw,
                        reason: "expected a positive number of seconds",
                    }),
                None => Ok(default),
            }
        };
        let rows_query_timeout = secs_knob(
            "ESCUREL_ROWS_QUERY_TIMEOUT_SECS",
            escurel_index::ROWS_QUERY_TIMEOUT,
        )?;
        let sql_connect_timeout = secs_knob(
            "ESCUREL_SQL_CONNECT_TIMEOUT_SECS",
            escurel_index::SQL_CONNECT_TIMEOUT,
        )?;
        let sql_view_capture_timeout = secs_knob(
            "ESCUREL_SQL_VIEW_CAPTURE_TIMEOUT_SECS",
            escurel_index::SQL_VIEW_CAPTURE_TIMEOUT,
        )?;

        // --- retrieval (rerank) ---
        let super::embedding::ParsedRetrieval {
            rerank_mode,
            rerank_candidates,
            rerank_model,
            rerank_device,
            two_pass,
            coarse_dim,
            coarse_candidates,
        } = super::embedding::parse_retrieval(env, toml_cfg.retrieval)?;

        // The per-query wall-clock bound (#455). Default from
        // `escurel_index::DEFAULT_QUERY_TIMEOUT_MS` so there is ONE default,
        // not one per crate; `0` disables the bound for a deployment that
        // would rather have a hung query than a cut-short one.
        let query_timeout_ms = match env.get("ESCUREL_QUERY_TIMEOUT_MS") {
            Some(raw) => raw.parse::<u64>().map_err(|_| ConfigError::InvalidValue {
                var: "ESCUREL_QUERY_TIMEOUT_MS",
                value: raw,
                reason: "expected a non-negative integer number of milliseconds (0 disables)",
            })?,
            None => escurel_index::DEFAULT_QUERY_TIMEOUT_MS,
        };

        let body_limit = |var: &'static str| -> Result<usize, ConfigError> {
            match env.get(var) {
                Some(raw) => raw.trim().parse::<usize>().ok().filter(|n| *n >= 1).ok_or(
                    ConfigError::InvalidValue {
                        var,
                        value: raw,
                        reason: "expected a positive number of bytes",
                    },
                ),
                None => Ok(crate::server::DEFAULT_MAX_BODY_BYTES),
            }
        };
        let mcp_max_body_bytes = body_limit("ESCUREL_MCP_MAX_BODY_BYTES")?;
        let mcp_tool_profile = match env.get("ESCUREL_MCP_TOOL_PROFILE") {
            Some(raw) if !raw.trim().is_empty() => {
                crate::ToolProfile::parse(&raw).map_err(|_| ConfigError::InvalidValue {
                    var: "ESCUREL_MCP_TOOL_PROFILE",
                    value: raw,
                    reason: "expected `full`, `agent`, `knowledge`, or `personal`",
                })?
            }
            _ => crate::ToolProfile::Full,
        };
        let ingest_max_body_bytes = body_limit("ESCUREL_INGEST_MAX_BODY_BYTES")?;

        // --- DuckLake backend / role (PR 6) ---
        let role = match env
            .get("ESCUREL_ROLE")
            .unwrap_or_else(|| "writer".to_owned())
            .as_str()
        {
            "writer" => ServerRole::Writer,
            "reader" => ServerRole::Reader,
            other => {
                return Err(ConfigError::InvalidValue {
                    var: "ESCUREL_ROLE",
                    value: other.to_owned(),
                    reason: "expected `writer` or `reader`",
                });
            }
        };
        let index_backend = match env
            .get("ESCUREL_INDEX_BACKEND")
            .unwrap_or_else(|| "single-file".to_owned())
            .as_str()
        {
            "single-file" => IndexBackend::SingleFile,
            "ducklake" => IndexBackend::DuckLake,
            other => {
                return Err(ConfigError::InvalidValue {
                    var: "ESCUREL_INDEX_BACKEND",
                    value: other.to_owned(),
                    reason: "expected `single-file` or `ducklake`",
                });
            }
        };
        // Fail closed: a single-file DuckDB has exactly one
        // writer-serving instance by construction — "reader" only makes
        // sense against a DuckLake.
        if role == ServerRole::Reader && index_backend != IndexBackend::DuckLake {
            return Err(ConfigError::InvalidValue {
                var: "ESCUREL_ROLE",
                value: "reader".to_owned(),
                reason: "reader role requires ESCUREL_INDEX_BACKEND=ducklake",
            });
        }
        let lake = match index_backend {
            IndexBackend::DuckLake => Some(super::storage::build_lake_config(env)?),
            IndexBackend::SingleFile => None,
        };
        let vfs_ingest = super::storage::build_vfs_ingest_config(
            env,
            mode,
            &egress,
            s3.as_ref(),
            duckvfs.as_ref(),
            lake.as_ref(),
        )?;
        let mirror = super::mirror::mirror_config(
            env,
            super::mirror::MirrorPreconditions {
                server_mode: mode,
                mirror_mode,
                storage_backend,
                index_backend,
                rebuild_index_on_boot,
                verifier: auth.is_some(),
                write_acl,
            },
        )?;
        // Where the CRDT op-log lives. Defaults to the catalog DSN — the
        // shape DuckLake PR 10 shipped — but is overridable so the payload
        // can be relocated without a code change. Only meaningful for a
        // Postgres-shaped catalog; a DuckDB-file catalog (dev/test) has no
        // shared attach at all.
        let append_backend = |var: &'static str| -> Result<AppendBackend, ConfigError> {
            match env
                .get(var)
                .unwrap_or_else(|| "postgres".to_owned())
                .as_str()
            {
                "postgres" => Ok(AppendBackend::Postgres),
                "ducklake" => Ok(AppendBackend::DuckLake),
                other => Err(ConfigError::InvalidValue {
                    var,
                    value: other.to_owned(),
                    reason: "expected `postgres` or `ducklake`",
                }),
            }
        };
        let chat_backend = append_backend("ESCUREL_CHAT_BACKEND")?;
        let events_backend = append_backend("ESCUREL_EVENTS_BACKEND")?;
        let crdt_pg_dsn = lake.as_ref().and_then(|l| {
            if !l.is_pg_catalog() {
                return None;
            }
            Some(
                env.get("ESCUREL_CRDT_PG_DSN")
                    .filter(|v| !v.is_empty())
                    .unwrap_or_else(|| l.catalog_dsn.clone()),
            )
        });
        let snapshot_refresh_secs = match env.get("ESCUREL_SNAPSHOT_REFRESH_SECS") {
            Some(raw) => raw.parse::<u64>().map_err(|_| ConfigError::InvalidValue {
                var: "ESCUREL_SNAPSHOT_REFRESH_SECS",
                value: raw,
                reason: "expected a non-negative integer (seconds)",
            })?,
            None => 30,
        };
        // `Some(0)` (explicit) and `None` (unset) are deliberately kept
        // apart: explicit 0 always disables the task, unset lets a
        // lake-backed append surface fall back to the compaction default
        // (`resolve_publish_secs`, #372).
        let snapshot_publish_secs = match env.get("ESCUREL_SNAPSHOT_PUBLISH_SECS") {
            Some(raw) => Some(raw.parse::<u64>().map_err(|_| ConfigError::InvalidValue {
                var: "ESCUREL_SNAPSHOT_PUBLISH_SECS",
                value: raw,
                reason: "expected a non-negative integer (seconds); 0 disables the periodic publish task",
            })?),
            None => None,
        };
        let snapshot_keep = match env.get("ESCUREL_SNAPSHOT_KEEP") {
            Some(raw) => raw.parse::<u32>().map_err(|_| ConfigError::InvalidValue {
                var: "ESCUREL_SNAPSHOT_KEEP",
                value: raw,
                reason: "expected a non-negative integer; 0 disables snapshot GC",
            })?,
            None => 5,
        };
        let append_compact_min_files = match env.get("ESCUREL_APPEND_COMPACT_MIN_FILES") {
            Some(raw) => raw.parse::<u32>().map_err(|_| ConfigError::InvalidValue {
                var: "ESCUREL_APPEND_COMPACT_MIN_FILES",
                value: raw,
                reason: "expected a non-negative integer (data files); values below 2 compact whenever a table has more than one file",
            })?,
            None => escurel_index::snapshot::DEFAULT_APPEND_COMPACT_MIN_FILES,
        };
        // Default ON: the guarded topology (two writers, one catalog) is
        // silent data loss (#371). Only an explicit opt-out disables.
        let writer_lease = match env.get("ESCUREL_WRITER_LEASE") {
            Some(raw) => !matches!(
                raw.trim().to_ascii_lowercase().as_str(),
                "off" | "false" | "0" | "no"
            ),
            None => true,
        };

        Ok(Self {
            mode,
            log_format,
            local_token_file,
            local_config_path,
            local_confirm_reembed,
            default_workspace,
            workspaces,
            fts_refresh,
            version,
            env: server_env,
            data_dir,
            listen_http,
            listen_explicit,
            tenant,
            storage_backend,
            s3,
            gcs,
            duckvfs,
            auth,
            signing,
            bridge_mint,
            embedding_provider,
            embedding_model,
            embedding_device,
            embedding_dim,
            embedder_required,
            gemini_api_key,
            gemini_api_key_file,
            embedding_openai_base_url,
            embedding_openai_api_key_file,
            embedding_openai_api_key,
            embedding_openrouter_api_key,
            embedding_openai_batch,
            embedding_openai_send_dimensions,
            rerank_mode,
            rerank_candidates,
            rerank_model,
            rerank_device,
            two_pass,
            coarse_dim,
            coarse_candidates,
            query_timeout_ms,
            mcp_max_body_bytes,
            mcp_tool_profile,
            ingest_max_body_bytes,
            demo_dir,
            seed_dir,
            webhook_url,
            webhook_secret,
            schedule_webhook_secret,
            pack_secret,
            operation_slug_secret,
            metrics_listen,
            ingest_contextualize,
            write_acl,
            skill_write_policy,
            egress,
            vfs_ingest,
            rows_query_timeout,
            sql_connect_timeout,
            sql_view_capture_timeout,
            rebuild_index_on_boot,
            index_backend,
            role,
            mirror_mode,
            mirror,
            lake,
            crdt_pg_dsn,
            chat_backend,
            events_backend,
            snapshot_refresh_secs,
            snapshot_publish_secs,
            snapshot_keep,
            append_compact_min_files,
            writer_lease,
        })
    }
}

/// `ESCUREL_SCHEDULE_WEBHOOK_SECRET` / `_FILE` (#827), as read: `None` when
/// neither is set (or the value is blank), the secret otherwise. Both set, or
/// a file that cannot be read or is empty, refuses to start: a webhook that
/// was meant to be guarded must not come up unguarded or not at all silently.
fn schedule_webhook_secret(
    value: Option<String>,
    file: Option<String>,
) -> Result<Option<String>, ConfigError> {
    secret_or_file(
        "ESCUREL_SCHEDULE_WEBHOOK_SECRET_FILE",
        "set either ESCUREL_SCHEDULE_WEBHOOK_SECRET or …_FILE, not both",
        value,
        file,
    )
}

/// A secret given as a value or as a file named by `file_var`: `None` when
/// neither is set (or blank); both set (refused with `both_set`), or an
/// unreadable or empty file, refuses to start.
pub(crate) fn secret_or_file(
    file_var: &'static str,
    both_set: &'static str,
    value: Option<String>,
    file: Option<String>,
) -> Result<Option<String>, ConfigError> {
    let value = value.filter(|v| !v.trim().is_empty());
    let file = file.filter(|f| !f.trim().is_empty());
    match (value, file) {
        (Some(_), Some(path)) => Err(ConfigError::InvalidValue {
            var: file_var,
            value: path,
            reason: both_set,
        }),
        (Some(secret), None) => Ok(Some(secret)),
        (None, Some(path)) => match std::fs::read_to_string(&path) {
            Ok(raw) if !raw.trim().is_empty() => Ok(Some(raw.trim().to_owned())),
            _ => Err(ConfigError::InvalidValue {
                var: file_var,
                value: path,
                reason: "could not read a non-empty secret from the file",
            }),
        },
        (None, None) => Ok(None),
    }
}

/// The default for `ESCUREL_RUN_TRANSCRIPT_RETENTION_DAYS`.
pub const DEFAULT_RUN_TRANSCRIPT_RETENTION_DAYS: u64 = 90;

/// `ESCUREL_RUN_TRANSCRIPT_RETENTION_DAYS` (#822), as read (`raw`): days a
/// run transcript is kept; `0` keeps them forever (`None`), unset or blank is
/// [`DEFAULT_RUN_TRANSCRIPT_RETENTION_DAYS`], anything else refuses to start.
pub(super) fn run_transcript_retention(
    raw: Option<String>,
) -> Result<Option<std::time::Duration>, ConfigError> {
    let days = match raw {
        Some(raw) if !raw.trim().is_empty() => {
            raw.trim()
                .parse::<u64>()
                .map_err(|_| ConfigError::InvalidValue {
                    var: "ESCUREL_RUN_TRANSCRIPT_RETENTION_DAYS",
                    value: raw.clone(),
                    reason: "expected a whole number of days (0 = keep forever)",
                })?
        }
        _ => DEFAULT_RUN_TRANSCRIPT_RETENTION_DAYS,
    };
    Ok((days > 0).then(|| std::time::Duration::from_secs(days.saturating_mul(86_400))))
}

/// The default for `ESCUREL_FTS_REFRESH_SECS` (#868).
pub const DEFAULT_FTS_REFRESH_SECS: u64 = 30;

/// `ESCUREL_FTS_REFRESH_SECS` (#868), as read: how often the BM25 index is rebuilt when pages
/// changed since its last build; `0` = only at boot and rebuild (`None`), unset or blank uses
/// `default_secs`, anything else refuses to start.
fn fts_refresh_with_default(
    raw: Option<String>,
    default_secs: u64,
) -> Result<Option<std::time::Duration>, ConfigError> {
    let secs = match raw {
        Some(raw) if !raw.trim().is_empty() => {
            raw.trim()
                .parse::<u64>()
                .map_err(|_| ConfigError::InvalidValue {
                    var: "ESCUREL_FTS_REFRESH_SECS",
                    value: raw.clone(),
                    reason: "expected a whole number of seconds (0 = only at boot and rebuild)",
                })?
        }
        _ => default_secs,
    };
    Ok((secs > 0).then(|| std::time::Duration::from_secs(secs)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn cfg_from(vars: &[(&str, &str)]) -> EscurelConfig {
        let map: HashMap<String, String> = vars
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        EscurelConfig::from_source(&|k: &str| map.get(k).cloned()).unwrap()
    }

    #[test]
    fn ingest_contextualize_defaults_to_structural() {
        let cfg = cfg_from(&[]);
        assert_eq!(cfg.ingest_contextualize, ContextualizeMode::Structural);
    }

    // The write ACL is chosen through the config SOURCE, not the process environment, so an embedded
    // gateway (a test) can pick a mode without a process-global `set_var`. Unset or a typo enforces.
    #[test]
    fn skill_admin_groups_are_read_from_the_config_source_and_a_typo_fails_boot() {
        assert_eq!(
            cfg_from(&[]).skill_write_policy,
            escurel_index::SkillWritePolicy::AdminOnly
        );
        assert_eq!(
            cfg_from(&[("ESCUREL_SKILL_ADMIN_GROUPS", "*")]).skill_write_policy,
            escurel_index::SkillWritePolicy::Open
        );
        assert_eq!(
            cfg_from(&[("ESCUREL_SKILL_ADMIN_GROUPS", "portfolio:tenant-admin")])
                .skill_write_policy,
            escurel_index::SkillWritePolicy::Groups(
                std::iter::once("portfolio:tenant-admin".to_owned()).collect()
            )
        );
        let map: HashMap<String, String> =
            std::iter::once(("ESCUREL_SKILL_ADMIN_GROUPS".to_owned(), "*,ops".to_owned()))
                .collect();
        assert!(matches!(
            EscurelConfig::from_source(&|k: &str| map.get(k).cloned()),
            Err(ConfigError::SkillAdminGroups(_))
        ));
    }

    #[test]
    fn write_acl_is_read_from_the_config_source_and_fails_closed() {
        assert_eq!(cfg_from(&[]).write_acl, crate::WriteAclMode::Enforce);
        assert_eq!(
            cfg_from(&[("ESCUREL_WRITE_ACL", "off")]).write_acl,
            crate::WriteAclMode::Off
        );
        assert_eq!(
            cfg_from(&[("ESCUREL_WRITE_ACL", " Log ")]).write_acl,
            crate::WriteAclMode::Log
        );
        assert_eq!(
            cfg_from(&[("ESCUREL_WRITE_ACL", "of")]).write_acl,
            crate::WriteAclMode::Enforce
        );
    }

    #[test]
    fn ingest_contextualize_env_override_off() {
        let cfg = cfg_from(&[("ESCUREL_INGEST_CONTEXTUALIZE", "off")]);
        assert_eq!(cfg.ingest_contextualize, ContextualizeMode::Off);
    }

    // `ESCUREL_SNAPSHOT_PUBLISH_SECS` (#372): an EXPLICIT `0` must mean
    // what the docs say — the periodic publish task is off, full stop —
    // even when a lake-backed append surface would otherwise want the
    // compaction default. Only the UNSET case may fall back to
    // `DEFAULT_APPEND_COMPACTION_SECS`.
    #[test]
    fn publish_secs_unset_is_distinguishable_from_explicit_zero() {
        let unset = cfg_from(&[]);
        assert_eq!(unset.snapshot_publish_secs, None, "unset stays None");
        let zero = cfg_from(&[("ESCUREL_SNAPSHOT_PUBLISH_SECS", "0")]);
        assert_eq!(zero.snapshot_publish_secs, Some(0), "explicit 0 is Some(0)");
    }

    #[test]
    fn publish_secs_explicit_zero_disables_even_with_lake_appends() {
        assert_eq!(resolve_publish_secs(Some(0), true), 0);
        assert_eq!(resolve_publish_secs(Some(0), false), 0);
    }

    #[test]
    fn publish_secs_unset_defaults_to_compaction_interval_only_on_lake() {
        assert_eq!(
            resolve_publish_secs(None, true),
            DEFAULT_APPEND_COMPACTION_SECS
        );
        assert_eq!(resolve_publish_secs(None, false), 0);
    }

    #[test]
    fn publish_secs_explicit_interval_is_used_verbatim() {
        assert_eq!(resolve_publish_secs(Some(60), true), 60);
        assert_eq!(resolve_publish_secs(Some(60), false), 60);
    }

    // The single-writer boot guard (#371) defaults ON — the topology it
    // refuses is silent data loss — and only an explicit opt-out
    // disables it.
    #[test]
    fn writer_lease_defaults_on_and_only_explicit_opt_out_disables() {
        assert!(cfg_from(&[]).writer_lease, "default is on");
        assert!(
            !cfg_from(&[("ESCUREL_WRITER_LEASE", "off")]).writer_lease,
            "off disables"
        );
        assert!(
            cfg_from(&[("ESCUREL_WRITER_LEASE", "on")]).writer_lease,
            "explicit on stays on"
        );
    }
}

#[cfg(test)]
mod schedule_webhook_secret_tests {
    use super::*;

    #[test]
    fn the_secret_comes_from_the_value_or_the_file_never_both() {
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("secret");
        std::fs::write(&file, "from-file\n").unwrap();
        let path = || Some(file.display().to_string());
        assert_eq!(schedule_webhook_secret(None, None).unwrap(), None);
        assert_eq!(
            schedule_webhook_secret(Some(" ".into()), None).unwrap(),
            None
        );
        assert_eq!(
            schedule_webhook_secret(Some("s".into()), None)
                .unwrap()
                .as_deref(),
            Some("s")
        );
        assert_eq!(
            schedule_webhook_secret(None, path()).unwrap().as_deref(),
            Some("from-file")
        );
        assert!(schedule_webhook_secret(Some("s".into()), path()).is_err());
        assert!(schedule_webhook_secret(None, Some("/nonexistent/secret".into())).is_err());
        std::fs::write(&file, "  \n").unwrap();
        assert!(
            schedule_webhook_secret(None, path()).is_err(),
            "an empty file"
        );
    }
}

/// `ESCUREL_RUN_TRANSCRIPT_RETENTION_DAYS` (crew review PR-1, F13): its three cases pinned here,
/// not by an integration test that sleeps and would pass under the default too.
#[cfg(test)]
mod run_transcript_retention_tests {
    use super::*;
    use std::time::Duration;

    fn retention(value: Option<&str>) -> Result<Option<Duration>, ConfigError> {
        run_transcript_retention(value.map(str::to_owned))
    }

    const DAY: u64 = 86_400;

    #[test]
    fn unset_or_blank_is_the_ninety_day_default() {
        let default = Some(Duration::from_secs(
            DEFAULT_RUN_TRANSCRIPT_RETENTION_DAYS * DAY,
        ));
        assert_eq!(retention(None).unwrap(), default);
        assert_eq!(retention(Some("  ")).unwrap(), default);
    }

    #[test]
    fn zero_keeps_transcripts_forever_and_a_count_is_days() {
        assert_eq!(retention(Some("0")).unwrap(), None);
        assert_eq!(
            retention(Some(" 7 ")).unwrap(),
            Some(Duration::from_secs(7 * DAY))
        );
    }

    #[test]
    fn anything_else_refuses_to_start() {
        for bad in ["abc", "-1", "1.5", "7d"] {
            assert!(
                matches!(
                    retention(Some(bad)),
                    Err(ConfigError::InvalidValue {
                        var: "ESCUREL_RUN_TRANSCRIPT_RETENTION_DAYS",
                        ..
                    })
                ),
                "{bad:?} must be refused"
            );
        }
    }
}
