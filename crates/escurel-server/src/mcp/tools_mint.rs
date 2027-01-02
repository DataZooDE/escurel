//! `mint_agent_token` (knowledge-workbench backend P2-6 — BRD FR-M-3): the
//! gateway hands an interactive agent a run-bound bearer.
//!
//! The runner mints its own per-run tokens; a workbench session has no
//! runner, so the gateway mints instead — with its own signing identity
//! (`ESCUREL_AUTH_SIGNING_*`, a key some trusted issuer's JWKS publishes).
//! The token names the agent (`agent:<skill>`), keeps the human visible as
//! the actor (`act.sub`), carries the CALLER's own authority and never more
//! (an admin's mint is admin, a member's mint is their groups), and the run
//! identity claims the rest of the backend keys on: drafts made with it are
//! stamped, `report_progress` accepts it, `list_events{run_id}` shows it.
//!
//! The gateway also plays the runner's part in the run's record: it writes
//! `run-started` at mint (harness `workbench`) and, when the token lapses
//! without a terminal, `run-finished { status: "expired" }`. Which runs are
//! still open is derived from the events themselves (hardening H4:
//! `run-started` rows minted by the gateway whose `expires_at` passed with
//! no `run-finished`), so a restart forgets nothing. `run:<id>:finished` is
//! first-writer-wins, so a run the agent finished explicitly is not
//! overwritten by the sweep.

use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use escurel_index::{AclCaller, EventKind, Indexer, NewEvent};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{JsonRpcError, parse_args};
use crate::server::AppState;

const DEFAULT_TTL_SECS: u64 = 30 * 60;
const MIN_TTL_SECS: u64 = 1;
const MAX_TTL_SECS: u64 = 4 * 60 * 60;

#[derive(Deserialize)]
pub(super) struct MintAgentTokenArgs {
    #[serde(default)]
    skill: String,
    #[serde(default)]
    root_event_id: Option<String>,
    #[serde(default)]
    target_page_id: Option<String>,
    #[serde(default)]
    ttl_secs: Option<u64>,
    #[serde(default)]
    trace_id: Option<String>,
}

/// `YYYY-MM-DDTHH:MM:SSZ` for a `SystemTime`, without a date crate (the
/// gateway carries none): Howard Hinnant's days-to-civil algorithm.
pub(super) fn rfc3339(t: SystemTime) -> String {
    let secs = t
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0) as i64;
    let days = secs.div_euclid(86_400);
    let sod = secs.rem_euclid(86_400);
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = if m <= 2 { y + 1 } else { y };
    format!(
        "{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z",
        sod / 3600,
        (sod % 3600) / 60,
        sod % 60
    )
}

/// The policy every gateway mint shares (`mint_agent_token`, `mint_run_token`,
/// `issue_agent_token`): who may mint at all, with which signing identity, and
/// for how long. One place, so a new mint tool cannot forget a refusal.
pub(super) struct MintGuard<'a> {
    tool: &'static str,
    pub(super) signer: &'a escurel_auth::Signer,
}

impl<'a> MintGuard<'a> {
    /// Refuse a machine caller, a gateway without a signing identity, and a
    /// restricted caller whose child would shed the restriction.
    pub(super) fn check(
        tool: &'static str,
        state: &'a AppState,
        caller: &AclCaller<'_>,
    ) -> Result<Self, JsonRpcError> {
        // A machine caller must not mint: the child carries the caller's groups but none of its
        // agent or skill claims, so an agent-profile or narrowed token would shed its `scopes`, its
        // skill confinement and the `/ws` / `/ingest` / `/blob` refusals in one call.
        if caller.agent.is_some() || super::tools_write::is_machine_caller(caller) {
            return Err(JsonRpcError {
                code: -32001,
                message: format!(
                    "{tool}: an agent or run token cannot mint another token (a person's or \
                     service's own credential mints)"
                ),
                data: None,
            }
            .with_code("agent_scope_denied", false));
        }
        // Required-run workers receive a token from the runner. Letting them mint a
        // workbench/agent child would let them pick their own request root (or shed
        // the requirement when a different groups claim is configured). The runner's
        // existing privileged mint remains available and checks its authority below.
        if matches!(tool, "mint_agent_token" | "issue_agent_token")
            && state.role_tools.requires_run(caller.token_groups)
        {
            return Err(JsonRpcError {
                code: -32001,
                message: format!("{tool}: this role must receive its run token from the runner"),
                data: None,
            }
            .with_code("run_required", false));
        }
        let Some(signer) = state.signer.as_deref() else {
            return Err(JsonRpcError::invalid_params(format!(
                "{tool}: this gateway has no signing identity (set ESCUREL_AUTH_SIGNING_KEY, and \
                 ESCUREL_AUTH_SIGNING_KID / _ISSUER as needed)"
            ))
            .with_code("unsupported", false));
        };
        // A restricted caller's child inherits the restriction through its groups, which the
        // minter writes to `roles`. A gateway that reads groups from another claim would see a
        // child without them, i.e. unrestricted: refuse rather than mint that.
        if state.role_tools.restriction(caller.token_groups).is_some()
            && state
                .verifier
                .as_ref()
                .is_some_and(|v| v.config().groups_claim != "roles")
        {
            return Err(JsonRpcError::invalid_params(format!(
                "{tool}: a restricted role cannot mint while ESCUREL_AUTH_GROUPS_CLAIM is not \
                 `roles` (the child would lose the restriction)"
            ))
            .with_code("unsupported", false));
        }
        Ok(Self { tool, signer })
    }

    /// The token's lifetime: `requested`, else `default`, refused outside `bounds`.
    pub(super) fn ttl(
        &self,
        requested: Option<u64>,
        default: u64,
        bounds: std::ops::RangeInclusive<u64>,
    ) -> Result<u64, JsonRpcError> {
        let ttl = requested.unwrap_or(default);
        if bounds.contains(&ttl) {
            Ok(ttl)
        } else {
            Err(JsonRpcError::invalid_params(format!(
                "{}: `ttl_secs` is {}..={}, got {ttl}",
                self.tool,
                bounds.start(),
                bounds.end()
            )))
        }
    }

