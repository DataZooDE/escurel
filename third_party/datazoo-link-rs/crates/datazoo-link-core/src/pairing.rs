use std::collections::BTreeSet;
use zeroize::Zeroize;

use crate::crypto::{hmac_sha256, jwk_thumbprint, sha256, Jwk};
use crate::encoding::{
    b64url_decode, b64url_encode, ct_equals_str, is_loopback_host, parse_url, query_get,
    url_decode, url_encode,
};
use crate::errors::{ErrorCode, LinkError, Result};

pub const MIN_PAIRING_SECRET_BYTES: usize = 16;

#[derive(Clone, PartialEq, Eq)]
pub struct PairingString {
    pub gateway_origin: String,
    pub code: String,
    pub pair_secret_raw: Vec<u8>,
    pub trust_root_thumbprint: String,
}

impl std::fmt::Debug for PairingString {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PairingString")
            .field("gateway_origin", &self.gateway_origin)
            .field("code", &"<redacted>")
            .field("pair_secret_len", &self.pair_secret_raw.len())
            .field("trust_root_thumbprint", &self.trust_root_thumbprint)
            .finish()
    }
}

impl Drop for PairingString {
    fn drop(&mut self) {
        self.pair_secret_raw.zeroize();
    }
}

fn validate_sas_field(v: &str, name: &str) -> Result<()> {
    if v.is_empty() {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            format!("sas: empty required field {name}"),
        ));
    }
    if v.contains('|') {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            format!("sas: delimiter '|' forbidden in {name}"),
        ));
    }
    Ok(())
}

fn normalize_pair_origin(raw: &str, allow_insecure_transport: bool) -> Result<String> {
    let u = parse_url(raw)?;
    if u.scheme != "https"
        && !(allow_insecure_transport && u.scheme == "http" && is_loopback_host(&u.host))
    {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "pairing string: gateway origin must use https://",
        ));
    }
    if !u.target.is_empty() && u.target != "/" {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "pairing string: gateway origin must not include path or query",
        ));
    }
    let default_port =
        (u.scheme == "https" && u.port == "443") || (u.scheme == "http" && u.port == "80");
    let host_low = u.host.to_ascii_lowercase();
    if u.port.is_empty() || default_port {
        Ok(format!("{}://{host_low}", u.scheme))
    } else {
        Ok(format!("{}://{host_low}:{}", u.scheme, u.port))
    }
}

fn is_valid_root_thumbprint(tp: &str) -> bool {
    tp.len() == 43 && matches!(b64url_decode(tp), Ok(raw) if raw.len() == 32)
}

fn truncate_sas6(digest: &[u8; 32]) -> String {
    let val = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]);
    format!("{:06}", val % 1_000_000)
}

pub fn format_pairing_string(
    gateway_origin: &str,
    code: &str,
    pair_secret_raw: &[u8],
    trust_root_thumbprint: &str,
) -> Result<String> {
    validate_sas_field(gateway_origin, "gateway_origin")?;
    validate_sas_field(code, "code")?;
    if pair_secret_raw.len() < MIN_PAIRING_SECRET_BYTES {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "pairing string: secret must be at least 128 bits (16 bytes)",
        ));
    }
    if !is_valid_root_thumbprint(trust_root_thumbprint) {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "pairing string: trust_root_thumbprint must be a valid base64url SHA-256 thumbprint",
        ));
    }
    Ok(format!(
        "epl-pair://v2?origin={}&code={}&secret={}&root={}",
        url_encode(gateway_origin),
        url_encode(code),
        b64url_encode(pair_secret_raw),
        trust_root_thumbprint
    ))
}

