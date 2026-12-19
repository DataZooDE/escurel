//! Local workspace backup and restore (`escurel backup`, `escurel restore`).
//!
//! Backups archive ONLY canonical inputs (`markdown/`, `blobs/`, and
//! `config.toml`) and explicitly exclude derived DuckDB caches, WAL files,
//! `server.lock`, OAuth tokens, and local bearer tokens.

use std::fs::{File, OpenOptions};
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};

use anyhow::{Context, Result, bail};
use clap::Args;
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use serde_json::{Value, json};
use tar::{Archive, Builder, EntryType};
use walkdir::WalkDir;

use crate::local::{
    LockState, create_dir_0700, inspect_lock, load_config, resolve_config_path, resolve_data_dir,
    validate_workspace_name,
};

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

fn is_excluded_name(rel: &Path) -> bool {
    let rel_str = rel.to_string_lossy();
    let lower = rel_str.to_ascii_lowercase();
    if lower.starts_with("oauth/") || lower.starts_with("blobs/inbox/") {
        return true;
    }
    let file_name = rel
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();

    file_name.ends_with(".duckdb")
        || file_name.ends_with(".duckdb.wal")
        || file_name.ends_with(".duckdb.tmp")
        || file_name.contains(".duckdb.corrupt.")
        || file_name.ends_with(".md.tmp")
        || file_name.ends_with(".token")
        || file_name == "token"
        || file_name == "server.lock"
        || file_name == "server.log"
        || file_name == "watch-state.json"
        || file_name == "peer-state.json"
        || file_name == ".ds_store"
        || file_name == "thumbs.db"
        || file_name.contains("secret")
}

fn append_dir_filtered<W: std::io::Write>(
    builder: &mut Builder<W>,
    src_root: &Path,
    archive_prefix: &str,
    files_included: &mut usize,
) -> Result<()> {
    if !src_root.exists() {
        return Ok(());
    }
    let mut paths: Vec<PathBuf> = Vec::new();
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
            continue;
        }
        paths.push(entry.path().to_path_buf());
    }
    paths.sort();

    for full in paths {
        let rel = full.strip_prefix(src_root)?;
        let archive_rel = Path::new(archive_prefix).join(rel);
        builder
            .append_path_with_name(&full, &archive_rel)
            .with_context(|| format!("archive {}", full.display()))?;
        *files_included += 1;
    }
    Ok(())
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

fn prune_old_backups(out_dir: &Path, workspace: &str, keep: usize) -> Result<Vec<String>> {
    if keep == 0 {
        return Ok(Vec::new());
    }
    let prefix = format!("escurel-{workspace}-");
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
        if name.starts_with(&prefix) && name.ends_with(".tar.gz") {
            matching.push(path);
        }
    }
    matching.sort();
    let mut pruned = Vec::new();
    if matching.len() > keep {
        let drop_count = matching.len() - keep;
        for old in matching.into_iter().take(drop_count) {
            std::fs::remove_file(&old)
                .with_context(|| format!("prune old backup {}", old.display()))?;
            pruned.push(old.display().to_string());
        }
    }
    Ok(pruned)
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

    let out_dir = args.out.unwrap_or_else(|| data_dir.join("backups"));
    create_dir_0700(&out_dir)?;

    let archive_path = unique_backup_path(&out_dir, &workspace);
    let tmp_path = out_dir.join(format!(".escurel-backup-{}.tar.gz.tmp", std::process::id()));

    let ws_dir = data_dir.join("workspaces").join(&workspace);
    let tenant_root = ws_dir.join("tenants").join(&workspace);
    let markdown_dir = tenant_root.join("markdown");
    let blobs_dir = tenant_root.join("blobs");

    let mut files_included = 0usize;
    {
        let mut opts = OpenOptions::new();
        opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            opts.mode(0o600);
        }
        let file = opts
            .open(&tmp_path)
            .with_context(|| format!("create {}", tmp_path.display()))?;
        let encoder = GzEncoder::new(file, Compression::default());
        let mut builder = Builder::new(encoder);

        if config_path.exists() {
            builder
                .append_path_with_name(&config_path, "config.toml")
                .with_context(|| format!("archive {}", config_path.display()))?;
            files_included += 1;
        }
        append_dir_filtered(&mut builder, &markdown_dir, "markdown", &mut files_included)?;
        append_dir_filtered(&mut builder, &blobs_dir, "blobs", &mut files_included)?;

        let encoder = builder.into_inner().context("finalize tar archive")?;
        let file = encoder.finish().context("finalize gzip stream")?;
        file.sync_all().context("sync backup archive")?;
    }
    std::fs::rename(&tmp_path, &archive_path)
        .with_context(|| format!("save backup {}", archive_path.display()))?;

    let bytes = std::fs::metadata(&archive_path)?.len();
    let pruned = prune_old_backups(&out_dir, &workspace, args.keep)?;

    Ok(json!({
        "status": "backed_up",
        "workspace": workspace,
        "archive": archive_path.display().to_string(),
        "files_included": files_included,
        "bytes": bytes,
        "kept": args.keep,
        "pruned": pruned,
    }))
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
    for comp in parsed.components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg.to_string_lossy();
                if s == ".." {
                    bail!("unsafe path traversal in archive entry `{raw_str}`");
                }
                clean.push(seg);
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
    if clean.as_os_str().is_empty() {
        return Ok(clean);
    }
    let clean_str = clean.to_string_lossy();
    let allowed = clean_str == "config.toml"
        || clean_str == "markdown"
        || clean_str.starts_with("markdown/")
        || clean_str == "blobs"
        || clean_str.starts_with("blobs/");
    if !allowed || is_excluded_name(&clean) {
        bail!(
            "disallowed archive entry `{clean_str}` (only canonical config.toml, markdown/, and blobs/ may be restored)"
        );
    }
    Ok(clean)
}

