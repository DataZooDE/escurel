//! `escurel connect <claude-code|claude-desktop|antigravity-desktop|agy-cli|chatgpt-desktop|codex|vscode>`
//! — one-command client wiring with embedded `.vsix` support.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use clap::{Args, Subcommand, ValueEnum};
use escurel_types::ToolProfile;
use serde_json::{Value, json};
use tempfile::NamedTempFile;

use crate::json_file::{
    JsonWriteOutcome, backup_and_write_json, read_json_object, resolve_write_target,
};
use crate::local::{self, non_empty_env};
use crate::mcp_stdio::profile_value_parser;
use crate::output::strip_ansi;

include!(concat!(env!("OUT_DIR"), "/embedded_vsix.rs"));

#[derive(Subcommand, Debug)]
pub enum ConnectCmd {
    /// Register an `escurel-<workspace>` stdio MCP entry (and optional `escurel-kb-<workspace>` skill) for Claude Code.
    ClaudeCode(ClaudeCodeArgs),
    /// Backup and merge an `escurel-<workspace>` stdio MCP entry into `claude_desktop_config.json`.
    ClaudeDesktop(ClaudeDesktopArgs),
    /// Backup and merge an `escurel-<workspace>` stdio MCP entry into Antigravity `mcp_config.json`.
    AntigravityDesktop(AntigravityDesktopArgs),
    /// Register an `escurel-<workspace>` stdio MCP entry (and optional `escurel-kb-<workspace>` skill) for AGY CLI.
    AgyCli(AgyCliArgs),
    /// Wire OpenAI local runtime `config.toml` and emit a manual STDIO snippet for ChatGPT Desktop.
    ChatgptDesktop(ChatgptDesktopArgs),
    /// Backup and merge an `[mcp_servers.escurel-<workspace>]` stdio MCP entry into Codex `config.toml`.
    Codex(CodexArgs),
    /// Install the embedded (or specified) `.vsix` extension and configure VS Code `settings.json`.
    Vscode(VscodeArgs),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum ClaudeScope {
    User,
    Project,
}

impl ClaudeScope {
    const fn as_str(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Project => "project",
        }
    }
}

#[derive(Args, Debug)]
pub struct ClaudeCodeArgs {
    /// Config scope (`user` writes `~/.claude.json`; `project` writes `./.mcp.json`).
    #[arg(long, value_enum, default_value_t = ClaudeScope::User)]
    pub scope: ClaudeScope,
    /// MCP tool profile (`personal`, `knowledge`, `agent`, `full`).
    #[arg(long, value_parser = profile_value_parser(), default_value_t = ToolProfile::Personal)]
    pub profile: ToolProfile,
    /// Preview changes without modifying any files.
    #[arg(long)]
    pub dry_run: bool,
    /// Write a concise `escurel-kb` skill snippet (`SKILL.md`).
    #[arg(
        long,
        default_value_t = true,
        num_args = 0..=1,
        default_missing_value = "true",
        action = clap::ArgAction::Set
    )]
    pub skill: bool,
    /// Skip writing the `escurel-kb` skill snippet.
    #[arg(long)]
    pub no_skill: bool,
}

#[derive(Args, Debug)]
pub struct ClaudeDesktopArgs {
    /// MCP tool profile (`personal`, `knowledge`, `agent`, `full`).
    #[arg(long, value_parser = profile_value_parser(), default_value_t = ToolProfile::Personal)]
    pub profile: ToolProfile,
    /// Override path to `claude_desktop_config.json`.
    #[arg(long)]
    pub config_path: Option<PathBuf>,
    /// Preview changes without modifying any files.
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Args, Debug)]
pub struct AntigravityDesktopArgs {
    /// MCP tool profile (`personal`, `knowledge`, `agent`, `full`).
    #[arg(long, value_parser = profile_value_parser(), default_value_t = ToolProfile::Personal)]
    pub profile: ToolProfile,
    /// Override path to `~/.gemini/config/mcp_config.json`.
    #[arg(long)]
    pub config_path: Option<PathBuf>,
    /// Preview changes without modifying any files.
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Args, Debug)]
pub struct AgyCliArgs {
    /// MCP tool profile (`personal`, `knowledge`, `agent`, `full`).
    #[arg(long, value_parser = profile_value_parser(), default_value_t = ToolProfile::Personal)]
    pub profile: ToolProfile,
    /// Override path to `~/.gemini/config/mcp_config.json`.
    #[arg(long)]
    pub config_path: Option<PathBuf>,
    /// Preview changes without modifying any files.
    #[arg(long)]
    pub dry_run: bool,
    /// Write a concise `escurel-kb` skill snippet (`SKILL.md`).
    #[arg(
        long,
        default_value_t = true,
        num_args = 0..=1,
        default_missing_value = "true",
        action = clap::ArgAction::Set
    )]
    pub skill: bool,
    /// Skip writing the `escurel-kb` skill snippet.
    #[arg(long)]
    pub no_skill: bool,
}

