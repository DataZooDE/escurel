//! Shareable page export embedding rendered `anofox-visualization` SVGs.
//!
//! Two canonical sinks:
//! - [`export_page_html`]: standalone, zero-script HTML document with a strict
//!   CSP meta tag, HTML-escaped Markdown body, link-scheme allow-list
//!   (`https:`, `http:`, `mailto:`), native HTML `<table>` for pipe tables,
//!   inline Nidorel Light/Dark + `@media print` CSS, and re-validated base64
//!   SVG data URIs.
//! - [`export_page_markdown`]: Markdown body rewriting visible viz fences to
//!   collision-free, re-validated SVG assets inside `assets_rel_dir`.

use std::collections::HashSet;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;

use crate::viz::{RenderedVizBlock, VizTheme, is_viz_lang, validate_safe_svg};

const STRICT_HTML_CSP: &str = "default-src 'none'; img-src data:; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none';";
const SVG_DATA_URI_PREFIX: &str = "data:image/svg+xml;base64,";
const MAX_SLUG_LEN: usize = 48;

/// Output of [`export_page_markdown`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MarkdownExportBundle {
    pub markdown: String,
    /// `(filename, svg_bytes)` pairs relative to `assets_rel_dir`.
    pub assets: Vec<(String, Vec<u8>)>,
    /// `true` if any visible viz block failed to render or failed SVG re-validation.
    pub had_errors: bool,
}

/// Escape text/attribute content for HTML output.
fn escape_html(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(ch),
        }
    }
    out
}

/// Allow only `https://`, `http://`, and `mailto:` link targets.
fn is_allowed_link_scheme(url: &str) -> bool {
    let t = url.trim();
    if t.is_empty() || t.chars().any(char::is_control) {
        return false;
    }
    let low = t.to_ascii_lowercase();
    low.starts_with("https://") || low.starts_with("http://") || low.starts_with("mailto:")
}

/// Decode and strictly re-validate a `data:image/svg+xml;base64,...` URI.
fn decode_and_validate_svg_uri(uri: &str) -> Result<Vec<u8>, String> {
    let b64 = uri
        .trim()
        .strip_prefix(SVG_DATA_URI_PREFIX)
        .ok_or_else(|| "visualization src is not an SVG base64 data URI".to_owned())?;
    let bytes = BASE64
        .decode(b64.as_bytes())
        .map_err(|e| format!("invalid SVG base64 payload: {e}"))?;
    let svg =
        std::str::from_utf8(&bytes).map_err(|_| "SVG payload is not valid UTF-8".to_owned())?;
    validate_safe_svg(svg)?;
    Ok(bytes)
}

fn error_category_label(code: Option<&str>) -> &'static str {
    match code {
        Some("timeout") => "Timed out",
        Some("sandbox_blocked") => "Blocked by sandbox",
        Some("safety_rejected") => "Safety check failed",
        Some("setup_failed") => "Setup failed",
        _ => "SQL error",
    }
}

fn parse_fence_open(trimmed: &str) -> Option<(char, usize, &str)> {
    let ch = trimmed.chars().next()?;
    if ch != '`' && ch != '~' {
        return None;
    }
    let len = trimmed.chars().take_while(|&c| c == ch).count();
    if len < 3 {
        return None;
    }
    let info = trimmed[len..].trim();
    Some((ch, len, info))
}

fn is_setup_only_fence(inner: &[&str]) -> bool {
    let mut in_head = true;
    for line in inner {
        if !in_head {
            break;
        }
        let t = line.trim_start();
        if let Some(rest) = t.strip_prefix("#|") {
            if let Some((k, v)) = rest.split_once(':') {
                let val = v.trim().trim_matches(['"', '\'']);
                if k.trim().eq_ignore_ascii_case("include") && val.eq_ignore_ascii_case("false") {
                    return true;
                }
            }
            continue;
        }
        if t.is_empty() {
            continue;
        }
        in_head = false;
    }
    false
}

/// Match a visible fence position to a [`RenderedVizBlock`], preferring an unused
/// entry with matching `index`, else falling back to positional order when lengths align.
fn pick_rendered<'a>(
    rendered: &'a [RenderedVizBlock],
    used: &mut [bool],
    visible_idx: usize,
) -> Option<&'a RenderedVizBlock> {
    if let Some((pos, r)) = rendered
        .iter()
        .enumerate()
        .find(|(i, r)| !used[*i] && r.index == visible_idx)
    {
        used[pos] = true;
        return Some(r);
    }
    if let Some(r) = rendered.get(visible_idx)
        && !used[visible_idx]
        && r.index < visible_idx
    {
        used[visible_idx] = true;
        return Some(r);
    }
    None
}