pub fn parse_pairing_string(uri: &str, allow_insecure_transport: bool) -> Result<PairingString> {
    const PREFIX: &str = "epl-pair://v2?";
    if uri.len() <= PREFIX.len() || !uri.starts_with(PREFIX) {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "Invalid pairing link: expected epl-pair://v2 format",
        ));
    }
    if uri.contains('#') {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "Invalid pairing link: URL fragments are forbidden",
        ));
    }
    let query = &uri[PREFIX.len()..];
    let mut seen = BTreeSet::new();
    for part in query.split('&') {
        if part.is_empty() {
            continue;
        }
        let key_raw = part.split('=').next().unwrap_or(part);
        let k = url_decode(key_raw);
        if !seen.insert(k.clone()) {
            return Err(LinkError::new(
                ErrorCode::InvalidArgument,
                format!("Invalid pairing link: duplicate parameter {k}"),
            ));
        }
    }
    let raw_origin = query_get(query, "origin").unwrap_or_default();
    let code = query_get(query, "code").unwrap_or_default();
    let secret_b64 = query_get(query, "secret").unwrap_or_default();
    let root_tp = query_get(query, "root").unwrap_or_default();
    if raw_origin.is_empty() || code.is_empty() || secret_b64.is_empty() || root_tp.is_empty() {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "Invalid pairing link: missing required origin, code, secret, or root field",
        ));
    }
    let mut secret_raw = b64url_decode(&secret_b64).map_err(|_| {
        LinkError::new(
            ErrorCode::InvalidArgument,
            "Invalid pairing link: malformed secret encoding",
        )
    })?;
    if secret_raw.len() < MIN_PAIRING_SECRET_BYTES {
        secret_raw.zeroize();
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "Invalid pairing link: secret must be at least 128 bits",
        ));
    }
    if !is_valid_root_thumbprint(&root_tp) {
        secret_raw.zeroize();
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "Invalid pairing link: invalid trust root thumbprint",
        ));
    }
    let gateway_origin = match normalize_pair_origin(&raw_origin, allow_insecure_transport) {
        Ok(o) => o,
        Err(e) => {
            secret_raw.zeroize();
            return Err(e);
        }
    };
    Ok(PairingString {
        gateway_origin,
        code,
        pair_secret_raw: secret_raw,
        trust_root_thumbprint: root_tp,
    })
}

pub fn compute_pairing_sas_v1(
    gateway_origin: &str,
    tenant_id: &str,
    code: &str,
    outpost_pubkey: &Jwk,
    nonce_g: &str,
    nonce_c: &str,
) -> Result<String> {
    validate_sas_field(gateway_origin, "gateway_origin")?;
    validate_sas_field(tenant_id, "tenant_id")?;
    validate_sas_field(code, "code")?;
    validate_sas_field(nonce_g, "nonce_g")?;
    validate_sas_field(nonce_c, "nonce_c")?;
    let tp = jwk_thumbprint(outpost_pubkey)?;
    let input = format!("epl-pair-v1||{gateway_origin}||{tenant_id}||{code}||{tp}||{nonce_g}||{nonce_c}");
    Ok(truncate_sas6(&sha256(input.as_bytes())))
}

pub fn compute_pairing_sas_v2(
    gateway_origin: &str,
    tenant_id: &str,
    code: &str,
    outpost_pubkey: &Jwk,
    trust_root_thumbprint: &str,
    nonce_g: &str,
    nonce_c: &str,
) -> Result<String> {
    validate_sas_field(gateway_origin, "gateway_origin")?;
    validate_sas_field(tenant_id, "tenant_id")?;
    validate_sas_field(code, "code")?;
    validate_sas_field(trust_root_thumbprint, "trust_root_thumbprint")?;
    validate_sas_field(nonce_g, "nonce_g")?;
    validate_sas_field(nonce_c, "nonce_c")?;
    let tp = jwk_thumbprint(outpost_pubkey)?;
    let input = format!(
        "epl-pair-v2||{gateway_origin}||{tenant_id}||{code}||{tp}||{trust_root_thumbprint}||{nonce_g}||{nonce_c}"
    );
    Ok(truncate_sas6(&sha256(input.as_bytes())))
}

pub fn verify_pairing_sas(expected_sas: &str, provided_sas: &str) -> bool {
    expected_sas.len() == 6 && provided_sas.len() == 6 && ct_equals_str(expected_sas, provided_sas)
}

#[allow(clippy::too_many_arguments)]
pub fn compute_pairing_transcript_mac(
    pair_secret_raw: &[u8],
    gateway_origin: &str,
    tenant_id: &str,
    pairing_id: &str,
    trust_root_thumbprint: &str,
    outpost_pubkey_thumbprint: &str,
    nonce_g: &str,
    nonce_c: &str,
    role_label: &str,
) -> Result<String> {
    if pair_secret_raw.len() < MIN_PAIRING_SECRET_BYTES {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "pairing mac: secret must be at least 128 bits",
        ));
    }
    validate_sas_field(gateway_origin, "gateway_origin")?;
    validate_sas_field(tenant_id, "tenant_id")?;
    validate_sas_field(pairing_id, "pairing_id")?;
    validate_sas_field(trust_root_thumbprint, "trust_root_thumbprint")?;
    validate_sas_field(outpost_pubkey_thumbprint, "outpost_pubkey_thumbprint")?;
    validate_sas_field(nonce_g, "nonce_g")?;
    validate_sas_field(nonce_c, "nonce_c")?;
    validate_sas_field(role_label, "role_label")?;

    let transcript = format!(
        "epl-pair-mac-v2||{role_label}||{gateway_origin}||{tenant_id}||{pairing_id}||{trust_root_thumbprint}||{outpost_pubkey_thumbprint}||{nonce_g}||{nonce_c}"
    );
    Ok(b64url_encode(&hmac_sha256(
        pair_secret_raw,
        transcript.as_bytes(),
    )?))
}

