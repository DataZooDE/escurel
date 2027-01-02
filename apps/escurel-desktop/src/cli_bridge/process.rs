//! CLI subprocess spawning, temp-file output capture, JSON parsers, core daemon commands, and update checks.

use std::cmp::Ordering;
use std::io::{Read as _, Write as _};
use std::net::ToSocketAddrs as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::paths::{connect_first_loopback, default_data_dir_for, parse_loopback_http_host_port};
use super::types::{
    CliError, DaemonState, DaemonStatus, DetectedHarness, ProcessEnv, ReadyzSummary, RunnerStatus,
    TargetOs, WorkspaceSummary, WorkspaceSyncHealth, non_empty_env,
};
use crate::sanitize::sanitize_cli_failure;

/// Default GitHub Releases API endpoint for opt-in desktop update checks.
pub const DEFAULT_UPDATE_API_URL: &str =
    "https://api.github.com/repos/DataZooDE/escurel/releases/latest";

/// Compile-time version of this Escurel Desktop binary.
pub const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

/// Result of an opt-in latest-release version check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UpdateCheckResult {
    pub current_version: String,
    pub latest_version: Option<String>,
    pub update_available: bool,
    pub release_url: Option<String>,
    pub error: Option<String>,
}

fn count_conflict_value(v: &Value) -> Option<usize> {
    match v {
        Value::Number(n) => n.as_u64().and_then(|u| usize::try_from(u).ok()),
        Value::Array(arr) => Some(arr.len()),
        _ => None,
    }
}

pub(super) fn push_unique_string(out: &mut Vec<String>, candidate: &str) {
    let trimmed = candidate.trim();
    if !trimmed.is_empty() && !out.iter().any(|existing| existing == trimmed) {
        out.push(trimmed.to_owned());
    }
}

fn extract_conflict_paths(v: &Value, out: &mut Vec<String>) {
    let Some(arr) = v.as_array() else {
        return;
    };
    for item in arr {
        match item {
            Value::String(s) => push_unique_string(out, s),
            Value::Object(obj) => {
                let path = obj
                    .get("conflict_remote_path")
                    .or_else(|| obj.get("path"))
                    .or_else(|| obj.get("remote_path"))
                    .or_else(|| obj.get("base_path"))
                    .and_then(Value::as_str);
                if let Some(p) = path {
                    push_unique_string(out, p);
                }
            }
            _ => {}
        }
    }
}

fn parse_workspace_value(v: &Value, default_name: Option<&str>) -> Option<WorkspaceSummary> {
    let obj = v.as_object()?;
    let name = obj.get("name")?.as_str()?.to_owned();
    let is_default = obj
        .get("default")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| default_name == Some(name.as_str()));
    let sync_obj = obj.get("sync").and_then(Value::as_object);
    let sync_path = sync_obj
        .and_then(|s| s.get("path"))
        .and_then(Value::as_str)
        .or_else(|| obj.get("sync_path").and_then(Value::as_str))
        .map(str::to_owned);
    let sync_kind = sync_obj
        .and_then(|s| s.get("kind"))
        .and_then(Value::as_str)
        .or_else(|| obj.get("sync_kind").and_then(Value::as_str))
        .map(str::to_owned);
    let sync_folder = sync_obj
        .and_then(|s| s.get("folder"))
        .and_then(Value::as_str)
        .or_else(|| obj.get("sync_folder").and_then(Value::as_str))
        .map(str::to_owned);
    let sync_folder_id = sync_obj
        .and_then(|s| s.get("folder_id"))
        .and_then(Value::as_str)
        .or_else(|| obj.get("sync_folder_id").and_then(Value::as_str))
        .map(str::to_owned);
    let sync_client_id = sync_obj
        .and_then(|s| s.get("client_id"))
        .and_then(Value::as_str)
        .or_else(|| obj.get("sync_client_id").and_then(Value::as_str))
        .map(str::to_owned);
    let sync_device_name = sync_obj
        .and_then(|s| s.get("device_name"))
        .and_then(Value::as_str)
        .or_else(|| obj.get("sync_device_name").and_then(Value::as_str))
        .map(str::to_owned);
    let sync_secs = sync_obj
        .and_then(|s| s.get("sync_secs"))
        .and_then(Value::as_u64)
        .or_else(|| obj.get("sync_secs").and_then(Value::as_u64));
    let sync_health = obj
        .get("sync_health")
        .filter(|v| !v.is_null())
        .and_then(|v| serde_json::from_value::<WorkspaceSyncHealth>(v.clone()).ok());
    let pending_migration = obj
        .get("pending_migration")
        .filter(|v| !v.is_null())
        .cloned();
    let pack = obj.get("pack").and_then(Value::as_str).map(str::to_owned);
    let db_exists = obj
        .get("db_exists")
        .and_then(Value::as_bool)
        .unwrap_or_else(|| obj.get("db_bytes").and_then(Value::as_u64).unwrap_or(0) > 0);
    let ready = obj.get("ready").and_then(Value::as_bool);
    let retrieval_mode = obj
        .get("retrieval_mode")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let conflicts_val = obj
        .get("sync_conflicts")
        .or_else(|| obj.get("conflict_count"));
    let mut sync_conflict_count = conflicts_val.and_then(count_conflict_value).unwrap_or(0);
    let mut sync_conflict_paths = Vec::new();
    if let Some(cv) = conflicts_val {
        extract_conflict_paths(cv, &mut sync_conflict_paths);
    }
    if let Some(ref sh) = sync_health {
        sync_conflict_count = sync_conflict_count.max(sh.conflict_count);
        for c in &sh.conflicts {
            push_unique_string(&mut sync_conflict_paths, &c.path);
        }
    }

    Some(WorkspaceSummary {
        name,
        is_default,
        sync_path,
        sync_kind,
        sync_folder,
        sync_folder_id,
        sync_client_id,
        sync_device_name,
        sync_secs,
        sync_health,
        pending_migration,
        pack,
        db_exists,
        ready,
        retrieval_mode,
        sync_conflict_count,
        sync_conflict_paths,
    })
}