#[derive(Args, Debug)]
pub struct ChatgptDesktopArgs {
    /// MCP tool profile (`personal`, `knowledge`, `agent`, `full`).
    #[arg(long, value_parser = profile_value_parser(), default_value_t = ToolProfile::Personal)]
    pub profile: ToolProfile,
    /// Override path to `config.toml` (defaults to `$CODEX_HOME/config.toml` or `~/.codex/config.toml`).
    #[arg(long)]
    pub config_path: Option<PathBuf>,
    /// Preview changes without modifying any files.
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Args, Debug)]
pub struct CodexArgs {
    /// MCP tool profile (`personal`, `knowledge`, `agent`, `full`).
    #[arg(long, value_parser = profile_value_parser(), default_value_t = ToolProfile::Personal)]
    pub profile: ToolProfile,
    /// Override path to Codex `config.toml` (defaults to `$CODEX_HOME/config.toml` or `~/.codex/config.toml`).
    #[arg(long)]
    pub config_path: Option<PathBuf>,
    /// Preview changes without modifying any files.
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Args, Debug)]
pub struct VscodeArgs {
    /// VS Code CLI binary (`code`, `code-insiders`, `cursor`, or a path).
    #[arg(long, default_value = "code")]
    pub code_bin: String,
    /// Override path to the `.vsix` package (falls back to embedded `.vsix` or `editors/vscode/*.vsix`).
    #[arg(long)]
    pub vsix: Option<PathBuf>,
    /// Override path to VS Code user `settings.json`.
    #[arg(long)]
    pub settings_path: Option<PathBuf>,
    /// Preview actions without installing the extension or writing `settings.json`.
    #[arg(long)]
    pub dry_run: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TargetOs {
    Macos,
    Windows,
    Linux,
}

const fn current_os() -> TargetOs {
    if cfg!(target_os = "macos") {
        TargetOs::Macos
    } else if cfg!(target_os = "windows") {
        TargetOs::Windows
    } else {
        TargetOs::Linux
    }
}

fn home_dir() -> Result<PathBuf> {
    non_empty_env("HOME")
        .or_else(|| non_empty_env("USERPROFILE"))
        .map(PathBuf::from)
        .context("cannot resolve HOME or USERPROFILE")
}

fn claude_desktop_config_path_for(
    os: TargetOs,
    home: Option<&str>,
    appdata: Option<&str>,
    xdg_config: Option<&str>,
) -> Result<PathBuf> {
    match os {
        TargetOs::Macos => {
            let h = home.context("cannot resolve HOME for claude_desktop_config.json")?;
            Ok(PathBuf::from(h)
                .join("Library")
                .join("Application Support")
                .join("Claude")
                .join("claude_desktop_config.json"))
        }
        TargetOs::Windows => {
            if let Some(ad) = appdata {
                return Ok(PathBuf::from(ad)
                    .join("Claude")
                    .join("claude_desktop_config.json"));
            }
            let h = home.context("cannot resolve APPDATA or USERPROFILE for Claude Desktop")?;
            Ok(PathBuf::from(h)
                .join("AppData")
                .join("Roaming")
                .join("Claude")
                .join("claude_desktop_config.json"))
        }
        TargetOs::Linux => {
            if let Some(xdg) = xdg_config {
                return Ok(PathBuf::from(xdg)
                    .join("Claude")
                    .join("claude_desktop_config.json"));
            }
            let h = home.context("cannot resolve XDG_CONFIG_HOME or HOME for Claude Desktop")?;
            Ok(PathBuf::from(h)
                .join(".config")
                .join("Claude")
                .join("claude_desktop_config.json"))
        }
    }
}

fn vscode_app_dir_name(code_bin: &str) -> &'static str {
    let lower = Path::new(code_bin)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or(code_bin)
        .to_ascii_lowercase();
    if lower.contains("cursor") {
        "Cursor"
    } else if lower.contains("insiders") {
        "Code - Insiders"
    } else {
        "Code"
    }
}

fn vscode_settings_path_for(
    os: TargetOs,
    code_bin: &str,
    home: Option<&str>,
    appdata: Option<&str>,
    xdg_config: Option<&str>,
) -> Result<PathBuf> {
    let app = vscode_app_dir_name(code_bin);
    match os {
        TargetOs::Macos => {
            let h = home.context("cannot resolve HOME for VS Code settings.json")?;
            Ok(PathBuf::from(h)
                .join("Library")
                .join("Application Support")
                .join(app)
                .join("User")
                .join("settings.json"))
        }
        TargetOs::Windows => {
            if let Some(ad) = appdata {
                return Ok(PathBuf::from(ad)
                    .join(app)
                    .join("User")
                    .join("settings.json"));
            }
            let h = home.context("cannot resolve APPDATA or USERPROFILE for VS Code")?;
            Ok(PathBuf::from(h)
                .join("AppData")
                .join("Roaming")
                .join(app)
                .join("User")
                .join("settings.json"))
        }
        TargetOs::Linux => {
            if let Some(xdg) = xdg_config {
                return Ok(PathBuf::from(xdg)
                    .join(app)
                    .join("User")
                    .join("settings.json"));
            }
            let h = home.context("cannot resolve XDG_CONFIG_HOME or HOME for VS Code")?;
            Ok(PathBuf::from(h)
                .join(".config")
                .join(app)
                .join("User")
                .join("settings.json"))
        }
    }
}

/// Resolve the command path written into AI client configs.
/// If running from a versioned launcher cache `<...>/bin/<version>/escurel[.exe]`
/// and `<...>/bin/current/escurel[.exe]` exists, emit the stable `current` path
/// so binary upgrades never orphan wired clients.
fn canonical_launcher_command(exe: &Path) -> String {
    if let Some(file_name) = exe.file_name()
        && let Some(ver_dir) = exe.parent()
        && let Some(ver_name) = ver_dir.file_name().and_then(|n| n.to_str())
        && ver_name != "current"
        && let Some(bin_dir) = ver_dir.parent()
        && bin_dir.file_name().and_then(|n| n.to_str()) == Some("bin")
    {
        let current_exe = bin_dir.join("current").join(file_name);
        if current_exe.exists() {
            return current_exe.display().to_string();
        }
    }
    exe.display().to_string()
}

fn resolve_escurel_command() -> String {
    std::env::current_exe()
        .ok()
        .filter(|p| p.exists())
        .map(|p| canonical_launcher_command(&p))
        .unwrap_or_else(|| "escurel".to_owned())
}

fn resolve_code_bin(bin: &str) -> PathBuf {
    let path_dirs: Vec<PathBuf> = std::env::var_os("PATH")
        .map(|p| std::env::split_paths(&p).collect())
        .unwrap_or_default();
    resolve_code_bin_for(current_os(), bin, &path_dirs, |p| p.is_file())
}

