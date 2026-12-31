use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use datazoo_link_core::{
    b64url_decode, b64url_encode, build_collect_proof_message, compute_collect_response_mac,
    compute_pairing_sas_v2, compute_pairing_transcript_mac, ec_generate, ec_private_from_pem,
    ec_private_pem, es256_sign, find_online_key, format_clock_skew_guidance, is_loopback_host,
    is_security_relevant_unknown_field, jwk_from_ec, jwk_thumbprint, jws, parse_pairing_string,
    parse_strict_json, parse_url, pin_set_contains_ct, read_checked_i64, sha256_hex, verify_bootstrap,
    verify_pairing_sas, verify_pairing_transcript_mac, Clock, ErrorCode, JsonValue, LinkError,
    PairingString, Result, SystemClock, ENROLLMENT_EXPIRY_LEEWAY_SEC, ENROLLMENT_FUTURE_LEEWAY_SEC,
    ENROLLMENT_TYP, MAX_ENROLLMENT_JWT_LIFETIME_SEC, MIN_PAIRING_SECRET_BYTES,
    TRUST_BUNDLE_FUTURE_LEEWAY_SEC,
};
use zeroize::Zeroize;

use crate::enrollment::{CloudEnrollment, EnrollmentStore};
use crate::http_client::{HttpClient, HttpRequest};
use crate::replay_ledger::{make_enrollment_scope, ReplayLedger};
use crate::signer::{map_keychain_error, DeviceSigner};

#[derive(Clone, Default)]
pub struct PairingClaimRequest {
    pub pairing_string: String,
    pub gateway_origin: String,
    pub code: String,
    pub pair_secret_raw: Vec<u8>,
    pub trust_root_thumbprint: String,
    pub host: String,
    pub sap_sid: String,
    pub sap_client: String,
    pub outpost_version: String,
    pub ca_bundle_path: Option<PathBuf>,
    pub timeout_ms: u64,
}

impl std::fmt::Debug for PairingClaimRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PairingClaimRequest")
            .field("has_pairing_string", &!self.pairing_string.is_empty())
            .field("gateway_origin", &self.gateway_origin)
            .field("code", &"<redacted>")
            .field("pair_secret_len", &self.pair_secret_raw.len())
            .field("trust_root_thumbprint", &self.trust_root_thumbprint)
            .field("host", &self.host)
            .field("sap_sid", &self.sap_sid)
            .field("sap_client", &self.sap_client)
            .field("outpost_version", &self.outpost_version)
            .field("timeout_ms", &self.timeout_ms)
            .finish()
    }
}

/// Optional pluggable pairing URI codec (default: canonical `epl-pair://v2` parser).
pub trait PairingUriCodec: Send + Sync {
    fn parse(&self, uri: &str, allow_insecure_transport: bool) -> Result<PairingString>;
}

#[derive(Debug, Default, Clone, Copy)]
pub struct EplPairV2Codec;

impl PairingUriCodec for EplPairV2Codec {
    fn parse(&self, uri: &str, allow_insecure_transport: bool) -> Result<PairingString> {
        parse_pairing_string(uri, allow_insecure_transport)
    }
}

/// Re-validates the security invariants of a decoded `PairingString` tuple from any codec.
pub fn validate_pairing_tuple(
    ps: &PairingString,
    allow_insecure_transport: bool,
) -> Result<PairingString> {
    let gateway_origin = normalize_origin(&ps.gateway_origin, allow_insecure_transport)?;
    if ps.code.is_empty() || ps.code.len() > 128 || ps.code.contains('|') {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "pairing: code must be non-empty, <=128 bytes, and contain no '|'",
        ));
    }
    if ps.pair_secret_raw.len() < MIN_PAIRING_SECRET_BYTES {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "pairing: secret must be at least 128 bits",
        ));
    }
    let tp_ok = ps.trust_root_thumbprint.len() == 43
        && matches!(b64url_decode(&ps.trust_root_thumbprint), Ok(raw) if raw.len() == 32);
    if !tp_ok {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "pairing: invalid trust root thumbprint",
        ));
    }
    Ok(PairingString {
        gateway_origin,
        code: ps.code.clone(),
        pair_secret_raw: ps.pair_secret_raw.clone(),
        trust_root_thumbprint: ps.trust_root_thumbprint.clone(),
    })
}

