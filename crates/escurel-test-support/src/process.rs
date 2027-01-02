//! [`EscurelProcess`] — the test-process façade.
//!
//! See `docs/spec/dx.md` §"Test-process façade". A downstream test
//! calls [`EscurelProcess::spawn`] once and gets a fully-wired
//! Escurel gateway bound on a random loopback port, backed by an
//! in-tempdir DuckDB + filesystem store, optionally with an in-
//! process OIDC issuer for auth and a fixture-builder seeding the
//! tenant before control returns to the caller.

use std::sync::Arc;

use bytes::Bytes;
use duckdb::Connection;
use escurel_admin::{FsTenantStore, TenantStore};
use escurel_auth::{OidcConfig, OidcVerifier};
use escurel_client::{Client, SecretString};
use escurel_crdt::CrdtBackend;
use escurel_embed::ReloadableEmbedder;
use escurel_embed::{Embedder, ZeroEmbedder};
use escurel_index::{Indexer, IndexerHandle, Migrator};
use escurel_quota::QuotaManager;
use escurel_server::EventAclMode;
use escurel_server::ToolcallDetailMode;
use escurel_server::{
    AlwaysReady, AutonomyLintMode, EmbedderFactory, ReadinessProbe, ServerConfig, ServerHandle,
    WriteAclMode, serve,
};
use escurel_storage::{FsStore, Key, LaneStore};
use tempfile::TempDir;

use crate::auth::{AuthMode, Role, TEST_AUDIENCE, TestIssuer};
use crate::fixtures::FixtureBuilder;
use crate::mcp_client::McpTestClient;

