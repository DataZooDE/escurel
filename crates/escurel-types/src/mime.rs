//! Shared extension-to-MIME lookup, OOXML MIME constants, and byte-level
//! sniffing for document ingestion and local folder watching.

use std::path::Path;

pub const MIME_PDF: &str = "application/pdf";
pub const MIME_DOCX: &str =
    "application/vnd.openxmlformats-officedocument.wordprocessingml.document";
pub const MIME_PPTX: &str =
    "application/vnd.openxmlformats-officedocument.presentationml.presentation";
pub const MIME_XLSX: &str = "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet";
pub const MIME_MARKDOWN: &str = "text/markdown";
pub const MIME_TEXT: &str = "text/plain";
pub const MIME_CSV: &str = "text/csv";
pub const MIME_JSON: &str = "application/json";
pub const MIME_HTML: &str = "text/html";
pub const MIME_SVG: &str = "image/svg+xml";
pub const MIME_TSV: &str = "text/tab-separated-values";
pub const MIME_YAML: &str = "application/yaml";
pub const MIME_XML: &str = "application/xml";
pub const MIME_ZIP: &str = "application/zip";
pub const MIME_PNG: &str = "image/png";
pub const MIME_JPEG: &str = "image/jpeg";
pub const MIME_WEBP: &str = "image/webp";
pub const MIME_GIF: &str = "image/gif";
pub const MIME_MP3: &str = "audio/mpeg";
pub const MIME_WAV: &str = "audio/wav";
pub const MIME_M4A: &str = "audio/mp4";
pub const MIME_OGG: &str = "audio/ogg";

/// Human-readable list of supported extensions for error messages.
pub const SUPPORTED_EXTENSIONS_LABEL: &str =
    ".pdf, .docx, .pptx, .xlsx, .md, .markdown, .txt, .csv, .json";

/// Infer a canonical MIME type from a file extension (case-insensitive, with or without leading `.`).
#[must_use]
pub fn infer_mime_from_extension(ext: &str) -> Option<&'static str> {
    let normalized = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    match normalized.as_str() {
        "pdf" => Some(MIME_PDF),
        "docx" => Some(MIME_DOCX),
        "pptx" => Some(MIME_PPTX),
        "xlsx" => Some(MIME_XLSX),
        "md" | "markdown" => Some(MIME_MARKDOWN),
        "txt" => Some(MIME_TEXT),
        "csv" => Some(MIME_CSV),
        "json" => Some(MIME_JSON),
        _ => None,
    }
}

/// Infer a canonical MIME type from a file path's extension (case-insensitive).
#[must_use]
pub fn infer_mime_from_path(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?;
    infer_mime_from_extension(ext)
}

/// Infer an artifact MIME type from a file extension (case-insensitive, with or without leading `.`).
///
/// Delegates first to [`infer_mime_from_extension`], then maps web, markup, archive,
/// image, audio, and common source-code extensions.
#[must_use]
pub fn infer_artifact_mime_from_extension(ext: &str) -> Option<&'static str> {
    if let Some(core) = infer_mime_from_extension(ext) {
        return Some(core);
    }
    let normalized = ext.trim().trim_start_matches('.').to_ascii_lowercase();
    match normalized.as_str() {
        "html" | "htm" => Some(MIME_HTML),
        "svg" => Some(MIME_SVG),
        "tsv" => Some(MIME_TSV),
        "yaml" | "yml" => Some(MIME_YAML),
        "xml" => Some(MIME_XML),
        "zip" => Some(MIME_ZIP),
        "png" => Some(MIME_PNG),
        "jpg" | "jpeg" => Some(MIME_JPEG),
        "webp" => Some(MIME_WEBP),
        "gif" => Some(MIME_GIF),
        "mp3" => Some(MIME_MP3),
        "wav" => Some(MIME_WAV),
        "m4a" => Some(MIME_M4A),
        "ogg" => Some(MIME_OGG),
        "py" | "js" | "ts" | "tsx" | "jsx" | "rs" | "sql" | "sh" | "css" | "mmd" | "mermaid" => {
            Some(MIME_TEXT)
        }
        _ => None,
    }
}

