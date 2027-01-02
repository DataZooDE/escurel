//! Pairing URI parser and persisted gateway profile store (`remote_gateways.json`).
//!
//! Compatible with `cli_bridge::RemoteGatewayProfile` while keeping all token values
//! redacted from `Debug` output and persisted files locked to `0600` on Unix.

use std::collections::HashMap;
use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use datazoo_link_core::{
    PAIRING_LINK_V3_NODE_ON_PHONE_MESSAGE, PairingLinkV3Options, PairingPurpose,
    parse_pairing_link_v3, trim_wrapping_chat_punctuation,
};
use serde::{Deserialize, Serialize};
use zeroize::Zeroize as _;

use crate::http_client::{validate_gateway_url, validate_workspace_segment};
use crate::outbox::{path_lock, write_atomic_0600};

/// Shared process-wide lock protecting `remote_gateways.json` read-modify-write cycles.
pub(crate) fn profile_store_lock(data_dir: &Path) -> Arc<Mutex<()>> {
    path_lock(data_dir)
}

/// Parsed companion pairing deep link payload (`v=3` `escurel.companion` or legacy `escurel://pair?...`).
/// The single-use pairing code is redacted in [`fmt::Debug`] and zeroized on [`Drop`].
#[derive(Clone, PartialEq, Eq)]
pub struct PairUri {
    pub url: String,
    pub workspace: String,
    pub code: String,
    pub expires_at_unix: Option<u64>,
    pub label: String,
    pub pairing_id: Option<String>,
    /// Optional SHA-256 hex thumbprint of the owner's Ed25519 receipt-signing key (`ok=`).
    pub owner_key_thumbprint: Option<String>,
}

impl Drop for PairUri {
    fn drop(&mut self) {
        self.code.zeroize();
    }
}

impl fmt::Debug for PairUri {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PairUri")
            .field("url", &self.url)
            .field("workspace", &self.workspace)
            .field("code", &"[REDACTED]")
            .field("expires_at_unix", &self.expires_at_unix)
            .field("label", &self.label)
            .field("pairing_id", &self.pairing_id)
            .field("owner_key_thumbprint", &self.owner_key_thumbprint)
            .finish()
    }
}

/// Secret-free preview shown in the plain-language pairing confirmation dialog.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PairPreview {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub preview_id: Option<String>,
    pub url: String,
    pub host: String,
    pub workspace: String,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub pairing_id: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub expires_at_unix: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner_key_thumbprint: Option<String>,
    pub is_expired: bool,
}

/// Remove Unicode bidi/format/invisible/control characters and cap display label length.
pub(crate) fn sanitize_pair_label(raw: &str) -> String {
    raw.chars()
        .filter(|&c| {
            !c.is_control()
                && !matches!(
                    c,
                    '\u{00AD}'
                        | '\u{061C}'
                        | '\u{200B}'..='\u{200F}'
                        | '\u{2028}'..='\u{202E}'
                        | '\u{2060}'..='\u{2064}'
                        | '\u{2066}'..='\u{2069}'
                        | '\u{FEFF}'
                )
        })
        .collect::<String>()
        .trim()
        .chars()
        .take(64)
        .collect()
}

impl PairUri {
    /// Build a secret-free [`PairPreview`] safe to send to the WebView confirmation modal.
    #[must_use]
    pub fn preview(&self, now_unix: u64) -> PairPreview {
        let host = self
            .url
            .split_once("://")
            .map_or(self.url.as_str(), |(_, rest)| rest)
            .split('/')
            .next()
            .unwrap_or(&self.url)
            .to_owned();
        let is_expired = self
            .expires_at_unix
            .is_some_and(|exp| exp == 0 || now_unix >= exp);
        PairPreview {
            preview_id: None,
            url: self.url.clone(),
            host,
            workspace: self.workspace.clone(),
            label: self.label.clone(),
            pairing_id: self.pairing_id.clone(),
            expires_at_unix: self.expires_at_unix,
            owner_key_thumbprint: self.owner_key_thumbprint.clone(),
            is_expired,
        }
    }
}

