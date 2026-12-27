use datazoo_link_core::parse_strict_json;
use serde::{Deserialize, Serialize};

use crate::errors::{AdapterError, Result};

/// Hard maximum serialized size of any live SSE hint emitted on `channel: "events"`.
pub const MAX_SSE_HINT_BYTES: usize = 1024;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SseHint {
    pub resource: String,
    pub cursor: String,
    pub acl_epoch: String,
}

fn is_clean_field(s: &str) -> bool {
    !s.is_empty() && !s.bytes().any(|b| b < 0x20 || b == 0x7f)
}

/// Validates and encodes a compact `{resource, cursor, acl_epoch}` SSE hint `<= 1 KiB`.
pub fn encode_sse_hint(hint: &SseHint) -> Result<String> {
    if !is_clean_field(&hint.resource)
        || !is_clean_field(&hint.cursor)
        || !is_clean_field(&hint.acl_epoch)
    {
        return Err(AdapterError::InvalidRequest(
            "SSE hint fields must be non-empty and free of control characters".to_owned(),
        ));
    }
    let json = serde_json::to_string(hint)
        .map_err(|_| AdapterError::InvalidRequest("failed to encode SSE hint".to_owned()))?;
    if json.len() > MAX_SSE_HINT_BYTES {
        return Err(AdapterError::PayloadTooLarge(format!(
            "SSE hint exceeds {MAX_SSE_HINT_BYTES} byte limit ({} bytes)",
            json.len()
        )));
    }
    Ok(json)
}

/// Parses an SSE hint strictly (rejecting duplicate JSON keys, extra/payload fields,
/// control chars, and anything larger than `1 KiB`).
pub fn validate_sse_hint_bytes(bytes: &[u8]) -> Result<SseHint> {
    if bytes.len() > MAX_SSE_HINT_BYTES {
        return Err(AdapterError::PayloadTooLarge(format!(
            "SSE hint exceeds {MAX_SSE_HINT_BYTES} byte limit"
        )));
    }
    let val = parse_strict_json(bytes)
        .map_err(|e| AdapterError::InvalidRequest(format!("invalid SSE hint JSON: {e}")))?;
    let obj = val
        .as_object()
        .ok_or_else(|| AdapterError::InvalidRequest("SSE hint must be a JSON object".to_owned()))?;
    if obj.len() != 3 {
        return Err(AdapterError::InvalidRequest(
            "SSE hint must contain exactly resource, cursor, and acl_epoch".to_owned(),
        ));
    }
    let get_field = |k: &str| -> Result<String> {
        let s = obj
            .get(k)
            .and_then(datazoo_link_core::JsonValue::as_str)
            .ok_or_else(|| {
                AdapterError::InvalidRequest(format!("SSE hint missing string field '{k}'"))
            })?;
        if !is_clean_field(s) {
            return Err(AdapterError::InvalidRequest(format!(
                "SSE hint field '{k}' invalid"
            )));
        }
        Ok(s.to_owned())
    };
    Ok(SseHint {
        resource: get_field("resource")?,
        cursor: get_field("cursor")?,
        acl_epoch: get_field("acl_epoch")?,
    })
}