/// Open knobs for [`EscurelProcess::spawn`]. Additive only.
///
/// Per `docs/spec/dx.md` §"Stability and versioning", the shape of
/// `ConfigOverrides` is *not* semver-stable — new server knobs
/// land here additively. Today's knobs cover the cross-cutting
/// dependencies a test needs to pin: quota manager, tenant store,
/// CRDT backend, readiness probe, and indexer presence.
#[derive(Default, Clone)]
pub struct ConfigOverrides {
    /// The remote store mirror. `None` (the default) mirrors nothing. A test
    /// that sets it also hands in an `indexer` whose lane store is wrapped in
    /// `SequencedLaneStore` with the mirror's scope.
    pub mirror: Option<Arc<escurel_mirror::Mirror>>,
    /// The identity directory asked before a store proposal nobody filed is
    /// accepted (`ESCUREL_MIRROR_DIRECTORY_*`). `None`: not asked.
    pub mirror_directory: Option<Arc<dyn escurel_server::store_directory::MembershipDirectory>>,
    /// Per-instance write-ACL enforcement mode. `None` → `Off` (the
    /// production default); write-ACL tests set `Enforce`.
    pub write_acl: Option<WriteAclMode>,
    /// Per-event ACL enforcement mode for the event bus. `None` → `Off`
    /// (the production default); event-ACL tests set `Enforce`.
    pub event_acl: Option<EventAclMode>,
    /// Service roles and their allowed tools, in the `ESCUREL_AUTH_ROLE_TOOLS` syntax
    /// (`role=tool,tool;role=tool`). `None` → no restricted role.
    pub role_tools: Option<String>,
    /// Roles whose draft calls require a signed run (`ESCUREL_AUTH_ROLE_REQUIRES_RUN`).
    pub role_requires_run: Option<String>,
    /// `ESCUREL_SKILL_ADMIN_GROUPS` (`None` = the product default, `escurel:admin` only).
    pub skill_admin_groups: Option<String>,
    /// What a run's recorded tool calls keep beyond sizes. `None` → the
    /// production default (`Summary`).
    pub toolcall_detail: Option<ToolcallDetailMode>,
    /// Write-time enforcement mode for the skill-page `autonomy:` lint.
    /// `None` → `Off` (the production default): `validate` still reports an
    /// unrecognised value, `update_page` still writes it.
    pub autonomy_lint: Option<AutonomyLintMode>,
    /// Outbound-call policy for remote (`openapi`/`mcp`) backends. `None` → the STRICT production
    /// default (https, public addresses only); the many tests whose upstream is a loopback server
    /// set `allow_loopback`.
    pub egress: Option<escurel_server::egress::EgressPolicy>,
    /// Value returned by `GET /version`. Defaults to
    /// `"0.0.0-test"`.
    pub gateway_version: Option<String>,
    /// Replace the default `AlwaysReady` probe surfaced at
    /// `/readyz` + `/healthz`. Tests for the health surface
    /// install a probe that flips one component to down.
    pub readiness: Option<Arc<dyn ReadinessProbe>>,
    /// Install a `QuotaManager`. When `None` no rate / session
    /// limits are enforced.
    pub quota: Option<Arc<QuotaManager>>,
    /// Install a `TenantStore`. Required to exercise the admin
    /// tenant-CRUD surface; CRUD calls return
    /// `failed_precondition` when absent.
    pub tenant_store: Option<Arc<dyn TenantStore>>,
    /// Expose this fixture tenant's canonical Markdown through the admin export surface.
    /// Off by default so unrelated tests keep their own store wiring.
    pub fixture_tenant_export: bool,
    /// Install a `CrdtBackend`. Required to exercise the live
    /// session tools (`open_session`/`apply_op`/`close_session`)
    /// and the WS attach paths.
    pub crdt_backend: Option<Arc<dyn CrdtBackend>>,
    /// Boot a real `DuckdbCrdtBackend` on a per-spawn tempdir, the way the
    /// **binary always does** for the single-file store.
    ///
    /// This exists because the harness default (`false`, no backend) is not a
    /// smaller version of production — it is a *different contract*. With no
    /// backend the whole monotonic-version subsystem is absent: `expand` omits
    /// `version`, `update_page` reports a constant `new_version: "v1"`, and
    /// `base_version` is not compared at all. A consumer that harnesses against
    /// the default therefore exercises an optimistic-concurrency guard that
    /// cannot fire, and its suite goes green over a live data-loss path (found
    /// downstream in Heron: approving a proposal against a page that had moved
    /// clobbered the concurrent change, with every assertion passing).
    ///
    /// Prefer this to hand-rolling `crdt_backend`: it runs the migrations and
    /// keeps the tempdir alive for the process's lifetime, which is the part
    /// consumers get wrong. Ignored when `crdt_backend` is already `Some`.
    pub live_crdt: bool,
    /// #246: enable the opt-in `page-edited` event on out-of-band writes.
    pub emit_edit_events: bool,
    /// `ESCUREL_RUN_PROGRESS_KEEP` for this gateway; `None` = the default (50).
    pub run_progress_keep: Option<usize>,
    /// How long a graceful stop waits for in-flight requests (`None` → the 25 s default).
    pub shutdown_drain: Option<std::time::Duration>,
    /// Replace the auto-built default indexer with a test-owned
    /// `Arc<Indexer>`. When `Some`, the support crate does *not*
    /// allocate its own tempdirs for the markdown lane / DuckDB
    /// file — the test is responsible for keeping them alive
    /// alongside the `EscurelProcess`. Mutually exclusive with
    /// `disable_indexer`.
    pub indexer: Option<Arc<Indexer>>,
    /// Skip building the default indexer; the gateway runs with
    /// `indexer = None`. Live-session-only tests use this so the
    /// HNSW autoload gotcha never bites (see
    /// `docs/notes/discovered/2026-05-24-duckdb-second-connection-stale.md`).
    pub disable_indexer: bool,
    /// Install a hot-swappable embedder seam wired to the
    /// `embedding_reload` admin RPC. Paired with `embedder_factory`
    /// — both must be `Some` for the RPC to do anything other than
    /// return `failed_precondition`. Tests for the degraded-start /
    /// reload path pass a real `ReloadableEmbedder` (typically built
    /// via `ReloadableEmbedder::degraded(dim)`) plus a factory.
    pub embedder_reload: Option<Arc<ReloadableEmbedder>>,
    /// On-demand rebuild closure for the `embedding_reload` admin
    /// RPC. See [`EmbedderFactory`]; paired with `embedder_reload`.
    pub embedder_factory: Option<EmbedderFactory>,
    /// Serve a built static demo bundle at `/` (Flutter web
    /// `build/web`). `Some` exercises the gateway's `ServeDir`
    /// fallback + SPA index routing; `None` (default) keeps the
    /// bare-API behaviour (unknown path → 404).
    pub demo_dir: Option<std::path::PathBuf>,
    /// Request-body limit of `POST /mcp` in bytes; `None` keeps the 16 MiB default.
    pub mcp_max_body_bytes: Option<usize>,
    /// Default MCP tool profile (`ESCUREL_MCP_TOOL_PROFILE`); `None` keeps `Full`.
    pub mcp_tool_profile: Option<escurel_server::ToolProfile>,
    /// Request-body limit of `POST /ingest/upload` in bytes; `None` keeps the 16 MiB default.
    pub ingest_max_body_bytes: Option<usize>,
    /// Outbound capture webhook URL. `Some` exercises the
    /// fire-and-forget POST `capture_event` fires on a new inbox item;
    /// `None` (default) disables it.
    pub webhook_url: Option<String>,
    /// Shared secret for the outbound capture webhook. When `Some`, the
    /// gateway HMAC-SHA256-signs the POST body and sends it as
    /// `X-Escurel-Webhook-Signature: sha256=<hex>`. `None` (default)
    /// leaves the POST unsigned.
    pub webhook_secret: Option<String>,
    /// `ESCUREL_SCHEDULE_WEBHOOK_SECRET` (#827): mounts `POST /hooks/schedule/<skill>`.
    pub schedule_webhook_secret: Option<String>,
    /// Shared secret signing/verifying skill packs
    /// (production `ESCUREL_PACK_SECRET`). `None` (default) keeps the
    /// pack surface off — `export_pack` refuses fail-closed.
    pub pack_secret: Option<String>,
    /// Per-tenant secret keying the async-operation idempotency slug
    /// (production `ESCUREL_OPERATION_SLUG_SECRET`, async-ops Phase-4 F-4).
    /// `None` (default) → the slug degrades to a peer-computable hash.
    pub operation_slug_secret: Option<String>,
    /// JWT claim the verifier reads the subject's group memberships from
    /// (production `ESCUREL_AUTH_GROUPS_CLAIM`; e.g. `triton_sender_groups`
    /// in the Triton-fronted topology). `None` keeps the default (`roles`).
    /// The TestIssuer's mint helpers are claim-aware: they emit the groups
    /// under BOTH `roles` and this claim, so admin projection and existing
    /// principals keep working when the knob is set.
    pub groups_claim: Option<String>,
    /// Additional trusted issuers beyond whatever [`crate::AuthMode`]
    /// configures, each `(issuer_url, jwks_url)` — the deployed shape where
    /// one Escurel also trusts Triton's (or another service's) signer.
    /// Requires an auth mode with a verifier (not `Disabled`).
    pub extra_issuers: Vec<(String, String)>,
    /// The trusted issuer that is a chat bridge (production
    /// `ESCUREL_AUTH_BRIDGE_ISSUER`): every token verified against it is
    /// restricted. Pair with an [`crate::ExtraIssuer::start_with_own_key`] in
    /// `extra_issuers` and its kid in [`Self::bridge_kids`].
    pub bridge_issuer: Option<String>,
    /// Key ids the bridge entry is pinned to (production
    /// `ESCUREL_AUTH_BRIDGE_KID`).
    pub bridge_kids: Vec<String>,
    /// `mint_user_token` (#830): the principal template and the group-directory
    /// lookups, usually [`crate::bridge_mint`] over [`crate::DirectoryStandIn`]s. Needs `signing`.
    /// With no `egress` override the harness then allows loopback calls, so
    /// the gateway can reach the stand-in.
    pub bridge_mint: Option<escurel_server::group_directory::BridgeMintConfig>,
    /// The gateway's claim boot grace (`ESCUREL_EVENT_CLAIM_BOOT_GRACE_SECS`);
    /// `None` = the production default.
    pub event_claim_boot_grace: Option<std::time::Duration>,
    /// Boot the gateway in ducklake-reader mode (DuckLake PR 6): the
    /// mutating tool surface and the chat/CRDT/session/event tool
    /// surface are rejected with a typed JSON-RPC error. `false`
    /// (default) is every other test — a writer or a health-only
    /// gateway.
    pub reader_mode: bool,
    /// Give the gateway a signing identity on the test issuer's own key
    /// (workbench backend P2-6): `mint_agent_token` then mints tokens the
    /// gateway's verifier accepts. Requires `AuthMode::TestIssuer`.
    pub signing: bool,
    /// How often the gateway sweeps gateway-minted runs for expiry (P2-6);
    /// `None` = the production default. Run transcripts are swept on the
    /// same tick.
    pub minted_run_sweep: Option<std::time::Duration>,
    /// How long run transcripts are kept (#822); `None` = forever (a test
    /// gateway keeps everything unless the test asks).
    pub run_transcript_retention: Option<std::time::Duration>,
    /// How often the BM25 index is rebuilt when stale (#868); `None` (the test
    /// default) = only at boot, as before, unless the test asks.
    pub fts_refresh: Option<std::time::Duration>,
    /// Attach a DuckLake so `state.lake` is `Some` — otherwise always
    /// `None` (see `serve`'s `ServerConfig` construction). Tests for
    /// lake-durability behavior (#567: `/ingest/upload`'s synchronous
    /// publish) need this; a test-owned `indexer` alone isn't enough
    /// since `state.lake` is a separate field the ingest/write-tool
    /// handlers read directly, not derived from the indexer.
    pub lake: Option<escurel_index::snapshot::LakeConfig>,
    /// Optional DuckDB VFS / URI artifact-ingestion policy override.
    pub vfs_ingest: Option<escurel_server::vfs_ingest::VfsIngestConfig>,
    /// Baked DuckDB extensions to `LOAD` on the default indexer connection —
    /// absolute `.duckdb_extension` paths, the harness equivalent of production
    /// `ESCUREL_INDEX_EXTENSIONS`. When non-empty the default connection is
    /// opened with `allow_unsigned_extensions` (locally-built extensions are
    /// unsigned), so a fleet test can bake e.g. `anofox_inventory` and reach it
    /// through a curator query page. Empty (default) ⇒ no extensions.
    /// Ignored when `indexer` is `Some` (the test owns that connection).
    pub index_extensions: Vec<String>,
}

