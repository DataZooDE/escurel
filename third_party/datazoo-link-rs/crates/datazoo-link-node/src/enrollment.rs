use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use datazoo_link_core::{
    b64std_decode, b64std_encode, ct_equals_str, is_loopback_host, parse_strict_json, parse_url,
    validate_pinned_trust_bundle, ErrorCode, JsonValue, LinkError, Result, TrustBundle,
};
use fs2::FileExt;
use serde::{Deserialize, Serialize};
use zeroize::Zeroize;

#[derive(Clone, Serialize, Deserialize)]
pub struct CloudEnrollment {
    pub gateway_origin: String,
    pub link_url: String,
    pub tenant_id: String,
    #[serde(default)]
    pub org_name: String,
    pub outpost_id: String,
    pub enrollment_gen: u64,
    #[serde(default)]
    pub account_issuer: String,
    #[serde(default)]
    pub owner_sub: String,
    #[serde(default)]
    pub outpost_privkey_pem: String,
    pub trust_bundle: TrustBundle,
    #[serde(default)]
    pub active: bool,
}

impl std::fmt::Debug for CloudEnrollment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CloudEnrollment")
            .field("gateway_origin", &self.gateway_origin)
            .field("link_url", &self.link_url)
            .field("tenant_id", &self.tenant_id)
            .field("outpost_id", &self.outpost_id)
            .field("enrollment_gen", &self.enrollment_gen)
            .field("active", &self.active)
            .field("has_privkey", &!self.outpost_privkey_pem.is_empty())
            .finish()
    }
}

impl Drop for CloudEnrollment {
    fn drop(&mut self) {
        self.outpost_privkey_pem.zeroize();
    }
}

pub fn validate_enrollment(
    enrollment: &CloudEnrollment,
    require_private_key: bool,
    allow_insecure_transport: bool,
) -> Result<()> {
    let origin = parse_url(&enrollment.gateway_origin)?;
    if origin.scheme != "https"
        && !(allow_insecure_transport && origin.scheme == "http" && is_loopback_host(&origin.host))
    {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "enrollment: gateway_origin must use https://",
        ));
    }
    let link = parse_url(&enrollment.link_url)?;
    if link.scheme != "wss"
        && !(allow_insecure_transport && link.scheme == "ws" && is_loopback_host(&link.host))
    {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "enrollment: link_url must use wss://",
        ));
    }
    if enrollment.tenant_id.is_empty() || enrollment.outpost_id.is_empty() {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "enrollment: tenant_id and outpost_id are required",
        ));
    }
    if enrollment.enrollment_gen == 0 {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "enrollment: enrollment_gen must be > 0",
        ));
    }
    if require_private_key && enrollment.outpost_privkey_pem.is_empty() {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "enrollment: missing private key",
        ));
    }
    validate_pinned_trust_bundle(&enrollment.trust_bundle, None)?;
    if enrollment.trust_bundle.tenant_id != enrollment.tenant_id {
        return Err(LinkError::new(
            ErrorCode::TrustTenantMismatch,
            "enrollment: trust_bundle tenant_id does not match enrollment tenant_id",
        ));
    }
    if !ct_equals_str(&enrollment.trust_bundle.issuer, &enrollment.gateway_origin) {
        return Err(LinkError::new(
            ErrorCode::TrustIssuerMismatch,
            "enrollment: trust_bundle issuer does not match gateway_origin",
        ));
    }
    Ok(())
}

pub trait EnrollmentStore: Send + Sync {
    fn load(&self) -> Result<Option<CloudEnrollment>>;
    fn save_atomic(&self, enrollment: &CloudEnrollment) -> Result<()>;
    fn update_trust_bundle_atomic(&self, bundle: &TrustBundle) -> Result<()>;
    fn wipe_atomic(&self) -> Result<()>;
}

#[derive(Debug)]
pub struct InMemoryEnrollmentStore {
    allow_insecure: bool,
    require_private_key: bool,
    inner: Mutex<Option<CloudEnrollment>>,
}

impl InMemoryEnrollmentStore {
    pub fn new(allow_insecure_transport: bool) -> Self {
        Self {
            allow_insecure: allow_insecure_transport,
            require_private_key: true,
            inner: Mutex::new(None),
        }
    }

    pub fn with_keychain_mode(mut self, allow_empty_key: bool) -> Self {
        self.require_private_key = !allow_empty_key;
        self
    }
}

