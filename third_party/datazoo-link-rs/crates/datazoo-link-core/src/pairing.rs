use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::net::{Ipv4Addr, Ipv6Addr};
use zeroize::Zeroize;

use crate::crypto::{hmac_sha256, jwk_thumbprint, sha256, Jwk};
use crate::encoding::{
    b64url_decode, b64url_encode, ct_equals_str, is_loopback_host, parse_url, query_get,
    url_decode, url_encode,
};
use crate::errors::{ErrorCode, LinkError, Result};

pub const MIN_PAIRING_SECRET_BYTES: usize = 16;
pub const PAIRING_LINK_V3_VERSION: u32 = 3;
pub const MAX_PAIRING_LINK_V3_BYTES: usize = 4096;
pub const PAIRING_LINK_V3_CLOCK_SKEW_TOLERANCE_SECS: u64 = 300;
pub const PAIRING_LINK_V3_UPDATE_MESSAGE: &str = "This link needs a newer version of Escurel.";
pub const PAIRING_LINK_V3_COMPANION_REFUSAL_MESSAGE: &str =
    "This link is for pairing a phone. Scan it with the Escurel mobile app.";
pub const PAIRING_LINK_V3_NODE_ON_PHONE_MESSAGE: &str =
    "This link is for Escurel Desktop. Confirm the host below to sign in.";
const MAX_JS_SAFE_INTEGER: u64 = 9_007_199_254_740_991;

/// Supported namespaced purposes in `https://<origin>/pair#v=3&purpose=...`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairingPurpose {
    /// Enroll an Escurel Desktop node with a Cloud Gateway (`k=` required).
    EscurelNode,
    /// Pair a phone/tablet companion directly with an Escurel Desktop (`ok=` required).
    EscurelCompanion,
}

impl PairingPurpose {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::EscurelNode => "escurel.node",
            Self::EscurelCompanion => "escurel.companion",
        }
    }
}

/// Machine-readable error categories shared identically across Rust, TypeScript, and C++.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PairingLinkV3ErrorKind {
    UnsupportedVersion,
    UnsupportedPurpose,
    DuplicateKey,
    UnknownParameter,
    LegacyBearerToken,
    InsecureScheme,
    InvalidAuthority,
    ControlCharacter,
    InvalidPin,
    MissingRequired,
    InvalidFormat,
}

/// Strict parser error for `v=3` shared pairing links (never embeds raw secret `c`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PairingLinkV3Error {
    pub kind: PairingLinkV3ErrorKind,
    pub message: String,
}

impl PairingLinkV3Error {
    #[must_use]
    pub fn new(kind: PairingLinkV3ErrorKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
        }
    }
}

impl fmt::Display for PairingLinkV3Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for PairingLinkV3Error {}

impl From<PairingLinkV3Error> for LinkError {
    fn from(err: PairingLinkV3Error) -> Self {
        LinkError::new(ErrorCode::InvalidArgument, err.message)
    }
}

/// Parser options for `parse_pairing_link_v3`.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PairingLinkV3Options {
    /// Explicit local dev / E2E opt-in allowing `http://127.0.0.1[:port]/pair#v=3&...`.
    /// Must remain `false` in production builds.
    pub allow_insecure_local_dev: bool,
}

/// Parsed `https://<origin>/pair#v=3&...` shared pairing link.
///
/// The single-use secret `code` (`c`) is redacted in [`fmt::Debug`] and zeroized on [`Drop`].
#[derive(Clone, PartialEq, Eq)]
pub struct PairingLinkV3 {
    pub version: u32,
    pub purpose: PairingPurpose,
    pub origin: String,
    pub host: String,
    pub port: Option<u16>,
    /// Canonical ASCII / punycode host (+ `:port` when non-default) for prominent display.
    pub display_host: String,
    pub id: String,
    pub code: String,
    /// Required 43-char base64url SHA-256 trust root thumbprint (`k=`) for `escurel.node`.
    pub gateway_key_pin: Option<String>,
    /// Required 64-char lowercase hex SHA-256 owner-key thumbprint (`ok=`) for `escurel.companion`.
    pub owner_key_pin: Option<String>,
    pub exp: u64,
    pub workspace: Option<String>,
    pub name: Option<String>,
}

impl fmt::Debug for PairingLinkV3 {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PairingLinkV3")
            .field("version", &self.version)
            .field("purpose", &self.purpose)
            .field("origin", &self.origin)
            .field("host", &self.host)
            .field("port", &self.port)
            .field("display_host", &self.display_host)
            .field("id", &self.id)
            .field("code", &"<redacted>")
            .field("gateway_key_pin", &self.gateway_key_pin)
            .field("owner_key_pin", &self.owner_key_pin)
            .field("exp", &self.exp)
            .field("workspace", &self.workspace)
            .field("name", &self.name)
            .finish()
    }
}

impl Drop for PairingLinkV3 {
    fn drop(&mut self) {
        self.code.zeroize();
    }
}

impl PairingLinkV3 {
    /// Strict check whether `now_unix_s` is at or past `exp`.
    #[must_use]
    pub const fn is_expired_at(&self, now_unix_s: u64) -> bool {
        now_unix_s >= self.exp
    }

    /// Client display hint allowing modest clock skew (`tolerance_secs`, default 300s).
    /// Server claim endpoints remain authoritative for TTL enforcement.
    #[must_use]
    pub const fn is_expired_display_hint(&self, now_unix_s: u64, tolerance_secs: u64) -> bool {
        now_unix_s > self.exp.saturating_add(tolerance_secs)
    }

