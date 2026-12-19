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

/// Sniff unambiguous magic bytes when no extension is available.
#[must_use]
pub fn sniff_mime_from_bytes(bytes: &[u8]) -> Option<&'static str> {
    if bytes.starts_with(b"%PDF-") {
        return Some(MIME_PDF);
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
}
