//! The **fenced-fields** codec: the fields in a fenced `yaml` code block at
//! the top of the file instead of front matter.
//!
//! For a remote store whose web editor does not keep YAML front matter (it
//! flattens the header into a paragraph) but keeps a code block as long as
//! nobody types in it. The file stays readable there, fields included; a
//! direct edit there can change the **text only**.
//!
//! # The remote form
//!
//! ````text
//! ```yaml
//! id: agent::a
//! skill: agent
//! ```
//!
//! # The body, as in the canonical page
//! ````
//!
//! [`Codec::encode`]: the front matter's lines go between an opening fence
//! line ```` ```yaml ```` and a closing fence line, then one blank line, then
//! the body byte for byte. Line endings, a byte-order mark and the bytes of
//! the fields are kept. A field line made of backticks only makes the fence
//! one backtick longer than the longest such line, so the block never closes
//! early. A page without front matter is refused ([`CodecError::NoFields`]).
//!
//! # Decoding
//!
//! The store's editor rewrites more than the person changed: it escapes
//! `[[links]]` as `\[\[links\]\]`, re-indents and re-marks lists, re-spaces
//! tables and marks their default alignment, inserts `&nbsp;` paragraphs and
//! trailing double spaces, and drops the final newline. Decoding against the
//! accepted page:
//!
//! 1. **Fields.** The accepted page's front matter is kept, byte for byte.
//!    A field block that differs from it (in a normal form: line endings and
//!    trailing blanks ignored) gives a notice; a damaged block (no closing
//!    fence) or a missing one gives a notice and the whole text counts as
//!    body. The page is identified by the file id, never by the block.
//! 2. **Text.** The body is compared with the accepted body in a normal form
//!    that undoes those rewrites, **outside fenced code and inline code
//!    only**: backslash escapes of ASCII punctuation removed, `&nbsp;` lines
//!    and blank lines dropped, trailing blanks removed, list markers unified
//!    (`*`, `+`, `-`; any number) and list indentation reduced to its nesting
//!    depth, table cells trimmed and a separator cell reduced to its
//!    alignment (none counts as left). Equal in that form: the accepted body
//!    is the result. Otherwise block by block (blocks are separated by blank
//!    lines; a fenced code block is one block): a block equal in that form
//!    to a block of the accepted body takes the accepted block's bytes; any
//!    other block enters the proposal as the person left it, with only
//!    `&nbsp;` lines, trailing blanks and the escaping of `[` and `]`
//!    removed. When in doubt a block counts as changed: the review shows the
//!    difference.
//!
//! Without an accepted page (a file the mirror has not accepted yet) the
//! field block must be readable; the fields are taken as they are and only
//! the escaping of `[` and `]` outside code is undone in the text.

use std::collections::HashMap;

use super::{Codec, CodecError, Decoded};

/// The notice for a field block that was changed in the remote store.
pub const NOTICE_FIELDS_CHANGED: &str =
    "the field block was changed in the remote store; the accepted fields are kept";
/// The notice for a field block whose closing fence is missing.
pub const NOTICE_FIELDS_DAMAGED: &str = "the field block in the remote store has no closing fence; \
     the accepted fields are kept and the whole text is taken as the body";
/// The notice for a file without a field block.
pub const NOTICE_FIELDS_MISSING: &str =
    "the field block is missing in the remote store; the accepted fields are kept";

/// See the module documentation.
#[derive(Debug, Clone, Copy, Default)]
pub struct FencedFieldsCodec;

