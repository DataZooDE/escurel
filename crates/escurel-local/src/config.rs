//! Lossless `config.toml` model preserving unknown server and user keys.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::ser::SerializeMap as _;
use serde::{Deserialize, Serialize, Serializer};

use crate::paths::{
    EnvLookup, ProcessEnv, expand_tilde, non_empty_env, paths_overlap, workspace_dir,
};

/// Optional environment variable providing a default OneDrive OAuth Client ID.
pub const ENV_ONEDRIVE_CLIENT_ID: &str = "ESCUREL_ONEDRIVE_CLIENT_ID";

/// Optional environment variable providing a default Google Drive OAuth Client ID.
pub const ENV_GDRIVE_CLIENT_ID: &str = "ESCUREL_GDRIVE_CLIENT_ID";

/// Optional environment variable providing a Google Drive OAuth Client Secret.
pub const ENV_GDRIVE_CLIENT_SECRET: &str = "ESCUREL_GDRIVE_CLIENT_SECRET";

/// Resolve the optional default OAuth Client ID from the process environment.
#[must_use]
pub fn default_oauth_client_id(kind: WorkspaceSyncKind) -> Option<String> {
    default_oauth_client_id_with_env(kind, &ProcessEnv)
}

/// Resolve the optional default OAuth Client ID from an explicit [`EnvLookup`].
#[must_use]
pub fn default_oauth_client_id_with_env(
    kind: WorkspaceSyncKind,
    env: &dyn EnvLookup,
) -> Option<String> {
    match kind {
        WorkspaceSyncKind::OneDrive => non_empty_env(env, ENV_ONEDRIVE_CLIENT_ID),
        WorkspaceSyncKind::GoogleDrive => non_empty_env(env, ENV_GDRIVE_CLIENT_ID),
        WorkspaceSyncKind::LocalFolder => None,
    }
}

/// Resolve the optional Google Drive OAuth Client Secret from the process environment.
#[must_use]
pub fn default_oauth_client_secret(kind: WorkspaceSyncKind) -> Option<String> {
    default_oauth_client_secret_with_env(kind, &ProcessEnv)
}

/// Resolve the optional Google Drive OAuth Client Secret from an explicit [`EnvLookup`].
#[must_use]
pub fn default_oauth_client_secret_with_env(
    kind: WorkspaceSyncKind,
    env: &dyn EnvLookup,
) -> Option<String> {
    match kind {
        WorkspaceSyncKind::GoogleDrive => non_empty_env(env, ENV_GDRIVE_CLIENT_SECRET),
        WorkspaceSyncKind::OneDrive | WorkspaceSyncKind::LocalFolder => None,
    }
}

/// Default HTTP bind address when `ESCUREL_MODE=local`.
pub const DEFAULT_LOCAL_LISTEN_HTTP: &str = "127.0.0.1:8080";

/// Default background pull interval (seconds) for cloud peer sync.
pub const DEFAULT_PEER_SYNC_SECS: u64 = 30;

/// Baseline user instance kinds mirrored by cloud peer sync when `sync.kinds` is
/// omitted (merged with all non-system writable Markdown instance skills discovered
/// in the workspace so empty/fresh workspaces mirror standard kinds immediately).
pub const DEFAULT_PEER_SYNC_KINDS: &[&str] = &[
    "note", "notes", "project", "projects", "decision", "meeting", "task", "person", "customer",
    "document", "report",
];

/// Skill-id prefix reserved for Escurel's internal system skills (`escurel-agent`,
/// `escurel-runtime`, `escurel-chat-channel`, etc.).
pub const SYSTEM_PEER_SYNC_KIND_PREFIX: &str = "escurel-";

/// Internal system/operational kinds and reserved cloud folder names that are
/// excluded from default cloud peer sync when `sync.kinds` is omitted.
pub const EXCLUDED_SYSTEM_PEER_SYNC_KINDS: &[&str] =
    &["escurel", "workflow-run", "inbox", "originals", "archive"];

/// A workspace kind excluded from cloud peer sync, together with the machine-readable
/// reason (`"system_skill"`, `"read_only_backend"`, or `"not_in_allowlist"`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExcludedPeerSyncKind {
    pub kind: String,
    pub reason: String,
}

/// Resolved cloud peer sync kind allowlist and explicitly excluded workspace kinds.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PeerSyncKindResolution {
    /// `"auto"` when `sync.kinds` is omitted; `"explicit"` when `sync.kinds` is set.
    pub mode: String,
    /// Effective instance kinds mirrored by cloud peer sync.
    pub mirrored_kinds: Vec<String>,
    /// Workspace-discovered kinds not mirrored by cloud peer sync, with reasons.
    pub excluded_kinds: Vec<ExcludedPeerSyncKind>,
}

/// Return `true` when `kind` is an internal Escurel system/operational kind or
/// reserved cloud folder name that must not be mirrored by default.
#[must_use]
pub fn is_excluded_system_peer_sync_kind(kind: &str) -> bool {
    let trimmed = kind.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('.')
        || trimmed.contains('/')
        || trimmed.contains('\\')
        || trimmed.contains('\0')
    {
        return true;
    }
    let lower = trimmed.to_ascii_lowercase();
    lower.starts_with(SYSTEM_PEER_SYNC_KIND_PREFIX)
        || EXCLUDED_SYSTEM_PEER_SYNC_KINDS.contains(&lower.as_str())
}

#[derive(Debug, Default)]
struct SkillFrontmatterSummary {
    id: Option<String>,
    read_only_non_writable: bool,
}

fn parse_yaml_scalar(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.len() >= 2 && trimmed.starts_with('"') && trimmed.ends_with('"') {
        return trimmed[1..trimmed.len() - 1].trim().to_owned();
    }
    if trimmed.len() >= 2 && trimmed.starts_with('\'') && trimmed.ends_with('\'') {
        return trimmed[1..trimmed.len() - 1].trim().to_owned();
    }
    let without_comment = trimmed
        .split_once(" #")
        .map_or(trimmed, |(before, _)| before)
        .trim();
    without_comment.to_owned()
}

