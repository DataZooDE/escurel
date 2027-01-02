//! Sync configuration, OAuth client secret handling, maintenance locks, and NDJSON streaming.

use std::io::{Read as _, Write as _};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

use serde::Deserialize;
use serde_json::Value;

use super::configure_no_window;
use super::paths::{expand_tilde_for, replace_file_atomic, validate_workspace_name};
use super::process::{create_capture_file, ensure_cli_capture_dir, run_cli_json_value};
use super::types::{
    CliError, DaemonStatus, EnvLookup, MaintenanceLockStatus, ProcessEnv, TargetOs,
};
use crate::sanitize::sanitize_cli_failure;

/// Parameters forwarded to `escurel sync login <provider> --emit-device-code-json`.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct SyncLoginArgs {
    pub provider: String,
    #[serde(default)]
    pub workspace: Option<String>,
    #[serde(default)]
    pub client_id: Option<String>,
    #[serde(default)]
    pub client_secret_file: Option<String>,
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub device_name: Option<String>,
    #[serde(default)]
    pub sync_secs: Option<u64>,
    #[serde(default)]
    pub apply_config: Option<bool>,
}

/// Parameters forwarded to `escurel sync set` (`--dry-run --json` or `--emit-progress-json`).
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct SyncSetArgs {
    #[serde(default)]
    pub workspace: Option<String>,
    pub kind: String,
    #[serde(default)]
    pub path: Option<String>,
    #[serde(default)]
    pub folder: Option<String>,
    #[serde(default)]
    pub folder_id: Option<String>,
    #[serde(default)]
    pub client_id: Option<String>,
    #[serde(default)]
    pub device_name: Option<String>,
    #[serde(default)]
    pub sync_secs: Option<u64>,
    #[serde(default)]
    pub source_policy: Option<String>,
    #[serde(default)]
    pub conflict_policy: Option<String>,
    #[serde(default)]
    pub skip_final_pull: Option<bool>,
}

/// Strip OAuth tokens or secret keys recursively before returning sync payloads to WebView JS.
pub fn redact_sync_secrets(val: &mut Value) {
    match val {
        Value::Object(map) => {
            const SENSITIVE_KEYS: &[&str] = &[
                "access_token",
                "refresh_token",
                "id_token",
                "client_secret",
                "token",
                "bearer_token",
            ];
            for key in SENSITIVE_KEYS {
                map.remove(*key);
            }
            for child in map.values_mut() {
                redact_sync_secrets(child);
            }
        }
        Value::Array(items) => {
            for item in items {
                redact_sync_secrets(item);
            }
        }
        _ => {}
    }
}

/// Validate an external OAuth verification URL before passing it to the OS opener.
/// Strictly requires `https://` with a non-empty host and no whitespace, control chars, or userinfo.
pub fn validate_https_verification_url(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("verification URL is empty".to_owned());
    }
    if trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(
            "verification URL must not contain whitespace or control characters".to_owned(),
        );
    }
    let rest = trimmed
        .strip_prefix("https://")
        .ok_or_else(|| "verification URL must start with https://".to_owned())?;
    let authority = rest.split('/').next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return Err("verification URL has an invalid host".to_owned());
    }
    Ok(trimmed.to_owned())
}

fn clean_opt_workspace(workspace: Option<&str>) -> Result<Option<String>, CliError> {
    let Some(ws) = workspace.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    validate_workspace_name(ws).map_err(CliError::new)?;
    Ok(Some(ws.to_owned()))
}

/// Build CLI arguments for `escurel [--workspace <ws>] sync status --json`.
pub fn build_sync_status_args(workspace: Option<&str>) -> Result<Vec<String>, CliError> {
    let mut args = Vec::new();
    if let Some(ws) = clean_opt_workspace(workspace)? {
        args.push("--workspace".to_owned());
        args.push(ws);
    }
    args.push("sync".to_owned());
    args.push("status".to_owned());
    args.push("--json".to_owned());
    Ok(args)
}

