//! MCP tool-profile filtering and compact `personal` discovery projection.
//!
//! Extracted from `mcp/schema.rs` for SOLID cohesion: `schema.rs` defines the
//! canonical tool catalogue and argument/limit validation, while `profile.rs`
//! owns profile gating (`Personal < Knowledge < Agent < Full`) and compact
//! parameter-preserving discovery payloads.

use serde_json::{Value, json};

pub use escurel_types::ToolProfile;

use super::schema;

/// The 19 core tools exposed under [`ToolProfile::Personal`]:
/// KB CRUD/search/graph/export + inbox triage + draft review.
pub(crate) const PERSONAL_PROFILE_TOOLS: &[&str] = &[
    "list_skills",
    "list_instances",
    "search",
    "resolve",
    "expand",
    "export_page",
    "neighbours",
    "update_page",
    "delete_page",
    "ingest_upload",
    "provenance_ancestry",
    "capture_event",
    "list_inbox",
    "assign_event",
    "dismiss_event",
    "list_drafts",
    "diff_draft",
    "promote_draft",
    "discard_draft",
];

/// Additional 4 tools exposed under [`ToolProfile::Knowledge`] (23 total):
/// blobs, validation, event history, and stored queries.
pub(crate) const KNOWLEDGE_EXTRA_TOOLS: &[&str] =
    &["fetch_blob", "validate", "list_events", "query_instance"];

/// Cloud, multi-tenant, OIDC-bridge, owned remote-store-mirror, and
/// operator-only admin tools hidden and refused when `ServerMode::Local`
/// (`ESCUREL_MODE=local`, Solo Local Mode) is active.
///
/// Solo Local Mode keeps all 19 [`PERSONAL_PROFILE_TOOLS`], all 4
/// [`KNOWLEDGE_EXTRA_TOOLS`], drafts/changesets/branches, Solo runner and
/// workbench tools (`mint_run_token`, `claim_event`, `renew_claim`,
/// `report_runner_status`, `report_progress`, `put_run_transcript`,
/// `list_runtimes`, `list_inbox`, `assign_event`, `list_lineage`,
/// `get_run_tool_calls`, `whoami`), local packs, chat, sessions,
/// provenance, and local maintenance (`rebuild`, `compact_lanes`,
/// `migrate_kind`, `embedding_reload`, `purge_page`, `usage_report`,
/// external SQL/remote-backend bindings, and `attach_external`).
pub(crate) const LOCAL_MODE_EXCLUDED_TOOLS: &[&str] = &[
    // Multi-tenant control plane (workspaces live in config.toml in Local mode).
    "tenant_create",
    "tenant_list",
    "tenant_get",
    "tenant_update",
    "tenant_delete",
    "tenant_export",
    "tenant_import",
    // Cloud OIDC / chat-bridge / external agent token minting.
    // (`mint_run_token` is intentionally KEPT for Solo `escurel-runner`.)
    "mint_agent_token",
    "mint_user_token",
    "issue_agent_token",
    "revoke_agent_tokens",
    // Cloud RBAC group membership directory (no OIDC groups in Local mode).
    "add_group_member",
    "remove_group_member",
    "list_group_members",
    // Cloud quota, outbound webhook delivery, DuckLake snapshot publishing,
    // and operator-only storage/index inspection/purge tools.
    "admin_quota",
    "admin_audit",
    "admin_webhook_deliveries",
    "admin_index_query",
    "admin_delete_chat_history",
    "admin_purge_events",
    "admin_list_lanes",
    "admin_lane_keys",
    "admin_lane_blob",
    "publish_snapshot",
    // Owned remote store mirror (`state.mirror` is never configured in Local mode;
    // peer sync uses ownerless `peer_mirror` in the background instead).
    "store_status",
    "store_sync",
    "store_seed",
    "store_resume",
    "store_restore_page",
    "store_adopt",
    "store_take_over",
    "store_original_ack",
    "store_detach",
    "file_store_proposal",
];

/// Whether `name` (canonical tool name) is excluded in `ServerMode::Local`.
pub(crate) fn is_excluded_in_local_mode(name: &str) -> bool {
    LOCAL_MODE_EXCLUDED_TOOLS.contains(&name)
}

/// Whether `name` is permitted by `profile` (independent of caller role/ACL).
pub(crate) fn profile_allows_tool(profile: ToolProfile, name: &str, scope: &str) -> bool {
    match profile {
        ToolProfile::Full => true,
        ToolProfile::Agent => scope == "agent",
        ToolProfile::Knowledge => {
            PERSONAL_PROFILE_TOOLS.contains(&name) || KNOWLEDGE_EXTRA_TOOLS.contains(&name)
        }
        ToolProfile::Personal => PERSONAL_PROFILE_TOOLS.contains(&name),
    }
}

