//! The crate's shared integration-test binary.
//!
//! Cargo compiles every `tests/*.rs` file into its own executable, each
//! statically linking the whole dependency graph (DuckDB included). Files
//! that sit *inside* `tests/suite/` are not targets in their own right, so
//! declaring them as modules here collapses them into one binary.
//!
//! Adding a test file: put it in `tests/suite/` and add its `mod` line
//! below. A file that is not listed here is silently not compiled — nothing
//! warns you about it.
//!
//! Two files deliberately stay OUT of this binary, as their own targets,
//! because they assert on the *process-global* `tracing` subscriber and so
//! genuinely need process isolation:
//!
//! * `tests/logs_json.rs` installs its own subscriber via
//!   `set_global_default(..).expect(..)`. Any sibling test that boots a
//!   gateway first wins the install (`serve()` -> `install_telemetry`), and
//!   the `expect` would panic.
//! * `tests/telemetry_filter.rs` asserts `LevelFilter::current() == INFO`,
//!   which only holds when `serve()`'s `init_telemetry` is the *first*
//!   subscriber installed in the process.
//!
//! They are also mutually exclusive with each other, so no amount of
//! ordering merges them. Do not move them in here.

mod admin_mcp_tools;
mod admin_publish;
mod agent_skill_claim;
mod atomic_approve;
mod auth_quota;
mod autonomy;
mod autonomy_gate;
mod autonomy_hardening;
mod backend_read_limits;
mod binary_boots;
mod blob_route;
mod body_limits;
mod boot_progress_open;
mod boot_sql_policy;
mod branches;
mod bridge_token;
mod changesets;
mod chat_acl;
mod chat_cursor;
mod chat_idempotency;
mod chat_ws;
mod config_keys;
mod corpus_traversal;
mod crm_demo_backends;
mod delete_page;
mod demo_analysis_orders;
mod demo_rows;
mod dispatch_aliases;
mod document_ingestion;
mod draft_lease_fence;
mod draft_lineage;
mod draft_sessions;
mod drafts;
mod duckvfs_retry_config;
mod duckvfs_sharepoint_config;
mod egress_dsn;
mod egress_policy;
mod empty_event_id;
mod error_data;
mod event_acl;
mod event_claims;
mod event_pagination;
mod events;
mod events_copy_cmd;
mod events_kind;
mod events_newest_first;
mod events_runner_status;
mod external_agent_token;
mod field_max_items;
mod file_connector_confinement;
mod fts_refresh;
mod fusion_acl;
mod gate_at_commit;
mod get_run_tool_calls;
mod group_members_acl;
mod health;
mod hlc_single_authority;
mod hosted_embed_presets;
mod index_backend;
mod ingest_artifact_vfs;
mod ingest_audio;
mod ingest_autonomy;
mod ingest_blob_quota;
mod ingest_gate_parity;
mod ingest_owner_scope;
mod ingest_source_files;
mod ingest_upload_lake_durability;
mod ingest_webhook;
mod instance_acl;
mod instance_freeze;
mod instance_immutable_removal;
mod instance_protected;
mod instance_scoped_acl;
mod instances_pagination;
mod lake_upgrade_cmd;
mod layer_read_only;
mod lineage_replies;
mod list_lineage;
mod list_skills_acl;
mod local_mode;
mod local_resilience;
mod local_watch;
mod mcp;
mod mcp_admin_tools;
mod mcp_agent_ux;
mod mcp_apps;
mod mcp_ax_round2;
mod mcp_lifecycle;
mod mcp_session_tools;
mod mcp_tool_profile;
mod mcp_triage_notifications;
mod mcp_upstream;
mod meta_skill;
mod metrics_real;
mod migrate_kind_cli;
mod migrate_kind_job_script;
mod migrate_kind_sigkill;
mod migrate_kind_tool;
mod mint_agent_token;
mod mint_user_token;
mod mirror_originals;
mod mirror_peer_guard;
mod mirror_sigkill;
mod mirror_store_proposals;
mod mirror_sync;
mod mirror_write;
mod multi_issuer_groups;
mod mysql_refused;
mod okta_service_app;
mod openai_embeddings;
mod openapi_surface;
mod ops_visibility;
mod pack_export;
mod pack_import;
mod pack_rebase;
mod pack_rebase_resumable;
mod pack_unsubscribe;
mod page_kind_wire;
mod page_write_events;
mod peer_sync_e2e;
mod perf_n1_e2e;
mod personal_kb_pack;
mod project_memory_pack;
mod project_memory_subprojects;
mod promotion_gate;
mod promotion_merge;
mod provenance_analytics;
mod provenance_ancestry;
mod provenance_path;
mod quack_enforcement;
mod quack_schema_isolation;
mod query_acl;
mod query_instance_tools;
mod reader_legacy_lake;
mod reader_role;
mod reader_role_chat;
mod reader_role_crdt;
mod reader_role_events;
mod rebuild_boot_tolerance;
mod relation_in_use;
mod relation_in_use_archive;
mod remote_backend_tools;
mod remote_mcp_rows;
mod remote_rest_rows;
mod remote_support;
mod remote_write_back;
mod report_progress;
mod required_when_wire;
mod reserved_ids_and_purge_gate;
mod review_events;
mod rows_instances;
mod rows_paging_keys;
mod run_capture_lineage;
mod run_control_events;
mod run_tool_calls;
mod run_transcript_retention;
mod same_person;
mod schema_ergonomics;
mod search_hidden;
mod search_hygiene;
mod self_packaging;
mod serve_demo;
mod service_role_gate;
mod session_acl_and_gates;
mod session_commit_writes_through;
mod session_hydrates_page;
mod shadow_merge;
mod shutdown_drain;
mod skill_authority_gate;
mod skill_contract;
mod skill_doc_parity;
mod skill_fields;
mod skill_page_write_acl;
mod skill_params;
mod skill_precedence;
mod skill_render_and_blocks;
mod skill_vocabulary;
mod snapshot_refresh;
mod sql_creds;
mod sql_rows_db;
mod sql_rows_postgres;
mod sql_validate;
mod sql_view_binding_isolation;
mod sql_view_tools;
mod sql_write_back;
mod stale_lake_boot;
mod store_check_cmd;
mod store_errors;
mod supplier_lead_times;
mod surface_consolidation;
mod sync_health;
mod synchronous_lake_durability;
mod system_skills;
mod thread_closed_events;
mod tool_call_detail;
mod tool_execution_labels;
mod tool_label_map;
mod tool_registry_conformance;
mod tools_list_scope;
mod update_page_automerge;
mod update_page_concurrency;
mod update_page_strict_cas;
mod usage_report;
mod validate_tool;
mod viz_security;
mod webhook;
mod whoami;
mod write_acl;
mod write_attribution;
mod write_load_soak;
mod write_origin_metrics;
mod writer_boot_adopts_lake;
mod writer_lease;
mod ws;
mod ws_attach_acl;
mod ws_broadcast;
mod ws_event_assigned;
mod ws_event_filters;
mod ws_event_subscribe;
mod ws_push_coverage;
mod ws_search_subscribe;
mod ws_session;

mod skill_improvement;

mod private_improvement_events;
mod w3a_mcp_contracts;