#[derive(Debug, Clone)]
pub enum CollectOutcome {
    Confirmed(Box<CloudEnrollment>),
    Pending { retry_after_ms: u64 },
    Cancelled,
}

fn parse_retry_after_ms(val: &str) -> u64 {
    let s = val.trim();
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return 0;
    }
    s.parse::<u64>().unwrap_or(0).min(3600).saturating_mul(1000)
}

#[derive(Default)]
pub struct PairingClientConfig {
    pub allow_insecure_transport: bool,
    pub pinned_root_thumbprints: BTreeSet<String>,
    pub allowed_link_hosts: BTreeSet<String>,
    pub on_unpair: Option<Arc<dyn Fn() + Send + Sync>>,
    /// Optional OS keychain / hardware-backed ES256 signer.
    /// When provided, pairing signs proofs via this trait and stores empty `outpost_privkey_pem`.
    pub device_signer: Option<Arc<dyn DeviceSigner>>,
    /// Optional pairing URI codec; `None` defaults to `EplPairV2Codec`.
    pub uri_codec: Option<Arc<dyn PairingUriCodec>>,
}

impl std::fmt::Debug for PairingClientConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PairingClientConfig")
            .field("allow_insecure_transport", &self.allow_insecure_transport)
            .field("pinned_root_count", &self.pinned_root_thumbprints.len())
            .field("allowed_link_hosts", &self.allowed_link_hosts)
            .finish()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingPairing {
    pub pairing_id: String,
    pub gateway_origin: String,
    pub tenant_id: String,
    pub org_name: String,
    pub admin_display: String,
    pub sas: String,
    pub trust_root_thumbprint: String,
    pub outpost_pubkey_kid: String,
    pub mutual_hmac_verified: bool,
    pub local_confirmed: bool,
}

#[derive(Clone)]
struct PendingState {
    info: PendingPairing,
    epoch: u64,
    nonce_c: String,
    nonce_g: String,
    privkey_pem: String,
    pair_secret_raw: Vec<u8>,
    pubkey_thumbprint: String,
    pinned_root_thumbprints: BTreeSet<String>,
    ca_bundle_path: Option<PathBuf>,
}

impl Drop for PendingState {
    fn drop(&mut self) {
        self.privkey_pem.zeroize();
        self.pair_secret_raw.zeroize();
    }
}

struct InnerState {
    epoch: u64,
    pending: Option<PendingState>,
}

pub struct PairingClient {
    http: Arc<dyn HttpClient>,
    store: Arc<dyn EnrollmentStore>,
    replay_ledger: Arc<dyn ReplayLedger>,
    approval_ledger: Option<Arc<dyn ReplayLedger>>,
    clock: Arc<dyn Clock>,
    cfg: PairingClientConfig,
    inner: Mutex<InnerState>,
}

impl std::fmt::Debug for PairingClient {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PairingClient").finish_non_exhaustive()
    }
}

fn normalize_origin(origin: &str, allow_insecure: bool) -> Result<String> {
    let u = parse_url(origin)?;
    if u.scheme != "https" && !(allow_insecure && u.scheme == "http" && is_loopback_host(&u.host)) {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "pairing: gateway_origin must use https://",
        ));
    }
    if !u.target.is_empty() && u.target != "/" {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "pairing: gateway_origin must not contain path/query",
        ));
    }
    let default_port =
        (u.scheme == "https" && u.port == "443") || (u.scheme == "http" && u.port == "80");
    let host = u.host.to_ascii_lowercase();
    if u.port.is_empty() || default_port {
        Ok(format!("{}://{host}", u.scheme))
    } else {
        Ok(format!("{}://{host}:{}", u.scheme, u.port))
    }
}

