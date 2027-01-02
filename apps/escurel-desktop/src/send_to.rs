//! Desktop-only "Send to Escurel" path inspection, safe local Markdown conversion,
//! bounded ZIP extraction, and unified OS Send-to integration helpers (Windows, macOS, Linux).

use std::collections::{BTreeMap, HashSet};
use std::io::Read as _;
use std::path::{Component, Path, PathBuf};

use base64::Engine as _;
use escurel_local::paths::{EnvLookup, ProcessEnv, TargetOs, default_data_dir_for, non_empty_env};
use ring::rand::{SecureRandom as _, SystemRandom};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::http_client;

/// Maximum file size allowed for local Markdown conversion (10 MiB).
pub const MAX_CONVERT_READ_BYTES: u64 = 10 * 1024 * 1024;
/// Maximum number of data rows rendered in a converted CSV/TSV Markdown table.
pub const MAX_CSV_ROWS: usize = 200;
/// Maximum number of entries (files and directories combined) extracted from a single ZIP archive.
pub const MAX_ZIP_FILES: usize = 250;
/// Maximum directory nesting depth allowed for any extracted ZIP entry.
pub const MAX_ZIP_DEPTH: usize = 16;
/// Maximum entries scanned when building a quick UI summary for a ZIP archive.
const MAX_ZIP_SUMMARY_SCAN: usize = 4096;
/// Maximum total uncompressed bytes extracted from a single ZIP archive (200 MiB).
pub const MAX_ZIP_TOTAL_BYTES: u64 = 200 * 1024 * 1024;
/// Maximum uncompressed bytes allowed for any single ZIP entry (50 MiB).
pub const MAX_ZIP_ENTRY_BYTES: u64 = 50 * 1024 * 1024;
/// Maximum size of a single raw attachment sent to the Inbox outbox (11 MiB,
/// matching `outbox::DEFAULT_MAX_BLOB_BYTES` with base64+JSON headroom under server's 16 MiB cap).
pub const MAX_RAW_ATTACH_BYTES: u64 = 11 * 1024 * 1024;
/// Maximum number of inline text snippets included in a ZIP inventory Markdown note.
pub const MAX_ZIP_INVENTORY_SNIPPETS: usize = 5;
/// Maximum byte length read for a single inline snippet inside a ZIP inventory note.
pub const MAX_ZIP_SNIPPET_BYTES: u64 = 16 * 1024;
/// Shared opt-out marker file placed under `<data_dir>` when the user disables OS Send-to.
pub const OS_SENDTO_DISABLED_MARKER: &str = "os-sendto.disabled";

/// Metadata produced by [`inspect_paths`] for a local file, directory, or ZIP archive.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct InspectedPath {
    pub path: String,
    pub name: String,
    pub kind: String,
    pub size_bytes: u64,
    pub mime: String,
    pub recommended_mode: String,
    pub zip_entry_count: Option<usize>,
    pub zip_summary: Option<String>,
}

/// Output produced by [`convert_to_markdown`].
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConvertedNote {
    pub title: String,
    pub filename: String,
    pub markdown: String,
    pub source_mime: String,
    pub encoding: String,
    pub truncated: bool,
}

/// Unified OS "Send to Escurel" integration status returned to the Settings UI.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OsSendToStatus {
    pub supported: bool,
    pub installed: bool,
    pub os: String,
    pub label: String,
    pub detail: String,
}

/// Resolve the default user-private staging root directory for a specific OS and environment.
#[must_use]
pub fn private_staging_root_for(os: TargetOs, env: &dyn EnvLookup) -> PathBuf {
    match os {
        TargetOs::Linux => {
            if let Some(cache) = non_empty_env(env, "XDG_CACHE_HOME") {
                return PathBuf::from(cache).join("escurel").join("send-to-staging");
            }
            if let Some(home) = non_empty_env(env, "HOME") {
                return PathBuf::from(home)
                    .join(".cache")
                    .join("escurel")
                    .join("send-to-staging");
            }
            if let Some(runtime) = non_empty_env(env, "XDG_RUNTIME_DIR") {
                return PathBuf::from(runtime)
                    .join("escurel")
                    .join("send-to-staging");
            }
            default_data_dir_for(os, env).join("send-to-staging")
        }
        TargetOs::MacOs => {
            if let Some(home) = non_empty_env(env, "HOME") {
                return PathBuf::from(home)
                    .join("Library")
                    .join("Caches")
                    .join("escurel")
                    .join("send-to-staging");
            }
            default_data_dir_for(os, env).join("send-to-staging")
        }
        TargetOs::Windows => {
            if let Some(local) = non_empty_env(env, "LOCALAPPDATA") {
                return PathBuf::from(local)
                    .join("escurel")
                    .join("cache")
                    .join("send-to-staging");
            }
            if let Some(profile) = non_empty_env(env, "USERPROFILE") {
                return PathBuf::from(profile)
                    .join("AppData")
                    .join("Local")
                    .join("escurel")
                    .join("cache")
                    .join("send-to-staging");
            }
            default_data_dir_for(os, env).join("send-to-staging")
        }
    }
}

/// Resolve the default user-private staging root directory for the current OS.
#[must_use]
pub fn private_staging_root() -> PathBuf {
    private_staging_root_for(TargetOs::current(), &ProcessEnv)
}

fn is_predictable_shared_temp_staging_root(path: &Path) -> bool {
    let sys_temp = std::env::temp_dir();
    if path == sys_temp || path == sys_temp.join("escurel-send-to-staging") {
        return true;
    }
    #[cfg(unix)]
    {
        if path == Path::new("/tmp")
            || path == Path::new("/tmp/escurel-send-to-staging")
            || path == Path::new("/var/tmp")
            || path == Path::new("/var/tmp/escurel-send-to-staging")
            || path == Path::new("/private/tmp")
            || path == Path::new("/private/tmp/escurel-send-to-staging")
        {
            return true;
        }
        if path.file_name() == Some(std::ffi::OsStr::new("escurel-send-to-staging"))
            && let Some(parent) = path.parent()
        {
            if let Ok(meta) = std::fs::symlink_metadata(parent) {
                use std::os::unix::fs::PermissionsExt as _;
                if (meta.permissions().mode() & 0o002) != 0 {
                    return true;
                }
            }
            if let (Ok(cp), Ok(ct)) = (
                std::fs::canonicalize(parent),
                std::fs::canonicalize(&sys_temp),
            ) && cp == ct
            {
                return true;
            }
        }
    }
    false
}

fn ensure_private_dir_0700(dir: &Path) -> Result<(), String> {
    match std::fs::symlink_metadata(dir) {
        Ok(meta) => {
            if meta.file_type().is_symlink() {
                return Err(format!(
                    "staging root must not be a symlink: {}",
                    dir.display()
                ));
            }
            if !meta.is_dir() {
                return Err(format!(
                    "staging root is not a directory: {}",
                    dir.display()
                ));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                let mode = meta.permissions().mode() & 0o777;
                if (mode & 0o002) != 0 {
                    return Err(format!(
                        "staging root must not be world-writable (mode {mode:04o}): {}",
                        dir.display()
                    ));
                }
                if mode != 0o700 {
                    std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(
                        |e| {
                            format!(
                                "failed to enforce 0700 permissions on staging root {}: {e}",
                                dir.display()
                            )
                        },
                    )?;
                }
            }
            Ok(())
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            let mut builder = std::fs::DirBuilder::new();
            builder.recursive(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt as _;
                builder.mode(0o700);
            }
            builder
                .create(dir)
                .map_err(|err| format!("failed to create staging root {}: {err}", dir.display()))?;
            let meta = std::fs::symlink_metadata(dir).map_err(|err| {
                format!("failed to inspect staging root {}: {err}", dir.display())
            })?;
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(format!(
                    "staging root must be a real directory (not a symlink): {}",
                    dir.display()
                ));
            }
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt as _;
                std::fs::set_permissions(dir, std::fs::Permissions::from_mode(0o700)).map_err(
                    |err| {
                        format!(
                            "failed to enforce 0700 permissions on staging root {}: {err}",
                            dir.display()
                        )
                    },
                )?;
            }
            Ok(())
        }
        Err(e) => Err(format!(
            "failed to inspect staging root {}: {e}",
            dir.display()
        )),
    }
}

fn generate_random_staging_name() -> Result<String, String> {
    let mut bytes = [0u8; 16];
    SystemRandom::new()
        .fill(&mut bytes)
        .map_err(|_| "failed to generate CSPRNG bytes for staging directory".to_owned())?;
    Ok(format!("send-to-{}", hex::encode(bytes)))
}

fn create_private_dir_all(dir: &Path) -> Result<(), String> {
    let mut builder = std::fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt as _;
        builder.mode(0o700);
    }
    builder
        .create(dir)
        .map_err(|e| format!("failed to create directory {}: {e}", dir.display()))
}

/// RAII guard that removes a temporary staging directory when dropped.
#[derive(Debug)]
pub struct StagingDirGuard {
    path: PathBuf,
    armed: bool,
}

impl StagingDirGuard {
    /// Create a fresh unique `0700` staging subdirectory under `staging_root`.
    ///
    /// Predictable shared temp roots (such as `/tmp/escurel-send-to-staging`) are
    /// automatically redirected to [`private_staging_root`]; symlinked or world-writable
    /// staging roots are rejected.
    pub fn create(staging_root: &Path) -> Result<Self, String> {
        let effective_root = if is_predictable_shared_temp_staging_root(staging_root) {
            private_staging_root()
        } else {
            staging_root.to_path_buf()
        };
        ensure_private_dir_0700(&effective_root)?;

        let unique = generate_random_staging_name()?;
        let dir = effective_root.join(unique);
        #[cfg(unix)]
        let create_res = {
            use std::os::unix::fs::DirBuilderExt as _;
            std::fs::DirBuilder::new().mode(0o700).create(&dir)
        };
        #[cfg(not(unix))]
        let create_res = std::fs::DirBuilder::new().create(&dir);
        create_res.map_err(|e| format!("failed to create staging directory: {e}"))?;
        let meta = std::fs::symlink_metadata(&dir)
            .map_err(|e| format!("failed to inspect staging directory: {e}"))?;
        if meta.file_type().is_symlink() || !meta.is_dir() {
            return Err(
                "created staging directory is unexpectedly not a real directory".to_owned(),
            );
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o700))
                .map_err(|e| format!("failed to enforce 0700 permissions on staging dir: {e}"))?;
        }
        Ok(Self {
            path: dir,
            armed: true,
        })
    }

    /// Wrap an existing staging directory so it is deleted on drop.
    #[must_use]
    pub fn wrap(path: PathBuf) -> Self {
        Self { path, armed: true }
    }

    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Disarm automatic cleanup and return the owned path.
    #[must_use]
    pub fn disarm(mut self) -> PathBuf {
        self.armed = false;
        self.path.clone()
    }
}

impl Drop for StagingDirGuard {
    fn drop(&mut self) {
        if self.armed {
            let _ = std::fs::remove_dir_all(&self.path);
        }
    }
}

