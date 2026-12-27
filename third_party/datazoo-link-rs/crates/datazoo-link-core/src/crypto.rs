use std::collections::BTreeMap;

use hmac::{Hmac, Mac as _};
use p256::ecdsa::signature::{Signer as _, Verifier as _};
use p256::ecdsa::{Signature, SigningKey, VerifyingKey};
use p256::elliptic_curve::generic_array::GenericArray;
use p256::elliptic_curve::sec1::FromEncodedPoint;
use p256::pkcs8::{DecodePrivateKey, DecodePublicKey, EncodePrivateKey, EncodePublicKey, LineEnding};
use p256::{EncodedPoint, PublicKey, SecretKey};
use rand_core::{OsRng, RngCore as _};
use serde::{Deserialize, Serialize};
use sha2::{Digest as _, Sha256};

use crate::encoding::{b64url_decode, b64url_encode, ct_equals_str, hex_encode};
use crate::errors::{ErrorCode, LinkError, Result};
use crate::strict_json::JsonValue;

pub fn rand_bytes(n: usize) -> Vec<u8> {
    let mut buf = vec![0u8; n];
    OsRng.fill_bytes(&mut buf);
    buf
}

pub fn rand_hex(n: usize) -> String {
    hex_encode(&rand_bytes(n))
}

pub fn sha256(input: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(input);
    hasher.finalize().into()
}

pub fn sha256_hex(input: &[u8]) -> String {
    hex_encode(&sha256(input))
}

