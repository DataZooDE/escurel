//! Runner CLI bridges, process runtime details, and redacted log tailing.

use std::io::Read as _;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::paths::validate_workspace_name;
use super::process::{
    parse_detected_harnesses_value, push_unique_string, run_cli, run_cli_json_value,
    run_cli_json_value_with_env,
};
use super::types::{CliError, DaemonStatus, DetectedHarness, RunnerProfileArgs};
use crate::sanitize::{redact_log_secrets, strip_ansi_escape_sequences};

/// Parse JSON emitted by `escurel runner detect --json`.
pub fn parse_runner_detect_json(raw: &str) -> Result<Vec<DetectedHarness>, CliError> {
    let val: Value = serde_json::from_str(raw)
        .map_err(|e| CliError::new(format!("invalid runner detect JSON: {e}")))?;
    if val.is_array() {
        return Ok(parse_detected_harnesses_value(&val));
    }
    if let Some(arr) = val.get("detected_harnesses") {
        return Ok(parse_detected_harnesses_value(arr));
    }
    Err(CliError::new(
        "expected JSON array from `escurel runner detect --json`",
    ))
}

/// Build CLI arguments for `escurel runner config --json ...`.
#[must_use]
pub fn build_runner_config_args(profile: &RunnerProfileArgs) -> Vec<String> {
    let mut args = vec![
        "runner".to_owned(),
        "config".to_owned(),
        "--json".to_owned(),
    ];
    if let Some(name) = profile.name.as_deref() {
        args.push("--name".to_owned());
        args.push(name.trim().to_owned());
    }
    if let Some(h) = profile
        .harness
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--harness".to_owned());
        args.push(h.to_ascii_lowercase());
    }
    if let Some(list) = profile.allowed.as_deref() {
        let cleaned: Vec<String> = list
            .iter()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        if !cleaned.is_empty() {
            args.push("--allow-harness".to_owned());
            args.push(cleaned.join(","));
        }
    }
    if let Some(model) = profile.model.as_deref() {
        args.push("--model".to_owned());
        args.push(model.trim().to_owned());
    }
    if let Some(thinking) = profile.thinking.as_deref() {
        args.push("--thinking".to_owned());
        args.push(thinking.trim().to_ascii_lowercase());
    }
    if let Some(labels) = profile.labels.as_deref() {
        let cleaned: Vec<String> = labels
            .iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        args.push("--labels".to_owned());
        args.push(cleaned.join(","));
    }
    match profile.exclusive {
        Some(true) => args.push("--exclusive".to_owned()),
        Some(false) => args.push("--no-exclusive".to_owned()),
        None => {}
    }
    if let Some(models) = profile.allowed_models.as_deref() {
        let cleaned: Vec<String> = models
            .iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        args.push("--allow-model".to_owned());
        args.push(cleaned.join(","));
    }
    args
}

/// Build CLI arguments for `escurel [--workspace <ws>] runner up --json` with full profile options.
#[must_use]
pub fn build_runner_start_args_with_profile(
    workspace: Option<&str>,
    profile: &RunnerProfileArgs,
) -> Vec<String> {
    let mut args = build_runner_start_args(
        workspace,
        profile.harness.as_deref(),
        profile.allowed.as_deref(),
    );
    if let Some(name) = profile.name.as_deref() {
        args.push("--name".to_owned());
        args.push(name.trim().to_owned());
    }
    if let Some(model) = profile.model.as_deref() {
        args.push("--model".to_owned());
        args.push(model.trim().to_owned());
    }
    if let Some(thinking) = profile.thinking.as_deref() {
        args.push("--thinking".to_owned());
        args.push(thinking.trim().to_ascii_lowercase());
    }
    if let Some(labels) = profile.labels.as_deref() {
        let cleaned: Vec<String> = labels
            .iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        args.push("--labels".to_owned());
        args.push(cleaned.join(","));
    }
    match profile.exclusive {
        Some(true) => args.push("--exclusive".to_owned()),
        Some(false) => args.push("--no-exclusive".to_owned()),
        None => {}
    }
    if let Some(models) = profile.allowed_models.as_deref() {
        let cleaned: Vec<String> = models
            .iter()
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        args.push("--allow-model".to_owned());
        args.push(cleaned.join(","));
    }
    args
}

