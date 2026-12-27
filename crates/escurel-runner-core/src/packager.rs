//! The context packager — "skills as instructions + tools" (#150).
//!
//! Lifecycle step 5 of
//! [`docs/contract/agent-orchestration.md`](https://github.com/DataZooDE/escurel/blob/main/docs/contract/agent-orchestration.md)
//! turns a [`Trigger`] into a [`TaskContext`]:
//!
//! - **Instructions** = the `label_skill` page body, fetched via
//!   `resolve("[[<label_skill>]]")` → `expand` over the client's `/mcp`
//!   surface. The packager prepends a short task framing and appends the
//!   triggering event's payload (title + body).
//! - **Input** = the event payload + the target instance's current state
//!   (`expand(instance_page_id)`) + its `list_events` history. When the
//!   trigger has no instance yet, the input notes the agent must create one.
//! - **Toolset pointer** = the gateway `/mcp` endpoint (config
//!   `gateway_url` → `<base>/mcp`) + a tenant-scoped bearer token, plus the
//!   narrowed [`allowed_tools`](TaskContext::allowed_tools) surface.
//!
//! Per the contract the packager only **reads** through the client
//! (`resolve`/`expand`/`list_events`); writes flow later through the
//! harness's own `/mcp` tool calls.

use escurel_client::{Client, ExpandRequest, ListEventsRequest, ListInboxRequest, ResolveRequest};
use escurel_types::Event;
use secrecy::{ExposeSecret, SecretString};

use crate::{RunnerConfig, Trigger};

mod chat;
pub use chat::{CHAT_REQUIRES_RUN_TOKENS, bound_page_id, chat_run_token, chat_tools};

/// The narrowed agent tool surface a packaged run is allowed to call —
/// the read tools plus the write-capable subset
/// (`validate`/`update_page`/`assign_event`/`capture_event`) named by the
/// contract's "Skills as instructions + tools" section. This is the
/// `allowedTools` list handed to the harness's MCP config.
pub const ALLOWED_TOOLS: &[&str] = &[
    // read surface
    "list_skills",
    "list_instances",
    "resolve",
    "expand",
    "neighbours",
    "search",
    "list_events",
    "list_inbox",
    "list_messages",
    // write-capable subset
    "validate",
    "update_page",
    "append_message",
    "capture_event",
    "assign_event",
    "report_progress",
];

/// The narrowed tool surface for a run that must NOT commit: the read
/// surface + `validate` + `create_draft`, and nothing that lands bytes.
///
/// `update_page` is absent, so a review run cannot write the page even if
/// the model decides to. `assign_event` is absent too, and that is the part
/// worth stating: the event stays in the inbox until a human promotes the
/// draft, because marking it `processed` would say the knowledge base has
/// absorbed something it has not. `capture_event` is absent for the same
/// reason `WORKFLOW_STEP_TOOLS` denies it — a run that cannot land its own
/// write must not be able to fan out others.
pub const REVIEW_TOOLS: &[&str] = &[
    "list_skills",
    "list_instances",
    "resolve",
    "expand",
    "neighbours",
    "search",
    "list_events",
    "list_inbox",
    "list_messages",
    "validate",
    "create_draft",
    "append_message",
    "report_progress",
];

/// What a skill's `autonomy:` declaration means for a run.
///
/// escurel has published this per skill on `list_skills` since #360 and
/// enforced nothing — the doc comment says so outright: it "reports what the
/// page declares, so a client can render the gate". Every client rendered it
/// differently or not at all, and the runner committed regardless. This is
/// where the declaration becomes behaviour.
///
/// `confirm` and `review` differ in what a HUMAN is asked, not in what the
/// runner may write: both mean "do not land it". `Confirm` is carried
/// through to the run's record so the workbench knows to notify.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Autonomy {
    /// The agent commits directly.
    Auto,
    /// The agent produces a draft; a human lands it.
    Review,
    /// As `Review`, and the human is to be asked explicitly (workbench
    /// backend P2-7): the run says `autonomy: confirm` on its events.
    Confirm,
}

impl Autonomy {
    /// Read a skill page's `autonomy:` frontmatter.
    ///
    /// **Absent is `Auto`, unrecognised is `Review`.** Absent follows the
    /// gateway, which treats a skill with no `autonomy:` as auto: the runner
    /// held such a skill's writes for review while the gateway let a person's
    /// land, and two defaults for one key is a contradiction (BRD chat-agent
    /// Q2, owner decision 2026-10-25). A value that is present but not
    /// understood (`atuo:`) still holds for review — a typo must not commit
    /// without a gate.
    #[must_use]
    pub fn from_frontmatter(frontmatter: &serde_json::Value) -> Self {
        match frontmatter.get("autonomy") {
            // Absent: the gateway's default, auto (one default for both sides,
            // owner decision 2026-10-25).
            None | Some(serde_json::Value::Null) => Self::Auto,
            Some(v) => match v.as_str() {
                Some("auto") => Self::Auto,
                Some("confirm") => Self::Confirm,
                _ => Self::Review,
            },
        }
    }

    /// The tool surface a run under this policy may call.
    #[must_use]
    pub fn tools(self) -> &'static [&'static str] {
        match self {
            Self::Auto => ALLOWED_TOOLS,
            Self::Review | Self::Confirm => REVIEW_TOOLS,
        }
    }
}

/// The narrowed tool surface for a **workflow step** agent (`§7`, injection
/// containment). A step agent's job is to write its phase's `produces:`
/// instance and nothing else, so it gets the read surface + `validate` +
/// `update_page` + `append_message`, but is **denied `capture_event` and
/// `assign_event`** — the event surface. The runner (not the agent) owns
/// every decision to emit or assign an event, so a step reading an untrusted
/// fetched page cannot capture an event to steer the run's phase sequence.
/// (The reducer is instance-driven and ignores agent-captured events anyway;
/// this is defence in depth.)
pub const WORKFLOW_STEP_TOOLS: &[&str] = &[
    "list_skills",
    "list_instances",
    "resolve",
    "expand",
    "neighbours",
    "search",
    "list_events",
    "list_inbox",
    "list_messages",
    "validate",
    "update_page",
    "append_message",
    "report_progress",
];

/// The paragraph every packaging ends with (workbench backend FR-P-2): the
/// agent is told to report its plan through `report_progress`, which the
/// gateway files as `run-progress` events for the humans watching the run.
/// Present on every autonomy and on workflow steps — it is bookkeeping, not
/// a write, and a harness that cannot narrow tools (agy) may still call it.
/// The tool surface of a plan-mode run: the review surface minus every
/// write — no `create_draft`, no `append_message` — so the harness can
/// read, think and `report_progress`, and nothing else.
#[must_use]
pub fn plan_tools() -> Vec<&'static str> {
    REVIEW_TOOLS
        .iter()
        .copied()
        .filter(|t| !matches!(*t, "create_draft" | "append_message"))
        .collect()
}

/// Appended to the instructions of a plan-mode run.
pub const PLAN_PARAGRAPH: &str = "\n\n## Plan only\n\n\
    This is a PLANNING run. Do not write anything: no page, no draft, no message. \
    Read what you need, then call `report_progress` ONCE with the whole plan you \
    would follow — 3 to 8 concrete steps, each with status `pending`, plus a concise \
    Markdown `note` summarizing the recommendation and risks — and stop. \
    Format your final response as scannable Markdown (no raw JSON dumps) using:\n\
    - `### Recommendation`\n\
    - `### Proposed Steps` (numbered list)\n\
    - `### Risks & Open Questions` (bullets)\n\
    Reference existing records with `[[skill::slug]]` wikilinks. \
    A human reviews the plan and may start a run that executes it.";

/// Appended to instructions for non-plan runs so run summaries stay scannable.
pub const SUMMARY_PROTOCOL: &str = "\n\n## Final response format\n\n\
    Conclude with a concise, scannable Markdown summary (no raw JSON dumps): \
    `### Outcome`, a short bulleted list of changes with `[[skill::slug]]` links \
    to referenced or updated records, and `### Follow-ups` if anything needs human review.";

pub const PROGRESS_PARAGRAPH: &str = "\n\n## Report your plan\n\n\
Before you act, call `report_progress` with your whole plan as a list of \
`{step, status}` (status: pending | in_progress | completed | blocked). Call \
it again whenever a step's status changes, sending the whole plan each time. \
It is bookkeeping for the humans watching this run and never changes what \
you may write.";

/// How many of an instance's recent events to fold into the input. The
/// agent gets enough history to act without drowning in it; the instance
/// page itself is the authoritative current state.
const EVENT_HISTORY_LIMIT: u32 = 20;