fn resolve_code_bin_for(
    os: TargetOs,
    bin: &str,
    path_dirs: &[PathBuf],
    file_exists: impl Fn(&Path) -> bool,
) -> PathBuf {
    let p = Path::new(bin);
    if bin.contains('/') || bin.contains('\\') {
        if os == TargetOs::Windows && p.extension().is_none() && !file_exists(p) {
            for ext in ["exe", "cmd"] {
                let cand = PathBuf::from(format!("{bin}.{ext}"));
                if file_exists(&cand) {
                    return cand;
                }
            }
        }
        return p.to_path_buf();
    }

    match os {
        TargetOs::Windows => {
            if p.extension().is_some() {
                return p.to_path_buf();
            }
            for dir in path_dirs {
                for ext in ["exe", "cmd"] {
                    let cand = dir.join(format!("{bin}.{ext}"));
                    if file_exists(&cand) {
                        return cand;
                    }
                }
            }
            PathBuf::from(bin)
        }
        TargetOs::Macos => {
            for dir in path_dirs {
                let cand = dir.join(bin);
                if file_exists(&cand) {
                    return cand;
                }
            }
            let mac_bundle = match bin {
                "code" => Some(Path::new(
                    "/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code",
                )),
                "code-insiders" => Some(Path::new(
                    "/Applications/Visual Studio Code - Insiders.app/Contents/Resources/app/bin/code",
                )),
                _ => None,
            };
            if let Some(bundle) = mac_bundle
                && file_exists(bundle)
            {
                return bundle.to_path_buf();
            }
            PathBuf::from(bin)
        }
        TargetOs::Linux => PathBuf::from(bin),
    }
}

/// The workspace a generated MCP entry is for.
struct EntryWorkspace {
    /// Names the entry and its skill.
    label: String,
    /// The `--workspace` argument. `None` for a remote server when none was given: the
    /// local default means nothing there.
    pinned: Option<String>,
}

fn resolve_workspace_name(
    cli_server: Option<&str>,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
) -> Result<EntryWorkspace> {
    if let Some(server) = cli_server.map(str::trim).filter(|s| !s.is_empty()) {
        let probe = local::resolve_local_info(Some(server), None, None, cli_config)?;
        if !probe.targeting_local {
            let label = cli_workspace.unwrap_or("personal").to_owned();
            local::validate_workspace_name(&label)?;
            return Ok(EntryWorkspace {
                label,
                pinned: cli_workspace.map(str::to_owned),
            });
        }
    }
    let info = local::resolve_local_info(cli_server, None, cli_workspace, cli_config)?;
    let ws = info.workspace.unwrap_or_else(|| "personal".to_owned());
    local::validate_workspace_name(&ws)?;
    Ok(EntryWorkspace {
        label: ws.clone(),
        pinned: Some(ws),
    })
}

fn build_mcp_args(
    cli_server: Option<&str>,
    cli_config: Option<&Path>,
    workspace: Option<&str>,
    profile: ToolProfile,
) -> Result<Vec<String>> {
    let mut mcp_args = Vec::new();
    if let Some(server) = cli_server.map(str::trim).filter(|s| !s.is_empty()) {
        mcp_args.push("--server".to_owned());
        mcp_args.push(server.to_owned());
    }
    // The client starts us from its own directory and without our environment.
    if let Some(config) = cli_config {
        let config = std::path::absolute(config)
            .with_context(|| format!("resolve config path {}", config.display()))?;
        mcp_args.push("--config".to_owned());
        mcp_args.push(config.display().to_string());
    }
    mcp_args.push("mcp".to_owned());
    if let Some(ws) = workspace {
        mcp_args.push("--workspace".to_owned());
        mcp_args.push(ws.to_owned());
    }
    mcp_args.push("--profile".to_owned());
    mcp_args.push(profile.as_str().to_owned());
    Ok(mcp_args)
}

fn merge_mcp_server_entry(
    root: &mut serde_json::Map<String, Value>,
    server_name: &str,
    entry: Value,
) -> Result<()> {
    let servers = match root.get_mut("mcpServers") {
        Some(v) => v
            .as_object_mut()
            .context("existing `mcpServers` field must be a JSON object")?,
        None => {
            root.insert(
                "mcpServers".to_owned(),
                Value::Object(serde_json::Map::new()),
            );
            root.get_mut("mcpServers")
                .and_then(Value::as_object_mut)
                .expect("inserted mcpServers object")
        }
    };
    servers.insert(server_name.to_owned(), entry);
    Ok(())
}

fn client_skill_snippet(skill_name: &str, workspace: &str, server_name: &str) -> String {
    format!(
        "---\n\
name: {skill_name}\n\
description: Query and update the Escurel knowledge base (`{workspace}`) before reading large Office or Markdown files.\n\
---\n\n\
# Escurel Knowledge Base (`{server_name}`)\n\n\
Use the `{server_name}` MCP tools instead of loading entire PDF, DOCX, PPTX, or XLSX files into context:\n\n\
1. Start with `search` (`q`, `k`) or `list_skills` / `list_instances` to locate relevant pages.\n\
2. Follow `[[skill::id]]` links with `resolve` and read only needed sections with `expand` / `neighbours`.\n\
3. Record or update knowledge via `update_page` (or `ingest_upload` for binary Office/PDF files).\n"
    )
}

fn write_skill_snippet(
    skill_path: &Path,
    skill_name: &str,
    workspace: &str,
    server_name: &str,
) -> Result<String> {
    if let Some(parent) = skill_path.parent() {
        std::fs::create_dir_all(parent)
            .with_context(|| format!("create skill dir {}", parent.display()))?;
    }
    let snippet = client_skill_snippet(skill_name, workspace, server_name);
    if std::fs::read_to_string(skill_path).ok().as_deref() != Some(snippet.as_str()) {
        std::fs::write(skill_path, snippet)
            .with_context(|| format!("write {}", skill_path.display()))?;
    }
    Ok(skill_path.display().to_string())
}

