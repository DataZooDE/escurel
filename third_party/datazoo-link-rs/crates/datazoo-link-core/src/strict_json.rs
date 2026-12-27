use std::collections::BTreeMap;

use crate::errors::{ErrorCode, LinkError, Result};

pub const MAX_JSON_NESTING_DEPTH: usize = 64;

/// Exact JSON DOM preserving `i64`/`u64`/`f64` distinctions so integers outside `+-2^53`
/// are never silently rounded during parsing (required by RFC 8785 JCS and checked `i64` reads).
#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Int(i64),
    Uint(u64),
    Float(f64),
    String(String),
    Array(Vec<JsonValue>),
    Object(BTreeMap<String, JsonValue>),
}

impl JsonValue {
    pub fn as_object(&self) -> Option<&BTreeMap<String, JsonValue>> {
        match self {
            Self::Object(m) => Some(m),
            _ => None,
        }
    }

    pub fn as_array(&self) -> Option<&[JsonValue]> {
        match self {
            Self::Array(a) => Some(a),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Self::String(s) => Some(s.as_str()),
            _ => None,
        }
    }

    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Self::Bool(b) => Some(*b),
            _ => None,
        }
    }

    pub fn as_i64_exact(&self) -> Option<i64> {
        match self {
            Self::Int(i) => Some(*i),
            Self::Uint(u) => i64::try_from(*u).ok(),
            _ => None,
        }
    }

    pub fn as_u64_exact(&self) -> Option<u64> {
        match self {
            Self::Uint(u) => Some(*u),
            Self::Int(i) if *i >= 0 => Some(*i as u64),
            _ => None,
        }
    }

    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        self.as_object()?.get(key)
    }

    pub fn is_structured(&self) -> bool {
        matches!(self, Self::Array(_) | Self::Object(_))
    }

    pub fn to_serde_json(&self) -> serde_json::Value {
        match self {
            Self::Null => serde_json::Value::Null,
            Self::Bool(b) => serde_json::Value::Bool(*b),
            Self::Int(i) => serde_json::Value::Number((*i).into()),
            Self::Uint(u) => serde_json::Value::Number((*u).into()),
            Self::Float(f) => serde_json::Number::from_f64(*f)
                .map_or(serde_json::Value::Null, serde_json::Value::Number),
            Self::String(s) => serde_json::Value::String(s.clone()),
            Self::Array(a) => serde_json::Value::Array(a.iter().map(Self::to_serde_json).collect()),
            Self::Object(m) => {
                let mut out = serde_json::Map::with_capacity(m.len());
                for (k, v) in m {
                    out.insert(k.clone(), v.to_serde_json());
                }
                serde_json::Value::Object(out)
            }
        }
    }

    pub fn from_serde_json(v: &serde_json::Value) -> Self {
        match v {
            serde_json::Value::Null => Self::Null,
            serde_json::Value::Bool(b) => Self::Bool(*b),
            serde_json::Value::Number(n) => {
                if let Some(u) = n.as_u64() {
                    Self::Uint(u)
                } else if let Some(i) = n.as_i64() {
                    Self::Int(i)
                } else {
                    Self::Float(n.as_f64().unwrap_or(f64::NAN))
                }
            }
            serde_json::Value::String(s) => Self::String(s.clone()),
            serde_json::Value::Array(a) => Self::Array(a.iter().map(Self::from_serde_json).collect()),
            serde_json::Value::Object(m) => {
                let mut out = BTreeMap::new();
                for (k, v) in m {
                    out.insert(k.clone(), Self::from_serde_json(v));
                }
                Self::Object(out)
            }
        }
    }
}

/// Safely reads an exact integer field into `i64` (rejecting floats, strings, and overflow).
pub fn read_checked_i64(obj: &BTreeMap<String, JsonValue>, key: &str) -> Option<i64> {
    obj.get(key)?.as_i64_exact()
}

/// Returns `true` if an unrecognized JSON field name is security-relevant (ASCII case-insensitive)
/// and must fail closed rather than being ignored as an optional N/N-1 forward-compat extension.
pub fn is_security_relevant_unknown_field(key: &str) -> bool {
    let low = key.to_ascii_lowercase();
    const EXACT: &[&str] = &[
        "crit", "cnf", "act", "jku", "jwk", "x5u", "x5c", "x5t", "x5t#s256",
        "zip", "enc", "b64", "is_admin", "admin", "role", "roles", "scope",
        "scopes", "trust_root", "root_keys", "root_key", "key_role", "bypass",
        "override", "authz", "permissions", "privileges", "res",
        "nbf", "azp", "amr", "acr", "act_iss", "act_sub",
        "workspace", "workspace_id", "device_id", "policy", "approval", "confirm",
        "exp", "aud",
    ];
    if EXACT.contains(&low.as_str()) {
        return true;
    }
    const PREFIXES: &[&str] = &[
        "auth_", "trust_", "sig_", "root_", "admin_", "sec_", "bypass_", "crit_", "key_",
    ];
    PREFIXES.iter().any(|p| low.starts_with(p))
}

