use std::collections::{BTreeMap, BTreeSet};

use p256::ecdsa::VerifyingKey;
use serde::{Deserialize, Serialize};

use crate::crypto::{jwk_from_ec, pin_set_contains_ct, thumbprint, CoreSigner, Jwk};
use crate::encoding::ct_equals_str;
use crate::errors::{format_clock_skew_guidance, ErrorCode, LinkError, Result};
use crate::jws;
use crate::strict_json::{
    is_security_relevant_unknown_field, parse_strict_json, read_checked_i64, JsonValue,
};

pub const TRUST_BUNDLE_TYP: &str = "datazoo-link-trust+jwt";
pub const ENROLLMENT_TYP: &str = "datazoo-link-enroll+jwt";
pub const TRUST_BUNDLE_FUTURE_LEEWAY_SEC: i64 = 30;
pub const MAX_ENROLLMENT_JWT_LIFETIME_SEC: i64 = 300;
pub const ENROLLMENT_FUTURE_LEEWAY_SEC: i64 = 30;
pub const ENROLLMENT_EXPIRY_LEEWAY_SEC: i64 = 15;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TrustBundle {
    pub issuer: String,
    pub tenant_id: String,
    pub bundle_version: u64,
    pub issued_at: i64,
    pub not_after: i64,
    pub root_keys: Vec<Jwk>,
    pub keys: Vec<Jwk>,
    #[serde(default)]
    pub revoked_kids: Vec<String>,
}

/// Strictly validates a pinned `TrustBundle`, enforcing offline-root vs online-key separation
/// and, when `previous` is provided, matching issuer/tenant, strictly monotonic `bundle_version`,
/// and monotonic `revoked_kids`.
pub fn validate_pinned_trust_bundle(
    candidate: &TrustBundle,
    previous: Option<&TrustBundle>,
) -> Result<TrustBundle> {
    if candidate.issuer.is_empty() || candidate.tenant_id.is_empty() {
        return Err(LinkError::new(
            ErrorCode::TrustInvalid,
            "trust bundle: missing issuer or tenant_id",
        ));
    }
    if candidate.bundle_version == 0 {
        return Err(LinkError::new(
            ErrorCode::TrustInvalid,
            "trust bundle: bundle_version must be > 0",
        ));
    }
    if candidate.not_after <= 0 {
        return Err(LinkError::new(
            ErrorCode::TrustInvalid,
            "trust bundle: not_after must be > 0",
        ));
    }
    if let Some(prev) = previous {
        if candidate.issuer != prev.issuer {
            return Err(LinkError::new(
                ErrorCode::TrustIssuerMismatch,
                "trust bundle: issuer mismatch",
            ));
        }
        if candidate.tenant_id != prev.tenant_id {
            return Err(LinkError::new(
                ErrorCode::TrustTenantMismatch,
                "trust bundle: tenant mismatch",
            ));
        }
        if candidate.bundle_version <= prev.bundle_version {
            return Err(LinkError::new(
                ErrorCode::TrustRollback,
                "trust bundle: rollback rejected (version must strictly increase)",
            ));
        }
    }

    let mut revoked_set = BTreeSet::new();
    for rk in &candidate.revoked_kids {
        if rk.is_empty() {
            return Err(LinkError::new(
                ErrorCode::TrustInvalid,
                "trust bundle: empty entry in revoked_kids",
            ));
        }
        revoked_set.insert(rk.clone());
    }
    if let Some(prev) = previous {
        for old_rk in &prev.revoked_kids {
            if !revoked_set.contains(old_rk) {
                return Err(LinkError::new(
                    ErrorCode::TrustRollback,
                    "trust bundle: revoked_kids must be monotonic (cannot unrevoke key)",
                ));
            }
        }
    }

    let mut seen_root_kids = BTreeSet::new();
    let mut active_root_keys = 0usize;
    let mut norm_root_keys = Vec::new();
    for jwk in &candidate.root_keys {
        let vk = jwk.to_verifying_key()?;
        let normalized = jwk_from_ec(&vk)?;
        if seen_root_kids.insert(normalized.kid.clone()) {
            if !revoked_set.contains(&normalized.kid) {
                active_root_keys += 1;
            }
            norm_root_keys.push(normalized);
        }
    }
    if !candidate.root_keys.is_empty() && active_root_keys == 0 {
        return Err(LinkError::new(
            ErrorCode::TrustEmptyKeys,
            "trust bundle: no non-revoked active offline root P-256 keys remain",
        ));
    }
    if let Some(prev) = previous {
        if !prev.root_keys.is_empty() && norm_root_keys.is_empty() {
            return Err(LinkError::new(
                ErrorCode::TrustInvalid,
                "trust bundle: rotation cannot strip offline root_keys",
            ));
        }
    }

    let mut seen_kids = BTreeSet::new();
    let mut active_keys = 0usize;
    let mut norm_keys = Vec::new();
    for jwk in &candidate.keys {
        let vk = jwk.to_verifying_key()?;
        let normalized = jwk_from_ec(&vk)?;
        if seen_root_kids.contains(&normalized.kid) {
            return Err(LinkError::new(
                ErrorCode::TrustInvalid,
                "trust bundle: offline root key must not be used as an online assertion key",
            ));
        }
        if seen_kids.insert(normalized.kid.clone()) {
            if !revoked_set.contains(&normalized.kid) {
                active_keys += 1;
            }
            norm_keys.push(normalized);
        }
    }
    if active_keys == 0 {
        return Err(LinkError::new(
            ErrorCode::TrustEmptyKeys,
            "trust bundle: no non-revoked active P-256 keys remain",
        ));
    }

    Ok(TrustBundle {
        issuer: candidate.issuer.clone(),
        tenant_id: candidate.tenant_id.clone(),
        bundle_version: candidate.bundle_version,
        issued_at: candidate.issued_at,
        not_after: candidate.not_after,
        root_keys: norm_root_keys,
        keys: norm_keys,
        revoked_kids: revoked_set.into_iter().collect(),
    })
}

