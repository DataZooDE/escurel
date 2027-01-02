//! axum HTTP gateway. The `AppState` (indexer + verifier + quota)
//! backs the MCP-over-HTTP dispatcher on `POST /mcp` and the
//! WebSocket live-session channel on `GET /ws`.

use std::future::Future;
use std::net::SocketAddr;
use std::pin::Pin;
use std::sync::Arc;

use axum::Router;
use axum::extract::{DefaultBodyLimit, State};
use axum::http::StatusCode;
use axum::response::IntoResponse;
use axum::routing::{get, post};
use escurel_admin::TenantStore;
use escurel_auth::OidcVerifier;
use escurel_crdt::CrdtBackend;
use escurel_embed::{Embedder, ReloadableEmbedder};
use escurel_index::IndexerHandle;
use escurel_index::snapshot::LakeConfig;
use escurel_obs::{Metrics, TelemetryConfig, init_telemetry};
use escurel_quota::QuotaManager;
use serde_json::json;
use thiserror::Error;
use tokio::net::TcpListener;
use tokio::sync::oneshot;
use tokio::task::JoinHandle;
use tower_http::cors::CorsLayer;
use tower_http::services::{ServeDir, ServeFile};
use tower_http::trace::TraceLayer;

use crate::health::{ReadinessProbe, ReadinessReport};
use crate::mcp::mcp;
use crate::session::{DEFAULT_IDLE_TTL, SessionManager};
use crate::ws::ws_upgrade;

/// Async factory that rebuilds the real embedder from the same
/// config the binary booted with. The `embedding_reload` admin RPC
/// calls it on demand: on `Ok((embedder, revision))` the freshly-
/// built embedder is swapped into the live [`ReloadableEmbedder`]
/// seam and `revision` is returned to the caller; on `Err` the RPC
/// returns `Status::internal` and the server stays degraded.
///
/// The factory owns (captures) the embedding config — the handler
/// never sees the original [`EscurelConfig`](crate::EscurelConfig),
/// keeping the handler thin and the config out of `AppState`. The
/// `revision` is the model id / path (or any short label the binary
/// chooses) so the admin response names *which* model is now live
/// without the `Embedder` trait having to carry a revision method.
pub type EmbedderFactory = Arc<
    dyn Fn() -> Pin<Box<dyn Future<Output = Result<(Arc<dyn Embedder>, String), String>> + Send>>
        + Send
        + Sync,
>;

/// Enforcement mode for the deterministic per-instance WRITE ACL
/// (`ESCUREL_WRITE_ACL`). Symmetric to the read ACL: a caller may mutate
/// an instance only if it owns it (token `sub` == resolved owner) or is
/// admin; public/no-owner instances are admin-write-only. The mode lets
/// the gate be switched off (`Off`, explicit opt-out) or observed (`Log`) before enforcing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WriteAclMode {
    /// No write-ACL check (legacy behaviour; an explicit opt-out).
    Off,
    /// Run the check; on a denial log a warning but ALLOW the write.
    Log,
    /// Run the check; on a denial REJECT the write. The default.
    #[default]
    Enforce,
}

impl WriteAclMode {
    /// The mode that governs writing `content` at `page_id`: an admin-only
    /// system skill's page (an agent profile, #823) is authority over what a
    /// run may do, so it is always enforced. `off` and `log` relax the
    /// ordinary ACL for a rollout; they must not open agents to members.
    #[must_use]
    pub fn for_page(self, page_id: &str, content: &str) -> Self {
        if escurel_index::system_skills::is_admin_only_write(page_id, content) {
            Self::Enforce
        } else {
            self
        }
    }

    /// Parse `ESCUREL_WRITE_ACL` (`off` | `log` | `enforce`); unset or
    /// unknown → [`WriteAclMode::Enforce`] (fail closed: a typo must not switch the gate off).
    #[must_use]
    pub fn from_env() -> Self {
        Self::parse(&std::env::var("ESCUREL_WRITE_ACL").unwrap_or_default())
    }

    /// One mode from its textual form (case/space-insensitive).
    #[must_use]
    pub fn parse(raw: &str) -> Self {
        match raw.trim().to_ascii_lowercase().as_str() {
            "off" => Self::Off,
            "log" => Self::Log,
            _ => Self::Enforce,
        }
    }
}

/// Enforcement mode for the per-event ACL on the event-bus surface
/// (`ESCUREL_EVENT_ACL`) — `capture_event` / `list_inbox` / `list_events`
/// / `assign_event`.
///
/// Its own knob rather than a fold into [`WriteAclMode`], because the two
/// have different blast radii and a deployment that has already turned the
/// write ACL on must not silently acquire this one on an upgrade. The
/// inbox is a *work queue*: a drain loop running under a non-admin agent
/// token legitimately reads events it did not capture, and folding this
/// into an already-enabled flag would blind that loop with no warning.
/// Off → Log → Enforce lets an operator find those callers first.
///
/// `capture_event` stamps the capturing subject (`provenance.captured_by`)
/// in EVERY mode, including `Off` — the stamp is what makes a later switch
/// to `Enforce` meaningful, and it is additive data, not a decision.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum EventAclMode {
    /// No per-event check (legacy open event bus; safe rollout default).
    #[default]
    Off,
    /// Run the check; on a denial log a warning but SHOW the event.
    Log,
    /// Run the check; on a denial HIDE the event (and refuse a claim of
    /// it as *not found*).
    Enforce,
}

impl EventAclMode {
    /// Parse `ESCUREL_EVENT_ACL` (`off` | `log` | `enforce`); unknown or
    /// unset → [`EventAclMode::Off`].
    #[must_use]
    pub fn from_env() -> Self {
        match std::env::var("ESCUREL_EVENT_ACL")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "enforce" => Self::Enforce,
            "log" => Self::Log,
            _ => Self::Off,
        }
    }
}

/// What the gateway records of a run's tool calls beyond sizes and timing
/// (`ESCUREL_TOOLCALL_DETAIL`).
///
/// `summary` (the default) stores a BOUNDED, REDACTED summary of each call's
/// arguments and result with the call row, so a run's trace can answer "what
/// did the agent ask, and what did it get back". `off` stores nothing but the
/// sizes, as before. The summary is only ever readable by someone who may read
/// the run (`get_run_tool_calls` already gates on that).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ToolcallDetailMode {
    /// Record a bounded, redacted args/result summary per call.
    #[default]
    Summary,
    /// Record sizes and timing only.
    Off,
}

impl ToolcallDetailMode {
    /// Parse `ESCUREL_TOOLCALL_DETAIL` (`summary` | `off`). Unset → `summary`;
    /// an unrecognised value → `off`, because the safe reading of a value the
    /// operator meant as a restriction is to record less, never more.
    #[must_use]
    pub fn from_env() -> Self {
        match std::env::var("ESCUREL_TOOLCALL_DETAIL") {
            Err(_) => Self::Summary,
            Ok(v) => match v.trim().to_ascii_lowercase().as_str() {
                "" | "summary" => Self::Summary,
                _ => Self::Off,
            },
        }
    }
}

