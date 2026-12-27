//! The cascade emitter — the "change → event" bridge (#156).
//!
//! Lifecycle: after the reconciler (#155) **confirms** a successful write
//! (the triggering event is `processed` and an instance's version advanced),
//! the runner decides whether that change is worth announcing as a follow-on
//! event. `update_page` itself emits no event, so the *runner* — not the
//! server — bridges a confirmed write into a new `capture_event`, tagged with
//! cascade lineage in the existing `provenance` JSON (no schema migration).
//!
//! ## When a write cascades
//!
//! Only a **genuine cross-skill confirmed change** cascades: the produced
//! instance's skill must differ from the triggering event's own
//! `label_skill`. The common single-stage case — an event of skill `X` folded
//! into an `X` instance — is *not* a cascade target, so it never spuriously
//! emits. A meeting event folded into a `decision-record` instance *is*
//! cross-skill, so it cascades a `decision-record` event describing the
//! change. This structural gate (plus the confirmed-effect precondition) is
//! what bounds the chain: a converged hop that produces no cross-skill change
//! stops. The loop/cycle/budget controls proper are #157; this module only
//! emits + tags + lets the event re-enter the same pipeline.
//!
//! ## The lineage carrier
//!
//! The emitted event's `provenance.runner` object carries:
//!
//! ```json
//! { "root_event_id", "parent_event_id", "parent_run_id", "depth",
//!   "lineage_path": [...], "cause", "changed_instance", "changed_version" }
//! ```
//!
//! `depth` = parent depth + 1; `root_event_id` stays the chain's original
//! event; `lineage_path` is the parent's path with this hop's event appended.
//! When the cascaded event is later seen by the runner,
//! [`crate::Trigger::from_event`] reads `provenance.runner` back so the next
//! hop continues the same lineage.

use escurel_client::{CaptureEventRequest, Client, ExpandRequest, ResolveRequest};
use serde_json::json;

use crate::{ConfirmedEffect, Trigger};

/// The outcome of a cascade decision.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CascadeOutcome {
    /// A follow-on event was emitted; carries its new `event_id`.
    Emitted {
        /// The id of the newly captured cascaded event.
        event_id: String,
        /// The skill label the cascaded event was tagged with (the
        /// produced instance's skill).
        label_skill: String,
    },
    /// No cascade: the confirmed write was not a cross-skill change (the
    /// produced instance's skill matched the event's own label), so there
    /// is no follow-on to announce.
    NotCrossSkill,
    /// No cascade: the parent skill's `actions:` does not list the produced
    /// skill (workbench backend P2-7).
    NotAllowed {
        /// The skill that was written to and not fanned out to.
        produced_skill: String,
    },
    /// No cascade: the next hop would exceed the parent skill's
    /// `cascade.max_depth` (P2-7).
    DepthCapped {
        /// The declared cap.
        max_depth: u32,
    },
}

/// What a skill page declares for the runner (workbench backend P2-7):
/// the adapter it asks for, the skills it may fan out to, where its
/// cross-skill writes cascade, and how deep.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SkillContract {
    /// Captured from the same expansion as the execution settings. Private to the runner ledger.
    pub instructions: Option<crate::SkillInstructions>,
    pub harness: Option<String>,
    /// `model:` — the model this skill's runs use instead of the runner's
    /// own, within `ESCUREL_RUNNER_MODEL_ALLOW`.
    pub model: Option<String>,
    /// `thinking:` — the canonical thinking level this skill's runs ask for.
    #[serde(default)]
    pub thinking: Option<escurel_types::runtime::ThinkingLevel>,
    /// Empty = undeclared = no restriction.
    pub actions: Vec<String>,
    /// `cascade.target`, or the older flat `cascade_target`.
    pub cascade_target: Option<String>,
    /// `cascade.max_depth`.
    pub max_depth: Option<u32>,
    /// The groups the skill's `acl:` block grants `create` / `update` to —
    /// what a NARROWED per-run agent token carries (P3-6). Empty when the
    /// skill declares no write grant (then a narrowed agent can write
    /// nothing: the tenant default is admin-only).
    pub write_groups: Vec<String>,
    /// `agent: "[[escurel-agent::x]]"` — the agent profile this skill's runs default
    /// to (#823). A key that is present but names no agent is kept as
    /// `Some("")`, which resolves to nothing and refuses the run: a malformed
    /// default must not read as "no agent" and run with a broader token.
    pub agent: Option<String>,
}

