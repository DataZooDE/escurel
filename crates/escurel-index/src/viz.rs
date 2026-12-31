//! Embedded `anofox-visualization` rendering for Markdown pages.
//!
//! Recognises explicit visualization fences (`{sql}`, `{sql ...}`, `viz`,
//! `anofox-viz`, `anofox`) inside Markdown bodies — never plain ```` ```sql ````
//! blocks — and renders them to drawing-only SVG `data:image/svg+xml;base64,...`
//! URIs using [`anofox_visualization::embed`].
//!
//! ## Security boundary
//!
//! Every SQL visualization executes inside a fresh, ephemeral in-memory DuckDB
//! connection containing ONLY ACL-authorised copies of the `sql_view` tables
//! referenced by the page (and optionally an ACL-filtered `corpus_pages`
//! snapshot). Before any user SQL runs, external access is disabled and
//! configuration is locked:
//!
//! ```sql
//! SET enable_external_access = false;
//! SET lock_configuration = true;
//! ```
//!
//! A wall-clock [`SessionWatchdog`] interrupts runaway queries after
//! [`VIZ_TIMEOUT`]. Returned SVGs are validated against active content
//! (`<script`, `<foreignObject`, `javascript:`, inline event handlers, external
//! `url(...)`) before being base64-encoded for `<img>` display.

use std::collections::{BTreeMap, HashSet};
use std::sync::LazyLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use anofox_visualization::embed::{
    DashboardOptions, DataProvider, RenderLimits, Role, Value as VizValue, Variant,
    is_directive_panel, plan as viz_plan, render_dashboard_svg, render_spec_checked,
};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;
use chrono::DateTime;
use duckdb::types::{TimeUnit, Value as DuckValue};
use duckdb::{Connection, ToSql, params_from_iter};
use serde::{Deserialize, Serialize};
use tokio::sync::Semaphore;

use crate::acl::AclContext;
use crate::backend::rows::with_statement_timeout;
use crate::backend::sql_view::{describe, is_managed_view, is_valid_identifier, quote_ident};
use crate::quack_session::SessionWatchdog;
use crate::{AclCaller, BackendKind, Indexer};

/// Maximum rows copied from any single authorised view into the ephemeral sandbox.
const MAX_VIZ_HYDRATE_ROWS: usize = 50_000;
/// Maximum columns hydrated into the ephemeral sandbox per table.
const MAX_HYDRATE_COLUMNS: usize = 256;
/// Maximum byte size of a single hydrated cell before refusing/bounding the read.
const MAX_HYDRATE_CELL_BYTES: usize = 64 * 1024;
/// Maximum aggregate hydrated bytes across all tables on a single page render (16 MiB).
const MAX_HYDRATE_TOTAL_BYTES: usize = 16 * 1024 * 1024;
/// Maximum rows returned by any single panel query inside `DataProvider::query`.
const MAX_PANEL_ROWS: usize = 20_000;
/// Maximum columns returned by any single panel query inside `DataProvider::query`.
const MAX_PANEL_COLUMNS: usize = 256;
/// Maximum byte size of a single panel cell returned by `DataProvider::query`.
const MAX_PANEL_CELL_BYTES: usize = 64 * 1024;
/// Maximum aggregate bytes accumulated inside a single `DataProvider` (16 MiB).
const MAX_PANEL_BYTES: usize = 16 * 1024 * 1024;
/// Maximum rows copied from `corpus_pages` into the ephemeral sandbox.
const MAX_CORPUS_PAGES_ROWS: usize = 5_000;
/// Wall-clock timeout spanning permit wait, hydration, and rendering for one page.
const VIZ_TIMEOUT: Duration = Duration::from_secs(5);
/// How frequently the sandbox watchdog repeats `interrupt()` after the deadline passes.
const WATCHDOG_REPEAT_INTERVAL: Duration = Duration::from_millis(50);
/// Maximum size of a single rendered SVG payload (bytes, before base64).
const MAX_SVG_BYTES: usize = 2 * 1024 * 1024;
/// Maximum cumulative raw SVG payload bytes across all blocks on one page.
const MAX_PAGE_SVG_BYTES: usize = 8 * 1024 * 1024;
/// Maximum XML nesting depth accepted by [`validate_safe_svg`].
const MAX_XML_DEPTH: usize = 64;
/// Maximum XML node count accepted by [`validate_safe_svg`].
const MAX_XML_NODES: usize = 50_000;
/// Maximum concurrent visualization sandboxes inside this process.
const MAX_CONCURRENT_VIZ_SANDBOXES: usize = 4;
/// Maximum rows / columns / chars in compact `summarize_page_viz` output.
const SUMMARY_MAX_ROWS: usize = 10;
const SUMMARY_MAX_COLS: usize = 8;
const SUMMARY_MAX_CELL_CHARS: usize = 120;
const SUMMARY_MAX_BLOCK_CHARS: usize = 1_200;
const SUMMARY_MAX_PAGE_BYTES: usize = 8 * 1024;
/// Viewport width at or below which dashboards force single-column stacking.
const PHONE_STACK_MAX_WIDTH: u32 = 520;
/// Default pixel width when a client omits `viz_width`.
pub const DEFAULT_VIZ_WIDTH: u32 = 760;
/// Default panel height when a chunk omits `#| height:`.
const DEFAULT_PANEL_HEIGHT: u32 = 320;
/// Hint returned on compact `VizBlockSummary` entries.
const VIZ_SUMMARY_HINT: &str =
    "Pass render_viz: true for SVG or viz_summary: true for evaluated text/data summary.";

static VIZ_SEMAPHORE: LazyLock<Semaphore> =
    LazyLock::new(|| Semaphore::new(MAX_CONCURRENT_VIZ_SANDBOXES));

static ACTIVE_VIZ_SANDBOXES: AtomicUsize = AtomicUsize::new(0);
static PEAK_VIZ_SANDBOXES: AtomicUsize = AtomicUsize::new(0);

struct SandboxConcurrencyGuard;

impl SandboxConcurrencyGuard {
    fn enter() -> Self {
        let cur = ACTIVE_VIZ_SANDBOXES.fetch_add(1, Ordering::SeqCst) + 1;
        PEAK_VIZ_SANDBOXES.fetch_max(cur, Ordering::SeqCst);
        Self
    }
}

impl Drop for SandboxConcurrencyGuard {
    fn drop(&mut self) {
        ACTIVE_VIZ_SANDBOXES.fetch_sub(1, Ordering::SeqCst);
    }
}

/// High-water mark of concurrently executing visualization sandboxes in this process.
#[must_use]
pub fn peak_concurrent_sandboxes() -> usize {
    PEAK_VIZ_SANDBOXES.load(Ordering::SeqCst)
}

/// Reset the recorded high-water mark of concurrent visualization sandboxes (for tests).
pub fn reset_peak_concurrent_sandboxes() {
    PEAK_VIZ_SANDBOXES.store(
        ACTIVE_VIZ_SANDBOXES.load(Ordering::SeqCst),
        Ordering::SeqCst,
    );
}

const SVG_NS: &str = "http://www.w3.org/2000/svg";
const XLINK_NS: &str = "http://www.w3.org/1999/xlink";

/// Strict drawing-only SVG element allow-list (matches upstream `svg_safe.rs`).
const SVG_ALLOWED_ELEMENTS: &[&str] = &[
    "svg",
    "g",
    "defs",
    "symbol",
    "use",
    "path",
    "rect",
    "circle",
    "ellipse",
    "line",
    "polyline",
    "polygon",
    "text",
    "tspan",
    "textPath",
    "title",
    "desc",
    "linearGradient",
    "radialGradient",
    "stop",
    "pattern",
    "clipPath",
    "mask",
    "marker",
    "image",
    "filter",
    "feGaussianBlur",
    "feOffset",
    "feMerge",
    "feMergeNode",
    "feComponentTransfer",
    "feFuncR",
    "feFuncG",
    "feFuncB",
    "feFuncA",
    "feColorMatrix",
    "feComposite",
    "feBlend",
    "feFlood",
    "feTile",
    "feDropShadow",
    "feMorphology",
];

const SVG_IMAGE_HREF_RASTER_TYPES: &[&str] = &["png", "jpeg", "jpg", "gif", "webp"];

const DEFAULT_LIGHT_THEME: &str = r##"{"extends":"light","palette":["#0d7377","#94a3b8","#d97706","#2563eb","#dc2626","#16a34a"],"dark":{"palette":["#2dd4bf","#64748b","#f59e0b","#60a5fa","#f87171","#4ade80"],"colors":{"bg":"#0f172a","bg2":"#0f172a","card":"#162033","ink":"#e2e8f0","muted":"#94a3b8","line":"#293548","heading":"#f8fafc","accent":"#2dd4bf","accent2":"#14b8a6","positive":"#34d399","negative":"#f87171","warning":"#fbbf24","info":"#5eead4","link":"#5eead4","other":"#64748b"},"chart":{"heading":"#f8fafc","note":"#94a3b8","ink":"#e2e8f0","muted":"#94a3b8","line":"#293548","error":"#f87171","seq_low":"#1e293b"}}}"##;

/// Theme variant requested for rendered visualizations.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VizTheme {
    #[default]
    Light,
    Dark,
}

impl VizTheme {
    /// Parse `"light"` / `"dark"`, falling back to [`VizTheme::Light`].
    #[must_use]
    pub fn from_wire(raw: Option<&str>) -> Self {
        match raw.map(str::trim).map(str::to_ascii_lowercase).as_deref() {
            Some("dark") => Self::Dark,
            _ => Self::Light,
        }
    }

    fn variant(self) -> Variant {
        match self {
            Self::Light => Variant::Light,
            Self::Dark => Variant::Dark,
        }
    }
}

/// Host options for [`Indexer::render_page_viz`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VizRenderOptions {
    pub width: u32,
    pub theme: VizTheme,
}

impl Default for VizRenderOptions {
    fn default() -> Self {
        Self {
            width: DEFAULT_VIZ_WIDTH,
            theme: VizTheme::Light,
        }
    }
}

/// Host options for [`Indexer::summarize_page_viz`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct VizSummaryOptions {
    pub width: u32,
    pub theme: VizTheme,
}

impl Default for VizSummaryOptions {
    fn default() -> Self {
        Self {
            width: DEFAULT_VIZ_WIDTH,
            theme: VizTheme::Light,
        }
    }
}

/// Active default filter captured from input-panel `SET VARIABLE` statements.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveFilter {
    pub name: String,
    pub value: String,
}

/// Compact evaluated row preview attached when `viz_summary: true`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VizDataPreview {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<serde_json::Value>>,
    pub shown_rows: usize,
    pub total_rows: usize,
    pub truncated: bool,
}

/// Compact visualization metadata (static or evaluated via `summarize_page_viz`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VizBlockSummary {
    pub index: usize,
    pub label: String,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alt_hint: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub data_preview: Option<VizDataPreview>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub truncated: Option<bool>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
    pub hint: String,
}

/// One extracted visualization fenced block from a Markdown body.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VizBlock {
    /// Visible-block ordinal (setup-only blocks keep `None` or sequential index).
    pub index: usize,
    pub label: String,
    pub caption: Option<String>,
    pub alt: Option<String>,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub theme: Option<VizTheme>,
    pub setup_only: bool,
    pub is_json_spec: bool,
    pub content: String,
}

/// One rendered visualization returned by `expand(render_viz: true)`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RenderedVizBlock {
    pub index: usize,
    pub label: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub caption: Option<String>,
    pub kind: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub src: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub alt: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub text_summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub truncated: Option<bool>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub active_filters: Vec<ActiveFilter>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error_code: Option<String>,
}

/// Whether a fenced code block info string selects `anofox-visualization`.
/// Plain `sql` fences deliberately return `false`.
#[must_use]
pub fn is_viz_lang(lang: &str) -> bool {
    let t = lang.trim().to_ascii_lowercase();
    t == "{sql}"
        || (t.starts_with("{sql") && t.ends_with('}') && {
            let rest = &t[4..t.len() - 1];
            rest.is_empty() || rest.starts_with([' ', '\t', ','])
        })
        || matches!(t.as_str(), "anofox-viz" | "anofox" | "viz")
}

/// Fast check whether a Markdown body contains any visualization fence.
#[must_use]
pub fn has_viz_blocks(body: &str) -> bool {
    extract_viz_blocks(body).iter().any(|b| !b.setup_only)
}

/// Extract all visualization fenced blocks from a Markdown body.
#[must_use]
pub fn extract_viz_blocks(body: &str) -> Vec<VizBlock> {
    let normalized = body.replace("\r\n", "\n");
    let lines: Vec<&str> = normalized.split('\n').collect();
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut visible_idx = 0usize;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim_start();
        let leading_spaces = line.len() - trimmed.len();
        if leading_spaces <= 3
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
                let raw = inner.join("\n");
                let (opts, content) = parse_chunk_directives(&raw);
                let setup_only = opts
                    .get("include")
                    .is_some_and(|v| v.eq_ignore_ascii_case("false"));
                let index = if setup_only {
                    0
                } else {
                    let cur = visible_idx;
                    visible_idx += 1;
                    cur
                };
                let label = opts.get("label").cloned().unwrap_or_else(|| {
                    if setup_only {
                        format!("setup-{}", out.len())
                    } else {
                        format!("viz-{index}")
                    }
                });
                let caption = opts
                    .get("fig-cap")
                    .or_else(|| opts.get("tbl-cap"))
                    .or_else(|| opts.get("caption"))
                    .cloned()
                    .filter(|s| !s.is_empty());
                let alt = opts
                    .get("fig-alt")
                    .or_else(|| opts.get("alt"))
                    .cloned()
                    .filter(|s| !s.trim().is_empty());
                let width = opts
                    .get("width")
                    .and_then(|s| s.trim().parse::<u32>().ok())
                    .map(|w| w.clamp(240, 1600));
                let height = opts
                    .get("height")
                    .and_then(|s| s.trim().parse::<u32>().ok())
                    .map(|h| h.clamp(120, 1200));
                let theme = opts.get("theme").map(|t| VizTheme::from_wire(Some(t)));
                let is_json_spec = content.trim_start().starts_with('{');
                out.push(VizBlock {
                    index,
                    label,
                    caption,
                    alt,
                    width,
                    height,
                    theme,
                    setup_only,
                    is_json_spec,
                    content,
                });
            }
            continue;
        }
        i += 1;
    }

    out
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

fn unquote_directive(raw: &str) -> String {
    let t = raw.trim();
    for q in ['"', '\''] {
        if t.len() >= 2 && t.starts_with(q) && t.ends_with(q) {
            return t[1..t.len() - 1].to_owned();
        }
    }
    t.to_owned()
}

fn parse_chunk_directives(raw: &str) -> (BTreeMap<String, String>, String) {
    let mut opts = BTreeMap::new();
    let mut body = Vec::new();
    let mut in_head = true;
    for line in raw.lines() {
        if in_head {
            let t = line.trim_start();
            if let Some(rest) = t.strip_prefix("#|") {
                if let Some((k, v)) = rest.split_once(':') {
                    opts.insert(k.trim().to_ascii_lowercase(), unquote_directive(v));
                }
                continue;
            }
            if t.is_empty() && opts.is_empty() {
                continue;
            }
            in_head = false;
        }
        body.push(line);
    }
    (opts, body.join("\n"))
}

struct HydratedTable {
    aliases: Vec<String>,
    columns: Vec<(String, String)>,
    rows: Vec<Vec<DuckValue>>,
    truncated: bool,
}

fn block_identifiers(block: &VizBlock) -> HashSet<String> {
    let mut ids = HashSet::new();
    if block.is_json_spec {
        return ids;
    }
    let mut chars = block.content.chars().peekable();
    let mut cur = String::new();
    while let Some(ch) = chars.next() {
        if ch == '"' {
            if !cur.is_empty() {
                ids.insert(std::mem::take(&mut cur));
            }
            let mut quoted = String::new();
            while let Some(qc) = chars.next() {
                if qc == '"' {
                    if chars.peek() == Some(&'"') {
                        chars.next();
                        quoted.push('"');
                    } else {
                        break;
                    }
                } else {
                    quoted.push(qc.to_ascii_lowercase());
                }
            }
            if !quoted.is_empty() {
                ids.insert(quoted);
            }
            continue;
        }
        if ch.is_ascii_alphanumeric() || ch == '_' {
            cur.push(ch.to_ascii_lowercase());
        } else if !cur.is_empty() {
            ids.insert(std::mem::take(&mut cur));
        }
    }
    if !cur.is_empty() {
        ids.insert(cur);
    }
    ids
}

/// Extract ASCII SQL identifiers referenced anywhere in the visualization blocks.
fn referenced_identifiers(blocks: &[VizBlock]) -> HashSet<String> {
    let mut ids = HashSet::new();
    for b in blocks {
        ids.extend(block_identifiers(b));
    }
    ids
}

fn is_allowed_raster_data_uri(v: &str) -> bool {
    let low = v.to_ascii_lowercase();
    low.starts_with("data:image/")
        && SVG_IMAGE_HREF_RASTER_TYPES.iter().any(|t| {
            let p = format!("data:image/{t}");
            low.starts_with(&format!("{p};")) || low.starts_with(&format!("{p},"))
        })
}

fn external_ref_reason(value: &str) -> Option<String> {
    if value.contains('\\') {
        return Some("contains a backslash (CSS escape risk)".to_owned());
    }
    let low = value.to_ascii_lowercase();
    for bad in [
        "@import",
        "image-set(",
        "src(",
        "javascript:",
        "vbscript:",
        "expression(",
        "data:image/svg",
    ] {
        if low.contains(bad) {
            return Some(format!("contains disallowed pattern '{bad}'"));
        }
    }
    let mut rest = low.as_str();
    while let Some(pos) = rest.find("url(") {
        let after = &rest[pos + 4..];
        let end = after.find(')').unwrap_or(after.len());
        let inner = after[..end].trim().trim_matches(['"', '\'']);
        if !inner.starts_with('#') {
            return Some("contains a url() that is not a same-document #fragment".to_owned());
        }
        rest = &after[end.min(after.len())..];
    }
    None
}