fn validate_link_url(link_url: &str, origin_host: &str, cfg: &PairingClientConfig) -> Result<()> {
    let u = parse_url(link_url)?;
    if u.scheme != "wss"
        && !(cfg.allow_insecure_transport && u.scheme == "ws" && is_loopback_host(&u.host))
    {
        return Err(LinkError::new(
            ErrorCode::InvalidArgument,
            "pairing: link_url must use wss://",
        ));
    }
    let host_low = u.host.to_ascii_lowercase();
    let orig_low = origin_host.to_ascii_lowercase();
    let ok = host_low == orig_low
        || cfg
            .allowed_link_hosts
            .iter()
            .any(|a| a.to_ascii_lowercase() == host_low);
    if !ok {
        return Err(LinkError::new(
            ErrorCode::ProtocolViolation,
            "pairing: link_url host does not match gateway_origin or allowlist",
        ));
    }
    Ok(())
}

fn req_str(obj: &BTreeMap<String, JsonValue>, k: &str) -> Result<String> {
    match obj.get(k).and_then(JsonValue::as_str) {
        Some(s) if !s.is_empty() => Ok(s.to_owned()),
        _ => Err(LinkError::new(
            ErrorCode::ProtocolViolation,
            format!("pairing: missing/empty string field {k}"),
        )),
    }
}

impl PairingClient {
    pub fn new(
        http: Arc<dyn HttpClient>,
        store: Arc<dyn EnrollmentStore>,
        replay_ledger: Arc<dyn ReplayLedger>,
        approval_ledger: Option<Arc<dyn ReplayLedger>>,
        clock: Option<Arc<dyn Clock>>,
        cfg: PairingClientConfig,
    ) -> Self {
        Self {
            http,
            store,
            replay_ledger,
            approval_ledger,
            clock: clock.unwrap_or_else(|| Arc::new(SystemClock)),
            cfg,
            inner: Mutex::new(InnerState {
                epoch: 0,
                pending: None,
            }),
        }
    }