/// Infer an artifact MIME type from a file path's extension (case-insensitive).
#[must_use]
pub fn infer_artifact_mime_from_path(path: &Path) -> Option<&'static str> {
    let ext = path.extension()?.to_str()?;
    infer_artifact_mime_from_extension(ext)
}

/// Strip `?query` and `#fragment` and extract the path basename (handling `/` and `\`).
fn uri_basename(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    let without_suffix = trimmed.split(['?', '#']).next()?;
    if without_suffix.ends_with(['/', '\\']) {
        return None;
    }
    let base = without_suffix
        .rsplit(['/', '\\'])
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())?;
    Some(base)
}

/// Infer an artifact MIME type from a URI or path string by stripping `?query`/`#fragment`
/// and inspecting the basename extension.
#[must_use]
pub fn infer_artifact_mime_from_uri(uri: &str) -> Option<&'static str> {
    let base = uri_basename(uri)?;
    let dot = base.rfind('.')?;
    if dot == 0 || dot + 1 >= base.len() {
        return None;
    }
    infer_artifact_mime_from_extension(&base[dot + 1..])
}

/// Derive a default document title from a raw filename, path, or URI by stripping
/// `?query`/`#fragment`, path directories, and the final extension.
#[must_use]
pub fn default_title_from_filename(raw: &str) -> Option<String> {
    let base = uri_basename(raw)?;
    let stem = match base.rfind('.') {
        Some(dot) if dot > 0 => &base[..dot],
        _ => base,
    };
    let trimmed = stem.trim();
    (!trimmed.is_empty()).then(|| trimmed.to_owned())
}

