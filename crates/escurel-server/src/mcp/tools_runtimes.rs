//! Distributed runtimes (#818): claim leases on inbox events, and the
//! runtime directory.
//!
//! * `claim_event` / `renew_claim` — which runner takes an event. A lease row
//!   in the gateway-local [`EventClaims`](crate::event_claims::EventClaims)
//!   table, held by the caller's `sub` (qualified by `#<holder_id>` so
//!   replicas sharing one credential still exclude each other; `holder_id` is
//!   never an identity, so no caller can renew another `sub`'s lease). Any
//!   bookkeeper may claim (`AclCaller::may_keep_books`: a non-machine admin
//!   or `escurel:runner` credential — the runner's own bearer, and a person's
//!   admin token too); a member, run, agent or bridge token may not, since
//!   one that could claim could park any event out of every runner's reach.
//! * `list_runtimes` — the `runtime` instances the caller may read, each
//!   joined with its runner's `runner-status:<runner_id>` record, so a reader
//!   gets online / stale in one call. CLI versions and claim holders are an
//!   admin's view: a non-admin (an agent run included) sees the fleet without
//!   them, which is all routing needs and less to fingerprint. Liveness is derived here from the
//!   heartbeat the runner already writes; the page is not rewritten per
//!   heartbeat (lake snapshot churn).

use std::time::{Duration, UNIX_EPOCH};

use escurel_index::{AclCaller, Indexer};
use escurel_types::runtime::{
    RUNNER_LABEL_PREFIX, RUNTIME_SKILL, Requires, RuntimeHarness, RuntimeInfo, ThinkingLevel,
    is_direct_manual_pin, runner_identity_label,
};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{JsonRpcError, parse_args};
use crate::event_claims::{ClaimOutcome, EventClaims, Lease, PROCESSED, now_ms};

/// The default lease when a claim names none.
pub(crate) const DEFAULT_LEASE_SECS: u64 = 60;
/// A lease longer than an hour is a parked event, not a run in progress.
pub(crate) const MAX_CLAIM_LEASE_SECS: u64 = 3600;
/// A runtime is stale once silent for this many reporting intervals.
const STALE_INTERVALS: u64 = 3;

#[derive(Deserialize)]
pub(super) struct ClaimArgs {
    event_id: String,
    #[serde(default)]
    lease_secs: Option<u64>,
    #[serde(default)]
    holder_id: Option<String>,
}

#[derive(Clone, Copy)]
pub(super) enum ClaimVerb {
    Claim,
    Renew,
}

impl ClaimVerb {
    fn tool(self) -> &'static str {
        match self {
            Self::Claim => "claim_event",
            Self::Renew => "renew_claim",
        }
    }
}

/// RFC 3339 for Unix milliseconds.
fn rfc3339_ms(ms: i64) -> String {
    super::tools_mint::rfc3339(UNIX_EPOCH + Duration::from_millis(u64::try_from(ms).unwrap_or(0)))
}

fn lease_json(lease: &Lease) -> (Value, Value) {
    (json!(lease.holder), json!(rfc3339_ms(lease.expires_ms)))
}

