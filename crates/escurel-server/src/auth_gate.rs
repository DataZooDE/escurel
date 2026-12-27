//! Shared HTTP auth gate for the tenant-scoped routes.
//!
//! `/mcp` + `/ingest` (see [`crate::mcp`]) and `/ws` (see [`crate::ws`])
//! authenticate identically: a `Bearer` JWT verified by the
//! [`OidcVerifier`], then the hard one-instance-one-tenant boundary. This
//! module is the single definition so the HTTP and WebSocket gates cannot
//! drift apart.

use axum::Json;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use escurel_auth::{AuthContext, OidcVerifier};
use serde_json::json;

/// Authenticate a request against `verifier` and enforce the tenant
/// boundary. Returns the verified [`AuthContext`], or a ready-to-return
/// error response: `401` for a missing/invalid token, `403` for a
/// validly-signed token whose `tenant` claim is not `served_tenant`.
///
/// Hard tenant boundary: one instance serves exactly one tenant. A token
/// minted for a different tenant (same issuer/audience) must be refused —
/// never silently operate on the served tenant's corpus. Enforced for every
/// role, including admin (an operator uses a tenant-scoped token per
/// instance) and including the admin tenant-CRUD tools that dispatch ahead
/// of the indexer gate — the served tenant comes from config, not the
/// indexer, so it holds even for a control-plane deployment with no indexer.
/// Skipped only when no served tenant is configured (an unconfigured dev
/// gateway, which also runs without a verifier).
pub(crate) async fn enforce_auth(
    verifier: &OidcVerifier,
    headers: &HeaderMap,
    served_tenant: Option<&str>,
) -> Result<AuthContext, axum::response::Response> {
    let Some(token) = bearer_token(headers) else {
        return Err(auth_failure("missing Authorization: Bearer header"));
    };
    let ctx = verifier
        .verify(&token)
        .await
        .map_err(|e| auth_failure(format!("token rejected: {e}")))?;
    if let Some(served) = served_tenant
        && ctx.tenant_id != served
    {
        return Err(forbidden_tenant(&ctx.tenant_id, served));
    }
    Ok(ctx)
}

/// `403` for a validly-signed token whose tenant claim is not the one this
/// instance serves. Distinct from [`auth_failure`] (`401`, a bad/absent token).
fn forbidden_tenant(token_tenant: &str, served: &str) -> axum::response::Response {
    (
        StatusCode::FORBIDDEN,
        Json(json!({
            "error": "forbidden",
            "message": format!(
                "token tenant `{token_tenant}` is not served by this instance (serves `{served}`)"
            ),
        })),
    )
        .into_response()
}

/// Extract the bearer token from the `Authorization` header (case-insensitive
/// scheme), or `None` when the header is absent / malformed.
fn bearer_token(headers: &HeaderMap) -> Option<String> {
    let raw = headers.get("authorization")?.to_str().ok()?;
    if let Some(stripped) = raw.strip_prefix("Bearer ") {
        return Some(stripped.trim().to_owned());
    }
    if let Some(stripped) = raw.strip_prefix("bearer ") {
        return Some(stripped.trim().to_owned());
    }
    None
}

/// `401` for a missing or invalid token.
fn auth_failure(message: impl Into<String>) -> axum::response::Response {
    (
        StatusCode::UNAUTHORIZED,
        Json(json!({
            "error": "unauthorized",
            "message": message.into(),
        })),
    )
        .into_response()
}

/// Explicit, non-optional identity of an authenticated caller.
///
/// Replaces `Option<AuthContext>` so missing or companion authentication can
/// NEVER silently map to `is_admin = true` or `operator = true`.
#[derive(Debug, Clone)]
pub(crate) enum Principal {
    /// Local host owner authenticated via the `0600` local bearer token file, or
    /// open dev mode when no verifier, local token, or companion store is configured.
    LocalOwner { authenticated: bool },
    /// Paired companion device authenticated via a scoped, expiring companion token.
    /// Never admin, never operator, always scoped to one explicit workspace.
    CompanionDevice {
        device_id: String,
        #[allow(dead_code)]
        label: String,
        workspace: String,
        #[allow(dead_code)]
        role: escurel_local::CompanionRole,
        expires_at_unix: u64,
    },
    /// Caller authenticated via OIDC / local JWT verifier.
    GatewayUser(Box<AuthContext>),
    /// Caller authenticated via the local loopback token + verified gateway relay assertion headers.
    /// Always non-admin, subject to SoD, and forced to `EventAclMode::Enforce`.
    GatewayRelayUser(Box<AuthContext>),
    /// Explicitly unauthenticated caller (never admin, never operator).
    #[allow(dead_code)]
    Anonymous,
}