    /// Converts an `escurel.node` `v=3` link into a `PairingString` for `PairingClient`.
    ///
    /// Expects `c` to carry `<claim_code>.<pair_secret_b64url>` with at least 128 bits of secret
    /// entropy. Politely refuses `escurel.companion` links without consuming `c`.
    pub fn to_node_pairing_string(&self, allow_insecure_transport: bool) -> Result<PairingString> {
        if self.purpose != PairingPurpose::EscurelNode {
            return Err(LinkError::new(
                ErrorCode::InvalidArgument,
                PAIRING_LINK_V3_COMPANION_REFUSAL_MESSAGE,
            ));
        }
        let Some(ref root_tp) = self.gateway_key_pin else {
            return Err(LinkError::new(
                ErrorCode::InvalidArgument,
                "Invalid pairing link: missing gateway trust key pin (k)",
            ));
        };
        if !is_valid_root_thumbprint(root_tp) {
            return Err(LinkError::new(
                ErrorCode::InvalidArgument,
                "Invalid pairing link: invalid gateway trust key pin (k)",
            ));
        }
        let Some((claim_code, secret_b64)) = self.code.split_once('.') else {
            return Err(LinkError::new(
                ErrorCode::InvalidArgument,
                "Invalid pairing link: node code must include the 128-bit pairing secret",
            ));
        };
        if claim_code.is_empty() || claim_code.contains('|') || secret_b64.contains('.') {
            return Err(LinkError::new(
                ErrorCode::InvalidArgument,
                "Invalid pairing link: malformed node pairing code",
            ));
        }
        let mut secret_raw = b64url_decode(secret_b64).map_err(|_| {
            LinkError::new(
                ErrorCode::InvalidArgument,
                "Invalid pairing link: malformed secret encoding in c",
            )
        })?;
        if secret_raw.len() < MIN_PAIRING_SECRET_BYTES {
            secret_raw.zeroize();
            return Err(LinkError::new(
                ErrorCode::InvalidArgument,
                "Invalid pairing link: secret must be at least 128 bits",
            ));
        }
        let gateway_origin = match normalize_pair_origin(&self.origin, allow_insecure_transport) {
            Ok(o) => o,
            Err(e) => {
                secret_raw.zeroize();
                return Err(e);
            }
        };
        Ok(PairingString {
            gateway_origin,
            code: claim_code.to_owned(),
            pair_secret_raw: secret_raw,
            trust_root_thumbprint: root_tp.clone(),
        })
    }
}

fn has_control_char(s: &str) -> bool {
    s.chars()
        .any(|c| c <= '\u{001F}' || c == '\u{007F}' || ('\u{0080}'..='\u{009F}').contains(&c))
}

fn hex_nibble_strict(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// Strict UTF-8 percent-decoder where literal `+` ALWAYS stays `+` (never space).
fn percent_decode_strict_literal_plus(
    raw: &str,
) -> std::result::Result<String, PairingLinkV3Error> {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return Err(PairingLinkV3Error::new(
                    PairingLinkV3ErrorKind::InvalidFormat,
                    "Invalid pairing link: truncated percent-escape",
                ));
            }
            let Some(hi) = hex_nibble_strict(bytes[i + 1]) else {
                return Err(PairingLinkV3Error::new(
                    PairingLinkV3ErrorKind::InvalidFormat,
                    "Invalid pairing link: invalid percent-escape",
                ));
            };
            let Some(lo) = hex_nibble_strict(bytes[i + 2]) else {
                return Err(PairingLinkV3Error::new(
                    PairingLinkV3ErrorKind::InvalidFormat,
                    "Invalid pairing link: invalid percent-escape",
                ));
            };
            out.push((hi << 4) | lo);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let decoded = String::from_utf8(out).map_err(|_| {
        PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::InvalidFormat,
            "Invalid pairing link: parameter is not valid UTF-8",
        )
    })?;
    if has_control_char(&decoded) {
        return Err(PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::ControlCharacter,
            "Invalid pairing link: control characters are forbidden",
        ));
    }
    Ok(decoded)
}

fn is_closing_wrapper(c: char) -> bool {
    matches!(
        c,
        '"' | '\'' | '`' | '>' | ')' | ']' | '»' | '\u{201D}' | '\u{2019}'
    )
}

fn unwrap_matched_pair(s: &str) -> Option<&str> {
    const PAIRS: &[(char, char)] = &[
        ('"', '"'),
        ('\'', '\''),
        ('`', '`'),
        ('<', '>'),
        ('(', ')'),
        ('[', ']'),
        ('«', '»'),
        ('\u{201C}', '\u{201D}'),
        ('\u{2018}', '\u{2019}'),
    ];
    let first = s.chars().next()?;
    let last = s.chars().next_back()?;
    for &(open, close) in PAIRS {
        if first == open && last == close && s.len() >= open.len_utf8() + close.len_utf8() {
            return Some(&s[open.len_utf8()..s.len() - close.len_utf8()]);
        }
    }
    None
}

fn last_param_key_is_secret_or_pin(url: &str) -> bool {
    let params_str = if let Some((_, frag)) = url.split_once('#') {
        frag
    } else if let Some((_, query)) = url.split_once('?') {
        query
    } else {
        return true;
    };
    let last_seg = params_str.rsplit('&').next().unwrap_or("");
    let Some((raw_key, _)) = last_seg.split_once('=') else {
        return true;
    };
    let key = percent_decode_strict_literal_plus(raw_key).unwrap_or_else(|_| raw_key.to_owned());
    matches!(
        key.as_str(),
        "" | "c" | "k" | "ok" | "code" | "secret" | "root" | "token"
    )
}

