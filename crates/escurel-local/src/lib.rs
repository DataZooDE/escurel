//! Shared cross-platform local-mode primitives for `escurel-server` and `escurel-cli`.
//!
//! Kept deliberately dependency-light (`serde`, `serde_json`, `rand`, `toml`,
//! `thiserror`) so CLI binaries never pull in `escurel-server` or `duckdb`.

pub mod companion_token;
pub mod config;
pub mod device_auth;
pub mod fs;
pub mod lock;
pub mod pairing;
pub mod paths;
pub mod sync_migration;
pub mod token;

pub use companion_token::{
    COMPANION_TOKENS_FILE, CompanionRole, CompanionTokenError, CompanionTokenRecord,
    CompanionTokenStore, CompanionTokenSummary, CompanionTokenVerifier,
    DEFAULT_COMPANION_TOKEN_TTL_SECS, SHORT_LIVED_COMPANION_TOKEN_TTL_SECS, TokenCheck,
    companion_token_store_path, default_companion_tokens_path, validate_workspace_grant,
};
pub use config::{
    AuthSection, DEFAULT_LOCAL_LISTEN_HTTP, DEFAULT_PEER_SYNC_KINDS, DEFAULT_PEER_SYNC_SECS,
    ENV_GDRIVE_CLIENT_ID, ENV_GDRIVE_CLIENT_SECRET, ENV_ONEDRIVE_CLIENT_ID, EmbeddingSection,
    LocalConfig, NetworkProxyMode, NetworkProxySection, NetworkSection, RunnerSection,
    ServerSection, SyncSection, ValidatedWorkspaceSync, WorkspaceSection, WorkspaceSyncKind,
    default_device_name, default_oauth_client_id, default_oauth_client_id_with_env,
    default_oauth_client_secret, default_oauth_client_secret_with_env,
    validate_network_proxy_section, validate_proxy_url_no_userinfo, validate_sync_section,
    validate_sync_section_with_env,
};
pub use device_auth::{
    DeviceAuthError, DeviceKeyStore, DeviceSigningKeypair, FileDeviceKeyStore,
    MAX_POP_CLOCK_SKEW_SECS, OWNER_KEYS_FILE, OwnerKeypair, OwnerPublicBundle,
    SignedCaptureReceipt, compute_hpke_thumbprint, default_owner_keys_path,
    parse_p256_public_key_b64, verify_capture_receipt, verify_exchange_proof, verify_refresh_proof,
};
pub use fs::{
    atomic_replace_file, create_dir_0700, create_randomized_temp_file, random_hex,
    replace_file_with_backup_fallback, write_file_atomic, write_secret_0600,
    write_secret_0600_if_absent,
};
pub use lock::{
    LocalInstanceLock, LockError, LockState, MaintenanceLockStatus, ServerLockInfo, inspect_lock,
    inspect_maintenance,
};
pub use pairing::{
    DEFAULT_PAIRING_CODE_TTL_SECS, MAX_PAIRING_CODE_TTL_SECS, PAIRING_CODES_FILE,
    PairingCodeRecord, PairingCodeStore, PairingExchangeError, PairingState, PairingStatusSnapshot,
    current_unix_secs, default_pairing_codes_path, pairing_code_store_path,
};
pub use paths::{
    DetectedHarness, EnvLookup, FALLBACK_LOCAL_PORT_RANGE, FALLBACK_RUNNER_PORT_RANGE, ProcessEnv,
    REBUILD_CORPUS_MARKER, RunnerLockInfo, RunnerLockState, SYNC_MIGRATION_JOURNAL_FILE, TargetOs,
    WorkspaceLayout, backups_dir, default_config_path, default_config_path_for, default_data_dir,
    default_data_dir_for, default_escurel_root, default_escurel_root_for, default_token_path,
    default_workspace_sync_dir, default_workspace_sync_dir_for, detect_local_harnesses,
    detect_local_harnesses_for, expand_tilde, inspect_runner_lock, is_loopback_host,
    is_loopback_listen, non_empty_env, paths_overlap, pick_free_local_listen,
    pick_free_runner_listen, process_non_empty_env, read_oauth_client_secret_file,
    rebuild_corpus_marker_path, runner_ledger_path, runner_lock_path, runner_log_path,
    server_lock_path, server_log_path, sync_migration_journal_path, validate_workspace_name,
    workspace_dir,
};
pub use sync_migration::{
    ConflictPolicy, MigrationPhase, OAuthTokenState, SYNC_MIGRATION_JOURNAL_VERSION, SourcePolicy,
    SyncConflictItem, SyncEndpointSpec, SyncErrorItem, SyncHealthState, SyncMigrationError,
    SyncMigrationJournal, SyncPreflightPlan, WorkspaceSyncHealth, clear_migration_journal,
    inspect_oauth_token_file, inspect_oauth_token_file_at, preflight_sync_plan,
    preflight_sync_plan_with_env, read_migration_journal, write_migration_journal,
};
pub use token::{LocalBearerToken, TokenError, generate_hex_token, verify_token_permissions};