    /// A signing failure as the caller sees it: an unusable subject is theirs to fix.
    pub(super) fn sign_error(&self, e: escurel_auth::SignError) -> JsonRpcError {
        match e {
            escurel_auth::SignError::UnusableAgentSubject(_) => {
                JsonRpcError::invalid_params(format!("{}: {e}", self.tool))
            }
            other => JsonRpcError::internal(format!("{}: {other}", self.tool)),
        }
    }
}

/// Authorize caller-supplied `root_event_id` on `mint_agent_token` (P2-32).
/// Non-admin callers may only attach a minted run to an existing event they
/// may read (`may_read_event`). Absent and forbidden events return the exact
/// same `event_not_found` error so private event existence is never leaked.
async fn authorize_mint_root_event(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    root_event_id: &str,
) -> Result<(), JsonRpcError> {
    if caller.is_admin {
        return Ok(());
    }
    let allowed = match indexer
        .get_event(root_event_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("mint_agent_token acl: {e}")))?
    {
        Some(ev) => indexer
            .may_read_event(caller, &ev)
            .await
            .map_err(|e| JsonRpcError::internal(format!("mint_agent_token acl: {e}")))?,
        None => false,
    };
    if !allowed {
        return Err(JsonRpcError::invalid_params(format!(
            "mint_agent_token: {}",
            escurel_index::IndexerError::EventNotFound {
                event_id: root_event_id.to_owned(),
            }
        ))
        .with_code("event_not_found", false));
    }
    Ok(())
}

/// Authorize caller-supplied `target_page_id` on `mint_agent_token` (P2-32).
/// Non-admin callers must be able to read the target page AND (when write ACL
/// is enforced) hold write or `acl.propose` authority on it, preventing
/// cross-user injection into another principal's private or read-only page run
/// history. Absent and forbidden pages return the identical refusal (no
/// existence oracle).
async fn authorize_mint_target_page(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    page_id: &str,
) -> Result<(), JsonRpcError> {
    if caller.is_admin {
        return Ok(());
    }
    let refuse = || {
        Err(JsonRpcError::forbidden(format!(
            "mint_agent_token: target page `{page_id}` is not accessible to this caller"
        ))
        .with_code("forbidden", false))
    };
    if escurel_index::system_skills::is_admin_only_path(page_id) {
        return refuse();
    }
    let Some(expanded) = indexer
        .expand(page_id, None, None)
        .await
        .map_err(|e| JsonRpcError::internal(format!("mint_agent_token acl: {e}")))?
    else {
        return refuse();
    };
    let Some(stored_md) = indexer
        .read_page_markdown(page_id)
        .await
        .map_err(|e| JsonRpcError::internal(format!("mint_agent_token acl: {e}")))?
    else {
        return refuse();
    };
    let effective_write_acl = write_acl.for_page(page_id, &stored_md);
    match expanded.page.page_kind {
        escurel_md::PageKind::Instance => {
            let readable = indexer
                .may_read_instance(caller, &expanded.page.skill, &expanded.frontmatter)
                .await
                .map_err(|e| JsonRpcError::internal(format!("mint_agent_token acl: {e}")))?;
            if !readable {
                return refuse();
            }
            if effective_write_acl != crate::server::WriteAclMode::Off {
                let allowed = indexer
                    .may_write_page(caller, page_id, &stored_md)
                    .await
                    .map_err(|e| JsonRpcError::internal(format!("mint_agent_token acl: {e}")))?
                    || indexer
                        .may_propose_page(caller, page_id, &stored_md)
                        .await
                        .map_err(|e| {
                            JsonRpcError::internal(format!("mint_agent_token acl: {e}"))
                        })?;
                if !allowed {
                    if effective_write_acl == crate::server::WriteAclMode::Log {
                        tracing::warn!(
                            subject = %caller.subject,
                            page_id,
                            "mint_agent_token: write-ACL would deny target_page_id (log mode) — allowing"
                        );
                    } else {
                        return refuse();
                    }
                }
            }
            Ok(())
        }
        escurel_md::PageKind::Skill => {
            let skill_id = expanded
                .frontmatter
                .get("id")
                .and_then(Value::as_str)
                .unwrap_or(&expanded.page.skill);
            let entry = indexer
                .skill(skill_id)
                .await
                .map_err(|e| JsonRpcError::internal(format!("mint_agent_token acl: {e}")))?;
            let readable = !indexer
                .filter_readable_skills(caller, entry.into_iter().collect())
                .await
                .map_err(|e| JsonRpcError::internal(format!("mint_agent_token acl: {e}")))?
                .is_empty();
            if !readable {
                return refuse();
            }
            if effective_write_acl != crate::server::WriteAclMode::Off {
                let allowed = indexer
                    .may_write_page(caller, page_id, &stored_md)
                    .await
                    .map_err(|e| JsonRpcError::internal(format!("mint_agent_token acl: {e}")))?;
                if !allowed {
                    if effective_write_acl == crate::server::WriteAclMode::Log {
                        tracing::warn!(
                            subject = %caller.subject,
                            page_id,
                            "mint_agent_token: write-ACL would deny skill target_page_id (log mode) — allowing"
                        );
                    } else {
                        return refuse();
                    }
                }
            }
            Ok(())
        }
    }
}