/// Safely trims obvious wrapping chat punctuation (quotes, brackets, single outer sentence
/// punctuation) without silently mutating characters inside `c`, `k`, or `ok` or accepting
/// ellipsis-truncated links.
pub fn trim_wrapping_chat_punctuation(raw: &str) -> std::result::Result<&str, PairingLinkV3Error> {
    if has_control_char(raw) {
        return Err(PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::ControlCharacter,
            "Invalid pairing link: control characters are forbidden",
        ));
    }
    let mut s = raw.trim_matches(' ');
    loop {
        if let Some(inner) = unwrap_matched_pair(s) {
            s = inner.trim_matches(' ');
            continue;
        }
        if let Some(last) = s.chars().next_back() {
            if matches!(last, '.' | ',' | ';' | '!') {
                let prefix = &s[..s.len() - last.len_utf8()];
                // Never strip repeated dots (`..` / `...` truncation).
                if last == '.' && prefix.ends_with('.') {
                    break;
                }
                // Only strip punctuation before a closing delimiter when `prefix` actually has a
                // balanced outer wrapper pair (prevents unmatched `)` + `.` from mutating `c`).
                if prefix.chars().next_back().is_some_and(is_closing_wrapper)
                    && unwrap_matched_pair(prefix).is_some()
                {
                    s = prefix.trim_matches(' ');
                    continue;
                }
                // Bare trailing sentence punctuation: only trim when NOT attached to `c`, `k`, `ok`, etc.
                if !last_param_key_is_secret_or_pin(prefix) {
                    s = prefix;
                }
                break;
            }
        }
        break;
    }
    Ok(s)
}

fn is_valid_dns_or_ipv4_host(host_low: &str) -> bool {
    if host_low.is_empty()
        || host_low.len() > 253
        || host_low.starts_with('.')
        || host_low.ends_with('.')
    {
        return false;
    }
    let labels: Vec<&str> = host_low.split('.').collect();
    if labels
        .iter()
        .all(|l| !l.is_empty() && l.bytes().all(|b| b.is_ascii_digit()))
    {
        // Numeric-only labels must be a strict dotted-quad IPv4 address (no leading-zero octets).
        if labels.len() != 4 {
            return false;
        }
        if labels.iter().any(|l| l.len() > 1 && l.starts_with('0')) {
            return false;
        }
        return host_low.parse::<Ipv4Addr>().is_ok();
    }
    for label in labels {
        if label.is_empty() || label.len() > 63 {
            return false;
        }
        if label.starts_with('-') || label.ends_with('-') {
            return false;
        }
        if !label
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        {
            return false;
        }
    }
    true
}

fn parse_port_strict(raw_port: &str) -> std::result::Result<u16, PairingLinkV3Error> {
    if raw_port.is_empty()
        || raw_port.len() > 5
        || raw_port.starts_with('0')
        || !raw_port.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::InvalidAuthority,
            "Invalid pairing link: invalid port number",
        ));
    }
    let port: u16 = raw_port.parse().map_err(|_| {
        PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::InvalidAuthority,
            "Invalid pairing link: port out of range",
        )
    })?;
    if port == 0 {
        return Err(PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::InvalidAuthority,
            "Invalid pairing link: port must be between 1 and 65535",
        ));
    }
    Ok(port)
}

fn parse_v3_authority(
    authority: &str,
    scheme: &str,
) -> std::result::Result<(String, Option<u16>), PairingLinkV3Error> {
    if authority.is_empty() {
        return Err(PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::InvalidAuthority,
            "Invalid pairing link: missing host",
        ));
    }
    if authority.contains('@') {
        return Err(PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::InvalidAuthority,
            "Invalid pairing link: userinfo is forbidden",
        ));
    }
    if !authority.is_ascii() || authority.bytes().any(|b| b <= 0x20 || b == 0x7F) {
        return Err(PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::InvalidAuthority,
            "Invalid pairing link: host must use ASCII or punycode",
        ));
    }

    let (host, raw_port) = if let Some(after_open) = authority.strip_prefix('[') {
        let Some((ipv6_inner, tail)) = after_open.split_once(']') else {
            return Err(PairingLinkV3Error::new(
                PairingLinkV3ErrorKind::InvalidAuthority,
                "Invalid pairing link: malformed IPv6 host",
            ));
        };
        if ipv6_inner.is_empty()
            || ipv6_inner.contains('%')
            || ipv6_inner.parse::<Ipv6Addr>().is_err()
        {
            return Err(PairingLinkV3Error::new(
                PairingLinkV3ErrorKind::InvalidAuthority,
                "Invalid pairing link: invalid IPv6 literal",
            ));
        }
        let port_opt = if tail.is_empty() {
            None
        } else if let Some(p) = tail.strip_prefix(':') {
            Some(parse_port_strict(p)?)
        } else {
            return Err(PairingLinkV3Error::new(
                PairingLinkV3ErrorKind::InvalidAuthority,
                "Invalid pairing link: malformed authority after IPv6 host",
            ));
        };
        (format!("[{}]", ipv6_inner.to_ascii_lowercase()), port_opt)
    } else {
        if authority.contains(['[', ']']) {
            return Err(PairingLinkV3Error::new(
                PairingLinkV3ErrorKind::InvalidAuthority,
                "Invalid pairing link: invalid brackets in host",
            ));
        }
        let (raw_host, port_opt) = match authority.split_once(':') {
            Some((h, p)) => {
                if p.contains(':') {
                    return Err(PairingLinkV3Error::new(
                        PairingLinkV3ErrorKind::InvalidAuthority,
                        "Invalid pairing link: IPv6 host must be enclosed in brackets",
                    ));
                }
                (h, Some(parse_port_strict(p)?))
            }
            None => (authority, None),
        };
        let host_low = raw_host.to_ascii_lowercase();
        if !is_valid_dns_or_ipv4_host(&host_low) {
            return Err(PairingLinkV3Error::new(
                PairingLinkV3ErrorKind::InvalidAuthority,
                "Invalid pairing link: malformed host",
            ));
        }
        (host_low, port_opt)
    };

    let default_port = if scheme == "https" { 443u16 } else { 80u16 };
    let normalized_port = raw_port.filter(|&p| p != default_port);
    Ok((host, normalized_port))
}

