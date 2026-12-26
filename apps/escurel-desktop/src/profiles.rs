//! Pairing URI parser and persisted gateway profile store (`remote_gateways.json`).
//!
//! Compatible with `cli_bridge::RemoteGatewayProfile` while keeping all token values
//! redacted from `Debug` output and persisted files locked to `0600` on Unix.

use std::collections::HashMap;
use std::fmt;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::http_client::{validate_gateway_url, validate_workspace_segment};
use crate::outbox::write_atomic_0600;

/// Parsed `escurel://pair?...` deep link payload (token redacted in [`fmt::Debug`]).
#[derive(Clone, PartialEq, Eq)]
pub struct PairUri {
    pub url: String,
    pub workspace: String,
    pub token: String,
    pub label: String,
    pub token_id: Option<String>,
}

impl fmt::Debug for PairUri {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PairUri")
            .field("url", &self.url)
            .field("workspace", &self.workspace)
            .field("token", &"[REDACTED]")
            .field("label", &self.label)
            .field("token_id", &self.token_id)
            .finish()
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

/// Parse and strictly validate an `escurel://pair?url=...&ws=...&token=...&name=...(&id=...)` URI.
pub fn parse_pair_uri(raw: &str) -> Result<PairUri, String> {
    if raw.chars().any(char::is_control) {
        return Err("pair URI must not contain control characters".to_owned());
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("pair URI must not be empty".to_owned());
    }
    if trimmed.contains('#') {
        return Err("pair URI must not contain a fragment".to_owned());
    }

    let query = trimmed
        .strip_prefix("escurel://pair?")
        .or_else(|| trimmed.strip_prefix("escurel://pair/?"))
        .ok_or_else(|| "pair URI must start with escurel://pair?".to_owned())?;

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
    validate_workspace_segment(&workspace)?;

    let token = params
        .get("token")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "pair URI is missing required 'token' parameter".to_owned())?;
    if token.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("pair URI token must not contain whitespace or control characters".to_owned());
    }

    let label = params
        .get("name")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| workspace.clone());
    let token_id = params
        .get("id")
        .map(|s| s.trim().to_owned())
        .filter(|s| !s.is_empty());

    Ok(PairUri {
        url,
        workspace,
        token,
        label,
        token_id,
    })
}

fn validate_profile_record(mut profile: ProfileRecord) -> Result<ProfileRecord, String> {
    profile.name = profile.name.trim().to_owned();
    validate_workspace_segment(&profile.name)
        .map_err(|_| format!("invalid gateway profile name: {:?}", profile.name))?;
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
    fn parse_valid_pair_uri_with_and_without_id() {
        let uri = "escurel://pair?url=https%3A%2F%2Fgw.example.com%3A8443%2F&ws=team-a&token=esc_tok_secret_1&name=My%20Work%20Phone&id=tok_42";
        let parsed = parse_pair_uri(uri).expect("valid pair URI");
        assert_eq!(parsed.url, "https://gw.example.com:8443");
        assert_eq!(parsed.workspace, "team-a");
        assert_eq!(parsed.token, "esc_tok_secret_1");
        assert_eq!(parsed.label, "My Work Phone");
        assert_eq!(parsed.token_id.as_deref(), Some("tok_42"));

        let debug = format!("{parsed:?}");
        assert!(!debug.contains("esc_tok_secret_1"), "token leaked: {debug}");
        assert!(debug.contains("[REDACTED]"));

        let no_id = "escurel://pair?url=http%3A%2F%2F127.0.0.1%3A8787&ws=solo&token=abc+def&name=";
        let parsed2 = parse_pair_uri(no_id).expect("valid loopback URI without id");
        assert_eq!(parsed2.url, "http://127.0.0.1:8787");
        assert_eq!(parsed2.workspace, "solo");
        assert_eq!(parsed2.token, "abc+def");
        assert_eq!(parsed2.label, "solo");
        assert_eq!(parsed2.token_id, None);
    }

    #[test]
    fn parse_pair_uri_rejects_invalid_inputs() {
        assert!(parse_pair_uri("https://pair?url=https://a.com&ws=w&token=t").is_err());
        assert!(parse_pair_uri("escurel://other?url=https://a.com&ws=w&token=t").is_err());
        assert!(parse_pair_uri("escurel://pair?url=https://a.com&ws=w").is_err());
        assert!(parse_pair_uri("escurel://pair?url=https://a.com&token=t").is_err());
        assert!(parse_pair_uri("escurel://pair?url=https://a.com&ws=&token=t").is_err());
        assert!(parse_pair_uri("escurel://pair?url=http://evil.com&ws=w&token=t").is_err());
        assert!(parse_pair_uri("escurel://pair?url=https://a.com&ws=w&token=t%0Aline").is_err());
        assert!(parse_pair_uri("escurel://pair?url=https://a.com&ws=w&token=t\r\n").is_err());
        assert!(parse_pair_uri("escurel://pair?url=https://a.com&ws=w&token=t#frag").is_err());
        assert!(parse_pair_uri("escurel://pair?url=https://a.com&ws=w&token=t&name=%ZZ").is_err());
        assert!(parse_pair_uri("escurel://pair?url=https://a.com&ws=../bad&token=t").is_err());
        assert!(parse_pair_uri("escurel://pair?url=https://a.com&ws=w&token=a&token=b").is_err());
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
}
