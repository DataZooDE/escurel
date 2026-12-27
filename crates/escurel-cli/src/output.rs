//! Output rendering: JSON (the default, script/LLM contract) and a
//! generic human-readable table mode.
//!
//! The table renderer is deliberately *generic* — it walks whatever
//! JSON a command produced rather than carrying per-command layout, so
//! adding a command never means touching this file. An object's array-
//! of-objects fields render as tables (column union, first-seen order);
//! scalar fields render as `key: value` lines.

use serde_json::Value;

#[derive(clap::ValueEnum, Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Format {
    /// Pretty-printed JSON (default). The stable, parseable contract.
    #[default]
    Json,
    /// Human-readable tables + key/value lines.
    Table,
}

pub fn emit(v: &Value, fmt: Format) -> anyhow::Result<()> {
    match fmt {
        Format::Json => println!("{}", serde_json::to_string_pretty(v)?),
        Format::Table => print!("{}", render(v)),
    }
    Ok(())
}

/// Remove terminal escape sequences (CSI, OSC and the other string controls,
/// two-byte escapes, lone ESC) so captured child output is safe to embed in a
/// JSON field or an error message. All other text is kept.
pub fn strip_ansi(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(pos) = rest.find(['\u{1b}', '\u{9b}']) {
        out.push_str(&rest[..pos]);
        let mut tail = rest[pos..].chars();
        let intro = tail.next();
        rest = tail.as_str();
        if intro == Some('\u{9b}') {
            rest = skip_csi(rest);
            continue;
        }
        match tail.next() {
            Some('[') => rest = skip_csi(tail.as_str()),
            // OSC, DCS, SOS, PM, APC: a string up to BEL or ESC `\`. When it is
            // not terminated, drop only the introducer rather than all the text.
            Some(']' | 'P' | 'X' | '^' | '_') => {
                let body = tail.as_str();
                let end = [
                    body.find('\u{7}').map(|i| i + 1),
                    body.find("\u{1b}\\").map(|i| i + 2),
                ];
                rest = &body[end.into_iter().flatten().min().unwrap_or(0)..];
            }
            // Intermediates + final byte (e.g. `ESC ( B`), or a plain two-byte escape.
            Some(' '..='~') => {
                let seq = rest.trim_start_matches(|c| matches!(c, ' '..='/'));
                rest = seq.strip_prefix(|c| matches!(c, '0'..='~')).unwrap_or(seq);
            }
            _ => {}
        }
    }
    out.push_str(rest);
    out
}

/// Skip CSI parameters, intermediates and the final byte.
fn skip_csi(s: &str) -> &str {
    let s = s.trim_start_matches(|c| matches!(c, '0'..='?'));
    let s = s.trim_start_matches(|c| matches!(c, ' '..='/'));
    s.strip_prefix(|c| matches!(c, '@'..='~')).unwrap_or(s)
}

/// An error with its whole cause chain on one line, free of terminal escapes.
/// Like `{e:#}`, but a cause its parent already spells out is not repeated.
pub fn error_text(err: &anyhow::Error) -> String {
    let mut text = String::new();
    for cause in err.chain() {
        let cause = cause.to_string();
        let cause = cause.trim();
        if cause.is_empty() || text.contains(cause) {
            continue;
        }
        if !text.is_empty() {
            text.push_str(": ");
        }
        text.push_str(cause);
    }
    strip_ansi(&text)
}

fn render(v: &Value) -> String {
    let mut out = String::new();
    match v {
        Value::Object(map) => {
            for (k, val) in map {
                let k = escape_controls(k);
                match val {
                    Value::Array(items)
                        if !items.is_empty() && items.iter().all(Value::is_object) =>
                    {
                        out.push_str(&format!("{k}:\n"));
                        out.push_str(&table(items));
                    }
                    Value::Array(items) => {
                        let joined = items.iter().map(scalar).collect::<Vec<_>>().join(", ");
                        out.push_str(&format!("{k}: {joined}\n"));
                    }
                    Value::Object(_) => {
                        out.push_str(&format!("{k}:\n"));
                        for line in render(val).lines() {
                            out.push_str(&format!("  {line}\n"));
                        }
                    }
                    _ => out.push_str(&format!("{k}: {}\n", scalar(val))),
                }
            }
        }
        Value::Array(items) if !items.is_empty() && items.iter().all(Value::is_object) => {
            out.push_str(&table(items));
        }
        Value::Array(items) if items.is_empty() => {
            out.push_str("(none)\n");
        }
        _ => out.push_str(&format!("{}\n", scalar(v))),
    }
    out
}