impl Principal {
    /// Only `LocalOwner` or a `GatewayUser` with `Role::Admin` holds admin privilege.
    #[must_use]
    pub(crate) fn is_admin(&self) -> bool {
        match self {
            Self::LocalOwner { .. } => true,
            Self::GatewayUser(ctx) => matches!(ctx.role, escurel_auth::Role::Admin),
            Self::GatewayRelayUser(_) | Self::CompanionDevice { .. } | Self::Anonymous => false,
        }
    }

    /// Only `LocalOwner` or a `GatewayUser` with `operator == true` holds operator privilege.
    #[must_use]
    pub(crate) fn is_operator(&self) -> bool {
        match self {
            Self::LocalOwner { .. } => true,
            Self::GatewayUser(ctx) => ctx.operator,
            Self::GatewayRelayUser(_) | Self::CompanionDevice { .. } | Self::Anonymous => false,
        }
    }

    /// Whether this principal is blocked while the tenant is suspended.
    #[must_use]
    pub(crate) fn is_suspended_blocked(&self) -> bool {
        match self {
            Self::GatewayUser(ctx) => matches!(ctx.role, escurel_auth::Role::Agent),
            Self::GatewayRelayUser(_) | Self::CompanionDevice { .. } | Self::Anonymous => true,
            Self::LocalOwner { .. } => false,
        }
    }

    /// Borrow the underlying OIDC [`AuthContext`] when this is a [`Self::GatewayUser`].
    #[must_use]
    pub(crate) fn auth_context(&self) -> Option<&AuthContext> {
        match self {
            Self::GatewayUser(ctx) | Self::GatewayRelayUser(ctx) => Some(ctx),
            Self::LocalOwner { .. } | Self::CompanionDevice { .. } | Self::Anonymous => None,
        }
    }

    /// Effective RBAC role for tool listing and dispatch.
    /// `CompanionDevice` and `Anonymous` always map to `Role::Agent` (non-admin).
    #[must_use]
    pub(crate) fn role(&self) -> Option<escurel_auth::Role> {
        match self {
            Self::LocalOwner { .. } => Some(escurel_auth::Role::Admin),
            Self::GatewayUser(ctx) | Self::GatewayRelayUser(ctx) => Some(ctx.role),
            Self::CompanionDevice { .. } | Self::Anonymous => Some(escurel_auth::Role::Agent),
        }
    }

    /// Audit/ACL subject identifier.
    /// Open unauthenticated dev mode retains `"anonymous"` for existing structured log contracts.
    #[must_use]
    pub(crate) fn subject(&self) -> String {
        match self {
            Self::LocalOwner {
                authenticated: true,
            } => "owner".to_owned(),
            Self::LocalOwner {
                authenticated: false,
            }
            | Self::Anonymous => "anonymous".to_owned(),
            Self::CompanionDevice { device_id, .. } => format!("companion:{device_id}"),
            Self::GatewayUser(ctx) | Self::GatewayRelayUser(ctx) => ctx.subject.clone(),
        }
    }

    /// Tenant / workspace identifier associated with this principal.
    #[must_use]
    pub(crate) fn tenant_id(&self) -> &str {
        match self {
            Self::CompanionDevice { workspace, .. } => workspace.as_str(),
            Self::GatewayUser(ctx) | Self::GatewayRelayUser(ctx) => ctx.tenant_id.as_str(),
            Self::LocalOwner { .. } | Self::Anonymous => "default",
        }
    }

    /// `true` strictly for unauthenticated open dev mode (never for companion devices).
    #[must_use]
    pub(crate) fn is_unauthenticated_dev(&self) -> bool {
        matches!(
            self,
            Self::LocalOwner {
                authenticated: false
            }
        )
    }

    /// `true` for the single local host owner (authenticated via the `0600` local
    /// token OR open dev mode), so single-owner SoD exemptions apply while
    /// `CompanionDevice`, `GatewayUser`, and `Anonymous` remain subject to SoD.
    #[must_use]
    pub(crate) fn is_single_owner(&self) -> bool {
        matches!(self, Self::LocalOwner { .. })
    }

    /// `true` when this principal is a paired companion device.
    #[must_use]
    pub(crate) fn is_companion(&self) -> bool {
        matches!(self, Self::CompanionDevice { .. })
    }