/// Persisted remote gateway profile compatible with `cli_bridge::RemoteGatewayProfile`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProfileRecord {
    pub name: String,
    pub url: String,
    #[serde(default)]
    pub workspace: Option<String>,
    #[serde(default)]
    pub token_file: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_node: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub owner_signing_pubkey_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hpke_public_key_b64: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hpke_thumbprint: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub expires_at_unix: Option<u64>,
    #[serde(default)]
    pub refresh_supported: bool,
}

/// Atomic disk-backed store for `<data_dir>/remote_gateways.json` (`0600` on Unix).
#[derive(Debug, Clone)]
pub struct ProfileStore {
    data_dir: PathBuf,
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn percent_decode_strict(raw: &str) -> Result<String, String> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err("truncated percent-escape in pair URI".to_owned());
            }
            let hi = hex_val(bytes[i + 1])
                .ok_or_else(|| "invalid percent-escape in pair URI".to_owned())?;
            let lo = hex_val(bytes[i + 2])
                .ok_or_else(|| "invalid percent-escape in pair URI".to_owned())?;
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let decoded =
        String::from_utf8(out).map_err(|_| "pair URI parameter is not valid UTF-8".to_owned())?;
    if decoded.chars().any(char::is_control) {
        return Err("pair URI must not contain control characters".to_owned());
    }
    Ok(decoded)
}

/// Parse and strictly validate a companion pairing link:
/// - `https://<origin>/pair#v=3&purpose=escurel.companion&...` (strict `v=3`, `https://` only)
/// - `escurel://pair?url=...&ws=...&code=...&name=...(&id=...&exp=...&ok=...)` (legacy N+1 reader)
///
/// Legacy permanent bearer `token=` parameters are unconditionally rejected.
/// `escurel.node` (`v=3`) and `escurel-pair://v2` desktop links are refused without claiming `c`/`k`.
pub fn parse_pair_uri(raw: &str) -> Result<PairUri, String> {
    parse_pair_uri_with_options(raw, false)
}

