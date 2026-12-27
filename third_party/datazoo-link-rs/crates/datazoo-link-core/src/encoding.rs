use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use base64::Engine as _;
use subtle::ConstantTimeEq;

use crate::errors::{ErrorCode, LinkError, Result};

/// Constant-time byte slice equality.
pub fn ct_equals(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.ct_eq(b).into()
}

/// Constant-time string equality.
pub fn ct_equals_str(a: &str, b: &str) -> bool {
    ct_equals(a.as_bytes(), b.as_bytes())
}

pub fn b64url_encode(input: &[u8]) -> String {
    URL_SAFE_NO_PAD.encode(input)
}

/// Strict canonical RFC 4648 base64url decoder:
/// - Rejects `=` padding
/// - Rejects length `mod 4 == 1`
/// - Rejects non-alphabet bytes
/// - Rejects non-zero trailing unused bits
pub fn b64url_decode(input: &str) -> Result<Vec<u8>> {
    if input.is_empty() {
        return Ok(Vec::new());
    }
    if input.contains('=') {
        return Err(LinkError::new(
            ErrorCode::MalformedInput,
            "base64url: padding not allowed",
        ));
    }
    if input.len() % 4 == 1 {
        return Err(LinkError::new(
            ErrorCode::MalformedInput,
            "base64url: truncated input",
        ));
    }
    URL_SAFE_NO_PAD.decode(input.as_bytes()).map_err(|_| {
        LinkError::new(
            ErrorCode::MalformedInput,
            "base64url: invalid character or non-canonical trailing bits",
        )
    })
}

pub fn b64std_encode(input: &[u8]) -> String {
    STANDARD.encode(input)
}

/// Strict canonical RFC 4648 standard base64 decoder (requires multiple of 4, canonical padding,
/// and zero unused trailing bits).
pub fn b64std_decode(input: &str) -> Result<Vec<u8>> {
    if input.is_empty() {
        return Ok(Vec::new());
    }
    if !input.len().is_multiple_of(4) {
        return Err(LinkError::new(
            ErrorCode::MalformedInput,
            "base64: length must be a multiple of 4",
        ));
    }
    let trimmed = input.trim_end_matches('=');
    let pads = input.len() - trimmed.len();
    if pads > 2 || trimmed.is_empty() || trimmed.contains('=') {
        return Err(LinkError::new(
            ErrorCode::MalformedInput,
            "base64: invalid padding",
        ));
    }
    STANDARD.decode(input.as_bytes()).map_err(|_| {
        LinkError::new(
            ErrorCode::MalformedInput,
            "base64: invalid character or non-canonical trailing bits",
        )
    })
}

pub fn hex_encode(input: &[u8]) -> String {
    hex::encode(input)
}

pub fn hex_decode(input: &str) -> Result<Vec<u8>> {
    hex::decode(input)
        .map_err(|_| LinkError::new(ErrorCode::MalformedInput, "hex: invalid hex string"))
}

pub fn url_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            use std::fmt::Write as _;
            let _ = write!(&mut out, "%{b:02X}");
        }
    }
    out
}