    pub async fn claim(&self, req: &PairingClaimRequest) -> Result<PendingPairing> {
        let (origin_raw, code, pair_secret, explicit_root_tp) = if !req.pairing_string.is_empty() {
            let raw_ps = if let Some(ref codec) = self.cfg.uri_codec {
                codec.parse(&req.pairing_string, self.cfg.allow_insecure_transport)?
            } else {
                parse_pairing_string(&req.pairing_string, self.cfg.allow_insecure_transport)?
            };
            let ps = validate_pairing_tuple(&raw_ps, self.cfg.allow_insecure_transport)?;
            (
                ps.gateway_origin.clone(),
                ps.code.clone(),
                ps.pair_secret_raw.clone(),
                ps.trust_root_thumbprint.clone(),
            )
        } else {
            (
                req.gateway_origin.clone(),
                req.code.clone(),
                req.pair_secret_raw.clone(),
                req.trust_root_thumbprint.clone(),
            )
        };

        if code.is_empty() {
            return Err(LinkError::new(
                ErrorCode::InvalidArgument,
                "pairing: code must not be empty",
            ));
        }
        if pair_secret.len() < MIN_PAIRING_SECRET_BYTES {
            return Err(LinkError::new(
                ErrorCode::InvalidArgument,
                "Use the full pairing link/QR code from your gateway admin panel (bare typed codes without a 128-bit pairing secret are disabled for security).",
            ));
        }

        let mut effective_pins = BTreeSet::new();
        if !self.cfg.pinned_root_thumbprints.is_empty() && !explicit_root_tp.is_empty() {
            if !pin_set_contains_ct(&self.cfg.pinned_root_thumbprints, &explicit_root_tp) {
                return Err(LinkError::new(
                    ErrorCode::TrustInvalid,
                    "This pairing link does not match your gateway's trusted security root. Generate a fresh pairing link from the gateway admin panel and try again.",
                ));
            }
            effective_pins.insert(explicit_root_tp);
        } else if !explicit_root_tp.is_empty() {
            effective_pins.insert(explicit_root_tp);
        } else if !self.cfg.pinned_root_thumbprints.is_empty() {
            effective_pins = self.cfg.pinned_root_thumbprints.clone();
        } else {
            return Err(LinkError::new(
                ErrorCode::TrustInvalid,
                "Cannot verify this gateway's identity safely: use the full pairing link/QR code from your gateway admin panel or configure a pinned trust root.",
            ));
        }

        let origin = normalize_origin(&origin_raw, self.cfg.allow_insecure_transport)?;
        let (op_jwk, priv_pem) = if let Some(ref signer) = self.cfg.device_signer {
            let jwk = signer.public_jwk().map_err(map_keychain_error)?;
            (jwk, String::new())
        } else {
            let op_key = ec_generate();
            let jwk = jwk_from_ec(op_key.verifying_key())?;
            let pem = ec_private_pem(&op_key)?;
            (jwk, pem)
        };
        let op_tp = jwk_thumbprint(&op_jwk)?;
        let nonce_c = datazoo_link_core::rand_hex(16);

        let body = serde_json::to_vec(&serde_json::json!({
            "code": code,
            "pubkey_jwk": op_jwk,
            "nonce_c": nonce_c,
            "host": req.host,
            "sap_sid": req.sap_sid,
            "sap_client": req.sap_client,
            "version": req.outpost_version,
        }))
        .map_err(|_| LinkError::new(ErrorCode::InternalError, "serialize /pair/claim body"))?;

        let mut headers = BTreeMap::new();
        headers.insert("Content-Type".to_owned(), "application/json".to_owned());
        let http_req = HttpRequest {
            method: "POST".to_owned(),
            url: format!("{origin}/pair/claim"),
            headers,
            body,
            timeout_ms: if req.timeout_ms == 0 {
                15_000
            } else {
                req.timeout_ms
            },
            ca_bundle_path: req.ca_bundle_path.clone(),
        };

        let claim_epoch = {
            let inner = self
                .inner
                .lock()
                .map_err(|_| LinkError::new(ErrorCode::InternalError, "pairing client poisoned"))?;
            inner.epoch
        };

        let resp = self.http.send(&http_req).await?;
        if !(200..300).contains(&resp.status) {
            return Err(LinkError::new(
                ErrorCode::ProtocolViolation,
                format!("pairing: /pair/claim rejected with HTTP {}", resp.status),
            ));
        }

        let parsed = parse_strict_json(&resp.body)?;
        let JsonValue::Object(j) = parsed else {
            return Err(LinkError::new(
                ErrorCode::MalformedInput,
                "pairing: /pair/claim returned non-object JSON",
            ));
        };

        let pairing_id = req_str(&j, "pairing_id")?;
        let resp_origin = normalize_origin(
            &req_str(&j, "gateway_origin")?,
            self.cfg.allow_insecure_transport,
        )?;
        let tenant_id = req_str(&j, "tenant_id")?;
        let org_name = req_str(&j, "org_name")?;
        let admin_display = req_str(&j, "admin_display")?;
        let nonce_g = req_str(&j, "nonce_g")?;
        let gw_sas = req_str(&j, "sas")?;
        let resp_root_tp = req_str(&j, "trust_root_thumbprint")?;

        if resp_origin != origin {
            return Err(LinkError::new(
                ErrorCode::ProtocolViolation,
                "The gateway returned a mismatched address. Pairing was stopped to protect your connection.",
            ));
        }
        if !pin_set_contains_ct(&effective_pins, &resp_root_tp) {
            return Err(LinkError::new(
                ErrorCode::TrustInvalid,
                "The gateway's security root does not match your trusted pairing link. Pairing was stopped — a proxy or different server may be intercepting this connection.",
            ));
        }

        if let Some(server_time_s) = read_checked_i64(&j, "server_time_s") {
            if server_time_s > 0 {
                let offset_s = server_time_s - self.clock.now_s();
                if !(-TRUST_BUNDLE_FUTURE_LEEWAY_SEC..=TRUST_BUNDLE_FUTURE_LEEWAY_SEC)
                    .contains(&offset_s)
                {
                    return Err(LinkError::clock_skew(
                        offset_s,
                        format!(
                            "pairing: {}",
                            format_clock_skew_guidance(offset_s, TRUST_BUNDLE_FUTURE_LEEWAY_SEC)
                        ),
                    ));
                }
            }
        }

        let gw_mac = req_str(&j, "gw_mac")?;
        let expected_gw_mac = compute_pairing_transcript_mac(
            &pair_secret,
            &origin,
            &tenant_id,
            &pairing_id,
            &resp_root_tp,
            &op_tp,
            &nonce_g,
            &nonce_c,
            "gateway-v2",
        )?;
        if !verify_pairing_transcript_mac(&expected_gw_mac, &gw_mac) {
            return Err(LinkError::new(
                ErrorCode::ProtocolViolation,
                "Could not verify the gateway's pairing handshake. Pairing was stopped to protect your connection — check for a network proxy or generate a new pairing link.",
            ));
        }

        let computed_sas = compute_pairing_sas_v2(
            &origin,
            &tenant_id,
            &code,
            &op_jwk,
            &resp_root_tp,
            &nonce_g,
            &nonce_c,
        )?;
        if !verify_pairing_sas(&computed_sas, &gw_sas) {
            return Err(LinkError::new(
                ErrorCode::ProtocolViolation,
                "The verification code did not match the gateway response. Pairing was stopped to protect your connection.",
            ));
        }

        let info = PendingPairing {
            pairing_id,
            gateway_origin: origin,
            tenant_id,
            org_name,
            admin_display,
            sas: computed_sas,
            trust_root_thumbprint: resp_root_tp.clone(),
            outpost_pubkey_kid: op_tp.clone(),
            mutual_hmac_verified: true,
            local_confirmed: false,
        };
        let mut pinned_roots = BTreeSet::new();
        pinned_roots.insert(resp_root_tp);

        let mut inner = self
            .inner
            .lock()
            .map_err(|_| LinkError::new(ErrorCode::InternalError, "pairing client poisoned"))?;
        if inner.epoch != claim_epoch {
            return Err(LinkError::new(
                ErrorCode::ProtocolViolation,
                "pairing: cancelled or superseded while /pair/claim was in flight",
            ));
        }
        inner.epoch += 1;
        let epoch = inner.epoch;
        inner.pending = Some(PendingState {
            info: info.clone(),
            epoch,
            nonce_c,
            nonce_g,
            privkey_pem: priv_pem,
            pair_secret_raw: pair_secret,
            pubkey_thumbprint: op_tp,
            pinned_root_thumbprints: pinned_roots,
            ca_bundle_path: req.ca_bundle_path.clone(),
        });
        Ok(info)
    }

