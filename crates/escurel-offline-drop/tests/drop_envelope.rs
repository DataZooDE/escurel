use datazoo_link_core::ec_generate;
use escurel_offline_drop::{
    DEFAULT_DROP_TTL_SEC, DROP_MAX_CHUNK_BYTES, DROP_MAX_PARTS, DROP_MAX_TOTAL_BYTES, DropAad,
    DropError, DropPartMeta, ExpectedDropContext, HpkeKeypair, open_drop,
    reassemble_and_verify_parts, seal_drop, sign_inner_capture_request, validate_drop_metadata,
};

fn make_fixture() -> (
    HpkeKeypair,
    p256::ecdsa::SigningKey,
    DropAad,
    escurel_offline_drop::DropInnerPayload,
    Vec<u8>,
    i64,
) {
    let now = 1_760_000_000i64;
    let kp = HpkeKeypair::generate("node-laptop-1", 3).expect("hpke keypair");
    let sender_sk = ec_generate();
    let content = b"Quarterly report markdown body".to_vec();
    let aad = DropAad {
        tenant: "tenant-1".to_owned(),
        target_node_id: "node-laptop-1".to_owned(),
        enc_kid: kp.enc_kid().to_owned(),
        enrollment_gen: 3,
        workspace: "personal".to_owned(),
        sender_device_id: "phone-alice-1".to_owned(),
        event_id: "evt-001".to_owned(),
        expires_at_unix: now + DEFAULT_DROP_TTL_SEC,
    };
    let inner = sign_inner_capture_request(
        &sender_sk,
        &aad,
        "phone-alice-1",
        "alice@example.com",
        "personal",
        "evt-001",
        now - 10,
        &content,
        "report.md",
        "text/markdown",
        Some("notes".to_owned()),
    )
    .expect("sign inner");
    (kp, sender_sk, aad, inner, content, now)
}

#[test]
fn hpke_keypair_0600_persistence_and_permission_enforcement() {
    let dir = tempfile::tempdir().expect("tempdir");
    let path = dir.path().join("hpke_key.json");
    let kp = HpkeKeypair::generate("node-1", 7).expect("gen");
    kp.save_0600(&path).expect("save 0600");
    let loaded = HpkeKeypair::load_0600(&path).expect("load 0600");
    assert_eq!(loaded.enc_kid(), kp.enc_kid());
    assert_eq!(loaded.enrollment_gen(), 7);
    assert_eq!(loaded.node_id(), "node-1");
    assert_eq!(loaded.public_key_sec1(), kp.public_key_sec1());

    // Overwrite existing keypair atomically and verify reload sees the replacement.
    let kp2 = HpkeKeypair::generate("node-1", 8).expect("gen 2");
    kp2.save_0600(&path).expect("overwrite save 0600");
    let reloaded = HpkeKeypair::load_0600(&path).expect("reload overwritten");
    assert_eq!(reloaded.enc_kid(), kp2.enc_kid());
    assert_eq!(reloaded.enrollment_gen(), 8);

    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        let err = HpkeKeypair::load_0600(&path).expect_err("must reject 0644");
        assert!(matches!(err, DropError::PermissionError(_)));
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();

        let sym = dir.path().join("hpke_sym.json");
        std::os::unix::fs::symlink(&path, &sym).unwrap();
        assert!(HpkeKeypair::load_0600(&sym).is_err());
        assert!(kp.save_0600(&sym).is_err());
    }
}