/// Same as [`parse_pair_uri`], with explicit local dev / E2E opt-in allowing `http://127.0.0.1`
/// for `v=3` links. Must remain `false` in production builds.
pub fn parse_pair_uri_with_options(
    raw: &str,
    allow_insecure_local_dev: bool,
) -> Result<PairUri, String> {
    if raw.chars().any(char::is_control) {
        return Err("pair URI must not contain control characters".to_owned());
    }
    let trimmed = trim_wrapping_chat_punctuation(raw).map_err(|e| e.message)?;
    if trimmed.is_empty() {
        return Err("pair URI must not be empty".to_owned());
    }

    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("escurel-pair://") || lower.starts_with("epl-pair://") {
        return Err(PAIRING_LINK_V3_NODE_ON_PHONE_MESSAGE.to_owned());
    }

    if lower.starts_with("https://") || lower.starts_with("http://") {
        let v3 = parse_pairing_link_v3(
            trimmed,
            PairingLinkV3Options {
                allow_insecure_local_dev,
            },
        )
        .map_err(|e| e.message)?;
        if v3.purpose == PairingPurpose::EscurelNode {
            return Err(PAIRING_LINK_V3_NODE_ON_PHONE_MESSAGE.to_owned());
        }
        let workspace = v3
            .workspace
            .clone()
            .unwrap_or_else(|| "personal".to_owned());
        validate_workspace_segment(&workspace)?;
        let label = v3
            .name
            .clone()
            .unwrap_or_else(|| sanitize_pair_label(&workspace));
        return Ok(PairUri {
            url: v3.origin.clone(),
            workspace,
            code: v3.code.clone(),
            expires_at_unix: Some(v3.exp),
            label,
            pairing_id: Some(v3.id.clone()),
            owner_key_thumbprint: v3.owner_key_pin.clone(),
        });
    }

    if trimmed.contains('#') {
        return Err("pair URI must not contain a fragment".to_owned());
    }

    let query = if lower.starts_with("escurel://pair?") {
        &trimmed["escurel://pair?".len()..]
    } else if lower.starts_with("escurel://pair/?") {
        &trimmed["escurel://pair/?".len()..]
    } else {
        return Err(
            "pair URI must start with escurel://pair? or https://<origin>/pair#v=3&".to_owned(),
        );
    };

    let mut params: HashMap<String, String> = HashMap::new();
    for pair in query.split('&') {
        if pair.is_empty() {
            continue;
        }
        let (raw_key, raw_val) = pair
            .split_once('=')
            .ok_or_else(|| "malformed query parameter in pair URI".to_owned())?;
        let key = percent_decode_strict(raw_key)?;
        let val = percent_decode_strict(raw_val)?;
        if params.insert(key.clone(), val).is_some() {
            return Err(format!("duplicate parameter {key:?} in pair URI"));
        }
    }

    if params.keys().any(|k| k.eq_ignore_ascii_case("token")) {
        return Err(
            "permanent bearer token pairing links are rejected; generate a fresh single-use QR code on your desktop"
                .to_owned(),
        );
    }

    let raw_url = params
        .get("url")
        .map(String::as_str)
        .ok_or_else(|| "pair URI is missing required 'url' parameter".to_owned())?;
    let url = validate_gateway_url(raw_url)?;

    let workspace = params
        .get("ws")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "pair URI is missing required 'ws' parameter".to_owned())?;
    if workspace == "*" || workspace.contains('*') {
        return Err("wildcard workspace grants are forbidden in pair URI".to_owned());
    }
    validate_workspace_segment(&workspace)?;

    let code = params
        .get("code")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "pair URI is missing required 'code' parameter".to_owned())?;
    if code.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("pair URI code must not contain whitespace or control characters".to_owned());
    }

    let expires_at_unix = match params
        .get("exp")
        .map(|s| s.trim())
        .filter(|s| !s.is_empty())
    {
        Some(raw_exp) => Some(
            raw_exp
                .parse::<u64>()
                .map_err(|_| "pair URI 'exp' parameter must be a Unix timestamp".to_owned())?,
        ),
        None => None,
    };

    let label = params
        .get("name")
        .map(|s| sanitize_pair_label(s))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| sanitize_pair_label(&workspace));
    let pairing_id = params
        .get("id")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    let owner_key_thumbprint = match params.get("ok") {
        Some(raw_fp) => {
            let fp = raw_fp.trim().to_ascii_lowercase();
            if fp.len() != 64 || !fp.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(
                    "pair URI 'ok' owner-key thumbprint must be 64 hex characters".to_owned(),
                );
            }
            Some(fp)
        }
        None => None,
    };

    Ok(PairUri {
        url,
        workspace,
        code,
        expires_at_unix,
        label,
        pairing_id,
        owner_key_thumbprint,
    })
}

/// Validate a remote gateway profile name so it can never inject path separators
/// or traversal segments into `<data_dir>/oauth-<profile>.json` or `token-<profile>.txt`.
pub fn validate_profile_name(name: &str) -> Result<(), String> {
    validate_workspace_segment(name).map_err(|_| format!("invalid gateway profile name: {name:?}"))
}

fn validate_profile_record(mut profile: ProfileRecord) -> Result<ProfileRecord, String> {
    profile.name = profile.name.trim().to_owned();
    validate_profile_name(&profile.name)?;
    profile.url = validate_gateway_url(&profile.url)?;
    profile.workspace = profile
        .workspace
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    if let Some(ref ws) = profile.workspace {
        validate_workspace_segment(ws)?;
    }
    profile.token_file = profile
        .token_file
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    if let Some(ref tf) = profile.token_file
        && tf.chars().any(char::is_control)
    {
        return Err("token file path must not contain control characters".to_owned());
    }
    profile.label = profile
        .label
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    if let Some(ref lbl) = profile.label
        && lbl.chars().any(char::is_control)
    {
        return Err("profile label must not contain control characters".to_owned());
    }
    profile.token_id = profile
        .token_id
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());
    if let Some(ref tid) = profile.token_id
        && tid.chars().any(char::is_control)
    {
        return Err("profile token_id must not contain control characters".to_owned());
    }
    Ok(profile)
}

impl ProfileStore {
    #[must_use]
    pub fn new(data_dir: PathBuf) -> Self {
        Self { data_dir }
    }

    #[must_use]
    pub fn path(&self) -> PathBuf {
        self.data_dir.join("remote_gateways.json")
    }

