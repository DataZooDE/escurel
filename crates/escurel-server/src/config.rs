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
//! [`docs/deploy/env.md`](../../../docs/deploy/env.md) by `escurel-server --print-config-keys`; a test
//! (`tests/suite/config_keys.rs`) fails when a variable is read but not registered, registered but not
//! read, or when that file is stale. Add a new variable to the registry in the same change that reads it.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use duckdb::Connection;
use escurel_admin::FsTenantStore;
use escurel_auth::{OidcConfig, OidcVerifier};
use escurel_crdt::{CrdtBackend, DuckdbCrdtBackend};
use escurel_embed::{Embedder, ReloadableEmbedder, ZeroEmbedder};
use escurel_index::backend::ContextualizeMode;
use escurel_index::snapshot::{
    AttachRetrievalFn, LakeConfig, ObjectStoreSecret, SingleFileStore, SnapshotError, WriterLease,
    adopt_lake, adopt_lake_for_writer,
};
use escurel_index::{Indexer, IndexerHandle};
use escurel_quota::{QuotaConfig, QuotaManager};
use escurel_storage::{FsStore, LaneStore};
use serde::Deserialize;
use thiserror::Error;
use tokio::sync::Mutex;

use crate::config_probe::DependencyProbe;
use crate::snapshot_refresh::SharedAttaches;
use crate::{EmbedderFactory, ServerConfig, serve};

/// Default vector dimension (EmbeddingGemma 768).
const DEFAULT_DIM: usize = 768;
/// sql_view search projections the post-boot warm-up captures at once (#855).
const SQL_VIEW_WARMUP_CONCURRENCY: usize = 3;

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
fn resolve_publish_secs(explicit: Option<u64>, needs_compaction: bool) -> u64 {
    match explicit {
        Some(n) => n,
        None if needs_compaction => DEFAULT_APPEND_COMPACTION_SECS,
        None => 0,
    }
}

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

/// Embedding provider selector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EmbeddingProvider {
    /// Zero-vector stub (`ZeroEmbedder`). Dev default.
    Zero,
    /// Gemini HTTP embedder (feature `gemini`).
    Gemini,
    /// Local candle EmbeddingGemma (feature `embeddinggemma`).
    EmbeddingGemma,
    /// OpenAI `/embeddings` (`text-embedding-3-small`; feature `openai-embeddings`).
    OpenAi,
    /// OpenRouter `/embeddings` (`openai/text-embedding-3-small`; feature `openai-embeddings`).
    OpenRouter,
    /// Alibaba Cloud Model Studio, OpenAI-compatible `/embeddings`
    /// (`text-embedding-v4`; feature `openai-embeddings`).
    Alibaba,
    /// Any OpenAI-compatible `/embeddings` endpoint (feature `openai-embeddings`).
    OpenAiCompatible,
}

impl EmbeddingProvider {
    /// The selector value (`ESCUREL_EMBEDDING_PROVIDER`).
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Zero => "zero",
            Self::Gemini => "gemini",
            Self::EmbeddingGemma => "embeddinggemma",
            Self::OpenAi => "openai",
            Self::OpenRouter => "openrouter",
            Self::Alibaba => "alibaba",
            Self::OpenAiCompatible => "openai-compatible",
        }
    }
}

/// Bring `indexer` into its embedder's space and say what happened. A change
/// of embedding model re-embeds the corpus (logged loudly: it costs a full
/// pass over the provider); a degraded boot keeps the recorded vectors.
///
/// # Errors
/// The rebuild's error, as an index-open failure.
pub(crate) async fn reconcile_embedding_space(
    indexer: &escurel_index::Indexer,
) -> Result<(), escurel_index::IndexerError> {
    let outcome = indexer.reconcile_embedding_space().await?;
    log_embedding_space(indexer, &outcome);
    Ok(())
}

/// Say what a reconcile did, in the log an operator reads.
pub(crate) fn log_embedding_space(
    indexer: &escurel_index::Indexer,
    outcome: &escurel_index::embedding_space::EmbeddingSpaceOutcome,
) {
    use escurel_index::embedding_space::EmbeddingSpaceOutcome as O;
    match outcome {
        O::Recorded | O::Unchanged => {}
        O::Repaired { blocks } => tracing::info!(
            target: "escurel",
            tenant = %indexer.tenant(),
            blocks,
            "re-embedded blocks written while the embedder was degraded"
        ),
        O::Reembedded {
            from,
            blocks,
            chat_vectors_cleared,
        } => tracing::warn!(
            target: "escurel",
            tenant = %indexer.tenant(),
            from = from.as_deref().unwrap_or("unrecorded"),
            blocks,
            chat_vectors_cleared,
            "embedding model changed; re-embedded the corpus (vectors from two models are not \
             comparable){}",
            if *chat_vectors_cleared {
                ""
            } else {
                "; chat vectors live in a shared table and were NOT cleared — clear them there"
            }
        ),
        O::KeptWhileDegraded { recorded } => tracing::warn!(
            target: "escurel",
            tenant = %indexer.tenant(),
            recorded = %recorded,
            "embedder is degraded; kept the index's vectors rather than re-embedding into zeros"
        ),
    }
}