/// Builds the cached `kid -> VerifyingKey` map for ONLINE assertion/approval/confirm keys,
/// excluding revoked kids and all offline trust root keys.
pub fn build_online_key_cache(bundle: &TrustBundle) -> Result<BTreeMap<String, VerifyingKey>> {
    let revoked: BTreeSet<&str> = bundle.revoked_kids.iter().map(String::as_str).collect();
    let mut root_kids = BTreeSet::new();
    for rk in &bundle.root_keys {
        let vk = rk.to_verifying_key()?;
        root_kids.insert(thumbprint(&vk)?);
    }
    let mut out = BTreeMap::new();
    for jwk in &bundle.keys {
        let vk = jwk.to_verifying_key()?;
        let tp = thumbprint(&vk)?;
        if !revoked.contains(tp.as_str()) && !root_kids.contains(&tp) {
            out.insert(tp, vk);
        }
    }
    Ok(out)
}

pub fn find_online_key(pinned: &TrustBundle, kid: &str) -> Option<VerifyingKey> {
    if kid.is_empty() || pinned.revoked_kids.iter().any(|r| r == kid) {
        return None;
    }
    for rk in &pinned.root_keys {
        if let Ok(vk) = rk.to_verifying_key() {
            if thumbprint(&vk).ok().as_deref() == Some(kid) {
                return None;
            }
        }
    }
    for jwk in &pinned.keys {
        if let Ok(vk) = jwk.to_verifying_key() {
            if thumbprint(&vk).ok().as_deref() == Some(kid) {
                return Some(vk);
            }
        }
    }
    None
}

pub fn find_root_key(pinned: &TrustBundle, kid: &str) -> Option<VerifyingKey> {
    if kid.is_empty() || pinned.revoked_kids.iter().any(|r| r == kid) {
        return None;
    }
    for jwk in &pinned.root_keys {
        if let Ok(vk) = jwk.to_verifying_key() {
            if thumbprint(&vk).ok().as_deref() == Some(kid) {
                return Some(vk);
            }
        }
    }
    None
}

