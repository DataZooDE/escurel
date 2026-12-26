//! Local workspace backup and restore (`escurel backup`, `escurel restore`).
//!
//! Backups archive ONLY canonical inputs (`markdown/`, `blobs/`, and
//! `config.toml`) and explicitly exclude derived DuckDB caches, WAL files,
//! `server.lock`, OAuth tokens, and local bearer tokens.

use std::fs::{File, OpenOptions};
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};
use std::process::Command;

use anyhow::{Context, Result, bail};
use clap::Args;
use escurel_local::{
    LocalInstanceLock, REBUILD_CORPUS_MARKER, WorkspaceLayout, atomic_replace_file, backups_dir,
    create_dir_0700, create_randomized_temp_file, random_hex, write_file_atomic,
};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use serde_json::{Value, json};
use tar::{Archive, Builder, EntryType};
use walkdir::WalkDir;

use crate::local::{
    find_server_binary, load_config, resolve_config_path, resolve_data_dir, validate_workspace_name,
};

const DEFAULT_MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;
const DEFAULT_MAX_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;
const DEFAULT_MAX_ENTRIES: usize = 100_000;

#[derive(Debug, Clone, Copy)]
struct RestoreLimits {
    max_file_bytes: u64,
    max_total_bytes: u64,
    max_entries: usize,
}

impl Default for RestoreLimits {
    fn default() -> Self {
        Self {
            max_file_bytes: DEFAULT_MAX_FILE_BYTES,
            max_total_bytes: DEFAULT_MAX_TOTAL_BYTES,
            max_entries: DEFAULT_MAX_ENTRIES,
        }
    }
}

#[derive(Args, Debug)]
pub struct BackupArgs {
    /// Directory to write `.tar.gz` archives to (defaults to `<data_dir>/backups`).
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// Maximum number of backup archives to keep for this workspace (`0` disables pruning).
    #[arg(long, default_value_t = 7)]
    pub keep: usize,
}

#[derive(Args, Debug)]
pub struct RestoreArgs {
    /// Path to the `.tar.gz` backup archive to restore.
    pub archive: PathBuf,
    /// Overwrite existing `markdown/` and `blobs/` files in the target workspace.
    #[arg(long)]
    pub force: bool,
}

fn normal_segments(rel: &Path) -> Option<Vec<String>> {
    let mut out = Vec::new();
    for comp in rel.components() {
        match comp {
            Component::Normal(seg) => out.push(seg.to_str()?.to_owned()),
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => return None,
        }
    }
    Some(out)
}

fn is_windows_reserved_name(segment: &str) -> bool {
    let trimmed = segment.trim_end_matches([' ', '.']);
    let stem = trimmed.split('.').next().unwrap_or(trimmed);
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

fn is_excluded_name(rel: &Path) -> bool {
    let Some(segments) = normal_segments(rel) else {
        return true;
    };
    let lower_segs: Vec<String> = segments.iter().map(|s| s.to_ascii_lowercase()).collect();
    if lower_segs.first().map(String::as_str) == Some("oauth") {
        return true;
    }
    if lower_segs.len() >= 2 && lower_segs[0] == "blobs" && lower_segs[1] == "inbox" {
        return true;
    }
    let Some(file_name) = lower_segs.last().map(String::as_str) else {
        return false;
    };

    file_name.ends_with(".duckdb")
        || file_name.ends_with(".duckdb.wal")
        || file_name.ends_with(".duckdb.tmp")
        || file_name.contains(".duckdb.corrupt.")
        || file_name.ends_with(".md.tmp")
        || file_name.ends_with(".token")
        || file_name == "token"
        || file_name == "server.lock"
        || file_name == "server.lock.guard"
        || file_name == "server.log"
        || file_name == "watch-state.json"
        || file_name == "peer-state.json"
        || file_name == ".ds_store"
        || file_name == "thumbs.db"
        || file_name.ends_with(".secret")
        || file_name.ends_with(".secrets")
        || matches!(
            file_name,
            "secrets.json"
                | "secrets.toml"
                | "secrets.yaml"
                | "secrets.yml"
                | "client_secret.json"
                | "credentials.json"
                | ".env"
        )
        || file_name.starts_with(".env.")
}

fn format_archive_rel(rel: &Path) -> String {
    normal_segments(rel)
        .map(|s| s.join("/"))
        .unwrap_or_else(|| rel.to_string_lossy().replace('\\', "/"))
}

fn collect_dir_filtered(
    src_root: &Path,
    archive_prefix: &str,
    excluded: &mut Vec<String>,
) -> Result<Vec<(PathBuf, PathBuf)>> {
    if !src_root.exists() {
        return Ok(Vec::new());
    }
    let mut entries: Vec<(PathBuf, PathBuf)> = Vec::new();
    for entry in WalkDir::new(src_root).follow_links(false) {
        let entry = entry.with_context(|| format!("walk {}", src_root.display()))?;
        if entry.file_type().is_symlink() || !entry.file_type().is_file() {
            continue;
        }
        let rel = entry
            .path()
            .strip_prefix(src_root)
            .context("strip backup source prefix")?;
        let archive_rel = Path::new(archive_prefix).join(rel);
        if is_excluded_name(&archive_rel) {
            excluded.push(format_archive_rel(&archive_rel));
            continue;
        }
        entries.push((entry.path().to_path_buf(), archive_rel));
    }
    entries.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(entries)
}

fn unique_backup_path(out_dir: &Path, workspace: &str) -> PathBuf {
    let now = chrono::Utc::now();
    let stamp = format!(
        "{}-{:09}",
        now.format("%Y%m%dT%H%M%SZ"),
        now.timestamp_subsec_nanos()
    );
    let base = out_dir.join(format!("escurel-{workspace}-{stamp}.tar.gz"));
    if !base.exists() {
        return base;
    }
    for seq in 1..10_000 {
        let cand = out_dir.join(format!("escurel-{workspace}-{stamp}-{seq:04}.tar.gz"));
        if !cand.exists() {
            return cand;
        }
    }
    base
}

/// Whether `name` is an archive [`unique_backup_path`] writes for exactly this
/// workspace: `escurel-<workspace>-YYYYMMDDTHHMMSSZ-NNNNNNNNN[-NNNN].tar.gz`. Workspace
/// names may contain `-` and digits, so a bare prefix also matches `<workspace>-team`.
fn is_workspace_archive(name: &str, workspace: &str) -> bool {
    let Some(stamp) = name
        .strip_prefix("escurel-")
        .and_then(|n| n.strip_prefix(workspace))
        .and_then(|n| n.strip_prefix('-'))
        .and_then(|n| n.strip_suffix(".tar.gz"))
    else {
        return false;
    };
    let shape: String = stamp
        .chars()
        .map(|c| if c.is_ascii_digit() { '0' } else { c })
        .collect();
    shape == "00000000T000000Z-000000000" || shape == "00000000T000000Z-000000000-0000"
}

/// Remove the oldest archives of `workspace` beyond `keep`, never `just_written`.
fn prune_old_backups(
    out_dir: &Path,
    workspace: &str,
    keep: usize,
    just_written: &Path,
) -> Result<Vec<String>> {
    if keep == 0 {
        return Ok(Vec::new());
    }
    let mut matching: Vec<PathBuf> = Vec::new();
    for entry in
        std::fs::read_dir(out_dir).with_context(|| format!("read {}", out_dir.display()))?
    {
        let entry = entry?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if path.file_name() != just_written.file_name() && is_workspace_archive(name, workspace) {
            matching.push(path);
        }
    }
    matching.sort();
    let mut pruned = Vec::new();
    // The archive just written takes one of the `keep` slots.
    let keep_older = keep - 1;
    if matching.len() > keep_older {
        let drop_count = matching.len() - keep_older;
        for old in matching.into_iter().take(drop_count) {
            std::fs::remove_file(&old)
                .with_context(|| format!("prune old backup {}", old.display()))?;
            pruned.push(old.display().to_string());
        }
    }
    Ok(pruned)
}

fn is_crosses_devices(err: &anyhow::Error) -> bool {
    err.chain().any(|cause| {
        cause
            .downcast_ref::<std::io::Error>()
            .is_some_and(|io| io.kind() == std::io::ErrorKind::CrossesDevices)
    })
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst).with_context(|| format!("create {}", dst.display()))?;
    for entry in WalkDir::new(src).follow_links(false) {
        let entry = entry?;
        let rel = entry.path().strip_prefix(src)?;
        if rel.as_os_str().is_empty() {
            continue;
        }
        let target = dst.join(rel);
        if entry.file_type().is_dir() {
            std::fs::create_dir_all(&target)
                .with_context(|| format!("create {}", target.display()))?;
        } else {
            if let Some(parent) = target.parent() {
                std::fs::create_dir_all(parent)
                    .with_context(|| format!("create {}", parent.display()))?;
            }
            std::fs::copy(entry.path(), &target).with_context(|| {
                format!("copy {} -> {}", entry.path().display(), target.display())
            })?;
        }
    }
    Ok(())
}

