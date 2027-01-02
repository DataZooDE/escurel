//! MCP-over-HTTP dispatcher: receives JSON-RPC 2.0 requests on
//! `POST /mcp`, routes the agent-facing read tools to `Indexer`
//! methods, returns JSON-RPC 2.0 responses.
//!
//! Wire shape follows `docs/spec/protocol.md §MCP-over-HTTP framing`
//! verbatim:
//!
//! ```jsonc
//! // request
//! { "jsonrpc": "2.0", "id": 1, "method": "tools/call",
//!   "params": { "name": "search", "arguments": { "q": "...", "k": 10 } } }
//! // response
//! { "jsonrpc": "2.0", "id": 1, "result": { ... tool output ... } }
//! // or
//! { "jsonrpc": "2.0", "id": 1, "error": { "code": -32602, "message": "..." } }
//! ```
//!
//! Today the seven read tools, `update_page`, the three live-CRDT
//! session tools (`open_session` / `apply_op` / `close_session`),
//! and the MCP `tools/list` discovery call are all wired. The
//! session tools land in M4.2 against the freshly-merged
//! `escurel-crdt` `LiveDoc` actor; their wire shape matches
//! `docs/spec/protocol.md §Write tools` verbatim. The bidi-stream
//! / WebSocket transports for the same CRDT session arrive in
//! M4.3 and M4.4 respectively.

use futures_util::FutureExt;
use std::sync::Arc;

use axum::Json;
use axum::extract::{RawQuery, State};
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as B64;
use escurel_admin::{TenantSpec as AdminTenantSpec, TenantStore, validate_tenant_id};
use escurel_crdt::{
    CrdtBackend, Op, Snapshot, Version, hydrate_content, snapshot_bytes_from_markdown,
    three_way_merge,
};
use escurel_index::snapshot::{PublishOptions, gc_lake_snapshots, publish_lake_with};
use escurel_index::{
    AclCaller, AppendChatMessage, Capabilities, ChatMessage, Direction, EventInfo, Granularity,
    GraphDir, Indexer, IndexerError, IndexerHandle, Issue, ListChatMessages, NewEvent, OrderDir,
    Severity, Visibility, derive_attach_alias, is_safe_attach_source,
};
use escurel_md::PageKind;
use escurel_quota::{Dimension, QuotaError, QuotaManager};
use escurel_storage::{Key, StoreError};
use escurel_types::{
    AdminLaneBlobResponse, AttachExternalResponse, BackendField as TypesBackendField,
    CompactProgress, EmbeddingReloadResponse, ListSkillsResponse, MigrateKindRequest,
    PublishSnapshotResponse, QuotaGetResponse, RebuildProgress, Skill as TypesSkill,
    SkillAcl as TypesSkillAcl, SkillBackend as TypesSkillBackend,
    SkillCapabilities as TypesSkillCapabilities, SkillField as TypesSkillField,
    SkillParam as TypesSkillParam, TenantCreateResponse, TenantDeleteResponse, TenantGetResponse,
    TenantImportResponse, TenantListResponse, TenantSpec as TypesTenantSpec, TenantUpdateResponse,
    WebhookDeliveriesResponse, WebhookDelivery,
};
use serde::Deserialize;
use serde_json::{Value, json};
use tracing::Instrument;

mod backend_view;
mod ingest;
mod notifications;
mod profile;
mod schema;
pub(crate) use notifications::{McpSessionStore, mcp_delete, mcp_sse};
mod tools_admin;
mod tools_branches;
mod tools_control;
mod tools_drafts;
mod tools_lineage;
mod tools_mint;
pub(crate) use tools_drafts::{draft_review_event, try_draft_review_event};
pub(crate) use tools_mint::sweep_expired_minted_runs;
pub(crate) use tools_runtimes::MAX_CLAIM_LEASE_SECS;
pub(crate) use tools_write::{blocking_issues_in, snapshot_if_new};
mod tool_detail;
mod tool_output;
mod tools_progress;
mod tools_runtimes;
mod tools_status;
mod tools_store;
mod tools_tool_calls;
mod tools_transcript;
mod tools_usage;
pub use tools_progress::DEFAULT_RUN_PROGRESS_KEEP;
pub(crate) use tools_transcript::sweep_run_transcripts;
pub(crate) use tools_write::announce_captured;
mod skill_improvement;
mod tools_read;
mod tools_write;
mod ui_resources;
pub(crate) use ingest::{
    IngestRequest, IngestUploadRequest, blob_get, ingest, ingest_local_bytes, ingest_upload,
};
pub use profile::ToolProfile;
pub(crate) use schema::openapi_document;
use schema::page_kind_str;
use tools_admin::*;
use tools_branches::*;
use tools_drafts::*;
use tools_lineage::*;
use tools_progress::*;
use tools_read::*;
use tools_status::*;
use tools_store::*;
pub(crate) use tools_write::{chat_message_to_json, event_to_json};

/// The `search` tool for the WS live-search subscription (#355): same
/// ACL-fused hybrid search, errors flattened to their message (the
/// JSON-RPC envelope is an HTTP concern).
pub(crate) async fn ws_search(
    state: &AppState,
    indexer: &escurel_index::Indexer,
    caller: escurel_index::acl::AclCaller<'_>,
    args: Value,
) -> Result<Value, String> {
    if state.fts_refresh_enabled
        && indexer.retrieval_mode() == escurel_index::RetrievalMode::FtsOnly
    {
        let _ = indexer.refresh_fts_if_stale().await;
    }
    tools_read::tool_search(indexer, caller, args)
        .await
        .map_err(|e| e.message)
}
pub(crate) use tools_write::stamped_principal;
use tools_write::*;

use crate::server::AppState;
use crate::session::{SessionError, SessionManager};
use crate::tenant_archive::{tar_gz_into_chunks, untar_gz_into};

/// JSON-RPC 2.0 request envelope.
#[derive(Debug, Deserialize)]
pub struct JsonRpcRequest {
    pub jsonrpc: String,
    /// `#[serde(default)]` so a JSON-RPC *notification* (which omits
    /// `id`) still deserializes — `id` becomes `Value::Null`. The
    /// MCP lifecycle drives `notifications/initialized` after the
    /// handshake, and those carry no `id`.
    #[serde(default)]
    pub id: Value,
    pub method: String,
    #[serde(default)]
    pub params: Value,
}

/// Inner shape of `params` for `method = "tools/call"`.
#[derive(Debug, Deserialize)]
pub struct ToolsCallParams {
    pub name: String,
    #[serde(default)]
    pub arguments: Value,
}

/// MCP entry point: `POST /mcp` — a spec-compliant MCP
/// **Streamable-HTTP** server. Drives the full client lifecycle:
/// `initialize` (handshake → `InitializeResult`), the
/// `notifications/initialized` notification (→ HTTP 202, empty
/// body — a notification gets no JSON-RPC response), `ping`, and
/// the `tools/list` / `tools/call` calls. Each request is a single
/// JSON response (`Content-Type: application/json`); the optional
/// SSE / `GET /mcp` streaming transport is not implemented (the
/// Streamable-HTTP spec permits a JSON-only response).
///
/// When the gateway is configured with an [`OidcVerifier`], the
/// caller must supply `Authorization: Bearer <jwt>`; missing /
/// invalid → HTTP 401 (the JSON-RPC error envelope is only used
/// for *protocol-level* errors, per the JSON-RPC convention
/// that transport-level auth failures stay at the HTTP layer).
/// When a [`QuotaManager`] is also configured, the per-tenant
/// rate budget is debited *before* dispatch; exhaustion returns
/// HTTP 429 with a `Retry-After-Ms` header and an
/// `escurel.tool_calls{status=quota_exhausted}` semantic in the
/// body.
pub async fn mcp(
    State(state): State<crate::server::AppState>,
    RawQuery(raw_query): RawQuery,
    headers: HeaderMap,
    Json(req): Json<JsonRpcRequest>,
) -> axum::response::Response {
    // Every accepted /mcp request bumps the request counter so the
    // /metrics scrape reflects real traffic. Status is recorded as
    // 200 here (the JSON-RPC envelope carries any error inside a
    // 200 body); transport-level failures (auth 401, quota 429)
    // are bumped separately at their own return points.
    state.metrics.inc_request("/mcp", 200);

    // Per-request span: every record emitted while the dispatcher
    // runs carries `request_id` + `method` + `tool` (when
    // applicable) hoisted to the top level by escurel-obs's JSON
    // formatter. Substrate audit collectors key off `request_id`,
    // and the operator dashboards group by `tool`. We instrument
    // an inner async block (not `span.enter()`) so the span guard
    // doesn't cross an `.await` — the classic async-tracing
    // footgun where a thread-local guard leaks into the next
    // poll's task.
    let request_id = request_id_from(&headers);
    // The run this call belongs to, when a runner made it. Recorded as its
    // own field rather than only as the `request_id` prefix so a single
    // `run_id=<ulid>` query returns every tool call the run made, in order,
    // alongside the runner's own lines for it. Empty for every other caller.
    // The header is the CALLER'S claim: it is not recorded until the bearer has authenticated (a
    // rejected request must not be able to stamp lines with a run of its choosing), and a run-bound
    // token's own `run_id` claim wins over it.
    let run_hint = run_id_hint(&headers);
    let tool_name = tool_name_from(&req.method, &req.params).unwrap_or_default();
    // Per-record audit fields per `platform.md §Observability`:
    // `transport` + `trace_id` are known up front; `tenant` + `subject`
    // are filled in (`span.record`) once auth resolves. The JSON
    // formatter hoists all span fields onto every record emitted
    // inside the span, so the `tool.completed` event below carries the
    // full contract set (tenant/tool/transport/subject/trace_id/
    // duration_ms). `trace_id` mirrors the gateway `request_id` when no
    // OTel trace context is active.
    // The run-bound fields (P3-3) are declared empty and recorded once auth
    // says whose call this is: an OpenInference `TOOL` span on the run's
    // own trace, sizes only.
    let span = tracing::info_span!(
        "mcp.request",
        request_id = %request_id,
        trace_id = %request_id,
        run_id = tracing::field::Empty,
        transport = "mcp_http",
        method = %req.method,
        tool = %tool_name,
        openinference.span.kind = tracing::field::Empty,
        escurel.run_id = tracing::field::Empty,
        escurel.root_event_id = tracing::field::Empty,
        input.size = tracing::field::Empty,
        output.size = tracing::field::Empty,
    );
    // Authenticate BEFORE the span is entered: a run-bound bearer's call is
    // a TOOL span on the run's own trace (P3-3), and an OTel parent can
    // only be set on a span that has not started yet.
    let auth = crate::auth_gate::authenticate(&state, &headers).await;
    if let Ok(principal) = &auth {
        let claimed = principal
            .auth_context()
            .and_then(|ctx| ctx.run.as_ref().map(|r| r.run_id.as_str()));
        span.record("run_id", claimed.unwrap_or(run_hint.as_str()));
    }
    if let Ok(principal) = &auth
        && let Some(ctx) = principal.auth_context()
        && let Some(run) = &ctx.run
    {
        span.record("openinference.span.kind", "TOOL");
        span.record("escurel.run_id", run.run_id.as_str());
        if let Some(root) = &run.root_event_id {
            span.record("escurel.root_event_id", root.as_str());
        }
        if let Some(trace) = &run.trace_id {
            // The request id seeds the parent's span id, so a retry lands
            // on the same parent.
            escurel_obs::attach_run_trace(&span, trace, &request_id);
        }
    }
    let profile_res =
        resolve_request_profile(state.mcp_tool_profile, raw_query.as_deref(), &headers);
    let session_id = notifications::session_id_from_headers(&headers);
    mcp_inner(state, req, auth, profile_res, session_id)
        .instrument(span)
        .await
}

pub(super) fn decode_query_component(raw: &str) -> Result<String, String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' => {
                if i + 2 >= bytes.len() {
                    return Err(
                        "truncated percent-encoding in `profile` query parameter".to_owned()
                    );
                }
                let hi = char::from(bytes[i + 1]).to_digit(16);
                let lo = char::from(bytes[i + 2]).to_digit(16);
                match (hi, lo) {
                    (Some(h), Some(l)) => {
                        out.push(((h << 4) | l) as u8);
                        i += 3;
                    }
                    _ => {
                        return Err(
                            "invalid percent-encoding in `profile` query parameter".to_owned()
                        );
                    }
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8(out).map_err(|_| "invalid UTF-8 in `profile` query parameter".to_owned())
}

/// Resolve the effective MCP [`ToolProfile`] for a request.
///
/// Query (`?profile=<name>`) and header (`X-Escurel-Profile: <name>`) overrides
/// may only **narrow** the server's configured base profile (`ESCUREL_MCP_TOOL_PROFILE`),
/// never widen it (`Personal < Knowledge < Agent < Full`). Unknown profile names
/// fail closed with JSON-RPC `-32602 invalid_params`.
fn resolve_request_profile(
    base: ToolProfile,
    raw_query: Option<&str>,
    headers: &HeaderMap,
) -> Result<ToolProfile, JsonRpcError> {
    let mut effective = base;
    if let Some(q) = raw_query {
        for pair in q.split('&') {
            if let Some((k, v)) = pair.split_once('=') {
                if decode_query_component(k).map_err(JsonRpcError::invalid_params)? == "profile" {
                    let decoded =
                        decode_query_component(v).map_err(JsonRpcError::invalid_params)?;
                    let requested =
                        ToolProfile::parse(&decoded).map_err(JsonRpcError::invalid_params)?;
                    effective = effective.min(requested);
                }
            } else if pair == "profile" {
                return Err(JsonRpcError::invalid_params(
                    "unknown MCP tool profile ``; expected `full`, `agent`, `knowledge`, or `personal`",
                ));
            }
        }
    }
    for hv in headers.get_all("x-escurel-profile") {
        let s = hv
            .to_str()
            .map_err(|_| JsonRpcError::invalid_params("X-Escurel-Profile must be valid ASCII"))?;
        let requested = ToolProfile::parse(s).map_err(JsonRpcError::invalid_params)?;
        effective = effective.min(requested);
    }
    Ok(effective)
}

/// The run id a caller names in `x-escurel-run-id`: a plain token of at most 64 characters, else
/// nothing. It lands in structured logs, so a newline or an overlong value is dropped.
fn run_id_hint(headers: &HeaderMap) -> String {
    headers
        .get("x-escurel-run-id")
        .and_then(|v| v.to_str().ok())
        .map(str::trim)
        .filter(|v| {
            !v.is_empty()
                && v.len() <= 64
                && v.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | ':'))
        })
        .unwrap_or_default()
        .to_owned()
}

/// The verified-identities claim in canonical form (`escurel_mirror::Identity`),
/// under the mirror's rules (or the default ones without a mirror), so that it
/// compares with the editors a remote store reports regardless of spelling. A
/// claim with an entry that is not an identity is dropped as a whole: the
/// caller then has no verified identities (fail closed: nothing can be
/// accepted on them), never a shorter list.
fn canonical_claim(state: &crate::server::AppState, ids: &[String]) -> Option<Vec<String>> {
    let default_rules = escurel_mirror::IdentityRules::default();
    let rules = state
        .mirror
        .as_ref()
        .map_or(&default_rules, |m| m.identity_rules());
    match escurel_mirror::canonical_identities(ids, rules) {
        Ok(canonical) => Some(canonical),
        Err(e) => {
            tracing::warn!(error = %e, "the verified-identities claim holds an entry that is not an identity; the caller has none");
            None
        }
    }
}

/// Routine read-only polling tools invoked repeatedly by runners and desktop UIs
/// on safety-net fallback timers. Logged at `DEBUG` on start and on successful
/// completion (`status == "ok"`) so idle `server.log` files stay quiet; errors,
/// rejections, and all other tools remain at `INFO`.
fn is_routine_poll_tool(tool: &str) -> bool {
    matches!(
        tool,
        "list_inbox" | "list_events" | "list_drafts" | "list_runtimes"
    )
}

