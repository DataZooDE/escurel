//! The internal `Trigger` — the runner's normalised unit of work.
//!
//! Lifecycle step 3 of
//! [`docs/contract/agent-orchestration.md`](https://github.com/DataZooDE/escurel/blob/main/docs/contract/agent-orchestration.md)
//! says the webhook listener *normalises* an incoming
//! [`escurel_types::Event`] into a `Trigger { tenant, event_id,
//! label_skill, instance_page_id?, lineage }`, then enqueues it. This
//! module owns that type and the normalisation; the bounded dispatch
//! queue (#148) and the loop-control gate (#150) consume it later.

use escurel_types::{Event, WorkflowProvenance};

/// Cascade lineage carried alongside a [`Trigger`].
///
/// For a webhook-origin trigger the lineage is its own root:
/// `root_event_id` is the triggering event, `depth` is `0`, and the
/// `lineage_path` is a single-element chain of just that event.
///
/// When the runner cascades a confirmed write into a follow-on event
/// (#156) it stamps the next hop's lineage into the emitted event's
/// `provenance.runner` JSON. The next time the runner sees that event —
/// it re-enters the *exact same* poll → trigger → package → harness →
/// reconcile pipeline — [`Trigger::from_event`] reads `provenance.runner`
/// back, so `root_event_id` stays stable across the whole cascade and
/// `depth` reflects how far down the chain this hop is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Lineage {
    /// The event at the root of this cascade. For a webhook-origin
    /// trigger this equals the trigger's own `event_id`; it stays
    /// constant across every cascaded hop.
    pub root_event_id: String,
    /// Cascade depth. `0` for a root (webhook-origin) trigger; a
    /// cascaded event carries `parent_depth + 1`.
    pub depth: u32,
    /// The chain of event ids from the root down to (and including) this
    /// hop's own event. A root trigger's path is `[event_id]`; a
    /// cascaded hop appends its own event id to the parent's path.
    pub lineage_path: Vec<String>,
    /// The chain of **instance page ids** each hop in this cascade wrote
    /// (#157). Event ids are always fresh per hop, so they cannot detect a
    /// re-visited *instance* — the instance chain can. Cycle prevention
    /// checks whether the candidate target instance is already in this path.
    /// A root trigger starts it empty (it has touched no instance yet); each
    /// cascade hop appends the instance its confirmed write landed on.
    pub instance_path: Vec<String>,
    /// The OTel trace id shared by **every hop of this cascade lineage**
    /// (#158). The root hop mints it (a 32-hex-char W3C trace id); each
    /// cascaded event carries it forward in `provenance.runner.trace_id`, so a
    /// later hop continues the SAME trace rather than starting a fresh one.
    /// `None` for a legacy webhook-origin event with no trace id yet (the
    /// runner mints one when it starts the root span).
    pub trace_id: Option<String>,
    /// The run that emitted this hop (`provenance.runner.parent_run_id`);
    /// `None` for a root.
    pub parent_run_id: Option<String>,
}

impl Lineage {
    /// A root lineage for a webhook-origin trigger: the event is its
    /// own root at depth `0`, with a single-element `lineage_path` and an
    /// empty `instance_path` (it has touched no instance yet).
    pub fn root(event_id: impl Into<String>) -> Self {
        let event_id = event_id.into();
        Self {
            root_event_id: event_id.clone(),
            depth: 0,
            lineage_path: vec![event_id],
            instance_path: Vec::new(),
            trace_id: None,
            parent_run_id: None,
        }
    }
}

/// The runner's normalised unit of work, produced from an inbound
/// webhook [`Event`] (plus the resolved tenant) and consumed by the
/// dispatch queue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Trigger {
    /// The tenant this event belongs to.
    ///
    /// As of #147 the gateway stamps the authoritative `tenant_id` into
    /// the webhook payload; the listener reads it from there. (The
    /// gateway is single-tenant per indexer, so `indexer.tenant()` is the
    /// source of truth.)
    pub tenant: String,
    /// The triggering event's id.
    pub event_id: String,
    /// The skill whose page body is the agent's instructions.
    pub label_skill: String,
    /// The instance the event is already assigned to, if any. `None`
    /// for an unassigned inbox event (the wire sends an empty string).
    pub instance_page_id: Option<String>,
    /// Cascade lineage; root/depth-0 for a webhook-origin trigger.
    pub lineage: Lineage,
    /// The `provenance.workflow` block when this event is a dynamic-workflow
    /// step (`docs/contract/dynamic-workflows.md`). `None` for every
    /// non-workflow trigger — the dispatch loop routes a `Some` to the
    /// reducer where it otherwise calls `emit_cascade`.
    pub workflow: Option<WorkflowProvenance>,
    /// A manual start's asks (workbench backend P2-5): `provenance.manual`,
    /// whose `requested_by` the gateway stamped from the caller's token.
    pub manual: Option<ManualStart>,
    /// A content address for what this event SAYS — `label_skill`, title and
    /// body — as distinct from which event record said it.
    ///
    /// The ledger's `(tenant, event_id)` key makes a re-DELIVERY of one event
    /// idempotent. It does nothing for the same material captured twice: a
    /// thread forwarded again, a webhook replayed by an upstream that minted a
    /// fresh id. Those arrive as genuinely new events and, before this, ran
    /// the model again and folded the same content in twice.
    ///
    /// `None` for a trigger built without the event body (a bare wire payload
    /// carries no content to hash), which simply means no content dedup — the
    /// event-id idempotency still applies.
    pub content_hash: Option<String>,
    /// `true` for a `kind: system` event — bookkeeping ABOUT a run
    /// (`run-started`, a review transition, runner health) rather than
    /// work. The gateway hides these from the inbox the poller reads; the
    /// webhook path does not, so the dispatch gate refuses them by this
    /// flag. A runner that dispatched its own `run-finished` would hand
    /// itself a job per run, forever.
    pub is_system: bool,
    /// A chat turn to answer (governed chat agent, FR-R1): read from
    /// `provenance.{chat_group_id, user_msg_id, focus}` when the group is a
    /// page-bound chat. The dispatch packages it in chat mode and the runner
    /// appends the reply. `None` for every other trigger.
    pub chat: Option<ChatContext>,
    /// The agent profile the event asks to run as (`provenance.agent`,
    /// `"[[escurel-agent::x]]"` (or the legacy `[[agent::x]]`) or a bare id; #823). A REQUEST: honoured only when that
    /// agent lists the run's skill ([`crate::choose_agent`]). An agent can only
    /// narrow a run, so the capturer naming one is not a privilege.
    pub agent: Option<String>,
}

