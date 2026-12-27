use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

use p256::ecdsa::VerifyingKey;

use crate::assertion::make_assertion_audience;
use crate::clock::{Clock, SystemClock};
use crate::crypto::CoreSigner;
use crate::encoding::ct_equals_str;
use crate::errors::{format_clock_skew_guidance, ErrorCode, LinkError, Result};
use crate::jws;
use crate::strict_json::{is_security_relevant_unknown_field, read_checked_i64, JsonValue};
use crate::trust_bundle::{build_online_key_cache, validate_pinned_trust_bundle, TrustBundle};

pub const APPROVAL_V2_TYP: &str = "datazoo-link-approval+jwt";
pub const MAX_APPROVAL_LIFETIME_SEC: i64 = 900;
pub const DEFAULT_APPROVAL_LIFETIME_SEC: i64 = 300;
pub const APPROVAL_FUTURE_LEEWAY_SEC: i64 = 30;
pub const APPROVAL_EXPIRY_LEEWAY_SEC: i64 = 15;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalV2Claims {
    pub iss: String,
    pub tid: String,
    pub aud: String,
    pub jti: String,
    pub req_id: String,
    pub req_sub: String,
    pub app_sub: String,
    pub sid: String,
    pub client: String,
    pub tool: String,
    pub routes: Vec<String>,
    pub args_sha256: String,
    pub policy_fp: String,
    pub max_rows: i64,
    pub iat: i64,
    pub exp: i64,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ApprovalV2VerifyContext {
    pub expected_outpost_id: String,
    pub expected_enrollment_gen: u64,
    pub expected_req_sub: String,
    pub expected_req_id: String,
    pub expected_sid: String,
    pub expected_client: String,
    pub expected_tool: String,
    pub expected_args_sha256: String,
    pub expected_policy_fp: String,
}

pub fn sign_approval_v2(signer: &dyn CoreSigner, c: &ApprovalV2Claims) -> Result<String> {
    if c.iss.is_empty()
        || c.tid.is_empty()
        || c.aud.is_empty()
        || c.jti.is_empty()
        || c.req_id.is_empty()
        || c.req_sub.is_empty()
        || c.app_sub.is_empty()
        || c.sid.is_empty()
        || c.client.is_empty()
        || c.tool.is_empty()
        || c.args_sha256.is_empty()
        || c.policy_fp.is_empty()
    {
        return Err(LinkError::new(
            ErrorCode::ApprovalInvalid,
            "approval: missing required claim",
        ));
    }
    if c.max_rows < 0 {
        return Err(LinkError::new(
            ErrorCode::ApprovalInvalid,
            "approval: max_rows must be non-negative",
        ));
    }
    if c.app_sub == c.req_sub {
        return Err(LinkError::new(
            ErrorCode::ApprovalSelfApproved,
            "GW-R003: approver must differ from requester (four-eyes required)",
        ));
    }
    if c.iat <= 0 || c.exp <= c.iat || (c.exp - c.iat) > MAX_APPROVAL_LIFETIME_SEC {
        return Err(LinkError::new(
            ErrorCode::ApprovalBadLifetime,
            "approval: lifetime must be in (0, 900] seconds",
        ));
    }
    let payload = serde_json::json!({
        "iss": c.iss,
        "tid": c.tid,
        "aud": c.aud,
        "jti": c.jti,
        "req_id": c.req_id,
        "req_sub": c.req_sub,
        "app_sub": c.app_sub,
        "sid": c.sid,
        "client": c.client,
        "tool": c.tool,
        "routes": c.routes,
        "args_sha256": c.args_sha256,
        "policy_fp": c.policy_fp,
        "max_rows": c.max_rows,
        "iat": c.iat,
        "exp": c.exp,
    });
    jws::encode_es256(APPROVAL_V2_TYP, signer.kid(), &payload, |msg| {
        signer.sign_es256(msg)
    })
}

struct VerifierState {
    bundle: TrustBundle,
    online_keys: BTreeMap<String, VerifyingKey>,
}

pub struct ApprovalV2Verifier {
    state: RwLock<VerifierState>,
    clock: Arc<dyn Clock>,
}

impl std::fmt::Debug for ApprovalV2Verifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ApprovalV2Verifier").finish_non_exhaustive()
    }
}