impl std::fmt::Debug for ConfigOverrides {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfigOverrides")
            .field("write_acl", &self.write_acl)
            .field("event_acl", &self.event_acl)
            .field("toolcall_detail", &self.toolcall_detail)
            .field("gateway_version", &self.gateway_version)
            .field("readiness_overridden", &self.readiness.is_some())
            .field("quota_overridden", &self.quota.is_some())
            .field("tenant_store_overridden", &self.tenant_store.is_some())
            .field("crdt_backend_overridden", &self.crdt_backend.is_some())
            .field("live_crdt", &self.live_crdt)
            .field("indexer_overridden", &self.indexer.is_some())
            .field("disable_indexer", &self.disable_indexer)
            .field(
                "embedder_reload_overridden",
                &self.embedder_reload.is_some(),
            )
            .field(
                "embedder_factory_overridden",
                &self.embedder_factory.is_some(),
            )
            .field("reader_mode", &self.reader_mode)
            .field("lake_overridden", &self.lake.is_some())
            .field("index_extensions", &self.index_extensions)
            .finish()
    }
}

/// Top-level options passed to [`EscurelProcess::spawn`]. `Default`
/// is a no-auth, no-fixtures, default-version gateway — useful for
/// smoke tests that only exercise the dispatcher.
#[derive(Default)]
pub struct Opts {
    pub auth: AuthMode,
    pub fixtures: Option<FixtureBuilder>,
    pub config_overrides: ConfigOverrides,
}

/// Running Escurel gateway, ready to accept HTTP (MCP + WS) traffic.
///
/// Carries owned tempdirs + (optionally) the mock OIDC issuer so
/// the process is fully self-contained: when the `EscurelProcess`
/// is dropped, the server tasks, the listener, the JWKS server,
/// and the on-disk state all go away together.
pub struct EscurelProcess {
    base_url: String,
    // Full `http://<addr>/metrics` URL for the dedicated metrics
    // listener (a random port in tests). `None` only when metrics
    // were disabled.
    metrics_url: Option<String>,
    handle: Option<ServerHandle>,
    issuer: Option<TestIssuer>,
    // Pre-built MCP-over-HTTP client for the default tenant ("acme").
    // `Client::connect` is cheap (no network round-trip — the first
    // request is what dials), so this is just a typed handle carrying
    // the base URL + bearer; `client()` hands out clones of it.
    default_client: Client,
    // Shared handle on the same indexer the gateway uses, for
    // fixture seeding without paying the auth/quota gate. The
    // gateway's `update_page` tool calls
    // `indexer.update_page(...)` directly, so seeding through
    // this handle is semantically identical to the public write
    // path — what the spec's "Fixture/seeding façade" promises.
    // `None` when the gateway was spawned with
    // `disable_indexer = true`; seeding falls back to the
    // gateway's MCP `update_page` tool in that case (and tests
    // that disable the indexer should not declare fixtures).
    indexer: Option<Arc<Indexer>>,
    // Companion handle on the LaneStore the default indexer
    // was built against. We mirror each seeded markdown body
    // here so the `audit()` drift surface in `escurel-admin`
    // (markdown ↔ DuckDB consistency) sees the same set of
    // pages on both sides — without this, fixture seeding via
    // the indexer alone would surface every page as
    // `indexed_but_no_markdown`. `None` when the caller passed
    // in a custom indexer; their seeding is theirs to mirror.
    default_lane_store: Option<Arc<dyn LaneStore>>,
    // Tenant string the default indexer is bound to, used to
    // construct `Key`s when mirroring seeds into
    // `default_lane_store`.
    default_tenant: String,
    // Owned for the lifetime of the process so the tempdirs stay
    // alive until shutdown / Drop. Both are `None` when the
    // caller injected an external indexer via
    // `ConfigOverrides::indexer` (or disabled the indexer entirely
    // with `disable_indexer`) — the test owns the underlying state
    // in those cases.
    _store_dir: Option<TempDir>,
    _db_dir: Option<TempDir>,
    /// Home of the `live_crdt` backend's DuckDB file. `None` unless
    /// [`ConfigOverrides::live_crdt`] built one.
    _crdt_dir: Option<TempDir>,
}

impl std::fmt::Debug for EscurelProcess {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EscurelProcess")
            .field("base_url", &self.base_url)
            .finish_non_exhaustive()
    }
}

impl EscurelProcess {
    /// Filesystem root used by the disposable fixture gateway, when it owns one.
    pub fn fixture_store_dir(&self) -> Option<&std::path::Path> {
        self._store_dir.as_ref().map(TempDir::path)
    }