    pub fn pending(&self) -> Option<PendingPairing> {
        self.inner.lock().ok()?.pending.as_ref().map(|p| p.info.clone())
    }

    pub fn confirm_local(&self, pairing_id: &str, expected_sas: &str) -> Result<()> {
        let mut inner = self
            .inner
            .lock()
            .map_err(|_| LinkError::new(ErrorCode::InternalError, "pairing client poisoned"))?;
        let st = inner.pending.as_mut().ok_or_else(|| {
            LinkError::new(
                ErrorCode::ProtocolViolation,
                "pairing: no pending pairing to confirm",
            )
        })?;
        if st.info.pairing_id != pairing_id {
            return Err(LinkError::new(
                ErrorCode::ProtocolViolation,
                "pairing: pairing_id mismatch on local confirmation",
            ));
        }
        if !verify_pairing_sas(&st.info.sas, expected_sas) {
            return Err(LinkError::new(
                ErrorCode::ProtocolViolation,
                "pairing: SAS mismatch on local confirmation",
            ));
        }
        st.info.local_confirmed = true;
        Ok(())
    }

    pub fn reject_local(&self) {
        if let Ok(mut inner) = self.inner.lock() {
            inner.epoch += 1;
            inner.pending = None;
        }
    }

    pub async fn collect(&self, timeout_ms: u64) -> Result<CloudEnrollment> {
        match self.collect_once(timeout_ms, None).await? {
            CollectOutcome::Confirmed(e) => Ok(*e),
            CollectOutcome::Pending { .. } | CollectOutcome::Cancelled => Err(LinkError::new(
                ErrorCode::ProtocolViolation,
                "pairing: /pair/collect is still pending confirmation",
            )),
        }
    }