/// Whether `name` is permitted by `profile`, looking up the tool's declared scope.
pub(crate) fn profile_allows_tool_by_name(profile: ToolProfile, name: &str) -> bool {
    if profile == ToolProfile::Full {
        return true;
    }
    let scope = if schema::admin_scope_tools().contains(name) {
        "admin"
    } else {
        "agent"
    };
    profile_allows_tool(profile, name, scope)
}

fn personal_description(name: &str) -> Option<&'static str> {
    Some(match name {
        "list_skills" => "List knowledge-base types (skills) and their fields.",
        "list_instances" => {
            "List pages of a skill, with optional cursor pagination or frontmatter equality filter."
        }
        "search" => "Hybrid vector + full-text search across all indexed pages and documents.",
        "resolve" => "Resolve a [[skill::id]] wikilink to its target page.",
        "expand" => "Read a page's frontmatter, body, blocks, and outbound wikilinks.",
        "export_page" => {
            "Export a readable page as standalone HTML (safe SVGs) or Markdown + SVG assets."
        }
        "neighbours" => "Traverse inbound or outbound wikilinks around a page.",
        "update_page" => {
            "Create or overwrite a markdown page (frontmatter: kind: instance, id, skill; autonomy: review|confirm returns held_for_review)."
        }
        "delete_page" => "Archive (soft-delete) a markdown page.",
        "ingest_upload" => {
            "Ingest text content, base64 bytes, or a local file URI into a document page (or park in inbox)."
        }
        "provenance_ancestry" => {
            "Trace multi-hop provenance links up/down from a page or check reachability to `to_page`."
        }
        "capture_event" => {
            "Append an event to the inbox queue (label_skill routes it; idempotent on event_id)."
        }
        "list_inbox" => {
            "List unprocessed inbox events with optional since/label/source/FIFO filters, drafts, and summary."
        }
        "assign_event" => "Assign an inbox event to an instance page and mark it processed (CAS).",
        "dismiss_event" => "Dismiss a single non-system inbox event without assigning it.",
        "list_drafts" => {
            "List pending drafts awaiting review, newest first, with optional since filter."
        }
        "diff_draft" => "Show frontmatter and block changes a draft would apply, plus base_moved.",
        "promote_draft" => {
            "Approve and land a draft via update_page (supports approve-with-edit content)."
        }
        "discard_draft" => "Refuse a draft without modifying the target page (optional reason).",
        _ => return None,
    })
}