pub fn url_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (hex_nibble(bytes[i + 1]), hex_nibble(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(if bytes[i] == b'+' { b' ' } else { bytes[i] });
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

pub fn query_get(query: &str, name: &str) -> Option<String> {
    for kv in query.split('&') {
        if kv.is_empty() {
            continue;
        }
        let (k, v) = match kv.find('=') {
            Some(eq) => (&kv[..eq], Some(&kv[eq + 1..])),
            None => (kv, None),
        };
        if k == name {
            return Some(v.map(url_decode).unwrap_or_default());
        }
    }
    None
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedUrl {
    pub scheme: String,
    pub host: String,
    pub port: String,
    pub target: String,
}

impl ParsedUrl {
    pub fn is_tls(&self) -> bool {
        self.scheme == "https" || self.scheme == "wss"
    }

    pub fn host_unbracketed(&self) -> &str {
        self.host
            .strip_prefix('[')
            .and_then(|s| s.strip_suffix(']'))
            .unwrap_or(&self.host)
    }

    pub fn port_u16(&self) -> Result<u16> {
        self.port
            .parse::<u16>()
            .map_err(|_| LinkError::new(ErrorCode::MalformedInput, "bad url: invalid port"))
    }
}

/// Strict authority parser matching C++ `parse_url()`:
/// rejects fragments, userinfo, backslashes, control chars, invalid ports.
pub fn parse_url(url: &str) -> Result<ParsedUrl> {
    if url.contains('#') {
        return Err(LinkError::new(
            ErrorCode::MalformedInput,
            "bad url: fragments are not allowed",
        ));
    }
    let Some(p) = url.find("://") else {
        return Err(LinkError::new(
            ErrorCode::MalformedInput,
            "bad url: missing scheme",
        ));
    };
    let scheme = url[..p].to_ascii_lowercase();
    let rest = &url[p + 3..];
    let slash = rest.find(['/', '?']);
    let hostport = slash.map_or(rest, |i| &rest[..i]);
    if !hostport.bytes().all(|c| {
        c.is_ascii_alphanumeric() || matches!(c, b'.' | b'-' | b':' | b'[' | b']' | b'_')
    }) {
        return Err(LinkError::new(
            ErrorCode::MalformedInput,
            "bad url: invalid authority",
        ));
    }
    if url.bytes().any(|c| c <= 0x20 || c == 0x7F || c == b'\\') {
        return Err(LinkError::new(
            ErrorCode::MalformedInput,
            "bad url: invalid character",
        ));
    }
    let mut target = slash.map_or_else(|| "/".to_owned(), |i| rest[i..].to_owned());
    if target.starts_with('?') {
        target.insert(0, '/');
    }

    let (host, port_opt) = if hostport.starts_with('[') {
        let Some(close) = hostport.find(']') else {
            return Err(LinkError::new(
                ErrorCode::MalformedInput,
                "bad url: malformed IPv6 host",
            ));
        };
        let h = hostport[..=close].to_owned();
        let after = &hostport[close + 1..];
        let p = if after.is_empty() {
            None
        } else if let Some(digits) = after.strip_prefix(':') {
            if digits.is_empty() {
                return Err(LinkError::new(
                    ErrorCode::MalformedInput,
                    "bad url: empty port",
                ));
            }
            Some(digits.to_owned())
        } else {
            return Err(LinkError::new(
                ErrorCode::MalformedInput,
                "bad url: malformed host",
            ));
        };
        (h, p)
    } else {
        if hostport.contains(['[', ']']) {
            return Err(LinkError::new(
                ErrorCode::MalformedInput,
                "bad url: invalid brackets in host",
            ));
        }
        match hostport.find(':') {
            Some(colon) => {
                let digits = &hostport[colon + 1..];
                if digits.is_empty() {
                    return Err(LinkError::new(
                        ErrorCode::MalformedInput,
                        "bad url: empty port",
                    ));
                }
                (hostport[..colon].to_owned(), Some(digits.to_owned()))
            }
            None => (hostport.to_owned(), None),
        }
    };

    let port = match port_opt {
        Some(p) => {
            if p.len() > 5 || !p.bytes().all(|c| c.is_ascii_digit()) {
                return Err(LinkError::new(
                    ErrorCode::MalformedInput,
                    "bad url: invalid port",
                ));
            }
            let pv: u32 = p
                .parse()
                .map_err(|_| LinkError::new(ErrorCode::MalformedInput, "bad url: invalid port"))?;
            if !(1..=65535).contains(&pv) {
                return Err(LinkError::new(
                    ErrorCode::MalformedInput,
                    "bad url: port out of range",
                ));
            }
            p
        }
        None => {
            if scheme == "https" || scheme == "wss" {
                "443".to_owned()
            } else {
                "80".to_owned()
            }
        }
    };

    if host.is_empty() || host == "[]" {
        return Err(LinkError::new(
            ErrorCode::MalformedInput,
            "bad url: missing host",
        ));
    }

    Ok(ParsedUrl {
        scheme,
        host,
        port,
        target,
    })
}

pub fn is_loopback_host(host: &str) -> bool {
    let low = host.to_ascii_lowercase();
    matches!(low.as_str(), "127.0.0.1" | "localhost" | "::1" | "[::1]")
}