/// Where the canonical `markdown/` + `blobs/` of `workspace` live: its synced
/// local folder (`true`), or the internal tenant root inside `data_dir` (`false`).
pub(crate) fn resolve_content_root(
    cfg: Option<&escurel_local::LocalConfig>,
    data_dir: &Path,
    workspace: &str,
) -> (PathBuf, bool) {
    if let Some(ws) = cfg.and_then(|c| c.workspaces.get(workspace))
        && let Some(sync) = ws.sync.as_ref()
        && sync
            .kind
            .as_deref()
            .is_none_or(|k| k.trim().eq_ignore_ascii_case("local_folder"))
        && let Some(raw_path) = sync
            .path
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
    {
        return (
            escurel_local::expand_tilde(raw_path, &escurel_local::ProcessEnv),
            true,
        );
    }
    (
        WorkspaceLayout::new(data_dir, workspace).tenant_root(),
        false,
    )
}

pub(crate) fn create_backup_archive_at(
    config_path: &Path,
    cfg: &escurel_local::LocalConfig,
    data_dir: &Path,
    workspace: &str,
    archive_path: &Path,
) -> Result<Value> {
    if let Some(parent) = archive_path.parent() {
        create_dir_0700(parent)?;
    }
    let (file, tmp_path) = create_randomized_temp_file(archive_path, true).with_context(|| {
        format!(
            "create temp backup in {}",
            archive_path.parent().unwrap_or(data_dir).display()
        )
    })?;

    let (content_root, _is_sync_dir) = resolve_content_root(Some(cfg), data_dir, workspace);
    let markdown_dir = content_root.join("markdown");
    let blobs_dir = content_root.join("blobs");

    let mut excluded = Vec::new();
    let md_entries = collect_dir_filtered(&markdown_dir, "markdown", &mut excluded)?;
    let blob_entries = collect_dir_filtered(&blobs_dir, "blobs", &mut excluded)?;
    excluded.sort();

    let has_config = config_path.exists();
    let canonical_files = md_entries.len() + blob_entries.len();
    let files_included = canonical_files + usize::from(has_config);
    let manifest_bytes = serde_json::to_vec_pretty(&json!({
        "version": 1,
        "scope": "canonical_corpus",
        "workspace": workspace,
        "created_at": chrono::Utc::now().to_rfc3339(),
        "canonical_files": canonical_files,
        "files_included": files_included,
        "excluded_count": excluded.len(),
        "excluded": excluded,
    }))?;

    let write_res = (|| -> Result<()> {
        let encoder = GzEncoder::new(file, Compression::default());
        let mut builder = Builder::new(encoder);

        // Write `manifest.json` as the first archive entry for metadata & workspace verification.
        let mut manifest_hdr = tar::Header::new_gnu();
        manifest_hdr.set_size(manifest_bytes.len() as u64);
        manifest_hdr.set_mode(0o644);
        manifest_hdr.set_cksum();
        builder
            .append_data(
                &mut manifest_hdr,
                "manifest.json",
                manifest_bytes.as_slice(),
            )
            .context("archive manifest.json")?;

        if has_config {
            builder
                .append_path_with_name(config_path, "config.toml")
                .with_context(|| format!("archive {}", config_path.display()))?;
        }
        for (full, archive_rel) in md_entries.into_iter().chain(blob_entries) {
            builder
                .append_path_with_name(&full, &archive_rel)
                .with_context(|| format!("archive {}", full.display()))?;
        }

        let encoder = builder.into_inner().context("finalize tar archive")?;
        let file = encoder.finish().context("finalize gzip stream")?;
        file.sync_all().context("sync backup archive")?;
        Ok(())
    })();
    if let Err(err) = write_res {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err);
    }
    if let Err(err) = atomic_replace_file(&tmp_path, archive_path) {
        let _ = std::fs::remove_file(&tmp_path);
        return Err(err).with_context(|| format!("save backup {}", archive_path.display()));
    }

    let bytes = std::fs::metadata(archive_path)?.len();
    Ok(json!({
        "status": "backed_up",
        "scope": "canonical_corpus",
        "workspace": workspace,
        "archive": archive_path.display().to_string(),
        "canonical_files": canonical_files,
        "files_included": files_included,
        "excluded_count": excluded.len(),
        "excluded": excluded,
        "bytes": bytes,
    }))
}

