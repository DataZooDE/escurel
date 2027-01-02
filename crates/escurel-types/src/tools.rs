//! The gateway's tool vocabulary: every tool name `tools/list` can offer.
//!
//! Lives here, not in the server, because readers that are not the server
//! need it: `validate` grades an agent page's `scopes.tools` against it (a
//! typo such as `serach` would otherwise mint an agent refused everything,
//! with no authoring error). The server's registry (`tool_defs`) is the
//! source of truth; a parity test in the server pins this list to it, so a
//! tool added there and not here fails the build's tests.

/// Every tool the gateway declares, in registry order.
pub const TOOL_NAMES: [&str; 112] = [
    "whoami",
    "list_skills",
    "list_instances",
    "get_operation",
    "resolve",
    "expand",
    "export_page",
    "fetch_blob",
    "put_run_transcript",
    "ingest_upload",
    "neighbours",
    "provenance_ancestry",
    "provenance_report",
    "search",
    "query_instance",
    "validate",
    "create_draft",
    "list_changesets",
    "promote_changeset",
    "discard_changeset",
    "create_branch",
    "list_branches",
    "merge_branch",
    "abandon_branch",
    "diff_draft",
    "get_draft",
    "list_drafts",
    "promote_draft",
    "discard_draft",
    "file_store_proposal",
    "update_page",
    "delete_page",
    "purge_page",
    "move_page",
    "append_message",
    "list_messages",
    "capture_event",
    "start_operation",
    "list_lineage",
    "get_run_tool_calls",
    "mint_agent_token",
    "mint_run_token",
    "mint_user_token",
    "issue_agent_token",
    "revoke_agent_tokens",
    "report_progress",
    "report_runner_status",
    "claim_event",
    "renew_claim",
    "list_runtimes",
    "list_inbox",
    "list_events",
    "list_snapshots",
    "list_op_authors",
    "assign_event",
    "dismiss_event",
    "open_session",
    "apply_op",
    "close_session",
    "admin_quota",
    "admin_audit",
    "admin_webhook_deliveries",
    "admin_index_query",
    "admin_delete_chat_history",
    "admin_purge_events",
    "usage_report",
    "admin_list_lanes",
    "admin_lane_keys",
    "admin_lane_blob",
    "add_group_member",
    "remove_group_member",
    "list_group_members",
    "register_credential",
    "list_credentials",
    "delete_credential",
    "validate_bindings",
    "create_sql_instance",
    "register_endpoint",
    "list_endpoints",
    "delete_endpoint",
    "validate_endpoints",
    "describe_endpoint",
    "create_remote_instance",
    "write_instance",
    "tenant_create",
    "tenant_list",
    "tenant_get",
    "tenant_update",
    "tenant_delete",
    "store_adopt",
    "store_detach",
    "store_original_ack",
    "store_restore_page",
    "store_resume",
    "store_seed",
    "store_status",
    "store_sync",
    "store_take_over",
    "tenant_export",
    "export_pack",
    "import_pack",
    "list_packs",
    "unsubscribe_pack",
    "rebase_pack",
    "submit_promotion",
    "tenant_import",
    "rebuild",
    "compact_lanes",
    "migrate_kind",
    "publish_snapshot",
    "attach_external",
    "embedding_reload",
];

/// Canonical single-source-of-truth list of strictly read-only MCP tools
/// (mutating zero persistent or in-memory server/remote state).
///
/// Consumed by BOTH `escurel-server` (`schema::annotations_of` `readOnlyHint`)
/// and `escurel-link-adapter` (`policy::default_read_only_tools`), so the MCP
/// annotations and the remote relay read-only ACL gate can never drift apart.
pub const READ_ONLY_TOOLS: [&str; 47] = [
    "whoami",
    "list_skills",
    "list_instances",
    "get_operation",
    "resolve",
    "expand",
    "export_page",
    "fetch_blob",
    "neighbours",
    "provenance_ancestry",
    "provenance_report",
    "search",
    "query_instance",
    "validate",
    "list_changesets",
    "list_branches",
    "diff_draft",
    "get_draft",
    "list_drafts",
    "list_messages",
    "list_lineage",
    "get_run_tool_calls",
    "list_runtimes",
    "list_inbox",
    "list_events",
    "list_snapshots",
    "list_op_authors",
    "admin_quota",
    "admin_audit",
    "admin_webhook_deliveries",
    "admin_index_query",
    "usage_report",
    "admin_list_lanes",
    "admin_lane_keys",
    "admin_lane_blob",
    "list_group_members",
    "list_credentials",
    "validate_bindings",
    "list_endpoints",
    "validate_endpoints",
    "describe_endpoint",
    "tenant_list",
    "tenant_get",
    "store_status",
    "tenant_export",
    "export_pack",
    "list_packs",
];

/// Whether `name` is a tool the gateway declares.
#[must_use]
pub fn is_known_tool(name: &str) -> bool {
    TOOL_NAMES.contains(&name)
}

/// Whether `name` is a strictly read-only MCP tool.
#[must_use]
pub fn is_read_only_tool(name: &str) -> bool {
    READ_ONLY_TOOLS.contains(&name)
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    #[test]
    fn read_only_tools_are_unique_known_and_exclude_mutating_tools() {
        let all: BTreeSet<&str> = TOOL_NAMES.iter().copied().collect();
        assert_eq!(all.len(), TOOL_NAMES.len(), "duplicate in TOOL_NAMES");

        let mut seen = BTreeSet::new();
        for &name in &READ_ONLY_TOOLS {
            assert!(
                seen.insert(name),
                "duplicate entry `{name}` in READ_ONLY_TOOLS"
            );
            assert!(
                all.contains(name),
                "READ_ONLY_TOOLS entry `{name}` is not a real tool in TOOL_NAMES"
            );
        }

        // Phantom names must never appear.
        assert!(!is_known_tool("get_event") && !is_known_tool("get_page"));
        assert!(!is_read_only_tool("get_event") && !is_read_only_tool("get_page"));

        // Key read-only tools previously missed.
        for ro in ["whoami", "export_page", "tenant_list", "tenant_get"] {
            assert!(is_read_only_tool(ro), "`{ro}` must be read-only");
        }

        // Non-read-only tools (including Touches::READ token-minters / remote writers / reloaders).
        for non_ro in [
            "update_page",
            "delete_page",
            "write_instance",
            "ingest_upload",
            "capture_event",
            "mint_agent_token",
            "mint_run_token",
            "mint_user_token",
            "issue_agent_token",
            "embedding_reload",
            "claim_event",
            "renew_claim",
        ] {
            assert!(
                !is_read_only_tool(non_ro),
                "`{non_ro}` must not be read-only"
            );
        }
    }
}