fn inspect_skill_frontmatter(raw: &str) -> SkillFrontmatterSummary {
    let content = raw.strip_prefix('\u{feff}').unwrap_or(raw);
    let mut lines = content.lines();
    let Some(first) = lines.next() else {
        return SkillFrontmatterSummary::default();
    };
    if first.trim() != "---" {
        return SkillFrontmatterSummary::default();
    }

    let mut id: Option<String> = None;
    let mut top_read_only = false;
    let mut in_backend = false;
    let mut backend_child_indent: Option<usize> = None;
    let mut backend_kind: Option<String> = None;
    let mut backend_instances: Option<String> = None;
    let mut backend_linked: Option<bool> = None;
    let mut backend_read_only: Option<bool> = None;

    for line in lines {
        let trimmed = line.trim();
        if trimmed == "---" || trimmed == "..." {
            break;
        }
        if trimmed.is_empty() || trimmed.starts_with('#') {
            continue;
        }
        let indent = line.len() - line.trim_start_matches([' ', '\t']).len();
        if indent == 0 {
            in_backend = false;
            backend_child_indent = None;
            if let Some((key, val_raw)) = trimmed.split_once(':') {
                let key = key.trim();
                let val = parse_yaml_scalar(val_raw);
                match key {
                    "id" if !val.is_empty() => id = Some(val),
                    "read_only" => top_read_only = val.eq_ignore_ascii_case("true"),
                    "backend" => in_backend = true,
                    _ => {}
                }
            }
        } else if in_backend {
            let child_indent = *backend_child_indent.get_or_insert(indent);
            if indent == child_indent
                && let Some((key, val_raw)) = trimmed.split_once(':')
            {
                let key = key.trim();
                let val = parse_yaml_scalar(val_raw);
                let lower = val.to_ascii_lowercase();
                match key {
                    "kind" if !lower.is_empty() => backend_kind = Some(lower),
                    "instances" if !lower.is_empty() => backend_instances = Some(lower),
                    "linked" => {
                        backend_linked = Some(matches!(lower.as_str(), "true" | "markdown"));
                    }
                    "read_only" => {
                        backend_read_only = Some(lower == "true");
                    }
                    _ => {}
                }
            }
        }
    }

    let read_only_non_writable = top_read_only
        || backend_read_only == Some(true)
        || match backend_kind.as_deref() {
            None | Some("markdown" | "document" | "workflow") => false,
            Some("sql_view" | "openapi" | "mcp") => {
                // `instances: rows` with `linked: true` (e.g. `supplier` / `sku`) has
                // writable companion Markdown instances under `markdown/instances/<skill>/`.
                !(backend_instances.as_deref() == Some("rows") && backend_linked == Some(true))
            }
            Some(_) => false,
        };

    SkillFrontmatterSummary {
        id,
        read_only_non_writable,
    }
}

fn collect_skill_markdown_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else {
            continue;
        };
        if meta.file_type().is_symlink() {
            continue;
        }
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            continue;
        };
        if name_str.starts_with('.') {
            continue;
        }
        if meta.is_dir() {
            collect_skill_markdown_files(&path, out);
        } else if meta.is_file() && name_str.ends_with(".md") && !name_str.ends_with(".md.tmp") {
            out.push(path);
        }
    }
}