/// Enforcement mode for the skill-page `autonomy:` lint
/// (`ESCUREL_AUTONOMY_LINT`).
///
/// `validate` ALWAYS reports an unrecognised `autonomy:` value — that surface
/// is advisory and reporting a real mistake there costs a tenant nothing. This
/// mode governs only whether `update_page` REFUSES such a write.
///
/// It is gated because refusing is a **breaking change for an existing
/// tenant**: `autonomy:` has been unvalidated free-form frontmatter, so a page
/// already carrying junk in that field would suddenly become unwritable — and
/// not only on an edit to the field, but on any edit to the page at all.
/// Off → Log → Enforce lets an operator find those pages before the refusal
/// starts, the same rollout [`WriteAclMode`] gets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AutonomyLintMode {
    /// `validate` reports; `update_page` writes anyway (legacy behaviour,
    /// and the safe rollout default).
    #[default]
    Off,
    /// Log a warning on an unrecognised value but ALLOW the write.
    Log,
    /// REJECT the write with the `frontmatter_autonomy_unknown` issue.
    Enforce,
}

impl AutonomyLintMode {
    /// Parse `ESCUREL_AUTONOMY_LINT` (`off` | `log` | `enforce`); unknown or
    /// unset → [`AutonomyLintMode::Off`].
    #[must_use]
    pub fn from_env() -> Self {
        match std::env::var("ESCUREL_AUTONOMY_LINT")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "enforce" => Self::Enforce,
            "log" => Self::Log,
            _ => Self::Off,
        }
    }
}

/// Gateway configuration. Built by the operator (or the test
/// harness) and consumed by [`serve`].
/// The request-body limit of `/mcp` and `/ingest/upload` unless configured: 16 MiB, so a base64
/// source file of about 12 MiB fits (axum's own default is 2 MiB). The per-tenant blob quota
/// still bounds the decoded bytes.
pub const DEFAULT_MAX_BODY_BYTES: usize = 16 * 1024 * 1024;

