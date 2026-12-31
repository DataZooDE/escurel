//! The complete tool → execution-label map, pinned.
//!
//! `tool_execution_labels.rs` asserts that every tool carries a *valid* label
//! and spot-checks a handful. That is enough to catch a missing label and not
//! enough to catch a changed one: 68 tools are advertised and it names 8.
//!
//! This file pins all of them. Its first job was to make R2 of
//! `docs/notes/complexity-reduction-plan.md` — folding `DETERMINISTIC_TOOLS`
//! into the tool definitions so a tool cannot exist without a label — provably
//! behaviour-preserving rather than merely believed to be. It keeps earning
//! its place afterwards: the label is a contract a per-phase tool surface
//! filters on ("the LLM never does critical arithmetic"), so a tool silently
//! changing sides is a security-relevant regression that no other test sees.
//!
//! **This list is a golden expectation, not a source of truth.** The labels
//! live at the tool definitions in `mcp/schema.rs`; this file only remembers
//! what they were. Updating it when the surface changes is expected — but it
//! should be a deliberate line in a diff, reviewed as a decision, which is the
//! whole point. If you find yourself editing this file to make a build pass
//! without knowing which tool moved, stop: that is the regression it exists
//! to show you. (codex review flagged the risk that a second complete list
//! reads as re-introducing the duplication R2 removed — it does not, because
//! nothing consumes it.)
//!
//! Real gateway, real `/mcp` `tools/list`. No mocks.

use std::collections::BTreeSet;

use escurel_test_support::{AuthMode, EscurelProcess, Opts};
use serde_json::{Value, json};

/// `name:execution` for every advertised tool, sorted.
const EXPECTED: &[&str] = &[
    "add_group_member:orchestration",
    "admin_audit:deterministic",
    "admin_delete_chat_history:orchestration",
    "admin_index_query:deterministic",
    "admin_lane_blob:deterministic",
    "admin_lane_keys:deterministic",
    "admin_list_lanes:deterministic",
    "admin_purge_events:orchestration",
    "admin_quota:orchestration",
    "admin_webhook_deliveries:orchestration",
    "append_message:orchestration",
    "apply_op:orchestration",
    "assign_event:orchestration",
    "attach_external:orchestration",
    "capture_event:orchestration",
    "describe_endpoint:orchestration",
    "report_progress:orchestration",
    "put_run_transcript:orchestration",
    "report_runner_status:orchestration",
    "claim_event:orchestration",
    "renew_claim:orchestration",
    "list_runtimes:deterministic",
    "mint_agent_token:orchestration",
    "mint_run_token:orchestration",
    "mint_user_token:orchestration",
    "issue_agent_token:orchestration",
    "revoke_agent_tokens:orchestration",
    "get_run_tool_calls:deterministic",
    "list_lineage:deterministic",
    "close_session:orchestration",
    "compact_lanes:orchestration",
    "migrate_kind:orchestration",
    "abandon_branch:orchestration",
    "create_branch:deterministic",
    "create_draft:orchestration",
    "list_branches:deterministic",
    "merge_branch:orchestration",
    "diff_draft:deterministic",
    "get_draft:deterministic",
    "discard_changeset:orchestration",
    "list_changesets:deterministic",
    "promote_changeset:orchestration",
    "create_remote_instance:orchestration",
    "create_sql_instance:orchestration",
    "delete_credential:orchestration",
    "delete_endpoint:orchestration",
    "discard_draft:orchestration",
    "dismiss_event:orchestration",
    "file_store_proposal:orchestration",
    "delete_page:orchestration",
    "embedding_reload:orchestration",
    "expand:deterministic",
    "export_pack:deterministic",
    "export_page:deterministic",
    "fetch_blob:deterministic",
    "ingest_upload:orchestration",
    "get_operation:deterministic",
    "import_pack:orchestration",
    "list_credentials:deterministic",
    "list_drafts:deterministic",
    "list_endpoints:deterministic",
    "list_events:deterministic",
    "list_group_members:deterministic",
    "list_inbox:deterministic",
    "list_instances:deterministic",
    "list_messages:deterministic",
    "list_op_authors:deterministic",
    "list_packs:deterministic",
    "list_skills:deterministic",
    "list_snapshots:deterministic",
    "move_page:orchestration",
    "neighbours:deterministic",
    "open_session:orchestration",
    "provenance_ancestry:orchestration",
    "provenance_report:orchestration",
    "publish_snapshot:orchestration",
    "promote_draft:orchestration",
    "purge_page:orchestration",
    "query_instance:deterministic",
    "rebase_pack:orchestration",
    "rebuild:orchestration",
    "register_credential:orchestration",
    "register_endpoint:orchestration",
    "remove_group_member:orchestration",
    "resolve:deterministic",
    "search:deterministic",
    "start_operation:orchestration",
    "submit_promotion:orchestration",
    "tenant_create:orchestration",
    "tenant_delete:orchestration",
    "store_adopt:deterministic",
    "store_detach:deterministic",
    "store_original_ack:deterministic",
    "store_restore_page:deterministic",
    "store_resume:deterministic",
    "store_seed:deterministic",
    "store_status:deterministic",
    "store_sync:deterministic",
    "store_take_over:deterministic",
    "tenant_export:deterministic",
    "tenant_get:deterministic",
    "tenant_import:orchestration",
    "tenant_list:deterministic",
    "tenant_update:orchestration",
    "unsubscribe_pack:orchestration",
    "update_page:orchestration",
    "usage_report:deterministic",
    "validate:deterministic",
    "validate_bindings:orchestration",
    "validate_endpoints:orchestration",
    "whoami:deterministic",
    "write_instance:orchestration",
];

