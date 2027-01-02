//! Consolidated text, error, log, secret, and profile-name sanitizers for
//! Escurel Desktop & Android.
//!
//! Centralizes ANSI stripping, control-character collapsing, Unicode-safe
//! truncation, bearer/API-key/secret redaction, CLI failure extraction,
//! gateway error de-jargoning, and profile-name normalization so display and
//! log paths share one audited implementation.

use serde_json::Value;

/// Longest CLI failure message shown in the UI, in Unicode scalar values.
pub const CLI_FAILURE_MAX_CHARS: usize = 300;

/// Replace ASCII/Unicode control characters (including `\r`, `\n`, `\t`, `\0`)
/// with spaces and collapse runs of whitespace into single ASCII spaces.
#[must_use]
pub fn collapse_single_line(raw: &str) -> String {
    raw.chars()
        .map(|c| {
            if c == '\r' || c == '\n' || c.is_control() {
                ' '
            } else {
                c
            }
        })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Hard-truncate `text` to at most `max_chars` Unicode scalar values.
#[must_use]
pub fn truncate_chars(text: &str, max_chars: usize) -> String {
    text.chars().take(max_chars).collect()
}

/// Truncate `text` to at most `max_chars` Unicode scalar values, appending `'…'`
/// when truncation occurs and `max_chars > 1`.
#[must_use]
pub fn truncate_chars_ellipsis(text: &str, max_chars: usize) -> String {
    if text.chars().count() <= max_chars {
        text.to_owned()
    } else if max_chars <= 1 {
        text.chars().take(max_chars).collect()
    } else {
        let mut out: String = text.chars().take(max_chars - 1).collect();
        out.push('…');
        out
    }
}

/// Strip ANSI CSI, OSC, and simple 2-byte ESC escape sequences from log/CLI text.
#[must_use]
pub fn strip_ansi_escape_sequences(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == 0x1b && i + 1 < bytes.len() {
            match bytes[i + 1] {
                // CSI: ESC [ ... final byte 0x40..=0x7E
                b'[' => {
                    i += 2;
                    while i < bytes.len() {
                        let b = bytes[i];
                        i += 1;
                        if (0x40..=0x7e).contains(&b) {
                            break;
                        }
                    }
                    continue;
                }
                // OSC: ESC ] ... BEL (0x07) or ST (ESC \)
                b']' => {
                    i += 2;
                    while i < bytes.len() {
                        if bytes[i] == 0x07 {
                            i += 1;
                            break;
                        }
                        if bytes[i] == 0x1b && i + 1 < bytes.len() && bytes[i + 1] == b'\\' {
                            i += 2;
                            break;
                        }
                        i += 1;
                    }
                    continue;
                }
                // Other 2-byte escape sequence.
                0x40..=0x5a | 0x5c..=0x5f => {
                    i += 2;
                    continue;
                }
                _ => {}
            }
        }
        let Some(ch) = input[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Redact exact occurrences of `token` in `text` (no-op if `token` is empty).
#[must_use]
pub fn redact_secret(text: &str, token: &str) -> String {
    if token.is_empty() {
        return text.to_owned();
    }
    text.replace(token, "[REDACTED]")
}

fn is_bearer_token_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b'~' | b'+' | b'/' | b'=')
}

fn is_key_token_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_' || b == b'-'
}