#[derive(Clone)]
pub struct ServerConfig {
    /// Per-instance write-ACL enforcement mode (`ESCUREL_WRITE_ACL`).
    pub write_acl: WriteAclMode,
    /// Who may write a skill page and promote a draft of one (`ESCUREL_SKILL_ADMIN_GROUPS`):
    /// `escurel:admin` only by default. Part of the write ACL, so `write_acl` `off`/`log` relax it.
    pub skill_write_policy: escurel_index::SkillWritePolicy,
    /// Per-event ACL enforcement mode for the event bus
    /// (`ESCUREL_EVENT_ACL`).
    pub event_acl: EventAclMode,
    /// Service roles and the tools each may call (`ESCUREL_AUTH_ROLE_TOOLS`). Empty = no
    /// restricted role. See `docs/design/service-role-gate.md`.
    pub role_tools: crate::role_gate::RoleTools,
    /// The only `label_skill` a chat bridge's token may capture under
    /// (`ESCUREL_AUTH_BRIDGE_CHAT_SKILL`, default `chat`).
    pub bridge_chat_skill: String,
    /// What a run's recorded tool calls keep beyond sizes
    /// (`ESCUREL_TOOLCALL_DETAIL`).
    pub toolcall_detail: ToolcallDetailMode,
    /// Write-time enforcement mode for the `autonomy:` lint
    /// (`ESCUREL_AUTONOMY_LINT`).
    pub autonomy_lint: AutonomyLintMode,
    /// What outbound calls to registered remote endpoints may do (`ESCUREL_EGRESS_*`). Strict by
    /// default: https only, public addresses only, no redirects, capped and rate-limited.
    pub egress: crate::egress::EgressPolicy,
    /// HTTP listener — `0.0.0.0:8080` in production; tests pass
    /// `127.0.0.1:0` to let the OS pick a free port.
    pub listen: String,
    /// Returned as the body of `GET /version`. Comes from `VERSION`
    /// env var in production; tests usually pass a literal.
    pub version: String,
    /// Probe behind `/readyz`. Defaults to [`crate::health::AlwaysReady`].
    pub readiness: Arc<dyn ReadinessProbe>,
    /// The single tenant this instance serves (`ESCUREL_TENANT`). The
    /// auth gate refuses any validly-signed token whose `tenant` claim
    /// differs — the hard one-instance-one-tenant boundary. Derived
    /// from config (always present in production) so the boundary does
    /// not depend on an indexer being wired; `None` only in an
    /// unconfigured dev gateway, where the boundary is inert (it also
    /// runs without a verifier). When both this and `indexer` are set
    /// they name the same tenant.
    pub served_tenant: Option<String>,
    /// Per-tenant indexer behind the hot-swap seam
    /// ([`IndexerHandle`] — request paths capture the current
    /// `Arc<Indexer>` once at dispatch entry; a snapshot adoption can
    /// swap a fresh indexer in without a restart). Wrap a plain
    /// indexer with [`IndexerHandle::fixed`]. None disables the
    /// `/mcp` endpoint (useful for health-only deployments);
    /// `tools/call` returns a JSON-RPC `method not found` when
    /// absent.
    pub indexer: Option<IndexerHandle>,
    /// The remote store mirror of the served tenant's accepted pages
    /// (`ESCUREL_MIRROR_*`). `None` (the default) mirrors nothing and leaves
    /// every write path exactly as it was. When set, the indexer's lane store
    /// must be wrapped in [`escurel_storage::SequencedLaneStore`] with the
    /// mirror's scope, so that a mirrored page cannot be written past it.
    pub mirror: Option<Arc<escurel_mirror::Mirror>>,
    /// How often the mirror's sync job reads the remote store's change feed
    /// (`ESCUREL_MIRROR_SYNC_SECS`); `None`: no sync job (`store_sync` still
    /// runs one on request).
    pub mirror_sync: Option<std::time::Duration>,
    /// The identity directory asked before a store proposal nobody filed is
    /// accepted (`ESCUREL_MIRROR_DIRECTORY_*`); `None`: not asked.
    pub mirror_directory: Option<Arc<dyn crate::store_directory::MembershipDirectory>>,
    /// OIDC verifier. When `Some`, `/mcp` requires a valid
    /// `Authorization: Bearer <jwt>` header; `None` runs the
    /// gateway unauthenticated (dev / on-host use).
    pub verifier: Option<Arc<OidcVerifier>>,
    /// The gateway's own signing identity (workbench backend P2-6):
    /// `mint_agent_token` mints run-bound agent bearers with it. `None` =
    /// the tool refuses `unsupported`. Built from `ESCUREL_AUTH_SIGNING_*`.
    pub signer: Option<Arc<escurel_auth::Signer>>,
    /// `mint_user_token` (#830): the chat bridge's principal template and the
    /// group-directory lookup of an asker's groups. `None` = the tool refuses
    /// `unsupported`. Built from `ESCUREL_AUTH_BRIDGE_PRINCIPAL_TEMPLATE` and
    /// `ESCUREL_AUTH_GROUP_DIRECTORIES` (+ each provider's keys).
    pub bridge_mint: Option<crate::group_directory::BridgeMintConfig>,
    /// How often gateway-minted runs are swept for expiry (P2-6); `None` =
    /// every 30 s.
    pub minted_run_sweep: Option<std::time::Duration>,
    /// Per-tenant rate-limit + concurrency cap. When `Some`,
    /// `/mcp` debits the relevant quota dimension before
    /// dispatch. Required `verifier` to be set too (the tenant
    /// id comes from the verified token).
    pub quota: Option<Arc<QuotaManager>>,
    /// Cached suspend flag for the served tenant (#247). Loaded from the
    /// tenant spec at boot; `tenant_update` flips it live. Defaults to a
    /// fresh `false` so unconfigured/dev deployments are never suspended.
    pub tenant_suspended: Arc<std::sync::atomic::AtomicBool>,
    /// #246: emit a `page-edited` event on an out-of-band `update_page`. Off by
    /// default (`ESCUREL_EMIT_EDIT_EVENTS`).
    pub emit_edit_events: bool,
    /// How many `run-progress` snapshots a run keeps (`ESCUREL_RUN_PROGRESS_KEEP`,
    /// default 50); older ones are pruned at capture.
    pub run_progress_keep: usize,
    /// How long a run transcript is kept (`ESCUREL_RUN_TRANSCRIPT_RETENTION_DAYS`,
    /// default 90 days); `None` = forever. Swept on the minted-run tick.
    pub run_transcript_retention: Option<std::time::Duration>,
    /// How often the BM25 index is rebuilt when pages changed since its last build
    /// (`ESCUREL_FTS_REFRESH_SECS`, default 30; `None` = only at boot/rebuild, #868).
    pub fts_refresh: Option<std::time::Duration>,
    /// How long a graceful stop waits for in-flight requests before it aborts them
    /// (`ESCUREL_SHUTDOWN_DRAIN_SECS`, default [`DEFAULT_SHUTDOWN_DRAIN`]). Kept below the
    /// orchestrator's own kill timeout, so a stuck request cannot get the process SIGKILLed mid-write.
    pub shutdown_drain: std::time::Duration,
    /// How long after start a claim on an event captured before it, with no
    /// lease row, is withheld for the runner that may still hold the lease
    /// this process forgot (`ESCUREL_EVENT_CLAIM_BOOT_GRACE_SECS`, default
    /// [`DEFAULT_EVENT_CLAIM_BOOT_GRACE`], the longest lease a claim may ask
    /// for; zero turns it off).
    pub event_claim_boot_grace: std::time::Duration,
    /// Backing store for the admin tenant-CRUD RPCs. `None`
    /// means every tenant CRUD RPC returns
    /// `Status::failed_precondition` — useful for health-only
    /// deployments and for the admin-tenant tests (which keep
    /// proving the role-gate without exercising the new
    /// implementation surface).
    pub tenant_store: Option<Arc<dyn TenantStore>>,
    /// Live-CRDT backend powering the `open_session` / `apply_op`
    /// / `close_session` MCP tools (and the WS live channel).
    /// `None` disables live mode — the session
    /// tools return a JSON-RPC `-32603 internal` error with
    /// `"live CRDT mode not enabled on this server"`.
    pub crdt_backend: Option<Arc<dyn CrdtBackend>>,
    /// The hot-swappable embedder seam. `Some` when the binary
    /// booted the embedder behind a [`ReloadableEmbedder`] (always,
    /// in production); the `embedding_reload` admin RPC swaps a
    /// freshly-built model in here. `None` → the RPC returns
    /// `Status::failed_precondition`.
    pub embedder_reload: Option<Arc<ReloadableEmbedder>>,
    /// Rebuilds the real embedder on demand for `embedding_reload`.
    /// Paired with `embedder_reload`: when both are `Some`, the RPC
    /// calls the factory and (on success) reloads the seam. `None`
    /// → the RPC returns `Status::failed_precondition`.
    pub embedder_factory: Option<EmbedderFactory>,
    /// Directory of a built static demo bundle (Flutter web
    /// `build/web`) to serve at `/`. `Some` → the router mounts a
    /// `ServeDir` fallback so the gateway and the demo run as one
    /// process; explicit API routes (`/mcp`, `/ws`, `/healthz`, …)
    /// keep precedence, and unknown paths fall back to `index.html`
    /// for SPA client-side routing. `None` (default) → no static
    /// serving; unknown paths are 404. Set from
    /// `ESCUREL_SERVE_DEMO_DIR` by the binary.
    pub demo_dir: Option<std::path::PathBuf>,
    /// Request-body limit of `POST /mcp`, in bytes (`ESCUREL_MCP_MAX_BODY_BYTES`).
    pub mcp_max_body_bytes: usize,
    /// Default MCP tool profile served on `POST /mcp` (`ESCUREL_MCP_TOOL_PROFILE`).
    pub mcp_tool_profile: crate::ToolProfile,
    /// Request-body limit of `POST /ingest/upload`, in bytes (`ESCUREL_INGEST_MAX_BODY_BYTES`).
    pub ingest_max_body_bytes: usize,
    /// DuckDB VFS / URI artifact-ingestion policy (`ESCUREL_INGEST_VFS_*`).
    pub vfs_ingest: crate::vfs_ingest::VfsIngestConfig,
    /// Opt-in outbound capture webhook URL (`ESCUREL_WEBHOOK_URL`).
    /// `Some` → `capture_event` fires a fire-and-forget POST of the
    /// new event to this URL; `None` (default) disables it.
    pub webhook_url: Option<String>,
    /// Shared secret authenticating the outbound capture webhook
    /// (`ESCUREL_WEBHOOK_SECRET`). When `Some`, the gateway signs each
    /// POST body with HMAC-SHA256 and sends it as
    /// `X-Escurel-Webhook-Signature: sha256=<hex>` so the receiver can
    /// trust the POST; `None` (default) leaves the POST unsigned.
    pub webhook_secret: Option<String>,
    /// The secret a `POST /hooks/schedule/<skill>` must be signed with
    /// (`ESCUREL_SCHEDULE_WEBHOOK_SECRET`, #827). `None` (default) leaves
    /// the endpoint unmounted.
    pub schedule_webhook_secret: Option<String>,
    /// Shared secret signing/verifying skill packs
    /// (`ESCUREL_PACK_SECRET`, REQ-PACK-02). `Some` enables
    /// `export_pack` (packs are signed, always — export refuses without
    /// it) and pack verification on import. `None` (default) disables
    /// the pack surface fail-closed.
    pub pack_secret: Option<String>,
    /// Per-tenant secret keying the async-operation idempotency slug
    /// (`ESCUREL_OPERATION_SLUG_SECRET`, async-ops Phase-4 F-4 hardening).
    /// `Some` makes `start_operation`'s slug an HMAC so a peer cannot compute
    /// another caller's operation id and squat its board; `None` (dev) degrades
    /// to a peer-computable unkeyed hash. Set in production from the tenant's
    /// Secret Manager key.
    pub operation_slug_secret: Option<String>,
    /// Dedicated Prometheus `/metrics` listener
    /// (`ESCUREL_OBSERVABILITY_METRICS_LISTEN`, default
    /// `0.0.0.0:9090`). Served on its own port — tailnet-only in the
    /// substrate — and NOT mounted on the main HTTP app. `None`
    /// disables metrics scraping entirely. Tests pass
    /// `Some("127.0.0.1:0")`.
    pub metrics_listen: Option<String>,
    /// This instance is a ducklake reader (`ESCUREL_ROLE=reader`,
    /// DuckLake PR 6): no local write surface. `dispatch_tools_call`
    /// consults this to reject the mutating tool surface
    /// (`read_only_replica`) and the chat/CRDT/session/event tool
    /// surface (`unsupported_on_replica`) with a typed JSON-RPC error,
    /// instead of running them against a `None` `crdt_backend` /
    /// missing write path. `false` (the default) is every existing
    /// deployment shape — single-file or a ducklake writer.
    pub reader_mode: bool,
    /// The DuckLake this instance attaches to/publishes, when
    /// `ESCUREL_INDEX_BACKEND=ducklake` (DuckLake PR 7). `None` for
    /// the single-file backend — the `publish_snapshot` admin tool
    /// then refuses with a typed precondition error rather than
    /// running against a backend that never publishes.
    pub lake: Option<LakeConfig>,
    /// Snapshot retention count for the GC pass a successful
    /// `publish_snapshot` (manual or periodic) runs afterwards
    /// (`ESCUREL_SNAPSHOT_KEEP`, default `5`). `0` disables GC.
    pub snapshot_keep: u32,
    /// The mutation epoch the last successful publish captured,
    /// shared between the `publish_snapshot` admin tool and the
    /// optional periodic [`crate::snapshot_publish::PublishTask`] so
    /// neither re-publishes a clean lake the other just published.
    /// `None` until the first publish since boot.
    pub last_published_epoch: Arc<std::sync::Mutex<Option<u64>>>,
}