pub(super) async fn tool_claim(
    claims: &EventClaims,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    verb: ClaimVerb,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let tool = verb.tool();
    let a: ClaimArgs = parse_args(args, tool)?;
    if !caller.may_keep_books() {
        return Err(JsonRpcError::invalid_params(format!(
            "{tool}: only the runner's own identity claims events (a non-machine admin or \
             escurel:runner credential; not a run, agent or bridge token)"
        ))
        .with_code("forbidden", false));
    }
    // A `#` in the subject would make `<sub>#<holder_id>` ambiguous: subject
    // `x#y` and subject `x` with holder id `y` would share one lease (crew C-F6).
    if caller.subject.contains('#') {
        return Err(JsonRpcError::invalid_params(format!(
            "{tool}: a subject containing `#` cannot hold a claim (the holder would be ambiguous)"
        ))
        .with_code("forbidden", false));
    }
    if a.event_id.trim().is_empty() {
        return Err(JsonRpcError::invalid_params(format!(
            "{tool}: `event_id` is required"
        )));
    }
    let lease_secs = a.lease_secs.unwrap_or(DEFAULT_LEASE_SECS);
    if !(1..=MAX_CLAIM_LEASE_SECS).contains(&lease_secs) {
        return Err(JsonRpcError::invalid_params(format!(
            "{tool}: `lease_secs` is 1..={MAX_CLAIM_LEASE_SECS}, got {lease_secs}"
        )));
    }
    let holder = match a
        .holder_id
        .as_deref()
        .map(str::trim)
        .filter(|r| !r.is_empty())
    {
        None => caller.subject.to_owned(),
        Some(r)
            if r.len() <= 128
                && r.chars().all(|c| {
                    c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-' | ':' | '@')
                }) =>
        {
            format!("{}#{r}", caller.subject)
        }
        Some(_) => {
            return Err(JsonRpcError::invalid_params(format!(
                "{tool}: `holder_id` is 1..=128 characters of [A-Za-z0-9._:@-]"
            )));
        }
    };
    let event = indexer
        .get_event(&a.event_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("{tool}: {e}")))?
        .ok_or_else(|| {
            JsonRpcError::invalid_params(format!("{tool}: no event `{}`", a.event_id))
                .with_code("event_not_found", false)
        })?;
    // A processed event is done: claiming it would only let a second runner
    // whose inbox read was a moment stale run it again.
    if event.status == "processed" {
        return Ok(json!({
            "event_id": a.event_id,
            "claimed": false,
            "holder": null,
            "expires_at": null,
            "processed": true,
        }));
    }
    let lease_ms = i64::try_from(lease_secs * 1000).unwrap_or(i64::MAX);
    let now = now_ms();
    let outcome: ClaimOutcome = match verb {
        ClaimVerb::Claim => {
            // The capture position only matters while the boot grace is on.
            let seq = if claims.in_grace(now) {
                indexer
                    .event_seq(&a.event_id)
                    .await
                    .map_err(|e| JsonRpcError::internal(format!("{tool}: {e}")))?
            } else {
                None
            };
            claims.claim(&a.event_id, &holder, lease_ms, now, seq)
        }
        ClaimVerb::Renew => claims.renew(&a.event_id, &holder, lease_ms, now),
    }
    .map_err(|e| JsonRpcError::internal(format!("{tool}: {e}")))?;
    // Assigned between the status read above and the compare-and-set.
    if outcome.lease.holder == PROCESSED {
        return Ok(json!({
            "event_id": a.event_id,
            "claimed": false,
            "holder": null,
            "expires_at": null,
            "processed": true,
        }));
    }
    let (holder, expires_at) = lease_json(&outcome.lease);
    let won = match verb {
        ClaimVerb::Claim => "claimed",
        ClaimVerb::Renew => "renewed",
    };
    Ok(json!({
        "event_id": a.event_id,
        won: outcome.won,
        "holder": holder,
        "expires_at": expires_at,
        "processed": false,
    }))
}

/// The live claim on `event_id` as the `list_events{event_id}` lookup shows
/// it, or `None`.
pub(super) fn claim_view(claims: &EventClaims, event_id: &str) -> Option<Value> {
    let lease = claims.live(event_id, now_ms()).ok().flatten()?;
    let (holder, expires_at) = lease_json(&lease);
    Some(json!({ "holder": holder, "expires_at": expires_at }))
}

pub(super) async fn tool_list_runtimes(
    indexer: &Indexer,
    caller: AclCaller<'_>,
) -> Result<Value, JsonRpcError> {
    let mut result = runtime_snapshot(indexer, caller, None).await?;
    result
        .as_object_mut()
        .expect("snapshot is an object")
        .remove("complete");
    Ok(result)
}

