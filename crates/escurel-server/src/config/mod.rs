//! `ESCUREL_*` configuration surface + backend wiring for the
//! deployable `escurel-server` binary.
//!
//! [`EscurelConfig::from_env`] reads the 12-factor config surface
//! (principle 3): a TOML base file at `$ESCUREL_CONFIG` (optional)
//! overlaid by `ESCUREL_*` environment variables. The variable names
//! are the ones the substrate Kamal deploy contract pins
//! (`kamal/dz-escurel/deploy.yml` in the substrate repo, via Secret
//! Manager) and the spec config table
//! (`docs/spec/README.md §Configuration`) — they are the binary's
//! locked config surface.
//!
//! [`EscurelConfig::build`] turns the parsed config into a
//! [`crate::ServerConfig`] plus the live backends it references
//! (LaneStore, embedder, OIDC verifier, quota manager, tenant store,
//! indexer, CRDT backend). The embedder is wrapped in a
//! [`ReloadableEmbedder`] so a *degraded start* (model failed to
//! load) can boot with a placeholder and be hot-reloaded later by the
//! `embedding_reload` admin RPC — see the module docs on
//! [`ReloadableEmbedder`].
//!
//! ## Environment variables
//!
//! The complete table (every `ESCUREL_*` variable the binaries read, with its default and meaning) is
//! GENERATED from [`crate::config_keys::CONFIG_KEYS`] into
//! [`docs/deploy/env.md`](../../../../docs/deploy/env.md) by `escurel-server --print-config-keys`; a test
//! (`tests/suite/config_keys.rs`) fails when a variable is read but not registered, registered but not
//! read, or when that file is stale. Add a new variable to the registry in the same change that reads it.

mod auth;
mod boot;
mod embedding;
mod env;
mod local;
mod mirror;
mod storage;

use std::path::PathBuf;
use std::sync::Arc;

use escurel_embed::ReloadableEmbedder;
use escurel_index::backend::ContextualizeMode;
use escurel_index::snapshot::{LakeConfig, SnapshotError, WriterLease};
use escurel_quota::QuotaConfig;
use thiserror::Error;

pub use auth::{AuthConfig, SigningConfig};
pub(crate) use embedding::log_embedding_space;
pub use embedding::{EmbeddingProvider, RerankMode};
pub(crate) use env::secret_or_file;
pub use env::{
    DEFAULT_APPEND_COMPACTION_SECS, DEFAULT_FTS_REFRESH_SECS,
    DEFAULT_RUN_TRANSCRIPT_RETENTION_DAYS, EnvSource, OsEnv,
};
pub use mirror::{
    GraphRemote, MIRROR_HOLD_STEPS, MirrorConfig, MirrorDirectory, MirrorMode, MirrorRemote,
    mirror_config_alone, mirror_instance_id_if_any, mirror_remote_client,
};
pub use storage::{DuckVfsConfig, GcsConfig, S3Config};

/// Where an append-shaped surface (chat history, the event bus) lives
/// when the index backend is DuckLake.
///
/// `Postgres` (the default) is the DuckLake-PR-8/9 shape: a shared table
/// in the catalog's own database. `DuckLake` puts the same table in the
/// lake, i.e. Parquet on the object store, so the payload follows
/// `DATA_PATH` rather than the catalog — the difference matters when the
/// catalog and the object store are in different jurisdictions or under
/// different data-residency rules.
///
/// The default is `Postgres` because that is the shape already deployed;
/// switching is an explicit operator decision with the trade-offs in
/// `docs/spec/storage.md`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AppendBackend {
    Postgres,
    DuckLake,
}

/// Storage backend selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StorageBackend {
    Fs,
    S3,
    Gcs,
    /// Any filesystem DuckDB can reach, selected by the scheme of
    /// `ESCUREL_STORAGE_DUCKVFS_ROOT` — `gdrive://` above all, but equally
    /// `s3://`, `gs://` or a local path. One backend rather than one per
    /// provider, because the dispatch happens inside DuckDB.
    DuckVfs,
}

/// When to drop + rebuild the derived DuckDB index at boot
/// (`ESCUREL_REBUILD_INDEX_ON_BOOT`).
///
/// The DuckDB file is a *derived* cache reconstructable from the canonical
/// markdown LaneStore. `Always` drops it on every start so the process
/// rebuilds a fresh index — the container default, because `vss`'s
/// experimental HNSW persistence segfaults when a restarted process reloads
/// the on-disk index (see the Dockerfile note). `IfMissing` (the binary
/// default) keeps an existing index and only rebuilds when the file is
/// absent (a fresh host / wiped volume) — fast restarts, no re-embed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RebuildIndexOnBoot {
    /// Drop the derived DuckDB at boot and rebuild from the LaneStore.
    Always,
    /// Keep an existing derived DuckDB; rebuild only when it is missing.
    IfMissing,
}