impl std::fmt::Debug for ServerConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServerConfig")
            .field("listen", &self.listen)
            .field("version", &self.version)
            .finish_non_exhaustive()
    }
}

#[derive(Debug, Error)]
pub enum ServerError {
    #[error("bind {addr} failed: {source}")]
    Bind {
        addr: String,
        #[source]
        source: std::io::Error,
    },
    /// The dedicated Prometheus `/metrics` listener failed to bind. Kept
    /// distinct from `Bind` so the config layer attributes the fatal error
    /// to `ESCUREL_OBSERVABILITY_METRICS_LISTEN` — the knob that actually
    /// controls it — rather than the HTTP listen knob (see #301).
    #[error("metrics bind {addr} failed: {source}")]
    MetricsBind {
        addr: String,
        #[source]
        source: std::io::Error,
    },
    #[error("axum server failed: {0}")]
    Serve(#[from] std::io::Error),
}

/// Handle to a running [`serve`]. Drops cleanly: callers signal
/// shutdown via [`ServerHandle::shutdown`].
/// How often the background sweep checks for idle sessions to evict.
pub(crate) const EVICT_SWEEP_INTERVAL: std::time::Duration = std::time::Duration::from_secs(60);

pub struct ServerHandle {
    pub local_addr: SocketAddr,
    /// Address of the dedicated Prometheus `/metrics` listener, when
    /// configured.
    pub metrics_addr: Option<SocketAddr>,
    shutdown_tx: Option<oneshot::Sender<()>>,
    metrics_shutdown_tx: Option<oneshot::Sender<()>>,
    evict_shutdown_tx: Option<oneshot::Sender<()>>,
    join: JoinHandle<()>,
    shutdown_drain: std::time::Duration,
    metrics_join: Option<JoinHandle<()>>,
    evict_join: Option<JoinHandle<()>>,
    watch_handles: Vec<crate::local_watch::WatcherHandle>,
    peer_sync_handles: Vec<crate::local_mode::PeerSyncHandle>,
    shutdown_requested: Option<tokio::sync::watch::Receiver<bool>>,
    /// Telemetry guard. `Some` when this `serve()` call was the
    /// one that installed the global subscriber; `None` when a
    /// pre-existing subscriber (e.g. a test's) was already
    /// installed. Held for the lifetime of the server so the OTLP
    /// exporter (when configured) flushes on shutdown.
    _telemetry: Option<escurel_obs::TelemetryGuard>,
}

impl std::fmt::Debug for ServerHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServerHandle")
            .field("local_addr", &self.local_addr)
            .finish_non_exhaustive()
    }
}

impl ServerHandle {
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        local_addr: SocketAddr,
        metrics_addr: Option<SocketAddr>,
        shutdown_tx: oneshot::Sender<()>,
        metrics_shutdown_tx: Option<oneshot::Sender<()>>,
        evict_shutdown_tx: oneshot::Sender<()>,
        join: JoinHandle<()>,
        shutdown_drain: std::time::Duration,
        metrics_join: Option<JoinHandle<()>>,
        evict_join: JoinHandle<()>,
        telemetry: Option<escurel_obs::TelemetryGuard>,
    ) -> Self {
        Self {
            local_addr,
            metrics_addr,
            shutdown_tx: Some(shutdown_tx),
            metrics_shutdown_tx,
            evict_shutdown_tx: Some(evict_shutdown_tx),
            join,
            shutdown_drain,
            metrics_join,
            evict_join: Some(evict_join),
            watch_handles: Vec::new(),
            peer_sync_handles: Vec::new(),
            shutdown_requested: None,
            _telemetry: telemetry,
        }
    }

    pub(crate) fn set_watch_handles(&mut self, handles: Vec<crate::local_watch::WatcherHandle>) {
        self.watch_handles = handles;
    }

    pub(crate) fn set_peer_sync_handles(
        &mut self,
        handles: Vec<crate::local_mode::PeerSyncHandle>,
    ) {
        self.peer_sync_handles = handles;
    }

    pub(crate) fn set_shutdown_requested(&mut self, rx: tokio::sync::watch::Receiver<bool>) {
        self.shutdown_requested = Some(rx);
    }

    /// Resolves when an authenticated local `POST /shutdown` triggers graceful stop.
    pub async fn wait_for_shutdown_request(&mut self) {
        if let Some(rx) = self.shutdown_requested.as_mut() {
            let _ = rx.wait_for(|v| *v).await;
        } else {
            std::future::pending::<()>().await;
        }
    }

    /// Signal graceful shutdown on both listeners and await the
    /// server tasks. `Ok(())` on clean stop; cancelled join is
    /// silenced (tests often abort).
    pub async fn shutdown(mut self) {
        for watcher in std::mem::take(&mut self.watch_handles) {
            watcher.shutdown().await;
        }
        for peer_sync in std::mem::take(&mut self.peer_sync_handles) {
            peer_sync.shutdown().await;
        }
        if let Some(tx) = self.shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(tx) = self.metrics_shutdown_tx.take() {
            let _ = tx.send(());
        }
        if let Some(tx) = self.evict_shutdown_tx.take() {
            let _ = tx.send(());
        }
        // Wait for in-flight requests, but not for ever: past the drain deadline the stragglers are
        // aborted so the process can exit before the orchestrator kills it.
        if tokio::time::timeout(self.shutdown_drain, &mut self.join)
            .await
            .is_err()
        {
            tracing::warn!(
                drain_secs = self.shutdown_drain.as_secs_f32(),
                "graceful stop timed out waiting for in-flight requests; aborting them"
            );
            self.join.abort();
            let _ = (&mut self.join).await;
        }
        if let Some(j) = self.metrics_join.take() {
            let _ = j.await;
        }
        if let Some(j) = self.evict_join.take() {
            let _ = j.await;
        }
    }
}

impl AppState {
    /// The write-ACL mode for `caller`. An agent-scoped token (#823) is always
    /// enforced: `off` and `log` are operator rollout knobs for ordinary
    /// callers, not a way to lift the narrowing an agent exists for.
    pub(crate) fn write_acl_for(&self, caller: &escurel_index::AclCaller<'_>) -> WriteAclMode {
        if caller.agent.is_some() {
            WriteAclMode::Enforce
        } else {
            self.write_acl
        }
    }
}

/// The default graceful-stop drain: below the 30 s most orchestrators allow before SIGKILL.
pub const DEFAULT_SHUTDOWN_DRAIN: std::time::Duration = std::time::Duration::from_secs(25);

/// The default [`ServerConfig::event_claim_boot_grace`]: the longest lease
/// `claim_event` grants, so every lease a previous process issued has been
/// renewed or has lapsed when it ends.
pub const DEFAULT_EVENT_CLAIM_BOOT_GRACE: std::time::Duration =
    std::time::Duration::from_secs(crate::mcp::MAX_CLAIM_LEASE_SECS);