async fn mcp_inner(
    state: crate::server::AppState,
    mut req: JsonRpcRequest,
    auth: Result<crate::auth_gate::Principal, axum::response::Response>,
    profile_res: Result<ToolProfile, JsonRpcError>,
    session_id: Option<String>,
) -> axum::response::Response {
    let is_routine_poll = req.method == "tools/call"
        && req
            .params
            .get("name")
            .and_then(Value::as_str)
            .map(|n| schema::canonical_tool_name(n).unwrap_or(n))
            .is_some_and(is_routine_poll_tool);
    if is_routine_poll {
        tracing::debug!(msg = "mcp.request.start", "mcp.request.start");
    } else {
        tracing::info!(msg = "mcp.request.start", "mcp.request.start");
    }

    if req.jsonrpc != "2.0" {
        return error_response(req.id, -32600, "invalid jsonrpc version");
    }

    // Auth gate — resolved by the outer handler as an explicit non-optional `Principal`.
    let principal = match auth {
        Ok(p) => p,
        Err(resp) => return resp,
    };
    let auth_ctx = principal.auth_context();

    let profile = match profile_res {
        Ok(p) => p,
        Err(err) => return err.into_response(req.id),
    };

    // Dispatch-level tool ALIASES (API review B1): the verb-first
    // spellings of the noun-first stragglers resolve to their canonical
    // names here, before anything keys on the name — quota, metrics,
    // replica gates and the dispatch match all see the canonical
    // spelling. `tools/list` advertises canonical names only.
    if req.method == "tools/call"
        && let Some(name) = req.params.get("name").and_then(Value::as_str)
        && let Some(canonical) = schema::canonical_tool_name(name)
    {
        req.params["name"] = json!(canonical);
    }

    // Local-mode gate BEFORE profile/quota gates: cloud/multi-tenant-only tools
    // (checked against the canonical tool name) are neither advertised nor
    // callable in `ServerMode::Local`.
    if req.method == "tools/call"
        && state.local_mode
        && let Some(name) = req.params.get("name").and_then(Value::as_str)
        && profile::is_excluded_in_local_mode(name)
    {
        return JsonRpcError {
            code: -32001,
            message: format!("tool `{name}` is not available in local mode"),
            data: None,
        }
        .with_code("local_mode_restricted", false)
        .into_response(req.id);
    }

    // Profile gate BEFORE quota gate: out-of-profile calls (checked against the
    // canonical tool name) must never debit tenant rate-limit quota.
    if req.method == "tools/call"
        && profile != ToolProfile::Full
        && let Some(name) = req.params.get("name").and_then(Value::as_str)
        && !profile::profile_allows_tool_by_name(profile, name)
    {
        return JsonRpcError {
            code: -32001,
            message: format!(
                "tool `{name}` is not permitted under MCP profile `{}`",
                profile.as_str()
            ),
            data: None,
        }
        .with_code("profile_restricted", false)
        .into_response(req.id);
    }

    // Quota gate — only enforced when a quota manager is
    // configured (and an auth context is available to name the
    // tenant). The dimension is picked from the tool name; tools
    // that don't consume any bucket (today: tools/list and
    // `close_session`) skip the check entirely. `open_session`
    // doesn't debit a rate-limit dimension here either — it
    // acquires a `SessionGuard` from the session-cap semaphore
    // inside the tool body, so over-cap returns the
    // `session_cap_reached` JSON-RPC error rather than a
    // `429` from this middleware.
    if let Some(quota) = state.quota.as_ref()
        && !principal.is_unauthenticated_dev()
        && let Some(dim) = dimension_for(&req.method, &req.params)
        && let Err(err) = quota.try_consume(principal.tenant_id(), dim)
    {
        return quota_response(req.id, &err);
    }

    let tenant_id = principal.tenant_id().to_owned();
    let role = principal.role();
    let is_admin = principal.is_admin();
    let is_companion = principal.is_companion();
    let operator = principal.is_operator();
    // Single-owner local host mode has no separate identities for SoD;
    // CompanionDevice, GatewayUser, and Anonymous are always `false`.
    let single_owner = principal.is_single_owner();
    let event_acl = principal.effective_event_acl(state.event_acl);

    // #247 suspend gate: a suspended tenant rejects non-admin callers (including
    // companion devices) so an admin/local owner can still `resume`.
    if state
        .tenant_suspended
        .load(std::sync::atomic::Ordering::Relaxed)
        && principal.is_suspended_blocked()
    {
        let body = json!({
            "jsonrpc": "2.0",
            "id": req.id,
            "error": {
                "code": -32003,
                "message": format!("tenant `{tenant_id}` is suspended"),
                "data": { "code": "tenant_suspended", "retryable": false },
            }
        });
        return (StatusCode::FORBIDDEN, Json(body)).into_response();
    }

    let subject = principal.subject();
    let token_groups = crate::auth_gate::rbac_groups(&state, &principal);
    let restriction = state.role_tools.restriction(&token_groups);

    // Who the subject is acting FOR (#510), from the verified `act.sub`: a
    // per-run agent token names the runner that delegated to it. Audit
    // lineage only — never read for an authorization decision.
    let actor = auth_ctx.and_then(|c| c.actor.clone());
    // The run this token was minted for (workbench backend P1): a per-run
    // agent bearer names its run; the gateway stamps that lineage onto what
    // the run writes. Never read for an authorization decision.
    let run = auth_ctx.and_then(|c| c.run.clone());
    let agent_skill = auth_ctx.and_then(|c| c.agent_skill.clone());
    // The agent profile the token runs as (#823): a NAME, whose scopes the
    // dispatch reads from the agent's own page — never from the token.
    let agent_claim = auth_ctx.and_then(|c| c.agent.clone());
    // A chat bridge's token (crew security F2): confined to its turn's calls.
    let bridge = auth_ctx.is_some_and(|c| c.bridge_turn);
    // A minted group-principal turn's asker (#830), for the audit stamp on its captures.
    let asker = auth_ctx.and_then(|c| c.asker.clone());
    // The built-in service role (#828) the credential holds for itself.
    let service = auth_ctx.and_then(|c| c.service);
    // When the token was issued: an agent token issued before its agent's `token_epoch` is revoked.
    let issued_at = auth_ctx.and_then(|c| c.issued_at);
    // The person the issuer asserts (`same_person`): turns on separation of duties in review.
    let same_person = auth_ctx.and_then(|c| c.same_person.clone());
    // The person's verified identities in a remote store: the one four-eyes rule of store proposals.
    let verified_identities = auth_ctx
        .and_then(|c| c.verified_identities.as_deref())
        .and_then(|ids| canonical_claim(&state, ids));

    // JSON-RPC notifications (no `id`, method `notifications/*`) get
    // NO response envelope — the MCP Streamable-HTTP spec says the
    // server acknowledges with HTTP 202 Accepted and an empty body.
    // The client posts `notifications/initialized` right after the
    // `initialize` handshake; we 202 any `notifications/*` and never
    // error on an unknown one.
    if req.method.starts_with("notifications/") {
        return StatusCode::ACCEPTED.into_response();
    }

    let mut minted_session_id: Option<String> = None;
    let sess_subject = notifications::session_subject(&principal);
    let result = match req.method.as_str() {
        "initialize" => {
            minted_session_id = Some(state.mcp_sessions.create_session(&sess_subject, &tenant_id));
            Ok(initialize_result(&req.params))
        }
        "ping" => Ok(json!({})),
        "resources/list" => Ok(ui_resources::list_resources()),
        "resources/read" => {
            let current_indexer = state.indexer.as_ref().map(IndexerHandle::current);
            let agent_profile = match agent_claim.as_deref() {
                None => Ok(None),
                Some(id) => resolve_agent(current_indexer.as_deref(), id, issued_at)
                    .await
                    .map(Some),
            };
            match agent_profile {
                Ok(agent_profile) => {
                    let caller = AclCaller {
                        subject: &subject,
                        is_admin,
                        token_groups: &token_groups,
                        actor: actor.as_deref(),
                        run_id: run.as_ref().map(|r| r.run_id.as_str()),
                        root_event_id: run.as_ref().and_then(|r| r.root_event_id.as_deref()),
                        agent_skill: agent_skill.as_deref(),
                        agent: agent_profile.as_ref(),
                        service,
                        same_person: same_person.as_deref(),
                        verified_identities: verified_identities.as_deref(),
                        unauthenticated: single_owner,
                    };
                    ui_resources::read_resource(&state, &caller, event_acl, &req.params).await
                }
                Err(e) => Err(e),
            }
        }
        "resources/subscribe" => notifications::handle_subscribe(
            &state,
            session_id.as_deref(),
            &sess_subject,
            &req.params,
        ),
        "resources/unsubscribe" => notifications::handle_unsubscribe(
            &state,
            session_id.as_deref(),
            &sess_subject,
            &req.params,
        ),
        "tools/list" => match agent_claim.as_deref() {
            // An agent token is offered what its `scopes.tools` lets it call,
            // read from the agent's page exactly as `tools/call` reads it — so
            // a harness never sees a tool every call to which is refused.
            Some(id) => {
                let ix = state.indexer.as_ref().map(IndexerHandle::current);
                resolve_agent(ix.as_deref(), id, issued_at)
                    .await
                    .map(|agent| {
                        filter_tools_list(
                            profile::tools_list_payload_for_mode(
                                role,
                                service,
                                profile,
                                state.local_mode,
                            ),
                            |name| {
                                restriction.as_ref().is_none_or(|r| r.contains(name))
                                    && agent.allows_tool(name)
                            },
                        )
                    })
            }
            None => Ok(filter_tools_list(
                profile::tools_list_payload_for_mode(role, service, profile, state.local_mode),
                |name| {
                    restriction.as_ref().is_none_or(|r| r.contains(name))
                        && (!bridge || crate::bridge_gate::BRIDGE_TOOLS.contains(&name))
                },
            )),
        },
        "tools/call" => {
            // Per-tool metrics (escurel_tool_calls / _latency_ms):
            // name the tool, time the dispatch, record on completion.
            let tool = req
                .params
                .get("name")
                .and_then(Value::as_str)
                .unwrap_or_default()
                .to_owned();
            let output_args = tool_output::arguments(&tool, req.params.get("arguments"));
            let started = std::time::Instant::now();
            // For the run's tool-call record (P3-1): the argument size, in
            // bytes — never the arguments.
            let request_bytes = req
                .params
                .get("arguments")
                .map(|a| a.to_string().len())
                .unwrap_or(0);
            // What was asked, summarised for the run's record (bounded and redacted: see
            // `tool_detail`). Only a run-bound call is recorded, and only when the operator has not
            // switched the detail off (`ESCUREL_TOOLCALL_DETAIL`).
            let args_summary = (run.is_some()
                && state.toolcall_detail == crate::server::ToolcallDetailMode::Summary)
                .then(|| {
                    tool_detail::summarise(req.params.get("arguments").unwrap_or(&Value::Null))
                });
            // MCP-shape the SUCCESS payload into a `CallToolResult`
            // (`content` + `structuredContent` + `isError:false`) so real
            // MCP clients (Claude Code) can READ the tool output. Tool
            // ERRORS keep the JSON-RPC error envelope (the `Err` arm of
            // the outer `match result`) — only the success value is
            // wrapped. `initialize` / `ping` / `tools/list` are NOT
            // CallToolResults and are returned raw above.
            // A panic inside one tool (a malformed argument reaching a slice, say) must cost that
            // CALL, not the connection: the caller gets a JSON-RPC error and the gateway lives on.
            let r = std::panic::AssertUnwindSafe(dispatch_tools_call(
                &state,
                &tenant_id,
                is_admin,
                is_companion,
                event_acl,
                single_owner,
                operator,
                &subject,
                &token_groups,
                actor.as_deref(),
                run.as_ref(),
                agent_skill.as_deref(),
                agent_claim.as_deref(),
                restriction.as_ref(),
                bridge.then_some(crate::bridge_gate::BridgeTurn {
                    asker: asker.as_deref(),
                }),
                service,
                issued_at,
                same_person.as_deref(),
                verified_identities.as_deref(),
                req.params,
            ))
            .catch_unwind()
            .await
            .unwrap_or_else(|_| {
                tracing::error!(%tool, "a tool handler panicked; the call was answered with an error");
                Err(JsonRpcError::internal(
                    "the tool failed unexpectedly (invalid input reached an internal error); \
                     the failure was logged"
                        .to_owned(),
                ))
            })
            .or_else(JsonRpcError::into_refusal);
            let rejected = matches!(&r, Ok(payload) if is_rejected_payload(&tool, payload));
            let r = r.map(|payload| wrap_tool_result(payload, rejected));
            let status = if r.is_err() {
                "error"
            } else if rejected {
                "rejected"
            } else {
                "ok"
            };
            // The REASON a tool failed, for the audit record below.
            //
            // Until 2026-08-30 a failed tool logged `status: "error"` and
            // nothing else, so the only trace of `query_instance` failing
            // was an LLM three services away paraphrasing it as "the
            // upstream systems are returning connectivity errors". The
            // actual cause (a `[[query::*]]` page that resolves to
            // nothing) never appeared in any log line on any host.
            //
            // `message` is already the operator-facing string every
            // constructor here builds, and it is already sent to the
            // caller on the wire — recording it locally reveals nothing
            // the client was not told. `data.code` rides along when the
            // error carries one, because it is the stable thing to alert
            // on; `message` is one wording edit from breaking a matcher.
            let error_detail = r.as_ref().err().map(|e| {
                match e
                    .data
                    .as_ref()
                    .and_then(|d| d.get("code"))
                    .and_then(Value::as_str)
                {
                    Some(code) => format!("{code}: {}", e.message),
                    None => e.message.clone(),
                }
            });
            let duration_ms = started.elapsed().as_secs_f64() * 1000.0;
            state
                .metrics
                .record_tool_call(&tenant_id, &tool, "mcp_http", status, duration_ms);
            // Audit record carrying the full per-record contract set
            // (platform.md §Observability). transport/trace_id/request_id
            // are hoisted from the span; tenant/subject/tool/duration are
            // on the event (the obs layer captures span fields at
            // creation, so auth-derived values must ride the event).
            if status == "ok" && is_routine_poll_tool(&tool) {
                tracing::debug!(
                    tenant = %tenant_id,
                    subject = %subject,
                    tool = %tool,
                    status,
                    duration_ms,
                    error_detail = error_detail.as_deref().unwrap_or(""),
                    msg = "tool.completed",
                    "tool.completed"
                );
            } else {
                tracing::info!(
                    tenant = %tenant_id,
                    subject = %subject,
                    tool = %tool,
                    status,
                    duration_ms,
                    error_detail = error_detail.as_deref().unwrap_or(""),
                    msg = "tool.completed",
                    "tool.completed"
                );
            }
            // The span's sizes (P3-3), for a run's call only.
            if run.is_some() {
                let span = tracing::Span::current();
                span.record("input.size", request_bytes as u64);
                span.record(
                    "output.size",
                    match &r {
                        Ok(v) => v.to_string().len() as u64,
                        Err(e) => e.message.len() as u64,
                    },
                );
            }
            // A run's own record of what it called (workbench backend
            // P3-1): one row per call made with a run-bound bearer — tool,
            // outcome, duration, sizes. Best-effort: the call's result is
            // the call's result, whether or not the row lands.
            if let (Some(run), Some(indexer)) = (
                run.as_ref(),
                state.indexer.as_ref().map(IndexerHandle::current),
            ) {
                // A rejected write names its first issue's code, so the run's
                // record says WHY (`agent_scope_denied`, `forbidden`, …).
                let error_code = match &r {
                    Err(e) => e.data.as_ref().and_then(|d| d.get("code")),
                    Ok(v) if rejected => v
                        .get("structuredContent")
                        .and_then(|s| s.get("issues"))
                        .and_then(|i| i.get(0))
                        .and_then(|i| i.get("code")),
                    Ok(_) => None,
                }
                .and_then(Value::as_str)
                .map(str::to_owned);
                let response_bytes = match &r {
                    Ok(v) => v.to_string().len(),
                    Err(e) => e.message.len(),
                };
                if let Err(e) = indexer
                    .record_tool_call(escurel_index::NewToolCall {
                        run_id: run.run_id.clone(),
                        root_event_id: run.root_event_id.clone(),
                        tool: tool.clone(),
                        // The same three-valued status the metrics and the
                        // audit line carry: a write the gateway REJECTED
                        // (`ok: false`) is neither ok nor a protocol error.
                        status: status.to_owned(),
                        error_code,
                        duration_ms,
                        request_bytes: request_bytes as u64,
                        response_bytes: response_bytes as u64,
                        subject: subject.clone(),
                        result_summary: args_summary.as_ref().map(|_| match &r {
                            Ok(v) => {
                                tool_detail::summarise(v.get("structuredContent").unwrap_or(v))
                            }
                            Err(e) => tool_detail::summarise_message(&match e
                                .data
                                .as_ref()
                                .and_then(|d| d.get("code"))
                                .and_then(Value::as_str)
                            {
                                Some(code) => format!("{code}: {}", e.message),
                                None => e.message.clone(),
                            }),
                        }),
                        output_json: tool_output::record(
                            &tool,
                            &output_args,
                            r.as_ref().ok().and_then(|v| v.get("structuredContent")),
                        ),
                        args_summary,
                    })
                    .await
                {
                    tracing::warn!(error = %e, run_id = %run.run_id, tool = %tool, "run_tool_calls: row not recorded");
                }
            }
            r
        }
        other => Err(JsonRpcError::method_not_found(format!(
            "unknown method `{other}`"
        ))),
    };

    match result {
        Ok(value) => {
            let mut resp = (
                StatusCode::OK,
                Json(json!({
                    "jsonrpc": "2.0",
                    "id": req.id,
                    "result": value,
                })),
            )
                .into_response();
            if let Some(sid) = minted_session_id
                && let Ok(hv) = axum::http::HeaderValue::from_str(&sid)
            {
                resp.headers_mut().insert("mcp-session-id", hv);
            }
            resp
        }
        Err(err) => err.into_response(req.id),
    }
}

/// `POST /ingest` — the document-ingestion webhook (REQ-DOC-07, HLD §6.2).
///
/// An external uploader deposits the original into the inbox (content-
/// addressed) and then POSTs `{ blob_id, content_type }`. This handler:
/// authenticates + rate-limits per tenant (REQ-NF-07); resolves the content
/// type to a handling document skill via its `accepts:` list (REQ-DOC-06);
/// records an immutable **ingest Event** (the auditable arrival log) whether
/// Read `X-Request-Id` from `headers` if present and non-empty;
/// otherwise mint a fresh ULID. Substrate audit collectors key
/// off `request_id`, and tests pin a known value through the
/// header to assert end-to-end propagation.
fn request_id_from(headers: &HeaderMap) -> String {
    if let Some(raw) = headers.get("x-request-id").and_then(|v| v.to_str().ok()) {
        let trimmed = raw.trim();
        if !trimmed.is_empty() {
            return trimmed.to_owned();
        }
    }
    ulid::Ulid::new().to_string()
}

