//! Binary discovery, AI client/sync-folder/env-key detection, and connect/doctor/mobile/ingest CLI bridges.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::configure_no_window;
use super::paths::{default_data_dir_for, validate_workspace_name};
use super::process::{cli_capture_timeout, run_cli_json_value, run_command_capture_via_tempfiles};
use super::types::{CliError, DetectedHarness, EnvLookup, RunnerStatus, TargetOs, non_empty_env};
use crate::sanitize::sanitize_cli_failure;

/// Recursive markdown file counts inside a workspace's visible `markdown/` tree.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkspaceContentCounts {
    pub skills: usize,
    pub instances: usize,
}

/// Discovery status of a supported local AI client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedClient {
    pub id: String,
    pub name: String,
    pub installed: bool,
    pub connected: bool,
    pub detail: String,
}

/// Embedding API key detected in the process environment (masked preview only).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedEnvKey {
    pub provider: String,
    pub env_var: String,
    pub masked_preview: String,
}

/// Ordered allowlist of standard environment variable names for a provider.
#[must_use]
pub fn provider_env_var_candidates(provider: &str) -> &'static [&'static str] {
    match provider {
        "gemini" => &[
            "GEMINI_API_KEY",
            "GOOGLE_API_KEY",
            "ESCUREL_EMBEDDING_GEMINI_API_KEY",
        ],
        "openai" => &["OPENAI_API_KEY", "ESCUREL_EMBEDDING_OPENAI_API_KEY"],
        "openrouter" => &["OPENROUTER_API_KEY"],
        _ => &[],
    }
}

/// Return `true` only if `env_var` is in the allowlist for `provider`.
#[must_use]
pub fn is_allowed_provider_env_var(provider: &str, env_var: &str) -> bool {
    provider_env_var_candidates(provider).contains(&env_var)
}

/// Produce a masked preview string without ever leaking the middle of a secret.
#[must_use]
pub fn mask_secret_preview(secret: &str) -> String {
    let chars: Vec<char> = secret.trim().chars().collect();
    if chars.len() >= 12 {
        let prefix: String = chars[..4].iter().collect();
        let suffix: String = chars[chars.len() - 4..].iter().collect();
        format!("{prefix}••••{suffix}")
    } else if chars.len() >= 6 {
        let prefix: String = chars[..2].iter().collect();
        format!("{prefix}••••")
    } else {
        "••••".to_owned()
    }
}

/// Detect standard provider API keys present in `env`, returning masked previews only.
#[must_use]
pub fn detect_provider_env_keys(env: &dyn EnvLookup) -> Vec<DetectedEnvKey> {
    let mut out = Vec::new();
    for provider in ["gemini", "openai", "openrouter"] {
        for &env_var in provider_env_var_candidates(provider) {
            if let Some(val) = non_empty_env(env, env_var) {
                out.push(DetectedEnvKey {
                    provider: provider.to_owned(),
                    env_var: env_var.to_owned(),
                    masked_preview: mask_secret_preview(&val),
                });
                break;
            }
        }
    }
    out
}

/// Cloud sync or Obsidian folder discovered on the user's machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DetectedSyncFolder {
    pub provider: String,
    pub label: String,
    pub path: PathBuf,
}

/// Supported 1-click AI client connector targets.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ClientTarget {
    ClaudeDesktop,
    ClaudeCode,
    AntigravityDesktop,
    AgyCli,
    ChatgptDesktop,
    Codex,
    Vscode,
}

impl ClientTarget {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ClaudeDesktop => "claude-desktop",
            Self::ClaudeCode => "claude-code",
            Self::AntigravityDesktop => "antigravity-desktop",
            Self::AgyCli => "agy-cli",
            Self::ChatgptDesktop => "chatgpt-desktop",
            Self::Codex => "codex",
            Self::Vscode => "vscode",
        }
    }
}

impl FromStr for ClientTarget {
    type Err = CliError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "claude-desktop" => Ok(Self::ClaudeDesktop),
            "claude-code" => Ok(Self::ClaudeCode),
            "antigravity-desktop" => Ok(Self::AntigravityDesktop),
            "agy-cli" => Ok(Self::AgyCli),
            "chatgpt-desktop" => Ok(Self::ChatgptDesktop),
            "codex" => Ok(Self::Codex),
            "vscode" => Ok(Self::Vscode),
            other => Err(CliError::new(format!("unknown client target: {other}"))),
        }
    }
}