fn push_existing_deduped(candidate: PathBuf, seen: &mut HashSet<PathBuf>, out: &mut Vec<PathBuf>) {
    if !candidate.is_file() && !candidate.is_dir() {
        return;
    }
    let key = std::fs::canonicalize(&candidate).unwrap_or_else(|_| candidate.clone());
    if seen.insert(key) {
        out.push(candidate);
    }
}

/// Extract existing file and directory paths from CLI launch arguments.
#[must_use]
pub fn extract_launch_file_paths(args: &[String], cwd: Option<&Path>) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut after_double_dash = false;

    for raw in args.iter().skip(1) {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        if !after_double_dash {
            if trimmed == "--" {
                after_double_dash = true;
                continue;
            }
            if trimmed.starts_with('-') {
                continue;
            }
        }
        let path = Path::new(trimmed);
        let candidate = if path.is_relative() {
            match cwd {
                Some(base) => base.join(path),
                None => path.to_path_buf(),
            }
        } else {
            path.to_path_buf()
        };
        push_existing_deduped(candidate, &mut seen, &mut out);
    }
    out
}

fn percent_decode_utf8(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(hi), Some(lo)) = (hex_val(bytes[i + 1]), hex_val(bytes[i + 2]))
        {
            out.push((hi << 4) | lo);
            i += 3;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_val(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Extract existing file and directory paths from incoming `file://` URLs (macOS `RunEvent::Opened`).
#[must_use]
pub fn extract_file_paths_from_urls(urls: &[String]) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    for raw in urls {
        let trimmed = raw.trim();
        let lower = trimmed.to_ascii_lowercase();
        if !lower.starts_with("file://") {
            continue;
        }
        let rest = &trimmed[7..];
        let without_host = if rest.len() >= 9 && rest[..9].eq_ignore_ascii_case("localhost") {
            let after = &rest[9..];
            if after.starts_with('/') {
                after
            } else {
                continue;
            }
        } else if rest.starts_with('/') {
            rest
        } else {
            continue;
        };
        let path_part = without_host
            .split(['?', '#'])
            .next()
            .unwrap_or(without_host);
        let decoded = percent_decode_utf8(path_part);
        let normalized = if decoded.len() >= 3
            && decoded.as_bytes()[0] == b'/'
            && decoded.as_bytes()[1].is_ascii_alphabetic()
            && decoded.as_bytes()[2] == b':'
        {
            decoded[1..].to_owned()
        } else {
            decoded
        };
        if normalized.is_empty() {
            continue;
        }
        push_existing_deduped(PathBuf::from(normalized), &mut seen, &mut out);
    }

    out
}

fn extension_lower(path: &Path) -> String {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|s| s.to_ascii_lowercase())
        .unwrap_or_default()
}

/// Guess MIME type for a local file path from its extension.
#[must_use]
pub fn mime_for_path(path: &Path) -> &'static str {
    if path.is_dir() {
        return "inode/directory";
    }
    match extension_lower(path).as_str() {
        "pdf" => "application/pdf",
        "docx" => "application/vnd.openxmlformats-officedocument.wordprocessingml.document",
        "doc" => "application/msword",
        "pptx" => "application/vnd.openxmlformats-officedocument.presentationml.presentation",
        "ppt" => "application/vnd.ms-powerpoint",
        "xlsx" => "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        "xls" => "application/vnd.ms-excel",
        "odt" => "application/vnd.oasis.opendocument.text",
        "ods" => "application/vnd.oasis.opendocument.spreadsheet",
        "odp" => "application/vnd.oasis.opendocument.presentation",
        "epub" => "application/epub+zip",
        "zip" => "application/zip",
        "csv" => "text/csv",
        "tsv" => "text/tab-separated-values",
        "json" => "application/json",
        "html" | "htm" => "text/html",
        "md" | "markdown" => "text/markdown",
        "txt" | "log" => "text/plain",
        "mp3" => "audio/mpeg",
        "wav" => "audio/wav",
        "m4a" => "audio/mp4",
        "ogg" | "opus" => "audio/ogg",
        "flac" => "audio/flac",
        "webm" => "audio/webm",
        "aac" => "audio/aac",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "bmp" => "image/bmp",
        "tif" | "tiff" => "image/tiff",
        "heic" | "heif" => "image/heic",
        "mp4" => "video/mp4",
        "mov" => "video/quicktime",
        _ => "application/octet-stream",
    }
}

fn recommended_mode_for_path(path: &Path) -> &'static str {
    if path.is_dir() {
        return "extract_index";
    }
    match extension_lower(path).as_str() {
        "zip" | "pdf" | "docx" | "doc" | "pptx" | "ppt" | "xlsx" | "xls" | "odt" | "ods"
        | "odp" | "epub" => "extract_index",
        "csv" | "tsv" | "json" | "html" | "htm" | "txt" | "md" | "markdown" | "log" => {
            "convert_markdown"
        }
        _ => "attach_raw",
    }
}

fn summarize_zip_archive(path: &Path) -> (Option<usize>, Option<String>) {
    let Ok(file) = std::fs::File::open(path) else {
        return (None, Some("Unreadable ZIP archive".to_owned()));
    };
    let Ok(mut archive) = zip::ZipArchive::new(file) else {
        return (None, Some("Unreadable ZIP archive".to_owned()));
    };

    let mut count = 0usize;
    let mut ext_counts: BTreeMap<String, usize> = BTreeMap::new();
    let total_entries = archive.len();
    let scan_limit = total_entries.min(MAX_ZIP_SUMMARY_SCAN);
    for i in 0..scan_limit {
        let Ok(entry) = archive.by_index(i) else {
            continue;
        };
        if entry.is_dir() {
            continue;
        }
        count += 1;
        let label = Path::new(entry.name())
            .extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_uppercase())
            .filter(|e| !e.is_empty())
            .unwrap_or_else(|| "other".to_owned());
        *ext_counts.entry(label).or_insert(0) += 1;
    }

    if total_entries > MAX_ZIP_SUMMARY_SCAN {
        return (
            Some(total_entries),
            Some(format!(
                "{total_entries} entries (exceeds {MAX_ZIP_FILES}-entry extraction limit)"
            )),
        );
    }

    if count == 0 {
        return (Some(0), Some("Empty ZIP archive".to_owned()));
    }

    let mut pairs: Vec<(String, usize)> = ext_counts.into_iter().collect();
    pairs.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let mut parts = Vec::new();
    let mut shown = 0usize;
    for (ext, n) in pairs.iter().take(3) {
        parts.push(format!("{n} {ext}"));
        shown += n;
    }
    if count > shown {
        parts.push(format!("{} other", count - shown));
    }

    let noun = if count == 1 { "file" } else { "files" };
    (
        Some(count),
        Some(format!("{count} {noun} ({})", parts.join(", "))),
    )
}

/// Inspect local paths and classify kind, MIME type, ZIP summary, and recommended mode.
#[must_use]
pub fn inspect_paths(paths: &[PathBuf]) -> Vec<InspectedPath> {
    let mut out = Vec::with_capacity(paths.len());
    for path in paths {
        if !path.exists() {
            continue;
        }
        let name = path
            .file_name()
            .and_then(|n| n.to_str())
            .map(str::to_owned)
            .unwrap_or_else(|| path.to_string_lossy().into_owned());
        let is_dir = path.is_dir();
        let is_zip = !is_dir && extension_lower(path) == "zip";
        let kind = if is_dir {
            "folder"
        } else if is_zip {
            "zip"
        } else {
            "file"
        };
        let size_bytes = if is_dir {
            0
        } else {
            std::fs::metadata(path).map(|m| m.len()).unwrap_or(0)
        };
        let (zip_entry_count, zip_summary) = if is_zip {
            summarize_zip_archive(path)
        } else {
            (None, None)
        };

        out.push(InspectedPath {
            path: path.to_string_lossy().into_owned(),
            name,
            kind: kind.to_owned(),
            size_bytes,
            mime: mime_for_path(path).to_owned(),
            recommended_mode: recommended_mode_for_path(path).to_owned(),
            zip_entry_count,
            zip_summary,
        });
    }
    out
}

/// Decode raw text bytes as UTF-8, falling back cleanly to Windows-1252 (CP1252).
#[must_use]
pub fn decode_text_bytes(bytes: &[u8]) -> (String, &'static str) {
    if let Ok(s) = std::str::from_utf8(bytes) {
        return (s.to_owned(), "utf-8");
    }
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        let ch = match b {
            0x00..=0x7F | 0xA0..=0xFF => char::from(b),
            0x80 => '\u{20AC}', // €
            0x82 => '\u{201A}', // ‚
            0x83 => '\u{0192}', // ƒ
            0x84 => '\u{201E}', // „
            0x85 => '\u{2026}', // …
            0x86 => '\u{2020}', // †
            0x87 => '\u{2021}', // ‡
            0x88 => '\u{02C6}', // ˆ
            0x89 => '\u{2030}', // ‰
            0x8A => '\u{0160}', // Š
            0x8B => '\u{2039}', // ‹
            0x8C => '\u{0152}', // Œ
            0x8E => '\u{017D}', // Ž
            0x91 => '\u{2018}', // ‘
            0x92 => '\u{2019}', // ’
            0x93 => '\u{201C}', // “
            0x94 => '\u{201D}', // ”
            0x95 => '\u{2022}', // •
            0x96 => '\u{2013}', // –
            0x97 => '\u{2014}', // —
            0x98 => '\u{02DC}', // ˜
            0x99 => '\u{2122}', // ™
            0x9A => '\u{0161}', // š
            0x9B => '\u{203A}', // ›
            0x9C => '\u{0153}', // œ
            0x9E => '\u{017E}', // ž
            0x9F => '\u{0178}', // Ÿ
            _ => '\u{FFFD}',
        };
        out.push(ch);
    }
    (out, "windows-1252")
}

fn read_bounded_bytes(path: &Path, max_bytes: u64) -> Result<Vec<u8>, String> {
    let meta = std::fs::metadata(path)
        .map_err(|e| format!("failed to inspect {}: {e}", path.display()))?;
    if !meta.is_file() {
        return Err(format!("not a regular file: {}", path.display()));
    }
    if meta.len() > max_bytes {
        return Err(format!(
            "file {} ({} bytes) exceeds limit ({max_bytes} bytes)",
            path.display(),
            meta.len()
        ));
    }
    let file =
        std::fs::File::open(path).map_err(|e| format!("failed to open {}: {e}", path.display()))?;
    let mut buf = Vec::with_capacity(meta.len() as usize);
    file.take(max_bytes.saturating_add(1))
        .read_to_end(&mut buf)
        .map_err(|e| format!("failed to read {}: {e}", path.display()))?;
    if buf.len() as u64 > max_bytes {
        return Err(format!(
            "file {} exceeds limit ({max_bytes} bytes)",
            path.display()
        ));
    }
    Ok(buf)
}

