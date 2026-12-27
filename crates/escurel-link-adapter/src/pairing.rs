use crate::errors::{AdapterError, Result};

pub const ESCUREL_PAIR_PREFIX: &str = "escurel-pair://v2?";
pub const EPL_PAIR_PREFIX: &str = "epl-pair://v2?";

/// Normalizes an Escurel pairing URI (`escurel-pair://v2?...` or `epl-pair://v2?...`)
/// into the `epl-pair://v2?...` prefix expected by `datazoo-link-core::parse_pairing_string`.
///
/// Fails closed on any other scheme/version, empty query, URL fragments (`#`),
/// whitespace, or ASCII control characters, and preserves the query string verbatim.
pub fn normalize_escurel_pairing_uri(uri: &str) -> Result<String> {
    if uri.bytes().any(|b| b <= 0x20 || b == 0x7f) {
        return Err(AdapterError::InvalidRequest(
            "pairing URI must not contain whitespace or control characters".to_owned(),
        ));
    }
    if uri.contains('#') {
        return Err(AdapterError::InvalidRequest(
            "pairing URI must not contain a fragment".to_owned(),
        ));
    }
    let query = if let Some(rest) = uri.strip_prefix(ESCUREL_PAIR_PREFIX) {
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