async fn runtime_snapshot(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    limit: Option<usize>,
) -> Result<Value, JsonRpcError> {
    let instances = indexer
        .list_instances(RUNTIME_SKILL, None, limit.map(|n| n + 1), None, None, None)
        .await
        .map_err(|e| JsonRpcError::internal(format!("list_runtimes: {e}")))?;
    let complete = caller.is_admin && limit.is_none_or(|n| instances.len() <= n);
    let now = now_ms();
    let mut runtimes = Vec::with_capacity(instances.len());
    for i in instances.into_iter().take(limit.unwrap_or(usize::MAX)) {
        if !indexer
            .may_read_instance(&caller, &i.skill, &i.frontmatter)
            .await
            .map_err(|e| JsonRpcError::internal(format!("list_runtimes acl: {e}")))?
        {
            continue;
        }
        let fm = &i.frontmatter;
        let Some(runner_id) = fm["runner_id"].as_str().map(str::to_owned) else {
            continue;
        };
        let status = indexer
            .get_event(&format!("runner-status:{runner_id}"))
            .await
            .map_err(|e| JsonRpcError::internal(format!("list_runtimes: {e}")))?;
        let mut info = RuntimeInfo {
            runner_id,
            display_name: fm["display_name"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            page_id: i.page_id.clone(),
            default_harness: fm["default_harness"]
                .as_str()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned),
            default_thinking: fm["default_thinking"]
                .as_str()
                .and_then(ThinkingLevel::parse),
            exclusive: fm["exclusive"].as_bool().unwrap_or(false),
            allowed_models: fm
                .get("allowed_models")
                .filter(|v| !v.is_null())
                .and_then(|v| serde_json::from_value::<Vec<String>>(v.clone()).ok()),
            harnesses: serde_json::from_value::<Vec<RuntimeHarness>>(fm["harnesses"].clone())
                .unwrap_or_default(),
            labels: serde_json::from_value(fm["labels"].clone()).unwrap_or_default(),
            max_concurrent: fm["max_concurrent"].as_u64(),
            claim_holder: fm["claim_holder"].as_str().map(str::to_owned),
            status: "unknown".to_owned(),
            ..RuntimeInfo::default()
        };
        if let Some(record) = status {
            let body: Value = serde_json::from_str(&record.body).unwrap_or_default();
            let interval = body["status_interval_s"].as_u64().unwrap_or(30).max(1);
            let stale_after = interval * STALE_INTERVALS;
            let age = record
                .at
                .as_deref()
                .and_then(|at| escurel_index::parse_rfc3339_utc(at, "at").ok())
                .map(|at| u64::try_from((now - at.timestamp_millis()).max(0) / 1000).unwrap_or(0));
            info.status = if record.title == "stopping" {
                "stopped"
            } else if age.is_some_and(|a| a <= stale_after) {
                "online"
            } else {
                "stale"
            }
            .to_owned();
            info.last_seen = record.at.clone();
            info.age_s = age;
            info.stale_after_s = Some(stale_after);
            info.version = body["version"].as_str().map(str::to_owned);
            info.live_runs = body["live_runs"].as_array().map_or(0, |r| r.len() as u64);
            info.role = body["role"]
                .as_str()
                .filter(|r| matches!(*r, "admin" | "runner"))
                .map(str::to_owned);
        }
        if !caller.is_admin {
            for h in &mut info.harnesses {
                h.version = None;
                h.probe_error = None;
            }
            info.version = None;
            info.claim_holder = None;
        }
        runtimes.push(info);
    }
    runtimes.sort_by(|a, b| a.runner_id.cmp(&b.runner_id));
    Ok(json!({ "runtimes": runtimes, "complete": complete }))
}