pub(super) fn parse_detected_harnesses_value(v: &Value) -> Vec<DetectedHarness> {
    let Some(arr) = v.as_array() else {
        return Vec::new();
    };
    arr.iter()
        .filter_map(|item| {
            let obj = item.as_object()?;
            let name = obj.get("name")?.as_str()?.trim();
            let path = obj.get("path")?.as_str()?.trim();
            if name.is_empty() || path.is_empty() {
                return None;
            }
            Some(DetectedHarness {
                name: name.to_owned(),
                path: path.to_owned(),
            })
        })
        .collect()
}

fn parse_runner_status_value(v: &Value) -> Option<RunnerStatus> {
    let obj = v.as_object()?;
    let running = obj.get("running").and_then(Value::as_bool).unwrap_or(false);
    let stale_lock = obj
        .get("stale_lock")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let pid = obj
        .get("pid")
        .and_then(Value::as_u64)
        .and_then(|p| u32::try_from(p).ok());
    let str_field = |key: &str| {
        obj.get(key)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .filter(|s| !s.is_empty())
    };
    let str_vec_field = |key: &str| {
        obj.get(key).and_then(Value::as_array).map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect::<Vec<String>>()
        })
    };
    let allowed_harnesses = str_vec_field("allowed_harnesses").unwrap_or_default();
    let allowed_models = str_vec_field("allowed_models");
    let labels = str_vec_field("labels").unwrap_or_default();
    let exclusive = obj
        .get("exclusive")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let detected_harnesses = obj
        .get("detected_harnesses")
        .map(parse_detected_harnesses_value)
        .unwrap_or_default();

    Some(RunnerStatus {
        running,
        stale_lock,
        pid,
        url: str_field("url"),
        workspace: str_field("workspace"),
        name: str_field("name"),
        hostname: str_field("hostname"),
        default_harness: str_field("default_harness"),
        allowed_harnesses,
        default_model: str_field("default_model"),
        default_thinking: str_field("default_thinking"),
        allowed_models,
        labels,
        exclusive,
        runner_id: str_field("runner_id"),
        started_at: str_field("started_at"),
        log_file: str_field("log_file"),
        ledger_path: str_field("ledger_path"),
        detected_harnesses,
        macos_session: str_field("macos_session"),
        session_warning: str_field("session_warning"),
    })
}