impl EnrollmentStore for InMemoryEnrollmentStore {
    fn load(&self) -> Result<Option<CloudEnrollment>> {
        let g = self
            .inner
            .lock()
            .map_err(|_| LinkError::new(ErrorCode::InternalError, "enrollment store poisoned"))?;
        Ok(g.clone())
    }

    fn save_atomic(&self, enrollment: &CloudEnrollment) -> Result<()> {
        validate_enrollment(enrollment, self.require_private_key, self.allow_insecure)?;
        let mut g = self
            .inner
            .lock()
            .map_err(|_| LinkError::new(ErrorCode::InternalError, "enrollment store poisoned"))?;
        *g = Some(enrollment.clone());
        Ok(())
    }

    fn update_trust_bundle_atomic(&self, bundle: &TrustBundle) -> Result<()> {
        let mut g = self
            .inner
            .lock()
            .map_err(|_| LinkError::new(ErrorCode::InternalError, "enrollment store poisoned"))?;
        let cur = g.as_mut().ok_or_else(|| {
            LinkError::new(ErrorCode::InvalidArgument, "no enrollment to update")
        })?;
        cur.trust_bundle = validate_pinned_trust_bundle(bundle, Some(&cur.trust_bundle))?;
        Ok(())
    }

    fn wipe_atomic(&self) -> Result<()> {
        let mut g = self
            .inner
            .lock()
            .map_err(|_| LinkError::new(ErrorCode::InternalError, "enrollment store poisoned"))?;
        *g = None;
        Ok(())
    }
}

/// Optional pluggable secret key protector for wrapping `outpost_privkey_pem` at rest
/// (e.g., OS keychain, DPAPI, or KMS envelope) while reusing `FileEnrollmentStore`'s atomic
/// temp-file + `0600` + `sync_all` + `rename` persistence.
pub trait KeyProtector: Send + Sync {
    fn scheme(&self) -> &str;
    fn protect(&self, plaintext: &[u8]) -> Result<Vec<u8>>;
    fn unprotect(&self, protected: &[u8]) -> Result<Vec<u8>>;
}

/// Crash-safe, inter-process-locked file-backed enrollment store using atomic temp-file write +
/// `sync_all` + `rename` (with `0600` mode, `O_NOFOLLOW`, and parent-directory `sync_all` on Unix).
/// Non-Unix callers must store this file inside a private user-profile directory.
pub struct FileEnrollmentStore {
    path: PathBuf,
    lock_path: PathBuf,
    allow_insecure: bool,
    require_private_key: bool,
    key_protector: Option<Arc<dyn KeyProtector>>,
    mu: Mutex<()>,
}

impl std::fmt::Debug for FileEnrollmentStore {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FileEnrollmentStore")
            .field("path", &self.path)
            .field("allow_insecure", &self.allow_insecure)
            .field("require_private_key", &self.require_private_key)
            .field("has_key_protector", &self.key_protector.is_some())
            .finish()
    }
}

impl FileEnrollmentStore {
    pub fn new(path: impl Into<PathBuf>, allow_insecure_transport: bool) -> Self {
        let path = path.into();
        let lock_path = PathBuf::from(format!("{}.lock", path.display()));
        Self {
            path,
            lock_path,
            allow_insecure: allow_insecure_transport,
            require_private_key: true,
            key_protector: None,
            mu: Mutex::new(()),
        }
    }

    pub fn with_keychain_mode(mut self, allow_empty_key: bool) -> Self {
        self.require_private_key = !allow_empty_key;
        self
    }