/// Build CLI arguments for `escurel [--workspace <ws>] sync now [--timeout-ms <ms>] --json`.
pub fn build_sync_now_args(
    workspace: Option<&str>,
    timeout_ms: Option<u64>,
) -> Result<Vec<String>, CliError> {
    let mut args = Vec::new();
    if let Some(ws) = clean_opt_workspace(workspace)? {
        args.push("--workspace".to_owned());
        args.push(ws);
    }
    args.push("sync".to_owned());
    args.push("now".to_owned());
    if let Some(ms) = timeout_ms {
        args.push("--timeout-ms".to_owned());
        args.push(ms.to_string());
    }
    args.push("--json".to_owned());
    Ok(args)
}

/// Persist an OAuth client secret strictly in OS app data (`<data_dir>/oauth/<ws>-<provider>.client-secret`, 0600 on Unix).
pub fn save_oauth_client_secret_file(
    data_dir: &Path,
    workspace: &str,
    provider: &str,
    secret: &str,
) -> Result<PathBuf, CliError> {
    let ws = clean_opt_workspace(Some(workspace))?
        .ok_or_else(|| CliError::new("workspace name is required for OAuth client secret"))?;
    let normalized_provider = match provider.trim().to_ascii_lowercase().as_str() {
        "onedrive" | "graph" => "onedrive",
        "gdrive" | "google_drive" | "drive" => "gdrive",
        other => {
            return Err(CliError::new(format!(
                "unsupported OAuth sync provider `{other}` (expected `onedrive` or `gdrive`)"
            )));
        }
    };
    let trimmed_secret = secret.trim();
    if trimmed_secret.is_empty() {
        return Err(CliError::new("OAuth client secret cannot be empty"));
    }

    let oauth_dir = data_dir.join("oauth");
    std::fs::create_dir_all(&oauth_dir)
        .map_err(|e| CliError::new(format!("failed to create oauth directory: {e}")))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mut perms = std::fs::metadata(&oauth_dir)
            .map_err(|e| CliError::new(format!("failed to stat oauth directory: {e}")))?
            .permissions();
        perms.set_mode(0o700);
        std::fs::set_permissions(&oauth_dir, perms)
            .map_err(|e| CliError::new(format!("failed to chmod oauth directory: {e}")))?;
    }

    let target_path = oauth_dir.join(format!("{ws}-{normalized_provider}.client-secret"));
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let tmp_path = oauth_dir.join(format!(
        ".{ws}-{normalized_provider}.{}.{nanos}.tmp",
        std::process::id()
    ));

    let mut open_opts = std::fs::OpenOptions::new();
    open_opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        open_opts.mode(0o600);
    }

    let mut file = open_opts
        .open(&tmp_path)
        .map_err(|e| CliError::new(format!("failed to create temp OAuth secret file: {e}")))?;
    let write_res = (|| -> std::io::Result<()> {
        file.write_all(trimmed_secret.as_bytes())?;
        file.write_all(b"\n")?;
        file.sync_all()
    })();
    drop(file);
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(CliError::new(format!(
            "failed to write OAuth secret file: {e}"
        )));
    }

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        if let Ok(meta) = std::fs::metadata(&tmp_path) {
            let mut perms = meta.permissions();
            perms.set_mode(0o600);
            let _ = std::fs::set_permissions(&tmp_path, perms);
        }
    }

    if let Err(e) = replace_file_atomic(&tmp_path, &target_path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(CliError::new(format!(
            "failed to finalize OAuth secret file `{}`: {e}",
            target_path.display()
        )));
    }
    Ok(target_path)
}