/// Parse JSON emitted by `escurel status`.
pub fn parse_status_json(raw: &str) -> Result<DaemonStatus, CliError> {
    let val: Value = serde_json::from_str(raw)
        .map_err(|e| CliError::new(format!("invalid status JSON: {e}")))?;
    let obj = val
        .as_object()
        .ok_or_else(|| CliError::new("expected JSON object from `escurel status`"))?;

    let running = obj.get("running").and_then(Value::as_bool).unwrap_or(false);
    let stale_lock = obj
        .get("stale_lock")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let state = if running {
        DaemonState::Running
    } else if stale_lock {
        DaemonState::Stale
    } else {
        DaemonState::Stopped
    };

    let pid = obj
        .get("pid")
        .and_then(Value::as_u64)
        .and_then(|p| u32::try_from(p).ok());
    let listen_url = obj
        .get("url")
        .or_else(|| obj.get("listen_url"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let config_path = obj
        .get("config_path")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let data_dir = obj
        .get("data_dir")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let active_workspace = obj
        .get("default_workspace")
        .or_else(|| obj.get("active_workspace"))
        .and_then(Value::as_str)
        .map(str::to_owned);

    let workspaces: Vec<WorkspaceSummary> = obj
        .get("workspaces")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(|item| parse_workspace_value(item, active_workspace.as_deref()))
                .collect()
        })
        .unwrap_or_default();

    let resolved_active = active_workspace.or_else(|| {
        workspaces
            .iter()
            .find(|w| w.is_default)
            .or_else(|| workspaces.first())
            .map(|w| w.name.clone())
    });

    let retrieval_mode = resolved_active
        .as_deref()
        .and_then(|name| {
            workspaces
                .iter()
                .find(|w| w.name == name)
                .and_then(|w| w.retrieval_mode.clone())
        })
        .or_else(|| {
            obj.get("retrieval_mode")
                .and_then(Value::as_str)
                .map(str::to_owned)
        });

    let top_level_conflicts = obj
        .get("sync_conflicts")
        .or_else(|| obj.get("conflict_count"));
    let sync_conflict_count = match top_level_conflicts.and_then(count_conflict_value) {
        Some(n) => n,
        None => workspaces.iter().map(|w| w.sync_conflict_count).sum(),
    };
    let mut sync_conflict_paths = Vec::new();
    if let Some(cv) = top_level_conflicts {
        extract_conflict_paths(cv, &mut sync_conflict_paths);
    }
    for ws in &workspaces {
        for p in &ws.sync_conflict_paths {
            push_unique_string(&mut sync_conflict_paths, p);
        }
    }

    let embedding_provider = obj
        .get("embedding_provider")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let version = obj
        .get("version")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let runner = obj.get("runner").and_then(parse_runner_status_value);

    let config_exists = obj
        .get("config_exists")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let initialized =
        !workspaces.is_empty() || resolved_active.is_some() || running || config_exists;

    Ok(DaemonStatus {
        state,
        running,
        stale_lock,
        listen_url,
        pid,
        active_workspace: resolved_active,
        retrieval_mode,
        sync_conflict_count,
        sync_conflict_paths,
        embedding_provider,
        version,
        config_path,
        data_dir,
        config_exists,
        initialized,
        workspaces,
        runner,
    })
}

/// Parse JSON emitted by `escurel workspace list`.
pub fn parse_workspaces_json(raw: &str) -> Result<Vec<WorkspaceSummary>, CliError> {
    let val: Value = serde_json::from_str(raw)
        .map_err(|e| CliError::new(format!("invalid workspaces JSON: {e}")))?;

    if let Some(arr) = val.as_array() {
        return Ok(arr
            .iter()
            .filter_map(|item| parse_workspace_value(item, None))
            .collect());
    }

    let obj = val.as_object().ok_or_else(|| {
        CliError::new("expected JSON object or array from `escurel workspace list`")
    })?;
    let default_ws = obj.get("default_workspace").and_then(Value::as_str);
    let arr = obj
        .get("workspaces")
        .and_then(Value::as_array)
        .ok_or_else(|| CliError::new("missing `workspaces` array"))?;

    Ok(arr
        .iter()
        .filter_map(|item| parse_workspace_value(item, default_ws))
        .collect())
}

/// Parse JSON emitted by `GET /w/<name>/readyz`.
pub fn parse_readyz_json(raw: &str) -> Result<ReadyzSummary, CliError> {
    let val: Value = serde_json::from_str(raw)
        .map_err(|e| CliError::new(format!("invalid readyz JSON: {e}")))?;
    let obj = val
        .as_object()
        .ok_or_else(|| CliError::new("expected JSON object from /readyz"))?;

    let retrieval_mode = obj
        .get("components")
        .and_then(|c| c.get("semantic_search"))
        .and_then(Value::as_bool)
        .map(|semantic| if semantic { "hybrid" } else { "fts_only" }.to_owned());

    let watch_val = obj.get("watch").and_then(|w| w.get("conflicts"));
    let peer_val = obj.get("peer_sync").and_then(|p| p.get("conflicts"));
    let direct_val = obj.get("sync_conflicts");

    let watch_conflicts = watch_val.and_then(count_conflict_value).unwrap_or(0);
    let peer_conflicts = peer_val.and_then(count_conflict_value).unwrap_or(0);
    let direct_conflicts = direct_val.and_then(count_conflict_value).unwrap_or(0);

    let mut sync_conflict_paths = Vec::new();
    for val in [watch_val, peer_val, direct_val].into_iter().flatten() {
        extract_conflict_paths(val, &mut sync_conflict_paths);
    }

    let sync_health = obj
        .get("sync_health")
        .filter(|v| !v.is_null())
        .and_then(|v| serde_json::from_value::<WorkspaceSyncHealth>(v.clone()).ok());
    let mut sync_conflict_count = watch_conflicts + peer_conflicts + direct_conflicts;
    if let Some(ref sh) = sync_health {
        sync_conflict_count = sync_conflict_count.max(sh.conflict_count);
        for c in &sh.conflicts {
            push_unique_string(&mut sync_conflict_paths, &c.path);
        }
    }

    Ok(ReadyzSummary {
        retrieval_mode,
        sync_conflict_count,
        sync_conflict_paths,
        sync_health,
    })
}