/// Errors raised while packaging a [`Trigger`] into a [`TaskContext`].
#[derive(Debug, thiserror::Error)]
pub enum PackageError {
    /// A read call against the gateway's `/mcp` surface failed.
    #[error("gateway call {call} failed: {source}")]
    Client {
        /// The logical step that failed (`resolve` / `expand` /
        /// `list_events`).
        call: &'static str,
        /// The underlying transport/protocol error.
        #[source]
        source: escurel_client::Error,
    },
    /// `resolve("[[<label_skill>]]")` did not resolve to a page — the
    /// skill named by the trigger does not exist in the tenant store, so
    /// there are no instructions to package.
    #[error("label_skill {skill:?} did not resolve to a skill page")]
    SkillNotFound {
        /// The unresolved skill name.
        skill: String,
    },
    /// The runner is not configured with a tenant-scoped token, so the
    /// packaged toolset pointer would carry no usable bearer.
    #[error(
        "no runner credential configured; set ESCUREL_RUNNER_TOKEN, or \
         ESCUREL_RUNNER_AUTH_ISSUER + ESCUREL_RUNNER_AUTH_SIGNING_KEY to mint one"
    )]
    MissingToken,
    /// A credential is configured but could not be minted.
    #[error("could not mint the runner's gateway bearer: {0}")]
    Auth(String),
    /// The gateway did not mint the run's token (`mint_run_token`, #828) for a
    /// reason other than "this gateway cannot mint": a timeout, a 5xx, a
    /// refusal. Retryable, and never answered by handing the harness the
    /// runner's own bearer instead.
    #[error("the gateway did not mint the run's token: {0}")]
    RunToken(String),
    /// A WORKFLOW run's board carries no `requested_by` (crew final-review F2):
    /// the run must execute as the requester, and falling back to the runner's
    /// admin bearer would reinstate the confused deputy. Fail the run instead of
    /// running it with more authority than the requester had.
    #[error("workflow run {run:?} has no requester on its board; refusing to run as the runner")]
    MissingRequester {
        /// The run board page id.
        run: String,
    },
    /// A chat run needs a run token minted for the asker (the reply rule
    /// #785 accepts nothing else), and this runner holds a static bearer.
    #[error("chat_requires_run_tokens: a chat run needs a minting runner")]
    ChatRequiresRunTokens,
    /// A chat event whose asker is unknown: not captured by a person acting
    /// as themselves or through a chat bridge. Answering it would need
    /// someone else's rights.
    #[error("chat event has no asker (captured_by, without a non-bridge captured_via)")]
    ChatAskerUnknown,
    /// The turn the chat event names is not in the group's recent history.
    #[error("chat turn {msg_id:?} not found in the conversation")]
    ChatTurnNotFound {
        /// The `user_msg_id` the event named.
        msg_id: String,
    },
}

/// The packaged unit of work handed to a harness adapter: the skill body as
/// instructions, the event + instance state as input, and a pointer at the
/// gateway `/mcp` toolset with a scoped bearer.
///
/// The bearer is held opaque in a [`SecretString`] and a manual [`Debug`]
/// impl redacts it, so logging a `TaskContext` never leaks the token.
#[derive(Clone)]
pub struct TaskContext {
    /// The agent's instructions: the task framing + the resolved skill
    /// body + the triggering event payload.
    pub instructions: String,
    /// The agent's input: the event payload + the target instance's
    /// current state + its event history (or a "create a new instance"
    /// note when the trigger has no instance yet).
    pub input: String,
    /// The gateway `/mcp` endpoint the harness declares as its MCP server.
    pub mcp_endpoint: String,
    /// The narrowed tool surface the run may call (see [`ALLOWED_TOOLS`]).
    pub allowed_tools: Vec<String>,
    /// What the triggering skill's `autonomy:` declared. The reconciler
    /// reads it to know WHAT to confirm — a landed write, or a held one —
    /// and the dispatch loop reads it to know that a held write must not
    /// cascade.
    pub autonomy: Autonomy,
    /// The run's cancel handle (workbench backend P2-3a): a subprocess
    /// harness stops its child on it, an in-process one checks it between
    /// turns. `None` = not cancellable (tests, one-off packaging).
    pub cancel: Option<crate::Cancel>,
    /// The run's injections (#820): messages a human sends the live
    /// session, for a harness that `supports_inject`. `None` = nothing can
    /// be injected (an unsupported harness, tests, one-off packaging). An
    /// injection never changes the token or the tool surface above.
    pub inject: Option<crate::InjectInbox>,
    /// The attempt's transcript (#822): what the harness did, normalised by
    /// its adapter. `None` = not recorded (tests, one-off packaging).
    pub transcript: Option<crate::TranscriptSink>,
    /// Plan mode (workbench backend P2-5b): the harness may only read and
    /// report a plan — a subprocess adapter that can plan runs planning
    /// (claude `--permission-mode plan`), the others refuse — and the run
    /// ends `planned` with nothing landed.
    pub plan_mode: bool,
    /// Provider reported Gemini tokens from earlier attempts of this run.
    pub prior_model_tokens: u64,
    /// Tenant-scoped bearer for the `/mcp` toolset, held opaque.
    ///
    /// For now this reuses the configured `ESCUREL_RUNNER_TOKEN`. The
    /// per-run short-TTL minted `Role::Agent` JWT (the contract's "freshly
    /// minted, short-TTL" token) is a later concern — this field is the
    /// seam where that minting will land without changing the public shape.
    token: SecretString,
    run_scoped: bool,
    /// The delegation seam for a `harness: delegate` step (async-ops Phase 4
    /// slice 3c): where to reach the agent's A2A endpoint, what capability to
    /// ask it for, and the runner→agent delegation token (aud=agent, minted by
    /// [`crate::auth::Signer::mint_delegation`]). `None` for every ordinary
    /// step — only the packager, and only for a delegate step, fills it in. The
    /// `DelegateHarness` reads it and refuses (fails closed) when it is `None`.
    delegation: Option<Delegation>,
}

/// The A2A delegation parameters for a `harness: delegate` step (async-ops
/// Phase 4 slice 3c). escurel is the orchestrator; the domain implementation
/// lives next to the agent, so a delegate step hands the work to the agent over
/// A2A and waits for it to name a result. Carried per-task because the
/// delegation token is minted fresh per requester.
#[derive(Clone)]
pub struct Delegation {
    /// The agent's A2A endpoint (`AGENT_A2A_URL`) the runner POSTs the
    /// JSON-RPC `message/send` / `tasks/get` to.
    pub agent_a2a_url: String,
    /// The capability the delegated task asks the agent for (e.g. `scenario`).
    /// Domain-agnostic to the runner — the agent decides what it means.
    pub capability: String,
    /// The runner→agent delegation bearer, held opaque (aud=agent, empty roles,
    /// `purpose=internal_delegation`). Redacted from `Debug`.
    token: SecretString,
    /// The step's produced-instance page id (the pre-flagged
    /// `markdown/instances/<skill>/<id>.md` the reducer will read back). After
    /// the agent returns a `result_ref`, the delegate harness writes THIS
    /// instance over `/mcp` — the "seal" — so the step confirms like every other
    /// harness's produced instance and the `result_ref` reaches `get_operation`.
    /// `None` when the step declares no produced instance (nothing to seal).
    produced_instance: Option<String>,
}

impl Delegation {
    /// Construct a delegation, wrapping the bearer opaquely.
    #[must_use]
    pub fn new(agent_a2a_url: String, capability: String, token: SecretString) -> Self {
        Self {
            agent_a2a_url,
            capability,
            token,
            produced_instance: None,
        }
    }

    /// Attach the produced-instance page id the seal writes after the agent
    /// returns a result (see the field docs).
    #[must_use]
    pub fn with_produced_instance(mut self, page_id: Option<String>) -> Self {
        self.produced_instance = page_id;
        self
    }

    /// The produced-instance page id the seal must write, if the step declares one.
    #[must_use]
    pub fn produced_instance(&self) -> Option<&str> {
        self.produced_instance.as_deref()
    }

    /// The delegation bearer as a `&str` (the single explicit read path; kept
    /// out of `Debug` via [`SecretString`]).
    #[must_use]
    pub fn token_str(&self) -> &str {
        self.token.expose_secret()
    }
}

impl std::fmt::Debug for Delegation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Delegation")
            .field("agent_a2a_url", &self.agent_a2a_url)
            .field("capability", &self.capability)
            .field("token", &"<redacted>")
            .finish()
    }
}

impl TaskContext {
    /// Whether orchestration received a newly minted run-bound credential.
    pub fn has_run_token(&self) -> bool {
        self.run_scoped
    }

    /// Text-only input: no gateway endpoint, bearer, tools, delegation or transcript.
    pub fn isolated_text(
        instructions: String,
        input: String,
        cancel: Option<crate::Cancel>,
    ) -> Self {
        Self {
            instructions,
            input,
            cancel,
            mcp_endpoint: String::new(),
            allowed_tools: Vec::new(),
            autonomy: Autonomy::Review,
            inject: None,
            transcript: None,
            plan_mode: false,
            prior_model_tokens: 0,
            token: SecretString::from(String::new()),
            run_scoped: false,
            delegation: None,
        }
    }

    /// Expose the scoped bearer as a `&str`. The harness adapter (#155+)
    /// wires this into the `/mcp` auth header; the DoD integration test
    /// uses it to prove the packaged token is a usable agent bearer.
    ///
    /// The token stays out of [`Debug`]/[`Clone`]-derived logging via the
    /// [`SecretString`] field + the manual `Debug` impl below; this is the
    /// single, explicit read path.
    pub fn token_str(&self) -> &str {
        self.token.expose_secret()
    }

    /// Record one transcript entry, scrubbed of the run's own bearer and
    /// every credential shape; a no-op when the attempt keeps no transcript.
    pub fn transcribe(&self, entry: crate::TranscriptEntry) {
        if let Some(sink) = &self.transcript {
            sink.record(entry, &[self.token_str()]);
        }
    }

    /// The delegation parameters for a `harness: delegate` step, if this task is
    /// one. `None` for every ordinary step — the `DelegateHarness` treats that
    /// as "not a delegate task" and refuses.
    #[must_use]
    pub fn delegation(&self) -> Option<&Delegation> {
        self.delegation.as_ref()
    }