/// Resolve the `escurel` CLI binary for the current OS.
///
/// Priority order:
/// 1. `ESCUREL_BIN` environment variable
/// 2. Bundled macOS helper (`<app>/Contents/Helpers/escurel`) when running from `<app>/Contents/MacOS`
/// 3. Sibling binary beside `escurel-desktop` (`exe_dir`)
/// 4. OS app-data cache (`<data_dir>/bin/current/escurel[.exe]`)
/// 5. `PATH`
#[must_use]
pub fn find_escurel_binary(env: &dyn EnvLookup, exe_dir: Option<&Path>) -> Option<PathBuf> {
    find_escurel_binary_for(TargetOs::current(), env, exe_dir, |p| p.is_file())
}

fn find_binary_for(
    os: TargetOs,
    env: &dyn EnvLookup,
    exe_dir: Option<&Path>,
    override_env_var: &str,
    exe_name: &str,
    is_file: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    // 1. Explicit env override.
    if let Some(explicit) = non_empty_env(env, override_env_var) {
        let p = PathBuf::from(explicit);
        if is_file(&p) {
            return Some(p);
        }
    }

    // 2. macOS app bundle Helpers directory (avoids case-insensitive collision in Contents/MacOS).
    // 3. Sibling binary next to escurel-desktop.
    if let Some(dir) = exe_dir {
        if os == TargetOs::MacOs
            && dir.file_name().and_then(|n| n.to_str()) == Some("MacOS")
            && let Some(contents_dir) = dir.parent()
            && contents_dir.file_name().and_then(|n| n.to_str()) == Some("Contents")
        {
            let helper = contents_dir.join("Helpers").join(exe_name);
            if is_file(&helper) {
                return Some(helper);
            }
        }
        let sibling = dir.join(exe_name);
        if is_file(&sibling) {
            return Some(sibling);
        }
    }

    // 4. OS app-data cached binary.
    if let Some(base) = default_data_dir_for(os, env) {
        let cached = base.join("bin").join("current").join(exe_name);
        if is_file(&cached) {
            return Some(cached);
        }
    }

    // 5. PATH fallback.
    if let Some(path_var) = non_empty_env(env, "PATH") {
        for dir in path_var.split(os.path_sep()) {
            let trimmed = dir.trim();
            if trimmed.is_empty() {
                continue;
            }
            let cand = Path::new(trimmed).join(exe_name);
            if is_file(&cand) {
                return Some(cand);
            }
        }
    }

    None
}

/// Resolve the `escurel` CLI binary for a specific [`TargetOs`] and file predicate.
#[must_use]
pub fn find_escurel_binary_for(
    os: TargetOs,
    env: &dyn EnvLookup,
    exe_dir: Option<&Path>,
    is_file: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    find_binary_for(os, env, exe_dir, "ESCUREL_BIN", os.exe_name(), is_file)
}

/// Resolve the `escurel-server` binary for the current OS.
///
/// Priority order:
/// 1. `ESCUREL_SERVER_BIN` environment variable
/// 2. Bundled macOS helper (`<app>/Contents/Helpers/escurel-server`) when running from `<app>/Contents/MacOS`
/// 3. Sibling binary beside `escurel-desktop` (`exe_dir`)
/// 4. OS app-data cache (`<data_dir>/bin/current/escurel-server[.exe]`)
/// 5. `PATH`
#[must_use]
pub fn find_server_binary(env: &dyn EnvLookup, exe_dir: Option<&Path>) -> Option<PathBuf> {
    find_server_binary_for(TargetOs::current(), env, exe_dir, |p| p.is_file())
}

/// Resolve the `escurel-server` binary for a specific [`TargetOs`] and file predicate.
#[must_use]
pub fn find_server_binary_for(
    os: TargetOs,
    env: &dyn EnvLookup,
    exe_dir: Option<&Path>,
    is_file: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    find_binary_for(
        os,
        env,
        exe_dir,
        "ESCUREL_SERVER_BIN",
        os.server_exe_name(),
        is_file,
    )
}