#[tokio::test]
async fn the_complete_tool_label_map_is_unchanged() {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::Disabled,
        ..Default::default()
    })
    .await;
    let body: Value = reqwest::Client::new()
        .post(p.mcp_url())
        .json(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
        .send()
        .await
        .expect("post")
        .json()
        .await
        .expect("json");

    let actual: BTreeSet<String> = body["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .map(|t| {
            format!(
                "{}:{}",
                t["name"].as_str().unwrap_or("?"),
                t["_meta"]["escurel"]["execution"].as_str().unwrap_or("?")
            )
        })
        .collect();
    let expected: BTreeSet<String> = EXPECTED.iter().map(|s| (*s).to_owned()).collect();

    let added: Vec<&String> = actual.difference(&expected).collect();
    let removed: Vec<&String> = expected.difference(&actual).collect();

    assert!(
        added.is_empty() && removed.is_empty(),
        "the tool/label map moved.\n  unexpected: {added:?}\n  missing:    {removed:?}\n\
         If this is intended, update EXPECTED in the same commit — and check \
         that nothing crossed the deterministic/orchestration line by accident."
    );
    p.shutdown().await;
}

/// `escurel_types::tools::TOOL_NAMES` (what `validate` grades `scopes.tools` against) is exactly the
/// registry `tools/list` serves (crew review PR-1, F13). A tool added to `tool_defs` and not to the
/// catalogue fails here, not as an agent page that cannot name it.
#[tokio::test]
async fn the_shared_tool_catalogue_is_the_registry() {
    let p = EscurelProcess::spawn(Opts {
        auth: AuthMode::Disabled,
        ..Default::default()
    })
    .await;
    let body: Value = reqwest::Client::new()
        .post(p.mcp_url())
        .json(&json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))
        .send()
        .await
        .expect("post")
        .json()
        .await
        .expect("json");
    let served: BTreeSet<String> = body["result"]["tools"]
        .as_array()
        .expect("tools array")
        .iter()
        .filter_map(|t| t["name"].as_str().map(str::to_owned))
        .collect();
    let catalogue: BTreeSet<String> = escurel_types::tools::TOOL_NAMES
        .iter()
        .map(|s| (*s).to_owned())
        .collect();
    assert_eq!(
        served, catalogue,
        "update escurel-types/src/tools.rs with the registry"
    );
    p.shutdown().await;
}
