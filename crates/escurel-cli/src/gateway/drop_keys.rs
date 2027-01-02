//! HPKE drop-key management, `export-drop-key`, `add-sender`, `sender_devices.json` LRU store,
//! and the `escurel_gateway_bootstrap` MCP tool handler.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use anyhow::{Context, Result, bail};
use base64::Engine as _;
use clap::Args;
use datazoo_link_core::{CoreSigner as _, LocalSigner, b64url_decode, b64url_encode, es256_verify};
use datazoo_link_node::{CloudEnrollment, EnrollmentStore, FileEnrollmentStore, TrustDecision};
use escurel_link_adapter::{
    AdapterError, McpForwardResponse, SenderDeviceRecord, SenderKeyDirectory,
};
use escurel_offline_drop::{
    HpkeKeypair, canonical_drop_key_descriptor_message, canonical_sender_bootstrap_pop_message,
    derive_sender_device_id,
};
use p256::ecdsa::VerifyingKey;
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;

use super::config::{
    GatewayPaths, is_reserved_identity, now_unix_s, read_json_opt, write_json_0600,
};

const MAX_REGISTERED_SENDERS: usize = 64;
const MAX_REGISTERED_SENDERS_PER_SUBJECT: usize = 16;
const SENDER_POP_MAX_SKEW_SECS: i64 = 300;
const MAX_SEEN_BOOTSTRAP_NONCES: usize = 1024;