pub fn cmd_backup(
    args: BackupArgs,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
) -> Result<Value> {
    let config_path = resolve_config_path(cli_config)?;
    let cfg = load_config(&config_path)?;
    let data_dir = resolve_data_dir(Some(&cfg))?;

    let workspace = match cli_workspace {
        Some(ws) => ws.to_owned(),
        None => cfg
            .server
            .default_workspace
            .clone()
            .or_else(|| cfg.workspaces.keys().next().cloned())
            .context("no workspace specified and no default_workspace in config.toml")?,
    };
    validate_workspace_name(&workspace)?;
    if !cfg.workspaces.is_empty() && !cfg.workspaces.contains_key(&workspace) {
        bail!("workspace `{workspace}` is not declared in config.toml");
    }

    let out_dir = args.out.unwrap_or_else(|| backups_dir(&data_dir));
    create_dir_0700(&out_dir)?;

    let archive_path = unique_backup_path(&out_dir, &workspace);
    let mut result =
        create_backup_archive_at(&config_path, &cfg, &data_dir, &workspace, &archive_path)?;
    let pruned = prune_old_backups(&out_dir, &workspace, args.keep, &archive_path)?;
    result["kept"] = json!(args.keep);
    result["pruned"] = json!(pruned);
    Ok(result)
}

fn validate_archive_rel_path(raw_bytes: &[u8], parsed: &Path) -> Result<PathBuf> {
    let raw_str =
        std::str::from_utf8(raw_bytes).context("archive entry path is not valid UTF-8")?;
    if raw_str.is_empty() || raw_str.contains('\0') {
        bail!("unsafe archive entry path `{raw_str}`");
    }
    if raw_str.starts_with('/') || raw_str.starts_with('\\') || raw_str.contains('\\') {
        bail!("unsafe absolute or backslash archive entry path `{raw_str}`");
    }
    if parsed.is_absolute() {
        bail!("unsafe absolute archive entry path `{}`", parsed.display());
    }
    let mut clean = PathBuf::new();
    let mut segments: Vec<String> = Vec::new();
    for comp in parsed.components() {
        match comp {
            Component::Normal(seg) => {
                let Some(s) = seg.to_str() else {
                    bail!("archive entry segment is not valid UTF-8 in `{raw_str}`");
                };
                if s == ".." {
                    bail!("unsafe path traversal in archive entry `{raw_str}`");
                }
                if s.contains(':') {
                    bail!("unsafe NTFS ADS / colon segment `{s}` in archive entry `{raw_str}`");
                }
                if is_windows_reserved_name(s) {
                    bail!("unsafe Windows reserved device name `{s}` in archive entry `{raw_str}`");
                }
                clean.push(s);
                segments.push(s.to_owned());
            }
            Component::CurDir => {}
            Component::ParentDir => {
                bail!("unsafe path traversal (`..`) in archive entry `{raw_str}`");
            }
            Component::RootDir | Component::Prefix(_) => {
                bail!("unsafe absolute path in archive entry `{raw_str}`");
            }
        }
    }
    if segments.is_empty() {
        return Ok(clean);
    }
    let allowed = segments == ["manifest.json"]
        || segments == ["config.toml"]
        || segments[0] == "markdown"
        || segments[0] == "blobs";
    if !allowed || is_excluded_name(&clean) {
        bail!(
            "disallowed archive entry `{raw_str}` (only canonical manifest.json, config.toml, markdown/, and blobs/ may be restored)"
        );
    }
    Ok(clean)
}

fn dir_has_entries(path: &Path) -> bool {
    std::fs::read_dir(path)
        .map(|mut rd| rd.next().is_some())
        .unwrap_or(false)
}

fn count_files_recursive(path: &Path) -> Result<usize> {
    if !path.exists() {
        return Ok(0);
    }
    let mut count = 0usize;
    for entry in WalkDir::new(path).follow_links(false) {
        let entry = entry?;
        if entry.file_type().is_file() {
            count += 1;
        }
    }
    Ok(count)
}