    /// Return `(device_id, expires_at_unix)` when this principal is a companion device.
    #[must_use]
    pub(crate) fn companion_info(&self) -> Option<(&str, u64)> {
        match self {
            Self::CompanionDevice {
                device_id,
                expires_at_unix,
                ..
            } => Some((device_id.as_str(), *expires_at_unix)),
            _ => None,
        }
    }

    /// Effective event ACL mode for this principal: always `Enforce` for
    /// companion devices and relayed gateway users regardless of the global rollout setting.
    /// Hosted OIDC `GatewayUser` keeps the configured `ESCUREL_EVENT_ACL` mode.
    #[must_use]
    pub(crate) fn effective_event_acl(
        &self,
        configured: crate::server::EventAclMode,
    ) -> crate::server::EventAclMode {
        if self.is_companion() || matches!(self, Self::GatewayRelayUser(_)) {
            crate::server::EventAclMode::Enforce
        } else {
            configured
        }
    }

    /// Require admin privilege on local-only HTTP admin endpoints (`/shutdown`, `/sync/trigger`).
    #[allow(clippy::result_large_err)]
    pub(crate) fn require_local_admin_http(
        &self,
        action: &str,
    ) -> Result<(), axum::response::Response> {
        if self.is_admin() {
            Ok(())
        } else {
            Err((
                StatusCode::FORBIDDEN,
                Json(json!({
                    "error": "admin_required",
                    "message": format!("admin role required for {action}"),
                })),
            )
                .into_response())
        }
    }
}

pub const GATEWAY_SUBJECT_HEADER: &str = "x-escurel-gateway-subject";
pub const GATEWAY_TENANT_HEADER: &str = "x-escurel-gateway-tenant";
pub const GATEWAY_GROUPS_HEADER: &str = "x-escurel-gateway-groups";
pub const GATEWAY_JTI_HEADER: &str = "x-escurel-gateway-jti";

const MAX_GATEWAY_SUBJECT_BYTES: usize = 256;
const MAX_GATEWAY_TENANT_BYTES: usize = 128;
const MAX_GATEWAY_GROUPS_BYTES: usize = 1024;
const MAX_GATEWAY_JTI_BYTES: usize = 128;

fn is_reserved_identity(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    matches!(lower.as_str(), "owner" | "anonymous" | "admin" | "public")
        || lower.starts_with("escurel:")
        || lower.starts_with("companion:")
        || lower.starts_with("agent:")
        || lower.starts_with("group:")
}

pub(crate) fn has_any_gateway_header(headers: &HeaderMap) -> bool {
    headers
        .keys()
        .any(|k| k.as_str().starts_with("x-escurel-gateway-"))
}

fn single_header_str<'a>(headers: &'a HeaderMap, name: &str) -> Result<Option<&'a str>, String> {
    let mut iter = headers.get_all(name).iter();
    let Some(first) = iter.next() else {
        return Ok(None);
    };
    if iter.next().is_some() {
        return Err(format!("duplicate {name} header"));
    }
    let s = first
        .to_str()
        .map_err(|_| format!("invalid UTF-8/ASCII in {name} header"))?;
    Ok(Some(s))
}

#[allow(clippy::result_large_err)]
fn parse_gateway_assertion(headers: &HeaderMap) -> Result<Principal, axum::response::Response> {
    let subject = single_header_str(headers, GATEWAY_SUBJECT_HEADER)
        .map_err(|m| auth_failure(&m))?
        .ok_or_else(|| auth_failure("missing x-escurel-gateway-subject header"))?;
    if subject.is_empty()
        || subject.len() > MAX_GATEWAY_SUBJECT_BYTES
        || subject.chars().any(|c| c.is_whitespace() || c.is_control())
        || is_reserved_identity(subject)
    {
        return Err(auth_failure("invalid x-escurel-gateway-subject header"));
    }

    let tenant_id = single_header_str(headers, GATEWAY_TENANT_HEADER)
        .map_err(|m| auth_failure(&m))?
        .ok_or_else(|| auth_failure("missing x-escurel-gateway-tenant header"))?;
    if tenant_id.is_empty()
        || tenant_id.len() > MAX_GATEWAY_TENANT_BYTES
        || !tenant_id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':'))
    {
        return Err(auth_failure("invalid x-escurel-gateway-tenant header"));
    }

    if let Some(jti) =
        single_header_str(headers, GATEWAY_JTI_HEADER).map_err(|m| auth_failure(&m))?
        && (jti.is_empty()
            || jti.len() > MAX_GATEWAY_JTI_BYTES
            || jti.chars().any(|c| c.is_whitespace() || c.is_control()))
    {
        return Err(auth_failure("invalid x-escurel-gateway-jti header"));
    }

    let mut groups = Vec::new();
    if let Some(raw_groups) =
        single_header_str(headers, GATEWAY_GROUPS_HEADER).map_err(|m| auth_failure(&m))?
    {
        if raw_groups.len() > MAX_GATEWAY_GROUPS_BYTES || raw_groups.chars().any(char::is_control) {
            return Err(auth_failure("invalid x-escurel-gateway-groups header"));
        }
        for g in raw_groups
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            // Never permit privilege markers or reserved names (case-insensitive).
            if is_reserved_identity(g) || g.chars().any(|c| c.is_whitespace() || c.is_control()) {
                continue;
            }
            groups.push(g.to_owned());
        }
    }

    Ok(Principal::GatewayRelayUser(Box::new(AuthContext {
        subject: subject.to_owned(),
        tenant_id: tenant_id.to_owned(),
        role: escurel_auth::Role::Agent,
        operator: false,
        groups,
        run: None,
        actor: None,
        agent_skill: None,
        agent: None,
        bridge_turn: false,
        service: None,
        issued_at: None,
        asker: None,
        same_person: None,
        verified_identities: None,
    })))
}