    /// Bind a fresh gateway and (optionally) replay `opts.fixtures`
    /// through the public write path before returning.
    ///
    /// Invariants per `docs/spec/dx.md` §"Test-process façade":
    ///
    /// 1. The listener is bound when `spawn` returns — there is no
    ///    race between `spawn` resolving and the first request
    ///    succeeding.
    /// 2. Each call gets its own port + tempdirs, so concurrent
    ///    `cargo test` workers don't collide.
    /// 3. `AuthMode::TestIssuer` stands up an ephemeral JWKS
    ///    server (wiremock under the hood) and an RSA keypair
    ///    that this `EscurelProcess` owns; signing material does
    ///    not leak across spawns.
    pub async fn spawn(opts: Opts) -> Self {
        let overrides = opts.config_overrides;
        assert!(
            !(overrides.disable_indexer && overrides.indexer.is_some()),
            "ConfigOverrides::disable_indexer is mutually exclusive with ConfigOverrides::indexer"
        );

        // 1. Per-spawn tempdirs for the markdown lane and the
        //    DuckDB file when we're building the default indexer.
        //    When the caller supplied their own indexer (or
        //    disabled it), the tempdirs are theirs to own.
        // The single tenant this harness serves. The gateway enforces a hard
        // tenant boundary (a token for any other tenant is rejected 403), so
        // the served tenant, the seeded fixtures, and the minted tokens must
        // all agree. Priority: a supplied custom indexer's own tenant, else the
        // (single) tenant the fixtures declare, else the `"acme"` default.
        let served_tenant: String = if let Some(custom) = &overrides.indexer {
            custom.tenant().to_owned()
        } else {
            opts.fixtures
                .as_ref()
                .and_then(sole_fixture_tenant)
                .unwrap_or_else(|| "acme".to_owned())
        };

        let (store_dir, db_dir, indexer, default_lane_store) =
            if let Some(custom) = overrides.indexer.clone() {
                (None, None, Some(custom), None)
            } else if overrides.disable_indexer {
                (None, None, None, None)
            } else {
                let store_dir = TempDir::new().expect("tempdir for store");
                let db_dir = TempDir::new().expect("tempdir for duckdb");
                let (indexer, store) = build_indexer(
                    &store_dir,
                    &db_dir,
                    &served_tenant,
                    &overrides.index_extensions,
                );
                // Match production: every served tenant ships the
                // mandatory `escurel` meta-skill (locked decision 3).
                // Done here rather than in the sync `build_indexer`
                // because it's an async write through the indexer.
                indexer
                    .ensure_system_skills()
                    .await
                    .expect("escurel-test-support: ensure system skills");
                (Some(store_dir), Some(db_dir), Some(indexer), Some(store))
            };

        // 1b. The live-CRDT backend, when asked for. Its own DuckDB file
        //     rather than the indexer's: the binary shares one instance via a
        //     second connection cloned inside `SingleFileStore::open`, which
        //     is not reachable from here, and a second `Connection::open` on
        //     the SAME file would be a separate instance that clobbers the
        //     indexer's writes on checkpoint. A separate file is what every
        //     in-repo CRDT test already does.
        let (crdt_dir, live_backend) = if overrides.crdt_backend.is_some() || !overrides.live_crdt {
            (None, None)
        } else {
            let dir = TempDir::new().expect("tempdir for the live CRDT backend");
            let conn =
                Connection::open(dir.path().join("crdt.duckdb")).expect("open per-spawn crdt db");
            Migrator::up(&conn).expect("crdt duckdb migrations");
            let backend: Arc<dyn CrdtBackend> = Arc::new(escurel_crdt::DuckdbCrdtBackend::new(
                Arc::new(tokio::sync::Mutex::new(conn)),
            ));
            (Some(dir), Some(backend))
        };

        // 2. Resolve the auth mode. TestIssuer brings up wiremock
        //    + an RSA keypair and threads them into an
        //    `OidcVerifier`. External points the verifier at the
        //    caller's URLs. Disabled leaves `verifier = None`.
        //    `overrides.groups_claim` + `overrides.extra_issuers` apply on
        //    top of whatever the mode configures.
        assert!(
            !(matches!(opts.auth, AuthMode::Disabled)
                && (overrides.groups_claim.is_some() || !overrides.extra_issuers.is_empty())),
            "ConfigOverrides::groups_claim / extra_issuers require an auth mode with a verifier \
             (AuthMode::Disabled installs none)"
        );
        let (cfg, issuer) = match &opts.auth {
            AuthMode::Disabled => (None, None),
            AuthMode::TestIssuer => {
                let issuer =
                    TestIssuer::start_with_groups_claim(overrides.groups_claim.clone()).await;
                let cfg = OidcConfig::new(issuer.issuer_url.clone(), TEST_AUDIENCE.to_owned())
                    .with_jwks_uri(issuer.jwks_url.clone());
                (Some(cfg), Some(issuer))
            }
            AuthMode::External {
                issuer_url,
                jwks_url,
            } => {
                let cfg = OidcConfig::new(issuer_url.clone(), TEST_AUDIENCE.to_owned())
                    .with_jwks_uri(jwks_url.clone());
                (Some(cfg), None)
            }
            AuthMode::ExternalMulti { issuers } => {
                let (primary_iss, primary_jwks) = issuers
                    .first()
                    .expect("AuthMode::ExternalMulti requires at least one issuer");
                let mut cfg = OidcConfig::new(primary_iss.clone(), TEST_AUDIENCE.to_owned())
                    .with_jwks_uri(primary_jwks.clone());
                for (iss, jwks) in &issuers[1..] {
                    cfg = cfg.with_additional_issuer(iss.clone(), Some(jwks.clone()));
                }
                (Some(cfg), None)
            }
        };
        let verifier = cfg.map(|mut cfg| {
            if let Some(claim) = &overrides.groups_claim {
                cfg = cfg.with_groups_claim(claim.clone());
            }
            for (iss, jwks) in &overrides.extra_issuers {
                cfg = cfg.with_additional_issuer(iss.clone(), Some(jwks.clone()));
            }
            if let Some(issuer) = &overrides.bridge_issuer {
                cfg = cfg
                    .with_bridge_issuer(issuer.clone())
                    .with_bridge_tenant(served_tenant.clone());
            }
            for kid in &overrides.bridge_kids {
                cfg = cfg.with_bridge_kid(kid.clone());
            }
            // As the production config does: a minting gateway honours bridge turns under its own
            // signing identity only (the test issuer's key, below).
            if overrides.signing
                && overrides.bridge_mint.is_some()
                && let Some(issuer) = &issuer
            {
                let (_, kid) = issuer.signing_material();
                cfg = cfg.with_minting_identity(issuer.issuer_url.clone(), kid);
            }
            Arc::new(OidcVerifier::new(cfg))
        });

        // 3. Boot the server. Bound port returned in `local_addr`
        //    *before* the join handle starts polling — so `spawn`
        //    is race-free against the first request.
        let version = overrides
            .gateway_version
            .clone()
            .unwrap_or_else(|| "0.0.0-test".to_owned());
        let readiness = overrides
            .readiness
            .clone()
            .unwrap_or_else(|| Arc::new(AlwaysReady) as Arc<dyn ReadinessProbe>);
        let signer = if overrides.signing {
            let issuer_ref = issuer
                .as_ref()
                .expect("ConfigOverrides.signing requires AuthMode::TestIssuer");
            let (pem, kid) = issuer_ref.signing_material();
            Some(Arc::new(
                escurel_auth::Signer::build(
                    issuer_ref.issuer_url.clone(),
                    TEST_AUDIENCE.to_owned(),
                    served_tenant.clone(),
                    Some(kid.to_owned()),
                    &pem,
                )
                .expect("test signer"),
            ))
        } else {
            None
        };
        let cfg = ServerConfig {
            signer,
            minted_run_sweep: overrides.minted_run_sweep,
            // The PRODUCT default is `enforce`; a test gateway stays open unless the test asks, because
            // most fixtures write public (no-owner) instances through a non-admin agent token, which
            // `enforce` refuses by design. A test of the gate passes `Some(WriteAclMode::Enforce)`
            // (or `Some(WriteAclMode::default())` to pin the shipped default).
            write_acl: overrides.write_acl.unwrap_or(WriteAclMode::Off),
            event_acl: overrides.event_acl.unwrap_or_default(),
            skill_write_policy: overrides
                .skill_admin_groups
                .as_deref()
                .map(|raw| {
                    escurel_index::SkillWritePolicy::parse(raw)
                        .expect("ConfigOverrides.skill_admin_groups")
                })
                .unwrap_or_default(),
            role_tools: overrides
                .role_tools
                .as_deref()
                .map(|raw| {
                    escurel_server::role_gate::RoleTools::parse(raw)
                        .expect("ConfigOverrides.role_tools")
                })
                .unwrap_or_default()
                .with_required_runs(overrides.role_requires_run.as_deref().unwrap_or_default())
                .expect("ConfigOverrides.role_requires_run"),
            bridge_chat_skill: escurel_types::bridge::DEFAULT_CHAT_SKILL.to_owned(),
            toolcall_detail: overrides.toolcall_detail.unwrap_or_default(),
            autonomy_lint: overrides.autonomy_lint.unwrap_or_default(),
            // Tests keep their directory-connector fixtures in temp dirs, so the default policy of a
            // TEST gateway exposes the temp dir (a production gateway exposes nothing until the
            // operator sets ESCUREL_SQL_FILE_DIRS). A test of the confinement passes its own policy.
            egress: overrides
                .egress
                .unwrap_or_else(|| escurel_server::egress::EgressPolicy {
                    sql_file_dirs: vec![std::env::temp_dir()],
                    allow_loopback: overrides.bridge_mint.is_some()
                        || overrides.webhook_url.is_some(),
                    ..Default::default()
                }),
            bridge_mint: overrides.bridge_mint.clone(),
            listen: "127.0.0.1:0".to_owned(),
            version,
            readiness,
            served_tenant: Some(served_tenant.clone()),
            // The gateway takes the indexer behind the hot-swap seam;
            // tests keep handing a plain `Arc<Indexer>` and we wrap it
            // as a fixed (never-swapped) handle.
            indexer: indexer.clone().map(IndexerHandle::fixed),
            mirror: overrides.mirror.clone(),
            mirror_directory: overrides.mirror_directory.clone(),
            mirror_sync: None,
            verifier,
            quota: overrides.quota.clone(),
            // #247: tests start un-suspended; a test flips it via tenant_update.
            tenant_suspended: Arc::new(std::sync::atomic::AtomicBool::new(false)),
            emit_edit_events: overrides.emit_edit_events,
            run_progress_keep: overrides.run_progress_keep.unwrap_or(50),
            run_transcript_retention: overrides.run_transcript_retention,
            fts_refresh: overrides.fts_refresh,
            shutdown_drain: overrides
                .shutdown_drain
                .unwrap_or(escurel_server::DEFAULT_SHUTDOWN_DRAIN),
            event_claim_boot_grace: overrides
                .event_claim_boot_grace
                .unwrap_or(escurel_server::DEFAULT_EVENT_CLAIM_BOOT_GRACE),
            tenant_store: overrides.tenant_store.clone().or_else(|| {
                overrides.fixture_tenant_export.then(|| {
                    let root = store_dir
                        .as_ref()
                        .expect("fixture export needs store")
                        .path()
                        .join("tenants");
                    Arc::new(FsTenantStore::new(root)) as Arc<dyn TenantStore>
                })
            }),
            crdt_backend: overrides.crdt_backend.clone().or(live_backend),
            embedder_reload: overrides.embedder_reload.clone(),
            embedder_factory: overrides.embedder_factory.clone(),
            demo_dir: overrides.demo_dir.clone(),
            mcp_max_body_bytes: overrides
                .mcp_max_body_bytes
                .unwrap_or(escurel_server::DEFAULT_MAX_BODY_BYTES),
            mcp_tool_profile: overrides.mcp_tool_profile.unwrap_or_default(),
            ingest_max_body_bytes: overrides
                .ingest_max_body_bytes
                .unwrap_or(escurel_server::DEFAULT_MAX_BODY_BYTES),
            vfs_ingest: overrides.vfs_ingest.clone().unwrap_or_default(),
            webhook_url: overrides.webhook_url.clone(),
            webhook_secret: overrides.webhook_secret.clone(),
            schedule_webhook_secret: overrides.schedule_webhook_secret.clone(),
            pack_secret: overrides.pack_secret.clone(),
            operation_slug_secret: overrides.operation_slug_secret.clone(),
            // Metrics on their own random port, mirroring production's
            // dedicated listener (production defaults to :9090).
            metrics_listen: Some("127.0.0.1:0".to_owned()),
            reader_mode: overrides.reader_mode,
            // DuckLake publish/GC surface (PR 7): this harness always
            // boots the single-file backend (no attach happens here,
            // unlike EscurelConfig::build's DuckLake branch), so
            // `publish_snapshot`/the synchronous per-write publish
            // still refuse/no-op unless a test explicitly hands in a
            // LakeConfig (`overrides.lake`) pointed at a real lake it
            // set up itself — same "test owns the plumbing" shape as
            // `overrides.indexer`.
            lake: overrides.lake.clone(),
            snapshot_keep: 5,
            last_published_epoch: Arc::new(std::sync::Mutex::new(None)),
        };
        // This harness bypasses `EscurelConfig::build` (constructs
        // `ServerConfig` directly), so there's no earlier-installed
        // guard to hand over — `None` makes `serve` install its own,
        // same as it always did before telemetry init moved into
        // `build`.
        let handle = serve(cfg, None)
            .await
            .expect("escurel-test-support: serve() failed");
        let base_url = format!("http://{}", handle.local_addr);
        let metrics_url = handle
            .metrics_addr
            .map(|addr| format!("http://{addr}/metrics"));

        // Build the default-tenant MCP-over-HTTP client. `connect` is
        // cheap (no network), so `client()` hands out clones of this
        // rather than re-connecting — the surface stays sync, matching
        // `docs/spec/dx.md` §"Test-process façade".
        let default_token = match &issuer {
            Some(i) => i.mint(&served_tenant, Role::Agent),
            None => String::new(),
        };
        let default_client = Client::connect(&base_url, SecretString::from(default_token))
            .await
            .expect("escurel-test-support: Client::connect default tenant");

        let mut process = Self {
            base_url,
            metrics_url,
            handle: Some(handle),
            issuer,
            default_client,
            indexer,
            default_lane_store,
            default_tenant: served_tenant,
            _store_dir: store_dir,
            _db_dir: db_dir,
            _crdt_dir: crdt_dir,
        };

        // 5. Replay fixtures through the public write path. Per
        //    `docs/spec/dx.md` §"Fixture/seeding façade", a
        //    fixture entry is exactly an `update_page` call — no
        //    side-door into the indexer.
        if let Some(builder) = opts.fixtures {
            process.seed(builder).await;
        }

        process
    }