/// Build CLI arguments for `escurel sync login <onedrive|gdrive> ... --emit-device-code-json`.
pub fn build_sync_login_args(req: &SyncLoginArgs) -> Result<Vec<String>, CliError> {
    let provider = match req.provider.trim().to_ascii_lowercase().as_str() {
        "onedrive" | "graph" => "onedrive",
        "gdrive" | "google_drive" | "drive" => "gdrive",
        other => {
            return Err(CliError::new(format!(
                "unsupported OAuth sync provider `{other}` (expected `onedrive` or `gdrive`)"
            )));
        }
    };
    let mut args = vec!["sync".to_owned(), "login".to_owned(), provider.to_owned()];
    if let Some(ws) = clean_opt_workspace(req.workspace.as_deref())? {
        args.push("--workspace".to_owned());
        args.push(ws);
    }
    if let Some(cid) = req
        .client_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--client-id".to_owned());
        args.push(cid.to_owned());
    }
    if let Some(secret_file) = req
        .client_secret_file
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--client-secret-file".to_owned());
        args.push(secret_file.to_owned());
    }
    if let Some(folder) = req
        .folder
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--folder".to_owned());
        args.push(folder.to_owned());
    }
    if let Some(dev) = req
        .device_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--device-name".to_owned());
        args.push(dev.to_owned());
    }
    if let Some(secs) = req.sync_secs
        && secs > 0
    {
        args.push("--sync-secs".to_owned());
        args.push(secs.to_string());
    }
    if req.apply_config == Some(true) {
        args.push("--apply-config".to_owned());
    }
    args.push("--emit-device-code-json".to_owned());
    Ok(args)
}

/// Build CLI arguments for `escurel sync set` using an explicit OS and environment.
pub fn build_sync_set_args_with_env(
    req: &SyncSetArgs,
    dry_run: bool,
    emit_progress: bool,
    os: TargetOs,
    env: &dyn EnvLookup,
) -> Result<Vec<String>, CliError> {
    let kind = match req.kind.trim().to_ascii_lowercase().as_str() {
        "local" => "local",
        "local_folder" => "local_folder",
        "onedrive" | "graph" => "onedrive",
        "gdrive" | "google_drive" | "drive" => "gdrive",
        other => {
            return Err(CliError::new(format!(
                "unsupported sync kind `{other}` (expected local, local_folder, onedrive, or gdrive)"
            )));
        }
    };
    let mut args = vec![
        "sync".to_owned(),
        "set".to_owned(),
        "--kind".to_owned(),
        kind.to_owned(),
    ];
    if let Some(ws) = clean_opt_workspace(req.workspace.as_deref())? {
        args.push("--workspace".to_owned());
        args.push(ws);
    }
    if let Some(raw_path) = req.path.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        let expanded = expand_tilde_for(raw_path, os, env);
        args.push("--path".to_owned());
        args.push(expanded.to_string_lossy().into_owned());
    }
    if let Some(folder) = req
        .folder
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--folder".to_owned());
        args.push(folder.to_owned());
    }
    if let Some(fid) = req
        .folder_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--folder-id".to_owned());
        args.push(fid.to_owned());
    }
    if let Some(cid) = req
        .client_id
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--client-id".to_owned());
        args.push(cid.to_owned());
    }
    if let Some(dev) = req
        .device_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        args.push("--device-name".to_owned());
        args.push(dev.to_owned());
    }
    if let Some(secs) = req.sync_secs
        && secs > 0
    {
        args.push("--sync-secs".to_owned());
        args.push(secs.to_string());
    }
    if let Some(sp) = req
        .source_policy
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let normalized = match sp.to_ascii_lowercase().as_str() {
            "keep" => "keep",
            "move" => "move",
            other => {
                return Err(CliError::new(format!(
                    "unsupported source policy `{other}` (expected keep or move)"
                )));
            }
        };
        args.push("--source-policy".to_owned());
        args.push(normalized.to_owned());
    }
    if let Some(cp) = req
        .conflict_policy
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let normalized = match cp.to_ascii_lowercase().as_str() {
            "keep-both" | "keep_both" => "keep-both",
            "prefer-local" | "prefer_local" => "prefer-local",
            "prefer-remote" | "prefer_remote" => "prefer-remote",
            other => {
                return Err(CliError::new(format!(
                    "unsupported conflict policy `{other}` (expected keep-both, prefer-local, or prefer-remote)"
                )));
            }
        };
        args.push("--conflict-policy".to_owned());
        args.push(normalized.to_owned());
    }
    if req.skip_final_pull == Some(true) {
        args.push("--skip-final-pull".to_owned());
    }
    if dry_run {
        args.push("--dry-run".to_owned());
        args.push("--json".to_owned());
    } else if emit_progress {
        args.push("--emit-progress-json".to_owned());
    } else {
        args.push("--json".to_owned());
    }
    Ok(args)
}

