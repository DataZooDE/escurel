//! Shared canonical protocol transcripts and sender device identity derivation
//! for Escurel Cloud Gateway drop-key descriptors and sender-key bootstrapping.
//!
//! Consumed by both `escurel-cli` (desktop node) and `escurel-desktop` (mobile/desktop
//! client) so signing, verification, and strict control-character validation never drift.

use datazoo_link_core::{b64url_encode, sha256_hex};
use p256::PublicKey;

use crate::errors::{DropError, Result};

/// MCP tool name used by mobile/desktop clients to register their ES256 sender key
/// and fetch the desktop node's ES256-signed HPKE drop-key descriptor.
pub const GATEWAY_BOOTSTRAP_TOOL: &str = "escurel_gateway_bootstrap";

fn validate_transcript_field(name: &str, value: &str) -> Result<()> {
    if value.is_empty() {
        return Err(DropError::InvalidInput(format!(
            "protocol transcript field `{name}` must not be empty"
        )));
    }
    if value.chars().any(char::is_control) {
        return Err(DropError::InvalidInput(format!(
            "protocol transcript field `{name}` contains invalid control characters"
        )));
    }
    Ok(())
}

/// Normalize a gateway URL/origin key by trimming whitespace and trailing slashes,
/// and lowercasing ONLY the scheme and host while preserving path case.
#[must_use]
pub fn normalize_gateway_origin_key(raw: &str) -> String {
    let trimmed = raw.trim().trim_end_matches('/');
    if let Some((scheme, rest)) = trimmed.split_once("://") {
        let (host, path) = match rest.find('/') {
            Some(idx) => (&rest[..idx], &rest[idx..]),
            None => (rest, ""),
        };
        format!(
            "{}://{}{}",
            scheme.to_ascii_lowercase(),
            host.to_ascii_lowercase(),
            path
        )
    } else {
        trimmed.to_owned()
    }
}

/// Build the canonical newline-delimited transcript signed with ES256 for a desktop
/// node's HPKE drop-key descriptor.
///
/// Strictly rejects `enrollment_gen == 0`, empty fields, and any control character
/// (including `\n`, `\r`, `\t`, `\0`) to prevent newline/transcript injection.
#[allow(clippy::too_many_arguments)]
pub fn canonical_drop_key_descriptor_message(
    gateway_origin: &str,
    tenant_id: &str,
    node_id: &str,
    enrollment_gen: u64,
    enc_kid: &str,
    hpke_public_key_b64url: &str,
    hpke_alg: &str,
    owner_signing_pubkey_b64: &str,
) -> Result<String> {
    if enrollment_gen == 0 {
        return Err(DropError::InvalidInput(
            "protocol transcript field `enrollment_gen` must be positive".to_owned(),
        ));
    }
    for (name, field) in [
        ("gateway_origin", gateway_origin),
        ("tenant_id", tenant_id),
        ("node_id", node_id),
        ("enc_kid", enc_kid),
        ("hpke_public_key_b64url", hpke_public_key_b64url),
        ("hpke_alg", hpke_alg),
        ("owner_signing_pubkey_b64", owner_signing_pubkey_b64),
    ] {
        validate_transcript_field(name, field)?;
    }
    Ok(format!(
        "escurel-drop-key-descriptor/1\n{gateway_origin}\n{tenant_id}\n{node_id}\n{enrollment_gen}\n{enc_kid}\n{hpke_public_key_b64url}\n{hpke_alg}\n{owner_signing_pubkey_b64}"
    ))
}

/// Build the canonical newline-delimited proof-of-possession transcript signed by a
/// mobile/sender device during `escurel_gateway_bootstrap`.
///
/// Strictly validates all inputs against empty strings and control characters (checking
/// `gateway_origin` prior to trimming so embedded/trailing `\n`/`\r` is never silently
/// stripped).
pub fn canonical_sender_bootstrap_pop_message(
    gateway_origin: &str,
    workspace: &str,
    device_id: &str,
    pubkey_sec1_b64: &str,
    ts: i64,
    nonce: &str,
) -> Result<String> {
    validate_transcript_field("gateway_origin", gateway_origin)?;
    let norm_origin = normalize_gateway_origin_key(gateway_origin);
    validate_transcript_field("gateway_origin", &norm_origin)?;
    validate_transcript_field("workspace", workspace)?;
    validate_transcript_field("device_id", device_id)?;
    validate_transcript_field("pubkey_sec1_b64", pubkey_sec1_b64)?;
    validate_transcript_field("nonce", nonce)?;
    Ok(format!(
        "escurel-sender-bootstrap/1\n{norm_origin}\n{workspace}\n{device_id}\n{pubkey_sec1_b64}\n{ts}\n{nonce}"
    ))
}

