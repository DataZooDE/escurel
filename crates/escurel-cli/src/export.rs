//! `escurel export` — export an ACL-readable page as standalone zero-script
//! HTML (with embedded safe base64 SVGs and strict CSP) or Markdown +
//! collision-free SVG asset files.
//!
//! Calls the gateway's `export_page` MCP tool (keeping this CLI free of DuckDB)
//! and writes outputs without following symlinks (component-by-component
//! ancestor symlink verification + `libc::O_NOFOLLOW` + non-regular target
//! refusal + atomic sibling temp-file rename, all without `unsafe`).

use std::fs::{self, OpenOptions};
use std::io::Write as _;
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

use anyhow::{Context, Result, bail};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use clap::{Args, ValueEnum};
use escurel_client::Client;
use serde_json::{Value, json};

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum ExportFormat {
    Html,
    Markdown,
}

impl ExportFormat {
    fn as_wire(self) -> &'static str {
        match self {
            Self::Html => "html",
            Self::Markdown => "markdown",
        }
    }
}

#[derive(ValueEnum, Clone, Copy, Debug, PartialEq, Eq)]
pub enum VizThemeArg {
    Light,
    Dark,
}

impl VizThemeArg {
    pub(crate) fn as_wire(self) -> &'static str {
        match self {
            Self::Light => "light",
            Self::Dark => "dark",
        }
    }
}

#[derive(Args, Debug)]
pub struct ExportArgs {
    /// Repo-relative page id to export (e.g. `markdown/instances/dashboard/q3.md`).
    pub page_id: String,
    /// Output format: standalone `html` or `markdown` + SVG asset files (accepts `--as` or `--format html|markdown`).
    #[arg(id = "export_format", long = "as", value_enum)]
    pub format: ExportFormat,
    /// Output file path for the exported HTML or Markdown document (required for `--as markdown`; when omitted for `--as html`, the HTML is returned inside the JSON output).
    #[arg(long)]
    pub out: Option<PathBuf>,
    /// Relative directory name for SVG assets when `--as markdown` (default: `assets`).
    #[arg(long)]
    pub assets_dir: Option<PathBuf>,
    /// Visualization theme variant (`light` or `dark`).
    #[arg(long, value_enum)]
    pub theme: Option<VizThemeArg>,
    /// Target visualization pixel width (clamped 240..=1600 server-side).
    #[arg(long)]
    pub width: Option<u32>,
    /// Exit 0 even if one or more visualization blocks reported errors.
    #[arg(long)]
    pub allow_errors: bool,
}

/// Validate that a server-returned SVG asset filename is a single safe basename.
pub(crate) fn validate_safe_basename(name: &str) -> Result<&str> {
    if name.is_empty() || name == "." || name == ".." {
        bail!("refusing unsafe asset filename `{name}`");
    }
    if name.contains('/') || name.contains('\\') || name.contains('\0') {
        bail!("refusing asset filename with path separator or NUL: `{name}`");
    }
    if name.chars().any(char::is_control) {
        bail!("refusing asset filename with control character: `{name}`");
    }
    Ok(name)
}

/// Validate and normalize `--assets-dir` as a safe relative POSIX path.
pub(crate) fn normalize_assets_dir(raw: Option<&Path>) -> Result<(PathBuf, String)> {
    let input = raw.unwrap_or_else(|| Path::new("assets"));
    if input.as_os_str().is_empty() {
        bail!("--assets-dir must not be empty");
    }
    let mut parts = Vec::new();
    let mut rel = PathBuf::new();
    for comp in input.components() {
        match comp {
            Component::Normal(seg) => {
                let s = seg
                    .to_str()
                    .ok_or_else(|| anyhow::anyhow!("--assets-dir must be valid UTF-8"))?;
                if s.is_empty()
                    || s.contains('\\')
                    || s.contains('\0')
                    || s.chars().any(char::is_control)
                {
                    bail!("refusing unsafe --assets-dir segment `{s}`");
                }
                parts.push(s.to_owned());
                rel.push(s);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                bail!(
                    "--assets-dir must be a relative path without `..`: {}",
                    input.display()
                );
            }
        }
    }
    if parts.is_empty() {
        bail!("--assets-dir must name at least one directory segment");
    }
    Ok((rel, parts.join("/")))
}