/// Extract the tool name from a JSON-RPC `tools/call` request so
/// we can stamp it on the request span. Returns `None` for other
/// methods (e.g. `tools/list`); the span then carries an empty
/// `tool` field rather than `Optional`.
fn tool_name_from(method: &str, params: &Value) -> Option<String> {
    if method != "tools/call" {
        return None;
    }
    params
        .get("name")
        .and_then(Value::as_str)
        .map(str::to_owned)
}

fn quota_response(id: Value, err: &QuotaError) -> axum::response::Response {
    let retry = err.retry_after_ms();
    let dim = match err {
        QuotaError::Exhausted { dimension, .. } => format!("{dimension:?}").to_lowercase(),
    };
    let body = json!({
        "jsonrpc": "2.0",
        "id": id,
        "error": {
            "code": -32000,
            "message": format!("quota exhausted on {dim}; retry after {retry} ms"),
            "data": { "code": "quota_exhausted", "retryable": true, "dimension": dim, "retry_after_ms": retry }
        }
    });
    let mut response = (StatusCode::TOO_MANY_REQUESTS, Json(body)).into_response();
    response
        .headers_mut()
        .insert("Retry-After-Ms", retry.to_string().parse().unwrap());
    response
}

/// Map (method, params) to the quota dimension a request should
/// debit, if any. Tools/list and unauthenticated discovery don't
/// consume a bucket; session-tools are special-cased.
/// Build the MCP `initialize` result. We echo the client's
/// requested `protocolVersion` when it is a non-empty string (maximises
/// compatibility — Claude Code negotiates e.g. `"2025-06-18"`), and
/// fall back to the latest version we speak otherwise.
fn initialize_result(params: &Value) -> Value {
    const DEFAULT_PROTOCOL_VERSION: &str = "2025-06-18";
    let protocol_version = params
        .get("protocolVersion")
        .and_then(Value::as_str)
        .filter(|v| !v.is_empty())
        .unwrap_or(DEFAULT_PROTOCOL_VERSION);
    json!({
        "protocolVersion": protocol_version,
        "capabilities": {
            "tools": { "listChanged": false },
            "resources": { "subscribe": true, "listChanged": false },
            "extensions": {
                ui_resources::UI_EXTENSION_ID: {
                    "mimeTypes": [ui_resources::MCP_APP_MIME],
                }
            },
        },
        "serverInfo": {
            "name": "escurel",
            "version": env!("CARGO_PKG_VERSION"),
        },
    })
}

/// Maps a JSON-RPC method to the quota dimension it debits, or `None`
/// for methods that consume no tenant rate budget. The lifecycle
/// methods (`initialize`, `ping`, `notifications/*`) and `tools/list`
/// all fall through the `tools/call` guard below and so debit nothing.
fn dimension_for(method: &str, params: &Value) -> Option<Dimension> {
    if method != "tools/call" {
        return None;
    }
    let name = params.get("name").and_then(Value::as_str)?;
    // Admin / operator tools are role-gated, not part of the tenant's
    // *agent* rate budget — they must not debit the query/write
    // buckets (the old gRPC admin surface carried no quota
    // middleware). Otherwise an operator's own `admin_quota` snapshot
    // would read back one-less-than-full. Keyed on the `scope` label
    // (the same declaration `tools/list` filters by and the registry
    // ratchet pins to `require_admin`) — the previous hand-kept
    // prefix + `matches!` list silently forgot every unprefixed admin
    // tool, which then ate the tenant's agent budget (API review).
    if schema::admin_scope_tools().contains(name) {
        return None;
    }
    Some(match name {
        // `apply_op` is a write; `open_session` debits a session
        // slot (semaphore, not a token bucket) inside the tool
        // body; `close_session` is a cleanup and does not debit.
        "update_page"
        | "delete_page"
        | "move_page"
        | "purge_page"
        | "apply_op"
        | "append_message"
        | "capture_event"
        | "report_runner_status"
        | "claim_event"
        | "renew_claim"
        | "assign_event"
        | "dismiss_event"
        | "create_draft"
        | "promote_draft"
        | "discard_draft"
        | "start_operation"
        | "ingest_upload" => Dimension::Writes,
        "open_session" | "close_session" => return None,
        _ => Dimension::Queries,
    })
}

/// Gate the admin-only MCP tools using an explicit `is_admin` flag derived
/// from [`crate::auth_gate::Principal`]. Missing or companion auth can never
/// accidentally pass this check.
fn require_admin(is_admin: bool) -> Result<(), JsonRpcError> {
    if is_admin {
        Ok(())
    } else {
        Err(JsonRpcError {
            code: -32001,
            message: "admin role required for this tool".to_owned(),
            data: None,
        }
        .with_code("admin_required", false))
    }
}

/// Tools that act across tenants by nature (the tenant registry): operator credential required,
/// not just admin. Cross-tenant `tenant_id` arguments of the other admin tools are decided by
/// `ensure_tenant_access` (tools_admin.rs).
const OPERATOR_TOOLS: [&str; 5] = [
    "tenant_create",
    "tenant_list",
    "tenant_get",
    "tenant_update",
    "tenant_delete",
];

/// `tools/list` narrowed to the tools `allowed` admits: a service-role
/// restriction, an agent's `scopes.tools`, or both.
fn filter_tools_list(payload: Value, allowed: impl Fn(&str) -> bool) -> Value {
    let tools: Vec<Value> = payload["tools"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|t| t["name"].as_str().is_some_and(&allowed))
        .collect();
    json!({ "tools": tools })
}

/// A restricted caller may draft only what an `acl.propose` grant names, in every write-ACL
/// mode: its own write grants and the non-instance shortcut of the write ACL do not count. `None`
/// = allowed (the ordinary `create_draft` checks still run).
async fn restricted_draft_refusal(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    args: &Value,
) -> Result<Option<Value>, JsonRpcError> {
    let target = args
        .get("target_page_id")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let content = args
        .get("content")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let allowed = indexer
        .may_propose_page(caller, target, content)
        .await
        .map_err(|e| JsonRpcError::internal(format!("create_draft acl: {e}")))?;
    Ok((!allowed).then(|| {
        json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "forbidden",
                "location": "target_page_id",
                "message": format!(
                    "draft denied: this credential's role may propose only instances of skills \
                     that grant it `acl.propose`, and `{target}` is not one"
                ),
            }],
        })
    }))
}

/// A restricted caller files replies, never new work: the capture must name a lineage root
/// (`provenance.runner.root_event_id`) the caller may read, under the root's `label_skill` or a
/// label whose skill grants the caller `acl.reply_into`.
async fn restricted_capture_check(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    args: &Value,
) -> Result<(), JsonRpcError> {
    let refuse = || {
        JsonRpcError::forbidden(
            "capture_event: this credential's role may only reply to an event it can read \
             (`provenance.runner.root_event_id`), under the root's `label_skill` or a label \
             whose skill grants it `acl.reply_into`"
                .to_owned(),
        )
    };
    let (root, _) = tools_write::lineage_from_provenance(args.get("provenance"));
    let Some(root) = root else {
        return Err(refuse());
    };
    let Some(root) = indexer
        .get_event(&root)
        .await
        .map_err(|e| JsonRpcError::internal(format!("capture_event: {e}")))?
    else {
        return Err(refuse());
    };
    let visible = indexer
        .may_read_event(caller, &root)
        .await
        .map_err(|e| JsonRpcError::internal(format!("capture_event acl: {e}")))?;
    if !visible {
        return Err(refuse());
    }
    // Same label as the root, or a label whose skill grants this caller `acl.reply_into`.
    let label = args
        .get("label_skill")
        .and_then(Value::as_str)
        .unwrap_or_default();
    if label != root.label_skill
        && !indexer
            .may_reply_into_label(caller, label)
            .await
            .map_err(|e| JsonRpcError::internal(format!("capture_event acl: {e}")))?
    {
        return Err(refuse());
    }
    Ok(())
}

/// A tool's canonical spelling (an alias resolves; anything else is returned as given).
pub(crate) fn canonical_tool(name: &str) -> String {
    schema::canonical_tool_name(name).map_or_else(|| name.to_owned(), str::to_owned)
}

/// `"agent"`, `"admin"` or `"operator"` for an advertised tool, `None` for an unknown name. The
/// role gate refuses to allow-list anything but agent tools.
pub(crate) fn tool_scope(name: &str) -> Option<&'static str> {
    if !schema::tool_defs().iter().any(|d| d.name == name) {
        return None;
    }
    Some(if OPERATOR_TOOLS.contains(&name) {
        "operator"
    } else if schema::admin_scope_tools().contains(name) {
        "admin"
    } else {
        "agent"
    })
}

fn require_operator(operator: bool) -> Result<(), JsonRpcError> {
    if operator {
        Ok(())
    } else {
        Err(JsonRpcError {
            code: -32001,
            message: "operator credential required for this tool".to_owned(),
            data: None,
        }
        .with_code("operator_required", false))
    }
}

/// Serialize an `escurel_types` response struct to a JSON-RPC result
/// value. The escurel-types structs are the wire contract; a
/// serialization failure here is a server bug, surfaced as internal.
/// Deserialize a tool's arguments, reporting a parse failure as
/// `invalid_params` tagged with the tool name.
///
/// Every tool handler opened with the same two-line incantation; naming it
/// once means a handler's first line is about the tool rather than about
/// serde. See `docs/notes/complexity-reduction-plan.md` R4.
fn parse_args<T: serde::de::DeserializeOwned>(args: Value, tool: &str) -> Result<T, JsonRpcError> {
    serde_json::from_value(args).map_err(|e| JsonRpcError::invalid_params(format!("{tool}: {e}")))
}

fn to_value<T: serde::Serialize>(resp: T) -> Result<Value, JsonRpcError> {
    serde_json::to_value(resp)
        .map_err(|e| JsonRpcError::internal(format!("serialize response: {e}")))
}

/// MCP-shape a `tools/call` success payload into the spec's
/// [`CallToolResult`](https://modelcontextprotocol.io/specification)
/// envelope:
///
/// ```jsonc
/// {
///   "content": [ { "type": "text", "text": "<payload as JSON string>" } ],
///   "structuredContent": <the raw payload object>,
///   "isError": <rejected>
/// }
/// ```
///
/// `content[0].text` repeats the payload as compact JSON for clients that read only the text, with
/// credentials masked; a refusal gets a readable first line and only the fields a caller acts on (see
/// [`summarise_payload`]). `structuredContent` carries the full payload object (escurel-client and
/// every in-repo consumer decode this). `isError` is true when the payload is a refusal (see
/// [`is_rejected_payload`]). Applied to the SUCCESS value of `tools/call`
/// ONLY; tool errors keep the JSON-RPC error envelope, and `initialize` /
/// `ping` / `tools/list` are returned raw (they are not `CallToolResult`s).
fn wrap_tool_result(payload: Value, rejected: bool) -> Value {
    json!({
        "content": [ { "type": "text", "text": summarise_payload(&payload) } ],
        "structuredContent": payload,
        "isError": rejected,
    })
}

/// Serialise the compact JSON payload into `content[0].text` alongside `structuredContent`
/// (MCP 2025-06-18 backwards-compatibility contract so clients that read only `content[]` — such as
/// Pi `--exposure direct` — see the real data). A refusal is a concise `Refused: <code>: <message>`
/// line followed by [`refusal_details`] as JSON; missing pages keep `Not found (page: null): ...`. The
/// value of a credential-named key is NEVER repeated into `content[0].text`, at any depth (the text
/// lands in transcripts and logs).
fn summarise_payload(payload: &Value) -> String {
    const MORE: &str = "Full result in structuredContent.";
    let Some(obj) = payload.as_object() else {
        return serde_json::to_string(payload).unwrap_or_else(|_| payload.to_string());
    };
    if obj.get("ok") == Some(&Value::Bool(false))
        && let Some(issue) = obj.get("issues").and_then(|i| i.get(0))
    {
        let n = obj["issues"].as_array().map_or(1, Vec::len);
        let more = if n > 1 {
            format!(" (+{} more issues)", n - 1)
        } else {
            String::new()
        };
        // The whole guidance: a refusal is cut where it says what to DO (a `write_back` hint was
        // truncated at "in the frontmatter"). Only an absurdly long message is shortened.
        let suggestion = issue["suggestion"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map_or(String::new(), |s| format!(" Suggestion: {}", short(s, 600)));
        return format!(
            "Refused: {}: {}{suggestion}{more}. {MORE}\n{}",
            issue["code"].as_str().unwrap_or("error"),
            short(issue["message"].as_str().unwrap_or(""), 1200),
            refusal_details(obj),
        );
    }
    // Absent: say so in words (it used to read "2 keys"). Covers `expand` / `resolve`.
    if obj.get("page") == Some(&Value::Null) {
        let why = obj
            .get("hint")
            .and_then(Value::as_str)
            .unwrap_or("no such page, or you may not read it");
        return format!("Not found (page: null): {}. {MORE}", short(why, 400));
    }
    // A minted token is announced, never repeated: the text lands in transcripts and logs.
    if obj.get("token").is_some_and(Value::is_string) {
        let expires = obj
            .get("expires_at")
            .and_then(Value::as_str)
            .map_or(String::new(), |e| format!(", expires {e}"));
        let run = obj
            .get("run_id")
            .and_then(Value::as_str)
            .map_or(String::new(), |r| format!(", run_id {r}"));
        return format!(
            "Agent token minted (secret: read it from structuredContent.token){expires}{run}."
        );
    }
    let mut masked = payload.clone();
    mask_secret_keys(&mut masked);
    masked.to_string()
}

/// The most of a page a refusal's text repeats: enough to re-diff an ordinary page, bounded for a
/// client that puts the text straight into a model's context.
const REFUSAL_HEAD_CONTENT_MAX_BYTES: usize = 8192;

/// The parts of a refusal a caller needs to try again, as compact JSON. An allowlist: a refusal may
/// carry anything, and what is not named here stays in `structuredContent`.
fn refusal_details(refusal: &serde_json::Map<String, Value>) -> String {
    const SCRUBBED: &[&str] = &[
        "issues",
        "head_sha256",
        "head_version",
        "base_moved",
        "draft_id",
    ];
    let mut out = serde_json::Map::new();
    for key in SCRUBBED {
        if let Some(v) = refusal.get(*key).filter(|v| !v.is_null()) {
            // `scrub` keeps an object or array valid JSON; a scalar holds no nested key.
            let clean = match v {
                Value::String(s) => Value::String(escurel_types::redact::scrub(s, &[])),
                Value::Array(_) | Value::Object(_) => {
                    serde_json::from_str(&escurel_types::redact::scrub(&v.to_string(), &[]))
                        .unwrap_or(Value::Null)
                }
                scalar => scalar.clone(),
            };
            out.insert((*key).to_owned(), clean);
        }
    }
    if let Some(content) = refusal.get("head_content").and_then(Value::as_str) {
        let end = content.floor_char_boundary(REFUSAL_HEAD_CONTENT_MAX_BYTES);
        out.insert("head_content".to_owned(), json!(content[..end]));
        if end < content.len() {
            out.insert("head_content_truncated".to_owned(), json!(true));
        }
    }
    Value::Object(out).to_string()
}

/// Mask every string held by a credential-named key, at any depth. Structure and numbers stay
/// (`input_tokens: 12`), and so do the other fields of an object such a key holds.
fn mask_secret_keys(v: &mut Value) {
    match v {
        Value::Object(map) => {
            for (key, val) in map.iter_mut() {
                match val {
                    Value::String(s)
                        if escurel_types::redact::is_secret_key(key) && !s.is_empty() =>
                    {
                        *s = escurel_types::redact::REDACTED.to_owned();
                    }
                    Value::Array(items) if escurel_types::redact::is_secret_key(key) => {
                        for item in items {
                            if item.is_string() {
                                *item = json!(escurel_types::redact::REDACTED);
                            } else {
                                mask_secret_keys(item);
                            }
                        }
                    }
                    other => mask_secret_keys(other),
                }
            }
        }
        Value::Array(items) => items.iter_mut().for_each(mask_secret_keys),
        _ => {}
    }
}

fn short(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        s.to_owned()
    } else {
        format!("{}…", s.chars().take(max).collect::<String>())
    }
}

/// Whether a tool's `Ok` payload is a REFUSAL — the call ran, nothing was
/// applied, and only `ok:false` says so (#373). These get
/// `CallToolResult.isError: true` (MCP's signal for "the call did not do
/// what was asked") and `status: "rejected"` in the `tool.completed`
/// record, while the payload contract stays byte-identical.
///
/// Two `ok:false` shapes are NOT refusals and stay `isError:false`:
/// - `validate`, whose entire job is reporting issues — an issue list IS
///   that tool succeeding;
/// - any `dry_run:true` payload (`rebase_pack`), where `ok` answers
///   "would a real run apply?" — a plan, not a failed action.
fn is_rejected_payload(tool: &str, payload: &Value) -> bool {
    payload.get("ok") == Some(&Value::Bool(false))
        && tool != "validate"
        && payload.get("dry_run") != Some(&Value::Bool(true))
}