/// The chat turn a [`Trigger`] answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ChatContext {
    /// The page-bound group (`page-chat:v1:<sha256(owner)>:<page_id>`).
    pub chat_group_id: String,
    /// The person's turn this run answers.
    pub user_msg_id: String,
    /// Pages the person pinned as context, at most [`ChatContext::MAX_FOCUS`].
    pub focus: Vec<String>,
    /// Who asked: the server-stamped `provenance.captured_by`, when they
    /// captured the event as themselves (no `captured_via`) or a chat bridge
    /// relayed their turn (`captured_via: bridge:<channel>`, which only a
    /// gateway-restricted bridge token produces). The run executes as this
    /// subject; `None` makes the chat run refuse rather than answer with
    /// anyone else's rights — a turn captured via a runner or agent is not a
    /// person's question.
    pub asker: Option<String>,
    /// The groups the asker's turn token held, from the server-stamped
    /// `provenance.captured_groups` (#830: the gateway resolved them from the
    /// group directories when it minted a chat bridge's turn). Read only on a
    /// bridge-relayed turn; the run's token carries exactly these, so the
    /// answer reads what the person may read. Empty otherwise.
    pub asker_groups: Vec<String>,
    /// When the runner received the turn, for the time-to-answer metric.
    pub received_at: std::time::Instant,
}

impl ChatContext {
    /// The focus set is capped; later ids are dropped.
    pub const MAX_FOCUS: usize = 10;

    fn from_provenance(provenance: &serde_json::Value) -> Option<Self> {
        let text = |k: &str| {
            provenance
                .get(k)
                .and_then(|v| v.as_str())
                .filter(|s| !s.is_empty())
        };
        let chat_group_id = text("chat_group_id").filter(|g| g.starts_with("page-chat:"))?;
        let user_msg_id = text("user_msg_id")?;
        let focus = provenance
            .get("focus")
            .and_then(|v| v.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|v| v.as_str())
                    .filter(|s| !s.is_empty())
                    .take(Self::MAX_FOCUS)
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
        let asker = captured_by(provenance)
            .filter(|_| captured_via(provenance).is_none_or(escurel_types::bridge::is_bridge_via))
            .map(str::to_owned);
        let asker_groups =
            if captured_via(provenance).is_some_and(escurel_types::bridge::is_bridge_via) {
                provenance
                    .get(escurel_types::bridge::CAPTURED_GROUPS_FIELD)
                    .and_then(|v| v.as_array())
                    .map(|a| {
                        a.iter()
                            .filter_map(|v| v.as_str())
                            .filter(|g| escurel_types::chat_channel::is_assignable_group(g))
                            .map(str::to_owned)
                            .collect()
                    })
                    .unwrap_or_default()
            } else {
                Vec::new()
            };
        Some(Self {
            chat_group_id: chat_group_id.to_owned(),
            user_msg_id: user_msg_id.to_owned(),
            focus,
            asker,
            asker_groups,
            received_at: std::time::Instant::now(),
        })
    }

    /// The ledger's dedup key for this turn, stored where a content hash
    /// goes: one run per `(chat_group_id, user_msg_id)` (FR-T2), while two
    /// turns with the same words are two runs (FR-T3).
    #[must_use]
    pub fn turn_key(&self) -> String {
        use sha2::{Digest, Sha256};
        let mut hasher = Sha256::new();
        for field in [self.chat_group_id.as_str(), self.user_msg_id.as_str()] {
            hasher.update(field.len().to_le_bytes());
            hasher.update(field.as_bytes());
        }
        format!("chat:{:x}", hasher.finalize())
    }
}