fn validate_xml_node(
    node: roxmltree::Node<'_, '_>,
    depth: usize,
    node_count: &mut usize,
) -> Result<(), String> {
    *node_count += 1;
    if *node_count > MAX_XML_NODES {
        return Err(format!("XML exceeds maximum node count ({MAX_XML_NODES})"));
    }
    if node.is_pi() {
        return Err("SVG contains a processing instruction".to_owned());
    }
    if node.is_element() {
        if depth > MAX_XML_DEPTH {
            return Err(format!(
                "XML exceeds maximum nesting depth ({MAX_XML_DEPTH})"
            ));
        }
        let tag = node.tag_name();
        if tag.namespace() != Some(SVG_NS) {
            return Err(format!(
                "SVG contains disallowed element '{}' outside SVG namespace",
                tag.name()
            ));
        }
        if !SVG_ALLOWED_ELEMENTS.contains(&tag.name()) {
            return Err(format!("SVG contains disallowed element '{}'", tag.name()));
        }
        for attr in node.attributes() {
            let ns = attr.namespace();
            if ns.is_some() && ns != Some(XLINK_NS) {
                return Err(format!(
                    "SVG contains disallowed attribute '{}' outside SVG/XLink namespace",
                    attr.name()
                ));
            }
            let local = attr.name();
            if local.len() >= 2 && local.as_bytes()[..2].eq_ignore_ascii_case(b"on") {
                return Err(format!(
                    "SVG contains disallowed event-handler attribute '{local}'"
                ));
            }
            if let Some(why) = external_ref_reason(attr.value()) {
                return Err(format!("SVG attribute '{local}' {why}"));
            }
            if local.eq_ignore_ascii_case("href") {
                let v = attr.value().trim();
                let ok =
                    v.starts_with('#') || (tag.name() == "image" && is_allowed_raster_data_uri(v));
                if !ok {
                    return Err(format!(
                        "SVG references disallowed href/xlink:href on '{}'",
                        tag.name()
                    ));
                }
            }
        }
    }
    let next_depth = if node.is_element() { depth + 1 } else { depth };
    for child in node.children() {
        validate_xml_node(child, next_depth, node_count)?;
    }
    Ok(())
}

/// Unwrap SVG `<a>` attribution wrappers emitted by `anofox-visualization` /
/// `ggplot-rs` (e.g. Natural Earth credit lines on built-in `::BOUNDARIES` maps)
/// so the rendered SVG stays strictly drawing-only for [`validate_safe_svg`].
/// Visible child `<tspan>`/`<text>` nodes are preserved intact.
fn strip_svg_anchors(svg: &str) -> Result<String, String> {
    if !svg.contains("<a") && !svg.contains(":a") {
        return Ok(svg.to_owned());
    }
    let trimmed = svg.trim_start_matches('\u{feff}').trim_start();
    let doc = roxmltree::Document::parse_with_options(
        trimmed,
        roxmltree::ParsingOptions {
            allow_dtd: false,
            nodes_limit: MAX_XML_NODES as u32,
            ..roxmltree::ParsingOptions::default()
        },
    )
    .map_err(|e| format!("SVG could not be parsed as well-formed XML: {e}"))?;

    let mut removals: Vec<(usize, usize)> = Vec::new();
    for node in doc.descendants() {
        if !node.is_element()
            || node.tag_name().namespace() != Some(SVG_NS)
            || node.tag_name().name() != "a"
        {
            continue;
        }
        let range = node.range();
        let slice = &trimmed[range.clone()];
        let open_end_rel =
            find_tag_end(slice).ok_or_else(|| "SVG contains malformed <a> element".to_owned())?;
        if slice[..open_end_rel].trim_end().ends_with('/') {
            // Self-closing <a .../>
            removals.push((range.start, range.end));
        } else {
            // Opening <a ...>
            removals.push((range.start, range.start + open_end_rel + 1));
            // Matching closing </a>
            let close_start_rel = slice
                .rfind("</")
                .ok_or_else(|| "SVG contains unclosed <a> element".to_owned())?;
            removals.push((range.start + close_start_rel, range.end));
        }
    }
    if removals.is_empty() {
        return Ok(svg.to_owned());
    }
    removals.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
    removals.dedup();
    let mut out = trimmed.to_owned();
    for (start, end) in removals {
        if start <= end && end <= out.len() {
            out.replace_range(start..end, "");
        }
    }
    Ok(out)
}

fn find_tag_end(slice: &str) -> Option<usize> {
    let mut quote: Option<char> = None;
    for (idx, ch) in slice.char_indices() {
        match quote {
            Some(q) if ch == q => quote = None,
            Some(_) => {}
            None if ch == '"' || ch == '\'' => quote = Some(ch),
            None if ch == '>' => return Some(idx),
            None => {}
        }
    }
    None
}

/// Validate an SVG payload against a strict drawing-only XML allow-list.
pub fn validate_safe_svg(svg: &str) -> Result<(), String> {
    if svg.len() > MAX_SVG_BYTES {
        return Err(format!(
            "SVG exceeds maximum size limit ({MAX_SVG_BYTES} bytes)"
        ));
    }
    let trimmed = svg.trim_start_matches('\u{feff}').trim_start();
    if !trimmed.starts_with("<svg") && !trimmed.starts_with("<?xml") {
        return Err("SVG payload must start with <svg or <?xml".to_owned());
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("<!doctype") {
        return Err("SVG contains a <!DOCTYPE declaration (entity expansion risk)".to_owned());
    }
    if lower.contains("<!entity") {
        return Err("SVG contains a <!ENTITY declaration (entity expansion risk)".to_owned());
    }
    let doc = roxmltree::Document::parse_with_options(
        trimmed,
        roxmltree::ParsingOptions {
            allow_dtd: false,
            nodes_limit: MAX_XML_NODES as u32,
            ..roxmltree::ParsingOptions::default()
        },
    )
    .map_err(|e| format!("SVG could not be parsed as well-formed XML: {e}"))?;
    let root = doc.root_element();
    if root.tag_name().namespace() != Some(SVG_NS) || root.tag_name().name() != "svg" {
        return Err("SVG root element must be <svg> in the SVG namespace".to_owned());
    }
    let mut node_count = 0usize;
    validate_xml_node(doc.root(), 0, &mut node_count)?;
    Ok(())
}

fn encode_svg_data_uri(svg: &str) -> Result<String, String> {
    validate_safe_svg(svg)?;
    Ok(format!(
        "data:image/svg+xml;base64,{}",
        BASE64.encode(svg.as_bytes())
    ))
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    let normalized = s.split_whitespace().collect::<Vec<_>>().join(" ");
    if normalized.chars().count() <= max_chars {
        normalized
    } else {
        let mut out: String = normalized
            .chars()
            .take(max_chars.saturating_sub(1))
            .collect();
        out.push('…');
        out
    }
}

fn extract_svg_metadata(svg: &str) -> (Option<String>, Option<String>) {
    let Ok(doc) = roxmltree::Document::parse_with_options(
        svg.trim_start_matches('\u{feff}').trim_start(),
        roxmltree::ParsingOptions {
            allow_dtd: false,
            nodes_limit: MAX_XML_NODES as u32,
            ..roxmltree::ParsingOptions::default()
        },
    ) else {
        return (None, None);
    };
    let data_summary = doc
        .root_element()
        .attribute("data-summary")
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| truncate_chars(s, SUMMARY_MAX_BLOCK_CHARS));
    let desc = doc
        .descendants()
        .find(|n| n.is_element() && n.tag_name().name() == "desc")
        .and_then(|n| n.text())
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(|s| truncate_chars(s, SUMMARY_MAX_BLOCK_CHARS));
    (desc, data_summary)
}

fn kind_display_name(kind: &str) -> &'static str {
    match kind {
        "map" => "Map",
        "diagram" => "Diagram",
        "table" => "Table",
        "kpi" => "KPI",
        "dashboard" => "Dashboard",
        _ => "Chart",
    }
}

fn humanize_label(label: &str) -> String {
    let cleaned = label
        .replace(['-', '_'], " ")
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ");
    if cleaned.is_empty() {
        "visualization".to_owned()
    } else {
        cleaned
    }
}

fn extract_sql_title(sql: &str) -> Option<String> {
    let idx = sql.to_ascii_uppercase().find("::TITLE")?;
    let before = sql[..idx].trim_end();
    if let Some(q_idx) = before.rfind('\'') {
        let prev = before[..q_idx].rfind('\'')?;
        let candidate = before[prev + 1..q_idx].replace("''", "'");
        let trimmed = candidate.trim();
        if !trimmed.is_empty() {
            return Some(trimmed.to_owned());
        }
    }
    None
}

fn synthesize_alt(
    block: &VizBlock,
    kind: &str,
    svg_desc: Option<&str>,
    svg_data_summary: Option<&str>,
    row_count: Option<usize>,
) -> String {
    if let Some(explicit) = block
        .alt
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return truncate_chars(explicit, 280);
    }
    if let Some(desc) = svg_desc.or(svg_data_summary).filter(|s| !s.is_empty()) {
        return truncate_chars(desc, 280);
    }
    let subject = if !block.is_json_spec {
        extract_sql_title(&block.content)
    } else {
        None
    }
    .or_else(|| block.caption.clone())
    .unwrap_or_else(|| {
        if block.label.starts_with("viz-") && block.label[4..].chars().all(|c| c.is_ascii_digit()) {
            format!("{} #{}", kind_display_name(kind), block.index + 1)
        } else {
            humanize_label(&block.label)
        }
    });
    match row_count {
        Some(n) if n > 0 => format!("{}: {subject} ({n} rows)", kind_display_name(kind)),
        _ => format!("{}: {subject}", kind_display_name(kind)),
    }
}

fn synthesize_text_summary(
    alt: &str,
    preview: Option<&VizDataPreview>,
    active_filters: &[ActiveFilter],
) -> String {
    let mut parts = vec![alt.to_owned()];
    if let Some(p) = preview {
        if !p.columns.is_empty() {
            let cols = p
                .columns
                .iter()
                .take(4)
                .map(|c| truncate_chars(c, 28))
                .collect::<Vec<_>>()
                .join(", ");
            parts.push(format!("{} row(s), columns: {cols}", p.total_rows));
        }
        if let Some(first) = p.rows.first() {
            let sample = first
                .iter()
                .take(4)
                .map(|v| match v {
                    serde_json::Value::String(s) => truncate_chars(s, 32),
                    other => truncate_chars(&other.to_string(), 32),
                })
                .collect::<Vec<_>>()
                .join(", ");
            if !sample.is_empty() {
                parts.push(format!("sample: {sample}"));
            }
        }
    }
    if !active_filters.is_empty() {
        let filt = active_filters
            .iter()
            .map(|f| format!("{}={}", f.name, f.value))
            .collect::<Vec<_>>()
            .join(", ");
        parts.push(format!("defaults: {filt}"));
    }
    truncate_chars(&parts.join(" — "), SUMMARY_MAX_BLOCK_CHARS)
}

fn classify_error_code(err: &str, watchdog_fired: bool, is_setup: bool) -> &'static str {
    if watchdog_fired {
        return "timeout";
    }
    let low = err.to_ascii_lowercase();
    if low.contains("external access")
        || low.contains("enable_external_access")
        || low.contains("configuration has been locked")
        || low.contains("configuration is locked")
        || low.contains("cannot change configuration")
        || low.contains("lock_configuration")
        || low.contains("permission")
        || low.contains("access denied")
        || (low.contains("extension") && low.contains("disabled"))
    {
        return "sandbox_blocked";
    }
    if low.contains("failed safety check")
        || low.contains("disallowed element")
        || low.contains("disallowed attribute")
        || low.contains("disallowed pattern")
        || low.contains("disallowed href")
        || low.contains("processing instruction")
        || low.contains("<!doctype")
        || low.contains("<!entity")
        || low.contains("event-handler")
        || low.contains("exceeds maximum")
        || (low.contains("svg") && low.contains("safety"))
        || (low.contains("xml") && (low.contains("depth") || low.contains("node")))
    {
        return "safety_rejected";
    }
    if is_setup {
        "setup_failed"
    } else {
        "sql_error"
    }
}

/// Parse `SET VARIABLE "<name>" = <value>` emitted by `anofox-visualization` for
/// input-panel defaults (matches upstream `dashboard.rs::filter_of`).
fn filter_of(set: &str) -> Option<(String, String)> {
    let rest = set.trim().strip_prefix("SET VARIABLE ")?;
    let (name, value) = rest.split_once(" = ")?;
    let unquote = |s: &str, q: char| {
        let s = s.trim().trim_end_matches(';').trim();
        s.strip_prefix(q)
            .and_then(|t| t.strip_suffix(q))
            .map(|t| t.replace(&format!("{q}{q}"), &q.to_string()))
            .unwrap_or_else(|| s.to_owned())
    };
    let name = unquote(name, '"');
    if name.is_empty() {
        return None;
    }
    let val = unquote(value, '\'');
    Some((
        name,
        if val.is_empty() {
            "(all)".to_owned()
        } else {
            val
        },
    ))
}

fn is_map_role(r: &Role) -> bool {
    matches!(
        r,
        Role::Region
            | Role::Lat
            | Role::Lon
            | Role::Geometry
            | Role::Origin
            | Role::Dest
            | Role::MapTiles
    )
}

fn is_diagram_role(r: &Role) -> bool {
    matches!(r, Role::Diagram)
}

/// Return static compact metadata for all visible visualization blocks (no DuckDB).
#[must_use]
pub fn describe_viz_blocks(body: &str) -> Vec<VizBlockSummary> {
    extract_viz_blocks(body)
        .into_iter()
        .filter(|b| !b.setup_only)
        .map(|b| {
            let kind = if b.is_json_spec {
                "chart".to_owned()
            } else {
                classify_block_kind(&b.content)
            };
            let alt_hint = synthesize_alt(&b, &kind, None, None, None);
            VizBlockSummary {
                index: b.index,
                label: b.label,
                kind,
                caption: b.caption,
                alt_hint: Some(alt_hint),
                text_summary: None,
                data_preview: None,
                truncated: None,
                error: None,
                error_code: None,
                hint: VIZ_SUMMARY_HINT.to_owned(),
            }
        })
        .collect()
}

fn classify_block_kind(sql: &str) -> String {
    let panels = viz_plan(sql);
    let mut visible_count = 0usize;
    let mut has_table = false;
    let mut has_kpi = false;
    let mut has_chart = false;
    let mut has_map = false;
    let mut has_diagram = false;
    for p in &panels {
        if p.setup {
            continue;
        }
        if is_directive_panel(&p.roles) {
            continue;
        }
        visible_count += 1;
        for (_, r) in &p.roles {
            if is_map_role(r) {
                has_map = true;
            } else if is_diagram_role(r) {
                has_diagram = true;
            } else {
                match r {
                    Role::Table | Role::PagedTable => has_table = true,
                    Role::Metric(_) => has_kpi = true,
                    Role::Value(_) => has_chart = true,
                    _ => {}
                }
            }
        }
    }
    if visible_count > 1 && !has_chart && !has_table && !has_map && !has_diagram && has_kpi {
        "kpi".to_owned()
    } else if visible_count > 1 {
        "dashboard".to_owned()
    } else if has_map {
        "map".to_owned()
    } else if has_diagram {
        "diagram".to_owned()
    } else if has_table {
        "table".to_owned()
    } else if has_kpi && !has_chart {
        "kpi".to_owned()
    } else {
        "chart".to_owned()
    }
}

fn is_multi_panel_script(sql: &str) -> bool {
    let panels = viz_plan(sql);
    let has_group_or_col = panels.iter().any(|p| {
        !p.setup
            && p.roles.iter().any(|(_, r)| {
                matches!(
                    r,
                    Role::GroupStart | Role::Span | Role::Columns | Role::Tab | Role::SubTab
                )
            })
    });
    let drawable = panels
        .iter()
        .filter(|p| {
            !p.setup
                && p.roles.iter().any(|(_, r)| {
                    is_map_role(r)
                        || is_diagram_role(r)
                        || matches!(
                            r,
                            Role::Value(_)
                                | Role::Metric(_)
                                | Role::Table
                                | Role::PagedTable
                                | Role::Record
                                | Role::Label
                        )
                })
        })
        .count();
    has_group_or_col || drawable > 1
}

fn duck_value_to_json(v: &DuckValue) -> serde_json::Value {
    use serde_json::{Number, Value as JsonValue};
    match v {
        DuckValue::Null => JsonValue::Null,
        DuckValue::Boolean(b) => JsonValue::Bool(*b),
        DuckValue::TinyInt(n) => JsonValue::Number(Number::from(*n)),
        DuckValue::SmallInt(n) => JsonValue::Number(Number::from(*n)),
        DuckValue::Int(n) => JsonValue::Number(Number::from(*n)),
        DuckValue::BigInt(n) => JsonValue::Number(Number::from(*n)),
        DuckValue::HugeInt(n) => JsonValue::String(n.to_string()),
        DuckValue::UTinyInt(n) => JsonValue::Number(Number::from(*n)),
        DuckValue::USmallInt(n) => JsonValue::Number(Number::from(*n)),
        DuckValue::UInt(n) => JsonValue::Number(Number::from(*n)),
        DuckValue::UBigInt(n) => JsonValue::Number(Number::from(*n)),
        DuckValue::Float(f) => Number::from_f64(f64::from(*f))
            .map(JsonValue::Number)
            .unwrap_or(JsonValue::Null),
        DuckValue::Double(f) => Number::from_f64(*f)
            .map(JsonValue::Number)
            .unwrap_or(JsonValue::Null),
        DuckValue::Decimal(d) => d
            .to_string()
            .parse::<f64>()
            .ok()
            .and_then(Number::from_f64)
            .map(JsonValue::Number)
            .unwrap_or_else(|| JsonValue::String(d.to_string())),
        DuckValue::Text(s) => JsonValue::String(s.clone()),
        DuckValue::Date32(days) => match DateTime::from_timestamp(i64::from(*days) * 86_400, 0) {
            Some(dt) => JsonValue::String(dt.format("%Y-%m-%d").to_string()),
            None => JsonValue::Null,
        },
        DuckValue::Timestamp(unit, v) => {
            let (secs, nanos) = unit_to_secs_nanos(*unit, *v);
            match DateTime::from_timestamp(secs, nanos) {
                Some(dt) => JsonValue::String(dt.to_rfc3339()),
                None => JsonValue::Null,
            }
        }
        DuckValue::List(items) | DuckValue::Array(items) => {
            JsonValue::Array(items.iter().map(duck_value_to_json).collect())
        }
        DuckValue::Struct(fields) => {
            let mut map = serde_json::Map::new();
            for (k, fv) in fields.iter() {
                map.insert(k.clone(), duck_value_to_json(fv));
            }
            JsonValue::Object(map)
        }
        DuckValue::Map(entries) => {
            let mut map = serde_json::Map::new();
            for (k, mv) in entries.iter() {
                let key = match k {
                    DuckValue::Text(s) => s.clone(),
                    other => duck_value_to_json(other).to_string(),
                };
                map.insert(key, duck_value_to_json(mv));
            }
            JsonValue::Object(map)
        }
        DuckValue::Enum(s) => JsonValue::String(s.clone()),
        other => JsonValue::String(format!("{other:?}")),
    }
}

