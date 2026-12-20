//! Shared cross-platform local-mode primitives for `escurel-server` and `escurel-cli`.
//!
//! Kept deliberately dependency-light (`serde`, `serde_json`, `rand`, `toml`,
//! `thiserror`) so CLI binaries never pull in `escurel-server` or `duckdb`.

pub mod config;
pub mod fs;
pub mod lock;
pub mod paths;
pub mod token;

pub use config::{
    AuthSection, DEFAULT_LOCAL_LISTEN_HTTP, DEFAULT_PEER_SYNC_KINDS, DEFAULT_PEER_SYNC_SECS,
    EmbeddingSection, LocalConfig, ServerSection, SyncSection, ValidatedWorkspaceSync,
    WorkspaceSection, WorkspaceSyncKind, default_device_name, validate_sync_section,
    validate_sync_section_with_env,
};
pub use fs::{
    atomic_replace_file, create_dir_0700, create_randomized_temp_file, random_hex,
    replace_file_with_backup_fallback, write_file_atomic, write_secret_0600,
    write_secret_0600_if_absent,
};
pub use lock::{LocalInstanceLock, LockError, LockState, ServerLockInfo, inspect_lock};
pub use paths::{
    EnvLookup, FALLBACK_LOCAL_PORT_RANGE, ProcessEnv, REBUILD_CORPUS_MARKER, TargetOs,
    WorkspaceLayout, backups_dir, default_config_path, default_config_path_for, default_data_dir,
    default_data_dir_for, default_escurel_root, default_escurel_root_for, default_token_path,
    default_workspace_sync_dir, default_workspace_sync_dir_for, expand_tilde, is_loopback_host,
    is_loopback_listen, non_empty_env, paths_overlap, pick_free_local_listen,
    process_non_empty_env, rebuild_corpus_marker_path, server_lock_path, server_log_path,
    validate_workspace_name, workspace_dir,
};
pub use token::{LocalBearerToken, TokenError, generate_hex_token, verify_token_permissions};