fn swap_dir_pair<F>(
    staged_md: Option<&Path>,
    staged_blobs: Option<&Path>,
    live_md: &Path,
    live_blobs: &Path,
    before_blobs_hook: F,
) -> Result<usize>
where
    F: FnOnce() -> Result<()>,
{
    let parent = live_md
        .parent()
        .context("live markdown directory has no parent")?;
    let suffix = format!("restore-prev-{}-{}", std::process::id(), random_hex(4));
    let prev_md = parent.join(format!("markdown.{suffix}"));
    let prev_blobs = parent.join(format!("blobs.{suffix}"));

    let mut moved_prev_md = false;
    let mut moved_prev_blobs = false;
    let mut moved_live_md = false;
    let mut moved_live_blobs = false;

    let rollback = |moved_live_md: bool,
                    moved_live_blobs: bool,
                    moved_prev_md: bool,
                    moved_prev_blobs: bool| {
        if moved_live_blobs {
            if let Some(sb) = staged_blobs {
                let _ = std::fs::rename(live_blobs, sb);
            }
            if live_blobs.exists() {
                let _ = std::fs::remove_dir_all(live_blobs);
            }
        }
        if moved_live_md {
            if let Some(sm) = staged_md {
                let _ = std::fs::rename(live_md, sm);
            }
            if live_md.exists() {
                let _ = std::fs::remove_dir_all(live_md);
            }
        }
        if moved_prev_md && prev_md.exists() && !live_md.exists() {
            let _ = std::fs::rename(&prev_md, live_md);
        }
        if moved_prev_blobs && prev_blobs.exists() && !live_blobs.exists() {
            let _ = std::fs::rename(&prev_blobs, live_blobs);
        }
    };

    let swap_res = (|| -> Result<usize> {
        if live_md.exists() {
            std::fs::rename(live_md, &prev_md)
                .with_context(|| format!("backup existing {}", live_md.display()))?;
            moved_prev_md = true;
        }
        if live_blobs.exists() {
            std::fs::rename(live_blobs, &prev_blobs)
                .with_context(|| format!("backup existing {}", live_blobs.display()))?;
            moved_prev_blobs = true;
        }

        let mut restored_files = 0usize;
        if let Some(sm) = staged_md
            && sm.exists()
        {
            std::fs::rename(sm, live_md)
                .with_context(|| format!("swap staged markdown into {}", live_md.display()))?;
            moved_live_md = true;
            restored_files += count_files_recursive(live_md)?;
        }

        before_blobs_hook()?;

        if let Some(sb) = staged_blobs
            && sb.exists()
        {
            std::fs::rename(sb, live_blobs)
                .with_context(|| format!("swap staged blobs into {}", live_blobs.display()))?;
            moved_live_blobs = true;
            restored_files += count_files_recursive(live_blobs)?;
        }

        Ok(restored_files)
    })();

    match swap_res {
        Ok(n) => {
            if moved_prev_md && prev_md.exists() {
                let _ = std::fs::remove_dir_all(&prev_md);
            }
            if moved_prev_blobs && prev_blobs.exists() {
                let _ = std::fs::remove_dir_all(&prev_blobs);
            }
            Ok(n)
        }
        Err(err) => {
            rollback(
                moved_live_md,
                moved_live_blobs,
                moved_prev_md,
                moved_prev_blobs,
            );
            Err(err)
        }
    }
}

enum DbHealthProbe {
    Healthy,
    CorruptOrStale { warnings: Vec<String> },
}

fn has_duckdb_magic(db_path: &Path) -> bool {
    let Ok(mut f) = File::open(db_path) else {
        return false;
    };
    let mut header = [0u8; 16];
    let Ok(n) = f.read(&mut header) else {
        return false;
    };
    n >= 12 && &header[8..12] == b"DUCK"
}

fn probe_existing_duckdb(db_path: &Path) -> DbHealthProbe {
    if !has_duckdb_magic(db_path) {
        return DbHealthProbe::CorruptOrStale {
            warnings: Vec::new(),
        };
    }
    let Ok(server_bin) = find_server_binary(None) else {
        return DbHealthProbe::Healthy;
    };
    let mut cmd = Command::new(server_bin);
    cmd.arg("inspect-db").arg(db_path);
    crate::local::configure_no_window(&mut cmd);
    let Ok(out) = cmd.output() else {
        return DbHealthProbe::Healthy;
    };
    if out.status.success() {
        return DbHealthProbe::Healthy;
    }
    let mut warnings = Vec::new();
    if let Ok(val) = serde_json::from_slice::<Value>(&out.stdout) {
        let mut non_empty = Vec::new();
        for table in ["drafts", "chat_messages", "external_credentials"] {
            let count = val[table].as_u64().unwrap_or(0);
            if count > 0 {
                non_empty.push(format!("{table}={count}"));
            }
        }
        if !non_empty.is_empty() {
            let msg = format!(
                "dropped {} which held non-empty non-canonical table(s): {} (scope is canonical_corpus only)",
                db_path.display(),
                non_empty.join(", ")
            );
            eprintln!("escurel restore: warning: {msg}");
            warnings.push(msg);
        }
    }
    DbHealthProbe::CorruptOrStale { warnings }
}

fn restore_with_limits(
    args: RestoreArgs,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
    limits: RestoreLimits,
) -> Result<Value> {
    restore_with_limits_and_data_dir(args, cli_workspace, cli_config, None, limits)
}

fn restore_with_limits_and_data_dir(
    args: RestoreArgs,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
    data_dir_override: Option<&Path>,
    limits: RestoreLimits,
) -> Result<Value> {
    restore_impl(
        args,
        cli_workspace,
        cli_config,
        data_dir_override,
        limits,
        true,
        false,
    )
}

/// Restore canonical files from `archive` while the caller ALREADY holds an
/// exclusive maintenance lock (used by `escurel sync recover --rollback`).
pub(crate) fn restore_archive_without_lock(
    archive: &Path,
    cli_workspace: &str,
    cli_config: Option<&Path>,
    data_dir: &Path,
) -> Result<Value> {
    restore_impl(
        RestoreArgs {
            archive: archive.to_path_buf(),
            force: true,
        },
        Some(cli_workspace),
        cli_config,
        Some(data_dir),
        RestoreLimits::default(),
        false,
        true,
    )
}