fn run_claude_code(
    args: ClaudeCodeArgs,
    cli_server: Option<&str>,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
) -> Result<Value> {
    let EntryWorkspace {
        label: workspace,
        pinned,
    } = resolve_workspace_name(cli_server, cli_workspace, cli_config)?;
    let server_name = format!("escurel-{workspace}");
    let escurel_cmd = resolve_escurel_command();
    let skill_rel = format!(".claude/skills/escurel-kb-{workspace}/SKILL.md");

    let (config_path, skill_path) = match args.scope {
        ClaudeScope::Project => {
            let cwd = std::env::current_dir().context("resolve current directory")?;
            (cwd.join(".mcp.json"), cwd.join(&skill_rel))
        }
        ClaudeScope::User => {
            let home = home_dir()?;
            (home.join(".claude.json"), home.join(&skill_rel))
        }
    };

    let (mut root, existed) = read_json_object(&config_path, false)?;
    let original_obj = existed.then(|| root.clone());
    let mcp_args = build_mcp_args(cli_server, cli_config, pinned.as_deref(), args.profile)?;
    let entry = json!({
        "type": "stdio",
        "command": escurel_cmd,
        "args": mcp_args,
    });
    merge_mcp_server_entry(&mut root, &server_name, entry.clone())?;

    let write_skill = args.skill && !args.no_skill;
    if args.dry_run {
        return Ok(json!({
            "status": "dry_run",
            "dry_run": true,
            "target": "claude-code",
            "scope": args.scope.as_str(),
            "workspace": pinned,
            "profile": args.profile.as_str(),
            "server_name": server_name,
            "config_path": config_path.display().to_string(),
            "entry": entry,
            "skill_path": write_skill.then(|| skill_path.display().to_string()),
        }));
    }

    let write_res = backup_and_write_json(&config_path, &root, original_obj.as_ref())?;

    let written_skill = if write_skill {
        Some(write_skill_snippet(
            &skill_path,
            &format!("escurel-kb-{workspace}"),
            &workspace,
            &server_name,
        )?)
    } else {
        None
    };

    Ok(json!({
        "status": "connected",
        "target": "claude-code",
        "scope": args.scope.as_str(),
        "workspace": pinned,
        "profile": args.profile.as_str(),
        "server_name": server_name,
        "config_path": config_path.display().to_string(),
        "backup_path": write_res.backup_path.map(|p| p.display().to_string()),
        "skill_path": written_skill,
    }))
}

fn run_claude_desktop(
    args: ClaudeDesktopArgs,
    cli_server: Option<&str>,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
) -> Result<Value> {
    let EntryWorkspace {
        label: workspace,
        pinned,
    } = resolve_workspace_name(cli_server, cli_workspace, cli_config)?;
    let server_name = format!("escurel-{workspace}");
    let escurel_cmd = resolve_escurel_command();

    let config_path = match args.config_path {
        Some(p) => p,
        None => {
            let home = non_empty_env("HOME").or_else(|| non_empty_env("USERPROFILE"));
            let appdata = non_empty_env("APPDATA");
            let xdg = non_empty_env("XDG_CONFIG_HOME");
            claude_desktop_config_path_for(
                current_os(),
                home.as_deref(),
                appdata.as_deref(),
                xdg.as_deref(),
            )?
        }
    };

    let (mut root, existed) = read_json_object(&config_path, false)?;
    let original_obj = existed.then(|| root.clone());
    let mcp_args = build_mcp_args(cli_server, cli_config, pinned.as_deref(), args.profile)?;
    let entry = json!({
        "command": escurel_cmd,
        "args": mcp_args,
    });
    merge_mcp_server_entry(&mut root, &server_name, entry.clone())?;

    if args.dry_run {
        return Ok(json!({
            "status": "dry_run",
            "dry_run": true,
            "target": "claude-desktop",
            "workspace": pinned,
            "profile": args.profile.as_str(),
            "server_name": server_name,
            "config_path": config_path.display().to_string(),
            "entry": entry,
        }));
    }

    let write_res = backup_and_write_json(&config_path, &root, original_obj.as_ref())?;
    Ok(json!({
        "status": "connected",
        "target": "claude-desktop",
        "workspace": pinned,
        "profile": args.profile.as_str(),
        "server_name": server_name,
        "config_path": config_path.display().to_string(),
        "backup_path": write_res.backup_path.map(|p| p.display().to_string()),
        "restart_required": true,
        "next_steps": [
            "Quit and reopen Claude Desktop so it reloads claude_desktop_config.json."
        ],
    }))
}

fn codex_config_path_for(codex_home: Option<&str>, home: Option<&str>) -> Result<PathBuf> {
    if let Some(ch) = codex_home {
        return Ok(PathBuf::from(ch).join("config.toml"));
    }
    let h = home.context("cannot resolve CODEX_HOME or HOME for Codex config.toml")?;
    Ok(PathBuf::from(h).join(".codex").join("config.toml"))
}

fn read_toml_table(path: &Path) -> Result<(toml::Table, bool)> {
    if !path.exists() {
        return Ok((toml::Table::new(), false));
    }
    let raw = std::fs::read_to_string(path).with_context(|| format!("read {}", path.display()))?;
    if raw.trim().is_empty() {
        return Ok((toml::Table::new(), true));
    }
    let table: toml::Table =
        toml::from_str(&raw).with_context(|| format!("parse TOML {}", path.display()))?;
    Ok((table, true))
}

fn merge_codex_mcp_server_entry(
    root: &mut toml::Table,
    server_name: &str,
    entry: toml::Table,
) -> Result<()> {
    let servers = match root.get_mut("mcp_servers") {
        Some(v) => v
            .as_table_mut()
            .context("existing `mcp_servers` field must be a TOML table")?,
        None => {
            root.insert(
                "mcp_servers".to_owned(),
                toml::Value::Table(toml::Table::new()),
            );
            root.get_mut("mcp_servers")
                .and_then(toml::Value::as_table_mut)
                .expect("inserted mcp_servers table")
        }
    };
    servers.insert(server_name.to_owned(), toml::Value::Table(entry));
    Ok(())
}

fn backup_and_write_toml(
    path: &Path,
    table: &toml::Table,
    original: Option<&toml::Table>,
) -> Result<JsonWriteOutcome> {
    if let Some(orig) = original
        && orig == table
    {
        return Ok(JsonWriteOutcome {
            backup_path: None,
            written: false,
        });
    }

    let write_target = resolve_write_target(path)?;
    let parent = write_target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    std::fs::create_dir_all(parent)
        .with_context(|| format!("create directory {}", parent.display()))?;

    let backup_path = if original.is_some() && write_target.exists() {
        let bak = PathBuf::from(format!("{}.bak", path.display()));
        if std::fs::symlink_metadata(&bak).is_err() {
            std::fs::copy(&write_target, &bak)
                .with_context(|| format!("backup {} to {}", path.display(), bak.display()))?;
            Some(bak)
        } else {
            None
        }
    } else {
        None
    };

    let orig_perms = std::fs::metadata(&write_target)
        .ok()
        .map(|m| m.permissions());

    let body = toml::to_string_pretty(table).context("serialize merged TOML")?;

    let mut tmp = NamedTempFile::new_in(parent)
        .with_context(|| format!("create temp TOML file in {}", parent.display()))?;
    tmp.write_all(body.as_bytes())
        .with_context(|| format!("write temp TOML file in {}", parent.display()))?;
    tmp.flush()
        .with_context(|| format!("flush temp TOML file in {}", parent.display()))?;
    if let Some(perms) = orig_perms {
        tmp.as_file()
            .set_permissions(perms)
            .with_context(|| format!("preserve permissions for {}", write_target.display()))?;
    }
    tmp.as_file()
        .sync_all()
        .with_context(|| format!("sync temp TOML file for {}", write_target.display()))?;
    tmp.persist(&write_target)
        .map_err(|e| e.error)
        .with_context(|| format!("persist {}", write_target.display()))?;

    Ok(JsonWriteOutcome {
        backup_path,
        written: true,
    })
}