/// `IndexStore` backend selector (`ESCUREL_INDEX_BACKEND`, DuckLake PR 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum IndexBackend {
    /// The classic one-DuckDB-file-per-tenant backend
    /// ([`SingleFileStore`]). The only backend before this PR.
    SingleFile,
    /// A Postgres-catalog DuckLake, published by a writer and adopted
    /// by readers (`escurel_index::snapshot::{attach_lake, adopt_lake}`).
    DuckLake,
}

/// This instance's role (`ESCUREL_ROLE`, DuckLake PR 6). A `Reader`
/// requires [`IndexBackend::DuckLake`] — there is no such thing as a
/// single-file reader, because a single-file DuckDB has exactly one
/// writer-serving instance by construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ServerRole {
    /// Owns the canonical index; may attach + publish a DuckLake.
    Writer,
    /// Serves a read-only copy adopted from a published DuckLake
    /// snapshot; no local single-file DuckDB, no CRDT/chat surface.
    Reader,
}

/// Fold a per-tenant [`QuotaOverride`](escurel_types::QuotaOverride) onto a
/// base [`QuotaConfig`] — each `Some` field wins, `None` inherits (#247).
pub(crate) fn apply_quota_override(
    mut base: QuotaConfig,
    over: escurel_types::QuotaOverride,
) -> QuotaConfig {
    if let Some(v) = over.queries_per_minute {
        base.queries_per_minute = v;
    }
    if let Some(v) = over.writes_per_minute {
        base.writes_per_minute = v;
    }
    if let Some(v) = over.embeds_per_minute {
        base.embeds_per_minute = v;
    }
    if let Some(v) = over.concurrent_sessions {
        base.concurrent_sessions = v;
    }
    if let Some(v) = over.max_blob_bytes {
        base.max_blob_bytes = v;
    }
    base
}

