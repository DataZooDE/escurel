use std::fmt;

/// Closed enum of `EPL-*` and `GW-*` error codes emitted by `datazoo-link-core`.
/// Error messages MUST NEVER echo credentials, tokens, secrets, or payloads.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ErrorCode {
    Ok,

    // General / protocol
    InvalidArgument,
    MalformedInput,
    PayloadTooLarge,
    ProtocolViolation,
    IoError,
    InternalError,

    // Crypto & JWS
    CryptoFailure,
    JwsMalformed,
    JwsBadAlg,
    JwsBadTyp,
    JwsBadSignature,
    JwsUnknownKid,

    // Trust bundle rotation
    TrustInvalid,
    TrustRollback,
    TrustExpired,
    TrustTenantMismatch,
    TrustIssuerMismatch,
    TrustEmptyKeys,

    // Call assertions (datazoo-link+jwt)
    AuthInvalid,
    AuthWrongIssuer,
    AuthWrongTenant,
    AuthWrongAudience,
    AuthBadLifetime,
    AuthClockSkew,
    AuthExpired,
    AuthMissingJti,
    AuthReplay,
    AuthArgsMismatch,
    AuthMissingSub,
    AuthChannelMismatch,

    // Four-eyes approvals (datazoo-link-approval+jwt v2) & solo confirm
    ApprovalInvalid,
    ApprovalSelfApproved,
    ApprovalExpired,
    ApprovalBadLifetime,
    ApprovalArgsMismatch,
    ApprovalPolicyMismatch,
    ApprovalWrongAudience,
    ApprovalWrongSite,
    ApprovalWrongTool,
    ApprovalReplay,

    // Proxy & transport
    ProxyInvalid,
    ProxyConnectFailed,
    ProxyAuthRefused,
    ProxyWpadDenied,
    ProxyTimeout,
    HttpTransport,
    WsConnectFailed,
    WsClosed,

    // Quack wire
    QuackMalformed,
    QuackWriteRefused,
    QuackExpired,
    QuackCapExceeded,
}

impl ErrorCode {
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Ok => "EPL-OK",
            Self::InvalidArgument => "EPL-INVALID-ARGUMENT",
            Self::MalformedInput => "EPL-MALFORMED-INPUT",
            Self::PayloadTooLarge => "EPL-PAYLOAD-TOO-LARGE",
            Self::ProtocolViolation => "EPL-PROTOCOL-VIOLATION",
            Self::IoError => "EPL-IO-ERROR",
            Self::InternalError => "EPL-INTERNAL-ERROR",

            Self::CryptoFailure => "EPL-CRYPTO-FAILURE",
            Self::JwsMalformed => "EPL-JWS-MALFORMED",
            Self::JwsBadAlg => "EPL-JWS-BAD-ALG",
            Self::JwsBadTyp => "EPL-JWS-BAD-TYP",
            Self::JwsBadSignature => "EPL-JWS-BAD-SIGNATURE",
            Self::JwsUnknownKid => "EPL-JWS-UNKNOWN-KID",

            Self::TrustInvalid => "EPL-TRUST-INVALID",
            Self::TrustRollback => "EPL-TRUST-ROLLBACK",
            Self::TrustExpired => "EPL-TRUST-EXPIRED",
            Self::TrustTenantMismatch => "EPL-TRUST-TENANT-MISMATCH",
            Self::TrustIssuerMismatch => "EPL-TRUST-ISSUER-MISMATCH",
            Self::TrustEmptyKeys => "EPL-TRUST-EMPTY-KEYS",

            Self::AuthInvalid => "EPL-AUTH-INVALID",
            Self::AuthWrongIssuer => "EPL-AUTH-WRONG-ISSUER",
            Self::AuthWrongTenant => "EPL-AUTH-WRONG-TENANT",
            Self::AuthWrongAudience => "EPL-AUTH-WRONG-AUDIENCE",
            Self::AuthBadLifetime => "EPL-AUTH-BAD-LIFETIME",
            Self::AuthClockSkew => "EPL-AUTH-CLOCK-SKEW",
            Self::AuthExpired => "EPL-AUTH-EXPIRED",
            Self::AuthMissingJti => "EPL-AUTH-MISSING-JTI",
            Self::AuthReplay => "EPL-AUTH-REPLAY",
            Self::AuthArgsMismatch => "EPL-AUTH-ARGS-MISMATCH",
            Self::AuthMissingSub => "EPL-AUTH-MISSING-SUB",
            Self::AuthChannelMismatch => "EPL-AUTH-CHANNEL-MISMATCH",