    pub fn with_key_protector(mut self, protector: Arc<dyn KeyProtector>) -> Self {
        self.key_protector = Some(protector);
        self
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    fn with_file_lock<T>(&self, f: impl FnOnce() -> Result<T>) -> Result<T> {
        let _mg = self
            .mu
            .lock()
            .map_err(|_| LinkError::new(ErrorCode::InternalError, "enrollment store poisoned"))?;
        let lock_file = open_lock_file_0600(&self.lock_path)?;
        lock_file.lock_exclusive().map_err(|e| {
            LinkError::new(ErrorCode::IoError, format!("enrollment lock acquire: {e}"))
        })?;
        let res = f();
        let _ = lock_file.unlock();
        res
    }

    fn load_locked(&self) -> Result<Option<CloudEnrollment>> {
        let mut raw = {
            let Some(mut file) = open_private_file_nofollow(&self.path)? else {
                return Ok(None);
            };
            let mut raw = Vec::new();
            std::io::Read::read_to_end(&mut file, &mut raw).map_err(|e| {
                LinkError::new(ErrorCode::IoError, format!("enrollment read failed: {e}"))
            })?;
            raw
        };
        let res = self.decode_enrollment_bytes(&raw);
        raw.zeroize();
        res.map(Some)
    }

    fn decode_enrollment_bytes(&self, raw: &[u8]) -> Result<CloudEnrollment> {
        let parsed = parse_strict_json(raw)?;
        let JsonValue::Object(ref obj) = parsed else {
            return Err(LinkError::new(
                ErrorCode::MalformedInput,
                "enrollment JSON must be an object",
            ));
        };
        let has_plain = obj.contains_key("outpost_privkey_pem");
        let has_wrapped = obj.contains_key("outpost_privkey_wrapped");
        if has_plain && has_wrapped {
            return Err(LinkError::new(
                ErrorCode::MalformedInput,
                "enrollment envelope must not contain both plaintext and wrapped keys",
            ));
        }
        let mut value: serde_json::Value = serde_json::from_slice(raw).map_err(|_| {
            LinkError::new(
                ErrorCode::MalformedInput,
                "enrollment JSON deserialization failed",
            )
        })?;
        if has_wrapped {
            let Some(ref protector) = self.key_protector else {
                return Err(LinkError::new(
                    ErrorCode::IoError,
                    "enrollment: wrapped private key requires a key protector",
                ));
            };
            let env = value
                .get("outpost_privkey_wrapped")
                .and_then(|v| v.as_object())
                .ok_or_else(|| {
                    LinkError::new(
                        ErrorCode::MalformedInput,
                        "enrollment: outpost_privkey_wrapped must be an object",
                    )
                })?;
            let scheme = env.get("scheme").and_then(|v| v.as_str()).unwrap_or("");
            if scheme.is_empty() {
                return Err(LinkError::new(
                    ErrorCode::MalformedInput,
                    "enrollment: missing key protector scheme",
                ));
            }
            if scheme != protector.scheme() {
                return Err(LinkError::new(
                    ErrorCode::IoError,
                    "enrollment: key protector scheme mismatch",
                ));
            }
            let ct_b64 = env
                .get("ciphertext_b64")
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
                .ok_or_else(|| {
                    LinkError::new(
                        ErrorCode::MalformedInput,
                        "enrollment: missing wrapped ciphertext_b64",
                    )
                })?;
            let mut ct = b64std_decode(ct_b64).map_err(|_| {
                LinkError::new(
                    ErrorCode::MalformedInput,
                    "enrollment: corrupt wrapped key base64",
                )
            })?;
            if ct.is_empty() {
                return Err(LinkError::new(
                    ErrorCode::MalformedInput,
                    "enrollment: wrapped ciphertext must not be empty",
                ));
            }
            let plain = match protector.unprotect(&ct) {
                Ok(p) => {
                    ct.zeroize();
                    p
                }
                Err(e) => {
                    ct.zeroize();
                    return Err(e);
                }
            };
            let plain_str = String::from_utf8(plain).map_err(|e| {
                let mut bad = e.into_bytes();
                bad.zeroize();
                LinkError::new(
                    ErrorCode::MalformedInput,
                    "enrollment: unwrapped private key is not valid UTF-8",
                )
            })?;
            if let Some(map) = value.as_object_mut() {
                map.remove("outpost_privkey_wrapped");
                map.insert(
                    "outpost_privkey_pem".to_owned(),
                    serde_json::Value::String(plain_str),
                );
            }
        } else if self.key_protector.is_some() {
            return Err(LinkError::new(
                ErrorCode::IoError,
                "enrollment: plaintext private key rejected when key protector is configured",
            ));
        }

        let enrollment: CloudEnrollment = serde_json::from_value(value).map_err(|_| {
            LinkError::new(
                ErrorCode::MalformedInput,
                "enrollment JSON deserialization failed",
            )
        })?;
        validate_enrollment(&enrollment, self.require_private_key, self.allow_insecure)?;
        Ok(enrollment)
    }

    fn write_atomic_locked(&self, enrollment: &CloudEnrollment) -> Result<()> {
        let mut bytes = if let Some(ref protector) = self.key_protector {
            let scheme = protector.scheme();
            if scheme.is_empty() {
                return Err(LinkError::new(
                    ErrorCode::InvalidArgument,
                    "enrollment: key protector scheme must not be empty",
                ));
            }
            let mut value = serde_json::to_value(enrollment).map_err(|_| {
                LinkError::new(ErrorCode::InternalError, "enrollment serialize failed")
            })?;
            let mut plain_pem = value
                .get("outpost_privkey_pem")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_owned();
            if let Some(serde_json::Value::String(ref mut s)) =
                value.get_mut("outpost_privkey_pem")
            {
                s.zeroize();
            }
            if !plain_pem.is_empty() {
                let mut wrapped = match protector.protect(plain_pem.as_bytes()) {
                    Ok(w) => {
                        plain_pem.zeroize();
                        w
                    }
                    Err(e) => {
                        plain_pem.zeroize();
                        return Err(e);
                    }
                };
                if wrapped.is_empty() {
                    return Err(LinkError::new(
                        ErrorCode::IoError,
                        "enrollment: key protector returned empty ciphertext",
                    ));
                }
                let ct_b64 = b64std_encode(&wrapped);
                wrapped.zeroize();
                if let Some(map) = value.as_object_mut() {
                    map.remove("outpost_privkey_pem");
                    map.insert(
                        "outpost_privkey_wrapped".to_owned(),
                        serde_json::json!({
                            "scheme": scheme,
                            "ciphertext_b64": ct_b64,
                        }),
                    );
                }
            }
            serde_json::to_vec_pretty(&value).map_err(|_| {
                LinkError::new(ErrorCode::InternalError, "enrollment serialize failed")
            })?
        } else {
            serde_json::to_vec_pretty(enrollment).map_err(|_| {
                LinkError::new(ErrorCode::InternalError, "enrollment serialize failed")
            })?
        };
        let res = atomic_write_0600(&self.path, &bytes);
        bytes.zeroize();
        res
    }
}

impl EnrollmentStore for FileEnrollmentStore {
    fn load(&self) -> Result<Option<CloudEnrollment>> {
        self.with_file_lock(|| self.load_locked())
    }