fn count_delimiter_outside_quotes(line: &str, delim: char) -> usize {
    let mut in_quotes = false;
    let mut count = 0usize;
    let mut chars = line.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '"' {
            if in_quotes && chars.peek() == Some(&'"') {
                let _ = chars.next();
            } else {
                in_quotes = !in_quotes;
            }
        } else if !in_quotes && ch == delim {
            count += 1;
        }
    }
    count
}

fn detect_csv_delimiter(text: &str, ext: &str) -> char {
    if ext == "tsv" {
        return '\t';
    }
    let first_line = text
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("");
    let commas = count_delimiter_outside_quotes(first_line, ',');
    let semis = count_delimiter_outside_quotes(first_line, ';');
    let tabs = count_delimiter_outside_quotes(first_line, '\t');
    if tabs > commas && tabs > semis {
        '\t'
    } else if semis > commas {
        ';'
    } else {
        ','
    }
}

fn parse_csv_rows(text: &str, delim: char) -> Vec<Vec<String>> {
    let mut rows = Vec::new();
    let mut current_row = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut chars = text.chars().peekable();

    while let Some(ch) = chars.next() {
        if in_quotes {
            if ch == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    let _ = chars.next();
                } else {
                    in_quotes = false;
                }
            } else {
                field.push(ch);
            }
        } else if ch == '"' && field.is_empty() {
            in_quotes = true;
        } else if ch == delim {
            current_row.push(std::mem::take(&mut field));
        } else if ch == '\r' || ch == '\n' {
            if ch == '\r' && chars.peek() == Some(&'\n') {
                let _ = chars.next();
            }
            current_row.push(std::mem::take(&mut field));
            if current_row.len() > 1 || current_row.first().is_some_and(|c| !c.is_empty()) {
                rows.push(std::mem::take(&mut current_row));
            } else {
                current_row.clear();
            }
        } else {
            field.push(ch);
        }
    }

    if !field.is_empty() || !current_row.is_empty() {
        current_row.push(field);
        if current_row.len() > 1 || current_row.first().is_some_and(|c| !c.is_empty()) {
            rows.push(current_row);
        }
    }

    rows
}

fn escape_md_cell(cell: &str) -> String {
    cell.replace("\r\n", " ")
        .replace(['\r', '\n'], " ")
        .replace('|', "\\|")
        .trim()
        .to_owned()
}

fn csv_to_markdown(title: &str, text: &str, ext: &str) -> (String, bool) {
    let cleaned = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let delim = detect_csv_delimiter(cleaned, ext);
    let rows = parse_csv_rows(cleaned, delim);
    if rows.is_empty() {
        return (format!("# {title}\n\n_(empty table)_\n"), false);
    }

    let col_count = rows
        .iter()
        .take(MAX_CSV_ROWS + 1)
        .map(Vec::len)
        .max()
        .unwrap_or(1)
        .max(1);
    let mut md = format!("# {title}\n\n");

    let format_row = |row: &[String]| -> String {
        let mut cells = Vec::with_capacity(col_count);
        for i in 0..col_count {
            let val = row.get(i).map(String::as_str).unwrap_or("");
            cells.push(escape_md_cell(val));
        }
        format!("| {} |\n", cells.join(" | "))
    };

    md.push_str(&format_row(&rows[0]));
    md.push('|');
    for _ in 0..col_count {
        md.push_str(" --- |");
    }
    md.push('\n');

    let data_rows = &rows[1..];
    let truncated = data_rows.len() > MAX_CSV_ROWS;
    for row in data_rows.iter().take(MAX_CSV_ROWS) {
        md.push_str(&format_row(row));
    }
    if truncated {
        md.push_str(&format!(
            "\n> _Truncated: showing first {MAX_CSV_ROWS} of {} data rows._\n",
            data_rows.len()
        ));
    }
    (md, truncated)
}

fn json_to_markdown(title: &str, text: &str) -> String {
    let cleaned = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    match serde_json::from_str::<Value>(cleaned) {
        Ok(val) => {
            let summary = match &val {
                Value::Object(map) => format!("JSON object with {} top-level keys.", map.len()),
                Value::Array(arr) => format!("JSON array with {} items.", arr.len()),
                _ => "JSON scalar value.".to_owned(),
            };
            let pretty = serde_json::to_string_pretty(&val).unwrap_or_else(|_| cleaned.to_owned());
            format!("# {title}\n\n{summary}\n\n```json\n{pretty}\n```\n")
        }
        Err(_) => format!(
            "# {title}\n\n> _Note: raw JSON could not be parsed; preserved verbatim._\n\n```json\n{}\n```\n",
            cleaned.replace("\r\n", "\n")
        ),
    }
}

fn strip_tag_block_ci(input: &str, tag: &str) -> String {
    let open = format!("<{tag}");
    let close = format!("</{tag}>");
    let lower = input.to_ascii_lowercase();
    let mut out = String::with_capacity(input.len());
    let mut pos = 0usize;

    while pos < input.len() {
        let Some(rel_start) = lower[pos..].find(&open) else {
            out.push_str(&input[pos..]);
            break;
        };
        let start = pos + rel_start;
        let after_open = start + open.len();
        let valid_boundary = lower
            .as_bytes()
            .get(after_open)
            .is_none_or(|b| b.is_ascii_whitespace() || *b == b'>' || *b == b'/');
        if !valid_boundary {
            out.push_str(&input[pos..after_open]);
            pos = after_open;
            continue;
        }
        out.push_str(&input[pos..start]);
        if let Some(rel_end) = lower[after_open..].find(&close) {
            pos = after_open + rel_end + close.len();
        } else {
            break;
        }
    }
    out
}

fn strip_html_comments(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut pos = 0usize;
    while pos < input.len() {
        let Some(rel_start) = input[pos..].find("<!--") else {
            out.push_str(&input[pos..]);
            break;
        };
        let start = pos + rel_start;
        out.push_str(&input[pos..start]);
        if let Some(rel_end) = input[start + 4..].find("-->") {
            pos = start + 4 + rel_end + 3;
        } else {
            break;
        }
    }
    out
}

fn decode_html_entity(entity: &str) -> Option<String> {
    if let Some(num) = entity
        .strip_prefix("#x")
        .or_else(|| entity.strip_prefix("#X"))
    {
        let code = u32::from_str_radix(num, 16).ok()?;
        return char::from_u32(code).map(|c| c.to_string());
    }
    if let Some(num) = entity.strip_prefix('#') {
        let code = num.parse::<u32>().ok()?;
        return char::from_u32(code).map(|c| c.to_string());
    }
    let decoded = match entity {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => " ",
        "auml" => "ä",
        "ouml" => "ö",
        "uuml" => "ü",
        "Auml" => "Ä",
        "Ouml" => "Ö",
        "Uuml" => "Ü",
        "szlig" => "ß",
        "euro" => "€",
        "ndash" => "–",
        "mdash" => "—",
        "lsquo" => "‘",
        "rsquo" => "’",
        "ldquo" => "“",
        "rdquo" => "”",
        "hellip" => "…",
        "copy" => "©",
        "reg" => "®",
        _ => return None,
    };
    Some(decoded.to_owned())
}

fn decode_html_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut chars = input.char_indices().peekable();
    while let Some((idx, ch)) = chars.next() {
        if ch == '&' {
            let rest = &input[idx + 1..];
            if let Some(semi) = rest.find(';').filter(|&s| s > 0 && s <= 12) {
                let entity = &rest[..semi];
                if let Some(decoded) = decode_html_entity(entity) {
                    out.push_str(&decoded);
                    for _ in 0..=semi {
                        let _ = chars.next();
                    }
                    continue;
                }
            }
        }
        out.push(ch);
    }
    out
}

fn html_to_markdown(title: &str, html: &str) -> String {
    let mut s = strip_html_comments(html);
    for tag in ["script", "style", "noscript"] {
        s = strip_tag_block_ci(&s, tag);
    }

    let mut out = String::with_capacity(s.len());
    let mut in_tag = false;
    let mut tag_buf = String::new();
    for ch in s.chars() {
        if ch == '<' {
            in_tag = true;
            tag_buf.clear();
        } else if ch == '>' && in_tag {
            in_tag = false;
            let trimmed = tag_buf.trim().to_ascii_lowercase();
            let is_close = trimmed.starts_with('/');
            let name = trimmed
                .trim_start_matches('/')
                .split(|c: char| c.is_ascii_whitespace() || c == '/')
                .next()
                .unwrap_or("");
            match name {
                "br" => out.push('\n'),
                "hr" => out.push_str("\n\n---\n\n"),
                "h1" if !is_close => out.push_str("\n\n# "),
                "h2" if !is_close => out.push_str("\n\n## "),
                "h3" if !is_close => out.push_str("\n\n### "),
                "h4" | "h5" | "h6" if !is_close => out.push_str("\n\n#### "),
                "li" if !is_close => out.push_str("\n- "),
                "p" | "div" | "section" | "article" | "header" | "footer" | "tr" | "h1" | "h2"
                | "h3" | "h4" | "h5" | "h6" | "ul" | "ol" | "table" | "blockquote" => {
                    out.push_str("\n\n");
                }
                "td" | "th" if !is_close => out.push(' '),
                _ => {}
            }
        } else if in_tag {
            tag_buf.push(ch);
        } else {
            out.push(ch);
        }
    }

    let decoded = decode_html_entities(&out).replace("\r\n", "\n");
    let mut lines = Vec::new();
    let mut prev_blank = false;
    for raw_line in decoded.lines() {
        let line = raw_line.trim();
        if line.is_empty() {
            if !prev_blank && !lines.is_empty() {
                lines.push(String::new());
                prev_blank = true;
            }
        } else {
            lines.push(line.to_owned());
            prev_blank = false;
        }
    }
    let body = lines.join("\n").trim().to_owned();
    if body.is_empty() {
        format!("# {title}\n")
    } else if body.starts_with('#') {
        format!("{body}\n")
    } else {
        format!("# {title}\n\n{body}\n")
    }
}

fn is_unsafe_zip_entry_name(name: &str) -> bool {
    if name.is_empty() || name.contains('\0') {
        return true;
    }
    if name.starts_with('/') || name.starts_with('\\') {
        return true;
    }
    let bytes = name.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return true;
    }
    for seg in name.split(['/', '\\']) {
        if seg == ".." {
            return true;
        }
    }
    false
}

fn is_zip_entry_symlink(entry: &zip::read::ZipFile<'_, std::fs::File>) -> bool {
    if entry.is_symlink() {
        return true;
    }
    if let Some(mode) = entry.unix_mode()
        && (mode & 0o170000) == 0o120000
    {
        return true;
    }
    false
}