/// Resolve the optional built-in `escurel-echo-harness` binary beside the runner/desktop binary.
#[must_use]
pub fn find_echo_harness_binary(env: &dyn EnvLookup, exe_dir: Option<&Path>) -> Option<PathBuf> {
    find_binary_for(
        TargetOs::current(),
        env,
        exe_dir,
        "ESCUREL_ECHO_HARNESS_BIN",
        TargetOs::current().echo_harness_exe_name(),
        |p| p.is_file(),
    )
}

/// Ensure the built-in `echo` harness is reported as detected when `escurel-echo-harness` exists
/// or the active runner already advertises `echo`.
pub fn ensure_echo_harness_detected(
    detected: &mut Vec<DetectedHarness>,
    runner: Option<&RunnerStatus>,
    echo_bin: Option<&Path>,
) {
    if detected
        .iter()
        .any(|h| h.name.trim().eq_ignore_ascii_case("echo"))
    {
        return;
    }
    let runner_advertises_echo = runner.is_some_and(|r| {
        r.default_harness
            .as_deref()
            .is_some_and(|h| h.trim().eq_ignore_ascii_case("echo"))
            || r.allowed_harnesses
                .iter()
                .any(|h| h.trim().eq_ignore_ascii_case("echo"))
    });
    if let Some(path) = echo_bin {
        detected.push(DetectedHarness {
            name: "echo".to_owned(),
            path: path.to_string_lossy().into_owned(),
        });
    } else if runner_advertises_echo {
        detected.push(DetectedHarness {
            name: "echo".to_owned(),
            path: "built-in".to_owned(),
        });
    }
}

/// Resolve the `escurel-runner` sidecar binary for the current OS.
///
/// Priority order:
/// 1. `ESCUREL_RUNNER_BIN` environment variable
/// 2. Bundled macOS helper (`<app>/Contents/Helpers/escurel-runner`) when running from `<app>/Contents/MacOS`
/// 3. Sibling binary beside `escurel-desktop` (`exe_dir`)
/// 4. OS app-data cache (`<data_dir>/bin/current/escurel-runner[.exe]`)
/// 5. `PATH`
#[must_use]
pub fn find_runner_binary(env: &dyn EnvLookup, exe_dir: Option<&Path>) -> Option<PathBuf> {
    find_runner_binary_for(TargetOs::current(), env, exe_dir, |p| p.is_file())
}

/// Resolve the `escurel-runner` binary for a specific [`TargetOs`] and file predicate.
#[must_use]
pub fn find_runner_binary_for(
    os: TargetOs,
    env: &dyn EnvLookup,
    exe_dir: Option<&Path>,
    is_file: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    find_binary_for(
        os,
        env,
        exe_dir,
        "ESCUREL_RUNNER_BIN",
        os.runner_exe_name(),
        is_file,
    )
}

fn push_unique(
    out: &mut Vec<DetectedSyncFolder>,
    seen: &mut BTreeSet<PathBuf>,
    provider: &str,
    label: impl Into<String>,
    path: PathBuf,
) {
    if path.is_dir() && seen.insert(path.clone()) {
        out.push(DetectedSyncFolder {
            provider: provider.to_owned(),
            label: label.into(),
            path,
        });
    }
}

fn scan_obsidian_vaults(
    dir: &Path,
    out: &mut Vec<DetectedSyncFolder>,
    seen: &mut BTreeSet<PathBuf>,
) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    let mut children: Vec<PathBuf> = entries
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.is_dir())
        .collect();
    children.sort();
    for child in children {
        if child.join(".obsidian").is_dir() {
            let name = child
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("Vault");
            push_unique(out, seen, "obsidian", format!("Obsidian: {name}"), child);
        }
    }
}