/// Admission evidence for one already ACL-filtered inbox page. No identifiers,
/// counts, or labels from hidden runtimes are exposed, including through completeness.
pub(super) async fn inbox_diagnostics(
    indexer: &Indexer,
    caller: AclCaller<'_>,
    claims: &EventClaims,
    events: &[escurel_index::EventInfo],
) -> Value {
    let checked_at = rfc3339_ms(now_ms());
    let fleet = runtime_snapshot(indexer, caller, Some(100)).await;
    let skills = match indexer.list_skills().await {
        Ok(all) => indexer.filter_readable_skills(&caller, all).await.ok(),
        Err(_) => None,
    };
    let runtimes: Option<Vec<RuntimeInfo>> = fleet
        .as_ref()
        .ok()
        .and_then(|v| serde_json::from_value(v["runtimes"].clone()).ok());
    let complete = fleet.as_ref().is_ok_and(|v| v["complete"] == true)
        && skills.is_some()
        && runtimes.as_ref().is_some_and(|rs| {
            rs.iter()
                .all(|r| matches!(r.status.as_str(), "online" | "stopped"))
        });
    let mut rows = serde_json::Map::new();
    for event in events {
        let skill = skills
            .as_ref()
            .and_then(|ss| ss.iter().find(|s| s.id == event.label_skill));
        let now = now_ms();
        let claim = claims.live(&event.event_id, now);
        let recovering = if claims.in_grace(now) && claim.as_ref().is_ok_and(Option::is_none) {
            let seq = indexer.event_seq(&event.event_id).await.ok().flatten();
            claims.would_withhold_in_grace(now, seq)
        } else {
            false
        };
        let (state, reason) = if claim.as_ref().is_ok_and(Option::is_some) {
            (
                "claimed",
                "A runner holds a live claim; awaiting its result".to_owned(),
            )
        } else if recovering {
            (
                "recovering",
                "Server recently restarted; waiting for the claim recovery window before picking up pre-restart events".to_owned(),
            )
        } else if claim.is_err() || runtimes.is_none() || skills.is_none() {
            (
                "unavailable",
                "Admission diagnostics are unavailable".to_owned(),
            )
        } else if skill.is_some() || caller.is_admin {
            let skill_req = skill.and_then(|s| s.requires.clone());
            let event_req = Requires::declared(event.provenance.get("requires"));
            let requires = skill_req.clone().unwrap_or_default().and(event_req);
            let rs = runtimes.as_deref().unwrap_or(&[]);
            let matches = rs.iter().any(|r| {
                r.status == "online"
                    && runtime_satisfies_requires(r, &requires)
                    && runtime_exclusive_allows(r, skill_req.as_ref(), &event.provenance)
            });
            if requires.invalid {
                (
                    "requirements_unmet",
                    "Skill and event requirements are invalid or conflict".to_owned(),
                )
            } else if matches {
                ("eligible", "A visible online runtime meets the requirements; pickup depends on capacity and dispatch policy".to_owned())
            } else {
                diagnose_unmatched(
                    rs,
                    skill_req.as_ref(),
                    &requires,
                    &event.provenance,
                    complete,
                )
            }
        } else {
            (
                "unavailable",
                "Skill requirements are unavailable".to_owned(),
            )
        };
        let mut row = json!({"state": state, "reason": reason});
        if let Some(skill) = skill
            && let Ok(pages) = indexer.skill_page_ids(&skill.id).await
            && let Some(page_id) = pages.first()
        {
            row["skill_page_id"] = json!(page_id);
        }
        rows.insert(event.event_id.clone(), row);
    }
    json!({"checked_at": checked_at, "complete": complete, "events": rows})
}

fn format_age_short(age_s: u64) -> String {
    if age_s < 60 {
        format!("{age_s}s ago")
    } else if age_s < 3600 {
        format!("{}m ago", age_s / 60)
    } else if age_s < 86_400 {
        format!("{}h ago", age_s / 3600)
    } else {
        format!("{}d ago", age_s / 86_400)
    }
}

fn runtime_display_name(r: &RuntimeInfo) -> &str {
    r.display_name
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(&r.runner_id)
}

fn runtime_satisfies_requires(r: &RuntimeInfo, requires: &Requires) -> bool {
    let available: Vec<&str> = r
        .harnesses
        .iter()
        .filter(|h| h.available)
        .map(|h| h.name.as_str())
        .collect();
    requires.satisfied_by(&available, &r.labels)
}

fn runtime_exclusive_allows(
    r: &RuntimeInfo,
    skill_req: Option<&Requires>,
    provenance: &Value,
) -> bool {
    if !r.exclusive {
        return true;
    }
    let available: Vec<&str> = r
        .harnesses
        .iter()
        .filter(|h| h.available)
        .map(|h| h.name.as_str())
        .collect();
    let default_harness = r
        .default_harness
        .as_deref()
        .or_else(|| r.harnesses.first().map(|h| h.name.as_str()));
    let asks_for_me = skill_req.is_some_and(|sr| {
        sr.labels.iter().any(|l| r.labels.contains(l))
            || sr
                .harness
                .as_deref()
                .is_some_and(|h| default_harness != Some(h) && available.contains(&h))
    });
    if asks_for_me {
        return true;
    }
    let own_label = runner_identity_label(&r.runner_id);
    is_direct_manual_pin(provenance, &own_label)
}