/// Peer-aware variant of [`authenticate`]: rejects any `x-escurel-gateway-*`
/// assertion header arriving from a non-loopback socket peer (`403 Forbidden`).
#[cfg(test)]
pub(crate) async fn authenticate_with_peer(
    state: &crate::server::AppState,
    headers: &HeaderMap,
    peer_ip: Option<std::net::IpAddr>,
) -> Result<Principal, axum::response::Response> {
    if has_any_gateway_header(headers) && peer_ip.is_some_and(|ip| !ip.to_canonical().is_loopback())
    {
        return Err((
            StatusCode::FORBIDDEN,
            Json(json!({
                "error": "forbidden",
                "message": "gateway assertion headers are only accepted from loopback peers",
            })),
        )
            .into_response());
    }
    authenticate(state, headers).await
}

/// Run the auth gate and return an explicit non-optional [`Principal`].
///
/// `/mcp`, `/ingest`, `/blob`, `/ws`, and local admin endpoints share this gate
/// so HTTP, SSE, and WebSocket auth cannot drift apart.
pub(crate) async fn authenticate(
    state: &crate::server::AppState,
    headers: &HeaderMap,
) -> Result<Principal, axum::response::Response> {
    match state.verifier.as_ref() {
        Some(verifier) => {
            let served = state.served_tenant.as_deref();
            enforce_auth(verifier, headers, served)
                .await
                .map(|ctx| Principal::GatewayUser(Box::new(ctx)))
        }
        None => {
            if state.local_token.is_none() && state.companion_tokens.is_none() {
                if has_any_gateway_header(headers) {
                    return Err(auth_failure(
                        "gateway assertion headers require an authenticated local token",
                    ));
                }
                return Ok(Principal::LocalOwner {
                    authenticated: false,
                });
            }
            let Some(token) = bearer_token(headers) else {
                return Err(auth_failure("missing Authorization: Bearer header"));
            };
            if state
                .local_token
                .as_ref()
                .is_some_and(|local_token| local_token.verify(&token))
            {
                if has_any_gateway_header(headers) {
                    return parse_gateway_assertion(headers);
                }
                return Ok(Principal::LocalOwner {
                    authenticated: true,
                });
            }
            if let Some(companion_tokens) = state.companion_tokens.as_ref() {
                match companion_tokens.verify_status(&token) {
                    escurel_local::TokenCheck::Valid(record) => {
                        if has_any_gateway_header(headers) {
                            return Err((
                                StatusCode::FORBIDDEN,
                                Json(json!({
                                    "error": "forbidden",
                                    "message": "companion tokens may not send gateway assertion headers",
                                })),
                            )
                                .into_response());
                        }
                        let Some(served) = state.served_tenant.as_deref() else {
                            return Err((
                                StatusCode::FORBIDDEN,
                                Json(json!({
                                    "error": "forbidden",
                                    "message": "companion token requires an explicitly configured workspace scope",
                                })),
                            )
                                .into_response());
                        };
                        if !record.allows_workspace(served) {
                            return Err(forbidden_tenant(&record.workspace, served));
                        }
                        return Ok(Principal::CompanionDevice {
                            device_id: record.id,
                            label: record.label,
                            workspace: record.workspace,
                            role: record.role,
                            expires_at_unix: record.expires_at_unix,
                        });
                    }
                    escurel_local::TokenCheck::Expired => {
                        return Err(auth_failure("companion token expired"));
                    }
                    escurel_local::TokenCheck::Invalid => {}
                }
            }
            if let Some(local_verifier) = state.local_verifier.as_ref() {
                let served = state.served_tenant.as_deref();
                return enforce_auth(local_verifier, headers, served)
                    .await
                    .map(|ctx| Principal::GatewayUser(Box::new(ctx)));
            }
            Err(auth_failure("invalid local bearer token"))
        }
    }
}

