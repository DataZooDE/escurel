//! Lossless `config.toml` model preserving unknown server and user keys.

use std::collections::BTreeMap;
use std::path::Path;

use serde::ser::SerializeMap as _;
use serde::{Deserialize, Serialize, Serializer};

use crate::paths::{EnvLookup, ProcessEnv, expand_tilde, paths_overlap, workspace_dir};

/// Default HTTP bind address when `ESCUREL_MODE=local`.
pub const DEFAULT_LOCAL_LISTEN_HTTP: &str = "127.0.0.1:8080";

/// Default background pull interval (seconds) for cloud peer sync.
pub const DEFAULT_PEER_SYNC_SECS: u64 = 30;

/// Default instance kinds mirrored by cloud peer sync when `sync.kinds` is omitted.
pub const DEFAULT_PEER_SYNC_KINDS: &[&str] = &[
    "note", "notes", "project", "projects", "decision", "meeting", "task", "person", "customer",
    "document", "report",
];

/// Canonicalized workspace `[workspaces.<name>.sync]` kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WorkspaceSyncKind {
    LocalFolder,
    OneDrive,
    GoogleDrive,
}

impl WorkspaceSyncKind {
    /// Parse and canonicalize `sync.kind` (`local_folder`, `onedrive`/`graph`, `gdrive`/`drive`).
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "local_folder" => Ok(Self::LocalFolder),
            "onedrive" | "graph" => Ok(Self::OneDrive),
            "gdrive" | "drive" => Ok(Self::GoogleDrive),
            other => Err(format!(
                "unsupported sync.kind `{other}`; expected `local_folder`, `onedrive`/`graph`, or `gdrive`/`drive`"
            )),
        }
    }

    /// Canonical string representation stored in `config.toml` and `/readyz`.
    #[must_use]
    pub const fn canonical(self) -> &'static str {
        match self {
            Self::LocalFolder => "local_folder",
            Self::OneDrive => "onedrive",
            Self::GoogleDrive => "gdrive",
        }
    }

    /// Cloud provider key used for OAuth token filenames (`<workspace>-<provider>.json`).
    #[must_use]
    pub const fn provider_name(self) -> Option<&'static str> {
        match self {
            Self::LocalFolder => None,
            Self::OneDrive => Some("onedrive"),
            Self::GoogleDrive => Some("gdrive"),
        }
    }

    /// `true` when this sync kind uses cloud peer sync (`PeerMirror`).
    #[must_use]
    pub const fn is_cloud_peer(self) -> bool {
        matches!(self, Self::OneDrive | Self::GoogleDrive)
    }
}

/// Default device identifier used for peer conflict copy filenames when
/// `sync.device_name` is omitted.
#[must_use]
pub fn default_device_name() -> String {
    for key in ["HOSTNAME", "COMPUTERNAME"] {
        if let Ok(val) = std::env::var(key) {
            let trimmed = val.trim();
            if !trimmed.is_empty() {
                return trimmed.to_owned();
            }
        }
    }
    "local-device".to_owned()
}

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
    pub runner: RunnerSection,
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
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub listen_explicit: Option<bool>,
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
    pub api_key_file: Option<String>,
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
pub struct RunnerSection {
    #[serde(default)]
    pub enabled: Option<bool>,
    #[serde(default)]
    pub default_harness: Option<String>,
    #[serde(default)]
    pub allowed_harnesses: Option<Vec<String>>,
    #[serde(default)]
    pub listen_http: Option<String>,
    #[serde(default)]
    pub poll_interval_secs: Option<u64>,
    #[serde(default)]
    pub workspace: Option<String>,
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
    pub folder_id: Option<String>,
    #[serde(default)]
    pub mode: Option<String>,
    #[serde(default)]
    pub client_id: Option<String>,
    #[serde(default)]
    pub device_name: Option<String>,
    #[serde(default)]
    pub sync_secs: Option<u64>,
    #[serde(default)]
    pub kinds: Option<Vec<String>>,
    #[serde(default)]
    pub device_code_url: Option<String>,
    #[serde(default)]
    pub token_url: Option<String>,
    #[serde(default)]
    pub api_base: Option<String>,
    #[serde(default)]
    pub debounce_ms: Option<u64>,
    #[serde(default)]
    pub ignore: Option<Vec<String>>,
    #[serde(flatten)]
    pub extra: toml::Table,
}