fn unit_to_secs_nanos(unit: TimeUnit, v: i64) -> (i64, u32) {
    let (per_sec, nanos_per): (i64, i64) = match unit {
        TimeUnit::Second => (1, 1_000_000_000),
        TimeUnit::Millisecond => (1_000, 1_000_000),
        TimeUnit::Microsecond => (1_000_000, 1_000),
        TimeUnit::Nanosecond => (1_000_000_000, 1),
    };
    (
        v.div_euclid(per_sec),
        (v.rem_euclid(per_sec) * nanos_per) as u32,
    )
}

fn duck_to_viz(v: DuckValue) -> VizValue {
    match v {
        DuckValue::Null => VizValue::Na,
        DuckValue::Boolean(b) => VizValue::Bool(b),
        DuckValue::TinyInt(n) => VizValue::Integer(i64::from(n)),
        DuckValue::SmallInt(n) => VizValue::Integer(i64::from(n)),
        DuckValue::Int(n) => VizValue::Integer(i64::from(n)),
        DuckValue::BigInt(n) => VizValue::Integer(n),
        DuckValue::HugeInt(n) => VizValue::Float(n as f64),
        DuckValue::UTinyInt(n) => VizValue::Integer(i64::from(n)),
        DuckValue::USmallInt(n) => VizValue::Integer(i64::from(n)),
        DuckValue::UInt(n) => VizValue::Integer(i64::from(n)),
        DuckValue::UBigInt(n) => {
            if n <= i64::MAX as u64 {
                VizValue::Integer(n as i64)
            } else {
                VizValue::Float(n as f64)
            }
        }
        DuckValue::Float(f) => {
            if f.is_finite() {
                VizValue::Float(f64::from(f))
            } else {
                VizValue::Na
            }
        }
        DuckValue::Double(f) => {
            if f.is_finite() {
                VizValue::Float(f)
            } else {
                VizValue::Na
            }
        }
        DuckValue::Decimal(d) => d
            .to_string()
            .parse::<f64>()
            .ok()
            .filter(|f| f.is_finite())
            .map(VizValue::Float)
            .unwrap_or(VizValue::Na),
        DuckValue::Date32(days) => match DateTime::from_timestamp(i64::from(days) * 86_400, 0) {
            Some(dt) => VizValue::Str(dt.format("%Y-%m-%d").to_string()),
            None => VizValue::Na,
        },
        DuckValue::Timestamp(unit, v) => {
            let (secs, nanos) = unit_to_secs_nanos(unit, v);
            match DateTime::from_timestamp(secs, nanos) {
                Some(dt) => VizValue::Str(dt.to_rfc3339()),
                None => VizValue::Na,
            }
        }
        DuckValue::Text(s) | DuckValue::Enum(s) => VizValue::Str(s),
        // Sparklines & sparkbars consume JSON array strings via `kpi::spark_values` / `spark_pairs`.
        other @ (DuckValue::List(_)
        | DuckValue::Array(_)
        | DuckValue::Struct(_)
        | DuckValue::Map(_)) => VizValue::Str(duck_value_to_json(&other).to_string()),
        other => VizValue::Str(format!("{other:?}")),
    }
}

fn estimate_duck_value_bytes(v: &DuckValue) -> usize {
    match v {
        DuckValue::Text(s) | DuckValue::Enum(s) => s.len().saturating_add(24),
        DuckValue::Blob(b) => b.len().saturating_add(24),
        DuckValue::List(items) | DuckValue::Array(items) => items
            .iter()
            .map(estimate_duck_value_bytes)
            .fold(24usize, usize::saturating_add),
        DuckValue::Struct(fields) => fields
            .iter()
            .map(|(k, fv)| k.len().saturating_add(estimate_duck_value_bytes(fv)))
            .fold(24usize, usize::saturating_add),
        DuckValue::Map(entries) => entries
            .iter()
            .map(|(k, mv)| {
                estimate_duck_value_bytes(k).saturating_add(estimate_duck_value_bytes(mv))
            })
            .fold(24usize, usize::saturating_add),
        _ => 16,
    }
}

fn estimate_viz_value_bytes(v: &VizValue) -> usize {
    match v {
        VizValue::Str(s) => s.len().saturating_add(24),
        _ => 16,
    }
}

fn cap_preview_json(v: serde_json::Value, max_chars: usize) -> serde_json::Value {
    match v {
        serde_json::Value::String(s) => serde_json::Value::String(truncate_chars(&s, max_chars)),
        other => {
            let s = other.to_string();
            if s.chars().count() > max_chars {
                serde_json::Value::String(truncate_chars(&s, max_chars))
            } else {
                other
            }
        }
    }
}

struct DuckVizProvider<'a> {
    conn: &'a Connection,
    deadline: Instant,
    timed_out: bool,
    errors: Vec<String>,
    truncated: bool,
    total_bytes: usize,
    active_filters: Vec<ActiveFilter>,
    capture_preview: bool,
    preview: Option<VizDataPreview>,
}

impl<'a> DuckVizProvider<'a> {
    fn new(conn: &'a Connection, deadline: Instant, capture_preview: bool) -> Self {
        Self {
            conn,
            deadline,
            timed_out: false,
            errors: Vec::new(),
            truncated: false,
            total_bytes: 0,
            active_filters: Vec::new(),
            capture_preview,
            preview: None,
        }
    }

    fn check_deadline(&mut self) -> Result<(), String> {
        if self.timed_out || Instant::now() >= self.deadline {
            if !self.timed_out {
                self.timed_out = true;
                self.errors.push("visualization timed out".to_owned());
            }
            return Err("visualization timed out".to_owned());
        }
        Ok(())
    }

    fn record_filter(&mut self, name: String, value: String) {
        if let Some(existing) = self.active_filters.iter_mut().find(|f| f.name == name) {
            existing.value = value;
        } else {
            self.active_filters.push(ActiveFilter { name, value });
        }
    }
}

impl DataProvider for DuckVizProvider<'_> {
    fn execute(&mut self, sql: &str) -> Result<(), String> {
        self.check_deadline()?;
        let res = self.conn.execute_batch(sql);
        if Instant::now() >= self.deadline {
            self.timed_out = true;
            let msg = "visualization timed out".to_owned();
            if self.errors.last().map(String::as_str) != Some(msg.as_str()) {
                self.errors.push(msg.clone());
            }
            return Err(msg);
        }
        if res.is_ok()
            && let Some((name, value)) = filter_of(sql)
        {
            self.record_filter(name, value);
        }
        res.map_err(|e| {
            let msg = e.to_string();
            self.errors.push(msg.clone());
            msg
        })
    }

    fn query(&mut self, sql: &str) -> Result<Vec<(String, Vec<VizValue>)>, String> {
        self.check_deadline()?;
        let mut stmt = self.conn.prepare(sql).map_err(|e| {
            let msg = e.to_string();
            self.errors.push(msg.clone());
            msg
        })?;
        let mut rows_iter = stmt.query([]).map_err(|e| {
            let msg = e.to_string();
            self.errors.push(msg.clone());
            msg
        })?;
        let col_names: Vec<String> = match rows_iter.as_ref() {
            None => return Ok(Vec::new()),
            Some(s) => {
                let cc = s.column_count();
                if cc > MAX_PANEL_COLUMNS {
                    let msg = format!(
                        "query returned {cc} columns, exceeding maximum ({MAX_PANEL_COLUMNS})"
                    );
                    self.errors.push(msg.clone());
                    return Err(msg);
                }
                (0..cc)
                    .map(|i| s.column_name(i).map(ToOwned::to_owned).unwrap_or_default())
                    .collect()
            }
        };
        let mut cols: Vec<(String, Vec<VizValue>)> =
            col_names.iter().cloned().map(|n| (n, Vec::new())).collect();
        let mut preview_rows: Vec<Vec<serde_json::Value>> = Vec::new();
        let mut count = 0usize;
        let mut panel_truncated = false;
        while let Some(row) = rows_iter.next().map_err(|e| {
            let msg = e.to_string();
            self.errors.push(msg.clone());
            msg
        })? {
            self.check_deadline()?;
            if count >= MAX_PANEL_ROWS {
                panel_truncated = true;
                self.truncated = true;
                break;
            }
            let mut row_bytes = 0usize;
            let mut row_vals = Vec::with_capacity(cols.len());
            let mut prow = if self.capture_preview && count < SUMMARY_MAX_ROWS {
                Some(Vec::with_capacity(cols.len().min(SUMMARY_MAX_COLS)))
            } else {
                None
            };
            for i in 0..cols.len() {
                let dv: DuckValue = row.get(i).map_err(|e| {
                    let msg = e.to_string();
                    self.errors.push(msg.clone());
                    msg
                })?;
                let cbytes = estimate_duck_value_bytes(&dv);
                if cbytes > MAX_PANEL_CELL_BYTES {
                    let msg =
                        format!("query cell exceeds maximum size ({MAX_PANEL_CELL_BYTES} bytes)");
                    self.errors.push(msg.clone());
                    return Err(msg);
                }
                if let Some(pr) = prow.as_mut()
                    && i < SUMMARY_MAX_COLS
                {
                    pr.push(cap_preview_json(
                        duck_value_to_json(&dv),
                        SUMMARY_MAX_CELL_CHARS,
                    ));
                }
                let vv = duck_to_viz(dv);
                row_bytes = row_bytes.saturating_add(cbytes.max(estimate_viz_value_bytes(&vv)));
                row_vals.push(vv);
            }
            if self.total_bytes.saturating_add(row_bytes) > MAX_PANEL_BYTES {
                panel_truncated = true;
                self.truncated = true;
                break;
            }
            self.total_bytes = self.total_bytes.saturating_add(row_bytes);
            for ((_, values), vv) in cols.iter_mut().zip(row_vals) {
                values.push(vv);
            }
            if let Some(pr) = prow {
                preview_rows.push(pr);
            }
            count += 1;
        }
        if self.capture_preview && count > 0 {
            let col_trunc = col_names.len() > SUMMARY_MAX_COLS;
            let row_trunc = count > preview_rows.len() || panel_truncated;
            let candidate = VizDataPreview {
                columns: col_names
                    .into_iter()
                    .take(SUMMARY_MAX_COLS)
                    .map(|c| truncate_chars(&c, 48))
                    .collect(),
                shown_rows: preview_rows.len(),
                total_rows: count,
                truncated: row_trunc || col_trunc,
                rows: preview_rows,
            };
            let replace = match &self.preview {
                None => true,
                Some(prev) => {
                    (candidate.total_rows * candidate.columns.len())
                        >= (prev.total_rows * prev.columns.len())
                }
            };
            if replace {
                self.preview = Some(candidate);
            }
        }
        Ok(cols)
    }
}

fn sql_literal_for_frontmatter(v: &serde_json::Value) -> Option<String> {
    match v {
        serde_json::Value::String(s) => {
            if s.contains('\0') {
                return None;
            }
            Some(format!("'{}'", s.replace('\'', "''")))
        }
        serde_json::Value::Number(n) => {
            let s = n.to_string();
            s.parse::<f64>().ok().filter(|f| f.is_finite()).map(|_| s)
        }
        serde_json::Value::Bool(b) => Some(if *b { "TRUE" } else { "FALSE" }.to_owned()),
        _ => None,
    }
}

struct HydrationError {
    aliases: HashSet<String>,
    message: String,
    code: &'static str,
}

struct HydrationResult {
    tables: Vec<HydratedTable>,
    errors: Vec<HydrationError>,
}

fn normalize_duck_value_for_insert(v: &DuckValue) -> DuckValue {
    match v {
        DuckValue::Enum(s) => DuckValue::Text(s.clone()),
        DuckValue::Union(inner) => normalize_duck_value_for_insert(inner),
        DuckValue::List(items) => {
            DuckValue::List(items.iter().map(normalize_duck_value_for_insert).collect())
        }
        DuckValue::Array(items) => {
            DuckValue::Array(items.iter().map(normalize_duck_value_for_insert).collect())
        }
        DuckValue::Struct(fields) => DuckValue::Struct(duckdb::types::OrderedMap::from(
            fields
                .iter()
                .map(|(k, fv)| (k.clone(), normalize_duck_value_for_insert(fv)))
                .collect::<Vec<_>>(),
        )),
        other => other.clone(),
    }
}

fn setup_locked_sandbox(
    tables: &[HydratedTable],
    frontmatter: &serde_json::Value,
    deadline: Instant,
) -> Result<(Connection, HashSet<String>), String> {
    let conn = Connection::open_in_memory().map_err(|e| format!("viz sandbox init failed: {e}"))?;
    // Enforce resource limits BEFORE inserting any hydrated table data.
    conn.execute_batch(
        "SET memory_limit = '256MB'; \
         SET threads = 2; \
         SET max_temp_directory_size = '0B';",
    )
    .map_err(|e| format!("viz sandbox limits failed: {e}"))?;

    let mut truncated_aliases: HashSet<String> = HashSet::new();

    // Hydrate authorised tables preserving exact DuckDB types (DATE, DOUBLE, BIGINT, ...).
    for table in tables {
        if Instant::now() >= deadline {
            return Err("sandbox hydration timed out".to_owned());
        }
        if table.aliases.is_empty() || table.columns.is_empty() {
            continue;
        }
        if table.truncated {
            for a in &table.aliases {
                truncated_aliases.insert(a.to_ascii_lowercase());
            }
        }
        let primary = &table.aliases[0];
        let col_defs = table
            .columns
            .iter()
            .map(|(n, ty)| format!("{} {ty}", quote_ident(n)))
            .collect::<Vec<_>>()
            .join(", ");
        let create_sql = format!("CREATE TABLE {} ({col_defs})", quote_ident(primary));
        if let Err(e) = conn.execute_batch(&create_sql) {
            tracing::warn!(target: "escurel", table = primary, error = %e, "failed to create viz sandbox table");
            return Err(format!("failed to create sandbox table `{primary}`: {e}"));
        }
        if !table.rows.is_empty() {
            let placeholders = vec!["?"; table.columns.len()].join(", ");
            let insert_sql = format!(
                "INSERT INTO {} VALUES ({placeholders})",
                quote_ident(primary)
            );
            let mut stmt = conn.prepare(&insert_sql).map_err(|e| {
                format!("failed to prepare insert for sandbox table `{primary}`: {e}")
            })?;
            let in_tx = conn.execute_batch("BEGIN TRANSACTION;").is_ok();
            for (row_idx, row) in table.rows.iter().enumerate() {
                if row_idx % 64 == 0 && Instant::now() >= deadline {
                    if in_tx {
                        let _ = conn.execute_batch("ROLLBACK;");
                    }
                    return Err("sandbox hydration timed out".to_owned());
                }
                let normalized: Vec<DuckValue> =
                    row.iter().map(normalize_duck_value_for_insert).collect();
                let params: Vec<&dyn ToSql> = normalized.iter().map(|v| v as &dyn ToSql).collect();
                if let Err(e) = stmt.execute(params_from_iter(params.iter())) {
                    if in_tx {
                        let _ = conn.execute_batch("ROLLBACK;");
                    }
                    tracing::warn!(target: "escurel", table = primary, row = row_idx, error = %e, "viz sandbox row insert failed");
                    return Err(format!(
                        "failed to hydrate sandbox table `{primary}` at row {row_idx}: {e}"
                    ));
                }
            }
            if in_tx && let Err(e) = conn.execute_batch("COMMIT;") {
                let _ = conn.execute_batch("ROLLBACK;");
                return Err(format!("failed to commit sandbox table `{primary}`: {e}"));
            }
        }
        for alias in table.aliases.iter().skip(1) {
            let view_sql = format!(
                "CREATE VIEW {} AS SELECT * FROM {}",
                quote_ident(alias),
                quote_ident(primary)
            );
            if let Err(e) = conn.execute_batch(&view_sql) {
                return Err(format!(
                    "failed to create sandbox alias view `{alias}` for `{primary}`: {e}"
                ));
            }
        }
    }

    // Bind scalar page frontmatter values as session variables for `getvariable('...')`.
    if let Some(obj) = frontmatter.as_object() {
        for (k, v) in obj {
            if is_valid_identifier(k)
                && let Some(lit) = sql_literal_for_frontmatter(v)
            {
                let _ = conn.execute_batch(&format!("SET VARIABLE {k} = {lit};"));
            }
        }
    }

    // Lock down the sandbox BEFORE executing any page-authored SQL.
    conn.execute_batch(
        "SET enable_external_access = false; \
         SET lock_configuration = true;",
    )
    .map_err(|e| format!("viz sandbox lock failed: {e}"))?;

    Ok((conn, truncated_aliases))
}

