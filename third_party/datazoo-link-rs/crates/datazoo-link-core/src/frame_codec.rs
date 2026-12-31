use std::collections::{BTreeMap, VecDeque};

use crate::assertion::is_valid_channel_name;
use crate::encoding::b64std_decode;
use crate::errors::{ErrorCode, LinkError, Result};
use crate::strict_json::{
    is_security_relevant_unknown_field, json_value_within_depth, parse_strict_json, JsonValue,
    MAX_JSON_NESTING_DEPTH,
};

pub const PROTO_VERSION: &str = "datazoo-link/1";
pub const SUBPROTOCOL: &str = "datazoo-link.v1";
pub const MAX_FRAME_RAW_BYTES: usize = 256 << 10; // 256 KiB payload per chunk
pub const DEFAULT_INITIAL_WINDOW_BYTES: usize = 512 << 10; // 512 KiB per stream credit
pub const DEFAULT_MAX_WINDOW_BYTES: usize = 16 << 20; // 16 MiB hard window cap
pub const DEFAULT_MAX_OOB_QUEUE_SIZE: usize = 1024;
pub const DEFAULT_MAX_DATA_QUEUE_SIZE: usize = 256;
pub const MAX_STREAM_TRACKER_ENTRIES: usize = 4096;
pub const MAX_REQUEST_TOTAL_BYTES: usize = 4 << 20;
pub const MAX_RESPONSE_TOTAL_BYTES: usize = 64 << 20;

const MAX_FRAME_B64_LEN: usize = MAX_FRAME_RAW_BYTES.div_ceil(3) * 4;
const MAX_WIRE_FRAME_BYTES: usize = MAX_FRAME_B64_LEN + (64 << 10);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FrameType {
    Hello,
    Challenge,
    Proof,
    Ready,
    Catalog,
    Req,
    Chunk,
    Window,
    Event,
    Res,
    Cancel,
    CancelAck,
    Approval,
    TrustUpdate,
    Ping,
    Pong,
    Goaway,
}