/// Derive the deterministic `device-<16 lowercase hex>` sender device identifier from a
/// 65-byte uncompressed SEC1 P-256 public key (`sha256(b64url(raw_sec1))[..16]`).
///
/// Rejects compressed, truncated, malformed, or off-curve SEC1 public keys.
pub fn derive_sender_device_id(raw_sec1: &[u8]) -> Result<String> {
    if raw_sec1.len() != 65 || raw_sec1[0] != 0x04 {
        return Err(DropError::InvalidKey(
            "sender public key must be 65-byte uncompressed SEC1 P-256".to_owned(),
        ));
    }
    PublicKey::from_sec1_bytes(raw_sec1)
        .map_err(|_| DropError::InvalidKey("invalid P-256 sender public key point".to_owned()))?;
    let pk_b64url = b64url_encode(raw_sec1);
    Ok(format!(
        "device-{}",
        &sha256_hex(pk_b64url.as_bytes())[..16]
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use p256::ecdsa::SigningKey;
    use rand_core::OsRng;

    #[test]
    fn normalize_gateway_origin_key_lowercases_scheme_and_host_only() {
        assert_eq!(
            normalize_gateway_origin_key("  HTTPS://GW.Example.COM/TeamA/  "),
            "https://gw.example.com/TeamA"
        );
        assert_eq!(
            normalize_gateway_origin_key("HTTPS://GW.Example.COM///"),
            "https://gw.example.com"
        );
        assert_eq!(normalize_gateway_origin_key("no-scheme/"), "no-scheme");
    }

    #[test]
    fn canonical_drop_key_descriptor_message_format_and_strict_validation() {
        let msg = canonical_drop_key_descriptor_message(
            "https://gateway.escurel.io",
            "t_acme",
            "node-1",
            2,
            "kid-abc",
            "hpke-pub-b64",
            crate::keypair::HPKE_ALG_LABEL,
            "owner-pk-b64",
        )
        .unwrap();
        assert_eq!(
            msg,
            format!(
                "escurel-drop-key-descriptor/1\nhttps://gateway.escurel.io\nt_acme\nnode-1\n2\nkid-abc\nhpke-pub-b64\n{}\nowner-pk-b64",
                crate::keypair::HPKE_ALG_LABEL
            )
        );

        // enrollment_gen == 0 rejected.
        assert!(matches!(
            canonical_drop_key_descriptor_message(
                "https://gateway.escurel.io",
                "t_acme",
                "node-1",
                0,
                "kid-abc",
                "hpke-pub-b64",
                crate::keypair::HPKE_ALG_LABEL,
                "owner-pk-b64",
            ),
            Err(DropError::InvalidInput(_))
        ));

        // Empty or control characters rejected on every string field.
        let bad_values = ["", "a\nb", "a\rb", "a\0b", "a\tb", "a\x1bb"];
        for bad in bad_values {
            let cases = [
                canonical_drop_key_descriptor_message(bad, "t", "n", 1, "k", "p", "alg", "o"),
                canonical_drop_key_descriptor_message(
                    "https://g",
                    bad,
                    "n",
                    1,
                    "k",
                    "p",
                    "alg",
                    "o",
                ),
                canonical_drop_key_descriptor_message(
                    "https://g",
                    "t",
                    bad,
                    1,
                    "k",
                    "p",
                    "alg",
                    "o",
                ),
                canonical_drop_key_descriptor_message(
                    "https://g",
                    "t",
                    "n",
                    1,
                    bad,
                    "p",
                    "alg",
                    "o",
                ),
                canonical_drop_key_descriptor_message(
                    "https://g",
                    "t",
                    "n",
                    1,
                    "k",
                    bad,
                    "alg",
                    "o",
                ),
                canonical_drop_key_descriptor_message("https://g", "t", "n", 1, "k", "p", bad, "o"),
                canonical_drop_key_descriptor_message(
                    "https://g",
                    "t",
                    "n",
                    1,
                    "k",
                    "p",
                    "alg",
                    bad,
                ),
            ];
            for (idx, res) in cases.into_iter().enumerate() {
                assert!(
                    matches!(res, Err(DropError::InvalidInput(_))),
                    "field index {idx} must reject {bad:?}, got {res:?}"
                );
            }
        }
    }

    #[test]
    fn canonical_sender_bootstrap_pop_message_normalizes_and_rejects_controls() {
        let msg = canonical_sender_bootstrap_pop_message(
            "HTTPS://Gateway.Escurel.IO/",
            "personal",
            "device-0123456789abcdef",
            "BPubKeySec1Std==",
            1_700_000_000,
            "nonce-1234567890abcdef",
        )
        .unwrap();
        assert_eq!(
            msg,
            "escurel-sender-bootstrap/1\nhttps://gateway.escurel.io\npersonal\ndevice-0123456789abcdef\nBPubKeySec1Std==\n1700000000\nnonce-1234567890abcdef"
        );

        // Trailing/embedded control chars MUST be rejected even in gateway_origin before trim.
        for bad in ["", "   ", "https://gw.io\n", "a\nb", "a\rb", "a\0b", "a\tb"] {
            assert!(
                matches!(
                    canonical_sender_bootstrap_pop_message(
                        bad, "personal", "device-1", "pk", 1, "nonce"
                    ),
                    Err(DropError::InvalidInput(_))
                ),
                "gateway_origin must reject {bad:?}"
            );
        }
        for bad in ["", "a\nb", "a\rb", "a\0b", "a\tb"] {
            assert!(
                canonical_sender_bootstrap_pop_message(
                    "https://gw.io",
                    bad,
                    "device-1",
                    "pk",
                    1,
                    "nonce"
                )
                .is_err()
            );
            assert!(
                canonical_sender_bootstrap_pop_message(
                    "https://gw.io",
                    "personal",
                    bad,
                    "pk",
                    1,
                    "nonce"
                )
                .is_err()
            );
            assert!(
                canonical_sender_bootstrap_pop_message(
                    "https://gw.io",
                    "personal",
                    "device-1",
                    bad,
                    1,
                    "nonce"
                )
                .is_err()
            );
            assert!(
                canonical_sender_bootstrap_pop_message(
                    "https://gw.io",
                    "personal",
                    "device-1",
                    "pk",
                    1,
                    bad
                )
                .is_err()
            );
        }
    }

    #[test]
    fn derive_sender_device_id_is_deterministic_and_validates_sec1() {
        let sk = SigningKey::random(&mut OsRng);
        let uncompressed = sk.verifying_key().to_encoded_point(false);
        let raw = uncompressed.as_bytes();
        let dev_id = derive_sender_device_id(raw).unwrap();
        assert!(dev_id.starts_with("device-"));
        assert_eq!(dev_id.len(), "device-".len() + 16);
        assert!(
            dev_id["device-".len()..]
                .bytes()
                .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
        );

        // Matches historical CLI & desktop derivation byte-for-byte.
        let expected = format!(
            "device-{}",
            &sha256_hex(b64url_encode(raw).as_bytes())[..16]
        );
        assert_eq!(dev_id, expected);

        // Rejects compressed 33-byte point, empty slice, and invalid off-curve bytes.
        let compressed = sk.verifying_key().to_encoded_point(true);
        assert!(matches!(
            derive_sender_device_id(compressed.as_bytes()),
            Err(DropError::InvalidKey(_))
        ));
        assert!(matches!(
            derive_sender_device_id(&[]),
            Err(DropError::InvalidKey(_))
        ));
        let mut bogus = [0u8; 65];
        bogus[0] = 0x04;
        assert!(matches!(
            derive_sender_device_id(&bogus),
            Err(DropError::InvalidKey(_))
        ));
    }
}