/// Discover workspace Markdown skills/instance folders under `markdown_dir` and
/// resolve which instance kinds cloud peer sync mirrors vs excludes.
///
/// - When `explicit_kinds` is `None`, mirrors all discovered non-system writable
///   Markdown instance skills merged with [`DEFAULT_PEER_SYNC_KINDS`] (excluding
///   any skill explicitly marked as a read-only external backend or system skill).
/// - When `explicit_kinds` is `Some(list)`, strictly mirrors the cleaned allowlist
///   and reports any discovered workspace kinds not in the allowlist in
///   `excluded_kinds`.
pub fn resolve_peer_sync_kinds(
    markdown_dir: &Path,
    explicit_kinds: Option<&[String]>,
) -> Result<PeerSyncKindResolution, String> {
    let mut discovered_writable = BTreeSet::<String>::new();
    let mut system_excluded = BTreeSet::<String>::new();
    let mut read_only_excluded = BTreeSet::<String>::new();

    let skills_dir = markdown_dir.join("skills");
    if skills_dir.is_dir() {
        let mut skill_files = Vec::new();
        collect_skill_markdown_files(&skills_dir, &mut skill_files);
        skill_files.sort();
        for file in skill_files {
            let stem = file
                .file_stem()
                .and_then(|s| s.to_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned);
            let summary = std::fs::read_to_string(&file)
                .map(|raw| inspect_skill_frontmatter(&raw))
                .unwrap_or_default();
            let Some(skill_id) = summary.id.or(stem) else {
                continue;
            };
            if is_excluded_system_peer_sync_kind(&skill_id) {
                system_excluded.insert(skill_id);
            } else if summary.read_only_non_writable {
                read_only_excluded.insert(skill_id);
            } else {
                discovered_writable.insert(skill_id);
            }
        }
    }

    let instances_dir = markdown_dir.join("instances");
    if instances_dir.is_dir()
        && let Ok(entries) = std::fs::read_dir(&instances_dir)
    {
        for entry in entries.flatten() {
            let path = entry.path();
            let Ok(meta) = std::fs::symlink_metadata(&path) else {
                continue;
            };
            if meta.file_type().is_symlink() || !meta.is_dir() {
                continue;
            }
            let Some(name) = entry.file_name().to_str().map(str::trim).map(str::to_owned) else {
                continue;
            };
            if name.is_empty() || name.starts_with('.') {
                continue;
            }
            if is_excluded_system_peer_sync_kind(&name) {
                system_excluded.insert(name);
            } else if read_only_excluded.contains(&name) {
                // Skill definition marks this kind as a non-writable external backend.
            } else {
                discovered_writable.insert(name);
            }
        }
    }

    if let Some(list) = explicit_kinds {
        let mut cleaned = Vec::new();
        for raw in list {
            let trimmed = raw.trim();
            if !trimmed.is_empty() && !cleaned.iter().any(|existing: &String| existing == trimmed) {
                cleaned.push(trimmed.to_owned());
            }
        }
        if cleaned.is_empty() {
            return Err("sync.kinds must not be empty when set".to_owned());
        }
        let allowed: BTreeSet<&str> = cleaned.iter().map(String::as_str).collect();
        let mut excluded_map = BTreeMap::<String, &'static str>::new();
        for k in &discovered_writable {
            if !allowed.contains(k.as_str()) {
                excluded_map.insert(k.clone(), "not_in_allowlist");
            }
        }
        for k in &read_only_excluded {
            if !allowed.contains(k.as_str()) {
                excluded_map.insert(k.clone(), "read_only_backend");
            }
        }
        for k in &system_excluded {
            if !allowed.contains(k.as_str()) {
                excluded_map.insert(k.clone(), "system_skill");
            }
        }
        let excluded_kinds = excluded_map
            .into_iter()
            .map(|(kind, reason)| ExcludedPeerSyncKind {
                kind,
                reason: reason.to_owned(),
            })
            .collect();
        return Ok(PeerSyncKindResolution {
            mode: "explicit".to_owned(),
            mirrored_kinds: cleaned,
            excluded_kinds,
        });
    }

    let mut mirrored = discovered_writable;
    for &default_kind in DEFAULT_PEER_SYNC_KINDS {
        if !read_only_excluded.contains(default_kind) && !system_excluded.contains(default_kind) {
            mirrored.insert(default_kind.to_owned());
        }
    }

    let mut excluded_map = BTreeMap::<String, &'static str>::new();
    for k in read_only_excluded {
        excluded_map.insert(k, "read_only_backend");
    }
    for k in system_excluded {
        excluded_map.insert(k, "system_skill");
    }
    let excluded_kinds = excluded_map
        .into_iter()
        .map(|(kind, reason)| ExcludedPeerSyncKind {
            kind,
            reason: reason.to_owned(),
        })
        .collect();

    Ok(PeerSyncKindResolution {
        mode: "auto".to_owned(),
        mirrored_kinds: mirrored.into_iter().collect(),
        excluded_kinds,
    })
}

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
    pub network: NetworkSection,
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
    pub name: Option<String>,
    #[serde(default)]
    pub default_harness: Option<String>,
    #[serde(default)]
    pub allowed_harnesses: Option<Vec<String>>,
    #[serde(default)]
    pub default_model: Option<String>,
    #[serde(default)]
    pub default_thinking: Option<String>,
    #[serde(default)]
    pub allowed_models: Option<Vec<String>>,
    #[serde(default)]
    pub labels: Option<Vec<String>>,
    #[serde(default)]
    pub exclusive: Option<bool>,
    #[serde(default)]
    pub listen_http: Option<String>,
    #[serde(default)]
    pub poll_interval_secs: Option<u64>,
    #[serde(default)]
    pub workspace: Option<String>,
    #[serde(flatten)]
    pub extra: toml::Table,
}

/// Canonical thinking/reasoning levels accepted for `[runner].default_thinking`
/// and `--thinking`.
pub const RUNNER_THINKING_LEVELS: &[&str] = &["low", "medium", "high", "max"];

/// Maximum byte length of a single runner routing label.
pub const MAX_RUNNER_LABEL_LEN: usize = 64;

/// Maximum character length of a runner model identifier or display name.
pub const MAX_RUNNER_MODEL_LEN: usize = 128;

/// Reserved label prefixes managed automatically by the runner.
pub const RESERVED_RUNNER_LABEL_PREFIXES: &[&str] = &["runner:", "ledger:"];

/// Validate and normalize a runner thinking/reasoning level (`low | medium | high | max`).
pub fn validate_runner_thinking(raw: &str) -> Result<String, String> {
    let normalized = raw.trim().to_ascii_lowercase();
    if RUNNER_THINKING_LEVELS.contains(&normalized.as_str()) {
        Ok(normalized)
    } else {
        Err(format!(
            "invalid thinking level `{}`: expected one of {}",
            raw.trim(),
            RUNNER_THINKING_LEVELS.join(", ")
        ))
    }
}

/// Validate a single operator-supplied runner routing label.
///
/// Rejects empty values, whitespace, commas, quotes, control characters,
/// labels longer than [`MAX_RUNNER_LABEL_LEN`], and reserved prefixes
/// (`runner:`, `ledger:`).
pub fn validate_runner_label(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("runner label must not be empty".to_owned());
    }
    if trimmed.len() > MAX_RUNNER_LABEL_LEN {
        return Err(format!(
            "runner label `{trimmed}` exceeds {MAX_RUNNER_LABEL_LEN} characters"
        ));
    }
    if !trimmed
        .chars()
        .all(|c| !c.is_whitespace() && !c.is_control() && c != ',' && c != '"')
    {
        return Err(format!(
            "invalid runner label `{trimmed}`: labels must not contain spaces, commas, quotes, or control characters"
        ));
    }
    let lower = trimmed.to_ascii_lowercase();
    for prefix in RESERVED_RUNNER_LABEL_PREFIXES {
        if lower.starts_with(prefix) {
            return Err(format!(
                "runner label `{trimmed}` uses reserved prefix `{prefix}`"
            ));
        }
    }
    Ok(trimmed.to_owned())
}