/// Iterative pre-parse JSON nesting depth check on raw wire text.
/// Tracks strings/escapes so `{`/`[` inside string literals are ignored.
pub fn json_within_depth(raw: &[u8], max_depth: usize) -> bool {
    let mut depth: usize = 0;
    let mut in_string = false;
    let mut escaped = false;
    for &b in raw {
        if in_string {
            if escaped {
                escaped = false;
            } else if b == b'\\' {
                escaped = true;
            } else if b == b'"' {
                in_string = false;
            }
            continue;
        }
        match b {
            b'"' => in_string = true,
            b'{' | b'[' => {
                depth += 1;
                if depth > max_depth {
                    return false;
                }
            }
            b'}' | b']' => {
                if depth == 0 {
                    return false;
                }
                depth -= 1;
            }
            _ => {}
        }
    }
    !in_string && depth == 0
}

/// Iterative nesting depth check on an already-parsed `JsonValue` (root container has depth 1).
pub fn json_value_within_depth(value: &JsonValue, max_depth: usize) -> bool {
    if !value.is_structured() {
        return true;
    }
    if max_depth == 0 {
        return false;
    }
    let mut stack = vec![(value, 1usize)];
    while let Some((node, depth)) = stack.pop() {
        if depth > max_depth {
            return false;
        }
        match node {
            JsonValue::Array(items) => {
                for el in items {
                    if el.is_structured() {
                        if depth + 1 > max_depth {
                            return false;
                        }
                        stack.push((el, depth + 1));
                    }
                }
            }
            JsonValue::Object(map) => {
                for el in map.values() {
                    if el.is_structured() {
                        if depth + 1 > max_depth {
                            return false;
                        }
                        stack.push((el, depth + 1));
                    }
                }
            }
            _ => {}
        }
    }
    true
}

/// Strict single-pass RFC 8259 JSON parser for security boundaries:
/// - Rejects empty input and trailing non-whitespace bytes
/// - Rejects raw NUL (`0x00`) bytes anywhere (while preserving valid escaped `\u0000`)
/// - Enforces `max_depth` iteratively (prevents stack overflow)
/// - Rejects duplicate object keys at ANY nesting level (after unescaping!)
/// - Rejects lone UTF-16 surrogates, leading zeros, trailing commas, unescaped control chars
/// - Preserves exact `i64`/`u64` integer values separately from `f64` floats
pub fn parse_strict_json(raw: &[u8]) -> Result<JsonValue> {
    parse_strict_json_with_depth(raw, MAX_JSON_NESTING_DEPTH)
}

pub fn parse_strict_json_str(raw: &str) -> Result<JsonValue> {
    parse_strict_json_with_depth(raw.as_bytes(), MAX_JSON_NESTING_DEPTH)
}

pub fn parse_strict_json_with_depth(raw: &[u8], max_depth: usize) -> Result<JsonValue> {
    if raw.is_empty() {
        return Err(LinkError::new(
            ErrorCode::MalformedInput,
            "JSON: empty input",
        ));
    }
    if raw.contains(&0) {
        return Err(LinkError::new(
            ErrorCode::MalformedInput,
            "JSON: raw NUL byte rejected",
        ));
    }
    let text = std::str::from_utf8(raw)
        .map_err(|_| LinkError::new(ErrorCode::MalformedInput, "JSON: invalid UTF-8"))?;
    if !json_within_depth(raw, max_depth) {
        return Err(LinkError::new(
            ErrorCode::MalformedInput,
            "JSON: unbalanced delimiters or nesting depth exceeded",
        ));
    }
    let mut parser = Parser {
        bytes: text.as_bytes(),
        pos: 0,
        max_depth,
    };
    let val = parser.parse_value(0)?;
    parser.skip_ws();
    if parser.pos != parser.bytes.len() {
        return Err(LinkError::new(
            ErrorCode::MalformedInput,
            "JSON: trailing bytes after root value",
        ));
    }
    Ok(val)
}