/// Resolve the user-chosen parent directory (allowing system symlinks such as `/tmp` on macOS
/// or a symlinked `/home`), creating any missing trailing directory components without following
/// symlinks beneath the nearest existing ancestor.
fn resolve_user_parent(dir: &Path) -> Result<PathBuf> {
    let target = if dir.as_os_str().is_empty() {
        Path::new(".")
    } else {
        dir
    };
    let mut missing = Vec::new();
    let mut cur = target;
    loop {
        match fs::symlink_metadata(cur) {
            Ok(_) => break,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                if let Some(name) = cur.file_name() {
                    missing.push(name.to_os_string());
                } else {
                    break;
                }
                match cur.parent().filter(|p| !p.as_os_str().is_empty()) {
                    Some(p) => cur = p,
                    None => {
                        cur = Path::new(".");
                        break;
                    }
                }
            }
            Err(e) => return Err(e).with_context(|| format!("stat {}", cur.display())),
        }
    }
    let base = fs::canonicalize(cur).with_context(|| format!("resolve {}", cur.display()))?;
    if !base.is_dir() {
        bail!("output parent path is not a directory: {}", base.display());
    }
    missing.reverse();
    if missing.is_empty() {
        return Ok(base);
    }
    let mut rel = PathBuf::new();
    for seg in missing {
        rel.push(seg);
    }
    #[cfg(unix)]
    {
        let _handles = verify_dir_under_base_no_follow(&base, &rel, true)?;
    }
    #[cfg(not(unix))]
    {
        ensure_dir_under_base_non_unix(&base, &rel)?;
    }
    Ok(base.join(rel))
}

#[cfg(unix)]
fn verify_dir_under_base_no_follow(
    base: &Path,
    rel: &Path,
    create: bool,
) -> Result<(Vec<fs::File>, (u64, u64))> {
    use std::os::unix::fs::{MetadataExt as _, OpenOptionsExt as _};

    let open_dir_nofollow = |p: &Path| -> Result<(fs::File, (u64, u64))> {
        let meta = match fs::symlink_metadata(p) {
            Ok(m) => m,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound && create => {
                if let Err(mk_err) = fs::create_dir(p)
                    && mk_err.kind() != std::io::ErrorKind::AlreadyExists
                {
                    return Err(mk_err)
                        .with_context(|| format!("create directory {}", p.display()));
                }
                fs::symlink_metadata(p).with_context(|| format!("stat {}", p.display()))?
            }
            Err(e) => return Err(e).with_context(|| format!("stat {}", p.display())),
        };
        if meta.file_type().is_symlink() {
            bail!("refusing to traverse symlink directory: {}", p.display());
        }
        if !meta.is_dir() {
            bail!("output path segment is not a directory: {}", p.display());
        }
        let opened = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC)
            .open(p)
            .map_err(|e| {
                if e.raw_os_error() == Some(libc::ELOOP) {
                    anyhow::anyhow!("refusing to traverse symlink directory: {}", p.display())
                } else {
                    anyhow::anyhow!("open directory {}: {e}", p.display())
                }
            })?;
        let open_meta = opened
            .metadata()
            .with_context(|| format!("fstat {}", p.display()))?;
        if open_meta.dev() != meta.dev() || open_meta.ino() != meta.ino() {
            bail!(
                "directory changed while checking for symlinks: {}",
                p.display()
            );
        }
        Ok((opened, (open_meta.dev(), open_meta.ino())))
    };

    let mut handles = Vec::new();
    let (base_handle, mut last_id) = open_dir_nofollow(base)?;
    handles.push(base_handle);

    let mut cur = base.to_path_buf();
    for comp in rel.components() {
        match comp {
            Component::CurDir => continue,
            Component::Normal(seg) => {
                cur.push(seg);
                let (h, id) = open_dir_nofollow(&cur)?;
                handles.push(h);
                last_id = id;
            }
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                bail!(
                    "refusing non-relative path beneath export base: {}",
                    rel.display()
                );
            }
        }
    }
    Ok((handles, last_id))
}