/// The agent profile a token's `agent` claim names (#823), read by the gateway
/// from the agent's own page. Every way of not finding it — no indexer, no
/// such page, a read error — refuses the call with `agent_unknown`: a token
/// whose narrowing cannot be established may do nothing.
///
/// The page is read on every call, so its `token_epoch` (#829) revokes from the
/// next call on: a token issued before it — or one with no `iat` to place
/// against it — is refused `agent_token_revoked`.
async fn resolve_agent(
    indexer: Option<&Indexer>,
    agent_id: &str,
    issued_at: Option<u64>,
) -> Result<escurel_types::agent_profile::AgentProfile, JsonRpcError> {
    let found = match indexer {
        Some(ix) => ix.agent_profile(agent_id).await.unwrap_or_else(|e| {
            tracing::warn!(agent = %agent_id, error = %e, "agent profile unreadable; refusing");
            None
        }),
        None => None,
    };
    let agent = found.ok_or_else(|| {
        JsonRpcError {
            code: -32001,
            message: format!(
                "this token runs as agent `{agent_id}`, which has no agent page in this tenant; \
                 every call is refused"
            ),
            data: None,
        }
        .with_code("agent_unknown", false)
    })?;
    if !agent.token_stands(issued_at) {
        return Err(JsonRpcError {
            code: -32001,
            message: format!(
                "this token for agent `{agent_id}` was revoked (issued before the agent's \
                 `token_epoch`, or carries no `iat`); ask an admin for a new one"
            ),
            data: None,
        }
        .with_code("agent_token_revoked", false));
    }
    Ok(agent)
}

/// Tool surface a ducklake reader must reject outright when the
/// deployment has no relevant shared backend attached. This static list
/// is now EMPTY of CRDT/session tools — DuckLake PR 10 (Phase B) moved
/// `open_session` / `apply_op` / `close_session` / `list_snapshots` to
/// the dynamic [`CRDT_TOOLS`] check below, mirroring [`CHAT_TOOLS`] /
/// [`EVENTS_TOOLS`] exactly. Kept as a (currently empty) named constant
/// rather than deleted outright so a future reader-unsupported-always
/// tool has an obvious place to land, and so the dynamic-gate doc
/// comments below can keep referring to it by name.
const UNSUPPORTED_ON_REPLICA_TOOLS: &[&str] = &[];

/// Tool surfaces a Ducklake reader may serve only when the current indexer
/// has the matching shared backend attached, paired with the probe that
/// answers "is it attached?".
///
/// One row per surface. Adding a fifth is a line here, not a fourth copy of
/// an `if state.reader_mode && ...` block — see the loop in
/// [`dispatch_tools_call`].
///
/// The pair is named rather than written inline so the constant reads as
/// "a list of gates" instead of a nested tuple type.
type SharedSurfaceProbe = (schema::Surface, fn(&Indexer) -> bool);

/// Which probe answers "is this shared backend attached?" for each surface.
///
/// Only the probe lives here now. Tool MEMBERSHIP comes from each tool's own
/// `Touches` declaration in the registry, so adding a tool to a shared
/// surface is one argument at its definition rather than a name remembered
/// into a list in this file.
const SHARED_SURFACE_PROBES: &[SharedSurfaceProbe] = &[
    (schema::Surface::Chat, Indexer::has_shared_chat),
    (schema::Surface::Events, Indexer::has_shared_events),
    (schema::Surface::Drafts, Indexer::has_shared_drafts),
    (schema::Surface::Crdt, Indexer::has_shared_crdt),
];

