//! Chat tools (`append_message`, `list_messages`) and page-chat lineage metadata (M-Chat, #63).

use escurel_index::{AclCaller, Indexer, IndexerError, OrderDir};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::mcp::{AppendChatMessage, ChatMessage, JsonRpcError, ListChatMessages, parse_args};

use super::{cursor_aware_error, revision_changed_error};

#[derive(Deserialize)]
struct AppendMessageArgs {
    chat_group_id: String,
    role: String,
    content: String,
    #[serde(default)]
    author: Option<String>,
    #[serde(default)]
    ts: Option<String>,
    #[serde(default)]
    metadata: Option<Value>,
    #[serde(default)]
    msg_id: Option<String>,
    #[serde(default = "default_embed")]
    embed: bool,
    #[serde(default)]
    page_revision_sha256: Option<String>,
}

fn default_embed() -> bool {
    true
}

pub(in crate::mcp) async fn tool_append_message(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    chat_tx: &tokio::sync::broadcast::Sender<std::sync::Arc<ChatMessage>>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: AppendMessageArgs = parse_args(args, "append_message")?;
    let page_chat = escurel_index::is_page_chat(&a.chat_group_id);
    if a.page_revision_sha256.is_some() && !page_chat {
        return Err(JsonRpcError::invalid_params(
            "append_message: `page_revision_sha256` applies to page-bound chat groups \
             (`page-chat:v1:...`) only"
                .to_owned(),
        ));
    }
    // A run token in a page chat: it may post its `assistant` reply into the
    // one group its root event names, and nothing else (the owner / admin
    // rule does not apply to borrowed authority).
    let run_reply = page_chat && caller.run_id.is_some();

    // Chat-surface ACL: only the chat group's owner (or admin) may append.
    if write_acl != crate::server::WriteAclMode::Off {
        let allowed = if run_reply {
            a.role == "assistant"
                && indexer
                    .may_reply_in_page_chat(&caller, &a.chat_group_id)
                    .await
                    .map_err(|e| JsonRpcError::internal(format!("append_message acl: {e}")))?
        } else {
            indexer
                .may_access_chat(&caller, &a.chat_group_id)
                .await
                .map_err(|e| JsonRpcError::internal(format!("append_message acl: {e}")))?
        };
        if !allowed {
            if write_acl == crate::server::WriteAclMode::Log {
                tracing::warn!(
                    subject = %caller.subject, chat_group_id = %a.chat_group_id,
                    "chat-ACL would deny this append (log mode) — allowing"
                );
            } else if run_reply {
                return Err(JsonRpcError::forbidden(format!(
                    "append denied: run `{}` may only post an `assistant` reply into the page \
                     chat its root event names",
                    caller.run_id.unwrap_or_default()
                )));
            } else {
                return Err(JsonRpcError::forbidden(format!(
                    "append denied: caller `{}` does not own chat `{}`",
                    caller.subject, a.chat_group_id
                )));
            }
        }
    }

    // A page chat's author is the verified caller, never a client claim; a
    // run's message also carries its lineage.
    let (author, metadata) = if page_chat {
        (
            Some(caller.subject),
            page_chat_metadata(a.metadata, &caller),
        )
    } else {
        (a.author.as_deref(), a.metadata)
    };
    let input = AppendChatMessage {
        chat_group_id: &a.chat_group_id,
        role: &a.role,
        content: &a.content,
        author,
        ts: a.ts.as_deref(),
        metadata,
        msg_id: a.msg_id.as_deref(),
        embed: a.embed,
    };
    let appended = match (
        a.page_revision_sha256.as_deref(),
        escurel_index::page_chat_page_id(&a.chat_group_id),
    ) {
        (Some(revision), Some(page_id)) => {
            indexer
                .append_chat_message_with_revision_tracked(input, page_id, revision)
                .await
        }
        (Some(_), None) => {
            return Err(JsonRpcError::invalid_params(format!(
                "append_message: `{}` is not a well-formed page chat group",
                a.chat_group_id
            )));
        }
        (None, _) => indexer.append_chat_message_tracked(input).await,
    };
    let (stored, inserted) = appended.map_err(|e| match e {
        IndexerError::RevisionChanged { page_id } => {
            revision_changed_error("append_message", &page_id)
        }
        e => JsonRpcError::internal(format!("append_message: {e}")),
    })?;
    let out = json!({
        "msg_id": stored.msg_id,
        "ts": stored.ts,
    });
    if inserted {
        let _ = chat_tx.send(std::sync::Arc::new(stored));
    }
    Ok(out)
}

