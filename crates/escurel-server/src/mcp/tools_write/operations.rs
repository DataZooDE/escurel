//! Async workflow operation entry point (`start_operation`) and HMAC slug derivation.

use escurel_index::{AclCaller, EventInfo, Indexer, NewEvent};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::mcp::{JsonRpcError, parse_args};

use super::events::{event_to_json, stamp_captured_by, stamp_run_lineage};

#[derive(Deserialize)]
struct StartOperationArgs {
    /// The `kind: workflow` plan skill id to run.
    wf_skill: String,
    /// The invocation body handed to the plan's first step (the question /
    /// task). Optional; defaults to empty.
    #[serde(default)]
    input: String,
    /// A caller-chosen idempotency key: two `start_operation`s with the same
    /// key (from the same caller) map to ONE operation — a retry re-attaches
    /// rather than starting a second run. Absent ⇒ a fresh operation each call.
    #[serde(default)]
    idempotency_key: Option<String>,
    /// An opaque channel reference stored on the operation for the terminal
    /// delivery (async-ops Phase 3); the facade never interprets it.
    #[serde(default)]
    conversation_ref: Option<Value>,
    /// The CHANNEL's tenant (the chat platform's, e.g. an Entra tenant id) —
    /// NOT escurel's, which is the indexer's own and a different namespace.
    ///
    /// Recorded here so the terminal delivery can carry a tenant that did
    /// NOT come out of `conversation_ref`. The delivery side's tenant check
    /// otherwise compares two values the caller supplied — the reference's
    /// tenant against the caller's own — which binds nothing
    /// (DataZooDE/triton#332). Fixing it when the operation STARTS is what
    /// makes it a second, independent side.
    #[serde(default)]
    channel_tenant: Option<String>,
}

/// Deterministic run-board slug for an idempotency key, scoped to
/// `(subject, wf_skill, key)` so two callers' keys never collide AND the same
/// key under a DIFFERENT plan is a distinct operation rather than silently
/// re-attaching to the old plan (crew Phase-2 F-4). A stable, page-safe id so a
/// retry of the same request resolves to the same op.
///
/// When a server `secret` is configured (crew Phase-2 F-4 hardening) the slug is
/// an **HMAC-SHA256** keyed by it, so a peer who knows the (public-ish) subject,
/// plan and key still cannot COMPUTE another caller's slug and squat their board
/// (a silent pending-forever DoS, or a redirected Phase-3 delivery). Without a
/// secret (dev) it degrades to an unkeyed SHA-256 — deterministic but
/// peer-computable; production sets the secret (from the tenant's GCP SM key).
fn operation_slug_for_key(
    subject: &str,
    wf_skill: &str,
    key: &str,
    secret: Option<&str>,
) -> String {
    use sha2::{Digest, Sha256};
    // A single message with 0x00 separators so `(a,"b","c")` and `("a","b",c)`
    // never collide.
    let mut msg = Vec::new();
    msg.extend_from_slice(subject.as_bytes());
    msg.push(0);
    msg.extend_from_slice(wf_skill.as_bytes());
    msg.push(0);
    msg.extend_from_slice(key.as_bytes());
    let digest: [u8; 32] = match secret {
        Some(secret) if !secret.is_empty() => {
            use hmac::{Hmac, Mac};
            let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes())
                .expect("HMAC accepts a key of any size");
            mac.update(&msg);
            mac.finalize().into_bytes().into()
        }
        _ => Sha256::digest(&msg).into(),
    };
    // Encode as lowercase Crockford base32, NOT hex. The slug becomes the
    // run-scoped prefix of every produced page id the workflow harness must
    // reproduce verbatim (`instances/<skill>/<slug>-<phase>-<hash>`); an LLM
    // reliably copies a short base32 token (this is the alphabet ULID uses, and
    // the no-key ULID path already works live) but garbles a long hex string
    // (observed live 2026-09-11: `op-f90ba…` came back as `…fe789e…`, `…fe789g…`
    // — `g` is not even hex — so the write missed its board and the step failed).
    // 80 bits (10 bytes → 16 base32 chars) keeps the HMAC squat-resistance (a
    // peer still cannot compute another caller's slug without the secret) while
    // being copy-safe. Deterministic: same inputs ⇒ same slug (idempotent retry).
    const CROCKFORD: &[u8; 32] = b"0123456789abcdefghjkmnpqrstvwxyz";
    let mut slug = String::from("op-");
    let mut bits: u32 = 0;
    let mut nbits: u32 = 0;
    for &b in &digest[..10] {
        bits = (bits << 8) | u32::from(b);
        nbits += 8;
        while nbits >= 5 {
            nbits -= 5;
            slug.push(CROCKFORD[((bits >> nbits) & 0x1f) as usize] as char);
        }
    }
    // 80 bits is an exact multiple of 5 → no leftover bits, no padding.
    slug
}