    fn save_atomic(&self, enrollment: &CloudEnrollment) -> Result<()> {
        validate_enrollment(enrollment, self.require_private_key, self.allow_insecure)?;
        self.with_file_lock(|| self.write_atomic_locked(enrollment))
    }

    fn update_trust_bundle_atomic(&self, bundle: &TrustBundle) -> Result<()> {
        self.with_file_lock(|| {
            let mut cur = self.load_locked()?.ok_or_else(|| {
                LinkError::new(
                    ErrorCode::IoError,
                    "enrollment file not found for trust bundle update",
                )
            })?;
            cur.trust_bundle = validate_pinned_trust_bundle(bundle, Some(&cur.trust_bundle))?;
            self.write_atomic_locked(&cur)
        })
    }

    fn wipe_atomic(&self) -> Result<()> {
        self.with_file_lock(|| {
            match fs::remove_file(&self.path) {
                Ok(()) => {}
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(e) => {
                    return Err(LinkError::new(
                        ErrorCode::IoError,
                        format!("enrollment wipe failed: {e}"),
                    ));
                }
            }
            let parent = self
                .path
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or_else(|| Path::new("."));
            sync_parent_dir(parent)?;
            Ok(())
        })
    }
}

/// Opens an existing security state file with `O_NOFOLLOW` (no symlink TOCTOU!) and validates
/// via `fstat` (`file.metadata()`) that it is a regular file with `mode & 0o077 == 0` on Unix.
pub(crate) fn open_private_file_nofollow(path: &Path) -> Result<Option<File>> {
    let mut opts = OpenOptions::new();
    opts.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = match opts.open(path) {
        Ok(f) => f,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => {
            return Err(LinkError::new(
                ErrorCode::IoError,
                format!("failed to open security state file safely: {e}"),
            ));
        }
    };
    let meta = file.metadata().map_err(|e| {
        LinkError::new(ErrorCode::IoError, format!("fstat failed: {e}"))
    })?;
    if !meta.file_type().is_file() {
        return Err(LinkError::new(
            ErrorCode::IoError,
            "security state path is not a regular file",
        ));
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = meta.permissions().mode() & 0o777;
        if mode & 0o077 != 0 {
            return Err(LinkError::new(
                ErrorCode::IoError,
                format!("security state file permissions {mode:o} are too permissive (require 0600)"),
            ));
        }
    }
    Ok(Some(file))
}

/// Opens/creates a lockfile with `O_NOFOLLOW` and `0600` mode on Unix, verifying existing file mode.
pub(crate) fn open_lock_file_0600(lock_path: &Path) -> Result<File> {
    if let Some(parent) = lock_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)
            .map_err(|e| LinkError::new(ErrorCode::IoError, format!("mkdir failed: {e}")))?;
    }
    let mut opts = OpenOptions::new();
    opts.read(true).write(true).create(true).truncate(false);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600).custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
    }
    let file = opts
        .open(lock_path)
        .map_err(|e| LinkError::new(ErrorCode::IoError, format!("lock file open failed: {e}")))?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let meta = file.metadata().map_err(|e| {
            LinkError::new(ErrorCode::IoError, format!("lock fstat failed: {e}"))
        })?;
        let mode = meta.permissions().mode() & 0o777;
        if !meta.file_type().is_file() || (mode & 0o077 != 0) {
            return Err(LinkError::new(
                ErrorCode::IoError,
                format!("lock file permissions {mode:o} are too permissive (require 0600)"),
            ));
        }
    }
    Ok(file)
}