/// RBAC group names from a verified principal, with the configured admin role
/// value removed.
///
/// The stripping is a security boundary, not tidying: `admin_role_value`
/// (e.g. `escurel:admin`) arrives in the same `groups` claim as ordinary
/// group names, so leaving it in would let a token grant itself admin
/// authority through a group ACL. Admin authority comes only from the
/// verified [`Role`](escurel_auth::Role) — never from a group name.
/// `escurel-index` strips reserved names (public/owner/admin) again as
/// defence in depth.
pub(crate) fn rbac_groups(state: &crate::server::AppState, principal: &Principal) -> Vec<String> {
    let auth_ctx = principal.auth_context();
    let cfg = state.verifier.as_ref().map(|v| v.config());
    let groups = strip_admin_value(
        auth_ctx.map(|c| c.groups.as_slice()).unwrap_or(&[]),
        cfg.map(|c| c.admin_role_value.as_str()),
    );
    // The operator, runner and bridge values are privilege markers in the same claim: never group
    // names, so no ACL can be written against them.
    [
        cfg.map(|c| c.operator_role_value.as_str()),
        cfg.map(|c| c.runner_role_value.as_str()),
        cfg.map(|c| c.bridge_role_value.as_str()),
    ]
    .into_iter()
    .fold(groups, |groups, value| strip_admin_value(&groups, value))
}

