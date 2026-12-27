use escurel_offline_drop::hpke::{
    AeadSuite, HpkeContextR, HpkeContextS, decap_p256, derive_key_pair_p256,
    encap_p256_deterministic, open_base_single_shot, seal_base_single_shot,
};
use p256::SecretKey;
use p256::elliptic_curve::sec1::ToEncodedPoint;

fn unhex(s: &str) -> Vec<u8> {
    hex::decode(s).expect("valid hex")
}

/// Official RFC 9180 Appendix A.3.1:
/// Mode Base (0x00), DHKEM(P-256, HKDF-SHA256) (0x0010), HKDF-SHA256 (0x0001), AES-128-GCM (0x0001)
#[test]
fn rfc9180_appendix_a31_dhkem_p256_hkdf_sha256_aes128gcm_kat() {
    let info = unhex("4f6465206f6e2061204772656369616e2055726e"); // "Ode on a Grecian Urn"
    let ikm_e = unhex("4270e54ffd08d79d5928020af4686d8f6b7d35dbe470265f1f5aa22816ce860e");
    let sk_rm_bytes = unhex("f3ce7fdae57e1a310d87f1ebbde6f328be0a99cdbcadf4d6589cf29de4b8ffd2");
    let pk_rm_expected = unhex(
        "04fe8c19ce0905191ebc298a9245792531f26f0cece2460639e8bc39cb7f706a\
         826a779b4cf969b8a0e539c7f62fb3d30ad6aa8f80e30f1d128aafd68a2ce72ea0",
    );
    let enc_expected = unhex(
        "04a92719c6195d5085104f469a8b9814d5838ff72b60501e2c4466e5e67b325a\
         c98536d7b61a1af4b78e5b7f951c0900be863c403ce65c9bfcb9382657222d18c4",
    );
    let shared_secret_expected =
        unhex("c0d26aeab536609a572b07695d933b589dcf363ff9d93c93adea537aeabb8cb8");
    let key_expected = unhex("868c066ef58aae6dc589b6cfdd18f97e");
    let base_nonce_expected = unhex("4e0bc5018beba4bf004cca59");
    let exp_expected = unhex("14ad94af484a7ad3ef40e9f3be99ecc6fa9036df9d4920548424df127ee0d99f");
    let pt = b"Beauty is truth, truth beauty";
    let aad0 = b"Count-0";
    let ct0_expected = unhex(
        "5ad590bb8baa577f8619db35a36311226a896e7342a6d836d8b7bcd2f20b6c7f\
         9076ac232e3ab2523f39513434",
    );
    let aad1 = b"Count-1";
    let ct1_expected = unhex(
        "fa6f037b47fc21826b610172ca9637e82d6e5801eb31cbd3748271affd4ecb06\
         646e0329cbdf3c3cd655b28e82",
    );

    let sk_rm = SecretKey::from_slice(&sk_rm_bytes).expect("valid skRm");
    let pk_rm = sk_rm.public_key();
    assert_eq!(
        pk_rm.to_encoded_point(false).as_bytes(),
        pk_rm_expected.as_slice()
    );

    let (ss, enc) = encap_p256_deterministic(&pk_rm, &ikm_e).expect("encap");
    assert_eq!(enc.as_slice(), enc_expected.as_slice());
    assert_eq!(ss.as_slice(), shared_secret_expected.as_slice());
    let ss_r = decap_p256(&enc, &sk_rm).expect("decap");
    assert_eq!(ss_r, ss);

    let (enc2, mut ctx_s, sched_s) =
        HpkeContextS::setup_base_deterministic(AeadSuite::Aes128Gcm, &pk_rm, &info, &ikm_e)
            .expect("setup_s");
    assert_eq!(enc2.as_slice(), enc_expected.as_slice());
    assert_eq!(
        sched_s.shared_secret.as_slice(),
        shared_secret_expected.as_slice()
    );
    assert_eq!(sched_s.key, key_expected);
    assert_eq!(
        sched_s.base_nonce.as_slice(),
        base_nonce_expected.as_slice()
    );
    assert_eq!(sched_s.exporter_secret.as_slice(), exp_expected.as_slice());

    let ct0 = ctx_s.seal(aad0, pt).expect("seal0");
    assert_eq!(ct0, ct0_expected);
    let ct1 = ctx_s.seal(aad1, pt).expect("seal1");
    assert_eq!(ct1, ct1_expected);

    let (mut ctx_r, sched_r) =
        HpkeContextR::setup_base(AeadSuite::Aes128Gcm, &enc, &sk_rm, &info).expect("setup_r");
    assert_eq!(sched_r.key, key_expected);
    assert_eq!(
        sched_r.base_nonce.as_slice(),
        base_nonce_expected.as_slice()
    );
    assert_eq!(ctx_r.open(aad0, &ct0).expect("open0").as_slice(), pt);
    assert_eq!(ctx_r.open(aad1, &ct1).expect("open1").as_slice(), pt);
}

