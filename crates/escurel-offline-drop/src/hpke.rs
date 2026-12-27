use hmac::{Hmac, Mac as _};
use p256::elliptic_curve::group::Group as _;
use p256::elliptic_curve::sec1::ToEncodedPoint;
use p256::{PublicKey, SecretKey};
use rand_core::{OsRng, RngCore as _};
use ring::aead::{AES_128_GCM, AES_256_GCM, Aad, LessSafeKey, Nonce, UnboundKey};
use sha2::Sha256;
use zeroize::{Zeroize, Zeroizing};

use crate::errors::{DropError, Result};

pub const MODE_BASE: u8 = 0x00;
pub const KEM_DHKEM_P256_HKDF_SHA256: u16 = 0x0010;
pub const KDF_HKDF_SHA256: u16 = 0x0001;

const HPKE_VERSION: &[u8] = b"HPKE-v1";
const KEM_SUITE_ID: [u8; 5] = [b'K', b'E', b'M', 0x00, 0x10];
const N_SECRET: usize = 32;
const N_ENC_P256: usize = 65;
const N_SK_P256: usize = 32;
const N_NONCE: usize = 12;
const N_H: usize = 32;

type HmacSha256 = Hmac<Sha256>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AeadSuite {
    Aes128Gcm,
    Aes256Gcm,
}

impl AeadSuite {
    pub const fn aead_id(self) -> u16 {
        match self {
            Self::Aes128Gcm => 0x0001,
            Self::Aes256Gcm => 0x0002,
        }
    }

    pub const fn key_len(self) -> usize {
        match self {
            Self::Aes128Gcm => 16,
            Self::Aes256Gcm => 32,
        }
    }

    pub const fn nonce_len(self) -> usize {
        N_NONCE
    }

    pub const fn tag_len(self) -> usize {
        16
    }

    fn hpke_suite_id(self) -> [u8; 10] {
        let kem = KEM_DHKEM_P256_HKDF_SHA256.to_be_bytes();
        let kdf = KDF_HKDF_SHA256.to_be_bytes();
        let aead = self.aead_id().to_be_bytes();
        [
            b'H', b'P', b'K', b'E', kem[0], kem[1], kdf[0], kdf[1], aead[0], aead[1],
        ]
    }

    fn ring_alg(self) -> &'static ring::aead::Algorithm {
        match self {
            Self::Aes128Gcm => &AES_128_GCM,
            Self::Aes256Gcm => &AES_256_GCM,
        }
    }
}

pub struct HpkeKeySchedule {
    pub shared_secret: [u8; N_SECRET],
    pub key: Vec<u8>,
    pub base_nonce: [u8; N_NONCE],
    pub exporter_secret: [u8; N_H],
}

impl std::fmt::Debug for HpkeKeySchedule {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HpkeKeySchedule")
            .field("key_len", &self.key.len())
            .finish_non_exhaustive()
    }
}

impl Drop for HpkeKeySchedule {
    fn drop(&mut self) {
        self.shared_secret.zeroize();
        self.key.zeroize();
        self.base_nonce.zeroize();
        self.exporter_secret.zeroize();
    }
}

pub struct HpkeContextS {
    aead: LessSafeKey,
    base_nonce: [u8; N_NONCE],
    seq: u64,
    exhausted: bool,
}

impl Drop for HpkeContextS {
    fn drop(&mut self) {
        self.base_nonce.zeroize();
    }
}

pub struct HpkeContextR {
    aead: LessSafeKey,
    base_nonce: [u8; N_NONCE],
    seq: u64,
    exhausted: bool,
}

impl Drop for HpkeContextR {
    fn drop(&mut self) {
        self.base_nonce.zeroize();
    }
}

