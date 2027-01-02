use std::collections::BTreeSet;
use std::sync::Arc;

use datazoo_link_core::{
    ASSERTION_EXPIRY_LEEWAY_SEC, ApprovalV2Claims, AssertionClaims, ConfirmClaims, ConfirmVerifier,
    ConfirmVerifyContext, ToolGrammar, TrustBundle, ct_equals_str, is_valid_workspace_id,
    jcs_sha256_hex, parse_strict_json, sha256_hex,
};
use datazoo_link_node::{
    CloudEnrollment, McpCallMeta, NodeTrustPolicy, ReplayLedger, TrustDecision,
    make_enrollment_scope,
};

use crate::errors::{AdapterError, Result};

/// Canonical default allowlist of read-only Escurel MCP tools, derived from
/// `escurel_types::tools::READ_ONLY_TOOLS` (single source of truth shared with
/// `escurel-server` `annotations.readOnlyHint`).
/// Every other `tools/call` tool fails closed to `can_write`!
pub fn default_read_only_tools() -> BTreeSet<String> {
    escurel_types::tools::READ_ONLY_TOOLS
        .iter()
        .map(|name| (*name).to_owned())
        .collect()
}

const ALLOWED_READ_ONLY_MCP_METHODS: &[&str] = &[
    "initialize",
    "notifications/initialized",
    "ping",
    "tools/list",
    "resources/list",
    "resources/templates/list",
    "resources/read",
    "resources/subscribe",
    "resources/unsubscribe",
    "prompts/list",
    "prompts/get",
    "notifications/cancelled",
];

/// Selected strictly **locally at enrollment** — NEVER overridden by gateway claims!
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ApprovalMode {
    SoloConfirm,
    TeamFourEyes,
}

pub trait WorkspaceAclChecker: Send + Sync {
    fn can_read(&self, subject: &str, device_id: &str, workspace: &str) -> bool;
    fn can_write(&self, subject: &str, device_id: &str, workspace: &str) -> bool;
}

#[derive(Clone)]
pub struct EscurelPolicyConfig {
    pub approval_mode: ApprovalMode,
    pub allowed_workspaces: BTreeSet<String>,
    pub acl_checker: Arc<dyn WorkspaceAclChecker>,
    pub trust_bundle: Option<TrustBundle>,
    pub read_only_tools: BTreeSet<String>,
}

impl std::fmt::Debug for EscurelPolicyConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EscurelPolicyConfig")
            .field("approval_mode", &self.approval_mode)
            .field("allowed_workspaces", &self.allowed_workspaces)
            .field("read_only_tools", &self.read_only_tools)
            .finish()
    }
}

pub struct EscurelTrustPolicy {
    cfg: EscurelPolicyConfig,
    tool_grammar: ToolGrammar,
}

impl std::fmt::Debug for EscurelTrustPolicy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("EscurelTrustPolicy")
            .field("approval_mode", &self.cfg.approval_mode)
            .field("tool_grammar", &self.tool_grammar)
            .finish()
    }
}

impl EscurelTrustPolicy {
    pub fn new(cfg: EscurelPolicyConfig) -> Self {
        Self {
            cfg,
            tool_grammar: ToolGrammar::simple_identifier(128),
        }
    }

    pub fn approval_mode(&self) -> ApprovalMode {
        self.cfg.approval_mode
    }

    pub fn tool_grammar(&self) -> ToolGrammar {
        self.tool_grammar
    }