fn convert_zip_to_markdown(path: &Path) -> Result<ConvertedNote, String> {
    let file =
        std::fs::File::open(path).map_err(|e| format!("failed to open {}: {e}", path.display()))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| format!("failed to read ZIP {}: {e}", path.display()))?;

    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("archive");
    let title = stem.to_owned();
    let filename = http_client::sanitize_filename(&format!("{stem}.md"));

    let mut md = format!(
        "# {title}\n\nZIP archive inventory ({} entries).\n\n",
        archive.len()
    );
    md.push_str("| Entry | Size |\n| --- | --- |\n");

    let mut snippets = Vec::new();
    let mut truncated = false;
    for i in 0..archive.len() {
        if i >= MAX_ZIP_FILES {
            truncated = true;
            break;
        }
        let Ok(entry) = archive.by_index(i) else {
            continue;
        };
        if entry.is_dir() {
            continue;
        }
        let raw_name = entry.name().to_owned();
        if is_unsafe_zip_entry_name(&raw_name) || is_zip_entry_symlink(&entry) {
            md.push_str(&format!(
                "| {} (skipped: unsafe entry) | {} bytes |\n",
                escape_md_cell(&raw_name),
                entry.size()
            ));
            continue;
        }
        let size = entry.size();
        md.push_str(&format!(
            "| {} | {size} bytes |\n",
            escape_md_cell(&raw_name)
        ));

        let ext = extension_lower(Path::new(&raw_name));
        if snippets.len() < MAX_ZIP_INVENTORY_SNIPPETS
            && size > 0
            && size <= MAX_ZIP_SNIPPET_BYTES
            && matches!(
                ext.as_str(),
                "txt" | "md" | "markdown" | "csv" | "tsv" | "json"
            )
        {
            let mut buf = Vec::with_capacity(size as usize);
            if entry
                .take(MAX_ZIP_SNIPPET_BYTES)
                .read_to_end(&mut buf)
                .is_ok()
                && !buf.contains(&0)
            {
                let (decoded, _) = decode_text_bytes(&buf);
                let preview = decoded.replace("\r\n", "\n");
                let lang = match ext.as_str() {
                    "json" => "json",
                    "csv" => "csv",
                    "tsv" => "tsv",
                    "md" | "markdown" => "markdown",
                    _ => "text",
                };
                snippets.push(format!(
                    "## {}\n\n```{lang}\n{}\n```\n",
                    raw_name,
                    preview.trim_end()
                ));
            }
        }
    }

    if truncated {
        md.push_str(&format!(
            "\n> _Truncated: showing first {MAX_ZIP_FILES} entries._\n"
        ));
    }
    if !snippets.is_empty() {
        md.push_str("\n---\n\n");
        md.push_str(&snippets.join("\n"));
    }

    Ok(ConvertedNote {
        title,
        filename,
        markdown: md,
        source_mime: "application/zip".to_owned(),
        encoding: "archive".to_owned(),
        truncated,
    })
}

/// Safely convert a local text/tabular/HTML/JSON/ZIP file into a Markdown note.
pub fn convert_to_markdown(path: &Path) -> Result<ConvertedNote, String> {
    if path.is_dir() {
        return Err(format!(
            "cannot convert folder {} to Markdown; use Extract & Index instead",
            path.display()
        ));
    }
    let ext = extension_lower(path);
    if ext == "zip" {
        return convert_zip_to_markdown(path);
    }

    let bytes = read_bounded_bytes(path, MAX_CONVERT_READ_BYTES)?;
    if bytes.contains(&0) {
        return Err(format!(
            "cannot convert binary file {} to Markdown; use Extract & Index or Attach Original",
            path.display()
        ));
    }

    let (text, encoding) = decode_text_bytes(&bytes);
    let stem = path
        .file_stem()
        .and_then(|s| s.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or("note");
    let title = stem.to_owned();
    let filename = http_client::sanitize_filename(&format!("{stem}.md"));
    let source_mime = mime_for_path(path).to_owned();

    let (markdown, truncated) = match ext.as_str() {
        "csv" | "tsv" => csv_to_markdown(&title, &text, &ext),
        "json" => (json_to_markdown(&title, &text), false),
        "html" | "htm" => (html_to_markdown(&title, &text), false),
        _ => (text.replace("\r\n", "\n"), false),
    };

    Ok(ConvertedNote {
        title,
        filename,
        markdown,
        source_mime,
        encoding: encoding.to_owned(),
        truncated,
    })
}

/// Extract a ZIP archive safely into a fresh `0700` private subdirectory under `staging_root`.
///
/// Redirects predictable world-readable temp staging roots (such as `/tmp/escurel-send-to-staging`)
/// to a user-private `0700` cache directory, rejects zip-slip (`..`, absolute paths, Windows drive
/// prefixes, symlinks), and enforces [`MAX_ZIP_FILES`] across BOTH directory and file entries,
/// [`MAX_ZIP_DEPTH`], [`MAX_ZIP_TOTAL_BYTES`], and [`MAX_ZIP_ENTRY_BYTES`].
pub fn extract_zip_to_staging(zip_path: &Path, staging_root: &Path) -> Result<PathBuf, String> {
    if !zip_path.is_file() {
        return Err(format!("ZIP archive not found: {}", zip_path.display()));
    }
    let file = std::fs::File::open(zip_path)
        .map_err(|e| format!("failed to open ZIP {}: {e}", zip_path.display()))?;
    let mut archive = zip::ZipArchive::new(file)
        .map_err(|e| format!("invalid ZIP archive {}: {e}", zip_path.display()))?;

    if archive.len() > MAX_ZIP_FILES {
        return Err(format!(
            "ZIP archive exceeds maximum entry limit ({MAX_ZIP_FILES} entries)"
        ));
    }

    let guard = StagingDirGuard::create(staging_root)?;
    let mut entry_count = 0usize;
    let mut created_dirs: HashSet<PathBuf> = HashSet::new();
    let mut total_uncompressed = 0u64;

    for i in 0..archive.len() {
        entry_count += 1;
        if entry_count > MAX_ZIP_FILES {
            return Err(format!(
                "ZIP archive exceeds maximum entry limit ({MAX_ZIP_FILES} entries)"
            ));
        }

        let entry = archive
            .by_index(i)
            .map_err(|e| format!("failed to read ZIP entry #{i}: {e}"))?;
        let raw_name = entry.name().to_owned();

        if is_zip_entry_symlink(&entry) {
            return Err(format!("unsafe ZIP entry (symlink rejected): {raw_name}"));
        }
        if is_unsafe_zip_entry_name(&raw_name) {
            return Err(format!("unsafe ZIP entry path rejected: {raw_name}"));
        }
        let Some(rel_path) = entry.enclosed_name() else {
            return Err(format!("unsafe ZIP entry escapes staging root: {raw_name}"));
        };
        if rel_path
            .components()
            .any(|c| !matches!(c, Component::Normal(_) | Component::CurDir))
        {
            return Err(format!("unsafe ZIP entry path components: {raw_name}"));
        }
        let depth = rel_path
            .components()
            .filter(|c| matches!(c, Component::Normal(_)))
            .count();
        if depth > MAX_ZIP_DEPTH {
            return Err(format!(
                "ZIP entry {raw_name} exceeds maximum nesting depth ({MAX_ZIP_DEPTH})"
            ));
        }

        let dest = guard.path().join(&rel_path);
        if !dest.starts_with(guard.path()) {
            return Err(format!("unsafe ZIP entry escapes staging root: {raw_name}"));
        }

        // Track every directory level created (explicit or implicit) so crafted paths
        // cannot fan out into > MAX_ZIP_FILES directories either.
        let dir_target = if entry.is_dir() {
            Some(rel_path.as_path())
        } else {
            rel_path.parent().filter(|p| !p.as_os_str().is_empty())
        };
        if let Some(dir_rel) = dir_target {
            let mut acc = PathBuf::new();
            for comp in dir_rel.components() {
                if let Component::Normal(seg) = comp {
                    acc.push(seg);
                    created_dirs.insert(acc.clone());
                    if created_dirs.len() > MAX_ZIP_FILES {
                        return Err(format!(
                            "ZIP archive exceeds maximum directory limit ({MAX_ZIP_FILES} directories)"
                        ));
                    }
                }
            }
        }

        if entry.is_dir() {
            create_private_dir_all(&dest)?;
            continue;
        }

        let declared = entry.size();
        if declared > MAX_ZIP_ENTRY_BYTES {
            return Err(format!(
                "ZIP entry {raw_name} exceeds maximum per-file limit ({MAX_ZIP_ENTRY_BYTES} bytes)"
            ));
        }
        if total_uncompressed.saturating_add(declared) > MAX_ZIP_TOTAL_BYTES {
            return Err(format!(
                "ZIP archive exceeds maximum uncompressed size ({MAX_ZIP_TOTAL_BYTES} bytes)"
            ));
        }

        if let Some(parent) = dest.parent() {
            create_private_dir_all(parent)?;
        }
        if let Ok(meta) = std::fs::symlink_metadata(&dest)
            && meta.file_type().is_symlink()
        {
            return Err(format!("unsafe ZIP destination (symlink): {raw_name}"));
        }
        let mut open_opts = std::fs::OpenOptions::new();
        open_opts.write(true).create(true).truncate(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt as _;
            open_opts.mode(0o600);
        }
        let mut out_file = open_opts
            .open(&dest)
            .map_err(|e| format!("failed to create extracted file {}: {e}", dest.display()))?;
        let written = std::io::copy(
            &mut entry.take(MAX_ZIP_ENTRY_BYTES.saturating_add(1)),
            &mut out_file,
        )
        .map_err(|e| format!("failed to extract ZIP entry {raw_name}: {e}"))?;
        if written > MAX_ZIP_ENTRY_BYTES {
            return Err(format!(
                "ZIP entry {raw_name} exceeds maximum per-file limit ({MAX_ZIP_ENTRY_BYTES} bytes)"
            ));
        }
        total_uncompressed = total_uncompressed.saturating_add(written);
        if total_uncompressed > MAX_ZIP_TOTAL_BYTES {
            return Err(format!(
                "ZIP archive exceeds maximum uncompressed size ({MAX_ZIP_TOTAL_BYTES} bytes)"
            ));
        }
    }

    Ok(guard.disarm())
}

/// Compute `<data_dir>/os-sendto.disabled`.
#[must_use]
pub fn os_sendto_disabled_marker(data_dir: &Path) -> PathBuf {
    data_dir.join(OS_SENDTO_DISABLED_MARKER)
}

/// Return `true` when automatic OS Send-to installation is permitted.
#[must_use]
pub fn should_auto_install_os_sendto(data_dir: &Path) -> bool {
    !os_sendto_disabled_marker(data_dir).exists()
}

/// Return static UI metadata `(label, detail)` for the given OS name.
#[must_use]
pub fn os_sendto_metadata(os: &str) -> (&'static str, &'static str) {
    match os {
        "windows" => (
            "Windows Explorer 'Send to → Escurel'",
            "Right-click any file, folder, or ZIP in Explorer and choose Send to → Escurel.",
        ),
        "macos" => (
            "Finder 'Quick Actions → Send to Escurel'",
            "Right-click any item in Finder and choose Quick Actions → Send to Escurel (or Open With Escurel).",
        ),
        "linux" => (
            "File Manager 'Send to / Open With Escurel'",
            "Adds XDG Open With entry plus Nautilus and Dolphin right-click actions when available.",
        ),
        _ => (
            "OS Send to Escurel",
            "Use the native system Share Sheet on mobile devices.",
        ),
    }
}

/// Escape all PowerShell 5.1+ single-quoted string delimiters:
/// ASCII apostrophe (`'`) plus Unicode smart single quotes (`U+2018`–`U+201B`),
/// which PowerShell's `CharTraits.IsSingleQuote` treats identically to `'`.
fn escape_ps_single(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}' => {
                out.push(ch);
                out.push(ch);
            }
            '\0' => {}
            other => out.push(other),
        }
    }
    out
}