fn is_shared_label_whitespace(c: char) -> bool {
    matches!(
        c,
        '\u{0020}' | '\u{0009}' | '\u{000A}' | '\u{000D}' | '\u{00A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}' | '\u{202F}' | '\u{205F}' | '\u{3000}'
    )
}

fn sanitize_v3_label(raw: &str) -> Option<String> {
    let cleaned: String = raw
        .chars()
        .filter(|&c| {
            !matches!(
                c,
                '\u{00AD}'
                    | '\u{061C}'
                    | '\u{200B}'..='\u{200F}'
                    | '\u{2028}'..='\u{202E}'
                    | '\u{2060}'..='\u{2064}'
                    | '\u{2066}'..='\u{2069}'
                    | '\u{FEFF}'
            )
        })
        .collect::<String>()
        .trim_matches(is_shared_label_whitespace)
        .chars()
        .take(64)
        .collect();
    if cleaned.is_empty() {
        None
    } else {
        Some(cleaned)
    }
}

fn is_valid_v3_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 128
        && id
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-' | b':'))
}

fn is_valid_v3_workspace(ws: &str) -> bool {
    !ws.is_empty()
        && ws.len() <= 64
        && ws
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

fn is_valid_v3_purpose_token(p: &str) -> bool {
    !p.is_empty()
        && p.len() <= 64
        && p.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'.' | b'-' | b'_')
        })
}