#[derive(Clone)]
pub(crate) struct AppState {
    pub(crate) write_acl: WriteAclMode,
    pub(crate) event_acl: EventAclMode,
    /// The service-role tool gate (`ESCUREL_AUTH_ROLE_TOOLS`).
    pub(crate) role_tools: Arc<crate::role_gate::RoleTools>,
    /// The chat bridge's capture label (`ESCUREL_AUTH_BRIDGE_CHAT_SKILL`).
    pub(crate) bridge_chat_skill: String,
    pub(crate) toolcall_detail: ToolcallDetailMode,
    pub(crate) autonomy_lint: AutonomyLintMode,
    pub(crate) egress: Arc<crate::egress::Egress>,
    pub(crate) version: String,
    pub(crate) readiness: Arc<dyn ReadinessProbe>,
    /// The single tenant this instance serves. The auth gate compares
    /// every verified token's `tenant` claim against it (403 on
    /// mismatch). Sourced from config, not the indexer, so the boundary
    /// holds even for control-plane deployments with no indexer wired.
    pub(crate) served_tenant: Option<String>,
    pub(crate) indexer: Option<IndexerHandle>,
    pub(crate) mirror: Option<Arc<escurel_mirror::Mirror>>,
    pub(crate) mirror_directory: Option<Arc<dyn crate::store_directory::MembershipDirectory>>,
    /// `true` while the sweep's mirror recovery task runs (one at a time).
    pub(crate) mirror_sweep: Arc<std::sync::atomic::AtomicBool>,
    /// Ownerless multi-peer cloud sync (`ESCUREL_MODE=local`).
    pub(crate) peer_mirror: Option<Arc<escurel_mirror::PeerMirror>>,
    /// Live peer sync readiness summary for `/w/<ws>/readyz` and `/readyz`.
    pub(crate) peer_sync_status: Option<crate::local_mode::SharedPeerSyncStatus>,
    pub(crate) verifier: Option<Arc<OidcVerifier>>,
    /// Static-JWK verifier for tokens minted by the local gateway's own
    /// signing key (only active in `ServerMode::Local` when OIDC is unset).
    pub(crate) local_verifier: Option<Arc<OidcVerifier>>,
    /// Local shared bearer token (only active when `ESCUREL_MODE=local` and OIDC is unset).
    pub(crate) local_token: Option<Arc<crate::local_mode::LocalBearerToken>>,
    /// Hot-reloading revocable mobile companion token verifier (local mode only).
    pub(crate) companion_tokens: Option<Arc<escurel_local::CompanionTokenVerifier>>,
    /// `true` when serving in `ServerMode::Local` (`ESCUREL_MODE=local`, Solo Local Mode).
    /// Controls hiding and refusing cloud/multi-tenant-only MCP tools.
    pub(crate) local_mode: bool,
    /// The gateway's signing identity for `mint_agent_token` (P2-6).
    pub(crate) signer: Option<Arc<escurel_auth::Signer>>,
    /// `mint_user_token`'s template and group directories (#830).
    pub(crate) bridge_mint: Option<Arc<crate::group_directory::BridgeMint>>,
    pub(crate) quota: Option<Arc<QuotaManager>>,
    pub(crate) tenant_store: Option<Arc<dyn TenantStore>>,
    /// Cached suspend flag for the served tenant (#247). Loaded from the
    /// tenant spec at boot and refreshed by `tenant_update`; a suspended
    /// tenant rejects non-admin tool calls at the dispatch gate. Shared
    /// `Arc` so a `tenant_update` handler can flip it live.
    pub(crate) tenant_suspended: Arc<std::sync::atomic::AtomicBool>,
    /// #246: when true, an out-of-band `update_page` (no runner provenance)
    /// emits a `page-edited` event so the reactive loop re-verifies the touched
    /// page eagerly. Off by default; the gateway stays automation-free unless a
    /// deployment opts in via `ESCUREL_EMIT_EDIT_EVENTS`.
    pub(crate) emit_edit_events: bool,
    pub(crate) run_progress_keep: usize,
    pub(crate) run_transcript_retention: Option<std::time::Duration>,
    pub(crate) fts_refresh_enabled: bool,
    pub(crate) crdt_backend: Option<Arc<dyn CrdtBackend>>,
    /// #246 follow-up: serializes the whole optimistic-concurrency
    /// section of `update_page` (head-version read → staleness check /
    /// auto-merge → indexed write → `new_version` assignment). Without
    /// it the staleness check races the write: N simultaneous writes
    /// carrying the same stale `base_version` all pass validation and
    /// silently last-write-win, while the same writes issued
    /// sequentially conflict correctly. One gate per gateway is exact,
    /// not merely broad: a gateway serves exactly one tenant, and the
    /// tenant write path is single-writer by design.
    pub(crate) update_page_gate: Arc<tokio::sync::Mutex<()>>,
    /// Live embedder seam swapped by `embedding_reload`. `None`
    /// when no reloadable embedder is wired.
    pub(crate) embedder_reload: Option<Arc<ReloadableEmbedder>>,
    /// On-demand rebuild closure for `embedding_reload`. `None`
    /// when no factory is wired.
    pub(crate) embedder_factory: Option<EmbedderFactory>,
    /// Always present. Operations no-op (return a JSON-RPC error)
    /// when `crdt_backend` is `None`.
    pub(crate) sessions: Arc<SessionManager>,
    /// Fan-out of session frames to the other sockets attached to a session
    /// (#352). Empty until a socket attaches; holds nothing for sessions
    /// nobody is watching.
    pub(crate) dispatcher: Arc<crate::live_dispatch::LiveSessionDispatcher>,
    /// Per-process metrics registry. Handlers debit it on the
    /// `(route, status)` axis; `/metrics` renders it as the
    /// Prometheus text exposition body.
    pub(crate) metrics: Arc<Metrics>,
    /// Opt-in outbound capture webhook (`ESCUREL_WEBHOOK_URL`). When
    /// `Some`, `capture_event` fires a fire-and-forget POST of the new
    /// event; `None` (default) is a no-op.
    pub(crate) webhook: Option<crate::webhook::Webhook>,
    /// Shared pack-signing secret (`ESCUREL_PACK_SECRET`). `None` →
    /// the pack surface refuses fail-closed.
    pub(crate) pack_secret: Option<String>,
    /// The schedule-webhook secret (`ESCUREL_SCHEDULE_WEBHOOK_SECRET`, #827).
    pub(crate) schedule_webhook_secret: Option<String>,
    /// Per-tenant secret keying the async-operation idempotency slug
    /// (`ESCUREL_OPERATION_SLUG_SECRET`, async-ops Phase-4 F-4). `Some` → the
    /// slug is an HMAC a peer cannot compute; `None` (dev) → a peer-computable
    /// unkeyed hash.
    pub(crate) operation_slug_secret: Option<String>,
    /// See [`ServerConfig::reader_mode`].
    pub(crate) reader_mode: bool,
    /// Default MCP tool profile (`ESCUREL_MCP_TOOL_PROFILE`).
    pub(crate) mcp_tool_profile: crate::ToolProfile,
    /// Request-body limit of `POST /ingest/upload`, in bytes (also fallback cap for VFS URI fetches when quota is unbounded).
    pub(crate) ingest_max_body_bytes: usize,
    /// DuckDB VFS / URI artifact-ingestion policy (`ESCUREL_INGEST_VFS_*`).
    pub(crate) vfs_ingest: crate::vfs_ingest::VfsIngestConfig,
    /// See [`ServerConfig::lake`].
    pub(crate) lake: Option<LakeConfig>,
    /// See [`ServerConfig::snapshot_keep`].
    pub(crate) snapshot_keep: u32,
    /// See [`ServerConfig::last_published_epoch`].
    pub(crate) last_published_epoch: Arc<std::sync::Mutex<Option<u64>>>,
    /// In-process fan-out of freshly captured events to WS
    /// `event_subscribe` subscribers (#333). Every path that lands an
    /// event in the store sends the STORED row here (same rule as the
    /// outbound webhook: announce what is in the store, never an echo).
    /// Delivery is per-subscriber ACL-filtered at the WS side, so
    /// sending here is unconditional. A `send` with no subscribers is
    /// the cheap common case, not an error.
    pub(crate) events_tx: tokio::sync::broadcast::Sender<Arc<escurel_index::EventInfo>>,
    /// In-process fan-out of freshly appended chat messages to WS
    /// `event_subscribe {filters: {chat_group_id}}` subscribers (governed
    /// chat agent, FR-G1). Only rows `append_message` actually INSERTED are
    /// sent — an idempotent `msg_id` echo is not announced twice. The
    /// subscriber passed `may_access_chat` for its one group at subscribe
    /// time; the WS side drops every other group's message.
    pub(crate) chat_tx: tokio::sync::broadcast::Sender<Arc<escurel_index::ChatMessage>>,
    /// In-process fan-out of events `assign_event` just filed, as they now
    /// stand, to WS `event_subscribe` subscribers as `event_assigned` frames,
    /// so an open Inbox drops the row. Kept off `events_tx`: that bus means
    /// "a new event", and clients dedupe its frames by `event_id`.
    pub(crate) assigned_tx: tokio::sync::broadcast::Sender<Arc<escurel_index::EventInfo>>,
    /// Claim leases on inbox events (`claim_event` / `renew_claim`, #818):
    /// gateway-local and in memory, released by `assign_event`.
    pub(crate) event_claims: Arc<crate::event_claims::EventClaims>,
    /// Bounded, TTL-evicting store of Streamable-HTTP MCP sessions and their
    /// `resources/subscribe` URI sets.
    pub(crate) mcp_sessions: Arc<crate::mcp::McpSessionStore>,
}