    /// Attach delegation parameters (async-ops Phase 4 slice 3c). Builder-style
    /// so the packager sets it only for a delegate step and every other
    /// construction path leaves it `None`.
    #[must_use]
    pub fn with_delegation(mut self, delegation: Delegation) -> Self {
        self.delegation = Some(delegation);
        self
    }

    /// Construct a `TaskContext` directly from its parts.
    ///
    /// The normal construction path is [`package`], which reads the skill +
    /// instance state off the gateway. This constructor exists so harness
    /// adapters (and their tests) can build a `TaskContext` by hand to
    /// exercise the invocation-build / outcome-parse path without standing up
    /// a gateway. The bearer is wrapped opaquely exactly as [`package`] does.
    pub fn for_test(
        instructions: String,
        input: String,
        mcp_endpoint: String,
        allowed_tools: Vec<String>,
        token: SecretString,
    ) -> Self {
        Self {
            plan_mode: false,
            prior_model_tokens: 0,
            cancel: None,
            inject: None,
            transcript: None,
            instructions,
            input,
            mcp_endpoint,
            allowed_tools,
            // The gated policy, so a hand-built context in a test never
            // silently exercises the committing surface.
            autonomy: Autonomy::Review,
            token,
            run_scoped: false,
            delegation: None,
        }
    }
}

impl std::fmt::Debug for TaskContext {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TaskContext")
            .field("instructions", &self.instructions)
            .field("input", &self.input)
            .field("mcp_endpoint", &self.mcp_endpoint)
            .field("allowed_tools", &self.allowed_tools)
            .field("token", &"<redacted>")
            .finish()
    }
}

/// Compute the gateway `/mcp` endpoint from the configured base URL,
/// tolerating a trailing slash so `http://gw:8080` and `http://gw:8080/`
/// both yield `http://gw:8080/mcp`.
fn mcp_endpoint(gateway_url: &str) -> String {
    format!("{}/mcp", gateway_url.trim_end_matches('/'))
}

/// How long a per-run agent bearer lives (#510): the run's own budget, never
/// the process lifetime.
///
/// Floored at a minute so a deployment that configures a very short run
/// timeout does not mint a token that lapses mid-call — the token must
/// outlive the run it belongs to, and only that run. Not ceilinged: a
/// deployment that budgets a long run has already accepted that duration.
fn agent_ttl_secs(cfg: &RunnerConfig) -> u64 {
    const FLOOR_SECS: u64 = 60;
    cfg.run_timeout.as_secs().max(FLOOR_SECS)
}

/// The authority an ordinary (non-workflow) run's token carries.
#[derive(Debug, Clone, Copy)]
pub enum RunGrant<'a> {
    /// The runner's own authority under the run's `agent:<skill>` subject
    /// (#510) — attribution, not a narrowing.
    Wide,
    /// Narrowed to the skill and these write groups
    /// (`ESCUREL_RUNNER_AGENT_NARROW`, P3-6).
    Narrowed(&'a [String]),
    /// An agent profile (#823): narrowed to the skill and these write groups,
    /// running as the agent, whose own page the gateway then enforces.
    Agent {
        profile: &'a escurel_types::agent_profile::AgentProfile,
        groups: &'a [String],
    },
}

/// The per-run credential decision for a trigger (async-ops Phase 2c-i / crew
/// final-review F2).
enum CallerToken {
    /// Not a workflow trigger — legitimately use the runner's own identity.
    NotWorkflow,
    /// An ordinary (non-workflow) run on a minting runner: the harness
    /// executes as `agent:<label_skill>`, with the runner kept as the
    /// delegating actor (#510), so two skills leave two audit trails.
    Agent { token: String },
    /// A workflow run with a resolved requester and a minted, caller-scoped
    /// token — the harness executes as the requester. Carries the requester
    /// `subject` too, so a delegate step can name it as the delegation `obo`
    /// (audit) without re-reading the run board.
    Scoped { token: String, subject: String },
    /// A workflow run the token source cannot scope — a static dev bearer (which
    /// cannot mint at all), whether or not a requester is on record. Dev-only
    /// fallback to the runner's identity; production runs minted (ADR-0012), so
    /// this never occurs there.
    CannotMint,
    /// A workflow run whose board carries NO requester, on a **minting** runner
    /// that would otherwise scope it — fail closed (F2), never fall open to the
    /// runner's admin bearer (the strip-mid-run escalation).
    MissingRequester,
}

/// The run's token from the gateway (`mint_run_token`, #828), for a runner
/// whose source mints there. `Ok(None)` only when it does not, or the gateway
/// said it cannot mint at all (no signing key, an older image): the caller then
/// decides as it always has. Any other failure — a timeout, a 5xx, a refusal —
/// fails the attempt (retryably): handing the harness the runner's own bearer
/// because the gateway blinked would defeat the narrowing the mint exists for.
async fn gateway_run_token(
    tokens: &crate::TokenSource,
    client: &Client,
    trigger: &Trigger,
    run: Option<&crate::RunClaims>,
    grant: RunGrant<'_>,
    ttl_secs: u64,
) -> Result<Option<String>, PackageError> {
    let (Some(run), true) = (run, tokens.mints_at_gateway()) else {
        return Ok(None);
    };
    let (agent, wide) = match grant {
        RunGrant::Wide => (String::new(), true),
        RunGrant::Narrowed(_) => (String::new(), false),
        RunGrant::Agent { profile, .. } => (profile.id.clone(), false),
    };
    let req = escurel_client::MintRunTokenRequest {
        run_id: run.run_id.clone(),
        root_event_id: run.root_event_id.clone(),
        trace_id: run.trace_id.clone().unwrap_or_default(),
        skill: trigger.label_skill.clone(),
        agent: agent.clone(),
        grant: if wide { "wide" } else { "narrowed" }.to_owned(),
        ttl_secs,
    };
    tokens
        .mint_run(client, req)
        .await
        .map_err(|e| PackageError::RunToken(e.to_string()))
}

