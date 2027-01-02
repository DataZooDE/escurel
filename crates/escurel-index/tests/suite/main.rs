//! The crate's single integration-test binary.
//!
//! Cargo compiles every `tests/*.rs` file into its own executable, each
//! statically linking the whole dependency graph (DuckDB included). Files
//! that sit *inside* `tests/suite/` are not targets in their own right, so
//! declaring them as modules here collapses them into one binary.
//!
//! Adding a test file: put it in `tests/suite/` and add its `mod` line
//! below. A file that is not listed here is silently not compiled — nothing
//! warns you about it.

mod acl;
mod acl_batch_perf;
mod append_lake_compaction;
mod append_lake_probe;
mod as_of;
mod chat_messages;
mod citation_lookup;
mod contextual_retrieval;
mod crash_recovery;
mod credentials;
mod delete_page;
mod document_rebuild;
mod duckir;
mod ducklake_adopt;
mod ducklake_adopt_live;
mod ducklake_append_lake_live;
mod ducklake_chat_live;
mod ducklake_crdt_live;
mod ducklake_events_live;
mod ducklake_publish;
mod ducklake_publish_live;
mod ducklake_spikes_live;
mod duckpgq_spike;
mod embed_lock;
mod embedding_space;
mod endpoints;
mod events;
mod events_copy_live;
mod events_lake_churn_live;
mod events_pg_cost_live;
mod field_rules;
mod first_build_recovery;
mod frontmatter_links;
mod fts_freshness;
mod fts_only_zero_embedder;
mod gdrive_lake_settings;
mod historical_expand;
mod index_roundtrip;
mod kreuzberg_extract;
mod lake_publish_guards;
mod lake_upgrade;
mod legacy_kind_refusal;
mod live_inspect;
mod merge_from_attached;
mod migrate;
mod migrate_kind;
mod migrate_kind_crash;
mod migrate_kind_rename;
mod neighbours;
mod no_payload_in_catalog_live;
mod quack_load_probe;
mod query_instance;
mod read_tools;
mod rebuild_guard;
mod rebuild_no_lane_writes;
mod relation_guard;
mod rerank;
mod resolve_expand;
mod run_transcripts;
mod scenarios;
mod search;
mod seed;
mod seed_events;
mod skill_place;
mod sql_bindings;
mod sql_view_backend;
mod sql_view_postgres;
mod system_skill_seeding;
mod two_pass;
mod utc_timestamps;
mod validate;
mod viz_export_e2e;
mod write_acl;
mod write_attribution;
mod write_document_blocks;
mod write_order;
mod writer_lease_live;
