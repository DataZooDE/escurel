//! Pure-Rust bridge wrapping the `escurel` CLI binary and JSON output parsing.
//!
//! No backend logic is duplicated here: every operation delegates to the
//! resolved `escurel` binary (or inspects its JSON output / loopback `/readyz`
//! payload).

mod capture;
mod detect;
mod embedding;
mod mcp;
mod paths;
mod process;
mod runner;
mod sync;
mod targets;
mod types;

#[cfg(test)]
mod tests;

pub(crate) use crate::sanitize::redact_secret;
pub use crate::sanitize::{
    CLI_FAILURE_MAX_CHARS, redact_log_secrets, sanitize_cli_failure, sanitize_profile_name,
    strip_ansi_escape_sequences,
};

pub use self::capture::{HttpCaptureSender, OutboxSummary};
pub use self::detect::{
    ClientTarget, DetectedClient, DetectedEnvKey, DetectedSyncFolder, WorkspaceContentCounts,
    build_connect_args, build_ingest_args, build_ingest_args_for_workspace, build_mobile_pair_args,
    build_mobile_status_args, build_mobile_unpair_args, count_workspace_content,
    detect_ai_clients_for, detect_provider_env_keys, detect_sync_folders,
    ensure_echo_harness_detected, find_echo_harness_binary, find_escurel_binary,
    find_escurel_binary_for, find_runner_binary, find_runner_binary_for, find_server_binary,
    find_server_binary_for, is_allowed_provider_env_var, mask_secret_preview,
    provider_env_var_candidates, run_connect, run_doctor, run_ingest, run_ingest_for_workspace,
    run_mobile_pair, run_mobile_status, run_mobile_unpair,
};
pub use self::embedding::{
    API_KEY_PROVIDERS, EMBEDDING_PROVIDERS, EmbeddingChange, FileSnapshot, apply_embedding_change,
    build_embedding_set_args, provider_api_key_path, run_embedding_set, save_provider_api_key_file,
};
pub(crate) use self::mcp::normalize_remote_base_and_suffix;
pub use self::mcp::{
    RefreshError, call_local_mcp, call_mcp_for_target, call_remote_mcp, compute_live_digest,
    compute_live_digest_with_inbox, ensure_fresh_remote_token, ensure_fresh_remote_token_bound,
    ensure_fresh_remote_token_typed, poll_live_digest_for_target,
};
pub use self::paths::{
    default_data_dir_for, default_escurel_root, default_escurel_root_for, expand_tilde,
    expand_tilde_for, nearest_existing_path, openable_roots, resolve_openable_folder,
    resolve_openable_path, resolve_workspace_folder, resolve_workspace_folder_for,
    should_autostart_daemon, should_skip_gui, skip_gui_reason, validate_workspace_name,
};
pub(crate) use self::process::configure_no_window;
pub use self::process::{
    CURRENT_VERSION, DEFAULT_UPDATE_API_URL, UpdateCheckResult, build_init_args,
    build_restore_args, build_uninstall_dry_run_args, build_workspace_add_args,
    check_latest_release_version, check_latest_release_version_with_current, compare_versions,
    enrich_status_with_readyz, parse_readyz_json, parse_status_json, parse_workspaces_json,
    run_backup, run_cli, run_cli_with_env, run_down, run_init, run_restore, run_status,
    run_uninstall_dry_run, run_up, run_workspace_add, run_workspace_use, run_workspaces,
};
pub use self::runner::{
    DEFAULT_LOG_TAIL_LINES, DatabaseFileInfo, LogTailResponse, MAX_LOG_TAIL_BYTES,
    MAX_LOG_TAIL_LINES, McpEndpointInfo, ProcessRuntimeInfo, RuntimeDetails,
    build_runner_config_args, build_runner_start_args, build_runner_start_args_with_profile,
    build_runner_stop_args, collect_runtime_details, parse_runner_detect_json, read_plain_log_tail,
    run_runner_config, run_runner_detect, run_runner_start, run_runner_start_with_profile,
    run_runner_stop,
};
pub use self::sync::{
    SyncLoginArgs, SyncSetArgs, build_sync_login_args, build_sync_now_args,
    build_sync_recover_args, build_sync_set_args, build_sync_set_args_with_env,
    build_sync_status_args, inspect_maintenance_lock, inspect_pending_migration_journal,
    maintenance_lock_from_status, parse_sync_ndjson_line, redact_sync_secrets, run_sync_now,
    run_sync_preview, run_sync_recover, run_sync_status, save_oauth_client_secret_file,
    stream_cli_ndjson, validate_https_verification_url,
};
pub use self::targets::{
    GatewayTarget, RemoteGatewayMetadata, RemoteGatewayProfile, decode_base64_bounded,
    load_remote_gateways, read_server_lock_url, remote_gateways_config_path, remove_remote_gateway,
    resolve_gateway_target, save_paired_gateway_profile, save_paired_gateway_profile_with_exchange,
    save_remote_gateways, upsert_remote_gateway, validate_remote_gateway_url,
};
pub(crate) use self::targets::{read_local_gateway_url_and_token, remove_remote_gateway_local};
pub use self::types::{
    CliError, DaemonState, DaemonStatus, DetectedHarness, EnvLookup, MaintenanceLockStatus,
    McpCallError, ProcessEnv, ReadyzSummary, RunnerProfileArgs, RunnerStatus, SyncConflictInfo,
    SyncErrorInfo, TargetOs, WorkspaceSummary, WorkspaceSyncHealth,
};