impl Codec for FencedFieldsCodec {
    fn name(&self) -> &'static str {
        "fenced-fields"
    }

    fn encode(&self, canonical: &str) -> Result<Vec<u8>, CodecError> {
        let fm = split_front_matter(canonical).ok_or(CodecError::NoFields)?;
        let fence = "`".repeat(fence_len(fm.yaml));
        let mut out = String::with_capacity(canonical.len() + 16);
        out.push_str(fm.bom);
        out.push_str(&fence);
        out.push_str("yaml");
        out.push_str(fm.eol);
        out.push_str(fm.yaml);
        out.push_str(&fence);
        out.push_str(fm.close_eol);
        if fm.close_eol.ends_with('\n') {
            out.push_str(fm.eol);
        }
        out.push_str(fm.body);
        Ok(out.into_bytes())
    }

    fn decode(&self, remote: &[u8], accepted: Option<&str>) -> Result<Decoded, CodecError> {
        let text = std::str::from_utf8(remote).map_err(|_| CodecError::NotUtf8)?;
        let (bom, text) = match text.strip_prefix('\u{feff}') {
            Some(rest) => ("\u{feff}", rest),
            None => ("", text),
        };
        let accepted = accepted.and_then(|a| split_front_matter(a).map(|fm| (a, fm)));
        let mut notices = Vec::new();
        let content = match (find_field_block(text), accepted) {
            (Fields::Found(block), Some((page, fm))) => {
                if normal_yaml(block.yaml) != normal_yaml(fm.yaml) {
                    notices.push(NOTICE_FIELDS_CHANGED.to_owned());
                }
                join_head(
                    &page[..fm.head_len],
                    fm.eol,
                    &merge_body(block.body, fm.body),
                )
            }
            (Fields::Found(block), None) => {
                let mut out = String::with_capacity(text.len());
                out.push_str(bom);
                out.push_str("---");
                out.push_str(block.eol);
                out.push_str(block.yaml);
                out.push_str("---");
                out.push_str(block.close_eol);
                out.push_str(&unescape_links_outside_code(block.body));
                out
            }
            (Fields::Damaged(rest), Some((page, fm))) => {
                notices.push(NOTICE_FIELDS_DAMAGED.to_owned());
                join_head(&page[..fm.head_len], fm.eol, &merge_body(rest, fm.body))
            }
            (Fields::Missing, Some((page, fm))) => {
                notices.push(NOTICE_FIELDS_MISSING.to_owned());
                join_head(&page[..fm.head_len], fm.eol, &merge_body(text, fm.body))
            }
            (Fields::Damaged(_) | Fields::Missing, None) => return Err(CodecError::NoFields),
        };
        Ok(Decoded { content, notices })
    }
}

/// A canonical page split at its front matter (the rules of the page
/// parser: an opening line `---`, a closing line `---`, `\r\n` allowed).
struct FrontMatter<'a> {
    bom: &'a str,
    /// The opening line's line ending.
    eol: &'a str,
    /// The lines between the delimiters, with their line endings.
    yaml: &'a str,
    /// What follows `---` on the closing line, its line ending included
    /// (empty at the end of the file).
    close_eol: &'a str,
    /// Byte length of everything before the body.
    head_len: usize,
    body: &'a str,
}

fn split_front_matter(page: &str) -> Option<FrontMatter<'_>> {
    let (bom, rest) = match page.strip_prefix('\u{feff}') {
        Some(rest) => ("\u{feff}", rest),
        None => ("", page),
    };
    let open_end = rest.find('\n')?;
    let open = &rest[..open_end];
    if open.trim_end_matches('\r') != "---" {
        return None;
    }
    let eol = if open.ends_with('\r') { "\r\n" } else { "\n" };
    let yaml_start = open_end + 1;
    let mut pos = yaml_start;
    loop {
        let line_end = rest[pos..].find('\n').map(|o| pos + o);
        let line = &rest[pos..line_end.unwrap_or(rest.len())];
        if line.trim_end_matches('\r') == "---" {
            let close_eol = match line_end {
                Some(e) => &rest[pos + 3..=e],
                None => &rest[pos + 3..],
            };
            let body_start = line_end.map_or(rest.len(), |e| e + 1);
            return Some(FrontMatter {
                bom,
                eol,
                yaml: &rest[yaml_start..pos],
                close_eol,
                head_len: bom.len() + body_start,
                body: &rest[body_start..],
            });
        }
        pos = line_end? + 1;
    }
}