/// Encode a PowerShell script as UTF-16LE Base64 for `powershell -EncodedCommand`.
#[must_use]
pub fn encode_powershell_command(script: &str) -> String {
    let utf16le: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
    base64::engine::general_purpose::STANDARD.encode(utf16le)
}

fn escape_sh_single(value: &str) -> String {
    value.replace('\'', "'\"'\"'")
}

fn escape_xml(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn escape_desktop_exec_arg(value: &str) -> String {
    let mut out = String::with_capacity(value.len() + 2);
    out.push('"');
    for ch in value.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '$' => out.push_str("\\$"),
            '`' => out.push_str("\\`"),
            '%' => out.push_str("%%"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

/// Compute `<APPDATA>\Microsoft\Windows\SendTo\Escurel.lnk`.
#[must_use]
pub fn windows_sendto_shortcut_path(appdata: &Path) -> PathBuf {
    appdata
        .join("Microsoft")
        .join("Windows")
        .join("SendTo")
        .join("Escurel.lnk")
}

/// Build the PowerShell script used to create or update the Windows SendTo `.lnk` shortcut.
#[must_use]
pub fn build_powershell_shortcut_script(shortcut_path: &Path, exe_path: &Path) -> String {
    let lnk = escape_ps_single(&shortcut_path.to_string_lossy());
    let target = escape_ps_single(&exe_path.to_string_lossy());
    let work_dir = exe_path
        .parent()
        .map(|p| escape_ps_single(&p.to_string_lossy()))
        .unwrap_or_default();
    format!(
        "$ws = New-Object -ComObject WScript.Shell; \
         $s = $ws.CreateShortcut('{lnk}'); \
         $s.TargetPath = '{target}'; \
         $s.WorkingDirectory = '{work_dir}'; \
         $s.IconLocation = '{target},0'; \
         $s.Description = 'Send files to Escurel'; \
         $s.Save()"
    )
}

/// Compute `<home>/Library/Services/Send to Escurel.workflow`.
#[must_use]
pub fn macos_workflow_dir(home: &Path) -> PathBuf {
    home.join("Library")
        .join("Services")
        .join("Send to Escurel.workflow")
}

/// Build `Contents/Info.plist` for the macOS Finder Quick Action workflow.
#[must_use]
pub fn build_macos_workflow_info_plist() -> String {
    r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>NSServices</key>
	<array>
		<dict>
			<key>NSMenuItem</key>
			<dict>
				<key>default</key>
				<string>Send to Escurel</string>
			</dict>
			<key>NSMessage</key>
			<string>runWorkflowAsService</string>
			<key>NSSendFileTypes</key>
			<array>
				<string>public.item</string>
			</array>
		</dict>
	</array>
</dict>
</plist>
"#
    .to_owned()
}

fn macos_app_bundle_for_exe(exe_path: &Path) -> Option<PathBuf> {
    let macos_dir = exe_path.parent()?;
    if macos_dir.file_name().and_then(|n| n.to_str()) != Some("MacOS") {
        return None;
    }
    let contents_dir = macos_dir.parent()?;
    if contents_dir.file_name().and_then(|n| n.to_str()) != Some("Contents") {
        return None;
    }
    let app_dir = contents_dir.parent()?;
    if app_dir.extension().and_then(|e| e.to_str()) == Some("app") {
        Some(app_dir.to_path_buf())
    } else {
        None
    }
}

/// Build `Contents/document.wflow` for the macOS Finder Quick Action workflow.
#[must_use]
pub fn build_macos_workflow_document(exe_path: &Path) -> String {
    let shell_cmd = match macos_app_bundle_for_exe(exe_path) {
        Some(bundle) => format!(
            "open -a '{}' -- \"$@\"",
            escape_sh_single(&bundle.to_string_lossy())
        ),
        None => format!(
            "'{}' \"$@\" &",
            escape_sh_single(&exe_path.to_string_lossy())
        ),
    };
    let escaped_cmd = escape_xml(&shell_cmd);
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>AMApplicationBuild</key>
	<string>523</string>
	<key>AMApplicationVersion</key>
	<string>2.10</string>
	<key>AMDocumentVersion</key>
	<string>2</string>
	<key>actions</key>
	<array>
		<dict>
			<key>action</key>
			<dict>
				<key>AMActionVersion</key>
				<string>2.0.3</string>
				<key>AMParameterProperties</key>
				<dict>
					<key>COMMAND_STRING</key>
					<dict/>
					<key>CheckedForUserDefaultShell</key>
					<dict/>
					<key>inputMethod</key>
					<dict/>
					<key>shell</key>
					<dict/>
					<key>source</key>
					<dict/>
				</dict>
				<key>ActionBundlePath</key>
				<string>/System/Library/Automator/Run Shell Script.action</string>
				<key>ActionName</key>
				<string>Run Shell Script</string>
				<key>ActionParameters</key>
				<dict>
					<key>COMMAND_STRING</key>
					<string>{escaped_cmd}</string>
					<key>CheckedForUserDefaultShell</key>
					<true/>
					<key>inputMethod</key>
					<integer>1</integer>
					<key>shell</key>
					<string>/bin/sh</string>
					<key>source</key>
					<string></string>
				</dict>
				<key>BundleIdentifier</key>
				<string>com.apple.RunShellScript</string>
				<key>CFBundleVersion</key>
				<string>2.0.3</string>
				<key>CanShowSelectedItemsWhenRun</key>
				<false/>
				<key>CanShowWhenRun</key>
				<false/>
				<key>Category</key>
				<array>
					<string>AMCategoryUtilities</string>
				</array>
				<key>Class Name</key>
				<string>RunShellScriptAction</string>
				<key>InputUUID</key>
				<string>11111111-2222-3333-4444-555555555555</string>
				<key>Keywords</key>
				<array>
					<string>Shell</string>
					<string>Script</string>
				</array>
				<key>OutputUUID</key>
				<string>66666666-7777-8888-9999-000000000000</string>
				<key>UUID</key>
				<string>AAAAAAAA-BBBB-CCCC-DDDD-EEEEEEEEEEEE</string>
				<key>UnlocalizedApplications</key>
				<array>
					<string>Automator</string>
				</array>
			</dict>
		</dict>
	</array>
	<key>workflowMetaData</key>
	<dict>
		<key>serviceApplicationBundleID</key>
		<string></string>
		<key>serviceApplicationPath</key>
		<string></string>
		<key>serviceInputTypeIdentifier</key>
		<string>com.apple.Automator.fileSystemObject</string>
		<key>serviceOutputTypeIdentifier</key>
		<string>com.apple.Automator.nothing</string>
		<key>serviceProcessesInput</key>
		<integer>0</integer>
		<key>workflowTypeIdentifier</key>
		<string>com.apple.Automator.servicesMenu</string>
	</dict>
</dict>
</plist>
"#
    )
}

/// Compute the Linux XDG Open-With desktop entry path.
#[must_use]
pub fn linux_desktop_entry_path(xdg_data_home: &Path) -> PathBuf {
    xdg_data_home
        .join("applications")
        .join("escurel-send-to.desktop")
}

/// Compute the Linux Nautilus right-click script path.
#[must_use]
pub fn linux_nautilus_script_path(xdg_data_home: &Path) -> PathBuf {
    xdg_data_home
        .join("nautilus")
        .join("scripts")
        .join("Send to Escurel")
}

/// Compute the Linux KDE Dolphin KIO Service Menu path.
#[must_use]
pub fn linux_dolphin_servicemenu_path(xdg_data_home: &Path) -> PathBuf {
    xdg_data_home
        .join("kio")
        .join("servicemenus")
        .join("escurel-send-to.desktop")
}

/// Build the Linux XDG Open-With `.desktop` entry contents.
#[must_use]
pub fn build_linux_desktop_entry(exe_path: &Path) -> String {
    let exec = escape_desktop_exec_arg(&exe_path.to_string_lossy());
    format!(
        "[Desktop Entry]\n\
         Type=Application\n\
         Name=Send to Escurel\n\
         Comment=Send files, folders, or archives to Escurel\n\
         Exec={exec} %F\n\
         Terminal=false\n\
         NoDisplay=false\n\
         Categories=Utility;Office;\n\
         MimeType=application/pdf;application/vnd.openxmlformats-officedocument.wordprocessingml.document;application/vnd.openxmlformats-officedocument.spreadsheetml.sheet;application/vnd.openxmlformats-officedocument.presentationml.presentation;application/zip;text/csv;text/tab-separated-values;application/json;text/html;text/markdown;text/plain;image/png;image/jpeg;image/webp;audio/mpeg;audio/wav;audio/mp4;application/octet-stream;\n"
    )
}

/// Build the Linux Nautilus right-click POSIX shell script contents.
#[must_use]
pub fn build_linux_nautilus_script(exe_path: &Path) -> String {
    let escaped = escape_sh_single(&exe_path.to_string_lossy());
    format!("#!/bin/sh\nexec '{escaped}' \"$@\"\n")
}

/// Build the Linux KDE Dolphin KIO Service Menu `.desktop` contents.
#[must_use]
pub fn build_linux_dolphin_servicemenu(exe_path: &Path) -> String {
    let exec = escape_desktop_exec_arg(&exe_path.to_string_lossy());
    format!(
        "[Desktop Entry]\n\
         Type=Service\n\
         X-KDE-ServiceTypes=KonqPopupMenu/Plugin\n\
         MimeType=all/all;\n\
         Actions=SendToEscurel;\n\
         \n\
         [Desktop Action SendToEscurel]\n\
         Name=Send to Escurel\n\
         Exec={exec} %F\n"
    )
}

/// Install Linux desktop integration files under `xdg_data_home`.
pub fn install_linux_sendto_at(
    xdg_data_home: &Path,
    exe_path: &Path,
    has_nautilus: bool,
    has_dolphin: bool,
) -> Result<(), String> {
    let desktop_path = linux_desktop_entry_path(xdg_data_home);
    if let Some(parent) = desktop_path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|e| format!("failed to create applications dir: {e}"))?;
    }
    std::fs::write(&desktop_path, build_linux_desktop_entry(exe_path))
        .map_err(|e| format!("failed to write desktop entry: {e}"))?;

    if has_nautilus {
        let script_path = linux_nautilus_script_path(xdg_data_home);
        if let Some(parent) = script_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create Nautilus scripts dir: {e}"))?;
        }
        std::fs::write(&script_path, build_linux_nautilus_script(exe_path))
            .map_err(|e| format!("failed to write Nautilus script: {e}"))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&script_path, std::fs::Permissions::from_mode(0o755))
                .map_err(|e| format!("failed to chmod Nautilus script: {e}"))?;
        }
    }

    if has_dolphin {
        let dolphin_path = linux_dolphin_servicemenu_path(xdg_data_home);
        if let Some(parent) = dolphin_path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create Dolphin servicemenus dir: {e}"))?;
        }
        std::fs::write(&dolphin_path, build_linux_dolphin_servicemenu(exe_path))
            .map_err(|e| format!("failed to write Dolphin service menu: {e}"))?;
    }

    Ok(())
}