fn hkdf_extract(salt: &[u8], ikm: &[u8]) -> Result<Zeroizing<[u8; N_H]>> {
    let zero_salt = [0u8; N_H];
    let key = if salt.is_empty() {
        zero_salt.as_slice()
    } else {
        salt
    };
    let mut mac = HmacSha256::new_from_slice(key)
        .map_err(|_| DropError::CryptoError("HKDF extract init failed".to_owned()))?;
    mac.update(ikm);
    let mut bytes = mac.finalize().into_bytes();
    let mut out = Zeroizing::new([0u8; N_H]);
    out.copy_from_slice(&bytes);
    bytes.zeroize();
    Ok(out)
}

fn hkdf_expand(prk: &[u8], info: &[u8], out_len: usize) -> Result<Zeroizing<Vec<u8>>> {
    if out_len > 255 * N_H {
        return Err(DropError::CryptoError(
            "HKDF expand length too large".to_owned(),
        ));
    }
    let mut out = Zeroizing::new(Vec::with_capacity(out_len));
    let mut t = Zeroizing::new(Vec::<u8>::new());
    let mut counter: u8 = 1;
    while out.len() < out_len {
        let mut mac = HmacSha256::new_from_slice(prk)
            .map_err(|_| DropError::CryptoError("HKDF expand init failed".to_owned()))?;
        mac.update(&t);
        mac.update(info);
        mac.update(&[counter]);
        let mut block = mac.finalize().into_bytes();
        t.clear();
        t.extend_from_slice(&block);
        block.zeroize();
        let remaining = out_len - out.len();
        out.extend_from_slice(&t[..remaining.min(t.len())]);
        counter = counter
            .checked_add(1)
            .ok_or_else(|| DropError::CryptoError("HKDF counter overflow".to_owned()))?;
    }
    Ok(out)
}

fn labeled_extract(
    suite_id: &[u8],
    salt: &[u8],
    label: &[u8],
    ikm: &[u8],
) -> Result<Zeroizing<[u8; N_H]>> {
    let mut labeled_ikm = Zeroizing::new(Vec::with_capacity(
        HPKE_VERSION.len() + suite_id.len() + label.len() + ikm.len(),
    ));
    labeled_ikm.extend_from_slice(HPKE_VERSION);
    labeled_ikm.extend_from_slice(suite_id);
    labeled_ikm.extend_from_slice(label);
    labeled_ikm.extend_from_slice(ikm);
    hkdf_extract(salt, &labeled_ikm)
}

fn labeled_expand(
    suite_id: &[u8],
    prk: &[u8],
    label: &[u8],
    info: &[u8],
    len: usize,
) -> Result<Zeroizing<Vec<u8>>> {
    let len_be = u16::try_from(len)
        .map_err(|_| DropError::CryptoError("labeled_expand length overflow".to_owned()))?
        .to_be_bytes();
    let mut labeled_info = Zeroizing::new(Vec::with_capacity(
        2 + HPKE_VERSION.len() + suite_id.len() + label.len() + info.len(),
    ));
    labeled_info.extend_from_slice(&len_be);
    labeled_info.extend_from_slice(HPKE_VERSION);
    labeled_info.extend_from_slice(suite_id);
    labeled_info.extend_from_slice(label);
    labeled_info.extend_from_slice(info);
    hkdf_expand(prk, &labeled_info, len)
}

fn extract_and_expand(dh: &[u8; 32], kem_context: &[u8]) -> Result<Zeroizing<[u8; N_SECRET]>> {
    let eae_prk = labeled_extract(&KEM_SUITE_ID, &[], b"eae_prk", dh)?;
    let ss_vec = labeled_expand(
        &KEM_SUITE_ID,
        eae_prk.as_slice(),
        b"shared_secret",
        kem_context,
        N_SECRET,
    )?;
    let mut ss = Zeroizing::new([0u8; N_SECRET]);
    ss.copy_from_slice(&ss_vec);
    Ok(ss)
}