/// Build CLI arguments for `escurel [--workspace <ws>] runner up --json [--harness <h>] [--allow-harness <csv>]`.
#[must_use]
pub fn build_runner_start_args(
    workspace: Option<&str>,
    harness: Option<&str>,
    allowed: Option<&[String]>,
) -> Vec<String> {
    let mut args = Vec::new();
    if let Some(ws) = workspace.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--workspace".to_owned());
        args.push(ws.to_owned());
    }
    args.push("runner".to_owned());
    args.push("up".to_owned());
    args.push("--json".to_owned());
    if let Some(h) = harness.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--harness".to_owned());
        args.push(h.to_owned());
    }
    if let Some(list) = allowed {
        let cleaned: Vec<String> = list
            .iter()
            .map(|s| s.trim().to_ascii_lowercase())
            .filter(|s| !s.is_empty())
            .collect();
        if !cleaned.is_empty() {
            args.push("--allow-harness".to_owned());
            args.push(cleaned.join(","));
        }
    }
    args
}

/// Build CLI arguments for `escurel runner down --json [--force]`.
#[must_use]
pub fn build_runner_stop_args(force: bool) -> Vec<String> {
    let mut args = vec!["runner".to_owned(), "down".to_owned(), "--json".to_owned()];
    if force {
        args.push("--force".to_owned());
    }
    args
}

/// Invoke `escurel runner detect --json`.
pub fn run_runner_detect(bin: &Path) -> Result<Vec<DetectedHarness>, CliError> {
    let stdout = run_cli(
        bin,
        &[
            "runner".to_owned(),
            "detect".to_owned(),
            "--json".to_owned(),
        ],
    )?;
    parse_runner_detect_json(&stdout)
}

/// Invoke `escurel [--workspace <ws>] runner up --json` (passing `ESCUREL_RUNNER_BIN` when resolved).
pub fn run_runner_start(
    bin: &Path,
    runner_bin: Option<&Path>,
    workspace: Option<&str>,
    harness: Option<&str>,
    allowed: Option<&[String]>,
) -> Result<Value, CliError> {
    let profile = RunnerProfileArgs {
        harness: harness.map(str::to_owned),
        allowed: allowed.map(<[String]>::to_vec),
        ..Default::default()
    };
    run_runner_start_with_profile(bin, runner_bin, workspace, &profile)
}

/// Invoke `escurel [--workspace <ws>] runner up --json` with full runner profile flags.
pub fn run_runner_start_with_profile(
    bin: &Path,
    runner_bin: Option<&Path>,
    workspace: Option<&str>,
    profile: &RunnerProfileArgs,
) -> Result<Value, CliError> {
    let args = build_runner_start_args_with_profile(workspace, profile);
    let runner_bin_str = runner_bin.map(|p| p.to_string_lossy().into_owned());
    let extra_env: Vec<(&str, &str)> = match runner_bin_str.as_deref() {
        Some(path) => vec![("ESCUREL_RUNNER_BIN", path)],
        None => Vec::new(),
    };
    run_cli_json_value_with_env(bin, &args, &extra_env)
}

/// Invoke `escurel runner config --json ...` to atomically update `[runner]` in `config.toml`.
pub fn run_runner_config(bin: &Path, profile: &RunnerProfileArgs) -> Result<Value, CliError> {
    let args = build_runner_config_args(profile);
    run_cli_json_value(bin, &args)
}

/// Invoke `escurel runner down --json [--force]`.
pub fn run_runner_stop(bin: &Path, force: bool) -> Result<Value, CliError> {
    let args = build_runner_stop_args(force);
    run_cli_json_value(bin, &args)
}

/// Maximum number of bytes read from the tail of a runtime log file (64 KiB).
pub const MAX_LOG_TAIL_BYTES: u64 = 64 * 1024;