/// Concise call-critical parameter descriptions preserved under [`ToolProfile::Personal`]
/// so LLMs retain path formats, CAS semantics, cursor contracts, and idempotency keys
/// while keeping the 19-tool discovery payload strictly under 16 KB.
fn personal_param_description(tool: &str, param: &str) -> Option<&'static str> {
    Some(match (tool, param) {
        ("list_instances", "skill_id") => "Skill id from list_skills.",
        ("list_instances", "cursor") => "Resume cursor from previous next_cursor; null means done.",
        ("list_instances", "order_by") => "Sort order: at asc or at desc.",
        ("list_instances", "limit") => "Max instances per page (1-10000).",
        ("list_instances", "frontmatter_key") => "Frontmatter field name to filter on.",
        ("list_instances", "frontmatter_value") => "Required value for frontmatter_key.",
        ("list_instances", "as_of") => "RFC 3339 time-travel cut.",
        ("list_instances", "scenario") => "What-if overlay name.",
        ("search", "q") => "Single query string (provide q OR queries).",
        ("search", "queries") => "2-8 query variants fused by RRF (provide queries OR q).",
        ("resolve", "wikilink") => "Target wikilink like [[skill::id]].",
        ("expand", "as_of") => "RFC 3339 time-travel cut; null if born after it.",
        ("expand", "scenario") => "What-if overlay; absent = base timeline.",
        ("expand", "full") => "Return all chunks of a document instance.",
        ("expand", "raw") => "Also return stored markdown verbatim as content.",
        ("expand", "render_viz") => "Render viz blocks to SVG data URIs under rendered_viz.",
        ("expand", "viz_summary") => "Evaluate viz blocks to compact summaries without SVG.",
        ("expand", "viz_theme") => "Viz theme: light or dark.",
        ("expand", "viz_width") => "Viz width in px (240-1600).",
        ("export_page", "format") => "Output format: html or markdown.",
        ("export_page", "assets_dir") => "SVG asset folder for markdown (default: assets).",
        ("export_page", "viz_theme") => "Viz theme: light or dark.",
        ("export_page", "viz_width") => "Viz width in px (240-1600).",
        ("neighbours", "direction") => "Link direction: in, out, or both.",
        ("update_page", "content") => {
            "Full markdown page with --- frontmatter (kind: instance, id, skill)."
        }
        ("update_page", "base_sha256") => "CAS sha256 from expand; \"\" to create.",
        ("update_page", "branch") => "Open branch name to write on instead of base timeline.",
        ("ingest_upload", "content") => {
            "Inline UTF-8/Markdown text (one of content, bytes_b64, or source_uri)."
        }
        ("ingest_upload", "bytes_b64") => "Base64-encoded file bytes.",
        ("ingest_upload", "source_uri") => {
            "URI (file://, https://, s3://, gs://, gdrive://, sharepoint://, etc.); bare local paths use file_path in the local stdio bridge."
        }
        ("ingest_upload", "filename") => "Original filename for extension/title hint.",
        ("ingest_upload", "content_type") => "MIME type (e.g. application/pdf, text/markdown).",
        ("ingest_upload", "park_in_inbox") => {
            "Park as inbox event instead of immediate page write."
        }
        ("ingest_upload", "event_id") => "Stable idempotency key for retries.",
        ("capture_event", "event_id") => "Non-empty idempotency key; omit for ULID.",
        ("capture_event", "label_skill") => "Skill id to route this event.",
        ("capture_event", "at") => "RFC 3339 event timestamp.",
        ("capture_event", "source") => "Origin source (e.g. gmail, desktop).",
        ("capture_event", "mime") => "Payload MIME type (e.g. text/plain).",
        ("capture_event", "instance_page_id") => "Candidate instance page path hint.",
        ("capture_event", "title") => "Short event title.",
        ("capture_event", "body") => "Event body text or payload.",
        ("list_inbox", "cursor") => "Resume cursor from previous next_cursor.",
        ("list_inbox", "since") => "RFC 3339 lower bound (pass previous checked_at).",
        ("list_inbox", "label_skill") => "Filter by exact label_skill.",
        ("list_inbox", "source") => "Filter by exact source.",
        ("list_inbox", "oldest_first") => "Drain FIFO (ascending order).",
        ("list_inbox", "include_drafts") => "Include open drafts (first page only) and summary.",
        ("list_inbox", "include_summary") => "Include total pending count summary.",
        ("assign_event", "event_id") => "Inbox event id to assign.",
        ("assign_event", "instance_page_id") => "Target instance page path.",
        ("dismiss_event", "event_id") => "Inbox event id to dismiss.",
        ("list_drafts", "cursor") => "Resume cursor from previous next_cursor.",
        ("list_drafts", "since") => "RFC 3339 lower bound on created_at.",
        ("diff_draft" | "promote_draft" | "discard_draft", "draft_id") => "Pending draft id.",
        ("promote_draft", "content") => "Optional corrected bytes to land instead.",
        ("discard_draft", "reason") => "Why the draft was rejected.",
        (
            "expand"
            | "export_page"
            | "neighbours"
            | "update_page"
            | "delete_page"
            | "provenance_ancestry",
            "page_id",
        ) => "Page path: markdown/instances/<skill>/<slug>.md.",
        _ => return None,
    })
}

/// Trim verbose enterprise prose from `personal`-profile entries while retaining
/// call-critical parameter contracts so the 19-tool payload stays strictly < 16 KB.
fn compact_personal_entry(mut entry: Value) -> Value {
    let Some(name) = entry["name"].as_str().map(str::to_owned) else {
        return entry;
    };
    if let Some(desc) = personal_description(&name) {
        entry["description"] = json!(desc);
    }
    if let Some(props) = entry
        .pointer_mut("/inputSchema/properties")
        .and_then(Value::as_object_mut)
    {
        for (param, prop) in props.iter_mut() {
            if let Some(obj) = prop.as_object_mut() {
                match personal_param_description(&name, param) {
                    Some(desc) => {
                        obj.insert("description".to_owned(), json!(desc));
                    }
                    None => {
                        obj.remove("description");
                    }
                }
            }
        }
    }
    if let Some(obj) = entry.as_object_mut() {
        obj.remove("outputSchema");
    }
    entry
}