fn antigravity_mcp_config_path_for(home: Option<&str>) -> Result<PathBuf> {
    let h = home.context("cannot resolve HOME or USERPROFILE for Antigravity mcp_config.json")?;
    Ok(PathBuf::from(h)
        .join(".gemini")
        .join("config")
        .join("mcp_config.json"))
}

fn read_valid_nonempty_json_object(path: &Path) -> Option<serde_json::Map<String, Value>> {
    if !path.is_file() {
        return None;
    }
    let raw = std::fs::read_to_string(path).ok()?;
    if raw.trim().is_empty() {
        return None;
    }
    serde_json::from_str::<Value>(&raw)
        .ok()
        .and_then(|v| v.as_object().cloned())
}

struct CliConnectContext<'a> {
    server: Option<&'a str>,
    workspace: Option<&'a str>,
    config: Option<&'a Path>,
}

struct AntigravityConnectSpec {
    target: &'static str,
    profile: ToolProfile,
    explicit_config_path: Option<PathBuf>,
    dry_run: bool,
    check_legacy_fallback: bool,
    write_skill: bool,
    restart_required: bool,
    next_steps: Vec<&'static str>,
}

fn run_antigravity_mcp(spec: AntigravityConnectSpec, ctx: CliConnectContext<'_>) -> Result<Value> {
    let EntryWorkspace {
        label: workspace,
        pinned,
    } = resolve_workspace_name(ctx.server, ctx.workspace, ctx.config)?;
    let server_name = format!("escurel-{workspace}");
    let escurel_cmd = resolve_escurel_command();

    let home = non_empty_env("HOME").or_else(|| non_empty_env("USERPROFILE"));
    let use_default_path = spec.explicit_config_path.is_none();
    let config_path = match spec.explicit_config_path {
        Some(p) => p,
        None => antigravity_mcp_config_path_for(home.as_deref())?,
    };

    let (mut root, existed) = read_json_object(&config_path, false)?;
    let original_obj = existed.then(|| root.clone());
    let mcp_args = build_mcp_args(ctx.server, ctx.config, pinned.as_deref(), spec.profile)?;
    let entry = json!({
        "command": escurel_cmd,
        "args": mcp_args,
    });
    merge_mcp_server_entry(&mut root, &server_name, entry.clone())?;

    let legacy_candidate = if spec.check_legacy_fallback && use_default_path {
        home.as_deref().and_then(|h| {
            let home_path = Path::new(h);
            let migrated_marker = home_path.join(".gemini").join("config").join(".migrated");
            if migrated_marker.exists() {
                return None;
            }
            let legacy_path = home_path
                .join(".gemini")
                .join("antigravity")
                .join("mcp_config.json");
            read_valid_nonempty_json_object(&legacy_path).map(|obj| (legacy_path, obj))
        })
    } else {
        None
    };

    let skill_name = format!("escurel-kb-{workspace}");
    let skill_path = if spec.write_skill {
        let h = home_dir()?;
        Some(
            h.join(".gemini")
                .join("config")
                .join("skills")
                .join(&skill_name)
                .join("SKILL.md"),
        )
    } else {
        None
    };

    if spec.dry_run {
        let mut out = json!({
            "status": "dry_run",
            "dry_run": true,
            "target": spec.target,
            "workspace": pinned,
            "profile": spec.profile.as_str(),
            "server_name": server_name,
            "config_path": config_path.display().to_string(),
            "entry": entry,
            "restart_required": spec.restart_required,
            "next_steps": spec.next_steps,
        });
        if let Some((ref legacy_path, _)) = legacy_candidate {
            out["legacy_config_path"] = json!(legacy_path.display().to_string());
        }
        if let Some(ref sp) = skill_path {
            out["skill_path"] = json!(sp.display().to_string());
        }
        return Ok(out);
    }

    let write_res = backup_and_write_json(&config_path, &root, original_obj.as_ref())?;

    let written_legacy = if let Some((legacy_path, legacy_orig)) = legacy_candidate {
        let mut legacy_merged = legacy_orig.clone();
        merge_mcp_server_entry(&mut legacy_merged, &server_name, entry)?;
        backup_and_write_json(&legacy_path, &legacy_merged, Some(&legacy_orig))?;
        Some(legacy_path.display().to_string())
    } else {
        None
    };

    let written_skill = match skill_path {
        Some(ref sp) => Some(write_skill_snippet(
            sp,
            &skill_name,
            &workspace,
            &server_name,
        )?),
        None => None,
    };

    let mut out = json!({
        "status": "connected",
        "target": spec.target,
        "workspace": pinned,
        "profile": spec.profile.as_str(),
        "server_name": server_name,
        "config_path": config_path.display().to_string(),
        "backup_path": write_res.backup_path.map(|p| p.display().to_string()),
        "restart_required": spec.restart_required,
        "next_steps": spec.next_steps,
    });
    if let Some(lp) = written_legacy {
        out["legacy_config_path"] = json!(lp);
    }
    if spec.write_skill || spec.target == "agy-cli" {
        out["skill_path"] = json!(written_skill);
    }
    Ok(out)
}