#[cfg(not(unix))]
fn ensure_dir_under_base_non_unix(base: &Path, rel: &Path) -> Result<()> {
    let mut cur = base.to_path_buf();
    for comp in rel.components() {
        match comp {
            Component::CurDir => continue,
            Component::Normal(seg) => {
                cur.push(seg);
                match fs::symlink_metadata(&cur) {
                    Ok(meta) => {
                        if meta.file_type().is_symlink() {
                            bail!(
                                "refusing to write through symlink directory: {}",
                                cur.display()
                            );
                        }
                        if !meta.is_dir() {
                            bail!("output parent path is not a directory: {}", cur.display());
                        }
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                        fs::create_dir(&cur)
                            .with_context(|| format!("create directory {}", cur.display()))?;
                    }
                    Err(e) => return Err(e).with_context(|| format!("stat {}", cur.display())),
                }
            }
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                bail!(
                    "refusing non-relative path beneath export base: {}",
                    rel.display()
                );
            }
        }
    }
    Ok(())
}

fn check_target_regular_or_missing(path: &Path) -> Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                bail!("refusing to write to symlink target: {}", path.display());
            }
            if !meta.file_type().is_file() {
                bail!(
                    "refusing to write to non-regular target: {}",
                    path.display()
                );
            }
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e).with_context(|| format!("stat {}", path.display())),
    }
}

/// Write `bytes` at `base.join(rel_path)`, enforcing strict no-follow directory verification
/// (with retained directory handles) for every segment created or traversed beneath `base`,
/// refusing symlink/non-regular targets, and replacing via sibling atomic temp file.
pub(crate) fn write_file_under_base(base: &Path, rel_path: &Path, bytes: &[u8]) -> Result<()> {
    let rel_parent = rel_path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let file_name = rel_path
        .file_name()
        .ok_or_else(|| anyhow::anyhow!("export path missing filename: {}", rel_path.display()))?;

    #[cfg(unix)]
    let (_retained_dirs, expected_parent) =
        verify_dir_under_base_no_follow(base, rel_parent, true)?;
    #[cfg(not(unix))]
    ensure_dir_under_base_non_unix(base, rel_parent)?;

    let parent = if rel_parent == Path::new(".") {
        base.to_path_buf()
    } else {
        base.join(rel_parent)
    };
    let path = parent.join(file_name);

    check_target_regular_or_missing(&path)?;

    // Write into a unique sibling temp file with O_CREAT | O_EXCL | O_NOFOLLOW (via create_new + custom_flags).
    let pid = std::process::id();
    let mut created: Option<(PathBuf, fs::File)> = None;
    for _ in 0..32 {
        let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let tmp = parent.join(format!(".escurel-export.{pid}.{seq}.tmp"));
        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            opts.custom_flags(libc::O_NOFOLLOW | libc::O_CLOEXEC);
        }
        match opts.open(&tmp) {
            Ok(f) => {
                created = Some((tmp, f));
                break;
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => continue,
            Err(e) => {
                return Err(e)
                    .with_context(|| format!("create temp file beside {}", path.display()));
            }
        }
    }
    let (tmp, mut file) = created
        .ok_or_else(|| anyhow::anyhow!("failed to allocate temp file beside {}", path.display()))?;

    if let Err(e) = file.write_all(bytes).and_then(|()| file.sync_all()) {
        let _ = fs::remove_file(&tmp);
        return Err(e).with_context(|| format!("write temp file for {}", path.display()));
    }
    drop(file);

    // Re-verify anchored parent chain identity and target type immediately before atomic rename.
    #[cfg(unix)]
    {
        let (_recheck_dirs, current_parent) =
            verify_dir_under_base_no_follow(base, rel_parent, false)?;
        if current_parent != expected_parent {
            let _ = fs::remove_file(&tmp);
            bail!(
                "output directory changed during export: {}",
                parent.display()
            );
        }
    }
    if let Err(e) = check_target_regular_or_missing(&path) {
        let _ = fs::remove_file(&tmp);
        return Err(e);
    }

    if let Err(e) = fs::rename(&tmp, &path) {
        let _ = fs::remove_file(&tmp);
        return Err(e).with_context(|| format!("replace {}", path.display()));
    }
    Ok(())
}

/// Write `bytes` to `path`: resolves the user-chosen parent directory (so e.g. `/tmp` on macOS
/// works), while refusing symlink targets, non-regular targets, and symlinked subdirectories
/// created or traversed beneath that parent.
pub(crate) fn write_file_no_follow(path: &Path, bytes: &[u8]) -> Result<()> {
    let file_name = path
        .file_name()
        .ok_or_else(|| anyhow::anyhow!("output path must name a file: {}", path.display()))?;
    let parent_raw = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    let resolved_parent = resolve_user_parent(parent_raw)?;
    write_file_under_base(&resolved_parent, Path::new(file_name), bytes)
}