/// Default maximum number of lines returned by [`read_plain_log_tail`].
pub const DEFAULT_LOG_TAIL_LINES: usize = 300;

/// Hard upper cap on lines returned by [`read_plain_log_tail`].
pub const MAX_LOG_TAIL_LINES: usize = 2000;

/// Metadata for a database, config, log, or workspace folder shown in Runtime Details.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DatabaseFileInfo {
    pub workspace: Option<String>,
    pub label: String,
    pub path: String,
    pub exists: bool,
    pub bytes: u64,
    pub kind: String,
}

/// Process runtime metadata for `escurel-server` or `escurel-runner`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessRuntimeInfo {
    pub name: String,
    pub running: bool,
    pub stale_lock: bool,
    pub pid: Option<u32>,
    pub url: Option<String>,
    pub binary_path: Option<String>,
    pub lock_path: Option<String>,
    pub log_path: Option<String>,
    pub embedding_provider: Option<String>,
    pub default_harness: Option<String>,
    #[serde(default)]
    pub allowed_harnesses: Vec<String>,
    pub workspace: Option<String>,
    pub started_at: Option<String>,
}

/// Active MCP HTTP endpoint descriptor.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct McpEndpointInfo {
    pub label: String,
    pub url: String,
    pub profile: Option<String>,
}

/// Structured runtime inspector payload for processes, storage, MCP endpoints,
/// and live MCP tool/resource metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RuntimeDetails {
    pub workspace: Option<String>,
    pub data_dir: String,
    pub processes: Vec<ProcessRuntimeInfo>,
    pub databases: Vec<DatabaseFileInfo>,
    pub mcp_endpoints: Vec<McpEndpointInfo>,
    #[serde(default)]
    pub mcp_tools: Vec<Value>,
    #[serde(default)]
    pub mcp_resources: Vec<Value>,
    #[serde(default)]
    pub mcp_error: Option<String>,
}

/// Plain-text, ANSI-stripped, secret-redacted tail of an allow-listed runtime log.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LogTailResponse {
    pub kind: String,
    pub path: String,
    pub exists: bool,
    pub bytes: u64,
    pub total_lines_returned: usize,
    pub truncated: bool,
    pub content: String,
}

