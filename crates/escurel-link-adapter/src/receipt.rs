use std::collections::BTreeMap;

use datazoo_link_core::{
    CoreSigner, JsonValue, b64url_decode, b64url_encode, canonicalize_json, es256_verify,
    is_valid_workspace_id,
};
use p256::ecdsa::VerifyingKey;
use serde::{Deserialize, Serialize};

use crate::errors::{AdapterError, Result};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OwnerReceipt {
    pub event_id: String,
    pub workspace: String,
    pub owner_node: String,
    pub revision: u64,
    pub content_sha256: String,
    pub issued_at_unix: i64,
    pub sig: String,
}

fn receipt_signing_bytes(r: &OwnerReceipt) -> Result<Vec<u8>> {
    if r.event_id.is_empty()
        || r.owner_node.is_empty()
        || r.content_sha256.len() != 64
        || r.issued_at_unix <= 0
        || !is_valid_workspace_id(&r.workspace)
    {
        return Err(AdapterError::CryptoError(
            "invalid owner receipt fields".to_owned(),
        ));
    }
    let mut m = BTreeMap::new();
    m.insert(
        "content_sha256".to_owned(),
        JsonValue::String(r.content_sha256.clone()),
    );
    m.insert("event_id".to_owned(), JsonValue::String(r.event_id.clone()));
    m.insert(
        "issued_at_unix".to_owned(),
        JsonValue::from_serde_json(&serde_json::json!(r.issued_at_unix)),
    );
    m.insert(
        "owner_node".to_owned(),
        JsonValue::String(r.owner_node.clone()),
    );
    m.insert(
        "revision".to_owned(),
        JsonValue::from_serde_json(&serde_json::json!(r.revision)),
    );
    m.insert(
        "workspace".to_owned(),
        JsonValue::String(r.workspace.clone()),
    );
    let canon = canonicalize_json(&JsonValue::Object(m))
        .map_err(|e| AdapterError::CryptoError(format!("JCS error: {e}")))?;
    Ok(canon.into_bytes())
}

pub fn sign_owner_receipt(
    signer: &dyn CoreSigner,
    event_id: impl Into<String>,
    workspace: impl Into<String>,
    owner_node: impl Into<String>,
    revision: u64,
    content_sha256: impl Into<String>,
    issued_at_unix: i64,
) -> Result<OwnerReceipt> {
    let mut receipt = OwnerReceipt {
        event_id: event_id.into(),
        workspace: workspace.into(),
        owner_node: owner_node.into(),
        revision,
        content_sha256: content_sha256.into(),
        issued_at_unix,
        sig: String::new(),
    };
    let msg = receipt_signing_bytes(&receipt)?;
    let sig64 = signer
        .sign_es256(&msg)
        .map_err(|e| AdapterError::CryptoError(format!("owner receipt sign failed: {e}")))?;
    receipt.sig = b64url_encode(&sig64);
    Ok(receipt)
}

pub fn verify_owner_receipt(receipt: &OwnerReceipt, owner_pubkey: &VerifyingKey) -> Result<()> {
    let sig = b64url_decode(&receipt.sig)
        .map_err(|_| AdapterError::CryptoError("invalid receipt signature base64url".to_owned()))?;
    if sig.len() != 64 {
        return Err(AdapterError::CryptoError(
            "receipt signature must be 64 bytes".to_owned(),
        ));
    }
    let msg = receipt_signing_bytes(receipt)?;
    if !es256_verify(owner_pubkey, &msg, &sig) {
        return Err(AdapterError::CryptoError(
            "receipt ES256 verification failed".to_owned(),
        ));
    }
    Ok(())
}