/// Errors raised while loading config or building backends.
#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("reading config file {path}: {source}")]
    ReadFile {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("parsing TOML config {path}: {source}")]
    ParseToml {
        path: String,
        #[source]
        source: toml::de::Error,
    },
    #[error("invalid value for {var}: {value:?} ({reason})")]
    InvalidValue {
        var: &'static str,
        value: String,
        reason: &'static str,
    },
    /// `ESCUREL_AUTH_ROLE_TOOLS` names an unknown or non-agent tool, a reserved role, or is
    /// malformed. Fatal at boot: a typo in a security allow-list must not start a gateway.
    #[error("invalid value for ESCUREL_AUTH_ROLE_TOOLS: {0}")]
    RoleTools(String),
    /// Roles whose drafts must carry a signed run identity.
    #[error("invalid value for ESCUREL_AUTH_ROLE_REQUIRES_RUN: {0}")]
    RoleRequiresRun(String),
    /// `ESCUREL_SKILL_ADMIN_GROUPS` mixes `*` with group names or names a structural group.
    /// Fatal at boot: a typo must not leave the skill-page rule other than the operator meant.
    #[error("invalid value for ESCUREL_SKILL_ADMIN_GROUPS: {0}")]
    SkillAdminGroups(String),
    /// The chat-bridge trust (`ESCUREL_AUTH_BRIDGE_*`) is incomplete or names an issuer the
    /// gateway does not trust. Fatal at boot: a restriction that cannot bind must not start.
    #[error("invalid chat-bridge trust: {0}")]
    Bridge(String),
    /// The verified-identities claim (`ESCUREL_AUTH_IDENTITIES_*`) names a claim the gateway reads
    /// for something else, or trusts an issuer that is not trusted at all. Fatal at boot.
    #[error("invalid verified-identities configuration: {0}")]
    Identities(String),
    #[error("{var} is required when ESCUREL_STORAGE_BACKEND={backend}")]
    MissingStorageField {
        var: &'static str,
        backend: &'static str,
    },
    #[error(
        "ESCUREL_STORAGE_BACKEND={backend} requires the `{feature}` cargo feature; \
         this binary was built without it"
    )]
    StorageFeatureDisabled {
        backend: &'static str,
        feature: &'static str,
    },
    #[error("{var} is required when ESCUREL_INDEX_BACKEND=ducklake")]
    MissingLakeField { var: &'static str },
    #[error(
        "another live escurel writer already holds the single-writer lease on this \
         DuckLake catalog — ESCUREL_ROLE=writer is single-instance: two concurrent \
         writers each publish their own snapshot of the whole lake and prune parquet \
         the other just committed, silently losing acknowledged writes (#371). Run \
         one writer + N readers. If the holder is a stale session, end it; to bypass \
         the guard at your own risk, set ESCUREL_WRITER_LEASE=off"
    )]
    WriterLeaseHeld,
    #[error(
        "acquiring the single-writer lease on the DuckLake catalog failed: {reason}. \
         The lease client speaks plain TCP (no TLS); if this catalog requires TLS, \
         set ESCUREL_WRITER_LEASE=off to skip the guard — and guarantee a single \
         writer yourself (#371)"
    )]
    WriterLeaseAcquire { reason: String },
    #[error(
        "ESCUREL_EMBEDDING_PROVIDER={provider} requires the `{feature}` cargo feature; \
         this binary was built without it"
    )]
    EmbedderFeatureDisabled {
        provider: &'static str,
        feature: &'static str,
    },
    #[error("{provider} embedder requires {var} to be set")]
    MissingEmbedderField {
        provider: &'static str,
        var: &'static str,
    },
    #[error("local server lock {path} held: {detail}")]
    LocalLockHeld { path: String, detail: String },
    #[error("creating data dir {path} (ESCUREL_SERVER_DATA_DIR / HOME): {source}")]
    DataDir {
        path: String,
        #[source]
        source: std::io::Error,
    },
    #[error("opening DuckDB at {path}: {source}")]
    DuckdbOpen {
        path: String,
        #[source]
        source: duckdb::Error,
    },
    #[error("applying DuckDB migrations: {0}")]
    Migrate(#[from] escurel_index::schema::MigrationError),
    #[error("building indexer: {0}")]
    Indexer(#[from] escurel_index::IndexerError),
    /// The CRDT op-log re-homing attach (`DuckdbCrdtBackend::
    /// attach_shared_pg`, DuckLake PR 10) failed on the session-actor
    /// connection.
    #[error("crdt pg attach failed: {0}")]
    CrdtPg(#[from] escurel_crdt::Error),
}

/// Map an [`IndexStore`](escurel_index::snapshot::IndexStore) open failure back onto the exact
/// [`ConfigError`] variants the inline boot used to produce, so the
/// fatal-boot error surface is unchanged by the seam extraction.
impl From<SnapshotError> for ConfigError {
    fn from(e: SnapshotError) -> Self {
        match e {
            SnapshotError::DataDir { path, source } => ConfigError::DataDir { path, source },
            SnapshotError::DuckdbOpen { path, source } => ConfigError::DuckdbOpen { path, source },
            SnapshotError::Migrate(m) => ConfigError::Migrate(m),
            SnapshotError::Indexer(i) => ConfigError::Indexer(i),
            // Unreachable from `SingleFileStore::open`; kept total so the
            // `?` conversion compiles for any IndexStore backend.
            SnapshotError::Unsupported(reason) => ConfigError::InvalidValue {
                var: "ESCUREL_SERVER_DATA_DIR",
                value: String::new(),
                reason,
            },
            // DuckLake variants (PR 3) — also unreachable from
            // `SingleFileStore::open`; the server grows a lake config
            // surface in a later PR (5-6). Mapped mechanically so the
            // conversion stays total.
            // A publish refusal is a runtime guard, not a boot failure —
            // unreachable from an IndexStore open. Mapped so the conversion
            // stays total.
            SnapshotError::RefusedEmptyPublish { lake_pages } => ConfigError::InvalidValue {
                var: "ESCUREL_DUCKLAKE_CATALOG_DSN",
                value: lake_pages.to_string(),
                reason: "refused to publish an empty corpus over a populated lake",
            },
            SnapshotError::RefusedPartialPublish { lake_pages, .. } => ConfigError::InvalidValue {
                var: "ESCUREL_DUCKLAKE_CATALOG_DSN",
                value: lake_pages.to_string(),
                reason: "refused to publish a corpus far smaller than the lake it overwrites",
            },
            SnapshotError::LakePagesUnreadable { .. } => ConfigError::InvalidValue {
                var: "ESCUREL_DUCKLAKE_CATALOG_DSN",
                value: String::new(),
                reason: "refused to publish: the lake's page count could not be read",
            },
            SnapshotError::RefusedIncompleteIndex => ConfigError::InvalidValue {
                var: "ESCUREL_DUCKLAKE_CATALOG_DSN",
                value: String::new(),
                reason: "refused to publish a partial index (a rebuild did not finish)",
            },
            SnapshotError::InvalidLakeConfig(value) => ConfigError::InvalidValue {
                var: "ESCUREL_DUCKLAKE_CATALOG_DSN",
                value,
                reason: "invalid lake config",
            },
            // Only `events-copy` produces this; it is not an IndexStore open failure.
            SnapshotError::EventsCopy(value) => ConfigError::InvalidValue {
                var: "ESCUREL_DUCKLAKE_CATALOG_DSN",
                value,
                reason: "events copy refused or failed",
            },
            // Snapshot GC runs after boot, never from an IndexStore open.
            SnapshotError::GcTask(value) => ConfigError::InvalidValue {
                var: "ESCUREL_SNAPSHOT_KEEP",
                value,
                reason: "lake snapshot GC task failed",
            },
            SnapshotError::LakeSql(source) => ConfigError::DuckdbOpen {
                path: "ducklake".to_owned(),
                source,
            },
            SnapshotError::LakeIncompatible(value) => ConfigError::InvalidValue {
                var: "ESCUREL_DUCKLAKE_CATALOG_DSN",
                value,
                reason: "lake incompatible with this reader",
            },
            // DuckLake PR 10 — the indexer's OWN crdt-pg attach
            // (`Indexer::attach_crdt_pg`) failing on the indexer's own
            // connection maps onto the same `ConfigError::CrdtPg` variant
            // as `DuckdbCrdtBackend::attach_shared_pg`'s failure below.
            SnapshotError::Crdt(e) => ConfigError::CrdtPg(e),
        }
    }
}

/// Resolved, validated configuration for the server binary.
#[derive(Clone)]
pub struct EscurelConfig {
    pub mode: crate::local_mode::ServerMode,
    pub log_format: crate::local_mode::LogFormat,
    pub local_token_file: Option<PathBuf>,
    pub local_config_path: Option<PathBuf>,
    pub local_confirm_reembed: bool,
    pub default_workspace: Option<String>,
    pub workspaces: Vec<crate::local_mode::WorkspaceConfig>,
    pub fts_refresh: Option<std::time::Duration>,
    pub version: String,
    pub env: String,
    pub data_dir: PathBuf,
    pub listen_http: String,
    pub listen_explicit: bool,
    pub tenant: String,
    pub storage_backend: StorageBackend,
    pub s3: Option<S3Config>,
    pub gcs: Option<GcsConfig>,
    pub duckvfs: Option<DuckVfsConfig>,
    pub auth: Option<AuthConfig>,
    /// `ESCUREL_AUTH_SIGNING_*` (workbench backend P2-6); `None` = the
    /// gateway cannot mint.
    pub signing: Option<SigningConfig>,
    /// `ESCUREL_AUTH_BRIDGE_PRINCIPAL_TEMPLATE` + `ESCUREL_AUTH_GROUP_DIRECTORIES` (#830); `None` =
    /// `mint_user_token` refuses `unsupported`.
    pub bridge_mint: Option<crate::group_directory::BridgeMintConfig>,
    pub embedding_provider: EmbeddingProvider,
    pub embedding_model: Option<String>,
    pub embedding_device: String,
    pub embedding_dim: usize,
    /// `ESCUREL_EMBEDDER_REQUIRED` (default `false`): when `true`, a failed
    /// real-embedder load aborts the boot instead of silently degrading to a
    /// zero-vector `ZeroEmbedder` (FTS-only retrieval). Off preserves the
    /// degrade-then-reload baseline — keyless dev/CI boots (loaded zero
    /// fallback) and air-gapped recovery via the `embedding_reload` admin RPC
    /// keep working. See #299.
    pub embedder_required: bool,
    pub gemini_api_key: Option<String>,
    /// `ESCUREL_EMBEDDING_GEMINI_API_KEY_FILE` (or `[embedding] api_key_file`):
    /// file holding the Gemini API key. Takes precedence over env-var keys.
    pub gemini_api_key_file: Option<String>,
    /// `ESCUREL_EMBEDDING_OPENAI_BASE_URL`: the `…/v1` base of an
    /// OpenAI-compatible embeddings endpoint (`openai`, `openrouter`, and
    /// `alibaba` each have a default).
    pub embedding_openai_base_url: Option<String>,
    /// `ESCUREL_EMBEDDING_OPENAI_API_KEY_FILE`: the file holding its key.
    /// Takes precedence over env-var keys when set.
    pub embedding_openai_api_key_file: Option<String>,
    /// `ESCUREL_OPENAI_API_KEY` / `OPENAI_API_KEY` for `provider=openai` (redacted in `Debug`).
    pub embedding_openai_api_key: Option<secrecy::SecretString>,
    /// `ESCUREL_OPENROUTER_API_KEY` / `OPENROUTER_API_KEY` for `provider=openrouter` (redacted in `Debug`).
    pub embedding_openrouter_api_key: Option<secrecy::SecretString>,
    /// `ESCUREL_EMBEDDING_OPENAI_BATCH`: texts per request (alibaba 10, others 16).
    pub embedding_openai_batch: Option<usize>,
    /// `ESCUREL_EMBEDDING_OPENAI_SEND_DIMENSIONS`: send `dimensions` (default on).
    pub embedding_openai_send_dimensions: bool,
    /// Second-stage rerank mode (`[retrieval].rerank`, default-on where the
    /// `rerank` feature is built). `Off` reproduces first-stage-only ranking.
    pub rerank_mode: RerankMode,
    /// How many fused candidates feed the reranker (`rerank_candidates`).
    pub rerank_candidates: usize,
    /// Reranker model — an HF repo id (e.g. `BAAI/bge-reranker-v2-m3`) or a
    /// local directory holding `config.json` + `tokenizer.json` +
    /// `model.safetensors` (the air-gapped substrate bake).
    pub rerank_model: String,
    /// Inference device for the reranker (informational; candle is CPU today).
    pub rerank_device: String,
    /// Matryoshka two-pass vector search (`[retrieval].two_pass`, issue #218).
    /// `false` (default) keeps single-pass full-dimension search.
    pub two_pass: bool,
    /// Truncated dimension for the two-pass coarse shortlist (`coarse_dim`).
    pub coarse_dim: usize,
    /// Coarse-pass shortlist size handed to the full-dim rescore
    /// (`coarse_candidates`).
    pub coarse_candidates: usize,
    /// Wall-clock bound on ONE authored query's execution (#455).
    ///
    /// DuckDB has no statement timeout, and the Indexer holds one connection
    /// behind a mutex — so an unbounded runaway query holds the tenant's whole
    /// read surface for as long as it runs. `0` disables the bound.
    /// Source: `ESCUREL_QUERY_TIMEOUT_MS`.
    pub query_timeout_ms: u64,
    /// Request-body limit of `POST /mcp` in bytes. Source: `ESCUREL_MCP_MAX_BODY_BYTES`.
    pub mcp_max_body_bytes: usize,
    /// Default MCP tool profile served on `POST /mcp` (`ESCUREL_MCP_TOOL_PROFILE`).
    pub mcp_tool_profile: crate::ToolProfile,
    /// Request-body limit of `POST /ingest/upload` in bytes (the base64 JSON body, so about a
    /// third above the file size). Source: `ESCUREL_INGEST_MAX_BODY_BYTES`.
    pub ingest_max_body_bytes: usize,
    /// Optional built demo bundle (Flutter web `build/web`) to serve
    /// at `/`. `None` → no static serving. Set from
    /// `ESCUREL_SERVE_DEMO_DIR`.
    pub demo_dir: Option<PathBuf>,
    /// Optional directory of markdown to seed into the tenant at boot
    /// (e.g. `examples/crm-demo`). `None` → no seeding. Idempotent.
    /// Set from `ESCUREL_SEED_DIR`.
    pub seed_dir: Option<PathBuf>,
    /// Optional outbound capture webhook URL (`ESCUREL_WEBHOOK_URL`).
    /// `Some` → `capture_event` fires a fire-and-forget POST of the new
    /// event; `None` (default) disables it.
    pub webhook_url: Option<String>,
    /// Optional shared secret authenticating the outbound capture
    /// webhook (`ESCUREL_WEBHOOK_SECRET`). When set, the gateway signs
    /// each POST body with HMAC-SHA256 and sends it as
    /// `X-Escurel-Webhook-Signature: sha256=<hex>`; the runner verifies
    /// it against the same secret. `None` (default) leaves the POST
    /// unsigned.
    pub webhook_secret: Option<String>,
    /// The secret a `POST /hooks/schedule/<skill>` must be signed with
    /// (`ESCUREL_SCHEDULE_WEBHOOK_SECRET[_FILE]`, #827). `None` (default)
    /// leaves the endpoint unmounted.
    pub schedule_webhook_secret: Option<String>,
    /// Optional shared secret signing/verifying skill packs
    /// (`ESCUREL_PACK_SECRET`, REQ-PACK-02). `None` (default) disables
    /// the pack surface fail-closed: `export_pack` refuses rather than
    /// emit an unverifiable bundle.
    pub pack_secret: Option<String>,
    /// Per-tenant secret keying the async-operation idempotency slug
    /// (`ESCUREL_OPERATION_SLUG_SECRET`, async-ops Phase-4 F-4). `Some` → the
    /// slug is an HMAC a peer cannot compute; `None` (dev) → peer-computable.
    pub operation_slug_secret: Option<String>,
    /// Dedicated Prometheus `/metrics` listener
    /// (`ESCUREL_OBSERVABILITY_METRICS_LISTEN`, default
    /// `0.0.0.0:9090`). `None` when explicitly emptied — disables
    /// scraping.
    pub metrics_listen: Option<String>,
    /// Document contextual-retrieval mode (GH #216, Variant A). Set from
    /// `ESCUREL_INGEST_CONTEXTUALIZE` (`off` | `structural`); default
    /// `structural`. Threaded into the per-tenant `Indexer` so both the live
    /// ingest worker and the rebuild path situate chunks with a
    /// `[<title> › <heading path> › p.<page>]` context (stored beside the
    /// verbatim body; feeds the dense/FTS/rerank representations only).
    pub ingest_contextualize: ContextualizeMode,
    /// Per-instance write-ACL mode (`ESCUREL_WRITE_ACL`: `off` | `log` | `enforce`; unset or unknown
    /// enforces). Read through the config source like every other key, so an embedded gateway built
    /// from an injected map (a test) can choose it without touching the process-global environment.
    pub write_acl: crate::WriteAclMode,
    /// Who may write a skill page and promote a draft of one (`ESCUREL_SKILL_ADMIN_GROUPS`: unset =
    /// `escurel:admin` only, `*` = every writer, else comma-separated groups).
    pub skill_write_policy: escurel_index::SkillWritePolicy,
    /// The operator's egress policy (`ESCUREL_EGRESS_*`, `ESCUREL_SQL_FILE_DIRS`, `ESCUREL_SQL_OBJECT_PREFIXES`):
    /// what an outbound call and a SQL source may reach. Read through the config source like every other
    /// key, and judged from the very first view rebuild of the boot: the credential policy built from it
    /// is installed on the indexer before anything is rebuilt (a stored binding is re-judged when the
    /// writer starts, not only when it was written).
    pub egress: crate::egress::EgressPolicy,
    /// DuckDB VFS artifact/document ingestion policy (`ESCUREL_INGEST_VFS_*`,
    /// inheriting `sql_file_dirs`, `sql_object_prefixes`, `duckvfs`, `s3`, and `lake` secrets).
    pub vfs_ingest: crate::vfs_ingest::VfsIngestConfig,
    /// How long one `instances: rows` source query may run (`ESCUREL_ROWS_QUERY_TIMEOUT_SECS`,
    /// default 30): interrupted past it, and enforced by a Postgres server itself.
    pub rows_query_timeout: std::time::Duration,
    /// libpq `connect_timeout` for a network database source (`ESCUREL_SQL_CONNECT_TIMEOUT_SECS`,
    /// default 5): a black-holed host must not hold the tenant's index connection for minutes.
    pub sql_connect_timeout: std::time::Duration,
    /// Budget of one sql_view search-projection capture (`ESCUREL_SQL_VIEW_CAPTURE_TIMEOUT_SECS`,
    /// default 300): a capture scans its whole source; a hung read is interrupted and the previous
    /// projection kept (#855).
    pub sql_view_capture_timeout: std::time::Duration,
    /// Whether to drop + rebuild the derived DuckDB index at boot
    /// (`ESCUREL_REBUILD_INDEX_ON_BOOT`; default `if-missing`). The container
    /// image sets `always` to sidestep the HNSW-persistence-reload segfault.
    pub rebuild_index_on_boot: RebuildIndexOnBoot,
    /// `IndexStore` backend selector (`ESCUREL_INDEX_BACKEND`, default
    /// `single-file`, DuckLake PR 6).
    pub index_backend: IndexBackend,
    /// This instance's role (`ESCUREL_ROLE`, default `writer`).
    pub role: ServerRole,
    /// Mirror concurrency and approval mode (`ESCUREL_MIRROR_MODE`, default `four-eyes`).
    pub mirror_mode: MirrorMode,
    /// The remote store mirror; `None` (the default) mirrors nothing.
    pub mirror: Option<MirrorConfig>,
    /// The DuckLake this instance attaches to/adopts from. `Some` iff
    /// `index_backend == DuckLake`; validated + built from the
    /// `ESCUREL_DUCKLAKE_*` vars at [`EscurelConfig::from_env`] time.
    pub lake: Option<LakeConfig>,
    /// DSN for the shared Postgres holding the CRDT op-log and snapshots
    /// (`ESCUREL_CRDT_PG_DSN`). Defaults to the lake catalog DSN, which is
    /// where DuckLake PR 10 put these tables.
    ///
    /// Separate from the catalog DSN because the two carry different kinds
    /// of data: the catalog holds lake *metadata*, whereas `crdt_ops` /
    /// `crdt_snapshots` hold customer document bytes. Co-locating them is
    /// a deployment choice, not a structural requirement — with this knob,
    /// relocating the payload later is configuration rather than a code
    /// change. `Some` iff `index_backend == DuckLake` and the catalog is
    /// Postgres-shaped.
    pub crdt_pg_dsn: Option<String>,
    /// Where chat history lives under the DuckLake index backend
    /// (`ESCUREL_CHAT_BACKEND`). Ignored for the single-file backend.
    pub chat_backend: AppendBackend,
    /// Where the event bus lives under the DuckLake index backend
    /// (`ESCUREL_EVENTS_BACKEND`). Ignored for the single-file backend.
    pub events_backend: AppendBackend,
    /// A reader's background lake-poll interval, seconds
    /// (`ESCUREL_SNAPSHOT_REFRESH_SECS`, default `30`). Unused by a
    /// writer or the single-file backend.
    pub snapshot_refresh_secs: u64,
    /// A writer's optional periodic publish interval, seconds
    /// (`ESCUREL_SNAPSHOT_PUBLISH_SECS`). `Some(0)` = explicitly
    /// disabled, manual-only via the `publish_snapshot` admin tool.
    /// `None` (unset) = disabled UNLESS a lake-backed append surface
    /// needs the task for compaction, in which case
    /// [`DEFAULT_APPEND_COMPACTION_SECS`] applies — see
    /// [`resolve_publish_secs`] (#372). Unused by a reader or the
    /// single-file backend.
    pub snapshot_publish_secs: Option<u64>,
    /// DuckLake snapshot retention count (`ESCUREL_SNAPSHOT_KEEP`,
    /// default `5`). `0` disables the GC pass a successful publish runs
    /// afterwards.
    pub snapshot_keep: u32,
    /// `ESCUREL_APPEND_COMPACT_MIN_FILES`: the publish task rewrites a lake-backed append table (events, drafts,
    /// chat) only once it holds this many data files, so an idle tick uploads nothing. Default
    /// [`escurel_index::snapshot::DEFAULT_APPEND_COMPACT_MIN_FILES`].
    pub append_compact_min_files: u32,
    /// The single-writer boot guard (`ESCUREL_WRITER_LEASE`, default on;
    /// `off` disables). A ducklake WRITER against a Postgres catalog
    /// takes a catalog advisory lock at boot and refuses to start when
    /// another live writer holds it — two writers silently lose
    /// acknowledged writes (#371). Ignored by readers, the single-file
    /// backend, and non-Postgres (dev/test) catalogs.
    pub writer_lease: bool,
}

impl std::fmt::Debug for EscurelConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Self {
            mode,
            log_format,
            local_token_file,
            local_config_path,
            local_confirm_reembed,
            default_workspace,
            workspaces,
            fts_refresh,
            version,
            env,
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
        } = self;
        let redacted_gemini = gemini_api_key.as_ref().map(|_| "<redacted>");
        f.debug_struct("EscurelConfig")
            .field("mode", mode)
            .field("log_format", log_format)
            .field("local_token_file", local_token_file)
            .field("local_config_path", local_config_path)
            .field("local_confirm_reembed", local_confirm_reembed)
            .field("default_workspace", default_workspace)
            .field("workspaces", workspaces)
            .field("fts_refresh", fts_refresh)
            .field("version", version)
            .field("env", env)
            .field("data_dir", data_dir)
            .field("listen_http", listen_http)
            .field("listen_explicit", listen_explicit)
            .field("tenant", tenant)
            .field("storage_backend", storage_backend)
            .field("s3", s3)
            .field("gcs", gcs)
            .field("duckvfs", duckvfs)
            .field("auth", auth)
            .field("signing", signing)
            .field("bridge_mint", bridge_mint)
            .field("embedding_provider", embedding_provider)
            .field("embedding_model", embedding_model)
            .field("embedding_device", embedding_device)
            .field("embedding_dim", embedding_dim)
            .field("embedder_required", embedder_required)
            .field("gemini_api_key", &redacted_gemini)
            .field("gemini_api_key_file", gemini_api_key_file)
            .field("embedding_openai_base_url", embedding_openai_base_url)
            .field(
                "embedding_openai_api_key_file",
                embedding_openai_api_key_file,
            )
            .field("embedding_openai_api_key", embedding_openai_api_key)
            .field("embedding_openrouter_api_key", embedding_openrouter_api_key)
            .field("embedding_openai_batch", embedding_openai_batch)
            .field(
                "embedding_openai_send_dimensions",
                embedding_openai_send_dimensions,
            )
            .field("rerank_mode", rerank_mode)
            .field("rerank_candidates", rerank_candidates)
            .field("rerank_model", rerank_model)
            .field("rerank_device", rerank_device)
            .field("two_pass", two_pass)
            .field("coarse_dim", coarse_dim)
            .field("coarse_candidates", coarse_candidates)
            .field("query_timeout_ms", query_timeout_ms)
            .field("mcp_max_body_bytes", mcp_max_body_bytes)
            .field("mcp_tool_profile", mcp_tool_profile)
            .field("ingest_max_body_bytes", ingest_max_body_bytes)
            .field("demo_dir", demo_dir)
            .field("seed_dir", seed_dir)
            .field("webhook_url", webhook_url)
            .field("webhook_secret", webhook_secret)
            .field("schedule_webhook_secret", schedule_webhook_secret)
            .field("pack_secret", pack_secret)
            .field("operation_slug_secret", operation_slug_secret)
            .field("metrics_listen", metrics_listen)
            .field("ingest_contextualize", ingest_contextualize)
            .field("write_acl", write_acl)
            .field("skill_write_policy", skill_write_policy)
            .field("egress", egress)
            .field("vfs_ingest", vfs_ingest)
            .field("rows_query_timeout", rows_query_timeout)
            .field("sql_connect_timeout", sql_connect_timeout)
            .field("sql_view_capture_timeout", sql_view_capture_timeout)
            .field("rebuild_index_on_boot", rebuild_index_on_boot)
            .field("index_backend", index_backend)
            .field("role", role)
            .field("mirror_mode", mirror_mode)
            .field("mirror", mirror)
            .field("lake", lake)
            .field("crdt_pg_dsn", crdt_pg_dsn)
            .field("chat_backend", chat_backend)
            .field("events_backend", events_backend)
            .field("snapshot_refresh_secs", snapshot_refresh_secs)
            .field("snapshot_publish_secs", snapshot_publish_secs)
            .field("snapshot_keep", snapshot_keep)
            .field("append_compact_min_files", append_compact_min_files)
            .field("writer_lease", writer_lease)
            .finish()
    }
}