impl Trigger {
    /// Normalise an inbound webhook [`Event`] (plus the resolved
    /// `tenant`) into a `Trigger`.
    ///
    /// Field mapping: `event_id`/`label_skill` copy across; the wire's
    /// empty-string `instance_page_id` becomes `None` (an unassigned
    /// inbox event), a non-empty one becomes `Some`.
    ///
    /// Lineage: a webhook-origin event is its own root at depth 0. A
    /// **cascaded** event carries the runner's lineage in its
    /// `provenance.runner` JSON (stamped by the cascade emitter, #156);
    /// when present it is read back here so `root_event_id` stays stable
    /// across the chain and `depth`/`lineage_path` extend to this hop —
    /// the cascaded event re-enters the exact same pipeline as a deeper
    /// hop, never a fresh root.
    pub fn from_event(event: &Event, tenant: impl Into<String>) -> Self {
        Self::from_event_core(event, tenant, None)
    }

    /// Like [`Self::from_event`] but **gates the cascade lineage** (runner-
    /// lineage-forge fix): the `provenance.runner` block is trusted for loop
    /// control (depth cap, per-root budget, cycle check) only when the event was
    /// captured by `trusted_subject` — the runner's OWN identity, i.e. a genuine
    /// runner-emitted hop. Any other event (a caller's `capture_event`, which
    /// may carry a forged `runner` block) is treated as a fresh depth-0 root, so
    /// a caller cannot spoof a shallow depth, a chosen root, or an instance path.
    /// The forged block is still stored on the event; it just isn't trusted here.
    pub fn from_event_gated(
        event: &Event,
        tenant: impl Into<String>,
        trusted_subject: &str,
    ) -> Self {
        Self::from_event_core(event, tenant, Some(trusted_subject))
    }

    fn from_event_core(
        event: &Event,
        tenant: impl Into<String>,
        trusted_subject: Option<&str>,
    ) -> Self {
        let manual = ManualStart::from_provenance(&event.provenance);
        let instance_page_id = if event.instance_page_id.is_empty() {
            None
        } else {
            Some(event.instance_page_id.clone())
        };
        // Trust a parsed cascade lineage only when the source is trusted:
        // `None` = trust-all (a unit test, or a caller that constructed a known
        // event); `Some(subj)` = trust only if the server-stamped
        // `provenance.captured_by` is that subject (the runner's own).
        // A run now executes under a per-run agent identity (#510), so a
        // genuine hop is stamped `captured_by: agent:<skill>` with the
        // delegating runner in `captured_via` — both server-stamped. Either
        // one matching this runner is our own hop; the `agent:` prefix alone
        // proves nothing (a caller can name themselves anything).
        let trust_lineage = match trusted_subject {
            None => true,
            Some(subj) => {
                captured_by(&event.provenance) == Some(subj)
                    || captured_via(&event.provenance) == Some(subj)
            }
        };
        let trust_plan_approval =
            event.provenance["manual"]["approved_plan_lineage_verified"].as_bool() == Some(true)
                && event.provenance["manual"]["approved_plan_root_event_id"]
                    .as_str()
                    .filter(|s| !s.is_empty())
                    .is_some_and(|r| {
                        r == event.provenance["runner"]["root_event_id"]
                            .as_str()
                            .unwrap_or("")
                    });
        let lineage = if trust_lineage {
            lineage_from_provenance(&event.provenance, &event.event_id)
                .unwrap_or_else(|| Lineage::root(event.event_id.clone()))
        } else if trust_plan_approval {
            lineage_from_provenance(&event.provenance, &event.event_id)
                .map(|mut l| {
                    // A human approval starts a fresh depth-0 execution attached to the
                    // plan's thread, never tripping cascade depth caps or same-page cycles.
                    l.depth = 0;
                    l.lineage_path = vec![event.event_id.clone()];
                    l.instance_path = Vec::new();
                    l
                })
                .unwrap_or_else(|| Lineage::root(event.event_id.clone()))
        } else {
            Lineage::root(event.event_id.clone())
        };
        let workflow = WorkflowProvenance::from_provenance(&event.provenance);
        let chat = ChatContext::from_provenance(&event.provenance);
        Self {
            tenant: tenant.into(),
            event_id: event.event_id.clone(),
            label_skill: event.label_skill.clone(),
            instance_page_id,
            lineage,
            workflow,
            manual,
            content_hash: Some(match &chat {
                Some(turn) => turn.turn_key(),
                None => content_hash(event),
            }),
            is_system: event.kind == "system",
            chat,
            agent: requested_agent(&event.provenance),
        }
    }
}

/// The agent an event's `provenance.agent` asks for.
fn requested_agent(provenance: &serde_json::Value) -> Option<String> {
    let raw = provenance.get("agent")?;
    escurel_types::agent_profile::agent_link_id(Some(raw)).or_else(|| {
        raw.as_str()
            .map(str::trim)
            .filter(|s| escurel_types::agent_profile::is_valid_agent_id(s))
            .map(str::to_owned)
    })
}

