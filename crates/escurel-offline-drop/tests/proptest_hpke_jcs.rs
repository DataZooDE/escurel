//! Property-based security tests (`proptest`) for RFC 9180 HPKE offline-drop
//! envelopes, chunk reassembly, keypair persistence, and RFC 8785 JCS
//! canonicalization + strict JSON parsing (P3-7).

use std::collections::BTreeMap;
use std::sync::OnceLock;

use datazoo_link_core::{
    JsonValue, MAX_JSON_NESTING_DEPTH, b64url_decode, b64url_encode, canonicalize_json,
    ec_generate, jcs_sha256_hex, json_value_within_depth, parse_strict_json, parse_strict_json_str,
    sha256_hex,
};
use escurel_offline_drop::hpke::{decap_p256, derive_key_pair_p256};
use escurel_offline_drop::{
    AeadSuite, DROP_ENVELOPE_VERSION, DROP_MAX_CHUNK_BYTES, DROP_MAX_PARTS, DROP_MAX_TOTAL_BYTES,
    DropAad, DropEnvelope, DropError, DropInnerPayload, DropPart, DropPartMeta,
    ExpectedDropContext, HpkeKeypair, HpkePublicKeyDescriptor, MAX_DROP_TTL_SEC,
    open_base_single_shot, open_drop, reassemble_and_verify_parts, seal_base_single_shot,
    seal_drop, sign_inner_capture_request, split_ciphertext_parts, validate_drop_metadata,
    verify_inner_signature,
};
use p256::ecdsa::SigningKey;
use proptest::prelude::*;

const MAX_JCS_SAFE_INT: i64 = (1i64 << 53) - 1;
const MAX_JCS_SAFE_UINT: u64 = (1u64 << 53) - 1;

fn cfg() -> ProptestConfig {
    let cases = std::env::var("PROPTEST_CASES")
        .ok()
        .and_then(|v| v.parse::<u32>().ok())
        .unwrap_or(256);
    ProptestConfig {
        cases,
        failure_persistence: None,
        ..ProptestConfig::default()
    }
}

struct SharedKeys {
    recipient: HpkeKeypair,
    wrong_recipient: HpkeKeypair,
    sender: SigningKey,
    wrong_sender: SigningKey,
}

fn shared_keys() -> &'static SharedKeys {
    static KEYS: OnceLock<SharedKeys> = OnceLock::new();
    KEYS.get_or_init(|| {
        let mut sk_a = [0u8; 32];
        sk_a[31] = 0x11;
        sk_a[0] = 0x42;
        let mut sk_b = [0u8; 32];
        sk_b[31] = 0x22;
        sk_b[0] = 0x73;
        SharedKeys {
            recipient: HpkeKeypair::from_secret_bytes("node-primary", 5, &sk_a)
                .expect("primary hpke keypair"),
            wrong_recipient: HpkeKeypair::from_secret_bytes("node-primary", 5, &sk_b)
                .expect("wrong hpke keypair"),
            sender: ec_generate(),
            wrong_sender: ec_generate(),
        }
    })
}

fn arb_aead_suite() -> impl Strategy<Value = AeadSuite> {
    prop_oneof![Just(AeadSuite::Aes128Gcm), Just(AeadSuite::Aes256Gcm)]
}

fn arb_workspace() -> impl Strategy<Value = String> {
    "[a-zA-Z0-9][a-zA-Z0-9_-]{0,31}"
}

fn arb_nonempty_token() -> impl Strategy<Value = String> {
    "[a-zA-Z0-9._:-]{1,40}"
}

fn arb_safe_string() -> impl Strategy<Value = String> {
    prop_oneof![
        "[a-zA-Z0-9 _./:@+-]{1,48}",
        "[^\x00]{1,32}",
        Just("note.md".to_owned()),
        Just("café-🚀-über.txt".to_owned()),
    ]
}

