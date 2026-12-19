//! Lossless `config.toml` model preserving unknown server and user keys.

use std::collections::BTreeMap;

use serde::ser::SerializeMap as _;
use serde::{Deserialize, Serialize, Serializer};

/// Default HTTP bind address when `ESCUREL_MODE=local`.
pub const DEFAULT_LOCAL_LISTEN_HTTP: &str = "127.0.0.1:8080";

/// Lossless representation of `config.toml` used by CLI and local resilience
/// preflight. Unknown root keys and sections (`[storage]`, `[retrieval]`,
/// `[observability]`, `[ingest]`, `[mirror]`, etc.) are preserved in `extra`.
#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
pub struct LocalConfig {
    #[serde(default)]
    pub server: ServerSection,
    #[serde(default)]
    pub embedding: EmbeddingSection,
    #[serde(default)]
    pub auth: AuthSection,
    #[serde(default)]
    pub workspaces: BTreeMap<String, WorkspaceSection>,
    #[serde(flatten)]
    pub extra: toml::Table,
}

#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
pub struct ServerSection {
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub data_dir: Option<String>,
    #[serde(default, alias = "listen")]
    pub listen_http: Option<String>,
    #[serde(default)]
    pub allow_non_loopback: Option<bool>,
    #[serde(default)]
    pub default_workspace: Option<String>,
    #[serde(default)]
    pub log_format: Option<String>,
    #[serde(flatten)]
    pub extra: toml::Table,
}

#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
pub struct EmbeddingSection {
    #[serde(default)]
    pub provider: Option<String>,
    #[serde(default)]
    pub model: Option<String>,
    #[serde(default)]
    pub reembed_confirm_threshold: Option<u64>,
    #[serde(default)]
    pub confirm_reembed: Option<bool>,
    #[serde(flatten)]
    pub extra: toml::Table,
}

#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
pub struct AuthSection {
    #[serde(default)]
    pub local_token_file: Option<String>,
    #[serde(flatten)]
    pub extra: toml::Table,
}

#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
pub struct WorkspaceSection {
    #[serde(default)]
    pub pack: Option<String>,
    #[serde(default)]
    pub seed_dir: Option<String>,
    #[serde(default)]
    pub sync: Option<SyncSection>,
    #[serde(flatten)]
    pub extra: toml::Table,
}

#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
pub struct SyncSection {
    #[serde(default)]
    pub kind: Option<String>,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub client_id: Option<String>,
    #[serde(default)]
    pub debounce_ms: Option<u64>,
    #[serde(default)]
    pub ignore: Option<Vec<String>>,
    #[serde(flatten)]
    pub extra: toml::Table,
}

fn is_toml_table_like(val: &toml::Value) -> bool {
    match val {
        toml::Value::Table(_) => true,
        toml::Value::Array(items) => items.iter().any(|v| matches!(v, toml::Value::Table(_))),
        _ => false,
    }
}

fn emit_opt<S: serde::ser::SerializeMap, V: Serialize>(
    map: &mut S,
    key: &str,
    val: &Option<V>,
) -> Result<(), S::Error> {
    if let Some(v) = val {
        map.serialize_entry(key, v)?;
    }
    Ok(())
}

fn emit_extra<S: serde::ser::SerializeMap>(
    map: &mut S,
    extra: &toml::Table,
    tables_pass: bool,
) -> Result<(), S::Error> {
    for (k, v) in extra {
        if is_toml_table_like(v) == tables_pass {
            map.serialize_entry(k, v)?;
        }
    }
    Ok(())
}

impl Serialize for LocalConfig {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        // TOML requires all root scalar keys before any `[table]` headers.
        emit_extra(&mut map, &self.extra, false)?;
        map.serialize_entry("server", &self.server)?;
        map.serialize_entry("embedding", &self.embedding)?;
        if !self.auth.is_empty() {
            map.serialize_entry("auth", &self.auth)?;
        }
        map.serialize_entry("workspaces", &self.workspaces)?;
        emit_extra(&mut map, &self.extra, true)?;
        map.end()
    }
}

impl AuthSection {
    fn is_empty(&self) -> bool {
        self.local_token_file.is_none() && self.extra.is_empty()
    }
}

impl Serialize for ServerSection {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        emit_opt(&mut map, "mode", &self.mode)?;
        emit_opt(&mut map, "data_dir", &self.data_dir)?;
        emit_opt(&mut map, "listen_http", &self.listen_http)?;
        emit_opt(&mut map, "allow_non_loopback", &self.allow_non_loopback)?;
        emit_opt(&mut map, "default_workspace", &self.default_workspace)?;
        emit_opt(&mut map, "log_format", &self.log_format)?;
        emit_extra(&mut map, &self.extra, false)?;
        emit_extra(&mut map, &self.extra, true)?;
        map.end()
    }
}

impl Serialize for EmbeddingSection {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        emit_opt(&mut map, "provider", &self.provider)?;
        emit_opt(&mut map, "model", &self.model)?;
        emit_opt(
            &mut map,
            "reembed_confirm_threshold",
            &self.reembed_confirm_threshold,
        )?;
        emit_opt(&mut map, "confirm_reembed", &self.confirm_reembed)?;
        emit_extra(&mut map, &self.extra, false)?;
        emit_extra(&mut map, &self.extra, true)?;
        map.end()
    }
}