/// Remove Linux desktop integration files under `xdg_data_home`.
pub fn remove_linux_sendto_at(xdg_data_home: &Path) -> Result<(), String> {
    for path in [
        linux_desktop_entry_path(xdg_data_home),
        linux_nautilus_script_path(xdg_data_home),
        linux_dolphin_servicemenu_path(xdg_data_home),
    ] {
        if path.exists() {
            std::fs::remove_file(&path)
                .map_err(|e| format!("failed to remove {}: {e}", path.display()))?;
        }
    }
    Ok(())
}

/// Check whether Linux desktop integration is installed under `xdg_data_home`.
#[must_use]
pub fn is_linux_sendto_installed_at(xdg_data_home: &Path) -> bool {
    linux_desktop_entry_path(xdg_data_home).is_file()
}

#[cfg(target_os = "linux")]
fn command_on_path(name: &str) -> bool {
    std::env::var_os("PATH")
        .is_some_and(|paths| std::env::split_paths(&paths).any(|dir| dir.join(name).is_file()))
}

#[cfg(target_os = "linux")]
fn linux_xdg_data_home() -> Option<PathBuf> {
    std::env::var_os("XDG_DATA_HOME")
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME")
                .filter(|v| !v.is_empty())
                .map(|h| PathBuf::from(h).join(".local").join("share"))
        })
}

#[cfg(target_os = "linux")]
fn run_update_desktop_database(xdg_data_home: &Path) {
    let apps_dir = xdg_data_home.join("applications");
    let _ = std::process::Command::new("update-desktop-database")
        .arg(apps_dir)
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .status();
}

/// Check whether the current OS's "Send to Escurel" integration is installed.
#[must_use]
pub fn is_os_sendto_installed() -> bool {
    #[cfg(target_os = "windows")]
    {
        let Some(appdata) = std::env::var_os("APPDATA").filter(|v| !v.is_empty()) else {
            return false;
        };
        windows_sendto_shortcut_path(Path::new(&appdata)).is_file()
    }
    #[cfg(target_os = "macos")]
    {
        let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) else {
            return false;
        };
        let wf = macos_workflow_dir(Path::new(&home));
        wf.join("Contents").join("Info.plist").is_file()
    }
    #[cfg(target_os = "linux")]
    {
        let Some(xdg) = linux_xdg_data_home() else {
            return false;
        };
        is_linux_sendto_installed_at(&xdg)
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        false
    }
}

/// Build the unified [`OsSendToStatus`] for the current platform.
#[must_use]
pub fn os_sendto_status() -> OsSendToStatus {
    let os = crate::platform_os_name();
    let (label, detail) = os_sendto_metadata(os);
    OsSendToStatus {
        supported: cfg!(any(
            target_os = "windows",
            target_os = "macos",
            target_os = "linux"
        )),
        installed: is_os_sendto_installed(),
        os: os.to_owned(),
        label: label.to_owned(),
        detail: detail.to_owned(),
    }
}

/// Install the current OS's "Send to Escurel" integration.
pub fn install_os_sendto(exe_path: &Path) -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt as _;
        use std::process::Command;

        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        let appdata = std::env::var_os("APPDATA")
            .filter(|v| !v.is_empty())
            .ok_or_else(|| "APPDATA environment variable is not set".to_owned())?;
        let shortcut = windows_sendto_shortcut_path(Path::new(&appdata));
        if let Some(parent) = shortcut.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("failed to create SendTo directory: {e}"))?;
        }
        let script = build_powershell_shortcut_script(&shortcut, exe_path);
        let encoded = encode_powershell_command(&script);
        let output = Command::new("powershell")
            .args(["-NoProfile", "-NonInteractive", "-EncodedCommand", &encoded])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("failed to run PowerShell: {e}"))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!(
                "failed to create Windows SendTo shortcut: {}",
                stderr.trim()
            ));
        }
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        let home = std::env::var_os("HOME")
            .filter(|v| !v.is_empty())
            .ok_or_else(|| "HOME environment variable is not set".to_owned())?;
        let contents = macos_workflow_dir(Path::new(&home)).join("Contents");
        std::fs::create_dir_all(&contents)
            .map_err(|e| format!("failed to create Finder Quick Action directory: {e}"))?;
        std::fs::write(
            contents.join("Info.plist"),
            build_macos_workflow_info_plist(),
        )
        .map_err(|e| format!("failed to write Quick Action Info.plist: {e}"))?;
        std::fs::write(
            contents.join("document.wflow"),
            build_macos_workflow_document(exe_path),
        )
        .map_err(|e| format!("failed to write Quick Action document.wflow: {e}"))?;
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        let xdg = linux_xdg_data_home()
            .ok_or_else(|| "cannot resolve XDG_DATA_HOME or HOME".to_owned())?;
        let has_nautilus = xdg.join("nautilus").is_dir() || command_on_path("nautilus");
        let has_dolphin = xdg.join("kio").is_dir() || command_on_path("dolphin");
        install_linux_sendto_at(&xdg, exe_path, has_nautilus, has_dolphin)?;
        run_update_desktop_database(&xdg);
        Ok(())
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        let _ = exe_path;
        Err("OS Send-to integration is not supported on this platform".to_owned())
    }
}