/// Detect existing OneDrive, Google Drive, iCloud Drive, Dropbox, and Obsidian folders under `home`.
#[must_use]
pub fn detect_sync_folders(home: &Path) -> Vec<DetectedSyncFolder> {
    let mut out = Vec::new();
    let mut seen = BTreeSet::new();
    let mut cloud_roots = Vec::new();

    // Direct home cloud folders.
    let direct_candidates = [
        ("onedrive", "OneDrive", home.join("OneDrive")),
        ("google_drive", "Google Drive", home.join("Google Drive")),
        (
            "google_drive",
            "Google Drive (My Drive)",
            home.join("My Drive"),
        ),
        (
            "icloud",
            "iCloud Drive",
            home.join("Library")
                .join("Mobile Documents")
                .join("com~apple~CloudDocs"),
        ),
        ("dropbox", "Dropbox", home.join("Dropbox")),
    ];
    for (provider, label, path) in direct_candidates {
        if path.is_dir() {
            cloud_roots.push(path.clone());
            push_unique(&mut out, &mut seen, provider, label, path);
        }
    }

    // macOS File Provider CloudStorage roots (e.g. OneDrive-Personal, GoogleDrive-user@example.com).
    let cloud_storage = home.join("Library").join("CloudStorage");
    if let Ok(entries) = std::fs::read_dir(&cloud_storage) {
        let mut children: Vec<PathBuf> = entries
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.is_dir())
            .collect();
        children.sort();
        for child in children {
            let Some(name) = child
                .file_name()
                .and_then(|n| n.to_str())
                .map(str::to_owned)
            else {
                continue;
            };
            if name.starts_with("OneDrive") {
                cloud_roots.push(child.clone());
                push_unique(&mut out, &mut seen, "onedrive", name, child);
            } else if name.starts_with("GoogleDrive") {
                cloud_roots.push(child.clone());
                push_unique(&mut out, &mut seen, "google_drive", name, child);
            } else if name.starts_with("Dropbox") {
                cloud_roots.push(child.clone());
                push_unique(&mut out, &mut seen, "dropbox", name, child);
            }
        }
    }

    // Obsidian vaults inside home, Documents, and detected cloud folders (1 level deep).
    scan_obsidian_vaults(home, &mut out, &mut seen);
    scan_obsidian_vaults(&home.join("Documents"), &mut out, &mut seen);
    for root in cloud_roots {
        scan_obsidian_vaults(&root, &mut out, &mut seen);
    }

    out
}

fn count_md_files_recursive(dir: &Path) -> usize {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return 0;
    };
    let mut total = 0usize;
    for entry in entries.flatten() {
        let path = entry.path();
        let Ok(file_type) = entry.file_type() else {
            continue;
        };
        if file_type.is_dir() {
            total += count_md_files_recursive(&path);
        } else if file_type.is_file()
            && path
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("md"))
        {
            total += 1;
        }
    }
    total
}

/// Recursively count `.md` files in `markdown/skills` and `markdown/instances`.
#[must_use]
pub fn count_workspace_content(workspace_dir: &Path) -> WorkspaceContentCounts {
    let markdown_root = workspace_dir.join("markdown");
    WorkspaceContentCounts {
        skills: count_md_files_recursive(&markdown_root.join("skills")),
        instances: count_md_files_recursive(&markdown_root.join("instances")),
    }
}

fn client_detail(installed: bool, connected: bool) -> String {
    match (installed, connected) {
        (true, true) => "Installed · Connected".to_owned(),
        (true, false) => "Installed · Not connected".to_owned(),
        (false, true) => "Config found · Connected".to_owned(),
        (false, false) => "Not detected".to_owned(),
    }
}

fn find_binary_on_path(os: TargetOs, env: &dyn EnvLookup, names: &[&str]) -> bool {
    let Some(path_var) = non_empty_env(env, "PATH") else {
        return false;
    };
    for dir in path_var.split(os.path_sep()) {
        let trimmed = dir.trim();
        if trimmed.is_empty() {
            continue;
        }
        let base = Path::new(trimmed);
        for name in names {
            if base.join(name).is_file() {
                return true;
            }
        }
    }
    false
}

fn dir_has_entry_prefix(dir: &Path, prefixes: &[&str]) -> bool {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return false;
    };
    entries.flatten().any(|entry| {
        let name = entry.file_name();
        let Some(name_str) = name.to_str() else {
            return false;
        };
        prefixes.iter().any(|prefix| name_str.starts_with(prefix))
    })
}