fn arb_jcs_value() -> impl Strategy<Value = JsonValue> {
    let leaf = prop_oneof![
        Just(JsonValue::Null),
        any::<bool>().prop_map(JsonValue::Bool),
        (-MAX_JCS_SAFE_INT..=MAX_JCS_SAFE_INT).prop_map(JsonValue::Int),
        (0u64..=MAX_JCS_SAFE_UINT).prop_map(JsonValue::Uint),
        // Finite binary64 floats covering -0.0, subnormals, safe-range floats, and
        // scientific-notation extremes (>= 1e21). (Floats in (2^53, 2^64) are also
        // fuzzed exhaustively in `jcs_all_finite_f64_shortest_roundtrip_and_strict_json`.)
        prop_oneof![
            Just(-0.0_f64),
            Just(0.0_f64),
            Just(1.0_f64),
            Just(-1.0_f64),
            Just(1e21_f64),
            Just(-1e21_f64),
            Just(1e-6_f64),
            Just(1e-7_f64),
            Just(f64::MIN_POSITIVE),
            any::<f64>().prop_filter("finite f64 outside (2^53, 2^64) int-literal window", |f| {
                f.is_finite() && (f.abs() <= MAX_JCS_SAFE_INT as f64 || f.abs() >= 1e21_f64)
            }),
        ]
        .prop_map(JsonValue::Float),
        // Strings covering ASCII, control chars, quotes/backslashes, BMP and astral plane
        prop_oneof![
            ".{0,32}",
            Just("\u{0000}\u{0008}\u{000c}\n\r\t\"\\".to_owned()),
            Just("\u{E000}".to_owned()),
            Just("\u{10000}".to_owned()),
            Just("a\u{1F680}b\u{FFFF}c".to_owned()),
        ]
        .prop_map(JsonValue::String),
    ];

    leaf.prop_recursive(
        4,  // nesting depth <= 4 (well inside MAX_JSON_NESTING_DEPTH = 64)
        48, // max nodes
        6,  // items per collection
        |inner| {
            prop_oneof![
                prop::collection::vec(inner.clone(), 0..=6).prop_map(JsonValue::Array),
                prop::collection::btree_map(
                    prop_oneof![
                        "[a-zA-Z0-9_-]{0,12}",
                        Just("\u{E000}".to_owned()),
                        Just("\u{10000}".to_owned()),
                        Just("\u{0001}k".to_owned()),
                        ".{0,16}",
                    ],
                    inner,
                    0..=6,
                )
                .prop_map(JsonValue::Object),
            ]
        },
    )
}

struct DropSpec<'a> {
    content: &'a [u8],
    tenant: String,
    workspace: String,
    sender_device_id: String,
    event_id: String,
    filename: String,
    mime: String,
    label_skill: Option<String>,
    now_unix: i64,
    ttl_sec: i64,
}

fn make_valid_drop(
    spec: DropSpec<'_>,
) -> (
    DropEnvelope,
    Vec<DropPart>,
    DropInnerPayload,
    ExpectedDropContext,
) {
    let keys = shared_keys();
    let aad = DropAad {
        tenant: spec.tenant.clone(),
        target_node_id: keys.recipient.node_id().to_owned(),
        enc_kid: keys.recipient.enc_kid().to_owned(),
        enrollment_gen: keys.recipient.enrollment_gen(),
        workspace: spec.workspace.clone(),
        sender_device_id: spec.sender_device_id.clone(),
        event_id: spec.event_id.clone(),
        expires_at_unix: spec.now_unix + spec.ttl_sec,
    };
    let issued_at = (spec.now_unix - 1).max(1);
    let inner = sign_inner_capture_request(
        &keys.sender,
        &aad,
        spec.sender_device_id,
        "alice@example.com",
        spec.workspace,
        spec.event_id,
        issued_at,
        spec.content,
        spec.filename,
        spec.mime,
        spec.label_skill,
    )
    .expect("sign valid inner capture request");
    let (env, parts) = seal_drop(
        keys.recipient.public_key(),
        keys.recipient.enc_kid(),
        aad,
        &inner,
        spec.content,
        spec.now_unix,
    )
    .expect("seal valid drop");
    let expected = ExpectedDropContext {
        tenant: spec.tenant,
        target_node_id: keys.recipient.node_id().to_owned(),
    };
    (env, parts, inner, expected)
}