/// A fully-wired, booted server plus the handles a long-running
/// process needs to keep alive (tempdirs, the reloadable embedder).
pub struct BootedServer {
    pub handle: crate::ServerHandle,
    /// The reloadable embedder seam — the `embedding_reload` admin
    /// RPC swaps a freshly-loaded model in here without restarting.
    pub embedder: Arc<ReloadableEmbedder>,
    /// A ducklake reader's background poll/adopt/hot-swap loop
    /// (DuckLake PR 6). `Some` only for `ESCUREL_INDEX_BACKEND=ducklake`
    /// together with `ESCUREL_ROLE=reader`; the caller (`main.rs`) must
    /// shut it down alongside `handle` on SIGTERM so the task doesn't
    /// outlive the process's other background work.
    pub refresh_handle: Option<crate::snapshot_refresh::RefreshHandle>,
    /// A ducklake writer's optional periodic publish loop (DuckLake PR
    /// 7). `Some` only for `ESCUREL_INDEX_BACKEND=ducklake` +
    /// `ESCUREL_ROLE=writer` + `ESCUREL_SNAPSHOT_PUBLISH_SECS > 0`; the
    /// caller must shut it down alongside `handle` on SIGTERM, same as
    /// `refresh_handle`.
    pub publish_handle: Option<crate::snapshot_publish::PublishHandle>,
    /// The held single-writer lease on the DuckLake catalog (#371).
    /// `Some` only for `ESCUREL_INDEX_BACKEND=ducklake` +
    /// `ESCUREL_ROLE=writer` + a Postgres catalog + the guard enabled
    /// (`ESCUREL_WRITER_LEASE`, default on). Keep it alive for the
    /// process lifetime: dropping it ends the catalog session and
    /// releases the advisory lock for a successor.
    pub writer_lease: Option<WriterLease>,
    /// Single-instance advisory lock on `<data_dir>/server.lock` in `ESCUREL_MODE=local`.
    pub local_lock: Option<crate::local_mode::LocalInstanceLock>,
}