/// Build the router(s) + bind + spawn the server tasks. Returns
/// once the HTTP (and optional metrics) listener is bound so tests
/// can read back the local addresses. Both background tasks run
/// until [`ServerHandle::shutdown`] fires or the process exits.
///
/// `telemetry_guard`: the normal caller is `EscurelConfig::build`,
/// which installs telemetry as its very first step (so every log line
/// from the rest of boot — DuckLake attach, lake adoption, the
/// writer lease — is actually captured) and hands the resulting guard
/// straight through here. `None` falls back to installing it now, for
/// a caller that reaches `serve` without going through `build` — same
/// idempotent-install behaviour this function always had, just no
/// longer the FIRST place telemetry could come up.
/// The claims table's boot grace: until `grace` from now, for the events
/// captured so far. When the capture position cannot be read, every event is
/// treated as captured before the start — a wait, never a second run.
async fn boot_grace(
    indexer: Option<&IndexerHandle>,
    grace: std::time::Duration,
) -> Option<crate::event_claims::BootGrace> {
    if grace.is_zero() {
        return None;
    }
    let watermark_seq = match indexer {
        None => 0,
        Some(h) => h.current().max_event_seq().await.unwrap_or_else(|e| {
            tracing::warn!(error = %e, "event claims: no capture watermark; withholding every pre-boot event");
            i64::MAX
        }),
    };
    let until_ms = crate::event_claims::now_ms()
        .saturating_add(i64::try_from(grace.as_millis()).unwrap_or(i64::MAX));
    Some(crate::event_claims::BootGrace {
        until_ms,
        watermark_seq,
    })
}

pub(crate) async fn build_app_state(
    config: &ServerConfig,
    metrics_registry: Arc<Metrics>,
) -> Result<AppState, ServerError> {
    let served_tenant = config.served_tenant.clone().or_else(|| {
        config
            .indexer
            .as_ref()
            .map(|h| h.current().tenant().to_owned())
    });
    if let Some(h) = config.indexer.as_ref() {
        h.current()
            .set_skill_write_policy(config.skill_write_policy.clone());
        h.current().set_credential_resolver(Arc::new(
            crate::credential_policy::ServerCredentialPolicy::new(
                config.egress.clone(),
                h.current().tenant(),
            ),
        ));
    }
    let event_claims = Arc::new(
        crate::event_claims::EventClaims::open(
            boot_grace(config.indexer.as_ref(), config.event_claim_boot_grace).await,
        )
        .map_err(|e| {
            ServerError::Serve(std::io::Error::other(format!("event_claims table: {e}")))
        })?,
    );
    let egress = Arc::new(
        crate::egress::Egress::new(config.egress.clone())
            .with_metrics(Arc::clone(&metrics_registry)),
    );
    if config
        .verifier
        .as_ref()
        .is_some_and(|v| v.config().bridge_issuer.is_some())
    {
        tracing::warn!(
            "DEPRECATED: ESCUREL_AUTH_BRIDGE_ISSUER / _KID trust a chat bridge's own signing key; \
             give the bridge an escurel:bridge credential and set \
             ESCUREL_AUTH_BRIDGE_PRINCIPAL_TEMPLATE + ESCUREL_AUTH_GROUP_DIRECTORIES so the gateway mints \
             its turns (mint_user_token). The self-signed path is removed in the next release."
        );
    }
    let bridge_mint = match config.bridge_mint.as_ref() {
        None => None,
        Some(cfg) => {
            let reserved = config.verifier.as_ref().map_or_else(Vec::new, |v| {
                let c = v.config();
                vec![
                    c.admin_role_value.clone(),
                    c.operator_role_value.clone(),
                    c.runner_role_value.clone(),
                    c.bridge_role_value.clone(),
                ]
            });
            Some(Arc::new(
                crate::group_directory::BridgeMint::new(cfg, &egress, reserved).map_err(|e| {
                    ServerError::Serve(std::io::Error::other(format!("group directories: {e}")))
                })?,
            ))
        }
    };
    Ok(AppState {
        write_acl: config.write_acl,
        event_acl: config.event_acl,
        role_tools: Arc::new(config.role_tools.clone()),
        bridge_chat_skill: config.bridge_chat_skill.clone(),
        toolcall_detail: config.toolcall_detail,
        autonomy_lint: config.autonomy_lint,
        egress: Arc::clone(&egress),
        version: config.version.clone(),
        readiness: Arc::clone(&config.readiness),
        served_tenant,
        indexer: config.indexer.clone(),
        mirror: config.mirror.clone(),
        mirror_directory: config.mirror_directory.clone(),
        mirror_sweep: Arc::new(std::sync::atomic::AtomicBool::new(false)),
        peer_mirror: None,
        peer_sync_status: None,
        verifier: config.verifier.clone(),
        local_verifier: None,
        local_token: None,
        companion_tokens: None,
        local_mode: false,
        signer: config.signer.clone(),
        bridge_mint,
        quota: config.quota.clone(),
        tenant_suspended: Arc::clone(&config.tenant_suspended),
        emit_edit_events: config.emit_edit_events,
        run_progress_keep: config.run_progress_keep,
        run_transcript_retention: config.run_transcript_retention,
        fts_refresh_enabled: config.fts_refresh.is_some(),
        tenant_store: config.tenant_store.clone(),
        crdt_backend: config.crdt_backend.clone(),
        update_page_gate: Arc::new(tokio::sync::Mutex::new(())),
        embedder_reload: config.embedder_reload.clone(),
        embedder_factory: config.embedder_factory.clone(),
        sessions: Arc::new(SessionManager::new()),
        dispatcher: Arc::new(crate::live_dispatch::LiveSessionDispatcher::new()),
        metrics: metrics_registry,
        webhook: config.webhook_url.clone().map(|url| {
            crate::webhook::Webhook::new(url, config.webhook_secret.clone(), Arc::clone(&egress))
        }),
        pack_secret: config.pack_secret.clone(),
        schedule_webhook_secret: config.schedule_webhook_secret.clone(),
        operation_slug_secret: config.operation_slug_secret.clone(),
        reader_mode: config.reader_mode,
        mcp_tool_profile: config.mcp_tool_profile,
        ingest_max_body_bytes: config.ingest_max_body_bytes,
        vfs_ingest: config.vfs_ingest.clone(),
        lake: config.lake.clone(),
        snapshot_keep: config.snapshot_keep,
        last_published_epoch: Arc::clone(&config.last_published_epoch),
        events_tx: tokio::sync::broadcast::channel(1024).0,
        chat_tx: tokio::sync::broadcast::channel(1024).0,
        assigned_tx: tokio::sync::broadcast::channel(1024).0,
        event_claims,
        mcp_sessions: Arc::new(crate::mcp::McpSessionStore::new()),
    })
}