    /// `http://127.0.0.1:<port>` — the HTTP base URL.
    #[must_use]
    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    /// `<base_url>/mcp` — the MCP-over-HTTP endpoint.
    #[must_use]
    pub fn mcp_url(&self) -> String {
        format!("{}/mcp", self.base_url)
    }

    /// `http://127.0.0.1:<port>/metrics` — the dedicated Prometheus
    /// scrape endpoint (a separate listener from the main HTTP app).
    /// `None` only when metrics were disabled for this spawn.
    #[must_use]
    pub fn metrics_url(&self) -> Option<&str> {
        self.metrics_url.as_deref()
    }

    /// `ws://127.0.0.1:<port>/ws` — the WebSocket endpoint for
    /// presence + live attach. Derived from `base_url` so the
    /// test never has to know how the HTTP scheme maps to ws.
    #[must_use]
    pub fn ws_url(&self) -> String {
        let trimmed = self
            .base_url
            .strip_prefix("http://")
            .or_else(|| self.base_url.strip_prefix("https://"))
            .unwrap_or(&self.base_url);
        let scheme = if self.base_url.starts_with("https://") {
            "wss"
        } else {
            "ws"
        };
        format!("{scheme}://{trimmed}/ws")
    }

    /// Mint a fresh bearer token for `tenant` with `role`. Only
    /// valid when [`AuthMode::TestIssuer`] is selected — other
    /// modes panic, because the caller has no business asking the
    /// support crate to sign tokens for a real OIDC realm.
    ///
    /// # Panics
    ///
    /// Panics when the running process was spawned with
    /// `AuthMode::Disabled` or `AuthMode::External`. Tests that
    /// need bearer tokens against an external OIDC must mint them
    /// out-of-band.
    /// The test issuer's URL — the `iss` a minted token must carry.
    ///
    /// # Panics
    ///
    /// Panics unless the process was spawned with [`AuthMode::TestIssuer`].
    #[must_use]
    pub fn issuer_url(&self) -> String {
        self.issuer
            .as_ref()
            .expect("EscurelProcess::issuer_url requires AuthMode::TestIssuer")
            .issuer_url
            .clone()
    }