pub(crate) fn tools_list_payload_for_mode(
    role: Option<escurel_auth::Role>,
    service: Option<escurel_auth::ServiceRole>,
    profile: ToolProfile,
    local_mode: bool,
) -> Value {
    let payload = schema::tools_list_payload();
    let is_agent_role = matches!(role, Some(escurel_auth::Role::Agent));
    if !is_agent_role && profile == ToolProfile::Full && !local_mode {
        return payload;
    }
    let tools: Vec<Value> = payload["tools"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .filter(|t| {
            let scope = t["scope"].as_str().unwrap_or("admin");
            let name = t["name"].as_str().unwrap_or_default();
            let role_ok =
                !is_agent_role || scope == "agent" || schema::service_grants(service, name);
            let local_ok = !local_mode || !is_excluded_in_local_mode(name);
            role_ok && local_ok && profile_allows_tool(profile, name, scope)
        })
        .map(|t| {
            if profile == ToolProfile::Personal {
                compact_personal_entry(t)
            } else {
                t
            }
        })
        .collect();
    json!({ "tools": tools })
}

#[cfg(test)]
pub(crate) fn tools_list_payload_for(
    role: Option<escurel_auth::Role>,
    service: Option<escurel_auth::ServiceRole>,
    profile: ToolProfile,
) -> Value {
    tools_list_payload_for_mode(role, service, profile, false)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    fn names_for(profile: ToolProfile) -> HashSet<String> {
        tools_list_payload_for(None, None, profile)["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|t| t["name"].as_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn profile_subsets_ratchet_strictly_and_personal_fits_under_16kb() {
        let personal = names_for(ToolProfile::Personal);
        let knowledge = names_for(ToolProfile::Knowledge);
        let agent = names_for(ToolProfile::Agent);
        let full = names_for(ToolProfile::Full);

        assert_eq!(personal.len(), PERSONAL_PROFILE_TOOLS.len());
        assert_eq!(personal.len(), 19);
        assert_eq!(
            knowledge.len(),
            PERSONAL_PROFILE_TOOLS.len() + KNOWLEDGE_EXTRA_TOOLS.len()
        );
        assert_eq!(knowledge.len(), 23);
        assert!(personal.is_subset(&knowledge));
        assert!(knowledge.is_subset(&agent));
        assert!(agent.is_subset(&full));
        assert!(agent.len() < full.len());

        let payload = tools_list_payload_for(None, None, ToolProfile::Personal);
        let bytes = serde_json::to_vec(&payload).unwrap().len();
        assert!(
            bytes < 16_384,
            "personal tools/list payload must stay < 16384 bytes, got {bytes}"
        );
    }

    #[test]
    fn local_mode_excluded_tools_are_valid_disjoint_and_shrink_full_and_agent() {
        let full = names_for(ToolProfile::Full);
        let agent = names_for(ToolProfile::Agent);
        let knowledge = names_for(ToolProfile::Knowledge);
        let personal = names_for(ToolProfile::Personal);

        let mut excluded = HashSet::new();
        for &name in LOCAL_MODE_EXCLUDED_TOOLS {
            assert!(
                excluded.insert(name),
                "duplicate entry `{name}` in LOCAL_MODE_EXCLUDED_TOOLS"
            );
            assert!(
                full.contains(name),
                "LOCAL_MODE_EXCLUDED_TOOLS entry `{name}` is not a real tool in schema::tools_list_payload()"
            );
            assert!(
                !PERSONAL_PROFILE_TOOLS.contains(&name),
                "LOCAL_MODE_EXCLUDED_TOOLS must not exclude personal tool `{name}`"
            );
            assert!(
                !KNOWLEDGE_EXTRA_TOOLS.contains(&name),
                "LOCAL_MODE_EXCLUDED_TOOLS must not exclude knowledge tool `{name}`"
            );
            assert!(
                !schema::RUNNER_ADMIN_TOOLS.contains(&name),
                "LOCAL_MODE_EXCLUDED_TOOLS must not exclude runner tool `{name}`"
            );
        }

        let local_names_for = |profile: ToolProfile| -> HashSet<String> {
            tools_list_payload_for_mode(None, None, profile, true)["tools"]
                .as_array()
                .unwrap()
                .iter()
                .map(|t| t["name"].as_str().unwrap().to_owned())
                .collect()
        };

        let local_full = local_names_for(ToolProfile::Full);
        let local_agent = local_names_for(ToolProfile::Agent);
        let local_knowledge = local_names_for(ToolProfile::Knowledge);
        let local_personal = local_names_for(ToolProfile::Personal);

        assert_eq!(local_full.len(), full.len() - excluded.len());
        assert!(local_full.is_subset(&full));
        for &name in LOCAL_MODE_EXCLUDED_TOOLS {
            assert!(!local_full.contains(name));
            assert!(!local_agent.contains(name));
        }
        assert!(local_agent.len() < agent.len());
        assert_eq!(local_knowledge, knowledge);
        assert_eq!(local_personal, personal);
        assert_eq!(local_personal.len(), 19);

        let local_personal_payload =
            tools_list_payload_for_mode(None, None, ToolProfile::Personal, true);
        let bytes = serde_json::to_vec(&local_personal_payload).unwrap().len();
        assert!(
            bytes < 16_384,
            "local personal tools/list payload must stay < 16384 bytes, got {bytes}"
        );
    }
}
