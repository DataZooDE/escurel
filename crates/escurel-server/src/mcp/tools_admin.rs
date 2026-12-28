//! Admin-role-gated tools: tenants, packs, credentials, endpoints, lanes,
//! groups, quota, audit, rebuild and snapshot operations.
//!
//! Split out of `mcp.rs` (R1 of `docs/notes/complexity-reduction-plan.md`).
//! This is the largest coherent group in the tool surface and the one least
//! entangled with the agent-facing read/write path: every tool here is gated
//! by `require_admin` in the dispatcher before it runs.

use super::*;

// --- admin ops tools (admin-role gated) ------------------------
//
// These mirror the documented MCP admin surface and delegate to the
// same logic the gRPC `EscurelAdmin` service uses. The role gate is
// applied by the dispatcher (`require_admin`) before these run.

pub(super) fn tool_admin_quota(
    state: &crate::server::AppState,
    tenant_id: &str,
    args: Value,
) -> Result<Value, JsonRpcError> {
    // Honour the requested tenant: reject a `tenant_id` arg that names
    // a different tenant than this gateway serves, rather than silently
    // returning the caller's own snapshot.
    let req: TenantIdArgs = parse_args(args, "admin_quota")?;
    if let Some(handle) = state.indexer.as_ref() {
        ensure_tenant_matches(&handle.current(), &req.tenant_id)?;
    }
    let quota = state
        .quota
        .as_ref()
        .ok_or_else(|| JsonRpcError::internal("no quota manager wired on this server"))?;
    let s = quota.snapshot(tenant_id);
    to_value(QuotaGetResponse {
        queries_remaining: s.queries_remaining,
        writes_remaining: s.writes_remaining,
        embeds_remaining: s.embeds_remaining,
        concurrent_sessions: s.concurrent_sessions_in_use,
    })
}

#[derive(Deserialize)]
pub(super) struct WebhookDeliveriesArgs {
    #[serde(default)]
    limit: Option<usize>,
}

/// Recent outbound-webhook delivery outcomes (newest first). Observability
/// for whether captures are reaching the agent runner. `configured: false`
/// when no `ESCUREL_WEBHOOK_URL` is set (nothing is ever sent).
pub(super) fn tool_admin_webhook_deliveries(
    state: &crate::server::AppState,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: WebhookDeliveriesArgs = parse_args(args, "admin_webhook_deliveries")?;
    let limit = a.limit.unwrap_or(100).min(200);
    let (configured, records) = match state.webhook.as_ref() {
        Some(w) => (true, w.recent(limit)),
        None => (false, Vec::new()),
    };
    to_value(WebhookDeliveriesResponse {
        configured,
        deliveries: records
            .into_iter()
            .map(|d| WebhookDelivery {
                event_id: d.event_id,
                at_ms: d.at_ms,
                ok: d.ok,
                http_status: d.http_status,
                error: d.error,
            })
            .collect(),
    })
}

pub(super) async fn tool_admin_audit(
    indexer: &Indexer,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let req: TenantIdArgs = parse_args(args, "admin_audit")?;
    ensure_tenant_matches(indexer, &req.tenant_id)?;
    let drift = indexer
        .audit()
        .await
        .map_err(|e| JsonRpcError::internal(format!("admin_audit: {e}")))?;
    Ok(json!({
        "markdown_not_in_duckdb": drift.markdown_not_in_duckdb,
        "indexed_but_no_markdown": drift.indexed_but_no_markdown,
    }))
}

#[derive(Deserialize)]
pub(super) struct AdminIndexQueryArgs {
    table: String,
    #[serde(default = "default_inspect_limit")]
    limit: usize,
}

pub(super) fn default_inspect_limit() -> usize {
    100
}

pub(super) async fn tool_admin_index_query(
    indexer: &Indexer,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: AdminIndexQueryArgs = parse_args(args, "admin_index_query")?;
    let res = indexer
        .inspect_table(&a.table, a.limit)
        .await
        // Unknown-table / bad-arg errors are caller errors, not server
        // faults — surface as invalid_params.
        .map_err(|e| JsonRpcError::invalid_params(format!("admin_index_query: {e}")))?;
    Ok(json!({
        "rows": res.rows,
        "schema": res.schema.iter().map(|c| json!({
            "name": c.name,
            "type": c.type_name,
        })).collect::<Vec<_>>(),
    }))
}

// --- admin lane introspection (mirrors EscurelAdmin gRPC) ---------

/// Canonical (and only) lane this server exposes.
pub(super) const LANE_NAME: &str = "markdown";
/// Hard cap on a single `admin_lane_blob` transfer (1 MiB).
pub(super) const LANE_BLOB_MAX_BYTES: u64 = 1024 * 1024;

pub(super) fn lane_name_ok(lane: &str) -> Result<(), JsonRpcError> {
    if lane.is_empty() || lane == LANE_NAME {
        Ok(())
    } else {
        Err(JsonRpcError::invalid_params(format!(
            "unknown lane `{lane}`; this server exposes only `{LANE_NAME}`"
        )))
    }
}

pub(super) fn lane_content_type(key: &str) -> &'static str {
    if key.ends_with(".md") {
        "text/markdown"
    } else if key.ends_with(".json") {
        "application/json"
    } else {
        "application/octet-stream"
    }
}

pub(super) fn tool_admin_list_lanes(indexer: &Indexer) -> Result<Value, JsonRpcError> {
    Ok(json!({
        "lanes": [{
            "name": LANE_NAME,
            "backend": indexer.lane_store().backend(),
            "tenants_present": [indexer.tenant()],
        }],
    }))
}

#[derive(Deserialize)]
pub(super) struct AdminLaneKeysArgs {
    #[serde(default)]
    lane: String,
    #[serde(default)]
    prefix: String,
    #[serde(default)]
    limit: usize,
}

pub(super) async fn tool_admin_lane_keys(
    indexer: &Indexer,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: AdminLaneKeysArgs = parse_args(args, "admin_lane_keys")?;
    lane_name_ok(&a.lane)?;
    let store = indexer.lane_store();
    let prefix = Key::new(indexer.tenant(), a.prefix)
        .map_err(|e| JsonRpcError::invalid_params(format!("admin_lane_keys prefix: {e}")))?;
    let mut keys = store
        .list(&prefix)
        .await
        .map_err(|e| JsonRpcError::internal(format!("admin_lane_keys: {e}")))?;
    keys.sort_by(|x, y| x.path().cmp(y.path()));
    let limit = if a.limit == 0 { 100 } else { a.limit };
    let mut out = Vec::new();
    for k in keys.into_iter().take(limit) {
        let size = store
            .size(&k)
            .await
            .map_err(|e| JsonRpcError::internal(format!("admin_lane_keys size: {e}")))?;
        out.push(json!({ "key": k.path(), "size_bytes": size }));
    }
    Ok(json!({ "keys": out }))
}

#[derive(Deserialize)]
pub(super) struct AdminLaneBlobArgs {
    #[serde(default)]
    lane: String,
    key: String,
}

pub(super) async fn tool_admin_lane_blob(
    indexer: &Indexer,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: AdminLaneBlobArgs = parse_args(args, "admin_lane_blob")?;
    lane_name_ok(&a.lane)?;
    let store = indexer.lane_store();
    let key = Key::new(indexer.tenant(), a.key.clone())
        .map_err(|e| JsonRpcError::invalid_params(format!("admin_lane_blob key: {e}")))?;
    let size = store.size(&key).await.map_err(map_lane_err)?;
    if size > LANE_BLOB_MAX_BYTES {
        return Err(JsonRpcError::invalid_params(format!(
            "blob is {size} bytes, over the {LANE_BLOB_MAX_BYTES}-byte admin cap"
        )));
    }
    let bytes = store.read(&key).await.map_err(map_lane_err)?;
    to_value(AdminLaneBlobResponse {
        bytes_base64: B64.encode(&bytes),
        content_type: lane_content_type(&a.key).to_owned(),
    })
}

pub(super) fn map_lane_err(e: StoreError) -> JsonRpcError {
    match e {
        StoreError::NotFound(_) => JsonRpcError::invalid_params("lane key not found".to_owned()),
        other => JsonRpcError::internal(format!("lane: {other}")),
    }
}

#[derive(Deserialize)]
pub(super) struct AdminDeleteChatHistoryArgs {
    /// Optional; when given it must name the tenant this gateway serves (a mismatch is refused,
    /// never silently applied to the gateway's own tenant).
    #[serde(default)]
    tenant_id: String,
    #[serde(default)]
    chat_group_id: Option<String>,
    #[serde(default)]
    before_ts: Option<String>,
    #[serde(default)]
    author: Option<String>,
}

pub(super) async fn tool_admin_delete_chat_history(
    indexer: &Indexer,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: AdminDeleteChatHistoryArgs = parse_args(args, "admin_delete_chat_history")?;
    ensure_tenant_matches(indexer, &a.tenant_id)?;
    let deleted = indexer
        .delete_chat_history(
            a.chat_group_id.as_deref(),
            a.before_ts.as_deref(),
            a.author.as_deref(),
        )
        .await
        .map_err(|e| JsonRpcError::internal(format!("admin_delete_chat_history: {e}")))?;
    Ok(json!({ "ok": true, "deleted": deleted }))
}

#[derive(Deserialize)]
pub(super) struct AdminPurgeEventsArgs {
    /// Optional; when given it must name the tenant this gateway serves.
    #[serde(default)]
    tenant_id: String,
    label_skill: String,
    #[serde(default)]
    before_ts: Option<String>,
    #[serde(default)]
    keep_latest: Option<u32>,
    /// Delete for real; absent/false = count only.
    #[serde(default)]
    apply: bool,
    #[serde(default)]
    allow_protected: bool,
}

pub(super) async fn tool_admin_purge_events(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: AdminPurgeEventsArgs = parse_args(args, "admin_purge_events")?;
    ensure_tenant_matches(indexer, &a.tenant_id)?;
    // The runner mints its harnesses ADMIN run tokens, so the admin scope alone is not an operator: a
    // prompt-injected agent run could otherwise erase the write-back witnesses (a re-promote would then
    // apply upstream twice) and the purge's own audit row. A machine may count (a dry run) but not
    // delete, and never touches an audit label.
    if super::tools_write::is_machine_caller(&caller) && (a.apply || a.allow_protected) {
        return Err(JsonRpcError::invalid_params(
            "admin_purge_events: an agent run (machine caller) may only count what a purge would \
             remove; deleting events, or reaching for an audit label, is an operator's call"
                .to_owned(),
        ));
    }
    let spec = escurel_index::PurgeSpec::new(
        &a.label_skill,
        a.before_ts.as_deref().filter(|s| !s.is_empty()),
        a.keep_latest.map(|n| n as usize),
        a.allow_protected,
    )
    .map_err(JsonRpcError::invalid_params)?;
    let report = indexer
        .purge_events(&spec, a.apply)
        .await
        .map_err(|e| JsonRpcError::internal(format!("admin_purge_events: {e}")))?;
    Ok(json!({
        "ok": true,
        "label_skill": report.label_skill,
        "total": report.total,
        "matched": report.matched,
        "kept": report.kept,
        "deleted": report.deleted,
        "dry_run": report.dry_run,
        "audit_event_id": report.audit_event_id,
    }))
}

#[derive(Deserialize)]
pub(super) struct GroupMemberArgs {
    group_id: String,
    subject: String,
}

#[derive(Deserialize)]
pub(super) struct ListGroupMembersArgs {
    group_id: String,
}

pub(super) async fn tool_add_group_member(
    indexer: &Indexer,
    added_by: &str,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: GroupMemberArgs = parse_args(args, "add_group_member")?;
    indexer
        .add_group_member(&a.group_id, &a.subject, Some(added_by))
        .await
        .map_err(|e| JsonRpcError::internal(format!("add_group_member: {e}")))?;
    Ok(json!({ "ok": true }))
}

pub(super) async fn tool_remove_group_member(
    indexer: &Indexer,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: GroupMemberArgs = parse_args(args, "remove_group_member")?;
    indexer
        .remove_group_member(&a.group_id, &a.subject)
        .await
        .map_err(|e| JsonRpcError::internal(format!("remove_group_member: {e}")))?;
    Ok(json!({ "ok": true }))
}

pub(super) async fn tool_list_group_members(
    indexer: &Indexer,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: ListGroupMembersArgs = parse_args(args, "list_group_members")?;
    let members = indexer
        .list_group_members(&a.group_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("list_group_members: {e}")))?;
    let members: Vec<Value> = members
        .into_iter()
        .map(|m| {
            json!({
                "group_id": m.group_id,
                "subject": m.subject,
                "added_at": m.added_at,
                "added_by": m.added_by,
            })
        })
        .collect();
    Ok(json!({ "members": members }))
}