fn sanitize_slug(label: &str) -> String {
    let mut out = String::new();
    let mut last_dash = false;
    for ch in label.chars() {
        let lower = ch.to_ascii_lowercase();
        if lower.is_ascii_alphanumeric() || lower == '_' {
            out.push(lower);
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    let trimmed = out.trim_matches(['-', '_']);
    let base = if trimmed.is_empty() { "viz" } else { trimmed };
    let truncated: String = base.chars().take(MAX_SLUG_LEN).collect();
    let final_slug = truncated.trim_end_matches(['-', '_']);
    if final_slug.is_empty() {
        "viz".to_owned()
    } else {
        final_slug.to_owned()
    }
}

fn unique_asset_filename(index: usize, label: &str, used_lower: &mut HashSet<String>) -> String {
    let slug = sanitize_slug(label);
    let mut candidate = format!("{index}-{slug}.svg");
    let mut suffix = 2usize;
    while !used_lower.insert(candidate.to_ascii_lowercase()) {
        candidate = format!("{index}-{slug}-{suffix}.svg");
        suffix += 1;
    }
    candidate
}

fn normalize_assets_rel_dir(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("assets_rel_dir must not be empty".to_owned());
    }
    if trimmed.contains('\0') || trimmed.contains('\\') {
        return Err("assets_rel_dir contains invalid characters".to_owned());
    }
    if trimmed.starts_with('/') {
        return Err("assets_rel_dir must be a relative path".to_owned());
    }
    // Reject Windows drive prefixes like "C:".
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err("assets_rel_dir must be a relative path".to_owned());
    }
    let mut parts = Vec::new();
    for seg in trimmed.split('/') {
        if seg.is_empty() || seg == "." {
            continue;
        }
        if seg == ".." {
            return Err("assets_rel_dir must not contain '..' traversal".to_owned());
        }
        parts.push(seg);
    }
    if parts.is_empty() {
        return Err("assets_rel_dir must name a relative subdirectory".to_owned());
    }
    Ok(parts.join("/"))
}

