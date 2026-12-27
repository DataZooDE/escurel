use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

use p256::ecdsa::VerifyingKey;

use crate::assertion::{is_valid_workspace_id, make_assertion_audience};
use crate::clock::{Clock, SystemClock};
use crate::crypto::CoreSigner;
use crate::encoding::ct_equals_str;
use crate::errors::{format_clock_skew_guidance, ErrorCode, LinkError, Result};
use crate::jws;
use crate::strict_json::{is_security_relevant_unknown_field, read_checked_i64, JsonValue};
use crate::tool_grammar::ToolGrammar;
use crate::trust_bundle::{build_online_key_cache, validate_pinned_trust_bundle, TrustBundle};

/// Separate Solo second-device user-presence confirmation token.
/// NEVER accepted by `ApprovalV2Verifier`, and NEVER relaxes four-eyes (`app_sub != req_sub`).
pub const CONFIRM_TYP: &str = "datazoo-link-confirm+jwt";
pub const MAX_CONFIRM_LIFETIME_SEC: i64 = 300;
pub const DEFAULT_CONFIRM_LIFETIME_SEC: i64 = 120;
pub const CONFIRM_FUTURE_LEEWAY_SEC: i64 = 30;
pub const CONFIRM_EXPIRY_LEEWAY_SEC: i64 = 15;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmClaims {
    pub iss: String,
    pub tid: String,
    pub aud: String,
    pub res: String,
    pub jti: String,
    pub req_id: String,
    pub sub: String,
    pub device_id: String,
    pub tool: String,
    pub args_sha256: String,
    pub policy_fp: String,
    pub iat: i64,
    pub exp: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmVerifyContext {
    pub expected_node_id: String,
    pub expected_enrollment_gen: u64,
    pub expected_res: String,
    pub expected_sub: String,
    pub expected_device_id: String,
    pub expected_req_id: String,
    pub expected_tool: String,
    pub expected_args_sha256: String,
    pub expected_policy_fp: String,
    pub tool_grammar: ToolGrammar,
}

pub fn sign_confirm(
    signer: &dyn CoreSigner,
    c: &ConfirmClaims,
    grammar: ToolGrammar,
) -> Result<String> {
    if c.iss.is_empty()
        || c.tid.is_empty()
        || c.aud.is_empty()
        || c.res.is_empty()
        || c.jti.is_empty()
        || c.req_id.is_empty()
        || c.sub.is_empty()
        || c.device_id.is_empty()
        || c.tool.is_empty()
        || c.args_sha256.is_empty()
        || c.policy_fp.is_empty()
    {
        return Err(LinkError::new(
            ErrorCode::ApprovalInvalid,
            "confirm: missing required claim",
        ));
    }
    if !is_valid_workspace_id(&c.res) {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "confirm: invalid workspace res claim",
        ));
    }
    if !grammar.is_valid(&c.tool) {
        return Err(LinkError::new(
            ErrorCode::ApprovalWrongTool,
            "confirm: tool name violates configured grammar",
        ));
    }
    if c.iat <= 0 || c.exp <= c.iat || (c.exp - c.iat) > MAX_CONFIRM_LIFETIME_SEC {
        return Err(LinkError::new(
            ErrorCode::ApprovalBadLifetime,
            "confirm: lifetime must be in (0, 300] seconds",
        ));
    }
    let payload = serde_json::json!({
        "iss": c.iss,
        "tid": c.tid,
        "aud": c.aud,
        "res": c.res,
        "jti": c.jti,
        "req_id": c.req_id,
        "sub": c.sub,
        "device_id": c.device_id,
        "tool": c.tool,
        "args_sha256": c.args_sha256,
        "policy_fp": c.policy_fp,
        "iat": c.iat,
        "exp": c.exp,
    });
    jws::encode_es256(CONFIRM_TYP, signer.kid(), &payload, |msg| {
        signer.sign_es256(msg)
    })
}

struct VerifierState {
    bundle: TrustBundle,
    online_keys: BTreeMap<String, VerifyingKey>,
}

