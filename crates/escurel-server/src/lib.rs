//! HTTP gateway for Escurel.
//!
//! The gateway ships the substrate-aligned health surface —
//! `/healthz`, `/readyz`, `/version`, `/metrics` — the
//! MCP-over-HTTP dispatcher on `POST /mcp`, and the WebSocket
//! scaffolding on `GET /ws`.
//! The WS endpoint authenticates the upgrade with the same
//! [`OidcVerifier`][escurel_auth::OidcVerifier] used by HTTP,
//! occupies a session slot on the per-tenant
//! [`QuotaManager`][escurel_quota::QuotaManager], and dispatches
//! the presence + search-subscribe frames defined in
//! `docs/spec/protocol.md §WebSocket framing`. The live CRDT
//! frames (`hello`/`session`, `op`/`op_ack`) are stubbed with a
//! typed error and land in M4.
//!
//! All four endpoints match the substrate-platform skill's
//! runtime contract verbatim:
//!
//! - `/healthz` — dependency-free liveness, always `200 OK`,
//!   body `OK`.
//! - `/readyz` — `200 OK` only when every probed dependency
//!   (LaneStore, Indexer, Embedder) reports up; `503 SERVICE
//!   UNAVAILABLE` otherwise.
//! - `/version` — `200 OK`, body = the `VERSION` env var at
//!   process start.
//! - `/metrics` — Prometheus text exposition. Wired through
//!   `escurel-obs::Metrics` (PR M5.1b): the dispatcher debits
//!   `escurel_requests_total{route, status}` on every accepted
//!   request, the latency histogram is observed in the same
//!   place, and `escurel_up` flips to `1` at `serve()` start.
//!   The OTLP trace exporter is opt-in via
//!   `ESCUREL_OBSERVABILITY_OTLP_ENDPOINT` (or the deprecated
//!   `ESCUREL_OTLP_ENDPOINT`); when unset traces are a no-op.

// The single `tools_list_payload` `json!` literal enumerates the whole MCP
// tool surface; each added tool deepens the macro's recursive expansion.
// The provenance-graph tools (ADR-0010) pushed it past the default 128.
#![recursion_limit = "256"]

mod auth_gate;
pub mod boot_progress;
mod bridge_gate;
pub mod config;
pub mod config_keys;
mod config_probe;
pub mod credential_policy;
pub mod egress;
pub mod embedding_probe;
mod event_claims;
pub mod group_directory;
mod health;
mod live_dispatch;
pub mod local_mode;
pub mod local_watch;
mod mcp;
mod mirror_write;
pub mod pack;
pub mod rate_limit;
mod remote_backend;
mod remote_rows;
pub mod role_gate;
pub(crate) mod schedule_hook;
pub mod secret_policy;
pub mod selfpack;
mod server;
mod session;
pub mod snapshot_publish;
pub mod snapshot_refresh;
mod sql_rows;
pub mod store_check;
pub mod store_directory;
pub mod teams_verify;
mod tenant_archive;
pub mod vfs_ingest;
mod webhook;
mod write_back;
mod write_back_sql;
mod ws;

pub use config::{BootedServer, ConfigError, EscurelConfig};
pub use health::{
    AlwaysReady, PeerSyncStatus, ReadinessProbe, ReadinessReport, WatchConflict, WatchError,
    WatchStatus,
};
pub use mcp::ToolProfile;
#[doc(hidden)]
pub use mirror_write::IndexerWorkingCopy;
pub use server::{
    AutonomyLintMode, DEFAULT_EVENT_CLAIM_BOOT_GRACE, DEFAULT_MAX_BODY_BYTES,
    DEFAULT_SHUTDOWN_DRAIN, EmbedderFactory, EventAclMode, ServerConfig, ServerError, ServerHandle,
    ToolcallDetailMode, WriteAclMode, serve,
};