/// Strictly parses and validates a `v=3` shared pairing link:
/// `https://<origin>/pair#v=3&purpose=<ns>&id=<pair_id>&c=<one_time_code>&k=<pin>|ok=<pin>&exp=<unix_s>[&ws=<workspace>][&name=<label>]`
pub fn parse_pairing_link_v3(
    raw: &str,
    opts: PairingLinkV3Options,
) -> std::result::Result<PairingLinkV3, PairingLinkV3Error> {
    let trimmed = trim_wrapping_chat_punctuation(raw)?;
    if trimmed.is_empty() {
        return Err(PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::InvalidFormat,
            "Invalid pairing link: empty input",
        ));
    }
    if trimmed.len() > MAX_PAIRING_LINK_V3_BYTES {
        return Err(PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::InvalidFormat,
            "Invalid pairing link: exceeds maximum allowed length (4096 bytes)",
        ));
    }

    let Some((raw_scheme, after_scheme)) = trimmed.split_once("://") else {
        return Err(PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::InvalidFormat,
            "Invalid pairing link: missing URL scheme",
        ));
    };
    let scheme = raw_scheme.to_ascii_lowercase();
    if scheme != "https" && scheme != "http" {
        return Err(PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::InsecureScheme,
            "Invalid pairing link: https:// is required",
        ));
    }

    let Some((before_hash, fragment)) = after_scheme.split_once('#') else {
        return Err(PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::InvalidFormat,
            "Invalid pairing link: missing fragment (#v=3&...)",
        ));
    };
    if fragment.is_empty() || fragment.contains('#') {
        return Err(PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::InvalidFormat,
            "Invalid pairing link: malformed fragment",
        ));
    }
    if before_hash.contains('\\') {
        return Err(PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::InvalidFormat,
            "Invalid pairing link: backslash is forbidden",
        ));
    }
    if before_hash.contains('?') {
        return Err(PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::InvalidFormat,
            "Invalid pairing link: query string is forbidden on /pair",
        ));
    }
    let Some((authority, path_rest)) = before_hash.split_once('/') else {
        return Err(PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::InvalidFormat,
            "Invalid pairing link: path must be /pair",
        ));
    };
    if path_rest != "pair" {
        return Err(PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::InvalidFormat,
            "Invalid pairing link: path must be exact /pair",
        ));
    }

    let (host, port) = parse_v3_authority(authority, &scheme)?;
    if scheme == "http" && !(opts.allow_insecure_local_dev && host == "127.0.0.1") {
        return Err(PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::InsecureScheme,
            "Invalid pairing link: https:// is required",
        ));
    }

    let mut params: BTreeMap<String, String> = BTreeMap::new();
    for segment in fragment.split('&') {
        if segment.is_empty() {
            return Err(PairingLinkV3Error::new(
                PairingLinkV3ErrorKind::InvalidFormat,
                "Invalid pairing link: empty fragment parameter",
            ));
        }
        let Some((raw_k, raw_v)) = segment.split_once('=') else {
            return Err(PairingLinkV3Error::new(
                PairingLinkV3ErrorKind::InvalidFormat,
                "Invalid pairing link: malformed fragment parameter",
            ));
        };
        if raw_k.is_empty() {
            return Err(PairingLinkV3Error::new(
                PairingLinkV3ErrorKind::InvalidFormat,
                "Invalid pairing link: empty parameter key",
            ));
        }
        let key = percent_decode_strict_literal_plus(raw_k)?;
        let val = percent_decode_strict_literal_plus(raw_v)?;
        if params.insert(key.clone(), val).is_some() {
            return Err(PairingLinkV3Error::new(
                PairingLinkV3ErrorKind::DuplicateKey,
                format!("Invalid pairing link: duplicate parameter '{key}'"),
            ));
        }
    }

    if params.contains_key("token") {
        return Err(PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::LegacyBearerToken,
            "Permanent bearer token pairing links are rejected; generate a fresh single-use pairing link.",
        ));
    }

    let raw_v = params.get("v").ok_or_else(|| {
        PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::MissingRequired,
            "Invalid pairing link: missing required 'v' parameter",
        )
    })?;
    if raw_v.is_empty() || raw_v.starts_with('0') || !raw_v.bytes().all(|b| b.is_ascii_digit()) {
        return Err(PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::InvalidFormat,
            "Invalid pairing link: 'v' must be a positive integer",
        ));
    }
    if raw_v != "3" {
        return Err(PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::UnsupportedVersion,
            PAIRING_LINK_V3_UPDATE_MESSAGE,
        ));
    }

    let raw_purpose = params.get("purpose").ok_or_else(|| {
        PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::MissingRequired,
            "Invalid pairing link: missing required 'purpose' parameter",
        )
    })?;
    if !is_valid_v3_purpose_token(raw_purpose) {
        return Err(PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::InvalidFormat,
            "Invalid pairing link: malformed 'purpose' parameter",
        ));
    }
    let purpose = match raw_purpose.as_str() {
        "escurel.node" => PairingPurpose::EscurelNode,
        "escurel.companion" => PairingPurpose::EscurelCompanion,
        _ => {
            return Err(PairingLinkV3Error::new(
                PairingLinkV3ErrorKind::UnsupportedPurpose,
                PAIRING_LINK_V3_UPDATE_MESSAGE,
            ));
        }
    };

    let allowed_keys: &[&str] = match purpose {
        PairingPurpose::EscurelNode => &["v", "purpose", "id", "c", "k", "exp", "ws", "name"],
        PairingPurpose::EscurelCompanion => &["v", "purpose", "id", "c", "ok", "exp", "ws", "name"],
    };
    for key in params.keys() {
        if !allowed_keys.contains(&key.as_str()) {
            return Err(PairingLinkV3Error::new(
                PairingLinkV3ErrorKind::UnknownParameter,
                format!("Invalid pairing link: unknown parameter '{key}'"),
            ));
        }
    }

    let id = params
        .get("id")
        .ok_or_else(|| {
            PairingLinkV3Error::new(
                PairingLinkV3ErrorKind::MissingRequired,
                "Invalid pairing link: missing required 'id' parameter",
            )
        })?
        .clone();
    if !is_valid_v3_id(&id) {
        return Err(PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::InvalidFormat,
            "Invalid pairing link: malformed 'id' parameter",
        ));
    }

    let code = params
        .get("c")
        .ok_or_else(|| {
            PairingLinkV3Error::new(
                PairingLinkV3ErrorKind::MissingRequired,
                "Invalid pairing link: missing required 'c' parameter",
            )
        })?
        .clone();
    if code.is_empty()
        || code.len() > 512
        || !code
            .bytes()
            .all(|b| (0x21..=0x7E).contains(&b) && b != b'|')
    {
        return Err(PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::InvalidFormat,
            "Invalid pairing link: malformed 'c' parameter",
        ));
    }

    let (gateway_key_pin, owner_key_pin) = match purpose {
        PairingPurpose::EscurelNode => {
            let k = params.get("k").ok_or_else(|| {
                PairingLinkV3Error::new(
                    PairingLinkV3ErrorKind::MissingRequired,
                    "Invalid pairing link: missing required 'k' trust key pin",
                )
            })?;
            if !is_valid_root_thumbprint(k) {
                return Err(PairingLinkV3Error::new(
                    PairingLinkV3ErrorKind::InvalidPin,
                    "Invalid pairing link: malformed 'k' trust key pin",
                ));
            }
            (Some(k.clone()), None)
        }
        PairingPurpose::EscurelCompanion => {
            let ok = params.get("ok").ok_or_else(|| {
                PairingLinkV3Error::new(
                    PairingLinkV3ErrorKind::MissingRequired,
                    "Invalid pairing link: missing required 'ok' owner-key pin",
                )
            })?;
            if ok.len() != 64 || !ok.bytes().all(|b| b.is_ascii_hexdigit()) {
                return Err(PairingLinkV3Error::new(
                    PairingLinkV3ErrorKind::InvalidPin,
                    "Invalid pairing link: malformed 'ok' owner-key pin",
                ));
            }
            (None, Some(ok.to_ascii_lowercase()))
        }
    };

    let raw_exp = params.get("exp").ok_or_else(|| {
        PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::MissingRequired,
            "Invalid pairing link: missing required 'exp' parameter",
        )
    })?;
    if raw_exp.is_empty()
        || raw_exp.starts_with('0')
        || !raw_exp.bytes().all(|b| b.is_ascii_digit())
    {
        return Err(PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::InvalidFormat,
            "Invalid pairing link: 'exp' must be a positive Unix timestamp",
        ));
    }
    let exp: u64 = raw_exp.parse().map_err(|_| {
        PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::InvalidFormat,
            "Invalid pairing link: 'exp' out of range",
        )
    })?;
    if exp == 0 || exp > MAX_JS_SAFE_INTEGER {
        return Err(PairingLinkV3Error::new(
            PairingLinkV3ErrorKind::InvalidFormat,
            "Invalid pairing link: 'exp' out of range",
        ));
    }

    let workspace = match params.get("ws") {
        Some(ws) => {
            if !is_valid_v3_workspace(ws) {
                return Err(PairingLinkV3Error::new(
                    PairingLinkV3ErrorKind::InvalidFormat,
                    "Invalid pairing link: malformed 'ws' workspace parameter",
                ));
            }
            Some(ws.clone())
        }
        None => None,
    };

    let name = params.get("name").and_then(|n| sanitize_v3_label(n));

    let display_host = match port {
        Some(p) => format!("{host}:{p}"),
        None => host.clone(),
    };
    let origin = format!("{scheme}://{display_host}");

    Ok(PairingLinkV3 {
        version: PAIRING_LINK_V3_VERSION,
        purpose,
        origin,
        host,
        port,
        display_host,
        id,
        code,
        gateway_key_pin,
        owner_key_pin,
        exp,
        workspace,
        name,
    })
}