pub(crate) fn configure_no_window(cmd: &mut Command) {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt as _;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        cmd.creation_flags(CREATE_NO_WINDOW);
    }
    #[cfg(not(windows))]
    {
        let _ = cmd;
    }
}

/// Build CLI arguments for `escurel init`.
#[must_use]
pub fn build_init_args(workspace: &str, pack: &str, sync_dir: Option<&Path>) -> Vec<String> {
    let mut args = vec![
        "init".to_owned(),
        "--workspace".to_owned(),
        workspace.to_owned(),
        "--pack".to_owned(),
        pack.to_owned(),
    ];
    if let Some(dir) = sync_dir {
        args.push("--sync-dir".to_owned());
        args.push(dir.to_string_lossy().into_owned());
    }
    args
}

/// Build CLI arguments for `escurel workspace add <name> --pack <pack> [--sync-dir <dir>]`.
#[must_use]
pub fn build_workspace_add_args(name: &str, pack: &str, sync_dir: Option<&Path>) -> Vec<String> {
    let mut args = vec![
        "workspace".to_owned(),
        "add".to_owned(),
        name.to_owned(),
        "--pack".to_owned(),
        pack.to_owned(),
    ];
    if let Some(dir) = sync_dir {
        args.push("--sync-dir".to_owned());
        args.push(dir.to_string_lossy().into_owned());
    }
    args
}

/// Build CLI arguments for `escurel restore <archive> [--force]` (optionally scoped to a workspace).
#[must_use]
pub fn build_restore_args(
    archive_path: &Path,
    workspace: Option<&str>,
    force: bool,
) -> Vec<String> {
    let mut args = Vec::new();
    if let Some(ws) = workspace.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--workspace".to_owned());
        args.push(ws.to_owned());
    }
    args.push("restore".to_owned());
    args.push(archive_path.to_string_lossy().into_owned());
    if force {
        args.push("--force".to_owned());
    }
    args
}

/// Build CLI arguments for `escurel uninstall --dry-run`.
#[must_use]
pub fn build_uninstall_dry_run_args() -> Vec<String> {
    vec!["uninstall".to_owned(), "--dry-run".to_owned()]
}

pub(super) fn cli_capture_timeout(args: &[String]) -> Duration {
    match args.first().map(String::as_str) {
        Some("ingest" | "backup" | "restore") => Duration::from_secs(300),
        _ => Duration::from_secs(120),
    }
}

pub(super) fn ensure_cli_capture_dir() -> Result<PathBuf, CliError> {
    let dir = std::env::temp_dir().join("escurel-desktop-cli");
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        builder.mode(0o700);
    }
    builder.create(&dir).map_err(|e| {
        CliError::new(format!(
            "failed to create temp capture dir {}: {e}",
            dir.display()
        ))
    })?;
    // Opportunistically clean up stale capture files older than 1 hour.
    if let Ok(entries) = std::fs::read_dir(&dir) {
        let cutoff = std::time::SystemTime::now().checked_sub(Duration::from_secs(3600));
        for entry in entries.flatten() {
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some("tmp") {
                continue;
            }
            if let (Some(cutoff), Ok(meta)) = (cutoff, entry.metadata())
                && let Ok(modified) = meta.modified()
                && modified < cutoff
            {
                let _ = std::fs::remove_file(&path);
            }
        }
    }
    Ok(dir)
}

pub(super) fn create_capture_file(path: &Path) -> Result<std::fs::File, CliError> {
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        opts.mode(0o600);
    }
    opts.open(path).map_err(|e| {
        CliError::new(format!(
            "failed to create temp capture file {}: {e}",
            path.display()
        ))
    })
}