/// The fence length for `yaml`: three backticks, or one more than the
/// longest line made of backticks only.
fn fence_len(yaml: &str) -> usize {
    yaml.lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && l.bytes().all(|b| b == b'`'))
        .map(|l| l.len() + 1)
        .max()
        .unwrap_or(0)
        .max(3)
}

/// A field block found at the top of a remote file.
struct FieldBlock<'a> {
    eol: &'a str,
    yaml: &'a str,
    close_eol: &'a str,
    body: &'a str,
}

enum Fields<'a> {
    Found(FieldBlock<'a>),
    /// An opening fence without a closing one: the text after the opening
    /// line.
    Damaged(&'a str),
    Missing,
}

/// The `yaml` block at the top of `text`. Blank and `&nbsp;` lines before it
/// are skipped (the editor inserts them).
fn find_field_block(text: &str) -> Fields<'_> {
    let mut pos = 0;
    // The opening line.
    let (open_len, eol, after_open) = loop {
        let Some(line_end) = text[pos..].find('\n').map(|o| pos + o) else {
            return Fields::Missing;
        };
        let line = text[pos..line_end].trim_end();
        if line.is_empty() || line == "&nbsp;" {
            pos = line_end + 1;
            continue;
        }
        let ticks = line.bytes().take_while(|b| *b == b'`').count();
        if ticks < 3 || !line[ticks..].trim().eq_ignore_ascii_case("yaml") {
            return Fields::Missing;
        }
        let eol = if text[..line_end].ends_with('\r') {
            "\r\n"
        } else {
            "\n"
        };
        break (ticks, eol, line_end + 1);
    };
    let mut pos = after_open;
    loop {
        let line_end = text[pos..].find('\n').map(|o| pos + o);
        let line = &text[pos..line_end.unwrap_or(text.len())];
        let trimmed = line.trim();
        if trimmed.len() >= open_len && trimmed.bytes().all(|b| b == b'`') {
            let lead = line.len() - line.trim_start().len();
            let close_from = pos + lead + trimmed.len();
            let close_eol = match line_end {
                Some(e) => &text[close_from..=e],
                None => &text[close_from..],
            };
            let mut body = line_end.map_or("", |e| &text[e + 1..]);
            if close_eol.ends_with('\n') {
                body = body.strip_prefix(eol).unwrap_or(body);
            }
            return Fields::Found(FieldBlock {
                eol,
                yaml: &text[after_open..pos],
                close_eol,
                body,
            });
        }
        match line_end {
            Some(e) => pos = e + 1,
            None => return Fields::Damaged(&text[after_open..]),
        }
    }
}

/// The YAML lines without line-ending and trailing-blank differences.
fn normal_yaml(yaml: &str) -> Vec<&str> {
    let mut lines: Vec<&str> = yaml.lines().map(str::trim_end).collect();
    while lines.last().is_some_and(|l| l.is_empty()) {
        lines.pop();
    }
    lines
}

/// `head` (front matter) followed by `body`, with a line break between them
/// when the head ends without one.
fn join_head(head: &str, eol: &str, body: &str) -> String {
    let mut out = String::with_capacity(head.len() + body.len() + 2);
    out.push_str(head);
    if !body.is_empty() && !head.ends_with('\n') {
        out.push_str(eol);
    }
    out.push_str(body);
    out
}

/// One block of a body: lines without their `\n`.
struct Block<'a> {
    lines: Vec<&'a str>,
    code: bool,
}

impl Block<'_> {
    fn raw(&self) -> String {
        self.lines.join("\n")
    }
}

/// An opening code fence: its character and length.
fn fence_open(line: &str) -> Option<(u8, usize)> {
    let t = line.trim_start();
    if line.len() - t.len() > 3 {
        return None;
    }
    let ch = *t.as_bytes().first()?;
    if ch != b'`' && ch != b'~' {
        return None;
    }
    let n = t.bytes().take_while(|b| *b == ch).count();
    if n < 3 || (ch == b'`' && t[n..].contains('`')) {
        return None;
    }
    Some((ch, n))
}