fn tokenize_sql_statements(sql: &str) -> Vec<Vec<String>> {
    let mut statements = Vec::new();
    let mut tokens = Vec::new();
    let mut chars = sql.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == ';' {
            if !tokens.is_empty() {
                statements.push(std::mem::take(&mut tokens));
            }
            continue;
        }
        if ch.is_whitespace() || ch == '(' || ch == ')' || ch == ',' {
            continue;
        }
        if ch == '-' && chars.peek() == Some(&'-') {
            for c in chars.by_ref() {
                if c == '\n' {
                    break;
                }
            }
            continue;
        }
        if ch == '\'' {
            while let Some(sc) = chars.next() {
                if sc == '\'' {
                    if chars.peek() == Some(&'\'') {
                        chars.next();
                    } else {
                        break;
                    }
                }
            }
            continue;
        }
        if ch == '"' {
            let mut quoted = String::new();
            while let Some(qc) = chars.next() {
                if qc == '"' {
                    if chars.peek() == Some(&'"') {
                        chars.next();
                        quoted.push('"');
                    } else {
                        break;
                    }
                } else {
                    quoted.push(qc.to_ascii_lowercase());
                }
            }
            if !quoted.is_empty() {
                tokens.push(quoted);
            }
            continue;
        }
        let mut tok = String::new();
        tok.push(ch.to_ascii_lowercase());
        while let Some(&nc) = chars.peek() {
            if nc.is_ascii_alphanumeric() || nc == '_' {
                tok.push(nc.to_ascii_lowercase());
                chars.next();
            } else {
                break;
            }
        }
        tokens.push(tok);
    }
    if !tokens.is_empty() {
        statements.push(tokens);
    }
    statements
}

fn extract_stmt_target_relation(tokens: &[String]) -> Option<String> {
    let first = tokens.first().map(String::as_str)?;
    match first {
        "create" => {
            let mut j = 1;
            if tokens.get(j).map(String::as_str) == Some("or")
                && tokens.get(j + 1).map(String::as_str) == Some("replace")
            {
                j += 2;
            }
            if matches!(
                tokens.get(j).map(String::as_str),
                Some("temp" | "temporary")
            ) {
                j += 1;
            }
            if matches!(tokens.get(j).map(String::as_str), Some("table" | "view")) {
                j += 1;
                if tokens.get(j).map(String::as_str) == Some("if")
                    && tokens.get(j + 1).map(String::as_str) == Some("not")
                    && tokens.get(j + 2).map(String::as_str) == Some("exists")
                {
                    j += 3;
                }
                return tokens.get(j).cloned();
            }
            None
        }
        "insert" | "replace" => {
            let mut j = 1;
            if tokens.get(j).map(String::as_str) == Some("or") {
                j += 2;
            }
            if tokens.get(j).map(String::as_str) == Some("into") {
                j += 1;
            }
            tokens.get(j).cloned()
        }
        "update" => tokens.get(1).cloned(),
        "delete" => {
            if tokens.get(1).map(String::as_str) == Some("from") {
                tokens.get(2).cloned()
            } else {
                tokens.get(1).cloned()
            }
        }
        "merge" => {
            if tokens.get(1).map(String::as_str) == Some("into") {
                tokens.get(2).cloned()
            } else {
                tokens.get(1).cloned()
            }
        }
        "alter" => {
            if tokens.get(1).map(String::as_str) == Some("table") {
                tokens.get(2).cloned()
            } else {
                None
            }
        }
        _ => None,
    }
}

fn propagate_setup_truncation(
    blocks: &[VizBlock],
    truncated_aliases: &mut HashSet<String>,
) -> bool {
    if truncated_aliases.is_empty() {
        return false;
    }
    let setup_stmts: Vec<Vec<String>> = blocks
        .iter()
        .filter(|b| b.setup_only && !b.is_json_spec)
        .flat_map(|b| tokenize_sql_statements(&b.content))
        .collect();
    let mut all_truncated = false;
    let mut changed = true;
    while changed && !all_truncated {
        changed = false;
        for tokens in &setup_stmts {
            if !tokens.iter().any(|id| truncated_aliases.contains(id)) {
                continue;
            }
            match extract_stmt_target_relation(tokens) {
                Some(name) => {
                    if truncated_aliases.insert(name) {
                        changed = true;
                    }
                }
                None => {
                    all_truncated = true;
                    break;
                }
            }
        }
    }
    all_truncated
}

fn block_table_truncated(
    block: &VizBlock,
    truncated_aliases: &HashSet<String>,
    all_truncated: bool,
) -> bool {
    if all_truncated {
        return !block.is_json_spec;
    }
    if truncated_aliases.is_empty() || block.is_json_spec {
        return false;
    }
    block_identifiers(block)
        .iter()
        .any(|id| truncated_aliases.contains(id))
}

fn find_hydration_error<'a>(
    block: &VizBlock,
    hydration_errors: &'a [HydrationError],
) -> Option<&'a HydrationError> {
    if hydration_errors.is_empty() || block.is_json_spec {
        return None;
    }
    let ids = block_identifiers(block);
    hydration_errors
        .iter()
        .find(|e| e.aliases.iter().any(|a| ids.contains(a)))
}

#[cfg(test)]
fn run_sandboxed_blocks(
    blocks: &[VizBlock],
    tables: Vec<HydratedTable>,
    frontmatter: &serde_json::Value,
    opts: VizRenderOptions,
) -> Vec<RenderedVizBlock> {
    run_sandboxed_blocks_with_deadline(
        blocks,
        tables,
        &[],
        frontmatter,
        opts,
        Instant::now() + VIZ_TIMEOUT,
    )
}