fn p256_ecdh(sk: &SecretKey, pk: &PublicKey) -> Result<Zeroizing<[u8; 32]>> {
    let shared_proj = pk.to_projective() * sk.to_nonzero_scalar().as_ref();
    if bool::from(shared_proj.is_identity()) {
        return Err(DropError::InvalidKey(
            "ECDH yielded point at infinity".to_owned(),
        ));
    }
    let affine = shared_proj.to_affine();
    let ep = affine.to_encoded_point(false);
    let x = ep
        .x()
        .ok_or_else(|| DropError::CryptoError("missing ECDH X coordinate".to_owned()))?;
    let mut out = Zeroizing::new([0u8; 32]);
    out.copy_from_slice(x);
    Ok(out)
}

fn serialize_uncompressed_pk(pk: &PublicKey) -> Result<[u8; N_ENC_P256]> {
    let ep = pk.to_encoded_point(false);
    let bytes = ep.as_bytes();
    if bytes.len() != N_ENC_P256 || bytes[0] != 0x04 {
        return Err(DropError::InvalidKey(
            "expected 65-byte uncompressed P-256 point".to_owned(),
        ));
    }
    let mut out = [0u8; N_ENC_P256];
    out.copy_from_slice(bytes);
    Ok(out)
}

fn parse_uncompressed_pk(bytes: &[u8]) -> Result<PublicKey> {
    if bytes.len() != N_ENC_P256 || bytes[0] != 0x04 {
        return Err(DropError::InvalidKey(
            "encapsulated key must be a 65-byte uncompressed P-256 point".to_owned(),
        ));
    }
    let pk = PublicKey::from_sec1_bytes(bytes)
        .map_err(|_| DropError::InvalidKey("invalid P-256 public key point".to_owned()))?;
    if bool::from(pk.to_projective().is_identity()) {
        return Err(DropError::InvalidKey(
            "point at infinity rejected".to_owned(),
        ));
    }
    Ok(pk)
}

/// RFC 9180 Section 7.1.3 `DeriveKeyPair` for `DHKEM(P-256, HKDF-SHA256)`.
pub fn derive_key_pair_p256(ikm: &[u8]) -> Result<(SecretKey, PublicKey)> {
    let dkp_prk = labeled_extract(&KEM_SUITE_ID, &[], b"dkp_prk", ikm)?;
    for counter in 0u8..=u8::MAX {
        let candidate = labeled_expand(
            &KEM_SUITE_ID,
            dkp_prk.as_slice(),
            b"candidate",
            &[counter],
            N_SK_P256,
        )?;
        // Bitmask for P-256 is 0xff (RFC 9180 Section 7.1.3)
        if let Ok(sk) = SecretKey::from_slice(&candidate) {
            let pk = sk.public_key();
            return Ok((sk, pk));
        }
        if counter == u8::MAX {
            break;
        }
    }
    Err(DropError::CryptoError("DeriveKeyPairError".to_owned()))
}

/// Deterministic RFC 9180 `Encap` for `DHKEM(P-256, HKDF-SHA256)` (used by KAT tests).
pub fn encap_p256_deterministic(
    pk_r: &PublicKey,
    ikm_e: &[u8],
) -> Result<(Zeroizing<[u8; N_SECRET]>, [u8; N_ENC_P256])> {
    let (sk_e, pk_e) = derive_key_pair_p256(ikm_e)?;
    let dh = p256_ecdh(&sk_e, pk_r)?;
    let enc = serialize_uncompressed_pk(&pk_e)?;
    let pk_rm = serialize_uncompressed_pk(pk_r)?;
    let mut kem_context = [0u8; N_ENC_P256 * 2];
    kem_context[..N_ENC_P256].copy_from_slice(&enc);
    kem_context[N_ENC_P256..].copy_from_slice(&pk_rm);
    let ss = extract_and_expand(&dh, &kem_context)?;
    Ok((ss, enc))
}