fn dir_has_entries(path: &Path) -> bool {
    std::fs::read_dir(path)
        .map(|mut rd| rd.next().is_some())
        .unwrap_or(false)
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<usize> {
    if !src.exists() {
        return Ok(0);
    }
    create_dir_0700(dst)?;
    let mut count = 0usize;
    for entry in WalkDir::new(src).follow_links(false) {
        let entry = entry?;
        let rel = entry.path().strip_prefix(src)?;
        if rel.as_os_str().is_empty() {
            continue;
        }
        let target = dst.join(rel);
        if entry.file_type().is_dir() {
            create_dir_0700(&target)?;
        } else if entry.file_type().is_file() {
            if let Some(parent) = target.parent() {
                create_dir_0700(parent)?;
            }
            std::fs::copy(entry.path(), &target).with_context(|| {
                format!("copy {} -> {}", entry.path().display(), target.display())
            })?;
            count += 1;
        }
    }
    Ok(count)
}

pub fn cmd_restore(
    args: RestoreArgs,
    cli_workspace: Option<&str>,
    cli_config: Option<&Path>,
) -> Result<Value> {
    if !args.archive.is_file() {
        bail!("backup archive does not exist: {}", args.archive.display());
    }

    let config_path = resolve_config_path(cli_config)?;
    let cfg = config_path
        .exists()
        .then(|| load_config(&config_path))
        .transpose()?;
    let data_dir = resolve_data_dir(cfg.as_ref())?;

    if let LockState::Running(info) = inspect_lock(&data_dir)? {
        bail!(
            "escurel-server is currently running (pid={}); run `escurel down` before restoring",
            info.pid
        );
    }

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

    let ws_dir = data_dir.join("workspaces").join(&workspace);
    let tenant_root = ws_dir.join("tenants").join(&workspace);
    let markdown_dir = tenant_root.join("markdown");
    let blobs_dir = tenant_root.join("blobs");

    if !args.force && (dir_has_entries(&markdown_dir) || dir_has_entries(&blobs_dir)) {
        bail!(
            "workspace `{workspace}` already has canonical files at {}; pass `--force` to overwrite",
            tenant_root.display()
        );
    }

    create_dir_0700(&data_dir)?;
    let staging = tempfile::Builder::new()
        .prefix(".restore-staging-")
        .tempdir_in(&data_dir)
        .context("create restore staging directory")?;

    // Pass 1: validate EVERY archive entry and unpack safely into staging.
    {
        let file = File::open(&args.archive)
            .with_context(|| format!("open {}", args.archive.display()))?;
        let dec = GzDecoder::new(file);
        let mut tar = Archive::new(dec);
        for entry_res in tar.entries().context("read tar archive entries")? {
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
                if let Some(parent) = staged_target.parent() {
                    create_dir_0700(parent)?;
                }
                let mut buf = Vec::new();
                entry.read_to_end(&mut buf)?;
                std::fs::write(&staged_target, &buf)
                    .with_context(|| format!("stage {}", clean.display()))?;
            }
        }
    }

    // Pass 2: apply validated canonical files into the workspace and drop any stale DuckDB.
    create_dir_0700(&tenant_root)?;
    if args.force {
        if markdown_dir.exists() {
            std::fs::remove_dir_all(&markdown_dir)
                .with_context(|| format!("clear {}", markdown_dir.display()))?;
        }
        if blobs_dir.exists() {
            std::fs::remove_dir_all(&blobs_dir)
                .with_context(|| format!("clear {}", blobs_dir.display()))?;
        }
    }

    let mut restored_files = 0usize;
    restored_files += copy_dir_recursive(&staging.path().join("markdown"), &markdown_dir)?;
    restored_files += copy_dir_recursive(&staging.path().join("blobs"), &blobs_dir)?;

    let staged_cfg = staging.path().join("config.toml");
    let mut restored_config = false;
    if staged_cfg.exists() && !config_path.exists() {
        if let Some(parent) = config_path.parent() {
            create_dir_0700(parent)?;
        }
        std::fs::copy(&staged_cfg, &config_path)
            .with_context(|| format!("restore {}", config_path.display()))?;
        restored_config = true;
    }

    let mut dropped_stale_db = false;
    for derived in ["escurel.duckdb", "escurel.duckdb.wal", "watch-state.json"] {
        let p = ws_dir.join(derived);
        if p.exists() {
            std::fs::remove_file(&p)
                .with_context(|| format!("remove stale derived {}", p.display()))?;
            if derived == "escurel.duckdb" {
                dropped_stale_db = true;
            }
        }
    }

    Ok(json!({
        "status": "restored",
        "workspace": workspace,
        "archive": args.archive.display().to_string(),
        "workspace_dir": ws_dir.display().to_string(),
        "restored_files": restored_files,
        "restored_config": restored_config,
        "dropped_stale_db": dropped_stale_db,
        "next_steps": [
            "Run `escurel up` to rebuild the local DuckDB index from the restored markdown/ and blobs/",
            "Run `escurel doctor` to verify workspace readiness and index health"
        ],
    }))
}