/// Sniff unambiguous magic bytes when no extension is available.
#[must_use]
pub fn sniff_mime_from_bytes(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"%PDF-") {
        return Some(MIME_PDF);
    }
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some(MIME_PNG);
    }
    if bytes.starts_with(b"\xff\xd8\xff") {
        return Some(MIME_JPEG);
    }
    if bytes.starts_with(b"PK\x03\x04") {
        return Some(MIME_ZIP);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn infer_mime_covers_all_supported_extensions_case_insensitively() {
        for (file, expected) in [
            ("report.pdf", MIME_PDF),
            ("REPORT.PDF", MIME_PDF),
            ("memo.docx", MIME_DOCX),
            ("deck.PPTX", MIME_PPTX),
            ("sheet.xlsx", MIME_XLSX),
            ("notes.md", MIME_MARKDOWN),
            ("readme.MARKDOWN", MIME_MARKDOWN),
            ("notes.txt", MIME_TEXT),
            ("data.csv", MIME_CSV),
            ("config.json", MIME_JSON),
        ] {
            assert_eq!(infer_mime_from_path(Path::new(file)), Some(expected));
        }
        assert_eq!(infer_mime_from_path(Path::new("photo.png")), None);
        assert_eq!(infer_mime_from_path(Path::new(".gitignore")), None);
        assert_eq!(infer_mime_from_path(Path::new("noext")), None);
        assert_eq!(infer_mime_from_extension(".DOCX"), Some(MIME_DOCX));
    }

    #[test]
    fn sniff_mime_detects_pdf_magic_header() {
        assert_eq!(sniff_mime_from_bytes(b"%PDF-1.7\n..."), Some(MIME_PDF));
        assert_eq!(sniff_mime_from_bytes(b"plain text"), None);
    }

    #[test]
    fn sniff_mime_detects_png_jpeg_and_zip_magic_headers() {
        assert_eq!(
            sniff_mime_from_bytes(b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR"),
            Some(MIME_PNG)
        );
        assert_eq!(
            sniff_mime_from_bytes(b"\xff\xd8\xff\xe0\x00\x10JFIF"),
            Some(MIME_JPEG)
        );
        assert_eq!(
            sniff_mime_from_bytes(b"PK\x03\x04\x14\x00\x00\x00"),
            Some(MIME_ZIP)
        );
        assert_eq!(sniff_mime_from_bytes(b"plain text"), None);
    }

    #[test]
    fn infer_artifact_mime_covers_documents_media_archives_and_source() {
        for (file, expected) in [
            ("report.pdf", MIME_PDF),
            ("memo.docx", MIME_DOCX),
            ("deck.pptx", MIME_PPTX),
            ("sheet.xlsx", MIME_XLSX),
            ("notes.md", MIME_MARKDOWN),
            ("notes.txt", MIME_TEXT),
            ("data.csv", MIME_CSV),
            ("config.json", MIME_JSON),
            ("index.html", MIME_HTML),
            ("page.HTM", MIME_HTML),
            ("diagram.svg", MIME_SVG),
            ("table.tsv", MIME_TSV),
            ("cfg.yaml", MIME_YAML),
            ("cfg.yml", MIME_YAML),
            ("feed.xml", MIME_XML),
            ("archive.zip", MIME_ZIP),
            ("photo.png", MIME_PNG),
            ("photo.jpg", MIME_JPEG),
            ("photo.JPEG", MIME_JPEG),
            ("photo.webp", MIME_WEBP),
            ("anim.gif", MIME_GIF),
            ("track.mp3", MIME_MP3),
            ("clip.wav", MIME_WAV),
            ("memo.m4a", MIME_M4A),
            ("voice.ogg", MIME_OGG),
            ("app.py", MIME_TEXT),
            ("app.js", MIME_TEXT),
            ("app.ts", MIME_TEXT),
            ("app.tsx", MIME_TEXT),
            ("app.jsx", MIME_TEXT),
            ("main.rs", MIME_TEXT),
            ("query.sql", MIME_TEXT),
            ("run.sh", MIME_TEXT),
            ("style.css", MIME_TEXT),
            ("chart.mmd", MIME_TEXT),
            ("chart.mermaid", MIME_TEXT),
        ] {
            assert_eq!(
                infer_artifact_mime_from_path(Path::new(file)),
                Some(expected),
                "path: {file}"
            );
        }
        assert_eq!(infer_artifact_mime_from_path(Path::new("photo.bin")), None);
        assert_eq!(infer_artifact_mime_from_path(Path::new(".gitignore")), None);
        assert_eq!(infer_artifact_mime_from_extension(".PNG"), Some(MIME_PNG));
        // Core infer_mime_from_path must remain unchanged.
        assert_eq!(infer_mime_from_path(Path::new("photo.png")), None);
    }

    #[test]
    fn infer_artifact_mime_from_uri_strips_query_and_fragment() {
        assert_eq!(
            infer_artifact_mime_from_uri("https://example.com/a/b/report.PDF?token=123#page=2"),
            Some(MIME_PDF)
        );
        assert_eq!(
            infer_artifact_mime_from_uri("s3://bucket/dir/image.png?X-Amz-Signature=abc"),
            Some(MIME_PNG)
        );
        assert_eq!(
            infer_artifact_mime_from_uri("https://example.com/dir/page.html#section"),
            Some(MIME_HTML)
        );
        assert_eq!(
            infer_artifact_mime_from_uri("https://example.com/dir/"),
            None
        );
        assert_eq!(
            infer_artifact_mime_from_uri("https://example.com/.gitignore?x=1"),
            None
        );
        assert_eq!(
            infer_artifact_mime_from_uri("https://example.com/noext"),
            None
        );
    }

    #[test]
    fn default_title_from_filename_strips_dirs_query_fragment_and_final_ext() {
        assert_eq!(
            default_title_from_filename("https://example.com/docs/q4-report.pdf?sig=x#p1"),
            Some("q4-report".to_owned())
        );
        assert_eq!(
            default_title_from_filename("C:\\Users\\docs\\archive.tar.gz"),
            Some("archive.tar".to_owned())
        );
        assert_eq!(
            default_title_from_filename("/tmp/notes.md"),
            Some("notes".to_owned())
        );
        assert_eq!(
            default_title_from_filename("noext"),
            Some("noext".to_owned())
        );
        assert_eq!(
            default_title_from_filename(".gitignore"),
            Some(".gitignore".to_owned())
        );
        assert_eq!(
            default_title_from_filename("  spaced title .txt?a=b  "),
            Some("spaced title".to_owned())
        );
        assert_eq!(default_title_from_filename(""), None);
        assert_eq!(default_title_from_filename("   "), None);
        assert_eq!(default_title_from_filename("https://example.com/"), None);
    }
}
