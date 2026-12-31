#![forbid(unsafe_code)]

pub mod approval_v2;
pub mod assertion;
pub mod clock;
pub mod confirm;
pub mod crypto;
pub mod encoding;
pub mod errors;
pub mod frame_codec;
pub mod jcs;
pub mod jws;
pub mod pairing;
pub mod strict_json;
pub mod tool_grammar;
pub mod trust_bundle;

pub use approval_v2::{
    sign_approval_v2, ApprovalV2Claims, ApprovalV2Verifier, ApprovalV2VerifyContext,
    APPROVAL_V2_TYP, MAX_APPROVAL_LIFETIME_SEC,
};
pub use assertion::{
    compute_mcp_args_sha256, compute_opaque_body_args_sha256, compute_quack_args_sha256,
    default_allowed_channels, is_valid_channel_name, is_valid_workspace_id,
    make_assertion_audience, sign_assertion, sign_assertion_with_channels, AssertionClaims,
    AssertionVerifier, AssertionVerifyContext, ASSERTION_EXPIRY_LEEWAY_SEC,
    ASSERTION_FUTURE_LEEWAY_SEC, ASSERTION_SEEN_KEEP_SEC, ASSERTION_TYP,
    MAX_ASSERTION_LIFETIME_SEC,
};
pub use clock::{Clock, ManualClock, SystemClock};
pub use confirm::{
    sign_confirm, ConfirmClaims, ConfirmVerifier, ConfirmVerifyContext, CONFIRM_TYP,
    MAX_CONFIRM_LIFETIME_SEC,
};
pub use crypto::{
    ec_generate, ec_private_from_pem, ec_private_pem, ec_public_from_xy, ec_xy, es256_sign,
    es256_verify, hmac_sha256, jwk_from_ec, jwk_thumbprint, pin_set_contains_ct, public_from_pem,
    public_to_pem, rand_bytes, rand_hex, sha256, sha256_hex, thumbprint, CoreSigner, Jwk,
    LocalSigner,
};
pub use encoding::{
    b64std_decode, b64std_encode, b64url_decode, b64url_encode, ct_equals, ct_equals_str,
    hex_decode, hex_encode, is_loopback_host, parse_url, query_get, url_decode, url_encode,
    ParsedUrl,
};
pub use errors::{format_clock_skew_guidance, safe_url_for_error, ErrorCode, LinkError, Result};
pub use frame_codec::{
    Frame, FrameCodec, FrameType, OutOfBandFrameQueue, StreamFlowWindow, StreamSequenceTracker,
    DEFAULT_INITIAL_WINDOW_BYTES, DEFAULT_MAX_DATA_QUEUE_SIZE, DEFAULT_MAX_OOB_QUEUE_SIZE,
    DEFAULT_MAX_WINDOW_BYTES, MAX_FRAME_RAW_BYTES, MAX_REQUEST_TOTAL_BYTES,
    MAX_RESPONSE_TOTAL_BYTES, MAX_STREAM_TRACKER_ENTRIES, PROTO_VERSION, SUBPROTOCOL,
};
pub use jcs::{canonicalize_json, jcs_sha256_hex};
pub use pairing::{
    build_collect_proof_message, build_link_proof_message, compute_collect_response_mac,
    compute_pairing_sas_v1, compute_pairing_sas_v2, compute_pairing_transcript_mac,
    extract_pairing_link_from_text, format_pairing_string, looks_like_pairing_link,
    parse_pairing_link_v3, parse_pairing_string, trim_wrapping_chat_punctuation,
    verify_pairing_sas, verify_pairing_transcript_mac, PairingLinkV3, PairingLinkV3Error,
    PairingLinkV3ErrorKind, PairingLinkV3Options, PairingPurpose, PairingString,
    MAX_PAIRING_LINK_V3_BYTES, MIN_PAIRING_SECRET_BYTES, PAIRING_LINK_V3_CLOCK_SKEW_TOLERANCE_SECS,
    PAIRING_LINK_V3_COMPANION_REFUSAL_MESSAGE, PAIRING_LINK_V3_NODE_ON_PHONE_MESSAGE,
    PAIRING_LINK_V3_UPDATE_MESSAGE, PAIRING_LINK_V3_VERSION,
};
pub use strict_json::{
    is_security_relevant_unknown_field, json_value_within_depth, json_within_depth,
    parse_strict_json, parse_strict_json_str, parse_strict_json_with_depth, read_checked_i64,
    JsonValue, MAX_JSON_NESTING_DEPTH,
};
pub use tool_grammar::{ToolGrammar, ToolGrammarKind};
pub use trust_bundle::{
    build_online_key_cache, find_online_key, find_root_key, sign_trust_bundle,
    validate_pinned_trust_bundle, verify_bootstrap, verify_rotation, TrustBundle,
    ENROLLMENT_EXPIRY_LEEWAY_SEC, ENROLLMENT_FUTURE_LEEWAY_SEC, ENROLLMENT_TYP,
    MAX_ENROLLMENT_JWT_LIFETIME_SEC, TRUST_BUNDLE_FUTURE_LEEWAY_SEC, TRUST_BUNDLE_TYP,
};