fn read_lock_json(path: &Path) -> Option<Value> {
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

fn lock_str_field(lock: Option<&Value>, key: &str) -> Option<String> {
    lock?
        .get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

fn lock_u32_field(lock: Option<&Value>, key: &str) -> Option<u32> {
    lock?
        .get(key)
        .and_then(Value::as_u64)
        .and_then(|n| u32::try_from(n).ok())
}

fn lock_string_vec(lock: Option<&Value>, key: &str) -> Vec<String> {
    lock.and_then(|v| v.get(key))
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn file_info_entry(
    workspace: Option<&str>,
    label: &str,
    path: &Path,
    kind: &str,
) -> DatabaseFileInfo {
    let meta = std::fs::metadata(path).ok();
    let exists = meta.as_ref().is_some_and(|m| m.is_file());
    let bytes = if exists {
        meta.map_or(0, |m| m.len())
    } else {
        0
    };
    DatabaseFileInfo {
        workspace: workspace.map(str::to_owned),
        label: label.to_owned(),
        path: path.to_string_lossy().into_owned(),
        exists,
        bytes,
        kind: kind.to_owned(),
    }
}

fn dir_size_capped(root: &Path, max_files: usize) -> u64 {
    let mut total = 0u64;
    let mut seen = 0usize;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else {
                continue;
            };
            if ft.is_symlink() {
                continue;
            }
            if ft.is_dir() {
                stack.push(entry.path());
            } else if ft.is_file() {
                seen += 1;
                if let Ok(meta) = entry.metadata() {
                    total = total.saturating_add(meta.len());
                }
                if seen >= max_files {
                    return total;
                }
            }
        }
    }
    total
}

/// Collect structured runtime details for processes, database files, logs, and MCP endpoints.
#[must_use]
pub fn collect_runtime_details(
    data_dir: &Path,
    status: Option<&DaemonStatus>,
    workspace_override: Option<&str>,
    server_bin: Option<&Path>,
    runner_bin: Option<&Path>,
) -> RuntimeDetails {
    let server_lock_path = data_dir.join("server.lock");
    let server_log_path = data_dir.join("server.log");
    let runner_lock_path = data_dir.join("runner.lock");
    let default_runner_log_path = data_dir.join("runner.log");

    let server_lock = read_lock_json(&server_lock_path);
    let runner_lock = read_lock_json(&runner_lock_path);

    let mut workspace_names: Vec<String> = Vec::new();
    if let Some(st) = status {
        for ws in &st.workspaces {
            push_unique_string(&mut workspace_names, &ws.name);
        }
    }
    for ws_name in lock_string_vec(server_lock.as_ref(), "workspaces") {
        push_unique_string(&mut workspace_names, &ws_name);
    }
    let workspaces_root = data_dir.join("workspaces");
    if let Ok(entries) = std::fs::read_dir(&workspaces_root) {
        let mut disk_names: Vec<String> = entries
            .flatten()
            .filter(|e| e.file_type().is_ok_and(|ft| ft.is_dir()))
            .filter_map(|e| e.file_name().into_string().ok())
            .filter(|name| validate_workspace_name(name).is_ok())
            .collect();
        disk_names.sort();
        for name in disk_names {
            push_unique_string(&mut workspace_names, &name);
        }
    }

    let active_workspace = workspace_override
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            status
                .and_then(|st| st.active_workspace.as_deref())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        })
        .or_else(|| workspace_names.first().cloned());

    if let Some(ref ws) = active_workspace {
        push_unique_string(&mut workspace_names, ws);
    }

    let server_url = status
        .and_then(|st| st.listen_url.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| lock_str_field(server_lock.as_ref(), "url"));
    let server_pid = status
        .and_then(|st| st.pid)
        .or_else(|| lock_u32_field(server_lock.as_ref(), "pid"));
    let server_running = status.map_or_else(
        || {
            server_lock.is_some()
                && lock_str_field(server_lock.as_ref(), "state").as_deref() != Some("stopped")
        },
        |st| st.running,
    );
    let server_stale = status.is_some_and(|st| st.stale_lock);

    let server_proc = ProcessRuntimeInfo {
        name: "escurel-server".to_owned(),
        running: server_running,
        stale_lock: server_stale,
        pid: server_pid,
        url: server_url.clone(),
        binary_path: server_bin.map(|p| p.to_string_lossy().into_owned()),
        lock_path: Some(server_lock_path.to_string_lossy().into_owned()),
        log_path: Some(server_log_path.to_string_lossy().into_owned()),
        embedding_provider: status
            .and_then(|st| st.embedding_provider.clone())
            .or_else(|| {
                status.and_then(|st| {
                    st.retrieval_mode.as_deref().map(|m| {
                        if m == "hybrid" {
                            "hybrid".to_owned()
                        } else {
                            "zero".to_owned()
                        }
                    })
                })
            }),
        default_harness: None,
        allowed_harnesses: Vec::new(),
        workspace: active_workspace.clone(),
        started_at: lock_str_field(server_lock.as_ref(), "started_at"),
    };

    let runner_st = status.and_then(|st| st.runner.as_ref());
    let runner_running = runner_st.map_or_else(
        || {
            runner_lock.is_some()
                && lock_str_field(runner_lock.as_ref(), "state").as_deref() != Some("stopped")
        },
        |r| r.running,
    );
    let runner_stale = runner_st.is_some_and(|r| r.stale_lock);
    let runner_log_path = runner_st
        .and_then(|r| r.log_file.clone())
        .filter(|s| !s.trim().is_empty())
        .unwrap_or_else(|| default_runner_log_path.to_string_lossy().into_owned());
    let runner_allowed = runner_st
        .filter(|r| !r.allowed_harnesses.is_empty())
        .map(|r| r.allowed_harnesses.clone())
        .unwrap_or_else(|| lock_string_vec(runner_lock.as_ref(), "allowed_harnesses"));

    let runner_proc = ProcessRuntimeInfo {
        name: "escurel-runner".to_owned(),
        running: runner_running,
        stale_lock: runner_stale,
        pid: runner_st
            .and_then(|r| r.pid)
            .or_else(|| lock_u32_field(runner_lock.as_ref(), "pid")),
        url: runner_st
            .and_then(|r| r.url.clone())
            .or_else(|| lock_str_field(runner_lock.as_ref(), "url")),
        binary_path: runner_bin.map(|p| p.to_string_lossy().into_owned()),
        lock_path: Some(runner_lock_path.to_string_lossy().into_owned()),
        log_path: Some(runner_log_path),
        embedding_provider: None,
        default_harness: runner_st
            .and_then(|r| r.default_harness.clone())
            .or_else(|| lock_str_field(runner_lock.as_ref(), "default_harness")),
        allowed_harnesses: runner_allowed,
        workspace: runner_st
            .and_then(|r| r.workspace.clone())
            .or_else(|| lock_str_field(runner_lock.as_ref(), "workspace"))
            .or_else(|| active_workspace.clone()),
        started_at: runner_st
            .and_then(|r| r.started_at.clone())
            .or_else(|| lock_str_field(runner_lock.as_ref(), "started_at")),
    };

    let mut databases = Vec::new();
    let config_path = status
        .and_then(|st| st.config_path.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| data_dir.join("config.toml"));
    databases.push(file_info_entry(None, "config.toml", &config_path, "config"));

    for ws_name in &workspace_names {
        if validate_workspace_name(ws_name).is_err() {
            continue;
        }
        let ws_dir = workspaces_root.join(ws_name);
        let duckdb = ws_dir.join("escurel.duckdb");
        let duckdb_wal = ws_dir.join("escurel.duckdb.wal");
        let ledger = ws_dir.join("runner-ledger.sqlite");

        databases.push(file_info_entry(
            Some(ws_name),
            "escurel.duckdb",
            &duckdb,
            "duckdb",
        ));
        if duckdb_wal.is_file() {
            databases.push(file_info_entry(
                Some(ws_name),
                "escurel.duckdb.wal",
                &duckdb_wal,
                "duckdb_wal",
            ));
        }
        databases.push(file_info_entry(
            Some(ws_name),
            "runner-ledger.sqlite",
            &ledger,
            "sqlite",
        ));

        if let Some(ws_meta) =
            status.and_then(|st| st.workspaces.iter().find(|w| w.name == *ws_name))
            && let Some(sync_raw) = ws_meta
                .sync_path
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
        {
            let sync_path = Path::new(sync_raw);
            let exists = sync_path.is_dir();
            let bytes = if exists {
                dir_size_capped(sync_path, 5000)
            } else {
                0
            };
            databases.push(DatabaseFileInfo {
                workspace: Some(ws_name.clone()),
                label: "Markdown Folder".to_owned(),
                path: sync_raw.to_owned(),
                exists,
                bytes,
                kind: "folder".to_owned(),
            });
        }
    }

    databases.push(file_info_entry(None, "server.log", &server_log_path, "log"));
    databases.push(file_info_entry(
        None,
        "runner.log",
        &default_runner_log_path,
        "log",
    ));

    let mut mcp_endpoints = Vec::new();
    if let Some(ref ws) = active_workspace
        && validate_workspace_name(ws).is_ok()
    {
        let base = server_url
            .as_deref()
            .map(|u| u.trim_end_matches('/'))
            .unwrap_or("");
        mcp_endpoints.push(McpEndpointInfo {
            label: "Workspace MCP".to_owned(),
            url: format!("{base}/w/{ws}/mcp"),
            profile: None,
        });
        mcp_endpoints.push(McpEndpointInfo {
            label: "Personal Profile MCP".to_owned(),
            url: format!("{base}/w/{ws}/mcp?profile=personal"),
            profile: Some("personal".to_owned()),
        });
    }

    RuntimeDetails {
        workspace: active_workspace,
        data_dir: data_dir.to_string_lossy().into_owned(),
        processes: vec![server_proc, runner_proc],
        databases,
        mcp_endpoints,
        mcp_tools: Vec::new(),
        mcp_resources: Vec::new(),
        mcp_error: None,
    }
}

