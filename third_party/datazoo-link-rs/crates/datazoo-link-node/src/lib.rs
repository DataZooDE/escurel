#![forbid(unsafe_code)]

pub mod enrollment;
pub mod http_client;
pub mod pairing_client;
pub mod policy;
pub mod proxy;
pub mod relay_client;
pub mod replay_ledger;
pub mod signer;
pub mod tls;

pub use enrollment::{
    validate_enrollment, CloudEnrollment, EnrollmentStore, FileEnrollmentStore,
    InMemoryEnrollmentStore,
};
pub use http_client::{HttpClient, HttpRequest, HttpResponse, HyperlessHttpClient};
pub use pairing_client::{
    PairingClaimRequest, PairingClient, PairingClientConfig, PendingPairing,
};
pub use policy::{
    DispatchContext, FrameSender, LoopbackDispatcher, McpCallMeta, NodeTrustPolicy, OutboundItem,
    StreamCreditHandle, TrustDecision,
};
pub use proxy::{connect_tcp_with_proxy, ProxyConfig};
pub use relay_client::{
    ApprovalContextProvider, ConfirmContextProvider, RelayEvent, RelayLinkClient, RelayLinkConfig,
    RelayLinkState, WakeHandle,
};
pub use replay_ledger::{
    make_enrollment_scope, FileReplayLedger, InMemoryReplayLedger, ReplayLedger,
    DEFAULT_MAX_REPLAY_ENTRIES, MAX_REPLAY_FILE_BYTES,
};
pub use signer::{
    map_keychain_error, DeviceSigner, KeychainError, SoftwareDeviceSigner, ZeroizingPem,
};
pub use tls::{build_tls_client_config, server_name_for_host};
