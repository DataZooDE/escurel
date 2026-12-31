use async_trait::async_trait;
use datazoo_link_core::{
    b64url_decode, ct_equals_str, find_online_key, jws, parse_strict_json, read_checked_i64,
    ErrorCode, Frame, JsonValue, LinkError, Result, TrustBundle,
};
use tokio::sync::oneshot;

use crate::enrollment::CloudEnrollment;

pub const MAX_CONTROL_JWT_LIFETIME_SEC: i64 = 900;
pub const CONTROL_FUTURE_LEEWAY_SEC: i64 = 30;
pub const CONTROL_EXPIRY_LEEWAY_SEC: i64 = 15;

#[derive(Debug, Clone)]
pub struct ControlClaims {
    pub typ: String,
    pub iss: String,
    pub tid: String,
    pub outpost_id: String,
    pub enrollment_gen: u64,
    pub jti: String,
    pub iat: i64,
    pub exp: i64,
    pub claims: JsonValue,
}

/// Peeks the unverified `typ` header field of a compact JWS using strict JSON parsing.
pub fn peek_jws_typ(compact_jws: &str) -> Option<String> {
    let mut parts = compact_jws.split('.');
    let hdr_b64 = parts.next()?;
    let _payload = parts.next()?;
    let _sig = parts.next()?;
    if parts.next().is_some() || hdr_b64.is_empty() {
        return None;
    }
    let hdr_bytes = b64url_decode(hdr_b64).ok()?;
    let JsonValue::Object(obj) = parse_strict_json(&hdr_bytes).ok()? else {
        return None;
    };
    obj.get("typ")
        .and_then(JsonValue::as_str)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
}

/// Returns true if `typ` is reserved for built-in protocol tokens and MUST NOT be dispatched
/// to `NodeControlHandler`.
pub fn is_reserved_control_typ(typ: &str) -> bool {
    matches!(
        typ,
        "" | "datazoo-link+jwt"
            | "datazoo-link-trust+jwt"
            | "datazoo-link-enroll+jwt"
            | "datazoo-link-approval+jwt"
            | "datazoo-link-confirm+jwt"
    )
}

fn read_nonempty_str(
    obj: &std::collections::BTreeMap<String, JsonValue>,
    key: &str,
    code: ErrorCode,
) -> Result<String> {
    match obj.get(key).and_then(JsonValue::as_str) {
        Some(s) if !s.is_empty() => Ok(s.to_owned()),
        _ => Err(LinkError::new(
            code,
            format!("control: missing/invalid field {key}"),
        )),
    }
}

/// Cryptographically verifies a gateway-signed control JWS against online keys in `bundle`.
#[allow(clippy::too_many_arguments)]
pub fn verify_signed_control_jws(
    compact_jws: &str,
    bundle: &TrustBundle,
    expected_issuer: &str,
    expected_tenant_id: &str,
    expected_outpost_id: &str,
    expected_enrollment_gen: u64,
    now_s: i64,
) -> Result<ControlClaims> {
    let typ = peek_jws_typ(compact_jws).ok_or_else(|| {
        LinkError::new(
            ErrorCode::JwsMalformed,
            "control: missing or malformed JWS typ header",
        )
    })?;
    if is_reserved_control_typ(&typ) {
        return Err(LinkError::new(
            ErrorCode::JwsBadTyp,
            "control: reserved token typ rejected",
        ));
    }

    let verified = jws::verify_es256(compact_jws, &typ, |kid| find_online_key(bundle, kid))?;
    let c = &verified.claims;

    let iss = read_nonempty_str(c, "iss", ErrorCode::AuthWrongIssuer)?;
    if !ct_equals_str(&iss, expected_issuer) {
        return Err(LinkError::new(
            ErrorCode::AuthWrongIssuer,
            "control: issuer mismatch",
        ));
    }
    let tid = read_nonempty_str(c, "tid", ErrorCode::AuthWrongTenant)?;
    if !ct_equals_str(&tid, expected_tenant_id) {
        return Err(LinkError::new(
            ErrorCode::AuthWrongTenant,
            "control: tenant mismatch",
        ));
    }
    let outpost_id = read_nonempty_str(c, "outpost_id", ErrorCode::AuthWrongAudience)?;
    if !ct_equals_str(&outpost_id, expected_outpost_id) {
        return Err(LinkError::new(
            ErrorCode::AuthWrongAudience,
            "control: outpost_id mismatch",
        ));
    }
    let enrollment_gen = c
        .get("enrollment_gen")
        .and_then(JsonValue::as_u64_exact)
        .filter(|&g| g > 0)
        .ok_or_else(|| {
            LinkError::new(
                ErrorCode::AuthWrongAudience,
                "control: invalid enrollment_gen",
            )
        })?;
    if expected_enrollment_gen == 0 || enrollment_gen != expected_enrollment_gen {
        return Err(LinkError::new(
            ErrorCode::AuthWrongAudience,
            "control: enrollment_gen mismatch",
        ));
    }
    let jti = read_nonempty_str(c, "jti", ErrorCode::AuthMissingJti)?;
    let iat = read_checked_i64(c, "iat").ok_or_else(|| {
        LinkError::new(ErrorCode::AuthBadLifetime, "control: missing/invalid iat")
    })?;
    let exp = read_checked_i64(c, "exp").ok_or_else(|| {
        LinkError::new(ErrorCode::AuthBadLifetime, "control: missing/invalid exp")
    })?;
    if iat <= 0 || exp <= iat || (exp - iat) > MAX_CONTROL_JWT_LIFETIME_SEC {
        return Err(LinkError::new(
            ErrorCode::AuthBadLifetime,
            "control: invalid token lifetime",
        ));
    }
    if iat > now_s + CONTROL_FUTURE_LEEWAY_SEC {
        return Err(LinkError::new(
            ErrorCode::AuthClockSkew,
            "control: token iat is in the future",
        ));
    }
    if exp <= now_s - CONTROL_EXPIRY_LEEWAY_SEC {
        return Err(LinkError::new(
            ErrorCode::AuthExpired,
            "control: token has expired",
        ));
    }

    Ok(ControlClaims {
        typ,
        iss,
        tid,
        outpost_id,
        enrollment_gen,
        jti,
        iat,
        exp,
        claims: JsonValue::Object(c.clone()),
    })
}

/// Optional handler for verified, replay-protected gateway-signed control JWS frames
/// with `typ` outside `datazoo-link-approval+jwt` / `datazoo-link-confirm+jwt`.
#[async_trait]
pub trait NodeControlHandler: Send + Sync {
    async fn handle_control(
        &self,
        enrollment: &CloudEnrollment,
        verified_claims: &ControlClaims,
        control_frame: &Frame,
    ) -> Frame;
}

/// Result of a node-initiated (OP-opened) even-numbered outbound stream.
#[derive(Debug, Clone, Default)]
pub struct OutboundStreamResult {
    pub ok: bool,
    pub stream_id: u64,
    pub http_status: u16,
    pub error_code: String,
    pub meta: Option<serde_json::Value>,
    pub body: Vec<u8>,
}

pub(crate) struct OpStreamRequest {
    pub channel: String,
    pub meta: Option<serde_json::Value>,
    pub chunks: Vec<Vec<u8>>,
    pub timeout_ms: u64,
    pub reply_tx: oneshot::Sender<OutboundStreamResult>,
}
