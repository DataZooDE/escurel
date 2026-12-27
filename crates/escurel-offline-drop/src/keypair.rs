use std::fs::{self, File, OpenOptions};
use std::io::{Read as _, Write as _};
use std::path::Path;

use datazoo_link_core::{b64url_decode, b64url_encode, parse_strict_json, rand_hex, sha256};
use p256::elliptic_curve::sec1::ToEncodedPoint;
use p256::{PublicKey, SecretKey};
use rand_core::OsRng;
use serde::{Deserialize, Serialize};
use zeroize::{Zeroize, Zeroizing};

use crate::errors::{DropError, Result};

pub const HPKE_ALG_LABEL: &str = "DHKEM(P-256,HKDF-SHA256)/HKDF-SHA256/AES-256-GCM";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HpkePublicKeyDescriptor {
    pub node_id: String,
    pub enrollment_gen: u64,
    pub enc_kid: String,
    pub public_key_b64url: String,
    pub alg: String,
}

#[derive(Serialize, Deserialize)]
struct PersistedHpkeKeypair {
    node_id: String,
    enrollment_gen: u64,
    enc_kid: String,
    secret_key_b64url: String,
}

impl Drop for PersistedHpkeKeypair {
    fn drop(&mut self) {
        self.secret_key_b64url.zeroize();
    }
}

pub struct HpkeKeypair {
    node_id: String,
    enrollment_gen: u64,
    enc_kid: String,
    secret_key: SecretKey,
    public_key: PublicKey,
}

impl std::fmt::Debug for HpkeKeypair {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HpkeKeypair")
            .field("node_id", &self.node_id)
            .field("enrollment_gen", &self.enrollment_gen)
            .field("enc_kid", &self.enc_kid)
            .finish_non_exhaustive()
    }
}

fn compute_enc_kid(pk: &PublicKey) -> Result<String> {
    let ep = pk.to_encoded_point(false);
    let x = ep
        .x()
        .ok_or_else(|| DropError::InvalidKey("missing P-256 X coordinate".to_owned()))?;
    let y = ep
        .y()
        .ok_or_else(|| DropError::InvalidKey("missing P-256 Y coordinate".to_owned()))?;
    // RFC 7638 canonical JWK thumbprint for EC P-256
    let canon = format!(
        r#"{{"crv":"P-256","kty":"EC","x":"{}","y":"{}"}}"#,
        b64url_encode(x),
        b64url_encode(y)
    );
    Ok(b64url_encode(&sha256(canon.as_bytes())))
}

impl HpkeKeypair {
    pub fn generate(node_id: impl Into<String>, enrollment_gen: u64) -> Result<Self> {
        let node_id = node_id.into();
        if node_id.is_empty() || enrollment_gen == 0 {
            return Err(DropError::InvalidInput(
                "node_id must be non-empty and enrollment_gen > 0".to_owned(),
            ));
        }
        let secret_key = SecretKey::random(&mut OsRng);
        let public_key = secret_key.public_key();
        let enc_kid = compute_enc_kid(&public_key)?;
        Ok(Self {
            node_id,
            enrollment_gen,
            enc_kid,
            secret_key,
            public_key,
        })
    }

    pub fn from_secret_bytes(
        node_id: impl Into<String>,
        enrollment_gen: u64,
        sk_bytes: &[u8; 32],
    ) -> Result<Self> {
        let node_id = node_id.into();
        if node_id.is_empty() || enrollment_gen == 0 {
            return Err(DropError::InvalidInput(
                "node_id must be non-empty and enrollment_gen > 0".to_owned(),
            ));
        }
        let secret_key = SecretKey::from_slice(sk_bytes)
            .map_err(|_| DropError::InvalidKey("invalid P-256 secret scalar".to_owned()))?;
        let public_key = secret_key.public_key();
        let enc_kid = compute_enc_kid(&public_key)?;
        Ok(Self {
            node_id,
            enrollment_gen,
            enc_kid,
            secret_key,
            public_key,
        })
    }

    pub fn node_id(&self) -> &str {
        &self.node_id
    }

    pub fn enrollment_gen(&self) -> u64 {
        self.enrollment_gen
    }

    pub fn enc_kid(&self) -> &str {
        &self.enc_kid
    }

    pub fn public_key(&self) -> &PublicKey {
        &self.public_key
    }

    pub fn secret_key(&self) -> &SecretKey {
        &self.secret_key
    }

    pub fn public_key_sec1(&self) -> [u8; 65] {
        let ep = self.public_key.to_encoded_point(false);
        let mut out = [0u8; 65];
        out.copy_from_slice(ep.as_bytes());
        out
    }

    pub fn public_key_b64url(&self) -> String {
        b64url_encode(&self.public_key_sec1())
    }