impl EscurelConfig {
    /// Create the data dir (`ESCUREL_SERVER_DATA_DIR`, mode 0700) and, when `HOME` is set, the DuckDB home
    /// it names. DuckDB resolves its home from `$HOME` and refuses to open a connection at all when that
    /// directory is missing (`Can't find the home directory at ...`); the substrate pods point `HOME` at the
    /// data dir on a fresh emptyDir, so every path that touches DuckDB before a server has ever booted (the
    /// first `migrate-kind-job` step, `lake-upgrade`) must create it first. Idempotent.
    pub fn ensure_data_dir(&self) -> Result<(), ConfigError> {
        let create = |path: &std::path::Path| -> Result<(), ConfigError> {
            let mut b = std::fs::DirBuilder::new();
            b.recursive(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt as _;
                b.mode(0o700);
            }
            b.create(path).map_err(|source| ConfigError::DataDir {
                path: path.display().to_string(),
                source,
            })
        };
        create(&self.data_dir)?;
        if let Some(home) = std::env::var_os("HOME").filter(|h| !h.is_empty()) {
            create(std::path::Path::new(&home))?;
        }
        Ok(())
    }

    /// Whether this config emits structured JSON logs (vs pretty logs).
    #[must_use]
    pub fn resolve_json_logs(&self) -> bool {
        self.log_format.resolve_json_logs(self.mode)
    }
}

/// Say, once at boot, that list cursors will not survive a restart when `ESCUREL_CURSOR_KEY` was not set.
///
/// An unset key is signed per process: after a gateway restart every stored cursor (a runner's tail cursor, a
/// client's page cursor) answers `invalid_cursor`. Called from [`EscurelConfig::build`] after the key is
/// applied and telemetry is installed, so the line is not lost; the in-process test harness bypasses `build`.
pub fn warn_if_cursor_key_unset() {
    if !escurel_index::cursor::key_configured() {
        tracing::warn!(
            "ESCUREL_CURSOR_KEY is not set: list cursors are signed with a key that dies with this process, so \
             after a restart every stored cursor answers invalid_cursor (set a shared key of at least 32 bytes, \
             e.g. `openssl rand -hex 32`, on every replica)"
        );
    }
}