    /// Verifies a live Solo second-device confirmation token (`datazoo-link-confirm+jwt`).
    /// Strictly refused when local enrollment mode is `TeamFourEyes`, rejects empty `expected_req_id`,
    /// and atomically reserves `claims.jti` in `replay_ledger` to prevent token replay!
    pub fn verify_solo_confirm(
        &self,
        token: &str,
        enrollment: &CloudEnrollment,
        ctx: &ConfirmVerifyContext,
        verifier: &ConfirmVerifier,
        replay_ledger: &dyn ReplayLedger,
    ) -> Result<ConfirmClaims> {
        if self.cfg.approval_mode != ApprovalMode::SoloConfirm {
            return Err(AdapterError::Forbidden(
                "solo confirm token rejected: enrollment requires team four-eyes approval"
                    .to_owned(),
            ));
        }
        if ctx.expected_req_id.is_empty() {
            return Err(AdapterError::InvalidRequest(
                "confirm verification requires non-empty expected_req_id".to_owned(),
            ));
        }
        if !self.cfg.allowed_workspaces.contains(&ctx.expected_res)
            || !is_valid_workspace_id(&ctx.expected_res)
        {
            return Err(AdapterError::Forbidden(
                "confirm workspace is not permitted on this node".to_owned(),
            ));
        }
        if !enrollment.active {
            return Err(AdapterError::Forbidden(
                "confirm rejected: enrollment is not active".to_owned(),
            ));
        }
        if !ct_equals_str(&ctx.expected_node_id, &enrollment.outpost_id)
            || ctx.expected_enrollment_gen != enrollment.enrollment_gen
        {
            return Err(AdapterError::Forbidden(
                "confirm context does not match active enrollment".to_owned(),
            ));
        }
        let claims = verifier
            .verify(token, ctx)
            .map_err(|e| AdapterError::Forbidden(e.to_string()))?;
        if !ct_equals_str(&claims.tid, &enrollment.tenant_id)
            || !ct_equals_str(&claims.iss, &enrollment.trust_bundle.issuer)
        {
            return Err(AdapterError::Forbidden(
                "confirm token tenant or issuer does not match active enrollment".to_owned(),
            ));
        }
        let scope = make_enrollment_scope(&enrollment.tenant_id, &enrollment.outpost_id);
        let ns_issuer = format!("confirm:{}", claims.iss);
        let exp_ms = claims
            .exp
            .saturating_add(ASSERTION_EXPIRY_LEEWAY_SEC)
            .saturating_mul(1000);
        if !replay_ledger.reserve_for_scope(
            &scope,
            &ns_issuer,
            enrollment.enrollment_gen,
            &claims.jti,
            exp_ms,
        ) {
            return Err(AdapterError::Forbidden(
                "confirm token replay rejected (GW-R002)".to_owned(),
            ));
        }
        Ok(claims)
    }

    fn check_common_workspace(
        &self,
        enrollment: &CloudEnrollment,
        claims: &AssertionClaims,
    ) -> std::result::Result<(), &'static str> {
        if !ct_equals_str(&claims.tid, &enrollment.tenant_id) {
            return Err("EPL-AUTH-WRONG-TENANT");
        }
        if !is_valid_workspace_id(&claims.res) {
            return Err("EPL-AUTH-INVALID-WORKSPACE");
        }
        if !self.cfg.allowed_workspaces.contains(&claims.res) {
            return Err("EPL-AUTH-WORKSPACE-DENIED");
        }
        if claims.sub.is_empty() {
            return Err("EPL-AUTH-MISSING-SUB");
        }
        Ok(())
    }
}

fn deny(code: &str) -> TrustDecision {
    TrustDecision {
        allowed: false,
        error_code: code.to_owned(),
        is_admin: false,
        ..Default::default()
    }
}

impl NodeTrustPolicy for EscurelTrustPolicy {
    fn compute_channel_args_sha256(
        &self,
        channel: &str,
        body: &[u8],
    ) -> std::result::Result<String, (u16, String)> {
        match channel {
            // `ingest` carries both JSON control ops (begin/commit/abort) AND raw binary `ingest.part` chunks!
            "ingest" => Ok(sha256_hex(body)),
            "events" => {
                if body.is_empty() {
                    return jcs_sha256_hex(&datazoo_link_core::JsonValue::Object(
                        Default::default(),
                    ))
                    .map_err(|_| (400, "EPL-MALFORMED-INPUT".to_owned()));
                }
                let parsed =
                    parse_strict_json(body).map_err(|_| (400, "EPL-MALFORMED-INPUT".to_owned()))?;
                jcs_sha256_hex(&parsed).map_err(|_| (400, "EPL-MALFORMED-INPUT".to_owned()))
            }
            _ => Err((400, "EPL-AUTH-CHANNEL-MISMATCH".to_owned())),
        }
    }