/// Decide the per-run credential for `trigger`. A workflow run must execute as
/// its requester (read from the run board's `requested_by`/`requester_groups`,
/// which `start_operation` stamped); a board with no requester fails closed
/// rather than running as the runner.
async fn caller_scoped_token(
    trigger: &Trigger,
    client: &Client,
    cfg: &RunnerConfig,
    tokens: &crate::TokenSource,
    run: Option<&crate::RunClaims>,
    grant: RunGrant<'_>,
) -> Result<CallerToken, PackageError> {
    let Some(wf) = &trigger.workflow else {
        // An ordinary event-triggered run: mint the run its OWN agent identity
        // (#510) so `last_written_by` names the agent rather than the runner.
        // The authority is unchanged — this is attribution, not a narrowing.
        // A static-bearer runner cannot mint and keeps its own identity, as
        // does a `label_skill` that cannot be an unambiguous subject: losing
        // the attribution is worth less than failing the run, and the run is
        // no more privileged either way.
        // `Narrowed` (P3-6, `ESCUREL_RUNNER_AGENT_NARROW`): the skill's own
        // write groups instead of admin — the harness writes that skill's
        // instances and nothing else.
        let ttl = agent_ttl_secs(cfg);
        // No key of its own (#828): the gateway mints what this runner would have signed.
        if let Some(minted) = gateway_run_token(tokens, client, trigger, run, grant, ttl).await? {
            return Ok(CallerToken::Agent { token: minted });
        }
        let minted = match grant {
            RunGrant::Wide => tokens.mint_agent(&trigger.label_skill, ttl, run, None),
            RunGrant::Narrowed(groups) => {
                tokens.mint_agent(&trigger.label_skill, ttl, run, Some(groups))
            }
            // An agent run must never fall back to the runner's identity: that
            // would hand it the very authority the agent exists to withhold.
            RunGrant::Agent { profile, groups } => {
                return match tokens.mint_agent_profile(
                    profile,
                    &trigger.label_skill,
                    ttl,
                    run,
                    groups,
                ) {
                    Ok(Some(token)) => Ok(CallerToken::Agent { token }),
                    Ok(None) => Err(PackageError::Auth(format!(
                        "agent `{}` needs a run token minted as the agent: this runner holds no \
                         signing key and the gateway cannot mint one (give the gateway \
                         ESCUREL_AUTH_SIGNING_KEY, or the runner ESCUREL_RUNNER_AUTH_SIGNING_KEY)",
                        profile.id
                    ))),
                    Err(e) => Err(PackageError::Auth(e.to_string())),
                };
            }
        };
        return Ok(match minted {
            Ok(Some(token)) => CallerToken::Agent { token },
            Ok(None) => CallerToken::NotWorkflow,
            Err(e) => {
                tracing::warn!(
                    target: "escurel_runner",
                    label_skill = %trigger.label_skill,
                    error = %e,
                    "per-run agent identity not minted; the run writes as the runner"
                );
                CallerToken::NotWorkflow
            }
        });
    };
    let board = client
        .expand(ExpandRequest {
            page_id: wf.run.clone(),
            ..Default::default()
        })
        .await
        .map_err(|source| PackageError::Client {
            call: "expand",
            source,
        })?;
    let Some(subject) = board
        .frontmatter
        .get("requested_by")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
    else {
        // A minting runner scopes every run to its requester, so a board with no
        // requester is the strip-mid-run escalation — fail closed (F2). A
        // static-bearer runner cannot scope any run regardless (dev-only), so it
        // falls back to its own identity as it always has, not a new hole.
        return Ok(if tokens.can_mint() {
            CallerToken::MissingRequester
        } else {
            CallerToken::CannotMint
        });
    };
    let groups: Vec<String> = board
        .frontmatter
        .get("requester_groups")
        .and_then(|v| v.as_array())
        .map(|a| {
            a.iter()
                .filter_map(|g| g.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default();
    // `mint_scoped` strips any privileged (`escurel:`) role (F1), so a caller
    // can never mint an admin token even if the mutable board says otherwise.
    match tokens
        .mint_scoped(subject, &groups, run)
        .map_err(|e| PackageError::Auth(e.to_string()))?
    {
        Some(scoped) => Ok(CallerToken::Scoped {
            token: scoped,
            subject: subject.to_owned(),
        }),
        None => Ok(CallerToken::CannotMint),
    }
}

/// Package a [`Trigger`] into a [`TaskContext`].
///
/// Reads (only) through `client`: `resolve("[[<label_skill>]]")` →
/// `expand` for the instructions, and `expand` + `list_events` for the
/// instance input. Never writes — writes are the harness's job over `/mcp`.
///
/// `run` is the run's identity (ledger run id, lineage root, trace). It is
/// minted INTO the per-run token so the gateway can stamp a draft's lineage
/// and authorise `report_progress` without trusting anything the harness
/// sends; `None` only where no run exists yet (a bare test package).
///
/// `grant`: the authority an ordinary run's token carries ([`RunGrant`]).
pub async fn package(
    trigger: &Trigger,
    client: &Client,
    cfg: &RunnerConfig,
    tokens: Option<&crate::TokenSource>,
    run: Option<&crate::RunClaims>,
    grant: RunGrant<'_>,
) -> Result<TaskContext, PackageError> {
    package_captured(trigger, client, cfg, tokens, run, grant, None).await
}

/// Package an automatic attempt using the skill captured before dispatch. Authorization
/// and tokens are still checked afresh; a snapshot is not an authorization grant.
#[allow(clippy::too_many_arguments)]
pub async fn package_captured(
    trigger: &Trigger,
    client: &Client,
    cfg: &RunnerConfig,
    tokens: Option<&crate::TokenSource>,
    run: Option<&crate::RunClaims>,
    grant: RunGrant<'_>,
    captured: Option<&crate::SkillInstructions>,
) -> Result<TaskContext, PackageError> {
    // Taken from the source at PACKAGE time, not held from boot: a minted
    // bearer is re-minted before it lapses, and a run packaged with an
    // expired one fails every `/mcp` call while the process looks healthy.
    let tokens = tokens.ok_or(PackageError::MissingToken)?;
    // A chat turn is a question to answer as the asker, not an event to fold.
    if let Some(turn) = &trigger.chat {
        return chat::package_chat(trigger, turn, cfg, tokens, run).await;
    }
    // Per-run caller token (async-ops Phase 2c-i): a WORKFLOW run executes under
    // the REQUESTER's identity — the subject + RBAC groups the facade stamped on
    // the run board — not the runner's admin bearer, so the harness reads and
    // writes only what the requester may (closing the confused deputy). Falls
    // back to the runner's own identity when there is no requester on record or
    // the token source cannot mint (a static bearer); production runs minted
    // (ADR-0012: the runner mints from a per-tenant GCP Secret Manager key).
    // The requester subject, captured when the run is scoped — used as the
    // delegation `obo` for a delegate step (audit only).
    let mut requester: Option<String> = None;
    // Whether the instructions may ask for `report_progress`: only a minted,
    // run-bound bearer can report (the gateway refuses one without a run
    // claim), and a model told to call a tool that always refuses spends
    // its whole turn budget on it — seen live on a static-bearer runner.
    let mut can_report_progress = false;
    let token = match caller_scoped_token(trigger, client, cfg, tokens, run, grant).await? {
        CallerToken::Scoped { token, subject } => {
            requester = Some(subject);
            can_report_progress = run.is_some();
            SecretString::from(token)
        }
        // The ordinary run, executing as its own agent (#510).
        CallerToken::Agent { token } => {
            can_report_progress = run.is_some();
            SecretString::from(token)
        }
        // Non-workflow cascades (orchestration writes) legitimately use the
        // runner's own identity; a static dev bearer that cannot mint falls
        // back to it too (production runs minted, so it scopes).
        CallerToken::NotWorkflow | CallerToken::CannotMint => tokens
            .current()
            .map_err(|e| PackageError::Auth(e.to_string()))
            .map(SecretString::from)?,
        // F2: a workflow run with no requester must NOT fall open to the
        // runner's admin bearer — fail the run.
        CallerToken::MissingRequester => {
            return Err(PackageError::MissingRequester {
                run: trigger
                    .workflow
                    .as_ref()
                    .map(|w| w.run.clone())
                    .unwrap_or_default(),
            });
        }
    };

    // ── Instructions: resolve the skill wikilink → expand its body. ──
    let skill = match captured {
        Some(skill) => skill.clone(),
        None => {
            let resolved = client
                .resolve(ResolveRequest {
                    wikilink: format!("[[{}]]", trigger.label_skill),
                    ..Default::default()
                })
                .await
                .map_err(|source| PackageError::Client {
                    call: "resolve",
                    source,
                })?;
            let skill_page = resolved.page.ok_or_else(|| PackageError::SkillNotFound {
                skill: trigger.label_skill.clone(),
            })?;
            let expanded = client
                .expand(ExpandRequest {
                    page_id: skill_page.page_id.clone(),
                    ..Default::default()
                })
                .await
                .map_err(|source| PackageError::Client {
                    call: "expand",
                    source,
                })?;

            crate::SkillInstructions::capture(&skill_page.page_id, &expanded)
        }
    };

    // ── Input + the triggering event payload. ──
    //
    // The instance's own page is the authoritative current state; its
    // `list_events` history carries the full event records (title + body),
    // including the one that triggered this run (assigned just before
    // dispatch). For an unassigned trigger the event is still in the inbox,
    // so we read it from `list_inbox` instead. Either way we recover the
    // triggering event's payload so the instructions can append it.
    let (input, trigger_event) = match &trigger.instance_page_id {
        Some(instance_page_id) => {
            let instance = client
                .expand(ExpandRequest {
                    page_id: instance_page_id.clone(),
                    ..Default::default()
                })
                .await
                .map_err(|source| PackageError::Client {
                    call: "expand",
                    source,
                })?;
            let history = client
                .list_events(ListEventsRequest {
                    instance_page_id: instance_page_id.clone(),
                    limit: EVENT_HISTORY_LIMIT,
                    ..Default::default()
                })
                .await
                .map_err(|source| PackageError::Client {
                    call: "list_events",
                    source,
                })?;
            let mut trigger_event = history
                .events
                .iter()
                .find(|e| e.event_id == trigger.event_id)
                .cloned();
            // A pre-flagged event is absent from processed instance history.
            // Resolve its exact ID because a bounded inbox page may omit it.
            if trigger_event.is_none() {
                let exact = client
                    .list_events(ListEventsRequest {
                        event_id: Some(trigger.event_id.clone()),
                        limit: 1,
                        ..Default::default()
                    })
                    .await
                    .map_err(|source| PackageError::Client {
                        call: "list_events",
                        source,
                    })?;
                trigger_event = exact.events.into_iter().next();
            }
            let input = build_input_for_instance(
                trigger,
                trigger_event.as_ref(),
                instance_page_id,
                &instance.body,
                &history.events,
            );
            (input, trigger_event)
        }
        None => {
            let inbox = client
                .list_inbox(ListInboxRequest {
                    cursor: String::new(),
                    limit: EVENT_HISTORY_LIMIT,
                    ..Default::default()
                })
                .await
                .map_err(|source| PackageError::Client {
                    call: "list_inbox",
                    source,
                })?;
            let trigger_event = inbox
                .events
                .iter()
                .find(|e| e.event_id == trigger.event_id)
                .cloned();
            (
                build_input_for_new_instance(trigger, trigger_event.as_ref()),
                trigger_event,
            )
        }
    };

    // What the skill declared — except for a workflow step, which is
    // `Auto` by construction.
    //
    // That is not an exemption smuggled in: a workflow runs because a human
    // invoked a named plan, and the plan's phases say what will be written
    // before anything runs. The gate `autonomy:` exists for is the one
    // between an EVENT arriving and a page changing with nobody having asked
    // for it. A step also keeps `WORKFLOW_STEP_TOOLS`, which is narrower than
    // the committing surface in the direction that matters (no event tools).
    //
    // The two must agree: the reconciler confirms a landed write or a draft
    // depending on this value, so a step packaged with committing tools and
    // reconciled as a draft would dead-letter every workflow run.
    let autonomy = if trigger.workflow.is_some() {
        Autonomy::Auto
    } else {
        skill.autonomy
    };
    // A manual start's mode (workbench backend P2-5b). A workflow step is
    // never a planning run: the plan is the workflow's.
    let plan_mode =
        trigger.workflow.is_none() && trigger.manual.as_ref().is_some_and(|m| m.mode == "plan");
    let mut tools: Vec<&'static str> = if trigger.workflow.is_some() {
        WORKFLOW_STEP_TOOLS.to_vec()
    } else if plan_mode {
        plan_tools()
    } else {
        autonomy.tools().to_vec()
    };
    // Offer the harness only what its agent may call: the gateway refuses the
    // rest anyway, and a model told about a tool it cannot use spends turns on it.
    if let RunGrant::Agent { profile, .. } = grant {
        tools.retain(|t| profile.allows_tool(t));
    }

    let mut instructions = build_instructions(
        trigger,
        &skill.body,
        trigger_event.as_ref(),
        autonomy,
        can_report_progress,
    );
    if plan_mode {
        instructions.push_str(PLAN_PARAGRAPH);
    } else {
        instructions.push_str(SUMMARY_PROTOCOL);
    }
    // An approval (P2-5b): the plan a human approved rides at the top of the
    // input, so the harness executes what was reviewed rather than
    // re-planning.
    let input = match trigger
        .manual
        .as_ref()
        .and_then(|m| m.approved_plan_run_id.as_deref())
    {
        Some(plan_run) => match approved_plan(client, plan_run).await {
            Some(plan) => format!("{plan}\n\n{input}"),
            None => input,
        },
        None => input,
    };

    // Delegate step (async-ops Phase 4 slice 3c): when this step's effective
    // harness is `delegate`, attach the A2A delegation the DelegateHarness needs
    // — the agent endpoint + the requested capability + a freshly minted
    // runner→agent token (aud=agent, obo=requester). Only for a workflow step
    // (delegation carries the requester + step) whose deploy configured the
    // endpoint + audience and whose token source can mint; otherwise it stays
    // `None` and the harness fails closed rather than delegating with no
    // authority.
    let delegation = build_delegation(trigger, cfg, tokens, requester.as_deref())?;

    Ok(TaskContext {
        cancel: None,
        inject: None,
        transcript: None,
        plan_mode,
        prior_model_tokens: 0,
        instructions,
        input,
        autonomy,
        mcp_endpoint: mcp_endpoint(&cfg.gateway_url),
        allowed_tools: tools.iter().map(|s| s.to_string()).collect(),
        token,
        run_scoped: can_report_progress,
        delegation,
    })
}

/// The effective harness selector for a step: the workflow's declared `harness`
/// when non-empty, else the runner's configured default.
fn effective_harness<'a>(trigger: &'a Trigger, cfg: &'a RunnerConfig) -> &'a str {
    trigger
        .workflow
        .as_ref()
        .map(|wf| wf.harness.as_str())
        .filter(|h| !h.is_empty())
        .unwrap_or(&cfg.harness)
}

/// Build the A2A [`Delegation`] for a delegate step, or `None` when this is not
/// a delegate step / not a workflow run / the deploy has no agent endpoint /
/// the token source cannot mint. A delegate step that lands `None` here fails
/// closed at the harness (never delegates with the runner's own identity).
fn build_delegation(
    trigger: &Trigger,
    cfg: &RunnerConfig,
    tokens: &crate::TokenSource,
    requester: Option<&str>,
) -> Result<Option<Delegation>, PackageError> {
    if effective_harness(trigger, cfg) != crate::DELEGATE_HARNESS {
        return Ok(None);
    }
    // Delegation is a workflow-step concept (it carries the requester + step id).
    let Some(wf) = &trigger.workflow else {
        return Ok(None);
    };
    let (Some(url), Some(audience)) = (&cfg.agent_a2a_url, &cfg.agent_a2a_audience) else {
        return Ok(None);
    };
    // `obo` is audit-only; fall back to the run id when no requester is on record
    // (a static-bearer dev run cannot scope, but the delegate call still names a
    // subject for the audit trail).
    let obo = requester.unwrap_or(&wf.run);
    // The capability the agent runs for this step = the step's skill id.
    let capability = trigger.label_skill.clone();
    match tokens
        .mint_delegation(audience, obo, &wf.step)
        .map_err(|e| PackageError::Auth(e.to_string()))?
    {
        Some(token) => Ok(Some(
            Delegation::new(url.clone(), capability, SecretString::from(token))
                // The seal target: the step's pre-flagged produced instance, the
                // exact page the reducer reads back to confirm the step. The
                // harness writes it after the agent returns a result_ref.
                .with_produced_instance(trigger.instance_page_id.clone()),
        )),
        // A static-bearer runner cannot mint a delegation — fail closed at the
        // harness rather than present the runner's own bearer to the agent.
        None => Ok(None),
    }
}

/// Render the triggering event's payload (title + body when known). When
/// the event record could not be recovered we fall back to the ids the
/// trigger carries so the framing is still coherent.
fn render_event_payload(trigger: &Trigger, event: Option<&Event>) -> String {
    match event {
        Some(e) => format!(
            "event_id: {}\nlabel_skill: {}\nsource: {}\ntitle: {}\n{}\n{}\n",
            e.event_id,
            e.label_skill,
            e.source,
            e.title,
            render_provenance(&e.provenance),
            e.body
        ),
        None => format!(
            "event_id: {}\nlabel_skill: {}\n",
            trigger.event_id, trigger.label_skill
        ),
    }
}

/// The event's `provenance`, as a line the agent can read — or nothing.
///
/// This was missing, and it is the half of attribution the agent could not
/// see. A capture that arrived through an AUTHORED route carries the
/// engagement it was routed to (heron's P3.3, "authored, never inferred"),
/// and a chat capture carries the conversation it belongs to. Both live in
/// `provenance`, and none of it reached the model: the agent was asked which
/// customer an email concerns while being shown everything about it EXCEPT
/// the one field a human had already answered that question in.
///
/// Rendered as compact JSON rather than prose: it is a fact the event
/// carries, not a claim this packager makes, and the shape says so.
/// Server-stamped `captured_by` travels in the same object, so "who" and
/// "on whose behalf" stay together.
fn render_provenance(provenance: &serde_json::Value) -> String {
    if provenance.is_null() || provenance.as_object().is_some_and(|o| o.is_empty()) {
        return String::new();
    }
    format!("provenance: {provenance}")
}

/// Build the instructions: a short task framing plus the skill body.
///
/// Deliberately WITHOUT the event payload. The instructions become
/// `claude --append-system-prompt <string>` and codex's prompt framing —
/// both argv, and Linux caps a single argv string at 32 pages. A 220 KB
/// meeting transcript here made `spawn` fail with E2BIG and the event
/// permanently undispatchable.
///
/// It is the right split independently of that limit: the system prompt
/// carries the PROCEDURE, the input carries the DATA.
/// The plan a plan-mode run reported (its newest `run-progress`), as the
/// block an approval's input opens with; `None` when the run has none.
/// Format an approved plan block from a plan run's lifecycle events.
/// Prefers `plan[]` steps from the newest `run-progress`, falling back to
/// `run-finished.plan[]`, and includes any `run-progress.note` or
/// `run-finished.summary` so a plan without structured steps is never lost.
fn format_approved_plan(plan_run_id: &str, events: &[Event]) -> Option<String> {
    let parse_body = |e: &Event| serde_json::from_str::<serde_json::Value>(&e.body).ok();
    let newest_progress = events
        .iter()
        .filter(|e| e.title == "run-progress")
        .next_back()
        .and_then(parse_body);
    let finished = events
        .iter()
        .filter(|e| e.title == "run-finished")
        .next_back()
        .and_then(parse_body);

    let progress_steps = newest_progress
        .as_ref()
        .and_then(|b| b["plan"].as_array())
        .filter(|a| !a.is_empty());
    let finished_steps = finished
        .as_ref()
        .and_then(|b| b["plan"].as_array())
        .filter(|a| !a.is_empty());
    let steps = progress_steps.or(finished_steps);

    let note = newest_progress
        .as_ref()
        .and_then(|b| b["note"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());
    let summary = finished
        .as_ref()
        .and_then(|b| b["summary"].as_str())
        .map(str::trim)
        .filter(|s| !s.is_empty());

    if let Some(steps) = steps {
        let mut out = format!("## Approved plan (run {plan_run_id})\n\nFollow these steps:\n");
        for step in steps {
            let text = step["step"].as_str().unwrap_or_default().trim();
            if !text.is_empty() {
                out.push_str(&format!("- {text}\n"));
            }
        }
        if let Some(extra) = note.or(summary) {
            out.push_str(&format!("\n### Plan context\n\n{extra}\n"));
        }
        return Some(out);
    }

    let fallback_text = summary.or(note)?;
    Some(format!(
        "## Approved plan (run {plan_run_id})\n\nFollow the reviewed plan below:\n\n{fallback_text}\n"
    ))
}

async fn approved_plan(client: &Client, plan_run_id: &str) -> Option<String> {
    let page = client
        .list_events(escurel_client::ListEventsRequest {
            run_id: plan_run_id.to_owned(),
            include_system: true,
            ..Default::default()
        })
        .await
        .ok()?;
    format_approved_plan(plan_run_id, &page.events)
}

fn build_instructions(
    trigger: &Trigger,
    skill_body: &str,
    event: Option<&Event>,
    autonomy: Autonomy,
    report_progress: bool,
) -> String {
    let title = event.map(|e| e.title.as_str()).unwrap_or("");
    // Under review the tool surface already makes committing impossible, but
    // a model that discovers this by calling a tool it was never given burns
    // a turn and writes a confused transcript. Say it once, plainly.
    let gate = match autonomy {
        Autonomy::Auto => String::new(),
        Autonomy::Review | Autonomy::Confirm => format!(
            "\n\n## This change must be REVIEWED before it lands\n\n\
             `{skill}` declares `autonomy: {policy}`, so you do not write pages. \
             Follow the procedure above as written, and wherever it tells you to \
             WRITE a page, create a draft of that page instead:\n\n\
             - read the target with `expand` — ALWAYS, and FIRST. It is the \
             only way to learn the `content_sha256` below, and a draft made \
             without it cannot be approved;\n\
             - compose the WHOLE markdown you would have written;\n\
             - call `create_draft` with `target_page_id`, that `content`, and \
             `base_sha256` set to the `content_sha256` that `expand` just \
             returned.\n\n\
             **The empty string is not a shortcut.** `base_sha256: \"\"` says \
             \"I looked, and there is no page there yet\" — it is the one \
             value that means CREATE. Send it when `expand` returned no page, \
             and only then. Against a page that DOES exist it is a draft that \
             can never be promoted: the approval refuses `conflict`, and the \
             human who tapped Approve is left with a card that will not go \
             away and no reason why. Measured in production on 2026-09-09: \
             seven runs, seven drafts, every one un-approvable, because the \
             read was skipped.\n\n\
             **One draft per page.** If the procedure produces several pages — an \
             artifact and a typed fact promoted out of it, say — draft each of \
             them. Do not collapse them into one document.\n\n\
             `create_draft` VALIDATES, and on the draft path EVERY key the skill \
             declares in `required_frontmatter` is required — not just `id` and \
             `skill`. A refusal comes back as `{{ok:false, issues:[…]}}` naming \
             what is wrong; fix that and call it again. A refused draft is not a \
             failed run.\n\n\
             **If you cannot determine a required field, do not invent one and do \
             not draft.** `engagement` in particular says WHOSE this is, and it is \
             answered by a human or by an authored routing rule — never inferred \
             from the content. An event that arrives without one is a question for \
             a person, not a gap for you to fill: say so and stop. A draft nobody \
             can attribute is a draft nobody can be shown, and it is worse than no \
             draft at all.\n\n\
             Do not try to write or assign — you have neither verb. The event \
             stays in the inbox on purpose until a human decides.",
            policy = if autonomy == Autonomy::Confirm {
                "confirm"
            } else {
                "review"
            },
            skill = trigger.label_skill,
        ),
    };
    // **The trigger already chose the page. Say so in the INSTRUCTIONS.**
    //
    // "Fold it into the appropriate instance" invites the model to pick one,
    // and the target page id was only ever stated in the input, under a
    // heading among several. Measured 2026-09-09 against the shipped Gemini
    // harness: a workflow phase assigned to one page wrote
    // `deep-research/workflow-run/gem.md` on its first attempt and
    // `deep-research/<event_id>.md` on its second, self-reported `ok` both
    // times, and the workflow never converged — the next phase reads the page
    // the runner NAMED. This was invisible for as long as it was, because the
    // harness those tests drove was a script that took the page id from the
    // event and never asked the model.
    let target = match &trigger.instance_page_id {
        Some(page) => {
            // `markdown/instances/<skill>/<id>.md`. Derived from the PAGE, not
            // from `label_skill`: a workflow board is `workflow-run/<run>.md`
            // while the trigger's skill is the workflow's own — telling the
            // agent to stamp the trigger's skill there would author an invalid
            // page in the one place it matters most.
            // **The completion step, said out loud on the auto path.**
            //
            // The reconciler's definition of done is "the event is processed
            // ON that page" — nothing else ends the run, and an agent that
            // writes the page and stops leaves a run that retries, exhausts
            // its attempts and dead-letters work that actually landed. The
            // review gate has always stated its own protocol (draft, do not
            // assign); this is the same courtesy for the path that commits.
            // Measured 2026-09-09: with the page finally valid, every attempt
            // still failed `not yet processed`, because nobody had told the
            // agent that assigning is how a run finishes.
            let finish = match autonomy {
                Autonomy::Auto => format!(
                    "\n\nWhen the write has landed, call `assign_event` with this \
                     event's id and `{page}` — that is what marks the event \
                     processed and ends the run. A page written without it reads \
                     as unfinished work and will be re-run."
                ),
                Autonomy::Review | Autonomy::Confirm => String::new(),
            };
            // The verb this run actually has. Naming `update_page` to a
            // review run is worse than useless: it has no such tool, and the
            // gate directly below tells it to draft instead — so the page
            // contract has to be stated in terms of the write it CAN make.
            let (verb, write) = match autonomy {
                Autonomy::Auto => ("`update_page`", "write"),
                Autonomy::Review | Autonomy::Confirm => ("`create_draft`", "draft"),
            };
            let fields = match page
                .strip_prefix("markdown/instances/")
                .and_then(|rest| rest.strip_suffix(".md"))
                .and_then(|rest| rest.split_once('/'))
            {
                Some((skill, id)) => format!(
                    " `kind: instance`, `skill: {skill}` and `id: {id}` (from that \
                     page id),"
                ),
                None => " `kind: instance` and a `skill` and `id` matching that \
                          page id,"
                    .to_owned(),
            };
            format!(
                "\n\n## Write to this page, and only this page\n\n\
             This event is already assigned to `{page}`. That id IS the answer \
             to \"which instance?\" — use it exactly, as the `page_id` of your \
             write (or the `target_page_id` of your draft). Do not shorten it, \
             derive one from the event id, or invent a new one, even if the \
             skill's procedure describes how ids are normally chosen: that \
             choice was already made. A write to any other id is lost work — it \
             looks like success and nothing downstream reads it.\n\n\
             The page you {write} must be a VALID instance page or the store \
             refuses it: it starts with a `---` frontmatter block that is a \
             YAML mapping, and that block carries at least{fields} plus every \
             key the skill declares in `required_frontmatter`. {verb} \
             VALIDATES: a refusal comes back as `{{ok:false, issues:[…]}}` \
             naming exactly what is wrong. Fix that and call it again — a \
             rejected write left unfixed is not a page, however the run reads.\
             {finish}"
            )
        }
        None => String::new(),
    };
    // **A workflow step's coordinates, spelled out as frontmatter it must
    // stamp.**
    //
    // The reducer advances a run by READING the pages its steps produced:
    // `vote_from_instance` tallies `COUNT(DISTINCT vote_index)` off each
    // `verify-vote`'s frontmatter, and a vote missing `claim`/`vote_index` is
    // ignored rather than counted. `WorkflowProvenance::vote_index` says so in
    // its own doc comment — "the index a `verify-vote` harness MUST stamp into
    // its instance" — and nothing ever told the agent. The Python runner this
    // replaced stamped them itself, which is why the requirement could go
    // unstated for as long as it did: measured 2026-09-09, three skeptics
    // authored three real votes, none carried a slot, the barrier never closed
    // and the run stopped with no error anywhere.
    let coordinates = match (&trigger.workflow, autonomy) {
        (Some(wf), Autonomy::Auto) => {
            let mut lines = format!(
                "\n\n## You are one step of a workflow\n\n\
                 Phase `{phase}` of `{wf_skill}`, run board `{run}`. Carry \
                 `workflow_run: {run}` in the frontmatter of the page you write.",
                phase = wf.phase,
                wf_skill = wf.wf_skill,
                run = wf.run,
            );
            if let Some(index) = wf.vote_index {
                // The element this step votes on, as the tally keys it: the
                // last path segment of `over`, without the `.md`.
                let claim = wf
                    .over
                    .rsplit('/')
                    .next()
                    .unwrap_or(wf.over.as_str())
                    .trim_end_matches(".md");
                lines.push_str(&format!(
                    "\n\nYou are skeptic #{index} of several, each reviewing the \
                     same material independently. Your page MUST carry, in its \
                     frontmatter:\n\n\
                     - `vote_index: {index}` — your slot. It is not derivable \
                     from anything you can see, and two skeptics sharing a slot \
                     count as one vote.\n\
                     - `claim: {claim}` — what is under review.\n\
                     - `verdict: valid` | `refuted` | `unverified` — your \
                     judgement, and the only one of the three that is yours to \
                     decide.\n\n\
                     A vote missing any of them is not counted, the barrier \
                     never closes, and the whole run stops with no error \
                     reported anywhere."
                ));
            }
            lines
        }
        _ => String::new(),
    };
    format!(
        "A new event of type `{skill}` arrived (event `{event_id}`{title}). Fold it into \
         the appropriate `{skill}` instance per the skill below. The event itself is in \
         the task input.\n\n\
         ## Skill: {skill}\n\n{skill_body}{coordinates}{target}{gate}{progress}",
        // Only when the run's token can actually report: `report_progress`
        // refuses a bearer without a run claim, and a model told to call a
        // tool that always refuses spends its whole turn budget on it (seen
        // live: Gemini looped 12 turns, 0 counted calls, on a static-bearer
        // runner). A dev runner on a pasted token packages without it.
        progress = if report_progress {
            PROGRESS_PARAGRAPH
        } else {
            ""
        },
        skill = trigger.label_skill,
        event_id = trigger.event_id,
        title = if title.is_empty() {
            String::new()
        } else {
            format!(", {title:?}")
        },
        skill_body = skill_body.trim_end(),
    )
}

/// Build the input for a trigger that already targets an instance: the
/// event reference, the instance's current expanded state, and its event
/// history.
fn build_input_for_instance(
    trigger: &Trigger,
    event: Option<&Event>,
    instance_page_id: &str,
    instance_body: &str,
    history: &[Event],
) -> String {
    let mut out = String::new();
    out.push_str(&format!(
        "## Triggering event\n\n{}\n",
        render_event_payload(trigger, event)
    ));
    out.push_str(&format!(
        "## Target instance ({instance_page_id})\n\n{}\n\n",
        instance_body.trim_end()
    ));
    out.push_str(&format!(
        "## Instance event history ({} event(s))\n\n",
        history.len()
    ));
    if history.is_empty() {
        out.push_str("(no prior events)\n");
    } else {
        for e in history {
            out.push_str(&format!(
                "- {} [{}] {}: {}\n",
                e.event_id, e.label_skill, e.title, e.body
            ));
        }
    }
    out
}

/// Build the input for a trigger with no instance yet: note that the agent
/// must create one, and carry the event reference.
fn build_input_for_new_instance(trigger: &Trigger, event: Option<&Event>) -> String {
    format!(
        "## Triggering event\n\n{payload}\n\
         ## Target instance\n\n\
         No instance is assigned to this event yet. Per the skill, create a new \
         `{skill}` instance for it (and `assign_event` the event to the page you \
         create).\n",
        payload = render_event_payload(trigger, event),
        skill = trigger.label_skill,
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn plan_mode_tools_carry_no_write_and_can_still_report() {
        let tools = super::plan_tools();
        for w in [
            "update_page",
            "create_draft",
            "assign_event",
            "capture_event",
            "append_message",
            "delete_page",
        ] {
            assert!(!tools.contains(&w), "{w} must not be on a planning run");
        }
        assert!(tools.contains(&"report_progress"));
        assert!(tools.contains(&"expand"));
        assert!(super::PLAN_PARAGRAPH.contains("`report_progress`"));
        assert!(super::PLAN_PARAGRAPH.contains("Do not write"));
    }

    use super::*;

    #[test]
    fn mcp_endpoint_appends_mcp_and_tolerates_trailing_slash() {
        assert_eq!(mcp_endpoint("http://gw:8080"), "http://gw:8080/mcp");
        assert_eq!(mcp_endpoint("http://gw:8080/"), "http://gw:8080/mcp");
    }

    /// The agent must SEE what a human already decided about the event.
    #[test]
    fn the_event_payload_carries_provenance_when_there_is_any() {
        let trigger = Trigger {
            manual: None,
            is_system: false,
            chat: None,
            agent: None,
            tenant: "acme".into(),
            event_id: "EVT1".into(),
            label_skill: "email".into(),
            instance_page_id: None,
            lineage: crate::Lineage::root("EVT1"),
            workflow: None,
            content_hash: None,
        };
        let routed = Event {
            event_id: "EVT1".into(),
            label_skill: "email".into(),
            title: "Renewal".into(),
            body: "BODYMARK".into(),
            provenance: serde_json::json!({
                "engagement": "engagement-hoffmann",
                "captured_by": "consultant:alice",
            }),
            ..Event::default()
        };
        let rendered = render_event_payload(&trigger, Some(&routed));
        assert!(
            rendered.contains("engagement-hoffmann"),
            "an authored route's engagement must reach the agent — it is the \
             question the agent is being asked, already answered: {rendered}"
        );
        assert!(rendered.contains("consultant:alice"), "{rendered}");
        assert!(rendered.contains("BODYMARK"), "{rendered}");

        // Positive control for the absence below: the SAME event without
        // provenance renders without an empty `provenance:` line, so a model
        // is never shown a field that says nothing.
        let bare = Event {
            provenance: serde_json::Value::Null,
            ..routed.clone()
        };
        let rendered = render_event_payload(&trigger, Some(&bare));
        assert!(!rendered.contains("provenance"), "{rendered}");
        assert!(rendered.contains("BODYMARK"), "{rendered}");
    }

    #[test]
    fn a_per_run_token_lives_as_long_as_the_run_and_no_longer() {
        let mut cfg = RunnerConfig::from_env_with(|_| None).expect("defaults");
        cfg.run_timeout = std::time::Duration::from_secs(900);
        assert_eq!(agent_ttl_secs(&cfg), 900, "the run's budget is the bound");

        // A sub-minute budget still mints a usable token: one that expires
        // during the call it authorises is a failure, not a tighter bound.
        cfg.run_timeout = std::time::Duration::from_secs(5);
        assert_eq!(agent_ttl_secs(&cfg), 60);
    }

    /// `report_progress` (workbench backend P1) is bookkeeping, not a write:
    /// every packaging — auto, review, workflow step — may call it, and every
    /// packaging is told to.
    #[test]
    fn every_tool_list_allows_report_progress() {
        for (name, list) in [
            ("ALLOWED_TOOLS", ALLOWED_TOOLS),
            ("REVIEW_TOOLS", REVIEW_TOOLS),
            ("WORKFLOW_STEP_TOOLS", WORKFLOW_STEP_TOOLS),
        ] {
            assert!(
                list.contains(&"report_progress"),
                "{name} lacks report_progress"
            );
        }
    }

    #[test]
    fn instructions_end_with_the_report_progress_paragraph_for_every_autonomy() {
        let trigger = Trigger {
            manual: None,
            is_system: false,
            chat: None,
            agent: None,
            tenant: "acme".into(),
            event_id: "01EVENT".into(),
            label_skill: "note".into(),
            instance_page_id: Some("markdown/instances/note/n1.md".into()),
            lineage: crate::Lineage::root("01EVENT"),
            workflow: None,
            content_hash: None,
        };
        for autonomy in [Autonomy::Auto, Autonomy::Review, Autonomy::Confirm] {
            let instr = build_instructions(&trigger, "SKILLBODY", None, autonomy, true);
            assert!(
                instr.ends_with(PROGRESS_PARAGRAPH),
                "{autonomy:?} instructions must end with the progress paragraph: {instr}"
            );
            // A run whose token cannot report is not told to: the tool would
            // refuse every call and a model can burn its turns on that.
            let unbound = build_instructions(&trigger, "SKILLBODY", None, autonomy, false);
            assert!(!unbound.contains("report_progress"), "{unbound}");
        }
        assert!(PROGRESS_PARAGRAPH.contains("`report_progress`"));
        assert!(PROGRESS_PARAGRAPH.contains("whole plan"));
    }

    #[test]
    fn allowed_tools_include_the_write_capable_subset() {
        for t in ["update_page", "assign_event", "validate", "capture_event"] {
            assert!(ALLOWED_TOOLS.contains(&t), "missing {t}");
        }
    }

    #[test]
    fn workflow_step_tools_deny_the_event_surface_but_keep_writes() {
        // Injection containment (§7): a workflow-step agent may write its
        // produces instance (update_page/validate) and read, but is denied the
        // event tools so it cannot steer the run's phase sequence.
        for denied in ["capture_event", "assign_event"] {
            assert!(
                !WORKFLOW_STEP_TOOLS.contains(&denied),
                "{denied} must be denied to a workflow step"
            );
        }
        for kept in [
            "update_page",
            "validate",
            "list_instances",
            "expand",
            "search",
        ] {
            assert!(WORKFLOW_STEP_TOOLS.contains(&kept), "{kept} must remain");
        }
        // It is exactly the full surface minus the two event tools.
        let expected: Vec<&&str> = ALLOWED_TOOLS
            .iter()
            .filter(|t| **t != "capture_event" && **t != "assign_event")
            .collect();
        let actual: Vec<&&str> = WORKFLOW_STEP_TOOLS.iter().collect();
        assert_eq!(actual, expected);
    }

    /// The event BODY must not ride in the instructions.
    ///
    /// The instructions become `claude --append-system-prompt <string>` and
    /// `codex`'s prompt framing — both argv. Linux caps a single argv string
    /// at 32 pages, so a 220 KB meeting transcript in the instructions made
    /// `spawn` fail with E2BIG and the event permanently undispatchable.
    ///
    /// It is also the right split on its own terms: the system prompt should
    /// carry the PROCEDURE (the skill body), and the user prompt the DATA
    /// (the event payload).
    /// An assigned trigger must name its page IN the instructions.
    ///
    /// Stating it only in the input left the model free to pick, and it did:
    /// two attempts, two invented page ids, both self-reported `ok`, and a
    /// workflow that never converged.
    /// A barrier step must be told its slot, because nothing it can read
    /// carries one — the step id is content-addressed and the material under
    /// review is identical for every skeptic.
    #[test]
    fn a_barrier_step_is_told_the_slot_the_tally_reads() {
        let mut wf = escurel_types::WorkflowProvenance {
            run: "markdown/instances/workflow-run/vfy.md".into(),
            wf_skill: "verify-wf".into(),
            phase: "verify".into(),
            step: "STEP1".into(),
            barrier: "verify".into(),
            over: "markdown/instances/claims/vfy-extract-abc.md".into(),
            vote_index: Some(2),
            harness: String::new(),
        };
        let trigger = |wf: Option<escurel_types::WorkflowProvenance>| Trigger {
            manual: None,
            is_system: false,
            chat: None,
            agent: None,
            tenant: "acme".into(),
            event_id: "EVT1".into(),
            label_skill: "verify-vote".into(),
            instance_page_id: Some("markdown/instances/verify-vote/vfy-verify-abc.md".into()),
            lineage: crate::Lineage::root("EVT1"),
            workflow: wf,
            content_hash: None,
        };

        let vote = build_instructions(
            &trigger(Some(wf.clone())),
            "SKILLBODY",
            None,
            Autonomy::Auto,
            true,
        );
        assert!(vote.contains("`vote_index: 2`"), "the slot: {vote}");
        assert!(
            vote.contains("`claim: vfy-extract-abc`"),
            "the tally key, as the reducer reads it — the last segment of \
             `over`, no directory and no .md: {vote}"
        );
        assert!(vote.contains("verdict"), "{vote}");

        // CONTROL: a non-barrier step of the same workflow is told its run and
        // phase but never invents a slot — a `vote_index` on a page the tally
        // does not read is noise, and a wrong one would skew a barrier.
        wf.vote_index = None;
        let plain = build_instructions(&trigger(Some(wf)), "SKILLBODY", None, Autonomy::Auto, true);
        assert!(plain.contains("workflow_run:"), "{plain}");
        assert!(!plain.contains("vote_index"), "{plain}");

        // CONTROL: an ordinary event is not a workflow step at all.
        let ordinary = build_instructions(&trigger(None), "SKILLBODY", None, Autonomy::Auto, true);
        assert!(!ordinary.contains("one step of a workflow"), "{ordinary}");
    }

    #[test]
    fn an_assigned_trigger_names_its_target_page_in_the_instructions() {
        let page = "markdown/instances/deep-research/dr-42.md";
        let mut trigger = Trigger {
            manual: None,
            is_system: false,
            chat: None,
            agent: None,
            tenant: "acme".into(),
            event_id: "EVT1".into(),
            label_skill: "deep-research".into(),
            instance_page_id: Some(page.to_owned()),
            lineage: crate::Lineage::root("EVT1"),
            workflow: None,
            content_hash: None,
        };
        let assigned = build_instructions(&trigger, "SKILLBODY", None, Autonomy::Auto, true);
        assert!(
            assigned.contains(page),
            "the assigned page id must be in the instructions: {assigned}"
        );
        assert!(
            assigned.contains("only this page"),
            "and it must be stated as a constraint, not a mention: {assigned}"
        );

        // The page contract, derived from the PAGE id and not from
        // `label_skill` — a workflow board is `workflow-run/<run>.md` while
        // the trigger's skill is the workflow's own. Stamping the trigger's
        // skill there authors an invalid page in the one place it matters
        // most: nothing downstream reads a board that would not validate.
        assert!(
            assigned.contains("`skill: deep-research`") && assigned.contains("`id: dr-42`"),
            "the frontmatter the store demands must be spelled out: {assigned}"
        );

        // The completion protocol: assigning is what ends an auto run, and a
        // run that only writes is re-run until it dead-letters.
        assert!(
            assigned.contains("assign_event"),
            "the auto path must say how a run finishes: {assigned}"
        );

        // …and under review, where the write is a draft, the same page is the
        // draft's target: the constraint must survive the gate text — but the
        // assign instruction must NOT, because a review run has no such verb
        // and the event stays in the inbox for a human on purpose.
        let review = build_instructions(&trigger, "SKILLBODY", None, Autonomy::Review, true);
        assert!(review.contains(page), "{review}");
        assert!(review.contains("target_page_id"), "{review}");
        assert!(
            !review.contains("call `assign_event`"),
            "a review run must not be told to assign: {review}"
        );
        // …and it must never be pointed at a verb it does not have. Naming
        // `update_page` here cost a real run: the model spent its turns on a
        // tool the packager had already denied it, drafted nothing, and the
        // run reached no verdict at all.
        assert!(
            !review.contains("`update_page`"),
            "a review run has no update_page; the page contract must be \
             stated in terms of create_draft: {review}"
        );
        assert!(review.contains("`create_draft` VALIDATES"), "{review}");
        // The base a draft is approved against. An agent that skips the read
        // and sends the create sentinel produces a draft nobody can approve —
        // seven in a row, in production, before this said so.
        assert!(
            review.contains("ALWAYS, and FIRST") && review.contains("not a shortcut"),
            "the read must be stated as unconditional, and the empty string as \
             the exception it is: {review}"
        );
        assert!(
            assigned.contains("`update_page` VALIDATES"),
            "control: the auto path still names its own verb: {assigned}"
        );

        // CONTROL: a trigger with no instance yet must NOT carry the section —
        // there is no page to pin, and telling an agent to write to "only this
        // page" when none was chosen would be a contradiction.
        trigger.instance_page_id = None;
        let unassigned = build_instructions(&trigger, "SKILLBODY", None, Autonomy::Auto, true);
        assert!(
            !unassigned.contains("only this page"),
            "an unassigned trigger must still be free to create one: {unassigned}"
        );
    }

    #[test]
    fn a_large_event_body_does_not_ride_in_the_instructions() {
        const MAX_ARG_STRLEN: usize = 32 * 4096;
        let trigger = Trigger {
            manual: None,
            is_system: false,
            chat: None,
            agent: None,
            tenant: "acme".into(),
            event_id: "EVT1".into(),
            label_skill: "meeting".into(),
            instance_page_id: None,
            lineage: crate::Lineage::root("EVT1"),
            workflow: None,
            content_hash: None,
        };
        let event = Event {
            event_id: "EVT1".into(),
            label_skill: "meeting".into(),
            source: "rekorder".into(),
            title: "a workshop".into(),
            body: "x".repeat(220 * 1024),
            ..Event::default()
        };
        let instr = build_instructions(&trigger, "SKILLBODY", Some(&event), Autonomy::Auto, true);
        assert!(
            instr.len() < MAX_ARG_STRLEN,
            "instructions are {} bytes, over the {MAX_ARG_STRLEN}-byte per-argument \
             limit; spawn would fail with E2BIG",
            instr.len()
        );
        // The payload has to reach the agent somewhere — the input.
        let input = build_input_for_new_instance(&trigger, Some(&event));
        assert!(
            input.contains(&"x".repeat(1024)),
            "the event body must travel in the input instead"
        );
    }

    #[test]
    fn instructions_carry_framing_skill_body_and_event() {
        let trigger = Trigger {
            manual: None,
            is_system: false,
            chat: None,
            agent: None,
            tenant: "acme".into(),
            event_id: "EVT1".into(),
            label_skill: "note".into(),
            instance_page_id: None,
            lineage: crate::Lineage::root("EVT1"),
            workflow: None,
            content_hash: None,
        };
        let event = Event {
            event_id: "EVT1".into(),
            label_skill: "note".into(),
            source: "manual".into(),
            title: "TITLEMARK".into(),
            body: "BODYMARK".into(),
            ..Event::default()
        };
        let instr = build_instructions(&trigger, "SKILLBODY", Some(&event), Autonomy::Auto, true);
        assert!(instr.contains("note"));
        assert!(instr.contains("SKILLBODY"));
        assert!(instr.contains("EVT1"));
        assert!(
            instr.contains("TITLEMARK"),
            "the event title is a cheap, bounded reference: {instr}"
        );
        // The BODY belongs in the input, not the instructions — see
        // `a_large_event_body_does_not_ride_in_the_instructions`.
        assert!(
            !instr.contains("BODYMARK"),
            "the event body must NOT be in the instructions: {instr}"
        );
        let input = build_input_for_new_instance(&trigger, Some(&event));
        assert!(
            input.contains("BODYMARK"),
            "event body in the input: {input}"
        );

        // No event record recovered → fall back to the trigger ids.
        let fallback = build_instructions(&trigger, "SKILLBODY", None, Autonomy::Auto, true);
        assert!(fallback.contains("EVT1"));
    }

    #[test]
    fn new_instance_input_tells_the_agent_to_create_one() {
        let trigger = Trigger {
            manual: None,
            is_system: false,
            chat: None,
            agent: None,
            tenant: "acme".into(),
            event_id: "EVT1".into(),
            label_skill: "note".into(),
            instance_page_id: None,
            lineage: crate::Lineage::root("EVT1"),
            workflow: None,
            content_hash: None,
        };
        let input = build_input_for_new_instance(&trigger, None);
        assert!(input.contains("create a new"));
        assert!(input.contains("EVT1"));
    }

    #[test]
    fn debug_redacts_the_token() {
        let ctx = TaskContext {
            plan_mode: false,
            prior_model_tokens: 0,
            cancel: None,
            inject: None,
            transcript: None,
            instructions: "i".into(),
            input: "in".into(),
            mcp_endpoint: "http://gw/mcp".into(),
            allowed_tools: vec!["update_page".into()],
            autonomy: Autonomy::Auto,
            token: SecretString::from("super-secret-token".to_string()),
            run_scoped: false,
            delegation: None,
        };
        let dbg = format!("{ctx:?}");
        assert!(dbg.contains("<redacted>"));
        assert!(!dbg.contains("super-secret-token"));
        // token_str() still hands the real secret to explicit callers.
        assert_eq!(ctx.token_str(), "super-secret-token");
    }

    #[test]
    fn format_approved_plan_falls_back_to_finished_plan_and_summary() {
        let mk = |title: &str, body: serde_json::Value| Event {
            title: title.into(),
            body: body.to_string(),
            ..Event::default()
        };

        // Case 1: progress steps + note
        let evs = vec![mk(
            "run-progress",
            serde_json::json!({ "plan": [{ "step": "Open doc" }], "note": "Check SUP-04" }),
        )];
        let out = format_approved_plan("R1", &evs).unwrap();
        assert!(out.contains("- Open doc"), "{out}");
        assert!(out.contains("Check SUP-04"), "{out}");

        // Case 2: empty progress, falls back to run-finished.plan
        let evs = vec![
            mk("run-progress", serde_json::json!({ "plan": [] })),
            mk(
                "run-finished",
                serde_json::json!({ "status": "planned", "plan": [{ "step": "Step A" }], "summary": "Ctx" }),
            ),
        ];
        let out = format_approved_plan("R2", &evs).unwrap();
        assert!(out.contains("- Step A"), "{out}");
        assert!(out.contains("Ctx"), "{out}");

        // Case 3: no structured plan[] anywhere, falls back to run-finished.summary
        let evs = vec![mk(
            "run-finished",
            serde_json::json!({
                "status": "planned",
                "plan": [],
                "summary": "1. Open doc-f89c7fcf1540\n2. Add supplier SUP-04"
            }),
        )];
        let out = format_approved_plan("R3", &evs).unwrap();
        assert!(out.contains("Open doc-f89c7fcf1540"), "{out}");
        assert!(out.contains("Follow the reviewed plan below:"), "{out}");

        // Case 4: nothing at all -> None
        assert!(format_approved_plan("R4", &[]).is_none());
    }
}
