use std::collections::BTreeMap;

use p256::ecdsa::VerifyingKey;

use crate::crypto::es256_verify;
use crate::encoding::{b64url_decode, b64url_encode};
use crate::errors::{ErrorCode, LinkError, Result};
use crate::strict_json::{is_security_relevant_unknown_field, parse_strict_json, JsonValue};

pub const MAX_JWS_COMPACT_BYTES: usize = 128 << 10; // 128 KiB hard cap

#[derive(Debug, Clone)]
pub struct JwsToken {
    pub header: BTreeMap<String, JsonValue>,
    pub payload: Vec<u8>,
    pub input: String,
    pub sig: Vec<u8>,
}

impl JwsToken {
    pub fn header_str(&self, key: &str) -> Option<&str> {
        self.header.get(key)?.as_str()
    }
}

#[derive(Debug, Clone)]
pub struct VerifiedJws {
    pub token: JwsToken,
    pub claims: BTreeMap<String, JsonValue>,
}

/// Parses a compact JWS strictly without verifying signature.
/// Enforces:
/// - Size <= 128 KiB, exactly 3 dot-separated canonical base64url segments
/// - Duplicate-free strict JSON protected header (depth <= 64)
/// - Allowed headers: `alg`, `typ`, `kid`, `b64`, `cty`, `x5t`, `x5t#S256`
/// - Rejects unknown security-relevant headers (`crit`, `jku`, `jwk`, `x5u`, `x5c`, `zip`, `enc`, ...)
/// - Rejects `b64 != true` when `b64` is present
pub fn parse(compact: &str) -> Result<JwsToken> {
    if compact.is_empty() || compact.len() > MAX_JWS_COMPACT_BYTES {
        return Err(LinkError::new(
            ErrorCode::JwsMalformed,
            "JWS: compact token empty or exceeds size limit",
        ));
    }
    let mut parts = compact.split('.');
    let (Some(p0), Some(p1), Some(p2), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(LinkError::new(
            ErrorCode::JwsMalformed,
            "JWS: expected 3 dot-separated segments",
        ));
    };

    let header_raw = b64url_decode(p0).map_err(|_| {
        LinkError::new(ErrorCode::JwsMalformed, "JWS: malformed base64url header")
    })?;
    let payload = b64url_decode(p1).map_err(|_| {
        LinkError::new(ErrorCode::JwsMalformed, "JWS: malformed base64url payload")
    })?;
    let sig = b64url_decode(p2).map_err(|_| {
        LinkError::new(ErrorCode::JwsMalformed, "JWS: malformed base64url signature")
    })?;

    let hdr_val = parse_strict_json(&header_raw).map_err(|_| {
        LinkError::new(
            ErrorCode::JwsMalformed,
            "JWS: header must be a valid duplicate-free JSON object",
        )
    })?;
    let JsonValue::Object(header) = hdr_val else {
        return Err(LinkError::new(
            ErrorCode::JwsMalformed,
            "JWS: header must be a JSON object",
        ));
    };

    const ALLOWED_HEADERS: &[&str] = &["alg", "typ", "kid", "b64", "cty", "x5t", "x5t#S256"];
    for hk in header.keys() {
        if !ALLOWED_HEADERS.contains(&hk.as_str()) && is_security_relevant_unknown_field(hk) {
            return Err(LinkError::new(
                ErrorCode::JwsMalformed,
                format!("JWS: unsupported security-relevant header {hk}"),
            ));
        }
    }
    if let Some(b64_val) = header.get("b64") {
        if b64_val.as_bool() != Some(true) {
            return Err(LinkError::new(
                ErrorCode::JwsMalformed,
                "JWS: b64=false unencoded payloads are forbidden",
            ));
        }
    }

    let input_len = p0.len() + 1 + p1.len();
    Ok(JwsToken {
        header,
        payload,
        input: compact[..input_len].to_owned(),
        sig,
    })
}

pub fn encode(
    header: &serde_json::Value,
    claims: &serde_json::Value,
    sign: impl FnOnce(&[u8]) -> Result<[u8; 64]>,
) -> Result<String> {
    let hdr_bytes = serde_json::to_vec(header)
        .map_err(|_| LinkError::new(ErrorCode::InternalError, "JWS: header serialize failed"))?;
    let pay_bytes = serde_json::to_vec(claims)
        .map_err(|_| LinkError::new(ErrorCode::InternalError, "JWS: claims serialize failed"))?;
    let input = format!(
        "{}.{}",
        b64url_encode(&hdr_bytes),
        b64url_encode(&pay_bytes)
    );
    let sig = sign(input.as_bytes())?;
    Ok(format!("{input}.{}", b64url_encode(&sig)))
}

pub fn encode_es256(
    typ: &str,
    kid: &str,
    claims: &serde_json::Value,
    sign: impl FnOnce(&[u8]) -> Result<[u8; 64]>,
) -> Result<String> {
    let hdr = serde_json::json!({
        "alg": "ES256",
        "typ": typ,
        "kid": kid,
    });
    encode(&hdr, claims, sign)
}

/// Strictly verifies a compact ES256 JWS against `expected_typ` and a pinned `key_lookup`.
pub fn verify_es256(
    compact: &str,
    expected_typ: &str,
    key_lookup: impl FnOnce(&str) -> Option<VerifyingKey>,
) -> Result<VerifiedJws> {
    let token = parse(compact)?;
    if token.header_str("alg") != Some("ES256") {
        return Err(LinkError::new(
            ErrorCode::JwsBadAlg,
            "JWS: only alg=ES256 is accepted",
        ));
    }
    if token.header_str("typ") != Some(expected_typ) {
        return Err(LinkError::new(
            ErrorCode::JwsBadTyp,
            "JWS: unexpected typ header",
        ));
    }
    let kid = token.header_str("kid").unwrap_or("");
    if kid.is_empty() {
        return Err(LinkError::new(
            ErrorCode::JwsUnknownKid,
            "JWS: missing kid header",
        ));
    }
    if token.sig.len() != 64 {
        return Err(LinkError::new(
            ErrorCode::JwsBadSignature,
            "JWS: ES256 signature must be exactly 64 bytes",
        ));
    }
    let key = key_lookup(kid).ok_or_else(|| {
        LinkError::new(
            ErrorCode::JwsUnknownKid,
            "JWS: unknown or revoked signing kid",
        )
    })?;
    if !es256_verify(&key, token.input.as_bytes(), &token.sig) {
        return Err(LinkError::new(
            ErrorCode::JwsBadSignature,
            "JWS: invalid ES256 signature",
        ));
    }
    let claims_val = parse_strict_json(&token.payload).map_err(|_| {
        LinkError::new(
            ErrorCode::JwsMalformed,
            "JWS: payload must be a valid duplicate-free JSON object",
        )
    })?;
    let JsonValue::Object(claims) = claims_val else {
        return Err(LinkError::new(
            ErrorCode::JwsMalformed,
            "JWS: payload must be a JSON object",
        ));
    };
    Ok(VerifiedJws { token, claims })
}