#[test]
fn rejects_untrusted_oversized_drop_metadata_and_expiry_overflow() {
    let (kp, sender_sk, mut aad, inner, content, now) = make_fixture();
    let (mut env, _parts) = seal_drop(
        kp.public_key(),
        kp.enc_kid(),
        aad.clone(),
        &inner,
        &content,
        now,
    )
    .expect("seal");

    // usize::MAX total_ciphertext_bytes MUST fail cleanly without OOM/panic!
    let err = reassemble_and_verify_parts(&env.parts, &[], usize::MAX, &env.ciphertext_sha256)
        .expect_err("must reject usize::MAX");
    assert!(matches!(err, DropError::ChunkError(_)));

    env.total_ciphertext_bytes = DROP_MAX_TOTAL_BYTES + 1;
    assert!(matches!(
        validate_drop_metadata(&env).expect_err("must reject oversized total"),
        DropError::ChunkError(_)
    ));

    // Too many parts rejected
    env.total_ciphertext_bytes = DROP_MAX_PARTS + 1;
    env.parts = (0..=DROP_MAX_PARTS as u32)
        .map(|i| DropPartMeta {
            index: i,
            len: 1,
            sha256: "0".repeat(64),
        })
        .collect();
    assert!(matches!(
        validate_drop_metadata(&env).expect_err("must reject too many parts"),
        DropError::ChunkError(_)
    ));

    // Signed i64 overflow on TTL check handled cleanly (no panic)
    aad.expires_at_unix = i64::MAX;
    assert!(matches!(
        seal_drop(
            kp.public_key(),
            kp.enc_kid(),
            aad,
            &inner,
            &content,
            i64::MIN
        )
        .expect_err("must reject huge TTL without overflow"),
        DropError::InvalidAad(_)
    ));
    let _ = sender_sk;
}

#[test]
fn seal_and_open_drop_roundtrip_and_large_multichunk_payload() {
    let (kp, sender_sk, aad, inner, content, now) = make_fixture();
    let (env, parts) =
        seal_drop(kp.public_key(), kp.enc_kid(), aad, &inner, &content, now).expect("seal");
    assert_eq!(parts.len(), 1);
    let expected = ExpectedDropContext {
        tenant: "tenant-1".to_owned(),
        target_node_id: "node-laptop-1".to_owned(),
    };
    let (opened_inner, opened_bytes) =
        open_drop(&kp, &env, &parts, &expected, sender_sk.verifying_key(), now).expect("open");
    assert_eq!(opened_inner, inner);
    assert_eq!(opened_bytes, content);

    // Multi-chunk 5 MiB payload -> 3 chunks, each <= 2 MiB
    let big = vec![0xABu8; (5 << 20) + 123];
    let big_aad = DropAad {
        event_id: "evt-big".to_owned(),
        ..env.aad.clone()
    };
    let big_inner = sign_inner_capture_request(
        &sender_sk,
        &big_aad,
        "phone-alice-1",
        "alice@example.com",
        "personal",
        "evt-big",
        now - 5,
        &big,
        "scan.pdf",
        "application/pdf",
        None,
    )
    .expect("sign big");
    let (big_env, big_parts) = seal_drop(
        kp.public_key(),
        kp.enc_kid(),
        big_aad,
        &big_inner,
        &big,
        now,
    )
    .expect("seal big");
    assert_eq!(big_parts.len(), 3);
    assert!(
        big_parts
            .iter()
            .all(|p| p.bytes.len() <= DROP_MAX_CHUNK_BYTES)
    );
    let (_oi, ob) = open_drop(
        &kp,
        &big_env,
        &big_parts,
        &expected,
        sender_sk.verifying_key(),
        now,
    )
    .expect("open big");
    assert_eq!(ob.len(), big.len());
    assert_eq!(ob, big);
}