fn fence_closes(line: &str, (ch, n): (u8, usize)) -> bool {
    let t = line.trim();
    t.len() >= n && t.bytes().all(|b| b == ch)
}

/// Blocks separated by blank lines; a fenced code block is one block,
/// blank lines included. Blank lines themselves are no block.
fn split_blocks(body: &str) -> Vec<Block<'_>> {
    let mut blocks = Vec::new();
    let mut cur: Vec<&str> = Vec::new();
    let mut fence: Option<(u8, usize)> = None;
    for line in body.split('\n') {
        let l = line.trim_end_matches('\r');
        if let Some(f) = fence {
            cur.push(line);
            if fence_closes(l, f) {
                blocks.push(Block {
                    lines: std::mem::take(&mut cur),
                    code: true,
                });
                fence = None;
            }
            continue;
        }
        if let Some(f) = fence_open(l) {
            if !cur.is_empty() {
                blocks.push(Block {
                    lines: std::mem::take(&mut cur),
                    code: false,
                });
            }
            fence = Some(f);
            cur.push(line);
            continue;
        }
        if l.trim().is_empty() {
            if !cur.is_empty() {
                let code = indented_code(&cur);
                blocks.push(Block {
                    lines: std::mem::take(&mut cur),
                    code,
                });
            }
            continue;
        }
        cur.push(line);
    }
    if !cur.is_empty() {
        let code = fence.is_some() || indented_code(&cur);
        blocks.push(Block { lines: cur, code });
    }
    blocks
}

/// A block that starts indented by four spaces or a tab and is not a list
/// item may be an indented code block: it is compared byte for byte, never
/// normalised (when unsure, a block counts as changed).
fn indented_code(lines: &[&str]) -> bool {
    lines.first().is_some_and(|first| {
        (first.starts_with("    ") || first.starts_with('\t'))
            && list_item(first.trim_start()).is_none()
    })
}

/// One line of a text block in the normal form, before list depths are
/// known.
enum Line<'a> {
    Item {
        indent: usize,
        ordered: bool,
        text: &'a str,
    },
    Row(Vec<String>),
    Text(&'a str),
}

/// A list item: whether it is ordered, and its text.
fn list_item(t: &str) -> Option<(bool, &str)> {
    for marker in ["- ", "* ", "+ "] {
        if let Some(rest) = t.strip_prefix(marker) {
            return Some((false, rest.trim_start()));
        }
    }
    let digits = t.bytes().take_while(u8::is_ascii_digit).count();
    if digits > 0 && digits <= 9 {
        let rest = &t[digits..];
        for marker in [". ", ") "] {
            if let Some(rest) = rest.strip_prefix(marker) {
                return Some((true, rest.trim_start()));
            }
        }
    }
    None
}

/// A table separator cell's alignment (`l`, `r`, `c`), or `None` when the
/// cell is not one.
fn separator_cell(cell: &str) -> Option<&'static str> {
    let c = cell.trim();
    let inner = c.trim_start_matches(':').trim_end_matches(':');
    if inner.is_empty() || !inner.bytes().all(|b| b == b'-') {
        return None;
    }
    Some(match (c.starts_with(':'), c.ends_with(':')) {
        (true, true) => "c",
        (false, true) => "r",
        _ => "l",
    })
}

fn table_row(t: &str) -> Vec<String> {
    let inner = t.strip_prefix('|').unwrap_or(t);
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    let cells: Vec<&str> = inner.split('|').collect();
    let aligns: Option<Vec<&str>> = cells.iter().map(|c| separator_cell(c)).collect();
    match aligns {
        Some(a) => a.into_iter().map(str::to_owned).collect(),
        None => cells
            .iter()
            .map(|c| unescape_outside_inline_code(c.trim(), is_ascii_punct))
            .collect(),
    }
}