// Ten inputs describe one authenticated call (who, for whom, for which run, under which role);
// bundling them would only move the count somewhere less legible.
#[allow(clippy::too_many_arguments)]
async fn dispatch_tools_call(
    state: &crate::server::AppState,
    tenant_id: &str,
    is_admin: bool,
    is_companion: bool,
    event_acl: crate::server::EventAclMode,
    unauthenticated: bool,
    operator: bool,
    subject: &str,
    token_groups: &[String],
    actor: Option<&str>,
    run: Option<&escurel_auth::RunClaims>,
    agent_skill: Option<&str>,
    agent_claim: Option<&str>,
    restriction: Option<&std::collections::BTreeSet<String>>,
    bridge: Option<crate::bridge_gate::BridgeTurn<'_>>,
    service: Option<escurel_auth::ServiceRole>,
    issued_at: Option<u64>,
    same_person: Option<&[String]>,
    verified_identities: Option<&[String]>,
    params: Value,
) -> Result<Value, JsonRpcError> {
    let params: ToolsCallParams = serde_json::from_value(params)
        .map_err(|e| JsonRpcError::invalid_params(format!("tools/call params: {e}")))?;

    // Ducklake-reader gate (DuckLake PR 6): reject the mutating tool
    // surface and the chat/CRDT/session/event tool surface EARLY —
    // before any tool-specific handler runs, before the indexer/session
    // routing below — with a typed error naming which bucket applies.
    let touches = schema::touches_of(&params.name);
    if state.reader_mode {
        if touches.is_some_and(|t| t.writes_index) {
            return Err(JsonRpcError::read_only_replica(params.name.clone()));
        }
        if UNSUPPORTED_ON_REPLICA_TOOLS.contains(&params.name.as_str()) {
            return Err(JsonRpcError::unsupported_on_replica(params.name.clone()));
        }
    }

    // Capture the CURRENT indexer ONCE at dispatch entry (hot-swap
    // seam, `IndexerHandle`): the whole tool call runs against one
    // consistent indexer even if a snapshot adoption swaps mid-flight.
    let current_indexer: Option<Arc<Indexer>> = state.indexer.as_ref().map(IndexerHandle::current);

    // Dynamic shared-surface gates (DuckLake PRs 8-10): a reader rejects
    // chat, events and CRDT tools UNLESS the current indexer has the matching
    // shared backend attached. Checked against the SAME captured indexer the
    // rest of this call runs against, so a hot-swap mid-flight cannot
    // disagree with itself. Every non-reader deployment (single-file, or a
    // ducklake writer) is completely unaffected — this loop is inert there.
    //
    // These were three copied blocks whose comments each said they "mirror
    // the chat gate above exactly". They did, which is why they are a table:
    // a fourth shared surface is now one row rather than a fourth copy, and
    // the three cannot drift apart while claiming not to.
    if state.reader_mode
        && let Some(surface) = touches.and_then(|t| t.surface)
    {
        let attached = SHARED_SURFACE_PROBES
            .iter()
            .find(|(s, _)| *s == surface)
            .is_some_and(|(_, probe)| current_indexer.as_deref().is_some_and(probe));
        if !attached {
            return Err(JsonRpcError::unsupported_on_replica(params.name.clone()));
        }
    }

    // The agent profile (#823), read by the gateway from the agent's own page
    // on every call — fail closed: a token naming an agent that does not
    // resolve here may call nothing at all.
    let agent_profile = match agent_claim {
        None => None,
        Some(id) => Some(resolve_agent(current_indexer.as_deref(), id, issued_at).await?),
    };
    // Deterministic per-instance ACL caller (escurel-index). The admin
    // role bypasses owner-visibility; a missing role is dev/on-host mode
    // (no verifier, open gateway) and likewise bypasses — there is no
    // subject to scope against. A real Agent token is enforced.
    // `token_groups` are the RBAC groups from the JWT (admin-value already
    // stripped by the caller in `mcp_inner`). Built BEFORE the session-tool
    // routing below: `open_session` / `close_session` enforce the same
    // write policy `update_page` does, so they need the caller too.
    let caller = AclCaller {
        subject,
        is_admin,
        token_groups,
        actor,
        run_id: run.map(|r| r.run_id.as_str()),
        root_event_id: run.and_then(|r| r.root_event_id.as_deref()),
        agent_skill,
        agent: agent_profile.as_ref(),
        service,
        same_person,
        verified_identities,
        unauthenticated,
    };
    let write_acl = state.write_acl_for(&caller);

    // The admin gate, once, from the registry.
    //
    // This was `require_admin(role)?;` written as the first statement of 40
    // dispatch arms, with a ratchet test parsing the source of this function
    // to check that the set of arms containing that call matched the set of
    // tools advertising `scope: "admin"`. Two places to state one fact, and a
    // test whose job was to notice when they disagreed.
    //
    // `admin_scope_tools()` already derives the set from the registry — the
    // quota path has consulted it for exactly this since the prefix-matching
    // version of that list "silently forgot every unprefixed admin tool".
    // Now dispatch consults it too, so `Scope` at the definition site is the
    // only place a tool's audience is declared.
    //
    // Placed HERE deliberately: after the reader-replica and shared-surface
    // gates and after `caller`, and before both dispatch matches. That is the
    // order the per-arm calls produced, so which refusal a caller sees when
    // several apply is unchanged.
    // The service-role gate, first: a restricted token never learns more about a tool than "not
    // yours", whichever other gate would also refuse it.
    if let Some(allowed) = restriction
        && !allowed.contains(params.name.as_str())
    {
        return Err(JsonRpcError {
            code: -32001,
            message: format!(
                "this credential's role does not permit `{}` (ESCUREL_AUTH_ROLE_TOOLS)",
                params.name
            ),
            data: None,
        }
        .with_code("role_restricted", false));
    }
    // A chat bridge's token: its turn's calls and nothing else (crew security F2).
    if bridge.is_some()
        && let Some(why) = crate::bridge_gate::refusal(
            &params.name,
            &params.arguments,
            &state.bridge_chat_skill,
            current_indexer.as_deref(),
        )
        .await
        .map_err(|e| JsonRpcError::internal(format!("bridge gate: {e}")))?
    {
        return Err(JsonRpcError::forbidden(why));
    }
    // The agent's tool scope, intersected with every gate above and below: it
    // can only take tools away.
    if let Some(agent) = &agent_profile
        && !agent.allows_tool(&params.name)
    {
        return Err(JsonRpcError {
            code: -32001,
            message: format!(
                "agent `{}` is not scoped to call `{}` (its `scopes.tools`)",
                agent.id, params.name
            ),
            data: None,
        }
        .with_code("agent_scope_denied", false));
    }
    if schema::admin_scope_tools().contains(params.name.as_str())
        && !schema::service_grants(caller.service, params.name.as_str())
    {
        require_admin(is_admin)?;
    }
    // The tenant registry spans tenants, so it is the operator's, not a tenant admin's.
    if OPERATOR_TOOLS.contains(&params.name.as_str()) {
        require_operator(operator)?;
    }

    // The hard cut (`type:` -> `kind:`): a tenant that booted with legacy pages is QUARANTINED. It
    // is up, so an operator can run `migrate_kind` against it (and clear live sessions with
    // `compact_lanes`), but it serves nothing else: a search or a read over a half-readable corpus
    // would be silently incomplete.
    if !matches!(params.name.as_str(), "migrate_kind" | "compact_lanes")
        && let Some(pages) = current_indexer
            .as_deref()
            .and_then(escurel_index::Indexer::legacy_quarantine)
    {
        return Err(JsonRpcError::invalid_params(format!(
            "tenant_quarantined: {}",
            escurel_index::migrate_kind::legacy_kind_message(
                current_indexer.as_deref().map_or("", |i| i.tenant()),
                &pages,
            )
        ))
        .with_code("tenant_quarantined", false));
    }

    // `limit` is bounded in the tool's own schema; enforce what the schema says. A value outside it
    // used to be accepted silently (0 and 10001 returned a page) or fail with a Rust type name.
    if let Some(refusal) = schema::limit_refusal(&params.name, &params.arguments) {
        return Ok(refusal);
    }
    // An argument the tool does not declare is a typo or another tool's spelling; dropping it ran
    // the call with default behaviour (`limt: 5`, `filter: {..}`).
    if let Some(refusal) = schema::unknown_args_refusal(&params.name, &params.arguments) {
        return Ok(refusal);
    }

    // Session tools depend on `crdt_backend` + `sessions`, not on
    // the indexer. Route them before the indexer gate.
    match params.name.as_str() {
        "open_session" => {
            return tool_open_session(
                state.crdt_backend.as_ref(),
                current_indexer.as_deref(),
                Arc::clone(&state.sessions),
                state.quota.as_ref(),
                tenant_id,
                caller,
                write_acl,
                params.arguments,
            )
            .await;
        }
        "apply_op" => {
            return tool_apply_op(
                state,
                current_indexer.as_deref(),
                Arc::clone(&state.sessions),
                caller,
                subject,
                params.arguments,
            )
            .await;
        }
        "close_session" => {
            return tool_close_session(
                state,
                current_indexer.as_deref(),
                Arc::clone(&state.sessions),
                subject,
                caller,
                params.arguments,
            )
            .await;
        }
        // Admin-gated tenant CRUD + long-running ops. These take
        // `state` directly (tenant_store / indexer / crdt_backend /
        // embedder seam) rather than the bound indexer, so they route
        // before the indexer gate, mirroring the session tools above.
        "tenant_create" => {
            return tool_tenant_create(state, params.arguments).await;
        }
        "tenant_list" => {
            return tool_tenant_list(state).await;
        }
        "tenant_get" => {
            return tool_tenant_get(state, params.arguments).await;
        }
        "tenant_update" => {
            return tool_tenant_update(state, params.arguments).await;
        }
        "tenant_delete" => {
            return tool_tenant_delete(state, params.arguments).await;
        }
        "tenant_export" => {
            return tool_tenant_export(state, tenant_id, operator, params.arguments).await;
        }
        "export_pack" => {
            return tool_export_pack(state, params.arguments).await;
        }
        "import_pack" | "rebase_pack" | "unsubscribe_pack" if caller.is_machine() => {
            // A pack lands, replaces or removes skill pages wholesale, authority keys included, and a
            // machine never changes those (the skill-authority gate) — admin role or not.
            return Err(JsonRpcError::forbidden(format!(
                "`{}` changes skill pages and their authority keys; a machine caller (an agent \
                 run, a narrowed or delegated token) never does, admin role or not. Ask a person \
                 with `escurel:admin`",
                params.name
            )));
        }
        "import_pack" => {
            return tool_import_pack(state, params.arguments).await;
        }
        "list_packs" => {
            return tool_list_packs(state).await;
        }
        "rebase_pack" => {
            return tool_rebase_pack(state, params.arguments).await;
        }
        "unsubscribe_pack" => {
            return tool_unsubscribe_pack(state, params.arguments).await;
        }
        "submit_promotion" => {
            return tool_submit_promotion(state, subject, params.arguments).await;
        }
        "tenant_import" => {
            return tool_tenant_import(state, tenant_id, operator, params.arguments).await;
        }
        "attach_external" => {
            return tool_attach_external(state, params.arguments).await;
        }
        "embedding_reload" => {
            return tool_embedding_reload(state).await;
        }
        "rebuild" => {
            return tool_rebuild(state, params.arguments).await;
        }
        "compact_lanes" => {
            return tool_compact_lanes(state, tenant_id, operator, params.arguments).await;
        }
        "migrate_kind" => {
            return tool_migrate_kind(state, params.arguments).await;
        }
        "publish_snapshot" => {
            return tool_publish_snapshot(state, params.arguments).await;
        }
        // Outbound-webhook delivery log (observability). Needs only the
        // webhook handle on AppState, so it routes before the indexer gate.
        "admin_webhook_deliveries" => {
            return tool_admin_webhook_deliveries(state, params.arguments);
        }
        _ => {}
    }

    let indexer = current_indexer.as_ref().ok_or_else(|| {
        JsonRpcError::internal("server has no indexer wired; tools/call is unavailable")
    })?;

    match params.name.as_str() {
        "list_skills" => tool_list_skills(indexer, caller).await,
        "whoami" => {
            let mut me = json!({
                "subject": caller.subject,
                "tenant": indexer.tenant(),
                "is_admin": caller.is_admin,
            });
            if let Some(person) = caller.same_person {
                me["same_person"] = json!(person);
            }
            if let Some(ids) = caller.verified_identities {
                me["verified_identities"] = json!(ids);
            }
            if let Some(s) = service {
                me["service"] = json!(match s {
                    escurel_auth::ServiceRole::Runner => "runner",
                    escurel_auth::ServiceRole::Bridge => "bridge",
                });
            }
            Ok(me)
        }
        "list_instances" => {
            tool_list_instances(indexer, &state.egress, caller, params.arguments).await
        }
        "get_operation" => tool_get_operation(indexer, caller, params.arguments).await,
        "resolve" => tool_resolve(indexer, &state.egress, caller, params.arguments).await,
        "expand" => tool_expand(state, indexer, caller, params.arguments).await,
        "export_page" => tool_export_page(state, indexer, caller, params.arguments).await,
        "fetch_blob" => tool_fetch_blob(indexer, caller, event_acl, params.arguments).await,
        "put_run_transcript" => {
            tools_transcript::tool_put_run_transcript(indexer, caller, params.arguments).await
        }
        "ingest_upload" => {
            ingest::tool_ingest_upload(state, indexer, caller, is_companion, params.arguments).await
        }
        "neighbours" => tool_neighbours(indexer, caller, params.arguments).await,
        "provenance_ancestry" => tool_provenance_ancestry(indexer, caller, params.arguments).await,
        "provenance_report" => tool_provenance_report(indexer, caller, params.arguments).await,
        "search" => {
            if state.fts_refresh_enabled
                && indexer.retrieval_mode() == escurel_index::RetrievalMode::FtsOnly
            {
                let _ = indexer.refresh_fts_if_stale().await;
            }
            tool_search(indexer, caller, params.arguments).await
        }
        // A parameterized read over ONE sql_view instance's view — an
        // agent-surface tool: the per-instance ACL gates the target instance
        // (the data), so it is not admin-gated (issue #205). The legacy
        // corpus-wide `run_stored_query` twin was removed after its
        // deprecation (2026-08-14 API review, minimalism finding 3).
        "query_instance" => tool_query_instance(indexer, caller, params.arguments).await,
        "validate" => tool_validate(indexer, params.arguments).await,
        // Held writes (the `autonomy: review` gate). Agent-shaped like the
        // event surface, and write-ACL'd at CREATE — see `tools_drafts`.
        "create_draft" => {
            if restriction.is_some()
                && let Some(refusal) =
                    restricted_draft_refusal(indexer, &caller, &params.arguments).await?
            {
                return Ok(refusal);
            }
            tool_create_draft(
                state,
                indexer,
                caller,
                event_acl,
                write_acl,
                params.arguments,
            )
            .await
        }
        "list_drafts" => tool_list_drafts(indexer, caller, params.arguments).await,
        "create_branch" => tool_create_branch(state, indexer, caller, params.arguments).await,
        "list_branches" => tool_list_branches(indexer, caller, params.arguments).await,
        "merge_branch" => {
            tool_merge_branch(state, indexer, caller, write_acl, params.arguments).await
        }
        "abandon_branch" => tool_abandon_branch(indexer, caller, params.arguments).await,
        "get_draft" => tool_get_draft(indexer, caller, params.arguments).await,
        "diff_draft" => tool_diff_draft(indexer, caller, params.arguments).await,
        "list_changesets" => tool_list_changesets(indexer, caller, params.arguments).await,
        "promote_changeset" => {
            tool_promote_changeset(
                state,
                indexer,
                caller,
                event_acl,
                write_acl,
                params.arguments,
            )
            .await
        }
        "discard_changeset" => {
            tool_discard_changeset(state, indexer, caller, write_acl, params.arguments).await
        }
        "promote_draft" => {
            tool_promote_draft(
                state,
                indexer,
                caller,
                event_acl,
                write_acl,
                params.arguments,
            )
            .await
        }
        "discard_draft" => {
            tool_discard_draft(state, indexer, caller, write_acl, params.arguments).await
        }
        "file_store_proposal" => {
            tool_file_store_proposal(state, indexer, caller, write_acl, params.arguments).await
        }
        "store_restore_page" => {
            tool_store_restore_page(state, indexer, &caller, write_acl, params.arguments).await
        }
        "update_page" => {
            tool_update_page(state, indexer, caller, write_acl, params.arguments).await
        }
        "delete_page" => {
            tool_delete_page(state, indexer, caller, write_acl, params.arguments).await
        }
        "move_page" => tool_move_page(state, indexer, caller, write_acl, params.arguments).await,
        "purge_page" => {
            // Destroys the audit record `delete_page` retained — an operator
            // act. Admin-gated like the other audit-destroying tools; the
            // owner of a page may retract it, but not erase the husk.
            tool_purge_page(state, indexer, params.arguments).await
        }
        "append_message" => {
            tool_append_message(indexer, caller, write_acl, &state.chat_tx, params.arguments).await
        }
        "list_messages" => tool_list_messages(indexer, caller, write_acl, params.arguments).await,
        // Event-bus surface. Agent-shaped, so not admin-gated — but it
        // carries the `AclCaller` for the same reason the instance reads
        // do: an inbox event is unreviewed third-party text, and a shared
        // tenant must not let one caller read or claim another's captures.
        // `capture_event` uses the caller to STAMP the event's owner; the
        // other three use it to FILTER per row (`may_read_event`), under
        // `ESCUREL_EVENT_ACL`.
        "capture_event" => {
            if restriction.is_some() {
                restricted_capture_check(indexer, &caller, &params.arguments).await?;
            }
            let release_trigger = (caller.may_keep_books()
                && params.arguments["label_skill"].as_str() == Some("escurel:run")
                && params.arguments["title"].as_str() == Some("run-finished"))
            .then(|| {
                let trigger_id = params.arguments["provenance"]["runner"]["event_id"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .or_else(|| {
                        params.arguments["provenance"]["runner"]["root_event_id"]
                            .as_str()
                            .filter(|s| !s.is_empty())
                    })
                    .map(str::to_owned)?;
                let finished_status = params.arguments["body"]
                    .as_str()
                    .and_then(|b| serde_json::from_str::<Value>(b).ok())
                    .and_then(|v| v.get("status").and_then(Value::as_str).map(str::to_owned));
                Some((trigger_id, finished_status))
            })
            .flatten();
            let captured = tool_capture_event(
                indexer,
                caller,
                bridge,
                event_acl,
                write_acl,
                state.webhook.as_ref(),
                &state.events_tx,
                params.arguments,
            )
            .await?;
            // A finished run stops `list_inbox` diagnostics from reporting `claimed`.
            // Converged no-ops / completed / planned runs record a `(processed)` tombstone
            // so a second runner cannot re-claim and double-fire an unassigned trigger
            // (e.g. a scheduled tick); failed / cancelled runs call `unclaim` so operator
            // retry / requeue continues working.
            if let Some((trigger_event_id, finished_status)) = release_trigger {
                let res = match finished_status.as_deref() {
                    Some("processed" | "completed" | "planned") => state
                        .event_claims
                        .release(&trigger_event_id, chrono::Utc::now().timestamp_millis()),
                    _ => state.event_claims.unclaim(&trigger_event_id),
                };
                if let Err(e) = res {
                    tracing::warn!(
                        event_id = %trigger_event_id,
                        error = %e,
                        "run-finished: claim not released"
                    );
                }
            }
            Ok(captured)
        }
        "start_operation" => {
            tool_start_operation(
                indexer,
                caller,
                state.webhook.as_ref(),
                &state.events_tx,
                state.operation_slug_secret.as_deref(),
                params.arguments,
            )
            .await
        }
        "list_inbox" => {
            tool_list_inbox(
                indexer,
                &state.event_claims,
                caller,
                event_acl,
                params.arguments,
            )
            .await
        }
        "report_progress" => {
            tool_report_progress(
                indexer,
                caller,
                &state.events_tx,
                state.run_progress_keep,
                params.arguments,
            )
            .await
        }
        "report_runner_status" => {
            tool_report_runner_status(indexer, caller, params.arguments).await
        }
        "claim_event" => {
            tools_runtimes::tool_claim(
                &state.event_claims,
                indexer,
                caller,
                tools_runtimes::ClaimVerb::Claim,
                params.arguments,
            )
            .await
        }
        "renew_claim" => {
            tools_runtimes::tool_claim(
                &state.event_claims,
                indexer,
                caller,
                tools_runtimes::ClaimVerb::Renew,
                params.arguments,
            )
            .await
        }
        "list_runtimes" => tools_runtimes::tool_list_runtimes(indexer, caller).await,
        "mint_agent_token" => {
            tools_mint::tool_mint_agent_token(state, indexer, caller, params.arguments).await
        }
        "mint_run_token" => {
            tools_mint::tool_mint_run_token(state, indexer, caller, params.arguments).await
        }
        "mint_user_token" => {
            tools_mint::tool_mint_user_token(state, indexer, caller, params.arguments).await
        }
        "issue_agent_token" => {
            tools_mint::tool_issue_agent_token(state, indexer, caller, params.arguments).await
        }
        "revoke_agent_tokens" => {
            tools_mint::tool_revoke_agent_tokens(
                state,
                indexer,
                caller,
                write_acl,
                params.arguments,
            )
            .await
        }
        "get_run_tool_calls" => {
            tools_tool_calls::tool_get_run_tool_calls(indexer, caller, event_acl, params.arguments)
                .await
        }
        "list_lineage" => tool_list_lineage(indexer, caller, event_acl, params.arguments).await,
        "list_events" => {
            // A by-id lookup also says who holds the event's claim lease (#818).
            let by_id = params.arguments["event_id"].as_str().map(str::to_owned);
            let mut listed = tool_list_events(indexer, caller, event_acl, params.arguments).await?;
            if let Some(id) = by_id
                && listed["events"].as_array().is_some_and(|e| !e.is_empty())
                && let Some(claim) = tools_runtimes::claim_view(&state.event_claims, &id)
            {
                listed["claim"] = claim;
            }
            Ok(listed)
        }
        "list_snapshots" => tool_list_snapshots(indexer, caller, params.arguments).await,
        "list_op_authors" => {
            tool_list_op_authors(
                state.crdt_backend.as_ref(),
                indexer,
                caller,
                params.arguments,
            )
            .await
        }
        "assign_event" => {
            let event_id = params.arguments["event_id"].as_str().map(str::to_owned);
            let assigned = tool_assign_event(
                indexer,
                caller,
                event_acl,
                &state.assigned_tx,
                params.arguments,
            )
            .await?;
            // An assigned event is done: its claim lease has nothing left to guard.
            if let Some(id) = event_id
                && let Err(e) = state
                    .event_claims
                    .release(&id, crate::event_claims::now_ms())
            {
                tracing::warn!(event_id = %id, error = %e, "assign_event: claim not released");
            }
            Ok(assigned)
        }
        "dismiss_event" => {
            let event_id = params.arguments["event_id"].as_str().map(str::to_owned);
            let dismissed = tool_dismiss_event(
                indexer,
                caller,
                event_acl,
                &state.assigned_tx,
                params.arguments,
            )
            .await?;
            if let Some(id) = event_id
                && let Err(e) = state
                    .event_claims
                    .release(&id, crate::event_claims::now_ms())
            {
                tracing::warn!(event_id = %id, error = %e, "dismiss_event: claim not released");
            }
            Ok(dismissed)
        }
        // Admin-gated ops tools (mirror the documented MCP admin
        // surface; delegate to the same logic as EscurelAdmin gRPC).
        "admin_quota" => tool_admin_quota(state, tenant_id, params.arguments),
        // The remote store mirror's operator tools (admin).
        "store_status" => tool_store_status(state),
        "store_sync" => tool_store_sync(state).await,
        "store_seed" => tool_store_seed(state).await,
        "store_resume" => tool_store_resume(state, params.arguments),
        "store_adopt" => tool_store_adopt(state, indexer).await,
        "store_take_over" => tool_store_take_over(state, params.arguments).await,
        "store_detach" => tool_store_detach(state, params.arguments).await,
        "store_original_ack" => tool_store_original_ack(state, params.arguments).await,
        "admin_audit" => tool_admin_audit(indexer, params.arguments).await,
        "admin_index_query" => tool_admin_index_query(indexer, params.arguments).await,
        "admin_delete_chat_history" => {
            tool_admin_delete_chat_history(indexer, params.arguments).await
        }
        "admin_purge_events" => tool_admin_purge_events(indexer, caller, params.arguments).await,
        "usage_report" => tools_usage::tool_usage_report(indexer, params.arguments).await,
        "admin_list_lanes" => tool_admin_list_lanes(indexer),
        "admin_lane_keys" => tool_admin_lane_keys(indexer, params.arguments).await,
        "admin_lane_blob" => tool_admin_lane_blob(indexer, params.arguments).await,
        // Group ACL v1: admin-only membership mutation + read (D14). Gated
        // here, exactly like the other operator tools; group membership is
        // the source of truth for custom-group RBAC.
        "add_group_member" => tool_add_group_member(indexer, subject, params.arguments).await,
        "remove_group_member" => tool_remove_group_member(indexer, params.arguments).await,
        "list_group_members" => tool_list_group_members(indexer, params.arguments).await,
        // SQL-view credential registry (admin-only). Secrets live
        // server-side in kb.duckdb, never in the markdown corpus (REQ-SQL-05).
        "register_credential" => {
            tool_register_credential(indexer, &state.egress, subject, params.arguments).await
        }
        "list_credentials" => tool_list_credentials(indexer).await,
        "delete_credential" => tool_delete_credential(indexer, params.arguments).await,
        "validate_bindings" => tool_validate_bindings(indexer).await,
        "create_sql_instance" => {
            tool_create_sql_instance(state, indexer, caller, params.arguments).await
        }
        // Remote-backend endpoint registry (admin-only). Base URL + auth live
        // server-side in kb.duckdb; the secret is never echoed. This is the
        // SSRF guard — a remote instance can only reach a registered endpoint.
        "register_endpoint" => {
            tool_register_endpoint(indexer, &state.egress, subject, params.arguments).await
        }
        "list_endpoints" => tool_list_endpoints(indexer).await,
        "delete_endpoint" => tool_delete_endpoint(indexer, &state.egress, params.arguments).await,
        "validate_endpoints" => tool_validate_endpoints(indexer, &state.egress).await,
        "describe_endpoint" => {
            tool_describe_endpoint(indexer, &state.egress, params.arguments).await
        }
        // Materialise a remote (openapi/mcp) overlay page from a skill that
        // declares a remote backend. Admin-only, mirroring create_sql_instance.
        "create_remote_instance" => {
            tool_create_remote_instance(state, indexer, caller, params.arguments).await
        }
        // Write-back to a remote instance's upstream. Agent tool, gated by the
        // target instance's acl.update (may_write_instance, fail-closed).
        "write_instance" => {
            tool_write_instance(indexer, &state.egress, caller, params.arguments).await
        }
        other => Err(JsonRpcError::method_not_found(format!(
            "unknown tool `{other}`"
        ))),
    }
}

// --- session tools (M4.2) --------------------------------------

#[derive(Deserialize)]
struct OpenSessionArgs {
    page_id: Option<String>,
    /// A live PERSONAL DRAFT to edit instead of a page (SPEC §7 PR-1). The
    /// session's ops mutate the held bytes; the target page does not move
    /// until the draft is promoted, which keeps every guard the draft already
    /// has. Exclusive with `page_id`.
    draft_id: Option<String>,
}

/// Whether `caller` may WRITE the page a session targets — the SAME policy
/// `update_page` enforces (`may_write_page`), applied to the session
/// surface so live co-authoring cannot route around the write ACL.
///
/// Two checks, both fail-closed on a denial:
///
/// * the **stored page** (the `move_page`/`delete_page` shape): may this
///   caller overwrite what is there? A page that does not exist yet has no
///   ACL to consult and passes — the create is then gated by…
/// * the **incoming content**, when one is supplied (the commit body at
///   `close_session`) and it parses as a page: the `update_page` shape,
///   which also catches a create-owned-by-someone-else. A body that does
///   not parse is left to `update_page_as` itself, which refuses it the
///   same way it always has.
pub(crate) async fn session_write_allowed_bool(
    ix: &Indexer,
    caller: &AclCaller<'_>,
    page_id: &str,
) -> bool {
    session_write_allowed(ix, caller, page_id, None)
        .await
        .unwrap_or(false)
}

async fn session_write_allowed(
    ix: &Indexer,
    caller: &AclCaller<'_>,
    page_id: &str,
    incoming: Option<&str>,
) -> Result<bool, JsonRpcError> {
    if let Some(existing) = ix
        .read_page_markdown(page_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("session acl read: {e}")))?
        && !ix
            .may_write_page(caller, page_id, &existing)
            .await
            .map_err(|e| JsonRpcError::internal(format!("session acl: {e}")))?
    {
        return Ok(false);
    }
    if let Some(incoming) = incoming.filter(|c| escurel_md::parse(c).is_ok())
        && !ix
            .may_write_page(caller, page_id, incoming)
            .await
            .map_err(|e| JsonRpcError::internal(format!("session acl: {e}")))?
    {
        return Ok(false);
    }
    Ok(true)
}

/// The draft a session may be opened on, or a refusal.
///
/// A held draft is PERSONAL until it is promoted (SPEC §7): its author is the
/// only one who may edit it, admin aside. That is stricter than the page ACL
/// `list_drafts` reads, and deliberately so — a colleague who may write the
/// target page still has no business typing into someone's unfinished work.
///
/// Absence and denial are ONE answer. "No such draft" and "not yours" must
/// read identically, or the refusal becomes an oracle for what other people
/// are drafting. A decided draft is the exception: the caller already knows it
/// exists, so `already_decided` is the honest answer and the useful one.
async fn open_draft_for_session(
    ix: &Indexer,
    caller: &AclCaller<'_>,
    draft_id: &str,
) -> Result<escurel_index::drafts::DraftInfo, JsonRpcError> {
    let denied = || {
        JsonRpcError {
            code: -32000,
            message: "open_session: no such draft, or not yours to edit".to_owned(),
            data: None,
        }
        .with_code("forbidden", false)
    };
    let draft = ix
        .get_draft(draft_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("open_session draft: {e}")))?
        .ok_or_else(denied)?;
    // A store proposal holds what the remote store holds; it is never edited
    // in place. A correction is an acceptance with changes.
    if draft.is_store_proposal() {
        return Err(JsonRpcError {
            code: -32000,
            message: format!(
                "open_session: draft `{draft_id}` is a store proposal (an edit in the remote \
                 store) and cannot be edited in a session; accept it with changes \
                 (`promote_draft` with `content`) instead"
            ),
            data: None,
        }
        .with_code("store_proposal", false));
    }
    if !draft_session_owner_permitted(caller, &draft) {
        return Err(denied());
    }
    if draft.status != "open" {
        return Err(JsonRpcError {
            code: -32000,
            message: format!(
                "open_session: draft `{draft_id}` was already {} — there is nothing left to edit",
                draft.status
            ),
            data: None,
        }
        .with_code("already_decided", false));
    }
    Ok(draft)
}

