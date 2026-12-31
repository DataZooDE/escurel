use std::fmt;

use datazoo_link_core::{
    PAIRING_LINK_V3_COMPANION_REFUSAL_MESSAGE, PairingLinkV3Options, PairingPurpose, PairingString,
    format_pairing_string, parse_pairing_link_v3, parse_pairing_string,
    trim_wrapping_chat_punctuation,
};

use crate::errors::{AdapterError, Result};

pub const PAIR_URI_PREFIX_ESCUREL: &str = "escurel-pair://v2?";
pub const EPL_PAIR_PREFIX: &str = "epl-pair://v2?";
const MAX_PAIRING_URI_BYTES: usize = 4096;

/// Parsed node-enrollment pairing link accepting both `v=3` (`https://<origin>/pair#v=3&purpose=escurel.node&...`)
/// and legacy `escurel-pair://v2?...` / `epl-pair://v2?...` during the N+1 compatibility window.
///
/// The single-use code/secret inside `pairing` is redacted in [`fmt::Debug`] and zeroized on drop.
#[derive(Clone, PartialEq, Eq)]
pub struct NodePairingInput {
    /// Decoded and validated pairing credentials ready for `PairingClient`.
    pub pairing: PairingString,
    /// Canonical ASCII / punycode host (+ `:port` when non-default) for prominent display.
    pub display_host: String,
    /// Server-assigned pairing ID from `v=3` (`id=`), verified against `/pair/claim` response.
    pub expected_pairing_id: Option<String>,
    /// Unix expiry timestamp from `v=3` (`exp=`), if present.
    pub expires_at_unix: Option<u64>,
    /// Untrusted workspace display hint from `v=3` (`ws=`), if present.
    pub workspace_hint: Option<String>,
    /// Sanitized untrusted display label from `v=3` (`name=`), if present.
    pub name_hint: Option<String>,
    /// Pairing URI format version (`2` for legacy `escurel-pair://v2`, `3` for `https://<origin>/pair#v=3`).
    pub format_version: u8,
}

impl fmt::Debug for NodePairingInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NodePairingInput")
            .field("pairing", &self.pairing)
            .field("display_host", &self.display_host)
            .field("expected_pairing_id", &self.expected_pairing_id)
            .field("expires_at_unix", &self.expires_at_unix)
            .field("workspace_hint", &self.workspace_hint)
            .field("name_hint", &self.name_hint)
            .field("format_version", &self.format_version)
            .finish()
    }
}

impl NodePairingInput {
    /// Formats the canonical `epl-pair://v2?...` string accepted by `datazoo-link-node::PairingClient`.
    pub fn to_pairing_client_string(&self) -> Result<String> {
        format_pairing_string(
            &self.pairing.gateway_origin,
            &self.pairing.code,
            &self.pairing.pair_secret_raw,
            &self.pairing.trust_root_thumbprint,
        )
        .map_err(|e| AdapterError::InvalidRequest(e.to_string()))
    }
}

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

fn display_host_from_origin(origin: &str) -> String {
    origin
        .split_once("://")
        .map_or(origin, |(_, rest)| rest)
        .split('/')
        .next()
        .unwrap_or(origin)
        .to_owned()
}

/// Parses any N+1 node-enrollment pairing link for Desktop / CLI:
/// - `https://<origin>/pair#v=3&purpose=escurel.node&...` (strict `v=3` grammar)
/// - `escurel-pair://v2?...` and `epl-pair://v2?...` (legacy N+1 reader compatibility)
///
/// Politely refuses `escurel.companion` (`v=3`) and legacy `escurel://pair?...` links
/// without consuming `c`, rejects legacy bearer `token=`, and emits clear update guidance
/// on unknown `v` or `purpose`.
pub fn parse_node_pairing_input(
    raw: &str,
    allow_insecure_loopback: bool,
) -> Result<NodePairingInput> {
    let trimmed =
        trim_wrapping_chat_punctuation(raw).map_err(|e| AdapterError::InvalidRequest(e.message))?;
    if trimmed.is_empty() {
        return Err(AdapterError::InvalidRequest(
            "pairing URI must not be empty".to_owned(),
        ));
    }
    if trimmed.len() > MAX_PAIRING_URI_BYTES {
        return Err(AdapterError::InvalidRequest(
            "pairing URI exceeds maximum allowed length (4096 bytes)".to_owned(),
        ));
    }

    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("escurel://pair?") || lower.starts_with("escurel://pair/?") {
        return Err(AdapterError::InvalidRequest(
            PAIRING_LINK_V3_COMPANION_REFUSAL_MESSAGE.to_owned(),
        ));
    }

    if lower.starts_with("https://") || lower.starts_with("http://") {
        let v3 = parse_pairing_link_v3(
            trimmed,
            PairingLinkV3Options {
                allow_insecure_local_dev: allow_insecure_loopback,
            },
        )
        .map_err(|e| AdapterError::InvalidRequest(e.message))?;
        if v3.purpose == PairingPurpose::EscurelCompanion {
            return Err(AdapterError::InvalidRequest(
                PAIRING_LINK_V3_COMPANION_REFUSAL_MESSAGE.to_owned(),
            ));
        }
        let pairing = v3
            .to_node_pairing_string(allow_insecure_loopback)
            .map_err(|e| AdapterError::InvalidRequest(e.to_string()))?;
        return Ok(NodePairingInput {
            pairing,
            display_host: v3.display_host.clone(),
            expected_pairing_id: Some(v3.id.clone()),
            expires_at_unix: Some(v3.exp),
            workspace_hint: v3.workspace.clone(),
            name_hint: v3.name.clone(),
            format_version: 3,
        });
    }

    // Legacy `escurel-pair://v2?...` or `epl-pair://v2?...` reader path.
    let normalized = normalize_escurel_pairing_uri(trimmed)?;
    if let Some((_, query)) = normalized.split_once('?')
        && query.split('&').any(|seg| {
            seg.split('=')
                .next()
                .is_some_and(|k| datazoo_link_core::url_decode(k).eq_ignore_ascii_case("token"))
        })
    {
        return Err(AdapterError::InvalidRequest(
            "permanent bearer token pairing links are rejected; generate a fresh single-use pairing link"
                .to_owned(),
        ));
    }
    let pairing = parse_pairing_string(&normalized, allow_insecure_loopback)
        .map_err(|e| AdapterError::InvalidRequest(e.to_string()))?;
    let display_host = display_host_from_origin(&pairing.gateway_origin);
    Ok(NodePairingInput {
        pairing,
        display_host,
        expected_pairing_id: None,
        expires_at_unix: None,
        workspace_hint: None,
        name_hint: None,
        format_version: 2,
    })
}