fn run_antigravity_desktop(
    args: AntigravityDesktopArgs,
    cli_server: Option<&str>,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
) -> Result<Value> {
    run_antigravity_mcp(
        AntigravityConnectSpec {
            target: "antigravity-desktop",
            profile: args.profile,
            explicit_config_path: args.config_path,
            dry_run: args.dry_run,
            check_legacy_fallback: true,
            write_skill: false,
            restart_required: true,
            next_steps: vec!["Restart Antigravity Desktop so it reloads mcp_config.json."],
        },
        CliConnectContext {
            server: cli_server,
            workspace: cli_workspace,
            config: cli_config,
        },
    )
}

fn run_agy_cli(
    args: AgyCliArgs,
    cli_server: Option<&str>,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
) -> Result<Value> {
    run_antigravity_mcp(
        AntigravityConnectSpec {
            target: "agy-cli",
            profile: args.profile,
            explicit_config_path: args.config_path,
            dry_run: args.dry_run,
            check_legacy_fallback: false,
            write_skill: args.skill && !args.no_skill,
            restart_required: false,
            next_steps: vec!["Run `agy` to pick up the registered Escurel MCP server."],
        },
        CliConnectContext {
            server: cli_server,
            workspace: cli_workspace,
            config: cli_config,
        },
    )
}

fn run_codex_toml_connect(
    target: &'static str,
    profile: ToolProfile,
    explicit_config_path: Option<PathBuf>,
    dry_run: bool,
    include_manual_setup: bool,
    ctx: CliConnectContext<'_>,
) -> Result<Value> {
    let EntryWorkspace {
        label: workspace,
        pinned,
    } = resolve_workspace_name(ctx.server, ctx.workspace, ctx.config)?;
    let server_name = format!("escurel-{workspace}");
    let escurel_cmd = resolve_escurel_command();

    let config_path = match explicit_config_path {
        Some(p) => p,
        None => {
            let codex_home = non_empty_env("CODEX_HOME");
            let home = non_empty_env("HOME").or_else(|| non_empty_env("USERPROFILE"));
            codex_config_path_for(codex_home.as_deref(), home.as_deref())?
        }
    };

    let (mut root, existed) = read_toml_table(&config_path)?;
    let original_table = existed.then(|| root.clone());
    let mcp_args = build_mcp_args(ctx.server, ctx.config, pinned.as_deref(), profile)?;

    let mut entry_table = toml::Table::new();
    entry_table.insert(
        "command".to_owned(),
        toml::Value::String(escurel_cmd.clone()),
    );
    entry_table.insert(
        "args".to_owned(),
        toml::Value::Array(mcp_args.iter().cloned().map(toml::Value::String).collect()),
    );
    merge_codex_mcp_server_entry(&mut root, &server_name, entry_table)?;

    let entry_json = json!({
        "command": escurel_cmd,
        "args": mcp_args,
    });

    let mut out = if dry_run {
        json!({
            "status": "dry_run",
            "dry_run": true,
            "target": target,
            "workspace": pinned,
            "profile": profile.as_str(),
            "server_name": server_name,
            "config_path": config_path.display().to_string(),
            "entry": entry_json,
        })
    } else {
        let write_res = backup_and_write_toml(&config_path, &root, original_table.as_ref())?;
        json!({
            "status": "connected",
            "target": target,
            "workspace": pinned,
            "profile": profile.as_str(),
            "server_name": server_name,
            "config_path": config_path.display().to_string(),
            "backup_path": write_res.backup_path.map(|p| p.display().to_string()),
        })
    };

    if include_manual_setup {
        out["manual_setup"] = json!({
            "server_name": server_name,
            "transport": "stdio",
            "command": escurel_cmd,
            "args": mcp_args,
        });
        out["restart_required"] = json!(true);
        out["next_steps"] = json!([
            "Quit and reopen ChatGPT Desktop so it reloads OpenAI local runtime config.toml.",
            "Or configure manually in Settings -> MCP Servers -> Add server (STDIO) using manual_setup."
        ]);
    }

    Ok(out)
}

fn run_codex(
    args: CodexArgs,
    cli_server: Option<&str>,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
) -> Result<Value> {
    run_codex_toml_connect(
        "codex",
        args.profile,
        args.config_path,
        args.dry_run,
        false,
        CliConnectContext {
            server: cli_server,
            workspace: cli_workspace,
            config: cli_config,
        },
    )
}

fn run_chatgpt_desktop(
    args: ChatgptDesktopArgs,
    cli_server: Option<&str>,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
) -> Result<Value> {
    run_codex_toml_connect(
        "chatgpt-desktop",
        args.profile,
        args.config_path,
        args.dry_run,
        true,
        CliConnectContext {
            server: cli_server,
            workspace: cli_workspace,
            config: cli_config,
        },
    )
}

#[derive(Debug)]
struct ResolvedVsix {
    bytes: Vec<u8>,
    source: String,
}

fn find_vsix_in_dir(dir: &Path) -> Option<PathBuf> {
    let entries = std::fs::read_dir(dir).ok()?;
    let mut matches: Vec<PathBuf> = entries
        .filter_map(|e| e.ok().map(|ent| ent.path()))
        .filter(|p| {
            p.is_file()
                && p.extension()
                    .and_then(|ext| ext.to_str())
                    .is_some_and(|ext| ext.eq_ignore_ascii_case("vsix"))
        })
        .collect();
    matches.sort();
    // Prefer `escurel-*.vsix` and highest sorted version if multiple exist.
    matches
        .iter()
        .rev()
        .find(|p| {
            p.file_name()
                .and_then(|n| n.to_str())
                .is_some_and(|n| n.starts_with("escurel-"))
        })
        .cloned()
        .or_else(|| matches.pop())
}