#[derive(Deserialize)]
pub(super) struct RegisterCredentialArgs {
    /// The `attach` name a `sql_view` skill references.
    name: String,
    /// Connector kind (`postgres`|`mysql`|`sqlite`|`erpl`|`s3`|…).
    connector: String,
    /// A REFERENCE to the connection string (`env:ESCUREL_SECRET_<NAME>`, `gsm:<name>` or a `file:`
    /// under the operator's secret directories), resolved when the source is attached. Preferred.
    #[serde(default)]
    secret_ref: Option<String>,
    /// Secret material (DSN / secret spec) stored server-side. DEPRECATED, for development only.
    #[serde(default)]
    secret: Option<String>,
}

#[derive(Deserialize)]
pub(super) struct CredentialNameArgs {
    name: String,
}

pub(super) async fn tool_register_credential(
    indexer: &Indexer,
    egress: &crate::egress::Egress,
    created_by: &str,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: RegisterCredentialArgs = parse_args(args, "register_credential")?;
    if a.name.is_empty() || a.connector.is_empty() {
        return Err(JsonRpcError::invalid_params(
            "name and connector are required".to_owned(),
        ));
    }
    if escurel_index::backend::is_unsupported_connector(&a.connector) {
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": "connector_not_supported",
                "location": "connector",
                "message": format!(
                    "connector `{}` is not supported: MySQL / MariaDB is not tested and is refused",
                    a.connector
                ),
                "suggestion": "use `postgres` or `sqlite`, or a REST/MCP endpoint (`register_endpoint`)",
            }],
        }));
    }
    let inline = a.secret.as_deref().filter(|s| !s.is_empty());
    let reference = a.secret_ref.as_deref().filter(|s| !s.is_empty());
    let stored = match (inline, reference) {
        (Some(_), Some(_)) => {
            return Err(JsonRpcError::invalid_params(
                "give either secret_ref or secret, not both".to_owned(),
            ));
        }
        (None, None) => {
            return Err(JsonRpcError::invalid_params(
                "secret_ref (or, deprecated, secret) is required".to_owned(),
            ));
        }
        (None, Some(r)) => {
            if !escurel_index::credential_resolver::is_secret_reference(r) {
                return Err(JsonRpcError::invalid_params(
                    "secret_ref must be env:NAME, gsm:NAME or file:/path".to_owned(),
                ));
            }
            // What may be NAMED is the operator's call; lexical, so it answers the same for a file
            // that exists and one that does not.
            if !egress.policy().secrets.permits(indexer.tenant(), r) {
                return Err(JsonRpcError::invalid_params(format!(
                    "secret_ref `{r}` is not permitted by this gateway's secret policy: use \
                     `gsm:NAME`, `env:ESCUREL_SECRET_<TENANT>__<NAME>` (or a name the operator \
                     allow-lists for you), or a `file:` under the operator's secret directory for \
                     your tenant (`<dir>/<tenant>/…`)"
                )));
            }
            r
        }
        (Some(s), None) => s,
    };
    indexer
        .register_credential(&a.name, &a.connector, stored, Some(created_by))
        .await
        .map_err(|e| JsonRpcError::internal(format!("register_credential: {e}")))?;
    // Never echo the secret back.
    let mut out = json!({ "ok": true, "name": a.name });
    if inline.is_some() {
        out["warning"] = json!(
            "an inline `secret` is stored in the registry; it is deprecated and for development \
             only - register a `secret_ref` (env:, gsm: or file:) instead"
        );
    }
    Ok(out)
}

pub(super) async fn tool_list_credentials(indexer: &Indexer) -> Result<Value, JsonRpcError> {
    let creds = indexer
        .list_credentials()
        .await
        .map_err(|e| JsonRpcError::internal(format!("list_credentials: {e}")))?;
    // The secret is intentionally absent from this view (REQ-SQL-05).
    let creds: Vec<Value> = creds
        .into_iter()
        .map(|c| {
            json!({
                "name": c.name,
                "connector": c.connector,
                "created_at": c.created_at,
                "created_by": c.created_by,
            })
        })
        .collect();
    Ok(json!({ "credentials": creds }))
}

pub(super) async fn tool_delete_credential(
    indexer: &Indexer,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: CredentialNameArgs = parse_args(args, "delete_credential")?;
    indexer
        .delete_credential(&a.name)
        .await
        .map_err(|e| JsonRpcError::internal(format!("delete_credential: {e}")))?;
    Ok(json!({ "ok": true }))
}

pub(super) async fn tool_validate_bindings(indexer: &Indexer) -> Result<Value, JsonRpcError> {
    let statuses = indexer
        .validate_bindings()
        .await
        .map_err(|e| JsonRpcError::internal(format!("validate_bindings: {e}")))?;
    let degraded = statuses.iter().filter(|s| s.status != "ok").count();
    let bindings: Vec<Value> = statuses
        .into_iter()
        .map(|s| {
            json!({
                "page_id": s.page_id,
                "view": s.view,
                "status": s.status,
                "detail": s.detail,
            })
        })
        .collect();
    Ok(json!({ "ok": degraded == 0, "degraded": degraded, "bindings": bindings }))
}

#[derive(Deserialize)]
pub(super) struct CreateSqlInstanceArgs {
    skill: String,
    id: String,
    #[serde(default)]
    overlay_body: Option<String>,
}

/// Admin: materialise a sql_view instance from the UI. The binding comes from
/// the skill's `backend.source` block (not the caller), so this can only
/// create instances of skills that already declare a sql_view source.
pub(super) async fn tool_create_sql_instance(
    state: &AppState,
    indexer: &std::sync::Arc<Indexer>,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: CreateSqlInstanceArgs = parse_args(args, "create_sql_instance")?;
    // A run creating (or replacing) an instance here skips `update_page`, so the review rule is
    // asked here, under the gate that covers the write.
    let _gate = state.update_page_gate.lock().await;
    let target = escurel_index::backend::rows::instance_page_id(&a.skill, &a.id);
    if let Some(refused) =
        super::tools_write::refuse_machine_removal(indexer, &caller, &target, None, "create")
            .await?
    {
        return Ok(refused);
    }
    let binding = indexer
        .skill_backend(&a.skill)
        .await
        .map_err(|e| JsonRpcError::internal(format!("create_sql_instance: {e}")))?;
    let sql_view = binding.sql_view.ok_or_else(|| {
        JsonRpcError::invalid_params(format!(
            "skill `{}` does not declare a sql_view backend.source",
            a.skill
        ))
    })?;
    let body = a.overlay_body.unwrap_or_else(|| format!("# {}\n", a.id));
    let m = escurel_index::backend::SqlViewBackend::new(std::sync::Arc::clone(indexer))
        .create_instance(&a.skill, &sql_view, &a.id, &body)
        .await
        .map_err(|e| JsonRpcError::internal(format!("create_sql_instance: {e}")))?;
    Ok(json!({ "ok": true, "page_id": m.page_id, "view": m.view }))
}

// --- remote (openapi/mcp) backend tools ------------------------
//
// The endpoint registry (admin) holds each upstream's base URL + auth
// server-side (the SSRF / secrets-in-markdown guard); a skill's
// `backend.endpoint` references a row by name. `create_remote_instance`
// materialises an overlay page + `backend_ref`; `write_instance` forwards a
// write to the bound upstream, ACL-gated on the target.

#[derive(Deserialize)]
pub(super) struct RegisterEndpointArgs {
    name: String,
    /// `openapi` | `mcp`.
    kind: String,
    base_url: String,
    /// `none` (default) | `bearer` | `api_key`.
    #[serde(default)]
    auth: Option<String>,
    /// Header name when `auth = api_key` (default `X-API-Key`).
    #[serde(default)]
    auth_header: Option<String>,
    /// A REFERENCE to the credential, resolved at call time: `env:NAME`, `gsm:NAME` (read from
    /// `ESCUREL_SECRET_<NAME>`) or `file:/path`. Preferred: no secret material is stored.
    #[serde(default)]
    secret_ref: Option<String>,
    /// DEPRECATED: bearer token / api-key MATERIAL stored in the registry (development only);
    /// never echoed. Use `secret_ref`.
    #[serde(default)]
    secret: Option<String>,
}

pub(super) async fn tool_register_endpoint(
    indexer: &Indexer,
    egress: &crate::egress::Egress,
    created_by: &str,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: RegisterEndpointArgs = parse_args(args, "register_endpoint")?;
    if a.name.is_empty() || a.base_url.is_empty() {
        return Err(JsonRpcError::invalid_params(
            "name and base_url are required".to_owned(),
        ));
    }
    if a.kind != "openapi" && a.kind != "mcp" {
        return Err(JsonRpcError::invalid_params(format!(
            "kind must be openapi|mcp, got `{}`",
            a.kind
        )));
    }
    let auth = match a.auth.as_deref().unwrap_or("none") {
        "none" => escurel_index::endpoints::EndpointAuth::None,
        "bearer" => escurel_index::endpoints::EndpointAuth::Bearer,
        "api_key" => escurel_index::endpoints::EndpointAuth::ApiKey {
            header: a
                .auth_header
                .clone()
                .unwrap_or_else(|| "X-API-Key".to_owned()),
        },
        other => {
            return Err(JsonRpcError::invalid_params(format!(
                "auth must be none|bearer|api_key, got `{other}`"
            )));
        }
    };
    let inline = a.secret.as_deref().filter(|s| !s.is_empty());
    let reference = a.secret_ref.as_deref().filter(|s| !s.is_empty());
    if inline.is_some() && reference.is_some() {
        return Err(JsonRpcError::invalid_params(
            "give either secret_ref or secret, not both".to_owned(),
        ));
    }
    if let Some(r) = reference {
        if !(r.starts_with("env:") || r.starts_with("gsm:") || r.starts_with("file:")) {
            return Err(JsonRpcError::invalid_params(
                "secret_ref must start with env:, gsm: or file:".to_owned(),
            ));
        }
        // What may be NAMED is the operator's call (never a tenant's): this check is lexical, so it
        // answers the same for a file that exists and one that does not.
        if !egress.policy().secrets.permits(indexer.tenant(), r) {
            return Err(JsonRpcError::invalid_params(format!(
                "secret_ref `{r}` is not permitted by this gateway's secret policy: use `gsm:NAME`, \
                 `env:ESCUREL_SECRET_<TENANT>__<NAME>` (or a name the operator allow-lists for you), \
                 or a `file:` under the operator's secret directory for your tenant (`<dir>/<tenant>/…`)"
            )));
        }
    }
    if !matches!(auth, escurel_index::endpoints::EndpointAuth::None)
        && inline.is_none()
        && reference.is_none()
    {
        return Err(JsonRpcError::invalid_params(
            "secret_ref (or, deprecated, secret) is required for bearer/api_key auth".to_owned(),
        ));
    }
    indexer
        .register_endpoint(
            &a.name,
            &a.kind,
            &a.base_url,
            &auth,
            reference.or(inline),
            Some(created_by),
        )
        .await
        .map_err(|e| JsonRpcError::internal(format!("register_endpoint: {e}")))?;
    // Whatever session was established with the PREVIOUS definition of this name must never be sent
    // to the new URL.
    egress.drop_mcp_session(&format!("{}:{}", indexer.tenant(), a.name));
    let warning = inline.map(|_| {
        "an inline `secret` is stored in the registry; it is deprecated and for development only \
         - register a `secret_ref` (env:, gsm: or file:) instead"
    });
    // Never echo the secret back.
    let mut out = json!({ "ok": true, "name": a.name });
    if let Some(w) = warning {
        out["warning"] = json!(w);
    }
    Ok(out)
}

pub(super) async fn tool_list_endpoints(indexer: &Indexer) -> Result<Value, JsonRpcError> {
    let eps = indexer
        .list_endpoints()
        .await
        .map_err(|e| JsonRpcError::internal(format!("list_endpoints: {e}")))?;
    // The secret is intentionally absent from this view (REQ-REMOTE-05).
    let eps: Vec<Value> = eps
        .into_iter()
        .map(|e| {
            json!({
                "name": e.name,
                "kind": e.kind,
                "base_url": e.base_url,
                "auth_scheme": e.auth_scheme,
                "created_at": e.created_at,
                "created_by": e.created_by,
                "secret_kind": e.secret_kind,
            })
        })
        .collect();
    Ok(json!({ "endpoints": eps }))
}

pub(super) async fn tool_delete_endpoint(
    indexer: &Indexer,
    egress: &crate::egress::Egress,
    args: Value,
) -> Result<Value, JsonRpcError> {
    #[derive(Deserialize)]
    struct A {
        name: String,
    }
    let a: A = parse_args(args, "delete_endpoint")?;
    indexer
        .delete_endpoint(&a.name)
        .await
        .map_err(|e| JsonRpcError::internal(format!("delete_endpoint: {e}")))?;
    egress.drop_mcp_session(&format!("{}:{}", indexer.tenant(), a.name));
    Ok(json!({ "ok": true }))
}