/// Render an array of objects as a padded table.
fn table(rows: &[Value]) -> String {
    let mut cols: Vec<String> = Vec::new();
    for r in rows {
        if let Value::Object(m) = r {
            for k in m.keys() {
                if !cols.contains(k) {
                    cols.push(k.clone());
                }
            }
        }
    }
    let cells: Vec<Vec<String>> = rows
        .iter()
        .map(|r| {
            cols.iter()
                .map(|c| r.get(c).map(scalar).unwrap_or_default())
                .collect()
        })
        .collect();
    let cols: Vec<String> = cols.iter().map(|c| escape_controls(c)).collect();
    let mut widths: Vec<usize> = cols.iter().map(String::len).collect();
    for row in &cells {
        for (i, c) in row.iter().enumerate() {
            widths[i] = widths[i].max(c.len());
        }
    }
    let pad = |row: &[String]| -> String {
        row.iter()
            .enumerate()
            .map(|(i, c)| format!("{c:width$}", width = widths[i]))
            .collect::<Vec<_>>()
            .join("  ")
            .trim_end()
            .to_owned()
    };
    let mut s = String::new();
    s.push_str(&format!("  {}\n", pad(&cols)));
    let sep: Vec<String> = widths.iter().map(|w| "-".repeat(*w)).collect();
    s.push_str(&format!("  {}\n", pad(&sep)));
    for row in &cells {
        s.push_str(&format!("  {}\n", pad(row)));
    }
    s
}

/// One JSON value as a single-line cell. Stored content is untrusted, so control
/// characters are shown escaped and never reach the operator's terminal.
fn scalar(v: &Value) -> String {
    match v {
        Value::Null => String::new(),
        Value::String(s) => escape_controls(s),
        Value::Bool(b) => b.to_string(),
        Value::Number(n) => n.to_string(),
        other => escape_controls(&other.to_string()),
    }
}

fn escape_controls(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        if c.is_control() {
            out.extend(c.escape_default());
        } else {
            out.push(c);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{error_text, render, strip_ansi};

    #[test]
    fn strip_ansi_removes_escapes_and_keeps_text() {
        for (raw, want) in [
            ("plain Übersicht\n\ttab", "plain Übersicht\n\ttab"),
            ("\u{1b}[1;31mERROR\u{1b}[0m x", "ERROR x"),
            ("\u{1b}[?25l\u{1b}[38;2;1;2;3mhi\u{9b}0m", "hi"),
            ("\u{1b}]0;title\u{7}a\u{1b}]8;;http://x\u{1b}\\b", "ab"),
            ("\u{1b}(Ba\u{1b}=b\u{1b}Mc", "abc"),
            ("lone \u{1b}\u{1b}[0mend\u{1b}", "lone end"),
            ("cut \u{1b}[31", "cut "),
            ("open \u{1b}]0;keep this", "open 0;keep this"),
            ("\u{1b}ünicode", "ünicode"),
        ] {
            assert_eq!(strip_ansi(raw), want, "{raw:?}");
        }
    }

    #[test]
    fn error_text_joins_causes_once() {
        let err = anyhow::anyhow!("disk \u{1b}[31mfull\u{1b}[0m")
            .context("write x: disk \u{1b}[31mfull\u{1b}[0m")
            .context("save config");
        assert_eq!(error_text(&err), "save config: write x: disk full");
    }

    #[test]
    fn table_cells_escape_control_characters() {
        let val = json!({
            "title": "a\u{1b}]0;pwned\u{7}b",
            "rows": [{ "body": "one\ntwo\tthree\u{9b}2J" }],
        });
        let rendered = render(&val);
        assert!(!rendered.chars().any(|c| c.is_control() && c != '\n'));
        assert!(
            rendered.contains("one\\ntwo\\tthree\\u{9b}2J"),
            "{rendered}"
        );
        assert_eq!(rendered.lines().count(), 5, "{rendered}");
    }

    #[test]
    fn render_formats_top_level_object_array_as_table() {
        let val = json!([
            { "name": "echo", "path": "/usr/local/bin/escurel-echo-harness" },
            { "name": "pi", "path": "/usr/bin/pi" },
        ]);
        let rendered = render(&val);
        assert!(
            rendered.contains("name") && rendered.contains("path") && rendered.contains("----"),
            "expected formatted table headers and separator, got:\n{rendered}"
        );
        assert!(
            !rendered.trim_start().starts_with('['),
            "top-level object array must not dump raw JSON in table mode:\n{rendered}"
        );
        assert!(rendered.contains("echo") && rendered.contains("/usr/bin/pi"));
    }

    #[test]
    fn render_formats_empty_top_level_array_cleanly() {
        let rendered = render(&json!([]));
        assert_eq!(rendered.trim(), "(none)");
    }
}