impl FrameType {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Hello => "hello",
            Self::Challenge => "challenge",
            Self::Proof => "proof",
            Self::Ready => "ready",
            Self::Catalog => "catalog",
            Self::Req => "req",
            Self::Chunk => "chunk",
            Self::Window => "window",
            Self::Event => "event",
            Self::Res => "res",
            Self::Cancel => "cancel",
            Self::CancelAck => "cancel_ack",
            Self::Approval => "approval",
            Self::TrustUpdate => "trust_update",
            Self::Ping => "ping",
            Self::Pong => "pong",
            Self::Goaway => "goaway",
        }
    }

    pub fn from_wire(name: &str) -> Option<Self> {
        match name {
            "hello" => Some(Self::Hello),
            "challenge" => Some(Self::Challenge),
            "proof" => Some(Self::Proof),
            "ready" => Some(Self::Ready),
            "catalog" => Some(Self::Catalog),
            "req" => Some(Self::Req),
            "chunk" => Some(Self::Chunk),
            "window" => Some(Self::Window),
            "event" => Some(Self::Event),
            "res" => Some(Self::Res),
            "cancel" => Some(Self::Cancel),
            "cancel_ack" => Some(Self::CancelAck),
            "approval" => Some(Self::Approval),
            "trust_update" => Some(Self::TrustUpdate),
            "ping" => Some(Self::Ping),
            "pong" => Some(Self::Pong),
            "goaway" => Some(Self::Goaway),
            _ => None,
        }
    }

    pub const fn is_control(self) -> bool {
        matches!(
            self,
            Self::Hello
                | Self::Challenge
                | Self::Proof
                | Self::Ready
                | Self::Catalog
                | Self::Approval
                | Self::TrustUpdate
                | Self::Ping
                | Self::Pong
                | Self::Goaway
        )
    }

    pub const fn is_oob_priority(self) -> bool {
        matches!(
            self,
            Self::Cancel | Self::CancelAck | Self::Ping | Self::Pong | Self::Goaway
        )
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Frame {
    pub frame_type: FrameType,
    pub stream_id: u64,
    pub seq: u32,
    pub eof: bool,
    pub credit_bytes: u32,

    // Control & handshake fields
    pub id: String,
    pub proto: String,
    pub outpost_id: String,
    pub tenant_id: String,
    pub outpost_version: String,
    pub link_session_id: String,
    pub gw_version: String,
    pub shard_id: String,
    pub min_gw_proto: u32,
    pub max_conn_s: i64,
    pub heartbeat_s: i64,
    pub reconnect_before_s: i64,
    pub enrollment_gen: u64,
    pub bundle_version: u64,
    pub nonce_c: String,
    pub nonce_g: String,
    pub sig: String,
    pub reason: String,
    pub token: String,
    pub bundle_jwt: String,
    pub caps: Vec<String>,
    pub deadline_ms: i64,
    pub retry_after_ms: i64,
    pub ts_ms: i64,

    // Stream request/response fields
    pub channel: String,
    pub method: String,
    pub path: String,
    pub headers: BTreeMap<String, String>,
    pub http_status: u16,
    pub assertion: String,
    pub payload_b64: String,
    pub event_kind: String,
    pub cancel_state: String,
    pub catalog_hash: String,
    pub policy_fp: String,
    pub sap_sid: String,
    pub sap_client: String,
    pub catalog: Option<serde_json::Value>,
    pub meta: Option<serde_json::Value>,
}

impl Frame {
    pub fn new(frame_type: FrameType) -> Self {
        Self {
            frame_type,
            stream_id: 0,
            seq: 0,
            eof: false,
            credit_bytes: 0,
            id: String::new(),
            proto: String::new(),
            outpost_id: String::new(),
            tenant_id: String::new(),
            outpost_version: String::new(),
            link_session_id: String::new(),
            gw_version: String::new(),
            shard_id: String::new(),
            min_gw_proto: 0,
            max_conn_s: 0,
            heartbeat_s: 0,
            reconnect_before_s: 0,
            enrollment_gen: 0,
            bundle_version: 0,
            nonce_c: String::new(),
            nonce_g: String::new(),
            sig: String::new(),
            reason: String::new(),
            token: String::new(),
            bundle_jwt: String::new(),
            caps: Vec::new(),
            deadline_ms: 0,
            retry_after_ms: 0,
            ts_ms: 0,
            channel: String::new(),
            method: String::new(),
            path: String::new(),
            headers: BTreeMap::new(),
            http_status: 0,
            assertion: String::new(),
            payload_b64: String::new(),
            event_kind: String::new(),
            cancel_state: String::new(),
            catalog_hash: String::new(),
            policy_fp: String::new(),
            sap_sid: String::new(),
            sap_client: String::new(),
            catalog: None,
            meta: None,
        }
    }
}

fn is_closed_code_token(s: &str) -> bool {
    s.len() <= 64
        && s.bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.'))
}

fn validate_meta_allowlist(meta: Option<&JsonValue>) -> bool {
    let Some(m) = meta else {
        return true;
    };
    if matches!(m, JsonValue::Null) {
        return true;
    }
    let Some(obj) = m.as_object() else {
        return false;
    };
    for (k, v) in obj {
        match k.as_str() {
            "gw_code" | "error_code" => match v.as_str() {
                Some(s) if is_closed_code_token(s) => {}
                _ => return false,
            },
            "row_count" | "duration_ms" => match v.as_i64_exact() {
                Some(n) if n >= 0 => {}
                _ => return false,
            },
            _ => return false,
        }
    }
    true
}

fn validate_invariants(
    f: &Frame,
    meta_json: Option<&JsonValue>,
    catalog_json: Option<&JsonValue>,
    allow_even_req: bool,
) -> Result<()> {
    if !f.payload_b64.is_empty() {
        if f.payload_b64.len() > MAX_FRAME_B64_LEN {
            return Err(LinkError::new(
                ErrorCode::PayloadTooLarge,
                "frame raw payload exceeds 256 KiB limit",
            ));
        }
        let raw = b64std_decode(&f.payload_b64).map_err(|_| {
            LinkError::new(ErrorCode::ProtocolViolation, "invalid payload base64")
        })?;
        if raw.len() > MAX_FRAME_RAW_BYTES {
            return Err(LinkError::new(
                ErrorCode::PayloadTooLarge,
                "frame raw payload exceeds 256 KiB limit",
            ));
        }
    }
    if !validate_meta_allowlist(meta_json) {
        return Err(LinkError::new(
            ErrorCode::ProtocolViolation,
            "meta contains disallowed key or invalid type",
        ));
    }
    if let Some(cat) = catalog_json {
        if !matches!(cat, JsonValue::Null)
            && !json_value_within_depth(cat, MAX_JSON_NESTING_DEPTH.saturating_sub(1))
        {
            return Err(LinkError::new(
                ErrorCode::ProtocolViolation,
                "catalog exceeds maximum nesting depth",
            ));
        }
    }
    if f.http_status != 0 && !(100..=599).contains(&f.http_status) {
        return Err(LinkError::new(
            ErrorCode::ProtocolViolation,
            "http_status out of valid range 100..599",
        ));
    }
    if !f.channel.is_empty() && !is_valid_channel_name(&f.channel) {
        return Err(LinkError::new(
            ErrorCode::ProtocolViolation,
            "invalid channel name",
        ));
    }
    if f.frame_type.is_control() && f.stream_id != 0 {
        return Err(LinkError::new(
            ErrorCode::ProtocolViolation,
            "control frame must have stream_id == 0",
        ));
    }
    match f.frame_type {
        FrameType::Req => {
            if f.stream_id == 0 || (!allow_even_req && f.stream_id.is_multiple_of(2)) {
                return Err(LinkError::new(
                    ErrorCode::ProtocolViolation,
                    if allow_even_req {
                        "req stream_id must be non-zero"
                    } else {
                        "req stream_id must be odd and non-zero"
                    },
                ));
            }
            if f.seq != 0 {
                return Err(LinkError::new(
                    ErrorCode::ProtocolViolation,
                    "req frame must have seq == 0",
                ));
            }
        }
        FrameType::Chunk
        | FrameType::Event
        | FrameType::Res
        | FrameType::Cancel
        | FrameType::CancelAck => {
            if f.stream_id == 0 {
                return Err(LinkError::new(
                    ErrorCode::ProtocolViolation,
                    "stream frame must have non-zero stream_id",
                ));
            }
        }
        FrameType::Window => {
            if f.stream_id == 0 {
                return Err(LinkError::new(
                    ErrorCode::ProtocolViolation,
                    "window frame must have non-zero stream_id",
                ));
            }
            if f.credit_bytes == 0 {
                return Err(LinkError::new(
                    ErrorCode::ProtocolViolation,
                    "window frame must have credit_bytes > 0",
                ));
            }
        }
        _ => {}
    }
    Ok(())
}

#[derive(Debug, Default, Clone, Copy)]
pub struct FrameCodec;

impl FrameCodec {
    pub fn encode(f: &Frame) -> Result<String> {
        Self::encode_with_options(f, false)
    }

    /// Encodes a Frame with optional `allow_even_req` for OP-initiated even-numbered streams.
    pub fn encode_with_options(f: &Frame, allow_even_req: bool) -> Result<String> {
        let meta_j = f.meta.as_ref().map(JsonValue::from_serde_json);
        let cat_j = f.catalog.as_ref().map(JsonValue::from_serde_json);
        validate_invariants(f, meta_j.as_ref(), cat_j.as_ref(), allow_even_req)?;

        let mut m = serde_json::Map::new();
        m.insert(
            "t".to_owned(),
            serde_json::Value::String(f.frame_type.as_str().to_owned()),
        );
        if f.stream_id != 0 {
            m.insert("stream_id".to_owned(), f.stream_id.into());
        }
        if f.seq != 0 || f.frame_type == FrameType::Req {
            m.insert("seq".to_owned(), f.seq.into());
        }
        if f.eof {
            m.insert("eof".to_owned(), serde_json::Value::Bool(true));
        }
        if f.credit_bytes != 0 {
            m.insert("credit_bytes".to_owned(), f.credit_bytes.into());
        }
        fn put_s(m: &mut serde_json::Map<String, serde_json::Value>, k: &str, v: &str) {
            if !v.is_empty() {
                m.insert(k.to_owned(), serde_json::Value::String(v.to_owned()));
            }
        }
        put_s(&mut m, "id", &f.id);
        put_s(&mut m, "proto", &f.proto);
        put_s(&mut m, "outpost_id", &f.outpost_id);
        put_s(&mut m, "tenant_id", &f.tenant_id);
        put_s(&mut m, "outpost_version", &f.outpost_version);
        put_s(&mut m, "link_session_id", &f.link_session_id);
        put_s(&mut m, "gw_version", &f.gw_version);
        put_s(&mut m, "shard_id", &f.shard_id);
        if f.min_gw_proto != 0 {
            m.insert("min_gw_proto".to_owned(), f.min_gw_proto.into());
        }
        if f.max_conn_s != 0 {
            m.insert("max_conn_s".to_owned(), f.max_conn_s.into());
        }
        if f.heartbeat_s != 0 {
            m.insert("heartbeat_s".to_owned(), f.heartbeat_s.into());
        }
        if f.reconnect_before_s != 0 {
            m.insert("reconnect_before_s".to_owned(), f.reconnect_before_s.into());
        }
        if f.enrollment_gen != 0 {
            m.insert("enrollment_gen".to_owned(), f.enrollment_gen.into());
        }
        if f.bundle_version != 0 {
            m.insert("bundle_version".to_owned(), f.bundle_version.into());
        }
        put_s(&mut m, "nonce_c", &f.nonce_c);
        put_s(&mut m, "nonce_g", &f.nonce_g);
        put_s(&mut m, "sig", &f.sig);
        put_s(&mut m, "reason", &f.reason);
        put_s(&mut m, "token", &f.token);
        put_s(&mut m, "bundle_jwt", &f.bundle_jwt);
        if !f.caps.is_empty() {
            m.insert(
                "caps".to_owned(),
                serde_json::Value::Array(
                    f.caps
                        .iter()
                        .cloned()
                        .map(serde_json::Value::String)
                        .collect(),
                ),
            );
        }
        if f.deadline_ms != 0 {
            m.insert("deadline_ms".to_owned(), f.deadline_ms.into());
        }
        if f.retry_after_ms != 0 {
            m.insert("retry_after_ms".to_owned(), f.retry_after_ms.into());
        }
        if f.ts_ms != 0 {
            m.insert("ts_ms".to_owned(), f.ts_ms.into());
        }
        put_s(&mut m, "channel", &f.channel);
        put_s(&mut m, "method", &f.method);
        put_s(&mut m, "path", &f.path);
        if !f.headers.is_empty() {
            let mut hm = serde_json::Map::new();
            for (k, v) in &f.headers {
                hm.insert(k.clone(), serde_json::Value::String(v.clone()));
            }
            m.insert("headers".to_owned(), serde_json::Value::Object(hm));
        }
        if f.http_status != 0 {
            m.insert("status".to_owned(), f.http_status.into());
        }
        put_s(&mut m, "assertion", &f.assertion);
        if !f.payload_b64.is_empty() {
            let key = if f.frame_type == FrameType::Chunk {
                "data_b64"
            } else {
                "body_b64"
            };
            m.insert(
                key.to_owned(),
                serde_json::Value::String(f.payload_b64.clone()),
            );
        }
        put_s(&mut m, "kind", &f.event_kind);
        put_s(&mut m, "state", &f.cancel_state);
        put_s(&mut m, "catalog_hash", &f.catalog_hash);
        put_s(&mut m, "policy_fp", &f.policy_fp);
        put_s(&mut m, "sap_sid", &f.sap_sid);
        put_s(&mut m, "sap_client", &f.sap_client);
        if let Some(ref c) = f.catalog {
            m.insert("catalog".to_owned(), c.clone());
        }
        if let Some(ref mt) = f.meta {
            m.insert("meta".to_owned(), mt.clone());
        }

        let wire = serde_json::to_string(&serde_json::Value::Object(m))
            .map_err(|_| LinkError::new(ErrorCode::InternalError, "frame serialize failed"))?;
        if wire.len() > MAX_WIRE_FRAME_BYTES {
            return Err(LinkError::new(
                ErrorCode::PayloadTooLarge,
                "encoded frame exceeds maximum wire size",
            ));
        }
        Ok(wire)
    }

    pub fn decode(wire_text: &str) -> Result<Frame> {
        Self::decode_with_options(wire_text, false)
    }

    /// Decodes a Frame with optional `allow_even_req` for OP-initiated even-numbered streams.
    pub fn decode_with_options(wire_text: &str, allow_even_req: bool) -> Result<Frame> {
        if wire_text.len() > MAX_WIRE_FRAME_BYTES {
            return Err(LinkError::new(
                ErrorCode::PayloadTooLarge,
                "wire frame exceeds maximum size",
            ));
        }
        let parsed = parse_strict_json(wire_text.as_bytes())?;
        let JsonValue::Object(j) = parsed else {
            return Err(LinkError::new(
                ErrorCode::ProtocolViolation,
                "wire frame must be a JSON object",
            ));
        };

        const KNOWN: &[&str] = &[
            "t", "stream_id", "seq", "eof", "credit_bytes", "id", "proto", "outpost_id",
            "tenant_id", "outpost_version", "link_session_id", "gw_version", "shard_id",
            "min_gw_proto", "max_conn_s", "heartbeat_s", "reconnect_before_s", "enrollment_gen",
            "bundle_version", "nonce_c", "nonce_g", "sig", "reason", "token", "bundle_jwt",
            "caps", "deadline_ms", "retry_after_ms", "ts_ms", "channel", "method", "path",
            "headers", "status", "assertion", "data_b64", "body_b64", "kind", "state",
            "catalog_hash", "policy_fp", "sap_sid", "sap_client", "catalog", "meta",
        ];
        for k in j.keys() {
            if !KNOWN.contains(&k.as_str()) && is_security_relevant_unknown_field(k) {
                return Err(LinkError::new(
                    ErrorCode::ProtocolViolation,
                    format!("frame: unsupported security-relevant field {k}"),
                ));
            }
        }

        let t_str = j.get("t").and_then(JsonValue::as_str).ok_or_else(|| {
            LinkError::new(ErrorCode::ProtocolViolation, "frame: missing 't' string")
        })?;
        let frame_type = FrameType::from_wire(t_str).ok_or_else(|| {
            LinkError::new(ErrorCode::ProtocolViolation, "frame: unknown frame type")
        })?;

        let mut f = Frame::new(frame_type);

        let get_s = |k: &str| -> Result<String> {
            match j.get(k) {
                None => Ok(String::new()),
                Some(JsonValue::String(s)) => Ok(s.clone()),
                Some(_) => Err(LinkError::new(
                    ErrorCode::ProtocolViolation,
                    format!("frame: field '{k}' must be a string"),
                )),
            }
        };
        let get_u64 = |k: &str| -> Result<u64> {
            match j.get(k) {
                None => Ok(0),
                Some(v) => v.as_u64_exact().ok_or_else(|| {
                    LinkError::new(
                        ErrorCode::ProtocolViolation,
                        format!("frame: field '{k}' must be a non-negative integer"),
                    )
                }),
            }
        };
        let get_u32 = |k: &str| -> Result<u32> {
            let v = get_u64(k)?;
            u32::try_from(v).map_err(|_| {
                LinkError::new(
                    ErrorCode::ProtocolViolation,
                    format!("frame: field '{k}' overflows u32"),
                )
            })
        };
        let get_i64 = |k: &str| -> Result<i64> {
            match j.get(k) {
                None => Ok(0),
                Some(v) => v.as_i64_exact().ok_or_else(|| {
                    LinkError::new(
                        ErrorCode::ProtocolViolation,
                        format!("frame: field '{k}' must be an integer"),
                    )
                }),
            }
        };

        f.stream_id = get_u64("stream_id")?;
        f.seq = get_u32("seq")?;
        f.credit_bytes = get_u32("credit_bytes")?;
        if let Some(ev) = j.get("eof") {
            f.eof = ev.as_bool().ok_or_else(|| {
                LinkError::new(ErrorCode::ProtocolViolation, "frame: 'eof' must be bool")
            })?;
        }

        f.id = get_s("id")?;
        f.proto = get_s("proto")?;
        f.outpost_id = get_s("outpost_id")?;
        f.tenant_id = get_s("tenant_id")?;
        f.outpost_version = get_s("outpost_version")?;
        f.link_session_id = get_s("link_session_id")?;
        f.gw_version = get_s("gw_version")?;
        f.shard_id = get_s("shard_id")?;
        f.min_gw_proto = get_u32("min_gw_proto")?;
        f.max_conn_s = get_i64("max_conn_s")?;
        f.heartbeat_s = get_i64("heartbeat_s")?;
        f.reconnect_before_s = get_i64("reconnect_before_s")?;
        f.enrollment_gen = get_u64("enrollment_gen")?;
        f.bundle_version = get_u64("bundle_version")?;
        f.nonce_c = get_s("nonce_c")?;
        f.nonce_g = get_s("nonce_g")?;
        f.sig = get_s("sig")?;
        f.reason = get_s("reason")?;
        f.token = get_s("token")?;
        f.bundle_jwt = get_s("bundle_jwt")?;
        f.deadline_ms = get_i64("deadline_ms")?;
        f.retry_after_ms = get_i64("retry_after_ms")?;
        f.ts_ms = get_i64("ts_ms")?;
        f.channel = get_s("channel")?;
        f.method = get_s("method")?;
        f.path = get_s("path")?;
        f.assertion = get_s("assertion")?;
        f.event_kind = get_s("kind")?;
        f.cancel_state = get_s("state")?;
        f.catalog_hash = get_s("catalog_hash")?;
        f.policy_fp = get_s("policy_fp")?;
        f.sap_sid = get_s("sap_sid")?;
        f.sap_client = get_s("sap_client")?;

        if let Some(cv) = j.get("caps") {
            let arr = cv.as_array().ok_or_else(|| {
                LinkError::new(ErrorCode::ProtocolViolation, "frame: 'caps' must be array")
            })?;
            for item in arr {
                let s = item.as_str().ok_or_else(|| {
                    LinkError::new(
                        ErrorCode::ProtocolViolation,
                        "frame: 'caps' entries must be strings",
                    )
                })?;
                f.caps.push(s.to_owned());
            }
        }

        if let Some(hv) = j.get("headers") {
            let obj = hv.as_object().ok_or_else(|| {
                LinkError::new(
                    ErrorCode::ProtocolViolation,
                    "frame: 'headers' must be object",
                )
            })?;
            for (k, v) in obj {
                let s = v.as_str().ok_or_else(|| {
                    LinkError::new(
                        ErrorCode::ProtocolViolation,
                        "frame: header values must be strings",
                    )
                })?;
                f.headers.insert(k.clone(), s.to_owned());
            }
        }

        if let Some(sv) = j.get("status") {
            let st = sv.as_i64_exact().ok_or_else(|| {
                LinkError::new(
                    ErrorCode::ProtocolViolation,
                    "frame: 'status' must be integer",
                )
            })?;
            if !(100..=599).contains(&st) {
                return Err(LinkError::new(
                    ErrorCode::ProtocolViolation,
                    "frame: http status out of range 100..599",
                ));
            }
            f.http_status = st as u16;
        }

        let has_data = j.contains_key("data_b64");
        let has_body = j.contains_key("body_b64");
        if has_data && has_body {
            return Err(LinkError::new(
                ErrorCode::ProtocolViolation,
                "frame: cannot contain both data_b64 and body_b64",
            ));
        }
        if frame_type == FrameType::Chunk {
            if has_body {
                return Err(LinkError::new(
                    ErrorCode::ProtocolViolation,
                    "frame: chunk must use data_b64, not body_b64",
                ));
            }
            f.payload_b64 = get_s("data_b64")?;
        } else {
            if has_data {
                return Err(LinkError::new(
                    ErrorCode::ProtocolViolation,
                    "frame: non-chunk frame must use body_b64, not data_b64",
                ));
            }
            f.payload_b64 = get_s("body_b64")?;
        }

        let meta_ref = j.get("meta");
        let cat_ref = j.get("catalog");
        validate_invariants(&f, meta_ref, cat_ref, allow_even_req)?;

        if let Some(mt) = meta_ref {
            f.meta = Some(mt.to_serde_json());
        }
        if let Some(cat) = cat_ref {
            f.catalog = Some(cat.to_serde_json());
        }

        Ok(f)
    }
}

/// Tracks per-stream strictly monotonic sequence numbers (first seq must be 0, then +1),
/// bounded by `max_entries` (default `4096`).
#[derive(Debug, Clone)]
pub struct StreamSequenceTracker {
    max_entries: usize,
    next_seq: BTreeMap<u64, u32>,
}

impl Default for StreamSequenceTracker {
    fn default() -> Self {
        Self::new(MAX_STREAM_TRACKER_ENTRIES)
    }
}

impl StreamSequenceTracker {
    pub fn new(max_entries: usize) -> Self {
        Self {
            max_entries,
            next_seq: BTreeMap::new(),
        }
    }

    pub fn accept(&mut self, stream_id: u64, seq: u32) -> bool {
        match self.next_seq.get_mut(&stream_id) {
            None => {
                if seq != 0 || self.next_seq.len() >= self.max_entries {
                    return false;
                }
                self.next_seq.insert(stream_id, 1);
                true
            }
            Some(expected) => {
                if seq != *expected || *expected == u32::MAX {
                    return false;
                }
                *expected += 1;
                true
            }
        }
    }

    pub fn erase(&mut self, stream_id: u64) {
        self.next_seq.remove(&stream_id);
    }

    pub fn clear(&mut self) {
        self.next_seq.clear();
    }

    pub fn len(&self) -> usize {
        self.next_seq.len()
    }

    pub fn is_empty(&self) -> bool {
        self.next_seq.is_empty()
    }

    pub fn expected_next(&self, stream_id: u64) -> Option<u32> {
        self.next_seq.get(&stream_id).copied()
    }
}

/// Credit-based flow-control window for one stream direction, hard-capped at `max_window_bytes` (default `16 MiB`).
#[derive(Debug, Clone)]
pub struct StreamFlowWindow {
    max_window: usize,
    remaining: usize,
}

impl Default for StreamFlowWindow {
    fn default() -> Self {
        Self::new(DEFAULT_INITIAL_WINDOW_BYTES, DEFAULT_MAX_WINDOW_BYTES)
    }
}

impl StreamFlowWindow {
    pub fn new(initial_bytes: usize, max_window_bytes: usize) -> Self {
        let max_window = if max_window_bytes > 0 {
            max_window_bytes
        } else {
            DEFAULT_MAX_WINDOW_BYTES
        };
        Self {
            max_window,
            remaining: initial_bytes.min(max_window),
        }
    }

    pub fn can_send(&self, payload_bytes: usize) -> bool {
        payload_bytes <= self.remaining
    }

    pub fn consume(&mut self, payload_bytes: usize) -> bool {
        if payload_bytes > self.remaining {
            return false;
        }
        self.remaining -= payload_bytes;
        true
    }

    pub fn grant(&mut self, credit_bytes: usize) {
        self.remaining = self.remaining.saturating_add(credit_bytes).min(self.max_window);
    }

    pub fn remaining(&self) -> usize {
        self.remaining
    }

    pub fn max_window(&self) -> usize {
        self.max_window
    }
}

/// Bounded dual-lane frame queue guaranteeing OOB control frames (`cancel`, `cancel_ack`,
/// `ping`, `pong`, `goaway`) ALWAYS overtake queued data/chunk frames without unbounded growth.
#[derive(Debug, Clone)]
pub struct OutOfBandFrameQueue {
    max_oob: usize,
    max_data: usize,
    oob: VecDeque<Frame>,
    data: VecDeque<Frame>,
}

impl Default for OutOfBandFrameQueue {
    fn default() -> Self {
        Self::new(DEFAULT_MAX_OOB_QUEUE_SIZE, DEFAULT_MAX_DATA_QUEUE_SIZE)
    }
}

impl OutOfBandFrameQueue {
    pub fn new(max_oob: usize, max_data: usize) -> Self {
        Self {
            max_oob,
            max_data,
            oob: VecDeque::new(),
            data: VecDeque::new(),
        }
    }

    pub fn push(&mut self, frame: Frame) -> bool {
        if frame.frame_type.is_oob_priority() {
            if self.oob.len() >= self.max_oob {
                return false;
            }
            self.oob.push_back(frame);
            true
        } else {
            if self.data.len() >= self.max_data {
                return false;
            }
            self.data.push_back(frame);
            true
        }
    }

    pub fn pop(&mut self) -> Option<Frame> {
        self.oob.pop_front().or_else(|| self.data.pop_front())
    }

    pub fn clear(&mut self) {
        self.oob.clear();
        self.data.clear();
    }

    pub fn is_empty(&self) -> bool {
        self.oob.is_empty() && self.data.is_empty()
    }

    pub fn len(&self) -> usize {
        self.oob.len() + self.data.len()
    }

    pub fn oob_len(&self) -> usize {
        self.oob.len()
    }

    pub fn data_len(&self) -> usize {
        self.data.len()
    }
}