/// Randomized RFC 9180 `Encap` for `DHKEM(P-256, HKDF-SHA256)`.
pub fn encap_p256(pk_r: &PublicKey) -> Result<(Zeroizing<[u8; N_SECRET]>, [u8; N_ENC_P256])> {
    let mut ikm_e = Zeroizing::new([0u8; N_SK_P256]);
    OsRng.fill_bytes(ikm_e.as_mut());
    encap_p256_deterministic(pk_r, ikm_e.as_slice())
}

/// RFC 9180 `Decap` for `DHKEM(P-256, HKDF-SHA256)`.
pub fn decap_p256(enc: &[u8], sk_r: &SecretKey) -> Result<Zeroizing<[u8; N_SECRET]>> {
    let pk_e = parse_uncompressed_pk(enc)?;
    let dh = p256_ecdh(sk_r, &pk_e)?;
    let pk_rm = serialize_uncompressed_pk(&sk_r.public_key())?;
    let mut kem_context = [0u8; N_ENC_P256 * 2];
    kem_context[..N_ENC_P256].copy_from_slice(enc);
    kem_context[N_ENC_P256..].copy_from_slice(&pk_rm);
    extract_and_expand(&dh, &kem_context)
}

/// RFC 9180 Section 5.1 `KeySchedule` for Mode Base (`0x00`).
pub fn key_schedule_base(
    suite: AeadSuite,
    shared_secret: &[u8; N_SECRET],
    info: &[u8],
) -> Result<HpkeKeySchedule> {
    let suite_id = suite.hpke_suite_id();
    let psk_id_hash = labeled_extract(&suite_id, &[], b"psk_id_hash", &[])?;
    let info_hash = labeled_extract(&suite_id, &[], b"info_hash", info)?;
    let mut ctx = [0u8; 1 + N_H + N_H];
    ctx[0] = MODE_BASE;
    ctx[1..1 + N_H].copy_from_slice(psk_id_hash.as_slice());
    ctx[1 + N_H..].copy_from_slice(info_hash.as_slice());

    let secret = labeled_extract(&suite_id, shared_secret, b"secret", &[])?;
    let key_z = labeled_expand(&suite_id, secret.as_slice(), b"key", &ctx, suite.key_len())?;
    let nonce_z = labeled_expand(&suite_id, secret.as_slice(), b"base_nonce", &ctx, N_NONCE)?;
    let exp_z = labeled_expand(&suite_id, secret.as_slice(), b"exp", &ctx, N_H)?;

    let mut base_nonce = [0u8; N_NONCE];
    base_nonce.copy_from_slice(&nonce_z);
    let mut exporter_secret = [0u8; N_H];
    exporter_secret.copy_from_slice(&exp_z);
    Ok(HpkeKeySchedule {
        shared_secret: *shared_secret,
        key: key_z.to_vec(),
        base_nonce,
        exporter_secret,
    })
}

fn compute_nonce(base_nonce: &[u8; N_NONCE], seq: u64) -> [u8; N_NONCE] {
    let mut nonce = *base_nonce;
    let seq_be = seq.to_be_bytes();
    for i in 0..8 {
        nonce[N_NONCE - 8 + i] ^= seq_be[i];
    }
    nonce
}

fn make_aead_key(suite: AeadSuite, key_bytes: &[u8]) -> Result<LessSafeKey> {
    let unbound = UnboundKey::new(suite.ring_alg(), key_bytes)
        .map_err(|_| DropError::CryptoError("AEAD key initialization failed".to_owned()))?;
    Ok(LessSafeKey::new(unbound))
}

impl HpkeContextS {
    pub fn setup_base_deterministic(
        suite: AeadSuite,
        pk_r: &PublicKey,
        info: &[u8],
        ikm_e: &[u8],
    ) -> Result<([u8; N_ENC_P256], Self, HpkeKeySchedule)> {
        let (ss, enc) = encap_p256_deterministic(pk_r, ikm_e)?;
        let sched = key_schedule_base(suite, &ss, info)?;
        let aead = make_aead_key(suite, &sched.key)?;
        Ok((
            enc,
            Self {
                aead,
                base_nonce: sched.base_nonce,
                seq: 0,
                exhausted: false,
            },
            sched,
        ))
    }