/// Parse and validate a comma-separated runner label list, deduplicating while
/// preserving order.
pub fn parse_runner_labels_csv(raw: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for part in raw.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let valid = validate_runner_label(part)?;
        if !out.iter().any(|existing| existing == &valid) {
            out.push(valid);
        }
    }
    Ok(out)
}

/// Validate a slice of runner routing labels, deduplicating while preserving order.
pub fn validate_runner_labels(labels: &[String]) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for item in labels {
        let valid = validate_runner_label(item)?;
        if !out.iter().any(|existing| existing == &valid) {
            out.push(valid);
        }
    }
    Ok(out)
}

/// Validate a runner model override identifier (`1..=128` chars of `[A-Za-z0-9._:/@-]`).
pub fn validate_runner_model(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > MAX_RUNNER_MODEL_LEN {
        return Err(format!(
            "invalid runner model `{trimmed}`: expected 1..={MAX_RUNNER_MODEL_LEN} characters"
        ));
    }
    if !trimmed
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '/' | '@' | '-'))
    {
        return Err(format!(
            "invalid runner model `{trimmed}`: allowed characters are A-Z, a-z, 0-9, ., _, :, /, @, -"
        ));
    }
    Ok(trimmed.to_owned())
}

/// Validate a single allowed-model pattern (`*` or a valid model identifier).
pub fn validate_allowed_model_entry(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed == "*" {
        return Ok("*".to_owned());
    }
    validate_runner_model(trimmed)
}

/// Parse and validate a comma-separated allowed-models list (`*` or model ids).
pub fn parse_allowed_models_csv(raw: &str) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    for part in raw.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let valid = validate_allowed_model_entry(part)?;
        if !out.iter().any(|existing| existing == &valid) {
            out.push(valid);
        }
    }
    Ok(out)
}

/// Validate a human-readable runner display name (spaces allowed, no control chars).
pub fn validate_runner_name(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("runner name must not be empty".to_owned());
    }
    if trimmed.chars().count() > MAX_RUNNER_MODEL_LEN {
        return Err(format!(
            "runner name exceeds {MAX_RUNNER_MODEL_LEN} characters"
        ));
    }
    if trimmed.chars().any(char::is_control) {
        return Err("runner name must not contain control characters".to_owned());
    }
    Ok(trimmed.to_owned())
}

/// Validate all profile fields declared in `[runner]`.
pub fn validate_runner_section(runner: &RunnerSection) -> Result<(), String> {
    if let Some(name) = runner.name.as_deref() {
        validate_runner_name(name)?;
    }
    if let Some(model) = runner.default_model.as_deref() {
        validate_runner_model(model)?;
    }
    if let Some(thinking) = runner.default_thinking.as_deref() {
        validate_runner_thinking(thinking)?;
    }
    if let Some(allowed) = runner.allowed_models.as_ref() {
        for item in allowed {
            validate_allowed_model_entry(item)?;
        }
    }
    if let Some(labels) = runner.labels.as_ref() {
        validate_runner_labels(labels)?;
    }
    Ok(())
}

/// Outbound network mode configured under `[network.proxy].mode`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NetworkProxyMode {
    /// Environment (`HTTPS_PROXY`/`NO_PROXY`) -> OS system proxy -> direct.
    #[default]
    Automatic,
    /// Explicit manual proxy URL (`[network.proxy].url`) + optional `no_proxy`.
    Manual,
    /// Bypass all proxies unconditionally (UI label: "None").
    #[serde(alias = "none")]
    Direct,
}

impl NetworkProxyMode {
    /// Parse a proxy mode string (`automatic`, `manual`, `direct`, or `none`).
    pub fn parse(raw: &str) -> Result<Self, String> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "automatic" | "auto" => Ok(Self::Automatic),
            "manual" => Ok(Self::Manual),
            "direct" | "none" => Ok(Self::Direct),
            other => Err(format!(
                "invalid proxy mode `{other}`; expected `automatic`, `manual`, or `direct`"
            )),
        }
    }

    /// Canonical serialized name.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Automatic => "automatic",
            Self::Manual => "manual",
            Self::Direct => "direct",
        }
    }
}

/// `[network]` section in `config.toml`.
#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
pub struct NetworkSection {
    #[serde(default)]
    pub proxy: Option<NetworkProxySection>,
    #[serde(flatten)]
    pub extra: toml::Table,
}

/// `[network.proxy]` section in `config.toml`.
///
/// Proxy passwords are **never** stored in `config.toml` — they live exclusively
/// in the OS keychain (`keyring` service `io.escurel.proxy`, account `manual-proxy`).
#[derive(Debug, Default, Clone, Deserialize, PartialEq)]
pub struct NetworkProxySection {
    #[serde(default)]
    pub mode: NetworkProxyMode,
    #[serde(default, alias = "manual_url")]
    pub url: Option<String>,
    #[serde(default)]
    pub no_proxy: Option<String>,
    #[serde(default)]
    pub username: Option<String>,
    #[serde(default)]
    pub ca_bundle_path: Option<String>,
    #[serde(flatten)]
    pub extra: toml::Table,
}

impl NetworkSection {
    /// Returns `true` when no proxy config or unknown `[network]` keys are set.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.proxy
            .as_ref()
            .is_none_or(NetworkProxySection::is_empty)
            && self.extra.is_empty()
    }
}

impl NetworkProxySection {
    /// Returns `true` when every field is at its default/empty value.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.mode == NetworkProxyMode::Automatic
            && self.url.is_none()
            && self.no_proxy.is_none()
            && self.username.is_none()
            && self.ca_bundle_path.is_none()
            && self.extra.is_empty()
    }
}