    pub async fn collect_once(
        &self,
        timeout_ms: u64,
        cancel: Option<&tokio::sync::watch::Receiver<bool>>,
    ) -> Result<CollectOutcome> {
        if let Some(rx) = cancel {
            if *rx.borrow() {
                return Ok(CollectOutcome::Cancelled);
            }
        }
        let st = {
            let inner = self
                .inner
                .lock()
                .map_err(|_| LinkError::new(ErrorCode::InternalError, "pairing client poisoned"))?;
            let p = inner.pending.as_ref().ok_or_else(|| {
                LinkError::new(
                    ErrorCode::ProtocolViolation,
                    "pairing: no pending pairing to collect",
                )
            })?;
            if !p.info.local_confirmed {
                return Err(LinkError::new(
                    ErrorCode::ProtocolViolation,
                    "pairing: explicit local confirmation required before collect",
                ));
            }
            p.clone()
        };

        let proof_msg = build_collect_proof_message(
            &st.info.gateway_origin,
            &st.info.tenant_id,
            &st.info.pairing_id,
            &st.pubkey_thumbprint,
            &st.nonce_g,
            &st.nonce_c,
        )?;
        let sig_raw = if let Some(ref signer) = self.cfg.device_signer {
            signer
                .sign_es256(proof_msg.as_bytes())
                .map_err(map_keychain_error)?
        } else {
            let op_priv = ec_private_from_pem(&st.privkey_pem)?;
            es256_sign(&op_priv, proof_msg.as_bytes())
        };
        let client_mac = compute_pairing_transcript_mac(
            &st.pair_secret_raw,
            &st.info.gateway_origin,
            &st.info.tenant_id,
            &st.info.pairing_id,
            &st.info.trust_root_thumbprint,
            &st.pubkey_thumbprint,
            &st.nonce_g,
            &st.nonce_c,
            "outpost-v2",
        )?;

        let body = serde_json::to_vec(&serde_json::json!({
            "pairing_id": st.info.pairing_id,
            "nonce_c": st.nonce_c,
            "sig": b64url_encode(&sig_raw),
            "client_mac": client_mac,
        }))
        .map_err(|_| LinkError::new(ErrorCode::InternalError, "serialize /pair/collect body"))?;

        let mut headers = BTreeMap::new();
        headers.insert("Content-Type".to_owned(), "application/json".to_owned());
        let http_req = HttpRequest {
            method: "POST".to_owned(),
            url: format!("{}/pair/collect", st.info.gateway_origin),
            headers,
            body,
            timeout_ms: if timeout_ms == 0 { 15_000 } else { timeout_ms },
            ca_bundle_path: st.ca_bundle_path.clone(),
        };

        let resp = if let Some(rx) = cancel {
            let mut rx_c = rx.clone();
            tokio::select! {
                biased;
                _ = async {
                    if rx_c.wait_for(|v| *v).await.is_err() {
                        std::future::pending::<()>().await;
                    }
                } => return Ok(CollectOutcome::Cancelled),
                r = self.http.send(&http_req) => r?,
            }
        } else {
            self.http.send(&http_req).await?
        };
        if resp.status == 202 || resp.status == 425 {
            let retry_after_ms = resp
                .headers
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case("retry-after"))
                .map(|(_, v)| parse_retry_after_ms(v))
                .unwrap_or(0);
            return Ok(CollectOutcome::Pending { retry_after_ms });
        }
        if !(200..300).contains(&resp.status) {
            return Err(LinkError::new(
                ErrorCode::ProtocolViolation,
                format!("pairing: /pair/collect rejected with HTTP {}", resp.status),
            ));
        }

        let parsed = parse_strict_json(&resp.body)?;
        let JsonValue::Object(j) = parsed else {
            return Err(LinkError::new(
                ErrorCode::MalformedInput,
                "pairing: /pair/collect returned non-object JSON",
            ));
        };

        let outpost_id = req_str(&j, "outpost_id")?;
        let tenant_id = req_str(&j, "tenant_id")?;
        if tenant_id != st.info.tenant_id {
            return Err(LinkError::new(
                ErrorCode::TrustTenantMismatch,
                "pairing: /pair/collect tenant_id mismatch",
            ));
        }
        let enrollment_gen = j
            .get("enrollment_gen")
            .and_then(JsonValue::as_u64_exact)
            .unwrap_or(0);
        if enrollment_gen == 0 {
            return Err(LinkError::new(
                ErrorCode::ProtocolViolation,
                "pairing: enrollment_gen must be > 0",
            ));
        }
        let scope = make_enrollment_scope(&tenant_id, &outpost_id);
        if self.replay_ledger.is_scope_retired(&scope, enrollment_gen) {
            return Err(LinkError::new(
                ErrorCode::ProtocolViolation,
                "pairing: enrollment_gen is permanently retired for this outpost",
            ));
        }