            Self::ApprovalInvalid => "EPL-APPROVAL-INVALID",
            Self::ApprovalSelfApproved => "GW-R003",
            Self::ApprovalExpired => "EPL-APPROVAL-EXPIRED",
            Self::ApprovalBadLifetime => "EPL-APPROVAL-BAD-LIFETIME",
            Self::ApprovalArgsMismatch => "EPL-APPROVAL-ARGS-MISMATCH",
            Self::ApprovalPolicyMismatch => "EPL-APPROVAL-POLICY-MISMATCH",
            Self::ApprovalWrongAudience => "EPL-APPROVAL-WRONG-AUDIENCE",
            Self::ApprovalWrongSite => "EPL-APPROVAL-WRONG-SITE",
            Self::ApprovalWrongTool => "EPL-APPROVAL-WRONG-TOOL",
            Self::ApprovalReplay => "GW-R002",

            Self::ProxyInvalid => "EPL-PROXY-INVALID",
            Self::ProxyConnectFailed => "EPL-PROXY-CONNECT-FAILED",
            Self::ProxyAuthRefused => "EPL-PROXY-AUTH-REFUSED",
            Self::ProxyWpadDenied => "EPL-PROXY-WPAD-DENIED",
            Self::ProxyTimeout => "EPL-PROXY-TIMEOUT",
            Self::HttpTransport => "EPL-HTTP-TRANSPORT",
            Self::WsConnectFailed => "EPL-WS-CONNECT-FAILED",
            Self::WsClosed => "EPL-WS-CLOSED",

            Self::QuackMalformed => "EPL-QUACK-MALFORMED",
            Self::QuackWriteRefused => "EPL-QUACK-WRITE-REFUSED",
            Self::QuackExpired => "EPL-QUACK-EXPIRED",
            Self::QuackCapExceeded => "EPL-QUACK-CAP-EXCEEDED",
        }
    }
}

impl fmt::Display for ErrorCode {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LinkError {
    pub code: ErrorCode,
    pub message: String,
    /// Present for `AuthClockSkew` and `AuthExpired`: `iat - local_now` (> 0 means local clock behind gateway).
    pub offset_s: Option<i64>,
    /// Present for `AuthExpired`: `local_now - exp`.
    pub late_s: Option<i64>,
}

impl LinkError {
    pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
        Self {
            code,
            message: message.into(),
            offset_s: None,
            late_s: None,
        }
    }

    pub fn clock_skew(offset_s: i64, message: impl Into<String>) -> Self {
        Self {
            code: ErrorCode::AuthClockSkew,
            message: message.into(),
            offset_s: Some(offset_s),
            late_s: None,
        }
    }

    pub fn expired(late_s: i64, offset_s: i64, message: impl Into<String>) -> Self {
        Self {
            code: ErrorCode::AuthExpired,
            message: message.into(),
            offset_s: Some(offset_s),
            late_s: Some(late_s),
        }
    }

    pub fn code_str(&self) -> &'static str {
        self.code.as_str()
    }
}

impl fmt::Display for LinkError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code.as_str(), self.message)
    }
}

impl std::error::Error for LinkError {}

pub type Result<T> = std::result::Result<T, LinkError>;

/// Formats a plain-language clock-skew guidance message without widening validity windows.
pub fn format_clock_skew_guidance(offset_s: i64, tolerance_s: i64) -> String {
    if offset_s > 0 {
        format!(
            "your system clock appears to be {offset_s}s behind the gateway (allowed skew: {tolerance_s}s). Sync your system clock (NTP) and try again."
        )
    } else {
        format!(
            "your system clock appears to be {}s ahead of the gateway (allowed skew: {tolerance_s}s). Sync your system clock (NTP) and try again.",
            offset_s.saturating_neg()
        )
    }
}

/// Strips userinfo, query string, and fragment from a URL for safe error messages.
pub fn safe_url_for_error(url: &str) -> String {
    let Some(scheme_end) = url.find("://") else {
        return "<invalid-url>".to_owned();
    };
    let scheme = &url[..scheme_end];
    let mut rest = &url[scheme_end + 3..];
    if let Some(cut) = rest.find(['?', '#']) {
        rest = &rest[..cut];
    }
    let (authority, path) = match rest.find('/') {
        Some(slash) => (&rest[..slash], &rest[slash..]),
        None => (rest, ""),
    };
    let authority = authority
        .rfind('@')
        .map_or(authority, |at| &authority[at + 1..]);
    format!("{scheme}://{authority}{path}")
}