/// Execute `cmd` while capturing stdout/stderr via private temp files instead of OS pipes.
///
/// On Windows, `std::process::Command::spawn` inherits handles across child processes, so a
/// detached grandchild daemon (`escurel-server.exe`, `escurel-runner.exe`) would keep pipe write
/// ends open and block `Command::output()` forever. Polling `try_wait()` against temp files
/// returns as soon as the direct CLI process exits.
pub(super) fn run_command_capture_via_tempfiles(
    cmd: &mut Command,
    bin: &Path,
    args: &[String],
    timeout: Duration,
) -> Result<(std::process::ExitStatus, Vec<u8>, Vec<u8>), CliError> {
    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    let dir = ensure_cli_capture_dir()?;
    let pid = std::process::id();
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let out_path = dir.join(format!("{pid}-{seq}-out.tmp"));
    let err_path = dir.join(format!("{pid}-{seq}-err.tmp"));

    let out_file = create_capture_file(&out_path)?;
    let err_file = match create_capture_file(&err_path) {
        Ok(f) => f,
        Err(e) => {
            let _ = std::fs::remove_file(&out_path);
            return Err(e);
        }
    };

    let mut child = match cmd
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::from(out_file))
        .stderr(std::process::Stdio::from(err_file))
        .spawn()
    {
        Ok(c) => c,
        Err(e) => {
            let _ = std::fs::remove_file(&out_path);
            let _ = std::fs::remove_file(&err_path);
            return Err(CliError::new(format!(
                "failed to execute {}: {e}",
                bin.display()
            )));
        }
    };

    let started = std::time::Instant::now();
    let mut poll_ms = 10u64;
    let status = loop {
        match child.try_wait() {
            Ok(Some(st)) => break st,
            Ok(None) => {
                if started.elapsed() >= timeout {
                    let _ = child.kill();
                    let _ = child.wait();
                    let _ = std::fs::remove_file(&out_path);
                    let _ = std::fs::remove_file(&err_path);
                    return Err(CliError::new(format!(
                        "timed out waiting for `escurel {}`",
                        args.join(" ")
                    )));
                }
                std::thread::sleep(Duration::from_millis(poll_ms));
                poll_ms = (poll_ms + 10).min(50);
            }
            Err(e) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = std::fs::remove_file(&out_path);
                let _ = std::fs::remove_file(&err_path);
                return Err(CliError::new(format!(
                    "failed waiting for {}: {e}",
                    bin.display()
                )));
            }
        }
    };

    let stdout = std::fs::read(&out_path).unwrap_or_default();
    let stderr = std::fs::read(&err_path).unwrap_or_default();
    let _ = std::fs::remove_file(&out_path);
    let _ = std::fs::remove_file(&err_path);
    Ok((status, stdout, stderr))
}

/// Invoke `escurel` with the given arguments and extra environment variables.
pub fn run_cli_with_env(
    bin: &Path,
    args: &[String],
    extra_env: &[(&str, &str)],
) -> Result<String, CliError> {
    let mut cmd = Command::new(bin);
    cmd.args(args);
    configure_no_window(&mut cmd);
    for (k, v) in extra_env {
        cmd.env(k, v);
    }
    let timeout = cli_capture_timeout(args);
    let (status, stdout_bytes, stderr_bytes) =
        run_command_capture_via_tempfiles(&mut cmd, bin, args, timeout)?;

    let stdout = String::from_utf8_lossy(&stdout_bytes).into_owned();
    let stderr = String::from_utf8_lossy(&stderr_bytes).into_owned();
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
    Ok(stdout)
}

/// Invoke `escurel` with the given arguments and return its stdout.
pub fn run_cli(bin: &Path, args: &[String]) -> Result<String, CliError> {
    run_cli_with_env(bin, args, &[])
}

pub(super) fn run_cli_json_value(bin: &Path, args: &[String]) -> Result<Value, CliError> {
    let stdout = run_cli(bin, args)?;
    serde_json::from_str(&stdout).map_err(|e| {
        CliError::new(format!(
            "invalid JSON from `escurel {}`: {e}",
            args.join(" ")
        ))
    })
}

pub(super) fn run_cli_json_value_with_env(
    bin: &Path,
    args: &[String],
    extra_env: &[(&str, &str)],
) -> Result<Value, CliError> {
    let stdout = run_cli_with_env(bin, args, extra_env)?;
    serde_json::from_str(&stdout).map_err(|e| {
        CliError::new(format!(
            "invalid JSON from `escurel {}`: {e}",
            args.join(" ")
        ))
    })
}