/// The server-stamped `provenance.captured_by` — the verified subject that
/// captured the event, or `None` on an unauthenticated/legacy event.
fn captured_by(provenance: &serde_json::Value) -> Option<&str> {
    provenance.get("captured_by").and_then(|v| v.as_str())
}

/// The server-stamped `provenance.captured_via` — the principal the capturing
/// subject was acting FOR (#510), i.e. the runner behind a per-run agent
/// token. `None` on an undelegated or legacy event.
fn captured_via(provenance: &serde_json::Value) -> Option<&str> {
    provenance.get("captured_via").and_then(|v| v.as_str())
}

/// Hash what the event says: skill, title, body.
///
/// Deliberately NOT the whole record. `event_id`, timestamps and provenance
/// differ between two captures of the same thread — hashing them would make
/// every event unique and the dedup inert. An explicit `request_id` on a
/// targeted event does distinguish separate requests.
#[must_use]
pub fn content_hash(event: &Event) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    // Length-delimited so ("a", "bc") and ("ab", "c") cannot collide.
    for field in [
        event.label_skill.as_str(),
        event.title.as_str(),
        event.body.as_str(),
    ] {
        hasher.update(field.len().to_le_bytes());
        hasher.update(field.as_bytes());
    }
    // A named request represents separate user intent even when its wording repeats.
    if !event.instance_page_id.is_empty()
        && let Some(request_id) = event.provenance.get("request_id").and_then(|v| v.as_str())
    {
        hasher.update(request_id.len().to_le_bytes());
        hasher.update(request_id.as_bytes());
    }
    format!("sha256:{:x}", hasher.finalize())
}

