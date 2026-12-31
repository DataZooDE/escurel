use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, RwLock};

use p256::ecdsa::VerifyingKey;

use crate::clock::{Clock, SystemClock};
use crate::crypto::{sha256_hex, CoreSigner};
use crate::encoding::ct_equals_str;
use crate::errors::{format_clock_skew_guidance, ErrorCode, LinkError, Result};
use crate::jcs::jcs_sha256_hex;
use crate::jws;
use crate::strict_json::{
    is_security_relevant_unknown_field, json_value_within_depth, read_checked_i64, JsonValue,
    MAX_JSON_NESTING_DEPTH,
};
use crate::trust_bundle::{build_online_key_cache, validate_pinned_trust_bundle, TrustBundle};

pub const ASSERTION_TYP: &str = "datazoo-link+jwt";
pub const MAX_ASSERTION_LIFETIME_SEC: i64 = 60;
pub const ASSERTION_FUTURE_LEEWAY_SEC: i64 = 30;
pub const ASSERTION_EXPIRY_LEEWAY_SEC: i64 = 15;
pub const ASSERTION_SEEN_KEEP_SEC: i64 = 120;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssertionClaims {
    pub iss: String,
    pub tid: String,
    pub aud: String,
    pub sub: String,
    pub idp_iss: String,
    pub idp_sub: String,
    pub client_id: String,
    pub platform: String,
    pub jti: String,
    pub req: String,
    pub channel: String,
    pub args_sha256: String,
    pub iat: i64,
    pub exp: i64,
    pub res: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssertionVerifyContext {
    pub expected_outpost_id: String,
    pub expected_enrollment_gen: u64,
    pub expected_request_id: String,
    pub expected_channel: String,
    pub expected_args_sha256: String,
    pub expected_res: String,
}

/// Shared strict validator for workspace/resource (`res`) claims across assertions & confirmations.
/// Rejects empty, >128 bytes, whitespace/control chars, wildcards (`*`, `?`), `/`, `\`, `#`, and `..`.
pub fn is_valid_workspace_id(res: &str) -> bool {
    if res.is_empty() || res.len() > 128 || res.contains("..") {
        return false;
    }
    res.bytes().all(|ch| {
        (0x21..=0x7E).contains(&ch)
            && !matches!(ch, b'*' | b'?' | b'\\' | b'/' | b'#')
    })
}

pub fn make_assertion_audience(outpost_id: &str, enrollment_gen: u64) -> String {
    format!("{outpost_id}:{enrollment_gen}")
}

pub fn compute_mcp_args_sha256(
    method: &str,
    name_or_uri: &str,
    params: &JsonValue,
) -> Result<String> {
    if !json_value_within_depth(params, MAX_JSON_NESTING_DEPTH.saturating_sub(1)) {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "JCS: params exceeds maximum nesting depth",
        ));
    }
    let mut obj = BTreeMap::new();
    obj.insert("method".to_owned(), JsonValue::String(method.to_owned()));
    obj.insert(
        "name_or_uri".to_owned(),
        JsonValue::String(name_or_uri.to_owned()),
    );
    let params_val = if matches!(params, JsonValue::Null) {
        JsonValue::Object(BTreeMap::new())
    } else {
        params.clone()
    };
    obj.insert("params".to_owned(), params_val);
    jcs_sha256_hex(&JsonValue::Object(obj))
}

pub fn compute_quack_args_sha256(op_type: &str, connection_id_or_digest: &str) -> Result<String> {
    let mut obj = BTreeMap::new();
    obj.insert("op_type".to_owned(), JsonValue::String(op_type.to_owned()));
    obj.insert(
        "target".to_owned(),
        JsonValue::String(connection_id_or_digest.to_owned()),
    );
    jcs_sha256_hex(&JsonValue::Object(obj))
}