/// Validated, canonicalized workspace sync configuration shared across CLI and server.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValidatedWorkspaceSync {
    pub kind: WorkspaceSyncKind,
    pub path: Option<String>,
    pub folder: String,
    pub folder_id: Option<String>,
    pub mode: Option<String>,
    pub client_id: Option<String>,
    pub device_name: String,
    pub sync_secs: u64,
    pub kinds: Vec<String>,
    pub device_code_url: Option<String>,
    pub token_url: Option<String>,
    pub api_base: Option<String>,
    pub debounce_ms: Option<u64>,
    pub ignore: Vec<String>,
}

fn non_empty_trimmed(val: Option<&str>) -> Option<String> {
    val.map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn validate_opt_url(name: &str, raw: Option<&str>) -> Result<Option<String>, String> {
    match raw {
        None => Ok(None),
        Some(s) => {
            let trimmed = s.trim();
            if trimmed.is_empty() {
                return Err(format!("sync.{name} must not be empty when set"));
            }
            Ok(Some(trimmed.to_owned()))
        }
    }
}

/// Validate and canonicalize a `[workspaces.<name>.sync]` section using process env.
pub fn validate_sync_section(
    workspace: &str,
    sync: &SyncSection,
    data_dir: &Path,
    require_cloud_ready: bool,
) -> Result<ValidatedWorkspaceSync, String> {
    validate_sync_section_with_env(workspace, sync, data_dir, require_cloud_ready, &ProcessEnv)
}

/// Validate and canonicalize a `[workspaces.<name>.sync]` section with explicit [`EnvLookup`].
///
/// Fails closed on missing/unknown `sync.kind`, unsupported `sync.mode`,
/// `sync_secs == 0`, overlapping OS-local paths, or incomplete cloud peer config
/// when `require_cloud_ready` is true.
pub fn validate_sync_section_with_env(
    workspace: &str,
    sync: &SyncSection,
    data_dir: &Path,
    require_cloud_ready: bool,
    env: &dyn EnvLookup,
) -> Result<ValidatedWorkspaceSync, String> {
    let raw_kind = sync
        .kind
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("workspace `{workspace}` sync block is missing `sync.kind`"))?;
    let kind = WorkspaceSyncKind::parse(raw_kind)?;

    let sync_path = non_empty_trimmed(sync.path.as_deref());
    let folder_opt = non_empty_trimmed(sync.folder.as_deref());
    let folder_id = non_empty_trimmed(sync.folder_id.as_deref());
    let mode = non_empty_trimmed(sync.mode.as_deref());
    let client_id = non_empty_trimmed(sync.client_id.as_deref());
    let device_name =
        non_empty_trimmed(sync.device_name.as_deref()).unwrap_or_else(default_device_name);
    let device_code_url = validate_opt_url("device_code_url", sync.device_code_url.as_deref())?;
    let token_url = validate_opt_url("token_url", sync.token_url.as_deref())?;
    let api_base = validate_opt_url("api_base", sync.api_base.as_deref())?;

    if let Some(secs) = sync.sync_secs
        && secs == 0
    {
        return Err(format!(
            "workspace `{workspace}` sync.sync_secs must be >= 1"
        ));
    }
    let sync_secs = sync.sync_secs.unwrap_or(DEFAULT_PEER_SYNC_SECS);

    let kinds = match sync.kinds.as_ref() {
        Some(list) => {
            let cleaned: Vec<String> = list
                .iter()
                .map(|s| s.trim().to_owned())
                .filter(|s| !s.is_empty())
                .collect();
            if cleaned.is_empty() {
                return Err(format!(
                    "workspace `{workspace}` sync.kinds must not be empty when set"
                ));
            }
            cleaned
        }
        None => DEFAULT_PEER_SYNC_KINDS
            .iter()
            .map(|s| (*s).to_owned())
            .collect(),
    };

    match kind {
        WorkspaceSyncKind::LocalFolder => {
            let Some(ref p) = sync_path else {
                return Err(format!(
                    "workspace `{workspace}` sync.kind = \"local_folder\" requires a non-empty sync.path"
                ));
            };
            if mode.is_some() {
                return Err(format!(
                    "workspace `{workspace}` sync.mode is only supported for cloud peer sync, not local_folder"
                ));
            }
            if folder_opt.is_some() || folder_id.is_some() {
                return Err(format!(
                    "workspace `{workspace}` sync.folder/folder_id is not supported for local_folder"
                ));
            }
            let expanded = expand_tilde(p, env);
            let ws_db_dir = workspace_dir(data_dir, workspace);
            if paths_overlap(data_dir, &expanded) || paths_overlap(&ws_db_dir, &expanded) {
                return Err(format!(
                    "workspace `{workspace}` OS-local data_dir {} must never overlap synced folder {}",
                    data_dir.display(),
                    expanded.display()
                ));
            }
            Ok(ValidatedWorkspaceSync {
                kind,
                path: Some(p.clone()),
                folder: String::new(),
                folder_id: None,
                mode: None,
                client_id,
                device_name,
                sync_secs,
                kinds,
                device_code_url,
                token_url,
                api_base,
                debounce_ms: sync.debounce_ms,
                ignore: sync.ignore.clone().unwrap_or_default(),
            })
        }
        WorkspaceSyncKind::OneDrive | WorkspaceSyncKind::GoogleDrive => {
            if sync_path.is_some() {
                return Err(format!(
                    "workspace `{workspace}` cloud peer sync (`{}`) must not set sync.path (use sync.folder)",
                    kind.canonical()
                ));
            }
            if let Some(ref m) = mode
                && !m.eq_ignore_ascii_case("peer")
            {
                return Err(format!(
                    "workspace `{workspace}` unsupported sync.mode `{m}`; cloud workspace sync only supports `peer`"
                ));
            }
            let folder = folder_opt.unwrap_or_else(|| format!("Escurel/{workspace}"));
            for seg in folder.split('/').filter(|s| !s.is_empty()) {
                if seg == "." || seg == ".." || seg.contains('\0') {
                    return Err(format!(
                        "workspace `{workspace}` sync.folder `{folder}` contains invalid path segment `{seg}`"
                    ));
                }
            }
            if require_cloud_ready {
                if client_id.is_none() {
                    return Err(format!(
                        "workspace `{workspace}` cloud peer sync (`{}`) requires `sync.client_id`",
                        kind.canonical()
                    ));
                }
                if kind == WorkspaceSyncKind::GoogleDrive && folder_id.is_none() {
                    return Err(format!(
                        "workspace `{workspace}` sync.kind = \"gdrive\" requires `sync.folder_id` (run `escurel mirror login gdrive` to resolve it)"
                    ));
                }
            }
            Ok(ValidatedWorkspaceSync {
                kind,
                path: None,
                folder,
                folder_id,
                mode: Some("peer".to_owned()),
                client_id,
                device_name,
                sync_secs,
                kinds,
                device_code_url,
                token_url,
                api_base,
                debounce_ms: sync.debounce_ms,
                ignore: sync.ignore.clone().unwrap_or_default(),
            })
        }
    }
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
        if !self.runner.is_empty() {
            map.serialize_entry("runner", &self.runner)?;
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

impl RunnerSection {
    fn is_empty(&self) -> bool {
        self.enabled.is_none()
            && self.default_harness.is_none()
            && self.allowed_harnesses.is_none()
            && self.listen_http.is_none()
            && self.poll_interval_secs.is_none()
            && self.workspace.is_none()
            && self.extra.is_empty()
    }
}

impl Serialize for ServerSection {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        emit_opt(&mut map, "mode", &self.mode)?;
        emit_opt(&mut map, "data_dir", &self.data_dir)?;
        emit_opt(&mut map, "listen_http", &self.listen_http)?;
        emit_opt(&mut map, "listen_explicit", &self.listen_explicit)?;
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
        emit_opt(&mut map, "api_key_file", &self.api_key_file)?;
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

impl Serialize for RunnerSection {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        emit_opt(&mut map, "enabled", &self.enabled)?;
        emit_opt(&mut map, "default_harness", &self.default_harness)?;
        emit_opt(&mut map, "allowed_harnesses", &self.allowed_harnesses)?;
        emit_opt(&mut map, "listen_http", &self.listen_http)?;
        emit_opt(&mut map, "poll_interval_secs", &self.poll_interval_secs)?;
        emit_opt(&mut map, "workspace", &self.workspace)?;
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
        emit_opt(&mut map, "folder_id", &self.folder_id)?;
        emit_opt(&mut map, "mode", &self.mode)?;
        emit_opt(&mut map, "client_id", &self.client_id)?;
        emit_opt(&mut map, "device_name", &self.device_name)?;
        emit_opt(&mut map, "sync_secs", &self.sync_secs)?;
        emit_opt(&mut map, "kinds", &self.kinds)?;
        emit_opt(&mut map, "device_code_url", &self.device_code_url)?;
        emit_opt(&mut map, "token_url", &self.token_url)?;
        emit_opt(&mut map, "api_base", &self.api_base)?;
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

    #[test]
    fn sync_kind_canonicalizes_and_validates_strictly() {
        assert_eq!(
            WorkspaceSyncKind::parse("local_folder").unwrap(),
            WorkspaceSyncKind::LocalFolder
        );
        assert_eq!(
            WorkspaceSyncKind::parse("onedrive").unwrap(),
            WorkspaceSyncKind::OneDrive
        );
        assert_eq!(
            WorkspaceSyncKind::parse("graph").unwrap(),
            WorkspaceSyncKind::OneDrive
        );
        assert_eq!(
            WorkspaceSyncKind::parse("gdrive").unwrap(),
            WorkspaceSyncKind::GoogleDrive
        );
        assert_eq!(
            WorkspaceSyncKind::parse("drive").unwrap(),
            WorkspaceSyncKind::GoogleDrive
        );
        assert_eq!(WorkspaceSyncKind::OneDrive.canonical(), "onedrive");
        assert_eq!(WorkspaceSyncKind::GoogleDrive.canonical(), "gdrive");
        assert!(WorkspaceSyncKind::parse("dropbox").is_err());
        assert!(WorkspaceSyncKind::parse("").is_err());
    }

    #[test]
    fn sync_section_roundtrip_and_strict_validation() {
        let dir = tempfile::TempDir::new().unwrap();
        let data_dir = dir.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();

        let raw = r#"
[server]
mode = "local"
data_dir = "/tmp/data"

[workspaces.team.sync]
kind = "drive"
folder = "Acme/SharedKB"
folder_id = "folder-123"
mode = "peer"
client_id = "cid-1"
device_name = "thinkpad"
sync_secs = 15
kinds = ["note", "project"]
device_code_url = "http://127.0.0.1:9001/devicecode"
token_url = "http://127.0.0.1:9001/token"
api_base = "http://127.0.0.1:9001"
"#;
        let cfg = LocalConfig::from_toml_str(raw).unwrap();
        let sync = cfg.workspaces["team"].sync.as_ref().unwrap();
        assert_eq!(sync.folder_id.as_deref(), Some("folder-123"));
        assert_eq!(sync.device_name.as_deref(), Some("thinkpad"));
        assert_eq!(sync.sync_secs, Some(15));
        assert_eq!(
            sync.device_code_url.as_deref(),
            Some("http://127.0.0.1:9001/devicecode")
        );

        let validated = validate_sync_section("team", sync, &data_dir, true).unwrap();
        assert_eq!(validated.kind, WorkspaceSyncKind::GoogleDrive);
        assert_eq!(validated.sync_secs, 15);
        assert_eq!(validated.folder_id.as_deref(), Some("folder-123"));

        let re_toml = cfg.to_toml_pretty().unwrap();
        let reparsed = LocalConfig::from_toml_str(&re_toml).unwrap();
        assert_eq!(
            reparsed.workspaces["team"].sync,
            cfg.workspaces["team"].sync
        );

        // Fail closed on missing folder_id for gdrive, invalid mode, sync_secs = 0, or unknown kind.
        let mut missing_fid = sync.clone();
        missing_fid.folder_id = None;
        assert!(validate_sync_section("team", &missing_fid, &data_dir, true).is_err());

        let mut bad_mode = sync.clone();
        bad_mode.mode = Some("four-eyes".to_owned());
        assert!(validate_sync_section("team", &bad_mode, &data_dir, true).is_err());

        let mut zero_secs = sync.clone();
        zero_secs.sync_secs = Some(0);
        assert!(validate_sync_section("team", &zero_secs, &data_dir, true).is_err());

        let mut bad_kind = sync.clone();
        bad_kind.kind = Some("s3".to_owned());
        assert!(validate_sync_section("team", &bad_kind, &data_dir, true).is_err());
    }

    #[test]
    fn listen_explicit_omitted_when_none_and_roundtrips_when_true() {
        let managed = LocalConfig {
            server: ServerSection {
                mode: Some("local".to_owned()),
                listen_http: Some("127.0.0.1:18420".to_owned()),
                ..Default::default()
            },
            ..Default::default()
        };
        let managed_toml = managed.to_toml_pretty().unwrap();
        assert!(
            !managed_toml.contains("listen_explicit"),
            "listen_explicit must be omitted when None:\n{managed_toml}"
        );
        assert_eq!(
            LocalConfig::from_toml_str(&managed_toml)
                .unwrap()
                .server
                .listen_explicit,
            None
        );

        let explicit = LocalConfig {
            server: ServerSection {
                mode: Some("local".to_owned()),
                listen_http: Some("127.0.0.1:19876".to_owned()),
                listen_explicit: Some(true),
                ..Default::default()
            },
            ..Default::default()
        };
        let explicit_toml = explicit.to_toml_pretty().unwrap();
        assert!(
            explicit_toml.contains("listen_explicit = true"),
            "listen_explicit = true must serialize:\n{explicit_toml}"
        );
        assert_eq!(
            LocalConfig::from_toml_str(&explicit_toml)
                .unwrap()
                .server
                .listen_explicit,
            Some(true)
        );
    }

    #[test]
    fn runner_section_lossless_toml_roundtrip_preserves_unknown_keys() {
        let raw = r#"
[server]
mode = "local"
data_dir = "/tmp/escurel-data"
listen_http = "127.0.0.1:18420"
default_workspace = "personal"

[runner]
enabled = true
default_harness = "claude"
allowed_harnesses = ["claude", "codex", "echo"]
listen_http = "127.0.0.1:18520"
poll_interval_secs = 3
workspace = "personal"
custom_runner_opt = "keep-me"

[runner.custom_nested]
flag = true

[workspaces.personal]
pack = "personal-kb"
"#;

        let cfg = LocalConfig::from_toml_str(raw).unwrap();
        assert_eq!(cfg.runner.enabled, Some(true));
        assert_eq!(cfg.runner.default_harness.as_deref(), Some("claude"));
        assert_eq!(
            cfg.runner.allowed_harnesses,
            Some(vec![
                "claude".to_owned(),
                "codex".to_owned(),
                "echo".to_owned()
            ])
        );
        assert_eq!(cfg.runner.listen_http.as_deref(), Some("127.0.0.1:18520"));
        assert_eq!(cfg.runner.poll_interval_secs, Some(3));
        assert_eq!(cfg.runner.workspace.as_deref(), Some("personal"));

        let serialized = cfg.to_toml_pretty().unwrap();
        let reparsed: toml::Value = toml::from_str(&serialized).unwrap();
        assert_eq!(reparsed["runner"]["enabled"].as_bool(), Some(true));
        assert_eq!(
            reparsed["runner"]["default_harness"].as_str(),
            Some("claude")
        );
        assert_eq!(
            reparsed["runner"]["custom_runner_opt"].as_str(),
            Some("keep-me")
        );
        assert_eq!(
            reparsed["runner"]["custom_nested"]["flag"].as_bool(),
            Some(true)
        );

        // Omitted when empty so legacy configs stay untouched.
        let empty = LocalConfig::default();
        let empty_toml = empty.to_toml_pretty().unwrap();
        assert!(
            !empty_toml.contains("[runner]"),
            "empty RunnerSection must be omitted:\n{empty_toml}"
        );
    }
}