fn diagnose_unmatched(
    runtimes: &[RuntimeInfo],
    skill_req: Option<&Requires>,
    requires: &Requires,
    provenance: &Value,
    complete: bool,
) -> (&'static str, String) {
    let pinned_slugs: Vec<&str> = requires
        .labels
        .iter()
        .filter_map(|l| l.strip_prefix(RUNNER_LABEL_PREFIX))
        .collect();
    if pinned_slugs.len() > 1 {
        return (
            "requirements_unmet",
            "Skill and event pin different runners; no runtime can satisfy both".to_owned(),
        );
    }
    if let Some(&slug) = pinned_slugs.first() {
        let pin_label = format!("{RUNNER_LABEL_PREFIX}{slug}");
        let pinned_runtime = runtimes.iter().find(|r| {
            r.labels.iter().any(|l| l == &pin_label)
                || runner_identity_label(&r.runner_id) == pin_label
        });
        if let Some(r) = pinned_runtime {
            let name = runtime_display_name(r);
            if r.status != "online" {
                let reason = match r.age_s {
                    Some(age) => format!(
                        "Waiting for {name} (offline, last seen {})",
                        format_age_short(age)
                    ),
                    None => format!("Waiting for {name} (offline)"),
                };
                return ("requirements_unmet", reason);
            }
            if !runtime_exclusive_allows(r, skill_req, provenance) {
                let reason = if provenance.get("manual").is_some_and(Value::is_object) {
                    format!(
                        "{name} is exclusive and does not take automated or delegated manual events for this skill"
                    )
                } else {
                    format!(
                        "{name} is exclusive and does not take non-manual events for this skill"
                    )
                };
                return ("requirements_unmet", reason);
            }
            let available: Vec<&str> = r
                .harnesses
                .iter()
                .filter(|h| h.available)
                .map(|h| h.name.as_str())
                .collect();
            let mut missing = Vec::new();
            if let Some(h) = requires.harness.as_deref()
                && !available.contains(&h)
            {
                missing.push(format!("harness {h}"));
            }
            for l in &requires.labels {
                if !r.labels.iter().any(|rl| rl == l) {
                    missing.push(format!("label {l}"));
                }
            }
            let reason = if missing.is_empty() {
                format!("{name} does not meet this event's requirements")
            } else {
                format!(
                    "{name} does not meet requirements: missing {}",
                    missing.join(", ")
                )
            };
            return ("requirements_unmet", reason);
        }
        if complete {
            return (
                "requirements_unmet",
                format!("Pinned runner {slug} is not registered"),
            );
        }
        return (
            "incomplete",
            "No match in visible current evidence; other runtimes may be eligible".to_owned(),
        );
    }

    if !complete {
        return (
            "incomplete",
            "No match in visible current evidence; other runtimes may be eligible".to_owned(),
        );
    }

    let exclusive_blockers: Vec<&RuntimeInfo> = runtimes
        .iter()
        .filter(|r| {
            r.status == "online"
                && r.exclusive
                && runtime_satisfies_requires(r, requires)
                && !runtime_exclusive_allows(r, skill_req, provenance)
        })
        .collect();
    if exclusive_blockers.len() == 1 {
        let name = runtime_display_name(exclusive_blockers[0]);
        let reason = if provenance.get("manual").is_some_and(Value::is_object) {
            format!(
                "{name} is exclusive and only takes skills requesting it or runs pinned directly to it"
            )
        } else {
            format!("{name} is exclusive and does not take non-manual events for this skill")
        };
        return ("requirements_unmet", reason);
    }
    if !exclusive_blockers.is_empty() {
        return (
            "requirements_unmet",
            "Online runtimes are exclusive and do not take events for this skill".to_owned(),
        );
    }

    // Only caller-visible requirements; cap text independently of the event body.
    let harness: String = requires
        .harness
        .as_deref()
        .unwrap_or("any available harness")
        .chars()
        .take(80)
        .collect();
    let mut labels = requires
        .labels
        .iter()
        .take(8)
        .cloned()
        .collect::<Vec<_>>()
        .join(", ");
    if requires.labels.len() > 8 {
        labels.push_str(", …");
    }
    if labels.is_empty() {
        labels.push_str("none");
    }
    let reason = format!("No online runtime meets required harness: {harness}; labels: {labels}");
    ("requirements_unmet", reason)
}