/// Who may open, edit or commit a draft session: admin, or the draft's author.
/// A machine caller must also belong to the run that created the draft, so a
/// second run that shares a service subject cannot edit another run's draft.
fn draft_session_owner_permitted(
    caller: &AclCaller<'_>,
    draft: &escurel_index::drafts::DraftInfo,
) -> bool {
    caller.is_admin
        || (draft.author == caller.subject
            && (!tools_write::is_machine_caller(caller)
                || (caller.run_id.is_some() && draft.run_id.as_deref() == caller.run_id)))
}

#[allow(clippy::too_many_arguments)]
async fn tool_open_session(
    backend: Option<&Arc<dyn CrdtBackend>>,
    indexer: Option<&Indexer>,
    sessions: Arc<SessionManager>,
    quota: Option<&Arc<QuotaManager>>,
    tenant_id: &str,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: OpenSessionArgs = parse_args(args, "open_session")?;
    let backend = backend
        .ok_or_else(|| JsonRpcError::internal("live CRDT mode not enabled on this server"))?;

    // A session edits a page or a draft, never both and never neither: the two
    // commit to different places, so an ambiguous target has no safe reading.
    let (page_id, draft) = match (&a.page_id, &a.draft_id) {
        (Some(_), Some(_)) => {
            return Err(JsonRpcError::invalid_params(
                "open_session: name `page_id` or `draft_id`, not both",
            ));
        }
        (None, None) => {
            return Err(JsonRpcError::invalid_params(
                "open_session: name the page (`page_id`) or the draft (`draft_id`) to edit",
            ));
        }
        (Some(page_id), None) => {
            // `draft:` is the session-key namespace for held bytes. A page id
            // is always a repo-relative `markdown/...` path, so one starting
            // with the prefix is a forged draft key — it would seize the real
            // author's one-session-per-draft reservation and route the commit
            // into the draft store.
            if page_id.starts_with(crate::session::DRAFT_KEY_PREFIX) {
                return Err(JsonRpcError::invalid_params(format!(
                    "open_session: `{}` is not a page id; name a draft with `draft_id`",
                    crate::session::DRAFT_KEY_PREFIX
                )));
            }
            (page_id.clone(), None)
        }
        (None, Some(draft_id)) => {
            let ix = indexer.ok_or_else(|| {
                JsonRpcError::internal("open_session: drafts need an indexed corpus")
            })?;
            let draft = open_draft_for_session(ix, &caller, draft_id).await?;
            (draft.target_page_id.clone(), Some(draft))
        }
    };

    // Base-layer guard (REQ-LAYER-02): live co-authoring must not bypass
    // the `update_page` read-only guard — an open session's `apply_op`
    // stream would edit a base page byte by byte. The reserved-prefix
    // half is static (no indexer needed) and race-free.
    if page_id.starts_with(escurel_index::pack::RESERVED_BASE_PREFIX) {
        return Err(JsonRpcError {
            code: -32000,
            message: format!(
                "layer_read_only: page `{}` is under the reserved `{}` namespace — \
                 pack-managed, read-only at this node",
                page_id,
                escurel_index::pack::RESERVED_BASE_PREFIX
            ),
            data: None,
        }
        .with_code("layer_read_only", false));
    }
    // Session-only servers (`indexer = None`) have no page corpus, so no
    // stored base pages to guard beyond the prefix above.
    if let Some(ix) = indexer {
        let layer = ix
            .page_layer(&page_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("open_session layer guard: {e}")))?;
        if let Some(layer) = layer.filter(|l| l.starts_with("base@")) {
            return Err(JsonRpcError {
                code: -32000,
                message: format!(
                    "layer_read_only: page `{}` is layer `{layer}` — imported from a \
                     subscribed pack and read-only at this node; author an overlay \
                     page to specialise it",
                    page_id
                ),
                data: None,
            }
            .with_code("layer_read_only", false));
        }
    }

    // Write-ACL gate: an open session's `apply_op` stream edits the page
    // byte by byte, so opening one is gated by the SAME write policy
    // `update_page` enforces — a caller `update_page` would refuse must
    // not get a session instead. Mirrors the WS attach gate (#352), on
    // the write side. Session-only servers (`indexer = None`) have no
    // page corpus, so no ACL exists to enforce.
    // A session on a page that does not exist has no policy behind it, and
    // the gate below reads the STORED page to decide — so with nothing to
    // read it decides nothing and allows. #410 closed the case where the page
    // existed and the caller was outside its ACL; this is the same fail-open
    // reached through absence, and it is not hypothetical: the caller gets a
    // session id, `head_version: "v0"` and a `/ws` URL for a page nobody
    // wrote. Refusal is the only honest answer, and it must not distinguish
    // "no such page" from "not yours" — the two are one message on purpose.
    //
    // Session-only servers (`indexer = None`) keep their behaviour: they have
    // no page corpus, so absence is their normal state rather than a gap.
    // A DRAFT session is exempt: `open_draft_for_session` has already decided
    // whose it is, and a draft may legitimately propose a page that does not
    // exist yet (`create_draft` accepts a `target_page_id` with no page behind
    // it). Denying absence here would make exactly those drafts uneditable.
    let write_acl = write_acl.for_page(&page_id, "");
    if draft.is_none()
        && write_acl != crate::server::WriteAclMode::Off
        && let Some(ix) = indexer
        && ix
            .read_page_markdown(&page_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("open_session existence: {e}")))?
            .is_none()
    {
        return Err(JsonRpcError {
            code: -32000,
            message: format!(
                "open_session denied: caller `{}` may not open a session on `{}`",
                caller.subject, page_id
            ),
            data: None,
        }
        .with_code("forbidden", false));
    }

    if write_acl != crate::server::WriteAclMode::Off
        && let Some(ix) = indexer
        && !session_write_allowed(ix, &caller, &page_id, None).await?
    {
        if write_acl == crate::server::WriteAclMode::Log {
            tracing::warn!(
                subject = %caller.subject,
                page_id = %page_id,
                "write-ACL would deny this open_session (log mode) — allowing"
            );
        } else {
            return Err(JsonRpcError {
                code: -32000,
                message: format!(
                    "open_session denied: caller `{}` does not own instance `{}`",
                    caller.subject, page_id
                ),
                data: None,
            }
            .with_code("forbidden", false));
        }
    }

    // Acquire a session-cap permit if quota is configured.
    // Failure → JSON-RPC `-32000` quota error (mirrors the
    // existing rate-limit response shape).
    let guard = if let Some(q) = quota {
        match q.try_acquire_session(tenant_id) {
            Some(g) => Some(g),
            None => {
                return Err(JsonRpcError {
                    code: -32000,
                    message: format!(
                        "session_cap_reached: tenant `{tenant_id}` is at its concurrent_sessions cap"
                    ),
                    data: None,
                }
                .with_code("session_cap_reached", true));
            }
        }
    } else {
        None
    };

    // The page's stored markdown, so a session over a page that has content
    // starts FROM that content (#421). Read here rather than inside the
    // session manager because this is the layer that has the indexer, and a
    // session-only server (`indexer = None`) genuinely has no page to seed
    // from — its documents are the whole story.
    // A draft session starts from the DRAFT's held bytes, not the page's: the
    // point of editing a draft is to carry on from what was proposed.
    let seed = match (&draft, indexer) {
        (Some(d), _) => Some(d.content.clone()),
        (None, Some(ix)) => ix
            .read_page_markdown(&page_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("open_session seed: {e}")))?,
        (None, None) => None,
    };

    // The session key: the draft when there is one, so its document and its
    // one-session-per-target reservation stay separate from the page's.
    let key = match &draft {
        Some(d) => crate::session::draft_key(&d.draft_id),
        None => page_id.clone(),
    };

    // What the commit is conditioned on: the hash of the page bytes this
    // session starts from (`""` for no page, the sentinel `base_sha256` uses).
    // A page commit writes the whole merged body, so `close_session` refuses
    // it when the page moved in between rather than replacing another
    // writer's change. A draft session commits to the draft row, never the
    // page, so it carries no condition; nor does a session-only server.
    let base_sha256 = match (&draft, indexer) {
        (None, Some(_)) => Some(
            seed.as_deref()
                .map(escurel_index::drafts::content_hash)
                .unwrap_or_default(),
        ),
        _ => None,
    };

    let (session_id, head) = sessions
        .open(
            Arc::clone(backend),
            &key,
            guard,
            seed.as_deref(),
            base_sha256,
            caller.subject,
        )
        .await
        .map_err(|e| session_error_to_jsonrpc(&e, "open_session"))?;

    // The document's snapshot, so the caller can be a PEER. With the text alone
    // a client can rebuild a document that reads the same and still cannot edit
    // this one: its ops would depend on its own local history, which this
    // document has never seen, so Loro holds them pending — the apply reports
    // success, the version advances, and the text does not move. Best-effort:
    // an export failure is not a reason to refuse a session a client can still
    // drive over `/ws`, where `op_ack` carries the merged content.
    let snapshot = sessions
        .snapshot_bytes(&session_id)
        .await
        .map(|bytes| B64.encode(bytes));

    Ok(json!({
        "session": session_id,
        "head_version": head.as_str(),
        "snapshot": snapshot,
        // Advisory: clients with WS support should switch to the
        // WS channel after this call. The host/scheme are not
        // injected here (the gateway doesn't know its public
        // origin); the relative path is canonical.
        "ws_url": "/ws",
    }))
}

/// `apply_op`'s arguments. Note what is NOT here: there is no way for a
/// caller to name the op's author. The principal is taken from the verified
/// token below, and an unknown field in `arguments` is ignored rather than
/// read (#357) — the only forgery-proof shape.
#[derive(Deserialize)]
struct ApplyOpArgs {
    session: String,
    op: String,
}

async fn tool_apply_op(
    state: &crate::server::AppState,
    indexer: Option<&Indexer>,
    sessions: Arc<SessionManager>,
    caller: AclCaller<'_>,
    subject: &str,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: ApplyOpArgs = parse_args(args, "apply_op")?;
    if state.crdt_backend.is_none() {
        return Err(JsonRpcError::internal(
            "live CRDT mode not enabled on this server",
        ));
    }

    // A session id is not authority to edit a draft from another run that
    // happens to use the same service subject.
    if let (Some(key), Some(ix)) = (sessions.page_id_of(&a.session), indexer)
        && let Some(draft_id) = crate::session::draft_id_of_key(&key)
    {
        let draft = ix
            .get_draft(draft_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("apply_op draft: {e}")))?;
        if !draft
            .as_ref()
            .is_some_and(|d| draft_session_owner_permitted(&caller, d))
        {
            return Err(JsonRpcError {
                code: -32000,
                message: "apply_op denied: draft session is not yours to edit".to_owned(),
                data: None,
            }
            .with_code("forbidden", false));
        }
    }

    // The same gate `close_session` applies, for the same reason and at the
    // same bar `open_session` set: admin passes, the opener passes, anyone
    // else must be able to write the page.
    //
    // This had NO check at all. The handler took the subject only to stamp
    // authorship and then applied the op, so a session id was a bearer
    // capability over the page it belongs to — and session ids travel in
    // tool results and logs. Both ends of a session were gated and the
    // middle, which is the part that actually edits bytes, was not.
    if !caller.is_admin && sessions.opened_by(&a.session).as_deref() != Some(subject) {
        let permitted = match (sessions.page_id_of(&a.session), indexer) {
            // A DRAFT session is personal: only its opener (its author) and
            // admin may type into it. The page-write fallback below must not
            // apply — a colleague who may write the target page still has no
            // business editing someone's unfinished draft, and a draft key
            // names no page, so that fallback would have allowed anyone
            // holding the session id.
            (Some(key), _) if crate::session::draft_id_of_key(&key).is_some() => false,
            (Some(page_id), Some(ix)) => {
                state.write_acl_for(&caller).for_page(&page_id, "")
                    == crate::server::WriteAclMode::Off
                    || session_write_allowed(ix, &caller, &page_id, None).await?
            }
            // No page behind it, or an unknown session: nothing to protect,
            // and an unknown id must not read differently from a forbidden
            // one. Mirrors `close_session`.
            _ => true,
        };
        if !permitted {
            return Err(JsonRpcError {
                code: -32000,
                message: format!(
                    "apply_op denied: caller `{subject}` neither opened session \
                     `{}` nor may write its page",
                    a.session
                ),
                data: None,
            }
            .with_code("forbidden", false));
        }
    }

    let op_bytes = B64
        .decode(a.op.as_bytes())
        .map_err(|e| JsonRpcError::invalid_params(format!("apply_op `op` is not base64: {e}")))?;
    // The op author is the verified subject, not the Loro peer id inside
    // `op_bytes` — that identifies a device, and two people sharing one
    // browser tab are two authors (#357 / CR-6).
    let mut op = Op::new(op_bytes);
    if let Some(p) = tools_write::stamped_principal(subject) {
        op = op.by(p);
    }
    let merged = sessions
        .apply(&a.session, op)
        .await
        .map_err(|e| session_error_to_jsonrpc(&e, "apply_op"))?;
    Ok(json!({
        "ok": true,
        "merged_version": merged.as_str(),
    }))
}

#[derive(Deserialize)]
struct ListOpAuthorsArgs {
    page_id: String,
}

/// `list_op_authors`: who wrote each CRDT op on a page, oldest first.
///
/// The read path for `crdt_ops.principal` (#357 / CR-6). Deliberately not
/// part of `expand`: op history is unbounded, and a page read should not
/// carry it. Deliberately not the op BYTES either — this answers "who edited
/// this, and when", which is the audit question, without republishing the
/// document's edit payloads to anyone who can name the page.
///
/// The ops themselves live wherever the CRDT backend points (the local
/// `crdt_ops` table, or the shared attached-Postgres one) — which the backend
/// knows and the indexer does not. But the ACL decision needs the indexed
/// page, so this routes with the indexer tools and takes both. On a gateway
/// with no indexer the tool is unavailable rather than ungated: there is
/// nothing to make the decision against, and failing closed is the only
/// answer that cannot leak.
///
/// ## The gate
///
/// Authorship is metadata ABOUT the page, so it follows the page's own read
/// ACL — `may_read_instance`, the same predicate `expand` / `search` /
/// `list_instances` consult, rather than a second notion of "may read" that
/// could drift from them. Skill pages are the public catalogue and are never
/// gated, exactly as in `tool_expand`.
///
/// Denial is **absence, not error**: a refusal that said "this page exists
/// and you may not see it" would be an existence oracle, so a denied caller
/// gets the empty history a page with no ops returns. The refusal is
/// therefore byte-identical to the truthful answer for a page that is not
/// there — which is the property `list_op_authors_denial_reads_as_absence…`
/// pins.
///
/// (`open_session` on an arbitrary page is NOT gated today. That is
/// pre-existing and belongs to a deliberate pass over the whole session-tool
/// surface; an existing hole is not a licence to add another.)
async fn tool_list_op_authors(
    backend: Option<&Arc<dyn CrdtBackend>>,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: ListOpAuthorsArgs = parse_args(args, "list_op_authors")?;
    let Some(backend) = backend else {
        return Err(JsonRpcError::internal(
            "live CRDT mode not enabled on this server",
        ));
    };
    // A page_id with no indexed page has no ACL to consult and nothing to
    // protect — a bare CRDT page id, or a page that genuinely does not
    // exist. Both fall through to the empty history below.
    let readable = match indexer
        .expand(&a.page_id, None, None)
        .await
        .map_err(|e| JsonRpcError::internal(format!("list_op_authors acl: {e}")))?
    {
        Some(e) if e.page.page_kind == PageKind::Instance => indexer
            .may_read_instance(&caller, &e.page.skill, &e.frontmatter)
            .await
            .map_err(|e| JsonRpcError::internal(format!("list_op_authors acl: {e}")))?,
        _ => true,
    };
    let authors = if readable {
        backend
            .op_authors(&a.page_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("list_op_authors: {e}")))?
    } else {
        Vec::new()
    };
    Ok(json!({
        "page_id": a.page_id,
        "ops": authors.iter().map(|o| json!({
            "op_id": o.op_id,
            "hlc": o.hlc,
            "applied_at": o.applied_at,
            "principal": o.principal,
        })).collect::<Vec<_>>(),
    }))
}

#[derive(Deserialize)]
struct CloseSessionArgs {
    session: String,
    #[serde(default = "default_commit")]
    commit: bool,
}

fn default_commit() -> bool {
    true
}

