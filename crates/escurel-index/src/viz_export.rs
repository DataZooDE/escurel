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

use std::collections::{HashMap, HashSet};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD as BASE64;

use crate::viz::{RenderedVizBlock, VizTheme, is_viz_lang, validate_safe_svg};

const STRICT_HTML_CSP: &str = "default-src 'none'; img-src data:; style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'none';";
const SVG_DATA_URI_PREFIX: &str = "data:image/svg+xml;base64,";
const MAX_SLUG_LEN: usize = 48;
const MAX_QUOTE_DEPTH: usize = 6;
const MAX_LIST_DEPTH: usize = 6;
const MAX_INLINE_DEPTH: usize = 16;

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
    if t.is_empty() || t.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    let low = t.to_ascii_lowercase();
    (low.starts_with("https://") && t.len() > "https://".len())
        || (low.starts_with("http://") && t.len() > "http://".len())
        || (low.starts_with("mailto:") && t.len() > "mailto:".len())
}

/// Allow only safe Markdown image URLs:
/// - `https://` and `http://`
/// - Safe raster base64 `data:image/{png,jpeg,gif,webp};base64,...` URIs
/// - Safe relative paths (no leading `/` or `\`, no `//`, no `..` traversal, no scheme `:`)
///
/// Strictly blocks `javascript:`, `vbscript:`, `data:text/html`, `data:image/svg+xml`,
/// `file:`, protocol-relative URLs, and path traversal.
fn is_allowed_image_url(url: &str) -> bool {
    let t = url.trim();
    if t.is_empty() || t.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return false;
    }
    let low = t.to_ascii_lowercase();
    if (low.starts_with("https://") && t.len() > "https://".len())
        || (low.starts_with("http://") && t.len() > "http://".len())
    {
        return true;
    }
    for prefix in [
        "data:image/png;base64,",
        "data:image/jpeg;base64,",
        "data:image/gif;base64,",
        "data:image/webp;base64,",
    ] {
        if let Some(b64) = low.strip_prefix(prefix) {
            let raw_b64 = &t[prefix.len()..];
            return !b64.is_empty()
                && raw_b64
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='));
        }
    }
    if t.starts_with('/') || t.starts_with('\\') || t.contains('\\') {
        return false;
    }
    let path_part = t.split(['?', '#']).next().unwrap_or(t);
    if path_part.is_empty() {
        return false;
    }
    // Any colon before the first `/` denotes a URI scheme (e.g. javascript:, vbscript:,
    // data:image/svg+xml, data:text/html, file:) or Windows drive letter — reject!
    let first_seg = path_part.split('/').next().unwrap_or(path_part);
    if first_seg.contains(':') {
        return false;
    }
    if path_part.split('/').any(|seg| seg == "..") {
        return false;
    }
    true
}