/// `start_operation` — begin an async workflow operation (async-ops Phase 2b).
///
/// The **server-owned** entry point for an async run. The server constructs the
/// operation's identity and its `provenance.workflow` block itself, so a caller
/// can neither forge a workflow invocation nor aim a run at another operation —
/// which is what lets `capture_event` reject a caller-supplied
/// `provenance.workflow` (Phase 2c). It:
///
/// 1. derives the operation id (deterministic from `idempotency_key` for
///    exactly-once, else a fresh ULID);
/// 2. on a key collision returns the existing operation (a retry re-attaches,
///    no second run) — gated by the same read ACL as `get_operation`;
/// 3. creates the owner-scoped run board (`status: pending`, `requested_by` +
///    `requester_groups` for the eventual per-run caller token), stamping the
///    verified subject as the page principal (unforgeable);
/// 4. captures the invocation event with server-built `provenance.workflow`.
///
/// Returns `{operation_id, status:"pending"}` fast; the runner drives the plan
/// from the inbox and `get_operation` polls the status.
pub(in crate::mcp) async fn tool_start_operation(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    webhook: Option<&crate::webhook::Webhook>,
    events_tx: &tokio::sync::broadcast::Sender<std::sync::Arc<EventInfo>>,
    slug_secret: Option<&str>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: StartOperationArgs = parse_args(args, "start_operation")?;
    // Validate + RESOLVE the plan (crew Phase-2 F-5): a `wf_skill` that is not a
    // real `kind: workflow` skill would create an orphan board + an invocation
    // that never drives (fail-slow, `pending` forever). Fail fast instead. The
    // charset check also makes `wf_skill` safe to interpolate into frontmatter
    // (F-1).
    // Rejected before it is interpolated into board frontmatter (crew Phase-2 F-1).
    if !escurel_types::is_safe_skill_id(&a.wf_skill) {
        return Err(JsonRpcError::invalid_params(
            "start_operation: `wf_skill` must be a skill id (letters, digits, _-.)".to_owned(),
        ));
    }
    // The page that defines the skill: the tenant's, else a pack's. A page elsewhere is no plan.
    let plan = match indexer
        .skill_page_ids(&a.wf_skill)
        .await
        .map_err(|e| JsonRpcError::internal(format!("start_operation: {e}")))?
        .into_iter()
        .find(|p| escurel_types::defines_skill(p))
    {
        Some(page_id) => indexer
            .expand(&page_id, None, None)
            .await
            .map_err(|e| JsonRpcError::internal(format!("start_operation: {e}")))?,
        None => None,
    };
    let is_workflow = plan.as_ref().is_some_and(|p| {
        p.frontmatter
            .get("backend")
            .and_then(|b| b.get("kind"))
            .and_then(Value::as_str)
            == Some("workflow")
    });
    // Read-ACL the plan (crew Phase-2 F2): until the per-run caller token (2c),
    // an accepted plan runs under the RUNNER's admin identity, so an agent
    // naming a group-private plan it cannot even list — a skill-editing `eval`
    // plan, a plan that reads another group's data — would get it executed as
    // admin. Plan SELECTION is the confused-deputy boundary and does not wait
    // for 2c. Denial and absence return the identical error (no existence oracle).
    let may_read_plan = if caller.is_admin {
        true
    } else {
        // The entry of that same page: the catalogue ranks pages as the lookup above does.
        let entry = indexer
            .skill(&a.wf_skill)
            .await
            .map_err(|e| JsonRpcError::internal(format!("start_operation: {e}")))?;
        !indexer
            .filter_readable_skills(&caller, entry.into_iter().collect())
            .await
            .map_err(|e| JsonRpcError::internal(format!("start_operation acl: {e}")))?
            .is_empty()
    };
    if !is_workflow || !may_read_plan {
        return Err(JsonRpcError::invalid_params(format!(
            "start_operation: `{}` is not a `kind: workflow` plan skill (a plan lies under \
             `markdown/skills/` or in a pack)",
            a.wf_skill
        )));
    }
    // Bound `conversation_ref` + `input` (crew Phase-2 F5): one start_operation
    // (one Writes quota unit) must not persist a multi-MB / deeply nested blob
    // that every later parse + re-index of the board pays for.
    const MAX_CONVERSATION_REF_BYTES: usize = 4 * 1024;
    const MAX_INPUT_BYTES: usize = 64 * 1024;
    if let Some(cref) = &a.conversation_ref {
        let encoded = serde_json::to_string(cref).unwrap_or_default();
        if encoded.len() > MAX_CONVERSATION_REF_BYTES || json_depth(cref) > 8 {
            return Err(JsonRpcError::invalid_params(
                "start_operation: `conversation_ref` too large or too deeply nested".to_owned(),
            ));
        }
    }
    if a.input.len() > MAX_INPUT_BYTES {
        return Err(JsonRpcError::invalid_params(
            "start_operation: `input` exceeds the size limit".to_owned(),
        ));
    }
    // Validate the idempotency key charset (crew Phase-2 F-1): it is
    // interpolated into board frontmatter, so a newline could forge keys.
    let idem_key = a
        .idempotency_key
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty());
    if let Some(key) = idem_key
        && !is_safe_idempotency_key(key)
    {
        return Err(JsonRpcError::invalid_params(
            "start_operation: `idempotency_key` must be 1-128 chars of [A-Za-z0-9_.:-]".to_owned(),
        ));
    }
    let slug = match idem_key {
        Some(key) => operation_slug_for_key(caller.subject, &a.wf_skill, key, slug_secret),
        None => ulid::Ulid::new().to_string().to_ascii_lowercase(),
    };
    let operation_id = format!("markdown/instances/workflow-run/{slug}.md");

    // Idempotency: an existing board means this operation already started. Only
    // its owner (or admin) may re-attach — a non-owner gets a collision error,
    // never a peek at another caller's run. The re-attach reports the DERIVED
    // status (F-3), not a hardcoded `pending` a post-completion retry would lie
    // with.
    if let Some(existing) = indexer
        .expand(&operation_id, None, None)
        .await
        .map_err(|e| JsonRpcError::internal(format!("start_operation: {e}")))?
    {
        let readable = indexer
            .may_read_instance(&caller, &existing.page.skill, &existing.frontmatter)
            .await
            .map_err(|e| JsonRpcError::internal(format!("start_operation acl: {e}")))?;
        if !readable {
            return Err(JsonRpcError::invalid_params(
                "start_operation: idempotency_key collides with another operation".to_owned(),
            ));
        }
        let status =
            crate::mcp::tools_read::derive_operation_status(indexer, &operation_id).await?;
        return Ok(json!({
            "operation_id": operation_id,
            "status": status.as_str(),
            "idempotent": true,
        }));
    }

    // Create the owner-scoped run board. `requested_by`/`requester_groups` are
    // the identity the per-run caller token is later minted from (Phase 2c); the
    // verified subject is ALSO the page principal via `update_page_as`. The
    // operation's *status* is NOT stored here — it is derived from the
    // append-only status events (one source of truth, F-3); the board carries
    // only durable request facts. Every interpolated value is either a verified
    // identity or a validated/JSON-encoded scalar (F-1).
    let groups_json =
        serde_json::to_string(caller.token_groups).unwrap_or_else(|_| "[]".to_owned());
    let mut content = format!(
        "---\nkind: instance\nskill: workflow-run\nid: {slug}\nwf_skill: {}\n\
         requested_by: {}\nrequester_groups: {groups_json}\n",
        a.wf_skill,
        json_scalar(caller.subject),
    );
    if let Some(key) = idem_key {
        content.push_str(&format!("idempotency_key: {}\n", json_scalar(key)));
    }
    if let Some(cref) = &a.conversation_ref {
        // Compact JSON is newline-free and a valid YAML flow scalar/collection.
        let encoded = serde_json::to_string(cref).unwrap_or_else(|_| "null".to_owned());
        content.push_str(&format!("conversation_ref: {encoded}\n"));
    }
    if let Some(tenant) = &a.channel_tenant {
        content.push_str(&format!("channel_tenant: {}\n", json_scalar(tenant)));
    }
    // The operation input, stored on the board so the reducer can thread it into
    // each step's event body (fleet #801, option D): a `harness: delegate` step's
    // producer — and any LLM harness — reads the original ask (and, for delegate,
    // the fenced spec) from its step input, which is built from the step event.
    // Without this the input lives only on the invocation event and never reaches
    // a step. JSON-encoded (newline-free, YAML-safe).
    content.push_str(&format!("input: {}\n", json_scalar(&a.input)));
    content.push_str("---\n# operation\n\nAsync operation run board.\n");
    indexer
        .update_page_as(&operation_id, &content, Some(caller.subject))
        .await
        .map_err(|e| JsonRpcError::internal(format!("start_operation: create board: {e}")))?;

    // The invocation event, with SERVER-constructed provenance.workflow — the
    // caller never supplies it, so it cannot forge a workflow hop or its target.
    //
    // The id is a fresh SERVER ULID, deliberately NOT a deterministic function
    // of the (caller-computable) operation slug: a guessable invocation id would
    // let a caller pre-`capture_event` that id with forged content so this
    // server capture no-ops onto the caller's row (ON CONFLICT), hijacking the
    // invocation — including poisoning another caller's keyed operation before
    // they start it. Plan-level exactly-once does NOT depend on this id: the
    // board-existence idempotency check above collapses sequential retries, and
    // for a rare concurrent same-key race the reducer's content-addressed step
    // ids (§3.6) collapse the plan to one execution even if two invoke folds land.
    // A workflow a run starts stays in the run's cascade (#882) and is the run's requester's too.
    let mut invocation_id = None;
    let mut invocation = Some(json!({
        "workflow": { "run": operation_id, "wf_skill": a.wf_skill, "phase": "invoke" }
    }));
    let run_root = stamp_run_lineage(indexer, &caller, &mut invocation_id, &mut invocation).await?;
    let mut provenance = stamp_captured_by(invocation, caller.subject, caller.actor);
    if let Some(p) = provenance.as_mut() {
        crate::mcp::tools_drafts::stamp_run_requester(indexer, &caller, "start_operation", p)
            .await?;
    }
    let requested = NewEvent {
        event_id: invocation_id,
        at: None,
        source: "escurel:start_operation".to_owned(),
        mime: "text/plain".to_owned(),
        label_skill: a.wf_skill.clone(),
        instance_page_id: Some(operation_id.clone()),
        title: format!("operation: {}", a.wf_skill),
        body: a.input,
        provenance,
        root_event_id: run_root,
        ..Default::default()
    };
    let stored = indexer
        .capture_event(requested)
        .await
        .map_err(|e| JsonRpcError::internal(format!("start_operation: capture: {e}")))?;
    if let Some(hook) = webhook {
        hook.notify(event_to_json(&stored), indexer.tenant());
    }
    let _ = events_tx.send(std::sync::Arc::new(stored));

    Ok(json!({ "operation_id": operation_id, "status": "pending", "idempotent": false }))
}