#[derive(Args, Debug)]
pub struct AddSenderArgs {
    /// Unique sender device identifier (e.g. `android-pixel9`).
    #[arg(long)]
    pub device_id: String,
    /// Standard base64-encoded SEC1 P-256 verifying key bytes.
    #[arg(long)]
    pub pubkey_sec1_b64: String,
    /// Authoritative owner subject bound to this sender device (e.g. `alice@acme.test`).
    #[arg(long)]
    pub owner_sub: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct SenderDeviceEntry {
    device_id: String,
    public_key_sec1_b64: String,
    owner_sub: String,
    #[serde(default)]
    last_seen_unix: i64,
}

/// Fail closed if an existing `hpke_key.json` is corrupt or mismatched with `(node_id, enrollment_gen)`
/// (never silently rotate keys and break in-flight offline drops!).
pub(super) fn load_or_create_hpke_keypair(
    paths: &GatewayPaths,
    node_id: &str,
    enrollment_gen: u64,
) -> Result<HpkeKeypair> {
    let key_path = paths.hpke_key();
    if key_path.exists() {
        let kp = HpkeKeypair::load_0600(&key_path).map_err(|e| {
            anyhow::anyhow!(
                "refusing to rotate corrupt HPKE keypair {}: {e}",
                key_path.display()
            )
        })?;
        if kp.node_id() != node_id || kp.enrollment_gen() != enrollment_gen {
            bail!(
                "HPKE keypair {} does not match enrollment ({node_id}, gen={enrollment_gen}); run `escurel gateway unpair` and re-pair cleanly",
                key_path.display()
            );
        }
        return Ok(kp);
    }
    let kp = HpkeKeypair::generate(node_id, enrollment_gen)
        .map_err(|e| anyhow::anyhow!("generate HPKE keypair: {e}"))?;
    kp.save_0600(&key_path)
        .map_err(|e| anyhow::anyhow!("save HPKE keypair {}: {e}", key_path.display()))?;
    Ok(kp)
}

pub(super) fn export_owner_signing_pubkey_b64(enrollment: &CloudEnrollment) -> Result<String> {
    let signer = LocalSigner::from_pem(&enrollment.outpost_privkey_pem)
        .map_err(|e| anyhow::anyhow!("load node signing key: {e}"))?;
    export_owner_signing_pubkey_b64_from_signer(&signer)
}

fn export_owner_signing_pubkey_b64_from_signer(signer: &LocalSigner) -> Result<String> {
    let jwk = signer
        .public_keys()
        .into_iter()
        .next()
        .ok_or_else(|| anyhow::anyhow!("node signing key missing public JWK"))?;
    let x = b64url_decode(&jwk.x).map_err(|e| anyhow::anyhow!("decode JWK x: {e}"))?;
    let y = b64url_decode(&jwk.y).map_err(|e| anyhow::anyhow!("decode JWK y: {e}"))?;
    let mut sec1 = Vec::with_capacity(65);
    sec1.push(0x04);
    sec1.extend_from_slice(&x);
    sec1.extend_from_slice(&y);
    Ok(b64url_encode(&sec1))
}

fn build_signed_drop_key_descriptor_json(
    gateway_origin: &str,
    tenant_id: &str,
    node_id: &str,
    enrollment_gen: u64,
    hpke: &HpkeKeypair,
    signer: &LocalSigner,
) -> Result<serde_json::Value> {
    let clean_origin = gateway_origin.trim().trim_end_matches('/');
    let desc = hpke.public_descriptor();
    let owner_pk_b64 = export_owner_signing_pubkey_b64_from_signer(signer)?;
    let msg = canonical_drop_key_descriptor_message(
        clean_origin,
        tenant_id,
        node_id,
        enrollment_gen,
        &desc.enc_kid,
        &desc.public_key_b64url,
        &desc.alg,
        &owner_pk_b64,
    )?;
    let sig = signer
        .sign_es256(msg.as_bytes())
        .map_err(|e| anyhow::anyhow!("sign drop-key descriptor: {e}"))?;
    Ok(serde_json::json!({
        "gateway_url": clean_origin,
        "gateway_origin": clean_origin,
        "tenant_id": tenant_id,
        "node_id": node_id,
        "enrollment_gen": enrollment_gen,
        "enc_kid": desc.enc_kid,
        "hpke_public_key_b64url": desc.public_key_b64url,
        "hpke_alg": desc.alg,
        "owner_signing_pubkey_b64": owner_pk_b64,
        "descriptor_sig": b64url_encode(&sig),
    }))
}

pub(super) struct GatewayBootstrapContext {
    pub(super) gateway_origin: String,
    pub(super) tenant_id: String,
    pub(super) node_id: String,
    pub(super) enrollment_gen: u64,
    pub(super) signer: Arc<LocalSigner>,
    pub(super) hpke: Arc<HpkeKeypair>,
    pub(super) sender_devices_path: PathBuf,
    pub(super) sender_lock: Arc<Mutex<()>>,
    pub(super) seen_nonces: Arc<Mutex<BTreeMap<String, i64>>>,
    pub(super) drain_notify: Option<Arc<Notify>>,
}

impl GatewayBootstrapContext {
    pub(super) fn handle_tool_call(
        &self,
        workspace: &str,
        authz: &TrustDecision,
        rpc_id: serde_json::Value,
        arguments: &serde_json::Value,
    ) -> std::result::Result<McpForwardResponse, (u16, String)> {
        let owner_sub = authz.effective_subject.trim();
        if owner_sub.is_empty() || is_reserved_identity(owner_sub) {
            return Err((403, "ESC-ACL-DENIED".to_owned()));
        }

        let mut sender_registered = false;
        let has_sender_fields = arguments
            .get("sender_pubkey_sec1_b64")
            .and_then(serde_json::Value::as_str)
            .is_some_and(|s| !s.trim().is_empty());

        if has_sender_fields {
            if let Err(err_msg) = self.verify_and_register_sender(workspace, owner_sub, arguments) {
                let err_resp = serde_json::json!({
                    "jsonrpc": "2.0",
                    "id": rpc_id,
                    "result": {
                        "isError": true,
                        "content": [{ "type": "text", "text": err_msg }],
                    },
                });
                let bytes = serde_json::to_vec(&err_resp).map_err(|e| (500, e.to_string()))?;
                let mut headers = BTreeMap::new();
                headers.insert("content-type".to_owned(), "application/json".to_owned());
                return Ok(McpForwardResponse {
                    status: 200,
                    headers,
                    body: bytes,
                });
            }
            sender_registered = true;
        }

        let mut payload = build_signed_drop_key_descriptor_json(
            &self.gateway_origin,
            &self.tenant_id,
            &self.node_id,
            self.enrollment_gen,
            &self.hpke,
            &self.signer,
        )
        .map_err(|e| (500, format!("build drop-key descriptor: {e}")))?;
        payload["sender_registered"] = serde_json::Value::Bool(sender_registered);

        let text = serde_json::to_string(&payload).map_err(|e| (500, e.to_string()))?;
        let ok_resp = serde_json::json!({
            "jsonrpc": "2.0",
            "id": rpc_id,
            "result": {
                "content": [{ "type": "text", "text": text }],
                "structuredContent": payload,
            },
        });
        let bytes = serde_json::to_vec(&ok_resp).map_err(|e| (500, e.to_string()))?;
        let mut headers = BTreeMap::new();
        headers.insert("content-type".to_owned(), "application/json".to_owned());
        Ok(McpForwardResponse {
            status: 200,
            headers,
            body: bytes,
        })
    }