/// Returns `true` if a candidate URI string looks like any Escurel pairing link
/// (`v=3` `/pair#...`, `escurel://pair?...`, `escurel-pair://...`, or `epl-pair://...`).
/// Rejects embedded whitespace/control characters so multi-line or trailing-prose shares
/// are not misclassified as a single URI token.
#[must_use]
pub fn looks_like_pairing_link(raw: &str) -> bool {
    let Ok(trimmed) = trim_wrapping_chat_punctuation(raw) else {
        return false;
    };
    if trimmed.is_empty() || trimmed.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return false;
    }
    let low = trimmed.to_ascii_lowercase();
    if low.starts_with("escurel://pair?")
        || low.starts_with("escurel://pair/?")
        || low.starts_with("escurel-pair://")
        || low.starts_with("epl-pair://")
    {
        return true;
    }
    if let Some(rest) = low
        .strip_prefix("https://")
        .or_else(|| low.strip_prefix("http://"))
    {
        if let Some((before_hash, frag)) = rest.split_once('#') {
            if !frag.is_empty() {
                let before_query = before_hash.split('?').next().unwrap_or(before_hash);
                if let Some((auth, path)) = before_query.split_once('/') {
                    if !auth.is_empty() && (path == "pair" || path == "pair/") {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// Scans arbitrary shared text (e.g., from OS Share Sheet, Markdown `[Pair](https://...)`,
/// `link:https://...`, or multi-line messages) and extracts the first Escurel pairing link
/// so callers can intercept it before note ingestion.
#[must_use]
pub fn extract_pairing_link_from_text(text: &str) -> Option<String> {
    if looks_like_pairing_link(text) {
        return trim_wrapping_chat_punctuation(text).ok().map(str::to_owned);
    }
    const PREFIXES: &[&str] = &[
        "https://",
        "http://",
        "escurel://pair?",
        "escurel://pair/?",
        "escurel-pair://",
        "epl-pair://",
    ];
    let lower = text.to_ascii_lowercase();
    // Collect candidate byte offsets where any known pairing scheme begins.
    let mut starts: Vec<usize> = Vec::new();
    for prefix in PREFIXES {
        let mut search_from = 0;
        while let Some(rel) = lower[search_from..].find(prefix) {
            let abs = search_from + rel;
            if text.is_char_boundary(abs) {
                starts.push(abs);
            }
            search_from = abs + prefix.len();
        }
    }
    starts.sort_unstable();
    starts.dedup();

    for start in starts {
        let tail = &text[start..];
        let mut end = tail.len();
        let mut bracket_depth: usize = 0;
        let mut paren_depth: usize = 0;
        for (idx, ch) in tail.char_indices() {
            if ch.is_whitespace()
                || ch.is_control()
                || matches!(
                    ch,
                    '"' | '\''
                        | '`'
                        | '<'
                        | '>'
                        | '\u{201C}'
                        | '\u{201D}'
                        | '\u{2018}'
                        | '\u{2019}'
                        | '«'
                        | '»'
                )
            {
                end = idx;
                break;
            }
            match ch {
                '[' => bracket_depth += 1,
                ']' => {
                    if bracket_depth == 0 {
                        end = idx;
                        break;
                    }
                    bracket_depth -= 1;
                }
                '(' => paren_depth += 1,
                ')' => {
                    if paren_depth == 0 {
                        end = idx;
                        break;
                    }
                    paren_depth -= 1;
                }
                _ => {}
            }
        }
        let raw_cand = &tail[..end];
        if let Ok(cleaned) = trim_wrapping_chat_punctuation(raw_cand) {
            if looks_like_pairing_link(cleaned) {
                return Some(cleaned.to_owned());
            }
        }
    }
    None
}

#[derive(Clone, PartialEq, Eq)]
pub struct PairingString {
    pub gateway_origin: String,
    pub code: String,
    pub pair_secret_raw: Vec<u8>,
    pub trust_root_thumbprint: String,
}

impl std::fmt::Debug for PairingString {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PairingString")
            .field("gateway_origin", &self.gateway_origin)
            .field("code", &"<redacted>")
            .field("pair_secret_len", &self.pair_secret_raw.len())
            .field("trust_root_thumbprint", &self.trust_root_thumbprint)
            .finish()
    }
}

impl Drop for PairingString {
    fn drop(&mut self) {
        self.pair_secret_raw.zeroize();
    }
}

fn validate_sas_field(v: &str, name: &str) -> Result<()> {
    if v.is_empty() {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            format!("sas: empty required field {name}"),
        ));
    }
    if v.contains('|') {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            format!("sas: delimiter '|' forbidden in {name}"),
        ));
    }
    Ok(())
}

fn normalize_pair_origin(raw: &str, allow_insecure_transport: bool) -> Result<String> {
    let u = parse_url(raw)?;
    if u.scheme != "https"
        && !(allow_insecure_transport && u.scheme == "http" && is_loopback_host(&u.host))
    {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "pairing string: gateway origin must use https://",
        ));
    }
    if !u.target.is_empty() && u.target != "/" {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "pairing string: gateway origin must not include path or query",
        ));
    }
    let default_port =
        (u.scheme == "https" && u.port == "443") || (u.scheme == "http" && u.port == "80");
    let host_low = u.host.to_ascii_lowercase();
    if u.port.is_empty() || default_port {
        Ok(format!("{}://{host_low}", u.scheme))
    } else {
        Ok(format!("{}://{host_low}:{}", u.scheme, u.port))
    }
}