pub(super) async fn tool_validate_endpoints(
    indexer: &Indexer,
    egress: &crate::egress::Egress,
) -> Result<Value, JsonRpcError> {
    let eps = indexer
        .list_endpoints()
        .await
        .map_err(|e| JsonRpcError::internal(format!("validate_endpoints: {e}")))?;
    let mut out = Vec::new();
    let mut unreachable = 0usize;
    for e in eps {
        let rec = indexer
            .lookup_endpoint(&e.name)
            .await
            .map_err(|err| JsonRpcError::internal(format!("validate_endpoints: {err}")))?;
        let (status, detail) = match rec {
            Some(rec) => {
                let key = format!("{}:{}", indexer.tenant(), rec.name);
                crate::remote_backend::probe(egress, &key, &rec).await
            }
            None => (
                "unreachable".to_owned(),
                Some("endpoint vanished".to_owned()),
            ),
        };
        if status != "ok" {
            unreachable += 1;
        }
        out.push(json!({
            "name": e.name, "kind": e.kind, "status": status, "detail": detail,
        }));
    }
    Ok(json!({ "ok": unreachable == 0, "unreachable": unreachable, "endpoints": out }))
}

#[derive(Deserialize)]
pub(super) struct CreateRemoteInstanceArgs {
    skill: String,
    id: String,
    #[serde(default)]
    overlay_body: Option<String>,
}

/// Admin: materialise a remote (openapi/mcp) overlay page from a skill that
/// declares a remote backend. The binding comes from the skill's `backend:`
/// block (not the caller), mirroring `create_sql_instance`, so this can only
/// create instances of skills that already declare a remote backend whose
/// endpoint is registered.
pub(super) async fn tool_create_remote_instance(
    state: &AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: CreateRemoteInstanceArgs = parse_args(args, "create_remote_instance")?;
    // A run creating (or replacing) an instance here skips `update_page`, so the review rule is
    // asked here, under the gate that covers the write.
    let _gate = state.update_page_gate.lock().await;
    let target = escurel_index::backend::rows::instance_page_id(&a.skill, &a.id);
    if let Some(refused) =
        super::tools_write::refuse_machine_removal(indexer, &caller, &target, None, "create")
            .await?
    {
        return Ok(refused);
    }
    let binding = indexer
        .skill_backend(&a.skill)
        .await
        .map_err(|e| JsonRpcError::internal(format!("create_remote_instance: {e}")))?;
    if !binding.kind.is_remote() {
        return Err(JsonRpcError::invalid_params(format!(
            "skill `{}` does not declare a remote (openapi/mcp) backend",
            a.skill
        )));
    }
    let remote = binding.remote.ok_or_else(|| {
        JsonRpcError::invalid_params(format!(
            "skill `{}` has an incomplete remote backend binding (endpoint/read missing)",
            a.skill
        ))
    })?;
    let kind = binding.kind.as_str();
    let endpoint = remote.endpoint.clone();
    // Fail closed when the referenced endpoint is not registered.
    if indexer
        .lookup_endpoint(&endpoint)
        .await
        .map_err(|e| JsonRpcError::internal(format!("create_remote_instance: {e}")))?
        .is_none()
    {
        return Err(JsonRpcError::invalid_params(format!(
            "endpoint `{endpoint}` is not registered"
        )));
    }
    let body = a.overlay_body.unwrap_or_else(|| format!("# {}\n", a.id));
    let page_id = escurel_index::backend::rows::instance_page_id(&a.skill, &a.id);
    let content = format!(
        "---\n\
         kind: instance\n\
         skill: {skill}\n\
         id: {id}\n\
         backend_ref:\n\
        \x20 kind: {kind}\n\
        \x20 endpoint: {endpoint}\n\
         ---\n\
         {body}\n",
        skill = a.skill,
        id = a.id,
    );
    indexer
        .update_page(&page_id, &content)
        .await
        .map_err(|e| JsonRpcError::internal(format!("create_remote_instance: {e}")))?;
    Ok(json!({ "ok": true, "page_id": page_id, "kind": kind, "endpoint": endpoint }))
}

#[derive(Deserialize)]
pub(super) struct WriteInstanceArgs {
    /// The target instance id or its `[[skill::id]]` wikilink.
    #[serde(rename = "ref")]
    reference: String,
    /// The write payload forwarded to the upstream `write` op.
    #[serde(default)]
    payload: Value,
}

/// Write-back to a remote instance's upstream (openapi/mcp). Gated by the
/// target instance's `acl.update` (fail-closed; admin bypasses). A skill whose
/// binding declares no `write` op is refused.
/// The skill a `write_instance` ref names: `[[skill::id]]`, `skill::id` or an instance page path.
fn skill_of_ref(r: &str) -> Option<String> {
    let t = r.trim().trim_start_matches("[[").trim_end_matches("]]");
    if let Some((skill, _)) = t.split_once("::") {
        return Some(skill.trim().to_owned()).filter(|s| !s.is_empty());
    }
    t.strip_prefix("markdown/instances/")
        .and_then(|rest| rest.split('/').next())
        .map(str::to_owned)
        .filter(|s| !s.is_empty())
}

pub(super) async fn tool_write_instance(
    indexer: &Indexer,
    egress: &crate::egress::Egress,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: WriteInstanceArgs = parse_args(args, "write_instance")?;
    // A ROW of a `rows` skill is not a stored instance, so the lookup below finds nothing for any ref
    // form: say why, and what to do, before it fails with `no instance for ref`.
    if let Some(skill) = skill_of_ref(&a.reference) {
        let sql_rows = indexer
            .rows_source(&skill)
            .await
            .map_err(|e| JsonRpcError::internal(format!("write_instance: {e}")))?
            .is_some();
        let remote_rows = crate::remote_rows::source(indexer, &skill)
            .await
            .map_err(|e| JsonRpcError::internal(format!("write_instance: {e}")))?
            .is_some();
        if remote_rows {
            return Err(JsonRpcError::domain(
                "use_write_back",
                "ref",
                format!(
                    "the rows of `{skill}` are not written directly: propose a change with \
                     `create_draft` carrying `write_back: {{patch: {{<column>: <value>}}, \
                     base_etag: <etag>}}` (columns: `expand` -> `backend_projection.writable_columns`; \
                     etag: `backend_projection.etag`); a human reviewer promotes it"
                ),
                Some("`expand` the row to see which columns are writable"),
            ));
        }
        if sql_rows {
            return Err(JsonRpcError::domain(
                "use_write_back",
                "ref",
                format!(
                    "the rows of `{skill}` are read-only source data; write your own notes to the \
                     row's page with `update_page` (the linked markdown) instead"
                ),
                None,
            ));
        }
    }
    let link = if a.reference.starts_with("[[") {
        a.reference.clone()
    } else {
        format!("[[{}]]", a.reference)
    };
    let page = indexer
        .resolve(&link, None)
        .await
        .map_err(|e| JsonRpcError::internal(format!("write_instance: {e}")))?
        .page
        .ok_or_else(|| {
            JsonRpcError::invalid_params(format!("no instance for ref `{}`", a.reference))
        })?;
    // The rows of a `rows` skill are changed through human-gated write-back (a draft carrying a
    // `write_back` intent), never by a direct write-through.
    if crate::remote_rows::source(indexer, &page.skill)
        .await
        .map_err(|e| JsonRpcError::internal(format!("write_instance: {e}")))?
        .is_some()
    {
        return Err(JsonRpcError::invalid_params(
            "this skill's rows are changed through write-back: propose a draft with a \
             `write_back` block and have a human promote it"
                .to_owned(),
        ));
    }
    // Load the target's frontmatter (for the ACL decision) via expand.
    let expanded = indexer
        .expand(&page.page_id, None, None)
        .await
        .map_err(|e| JsonRpcError::internal(format!("write_instance: {e}")))?
        .ok_or_else(|| {
            JsonRpcError::invalid_params(format!("no instance for ref `{}`", a.reference))
        })?;
    // Gate on acl.update of the target instance (fail-closed; admin bypasses).
    let allowed = indexer
        .may_write_instance(
            &caller,
            &page.skill,
            Some(&expanded.frontmatter),
            &expanded.frontmatter,
        )
        .await
        .map_err(|e| JsonRpcError::internal(format!("write_instance acl: {e}")))?;
    if !allowed {
        return Err(JsonRpcError::invalid_params(
            "not authorised to write this instance".to_owned(),
        ));
    }
    // The autonomy gate: this forwards a write to an EXTERNAL system, with no draft in between, so a
    // machine may not do it to an instance of a skill that asks for review.
    if super::tools_write::is_machine_caller(&caller)
        && let Some((skill, by)) =
            super::tools_write::write_review_asked(indexer, &page.page_id, None).await?
    {
        return Err(JsonRpcError::domain(
            "review_required",
            "ref",
            format!(
                "`{skill}` asks for human review (`autonomy` on `{by}`): an agent run cannot write \
                 through to its source on its own"
            ),
            Some("ask a person to make the change"),
        ));
    }
    crate::remote_backend::write_instance(
        indexer,
        egress,
        &page.skill,
        page.slug.as_deref(),
        &a.payload,
    )
    .await
    .map_err(|e| JsonRpcError::internal(format!("write_instance: {e}")))
}

// --- admin tenant CRUD + long-ops (admin-role gated) -----------
//
// These port the gRPC `EscurelAdmin` business logic verbatim; only
// the transport wrapper changes. The role gate is applied by the
// dispatcher (`require_admin`) before these run. gRPC error codes
// (not_found / invalid_argument / failed_precondition) map onto the
// JSON-RPC `internal` / `invalid_params` envelope with a clear
// message.

/// `state.tenant_store` or a failed-precondition error mirroring the
/// gRPC `tenant_store()` accessor.
pub(super) fn tenant_store(state: &AppState) -> Result<&Arc<dyn TenantStore>, JsonRpcError> {
    state
        .tenant_store
        .as_ref()
        .ok_or_else(|| JsonRpcError::internal("server has no tenant_store wired"))
}

/// The CURRENT indexer from `state.indexer` (captured once per admin
/// tool call — hot-swap seam) or a failed-precondition error.
pub(super) fn admin_indexer(state: &AppState) -> Result<Arc<Indexer>, JsonRpcError> {
    state
        .indexer
        .as_ref()
        .map(IndexerHandle::current)
        .ok_or_else(|| JsonRpcError::internal("server has no indexer wired"))
}

/// Reject an admin tool whose `tenant_id` argument targets a tenant
/// other than the one this single-tenant gateway is bound to. An empty
/// arg means "this gateway's tenant" and always passes. Without this
/// guard a `--tenant other` request silently operates on / reports the
/// wrong tenant (the gRPC admin surface enforced the same match).
pub(super) fn ensure_tenant_matches(
    indexer: &Indexer,
    tenant_id: &str,
) -> Result<(), JsonRpcError> {
    if !tenant_id.is_empty() && tenant_id != indexer.tenant() {
        return Err(JsonRpcError::failed_precondition(format!(
            "tenant `{tenant_id}` does not match this gateway's tenant `{}`",
            indexer.tenant()
        )));
    }
    Ok(())
}

/// How far an admin tool's data reaches.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum TenantReach {
    /// Works on the tenant store directly: any tenant the store holds is reachable by an operator.
    Store,
    /// Works on this gateway's own index / lanes: only the served tenant is reachable, by anyone.
    Served,
}

/// The ONE decision for a cross-tenant `tenant_id` argument of an admin tool. An empty argument or
/// the credential's own tenant always passes. Any other tenant needs an OPERATOR credential, and
/// even an operator reaches it only when the tool works on the tenant store (`TenantReach::Store`):
/// a tool bound to this gateway's index or lanes would otherwise act on the served tenant under a
/// foreign name, so it is refused and the caller is told to ask the gateway that serves that tenant.
pub(super) fn ensure_tenant_access(
    credential_tenant: &str,
    operator: bool,
    tenant_id: &str,
    reach: TenantReach,
) -> Result<(), JsonRpcError> {
    if tenant_id.is_empty() || tenant_id == credential_tenant {
        return Ok(());
    }
    if !operator {
        return Err(JsonRpcError::failed_precondition(format!(
            "tenant `{tenant_id}` does not match this gateway's tenant `{credential_tenant}`; \
             acting on another tenant needs an operator credential"
        )));
    }
    match reach {
        TenantReach::Store => Ok(()),
        TenantReach::Served => Err(JsonRpcError::failed_precondition(format!(
            "tenant `{tenant_id}` does not match this gateway's tenant `{credential_tenant}`: \
             it is served by another gateway, send the call there"
        ))),
    }
}

/// Map an `AdminError` onto the JSON-RPC envelope, mirroring the
/// gRPC status mapping: invalid id → invalid_params; everything else
/// (already-exists, I/O, duckdb) → internal.
pub(super) fn map_admin_err(e: escurel_admin::AdminError) -> JsonRpcError {
    match e {
        escurel_admin::AdminError::InvalidTenantId(_)
        | escurel_admin::AdminError::SecretNamespace { .. } => {
            JsonRpcError::invalid_params(e.to_string())
        }
        other => JsonRpcError::internal(other.to_string()),
    }
}

