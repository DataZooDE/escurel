#![forbid(unsafe_code)]

pub mod control;
pub mod enrollment;
pub mod http_client;
pub mod pairing_client;
pub mod policy;
pub mod proxy;
pub mod relay_client;
pub mod replay_ledger;
pub mod signer;
pub mod tls;

pub use control::{
    is_reserved_control_typ, peek_jws_typ, verify_signed_control_jws, ControlClaims,
    NodeControlHandler, OutboundStreamResult, CONTROL_EXPIRY_LEEWAY_SEC,
    CONTROL_FUTURE_LEEWAY_SEC, MAX_CONTROL_JWT_LIFETIME_SEC,
};
pub use enrollment::{
    validate_enrollment, CloudEnrollment, EnrollmentStore, FileEnrollmentStore,
    InMemoryEnrollmentStore, KeyProtector,
};
pub use http_client::{HttpClient, HttpRequest, HttpResponse, HyperlessHttpClient};
pub use pairing_client::{
    validate_pairing_tuple, CollectOutcome, EplPairV2Codec, PairingClaimRequest, PairingClient,
    PairingClientConfig, PairingUriCodec, PendingPairing,
};
pub use policy::{
    resolve_consent_decision, ConsentDecision, DispatchContext, FrameSender, LoopbackDispatcher,
    McpCallMeta, NodeTrustPolicy, OutboundItem, ResolvedConsent, StreamCreditHandle, TrustDecision,
};
pub use proxy::{
    connect_tcp_with_proxy, decide_proxy, decide_proxy_async, detect_windows_service_account,
    is_loopback_host_extended, make_basic_proxy_auth, make_env_proxy_resolver,
    make_origin_guarded_sspi_auth, make_os_sspi_proxy_auth_factory, make_proxy_auths,
    make_proxy_resolver, normalize_macos_exception, open_proxy_tunnel, parse_proxy_url,
    parse_winhttp_proxy_list, proxy_bypass, proxy_source_id, proxy_source_label,
    resolve_os_system_proxy, run_connect_handshake, ConnectStream, ParsedProxy, PasswordProvider,
    ProxyAuthFactory, ProxyAuthenticator, ProxyConfig, ProxyDecision, ProxyEndpoint, ProxyMode,
    ProxyOrigin, ProxyResolution, ProxyResolver, ProxyRoute, ProxySource, ProxyWarningCode,
};
pub use relay_client::{
    ApprovalContextProvider, ConfirmContextProvider, RelayEvent, RelayLinkClient, RelayLinkConfig,
    RelayLinkState, WakeHandle, DEFAULT_MAX_CONCURRENT_QUACK, DEFAULT_MAX_STREAMING_RESPONSE_BYTES,
};
pub use replay_ledger::{
    make_enrollment_scope, FileReplayLedger, InMemoryReplayLedger, ReplayLedger,
    DEFAULT_MAX_REPLAY_ENTRIES, MAX_REPLAY_FILE_BYTES,
};
pub use signer::{
    map_keychain_error, DeviceSigner, KeychainError, SoftwareDeviceSigner, ZeroizingPem,
};
pub use tls::{build_tls_client_config, server_name_for_host, validate_ca_bundle_file};