fn is_valid_root_thumbprint(tp: &str) -> bool {
    tp.len() == 43 && matches!(b64url_decode(tp), Ok(raw) if raw.len() == 32)
}

fn truncate_sas6(digest: &[u8; 32]) -> String {
    let val = u32::from_be_bytes([digest[0], digest[1], digest[2], digest[3]]);
    format!("{:06}", val % 1_000_000)
}

pub fn format_pairing_string(
    gateway_origin: &str,
    code: &str,
    pair_secret_raw: &[u8],
    trust_root_thumbprint: &str,
) -> Result<String> {
    validate_sas_field(gateway_origin, "gateway_origin")?;
    validate_sas_field(code, "code")?;
    if pair_secret_raw.len() < MIN_PAIRING_SECRET_BYTES {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "pairing string: secret must be at least 128 bits (16 bytes)",
        ));
    }
    if !is_valid_root_thumbprint(trust_root_thumbprint) {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "pairing string: trust_root_thumbprint must be a valid base64url SHA-256 thumbprint",
        ));
    }
    Ok(format!(
        "epl-pair://v2?origin={}&code={}&secret={}&root={}",
        url_encode(gateway_origin),
        url_encode(code),
        b64url_encode(pair_secret_raw),
        trust_root_thumbprint
    ))
}

pub fn parse_pairing_string(uri: &str, allow_insecure_transport: bool) -> Result<PairingString> {
    const PREFIX: &str = "epl-pair://v2?";
    if uri.len() <= PREFIX.len() || !uri.starts_with(PREFIX) {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "Invalid pairing link: expected epl-pair://v2 format",
        ));
    }
    if uri.contains('#') {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "Invalid pairing link: URL fragments are forbidden",
        ));
    }
    let query = &uri[PREFIX.len()..];
    let mut seen = BTreeSet::new();
    for part in query.split('&') {
        if part.is_empty() {
            continue;
        }
        let key_raw = part.split('=').next().unwrap_or(part);
        let k = url_decode(key_raw);
        if !seen.insert(k.clone()) {
            return Err(LinkError::new(
                ErrorCode::InvalidArgument,
                format!("Invalid pairing link: duplicate parameter {k}"),
            ));
        }
    }
    let raw_origin = query_get(query, "origin").unwrap_or_default();
    let code = query_get(query, "code").unwrap_or_default();
    let secret_b64 = query_get(query, "secret").unwrap_or_default();
    let root_tp = query_get(query, "root").unwrap_or_default();
    if raw_origin.is_empty() || code.is_empty() || secret_b64.is_empty() || root_tp.is_empty() {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "Invalid pairing link: missing required origin, code, secret, or root field",
        ));
    }
    let mut secret_raw = b64url_decode(&secret_b64).map_err(|_| {
        LinkError::new(
            ErrorCode::InvalidArgument,
            "Invalid pairing link: malformed secret encoding",
        )
    })?;
    if secret_raw.len() < MIN_PAIRING_SECRET_BYTES {
        secret_raw.zeroize();
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "Invalid pairing link: secret must be at least 128 bits",
        ));
    }
    if !is_valid_root_thumbprint(&root_tp) {
        secret_raw.zeroize();
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "Invalid pairing link: invalid trust root thumbprint",
        ));
    }
    let gateway_origin = match normalize_pair_origin(&raw_origin, allow_insecure_transport) {
        Ok(o) => o,
        Err(e) => {
            secret_raw.zeroize();
            return Err(e);
        }
    };
    Ok(PairingString {
        gateway_origin,
        code,
        pair_secret_raw: secret_raw,
        trust_root_thumbprint: root_tp,
    })
}

pub fn compute_pairing_sas_v1(
    gateway_origin: &str,
    tenant_id: &str,
    code: &str,
    outpost_pubkey: &Jwk,
    nonce_g: &str,
    nonce_c: &str,
) -> Result<String> {
    validate_sas_field(gateway_origin, "gateway_origin")?;
    validate_sas_field(tenant_id, "tenant_id")?;
    validate_sas_field(code, "code")?;
    validate_sas_field(nonce_g, "nonce_g")?;
    validate_sas_field(nonce_c, "nonce_c")?;
    let tp = jwk_thumbprint(outpost_pubkey)?;
    let input =
        format!("epl-pair-v1||{gateway_origin}||{tenant_id}||{code}||{tp}||{nonce_g}||{nonce_c}");
    Ok(truncate_sas6(&sha256(input.as_bytes())))
}

pub fn compute_pairing_sas_v2(
    gateway_origin: &str,
    tenant_id: &str,
    code: &str,
    outpost_pubkey: &Jwk,
    trust_root_thumbprint: &str,
    nonce_g: &str,
    nonce_c: &str,
) -> Result<String> {
    validate_sas_field(gateway_origin, "gateway_origin")?;
    validate_sas_field(tenant_id, "tenant_id")?;
    validate_sas_field(code, "code")?;
    validate_sas_field(trust_root_thumbprint, "trust_root_thumbprint")?;
    validate_sas_field(nonce_g, "nonce_g")?;
    validate_sas_field(nonce_c, "nonce_c")?;
    let tp = jwk_thumbprint(outpost_pubkey)?;
    let input = format!(
        "epl-pair-v2||{gateway_origin}||{tenant_id}||{code}||{tp}||{trust_root_thumbprint}||{nonce_g}||{nonce_c}"
    );
    Ok(truncate_sas6(&sha256(input.as_bytes())))
}