/// Lower-case hex SHA-256 of `JCS({"body_sha256": sha256_hex(raw_body), "channel": channel})`.
/// Returns `ErrorCode::InvalidArgument` if `channel` fails `is_valid_channel_name`.
pub fn compute_opaque_body_args_sha256(channel: &str, raw_body: &[u8]) -> Result<String> {
    if !is_valid_channel_name(channel) {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "assertion: invalid channel name",
        ));
    }
    let mut obj = BTreeMap::new();
    obj.insert(
        "body_sha256".to_owned(),
        JsonValue::String(sha256_hex(raw_body)),
    );
    obj.insert("channel".to_owned(), JsonValue::String(channel.to_owned()));
    jcs_sha256_hex(&JsonValue::Object(obj))
}

/// Validates a channel identifier (1..=32 ASCII lower-case letters, digits, `_`, `-`).
pub fn is_valid_channel_name(ch: &str) -> bool {
    !ch.is_empty()
        && ch.len() <= 32
        && ch
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_' || b == b'-')
}

/// Default allowed channels when no custom allowlist is supplied (`["mcp", "quack"]`).
pub fn default_allowed_channels() -> Vec<String> {
    vec!["mcp".to_owned(), "quack".to_owned()]
}

fn build_channel_allowlist(configured: &[String]) -> Result<BTreeSet<String>> {
    if configured.is_empty() {
        return Ok(["mcp", "quack"].into_iter().map(str::to_owned).collect());
    }
    let mut out = BTreeSet::new();
    for ch in configured {
        if !is_valid_channel_name(ch) {
            return Err(LinkError::new(
                ErrorCode::InvalidArgument,
                "assertion: invalid channel name in allowlist",
            ));
        }
        out.insert(ch.clone());
    }
    Ok(out)
}

pub fn sign_assertion(signer: &dyn CoreSigner, c: &AssertionClaims) -> Result<String> {
    sign_assertion_with_channels(signer, c, &[])
}

pub fn sign_assertion_with_channels(
    signer: &dyn CoreSigner,
    c: &AssertionClaims,
    allowed_channels: &[String],
) -> Result<String> {
    if c.iss.is_empty()
        || c.tid.is_empty()
        || c.aud.is_empty()
        || c.sub.is_empty()
        || c.jti.is_empty()
        || c.req.is_empty()
        || c.args_sha256.is_empty()
    {
        return Err(LinkError::new(
            ErrorCode::AuthInvalid,
            "assertion: missing required claim",
        ));
    }
    let channels = build_channel_allowlist(allowed_channels)?;
    if !channels.contains(&c.channel) {
        return Err(LinkError::new(
            ErrorCode::AuthChannelMismatch,
            "assertion: invalid channel",
        ));
    }
    if c.iat <= 0 || c.exp <= c.iat || (c.exp - c.iat) > MAX_ASSERTION_LIFETIME_SEC {
        return Err(LinkError::new(
            ErrorCode::AuthBadLifetime,
            "assertion: lifetime must be in (0, 60] seconds",
        ));
    }
    if !c.res.is_empty() && !is_valid_workspace_id(&c.res) {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "assertion: invalid workspace res claim",
        ));
    }
    let mut payload = serde_json::json!({
        "iss": c.iss,
        "tid": c.tid,
        "aud": c.aud,
        "sub": c.sub,
        "client_id": c.client_id,
        "platform": c.platform,
        "jti": c.jti,
        "req": c.req,
        "channel": c.channel,
        "args_sha256": c.args_sha256,
        "iat": c.iat,
        "exp": c.exp,
    });
    if let Some(obj) = payload.as_object_mut() {
        if !c.res.is_empty() {
            obj.insert("res".to_owned(), serde_json::Value::String(c.res.clone()));
        }
        if !c.idp_iss.is_empty() {
            obj.insert(
                "idp_iss".to_owned(),
                serde_json::Value::String(c.idp_iss.clone()),
            );
        }
        if !c.idp_sub.is_empty() {
            obj.insert(
                "idp_sub".to_owned(),
                serde_json::Value::String(c.idp_sub.clone()),
            );
        }
    }
    jws::encode_es256(ASSERTION_TYP, signer.kid(), &payload, |msg| {
        signer.sign_es256(msg)
    })
}

struct VerifierState {
    bundle: TrustBundle,
    online_keys: BTreeMap<String, VerifyingKey>,
}