pub async fn serve(
    config: ServerConfig,
    telemetry_guard: Option<escurel_obs::TelemetryGuard>,
) -> Result<ServerHandle, ServerError> {
    let telemetry_guard = telemetry_guard.or_else(|| install_telemetry(&config.version));
    let metrics_registry = Arc::new(Metrics::new());
    // The gateway is "up" the moment we build state — flip the
    // liveness gauge before binding the listener so a /metrics
    // scrape that races the first request still sees `escurel_up
    // 1` as soon as the route is wired.
    metrics_registry.set_up(true);
    let state = build_app_state(&config, metrics_registry).await?;

    let mut app = Router::new()
        .route("/healthz", get(healthz))
        .route("/readyz", get(readyz))
        .route("/version", get(version))
        .route("/openapi.json", get(openapi_json))
        .route(
            "/mcp",
            post(mcp)
                .get(crate::mcp::mcp_sse)
                .delete(crate::mcp::mcp_delete)
                .layer(DefaultBodyLimit::max(config.mcp_max_body_bytes)),
        )
        .route("/ingest", post(crate::mcp::ingest))
        .route(
            "/ingest/upload",
            post(crate::mcp::ingest_upload)
                .layer(DefaultBodyLimit::max(config.ingest_max_body_bytes)),
        )
        .route("/blob/{*page_id}", get(crate::mcp::blob_get))
        .route("/ws", get(ws_upgrade));
    // #827: off unless a secret guards it.
    if config.schedule_webhook_secret.is_some() {
        app = app.route(
            "/hooks/schedule/{skill}",
            post(crate::schedule_hook::schedule_hook)
                .layer(DefaultBodyLimit::max(crate::schedule_hook::MAX_BODY_BYTES)),
        );
    }
    let mut app = app.with_state(state.clone());

    // Optional static demo bundle at `/`. Mounted as a fallback so
    // the explicit API routes above always win; `ServeDir` with a
    // `ServeFile` not-found handler gives SPA routing — an unknown
    // path (a Flutter client-side route) serves `index.html` so the
    // in-app router takes over. `serve.dart` etc. resolve as assets.
    if let Some(dir) = config.demo_dir.as_ref() {
        let index = dir.join("index.html");
        let serve_dir = ServeDir::new(dir).fallback(ServeFile::new(index));
        app = app.fallback_service(serve_dir);
        // Demo mode also relaxes CORS so a cross-origin demo client
        // can call `/mcp` — the production bundle served at `/` is
        // same-origin and doesn't need this, but the `flutter drive`
        // integration-test harness serves the app from its own
        // web-server origin. Scoped to demo mode + a tailnet-only
        // gateway, allow-any is acceptable.
        app = app.layer(CorsLayer::very_permissive());
    }

    // tower-http's TraceLayer opens one span per request
    // (`http.request`) and emits a record at completion with
    // status + latency. Layered last so it sees every route +
    // the static fallback uniformly.
    let app = app.layer(TraceLayer::new_for_http());

    let listener = TcpListener::bind(&config.listen)
        .await
        .map_err(|e| ServerError::Bind {
            addr: config.listen.clone(),
            source: e,
        })?;
    let local_addr = listener.local_addr().map_err(ServerError::Serve)?;

    let (tx, rx) = oneshot::channel();
    let join = tokio::spawn(async move {
        let serve = axum::serve(listener, app).with_graceful_shutdown(async move {
            let _ = rx.await;
        });
        let _ = serve.await;
    });

    // Periodic idle-session sweep: a transport that drops without a
    // clean close (a crashed client) would otherwise hold its page's
    // reservation forever. `open()` evicts opportunistically on a
    // contended page, but this backstop reclaims a long-idle session
    // even when nobody reopens it. Discards (no commit), like an
    // abandoned draft.
    let (evict_shutdown_tx, mut evict_shutdown_rx) = oneshot::channel();
    let sweep_sessions = Arc::clone(&state.sessions);
    // Gateway-minted runs (workbench backend P2-6) share the sweep: a token
    // that lapsed unused closes its run as `expired`. Run transcripts past
    // their retention (#822) go on the same tick.
    // The mirror's sync job: one run at a time, on its own task, so a slow
    // remote store never holds up the other ticks.
    // A first copy into the remote folder that has not finished, on its own
    // task: readiness does not wait for it.
    crate::mirror_write::spawn_seed(&state);
    if let (Some(every), Some(_)) = (config.mirror_sync, state.mirror.as_ref()) {
        let sync_state = state.clone();
        tokio::spawn(async move {
            let mut tick = tokio::time::interval(every);
            tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            loop {
                tick.tick().await;
                crate::mirror_write::sync_tick(&sync_state).await;
            }
        });
    }
    let mint_state = state.clone();
    let mint_every = config
        .minted_run_sweep
        .unwrap_or(std::time::Duration::from_secs(30));
    // The BM25 index has no incremental refresh (#868): rebuild it on a timer,
    // and only when the index changed since the last build. Off = `None`; the
    // arm then waits on a future that never resolves.
    let fts_every = config.fts_refresh;
    let fts_indexer = state.indexer.clone();
    let evict_join = tokio::spawn(async move {
        let mut fts_tick = fts_every.map(|every| {
            let mut t = tokio::time::interval(every);
            t.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
            t
        });
        let mut tick = tokio::time::interval(EVICT_SWEEP_INTERVAL);
        tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        let mut mint_tick = tokio::time::interval(mint_every);
        mint_tick.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Skip);
        loop {
            tokio::select! {
                _ = tick.tick() => {
                    sweep_sessions.evict_idle(DEFAULT_IDLE_TTL).await;
                }
                _ = mint_tick.tick() => {
                    crate::mcp::sweep_expired_minted_runs(&mint_state).await;
                    crate::mcp::sweep_run_transcripts(&mint_state).await;
                    crate::mirror_write::recover_pending(&mint_state);
                }
                _ = async {
                    match fts_tick.as_mut() {
                        Some(t) => t.tick().await,
                        None => std::future::pending().await,
                    }
                } => {
                    if let Some(indexer) = fts_indexer.as_ref().map(escurel_index::IndexerHandle::current) {
                        let started = std::time::Instant::now();
                        match indexer.refresh_fts_if_stale().await {
                            Ok(true) => tracing::debug!(
                                elapsed_ms = started.elapsed().as_millis() as u64,
                                "BM25 index rebuilt: pages changed since the last build"
                            ),
                            Ok(false) => {}
                            Err(e) => tracing::warn!(error = %e, "BM25 index refresh failed; the next tick retries"),
                        }
                    }
                }
                _ = &mut evict_shutdown_rx => break,
            }
        }
    });

    // Dedicated Prometheus `/metrics` listener (optional). Served on
    // its own port — substrate scrapes it over the tailnet — so the
    // public HTTP app never exposes `/metrics`. Same AppState → same
    // registry the request handlers debit.
    let (metrics_addr, metrics_shutdown_tx, metrics_join) = match config.metrics_listen.as_ref() {
        Some(addr) => {
            let (a, tx, j) = spawn_metrics(addr, state.clone()).await?;
            (Some(a), Some(tx), Some(j))
        }
        None => (None, None, None),
    };

    Ok(ServerHandle {
        local_addr,
        metrics_addr,
        shutdown_tx: Some(tx),
        metrics_shutdown_tx,
        evict_shutdown_tx: Some(evict_shutdown_tx),
        join,
        shutdown_drain: config.shutdown_drain,
        metrics_join,
        evict_join: Some(evict_join),
        watch_handles: Vec::new(),
        peer_sync_handles: Vec::new(),
        shutdown_requested: None,
        _telemetry: telemetry_guard,
    })
}