/// Invoke `escurel status` and parse the resulting [`DaemonStatus`].
pub fn run_status(bin: &Path) -> Result<DaemonStatus, CliError> {
    let stdout = run_cli(bin, &["status".to_owned()])?;
    parse_status_json(&stdout)
}

/// Invoke `escurel workspace list` and parse the resulting workspace list.
pub fn run_workspaces(bin: &Path) -> Result<Vec<WorkspaceSummary>, CliError> {
    let stdout = run_cli(bin, &["workspace".to_owned(), "list".to_owned()])?;
    parse_workspaces_json(&stdout)
}

/// Invoke `escurel workspace use <name>`.
pub fn run_workspace_use(bin: &Path, name: &str) -> Result<Value, CliError> {
    run_cli_json_value(
        bin,
        &["workspace".to_owned(), "use".to_owned(), name.to_owned()],
    )
}

/// Invoke `escurel init` with the selected workspace, starter pack, and optional sync folder.
pub fn run_init(
    bin: &Path,
    workspace: &str,
    pack: &str,
    sync_dir: Option<&Path>,
) -> Result<Value, CliError> {
    let args = build_init_args(workspace, pack, sync_dir);
    run_cli_json_value(bin, &args)
}

/// Invoke `escurel up`.
pub fn run_up(bin: &Path) -> Result<Value, CliError> {
    run_cli_json_value(bin, &["up".to_owned()])
}

/// Invoke `escurel down`.
pub fn run_down(bin: &Path) -> Result<Value, CliError> {
    run_cli_json_value(bin, &["down".to_owned()])
}

/// Invoke `escurel workspace add <name> --pack <pack> [--sync-dir <dir>]`.
pub fn run_workspace_add(
    bin: &Path,
    name: &str,
    pack: &str,
    sync_dir: Option<&Path>,
) -> Result<Value, CliError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(CliError::new("workspace name is empty"));
    }
    let args = build_workspace_add_args(trimmed, pack.trim(), sync_dir);
    run_cli_json_value(bin, &args)
}

/// Invoke `escurel restore <archive> [--force]` (optionally scoped to a workspace).
pub fn run_restore(
    bin: &Path,
    archive_path: &Path,
    workspace: Option<&str>,
    force: bool,
) -> Result<Value, CliError> {
    let args = build_restore_args(archive_path, workspace, force);
    run_cli_json_value(bin, &args)
}

/// Invoke `escurel uninstall --dry-run`.
pub fn run_uninstall_dry_run(bin: &Path) -> Result<Value, CliError> {
    let args = build_uninstall_dry_run_args();
    run_cli_json_value(bin, &args)
}

/// Invoke `escurel backup` (optionally scoped to a workspace).
pub fn run_backup(bin: &Path, workspace: Option<&str>) -> Result<Value, CliError> {
    let mut args = Vec::new();
    if let Some(ws) = workspace.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--workspace".to_owned());
        args.push(ws.to_owned());
    }
    args.push("backup".to_owned());
    run_cli_json_value(bin, &args)
}

fn loopback_http_get(host: &str, port: u16, path: &str, bearer: Option<&str>) -> Option<String> {
    let timeout = Duration::from_millis(800);
    let addrs = (host, port).to_socket_addrs().ok()?;
    let mut stream = connect_first_loopback(addrs, timeout)?;
    stream.set_read_timeout(Some(timeout)).ok()?;
    stream.set_write_timeout(Some(timeout)).ok()?;
    let auth = match bearer.map(str::trim).filter(|t| !t.is_empty()) {
        Some(t) => format!("Authorization: Bearer {t}\r\n"),
        None => String::new(),
    };
    let req =
        format!("GET {path} HTTP/1.0\r\nHost: {host}:{port}\r\n{auth}Connection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).ok()?;
    let mut buf = Vec::new();
    stream.take(256 * 1024).read_to_end(&mut buf).ok()?;
    let text = String::from_utf8(buf).ok()?;
    let (_, body) = text.split_once("\r\n\r\n")?;
    Some(body.to_owned())
}

fn read_desktop_local_bearer() -> Option<String> {
    let token_path = std::env::var_os("ESCUREL_LOCAL_TOKEN_FILE")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            default_data_dir_for(TargetOs::current(), &ProcessEnv).map(|d| d.join("token"))
        })?;
    let raw = std::fs::read_to_string(token_path).ok()?;
    let trimmed = raw.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// Best-effort loopback-only fetch of `/w/<name>/readyz` to populate conflict counts.