/// Remove the current OS's "Send to Escurel" integration.
pub fn remove_os_sendto() -> Result<(), String> {
    #[cfg(target_os = "windows")]
    {
        let Some(appdata) = std::env::var_os("APPDATA").filter(|v| !v.is_empty()) else {
            return Ok(());
        };
        let shortcut = windows_sendto_shortcut_path(Path::new(&appdata));
        if shortcut.exists() {
            std::fs::remove_file(&shortcut)
                .map_err(|e| format!("failed to remove Windows SendTo shortcut: {e}"))?;
        }
        Ok(())
    }
    #[cfg(target_os = "macos")]
    {
        let Some(home) = std::env::var_os("HOME").filter(|v| !v.is_empty()) else {
            return Ok(());
        };
        let wf = macos_workflow_dir(Path::new(&home));
        if wf.exists() {
            std::fs::remove_dir_all(&wf)
                .map_err(|e| format!("failed to remove Finder Quick Action: {e}"))?;
        }
        Ok(())
    }
    #[cfg(target_os = "linux")]
    {
        let Some(xdg) = linux_xdg_data_home() else {
            return Ok(());
        };
        remove_linux_sendto_at(&xdg)?;
        run_update_desktop_database(&xdg);
        Ok(())
    }
    #[cfg(not(any(target_os = "windows", target_os = "macos", target_os = "linux")))]
    {
        Err("OS Send-to integration is not supported on this platform".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write as _;
    use tempfile::tempdir;
    use zip::write::SimpleFileOptions;

    fn make_zip(path: &Path, entries: &[(&str, &[u8])]) {
        let file = std::fs::File::create(path).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        let opts =
            SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
        for (name, content) in entries {
            writer.start_file(*name, opts).unwrap();
            writer.write_all(content).unwrap();
        }
        writer.finish().unwrap();
    }

    #[test]
    fn extract_launch_file_paths_skips_exe_flags_resolves_cwd_and_dedups() {
        let dir = tempdir().unwrap();
        let f1 = dir.path().join("report.pdf");
        let sub = dir.path().join("notes");
        std::fs::write(&f1, b"%PDF").unwrap();
        std::fs::create_dir_all(&sub).unwrap();

        let args = vec![
            "/usr/bin/escurel-desktop".to_owned(),
            "--minimized".to_owned(),
            "-v".to_owned(),
            "report.pdf".to_owned(),
            f1.to_string_lossy().into_owned(),
            "notes".to_owned(),
            "does-not-exist.txt".to_owned(),
        ];
        let found = extract_launch_file_paths(&args, Some(dir.path()));
        assert_eq!(found.len(), 2);
        assert_eq!(found[0], f1);
        assert_eq!(found[1], sub);
    }

    #[test]
    fn extract_file_paths_from_urls_decodes_spaces_and_umlauts() {
        let dir = tempdir().unwrap();
        let file = dir.path().join("Übersicht & Bericht.pdf");
        std::fs::write(&file, b"%PDF").unwrap();

        let raw_path = file.to_string_lossy().replace('\\', "/");
        let url_path = if raw_path.starts_with('/') {
            raw_path
        } else {
            format!("/{raw_path}")
        };
        let encoded: String = url_path
            .bytes()
            .map(|b| match b {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'/' | b':' | b'-' | b'_' | b'.' => {
                    (b as char).to_string()
                }
                other => format!("%{other:02X}"),
            })
            .collect();
        let url1 = format!("file://{encoded}");
        let url2 = format!("file://localhost{encoded}");
        let ignored = "https://example.com/report.pdf".to_owned();

        let found = extract_file_paths_from_urls(&[url1, url2, ignored]);
        assert_eq!(found, vec![file]);
    }

    #[test]
    fn inspect_paths_classifies_pdf_csv_audio_folder_and_zip() {
        let dir = tempdir().unwrap();
        let pdf = dir.path().join("spec.pdf");
        let csv = dir.path().join("data.csv");
        let audio = dir.path().join("memo.mp3");
        let folder = dir.path().join("bundle");
        let archive = dir.path().join("pack.zip");
        std::fs::write(&pdf, b"%PDF-1.7").unwrap();
        std::fs::write(&csv, b"a,b\n1,2\n").unwrap();
        std::fs::write(&audio, b"ID3").unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        make_zip(
            &archive,
            &[
                ("docs/a.pdf", b"%PDF"),
                ("docs/b.pdf", b"%PDF"),
                ("sheet.csv", b"x,y\n1,2\n"),
            ],
        );

        let inspected = inspect_paths(&[pdf, csv, audio, folder, archive]);
        assert_eq!(inspected.len(), 5);

        assert_eq!(inspected[0].kind, "file");
        assert_eq!(inspected[0].recommended_mode, "extract_index");
        assert_eq!(inspected[0].mime, "application/pdf");

        assert_eq!(inspected[1].kind, "file");
        assert_eq!(inspected[1].recommended_mode, "convert_markdown");
        assert_eq!(inspected[1].mime, "text/csv");

        assert_eq!(inspected[2].kind, "file");
        assert_eq!(inspected[2].recommended_mode, "attach_raw");
        assert_eq!(inspected[2].mime, "audio/mpeg");

        assert_eq!(inspected[3].kind, "folder");
        assert_eq!(inspected[3].recommended_mode, "extract_index");

        assert_eq!(inspected[4].kind, "zip");
        assert_eq!(inspected[4].recommended_mode, "extract_index");
        assert_eq!(inspected[4].zip_entry_count, Some(3));
        assert!(
            inspected[4]
                .zip_summary
                .as_deref()
                .unwrap_or("")
                .contains("3 files")
        );
    }

    #[test]
    fn convert_to_markdown_handles_german_semicolon_csv_quoted_csv_html_json_and_cp1252() {
        let dir = tempdir().unwrap();

        // 1. Semicolon German CSV with umlauts (UTF-8)
        let de_csv = dir.path().join("kunden.csv");
        std::fs::write(
            &de_csv,
            "Name;Stadt;Größe\nMüller GmbH;München;Groß\nBär AG;Düsseldorf;Straße\n",
        )
        .unwrap();
        let note = convert_to_markdown(&de_csv).unwrap();
        assert_eq!(note.encoding, "utf-8");
        assert!(note.markdown.contains("| Name | Stadt | Größe |"));
        assert!(note.markdown.contains("| Müller GmbH | München | Groß |"));
        assert!(note.markdown.contains("| Bär AG | Düsseldorf | Straße |"));

        // 2. Comma CSV with quoted cells containing commas and escaped quotes
        let q_csv = dir.path().join("quotes.csv");
        std::fs::write(
            &q_csv,
            "Title,Note\n\"Hello, \"\"World\"\"\",\"First | Second\"\n",
        )
        .unwrap();
        let q_note = convert_to_markdown(&q_csv).unwrap();
        assert!(q_note.markdown.contains("Hello, \"World\""));
        assert!(q_note.markdown.contains("First \\| Second"));

        // 3. CSV row cap truncation note
        let big_csv = dir.path().join("big.csv");
        let mut big = String::from("id,val\n");
        for i in 0..205 {
            big.push_str(&format!("{i},row-{i}\n"));
        }
        std::fs::write(&big_csv, big).unwrap();
        let big_note = convert_to_markdown(&big_csv).unwrap();
        assert!(big_note.truncated);
        assert!(big_note.markdown.contains("showing first 200 of 205"));

        // 4. HTML stripping & entity decoding
        let html = dir.path().join("page.html");
        std::fs::write(
            &html,
            "<html><head><style>body{color:red}</style><script>alert(1)</script></head>\
             <body><h1>Überblick &amp; Fazit</h1><p>Gr&ouml;&szlig;e: &#39;Gro&szlig;&#39; &lt;ok&gt;</p></body></html>",
        )
        .unwrap();
        let h_note = convert_to_markdown(&html).unwrap();
        assert!(!h_note.markdown.contains("alert(1)"));
        assert!(!h_note.markdown.contains("color:red"));
        assert!(h_note.markdown.contains("Überblick & Fazit"));
        assert!(h_note.markdown.contains("Größe: 'Groß' <ok>"));

        // 5. JSON pretty-print
        let json_path = dir.path().join("config.json");
        std::fs::write(&json_path, r#"{"alpha":1,"beta":["x","y"]}"#).unwrap();
        let j_note = convert_to_markdown(&json_path).unwrap();
        assert!(j_note.markdown.contains("```json"));
        assert!(j_note.markdown.contains("\"alpha\": 1"));

        // 6. Windows-1252 encoded text with ä ö ü ß and €
        let cp_path = dir.path().join("legacy.txt");
        let cp1252_bytes: Vec<u8> = b"Preis: 12 "
            .iter()
            .copied()
            .chain([
                0x80, b' ', b'f', 0xFC, b'r', b' ', 0xC4, b'p', b'f', b'e', b'l', b',', b' ', 0xD6,
                b'l', b' ', b'&', b' ', b'G', b'r', 0xF6, 0xDF, b'e',
            ])
            .collect();
        std::fs::write(&cp_path, &cp1252_bytes).unwrap();
        let cp_note = convert_to_markdown(&cp_path).unwrap();
        assert_eq!(cp_note.encoding, "windows-1252");
        assert!(
            cp_note
                .markdown
                .contains("Preis: 12 € für Äpfel, Öl & Größe")
        );

        // 7. ZIP inventory Markdown note with inline snippet
        let archive = dir.path().join("bundle.zip");
        make_zip(
            &archive,
            &[("readme.txt", b"Hello from ZIP"), ("scan.pdf", b"%PDF")],
        );
        let z_note = convert_to_markdown(&archive).unwrap();
        assert_eq!(z_note.encoding, "archive");
        assert!(z_note.markdown.contains("readme.txt"));
        assert!(z_note.markdown.contains("scan.pdf"));
        assert!(z_note.markdown.contains("Hello from ZIP"));
    }

    #[test]
    fn extract_zip_to_staging_allows_normal_and_rejects_zip_slip_and_file_cap() {
        let dir = tempdir().unwrap();
        let staging_root = dir.path().join("staging");

        // Normal ZIP
        let ok_zip = dir.path().join("ok.zip");
        make_zip(
            &ok_zip,
            &[("sub/hello.txt", b"world"), ("readme.md", b"# Hi")],
        );
        let extracted = extract_zip_to_staging(&ok_zip, &staging_root).unwrap();
        assert_eq!(
            std::fs::read_to_string(extracted.join("sub/hello.txt")).unwrap(),
            "world"
        );
        assert_eq!(
            std::fs::read_to_string(extracted.join("readme.md")).unwrap(),
            "# Hi"
        );
        {
            let _guard = StagingDirGuard::wrap(extracted.clone());
        }
        assert!(!extracted.exists(), "StagingDirGuard must clean up on drop");

        // Zip-slip entry rejected
        let evil_zip = dir.path().join("evil.zip");
        make_zip(&evil_zip, &[("../evil.txt", b"pwned")]);
        let err = extract_zip_to_staging(&evil_zip, &staging_root).unwrap_err();
        assert!(
            err.to_ascii_lowercase().contains("unsafe")
                || err.to_ascii_lowercase().contains("escape")
                || err.to_ascii_lowercase().contains("path")
        );
        assert!(!dir.path().join("evil.txt").exists());

        // Windows drive prefix rejected
        let win_zip = dir.path().join("win.zip");
        make_zip(&win_zip, &[("C:\\Windows\\evil.txt", b"pwned")]);
        assert!(extract_zip_to_staging(&win_zip, &staging_root).is_err());

        // File count cap (> 250 files) rejected
        let many_zip = dir.path().join("many.zip");
        let file = std::fs::File::create(&many_zip).unwrap();
        let mut writer = zip::ZipWriter::new(file);
        let opts = SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
        for i in 0..=MAX_ZIP_FILES {
            writer.start_file(format!("f{i}.txt"), opts).unwrap();
            writer.write_all(b"x").unwrap();
        }
        writer.finish().unwrap();
        let cap_err = extract_zip_to_staging(&many_zip, &staging_root).unwrap_err();
        assert!(cap_err.contains("250"));
    }

    #[test]
    fn windows_sendto_shortcut_and_marker_paths() {
        let appdata = Path::new(r"C:\Users\Alice\AppData\Roaming");
        let shortcut = windows_sendto_shortcut_path(appdata);
        let rendered = shortcut.to_string_lossy().replace('\\', "/");
        assert!(rendered.ends_with("Microsoft/Windows/SendTo/Escurel.lnk"));

        let data_dir = tempdir().unwrap();
        let marker = os_sendto_disabled_marker(data_dir.path());
        assert_eq!(marker.file_name().unwrap(), OS_SENDTO_DISABLED_MARKER);
        assert!(should_auto_install_os_sendto(data_dir.path()));
        std::fs::write(&marker, b"1").unwrap();
        assert!(!should_auto_install_os_sendto(data_dir.path()));

        let script = build_powershell_shortcut_script(
            Path::new(r"C:\Users\O'Brien\AppData\Roaming\Microsoft\Windows\SendTo\Escurel.lnk"),
            Path::new(r"C:\Program Files\Escurel\escurel-desktop.exe"),
        );
        assert!(script.contains("WScript.Shell"));
        assert!(script.contains("CreateShortcut"));
        assert!(script.contains("O''Brien"));
        assert!(script.contains("Send files to Escurel"));

        let (label, _) = os_sendto_metadata("windows");
        assert_eq!(label, "Windows Explorer 'Send to → Escurel'");
    }

    #[test]
    fn macos_workflow_generators_escape_xml_and_shell_quotes() {
        let home = Path::new("/Users/alice");
        assert_eq!(
            macos_workflow_dir(home),
            PathBuf::from("/Users/alice/Library/Services/Send to Escurel.workflow")
        );

        let info = build_macos_workflow_info_plist();
        assert!(info.contains("NSServices"));
        assert!(info.contains("public.item"));
        assert!(info.contains("Send to Escurel"));

        let bundle_exe =
            Path::new("/Applications/Escurel & Co's.app/Contents/MacOS/escurel-desktop");
        let doc = build_macos_workflow_document(bundle_exe);
        assert!(doc.contains("open -a"));
        assert!(doc.contains("&amp;"));
        assert!(doc.contains("'\"'\"'"));
        assert!(doc.contains("Escurel &amp; Co"));

        let raw_exe = Path::new("/usr/local/bin/escurel-desktop");
        let raw_doc = build_macos_workflow_document(raw_exe);
        assert!(raw_doc.contains("'/usr/local/bin/escurel-desktop'"));
        assert!(raw_doc.contains("\"$@\""));

        let (label, _) = os_sendto_metadata("macos");
        assert_eq!(label, "Finder 'Quick Actions → Send to Escurel'");
    }

    #[test]
    fn linux_sendto_install_status_and_remove_round_trip() {
        let dir = tempdir().unwrap();
        let xdg = dir.path().join("share");
        let exe = Path::new("/opt/escurel/escurel desktop");

        assert!(!is_linux_sendto_installed_at(&xdg));
        install_linux_sendto_at(&xdg, exe, true, true).unwrap();
        assert!(is_linux_sendto_installed_at(&xdg));

        let desktop = std::fs::read_to_string(linux_desktop_entry_path(&xdg)).unwrap();
        assert!(desktop.contains("Name=Send to Escurel"));
        assert!(desktop.contains("Type=Application"));
        assert!(desktop.contains("application/pdf"));
        assert!(desktop.contains("application/zip"));
        assert!(desktop.contains("text/csv"));
        assert!(desktop.contains("%F"));

        let nautilus_path = linux_nautilus_script_path(&xdg);
        let nautilus = std::fs::read_to_string(&nautilus_path).unwrap();
        assert!(nautilus.starts_with("#!/bin/sh\n"));
        assert!(nautilus.contains("'/opt/escurel/escurel desktop'"));
        assert!(nautilus.contains("\"$@\""));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            let mode = std::fs::metadata(&nautilus_path)
                .unwrap()
                .permissions()
                .mode()
                & 0o777;
            assert_eq!(mode, 0o755);
        }

        let dolphin = std::fs::read_to_string(linux_dolphin_servicemenu_path(&xdg)).unwrap();
        assert!(dolphin.contains("X-KDE-ServiceTypes=KonqPopupMenu/Plugin"));
        assert!(dolphin.contains("Actions=SendToEscurel;"));
        assert!(dolphin.contains("MimeType=all/all;"));

        remove_linux_sendto_at(&xdg).unwrap();
        assert!(!is_linux_sendto_installed_at(&xdg));
        assert!(!linux_desktop_entry_path(&xdg).exists());
        assert!(!nautilus_path.exists());
        assert!(!linux_dolphin_servicemenu_path(&xdg).exists());

        let (label, _) = os_sendto_metadata("linux");
        assert_eq!(label, "File Manager 'Send to / Open With Escurel'");
    }

    fn parse_ps51_single_quoted_literals(script: &str) -> Result<Vec<String>, String> {
        fn is_ps_single_quote(ch: char) -> bool {
            matches!(ch, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}')
        }
        let chars: Vec<char> = script.chars().collect();
        let mut i = 0;
        let mut literals = Vec::new();
        while i < chars.len() {
            if is_ps_single_quote(chars[i]) {
                i += 1;
                let mut buf = String::new();
                let mut closed = false;
                while i < chars.len() {
                    if is_ps_single_quote(chars[i]) {
                        if i + 1 < chars.len() && is_ps_single_quote(chars[i + 1]) {
                            buf.push(chars[i + 1]);
                            i += 2;
                            continue;
                        }
                        closed = true;
                        i += 1;
                        break;
                    }
                    buf.push(chars[i]);
                    i += 1;
                }
                if !closed {
                    return Err("unterminated single-quoted string".to_owned());
                }
                literals.push(buf);
            } else {
                i += 1;
            }
        }
        Ok(literals)
    }

    #[test]
    fn p2_33_escape_ps_single_neutralizes_powershell_51_curly_quotes() {
        for (label, quote) in [
            ("ascii", '\''),
            ("left_curly", '\u{2018}'),
            ("right_curly", '\u{2019}'),
            ("low9_curly", '\u{201A}'),
            ("high_rev9_curly", '\u{201B}'),
        ] {
            let shortcut_str = format!(
                r"C:\Users\O{quote}; Start-Process calc; #\AppData\Roaming\Microsoft\Windows\SendTo\Escurel.lnk"
            );
            let exe_str = format!(r"C:\Program Files\O{quote}Brien\escurel-desktop.exe");
            let exe_path = Path::new(&exe_str);
            let work_dir_str = exe_path
                .parent()
                .map(|p| p.to_string_lossy().into_owned())
                .unwrap_or_default();
            let script = build_powershell_shortcut_script(Path::new(&shortcut_str), exe_path);
            let literals = parse_ps51_single_quoted_literals(&script).unwrap_or_else(|e| {
                panic!("PowerShell 5.1 parse failed for {label}: {e}\nscript: {script}")
            });
            assert_eq!(
                literals,
                vec![
                    shortcut_str.clone(),
                    exe_str.clone(),
                    work_dir_str.clone(),
                    format!("{exe_str},0"),
                    "Send files to Escurel".to_owned(),
                ],
                "curly quote {label} broke out of PowerShell 5.1 single-quoted string: {script}"
            );
        }
    }

    #[test]
    fn p2_33_extract_zip_rejects_300_empty_dirs_and_mixed_entries_and_deep_nesting() {
        let dir = tempdir().unwrap();
        let staging_root = dir.path().join("staging");

        // 1. 300 empty directory entries must be rejected cleanly before creating >250 dirs.
        let dirs_zip = dir.path().join("empty_dirs.zip");
        {
            let file = std::fs::File::create(&dirs_zip).unwrap();
            let mut writer = zip::ZipWriter::new(file);
            let opts =
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            for i in 0..300 {
                writer.add_directory(format!("dir_{i:03}/"), opts).unwrap();
            }
            writer.finish().unwrap();
        }
        let err = extract_zip_to_staging(&dirs_zip, &staging_root)
            .expect_err("300 empty directories must be rejected");
        assert!(
            err.contains("250"),
            "expected entry cap error mentioning 250, got: {err}"
        );
        if staging_root.exists() {
            let leftover: Vec<_> = std::fs::read_dir(&staging_root).unwrap().collect();
            assert!(
                leftover.is_empty(),
                "rejected ZIP must not leave staged directories behind"
            );
        }

        // 2. Mixed 150 directories + 101 files = 251 entries must be rejected.
        let mixed_zip = dir.path().join("mixed_251.zip");
        {
            let file = std::fs::File::create(&mixed_zip).unwrap();
            let mut writer = zip::ZipWriter::new(file);
            let opts =
                SimpleFileOptions::default().compression_method(zip::CompressionMethod::Stored);
            for i in 0..150 {
                writer.add_directory(format!("d{i}/"), opts).unwrap();
            }
            for i in 0..101 {
                writer.start_file(format!("f{i}.txt"), opts).unwrap();
                writer.write_all(b"a").unwrap();
            }
            writer.finish().unwrap();
        }
        let mixed_err = extract_zip_to_staging(&mixed_zip, &staging_root)
            .expect_err("150 dirs + 101 files must exceed 250 entry cap");
        assert!(mixed_err.contains("250"), "got: {mixed_err}");

        // 3. Deeply nested ZIP entry (> MAX_ZIP_DEPTH) must be rejected.
        let deep_zip = dir.path().join("deep.zip");
        let deep_path = (0..25)
            .map(|i| format!("d{i}"))
            .collect::<Vec<_>>()
            .join("/")
            + "/leaf.txt";
        make_zip(&deep_zip, &[(&deep_path, b"deep")]);
        let deep_err = extract_zip_to_staging(&deep_zip, &staging_root)
            .expect_err("deeply nested ZIP entry must be rejected");
        assert!(
            deep_err.to_ascii_lowercase().contains("depth"),
            "expected nesting depth error, got: {deep_err}"
        );
    }

    #[cfg(unix)]
    #[test]
    fn p2_33_extract_zip_hardens_staging_dir_0700_and_redirects_predictable_temp() {
        use std::os::unix::fs::PermissionsExt as _;

        let dir = tempdir().unwrap();
        let ok_zip = dir.path().join("ok.zip");
        make_zip(&ok_zip, &[("sub/secret.txt", b"confidential")]);

        // 1. Caller passing predictable temp staging root (like lib.rs does) is redirected
        //    to a user-private 0700 directory, NOT /tmp/escurel-send-to-staging.
        let predictable = std::env::temp_dir().join("escurel-send-to-staging");
        let extracted = extract_zip_to_staging(&ok_zip, &predictable).unwrap();
        let _cleanup = StagingDirGuard::wrap(extracted.clone());
        assert!(
            !extracted.starts_with(&predictable),
            "predictable temp dir {} must be redirected, got {}",
            predictable.display(),
            extracted.display()
        );
        assert!(
            !extracted.starts_with("/tmp/escurel-send-to-staging"),
            "must never stage under /tmp/escurel-send-to-staging: {}",
            extracted.display()
        );
        let parent = extracted.parent().expect("staging parent");
        let parent_mode = std::fs::metadata(parent).unwrap().permissions().mode() & 0o777;
        let dir_mode = std::fs::metadata(&extracted).unwrap().permissions().mode() & 0o777;
        assert_eq!(parent_mode, 0o700, "staging parent must be 0700");
        assert_eq!(dir_mode, 0o700, "staging extraction dir must be 0700");

        // 2. Symlinked staging root is refused.
        let real_target = dir.path().join("real-target");
        std::fs::create_dir(&real_target).unwrap();
        let symlink_root = dir.path().join("symlink-root");
        std::os::unix::fs::symlink(&real_target, &symlink_root).unwrap();
        let sym_err = StagingDirGuard::create(&symlink_root)
            .expect_err("symlink staging root must be refused");
        assert!(
            sym_err.to_ascii_lowercase().contains("symlink"),
            "expected symlink error, got: {sym_err}"
        );

        // 3. World-writable custom staging root (0777) is refused.
        let world_root = dir.path().join("world-root");
        std::fs::create_dir(&world_root).unwrap();
        std::fs::set_permissions(&world_root, std::fs::Permissions::from_mode(0o777)).unwrap();
        let world_err = StagingDirGuard::create(&world_root)
            .expect_err("world-writable staging root must be refused");
        assert!(
            world_err.to_ascii_lowercase().contains("world-writable")
                || world_err.to_ascii_lowercase().contains("permissions"),
            "expected world-writable error, got: {world_err}"
        );

        // 4. Extracted files inside staging dir have 0600 permissions.
        let extracted_file = extracted.join("sub/secret.txt");
        let file_mode = std::fs::metadata(&extracted_file)
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(file_mode, 0o600, "extracted file must be 0600");
    }

    #[test]
    fn p2_33_private_staging_root_and_encoded_powershell_command() {
        let linux_xdg = private_staging_root_for(TargetOs::Linux, &|k: &str| match k {
            "XDG_CACHE_HOME" => Some("/var/cache/alice".to_owned()),
            "HOME" => Some("/home/alice".to_owned()),
            _ => None,
        });
        assert_eq!(
            linux_xdg,
            PathBuf::from("/var/cache/alice/escurel/send-to-staging")
        );

        let linux_home = private_staging_root_for(TargetOs::Linux, &|k: &str| match k {
            "HOME" => Some("/home/alice".to_owned()),
            _ => None,
        });
        assert_eq!(
            linux_home,
            PathBuf::from("/home/alice/.cache/escurel/send-to-staging")
        );

        let macos = private_staging_root_for(TargetOs::MacOs, &|k: &str| match k {
            "HOME" => Some("/Users/alice".to_owned()),
            _ => None,
        });
        assert_eq!(
            macos,
            PathBuf::from("/Users/alice/Library/Caches/escurel/send-to-staging")
        );

        let windows = private_staging_root_for(TargetOs::Windows, &|k: &str| match k {
            "LOCALAPPDATA" => Some(r"C:\Users\Alice\AppData\Local".to_owned()),
            _ => None,
        });
        assert_eq!(
            windows,
            PathBuf::from(r"C:\Users\Alice\AppData\Local")
                .join("escurel")
                .join("cache")
                .join("send-to-staging")
        );

        // Verify UTF-16LE base64 round-trip for PowerShell -EncodedCommand with curly quotes.
        let sample = "Write-Output 'O\u{2019}\u{2019}Brien'";
        let encoded = encode_powershell_command(sample);
        let decoded_bytes = base64::engine::general_purpose::STANDARD
            .decode(&encoded)
            .expect("valid base64");
        assert_eq!(decoded_bytes.len() % 2, 0);
        let u16s: Vec<u16> = decoded_bytes
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        let decoded = String::from_utf16(&u16s).expect("valid utf-16le");
        assert_eq!(decoded, sample);
    }
}