/// Redact `Bearer <token>` values (case-insensitive) while preserving surrounding
/// whitespace, punctuation, and line breaks.
#[must_use]
pub fn redact_bearer_tokens(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < bytes.len() {
        let at_word_start = i == 0 || !bytes[i - 1].is_ascii_alphanumeric();
        if at_word_start && i + 6 <= bytes.len() && bytes[i..i + 6].eq_ignore_ascii_case(b"bearer")
        {
            let mut ws_end = i + 6;
            while ws_end < bytes.len() && (bytes[ws_end] == b' ' || bytes[ws_end] == b'\t') {
                ws_end += 1;
            }
            if ws_end > i + 6 && ws_end < bytes.len() && is_bearer_token_char(bytes[ws_end]) {
                let mut tok_end = ws_end;
                while tok_end < bytes.len() && is_bearer_token_char(bytes[tok_end]) {
                    tok_end += 1;
                }
                out.push_str(&input[i..ws_end]);
                out.push_str("[REDACTED]");
                i = tok_end;
                continue;
            }
        }
        let Some(ch) = input[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn redact_prefixed_api_keys(input: &str) -> String {
    let bytes = input.as_bytes();
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < bytes.len() {
        let prev = if i == 0 { None } else { Some(bytes[i - 1]) };
        let at_alnum_boundary = prev.is_none_or(|b| !b.is_ascii_alphanumeric());
        if at_alnum_boundary && input[i..].starts_with("AIza") {
            let mut end = i + 4;
            while end < bytes.len() && is_key_token_char(bytes[end]) {
                end += 1;
            }
            if end - (i + 4) >= 10 {
                out.push_str("[REDACTED]");
                i = end;
                continue;
            }
        }
        let at_sk_boundary = prev.is_none_or(|b| !b.is_ascii_alphanumeric() && b != b'-');
        if at_sk_boundary && input[i..].starts_with("sk-") {
            let mut end = i + 3;
            while end < bytes.len() && is_key_token_char(bytes[end]) {
                end += 1;
            }
            if end - (i + 3) >= 8 {
                out.push_str("[REDACTED]");
                i = end;
                continue;
            }
        }
        let Some(ch) = input[i..].chars().next() else {
            break;
        };
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// Redact exact known secrets plus common bearer tokens and provider API key shapes.
#[must_use]
pub fn redact_log_secrets(text: &str, extra_secrets: &[String]) -> String {
    let mut cleaned = text.to_owned();
    for secret in extra_secrets {
        let trimmed = secret.trim();
        if !trimmed.is_empty() {
            cleaned = cleaned.replace(trimmed, "[REDACTED]");
        }
    }
    let cleaned = redact_bearer_tokens(&cleaned);
    redact_prefixed_api_keys(&cleaned)
}

/// Sanitize a single-line summary string (e.g. WebSocket run error summaries):
/// strip ANSI escapes, collapse controls/whitespace, redact explicit secrets +
/// bearer tokens + API keys, and hard-cap to `max_chars`.
#[must_use]
pub fn sanitize_summary_text(
    raw: &str,
    max_chars: usize,
    secret_to_redact: Option<&str>,
) -> String {
    let stripped = strip_ansi_escape_sequences(raw);
    let cleaned = collapse_single_line(&stripped);
    let extra: Vec<String> = secret_to_redact
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .into_iter()
        .collect();
    let redacted = redact_log_secrets(&cleaned, &extra);
    truncate_chars(&redacted, max_chars)
}

/// Sanitize a user-facing gateway/reachability error reason: strip ANSI escapes,
/// collapse controls & whitespace, redact secrets, replace internal `"relay"`
/// wording with user-facing `"connection"` phrasing, and cap with `'…'`.
#[must_use]
pub fn sanitize_error_reason(raw: &str, max_chars: usize) -> String {
    let stripped = strip_ansi_escape_sequences(raw);
    let cleaned = collapse_single_line(&stripped);
    let redacted = redact_log_secrets(&cleaned, &[]);
    let de_jargoned = redacted
        .replace("outbound relay", "phone connection")
        .replace("Outbound relay", "Phone connection")
        .replace("relay", "connection")
        .replace("Relay", "Connection");
    truncate_chars_ellipsis(&de_jargoned, max_chars)
}

fn json_error_text(value: &Value) -> Option<String> {
    let err = value.get("error")?;
    err.as_str()
        .or_else(|| err.get("message").and_then(Value::as_str))
        .map(str::to_owned)
}

fn decode_cli_error(text: &str) -> Option<String> {
    let parse = |s: &str| {
        serde_json::from_str::<Value>(s)
            .ok()
            .and_then(|v| json_error_text(&v))
    };
    parse(text)
        .or_else(|| text.find("\n{").and_then(|i| parse(&text[i + 1..])))
        .or_else(|| text.lines().rev().find_map(parse))
}

/// The message of a JSON log line, or the line itself.
fn log_line_text(line: &str) -> String {
    serde_json::from_str::<Value>(line)
        .ok()
        .and_then(|v| {
            ["/msg", "/message", "/fields/message", "/error"]
                .iter()
                .find_map(|p| v.pointer(p).and_then(Value::as_str).map(str::to_owned))
        })
        .unwrap_or_else(|| line.to_owned())
}

/// Turn raw CLI failure output into one short line that is safe to display.
///
/// Decodes the CLI's JSON `error` field, removes ANSI escapes, keeps the first
/// line plus the last reported cause, redacts secrets, and caps the length.
#[must_use]
pub fn sanitize_cli_failure(raw: &str) -> String {
    let plain = strip_ansi_escape_sequences(raw);
    let decoded = decode_cli_error(plain.trim()).unwrap_or(plain);
    let text = strip_ansi_escape_sequences(&decoded);
    let lines: Vec<&str> = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    let Some((headline, rest)) = lines.split_first() else {
        return "escurel failed without an error message".to_owned();
    };
    let cause = rest.iter().enumerate().rev().find_map(|(i, line)| {
        let lower = line.to_ascii_lowercase();
        if lower == "caused by:" {
            rest.get(i + 1).copied()
        } else if lower.starts_with("error:") || lower.starts_with("caused by:") {
            Some(*line)
        } else {
            None
        }
    });
    let message = match cause {
        // `escurel up` ends its headline with a colon and appends the log tail.
        None if headline.ends_with(':') && !rest.is_empty() => {
            format!("{headline} {}", log_line_text(rest[rest.len() - 1]))
        }
        Some(c) if c != *headline => format!("{headline} — {c}"),
        _ => (*headline).to_owned(),
    };
    let message = redact_log_secrets(&message, &[]);
    truncate_chars_ellipsis(&message, CLI_FAILURE_MAX_CHARS)
}

/// Sanitize a human label into a valid gateway profile name (`[a-z0-9_-]+`, max 48 chars).
#[must_use]
pub fn sanitize_profile_name(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    let mut last_dash = false;
    for ch in raw.trim().chars() {
        if ch.is_ascii_alphanumeric() || ch == '_' || ch == '-' {
            out.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !out.is_empty() {
            out.push('-');
            last_dash = true;
        }
    }
    let trimmed = out.trim_matches('-');
    if trimmed.is_empty() {
        "mobile".to_owned()
    } else {
        trimmed.chars().take(48).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collapse_single_line_and_truncation_handle_controls_and_unicode() {
        assert_eq!(
            collapse_single_line("  Run\r\nfailed:\t  claude\u{0007}login\0  "),
            "Run failed: claude login"
        );
        assert_eq!(truncate_chars("abcdefghij", 5), "abcde");
        assert_eq!(truncate_chars_ellipsis("abcde", 5), "abcde");
        assert_eq!(truncate_chars_ellipsis("abcdef", 5), "abcd…");
        assert_eq!(truncate_chars_ellipsis("éééééé", 4), "ééé…");
        assert_eq!(truncate_chars_ellipsis("abcdef", 1), "a");
        assert_eq!(truncate_chars_ellipsis("abcdef", 0), "");
    }

    #[test]
    fn strip_ansi_removes_csi_osc_and_two_byte_sequences() {
        let input = "\x1b[31merr\x1b[0m \x1b]0;title\x07\x1b]8;;https://x\x1b\\link\x1bM";
        assert_eq!(strip_ansi_escape_sequences(input), "err link");
    }

    #[test]
    fn redact_log_secrets_scrubs_bearer_api_keys_and_explicit_tokens() {
        let raw = "Authorization: Bearer eyJabc.def-123, key=sk-secretkey9999 and AIzaSyD1234567890 plus custom-tok";
        let out = redact_log_secrets(raw, &["custom-tok".to_owned()]);
        assert_eq!(
            out,
            "Authorization: Bearer [REDACTED], key=[REDACTED] and [REDACTED] plus [REDACTED]"
        );
        assert!(!out.contains("eyJabc"));
        assert!(!out.contains("sk-secretkey"));
        assert!(!out.contains("AIzaSyD"));
        assert!(!out.contains("custom-tok"));
    }

    #[test]
    fn sanitize_summary_text_strips_controls_ansi_redacts_and_caps() {
        let out = sanitize_summary_text(
            "  \x1b[31mFailed\x1b[0m:\r\nBearer tok_999 using my-secret\u{0007}  ",
            36,
            Some("my-secret"),
        );
        assert_eq!(out, "Failed: Bearer [REDACTED] using [RED");
        assert_eq!(out.chars().count(), 36);
    }

    #[test]
    fn sanitize_error_reason_dejargons_redacts_and_ellipsizes() {
        assert_eq!(
            sanitize_error_reason("Outbound relay failed: Bearer secret_jwt\r\nfor relay", 120),
            "Phone connection failed: Bearer [REDACTED] for connection"
        );
        let short = sanitize_error_reason("outbound relay timed out waiting for peer", 20);
        assert_eq!(short.chars().count(), 20);
        assert!(short.ends_with('…'));
        assert!(!short.to_lowercase().contains("relay"));
    }

    #[test]
    fn sanitize_profile_name_normalizes_and_caps() {
        assert_eq!(
            sanitize_profile_name("  Joachim's MacBook! "),
            "joachim-s-macbook"
        );
        assert_eq!(sanitize_profile_name("   !!!   "), "mobile");
        assert_eq!(sanitize_profile_name(&"a".repeat(80)).len(), 48);
    }
}