fn parse_bundle_claims(
    c: &BTreeMap<String, JsonValue>,
    prior_revoked: &[String],
    now_s: i64,
) -> Result<TrustBundle> {
    const KNOWN: &[&str] = &[
        "iss",
        "tid",
        "bundle_version",
        "iat",
        "not_after",
        "keys",
        "root_keys",
        "revoked_kids",
    ];
    for k in c.keys() {
        if !KNOWN.contains(&k.as_str()) && is_security_relevant_unknown_field(k) {
            return Err(LinkError::new(
                ErrorCode::TrustInvalid,
                format!("trust bundle: unsupported security-relevant claim {k}"),
            ));
        }
    }
    let get_s = |k: &str| c.get(k).and_then(JsonValue::as_str).unwrap_or("").to_owned();
    let bundle_version = c.get("bundle_version").and_then(JsonValue::as_u64_exact).unwrap_or(0);
    let issued_at = read_checked_i64(c, "iat").ok_or_else(|| {
        LinkError::new(ErrorCode::TrustInvalid, "trust bundle: invalid timestamp claim")
    })?;
    let not_after = read_checked_i64(c, "not_after").ok_or_else(|| {
        LinkError::new(ErrorCode::TrustInvalid, "trust bundle: invalid timestamp claim")
    })?;
    if issued_at <= 0 {
        return Err(LinkError::new(
            ErrorCode::TrustInvalid,
            "trust bundle: invalid issued_at timestamp",
        ));
    }
    if issued_at > now_s + TRUST_BUNDLE_FUTURE_LEEWAY_SEC {
        return Err(LinkError::new(
            ErrorCode::TrustInvalid,
            format!(
                "trust bundle: {}",
                format_clock_skew_guidance(issued_at - now_s, TRUST_BUNDLE_FUTURE_LEEWAY_SEC)
            ),
        ));
    }
    if not_after <= now_s || not_after <= issued_at {
        return Err(LinkError::new(
            ErrorCode::TrustExpired,
            "trust bundle: expired or invalid not_after. Check your system clock (NTP sync) or re-pair this device to obtain a current trust bundle.",
        ));
    }

    let mut revoked_set: BTreeSet<String> = prior_revoked.iter().cloned().collect();
    if let Some(rv) = c.get("revoked_kids") {
        let arr = rv.as_array().ok_or_else(|| {
            LinkError::new(
                ErrorCode::TrustInvalid,
                "trust bundle: revoked_kids must be an array",
            )
        })?;
        for el in arr {
            let s = el.as_str().unwrap_or("");
            if s.is_empty() {
                return Err(LinkError::new(
                    ErrorCode::TrustInvalid,
                    "trust bundle: revoked_kids entries must be non-empty strings",
                ));
            }
            revoked_set.insert(s.to_owned());
        }
    }

    let root_arr = c.get("root_keys").and_then(JsonValue::as_array).ok_or_else(|| {
        LinkError::new(
            ErrorCode::TrustInvalid,
            "trust bundle: missing or empty root_keys array (offline trust root required)",
        )
    })?;
    if root_arr.is_empty() {
        return Err(LinkError::new(
            ErrorCode::TrustInvalid,
            "trust bundle: missing or empty root_keys array (offline trust root required)",
        ));
    }
    let mut root_keys = Vec::with_capacity(root_arr.len());
    for jk in root_arr {
        root_keys.push(Jwk::from_json_value(jk)?);
    }

    let keys_arr = c.get("keys").and_then(JsonValue::as_array).ok_or_else(|| {
        LinkError::new(ErrorCode::TrustEmptyKeys, "trust bundle: missing keys array")
    })?;
    let mut keys = Vec::with_capacity(keys_arr.len());
    for jk in keys_arr {
        keys.push(Jwk::from_json_value(jk)?);
    }

    Ok(TrustBundle {
        issuer: get_s("iss"),
        tenant_id: get_s("tid"),
        bundle_version,
        issued_at,
        not_after,
        root_keys,
        keys,
        revoked_kids: revoked_set.into_iter().collect(),
    })
}