pub fn hmac_sha256(key: &[u8], msg: &[u8]) -> Result<[u8; 32]> {
    let mut mac = <Hmac<Sha256>>::new_from_slice(key)
        .map_err(|_| LinkError::new(ErrorCode::CryptoFailure, "HMAC-SHA256 init failed"))?;
    mac.update(msg);
    Ok(mac.finalize().into_bytes().into())
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Jwk {
    pub kty: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub kid: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub alg: String,
    #[serde(default, skip_serializing_if = "String::is_empty", rename = "use")]
    pub key_use: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub crv: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub x: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub y: String,
}

impl Jwk {
    pub fn is_p256(&self) -> bool {
        self.kty == "EC" && self.crv == "P-256"
    }

    pub fn from_json_value(v: &JsonValue) -> Result<Self> {
        let obj = v.as_object().ok_or_else(|| {
            LinkError::new(ErrorCode::MalformedInput, "JWK must be a JSON object")
        })?;
        let get_s = |k: &str| -> Result<String> {
            match obj.get(k) {
                None => Ok(String::new()),
                Some(JsonValue::String(s)) => Ok(s.clone()),
                Some(_) => Err(LinkError::new(
                    ErrorCode::MalformedInput,
                    format!("JWK field '{k}' must be a string"),
                )),
            }
        };
        Ok(Self {
            kty: get_s("kty")?,
            kid: get_s("kid")?,
            alg: get_s("alg")?,
            key_use: get_s("use")?,
            crv: get_s("crv")?,
            x: get_s("x")?,
            y: get_s("y")?,
        })
    }

    pub fn to_json_value(&self) -> JsonValue {
        let mut m = BTreeMap::new();
        let mut put = |k: &str, v: &str| {
            if !v.is_empty() {
                m.insert(k.to_owned(), JsonValue::String(v.to_owned()));
            }
        };
        put("kty", &self.kty);
        put("kid", &self.kid);
        put("alg", &self.alg);
        put("use", &self.key_use);
        put("crv", &self.crv);
        put("x", &self.x);
        put("y", &self.y);
        JsonValue::Object(m)
    }

    pub fn to_verifying_key(&self) -> Result<VerifyingKey> {
        if !self.is_p256() {
            return Err(LinkError::new(
                ErrorCode::CryptoFailure,
                "JWK must be EC P-256",
            ));
        }
        let x = b64url_decode(&self.x)?;
        let y = b64url_decode(&self.y)?;
        ec_public_from_xy(&x, &y)
    }
}

/// Generates a fresh P-256 private signing key.
pub fn ec_generate() -> SigningKey {
    SigningKey::random(&mut OsRng)
}

/// Encodes a P-256 private key to PKCS#8 PEM.
pub fn ec_private_pem(key: &SigningKey) -> Result<String> {
    let secret: SecretKey = SecretKey::from(key.as_nonzero_scalar());
    secret
        .to_pkcs8_pem(LineEnding::LF)
        .map(|z| z.to_string())
        .map_err(|_| LinkError::new(ErrorCode::CryptoFailure, "PEM write failed"))
}

/// Parses a P-256 private key from PKCS#8 or SEC1 PEM.
pub fn ec_private_from_pem(pem: &str) -> Result<SigningKey> {
    if let Ok(sk) = SigningKey::from_pkcs8_pem(pem) {
        return Ok(sk);
    }
    let secret = SecretKey::from_sec1_pem(pem)
        .map_err(|_| LinkError::new(ErrorCode::CryptoFailure, "cannot parse P-256 private key PEM"))?;
    Ok(SigningKey::from(secret))
}

/// Parses a P-256 public key from SubjectPublicKeyInfo PEM.
pub fn public_from_pem(pem: &str) -> Result<VerifyingKey> {
    VerifyingKey::from_public_key_pem(pem)
        .map_err(|_| LinkError::new(ErrorCode::CryptoFailure, "cannot parse P-256 public key PEM"))
}

/// Encodes a P-256 public key to SubjectPublicKeyInfo PEM.
pub fn public_to_pem(key: &VerifyingKey) -> Result<String> {
    key.to_public_key_pem(LineEnding::LF)
        .map_err(|_| LinkError::new(ErrorCode::CryptoFailure, "public PEM write failed"))
}

/// Builds and validates an on-curve P-256 `VerifyingKey` from exact 32-byte affine `(x, y)` coordinates.
pub fn ec_public_from_xy(x: &[u8], y: &[u8]) -> Result<VerifyingKey> {
    if x.len() != 32 || y.len() != 32 {
        return Err(LinkError::new(
            ErrorCode::CryptoFailure,
            "P-256 coordinates must be exactly 32 bytes each",
        ));
    }
    let point = EncodedPoint::from_affine_coordinates(
        GenericArray::from_slice(x),
        GenericArray::from_slice(y),
        false,
    );
    let pk_opt = PublicKey::from_encoded_point(&point);
    let pk: PublicKey = Option::from(pk_opt).ok_or_else(|| {
        LinkError::new(
            ErrorCode::CryptoFailure,
            "point is not a valid P-256 public key",
        )
    })?;
    Ok(VerifyingKey::from(&pk))
}

/// Extracts exact 32-byte affine `(x, y)` coordinates from a P-256 `VerifyingKey`.
pub fn ec_xy(key: &VerifyingKey) -> Result<([u8; 32], [u8; 32])> {
    let ep = key.to_encoded_point(false);
    let x = ep
        .x()
        .ok_or_else(|| LinkError::new(ErrorCode::CryptoFailure, "missing X coordinate"))?;
    let y = ep
        .y()
        .ok_or_else(|| LinkError::new(ErrorCode::CryptoFailure, "missing Y coordinate"))?;
    let mut xb = [0u8; 32];
    let mut yb = [0u8; 32];
    xb.copy_from_slice(x);
    yb.copy_from_slice(y);
    Ok((xb, yb))
}

/// Signs `msg` using ES256 (P-256 + SHA-256), returning raw 64-byte `r || s`.
pub fn es256_sign(priv_key: &SigningKey, msg: &[u8]) -> [u8; 64] {
    let sig: Signature = priv_key.sign(msg);
    let bytes = sig.to_bytes();
    let mut out = [0u8; 64];
    out.copy_from_slice(&bytes);
    out
}

/// Strictly verifies a raw 64-byte `r || s` ES256 signature (rejects DER or non-64-byte lengths).
pub fn es256_verify(pub_key: &VerifyingKey, msg: &[u8], sig64: &[u8]) -> bool {
    if sig64.len() != 64 {
        return false;
    }
    let Ok(sig) = Signature::from_slice(sig64) else {
        return false;
    };
    pub_key.verify(msg, &sig).is_ok()
}

/// Recomputes RFC 7638 JWK thumbprint for a validated EC P-256 public key.
pub fn thumbprint(pub_key: &VerifyingKey) -> Result<String> {
    let (x, y) = ec_xy(pub_key)?;
    let canon = format!(
        r#"{{"crv":"P-256","kty":"EC","x":"{}","y":"{}"}}"#,
        b64url_encode(&x),
        b64url_encode(&y)
    );
    Ok(b64url_encode(&sha256(canon.as_bytes())))
}

/// Recomputes RFC 7638 JWK thumbprint from a JWK (never trusting `jwk.kid`).
pub fn jwk_thumbprint(jwk: &Jwk) -> Result<String> {
    let vk = jwk.to_verifying_key()?;
    thumbprint(&vk)
}

/// Builds a canonical EC P-256 JWK with `kid` set to the recomputed RFC 7638 thumbprint.
pub fn jwk_from_ec(pub_key: &VerifyingKey) -> Result<Jwk> {
    let (x, y) = ec_xy(pub_key)?;
    let tp = thumbprint(pub_key)?;
    Ok(Jwk {
        kty: "EC".to_owned(),
        kid: tp,
        alg: "ES256".to_owned(),
        key_use: "sig".to_owned(),
        crv: "P-256".to_owned(),
        x: b64url_encode(&x),
        y: b64url_encode(&y),
    })
}

/// Constant-time membership check against a set of non-empty root key thumbprints.
pub fn pin_set_contains_ct(pins: &std::collections::BTreeSet<String>, candidate: &str) -> bool {
    let mut found = false;
    for pin in pins {
        if !pin.is_empty() && ct_equals_str(pin, candidate) {
            found = true;
        }
    }
    found
}

/// Pure Layer-1 ES256 signer trait.
pub trait CoreSigner: Send + Sync {
    fn sign_es256(&self, msg: &[u8]) -> Result<[u8; 64]>;
    fn kid(&self) -> &str;
    fn public_keys(&self) -> Vec<Jwk>;
}

/// In-memory P-256 software signer implementing `CoreSigner`.
#[derive(Debug, Clone)]
pub struct LocalSigner {
    key: SigningKey,
    kid: String,
    jwk: Jwk,
}

impl LocalSigner {
    pub fn generate() -> Result<Self> {
        Self::from_signing_key(ec_generate())
    }

    pub fn from_signing_key(key: SigningKey) -> Result<Self> {
        let vk = *key.verifying_key();
        let jwk = jwk_from_ec(&vk)?;
        let kid = jwk.kid.clone();
        Ok(Self { key, kid, jwk })
    }

    pub fn from_pem(pem: &str) -> Result<Self> {
        Self::from_signing_key(ec_private_from_pem(pem)?)
    }

    pub fn verifying_key(&self) -> VerifyingKey {
        *self.key.verifying_key()
    }
}

impl CoreSigner for LocalSigner {
    fn sign_es256(&self, msg: &[u8]) -> Result<[u8; 64]> {
        Ok(es256_sign(&self.key, msg))
    }

    fn kid(&self) -> &str {
        &self.kid
    }

    fn public_keys(&self) -> Vec<Jwk> {
        vec![self.jwk.clone()]
    }
}