/// Read this hop's [`Lineage`] back out of a cascaded event's
/// `provenance.runner` object (the carrier the cascade emitter, #156,
/// stamped). The emitted event's `provenance.runner` already describes
/// *this* hop (its `depth`, the `root_event_id`, and a `lineage_path`
/// ending at this event), so we read those fields straight through.
///
/// Returns `None` when the event carries no `provenance.runner` (a
/// webhook-origin event) so the caller falls back to a depth-0 root.
///
/// SECURITY — runner-lineage-forge (async-ops, dedicated-review item). These
/// fields drive LOOP CONTROL (admit's depth cap, per-root budget, cycle check)
/// and are authoritative only on a RUNNER-emitted hop. A non-admin CALLER can
/// also `capture_event` a `provenance.runner` block — the 2c-ii guard narrowly
/// blocks only `provenance.workflow`, and `caller_supplied_captured_by_is_overwritten`
/// deliberately preserves a caller's `runner` block as stored data — so a forged
/// block could claim depth 0 to slip the depth cap, a chosen `root_event_id` to
/// evade/exhaust a root's budget, or a crafted `instance_path` to defeat the
/// cycle check. The reconciled fix (NOT landed here): trust this block for loop
/// control only when the event's server-stamped `provenance.captured_by` is the
/// runner's OWN identity, treating every other event as a fresh root, while
/// still storing the caller's block unchanged. Left for a dedicated review
/// because it needs the runner's authoritative identity (which differs between
/// static-token and minted modes) and a naive "reset to root" would make the
/// runner distrust its own static-mode cascades.
fn lineage_from_provenance(provenance: &serde_json::Value, event_id: &str) -> Option<Lineage> {
    let runner = provenance.get("runner")?.as_object()?;
    let root_event_id = runner.get("root_event_id")?.as_str()?.to_owned();
    let depth = u32::try_from(runner.get("depth")?.as_u64()?).ok()?;
    let lineage_path = runner
        .get("lineage_path")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect::<Vec<_>>()
        })
        .filter(|p| !p.is_empty())
        .unwrap_or_else(|| vec![event_id.to_owned()]);
    let instance_path = runner
        .get("instance_path")
        .and_then(|v| v.as_array())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    // The cascade-wide trace id (#158): carried forward so every hop continues
    // the same OTel trace. Absent on a legacy event → the runner mints one.
    let trace_id = runner
        .get("trace_id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    // The run that emitted this hop (workbench backend P1): a run event
    // names it so a lineage tree can hang the hop off its parent run.
    let parent_run_id = runner
        .get("parent_run_id")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    Some(Lineage {
        root_event_id,
        depth,
        lineage_path,
        instance_path,
        trace_id,
        parent_run_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_event() -> Event {
        Event {
            event_id: "01ABCDEF".to_owned(),
            source: "gcal".to_owned(),
            mime: "text/plain".to_owned(),
            label_skill: "note".to_owned(),
            title: "x".to_owned(),
            body: "y".to_owned(),
            status: "inbox".to_owned(),
            ..Event::default()
        }
    }

    #[test]
    fn distinct_named_requests_have_distinct_content_identity() {
        let mut first = sample_event();
        first.instance_page_id = "markdown/instances/note/a.md".to_owned();
        first.provenance = serde_json::json!({"request_id": "first"});
        let mut second = first.clone();
        second.event_id = "second-event".to_owned();
        second.provenance = serde_json::json!({"request_id": "second"});
        assert_ne!(content_hash(&first), content_hash(&second));
        let mut unnamed = sample_event();
        let baseline = content_hash(&unnamed);
        unnamed.event_id = "different-event".to_owned();
        assert_eq!(baseline, content_hash(&unnamed));
    }

    #[test]
    fn from_event_maps_core_fields() {
        let event = sample_event();
        let trigger = Trigger::from_event(&event, "tenant-a");
        assert_eq!(trigger.tenant, "tenant-a");
        assert_eq!(trigger.event_id, "01ABCDEF");
        assert_eq!(trigger.label_skill, "note");
    }

    #[test]
    fn a_system_event_is_flagged_so_the_gate_can_drop_it() {
        // `kind: system` is bookkeeping about a run (`run-started`, a review
        // transition, runner health). The gateway hides it from the inbox the
        // poller reads, but the webhook path hands the runner the raw event —
        // so the trigger must carry the flag for the gate to refuse it.
        let mut event = sample_event();
        event.kind = "system".to_owned();
        assert!(Trigger::from_event(&event, "tenant-a").is_system);
        assert!(!Trigger::from_event(&sample_event(), "tenant-a").is_system);
    }

    #[test]
    fn an_agent_request_is_read_from_provenance_as_a_link_or_an_id() {
        for (raw, want) in [
            (serde_json::json!("[[agent::scribe]]"), Some("scribe")),
            (serde_json::json!([["agent::scribe"]]), Some("scribe")),
            (serde_json::json!("scribe"), Some("scribe")),
            (serde_json::json!("../x"), None),
            (serde_json::json!(7), None),
        ] {
            let mut event = sample_event();
            event.provenance = serde_json::json!({ "agent": raw });
            assert_eq!(
                Trigger::from_event(&event, "t").agent.as_deref(),
                want,
                "{raw}"
            );
        }
        assert_eq!(Trigger::from_event(&sample_event(), "t").agent, None);
    }

    #[test]
    fn a_chat_turn_relayed_by_a_bridge_has_its_asker_and_one_via_a_runner_does_not() {
        let asker = |via: Option<&str>| {
            let mut event = sample_event();
            event.provenance = serde_json::json!({
                "chat_group_id": "page-chat:v1:abc:markdown/instances/conversation/x.md",
                "user_msg_id": "m-1", "captured_by": "user:alice",
            });
            if let Some(v) = via {
                event.provenance["captured_via"] = serde_json::json!(v);
            }
            Trigger::from_event(&event, "t").chat.and_then(|c| c.asker)
        };
        assert_eq!(asker(None).as_deref(), Some("user:alice"));
        assert_eq!(asker(Some("bridge:msteams")).as_deref(), Some("user:alice"));
        assert_eq!(asker(Some("escurel-runner")), None);
        assert_eq!(asker(Some("bridge:Not A Channel")), None);
    }

    /// The gateway's `captured_groups` (#830) ride into the run only on a
    /// bridge-relayed turn, and never as a reserved name.
    #[test]
    fn a_bridge_turns_captured_groups_reach_the_chat_run_and_nothing_else_does() {
        let groups = |via: Option<&str>| {
            let mut event = sample_event();
            event.provenance = serde_json::json!({
                "chat_group_id": "page-chat:v1:abc:markdown/instances/conversation/x.md",
                "user_msg_id": "m-1", "captured_by": "user:alice",
                "captured_groups": ["sales", "admin", "escurel:admin"],
            });
            if let Some(v) = via {
                event.provenance["captured_via"] = serde_json::json!(v);
            }
            Trigger::from_event(&event, "t")
                .chat
                .map(|c| c.asker_groups)
                .unwrap_or_default()
        };
        assert_eq!(groups(Some("bridge:msteams")), ["sales"]);
        assert!(
            groups(None).is_empty(),
            "a person's own capture carries no groups here"
        );
        assert!(groups(Some("escurel-runner")).is_empty());
    }

    #[test]
    fn empty_instance_page_id_normalises_to_none() {
        let event = sample_event();
        assert!(event.instance_page_id.is_empty());
        let trigger = Trigger::from_event(&event, "tenant-a");
        assert_eq!(trigger.instance_page_id, None);
    }

    #[test]
    fn nonempty_instance_page_id_normalises_to_some() {
        let mut event = sample_event();
        event.instance_page_id = "inst-42".to_owned();
        let trigger = Trigger::from_event(&event, "tenant-a");
        assert_eq!(trigger.instance_page_id, Some("inst-42".to_owned()));
    }

    #[test]
    fn webhook_origin_lineage_is_root_at_depth_zero() {
        let event = sample_event();
        let trigger = Trigger::from_event(&event, "tenant-a");
        assert_eq!(trigger.lineage.root_event_id, "01ABCDEF");
        assert_eq!(trigger.lineage.depth, 0);
        assert_eq!(trigger.lineage.lineage_path, vec!["01ABCDEF".to_owned()]);
    }

    #[test]
    fn a_forged_caller_lineage_is_gated_to_a_fresh_root() {
        // A deep lineage forged on an event captured by a NON-runner subject.
        let mut event = sample_event();
        event.provenance = serde_json::json!({
            "captured_by": "alice",
            "runner": {
                "root_event_id": "forged-root",
                "depth": 3,
                "lineage_path": ["a", "b", "c"],
                "instance_path": ["victim-instance"]
            }
        });

        // Gated to the runner's OWN subject: the forged block is NOT trusted —
        // the event becomes a fresh depth-0 root (so a caller cannot slip the
        // depth cap, evade a root's budget, or defeat the cycle check).
        let gated = Trigger::from_event_gated(&event, "acme", "escurel-runner");
        assert_eq!(gated.lineage.depth, 0, "forged depth is ignored");
        assert_eq!(gated.lineage.root_event_id, event.event_id);
        assert_eq!(gated.lineage.instance_path, Vec::<String>::new());

        // A GENUINE runner-emitted hop (captured_by == the runner) is trusted.
        let mut mine = event.clone();
        mine.provenance["captured_by"] = serde_json::json!("escurel-runner");
        let trusted = Trigger::from_event_gated(&mine, "acme", "escurel-runner");
        assert_eq!(
            trusted.lineage.depth, 3,
            "the runner's own lineage is trusted"
        );
        assert_eq!(trusted.lineage.root_event_id, "forged-root");

        // Trust-all (`from_event`) preserves the block — test/legacy behaviour.
        assert_eq!(Trigger::from_event(&event, "acme").lineage.depth, 3);
    }

    #[test]
    fn a_gateway_verified_plan_approval_keeps_root_and_parent_run_with_depth_zero() {
        let mut event = sample_event();
        event.provenance = serde_json::json!({
            "captured_by": "alice",
            "manual": {
                "mode": "run",
                "approved_plan_run_id": "PLAN_RUN_1",
                "approved_plan_root_event_id": "PLAN_ROOT",
                "approved_plan_lineage_verified": true
            },
            "runner": {
                "root_event_id": "PLAN_ROOT",
                "parent_run_id": "PLAN_RUN_1",
                "depth": 4,
                "lineage_path": ["PLAN_ROOT", "h1"],
                "instance_path": ["markdown/instances/note/a.md"],
                "trace_id": "0123456789abcdef0123456789abcdef"
            }
        });
        let gated = Trigger::from_event_gated(&event, "acme", "escurel-runner");
        assert_eq!(gated.lineage.root_event_id, "PLAN_ROOT");
        assert_eq!(gated.lineage.parent_run_id.as_deref(), Some("PLAN_RUN_1"));
        assert_eq!(
            gated.lineage.trace_id.as_deref(),
            Some("0123456789abcdef0123456789abcdef")
        );
        assert_eq!(gated.lineage.depth, 0, "approval must not inherit depth");
        assert!(
            gated.lineage.instance_path.is_empty(),
            "approval must not trip same-page cycle check"
        );
        assert_eq!(gated.lineage.lineage_path, vec![event.event_id.clone()]);

        // Unverified forged claim is still gated to a fresh root.
        let mut forged = event.clone();
        forged.provenance["manual"]["approved_plan_lineage_verified"] = serde_json::json!(false);
        let gated_forged = Trigger::from_event_gated(&forged, "acme", "escurel-runner");
        assert_eq!(gated_forged.lineage.root_event_id, forged.event_id);
        assert!(gated_forged.lineage.parent_run_id.is_none());

        // Mismatched root is also rejected.
        let mut mismatch = event;
        mismatch.provenance["manual"]["approved_plan_root_event_id"] =
            serde_json::json!("OTHER_ROOT");
        let gated_mismatch = Trigger::from_event_gated(&mismatch, "acme", "escurel-runner");
        assert_eq!(gated_mismatch.lineage.root_event_id, mismatch.event_id);
        assert!(gated_mismatch.lineage.parent_run_id.is_none());
    }

    #[test]
    fn a_gateway_stamped_capture_is_admitted_on_a_fresh_target_and_a_cycle_on_a_revisited_one() {
        // #882: the gateway writes a per-run capture's block from the run's `run-started` (depth = the run's + 1,
        // instance_path = the run's + the run's target). Admission then sees the run's real depth and history.
        let fresh_provenance = || {
            serde_json::json!({
                "captured_by": "agent:note",
                "captured_via": "escurel-runner",
                "runner": { "root_event_id": "ROOT0", "depth": 3, "lineage_path": ["ROOT0"], "instance_path": [] }
            })
        };
        let stamped = |target: &str| {
            let mut event = sample_event();
            event.instance_page_id = target.to_owned();
            event.provenance = serde_json::json!({
                "captured_by": "agent:note",
                "captured_via": "escurel-runner",
                "runner": {
                    "root_event_id": "ROOT0", "depth": 3, "lineage_path": ["ROOT0", "h1", "h2", "h3"],
                    "instance_path": ["markdown/instances/note/a.md", "markdown/instances/note/c.md"]
                }
            });
            Trigger::from_event_gated(&event, "acme", "escurel-runner")
        };
        let ledger = crate::Ledger::open_in_memory().expect("ledger");
        let limits = crate::LoopLimits {
            max_depth: 8,
            max_runs_per_root: 100,
        };
        let fresh = stamped("markdown/instances/note/d.md");
        assert_eq!(fresh.lineage.depth, 3);
        assert_eq!(fresh.lineage.root_event_id, "ROOT0");
        assert_eq!(
            crate::admit(&fresh, &limits, &ledger).expect("admit"),
            crate::Admission::Admit
        );
        let revisited = stamped("markdown/instances/note/a.md");
        assert_eq!(
            crate::admit(&revisited, &limits, &ledger).expect("admit"),
            crate::Admission::DeadLetter(crate::DeadLetterReason::Cycle)
        );
        // The per-root budget counts the run's root, not the capture's own id.
        let spent = crate::Ledger::open_in_memory().expect("ledger");
        for n in 0..3 {
            let mut prior = sample_event();
            prior.event_id = format!("prior-{n}");
            prior.provenance = fresh_provenance();
            let _ = spent
                .begin_run(&Trigger::from_event_gated(&prior, "acme", "escurel-runner"))
                .expect("begin");
        }
        let tight = crate::LoopLimits {
            max_depth: 8,
            max_runs_per_root: 2,
        };
        assert_eq!(
            crate::admit(&fresh, &tight, &spent).expect("admit"),
            crate::Admission::DeadLetter(crate::DeadLetterReason::BudgetExceeded)
        );
        let deep = crate::LoopLimits {
            max_depth: 2,
            max_runs_per_root: 100,
        };
        assert_eq!(
            crate::admit(&fresh, &deep, &ledger).expect("admit"),
            crate::Admission::DeadLetter(crate::DeadLetterReason::DepthExceeded)
        );
    }

    #[test]
    fn a_hop_emitted_by_a_delegated_agent_is_still_the_runners_own_lineage() {
        // #510: a run now captures its cascade hops as `agent:<skill>`, not as
        // the runner. The forge guard keys on the server-stamped identity, so
        // without reading the delegation chain every cascade would be gated
        // back to depth 0 — the loop controls (depth cap, per-root budget,
        // cycle check) would stop seeing the cascade they exist to bound.
        let mut event = sample_event();
        event.provenance = serde_json::json!({
            "captured_by": "agent:crm-hygiene",
            "captured_via": "escurel-runner",
            "runner": {
                "root_event_id": "ROOT0",
                "depth": 2,
                "lineage_path": ["ROOT0", "h1"],
                "instance_path": ["markdown/instances/customer/globex.md"]
            }
        });
        let trusted = Trigger::from_event_gated(&event, "acme", "escurel-runner");
        assert_eq!(
            trusted.lineage.depth, 2,
            "a hop the runner delegated is the runner's own lineage"
        );
        assert_eq!(trusted.lineage.root_event_id, "ROOT0");

        // The chain is what earns the trust, not the `agent:` prefix: an agent
        // acting for SOMEBODY ELSE is a stranger to this runner.
        let mut theirs = event.clone();
        theirs.provenance["captured_via"] = serde_json::json!("some-other-runner");
        let gated = Trigger::from_event_gated(&theirs, "acme", "escurel-runner");
        assert_eq!(gated.lineage.depth, 0, "another runner's hop is not ours");

        // And a caller who simply names themselves `agent:` is still a caller.
        let mut forged = event.clone();
        forged.provenance = serde_json::json!({
            "captured_by": "agent:crm-hygiene",
            "runner": { "root_event_id": "forged", "depth": 3, "lineage_path": ["a"] }
        });
        let gated = Trigger::from_event_gated(&forged, "acme", "escurel-runner");
        assert_eq!(
            gated.lineage.depth, 0,
            "no server-stamped chain, no trust — the prefix proves nothing"
        );
    }

    #[test]
    fn workflow_step_event_reads_workflow_block_back() {
        // A workflow step event carries `provenance.workflow` describing the
        // step: its run, plan skill, phase, deterministic step id, and (for a
        // barrier step) the barrier + the item it fans out over. The trigger
        // exposes it so the dispatch loop can route to the reducer.
        let mut event = sample_event();
        event.event_id = "01HSTEPKEY".to_owned();
        event.label_skill = "verify-vote".to_owned();
        event.provenance = serde_json::json!({
            "workflow": {
                "run": "markdown/instances/workflow-run/r1.md",
                "wf_skill": "deep-research",
                "phase": "verify",
                "step": "01HSTEPKEY",
                "barrier": "verify",
                "over": "[[claim::c12]]",
            },
            "runner": { "root_event_id": "ROOT0", "depth": 2, "lineage_path": ["ROOT0", "01HSTEPKEY"] },
        });
        let trigger = Trigger::from_event(&event, "acme");
        let wf = trigger.workflow.expect("workflow block present");
        assert_eq!(wf.run, "markdown/instances/workflow-run/r1.md");
        assert_eq!(wf.wf_skill, "deep-research");
        assert_eq!(wf.phase, "verify");
        assert_eq!(wf.barrier, "verify");
        assert_eq!(wf.over, "[[claim::c12]]");
        // The runner lineage still parses alongside the workflow block.
        assert_eq!(trigger.lineage.root_event_id, "ROOT0");
        assert_eq!(trigger.lineage.depth, 2);
    }

    #[test]
    fn non_workflow_event_has_no_workflow_block() {
        let trigger = Trigger::from_event(&sample_event(), "acme");
        assert_eq!(trigger.workflow, None);
    }

    #[test]
    fn cascaded_event_reads_lineage_back_from_provenance() {
        // A cascaded event carries `provenance.runner` describing this
        // hop: depth 1, the stable root, and a path root → this event.
        let mut event = sample_event();
        event.event_id = "HOP1".to_owned();
        event.provenance = serde_json::json!({
            "runner": {
                "root_event_id": "ROOT0",
                "parent_event_id": "ROOT0",
                "depth": 1,
                "lineage_path": ["ROOT0", "HOP1"],
                "instance_path": ["markdown/instances/beta/b1.md"],
            }
        });
        let trigger = Trigger::from_event(&event, "tenant-a");
        // depth increments down the chain; root stays stable.
        assert_eq!(trigger.lineage.depth, 1);
        assert_eq!(trigger.lineage.root_event_id, "ROOT0");
        assert_eq!(
            trigger.lineage.lineage_path,
            vec!["ROOT0".to_owned(), "HOP1".to_owned()]
        );
        // The instance chain is read back so cycle detection can spot a
        // re-visited instance (#157).
        assert_eq!(
            trigger.lineage.instance_path,
            vec!["markdown/instances/beta/b1.md".to_owned()]
        );
    }

    #[test]
    fn non_runner_provenance_is_treated_as_a_root() {
        // Provenance without a `runner` object (e.g. an external
        // integration's metadata) must not be mistaken for a cascade.
        let mut event = sample_event();
        event.provenance = serde_json::json!({ "source_system": "gcal" });
        let trigger = Trigger::from_event(&event, "tenant-a");
        assert_eq!(trigger.lineage.depth, 0);
        assert_eq!(trigger.lineage.root_event_id, "01ABCDEF");
    }

    #[test]
    fn manual_start_parses_and_serializes_model_and_thinking() {
        use escurel_types::runtime::ThinkingLevel;
        let prov = serde_json::json!({
            "manual": {
                "mode": "plan",
                "harness": "claude",
                "model": "opus",
                "thinking": "max",
                "requested_by": "alice"
            }
        });
        let m = ManualStart::from_provenance(&prov).expect("manual start");
        assert_eq!(m.mode, "plan");
        assert_eq!(m.harness.as_deref(), Some("claude"));
        assert_eq!(m.model.as_deref(), Some("opus"));
        assert_eq!(m.thinking, Some(ThinkingLevel::Max));
        let v = m.to_value();
        assert_eq!(v["model"], "opus");
        assert_eq!(v["thinking"], "max");
    }
}

/// A manual start's asks (workbench backend P2-5), read from
/// `provenance.manual`. The gateway validated `mode` and wrote
/// `requested_by` from the token; the runner honours `harness` only within
/// its allow-list and `mode: plan` only on a harness that can plan.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManualStart {
    /// The harness the requester asked for, if any.
    pub harness: Option<String>,
    /// The model the requester asked for, if any (honoured within `ESCUREL_RUNNER_MODEL_ALLOW`).
    pub model: Option<String>,
    /// The thinking level the requester asked for, if any.
    pub thinking: Option<escurel_types::runtime::ThinkingLevel>,
    /// `run` (the default) or `plan`.
    pub mode: String,
    /// Who asked — the token's subject, server-stamped.
    pub requested_by: Option<String>,
    /// For an approval: the plan-mode run whose plan this run executes.
    pub approved_plan_run_id: Option<String>,
}

impl ManualStart {
    /// `None` unless `provenance.manual` is an object.
    #[must_use]
    pub fn from_provenance(provenance: &serde_json::Value) -> Option<Self> {
        let m = provenance.get("manual")?.as_object()?;
        let text = |k: &str| {
            m.get(k)
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        Some(Self {
            harness: text("harness"),
            model: text("model"),
            thinking: m
                .get("thinking")
                .and_then(|v| v.as_str())
                .and_then(escurel_types::runtime::ThinkingLevel::parse),
            mode: text("mode").unwrap_or_else(|| "run".to_owned()),
            requested_by: text("requested_by"),
            approved_plan_run_id: text("approved_plan_run_id"),
        })
    }

    /// The block as the run's own events carry it.
    #[must_use]
    pub fn to_value(&self) -> serde_json::Value {
        let mut v = serde_json::json!({ "mode": self.mode });
        if let Some(h) = &self.harness {
            v["harness"] = serde_json::json!(h);
        }
        if let Some(m) = &self.model {
            v["model"] = serde_json::json!(m);
        }
        if let Some(t) = self.thinking {
            v["thinking"] = serde_json::json!(t.as_str());
        }
        if let Some(r) = &self.requested_by {
            v["requested_by"] = serde_json::json!(r);
        }
        if let Some(a) = &self.approved_plan_run_id {
            v["approved_plan_run_id"] = serde_json::json!(a);
        }
        v
    }
}