    fn authorize_mcp(
        &self,
        enrollment: &CloudEnrollment,
        verified_claims: &AssertionClaims,
        meta: &McpCallMeta,
    ) -> TrustDecision {
        if let Err(code) = self.check_common_workspace(enrollment, verified_claims) {
            return deny(code);
        }
        let device_id = verified_claims.client_id.as_str();
        let permitted = if meta.method == "tools/call" {
            if !self.tool_grammar.is_valid(&meta.tool_name) {
                return deny("EPL-APPROVAL-WRONG-TOOL");
            }
            // Fail-closed: EVERY tool not in explicit `read_only_tools` allowlist requires `can_write`.
            if self.cfg.read_only_tools.contains(&meta.tool_name) {
                self.cfg
                    .acl_checker
                    .can_read(&verified_claims.sub, device_id, &verified_claims.res)
            } else {
                self.cfg.acl_checker.can_write(
                    &verified_claims.sub,
                    device_id,
                    &verified_claims.res,
                )
            }
        } else if ALLOWED_READ_ONLY_MCP_METHODS.contains(&meta.method.as_str()) {
            self.cfg
                .acl_checker
                .can_read(&verified_claims.sub, device_id, &verified_claims.res)
        } else {
            return deny("EPL-AUTH-METHOD-DENIED");
        };
        if !permitted {
            return deny("ESC-ACL-DENIED");
        }
        TrustDecision {
            allowed: true,
            error_code: String::new(),
            error_message: String::new(),
            paired_subject: verified_claims.sub.clone(),
            effective_issuer: verified_claims.iss.clone(),
            effective_subject: verified_claims.sub.clone(),
            roles: Vec::new(),
            // INVARIANT: Escurel remote adapter NEVER grants implicit admin!
            is_admin: false,
        }
    }

    fn authorize_channel(
        &self,
        channel: &str,
        enrollment: &CloudEnrollment,
        verified_claims: &AssertionClaims,
        _body: &[u8],
    ) -> TrustDecision {
        if !matches!(channel, "events" | "ingest") {
            return deny("EPL-AUTH-CHANNEL-MISMATCH");
        }
        if let Err(code) = self.check_common_workspace(enrollment, verified_claims) {
            return deny(code);
        }
        let device_id = verified_claims.client_id.as_str();
        let permitted = match channel {
            "events" => {
                self.cfg
                    .acl_checker
                    .can_read(&verified_claims.sub, device_id, &verified_claims.res)
            }
            "ingest" => self.cfg.acl_checker.can_write(
                &verified_claims.sub,
                device_id,
                &verified_claims.res,
            ),
            _ => false,
        };
        if !permitted {
            return deny("ESC-ACL-DENIED");
        }
        TrustDecision {
            allowed: true,
            paired_subject: verified_claims.sub.clone(),
            effective_issuer: verified_claims.iss.clone(),
            effective_subject: verified_claims.sub.clone(),
            is_admin: false,
            ..Default::default()
        }
    }

    /// Returns `None` to ALLOW, `Some(error_code)` to DENY (per `datazoo-link-node` contract).
    fn authorize_approval(
        &self,
        enrollment: &CloudEnrollment,
        verified_claims: &ApprovalV2Claims,
    ) -> Option<String> {
        if self.cfg.approval_mode != ApprovalMode::TeamFourEyes {
            return Some("ESC-APPROVAL-MODE-SOLO-LOCKED".to_owned());
        }
        if !ct_equals_str(&verified_claims.tid, &enrollment.tenant_id) {
            return Some("EPL-AUTH-WRONG-TENANT".to_owned());
        }
        if verified_claims.req_sub.is_empty()
            || verified_claims.app_sub.is_empty()
            || verified_claims.app_sub == verified_claims.req_sub
        {
            return Some("GW-R003".to_owned());
        }
        if !self.tool_grammar.is_valid(&verified_claims.tool) {
            return Some("EPL-APPROVAL-WRONG-TOOL".to_owned());
        }
        None
    }
}