/// An idempotency key is a short, bounded token safe to interpolate into
/// frontmatter (crew Phase-2 F-1): 1-128 chars of `[A-Za-z0-9_.:-]`.
fn is_safe_idempotency_key(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.' | b':'))
}

/// Encode a string as a JSON scalar (double-quoted, escaped) — a newline-free,
/// injection-safe value valid in YAML frontmatter. Used for any value that is a
/// verified identity but still worth encoding rather than interpolating raw.
fn json_scalar(s: &str) -> String {
    serde_json::to_string(s).unwrap_or_else(|_| "\"\"".to_owned())
}

/// Maximum nesting depth of a JSON value (a scalar is depth 0). Used to bound
/// `conversation_ref` so a caller cannot persist a pathologically nested blob.
fn json_depth(v: &Value) -> usize {
    match v {
        Value::Array(items) => 1 + items.iter().map(json_depth).max().unwrap_or(0),
        Value::Object(map) => 1 + map.values().map(json_depth).max().unwrap_or(0),
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// F-4 hardening: with a server secret the operation slug is an HMAC — a
    /// peer who knows the (guessable) subject, plan and key STILL cannot compute
    /// another caller's slug without the secret (so cannot squat their board).
    /// It stays deterministic (idempotent retries) and scoped to (subject,
    /// wf_skill, key).
    #[test]
    fn operation_slug_hmac_depends_on_the_secret() {
        let a = operation_slug_for_key("alice", "plan", "k1", Some("secret-A"));
        let again = operation_slug_for_key("alice", "plan", "k1", Some("secret-A"));
        let other_secret = operation_slug_for_key("alice", "plan", "k1", Some("secret-B"));
        let unkeyed = operation_slug_for_key("alice", "plan", "k1", None);

        assert_eq!(
            a, again,
            "same inputs + secret ⇒ same slug (idempotent retry)"
        );
        assert_ne!(
            a, other_secret,
            "a different server secret ⇒ a different slug — a peer without THE secret cannot compute it"
        );
        assert_ne!(a, unkeyed, "keyed differs from the dev unkeyed hash");
        // `op-` + 16 lowercase Crockford base32 chars (80 bits) — short and
        // copy-safe so the workflow harness reproduces it into produced page ids,
        // unlike the old 32-char hex it garbled live (2026-09-11).
        let body = a.strip_prefix("op-").expect("op- prefix");
        assert_eq!(body.len(), 16, "16 base32 chars, not 32 hex");
        assert!(
            body.bytes()
                .all(|b| b"0123456789abcdefghjkmnpqrstvwxyz".contains(&b)),
            "Crockford base32 lowercase, no ambiguous chars: {a}"
        );

        // Still scoped: subject / plan / key each change the slug.
        assert_ne!(
            a,
            operation_slug_for_key("bob", "plan", "k1", Some("secret-A"))
        );
        assert_ne!(
            a,
            operation_slug_for_key("alice", "plan2", "k1", Some("secret-A"))
        );
        assert_ne!(
            a,
            operation_slug_for_key("alice", "plan", "k2", Some("secret-A"))
        );
    }
}