fn json_has_escurel_mcp_server(path: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    if let Ok(val) = serde_json::from_str::<Value>(&text)
        && let Some(servers) = val.get("mcpServers").and_then(Value::as_object)
    {
        return servers
            .keys()
            .any(|k| k == "escurel" || k.starts_with("escurel-"));
    }
    false
}

fn toml_has_escurel_mcp_server(path: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    text.lines().any(|line| {
        let trimmed = line.trim();
        trimmed.starts_with("[mcp_servers.escurel")
            || trimmed.starts_with("[mcp_servers.\"escurel")
            || trimmed.starts_with("[mcp_servers.'escurel")
    })
}

fn vscode_settings_has_escurel(path: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(path) else {
        return false;
    };
    text.contains("\"escurel.gatewayUrl\"") || text.contains("\"escurel.workspace\"")
}

fn claude_desktop_config_path_for(os: TargetOs, env: &dyn EnvLookup, home: &Path) -> PathBuf {
    match os {
        TargetOs::MacOs => home
            .join("Library")
            .join("Application Support")
            .join("Claude")
            .join("claude_desktop_config.json"),
        TargetOs::Windows => non_empty_env(env, "APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData").join("Roaming"))
            .join("Claude")
            .join("claude_desktop_config.json"),
        TargetOs::Linux => non_empty_env(env, "XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"))
            .join("Claude")
            .join("claude_desktop_config.json"),
    }
}

fn vscode_settings_path_for(os: TargetOs, env: &dyn EnvLookup, home: &Path) -> PathBuf {
    match os {
        TargetOs::MacOs => home
            .join("Library")
            .join("Application Support")
            .join("Code")
            .join("User")
            .join("settings.json"),
        TargetOs::Windows => non_empty_env(env, "APPDATA")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join("AppData").join("Roaming"))
            .join("Code")
            .join("User")
            .join("settings.json"),
        TargetOs::Linux => non_empty_env(env, "XDG_CONFIG_HOME")
            .map(PathBuf::from)
            .unwrap_or_else(|| home.join(".config"))
            .join("Code")
            .join("User")
            .join("settings.json"),
    }
}