fn restore_impl(
    args: RestoreArgs,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
    data_dir_override: Option<&Path>,
    limits: RestoreLimits,
    acquire_lock: bool,
    allow_empty_canonical: bool,
) -> Result<Value> {
    if !args.archive.is_file() {
        bail!("backup archive does not exist: {}", args.archive.display());
    }

    let config_path = resolve_config_path(cli_config)?;
    let cfg = config_path
        .exists()
        .then(|| load_config(&config_path))
        .transpose()?;
    let data_dir = match data_dir_override {
        Some(p) => p.to_path_buf(),
        None => resolve_data_dir(cfg.as_ref())?,
    };

    let workspace = match cli_workspace {
        Some(ws) => ws.to_owned(),
        None => cfg
            .as_ref()
            .and_then(|c| c.server.default_workspace.clone())
            .or_else(|| {
                cfg.as_ref()
                    .and_then(|c| c.workspaces.keys().next().cloned())
            })
            .unwrap_or_else(|| "personal".to_owned()),
    };
    validate_workspace_name(&workspace)?;

    create_dir_0700(&data_dir)?;
    let _lock = if acquire_lock {
        Some(
            LocalInstanceLock::acquire_maintenance(
                &data_dir,
                "restore",
                std::slice::from_ref(&workspace),
            )
            .map_err(|e| anyhow::anyhow!("{e}"))?,
        )
    } else {
        None
    };

    let layout = WorkspaceLayout::new(&data_dir, &workspace);
    let ws_dir = layout.ws_dir();

    // Pass 1 ALWAYS stages strictly inside OS app data so rejected archives
    // never leak hidden temp directories into `~/Escurel` or a cloud-synced folder.
    let staging = tempfile::Builder::new()
        .prefix(".restore-staging-")
        .tempdir_in(&data_dir)
        .context("create restore staging directory")?;

    // Pass 1: validate EVERY archive entry and stream safely into staging with DoS caps.
    let mut entry_count = 0usize;
    let mut total_bytes = 0u64;
    let mut canonical_files = 0usize;
    let mut archive_workspace: Option<String> = None;
    let mut warnings: Vec<String> = Vec::new();
    {
        let file = File::open(&args.archive)
            .with_context(|| format!("open {}", args.archive.display()))?;
        let dec = GzDecoder::new(file);
        let mut tar = Archive::new(dec);
        for entry_res in tar.entries().context("read tar archive entries")? {
            entry_count += 1;
            if entry_count > limits.max_entries {
                bail!(
                    "backup archive exceeds maximum entry count ({})",
                    limits.max_entries
                );
            }
            let mut entry = entry_res.context("decode tar entry")?;
            let entry_type = entry.header().entry_type();
            if entry_type != EntryType::Regular && entry_type != EntryType::Directory {
                bail!("unsafe non-regular archive entry type: {entry_type:?}");
            }
            let raw_bytes = entry.path_bytes().into_owned();
            let parsed = entry
                .path()
                .context("parse archive entry path")?
                .into_owned();
            let clean = validate_archive_rel_path(&raw_bytes, &parsed)?;
            if clean.as_os_str().is_empty() {
                continue;
            }
            let staged_target = staging.path().join(&clean);
            if entry_type == EntryType::Directory {
                create_dir_0700(&staged_target)?;
            } else {
                let declared_size = entry.header().size().context("read tar entry size")?;
                if declared_size > limits.max_file_bytes {
                    bail!(
                        "archive entry `{}` ({declared_size} bytes) exceeds per-file cap ({} bytes)",
                        clean.display(),
                        limits.max_file_bytes
                    );
                }
                if total_bytes.saturating_add(declared_size) > limits.max_total_bytes {
                    bail!(
                        "archive exceeds cumulative restore byte cap ({} bytes)",
                        limits.max_total_bytes
                    );
                }
                if let Some(parent) = staged_target.parent() {
                    create_dir_0700(parent)?;
                }
                let remaining = limits
                    .max_file_bytes
                    .min(limits.max_total_bytes.saturating_sub(total_bytes));
                let mut out_file = OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(&staged_target)
                    .with_context(|| format!("create staged file {}", clean.display()))?;
                let mut limited = (&mut entry).take(remaining.saturating_add(1));
                let copied = std::io::copy(&mut limited, &mut out_file)
                    .with_context(|| format!("stream {}", clean.display()))?;
                if copied > remaining {
                    bail!(
                        "archive entry `{}` exceeded restore byte cap ({} bytes)",
                        clean.display(),
                        remaining
                    );
                }
                total_bytes += copied;
                if let Some(segs) = normal_segments(&clean) {
                    if segs == ["manifest.json"] {
                        let manifest_raw = std::fs::read_to_string(&staged_target)
                            .context("read staged manifest.json")?;
                        let manifest: Value = serde_json::from_str(&manifest_raw)
                            .context("parse archive manifest.json")?;
                        if let Some(src_ws) = manifest["workspace"].as_str() {
                            archive_workspace = Some(src_ws.to_owned());
                            if src_ws != workspace {
                                if !args.force {
                                    bail!(
                                        "backup archive belongs to workspace `{src_ws}`, not target workspace `{workspace}` (pass `--force` to override)"
                                    );
                                }
                                warnings.push(format!(
                                    "restoring archive created for workspace `{src_ws}` into `{workspace}` via --force"
                                ));
                            }
                        }
                    } else if matches!(segs.first().map(String::as_str), Some("markdown" | "blobs"))
                    {
                        canonical_files += 1;
                    }
                }
            }
        }
    }

    if canonical_files == 0 && !allow_empty_canonical {
        bail!(
            "backup archive contains 0 canonical files under markdown/ or blobs/; refusing restore"
        );
    }

    // Pass 2: if local `config.toml` was missing (fresh-machine restore), consult the
    // staged `config.toml` so `local_folder` workspaces restore directly into their
    // canonical `sync.path` (e.g. `~/Escurel/<ws>/`) rather than `tenants/<ws>/`.
    let staged_cfg = staging.path().join("config.toml");
    let staged_cfg_parsed = if cfg.is_none() && staged_cfg.is_file() {
        Some(load_config(&staged_cfg)?)
    } else {
        None
    };
    let effective_cfg = cfg.as_ref().or(staged_cfg_parsed.as_ref());
    let (content_root, is_sync_dir) = resolve_content_root(effective_cfg, &data_dir, &workspace);
    let markdown_dir = content_root.join("markdown");
    let blobs_dir = content_root.join("blobs");

    if !args.force && (dir_has_entries(&markdown_dir) || dir_has_entries(&blobs_dir)) {
        bail!(
            "workspace `{workspace}` already has canonical files at {}; pass `--force` to overwrite",
            content_root.display()
        );
    }

    if is_sync_dir {
        std::fs::create_dir_all(&content_root)
            .with_context(|| format!("create {}", content_root.display()))?;
    } else {
        create_dir_0700(&content_root)?;
    }

    let staged_md = staging.path().join("markdown");
    let staged_blobs = staging.path().join("blobs");
    let staged_md_opt = staged_md.exists().then_some(staged_md.as_path());
    let staged_blobs_opt = staged_blobs.exists().then_some(staged_blobs.as_path());
    let restored_files = match swap_dir_pair(
        staged_md_opt,
        staged_blobs_opt,
        &markdown_dir,
        &blobs_dir,
        || Ok(()),
    ) {
        Ok(n) => n,
        Err(err) if is_crosses_devices(&err) => {
            // `data_dir` and `content_root` live on different mounts: copy staged
            // trees to a sibling temp dir on `content_root`'s volume (now ensured
            // to exist) and swap atomically with rollback.
            let target_parent = content_root.parent().unwrap_or(&content_root);
            let same_vol = tempfile::Builder::new()
                .prefix(".restore-swap-")
                .tempdir_in(target_parent)
                .context("create same-volume restore staging directory")?;
            let sv_md = same_vol.path().join("markdown");
            let sv_blobs = same_vol.path().join("blobs");
            if let Some(src) = staged_md_opt {
                copy_dir_recursive(src, &sv_md)?;
            }
            if let Some(src) = staged_blobs_opt {
                copy_dir_recursive(src, &sv_blobs)?;
            }
            swap_dir_pair(
                staged_md_opt.map(|_| sv_md.as_path()),
                staged_blobs_opt.map(|_| sv_blobs.as_path()),
                &markdown_dir,
                &blobs_dir,
                || Ok(()),
            )?
        }
        Err(err) => return Err(err),
    };

    let mut restored_config = false;
    if staged_cfg.exists() && !config_path.exists() {
        if let Some(parent) = config_path.parent() {
            create_dir_0700(parent)?;
        }
        let mut restored_cfg = load_config(&staged_cfg)?;
        let local_data_dir = data_dir.display().to_string();
        if restored_cfg.server.data_dir.as_deref() != Some(local_data_dir.as_str()) {
            let old = restored_cfg
                .server
                .data_dir
                .as_deref()
                .unwrap_or("<unset>")
                .to_owned();
            restored_cfg.server.data_dir = Some(local_data_dir.clone());
            warnings.push(format!(
                "rewrote restored [server] data_dir from `{old}` to `{local_data_dir}` for this machine"
            ));
        }
        for (ws_name, ws_sec) in &restored_cfg.workspaces {
            if let Some(raw_sync) = ws_sec.sync.as_ref().and_then(|s| s.path.as_deref()) {
                let expanded = crate::local::expand_tilde_path(raw_sync);
                if expanded != content_root && !expanded.exists() {
                    warnings.push(format!(
                        "restored workspace `{ws_name}` references missing sync.path `{}`",
                        expanded.display()
                    ));
                }
            }
        }
        let body = restored_cfg
            .to_toml_pretty()
            .context("serialize restored config.toml")?;
        write_file_atomic(&config_path, body.as_bytes())
            .with_context(|| format!("restore {}", config_path.display()))?;
        restored_config = true;
    }

    let db_path = layout.db_path();
    let mut preserved_db = false;
    let mut dropped_stale_db = false;
    if db_path.exists() {
        match probe_existing_duckdb(&db_path) {
            DbHealthProbe::Healthy => {
                // Keep healthy `escurel.duckdb` (+ `.wal`) so non-derived canonical
                // tables (`drafts`, `external_credentials`, `chat_messages`, `branches`)
                // survive restore; next boot runs scoped `indexer.rebuild()`.
                let marker = ws_dir.join(REBUILD_CORPUS_MARKER);
                write_file_atomic(&marker, b"restore\n")
                    .with_context(|| format!("write {}", marker.display()))?;
                preserved_db = true;
            }
            DbHealthProbe::CorruptOrStale {
                warnings: mut db_warnings,
            } => {
                warnings.append(&mut db_warnings);
                for derived in ["escurel.duckdb", "escurel.duckdb.wal"] {
                    let p = ws_dir.join(derived);
                    if p.exists() {
                        std::fs::remove_file(&p)
                            .with_context(|| format!("remove stale derived {}", p.display()))?;
                        if derived == "escurel.duckdb" {
                            dropped_stale_db = true;
                        }
                    }
                }
            }
        }
    }
    let watch_state = ws_dir.join("watch-state.json");
    if watch_state.exists() {
        std::fs::remove_file(&watch_state)
            .with_context(|| format!("remove stale derived {}", watch_state.display()))?;
    }

    Ok(json!({
        "status": "restored",
        "scope": "canonical_corpus",
        "workspace": workspace,
        "archive_workspace": archive_workspace,
        "archive": args.archive.display().to_string(),
        "workspace_dir": content_root.display().to_string(),
        "restored_files": restored_files,
        "restored_config": restored_config,
        "preserved_db": preserved_db,
        "rebuild_corpus_marker": preserved_db,
        "dropped_stale_db": dropped_stale_db,
        "warnings": warnings,
        "next_steps": [
            "Run `escurel up` to rebuild the local DuckDB index from the restored markdown/ and blobs/",
            "Run `escurel doctor` to verify workspace readiness and index health"
        ],
    }))
}