/// A block in the normal form: one string per line that counts.
fn normal_block(block: &Block<'_>) -> Vec<String> {
    if block.code {
        return block
            .lines
            .iter()
            .map(|l| l.trim_end_matches('\r').to_owned())
            .collect();
    }
    let mut lines = Vec::new();
    for line in &block.lines {
        let l = line.trim_end();
        let t = l.trim_start();
        if t.is_empty() || t == "&nbsp;" {
            continue;
        }
        if let Some((ordered, text)) = list_item(t) {
            lines.push(Line::Item {
                indent: l.len() - t.len(),
                ordered,
                text,
            });
        } else if t.starts_with('|') {
            lines.push(Line::Row(table_row(t)));
        } else {
            lines.push(Line::Text(t));
        }
    }
    let mut indents: Vec<usize> = lines
        .iter()
        .filter_map(|l| match l {
            Line::Item { indent, .. } => Some(*indent),
            _ => None,
        })
        .collect();
    indents.sort_unstable();
    indents.dedup();
    lines
        .into_iter()
        .map(|l| match l {
            Line::Item {
                indent,
                ordered,
                text,
            } => format!(
                "{}{} {}",
                "  ".repeat(indents.binary_search(&indent).unwrap_or(0)),
                if ordered { "1." } else { "-" },
                unescape_outside_inline_code(text, is_ascii_punct)
            ),
            Line::Row(cells) => format!("|{}|", cells.join("|")),
            Line::Text(t) => unescape_outside_inline_code(t, is_ascii_punct),
        })
        .collect()
}

/// Every line of `body` that counts, in the normal form.
fn normal_lines(body: &str) -> Vec<String> {
    split_blocks(body).iter().flat_map(normal_block).collect()
}

/// A changed block as it enters the proposal: `&nbsp;` lines and trailing
/// blanks removed, `[` and `]` unescaped outside inline code. Code blocks are
/// taken as they are.
fn repair(block: &Block<'_>) -> String {
    if block.code {
        return block.raw();
    }
    block
        .lines
        .iter()
        .map(|l| l.trim_end())
        .filter(|l| l.trim() != "&nbsp;")
        .map(|l| unescape_outside_inline_code(l, |c| c == b'[' || c == b']'))
        .collect::<Vec<_>>()
        .join("\n")
}

/// The observed body, merged with the accepted one (see the module
/// documentation).
fn merge_body(observed: &str, accepted: &str) -> String {
    if normal_lines(observed) == normal_lines(accepted) {
        return accepted.to_owned();
    }
    let accepted_blocks = split_blocks(accepted);
    let mut by_form: HashMap<Vec<String>, String> = HashMap::new();
    for b in &accepted_blocks {
        let form = normal_block(b);
        if !form.is_empty() {
            by_form.entry(form).or_insert_with(|| b.raw());
        }
    }
    let mut out: Vec<String> = Vec::new();
    for b in &split_blocks(observed) {
        let form = normal_block(b);
        if form.is_empty() {
            continue;
        }
        out.push(match by_form.get(&form) {
            Some(raw) => raw.clone(),
            None => repair(b),
        });
    }
    let mut body = out.join("\n\n");
    if !body.is_empty() && accepted.ends_with('\n') {
        body.push('\n');
    }
    body
}

fn is_ascii_punct(c: u8) -> bool {
    c.is_ascii_punctuation()
}

/// `s` with each backslash before a byte `unescape` accepts removed, except
/// inside inline code spans.
fn unescape_outside_inline_code(s: &str, unescape: impl Fn(u8) -> bool) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    let mut start = 0;
    while i < b.len() {
        match b[i] {
            b'`' => {
                let n = b[i..].iter().take_while(|c| **c == b'`').count();
                // The closing run: exactly `n` backticks.
                let mut j = i + n;
                let mut close = None;
                while j < b.len() {
                    if b[j] == b'`' {
                        let m = b[j..].iter().take_while(|c| **c == b'`').count();
                        if m == n {
                            close = Some(j + m);
                            break;
                        }
                        j += m;
                    } else {
                        j += 1;
                    }
                }
                i = close.unwrap_or(i + n);
            }
            b'\\' if i + 1 < b.len() && unescape(b[i + 1]) => {
                out.push_str(&s[start..i]);
                start = i + 1;
                i += 2;
            }
            _ => i += 1,
        }
    }
    out.push_str(&s[start..]);
    out
}

