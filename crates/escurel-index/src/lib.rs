//! DuckDB-backed index for Escurel.
//!
//! Today this crate ships only [`Migrator`], which applies the v1
//! schema (the six tables in `docs/spec/storage.md §DuckDB schema`)
//! to a fresh DuckDB file. Indexer (`update_page`), audit, and
//! rebuild arrive in a later PR.
//!
//! ## Extension policy
//!
//! The schema uses the `vss` HNSW index on `blocks.dense_vec` and a
//! BM25 FTS index on `blocks.body`. Both extensions are "known" to
//! DuckDB, so [`Migrator::up`] turns on
//! `autoinstall_known_extensions` and `autoload_known_extensions`;
//! DuckDB downloads + loads them transparently the first time the
//! DDL references them.
//!
//! Substrate deployments bake the extension binaries into the
//! golden image (`docs/deploy/substrate.md §6`); the auto-install
//! egress is dev-only.

pub mod acl;
pub mod backend;
pub mod branches;
pub mod chat;
pub mod citation;
pub mod crdt_history;
pub mod credential_resolver;
pub mod creds;
pub mod cursor;
pub mod dataset_publisher;
pub mod drafts;
pub mod dsn;
pub mod embedding_space;
pub mod endpoints;
pub mod events;
mod field_rules;
pub mod filter;
pub mod freeze;
pub mod graph;
pub mod groups;
pub mod indexer;
mod lease;
mod materialise;
pub mod meta_skill;
pub mod migrate_kind;
pub mod pack;
mod pending;
pub mod quack_policy;
pub mod quack_session;
pub mod query;
mod query_gate;
pub mod read;
mod relation_guard;
pub mod result_ref;
pub mod retrieval;
mod run_transcripts;
pub mod schema;
pub mod search;
pub mod search_visibility;
pub mod skill_pages;
pub mod snapshot;
pub mod system_skills;
mod tool_calls;
mod traversal;
pub mod usage;
pub mod validate;
pub mod viz;
pub mod viz_export;

pub use acl::{
    AclCaller, AclContext, CAPTURED_BY_FIELD, CAPTURED_VIA_FIELD, captured_by, is_page_chat,
    page_chat_page_id, write_groups,
};
pub use backend::{
    BackendBinding, BackendKind, BindingStatus, Capabilities, Materialized, ROWS_QUERY_TIMEOUT,
    RemoteBinding, RemoteKind, RemoteOp, SQL_CONNECT_TIMEOUT, SQL_VIEW_CAPTURE_TIMEOUT, SearchMode,
    SqlConnector, SqlViewBackend, SqlViewBinding, SqlViewError,
};
pub use branches::{BranchInfo, BranchPage, BranchPageBase};
pub use chat::{AppendChatMessage, ChatMessage, ChatPage, ListChatMessages};
pub use citation::IndexerCitationLookup;
pub use credential_resolver::{CredentialResolver, SharedResolver};
pub use creds::{CredentialInfo, CredentialRecord};
pub use events::{
    EVENT_PURGE_LABEL, EVENTS_MAX_LIMIT, EventInfo, EventKind, EventListFilter, EventPage, EventTs,
    ExpiredGatewayRun, NewEvent, PROTECTED_EVENT_LABELS, PurgeEventsReport, PurgeSpec,
    RUNNER_STATUS_ID_PREFIX, RUNNER_STATUS_LABEL, RunnerStatusUpsert, now_rfc3339_micros,
    parse_rfc3339_utc,
};
pub use graph::{
    AbandonedNode, DriftRow, GraphBackend, GraphDir, MAX_HOPS_CEILING, ProvenanceHop,
    ProvenancePath,
};
pub use groups::GroupMember;
pub use indexer::{
    AuditDrift, DEFAULT_QUERY_TIMEOUT_MS, IndexChunk, Indexer, IndexerError, PreparedPage,
    RebuildProgress, derive_attach_alias, is_safe_attach_source, is_valid_attach_alias,
};
pub use lease::LEASE_FENCE;
pub use meta_skill::{META_SKILL_ID, META_SKILL_MD, META_SKILL_PAGE_ID};
pub use query::{
    ColumnSchema, INSPECTABLE_TABLES, MAX_RESULT_ROWS, QueryError, QueryInstanceResult,
    StoredQueryResult,
};
pub use read::{
    AclPolicy, Autonomy, BlockInfo, CascadePolicy, Direction, Edge, ExpandedPage, FieldKind,
    InstanceInfo, OrderDir, PageRef, ParamKind, ResolvedWikilink, SkillBlock, SkillField,
    SkillInfo, SkillParam, Visibility, parse_blocks, parse_fields,
};
pub use relation_guard::{RELATION_IN_USE, RELATION_REFERRER_LIMIT, Referrer, RelationReferrers};
pub use retrieval::RetrievalConfig;
pub use run_transcripts::StoredTranscript;
pub use schema::Migrator;
pub use search::{Granularity, RetrievalMode, SearchHit, SearchResult};
pub use search_visibility::{ExactScope, SearchSetting};
pub use skill_pages::OverriddenSkillPage;
pub use skill_pages::SkillWritePolicy;
pub use skill_pages::scenario_of;
pub use snapshot::{
    IndexStore, IndexerHandle, LakeConfig, ObjectStoreSecret, OpenedIndex, PublishReport,
    SingleFileStore, SnapshotError,
};
pub use tool_calls::{
    NewToolCall, TOOL_CALLS_MAX_LIMIT, ToolCallPage, ToolCallRow, ToolCallSummary,
};
pub use traversal::{
    CORPUS_TARGET, Dir, Filter, MAX_DEPTH_CEILING, START_ALIAS, Start, Step, Traversal,
    TraversalError, parse_traversal,
};
pub use usage::{RunBill, UsageDim, UsageFold};
pub use validate::{Issue, Severity, family_for_code};