#[derive(Deserialize)]
pub(super) struct TenantSpecArgs {
    #[serde(default)]
    tenant_id: String,
    /// Optional so `tenant_update` is a **partial** update (#247): a field
    /// omitted from the request keeps its current value.
    #[serde(default)]
    display_name: Option<String>,
    #[serde(default)]
    status: Option<escurel_types::TenantStatus>,
    #[serde(default)]
    quotas: Option<escurel_types::QuotaOverride>,
    #[serde(default)]
    embedding_provider: Option<escurel_types::EmbeddingSpec>,
    /// Absent = leave it; `null` = clear it (the gateway's retention again).
    #[serde(default, deserialize_with = "present_or_null")]
    transcript_retention_days: Option<Option<u32>>,
}

/// A field that may be absent (`None`), `null` (`Some(None)`) or a value.
fn present_or_null<'de, D, T>(de: D) -> Result<Option<Option<T>>, D::Error>
where
    D: serde::Deserializer<'de>,
    T: Deserialize<'de>,
{
    Option::<T>::deserialize(de).map(Some)
}

/// Convert the persisted admin spec into the wire spec. The lifecycle/quota/
/// embedding sub-types are shared from `escurel-types`, so this is a plain move.
pub(super) fn admin_to_wire(s: AdminTenantSpec) -> TypesTenantSpec {
    TypesTenantSpec {
        tenant_id: s.tenant_id,
        display_name: s.display_name,
        status: s.status,
        quotas: s.quotas,
        embedding_provider: s.embedding_provider,
        transcript_retention_days: s.transcript_retention_days,
    }
}

#[derive(Deserialize)]
pub(super) struct TenantIdArgs {
    #[serde(default)]
    tenant_id: String,
}

pub(super) async fn tool_tenant_create(
    state: &AppState,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: TenantSpecArgs = parse_args(args, "tenant_create")?;
    let store = tenant_store(state)?.clone();
    let spec = AdminTenantSpec {
        tenant_id: a.tenant_id,
        display_name: a.display_name.unwrap_or_default(),
        status: a.status.unwrap_or_default(),
        quotas: a.quotas,
        embedding_provider: a.embedding_provider,
        transcript_retention_days: a.transcript_retention_days.flatten(),
    };
    store.create(&spec).await.map_err(map_admin_err)?;
    to_value(TenantCreateResponse {
        spec: Some(admin_to_wire(spec)),
    })
}

pub(super) async fn tool_tenant_list(state: &AppState) -> Result<Value, JsonRpcError> {
    let store = tenant_store(state)?.clone();
    let specs = store.list().await.map_err(map_admin_err)?;
    to_value(TenantListResponse {
        tenants: specs.into_iter().map(admin_to_wire).collect(),
    })
}

pub(super) async fn tool_tenant_get(state: &AppState, args: Value) -> Result<Value, JsonRpcError> {
    let a: TenantIdArgs = parse_args(args, "tenant_get")?;
    let store = tenant_store(state)?.clone();
    match store.get(&a.tenant_id).await.map_err(map_admin_err)? {
        None => Err(JsonRpcError::invalid_params(format!(
            "tenant `{}` not found",
            a.tenant_id
        ))),
        Some(spec) => to_value(TenantGetResponse {
            spec: Some(admin_to_wire(spec)),
        }),
    }
}

pub(super) async fn tool_tenant_update(
    state: &AppState,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: TenantSpecArgs = parse_args(args, "tenant_update")?;
    let store = tenant_store(state)?.clone();
    // Partial update (#247): read the current spec, overlay the provided
    // fields, write it back.
    let mut spec = match store.get(&a.tenant_id).await.map_err(map_admin_err)? {
        Some(s) => s,
        None => {
            return Err(JsonRpcError::invalid_params(format!(
                "tenant `{}` not found",
                a.tenant_id
            )));
        }
    };
    if let Some(dn) = a.display_name {
        spec.display_name = dn;
    }
    if let Some(st) = a.status {
        spec.status = st;
    }
    if let Some(q) = a.quotas {
        spec.quotas = Some(q);
    }
    let embedding_changed =
        a.embedding_provider.is_some() && a.embedding_provider != spec.embedding_provider;
    if let Some(ep) = a.embedding_provider {
        spec.embedding_provider = Some(ep);
    }
    // Read by the transcript sweep on its next tick: no live side effect here. `null` clears the
    // override, so the tenant takes the gateway's retention again.
    if let Some(days) = a.transcript_retention_days {
        spec.transcript_retention_days = days;
    }
    store.update(&spec).await.map_err(map_admin_err)?;

    // Live side effects apply only to the SERVED tenant (single-tenant-per-
    // process); other tenants pick the new spec up at their next boot. The
    // embedding provider moves the vector space, so it only takes effect on
    // the next boot/rebuild — hence `rebuild_required`, not a live swap.
    if state.served_tenant.as_deref() == Some(spec.tenant_id.as_str()) {
        state.tenant_suspended.store(
            matches!(spec.status, escurel_types::TenantStatus::Suspended),
            std::sync::atomic::Ordering::Relaxed,
        );
        if let (Some(q), Some(over)) = (state.quota.as_ref(), spec.quotas) {
            q.set_for_tenant(
                &spec.tenant_id,
                crate::config::apply_quota_override(escurel_quota::QuotaConfig::defaults(), over),
            );
        }
    }
    to_value(TenantUpdateResponse {
        spec: Some(admin_to_wire(spec)),
        rebuild_required: embedding_changed,
    })
}

#[derive(Deserialize)]
pub(super) struct TenantDeleteArgs {
    tenant_id: String,
    /// Confirmation token — must equal `tenant_id` for the destructive delete
    /// to proceed (protocol.md §Admin surface, platform.md §Tenant lifecycle).
    #[serde(default)]
    confirm: Option<String>,
}

pub(super) async fn tool_tenant_delete(
    state: &AppState,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: TenantDeleteArgs = parse_args(args, "tenant_delete")?;
    // Fail closed on the destructive wipe unless the caller echoes the tenant
    // id back as `confirm` — guards against a fat-fingered tenant_id.
    if a.confirm.as_deref() != Some(a.tenant_id.as_str()) {
        return Err(JsonRpcError::invalid_params(format!(
            "tenant_delete requires confirm = \"{}\" (the tenant id) to proceed",
            a.tenant_id
        )));
    }
    let store = tenant_store(state)?.clone();
    let deleted = store.delete(&a.tenant_id).await.map_err(map_admin_err)?;
    to_value(TenantDeleteResponse { deleted })
}

#[derive(Deserialize)]
pub(super) struct ExportPackArgs {
    tenant_id: String,
    #[serde(alias = "pack_id")]
    id: String,
    version: u32,
    vertical: String,
    publisher: String,
    skills: Vec<String>,
    #[serde(default)]
    include_instances: bool,
}

/// Admin: build a versioned, HMAC-signed skill pack (REQ-PACK-01/02/04)
/// from this tenant's corpus — the L3→L2 unit of distribution. Fails
/// closed when no `ESCUREL_PACK_SECRET` is configured (packs are
/// signed, always) and when any selected page trips the deterministic
/// secret scrub (INV-SECRETFREE).
pub(super) async fn tool_export_pack(state: &AppState, args: Value) -> Result<Value, JsonRpcError> {
    let a: ExportPackArgs = parse_args(args, "export_pack")?;
    let Some(secret) = state.pack_secret.clone() else {
        return Err(JsonRpcError::internal(
            "pack_secret_not_configured: export_pack refuses to build an unsigned \
             pack; set ESCUREL_PACK_SECRET",
        ));
    };
    if a.id.is_empty() || a.vertical.is_empty() || a.publisher.is_empty() || a.skills.is_empty() {
        return Err(JsonRpcError::invalid_params(
            "export_pack: id, vertical, publisher and at least one skill are required",
        ));
    }
    // Same token rules the importer enforces (defence in depth): the id
    // becomes the spoke's landing prefix + layer stamp.
    if !crate::pack::is_safe_pack_token(&a.id) || !crate::pack::is_safe_pack_token(&a.vertical) {
        return Err(JsonRpcError::invalid_params(
            "export_pack: id and vertical must be lowercase alphanumerics plus . _ - \
             (max 64 chars)",
        ));
    }
    let indexer = admin_indexer(state)?;
    // A wrong `tenant_id` must not silently export this gateway's
    // (only) tenant (mirrors `rebuild`).
    ensure_tenant_matches(&indexer, &a.tenant_id)?;

    let pages = indexer
        .collect_pack_pages(&a.skills, a.include_instances)
        .await
        .map_err(|e| match e {
            IndexerError::PackSkillMissing { .. } => JsonRpcError::invalid_params(e.to_string()),
            other => JsonRpcError::internal(format!("export_pack: {other}")),
        })?;

    // Fail-closed content hygiene BEFORE anything is bundled: one
    // credential-shaped page aborts the whole export.
    for (path, content) in &pages {
        if let Some(reason) = escurel_index::pack::pack_scrub_rejection(path, content) {
            return Err(JsonRpcError::internal(reason));
        }
    }

    // Tar + gzip on a blocking thread — the same discipline as
    // `tenant_export` (codex review: a large pack would otherwise tie
    // up a Tokio worker).
    let page_count = pages.len() as u32;
    let tarball = tokio::task::spawn_blocking(move || crate::pack::build_tarball(&pages))
        .await
        .map_err(|e| JsonRpcError::internal(format!("export_pack join error: {e}")))?
        .map_err(|e| JsonRpcError::internal(format!("export_pack tar: {e}")))?;
    let mut manifest = escurel_types::PackManifest {
        format_version: crate::pack::PACK_FORMAT_VERSION,
        id: a.id,
        version: a.version,
        vertical: a.vertical,
        publisher: a.publisher,
        page_count,
        content_hash: crate::pack::content_hash(&tarball),
        signature: String::new(),
    };
    manifest.signature = crate::pack::sign_manifest(&manifest, &secret);

    let bytes = tarball.len() as u64;
    Ok(json!({
        "manifest": manifest,
        "tarball_b64": B64.encode(&tarball),
        "bytes": bytes,
    }))
}

#[derive(Deserialize)]
pub(super) struct ImportPackArgs {
    tenant_id: String,
    manifest: escurel_types::PackManifest,
    tarball_b64: String,
    /// Loud escape hatch for REQ-SUB-03: a cross-vertical subscription
    /// is refused unless the operator explicitly overrides.
    #[serde(default)]
    allow_vertical_mismatch: bool,
}