    pub fn load(&self) -> Result<Vec<ProfileRecord>, String> {
        let path = self.path();
        if !path.exists() {
            return Ok(Vec::new());
        }
        let raw = std::fs::read_to_string(&path)
            .map_err(|e| format!("failed to read remote_gateways.json: {e}"))?;
        if raw.trim().is_empty() {
            return Ok(Vec::new());
        }
        serde_json::from_str(&raw).map_err(|e| format!("invalid remote_gateways.json: {e}"))
    }

    pub fn save(&self, profiles: &[ProfileRecord]) -> Result<(), String> {
        let validated: Vec<ProfileRecord> = profiles
            .iter()
            .cloned()
            .map(validate_profile_record)
            .collect::<Result<_, _>>()?;
        let json = serde_json::to_vec_pretty(&validated)
            .map_err(|e| format!("failed to serialize remote_gateways.json: {e}"))?;
        write_atomic_0600(&self.path(), &json)
    }

    pub fn upsert(&self, profile: ProfileRecord) -> Result<Vec<ProfileRecord>, String> {
        let validated = validate_profile_record(profile)?;
        let mut profiles = self.load()?;
        if let Some(existing) = profiles.iter_mut().find(|p| p.name == validated.name) {
            *existing = validated;
        } else {
            profiles.push(validated);
        }
        self.save(&profiles)?;
        Ok(profiles)
    }