impl Serialize for AuthSection {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        emit_opt(&mut map, "local_token_file", &self.local_token_file)?;
        emit_extra(&mut map, &self.extra, false)?;
        emit_extra(&mut map, &self.extra, true)?;
        map.end()
    }
}

impl Serialize for WorkspaceSection {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        emit_opt(&mut map, "pack", &self.pack)?;
        emit_opt(&mut map, "seed_dir", &self.seed_dir)?;
        emit_extra(&mut map, &self.extra, false)?;
        emit_opt(&mut map, "sync", &self.sync)?;
        emit_extra(&mut map, &self.extra, true)?;
        map.end()
    }
}

impl Serialize for SyncSection {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        emit_opt(&mut map, "kind", &self.kind)?;
        emit_opt(&mut map, "path", &self.path)?;
        emit_opt(&mut map, "folder", &self.folder)?;
        emit_opt(&mut map, "mode", &self.mode)?;
        emit_opt(&mut map, "client_id", &self.client_id)?;
        emit_opt(&mut map, "debounce_ms", &self.debounce_ms)?;
        emit_opt(&mut map, "ignore", &self.ignore)?;
        emit_extra(&mut map, &self.extra, false)?;
        emit_extra(&mut map, &self.extra, true)?;
        map.end()
    }
}

impl LocalConfig {
    /// Parse a `config.toml` document while preserving unknown keys and sections.
    pub fn from_toml_str(raw: &str) -> Result<Self, toml::de::Error> {
        toml::from_str(raw)
    }

    /// Render to pretty TOML while preserving all unknown keys and sections.
    pub fn to_toml_pretty(&self) -> Result<String, toml::ser::Error> {
        toml::to_string_pretty(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lossless_config_roundtrip_preserves_server_only_and_sync_fields() {
        let raw = r#"
custom_root_flag = true

[server]
mode = "local"
data_dir = "/tmp/escurel-data"
listen_http = "127.0.0.1:8080"
default_workspace = "personal"
rebuild_index_on_boot = "if-missing"
version = "1.2.3"

[embedding]
provider = "openai"
model = "text-embedding-3-small"
dim = 1536
device = "cpu"
reembed_confirm_threshold = 250

[auth]
local_token_file = "/tmp/escurel-data/token"
oidc_issuer = "https://auth.example.com"
oidc_audience = "escurel"

[storage]
backend = "s3"
s3_bucket = "my-bucket"

[retrieval]
rerank = "bge"
two_pass = true
coarse_dim = 256

[observability]
metrics_listen = "127.0.0.1:9090"

[ingest]
contextualize = "structural"

[mirror]
mode = "peer"

[workspaces.personal]
pack = "personal-kb"
custom_ws_note = "keep-me"

[workspaces.personal.sync]
kind = "local_folder"
path = "/tmp/OneDrive"
debounce_ms = 750
ignore = [".obsidian/**", "*.tmp"]
extra_sync_opt = "preserved"
"#;

        let mut cfg = LocalConfig::from_toml_str(raw).unwrap();
        cfg.workspaces.insert(
            "work".to_owned(),
            WorkspaceSection {
                pack: Some("project-memory".to_owned()),
                ..Default::default()
            },
        );
        let serialized = cfg.to_toml_pretty().unwrap();
        let reparsed: toml::Value = toml::from_str(&serialized).unwrap();

        assert_eq!(reparsed["custom_root_flag"].as_bool(), Some(true));
        assert_eq!(
            reparsed["server"]["rebuild_index_on_boot"].as_str(),
            Some("if-missing")
        );
        assert_eq!(reparsed["server"]["version"].as_str(), Some("1.2.3"));
        assert_eq!(reparsed["embedding"]["dim"].as_integer(), Some(1536));
        assert_eq!(reparsed["embedding"]["device"].as_str(), Some("cpu"));
        assert_eq!(
            reparsed["auth"]["oidc_issuer"].as_str(),
            Some("https://auth.example.com")
        );
        assert_eq!(reparsed["storage"]["s3_bucket"].as_str(), Some("my-bucket"));
        assert_eq!(reparsed["retrieval"]["rerank"].as_str(), Some("bge"));
        assert_eq!(reparsed["retrieval"]["two_pass"].as_bool(), Some(true));
        assert_eq!(
            reparsed["observability"]["metrics_listen"].as_str(),
            Some("127.0.0.1:9090")
        );
        assert_eq!(
            reparsed["ingest"]["contextualize"].as_str(),
            Some("structural")
        );
        assert_eq!(reparsed["mirror"]["mode"].as_str(), Some("peer"));
        assert_eq!(
            reparsed["workspaces"]["personal"]["custom_ws_note"].as_str(),
            Some("keep-me")
        );
        assert_eq!(
            reparsed["workspaces"]["personal"]["sync"]["debounce_ms"].as_integer(),
            Some(750)
        );
        assert_eq!(
            reparsed["workspaces"]["personal"]["sync"]["extra_sync_opt"].as_str(),
            Some("preserved")
        );
        assert_eq!(
            reparsed["workspaces"]["personal"]["sync"]["ignore"][0].as_str(),
            Some(".obsidian/**")
        );
    }
}
