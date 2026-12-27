use std::collections::BTreeMap;

use datazoo_link_core::{
    JsonValue, b64url_decode, b64url_encode, canonicalize_json, ct_equals_str, es256_sign,
    es256_verify, is_valid_workspace_id, parse_strict_json, sha256_hex,
};
use p256::PublicKey;
use p256::ecdsa::{SigningKey, VerifyingKey};
use serde::{Deserialize, Serialize};
use zeroize::Zeroizing;

use crate::errors::{DropError, Result};
use crate::hpke::{AeadSuite, open_base_single_shot, seal_base_single_shot};
use crate::keypair::HpkeKeypair;

pub const DROP_ENVELOPE_VERSION: &str = "datazoo-link-drop/1";
pub const DROP_MAX_CHUNK_BYTES: usize = 2 << 20;
pub const DROP_MAX_TOTAL_BYTES: usize = 64 << 20;
pub const DROP_MAX_PARTS: usize = 64;
pub const DEFAULT_DROP_TTL_SEC: i64 = 7 * 24 * 3600;
pub const MAX_DROP_TTL_SEC: i64 = 14 * 24 * 3600;
pub const DROP_HPKE_INFO: &[u8] = b"datazoo-link-drop/1:DHKEM-P256-HKDF-SHA256:AES-256-GCM";
const MAX_INNER_HEADER_BYTES: usize = 64 << 10;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DropAad {
    pub tenant: String,
    pub target_node_id: String,
    pub enc_kid: String,
    pub enrollment_gen: u64,
    pub workspace: String,
    pub sender_device_id: String,
    pub event_id: String,
    pub expires_at_unix: i64,
}

impl DropAad {
    pub fn validate(&self) -> Result<()> {
        if self.tenant.is_empty()
            || self.target_node_id.is_empty()
            || self.enc_kid.is_empty()
            || self.sender_device_id.is_empty()
            || self.event_id.is_empty()
        {
            return Err(DropError::InvalidAad(
                "AAD contains empty required field".to_owned(),
            ));
        }
        if self.enrollment_gen == 0 {
            return Err(DropError::InvalidAad(
                "enrollment_gen must be > 0".to_owned(),
            ));
        }
        if self.expires_at_unix <= 0 {
            return Err(DropError::InvalidAad(
                "expires_at_unix must be positive".to_owned(),
            ));
        }
        if !is_valid_workspace_id(&self.workspace) {
            return Err(DropError::InvalidAad(
                "invalid workspace id in AAD".to_owned(),
            ));
        }
        Ok(())
    }

