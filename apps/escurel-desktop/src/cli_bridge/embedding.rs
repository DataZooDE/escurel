//! Embedding provider configuration, API key secret files, and transactional rollback helpers.

use std::io::Write as _;
use std::path::{Path, PathBuf};

use serde_json::Value;

use super::paths::{paths_overlap, replace_file_atomic};
use super::process::{run_cli_json_value, run_down, run_up};
use super::types::CliError;

/// Supported API-key embedding providers whose secrets can be stored under OS app data.
pub const API_KEY_PROVIDERS: &[&str] = &["gemini", "openai", "openrouter"];

/// Where [`save_provider_api_key_file`] stores the key for `provider`.
#[must_use]
pub fn provider_api_key_path(data_dir: &Path, provider: &str) -> PathBuf {
    data_dir
        .join("secrets")
        .join(format!("{}.key", provider.trim().to_ascii_lowercase()))
}

/// Atomically save a provider API key to `<data_dir>/secrets/<provider>.key` (0600 on Unix).
///
/// Refuses invalid providers, empty secrets, and any path overlapping a workspace sync folder.
pub fn save_provider_api_key_file(
    data_dir: &Path,
    provider: &str,
    secret: &str,
    sync_dirs: &[PathBuf],
) -> Result<PathBuf, CliError> {
    let normalized_provider = provider.trim().to_ascii_lowercase();
    if !API_KEY_PROVIDERS.contains(&normalized_provider.as_str()) {
        return Err(CliError::new(format!(
            "unsupported API key provider `{provider}` (expected one of: {})",
            API_KEY_PROVIDERS.join(", ")
        )));
    }
    let trimmed_secret = secret.trim();
    if trimmed_secret.is_empty() {
        return Err(CliError::new("API key cannot be empty"));
    }

    let secrets_dir = data_dir.join("secrets");
    let target_path = provider_api_key_path(data_dir, provider);
    for sync_dir in sync_dirs {
        if paths_overlap(data_dir, sync_dir)
            || paths_overlap(&secrets_dir, sync_dir)
            || paths_overlap(&target_path, sync_dir)
        {
            return Err(CliError::new(format!(
                "refusing to store API key inside or overlapping synced workspace folder `{}`",
                sync_dir.display()
            )));
        }
    }

    std::fs::create_dir_all(&secrets_dir)
        .map_err(|e| CliError::new(format!("failed to create secrets directory: {e}")))?;

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mut perms = std::fs::metadata(&secrets_dir)
            .map_err(|e| CliError::new(format!("failed to stat secrets directory: {e}")))?
            .permissions();
        perms.set_mode(0o700);
        std::fs::set_permissions(&secrets_dir, perms)
            .map_err(|e| CliError::new(format!("failed to chmod secrets directory: {e}")))?;
    }

    // Re-check canonical overlap after directory creation in case of symlink redirection.
    for sync_dir in sync_dirs {
        if paths_overlap(&secrets_dir, sync_dir) || paths_overlap(&target_path, sync_dir) {
            return Err(CliError::new(format!(
                "refusing to store API key inside or overlapping synced workspace folder `{}`",
                sync_dir.display()
            )));
        }
    }

    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let tmp_path = secrets_dir.join(format!(
        ".{normalized_provider}.{}.{nanos}.tmp",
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
        .map_err(|e| CliError::new(format!("failed to create temp secret file: {e}")))?;

    let write_res = (|| -> std::io::Result<()> {
        file.write_all(trimmed_secret.as_bytes())?;
        file.write_all(b"\n")?;
        file.sync_all()
    })();
    drop(file);
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(CliError::new(format!("failed to write secret file: {e}")));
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
            "failed to finalize secret file `{}`: {e}",
            target_path.display()
        )));
    }

    Ok(target_path)
}

/// Validated embedding provider presets supported by Escurel Solo Local Mode.
pub const EMBEDDING_PROVIDERS: &[&str] = &["zero", "gemini", "openai", "openrouter"];

/// Build CLI arguments for `escurel embedding set --provider <p> [--model <m>] [--api-key-file <path>]`.
pub fn build_embedding_set_args(
    provider: &str,
    model: Option<&str>,
    api_key_file: Option<&Path>,
) -> Result<Vec<String>, CliError> {
    let normalized = provider.trim().to_ascii_lowercase();
    if !EMBEDDING_PROVIDERS.contains(&normalized.as_str()) {
        return Err(CliError::new(format!(
            "unsupported embedding provider `{provider}` (expected one of: {})",
            EMBEDDING_PROVIDERS.join(", ")
        )));
    }
    let mut args = vec![
        "embedding".to_owned(),
        "set".to_owned(),
        "--provider".to_owned(),
        normalized,
    ];
    if let Some(m) = model.map(str::trim).filter(|s| !s.is_empty()) {
        args.push("--model".to_owned());
        args.push(m.to_owned());
    }
    if let Some(key_file) = api_key_file {
        let text = key_file.to_string_lossy();
        let trimmed = text.trim();
        if !trimmed.is_empty() {
            args.push("--api-key-file".to_owned());
            args.push(trimmed.to_owned());
        }
    }
    Ok(args)
}