/// Bind a minimal axum app exposing only `GET /metrics` on `addr` and
/// spawn it with graceful shutdown. Returns the bound address, a
/// shutdown sender, and the join handle.
pub(crate) async fn spawn_metrics(
    addr: &str,
    state: AppState,
) -> Result<(SocketAddr, oneshot::Sender<()>, JoinHandle<()>), ServerError> {
    let app = Router::new()
        .route("/metrics", get(metrics))
        .with_state(state);
    let listener = TcpListener::bind(addr)
        .await
        .map_err(|e| ServerError::MetricsBind {
            addr: addr.to_owned(),
            source: e,
        })?;
    let bound = listener.local_addr().map_err(ServerError::Serve)?;
    let (tx, rx) = oneshot::channel();
    let join = tokio::spawn(async move {
        let serve = axum::serve(listener, app).with_graceful_shutdown(async move {
            let _ = rx.await;
        });
        let _ = serve.await;
    });
    Ok((bound, tx, join))
}

/// Install the process-global JSON tracing subscriber. Errors
/// returned by `init_telemetry` (notably `AlreadyInstalled`) are
/// swallowed: tests pre-install their own subscriber, and a
/// second install in the same process must not panic. The
/// production path's first call (now `EscurelConfig::build`, as
/// early as possible — see its doc comment on why) gets the real
/// installer; every later call (this fn's own fallback in `serve`
/// for a caller that bypassed `build`, or a test's own subscriber)
/// silently keeps the existing global.
/// The ONE refusal every door of a QUARANTINED tenant gives (the hard cut `type:` -> `kind:`): a
/// tenant that booted with legacy pages is up so an operator can run `migrate_kind`, but its index is
/// incomplete, so it must serve and accept nothing else. `POST /mcp` answers with a typed JSON-RPC
/// error (see `mcp.rs`); the plain HTTP doors (`/ingest`, `/ingest/upload`, `/blob/*`, `/ws`) answer
/// `503 {error: "tenant_quarantined", message}` carrying the remedy.
pub(crate) fn quarantine_refusal(
    indexer: &escurel_index::Indexer,
) -> Option<axum::response::Response> {
    let pages = indexer.legacy_quarantine()?;
    Some(
        (
            StatusCode::SERVICE_UNAVAILABLE,
            axum::Json(json!({
                "error": "tenant_quarantined",
                "message": escurel_index::migrate_kind::legacy_kind_message(indexer.tenant(), &pages),
            })),
        )
            .into_response(),
    )
}

pub(crate) fn install_telemetry_with_format(
    version: &str,
    json_logs: bool,
) -> Option<escurel_obs::TelemetryGuard> {
    let env = std::env::var("ESCUREL_ENV").unwrap_or_else(|_| "dev".to_owned());
    let cfg = TelemetryConfig {
        app: "escurel".to_owned(),
        env,
        version: version.to_owned(),
        // Convention name is `ESCUREL_OBSERVABILITY_OTLP_ENDPOINT` (env = TOML
        // key path); the bare `ESCUREL_OTLP_ENDPOINT` is kept as a deprecated
        // fallback so existing deployments don't break.
        otlp_endpoint: std::env::var("ESCUREL_OBSERVABILITY_OTLP_ENDPOINT")
            .or_else(|_| std::env::var("ESCUREL_OTLP_ENDPOINT"))
            .ok(),
        json_logs,
    };
    init_telemetry(cfg).ok()
}

pub(crate) fn install_telemetry(version: &str) -> Option<escurel_obs::TelemetryGuard> {
    install_telemetry_with_format(version, crate::local_mode::resolve_json_logs_from_env())
}

// --- handlers ---------------------------------------------------

pub(crate) async fn healthz() -> impl IntoResponse {
    (StatusCode::OK, "OK")
}

async fn readyz(State(state): State<AppState>) -> impl IntoResponse {
    let report: ReadinessReport = state.readiness.probe().await;
    if report.all_up() {
        let notices = report.notices();
        // Always return JSON so callers can inspect `components.embedding_provider`
        // and `components.semantic_search` alongside any `notices`.
        let body = json!({ "ready": true, "notices": notices, "components": report });
        let mut resp = (StatusCode::OK, axum::Json(body)).into_response();
        if report.quarantined {
            resp.headers_mut().insert(
                "x-escurel-quarantined",
                axum::http::HeaderValue::from_static("1"),
            );
        }
        resp
    } else {
        let body = json!({
            "ready": false,
            "components": report,
        });
        (StatusCode::SERVICE_UNAVAILABLE, axum::Json(body)).into_response()
    }
}

pub(crate) async fn version(State(state): State<AppState>) -> impl IntoResponse {
    (StatusCode::OK, state.version.clone())
}

/// `GET /openapi.json` — the outbound half of the openapi/mcp story: publish
/// escurel's own agent + admin tool surface as an OpenAPI 3.1 document (built
/// from the same tool schemas `tools/list` serves), so non-MCP HTTP clients
/// can discover it. Dependency-free and unauthenticated (schema only, no data).
pub(crate) async fn openapi_json(State(state): State<AppState>) -> impl IntoResponse {
    (
        StatusCode::OK,
        axum::Json(crate::mcp::openapi_document(&state.version)),
    )
}

async fn metrics(State(state): State<AppState>) -> impl IntoResponse {
    // Sample gauge-style metrics at scrape time.
    state
        .metrics
        .set_live_sessions(state.sessions.open_count() as i64);
    // Operator-visible state that is not a request counter: sampled at scrape time.
    let report = state.readiness.probe().await;
    let tenant = state
        .indexer
        .as_ref()
        .map_or_else(String::new, |h| h.current().tenant().to_owned());
    state
        .metrics
        .set_tenant_quarantined(&tenant, report.quarantined);
    state
        .metrics
        .set_migration_pending(report.migration_pending);
    state.metrics.set_semantic_search(report.semantic_search);
    let body = state.metrics.render_prometheus();
    (
        StatusCode::OK,
        [("content-type", "text/plain; version=0.0.4")],
        body,
    )
}