proptest! {
    #![proptest_config(cfg())]

    /// Arbitrary byte slices fed to RFC 9180 HPKE Decap and single-shot Open
    /// must NEVER panic and must always fail closed.
    #[test]
    fn hpke_raw_open_and_decap_never_panic_and_fail_closed(
        suite in arb_aead_suite(),
        enc in prop_oneof![
            prop::collection::vec(any::<u8>(), 0..=128),
            // 65-byte uncompressed-prefix candidate points
            prop::collection::vec(any::<u8>(), 64..=64).prop_map(|mut tail| {
                let mut v = Vec::with_capacity(65);
                v.push(0x04);
                v.append(&mut tail);
                v
            }),
        ],
        info in prop::collection::vec(any::<u8>(), 0..=128),
        aad in prop::collection::vec(any::<u8>(), 0..=128),
        ct in prop::collection::vec(any::<u8>(), 0..=256),
    ) {
        let keys = shared_keys();
        let _ = decap_p256(&enc, keys.recipient.secret_key());
        let res = open_base_single_shot(
            suite,
            &enc,
            keys.recipient.secret_key(),
            &info,
            &aad,
            &ct,
        );
        prop_assert!(res.is_err(), "arbitrary bytes must never open valid HPKE plaintext");
    }

    /// Valid single-shot HPKE seal -> open round-trips for arbitrary payloads
    /// (including 0 B, binary, UTF-8), AAD, and info; ANY single-bit mutation in
    /// enc, ciphertext, AAD, info, or recipient key fails closed.
    #[test]
    fn hpke_single_shot_roundtrip_and_single_bit_tamper_fails_closed(
        suite in arb_aead_suite(),
        pt in prop_oneof![
            Just(Vec::new()),
            prop::collection::vec(any::<u8>(), 1..=2048),
        ],
        aad in prop::collection::vec(any::<u8>(), 0..=128),
        info in prop::collection::vec(any::<u8>(), 0..=64),
        bit_seed in any::<usize>(),
        tamper_target in 0u8..5,
    ) {
        let keys = shared_keys();
        let (enc, ct) = seal_base_single_shot(
            suite,
            keys.recipient.public_key(),
            &info,
            &aad,
            &pt,
        )
        .expect("seal succeeds");
        prop_assert_eq!(ct.len(), pt.len() + suite.tag_len());

        let opened = open_base_single_shot(
            suite,
            &enc,
            keys.recipient.secret_key(),
            &info,
            &aad,
            &ct,
        )
        .expect("open succeeds");
        prop_assert_eq!(opened.as_slice(), pt.as_slice());

        match tamper_target {
            0 => {
                // Single-bit flip in ciphertext (including tag)
                let mut bad_ct = ct.clone();
                let bit = bit_seed % (bad_ct.len() * 8);
                bad_ct[bit / 8] ^= 1u8 << (bit % 8);
                prop_assert!(
                    open_base_single_shot(suite, &enc, keys.recipient.secret_key(), &info, &aad, &bad_ct).is_err()
                );
            }
            1 => {
                // Single-bit flip in encapsulated public key `enc`
                let mut bad_enc = enc;
                let bit = bit_seed % (bad_enc.len() * 8);
                bad_enc[bit / 8] ^= 1u8 << (bit % 8);
                prop_assert!(
                    open_base_single_shot(suite, &bad_enc, keys.recipient.secret_key(), &info, &aad, &ct).is_err()
                );
            }
            2 => {
                // Single-bit mutation in AAD (or 1-byte append when empty)
                let mut bad_aad = aad.clone();
                if bad_aad.is_empty() {
                    bad_aad.push(0x01);
                } else {
                    let bit = bit_seed % (bad_aad.len() * 8);
                    bad_aad[bit / 8] ^= 1u8 << (bit % 8);
                }
                prop_assert!(
                    open_base_single_shot(suite, &enc, keys.recipient.secret_key(), &info, &bad_aad, &ct).is_err()
                );
            }
            3 => {
                // Single-bit mutation in info (or 1-byte append when empty)
                let mut bad_info = info.clone();
                if bad_info.is_empty() {
                    bad_info.push(0x01);
                } else {
                    let bit = bit_seed % (bad_info.len() * 8);
                    bad_info[bit / 8] ^= 1u8 << (bit % 8);
                }
                prop_assert!(
                    open_base_single_shot(suite, &enc, keys.recipient.secret_key(), &bad_info, &aad, &ct).is_err()
                );
            }
            _ => {
                // Wrong recipient secret key
                prop_assert!(
                    open_base_single_shot(suite, &enc, keys.wrong_recipient.secret_key(), &info, &aad, &ct).is_err()
                );
            }
        }
    }

    /// Arbitrary bytes and UTF-8 strings fed to DropEnvelope / DropAad /
    /// DropInnerPayload / HpkePublicKeyDescriptor deserialization and opening
    /// NEVER panic and always fail closed.
    #[test]
    fn drop_envelope_deser_and_open_never_panic_on_arbitrary_input(
        raw in prop::collection::vec(any::<u8>(), 0..=1024),
        raw_str in ".*",
        now_unix in any::<i64>(),
    ) {
        let keys = shared_keys();
        let expected = ExpectedDropContext {
            tenant: "tenant-a".to_owned(),
            target_node_id: keys.recipient.node_id().to_owned(),
        };

        let _ = parse_strict_json(&raw);
        let _ = parse_strict_json_str(&raw_str);
        let _ = serde_json::from_slice::<DropAad>(&raw);
        let _ = serde_json::from_slice::<DropInnerPayload>(&raw);
        let _ = serde_json::from_slice::<HpkePublicKeyDescriptor>(&raw);

        if let Ok(env) = serde_json::from_slice::<DropEnvelope>(&raw) {
            let _ = validate_drop_metadata(&env);
            let res = open_drop(
                &keys.recipient,
                &env,
                &[],
                &expected,
                keys.sender.verifying_key(),
                now_unix,
            );
            prop_assert!(res.is_err());
        }
        if let Ok(env) = serde_json::from_str::<DropEnvelope>(&raw_str) {
            let _ = validate_drop_metadata(&env);
            let res = open_drop(
                &keys.recipient,
                &env,
                &[],
                &expected,
                keys.sender.verifying_key(),
                now_unix,
            );
            prop_assert!(res.is_err());
        }
    }

    /// Untrusted DropEnvelope metadata with hostile counts, sizes (up to usize::MAX),
    /// indices, versions, and SHA-256 digests never panics, never OOMs, and rejects
    /// every out-of-bounds or inconsistent specification.
    #[test]
    fn drop_metadata_limits_and_reassembly_fail_closed(
        version in prop_oneof![
            Just(DROP_ENVELOPE_VERSION.to_owned()),
            "[a-zA-Z0-9/_-]{0,32}",
        ],
        total_bytes in prop_oneof![
            Just(0usize),
            1usize..=4096,
            (DROP_MAX_TOTAL_BYTES + 1)..=usize::MAX,
        ],
        part_count in 0usize..=(DROP_MAX_PARTS + 6),
        bad_index_offset in 0u32..4,
        bad_len in prop_oneof![
            Just(0usize),
            1usize..=128,
            (DROP_MAX_CHUNK_BYTES + 1)..=(DROP_MAX_CHUNK_BYTES + 1024),
            Just(usize::MAX),
        ],
        sha_hex in prop_oneof![
            "[0-9a-f]{64}",
            "[0-9a-zA-Z!@#]{0,70}",
        ],
    ) {
        let keys = shared_keys();
        let parts: Vec<DropPartMeta> = (0..part_count)
            .map(|i| DropPartMeta {
                index: (i as u32).wrapping_add(bad_index_offset),
                len: bad_len,
                sha256: sha_hex.clone(),
            })
            .collect();
        let env = DropEnvelope {
            version: version.clone(),
            aad: DropAad {
                tenant: "t".to_owned(),
                target_node_id: keys.recipient.node_id().to_owned(),
                enc_kid: keys.recipient.enc_kid().to_owned(),
                enrollment_gen: keys.recipient.enrollment_gen(),
                workspace: "ws".to_owned(),
                sender_device_id: "dev".to_owned(),
                event_id: "evt".to_owned(),
                expires_at_unix: 1_760_001_000,
            },
            enc_b64url: String::new(),
            total_ciphertext_bytes: total_bytes,
            ciphertext_sha256: sha_hex.clone(),
            parts: parts.clone(),
        };

        let meta_res = validate_drop_metadata(&env);
        let invalid_version = version != DROP_ENVELOPE_VERSION;
        let invalid_total = total_bytes == 0 || total_bytes > DROP_MAX_TOTAL_BYTES;
        let invalid_count = part_count == 0 || part_count > DROP_MAX_PARTS;
        let invalid_index = bad_index_offset != 0;
        let invalid_len = bad_len == 0 || bad_len > DROP_MAX_CHUNK_BYTES;
        let invalid_sha = sha_hex.len() != 64 || !sha_hex.bytes().all(|b| b.is_ascii_hexdigit());
        let sum_mismatch = part_count.checked_mul(bad_len) != Some(total_bytes);

        if invalid_version
            || invalid_total
            || invalid_count
            || invalid_index
            || invalid_len
            || invalid_sha
            || sum_mismatch
        {
            prop_assert!(meta_res.is_err(), "hostile drop metadata must be rejected");
        } else {
            prop_assert!(meta_res.is_ok());
        }

        // Reassembly with empty parts vector must ALWAYS fail safely without huge alloc
        let reasm = reassemble_and_verify_parts(&parts, &[], total_bytes, &sha_hex);
        prop_assert!(reasm.is_err());
    }

    /// Valid seal_drop -> JSON serialize/deserialize -> open_drop round-trips
    /// across arbitrary payloads (0 B, UTF-8, binary), metadata, optional
    /// label_skill, and valid timestamps; boundary expiry and TTL limits fail closed.
    #[test]
    fn drop_seal_open_roundtrip_and_timestamp_boundaries(
        content in prop_oneof![
            Just(Vec::new()),
            prop::collection::vec(any::<u8>(), 1..=2048),
            ".{0,512}".prop_map(String::into_bytes),
        ],
        tenant in arb_nonempty_token(),
        workspace in arb_workspace(),
        sender_device_id in arb_nonempty_token(),
        event_id in arb_nonempty_token(),
        filename in arb_safe_string(),
        mime in arb_nonempty_token(),
        label_skill in prop::option::of(arb_nonempty_token()),
        now_unix in 10i64..=4_000_000_000i64,
        ttl_sec in 1i64..=MAX_DROP_TTL_SEC,
    ) {
        let keys = shared_keys();
        let (env, parts, inner, expected) = make_valid_drop(DropSpec {
            content: &content,
            tenant,
            workspace,
            sender_device_id,
            event_id,
            filename,
            mime,
            label_skill,
            now_unix,
            ttl_sec,
        });

        prop_assert!(validate_drop_metadata(&env).is_ok());
        // Envelope JSON serialization round-trip
        let env_json = serde_json::to_vec(&env).expect("serialize envelope");
        let env_rt: DropEnvelope = serde_json::from_slice(&env_json).expect("deserialize envelope");
        prop_assert_eq!(&env_rt, &env);

        // Open at valid timestamp
        let (opened_inner, opened_content) = open_drop(
            &keys.recipient,
            &env_rt,
            &parts,
            &expected,
            keys.sender.verifying_key(),
            now_unix,
        )
        .expect("open valid drop");
        prop_assert_eq!(opened_inner, inner);
        prop_assert_eq!(opened_content, content);

        // Exact expiry boundary fails closed with DropError::Expired
        let exp_err = open_drop(
            &keys.recipient,
            &env_rt,
            &parts,
            &expected,
            keys.sender.verifying_key(),
            env_rt.aad.expires_at_unix,
        )
        .expect_err("must reject at exact expiry timestamp");
        prop_assert_eq!(exp_err, DropError::Expired);

        // TTL > MAX_DROP_TTL_SEC (e.g. clock way in the past) fails closed with InvalidAad
        let too_early = env_rt.aad.expires_at_unix.saturating_sub(MAX_DROP_TTL_SEC + 1);
        let ttl_err = open_drop(
            &keys.recipient,
            &env_rt,
            &parts,
            &expected,
            keys.sender.verifying_key(),
            too_early,
        )
        .expect_err("must reject TTL exceeding MAX_DROP_TTL_SEC");
        prop_assert!(matches!(ttl_err, DropError::InvalidAad(_)));
    }

    /// Single-bit mutations across ciphertext, recomputed-digest ciphertext
    /// (reaching AEAD), enc_b64url, every AAD field, inner ES256 signature, and
    /// keys MUST fail closed.
    #[test]
    fn drop_single_bit_tamper_fails_closed_across_all_surfaces(
        content in prop::collection::vec(any::<u8>(), 0..=512),
        bit_seed in any::<usize>(),
        mutation in 0u8..12,
    ) {
        let keys = shared_keys();
        let now = 1_760_000_000i64;
        let (env, parts, inner, expected) = make_valid_drop(DropSpec {
            content: &content,
            tenant: "tenant-sec".to_owned(),
            workspace: "personal".to_owned(),
            sender_device_id: "phone-1".to_owned(),
            event_id: "evt-tamper".to_owned(),
            filename: "note.md".to_owned(),
            mime: "text/markdown".to_owned(),
            label_skill: Some("notes".to_owned()),
            now_unix: now,
            ttl_sec: 3600,
        });

        match mutation {
            0 => {
                // Single-bit flip in ciphertext part bytes -> ChunkError
                let mut bad_parts = parts;
                let bit = bit_seed % (bad_parts[0].bytes.len() * 8);
                bad_parts[0].bytes[bit / 8] ^= 1u8 << (bit % 8);
                let err = open_drop(
                    &keys.recipient,
                    &env,
                    &bad_parts,
                    &expected,
                    keys.sender.verifying_key(),
                    now,
                )
                .expect_err("ciphertext bit flip must fail");
                prop_assert!(matches!(err, DropError::ChunkError(_)));
            }
            1 => {
                // Single-bit flip in ciphertext WITH recomputed chunk + full SHA-256 -> reaches HPKE AEAD -> CryptoError
                let mut full_ct: Vec<u8> = parts.iter().flat_map(|p| p.bytes.iter().copied()).collect();
                let bit = bit_seed % (full_ct.len() * 8);
                full_ct[bit / 8] ^= 1u8 << (bit % 8);
                let (new_metas, new_parts) = split_ciphertext_parts(&full_ct);
                let mut bad_env = env;
                bad_env.ciphertext_sha256 = sha256_hex(&full_ct);
                bad_env.parts = new_metas;
                let err = open_drop(
                    &keys.recipient,
                    &bad_env,
                    &new_parts,
                    &expected,
                    keys.sender.verifying_key(),
                    now,
                )
                .expect_err("re-hashed tampered ciphertext must fail AEAD");
                prop_assert!(matches!(err, DropError::CryptoError(_)));
            }
            2 => {
                // Single-bit flip in HPKE `enc` point
                let mut enc = b64url_decode(&env.enc_b64url).expect("valid enc");
                let bit = bit_seed % (enc.len() * 8);
                enc[bit / 8] ^= 1u8 << (bit % 8);
                let mut bad_env = env;
                bad_env.enc_b64url = b64url_encode(&enc);
                prop_assert!(open_drop(
                    &keys.recipient,
                    &bad_env,
                    &parts,
                    &expected,
                    keys.sender.verifying_key(),
                    now,
                )
                .is_err());
            }
            3 => {
                // Mutate AAD workspace (also changes AAD canonical bytes)
                let mut bad_env = env;
                bad_env.aad.workspace = "other-ws".to_owned();
                prop_assert!(open_drop(
                    &keys.recipient,
                    &bad_env,
                    &parts,
                    &expected,
                    keys.sender.verifying_key(),
                    now,
                )
                .is_err());
            }
            4 => {
                // Mutate AAD event_id
                let mut bad_env = env;
                bad_env.aad.event_id.push('x');
                prop_assert!(open_drop(
                    &keys.recipient,
                    &bad_env,
                    &parts,
                    &expected,
                    keys.sender.verifying_key(),
                    now,
                )
                .is_err());
            }
            5 => {
                // Mutate AAD expires_at_unix by +1s
                let mut bad_env = env;
                bad_env.aad.expires_at_unix += 1;
                prop_assert!(open_drop(
                    &keys.recipient,
                    &bad_env,
                    &parts,
                    &expected,
                    keys.sender.verifying_key(),
                    now,
                )
                .is_err());
            }
            6 => {
                // Mutate AAD sender_device_id
                let mut bad_env = env;
                bad_env.aad.sender_device_id = "phone-evil".to_owned();
                prop_assert!(open_drop(
                    &keys.recipient,
                    &bad_env,
                    &parts,
                    &expected,
                    keys.sender.verifying_key(),
                    now,
                )
                .is_err());
            }
            7 => {
                // Mutate envelope version
                let mut bad_env = env;
                bad_env.version = "datazoo-link-drop/2".to_owned();
                let err = open_drop(
                    &keys.recipient,
                    &bad_env,
                    &parts,
                    &expected,
                    keys.sender.verifying_key(),
                    now,
                )
                .expect_err("wrong version must fail");
                prop_assert!(matches!(err, DropError::InvalidInput(_)));
            }
            8 => {
                // Wrong recipient keypair
                prop_assert!(open_drop(
                    &keys.wrong_recipient,
                    &env,
                    &parts,
                    &expected,
                    keys.sender.verifying_key(),
                    now,
                )
                .is_err());
            }
            9 => {
                // Wrong sender verifying key
                let err = open_drop(
                    &keys.recipient,
                    &env,
                    &parts,
                    &expected,
                    keys.wrong_sender.verifying_key(),
                    now,
                )
                .expect_err("wrong sender key must fail signature check");
                prop_assert!(matches!(err, DropError::InvalidSignature(_)));
            }
            10 => {
                // Single-bit flip in inner ES256 signature
                let mut bad_inner = inner;
                let mut sig = b64url_decode(&bad_inner.es256_sig).expect("sig");
                let bit = bit_seed % (sig.len() * 8);
                sig[bit / 8] ^= 1u8 << (bit % 8);
                bad_inner.es256_sig = b64url_encode(&sig);
                let err = verify_inner_signature(&bad_inner, keys.sender.verifying_key())
                    .expect_err("flipped sig bit must fail");
                prop_assert!(matches!(err, DropError::InvalidSignature(_)));
            }
            _ => {
                // Single-field tamper on signed inner metadata
                let mut bad_inner = inner;
                bad_inner.filename.push('!');
                let err = verify_inner_signature(&bad_inner, keys.sender.verifying_key())
                    .expect_err("tampered signed metadata must fail");
                prop_assert!(matches!(err, DropError::InvalidSignature(_)));
            }
        }
    }

    /// RFC 8785 JCS canonicalization is deterministic, idempotent
    /// (`jcs(parse(jcs(v))) == jcs(v)`), produces valid strict JSON, orders
    /// object keys by UTF-16 code units, and rejects non-finite numbers,
    /// inexact integers (> 2^53), and excessive nesting depth (> 64).
    #[test]
    fn jcs_determinism_idempotency_and_utf16_key_ordering(v in arb_jcs_value()) {
        let canon1 = canonicalize_json(&v).expect("valid JCS value canonicalizes");
        let canon2 = canonicalize_json(&v).expect("second canonicalization succeeds");
        prop_assert_eq!(&canon1, &canon2);
        prop_assert_eq!(jcs_sha256_hex(&v).unwrap(), jcs_sha256_hex(&v).unwrap());

        let reparsed = parse_strict_json_str(&canon1)
            .expect("canonical JCS output must be valid strict JSON");
        prop_assert!(json_value_within_depth(&reparsed, MAX_JSON_NESTING_DEPTH));
        let canon_rt = canonicalize_json(&reparsed).expect("re-canonicalization succeeds");
        prop_assert_eq!(&canon_rt, &canon1, "JCS must be idempotent");
        prop_assert_eq!(jcs_sha256_hex(&reparsed).unwrap(), jcs_sha256_hex(&v).unwrap());

        // If `v` is an object, verify keys in canonical JSON appear in strict UTF-16 order
        if let JsonValue::Object(ref map) = v {
            let mut expected_keys: Vec<(&String, Vec<u16>)> = map
                .keys()
                .map(|k| (k, k.encode_utf16().collect()))
                .collect();
            expected_keys.sort_by(|a, b| a.1.cmp(&b.1));
            for w in expected_keys.windows(2) {
                prop_assert!(w[0].1 < w[1].1);
            }
        }
    }

    /// Every finite IEEE 754 `f64` (including the `(2^53, 2^64)` range) canonicalizes
    /// deterministically without panicking, parses as valid strict JSON, and round-trips
    /// bit-identically as `f64` (with `-0.0` normalized to `+0.0`) per RFC 8785 §3.2.2.3.
    #[test]
    fn jcs_all_finite_f64_shortest_roundtrip_and_strict_json(
        f in any::<f64>().prop_filter("finite f64", |x| x.is_finite()),
    ) {
        let canon = canonicalize_json(&JsonValue::Float(f)).expect("finite f64 canonicalizes");
        prop_assert!(
            parse_strict_json_str(&canon).is_ok(),
            "JCS float output must be valid strict JSON: {canon}"
        );
        let reparsed_f: f64 = canon.parse().expect("JCS float parses back to f64");
        if f == 0.0 {
            prop_assert_eq!(canon.as_str(), "0");
            prop_assert_eq!(reparsed_f.to_bits(), 0.0_f64.to_bits());
        } else {
            prop_assert_eq!(
                reparsed_f.to_bits(),
                f.to_bits(),
                "RFC 8785 float must round-trip exact IEEE 754 bits: {:?} -> {}",
                f,
                canon
            );
        }
        let canon_rt = canonicalize_json(&JsonValue::Float(reparsed_f))
            .expect("re-canonicalizing parsed f64 succeeds");
        prop_assert_eq!(canon_rt, canon);
    }

    /// JCS fails closed on non-finite floats, inexact integers outside IEEE 754
    /// binary64 safe integer range, and nesting depth > MAX_JSON_NESTING_DEPTH.
    #[test]
    fn jcs_rejects_inexact_integers_non_finite_and_excessive_depth(
        big_u64 in ((1u64 << 53) + 1)..=u64::MAX,
        big_neg_i64 in i64::MIN..(-(1i64 << 53)),
        excess_depth in (MAX_JSON_NESTING_DEPTH + 1)..=(MAX_JSON_NESTING_DEPTH + 24),
    ) {
        prop_assert!(canonicalize_json(&JsonValue::Float(f64::NAN)).is_err());
        prop_assert!(canonicalize_json(&JsonValue::Float(f64::INFINITY)).is_err());
        prop_assert!(canonicalize_json(&JsonValue::Float(f64::NEG_INFINITY)).is_err());

        // Check inexact odd/unrepresentable u64/i64
        if (big_u64 as f64) as u64 != big_u64 {
            prop_assert!(canonicalize_json(&JsonValue::Uint(big_u64)).is_err());
        }
        if (big_neg_i64 as f64) as i64 != big_neg_i64 {
            prop_assert!(canonicalize_json(&JsonValue::Int(big_neg_i64)).is_err());
        }

        // Negative zero normalizes identically to integer 0
        prop_assert_eq!(canonicalize_json(&JsonValue::Float(-0.0)).unwrap(), "0");
        prop_assert_eq!(canonicalize_json(&JsonValue::Int(0)).unwrap(), "0");

        // Deeply nested array > MAX_JSON_NESTING_DEPTH rejected by both JCS and strict parser
        let mut deep = JsonValue::Null;
        for _ in 0..excess_depth {
            deep = JsonValue::Array(vec![deep]);
        }
        prop_assert!(!json_value_within_depth(&deep, MAX_JSON_NESTING_DEPTH));
        prop_assert!(canonicalize_json(&deep).is_err());

        let raw_deep = format!("{}{}", "[".repeat(excess_depth), "]".repeat(excess_depth));
        prop_assert!(parse_strict_json_str(&raw_deep).is_err());
    }

    /// Strict JSON rejects duplicate keys (including unicode-escaped duplicates)
    /// and raw NUL bytes anywhere in the input.
    #[test]
    fn strict_json_rejects_raw_nul_and_escaped_duplicate_keys(
        prefix in "[a-zA-Z0-9]{0,16}",
        suffix in "[a-zA-Z0-9]{0,16}",
        key_char in b'a'..=b'z',
        val1 in any::<i32>(),
        val2 in any::<i32>(),
    ) {
        let mut with_nul = Vec::new();
        with_nul.extend_from_slice(b"{\"a\":\"");
        with_nul.extend_from_slice(prefix.as_bytes());
        with_nul.push(0);
        with_nul.extend_from_slice(suffix.as_bytes());
        with_nul.extend_from_slice(b"\"}");
        prop_assert!(parse_strict_json(&with_nul).is_err());

        let ch = key_char as char;
        let dup_json = format!(r#"{{"{ch}":{val1},"\u00{key_char:02x}":{val2}}}"#);
        prop_assert!(
            parse_strict_json_str(&dup_json).is_err(),
            "duplicate key via unicode escape must be rejected: {dup_json}"
        );
    }

    /// Key derivation & HpkeKeypair::from_secret_bytes / load_0600 fail closed
    /// on arbitrary untrusted scalars and files without panicking.
    #[test]
    fn hpke_keypair_scalar_and_file_loading_fail_closed(
        ikm in prop::collection::vec(any::<u8>(), 0..=64),
        raw_scalar in prop::array::uniform32(any::<u8>()),
        raw_file in prop::collection::vec(any::<u8>(), 0..=512),
        enrollment_gen in prop_oneof![Just(0u64), 1u64..=100],
    ) {
        // RFC 9180 DeriveKeyPair never panics on arbitrary IKM
        let derived = derive_key_pair_p256(&ikm);
        prop_assert!(derived.is_ok());

        // from_secret_bytes rejects enrollment_gen == 0 and empty node_id
        if enrollment_gen == 0 {
            prop_assert!(HpkeKeypair::from_secret_bytes("node-1", 0, &raw_scalar).is_err());
        }
        prop_assert!(HpkeKeypair::from_secret_bytes("", 1, &raw_scalar).is_err());
        let _ = HpkeKeypair::from_secret_bytes("node-1", enrollment_gen, &raw_scalar);

        // Zero scalar and all-0xFF scalar (> curve order) always fail closed
        prop_assert!(HpkeKeypair::from_secret_bytes("node-1", 1, &[0u8; 32]).is_err());
        prop_assert!(HpkeKeypair::from_secret_bytes("node-1", 1, &[0xFFu8; 32]).is_err());

        // Arbitrary bytes on disk with 0600 perms fail closed without panicking
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("untrusted_kp.json");
        std::fs::write(&path, &raw_file).expect("write");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).expect("chmod");
        }
        let loaded = HpkeKeypair::load_0600(&path);
        prop_assert!(loaded.is_err());
    }
}