/// Admin: import a signed skill pack as this tenant's pinned, read-only
/// **base layer** (REQ-SUB-01/02/03) — the L3→L2 coupler. Fail-closed:
/// signature + content hash verify before anything is unpacked
/// (`pack_signature_invalid`); unsafe entry paths refuse
/// (`pack_malformed`); a version change on a subscribed pack refuses
/// (`pack_version_pinned` — upgrades are an explicit future `rebase`,
/// never silent); an unrelated vertical refuses (`vertical_mismatch`)
/// unless explicitly overridden. Transport-neutral by construction: the
/// caller supplies the bytes, so an air-gapped tarball import and a
/// live pull are the same call (INV-AIRGAP).
pub(super) async fn tool_import_pack(state: &AppState, args: Value) -> Result<Value, JsonRpcError> {
    let a: ImportPackArgs = parse_args(args, "import_pack")?;
    let Some(secret) = state.pack_secret.clone() else {
        return Err(JsonRpcError::internal(
            "pack_secret_not_configured: import_pack cannot verify a pack without \
             ESCUREL_PACK_SECRET",
        ));
    };
    // Identity tokens are interpolated into the landing page-id prefix
    // and the stamped `layer:` line — unsafe characters would smuggle
    // path segments or YAML keys, signed or not (agy review).
    if !crate::pack::is_safe_pack_token(&a.manifest.id) {
        return Err(JsonRpcError::internal(format!(
            "pack_id_invalid: `{}` is not a safe pack id (lowercase alphanumerics \
             plus . _ -, max 64 chars)",
            a.manifest.id.escape_default()
        )));
    }
    if !crate::pack::is_safe_pack_token(&a.manifest.vertical) {
        return Err(JsonRpcError::internal(format!(
            "pack_id_invalid: vertical `{}` is not a safe token",
            a.manifest.vertical.escape_default()
        )));
    }
    // Version 0 is the promotion-candidate sentinel (signed with the
    // same shared secret): importing one would bypass the hub curator's
    // maker/checker gate and squat the pack id against the approved v1
    // (codex/agy review). Published packs start at v1.
    if a.manifest.version == 0 {
        return Err(JsonRpcError::internal(format!(
            "pack_candidate_not_importable: `{}` is a promotion candidate \
             (version 0), not a published pack; a hub curator reviews and \
             publishes it under a real version first",
            a.manifest.id
        )));
    }
    let indexer = admin_indexer(state)?;
    ensure_tenant_matches(&indexer, &a.tenant_id)?;

    // 1. Trust before touch (REQ-PACK-02): authenticate the manifest,
    //    then bind the bytes to it — nothing is unpacked before this.
    let tarball = B64
        .decode(a.tarball_b64.as_bytes())
        .map_err(|e| JsonRpcError::invalid_params(format!("tarball_b64 is not base64: {e}")))?;
    crate::pack::verify_pack(&a.manifest, &tarball, &secret).map_err(JsonRpcError::internal)?;

    // 2. Subscription pins. Same pack id: only the pinned version may
    //    re-import (idempotent refresh); anything else is an explicit
    //    future rebase. New pack id: the vertical guard applies.
    let subs = indexer
        .list_pack_subscriptions()
        .await
        .map_err(|e| JsonRpcError::internal(format!("import_pack subscriptions: {e}")))?;
    if let Some(existing) = subs.iter().find(|s| s.pack_id == a.manifest.id) {
        if existing.version != a.manifest.version {
            return Err(JsonRpcError::internal(format!(
                "pack_version_pinned: pack `{}` is pinned at v{}; importing v{} requires \
                 an explicit rebase (upgrades never happen silently)",
                a.manifest.id, existing.version, a.manifest.version
            )));
        }
        // Same version, different bytes: a re-published v{N} would let a
        // hub mutate a pinned base without the version moving (codex
        // review). Idempotent re-import means the SAME content.
        if existing.content_hash != a.manifest.content_hash {
            return Err(JsonRpcError::internal(format!(
                "pack_content_mismatch: pack `{}`@v{} is pinned at {} but this bundle \
                 hashes to {}; same-version re-publishes are refused — bump the pack \
                 version instead",
                a.manifest.id, a.manifest.version, existing.content_hash, a.manifest.content_hash
            )));
        }
    } else if let Some(other) = subs.iter().find(|s| s.vertical != a.manifest.vertical)
        && !a.allow_vertical_mismatch
    {
        return Err(JsonRpcError::internal(format!(
            "vertical_mismatch: this node is subscribed to vertical `{}` (pack `{}`) \
             but `{}` declares vertical `{}`; cross-vertical mixing resets the \
             convergence ramp — pass allow_vertical_mismatch=true to override",
            other.vertical, other.pack_id, a.manifest.id, a.manifest.vertical
        )));
    }

    // 3. Unpack, then validate + stamp EVERY entry before the first
    //    write (codex review / agy MUST-FIX 5): a malformed page means
    //    zero landed pages, never a half-imported base layer. Path
    //    safety (zip-slip) is enforced inside `unpack_entries`.
    let entries = crate::pack::unpack_entries(&tarball).map_err(JsonRpcError::internal)?;
    let layer = format!("base@{}@v{}", a.manifest.id, a.manifest.version);
    let prefix = format!(
        "{}{}/",
        escurel_index::pack::RESERVED_BASE_PREFIX,
        a.manifest.id
    );
    let mut stamped_pages: Vec<(String, String)> = Vec::with_capacity(entries.len());
    for (rel, content) in &entries {
        let stamped = crate::pack::stamp_layer(content, &layer).map_err(JsonRpcError::internal)?;
        stamped_pages.push((format!("{prefix}{rel}"), stamped));
    }

    // A skill page whose id another skill page already declares — an
    // indexed one OR another entry of this same pack (codex review: the
    // DB knows nothing about pages that haven't landed) — would make
    // slug resolution non-deterministic (silent shadowing). Checked
    // BEFORE the first write; re-imports of the same pack land on the
    // same page ids and pass.
    let mut skill_ids_in_pack: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (page_id, stamped) in &stamped_pages {
        let Ok(parsed) = escurel_md::parse(stamped) else {
            continue; // stamp_layer already parsed; defensive only
        };
        if parsed.frontmatter.page_kind != PageKind::Skill {
            continue;
        }
        let skill_id = parsed
            .frontmatter
            .fields
            .get("id")
            .and_then(escurel_md::YamlValue::as_str)
            .unwrap_or_default()
            .to_owned();
        if skill_id.is_empty() {
            continue;
        }
        if !skill_ids_in_pack.insert(skill_id.clone()) {
            return Err(JsonRpcError::internal(format!(
                "pack_skill_collision: pack `{}` ships skill `{skill_id}` more than \
                 once; two pages declaring one skill id resolve non-deterministically",
                a.manifest.id
            )));
        }
        if let Some(existing) = indexer
            .skill_page_conflict(&skill_id, page_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("import_pack conflict check: {e}")))?
        {
            // A colliding TENANT OVERLAY page is the shadow feature
            // (REQ-LAYER-03): the overlay wins for display, the base
            // lands beneath it. Only a collision with ANOTHER pack's
            // base page refuses — no precedence exists between two
            // base pages.
            if existing.starts_with(escurel_index::pack::RESERVED_BASE_PREFIX) {
                return Err(JsonRpcError::internal(format!(
                    "pack_skill_collision: pack `{}` ships skill `{skill_id}` but \
                     another pack already provides it at `{existing}`; two base \
                     pages declaring one skill id resolve non-deterministically — \
                     unsubscribe the other pack first",
                    a.manifest.id
                )));
            }
        }
    }

    // All validation done — land the pages (lane store + index in one
    // step; upsert ⇒ idempotent). A mid-loop failure here is an I/O
    // catastrophe (disk full), not a content problem; the pin below is
    // still only written after every page landed.
    let mut pages_imported = 0u32;
    for (page_id, stamped) in &stamped_pages {
        indexer
            .update_page(page_id, stamped)
            .await
            .map_err(|e| JsonRpcError::internal(format!("import_pack `{page_id}`: {e}")))?;
        pages_imported += 1;
    }
    // FTS has no incremental refresh; rebuild it over the now-landed
    // blocks so the imported pages are searchable (same discipline as
    // `seed_from_dir`).
    indexer
        .refresh_fts()
        .await
        .map_err(|e| JsonRpcError::internal(format!("import_pack refresh_fts: {e}")))?;

    // 4. Record the pin LAST — a failed import must not leave a
    //    subscription row claiming pages that never landed.
    indexer
        .record_pack_subscription(&escurel_index::pack::PackSubscription {
            pack_id: a.manifest.id.clone(),
            version: a.manifest.version,
            vertical: a.manifest.vertical.clone(),
            publisher: a.manifest.publisher.clone(),
            content_hash: a.manifest.content_hash.clone(),
            signature: a.manifest.signature.clone(),
        })
        .await
        .map_err(|e| JsonRpcError::internal(format!("import_pack subscription: {e}")))?;

    Ok(json!({
        "pack": a.manifest.id,
        "version": a.manifest.version,
        "vertical": a.manifest.vertical,
        "pages_imported": pages_imported,
        "layer": layer,
    }))
}

#[derive(Deserialize)]
pub(super) struct SubmitPromotionArgs {
    tenant_id: String,
    /// The candidate pack identity the hub curator will review under.
    candidate_id: String,
    vertical: String,
    skills: Vec<String>,
}

/// Admin ("curator" in the v1 two-role model): propose a scrubbed pack
/// candidate from this node's own curated skills — the L2→L3 harvest
/// coupler and THE security-critical federation seam (REQ-PROMO-01..04).
/// Fail-closed, default-deny: only tenant-authored SKILL pages carrying
/// the curator-set `promotable: true` marker are eligible (raw instance
/// data never promotes; base-layer pages are the hub's, not ours); one
/// ineligible id or one credential-shaped page refuses the WHOLE
/// submission. Maker/checker: this tool *proposes* — a human curator at
/// the hub reviews the candidate and publishes it deliberately
/// (`export_pack` on the hub side); nothing auto-publishes. Every
/// submission emits an immutable audit event recording what left, when,
/// submitted by whom.
pub(super) async fn tool_submit_promotion(
    state: &AppState,
    subject: &str,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: SubmitPromotionArgs = parse_args(args, "submit_promotion")?;
    let Some(secret) = state.pack_secret.clone() else {
        return Err(JsonRpcError::internal(
            "pack_secret_not_configured: submit_promotion signs its candidate; set \
             ESCUREL_PACK_SECRET",
        ));
    };
    if a.skills.is_empty() {
        return Err(JsonRpcError::invalid_params(
            "submit_promotion: at least one skill is required",
        ));
    }
    if !crate::pack::is_safe_pack_token(&a.candidate_id)
        || !crate::pack::is_safe_pack_token(&a.vertical)
    {
        return Err(JsonRpcError::internal(
            "pack_id_invalid: candidate_id and vertical must be lowercase \
             alphanumerics plus . _ - (max 64 chars)",
        ));
    }
    let indexer = admin_indexer(state)?;
    ensure_tenant_matches(&indexer, &a.tenant_id)?;

    // Default-deny eligibility (skills-only, promotable, overlay).
    let pages = indexer
        .collect_promotion_pages(&a.skills)
        .await
        .map_err(|e| match e {
            IndexerError::PromotionNotEligible { .. } => JsonRpcError::internal(e.to_string()),
            other => JsonRpcError::internal(format!("submit_promotion: {other}")),
        })?;

    // The deterministic scrubber — the same deny set the export path
    // runs (INV-SECRETFREE); one hit aborts the whole submission.
    for (path, content) in &pages {
        if let Some(reason) = escurel_index::pack::pack_scrub_rejection(path, content) {
            return Err(JsonRpcError::internal(reason));
        }
    }

    let page_paths: Vec<&str> = pages.iter().map(|(p, _)| p.as_str()).collect();
    let body_summary = serde_json::to_string(&json!({
        "candidate": a.candidate_id,
        "vertical": a.vertical,
        "pages": page_paths,
    }))
    .unwrap_or_default();

    let page_count = pages.len() as u32;
    let tarball = tokio::task::spawn_blocking(move || crate::pack::build_tarball(&pages))
        .await
        .map_err(|e| JsonRpcError::internal(format!("submit_promotion join error: {e}")))?
        .map_err(|e| JsonRpcError::internal(format!("submit_promotion tar: {e}")))?;
    let mut manifest = escurel_types::PackManifest {
        format_version: crate::pack::PACK_FORMAT_VERSION,
        id: a.candidate_id.clone(),
        // A candidate is not a published version; the hub assigns the
        // real version when a curator approves and publishes.
        version: 0,
        vertical: a.vertical.clone(),
        publisher: format!("spoke.{}", indexer.tenant()),
        page_count,
        content_hash: crate::pack::content_hash(&tarball),
        signature: String::new(),
    };
    manifest.signature = crate::pack::sign_manifest(&manifest, &secret);

    // The immutable audit record (REQ-PROMO-04): what left this node,
    // when, submitted by whom — replayable, contract-grade.
    let event = indexer
        .capture_event(escurel_index::NewEvent {
            event_id: None,
            at: None,
            source: "promotion".to_owned(),
            mime: "application/json".to_owned(),
            label_skill: String::new(),
            instance_page_id: None,
            title: format!(
                "promotion.submitted: {} ({} page(s))",
                a.candidate_id, page_count
            ),
            body: body_summary,
            // Stamped like every other capture. This audit record is
            // un-triaged (no instance), so without the stamp the per-event
            // ACL would leave it ungated — visible to every agent-role
            // caller, which is not what an operator audit trail is for.
            provenance: super::tools_write::stamp_captured_by(
                Some(json!({
                    "submitted_by": subject,
                    "content_hash": manifest.content_hash,
                    "vertical": a.vertical,
                })),
                subject,
                // An operator submitting a pack acts as themselves.
                None,
            ),
            ..Default::default()
        })
        .await
        .map_err(|e| JsonRpcError::internal(format!("submit_promotion audit event: {e}")))?;

    let bytes = tarball.len() as u64;
    Ok(json!({
        "manifest": manifest,
        "tarball_b64": B64.encode(&tarball),
        "bytes": bytes,
        "event_id": event.event_id,
    }))
}

#[derive(Deserialize)]
pub(super) struct RebasePackArgs {
    tenant_id: String,
    manifest: escurel_types::PackManifest,
    tarball_b64: String,
    /// The human half of the review: conflicts block until the operator
    /// explicitly acknowledges them.
    #[serde(default)]
    acknowledge_conflicts: bool,
    /// Plan only: run the full validation + conflict scan, apply
    /// NOTHING, and report what a real rebase would do.
    #[serde(default)]
    dry_run: bool,
}

/// Admin: the reviewed upgrade of a subscribed pack (REQ-REBASE-01/02)
/// — the ONLY operation that moves a version pin. Conflicts — the
/// tenant's shadow overrides a field the new version also changed —
/// surface as typed `rebase_conflict` Issues and block until the
/// operator passes `acknowledge_conflicts`; nothing auto-resolves.
/// Trust/validation mirrors `import_pack` (verify before unpack, whole
/// pack validates before the first write); orphaned base pages the new
/// version no longer ships are removed; the pin moves LAST.
/// Base pages the incoming pack version no longer carries.
///
/// Computed identically by the dry-run and the apply paths; it lived twice,
/// verbatim, and two copies that must agree with nothing making them agree is
/// how a plan and its execution drift apart. See
/// `docs/notes/concurrency-fix-plan.md` F2.3.
pub(super) async fn orphaned_base_pages(
    indexer: &Indexer,
    pack_id: &str,
    incoming: &[(String, String)],
) -> Result<Vec<String>, JsonRpcError> {
    let old_page_ids = indexer
        .base_page_ids(pack_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("rebase_pack orphan scan: {e}")))?;
    let new_ids: std::collections::HashSet<&str> =
        incoming.iter().map(|(id, _)| id.as_str()).collect();
    Ok(old_page_ids
        .into_iter()
        .filter(|id| !new_ids.contains(id.as_str()))
        .collect())
}