/// Verifies an initial bootstrap `datazoo-link-trust+jwt` strictly against an independently
/// authenticated set of pinned offline root key thumbprints. NEVER self-verifies against `keys`.
pub fn verify_bootstrap(
    bundle_jwt: &str,
    expected_issuer: &str,
    expected_tenant_id: &str,
    pinned_root_thumbprints: &BTreeSet<String>,
    now_s: i64,
) -> Result<TrustBundle> {
    if expected_issuer.is_empty() || expected_tenant_id.is_empty() {
        return Err(LinkError::new(
            ErrorCode::TrustInvalid,
            "trust bundle: expected issuer and tenant_id are required",
        ));
    }
    if pinned_root_thumbprints.is_empty() {
        return Err(LinkError::new(
            ErrorCode::TrustInvalid,
            "trust bundle: cannot verify bootstrap trust bundle without an independently authenticated root pin",
        ));
    }

    let tok = jws::parse(bundle_jwt)?;
    if tok.header_str("alg") != Some("ES256") {
        return Err(LinkError::new(
            ErrorCode::JwsBadAlg,
            "trust bundle: must use ES256",
        ));
    }
    if tok.header_str("typ") != Some(TRUST_BUNDLE_TYP) {
        return Err(LinkError::new(
            ErrorCode::JwsBadTyp,
            "trust bundle: must have typ datazoo-link-trust+jwt",
        ));
    }
    let header_kid = tok.header_str("kid").unwrap_or("");
    if header_kid.is_empty() || !pin_set_contains_ct(pinned_root_thumbprints, header_kid) {
        return Err(LinkError::new(
            ErrorCode::JwsUnknownKid,
            "The gateway's security root does not match the trusted pin. Pairing was stopped to protect your connection.",
        ));
    }

    let pre_val = parse_strict_json(&tok.payload).map_err(|_| {
        LinkError::new(
            ErrorCode::JwsMalformed,
            "trust bundle: payload must be a valid duplicate-free JSON object",
        )
    })?;
    let JsonValue::Object(pre_claims) = pre_val else {
        return Err(LinkError::new(
            ErrorCode::JwsMalformed,
            "trust bundle: payload must be a JSON object",
        ));
    };
    let root_arr = pre_claims
        .get("root_keys")
        .and_then(JsonValue::as_array)
        .ok_or_else(|| {
            LinkError::new(
                ErrorCode::TrustInvalid,
                "trust bundle: missing or empty root_keys array (self-signed bundles rejected)",
            )
        })?;
    if root_arr.is_empty() {
        return Err(LinkError::new(
            ErrorCode::TrustInvalid,
            "trust bundle: missing or empty root_keys array (self-signed bundles rejected)",
        ));
    }
    let mut root_candidates = Vec::with_capacity(root_arr.len());
    for jk in root_arr {
        root_candidates.push(Jwk::from_json_value(jk)?);
    }

    let mut revoked_in_bundle = BTreeSet::new();
    if let Some(rv) = pre_claims.get("revoked_kids") {
        let arr = rv.as_array().ok_or_else(|| {
            LinkError::new(
                ErrorCode::TrustInvalid,
                "trust bundle: revoked_kids must be an array",
            )
        })?;
        for el in arr {
            let s = el.as_str().unwrap_or("");
            if s.is_empty() {
                return Err(LinkError::new(
                    ErrorCode::TrustInvalid,
                    "trust bundle: invalid revoked_kids entry",
                ));
            }
            revoked_in_bundle.insert(s.to_owned());
        }
    }

    let verified = jws::verify_es256(bundle_jwt, TRUST_BUNDLE_TYP, |kid| {
        if kid.is_empty() || !pin_set_contains_ct(pinned_root_thumbprints, kid) {
            return None;
        }
        if revoked_in_bundle.contains(kid) {
            return None;
        }
        for jwk in &root_candidates {
            if let Ok(vk) = jwk.to_verifying_key() {
                if let Ok(tp) = thumbprint(&vk) {
                    if ct_equals_str(&tp, kid) {
                        return Some(vk);
                    }
                }
            }
        }
        None
    })?;

    let next = parse_bundle_claims(&verified.claims, &[], now_s)?;
    if !ct_equals_str(&next.issuer, expected_issuer) {
        return Err(LinkError::new(
            ErrorCode::TrustIssuerMismatch,
            "trust bundle: issuer does not match gateway_origin",
        ));
    }
    if next.tenant_id != expected_tenant_id {
        return Err(LinkError::new(
            ErrorCode::TrustTenantMismatch,
            "trust bundle: tenant_id mismatch",
        ));
    }
    validate_pinned_trust_bundle(&next, None)
}