/// Writes `contents` atomically via temp-file write + `file.sync_all()` + `fs::rename`
/// (with `0600` mode and parent-directory `sync_all()` on Unix; best-effort without directory
/// fsync on non-Unix). Safe against mid-write crashes.
pub(crate) fn atomic_write_0600(target: &Path, contents: &[u8]) -> Result<()> {
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(parent).map_err(|e| {
        LinkError::new(ErrorCode::IoError, format!("mkdir failed: {e}"))
    })?;
    let tmp_name = format!(
        ".{}.tmp.{}",
        target
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("state"),
        datazoo_link_core::rand_hex(8)
    );
    let tmp_path = parent.join(tmp_name);

    let mut opts = OpenOptions::new();
    opts.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        opts.mode(0o600);
    }
    let mut file = opts.open(&tmp_path).map_err(|e| {
        LinkError::new(ErrorCode::IoError, format!("temp file create failed: {e}"))
    })?;
    let write_res = (|| -> std::io::Result<()> {
        file.write_all(contents)?;
        file.sync_all()?;
        Ok(())
    })();
    drop(file);
    if let Err(e) = write_res {
        let _ = fs::remove_file(&tmp_path);
        return Err(LinkError::new(
            ErrorCode::IoError,
            format!("temp file write/fsync failed: {e}"),
        ));
    }
    if let Err(e) = fs::rename(&tmp_path, target) {
        let _ = fs::remove_file(&tmp_path);
        return Err(LinkError::new(
            ErrorCode::IoError,
            format!("atomic rename failed: {e}"),
        ));
    }
    sync_parent_dir(parent)?;
    Ok(())
}

/// Flushes the parent directory entry after atomic rename or unlink.
///
/// On Unix, opening the directory and calling `sync_all()` requests directory metadata durability
/// across power loss. On Windows, `File::open(dir)` fails with `ERROR_ACCESS_DENIED (os error 5)`
/// without `FILE_FLAG_BACKUP_SEMANTICS`, and flushing a directory handle via `FlushFileBuffers`
/// requires write access plus `FILE_FLAG_BACKUP_SEMANTICS`. Non-Unix targets skip directory fsync
/// (best-effort; file contents are flushed via `file.sync_all()` before `fs::rename`, not the
/// directory entry itself). `0600` modes and `O_NOFOLLOW` are Unix-only, so Windows callers must
/// store state files inside a private user-profile directory.
#[cfg(unix)]
fn sync_parent_dir(parent: &Path) -> Result<()> {
    let dir = File::open(parent).map_err(|e| {
        LinkError::new(ErrorCode::IoError, format!("parent dir open failed: {e}"))
    })?;
    dir.sync_all().map_err(|e| {
        LinkError::new(ErrorCode::IoError, format!("parent dir fsync failed: {e}"))
    })?;
    Ok(())
}

#[cfg(not(unix))]
fn sync_parent_dir(_parent: &Path) -> Result<()> {
    Ok(())
}