    pub fn public_descriptor(&self) -> HpkePublicKeyDescriptor {
        HpkePublicKeyDescriptor {
            node_id: self.node_id.clone(),
            enrollment_gen: self.enrollment_gen,
            enc_kid: self.enc_kid.clone(),
            public_key_b64url: self.public_key_b64url(),
            alg: HPKE_ALG_LABEL.to_owned(),
        }
    }

    /// Atomically persists the HPKE keypair with `0600` permissions (POSIX), `sync_all`,
    /// atomic `rename`, and parent-directory `sync_all`.
    pub fn save_0600(&self, path: &Path) -> Result<()> {
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or_else(|| Path::new("."));
        fs::create_dir_all(parent).map_err(|e| DropError::IoError(format!("mkdir failed: {e}")))?;

        let raw_sk = Zeroizing::new(self.secret_key.to_bytes());
        let record = PersistedHpkeKeypair {
            node_id: self.node_id.clone(),
            enrollment_gen: self.enrollment_gen,
            enc_kid: self.enc_kid.clone(),
            secret_key_b64url: b64url_encode(raw_sk.as_slice()),
        };
        let bytes = Zeroizing::new(
            serde_json::to_vec_pretty(&record)
                .map_err(|_| DropError::CryptoError("keypair serialization failed".to_owned()))?,
        );

        if let Ok(existing_meta) = fs::symlink_metadata(path)
            && existing_meta.file_type().is_symlink()
        {
            return Err(DropError::IoError(
                "refusing to overwrite symlink at keypair path".to_owned(),
            ));
        }
        let tmp_path = parent.join(format!(
            ".{}.tmp.{}",
            path.file_name().and_then(|n| n.to_str()).unwrap_or("hpke"),
            rand_hex(8)
        ));

        let mut opts = OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut file = opts
            .open(&tmp_path)
            .map_err(|e| DropError::IoError(format!("temp file create failed: {e}")))?;
        let write_res = (|| -> std::io::Result<()> {
            file.write_all(&bytes)?;
            file.sync_all()?;
            Ok(())
        })();
        drop(file);
        if let Err(e) = write_res {
            let _ = fs::remove_file(&tmp_path);
            return Err(DropError::IoError(format!("temp write/fsync failed: {e}")));
        }
        if let Err(e) = fs::rename(&tmp_path, path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(DropError::IoError(format!("atomic rename failed: {e}")));
        }
        let dir = File::open(parent)
            .map_err(|e| DropError::IoError(format!("parent dir open failed: {e}")))?;
        dir.sync_all()
            .map_err(|e| DropError::IoError(format!("parent dir fsync failed: {e}")))?;
        Ok(())
    }

    /// Safely loads an HPKE keypair enforcing `O_NOFOLLOW`, regular file check, `0600` mode,
    /// strict duplicate-key JSON parsing, and recomputed `enc_kid` verification.
    pub fn load_0600(path: &Path) -> Result<Self> {
        let mut opts = OpenOptions::new();
        opts.read(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            opts.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
        }
        let mut file = opts
            .open(path)
            .map_err(|e| DropError::IoError(format!("safe keypair open failed: {e}")))?;
        let meta = file
            .metadata()
            .map_err(|e| DropError::IoError(format!("fstat failed: {e}")))?;
        if !meta.file_type().is_file() {
            return Err(DropError::IoError(
                "keypair path is not a regular file".to_owned(),
            ));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = meta.permissions().mode() & 0o777;
            if mode & 0o077 != 0 {
                return Err(DropError::PermissionError(format!(
                    "keypair file mode {mode:o} is too permissive (require 0600)"
                )));
            }
        }
        let mut raw = Zeroizing::new(Vec::new());
        file.read_to_end(&mut raw)
            .map_err(|e| DropError::IoError(format!("keypair read failed: {e}")))?;
        let _ = parse_strict_json(&raw)
            .map_err(|e| DropError::InvalidInput(format!("invalid keypair JSON: {e}")))?;
        let parsed: PersistedHpkeKeypair = serde_json::from_slice(&raw)
            .map_err(|_| DropError::InvalidInput("keypair schema mismatch".to_owned()))?;
        let sk_vec = Zeroizing::new(
            b64url_decode(&parsed.secret_key_b64url)
                .map_err(|_| DropError::InvalidKey("invalid secret key base64url".to_owned()))?,
        );
        let sk_arr: [u8; 32] = sk_vec
            .as_slice()
            .try_into()
            .map_err(|_| DropError::InvalidKey("secret key must be 32 bytes".to_owned()))?;
        let kp = Self::from_secret_bytes(parsed.node_id.clone(), parsed.enrollment_gen, &sk_arr)?;
        if kp.enc_kid != parsed.enc_kid {
            return Err(DropError::InvalidKey(
                "stored enc_kid thumbprint mismatch".to_owned(),
            ));
        }
        Ok(kp)
    }
}