impl ApprovalV2Verifier {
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
            .map_err(|_| LinkError::new(ErrorCode::InternalError, "approval verifier poisoned"))?;
        let next = validate_pinned_trust_bundle(&pinned_bundle, Some(&guard.bundle))?;
        let online_keys = build_online_key_cache(&next)?;
        guard.bundle = next;
        guard.online_keys = online_keys;
        Ok(())
    }

    pub fn verify(&self, token: &str, ctx: &ApprovalV2VerifyContext) -> Result<ApprovalV2Claims> {
        if ctx.expected_outpost_id.is_empty()
            || ctx.expected_enrollment_gen == 0
            || ctx.expected_req_sub.is_empty()
            || ctx.expected_sid.is_empty()
            || ctx.expected_client.is_empty()
            || ctx.expected_tool.is_empty()
            || ctx.expected_args_sha256.is_empty()
            || ctx.expected_policy_fp.is_empty()
        {
            return Err(LinkError::new(
                ErrorCode::InvalidArgument,
                "approval: incomplete verification context",
            ));
        }

        let now = self.clock.now_s();
        let (expected_issuer, expected_tenant, verified) = {
            let guard = self.state.read().map_err(|_| {
                LinkError::new(ErrorCode::InternalError, "approval verifier poisoned")
            })?;
            if guard.bundle.not_after <= 0 || now >= guard.bundle.not_after {
                return Err(LinkError::new(
                    ErrorCode::TrustExpired,
                    "approval: pinned trust bundle has expired",
                ));
            }
            let verified =
                jws::verify_es256(token, APPROVAL_V2_TYP, |kid| guard.online_keys.get(kid).copied())?;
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
            "jti",
            "req_id",
            "req_sub",
            "app_sub",
            "sid",
            "client",
            "tool",
            "routes",
            "args_sha256",
            "policy_fp",
            "max_rows",
            "iat",
            "exp",
        ];
        for k in j.keys() {
            if !KNOWN.contains(&k.as_str()) && is_security_relevant_unknown_field(k) {
                return Err(LinkError::new(
                    ErrorCode::ApprovalInvalid,
                    format!("approval: unsupported security-relevant claim {k}"),
                ));
            }
        }
        let get_s = |k: &str| j.get(k).and_then(JsonValue::as_str).unwrap_or("").to_owned();

        let max_rows = read_checked_i64(j, "max_rows").ok_or_else(|| {
            LinkError::new(ErrorCode::ApprovalInvalid, "approval: invalid numeric claim")
        })?;
        let iat = read_checked_i64(j, "iat").ok_or_else(|| {
            LinkError::new(ErrorCode::ApprovalInvalid, "approval: invalid numeric claim")
        })?;
        let exp = read_checked_i64(j, "exp").ok_or_else(|| {
            LinkError::new(ErrorCode::ApprovalInvalid, "approval: invalid numeric claim")
        })?;
        if max_rows < 0 {
            return Err(LinkError::new(
                ErrorCode::ApprovalInvalid,
                "approval: max_rows must be non-negative",
            ));
        }

        let mut routes = Vec::new();
        if let Some(rv) = j.get("routes") {
            let arr = rv.as_array().ok_or_else(|| {
                LinkError::new(ErrorCode::ApprovalInvalid, "approval: routes must be an array")
            })?;
            for r in arr {
                let s = r.as_str().ok_or_else(|| {
                    LinkError::new(
                        ErrorCode::ApprovalInvalid,
                        "approval: route entries must be strings",
                    )
                })?;
                routes.push(s.to_owned());
            }
        }

        let c = ApprovalV2Claims {
            iss: get_s("iss"),
            tid: get_s("tid"),
            aud: get_s("aud"),
            jti: get_s("jti"),
            req_id: get_s("req_id"),
            req_sub: get_s("req_sub"),
            app_sub: get_s("app_sub"),
            sid: get_s("sid"),
            client: get_s("client"),
            tool: get_s("tool"),
            routes,
            args_sha256: get_s("args_sha256"),
            policy_fp: get_s("policy_fp"),
            max_rows,
            iat,
            exp,
        };

        if c.iss != expected_issuer || c.tid != expected_tenant {
            return Err(LinkError::new(
                ErrorCode::ApprovalInvalid,
                "approval: issuer or tenant mismatch",
            ));
        }
        let expected_aud =
            make_assertion_audience(&ctx.expected_outpost_id, ctx.expected_enrollment_gen);
        if c.aud != expected_aud {
            return Err(LinkError::new(
                ErrorCode::ApprovalWrongAudience,
                "approval: audience mismatch",
            ));
        }
        if c.jti.is_empty() || c.req_id.is_empty() || c.req_sub.is_empty() || c.app_sub.is_empty() {
            return Err(LinkError::new(
                ErrorCode::ApprovalInvalid,
                "approval: missing identity or nonce claim",
            ));
        }
        if c.app_sub == c.req_sub {
            return Err(LinkError::new(
                ErrorCode::ApprovalSelfApproved,
                "GW-R003: approver must differ from requester",
            ));
        }
        if !ct_equals_str(&c.req_sub, &ctx.expected_req_sub) {
            return Err(LinkError::new(
                ErrorCode::ApprovalInvalid,
                "approval: req_sub does not match caller",
            ));
        }
        if !ctx.expected_req_id.is_empty() && !ct_equals_str(&c.req_id, &ctx.expected_req_id) {
            return Err(LinkError::new(
                ErrorCode::ApprovalInvalid,
                "approval: req_id mismatch",
            ));
        }
        if c.sid != ctx.expected_sid || c.client != ctx.expected_client {
            return Err(LinkError::new(
                ErrorCode::ApprovalWrongSite,
                "approval: site/client mismatch",
            ));
        }
        if c.tool != ctx.expected_tool {
            return Err(LinkError::new(
                ErrorCode::ApprovalWrongTool,
                "approval: tool mismatch",
            ));
        }
        if !ct_equals_str(&c.policy_fp, &ctx.expected_policy_fp) {
            return Err(LinkError::new(
                ErrorCode::ApprovalPolicyMismatch,
                "approval: policy_fp mismatch",
            ));
        }
        if !ct_equals_str(&c.args_sha256, &ctx.expected_args_sha256) {
            return Err(LinkError::new(
                ErrorCode::ApprovalArgsMismatch,
                "approval: args_sha256 mismatch",
            ));
        }
        if c.iat <= 0 || c.exp <= c.iat || (c.exp - c.iat) > MAX_APPROVAL_LIFETIME_SEC {
            return Err(LinkError::new(
                ErrorCode::ApprovalBadLifetime,
                "approval: lifetime exceeds 15m maximum",
            ));
        }
        if c.iat > now + APPROVAL_FUTURE_LEEWAY_SEC {
            return Err(LinkError::new(
                ErrorCode::ApprovalInvalid,
                format!(
                    "approval: {}",
                    format_clock_skew_guidance(c.iat - now, APPROVAL_FUTURE_LEEWAY_SEC)
                ),
            ));
        }
        if c.exp <= now - APPROVAL_EXPIRY_LEEWAY_SEC {
            return Err(LinkError::new(
                ErrorCode::ApprovalExpired,
                "approval: expired. Check your system clock (NTP sync) or request a new approval.",
            ));
        }
        Ok(c)
    }
}