fn resolve_vsix_bytes(
    explicit: Option<&Path>,
    embedded: Option<&[u8]>,
    search_dirs: &[PathBuf],
) -> Result<ResolvedVsix> {
    if let Some(p) = explicit {
        if !p.is_file() {
            bail!(
                "--vsix path does not exist or is not a file: {}",
                p.display()
            );
        }
        let bytes = std::fs::read(p).with_context(|| format!("read VSIX file {}", p.display()))?;
        if bytes.is_empty() {
            bail!("VSIX file {} is empty", p.display());
        }
        return Ok(ResolvedVsix {
            bytes,
            source: format!("file:{}", p.display()),
        });
    }

    if let Some(bytes) = embedded {
        if bytes.is_empty() {
            bail!("embedded .vsix payload is empty");
        }
        return Ok(ResolvedVsix {
            bytes: bytes.to_vec(),
            source: "embedded".to_owned(),
        });
    }

    for dir in search_dirs {
        if let Some(found) = find_vsix_in_dir(dir) {
            let bytes = std::fs::read(&found)
                .with_context(|| format!("read auto-located VSIX {}", found.display()))?;
            if !bytes.is_empty() {
                return Ok(ResolvedVsix {
                    bytes,
                    source: format!("discovered:{}", found.display()),
                });
            }
        }
    }

    bail!(
        "no embedded `.vsix` (set ESCUREL_EMBED_VSIX at build time) and none found in editors/vscode/*.vsix (pass `--vsix <path>`)"
    )
}

fn default_vsix_search_dirs() -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Ok(cwd) = std::env::current_dir() {
        dirs.push(cwd.join("editors").join("vscode"));
    }
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        dirs.push(dir.to_path_buf());
        dirs.push(dir.join("editors").join("vscode"));
        if let Some(p1) = dir.parent() {
            dirs.push(p1.join("editors").join("vscode"));
            if let Some(p2) = p1.parent() {
                dirs.push(p2.join("editors").join("vscode"));
            }
        }
    }
    dirs.push(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../editors/vscode"));
    dirs
}

fn run_vscode(
    args: VscodeArgs,
    cli_server: Option<&str>,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
) -> Result<Value> {
    let search_dirs = default_vsix_search_dirs();
    let vsix = resolve_vsix_bytes(args.vsix.as_deref(), EMBEDDED_VSIX, &search_dirs)?;

    let local_info = local::resolve_local_info(cli_server, None, cli_workspace, cli_config)?;
    let gateway_url = local_info.base_url;
    let token_file = if local_info.targeting_local {
        Some(
            local_info
                .token_file
                .context("cannot resolve local token file path for escurel.auth.localTokenFile")?,
        )
    } else {
        None
    };

    let settings_path = match args.settings_path {
        Some(p) => p,
        None => {
            let home = non_empty_env("HOME").or_else(|| non_empty_env("USERPROFILE"));
            let appdata = non_empty_env("APPDATA");
            let xdg = non_empty_env("XDG_CONFIG_HOME");
            vscode_settings_path_for(
                current_os(),
                &args.code_bin,
                home.as_deref(),
                appdata.as_deref(),
                xdg.as_deref(),
            )?
        }
    };

    let (mut settings_obj, existed) = read_json_object(&settings_path, true)?;
    let original_obj = existed.then(|| settings_obj.clone());
    settings_obj.insert("escurel.gatewayUrl".to_owned(), json!(gateway_url));
    if let Some(tf) = &token_file {
        settings_obj.insert(
            "escurel.auth.localTokenFile".to_owned(),
            json!(tf.display().to_string()),
        );
    } else {
        settings_obj.remove("escurel.auth.localTokenFile");
    }
    if let Some(ws) = cli_workspace {
        settings_obj.insert("escurel.workspace".to_owned(), json!(ws));
    }

    let resolved_code_bin = resolve_code_bin(&args.code_bin);

    if args.dry_run {
        return Ok(json!({
            "status": "dry_run",
            "dry_run": true,
            "target": "vscode",
            "code_bin": args.code_bin,
            "resolved_code_bin": resolved_code_bin.display().to_string(),
            "vsix_source": vsix.source,
            "vsix_bytes": vsix.bytes.len(),
            "settings_path": settings_path.display().to_string(),
            "gateway_url": gateway_url,
            "local_token_file": token_file.as_ref().map(|p| p.display().to_string()),
        }));
    }

    // Write VSIX bytes to a temp `.vsix` file, closing the file handle before
    // invoking `<code-bin>` (required on Windows for shared read access).
    let mut tmp_vsix = tempfile::Builder::new()
        .prefix("escurel-")
        .suffix(".vsix")
        .tempfile()
        .context("create temporary .vsix file")?;
    std::io::Write::write_all(&mut tmp_vsix, &vsix.bytes)
        .context("write .vsix bytes to temp file")?;
    let tmp_path = tmp_vsix.into_temp_path();

    let mut cmd = Command::new(&resolved_code_bin);
    cmd.arg("--install-extension")
        .arg(&*tmp_path)
        .arg("--force");
    crate::local::configure_no_window(&mut cmd);
    let output = cmd.output().with_context(|| {
        format!(
            "invoke `{}` --install-extension",
            resolved_code_bin.display()
        )
    })?;

    let install_stdout = strip_ansi(String::from_utf8_lossy(&output.stdout).trim());
    let install_stderr = strip_ansi(String::from_utf8_lossy(&output.stderr).trim());
    if !output.status.success() {
        bail!(
            "`{} --install-extension {} --force` failed ({}): stdout=`{}` stderr=`{}`",
            resolved_code_bin.display(),
            tmp_path.display(),
            output.status,
            install_stdout,
            install_stderr
        );
    }

    drop(tmp_path);

    let write_res = backup_and_write_json(&settings_path, &settings_obj, original_obj.as_ref())?;

    Ok(json!({
        "status": "connected",
        "target": "vscode",
        "code_bin": args.code_bin,
        "resolved_code_bin": resolved_code_bin.display().to_string(),
        "vsix_source": vsix.source,
        "vsix_bytes": vsix.bytes.len(),
        "install_stdout": install_stdout,
        "settings_path": settings_path.display().to_string(),
        "backup_path": write_res.backup_path.map(|p| p.display().to_string()),
        "gateway_url": gateway_url,
        "local_token_file": token_file.as_ref().map(|p| p.display().to_string()),
    }))
}