/// Verify the incoming tarball, confirm it is a real upgrade of a live
/// subscription, and stamp every page with the new base layer.
///
/// Nothing here writes. The whole version validates and stamps before the
/// first write, which is the same discipline `import_pack` follows: a pack
/// that fails halfway must leave the node on its old version, not on half of
/// two.
async fn verify_and_stamp_incoming(
    indexer: &Indexer,
    manifest: &escurel_types::PackManifest,
    tarball_b64: &str,
    secret: &str,
) -> Result<(Vec<(String, String)>, u32, String), JsonRpcError> {
    let tarball = B64
        .decode(tarball_b64.as_bytes())
        .map_err(|e| JsonRpcError::invalid_params(format!("tarball_b64 is not base64: {e}")))?;
    crate::pack::verify_pack(manifest, &tarball, secret).map_err(JsonRpcError::internal)?;

    let subs = indexer
        .list_pack_subscriptions()
        .await
        .map_err(|e| JsonRpcError::internal(format!("rebase_pack subscriptions: {e}")))?;
    let Some(existing) = subs.iter().find(|s| s.pack_id == manifest.id) else {
        return Err(JsonRpcError::internal(format!(
            "pack_not_subscribed: `{}` has no subscription on this node — use \
             import_pack for a first subscription",
            manifest.id
        )));
    };
    if manifest.version <= existing.version {
        return Err(JsonRpcError::internal(format!(
            "pack_rebase_not_an_upgrade: `{}` is pinned at v{}; a rebase target must \
             be a later version (same-version refreshes are import_pack's job)",
            manifest.id, existing.version
        )));
    }
    let from_version = existing.version;

    // Validate + stamp the WHOLE incoming version before any write —
    // the same discipline as import.
    let entries = crate::pack::unpack_entries(&tarball).map_err(JsonRpcError::internal)?;
    let layer = format!("base@{}@v{}", manifest.id, manifest.version);
    let prefix = format!(
        "{}{}/",
        escurel_index::pack::RESERVED_BASE_PREFIX,
        manifest.id
    );
    let mut stamped_pages: Vec<(String, String)> = Vec::with_capacity(entries.len());
    for (rel, content) in &entries {
        let stamped = crate::pack::stamp_layer(content, &layer).map_err(JsonRpcError::internal)?;
        stamped_pages.push((format!("{prefix}{rel}"), stamped));
    }
    Ok((stamped_pages, from_version, prefix))
}

/// Reject a pack that ships a skill twice, or one another pack already
/// provides. Runs before any write, so a collision cannot land half a pack.
async fn check_skill_collisions(
    indexer: &Indexer,
    manifest: &escurel_types::PackManifest,
    stamped_pages: &[(String, String)],
    prefix: &str,
) -> Result<(), JsonRpcError> {
    let mut skill_ids_in_pack: std::collections::HashSet<String> = std::collections::HashSet::new();
    for (page_id, stamped) in stamped_pages {
        let Ok(parsed) = escurel_md::parse(stamped) else {
            continue;
        };
        if parsed.frontmatter.page_kind != PageKind::Skill {
            continue;
        }
        let skill_id = parsed
            .frontmatter
            .fields
            .get("id")
            .and_then(escurel_md::YamlValue::as_str)
            .unwrap_or_default()
            .to_owned();
        if skill_id.is_empty() {
            continue;
        }
        if !skill_ids_in_pack.insert(skill_id.clone()) {
            return Err(JsonRpcError::internal(format!(
                "pack_skill_collision: `{}` v{} ships skill `{skill_id}` more than once",
                manifest.id, manifest.version
            )));
        }
        if let Some(other) = indexer
            .skill_page_conflict(&skill_id, page_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("rebase_pack conflict check: {e}")))?
            && !other.starts_with(prefix)
        {
            return Err(JsonRpcError::internal(format!(
                "pack_skill_collision: `{}` v{} ships skill `{skill_id}` but another \
                 pack provides it at `{other}`",
                manifest.id, manifest.version
            )));
        }
    }
    Ok(())
}

/// REQ-REBASE-01: a field the upstream changed AND a tenant overlay overrides
/// is a conflict the operator must see. Deterministic set intersection — no
/// merge, no heuristics.
///
/// This scan iterates the INCOMING version, which is why it cannot see an
/// upstream deletion; that case belongs to
/// [`detect_orphaned_shadows`]. Keeping the two apart is the point of the
/// split: one function reading `stamped_pages` looked complete, and the
/// missing case was invisible for exactly as long as they were one function.
async fn detect_shadow_conflicts(
    indexer: &Indexer,
    manifest: &escurel_types::PackManifest,
    stamped_pages: &[(String, String)],
) -> Result<Vec<Value>, JsonRpcError> {
    let mut issues: Vec<Value> = Vec::new();
    for (_page_id, stamped) in stamped_pages {
        let Ok(new_page) = escurel_md::parse(stamped) else {
            continue;
        };
        if new_page.frontmatter.page_kind != PageKind::Skill {
            continue;
        }
        let skill_id = new_page
            .frontmatter
            .fields
            .get("id")
            .and_then(escurel_md::YamlValue::as_str)
            .unwrap_or_default()
            .to_owned();
        // The shadow, if any: the overlay skill page found BY SLUG —
        // a shadow can live at any page id, not only the canonical
        // `markdown/skills/<id>.md` (codex review).
        let Some(overlay_id) = indexer
            .overlay_skill_page_id(&skill_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("rebase_pack overlay lookup: {e}")))?
        else {
            continue;
        };
        let Some(overlay_content) = indexer
            .page_content(&overlay_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("rebase_pack overlay read: {e}")))?
        else {
            continue;
        };
        let Ok(overlay) = escurel_md::parse(&overlay_content) else {
            continue;
        };
        // The currently-pinned base page — found BY SLUG within this
        // pack's namespace, so an upstream file move cannot dodge the
        // diff (codex review). Absent for skills new in vN+1.
        let Some(old_base_id) = indexer
            .pack_base_skill_page_id(&skill_id, &manifest.id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("rebase_pack base lookup: {e}")))?
        else {
            continue;
        };
        let Some(old_content) = indexer
            .page_content(&old_base_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("rebase_pack base read: {e}")))?
        else {
            continue;
        };
        let Ok(old_page) = escurel_md::parse(&old_content) else {
            continue;
        };

        let old_fm = &old_page.frontmatter.fields;
        let new_fm = &new_page.frontmatter.fields;
        let overlay_fm = &overlay.frontmatter.fields;
        // Keys the upstream changed (added/removed/altered), minus the
        // importer-stamped `layer`.
        let mut changed: std::collections::BTreeSet<String> = std::collections::BTreeSet::new();
        for (k, v) in new_fm {
            let key = k.as_str().unwrap_or_default().to_owned();
            if key == "layer" {
                continue;
            }
            if old_fm.get(k) != Some(v) {
                changed.insert(key);
            }
        }
        for (k, _) in old_fm {
            let key = k.as_str().unwrap_or_default().to_owned();
            if key != "layer" && new_fm.get(k).is_none() {
                changed.insert(key);
            }
        }
        if old_page.body != new_page.body {
            changed.insert("body".to_owned());
        }
        // Keys the overlay overrides relative to the OLD base.
        for key in changed {
            let overridden = if key == "body" {
                overlay.body != old_page.body
            } else {
                let k = escurel_md::YamlValue::String(key.clone());
                overlay_fm.get(&k).is_some() && overlay_fm.get(&k) != old_fm.get(&k)
            };
            if overridden {
                issues.push(json!({
                    "severity": "error",
                    "code": "rebase_conflict",
                    "location": format!("skill {skill_id} · {key}"),
                    "message": format!(
                        "the tenant overlay overrides `{key}` of skill `{skill_id}` and \
                         `{}` v{} also changes it — review the shadow, then re-run with \
                         acknowledge_conflicts=true",
                        manifest.id, manifest.version
                    ),
                }));
            }
        }
    }
    Ok(issues)
}

/// F2.2: the mirror of [`detect_shadow_conflicts`] — a skill present in vN,
/// dropped in vN+1, and shadowed by a tenant overlay.
///
/// The conflict scan iterates the incoming version, so a dropped skill never
/// enters it and was never checked against an existing overlay. The apply
/// phase then removed the base page as an ordinary orphan and raised nothing:
/// `ok: true`, zero issues, and every base-inherited field the overlay did
/// not itself override silently vanished from what an agent reads. No bytes
/// were lost — removal is scoped to the reserved base prefix — which is
/// exactly what made it hard to notice.
///
/// Orphans are therefore re-examined here for a live shadow. This is the one
/// scan that must look at the OLD version rather than the new.
async fn detect_orphaned_shadows(
    indexer: &Indexer,
    manifest: &escurel_types::PackManifest,
    stamped_pages: &[(String, String)],
) -> Result<Vec<Value>, JsonRpcError> {
    let mut issues: Vec<Value> = Vec::new();
    for orphan_id in orphaned_base_pages(indexer, &manifest.id, stamped_pages).await? {
        let Some(content) = indexer
            .page_content(&orphan_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("rebase_pack orphan read: {e}")))?
        else {
            continue;
        };
        let Ok(orphan) = escurel_md::parse(&content) else {
            continue;
        };
        if orphan.frontmatter.page_kind != PageKind::Skill {
            continue;
        }
        let skill_id = orphan
            .frontmatter
            .fields
            .get("id")
            .and_then(escurel_md::YamlValue::as_str)
            .unwrap_or_default()
            .to_owned();
        if skill_id.is_empty() {
            continue;
        }
        let Some(overlay_id) = indexer
            .overlay_skill_page_id(&skill_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("rebase_pack orphan shadow: {e}")))?
        else {
            // No overlay depends on it; removing it is an ordinary orphan
            // cleanup and already reported through `pages_removed`.
            continue;
        };
        issues.push(json!({
            "severity": "error",
            "code": "rebase_orphaned_shadow",
            "page_id": overlay_id,
            "location": format!("skill {skill_id}"),
            "message": format!(
                "`{}` v{} no longer ships skill `{skill_id}`, but a tenant overlay \
                 shadows it — the overlay will keep its own fields and lose every \
                 field it inherited from the base. Review the overlay, then re-run \
                 with acknowledge_conflicts=true",
                manifest.id, manifest.version
            ),
        }));
    }
    Ok(issues)
}

/// Land the new version and remove the pages it dropped.
///
/// Idempotent by construction — page upsert and orphan removal both are —
/// which is what makes re-running the same rebase the recovery procedure for
/// a crash inside this phase.
async fn apply_rebase_pages(
    indexer: &Indexer,
    manifest: &escurel_types::PackManifest,
    stamped_pages: &[(String, String)],
) -> Result<(u32, u32), JsonRpcError> {
    let orphans = orphaned_base_pages(indexer, &manifest.id, stamped_pages).await?;
    let mut pages_imported = 0u32;
    for (page_id, stamped) in stamped_pages {
        indexer
            .update_page(page_id, stamped)
            .await
            .map_err(|e| JsonRpcError::internal(format!("rebase_pack `{page_id}`: {e}")))?;
        pages_imported += 1;
    }
    let mut pages_removed = 0u32;
    for old_id in &orphans {
        indexer
            .remove_page(old_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("rebase_pack remove `{old_id}`: {e}")))?;
        pages_removed += 1;
    }
    indexer
        .refresh_fts()
        .await
        .map_err(|e| JsonRpcError::internal(format!("rebase_pack refresh_fts: {e}")))?;
    indexer
        .record_pack_subscription(&escurel_index::pack::PackSubscription {
            pack_id: manifest.id.clone(),
            version: manifest.version,
            vertical: manifest.vertical.clone(),
            publisher: manifest.publisher.clone(),
            content_hash: manifest.content_hash.clone(),
            signature: manifest.signature.clone(),
        })
        .await
        .map_err(|e| JsonRpcError::internal(format!("rebase_pack subscription: {e}")))?;
    Ok((pages_imported, pages_removed))
}

/// Move the version pin — LAST, and only once every page has landed.
///
/// The ordering is the crash-safety property: the pin never claims a version
/// whose pages did not fully land, so a crash mid-apply leaves vN+1 pages
/// under the old pin and re-running the same rebase completes it.
async fn commit_rebase_pin(
    indexer: &Indexer,
    manifest: &escurel_types::PackManifest,
) -> Result<(), JsonRpcError> {
    indexer
        .refresh_fts()
        .await
        .map_err(|e| JsonRpcError::internal(format!("rebase_pack refresh_fts: {e}")))?;
    indexer
        .record_pack_subscription(&escurel_index::pack::PackSubscription {
            pack_id: manifest.id.clone(),
            version: manifest.version,
            vertical: manifest.vertical.clone(),
            publisher: manifest.publisher.clone(),
            content_hash: manifest.content_hash.clone(),
            signature: manifest.signature.clone(),
        })
        .await
        .map_err(|e| JsonRpcError::internal(format!("rebase_pack subscription: {e}")))?;
    Ok(())
}