/// Thread-safe cryptographic + policy verifier for `datazoo-link+jwt` call assertions.
/// Replay (`jti`) checking is enforced by `ReplayLedger` in `datazoo-link-node`.
pub struct AssertionVerifier {
    state: RwLock<VerifierState>,
    clock: Arc<dyn Clock>,
    allowed_channels: BTreeSet<String>,
}

impl std::fmt::Debug for AssertionVerifier {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("AssertionVerifier").finish_non_exhaustive()
    }
}

impl AssertionVerifier {
    pub fn new(pinned_bundle: TrustBundle, clock: Option<Arc<dyn Clock>>) -> Result<Self> {
        Self::with_allowed_channels(pinned_bundle, clock, &[])
    }

    pub fn with_allowed_channels(
        pinned_bundle: TrustBundle,
        clock: Option<Arc<dyn Clock>>,
        allowed_channels: &[String],
    ) -> Result<Self> {
        let allowed = build_channel_allowlist(allowed_channels)?;
        let bundle = validate_pinned_trust_bundle(&pinned_bundle, None)?;
        let online_keys = build_online_key_cache(&bundle)?;
        Ok(Self {
            state: RwLock::new(VerifierState {
                bundle,
                online_keys,
            }),
            clock: clock.unwrap_or_else(|| Arc::new(SystemClock)),
            allowed_channels: allowed,
        })
    }

    pub fn allowed_channels(&self) -> &BTreeSet<String> {
        &self.allowed_channels
    }

    pub fn update_bundle(&self, pinned_bundle: TrustBundle) -> Result<()> {
        let mut guard = self
            .state
            .write()
            .map_err(|_| LinkError::new(ErrorCode::InternalError, "assertion verifier poisoned"))?;
        let next = validate_pinned_trust_bundle(&pinned_bundle, Some(&guard.bundle))?;
        let online_keys = build_online_key_cache(&next)?;
        guard.bundle = next;
        guard.online_keys = online_keys;
        Ok(())
    }

    pub fn current_bundle_version(&self) -> Result<u64> {
        let guard = self
            .state
            .read()
            .map_err(|_| LinkError::new(ErrorCode::InternalError, "assertion verifier poisoned"))?;
        Ok(guard.bundle.bundle_version)
    }