    /// The test issuer's signing key (PKCS#1 PEM) and `kid`.
    ///
    /// For testing a workload that MINTS its own bearer instead of holding
    /// one: it needs the key the gateway's JWKS verifies against, or the
    /// test proves only that this harness can sign.
    ///
    /// # Panics
    ///
    /// Panics unless the process was spawned with [`AuthMode::TestIssuer`].
    #[must_use]
    pub fn signing_material(&self) -> (String, &'static str) {
        self.issuer
            .as_ref()
            .expect("EscurelProcess::signing_material requires AuthMode::TestIssuer")
            .signing_material()
    }

    pub fn mint_token(&self, tenant: &str, role: Role) -> String {
        let issuer = self.issuer.as_ref().expect(
            "EscurelProcess::mint_token requires AuthMode::TestIssuer; spawned with a different mode",
        );
        issuer.mint(tenant, role)
    }

    /// An OPERATOR bearer (`escurel:operator` + `escurel:admin`): the only credential that may
    /// name a tenant other than its own in the cross-tenant admin tools. Its `tenant` claim is
    /// still checked at the gate, so pass the tenant this instance serves.
    pub fn mint_operator_token(&self, tenant: &str) -> String {
        let issuer = self.issuer.as_ref().expect(
            "EscurelProcess::mint_operator_token requires AuthMode::TestIssuer; spawned with a different mode",
        );
        issuer.mint_operator(tenant)
    }

    /// Like [`Self::mint_token`], but with an explicit `sub` claim — for
    /// per-instance ACL tests where the caller subject is the owning
    /// principal (e.g. a member credential).
    #[must_use]
    pub fn mint_token_with_sub(&self, tenant: &str, role: Role, subject: &str) -> String {
        let issuer = self.issuer.as_ref().expect(
            "EscurelProcess::mint_token_with_sub requires AuthMode::TestIssuer; spawned with a different mode",
        );
        issuer.mint_with_sub(tenant, role, subject)
    }

    /// Mint a bearer that is **acting for** another principal — the per-run
    /// agent token shape (#510): `sub` names the agent, `act.sub` the runner
    /// that delegated to it. Used to prove the gateway records the chain.
    #[must_use]
    pub fn mint_token_acting_as(&self, tenant: &str, subject: &str, actor: &str) -> String {
        let issuer = self.issuer.as_ref().expect(
            "EscurelProcess::mint_token_acting_as requires AuthMode::TestIssuer; spawned with a different mode",
        );
        issuer.mint_acting_as(tenant, subject, actor)
    }

    /// Mint a bearer bound to a run — the per-run agent token shape: `sub`
    /// names the agent, `run_id` / `root_event_id` name the run, `act.sub`
    /// the runner. `role` sets the authority (an agent token is admin in
    /// production today; tests that must not lean on that pass `Role::Agent`).
    #[must_use]
    pub fn mint_token_for_run(
        &self,
        tenant: &str,
        role: Role,
        subject: &str,
        run_id: &str,
        root_event_id: &str,
    ) -> String {
        let issuer = self.issuer.as_ref().expect(
            "EscurelProcess::mint_token_for_run requires AuthMode::TestIssuer; spawned with a different mode",
        );
        issuer.mint_for_run(tenant, role, subject, run_id, root_event_id)
    }

    /// A per-run agent bearer NARROWED to `skill` with `groups` (P3-6), as a
    /// runner under `ESCUREL_RUNNER_AGENT_NARROW` mints it — so a test can
    /// pin what such a token may and may not write.
    pub fn mint_token_narrowed(&self, tenant: &str, skill: &str, groups: &[&str]) -> String {
        let issuer = self.issuer.as_ref().expect(
            "EscurelProcess::mint_token_narrowed requires AuthMode::TestIssuer; spawned with a different mode",
        );
        issuer.mint_narrowed(tenant, skill, groups)
    }

