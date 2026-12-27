use crate::errors::{AdapterError, Result};

pub const PAIR_URI_PREFIX_ESCUREL: &str = "escurel-pair://v2?";
pub const EPL_PAIR_PREFIX: &str = "epl-pair://v2?";
const MAX_PAIRING_URI_BYTES: usize = 4096;

/// Normalizes an Escurel pairing URI (`escurel-pair://v2?...` or `epl-pair://v2?...`)
/// into the `epl-pair://v2?...` prefix expected by `datazoo-link-core::parse_pairing_string`.
///
/// Fails closed on oversized URIs (> 4 KiB), any other scheme/version, empty query,
/// URL fragments (`#`), whitespace, or control characters, and preserves the query string verbatim.
pub fn normalize_escurel_pairing_uri(uri: &str) -> Result<String> {
    if uri.len() > MAX_PAIRING_URI_BYTES {
        return Err(AdapterError::InvalidRequest(
            "pairing URI exceeds maximum allowed length (4096 bytes)".to_owned(),
        ));
    }
    if uri.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(AdapterError::InvalidRequest(
            "pairing URI must not contain whitespace or control characters".to_owned(),
        ));
    }
    if uri.contains('#') {
        return Err(AdapterError::InvalidRequest(
            "pairing URI must not contain a fragment".to_owned(),
        ));
    }
    let query = if let Some(rest) = uri.strip_prefix(PAIR_URI_PREFIX_ESCUREL) {
        rest
    } else if let Some(rest) = uri.strip_prefix(EPL_PAIR_PREFIX) {
        rest
    } else {
        return Err(AdapterError::InvalidRequest(
            "unsupported pairing URI scheme; expected escurel-pair://v2? or epl-pair://v2?"
                .to_owned(),
        ));
    };
    if query.is_empty() {
        return Err(AdapterError::InvalidRequest(
            "pairing URI query string must not be empty".to_owned(),
        ));
    }
    Ok(format!("{EPL_PAIR_PREFIX}{query}"))
}