/// Build CLI arguments for `escurel sync set` using the current OS and process env.
pub fn build_sync_set_args(
    req: &SyncSetArgs,
    dry_run: bool,
    emit_progress: bool,
) -> Result<Vec<String>, CliError> {
    build_sync_set_args_with_env(
        req,
        dry_run,
        emit_progress,
        TargetOs::current(),
        &ProcessEnv,
    )
}

/// Build CLI arguments for `escurel sync recover [--workspace <ws>] --rollback|--resume`.
pub fn build_sync_recover_args(
    workspace: Option<&str>,
    mode: &str,
    emit_progress: bool,
) -> Result<Vec<String>, CliError> {
    let flag = match mode.trim().to_ascii_lowercase().as_str() {
        "rollback" => "--rollback",
        "resume" => "--resume",
        other => {
            return Err(CliError::new(format!(
                "unsupported recovery mode `{other}` (expected rollback or resume)"
            )));
        }
    };
    let mut args = vec!["sync".to_owned(), "recover".to_owned()];
    if let Some(ws) = clean_opt_workspace(workspace)? {
        args.push("--workspace".to_owned());
        args.push(ws);
    }
    args.push(flag.to_owned());
    if emit_progress {
        args.push("--emit-progress-json".to_owned());
    } else {
        args.push("--json".to_owned());
    }
    Ok(args)
}

fn is_lock_held(data_dir: &Path) -> bool {
    let lock_path = data_dir.join("server.lock");
    let guard_path = data_dir.join("server.lock.guard");
    if let Ok(guard) = std::fs::OpenOptions::new().read(true).open(&guard_path) {
        return match guard.try_lock_shared() {
            Ok(()) => {
                let _ = guard.unlock();
                false
            }
            Err(std::fs::TryLockError::WouldBlock) => true,
            Err(_) => false,
        };
    }
    #[cfg(unix)]
    if let Ok(legacy) = std::fs::OpenOptions::new().read(true).open(&lock_path) {
        return match legacy.try_lock_shared() {
            Ok(()) => {
                let _ = legacy.unlock();
                false
            }
            Err(std::fs::TryLockError::WouldBlock) => true,
            Err(_) => false,
        };
    }
    let _ = lock_path;
    false
}