/// `body` with `\[` and `\]` unescaped outside code (fenced and inline);
/// every other byte as it is.
fn unescape_links_outside_code(body: &str) -> String {
    if !body.contains("\\[") && !body.contains("\\]") {
        return body.to_owned();
    }
    let mut out = String::with_capacity(body.len());
    let mut fence: Option<(u8, usize)> = None;
    for (i, line) in body.split('\n').enumerate() {
        if i > 0 {
            out.push('\n');
        }
        let l = line.trim_end_matches('\r');
        if let Some(f) = fence {
            if fence_closes(l, f) {
                fence = None;
            }
            out.push_str(line);
            continue;
        }
        if let Some(f) = fence_open(l) {
            fence = Some(f);
            out.push_str(line);
            continue;
        }
        out.push_str(&unescape_outside_inline_code(line, |c| {
            c == b'[' || c == b']'
        }));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn enc(page: &str) -> String {
        String::from_utf8(FencedFieldsCodec.encode(page).unwrap()).unwrap()
    }

    fn dec(remote: &str, accepted: Option<&str>) -> Decoded {
        FencedFieldsCodec
            .decode(remote.as_bytes(), accepted)
            .unwrap()
    }

    #[test]
    fn encode_puts_the_fields_in_a_fenced_block() {
        assert_eq!(
            enc("---\nid: a\nskill: s\n---\n# A\n\ntext\n"),
            "```yaml\nid: a\nskill: s\n```\n\n# A\n\ntext\n"
        );
    }

    #[test]
    fn round_trips_are_exact() {
        let pages = [
            "---\nid: a\n---\n# A\n",
            "---\nid: a\n---\n\n# A starts after a blank\n",
            "---\nid: a\n---\n",
            "---\nid: a\n---",
            "---\r\nid: a\r\n---\r\nbody\r\n",
            "\u{feff}---\nid: a\n---\nbody",
            "---\n---\nno fields\n",
            "---\nnote: |\n  ```\n  code in a field\n  ```\nx: \"```\"\n---\nbody\n",
            "---\nweird: |\n  ````\n---\n```yaml\nnot: fields\n```\n",
        ];
        for p in pages {
            let e = enc(p);
            assert_eq!(dec(&e, Some(p)).content, p, "with accepted: {p:?}");
            assert_eq!(dec(&e, None).content, p, "without accepted: {p:?}");
            assert!(dec(&e, Some(p)).notices.is_empty(), "{p:?}");
        }
    }

    #[test]
    fn a_line_of_backticks_in_the_fields_lengthens_the_fence() {
        let page = "---\nnote: |\n  ````\n---\nbody\n";
        let e = enc(page);
        assert!(e.starts_with("`````yaml\n"), "{e}");
        assert_eq!(dec(&e, None).content, page);
    }

    #[test]
    fn a_page_without_front_matter_is_refused() {
        assert_eq!(
            FencedFieldsCodec.encode("# no fields\n"),
            Err(CodecError::NoFields)
        );
        assert_eq!(
            FencedFieldsCodec.encode("---\nunterminated\n"),
            Err(CodecError::NoFields)
        );
    }

    #[test]
    fn a_new_file_needs_a_readable_block() {
        assert_eq!(
            FencedFieldsCodec.decode(b"# just text\n", None),
            Err(CodecError::NoFields)
        );
        assert_eq!(
            FencedFieldsCodec.decode(b"```yaml\nid: a\n", None),
            Err(CodecError::NoFields)
        );
        assert_eq!(
            FencedFieldsCodec.decode(&[0xc3, 0x28], None),
            Err(CodecError::NotUtf8)
        );
    }

    #[test]
    fn changed_missing_or_damaged_fields_keep_the_accepted_ones() {
        let accepted = "---\nid: a\nname: A\n---\n# A\n\nold text\n";
        let changed = dec(
            "```yaml\nid: a\nname: B\n```\n\n# A\n\nold text",
            Some(accepted),
        );
        assert_eq!(changed.content, accepted);
        assert_eq!(changed.notices, [NOTICE_FIELDS_CHANGED]);

        let missing = dec("# A\n\nnew text", Some(accepted));
        assert_eq!(
            missing.content,
            "---\nid: a\nname: A\n---\n# A\n\nnew text\n"
        );
        assert_eq!(missing.notices, [NOTICE_FIELDS_MISSING]);

        let damaged = dec("```yaml\nid: a\n\n# A\n\nold text", Some(accepted));
        assert_eq!(
            damaged.content,
            "---\nid: a\nname: A\n---\nid: a\n\n# A\n\nold text\n"
        );
        assert_eq!(damaged.notices, [NOTICE_FIELDS_DAMAGED]);
    }

    #[test]
    fn trailing_blanks_in_the_field_block_are_no_change() {
        let accepted = "---\nid: a\n---\nx\n";
        let d = dec(
            "```yaml\r\nid: a   \r\n\r\n```\r\n\r\nx\r\n",
            Some(accepted),
        );
        assert!(d.notices.is_empty(), "{:?}", d.notices);
        assert_eq!(d.content, accepted);
    }

    #[test]
    fn normalisation_happens_outside_code_only() {
        let accepted = "---\nid: a\n---\nsee `\\[x\\]` and [[p]]\n\n```\n\\[\\[kept\\]\\]\n```\n";
        // The same page, the link escaped by the editor: equal.
        let d = dec(
            "```yaml\nid: a\n```\n\nsee `\\[x\\]` and \\[\\[p\\]\\]\n\n```\n\\[\\[kept\\]\\]\n```",
            Some(accepted),
        );
        assert_eq!(d.content, accepted);
        // Escaping inside the code block is a change.
        let d = dec(
            "```yaml\nid: a\n```\n\nsee `\\[x\\]` and [[p]]\n\n```\n[[kept]]\n```",
            Some(accepted),
        );
        assert_eq!(
            d.content,
            "---\nid: a\n---\nsee `\\[x\\]` and [[p]]\n\n```\n[[kept]]\n```\n"
        );
    }

    #[test]
    fn an_indented_code_block_is_never_normalised() {
        let page = "---\nid: a\n---\n# A\n\nText.\n\n    let x = \\[\\[y\\]\\];\n";
        let remote = enc(page);
        // An edit inside the indented code that the prose normal form would
        // undo is kept: the block counts as changed.
        let edited = remote.replace("\\[\\[y\\]\\]", "[[y]]");
        let d = dec(&edited, Some(page));
        assert!(d.content.contains("    let x = [[y]];"), "{}", d.content);
        assert_ne!(d.content, page);
    }

    #[test]
    fn a_changed_block_is_repaired_and_the_others_keep_their_bytes() {
        let accepted =
            "---\nid: a\n---\n* one\n    - nested\n\n| a | b |\n|---|--:|\n| 1 | 2   |\n\nold\n";
        let d = dec(
            "```yaml\nid: a\n```\n\n&nbsp;\n\n- one  \n  - nested\n\n| a | b |\n| :-- | --: |\n| 1 | 2 |\n\nnew \\[\\[p\\]\\] text  ",
            Some(accepted),
        );
        assert_eq!(
            d.content,
            "---\nid: a\n---\n* one\n    - nested\n\n| a | b |\n|---|--:|\n| 1 | 2   |\n\nnew [[p]] text\n"
        );
        assert!(d.notices.is_empty());
    }

    #[test]
    fn ordered_list_numbers_and_markers_are_formatting() {
        let accepted = "---\nid: a\n---\n1. a\n2. b\n+ c\n";
        let d = dec("```yaml\nid: a\n```\n\n1. a\n1. b\n- c", Some(accepted));
        assert_eq!(d.content, accepted);
    }
}