    pub fn remove(&self, name: &str) -> Result<bool, String> {
        let trimmed = name.trim();
        let mut profiles = self.load()?;
        let before = profiles.len();
        profiles.retain(|p| p.name != trimmed);
        let removed = profiles.len() < before;
        if removed {
            self.save(&profiles)?;
        }
        Ok(removed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cli_bridge::RemoteGatewayProfile;
    use tempfile::tempdir;

    #[test]
    fn parse_pair_uri_requires_single_use_code_and_rejects_permanent_bearer_token() {
        let legacy_bearer = "escurel://pair?url=https%3A%2F%2Fgw.example.com&ws=personal&token=perm_secret&name=Mac";
        assert!(
            parse_pair_uri(legacy_bearer).is_err(),
            "permanent bearer token= must be rejected in escurel://pair"
        );

        let valid = "escurel://pair?url=https%3A%2F%2Fgw.example.com%3A8443%2F&ws=team-a&code=one_time_code_1&name=Joachims%20MacBook&id=pair_42&exp=4102444800";
        let parsed = parse_pair_uri(valid).expect("valid single-use code pair URI");
        assert_eq!(parsed.url, "https://gw.example.com:8443");
        assert_eq!(parsed.workspace, "team-a");
        assert_eq!(parsed.label, "Joachims MacBook");
        let debug = format!("{parsed:?}");
        assert!(
            !debug.contains("one_time_code_1"),
            "pairing code leaked in Debug: {debug}"
        );
    }

    #[test]
    fn parse_valid_pair_uri_with_and_without_id() {
        let uri = "escurel://pair?url=https%3A%2F%2Fgw.example.com%3A8443%2F&ws=team-a&code=esc_code_secret_1&name=My%20Work%20Phone&id=pair_42&exp=4102444800";
        let parsed = parse_pair_uri(uri).expect("valid pair URI");
        assert_eq!(parsed.url, "https://gw.example.com:8443");
        assert_eq!(parsed.workspace, "team-a");
        assert_eq!(parsed.code, "esc_code_secret_1");
        assert_eq!(parsed.label, "My Work Phone");
        assert_eq!(parsed.pairing_id.as_deref(), Some("pair_42"));
        assert_eq!(parsed.expires_at_unix, Some(4_102_444_800));

        let preview = parsed.preview(1_700_000_000);
        assert_eq!(preview.host, "gw.example.com:8443");
        assert!(!preview.is_expired);
        assert!(parsed.preview(4_102_444_800).is_expired);
        let preview_json = serde_json::to_string(&preview).unwrap();
        assert!(!preview_json.contains("esc_code_secret_1"));

        let debug = format!("{parsed:?}");
        assert!(!debug.contains("esc_code_secret_1"), "code leaked: {debug}");
        assert!(debug.contains("[REDACTED]"));

        let no_id = "escurel://pair?url=http%3A%2F%2F127.0.0.1%3A8787&ws=solo&code=abc+def&name=";
        let parsed2 = parse_pair_uri(no_id).expect("valid loopback URI without id");
        assert_eq!(parsed2.url, "http://127.0.0.1:8787");
        assert_eq!(parsed2.workspace, "solo");
        assert_eq!(parsed2.code, "abc+def");
        assert_eq!(parsed2.label, "solo");
        assert_eq!(parsed2.pairing_id, None);
    }

    #[test]
    fn parse_pair_uri_rejects_invalid_inputs() {
        assert!(parse_pair_uri("https://pair?url=https://a.com&ws=w&code=c").is_err());
        assert!(parse_pair_uri("escurel://other?url=https://a.com&ws=w&code=c").is_err());
        assert!(parse_pair_uri("escurel://pair?url=https://a.com&ws=w").is_err());
        assert!(parse_pair_uri("escurel://pair?url=https://a.com&code=c").is_err());
        assert!(parse_pair_uri("escurel://pair?url=https://a.com&ws=&code=c").is_err());
        assert!(parse_pair_uri("escurel://pair?url=https://a.com&ws=*&code=c").is_err());
        assert!(parse_pair_uri("escurel://pair?url=http://evil.com&ws=w&code=c").is_err());
        assert!(parse_pair_uri("escurel://pair?url=https://a.com&ws=w&code=c%0Aline").is_err());
        assert!(parse_pair_uri("escurel://pair?url=https://a.com&ws=w&code=c\r\n").is_err());
        assert!(parse_pair_uri("escurel://pair?url=https://a.com&ws=w&code=c#frag").is_err());
        assert!(parse_pair_uri("escurel://pair?url=https://a.com&ws=w&code=c&name=%ZZ").is_err());
        assert!(parse_pair_uri("escurel://pair?url=https://a.com&ws=../bad&code=c").is_err());
        assert!(parse_pair_uri("escurel://pair?url=https://a.com&ws=w&code=a&code=b").is_err());
        assert!(parse_pair_uri("escurel://pair?url=https://a.com&ws=w&token=perm").is_err());
        assert!(parse_pair_uri("escurel://pair?url=https://a.com&ws=w&code=c&exp=abc").is_err());
    }

    #[test]
    fn parse_pair_uri_v3_companion_punycode_literal_plus_and_refusals() {
        let ok_pin = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let v3_uri = format!(
            "https://xn--bcher-kva.example:9443/pair#v=3&purpose=escurel.companion&id=pair_v3_1&c=COMP+SECRET+1&ok={ok_pin}&exp=4102444800&ws=work&name=Joachims%20Mac"
        );
        let parsed = parse_pair_uri(&v3_uri).expect("valid v3 companion URI");
        assert_eq!(parsed.url, "https://xn--bcher-kva.example:9443");
        assert_eq!(parsed.workspace, "work");
        assert_eq!(parsed.code, "COMP+SECRET+1");
        assert_eq!(parsed.label, "Joachims Mac");
        assert_eq!(parsed.pairing_id.as_deref(), Some("pair_v3_1"));
        assert_eq!(parsed.expires_at_unix, Some(4_102_444_800));
        assert_eq!(parsed.owner_key_thumbprint.as_deref(), Some(ok_pin));

        let preview = parsed.preview(1_700_000_000);
        assert_eq!(preview.host, "xn--bcher-kva.example:9443");
        assert_eq!(preview.owner_key_thumbprint.as_deref(), Some(ok_pin));
        assert!(!format!("{parsed:?}").contains("COMP+SECRET+1"));

        // escurel.node link on phone must be refused cleanly without leaking c or k.
        let k_pin = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAQ";
        let node_uri = format!(
            "https://gateway.escurel.io/pair#v=3&purpose=escurel.node&id=p1&c=NODE_SECRET_42&k={k_pin}&exp=4102444800"
        );
        let node_err = parse_pair_uri(&node_uri).unwrap_err();
        assert_eq!(node_err, PAIRING_LINK_V3_NODE_ON_PHONE_MESSAGE);
        assert!(!node_err.contains("NODE_SECRET_42"));
        assert!(!node_err.contains(k_pin));

        // Unknown version and unknown purpose yield clear update guidance.
        let v4_err = parse_pair_uri(&format!(
            "https://gateway.escurel.io/pair#v=4&purpose=escurel.companion&id=p1&c=abc&ok={ok_pin}&exp=4102444800"
        ))
        .unwrap_err();
        assert!(v4_err.contains("newer version of Escurel"), "got: {v4_err}");

        let unknown_purpose_err = parse_pair_uri(&format!(
            "https://gateway.escurel.io/pair#v=3&purpose=erpl.outpost&id=p1&c=abc&ok={ok_pin}&exp=4102444800"
        ))
        .unwrap_err();
        assert!(
            unknown_purpose_err.contains("newer version of Escurel"),
            "got: {unknown_purpose_err}"
        );

        // Plain http:// rejected by default, allowed ONLY for 127.0.0.1 under explicit local dev opt-in.
        let local_http = format!(
            "http://127.0.0.1:8787/pair#v=3&purpose=escurel.companion&id=p2&c=dev+code&ok={ok_pin}&exp=4102444800&ws=personal"
        );
        assert!(parse_pair_uri(&local_http).is_err());
        let local_parsed =
            parse_pair_uri_with_options(&local_http, true).expect("local dev loopback opt-in");
        assert_eq!(local_parsed.url, "http://127.0.0.1:8787");
        assert_eq!(local_parsed.code, "dev+code");

        // Legacy bearer token= rejected even inside v=3 fragment and with percent-encoding / uppercase in legacy URI.
        let bearer_v3 = format!(
            "https://gateway.escurel.io/pair#v=3&purpose=escurel.companion&id=p3&c=abc&ok={ok_pin}&exp=4102444800&token=perm_secret"
        );
        assert!(parse_pair_uri(&bearer_v3).is_err());
        assert!(
            parse_pair_uri(
                "escurel://pair?url=https%3A%2F%2Fgw.example.com&ws=personal&%74oken=perm"
            )
            .is_err()
        );
        assert!(
            parse_pair_uri(
                "escurel://pair?url=https%3A%2F%2Fgw.example.com&ws=personal&TOKEN=perm"
            )
            .is_err()
        );
    }

    #[test]
    fn sanitize_pair_label_strips_bidi_and_caps_length() {
        let evil = "My\u{202E}Laptop\u{200B} ".to_owned() + &"X".repeat(100);
        let parsed = parse_pair_uri(&format!(
            "escurel://pair?url=https%3A%2F%2Fgw.example.com&ws=personal&code=abc&name={}",
            evil.replace(' ', "%20")
        ))
        .unwrap();
        assert!(!parsed.label.contains('\u{202E}'));
        assert!(!parsed.label.contains('\u{200B}'));
        assert_eq!(parsed.label.chars().count(), 64);
    }

    #[test]
    fn profile_store_roundtrip_compat_and_mode_0600() {
        let dir = tempdir().unwrap();
        let store = ProfileStore::new(dir.path().to_path_buf());
        assert!(store.load().unwrap().is_empty());

        let record = ProfileRecord {
            name: "work".to_owned(),
            url: "https://gw.example.com/".to_owned(),
            workspace: Some("team".to_owned()),
            token_file: Some("/tmp/tok".to_owned()),
            label: Some("Work Gateway".to_owned()),
            token_id: Some("id-1".to_owned()),
            owner_node: None,
            owner_signing_pubkey_b64: None,
            hpke_public_key_b64: None,
            hpke_thumbprint: None,
            expires_at_unix: None,
            refresh_supported: false,
        };
        store.upsert(record).unwrap();

        let loaded = store.load().unwrap();
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].url, "https://gw.example.com");
        assert_eq!(loaded[0].label.as_deref(), Some("Work Gateway"));

        // Verify JSON compatibility with existing RemoteGatewayProfile.
        let raw = std::fs::read_to_string(store.path()).unwrap();
        let legacy: Vec<RemoteGatewayProfile> = serde_json::from_str(&raw).unwrap();
        assert_eq!(legacy.len(), 1);
        assert_eq!(legacy[0].name, "work");
        assert_eq!(legacy[0].workspace.as_deref(), Some("team"));

        // Verify legacy JSON (without label/token_id) loads into ProfileStore.
        let legacy_json = serde_json::to_string(&legacy).unwrap();
        std::fs::write(store.path(), legacy_json).unwrap();
        let reloaded = store.load().unwrap();
        assert_eq!(reloaded[0].label, None);
        assert_eq!(reloaded[0].token_id, None);

        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(store.path())
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o600);
        }

        assert!(store.remove("work").unwrap());
        assert!(!store.remove("work").unwrap());
        assert!(store.load().unwrap().is_empty());
    }

    #[test]
    fn parse_pair_uri_validates_owner_key_thumbprint_ok_param() {
        let valid_ok = "a".repeat(64);
        let uri = format!(
            "escurel://pair?url=https%3A%2F%2Fmac.ts.net&ws=personal&code=c1&name=Mac&ok={valid_ok}"
        );
        let parsed = parse_pair_uri(&uri).unwrap();
        assert_eq!(
            parsed.owner_key_thumbprint.as_deref(),
            Some(valid_ok.as_str())
        );
        assert_eq!(
            parsed.preview(100).owner_key_thumbprint.as_deref(),
            Some(valid_ok.as_str())
        );

        let bad_len = "escurel://pair?url=https%3A%2F%2Fmac.ts.net&ws=personal&code=c1&ok=abcd";
        assert!(parse_pair_uri(bad_len).is_err());

        let bad_hex = format!(
            "escurel://pair?url=https%3A%2F%2Fmac.ts.net&ws=personal&code=c1&ok={}",
            "z".repeat(64)
        );
        assert!(parse_pair_uri(&bad_hex).is_err());

        let empty_ok = "escurel://pair?url=https%3A%2F%2Fmac.ts.net&ws=personal&code=c1&ok=";
        assert!(parse_pair_uri(empty_ok).is_err());
    }

    #[test]
    fn parse_pair_uri_supports_v3_companion_preserves_punycode_and_refuses_node() {
        let valid_ok = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
        let valid_k = "XhG4MOzi6RfAb7j-5iRiVNZd6NYP3ixn7W21NH15RkI";
        let v3_comp = format!(
            "\"https://XN--BCHER-KVA.EXAMPLE:9443/pair#v=3&purpose=escurel.companion&id=comp_v3_1&c=secret+with+plus&ok={valid_ok}&exp=4102444800&ws=personal&name=My%20Mac\"."
        );
        let parsed = parse_pair_uri(&v3_comp).expect("valid v=3 companion link");
        assert_eq!(parsed.url, "https://xn--bcher-kva.example:9443");
        assert_eq!(parsed.workspace, "personal");
        assert_eq!(parsed.code, "secret+with+plus");
        assert_eq!(parsed.label, "My Mac");
        assert_eq!(parsed.pairing_id.as_deref(), Some("comp_v3_1"));
        assert_eq!(parsed.expires_at_unix, Some(4_102_444_800));
        assert_eq!(parsed.owner_key_thumbprint.as_deref(), Some(valid_ok));
        assert_eq!(
            parsed.preview(1_700_000_000).host,
            "xn--bcher-kva.example:9443"
        );
        assert!(!format!("{parsed:?}").contains("secret+with+plus"));

        // v=3 escurel.node MUST be refused on companion path with plain sign-in message (no c/k leak)
        let v3_node = format!(
            "https://gateway.escurel.io/pair#v=3&purpose=escurel.node&id=p1&c=NODE_SECRET&k={valid_k}&exp=4102444800"
        );
        let node_err = parse_pair_uri(&v3_node).unwrap_err();
        assert!(node_err.contains("Escurel Desktop"));
        assert!(!node_err.contains("NODE_SECRET"));
        assert!(!node_err.contains(valid_k));

        // http://127.0.0.1 rejected by default, accepted ONLY with explicit local dev opt-in
        let local_v3 = format!(
            "http://127.0.0.1:8787/pair#v=3&purpose=escurel.companion&id=comp_loc&c=loc_secret&ok={valid_ok}&exp=4102444800&ws=personal"
        );
        assert!(parse_pair_uri(&local_v3).is_err());
        let parsed_loc = parse_pair_uri_with_options(&local_v3, true)
            .expect("explicit local dev opt-in accepts http://127.0.0.1");
        assert_eq!(parsed_loc.url, "http://127.0.0.1:8787");
    }
}