    pub fn canonical_bytes(&self) -> Result<Vec<u8>> {
        self.validate()?;
        let mut m = BTreeMap::new();
        m.insert(
            "enc_kid".to_owned(),
            JsonValue::String(self.enc_kid.clone()),
        );
        m.insert(
            "enrollment_gen".to_owned(),
            JsonValue::from_serde_json(&serde_json::json!(self.enrollment_gen)),
        );
        m.insert(
            "event_id".to_owned(),
            JsonValue::String(self.event_id.clone()),
        );
        m.insert(
            "expires_at_unix".to_owned(),
            JsonValue::from_serde_json(&serde_json::json!(self.expires_at_unix)),
        );
        m.insert(
            "sender_device_id".to_owned(),
            JsonValue::String(self.sender_device_id.clone()),
        );
        m.insert(
            "target_node_id".to_owned(),
            JsonValue::String(self.target_node_id.clone()),
        );
        m.insert("tenant".to_owned(), JsonValue::String(self.tenant.clone()));
        m.insert(
            "workspace".to_owned(),
            JsonValue::String(self.workspace.clone()),
        );
        let canon = canonicalize_json(&JsonValue::Object(m))
            .map_err(|e| DropError::InvalidAad(format!("JCS canonicalization failed: {e}")))?;
        Ok(canon.into_bytes())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct DropInnerPayload {
    pub sender_device_id: String,
    pub sender_sub: String,
    pub workspace: String,
    pub event_id: String,
    pub issued_at_unix: i64,
    pub content_sha256: String,
    /// SHA-256 of canonical JCS `DropAad` binding destination `(tenant, target_node_id, enc_kid,
    /// enrollment_gen, workspace, sender_device_id, event_id, expires_at_unix)` to the sender signature.
    pub aad_sha256: String,
    pub filename: String,
    pub mime: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label_skill: Option<String>,
    pub es256_sig: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DropPartMeta {
    pub index: u32,
    pub len: usize,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DropPart {
    pub index: u32,
    pub sha256: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DropEnvelope {
    pub version: String,
    pub aad: DropAad,
    pub enc_b64url: String,
    pub total_ciphertext_bytes: usize,
    pub ciphertext_sha256: String,
    pub parts: Vec<DropPartMeta>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpectedDropContext {
    pub tenant: String,
    pub target_node_id: String,
}

fn inner_signing_bytes(p: &DropInnerPayload) -> Result<Vec<u8>> {
    if p.sender_device_id.is_empty()
        || p.sender_sub.is_empty()
        || p.event_id.is_empty()
        || p.content_sha256.len() != 64
        || p.aad_sha256.len() != 64
        || p.filename.is_empty()
        || p.mime.is_empty()
        || p.issued_at_unix <= 0
    {
        return Err(DropError::InvalidInput(
            "inner payload missing required field".to_owned(),
        ));
    }
    if !is_valid_workspace_id(&p.workspace) {
        return Err(DropError::InvalidInput(
            "invalid workspace id in inner payload".to_owned(),
        ));
    }
    let mut m = BTreeMap::new();
    m.insert(
        "aad_sha256".to_owned(),
        JsonValue::String(p.aad_sha256.clone()),
    );
    m.insert(
        "content_sha256".to_owned(),
        JsonValue::String(p.content_sha256.clone()),
    );
    m.insert("event_id".to_owned(), JsonValue::String(p.event_id.clone()));
    m.insert("filename".to_owned(), JsonValue::String(p.filename.clone()));
    m.insert(
        "issued_at_unix".to_owned(),
        JsonValue::from_serde_json(&serde_json::json!(p.issued_at_unix)),
    );
    if let Some(ref skill) = p.label_skill {
        m.insert("label_skill".to_owned(), JsonValue::String(skill.clone()));
    }
    m.insert("mime".to_owned(), JsonValue::String(p.mime.clone()));
    m.insert(
        "sender_device_id".to_owned(),
        JsonValue::String(p.sender_device_id.clone()),
    );
    m.insert(
        "sender_sub".to_owned(),
        JsonValue::String(p.sender_sub.clone()),
    );
    m.insert(
        "v".to_owned(),
        JsonValue::String(DROP_ENVELOPE_VERSION.to_owned()),
    );
    m.insert(
        "workspace".to_owned(),
        JsonValue::String(p.workspace.clone()),
    );
    let canon = canonicalize_json(&JsonValue::Object(m))
        .map_err(|e| DropError::InvalidSignature(format!("JCS error: {e}")))?;
    Ok(canon.into_bytes())
}

#[allow(clippy::too_many_arguments)]
pub fn sign_inner_capture_request(
    signing_key: &SigningKey,
    aad: &DropAad,
    sender_device_id: impl Into<String>,
    sender_sub: impl Into<String>,
    workspace: impl Into<String>,
    event_id: impl Into<String>,
    issued_at_unix: i64,
    content: &[u8],
    filename: impl Into<String>,
    mime: impl Into<String>,
    label_skill: Option<String>,
) -> Result<DropInnerPayload> {
    let aad_bytes = aad.canonical_bytes()?;
    let aad_sha256 = sha256_hex(&aad_bytes);
    let mut payload = DropInnerPayload {
        sender_device_id: sender_device_id.into(),
        sender_sub: sender_sub.into(),
        workspace: workspace.into(),
        event_id: event_id.into(),
        issued_at_unix,
        content_sha256: sha256_hex(content),
        aad_sha256,
        filename: filename.into(),
        mime: mime.into(),
        label_skill,
        es256_sig: String::new(),
    };
    let msg = inner_signing_bytes(&payload)?;
    let sig64 = es256_sign(signing_key, &msg);
    payload.es256_sig = b64url_encode(&sig64);
    Ok(payload)
}

pub fn verify_inner_signature(
    payload: &DropInnerPayload,
    sender_pubkey: &VerifyingKey,
) -> Result<()> {
    let sig_bytes = b64url_decode(&payload.es256_sig)
        .map_err(|_| DropError::InvalidSignature("invalid base64url es256_sig".to_owned()))?;
    if sig_bytes.len() != 64 {
        return Err(DropError::InvalidSignature(
            "es256_sig must be raw 64-byte r||s".to_owned(),
        ));
    }
    let msg = inner_signing_bytes(payload)?;
    if !es256_verify(sender_pubkey, &msg, &sig_bytes) {
        return Err(DropError::InvalidSignature(
            "ES256 verification failed".to_owned(),
        ));
    }
    Ok(())
}

pub fn split_ciphertext_parts(ciphertext: &[u8]) -> (Vec<DropPartMeta>, Vec<DropPart>) {
    let mut metas = Vec::new();
    let mut parts = Vec::new();
    for (idx, chunk) in ciphertext.chunks(DROP_MAX_CHUNK_BYTES).enumerate() {
        let index = u32::try_from(idx).unwrap_or(u32::MAX);
        let digest = sha256_hex(chunk);
        metas.push(DropPartMeta {
            index,
            len: chunk.len(),
            sha256: digest.clone(),
        });
        parts.push(DropPart {
            index,
            sha256: digest,
            bytes: chunk.to_vec(),
        });
    }
    (metas, parts)
}

/// Validates untrusted envelope part metadata and hard size/count bounds BEFORE any allocation
/// or network chunk fetch.
pub fn validate_drop_metadata(envelope: &DropEnvelope) -> Result<()> {
    if envelope.version != DROP_ENVELOPE_VERSION {
        return Err(DropError::InvalidInput(
            "unsupported drop envelope version".to_owned(),
        ));
    }
    if envelope.total_ciphertext_bytes == 0
        || envelope.total_ciphertext_bytes > DROP_MAX_TOTAL_BYTES
    {
        return Err(DropError::ChunkError(format!(
            "total_ciphertext_bytes {} out of bounds (1..={DROP_MAX_TOTAL_BYTES})",
            envelope.total_ciphertext_bytes
        )));
    }
    if envelope.parts.is_empty() || envelope.parts.len() > DROP_MAX_PARTS {
        return Err(DropError::ChunkError(format!(
            "part count {} out of bounds (1..={DROP_MAX_PARTS})",
            envelope.parts.len()
        )));
    }
    let mut sum = 0usize;
    for (expected_idx, meta) in envelope.parts.iter().enumerate() {
        let expected_u32 = u32::try_from(expected_idx)
            .map_err(|_| DropError::ChunkError("part index overflow".to_owned()))?;
        if meta.index != expected_u32 {
            return Err(DropError::ChunkError(
                "non-contiguous or mismatched part index".to_owned(),
            ));
        }
        if meta.len == 0 || meta.len > DROP_MAX_CHUNK_BYTES {
            return Err(DropError::ChunkError(
                "chunk length out of bounds (must be 1..=2 MiB)".to_owned(),
            ));
        }
        if meta.sha256.len() != 64 || !meta.sha256.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(DropError::ChunkError(
                "invalid part sha256 metadata".to_owned(),
            ));
        }
        sum = sum
            .checked_add(meta.len)
            .ok_or_else(|| DropError::ChunkError("total size overflow".to_owned()))?;
    }
    if sum != envelope.total_ciphertext_bytes {
        return Err(DropError::ChunkError(
            "sum of part lengths does not equal total_ciphertext_bytes".to_owned(),
        ));
    }
    Ok(())
}

pub fn reassemble_and_verify_parts(
    metas: &[DropPartMeta],
    parts: &[DropPart],
    expected_total_bytes: usize,
    expected_sha256: &str,
) -> Result<Vec<u8>> {
    if expected_total_bytes == 0 || expected_total_bytes > DROP_MAX_TOTAL_BYTES {
        return Err(DropError::ChunkError(format!(
            "total_ciphertext_bytes {expected_total_bytes} out of bounds (1..={DROP_MAX_TOTAL_BYTES})"
        )));
    }
    if metas.is_empty() || metas.len() > DROP_MAX_PARTS || metas.len() != parts.len() {
        return Err(DropError::ChunkError(
            "part count out of bounds or mismatch".to_owned(),
        ));
    }
    let mut meta_sum = 0usize;
    for (expected_idx, meta) in metas.iter().enumerate() {
        let expected_u32 = u32::try_from(expected_idx)
            .map_err(|_| DropError::ChunkError("part index overflow".to_owned()))?;
        if meta.index != expected_u32 || meta.len == 0 || meta.len > DROP_MAX_CHUNK_BYTES {
            return Err(DropError::ChunkError(
                "invalid part metadata index or length".to_owned(),
            ));
        }
        meta_sum = meta_sum
            .checked_add(meta.len)
            .ok_or_else(|| DropError::ChunkError("total size overflow".to_owned()))?;
    }
    if meta_sum != expected_total_bytes {
        return Err(DropError::ChunkError(
            "sum of part metadata lengths does not match expected total".to_owned(),
        ));
    }
    let mut total = 0usize;
    let mut out = Vec::with_capacity(expected_total_bytes);
    for (expected_idx, (meta, part)) in metas.iter().zip(parts.iter()).enumerate() {
        let expected_u32 = u32::try_from(expected_idx)
            .map_err(|_| DropError::ChunkError("part index overflow".to_owned()))?;
        if meta.index != expected_u32 || part.index != expected_u32 {
            return Err(DropError::ChunkError(
                "non-contiguous or mismatched part index".to_owned(),
            ));
        }
        if part.bytes.len() > DROP_MAX_CHUNK_BYTES || part.bytes.len() != meta.len {
            return Err(DropError::ChunkError(
                "chunk exceeds 2 MiB or length mismatch".to_owned(),
            ));
        }
        let actual_sha = sha256_hex(&part.bytes);
        if !ct_equals_str(&actual_sha, &meta.sha256) || !ct_equals_str(&actual_sha, &part.sha256) {
            return Err(DropError::ChunkError(format!(
                "SHA-256 mismatch on part {expected_idx}"
            )));
        }
        total = total
            .checked_add(part.bytes.len())
            .ok_or_else(|| DropError::ChunkError("total size overflow".to_owned()))?;
        out.extend_from_slice(&part.bytes);
    }
    if total != expected_total_bytes {
        return Err(DropError::ChunkError(
            "total ciphertext length mismatch".to_owned(),
        ));
    }
    let full_sha = sha256_hex(&out);
    if !ct_equals_str(&full_sha, expected_sha256) {
        return Err(DropError::ChunkError(
            "full ciphertext SHA-256 mismatch".to_owned(),
        ));
    }
    Ok(out)
}

fn encode_plaintext_frame(inner: &DropInnerPayload, content: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
    let header =
        Zeroizing::new(serde_json::to_vec(inner).map_err(|_| {
            DropError::InvalidInput("failed to serialize inner payload".to_owned())
        })?);
    if header.len() > MAX_INNER_HEADER_BYTES {
        return Err(DropError::InvalidInput(
            "inner header exceeds 64 KiB".to_owned(),
        ));
    }
    let estimated_ct = 4usize
        .saturating_add(header.len())
        .saturating_add(content.len())
        .saturating_add(16);
    if estimated_ct > DROP_MAX_TOTAL_BYTES
        || estimated_ct.div_ceil(DROP_MAX_CHUNK_BYTES) > DROP_MAX_PARTS
    {
        return Err(DropError::ChunkError(format!(
            "encoded drop exceeds maximum ({DROP_MAX_TOTAL_BYTES} bytes / {DROP_MAX_PARTS} parts)"
        )));
    }
    let header_len = u32::try_from(header.len())
        .map_err(|_| DropError::InvalidInput("inner header too large".to_owned()))?;
    let mut pt = Zeroizing::new(Vec::with_capacity(4 + header.len() + content.len()));
    pt.extend_from_slice(&header_len.to_be_bytes());
    pt.extend_from_slice(&header);
    pt.extend_from_slice(content);
    Ok(pt)
}

fn decode_plaintext_frame(pt: &[u8]) -> Result<(DropInnerPayload, Zeroizing<Vec<u8>>)> {
    if pt.len() < 4 {
        return Err(DropError::InvalidInput(
            "truncated plaintext frame".to_owned(),
        ));
    }
    let header_len = u32::from_be_bytes([pt[0], pt[1], pt[2], pt[3]]) as usize;
    if header_len == 0 || header_len > MAX_INNER_HEADER_BYTES || 4 + header_len > pt.len() {
        return Err(DropError::InvalidInput(
            "invalid inner header length".to_owned(),
        ));
    }
    let header_bytes = &pt[4..4 + header_len];
    let _ = parse_strict_json(header_bytes)
        .map_err(|e| DropError::InvalidInput(format!("invalid inner JSON: {e}")))?;
    let inner: DropInnerPayload = serde_json::from_slice(header_bytes)
        .map_err(|_| DropError::InvalidInput("inner payload schema mismatch".to_owned()))?;
    Ok((inner, Zeroizing::new(pt[4 + header_len..].to_vec())))
}

pub fn seal_drop(
    recipient_pub: &PublicKey,
    recipient_kid: &str,
    aad: DropAad,
    inner: &DropInnerPayload,
    content: &[u8],
    now_unix: i64,
) -> Result<(DropEnvelope, Vec<DropPart>)> {
    let aad_bytes = aad.canonical_bytes()?;
    if !ct_equals_str(&aad.enc_kid, recipient_kid) {
        return Err(DropError::InvalidKey(
            "AAD enc_kid does not match recipient key".to_owned(),
        ));
    }
    if aad.expires_at_unix <= now_unix {
        return Err(DropError::Expired);
    }
    if aad.expires_at_unix.saturating_sub(now_unix) > MAX_DROP_TTL_SEC {
        return Err(DropError::InvalidAad(
            "TTL exceeds 14-day maximum".to_owned(),
        ));
    }
    if inner.workspace != aad.workspace
        || inner.sender_device_id != aad.sender_device_id
        || inner.event_id != aad.event_id
    {
        return Err(DropError::InvalidAad(
            "inner payload fields do not match AAD".to_owned(),
        ));
    }
    let aad_sha256 = sha256_hex(&aad_bytes);
    if !ct_equals_str(&inner.aad_sha256, &aad_sha256) {
        return Err(DropError::InvalidAad(
            "inner aad_sha256 does not bind to envelope AAD".to_owned(),
        ));
    }
    if !ct_equals_str(&sha256_hex(content), &inner.content_sha256) {
        return Err(DropError::InvalidInput(
            "content SHA-256 does not match inner payload".to_owned(),
        ));
    }

    let pt = encode_plaintext_frame(inner, content)?;
    let (enc, ciphertext) = seal_base_single_shot(
        AeadSuite::Aes256Gcm,
        recipient_pub,
        DROP_HPKE_INFO,
        &aad_bytes,
        &pt,
    )?;
    let ciphertext_sha256 = sha256_hex(&ciphertext);
    let total_ciphertext_bytes = ciphertext.len();
    let (part_metas, parts) = split_ciphertext_parts(&ciphertext);
    let envelope = DropEnvelope {
        version: DROP_ENVELOPE_VERSION.to_owned(),
        aad,
        enc_b64url: b64url_encode(&enc),
        total_ciphertext_bytes,
        ciphertext_sha256,
        parts: part_metas,
    };
    Ok((envelope, parts))
}

pub fn open_drop(
    keypair: &HpkeKeypair,
    envelope: &DropEnvelope,
    parts: &[DropPart],
    expected: &ExpectedDropContext,
    sender_pubkey: &VerifyingKey,
    now_unix: i64,
) -> Result<(DropInnerPayload, Vec<u8>)> {
    if envelope.version != DROP_ENVELOPE_VERSION {
        return Err(DropError::InvalidInput(
            "unsupported drop envelope version".to_owned(),
        ));
    }
    let aad_bytes = envelope.aad.canonical_bytes()?;
    if !ct_equals_str(&envelope.aad.tenant, &expected.tenant)
        || !ct_equals_str(&envelope.aad.target_node_id, &expected.target_node_id)
    {
        return Err(DropError::InvalidAad(
            "drop tenant or target_node_id mismatch".to_owned(),
        ));
    }
    if !ct_equals_str(&envelope.aad.enc_kid, keypair.enc_kid())
        || envelope.aad.enrollment_gen != keypair.enrollment_gen()
    {
        return Err(DropError::InvalidKey(
            "drop enc_kid or enrollment_gen mismatch".to_owned(),
        ));
    }
    if now_unix >= envelope.aad.expires_at_unix {
        return Err(DropError::Expired);
    }
    if envelope.aad.expires_at_unix.saturating_sub(now_unix) > MAX_DROP_TTL_SEC {
        return Err(DropError::InvalidAad(
            "envelope TTL exceeds 14-day maximum".to_owned(),
        ));
    }
    validate_drop_metadata(envelope)?;

    let ciphertext = reassemble_and_verify_parts(
        &envelope.parts,
        parts,
        envelope.total_ciphertext_bytes,
        &envelope.ciphertext_sha256,
    )?;
    let enc = b64url_decode(&envelope.enc_b64url)
        .map_err(|_| DropError::InvalidInput("invalid enc base64url".to_owned()))?;
    let pt = open_base_single_shot(
        AeadSuite::Aes256Gcm,
        &enc,
        keypair.secret_key(),
        DROP_HPKE_INFO,
        &aad_bytes,
        &ciphertext,
    )?;
    let (inner, content) = decode_plaintext_frame(&pt)?;
    if inner.workspace != envelope.aad.workspace
        || inner.sender_device_id != envelope.aad.sender_device_id
        || inner.event_id != envelope.aad.event_id
    {
        return Err(DropError::InvalidAad(
            "decrypted inner payload does not match AAD".to_owned(),
        ));
    }
    if !ct_equals_str(&inner.aad_sha256, &sha256_hex(&aad_bytes)) {
        return Err(DropError::InvalidAad(
            "decrypted inner aad_sha256 does not match envelope AAD (re-seal rejected)".to_owned(),
        ));
    }
    if !ct_equals_str(&sha256_hex(&content), &inner.content_sha256) {
        return Err(DropError::InvalidInput(
            "decrypted content SHA-256 mismatch".to_owned(),
        ));
    }
    verify_inner_signature(&inner, sender_pubkey)?;
    Ok((inner, content.to_vec()))
}