        let owner_sub = req_str(&j, "owner_sub")?;
        let account_issuer = if j.contains_key("account_issuer") {
            req_str(&j, "account_issuer")?
        } else {
            st.info.gateway_origin.clone()
        };
        if !datazoo_link_core::ct_equals_str(&account_issuer, &st.info.gateway_origin) {
            return Err(LinkError::new(
                ErrorCode::TrustIssuerMismatch,
                "pairing: account_issuer does not match gateway_origin",
            ));
        }
        let link_url = req_str(&j, "link_url")?;
        let origin_parsed = parse_url(&st.info.gateway_origin)?;
        validate_link_url(&link_url, &origin_parsed.host, &self.cfg)?;

        let bundle_jwt = req_str(&j, "trust_bundle_jwt")?;
        let now_s = self.clock.now_s();
        let trust_bundle = verify_bootstrap(
            &bundle_jwt,
            &st.info.gateway_origin,
            &tenant_id,
            &st.pinned_root_thumbprints,
            now_s,
        )?;

        let enrollment_jwt = req_str(&j, "enrollment_jwt")?;
        let gw_collect_mac = req_str(&j, "gw_collect_mac")?;
        let expected_collect_mac = compute_collect_response_mac(
            &st.pair_secret_raw,
            &st.info.gateway_origin,
            &tenant_id,
            &st.info.pairing_id,
            &st.info.trust_root_thumbprint,
            &st.pubkey_thumbprint,
            &st.nonce_g,
            &st.nonce_c,
            &sha256_hex(bundle_jwt.as_bytes()),
            &sha256_hex(enrollment_jwt.as_bytes()),
        )?;
        if !verify_pairing_transcript_mac(&expected_collect_mac, &gw_collect_mac) {
            return Err(LinkError::new(
                ErrorCode::ProtocolViolation,
                "Could not confirm this trust bundle was issued live by your gateway. Pairing was stopped to protect your connection — generate a new pairing link.",
            ));
        }

        let verified_enroll = jws::verify_es256(&enrollment_jwt, ENROLLMENT_TYP, |kid| {
            find_online_key(&trust_bundle, kid)
        })?;
        let ec = &verified_enroll.claims;
        const KNOWN_ENROLL: &[&str] = &[
            "iss",
            "tid",
            "pairing_id",
            "outpost_id",
            "enrollment_gen",
            "owner_sub",
            "account_issuer",
            "link_url",
            "outpost_pubkey_thumbprint",
            "nonce_g",
            "nonce_c",
            "iat",
            "exp",
        ];
        for k in ec.keys() {
            if !KNOWN_ENROLL.contains(&k.as_str()) && is_security_relevant_unknown_field(k) {
                return Err(LinkError::new(
                    ErrorCode::ProtocolViolation,
                    format!("pairing: enrollment token contains unsupported security-relevant claim {k}"),
                ));
            }
        }
        let e_iat = read_checked_i64(ec, "iat").ok_or_else(|| {
            LinkError::new(ErrorCode::ProtocolViolation, "pairing: invalid enrollment iat")
        })?;
        let e_exp = read_checked_i64(ec, "exp").ok_or_else(|| {
            LinkError::new(ErrorCode::ProtocolViolation, "pairing: invalid enrollment exp")
        })?;
        if e_iat <= 0 || e_exp <= e_iat || (e_exp - e_iat) > MAX_ENROLLMENT_JWT_LIFETIME_SEC {
            return Err(LinkError::new(
                ErrorCode::ProtocolViolation,
                "pairing: enrollment token has invalid lifetime",
            ));
        }
        if e_iat > now_s + ENROLLMENT_FUTURE_LEEWAY_SEC {
            return Err(LinkError::clock_skew(
                e_iat - now_s,
                format!(
                    "pairing: enrollment token {}",
                    format_clock_skew_guidance(e_iat - now_s, ENROLLMENT_FUTURE_LEEWAY_SEC)
                ),
            ));
        }
        if e_exp <= now_s - ENROLLMENT_EXPIRY_LEEWAY_SEC {
            return Err(LinkError::new(
                ErrorCode::ProtocolViolation,
                "pairing: enrollment token has expired. Check your system clock (NTP sync) and start a new pairing.",
            ));
        }
        let check_str = |k: &str, expected: &str| -> Result<()> {
            let actual = req_str(ec, k)?;
            if !datazoo_link_core::ct_equals_str(&actual, expected) {
                return Err(LinkError::new(
                    ErrorCode::ProtocolViolation,
                    "The pairing enrollment details could not be verified — a proxy may have altered this response. Pairing was stopped to protect your connection.",
                ));
            }
            Ok(())
        };
        check_str("iss", &st.info.gateway_origin)?;
        check_str("tid", &tenant_id)?;
        check_str("pairing_id", &st.info.pairing_id)?;
        check_str("outpost_id", &outpost_id)?;
        check_str("owner_sub", &owner_sub)?;
        check_str("account_issuer", &account_issuer)?;
        check_str("link_url", &link_url)?;
        check_str("outpost_pubkey_thumbprint", &st.pubkey_thumbprint)?;
        check_str("nonce_g", &st.nonce_g)?;
        check_str("nonce_c", &st.nonce_c)?;
        let e_gen = ec
            .get("enrollment_gen")
            .and_then(JsonValue::as_u64_exact)
            .unwrap_or(0);
        if e_gen != enrollment_gen {
            return Err(LinkError::new(
                ErrorCode::ProtocolViolation,
                "pairing: enrollment_gen mismatch in enrollment_jwt",
            ));
        }