fn run_sandboxed_blocks_with_deadline(
    blocks: &[VizBlock],
    tables: Vec<HydratedTable>,
    hydration_errors: &[HydrationError],
    frontmatter: &serde_json::Value,
    opts: VizRenderOptions,
    deadline: Instant,
) -> Vec<RenderedVizBlock> {
    let _conc_guard = SandboxConcurrencyGuard::enter();
    let (conn, mut truncated_aliases) = match setup_locked_sandbox(&tables, frontmatter, deadline) {
        Ok(v) => v,
        Err(msg) => {
            let code = if msg.contains("timed out") {
                "timeout"
            } else {
                "sandbox_blocked"
            };
            return blocks
                .iter()
                .filter(|b| !b.setup_only)
                .map(|b| RenderedVizBlock {
                    index: b.index,
                    label: b.label.clone(),
                    caption: b.caption.clone(),
                    kind: if b.is_json_spec {
                        "chart".to_owned()
                    } else {
                        classify_block_kind(&b.content)
                    },
                    src: None,
                    alt: None,
                    text_summary: None,
                    truncated: None,
                    active_filters: Vec::new(),
                    error: Some(msg.clone()),
                    error_code: Some(code.to_owned()),
                })
                .collect();
        }
    };
    let all_truncated = propagate_setup_truncation(blocks, &mut truncated_aliases);

    let remaining = deadline.saturating_duration_since(Instant::now());
    let mut watchdog = SessionWatchdog::arm_repeating(
        {
            let h = conn.interrupt_handle();
            move || h.interrupt()
        },
        remaining,
        WATCHDOG_REPEAT_INTERVAL,
    );

    let mut setup_error: Option<(String, &'static str)> = None;
    for b in blocks.iter().filter(|b| b.setup_only && !b.is_json_spec) {
        if watchdog.fired() || Instant::now() >= deadline {
            setup_error = Some((format!("setup chunk `{}` timed out", b.label), "timeout"));
            break;
        }
        if let Some(herr) = find_hydration_error(b, hydration_errors) {
            setup_error = Some((herr.message.clone(), herr.code));
            break;
        }
        if let Err(e) = conn.execute_batch(&b.content) {
            let timed_out = watchdog.fired() || Instant::now() >= deadline;
            let msg = if timed_out {
                format!("setup chunk `{}` timed out", b.label)
            } else {
                format!("setup chunk `{}` failed: {e}", b.label)
            };
            let code = classify_error_code(&msg, timed_out, true);
            setup_error = Some((msg, code));
            break;
        }
    }

    let mut results = Vec::new();
    let mut cumulative_svg_bytes = 0usize;

    for b in blocks.iter().filter(|b| !b.setup_only) {
        let kind = if b.is_json_spec {
            "chart".to_owned()
        } else {
            classify_block_kind(&b.content)
        };
        let table_trunc = block_table_truncated(b, &truncated_aliases, all_truncated);

        if watchdog.fired() || Instant::now() >= deadline {
            results.push(RenderedVizBlock {
                index: b.index,
                label: b.label.clone(),
                caption: b.caption.clone(),
                kind,
                src: None,
                alt: None,
                text_summary: None,
                truncated: Some(table_trunc),
                active_filters: Vec::new(),
                error: Some(format!("visualization `{}` timed out", b.label)),
                error_code: Some("timeout".to_owned()),
            });
            continue;
        }

        if b.is_json_spec {
            let rendered = render_spec_checked(&b.content, &RenderLimits::default()).and_then(
                |svg| {
                    validate_safe_svg(&svg)?;
                    if cumulative_svg_bytes.saturating_add(svg.len()) > MAX_PAGE_SVG_BYTES {
                        return Err(format!(
                            "page SVG output exceeds maximum size limit ({MAX_PAGE_SVG_BYTES} bytes)"
                        ));
                    }
                    let uri = encode_svg_data_uri(&svg)?;
                    let (desc, data_sum) = extract_svg_metadata(&svg);
                    Ok((uri, svg.len(), desc, data_sum))
                },
            );
            results.push(match rendered {
                Ok((src, svg_len, desc, data_sum)) => {
                    cumulative_svg_bytes += svg_len;
                    let alt = synthesize_alt(b, &kind, desc.as_deref(), data_sum.as_deref(), None);
                    let text_summary = desc.or(data_sum).unwrap_or_else(|| alt.clone());
                    RenderedVizBlock {
                        index: b.index,
                        label: b.label.clone(),
                        caption: b.caption.clone(),
                        kind,
                        src: Some(src),
                        alt: Some(alt),
                        text_summary: Some(truncate_chars(&text_summary, SUMMARY_MAX_BLOCK_CHARS)),
                        truncated: Some(false),
                        active_filters: Vec::new(),
                        error: None,
                        error_code: None,
                    }
                }
                Err(err) => {
                    let timed_out = watchdog.fired() || Instant::now() >= deadline;
                    let code = classify_error_code(&err, timed_out, false);
                    RenderedVizBlock {
                        index: b.index,
                        label: b.label.clone(),
                        caption: b.caption.clone(),
                        kind,
                        src: None,
                        alt: None,
                        text_summary: None,
                        truncated: Some(false),
                        active_filters: Vec::new(),
                        error: Some(err),
                        error_code: Some(code.to_owned()),
                    }
                }
            });
            continue;
        }

        if let Some((err, code)) = &setup_error {
            results.push(RenderedVizBlock {
                index: b.index,
                label: b.label.clone(),
                caption: b.caption.clone(),
                kind,
                src: None,
                alt: None,
                text_summary: None,
                truncated: Some(table_trunc),
                active_filters: Vec::new(),
                error: Some(err.clone()),
                error_code: Some((*code).to_owned()),
            });
            continue;
        }

        if let Some(herr) = find_hydration_error(b, hydration_errors) {
            results.push(RenderedVizBlock {
                index: b.index,
                label: b.label.clone(),
                caption: b.caption.clone(),
                kind,
                src: None,
                alt: None,
                text_summary: None,
                truncated: Some(table_trunc),
                active_filters: Vec::new(),
                error: Some(herr.message.clone()),
                error_code: Some(herr.code.to_owned()),
            });
            continue;
        }

        let eff_width = b.width.unwrap_or(opts.width).clamp(240, 1600);
        let multi = is_multi_panel_script(&b.content);
        let explicit_columns = viz_plan(&b.content)
            .iter()
            .any(|p| !p.setup && p.roles.iter().any(|(_, r)| matches!(r, Role::Columns)));
        let columns = if eff_width <= PHONE_STACK_MAX_WIDTH {
            1
        } else if explicit_columns {
            2
        } else {
            1
        };
        let dash_opts = DashboardOptions {
            width: eff_width,
            columns,
            panel_height: b.height.unwrap_or(DEFAULT_PANEL_HEIGHT).clamp(120, 1200),
            gap: 14,
            theme: Some(DEFAULT_LIGHT_THEME.to_owned()),
            variant: b.theme.unwrap_or(opts.theme).variant(),
            single: !multi,
            basemap: None,
            ..DashboardOptions::default()
        };
        let mut provider = DuckVizProvider::new(&conn, deadline, true);
        let rendered =
            render_dashboard_svg(&b.content, &mut provider, &dash_opts).and_then(|svg| {
                if !provider.errors.is_empty() {
                    return Err(provider.errors.join("; "));
                }
                let svg = strip_svg_anchors(&svg)?;
                validate_safe_svg(&svg)?;
                if cumulative_svg_bytes.saturating_add(svg.len()) > MAX_PAGE_SVG_BYTES {
                    return Err(format!(
                        "page SVG output exceeds maximum size limit ({MAX_PAGE_SVG_BYTES} bytes)"
                    ));
                }
                let uri = encode_svg_data_uri(&svg)?;
                let (desc, data_sum) = extract_svg_metadata(&svg);
                Ok((uri, svg.len(), desc, data_sum))
            });
        let truncated = table_trunc || provider.truncated;
        let active_filters = provider.active_filters;
        results.push(match rendered {
            Ok((src, svg_len, desc, data_sum)) => {
                cumulative_svg_bytes += svg_len;
                let row_count = provider.preview.as_ref().map(|p| p.total_rows);
                let alt = synthesize_alt(b, &kind, desc.as_deref(), data_sum.as_deref(), row_count);
                let text_summary = desc.or(data_sum).unwrap_or_else(|| {
                    synthesize_text_summary(&alt, provider.preview.as_ref(), &active_filters)
                });
                RenderedVizBlock {
                    index: b.index,
                    label: b.label.clone(),
                    caption: b.caption.clone(),
                    kind,
                    src: Some(src),
                    alt: Some(alt),
                    text_summary: Some(truncate_chars(&text_summary, SUMMARY_MAX_BLOCK_CHARS)),
                    truncated: Some(truncated),
                    active_filters,
                    error: None,
                    error_code: None,
                }
            }
            Err(err) => {
                let fired = watchdog.fired() || provider.timed_out || Instant::now() >= deadline;
                let msg = if fired {
                    format!("visualization `{}` timed out", b.label)
                } else {
                    err
                };
                let code = classify_error_code(&msg, fired, false);
                RenderedVizBlock {
                    index: b.index,
                    label: b.label.clone(),
                    caption: b.caption.clone(),
                    kind,
                    src: None,
                    alt: None,
                    text_summary: None,
                    truncated: Some(truncated),
                    active_filters,
                    error: Some(msg),
                    error_code: Some(code.to_owned()),
                }
            }
        });
    }

    watchdog.disarm();
    results
}

#[cfg(test)]
fn summarize_sandboxed_blocks(
    blocks: &[VizBlock],
    tables: Vec<HydratedTable>,
    frontmatter: &serde_json::Value,
    opts: VizSummaryOptions,
) -> Vec<VizBlockSummary> {
    summarize_sandboxed_blocks_with_deadline(
        blocks,
        tables,
        &[],
        frontmatter,
        opts,
        Instant::now() + VIZ_TIMEOUT,
    )
}

fn summarize_sandboxed_blocks_with_deadline(
    blocks: &[VizBlock],
    tables: Vec<HydratedTable>,
    hydration_errors: &[HydrationError],
    frontmatter: &serde_json::Value,
    opts: VizSummaryOptions,
    deadline: Instant,
) -> Vec<VizBlockSummary> {
    let _conc_guard = SandboxConcurrencyGuard::enter();
    let (conn, mut truncated_aliases) = match setup_locked_sandbox(&tables, frontmatter, deadline) {
        Ok(v) => v,
        Err(msg) => {
            let code = if msg.contains("timed out") {
                "timeout"
            } else {
                "sandbox_blocked"
            };
            let mut out = blocks
                .iter()
                .filter(|b| !b.setup_only)
                .map(|b| {
                    let kind = if b.is_json_spec {
                        "chart".to_owned()
                    } else {
                        classify_block_kind(&b.content)
                    };
                    VizBlockSummary {
                        index: b.index,
                        label: b.label.clone(),
                        kind,
                        caption: b.caption.clone(),
                        alt_hint: None,
                        text_summary: None,
                        data_preview: None,
                        truncated: None,
                        error: Some(msg.clone()),
                        error_code: Some(code.to_owned()),
                        hint: VIZ_SUMMARY_HINT.to_owned(),
                    }
                })
                .collect();
            enforce_summary_page_budget(&mut out);
            return out;
        }
    };
    let all_truncated = propagate_setup_truncation(blocks, &mut truncated_aliases);

    let remaining = deadline.saturating_duration_since(Instant::now());
    let mut watchdog = SessionWatchdog::arm_repeating(
        {
            let h = conn.interrupt_handle();
            move || h.interrupt()
        },
        remaining,
        WATCHDOG_REPEAT_INTERVAL,
    );

    let mut setup_error: Option<(String, &'static str)> = None;
    for b in blocks.iter().filter(|b| b.setup_only && !b.is_json_spec) {
        if watchdog.fired() || Instant::now() >= deadline {
            setup_error = Some((format!("setup chunk `{}` timed out", b.label), "timeout"));
            break;
        }
        if let Some(herr) = find_hydration_error(b, hydration_errors) {
            setup_error = Some((herr.message.clone(), herr.code));
            break;
        }
        if let Err(e) = conn.execute_batch(&b.content) {
            let timed_out = watchdog.fired() || Instant::now() >= deadline;
            let msg = if timed_out {
                format!("setup chunk `{}` timed out", b.label)
            } else {
                format!("setup chunk `{}` failed: {e}", b.label)
            };
            let code = classify_error_code(&msg, timed_out, true);
            setup_error = Some((msg, code));
            break;
        }
    }

    let mut out = Vec::new();
    for b in blocks.iter().filter(|b| !b.setup_only) {
        let kind = if b.is_json_spec {
            "chart".to_owned()
        } else {
            classify_block_kind(&b.content)
        };
        let table_trunc = block_table_truncated(b, &truncated_aliases, all_truncated);

        if watchdog.fired() || Instant::now() >= deadline {
            out.push(VizBlockSummary {
                index: b.index,
                label: b.label.clone(),
                kind,
                caption: b.caption.clone(),
                alt_hint: None,
                text_summary: None,
                data_preview: None,
                truncated: Some(table_trunc),
                error: Some(format!("visualization `{}` timed out", b.label)),
                error_code: Some("timeout".to_owned()),
                hint: VIZ_SUMMARY_HINT.to_owned(),
            });
            continue;
        }

        if b.is_json_spec {
            let res = render_spec_checked(&b.content, &RenderLimits::default()).and_then(|svg| {
                validate_safe_svg(&svg)?;
                Ok(extract_svg_metadata(&svg))
            });
            out.push(match res {
                Ok((desc, data_sum)) => {
                    let alt_hint =
                        synthesize_alt(b, &kind, desc.as_deref(), data_sum.as_deref(), None);
                    let text_summary = desc.or(data_sum).unwrap_or_else(|| alt_hint.clone());
                    VizBlockSummary {
                        index: b.index,
                        label: b.label.clone(),
                        kind,
                        caption: b.caption.clone(),
                        alt_hint: Some(alt_hint),
                        text_summary: Some(truncate_chars(&text_summary, SUMMARY_MAX_BLOCK_CHARS)),
                        data_preview: None,
                        truncated: Some(false),
                        error: None,
                        error_code: None,
                        hint: VIZ_SUMMARY_HINT.to_owned(),
                    }
                }
                Err(err) => {
                    let timed_out = watchdog.fired() || Instant::now() >= deadline;
                    let code = classify_error_code(&err, timed_out, false);
                    VizBlockSummary {
                        index: b.index,
                        label: b.label.clone(),
                        kind,
                        caption: b.caption.clone(),
                        alt_hint: None,
                        text_summary: None,
                        data_preview: None,
                        truncated: Some(false),
                        error: Some(err),
                        error_code: Some(code.to_owned()),
                        hint: VIZ_SUMMARY_HINT.to_owned(),
                    }
                }
            });
            continue;
        }

        if let Some((err, code)) = &setup_error {
            out.push(VizBlockSummary {
                index: b.index,
                label: b.label.clone(),
                kind,
                caption: b.caption.clone(),
                alt_hint: None,
                text_summary: None,
                data_preview: None,
                truncated: Some(table_trunc),
                error: Some(err.clone()),
                error_code: Some((*code).to_owned()),
                hint: VIZ_SUMMARY_HINT.to_owned(),
            });
            continue;
        }

        if let Some(herr) = find_hydration_error(b, hydration_errors) {
            out.push(VizBlockSummary {
                index: b.index,
                label: b.label.clone(),
                kind,
                caption: b.caption.clone(),
                alt_hint: None,
                text_summary: None,
                data_preview: None,
                truncated: Some(table_trunc),
                error: Some(herr.message.clone()),
                error_code: Some(herr.code.to_owned()),
                hint: VIZ_SUMMARY_HINT.to_owned(),
            });
            continue;
        }

        let eff_width = b.width.unwrap_or(opts.width).clamp(240, 1600);
        let multi = is_multi_panel_script(&b.content);
        let dash_opts = DashboardOptions {
            width: eff_width,
            columns: 1,
            panel_height: b.height.unwrap_or(DEFAULT_PANEL_HEIGHT).clamp(120, 1200),
            gap: 14,
            theme: Some(DEFAULT_LIGHT_THEME.to_owned()),
            variant: b.theme.unwrap_or(opts.theme).variant(),
            single: !multi,
            basemap: None,
            ..DashboardOptions::default()
        };
        let mut provider = DuckVizProvider::new(&conn, deadline, true);
        let rendered =
            render_dashboard_svg(&b.content, &mut provider, &dash_opts).and_then(|svg| {
                if !provider.errors.is_empty() {
                    return Err(provider.errors.join("; "));
                }
                let svg = strip_svg_anchors(&svg)?;
                validate_safe_svg(&svg)?;
                Ok(extract_svg_metadata(&svg))
            });
        let truncated = table_trunc
            || provider.truncated
            || provider.preview.as_ref().is_some_and(|p| p.truncated);
        out.push(match rendered {
            Ok((desc, data_sum)) => {
                let row_count = provider.preview.as_ref().map(|p| p.total_rows);
                let alt_hint =
                    synthesize_alt(b, &kind, desc.as_deref(), data_sum.as_deref(), row_count);
                let text_summary = desc.or(data_sum).unwrap_or_else(|| {
                    synthesize_text_summary(
                        &alt_hint,
                        provider.preview.as_ref(),
                        &provider.active_filters,
                    )
                });
                VizBlockSummary {
                    index: b.index,
                    label: b.label.clone(),
                    kind,
                    caption: b.caption.clone(),
                    alt_hint: Some(alt_hint),
                    text_summary: Some(truncate_chars(&text_summary, SUMMARY_MAX_BLOCK_CHARS)),
                    data_preview: provider.preview,
                    truncated: Some(truncated),
                    error: None,
                    error_code: None,
                    hint: VIZ_SUMMARY_HINT.to_owned(),
                }
            }
            Err(err) => {
                let fired = watchdog.fired() || provider.timed_out || Instant::now() >= deadline;
                let msg = if fired {
                    format!("visualization `{}` timed out", b.label)
                } else {
                    err
                };
                let code = classify_error_code(&msg, fired, false);
                VizBlockSummary {
                    index: b.index,
                    label: b.label.clone(),
                    kind,
                    caption: b.caption.clone(),
                    alt_hint: None,
                    text_summary: None,
                    data_preview: provider.preview,
                    truncated: Some(truncated),
                    error: Some(msg),
                    error_code: Some(code.to_owned()),
                    hint: VIZ_SUMMARY_HINT.to_owned(),
                }
            }
        });
    }

    watchdog.disarm();
    enforce_summary_page_budget(&mut out);
    out
}

fn cap_summary_fields(s: &mut VizBlockSummary, label_max: usize, meta_max: usize, err_max: usize) {
    let mut trimmed = false;
    let new_label = truncate_chars(&s.label, label_max);
    if new_label != s.label {
        s.label = new_label;
        trimmed = true;
    }
    if let Some(c) = s.caption.as_mut() {
        let nc = truncate_chars(c, meta_max);
        if nc != *c {
            *c = nc;
            trimmed = true;
        }
    }
    if let Some(a) = s.alt_hint.as_mut() {
        let na = truncate_chars(a, meta_max);
        if na != *a {
            *a = na;
            trimmed = true;
        }
    }
    if let Some(e) = s.error.as_mut() {
        let ne = truncate_chars(e, err_max);
        if ne != *e {
            *e = ne;
            trimmed = true;
        }
    }
    if let Some(p) = s.data_preview.as_mut() {
        for col in &mut p.columns {
            let nc = truncate_chars(col, 48);
            if nc != *col {
                *col = nc;
                trimmed = true;
            }
        }
        for row in &mut p.rows {
            for cell in row.iter_mut() {
                let capped = cap_preview_json(cell.clone(), SUMMARY_MAX_CELL_CHARS);
                if capped != *cell {
                    *cell = capped;
                    p.truncated = true;
                    trimmed = true;
                }
            }
        }
    }
    if trimmed {
        s.truncated = Some(true);
    }
}

fn enforce_summary_page_budget(summaries: &mut Vec<VizBlockSummary>) {
    let serialized_len = |items: &[VizBlockSummary]| {
        serde_json::to_vec(items)
            .map(|b| b.len())
            .unwrap_or(usize::MAX)
    };
    // Pass 0: always cap individual metadata/preview cell strings.
    for s in summaries.iter_mut() {
        cap_summary_fields(s, 64, 240, 240);
        if let Some(t) = s.text_summary.as_mut() {
            let nt = truncate_chars(t, SUMMARY_MAX_BLOCK_CHARS);
            if nt != *t {
                *t = nt;
                s.truncated = Some(true);
            }
        }
    }
    if serialized_len(summaries) <= SUMMARY_MAX_PAGE_BYTES {
        return;
    }
    // Pass 1: trim preview rows to 3 per block.
    for s in summaries.iter_mut() {
        if let Some(p) = s.data_preview.as_mut()
            && p.rows.len() > 3
        {
            p.rows.truncate(3);
            p.shown_rows = p.rows.len();
            p.truncated = true;
            s.truncated = Some(true);
        }
    }
    if serialized_len(summaries) <= SUMMARY_MAX_PAGE_BYTES {
        return;
    }
    // Pass 2: drop data previews entirely and cap text/meta tighter.
    for s in summaries.iter_mut() {
        if s.data_preview.take().is_some() {
            s.truncated = Some(true);
        }
        if let Some(t) = s.text_summary.as_mut() {
            *t = truncate_chars(t, 200);
        }
        cap_summary_fields(s, 48, 120, 120);
    }
    if serialized_len(summaries) <= SUMMARY_MAX_PAGE_BYTES {
        return;
    }
    // Pass 3: reduce each block to a compact stub with truncated: true.
    for s in summaries.iter_mut() {
        s.caption = None;
        s.alt_hint = None;
        s.text_summary = None;
        s.label = truncate_chars(&s.label, 32);
        if let Some(e) = s.error.as_mut() {
            *e = truncate_chars(e, 80);
        }
        s.hint = "Pass render_viz: true.".to_owned();
        s.truncated = Some(true);
    }
    if serialized_len(summaries) <= SUMMARY_MAX_PAGE_BYTES {
        return;
    }
    // Pass 4: too many blocks to fit even as stubs — drop trailing blocks and record an explicit marker.
    let mut omitted = 0usize;
    while !summaries.is_empty() && serialized_len(summaries) > SUMMARY_MAX_PAGE_BYTES {
        summaries.pop();
        omitted += 1;
        if let Some(last) = summaries.last_mut() {
            last.label = format!("... (+{omitted} omitted)");
            last.caption = None;
            last.alt_hint = None;
            last.text_summary = None;
            last.data_preview = None;
            last.error = None;
            last.error_code = None;
            last.truncated = Some(true);
            last.hint = format!("{omitted} block(s) omitted to fit 8 KiB summary budget.");
        }
    }
}

fn build_rows_acl_frontmatter(
    columns: &[(String, String)],
    row: &[DuckValue],
    project: &BTreeMap<String, String>,
) -> serde_json::Value {
    let mut fm = serde_json::Map::new();
    if project.is_empty() {
        for ((col_name, _), val) in columns.iter().zip(row.iter()) {
            fm.insert(col_name.to_ascii_lowercase(), duck_value_to_json(val));
        }
    } else {
        for ((col_name, _), val) in columns.iter().zip(row.iter()) {
            if let Some(field) = project.get(col_name) {
                fm.insert(field.clone(), duck_value_to_json(val));
            }
        }
    }
    serde_json::Value::Object(fm)
}

impl Indexer {
    async fn may_read_in_acl_ctx(
        &self,
        acl_ctx: Option<&AclContext>,
        caller: &AclCaller<'_>,
        skill: &str,
        fm: &serde_json::Value,
    ) -> bool {
        if caller.is_admin {
            return true;
        }
        let Some(ctx) = acl_ctx else {
            return false;
        };
        self.may_read_instance_in(ctx, caller, skill, fm)
            .await
            .unwrap_or(false)
    }

    async fn hydrate_viz_tables(
        &self,
        blocks: &[VizBlock],
        caller: &AclCaller<'_>,
        deadline: Instant,
    ) -> HydrationResult {
        let refs = referenced_identifiers(blocks);
        let mut tables: Vec<HydratedTable> = Vec::new();
        let mut errors: Vec<HydrationError> = Vec::new();
        let mut seen_aliases: HashSet<String> = HashSet::new();
        let mut total_bytes: usize = 0;

        let skills = self.list_skills().await.unwrap_or_default();
        let acl_ctx: Option<AclContext> = if caller.is_admin {
            None
        } else {
            self.acl_context(caller, &skills).await.ok()
        };

        // 1. Hydrate referenced `sql_view` skills with `instances: rows`.
        for s in &skills {
            if s.backend.kind != BackendKind::SqlView || s.backend.rows.is_none() {
                continue;
            }
            let Ok(Some(src)) = self.rows_source(&s.id).await else {
                continue;
            };
            let skill_lc = s.id.to_ascii_lowercase();
            let view_lc = src.view.to_ascii_lowercase();
            if !refs.contains(&skill_lc) && !refs.contains(&view_lc) {
                continue;
            }
            let mut err_aliases = HashSet::new();
            err_aliases.insert(skill_lc.clone());
            err_aliases.insert(view_lc.clone());

            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                errors.push(HydrationError {
                    aliases: err_aliases,
                    message: format!("hydration timed out for `{}`", s.id),
                    code: "timeout",
                });
                continue;
            }
            let mat_res = crate::backend::sql_view::materialise_view_on_with_deadline(
                self, &src.view, &src.sql, false, deadline,
            )
            .await;
            if let Err(err) = mat_res {
                let msg = err.to_string();
                if msg.contains("did not answer within") || Instant::now() >= deadline {
                    errors.push(HydrationError {
                        aliases: err_aliases,
                        message: format!("source materialisation timed out for `{}`", s.id),
                        code: "timeout",
                    });
                } else {
                    tracing::warn!(
                        target: "escurel",
                        skill = %s.id,
                        view = %src.view,
                        error = %err,
                        "viz sandbox skipped sql_view skill materialisation"
                    );
                    errors.push(HydrationError {
                        aliases: err_aliases,
                        message: format!("source unavailable for `{}`: {err}", s.id),
                        code: "source_unavailable",
                    });
                }
                continue;
            }

            let projected_cols: Option<HashSet<String>> = if src.project.is_empty() {
                None
            } else {
                Some(src.project.keys().cloned().collect())
            };
            if Instant::now() >= deadline {
                errors.push(HydrationError {
                    aliases: err_aliases,
                    message: format!("hydration timed out for `{}`", s.id),
                    code: "timeout",
                });
                continue;
            }
            let budget_left = MAX_HYDRATE_TOTAL_BYTES.saturating_sub(total_bytes);
            let (columns, raw_rows, truncated, read_bytes) = match read_view_typed(
                self,
                &src.view,
                projected_cols.as_ref(),
                MAX_VIZ_HYDRATE_ROWS,
                budget_left,
                deadline,
            )
            .await
            {
                Ok(v) => v,
                Err(err) => {
                    let timed_out =
                        Instant::now() >= deadline || err.contains("did not answer within");
                    errors.push(HydrationError {
                        aliases: err_aliases,
                        message: format!("failed to read `{}`: {err}", s.id),
                        code: if timed_out {
                            "timeout"
                        } else {
                            "source_unavailable"
                        },
                    });
                    continue;
                }
            };
            total_bytes = total_bytes.saturating_add(read_bytes);

            // Enforce per-row ACL fail-closed before copying into the sandbox,
            // matching `rows.rs::read_record` frontmatter construction.
            let allowed_rows = if caller.is_admin {
                raw_rows
            } else {
                let mut filtered = Vec::with_capacity(raw_rows.len());
                for row in raw_rows {
                    if Instant::now() >= deadline {
                        errors.push(HydrationError {
                            aliases: err_aliases,
                            message: format!("hydration ACL check timed out for `{}`", s.id),
                            code: "timeout",
                        });
                        filtered.clear();
                        break;
                    }
                    let fm = build_rows_acl_frontmatter(&columns, &row, &src.project);
                    if self
                        .may_read_in_acl_ctx(acl_ctx.as_ref(), caller, &src.skill, &fm)
                        .await
                    {
                        filtered.push(row);
                    }
                }
                filtered
            };
            let mut aliases = Vec::new();
            for cand in [s.id.clone(), src.view.clone()] {
                let lc = cand.to_ascii_lowercase();
                if seen_aliases.insert(lc) {
                    aliases.push(cand);
                }
            }
            if !aliases.is_empty() && !columns.is_empty() {
                tables.push(HydratedTable {
                    aliases,
                    columns,
                    rows: allowed_rows,
                    truncated,
                });
            }
        }

        // 2. Hydrate referenced whole-view `sql_view` overlay instances (filter & budget while reading).
        let overlay_candidates: Vec<(String, String, Option<String>, String, serde_json::Value)> =
            match tokio::time::timeout_at(
                tokio::time::Instant::from_std(deadline),
                self.conn.lock(),
            )
            .await
            {
                Ok(conn) => {
                    let rem = deadline.saturating_duration_since(Instant::now());
                    if rem.is_zero() {
                        Vec::new()
                    } else {
                        let sql = "SELECT page_id, skill, slug, json_extract_string(frontmatter, '$.backend_ref.view'), frontmatter::VARCHAR \
                                   FROM pages WHERE page_type = 'instance' \
                                   AND json_extract_string(frontmatter, '$.backend_ref.kind') = 'sql_view'";
                        let mut matched_rows = Vec::new();
                        let mut meta_bytes = total_bytes;
                        let _: Result<(), crate::backend::sql_view::SqlViewError> =
                            with_statement_timeout(&conn, rem, || {
                                let mut stmt = conn.prepare(sql)?;
                                let mut iter = stmt.query([])?;
                                while let Some(r) = iter.next()? {
                                    if Instant::now() >= deadline {
                                        break;
                                    }
                                    let view: Option<String> = r.get(3)?;
                                    let Some(view) = view else {
                                        continue;
                                    };
                                    if !is_managed_view(&view) {
                                        continue;
                                    }
                                    let slug: Option<String> = r.get(2)?;
                                    let view_lc = view.to_ascii_lowercase();
                                    let slug_lc = slug.as_deref().map(str::to_ascii_lowercase);
                                    let matched = refs.contains(&view_lc)
                                        || slug_lc.as_deref().is_some_and(|sl| refs.contains(sl));
                                    if !matched {
                                        continue;
                                    }
                                    let fm_s: String = r.get(4)?;
                                    if meta_bytes.saturating_add(fm_s.len())
                                        > MAX_HYDRATE_TOTAL_BYTES
                                    {
                                        break;
                                    }
                                    meta_bytes = meta_bytes.saturating_add(fm_s.len());
                                    let page_id: String = r.get(0)?;
                                    let skill: String = r.get(1)?;
                                    let Ok(fm) = serde_json::from_str::<serde_json::Value>(&fm_s)
                                    else {
                                        continue;
                                    };
                                    matched_rows.push((page_id, skill, slug, view, fm));
                                }
                                Ok(())
                            });
                        matched_rows
                    }
                }
                Err(_) => Vec::new(),
            };
        for (page_id, skill, slug, view, fm) in overlay_candidates {
            let view_lc = view.to_ascii_lowercase();
            if !self
                .is_owned_sql_view(&page_id, &skill, &view)
                .await
                .unwrap_or(false)
            {
                continue;
            }
            if !self
                .may_read_in_acl_ctx(acl_ctx.as_ref(), caller, &skill, &fm)
                .await
            {
                continue;
            }
            let mut err_aliases = HashSet::new();
            err_aliases.insert(view_lc.clone());
            if let Some(sl) = slug.as_deref() {
                err_aliases.insert(sl.to_ascii_lowercase());
            }
            if Instant::now() >= deadline {
                errors.push(HydrationError {
                    aliases: err_aliases,
                    message: format!("hydration timed out for `{view}`"),
                    code: "timeout",
                });
                continue;
            }
            let budget_left = MAX_HYDRATE_TOTAL_BYTES.saturating_sub(total_bytes);
            let (columns, rows, truncated, read_bytes) = match read_view_typed(
                self,
                &view,
                None,
                MAX_VIZ_HYDRATE_ROWS,
                budget_left,
                deadline,
            )
            .await
            {
                Ok(v) => v,
                Err(err) => {
                    let timed_out =
                        Instant::now() >= deadline || err.contains("did not answer within");
                    errors.push(HydrationError {
                        aliases: err_aliases,
                        message: format!("failed to read `{view}`: {err}"),
                        code: if timed_out {
                            "timeout"
                        } else {
                            "source_unavailable"
                        },
                    });
                    continue;
                }
            };
            total_bytes = total_bytes.saturating_add(read_bytes);
            let mut aliases = Vec::new();
            if let Some(sl) = slug
                && seen_aliases.insert(sl.to_ascii_lowercase())
            {
                aliases.push(sl);
            }
            if seen_aliases.insert(view_lc) {
                aliases.push(view);
            }
            if !aliases.is_empty() && !columns.is_empty() {
                tables.push(HydratedTable {
                    aliases,
                    columns,
                    rows,
                    truncated,
                });
            }
        }

        // 3. Optional ACL-filtered `corpus_pages` snapshot (enforce deadline & byte budget while reading).
        if refs.contains("corpus_pages") {
            let limit_plus_one = MAX_CORPUS_PAGES_ROWS + 1;
            let mut truncated = false;
            let mut raw_pages: Vec<(String, String, String, String, serde_json::Value)> =
                Vec::new();
            match tokio::time::timeout_at(
                tokio::time::Instant::from_std(deadline),
                self.conn.lock(),
            )
            .await
            {
                Ok(conn) => {
                    let rem = deadline.saturating_duration_since(Instant::now());
                    if rem.is_zero() {
                        truncated = true;
                    } else {
                        let sql = format!(
                            "SELECT page_id, skill, coalesce(slug, ''), frontmatter::VARCHAR \
                             FROM pages WHERE page_type = 'instance' LIMIT {limit_plus_one}"
                        );
                        let mut meta_bytes = total_bytes;
                        let _: Result<(), crate::backend::sql_view::SqlViewError> =
                            with_statement_timeout(&conn, rem, || {
                                let mut stmt = conn.prepare(&sql)?;
                                let mut iter = stmt.query([])?;
                                while let Some(r) = iter.next()? {
                                    if Instant::now() >= deadline {
                                        truncated = true;
                                        break;
                                    }
                                    if raw_pages.len() >= MAX_CORPUS_PAGES_ROWS {
                                        truncated = true;
                                        break;
                                    }
                                    let pid: String = r.get(0)?;
                                    let skill: String = r.get(1)?;
                                    let slug: String = r.get(2)?;
                                    let fm_s: String = r.get(3)?;
                                    let row_est = pid
                                        .len()
                                        .saturating_add(skill.len())
                                        .saturating_add(slug.len())
                                        .saturating_add(fm_s.len());
                                    if meta_bytes.saturating_add(row_est) > MAX_HYDRATE_TOTAL_BYTES
                                    {
                                        truncated = true;
                                        break;
                                    }
                                    let Ok(fm) = serde_json::from_str::<serde_json::Value>(&fm_s)
                                    else {
                                        continue;
                                    };
                                    meta_bytes = meta_bytes.saturating_add(row_est);
                                    let title = fm
                                        .get("title")
                                        .and_then(serde_json::Value::as_str)
                                        .unwrap_or(&slug)
                                        .to_owned();
                                    raw_pages.push((pid, skill, slug, title, fm));
                                }
                                Ok(())
                            });
                    }
                }
                Err(_) => {
                    truncated = true;
                }
            }
            let mut rows = Vec::new();
            for (pid, skill, slug, title, fm) in raw_pages {
                if Instant::now() >= deadline {
                    truncated = true;
                    break;
                }
                if self
                    .may_read_in_acl_ctx(acl_ctx.as_ref(), caller, &skill, &fm)
                    .await
                {
                    let status = fm
                        .get("status")
                        .and_then(serde_json::Value::as_str)
                        .unwrap_or("")
                        .to_owned();
                    let fm_text = fm.to_string();
                    let row = vec![
                        DuckValue::Text(pid),
                        DuckValue::Text(skill),
                        DuckValue::Text(slug),
                        DuckValue::Text(title),
                        DuckValue::Text(status),
                        DuckValue::Text(fm_text),
                    ];
                    let rbytes: usize = row
                        .iter()
                        .map(estimate_duck_value_bytes)
                        .fold(0usize, usize::saturating_add);
                    if total_bytes.saturating_add(rbytes) > MAX_HYDRATE_TOTAL_BYTES {
                        truncated = true;
                        break;
                    }
                    total_bytes = total_bytes.saturating_add(rbytes);
                    rows.push(row);
                }
            }
            if seen_aliases.insert("corpus_pages".to_owned()) {
                tables.push(HydratedTable {
                    aliases: vec!["corpus_pages".to_owned()],
                    columns: vec![
                        ("page_id".to_owned(), "VARCHAR".to_owned()),
                        ("skill".to_owned(), "VARCHAR".to_owned()),
                        ("slug".to_owned(), "VARCHAR".to_owned()),
                        ("title".to_owned(), "VARCHAR".to_owned()),
                        ("status".to_owned(), "VARCHAR".to_owned()),
                        ("frontmatter".to_owned(), "VARCHAR".to_owned()),
                    ],
                    rows,
                    truncated,
                });
            }
        }

        HydrationResult { tables, errors }
    }

    /// Render all embedded `anofox-visualization` blocks in a Markdown page body
    /// inside an ephemeral, locked-down in-memory DuckDB sandbox containing only
    /// ACL-authorised views referenced by the page.
    pub async fn render_page_viz(
        &self,
        body: &str,
        frontmatter: &serde_json::Value,
        caller: &AclCaller<'_>,
        opts: &VizRenderOptions,
    ) -> Vec<RenderedVizBlock> {
        let blocks = extract_viz_blocks(body);
        if !blocks.iter().any(|b| !b.setup_only) {
            return Vec::new();
        }
        let deadline = Instant::now() + VIZ_TIMEOUT;
        let permit = match tokio::time::timeout_at(
            tokio::time::Instant::from_std(deadline),
            VIZ_SEMAPHORE.acquire(),
        )
        .await
        {
            Ok(Ok(p)) => p,
            _ => {
                return blocks
                    .into_iter()
                    .filter(|b| !b.setup_only)
                    .map(|b| RenderedVizBlock {
                        index: b.index,
                        label: b.label,
                        caption: b.caption,
                        kind: if b.is_json_spec {
                            "chart".to_owned()
                        } else {
                            classify_block_kind(&b.content)
                        },
                        src: None,
                        alt: None,
                        text_summary: None,
                        truncated: None,
                        active_filters: Vec::new(),
                        error: Some("visualization timed out waiting for sandbox".to_owned()),
                        error_code: Some("timeout".to_owned()),
                    })
                    .collect();
            }
        };
        let hydrated = self.hydrate_viz_tables(&blocks, caller, deadline).await;
        let fm_owned = frontmatter.clone();
        let opts_owned = *opts;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            run_sandboxed_blocks_with_deadline(
                &blocks,
                hydrated.tables,
                &hydrated.errors,
                &fm_owned,
                opts_owned,
                deadline,
            )
        })
        .await
        .unwrap_or_else(|e| {
            vec![RenderedVizBlock {
                index: 0,
                label: "viz-0".to_owned(),
                caption: None,
                kind: "chart".to_owned(),
                src: None,
                alt: None,
                text_summary: None,
                truncated: None,
                active_filters: Vec::new(),
                error: Some(format!("viz worker failed: {e}")),
                error_code: Some("sql_error".to_owned()),
            }]
        })
    }

    /// Evaluate visualization blocks inside the locked sandbox and return compact
    /// summaries + capped data previews without base64 SVG payloads.
    pub async fn summarize_page_viz(
        &self,
        body: &str,
        frontmatter: &serde_json::Value,
        caller: &AclCaller<'_>,
        opts: &VizSummaryOptions,
    ) -> Vec<VizBlockSummary> {
        let blocks = extract_viz_blocks(body);
        if !blocks.iter().any(|b| !b.setup_only) {
            return Vec::new();
        }
        let deadline = Instant::now() + VIZ_TIMEOUT;
        let permit = match tokio::time::timeout_at(
            tokio::time::Instant::from_std(deadline),
            VIZ_SEMAPHORE.acquire(),
        )
        .await
        {
            Ok(Ok(p)) => p,
            _ => {
                let mut out = blocks
                    .into_iter()
                    .filter(|b| !b.setup_only)
                    .map(|b| VizBlockSummary {
                        index: b.index,
                        label: b.label,
                        kind: if b.is_json_spec {
                            "chart".to_owned()
                        } else {
                            classify_block_kind(&b.content)
                        },
                        caption: b.caption,
                        alt_hint: None,
                        text_summary: None,
                        data_preview: None,
                        truncated: None,
                        error: Some("visualization timed out waiting for sandbox".to_owned()),
                        error_code: Some("timeout".to_owned()),
                        hint: VIZ_SUMMARY_HINT.to_owned(),
                    })
                    .collect();
                enforce_summary_page_budget(&mut out);
                return out;
            }
        };
        let hydrated = self.hydrate_viz_tables(&blocks, caller, deadline).await;
        let fm_owned = frontmatter.clone();
        let opts_owned = *opts;
        tokio::task::spawn_blocking(move || {
            let _permit = permit;
            summarize_sandboxed_blocks_with_deadline(
                &blocks,
                hydrated.tables,
                &hydrated.errors,
                &fm_owned,
                opts_owned,
                deadline,
            )
        })
        .await
        .unwrap_or_else(|e| {
            vec![VizBlockSummary {
                index: 0,
                label: "viz-0".to_owned(),
                kind: "chart".to_owned(),
                caption: None,
                alt_hint: None,
                text_summary: None,
                data_preview: None,
                truncated: None,
                error: Some(format!("viz worker failed: {e}")),
                error_code: Some("sql_error".to_owned()),
                hint: VIZ_SUMMARY_HINT.to_owned(),
            }]
        })
    }
}