/// Read an allow-listed runtime log tail (`"server"` or `"runner"`), strip ANSI escapes,
/// cap bytes (`<= 64 KiB`) and line count (default `300`), and redact secrets.
pub fn read_plain_log_tail(
    data_dir: &Path,
    token_path_override: Option<&Path>,
    kind: &str,
    max_lines: Option<usize>,
) -> Result<LogTailResponse, String> {
    let (canonical_kind, filename) = match kind {
        "server" => ("server", "server.log"),
        "runner" => ("runner", "runner.log"),
        _ => {
            return Err(format!(
                "unsupported log kind {kind:?}: expected \"server\" or \"runner\""
            ));
        }
    };

    let log_path = data_dir.join(filename);
    let path_str = log_path.to_string_lossy().into_owned();

    let symlink_meta = match std::fs::symlink_metadata(&log_path) {
        Ok(m) => m,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Ok(LogTailResponse {
                kind: canonical_kind.to_owned(),
                path: path_str,
                exists: false,
                bytes: 0,
                total_lines_returned: 0,
                truncated: false,
                content: String::new(),
            });
        }
        Err(err) => return Err(format!("failed to inspect {filename}: {err}")),
    };
    if symlink_meta.file_type().is_symlink() {
        return Err(format!("refusing to read symlinked log file {filename}"));
    }
    if !symlink_meta.is_file() {
        return Err(format!("log path {filename} is not a regular file"));
    }

    let total_bytes = symlink_meta.len();
    let mut file = std::fs::File::open(&log_path)
        .map_err(|err| format!("failed to open {filename}: {err}"))?;
    let mut byte_truncated = false;
    if total_bytes > MAX_LOG_TAIL_BYTES {
        use std::io::Seek as _;
        byte_truncated = true;
        file.seek(std::io::SeekFrom::Start(total_bytes - MAX_LOG_TAIL_BYTES))
            .map_err(|err| format!("failed to seek {filename}: {err}"))?;
    }

    let mut raw_bytes = Vec::new();
    file.take(MAX_LOG_TAIL_BYTES)
        .read_to_end(&mut raw_bytes)
        .map_err(|err| format!("failed to read {filename}: {err}"))?;

    let mut text = String::from_utf8_lossy(&raw_bytes).into_owned();
    if byte_truncated && let Some(idx) = text.find('\n') {
        text = text[idx + 1..].to_owned();
    }

    let stripped = strip_ansi_escape_sequences(&text)
        .replace("\r\n", "\n")
        .replace('\r', "");

    let mut lines: Vec<&str> = stripped.lines().collect();
    let limit = max_lines
        .unwrap_or(DEFAULT_LOG_TAIL_LINES)
        .clamp(1, MAX_LOG_TAIL_LINES);
    let mut line_truncated = false;
    if lines.len() > limit {
        line_truncated = true;
        let start = lines.len() - limit;
        lines = lines[start..].to_vec();
    }

    let mut extra_secrets = Vec::new();
    let token_path = token_path_override
        .map(Path::to_path_buf)
        .unwrap_or_else(|| data_dir.join("token"));
    if let Ok(raw_token) = std::fs::read_to_string(token_path) {
        let trimmed = raw_token.trim();
        if !trimmed.is_empty() {
            extra_secrets.push(trimmed.to_owned());
        }
        for line in raw_token.lines() {
            let l = line.trim();
            if !l.is_empty() && l != trimmed {
                extra_secrets.push(l.to_owned());
            }
        }
    }

    let joined = lines.join("\n");
    let content = redact_log_secrets(&joined, &extra_secrets);
    let total_lines_returned = lines.len();

    Ok(LogTailResponse {
        kind: canonical_kind.to_owned(),
        path: path_str,
        exists: true,
        bytes: total_bytes,
        total_lines_returned,
        truncated: byte_truncated || line_truncated,
        content,
    })
}
