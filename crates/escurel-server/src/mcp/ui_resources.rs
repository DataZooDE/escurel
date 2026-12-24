//! MCP Apps (`ui://`, SEP-1865) static UI resource catalogue and reader.
//!
//! Embeds the self-contained single-file HTML bundles built from
//! `packages/escurel-ui` directly into the gateway binary so every MCP App
//! renders offline with zero external network or asset domains.

use serde_json::{Value, json};

use super::JsonRpcError;

pub(super) const MCP_APP_MIME: &str = "text/html;profile=mcp-app";
pub(super) const UI_EXTENSION_ID: &str = "io.modelcontextprotocol/ui";

pub(super) const EXPLORER_URI: &str = "ui://escurel/explorer.html";
pub(super) const PAGE_URI: &str = "ui://escurel/page.html";
pub(super) const SKILL_URI: &str = "ui://escurel/skill.html";
pub(super) const REVIEW_URI: &str = "ui://escurel/review.html";
pub(super) const INSPECTOR_URI: &str = "ui://escurel/inspector.html";
pub(super) const RUN_URI: &str = "ui://escurel/run.html";
pub(super) const INBOX_URI: &str = "ui://escurel/inbox.html";

/// JSON-RPC / MCP error code for "Resource not found".
const RESOURCE_NOT_FOUND_CODE: i32 = -32002;

struct UiResource {
    uri: &'static str,
    name: &'static str,
    description: &'static str,
    html: &'static str,
}

const UI_RESOURCES: &[UiResource] = &[
    UiResource {
        uri: EXPLORER_URI,
        name: "Escurel Knowledge Explorer",
        description: "Browse skills, instances, search results, and linked pages.",
        html: include_str!("../../../../packages/escurel-ui/dist/mcp-apps/explorer.html"),
    },
    UiResource {
        uri: PAGE_URI,
        name: "Escurel Page View",
        description: "Inspect a page's frontmatter, body, blocks, and provenance.",
        html: include_str!("../../../../packages/escurel-ui/dist/mcp-apps/page.html"),
    },
    UiResource {
        uri: SKILL_URI,
        name: "Escurel Skill View",
        description: "Inspect a skill schema, fields, and instances.",
        html: include_str!("../../../../packages/escurel-ui/dist/mcp-apps/skill.html"),
    },
    UiResource {
        uri: REVIEW_URI,
        name: "Escurel Draft Review",
        description: "Review, approve, or discard proposed page drafts.",
        html: include_str!("../../../../packages/escurel-ui/dist/mcp-apps/review.html"),
    },
    UiResource {
        uri: INSPECTOR_URI,
        name: "Escurel Inspector",
        description: "Inspect runtimes, bindings, credentials, endpoints, and webhooks.",
        html: include_str!("../../../../packages/escurel-ui/dist/mcp-apps/inspector.html"),
    },
    UiResource {
        uri: RUN_URI,
        name: "Escurel Run View",
        description: "Inspect run tool calls, lineage, and events.",
        html: include_str!("../../../../packages/escurel-ui/dist/mcp-apps/run.html"),
    },
    UiResource {
        uri: INBOX_URI,
        name: "Escurel Inbox",
        description: "Triage, capture, and assign inbox events.",
        html: include_str!("../../../../packages/escurel-ui/dist/mcp-apps/inbox.html"),
    },
];

/// Return the MCP Apps `ui://` resource URI associated with a tool, if any.
pub(super) fn tool_ui_resource_uri(tool_name: &str) -> Option<&'static str> {
    Some(match tool_name {
        "expand" => PAGE_URI,
        "search" | "list_skills" | "list_instances" => EXPLORER_URI,
        "update_page" | "get_draft" | "list_drafts" => REVIEW_URI,
        "list_runtimes"
        | "validate_bindings"
        | "validate_endpoints"
        | "list_credentials"
        | "list_endpoints"
        | "admin_webhook_deliveries" => INSPECTOR_URI,
        "get_run_tool_calls" | "list_lineage" | "list_events" => RUN_URI,
        "list_inbox" | "capture_event" | "assign_event" | "dismiss_event" => INBOX_URI,
        _ => return None,
    })
}

/// Handle MCP `resources/list`.
pub(super) fn list_resources() -> Value {
    let resources: Vec<Value> = UI_RESOURCES
        .iter()
        .map(|r| {
            json!({
                "uri": r.uri,
                "name": r.name,
                "description": r.description,
                "mimeType": MCP_APP_MIME,
            })
        })
        .collect();
    json!({ "resources": resources })
}

/// Handle MCP `resources/read`.
pub(super) fn read_resource(params: &Value) -> Result<Value, JsonRpcError> {
    let uri = params
        .get("uri")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            JsonRpcError::invalid_params("resources/read requires a non-empty string `uri`")
        })?;

    let Some(resource) = UI_RESOURCES.iter().find(|r| r.uri == uri) else {
        return Err(JsonRpcError {
            code: RESOURCE_NOT_FOUND_CODE,
            message: format!("resource not found: `{uri}`"),
            data: Some(json!({ "uri": uri })),
        });
    };

    Ok(json!({
        "contents": [
            {
                "uri": resource.uri,
                "mimeType": MCP_APP_MIME,
                "text": resource.html,
                "_meta": {
                    "ui": {
                        "csp": {
                            "connectDomains": [],
                            "resourceDomains": [],
                        },
                        "prefersBorder": true,
                    }
                },
            }
        ]
    }))
}
