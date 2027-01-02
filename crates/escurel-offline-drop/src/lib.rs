#![forbid(unsafe_code)]

pub mod envelope;
pub mod errors;
pub mod hpke;
pub mod keypair;
pub mod protocol;

pub use envelope::{
    DEFAULT_DROP_TTL_SEC, DROP_ENVELOPE_VERSION, DROP_HPKE_INFO, DROP_MAX_CHUNK_BYTES,
    DROP_MAX_PARTS, DROP_MAX_TOTAL_BYTES, DropAad, DropEnvelope, DropInnerPayload, DropPart,
    DropPartMeta, ExpectedDropContext, MAX_DROP_TTL_SEC, open_drop, reassemble_and_verify_parts,
    seal_drop, sign_inner_capture_request, split_ciphertext_parts, validate_drop_metadata,
    verify_inner_signature,
};
pub use errors::{DropError, Result};
pub use hpke::{
    AeadSuite, HpkeContextR, HpkeContextS, HpkeKeySchedule, KDF_HKDF_SHA256,
    KEM_DHKEM_P256_HKDF_SHA256, MODE_BASE, open_base_single_shot, seal_base_single_shot,
};
pub use keypair::{HpkeKeypair, HpkePublicKeyDescriptor};
pub use protocol::{
    GATEWAY_BOOTSTRAP_TOOL, canonical_drop_key_descriptor_message,
    canonical_sender_bootstrap_pop_message, derive_sender_device_id, normalize_gateway_origin_key,
};