pub fn verify_pairing_transcript_mac(expected_b64url: &str, provided_b64url: &str) -> bool {
    !expected_b64url.is_empty()
        && expected_b64url.len() == provided_b64url.len()
        && ct_equals_str(expected_b64url, provided_b64url)
}

#[allow(clippy::too_many_arguments)]
pub fn compute_collect_response_mac(
    pair_secret_raw: &[u8],
    gateway_origin: &str,
    tenant_id: &str,
    pairing_id: &str,
    trust_root_thumbprint: &str,
    outpost_pubkey_thumbprint: &str,
    nonce_g: &str,
    nonce_c: &str,
    trust_bundle_jwt_sha256: &str,
    enrollment_jwt_sha256: &str,
) -> Result<String> {
    if pair_secret_raw.len() < MIN_PAIRING_SECRET_BYTES {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "pairing collect mac: secret must be at least 128 bits",
        ));
    }
    validate_sas_field(gateway_origin, "gateway_origin")?;
    validate_sas_field(tenant_id, "tenant_id")?;
    validate_sas_field(pairing_id, "pairing_id")?;
    validate_sas_field(trust_root_thumbprint, "trust_root_thumbprint")?;
    validate_sas_field(outpost_pubkey_thumbprint, "outpost_pubkey_thumbprint")?;
    validate_sas_field(nonce_g, "nonce_g")?;
    validate_sas_field(nonce_c, "nonce_c")?;
    validate_sas_field(trust_bundle_jwt_sha256, "trust_bundle_jwt_sha256")?;
    validate_sas_field(enrollment_jwt_sha256, "enrollment_jwt_sha256")?;

    let transcript = format!(
        "epl-pair-collect-mac-v2||gateway-collect-v2||{gateway_origin}||{tenant_id}||{pairing_id}||{trust_root_thumbprint}||{outpost_pubkey_thumbprint}||{nonce_g}||{nonce_c}||{trust_bundle_jwt_sha256}||{enrollment_jwt_sha256}"
    );
    Ok(b64url_encode(&hmac_sha256(
        pair_secret_raw,
        transcript.as_bytes(),
    )?))
}

pub fn build_collect_proof_message(
    gateway_origin: &str,
    tenant_id: &str,
    pairing_id: &str,
    outpost_pubkey_thumbprint: &str,
    nonce_g: &str,
    nonce_c: &str,
) -> Result<String> {
    validate_sas_field(gateway_origin, "gateway_origin")?;
    validate_sas_field(tenant_id, "tenant_id")?;
    validate_sas_field(pairing_id, "pairing_id")?;
    validate_sas_field(outpost_pubkey_thumbprint, "outpost_pubkey_thumbprint")?;
    validate_sas_field(nonce_g, "nonce_g")?;
    validate_sas_field(nonce_c, "nonce_c")?;
    Ok(format!(
        "epl-collect-v1||{gateway_origin}||{tenant_id}||{pairing_id}||{outpost_pubkey_thumbprint}||{nonce_g}||{nonce_c}"
    ))
}

pub fn build_link_proof_message(
    gateway_origin: &str,
    tenant_id: &str,
    outpost_id: &str,
    enrollment_gen: u64,
    nonce_g: &str,
    nonce_c: &str,
) -> Result<String> {
    validate_sas_field(gateway_origin, "gateway_origin")?;
    validate_sas_field(tenant_id, "tenant_id")?;
    validate_sas_field(outpost_id, "outpost_id")?;
    validate_sas_field(nonce_g, "nonce_g")?;
    validate_sas_field(nonce_c, "nonce_c")?;
    Ok(format!(
        "epl-link-proof-v1||{gateway_origin}||{tenant_id}||{outpost_id}||{enrollment_gen}||{nonce_g}||{nonce_c}"
    ))
}
