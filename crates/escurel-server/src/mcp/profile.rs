//! MCP tool-profile filtering and compact `personal` discovery projection.
//!
//! Extracted from `mcp/schema.rs` for SOLID cohesion: `schema.rs` defines the
//! canonical tool catalogue and argument/limit validation, while `profile.rs`
//! owns profile gating (`Personal < Knowledge < Agent < Full`) and compact
//! parameter-preserving discovery payloads.

use serde_json::{Value, json};

pub use escurel_types::ToolProfile;

use super::schema;

/// The 10 core tools exposed under [`ToolProfile::Personal`].
pub(crate) const PERSONAL_PROFILE_TOOLS: &[&str] = &[
    "list_skills",
    "list_instances",
    "search",
    "resolve",
    "expand",
    "neighbours",
    "update_page",
    "delete_page",
    "ingest_upload",
    "provenance_ancestry",
];

/// Additional 5 tools exposed under [`ToolProfile::Knowledge`] (15 total).
pub(crate) const KNOWLEDGE_EXTRA_TOOLS: &[&str] = &[
    "fetch_blob",
    "validate",
    "capture_event",
    "list_events",
    "query_instance",
];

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
        "neighbours" => "Traverse inbound or outbound wikilinks around a page.",
        "update_page" => {
            "Create or overwrite a markdown page (frontmatter: kind: instance, id, skill; autonomy: review|confirm returns held_for_review)."
        }
        "delete_page" => "Archive (soft-delete) a markdown page.",
        "ingest_upload" => {
            "Upload base64 file bytes (PDF, DOCX, PPTX, XLSX, MD, TXT) to extract and index a document page."
        }
        "provenance_ancestry" => {
            "Trace multi-hop provenance links up/down from a page or check reachability to `to_page`."
        }
        _ => return None,
    })
}

/// Concise call-critical parameter descriptions preserved under [`ToolProfile::Personal`]
/// so LLMs retain path formats, CAS semantics, cursor contracts, and idempotency keys
/// while keeping the 10-tool discovery payload strictly under 8 KB.
fn personal_param_description(tool: &str, param: &str) -> Option<&'static str> {
    Some(match (tool, param) {
        ("list_instances", "skill_id") => "Skill id from list_skills.",
        ("list_instances", "cursor") => "Resume cursor from previous next_cursor; null means done.",
        ("search", "q") => "Single query string (provide q OR queries).",
        ("search", "queries") => "2-8 query variants fused by RRF (provide queries OR q).",
        ("resolve", "wikilink") => "Target wikilink like [[skill::id]].",
        ("expand", "full") => "Return all chunks of a document instance.",
        ("neighbours", "direction") => "Link direction: in, out, or both.",
        ("update_page", "base_sha256") => "CAS sha256 from expand; \"\" to create.",
        ("ingest_upload", "content_type") => "MIME type (e.g. application/pdf, text/markdown).",
        ("ingest_upload", "bytes_b64") => "Base64-encoded file bytes.",
        ("ingest_upload", "event_id") => "Stable idempotency key for retries.",
        (
            "expand" | "neighbours" | "update_page" | "delete_page" | "provenance_ancestry",
            "page_id",
        ) => "Page path: markdown/instances/<skill>/<slug>.md.",
        _ => return None,
    })
}

/// Trim verbose enterprise prose from `personal`-profile entries while retaining
/// call-critical parameter contracts so the 10-tool payload stays strictly < 8 KB.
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

pub(crate) fn tools_list_payload_for(
    role: Option<escurel_auth::Role>,
    service: Option<escurel_auth::ServiceRole>,
    profile: ToolProfile,
) -> Value {
    let payload = schema::tools_list_payload();
    let is_agent_role = matches!(role, Some(escurel_auth::Role::Agent));
    if !is_agent_role && profile == ToolProfile::Full {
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
            role_ok && profile_allows_tool(profile, name, scope)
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
    fn profile_subsets_ratchet_strictly_and_personal_fits_under_8kb() {
        let personal = names_for(ToolProfile::Personal);
        let knowledge = names_for(ToolProfile::Knowledge);
        let agent = names_for(ToolProfile::Agent);
        let full = names_for(ToolProfile::Full);

        assert_eq!(personal.len(), PERSONAL_PROFILE_TOOLS.len());
        assert_eq!(
            knowledge.len(),
            PERSONAL_PROFILE_TOOLS.len() + KNOWLEDGE_EXTRA_TOOLS.len()
        );
        assert!(personal.is_subset(&knowledge));
        assert!(knowledge.is_subset(&agent));
        assert!(agent.is_subset(&full));
        assert!(agent.len() < full.len());

        let payload = tools_list_payload_for(None, None, ToolProfile::Personal);
        let bytes = serde_json::to_vec(&payload).unwrap().len();
        assert!(
            bytes < 8192,
            "personal tools/list payload must stay < 8192 bytes, got {bytes}"
        );
    }
}