async fn read_view_typed(
    indexer: &Indexer,
    view: &str,
    projected_cols: Option<&HashSet<String>>,
    limit: usize,
    max_bytes: usize,
    deadline: Instant,
) -> Result<(Vec<(String, String)>, Vec<Vec<DuckValue>>, bool, usize), String> {
    if !is_managed_view(view) {
        return Err(format!("refusing non-managed view {view:?}"));
    }
    let conn = tokio::time::timeout_at(
        tokio::time::Instant::from_std(deadline),
        indexer.conn.lock(),
    )
    .await
    .map_err(|_| format!("read `{view}` did not answer within timeout"))?;
    let timeout = deadline.saturating_duration_since(Instant::now());
    if timeout.is_zero() {
        return Err(format!("read `{view}` did not answer within timeout"));
    }
    let res: Result<_, crate::backend::sql_view::SqlViewError> = with_statement_timeout(
        &conn,
        timeout,
        || {
            let all_columns = describe(&conn, view)?;
            let columns: Vec<(String, String)> = match projected_cols {
                None => all_columns,
                Some(allowed) => all_columns
                    .into_iter()
                    .filter(|(name, _)| allowed.contains(name))
                    .collect(),
            };
            if columns.is_empty() {
                return Ok((columns, Vec::new(), false, 0usize));
            }
            if columns.len() > MAX_HYDRATE_COLUMNS {
                return Err(crate::backend::sql_view::SqlViewError::InvalidBinding(
                    format!(
                        "view `{view}` has {} columns, exceeding maximum ({MAX_HYDRATE_COLUMNS})",
                        columns.len()
                    ),
                ));
            }
            let select_list = columns
                .iter()
                .map(|(n, _)| quote_ident(n))
                .collect::<Vec<_>>()
                .join(", ");
            let limit_plus_one = limit.saturating_add(1);
            let sql = format!("SELECT {select_list} FROM {view} LIMIT {limit_plus_one}");
            let mut stmt = conn.prepare(&sql)?;
            let mut rows_iter = stmt.query([])?;
            let mut rows = Vec::new();
            let mut truncated = false;
            let mut total_bytes = 0usize;
            while let Some(row) = rows_iter.next()? {
                if rows.len() >= limit {
                    truncated = true;
                    break;
                }
                let mut vals = Vec::with_capacity(columns.len());
                let mut row_bytes = 0usize;
                for i in 0..columns.len() {
                    let v: DuckValue = row.get(i)?;
                    let cbytes = estimate_duck_value_bytes(&v);
                    if cbytes > MAX_HYDRATE_CELL_BYTES {
                        return Err(crate::backend::sql_view::SqlViewError::InvalidBinding(
                            format!(
                                "view `{view}` cell exceeds maximum size ({MAX_HYDRATE_CELL_BYTES} bytes)"
                            ),
                        ));
                    }
                    row_bytes = row_bytes.saturating_add(cbytes);
                    vals.push(v);
                }
                if total_bytes.saturating_add(row_bytes) > max_bytes {
                    truncated = true;
                    break;
                }
                total_bytes = total_bytes.saturating_add(row_bytes);
                rows.push(vals);
            }
            Ok((columns, rows, truncated, total_bytes))
        },
    );
    res.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Migrator;
    use crate::backend::{SqlConnector, SqlViewBackend, SqlViewBinding};
    use escurel_embed::{Embedder, ZeroEmbedder};
    use escurel_storage::{FsStore, LaneStore};
    use std::sync::Arc;

    fn test_indexer() -> (Arc<Indexer>, tempfile::TempDir) {
        let store_dir = tempfile::tempdir().unwrap();
        let store: Arc<dyn LaneStore> = Arc::new(FsStore::new(store_dir.path().to_path_buf()));
        let embedder: Arc<dyn Embedder> = Arc::new(ZeroEmbedder::default());
        let conn = Connection::open_in_memory().unwrap();
        Migrator::up(&conn).unwrap();
        let idx = Arc::new(Indexer::new(store, embedder, conn, "test").unwrap());
        (idx, store_dir)
    }

    fn decode_data_svg(uri: &str) -> String {
        let b64 = uri
            .strip_prefix("data:image/svg+xml;base64,")
            .expect("svg data uri");
        let bytes = BASE64.decode(b64).expect("valid base64");
        String::from_utf8(bytes).expect("utf8 svg")
    }

    #[test]
    fn extracts_viz_blocks_and_ignores_plain_sql() {
        let md = r#"
# Report

```sql
SELECT * FROM plain_example;
```

```{sql}
#| include: false
CREATE TEMP TABLE t AS SELECT 'a' AS k, 3 AS v;
```

```{sql}
#| label: fig-bars
#| fig-cap: "Bars by key"
#| height: 280
SELECT k::XAXIS, v::BARCHART FROM t;
```

```anofox-viz
#| tbl-cap: Summary table
SELECT 'Fasteners' AS "Supplier"::TABLE, 92 AS "On time %";
```
"#;
        let blocks = extract_viz_blocks(md);
        assert_eq!(blocks.len(), 3, "plain sql must be ignored");
        assert!(blocks[0].setup_only);
        assert!(!blocks[1].setup_only);
        assert_eq!(blocks[1].index, 0);
        assert_eq!(blocks[1].label, "fig-bars");
        assert_eq!(blocks[1].caption.as_deref(), Some("Bars by key"));
        assert_eq!(blocks[1].height, Some(280));
        assert_eq!(blocks[2].index, 1);
        assert_eq!(blocks[2].caption.as_deref(), Some("Summary table"));
    }

    #[tokio::test]
    async fn renders_bar_kpi_and_sparkline_table_to_safe_svg() {
        let (idx, _dir) = test_indexer();
        let md = r#"
```{sql}
#| label: fig-sales
SELECT k::XAXIS, v::BARCHART, 'Units'::TITLE
FROM (VALUES ('Fasteners', 10), ('Castings', 24)) t(k, v);
```

```{sql}
#| label: kpi-strip
SELECT 'Summary'::GROUP;
SELECT 92::PERCENT, 88::DELTA, 'On time'::LABEL, '<80:bad; <90:warn; good'::THRESHOLDS;
SELECT 14.5::METRIC, 13.0::DELTA_LOWER_GOOD, 'Mean LT'::LABEL;
SELECT 1::ENDGROUP;
```

```{sql}
#| label: tbl-score
SELECT supplier AS "Supplier"::TABLE,
       status AS "Status"::BADGE,
       trend AS "Monthly"::SPARKLINE
FROM (VALUES ('Castings', 'late', [13.5, 14.2, 16.0, 19.4])) t(supplier, status, trend);
```
"#;
        let caller = AclCaller {
            subject: "admin",
            is_admin: true,
            ..Default::default()
        };
        let rendered = idx
            .render_page_viz(
                md,
                &serde_json::json!({}),
                &caller,
                &VizRenderOptions::default(),
            )
            .await;
        assert_eq!(rendered.len(), 3);
        for r in &rendered {
            assert!(r.error.is_none(), "block {} failed: {:?}", r.label, r.error);
            let svg = decode_data_svg(r.src.as_deref().expect("src"));
            assert!(svg.contains("<svg"), "{}: missing <svg", r.label);
            assert!(!svg.to_ascii_lowercase().contains("<script"));
        }
        assert_eq!(rendered[0].kind, "chart");
        assert_eq!(rendered[1].kind, "kpi");
        assert_eq!(rendered[2].kind, "table");
        let tbl_svg = decode_data_svg(rendered[2].src.as_deref().unwrap());
        assert!(tbl_svg.contains("Castings"), "table missing row label");
        assert!(
            tbl_svg.contains("polyline") || tbl_svg.contains("path"),
            "sparkline missing stroke"
        );
    }

    #[tokio::test]
    async fn hydrates_authorized_csv_rows_and_runs_setup_macros() {
        let (idx, dir) = test_indexer();
        let data_dir = dir.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        std::fs::write(
            data_dir.join("suppliers.csv"),
            "supplier_id,name,promised_days\nSUP-01,Fasteners,7\nSUP-04,Castings,14\n",
        )
        .unwrap();
        idx.set_workspace_data_root(data_dir);
        let skill_md = r#"---
kind: skill
id: suppliers
description: Suppliers CSV
backend:
  kind: sql_view
  instances: rows
  key: [supplier_id]
  source:
    connector: csv_dir
    relation: data/suppliers.csv
---
Suppliers
"#;
        idx.update_page("markdown/skills/suppliers.md", skill_md)
            .await
            .unwrap();
        let md = r#"
```{sql}
#| include: false
CREATE OR REPLACE MACRO doubled(x) AS x * 2;
```

```{sql}
#| label: fig-sup
SELECT name::XAXIS, doubled(promised_days)::BARCHART, 'Promised x2'::TITLE
FROM suppliers ORDER BY name;
```
"#;
        let caller = AclCaller {
            subject: "admin",
            is_admin: true,
            ..Default::default()
        };
        let out = idx
            .render_page_viz(
                md,
                &serde_json::json!({ "supplier_id": "SUP-04" }),
                &caller,
                &VizRenderOptions::default(),
            )
            .await;
        assert_eq!(out.len(), 1);
        assert!(out[0].error.is_none(), "err: {:?}", out[0].error);
        let svg = decode_data_svg(out[0].src.as_deref().unwrap());
        assert!(svg.contains("Castings") && svg.contains("Fasteners"));
    }

    #[tokio::test]
    async fn sandbox_blocks_external_access_and_internal_tables() {
        let (idx, dir) = test_indexer();
        let secret = dir.path().join("secret.csv");
        std::fs::write(&secret, "k,v\nsecret,1\n").unwrap();
        let md = format!(
            r#"
```{{sql}}
#| label: escape-csv
SELECT k::XAXIS, v::BARCHART FROM read_csv('{}');
```

```{{sql}}
#| label: internal-creds
SELECT name::XAXIS, 1::BARCHART FROM external_credentials;
```

```{{sql}}
#| label: reenable-external
SET enable_external_access = true;
SELECT 'x'::XAXIS, 1::BARCHART;
```
"#,
            secret.display().to_string().replace('\\', "/")
        );
        let caller = AclCaller {
            subject: "admin",
            is_admin: true,
            ..Default::default()
        };
        let out = idx
            .render_page_viz(
                &md,
                &serde_json::json!({}),
                &caller,
                &VizRenderOptions::default(),
            )
            .await;
        assert_eq!(out.len(), 3);
        for r in &out {
            assert!(r.src.is_none(), "{} must not render", r.label);
            assert!(r.error.is_some(), "{} must return error", r.label);
        }
    }

    #[tokio::test]
    async fn acl_denied_sql_view_is_not_hydrated() {
        let (idx, dir) = test_indexer();
        let data_dir = dir.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        std::fs::write(data_dir.join("priv.csv"), "k,v\nsecret,42\n").unwrap();
        idx.set_workspace_data_root(data_dir);
        let backend = SqlViewBackend::new(Arc::clone(&idx));
        let binding = SqlViewBinding {
            connector: SqlConnector::CsvDir,
            attach: None,
            relation: "data/priv.csv".to_owned(),
            filter: None,
            project: BTreeMap::new(),
            search_text: Vec::new(),
        };
        backend
            .create_instance("secret_feed", &binding, "private_rows", "restricted")
            .await
            .unwrap();
        // Set owner-private ACL on the overlay page.
        let pid = "markdown/instances/secret_feed/private_rows.md";
        let md_page = idx.read_page_markdown(pid).await.unwrap().unwrap();
        let updated = md_page.replacen("---\n", "---\nacl:\n  read: [alice]\n", 1);
        idx.update_page(pid, &updated).await.unwrap();

        let md = r#"
```{sql}
#| label: peek
SELECT k::XAXIS, v::BARCHART FROM private_rows;
```
"#;
        let bob = AclCaller {
            subject: "bob",
            is_admin: false,
            ..Default::default()
        };
        let out = idx
            .render_page_viz(
                md,
                &serde_json::json!({}),
                &bob,
                &VizRenderOptions::default(),
            )
            .await;
        assert_eq!(out.len(), 1);
        assert!(out[0].src.is_none(), "bob must not read alice's view");
        assert!(out[0].error.is_some(), "bob must see error");
    }

    #[tokio::test]
    async fn upgrade_smoke_renders_chart_kpi_table_map_diagram_light_and_dark() {
        let (idx, _dir) = test_indexer();
        let md = r#"
```{sql}
#| label: fig-bar
SELECT k::XAXIS, v::BARCHART, 'Units'::TITLE
FROM (VALUES ('A', 10), ('B', 20)) t(k, v);
```

```{sql}
#| label: kpi-one
SELECT 'Summary'::GROUP;
SELECT 92::PERCENT, 'On time'::LABEL;
SELECT 1::ENDGROUP;
```

```{sql}
#| label: tbl-one
SELECT s AS "Supplier"::TABLE, trend AS "Trend"::SPARKLINE
FROM (VALUES ('Castings', [10.0, 12.0, 14.0])) t(s, trend);
```

```{sql}
#| label: map-eu
SELECT code::REGION, val::CHOROPLETH, 'world'::BOUNDARIES, 'EU load'::TITLE
FROM (VALUES ('DE', 42), ('FR', 28), ('ES', 19)) t(code, val);
```

```{sql}
#| label: diag-flow
SELECT id::DIAGRAM, lbl::LABEL, up::UPSTREAM
FROM (VALUES ('ingest', 'Ingest', NULL), ('index', 'Index', 'ingest'), ('render', 'Render', 'index')) t(id, lbl, up);
```
"#;
        let caller = AclCaller {
            subject: "admin",
            is_admin: true,
            ..Default::default()
        };
        for theme in [VizTheme::Light, VizTheme::Dark] {
            let rendered = idx
                .render_page_viz(
                    md,
                    &serde_json::json!({}),
                    &caller,
                    &VizRenderOptions { width: 760, theme },
                )
                .await;
            assert_eq!(rendered.len(), 5, "theme={theme:?}");
            for r in &rendered {
                assert!(
                    r.error.is_none(),
                    "theme={theme:?} block {} failed: {:?}",
                    r.label,
                    r.error
                );
                let svg = decode_data_svg(r.src.as_deref().expect("src"));
                validate_safe_svg(&svg).expect("real rendered SVG must pass allow-list");
            }
            assert_eq!(rendered[0].kind, "chart");
            assert_eq!(rendered[1].kind, "kpi");
            assert_eq!(rendered[2].kind, "table");
            assert_eq!(rendered[3].kind, "map");
            assert_eq!(rendered[4].kind, "diagram");
        }
    }

    #[test]
    fn watchdog_short_circuits_subsequent_blocks_after_timeout() {
        let slow_sql =
            "SELECT count(*)::BARCHART, 'slow'::XAXIS FROM range(100000000) a, range(100000) b";
        let blocks = vec![
            VizBlock {
                index: 0,
                label: "slow-1".to_owned(),
                caption: None,
                alt: None,
                width: None,
                height: None,
                theme: None,
                setup_only: false,
                is_json_spec: false,
                content: slow_sql.to_owned(),
            },
            VizBlock {
                index: 1,
                label: "slow-2".to_owned(),
                caption: None,
                alt: None,
                width: None,
                height: None,
                theme: None,
                setup_only: false,
                is_json_spec: false,
                content: slow_sql.to_owned(),
            },
        ];
        let started = std::time::Instant::now();
        let out = run_sandboxed_blocks(
            &blocks,
            Vec::new(),
            &serde_json::json!({}),
            VizRenderOptions::default(),
        );
        let elapsed = started.elapsed();
        assert_eq!(out.len(), 2);
        for r in &out {
            assert!(r.src.is_none(), "{} must fail on timeout", r.label);
            assert_eq!(
                r.error_code.as_deref(),
                Some("timeout"),
                "{} must carry timeout error_code, got {:?}",
                r.label,
                r.error_code
            );
        }
        assert!(
            elapsed < Duration::from_secs(8),
            "watchdog must short-circuit block #2 instead of running twice, took {elapsed:?}"
        );
    }

    #[test]
    fn sandbox_resource_limits_and_concurrency_semaphore() {
        // Test memory/threads/temp limits + lock are enforced (trying to override fails).
        let md = r#"
```{sql}
#| label: raise-mem
SET memory_limit = '64GB';
SELECT 'x'::XAXIS, 1::BARCHART;
```

```{sql}
#| label: raise-threads
SET threads = 16;
SELECT 'x'::XAXIS, 1::BARCHART;
```

```{sql}
#| label: raise-temp
SET max_temp_directory_size = '10GB';
SELECT 'x'::XAXIS, 1::BARCHART;
```
"#;
        let blocks = extract_viz_blocks(md);
        let out = run_sandboxed_blocks(
            &blocks,
            Vec::new(),
            &serde_json::json!({}),
            VizRenderOptions::default(),
        );
        assert_eq!(out.len(), 3);
        for r in &out {
            assert!(r.src.is_none(), "{} must be rejected", r.label);
            assert_eq!(
                r.error_code.as_deref(),
                Some("sandbox_blocked"),
                "{}: expected sandbox_blocked, got {:?} ({:?})",
                r.label,
                r.error_code,
                r.error
            );
        }

        // Verify semaphore capacity constant & permit count match spec (4).
        assert_eq!(MAX_CONCURRENT_VIZ_SANDBOXES, 4);
        assert!(VIZ_SEMAPHORE.available_permits() <= MAX_CONCURRENT_VIZ_SANDBOXES);

        // Verify offline ::MAPTILES with basemap: None never fetches external tiles.
        let map_tiles_md = r#"
```{sql}
#| label: map-tiles-offline
SELECT code::REGION, val::CHOROPLETH, 'world'::BOUNDARIES, 'on'::MAPTILES, 'Offline tiles'::TITLE
FROM (VALUES ('DE', 10), ('FR', 20)) t(code, val);
```
"#;
        let mt_blocks = extract_viz_blocks(map_tiles_md);
        let mt_out = run_sandboxed_blocks(
            &mt_blocks,
            Vec::new(),
            &serde_json::json!({}),
            VizRenderOptions::default(),
        );
        assert_eq!(mt_out.len(), 1);
        assert!(
            mt_out[0].error.is_none(),
            "offline MAPTILES failed: {:?}",
            mt_out[0].error
        );
        assert_eq!(mt_out[0].kind, "map");

        // Test SVG single-block cap (> 2 MiB rejected).
        let big_svg = format!(
            r#"<svg xmlns="http://www.w3.org/2000/svg"><text>{}</text></svg>"#,
            "a".repeat(2 * 1024 * 1024 + 10)
        );
        assert!(
            validate_safe_svg(&big_svg).is_err(),
            "oversized SVG must fail"
        );
    }

    #[test]
    fn svg_xml_allowlist_rejects_all_active_content_vectors() {
        let vectors: &[(&str, &str)] = &[
            (
                "doctype",
                r#"<!DOCTYPE svg [<!ENTITY x "boom">]><svg xmlns="http://www.w3.org/2000/svg"><text>&x;</text></svg>"#,
            ),
            (
                "pi",
                r#"<?xml-stylesheet type="text/xsl" href="evil.xsl"?><svg xmlns="http://www.w3.org/2000/svg"/>"#,
            ),
            (
                "prefixed-script",
                r#"<x:script xmlns:x="http://www.w3.org/2000/svg">alert(1)</x:script>"#,
            ),
            (
                "foreign-iframe",
                r#"<svg xmlns="http://www.w3.org/2000/svg"><h:iframe xmlns:h="http://www.w3.org/1999/xhtml" src="https://evil"/></svg>"#,
            ),
            (
                "animate",
                r#"<svg xmlns="http://www.w3.org/2000/svg"><animate attributeName="href" values="javascript:alert(1)"/></svg>"#,
            ),
            (
                "set",
                r#"<svg xmlns="http://www.w3.org/2000/svg"><set attributeName="fill" to="red"/></svg>"#,
            ),
            (
                "style-tag",
                r#"<svg xmlns="http://www.w3.org/2000/svg"><style>rect{fill:url(https://evil)}</style></svg>"#,
            ),
            (
                "feImage",
                r#"<svg xmlns="http://www.w3.org/2000/svg"><filter id="f"><feImage href="https://evil/x.png"/></filter></svg>"#,
            ),
            (
                "xml-base",
                r#"<svg xmlns="http://www.w3.org/2000/svg" xml:base="https://evil/"><rect width="1" height="1"/></svg>"#,
            ),
            (
                "external-use",
                r#"<svg xmlns="http://www.w3.org/2000/svg"><use href="https://evil/x.svg#a"/></svg>"#,
            ),
            (
                "css-escape",
                r#"<svg xmlns="http://www.w3.org/2000/svg"><rect fill="u\72l(https://evil)" width="1" height="1"/></svg>"#,
            ),
            (
                "external-url",
                r#"<svg xmlns="http://www.w3.org/2000/svg"><rect fill="url(https://evil/x)" width="1" height="1"/></svg>"#,
            ),
            (
                "image-set",
                r#"<svg xmlns="http://www.w3.org/2000/svg"><rect style="background:image-set('https://evil')" width="1" height="1"/></svg>"#,
            ),
            (
                "css-src",
                r#"<svg xmlns="http://www.w3.org/2000/svg"><rect style="background:src('https://evil')" width="1" height="1"/></svg>"#,
            ),
            (
                "external-image",
                r#"<svg xmlns="http://www.w3.org/2000/svg"><image href="https://evil/x.png"/></svg>"#,
            ),
            (
                "nested-svg-data",
                r#"<svg xmlns="http://www.w3.org/2000/svg"><image href="data:image/svg+xml;base64,PHN2Zz4="/></svg>"#,
            ),
            (
                "anchor",
                r##"<svg xmlns="http://www.w3.org/2000/svg"><a href="#ok"><rect width="1" height="1"/></a></svg>"##,
            ),
            (
                "onload",
                r#"<svg xmlns="http://www.w3.org/2000/svg" onload="alert(1)"/>"#,
            ),
        ];
        for (name, svg) in vectors {
            assert!(
                validate_safe_svg(svg).is_err(),
                "vector `{name}` MUST be rejected"
            );
        }

        // Depth bomb (> 64 nested <g>).
        let mut deep = String::from(r#"<svg xmlns="http://www.w3.org/2000/svg">"#);
        for _ in 0..70 {
            deep.push_str("<g>");
        }
        for _ in 0..70 {
            deep.push_str("</g>");
        }
        deep.push_str("</svg>");
        assert!(
            validate_safe_svg(&deep).is_err(),
            "depth bomb MUST be rejected"
        );

        // Benign drawing SVG + local #fragment url + raster data URI pass.
        let ok = r##"<?xml version="1.0" encoding="UTF-8"?><svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="10" height="10" data-summary="ok"><defs><linearGradient id="g"><stop offset="0%" stop-color="#0d7377"/></linearGradient></defs><desc>Safe chart</desc><rect fill="url(#g)" width="10" height="10"/><image xlink:href="data:image/png;base64,iVBORw0KGgo="/></svg>"##;
        assert!(
            validate_safe_svg(ok).is_ok(),
            "benign SVG failed: {:?}",
            validate_safe_svg(ok)
        );
    }

    #[test]
    fn classify_layout_truncation_and_phone_stacking() {
        let map_sql = "SELECT code::REGION, val::VALUE, 'eu'::MAP FROM t;";
        assert_eq!(classify_block_kind(map_sql), "map");

        let pt_map_sql = "SELECT lat::LAT, lon::LON, val::VALUE FROM t;";
        assert_eq!(classify_block_kind(pt_map_sql), "map");

        let diag_sql = "SELECT a::DIAGRAM, b FROM t;";
        assert_eq!(classify_block_kind(diag_sql), "diagram");

        let multi_map_kpi = r#"
SELECT 42::METRIC, 'Total'::LABEL;
SELECT code::REGION, val::VALUE, 'eu'::MAP FROM t;
"#;
        assert!(
            is_multi_panel_script(multi_map_kpi),
            "map + KPI must be multi-panel"
        );
        assert_eq!(classify_block_kind(multi_map_kpi), "dashboard");

        // Phone stacking helper: width <= 520 forces columns=1 even with ::COLUMNS.
        let md = r#"
```{sql}
#| label: wide-dash
SELECT 2::COLUMNS;
SELECT k::XAXIS, v::BARCHART, 'A'::TITLE FROM (VALUES ('x', 1), ('y', 2)) t(k, v);
SELECT k::XAXIS, v::BARCHART, 'B'::TITLE FROM (VALUES ('x', 3), ('y', 4)) t(k, v);
```
"#;
        let blocks = extract_viz_blocks(md);
        let phone_out = run_sandboxed_blocks(
            &blocks,
            Vec::new(),
            &serde_json::json!({}),
            VizRenderOptions {
                width: 360,
                theme: VizTheme::Light,
            },
        );
        assert_eq!(phone_out.len(), 1);
        assert!(phone_out[0].error.is_none(), "{:?}", phone_out[0].error);
        let svg = decode_data_svg(phone_out[0].src.as_deref().unwrap());
        let doc = roxmltree::Document::parse(&svg).unwrap();
        let h: f64 = doc
            .root_element()
            .attribute("height")
            .and_then(|s| s.trim_end_matches("px").parse().ok())
            .unwrap_or(0.0);
        let desktop_out = run_sandboxed_blocks(
            &blocks,
            Vec::new(),
            &serde_json::json!({}),
            VizRenderOptions {
                width: 920,
                theme: VizTheme::Light,
            },
        );
        let desktop_svg = decode_data_svg(desktop_out[0].src.as_deref().unwrap());
        let ddoc = roxmltree::Document::parse(&desktop_svg).unwrap();
        let dh: f64 = ddoc
            .root_element()
            .attribute("height")
            .and_then(|s| s.trim_end_matches("px").parse().ok())
            .unwrap_or(0.0);
        assert!(
            h > dh,
            "phone-width stacked dashboard ({h}px) should be taller than 2-col desktop ({dh}px)"
        );

        // Panel row truncation sets truncated: true.
        let big_panel_sql = "SELECT i::XAXIS, i::BARCHART FROM range(20005) t(i);";
        let big_blocks =
            extract_viz_blocks(&format!("```{{sql}}\n#| label: big\n{big_panel_sql}\n```"));
        let big_out = run_sandboxed_blocks(
            &big_blocks,
            Vec::new(),
            &serde_json::json!({}),
            VizRenderOptions::default(),
        );
        assert_eq!(big_out[0].truncated, Some(true));
    }

    #[tokio::test]
    async fn alt_text_summary_and_active_filters() {
        let (idx, _dir) = test_indexer();
        let md = r#"
```{sql}
#| label: fig-alt-test
#| fig-cap: "Units by supplier"
#| fig-alt: "Custom accessible alt text"
SELECT k::XAXIS, v::BARCHART, 'Units'::TITLE
FROM (VALUES ('Fasteners', 10), ('Castings', 24)) t(k, v);
```

```{sql}
#| label: fig-many
SELECT 'Item ' || i::VARCHAR AS item::XAXIS, i::BARCHART, 'Many items'::TITLE
FROM range(25) t(i);
```

```{sql}
#| label: fig-filter
SELECT r AS region::DROPDOWN
FROM (VALUES ('EMEA'), ('APAC')) t(r);
SELECT getvariable('region')::XAXIS, 7::BARCHART, 'Filtered'::TITLE;
```
"#;
        // 1. Static describe_viz_blocks (no DuckDB).
        let desc = describe_viz_blocks(md);
        assert_eq!(desc.len(), 3);
        assert_eq!(
            desc[0].alt_hint.as_deref(),
            Some("Custom accessible alt text")
        );
        assert!(desc[0].text_summary.is_none());
        assert!(desc[0].data_preview.is_none());
        assert!(desc[0].hint.contains("render_viz"));

        // 2. render_page_viz alt + active_filters.
        let caller = AclCaller {
            subject: "admin",
            is_admin: true,
            ..Default::default()
        };
        let rendered = idx
            .render_page_viz(
                md,
                &serde_json::json!({}),
                &caller,
                &VizRenderOptions::default(),
            )
            .await;
        assert_eq!(rendered.len(), 3);
        assert_eq!(
            rendered[0].alt.as_deref(),
            Some("Custom accessible alt text")
        );
        assert!(
            rendered[1]
                .alt
                .as_deref()
                .is_some_and(|a| !a.is_empty() && a != "viz-1" && a != "fig-many"),
            "synthesized alt must be descriptive, got {:?}",
            rendered[1].alt
        );
        assert!(
            rendered[2]
                .active_filters
                .iter()
                .any(|f| f.name == "region" && !f.value.is_empty()),
            "expected captured active_filters for region, got {:?}",
            rendered[2].active_filters
        );

        // 3. summarize_page_viz capped preview + no SVG bytes.
        let sums = idx
            .summarize_page_viz(
                md,
                &serde_json::json!({}),
                &caller,
                &VizSummaryOptions::default(),
            )
            .await;
        assert_eq!(sums.len(), 3);
        let p = sums[1].data_preview.as_ref().expect("data_preview");
        assert!(p.shown_rows <= 10, "preview rows must cap at 10");
        assert!(
            p.total_rows >= 25,
            "total_rows must report 25, got {}",
            p.total_rows
        );
        assert!(p.truncated, "preview must mark truncated=true");
        assert_eq!(sums[1].truncated, Some(true));
        let json_s = serde_json::to_string(&sums).unwrap();
        assert!(
            !json_s.contains("data:image/svg+xml"),
            "summary must omit SVG bytes"
        );
        assert!(
            sums[1]
                .text_summary
                .as_deref()
                .is_some_and(|s| s.len() <= 1200),
            "text_summary must be capped at 1200 chars"
        );
    }

    // -----------------------------------------------------------------------
    // RED tests for crew review findings
    // -----------------------------------------------------------------------

    #[test]
    fn multi_statement_timeout_inside_single_block_render_and_summary() {
        let slow_two_stmts = concat!(
            "SELECT 'a'::XAXIS, count(*)::BARCHART FROM range(100000000) a CROSS JOIN range(1000) b;\n",
            "SELECT 'b'::XAXIS, count(*)::BARCHART FROM range(100000000) a CROSS JOIN range(1000) b;\n"
        );
        let blocks = vec![VizBlock {
            index: 0,
            label: "two-slow".to_owned(),
            caption: None,
            alt: None,
            width: None,
            height: None,
            theme: None,
            setup_only: false,
            is_json_spec: false,
            content: slow_two_stmts.to_owned(),
        }];

        let t0 = std::time::Instant::now();
        let rendered = run_sandboxed_blocks(
            &blocks,
            Vec::new(),
            &serde_json::json!({}),
            VizRenderOptions::default(),
        );
        let render_elapsed = t0.elapsed();
        assert!(
            render_elapsed < VIZ_TIMEOUT + Duration::from_secs(2),
            "render multi-statement timeout took too long: {render_elapsed:?}"
        );
        assert!(rendered[0].src.is_none());
        assert_eq!(rendered[0].error_code.as_deref(), Some("timeout"));

        let t1 = std::time::Instant::now();
        let summarized = summarize_sandboxed_blocks(
            &blocks,
            Vec::new(),
            &serde_json::json!({}),
            VizSummaryOptions::default(),
        );
        let sum_elapsed = t1.elapsed();
        assert!(
            sum_elapsed < VIZ_TIMEOUT + Duration::from_secs(2),
            "summary multi-statement timeout took too long: {sum_elapsed:?}"
        );
        assert_eq!(summarized[0].error_code.as_deref(), Some("timeout"));
    }

    #[tokio::test]
    async fn project_column_filtering_hides_unmapped_columns_from_sql_and_acl() {
        let (idx, dir) = test_indexer();
        let data_dir = dir.path().join("data");
        std::fs::create_dir_all(&data_dir).unwrap();
        std::fs::write(
            data_dir.join("items.csv"),
            "id,label,secret_col,owner_hidden\n1,Widget,TOP_SECRET_COL,bob\n",
        )
        .unwrap();
        idx.set_workspace_data_root(data_dir);
        let skill_md = r#"---
kind: skill
id: projitems
description: Projected items
visibility: owner
owner_field: owner_hidden
backend:
  kind: sql_view
  instances: rows
  key: [id]
  source:
    connector: csv_dir
    relation: data/items.csv
  project:
    id: id
    label: label
---
Projected
"#;
        idx.update_page("markdown/skills/projitems.md", skill_md)
            .await
            .unwrap();

        let md = r#"
```{sql}
#| label: probe-secret
SELECT secret_col::XAXIS, 1::BARCHART FROM projitems;
```
"#;
        // 1. Even as admin, unmapped `secret_col` MUST NOT be present in the sandbox.
        let admin = AclCaller {
            subject: "admin",
            is_admin: true,
            ..Default::default()
        };
        let rendered = idx
            .render_page_viz(
                md,
                &serde_json::json!({}),
                &admin,
                &VizRenderOptions::default(),
            )
            .await;
        assert_eq!(rendered.len(), 1);
        assert!(
            rendered[0].src.is_none() && rendered[0].error.is_some(),
            "hidden unmapped column `secret_col` must not be queryable: {:?}",
            rendered[0]
        );

        // 2. For bob, unmapped `owner_hidden` MUST NOT grant ACL access.
        let md_label = r#"
```{sql}
#| label: probe-label
SELECT label::XAXIS, 1::BARCHART FROM projitems;
```
"#;
        let bob = AclCaller {
            subject: "bob",
            is_admin: false,
            ..Default::default()
        };
        let bob_sum = idx
            .summarize_page_viz(
                md_label,
                &serde_json::json!({}),
                &bob,
                &VizSummaryOptions::default(),
            )
            .await;
        let bob_json = serde_json::to_string(&bob_sum).unwrap();
        assert!(
            !bob_json.contains("Widget"),
            "unmapped owner_hidden must not grant ACL access to bob: {bob_json}"
        );
    }

    #[test]
    fn setup_derived_table_propagates_truncation() {
        let md = r#"
```{sql}
#| include: false
CREATE TEMP TABLE derived_agg AS SELECT k, sum(v) AS total FROM capped_src GROUP BY k;
```

```{sql}
#| label: chart-derived
SELECT k::XAXIS, total::BARCHART FROM derived_agg;
```
"#;
        let blocks = extract_viz_blocks(md);
        let tables = vec![HydratedTable {
            aliases: vec!["capped_src".to_owned()],
            columns: vec![
                ("k".to_owned(), "VARCHAR".to_owned()),
                ("v".to_owned(), "BIGINT".to_owned()),
            ],
            rows: vec![vec![DuckValue::Text("A".to_owned()), DuckValue::BigInt(10)]],
            truncated: true,
        }];
        let out = run_sandboxed_blocks(
            &blocks,
            tables,
            &serde_json::json!({}),
            VizRenderOptions::default(),
        );
        assert_eq!(out.len(), 1);
        assert!(out[0].error.is_none(), "{:?}", out[0].error);
        assert_eq!(
            out[0].truncated,
            Some(true),
            "truncation must propagate through setup-derived table"
        );
    }

    #[test]
    fn summary_enforces_strict_8kib_budget_with_huge_metadata_and_many_blocks() {
        let mut summaries = (0..60)
            .map(|i| VizBlockSummary {
                index: i,
                label: format!("b{i}-{}", "ÄÖÜé".repeat(40)),
                kind: "chart".to_owned(),
                caption: Some("caption-€-".repeat(60)),
                alt_hint: Some("alt-🚀-".repeat(60)),
                text_summary: Some("summary-".repeat(200)),
                data_preview: Some(VizDataPreview {
                    columns: vec!["col".to_owned()],
                    rows: vec![vec![serde_json::Value::String("cell-".repeat(100))]],
                    shown_rows: 1,
                    total_rows: 100,
                    truncated: false,
                }),
                truncated: Some(false),
                error: Some("err-".repeat(80)),
                error_code: Some("sql_error".to_owned()),
                hint: VIZ_SUMMARY_HINT.to_owned(),
            })
            .collect::<Vec<_>>();
        enforce_summary_page_budget(&mut summaries);
        let bytes = serde_json::to_vec(&summaries).unwrap();
        assert!(
            bytes.len() <= SUMMARY_MAX_PAGE_BYTES,
            "summary exceeded 8 KiB budget: {} bytes",
            bytes.len()
        );
        assert!(
            summaries.iter().any(|s| s.truncated == Some(true)),
            "trimmed summary must set truncated: true"
        );
    }

    #[test]
    fn hyphenated_skill_id_is_recognized_when_double_quoted() {
        let md = "```{sql}\nSELECT qty::XAXIS, 1::BARCHART FROM \"po-receipt\";\n```";
        let blocks = extract_viz_blocks(md);
        let ids = referenced_identifiers(&blocks);
        assert!(
            ids.contains("po-receipt"),
            "double-quoted hyphenated skill id must be extracted, got {ids:?}"
        );
    }

    #[test]
    fn sandbox_table_create_failure_and_row_insert_failure_are_never_silent() {
        // 1. Invalid column type fails CREATE TABLE -> must fail the block, never silently drop.
        let bad_table = vec![HydratedTable {
            aliases: vec!["broken_tbl".to_owned()],
            columns: vec![("x".to_owned(), "NOT_A_REAL_TYPE".to_owned())],
            rows: vec![],
            truncated: false,
        }];
        let md = "```{sql}\n#| label: c\nSELECT 'a'::XAXIS, 1::BARCHART;\n```";
        let blocks = extract_viz_blocks(md);
        let out = run_sandboxed_blocks(
            &blocks,
            bad_table,
            &serde_json::json!({}),
            VizRenderOptions::default(),
        );
        assert!(
            out[0].error.is_some(),
            "CREATE TABLE failure must fail the block"
        );

        // 2. Row insert failure (wrong column count in row) -> must fail the block with an explicit error
        // (never silently render counts/KPIs over an aborted/empty table!).
        let partial_table = vec![HydratedTable {
            aliases: vec!["partial_tbl".to_owned()],
            columns: vec![
                ("k".to_owned(), "VARCHAR".to_owned()),
                ("v".to_owned(), "BIGINT".to_owned()),
            ],
            rows: vec![
                vec![DuckValue::Text("ok".to_owned()), DuckValue::BigInt(1)],
                vec![DuckValue::Text("bad_arity".to_owned())],
            ],
            truncated: false,
        }];
        let md2 = "```{sql}\n#| label: p\nSELECT k::XAXIS, v::BARCHART FROM partial_tbl;\n```";
        let blocks2 = extract_viz_blocks(md2);
        let out2 = run_sandboxed_blocks(
            &blocks2,
            partial_table,
            &serde_json::json!({}),
            VizRenderOptions::default(),
        );
        assert!(
            out2[0].error.is_some(),
            "row insert failure must fail the block explicitly: {:?}",
            out2[0]
        );
        assert!(out2[0].src.is_none());
    }

    #[test]
    fn sandbox_enum_column_hydrates_as_text_and_renders() {
        let enum_table = vec![HydratedTable {
            aliases: vec!["enum_tbl".to_owned()],
            columns: vec![
                ("status".to_owned(), "VARCHAR".to_owned()),
                ("n".to_owned(), "BIGINT".to_owned()),
            ],
            rows: vec![
                vec![DuckValue::Enum("open".to_owned()), DuckValue::BigInt(4)],
                vec![DuckValue::Enum("closed".to_owned()), DuckValue::BigInt(9)],
            ],
            truncated: false,
        }];
        let md = "```{sql}\n#| label: e\nSELECT status::XAXIS, n::BARCHART, 'Status'::TITLE FROM enum_tbl;\n```";
        let blocks = extract_viz_blocks(md);
        let out = run_sandboxed_blocks(
            &blocks,
            enum_table,
            &serde_json::json!({}),
            VizRenderOptions::default(),
        );
        assert!(out[0].error.is_none(), "unexpected error: {:?}", out[0]);
        assert!(out[0].src.is_some());
    }

    #[test]
    fn mixed_setup_insert_and_create_propagates_truncation_to_modified_table() {
        let md = r#"
```{sql}
#| include: false
INSERT INTO existing_tbl SELECT * FROM capped_src;
CREATE TABLE unrelated AS SELECT 1 AS x;
```

```{sql}
#| label: mod
SELECT * FROM existing_tbl;
```

```{sql}
#| label: unr
SELECT * FROM unrelated;
```
"#;
        let blocks = extract_viz_blocks(md);
        let mut truncated = HashSet::from(["capped_src".to_owned()]);
        let all = propagate_setup_truncation(&blocks, &mut truncated);
        assert!(!all);
        assert!(
            truncated.contains("existing_tbl"),
            "INSERT target must be marked truncated: {truncated:?}"
        );
        assert!(
            !truncated.contains("unrelated"),
            "unrelated CREATE must stay unmarked: {truncated:?}"
        );
    }

    #[tokio::test]
    async fn render_page_viz_emits_non_empty_text_summary_without_svg_desc() {
        let (idx, _dir) = test_indexer();
        let md = r#"
```{sql}
#| label: simple-bars
SELECT k::XAXIS, v::BARCHART, 'Units'::TITLE
FROM (VALUES ('Fasteners', 10), ('Castings', 24)) t(k, v);
```
"#;
        let caller = AclCaller {
            subject: "admin",
            is_admin: true,
            ..Default::default()
        };
        let rendered = idx
            .render_page_viz(
                md,
                &serde_json::json!({}),
                &caller,
                &VizRenderOptions::default(),
            )
            .await;
        assert_eq!(rendered.len(), 1);
        assert!(rendered[0].error.is_none());
        assert!(
            rendered[0]
                .text_summary
                .as_deref()
                .is_some_and(|s| !s.trim().is_empty()),
            "render_page_viz must emit non-empty text_summary: {:?}",
            rendered[0]
        );
    }
}