        let enrollment = CloudEnrollment {
            gateway_origin: st.info.gateway_origin.clone(),
            link_url,
            tenant_id,
            org_name: st.info.org_name.clone(),
            outpost_id,
            enrollment_gen,
            account_issuer,
            owner_sub,
            outpost_privkey_pem: st.privkey_pem.clone(),
            trust_bundle,
            active: true,
        };

        // Guard against concurrent unpair()/reject_local().
        {
            let mut inner = self
                .inner
                .lock()
                .map_err(|_| LinkError::new(ErrorCode::InternalError, "pairing client poisoned"))?;
            if inner.epoch != st.epoch {
                return Err(LinkError::new(
                    ErrorCode::ProtocolViolation,
                    "pairing: cancelled or superseded before commit",
                ));
            }
            self.store.save_atomic(&enrollment)?;
            inner.epoch += 1;
            inner.pending = None;
        }
        Ok(CollectOutcome::Confirmed(Box::new(enrollment)))
    }

    pub fn unpair(&self) -> Result<()> {
        if let Some(ref hook) = self.cfg.on_unpair {
            hook();
        }
        self.reject_local();

        let mut first_err: Option<LinkError> = None;
        let existing = match self.store.load() {
            Ok(e) => e,
            Err(err) => {
                first_err = Some(err);
                None
            }
        };
        if let Some(enr) = existing {
            let scope = make_enrollment_scope(&enr.tenant_id, &enr.outpost_id);
            let mut retired_ok = true;
            if let Err(e) = self.replay_ledger.retire_scope(&scope, enr.enrollment_gen) {
                retired_ok = false;
                if first_err.is_none() {
                    first_err = Some(e);
                }
            }
            if let Some(ref app) = self.approval_ledger {
                if let Err(e) = app.retire_scope(&scope, enr.enrollment_gen) {
                    retired_ok = false;
                    if first_err.is_none() {
                        first_err = Some(e);
                    }
                }
            }
            // Only clear entries after durable retirement succeeds so rollback can't lose replay state!
            if retired_ok {
                if let Err(e) = self.replay_ledger.clear_scope(&scope) {
                    if first_err.is_none() {
                        first_err = Some(e);
                    }
                }
                if let Some(ref app) = self.approval_ledger {
                    if let Err(e) = app.clear_scope(&scope) {
                        if first_err.is_none() {
                            first_err = Some(e);
                        }
                    }
                }
            }
        }
        if let Err(err) = self.store.wipe_atomic() {
            if first_err.is_none() {
                first_err = Some(err);
            }
        }
        match first_err {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }
}