/// The stripping itself, separated so the security boundary is testable
/// without standing up an `AppState` and a verifier.
fn strip_admin_value(groups: &[String], admin_value: Option<&str>) -> Vec<String> {
    groups
        .iter()
        .filter(|g| Some(g.as_str()) != admin_value)
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests {
    use super::strip_admin_value;

    fn v(items: &[&str]) -> Vec<String> {
        items.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn the_admin_role_value_never_survives_as_a_group() {
        // The whole point: `escurel:admin` arrives in the same claim as
        // ordinary group names, so leaving it in would let a token grant
        // itself admin authority through a group ACL.
        let groups = v(&["eng", "escurel:admin", "ops"]);
        assert_eq!(
            strip_admin_value(&groups, Some("escurel:admin")),
            v(&["eng", "ops"])
        );
    }

    #[test]
    fn ordinary_groups_pass_through_in_order() {
        let groups = v(&["eng", "ops"]);
        assert_eq!(strip_admin_value(&groups, Some("escurel:admin")), groups);
    }

    #[test]
    fn stripping_is_exact_not_prefix_or_substring() {
        // `escurel:admins` is a different group and must survive; a
        // `starts_with`/`contains` implementation would eat it.
        let groups = v(&["escurel:admins", "not-escurel:admin", "escurel:admin"]);
        assert_eq!(
            strip_admin_value(&groups, Some("escurel:admin")),
            v(&["escurel:admins", "not-escurel:admin"])
        );
    }

    #[test]
    fn every_occurrence_is_removed() {
        // A claim carrying the value twice must not leave one behind.
        let groups = v(&["escurel:admin", "eng", "escurel:admin"]);
        assert_eq!(
            strip_admin_value(&groups, Some("escurel:admin")),
            v(&["eng"])
        );
    }

    #[test]
    fn no_configured_admin_value_strips_nothing() {
        let groups = v(&["eng", "escurel:admin"]);
        assert_eq!(strip_admin_value(&groups, None), groups);
    }

    #[test]
    fn an_absent_auth_context_yields_no_groups() {
        assert!(strip_admin_value(&[], Some("escurel:admin")).is_empty());
    }

    #[tokio::test]
    async fn companion_token_authenticates_respects_workspace_and_revokes_live() {
        use std::sync::Arc;

        use axum::http::{HeaderMap, HeaderValue, StatusCode};
        use escurel_local::{
            CompanionTokenStore, CompanionTokenVerifier, LocalBearerToken, create_dir_0700,
            default_companion_tokens_path,
        };

        let tmp = tempfile::TempDir::new().unwrap();
        let data_dir = tmp.path().join("data");
        create_dir_0700(&data_dir).unwrap();
        let local_tok =
            Arc::new(LocalBearerToken::load_or_generate(None, &data_dir.join("token")).unwrap());
        let companion_path = default_companion_tokens_path(&data_dir);
        let store = CompanionTokenStore::new(&companion_path);
        let verifier = Arc::new(CompanionTokenVerifier::new(&companion_path));

        let cfg = crate::local_mode::test_server_config("personal");
        let mut state = crate::server::build_app_state(&cfg, Arc::new(escurel_obs::Metrics::new()))
            .await
            .unwrap();
        state.local_token = Some(local_tok);
        state.companion_tokens = Some(verifier);

        // Issue a workspace-scoped companion token and verify it maps to non-admin CompanionDevice.
        let (rec, plain) = store.issue("iPhone", "personal").unwrap();
        let mut headers = HeaderMap::new();
        headers.insert(
            "authorization",
            HeaderValue::from_str(&format!("Bearer {plain}")).unwrap(),
        );
        let principal = super::authenticate(&state, &headers).await.unwrap();
        assert!(matches!(
            principal,
            super::Principal::CompanionDevice { ref device_id, ref workspace, .. }
            if device_id == &rec.id && workspace == "personal"
        ));
        assert!(!principal.is_admin());
        assert!(!principal.is_operator());
        assert!(
            principal
                .require_local_admin_http("POST /shutdown")
                .is_err()
        );

        // Local owner bearer maps to authenticated LocalOwner (is_admin = true).
        let local_plain = state.local_token.as_ref().unwrap().expose().to_owned();
        let mut owner_headers = HeaderMap::new();
        owner_headers.insert(
            "authorization",
            HeaderValue::from_str(&format!("Bearer {local_plain}")).unwrap(),
        );
        let owner = super::authenticate(&state, &owner_headers).await.unwrap();
        assert!(matches!(
            owner,
            super::Principal::LocalOwner {
                authenticated: true
            }
        ));
        assert!(owner.is_admin());
        assert!(owner.is_operator());

        // Same token rejected with 403 on a different workspace.
        let mut other_ws_state = state.clone();
        other_ws_state.served_tenant = Some("work".to_owned());
        let err = super::authenticate(&other_ws_state, &headers)
            .await
            .unwrap_err();
        assert_eq!(err.status(), StatusCode::FORBIDDEN);

        // Companion token rejected with 403 when served_tenant is unset.
        let mut unset_ws_state = state.clone();
        unset_ws_state.served_tenant = None;
        let err = super::authenticate(&unset_ws_state, &headers)
            .await
            .unwrap_err();
        assert_eq!(err.status(), StatusCode::FORBIDDEN);

        // Companion token must NEVER allow wildcard workspace grants.
        assert!(store.issue("iPad", "*").is_err());
        assert!(store.issue("iPad", "").is_err());

        // Tampered on-disk wildcard token must still be rejected with 403.
        let tampered_plain = "b".repeat(64);
        let tampered_json = serde_json::json!({
            "version": 1,
            "tokens": [{
                "id": "tampered1",
                "label": "Tampered",
                "token_sha256": format!("{:x}", <sha2::Sha256 as sha2::Digest>::digest(tampered_plain.as_bytes())),
                "workspace": "*",
                "created_at_rfc3339": "2026-01-01T00:00:00Z",
                "expires_at_unix": 4_102_444_800u64,
                "role": "device"
            }]
        });
        let tampered_path = companion_path.clone();
        escurel_local::write_secret_0600(
            &tampered_path,
            &serde_json::to_string_pretty(&tampered_json).unwrap(),
        )
        .unwrap();
        let mut tampered_headers = HeaderMap::new();
        tampered_headers.insert(
            "authorization",
            HeaderValue::from_str(&format!("Bearer {tampered_plain}")).unwrap(),
        );
        let err = super::authenticate(&state, &tampered_headers)
            .await
            .unwrap_err();
        assert_eq!(err.status(), StatusCode::FORBIDDEN);

        // Restore store with rec & test expired token returns 401.
        let (_exp_rec, exp_plain) = store
            .issue_with_ttl_at("Expired", "personal", 10, 1_000)
            .unwrap();
        let mut exp_headers = HeaderMap::new();
        exp_headers.insert(
            "authorization",
            HeaderValue::from_str(&format!("Bearer {exp_plain}")).unwrap(),
        );
        let err = super::authenticate(&state, &exp_headers).await.unwrap_err();
        assert_eq!(err.status(), StatusCode::UNAUTHORIZED);

        // Re-issue live token and revoke without recreating AppState -> immediate 401.
        let (rec2, plain2) = store.issue("iPhone", "personal").unwrap();
        let mut headers2 = HeaderMap::new();
        headers2.insert(
            "authorization",
            HeaderValue::from_str(&format!("Bearer {plain2}")).unwrap(),
        );
        assert!(super::authenticate(&state, &headers2).await.is_ok());
        assert!(store.revoke(&rec2.id).unwrap());
        let err = super::authenticate(&state, &headers2).await.unwrap_err();
        assert_eq!(err.status(), StatusCode::UNAUTHORIZED);
    }

    #[tokio::test]
    async fn gateway_assertion_headers_require_local_token_and_enforce_sod() {
        use std::sync::Arc;

        use axum::http::{HeaderMap, HeaderValue, StatusCode};
        use escurel_local::{
            CompanionTokenStore, CompanionTokenVerifier, LocalBearerToken, create_dir_0700,
            default_companion_tokens_path,
        };

        let tmp = tempfile::TempDir::new().unwrap();
        let data_dir = tmp.path().join("data");
        create_dir_0700(&data_dir).unwrap();
        let local_tok =
            Arc::new(LocalBearerToken::load_or_generate(None, &data_dir.join("token")).unwrap());
        let companion_path = default_companion_tokens_path(&data_dir);
        let cstore = CompanionTokenStore::new(&companion_path);
        let cverifier = Arc::new(CompanionTokenVerifier::new(&companion_path));

        let cfg = crate::local_mode::test_server_config("team-ops");
        let mut state = crate::server::build_app_state(&cfg, Arc::new(escurel_obs::Metrics::new()))
            .await
            .unwrap();
        state.local_token = Some(local_tok);
        state.companion_tokens = Some(cverifier);
        let local_plain = state.local_token.as_ref().unwrap().expose().to_owned();

        // Valid local token + valid gateway assertion -> non-admin GatewayUser (SoD enforced).
        let mut h = HeaderMap::new();
        h.insert(
            "authorization",
            HeaderValue::from_str(&format!("Bearer {local_plain}")).unwrap(),
        );
        h.insert(
            super::GATEWAY_SUBJECT_HEADER,
            HeaderValue::from_static("alice@acme.test"),
        );
        h.insert(
            super::GATEWAY_TENANT_HEADER,
            HeaderValue::from_static("t_acme"),
        );
        h.insert(
            super::GATEWAY_GROUPS_HEADER,
            HeaderValue::from_static("ops,escurel:admin,admin,owner,public,reviewers"),
        );
        let p = super::authenticate(&state, &h).await.unwrap();
        assert_eq!(p.subject(), "alice@acme.test");
        assert_eq!(p.tenant_id(), "t_acme");
        assert!(!p.is_admin());
        assert!(!p.is_operator());
        assert!(!p.is_single_owner());
        assert!(!p.is_unauthenticated_dev());
        let ctx = p.auth_context().expect("GatewayUser AuthContext");
        assert_eq!(ctx.groups, vec!["ops".to_owned(), "reviewers".to_owned()]);
        assert!(ctx.run.is_none());
        assert!(ctx.actor.is_none());
        assert!(ctx.service.is_none());

        // Missing tenant -> fail closed (401), never degrade to LocalOwner.
        let mut missing_tenant = HeaderMap::new();
        missing_tenant.insert(
            "authorization",
            HeaderValue::from_str(&format!("Bearer {local_plain}")).unwrap(),
        );
        missing_tenant.insert(
            super::GATEWAY_SUBJECT_HEADER,
            HeaderValue::from_static("alice@acme.test"),
        );
        assert_eq!(
            super::authenticate(&state, &missing_tenant)
                .await
                .unwrap_err()
                .status(),
            StatusCode::UNAUTHORIZED
        );

        // Reserved subject ("owner") -> fail closed (401).
        let mut reserved_sub = HeaderMap::new();
        reserved_sub.insert(
            "authorization",
            HeaderValue::from_str(&format!("Bearer {local_plain}")).unwrap(),
        );
        reserved_sub.insert(
            super::GATEWAY_SUBJECT_HEADER,
            HeaderValue::from_static("owner"),
        );
        reserved_sub.insert(
            super::GATEWAY_TENANT_HEADER,
            HeaderValue::from_static("t_acme"),
        );
        assert_eq!(
            super::authenticate(&state, &reserved_sub)
                .await
                .unwrap_err()
                .status(),
            StatusCode::UNAUTHORIZED
        );

        // Duplicate subject header -> fail closed (401).
        let mut dup_sub = HeaderMap::new();
        dup_sub.insert(
            "authorization",
            HeaderValue::from_str(&format!("Bearer {local_plain}")).unwrap(),
        );
        dup_sub.append(
            super::GATEWAY_SUBJECT_HEADER,
            HeaderValue::from_static("alice@acme.test"),
        );
        dup_sub.append(
            super::GATEWAY_SUBJECT_HEADER,
            HeaderValue::from_static("carol@acme.test"),
        );
        dup_sub.insert(
            super::GATEWAY_TENANT_HEADER,
            HeaderValue::from_static("t_acme"),
        );
        assert_eq!(
            super::authenticate(&state, &dup_sub)
                .await
                .unwrap_err()
                .status(),
            StatusCode::UNAUTHORIZED
        );

        // Unauthenticated dev mode + gateway header -> fail closed (401).
        let mut open_state = state.clone();
        open_state.local_token = None;
        open_state.companion_tokens = None;
        let mut open_h = HeaderMap::new();
        open_h.insert(
            super::GATEWAY_SUBJECT_HEADER,
            HeaderValue::from_static("alice@acme.test"),
        );
        open_h.insert(
            super::GATEWAY_TENANT_HEADER,
            HeaderValue::from_static("t_acme"),
        );
        assert_eq!(
            super::authenticate(&open_state, &open_h)
                .await
                .unwrap_err()
                .status(),
            StatusCode::UNAUTHORIZED
        );

        // Companion token CANNOT spoof gateway subject headers (rejected with 403).
        let (_crec, cplain) = cstore.issue("phone", "team-ops").unwrap();
        let mut ch = HeaderMap::new();
        ch.insert(
            "authorization",
            HeaderValue::from_str(&format!("Bearer {cplain}")).unwrap(),
        );
        ch.insert(
            super::GATEWAY_SUBJECT_HEADER,
            HeaderValue::from_static("carol@acme.test"),
        );
        ch.insert(
            super::GATEWAY_TENANT_HEADER,
            HeaderValue::from_static("t_acme"),
        );
        let err = super::authenticate(&state, &ch).await.unwrap_err();
        assert_eq!(err.status(), StatusCode::FORBIDDEN);

        // Case-insensitive reserved identities and prefixes fail closed (401).
        for bad_sub in [
            "OWNER",
            "Admin",
            "companion:dev1",
            "agent:bot",
            "group:ops",
            "escurel:runner",
        ] {
            let mut bh = HeaderMap::new();
            bh.insert(
                "authorization",
                HeaderValue::from_str(&format!("Bearer {local_plain}")).unwrap(),
            );
            bh.insert(
                super::GATEWAY_SUBJECT_HEADER,
                HeaderValue::from_str(bad_sub).unwrap(),
            );
            bh.insert(
                super::GATEWAY_TENANT_HEADER,
                HeaderValue::from_static("t_acme"),
            );
            assert_eq!(
                super::authenticate(&state, &bh).await.unwrap_err().status(),
                StatusCode::UNAUTHORIZED,
                "expected 401 for reserved subject {bad_sub}"
            );
        }

        // GatewayRelayUser ALWAYS enforces event ACLs even when configured mode is Off.
        assert_eq!(
            p.effective_event_acl(crate::server::EventAclMode::Off),
            crate::server::EventAclMode::Enforce
        );
        // Hosted OIDC GatewayUser preserves configured Off/Log mode!
        let hosted = super::Principal::GatewayUser(Box::new(ctx.clone()));
        assert_eq!(
            hosted.effective_event_acl(crate::server::EventAclMode::Off),
            crate::server::EventAclMode::Off
        );
        assert_eq!(
            hosted.effective_event_acl(crate::server::EventAclMode::Log),
            crate::server::EventAclMode::Log
        );

        // Reject non-loopback peer IP carrying gateway assertion headers.
        let remote_ip: std::net::IpAddr = "203.0.113.10".parse().unwrap();
        assert_eq!(
            super::authenticate_with_peer(&state, &h, Some(remote_ip))
                .await
                .unwrap_err()
                .status(),
            StatusCode::FORBIDDEN
        );
        let loop_ip: std::net::IpAddr = "127.0.0.1".parse().unwrap();
        assert!(
            super::authenticate_with_peer(&state, &h, Some(loop_ip))
                .await
                .is_ok()
        );
    }
}