/// DHKEM(P-256, HKDF-SHA256) + HKDF-SHA256 + AES-256-GCM (production Escurel suite)
/// Cross-verified against RFC 9180 Appendix A.3.1 keys AND OpenSSL 4.1.1 HPKE!
#[test]
fn rfc9180_p256_hkdf_sha256_aes256gcm_and_openssl_interop_kat() {
    let info = b"Ode on a Grecian Urn";
    let ikm_e = unhex("4270e54ffd08d79d5928020af4686d8f6b7d35dbe470265f1f5aa22816ce860e");
    let sk_rm_bytes = unhex("f3ce7fdae57e1a310d87f1ebbde6f328be0a99cdbcadf4d6589cf29de4b8ffd2");
    let key_expected = unhex("642ebea3c09bfa219629599a318e0b88aa0a0996148df927dc5a981e22dabb86");
    let base_nonce_expected = unhex("883881320125125689d28047");
    let exp_expected = unhex("e54868e8e8aaaeb4f9c1d152240a1506a2f8d9db8743037f8ac3e58b44ea789c");
    let pt = b"Beauty is truth, truth beauty";
    let ct0_expected = unhex(
        "518c46e6810fbc55362f7d5995b0f54339d93664ca44e5c74d0f289c4f7983b4\
         781b193de04ad3319f177244de",
    );
    let ct1_expected = unhex(
        "0ade75da0a9487cc383b9e8a5205efdfd1ccb998d97870aa334aa3c5ba4afe9d\
         55e21fecec131510e5e91ddd4d",
    );

    let sk_rm = SecretKey::from_slice(&sk_rm_bytes).expect("valid skRm");
    let pk_rm = sk_rm.public_key();

    let (_enc, mut ctx_s, sched_s) =
        HpkeContextS::setup_base_deterministic(AeadSuite::Aes256Gcm, &pk_rm, info, &ikm_e)
            .expect("setup_s");
    assert_eq!(sched_s.key, key_expected);
    assert_eq!(
        sched_s.base_nonce.as_slice(),
        base_nonce_expected.as_slice()
    );
    assert_eq!(sched_s.exporter_secret.as_slice(), exp_expected.as_slice());
    assert_eq!(ctx_s.seal(b"Count-0", pt).expect("seal0"), ct0_expected);
    assert_eq!(ctx_s.seal(b"Count-1", pt).expect("seal1"), ct1_expected);

    // Real OpenSSL 4.1.1 / Python cryptography 51.0.1 HPKE ciphertext (empty AAD)
    let ossl_enc = unhex(
        "04fa1628ce50804628dd5184e2d3cbdbf214d6e61ad34a89fe0843b81e4e9a81\
         96db86348b85c40dc118f3201b49ecaa929266aa5c69b5de3479ae490684794adc",
    );
    let ossl_ct = unhex(
        "e62d093fb49fda31f68fdf302f01d0300a70428fd6dfea74c04ac62d13832e42\
         cd1dcb8ed65d01b6d1a300fb99",
    );
    let opened =
        open_base_single_shot(AeadSuite::Aes256Gcm, &ossl_enc, &sk_rm, info, b"", &ossl_ct)
            .expect("OpenSSL 4.1.1 HPKE ciphertext must open in pure Rust");
    assert_eq!(opened.as_slice(), pt);

    // Real OpenSSL 4.1.1 AES-128-GCM ciphertext too
    let ossl_enc128 = unhex(
        "04226bc4e972054708c2edf0d57123ac4961eb566f3757eed90532285aba6ad3\
         7ddc5112efeb45bf81f294b6b5d0fb020ea7db4ee128df3fa6fe5782a0760e549d",
    );
    let ossl_ct128 = unhex(
        "6d2616ce012a966452a7f8203ca03235193c5a8b999bdf4993f6672608bd6032\
         909cf0fb59a3e502de541385fd",
    );
    let opened128 = open_base_single_shot(
        AeadSuite::Aes128Gcm,
        &ossl_enc128,
        &sk_rm,
        info,
        b"",
        &ossl_ct128,
    )
    .expect("OpenSSL 4.1.1 AES-128-GCM HPKE ciphertext must open in pure Rust");
    assert_eq!(opened128.as_slice(), pt);

    // Randomized single-shot roundtrip & wrong-key rejection
    let (enc, ct) =
        seal_base_single_shot(AeadSuite::Aes256Gcm, &pk_rm, info, b"aad", b"hello").expect("seal");
    assert_eq!(
        open_base_single_shot(AeadSuite::Aes256Gcm, &enc, &sk_rm, info, b"aad", &ct)
            .expect("open")
            .as_slice(),
        b"hello"
    );
    let (wrong_sk, _) = derive_key_pair_p256(&[7u8; 32]).expect("wrong key");
    assert!(
        open_base_single_shot(AeadSuite::Aes256Gcm, &enc, &wrong_sk, info, b"aad", &ct).is_err()
    );
    assert!(open_base_single_shot(AeadSuite::Aes256Gcm, &enc, &sk_rm, info, b"bad", &ct).is_err());
}

#[test]
fn decap_rejects_malformed_or_compressed_enc_point() {
    let (sk, _) = derive_key_pair_p256(&[9u8; 32]).expect("keypair");
    assert!(decap_p256(&[0u8; 33], &sk).is_err());
    assert!(decap_p256(&[0x04; 65], &sk).is_err()); // off-curve
}