    pub fn setup_base(
        suite: AeadSuite,
        pk_r: &PublicKey,
        info: &[u8],
    ) -> Result<([u8; N_ENC_P256], Self)> {
        let (ss, enc) = encap_p256(pk_r)?;
        let sched = key_schedule_base(suite, &ss, info)?;
        let aead = make_aead_key(suite, &sched.key)?;
        Ok((
            enc,
            Self {
                aead,
                base_nonce: sched.base_nonce,
                seq: 0,
                exhausted: false,
            },
        ))
    }

    pub fn seal(&mut self, aad: &[u8], pt: &[u8]) -> Result<Vec<u8>> {
        if self.exhausted {
            return Err(DropError::CryptoError(
                "HPKE nonce sequence exhausted".to_owned(),
            ));
        }
        let nonce_bytes = compute_nonce(&self.base_nonce, self.seq);
        let nonce = Nonce::assume_unique_for_key(nonce_bytes);
        let mut buf = Zeroizing::new(Vec::with_capacity(pt.len().saturating_add(16)));
        buf.extend_from_slice(pt);
        self.aead
            .seal_in_place_append_tag(nonce, Aad::from(aad), &mut *buf)
            .map_err(|_| DropError::CryptoError("HPKE AEAD seal failed".to_owned()))?;
        if self.seq == u64::MAX {
            self.exhausted = true;
        } else {
            self.seq += 1;
        }
        Ok(std::mem::take(&mut *buf))
    }
}

impl HpkeContextR {
    pub fn setup_base(
        suite: AeadSuite,
        enc: &[u8],
        sk_r: &SecretKey,
        info: &[u8],
    ) -> Result<(Self, HpkeKeySchedule)> {
        let ss = decap_p256(enc, sk_r)?;
        let sched = key_schedule_base(suite, &ss, info)?;
        let aead = make_aead_key(suite, &sched.key)?;
        Ok((
            Self {
                aead,
                base_nonce: sched.base_nonce,
                seq: 0,
                exhausted: false,
            },
            sched,
        ))
    }

    pub fn open(&mut self, aad: &[u8], ct: &[u8]) -> Result<Zeroizing<Vec<u8>>> {
        if self.exhausted {
            return Err(DropError::CryptoError(
                "HPKE nonce sequence exhausted".to_owned(),
            ));
        }
        let nonce_bytes = compute_nonce(&self.base_nonce, self.seq);
        let nonce = Nonce::assume_unique_for_key(nonce_bytes);
        let mut buf = Zeroizing::new(ct.to_vec());
        let pt_len = self
            .aead
            .open_in_place(nonce, Aad::from(aad), &mut buf)
            .map_err(|_| DropError::CryptoError("HPKE AEAD authentication failed".to_owned()))?
            .len();
        buf.truncate(pt_len);
        if self.seq == u64::MAX {
            self.exhausted = true;
        } else {
            self.seq += 1;
        }
        Ok(buf)
    }
}

pub fn seal_base_single_shot(
    suite: AeadSuite,
    pk_r: &PublicKey,
    info: &[u8],
    aad: &[u8],
    pt: &[u8],
) -> Result<([u8; N_ENC_P256], Vec<u8>)> {
    let (enc, mut ctx) = HpkeContextS::setup_base(suite, pk_r, info)?;
    let ct = ctx.seal(aad, pt)?;
    Ok((enc, ct))
}

pub fn open_base_single_shot(
    suite: AeadSuite,
    enc: &[u8],
    sk_r: &SecretKey,
    info: &[u8],
    aad: &[u8],
    ct: &[u8],
) -> Result<Zeroizing<Vec<u8>>> {
    let (mut ctx, _sched) = HpkeContextR::setup_base(suite, enc, sk_r, info)?;
    ctx.open(aad, ct)
}
