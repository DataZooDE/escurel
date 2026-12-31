#![forbid(unsafe_code)]

pub mod dispatcher;
pub mod drainer;
pub mod errors;
pub mod events;
pub mod ingest;
pub mod pairing;
pub mod policy;
pub mod receipt;

pub use dispatcher::{
    ApprovalHandler, AuditRecord, AuditSink, EscurelLinkDispatcher, EventHintSource,
    InMemoryAuditSink, MAX_IN_FLIGHT_MCP_TASKS, McpBackend, McpForwardRequest, McpForwardResponse,
};
pub use drainer::{
    DEFAULT_MAX_OFFLINE_AGE_SEC, DrainOutcome, DrainSummary, DropCommitOutcome, DropCommitSink,
    DropGatewayClient, InMemoryRevocationStore, NackReason, OfflineDropDrainer, PendingDropSummary,
    RevocationDelta, RevocationStore, SenderDeviceRecord, SenderKeyDirectory,
};
pub use errors::{AdapterError, Result};
pub use events::{MAX_SSE_HINT_BYTES, SseHint, encode_sse_hint, validate_sse_hint_bytes};
pub use ingest::{
    ChunkedIngestService, CommittedBlobMeta, DEFAULT_IDLE_SESSION_TTL, FileIngestStore,
    INGEST_CHUNK_SIZE_BYTES, InMemoryIngestStore, IngestBeginRequest, IngestBeginResponse,
    IngestCommitRequest, IngestCommitResult, IngestPartRequest, IngestPartResponse, IngestStore,
    MAX_ACTIVE_SESSIONS, MAX_IN_FLIGHT_CHUNKS, MAX_SESSIONS_PER_WORKSPACE, MAX_STAGED_TOTAL_BYTES,
    MAX_TOTAL_UPLOAD_BYTES, MAX_UPLOAD_RAM_BYTES,
};
pub use pairing::{
    EPL_PAIR_PREFIX, NodePairingInput, PAIR_URI_PREFIX_ESCUREL, normalize_escurel_pairing_uri,
    parse_node_pairing_input,
};
pub use policy::{
    ApprovalMode, EscurelPolicyConfig, EscurelTrustPolicy, WorkspaceAclChecker,
    default_read_only_tools,
};
pub use receipt::{OwnerReceipt, sign_owner_receipt, verify_owner_receipt};