/// Parse an `embedding_provider` string (#247 tenant spec / env) into the
/// selector. `None` for an unknown value (caller keeps the current provider).
pub(crate) fn parse_embedding_provider(s: &str) -> Option<EmbeddingProvider> {
    match s {
        "zero" => Some(EmbeddingProvider::Zero),
        "gemini" => Some(EmbeddingProvider::Gemini),
        "embeddinggemma" => Some(EmbeddingProvider::EmbeddingGemma),
        "openai" => Some(EmbeddingProvider::OpenAi),
        "openrouter" => Some(EmbeddingProvider::OpenRouter),
        "alibaba" => Some(EmbeddingProvider::Alibaba),
        "openai-compatible" => Some(EmbeddingProvider::OpenAiCompatible),
        _ => None,
    }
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

/// TOML base layer. Every field is optional; env vars overlay it.
/// The shape mirrors the spec's example TOML but only the keys the
/// binary actually consumes are modelled.
#[derive(Debug, Default, Deserialize)]
struct TomlConfig {
    #[serde(default)]
    server: TomlServer,
    #[serde(default)]
    auth: TomlAuth,
    #[serde(default)]
    storage: TomlStorage,
    #[serde(default)]
    embedding: TomlEmbedding,
    #[serde(default)]
    retrieval: TomlRetrieval,
    #[serde(default)]
    observability: TomlObservability,
    #[serde(default)]
    ingest: TomlIngest,
    #[serde(default)]
    mirror: TomlMirror,
    #[serde(default)]
    workspaces: std::collections::BTreeMap<String, TomlWorkspace>,
}

#[derive(Debug, Default, Deserialize)]
struct TomlMirror {
    mode: Option<String>,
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
struct TomlWorkspace {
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

#[derive(Debug, Default, Deserialize)]
struct TomlAuth {
    oidc_issuer: Option<String>,
    oidc_audience: Option<String>,
    tenant_claim: Option<String>,
    admin_role_claim: Option<String>,
    admin_role_value: Option<String>,
    operator_role_value: Option<String>,
    runner_role_value: Option<String>,
    bridge_role_value: Option<String>,
    groups_claim: Option<String>,
    identities_claim: Option<String>,
    jwks_refresh_secs: Option<u64>,
    jwks_uri: Option<String>,
    local_token_file: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct TomlStorage {
    backend: Option<String>,
    s3_bucket: Option<String>,
    s3_endpoint: Option<String>,
    s3_prefix: Option<String>,
    s3_region: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
struct TomlEmbedding {
    provider: Option<String>,
    model: Option<String>,
    api_key_file: Option<String>,
    device: Option<String>,
    dim: Option<usize>,
}

#[derive(Debug, Default, Deserialize)]
struct TomlRetrieval {
    rerank: Option<String>,
    rerank_candidates: Option<usize>,
    rerank_model: Option<String>,
    rerank_device: Option<String>,
    two_pass: Option<bool>,
    coarse_dim: Option<usize>,
    coarse_candidates: Option<usize>,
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

/// Second-stage rerank selector. `Off` returns the first-stage fused
/// order; `Bge` loads the candle cross-encoder ([`escurel_embed::CrossEncoderReranker`],
/// behind the `rerank` build feature). The runtime default is `Bge` when the
/// binary is built `--features rerank`, else `Off` — "default-on where built".
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RerankMode {
    Off,
    Bge,
}

/// Auth config (present only when an OIDC issuer is set).
#[derive(Debug, Clone)]
pub struct AuthConfig {
    pub issuer: String,
    pub audience: String,
    pub tenant_claim: String,
    pub admin_role_claim: String,
    pub admin_role_value: String,
    /// Role value (same claim as admin) marking an OPERATOR credential: the only one that may
    /// name another tenant in the cross-tenant admin tools.
    pub operator_role_value: String,
    /// Role value (same claim as admin) marking the RUNNER service credential (#828):
    /// claims events, keeps the runner's books, mints per-run tokens; not admin.
    pub runner_role_value: String,
    /// Role value (same claim as admin) marking the chat BRIDGE service credential.
    pub bridge_role_value: String,
    /// JWT claim listing the subject's groups for the data-level ACL.
    /// Defaults to the same `roles` claim admin derives from.
    pub groups_claim: String,
    /// JWT claim carrying the caller's verified identities in a remote store
    /// (`ESCUREL_AUTH_IDENTITIES_CLAIM`, default `verified_identities`).
    pub identities_claim: String,
    /// The ADDITIONAL issuers (`ESCUREL_AUTH_OIDC_ISSUER_<N>`) trusted to assert the
    /// verified-identities claim (`ESCUREL_AUTH_IDENTITIES_ISSUERS`, comma-separated). The primary
    /// issuer always is; any other issuer's claim is ignored.
    pub identities_issuers: Vec<String>,
    pub jwks_refresh: Duration,
    /// Explicit JWKS URL override. When `None`, the verifier derives one from
    /// the issuer (Keycloak's `<issuer>/protocol/openid-connect/certs`). Set
    /// this for issuers that publish elsewhere — e.g. Triton at
    /// `<issuer>/.well-known/jwks.json`.
    pub jwks_uri: Option<String>,
    /// Additional trusted issuers beyond the primary, each an
    /// `(issuer, jwks_uri_override)` pair. Empty → single-issuer (the
    /// historical behaviour). The substrate sets one entry so a single
    /// Escurel trusts both Triton (forwarded inbound bearer) and Carl
    /// (self-minted dashboard token) — see `ESCUREL_AUTH_OIDC_ISSUER_2`.
    pub additional_issuers: Vec<(String, Option<String>)>,
    /// The trusted issuer that is a chat bridge (`ESCUREL_AUTH_BRIDGE_ISSUER`): every token
    /// verified against it is restricted (short TTL, no roles, groups or run claims,
    /// `captured_via: bridge:<channel>`, a few chat tools only), whatever kid it names. Must be the
    /// primary or an `ESCUREL_AUTH_OIDC_ISSUER_<N>`.
    pub bridge_issuer: Option<String>,
    /// Key ids the bridge signs under (`ESCUREL_AUTH_BRIDGE_KID`, comma-separated): a pin on the
    /// bridge entry — a token from it under any other kid is refused.
    pub bridge_kids: Vec<String>,
    /// The one tenant the bridge entry may name (`ESCUREL_AUTH_BRIDGE_TENANT`): required with a
    /// bridge issuer, and must be the served tenant, so a gateway for another tenant that trusts
    /// the same bridge issuer refuses to start rather than accept its tokens.
    pub bridge_tenant: Option<String>,
    /// The only `label_skill` a bridge token may capture under
    /// (`ESCUREL_AUTH_BRIDGE_CHAT_SKILL`, default `chat`): the label picks which skill runs.
    pub bridge_chat_skill: String,
    /// Service roles and the tools each may call (`ESCUREL_AUTH_ROLE_TOOLS`,
    /// `role=tool,tool;role=tool`). A token whose groups carry a listed role may call only those
    /// tools. Empty = no restricted role.
    pub role_tools: crate::role_gate::RoleTools,
}

impl AuthConfig {
    /// The built-in role values (admin, operator, runner, bridge): privilege markers in the roles
    /// claim, never a configurable tool ceiling and never a group name.
    #[must_use]
    pub fn builtin_role_values(&self) -> [&str; 4] {
        [
            self.admin_role_value.as_str(),
            self.operator_role_value.as_str(),
            self.runner_role_value.as_str(),
            self.bridge_role_value.as_str(),
        ]
    }
}

/// The gateway's own signing identity (workbench backend P2-6), for
/// `mint_agent_token`. The key must be one a trusted issuer's JWKS
/// publishes — this borrows an existing identity, it is not a second
/// issuer.
#[derive(Debug, Clone)]
pub struct SigningConfig {
    pub issuer: String,
    pub audience: String,
    pub kid: Option<String>,
    pub key_pem: String,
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
        let toml_cfg = match local_config_path.as_ref() {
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
            env.get(var)
                .or(toml_val)
                .unwrap_or_else(|| default.to_owned())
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
            .or(toml_cfg.auth.local_token_file)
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
            let mut parsed = Vec::new();
            let env_lookup = ConfigEnvLookup(env);
            for (name, ws) in &toml_cfg.workspaces {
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
                            &data_dir,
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
                let name = toml_cfg
                    .server
                    .default_workspace
                    .clone()
                    .unwrap_or_else(|| tenant.clone());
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
                (Some(name), parsed)
            } else {
                let dw = match toml_cfg.server.default_workspace {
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
                (Some(dw), parsed)
            }
        } else {
            (None, Vec::new())
        };

        // --- storage ---
        let backend_str = pick("ESCUREL_STORAGE_BACKEND", toml_cfg.storage.backend, "fs");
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
                bucket: require_s3(env, "ESCUREL_STORAGE_S3_BUCKET", toml_cfg.storage.s3_bucket)?,
                endpoint: require_s3(
                    env,
                    "ESCUREL_STORAGE_S3_ENDPOINT",
                    toml_cfg.storage.s3_endpoint,
                )?,
                prefix: env
                    .get("ESCUREL_STORAGE_S3_PREFIX")
                    .or(toml_cfg.storage.s3_prefix)
                    .unwrap_or_default(),
                region: env
                    .get("ESCUREL_STORAGE_S3_REGION")
                    .or(toml_cfg.storage.s3_region)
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

        // --- auth (optional) ---
        let auth = match env
            .get("ESCUREL_AUTH_OIDC_ISSUER")
            .or(toml_cfg.auth.oidc_issuer)
        {
            Some(issuer) if !issuer.is_empty() => {
                let jwks_refresh_secs = match env.get("ESCUREL_AUTH_JWKS_REFRESH_SECS") {
                    Some(raw) => raw.parse::<u64>().map_err(|_| ConfigError::InvalidValue {
                        var: "ESCUREL_AUTH_JWKS_REFRESH_SECS",
                        value: raw,
                        reason: "expected a non-negative integer (seconds)",
                    })?,
                    None => toml_cfg.auth.jwks_refresh_secs.unwrap_or(300),
                };
                Some(AuthConfig {
                    issuer,
                    audience: pick(
                        "ESCUREL_AUTH_OIDC_AUDIENCE",
                        toml_cfg.auth.oidc_audience,
                        "escurel",
                    ),
                    tenant_claim: pick(
                        "ESCUREL_AUTH_TENANT_CLAIM",
                        toml_cfg.auth.tenant_claim,
                        "tenant",
                    ),
                    admin_role_claim: pick(
                        "ESCUREL_AUTH_ADMIN_ROLE_CLAIM",
                        toml_cfg.auth.admin_role_claim,
                        "roles",
                    ),
                    admin_role_value: pick(
                        "ESCUREL_AUTH_ADMIN_ROLE_VALUE",
                        toml_cfg.auth.admin_role_value,
                        "escurel:admin",
                    ),
                    operator_role_value: pick(
                        "ESCUREL_AUTH_OPERATOR_ROLE_VALUE",
                        toml_cfg.auth.operator_role_value,
                        "escurel:operator",
                    ),
                    runner_role_value: pick(
                        "ESCUREL_AUTH_RUNNER_ROLE_VALUE",
                        toml_cfg.auth.runner_role_value,
                        "escurel:runner",
                    ),
                    bridge_role_value: pick(
                        "ESCUREL_AUTH_BRIDGE_ROLE_VALUE",
                        toml_cfg.auth.bridge_role_value,
                        "escurel:bridge",
                    ),
                    groups_claim: pick(
                        "ESCUREL_AUTH_GROUPS_CLAIM",
                        toml_cfg.auth.groups_claim,
                        "roles",
                    ),
                    identities_claim: pick(
                        "ESCUREL_AUTH_IDENTITIES_CLAIM",
                        toml_cfg.auth.identities_claim,
                        escurel_auth::IDENTITIES_CLAIM,
                    ),
                    identities_issuers: env
                        .get("ESCUREL_AUTH_IDENTITIES_ISSUERS")
                        .unwrap_or_default()
                        .split(',')
                        .map(str::trim)
                        .filter(|i| !i.is_empty())
                        .map(str::to_owned)
                        .collect(),
                    jwks_refresh: Duration::from_secs(jwks_refresh_secs),
                    jwks_uri: env
                        .get("ESCUREL_AUTH_JWKS_URI")
                        .filter(|s| !s.is_empty())
                        .or(toml_cfg.auth.jwks_uri),
                    // Optional additional trusted issuers (additive; absent →
                    // single-issuer). Read as a contiguous `_2.._N` sequence —
                    // ISSUER_2 (Carl, dashboard self-mint), ISSUER_3 (the
                    // escurel-explore BFF, browser auth bridge), and so on.
                    // The first gap stops the scan, so a stray ISSUER_3 with no
                    // ISSUER_2 is a misconfiguration and is not silently
                    // promoted. Each entry's JWKS URI is explicit when set,
                    // else derived from the issuer by the verifier.
                    additional_issuers: {
                        let mut extra = Vec::new();
                        let mut n = 2;
                        while let Some(issuer_n) = env
                            .get(&format!("ESCUREL_AUTH_OIDC_ISSUER_{n}"))
                            .filter(|s| !s.is_empty())
                        {
                            let jwks_n = env
                                .get(&format!("ESCUREL_AUTH_JWKS_URI_{n}"))
                                .filter(|s| !s.is_empty());
                            extra.push((issuer_n, jwks_n));
                            n += 1;
                        }
                        extra
                    },
                    bridge_issuer: env
                        .get("ESCUREL_AUTH_BRIDGE_ISSUER")
                        .filter(|s| !s.is_empty()),
                    bridge_kids: env
                        .get("ESCUREL_AUTH_BRIDGE_KID")
                        .unwrap_or_default()
                        .split(',')
                        .map(str::trim)
                        .filter(|k| !k.is_empty())
                        .map(str::to_owned)
                        .collect(),
                    bridge_tenant: env
                        .get("ESCUREL_AUTH_BRIDGE_TENANT")
                        .filter(|s| !s.is_empty()),
                    bridge_chat_skill: env
                        .get("ESCUREL_AUTH_BRIDGE_CHAT_SKILL")
                        .filter(|s| !s.is_empty())
                        .unwrap_or_else(|| escurel_types::bridge::DEFAULT_CHAT_SKILL.to_owned()),
                    role_tools: crate::role_gate::RoleTools::parse(
                        &env.get("ESCUREL_AUTH_ROLE_TOOLS").unwrap_or_default(),
                    )
                    .map_err(ConfigError::RoleTools)?
                    .with_required_runs(
                        &env.get("ESCUREL_AUTH_ROLE_REQUIRES_RUN")
                            .unwrap_or_default(),
                    )
                    .map_err(ConfigError::RoleRequiresRun)?,
                })
            }
            _ => None,
        };

        // A service role equal to a built-in role value would restrict every token holding it.
        if let Some(a) = auth.as_ref()
            && let Some(r) = a
                .role_tools
                .roles()
                .find(|r| a.builtin_role_values().contains(r))
        {
            return Err(ConfigError::RoleTools(format!(
                "role `{r}` is a built-in role value (admin, operator, runner or bridge)"
            )));
        }
        // Two built-in roles sharing one value would grant one through the other.
        if let Some(a) = auth.as_ref() {
            let values = a.builtin_role_values();
            if let Some(r) = a
                .role_tools
                .required_run_roles()
                .find(|r| values.contains(r))
            {
                return Err(ConfigError::RoleRequiresRun(format!(
                    "role `{r}` is a built-in role value (admin, operator, runner or bridge)"
                )));
            }
            for (i, v) in values.iter().enumerate() {
                if values[..i].contains(v) {
                    return Err(ConfigError::InvalidValue {
                        var: "ESCUREL_AUTH_RUNNER_ROLE_VALUE",
                        value: (*v).to_owned(),
                        reason: "the admin, operator, runner and bridge role values must differ",
                    });
                }
            }
        }

        if let Some(a) = auth.as_ref() {
            validate_bridge_trust(a, &tenant).map_err(ConfigError::Bridge)?;
            validate_identities(a).map_err(ConfigError::Identities)?;
        }

        // --- signing (optional; workbench backend P2-6) ---
        let signing = match env
            .get("ESCUREL_AUTH_SIGNING_KEY")
            .filter(|k| !k.trim().is_empty())
        {
            Some(key_pem) => {
                let issuer = env
                    .get("ESCUREL_AUTH_SIGNING_ISSUER")
                    .filter(|s| !s.is_empty())
                    .or_else(|| auth.as_ref().map(|a| a.issuer.clone()))
                    .ok_or(ConfigError::InvalidValue {
                        var: "ESCUREL_AUTH_SIGNING_ISSUER",
                        value: String::new(),
                        reason: "required when ESCUREL_AUTH_SIGNING_KEY is set and no OIDC issuer is configured",
                    })?;
                Some(SigningConfig {
                    issuer,
                    audience: auth
                        .as_ref()
                        .map(|a| a.audience.clone())
                        .unwrap_or_else(|| "escurel".to_owned()),
                    kid: env
                        .get("ESCUREL_AUTH_SIGNING_KID")
                        .filter(|s| !s.is_empty()),
                    key_pem,
                })
            }
            None => None,
        };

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
        // Default: hosted Gemini (the binary ships the `gemini` feature). With
        // no API key it falls back to ZeroEmbedder (see `load_gemini`), so
        // keyless dev/CI/air-gapped boots stay clean; air-gapped deployments
        // set `embeddinggemma` (local) or `zero` explicitly.
        let provider_str = pick(
            "ESCUREL_EMBEDDING_PROVIDER",
            toml_cfg.embedding.provider,
            "gemini",
        );
        let embedding_provider = match parse_embedding_provider(provider_str.as_str()) {
            Some(p) => p,
            // Said plainly, because the runner DOES take `hetzner`: the chat
            // and embedding providers are configured independently.
            None if provider_str == "hetzner" => {
                return Err(ConfigError::InvalidValue {
                    var: "ESCUREL_EMBEDDING_PROVIDER",
                    value: provider_str,
                    reason: "the Hetzner inference API has no embeddings endpoint; embed with \
                             `openai`, `openrouter`, `alibaba`, `gemini`, `openai-compatible` or \
                             `embeddinggemma` while the runner uses `hetzner`",
                });
            }
            None => {
                return Err(ConfigError::InvalidValue {
                    var: "ESCUREL_EMBEDDING_PROVIDER",
                    value: provider_str,
                    reason: "expected `zero`, `gemini`, `openai`, `openrouter`, \
                             `embeddinggemma`, `alibaba` or `openai-compatible`",
                });
            }
        };
        let embedding_model = env
            .get("ESCUREL_EMBEDDING_MODEL")
            .or(toml_cfg.embedding.model);
        let embedding_device = pick("ESCUREL_EMBEDDING_DEVICE", toml_cfg.embedding.device, "cpu");
        let embedding_dim = match env.get("ESCUREL_EMBEDDING_DIM") {
            Some(raw) => {
                let dim = raw
                    .parse::<usize>()
                    .map_err(|_| ConfigError::InvalidValue {
                        var: "ESCUREL_EMBEDDING_DIM",
                        value: raw.clone(),
                        reason: "expected a positive integer",
                    })?;
                if dim == 0 {
                    return Err(ConfigError::InvalidValue {
                        var: "ESCUREL_EMBEDDING_DIM",
                        value: raw,
                        reason: "expected a positive integer",
                    });
                }
                dim
            }
            None => toml_cfg.embedding.dim.unwrap_or(DEFAULT_DIM),
        };
        let non_empty = |var: &str| env.get(var).filter(|v| !v.trim().is_empty());
        let toml_embedding_api_key_file = toml_cfg
            .embedding
            .api_key_file
            .as_deref()
            .filter(|v| !v.trim().is_empty())
            .map(str::to_owned);
        let gemini_api_key =
            non_empty("ESCUREL_GEMINI_API_KEY").or_else(|| non_empty("GEMINI_API_KEY"));
        let gemini_api_key_file = non_empty("ESCUREL_EMBEDDING_GEMINI_API_KEY_FILE")
            .or_else(|| toml_embedding_api_key_file.clone());
        let embedding_openai_base_url = non_empty("ESCUREL_EMBEDDING_OPENAI_BASE_URL");
        let embedding_openai_api_key_file =
            non_empty("ESCUREL_EMBEDDING_OPENAI_API_KEY_FILE").or(toml_embedding_api_key_file);
        let embedding_openai_api_key = non_empty("ESCUREL_OPENAI_API_KEY")
            .or_else(|| non_empty("OPENAI_API_KEY"))
            .map(secrecy::SecretString::from);
        let embedding_openrouter_api_key = non_empty("ESCUREL_OPENROUTER_API_KEY")
            .or_else(|| non_empty("OPENROUTER_API_KEY"))
            .map(secrecy::SecretString::from);
        let embedding_openai_batch = match env.get("ESCUREL_EMBEDDING_OPENAI_BATCH") {
            Some(raw) if !raw.trim().is_empty() => match raw.trim().parse::<usize>() {
                Ok(n) if n > 0 => Some(n),
                _ => {
                    return Err(ConfigError::InvalidValue {
                        var: "ESCUREL_EMBEDDING_OPENAI_BATCH",
                        value: raw,
                        reason: "expected a positive integer",
                    });
                }
            },
            _ => None,
        };
        let embedding_openai_send_dimensions = !matches!(
            env.get("ESCUREL_EMBEDDING_OPENAI_SEND_DIMENSIONS")
                .map(|v| v.trim().to_ascii_lowercase())
                .as_deref(),
            Some("0" | "false" | "off" | "no")
        );
        // #299: opt-in — a failed real-embedder load becomes a fatal boot
        // error rather than a silent zero-vector degrade.
        let embedder_required = match env.get("ESCUREL_EMBEDDER_REQUIRED") {
            Some(raw) => matches!(
                raw.trim().to_ascii_lowercase().as_str(),
                "true" | "1" | "yes" | "on"
            ),
            None => false,
        };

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
        // Default-on where built: a `--features rerank` binary defaults to the
        // bge cross-encoder; a default (rerank-less) binary defaults to `off`.
        let default_rerank = if cfg!(feature = "rerank") {
            "bge"
        } else {
            "off"
        };
        let rerank_str = pick(
            "ESCUREL_RETRIEVAL_RERANK",
            toml_cfg.retrieval.rerank,
            default_rerank,
        );
        let rerank_mode = match rerank_str.as_str() {
            "off" => RerankMode::Off,
            "bge" => RerankMode::Bge,
            other => {
                return Err(ConfigError::InvalidValue {
                    var: "ESCUREL_RETRIEVAL_RERANK",
                    value: other.to_owned(),
                    reason: "expected `off` or `bge`",
                });
            }
        };
        let rerank_candidates = match env.get("ESCUREL_RETRIEVAL_RERANK_CANDIDATES") {
            Some(raw) => raw
                .parse::<usize>()
                .map_err(|_| ConfigError::InvalidValue {
                    var: "ESCUREL_RETRIEVAL_RERANK_CANDIDATES",
                    value: raw,
                    reason: "expected a positive integer",
                })?,
            None => toml_cfg.retrieval.rerank_candidates.unwrap_or(100),
        };
        let rerank_model = pick(
            "ESCUREL_RETRIEVAL_RERANK_MODEL",
            toml_cfg.retrieval.rerank_model,
            "BAAI/bge-reranker-v2-m3",
        );
        let rerank_device = pick(
            "ESCUREL_RETRIEVAL_RERANK_DEVICE",
            toml_cfg.retrieval.rerank_device,
            "cpu",
        );

        // Matryoshka two-pass (issue #218): off by default. `ESCUREL_RETRIEVAL_TWO_PASS`
        // accepts `true`/`1`/`yes`/`on` (case-insensitive); anything else is false.
        let two_pass = match env.get("ESCUREL_RETRIEVAL_TWO_PASS") {
            Some(raw) => matches!(
                raw.trim().to_ascii_lowercase().as_str(),
                "true" | "1" | "yes" | "on"
            ),
            None => toml_cfg.retrieval.two_pass.unwrap_or(false),
        };
        let coarse_dim = match env.get("ESCUREL_RETRIEVAL_COARSE_DIM") {
            Some(raw) => raw
                .parse::<usize>()
                .map_err(|_| ConfigError::InvalidValue {
                    var: "ESCUREL_RETRIEVAL_COARSE_DIM",
                    value: raw,
                    reason: "expected a positive integer (a Matryoshka prefix, e.g. 128|256|512)",
                })?,
            None => toml_cfg.retrieval.coarse_dim.unwrap_or(128),
        };
        let coarse_candidates = match env.get("ESCUREL_RETRIEVAL_COARSE_CANDIDATES") {
            Some(raw) => raw
                .parse::<usize>()
                .map_err(|_| ConfigError::InvalidValue {
                    var: "ESCUREL_RETRIEVAL_COARSE_CANDIDATES",
                    value: raw,
                    reason: "expected a positive integer",
                })?,
            None => toml_cfg.retrieval.coarse_candidates.unwrap_or(500),
        };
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
            IndexBackend::DuckLake => Some(build_lake_config(env)?),
            IndexBackend::SingleFile => None,
        };
        let vfs_ingest = build_vfs_ingest_config(
            env,
            mode,
            &egress,
            s3.as_ref(),
            duckvfs.as_ref(),
            lake.as_ref(),
        )?;
        let mirror = mirror_config(
            env,
            MirrorPreconditions {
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

/// Open the mirror of `tenant` with the configured remote store client.
fn build_mirror(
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
struct MirrorPreconditions {
    server_mode: crate::local_mode::ServerMode,
    mirror_mode: MirrorMode,
    storage_backend: StorageBackend,
    index_backend: IndexBackend,
    rebuild_index_on_boot: RebuildIndexOnBoot,
    /// A token verifier is configured (`ESCUREL_AUTH_OIDC_ISSUER`).
    verifier: bool,
    write_acl: crate::WriteAclMode,
}

/// `ESCUREL_MIRROR_*`, with the combinations the mirror cannot work with
/// refused: a lane that is not the local filesystem (the older remote lanes
/// write unconditionally), the DuckLake index, dropping the index on every
/// boot, and (in `four-eyes` mode) a gateway that does not verify tokens or
/// does not enforce the write ACL (pages written by anyone would land in a
/// store other people read and edit).
fn mirror_config(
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
fn build_directory(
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
fn build_vfs_ingest_config(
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
fn build_lake_config(env: &dyn EnvSource) -> Result<LakeConfig, ConfigError> {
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

/// The five backend handles `EscurelConfig::build`'s (index_backend,
/// role) match produces: the hot-swap seam, the optional CRDT backend
/// (writer-only), whether this boot is a ducklake reader, and the two
/// optional background task handles (a reader's poll loop / a writer's
/// optional periodic publish loop).
type BootIndex = (
    IndexerHandle,
    Option<Arc<dyn CrdtBackend>>,
    bool,
    Option<crate::snapshot_refresh::RefreshHandle>,
    Option<crate::snapshot_publish::PublishHandle>,
);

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

    /// Build every backend the gateway needs and `serve()` it.
    ///
    /// Degraded start: if the configured embedder fails to load
    /// (missing model, no egress, …) this does **not** abort — it
    /// logs a warning, swaps in a [`ZeroEmbedder`] placeholder, and
    /// the returned server's `/readyz` reports `embedder: false`.
    ///
    /// # Errors
    ///
    /// Returns [`ConfigError`] for unrecoverable wiring failures (bad
    /// data dir, DuckDB open/migrate failure, S3 / Gemini config that
    /// the build's features can't satisfy). Embedder *load* failure is
    /// recoverable and does not error here.
    /// Whether this config emits structured JSON logs (vs pretty logs).
    #[must_use]
    pub fn resolve_json_logs(&self) -> bool {
        self.log_format.resolve_json_logs(self.mode)
    }

    pub async fn build(&self) -> Result<BootedServer, ConfigError> {
        // List cursors are signed. Unset, the key is random per process (a cursor does not survive a
        // restart and answers `invalid_cursor`); replicas of one deployment share it through this.
        if let Ok(key) = std::env::var("ESCUREL_CURSOR_KEY")
            && !key.trim().is_empty()
        {
            escurel_index::cursor::set_key(key.trim()).map_err(|_| ConfigError::InvalidValue {
                var: "ESCUREL_CURSOR_KEY",
                value: "<redacted>".to_owned(),
                reason: "at least 32 bytes are required (try `openssl rand -hex 32`)",
            })?;
        }
        // 0. Telemetry, before ANYTHING else. This used to be the last
        // thing `serve` did, at the very end of boot — meaning every
        // log line from the rest of this function (DuckLake attach,
        // the writer lease, #563's boot-time lake adoption) was
        // silently dropped: no subscriber existed yet to capture it.
        // Discovered chasing exactly that — a genuinely-firing log
        // statement that never appeared anywhere. `install_telemetry`
        // only needs `self.version` (a plain field, not something
        // this boot computes), so there's no reason it can't run
        // first. The guard is threaded through to `serve` at the end
        // of this fn instead of installed a second time there.
        let telemetry_guard =
            crate::server::install_telemetry_with_format(&self.version, self.resolve_json_logs());
        if self.mode != crate::local_mode::ServerMode::Local {
            warn_if_cursor_key_unset();
        }

        if self.mode == crate::local_mode::ServerMode::Local {
            return self.build_local(telemetry_guard).await;
        }

        // 1. Data dir on the host volume (and the DuckDB home).
        self.ensure_data_dir()?;

        // 2. LaneStore.
        let store = self.build_lane_store().await?;

        // #247: the served tenant's spec is the source of truth for its
        // embedding provider, quota override, and lifecycle status. Load it
        // (if any) so the embedder honours the tenant's declared provider —
        // not just the gateway env default — and quotas/status take effect.
        let tenant_spec = self.load_served_tenant_spec().await;

        // 3. Embedder behind the reloadable seam. Load failure is
        //    degraded-start, not fatal. The effective config folds in the
        //    tenant's `embedding_provider` when it declares one.
        let embed_cfg = self.with_tenant_embedding(tenant_spec.as_ref());
        let embedder = Arc::new(embed_cfg.build_embedder().await?);

        // 4. Per-tenant DuckDB via the `IndexStore` seam (DuckLake PR 2).
        //    `SingleFileStore::open()` reproduces the classic boot sequence
        //    verbatim: open/create the file, migrate if fresh, `try_clone`
        //    the CRDT connection off the same instance, build the indexer,
        //    fresh-only rebuild, optional seed, meta-skill. See
        //    `escurel_index::snapshot::SingleFileStore` (and
        //    docs/notes/discovered/2026-05-26-server-binary-crdt-second-connection.md
        //    for why the CRDT connection must be a clone, not a re-open).
        // Validate the configured tenant id before it is joined into
        // a filesystem path. `ESCUREL_TENANT=../other` would
        // otherwise escape the tenant root and open a DuckDB file
        // outside it. The admin RPCs already gate tenant ids; the
        // binary's own configured tenant needs the same guard
        // (codex pre-v1 review).
        escurel_admin::validate_tenant_id(&self.tenant).map_err(|_| ConfigError::InvalidValue {
            var: "ESCUREL_TENANT",
            value: self.tenant.clone(),
            reason: "invalid tenant id (must be lowercase ascii / digit / '-' / '_', 1-64 chars)",
        })?;

        let tenant_dir = self.data_dir.join("tenants").join(&self.tenant);

        // Retrieval-attach hook: runs inside `open()` at exactly the point
        // the inline boot used to call `attach_retrieval` (after
        // `Indexer::new`, before the fresh-boot rebuild). It attaches a
        // second-stage cross-encoder when `[retrieval].rerank` is on (issue
        // #215) and/or Matryoshka two-pass vector search when
        // `[retrieval].two_pass` is on (issue #218). A reranker load failure
        // is degraded-start — log + run without rerank, never fatal —
        // mirroring the embedder.
        let attach_cfg = self.clone();
        let attach: AttachRetrievalFn = Arc::new(move |base: Indexer| {
            let cfg = attach_cfg.clone();
            Box::pin(async move {
                let base = base
                    .with_rows_query_timeout(cfg.rows_query_timeout)
                    .with_sql_connect_timeout(cfg.sql_connect_timeout);
                // The operator's credential/egress policy goes on BEFORE the fresh-boot rebuild and the
                // lake adopt rebuild the SQL views: a binding already in storage (written before the
                // policy, or under a wider one) is judged by today's policy, not re-attached unchecked.
                base.set_credential_resolver(Arc::new(
                    crate::credential_policy::ServerCredentialPolicy::new(
                        cfg.egress.clone(),
                        &cfg.tenant,
                    ),
                ));
                cfg.attach_retrieval(base).await
            })
        });

        // The remote store mirror: open it, and put the sequencing guard on
        // the lane so a mirrored page cannot be written past the mirror.
        // Without `ESCUREL_MIRROR_*` the lane is left exactly as it was.
        let mirror = match self.mirror.as_ref() {
            Some(cfg) => Some(build_mirror(cfg, &tenant_dir, &self.tenant)?),
            None => None,
        };
        let mirror_directory = match self.mirror.as_ref() {
            Some(cfg) => build_directory(cfg)?,
            None => None,
        };
        let store: Arc<dyn LaneStore> = match mirror.as_ref() {
            Some(m) => Arc::new(escurel_storage::SequencedLaneStore::new(
                store,
                m.scope().lane_guard(),
            )),
            None => store,
        };

        let single_file = SingleFileStore {
            tenant_dir,
            // `Always` drops the DuckDB (a rebuildable cache) + its WAL — the
            // container default, replacing the old shell `rm *.duckdb`
            // ENTRYPOINT hack. `IfMissing` (default) keeps an existing index
            // for a fast, re-embed-free restart.
            rebuild_on_boot: self.rebuild_index_on_boot == RebuildIndexOnBoot::Always,
            store: Arc::clone(&store),
            embedder: Arc::clone(&embedder) as Arc<dyn Embedder>,
            tenant: self.tenant.clone(),
            contextualize: self.ingest_contextualize,
            attach_retrieval: Some(attach),
            seed_dir: self.seed_dir.clone(),
        };
        // Branch on (index_backend, role) — the DuckLake PR 6 decision
        // table:
        //   (SingleFile, *)     → today's boot, unchanged (PR 2's
        //                         zero-behaviour-change guarantee).
        //   (DuckLake, Writer)  → today's boot PLUS an idempotent `ATTACH`
        //                         on the indexer's own connection, so a
        //                         later publish (an admin tool — NOT built
        //                         in this PR) never pays a fresh attach.
        //                         The writer still owns bootstrap
        //                         (CRDT/chat, seed, meta-skill); re-homing
        //                         those off the writer is Phase B, out of
        //                         scope here.
        //   (DuckLake, Reader)  → NO local single-file DuckDB. A
        //                         synchronous `adopt_lake` runs BEFORE the
        //                         HTTP listener binds — boot fails if the
        //                         lake has never been published or is
        //                         incompatible, the same "not available
        //                         until built" semantics the single-file
        //                         path already has — then a `RefreshTask`
        //                         keeps the served snapshot current
        //                         without a restart. No CRDT/chat/seed/
        //                         meta-skill (Phase B, again out of scope).
        // Shared between the `publish_snapshot` admin tool and an
        // optional periodic `PublishTask` (DuckLake PR 7) so neither
        // re-publishes an epoch the other just published. Built
        // unconditionally — inert (never read) on every non-ducklake-
        // writer boot shape.
        let last_published_epoch = Arc::new(std::sync::Mutex::new(None));
        // Held single-writer lease (#371); assigned only on the
        // ducklake-writer + Postgres-catalog boot shape below, carried
        // out on `BootedServer` so it lives exactly as long as the
        // process serves writes.
        let mut writer_lease_guard: Option<WriterLease> = None;
        let (indexer_handle, crdt_backend, reader_mode, refresh_handle, publish_handle): BootIndex =
            match (self.index_backend, self.role) {
                (IndexBackend::DuckLake, ServerRole::Reader) => {
                    let lake_cfg = self.lake.as_ref().expect(
                        "ESCUREL_INDEX_BACKEND=ducklake always carries a LakeConfig \
                     (EscurelConfig::from_env validated this)",
                    );
                    let adopted = crate::boot_progress::with_progress(
                        "adopt the lake",
                        adopt_lake(
                            lake_cfg,
                            Arc::clone(&store),
                            Arc::clone(&embedder) as Arc<dyn Embedder>,
                            &self.tenant,
                            None,
                        ),
                    )
                    .await?
                    .ok_or_else(|| ConfigError::InvalidValue {
                        var: "ESCUREL_DUCKLAKE_CATALOG_DSN",
                        value: lake_cfg.catalog_dsn.clone(),
                        reason: "lake has never been published; a reader cannot boot from an \
                             empty lake — publish from a writer first",
                    })?;
                    // Phase B (DuckLake PR 8): a reader gets read-write
                    // access to the shared chat Postgres table, reusing
                    // `catalog_dsn` — no separate config. Only when the
                    // catalog is genuinely Postgres (`is_pg_catalog`); a
                    // DuckDB-file catalog (dev/test-only shape; production
                    // per ADR-0009 is always Postgres) has no Postgres
                    // database to attach into, so chat falls back to the
                    // adopted-but-ephemeral local `chat_messages` table in
                    // that shape — acceptable, it never has durable rows
                    // to begin with on a reader.
                    // Phase B (DuckLake PR 9): the reader ALSO gets
                    // read-write access to the shared events Postgres
                    // table — same rationale, same `is_pg_catalog` gate,
                    // same `catalog_dsn` reuse as chat above.
                    // Phase B (DuckLake PR 10): the reader ALSO gets a
                    // live CRDT backend over the shared op-log/snapshot
                    // Postgres tables — same `is_pg_catalog` gate, same
                    // `catalog_dsn` reuse. TWO independent attaches, per
                    // `Indexer::attach_crdt_pg`'s doc: one on the
                    // indexer's own connection (so `list_snapshots` can
                    // read it), one on a fresh connection dedicated to the
                    // `DuckdbCrdtBackend` session-actor path — mirrors the
                    // writer's "own connection for chat/events, separate
                    // `crdt_conn` for the session actor" split, just
                    // without a local single-file connection to clone
                    // from (a reader has none — CRDT here never touches
                    // local tables, only the attached Postgres ones, so a
                    // bare in-memory connection is sufficient).
                    let mut reader_crdt_backend: Option<Arc<dyn CrdtBackend>> = None;
                    // Handed to the RefreshTask below so every re-adopt
                    // re-applies the same attaches — a refresh swap
                    // builds a brand-new indexer, and without this the
                    // reader silently lost its shared chat/events/CRDT
                    // surfaces on the first refresh (immediately, for a
                    // lake-backed append surface: its CREATE TABLE at
                    // boot advances the lake snapshot).
                    let mut refresh_shared_attaches: Option<SharedAttaches> = None;
                    if lake_cfg.is_pg_catalog() {
                        // CRDT uses `crdt_pg_dsn`, which defaults to the
                        // catalog DSN but can point elsewhere — see the
                        // field's doc on `EscurelConfig`.
                        let crdt_dsn = self.crdt_pg_dsn.as_deref().unwrap_or(&lake_cfg.catalog_dsn);
                        match self.chat_backend {
                            AppendBackend::Postgres => {
                                adopted
                                    .indexer
                                    .attach_chat_pg(&lake_cfg.catalog_dsn)
                                    .await?;
                            }
                            // A SECOND, read-write attach of the lake under
                            // its own alias — the corpus attach above stays
                            // READ_ONLY (spike S3).
                            AppendBackend::DuckLake => {
                                adopted.indexer.attach_chat_lake(lake_cfg).await?;
                            }
                        }
                        match self.events_backend {
                            AppendBackend::Postgres => {
                                adopted
                                    .indexer
                                    .attach_events_pg(&lake_cfg.catalog_dsn)
                                    .await?;
                            }
                            AppendBackend::DuckLake => {
                                adopted.indexer.attach_events_lake(lake_cfg).await?;
                            }
                        }
                        // Drafts follow the events selector deliberately: no
                        // separate knob, because a deployment with shared events
                        // and Local drafts loses its review queue on rollout.
                        match self.events_backend {
                            AppendBackend::Postgres => {
                                adopted
                                    .indexer
                                    .attach_drafts_pg(&lake_cfg.catalog_dsn)
                                    .await?;
                            }
                            AppendBackend::DuckLake => {
                                adopted.indexer.attach_drafts_lake(lake_cfg).await?;
                            }
                        }
                        adopted.indexer.attach_crdt_pg(crdt_dsn).await?;
                        refresh_shared_attaches = Some(SharedAttaches {
                            chat: self.chat_backend,
                            events: self.events_backend,
                            crdt_pg_dsn: Some(crdt_dsn.to_owned()),
                        });

                        let crdt_conn = Connection::open_in_memory().map_err(|source| {
                            ConfigError::DuckdbOpen {
                                path: "<in-memory ducklake-reader crdt connection>".to_owned(),
                                source,
                            }
                        })?;
                        let backend = DuckdbCrdtBackend::new(Arc::new(Mutex::new(crdt_conn)));
                        backend
                            .attach_shared_pg(crdt_dsn, &self.tenant)
                            .await
                            .map_err(ConfigError::CrdtPg)?;
                        reader_crdt_backend = Some(Arc::new(backend));
                    }
                    let handle = IndexerHandle::fixed(adopted.indexer);
                    let mut refresh_task = crate::snapshot_refresh::RefreshTask::new(
                        handle.clone(),
                        lake_cfg.clone(),
                        Arc::clone(&store),
                        Arc::clone(&embedder) as Arc<dyn Embedder>,
                        self.tenant.clone(),
                        Duration::from_secs(self.snapshot_refresh_secs),
                        Some(adopted.snapshot_id),
                    );
                    if let Some(shared) = refresh_shared_attaches {
                        refresh_task = refresh_task.with_shared_attaches(shared);
                    }
                    let refresh = refresh_task.spawn();
                    (handle, reader_crdt_backend, true, Some(refresh), None)
                }
                (backend, _writer_role) => {
                    let opened = crate::boot_progress::open_index(&single_file).await?;
                    let indexer = opened.indexer;
                    if let Some(pages) = indexer.legacy_quarantine() {
                        tracing::error!(
                            target: "escurel",
                            tenant = %indexer.tenant(),
                            legacy_pages = pages.len(),
                            "tenant QUARANTINED: it holds pages with the removed `type:` page-kind key \
                             and serves nothing but `migrate_kind`; run `escurel admin migrate-kind \
                             --tenant {} --apply`",
                            indexer.tenant()
                        );
                    }
                    // The embedding model is part of the index's identity: a
                    // changed model re-embeds here instead of mixing spaces.
                    // A failed re-embed leaves the recorded vectors serving, so
                    // it fails the boot only when the operator required the
                    // embedder; otherwise it is the degraded start it already is.
                    if indexer.legacy_quarantine().is_none()
                        && let Err(error) = reconcile_embedding_space(&indexer).await
                    {
                        if self.embedder_required {
                            return Err(error.into());
                        }
                        // Degrade, do not keep the new model: it would embed
                        // queries and writes in a space the index is not in.
                        embedder.degrade(self.embedding_dim);
                        tracing::error!(
                            target: "escurel",
                            tenant = %indexer.tenant(),
                            %error,
                            "re-embedding into the configured model failed; the embedder is \
                             DEGRADED (semantic search off, /readyz embedder=false) and the \
                             index keeps its recorded vectors. The staged vectors are kept; \
                             `embedding_reload` or the next boot resumes"
                        );
                    }
                    for (page, why) in indexer.skipped_pages() {
                        tracing::warn!(
                            target: "escurel",
                            tenant = %indexer.tenant(),
                            page = %page,
                            reason = %why,
                            "boot rebuild SKIPPED an unparsable page (left untouched in the lane; \
                             fix or remove it, then run `escurel admin rebuild`)"
                        );
                    }
                    let crdt_conn = opened
                        .crdt_conn
                        .expect("SingleFileStore::open always returns a CRDT connection");

                    // CRDT backend over a SECOND CONNECTION TO THE SAME INSTANCE
                    // (cloned inside `open()` before the write connection moved
                    // into the indexer) — not a second `Connection::open`,
                    // which would be a separate instance that clobbers chat
                    // writes on checkpoint.
                    //
                    // Kept as the CONCRETE type (not yet `Arc<dyn
                    // CrdtBackend>`) until after the `is_pg_catalog` branch
                    // below — `attach_shared_pg` (DuckLake PR 10) is only on
                    // `DuckdbCrdtBackend` itself, not the trait, and needs to
                    // run before the backend is handed out.
                    let crdt_backend_concrete =
                        DuckdbCrdtBackend::new(Arc::new(Mutex::new(crdt_conn)));

                    let mut publish_task_handle = None;
                    if backend == IndexBackend::DuckLake {
                        // Writer: attach the lake idempotently on the
                        // indexer's own connection (`ATTACH IF NOT EXISTS`)
                        // so a later publish never pays a fresh attach.
                        // Fail-closed: a broken lake config fails the boot,
                        // same posture as the reader's synchronous adopt.
                        let lake_cfg = self.lake.as_ref().expect(
                            "ESCUREL_INDEX_BACKEND=ducklake always carries a LakeConfig \
                         (EscurelConfig::from_env validated this)",
                        );

                        // Single-writer lease (#371): taken BEFORE the
                        // lake attach, so the losing replica of a
                        // two-writer misconfiguration never touches the
                        // catalog as a writer at all. Advisory lock on
                        // the catalog database, held for the process
                        // lifetime (`BootedServer::writer_lease`),
                        // released with the session on stop/crash — the
                        // Kamal STOP-FIRST redeploy hands over cleanly.
                        // Postgres catalogs only: a DuckDB-file catalog
                        // is the single-process dev/test shape and has
                        // no server to hold a lock on.
                        if self.writer_lease && lake_cfg.is_pg_catalog() {
                            match WriterLease::acquire(&lake_cfg.catalog_dsn).await {
                                Ok(Some(lease)) => writer_lease_guard = Some(lease),
                                Ok(None) => return Err(ConfigError::WriterLeaseHeld),
                                Err(e) => {
                                    return Err(ConfigError::WriterLeaseAcquire {
                                        reason: e.to_string(),
                                    });
                                }
                            }
                        }
                        // Over a slow filesystem (Drive) the attach and the adopt below each take minutes
                        // and used to say nothing; `with_progress` logs the phase every 30 s.
                        crate::boot_progress::with_progress(
                            "attach the lake",
                            indexer.attach_lake(lake_cfg),
                        )
                        .await?;

                        // #563: adopt whatever the lake already durably
                        // holds BEFORE this writer can serve or the
                        // periodic publish task's first tick can fire.
                        // Without this, a fresh writer boot's local
                        // corpus is just the reseeded meta-skill page,
                        // and that first tick's full-overwrite publish
                        // (`CREATE OR REPLACE TABLE lake.X AS SELECT *
                        // FROM X`) destroys everything only the lake
                        // remembered — see #563 for the finding this
                        // closes. Fail-closed: same posture the reader's
                        // synchronous adopt already takes (a writer that
                        // cannot verify what's already durable must not
                        // start serving).
                        let adopted_snapshot_id = crate::boot_progress::with_progress(
                            "adopt the lake's content",
                            adopt_lake_for_writer(&indexer, embedder.as_ref()),
                        )
                        .await?;
                        // The lane scan above cannot see a STALE LAKE: the adopt just replaced the
                        // local index with the lake's corpus, which an older writer published with
                        // the removed `type:` key. Quarantine rather than serve it silently;
                        // `migrate_kind --apply` re-derives the index from the lane and republishes.
                        if indexer.quarantine_stale_adopted_lake().await?
                            && let Some(pages) = indexer.legacy_quarantine()
                        {
                            tracing::error!(
                                target: "escurel",
                                tenant = %indexer.tenant(),
                                legacy_pages = pages.len(),
                                "tenant QUARANTINED: the lake holds a stale corpus with the removed \
                                 `type:` page-kind key; run `escurel admin migrate-kind --tenant {} \
                                 --apply` (it re-derives the index from the lane and republishes the lake)",
                                indexer.tenant()
                            );
                        }
                        if let Some(snapshot_id) = adopted_snapshot_id {
                            // The adopted state IS the lake's current
                            // published state as of THIS moment — read
                            // mutation_epoch now (not assumed to be 0:
                            // boot bootstrapping before this point, e.g.
                            // meta-skill seeding, may already have
                            // bumped it) and seed last_published_epoch to
                            // match. Without this the first periodic
                            // tick's dirty-check (`last_published_epoch
                            // == Some(epoch)`) never matches and
                            // republishes pointlessly — harmless now
                            // that local truly mirrors the lake, but
                            // wasted snapshot/GC churn on every boot.
                            let epoch_at_adopt = indexer.mutation_epoch();
                            *last_published_epoch
                                .lock()
                                .expect("last_published_epoch lock") = Some(epoch_at_adopt);
                            tracing::info!(
                                snapshot_id,
                                epoch_at_adopt,
                                "writer boot: adopted existing lake content before serving"
                            );
                            // The adopt re-created the SQL views but not their search
                            // projections (local cache; this DuckDB is fresh per boot).
                            // Capture them in the background: one source scan per view,
                            // on its own connection, so serving does not wait for it.
                            // Until a view's projection lands, the SQL lane has no
                            // candidate for it; it never falls back to scanning.
                            let warm = Arc::clone(&indexer);
                            tokio::spawn(async move {
                                let t = std::time::Instant::now();
                                match warm
                                    .refresh_search_projections_concurrent(
                                        SQL_VIEW_WARMUP_CONCURRENCY,
                                    )
                                    .await
                                {
                                    Ok(report) => tracing::info!(
                                        target: "escurel",
                                        elapsed_ms = t.elapsed().as_millis() as u64,
                                        captured = report.captured.len(),
                                        failed = report.failed.len(),
                                        skipped_no_columns = report.skipped.len(),
                                        "writer boot: sql_view search projections captured"
                                    ),
                                    Err(e) => tracing::warn!(
                                        target: "escurel",
                                        error = %e,
                                        "writer boot: sql_view search projections not captured"
                                    ),
                                }
                            });
                        }

                        // Phase B (DuckLake PR 8): the writer ALSO moves
                        // onto the shared chat Postgres table — chat
                        // re-homing is symmetric across every replica, not
                        // reader-only — reusing the same catalog_dsn (see
                        // the reader arm above for the `is_pg_catalog`
                        // rationale).
                        // Phase B (DuckLake PR 9): the writer ALSO moves
                        // onto the shared events Postgres table — events
                        // re-homing is symmetric across every replica,
                        // same as chat above.
                        // Phase B (DuckLake PR 10): the writer ALSO moves
                        // its CRDT op-log/snapshots onto the shared
                        // Postgres tables — TWO attaches (see the field doc
                        // on `Indexer::crdt_pg_backend`): one on the
                        // indexer's own connection (so `list_snapshots`
                        // reads the shared table), one on
                        // `crdt_backend_concrete`'s own connection (so the
                        // live-session actor path does).
                        if lake_cfg.is_pg_catalog() {
                            // CRDT uses `crdt_pg_dsn` (defaults to the
                            // catalog DSN) — see the field doc on
                            // `EscurelConfig`.
                            let crdt_dsn =
                                self.crdt_pg_dsn.as_deref().unwrap_or(&lake_cfg.catalog_dsn);
                            match self.chat_backend {
                                AppendBackend::Postgres => {
                                    indexer.attach_chat_pg(&lake_cfg.catalog_dsn).await?;
                                }
                                AppendBackend::DuckLake => {
                                    indexer.attach_chat_lake(lake_cfg).await?;
                                }
                            }
                            match self.events_backend {
                                AppendBackend::Postgres => {
                                    indexer.attach_events_pg(&lake_cfg.catalog_dsn).await?;
                                }
                                AppendBackend::DuckLake => {
                                    indexer.attach_events_lake(lake_cfg).await?;
                                }
                            }
                            match self.events_backend {
                                AppendBackend::Postgres => {
                                    indexer.attach_drafts_pg(&lake_cfg.catalog_dsn).await?;
                                }
                                AppendBackend::DuckLake => {
                                    indexer.attach_drafts_lake(lake_cfg).await?;
                                }
                            }
                            indexer.attach_crdt_pg(crdt_dsn).await?;
                            crdt_backend_concrete
                                .attach_shared_pg(crdt_dsn, &self.tenant)
                                .await
                                .map_err(ConfigError::CrdtPg)?;
                        }

                        // Optional periodic publish (PR 7): explicit `0`
                        // (or unset with no lake-backed append surface)
                        // keeps corpus publishing manual-only via the
                        // `publish_snapshot` admin tool.
                        //
                        // A lake-backed chat/events surface changes the
                        // UNSET default only: the same task also compacts
                        // the append-shaped tables, and without it every
                        // append leaves its own Parquet file on the object
                        // store forever (inlining is off by necessity, and
                        // ducklake's own compaction calls are no-ops — see
                        // docs/notes/discovered/2026-07-25-ducklake-multiwriter-and-compaction.md).
                        // An operator's explicit `0` still wins (#372):
                        // publish cadence times `ESCUREL_SNAPSHOT_KEEP` is
                        // the lake's parquet retention window, so it must
                        // never be overridden silently — warn instead.
                        let needs_compaction = self.chat_backend == AppendBackend::DuckLake
                            || self.events_backend == AppendBackend::DuckLake;
                        let publish_secs =
                            resolve_publish_secs(self.snapshot_publish_secs, needs_compaction);
                        if publish_secs == 0 && needs_compaction {
                            tracing::warn!(
                                msg = "snapshot publish disabled by explicit \
                                       ESCUREL_SNAPSHOT_PUBLISH_SECS=0; lake-backed \
                                       append tables will NOT be compacted — every \
                                       append keeps its own parquet file until a \
                                       manual publish_snapshot",
                                "periodic publish disabled with lake-backed appends"
                            );
                        }
                        if publish_secs > 0 {
                            let handle = IndexerHandle::fixed(Arc::clone(&indexer));
                            publish_task_handle = Some(
                                crate::snapshot_publish::PublishTask::new(
                                    handle,
                                    lake_cfg.clone(),
                                    Duration::from_secs(publish_secs),
                                    self.snapshot_keep,
                                    Arc::clone(&last_published_epoch),
                                )
                                .with_compact_min_files(self.append_compact_min_files)
                                .spawn(),
                            );
                        }
                    }

                    let crdt_backend: Arc<dyn CrdtBackend> = Arc::new(crdt_backend_concrete);
                    (
                        IndexerHandle::fixed(indexer),
                        Some(crdt_backend),
                        false,
                        None,
                        publish_task_handle,
                    )
                }
            };

        // 4a. The mirror's start check: the target is the ledger's, the folder
        //     is ours (its ownership marker claimed), and a probe writes,
        //     reads, replaces, is refused, moves and deletes a test file.
        //     Wrong credentials or another target stop the start; a store that
        //     is only down (with a ledger) starts read only.
        if let Some(m) = mirror.as_ref() {
            // The working copy: a first start with an empty folder copies
            // the pages it holds there (after serving starts).
            let indexer = indexer_handle.current();
            let wc = crate::mirror_write::IndexerWorkingCopy::new(&indexer, None);
            match m.start_with_working_copy(&wc).await {
                Ok(report) => {
                    for notice in &report.notices {
                        tracing::warn!(target: "escurel", notice = %notice, "mirror start");
                    }
                    tracing::info!(target: "escurel", access = report.access.as_str(), reason = ?report.access.reason(), "mirror: start check done");
                }
                Err(e) => {
                    tracing::error!(target: "escurel", error = %e, "mirror: the start check refused");
                    return Err(ConfigError::InvalidValue {
                        var: "ESCUREL_MIRROR_REMOTE",
                        value: m.remote().backend().to_owned(),
                        reason: "the remote store's start check refused (see the log)",
                    });
                }
            }
        }

        // 4b. Finish or abandon remote writes a crash left in the mirror's
        //     journal, before anything is served, once the folder is ours.
        if let Some(m) = mirror.as_ref().filter(|m| m.claimed()) {
            let gate = tokio::sync::Mutex::new(());
            crate::mirror_write::recover(m, &indexer_handle.current(), &gate, None)
                .await
                .map_err(|e| {
                    tracing::error!(target: "escurel", error = %e, "mirror recovery failed");
                    ConfigError::InvalidValue {
                        var: "ESCUREL_MIRROR_REMOTE",
                        value: m.remote().backend().to_owned(),
                        reason: "the mirror's journal could not be read for recovery",
                    }
                })?;
        }

        // 5. OIDC verifier (only when an issuer is configured).
        let verifier = self.build_verifier();

        // 6. Quota + tenant store. Per-tenant overrides (#247) come from the
        //    served tenant's spec; absent → gateway defaults.
        let quota_mgr = QuotaManager::new(QuotaConfig::defaults());
        if let Some(over) = tenant_spec.as_ref().and_then(|s| s.quotas) {
            quota_mgr.set_for_tenant(
                &self.tenant,
                apply_quota_override(QuotaConfig::defaults(), over),
            );
        }
        let quota = Some(Arc::new(quota_mgr));
        let tenant_store = Arc::new(FsTenantStore::new(self.data_dir.join("tenants")));
        // #247: cache the served tenant's suspend flag for the dispatch gate.
        let tenant_suspended = Arc::new(std::sync::atomic::AtomicBool::new(matches!(
            tenant_spec.as_ref().map(|s| s.status),
            Some(escurel_admin::TenantStatus::Suspended)
        )));

        // 7. Readiness probe over the live dependencies.
        // Zero-vector embeddings (explicit `zero`, or `gemini` without a key) leave lexical search
        // working and semantic search inert: say so on /readyz and /metrics instead of only in a
        let unauthenticated_exposed =
            self.auth.is_none() && !listener_is_loopback(&self.listen_http);
        if unauthenticated_exposed {
            tracing::warn!(
                target: "escurel",
                listen = %self.listen_http,
                "AUTHENTICATION IS DISABLED and the HTTP listener is not loopback: every caller who \
                 can reach it is a tenant ADMIN (read, write, run). Set ESCUREL_AUTH_OIDC_ISSUER, \
                 or bind to 127.0.0.1 behind an authenticating proxy"
            );
        }
        let readiness = Arc::new(
            DependencyProbe::new(
                Arc::clone(&store),
                Arc::clone(&embedder),
                self.tenant.clone(),
            )
            .with_indexer(indexer_handle.clone())
            .with_embedding_provider(embed_cfg.embedding_provider.name())
            .with_unauthenticated_exposed(unauthenticated_exposed),
        );

        let server_config = ServerConfig {
            // Per-instance write ACL (`ESCUREL_WRITE_ACL`): enforce (default) |
            // log | off. Env-only (no TOML key) so it can be flipped at deploy
            // without a config-file change; read via the config source in `from_source`.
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
            // Skill-page `autonomy:` lint (`ESCUREL_AUTONOMY_LINT`): off
            // (default) | log | enforce. Same env-only rollout, for the same
            // reason — refusing writes over a field that has been free-form
            // until now needs a dark rung and an observed rung first.
            autonomy_lint: crate::AutonomyLintMode::from_env(),
            egress: self.egress.clone(),
            listen: self.listen_http.clone(),
            version: self.version.clone(),
            readiness,
            // The hard tenant boundary is driven by the configured tenant,
            // independent of the indexer, so it holds for every route.
            served_tenant: Some(self.tenant.clone()),
            indexer: Some(indexer_handle),
            mirror_sync: mirror
                .as_ref()
                .and(self.mirror.as_ref())
                .and_then(|m| m.sync_every),
            mirror,
            mirror_directory,
            verifier,
            signer: self.build_signer()?,
            bridge_mint: self.bridge_mint.clone(),
            minted_run_sweep: None,
            quota,
            tenant_store: Some(tenant_store),
            crdt_backend,
            // A ducklake reader has no local write surface: no CRDT/chat,
            // no per-instance page edits, no event bus (Phase B — re-
            // homing those off the writer — is out of scope for this
            // PR). `dispatch_tools_call` consults this to reject the
            // mutating / chat-and-CRDT tool surface with a typed error
            // instead of silently misbehaving against an absent backend.
            reader_mode,
            // DuckLake publish/GC surface (PR 7): `None` for the
            // single-file backend, so `publish_snapshot` refuses with a
            // typed precondition error rather than running against a
            // backend that never publishes.
            lake: self.lake.clone(),
            snapshot_keep: self.snapshot_keep,
            last_published_epoch: Arc::clone(&last_published_epoch),
            // Hot-reload seam: the live embedder plus a factory that
            // rebuilds it from this config on demand. The
            // `embedding_reload` admin RPC retries a degraded-start
            // model load by calling the factory and swapping the
            // result into `embedder`.
            embedder_reload: Some(Arc::clone(&embedder)),
            embedder_factory: Some(embed_cfg.embedder_factory()),
            tenant_suspended,
            // #246 eager per-edit improvement: opt-in via env, off by default.
            emit_edit_events: std::env::var("ESCUREL_EMIT_EDIT_EVENTS")
                .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
                .unwrap_or(false),
            run_progress_keep: match std::env::var("ESCUREL_RUN_PROGRESS_KEEP") {
                Ok(raw) if !raw.trim().is_empty() => {
                    raw.trim().parse::<usize>().ok().filter(|n| *n >= 1).ok_or(
                        ConfigError::InvalidValue {
                            var: "ESCUREL_RUN_PROGRESS_KEEP",
                            value: raw,
                            reason: "expected a positive integer",
                        },
                    )?
                }
                _ => crate::mcp::DEFAULT_RUN_PROGRESS_KEEP,
            },
            run_transcript_retention: run_transcript_retention(
                std::env::var("ESCUREL_RUN_TRANSCRIPT_RETENTION_DAYS").ok(),
            )?,
            fts_refresh: self.fts_refresh,
            shutdown_drain: match std::env::var("ESCUREL_SHUTDOWN_DRAIN_SECS") {
                Ok(raw) if !raw.trim().is_empty() => std::time::Duration::from_secs(
                    raw.trim().parse::<u64>().ok().filter(|n| *n >= 1).ok_or(
                        ConfigError::InvalidValue {
                            var: "ESCUREL_SHUTDOWN_DRAIN_SECS",
                            value: raw,
                            reason: "expected a positive number of seconds",
                        },
                    )?,
                ),
                _ => crate::server::DEFAULT_SHUTDOWN_DRAIN,
            },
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
                _ => crate::server::DEFAULT_EVENT_CLAIM_BOOT_GRACE,
            },
            demo_dir: self.demo_dir.clone(),
            mcp_max_body_bytes: self.mcp_max_body_bytes,
            mcp_tool_profile: self.mcp_tool_profile,
            ingest_max_body_bytes: self.ingest_max_body_bytes,
            vfs_ingest: self.vfs_ingest.clone(),
            webhook_url: self.webhook_url.clone(),
            webhook_secret: self.webhook_secret.clone(),
            schedule_webhook_secret: self.schedule_webhook_secret.clone(),
            pack_secret: self.pack_secret.clone(),
            operation_slug_secret: self.operation_slug_secret.clone(),
            metrics_listen: self.metrics_listen.clone(),
        };

        let handle = serve(server_config, telemetry_guard).await.map_err(|e| {
            // Attribute a bind failure to the knob that actually controls
            // the listener that failed — a busy metrics port sends the
            // operator to `ESCUREL_OBSERVABILITY_METRICS_LISTEN`, not the
            // HTTP dial (#301).
            let var = match &e {
                crate::ServerError::MetricsBind { .. } => "ESCUREL_OBSERVABILITY_METRICS_LISTEN",
                _ => "ESCUREL_SERVER_LISTEN_HTTP",
            };
            ConfigError::InvalidValue {
                var,
                value: e.to_string(),
                reason: "failed to bind / serve",
            }
        })?;

        Ok(BootedServer {
            handle,
            embedder,
            refresh_handle,
            publish_handle,
            writer_lease: writer_lease_guard,
            local_lock: None,
        })
    }

    async fn build_local(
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
            Some(load_or_generate_local_signing_key(&signing_key_path)?)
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
                        log_embedding_space(&indexer, &outcome);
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

    async fn build_lane_store(&self) -> Result<Arc<dyn LaneStore>, ConfigError> {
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

    /// Build the embedder behind the reloadable seam. A load failure
    /// (real model missing / unreachable) is logged and degrades to a
    /// `ZeroEmbedder` placeholder rather than aborting the boot — unless
    /// `ESCUREL_EMBEDDER_REQUIRED` is set, in which case the failure is
    /// propagated and the boot aborts (#299).
    async fn build_embedder(&self) -> Result<ReloadableEmbedder, ConfigError> {
        match self.load_real_embedder().await {
            Ok(inner) => Ok(ReloadableEmbedder::loaded(inner)),
            Err(e) if self.embedder_required => {
                // Fail loud: the operator opted into a hard embedder
                // requirement, so a degraded (zero-vector, FTS-only) boot is
                // not acceptable — surface the load failure as fatal.
                tracing::error!(
                    error = %e,
                    provider = ?self.embedding_provider,
                    "embedder failed to load and ESCUREL_EMBEDDER_REQUIRED is set; aborting boot"
                );
                Err(e)
            }
            Err(e) => {
                tracing::warn!(
                    error = %e,
                    provider = ?self.embedding_provider,
                    "embedder failed to load; booting degraded — /readyz embedder=false, \
                     retry via the embedding_reload admin RPC"
                );
                Ok(ReloadableEmbedder::degraded(self.embedding_dim))
            }
        }
    }

    /// Build the on-demand rebuild closure the `embedding_reload`
    /// admin tool invokes. It captures a clone of this config so the
    /// server layer never has to own the original `EscurelConfig`;
    /// each call re-attempts [`load_real_embedder`](Self::load_real_embedder)
    /// and, on success, returns the real embedder plus a revision
    /// label (the model id / path, falling back to the provider
    /// name) so the admin response can name which model is live.
    fn embedder_factory(&self) -> EmbedderFactory {
        let cfg = self.clone();
        Arc::new(move || {
            let cfg = cfg.clone();
            Box::pin(async move {
                let embedder = cfg.load_real_embedder().await.map_err(|e| e.to_string())?;
                Ok((embedder, cfg.embedder_revision()))
            })
        })
    }

    /// Load the served tenant's spec from
    /// `<data_dir>/tenants/<tenant>/tenant.json` (#247). `None` when the tenant
    /// isn't provisioned or the file is absent/malformed — the gateway then
    /// runs on env defaults, exactly as before this field existed.
    async fn load_served_tenant_spec(&self) -> Option<escurel_admin::TenantSpec> {
        let path = self
            .data_dir
            .join("tenants")
            .join(&self.tenant)
            .join("tenant.json");
        let bytes = tokio::fs::read(&path).await.ok()?;
        serde_json::from_slice(&bytes).ok()
    }

    /// A config clone whose embedding provider/model/dim are overridden by the
    /// tenant's declared `embedding_provider` (#247). No override → a plain
    /// clone (env defaults win).
    fn with_tenant_embedding(&self, spec: Option<&escurel_admin::TenantSpec>) -> Self {
        let mut cfg = self.clone();
        if let Some(ep) = spec.and_then(|s| s.embedding_provider.as_ref()) {
            let p = parse_embedding_provider(&ep.provider);
            // A tenant spec may not send every page body to an endpoint the
            // operator never named: an OpenAI-compatible provider from a spec
            // needs ESCUREL_EMBEDDING_OPENAI_BASE_URL set in the environment
            // (no fallback to a provider default such as Model Studio Beijing).
            if matches!(
                p,
                Some(
                    EmbeddingProvider::OpenAi
                        | EmbeddingProvider::OpenRouter
                        | EmbeddingProvider::Alibaba
                        | EmbeddingProvider::OpenAiCompatible
                )
            ) && self.embedding_openai_base_url.is_none()
            {
                tracing::warn!(
                    target: "escurel",
                    provider = %ep.provider,
                    "tenant spec asks for an OpenAI-compatible embedder but \
                     ESCUREL_EMBEDDING_OPENAI_BASE_URL is unset; keeping the configured provider"
                );
                return cfg;
            }
            if let Some(p) = p {
                cfg.embedding_provider = p;
            }
            if let Some(m) = ep.model.clone() {
                cfg.embedding_model = Some(m);
            }
            if let Some(d) = ep.dim {
                cfg.embedding_dim = d;
            }
        }
        cfg
    }

    /// A short label naming the model that would load — the model
    /// id / path when set, otherwise the provider name. Surfaced as
    /// `EmbeddingReloadResponse.model_revision`.
    fn embedder_revision(&self) -> String {
        if let Some(model) = self.embedding_model.as_ref().filter(|m| !m.is_empty()) {
            return model.clone();
        }
        self.embedding_provider.name().to_owned()
    }

    /// Attempt to construct the configured real embedder. The
    /// candle / gemini paths are feature-gated; selecting a provider
    /// the build lacks is a recoverable (degraded-start) error.
    async fn load_real_embedder(&self) -> Result<Arc<dyn Embedder>, ConfigError> {
        match self.embedding_provider {
            EmbeddingProvider::Zero => Ok(Arc::new(ZeroEmbedder::new(self.embedding_dim))),
            EmbeddingProvider::Gemini => self.load_gemini(),
            EmbeddingProvider::EmbeddingGemma => self.load_embeddinggemma().await,
            EmbeddingProvider::OpenAi
            | EmbeddingProvider::OpenRouter
            | EmbeddingProvider::Alibaba
            | EmbeddingProvider::OpenAiCompatible => self.load_openai(),
        }
    }

    /// An OpenAI-compatible embedder (`openai`, `openrouter`, `alibaba`, or
    /// `openai-compatible`). Unlike the keyless Gemini default, a missing key
    /// is a load error (degraded start, or a refused boot under
    /// `ESCUREL_EMBEDDER_REQUIRED`): this provider is chosen on purpose, and
    /// silently embedding zeros would hide that it is broken.
    #[cfg(feature = "openai-embeddings")]
    fn load_openai(&self) -> Result<Arc<dyn Embedder>, ConfigError> {
        use escurel_embed::{OpenAiEmbedder, OpenAiPreset};
        use secrecy::ExposeSecret as _;

        if self.embedding_dim == 0 {
            return Err(ConfigError::InvalidValue {
                var: "ESCUREL_EMBEDDING_DIM",
                value: "0".to_owned(),
                reason: "expected a positive integer",
            });
        }

        struct OpenAiPresetSpec<'a> {
            default_base_url: Option<&'static str>,
            default_model: Option<&'static str>,
            default_batch: usize,
            env_key: Option<&'a secrecy::SecretString>,
            missing_key_var: &'static str,
        }

        fn from_meta<'a>(
            preset: OpenAiPreset,
            env_key: Option<&'a secrecy::SecretString>,
            missing_key_var: &'static str,
        ) -> OpenAiPresetSpec<'a> {
            let meta = preset.meta();
            OpenAiPresetSpec {
                default_base_url: Some(meta.base_url),
                default_model: Some(meta.default_model),
                default_batch: meta.default_batch,
                env_key,
                missing_key_var,
            }
        }

        let spec = match self.embedding_provider {
            EmbeddingProvider::OpenAi => from_meta(
                OpenAiPreset::OpenAi,
                self.embedding_openai_api_key.as_ref(),
                "ESCUREL_OPENAI_API_KEY / OPENAI_API_KEY or ESCUREL_EMBEDDING_OPENAI_API_KEY_FILE",
            ),
            EmbeddingProvider::OpenRouter => from_meta(
                OpenAiPreset::OpenRouter,
                self.embedding_openrouter_api_key.as_ref(),
                "ESCUREL_OPENROUTER_API_KEY / OPENROUTER_API_KEY or ESCUREL_EMBEDDING_OPENAI_API_KEY_FILE",
            ),
            EmbeddingProvider::Alibaba => from_meta(
                OpenAiPreset::Alibaba,
                None,
                "ESCUREL_EMBEDDING_OPENAI_API_KEY_FILE",
            ),
            EmbeddingProvider::OpenAiCompatible => OpenAiPresetSpec {
                default_base_url: None,
                default_model: None,
                default_batch: 16,
                env_key: None,
                missing_key_var: "ESCUREL_EMBEDDING_OPENAI_API_KEY_FILE",
            },
            EmbeddingProvider::Zero
            | EmbeddingProvider::Gemini
            | EmbeddingProvider::EmbeddingGemma => unreachable!(),
        };

        let provider = self.embedding_provider.name();
        let missing = |var: &'static str| ConfigError::MissingEmbedderField { provider, var };
        let base_url = self
            .embedding_openai_base_url
            .clone()
            .or_else(|| spec.default_base_url.map(str::to_owned))
            .ok_or_else(|| missing("ESCUREL_EMBEDDING_OPENAI_BASE_URL"))?;
        let model = self
            .embedding_model
            .clone()
            .filter(|m| !m.trim().is_empty())
            .or_else(|| spec.default_model.map(str::to_owned))
            .ok_or_else(|| missing("ESCUREL_EMBEDDING_MODEL"))?;
        // Key file always takes precedence if set; otherwise presets may use
        // their configured env-var key.
        let (key_str, key_source_var) = match self.embedding_openai_api_key_file.as_deref() {
            Some(path) => {
                // The error names the path, never the content.
                let raw = std::fs::read_to_string(path).map_err(|e| ConfigError::InvalidValue {
                    var: "ESCUREL_EMBEDDING_OPENAI_API_KEY_FILE",
                    value: format!("{path} ({})", e.kind()),
                    reason: "cannot read the API key file",
                })?;
                (raw, "ESCUREL_EMBEDDING_OPENAI_API_KEY_FILE")
            }
            None => {
                let secret = spec.env_key.ok_or_else(|| missing(spec.missing_key_var))?;
                (secret.expose_secret().to_owned(), spec.missing_key_var)
            }
        };
        let key = key_str.trim();
        if key.is_empty() || key.contains(char::is_whitespace) {
            return Err(ConfigError::InvalidValue {
                var: key_source_var,
                value: self
                    .embedding_openai_api_key_file
                    .clone()
                    .unwrap_or_else(|| "<redacted>".to_owned()),
                reason: "the API key is empty or holds whitespace",
            });
        }

        // The identity names the endpoint for a generic provider: the same
        // model name at two hosts is not promised to be the same model.
        let label = if self.embedding_provider == EmbeddingProvider::OpenAiCompatible {
            let host = reqwest::Url::parse(base_url.trim())
                .ok()
                .and_then(|u| u.host_str().map(str::to_owned))
                .unwrap_or_default();
            format!("{provider}@{host}")
        } else {
            provider.to_owned()
        };
        let e = OpenAiEmbedder::new(label, &base_url, key, model, self.embedding_dim)
            .map_err(|e| map_openai_embedder_error(e, key_source_var))?
            .with_max_batch(self.embedding_openai_batch.unwrap_or(spec.default_batch))
            .with_send_dimensions(self.embedding_openai_send_dimensions);
        Ok(Arc::new(e))
    }

    #[cfg(not(feature = "openai-embeddings"))]
    fn load_openai(&self) -> Result<Arc<dyn Embedder>, ConfigError> {
        Err(ConfigError::EmbedderFeatureDisabled {
            provider: self.embedding_provider.name(),
            feature: "openai-embeddings",
        })
    }

    #[cfg(feature = "gemini")]
    fn load_gemini(&self) -> Result<Arc<dyn Embedder>, ConfigError> {
        // Key file always takes precedence over env vars so GUI/daemon launches
        // that do not inherit shell profiles can still run hybrid search.
        let key_opt = match self.gemini_api_key_file.as_deref() {
            Some(path) => {
                let raw = std::fs::read_to_string(path).map_err(|e| ConfigError::InvalidValue {
                    var: "ESCUREL_EMBEDDING_GEMINI_API_KEY_FILE",
                    value: format!("{path} ({})", e.kind()),
                    reason: "cannot read the API key file",
                })?;
                let trimmed = raw.trim().to_owned();
                if trimmed.is_empty() || trimmed.contains(char::is_whitespace) {
                    return Err(ConfigError::InvalidValue {
                        var: "ESCUREL_EMBEDDING_GEMINI_API_KEY_FILE",
                        value: path.to_owned(),
                        reason: "the API key is empty or holds whitespace",
                    });
                }
                Some(trimmed)
            }
            None => self.gemini_api_key.clone().filter(|k| !k.is_empty()),
        };
        let Some(key) = key_opt else {
            tracing::warn!(
                "ESCUREL_EMBEDDING_PROVIDER=gemini but no Gemini API key is set; \
                 falling back to zero-vector embeddings (semantic search disabled). Set \
                 `[embedding] api_key_file` (in OS app data) or GEMINI_API_KEY (or \
                 ESCUREL_EMBEDDING_PROVIDER=embeddinggemma/zero) to silence this."
            );
            return Ok(Arc::new(ZeroEmbedder::new(self.embedding_dim)));
        };
        let mut e = escurel_embed::GeminiEmbedder::new(key).with_dim(self.embedding_dim);
        if let Some(model) = &self.embedding_model {
            e = e.with_model(model.clone());
        }
        Ok(Arc::new(e))
    }

    #[cfg(not(feature = "gemini"))]
    fn load_gemini(&self) -> Result<Arc<dyn Embedder>, ConfigError> {
        Err(ConfigError::EmbedderFeatureDisabled {
            provider: "gemini",
            feature: "gemini",
        })
    }

    #[cfg(feature = "embeddinggemma")]
    async fn load_embeddinggemma(&self) -> Result<Arc<dyn Embedder>, ConfigError> {
        // Default to a BERT-family sentence-transformer that the candle
        // backend can actually load today. `google/embeddinggemma-300m` is a
        // `gemma3_text` model — candle-transformers has no Gemma3 embedding
        // path yet (its config even parses differently: `hidden_activation`
        // vs BERT's `hidden_act`), so it fails to load and silently degrades.
        // `BAAI/bge-base-en-v1.5` is 768-dim (matching the default
        // `ESCUREL_EMBEDDING_DIM`) and loads cleanly. Revisit EmbeddingGemma
        // once `gemma3` lands in candle-transformers. See #299.
        let repo = self
            .embedding_model
            .clone()
            .unwrap_or_else(|| "BAAI/bge-base-en-v1.5".to_owned());
        // `from_hf_hub` is async (it fetches the weights into the HF
        // cache on a cold start); `build` is async so we await it
        // directly. Substrate production bakes the model into the
        // golden image, so the hub fetch is the dev / first-boot path.
        let loaded = escurel_embed::CandleEmbedder::from_hf_hub(&repo, self.embedding_dim)
            .await
            .map_err(|e| ConfigError::InvalidValue {
                var: "ESCUREL_EMBEDDING_MODEL",
                value: e.to_string(),
                reason: "failed to load the candle (BERT-family) sentence-transformer",
            })?;
        Ok(Arc::new(loaded))
    }

    #[cfg(not(feature = "embeddinggemma"))]
    async fn load_embeddinggemma(&self) -> Result<Arc<dyn Embedder>, ConfigError> {
        Err(ConfigError::EmbedderFeatureDisabled {
            provider: "embeddinggemma",
            feature: "embeddinggemma",
        })
    }

    /// Attach the configured reranker to a freshly built indexer. `Off` (or a
    /// load failure) leaves the indexer reranker-less; `Bge` loads the
    /// cross-encoder and wires the rerank stage. Never fatal — a model load
    /// failure degrades to first-stage-only ranking with a warning.
    async fn attach_retrieval(&self, base: Indexer) -> Indexer {
        // Load the cross-encoder when rerank is on; a load failure is
        // degraded-start (warn + run without rerank), never fatal.
        let reranker = if self.rerank_mode == RerankMode::Bge {
            match self.load_reranker().await {
                Ok(r) => {
                    tracing::info!(
                        model = %self.rerank_model,
                        candidates = self.rerank_candidates,
                        "cross-encoder rerank enabled",
                    );
                    Some(r)
                }
                Err(e) => {
                    tracing::warn!(
                        error = %e,
                        model = %self.rerank_model,
                        "reranker failed to load; serving first-stage ranking (rerank disabled)",
                    );
                    None
                }
            }
        } else {
            None
        };

        // One RetrievalConfig carries both stages: rerank is enabled only if a
        // reranker actually loaded; two-pass is independent (issue #218).
        let mut retrieval = if reranker.is_some() {
            escurel_index::RetrievalConfig::enabled(self.rerank_candidates)
        } else {
            escurel_index::RetrievalConfig::disabled()
        };
        if self.two_pass {
            tracing::info!(
                coarse_dim = self.coarse_dim,
                coarse_candidates = self.coarse_candidates,
                "matryoshka two-pass vector search enabled",
            );
            retrieval = retrieval.with_two_pass(self.coarse_dim, self.coarse_candidates);
        }

        // The per-query bound (#455) — applied here because this is where the
        // configured Indexer is finished, and it is a property of the running
        // instance rather than of its construction.
        base.set_query_timeout(std::time::Duration::from_millis(self.query_timeout_ms));
        base.set_sql_view_capture_timeout(self.sql_view_capture_timeout);
        match reranker {
            Some(r) => base.with_reranker(r, retrieval),
            None => base.with_retrieval(retrieval),
        }
    }

    /// Load the candle cross-encoder reranker. The `rerank_model` is a local
    /// directory (air-gapped bake) when it exists on disk, else an HF repo id
    /// fetched into the hub cache on first boot.
    #[cfg(feature = "rerank")]
    async fn load_reranker(&self) -> Result<Arc<dyn escurel_embed::Reranker>, ConfigError> {
        use escurel_embed::CrossEncoderReranker;
        let model = &self.rerank_model;
        let dir = std::path::Path::new(model);
        let loaded = if dir.is_dir() {
            CrossEncoderReranker::from_local(
                &dir.join("config.json"),
                &dir.join("tokenizer.json"),
                &dir.join("model.safetensors"),
                model,
            )
        } else {
            CrossEncoderReranker::from_hf_hub(model).await
        }
        .map_err(|e| ConfigError::InvalidValue {
            var: "ESCUREL_RETRIEVAL_RERANK_MODEL",
            value: e.to_string(),
            reason: "failed to load the cross-encoder reranker",
        })?;
        Ok(Arc::new(loaded))
    }

    #[cfg(not(feature = "rerank"))]
    async fn load_reranker(&self) -> Result<Arc<dyn escurel_embed::Reranker>, ConfigError> {
        Err(ConfigError::EmbedderFeatureDisabled {
            provider: "rerank",
            feature: "rerank",
        })
    }

    /// The gateway's signing identity, when configured (P2-6). A key that
    /// does not parse is a boot failure: a gateway that silently could not
    /// mint would refuse every workbench session with a misleading reason.
    fn build_signer(&self) -> Result<Option<Arc<escurel_auth::Signer>>, ConfigError> {
        let Some(signing) = self.signing.as_ref() else {
            return Ok(None);
        };
        let signer = escurel_auth::Signer::build(
            signing.issuer.clone(),
            signing.audience.clone(),
            self.tenant.clone(),
            signing.kid.clone(),
            &signing.key_pem,
        )
        .map_err(|_| ConfigError::InvalidValue {
            var: "ESCUREL_AUTH_SIGNING_KEY",
            value: "<redacted>".to_owned(),
            reason: "not a valid RSA private key (tried PKCS#8, PKCS#1)",
        })?;
        Ok(Some(Arc::new(signer)))
    }

    fn build_verifier(&self) -> Option<Arc<OidcVerifier>> {
        let auth = self.auth.as_ref()?;
        let mut cfg = OidcConfig::new(auth.issuer.clone(), auth.audience.clone())
            .with_tenant_claim(auth.tenant_claim.clone())
            .with_admin_role(auth.admin_role_claim.clone(), auth.admin_role_value.clone())
            .with_operator_role(auth.operator_role_value.clone())
            .with_service_roles(
                auth.runner_role_value.clone(),
                auth.bridge_role_value.clone(),
            )
            .with_groups_claim(auth.groups_claim.clone())
            .with_identities_claim(auth.identities_claim.clone());
        for issuer in &auth.identities_issuers {
            cfg = cfg.with_identities_issuer(issuer.clone());
        }
        if let Some(uri) = auth.jwks_uri.clone() {
            cfg = cfg.with_jwks_uri(uri);
        }
        for (issuer, jwks_uri) in &auth.additional_issuers {
            cfg = cfg.with_additional_issuer(issuer.clone(), jwks_uri.clone());
        }
        if let Some(issuer) = &auth.bridge_issuer {
            cfg = cfg.with_bridge_issuer(issuer.clone());
        }
        for kid in &auth.bridge_kids {
            cfg = cfg.with_bridge_kid(kid.clone());
        }
        if let Some(tenant) = &auth.bridge_tenant {
            cfg = cfg.with_bridge_tenant(tenant.clone());
        }
        // A bridge turn's groups are honoured only under the gateway's own signing identity.
        if self.bridge_mint.is_some()
            && let Ok(Some(signer)) = self.build_signer()
        {
            cfg = cfg.with_minting_identity(signer.issuer(), signer.kid());
        }
        cfg.jwks_refresh = auth.jwks_refresh;
        Some(Arc::new(OidcVerifier::new(cfg)))
    }
}

/// The chat-bridge trust binds to one trusted issuer (crew security F1): a kid
/// with no bridge entry to pin, a bridge entry the gateway does not trust, or a
/// bridge entry with no kid (every token from it would be refused) cannot mean
/// what the operator wrote.
fn validate_identities(a: &AuthConfig) -> Result<(), String> {
    let cfg = OidcConfig::new(a.issuer.clone(), a.audience.clone())
        .with_tenant_claim(a.tenant_claim.clone())
        .with_admin_role(a.admin_role_claim.clone(), a.admin_role_value.clone())
        .with_groups_claim(a.groups_claim.clone())
        .with_identities_claim(a.identities_claim.clone());
    if let Some(problem) = cfg.identities_claim_problem() {
        return Err(format!("ESCUREL_AUTH_IDENTITIES_CLAIM: {problem}"));
    }
    for issuer in &a.identities_issuers {
        if !a.additional_issuers.iter().any(|(i, _)| i == issuer) {
            return Err(format!(
                "ESCUREL_AUTH_IDENTITIES_ISSUERS names `{issuer}`, which is not an additional \
                 trusted issuer (ESCUREL_AUTH_OIDC_ISSUER_<N>); the primary issuer needs no entry"
            ));
        }
    }
    Ok(())
}

fn validate_bridge_trust(a: &AuthConfig, served_tenant: &str) -> Result<(), String> {
    let Some(bridge) = a.bridge_issuer.as_deref() else {
        return match a.bridge_kids.first() {
            Some(kid) => Err(format!(
                "ESCUREL_AUTH_BRIDGE_KID names `{kid}` but ESCUREL_AUTH_BRIDGE_ISSUER is unset; \
                 the restriction belongs to the bridge's trust entry"
            )),
            None => Ok(()),
        };
    };
    let trusted = a.issuer == bridge || a.additional_issuers.iter().any(|(i, _)| i == bridge);
    if !trusted {
        return Err(format!(
            "ESCUREL_AUTH_BRIDGE_ISSUER `{bridge}` is not a trusted issuer \
             (ESCUREL_AUTH_OIDC_ISSUER or ESCUREL_AUTH_OIDC_ISSUER_<N>)"
        ));
    }
    if a.bridge_kids.is_empty() {
        return Err(
            "ESCUREL_AUTH_BRIDGE_ISSUER is set but ESCUREL_AUTH_BRIDGE_KID lists no kid; \
             every token from the bridge would be refused"
                .to_owned(),
        );
    }
    match a.bridge_tenant.as_deref() {
        None => Err(
            "ESCUREL_AUTH_BRIDGE_TENANT is required with ESCUREL_AUTH_BRIDGE_ISSUER: \
             the one tenant the bridge's tokens may name"
                .to_owned(),
        ),
        Some(t) if t != served_tenant => Err(format!(
            "ESCUREL_AUTH_BRIDGE_TENANT `{t}` is not the served tenant `{served_tenant}`; \
             a bridge serves one tenant's gateway"
        )),
        Some(_) => Ok(()),
    }
}

#[cfg(feature = "openai-embeddings")]
fn map_openai_embedder_error(
    err: escurel_embed::EmbedError,
    key_source_var: &'static str,
) -> ConfigError {
    let msg = err.to_string();
    let var = if msg.contains("base URL") {
        "ESCUREL_EMBEDDING_OPENAI_BASE_URL"
    } else if msg.contains("dimension") {
        "ESCUREL_EMBEDDING_DIM"
    } else if msg.contains("API key") {
        key_source_var
    } else if msg.contains("model") {
        "ESCUREL_EMBEDDING_MODEL"
    } else {
        "ESCUREL_EMBEDDING_PROVIDER"
    };
    ConfigError::InvalidValue {
        var,
        value: msg,
        reason: "cannot build the OpenAI-compatible embedder",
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
    fn required_run_roles_are_loaded_from_the_auth_config_source() {
        let cfg = cfg_from(&[
            ("ESCUREL_AUTH_OIDC_ISSUER", "https://issuer.example"),
            ("ESCUREL_AUTH_ROLE_REQUIRES_RUN", " app:worker, app:batch "),
        ]);
        let roles = cfg.auth.unwrap().role_tools;
        assert!(roles.requires_run(&["app:worker".into()]));
        assert!(roles.requires_run(&["app:batch".into()]));
        assert!(!roles.requires_run(&["editors".into()]));
        assert!(roles.restriction(&["app:worker".into()]).is_none());
    }

    #[test]
    fn required_run_builtin_collision_names_the_correct_setting() {
        let vars = HashMap::from([
            ("ESCUREL_AUTH_OIDC_ISSUER", "https://issuer.example"),
            ("ESCUREL_AUTH_ADMIN_ROLE_VALUE", "app:boss"),
            ("ESCUREL_AUTH_ROLE_REQUIRES_RUN", "app:boss"),
        ]);
        let result = EscurelConfig::from_source(&|k: &str| vars.get(k).map(|v| (*v).to_owned()));
        assert!(
            matches!(result, Err(ConfigError::RoleRequiresRun(_))),
            "{result:?}"
        );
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
mod rerank_config_tests {
    use super::*;
    use std::collections::HashMap;

    fn cfg_from(pairs: &[(&str, &str)]) -> Result<EscurelConfig, ConfigError> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        EscurelConfig::from_source(&move |k: &str| map.get(k).cloned())
    }

    #[test]
    fn rerank_default_matches_build_feature_and_knobs() {
        let c = cfg_from(&[]).expect("config builds");
        // "default-on where built": Bge under `--features rerank`, else Off.
        let expected = if cfg!(feature = "rerank") {
            RerankMode::Bge
        } else {
            RerankMode::Off
        };
        assert_eq!(c.rerank_mode, expected);
        assert_eq!(c.rerank_candidates, 100);
        assert_eq!(c.rerank_model, "BAAI/bge-reranker-v2-m3");
        assert_eq!(c.rerank_device, "cpu");
    }

    #[test]
    fn rerank_env_overrides_take_effect() {
        let c = cfg_from(&[
            ("ESCUREL_RETRIEVAL_RERANK", "bge"),
            ("ESCUREL_RETRIEVAL_RERANK_CANDIDATES", "50"),
            ("ESCUREL_RETRIEVAL_RERANK_MODEL", "BAAI/bge-reranker-base"),
        ])
        .expect("config builds");
        assert_eq!(c.rerank_mode, RerankMode::Bge);
        assert_eq!(c.rerank_candidates, 50);
        assert_eq!(c.rerank_model, "BAAI/bge-reranker-base");
    }

    #[test]
    fn rerank_explicit_off() {
        let c = cfg_from(&[("ESCUREL_RETRIEVAL_RERANK", "off")]).expect("config builds");
        assert_eq!(c.rerank_mode, RerankMode::Off);
    }

    #[test]
    fn rerank_invalid_value_errors() {
        let err = cfg_from(&[("ESCUREL_RETRIEVAL_RERANK", "bogus")]).expect_err("must reject");
        assert!(matches!(
            err,
            ConfigError::InvalidValue {
                var: "ESCUREL_RETRIEVAL_RERANK",
                ..
            }
        ));
    }

    #[test]
    fn two_pass_defaults_off_with_standard_knobs() {
        let c = cfg_from(&[]).expect("config builds");
        assert!(!c.two_pass);
        assert_eq!(c.coarse_dim, 128);
        assert_eq!(c.coarse_candidates, 500);
    }

    #[test]
    fn two_pass_env_overrides_take_effect() {
        let c = cfg_from(&[
            ("ESCUREL_RETRIEVAL_TWO_PASS", "true"),
            ("ESCUREL_RETRIEVAL_COARSE_DIM", "256"),
            ("ESCUREL_RETRIEVAL_COARSE_CANDIDATES", "800"),
        ])
        .expect("config builds");
        assert!(c.two_pass);
        assert_eq!(c.coarse_dim, 256);
        assert_eq!(c.coarse_candidates, 800);
    }

    #[test]
    fn two_pass_truthy_and_falsy_values() {
        for v in ["1", "yes", "on", "TRUE"] {
            assert!(
                cfg_from(&[("ESCUREL_RETRIEVAL_TWO_PASS", v)])
                    .unwrap()
                    .two_pass,
                "{v:?} should enable two-pass",
            );
        }
        for v in ["false", "0", "off", ""] {
            assert!(
                !cfg_from(&[("ESCUREL_RETRIEVAL_TWO_PASS", v)])
                    .unwrap()
                    .two_pass,
                "{v:?} should leave two-pass off",
            );
        }
    }

    #[test]
    fn coarse_dim_invalid_value_errors() {
        let err = cfg_from(&[("ESCUREL_RETRIEVAL_COARSE_DIM", "lots")]).expect_err("must reject");
        assert!(matches!(
            err,
            ConfigError::InvalidValue {
                var: "ESCUREL_RETRIEVAL_COARSE_DIM",
                ..
            }
        ));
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

/// The default for `ESCUREL_RUN_TRANSCRIPT_RETENTION_DAYS`.
pub const DEFAULT_RUN_TRANSCRIPT_RETENTION_DAYS: u64 = 90;

/// `ESCUREL_RUN_TRANSCRIPT_RETENTION_DAYS` (#822), as read (`raw`): days a
/// run transcript is kept; `0` keeps them forever (`None`), unset or blank is
/// [`DEFAULT_RUN_TRANSCRIPT_RETENTION_DAYS`], anything else refuses to start.
fn run_transcript_retention(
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
        include_str!("../../../examples/personal-kb/README.md"),
    ),
    (
        "skills/decision.md",
        include_str!("../../../examples/personal-kb/skills/decision.md"),
    ),
    (
        "skills/document.md",
        include_str!("../../../examples/personal-kb/skills/document.md"),
    ),
    (
        "skills/note.md",
        include_str!("../../../examples/personal-kb/skills/note.md"),
    ),
    (
        "skills/person.md",
        include_str!("../../../examples/personal-kb/skills/person.md"),
    ),
    (
        "skills/project.md",
        include_str!("../../../examples/personal-kb/skills/project.md"),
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

/// Make sure no other user can replace files in the directory holding the
/// signing key. A directory of ours that is group- or world-writable (a loose
/// umask) is closed; one we may not change, or a shared sticky one such as
/// `/tmp`, is refused.
fn close_key_directory(dir: &std::path::Path) -> Result<(), ConfigError> {
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let data_dir = |source| ConfigError::DataDir {
            path: dir.display().to_string(),
            source,
        };
        let mode = std::fs::metadata(dir)
            .map_err(data_dir)?
            .permissions()
            .mode();
        if mode & 0o022 == 0 {
            return Ok(());
        }
        let sticky = mode & 0o1000 != 0;
        if sticky || std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).is_err()
        {
            return Err(ConfigError::InvalidValue {
                var: "ESCUREL_SERVER_DATA_DIR",
                value: format!("{} (mode {:04o})", dir.display(), mode & 0o7777),
                reason: "the directory holding the local signing key must not be writable by others",
            });
        }
        tracing::warn!(path = %dir.display(), "data directory was writable by others; set to 0700");
    }
    #[cfg(not(unix))]
    let _ = dir;
    Ok(())
}

/// Load or generate a persistent `0600` RSA signing key under `path` for
/// `ServerMode::Local` when `ESCUREL_AUTH_SIGNING_KEY` is unset.
fn load_or_generate_local_signing_key(path: &std::path::Path) -> Result<String, ConfigError> {
    if let Some(parent) = path.parent() {
        let mut builder = std::fs::DirBuilder::new();
        builder.recursive(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::DirBuilderExt as _;
            builder.mode(0o700);
        }
        builder
            .create(parent)
            .map_err(|source| ConfigError::DataDir {
                path: parent.display().to_string(),
                source,
            })?;
        close_key_directory(parent)?;
    }
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            return Err(ConfigError::InvalidValue {
                var: "ESCUREL_AUTH_SIGNING_KEY",
                value: path.display().to_string(),
                reason: "local signing key path must not be a symlink",
            });
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = meta.permissions().mode() & 0o777;
            if (mode & 0o077) != 0 {
                return Err(ConfigError::InvalidValue {
                    var: "ESCUREL_AUTH_SIGNING_KEY",
                    value: format!("{} (mode {mode:04o})", path.display()),
                    reason: "local signing key file must have 0600 permissions on Unix",
                });
            }
        }
        let pem = std::fs::read_to_string(path).map_err(|source| ConfigError::ReadFile {
            path: path.display().to_string(),
            source,
        })?;
        if !pem.trim().is_empty() {
            return Ok(pem);
        }
    }
    let pem =
        escurel_auth::Signer::generate_rsa_pkcs1_pem().map_err(|_| ConfigError::InvalidValue {
            var: "ESCUREL_AUTH_SIGNING_KEY",
            value: "<redacted>".to_owned(),
            reason: "failed to generate local RSA signing key",
        })?;
    // An unguessable name, created by this call or not at all: a file or link
    // waiting at the name would receive the key with its own permissions.
    let tmp = path.with_extension(format!("key.tmp.{:032x}", rand::random::<u128>()));
    {
        use std::io::Write as _;
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            opts.mode(0o600);
        }
        let mut file = opts.open(&tmp).map_err(|source| ConfigError::ReadFile {
            path: tmp.display().to_string(),
            source,
        })?;
        file.write_all(pem.as_bytes())
            .map_err(|source| ConfigError::ReadFile {
                path: tmp.display().to_string(),
                source,
            })?;
        let _ = file.sync_all();
    }
    std::fs::rename(&tmp, path).map_err(|source| {
        let _ = std::fs::remove_file(&tmp);
        ConfigError::ReadFile {
            path: path.display().to_string(),
            source,
        }
    })?;
    Ok(pem)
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

/// Whether the listen address (`host:port`) only accepts connections from this machine.
fn listener_is_loopback(listen: &str) -> bool {
    match listen.parse::<std::net::SocketAddr>() {
        Ok(addr) => addr.ip().is_loopback(),
        Err(_) => listen.starts_with("localhost:"),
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

#[cfg(test)]
mod bridge_config_tests {
    use super::*;
    use std::collections::HashMap;

    const ISS: &str = "https://idp.example/realms/main";
    const BRIDGE: &str = "https://bridge.example";

    fn cfg_from(pairs: &[(&str, &str)]) -> Result<EscurelConfig, ConfigError> {
        let mut map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        map.insert("ESCUREL_AUTH_OIDC_ISSUER".into(), ISS.into());
        EscurelConfig::from_source(&move |k: &str| map.get(k).cloned())
    }

    fn refused(pairs: &[(&str, &str)]) -> String {
        match cfg_from(pairs) {
            Err(ConfigError::Bridge(why)) => why,
            other => panic!("expected a bridge refusal, got {other:?}"),
        }
    }

    /// The bridge restriction belongs to a trust entry (crew security F1), so
    /// a kid with no entry to pin, or an entry the gateway does not trust,
    /// is a configuration that cannot mean what it says: refuse to start.
    #[test]
    fn a_bridge_kid_needs_a_bridge_issuer_that_is_a_trusted_issuer() {
        let why = refused(&[("ESCUREL_AUTH_BRIDGE_KID", "bridge-key")]);
        assert!(why.contains("ESCUREL_AUTH_BRIDGE_ISSUER"), "{why}");

        let why = refused(&[
            ("ESCUREL_AUTH_BRIDGE_KID", "bridge-key"),
            ("ESCUREL_AUTH_BRIDGE_ISSUER", BRIDGE),
        ]);
        assert!(why.contains("not a trusted issuer"), "{why}");

        let why = refused(&[
            ("ESCUREL_AUTH_OIDC_ISSUER_2", BRIDGE),
            ("ESCUREL_AUTH_BRIDGE_ISSUER", BRIDGE),
        ]);
        assert!(why.contains("ESCUREL_AUTH_BRIDGE_KID"), "{why}");

        let bridge = [
            ("ESCUREL_TENANT", "acme"),
            ("ESCUREL_AUTH_OIDC_ISSUER_2", BRIDGE),
            (
                "ESCUREL_AUTH_JWKS_URI_2",
                "https://bridge.example/.well-known/jwks.json",
            ),
            ("ESCUREL_AUTH_BRIDGE_ISSUER", BRIDGE),
            ("ESCUREL_AUTH_BRIDGE_KID", "bridge-key"),
        ];
        // The bridge entry is pinned to the served tenant (crew security F2).
        let why = refused(&bridge);
        assert!(why.contains("ESCUREL_AUTH_BRIDGE_TENANT"), "{why}");
        let why = refused(&[&bridge[..], &[("ESCUREL_AUTH_BRIDGE_TENANT", "globex")]].concat());
        assert!(why.contains("not the served tenant"), "{why}");

        let ok = cfg_from(&[&bridge[..], &[("ESCUREL_AUTH_BRIDGE_TENANT", "acme")]].concat())
            .expect("a bridge entry with a kid starts");
        let v = ok.build_verifier().expect("a verifier");
        assert_eq!(v.config().bridge_issuer.as_deref(), Some(BRIDGE));
    }

    /// Crew U-F4: the env path an IT admin takes to `mint_user_token`, row by
    /// row: every boot refusal names the key to fix, and each provider's
    /// happy path maps to the config the gateway runs with.
    mod mint_from_env {
        use super::*;
        use crate::group_directory::{DirectoryConfig, google, okta};

        const GRAPH: &[(&str, &str)] = &[
            ("ESCUREL_AUTH_SIGNING_KEY", "pem-not-parsed-here"),
            (
                "ESCUREL_AUTH_BRIDGE_PRINCIPAL_TEMPLATE",
                "user:{aadObjectId}",
            ),
            ("ESCUREL_AUTH_GROUP_DIRECTORIES", "graph"),
            ("ESCUREL_AUTH_GRAPH_TENANT_ID", "tenant-guid"),
            ("ESCUREL_AUTH_GRAPH_CLIENT_ID", "app-id"),
            ("ESCUREL_AUTH_GRAPH_CLIENT_SECRET", "s3cret"),
            ("ESCUREL_AUTH_GRAPH_GROUP_PREFIX", "escurel-"),
        ];

        /// `(key, Some(v))` sets a key, `(key, None)` removes it.
        type Change<'a> = (&'a str, Option<&'a str>);

        /// `base` with `changes` applied.
        fn with(base: &[(&str, &str)], changes: &[Change]) -> Vec<(String, String)> {
            let mut out: Vec<(String, String)> = base
                .iter()
                .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
                .collect();
            for (k, v) in changes {
                out.retain(|(key, _)| key != k);
                if let Some(v) = v {
                    out.push(((*k).to_owned(), (*v).to_owned()));
                }
            }
            out
        }

        fn build(pairs: &[(String, String)]) -> Result<EscurelConfig, ConfigError> {
            let borrowed: Vec<(&str, &str)> = pairs
                .iter()
                .map(|(k, v)| (k.as_str(), v.as_str()))
                .collect();
            cfg_from(&borrowed)
        }

        fn sa_key(dir: &std::path::Path) -> String {
            use rsa::pkcs8::EncodePrivateKey;
            let pem = rsa::RsaPrivateKey::new(&mut rand::thread_rng(), 2048)
                .unwrap()
                .to_pkcs8_pem(rsa::pkcs8::LineEnding::LF)
                .unwrap()
                .to_string();
            let path = dir.join("sa.json");
            std::fs::write(
                &path,
                serde_json::json!({ "client_email": "sa@p.iam.gserviceaccount.com",
                                    "private_key": pem, "private_key_id": "k1" })
                .to_string(),
            )
            .unwrap();
            path.display().to_string()
        }

        /// An Okta service app's private key (PKCS#8 PEM), in a file.
        fn okta_app_key(dir: &std::path::Path) -> String {
            use rsa::pkcs8::EncodePrivateKey;
            let pem = rsa::RsaPrivateKey::new(&mut rand::thread_rng(), 2048)
                .unwrap()
                .to_pkcs8_pem(rsa::pkcs8::LineEnding::LF)
                .unwrap();
            let path = dir.join("okta-app.pem");
            std::fs::write(&path, pem.as_bytes()).unwrap();
            path.display().to_string()
        }

        /// #835: plain http to a loopback address is for stand-ins in tests and
        /// local development, so it needs the egress dev flag; to anything else
        /// it is refused even with the flag.
        #[test]
        fn plain_http_directory_urls_need_the_loopback_dev_flag() {
            let dir = tempfile::tempdir().unwrap();
            let sa = sa_key(dir.path());
            let google: Vec<Change> = vec![
                ("ESCUREL_AUTH_GROUP_DIRECTORIES", Some("graph,google")),
                ("ESCUREL_AUTH_GOOGLE_SA_KEY_FILE", Some(sa.as_str())),
                ("ESCUREL_AUTH_GOOGLE_GROUP_PREFIX", Some("escurel-")),
            ];
            let okta: Vec<Change> = vec![
                ("ESCUREL_AUTH_GROUP_DIRECTORIES", Some("graph,okta")),
                ("ESCUREL_AUTH_OKTA_BASE_URL", Some("https://o.okta.com")),
                ("ESCUREL_AUTH_OKTA_API_TOKEN", Some("t")),
                ("ESCUREL_AUTH_OKTA_GROUP_PREFIX", Some("escurel-")),
            ];
            let app_key = okta_app_key(dir.path());
            let okta_app: Vec<Change> = [
                &okta[..],
                &[
                    ("ESCUREL_AUTH_OKTA_API_TOKEN", None),
                    ("ESCUREL_AUTH_OKTA_AUTH", Some("oauth")),
                    ("ESCUREL_AUTH_OKTA_CLIENT_ID", Some("0oa-app")),
                    ("ESCUREL_AUTH_OKTA_PRIVATE_KEY_FILE", Some(app_key.as_str())),
                ],
            ]
            .concat();
            let teams: Vec<Change> = vec![
                ("ESCUREL_AUTH_TEAMS_APP_ID", Some("bot-app")),
                ("ESCUREL_AUTH_TEAMS_APP_SECRET", Some("s")),
            ];
            let cases: [(&str, &[Change]); 8] = [
                ("ESCUREL_AUTH_GRAPH_TOKEN_URL", &[]),
                ("ESCUREL_AUTH_GRAPH_BASE_URL", &[]),
                ("ESCUREL_AUTH_GOOGLE_TOKEN_URL", &google),
                ("ESCUREL_AUTH_GOOGLE_BASE_URL", &google),
                ("ESCUREL_AUTH_OKTA_BASE_URL", &okta),
                ("ESCUREL_AUTH_OKTA_TOKEN_URL", &okta_app),
                ("ESCUREL_AUTH_TEAMS_OPENID_METADATA", &teams),
                ("ESCUREL_AUTH_TEAMS_TOKEN_URL", &teams),
            ];
            for (key, provider) in cases {
                let at = |url: &'static str, flag: Option<&'static str>| {
                    let mut changes = provider.to_vec();
                    changes.push((key, Some(url)));
                    changes.push(("ESCUREL_EGRESS_ALLOW_LOOPBACK", flag));
                    build(&with(GRAPH, &changes))
                };
                let err = at("http://127.0.0.1:9/x", None)
                    .err()
                    .unwrap_or_else(|| panic!("{key}: loopback http started without the flag"));
                let why = err.to_string();
                assert!(
                    why.contains(key) && why.contains("ESCUREL_EGRESS_ALLOW_LOOPBACK"),
                    "{key}: {why}"
                );
                for (url, flag) in [
                    ("http://127.0.0.1:9/x", "true"),
                    ("http://[::1]:9/x", "1"),
                    ("http://localhost:9/x", "true"),
                ] {
                    if let Err(e) = at(url, Some(flag)) {
                        panic!("{key} {url} with the flag: {e}");
                    }
                }
                let err = at("http://dir.example/x", Some("true"))
                    .err()
                    .unwrap_or_else(|| panic!("{key}: non-loopback http started"));
                assert!(err.to_string().contains(key), "{key}: {err}");
            }
        }

        #[test]
        fn every_boot_refusal_names_what_to_fix() {
            let dir = tempfile::tempdir().unwrap();
            let file = |name: &str, body: &str| {
                let p = dir.path().join(name);
                std::fs::write(&p, body).unwrap();
                p.display().to_string()
            };
            let admin_map = file("admin.json", r#"{"oid-1": "admin"}"#);
            let bad_map = file("bad.json", "not json");
            let not_a_key = file("not-a-key.json", r#"{"client_email": "x"}"#);
            let secret = file("secret", "s3cret");
            let sa = sa_key(dir.path());
            let app_key = okta_app_key(dir.path());
            let okta: [Change; 4] = [
                ("ESCUREL_AUTH_GROUP_DIRECTORIES", Some("graph,okta")),
                ("ESCUREL_AUTH_OKTA_BASE_URL", Some("https://o.okta.com")),
                ("ESCUREL_AUTH_OKTA_API_TOKEN", Some("t")),
                ("ESCUREL_AUTH_OKTA_GROUP_PREFIX", Some("escurel-")),
            ];
            let okta_app = [
                &okta[..],
                &[
                    ("ESCUREL_AUTH_OKTA_API_TOKEN", None),
                    ("ESCUREL_AUTH_OKTA_AUTH", Some("oauth")),
                    ("ESCUREL_AUTH_OKTA_CLIENT_ID", Some("0oa-app")),
                    ("ESCUREL_AUTH_OKTA_PRIVATE_KEY_FILE", Some(app_key.as_str())),
                ],
            ]
            .concat();
            let google = [
                ("ESCUREL_AUTH_GROUP_DIRECTORIES", Some("google")),
                ("ESCUREL_AUTH_GRAPH_TENANT_ID", None),
                ("ESCUREL_AUTH_GRAPH_CLIENT_ID", None),
                ("ESCUREL_AUTH_GRAPH_CLIENT_SECRET", None),
                ("ESCUREL_AUTH_GRAPH_GROUP_PREFIX", None),
                ("ESCUREL_AUTH_GOOGLE_SA_KEY_FILE", Some(sa.as_str())),
                ("ESCUREL_AUTH_GOOGLE_GROUP_PREFIX", Some("escurel-")),
            ];
            let rows: Vec<(&str, Vec<Change>, &str)> = vec![
                (
                    "a directory without the template",
                    vec![("ESCUREL_AUTH_BRIDGE_PRINCIPAL_TEMPLATE", None)],
                    "ESCUREL_AUTH_BRIDGE_PRINCIPAL_TEMPLATE is not",
                ),
                (
                    "a Teams key without the template",
                    vec![
                        ("ESCUREL_AUTH_BRIDGE_PRINCIPAL_TEMPLATE", None),
                        ("ESCUREL_AUTH_GROUP_DIRECTORIES", None),
                        ("ESCUREL_AUTH_GRAPH_TENANT_ID", None),
                        ("ESCUREL_AUTH_GRAPH_CLIENT_ID", None),
                        ("ESCUREL_AUTH_GRAPH_CLIENT_SECRET", None),
                        ("ESCUREL_AUTH_GRAPH_GROUP_PREFIX", None),
                        ("ESCUREL_AUTH_TEAMS_APP_ID", Some("bot-app")),
                    ],
                    "ESCUREL_AUTH_TEAMS_APP_ID is set but ESCUREL_AUTH_BRIDGE_PRINCIPAL_TEMPLATE",
                ),
                (
                    "a mint cap without the template",
                    vec![
                        ("ESCUREL_AUTH_BRIDGE_PRINCIPAL_TEMPLATE", None),
                        ("ESCUREL_AUTH_GROUP_DIRECTORIES", None),
                        ("ESCUREL_AUTH_GRAPH_TENANT_ID", None),
                        ("ESCUREL_AUTH_GRAPH_CLIENT_ID", None),
                        ("ESCUREL_AUTH_GRAPH_CLIENT_SECRET", None),
                        ("ESCUREL_AUTH_GRAPH_GROUP_PREFIX", None),
                        ("ESCUREL_AUTH_BRIDGE_MINT_PER_MINUTE", Some("100")),
                    ],
                    "ESCUREL_AUTH_BRIDGE_MINT_PER_MINUTE is set but ESCUREL_AUTH_BRIDGE_PRINCIPAL_TEMPLATE",
                ),
                (
                    "a template that merges people",
                    vec![("ESCUREL_AUTH_BRIDGE_PRINCIPAL_TEMPLATE", Some("everyone"))],
                    "must name the person",
                ),
                (
                    "a reserved-prefix template",
                    vec![(
                        "ESCUREL_AUTH_BRIDGE_PRINCIPAL_TEMPLATE",
                        Some("svc:{userId}"),
                    )],
                    "not a person",
                ),
                (
                    "no signing key",
                    vec![("ESCUREL_AUTH_SIGNING_KEY", None)],
                    "ESCUREL_AUTH_SIGNING_KEY",
                ),
                (
                    "groups in another claim",
                    vec![("ESCUREL_AUTH_GROUPS_CLAIM", Some("groups"))],
                    "ESCUREL_AUTH_GROUPS_CLAIM",
                ),
                (
                    "an unknown provider",
                    vec![("ESCUREL_AUTH_GROUP_DIRECTORIES", Some("graph,ldap"))],
                    "names `ldap`",
                ),
                (
                    "a provider twice",
                    vec![("ESCUREL_AUTH_GROUP_DIRECTORIES", Some("graph, GRAPH"))],
                    "twice",
                ),
                (
                    "an unlisted provider's key",
                    vec![("ESCUREL_AUTH_OKTA_BASE_URL", Some("https://o.okta.com"))],
                    "ESCUREL_AUTH_OKTA_BASE_URL is set but `okta` is not",
                ),
                (
                    "a missing required key",
                    vec![("ESCUREL_AUTH_GRAPH_CLIENT_ID", None)],
                    "ESCUREL_AUTH_GRAPH_CLIENT_ID is required",
                ),
                (
                    "a secret twice",
                    vec![(
                        "ESCUREL_AUTH_GRAPH_CLIENT_SECRET_FILE",
                        Some(secret.as_str()),
                    )],
                    "ESCUREL_AUTH_GRAPH_CLIENT_SECRET or …_FILE, not both",
                ),
                (
                    "no secret",
                    vec![("ESCUREL_AUTH_GRAPH_CLIENT_SECRET", None)],
                    "ESCUREL_AUTH_GRAPH_CLIENT_SECRET (or …_FILE) is required",
                ),
                (
                    "no mapping rule",
                    vec![("ESCUREL_AUTH_GRAPH_GROUP_PREFIX", None)],
                    "without a mapping rule",
                ),
                (
                    "a map naming a reserved group",
                    vec![(
                        "ESCUREL_AUTH_GRAPH_GROUP_MAP_FILE",
                        Some(admin_map.as_str()),
                    )],
                    "cannot be a group",
                ),
                (
                    "a map that is not JSON",
                    vec![("ESCUREL_AUTH_GRAPH_GROUP_MAP_FILE", Some(bad_map.as_str()))],
                    "not a JSON object",
                ),
                (
                    "a plain-http directory",
                    vec![("ESCUREL_AUTH_GRAPH_BASE_URL", Some("http://graph.example"))],
                    "must be an https URL",
                ),
                (
                    "an opt-in that is not a boolean",
                    vec![("ESCUREL_AUTH_GRAPH_INCLUDE_M365_GROUPS", Some("yes"))],
                    "`true` or `false`",
                ),
                (
                    "a service-account file that is not a key",
                    [
                        &google[..],
                        &[("ESCUREL_AUTH_GOOGLE_SA_KEY_FILE", Some(not_a_key.as_str()))],
                    ]
                    .concat(),
                    "has no `client_email` / `private_key`",
                ),
                (
                    "an unknown Google naming",
                    [
                        &google[..],
                        &[("ESCUREL_AUTH_GOOGLE_GROUP_NAME", Some("display"))],
                    ]
                    .concat(),
                    "is `email` or `email_local`",
                ),
                (
                    "email_local without pinned domains",
                    [
                        &google[..],
                        &[("ESCUREL_AUTH_GOOGLE_GROUP_NAME", Some("email_local"))],
                    ]
                    .concat(),
                    "needs ESCUREL_AUTH_GOOGLE_GROUP_DOMAIN",
                ),
                (
                    "an unknown Okta user key",
                    vec![
                        ("ESCUREL_AUTH_GROUP_DIRECTORIES", Some("graph,okta")),
                        ("ESCUREL_AUTH_OKTA_BASE_URL", Some("https://o.okta.com")),
                        ("ESCUREL_AUTH_OKTA_API_TOKEN", Some("t")),
                        ("ESCUREL_AUTH_OKTA_GROUP_PREFIX", Some("escurel-")),
                        ("ESCUREL_AUTH_OKTA_USER_KEY", Some("login")),
                    ],
                    "is `email` or `upn`",
                ),
                (
                    "okta with no way to authenticate",
                    [&okta[..], &[("ESCUREL_AUTH_OKTA_API_TOKEN", None)]].concat(),
                    "set ESCUREL_AUTH_OKTA_AUTH",
                ),
                (
                    "an unknown Okta auth",
                    [&okta[..], &[("ESCUREL_AUTH_OKTA_AUTH", Some("basic"))]].concat(),
                    "is `ssws` or `oauth`",
                ),
                (
                    "an Okta service app without a client id",
                    [&okta_app[..], &[("ESCUREL_AUTH_OKTA_CLIENT_ID", None)]].concat(),
                    "ESCUREL_AUTH_OKTA_CLIENT_ID is required",
                ),
                (
                    "an Okta service app without a key",
                    [
                        &okta_app[..],
                        &[("ESCUREL_AUTH_OKTA_PRIVATE_KEY_FILE", None)],
                    ]
                    .concat(),
                    "ESCUREL_AUTH_OKTA_PRIVATE_KEY (or …_FILE) is required",
                ),
                (
                    "an Okta service app key that is not a PEM key",
                    [
                        &okta_app[..],
                        &[("ESCUREL_AUTH_OKTA_PRIVATE_KEY_FILE", Some(secret.as_str()))],
                    ]
                    .concat(),
                    "ESCUREL_AUTH_OKTA_PRIVATE_KEY: ",
                ),
                (
                    "an Okta service app with an API token too",
                    [&okta_app[..], &[("ESCUREL_AUTH_OKTA_API_TOKEN", Some("t"))]].concat(),
                    "ESCUREL_AUTH_OKTA_API_TOKEN is set but ESCUREL_AUTH_OKTA_AUTH is `oauth`",
                ),
                (
                    "an API token with a service app's key",
                    [&okta[..], &[("ESCUREL_AUTH_OKTA_CLIENT_ID", Some("0oa"))]].concat(),
                    "ESCUREL_AUTH_OKTA_CLIENT_ID is set but ESCUREL_AUTH_OKTA_AUTH is `ssws`",
                ),
            ];
            for (what, changes, want) in rows {
                let err = build(&with(GRAPH, &changes))
                    .err()
                    .unwrap_or_else(|| panic!("{what}: started"));
                assert!(err.to_string().contains(want), "{what}: {err}");
            }
        }

        #[test]
        fn each_provider_maps_its_keys_to_the_config_it_runs_with() {
            let graph = build(&with(
                GRAPH,
                &[("ESCUREL_AUTH_GRAPH_INCLUDE_M365_GROUPS", Some("true"))],
            ))
            .unwrap();
            let mint = graph.bridge_mint.expect("minting configured");
            assert_eq!(mint.principal_template, "user:{aadObjectId}");
            let [DirectoryConfig::Graph(g)] = mint.directories.as_slice() else {
                panic!("{:?}", mint.directories);
            };
            assert_eq!(g.tenant_id, "tenant-guid");
            assert_eq!(
                g.token_url,
                "https://login.microsoftonline.com/tenant-guid/oauth2/v2.0/token"
            );
            assert_eq!(g.base_url, "https://graph.microsoft.com");
            assert_eq!(g.rule.prefix.as_deref(), Some("escurel-"));
            assert!(g.include_m365_groups);

            let dir = tempfile::tempdir().unwrap();
            let sa = sa_key(dir.path());
            let google = build(&with(
                GRAPH,
                &[
                    ("ESCUREL_AUTH_GROUP_DIRECTORIES", Some("google,okta")),
                    ("ESCUREL_AUTH_GRAPH_TENANT_ID", None),
                    ("ESCUREL_AUTH_GRAPH_CLIENT_ID", None),
                    ("ESCUREL_AUTH_GRAPH_CLIENT_SECRET", None),
                    ("ESCUREL_AUTH_GRAPH_GROUP_PREFIX", None),
                    ("ESCUREL_AUTH_GOOGLE_SA_KEY_FILE", Some(sa.as_str())),
                    ("ESCUREL_AUTH_GOOGLE_SUBJECT", Some("admin@acme.example")),
                    ("ESCUREL_AUTH_GOOGLE_GROUP_PREFIX", Some("escurel-")),
                    ("ESCUREL_AUTH_GOOGLE_GROUP_NAME", Some("email_local")),
                    (
                        "ESCUREL_AUTH_GOOGLE_GROUP_DOMAIN",
                        Some("Acme.Example, acme.test"),
                    ),
                    ("ESCUREL_AUTH_OKTA_BASE_URL", Some("https://o.okta.com")),
                    ("ESCUREL_AUTH_OKTA_API_TOKEN", Some("ssws")),
                    ("ESCUREL_AUTH_OKTA_USER_KEY", Some("upn")),
                    ("ESCUREL_AUTH_OKTA_GROUP_PREFIX", Some("escurel-")),
                ],
            ))
            .unwrap()
            .bridge_mint
            .unwrap();
            let [DirectoryConfig::Google(g), DirectoryConfig::Okta(o)] =
                google.directories.as_slice()
            else {
                panic!("{:?}", google.directories);
            };
            assert_eq!(g.client_email, "sa@p.iam.gserviceaccount.com");
            assert_eq!(g.subject.as_deref(), Some("admin@acme.example"));
            assert_eq!(g.token_url, google::DEFAULT_TOKEN_URL);
            assert_eq!(g.group_name, google::GroupName::EmailLocal);
            assert_eq!(g.group_domains, ["acme.example", "acme.test"]);
            assert_eq!(o.base_url, "https://o.okta.com");
            assert!(matches!(&o.auth, okta::OktaAuth::ApiToken(t) if t == "ssws"));
            assert_eq!(o.user_key, okta::UserKey::Upn);
            assert!(!o.include_app_groups);

            let app_key = okta_app_key(dir.path());
            let app = build(&with(
                GRAPH,
                &[
                    ("ESCUREL_AUTH_GROUP_DIRECTORIES", Some("graph,okta")),
                    ("ESCUREL_AUTH_OKTA_BASE_URL", Some("https://o.okta.com/")),
                    ("ESCUREL_AUTH_OKTA_AUTH", Some("oauth")),
                    ("ESCUREL_AUTH_OKTA_CLIENT_ID", Some("0oa-app")),
                    ("ESCUREL_AUTH_OKTA_PRIVATE_KEY_FILE", Some(app_key.as_str())),
                    ("ESCUREL_AUTH_OKTA_KEY_ID", Some("kid-1")),
                    ("ESCUREL_AUTH_OKTA_GROUP_PREFIX", Some("escurel-")),
                ],
            ))
            .unwrap()
            .bridge_mint
            .unwrap();
            let [_, DirectoryConfig::Okta(o)] = app.directories.as_slice() else {
                panic!("{:?}", app.directories);
            };
            let okta::OktaAuth::ServiceApp {
                client_id,
                key_id,
                token_url,
                ..
            } = &o.auth
            else {
                panic!("{o:?}");
            };
            assert_eq!(client_id, "0oa-app");
            assert_eq!(key_id.as_deref(), Some("kid-1"));
            assert_eq!(token_url, "https://o.okta.com/oauth2/v1/token");
            assert!(
                !format!("{o:?}").contains("PRIVATE KEY"),
                "the key never prints"
            );

            // No directory at all is a 1:1-only gateway (crew U-F7), not a refusal.
            let bare = build(&with(
                GRAPH,
                &[
                    ("ESCUREL_AUTH_GROUP_DIRECTORIES", None),
                    ("ESCUREL_AUTH_GRAPH_TENANT_ID", None),
                    ("ESCUREL_AUTH_GRAPH_CLIENT_ID", None),
                    ("ESCUREL_AUTH_GRAPH_CLIENT_SECRET", None),
                    ("ESCUREL_AUTH_GRAPH_GROUP_PREFIX", None),
                ],
            ))
            .unwrap();
            assert!(bare.bridge_mint.unwrap().directories.is_empty());
        }
    }
}

#[cfg(test)]
mod identities_config_tests {
    use super::*;
    use std::collections::HashMap;

    const ISS: &str = "https://idp.example/realms/main";
    const OTHER: &str = "https://other.example";

    fn cfg_from(pairs: &[(&str, &str)]) -> Result<EscurelConfig, ConfigError> {
        let mut map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        map.insert("ESCUREL_AUTH_OIDC_ISSUER".into(), ISS.into());
        EscurelConfig::from_source(&move |k: &str| map.get(k).cloned())
    }

    #[test]
    fn the_identities_claim_may_not_name_a_claim_read_for_something_else() {
        for name in ["sub", "roles", "same_person", "tenant"] {
            match cfg_from(&[("ESCUREL_AUTH_IDENTITIES_CLAIM", name)]) {
                Err(ConfigError::Identities(why)) => assert!(why.contains(name), "{why}"),
                other => panic!("{name}: {other:?}"),
            }
        }
        assert!(cfg_from(&[("ESCUREL_AUTH_IDENTITIES_CLAIM", "store_ids")]).is_ok());
    }

    #[test]
    fn only_trusted_additional_issuers_may_be_listed_for_identities() {
        match cfg_from(&[("ESCUREL_AUTH_IDENTITIES_ISSUERS", OTHER)]) {
            Err(ConfigError::Identities(why)) => assert!(why.contains(OTHER), "{why}"),
            other => panic!("{other:?}"),
        }
        let cfg = cfg_from(&[
            ("ESCUREL_AUTH_OIDC_ISSUER_2", OTHER),
            ("ESCUREL_AUTH_IDENTITIES_ISSUERS", OTHER),
        ])
        .unwrap();
        assert_eq!(cfg.auth.unwrap().identities_issuers, [OTHER]);
    }
}

#[cfg(test)]
mod mirror_config_tests {
    use super::*;
    use std::collections::HashMap;

    fn cfg_from(pairs: &[(&str, &str)]) -> Result<EscurelConfig, ConfigError> {
        let map: HashMap<String, String> = pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        EscurelConfig::from_source(&move |k: &str| map.get(k).cloned())
    }

    const FAKE: [(&str, &str); 4] = [
        ("ESCUREL_MIRROR_REMOTE", "fake"),
        ("ESCUREL_MIRROR_KINDS", "customer, meeting"),
        ("ESCUREL_MIRROR_FAKE_DIR", "/srv/fake-remote"),
        ("ESCUREL_AUTH_OIDC_ISSUER", "https://issuer.example"),
    ];

    fn with(extra: &[(&'static str, &'static str)]) -> Vec<(&'static str, &'static str)> {
        FAKE.iter().chain(extra.iter()).copied().collect()
    }

    #[test]
    fn no_mirror_settings_mirror_nothing() {
        assert!(cfg_from(&[]).unwrap().mirror.is_none());
        assert!(
            cfg_from(&[("ESCUREL_MIRROR_REMOTE", "none")])
                .unwrap()
                .mirror
                .is_none()
        );
    }

    #[test]
    fn the_fake_remote_reads_its_kinds_directory_and_hold() {
        let cfg = cfg_from(&with(&[("ESCUREL_MIRROR_FAKE_HOLD", "after-reserve")])).unwrap();
        let m = cfg.mirror.expect("mirror configured");
        assert_eq!(m.kinds, ["customer", "meeting"]);
        match m.remote {
            MirrorRemote::Fake { dir, hold } => {
                assert_eq!(dir, PathBuf::from("/srv/fake-remote"));
                assert_eq!(hold.as_deref(), Some("after-reserve"));
            }
            other => panic!("expected the fake, got {other:?}"),
        }
    }

    const DRIVE: [(&str, &str); 6] = [
        ("ESCUREL_MIRROR_REMOTE", "drive"),
        ("ESCUREL_MIRROR_KINDS", "agent"),
        ("ESCUREL_MIRROR_DRIVE_ID", "drive-1"),
        ("ESCUREL_MIRROR_DRIVE_KEY_FILE", "/run/secrets/drive.json"),
        ("ESCUREL_MIRROR_IDENTITY_NAMESPACE", "drive"),
        ("ESCUREL_AUTH_OIDC_ISSUER", "https://issuer.example"),
    ];

    #[test]
    fn the_drive_remote_reads_its_target_and_key_file() {
        let m = cfg_from(&DRIVE).unwrap().mirror.expect("mirror configured");
        match m.remote {
            MirrorRemote::Drive {
                drive_id,
                folder_id,
                key_file,
                api_base,
            } => {
                assert_eq!(drive_id, "drive-1");
                assert_eq!(folder_id, "drive-1", "the drive's root by default");
                assert_eq!(key_file, PathBuf::from("/run/secrets/drive.json"));
                assert_eq!(api_base, None);
            }
            other => panic!("expected the drive, got {other:?}"),
        }
        let with_folder: Vec<(&str, &str)> = DRIVE
            .iter()
            .copied()
            .chain([("ESCUREL_MIRROR_DRIVE_FOLDER_ID", "folder-9")])
            .collect();
        let m = cfg_from(&with_folder).unwrap().mirror.unwrap();
        assert!(
            matches!(m.remote, MirrorRemote::Drive { folder_id, .. } if folder_id == "folder-9")
        );
    }

    /// A service account key file with a fresh RSA key.
    #[cfg(feature = "drive-store")]
    fn key_file(dir: &std::path::Path) -> PathBuf {
        use rsa::pkcs8::EncodePrivateKey;
        let key = rsa::RsaPrivateKey::new(&mut rand::thread_rng(), 2048).unwrap();
        let pem = key.to_pkcs8_pem(rsa::pkcs8::LineEnding::LF).unwrap();
        let path = dir.join("key.json");
        let json = serde_json::json!({
            "client_email": "Mirror@Service.Example",
            "private_key": pem.as_str(),
        });
        std::fs::write(&path, json.to_string()).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
        }
        path
    }

    #[cfg(feature = "drive-store")]
    #[test]
    fn the_drive_mirror_opens_with_the_service_account_as_service_editor() {
        let dir = tempfile::tempdir().unwrap();
        let key = key_file(dir.path());
        let mut m = cfg_from(&DRIVE).unwrap().mirror.unwrap();
        m.remote = MirrorRemote::Drive {
            drive_id: "drive-1".to_owned(),
            folder_id: "drive-1".to_owned(),
            key_file: key,
            api_base: None,
        };
        let mirror = build_mirror(&m, &dir.path().join("t"), "t").unwrap();
        assert_eq!(mirror.remote().backend(), "drive");
        m.service_editor = Some("drive:someone@else.example".to_owned());
        let refused = build_mirror(&m, &dir.path().join("t2"), "t2");
        assert!(
            matches!(
                refused,
                Err(ConfigError::InvalidValue {
                    var: "ESCUREL_MIRROR_REMOTE",
                    ..
                })
            ),
            "{:?}",
            refused.as_ref().err()
        );
        m.service_editor = Some("DRIVE:mirror@service.example".to_owned());
        build_mirror(&m, &dir.path().join("t3"), "t3").unwrap();
    }

    #[cfg(not(feature = "drive-store"))]
    #[test]
    fn without_the_drive_feature_the_drive_mirror_is_refused_at_start() {
        let dir = tempfile::tempdir().unwrap();
        let m = cfg_from(&DRIVE).unwrap().mirror.unwrap();
        let refused = build_mirror(&m, dir.path(), "t");
        assert!(
            matches!(
                refused,
                Err(ConfigError::InvalidValue {
                    var: "ESCUREL_MIRROR_REMOTE",
                    ..
                })
            ),
            "{:?}",
            refused.as_ref().err()
        );
    }

    #[test]
    fn the_drive_remote_needs_its_drive_key_file_and_namespace() {
        for (var, missing) in [
            ("ESCUREL_MIRROR_DRIVE_ID", "ESCUREL_MIRROR_DRIVE_ID"),
            (
                "ESCUREL_MIRROR_DRIVE_KEY_FILE",
                "ESCUREL_MIRROR_DRIVE_KEY_FILE",
            ),
            (
                "ESCUREL_MIRROR_IDENTITY_NAMESPACE",
                "ESCUREL_MIRROR_IDENTITY_NAMESPACE",
            ),
        ] {
            let pairs: Vec<(&str, &str)> =
                DRIVE.iter().copied().filter(|(k, _)| *k != var).collect();
            assert_eq!(refused_var(&pairs), missing);
        }
    }

    const GRAPH: [(&str, &str); 10] = [
        ("ESCUREL_MIRROR_REMOTE", "graph"),
        ("ESCUREL_MIRROR_KINDS", "customer"),
        ("ESCUREL_AUTH_OIDC_ISSUER", "https://issuer.example"),
        ("ESCUREL_MIRROR_IDENTITY_NAMESPACE", "store"),
        (
            "ESCUREL_MIRROR_GRAPH_TENANT_ID",
            "0a1b2c3d-0000-4000-8000-00000000000a",
        ),
        ("ESCUREL_MIRROR_GRAPH_CLIENT_ID", "client"),
        ("ESCUREL_MIRROR_GRAPH_DRIVE_ID", "b!drive"),
        ("ESCUREL_MIRROR_GRAPH_FOLDER", "/escurel/{tenant}/"),
        ("ESCUREL_MIRROR_GRAPH_CERT_FILE", "/run/secrets/graph.pem"),
        ("ESCUREL_MIRROR_GRAPH_KEY_FILE", "/run/secrets/graph.pem"),
    ];

    fn graph_with(extra: &[(&'static str, &'static str)]) -> Vec<(&'static str, &'static str)> {
        let mut out: Vec<_> = GRAPH
            .iter()
            .filter(|(k, _)| !extra.iter().any(|(e, _)| e == k))
            .copied()
            .collect();
        out.extend(extra.iter().filter(|(_, v)| !v.is_empty()).copied());
        out
    }

    #[cfg(feature = "graph-store")]
    #[test]
    fn the_graph_remote_reads_its_settings() {
        let m = cfg_from(&graph_with(&[(
            "ESCUREL_MIRROR_GRAPH_URL",
            "http://127.0.0.1:9/v1.0/",
        )]))
        .unwrap()
        .mirror
        .expect("mirror configured");
        match m.remote {
            MirrorRemote::Graph(g) => {
                assert_eq!(g.tenant_id, "0a1b2c3d-0000-4000-8000-00000000000a");
                assert_eq!(g.folder, "escurel/{tenant}");
                assert_eq!(g.private_key_file, PathBuf::from("/run/secrets/graph.pem"));
                assert_eq!(g.graph_url.as_deref(), Some("http://127.0.0.1:9/v1.0"));
                assert_eq!(g.login_url, None);
            }
            other => panic!("expected graph, got {other:?}"),
        }
    }

    /// The configured client reaches the drive, folder and sign-in it was
    /// given: a page written through the mirror lands in the tenant's folder.
    #[cfg(feature = "graph-store")]
    #[tokio::test]
    async fn the_graph_mirror_writes_into_the_configured_folder() {
        use escurel_storage::remote::graph::mock::{self, MockGraph};
        let graph = MockGraph::start().await;
        let dir = tempfile::tempdir().unwrap();
        let client = graph.config(dir.path());
        let cfg = MirrorConfig {
            mode: MirrorMode::FourEyes,
            remote: MirrorRemote::Graph(GraphRemote {
                tenant_id: mock::TENANT_ID.to_owned(),
                client_id: mock::CLIENT_ID.to_owned(),
                drive_id: mock::DRIVE_ID.to_owned(),
                folder: "escurel/{tenant}".to_owned(),
                certificate_file: client.credentials.certificate_file.clone(),
                private_key_file: client.credentials.private_key_file.clone(),
                client_secret_file: None,
                graph_url: Some(client.graph_url.clone()),
                login_url: Some(client.login_url.clone()),
            }),
            kinds: vec!["customer".to_owned()],
            original_kinds: Vec::new(),
            max_file_bytes: escurel_mirror::DEFAULT_MAX_REMOTE_BYTES,
            service_editor: None,
            identity_namespace: Some(mock::NAMESPACE.to_owned()),
            identity_case_sensitive: Vec::new(),
            instance_file: None,
            sync_every: None,
            settle: std::time::Duration::ZERO,
            directory: None,
        };
        let mirror = build_mirror(&cfg, &dir.path().join("tenant"), "acme").unwrap();
        assert_eq!(mirror.remote().backend(), "graph");
        let key = escurel_storage::Key::new("acme", "customer/acme.md").unwrap();
        let meta = mirror
            .remote()
            .create(&key, bytes::Bytes::from_static(b"# Acme\n"))
            .await
            .unwrap();
        assert_eq!(meta.editor, None);
        assert_eq!(graph.paths(), ["escurel/acme/customer/acme.md"]);
    }

    #[cfg(feature = "graph-store")]
    #[test]
    fn the_graph_remote_signs_in_with_a_certificate_or_a_client_secret_never_both() {
        let secret_only = graph_with(&[
            ("ESCUREL_MIRROR_GRAPH_CERT_FILE", ""),
            ("ESCUREL_MIRROR_GRAPH_KEY_FILE", ""),
            (
                "ESCUREL_MIRROR_GRAPH_CLIENT_SECRET_FILE",
                "/run/secrets/graph-secret",
            ),
        ]);
        match cfg_from(&secret_only).unwrap().mirror.unwrap().remote {
            MirrorRemote::Graph(g) => {
                assert_eq!(
                    g.client_secret_file,
                    Some(PathBuf::from("/run/secrets/graph-secret"))
                );
                assert!(g.certificate_file.as_os_str().is_empty());
            }
            other => panic!("expected graph, got {other:?}"),
        }
        let both = graph_with(&[(
            "ESCUREL_MIRROR_GRAPH_CLIENT_SECRET_FILE",
            "/run/secrets/graph-secret",
        )]);
        assert_eq!(refused_var(&both), "ESCUREL_MIRROR_GRAPH_CERT_FILE");
    }

    #[cfg(not(feature = "graph-store"))]
    #[test]
    fn the_graph_remote_is_refused_by_a_build_without_it() {
        assert_eq!(refused_var(&graph_with(&[])), "ESCUREL_MIRROR_REMOTE");
    }

    #[test]
    fn the_graph_remote_refuses_missing_or_malformed_settings() {
        for var in [
            "ESCUREL_MIRROR_GRAPH_TENANT_ID",
            "ESCUREL_MIRROR_GRAPH_CLIENT_ID",
            "ESCUREL_MIRROR_GRAPH_DRIVE_ID",
            "ESCUREL_MIRROR_GRAPH_FOLDER",
            "ESCUREL_MIRROR_GRAPH_CERT_FILE",
            "ESCUREL_MIRROR_GRAPH_KEY_FILE",
        ] {
            assert_eq!(refused_var(&graph_with(&[(var, "")])), var);
        }
        assert_eq!(
            refused_var(&graph_with(&[(
                "ESCUREL_MIRROR_GRAPH_TENANT_ID",
                "contoso.example"
            )])),
            "ESCUREL_MIRROR_GRAPH_TENANT_ID"
        );
        assert_eq!(
            refused_var(&graph_with(&[("ESCUREL_MIRROR_GRAPH_FOLDER", "a/../b")])),
            "ESCUREL_MIRROR_GRAPH_FOLDER"
        );
        assert_eq!(
            refused_var(&graph_with(&[("ESCUREL_MIRROR_GRAPH_FOLDER", "/")])),
            "ESCUREL_MIRROR_GRAPH_FOLDER"
        );
    }

    #[cfg(feature = "graph-store")]
    #[test]
    fn the_graph_remote_needs_an_identity_namespace() {
        assert_eq!(
            refused_var(&graph_with(&[("ESCUREL_MIRROR_IDENTITY_NAMESPACE", "")])),
            "ESCUREL_MIRROR_IDENTITY_NAMESPACE"
        );
    }

    #[test]
    fn the_mirror_reads_its_identity_settings() {
        let cfg = cfg_from(&with(&[
            ("ESCUREL_MIRROR_IDENTITY_NAMESPACE", " Store "),
            ("ESCUREL_MIRROR_IDENTITY_CASE_SENSITIVE", "Perm, other"),
            ("ESCUREL_MIRROR_SERVICE_EDITOR", "store:gateway"),
            ("ESCUREL_MIRROR_FAKE_HOLD", "after-decide"),
        ]))
        .unwrap();
        let m = cfg.mirror.expect("mirror configured");
        assert_eq!(m.identity_namespace.as_deref(), Some("store"));
        assert_eq!(m.identity_case_sensitive, ["perm", "other"]);
        assert_eq!(m.service_editor.as_deref(), Some("store:gateway"));
        assert_eq!(
            refused_var(&with(&[("ESCUREL_MIRROR_IDENTITY_NAMESPACE", "st ore")])),
            "ESCUREL_MIRROR_IDENTITY_NAMESPACE"
        );
    }

    #[test]
    fn the_identity_directory_needs_both_settings_and_a_near_or_https_url() {
        let m = cfg_from(&FAKE).unwrap().mirror.unwrap();
        assert!(m.directory.is_none());
        let m = cfg_from(&with(&[
            (
                "ESCUREL_MIRROR_DIRECTORY_URL",
                "https://members.example/ask",
            ),
            (
                "ESCUREL_MIRROR_DIRECTORY_TOKEN_FILE",
                "/run/secrets/directory",
            ),
        ]))
        .unwrap()
        .mirror
        .unwrap();
        let d = m.directory.expect("a directory");
        assert_eq!(d.url, "https://members.example/ask");
        assert_eq!(d.token_file, PathBuf::from("/run/secrets/directory"));
        assert!(
            cfg_from(&with(&[
                ("ESCUREL_MIRROR_DIRECTORY_URL", "http://10.0.0.7:8080/ask"),
                ("ESCUREL_MIRROR_DIRECTORY_TOKEN_FILE", "/t"),
            ]))
            .is_ok()
        );
        assert_eq!(
            refused_var(&with(&[
                ("ESCUREL_MIRROR_DIRECTORY_URL", "http://members.example/ask"),
                ("ESCUREL_MIRROR_DIRECTORY_TOKEN_FILE", "/t"),
            ])),
            "ESCUREL_MIRROR_DIRECTORY_URL"
        );
        assert_eq!(
            refused_var(&with(&[(
                "ESCUREL_MIRROR_DIRECTORY_URL",
                "https://members.example/ask"
            )])),
            "ESCUREL_MIRROR_DIRECTORY_TOKEN_FILE"
        );
        assert_eq!(
            refused_var(&with(&[("ESCUREL_MIRROR_DIRECTORY_TOKEN_FILE", "/t")])),
            "ESCUREL_MIRROR_DIRECTORY_URL"
        );
    }

    fn refused_var(pairs: &[(&str, &str)]) -> &'static str {
        match cfg_from(pairs) {
            Err(ConfigError::InvalidValue { var, .. }) => var,
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[test]
    fn combinations_the_mirror_cannot_work_with_are_refused_at_start() {
        assert_eq!(
            refused_var(&with(&[
                ("ESCUREL_STORAGE_BACKEND", "s3"),
                ("ESCUREL_STORAGE_S3_BUCKET", "b"),
                ("ESCUREL_STORAGE_S3_ENDPOINT", "http://127.0.0.1:9000"),
                ("ESCUREL_STORAGE_S3_ACCESS_KEY_ID", "k"),
                ("ESCUREL_STORAGE_S3_SECRET_ACCESS_KEY", "s"),
            ])),
            "ESCUREL_MIRROR_REMOTE"
        );
        assert_eq!(
            refused_var(&with(&[("ESCUREL_REBUILD_INDEX_ON_BOOT", "always")])),
            "ESCUREL_MIRROR_REMOTE"
        );
        assert_eq!(
            refused_var(&[
                ("ESCUREL_MIRROR_REMOTE", "fake"),
                ("ESCUREL_AUTH_OIDC_ISSUER", "https://issuer.example"),
            ]),
            "ESCUREL_MIRROR_KINDS"
        );
        assert_eq!(
            refused_var(&[
                ("ESCUREL_MIRROR_REMOTE", "fake"),
                ("ESCUREL_MIRROR_KINDS", "customer"),
                ("ESCUREL_AUTH_OIDC_ISSUER", "https://issuer.example"),
            ]),
            "ESCUREL_MIRROR_FAKE_DIR"
        );
        assert_eq!(
            refused_var(&with(&[("ESCUREL_MIRROR_FAKE_HOLD", "somewhere")])),
            "ESCUREL_MIRROR_FAKE_HOLD"
        );
        assert_eq!(
            refused_var(&[
                ("ESCUREL_MIRROR_REMOTE", "elsewhere"),
                ("ESCUREL_MIRROR_KINDS", "customer"),
                ("ESCUREL_AUTH_OIDC_ISSUER", "https://issuer.example"),
            ]),
            "ESCUREL_MIRROR_REMOTE"
        );
    }

    /// The reason a configuration is refused for, when it is.
    fn refusal(pairs: &[(&str, &str)]) -> String {
        match cfg_from(pairs) {
            Err(ConfigError::InvalidValue { var, reason, .. }) => format!("{var}: {reason}"),
            other => panic!("expected a refusal, got {other:?}"),
        }
    }

    #[test]
    fn original_kinds_are_empty_by_default_and_read_like_the_kinds() {
        let m = cfg_from(&FAKE).unwrap().mirror.unwrap();
        assert!(m.original_kinds.is_empty());
        let m = cfg_from(&with(&[(
            "ESCUREL_MIRROR_ORIGINAL_KINDS",
            " contract, ,offer ",
        )]))
        .unwrap()
        .mirror
        .unwrap();
        assert_eq!(m.original_kinds, ["contract", "offer"]);
        for bad in ["a/b", "x@y", "two words", "contract,customer"] {
            assert_eq!(
                refused_var(&with(&[("ESCUREL_MIRROR_ORIGINAL_KINDS", bad)])),
                "ESCUREL_MIRROR_ORIGINAL_KINDS",
                "{bad}"
            );
        }
        let m = cfg_from(&with(&[("ESCUREL_MIRROR_FAKE_HOLD", "original-recorded")]))
            .unwrap()
            .mirror
            .unwrap();
        assert!(
            matches!(m.remote, MirrorRemote::Fake { hold: Some(ref h), .. } if h == "original-recorded")
        );
    }

    #[test]
    fn the_size_limit_of_remote_files_defaults_and_is_read() {
        let m = cfg_from(&FAKE).unwrap().mirror.unwrap();
        assert_eq!(m.max_file_bytes, escurel_mirror::DEFAULT_MAX_REMOTE_BYTES);
        let m = cfg_from(&with(&[("ESCUREL_MIRROR_MAX_FILE_BYTES", "1048576")]))
            .unwrap()
            .mirror
            .unwrap();
        assert_eq!(m.max_file_bytes, 1_048_576);
        for bad in ["0", "big", "-1"] {
            assert_eq!(
                refused_var(&with(&[("ESCUREL_MIRROR_MAX_FILE_BYTES", bad)])),
                "ESCUREL_MIRROR_MAX_FILE_BYTES"
            );
        }
    }

    #[test]
    fn a_mirror_without_a_token_verifier_is_refused_at_start() {
        let pairs: Vec<_> = FAKE
            .iter()
            .filter(|(k, _)| *k != "ESCUREL_AUTH_OIDC_ISSUER")
            .copied()
            .collect();
        let why = refusal(&pairs);
        assert!(
            why.starts_with("ESCUREL_MIRROR_REMOTE") && why.contains("token verifier"),
            "{why}"
        );
        // An empty issuer is no issuer.
        let why = refusal(
            &pairs
                .iter()
                .copied()
                .chain([("ESCUREL_AUTH_OIDC_ISSUER", "")])
                .collect::<Vec<_>>(),
        );
        assert!(why.contains("token verifier"), "{why}");
    }

    #[test]
    fn a_mirror_without_an_enforced_write_acl_is_refused_at_start() {
        for mode in ["off", "log"] {
            let why = refusal(&with(&[("ESCUREL_WRITE_ACL", mode)]));
            assert!(
                why.starts_with("ESCUREL_MIRROR_REMOTE") && why.contains("ESCUREL_WRITE_ACL"),
                "{mode}: {why}"
            );
        }
        // Unset or `enforce` (or a typo, which enforces) is accepted.
        assert!(cfg_from(&FAKE).unwrap().mirror.is_some());
        assert!(
            cfg_from(&with(&[("ESCUREL_WRITE_ACL", "enforce")]))
                .unwrap()
                .mirror
                .is_some()
        );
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

    #[cfg(unix)]
    #[test]
    fn local_signing_key_directory_is_closed_to_others() {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = |p: &std::path::Path| std::fs::metadata(p).unwrap().permissions().mode();
        let set = |p: &std::path::Path, m| {
            std::fs::set_permissions(p, std::fs::Permissions::from_mode(m)).unwrap();
        };
        let dir = tempfile::TempDir::new().unwrap();
        set(dir.path(), 0o775);
        load_or_generate_local_signing_key(&dir.path().join("signing.key")).unwrap();
        assert_eq!(mode(dir.path()) & 0o777, 0o700);
        // Nothing but the key is left behind.
        assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 1);

        // A shared directory like /tmp is refused, not changed.
        let shared = tempfile::TempDir::new().unwrap();
        set(shared.path(), 0o1777);
        assert!(load_or_generate_local_signing_key(&shared.path().join("signing.key")).is_err());
        assert_eq!(mode(shared.path()) & 0o7777, 0o1777);
    }

    #[test]
    fn local_signing_key_is_0600_persists_and_rejects_symlink() {
        let dir = tempfile::TempDir::new().unwrap();
        let key_path = dir.path().join("signing.key");
        let pem1 = load_or_generate_local_signing_key(&key_path).unwrap();
        assert!(pem1.contains("BEGIN RSA PRIVATE KEY"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&key_path).unwrap().permissions().mode() & 0o777;
            assert_eq!(mode, 0o600, "signing.key must be 0600, got {mode:04o}");
        }
        let pem2 = load_or_generate_local_signing_key(&key_path).unwrap();
        assert_eq!(pem1, pem2, "existing signing.key must be reused");

        #[cfg(unix)]
        {
            let link = dir.path().join("signing-link.key");
            std::os::unix::fs::symlink(&key_path, &link).unwrap();
            assert!(
                load_or_generate_local_signing_key(&link).is_err(),
                "symlink signing key must be rejected"
            );
        }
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