/// `close_session`: end a live editing session and, on commit, **write the
/// merged body through to the indexer**.
///
/// ## Why the commit writes through (F1, Option A)
///
/// This used to call `sessions.close` and nothing else, which wrote only a
/// CRDT snapshot. `expand` composes its reply from two stores — `body` from
/// the indexer, `version` from `backend.max_hlc` — so a committed session
/// advanced the version a client reads while leaving the body it reads
/// stale. A well-behaved client that read that pair, edited, and wrote back
/// with the `base_version` it was handed took the `base == head` path, no
/// merge was attempted, and the committed session edits were overwritten.
/// That is silent data loss, and no client error could avoid it.
///
/// Hydrating `expand` from the snapshot instead would have fixed the symptom
/// and left the disease: the indexer also owns `blocks` (which feed BM25 and
/// the vector index) and `links` (which feed `neighbours` and backlinks), so
/// search still could not have found a committed edit. See
/// `docs/notes/concurrency-fix-plan.md` F1.
///
/// ## Ordering under failure
///
/// The indexer write happens **first** and the CRDT snapshot **last**:
///
/// 1. read the merged body out of the still-open session,
/// 2. take `update_page_gate` and write the indexer,
/// 3. only then `sessions.close(commit)`, which snapshots.
///
/// A failing indexer write therefore leaves the session **open and
/// retryable** rather than half-applied. The reverse order would strand a
/// committed snapshot that nothing reconciles — `escurel-crdt`'s reconciler
/// solves the opposite direction and is not wired into the server at all.
///
/// `commit = false` is a discard and still writes nothing.
async fn tool_close_session(
    state: &crate::server::AppState,
    indexer: Option<&Indexer>,
    sessions: Arc<SessionManager>,
    subject: &str,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: CloseSessionArgs = parse_args(args, "close_session")?;
    if state.crdt_backend.is_none() {
        return Err(JsonRpcError::internal(
            "live CRDT mode not enabled on this server",
        ));
    }

    // Read the merged body BEFORE closing — `close` removes the entry, after
    // which neither the content nor the page id is reachable.
    let write_through = if a.commit {
        match (sessions.page_id_of(&a.session), indexer) {
            (Some(page_id), Some(ix)) => sessions
                .current_content(&a.session)
                .await
                .map(|body| (page_id, ix, body)),
            _ => None,
        }
    } else {
        None
    };

    // **Discard is gated too, but on identity rather than the write ACL
    // (#425).** The commit path re-checks the write policy below. Discard
    // deliberately does not, so a caller whose grant was revoked mid-session
    // can still abandon their own work instead of wedging the page until the
    // idle TTL — but that exemption has to know WHOSE work it is. Without this
    // it protected anyone holding the session id, and a caller on another
    // engagement could terminate a live workshop in a room they have no
    // relationship to. No content is read, so it is not a disclosure; it is a
    // cross-engagement denial of service.
    //
    // Admin passes, as everywhere. The opener passes. Anyone else must be able
    // to write the page, which is the same bar `open_session` set.
    if !a.commit && !caller.is_admin && sessions.opened_by(&a.session).as_deref() != Some(subject) {
        let permitted = match (sessions.page_id_of(&a.session), indexer) {
            // A draft session is personal (see `apply_op`): abandoning someone
            // else's draft is not a page write anyone can inherit.
            (Some(key), _) if crate::session::draft_id_of_key(&key).is_some() => false,
            (Some(page_id), Some(ix)) => {
                state.write_acl_for(&caller).for_page(&page_id, "")
                    == crate::server::WriteAclMode::Off
                    || session_write_allowed(ix, &caller, &page_id, None).await?
            }
            // No page behind it (session-only server) or an unknown session:
            // nothing to protect, and an unknown id must not read differently
            // from a forbidden one.
            _ => true,
        };
        if !permitted {
            return Err(JsonRpcError {
                code: -32000,
                message: format!(
                    "close_session denied: caller `{subject}` neither opened \
                     session `{}` nor may write its page",
                    a.session
                ),
                data: None,
            }
            .with_code("forbidden", false));
        }
    }

    if let Some((key, ix, body)) = write_through.as_ref().and_then(|(k, ix, b)| {
        crate::session::draft_id_of_key(k).map(|d| (d.to_owned(), *ix, b.clone()))
    }) {
        // A draft session commits to the DRAFT ROW. The target page must not
        // move: that is what promotion is for, and it is where the CAS, the
        // write ACL and `already_decided` live.
        //
        // The author gate comes BEFORE the empty-body shortcut, unlike the page
        // path below. Closing a session is itself an action — it ends the
        // author's editing and frees the key — so a stranger holding the
        // session id must not be able to do it by committing nothing.
        let draft = ix
            .get_draft(&key)
            .await
            .map_err(|e| JsonRpcError::internal(format!("close_session draft: {e}")))?;
        let permitted = caller.is_admin
            || draft
                .as_ref()
                .is_some_and(|d| draft_session_owner_permitted(&caller, d));
        if !permitted {
            // The session stays open, as on the page path: the author can still
            // discard their own work. The refusal deliberately does not name the
            // draft — the caller holds a session id, not a draft id, and saying
            // which draft it is would hand them the second one.
            return Ok(json!({
                "ok": false,
                "issues": [{
                    "severity": "error",
                    "code": "forbidden",
                    "location": "frontmatter",
                    "message": format!(
                        "write denied: caller `{subject}` is not the author of this draft"
                    ),
                }],
            }));
        }
        // Empty is what a just-opened session that never received an op
        // reports; saving it would blank the draft.
        let _draft_gate = if body.trim().is_empty() {
            None
        } else {
            Some(state.update_page_gate.lock().await)
        };
        if !body.trim().is_empty() {
            // Judge the edited bytes with the draft's siblings, as `create_draft`
            // did, and keep the gate from here to the write so a linked target
            // cannot disappear in between. A refused edit leaves the stored
            // draft unchanged and the session open.
            if let Some(draft) = draft.as_ref() {
                let mut pending_targets = std::collections::HashMap::new();
                if let Some(changeset_id) = draft.changeset_id.as_deref() {
                    let members = ix.drafts_in_changeset(changeset_id).await.map_err(|e| {
                        JsonRpcError::internal(format!("close_session changeset: {e}"))
                    })?;
                    pending_targets.extend(
                        members
                            .into_iter()
                            .filter(|m| {
                                m.status == "open"
                                    && m.draft_id != draft.draft_id
                                    && m.author == draft.author
                                    && m.run_id == draft.run_id
                            })
                            .map(|m| (m.target_page_id, m.content)),
                    );
                }
                let validation = ix
                    .validate_batch_member(Some(&draft.target_page_id), &body, &pending_targets)
                    .await
                    .map_err(|e| {
                        JsonRpcError::internal(format!("close_session draft validate: {e}"))
                    })?;
                // Work in progress may be incomplete or not parse yet (it stays
                // visible to its author), so the session refuses only what no
                // later edit of a sibling can repair for it: a relation that
                // breaks the batch.
                if validation.iter().any(|i| {
                    i.severity == escurel_index::Severity::Error
                        && matches!(
                            i.code.as_str(),
                            "relation_invalid" | "relation_unresolved" | "relation_cycle"
                        )
                }) {
                    return Ok(json!({
                        "ok": false,
                        "issues": validation.iter().map(tools_read::issue_to_json).collect::<Vec<_>>(),
                    }));
                }
            }
        }
        if !body.trim().is_empty()
            && ix
                .set_draft_content(&key, &body)
                .await
                .map_err(|e| JsonRpcError::internal(format!("close_session draft write: {e}")))?
                .is_none()
        {
            // Decided under the session. The work is not landable any more, so
            // the session is closed rather than left holding its quota slot for
            // the idle TTL — but the caller is told, not silently discarded.
            sessions
                .close(&a.session, false)
                .await
                .map_err(|e| session_error_to_jsonrpc(&e, "close_session"))?;
            return Ok(json!({
                "ok": false,
                "issues": [{
                    "severity": "error",
                    "code": "already_decided",
                    "location": "frontmatter",
                    "message": "this draft was decided while the session was open; \
                                its edits were not saved",
                }],
            }));
        }
    } else if let Some((page_id, ix, body)) = write_through {
        // Empty is what a just-opened session that never received an op
        // reports. Writing it would blank the page, so a no-op session stays
        // a no-op.
        if !body.trim().is_empty() {
            // Read-only-backend / server-managed `backend_ref` guard: a session
            // op may not inject or alter `backend_ref` or commit to a read-only
            // backend (mirrors `update_page`).
            if let Some(reason) = ix
                .backend_read_only_rejection(&page_id, &body)
                .await
                .map_err(|e| JsonRpcError::internal(format!("close_session backend guard: {e}")))?
            {
                return Ok(json!({
                    "ok": false,
                    "issues": [{
                        "severity": "error",
                        "code": "backend_read_only",
                        "location": "frontmatter.backend_ref",
                        "message": reason,
                    }],
                }));
            }
            // Re-check the write ACL at COMMIT time, under the same policy
            // `update_page` enforces. The open-time gate is not enough: the
            // ACL can change while a session is open (an ownership
            // transfer, a revoked grant), and the commit is the write. A
            // refusal uses `update_page`'s own denial shape and leaves the
            // session OPEN — the caller can still discard (`commit:
            // false`), mirroring the failing-indexer-write contract below.
            let write_acl = state.write_acl_for(&caller).for_page(&page_id, &body);
            if write_acl != crate::server::WriteAclMode::Off
                && !session_write_allowed(ix, &caller, &page_id, Some(&body)).await?
            {
                if write_acl == crate::server::WriteAclMode::Log {
                    tracing::warn!(
                        subject = %caller.subject,
                        page_id = %page_id,
                        "write-ACL would deny this close_session commit (log mode) — allowing"
                    );
                } else {
                    return Ok(json!({
                        "ok": false,
                        "issues": [{
                            "severity": "error",
                            "code": "forbidden",
                            "location": "frontmatter",
                            "message": format!(
                                "write denied: caller `{}` does not own instance `{}`",
                                caller.subject, page_id
                            ),
                        }],
                    }));
                }
            }
            // The autonomy gate: a MACHINE's commit to a review skill becomes an open draft carrying the
            // session's merged body. The session is closed without a write-through; the page is untouched.
            if let Some(mut held) = tools_write::hold_if_review_required(
                state,
                ix,
                &caller,
                write_acl,
                &page_id,
                &body,
                tools_write::HoldBase::default(),
            )
            .await?
            {
                if held.get("ok") == Some(&Value::Bool(true)) {
                    let v = sessions
                        .close(&a.session, false)
                        .await
                        .map_err(|e| session_error_to_jsonrpc(&e, "close_session"))?;
                    held["final_version"] = json!(v.as_str());
                }
                return Ok(held);
            }
            let gate = state.update_page_gate.lock().await;
            // A refusal leaves the session OPEN: committing again files the draft.
            if let Some(refused) =
                tools_write::review_refusal_at_commit(ix, &caller, &page_id, Some(&body)).await?
            {
                return Ok(refused);
            }
            // The page must still be what the session started from. Decided
            // under the gate, so no write can land between this check and the
            // write-through below. A refusal leaves the session OPEN, as the
            // ACL refusal above does: its owner can still discard it.
            if let Some(base) = sessions.base_sha256(&a.session) {
                let current = ix.read_page_markdown(&page_id).await.map_err(|e| {
                    JsonRpcError::internal(format!("close_session base check: {e}"))
                })?;
                let head_sha256 = current
                    .as_deref()
                    .map(escurel_index::drafts::content_hash)
                    .unwrap_or_default();
                if head_sha256 != base {
                    return Ok(json!({
                        "ok": false,
                        "issues": [{
                            "severity": "error",
                            "code": "conflict",
                            "location": "session",
                            "message": "the page changed since this session was opened; \
                                        the commit would replace that change, so it was \
                                        not written — discard the session (`commit: false`) \
                                        and reopen it on the current page",
                        }],
                        "head_sha256": head_sha256,
                        "head_content": current,
                    }));
                }
            }
            // A skill page's authority keys, judged on the merged body against the head read under
            // the gate (a held machine commit is a draft).
            tools_write::skill_authority_refusal(
                ix,
                &caller,
                state.write_acl_for(&caller),
                &page_id,
                Some(&body),
            )
            .await?;
            // The commit is a page write, so it carries the same stamp an
            // `update_page` would (#357): the caller that closed the
            // session is the page's last writer. Per-op authorship stays in
            // `crdt_ops.principal`, which is what tells you the other
            // people whose edits are in this body.
            let (_gate, written) = crate::mirror_write::write_page(
                state,
                ix,
                gate,
                &page_id,
                &body,
                tools_write::stamped_principal(subject),
                None,
            )
            .await;
            written
                .map(|_| ())
                .map_err(|e| tools_write::write_error("close_session write-through", &e))?;
        }
    }

    let final_v = sessions
        .close(&a.session, a.commit)
        .await
        .map_err(|e| session_error_to_jsonrpc(&e, "close_session"))?;
    Ok(json!({
        "ok": true,
        "final_version": final_v.as_str(),
        "issues": [],
    }))
}

/// Map a [`SessionError`] to the JSON-RPC error envelope.
/// `UnknownSession` and the underlying LiveDoc errors both surface
/// as `-32603 internal` per the spec (the wire shape doesn't
/// have a distinct "not found" code for tools).
fn session_error_to_jsonrpc(err: &SessionError, tool: &str) -> JsonRpcError {
    let e = JsonRpcError::internal(format!("{tool}: {err}"));
    match err {
        // The caller's state problem, not a server fault: the session was
        // never opened or has been closed — reopen, don't back off. The
        // numeric code stays `-32603` (frozen wire contract); the data
        // code is what lets a client tell the two apart.
        SessionError::UnknownSession(_) => e.with_code("unknown_session", false),
        _ => e,
    }
}

// --- tools/list payload ----------------------------------------

/// MCP `tools/list` response payload. Each entry is `{ name,
/// description, inputSchema }`. The wire shape matches the
/// upstream MCP spec exactly so any conforming MCP client can
/// drive Escurel without bespoke wiring.
#[derive(Debug)]
struct JsonRpcError {
    code: i32,
    message: String,
    /// Machine-readable refusal detail: `{code, retryable, …}`.
    /// Additive — `code`/`message` are the frozen wire contract, and a
    /// client that ignores `data` behaves exactly as before. `data.code`
    /// is a stable string a client can branch on INSTEAD of parsing the
    /// message (which is one wording edit away from breaking them), and
    /// `data.retryable` is the flag `protocol.md` §Errors promised.
    data: Option<Value>,
}

impl JsonRpcError {
    /// A DOMAIN refusal from a read tool: the caller's mistake, not a protocol fault.
    ///
    /// Write tools answer a refusal as `isError: true` with `issues[{code, location, message,
    /// suggestion?}]`, which an agent can branch on and act on. Read tools used to answer the same
    /// kind of mistake as a bare JSON-RPC string (`-32602 …`, or `-32603` for what was really a
    /// client error). Returning this from a read tool gives it the same shape; [`Self::into_refusal`]
    /// converts it at the one dispatch point. JSON-RPC errors stay for malformed requests.
    fn domain(
        code: &str,
        location: &str,
        message: impl Into<String>,
        suggestion: Option<&str>,
    ) -> Self {
        let message = message.into();
        let mut issue = json!({
            "severity": "error",
            "code": code,
            "location": location,
            "message": message,
        });
        if let Some(s) = suggestion {
            issue["suggestion"] = json!(s);
        }
        Self {
            code: -32602,
            message,
            data: Some(json!({ "domain_issue": issue })),
        }
    }

    /// The refusal payload (`{ok: false, issues: [..]}`) of a [`Self::domain`] error, or the error
    /// itself when it is an ordinary protocol error.
    fn into_refusal(self) -> Result<Value, Self> {
        match self
            .data
            .as_ref()
            .and_then(|d| d.get("domain_issue"))
            .cloned()
        {
            Some(issue) => Ok(json!({ "ok": false, "issues": [issue] })),
            None => Err(self),
        }
    }

    /// Attach the machine-readable `{code, retryable}` detail.
    fn with_code(mut self, code: &str, retryable: bool) -> Self {
        self.data = Some(json!({ "code": code, "retryable": retryable }));
        self
    }
    fn method_not_found(msg: impl Into<String>) -> Self {
        Self {
            code: -32601,
            message: msg.into(),
            data: None,
        }
    }
    fn invalid_params(msg: impl Into<String>) -> Self {
        Self {
            code: -32602,
            message: msg.into(),
            data: None,
        }
    }
    fn internal(msg: impl Into<String>) -> Self {
        Self {
            code: -32603,
            message: msg.into(),
            data: None,
        }
    }
    /// The caller is authenticated but not permitted to perform the action
    /// (per-instance / chat ACL denial). App-defined code in the
    /// JSON-RPC implementation-defined server-error range.
    fn forbidden(msg: impl Into<String>) -> Self {
        Self {
            code: -32003,
            message: msg.into(),
            data: None,
        }
        .with_code("forbidden", false)
    }
    /// A precondition the server can't satisfy (e.g. an admin tool
    /// asked to act on a tenant other than the one this single-tenant
    /// gateway is bound to). Mirrors the old gRPC `FailedPrecondition`.
    fn failed_precondition(msg: impl Into<String>) -> Self {
        Self {
            code: -32002,
            message: msg.into(),
            data: None,
        }
        .with_code("failed_precondition", false)
    }
    /// A ducklake reader replica cannot serve a mutating tool — its
    /// index is a throwaway copy adopted from the lake; only the writer
    /// mutates (DuckLake PR 6). App-defined code, distinct from
    /// [`Self::unsupported_on_replica`] so a client can tell "try the
    /// writer" apart from "this surface doesn't exist here at all".
    fn read_only_replica(tool: impl Into<String>) -> Self {
        let tool = tool.into();
        Self {
            code: -32004,
            message: format!(
                "`{tool}` is unavailable: this is a read-only ducklake replica; \
                 retry against the writer instance"
            ),
            data: None,
        }
        .with_code("read_only_replica", true)
    }
    /// A ducklake reader replica has no CRDT/session backend at all
    /// (`crdt_backend: None`), and its chat/events surfaces are
    /// unsupported UNLESS the deployment's shared attached-Postgres
    /// backend is wired (`has_shared_chat`/`has_shared_events`, DuckLake
    /// PRs 8-9). Re-homing the remaining CRDT/session surface off the
    /// writer (Phase B) is PR 10, not built yet.
    fn unsupported_on_replica(tool: impl Into<String>) -> Self {
        let tool = tool.into();
        Self {
            code: -32005,
            message: format!(
                "`{tool}` is unsupported on a ducklake replica: no chat/events/CRDT \
                 backend is wired here"
            ),
            data: None,
        }
        .with_code("unsupported_on_replica", false)
    }
    /// `publish_snapshot` has no lake to publish to — the single-file
    /// backend (`ESCUREL_INDEX_BACKEND` unset or `single-file`), which
    /// never publishes snapshots at all (DuckLake PR 7). Distinct from
    /// [`Self::read_only_replica`] (a reader IS ducklake-backed, just
    /// not the writer) so a client can tell "wrong backend entirely"
    /// apart from "wrong instance of the right backend".
    fn publish_unavailable(reason: impl Into<String>) -> Self {
        Self {
            code: -32006,
            message: format!("`publish_snapshot` is unavailable: {}", reason.into()),
            data: None,
        }
        .with_code("publish_unavailable", false)
    }
    fn into_response(self, id: Value) -> axum::response::Response {
        (
            StatusCode::OK,
            Json(json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": match self.data {
                    Some(data) => {
                        json!({ "code": self.code, "message": self.message, "data": data })
                    }
                    None => json!({ "code": self.code, "message": self.message }),
                },
            })),
        )
            .into_response()
    }
}