pub fn enrich_status_with_readyz(status: &mut DaemonStatus) {
    if !status.running {
        return;
    }
    let Some(base_url) = status.listen_url.as_deref() else {
        return;
    };
    let Some((host, port)) = parse_loopback_http_host_port(base_url) else {
        return;
    };
    let bearer = read_desktop_local_bearer();
    let mut total_conflicts = 0usize;
    let mut saw_any = false;
    for ws in &mut status.workspaces {
        let path = format!("/w/{}/readyz", ws.name);
        if let Some(body) = loopback_http_get(&host, port, &path, bearer.as_deref())
            && let Ok(rz) = parse_readyz_json(&body)
        {
            saw_any = true;
            ws.sync_conflict_count = ws.sync_conflict_count.max(rz.sync_conflict_count);
            for p in &rz.sync_conflict_paths {
                push_unique_string(&mut ws.sync_conflict_paths, p);
            }
            if ws.retrieval_mode.is_none() {
                ws.retrieval_mode = rz.retrieval_mode;
            }
            if let Some(sh) = rz.sync_health {
                ws.sync_health = Some(sh);
            }
        }
        total_conflicts += ws.sync_conflict_count;
    }
    if saw_any {
        status.sync_conflict_count = status.sync_conflict_count.max(total_conflicts);
        for ws in &status.workspaces {
            for p in &ws.sync_conflict_paths {
                push_unique_string(&mut status.sync_conflict_paths, p);
            }
        }
        if status.retrieval_mode.is_none() {
            status.retrieval_mode = status.active_workspace.as_deref().and_then(|name| {
                status
                    .workspaces
                    .iter()
                    .find(|w| w.name == name)
                    .and_then(|w| w.retrieval_mode.clone())
            });
        }
    }
}

fn strip_version_prefix(v: &str) -> &str {
    let trimmed = v.trim();
    let without_v = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    without_v.split('+').next().unwrap_or(without_v)
}

fn compare_prerelease(a: Option<&str>, b: Option<&str>) -> Ordering {
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(pa), Some(pb)) => {
            let mut ia = pa.split('.');
            let mut ib = pb.split('.');
            loop {
                match (ia.next(), ib.next()) {
                    (None, None) => return Ordering::Equal,
                    (None, Some(_)) => return Ordering::Less,
                    (Some(_), None) => return Ordering::Greater,
                    (Some(sa), Some(sb)) => {
                        let ord = match (sa.parse::<u64>(), sb.parse::<u64>()) {
                            (Ok(na), Ok(nb)) => na.cmp(&nb),
                            (Ok(_), Err(_)) => Ordering::Less,
                            (Err(_), Ok(_)) => Ordering::Greater,
                            (Err(_), Err(_)) => sa.cmp(sb),
                        };
                        if ord != Ordering::Equal {
                            return ord;
                        }
                    }
                }
            }
        }
    }
}

/// Compare two CalVer or SemVer version strings (e.g. `2026.12.19`, `v2026.12.20`, `1.0.0`).
#[must_use]
pub fn compare_versions(current: &str, latest: &str) -> Ordering {
    let cur = strip_version_prefix(current);
    let lat = strip_version_prefix(latest);
    let (cur_core, cur_pre) = cur
        .split_once('-')
        .map_or((cur, None), |(c, p)| (c, Some(p)));
    let (lat_core, lat_pre) = lat
        .split_once('-')
        .map_or((lat, None), |(c, p)| (c, Some(p)));

    let cur_parts: Vec<u64> = cur_core
        .split('.')
        .filter_map(|p| p.parse::<u64>().ok())
        .collect();
    let lat_parts: Vec<u64> = lat_core
        .split('.')
        .filter_map(|p| p.parse::<u64>().ok())
        .collect();

    if !cur_parts.is_empty() && !lat_parts.is_empty() {
        let max_len = cur_parts.len().max(lat_parts.len());
        for i in 0..max_len {
            let a = cur_parts.get(i).copied().unwrap_or(0);
            let b = lat_parts.get(i).copied().unwrap_or(0);
            match a.cmp(&b) {
                Ordering::Equal => continue,
                ord => return ord,
            }
        }
        return compare_prerelease(cur_pre, lat_pre);
    }

    cur.cmp(lat)
}