    fn verify_and_register_sender(
        &self,
        workspace: &str,
        owner_sub: &str,
        arguments: &serde_json::Value,
    ) -> std::result::Result<(), String> {
        let req_str = |k: &str| -> std::result::Result<&str, String> {
            arguments
                .get(k)
                .and_then(serde_json::Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| format!("missing `{k}` for sender bootstrap"))
        };
        let device_id = req_str("sender_device_id")?;
        let pubkey_raw_b64 = req_str("sender_pubkey_sec1_b64")?;
        let pop_nonce = req_str("sender_pop_nonce")?;
        let pop_sig_b64 = req_str("sender_pop_sig")?;
        let pop_ts = arguments
            .get("sender_pop_ts")
            .and_then(serde_json::Value::as_i64)
            .ok_or_else(|| "missing `sender_pop_ts` for sender bootstrap".to_owned())?;

        if !(16..=128).contains(&pop_nonce.len())
            || !pop_nonce
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        {
            return Err("invalid `sender_pop_nonce`".to_owned());
        }
        let now_s = now_unix_s();
        if (now_s - pop_ts).abs() > SENDER_POP_MAX_SKEW_SECS {
            return Err("sender proof timestamp out of allowed window".to_owned());
        }
        let raw_sec1 = base64::engine::general_purpose::STANDARD
            .decode(pubkey_raw_b64)
            .map_err(|_| "invalid `sender_pubkey_sec1_b64` encoding".to_owned())?;
        if raw_sec1.len() != 65 || raw_sec1[0] != 0x04 {
            return Err("sender public key must be 65-byte uncompressed SEC1 P-256".to_owned());
        }
        let vk = VerifyingKey::from_sec1_bytes(&raw_sec1)
            .map_err(|_| "invalid P-256 sender verifying key".to_owned())?;
        let expected_device_id = derive_sender_device_id(&raw_sec1).map_err(|e| e.to_string())?;
        if device_id != expected_device_id {
            return Err("`sender_device_id` does not match `sender_pubkey_sec1_b64`".to_owned());
        }
        let canonical_std_b64 = base64::engine::general_purpose::STANDARD.encode(&raw_sec1);
        let sig_bytes = b64url_decode(pop_sig_b64)
            .map_err(|_| "invalid `sender_pop_sig` base64url encoding".to_owned())?;
        if sig_bytes.len() != 64 {
            return Err("`sender_pop_sig` must be 64-byte ES256 signature".to_owned());
        }
        let pop_msg = canonical_sender_bootstrap_pop_message(
            &self.gateway_origin,
            workspace,
            device_id,
            &canonical_std_b64,
            pop_ts,
            pop_nonce,
        )
        .map_err(|e| e.to_string())?;
        if !es256_verify(&vk, pop_msg.as_bytes(), &sig_bytes) {
            return Err("sender proof-of-possession signature verification failed".to_owned());
        }

        // Single-use nonce check (pruned by age & fail-closed on saturation so unexpired
        // nonces within the ±300s PoP window can never be flushed to allow replay).
        {
            let mut nonces = self
                .seen_nonces
                .lock()
                .map_err(|_| "nonce cache poisoned".to_owned())?;
            nonces.retain(|_, ts| (now_s - *ts).abs() <= SENDER_POP_MAX_SKEW_SECS * 2);
            let key = format!("{device_id}:{pop_nonce}");
            if nonces.contains_key(&key) {
                return Err("replayed sender bootstrap nonce".to_owned());
            }
            if nonces.len() >= MAX_SEEN_BOOTSTRAP_NONCES {
                return Err("too many bootstrap requests; retry shortly".to_owned());
            }
            nonces.insert(key, now_s);
        }

        // Atomically register sender device (never overwrite an existing different key or owner!).
        let _guard = self
            .sender_lock
            .lock()
            .map_err(|_| "sender lock poisoned".to_owned())?;
        let mut entries = read_json_opt::<Vec<SenderDeviceEntry>>(&self.sender_devices_path)
            .map_err(|e| format!("failed to read sender devices store: {e}"))?
            .unwrap_or_default();
        if let Some(existing) = entries.iter_mut().find(|e| e.device_id == device_id) {
            if existing.public_key_sec1_b64 == canonical_std_b64 && existing.owner_sub == owner_sub
            {
                existing.last_seen_unix = now_s;
                write_json_0600(&self.sender_devices_path, &entries)
                    .map_err(|e| format!("failed to persist sender device activity: {e}"))?;
                return Ok(());
            }
            return Err(
                "sender device is already registered with a different key or account".to_owned(),
            );
        }
        // Enforce per-subject cap first via LRU eviction (oldest `last_seen_unix`, registration-order tie-break)
        // so one churning user cannot exhaust the node's global sender slots or evict other members.
        while entries.iter().filter(|e| e.owner_sub == owner_sub).count()
            >= MAX_REGISTERED_SENDERS_PER_SUBJECT
        {
            if let Some((evict_idx, _)) = entries
                .iter()
                .enumerate()
                .filter(|(_, e)| e.owner_sub == owner_sub)
                .min_by_key(|(idx, e)| (e.last_seen_unix, *idx))
            {
                entries.remove(evict_idx);
            } else {
                break;
            }
        }
        // Enforce global cap via LRU eviction (preferring subjects holding >1 device before evicting
        // a single-device member, so legitimate re-registrations are never permanently DoSed).
        while entries.len() >= MAX_REGISTERED_SENDERS {
            let mut counts: BTreeMap<&str, usize> = BTreeMap::new();
            for e in &entries {
                *counts.entry(e.owner_sub.as_str()).or_insert(0) += 1;
            }
            let evict_idx = entries
                .iter()
                .enumerate()
                .filter(|(_, e)| counts.get(e.owner_sub.as_str()).copied().unwrap_or(0) > 1)
                .min_by_key(|(idx, e)| (e.last_seen_unix, *idx))
                .or_else(|| {
                    entries
                        .iter()
                        .enumerate()
                        .min_by_key(|(idx, e)| (e.last_seen_unix, *idx))
                })
                .map(|(idx, _)| idx);
            if let Some(idx) = evict_idx {
                entries.remove(idx);
            } else {
                break;
            }
        }
        entries.push(SenderDeviceEntry {
            device_id: device_id.to_owned(),
            public_key_sec1_b64: canonical_std_b64,
            owner_sub: owner_sub.to_owned(),
            last_seen_unix: now_s,
        });
        write_json_0600(&self.sender_devices_path, &entries)
            .map_err(|e| format!("failed to persist sender device: {e}"))?;
        if let Some(ref notify) = self.drain_notify {
            notify.notify_one();
        }
        Ok(())
    }
}

pub(super) struct ConfiguredSenderDirectory {
    devices: BTreeMap<String, SenderDeviceRecord>,
}

impl SenderKeyDirectory for ConfiguredSenderDirectory {
    fn lookup_device(
        &self,
        _tenant: &str,
        device_id: &str,
    ) -> escurel_link_adapter::Result<Option<SenderDeviceRecord>> {
        Ok(self.devices.get(device_id).cloned())
    }
}

/// Reloads `sender_devices.json` dynamically on every lookup so `escurel gateway add-sender`
/// takes effect without restarting `escurel gateway link`.
pub(super) struct ReloadingSenderDirectory {
    pub(super) path: PathBuf,
}

impl SenderKeyDirectory for ReloadingSenderDirectory {
    fn lookup_device(
        &self,
        _tenant: &str,
        device_id: &str,
    ) -> escurel_link_adapter::Result<Option<SenderDeviceRecord>> {
        let dir = load_sender_keys_from_path(&self.path)
            .map_err(|e| AdapterError::StorageError(format!("reload sender keys: {e}")))?;
        Ok(dir.devices.get(device_id).cloned())
    }
}

pub(super) fn sender_devices_ready(path: &Path) -> Result<bool> {
    if !path.exists() {
        return Ok(false);
    }
    let dir = load_sender_keys_from_path(path)?;
    Ok(!dir.devices.is_empty())
}

fn load_sender_keys_from_path(dir_path: &Path) -> Result<ConfiguredSenderDirectory> {
    let entries = read_json_opt::<Vec<SenderDeviceEntry>>(dir_path)?.unwrap_or_default();
    let mut devices = BTreeMap::new();
    for entry in entries {
        if entry.device_id.trim().is_empty() || entry.owner_sub.trim().is_empty() {
            bail!(
                "invalid sender device entry in {} (empty device_id or owner_sub)",
                dir_path.display()
            );
        }
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(entry.public_key_sec1_b64.trim())
            .with_context(|| format!("decode sender {} pubkey base64", entry.device_id))?;
        let vk = VerifyingKey::from_sec1_bytes(&bytes)
            .with_context(|| format!("parse sender {} P-256 verifying key", entry.device_id))?;
        devices.insert(
            entry.device_id,
            SenderDeviceRecord {
                verifying_key: vk,
                owner_sub: entry.owner_sub,
            },
        );
    }
    Ok(ConfiguredSenderDirectory { devices })
}

/// Fail loudly on corrupt/unreadable `sender_devices.json` instead of silently dropping senders!
pub(super) fn load_sender_keys(paths: &GatewayPaths) -> Result<ConfiguredSenderDirectory> {
    load_sender_keys_from_path(&paths.sender_devices())
}

pub(super) fn cmd_export_drop_key(paths: &GatewayPaths, json_output: bool) -> Result<()> {
    let enr_store = FileEnrollmentStore::new(paths.enrollment(), true);
    let Some(enrollment) = enr_store
        .load()
        .map_err(|e| anyhow::anyhow!("load enrollment: {e}"))?
    else {
        bail!("not paired with any escurel-gateway; run `escurel gateway pair <uri>` first");
    };
    let hpke =
        load_or_create_hpke_keypair(paths, &enrollment.outpost_id, enrollment.enrollment_gen)?;
    let signer = LocalSigner::from_pem(&enrollment.outpost_privkey_pem)
        .map_err(|e| anyhow::anyhow!("load node signing key: {e}"))?;
    let out = build_signed_drop_key_descriptor_json(
        &enrollment.gateway_origin,
        &enrollment.tenant_id,
        &enrollment.outpost_id,
        enrollment.enrollment_gen,
        &hpke,
        &signer,
    )?;
    if json_output {
        println!("{}", serde_json::to_string_pretty(&out)?);
    } else {
        println!("{}", serde_json::to_string(&out)?);
    }
    Ok(())
}

pub(super) fn cmd_add_sender(
    paths: &GatewayPaths,
    args: AddSenderArgs,
    json_output: bool,
) -> Result<()> {
    let dev_id = args.device_id.trim();
    let owner_sub = args.owner_sub.trim();
    if dev_id.is_empty() || owner_sub.is_empty() {
        bail!("--device-id and --owner-sub must be non-empty");
    }
    if is_reserved_identity(owner_sub) {
        bail!("--owner-sub must not be a reserved identity ({owner_sub})");
    }
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(args.pubkey_sec1_b64.trim())
        .context("decode --pubkey-sec1-b64 as standard base64")?;
    VerifyingKey::from_sec1_bytes(&bytes).context("invalid SEC1 P-256 verifying key")?;

    let mut entries =
        read_json_opt::<Vec<SenderDeviceEntry>>(&paths.sender_devices())?.unwrap_or_default();
    entries.retain(|e| e.device_id != dev_id);
    entries.push(SenderDeviceEntry {
        device_id: dev_id.to_owned(),
        public_key_sec1_b64: args.pubkey_sec1_b64.trim().to_owned(),
        owner_sub: owner_sub.to_owned(),
        last_seen_unix: now_unix_s(),
    });
    write_json_0600(&paths.sender_devices(), &entries)?;

    let out = serde_json::json!({
        "registered": true,
        "device_id": dev_id,
        "owner_sub": owner_sub,
        "total_senders": entries.len(),
    });
    if json_output {
        println!("{}", serde_json::to_string_pretty(&out)?);
    } else {
        println!("Registered sender device {dev_id} for {owner_sub}.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use datazoo_link_core::es256_sign;
    use escurel_local::{create_dir_0700, write_secret_0600};

    use super::*;

    #[test]
    fn hpke_keypair_fails_closed_on_corrupt_or_mismatched_file() {
        let tmp = tempfile::TempDir::new().unwrap();
        let paths = GatewayPaths::new(tmp.path());
        create_dir_0700(&paths.root).unwrap();
        let kp = load_or_create_hpke_keypair(&paths, "node-1", 1).unwrap();
        assert_eq!(kp.node_id(), "node-1");
        assert!(load_or_create_hpke_keypair(&paths, "node-2", 1).is_err());
        write_secret_0600(&paths.hpke_key(), "{not json").unwrap();
        assert!(load_or_create_hpke_keypair(&paths, "node-1", 1).is_err());
    }

    #[test]
    fn add_sender_persists_and_fails_on_corrupt_file() {
        let tmp = tempfile::TempDir::new().unwrap();
        let paths = GatewayPaths::new(tmp.path());
        create_dir_0700(&paths.root).unwrap();
        let sk = p256::ecdsa::SigningKey::random(&mut p256::elliptic_curve::rand_core::OsRng);
        let pk_b64 = base64::engine::general_purpose::STANDARD
            .encode(sk.verifying_key().to_encoded_point(false).as_bytes());
        cmd_add_sender(
            &paths,
            AddSenderArgs {
                device_id: "pixel9".to_owned(),
                pubkey_sec1_b64: pk_b64,
                owner_sub: "alice@acme.test".to_owned(),
            },
            true,
        )
        .unwrap();
        let dir = load_sender_keys(&paths).unwrap();
        assert_eq!(
            dir.lookup_device("t_acme", "pixel9")
                .unwrap()
                .unwrap()
                .owner_sub,
            "alice@acme.test"
        );
        // Corrupt file fails closed!
        write_secret_0600(&paths.sender_devices(), "{broken").unwrap();
        assert!(load_sender_keys(&paths).is_err());
    }

    #[tokio::test]
    async fn gateway_bootstrap_nonce_cache_fails_closed_when_full_without_wiping_unexpired_nonces()
    {
        let tmp = tempfile::TempDir::new().unwrap();
        let paths = GatewayPaths::new(tmp.path());
        create_dir_0700(&paths.root).unwrap();
        let node_signer = Arc::new(LocalSigner::generate().unwrap());
        let hpke = Arc::new(HpkeKeypair::generate("node-cap-1", 1).unwrap());
        let seen_nonces = Arc::new(Mutex::new(BTreeMap::new()));
        let ctx = Arc::new(GatewayBootstrapContext {
            gateway_origin: "https://gateway.escurel.io".to_owned(),
            tenant_id: "t_cap".to_owned(),
            node_id: "node-cap-1".to_owned(),
            enrollment_gen: 1,
            signer: node_signer,
            hpke,
            sender_devices_path: paths.sender_devices(),
            sender_lock: Arc::new(Mutex::new(())),
            seen_nonces: seen_nonces.clone(),
            drain_notify: None,
        });

        let phone_sk = p256::ecdsa::SigningKey::random(&mut p256::elliptic_curve::rand_core::OsRng);
        let phone_sec1 = phone_sk
            .verifying_key()
            .to_encoded_point(false)
            .as_bytes()
            .to_vec();
        let phone_pub_std = base64::engine::general_purpose::STANDARD.encode(&phone_sec1);
        let phone_dev_id = derive_sender_device_id(&phone_sec1).unwrap();
        let ts = now_unix_s();
        let captured_nonce = "nonce-captured-00001";
        let captured_msg = canonical_sender_bootstrap_pop_message(
            "https://gateway.escurel.io",
            "personal",
            &phone_dev_id,
            &phone_pub_std,
            ts,
            captured_nonce,
        )
        .unwrap();
        let captured_sig = b64url_encode(&es256_sign(&phone_sk, captured_msg.as_bytes()));
        let authz = TrustDecision {
            allowed: true,
            effective_subject: "alice@example.com".to_owned(),
            ..Default::default()
        };

        // 1) Record captured_nonce legitimately.
        let r1 = ctx
            .handle_tool_call(
                "personal",
                &authz,
                serde_json::json!(1),
                &serde_json::json!({
                    "sender_device_id": phone_dev_id,
                    "sender_pubkey_sec1_b64": phone_pub_std,
                    "sender_pop_ts": ts,
                    "sender_pop_nonce": captured_nonce,
                    "sender_pop_sig": captured_sig,
                }),
            )
            .unwrap();
        let v1: serde_json::Value = serde_json::from_slice(&r1.body).unwrap();
        assert_eq!(
            v1.pointer("/result/structuredContent/sender_registered"),
            Some(&serde_json::json!(true))
        );

        // 2) Saturate seen_nonces to MAX_SEEN_BOOTSTRAP_NONCES with unexpired entries.
        {
            let mut g = seen_nonces.lock().unwrap();
            let mut i = 0usize;
            while g.len() < MAX_SEEN_BOOTSTRAP_NONCES {
                g.insert(format!("other-dev:filler-nonce-{i:06}"), ts);
                i += 1;
            }
        }

        // 3) New fresh nonce MUST fail closed (rate-limited) without clearing the cache!
        let fresh_nonce = "nonce-fresh-overflow1";
        let fresh_msg = canonical_sender_bootstrap_pop_message(
            "https://gateway.escurel.io",
            "personal",
            &phone_dev_id,
            &phone_pub_std,
            ts,
            fresh_nonce,
        )
        .unwrap();
        let fresh_sig = b64url_encode(&es256_sign(&phone_sk, fresh_msg.as_bytes()));
        let r2 = ctx
            .handle_tool_call(
                "personal",
                &authz,
                serde_json::json!(2),
                &serde_json::json!({
                    "sender_device_id": phone_dev_id,
                    "sender_pubkey_sec1_b64": phone_pub_std,
                    "sender_pop_ts": ts,
                    "sender_pop_nonce": fresh_nonce,
                    "sender_pop_sig": fresh_sig,
                }),
            )
            .unwrap();
        let v2: serde_json::Value = serde_json::from_slice(&r2.body).unwrap();
        assert_eq!(
            v2.pointer("/result/isError"),
            Some(&serde_json::json!(true))
        );
        assert!(
            v2.pointer("/result/content/0/text")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .contains("too many bootstrap requests")
        );
        assert_eq!(
            seen_nonces.lock().unwrap().len(),
            MAX_SEEN_BOOTSTRAP_NONCES,
            "unexpired nonce cache must never be cleared on saturation"
        );

        // 4) Replaying captured_nonce MUST still be rejected as a replay!
        let r3 = ctx
            .handle_tool_call(
                "personal",
                &authz,
                serde_json::json!(3),
                &serde_json::json!({
                    "sender_device_id": phone_dev_id,
                    "sender_pubkey_sec1_b64": phone_pub_std,
                    "sender_pop_ts": ts,
                    "sender_pop_nonce": captured_nonce,
                    "sender_pop_sig": captured_sig,
                }),
            )
            .unwrap();
        let v3: serde_json::Value = serde_json::from_slice(&r3.body).unwrap();
        assert_eq!(
            v3.pointer("/result/isError"),
            Some(&serde_json::json!(true))
        );
        assert!(
            v3.pointer("/result/content/0/text")
                .and_then(serde_json::Value::as_str)
                .unwrap_or("")
                .contains("replayed")
        );
    }

    #[tokio::test]
    async fn gateway_bootstrap_enforces_per_subject_quota_and_lru_eviction() {
        let tmp = tempfile::TempDir::new().unwrap();
        let paths = GatewayPaths::new(tmp.path());
        create_dir_0700(&paths.root).unwrap();
        let node_signer = Arc::new(LocalSigner::generate().unwrap());
        let hpke = Arc::new(HpkeKeypair::generate("node-lru-1", 1).unwrap());
        let ctx = Arc::new(GatewayBootstrapContext {
            gateway_origin: "https://gateway.escurel.io".to_owned(),
            tenant_id: "t_lru".to_owned(),
            node_id: "node-lru-1".to_owned(),
            enrollment_gen: 1,
            signer: node_signer,
            hpke,
            sender_devices_path: paths.sender_devices(),
            sender_lock: Arc::new(Mutex::new(())),
            seen_nonces: Arc::new(Mutex::new(BTreeMap::new())),
            drain_notify: None,
        });

        let register_new = |sub: &str, idx: usize| -> String {
            let sk = p256::ecdsa::SigningKey::random(&mut p256::elliptic_curve::rand_core::OsRng);
            let sec1 = sk
                .verifying_key()
                .to_encoded_point(false)
                .as_bytes()
                .to_vec();
            let pub_std = base64::engine::general_purpose::STANDARD.encode(&sec1);
            let dev_id = derive_sender_device_id(&sec1).unwrap();
            let ts = now_unix_s();
            let nonce = format!("nonce-lru-{sub}-{idx:06}")
                .replace('@', "_")
                .replace('.', "_");
            let msg = canonical_sender_bootstrap_pop_message(
                "https://gateway.escurel.io",
                "personal",
                &dev_id,
                &pub_std,
                ts,
                &nonce,
            )
            .unwrap();
            let sig = b64url_encode(&es256_sign(&sk, msg.as_bytes()));
            let authz = TrustDecision {
                allowed: true,
                effective_subject: sub.to_owned(),
                ..Default::default()
            };
            let resp = ctx
                .handle_tool_call(
                    "personal",
                    &authz,
                    serde_json::json!(idx),
                    &serde_json::json!({
                        "sender_device_id": dev_id,
                        "sender_pubkey_sec1_b64": pub_std,
                        "sender_pop_ts": ts,
                        "sender_pop_nonce": nonce,
                        "sender_pop_sig": sig,
                    }),
                )
                .expect("bootstrap call must not fail transport");
            let val: serde_json::Value = serde_json::from_slice(&resp.body).unwrap();
            assert_ne!(
                val.pointer("/result/isError"),
                Some(&serde_json::json!(true)),
                "bootstrap registration #{idx} for {sub} should succeed via LRU eviction, got: {val}"
            );
            dev_id
        };

        // 1) Bob registers 1 device first.
        let bob_dev = register_new("bob@acme.test", 0);

        // 2) Alice registers 20 devices (> per-subject cap) -> must NOT evict Bob, must evict Alice's oldest!
        let mut alice_devs = Vec::new();
        for i in 1..=20 {
            alice_devs.push(register_new("alice@acme.test", i));
        }
        let entries_after_alice = read_json_opt::<Vec<SenderDeviceEntry>>(&paths.sender_devices())
            .unwrap()
            .unwrap();
        assert!(
            entries_after_alice.iter().any(|e| e.device_id == bob_dev),
            "Alice's churn must never evict Bob's device"
        );
        let alice_count = entries_after_alice
            .iter()
            .filter(|e| e.owner_sub == "alice@acme.test")
            .count();
        assert!(
            alice_count < 20,
            "per-subject cap should evict Alice's oldest devices (got {alice_count})"
        );
        assert!(
            !entries_after_alice
                .iter()
                .any(|e| e.device_id == alice_devs[0]),
            "Alice's oldest device should have been evicted first"
        );
        assert!(
            entries_after_alice
                .iter()
                .any(|e| e.device_id == *alice_devs.last().unwrap()),
            "Alice's newest device must remain registered"
        );

        // 3) Fill across subjects past MAX_REGISTERED_SENDERS (64) -> 65th+ legitimate registration
        //    must succeed via LRU eviction rather than permanently DoSing the node!
        for subj_idx in 0..8 {
            let sub = format!("user{subj_idx}@acme.test");
            for dev_idx in 0..10 {
                let _ = register_new(&sub, 1000 + subj_idx * 100 + dev_idx);
            }
        }
        let final_entries = read_json_opt::<Vec<SenderDeviceEntry>>(&paths.sender_devices())
            .unwrap()
            .unwrap();
        assert!(
            final_entries.len() <= MAX_REGISTERED_SENDERS,
            "global cap MAX_REGISTERED_SENDERS={MAX_REGISTERED_SENDERS} must never be exceeded (got {})",
            final_entries.len()
        );
    }
}