/// Read a skill's contract off its page; `None` when there is no such page
/// (the caller treats that as "nothing declared").
///
/// # Errors
/// When the page could not be READ (transport, gateway or auth failure).
/// Callers must not read that as "nothing declared": a skill's contract names
/// its default agent and its write groups, so a guess fails open.
/// The cascade allow-list a skill's `actions:` declares: the `event` skill of every
/// `kind: event` object (Peacock's form). `kind: prompt` entries are chat turns and restrict
/// nothing; no actions at all means no restriction (an empty list).
fn event_skills(fm: &serde_json::Value) -> Vec<String> {
    fm.get("actions")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter(|e| e.get("kind").and_then(|k| k.as_str()) == Some("event"))
                .filter_map(|e| e.get("event").and_then(|v| v.as_str()))
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

pub async fn skill_contract(
    client: &Client,
    skill: &str,
) -> Result<Option<SkillContract>, escurel_client::Error> {
    let resolved = match client
        .resolve(ResolveRequest {
            wikilink: format!("[[{skill}]]"),
            ..Default::default()
        })
        .await
    {
        Ok(r) => r,
        // A label no wikilink can carry names no skill page.
        Err(escurel_client::Error::JsonRpc { code: -32602, .. }) => return Ok(None),
        Err(e) => return Err(e),
    };
    let Some(page) = resolved.page else {
        return Ok(None);
    };
    let expanded = client
        .expand(ExpandRequest {
            page_id: page.page_id.clone(),
            ..Default::default()
        })
        .await?;
    let fm = &expanded.frontmatter;
    let text = |v: Option<&serde_json::Value>| {
        v.and_then(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let cascade = fm.get("cascade").and_then(|v| v.as_object());
    let acl = fm.get("acl").and_then(|v| v.as_object());
    let mut write_groups: Vec<String> = Vec::new();
    for verb in ["create", "update"] {
        for g in acl
            .and_then(|a| a.get(verb))
            .and_then(|v| v.as_array())
            .into_iter()
            .flatten()
            .filter_map(|v| v.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            if !write_groups.iter().any(|w| w == g) {
                write_groups.push(g.to_owned());
            }
        }
    }
    Ok(Some(SkillContract {
        instructions: Some(crate::SkillInstructions::capture(&page.page_id, &expanded)),
        harness: text(fm.get("harness")),
        model: text(fm.get("model")),
        thinking: fm
            .get("thinking")
            .and_then(|v| v.as_str())
            .and_then(escurel_types::runtime::ThinkingLevel::parse),
        actions: event_skills(fm),
        cascade_target: text(cascade.and_then(|c| c.get("target")))
            .or_else(|| text(fm.get("cascade_target"))),
        max_depth: cascade
            .and_then(|c| c.get("max_depth"))
            .and_then(|v| v.as_u64())
            .map(|d| d.min(u64::from(u32::MAX)) as u32),
        write_groups,
        agent: fm
            .get("agent")
            .map(|v| escurel_types::agent_profile::agent_link_id(Some(v)).unwrap_or_default()),
    }))
}

/// The `cascade_target` value meaning "the instance this run just wrote".
///
/// A sentinel rather than a second frontmatter key: a skill declares ONE
/// routing rule, and two keys that could disagree is a way for a corpus to be
/// quietly self-contradictory.
pub const PRODUCED_SENTINEL: &str = "produced";

/// Errors raised while emitting a cascade.
#[derive(Debug, thiserror::Error)]
pub enum CascadeError {
    /// The follow-on `capture_event` call against `/mcp` failed.
    #[error("cascade capture_event failed: {0}")]
    Capture(#[source] escurel_client::Error),
    /// A skill page whose contract bounds the cascade (`actions:`,
    /// `max_depth`, `cascade_target`) could not be read: no cascade is emitted
    /// on a guess about its limits.
    #[error("cascade: skill contract unreadable: {0}")]
    Contract(#[source] escurel_client::Error),
}

/// Decide whether a confirmed write should cascade, and if so emit the
/// follow-on event tagged with lineage. Called by the dispatch loop right
/// after the reconciler returns a [`ConfirmedEffect`].
///
/// `parent_trigger` is the trigger this run just processed; `parent_run_id`
/// is this run's ledger id; `effect` is the reconciler's confirmed result
/// (the produced instance + its confirmed version).
///
/// Returns [`CascadeOutcome::NotCrossSkill`] (no emit) when the produced
/// instance's skill equals the parent event's label — the structural gate
/// that prevents a converged same-skill hop from looping.
pub async fn emit_cascade(
    client: &Client,
    parent_trigger: &Trigger,
    parent_run_id: &str,
    effect: &ConfirmedEffect,
) -> Result<CascadeOutcome, CascadeError> {
    emit_cascade_with_id(client, parent_trigger, parent_run_id, effect, None).await
}

/// [`emit_cascade`] with a caller-chosen `event_id` for the follow-on event
/// — the promotion bridge (P2-1) uses one per promoted draft so a retried
/// decision, a changeset's paired event or a restart cascades once:
/// `capture_event` is first-writer-wins on the id. `None` mints a fresh id,
/// which is right for the dispatch loop (one confirmed write, one cascade).
pub async fn emit_cascade_with_id(
    client: &Client,
    parent_trigger: &Trigger,
    parent_run_id: &str,
    effect: &ConfirmedEffect,
    event_id: Option<String>,
) -> Result<CascadeOutcome, CascadeError> {
    let produced_skill = match instance_skill(&effect.instance_page_id) {
        Some(skill) => skill,
        // Cannot derive the produced instance's skill from its page id —
        // treat as non-cascading rather than guess a label.
        None => return Ok(CascadeOutcome::NotCrossSkill),
    };

    // The gate: only a cross-skill confirmed change is a cascade target.
    if produced_skill == parent_trigger.label_skill {
        return Ok(CascadeOutcome::NotCrossSkill);
    }
    let depth = parent_trigger.lineage.depth + 1;
    // The parent skill's own contract (P2-7): which skills it may fan out
    // to, and how deep its chains go. Undeclared = the historical
    // behaviour (any cross-skill write cascades; the runner's global depth
    // cap is the only limit).
    let parent = skill_contract(client, &parent_trigger.label_skill)
        .await
        .map_err(CascadeError::Contract)?
        .unwrap_or_default();
    if !parent.actions.is_empty() && !parent.actions.iter().any(|a| a == &produced_skill) {
        return Ok(CascadeOutcome::NotAllowed { produced_skill });
    }
    if let Some(max_depth) = parent.max_depth
        && depth > max_depth
    {
        return Ok(CascadeOutcome::DepthCapped { max_depth });
    }

    let provenance = build_runner_provenance(parent_trigger, parent_run_id, effect);
    let title = format!("{produced_skill} updated by {}", parent_trigger.label_skill);
    let body = format!(
        "Instance {} was updated while processing {} event {} (root {}, depth {depth}).",
        effect.instance_page_id,
        parent_trigger.label_skill,
        parent_trigger.event_id,
        parent_trigger.lineage.root_event_id,
    );

    // Optional data-driven cascade target: when the produced skill declares a
    // `cascade_target` instance in its frontmatter, the follow-on event is
    // pre-flagged onto it so the next hop does real work (and may cascade
    // again). When absent, the event is emitted **unassigned** — a no-target
    // hop produces no cross-skill change, so the chain converges (the #156
    // behaviour). This keeps the cascade in-corpus and data-driven, never
    // hardcoded.
    let cascade_target = match skill_contract(client, &produced_skill)
        .await
        .map_err(CascadeError::Contract)?
        .and_then(|c| c.cascade_target)
    {
        // **`produced` — the instance this run just wrote.**
        //
        // A static page id cannot express the chain most corpora actually
        // want. `datazoo-loops` (#502) has 37 emails, 24 contacts and 5
        // customers, and its skills describe themselves as folding an event
        // "into the typed entities it concerns" — which contact that is
        // depends on the content. A static target on `contact` would send all
        // 24 contacts' follow-ons to one hard-coded page: a cascade that
        // fires, looks healthy, and files into the wrong record.
        //
        // The produced instance is already in hand, so the follow-on lands on
        // the page that changed and the NEXT skill's own procedure decides
        // what follows from it — the skill page as the contract, rather than
        // a routing table in frontmatter.
        Some(t) if t == PRODUCED_SENTINEL => effect.instance_page_id.clone(),
        Some(t) => t,
        // Absent stays unassigned, and that default is deliberate: a
        // no-target hop produces no cross-skill change, so the chain
        // converges (#156). Making `produced` the default instead would turn
        // every cross-skill write in every existing corpus into a chain.
        None => String::new(),
    };

    let event = client
        .capture_event(CaptureEventRequest {
            event_id: event_id.unwrap_or_default(),
            source: "runner-cascade".to_owned(),
            mime: "text/plain".to_owned(),
            label_skill: produced_skill.clone(),
            instance_page_id: cascade_target,
            title,
            body,
            provenance,
            ..Default::default()
        })
        .await
        .map_err(CascadeError::Capture)?;

    Ok(CascadeOutcome::Emitted {
        event_id: event.event_id,
        label_skill: produced_skill,
    })
}

/// Build the `provenance.runner` lineage object for a cascaded event:
/// `depth` = parent depth + 1, the stable `root_event_id`, and a
/// `lineage_path` that is the parent's path extended to (and including) the
/// parent event — so the emitted hop reads root → … → parent. The next
/// normalisation ([`crate::Trigger::from_event`]) reads this back to continue
/// the chain.
fn build_runner_provenance(
    parent_trigger: &Trigger,
    parent_run_id: &str,
    effect: &ConfirmedEffect,
) -> serde_json::Value {
    let parent_lineage = &parent_trigger.lineage;
    let depth = parent_lineage.depth + 1;
    let mut lineage_path = parent_lineage.lineage_path.clone();
    if lineage_path.last().map(String::as_str) != Some(parent_trigger.event_id.as_str()) {
        lineage_path.push(parent_trigger.event_id.clone());
    }
    // Extend the instance chain with the instance this hop's confirmed write
    // landed on (#157). The next hop's cycle check tests its candidate target
    // against this path; a re-visited instance closes a cycle.
    let mut instance_path = parent_lineage.instance_path.clone();
    if instance_path.last() != Some(&effect.instance_page_id) {
        instance_path.push(effect.instance_page_id.clone());
    }
    let mut runner = serde_json::Map::new();
    runner.insert("root_event_id".into(), json!(parent_lineage.root_event_id));
    runner.insert("parent_event_id".into(), json!(parent_trigger.event_id));
    runner.insert("parent_run_id".into(), json!(parent_run_id));
    runner.insert("depth".into(), json!(depth));
    runner.insert("lineage_path".into(), json!(lineage_path));
    runner.insert("instance_path".into(), json!(instance_path));
    runner.insert(
        "cause".into(),
        json!(format!("instance-updated:{}", parent_trigger.label_skill)),
    );
    runner.insert("changed_instance".into(), json!(effect.instance_page_id));
    runner.insert("changed_version".into(), json!(effect.version));
    // Carry the cascade-wide OTel trace id forward (#158) so the next hop's
    // root span continues the SAME trace. Present once the root hop minted it.
    if let Some(trace_id) = &parent_lineage.trace_id {
        runner.insert("trace_id".into(), json!(trace_id));
    }
    json!({ "runner": runner })
}

/// Derive an instance's skill from its page id.
///
/// **Two id shapes are in use and both are legitimate**, so both are parsed:
///
/// - `markdown/instances/<skill>/<id>.md` — the *directory* form, minted by
///   code (`create_sql_instance` in `escurel-server`, the document backend,
///   `FixtureBuilder`).
/// - `markdown/instances/<skill>__<id>.md` — the *flat* form, used by seeded
///   and hand-authored corpora (all of `examples/crm-demo`) and by anything
///   written through `update_page`.
///
/// Parsing only the directory form returned `None` for every flat page, and
/// [`emit_cascade`] reads `None` as "not cross-skill" — so on a flat-id
/// corpus a cross-skill write never cascaded, with no error and no
/// dead-letter to show for it. Both shapes now resolve.
///
/// The split is on the FIRST separator: an instance id may itself contain
/// `__` or `.` (`engagement__hoffmann-spine.a.md` is a real page id), while
/// a skill id may not contain `/` or `__`.
///
/// Returns `None` when neither shape matches, or when the skill segment
/// would be empty — the caller then declines to cascade rather than guess a
/// label. Note the page's frontmatter is the real authority on its skill;
/// this is an inference from the id, which is why it fails closed.
fn instance_skill(page_id: &str) -> Option<String> {
    let rest = page_id.strip_prefix("markdown/instances/")?;
    let skill = match rest.split_once('/') {
        Some((skill, _)) => skill,
        None => rest.split_once("__")?.0,
    };
    if skill.is_empty() {
        return None;
    }
    Some(skill.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Lineage;

    #[test]
    fn the_allow_list_is_the_event_skills_of_kind_event_actions() {
        let fm = serde_json::json!({"actions": [
            {"name": "a", "kind": "event", "label": "A", "event": "decision-record"},
            {"name": "b", "kind": "prompt", "label": "B", "prompt": "why?"},
            {"name": "c", "kind": "event", "label": "C", "event": " changelog "},
        ]});
        assert_eq!(event_skills(&fm), ["decision-record", "changelog"]);
    }

    #[test]
    fn prompt_only_or_no_actions_restrict_nothing() {
        let only_prompts = serde_json::json!({"actions": [{"name": "b", "kind": "prompt", "label": "B", "prompt": "why?"}]});
        assert!(event_skills(&only_prompts).is_empty());
        assert!(event_skills(&serde_json::json!({})).is_empty());
        // The retired shorthand grants nothing: a bare string is not an action.
        assert!(event_skills(&serde_json::json!({"actions": ["decision-record"]})).is_empty());
    }

    fn trigger(label: &str, event_id: &str, lineage: Lineage) -> Trigger {
        Trigger {
            manual: None,
            is_system: false,
            chat: None,
            agent: None,
            tenant: "acme".into(),
            event_id: event_id.into(),
            label_skill: label.into(),
            instance_page_id: Some("markdown/instances/decision-record/x.md".into()),
            lineage,
            workflow: None,
            content_hash: None,
        }
    }

    fn effect() -> ConfirmedEffect {
        ConfirmedEffect {
            result_ref: None,
            instance_page_id: "markdown/instances/decision-record/q3.md".into(),
            version: "sha256:abc".into(),
            held: false,
        }
    }

    #[test]
    fn instance_skill_parses_the_path() {
        assert_eq!(
            instance_skill("markdown/instances/decision-record/q3.md").as_deref(),
            Some("decision-record")
        );
        assert_eq!(instance_skill("markdown/skills/note.md"), None);
        assert_eq!(instance_skill("markdown/instances//q3.md"), None);
    }

    /// The FLAT page-id form — `<skill>__<id>.md`, no directory segment.
    ///
    /// Both forms are real. Code that mints instances writes the directory
    /// form (`mcp.rs` `create_sql_instance`, `document.rs`, `fixtures.rs`),
    /// but seeded and hand-authored corpora use the flat form — every page
    /// in `examples/crm-demo` does, and so does anything a human or an agent
    /// writes through `update_page`.
    ///
    /// Parsing only the directory form made `instance_skill` return `None`
    /// for every such page, which `emit_cascade` treats as "not cross-skill"
    /// — so a cross-skill write on a flat-id corpus never cascaded. Silently:
    /// no error, no log, the run just reported converged.
    #[test]
    fn instance_skill_parses_the_flat_form() {
        assert_eq!(
            instance_skill("markdown/instances/note__duckdb-cli-elides-rows.md").as_deref(),
            Some("note")
        );
        assert_eq!(
            instance_skill("markdown/instances/decision-record__q3.md").as_deref(),
            Some("decision-record")
        );
        // The instance id may itself contain `__` or dots — split on the
        // FIRST separator only (`engagement__hoffmann-spine.a.md` is a real
        // crm-demo page id).
        assert_eq!(
            instance_skill("markdown/instances/engagement__hoffmann-spine.a.md").as_deref(),
            Some("engagement")
        );
        assert_eq!(
            instance_skill("markdown/instances/note__a__b.md").as_deref(),
            Some("note")
        );
        // Still refuses to guess when there is no separator at all, or when
        // the skill segment would be empty.
        assert_eq!(instance_skill("markdown/instances/loose.md"), None);
        assert_eq!(instance_skill("markdown/instances/__orphan.md"), None);
    }

    #[test]
    fn provenance_from_a_root_parent_is_depth_one() {
        // A depth-0 (webhook-origin) parent cascades a depth-1 hop whose
        // root stays the parent and whose path is root → parent.
        let parent = trigger("meeting", "ROOT0", Lineage::root("ROOT0"));
        let runner = build_runner_provenance(&parent, "run-7", &effect())["runner"].clone();
        assert_eq!(runner["depth"], json!(1));
        assert_eq!(runner["root_event_id"], json!("ROOT0"));
        assert_eq!(runner["parent_event_id"], json!("ROOT0"));
        assert_eq!(runner["parent_run_id"], json!("run-7"));
        assert_eq!(runner["lineage_path"], json!(["ROOT0"]));
        assert_eq!(
            runner["changed_instance"],
            json!("markdown/instances/decision-record/q3.md")
        );
        assert_eq!(runner["changed_version"], json!("sha256:abc"));
    }

    #[test]
    fn provenance_extends_a_deeper_chain() {
        // A depth-1 parent (itself cascaded) extends to depth 2, keeping the
        // original root and appending its own event to the path.
        let parent = trigger(
            "decision-record",
            "HOP1",
            Lineage {
                root_event_id: "ROOT0".into(),
                depth: 1,
                lineage_path: vec!["ROOT0".into(), "HOP1".into()],
                instance_path: vec!["markdown/instances/meeting/m1.md".into()],
                trace_id: None,
                parent_run_id: None,
            },
        );
        let runner = build_runner_provenance(&parent, "run-9", &effect())["runner"].clone();
        assert_eq!(runner["depth"], json!(2));
        assert_eq!(runner["root_event_id"], json!("ROOT0"));
        assert_eq!(runner["lineage_path"], json!(["ROOT0", "HOP1"]));
    }
}