/// Detect installed and connected status for all 7 supported AI clients without mutating files.
#[must_use]
pub fn detect_ai_clients_for(
    os: TargetOs,
    env: &dyn EnvLookup,
    home: &Path,
) -> Vec<DetectedClient> {
    // 1. Claude Desktop
    let cd_cfg = claude_desktop_config_path_for(os, env, home);
    let cd_app_exists = os == TargetOs::MacOs && Path::new("/Applications/Claude.app").is_dir();
    let cd_installed =
        cd_app_exists || cd_cfg.is_file() || cd_cfg.parent().is_some_and(Path::is_dir);
    let cd_connected = cd_cfg.is_file() && json_has_escurel_mcp_server(&cd_cfg);

    // 2. Claude Code
    let cc_cfg = home.join(".claude.json");
    let cc_bin_names: &[&str] = if os == TargetOs::Windows {
        &["claude.exe", "claude.cmd", "claude"]
    } else {
        &["claude"]
    };
    let cc_installed = cc_cfg.is_file()
        || home.join(".claude").is_dir()
        || find_binary_on_path(os, env, cc_bin_names);
    let cc_connected = cc_cfg.is_file() && json_has_escurel_mcp_server(&cc_cfg);

    // Shared paths for Antigravity Desktop & AGY CLI
    let ag_cfg = home.join(".gemini").join("config").join("mcp_config.json");
    let ag_legacy_dir = home.join(".gemini").join("antigravity");
    let ag_legacy_cfg = ag_legacy_dir.join("mcp_config.json");
    let localappdata = non_empty_env(env, "LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join("AppData").join("Local"));
    let appdata = non_empty_env(env, "APPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join("AppData").join("Roaming"));
    let xdg_config = non_empty_env(env, "XDG_CONFIG_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".config"));

    // 3. Antigravity Desktop
    let ag_bin_names: &[&str] = if os == TargetOs::Windows {
        &["antigravity.exe", "antigravity.cmd", "antigravity"]
    } else {
        &["antigravity"]
    };
    let ag_app_exists = match os {
        TargetOs::MacOs => Path::new("/Applications/Antigravity.app").is_dir(),
        TargetOs::Windows => {
            localappdata.join("Programs").join("Antigravity").is_dir()
                || localappdata.join("Programs").join("antigravity").is_dir()
        }
        TargetOs::Linux => false,
    };
    let ag_installed =
        ag_app_exists || ag_legacy_dir.is_dir() || find_binary_on_path(os, env, ag_bin_names);
    let ag_connected =
        json_has_escurel_mcp_server(&ag_cfg) || json_has_escurel_mcp_server(&ag_legacy_cfg);

    // 4. AGY CLI
    let agy_bin_names: &[&str] = if os == TargetOs::Windows {
        &["agy.exe", "agy.cmd", "agy"]
    } else {
        &["agy"]
    };
    let agy_installed = find_binary_on_path(os, env, agy_bin_names)
        || home.join(".gemini").join("antigravity-cli").is_dir();
    let agy_connected = json_has_escurel_mcp_server(&ag_cfg);

    // Shared Codex config path (used by ChatGPT Desktop & Codex)
    let codex_dir = non_empty_env(env, "CODEX_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| home.join(".codex"));
    let codex_cfg = codex_dir.join("config.toml");
    let codex_connected = codex_cfg.is_file() && toml_has_escurel_mcp_server(&codex_cfg);

    // 5. ChatGPT Desktop
    let chatgpt_installed = match os {
        TargetOs::MacOs => {
            Path::new("/Applications/ChatGPT.app").is_dir()
                || home
                    .join("Library")
                    .join("Application Support")
                    .join("com.openai.chat")
                    .is_dir()
        }
        TargetOs::Windows => {
            appdata.join("ChatGPT").is_dir()
                || dir_has_entry_prefix(
                    &localappdata.join("Packages"),
                    &["OpenAI.ChatGPT", "OpenAI.Codex"],
                )
                || find_binary_on_path(os, env, &["chatgpt.exe", "chatgpt.cmd", "chatgpt"])
        }
        TargetOs::Linux => {
            xdg_config.join("ChatGPT").is_dir() || find_binary_on_path(os, env, &["chatgpt"])
        }
    };
    let chatgpt_connected = codex_connected;

    // 6. Codex
    let codex_bin_names: &[&str] = if os == TargetOs::Windows {
        &["codex.exe", "codex.cmd", "codex"]
    } else {
        &["codex"]
    };
    let codex_installed =
        codex_cfg.is_file() || codex_dir.is_dir() || find_binary_on_path(os, env, codex_bin_names);

    // 7. VS Code
    let vscode_cfg = vscode_settings_path_for(os, env, home);
    let vscode_app_exists =
        os == TargetOs::MacOs && Path::new("/Applications/Visual Studio Code.app").is_dir();
    let vscode_bin_names: &[&str] = if os == TargetOs::Windows {
        &["code.cmd", "code.exe", "code"]
    } else {
        &["code"]
    };
    let vscode_app_dir = vscode_cfg.parent().and_then(Path::parent);
    let vscode_installed = vscode_app_exists
        || vscode_cfg.is_file()
        || vscode_app_dir.is_some_and(Path::is_dir)
        || find_binary_on_path(os, env, vscode_bin_names);
    let vscode_connected = vscode_cfg.is_file() && vscode_settings_has_escurel(&vscode_cfg);

    vec![
        DetectedClient {
            id: "claude-desktop".to_owned(),
            name: "Claude Desktop".to_owned(),
            installed: cd_installed,
            connected: cd_connected,
            detail: client_detail(cd_installed, cd_connected),
        },
        DetectedClient {
            id: "claude-code".to_owned(),
            name: "Claude Code".to_owned(),
            installed: cc_installed,
            connected: cc_connected,
            detail: client_detail(cc_installed, cc_connected),
        },
        DetectedClient {
            id: "antigravity-desktop".to_owned(),
            name: "Antigravity Desktop".to_owned(),
            installed: ag_installed,
            connected: ag_connected,
            detail: client_detail(ag_installed, ag_connected),
        },
        DetectedClient {
            id: "agy-cli".to_owned(),
            name: "AGY CLI".to_owned(),
            installed: agy_installed,
            connected: agy_connected,
            detail: client_detail(agy_installed, agy_connected),
        },
        DetectedClient {
            id: "chatgpt-desktop".to_owned(),
            name: "ChatGPT Desktop".to_owned(),
            installed: chatgpt_installed,
            connected: chatgpt_connected,
            detail: client_detail(chatgpt_installed, chatgpt_connected),
        },
        DetectedClient {
            id: "codex".to_owned(),
            name: "Codex".to_owned(),
            installed: codex_installed,
            connected: codex_connected,
            detail: client_detail(codex_installed, codex_connected),
        },
        DetectedClient {
            id: "vscode".to_owned(),
            name: "VS Code".to_owned(),
            installed: vscode_installed,
            connected: vscode_connected,
            detail: client_detail(vscode_installed, vscode_connected),
        },
    ]
}

/// Build CLI arguments for `escurel connect <client>`.
#[must_use]
pub fn build_connect_args(client: ClientTarget) -> Vec<String> {
    vec!["connect".to_owned(), client.as_str().to_owned()]
}

/// Build CLI arguments for `escurel [--workspace <ws>] ingest <paths...> --recursive`.
///
/// Returns an empty `Vec` when `paths` is empty.
#[must_use]
pub fn build_ingest_args_for_workspace(workspace: Option<&str>, paths: &[PathBuf]) -> Vec<String> {
    if paths.is_empty() {
        return Vec::new();
    }
    let mut args = Vec::with_capacity(paths.len() + 4);
    if let Some(ws) = workspace.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--workspace".to_owned());
        args.push(ws.to_owned());
    }
    args.push("ingest".to_owned());
    for p in paths {
        args.push(p.to_string_lossy().into_owned());
    }
    args.push("--recursive".to_owned());
    args
}

/// Build CLI arguments for `escurel ingest <paths...> --recursive`.
///
/// Returns an empty `Vec` when `paths` is empty.
#[must_use]
pub fn build_ingest_args(paths: &[PathBuf]) -> Vec<String> {
    build_ingest_args_for_workspace(None, paths)
}

/// Invoke `escurel doctor` and return the parsed JSON report.
///
/// `escurel doctor` exits with status `1` whenever any check reports `ok: false`
/// while still emitting the complete diagnostic JSON report on stdout; accept
/// that report so Desktop Health Check can render unhealthy diagnostics cleanly.
pub fn run_doctor(bin: &Path) -> Result<Value, CliError> {
    let args = ["doctor".to_owned()];
    let mut cmd = Command::new(bin);
    cmd.args(&args);
    configure_no_window(&mut cmd);
    let timeout = cli_capture_timeout(&args);
    let (status, stdout_bytes, stderr_bytes) =
        run_command_capture_via_tempfiles(&mut cmd, bin, &args, timeout)?;
    let stdout = String::from_utf8_lossy(&stdout_bytes);
    let stderr = String::from_utf8_lossy(&stderr_bytes);
    if let Ok(val) = serde_json::from_str::<Value>(&stdout)
        && val.is_object()
        && val.get("ok").and_then(Value::as_bool).is_some()
        && val.get("checks").and_then(Value::as_array).is_some()
    {
        return Ok(val);
    }
    if !status.success() {
        let detail = if !stderr.trim().is_empty() {
            stderr.trim().to_owned()
        } else if !stdout.trim().is_empty() {
            stdout.trim().to_owned()
        } else {
            format!("exit status {status}")
        };
        return Err(CliError::new(sanitize_cli_failure(&detail)));
    }
    serde_json::from_str(&stdout)
        .map_err(|e| CliError::new(format!("invalid JSON from `escurel doctor`: {e}")))
}

/// Build CLI arguments for `escurel mobile status --json`.
#[must_use]
pub fn build_mobile_status_args() -> Vec<String> {
    vec![
        "mobile".to_owned(),
        "status".to_owned(),
        "--json".to_owned(),
    ]
}

/// Build CLI arguments for `escurel [--workspace <ws>] mobile pair [--url <url>] [--label <label>] --json`.
pub fn build_mobile_pair_args(
    workspace: &str,
    url: Option<&str>,
    label: Option<&str>,
) -> Result<Vec<String>, String> {
    let ws = workspace.trim();
    validate_workspace_name(ws)?;
    let mut args = vec![
        "--workspace".to_owned(),
        ws.to_owned(),
        "mobile".to_owned(),
        "pair".to_owned(),
    ];
    if let Some(u) = url.map(str::trim).filter(|s| !s.is_empty()) {
        let validated = crate::http_client::validate_gateway_url(u)?;
        args.push("--url".to_owned());
        args.push(validated);
    }
    if let Some(l) = label.map(str::trim).filter(|s| !s.is_empty()) {
        if l.chars().any(char::is_control) {
            return Err("device label must not contain control characters".to_owned());
        }
        args.push("--label".to_owned());
        args.push(l.to_owned());
    }
    args.push("--json".to_owned());
    Ok(args)
}

/// Build CLI arguments for `escurel mobile unpair (<id> | --all) --json`.
pub fn build_mobile_unpair_args(id: Option<&str>, all: bool) -> Result<Vec<String>, String> {
    let clean_id = id.map(str::trim).filter(|s| !s.is_empty());
    match (clean_id, all) {
        (Some(_), true) => Err("specify either a device id or --all, not both".to_owned()),
        (None, false) => Err("specify a device id or --all".to_owned()),
        (None, true) => Ok(vec![
            "mobile".to_owned(),
            "unpair".to_owned(),
            "--all".to_owned(),
            "--json".to_owned(),
        ]),
        (Some(tok_id), false) => {
            if tok_id.chars().any(|c| c.is_control() || c.is_whitespace()) {
                return Err(
                    "device id must not contain whitespace or control characters".to_owned(),
                );
            }
            if tok_id.starts_with('-') {
                return Err("device id must not start with '-'".to_owned());
            }
            Ok(vec![
                "mobile".to_owned(),
                "unpair".to_owned(),
                tok_id.to_owned(),
                "--json".to_owned(),
            ])
        }
    }
}

/// Invoke `escurel mobile status --json`.
pub fn run_mobile_status(bin: &Path) -> Result<Value, CliError> {
    run_cli_json_value(bin, &build_mobile_status_args())
}

/// Invoke `escurel [--workspace <ws>] mobile pair [--url <url>] [--label <label>] --json`.
pub fn run_mobile_pair(
    bin: &Path,
    workspace: &str,
    url: Option<&str>,
    label: Option<&str>,
) -> Result<Value, CliError> {
    let args = build_mobile_pair_args(workspace, url, label).map_err(CliError::new)?;
    run_cli_json_value(bin, &args)
}

/// Invoke `escurel mobile unpair (<id> | --all) --json`.
pub fn run_mobile_unpair(bin: &Path, id: Option<&str>, all: bool) -> Result<Value, CliError> {
    let args = build_mobile_unpair_args(id, all).map_err(CliError::new)?;
    run_cli_json_value(bin, &args)
}

/// Invoke `escurel connect <client>`.
pub fn run_connect(bin: &Path, client: ClientTarget) -> Result<Value, CliError> {
    let args = build_connect_args(client);
    run_cli_json_value(bin, &args)
}

/// Invoke `escurel [--workspace <ws>] ingest <paths...> --recursive`.
pub fn run_ingest_for_workspace(
    bin: &Path,
    workspace: Option<&str>,
    paths: &[PathBuf],
) -> Result<Value, CliError> {
    if let Some(ws) = workspace.map(str::trim).filter(|s| !s.is_empty()) {
        validate_workspace_name(ws).map_err(CliError::new)?;
    }
    let args = build_ingest_args_for_workspace(workspace, paths);
    if args.is_empty() {
        return Err(CliError::new("no files or folders provided for ingest"));
    }
    run_cli_json_value(bin, &args)
}

/// Invoke `escurel ingest <paths...> --recursive`.
pub fn run_ingest(bin: &Path, paths: &[PathBuf]) -> Result<Value, CliError> {
    run_ingest_for_workspace(bin, None, paths)
}