pub fn verify_pairing_sas(expected_sas: &str, provided_sas: &str) -> bool {
    expected_sas.len() == 6 && provided_sas.len() == 6 && ct_equals_str(expected_sas, provided_sas)
}

#[allow(clippy::too_many_arguments)]
pub fn compute_pairing_transcript_mac(
    pair_secret_raw: &[u8],
    gateway_origin: &str,
    tenant_id: &str,
    pairing_id: &str,
    trust_root_thumbprint: &str,
    outpost_pubkey_thumbprint: &str,
    nonce_g: &str,
    nonce_c: &str,
    role_label: &str,
) -> Result<String> {
    if pair_secret_raw.len() < MIN_PAIRING_SECRET_BYTES {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "pairing mac: secret must be at least 128 bits",
        ));
    }
    validate_sas_field(gateway_origin, "gateway_origin")?;
    validate_sas_field(tenant_id, "tenant_id")?;
    validate_sas_field(pairing_id, "pairing_id")?;
    validate_sas_field(trust_root_thumbprint, "trust_root_thumbprint")?;
    validate_sas_field(outpost_pubkey_thumbprint, "outpost_pubkey_thumbprint")?;
    validate_sas_field(nonce_g, "nonce_g")?;
    validate_sas_field(nonce_c, "nonce_c")?;
    validate_sas_field(role_label, "role_label")?;

    let transcript = format!(
        "epl-pair-mac-v2||{role_label}||{gateway_origin}||{tenant_id}||{pairing_id}||{trust_root_thumbprint}||{outpost_pubkey_thumbprint}||{nonce_g}||{nonce_c}"
    );
    Ok(b64url_encode(&hmac_sha256(
        pair_secret_raw,
        transcript.as_bytes(),
    )?))
}

pub fn verify_pairing_transcript_mac(expected_b64url: &str, provided_b64url: &str) -> bool {
    !expected_b64url.is_empty()
        && expected_b64url.len() == provided_b64url.len()
        && ct_equals_str(expected_b64url, provided_b64url)
}

#[allow(clippy::too_many_arguments)]
pub fn compute_collect_response_mac(
    pair_secret_raw: &[u8],
    gateway_origin: &str,
    tenant_id: &str,
    pairing_id: &str,
    trust_root_thumbprint: &str,
    outpost_pubkey_thumbprint: &str,
    nonce_g: &str,
    nonce_c: &str,
    trust_bundle_jwt_sha256: &str,
    enrollment_jwt_sha256: &str,
) -> Result<String> {
    if pair_secret_raw.len() < MIN_PAIRING_SECRET_BYTES {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "pairing collect mac: secret must be at least 128 bits",
        ));
    }
    validate_sas_field(gateway_origin, "gateway_origin")?;
    validate_sas_field(tenant_id, "tenant_id")?;
    validate_sas_field(pairing_id, "pairing_id")?;
    validate_sas_field(trust_root_thumbprint, "trust_root_thumbprint")?;
    validate_sas_field(outpost_pubkey_thumbprint, "outpost_pubkey_thumbprint")?;
    validate_sas_field(nonce_g, "nonce_g")?;
    validate_sas_field(nonce_c, "nonce_c")?;
    validate_sas_field(trust_bundle_jwt_sha256, "trust_bundle_jwt_sha256")?;
    validate_sas_field(enrollment_jwt_sha256, "enrollment_jwt_sha256")?;

    let transcript = format!(
        "epl-pair-collect-mac-v2||gateway-collect-v2||{gateway_origin}||{tenant_id}||{pairing_id}||{trust_root_thumbprint}||{outpost_pubkey_thumbprint}||{nonce_g}||{nonce_c}||{trust_bundle_jwt_sha256}||{enrollment_jwt_sha256}"
    );
    Ok(b64url_encode(&hmac_sha256(
        pair_secret_raw,
        transcript.as_bytes(),
    )?))
}

pub fn build_collect_proof_message(
    gateway_origin: &str,
    tenant_id: &str,
    pairing_id: &str,
    outpost_pubkey_thumbprint: &str,
    nonce_g: &str,
    nonce_c: &str,
) -> Result<String> {
    validate_sas_field(gateway_origin, "gateway_origin")?;
    validate_sas_field(tenant_id, "tenant_id")?;
    validate_sas_field(pairing_id, "pairing_id")?;
    validate_sas_field(outpost_pubkey_thumbprint, "outpost_pubkey_thumbprint")?;
    validate_sas_field(nonce_g, "nonce_g")?;
    validate_sas_field(nonce_c, "nonce_c")?;
    Ok(format!(
        "epl-collect-v1||{gateway_origin}||{tenant_id}||{pairing_id}||{outpost_pubkey_thumbprint}||{nonce_g}||{nonce_c}"
    ))
}

pub fn build_link_proof_message(
    gateway_origin: &str,
    tenant_id: &str,
    outpost_id: &str,
    enrollment_gen: u64,
    nonce_g: &str,
    nonce_c: &str,
) -> Result<String> {
    validate_sas_field(gateway_origin, "gateway_origin")?;
    validate_sas_field(tenant_id, "tenant_id")?;
    validate_sas_field(outpost_id, "outpost_id")?;
    validate_sas_field(nonce_g, "nonce_g")?;
    validate_sas_field(nonce_c, "nonce_c")?;
    Ok(format!(
        "epl-link-proof-v1||{gateway_origin}||{tenant_id}||{outpost_id}||{enrollment_gen}||{nonce_g}||{nonce_c}"
    ))
}