/// Execute `escurel export` against `client` and return a JSON summary.
///
/// The caller (`main.rs`) emits the summary and exits non-zero when
/// `had_errors` is true and `--allow-errors` was not set.
pub async fn cmd_export(client: &Client, args: &ExportArgs) -> Result<Value> {
    let fmt = args.format.as_wire();
    let theme = args.theme.map(VizThemeArg::as_wire);
    let assets_rel = if args.format == ExportFormat::Markdown {
        Some(normalize_assets_dir(args.assets_dir.as_deref())?)
    } else {
        None
    };

    if args.format == ExportFormat::Markdown && args.out.is_none() {
        bail!("--out <PATH> is required when exporting as markdown");
    }

    // Refuse symlink on `--out` before even hitting the network.
    if let Some(out_path) = args.out.as_deref()
        && let Ok(meta) = fs::symlink_metadata(out_path)
        && meta.file_type().is_symlink()
    {
        bail!(
            "refusing to write to symlink target: {}",
            out_path.display()
        );
    }

    let resp = client
        .export_page(
            &args.page_id,
            fmt,
            assets_rel.as_ref().map(|(_, wire)| wire.as_str()),
            theme,
            args.width,
        )
        .await?;

    let had_errors = resp["had_errors"].as_bool().unwrap_or(false);
    let viz_errors = resp["viz_errors"].clone();

    match args.format {
        ExportFormat::Html => {
            let html = resp["html"]
                .as_str()
                .ok_or_else(|| anyhow::anyhow!("server export_page response missing `html`"))?;
            if let Some(out_path) = args.out.as_deref() {
                write_file_no_follow(out_path, html.as_bytes())?;
                Ok(json!({
                    "page_id": args.page_id,
                    "format": "html",
                    "out": out_path.display().to_string(),
                    "had_errors": had_errors,
                    "viz_errors": viz_errors,
                }))
            } else {
                Ok(json!({
                    "page_id": args.page_id,
                    "format": "html",
                    "html": html,
                    "had_errors": had_errors,
                    "viz_errors": viz_errors,
                }))
            }
        }
        ExportFormat::Markdown => {
            let out_path = args.out.as_deref().ok_or_else(|| {
                anyhow::anyhow!("--out <PATH> is required when exporting as markdown")
            })?;
            let markdown = resp["markdown"]
                .as_str()
                .ok_or_else(|| anyhow::anyhow!("server export_page response missing `markdown`"))?;
            let assets = resp["assets"]
                .as_array()
                .ok_or_else(|| anyhow::anyhow!("server export_page response missing `assets`"))?;
            let (rel_dir, wire_dir) = assets_rel.expect("assets_rel set for markdown");
            let out_parent = out_path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            let out_file = out_path.file_name().ok_or_else(|| {
                anyhow::anyhow!("output path must name a file: {}", out_path.display())
            })?;

            // Validate every asset filename and decode bytes before touching disk.
            let mut decoded: Vec<(PathBuf, Vec<u8>)> = Vec::with_capacity(assets.len());
            for item in assets {
                let name = item["filename"]
                    .as_str()
                    .ok_or_else(|| anyhow::anyhow!("export asset missing `filename`"))?;
                let safe_name = validate_safe_basename(name)?;
                let b64 = item["svg_base64"].as_str().ok_or_else(|| {
                    anyhow::anyhow!("export asset `{safe_name}` missing `svg_base64`")
                })?;
                let bytes = BASE64
                    .decode(b64.as_bytes())
                    .with_context(|| format!("decode svg_base64 for `{safe_name}`"))?;
                let rel_target = rel_dir.join(safe_name);
                decoded.push((rel_target, bytes));
            }

            let resolved_parent = resolve_user_parent(out_parent)?;
            for (rel_target, bytes) in &decoded {
                write_file_under_base(&resolved_parent, rel_target, bytes)?;
            }
            write_file_under_base(&resolved_parent, Path::new(out_file), markdown.as_bytes())?;

            Ok(json!({
                "page_id": args.page_id,
                "format": "markdown",
                "out": out_path.display().to_string(),
                "assets_dir": wire_dir,
                "assets_written": decoded.len(),
                "had_errors": had_errors,
                "viz_errors": viz_errors,
            }))
        }
    }
}