/// Verifies a signed `datazoo-link-trust+jwt` rotation using an ALREADY-PINNED non-revoked
/// OFFLINE ROOT key (`current_pinned.root_keys`). Online assertion keys are REJECTED.
pub fn verify_rotation(
    bundle_jwt: &str,
    current_pinned: &TrustBundle,
    now_s: i64,
) -> Result<TrustBundle> {
    if current_pinned.issuer.is_empty() || current_pinned.tenant_id.is_empty() {
        return Err(LinkError::new(
            ErrorCode::TrustInvalid,
            "trust bundle: current pinned state missing issuer/tenant",
        ));
    }
    if current_pinned.root_keys.is_empty() {
        return Err(LinkError::new(
            ErrorCode::TrustInvalid,
            "trust bundle: current pinned state has no offline root_keys; online assertion keys cannot rotate trust bundles",
        ));
    }
    let verified = jws::verify_es256(bundle_jwt, TRUST_BUNDLE_TYP, |kid| {
        find_root_key(current_pinned, kid)
    })?;
    let next = parse_bundle_claims(&verified.claims, &current_pinned.revoked_kids, now_s)?;
    validate_pinned_trust_bundle(&next, Some(current_pinned))
}

/// Signs a `TrustBundle` into a `datazoo-link-trust+jwt` compact JWS (ES256).
pub fn sign_trust_bundle(root_signer: &dyn CoreSigner, bundle: &TrustBundle) -> Result<String> {
    if bundle.root_keys.is_empty() {
        return Err(LinkError::new(
            ErrorCode::TrustInvalid,
            "trust bundle: root_keys must not be empty when signing trust bundle",
        ));
    }
    let mut root_kids = BTreeSet::new();
    let mut root_keys_json = Vec::with_capacity(bundle.root_keys.len());
    for k in &bundle.root_keys {
        let vk = k.to_verifying_key()?;
        let norm = jwk_from_ec(&vk)?;
        root_kids.insert(norm.kid.clone());
        root_keys_json.push(serde_json::to_value(&norm).map_err(|_| {
            LinkError::new(ErrorCode::InternalError, "trust bundle: serialize root key")
        })?);
    }
    if !root_kids.contains(root_signer.kid()) {
        return Err(LinkError::new(
            ErrorCode::TrustInvalid,
            "trust bundle: signer kid must belong to bundle.root_keys (offline trust root)",
        ));
    }
    let mut keys_json = Vec::with_capacity(bundle.keys.len());
    for k in &bundle.keys {
        let vk = k.to_verifying_key()?;
        let norm = jwk_from_ec(&vk)?;
        if root_kids.contains(&norm.kid) {
            return Err(LinkError::new(
                ErrorCode::TrustInvalid,
                "trust bundle: offline root key must not appear in online keys",
            ));
        }
        keys_json.push(serde_json::to_value(&norm).map_err(|_| {
            LinkError::new(ErrorCode::InternalError, "trust bundle: serialize online key")
        })?);
    }
    let claims = serde_json::json!({
        "iss": bundle.issuer,
        "tid": bundle.tenant_id,
        "bundle_version": bundle.bundle_version,
        "iat": bundle.issued_at,
        "not_after": bundle.not_after,
        "root_keys": root_keys_json,
        "keys": keys_json,
        "revoked_kids": bundle.revoked_kids,
    });
    jws::encode_es256(TRUST_BUNDLE_TYP, root_signer.kid(), &claims, |msg| {
        root_signer.sign_es256(msg)
    })
}