#[test]
fn jcs_utf16_surrogate_pair_key_ordering_regression() {
    // RFC 8785 §3.2.3: U+10000 encodes as UTF-16 [0xD800, 0xDC00], which MUST
    // sort BEFORE U+E000 (UTF-16 [0xE000]) even though UTF-8 puts U+E000 first!
    let mut map = BTreeMap::new();
    map.insert("\u{E000}".to_owned(), JsonValue::Int(1));
    map.insert("\u{10000}".to_owned(), JsonValue::Int(2));
    let canon = canonicalize_json(&JsonValue::Object(map)).expect("jcs");
    assert_eq!(canon, "{\"𐀀\":2,\"\u{E000}\":1}");
    let reparsed = parse_strict_json_str(&canon).expect("reparse");
    assert_eq!(canonicalize_json(&reparsed).unwrap(), canon);
}

#[test]
fn drop_aad_rejects_inexact_jcs_u64_and_non_positive_expiry_without_panic() {
    let keys = shared_keys();
    let bad_gen = DropAad {
        tenant: "t".to_owned(),
        target_node_id: keys.recipient.node_id().to_owned(),
        enc_kid: keys.recipient.enc_kid().to_owned(),
        enrollment_gen: (1u64 << 53) + 1,
        workspace: "ws".to_owned(),
        sender_device_id: "dev".to_owned(),
        event_id: "evt".to_owned(),
        expires_at_unix: 1_760_000_000,
    };
    assert!(matches!(
        bad_gen.canonical_bytes(),
        Err(DropError::InvalidAad(_))
    ));

    let bad_exp = DropAad {
        enrollment_gen: 1,
        expires_at_unix: 0,
        ..bad_gen
    };
    assert!(matches!(
        bad_exp.canonical_bytes(),
        Err(DropError::InvalidAad(_))
    ));
}