#[test]
fn open_drop_rejects_wrong_key_tampered_aad_wrong_workspace_wrong_sender_expired_and_bad_sig() {
    let (kp, sender_sk, aad, inner, content, now) = make_fixture();
    let (env, parts) =
        seal_drop(kp.public_key(), kp.enc_kid(), aad, &inner, &content, now).expect("seal");
    let expected = ExpectedDropContext {
        tenant: "tenant-1".to_owned(),
        target_node_id: "node-laptop-1".to_owned(),
    };

    // Wrong HPKE key
    let wrong_kp = HpkeKeypair::generate("node-laptop-1", 3).expect("wrong kp");
    assert!(
        open_drop(
            &wrong_kp,
            &env,
            &parts,
            &expected,
            sender_sk.verifying_key(),
            now
        )
        .is_err()
    );

    // Wrong workspace (tampered AAD)
    let mut bad_ws = env.clone();
    bad_ws.aad.workspace = "shared".to_owned();
    assert!(
        open_drop(
            &kp,
            &bad_ws,
            &parts,
            &expected,
            sender_sk.verifying_key(),
            now
        )
        .is_err()
    );

    // Wrong sender (tampered AAD)
    let mut bad_sender = env.clone();
    bad_sender.aad.sender_device_id = "phone-mallory".to_owned();
    assert!(
        open_drop(
            &kp,
            &bad_sender,
            &parts,
            &expected,
            sender_sk.verifying_key(),
            now
        )
        .is_err()
    );

    // Tampered target node / tenant / enrollment_gen
    let wrong_node = ExpectedDropContext {
        tenant: "tenant-1".to_owned(),
        target_node_id: "node-other".to_owned(),
    };
    assert!(
        open_drop(
            &kp,
            &env,
            &parts,
            &wrong_node,
            sender_sk.verifying_key(),
            now
        )
        .is_err()
    );

    // Expired drop
    let expired_err = open_drop(
        &kp,
        &env,
        &parts,
        &expected,
        sender_sk.verifying_key(),
        env.aad.expires_at_unix,
    )
    .unwrap_err();
    assert!(matches!(expired_err, DropError::Expired));

    // Wrong sender ES256 verifying key
    let other_sender = ec_generate();
    assert!(
        open_drop(
            &kp,
            &env,
            &parts,
            &expected,
            other_sender.verifying_key(),
            now
        )
        .is_err()
    );

    // Tampered chunk SHA-256 / ciphertext byte
    let mut bad_parts = parts.clone();
    bad_parts[0].bytes[0] ^= 0xFF;
    assert!(matches!(
        open_drop(
            &kp,
            &env,
            &bad_parts,
            &expected,
            sender_sk.verifying_key(),
            now
        )
        .unwrap_err(),
        DropError::ChunkError(_)
    ));

    // Cross-node re-seal attack: Node A tries to re-seal Alice's inner payload under Node B's HPKE key!
    let node_b_kp = HpkeKeypair::generate("node-laptop-b", 1).expect("node b kp");
    let reseal_aad = DropAad {
        target_node_id: "node-laptop-b".to_owned(),
        enc_kid: node_b_kp.enc_kid().to_owned(),
        enrollment_gen: 1,
        ..env.aad.clone()
    };
    assert!(matches!(
        seal_drop(
            node_b_kp.public_key(),
            node_b_kp.enc_kid(),
            reseal_aad,
            &inner,
            &content,
            now
        )
        .expect_err("re-seal under Node B must be rejected by aad_sha256 binding"),
        DropError::InvalidAad(_)
    ));

    // seal_drop rejects > DROP_MAX_TOTAL_BYTES upfront
    let huge_content = vec![0u8; DROP_MAX_TOTAL_BYTES];
    let huge_aad = DropAad {
        event_id: "evt-huge".to_owned(),
        ..env.aad.clone()
    };
    let huge_inner = sign_inner_capture_request(
        &sender_sk,
        &huge_aad,
        "phone-alice-1",
        "alice@example.com",
        "personal",
        "evt-huge",
        now - 1,
        &huge_content,
        "huge.bin",
        "application/octet-stream",
        None,
    )
    .expect("sign huge");
    assert!(matches!(
        seal_drop(
            kp.public_key(),
            kp.enc_kid(),
            huge_aad,
            &huge_inner,
            &huge_content,
            now
        )
        .expect_err("oversized seal_drop must fail upfront"),
        DropError::ChunkError(_)
    ));

    // Bad inner ES256 signature sealed inside valid HPKE envelope
    let mut forged_inner = inner.clone();
    forged_inner.sender_sub = "admin@example.com".to_owned();
    let (forged_env, forged_parts) = seal_drop(
        kp.public_key(),
        kp.enc_kid(),
        env.aad.clone(),
        &forged_inner,
        &content,
        now,
    )
    .expect("seal forged");
    let sig_err = open_drop(
        &kp,
        &forged_env,
        &forged_parts,
        &expected,
        sender_sk.verifying_key(),
        now,
    )
    .unwrap_err();
    assert!(matches!(sig_err, DropError::InvalidSignature(_)));
}