/// Inspect `<data_dir>/server.lock` for an active `maintenance://<purpose>` lock.
#[must_use]
pub fn inspect_maintenance_lock(data_dir: &Path) -> Option<MaintenanceLockStatus> {
    let lock_path = data_dir.join("server.lock");
    let raw = std::fs::read_to_string(&lock_path).ok()?;
    let val: Value = serde_json::from_str(&raw).ok()?;
    if val.get("state").and_then(Value::as_str) == Some("stopped") {
        return None;
    }
    let url = val.get("url").and_then(Value::as_str)?.trim();
    let purpose = url.strip_prefix("maintenance://")?.trim();
    if purpose.is_empty() || !is_lock_held(data_dir) {
        return None;
    }
    let pid = val
        .get("pid")
        .and_then(Value::as_u64)
        .and_then(|p| u32::try_from(p).ok())
        .unwrap_or(0);
    let workspaces = val
        .get("workspaces")
        .and_then(Value::as_array)
        .map(|arr| {
            arr.iter()
                .filter_map(Value::as_str)
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default();
    let started_at = val
        .get("started_at")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    Some(MaintenanceLockStatus {
        active: true,
        purpose: purpose.to_owned(),
        pid,
        url: url.to_owned(),
        workspaces,
        started_at,
    })
}

/// Derive a fallback [`MaintenanceLockStatus`] if `escurel status` itself reports a maintenance URL.
#[must_use]
pub fn maintenance_lock_from_status(status: &DaemonStatus) -> Option<MaintenanceLockStatus> {
    if !status.running {
        return None;
    }
    let url = status.listen_url.as_deref()?.trim();
    let purpose = url.strip_prefix("maintenance://")?.trim();
    if purpose.is_empty() {
        return None;
    }
    Some(MaintenanceLockStatus {
        active: true,
        purpose: purpose.to_owned(),
        pid: status.pid.unwrap_or(0),
        url: url.to_owned(),
        workspaces: status.active_workspace.iter().cloned().collect(),
        started_at: String::new(),
    })
}

/// Inspect `<data_dir>/workspaces/<ws>/sync-migration.journal.json` for an unfinished migration.
#[must_use]
pub fn inspect_pending_migration_journal(data_dir: &Path, workspace: &str) -> Option<Value> {
    let ws = workspace.trim();
    if validate_workspace_name(ws).is_err() {
        return None;
    }
    let path = data_dir
        .join("workspaces")
        .join(ws)
        .join("sync-migration.journal.json");
    let raw = std::fs::read_to_string(path).ok()?;
    let mut val: Value = serde_json::from_str(&raw).ok()?;
    let phase = val.get("phase").and_then(Value::as_str).unwrap_or("");
    if phase == "completed" || phase == "rolled_back" {
        return None;
    }
    redact_sync_secrets(&mut val);
    Some(val)
}

/// Parse one NDJSON event line from `escurel sync ...`, redacting any sensitive token keys.
#[must_use]
pub fn parse_sync_ndjson_line(line: &str) -> Option<Value> {
    let trimmed = line.trim();
    if !trimmed.starts_with('{') {
        return None;
    }
    let mut val: Value = serde_json::from_str(trimmed).ok()?;
    if !val.is_object() {
        return None;
    }
    redact_sync_secrets(&mut val);
    Some(val)
}

/// Stream NDJSON lines from a long-running `escurel sync` command using private temp files.
///
/// Tailing a private temp file while polling `child.try_wait()` ensures:
/// 1. Real-time line-by-line event emission for device-code OAuth and migration steps.
/// 2. Zero Windows handle-inheritance hang when `escurel sync set` restarts detached daemons.
/// 3. Immediate cooperative cancellation via `cancel` (`sync_login_cancel_cmd`).
pub fn stream_cli_ndjson(
    bin: &Path,
    args: &[String],
    timeout: Duration,
    cancel: Option<&std::sync::atomic::AtomicBool>,
    mut on_event: impl FnMut(Value),
) -> Result<Option<Value>, CliError> {
    use std::io::Seek as _;

    static SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

    let dir = ensure_cli_capture_dir()?;
    let pid = std::process::id();
    let seq = SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let out_path = dir.join(format!("{pid}-stream-{seq}-out.tmp"));
    let err_path = dir.join(format!("{pid}-stream-{seq}-err.tmp"));

    let out_file = create_capture_file(&out_path)?;
    let err_file = match create_capture_file(&err_path) {
        Ok(f) => f,
        Err(e) => {
            let _ = std::fs::remove_file(&out_path);
            return Err(e);
        }
    };

    let mut cmd = Command::new(bin);
    cmd.args(args);
    configure_no_window(&mut cmd);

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

    let mut read_offset: u64 = 0;
    let mut partial = String::new();
    let mut last_event: Option<Value> = None;

    let mut drain_stdout = |flush_tail: bool| {
        if let Ok(mut f) = std::fs::File::open(&out_path)
            && f.seek(std::io::SeekFrom::Start(read_offset)).is_ok()
        {
            let mut chunk = Vec::new();
            if let Ok(n) = f.read_to_end(&mut chunk)
                && n > 0
            {
                read_offset += n as u64;
                partial.push_str(&String::from_utf8_lossy(&chunk));
            }
        }
        while let Some(pos) = partial.find('\n') {
            let line = partial[..pos].to_owned();
            partial.drain(..=pos);
            if let Some(ev) = parse_sync_ndjson_line(&line) {
                last_event = Some(ev.clone());
                on_event(ev);
            }
        }
        if flush_tail && !partial.trim().is_empty() {
            let line = std::mem::take(&mut partial);
            if let Some(ev) = parse_sync_ndjson_line(&line) {
                last_event = Some(ev.clone());
                on_event(ev);
            }
        }
    };

    let started = std::time::Instant::now();
    let status = loop {
        drain_stdout(false);

        if cancel.is_some_and(|flag| flag.load(std::sync::atomic::Ordering::SeqCst)) {
            let _ = child.kill();
            let _ = child.wait();
            let _ = std::fs::remove_file(&out_path);
            let _ = std::fs::remove_file(&err_path);
            return Err(CliError::new("cancelled"));
        }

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
                std::thread::sleep(Duration::from_millis(25));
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

    drain_stdout(true);
    let stderr_bytes = std::fs::read(&err_path).unwrap_or_default();
    let _ = std::fs::remove_file(&out_path);
    let _ = std::fs::remove_file(&err_path);

    if !status.success() {
        let stderr = String::from_utf8_lossy(&stderr_bytes);
        let from_last_event = last_event
            .as_ref()
            .filter(|ev| ev.get("event").and_then(Value::as_str) == Some("error"))
            .and_then(|ev| ev.get("error").and_then(Value::as_str))
            .map(str::to_owned);
        let detail = from_last_event
            .or_else(|| {
                let trimmed = stderr.trim();
                (!trimmed.is_empty()).then(|| sanitize_cli_failure(trimmed))
            })
            .unwrap_or_else(|| format!("exit status {status}"));
        return Err(CliError::new(detail));
    }

    Ok(last_event)
}

/// Invoke `escurel sync status [--workspace <ws>] --json`.
pub fn run_sync_status(bin: &Path, workspace: Option<&str>) -> Result<Value, CliError> {
    let args = build_sync_status_args(workspace)?;
    let mut val = run_cli_json_value(bin, &args)?;
    redact_sync_secrets(&mut val);
    Ok(val)
}

/// Invoke `escurel sync now [--workspace <ws>] [--timeout-ms <ms>] --json`.
pub fn run_sync_now(
    bin: &Path,
    workspace: Option<&str>,
    timeout_ms: Option<u64>,
) -> Result<Value, CliError> {
    let args = build_sync_now_args(workspace, timeout_ms)?;
    let mut val = run_cli_json_value(bin, &args)?;
    redact_sync_secrets(&mut val);
    Ok(val)
}

/// Invoke `escurel sync set ... --dry-run --json`.
pub fn run_sync_preview(bin: &Path, req: &SyncSetArgs) -> Result<Value, CliError> {
    let args = build_sync_set_args(req, true, false)?;
    let mut val = run_cli_json_value(bin, &args)?;
    redact_sync_secrets(&mut val);
    Ok(val)
}

/// Invoke `escurel sync recover [--workspace <ws>] --rollback|--resume --json`.
pub fn run_sync_recover(
    bin: &Path,
    workspace: Option<&str>,
    mode: &str,
) -> Result<Value, CliError> {
    let args = build_sync_recover_args(workspace, mode, false)?;
    let mut val = run_cli_json_value(bin, &args)?;
    redact_sync_secrets(&mut val);
    Ok(val)
}