fn fetch_url_body(url: &str) -> Result<String, String> {
    if let Some(rest) = url.strip_prefix("http://") {
        let (authority, path_tail) = match rest.split_once('/') {
            Some((a, p)) => (a, format!("/{p}")),
            None => (rest, "/".to_owned()),
        };
        let (host, port) = parse_loopback_http_host_port(&format!("http://{authority}"))
            .ok_or_else(|| "refusing insecure non-loopback http:// update URL".to_owned())?;
        let timeout = Duration::from_millis(1500);
        let addrs = (host.as_str(), port)
            .to_socket_addrs()
            .map_err(|e| format!("failed to resolve update server: {e}"))?;
        let mut stream = connect_first_loopback(addrs, timeout)
            .ok_or_else(|| "could not reach update server".to_owned())?;
        stream
            .set_read_timeout(Some(timeout))
            .map_err(|e| format!("timeout setup failed: {e}"))?;
        stream
            .set_write_timeout(Some(timeout))
            .map_err(|e| format!("timeout setup failed: {e}"))?;
        let req = format!(
            "GET {path_tail} HTTP/1.1\r\nHost: {host}:{port}\r\nAccept: application/vnd.github+json\r\nUser-Agent: escurel-desktop/{CURRENT_VERSION}\r\nConnection: close\r\n\r\n"
        );
        stream
            .write_all(req.as_bytes())
            .map_err(|e| format!("failed to send update request: {e}"))?;
        let mut buf = Vec::new();
        stream
            .take(512 * 1024)
            .read_to_end(&mut buf)
            .map_err(|e| format!("failed to read update response: {e}"))?;
        let text =
            String::from_utf8(buf).map_err(|e| format!("invalid UTF-8 from update server: {e}"))?;
        let (head, body) = text
            .split_once("\r\n\r\n")
            .ok_or_else(|| "malformed HTTP response from update server".to_owned())?;
        let status_line = head.lines().next().unwrap_or("");
        if !status_line.contains(" 200") {
            return Err(format!("update server returned: {status_line}"));
        }
        return Ok(body.to_owned());
    }

    if url.starts_with("https://") {
        let mut curl_cmd = Command::new("curl");
        curl_cmd.args([
            "-fsSL",
            "--proto",
            "=https",
            "--max-time",
            "5",
            "-H",
            "Accept: application/vnd.github+json",
            "-H",
            &format!("User-Agent: escurel-desktop/{CURRENT_VERSION}"),
            url,
        ]);
        configure_no_window(&mut curl_cmd);
        let output = curl_cmd
            .output()
            .map_err(|e| format!("update check unavailable (curl error: {e})"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            let detail = stderr.trim();
            return Err(if detail.is_empty() {
                "offline or release server unreachable".to_owned()
            } else {
                format!("update check failed: {detail}")
            });
        }
        return String::from_utf8(output.stdout)
            .map_err(|e| format!("invalid UTF-8 from release API: {e}"));
    }

    Err("unsupported update URL scheme (expected https:// or loopback http://)".to_owned())
}

/// Check the latest Escurel release version against an explicit current version.
#[must_use]
pub fn check_latest_release_version_with_current(
    current: &str,
    base_url: Option<&str>,
) -> UpdateCheckResult {
    let url = base_url
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .or_else(|| non_empty_env(&ProcessEnv, "ESCUREL_UPDATE_API_URL"))
        .unwrap_or_else(|| DEFAULT_UPDATE_API_URL.to_owned());

    let body = match fetch_url_body(&url) {
        Ok(b) => b,
        Err(error) => {
            return UpdateCheckResult {
                current_version: current.to_owned(),
                latest_version: None,
                update_available: false,
                release_url: None,
                error: Some(error),
            };
        }
    };

    let val: Value = match serde_json::from_str(&body) {
        Ok(v) => v,
        Err(e) => {
            return UpdateCheckResult {
                current_version: current.to_owned(),
                latest_version: None,
                update_available: false,
                release_url: None,
                error: Some(format!("invalid release metadata JSON: {e}")),
            };
        }
    };

    let latest = val
        .get("tag_name")
        .or_else(|| val.get("name"))
        .and_then(Value::as_str)
        .map(str::to_owned);
    let release_url = val
        .get("html_url")
        .and_then(Value::as_str)
        .map(str::to_owned);
    let update_available = latest
        .as_deref()
        .is_some_and(|lat| compare_versions(current, lat) == Ordering::Less);

    UpdateCheckResult {
        current_version: current.to_owned(),
        latest_version: latest,
        update_available,
        release_url,
        error: None,
    }
}

/// Check the latest Escurel release version for the current binary (`ESCUREL_UPDATE_API_URL` override supported).
#[must_use]
pub fn check_latest_release_version(base_url: Option<&str>) -> UpdateCheckResult {
    check_latest_release_version_with_current(CURRENT_VERSION, base_url)
}