fn is_export_format_value(val: &str) -> bool {
    val.eq_ignore_ascii_case("html") || val.eq_ignore_ascii_case("markdown")
}

/// Rewrite `--format html|markdown` / `--format=html|markdown` appearing after
/// the `export` subcommand to `--as` so `escurel export ... --format html|markdown`
/// coexists cleanly with the global `--format json|table` output switch
/// (matching `skill export --as`).
pub(crate) fn normalize_export_format_args(
    args: Vec<std::ffi::OsString>,
) -> Vec<std::ffi::OsString> {
    let mut out = Vec::with_capacity(args.len() + 1);
    let mut it = args.into_iter().enumerate();
    let mut in_export = false;
    while let Some((idx, arg)) = it.next() {
        if idx == 0 {
            out.push(arg);
            continue;
        }
        if !in_export {
            if let Some(s) = arg.to_str() {
                if s == "--" {
                    out.push(arg);
                    out.extend(it.map(|(_, a)| a));
                    break;
                }
                if matches!(
                    s,
                    "--server"
                        | "--token"
                        | "--token-file"
                        | "--workspace"
                        | "--config"
                        | "--format"
                ) {
                    out.push(arg);
                    if let Some((_, val)) = it.next() {
                        out.push(val);
                    }
                    continue;
                }
                if !s.starts_with('-') {
                    let is_export = s == "export";
                    in_export = is_export;
                    out.push(arg);
                    if !is_export {
                        out.extend(it.map(|(_, a)| a));
                        break;
                    }
                    continue;
                }
            }
            out.push(arg);
            continue;
        }
        if let Some(s) = arg.to_str() {
            if s == "--" {
                out.push(arg);
                out.extend(it.map(|(_, a)| a));
                break;
            }
            if s == "--format" {
                if let Some((_, val)) = it.next() {
                    if val.to_str().is_some_and(is_export_format_value) {
                        out.push(std::ffi::OsString::from("--as"));
                    } else {
                        out.push(arg);
                    }
                    out.push(val);
                } else {
                    out.push(arg);
                }
                continue;
            }
            if let Some(rest) = s.strip_prefix("--format=") {
                if is_export_format_value(rest) {
                    out.push(std::ffi::OsString::from(format!("--as={rest}")));
                } else {
                    out.push(arg);
                }
                continue;
            }
        }
        out.push(arg);
    }
    out
}