    /// A per-run bearer for the agent profile `agent` (#823) running `skill`,
    /// as a runner mints it — so a test can forge one naming an agent that does
    /// not exist, or pin what an existing agent's scopes refuse.
    pub fn mint_token_for_agent(
        &self,
        tenant: &str,
        agent: &str,
        skill: &str,
        groups: &[&str],
    ) -> String {
        let issuer = self.issuer.as_ref().expect(
            "EscurelProcess::mint_token_for_agent requires AuthMode::TestIssuer; spawned with a different mode",
        );
        issuer.mint_for_agent(tenant, agent, skill, groups)
    }

    /// [`Self::mint_token_for_run`] with the lineage's `trace_id` claim, so a
    /// test can assert the gateway joins the run's trace (P3-3).
    pub fn mint_token_for_run_traced(
        &self,
        tenant: &str,
        role: Role,
        subject: &str,
        run_id: &str,
        root_event_id: &str,
        trace_id: &str,
    ) -> String {
        let issuer = self
            .issuer
            .as_ref()
            .expect("EscurelProcess::mint_token_for_run_traced requires AuthMode::TestIssuer");
        issuer.mint_for_run_traced(tenant, role, subject, run_id, root_event_id, trace_id)
    }

    /// Mint a bearer with an explicit `sub` and arbitrary token groups
    /// in the `roles` claim — for RBAC tests exercising custom token
    /// groups (`moderator`, `team-acme`, …). Set `admin` to also stamp
    /// the `escurel:admin` marker so the verifier projects
    /// [`Role::Admin`].
    #[must_use]
    pub fn mint_token_with_groups(
        &self,
        tenant: &str,
        subject: &str,
        groups: &[&str],
        admin: bool,
    ) -> String {
        let issuer = self.issuer.as_ref().expect(
            "EscurelProcess::mint_token_with_groups requires AuthMode::TestIssuer; spawned with a different mode",
        );
        issuer.mint_with_groups(tenant, subject, groups, admin)
    }

    /// Re-sign `token` (one this process's issuer minted) with `claim` set to
    /// `value` — to add a run claim to a service credential, or move `iat`, and
    /// prove the gateway's reading of the result. `value: null` blanks it.
    #[must_use]
    pub fn resign_token_with_claim(
        &self,
        token: &str,
        claim: &str,
        value: serde_json::Value,
    ) -> String {
        let issuer = self.issuer.as_ref().expect(
            "EscurelProcess::resign_token_with_claim requires AuthMode::TestIssuer; spawned with a different mode",
        );
        issuer.resign_with_extra(token, claim, value)
    }

    /// Typed MCP-over-HTTP client targeting this process's HTTP
    /// listener, pre-loaded with a bearer token minted for the default
    /// `"acme"` tenant. Cheap clone of an already-built client — no
    /// `await` here, matching the sync signature in
    /// `docs/spec/dx.md` §"Test-process façade".
    ///
    /// Tests that need a client for a *different* tenant call
    /// [`Self::client_for`].
    #[must_use]
    pub fn client(&self) -> Client {
        self.default_client.clone()
    }

    /// Typed MCP-over-HTTP client minting a fresh bearer for an
    /// arbitrary tenant + role.
    ///
    /// # Panics
    ///
    /// Panics when the process was spawned with `AuthMode::Disabled`
    /// and the caller asks for a per-tenant token — there is no issuer
    /// to mint one.
    pub async fn client_for(&self, tenant: &str, role: Role) -> Client {
        let token = self
            .issuer
            .as_ref()
            .expect("client_for requires AuthMode::TestIssuer")
            .mint(tenant, role);
        Client::connect(&self.base_url, SecretString::from(token))
            .await
            .expect("Client::connect")
    }

    /// Capture each of `event_ids` in `tenant` as a run's root event, asked for by the subject `requester`.
    /// Separation of duties finds the person who asked for a run from its root, and a per-run token naming a
    /// root the gateway does not hold is refused (`run_root_unavailable`), so a test that mints run tokens
    /// ([`Self::mint_token_for_run`]) seeds their roots first.
    ///
    /// # Panics
    /// When a capture fails, or the process was not spawned with `AuthMode::TestIssuer`.
    pub async fn capture_run_roots(&self, tenant: &str, requester: &str, event_ids: &[&str]) {
        let token = self.mint_token_with_sub(tenant, Role::Admin, requester);
        let client = McpTestClient::new(self.mcp_url(), Some(token));
        for id in event_ids {
            client
                .call_ok(
                    "capture_event",
                    serde_json::json!({ "event_id": id, "label_skill": "run-root", "title": id }),
                )
                .await
                .unwrap_or_else(|e| panic!("capture_run_roots {id}: {e:?}"));
        }
    }

    /// Typed MCP-over-HTTP client targeting `POST /mcp`. Pre-
    /// loaded with a bearer token for the default `"acme"` tenant
    /// when auth is enabled; for `AuthMode::Disabled` no
    /// `Authorization` header is sent.
    #[must_use]
    pub fn mcp_client(&self) -> McpTestClient {
        let bearer = self.issuer.as_ref().map(|i| i.mint("acme", Role::Agent));
        McpTestClient::new(self.mcp_url(), bearer)
    }

    /// Signal graceful shutdown and await both server tasks.
    /// Equivalent to dropping the `EscurelProcess`, but explicit —
    /// tests that need to assert "the port is freed" call this
    /// rather than relying on `Drop` ordering.
    /// The gateway's indexer, to spawn a second gateway over the same data
    /// (`ConfigOverrides::indexer`) — a restart that keeps the tenant's state
    /// and loses the process's memory. `None` when spawned without one.
    pub fn indexer(&self) -> Option<Arc<Indexer>> {
        self.indexer.clone()
    }

    pub async fn shutdown(mut self) {
        if let Some(handle) = self.handle.take() {
            handle.shutdown().await;
        }
    }