pub(super) async fn tool_rebase_pack(state: &AppState, args: Value) -> Result<Value, JsonRpcError> {
    let a: RebasePackArgs = parse_args(args, "rebase_pack")?;
    let Some(secret) = state.pack_secret.clone() else {
        return Err(JsonRpcError::internal(
            "pack_secret_not_configured: rebase_pack cannot verify a pack without \
             ESCUREL_PACK_SECRET",
        ));
    };
    if !crate::pack::is_safe_pack_token(&a.manifest.id)
        || !crate::pack::is_safe_pack_token(&a.manifest.vertical)
    {
        return Err(JsonRpcError::internal(
            "pack_id_invalid: id and vertical must be safe tokens",
        ));
    }
    if a.manifest.version == 0 {
        return Err(JsonRpcError::internal(
            "pack_candidate_not_importable: version 0 is the promotion-candidate \
             sentinel; a rebase target is a published version",
        ));
    }
    let indexer = admin_indexer(state)?;
    ensure_tenant_matches(&indexer, &a.tenant_id)?;

    let (stamped_pages, from_version, prefix) =
        verify_and_stamp_incoming(&indexer, &a.manifest, &a.tarball_b64, &secret).await?;
    check_skill_collisions(&indexer, &a.manifest, &stamped_pages, &prefix).await?;

    let mut issues = detect_shadow_conflicts(&indexer, &a.manifest, &stamped_pages).await?;
    issues.extend(detect_orphaned_shadows(&indexer, &a.manifest, &stamped_pages).await?);

    // Plan only: everything above (verify, unpack, stamp, collision +
    // conflict scans) ran exactly as a real rebase would; report the
    // would-import / would-remove counts and apply NOTHING. `ok` means
    // "a real run with these SAME arguments would apply" — clean, or
    // conflicted-but-acknowledged; the issues stay listed either way.
    if a.dry_run {
        let would_remove = orphaned_base_pages(&indexer, &a.manifest.id, &stamped_pages)
            .await?
            .len();
        return Ok(json!({
            "ok": issues.is_empty() || a.acknowledge_conflicts,
            "dry_run": true,
            "issues": issues,
            "pack": a.manifest.id,
            "from_version": from_version,
            "to_version": a.manifest.version,
            "would_import": stamped_pages.len(),
            "would_remove": would_remove,
        }));
    }
    if !issues.is_empty() && !a.acknowledge_conflicts {
        return Ok(json!({ "ok": false, "issues": issues }));
    }
    let conflicts_acknowledged = issues.len() as u32;

    // Conflicts block BEFORE any write, so human review always happened by
    // this point. Then: land the pages, and move the pin LAST.
    let (pages_imported, pages_removed) =
        apply_rebase_pages(&indexer, &a.manifest, &stamped_pages).await?;
    commit_rebase_pin(&indexer, &a.manifest).await?;

    Ok(json!({
        "ok": true,
        "issues": [],
        "pack": a.manifest.id,
        "from_version": from_version,
        "to_version": a.manifest.version,
        "pages_imported": pages_imported,
        "pages_removed": pages_removed,
        "conflicts_acknowledged": conflicts_acknowledged,
    }))
}

#[derive(Deserialize)]
pub(super) struct UnsubscribePackArgs {
    tenant_id: String,
    #[serde(alias = "id")]
    pack_id: String,
}

/// Admin: cleanly drop a subscription — every base page the pack landed
/// (so `rebuild` cannot resurrect orphaned base content) AND the pin
/// row. Tenant overlay pages survive untouched; a shadow simply stops
/// shadowing. A later `import_pack` starts from zero.
pub(super) async fn tool_unsubscribe_pack(
    state: &AppState,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: UnsubscribePackArgs = parse_args(args, "unsubscribe_pack")?;
    if !crate::pack::is_safe_pack_token(&a.pack_id) {
        return Err(JsonRpcError::internal(
            "pack_id_invalid: not a safe pack id",
        ));
    }
    let indexer = admin_indexer(state)?;
    ensure_tenant_matches(&indexer, &a.tenant_id)?;
    let subs = indexer
        .list_pack_subscriptions()
        .await
        .map_err(|e| JsonRpcError::internal(format!("unsubscribe_pack: {e}")))?;
    if !subs.iter().any(|s| s.pack_id == a.pack_id) {
        return Err(JsonRpcError::internal(format!(
            "pack_not_subscribed: `{}` has no subscription on this node",
            a.pack_id
        )));
    }
    // Admin lifecycle ops on the SAME pack (unsubscribe vs concurrent
    // import/rebase) are not concurrent-safe — same single-operator
    // posture as the import/rebase crash windows: recovery is re-running
    // the idempotent operation (agy review, documented).
    let page_ids = indexer
        .base_page_ids(&a.pack_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("unsubscribe_pack scan: {e}")))?;
    let mut pages_removed = 0u32;
    for page_id in &page_ids {
        indexer
            .remove_page(page_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("unsubscribe_pack `{page_id}`: {e}")))?;
        pages_removed += 1;
    }
    indexer
        .refresh_fts()
        .await
        .map_err(|e| JsonRpcError::internal(format!("unsubscribe_pack refresh_fts: {e}")))?;
    // The pin goes LAST — a failed removal leaves the subscription
    // visible so the operator re-runs rather than losing track of a
    // half-removed pack.
    indexer
        .delete_pack_subscription(&a.pack_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("unsubscribe_pack pin: {e}")))?;
    Ok(json!({ "ok": true, "pack": a.pack_id, "pages_removed": pages_removed }))
}

/// Admin: the subscribed packs and their pins (REQ-SUB-01).
pub(super) async fn tool_list_packs(state: &AppState) -> Result<Value, JsonRpcError> {
    let indexer = admin_indexer(state)?;
    let subs = indexer
        .list_pack_subscriptions()
        .await
        .map_err(|e| JsonRpcError::internal(format!("list_packs: {e}")))?;
    Ok(json!({
        "packs": subs
            .into_iter()
            .map(|s| json!({
                "pack_id": s.pack_id,
                "version": s.version,
                "vertical": s.vertical,
                "publisher": s.publisher,
                "content_hash": s.content_hash,
            }))
            .collect::<Vec<_>>(),
    }))
}

pub(super) async fn tool_tenant_export(
    state: &AppState,
    credential_tenant: &str,
    operator: bool,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: TenantIdArgs = parse_args(args, "tenant_export")?;
    ensure_tenant_access(
        credential_tenant,
        operator,
        &a.tenant_id,
        TenantReach::Store,
    )?;
    let store = tenant_store(state)?.clone();
    // Validate before constructing on-disk paths — `tenant_dir` is
    // filesystem-direct and would happily resolve `../other`.
    validate_tenant_id(&a.tenant_id).map_err(|e| JsonRpcError::invalid_params(e.to_string()))?;
    let tenant_dir = store
        .tenant_dir(&a.tenant_id)
        .ok_or_else(|| JsonRpcError::internal("tenant store has no on-disk path"))?;
    // Spec (storage.md): only canonical markdown is exported.
    let markdown_dir = tenant_dir.join("markdown");
    if !tokio::fs::try_exists(&markdown_dir).await.unwrap_or(false) {
        return Err(JsonRpcError::invalid_params(format!(
            "tenant `{}` not found",
            a.tenant_id
        )));
    }
    // Build the whole tarball in memory on a blocking thread (file
    // I/O + zlib). The MCP transport is one-shot, so we accumulate
    // every chunk rather than streaming.
    const CHUNK: usize = 64 * 1024;
    let bytes = tokio::task::spawn_blocking(move || -> std::io::Result<Vec<u8>> {
        let mut out: Vec<u8> = Vec::new();
        tar_gz_into_chunks(&markdown_dir, CHUNK, |chunk| {
            out.extend_from_slice(&chunk);
            Ok(())
        })?;
        Ok(out)
    })
    .await
    .map_err(|e| JsonRpcError::internal(format!("tenant_export join error: {e}")))?
    .map_err(|e| JsonRpcError::internal(format!("tenant_export: {e}")))?;
    let len = bytes.len() as u64;
    // The export-format version + a SHA-256 of the body so a consumer can
    // verify the tarball before treating it as durable (protocol.md §backup).
    let sha256 = sha256_hex(&bytes);
    Ok(json!({
        "format_version": TENANT_EXPORT_FORMAT_VERSION,
        "tarball_b64": B64.encode(&bytes),
        "bytes": len,
        "sha256": sha256,
    }))
}

/// The `tenant_export` tarball format version (bump on any layout change).
pub(super) const TENANT_EXPORT_FORMAT_VERSION: u32 = 1;

/// Lowercase-hex SHA-256 of `bytes`.
pub(super) fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let digest = Sha256::digest(bytes);
    let mut hex = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write as _;
        let _ = write!(hex, "{b:02x}");
    }
    hex
}

#[derive(Deserialize)]
pub(super) struct TenantImportArgs {
    #[serde(default)]
    tenant_id: String,
    #[serde(default)]
    tarball_b64: String,
}

pub(super) async fn tool_tenant_import(
    state: &AppState,
    credential_tenant: &str,
    operator: bool,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: TenantImportArgs = parse_args(args, "tenant_import")?;
    ensure_tenant_access(
        credential_tenant,
        operator,
        &a.tenant_id,
        TenantReach::Store,
    )?;
    validate_tenant_id(&a.tenant_id).map_err(|e| JsonRpcError::invalid_params(e.to_string()))?;
    // Untarring writes the lane directly, past every page operation and so
    // past the remote store mirror's write sequence: refused while a mirror
    // is configured, before anything is extracted. After the tenant checks,
    // so a caller who may not reach the tenant learns nothing about it.
    if state.mirror.is_some() {
        return Err(super::tools_write::unsequenced(
            state,
            "tenant_import",
            "markdown",
        ));
    }
    let store = tenant_store(state)?.clone();
    // The target tenant must exist before import (mirrors gRPC).
    if store
        .get(&a.tenant_id)
        .await
        .map_err(map_admin_err)?
        .is_none()
    {
        return Err(JsonRpcError::invalid_params(format!(
            "tenant `{}` not found",
            a.tenant_id
        )));
    }
    let tenant_dir = store
        .tenant_dir(&a.tenant_id)
        .ok_or_else(|| JsonRpcError::internal("tenant store has no on-disk path"))?;
    let markdown_dir = tenant_dir.join("markdown");
    let buf = B64
        .decode(a.tarball_b64.as_bytes())
        .map_err(|e| JsonRpcError::invalid_params(format!("tarball_b64 is not base64: {e}")))?;
    let bytes_imported = buf.len() as u64;
    tokio::task::spawn_blocking(move || untar_gz_into(&buf, &markdown_dir))
        .await
        .map_err(|e| JsonRpcError::internal(format!("tenant_import join error: {e}")))?
        .map_err(|e| JsonRpcError::internal(format!("tenant_import: {e}")))?;
    to_value(TenantImportResponse { bytes_imported })
}

#[derive(Deserialize)]
pub(super) struct AttachExternalArgs {
    #[serde(default)]
    tenant_id: String,
    #[serde(default)]
    source_url: String,
}

pub(super) async fn tool_attach_external(
    state: &AppState,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: AttachExternalArgs = parse_args(args, "attach_external")?;
    let indexer = admin_indexer(state)?;
    ensure_tenant_matches(&indexer, &a.tenant_id)?;
    // Reject an unsafe source before it reaches the ATTACH SQL.
    // DuckDB has no parameter binding for ATTACH, so this is the
    // injection boundary (the indexer re-checks defensively).
    if !is_safe_attach_source(&a.source_url) {
        return Err(JsonRpcError::invalid_params(
            "source_url contains an unsafe character (quote, backslash, semicolon, \
             or control char) or is empty"
                .to_owned(),
        ));
    }
    // Derive a safe catalog alias from the source — the caller does
    // not choose it (matches the gRPC contract; the returned
    // `source_id` is this derived alias, not the tenant).
    let alias = derive_attach_alias(&a.source_url).ok_or_else(|| {
        JsonRpcError::invalid_params("could not derive a catalog alias from source_url".to_owned())
    })?;
    indexer
        .attach_external(&alias, &a.source_url)
        .await
        .map_err(|e| JsonRpcError::internal(format!("attach_external: {e}")))?;
    to_value(AttachExternalResponse { source_id: alias })
}