/// Invoke `escurel embedding set --provider <provider> [--model <model>] [--api-key-file <path>]`.
///
/// If an older `escurel` CLI does not yet implement `embedding set`, returns a
/// clear error guiding the user to upgrade or update `config.toml` directly.
pub fn run_embedding_set(
    bin: &Path,
    provider: &str,
    model: Option<&str>,
    api_key_file: Option<&Path>,
) -> Result<Value, CliError> {
    let args = build_embedding_set_args(provider, model, api_key_file)?;
    match run_cli_json_value(bin, &args) {
        Ok(val) => Ok(val),
        Err(err) => {
            let lower = err.message.to_ascii_lowercase();
            if lower.contains("unrecognized subcommand")
                || lower.contains("unknown subcommand")
                || lower.contains("invalid subcommand")
            {
                Err(CliError::new(
                    "Your installed escurel CLI does not support `embedding set` yet. Upgrade escurel or set `[embedding].provider` in config.toml directly.",
                ))
            } else {
                Err(err)
            }
        }
    }
}

/// Contents of a file before a change, so the change can be undone.
#[derive(Debug)]
pub struct FileSnapshot {
    path: PathBuf,
    contents: Option<Vec<u8>>,
}

impl FileSnapshot {
    /// Remember the current contents of `path`; a missing file is remembered as missing.
    pub fn capture(path: &Path) -> Result<Self, CliError> {
        let contents = match std::fs::read(path) {
            Ok(bytes) => Some(bytes),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => {
                return Err(CliError::new(format!(
                    "failed to read {}: {e}",
                    path.display()
                )));
            }
        };
        Ok(Self {
            path: path.to_path_buf(),
            contents,
        })
    }

    /// Put the remembered contents back. An existing file keeps its permissions.
    pub fn restore(&self) -> std::io::Result<()> {
        match &self.contents {
            Some(bytes) => std::fs::write(&self.path, bytes),
            None => match std::fs::remove_file(&self.path) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                _ => Ok(()),
            },
        }
    }
}

/// An embedding provider change and how to apply it to the daemon.
#[derive(Debug, Clone, Copy)]
pub struct EmbeddingChange<'a> {
    pub bin: &'a Path,
    pub provider: &'a str,
    pub model: Option<&'a str>,
    pub api_key_file: Option<&'a Path>,
    pub config_path: &'a Path,
    pub was_running: bool,
    pub restart_daemon: bool,
}

/// Save embedding settings and (re)start the daemon with them.
///
/// `snapshots` holds files the caller already changed for this save, such as the
/// API key file. If the daemon does not start with the new settings, those files
/// and `config.toml` are restored, and a daemon that was running is started again.
/// That outcome is reported as `{saved: false, rolled_back, error}`.
pub fn apply_embedding_change(
    change: &EmbeddingChange<'_>,
    mut snapshots: Vec<FileSnapshot>,
) -> Result<Value, CliError> {
    let restore_all = |snapshots: &[FileSnapshot]| {
        snapshots
            .iter()
            .filter_map(|s| s.restore().err())
            .map(|e| e.to_string())
            .collect::<Vec<_>>()
    };

    let config = FileSnapshot::capture(change.config_path);
    let saved = config.and_then(|config| {
        snapshots.push(config);
        run_embedding_set(
            change.bin,
            change.provider,
            change.model,
            change.api_key_file,
        )
    });
    let mut res = match saved {
        Ok(res) if res.is_object() => res,
        Ok(_) => serde_json::json!({}),
        Err(err) => {
            restore_all(&snapshots);
            return Err(err);
        }
    };

    let mut stopped = false;
    let started = if change.restart_daemon {
        let down = if change.was_running {
            run_down(change.bin)
                .map(|_| stopped = true)
                .map_err(|e| format!("Could not stop the daemon: {}", e.message))
        } else {
            Ok(())
        };
        down.and_then(|()| {
            run_up(change.bin)
                .map(|_| ())
                .map_err(|e| format!("The daemon did not start: {}", e.message))
        })
    } else {
        Ok(())
    };

    match started {
        Ok(()) => {
            res["saved"] = Value::Bool(true);
            res["restarted"] = Value::Bool(change.restart_daemon);
            res["rolled_back"] = Value::Bool(false);
            res["daemon_running"] = Value::Bool(change.restart_daemon || change.was_running);
        }
        Err(mut error) => {
            let failures = restore_all(&snapshots);
            if !failures.is_empty() {
                error.push_str(&format!(
                    " Restoring the previous settings failed: {}",
                    failures.join("; ")
                ));
            }
            let mut daemon_running = change.was_running;
            if stopped && let Err(e) = run_up(change.bin) {
                daemon_running = false;
                error.push_str(&format!(" The daemon is stopped: {}", e.message));
            }
            res["saved"] = Value::Bool(!failures.is_empty());
            res["restarted"] = Value::Bool(false);
            res["rolled_back"] = Value::Bool(failures.is_empty());
            res["daemon_running"] = Value::Bool(daemon_running);
            res["error"] = Value::String(error);
        }
    }
    Ok(res)
}
