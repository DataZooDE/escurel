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

/// Run the auth gate when a verifier is configured.
///
/// `Ok(None)` means no verifier is wired — dev / on-host mode, where the
/// gateway is open. `Err` is a ready-to-return error response.
///
/// `/mcp` and `/ingest` each open with this exact block. They diverge
/// immediately afterwards (JSON-RPC error envelopes vs plain HTTP JSON, and
/// different quota dimensions), which is why only the block itself is shared
/// — folding the divergent halves together would mean inventing a common
/// error shape neither route wants. R5 of
/// `docs/notes/complexity-reduction-plan.md`.
pub(crate) async fn authenticate(
    state: &crate::server::AppState,
    headers: &HeaderMap,
) -> Result<Option<AuthContext>, axum::response::Response> {
    match state.verifier.as_ref() {
        Some(verifier) => {
            let served = state.served_tenant.as_deref();
            enforce_auth(verifier, headers, served).await.map(Some)
        }
        None => {
            if state.local_token.is_none() && state.companion_tokens.is_none() {
                return Ok(None);
            }
            let Some(token) = bearer_token(headers) else {
                return Err(auth_failure("missing Authorization: Bearer header"));
            };
            if state
                .local_token
                .as_ref()
                .is_some_and(|local_token| local_token.verify(&token))
            {
                return Ok(None);
            }
            if let Some(companion_tokens) = state.companion_tokens.as_ref()
                && let Some(record) = companion_tokens.verify(&token)
            {
                if let Some(served) = state.served_tenant.as_deref()
                    && !record.allows_workspace(served)
                {
                    return Err(forbidden_tenant(&record.workspace, served));
                }
                return Ok(None);
            }
            if let Some(local_verifier) = state.local_verifier.as_ref() {
                let served = state.served_tenant.as_deref();
                return enforce_auth(local_verifier, headers, served)
                    .await
                    .map(Some);
            }
            Err(auth_failure("invalid local bearer token"))
        }
    }
}

/// RBAC group names from a verified token, with the configured admin role
/// value removed.
///
/// The stripping is a security boundary, not tidying: `admin_role_value`
/// (e.g. `escurel:admin`) arrives in the same `groups` claim as ordinary
/// group names, so leaving it in would let a token grant itself admin
/// authority through a group ACL. Admin authority comes only from the
/// verified [`Role`](escurel_auth::Role) — never from a group name.
/// `escurel-index` strips reserved names (public/owner/admin) again as
/// defence in depth.
///
/// `/mcp` and `/ingest` computed this identically, the second with a comment
/// reading "mirroring `mcp_inner`". A security check maintained by mirroring
/// is one edit away from being two different checks.
pub(crate) fn rbac_groups(
    state: &crate::server::AppState,
    auth_ctx: Option<&AuthContext>,
) -> Vec<String> {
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

        // Issue a workspace-scoped companion token and verify it works immediately.
        let (rec, plain) = store.issue("iPhone", "personal").unwrap();
        let mut headers = HeaderMap::new();
        headers.insert(
            "authorization",
            HeaderValue::from_str(&format!("Bearer {plain}")).unwrap(),
        );
        assert!(super::authenticate(&state, &headers).await.is_ok());

        // Same token rejected with 403 on a different workspace.
        let mut other_ws_state = state.clone();
        other_ws_state.served_tenant = Some("work".to_owned());
        let err = super::authenticate(&other_ws_state, &headers)
            .await
            .unwrap_err();
        assert_eq!(err.status(), StatusCode::FORBIDDEN);

        // Wildcard token works on both workspaces.
        let (_wild_rec, wild_plain) = store.issue("iPad", "*").unwrap();
        let mut wild_headers = HeaderMap::new();
        wild_headers.insert(
            "authorization",
            HeaderValue::from_str(&format!("Bearer {wild_plain}")).unwrap(),
        );
        assert!(super::authenticate(&state, &wild_headers).await.is_ok());
        assert!(
            super::authenticate(&other_ws_state, &wild_headers)
                .await
                .is_ok()
        );

        // Revoke without recreating AppState -> immediate 401.
        assert!(store.revoke(&rec.id).unwrap());
        let err = super::authenticate(&state, &headers).await.unwrap_err();
        assert_eq!(err.status(), StatusCode::UNAUTHORIZED);
    }
}
