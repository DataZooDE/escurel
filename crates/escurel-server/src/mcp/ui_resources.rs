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

pub(super) const INBOX_PENDING_URI: &str = "escurel://inbox/pending";
pub(super) const INBOX_DRAFTS_URI: &str = "escurel://inbox/drafts";
const JSON_MIME: &str = "application/json";

/// JSON-RPC / MCP error code for "Resource not found".
pub(super) const RESOURCE_NOT_FOUND_CODE: i32 = -32002;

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
        "update_page" | "get_draft" | "list_drafts" | "diff_draft" | "promote_draft"
        | "discard_draft" => REVIEW_URI,
        "list_runtimes"
        | "validate_bindings"
        | "validate_endpoints"
        | "list_credentials"
        | "list_endpoints"
        | "admin_webhook_deliveries" => INSPECTOR_URI,
        "get_run_tool_calls" | "list_lineage" | "list_events" => RUN_URI,
        "list_inbox" | "capture_event" | "assign_event" | "dismiss_event" | "ingest_upload" => {
            INBOX_URI
        }
        _ => return None,
    })
}

/// Whether `uri` is a known subscribable resource (live inbox resources or known `ui://` apps).
pub(super) fn is_subscribable_resource(uri: &str) -> bool {
    matches!(uri, INBOX_PENDING_URI | INBOX_DRAFTS_URI) || UI_RESOURCES.iter().any(|r| r.uri == uri)
}

/// Handle MCP `resources/list`.
pub(super) fn list_resources() -> Value {
    let mut resources: Vec<Value> = UI_RESOURCES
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
    resources.push(json!({
        "uri": INBOX_PENDING_URI,
        "name": "Escurel Pending Inbox",
        "description": "Live ACL-filtered snapshot of pending inbox events, open drafts, and counts.",
        "mimeType": JSON_MIME,
    }));
    resources.push(json!({
        "uri": INBOX_DRAFTS_URI,
        "name": "Escurel Pending Drafts",
        "description": "Live ACL-filtered snapshot of open drafts awaiting review.",
        "mimeType": JSON_MIME,
    }));
    json!({ "resources": resources })
}

/// Handle MCP `resources/read`.
pub(super) async fn read_resource(
    state: &crate::server::AppState,
    caller: &escurel_index::AclCaller<'_>,
    event_acl: crate::server::EventAclMode,
    params: &Value,
) -> Result<Value, JsonRpcError> {
    let uri = params
        .get("uri")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| {
            JsonRpcError::invalid_params("resources/read requires a non-empty string `uri`")
        })?;

    if uri == INBOX_PENDING_URI || uri == INBOX_DRAFTS_URI {
        let checked_at = chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true);
        let payload = if let Some(indexer) = state
            .indexer
            .as_ref()
            .map(escurel_index::IndexerHandle::current)
        {
            let drafts =
                super::tools_drafts::collect_pending_drafts_for_caller(&indexer, caller, None)
                    .await?;
            let draft_count = drafts.len();
            let draft_values: Vec<Value> = drafts
                .iter()
                .map(super::tools_drafts::draft_to_json)
                .collect();
            if uri == INBOX_PENDING_URI {
                let page = indexer
                    .list_inbox_filtered_page(100, None, false, None, None, None, false)
                    .await
                    .map_err(|e| JsonRpcError::internal(format!("resources/read inbox: {e}")))?;
                let events = super::tools_write::acl_filter_events(
                    &indexer,
                    caller,
                    event_acl,
                    "resources/read",
                    page.events,
                )
                .await?;
                let inbox_count = events.len();
                let event_values: Vec<Value> = events
                    .iter()
                    .map(super::tools_write::event_to_json)
                    .collect();
                json!({
                    "checked_at": checked_at,
                    "events": event_values,
                    "drafts": draft_values,
                    "summary": {
                        "inbox_count": inbox_count,
                        "draft_count": draft_count,
                        "total_pending": inbox_count + draft_count,
                        "checked_at": checked_at,
                    },
                })
            } else {
                json!({
                    "checked_at": checked_at,
                    "drafts": draft_values,
                    "summary": {
                        "draft_count": draft_count,
                        "checked_at": checked_at,
                    },
                })
            }
        } else if uri == INBOX_PENDING_URI {
            json!({
                "checked_at": checked_at,
                "events": [],
                "drafts": [],
                "summary": {
                    "inbox_count": 0,
                    "draft_count": 0,
                    "total_pending": 0,
                    "checked_at": checked_at,
                },
            })
        } else {
            json!({
                "checked_at": checked_at,
                "drafts": [],
                "summary": {
                    "draft_count": 0,
                    "checked_at": checked_at,
                },
            })
        };
        return Ok(json!({
            "contents": [
                {
                    "uri": uri,
                    "mimeType": JSON_MIME,
                    "text": payload.to_string(),
                }
            ]
        }));
    }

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