pub fn run(
    cmd: ConnectCmd,
    cli_server: Option<&str>,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
) -> Result<Value> {
    match cmd {
        ConnectCmd::ClaudeCode(args) => {
            run_claude_code(args, cli_server, cli_workspace, cli_config)
        }
        ConnectCmd::ClaudeDesktop(args) => {
            run_claude_desktop(args, cli_server, cli_workspace, cli_config)
        }
        ConnectCmd::AntigravityDesktop(args) => {
            run_antigravity_desktop(args, cli_server, cli_workspace, cli_config)
        }
        ConnectCmd::AgyCli(args) => run_agy_cli(args, cli_server, cli_workspace, cli_config),
        ConnectCmd::ChatgptDesktop(args) => {
            run_chatgpt_desktop(args, cli_server, cli_workspace, cli_config)
        }
        ConnectCmd::Codex(args) => run_codex(args, cli_server, cli_workspace, cli_config),
        ConnectCmd::Vscode(args) => run_vscode(args, cli_server, cli_workspace, cli_config),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn os_specific_claude_desktop_and_vscode_paths() {
        assert_eq!(
            claude_desktop_config_path_for(TargetOs::Macos, Some("/Users/alice"), None, None)
                .unwrap(),
            PathBuf::from(
                "/Users/alice/Library/Application Support/Claude/claude_desktop_config.json"
            )
        );
        assert_eq!(
            claude_desktop_config_path_for(
                TargetOs::Windows,
                Some("C:\\Users\\alice"),
                Some("C:\\Users\\alice\\AppData\\Roaming"),
                None
            )
            .unwrap(),
            PathBuf::from("C:\\Users\\alice\\AppData\\Roaming")
                .join("Claude")
                .join("claude_desktop_config.json")
        );
        assert_eq!(
            claude_desktop_config_path_for(
                TargetOs::Linux,
                Some("/home/alice"),
                None,
                Some("/home/alice/.xdg")
            )
            .unwrap(),
            PathBuf::from("/home/alice/.xdg/Claude/claude_desktop_config.json")
        );

        assert_eq!(
            vscode_settings_path_for(
                TargetOs::Macos,
                "code-insiders",
                Some("/Users/alice"),
                None,
                None
            )
            .unwrap(),
            PathBuf::from(
                "/Users/alice/Library/Application Support/Code - Insiders/User/settings.json"
            )
        );
        assert_eq!(
            vscode_settings_path_for(TargetOs::Linux, "cursor", Some("/home/alice"), None, None)
                .unwrap(),
            PathBuf::from("/home/alice/.config/Cursor/User/settings.json")
        );
    }

    #[test]
    fn resolve_code_bin_handles_windows_cmd_and_macos_bundle_fallbacks() {
        let win_dir = PathBuf::from("/fake/win/bin");
        let win_cmd = win_dir.join("code.cmd");
        let resolved_cmd = resolve_code_bin_for(
            TargetOs::Windows,
            "code",
            std::slice::from_ref(&win_dir),
            |p| p == win_cmd,
        );
        assert_eq!(resolved_cmd, win_cmd);

        let win_exe = win_dir.join("code.exe");
        let resolved_exe = resolve_code_bin_for(
            TargetOs::Windows,
            "code",
            std::slice::from_ref(&win_dir),
            |p| p == win_exe || p == win_cmd,
        );
        assert_eq!(resolved_exe, win_exe);

        let mac_bundle =
            PathBuf::from("/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code");
        let resolved_mac = resolve_code_bin_for(TargetOs::Macos, "code", &[], |p| p == mac_bundle);
        assert_eq!(resolved_mac, mac_bundle);
    }

    #[test]
    fn vsix_resolution_precedence_explicit_then_embedded_then_discovered() {
        let dir = TempDir::new().unwrap();
        let discovered_file = dir.path().join("escurel-0.2.0.vsix");
        std::fs::write(&discovered_file, b"PK-discovered").unwrap();
        let explicit_file = dir.path().join("custom.vsix");
        std::fs::write(&explicit_file, b"PK-explicit").unwrap();

        let search = vec![dir.path().to_path_buf()];

        let r1 = resolve_vsix_bytes(Some(&explicit_file), Some(b"PK-embedded"), &search).unwrap();
        assert_eq!(r1.bytes, b"PK-explicit");

        let r2 = resolve_vsix_bytes(None, Some(b"PK-embedded"), &search).unwrap();
        assert_eq!(r2.bytes, b"PK-embedded");
        assert_eq!(r2.source, "embedded");

        let r3 = resolve_vsix_bytes(None, None, &search).unwrap();
        assert_eq!(r3.bytes, b"PK-discovered");
        assert!(r3.source.starts_with("discovered:"));
    }

    #[test]
    fn antigravity_mcp_config_path_uses_dot_gemini_config() {
        assert_eq!(
            antigravity_mcp_config_path_for(Some("/home/alice")).unwrap(),
            PathBuf::from("/home/alice/.gemini/config/mcp_config.json")
        );
        assert!(antigravity_mcp_config_path_for(None).is_err());
    }

    #[test]
    fn codex_config_path_prefers_codex_home_then_dot_codex() {
        assert_eq!(
            codex_config_path_for(Some("/custom/codex"), Some("/home/alice")).unwrap(),
            PathBuf::from("/custom/codex/config.toml")
        );
        assert_eq!(
            codex_config_path_for(None, Some("/home/alice")).unwrap(),
            PathBuf::from("/home/alice/.codex/config.toml")
        );
    }

    #[test]
    fn canonical_launcher_command_prefers_current_symlink() {
        let dir = TempDir::new().unwrap();
        let exe_name = if cfg!(windows) {
            "escurel.exe"
        } else {
            "escurel"
        };
        let versioned = dir
            .path()
            .join("escurel")
            .join("bin")
            .join("2026.12.19")
            .join(exe_name);
        let current = dir
            .path()
            .join("escurel")
            .join("bin")
            .join("current")
            .join(exe_name);
        std::fs::create_dir_all(versioned.parent().unwrap()).unwrap();
        std::fs::create_dir_all(current.parent().unwrap()).unwrap();
        std::fs::write(&versioned, b"bin").unwrap();
        std::fs::write(&current, b"bin").unwrap();

        assert_eq!(
            canonical_launcher_command(&versioned),
            current.display().to_string()
        );

        // Unmanaged install path outside `bin/<ver>/` stays verbatim.
        let other = dir
            .path()
            .join("usr")
            .join("local")
            .join("bin")
            .join(exe_name);
        std::fs::create_dir_all(other.parent().unwrap()).unwrap();
        std::fs::write(&other, b"bin").unwrap();
        assert_eq!(
            canonical_launcher_command(&other),
            other.display().to_string()
        );
    }
}