pub(super) async fn tool_embedding_reload(state: &AppState) -> Result<Value, JsonRpcError> {
    // The reloadable seam + the rebuild factory are wired together:
    // without both there is nothing to reload.
    let (reload, factory) = match (&state.embedder_reload, &state.embedder_factory) {
        (Some(r), Some(f)) => (r, f),
        _ => {
            return Err(JsonRpcError::internal("no reloadable embedder configured"));
        }
    };
    let (embedder, model_revision) = factory()
        .await
        .map_err(|e| JsonRpcError::internal(format!("embedding_reload: model load failed: {e}")))?;
    // A model that loads may still be refused by its provider. Asked before
    // anything changes: with nothing to re-embed, the swap itself would not
    // notice, and every later write would fail.
    let model = embedder.model_id();
    let provider = if model.starts_with("gemini") {
        "gemini"
    } else {
        model.split(':').next().unwrap_or(&model)
    };
    if let Err(d) = crate::embedding_probe::probe(provider, embedder.as_ref()).await {
        tracing::warn!(
            code = d.code,
            provider = %d.provider,
            http_status = d.http_status,
            "embedding_reload refused; the previous embedder stays active"
        );
        return Ok(json!({
            "ok": false,
            "issues": [{
                "severity": "error",
                "code": d.code,
                "location": "embedding",
                "message": "the new embedder failed its probe; the previous one stays active",
                "suggestion": d.hint(),
            }],
            "embedding_diagnostic": d,
        }));
    }
    // A reload may change the model. The index is brought into the NEW
    // model's space BEFORE the new model serves queries: re-embedded through
    // a staging table under the write lock, then activated in the same
    // critical section. On failure the previous embedder stays active over
    // the vectors it made. Concurrent reloads and writes serialise on that
    // lock; the call blocks for the re-embed. A reader serves an adopted lake
    // whose manifest pins its model, and only swaps.
    let writer_indexer = if state.reader_mode {
        None
    } else {
        admin_indexer(state).ok()
    };
    if let Some(indexer) = writer_indexer {
        let reload = Arc::clone(reload);
        // Spawned for the same reason as `rebuild`: a client that gives up
        // must not cancel a re-embed half way.
        tokio::spawn(async move {
            let target = Arc::clone(&embedder);
            let outcome = indexer
                .reconcile_embedding_space_with(target.as_ref(), move || reload.reload(embedder))
                .await;
            if let Ok(o) = &outcome {
                crate::config::log_embedding_space(&indexer, o);
            }
            outcome
        })
        .await
        .map_err(|e| JsonRpcError::internal(format!("embedding_reload: {e}")))?
        .map_err(|e| {
            JsonRpcError::internal(format!(
                "embedding_reload: re-embedding into the new model failed; the previous \
                 embedder stays active: {e}"
            ))
        })?;
    } else {
        reload.reload(embedder);
    }
    to_value(EmbeddingReloadResponse { model_revision })
}

pub(super) async fn tool_rebuild(state: &AppState, args: Value) -> Result<Value, JsonRpcError> {
    let a: TenantIdArgs = parse_args(args, "rebuild")?;
    if !a.tenant_id.is_empty() {
        validate_tenant_id(&a.tenant_id)
            .map_err(|e| JsonRpcError::invalid_params(e.to_string()))?;
    }
    let indexer = admin_indexer(state)?;
    // A wrong `tenant_id` must not silently rebuild this gateway's
    // (only) tenant.
    ensure_tenant_matches(&indexer, &a.tenant_id)?;
    // Capture the last (done, total) the progress callback reports.
    // The MCP transport returns the terminal counts rather than a
    // progress stream.
    let last = Arc::new(std::sync::Mutex::new((0u64, 0u64)));
    let sink = Arc::clone(&last);
    // Run in a SPAWNED task: a client that gives up (a CLI timeout, a killed shell, a proxy cutting a
    // long request) drops this handler future, and without the spawn that cancelled the rebuild
    // AFTER its truncate, leaving the served index empty or partial (found 2026-10-14). The task
    // finishes on its own; `Indexer::rebuild_incomplete` keeps a publish out while it runs.
    let run = tokio::spawn(async move {
        indexer
            .rebuild_with_progress(move |p| {
                if let Ok(mut g) = sink.lock() {
                    *g = (p.done, p.total);
                }
            })
            .await
    });
    run.await
        .map_err(|e| JsonRpcError::internal(format!("rebuild: task failed: {e}")))?
        .map_err(|e| JsonRpcError::internal(format!("rebuild: {e}")))?;
    let (done, total) = *last.lock().expect("rebuild progress lock");
    to_value(RebuildProgress {
        done,
        total,
        current_page: String::new(),
    })
}

/// Admin: trigger a DuckLake publish + retention GC on demand
/// (DuckLake PR 7). Idempotently re-attaches the lake (safe every call —
/// `ATTACH IF NOT EXISTS`), then [`publish_lake`] using this gateway's
/// shared `last_published_epoch` (so a manual call and the optional
/// periodic [`crate::snapshot_publish::PublishTask`] never duplicate a
/// publish), and — only on an actual (non-skipped) publish — a
/// follow-up [`gc_lake_snapshots`] pass down to `ESCUREL_SNAPSHOT_KEEP`.
/// A GC failure is logged, not surfaced as an error: the publish itself
/// already committed and the response should still report it.
pub(super) async fn tool_publish_snapshot(
    state: &AppState,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: PublishSnapshotArgs = parse_args(args, "publish_snapshot")?;
    to_value(publish_now(state, a.allow_shrink).await?)
}

/// `publish_snapshot` arguments. `allow_shrink` lets a DELIBERATE mass delete overwrite a lake whose
/// page count is more than twice the local corpus (see `SnapshotError::RefusedPartialPublish`).
#[derive(Debug, Default, serde::Deserialize)]
#[serde(default, deny_unknown_fields)]
struct PublishSnapshotArgs {
    allow_shrink: bool,
}

/// Publish the writer's index into the lake (and GC) exactly as the `publish_snapshot` tool does;
/// shared with `migrate_kind --apply`, which leaves the lake consistent by publishing itself.
async fn publish_now(
    state: &AppState,
    allow_shrink: bool,
) -> Result<PublishSnapshotResponse, JsonRpcError> {
    let lake_cfg = state.lake.as_ref().ok_or_else(|| {
        JsonRpcError::publish_unavailable(
            "no DuckLake configured on this gateway (ESCUREL_INDEX_BACKEND != ducklake)",
        )
    })?;
    let indexer = admin_indexer(state)?;
    indexer
        .attach_lake(lake_cfg)
        .await
        .map_err(|e| JsonRpcError::internal(format!("publish_snapshot: attach_lake: {e}")))?;

    let last_epoch = *state
        .last_published_epoch
        .lock()
        .expect("last_published_epoch lock");
    let report = publish_lake_with(
        &indexer,
        lake_cfg,
        last_epoch,
        PublishOptions { allow_shrink },
    )
    .await
    .map_err(|e| JsonRpcError::internal(format!("publish_snapshot: {e}")))?;

    let mut pruned_snapshots = 0u64;
    if !report.skipped {
        *state
            .last_published_epoch
            .lock()
            .expect("last_published_epoch lock") = Some(report.epoch);
        match gc_lake_snapshots(&indexer, lake_cfg, state.snapshot_keep).await {
            Ok(n) => pruned_snapshots = n,
            Err(e) => {
                tracing::warn!(
                    target: "escurel",
                    error = %e,
                    "publish_snapshot: gc_lake_snapshots failed (publish itself committed)"
                );
            }
        }
    }

    Ok(PublishSnapshotResponse {
        snapshot_id: report.snapshot_id,
        epoch: report.epoch,
        pages: report.pages,
        blocks: report.blocks,
        skipped: report.skipped,
        pruned_snapshots,
    })
}

/// Admin: rewrite the tenant's stored pages from the legacy `type:` page-kind key to `kind:`
/// (stage 1 of the OKF program). `apply` defaults to false: a dry run that writes nothing.
pub(super) async fn tool_migrate_kind(
    state: &AppState,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: MigrateKindRequest = parse_args(args, "migrate_kind")?;
    if !a.tenant_id.is_empty() {
        validate_tenant_id(&a.tenant_id)
            .map_err(|e| JsonRpcError::invalid_params(e.to_string()))?;
    }
    let renames = a
        .rename_fields
        .iter()
        .map(|spec| escurel_md::FieldRename::parse(spec))
        .collect::<Result<Vec<_>, _>>()
        .map_err(|e| JsonRpcError::invalid_params(format!("migrate_kind: rename_fields: {e}")))?;
    let indexer = admin_indexer(state)?;
    ensure_tenant_matches(&indexer, &a.tenant_id)?;
    // An apply rewrites pages across the tenant straight through the lane,
    // not through the remote store mirror's write sequence: refused while a
    // mirror is configured, before anything is written (after the tenant
    // checks). A dry run only reads.
    if a.apply && state.mirror.is_some() {
        return Err(super::tools_write::unsequenced(
            state,
            "migrate_kind",
            "markdown/instances",
        ));
    }
    // The apply runs in a SPAWNED task: a client that disconnects (a CLI timeout, a killed shell,
    // a proxy cutting a long request) drops this handler future, and without the spawn that
    // cancelled the migration half-way. The task finishes on its own; a retried `--apply` waits
    // for it (the indexer serialises migrations) and finds nothing left to do.
    let run = tokio::spawn(async move { indexer.migrate_kind_renaming(a.apply, &renames).await });
    let outcome = run
        .await
        .map_err(|e| JsonRpcError::internal(format!("migrate_kind: task failed: {e}")))?;
    match outcome {
        Ok(mut report) => {
            // A DuckLake writer: the apply re-derived the index from the lane, but the lake still
            // holds whatever was published BEFORE, and the next boot adopts the lake over the lane.
            // Publish now so the lake is consistent with the migrated corpus; a failure is an
            // error (the lane is migrated and a retry of the same call publishes), never a report
            // that looks finished while the lake is stale.
            if a.apply && !report.tenant_quarantined && state.lake.is_some() {
                let published = publish_now(state, false).await.map_err(|e| {
                    JsonRpcError::internal(format!(
                        "migrate_kind: the lane is migrated but publishing the lake failed ({}); \
                         re-run `migrate_kind --apply` (idempotent) or `publish_snapshot`",
                        e.message
                    ))
                })?;
                report.lake_published = Some(published);
            }
            to_value(report)
        }
        Err(e @ escurel_index::indexer::IndexerError::KindMigrationRefused { .. }) => {
            Err(JsonRpcError::invalid_params(format!("migrate_kind: {e}")))
        }
        Err(e) => Err(JsonRpcError::internal(format!("migrate_kind: {e}"))),
    }
}

pub(super) async fn tool_compact_lanes(
    state: &AppState,
    credential_tenant: &str,
    operator: bool,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: TenantIdArgs = parse_args(args, "compact_lanes")?;
    ensure_tenant_access(
        credential_tenant,
        operator,
        &a.tenant_id,
        TenantReach::Served,
    )?;
    validate_tenant_id(&a.tenant_id).map_err(|e| JsonRpcError::invalid_params(e.to_string()))?;
    let backend = state
        .crdt_backend
        .as_ref()
        .ok_or_else(|| JsonRpcError::internal("server has no crdt_backend wired"))?
        .clone();
    let pages = backend
        .pages_with_snapshots()
        .await
        .map_err(|e| JsonRpcError::internal(format!("compact_lanes: list pages: {e}")))?;
    let mut ops_compacted = 0u64;
    let mut bytes_reclaimed = 0u64;
    for page_id in pages {
        let (ops, bytes) = backend
            .compact_subsumed_ops(&page_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("compact_lanes: page `{page_id}`: {e}")))?;
        ops_compacted += ops;
        bytes_reclaimed += bytes;
    }
    to_value(CompactProgress {
        ops_compacted,
        bytes_reclaimed,
    })
}

/// `describe_endpoint` — the tools of a registered MCP endpoint and their argument names, so an
/// author can write a skill's `list:`/`read:` mapping. Only NAMES and a coarse type per argument
/// are returned: a tool's `description` and the server's `instructions` are the upstream's own text
/// and never reach this wire.
pub(super) async fn tool_describe_endpoint(
    indexer: &Indexer,
    egress: &crate::egress::Egress,
    args: Value,
) -> Result<Value, JsonRpcError> {
    #[derive(Deserialize)]
    struct A {
        endpoint: String,
    }
    let a: A = parse_args(args, "describe_endpoint")?;
    let rec = indexer
        .lookup_endpoint(&a.endpoint)
        .await
        .map_err(|e| JsonRpcError::internal(format!("describe_endpoint: {e}")))?
        .ok_or_else(|| {
            JsonRpcError::invalid_params(format!("endpoint `{}` is not registered", a.endpoint))
        })?;
    if rec.kind != "mcp" {
        // An openapi endpoint is described by its own document: say what it is and where, not an error.
        return Ok(json!({
            "endpoint": rec.name, "kind": rec.kind, "base_url": rec.base_url, "tools": [],
            "trust": "external",
            "hint": "an openapi endpoint is described by its own OpenAPI document; a skill's `read:` \
                     / `write:` name an HTTP method and path under this base URL",
        }));
    }
    let key = format!("{}:{}", indexer.tenant(), rec.name);
    let tools = crate::remote_backend::list_tools(egress, &key, &rec)
        .await
        .map_err(|e| JsonRpcError::internal(format!("describe_endpoint: {e}")))?;
    Ok(json!({ "endpoint": rec.name, "kind": "mcp", "tools": tools, "trust": "external" }))
}