/// Returns an error message when `escurel export` should exit non-zero for viz errors.
pub fn export_error_message(value: &Value) -> Option<String> {
    if value["had_errors"].as_bool() != Some(true) {
        return None;
    }
    let count = value["viz_errors"].as_array().map_or(0, std::vec::Vec::len);
    if count > 0 {
        Some(format!(
            "export completed with {count} visualization error(s) (pass --allow-errors to exit 0)"
        ))
    } else {
        Some(
            "export completed with visualization errors (pass --allow-errors to exit 0)".to_owned(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::TempDir;

    #[test]
    fn validates_basenames_and_relative_assets_dir() {
        assert!(validate_safe_basename("0-chart.svg").is_ok());
        assert!(validate_safe_basename("").is_err());
        assert!(validate_safe_basename(".").is_err());
        assert!(validate_safe_basename("..").is_err());
        assert!(validate_safe_basename("../evil.svg").is_err());
        assert!(validate_safe_basename("sub/chart.svg").is_err());
        assert!(validate_safe_basename("sub\\chart.svg").is_err());

        assert_eq!(normalize_assets_dir(None).unwrap().1, "assets");
        assert_eq!(
            normalize_assets_dir(Some(Path::new("charts/svg")))
                .unwrap()
                .1,
            "charts/svg"
        );
        assert!(normalize_assets_dir(Some(Path::new("../escape"))).is_err());
        assert!(normalize_assets_dir(Some(Path::new("/abs/dir"))).is_err());
    }

    #[test]
    fn normalize_export_format_rewrites_only_subcommand_flag() {
        let to_os = |xs: &[&str]| xs.iter().map(std::ffi::OsString::from).collect::<Vec<_>>();
        let to_str = |xs: Vec<std::ffi::OsString>| {
            xs.into_iter()
                .map(|x| x.into_string().unwrap())
                .collect::<Vec<_>>()
        };

        assert_eq!(
            to_str(normalize_export_format_args(to_os(&[
                "escurel", "export", "p.md", "--format", "html", "--out", "p.html"
            ]))),
            vec![
                "escurel", "export", "p.md", "--as", "html", "--out", "p.html"
            ]
        );
        assert_eq!(
            to_str(normalize_export_format_args(to_os(&[
                "escurel",
                "--format",
                "table",
                "export",
                "p.md",
                "--format=markdown"
            ]))),
            vec![
                "escurel",
                "--format",
                "table",
                "export",
                "p.md",
                "--as=markdown"
            ]
        );
        assert_eq!(
            to_str(normalize_export_format_args(to_os(&[
                "escurel", "skill", "list", "--format", "table"
            ]))),
            vec!["escurel", "skill", "list", "--format", "table"]
        );
        // Global `--format json` / `--format=table` after `export` must stay `--format`!
        assert_eq!(
            to_str(normalize_export_format_args(to_os(&[
                "escurel", "export", "p.md", "--as", "html", "--format", "json"
            ]))),
            vec![
                "escurel", "export", "p.md", "--as", "html", "--format", "json"
            ]
        );
        assert_eq!(
            to_str(normalize_export_format_args(to_os(&[
                "escurel",
                "--token-file",
                "tok.txt",
                "export",
                "p.md",
                "--format",
                "html",
                "--format=table"
            ]))),
            vec![
                "escurel",
                "--token-file",
                "tok.txt",
                "export",
                "p.md",
                "--as",
                "html",
                "--format=table"
            ]
        );
    }

    #[cfg(unix)]
    #[test]
    fn write_file_no_follow_refuses_symlink_target() {
        let dir = TempDir::new().unwrap();
        let victim = dir.path().join("victim.txt");
        fs::write(&victim, b"untouched").unwrap();
        let link = dir.path().join("out.html");
        std::os::unix::fs::symlink(&victim, &link).unwrap();

        let err = write_file_no_follow(&link, b"pwned").unwrap_err();
        assert!(
            err.to_string().contains("symlink"),
            "unexpected error: {err}"
        );
        assert_eq!(fs::read_to_string(&victim).unwrap(), "untouched");
    }

    #[cfg(unix)]
    #[test]
    fn write_file_no_follow_allows_symlinked_user_parent_dir() {
        let dir = TempDir::new().unwrap();
        let real_dir = dir.path().join("real");
        fs::create_dir(&real_dir).unwrap();
        let link_dir = dir.path().join("linkdir");
        std::os::unix::fs::symlink(&real_dir, &link_dir).unwrap();
        let target = link_dir.join("out.html");

        write_file_no_follow(&target, b"ok").unwrap();
        assert_eq!(fs::read_to_string(real_dir.join("out.html")).unwrap(), "ok");
    }

    #[cfg(unix)]
    #[test]
    fn write_file_under_base_refuses_symlinked_assets_subdir() {
        let dir = TempDir::new().unwrap();
        let base = dir.path().join("base");
        let elsewhere = dir.path().join("elsewhere");
        fs::create_dir(&base).unwrap();
        fs::create_dir(&elsewhere).unwrap();
        std::os::unix::fs::symlink(&elsewhere, base.join("assets")).unwrap();

        let err =
            write_file_under_base(&base, Path::new("assets/0-chart.svg"), b"<svg/>").unwrap_err();
        assert!(
            err.to_string().to_ascii_lowercase().contains("symlink"),
            "unexpected error: {err}"
        );
        assert!(!elsewhere.join("0-chart.svg").exists());
    }

    #[cfg(unix)]
    #[test]
    fn write_file_no_follow_refuses_non_regular_target() {
        let dir = TempDir::new().unwrap();
        // Directory target.
        let subdir = dir.path().join("sub");
        fs::create_dir(&subdir).unwrap();
        assert!(write_file_no_follow(&subdir, b"data").is_err());

        // FIFO target.
        let fifo = dir.path().join("pipe.fifo");
        let status = std::process::Command::new("mkfifo")
            .arg(&fifo)
            .status()
            .expect("spawn mkfifo");
        assert!(status.success(), "mkfifo failed: {status}");
        let err = write_file_no_follow(&fifo, b"data").unwrap_err();
        assert!(
            err.to_string().to_ascii_lowercase().contains("regular")
                || err.to_string().to_ascii_lowercase().contains("non-regular"),
            "unexpected error for fifo: {err}"
        );
    }
}