    pub fn verify(&self, token: &str, ctx: &AssertionVerifyContext) -> Result<AssertionClaims> {
        if ctx.expected_outpost_id.is_empty()
            || ctx.expected_enrollment_gen == 0
            || ctx.expected_request_id.is_empty()
            || ctx.expected_args_sha256.is_empty()
            || !self.allowed_channels.contains(&ctx.expected_channel)
        {
            return Err(LinkError::new(
                ErrorCode::InvalidArgument,
                "assertion: incomplete verification context",
            ));
        }

        let now = self.clock.now_s();
        let (expected_issuer, expected_tenant, verified) = {
            let guard = self.state.read().map_err(|_| {
                LinkError::new(ErrorCode::InternalError, "assertion verifier poisoned")
            })?;
            if guard.bundle.not_after <= 0 || now >= guard.bundle.not_after {
                return Err(LinkError::new(
                    ErrorCode::TrustExpired,
                    "assertion: pinned trust bundle has expired",
                ));
            }
            let verified =
                jws::verify_es256(token, ASSERTION_TYP, |kid| guard.online_keys.get(kid).copied())?;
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
            "sub",
            "idp_iss",
            "idp_sub",
            "client_id",
            "platform",
            "jti",
            "req",
            "channel",
            "args_sha256",
            "iat",
            "exp",
        ];
        for k in j.keys() {
            if !KNOWN.contains(&k.as_str()) && is_security_relevant_unknown_field(k) {
                return Err(LinkError::new(
                    ErrorCode::AuthInvalid,
                    format!("assertion: unsupported security-relevant claim {k}"),
                ));
            }
        }
        let get_s = |k: &str| j.get(k).and_then(JsonValue::as_str).unwrap_or("").to_owned();

        let iat = read_checked_i64(j, "iat").ok_or_else(|| {
            LinkError::new(ErrorCode::AuthInvalid, "assertion: invalid iat/exp claim")
        })?;
        let exp = read_checked_i64(j, "exp").ok_or_else(|| {
            LinkError::new(ErrorCode::AuthInvalid, "assertion: invalid iat/exp claim")
        })?;

        let c = AssertionClaims {
            iss: get_s("iss"),
            tid: get_s("tid"),
            aud: get_s("aud"),
            res: get_s("res"),
            sub: get_s("sub"),
            idp_iss: get_s("idp_iss"),
            idp_sub: get_s("idp_sub"),
            client_id: get_s("client_id"),
            platform: get_s("platform"),
            jti: get_s("jti"),
            req: get_s("req"),
            channel: get_s("channel"),
            args_sha256: get_s("args_sha256"),
            iat,
            exp,
        };

        if c.iss != expected_issuer {
            return Err(LinkError::new(
                ErrorCode::AuthWrongIssuer,
                "assertion: issuer mismatch",
            ));
        }
        if c.tid != expected_tenant {
            return Err(LinkError::new(
                ErrorCode::AuthWrongTenant,
                "assertion: tenant mismatch",
            ));
        }
        let expected_aud =
            make_assertion_audience(&ctx.expected_outpost_id, ctx.expected_enrollment_gen);
        if c.aud != expected_aud {
            return Err(LinkError::new(
                ErrorCode::AuthWrongAudience,
                "assertion: audience mismatch",
            ));
        }
        if let Some(res_val) = j.get("res") {
            match res_val.as_str() {
                Some(s) if is_valid_workspace_id(s) => {}
                _ => {
                    return Err(LinkError::new(
                        ErrorCode::AuthInvalid,
                        "assertion: invalid workspace res claim",
                    ));
                }
            }
        }
        if ctx.expected_res.is_empty() {
            if !c.res.is_empty() {
                return Err(LinkError::new(
                    ErrorCode::AuthWrongAudience,
                    "assertion: unexpected workspace res claim on non-workspace-bound verifier",
                ));
            }
        } else if !ct_equals_str(&c.res, &ctx.expected_res) {
            return Err(LinkError::new(
                ErrorCode::AuthWrongAudience,
                "assertion: workspace res mismatch",
            ));
        }
        if c.sub.is_empty() {
            return Err(LinkError::new(
                ErrorCode::AuthMissingSub,
                "assertion: missing subject",
            ));
        }
        if c.jti.is_empty() {
            return Err(LinkError::new(
                ErrorCode::AuthMissingJti,
                "assertion: missing jti",
            ));
        }
        if c.req != ctx.expected_request_id {
            return Err(LinkError::new(
                ErrorCode::AuthInvalid,
                "assertion: request id mismatch",
            ));
        }
        if c.channel != ctx.expected_channel {
            return Err(LinkError::new(
                ErrorCode::AuthChannelMismatch,
                "assertion: channel mismatch",
            ));
        }
        if c.iat <= 0 || c.exp <= c.iat || (c.exp - c.iat) > MAX_ASSERTION_LIFETIME_SEC {
            return Err(LinkError::new(
                ErrorCode::AuthBadLifetime,
                "assertion: lifetime exceeds 60s maximum",
            ));
        }

        let offset = c.iat - now;
        if c.iat > now + ASSERTION_FUTURE_LEEWAY_SEC {
            return Err(LinkError::clock_skew(
                offset,
                format!(
                    "assertion: {}",
                    format_clock_skew_guidance(offset, ASSERTION_FUTURE_LEEWAY_SEC)
                ),
            ));
        }
        if c.exp <= now - ASSERTION_EXPIRY_LEEWAY_SEC {
            let late_s = now - c.exp;
            return Err(LinkError::expired(
                late_s,
                offset,
                format!(
                    "assertion: expired {late_s}s ago. {}",
                    format_clock_skew_guidance(offset, ASSERTION_EXPIRY_LEEWAY_SEC)
                ),
            ));
        }
        if !ct_equals_str(&c.args_sha256, &ctx.expected_args_sha256) {
            return Err(LinkError::new(
                ErrorCode::AuthArgsMismatch,
                "assertion: args_sha256 mismatch",
            ));
        }
        Ok(c)
    }
}