/// Extract the destination URL from inside `(...)`, handling optional `<...>` wrapping
/// and optional trailing Markdown link/image titles (`"..."` / `'...'`).
fn extract_md_destination(raw: &str) -> &str {
    let t = raw.trim();
    if let Some(rest) = t.strip_prefix('<')
        && let Some(end) = rest.find('>')
    {
        return rest[..end].trim();
    }
    t.split_whitespace().next().unwrap_or("")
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

#[derive(Debug, Clone, PartialEq, Eq)]
enum InlineNode {
    Text(String),
    Code(String),
    Br,
    Strong(Vec<InlineNode>),
    Em(Vec<InlineNode>),
    Del(Vec<InlineNode>),
    Link {
        href: String,
        children: Vec<InlineNode>,
    },
    Image {
        src: String,
        alt: String,
    },
    Wikilink {
        target: String,
        label: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum InlineTag {
    Strong,
    Em,
    Del,
}

#[derive(Debug)]
struct DelimData {
    ch: char,
    count: usize,
    orig_count: usize,
    can_open: bool,
    can_close: bool,
    seq: usize,
    open_tags: Vec<InlineTag>,
    close_tags: Vec<InlineTag>,
    prev: Option<usize>,
    next: Option<usize>,
}

#[derive(Debug)]
enum InlineToken {
    Node(InlineNode),
    Bracket { is_image: bool },
    Delim(DelimData),
}

struct BracketEntry {
    token_idx: usize,
    label_start: usize,
    is_image: bool,
    epoch: usize,
    prev_delim: Option<usize>,
}

fn is_escapable_ascii(ch: char) -> bool {
    matches!(
        ch,
        '\\' | '`'
            | '*'
            | '_'
            | '['
            | ']'
            | '('
            | ')'
            | '#'
            | '+'
            | '-'
            | '.'
            | '!'
            | '|'
            | '>'
            | '~'
    )
}

fn is_punct_char(ch: char) -> bool {
    ch.is_ascii_punctuation()
        || matches!(
            ch,
            '\u{2018}'
                | '\u{2019}'
                | '\u{201A}'
                | '\u{201B}'
                | '\u{201C}'
                | '\u{201D}'
                | '\u{201E}'
                | '\u{2013}'
                | '\u{2014}'
                | '\u{2026}'
                | '\u{00AB}'
                | '\u{00BB}'
                | '\u{3001}'
                | '\u{3002}'
        )
}

struct BacktickIndex {
    runs: HashMap<usize, Vec<usize>>,
    cursors: HashMap<usize, usize>,
}

impl BacktickIndex {
    fn build(chars: &[char]) -> Self {
        let mut runs: HashMap<usize, Vec<usize>> = HashMap::new();
        let mut i = 0;
        while i < chars.len() {
            if chars[i] == '`' {
                let start = i;
                while i < chars.len() && chars[i] == '`' {
                    i += 1;
                }
                runs.entry(i - start).or_default().push(start);
            } else {
                i += 1;
            }
        }
        Self {
            runs,
            cursors: HashMap::new(),
        }
    }

    fn find_matching(&mut self, len: usize, min_pos: usize) -> Option<usize> {
        let list = self.runs.get(&len)?;
        let cur = self.cursors.entry(len).or_insert(0);
        while *cur < list.len() && list[*cur] < min_pos {
            *cur += 1;
        }
        list.get(*cur).copied()
    }
}

struct WikilinkIndex {
    closes: Vec<usize>,
    opens: Vec<usize>,
    newlines: Vec<usize>,
    close_cur: usize,
    open_cur: usize,
    nl_cur: usize,
}

impl WikilinkIndex {
    fn build(chars: &[char]) -> Self {
        let mut closes = Vec::new();
        let mut opens = Vec::new();
        let mut newlines = Vec::new();
        for (i, &ch) in chars.iter().enumerate() {
            if ch == '[' {
                opens.push(i);
            } else if ch == '\n' {
                newlines.push(i);
            } else if ch == ']' && chars.get(i + 1) == Some(&']') {
                closes.push(i);
            }
        }
        Self {
            closes,
            opens,
            newlines,
            close_cur: 0,
            open_cur: 0,
            nl_cur: 0,
        }
    }

    fn find_end(&mut self, start: usize, allow_newlines: bool) -> Option<usize> {
        let min_pos = start + 2;
        while self.close_cur < self.closes.len() && self.closes[self.close_cur] < min_pos {
            self.close_cur += 1;
        }
        let end = *self.closes.get(self.close_cur)?;
        while self.open_cur < self.opens.len() && self.opens[self.open_cur] < min_pos {
            self.open_cur += 1;
        }
        if self.opens.get(self.open_cur).is_some_and(|&p| p < end) {
            return None;
        }
        if !allow_newlines {
            while self.nl_cur < self.newlines.len() && self.newlines[self.nl_cur] < min_pos {
                self.nl_cur += 1;
            }
            if self.newlines.get(self.nl_cur).is_some_and(|&p| p < end) {
                return None;
            }
        }
        Some(end)
    }
}

fn build_paren_close_map(chars: &[char]) -> HashMap<usize, usize> {
    let mut map = HashMap::new();
    let mut stack = Vec::new();
    let mut i = 0;
    while i < chars.len() {
        match chars[i] {
            '\\' => {
                i += 2;
                continue;
            }
            '(' => stack.push(i),
            ')' => {
                if let Some(open) = stack.pop() {
                    map.insert(open, i);
                }
            }
            _ => {}
        }
        i += 1;
    }
    map
}

fn push_inline_node(out: &mut Vec<InlineNode>, node: InlineNode) {
    if let InlineNode::Text(ref s) = node
        && let Some(InlineNode::Text(prev)) = out.last_mut()
    {
        prev.push_str(s);
        return;
    }
    out.push(node);
}

fn append_text_token(tokens: &mut Vec<InlineToken>, s: &str) {
    if s.is_empty() {
        return;
    }
    if let Some(InlineToken::Node(InlineNode::Text(prev))) = tokens.last_mut() {
        prev.push_str(s);
    } else {
        tokens.push(InlineToken::Node(InlineNode::Text(s.to_owned())));
    }
}

fn trim_trailing_spaces(tokens: &mut Vec<InlineToken>) -> usize {
    let mut removed = 0usize;
    while let Some(InlineToken::Node(InlineNode::Text(s))) = tokens.last_mut() {
        let trimmed_len = s.trim_end_matches(' ').len();
        let diff = s.len() - trimmed_len;
        if diff == 0 {
            break;
        }
        removed += diff;
        if trimmed_len == 0 {
            tokens.pop();
        } else {
            s.truncate(trimmed_len);
            break;
        }
    }
    removed
}

fn delim_bottom_key(ch: char, orig_count: usize, can_open: bool) -> usize {
    let c_idx = match ch {
        '*' => 0,
        '_' => 1,
        _ => 2,
    };
    c_idx * 6 + (orig_count % 3) * 2 + usize::from(can_open)
}

fn delim_data(tokens: &[InlineToken], idx: usize) -> &DelimData {
    match &tokens[idx] {
        InlineToken::Delim(d) => d,
        _ => unreachable!("expected delimiter token at index {idx}"),
    }
}

fn delim_data_mut(tokens: &mut [InlineToken], idx: usize) -> &mut DelimData {
    match &mut tokens[idx] {
        InlineToken::Delim(d) => d,
        _ => unreachable!("expected delimiter token at index {idx}"),
    }
}

fn unlink_delim(
    tokens: &mut [InlineToken],
    head: &mut Option<usize>,
    tail: &mut Option<usize>,
    idx: usize,
) {
    let (prev, next) = {
        let d = delim_data_mut(tokens, idx);
        let p = d.prev.take();
        let n = d.next.take();
        (p, n)
    };
    if let Some(p) = prev {
        delim_data_mut(tokens, p).next = next;
    } else {
        *head = next;
    }
    if let Some(n) = next {
        delim_data_mut(tokens, n).prev = prev;
    } else {
        *tail = prev;
    }
}

fn truncate_delims_after(
    tokens: &mut [InlineToken],
    head: &mut Option<usize>,
    tail: &mut Option<usize>,
    bottom: Option<usize>,
) {
    match bottom {
        None => {
            *head = None;
            *tail = None;
        }
        Some(b) => {
            delim_data_mut(tokens, b).next = None;
            *tail = Some(b);
        }
    }
}

fn process_emphasis(
    tokens: &mut [InlineToken],
    head: &mut Option<usize>,
    tail: &mut Option<usize>,
    stack_bottom: Option<usize>,
) {
    let bottom_seq = stack_bottom.map_or(0, |b| delim_data(tokens, b).seq);
    let mut openers_bottom = [bottom_seq; 18];
    let mut closer_opt = match stack_bottom {
        Some(b) => delim_data(tokens, b).next,
        None => *head,
    };

    while let Some(closer_idx) = closer_opt {
        let (c_can_close, c_count, c_ch, c_orig, c_can_open, c_prev, c_next) = {
            let d = delim_data(tokens, closer_idx);
            (
                d.can_close,
                d.count,
                d.ch,
                d.orig_count,
                d.can_open,
                d.prev,
                d.next,
            )
        };
        if !c_can_close || c_count == 0 {
            closer_opt = c_next;
            continue;
        }

        let key = delim_bottom_key(c_ch, c_orig, c_can_open);
        let min_seq = openers_bottom[key];
        let mut opener_opt = c_prev;
        let mut matched: Option<usize> = None;

        while let Some(op_idx) = opener_opt {
            let op = delim_data(tokens, op_idx);
            if op.seq <= min_seq {
                break;
            }
            if op.ch == c_ch && op.can_open && op.count > 0 {
                let is_strike = op.ch == '~';
                let mod3_conflict = !is_strike
                    && (op.can_close || c_can_open)
                    && (op.orig_count + c_orig).is_multiple_of(3)
                    && (!op.orig_count.is_multiple_of(3) || !c_orig.is_multiple_of(3));
                if !mod3_conflict && (!is_strike || (op.count >= 2 && c_count >= 2)) {
                    matched = Some(op_idx);
                    break;
                }
            }
            opener_opt = op.prev;
        }

        let Some(opener_idx) = matched else {
            openers_bottom[key] = c_prev.map_or(bottom_seq, |p| delim_data(tokens, p).seq);
            if !c_can_open {
                unlink_delim(tokens, head, tail, closer_idx);
            }
            closer_opt = c_next;
            continue;
        };

        let op_count = delim_data(tokens, opener_idx).count;
        let use_n = if c_ch == '~' || (op_count >= 2 && c_count >= 2) {
            2
        } else {
            1
        };
        let tag = if c_ch == '~' {
            InlineTag::Del
        } else if use_n == 2 {
            InlineTag::Strong
        } else {
            InlineTag::Em
        };

        let op_remaining = {
            let op = delim_data_mut(tokens, opener_idx);
            op.open_tags.push(tag);
            op.count -= use_n;
            op.next = Some(closer_idx);
            op.count
        };
        let cl_remaining = {
            let cl = delim_data_mut(tokens, closer_idx);
            cl.close_tags.push(tag);
            cl.count -= use_n;
            cl.prev = Some(opener_idx);
            cl.count
        };

        if op_remaining == 0 {
            unlink_delim(tokens, head, tail, opener_idx);
        }
        if cl_remaining == 0 {
            let next_after = delim_data(tokens, closer_idx).next;
            unlink_delim(tokens, head, tail, closer_idx);
            closer_opt = next_after;
        }
    }

    truncate_delims_after(tokens, head, tail, stack_bottom);
}

fn materialize_tokens(tokens: &[InlineToken], start_idx: usize) -> Vec<InlineNode> {
    let mut root: Vec<InlineNode> = Vec::new();
    let mut stack: Vec<(InlineTag, Vec<InlineNode>)> = Vec::new();
    let mut skipped_depth = 0usize;

    let emit = |root: &mut Vec<InlineNode>,
                stack: &mut [(InlineTag, Vec<InlineNode>)],
                node: InlineNode| {
        if let Some((_, children)) = stack.last_mut() {
            push_inline_node(children, node);
        } else {
            push_inline_node(root, node);
        }
    };

    for tok in &tokens[start_idx..] {
        match tok {
            InlineToken::Node(node) => emit(&mut root, &mut stack, node.clone()),
            InlineToken::Bracket { is_image } => emit(
                &mut root,
                &mut stack,
                InlineNode::Text(if *is_image { "![" } else { "[" }.to_owned()),
            ),
            InlineToken::Delim(d) => {
                for _ in &d.close_tags {
                    if skipped_depth > 0 {
                        skipped_depth -= 1;
                        continue;
                    }
                    let Some((tag, children)) = stack.pop() else {
                        break;
                    };
                    let wrapped = match tag {
                        InlineTag::Strong => InlineNode::Strong(children),
                        InlineTag::Em => InlineNode::Em(children),
                        InlineTag::Del => InlineNode::Del(children),
                    };
                    emit(&mut root, &mut stack, wrapped);
                }
                if d.count > 0 {
                    let s: String = std::iter::repeat_n(d.ch, d.count).collect();
                    emit(&mut root, &mut stack, InlineNode::Text(s));
                }
                for &tag in d.open_tags.iter().rev() {
                    if stack.len() >= MAX_INLINE_DEPTH {
                        skipped_depth += 1;
                    } else {
                        stack.push((tag, Vec::new()));
                    }
                }
            }
        }
    }

    while let Some((_, children)) = stack.pop() {
        for child in children {
            emit(&mut root, &mut stack, child);
        }
    }

    root
}

fn parse_inline(text: &str) -> Vec<InlineNode> {
    if text.is_empty() {
        return Vec::new();
    }
    let chars: Vec<char> = text.chars().collect();
    let n = chars.len();

    let mut bt_idx = if text.contains('`') {
        Some(BacktickIndex::build(&chars))
    } else {
        None
    };
    let mut wl_idx = if text.contains("[[") {
        Some(WikilinkIndex::build(&chars))
    } else {
        None
    };
    let paren_close = if text.contains('(') {
        Some(build_paren_close_map(&chars))
    } else {
        None
    };

    let mut tokens: Vec<InlineToken> = Vec::new();
    let mut bracket_stack: Vec<BracketEntry> = Vec::new();
    let mut link_epoch = 0usize;
    let mut delim_head: Option<usize> = None;
    let mut delim_tail: Option<usize> = None;
    let mut delim_seq = 0usize;

    let mut i = 0usize;
    while i < n {
        let ch = chars[i];

        // Hard line break via trailing backslash before newline.
        if ch == '\\' && i + 1 < n && chars[i + 1] == '\n' {
            tokens.push(InlineToken::Node(InlineNode::Br));
            i += 2;
            continue;
        }

        // Backslash escape for ASCII punctuation.
        if ch == '\\' && i + 1 < n && is_escapable_ascii(chars[i + 1]) {
            let mut buf = [0u8; 4];
            append_text_token(&mut tokens, chars[i + 1].encode_utf8(&mut buf));
            i += 2;
            continue;
        }

        // Soft or hard line break on newline (2+ trailing spaces -> <br>).
        if ch == '\n' {
            let spaces = if i > 0 && chars[i - 1] == ' ' {
                trim_trailing_spaces(&mut tokens)
            } else {
                0
            };
            if spaces >= 2 {
                tokens.push(InlineToken::Node(InlineNode::Br));
            } else {
                append_text_token(&mut tokens, " ");
            }
            i += 1;
            continue;
        }

        // Inline code span (exact backtick run length, linear time).
        if ch == '`'
            && let Some(ref mut bt) = bt_idx
        {
            let mut run = 1usize;
            while i + run < n && chars[i + run] == '`' {
                run += 1;
            }
            if let Some(end) = bt.find_matching(run, i + run) {
                let code: String = chars[i + run..end].iter().collect();
                let trimmed = if code.len() >= 2
                    && code.starts_with(' ')
                    && code.ends_with(' ')
                    && code.chars().any(|c| c != ' ')
                {
                    code[1..code.len() - 1].to_owned()
                } else {
                    code
                };
                tokens.push(InlineToken::Node(InlineNode::Code(trimmed)));
                i = end + run;
                continue;
            }
            let literal: String = std::iter::repeat_n('`', run).collect();
            append_text_token(&mut tokens, &literal);
            i += run;
            continue;
        }

        // Escurel wikilink: [[skill::id]] or [[skill::id|label]].
        if ch == '['
            && i + 1 < n
            && chars[i + 1] == '['
            && let Some(ref mut wl) = wl_idx
        {
            if let Some(end) = wl.find_end(i, true) {
                let inner: String = chars[i + 2..end].iter().collect();
                if !inner.trim().is_empty() {
                    let norm = |s: &str| s.split_whitespace().collect::<Vec<_>>().join(" ");
                    let (target, label) = match inner.split_once('|') {
                        Some((t, l)) => {
                            let nt = norm(t);
                            let nl = norm(l);
                            let display = if nl.is_empty() { nt.clone() } else { nl };
                            (nt, display)
                        }
                        None => {
                            let nt = norm(&inner);
                            (nt.clone(), nt)
                        }
                    };
                    if !target.is_empty() {
                        tokens.push(InlineToken::Node(InlineNode::Wikilink { target, label }));
                        i = end + 2;
                        continue;
                    }
                }
            }
            append_text_token(&mut tokens, "[");
            i += 1;
            continue;
        }

        // Image opener `![` (skip when followed by `[` so `![[target]]` parses `!` + wikilink).
        if ch == '!' && i + 1 < n && chars[i + 1] == '[' && chars.get(i + 2) != Some(&'[') {
            bracket_stack.push(BracketEntry {
                token_idx: tokens.len(),
                label_start: i + 2,
                is_image: true,
                epoch: link_epoch,
                prev_delim: delim_tail,
            });
            tokens.push(InlineToken::Bracket { is_image: true });
            i += 2;
            continue;
        }

        // Link opener `[`.
        if ch == '[' {
            bracket_stack.push(BracketEntry {
                token_idx: tokens.len(),
                label_start: i + 1,
                is_image: false,
                epoch: link_epoch,
                prev_delim: delim_tail,
            });
            tokens.push(InlineToken::Bracket { is_image: false });
            i += 1;
            continue;
        }

        // Link or image closer `]`.
        if ch == ']' {
            if let Some(opener) = bracket_stack.pop() {
                let opener_active = opener.is_image || opener.epoch == link_epoch;
                if opener_active
                    && i + 1 < n
                    && chars[i + 1] == '('
                    && let Some(ref pmap) = paren_close
                    && let Some(&close_paren) = pmap.get(&(i + 1))
                    && !chars[i + 2..close_paren].contains(&'\n')
                {
                    let raw_dest: String = chars[i + 2..close_paren].iter().collect();
                    let dest = extract_md_destination(&raw_dest);

                    if opener.is_image {
                        let alt: String = chars[opener.label_start..i].iter().collect();
                        tokens.truncate(opener.token_idx);
                        truncate_delims_after(
                            &mut tokens,
                            &mut delim_head,
                            &mut delim_tail,
                            opener.prev_delim,
                        );
                        if is_allowed_image_url(dest) {
                            tokens.push(InlineToken::Node(InlineNode::Image {
                                src: dest.to_owned(),
                                alt,
                            }));
                        } else {
                            // Unsafe scheme (javascript:, vbscript:, data:text/html,
                            // data:image/svg+xml, file:, etc.): drop URL and render safe alt text.
                            append_text_token(&mut tokens, &alt);
                        }
                        i = close_paren + 1;
                        continue;
                    }

                    process_emphasis(
                        &mut tokens,
                        &mut delim_head,
                        &mut delim_tail,
                        opener.prev_delim,
                    );
                    let label_nodes = materialize_tokens(&tokens, opener.token_idx + 1);
                    tokens.truncate(opener.token_idx);
                    truncate_delims_after(
                        &mut tokens,
                        &mut delim_head,
                        &mut delim_tail,
                        opener.prev_delim,
                    );
                    if is_allowed_link_scheme(dest) {
                        link_epoch += 1;
                        tokens.push(InlineToken::Node(InlineNode::Link {
                            href: dest.to_owned(),
                            children: label_nodes,
                        }));
                    } else {
                        for node in label_nodes {
                            tokens.push(InlineToken::Node(node));
                        }
                    }
                    i = close_paren + 1;
                    continue;
                }
            }
            append_text_token(&mut tokens, "]");
            i += 1;
            continue;
        }

        // Emphasis / strikethrough delimiter runs (`*`, `_`, `~~`).
        if matches!(ch, '*' | '_' | '~') {
            let mut run = 1usize;
            while i + run < n && chars[i + run] == ch {
                run += 1;
            }
            if ch == '~' && run != 2 {
                let literal: String = std::iter::repeat_n(ch, run).collect();
                append_text_token(&mut tokens, &literal);
                i += run;
                continue;
            }
            let before = if i == 0 { ' ' } else { chars[i - 1] };
            let after = if i + run >= n { ' ' } else { chars[i + run] };
            let before_ws = before.is_whitespace();
            let after_ws = after.is_whitespace();
            let before_punct = is_punct_char(before);
            let after_punct = is_punct_char(after);
            let left_flanking = !after_ws && (!after_punct || before_ws || before_punct);
            let right_flanking = !before_ws && (!before_punct || after_ws || after_punct);
            let can_open = if ch == '_' {
                left_flanking && (!right_flanking || before_punct)
            } else {
                left_flanking
            };
            let can_close = if ch == '_' {
                right_flanking && (!left_flanking || after_punct)
            } else {
                right_flanking
            };

            if !can_open && !can_close {
                let literal: String = std::iter::repeat_n(ch, run).collect();
                append_text_token(&mut tokens, &literal);
            } else {
                delim_seq += 1;
                let idx = tokens.len();
                let prev = delim_tail;
                if let Some(p) = prev {
                    delim_data_mut(&mut tokens, p).next = Some(idx);
                } else {
                    delim_head = Some(idx);
                }
                delim_tail = Some(idx);
                tokens.push(InlineToken::Delim(DelimData {
                    ch,
                    count: run,
                    orig_count: run,
                    can_open,
                    can_close,
                    seq: delim_seq,
                    open_tags: Vec::new(),
                    close_tags: Vec::new(),
                    prev,
                    next: None,
                }));
            }
            i += run;
            continue;
        }

        let mut buf = [0u8; 4];
        append_text_token(&mut tokens, ch.encode_utf8(&mut buf));
        i += 1;
    }

    process_emphasis(&mut tokens, &mut delim_head, &mut delim_tail, None);
    materialize_tokens(&tokens, 0)
}

fn plain_text_of_inlines(nodes: &[InlineNode], out: &mut String) {
    for node in nodes {
        match node {
            InlineNode::Text(s) | InlineNode::Code(s) => out.push_str(s),
            InlineNode::Br => out.push(' '),
            InlineNode::Strong(c)
            | InlineNode::Em(c)
            | InlineNode::Del(c)
            | InlineNode::Link { children: c, .. } => plain_text_of_inlines(c, out),
            InlineNode::Image { alt, .. } => out.push_str(alt),
            InlineNode::Wikilink { label, .. } => out.push_str(label),
        }
    }
}

fn render_inline_nodes_html(nodes: &[InlineNode], out: &mut String) {
    for node in nodes {
        match node {
            InlineNode::Text(s) => out.push_str(&escape_html(s)),
            InlineNode::Code(s) => {
                out.push_str("<code>");
                out.push_str(&escape_html(s));
                out.push_str("</code>");
            }
            InlineNode::Br => out.push_str("<br>"),
            InlineNode::Strong(c) => {
                out.push_str("<strong>");
                render_inline_nodes_html(c, out);
                out.push_str("</strong>");
            }
            InlineNode::Em(c) => {
                out.push_str("<em>");
                render_inline_nodes_html(c, out);
                out.push_str("</em>");
            }
            InlineNode::Del(c) => {
                out.push_str("<del>");
                render_inline_nodes_html(c, out);
                out.push_str("</del>");
            }
            InlineNode::Link { href, children } => {
                out.push_str(r#"<a href=""#);
                out.push_str(&escape_html(href));
                out.push_str(r#"" rel="noopener noreferrer">"#);
                render_inline_nodes_html(children, out);
                out.push_str("</a>");
            }
            InlineNode::Image { src, alt } => {
                out.push_str(r#"<img src=""#);
                out.push_str(&escape_html(src));
                out.push_str(r#"" alt=""#);
                out.push_str(&escape_html(alt));
                out.push_str(r#"" loading="lazy">"#);
            }
            InlineNode::Wikilink { target, label } => {
                let esc_target = escape_html(target);
                out.push_str(r#"<span class="wikilink" data-wikilink=""#);
                out.push_str(&esc_target);
                out.push_str(r#"" title=""#);
                out.push_str(&esc_target);
                out.push_str(r#"">"#);
                out.push_str(&escape_html(label));
                out.push_str("</span>");
            }
        }
    }
}

fn render_inline_html(text: &str) -> String {
    let nodes = parse_inline(text);
    let mut out = String::with_capacity(text.len());
    render_inline_nodes_html(&nodes, &mut out);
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

/// Split a pipe-table row into cells while preserving `\|`, `` `a|b` ``, and `[[skill::id|label]]`.
fn split_table_row(line: &str) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    let n = chars.len();
    let mut bt_idx = if line.contains('`') {
        Some(BacktickIndex::build(&chars))
    } else {
        None
    };
    let mut wl_idx = if line.contains("[[") {
        Some(WikilinkIndex::build(&chars))
    } else {
        None
    };
    let mut cells = Vec::new();
    let mut cur = String::new();
    let mut i = 0usize;

    while i < n {
        let ch = chars[i];
        if ch == '\\' && i + 1 < n {
            match chars[i + 1] {
                '|' => {
                    cur.push('|');
                    i += 2;
                    continue;
                }
                '\\' => {
                    cur.push_str("\\\\");
                    i += 2;
                    continue;
                }
                '`' => {
                    cur.push_str("\\`");
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }
        if ch == '`'
            && let Some(ref mut bt) = bt_idx
        {
            let mut run = 1usize;
            while i + run < n && chars[i + run] == '`' {
                run += 1;
            }
            if let Some(end) = bt.find_matching(run, i + run) {
                let mut k = i;
                while k < end + run {
                    if chars[k] == '\\' && k + 1 < end + run && chars[k + 1] == '|' {
                        cur.push('|');
                        k += 2;
                    } else {
                        cur.push(chars[k]);
                        k += 1;
                    }
                }
                i = end + run;
                continue;
            }
            for _ in 0..run {
                cur.push('`');
            }
            i += run;
            continue;
        }
        if ch == '['
            && i + 1 < n
            && chars[i + 1] == '['
            && let Some(ref mut wl) = wl_idx
            && let Some(end) = wl.find_end(i, false)
        {
            let inner: String = chars[i + 2..end].iter().collect();
            if !inner.trim().is_empty() {
                let span: String = chars[i..end + 2].iter().collect();
                cur.push_str(&span.replace("\\|", "|"));
                i = end + 2;
                continue;
            }
        }
        if ch == '|' {
            cells.push(cur);
            cur = String::new();
            i += 1;
            continue;
        }
        cur.push(ch);
        i += 1;
    }
    cells.push(cur);
    if cells.first().is_some_and(|c| c.trim().is_empty()) {
        cells.remove(0);
    }
    if cells.last().is_some_and(|c| c.trim().is_empty()) {
        cells.pop();
    }
    cells.into_iter().map(|c| c.trim().to_owned()).collect()
}

fn is_table_separator(line: &str) -> bool {
    let cells = split_table_row(line);
    !cells.is_empty()
        && cells.iter().all(|c| {
            let s = c.trim();
            let inner = s
                .strip_prefix(':')
                .unwrap_or(s)
                .strip_suffix(':')
                .unwrap_or(s.strip_prefix(':').unwrap_or(s));
            !inner.is_empty() && inner.chars().all(|ch| ch == '-')
        })
}

fn table_col_align(sep: &str) -> Option<&'static str> {
    let s = sep.trim();
    let left = s.starts_with(':');
    let right = s.ends_with(':');
    match (left, right) {
        (true, true) => Some("center"),
        (false, true) => Some("right"),
        (true, false) => Some("left"),
        (false, false) => None,
    }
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
article img { max-width: 100%; height: auto; }
del { color: var(--muted); text-decoration: line-through; }
ul, ol { padding-left: 1.6em; }
li > ul, li > ol { margin: 0.25em 0; }
ul.has-tasks, ol.has-tasks { list-style: none; padding-left: 0.4em; }
li.task-item > .task-row { display: flex; align-items: flex-start; gap: 0.45rem; }
li.task-item > .task-row > input.task-checkbox { margin-top: 0.28em; flex: none; cursor: default; }
li.task-item > ul, li.task-item > ol { margin-left: 1.4em; }
a { color: var(--accent); }
.wikilink {
  display: inline-flex;
  align-items: baseline;
  padding: 0.04em 0.45em;
  border-radius: 999px;
  border: 1px solid var(--border);
  background: var(--surface);
  color: var(--accent);
  font-size: 0.92em;
  font-weight: 500;
}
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
.md-alert {
  --alert-accent: #2563eb;
  margin: 1rem 0;
  padding: 0.65rem 1rem;
  border: 1px solid var(--border);
  border-left: 4px solid var(--alert-accent);
  border-radius: 6px;
  background: var(--surface);
}
.md-alert-note { --alert-accent: #2563eb; }
.md-alert-tip { --alert-accent: #047857; }
.md-alert-important { --alert-accent: #6d28d9; }
.md-alert-warning { --alert-accent: #b45309; }
.md-alert-caution { --alert-accent: #b91c1c; }
:root[data-theme="dark"] .md-alert-note { --alert-accent: #60a5fa; }
:root[data-theme="dark"] .md-alert-tip { --alert-accent: #34d399; }
:root[data-theme="dark"] .md-alert-important { --alert-accent: #a78bfa; }
:root[data-theme="dark"] .md-alert-warning { --alert-accent: #fbbf24; }
:root[data-theme="dark"] .md-alert-caution { --alert-accent: #f87171; }
.md-alert-title {
  font-size: 0.78rem;
  font-weight: 700;
  letter-spacing: 0.04em;
  text-transform: uppercase;
  color: var(--alert-accent);
  margin-bottom: 0.35rem;
}
.md-alert-body > :first-child { margin-top: 0; }
.md-alert-body > :last-child { margin-bottom: 0; }
.md-table-wrap { overflow-x: auto; margin: 1rem 0; }
table { border-collapse: collapse; width: 100%; font-size: 0.92rem; }
th, td { border: 1px solid var(--border); padding: 0.45rem 0.65rem; text-align: left; }
th.align-center, td.align-center { text-align: center; }
th.align-right, td.align-right { text-align: right; }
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

struct VizRenderCursor<'a> {
    rendered: &'a [RenderedVizBlock],
    used: Vec<bool>,
    visible_idx: usize,
}

fn indent_width(line: &str) -> usize {
    let mut width = 0usize;
    for ch in line.chars() {
        match ch {
            ' ' => width += 1,
            '\t' => width += 4 - (width % 4),
            _ => break,
        }
    }
    width
}

fn dedent_lines<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    let min = lines
        .iter()
        .filter(|l| !l.trim().is_empty())
        .map(|l| indent_width(l))
        .min()
        .unwrap_or(0);
    if min == 0 {
        return lines.to_vec();
    }
    lines
        .iter()
        .map(|line| {
            let mut removed = 0usize;
            let mut byte_idx = 0usize;
            for (idx, ch) in line.char_indices() {
                if removed >= min {
                    break;
                }
                match ch {
                    ' ' => {
                        removed += 1;
                        byte_idx = idx + 1;
                    }
                    '\t' => {
                        removed += 4 - (removed % 4);
                        byte_idx = idx + 1;
                    }
                    _ => break,
                }
            }
            &line[byte_idx..]
        })
        .collect()
}

fn parse_atx_heading(line: &str) -> Option<(usize, &str)> {
    let leading = indent_width(line);
    if leading > 3 {
        return None;
    }
    let trimmed = line.trim_start();
    let hashes = trimmed.chars().take_while(|&c| c == '#').count();
    if !(1..=6).contains(&hashes) {
        return None;
    }
    let rest = &trimmed[hashes..];
    if !rest.starts_with(' ') && !rest.starts_with('\t') {
        return None;
    }
    let mut content = rest.trim();
    let trimmed_hashes = content.trim_end_matches('#');
    if trimmed_hashes.len() < content.len()
        && (trimmed_hashes.is_empty()
            || trimmed_hashes.ends_with(' ')
            || trimmed_hashes.ends_with('\t'))
    {
        content = trimmed_hashes.trim_end();
    }
    Some((hashes, content))
}

fn strip_blockquote_prefix(line: &str) -> Option<&str> {
    let bytes = line.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() && bytes[i] == b' ' && i < 3 {
        i += 1;
    }
    if bytes.get(i) != Some(&b'>') {
        return None;
    }
    i += 1;
    if matches!(bytes.get(i), Some(b' ' | b'\t')) {
        i += 1;
    }
    Some(&line[i..])
}

fn parse_alert_marker(line: &str) -> Option<(&'static str, &'static str, &str)> {
    let trimmed = line.trim();
    let rest = trimmed.strip_prefix("[!")?;
    let close = rest.find(']')?;
    let kind = &rest[..close];
    let after = &rest[close + 1..];
    if !after.is_empty() && !after.starts_with(' ') && !after.starts_with('\t') {
        return None;
    }
    let (variant, label) = if kind.eq_ignore_ascii_case("NOTE") {
        ("note", "Note")
    } else if kind.eq_ignore_ascii_case("TIP") {
        ("tip", "Tip")
    } else if kind.eq_ignore_ascii_case("IMPORTANT") {
        ("important", "Important")
    } else if kind.eq_ignore_ascii_case("WARNING") {
        ("warning", "Warning")
    } else if kind.eq_ignore_ascii_case("CAUTION") {
        ("caution", "Caution")
    } else {
        return None;
    };
    Some((variant, label, after.trim()))
}

struct ListMarker<'a> {
    indent: usize,
    ordered: bool,
    start: usize,
    rest: &'a str,
}

fn parse_list_item(line: &str) -> Option<ListMarker<'_>> {
    let indent = indent_width(line);
    let trimmed = line.trim_start();
    if let Some(first) = trimmed.chars().next()
        && matches!(first, '-' | '*' | '+')
    {
        let after = &trimmed[1..];
        if let Some(rest) = after.strip_prefix(' ').or_else(|| after.strip_prefix('\t')) {
            return Some(ListMarker {
                indent,
                ordered: false,
                start: 1,
                rest: rest.trim_start_matches([' ', '\t']),
            });
        }
    }
    let digit_len = trimmed.bytes().take_while(|b| b.is_ascii_digit()).count();
    if (1..=9).contains(&digit_len)
        && matches!(trimmed.as_bytes().get(digit_len), Some(b'.' | b')'))
    {
        let after = &trimmed[digit_len + 1..];
        if let Some(rest) = after.strip_prefix(' ').or_else(|| after.strip_prefix('\t')) {
            let start = trimmed[..digit_len].parse::<usize>().unwrap_or(1);
            return Some(ListMarker {
                indent,
                ordered: true,
                start,
                rest: rest.trim_start_matches([' ', '\t']),
            });
        }
    }
    None
}

fn parse_task_marker(text: &str) -> Option<(bool, &str)> {
    let bytes = text.as_bytes();
    if bytes.len() < 3 || bytes[0] != b'[' || bytes[2] != b']' {
        return None;
    }
    let checked = match bytes[1] {
        b' ' => false,
        b'x' | b'X' => true,
        _ => return None,
    };
    let after = &text[3..];
    if after.is_empty() {
        return Some((checked, ""));
    }
    if after.starts_with(' ') || after.starts_with('\t') {
        return Some((checked, after.trim_start_matches([' ', '\t'])));
    }
    None
}

fn is_closing_fence(line: &str, fence_char: char, fence_len: usize) -> bool {
    let close = line.trim_start();
    let count = close.chars().take_while(|&c| c == fence_char).count();
    count >= fence_len && close[count..].trim().is_empty()
}

fn starts_block(line: &str) -> bool {
    let leading = indent_width(line);
    let trimmed = line.trim_start();
    parse_atx_heading(line).is_some()
        || (leading <= 3 && is_hr(trimmed))
        || (leading <= 3 && parse_fence_open(trimmed).is_some())
        || strip_blockquote_prefix(line).is_some()
        || parse_list_item(line).is_some_and(|m| m.indent <= 3)
}

fn is_table_start(lines: &[&str], idx: usize) -> bool {
    let Some(&line) = lines.get(idx) else {
        return false;
    };
    let Some(&sep_line) = lines.get(idx + 1) else {
        return false;
    };
    if !line.contains('|') || !is_table_separator(sep_line) {
        return false;
    }
    let head = split_table_row(line);
    let sep = split_table_row(sep_line);
    !head.is_empty() && head.len() == sep.len()
}

fn render_blocks_html(
    lines: &[&str],
    viz: &mut VizRenderCursor<'_>,
    depth: usize,
    content: &mut String,
) {
    let mut i = 0usize;

    while i < lines.len() {
        let line = lines[i];
        let trimmed = line.trim_start();
        let leading = indent_width(line);

        // Fenced code blocks & viz blocks.
        if leading <= 3
            && let Some((fence_char, fence_len, info)) = parse_fence_open(trimmed)
        {
            i += 1;
            let mut inner = Vec::new();
            while i < lines.len() {
                if is_closing_fence(lines[i], fence_char, fence_len) {
                    i += 1;
                    break;
                }
                inner.push(lines[i]);
                i += 1;
            }
            if is_viz_lang(info) {
                if !is_setup_only_fence(&inner) {
                    let block = pick_rendered(viz.rendered, &mut viz.used, viz.visible_idx);
                    let fallback = format!("viz-{}", viz.visible_idx);
                    content.push_str(&render_viz_figure_html(block, &fallback));
                    content.push('\n');
                    viz.visible_idx += 1;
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
        if let Some((hashes, htext)) = parse_atx_heading(line) {
            content.push_str(&format!(
                "<h{hashes}>{}</h{hashes}>\n",
                render_inline_html(htext)
            ));
            i += 1;
            continue;
        }

        // Horizontal rule.
        if leading <= 3 && is_hr(trimmed) {
            content.push_str("<hr>\n");
            i += 1;
            continue;
        }

        // Pipe table.
        if is_table_start(lines, i) {
            let headers = split_table_row(trimmed);
            let aligns: Vec<Option<&'static str>> = split_table_row(lines[i + 1])
                .iter()
                .map(|s| table_col_align(s))
                .collect();
            let col_count = headers.len();
            i += 2;
            content.push_str(r#"<div class="md-table-wrap"><table><thead><tr>"#);
            for (idx, h) in headers.iter().enumerate() {
                match aligns.get(idx).copied().flatten() {
                    Some(al) => content.push_str(&format!(r#"<th class="align-{al}">"#)),
                    None => content.push_str("<th>"),
                }
                content.push_str(&render_inline_html(h));
                content.push_str("</th>");
            }
            content.push_str("</tr></thead><tbody>");
            while i < lines.len() {
                let row_line = lines[i].trim();
                if row_line.is_empty() || !row_line.contains('|') {
                    break;
                }
                let raw_cells = split_table_row(row_line);
                content.push_str("<tr>");
                for idx in 0..col_count {
                    let cell_text = if idx + 1 == col_count && raw_cells.len() > col_count {
                        raw_cells[idx..].join(" | ")
                    } else {
                        raw_cells.get(idx).cloned().unwrap_or_default()
                    };
                    match aligns.get(idx).copied().flatten() {
                        Some(al) => content.push_str(&format!(r#"<td class="align-{al}">"#)),
                        None => content.push_str("<td>"),
                    }
                    content.push_str(&render_inline_html(&cell_text));
                    content.push_str("</td>");
                }
                content.push_str("</tr>");
                i += 1;
            }
            content.push_str("</tbody></table></div>\n");
            continue;
        }

        // Blockquote or GitHub-style alert (> [!NOTE|TIP|IMPORTANT|WARNING|CAUTION]).
        if strip_blockquote_prefix(line).is_some() {
            let mut inner = Vec::new();
            while i < lines.len() {
                if let Some(rest) = strip_blockquote_prefix(lines[i]) {
                    inner.push(rest);
                    i += 1;
                } else {
                    break;
                }
            }
            if depth >= MAX_QUOTE_DEPTH {
                content.push_str("<p>");
                content.push_str(&escape_html(&inner.join(" ")));
                content.push_str("</p>\n");
                continue;
            }
            if let Some(&first) = inner.first()
                && let Some((variant, label, tail)) = parse_alert_marker(first)
            {
                let mut body_lines = Vec::new();
                if !tail.is_empty() {
                    body_lines.push(tail);
                }
                body_lines.extend_from_slice(&inner[1..]);
                let mut body_html = String::new();
                render_blocks_html(&body_lines, viz, depth + 1, &mut body_html);
                content.push_str(&format!(
                    r#"<div class="md-alert md-alert-{variant}" role="note"><div class="md-alert-title">{label}</div><div class="md-alert-body">{}</div></div>"#,
                    body_html.trim_end_matches('\n')
                ));
                content.push('\n');
                continue;
            }
            let mut bq_html = String::new();
            render_blocks_html(&inner, viz, depth + 1, &mut bq_html);
            content.push_str("<blockquote>");
            content.push_str(bq_html.trim_end_matches('\n'));
            content.push_str("</blockquote>\n");
            continue;
        }

        // Unordered, ordered, task, and nested lists.
        if let Some(first_marker) = parse_list_item(line)
            && first_marker.indent <= 3
        {
            let ordered = first_marker.ordered;
            let start = first_marker.start;
            let base_indent = first_marker.indent;

            struct RawListItem<'a> {
                text: String,
                checked: Option<bool>,
                child_lines: Vec<&'a str>,
            }

            let mut raw_items: Vec<RawListItem<'_>> = Vec::new();
            let mut child_fence: Option<(char, usize)> = None;

            while i < lines.len() {
                let cur = lines[i];
                if cur.trim().is_empty() {
                    if child_fence.is_some()
                        && let Some(last) = raw_items.last_mut()
                    {
                        last.child_lines.push("");
                        i += 1;
                        continue;
                    }
                    let mut k = i + 1;
                    while k < lines.len() && lines[k].trim().is_empty() {
                        k += 1;
                    }
                    if k >= lines.len() || raw_items.is_empty() {
                        break;
                    }
                    let next = lines[k];
                    let next_indent = indent_width(next);
                    if next_indent > base_indent {
                        if let Some(last) = raw_items.last_mut() {
                            last.child_lines.push("");
                        }
                        i = k;
                        continue;
                    }
                    if let Some(next_m) = parse_list_item(next)
                        && next_m.indent == base_indent
                        && next_m.ordered == ordered
                    {
                        i = k;
                        continue;
                    }
                    break;
                }

                let cur_indent = indent_width(cur);
                let marker_opt = parse_list_item(cur);
                if let Some(ref m) = marker_opt
                    && cur_indent <= base_indent
                    && child_fence.is_none()
                {
                    if cur_indent == base_indent && m.ordered == ordered {
                        let (checked, text) = match parse_task_marker(m.rest) {
                            Some((c, rest)) => (Some(c), rest.to_owned()),
                            None => (None, m.rest.to_owned()),
                        };
                        raw_items.push(RawListItem {
                            text,
                            checked,
                            child_lines: Vec::new(),
                        });
                        i += 1;
                        continue;
                    }
                    break;
                }

                if cur_indent > base_indent
                    && let Some(last) = raw_items.last_mut()
                {
                    let trimmed_start = cur.trim_start();
                    if let Some((fc, fl)) = child_fence {
                        last.child_lines.push(cur);
                        if is_closing_fence(trimmed_start, fc, fl) {
                            child_fence = None;
                        }
                        i += 1;
                        continue;
                    }
                    let fence_start = parse_fence_open(trimmed_start);
                    if marker_opt.is_some()
                        || !last.child_lines.is_empty()
                        || fence_start.is_some()
                        || starts_block(trimmed_start)
                    {
                        last.child_lines.push(cur);
                        if let Some((fc, fl, _)) = fence_start {
                            child_fence = Some((fc, fl));
                        }
                        i += 1;
                        continue;
                    }
                    last.text.push('\n');
                    last.text.push_str(trimmed_start);
                    i += 1;
                    continue;
                }
                break;
            }

            let has_tasks = raw_items.iter().any(|it| it.checked.is_some());
            if ordered {
                content.push_str("<ol");
                if has_tasks {
                    content.push_str(r#" class="has-tasks""#);
                }
                if start != 1 {
                    content.push_str(&format!(r#" start="{start}""#));
                }
                content.push('>');
            } else if has_tasks {
                content.push_str(r#"<ul class="has-tasks">"#);
            } else {
                content.push_str("<ul>");
            }

            for item in raw_items {
                let inline_nodes = parse_inline(item.text.trim_end());
                let mut item_html = String::new();
                render_inline_nodes_html(&inline_nodes, &mut item_html);

                let mut sub_html = String::new();
                if !item.child_lines.is_empty() {
                    let dedented = dedent_lines(&item.child_lines);
                    if depth >= MAX_LIST_DEPTH {
                        let flat: Vec<&str> = dedented
                            .into_iter()
                            .map(str::trim)
                            .filter(|l| !l.is_empty())
                            .collect();
                        if !flat.is_empty() {
                            sub_html.push_str("<p>");
                            for (idx, fl) in flat.iter().enumerate() {
                                if idx > 0 {
                                    sub_html.push_str("<br>");
                                }
                                sub_html.push_str(&escape_html(fl));
                            }
                            sub_html.push_str("</p>");
                        }
                    } else {
                        render_blocks_html(&dedented, viz, depth + 1, &mut sub_html);
                        // Strip inter-block newlines inside <li> for clean compact nested list HTML.
                        sub_html = sub_html
                            .trim_end_matches('\n')
                            .replace("</ul>\n<", "</ul><")
                            .replace("</ol>\n<", "</ol><");
                    }
                }

                if let Some(checked) = item.checked {
                    let mut label_plain = String::new();
                    plain_text_of_inlines(&inline_nodes, &mut label_plain);
                    let label_trimmed = label_plain.trim();
                    let aria_label = if label_trimmed.is_empty() {
                        if checked {
                            "Completed task".to_owned()
                        } else {
                            "Incomplete task".to_owned()
                        }
                    } else if checked {
                        format!("Completed: {label_trimmed}")
                    } else {
                        format!("Incomplete: {label_trimmed}")
                    };
                    let checked_attr = if checked { " checked" } else { "" };
                    content.push_str(&format!(
                        r#"<li class="task-item"><div class="task-row"><input type="checkbox" class="task-checkbox" disabled{checked_attr} aria-label="{}"><span class="task-label">{item_html}</span></div>{sub_html}</li>"#,
                        escape_html(&aria_label)
                    ));
                } else {
                    content.push_str("<li>");
                    content.push_str(&item_html);
                    content.push_str(&sub_html);
                    content.push_str("</li>");
                }
            }

            if ordered {
                content.push_str("</ol>\n");
            } else {
                content.push_str("</ul>\n");
            }
            continue;
        }

        // Paragraph.
        let mut para = vec![trimmed];
        i += 1;
        while i < lines.len() {
            let next_line = lines[i];
            let nt = next_line.trim_start();
            if nt.is_empty() || starts_block(next_line) || is_table_start(lines, i) {
                break;
            }
            para.push(nt);
            i += 1;
        }
        content.push_str("<p>");
        content.push_str(&render_inline_html(&para.join("\n")));
        content.push_str("</p>\n");
    }
}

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
    let mut viz = VizRenderCursor {
        rendered,
        used: vec![false; rendered.len()],
        visible_idx: 0,
    };
    let mut content = String::new();
    render_blocks_html(&lines, &mut viz, 0, &mut content);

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

    #[test]
    fn p2_9_export_page_html_renders_safe_images_and_blocks_unsafe_schemes() {
        let body = concat!(
            "Safe HTTPS: ![diagram](https://example.com/arch.png)\n\n",
            "Safe HTTP with query: ![photo \"q\" <x> & 'y'](http://example.com/a.jpg?x=1&y=2)\n\n",
            "Safe relative: ![local](assets/chart.png)\n\n",
            "Safe PNG data URI: ![dot](data:image/png;base64,iVBORw0KGgo=)\n\n",
            "Unsafe JS: ![xss](javascript:alert(1))\n\n",
            "Unsafe VB: ![vb](vbscript:msgbox(1))\n\n",
            "Unsafe HTML data: ![html](data:text/html,<script>alert(1)</script>)\n\n",
            "Unsafe SVG data b64: ![svgb64](data:image/svg+xml;base64,PHN2ZyBvbmxvYWQ9YWxlcnQoMSk+PC9zdmc+)\n\n",
            "Unsafe SVG data raw: ![svgraw](data:image/svg+xml,<svg onload=alert(1)>)\n\n",
            "Unsafe file: ![file](file:///etc/passwd)\n\n",
            "Unsafe protocol-relative: ![proto](//evil.example/a.png)\n\n",
            "Unsafe traversal: ![trav](../secret.png)\n",
        );

        let html = export_page_html("Image Security", body, &[], VizTheme::Light)
            .expect("html export succeeds");

        // Must NOT mangle images into !<a href>alt</a>!
        assert!(
            !html.contains("!<a "),
            "Markdown image was mangled into !<a ...>: {html}"
        );
        assert!(
            html.contains(
                r#"<img src="https://example.com/arch.png" alt="diagram" loading="lazy">"#
            ),
            "missing safe HTTPS <img>: {html}"
        );
        assert!(
            html.contains(
                r#"<img src="http://example.com/a.jpg?x=1&amp;y=2" alt="photo &quot;q&quot; &lt;x&gt; &amp; &#39;y&#39;" loading="lazy">"#
            ),
            "missing escaped HTTP <img>: {html}"
        );
        assert!(
            html.contains(r#"<img src="assets/chart.png" alt="local" loading="lazy">"#),
            "missing safe relative <img>: {html}"
        );
        assert!(
            html.contains(
                r#"<img src="data:image/png;base64,iVBORw0KGgo=" alt="dot" loading="lazy">"#
            ),
            "missing safe raster data URI <img>: {html}"
        );

        // Unsafe schemes must never produce <img> or leak the scheme.
        for forbidden in [
            "javascript:",
            "vbscript:",
            "data:text/html",
            "data:image/svg+xml",
            "file:///etc/passwd",
            "//evil.example",
            "../secret.png",
        ] {
            assert!(
                !html.to_ascii_lowercase().contains(forbidden),
                "forbidden image URL {forbidden:?} leaked into HTML: {html}"
            );
        }
        assert!(html.contains("Unsafe JS: xss"));
    }

    #[test]
    fn p2_9_export_page_html_full_gfm_parity_and_realistic_e2e() {
        let body = r#"# Architecture & Review

![diagram](https://example.com/arch.png)
![xss](javascript:alert(1))

> [!NOTE]
> Helpful background for **reviewers**.

> [!TIP]
> Use `snake_case_id` in configs.

> [!IMPORTANT]
> Check [[supplier::acme|Acme GmbH]] and [[skill::triage]].

> [!WARNING]
> Do not skip ~~deprecated~~ _critical_ checks on `foo_bar_baz` or snake_case_id!

> [!CAUTION]
> Verify __all__ targets before deploying `[[code::ignored]]` and ![[skill::triage]].

Plain quote stays blockquote:

> Just a regular quote.

Task checklist:

- [ ] Review _em_ and __strong__ formatting with foo_bar_baz
- [x] Ship ~~legacy~~ replacement
  - [ ] Nested unchecked subtask
  - [X] Nested checked subtask

Nested lists:

- Top bullet
  - Level 2 bullet
    - Level 3 bullet
  1. Nested ordered one
  2. Nested ordered two
- Second top bullet

| Partner | Ref |
| --- | --- |
| Primary | [[supplier::acme|Acme GmbH]] |

```{sql}
#| label: revenue
#| fig-cap: "Quarterly revenue"
SELECT 'Q1'::XAXIS, 42::BARCHART;
```
"#;

        let rendered = vec![RenderedVizBlock {
            index: 0,
            label: "revenue".to_owned(),
            caption: Some("Quarterly revenue".to_owned()),
            kind: "chart".to_owned(),
            src: Some(svg_uri(GOOD_SVG)),
            alt: Some("Quarterly revenue chart".to_owned()),
            text_summary: None,
            truncated: Some(false),
            active_filters: vec![],
            error: None,
            error_code: None,
        }];

        let html = export_page_html("Architecture & Review", body, &rendered, VizTheme::Light)
            .expect("html export succeeds");

        // Zero XSS / strict CSP preserved.
        assert!(html.contains(STRICT_HTML_CSP));
        assert!(!html.to_ascii_lowercase().contains("javascript:"));
        assert!(!html.to_ascii_lowercase().contains("<script"));
        assert!(!html.contains("!<a "));

        // Safe image rendered cleanly.
        assert!(
            html.contains(
                r#"<img src="https://example.com/arch.png" alt="diagram" loading="lazy">"#
            )
        );

        // All 5 GitHub alerts rendered with semantic classes & titles.
        for (variant, label) in [
            ("note", "Note"),
            ("tip", "Tip"),
            ("important", "Important"),
            ("warning", "Warning"),
            ("caution", "Caution"),
        ] {
            assert!(
                html.contains(&format!(r#"class="md-alert md-alert-{variant}""#)),
                "missing alert variant {variant}: {html}"
            );
            assert!(
                html.contains(&format!(r#"<div class="md-alert-title">{label}</div>"#)),
                "missing alert title {label}: {html}"
            );
        }
        assert!(html.contains("<blockquote><p>Just a regular quote.</p></blockquote>"));

        // Strikethrough.
        assert!(html.contains("<del>deprecated</del>"));
        assert!(html.contains("<del>legacy</del>"));

        // Underscore emphasis works while intra-word underscores stay literal!
        assert!(html.contains("<em>critical</em>"));
        assert!(html.contains("<em>em</em>"));
        assert!(html.contains("<strong>all</strong>"));
        assert!(html.contains("<strong>strong</strong>"));
        assert!(html.contains("snake_case_id"));
        assert!(html.contains("foo_bar_baz"));
        assert!(!html.contains("<em>case</em>"));
        assert!(!html.contains("<em>bar</em>"));

        // Wikilinks rendered as semantic chips, escaped inside code, intact inside pipe tables!
        assert!(html.contains(
            r#"<span class="wikilink" data-wikilink="supplier::acme" title="supplier::acme">Acme GmbH</span>"#
        ));
        assert!(html.contains(
            r#"<span class="wikilink" data-wikilink="skill::triage" title="skill::triage">skill::triage</span>"#
        ));
        assert!(html.contains("<code>[[code::ignored]]</code>"));
        assert!(html.contains(
            r#"<td><span class="wikilink" data-wikilink="supplier::acme" title="supplier::acme">Acme GmbH</span></td>"#
        ));

        // Task lists with disabled checkboxes & semantic classes.
        assert!(html.contains(r#"<ul class="has-tasks">"#));
        assert!(html.contains(r#"<li class="task-item">"#));
        assert!(html.contains(r#"type="checkbox""#));
        assert!(html.contains("disabled"));
        assert!(html.contains("checked"));

        // Nested lists preserve hierarchy (<ul> inside <li>, <ol> inside <li>).
        assert!(html.contains(
            "Top bullet<ul><li>Level 2 bullet<ul><li>Level 3 bullet</li></ul></li></ul>"
        ));
        assert!(html.contains("<ol><li>Nested ordered one</li><li>Nested ordered two</li></ol>"));

        // Real rendered SVG viz still embedded alongside GFM content.
        assert!(html.contains("data:image/svg+xml;base64,"));
        assert!(html.contains("Quarterly revenue"));
    }

    #[test]
    fn p2_9_edge_cases_badges_balanced_parens_escaped_wikilinks_and_hostile_inputs() {
        // Linked image badge, balanced parens in URL, optional title, escaped wikilink, single ~.
        let body = concat!(
            "Badge: [![build](https://example.com/badge.png)](https://example.com/ci)\n\n",
            "Parens: ![wiki](https://en.wikipedia.org/wiki/Foo_(bar).png \"Wiki\")\n\n",
            "Single tilde: ~not-strike~ and ~~real-strike~~ and __my_var__ and a__b__c\n\n",
            "Evil wiki: [[a::<script>|<b>bad</b>]] and bang ![[skill::ok]]\n",
        );
        let html = export_page_html("Edges", body, &[], VizTheme::Dark).expect("html export");
        assert!(html.contains(
            r#"<a href="https://example.com/ci" rel="noopener noreferrer"><img src="https://example.com/badge.png" alt="build" loading="lazy"></a>"#
        ));
        assert!(html.contains(
            r#"<img src="https://en.wikipedia.org/wiki/Foo_(bar).png" alt="wiki" loading="lazy">"#
        ));
        assert!(html.contains("~not-strike~"));
        assert!(html.contains("<del>real-strike</del>"));
        assert!(html.contains("<strong>my_var</strong>"));
        assert!(html.contains("a__b__c"));
        assert!(!html.contains("<script>"));
        assert!(!html.contains("<b>bad</b>"));
        assert!(html.contains(
            r#"<span class="wikilink" data-wikilink="a::&lt;script&gt;" title="a::&lt;script&gt;">&lt;b&gt;bad&lt;/b&gt;</span>"#
        ));
        assert!(html.contains(
            r#"!<span class="wikilink" data-wikilink="skill::ok" title="skill::ok">skill::ok</span>"#
        ));

        // Deep nesting bounded safely (no stack overflow, content preserved).
        let deep_quotes = format!("{}deep-quote-text", "> ".repeat(30));
        let mut deep_list = String::new();
        for level in 0..20 {
            deep_list.push_str(&"  ".repeat(level));
            deep_list.push_str(&format!("- item-{level}\n"));
        }
        let deep_html = export_page_html(
            "Deep",
            &format!("{deep_quotes}\n\n{deep_list}"),
            &[],
            VizTheme::Light,
        )
        .expect("deep export");
        assert!(deep_html.contains("deep-quote-text"));
        assert!(deep_html.contains("item-0"));
        assert!(deep_html.contains("item-19"));

        // Hostile linear-time check on unmatched GFM delimiters.
        let hostile = format!(
            "{}{}{}{}{}",
            "_".repeat(20_000),
            "~~".repeat(10_000),
            "![".repeat(10_000),
            "[[".repeat(10_000),
            "(".repeat(10_000),
        );
        let t0 = std::time::Instant::now();
        let out = render_inline_html(&hostile);
        assert!(out.len() >= hostile.len());
        assert!(
            t0.elapsed() < std::time::Duration::from_secs(2),
            "render_inline_html hostile GFM input took {:?}",
            t0.elapsed()
        );
    }
}