/// The metadata stored with a page-chat message: the caller's own object,
/// with the server-owned lineage keys (`run_id`, `event_id`, `actor`)
/// replaced by what the verified token says — removed for a caller that is
/// not a run, so a person cannot assert one.
fn page_chat_metadata(metadata: Option<Value>, caller: &AclCaller<'_>) -> Option<Value> {
    let mut obj = match metadata {
        Some(Value::Object(m)) => m,
        None | Some(Value::Null) => serde_json::Map::new(),
        Some(other) => {
            let mut m = serde_json::Map::new();
            m.insert("metadata".to_owned(), other);
            m
        }
    };
    for key in ["run_id", "event_id", "actor"] {
        obj.remove(key);
    }
    if let Some(run_id) = caller.run_id {
        obj.insert("run_id".to_owned(), json!(run_id));
        if let Some(root) = caller.root_event_id {
            obj.insert("event_id".to_owned(), json!(root));
        }
    }
    if let Some(actor) = caller.actor {
        obj.insert("actor".to_owned(), json!(actor));
    }
    (!obj.is_empty()).then_some(Value::Object(obj))
}

#[derive(Deserialize)]
struct ListMessagesArgs {
    chat_group_id: String,
    #[serde(default)]
    since: Option<String>,
    #[serde(default)]
    until: Option<String>,
    #[serde(default = "default_chat_limit")]
    limit: usize,
    #[serde(default)]
    cursor: Option<String>,
    #[serde(default)]
    direction: Option<String>,
}

fn default_chat_limit() -> usize {
    100
}

pub(in crate::mcp) async fn tool_list_messages(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: ListMessagesArgs = parse_args(args, "list_messages")?;

    // Chat-surface ACL: only the chat group's owner (or admin) may read its
    // history. A denial returns an EMPTY page (non-leaking, like expand→null),
    // never another member's transcript.
    if write_acl != crate::server::WriteAclMode::Off {
        let allowed = indexer
            .may_access_chat(&caller, &a.chat_group_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("list_messages acl: {e}")))?;
        if !allowed {
            if write_acl == crate::server::WriteAclMode::Log {
                tracing::warn!(
                    subject = %caller.subject, chat_group_id = %a.chat_group_id,
                    "chat-ACL would deny this read (log mode) — allowing"
                );
            } else {
                return Ok(json!({ "messages": [] }));
            }
        }
    }
    // Default to descending — typical "give me the most recent N"
    // call site. Consumers paging the forward log pass "asc".
    let direction = match a
        .direction
        .as_deref()
        .map(str::to_ascii_lowercase)
        .as_deref()
    {
        None | Some("") | Some("desc") => OrderDir::Desc,
        Some("asc") => OrderDir::Asc,
        Some(other) => {
            return Err(JsonRpcError::invalid_params(format!(
                "list_messages: direction `{other}`; expected asc|desc",
            )));
        }
    };
    let page = indexer
        .list_chat_messages(ListChatMessages {
            chat_group_id: &a.chat_group_id,
            since: a.since.as_deref(),
            until: a.until.as_deref(),
            limit: a.limit,
            cursor: a.cursor.as_deref(),
            direction,
        })
        .await
        // A garbage cursor is the caller's mistake — same routing as the
        // event surfaces (`list_inbox`/`list_events`), which answer
        // invalid_params for an undecodable cursor, internal otherwise.
        .map_err(|e| cursor_aware_error("list_messages", e))?;
    let messages: Vec<Value> = page.messages.iter().map(chat_message_to_json).collect();
    let mut out = json!({ "messages": messages });
    if let Some(c) = page.next_cursor {
        out["next_cursor"] = json!(c);
    }
    Ok(out)
}

pub(crate) fn chat_message_to_json(m: &ChatMessage) -> Value {
    let mut out = json!({
        "chat_group_id": m.chat_group_id,
        "msg_id": m.msg_id,
        "ts": m.ts,
        "role": m.role,
        "content": m.content,
        "embedded": m.embedded,
    });
    if let Some(author) = &m.author {
        out["author"] = json!(author);
    }
    if let Some(meta) = &m.metadata {
        out["metadata"] = meta.clone();
    }
    out
}