pub(super) async fn tool_mint_agent_token(
    state: &AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    let a: MintAgentTokenArgs = parse_args(args, "mint_agent_token")?;
    let guard = MintGuard::check("mint_agent_token", state, &caller)?;
    if a.skill.trim().is_empty() {
        return Err(JsonRpcError::invalid_params(
            "mint_agent_token: `skill` is required (the agent runs as `agent:<skill>`)".to_owned(),
        ));
    }
    let ttl = guard.ttl(a.ttl_secs, DEFAULT_TTL_SECS, MIN_TTL_SECS..=MAX_TTL_SECS)?;
    let signer = guard.signer;
    let text = |v: &Option<String>| {
        v.as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let root_event_id = text(&a.root_event_id);
    let target_page_id = text(&a.target_page_id);
    let trace_id = text(&a.trace_id);

    if let Some(root_id) = root_event_id.as_deref() {
        authorize_mint_root_event(indexer, &caller, root_id).await?;
    }
    if let Some(page_id) = target_page_id.as_deref() {
        authorize_mint_target_page(indexer, &caller, state.write_acl_for(&caller), page_id).await?;
    }

    let run_id = ulid::Ulid::new().to_string();
    let run = escurel_auth::MintRunClaims {
        run_id: run_id.clone(),
        // A workbench session with no trigger event is its own root.
        root_event_id: root_event_id.clone().unwrap_or_else(|| run_id.clone()),
        trace_id: trace_id.clone(),
    };
    let token = signer
        .mint_workbench_agent(
            caller.subject,
            &a.skill,
            caller.token_groups,
            // NEVER admin, whoever minted it: the token is an AGENT's. It carries the minter's groups
            // (what the person may read and write) and names them as `act.sub` for the audit trail,
            // but an agent steered by injected text must not hold the admin tools or the exemptions an
            // admin has (it is the one caller the autonomy gate exists for). An admin who wants admin
            // authority uses their own token.
            false,
            ttl,
            Some(&run),
        )
        .map_err(|e| guard.sign_error(e))?;
    let expires_at = SystemTime::now() + Duration::from_secs(ttl);
    let expires = rfc3339(expires_at);
    let subject = format!("agent:{}", a.skill);

    // The gateway plays the runner's part: the run exists from here.
    let mut runner = json!({
        "run_id": run_id,
        "root_event_id": run.root_event_id,
        "harness": "workbench",
        "minted_by": "gateway",
        "requested_by": caller.subject,
        "agent": subject,
        "expires_at": expires,
        "max_attempts": 1,
    });
    if let Some(t) = &trace_id {
        runner["trace_id"] = json!(t);
    }
    let started = indexer
        .capture_event(NewEvent {
            event_id: Some(format!("run:{run_id}:started")),
            at: Some(rfc3339(SystemTime::now())),
            source: "escurel-gateway".to_owned(),
            mime: "application/json".to_owned(),
            label_skill: "escurel:run".to_owned(),
            instance_page_id: target_page_id.clone(),
            title: "run-started".to_owned(),
            body: json!({ "harness": "workbench", "expires_at": expires, "ttl_secs": ttl })
                .to_string(),
            provenance: Some(json!({ "runner": runner })),
            kind: EventKind::System,
            root_event_id: Some(run.root_event_id.clone()),
            run_id: Some(run_id.clone()),
        })
        .await;
    match started {
        Ok(stored) => {
            let _ = state.events_tx.send(Arc::new(stored));
        }
        Err(e) => tracing::warn!(error = %e, run_id, "mint_agent_token: run-started not written"),
    }
    tracing::info!(subject = %caller.subject, agent = %subject, run_id, ttl, "mint_agent_token: minted");
    Ok(json!({
        "token": token,
        "run_id": run_id,
        "root_event_id": run.root_event_id,
        "subject": subject,
        "expires_at": expires,
    }))
}

/// `mint_run_token`'s lifetime: a run's own budget, as the runner floors it.
const RUN_DEFAULT_TTL_SECS: u64 = 30 * 60;
const RUN_MIN_TTL_SECS: u64 = 60;
const RUN_MAX_TTL_SECS: u64 = 24 * 60 * 60;

#[derive(Deserialize)]
pub(super) struct MintRunTokenArgs {
    #[serde(default)]
    run_id: String,
    #[serde(default)]
    root_event_id: Option<String>,
    #[serde(default)]
    trace_id: Option<String>,
    #[serde(default)]
    skill: String,
    #[serde(default)]
    agent: Option<String>,
    #[serde(default)]
    grant: Option<String>,
    #[serde(default)]
    ttl_secs: Option<u64>,
}

/// A run id is an id (the runner's ULIDs), never a path or a claim separator.
fn is_run_id(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 128
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// Whether `caller` may have a token for run `run_id` of `skill`. A run
/// another identity started is that identity's (minting for it would let one
/// runner act as another's run and file into its lineage). A runner credential
/// must also have started the run itself, as a run of `skill`: without that
/// binding it could name any skill and collect that skill's write groups.
async fn check_run_binding(
    indexer: &Indexer,
    caller: &AclCaller<'_>,
    run_id: &str,
    skill: &str,
) -> Result<(), JsonRpcError> {
    const TOOL: &str = "mint_run_token";
    let started = indexer
        .get_event(&format!("run:{run_id}:started"))
        .await
        .map_err(|e| JsonRpcError::internal(format!("{TOOL}: {e}")))?;
    let refuse = |code: &'static str, why: String| {
        Err(JsonRpcError::forbidden(format!("{TOOL}: run `{run_id}` {why}")).with_code(code, false))
    };
    match started {
        Some(started)
            if escurel_index::captured_by(&started.provenance) != Some(caller.subject) =>
        {
            refuse(
                "run_not_yours",
                "was started by another identity".to_owned(),
            )
        }
        // An admin keeps the rule it always had: any run not left to another identity.
        _ if caller.is_admin => Ok(()),
        None => refuse(
            "run_unknown",
            "has no `run-started` from this caller (file it before asking for the run's token)"
                .to_owned(),
        ),
        Some(started) if started.provenance["runner"]["skill"].as_str() != Some(skill) => {
            refuse("run_not_yours", format!("is not a run of `{skill}`"))
        }
        Some(_) => Ok(()),
    }
}

/// `mint_run_token` (#828): a runner with no signing key of its own gets each
/// run's token here — exactly what a minting runner signs for itself
/// (`escurel-runner-core`'s `TokenSource`): an agent-profile token, or one
/// narrowed to the skill's write groups, or (an admin asking for it) the wide
/// admin shape, all naming the CALLER as `act.sub`.
///
/// The token carries the skill's write groups, read from the skill page — so
/// this is where a keyless runner's authority is bounded. A runner credential
/// gets a token only for a run it started itself (`run:<id>:started`, which
/// the runner files before it packages the run) of that very skill, and only
/// as an agent that lists the skill; a skill no page declares is refused
/// rather than minted groupless. A runner is never given the wide shape. An
/// admin may mint for any run another identity has not started. Writes no
/// `run-started`: the runner files its own lifecycle.
pub(super) async fn tool_mint_run_token(
    state: &AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    const TOOL: &str = "mint_run_token";
    let a: MintRunTokenArgs = parse_args(args, TOOL)?;
    let guard = MintGuard::check(TOOL, state, &caller)?;
    // The dispatch admin gate lets admins and runners in; this is the handler's own word on it.
    if !caller.may_keep_books() {
        return Err(JsonRpcError::forbidden(format!(
            "{TOOL}: only a runner's own credential (escurel:runner or admin) mints run tokens"
        )));
    }
    if !is_run_id(&a.run_id) {
        return Err(JsonRpcError::invalid_params(format!(
            "{TOOL}: `run_id` is 1..=128 characters of [A-Za-z0-9._-]"
        )));
    }
    if a.skill.trim().is_empty() {
        return Err(JsonRpcError::invalid_params(format!(
            "{TOOL}: `skill` is required (the run's label skill)"
        )));
    }
    let wide = match a.grant.as_deref() {
        None | Some("") | Some("narrowed") => false,
        Some("wide") => true,
        Some(other) => {
            return Err(JsonRpcError::invalid_params(format!(
                "{TOOL}: `grant` is `narrowed` or `wide`, got `{other}`"
            )));
        }
    };
    let ttl = guard.ttl(
        a.ttl_secs,
        RUN_DEFAULT_TTL_SECS,
        RUN_MIN_TTL_SECS..=RUN_MAX_TTL_SECS,
    )?;
    check_run_binding(indexer, &caller, &a.run_id, &a.skill).await?;
    let Some(skill) = indexer
        .skill(&a.skill)
        .await
        .map_err(|e| JsonRpcError::internal(format!("{TOOL}: {e}")))?
    else {
        return Err(JsonRpcError::invalid_params(format!(
            "{TOOL}: no skill page declares `{}` in this tenant",
            a.skill
        ))
        .with_code("skill_unknown", false));
    };
    let text = |v: &Option<String>| v.as_deref().filter(|s| !s.is_empty()).map(str::to_owned);
    let run = escurel_auth::MintRunClaims {
        run_id: a.run_id.clone(),
        root_event_id: text(&a.root_event_id).unwrap_or_else(|| a.run_id.clone()),
        trace_id: text(&a.trace_id),
    };
    let groups = escurel_index::write_groups(skill.acl.as_ref());
    let signer = guard.signer;
    let (token, subject) = match text(&a.agent) {
        Some(agent) => {
            let Some(profile) = indexer
                .agent_profile(&agent)
                .await
                .map_err(|e| JsonRpcError::internal(format!("{TOOL}: {e}")))?
            else {
                return Err(JsonRpcError::invalid_params(format!(
                    "{TOOL}: no usable agent page `{agent}` in this tenant"
                ))
                .with_code("agent_unknown", false));
            };
            // The agent page bounds which skills run as the agent: a token for a skill it does not
            // list would carry that skill's groups under the agent's name.
            if !profile.lists_skill(&a.skill) {
                return Err(JsonRpcError {
                    code: -32001,
                    message: format!(
                        "{TOOL}: agent `{agent}` does not list the skill `{}`",
                        a.skill
                    ),
                    data: None,
                }
                .with_code("agent_scope_denied", false));
            }
            let token = signer
                .mint_agent_profile(
                    caller.subject,
                    &agent,
                    &a.skill,
                    ttl,
                    Some(&run),
                    &groups,
                    profile.token_epoch,
                )
                .map_err(|e| guard.sign_error(e))?;
            (token, format!("agent:{agent}"))
        }
        None => {
            // The wide shape is the admin authority under the run's subject: an admin's to ask
            // for, never a runner credential's.
            let token = if wide && caller.is_admin {
                signer.mint_agent(caller.subject, &a.skill, ttl, Some(&run))
            } else {
                signer.mint_agent_narrowed(caller.subject, &a.skill, ttl, Some(&run), &groups)
            }
            .map_err(|e| guard.sign_error(e))?;
            (token, format!("agent:{}", a.skill))
        }
    };
    let expires = rfc3339(SystemTime::now() + Duration::from_secs(ttl));
    tracing::info!(subject = %caller.subject, agent = %subject, run_id = %a.run_id, ttl, "mint_run_token: minted");
    Ok(json!({
        "token": token,
        "run_id": run.run_id,
        "root_event_id": run.root_event_id,
        "subject": subject,
        "expires_at": expires,
    }))
}

/// `issue_agent_token`'s lifetime: long enough for a configured harness, bounded
/// so a forgotten one lapses; revocation is the `token_epoch`, not the expiry.
const AGENT_DEFAULT_TTL_SECS: u64 = 30 * 24 * 60 * 60;
const AGENT_MIN_TTL_SECS: u64 = 60 * 60;
const AGENT_MAX_TTL_SECS: u64 = 90 * 24 * 60 * 60;

#[derive(Deserialize)]
pub(super) struct IssueAgentTokenArgs {
    #[serde(default)]
    agent: String,
    #[serde(default)]
    ttl_secs: Option<u64>,
}

/// `issue_agent_token` (#829): an admin hands an EXTERNAL agent (Claude Code,
/// Codex, Multica) a revocable bearer that runs as the agent profile `agent`:
/// `sub: agent:<id>`, the admin as `act.sub`, `escurel:agent` plus the write
/// groups of the skills the agent lists, and the `agent` claim — so its
/// `scopes.tools` / `scopes.write` confine it at dispatch exactly as they do a
/// run, and `/ws`, `/ingest` and `/blob` refuse it. No run claims, no skill.
/// Revoked by the agent page's `token_epoch`. The token is returned once and
/// never logged.
pub(super) async fn tool_issue_agent_token(
    state: &AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    const TOOL: &str = "issue_agent_token";
    let a: IssueAgentTokenArgs = parse_args(args, TOOL)?;
    let guard = MintGuard::check(TOOL, state, &caller)?;
    if !caller.is_admin {
        return Err(JsonRpcError::forbidden(format!(
            "{TOOL}: only an admin issues agent tokens"
        )));
    }
    let ttl = guard.ttl(
        a.ttl_secs,
        AGENT_DEFAULT_TTL_SECS,
        AGENT_MIN_TTL_SECS..=AGENT_MAX_TTL_SECS,
    )?;
    let agent = a.agent.trim();
    let profile = indexer
        .agent_profile(agent)
        .await
        .map_err(|e| JsonRpcError::internal(format!("{TOOL}: {e}")))?
        .ok_or_else(|| {
            JsonRpcError::invalid_params(format!(
                "{TOOL}: no usable agent page `{agent}` in this tenant (missing or archived)"
            ))
            .with_code("agent_unknown", false)
        })?;
    // An epoch far past the clock is a malformed page (hand-written, or not Unix seconds): say so
    // rather than hand out a token dated into the future. Revokes in quick succession move it
    // ahead by a second each, which this leaves room for.
    if profile
        .token_epoch
        .is_some_and(|epoch| epoch > unix_now() + MAX_EPOCH_LEAD_SECS)
    {
        return Err(JsonRpcError::invalid_params(format!(
            "{TOOL}: agent `{agent}` has a `token_epoch` in the future; fix the page (it is Unix \
             seconds)"
        ))
        .with_code("agent_token_epoch_invalid", false));
    }
    let mut groups: Vec<String> = Vec::new();
    for skill in &profile.skills {
        for g in indexer
            .skill_write_groups(skill)
            .await
            .map_err(|e| JsonRpcError::internal(format!("{TOOL}: {e}")))?
        {
            if !groups.contains(&g) {
                groups.push(g);
            }
        }
    }
    let token = guard
        .signer
        .mint_external_agent(caller.subject, agent, ttl, &groups, profile.token_epoch)
        .map_err(|e| guard.sign_error(e))?;
    let expires = rfc3339(SystemTime::now() + Duration::from_secs(ttl));
    // The token itself is never logged: who issued what, for how long, is.
    tracing::info!(subject = %caller.subject, agent = %agent, ttl, "issue_agent_token: issued");
    Ok(json!({
        "token": token,
        "agent": agent,
        "subject": format!("agent:{agent}"),
        "expires_at": expires,
    }))
}

/// How far ahead of the gateway's clock an agent's `token_epoch` may run
/// before `issue_agent_token` calls the page malformed.
const MAX_EPOCH_LEAD_SECS: u64 = 60 * 60;

fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

#[derive(Deserialize)]
pub(super) struct RevokeAgentTokensArgs {
    #[serde(default)]
    agent: String,
}

/// `revoke_agent_tokens` (#829): every token issued so far for the agent —
/// external tokens and run tokens alike — is refused from the next call on.
///
/// The gateway owns the epoch: `max(now + 1, current + 1)` on ITS clock, so a
/// client's clock cannot leave recent tokens valid, and strictly increasing,
/// so revoke → issue → revoke in one second still refuses the token issued in
/// between (whose `iat` was raised to the first epoch). Written as a one-line
/// change to the page (its formatting and comments are kept) through
/// `update_page` with a content-hash guard, so a concurrent edit is retried
/// against, never overwritten, and the page is validated like any write.
pub(super) async fn tool_revoke_agent_tokens(
    state: &AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    write_acl: crate::server::WriteAclMode,
    args: Value,
) -> Result<Value, JsonRpcError> {
    const TOOL: &str = "revoke_agent_tokens";
    const ATTEMPTS: usize = 3;
    let a: RevokeAgentTokensArgs = parse_args(args, TOOL)?;
    if !caller.is_admin || caller.is_machine() {
        return Err(JsonRpcError::forbidden(format!(
            "{TOOL}: only an admin's own credential revokes agent tokens"
        ))
        .with_code("admin_required", false));
    }
    let agent = a.agent.trim();
    let unknown = || {
        JsonRpcError::invalid_params(format!(
            "{TOOL}: no usable agent page `{agent}` in this tenant (missing or archived)"
        ))
        .with_code("agent_unknown", false)
    };
    let page_id = escurel_types::agent_profile::agent_page_id(agent);
    for _ in 0..ATTEMPTS {
        let profile = indexer
            .agent_profile(agent)
            .await
            .map_err(|e| JsonRpcError::internal(format!("{TOOL}: {e}")))?
            .ok_or_else(unknown)?;
        let content = indexer
            .read_page_markdown(&page_id)
            .await
            .map_err(|e| JsonRpcError::internal(format!("{TOOL}: {e}")))?
            .ok_or_else(unknown)?;
        // A malformed epoch already revokes everything (it reads as the maximum); the next one is
        // well-formed and past the clock.
        let current = profile.token_epoch.filter(|e| *e != u64::MAX);
        let epoch = (unix_now() + 1).max(current.map_or(0, |e| e.saturating_add(1)));
        let patched =
            escurel_md::set_frontmatter_scalar(&content, "token_epoch", &epoch.to_string())
                .map_err(|e| JsonRpcError::internal(format!("{TOOL}: {e}")))?;
        let base = {
            use sha2::{Digest, Sha256};
            format!("{:x}", Sha256::digest(content.as_bytes()))
        };
        let wrote = super::tools_write::tool_update_page_ungated(
            state,
            indexer,
            caller,
            write_acl,
            json!({ "page_id": page_id, "content": patched, "base_sha256": base }),
        )
        .await?;
        if wrote["ok"] == json!(true) {
            tracing::info!(subject = %caller.subject, agent = %agent, epoch, "revoke_agent_tokens: revoked");
            return Ok(json!({
                "agent": agent,
                "page_id": page_id,
                "token_epoch": epoch,
                "new_version": wrote.get("new_version").cloned().unwrap_or(Value::Null),
            }));
        }
        let conflict = wrote["issues"]
            .as_array()
            .is_some_and(|i| i.iter().any(|i| i["code"] == "conflict"));
        if !conflict {
            return Err(JsonRpcError::invalid_params(format!(
                "{TOOL}: the agent page was not updated: {}",
                wrote["issues"]
            ))
            .with_code("validation_failed", false));
        }
    }
    Err(JsonRpcError::internal(format!(
        "{TOOL}: the agent page kept changing under the revoke; try again"
    ))
    .with_code("conflict", true))
}

#[derive(Deserialize)]
pub(super) struct MintUserTokenArgs {
    #[serde(default)]
    channel: String,
    #[serde(default)]
    tenant_id: String,
    #[serde(default)]
    aad_object_id: String,
    #[serde(default)]
    user_id: Option<String>,
    #[serde(default)]
    email: Option<String>,
    #[serde(default)]
    upn: Option<String>,
    #[serde(default)]
    conversation: Option<escurel_types::chat_channel::ConversationRef>,
    /// The inbound activity's Bot Framework bearer, forwarded verbatim (#835).
    #[serde(default)]
    activity_token: Option<String>,
    /// The activity's `serviceUrl`: the connector the token is bound to.
    #[serde(default)]
    service_url: Option<String>,
}

/// Who asked, in the terms the rest of the mint keys on: the bridge's
/// account, or — with the gateway's Teams check (#835) — Microsoft's.
struct Asker {
    tenant_id: String,
    aad_object_id: String,
    email: Option<String>,
    upn: Option<String>,
}

impl Asker {
    fn asserted(a: &MintUserTokenArgs) -> Self {
        let present = |v: &Option<String>| v.clone().filter(|v| !v.trim().is_empty());
        Self {
            tenant_id: a.tenant_id.clone(),
            aad_object_id: a.aad_object_id.clone(),
            email: present(&a.email),
            upn: present(&a.upn),
        }
    }

    /// Microsoft's answer for the turn, refusing a bridge whose account of
    /// any field disagrees with it (`identity_mismatch`).
    async fn verified(
        tool: &str,
        teams: &crate::teams_verify::TeamsVerifier,
        a: &MintUserTokenArgs,
        conversation_id: &str,
        served_tenant: Option<&str>,
    ) -> Result<Self, JsonRpcError> {
        use crate::teams_verify::TeamsVerifyError as E;
        use escurel_types::chat_channel::mint_codes;
        let member = teams
            .member(
                a.activity_token.as_deref(),
                a.service_url.as_deref().unwrap_or_default(),
                conversation_id,
                a.user_id.as_deref().unwrap_or_default(),
            )
            .await
            .map_err(|e| match &e {
                E::Unverified(why) => {
                    tracing::warn!(bridge_says = %a.aad_object_id, why = %why,
                        "mint_user_token: the Teams activity could not be verified");
                    JsonRpcError::forbidden(format!("{tool}: {e}"))
                        .with_code(mint_codes::ACTIVITY_UNVERIFIED, false)
                }
                E::NotInConversation => JsonRpcError::forbidden(format!("{tool}: {e}"))
                    .with_code(mint_codes::NOT_IN_CONVERSATION, false),
                E::Unavailable(_) => JsonRpcError {
                    code: -32000,
                    message: format!("{tool}: {e}"),
                    data: None,
                }
                .with_code(mint_codes::DIRECTORY_UNAVAILABLE, true),
                E::Misconfigured(_) => JsonRpcError::internal(format!("{tool}: {e}"))
                    .with_code(mint_codes::TEAMS_MISCONFIGURED, false),
            })?;
        let Some(aad_object_id) = member.aad_object_id else {
            return Err(JsonRpcError::invalid_params(format!(
                "{tool}: Teams names no Entra object id for this sender"
            ))
            .with_code(mint_codes::NO_PRINCIPAL, false));
        };
        let asserted = Self::asserted(a);
        // The tenant is never the bridge's (crew F4): Microsoft's, else the one tenant Graph
        // serves, else nobody can say — and a template's `{tenantId}` must not be bridge-chosen.
        let Some(tenant_id) = member
            .tenant_id
            .or_else(|| served_tenant.map(str::to_owned))
        else {
            tracing::warn!(
                "mint_user_token: Teams names no tenant for the sender and no Graph \
                tenant is served"
            );
            return Err(JsonRpcError::forbidden(format!(
                "{tool}: Teams names no tenant for this sender, so the asserted `tenant_id` \
                 cannot be checked"
            ))
            .with_code(mint_codes::IDENTITY_MISMATCH, false));
        };
        // Every field the bridge asserts must be Microsoft's.
        for (field, said, truth) in [
            (
                "aad_object_id",
                Some(&asserted.aad_object_id),
                Some(&aad_object_id),
            ),
            ("tenant_id", Some(&asserted.tenant_id), Some(&tenant_id)),
            ("email", asserted.email.as_ref(), member.email.as_ref()),
            ("upn", asserted.upn.as_ref(), member.upn.as_ref()),
        ] {
            if let Some(said) = said.filter(|v| !v.is_empty())
                && !truth.is_some_and(|t| t.eq_ignore_ascii_case(said))
            {
                tracing::warn!(
                    field,
                    "mint_user_token: the bridge's account of the sender is not \
                    Microsoft's"
                );
                return Err(JsonRpcError::forbidden(format!(
                    "{tool}: the asserted `{field}` is not the one Teams knows this sender by"
                ))
                .with_code(mint_codes::IDENTITY_MISMATCH, false));
            }
        }
        Ok(Self {
            tenant_id,
            aad_object_id,
            email: member.email,
            upn: member.upn,
        })
    }
}

/// A mint refused by a rate cap: retryable, with when to come back.
/// `scope` is `credential` or `asker`: a bridge may wait out a short
/// credential cap, never an asker's (crew F16).
fn rate_limited(tool: &str, scope: &str, wait: Duration) -> JsonRpcError {
    let whose = if scope == "credential" {
        "this bridge credential"
    } else {
        "this asker"
    };
    let mut e = JsonRpcError {
        code: -32000,
        message: format!("{tool}: too many mints for {whose}; try again shortly"),
        data: None,
    }
    .with_code(escurel_types::chat_channel::mint_codes::RATE_LIMITED, true);
    if let Some(data) = e.data.as_mut() {
        data["retry_after_secs"] = json!(wait.as_secs_f64().ceil().max(1.0) as u64);
        data["scope"] = json!(scope);
    }
    tracing::warn!(whose, "mint_user_token: rate limited");
    e
}

/// `mint_user_token` (#830): a chat bridge, on its own `escurel:bridge`
/// credential, gets the token for ONE turn here instead of signing it itself.
///
/// The gateway decides everything about it: the subject (the principal
/// template, `ESCUREL_AUTH_BRIDGE_PRINCIPAL_TEMPLATE`), the groups (the union of
/// the asker's memberships in every configured directory — Microsoft Graph,
/// Google, Okta — mapped and cached by [`crate::group_directory`]), and,
/// in a group chat or a channel, whether to answer at all — such a turn acts
/// as the group principal an admin mapped the conversation to (`chat-channel`
/// pages), with the asker as `act.sub`, and only when the asker is a member of
/// that group. The token is a bridge TURN (the verifier confines it to the
/// bridge gate's tools, <= 900 s, never admin) and is returned, never logged.
pub(super) async fn tool_mint_user_token(
    state: &AppState,
    indexer: &Indexer,
    caller: AclCaller<'_>,
    args: Value,
) -> Result<Value, JsonRpcError> {
    use escurel_types::chat_channel::{ConversationKind, mint_codes};
    const TOOL: &str = "mint_user_token";
    /// The one channel whose senders a directory can look up.
    const CHANNEL: &str = "msteams";
    let a: MintUserTokenArgs = parse_args(args, TOOL)?;
    let guard = MintGuard::check(TOOL, state, &caller)?;
    if caller.service != Some(escurel_types::service_role::ServiceRole::Bridge) {
        return Err(JsonRpcError::forbidden(format!(
            "{TOOL}: only a chat bridge's own credential (escurel:bridge) mints user tokens"
        ))
        .with_code(mint_codes::BRIDGE_REQUIRED, false));
    }
    let Some(mint) = state.bridge_mint.as_deref() else {
        return Err(JsonRpcError::invalid_params(format!(
            "{TOOL}: this gateway does not mint for a chat bridge (set \
             ESCUREL_AUTH_BRIDGE_PRINCIPAL_TEMPLATE)"
        ))
        .with_code(mint_codes::UNSUPPORTED, false));
    };
    // Before anything is asked of a directory or a connector (#835).
    mint.limits
        .admit_credential(caller.subject)
        .map_err(|wait| rate_limited(TOOL, "credential", wait))?;
    if a.channel != CHANNEL {
        return Err(JsonRpcError::invalid_params(format!(
            "{TOOL}: `channel` is `{CHANNEL}` (the one channel with a directory lookup)"
        )));
    }
    let conv = a.conversation.clone().unwrap_or_default();
    let who = match &mint.teams {
        None => Asker::asserted(&a),
        Some(teams) => {
            if let Some(why) = crate::teams_verify::kind_disagrees(&conv) {
                tracing::warn!(
                    why,
                    "mint_user_token: the turn's conversation kind is not its id's"
                );
                return Err(JsonRpcError::forbidden(format!(
                    "{TOOL}: the asserted conversation kind `{}` disagrees with its Teams id: {why}",
                    conv.kind.as_str()
                ))
                .with_code(mint_codes::IDENTITY_MISMATCH, false));
            }
            Asker::verified(TOOL, teams, &a, &conv.id, mint.graph_tenant.as_deref()).await?
        }
    };
    // With Graph configured, its Entra tenant is the only one whose object ids mean anything here.
    if let Some(tenant) = mint.graph_tenant.as_deref()
        && who.tenant_id != tenant
    {
        return Err(JsonRpcError::forbidden(format!(
            "{TOOL}: Entra tenant `{}` is not the one this gateway looks people up in",
            who.tenant_id
        ))
        .with_code(mint_codes::TENANT_NOT_SERVED, false));
    }
    if !crate::group_directory::is_object_id(&who.aad_object_id) {
        return Err(JsonRpcError::invalid_params(format!(
            "{TOOL}: `aad_object_id` is the sender's Entra object id"
        )));
    }
    let asker = escurel_types::bridge::principal_for(
        &mint.principal_template,
        Some(&who.aad_object_id),
        a.user_id.as_deref(),
        Some(&who.tenant_id),
    )
    .map_err(|why| {
        JsonRpcError::invalid_params(format!(
            "{TOOL}: no escurel principal for this sender: {why}"
        ))
        .with_code(mint_codes::NO_PRINCIPAL, false)
    })?;
    mint.limits
        .admit_asker(&asker)
        .map_err(|wait| rate_limited(TOOL, "asker", wait))?;
    mint.limits.note_asker(caller.subject, &asker);
    // A shared conversation needs its mapping before anything is asked of Graph: an unmapped
    // chat is declined the same way whoever writes in it.
    let group = match conv.kind {
        ConversationKind::Personal => None,
        // Without a directory nobody's membership can be checked, so no shared chat is answered.
        ConversationKind::Group | ConversationKind::Channel if mint.directories.is_empty() => {
            return Err(JsonRpcError::forbidden(format!(
                "{TOOL}: this gateway has no group directory (ESCUREL_AUTH_GROUP_DIRECTORIES), so \
                 it answers 1:1 chats only"
            ))
            .with_code(mint_codes::NO_DIRECTORY, false));
        }
        ConversationKind::Group | ConversationKind::Channel => {
            let mappings = indexer
                .chat_channel_mappings(&a.channel, &conv)
                .await
                .map_err(|e| JsonRpcError::internal(format!("{TOOL}: {e}")))?;
            let mut groups: Vec<&str> = mappings.iter().map(|m| m.group.as_str()).collect();
            groups.sort_unstable();
            groups.dedup();
            match groups.as_slice() {
                [] => {
                    let why = match conv.mapping_hint() {
                        Some(ids) => format!(
                            "this {} is not mapped to an escurel group; an admin maps it with a \
                             `chat-channel` page ({ids})",
                            conv.kind.as_str()
                        ),
                        None => {
                            tracing::warn!(conversation = %conv.id,
                                "mint_user_token: a channel turn named no team or channel id");
                            "this channel cannot be mapped: the turn names no team and channel id"
                                .to_owned()
                        }
                    };
                    return Err(JsonRpcError::forbidden(format!("{TOOL}: {why}"))
                        .with_code(mint_codes::UNMAPPED, false));
                }
                [g] => Some((*g).to_owned()),
                _ => {
                    return Err(JsonRpcError::forbidden(format!(
                        "{TOOL}: this {} is mapped to more than one group ({}); an admin keeps \
                         one `chat-channel` page for it",
                        conv.kind.as_str(),
                        groups.join(", ")
                    ))
                    .with_code(mint_codes::AMBIGUOUS, false));
                }
            }
        }
    };
    let user = crate::group_directory::DirectoryUser {
        object_id: Some(who.aad_object_id.clone()),
        email: who.email,
        upn: who.upn,
    };
    // The subject comes from the object id, the email-keyed groups from the email: one person
    // must hold both, or a bridge could pair someone's identity with someone else's groups.
    mint.directories
        .verify_identity(&user)
        .await
        .map_err(|e| identity_refusal(TOOL, &e))?;
    let groups = mint
        .directories
        .groups_from_directory(&user)
        .await
        .map_err(|e| {
            JsonRpcError {
                code: -32000,
                message: format!(
                    "{TOOL}: the group directory cannot be reached ({e}); try again shortly"
                ),
                data: None,
            }
            .with_code(mint_codes::DIRECTORY_UNAVAILABLE, true)
        })?;
    let ttl = escurel_types::bridge::MAX_TTL_SECS;
    let (subject, roles, act) = match group {
        None => (asker.clone(), groups, None),
        Some(g) => {
            // A stranger added to a mapped chat must not borrow the group's access. Membership is the
            // union over every directory, like the 1:1 groups.
            if !groups.contains(&g) {
                return Err(JsonRpcError::forbidden(format!(
                    "{TOOL}: the sender is not a member of `{g}`, the group this {} acts as",
                    conv.kind.as_str()
                ))
                .with_code(mint_codes::NOT_MEMBER, false));
            }
            (
                format!("{}{g}", escurel_types::chat_channel::GROUP_SUBJECT_PREFIX),
                vec![g],
                Some(asker.as_str()),
            )
        }
    };
    let token = guard
        .signer
        .mint_bridge_turn(&subject, &a.channel, &roles, act, ttl)
        .map_err(|e| guard.sign_error(e))?;
    let expires = rfc3339(SystemTime::now() + Duration::from_secs(ttl));
    tracing::info!(bridge = %caller.subject, %subject, asker = %asker,
        kind = conv.kind.as_str(), groups = roles.len(), "mint_user_token: minted");
    Ok(json!({
        "token": token,
        "subject": subject,
        "asker": asker,
        "conversation_kind": conv.kind.as_str(),
        "expires_at": expires,
    }))
}

/// A failed identity binding as the tool's refusal.
fn identity_refusal(tool: &str, e: &crate::group_directory::IdentityError) -> JsonRpcError {
    use crate::group_directory::IdentityError as E;
    use escurel_types::chat_channel::mint_codes;
    match e {
        E::Unknown => JsonRpcError::invalid_params(format!("{tool}: {e}"))
            .with_code(mint_codes::NO_PRINCIPAL, false),
        E::Mismatch(_) => JsonRpcError::forbidden(format!("{tool}: {e}"))
            .with_code(mint_codes::IDENTITY_MISMATCH, false),
        E::Unavailable(_) | E::Unverified(_) => JsonRpcError {
            code: -32000,
            message: format!("{tool}: the group directory cannot check the sender ({e})"),
            data: None,
        }
        .with_code(
            mint_codes::DIRECTORY_UNAVAILABLE,
            matches!(e, E::Unavailable(_)),
        ),
    }
}

/// Close every gateway-minted run whose token has lapsed with no terminal:
/// `run-finished { status: "expired" }`, first-writer-wins on the id. The
/// set is read from the events (H4), so it survives a restart.
pub(crate) async fn sweep_expired_minted_runs(state: &AppState) {
    let Some(indexer) = state
        .indexer
        .as_ref()
        .map(escurel_index::IndexerHandle::current)
    else {
        return;
    };
    let now = SystemTime::now();
    let due = match indexer.expired_gateway_runs(&rfc3339(now)).await {
        Ok(due) => due,
        Err(e) => {
            tracing::warn!(error = %e, "mint_agent_token: expiry sweep could not read the runs");
            return;
        }
    };
    for run in due {
        let finished = indexer
            .capture_event(NewEvent {
                event_id: Some(format!("run:{}:finished", run.run_id)),
                at: Some(rfc3339(now)),
                source: "escurel-gateway".to_owned(),
                mime: "application/json".to_owned(),
                label_skill: "escurel:run".to_owned(),
                instance_page_id: run.instance_page_id.clone(),
                title: "run-finished".to_owned(),
                body: json!({
                    "status": "expired",
                    "attempts": 0,
                    "held": false,
                    "summary": "the agent token lapsed without a terminal",
                    "reason": "expired",
                })
                .to_string(),
                provenance: Some(json!({ "runner": {
                    "run_id": run.run_id,
                    "root_event_id": run.root_event_id,
                    "harness": "workbench",
                    "minted_by": "gateway",
                    "attempt": 0,
                } })),
                kind: EventKind::System,
                root_event_id: run.root_event_id.clone(),
                run_id: Some(run.run_id.clone()),
            })
            .await;
        match finished {
            Ok(stored) => {
                let _ = state.events_tx.send(Arc::new(stored));
                tracing::info!(run_id = %run.run_id, "mint_agent_token: run expired");
            }
            Err(e) => {
                tracing::warn!(error = %e, run_id = %run.run_id, "mint_agent_token: expiry not written")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rfc3339_formats_the_epoch_and_a_known_instant() {
        assert_eq!(rfc3339(UNIX_EPOCH), "1970-01-01T00:00:00Z");
        // 2026-09-22T10:00:00Z
        let t = UNIX_EPOCH + Duration::from_secs(1_790_071_200);
        assert_eq!(rfc3339(t), "2026-09-22T10:00:00Z");
    }
}