/// Reject plaintext userinfo (`user:pass@` or `user@`) and invalid schemes in a proxy URL
/// before persisting it to disk.
pub fn validate_proxy_url_no_userinfo(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("proxy URL must not be empty".to_owned());
    }
    if trimmed.chars().any(|c| c == '\r' || c == '\n' || c == '\0') {
        return Err("proxy URL must not contain control characters".to_owned());
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("socks://")
        || lower.starts_with("socks4://")
        || lower.starts_with("socks4a://")
        || lower.starts_with("socks5://")
        || lower.starts_with("socks5h://")
    {
        return Err(
            "SOCKS proxies are not supported yet; use an HTTP proxy (http://host:port) or direct"
                .to_owned(),
        );
    }
    let rest = if let Some(after) = lower.strip_prefix("http://") {
        &trimmed[trimmed.len() - after.len()..]
    } else if lower.contains("://") {
        return Err(
            "unsupported proxy URL scheme; expected http://host[:port] or host:port".to_owned(),
        );
    } else {
        trimmed
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or(rest);
    if authority.contains('@') {
        return Err(
            "proxy URL must not contain credentials (user:pass@); store passwords in the OS keychain via `escurel proxy set --password-stdin`"
                .to_owned(),
        );
    }
    if authority.is_empty() {
        return Err("proxy URL is missing host".to_owned());
    }
    // Check path/query is empty or just `/`
    if let Some(after_auth) = rest.strip_prefix(authority)
        && !after_auth.is_empty()
        && after_auth != "/"
    {
        return Err("proxy URL must not include a path, query, or fragment".to_owned());
    }
    // Reject bare hostname without scheme and without explicit :port (per spec parity).
    if !lower.starts_with("http://") {
        let has_port = if let Some(after_bracket) = authority.strip_prefix('[') {
            after_bracket
                .split_once(']')
                .is_some_and(|(_, tail)| tail.starts_with(':') && tail.len() > 1)
        } else {
            authority
                .rsplit_once(':')
                .is_some_and(|(_, p)| !p.is_empty() && p.chars().all(|c| c.is_ascii_digit()))
        };
        if !has_port {
            return Err(
                "proxy address must include :port (e.g. proxy.company.com:8080)".to_owned(),
            );
        }
    }
    Ok(trimmed.to_owned())
}

/// Validate `[network.proxy]`, rejecting plaintext `password` keys and URL userinfo.
pub fn validate_network_proxy_section(proxy: &NetworkProxySection) -> Result<(), String> {
    for forbidden in ["password", "pass", "proxy_password", "secret"] {
        if proxy.extra.contains_key(forbidden) {
            return Err(format!(
                "[network.proxy].{forbidden} is forbidden; store proxy passwords in the OS keychain via `escurel proxy set --password-stdin`"
            ));
        }
    }
    if let Some(ref raw_url) = proxy.url {
        validate_proxy_url_no_userinfo(raw_url)?;
    } else if proxy.mode == NetworkProxyMode::Manual {
        return Err("[network.proxy].url is required when mode = \"manual\"".to_owned());
    }
    if let Some(ref ca) = proxy.ca_bundle_path {
        let trimmed = ca.trim();
        if trimmed.is_empty() {
            return Err("[network.proxy].ca_bundle_path must not be empty when set".to_owned());
        }
        if trimmed.chars().any(|c| c == '\r' || c == '\n' || c == '\0') {
            return Err(
                "[network.proxy].ca_bundle_path must not contain control characters".to_owned(),
            );
        }
    }
    if let Some(ref user) = proxy.username
        && user.chars().any(|c| c == '\r' || c == '\n' || c == '\0')
    {
        return Err("[network.proxy].username must not contain control characters".to_owned());
    }
    Ok(())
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
    let client_id = non_empty_trimmed(sync.client_id.as_deref())
        .or_else(|| default_oauth_client_id_with_env(kind, env));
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

    let kinds = match sync.kinds.as_deref() {
        Some(list) => {
            let mut cleaned = Vec::new();
            for raw in list {
                let trimmed = raw.trim();
                if !trimmed.is_empty()
                    && !cleaned.iter().any(|existing: &String| existing == trimmed)
                {
                    cleaned.push(trimmed.to_owned());
                }
            }
            if cleaned.is_empty() {
                return Err(format!(
                    "workspace `{workspace}` sync.kinds must not be empty when set"
                ));
            }
            cleaned
        }
        None if kind.is_cloud_peer() => {
            let markdown_dir =
                crate::paths::WorkspaceLayout::new(data_dir, workspace).markdown_dir();
            resolve_peer_sync_kinds(&markdown_dir, None)
                .map(|res| res.mirrored_kinds)
                .unwrap_or_else(|_| {
                    DEFAULT_PEER_SYNC_KINDS
                        .iter()
                        .map(|s| (*s).to_owned())
                        .collect()
                })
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
        if !self.network.is_empty() {
            map.serialize_entry("network", &self.network)?;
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
            && self.name.is_none()
            && self.default_harness.is_none()
            && self.allowed_harnesses.is_none()
            && self.default_model.is_none()
            && self.default_thinking.is_none()
            && self.allowed_models.is_none()
            && self.labels.is_none()
            && self.exclusive.is_none()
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
        emit_opt(&mut map, "name", &self.name)?;
        emit_opt(&mut map, "default_harness", &self.default_harness)?;
        emit_opt(&mut map, "allowed_harnesses", &self.allowed_harnesses)?;
        emit_opt(&mut map, "default_model", &self.default_model)?;
        emit_opt(&mut map, "default_thinking", &self.default_thinking)?;
        emit_opt(&mut map, "allowed_models", &self.allowed_models)?;
        emit_opt(&mut map, "labels", &self.labels)?;
        emit_opt(&mut map, "exclusive", &self.exclusive)?;
        emit_opt(&mut map, "listen_http", &self.listen_http)?;
        emit_opt(&mut map, "poll_interval_secs", &self.poll_interval_secs)?;
        emit_opt(&mut map, "workspace", &self.workspace)?;
        emit_extra(&mut map, &self.extra, false)?;
        emit_extra(&mut map, &self.extra, true)?;
        map.end()
    }
}

impl Serialize for NetworkSection {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        emit_extra(&mut map, &self.extra, false)?;
        if let Some(ref proxy) = self.proxy
            && !proxy.is_empty()
        {
            map.serialize_entry("proxy", proxy)?;
        }
        emit_extra(&mut map, &self.extra, true)?;
        map.end()
    }
}

impl Serialize for NetworkProxySection {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        let mut map = serializer.serialize_map(None)?;
        map.serialize_entry("mode", &self.mode)?;
        emit_opt(&mut map, "url", &self.url)?;
        emit_opt(&mut map, "no_proxy", &self.no_proxy)?;
        emit_opt(&mut map, "username", &self.username)?;
        emit_opt(&mut map, "ca_bundle_path", &self.ca_bundle_path)?;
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

    #[test]
    fn runner_section_profile_fields_roundtrip_flat_and_lossless() {
        let raw = r#"
[server]
mode = "local"
data_dir = "/tmp/escurel-data"
default_workspace = "personal"

[runner]
name = "MacBook Air"
default_harness = "claude"
allowed_harnesses = ["claude", "codex"]
default_model = "opus"
default_thinking = "high"
allowed_models = ["opus", "sonnet"]
labels = ["host:mac", "tier:deep"]
exclusive = true
custom_flag = "keep"

[workspaces.personal]
pack = "personal-kb"
"#;

        let cfg = LocalConfig::from_toml_str(raw).unwrap();
        assert_eq!(cfg.runner.name.as_deref(), Some("MacBook Air"));
        assert_eq!(cfg.runner.default_model.as_deref(), Some("opus"));
        assert_eq!(cfg.runner.default_thinking.as_deref(), Some("high"));
        assert_eq!(
            cfg.runner.allowed_models,
            Some(vec!["opus".to_owned(), "sonnet".to_owned()])
        );
        assert_eq!(
            cfg.runner.labels,
            Some(vec!["host:mac".to_owned(), "tier:deep".to_owned()])
        );
        assert_eq!(cfg.runner.exclusive, Some(true));

        let serialized = cfg.to_toml_pretty().unwrap();
        assert!(
            !serialized.contains("[runner.models]"),
            "runner section must stay flat:\n{serialized}"
        );
        let reparsed = LocalConfig::from_toml_str(&serialized).unwrap();
        assert_eq!(reparsed.runner, cfg.runner);

        // Setting any single new field causes `[runner]` to be serialized.
        let name_only = LocalConfig {
            runner: RunnerSection {
                name: Some("Linux BigFox".to_owned()),
                ..Default::default()
            },
            ..Default::default()
        };
        assert!(name_only.to_toml_pretty().unwrap().contains("[runner]"));
    }

    #[test]
    fn runner_validation_accepts_valid_values_and_rejects_invalid_or_reserved() {
        for (raw, expected) in [
            ("low", "low"),
            ("medium", "medium"),
            ("high", "high"),
            ("max", "max"),
            (" HIGH ", "high"),
        ] {
            assert_eq!(validate_runner_thinking(raw).unwrap(), expected);
        }
        for bad in ["", "  ", "off", "none", "xhigh", "ultra"] {
            assert!(
                validate_runner_thinking(bad).is_err(),
                "expected thinking `{bad}` to be rejected"
            );
        }

        assert_eq!(
            parse_runner_labels_csv(" host:mac, tier:deep ,, host:mac ").unwrap(),
            vec!["host:mac".to_owned(), "tier:deep".to_owned()]
        );
        assert_eq!(
            parse_runner_labels_csv(" , ").unwrap(),
            Vec::<String>::new()
        );
        let max_len = "a".repeat(MAX_RUNNER_LABEL_LEN);
        assert_eq!(validate_runner_label(&max_len).unwrap(), max_len);
        let too_long = "a".repeat(MAX_RUNNER_LABEL_LEN + 1);
        for bad in [
            "",
            "   ",
            "host mac",
            "a,b",
            "a\"b",
            "a\nb",
            too_long.as_str(),
            "runner:mac",
            "RUNNER:mac",
            "ledger:abc",
            "Ledger:abc",
        ] {
            assert!(
                validate_runner_label(bad).is_err(),
                "expected label `{bad}` to be rejected"
            );
        }

        assert_eq!(
            parse_allowed_models_csv("*, opus, claude-sonnet-4-6, opus").unwrap(),
            vec![
                "*".to_owned(),
                "opus".to_owned(),
                "claude-sonnet-4-6".to_owned()
            ]
        );
        assert!(validate_runner_model("openai/gpt-5.4:latest").is_ok());
        assert!(validate_runner_model("bad model").is_err());
        assert!(validate_runner_model("").is_err());

        assert_eq!(
            validate_runner_name(" MacBook Air ").unwrap(),
            "MacBook Air"
        );
        assert!(validate_runner_name("bad\nname").is_err());

        let mut bad_section = RunnerSection {
            default_thinking: Some("off".to_owned()),
            ..Default::default()
        };
        assert!(validate_runner_section(&bad_section).is_err());
        bad_section.default_thinking = Some("high".to_owned());
        bad_section.labels = Some(vec!["runner:spoof".to_owned()]);
        assert!(validate_runner_section(&bad_section).is_err());
        bad_section.labels = Some(vec!["host:mac".to_owned()]);
        assert!(validate_runner_section(&bad_section).is_ok());
    }

    #[test]
    fn env_default_oauth_client_id_fallback_and_explicit_override() {
        let dir = tempfile::TempDir::new().unwrap();
        let env = |k: &str| match k {
            "ESCUREL_ONEDRIVE_CLIENT_ID" => Some("env-od-client".to_owned()),
            "ESCUREL_GDRIVE_CLIENT_ID" => Some("env-gd-client".to_owned()),
            _ => None,
        };
        assert_eq!(
            default_oauth_client_id_with_env(WorkspaceSyncKind::OneDrive, &env).as_deref(),
            Some("env-od-client")
        );
        assert_eq!(
            default_oauth_client_id_with_env(WorkspaceSyncKind::GoogleDrive, &env).as_deref(),
            Some("env-gd-client")
        );
        assert_eq!(
            default_oauth_client_id_with_env(WorkspaceSyncKind::LocalFolder, &env),
            None
        );

        // Fallback applies when sync.client_id is absent.
        let od_sync = SyncSection {
            kind: Some("onedrive".to_owned()),
            ..Default::default()
        };
        let validated_od =
            validate_sync_section_with_env("personal", &od_sync, dir.path(), true, &env)
                .expect("env default client_id should satisfy require_cloud_ready");
        assert_eq!(validated_od.client_id.as_deref(), Some("env-od-client"));

        // Explicit sync.client_id overrides env default.
        let gd_sync = SyncSection {
            kind: Some("gdrive".to_owned()),
            folder_id: Some("folder-123".to_owned()),
            client_id: Some("explicit-gd-client".to_owned()),
            ..Default::default()
        };
        let validated_gd = validate_sync_section_with_env("work", &gd_sync, dir.path(), true, &env)
            .expect("explicit client_id should succeed");
        assert_eq!(
            validated_gd.client_id.as_deref(),
            Some("explicit-gd-client")
        );

        // When neither config nor env supplies client_id, require_cloud_ready fails closed.
        let empty_env = |_: &str| None;
        let err =
            validate_sync_section_with_env("personal", &od_sync, dir.path(), true, &empty_env)
                .unwrap_err();
        assert!(err.contains("client_id"), "unexpected error: {err}");
    }

    #[test]
    fn env_default_oauth_client_secret_and_file_reader() {
        let env = |k: &str| match k {
            "ESCUREL_GDRIVE_CLIENT_SECRET" => Some("gd-secret-env".to_owned()),
            _ => None,
        };
        assert_eq!(
            default_oauth_client_secret_with_env(WorkspaceSyncKind::GoogleDrive, &env).as_deref(),
            Some("gd-secret-env")
        );
        assert_eq!(
            default_oauth_client_secret_with_env(WorkspaceSyncKind::OneDrive, &env),
            None
        );
        assert_eq!(
            default_oauth_client_secret_with_env(WorkspaceSyncKind::LocalFolder, &env),
            None
        );

        let dir = tempfile::TempDir::new().unwrap();
        let secret_path = dir.path().join("personal-gdrive.client-secret");
        assert_eq!(
            crate::paths::read_oauth_client_secret_file(&secret_path),
            None
        );
        std::fs::write(&secret_path, "  \n ").unwrap();
        assert_eq!(
            crate::paths::read_oauth_client_secret_file(&secret_path),
            None
        );
        std::fs::write(&secret_path, "  gd-file-secret \n").unwrap();
        assert_eq!(
            crate::paths::read_oauth_client_secret_file(&secret_path).as_deref(),
            Some("gd-file-secret")
        );
    }

    #[test]
    fn network_proxy_config_roundtrips_and_rejects_plaintext_secrets() {
        let raw = r#"
[server]
mode = "local"

[network.proxy]
mode = "manual"
url = "http://proxy.corp.local:8080"
no_proxy = "*.local, 10.0.0.0/8"
username = "alice"
ca_bundle_path = "/etc/ssl/corp-ca.pem"
"#;
        let cfg = LocalConfig::from_toml_str(raw).expect("parse network.proxy");
        let proxy = cfg.network.proxy.as_ref().expect("proxy section present");
        assert_eq!(proxy.mode, NetworkProxyMode::Manual);
        assert_eq!(proxy.url.as_deref(), Some("http://proxy.corp.local:8080"));
        validate_network_proxy_section(proxy).expect("valid proxy config");

        let serialized = cfg.to_toml_pretty().expect("serialize");
        let reparsed = LocalConfig::from_toml_str(&serialized).expect("reparse");
        assert_eq!(reparsed.network, cfg.network);

        // Aliases: manual_url and mode = "none"
        let aliased = r#"
[network.proxy]
mode = "none"
manual_url = "proxy.corp.local:3128"
"#;
        let acfg = LocalConfig::from_toml_str(aliased).expect("parse alias");
        let aproxy = acfg.network.proxy.as_ref().unwrap();
        assert_eq!(aproxy.mode, NetworkProxyMode::Direct);
        assert_eq!(aproxy.url.as_deref(), Some("proxy.corp.local:3128"));
        validate_network_proxy_section(aproxy).expect("valid aliased config");

        // Reject plaintext password in TOML
        let with_pw = r#"
[network.proxy]
mode = "manual"
url = "http://proxy.corp.local:8080"
password = "secret"
"#;
        let pw_cfg = LocalConfig::from_toml_str(with_pw).expect("parse with pw");
        let err = validate_network_proxy_section(pw_cfg.network.proxy.as_ref().unwrap())
            .expect_err("must reject password key");
        assert!(err.contains("forbidden") && !err.contains("secret"));

        // Reject userinfo in URL
        let err = validate_proxy_url_no_userinfo("http://alice:hunter2@proxy.corp.local:8080")
            .expect_err("must reject userinfo");
        assert!(!err.contains("hunter2") && err.contains("keychain"));

        // Reject SOCKS URL
        let err = validate_proxy_url_no_userinfo("socks5://proxy.corp.local:1080")
            .expect_err("must reject socks");
        assert!(err.contains("SOCKS"));

        // Reject manual mode without url
        let missing_url = NetworkProxySection {
            mode: NetworkProxyMode::Manual,
            ..Default::default()
        };
        assert!(validate_network_proxy_section(&missing_url).is_err());

        // Reject bare host without port
        assert!(validate_proxy_url_no_userinfo("proxy.corp.local").is_err());
        assert!(validate_proxy_url_no_userinfo("[::1]:8080").is_ok());
        assert!(validate_proxy_url_no_userinfo("http://proxy.corp.local").is_ok());
    }

    #[test]
    fn omitted_sync_kinds_discovers_custom_writable_skills_and_excludes_system_or_readonly() {
        let dir = tempfile::TempDir::new().unwrap();
        let data_dir = dir.path().join("data");
        let md_dir = crate::paths::WorkspaceLayout::new(&data_dir, "personal").markdown_dir();
        std::fs::create_dir_all(md_dir.join("skills")).unwrap();
        std::fs::create_dir_all(md_dir.join("instances/vendor")).unwrap();
        std::fs::create_dir_all(md_dir.join("instances/adr")).unwrap();
        std::fs::create_dir_all(md_dir.join("instances/workflow-run")).unwrap();
        std::fs::create_dir_all(md_dir.join("instances/inbox")).unwrap();

        // Linked sql_view rows skill -> writable companion Markdown instances (must be included!)
        std::fs::write(
            md_dir.join("skills/supplier.md"),
            "---\nkind: skill\nid: supplier\nbackend:\n  kind: sql_view\n  instances: rows\n  linked: true\n---\n# supplier\n",
        )
        .unwrap();
        // Plain markdown custom skill -> must be included!
        std::fs::write(
            md_dir.join("skills/invoice.md"),
            "---\nkind: skill\nid: invoice\n---\n# invoice\n",
        )
        .unwrap();
        // Read-only non-linked sql_view skill -> must be excluded!
        std::fs::write(
            md_dir.join("skills/erp_order.md"),
            "---\nkind: skill\nid: erp_order\nbackend:\n  kind: sql_view\n  source:\n    connector: json_dir\n    relation: orders\n---\n# erp_order\n",
        )
        .unwrap();
        // System skills -> must be excluded!
        std::fs::write(
            md_dir.join("skills/escurel.md"),
            "---\nkind: skill\nid: escurel\n---\n# escurel\n",
        )
        .unwrap();
        std::fs::write(
            md_dir.join("skills/escurel-agent.md"),
            "---\nkind: skill\nid: escurel-agent\n---\n# escurel-agent\n",
        )
        .unwrap();
        std::fs::write(
            md_dir.join("skills/workflow-run.md"),
            "---\nkind: skill\nid: workflow-run\n---\n# workflow-run\n",
        )
        .unwrap();
        // Instance dirs without skill files
        std::fs::write(md_dir.join("instances/vendor/acme.md"), "# Acme\n").unwrap();
        std::fs::write(md_dir.join("instances/adr/001.md"), "# ADR 001\n").unwrap();
        std::fs::write(md_dir.join("instances/workflow-run/r1.md"), "# Run 1\n").unwrap();
        std::fs::write(md_dir.join("instances/inbox/raw.md"), "# Raw\n").unwrap();

        let od_sync = SyncSection {
            kind: Some("onedrive".to_owned()),
            client_id: Some("cid-custom".to_owned()),
            kinds: None,
            ..Default::default()
        };
        let validated = validate_sync_section("personal", &od_sync, &data_dir, true).unwrap();
        for expected in ["supplier", "invoice", "vendor", "adr", "note", "document"] {
            assert!(
                validated.kinds.iter().any(|k| k == expected),
                "expected `{expected}` to be mirrored by default, got: {:?}",
                validated.kinds
            );
        }
        for forbidden in [
            "escurel",
            "escurel-agent",
            "workflow-run",
            "inbox",
            "erp_order",
        ] {
            assert!(
                !validated.kinds.iter().any(|k| k == forbidden),
                "expected `{forbidden}` to be excluded by default, got: {:?}",
                validated.kinds
            );
        }

        // Empty workspace falls back cleanly to DEFAULT_PEER_SYNC_KINDS with no exclusions.
        let empty_md = dir.path().join("empty-md");
        let empty_res = resolve_peer_sync_kinds(&empty_md, None).unwrap();
        assert_eq!(empty_res.mode, "auto");
        assert!(empty_res.excluded_kinds.is_empty());
        assert_eq!(
            empty_res.mirrored_kinds.len(),
            DEFAULT_PEER_SYNC_KINDS.len()
        );

        // Explicit `sync.kinds` allowlist is respected and surfaces excluded custom & system kinds.
        let explicit_res =
            resolve_peer_sync_kinds(&md_dir, Some(&["note".to_owned(), "supplier".to_owned()]))
                .unwrap();
        assert_eq!(explicit_res.mode, "explicit");
        assert_eq!(
            explicit_res.mirrored_kinds,
            vec!["note".to_owned(), "supplier".to_owned()]
        );
        assert!(
            explicit_res
                .excluded_kinds
                .iter()
                .any(|e| e.kind == "invoice" && e.reason == "not_in_allowlist")
        );
        assert!(
            explicit_res
                .excluded_kinds
                .iter()
                .any(|e| e.kind == "vendor" && e.reason == "not_in_allowlist")
        );
        assert!(
            explicit_res
                .excluded_kinds
                .iter()
                .any(|e| e.kind == "erp_order" && e.reason == "read_only_backend")
        );
        assert!(
            explicit_res
                .excluded_kinds
                .iter()
                .any(|e| e.kind == "workflow-run" && e.reason == "system_skill")
        );
        // Empty explicit list still fails closed.
        assert!(resolve_peer_sync_kinds(&md_dir, Some(&[])).is_err());
    }
}