    /// Replay every entry in `builder` through the gateway's
    /// `update_page` MCP tool. Per the spec's "Fixture/seeding
    /// façade" §, seeding never bypasses the public write path —
    /// what tests seed is what `update_page` would seed in
    /// production.
    ///
    /// The harness is single-tenant per spawn: the `Indexer` is bound to the
    /// tenant the fixtures declare (via their `.tenant(...)` scope, or the
    /// `"acme"` default), and that same tenant is what `default_tenant` /
    /// `client()` mint for. A `FixtureBuilder` spanning multiple tenants is
    /// unsupported here — only the sole/`"acme"` tenant is served.
    ///
    /// # Panics
    ///
    /// Panics on transport / JSON-RPC failure or a non-`ok`
    /// validation response. Seeding errors in a test fixture
    /// would be far more surprising than a panic.
    async fn seed(&mut self, builder: FixtureBuilder) {
        let entries = builder.into_entries();
        if entries.is_empty() {
            return;
        }
        // Seed through `Indexer::update_page` — the same function
        // the gateway's `update_page` MCP tool calls under the
        // hood (see `tool_update_page` in
        // `crates/escurel-server/src/mcp.rs`). The spec's
        // "Fixture/seeding façade" guarantees what tests seed is
        // what `update_page` would seed in production; using the
        // shared `Arc<Indexer>` honours that contract without
        // debiting the test's quota budget along the way (the
        // gateway's middleware sits *above* this call, not
        // inside it).
        if let Some(indexer) = &self.indexer {
            for entry in entries {
                // Mirror the bytes into the LaneStore first so
                // `Indexer::audit` (markdown-vs-duckdb drift) sees
                // both halves of the seed. The gateway's
                // `update_page` tool today only writes the
                // DuckDB side; the support crate's seed plugs
                // that hole for fixture pages so audit-style
                // assertions in admin-CRUD tests stay clean.
                if let Some(store) = &self.default_lane_store {
                    let key = Key::new(self.default_tenant.as_str(), entry.page_id.clone())
                        .unwrap_or_else(|e| {
                            panic!(
                                "seed: invalid page_id `{}` for tenant `{}`: {e:?}",
                                entry.page_id, entry.tenant
                            )
                        });
                    store
                        .write(&key, Bytes::copy_from_slice(entry.body.as_bytes()))
                        .await
                        .unwrap_or_else(|e| {
                            panic!(
                                "seed: lane_store write `{}` for tenant `{}` failed: {e:?}",
                                entry.page_id, entry.tenant
                            )
                        });
                }
                indexer
                    .update_page(&entry.page_id, &entry.body)
                    .await
                    .unwrap_or_else(|e| {
                        panic!(
                            "seed: update_page `{}` for tenant `{}` failed: {e:?}",
                            entry.page_id, entry.tenant
                        )
                    });
            }
            // A booting server indexes its stored pages and then builds the BM25 index; the seed
            // is written after boot, and the harness keeps the refresh timer off unless a test
            // asks (#868). Build it once here, so a seeded page is in the lexical arm as a page
            // that was there at boot would be.
            indexer.refresh_fts().await.unwrap_or_else(|e| {
                panic!(
                    "seed: refresh_fts for tenant `{}` failed: {e:?}",
                    self.default_tenant
                )
            });
            return;
        }
        // No shared indexer (e.g. `disable_indexer = true`); fall
        // back to the public MCP write path. This is mostly a
        // safety net — tests that disable the indexer should not
        // be declaring fixtures.
        let mcp = self.mcp_client();
        for entry in entries {
            let result = mcp
                .call(
                    "update_page",
                    serde_json::json!({ "page_id": entry.page_id, "content": entry.body }),
                )
                .await
                .unwrap_or_else(|e| {
                    panic!(
                        "seed: update_page `{}` for tenant `{}` failed: {e:?}",
                        entry.page_id, entry.tenant
                    )
                });
            let ok = result
                .get("ok")
                .and_then(serde_json::Value::as_bool)
                .unwrap_or(false);
            assert!(
                ok,
                "seed: update_page `{}` returned ok=false: {result:?}",
                entry.page_id
            );
        }
    }
}

impl Drop for EscurelProcess {
    fn drop(&mut self) {
        // Best-effort: if `shutdown()` wasn't called explicitly,
        // signal the server tasks anyway. The drop runs on whatever
        // runtime context the caller is in — usually a tokio
        // worker. We *don't* `block_on(handle.shutdown())` because
        // dropping from within an async context would risk a
        // runtime-within-runtime panic; instead we send the
        // shutdown signal and let the spawned tasks finish on the
        // runtime's own schedule.
        if let Some(handle) = self.handle.take() {
            // Use the explicit `shutdown` path on a spawned task
            // when a runtime is reachable; otherwise just drop the
            // handle (the channels close and the tasks unwind).
            if tokio::runtime::Handle::try_current().is_ok() {
                let h = tokio::spawn(async move {
                    handle.shutdown().await;
                });
                // We don't await the JoinHandle here — Drop must
                // not block — but the spawn ensures the server
                // tasks see the shutdown signal promptly.
                drop(h);
            } else {
                drop(handle);
            }
        }
    }
}

fn build_indexer(
    store_dir: &TempDir,
    db_dir: &TempDir,
    tenant: &str,
    index_extensions: &[String],
) -> (Arc<Indexer>, Arc<dyn LaneStore>) {
    let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
    let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
    let db_path = db_dir.path().join("escurel.duckdb");
    // Unsigned load must be permitted at OPEN time for a locally-built
    // extension, so open with the allow-unsigned config whenever the test bakes
    // one (mirrors production `ESCUREL_ALLOW_UNSIGNED_EXTENSIONS`).
    let conn = if index_extensions.is_empty() {
        Connection::open(&db_path).expect("open per-spawn duckdb")
    } else {
        let config = duckdb::Config::default()
            .allow_unsigned_extensions()
            .expect("allow-unsigned config");
        Connection::open_with_flags(&db_path, config).expect("open per-spawn duckdb (unsigned)")
    };
    Migrator::up(&conn).expect("duckdb migrations");
    Migrator::load_extension_paths(&conn, index_extensions).expect("load baked extensions");
    // The harness is single-tenant per spawn: the Indexer, the seeded fixtures,
    // and the minted tokens all share `tenant` (derived from the fixture's
    // `.tenant(...)` scope, or the "acme" default). The gateway enforces this
    // boundary, so the three must agree.
    let indexer = Arc::new(
        Indexer::new(Arc::clone(&store), embedder, conn, tenant).expect("Indexer construction"),
    );
    (indexer, store)
}

/// The one tenant the builder declares (via its `.tenant(...)` scopes, even
/// when a scope seeds no pages), or `None` when it declares none (the caller
/// then falls back to the `"acme"` default).
///
/// **Panics** when the builder declares more than one distinct tenant: a single
/// instance enforces a hard one-instance-one-tenant boundary, so a multi-tenant
/// fixture cannot be served faithfully — silently collapsing it to one tenant
/// would make a `client_for(other)` mysteriously 403. Split such fixtures across
/// separate `EscurelProcess` spawns (one per tenant) instead.
fn sole_fixture_tenant(builder: &FixtureBuilder) -> Option<String> {
    let mut distinct: Vec<&str> = builder
        .declared_tenants
        .iter()
        .map(String::as_str)
        .collect();
    distinct.sort_unstable();
    distinct.dedup();
    match distinct.as_slice() {
        [] => None,
        [one] => Some((*one).to_owned()),
        many => panic!(
            "escurel-test-support: this harness serves exactly one tenant, but the \
             FixtureBuilder declares {} distinct tenants ({many:?}). A single instance \
             enforces a hard one-instance-one-tenant boundary — split the fixtures \
             across separate EscurelProcess spawns (one per tenant).",
            many.len()
        ),
    }
}
