use std::fmt::Write as _;

use crate::crypto::sha256_hex;
use crate::errors::{ErrorCode, LinkError, Result};
use crate::strict_json::{json_value_within_depth, JsonValue, MAX_JSON_NESTING_DEPTH};

/// Canonicalizes a `JsonValue` according to RFC 8785 (JSON Canonicalization Scheme / JCS):
/// - Object keys sorted by UTF-16 code unit order (BMP + surrogate pairs)
/// - Minimal string escaping per RFC 8785 §3.2.2.2
/// - ECMAScript shortest round-trip IEEE 754 binary64 number formatting (-0 normalized to 0;
///   inexact integers like `2^53 + 1` rejected)
/// - Rejects NaN/Infinity and nesting depth > 64
pub fn canonicalize_json(value: &JsonValue) -> Result<String> {
    if !json_value_within_depth(value, MAX_JSON_NESTING_DEPTH) {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "JCS: maximum nesting depth exceeded",
        ));
    }
    let mut out = String::new();
    write_jcs(value, &mut out, 0)?;
    Ok(out)
}

/// Lower-case hex SHA-256 digest of `canonicalize_json(value)`.
pub fn jcs_sha256_hex(value: &JsonValue) -> Result<String> {
    let canon = canonicalize_json(value)?;
    Ok(sha256_hex(canon.as_bytes()))
}

fn write_jcs(v: &JsonValue, out: &mut String, depth: usize) -> Result<()> {
    if depth > MAX_JSON_NESTING_DEPTH {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "JCS: maximum nesting depth exceeded",
        ));
    }
    match v {
        JsonValue::Null => out.push_str("null"),
        JsonValue::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        JsonValue::Uint(u) => {
            let d = *u as f64;
            if !(0.0..18_446_744_073_709_551_616.0).contains(&d) || (d as u64) != *u {
                return Err(LinkError::new(
                    ErrorCode::InvalidArgument,
                    "JCS: integer is not exact in IEEE 754 binary64",
                ));
            }
            write_jcs_double(d, out)?;
        }
        JsonValue::Int(i) => {
            let d = *i as f64;
            if !(-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&d)
                || (d as i64) != *i
            {
                return Err(LinkError::new(
                    ErrorCode::InvalidArgument,
                    "JCS: integer is not exact in IEEE 754 binary64",
                ));
            }
            write_jcs_double(d, out)?;
        }
        JsonValue::Float(f) => write_jcs_double(*f, out)?,
        JsonValue::String(s) => write_jcs_string(s, out),
        JsonValue::Array(items) => {
            out.push('[');
            for (idx, el) in items.iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_jcs(el, out, depth + 1)?;
            }
            out.push(']');
        }
        JsonValue::Object(map) => {
            let mut entries: Vec<(Vec<u16>, &str, &JsonValue)> = map
                .iter()
                .map(|(k, v)| (k.encode_utf16().collect::<Vec<u16>>(), k.as_str(), v))
                .collect();
            entries.sort_by(|a, b| a.0.cmp(&b.0));
            out.push('{');
            for (idx, (_, k, val)) in entries.into_iter().enumerate() {
                if idx > 0 {
                    out.push(',');
                }
                write_jcs_string(k, out);
                out.push(':');
                write_jcs(val, out, depth + 1)?;
            }
            out.push('}');
        }
    }
    Ok(())
}

fn write_jcs_string(s: &str, out: &mut String) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{0008}' => out.push_str("\\b"),
            '\u{000C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Formats an IEEE 754 `f64` per ECMAScript `Number.prototype.toString(10)` (RFC 8785 §3.2.2.3)
/// using `ryu` for shortest round-trip decimal digits.
fn write_jcs_double(d: f64, out: &mut String) -> Result<()> {
    if !d.is_finite() {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "JCS: non-finite number (NaN/Infinity) is forbidden",
        ));
    }
    if d == 0.0 {
        out.push('0'); // normalizes -0.0 to "0"
        return Ok(());
    }
    let mut buf = ryu::Buffer::new();
    let raw = buf.format_finite(d);
    let (neg, unsigned) = match raw.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, raw),
    };
    let (mant, exp) = match unsigned.find(['e', 'E']) {
        Some(pos) => {
            let e: i32 = unsigned[pos + 1..].parse().map_err(|_| {
                LinkError::new(ErrorCode::InternalError, "JCS: exponent parse error")
            })?;
            (&unsigned[..pos], e)
        }
        None => (unsigned, 0),
    };
    let mut digits = String::with_capacity(mant.len());
    let mut dot: Option<i32> = None;
    for ch in mant.chars() {
        if ch == '.' {
            dot = Some(digits.len() as i32);
        } else {
            digits.push(ch);
        }
    }
    // Strip leading zeros (e.g. "0.00012" -> "12", adjusting exponent).
    let mut leading_zeros = 0i32;
    let first_nonzero = digits.find(|c| c != '0').unwrap_or(digits.len());
    if first_nonzero > 0 {
        leading_zeros = first_nonzero as i32;
        digits = digits[first_nonzero..].to_owned();
    }
    while digits.len() > 1 && digits.ends_with('0') {
        digits.pop();
    }
    let k = digits.len() as i32;
    let n = dot.unwrap_or(k + leading_zeros) - leading_zeros + exp;

    if neg {
        out.push('-');
    }
    if k <= n && n <= 21 {
        out.push_str(&digits);
        for _ in 0..(n - k) {
            out.push('0');
        }
    } else if 0 < n && n <= 21 {
        let split = n as usize;
        out.push_str(&digits[..split]);
        out.push('.');
        out.push_str(&digits[split..]);
    } else if -6 < n && n <= 0 {
        out.push_str("0.");
        for _ in 0..(-n) {
            out.push('0');
        }
        out.push_str(&digits);
    } else {
        let mut chars = digits.chars();
        if let Some(first) = chars.next() {
            out.push(first);
        }
        if k > 1 {
            out.push('.');
            out.push_str(chars.as_str());
        }
        out.push('e');
        let ex = n - 1;
        if ex >= 0 {
            out.push('+');
            let _ = write!(out, "{ex}");
        } else {
            let _ = write!(out, "{ex}");
        }
    }
    Ok(())
}