struct Parser<'a> {
    bytes: &'a [u8],
    pos: usize,
    max_depth: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn next(&mut self) -> Option<u8> {
        let b = self.bytes.get(self.pos).copied()?;
        self.pos += 1;
        Some(b)
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\t' | b'\n' | b'\r') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn parse_value(&mut self, depth: usize) -> Result<JsonValue> {
        self.skip_ws();
        let Some(b) = self.peek() else {
            return Err(LinkError::new(
                ErrorCode::MalformedInput,
                "JSON: unexpected end of input",
            ));
        };
        match b {
            b'{' => self.parse_object(depth + 1),
            b'[' => self.parse_array(depth + 1),
            b'"' => self.parse_string().map(JsonValue::String),
            b't' => {
                self.expect_bytes(b"true")?;
                Ok(JsonValue::Bool(true))
            }
            b'f' => {
                self.expect_bytes(b"false")?;
                Ok(JsonValue::Bool(false))
            }
            b'n' => {
                self.expect_bytes(b"null")?;
                Ok(JsonValue::Null)
            }
            b'-' | b'0'..=b'9' => self.parse_number(),
            _ => Err(LinkError::new(
                ErrorCode::MalformedInput,
                "JSON: unexpected token",
            )),
        }
    }

    fn expect_bytes(&mut self, expected: &[u8]) -> Result<()> {
        if self.bytes.get(self.pos..self.pos + expected.len()) == Some(expected) {
            self.pos += expected.len();
            Ok(())
        } else {
            Err(LinkError::new(
                ErrorCode::MalformedInput,
                "JSON: invalid literal",
            ))
        }
    }

    fn parse_object(&mut self, depth: usize) -> Result<JsonValue> {
        if depth > self.max_depth {
            return Err(LinkError::new(
                ErrorCode::MalformedInput,
                "JSON: maximum nesting depth exceeded",
            ));
        }
        self.pos += 1; // '{'
        self.skip_ws();
        let mut map = BTreeMap::new();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            return Ok(JsonValue::Object(map));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err(LinkError::new(
                    ErrorCode::MalformedInput,
                    "JSON: expected object key string",
                ));
            }
            let key = self.parse_string()?;
            if map.contains_key(&key) {
                return Err(LinkError::new(
                    ErrorCode::MalformedInput,
                    "JSON: duplicate object key rejected",
                ));
            }
            self.skip_ws();
            if self.next() != Some(b':') {
                return Err(LinkError::new(
                    ErrorCode::MalformedInput,
                    "JSON: expected ':' after object key",
                ));
            }
            let val = self.parse_value(depth)?;
            map.insert(key, val);
            self.skip_ws();
            match self.next() {
                Some(b',') => continue,
                Some(b'}') => return Ok(JsonValue::Object(map)),
                _ => {
                    return Err(LinkError::new(
                        ErrorCode::MalformedInput,
                        "JSON: expected ',' or '}' in object",
                    ));
                }
            }
        }
    }

    fn parse_array(&mut self, depth: usize) -> Result<JsonValue> {
        if depth > self.max_depth {
            return Err(LinkError::new(
                ErrorCode::MalformedInput,
                "JSON: maximum nesting depth exceeded",
            ));
        }
        self.pos += 1; // '['
        self.skip_ws();
        let mut items = Vec::new();
        if self.peek() == Some(b']') {
            self.pos += 1;
            return Ok(JsonValue::Array(items));
        }
        loop {
            let val = self.parse_value(depth)?;
            items.push(val);
            self.skip_ws();
            match self.next() {
                Some(b',') => continue,
                Some(b']') => return Ok(JsonValue::Array(items)),
                _ => {
                    return Err(LinkError::new(
                        ErrorCode::MalformedInput,
                        "JSON: expected ',' or ']' in array",
                    ));
                }
            }
        }
    }

    fn parse_string(&mut self) -> Result<String> {
        self.pos += 1; // opening '"'
        let mut out = String::new();
        loop {
            let start = self.pos;
            while self.pos < self.bytes.len() {
                let b = self.bytes[self.pos];
                if b == b'"' || b == b'\\' {
                    break;
                }
                if b < 0x20 {
                    return Err(LinkError::new(
                        ErrorCode::MalformedInput,
                        "JSON: unescaped control character in string",
                    ));
                }
                self.pos += 1;
            }
            if self.pos > start {
                let chunk = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|_| {
                    LinkError::new(ErrorCode::MalformedInput, "JSON: invalid UTF-8 in string")
                })?;
                out.push_str(chunk);
            }
            match self.next() {
                Some(b'"') => return Ok(out),
                Some(b'\\') => {
                    let esc = self.next().ok_or_else(|| {
                        LinkError::new(ErrorCode::MalformedInput, "JSON: truncated escape")
                    })?;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let u1 = self.parse_hex4()?;
                            if (0xD800..=0xDBFF).contains(&u1) {
                                // Must be followed by a valid low surrogate \uDC00..\uDFFF.
                                if self.next() != Some(b'\\') || self.next() != Some(b'u') {
                                    return Err(LinkError::new(
                                        ErrorCode::MalformedInput,
                                        "JSON: lone high UTF-16 surrogate rejected",
                                    ));
                                }
                                let u2 = self.parse_hex4()?;
                                if !(0xDC00..=0xDFFF).contains(&u2) {
                                    return Err(LinkError::new(
                                        ErrorCode::MalformedInput,
                                        "JSON: invalid low UTF-16 surrogate",
                                    ));
                                }
                                let cp = 0x10000
                                    + (((u32::from(u1) - 0xD800) << 10)
                                        | (u32::from(u2) - 0xDC00));
                                let ch = char::from_u32(cp).ok_or_else(|| {
                                    LinkError::new(
                                        ErrorCode::MalformedInput,
                                        "JSON: invalid Unicode scalar value",
                                    )
                                })?;
                                out.push(ch);
                            } else if (0xDC00..=0xDFFF).contains(&u1) {
                                return Err(LinkError::new(
                                    ErrorCode::MalformedInput,
                                    "JSON: lone low UTF-16 surrogate rejected",
                                ));
                            } else {
                                let ch = char::from_u32(u32::from(u1)).ok_or_else(|| {
                                    LinkError::new(
                                        ErrorCode::MalformedInput,
                                        "JSON: invalid Unicode code point",
                                    )
                                })?;
                                out.push(ch);
                            }
                        }
                        _ => {
                            return Err(LinkError::new(
                                ErrorCode::MalformedInput,
                                "JSON: invalid escape sequence",
                            ));
                        }
                    }
                }
                _ => {
                    return Err(LinkError::new(
                        ErrorCode::MalformedInput,
                        "JSON: unterminated string",
                    ));
                }
            }
        }
    }

    fn parse_hex4(&mut self) -> Result<u16> {
        let slice = self.bytes.get(self.pos..self.pos + 4).ok_or_else(|| {
            LinkError::new(ErrorCode::MalformedInput, "JSON: truncated \\u escape")
        })?;
        self.pos += 4;
        let mut val: u16 = 0;
        for &b in slice {
            let d = match b {
                b'0'..=b'9' => u16::from(b - b'0'),
                b'a'..=b'f' => u16::from(b - b'a' + 10),
                b'A'..=b'F' => u16::from(b - b'A' + 10),
                _ => {
                    return Err(LinkError::new(
                        ErrorCode::MalformedInput,
                        "JSON: invalid hex digit in \\u escape",
                    ));
                }
            };
            val = (val << 4) | d;
        }
        Ok(val)
    }

    fn parse_number(&mut self) -> Result<JsonValue> {
        let start = self.pos;
        let neg = if self.peek() == Some(b'-') {
            self.pos += 1;
            true
        } else {
            false
        };
        match self.next() {
            Some(b'0') => {
                if matches!(self.peek(), Some(b'0'..=b'9')) {
                    return Err(LinkError::new(
                        ErrorCode::MalformedInput,
                        "JSON: leading zero in number rejected",
                    ));
                }
            }
            Some(b'1'..=b'9') => {
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => {
                return Err(LinkError::new(
                    ErrorCode::MalformedInput,
                    "JSON: invalid number",
                ));
            }
        }
        let mut is_float = false;
        if self.peek() == Some(b'.') {
            is_float = true;
            self.pos += 1;
            if !matches!(self.next(), Some(b'0'..=b'9')) {
                return Err(LinkError::new(
                    ErrorCode::MalformedInput,
                    "JSON: expected digit after decimal point",
                ));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            is_float = true;
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.next(), Some(b'0'..=b'9')) {
                return Err(LinkError::new(
                    ErrorCode::MalformedInput,
                    "JSON: expected digit in exponent",
                ));
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        let raw = std::str::from_utf8(&self.bytes[start..self.pos])
            .map_err(|_| LinkError::new(ErrorCode::MalformedInput, "JSON: invalid number bytes"))?;
        if !is_float {
            if neg {
                if raw == "-0" {
                    return Ok(JsonValue::Float(-0.0));
                }
                if let Ok(i) = raw.parse::<i64>() {
                    return Ok(JsonValue::Int(i));
                }
            } else if let Ok(u) = raw.parse::<u64>() {
                return Ok(JsonValue::Uint(u));
            }
        }
        let f = raw
            .parse::<f64>()
            .map_err(|_| LinkError::new(ErrorCode::MalformedInput, "JSON: number parse error"))?;
        if !f.is_finite() {
            return Err(LinkError::new(
                ErrorCode::MalformedInput,
                "JSON: non-finite number rejected",
            ));
        }
        Ok(JsonValue::Float(f))
    }
}