fn escape_md_alt(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '[' | ']' => ' ',
            '\r' | '\n' => ' ',
            other => other,
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn render_inline_html(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();
    // Precompute closing-delimiter indices so unmatched openers advance in O(n) total.
    let mut pos_bt = Vec::new();
    let mut pos_rb = Vec::new();
    let mut pos_rp = Vec::new();
    let mut pos_ds = Vec::new();
    let mut pos_st = Vec::new();
    for (idx, &ch) in chars.iter().enumerate() {
        match ch {
            '`' => pos_bt.push(idx),
            ']' => pos_rb.push(idx),
            ')' => pos_rp.push(idx),
            '*' => {
                pos_st.push(idx);
                if idx + 1 < n && chars[idx + 1] == '*' {
                    pos_ds.push(idx);
                }
            }
            _ => {}
        }
    }
    let mut c_bt = 0usize;
    let mut c_rb = 0usize;
    let mut c_rp = 0usize;
    let mut c_ds = 0usize;
    let mut c_st = 0usize;

    let mut i = 0;
    while i < n {
        // Inline code: `...`
        if chars[i] == '`' {
            while c_bt < pos_bt.len() && pos_bt[c_bt] <= i {
                c_bt += 1;
            }
            if let Some(&end) = pos_bt.get(c_bt) {
                let code: String = chars[i + 1..end].iter().collect();
                out.push_str("<code>");
                out.push_str(&escape_html(&code));
                out.push_str("</code>");
                i = end + 1;
                continue;
            }
        }
        // Links: [label](url)
        if chars[i] == '[' {
            while c_rb < pos_rb.len() && pos_rb[c_rb] <= i {
                c_rb += 1;
            }
            if let Some(&close_br) = pos_rb.get(c_rb) {
                let after_br = close_br + 1;
                if after_br < n && chars[after_br] == '(' {
                    while c_rp < pos_rp.len() && pos_rp[c_rp] <= after_br {
                        c_rp += 1;
                    }
                    if let Some(&close_paren) = pos_rp.get(c_rp) {
                        let label: String = chars[i + 1..close_br].iter().collect();
                        let url: String = chars[after_br + 1..close_paren].iter().collect();
                        let url_trimmed = url.trim();
                        if is_allowed_link_scheme(url_trimmed) {
                            out.push_str(r#"<a href=""#);
                            out.push_str(&escape_html(url_trimmed));
                            out.push_str(r#"" rel="noopener noreferrer">"#);
                            out.push_str(&escape_html(&label));
                            out.push_str("</a>");
                        } else {
                            out.push_str(&escape_html(&label));
                        }
                        i = close_paren + 1;
                        continue;
                    }
                }
            }
        }
        // Bold: **...**
        if i + 1 < n && chars[i] == '*' && chars[i + 1] == '*' {
            while c_ds < pos_ds.len() && pos_ds[c_ds] < i + 2 {
                c_ds += 1;
            }
            if let Some(&end) = pos_ds.get(c_ds) {
                let inner: String = chars[i + 2..end].iter().collect();
                out.push_str("<strong>");
                out.push_str(&escape_html(&inner));
                out.push_str("</strong>");
                i = end + 2;
                continue;
            }
        }
        // Italic: *...*
        if chars[i] == '*' && i + 1 < n && chars[i + 1] != ' ' {
            while c_st < pos_st.len() && pos_st[c_st] <= i {
                c_st += 1;
            }
            if let Some(&end) = pos_st.get(c_st)
                && end > i + 1
            {
                let inner: String = chars[i + 1..end].iter().collect();
                out.push_str("<em>");
                out.push_str(&escape_html(&inner));
                out.push_str("</em>");
                i = end + 1;
                continue;
            }
        }
        let mut buf = [0u8; 4];
        out.push_str(&escape_html(chars[i].encode_utf8(&mut buf)));
        i += 1;
    }
    out
}

fn sanitize_md_callout_label(label: &str) -> String {
    label
        .chars()
        .map(|c| match c {
            '\r' | '\n' | '\t' => ' ',
            '*' | '_' | '[' | ']' | '<' | '>' => ' ',
            other => other,
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn format_md_error_callout(label: &str, badge: Option<&str>, detail: &str) -> String {
    let clean_label = sanitize_md_callout_label(label);
    let head = match badge {
        Some(b) => format!("**Visualization error ({clean_label} [{b}])**"),
        None => format!("**Visualization error ({clean_label})**"),
    };
    let normalized = detail.replace("\r\n", "\n").replace('\r', "\n");
    let mut lines = normalized.split('\n');
    let first = lines.next().unwrap_or("");
    let mut out = format!("> {head}: {first}");
    for extra in lines {
        out.push_str("\n> ");
        out.push_str(extra);
    }
    out
}

fn split_table_row(line: &str) -> Vec<String> {
    let t = line.trim();
    let inner = t.strip_prefix('|').unwrap_or(t);
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    inner.split('|').map(|c| c.trim().to_owned()).collect()
}

fn is_table_separator(line: &str) -> bool {
    let cells = split_table_row(line);
    !cells.is_empty()
        && cells.iter().all(|c| {
            let s = c.trim();
            !s.is_empty()
                && s.chars().all(|ch| ch == '-' || ch == ':' || ch == ' ')
                && s.contains('-')
        })
}

fn is_hr(line: &str) -> bool {
    let t = line.trim();
    let chars: Vec<char> = t.chars().filter(|c| !c.is_whitespace()).collect();
    chars.len() >= 3
        && (chars.iter().all(|&c| c == '-')
            || chars.iter().all(|&c| c == '*')
            || chars.iter().all(|&c| c == '_'))
}

fn render_viz_figure_html(block: Option<&RenderedVizBlock>, fallback_label: &str) -> String {
    let Some(r) = block else {
        return format!(
            r#"<figure class="anofox-viz-error" role="alert"><div class="viz-err-head"><span class="viz-err-badge">Missing</span> <strong>{}</strong></div><p>Visualization was not rendered.</p></figure>"#,
            escape_html(fallback_label)
        );
    };
    if let Some(err) = &r.error {
        let badge = error_category_label(r.error_code.as_deref());
        return format!(
            r#"<figure class="anofox-viz-error" role="alert"><div class="viz-err-head"><span class="viz-err-badge">{}</span> <strong>{}</strong></div><p>{}</p></figure>"#,
            escape_html(badge),
            escape_html(&r.label),
            escape_html(err)
        );
    }
    let Some(src) = r.src.as_deref() else {
        return format!(
            r#"<figure class="anofox-viz-error" role="alert"><div class="viz-err-head"><span class="viz-err-badge">Missing</span> <strong>{}</strong></div><p>Visualization produced no image.</p></figure>"#,
            escape_html(&r.label)
        );
    };
    let svg_bytes = match decode_and_validate_svg_uri(src) {
        Ok(b) => b,
        Err(why) => {
            return format!(
                r#"<figure class="anofox-viz-error" role="alert"><div class="viz-err-head"><span class="viz-err-badge">Safety check failed</span> <strong>{}</strong></div><p>{}</p></figure>"#,
                escape_html(&r.label),
                escape_html(&why)
            );
        }
    };
    let clean_uri = format!("{SVG_DATA_URI_PREFIX}{}", BASE64.encode(&svg_bytes));
    let alt = r
        .alt
        .as_deref()
        .or(r.caption.as_deref())
        .unwrap_or(&r.label);
    let kind_class = match r.kind.as_str() {
        "dashboard" | "table" => "anofox-viz anofox-viz-tall",
        _ => "anofox-viz",
    };
    let mut html = format!(r#"<figure class="{kind_class}">"#);
    if !r.active_filters.is_empty() {
        html.push_str(r#"<div class="viz-filters" aria-label="Active default filters"><span class="viz-filters-label">Defaults:</span>"#);
        for f in &r.active_filters {
            html.push_str(&format!(
                r#"<span class="viz-filter-pill">{} = {}</span>"#,
                escape_html(&f.name),
                escape_html(&f.value)
            ));
        }
        html.push_str("</div>");
    }
    html.push_str(&format!(
        r#"<img src="{clean_uri}" alt="{}">"#,
        escape_html(alt)
    ));
    if r.caption.is_some() || r.truncated == Some(true) {
        html.push_str("<figcaption>");
        if let Some(cap) = &r.caption {
            html.push_str(&escape_html(cap));
        }
        if r.truncated == Some(true) {
            html.push_str(r#" <span class="viz-truncated">Data truncated</span>"#);
        }
        html.push_str("</figcaption>");
    }
    if let Some(summary) = &r.text_summary
        && !summary.trim().is_empty()
    {
        html.push_str(&format!(
            r#"<details class="viz-a11y-summary"><summary>Data &amp; description</summary><p>{}</p></details>"#,
            escape_html(summary)
        ));
    }
    html.push_str("</figure>");
    html
}

const EXPORT_CSS: &str = r#"
:root {
  color-scheme: light;
  --bg: #ffffff;
  --surface: #f8fafc;
  --border: #e2e8f0;
  --fg: #0f172a;
  --muted: #475569;
  --accent: #0d7377;
  --err-bg: #fef2f2;
  --err-border: #dc2626;
  --err-fg: #991b1b;
  --warn-bg: #fffbeb;
  --warn-fg: #92400e;
}
:root[data-theme="dark"] {
  color-scheme: dark;
  --bg: #0f172a;
  --surface: #1e293b;
  --border: #334155;
  --fg: #f1f5f9;
  --muted: #94a3b8;
  --accent: #2dd4bf;
  --err-bg: #450a0a;
  --err-border: #f87171;
  --err-fg: #fecaca;
  --warn-bg: #451a03;
  --warn-fg: #fde68a;
}
* { box-sizing: border-box; }
body {
  margin: 0 auto;
  max-width: 960px;
  padding: 2rem 1.25rem;
  font-family: system-ui, -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
  line-height: 1.55;
  background: var(--bg);
  color: var(--fg);
}
h1, h2, h3, h4, h5, h6 { line-height: 1.25; margin: 1.5em 0 0.5em; }
p, ul, ol, blockquote, pre { margin: 0.75em 0; }
a { color: var(--accent); }
code {
  font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace;
  font-size: 0.9em;
  background: var(--surface);
  padding: 0.1em 0.35em;
  border-radius: 4px;
}
pre {
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: 8px;
  padding: 0.85rem 1rem;
  overflow-x: auto;
}
pre code { background: none; padding: 0; }
blockquote {
  margin-left: 0;
  padding: 0.25rem 1rem;
  border-left: 3px solid var(--border);
  color: var(--muted);
}
.md-table-wrap { overflow-x: auto; margin: 1rem 0; }
table { border-collapse: collapse; width: 100%; font-size: 0.92rem; }
th, td { border: 1px solid var(--border); padding: 0.45rem 0.65rem; text-align: left; }
th { background: var(--surface); font-weight: 600; }
figure.anofox-viz {
  margin: 1.25rem 0;
  padding: 0.75rem;
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: 10px;
}
figure.anofox-viz img { display: block; width: 100%; height: auto; }
figure.anofox-viz figcaption { margin-top: 0.5rem; font-size: 0.86rem; color: var(--muted); }
.viz-filters { display: flex; flex-wrap: wrap; gap: 0.35rem; margin-bottom: 0.5rem; font-size: 0.78rem; color: var(--muted); }
.viz-filter-pill { border: 1px solid var(--border); border-radius: 999px; padding: 0.1rem 0.55rem; background: var(--bg); }
.viz-truncated { display: inline-block; margin-left: 0.4rem; padding: 0.1rem 0.45rem; border-radius: 4px; background: var(--warn-bg); color: var(--warn-fg); font-size: 0.75rem; font-weight: 600; }
.viz-a11y-summary { margin-top: 0.45rem; font-size: 0.84rem; color: var(--muted); }
.viz-a11y-summary summary { cursor: pointer; }
.viz-a11y-summary summary:focus-visible { outline: 2px solid var(--accent); outline-offset: 2px; border-radius: 4px; }
figure.anofox-viz-error {
  margin: 1.25rem 0;
  padding: 0.75rem 1rem;
  border: 1px solid var(--err-border);
  border-left-width: 4px;
  border-radius: 8px;
  background: var(--err-bg);
  color: var(--err-fg);
}
.viz-err-head { display: flex; gap: 0.5rem; align-items: center; }
.viz-err-badge { font-size: 0.75rem; font-weight: 700; text-transform: uppercase; letter-spacing: 0.03em; padding: 0.1rem 0.4rem; border: 1px solid var(--err-border); border-radius: 4px; }
@media print {
  :root, :root[data-theme="dark"] {
    color-scheme: light;
    --bg: #ffffff;
    --surface: #ffffff;
    --border: #cbd5e1;
    --fg: #0f172a;
    --muted: #334155;
  }
  body { max-width: none; padding: 0; }
  figure.anofox-viz { break-inside: avoid; border-color: #cbd5e1; }
  figure.anofox-viz-tall { break-inside: auto; }
}
"#;

/// Export a Markdown page and its rendered visualizations as a standalone HTML document.
pub fn export_page_html(
    title: &str,
    body: &str,
    rendered: &[RenderedVizBlock],
    theme: VizTheme,
) -> Result<String, String> {
    let theme_attr = match theme {
        VizTheme::Light => "light",
        VizTheme::Dark => "dark",
    };
    let normalized = body.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    let mut used = vec![false; rendered.len()];
    let mut visible_idx = 0usize;
    let mut content = String::new();
    let mut i = 0usize;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim_start();
        let leading = line.len() - trimmed.len();

        // Fenced code blocks & viz blocks.
        if leading <= 3
            && let Some((fence_char, fence_len, info)) = parse_fence_open(trimmed)
        {
            i += 1;
            let mut inner = Vec::new();
            while i < lines.len() {
                let close = lines[i].trim_start();
                let count = close.chars().take_while(|&c| c == fence_char).count();
                if count >= fence_len && close[count..].trim().is_empty() {
                    i += 1;
                    break;
                }
                inner.push(lines[i]);
                i += 1;
            }
            if is_viz_lang(info) {
                if !is_setup_only_fence(&inner) {
                    let block = pick_rendered(rendered, &mut used, visible_idx);
                    let fallback = format!("viz-{visible_idx}");
                    content.push_str(&render_viz_figure_html(block, &fallback));
                    content.push('\n');
                    visible_idx += 1;
                }
            } else {
                content.push_str("<pre><code>");
                content.push_str(&escape_html(&inner.join("\n")));
                content.push_str("</code></pre>\n");
            }
            continue;
        }

        if trimmed.is_empty() {
            i += 1;
            continue;
        }

        // Headings (# .. ######).
        let hashes = trimmed.chars().take_while(|&c| c == '#').count();
        if (1..=6).contains(&hashes) && trimmed.as_bytes().get(hashes) == Some(&b' ') {
            let htext = trimmed[hashes + 1..].trim();
            content.push_str(&format!(
                "<h{hashes}>{}</h{hashes}>\n",
                render_inline_html(htext)
            ));
            i += 1;
            continue;
        }

        // Horizontal rule.
        if is_hr(trimmed) {
            content.push_str("<hr>\n");
            i += 1;
            continue;
        }

        // Pipe table.
        if trimmed.contains('|') && i + 1 < lines.len() && is_table_separator(lines[i + 1]) {
            let headers = split_table_row(trimmed);
            i += 2;
            content.push_str(r#"<div class="md-table-wrap"><table><thead><tr>"#);
            for h in &headers {
                content.push_str("<th>");
                content.push_str(&render_inline_html(h));
                content.push_str("</th>");
            }
            content.push_str("</tr></thead><tbody>");
            while i < lines.len() {
                let row_line = lines[i].trim();
                if row_line.is_empty() || !row_line.contains('|') {
                    break;
                }
                let cells = split_table_row(row_line);
                content.push_str("<tr>");
                for c in &cells {
                    content.push_str("<td>");
                    content.push_str(&render_inline_html(c));
                    content.push_str("</td>");
                }
                content.push_str("</tr>");
                i += 1;
            }
            content.push_str("</tbody></table></div>\n");
            continue;
        }

        // Blockquote.
        if let Some(rest) = trimmed.strip_prefix('>') {
            let mut bq = vec![rest.trim_start()];
            i += 1;
            while i < lines.len() {
                if let Some(r) = lines[i].trim_start().strip_prefix('>') {
                    bq.push(r.trim_start());
                    i += 1;
                } else {
                    break;
                }
            }
            content.push_str("<blockquote><p>");
            content.push_str(&render_inline_html(&bq.join(" ")));
            content.push_str("</p></blockquote>\n");
            continue;
        }

        // Unordered list.
        if trimmed.starts_with("- ") || trimmed.starts_with("* ") {
            content.push_str("<ul>");
            while i < lines.len() {
                let lt = lines[i].trim_start();
                if let Some(item) = lt.strip_prefix("- ").or_else(|| lt.strip_prefix("* ")) {
                    content.push_str("<li>");
                    content.push_str(&render_inline_html(item));
                    content.push_str("</li>");
                    i += 1;
                } else {
                    break;
                }
            }
            content.push_str("</ul>\n");
            continue;
        }

        // Ordered list.
        if let Some((num_part, item)) = trimmed.split_once(". ")
            && !num_part.is_empty()
            && num_part.chars().all(|c| c.is_ascii_digit())
        {
            content.push_str("<ol>");
            let _ = item;
            while i < lines.len() {
                let lt = lines[i].trim_start();
                if let Some((np, it)) = lt.split_once(". ")
                    && !np.is_empty()
                    && np.chars().all(|c| c.is_ascii_digit())
                {
                    content.push_str("<li>");
                    content.push_str(&render_inline_html(it));
                    content.push_str("</li>");
                    i += 1;
                } else {
                    break;
                }
            }
            content.push_str("</ol>\n");
            continue;
        }

        // Paragraph.
        let mut para = vec![trimmed];
        i += 1;
        while i < lines.len() {
            let nt = lines[i].trim_start();
            if nt.is_empty()
                || nt.starts_with('#')
                || nt.starts_with('>')
                || nt.starts_with("- ")
                || nt.starts_with("* ")
                || parse_fence_open(nt).is_some()
                || is_hr(nt)
            {
                break;
            }
            if nt.contains('|') && i + 1 < lines.len() && is_table_separator(lines[i + 1]) {
                break;
            }
            para.push(nt);
            i += 1;
        }
        content.push_str("<p>");
        content.push_str(&render_inline_html(&para.join(" ")));
        content.push_str("</p>\n");
    }

    Ok(format!(
        "<!doctype html>\n<html lang=\"en\" data-theme=\"{theme_attr}\">\n<head>\n<meta charset=\"utf-8\">\n<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n<meta http-equiv=\"Content-Security-Policy\" content=\"{STRICT_HTML_CSP}\">\n<title>{}</title>\n<style>{EXPORT_CSS}</style>\n</head>\n<body>\n<article>\n{content}</article>\n</body>\n</html>\n",
        escape_html(title)
    ))
}

/// Export a Markdown page and its rendered visualizations as Markdown plus SVG asset files.
pub fn export_page_markdown(
    body: &str,
    rendered: &[RenderedVizBlock],
    assets_rel_dir: &str,
) -> Result<MarkdownExportBundle, String> {
    let rel_dir = normalize_assets_rel_dir(assets_rel_dir)?;
    let normalized = body.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    let mut used = vec![false; rendered.len()];
    let mut used_filenames: HashSet<String> = HashSet::new();
    let mut assets: Vec<(String, Vec<u8>)> = Vec::new();
    let mut out_lines: Vec<String> = Vec::new();
    let mut had_errors = false;
    let mut visible_idx = 0usize;
    let mut i = 0usize;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim_start();
        let leading = line.len() - trimmed.len();
        if leading <= 3
            && let Some((fence_char, fence_len, info)) = parse_fence_open(trimmed)
        {
            let open_line = line;
            i += 1;
            let mut inner = Vec::new();
            let mut close_line: Option<&str> = None;
            while i < lines.len() {
                let close = lines[i].trim_start();
                let count = close.chars().take_while(|&c| c == fence_char).count();
                if count >= fence_len && close[count..].trim().is_empty() {
                    close_line = Some(lines[i]);
                    i += 1;
                    break;
                }
                inner.push(lines[i]);
                i += 1;
            }
            if is_viz_lang(info) {
                if is_setup_only_fence(&inner) {
                    continue;
                }
                let block = pick_rendered(rendered, &mut used, visible_idx);
                let idx_for_file = visible_idx;
                visible_idx += 1;
                match block {
                    None => {
                        had_errors = true;
                        out_lines.push(format_md_error_callout(
                            &format!("viz-{idx_for_file}"),
                            None,
                            "block was not rendered.",
                        ));
                    }
                    Some(r) if r.error.is_some() => {
                        had_errors = true;
                        let badge = error_category_label(r.error_code.as_deref());
                        out_lines.push(format_md_error_callout(
                            &r.label,
                            Some(badge),
                            r.error.as_deref().unwrap_or("unknown error"),
                        ));
                    }
                    Some(r) => match r.src.as_deref().map(decode_and_validate_svg_uri) {
                        Some(Ok(svg_bytes)) => {
                            let filename =
                                unique_asset_filename(idx_for_file, &r.label, &mut used_filenames);
                            let alt = escape_md_alt(
                                r.alt
                                    .as_deref()
                                    .or(r.caption.as_deref())
                                    .unwrap_or(&r.label),
                            );
                            out_lines.push(format!("![{alt}]({rel_dir}/{filename})"));
                            if let Some(cap) = &r.caption {
                                out_lines.push(String::new());
                                out_lines.push(format!("*{cap}*"));
                            }
                            assets.push((filename, svg_bytes));
                        }
                        Some(Err(why)) => {
                            had_errors = true;
                            out_lines.push(format_md_error_callout(
                                &r.label,
                                Some("Safety check failed"),
                                &why,
                            ));
                        }
                        None => {
                            had_errors = true;
                            out_lines.push(format_md_error_callout(
                                &r.label,
                                None,
                                "visualization produced no image.",
                            ));
                        }
                    },
                }
            } else {
                out_lines.push(open_line.to_owned());
                for inner_line in inner {
                    out_lines.push(inner_line.to_owned());
                }
                if let Some(cl) = close_line {
                    out_lines.push(cl.to_owned());
                }
            }
            continue;
        }
        out_lines.push(line.to_owned());
        i += 1;
    }

    Ok(MarkdownExportBundle {
        markdown: out_lines.join("\n"),
        assets,
        had_errors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn svg_uri(svg: &str) -> String {
        format!(
            "data:image/svg+xml;base64,{}",
            BASE64.encode(svg.as_bytes())
        )
    }

    const GOOD_SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" width="120" height="40"><rect width="120" height="40" fill="#0d7377"/></svg>"##;
    const EVIL_SVG: &str =
        r#"<svg xmlns="http://www.w3.org/2000/svg"><script>alert(1)</script></svg>"#;

    #[test]
    fn viz_export_html_and_markdown_security_and_collisions() {
        let body = r#"# Q3 Report

Raw <script>alert('xss')</script> and <img src=x onerror=alert(1)>.

Links: [safe](https://example.com/ok), [mail](mailto:ops@example.com), [js](javascript:alert(1)), [data](data:text/html,<script>1</script>), [file](file:///etc/passwd).

| Supplier | Score |
| --- | --- |
| Castings | 92 |

```{sql}
#| label: Chart
#| fig-cap: "First chart"
SELECT 'a'::XAXIS, 1::BARCHART;
```

```{sql}
#| label: chart
#| fig-cap: "Second chart"
SELECT 'b'::XAXIS, 2::BARCHART;
```

```{sql}
#| label: ../escape/bad
SELECT 'c'::XAXIS, 3::BARCHART;
```

```{sql}
#| label: broken-block
SELECT nope;
```
"#;

        let rendered = vec![
            RenderedVizBlock {
                index: 0,
                label: "Chart".to_owned(),
                caption: Some("First chart".to_owned()),
                kind: "chart".to_owned(),
                src: Some(svg_uri(GOOD_SVG)),
                alt: Some("Bar chart: First".to_owned()),
                text_summary: Some("2 bars".to_owned()),
                truncated: Some(false),
                active_filters: vec![],
                error: None,
                error_code: None,
            },
            RenderedVizBlock {
                index: 1,
                label: "chart".to_owned(),
                caption: Some("Second chart".to_owned()),
                kind: "chart".to_owned(),
                src: Some(svg_uri(GOOD_SVG)),
                alt: Some("Bar chart: Second".to_owned()),
                text_summary: None,
                truncated: Some(true),
                active_filters: vec![],
                error: None,
                error_code: None,
            },
            RenderedVizBlock {
                index: 2,
                label: "../escape/bad".to_owned(),
                caption: None,
                kind: "chart".to_owned(),
                src: Some(svg_uri(EVIL_SVG)),
                alt: Some("Evil chart".to_owned()),
                text_summary: None,
                truncated: Some(false),
                active_filters: vec![],
                error: None,
                error_code: None,
            },
            RenderedVizBlock {
                index: 3,
                label: "broken-block".to_owned(),
                caption: None,
                kind: "chart".to_owned(),
                src: None,
                alt: None,
                text_summary: None,
                truncated: Some(false),
                active_filters: vec![],
                error: Some("column nope not found".to_owned()),
                error_code: Some("sql_error".to_owned()),
            },
        ];

        // 1. Standalone HTML assertions.
        let html = export_page_html("Q3 <script>", body, &rendered, VizTheme::Dark)
            .expect("html export succeeds");
        assert!(
            html.contains(
                "default-src 'none'; img-src data:; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none';"
            ),
            "missing strict CSP meta tag"
        );
        assert!(
            !html.to_ascii_lowercase().contains("<script"),
            "HTML export must contain zero <script> tags"
        );
        assert!(
            html.contains("&lt;script&gt;alert("),
            "raw <script> must be escaped"
        );
        assert!(
            html.contains("&lt;img src=x onerror=alert(1)&gt;") && !html.contains("<img src=x"),
            "raw <img> event handler must be escaped"
        );
        assert!(html.contains(r#"href="https://example.com/ok""#));
        assert!(html.contains(r#"href="mailto:ops@example.com""#));
        assert!(
            !html.contains("javascript:"),
            "javascript: link scheme must be stripped"
        );
        assert!(
            !html.contains("data:text/html"),
            "data: link scheme must be stripped"
        );
        assert!(
            !html.contains("file:///etc/passwd"),
            "file: link scheme must be stripped"
        );
        assert!(
            html.contains("<table>")
                && html.contains("<th>Supplier</th>")
                && html.contains("<td>Castings</td>"),
            "plain markdown pipe table must stay native HTML <table>"
        );
        assert!(
            html.contains("data:image/svg+xml;base64,"),
            "valid SVG must be embedded"
        );
        assert!(
            !html.contains(&BASE64.encode(EVIL_SVG.as_bytes())),
            "unsafe SVG must be rejected at export sink"
        );
        assert!(
            html.contains(r#"role="alert""#) && html.contains("column nope not found"),
            "failed block must render visible error callout"
        );
        assert!(
            html.contains("@media print"),
            "HTML export must include print stylesheet"
        );
        assert!(
            html.contains(r#"data-theme="dark""#),
            "HTML export must apply requested dark theme"
        );

        // 2. Markdown asset export: traversal rejection.
        assert!(export_page_markdown(body, &rendered, "../outside").is_err());
        assert!(export_page_markdown(body, &rendered, "/abs/path").is_err());
        assert!(export_page_markdown(body, &rendered, "assets/../escape").is_err());
        assert!(export_page_markdown(body, &rendered, "").is_err());

        // 3. Markdown asset export: collision-free names + re-validation + errors.
        let bundle = export_page_markdown(body, &rendered, "assets").expect("md export");
        assert!(bundle.had_errors, "evil SVG + broken block set had_errors");
        assert_eq!(bundle.assets.len(), 2, "only the 2 valid SVGs are emitted");
        assert_eq!(bundle.assets[0].0, "0-chart.svg");
        assert_eq!(bundle.assets[1].0, "1-chart.svg");
        for (name, _) in &bundle.assets {
            assert!(!name.contains(".."));
            assert!(!name.contains('/'));
            assert!(!name.contains('\\'));
        }
        assert!(
            bundle
                .markdown
                .contains("![Bar chart: First](assets/0-chart.svg)")
        );
        assert!(
            bundle
                .markdown
                .contains("![Bar chart: Second](assets/1-chart.svg)")
        );
        assert!(bundle.markdown.contains("| Supplier | Score |"));
        assert!(bundle.markdown.contains("column nope not found"));
    }

    #[test]
    fn viz_export_markdown_dedupes_identical_index_and_slug() {
        let body = "```{sql}\n#| label: Chart\nSELECT 1;\n```\n\n```{sql}\n#| label: chart\nSELECT 2;\n```\n";
        let rendered = vec![
            RenderedVizBlock {
                index: 0,
                label: "Chart".to_owned(),
                caption: None,
                kind: "chart".to_owned(),
                src: Some(svg_uri(GOOD_SVG)),
                alt: Some("A".to_owned()),
                text_summary: None,
                truncated: Some(false),
                active_filters: vec![],
                error: None,
                error_code: None,
            },
            RenderedVizBlock {
                index: 0, // intentionally colliding index to test filename dedup
                label: "chart".to_owned(),
                caption: None,
                kind: "chart".to_owned(),
                src: Some(svg_uri(GOOD_SVG)),
                alt: Some("B".to_owned()),
                text_summary: None,
                truncated: Some(false),
                active_filters: vec![],
                error: None,
                error_code: None,
            },
        ];
        let bundle = export_page_markdown(body, &rendered, "assets").expect("md export");
        assert_eq!(bundle.assets.len(), 2);
        assert_ne!(
            bundle.assets[0].0.to_ascii_lowercase(),
            bundle.assets[1].0.to_ascii_lowercase()
        );
    }

    #[test]
    fn render_inline_html_handles_many_unmatched_delimiters_fast() {
        let hostile = format!("{}{}", "[".repeat(40_000), "`".repeat(40_000));
        let t0 = std::time::Instant::now();
        let out = render_inline_html(&hostile);
        let elapsed = t0.elapsed();
        assert!(out.len() >= hostile.len());
        assert!(
            elapsed < std::time::Duration::from_secs(2),
            "render_inline_html took {elapsed:?} (quadratic blowup?)"
        );
    }

    #[test]
    fn export_page_markdown_escapes_multiline_error_callouts() {
        let body = "```{sql}\n#| label: bad\nSELECT 1;\n```\n";
        let rendered = vec![RenderedVizBlock {
            index: 0,
            label: "bad\n# INJECTED".to_owned(),
            caption: None,
            kind: "chart".to_owned(),
            src: None,
            alt: None,
            text_summary: None,
            truncated: Some(false),
            active_filters: vec![],
            error: Some("line1\n# NOT A HEADING\nline3".to_owned()),
            error_code: Some("sql_error".to_owned()),
        }];
        let bundle = export_page_markdown(body, &rendered, "assets").expect("md export");
        assert!(bundle.had_errors);
        for line in bundle.markdown.lines() {
            assert!(
                line.starts_with('>'),
                "error callout broke out of blockquote: {line:?}\nfull:\n{}",
                bundle.markdown
            );
        }
    }
}