pub struct ConfirmVerifier {
    state: RwLock<VerifierState>,
    clock: Arc<dyn Clock>,
}

impl std::fmt::Debug for ConfirmVerifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ConfirmVerifier").finish_non_exhaustive()
    }
}

impl ConfirmVerifier {
    pub fn new(pinned_bundle: TrustBundle, clock: Option<Arc<dyn Clock>>) -> Result<Self> {
        let bundle = validate_pinned_trust_bundle(&pinned_bundle, None)?;
        let online_keys = build_online_key_cache(&bundle)?;
        Ok(Self {
            state: RwLock::new(VerifierState {
                bundle,
                online_keys,
            }),
            clock: clock.unwrap_or_else(|| Arc::new(SystemClock)),
        })
    }

    pub fn update_bundle(&self, pinned_bundle: TrustBundle) -> Result<()> {
        let mut guard = self
            .state
            .write()
            .map_err(|_| LinkError::new(ErrorCode::InternalError, "confirm verifier poisoned"))?;
        let next = validate_pinned_trust_bundle(&pinned_bundle, Some(&guard.bundle))?;
        let online_keys = build_online_key_cache(&next)?;
        guard.bundle = next;
        guard.online_keys = online_keys;
        Ok(())
    }

    pub fn verify(&self, token: &str, ctx: &ConfirmVerifyContext) -> Result<ConfirmClaims> {
        if ctx.expected_node_id.is_empty()
            || ctx.expected_enrollment_gen == 0
            || ctx.expected_res.is_empty()
            || ctx.expected_sub.is_empty()
            || ctx.expected_device_id.is_empty()
            || ctx.expected_tool.is_empty()
            || ctx.expected_args_sha256.is_empty()
            || ctx.expected_policy_fp.is_empty()
        {
            return Err(LinkError::new(
                ErrorCode::InvalidArgument,
                "confirm: incomplete verification context",
            ));
        }
        if !ctx.tool_grammar.is_valid(&ctx.expected_tool) {
            return Err(LinkError::new(
                ErrorCode::ApprovalWrongTool,
                "confirm: expected tool violates grammar",
            ));
        }

        let now = self.clock.now_s();
        let (expected_issuer, expected_tenant, verified) = {
            let guard = self.state.read().map_err(|_| {
                LinkError::new(ErrorCode::InternalError, "confirm verifier poisoned")
            })?;
            if guard.bundle.not_after <= 0 || now >= guard.bundle.not_after {
                return Err(LinkError::new(
                    ErrorCode::TrustExpired,
                    "confirm: pinned trust bundle has expired",
                ));
            }
            let verified =
                jws::verify_es256(token, CONFIRM_TYP, |kid| guard.online_keys.get(kid).copied())?;
            (
                guard.bundle.issuer.clone(),
                guard.bundle.tenant_id.clone(),
                verified,
            )
        };

        let j = &verified.claims;
        const KNOWN: &[&str] = &[
            "iss",
            "tid",
            "aud",
            "res",
            "jti",
            "req_id",
            "sub",
            "device_id",
            "tool",
            "args_sha256",
            "policy_fp",
            "iat",
            "exp",
        ];
        for k in j.keys() {
            if !KNOWN.contains(&k.as_str()) && is_security_relevant_unknown_field(k) {
                return Err(LinkError::new(
                    ErrorCode::ApprovalInvalid,
                    format!("confirm: unsupported security-relevant claim {k}"),
                ));
            }
        }
        let get_s = |k: &str| j.get(k).and_then(JsonValue::as_str).unwrap_or("").to_owned();

        let iat = read_checked_i64(j, "iat").ok_or_else(|| {
            LinkError::new(ErrorCode::ApprovalInvalid, "confirm: invalid iat/exp claim")
        })?;
        let exp = read_checked_i64(j, "exp").ok_or_else(|| {
            LinkError::new(ErrorCode::ApprovalInvalid, "confirm: invalid iat/exp claim")
        })?;

        let c = ConfirmClaims {
            iss: get_s("iss"),
            tid: get_s("tid"),
            aud: get_s("aud"),
            res: get_s("res"),
            jti: get_s("jti"),
            req_id: get_s("req_id"),
            sub: get_s("sub"),
            device_id: get_s("device_id"),
            tool: get_s("tool"),
            args_sha256: get_s("args_sha256"),
            policy_fp: get_s("policy_fp"),
            iat,
            exp,
        };

        if c.iss != expected_issuer || c.tid != expected_tenant {
            return Err(LinkError::new(
                ErrorCode::ApprovalInvalid,
                "confirm: issuer or tenant mismatch",
            ));
        }
        let expected_aud =
            make_assertion_audience(&ctx.expected_node_id, ctx.expected_enrollment_gen);
        if c.aud != expected_aud {
            return Err(LinkError::new(
                ErrorCode::ApprovalWrongAudience,
                "confirm: audience mismatch",
            ));
        }
        if !is_valid_workspace_id(&c.res) || !ct_equals_str(&c.res, &ctx.expected_res) {
            return Err(LinkError::new(
                ErrorCode::ApprovalWrongAudience,
                "confirm: workspace res mismatch",
            ));
        }
        if c.jti.is_empty() || c.req_id.is_empty() || c.sub.is_empty() || c.device_id.is_empty() {
            return Err(LinkError::new(
                ErrorCode::ApprovalInvalid,
                "confirm: missing identity or nonce claim",
            ));
        }
        if !ct_equals_str(&c.sub, &ctx.expected_sub) {
            return Err(LinkError::new(
                ErrorCode::ApprovalInvalid,
                "confirm: sub mismatch",
            ));
        }
        if !ct_equals_str(&c.device_id, &ctx.expected_device_id) {
            return Err(LinkError::new(
                ErrorCode::ApprovalInvalid,
                "confirm: device_id mismatch",
            ));
        }
        if !ctx.expected_req_id.is_empty() && !ct_equals_str(&c.req_id, &ctx.expected_req_id) {
            return Err(LinkError::new(
                ErrorCode::ApprovalInvalid,
                "confirm: req_id mismatch",
            ));
        }
        if !ctx.tool_grammar.is_valid(&c.tool) || c.tool != ctx.expected_tool {
            return Err(LinkError::new(
                ErrorCode::ApprovalWrongTool,
                "confirm: tool mismatch",
            ));
        }
        if !ct_equals_str(&c.policy_fp, &ctx.expected_policy_fp) {
            return Err(LinkError::new(
                ErrorCode::ApprovalPolicyMismatch,
                "confirm: policy_fp mismatch",
            ));
        }
        if !ct_equals_str(&c.args_sha256, &ctx.expected_args_sha256) {
            return Err(LinkError::new(
                ErrorCode::ApprovalArgsMismatch,
                "confirm: args_sha256 mismatch",
            ));
        }
        if c.iat <= 0 || c.exp <= c.iat || (c.exp - c.iat) > MAX_CONFIRM_LIFETIME_SEC {
            return Err(LinkError::new(
                ErrorCode::ApprovalBadLifetime,
                "confirm: lifetime exceeds 5m maximum",
            ));
        }

        let offset = c.iat - now;
        if c.iat > now + CONFIRM_FUTURE_LEEWAY_SEC {
            return Err(LinkError::clock_skew(
                offset,
                format!(
                    "confirm: {}",
                    format_clock_skew_guidance(offset, CONFIRM_FUTURE_LEEWAY_SEC)
                ),
            ));
        }
        if c.exp <= now - CONFIRM_EXPIRY_LEEWAY_SEC {
            let late_s = now - c.exp;
            return Err(LinkError::expired(
                late_s,
                offset,
                format!(
                    "confirm: expired {late_s}s ago. {}",
                    format_clock_skew_guidance(offset, CONFIRM_EXPIRY_LEEWAY_SEC)
                ),
            ));
        }
        Ok(c)
    }
}