fn error_response(id: Value, code: i32, msg: impl Into<String>) -> axum::response::Response {
    JsonRpcError {
        code,
        message: msg.into(),
        data: None,
    }
    .into_response(id)
}

#[cfg(test)]
mod search_fusion_tests {
    use super::*;

    fn args(q: Option<&str>, queries: Option<Vec<&str>>) -> SearchArgs {
        SearchArgs {
            q: q.map(str::to_owned),
            queries: queries.map(|v| v.into_iter().map(str::to_owned).collect()),
            k: 10,
            page_kind: None,
            skill: None,
            as_of: None,
            scenario: None,
            granularity: None,
            filter: None,
            page_id: None,
        }
    }

    #[test]
    fn effective_queries_falls_back_to_scalar_q() {
        assert_eq!(
            effective_queries(&args(Some("hello"), None)).unwrap(),
            ["hello"]
        );
    }

    #[test]
    fn effective_queries_uses_plural_and_dedups_preserving_order() {
        let v = effective_queries(&args(None, Some(vec!["a", "b", "a", " ", "c"]))).unwrap();
        assert_eq!(
            v,
            ["a", "b", "c"],
            "blank dropped, dup 'a' removed, order kept"
        );
    }

    #[test]
    fn effective_queries_caps_variant_count() {
        let many: Vec<&str> = ["q0", "q1", "q2", "q3", "q4", "q5", "q6", "q7", "q8", "q9"].to_vec();
        let v = effective_queries(&args(None, Some(many))).unwrap();
        assert_eq!(v.len(), MAX_QUERY_VARIANTS);
    }

    #[test]
    fn effective_queries_errors_when_nothing_supplied() {
        assert!(effective_queries(&args(None, None)).is_err());
        assert!(effective_queries(&args(Some("  "), Some(vec![" "]))).is_err());
    }

    #[test]
    fn effective_queries_rejects_simultaneous_non_empty_q_and_queries() {
        assert!(effective_queries(&args(Some("alpha"), Some(vec!["beta"]))).is_err());
    }

    fn hit(page_id: &str) -> escurel_index::SearchHit {
        escurel_index::SearchHit {
            page_id: page_id.to_owned(),
            slug: None,
            skill: "note".to_owned(),
            page_kind: PageKind::Instance,
            anchor: None,
            snippet: String::new(),
            score: 0.0,
            similarity: 0.0,
            frontmatter_excerpt: json!({}),
        }
    }

    #[test]
    fn rrf_fuse_many_rewards_pages_found_by_multiple_lanes() {
        // `p_shared` is rank-0 in two lanes; `p_a`/`p_b` appear once each.
        // The page two lanes agree on must outrank the singletons.
        let lane_a = vec![hit("p_shared"), hit("p_a")];
        let lane_b = vec![hit("p_shared"), hit("p_b")];
        let fused = rrf_fuse_many(vec![lane_a, lane_b], 10);
        assert_eq!(fused[0].page_id, "p_shared");
        assert_eq!(fused.len(), 3, "exactly the union of distinct pages");
        assert!(fused.windows(2).all(|w| w[0].score >= w[1].score));
    }

    #[test]
    fn rrf_fuse_many_caps_to_requested_size() {
        let lane: Vec<_> = (0..20).map(|i| hit(&format!("p{i}"))).collect();
        let fused = rrf_fuse_many(vec![lane], 5);
        assert_eq!(fused.len(), 5);
    }
}

#[cfg(test)]
mod registry_conformance {
    //! Dispatch arms and the discovery payload must name the same tools.
    //!
    //! R2 of `docs/notes/complexity-reduction-plan.md` folded the execution
    //! labels into the tool definitions, which removed one of the three
    //! registries outright. The third — the `match params.name.as_str()` arms
    //! in [`dispatch_tools_call`] — cannot be folded the same way: each handler
    //! takes a different dependency set (indexer, sessions, CRDT backend, ACL
    //! caller, role), and forcing them behind one signature would add more code
    //! than it removed and obscure exactly the wiring a reader needs to see.
    //!
    //! So the arms stay a `match`, and this test makes the drift mechanical
    //! instead of hoped-for. It reads this file's own source, which sounds
    //! grubby but is the only way to enumerate match arms without introducing a
    //! *fourth* hand-maintained list — the very thing R2 is about.
    //!
    //! `tests/tool_registry_conformance.rs` covers the same invariant from
    //! outside, over the wire, but against a hand-written list of 8 names. This
    //! covers all of them and needs no maintenance. Both are worth having: that
    //! one proves the tools really answer, this one proves none was forgotten.

    use std::collections::BTreeSet;

    /// JSON-RPC methods that are dispatched by name but are not tools, so they
    /// are correctly absent from `tools/list`.
    const NON_TOOL_METHODS: &[&str] = &["initialize", "ping"];

    /// Tool names appearing as `"name" =>` arms inside `dispatch_tools_call`.
    fn dispatch_arm_names() -> BTreeSet<String> {
        let src = include_str!("mcp.rs");
        // Scope to the dispatch function so an unrelated string match elsewhere
        // in this file cannot masquerade as a tool.
        let start = src
            .find("async fn dispatch_tools_call")
            .expect("dispatch_tools_call exists");
        let body = &src[start..];
        // Brace-depth scan from the function's opening `{` rather than
        // searching for a column-0 `}`. The shortcut works under rustfmt but
        // is formatting-sensitive: a raw string or a macro body containing an
        // unindented `}` would truncate the window early and quietly shrink
        // what this test covers (codex review).
        let open = body.find('{').expect("function body");
        let mut depth = 0usize;
        let mut end = body.len();
        for (i, c) in body.char_indices().skip(open) {
            match c {
                '{' => depth += 1,
                '}' => {
                    depth -= 1;
                    if depth == 0 {
                        end = i;
                        break;
                    }
                }
                _ => {}
            }
        }

        body[..end]
            .lines()
            .filter_map(|line| {
                let t = line.trim();
                let rest = t.strip_prefix('"')?;
                let (name, tail) = rest.split_once('"')?;
                tail.trim_start().starts_with("=>").then(|| name.to_owned())
            })
            .filter(|n| {
                !n.is_empty()
                    && n.chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_')
            })
            .collect()
    }

    fn advertised_names() -> BTreeSet<String> {
        super::schema::tools_list_payload()["tools"]
            .as_array()
            .expect("tools array")
            .iter()
            .map(|t| t["name"].as_str().unwrap_or_default().to_owned())
            .collect()
    }

    #[test]
    fn the_parser_finds_the_arms_it_claims_to() {
        // Guards the test itself: a refactor that renames the function or
        // reshapes the arms would otherwise silently reduce this to a
        // comparison of two empty sets, which passes and proves nothing.
        let arms = dispatch_arm_names();
        assert!(
            arms.len() > 50,
            "expected the dispatch match to yield most of the tool surface, \
             found {}: the source parser has stopped working, not the registry",
            arms.len()
        );
        for m in NON_TOOL_METHODS {
            assert!(
                !arms.contains(*m),
                "`{m}` is dispatched outside dispatch_tools_call and must not \
                 appear here; the scoping window is wrong"
            );
        }
    }

    #[test]
    fn every_dispatchable_tool_is_advertised() {
        let missing: Vec<String> = dispatch_arm_names()
            .difference(&advertised_names())
            .filter(|n| !NON_TOOL_METHODS.contains(&n.as_str()))
            .cloned()
            .collect();
        assert!(
            missing.is_empty(),
            "callable but invisible to `tools/list`: {missing:?}\n\
             A client that has not read the source cannot discover these. This \
             is the direction that actually bit once, when a merge kept a \
             `purge_page` dispatch arm and dropped its schema entry."
        );
    }

    /// A tool's audience is declared once, and dispatch reads that declaration.
    ///
    /// This replaces a ratchet that parsed the source of `dispatch_tools_call`
    /// to check that the arms calling `require_admin` were exactly the tools
    /// advertising `scope: "admin"`. That test existed because the fact was
    /// written in two places; it is gone because the fact is now written in
    /// one. The gate consults `admin_scope_tools()`, which is derived from the
    /// same `Scope` the entry advertises, so the two cannot disagree.
    ///
    /// What is worth pinning is that the derived set is not empty or
    /// inverted — a bug there would silently open or close the whole operator
    /// surface. The wiring itself is covered behaviourally by
    /// `error_data::admin_required_carries_data_code`, which drives a real
    /// agent token at a real admin tool.
    #[test]
    fn admin_scope_is_declared_once_and_drives_the_gate() {
        let admin = super::schema::admin_scope_tools();
        assert!(
            admin.len() > 20,
            "admin set collapsed to {} — the operator surface would be open",
            admin.len()
        );
        for t in [
            "tenant_create",
            "rebuild",
            "register_credential",
            "import_pack",
        ] {
            assert!(
                admin.contains(t),
                "`{t}` is an operator tool but is not gated"
            );
        }
        for t in ["search", "expand", "update_page", "create_draft"] {
            assert!(
                !admin.contains(t),
                "`{t}` is agent surface but is admin-gated"
            );
        }
    }

    /// Every tool that can write must be refused on a reader replica.
    ///
    /// `READ_ONLY_REPLICA_TOOLS` is hand-kept, and its own doc comment states
    /// the cost of an omission: the write "is either silently discarded on the
    /// next `RefreshTask` hot-swap or, worse, never reaches the writer". Three
    /// tools were missing. Each reaches a page write:
    ///
    /// - `start_operation` calls `update_page_as` to stamp the run board;
    /// - `promote_changeset` calls `tool_promote_draft` per member, which
    ///   calls `tool_update_page` — and its single-draft sibling
    ///   `promote_draft` IS listed, with a comment explaining exactly why;
    /// - `discard_changeset` closes its members in the shared drafts table.
    ///
    /// The changeset pair is the worse half: the drafts are marked decided in
    /// the SHARED table, so the writer never re-offers them, while the page
    /// writes are discarded at the next hot-swap. An approved changeset then
    /// reports success and lands nowhere, with no way to re-promote it.
    ///
    /// Every tool that writes the local index is refused on a reader replica.
    ///
    /// This used to require remembering a name into `READ_ONLY_REPLICA_TOOLS`,
    /// and three tools were missing: `start_operation`, `promote_changeset`
    /// and `discard_changeset`. The list is now derived from each tool's own
    /// `Touches` declaration, so the only way to be absent from it is to
    /// declare that you do not write — a visible claim at the definition site
    /// rather than a silent omission in a list two files away.
    ///
    /// What is left to pin is the derivation itself: that the gate consults
    /// the registry, and that the tools we know write are in it.
    #[test]
    fn every_writing_tool_is_refused_on_a_reader_replica() {
        let gated = super::schema::writes_index_tools();
        for t in [
            "update_page",
            "delete_page",
            "promote_draft",
            "start_operation",
            "promote_changeset",
            "discard_changeset",
        ] {
            assert!(gated.contains(t), "`{t}` writes but is not reader-gated");
        }
        for t in ["search", "expand", "list_skills", "list_drafts"] {
            assert!(!gated.contains(t), "`{t}` only reads but is reader-gated");
        }
    }

    /// A tool that touches a shared surface is declared once, at the tool.
    ///
    /// The four surface lists were hand-kept and carried READS as well as
    /// writes — `list_drafts` is as gated as `create_draft`, because without
    /// the attach even the read hits a table that is not there. That is why
    /// the axis is separate from `writes_index` rather than folded into it,
    /// and why three tools had to appear in two lists at once.
    #[test]
    fn shared_surface_membership_is_declared_at_the_tool() {
        use super::schema::{Surface, surface_tools};
        let drafts = surface_tools(Surface::Drafts);
        assert!(drafts.contains(&"create_draft"), "write member missing");
        assert!(drafts.contains(&"list_drafts"), "READ member missing");
        assert!(
            surface_tools(Surface::Events).contains(&"capture_event"),
            "events member missing"
        );
        // The overlap case: writes the index AND touches a shared surface.
        let t = super::schema::touches_of("promote_draft").expect("declared");
        assert!(t.writes_index && t.surface == Some(Surface::Drafts));
    }

    #[test]
    fn every_advertised_tool_has_a_dispatch_arm() {
        let unroutable: Vec<String> = advertised_names()
            .difference(&dispatch_arm_names())
            .cloned()
            .collect();
        assert!(
            unroutable.is_empty(),
            "advertised by `tools/list` with no dispatch arm: {unroutable:?}"
        );
    }
}

#[cfg(test)]
mod run_hint_tests {
    use super::*;

    fn hint(v: &str) -> String {
        let mut h = HeaderMap::new();
        h.insert("x-escurel-run-id", v.parse().unwrap());
        run_id_hint(&h)
    }

    #[test]
    fn only_a_plain_bounded_token_is_ever_a_run_id() {
        assert_eq!(hint("01HZX-run_1:2"), "01HZX-run_1:2");
        assert_eq!(hint(&"x".repeat(65)), "", "overlong");
        assert_eq!(hint("run id with spaces"), "");
        assert_eq!(hint("a\"b"), "", "a quote would break the structured line");
        assert_eq!(run_id_hint(&HeaderMap::new()), "");
    }
}

/// [`tools_write::write_error`] as its wire JSON, for unit tests elsewhere in
/// the crate.
#[cfg(test)]
pub(crate) fn write_error_for_tests(tool: &str, e: &escurel_index::IndexerError) -> Value {
    let err = tools_write::write_error(tool, e);
    serde_json::json!({ "code": err.code, "message": err.message, "data": err.data })
}

#[cfg(test)]
mod summary_text_tests {
    use super::*;

    /// The JSON line under the `Refused:` line.
    fn details(text: &str) -> Value {
        serde_json::from_str(text.split_once('\n').expect("a details line").1).expect("json")
    }

    #[test]
    fn refusal_text_carries_head_sha_and_all_issues() {
        let text = summarise_payload(&json!({
            "ok": false,
            "issues": [
                {"code": "conflict", "message": "stale", "location": "base_sha256"},
                {"code": "other", "message": "second", "location": "x"},
            ],
            "head_sha256": "abc123",
            "head_version": "v7",
            "head_content": "---\ntoken: kept, it is the page\n---\nbody",
        }));
        assert!(text.starts_with("Refused: conflict: stale"), "{text}");
        let d = details(&text);
        assert_eq!(d["issues"].as_array().unwrap().len(), 2);
        assert_eq!(d["issues"][1]["message"], "second");
        assert_eq!(d["head_sha256"], "abc123");
        assert_eq!(d["head_version"], "v7");
        assert_eq!(
            d["head_content"],
            "---\ntoken: kept, it is the page\n---\nbody"
        );
        assert!(d.get("head_content_truncated").is_none());
    }

    #[test]
    fn refusal_text_cuts_a_long_page_on_a_character() {
        let d = details(&summarise_payload(&json!({
            "ok": false,
            "issues": [{"code": "conflict", "message": "stale"}],
            "head_content": format!("x{}", "ü".repeat(REFUSAL_HEAD_CONTENT_MAX_BYTES)),
        })));
        let kept = d["head_content"].as_str().unwrap();
        assert_eq!(kept.len(), REFUSAL_HEAD_CONTENT_MAX_BYTES - 1);
        assert_eq!(d["head_content_truncated"], true);
    }

    #[test]
    fn refusal_text_never_contains_secret_keys() {
        let text = summarise_payload(&json!({
            "ok": false,
            "issues": [{"code": "x", "message": "m", "api_key": "s3cr3t-value-1"}],
            "token": "s3cr3t-value-2",
            "debug": {"password": "s3cr3t-value-3"},
        }));
        assert!(!text.contains("s3cr3t"), "{text}");
        assert!(details(&text).get("debug").is_none(), "{text}");
    }

    #[test]
    fn nested_token_is_not_in_text() {
        let text = summarise_payload(&json!({
            "ok": true,
            "run": {"token": "s3cr3t-value-1", "input_tokens": 12},
            "list": [{"client_secret": "s3cr3t-value-2", "name": "kept"}],
            "tokens": ["s3cr3t-value-3"],
        }));
        assert!(!text.contains("s3cr3t"), "{text}");
        let v: Value = serde_json::from_str(&text).unwrap();
        assert_eq!(v["run"]["input_tokens"], 12);
        assert_eq!(v["list"][0]["name"], "kept");
    }
}