pub fn cmd_restore(
    args: RestoreArgs,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
) -> Result<Value> {
    restore_with_limits(args, cli_workspace, cli_config, RestoreLimits::default())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn toml_path(p: &Path) -> String {
        toml::Value::String(p.display().to_string()).to_string()
    }

    #[test]
    fn is_excluded_name_preserves_secrets_management_md_and_excludes_exact_secrets() {
        assert!(!is_excluded_name(Path::new(
            "markdown/notes/secrets-management.md"
        )));
        assert!(!is_excluded_name(Path::new("markdown/my-secret-plan.md")));
        assert!(is_excluded_name(Path::new("oauth/personal.json")));
        assert!(is_excluded_name(Path::new("blobs/inbox/pending.bin")));
        assert!(is_excluded_name(Path::new("markdown/credentials.json")));
        assert!(is_excluded_name(Path::new("markdown/app.secret")));
        assert!(is_excluded_name(Path::new("markdown/.env")));
        assert!(is_excluded_name(Path::new("escurel.duckdb")));
        assert!(is_excluded_name(Path::new("server.lock")));
        assert!(is_excluded_name(Path::new("server.lock.guard")));
    }

    #[test]
    fn validate_archive_rel_path_rejects_ads_and_windows_reserved_names() {
        assert_eq!(
            validate_archive_rel_path(
                b"markdown/notes/secrets-management.md",
                Path::new("markdown/notes/secrets-management.md")
            )
            .unwrap(),
            PathBuf::from("markdown/notes/secrets-management.md")
        );

        for bad in [
            "markdown/note.md:Zone.Identifier",
            "markdown/CON.md",
            "markdown/prn",
            "markdown/aux.txt",
            "markdown/NUL.md",
            "markdown/COM1.txt",
            "markdown/lpt9.md",
            "markdown/../../evil.md",
            "markdown\\evil.md",
            "/etc/passwd",
        ] {
            let err = validate_archive_rel_path(bad.as_bytes(), Path::new(bad)).unwrap_err();
            assert!(
                !err.to_string().is_empty(),
                "expected rejection for `{bad}`"
            );
        }
    }

    #[test]
    fn backup_reports_scope_and_excluded_and_archives_secrets_management_md() {
        let dir = tempfile::TempDir::new().unwrap();
        let data_dir = dir.path().join("data");
        let cfg_path = dir.path().join("config.toml");
        std::fs::write(
            &cfg_path,
            format!(
                "[server]\nmode = \"local\"\ndata_dir = {}\ndefault_workspace = \"personal\"\n\n[workspaces.personal]\npack = \"personal-kb\"\n",
                toml_path(&data_dir)
            ),
        )
        .unwrap();

        let tenant_root = data_dir.join("workspaces/personal/tenants/personal");
        let md_notes = tenant_root.join("markdown/notes");
        let inbox = tenant_root.join("blobs/inbox");
        std::fs::create_dir_all(&md_notes).unwrap();
        std::fs::create_dir_all(&inbox).unwrap();
        std::fs::write(md_notes.join("secrets-management.md"), "# Vault guide\n").unwrap();
        std::fs::write(md_notes.join("credentials.json"), "{\"api_key\":\"x\"}\n").unwrap();
        std::fs::write(inbox.join("pending.bin"), b"inbox").unwrap();

        let out = cmd_backup(
            BackupArgs { out: None, keep: 7 },
            Some("personal"),
            Some(&cfg_path),
        )
        .unwrap();
        assert_eq!(out["scope"], "canonical_corpus");
        assert_eq!(out["excluded_count"], 2);
        let excluded: Vec<&str> = out["excluded"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        assert!(excluded.contains(&"markdown/notes/credentials.json"));
        assert!(excluded.contains(&"blobs/inbox/pending.bin"));

        let f = File::open(out["archive"].as_str().unwrap()).unwrap();
        let mut tar = Archive::new(GzDecoder::new(f));
        let names: Vec<String> = tar
            .entries()
            .unwrap()
            .map(|e| e.unwrap().path().unwrap().to_string_lossy().into_owned())
            .collect();
        assert!(names.contains(&"markdown/notes/secrets-management.md".to_owned()));
        assert!(!names.contains(&"markdown/notes/credentials.json".to_owned()));
    }

    #[test]
    fn restore_refuses_empty_archive_even_with_force() {
        let dir = tempfile::TempDir::new().unwrap();
        let data_dir = dir.path().join("data");
        let cfg_path = dir.path().join("config.toml");
        std::fs::write(
            &cfg_path,
            format!(
                "[server]\nmode = \"local\"\ndata_dir = {}\ndefault_workspace = \"personal\"\n\n[workspaces.personal]\npack = \"personal-kb\"\n",
                toml_path(&data_dir)
            ),
        )
        .unwrap();

        let live_md = data_dir.join("workspaces/personal/tenants/personal/markdown");
        std::fs::create_dir_all(&live_md).unwrap();
        std::fs::write(live_md.join("keep.md"), "# Must survive\n").unwrap();

        let empty_archive = dir.path().join("empty.tar.gz");
        {
            let f = File::create(&empty_archive).unwrap();
            let enc = GzEncoder::new(f, Compression::default());
            let builder = Builder::new(enc);
            builder.into_inner().unwrap().finish().unwrap();
        }

        let err = cmd_restore(
            RestoreArgs {
                archive: empty_archive,
                force: true,
            },
            Some("personal"),
            Some(&cfg_path),
        )
        .unwrap_err();
        assert!(
            err.to_string().contains("0 canonical") || err.to_string().contains("empty"),
            "unexpected error: {err}"
        );
        assert_eq!(
            std::fs::read_to_string(live_md.join("keep.md")).unwrap(),
            "# Must survive\n"
        );
    }

    #[test]
    fn restore_rejects_tar_bomb_before_touching_live_dir() {
        let dir = tempfile::TempDir::new().unwrap();
        let data_dir = dir.path().join("data");
        let cfg_path = dir.path().join("config.toml");
        std::fs::write(
            &cfg_path,
            format!(
                "[server]\nmode = \"local\"\ndata_dir = {}\ndefault_workspace = \"personal\"\n\n[workspaces.personal]\npack = \"personal-kb\"\n",
                toml_path(&data_dir)
            ),
        )
        .unwrap();

        let live_md = data_dir.join("workspaces/personal/tenants/personal/markdown");
        std::fs::create_dir_all(&live_md).unwrap();
        std::fs::write(live_md.join("keep.md"), "# Live intact\n").unwrap();

        let bomb_archive = dir.path().join("bomb.tar.gz");
        {
            let f = File::create(&bomb_archive).unwrap();
            let enc = GzEncoder::new(f, Compression::default());
            let mut builder = Builder::new(enc);
            let big = vec![b'A'; 4096];
            let mut hdr = tar::Header::new_gnu();
            hdr.set_size(big.len() as u64);
            hdr.set_mode(0o644);
            hdr.set_cksum();
            builder
                .append_data(&mut hdr, "markdown/huge.md", big.as_slice())
                .unwrap();
            builder.into_inner().unwrap().finish().unwrap();
        }

        let err = restore_with_limits(
            RestoreArgs {
                archive: bomb_archive,
                force: true,
            },
            Some("personal"),
            Some(&cfg_path),
            RestoreLimits {
                max_file_bytes: 1024,
                max_total_bytes: 2048,
                max_entries: 100,
            },
        )
        .unwrap_err();
        assert!(err.to_string().contains("cap"), "unexpected error: {err}");
        assert_eq!(
            std::fs::read_to_string(live_md.join("keep.md")).unwrap(),
            "# Live intact\n"
        );
    }

    #[test]
    fn restore_swap_rollback_preserves_live_markdown_and_blobs_on_failure() {
        let dir = tempfile::TempDir::new().unwrap();
        let tenant = dir.path().join("tenant");
        let staged = dir.path().join("staged");
        let live_md = tenant.join("markdown");
        let live_blobs = tenant.join("blobs");
        let staged_md = staged.join("markdown");
        let staged_blobs = staged.join("blobs");
        std::fs::create_dir_all(&live_md).unwrap();
        std::fs::create_dir_all(&live_blobs).unwrap();
        std::fs::create_dir_all(&staged_md).unwrap();
        std::fs::create_dir_all(&staged_blobs).unwrap();

        std::fs::write(live_md.join("orig.md"), "original-md").unwrap();
        std::fs::write(live_blobs.join("orig.bin"), "original-blob").unwrap();
        std::fs::write(staged_md.join("new.md"), "new-md").unwrap();
        std::fs::write(staged_blobs.join("new.bin"), "new-blob").unwrap();

        let err = swap_dir_pair(
            Some(&staged_md),
            Some(&staged_blobs),
            &live_md,
            &live_blobs,
            || bail!("injected blobs swap failure"),
        )
        .unwrap_err();
        assert!(err.to_string().contains("injected blobs swap failure"));
        assert_eq!(
            std::fs::read_to_string(live_md.join("orig.md")).unwrap(),
            "original-md"
        );
        assert_eq!(
            std::fs::read_to_string(live_blobs.join("orig.bin")).unwrap(),
            "original-blob"
        );
        assert!(!live_md.join("new.md").exists());
    }

    #[test]
    fn restore_refuses_when_server_lock_is_held() {
        let dir = tempfile::TempDir::new().unwrap();
        let data_dir = dir.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        let cfg_path = dir.path().join("config.toml");
        std::fs::write(
            &cfg_path,
            format!(
                "[server]\nmode = \"local\"\ndata_dir = {}\ndefault_workspace = \"personal\"\n\n[workspaces.personal]\npack = \"personal-kb\"\n",
                toml_path(&data_dir)
            ),
        )
        .unwrap();

        let archive = dir.path().join("dummy.tar.gz");
        std::fs::write(&archive, b"dummy").unwrap();

        let _lock = LocalInstanceLock::acquire_maintenance(
            &data_dir,
            "other-restore",
            &["personal".to_owned()],
        )
        .unwrap();

        let err = cmd_restore(
            RestoreArgs {
                archive,
                force: true,
            },
            Some("personal"),
            Some(&cfg_path),
        )
        .unwrap_err();
        assert!(
            err.to_string().contains("holds") || err.to_string().contains("server.lock"),
            "unexpected error: {err}"
        );
    }

    #[test]
    fn restore_refuses_workspace_mismatch_without_force() {
        let dir = tempfile::TempDir::new().unwrap();
        let data_dir = dir.path().join("data");
        let cfg_path = dir.path().join("config.toml");
        std::fs::write(
            &cfg_path,
            format!(
                "[server]\nmode = \"local\"\ndata_dir = {}\ndefault_workspace = \"personal\"\n\n[workspaces.personal]\npack = \"personal-kb\"\n\n[workspaces.work]\npack = \"personal-kb\"\n",
                toml_path(&data_dir)
            ),
        )
        .unwrap();

        let md_dir = data_dir.join("workspaces/personal/tenants/personal/markdown");
        std::fs::create_dir_all(&md_dir).unwrap();
        std::fs::write(md_dir.join("note.md"), "# Note\n").unwrap();

        let backup_out = cmd_backup(
            BackupArgs { out: None, keep: 7 },
            Some("personal"),
            Some(&cfg_path),
        )
        .unwrap();
        let archive = PathBuf::from(backup_out["archive"].as_str().unwrap());

        let err = cmd_restore(
            RestoreArgs {
                archive,
                force: false,
            },
            Some("work"),
            Some(&cfg_path),
        )
        .unwrap_err();
        assert!(
            err.to_string().contains("personal") && err.to_string().contains("work"),
            "unexpected mismatch error: {err}"
        );
    }

    #[test]
    fn cross_machine_restore_rewrites_foreign_data_dir_and_warns_missing_sync_path() {
        let laptop_a = tempfile::TempDir::new().unwrap();
        let a_data = laptop_a.path().join("a-data");
        let a_sync = laptop_a.path().join("a-missing-sync");
        let a_cfg = laptop_a.path().join("a-config.toml");
        std::fs::create_dir_all(&a_data).unwrap();
        std::fs::create_dir_all(a_sync.join("markdown")).unwrap();
        std::fs::write(a_sync.join("markdown/note.md"), "# Hi\n").unwrap();
        std::fs::write(
            &a_cfg,
            format!(
                r#"[server]
mode = "local"
data_dir = {}
default_workspace = "personal"

[workspaces.personal]
pack = "personal-kb"

[workspaces.personal.sync]
kind = "local_folder"
path = {}
"#,
                toml_path(&a_data),
                toml_path(&a_sync)
            ),
        )
        .unwrap();

        let backup_out = cmd_backup(
            BackupArgs { out: None, keep: 7 },
            Some("personal"),
            Some(&a_cfg),
        )
        .unwrap();
        let archive = PathBuf::from(backup_out["archive"].as_str().unwrap());

        // Simulate missing Laptop A sync path & fresh Laptop B config/data_dir.
        std::fs::remove_dir_all(&a_sync).unwrap();
        let laptop_b = tempfile::TempDir::new().unwrap();
        let b_cfg = laptop_b.path().join("config.toml");
        let b_data = laptop_b.path().join("b-data");
        // SAFETY: avoid unsafe_code — pass ESCUREL_SERVER_DATA_DIR via helper or config;
        // cmd_restore uses resolve_data_dir(None) which honors env, so write a wrapper test calling restore_with_data_dir!
        let out = restore_with_limits_and_data_dir(
            RestoreArgs {
                archive,
                force: true,
            },
            Some("personal"),
            Some(&b_cfg),
            Some(&b_data),
            RestoreLimits::default(),
        )
        .unwrap();
        assert_eq!(out["restored_config"], true);
        let restored = load_config(&b_cfg).unwrap();
        assert_eq!(
            restored.server.data_dir.as_deref(),
            Some(b_data.to_str().unwrap()),
            "foreign data_dir from Laptop A must be rewritten to Laptop B's data_dir"
        );
        let warnings = out["warnings"].as_array().unwrap();
        assert!(
            warnings
                .iter()
                .any(|w| w.as_str().is_some_and(|s| s.contains("data_dir"))),
            "expected data_dir rewrite warning: {warnings:?}"
        );
    }
}
