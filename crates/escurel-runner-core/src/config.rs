//! Runtime configuration for the escurel agent runner.
//!
//! Config follows the 12-factor contract (CLAUDE.md principle 3): TOML
//! defaults are overridden by `ESCUREL_RUNNER_*` environment variables.
//! For this skeleton issue only the environment surface exists; the
//! values feed the HTTP listener, the (future) gateway client, and the
//! telemetry/log contract.

use std::net::SocketAddr;
use std::time::Duration;

/// Default address the runner's own HTTP server binds to
/// (`/healthz`, `/version`, and the future `POST /trigger`).
pub const DEFAULT_LISTEN: &str = "0.0.0.0:8088";

/// Default base URL of the escurel gateway exposing `/mcp`.
pub const DEFAULT_GATEWAY_URL: &str = "http://127.0.0.1:8080";

/// Default deployment environment, stamped on every log record.
pub const DEFAULT_ENV: &str = "dev";

/// Default bound on the dispatch queue (channel capacity). The queue is
/// bounded so a backlog applies backpressure rather than growing without
/// limit (see [`crate::DispatchQueue`]).
pub const DEFAULT_QUEUE_CAP: usize = 1024;

/// Default bound on the dedup seen-set. Sized larger than the queue so the
/// webhook/poll overlap window is comfortably covered even when the queue
/// drains slowly.
pub const DEFAULT_SEEN_CAP: usize = 4096;

/// Default inbox-poll interval. The poller is the self-healing fallback for
/// missed webhooks, so a coarse cadence is fine.
pub const DEFAULT_POLL_INTERVAL: Duration = Duration::from_secs(30);

/// Default for `ESCUREL_RUNNER_PROBE_INTERVAL` (#818).
pub const DEFAULT_PROBE_INTERVAL: Duration = Duration::from_secs(10 * 60);

/// The floor of `ESCUREL_RUNNER_CLAIM_LEASE`'s default (#818).
pub const DEFAULT_CLAIM_LEASE: Duration = Duration::from_secs(60);
/// The longest claim lease the gateway grants (its `lease_secs` bound).
pub const MAX_CLAIM_LEASE: Duration = Duration::from_secs(3600);

/// Default harness adapter the runner dispatches each packaged trigger to.
/// `echo` is the deterministic real harness (#151); `claude`, `codex`, `agy`
/// and `gemini` are selected by the same env var.
pub const DEFAULT_HARNESS: &str = "echo";

/// Default `claude` binary the Claude Code adapter (#152) spawns. A bare
/// name resolves on `PATH`; a deterministic test overrides it to a stub.
pub const DEFAULT_CLAUDE_BIN: &str = "claude";

/// Default `codex` binary the Codex adapter (#153) spawns. A bare name
/// resolves on `PATH`; a deterministic test overrides it to a stub.
pub const DEFAULT_CODEX_BIN: &str = "codex";

/// Default `agy` (Antigravity) binary the agy adapter spawns. A bare name
/// resolves on `PATH`; a deterministic test overrides it to a stub.
pub const DEFAULT_AGY_BIN: &str = "agy";

/// Default path to the `muse` binary the Muse Code adapter spawns (#451).
pub const DEFAULT_MUSE_BIN: &str = "muse";

/// Default cap on how many times the reconciler (#155) attempts a single
/// run before recording it `failed`. The first try plus retries: e.g. `3`
/// means one initial attempt and up to two retries. Sized small — a
/// transient `/mcp`/harness blip clears in a couple of attempts; a run that
/// burns the whole cap is almost certainly permanently broken.
pub const DEFAULT_MAX_ATTEMPTS: u32 = 3;

/// Wall-clock bound on ONE run attempt.
///
/// The gateway client already times out a single request at 60s, but a run is
/// not one request: the harness may take a dozen model turns, each with its
/// own tool calls, and the whole thing repeats up to [`DEFAULT_MAX_ATTEMPTS`]
/// times. Nothing bounded the total, so a run that stalled sat `pending` —
/// not idempotency-terminal, so it blocked nothing, and not re-drivable
/// either, because the poller's seen-set already holds its event id — while
/// holding an in-flight quota slot for the life of the process.
///
/// Observed in CI: `{"total":1,"terminal":0,"succeeded":0,"failed":0}` after
/// four minutes, with one harness call that never returned.
///
/// Five minutes is generous for a real run (the measured ones finish in
/// seconds) and short enough that a stuck one gives its slot back.
pub const DEFAULT_RUN_TIMEOUT: Duration = Duration::from_secs(300);

/// Default base backoff between reconciler retry attempts. Backoff grows
/// per attempt (the reconciler applies a simple exponential), so this is the
/// delay before the first retry.
pub const DEFAULT_RETRY_BACKOFF: Duration = Duration::from_millis(500);

/// How long a run waits for a gateway that is not answering at all, before
/// giving up and dead-lettering ([`RunnerConfig::unavailable_grace`]).
///
/// Thirty minutes because that is what the dependency is allowed: the
/// gateway's own startup probe budgets 29 for adopting its DuckLake index,
/// and a rollout on 2026-09-11 took 17. A budget shorter than the dependency's
/// own is a budget that dead-letters healthy work, which is precisely what
/// happened to eight events that day.
pub const DEFAULT_UNAVAILABLE_GRACE: Duration = Duration::from_secs(1800);

/// Default cascade depth cap (#157). When a trigger's lineage `depth`
/// exceeds this, the dispatch gate dead-letters the run `depth_exceeded`
/// rather than admitting it — the hard backstop that bounds any cascade,
/// even if cycle detection misses. Sized generous enough for legitimate
/// multi-stage chains but far below a runaway.
pub const DEFAULT_MAX_DEPTH: u32 = 8;

/// Default per-root run budget (#157). The dispatch gate counts runs sharing
/// a `root_event_id`; once the budget is spent it dead-letters further runs
/// `budget_exceeded`. A second backstop against a cascade that fans out
/// without deepening (so the depth cap alone wouldn't catch it).
pub const DEFAULT_MAX_RUNS_PER_ROOT: u64 = 64;

/// Default per-tenant runs/min quota (#158). The dispatch gate counts
/// admitted runs per tenant in a fixed one-minute window; over-budget triggers
/// are *throttled* (held, the event stays in the inbox for the poller to
/// backstop), never dead-lettered. Sized generous for legitimate bursts.
pub const DEFAULT_TENANT_RUNS_PER_MIN: u64 = 120;

/// Default per-tenant max concurrent in-flight runs (#158). A second
/// throttle gate: while this many runs execute for a tenant, a new trigger is
/// held back.
pub const DEFAULT_TENANT_MAX_CONCURRENT: u64 = 8;

/// Default global cap on concurrent harness subprocesses across all tenants
/// (#158). Subprocesses are the heaviest resource, so this bounds total spawn
/// concurrency with a process-wide semaphore regardless of per-tenant limits.
pub const DEFAULT_MAX_HARNESS_PROCS: usize = 16;

/// Default `ESCUREL_RUNNER_ADMIT_CONCURRENCY`: inbox events admitted at once.
pub const DEFAULT_ADMIT_CONCURRENCY: usize = 8;
/// The most inbox events one poll admits at once: past this the gateway sees
/// a claim burst, not a fleet.
pub const MAX_ADMIT_CONCURRENCY: usize = 64;

/// Default `ESCUREL_RUNNER_STATUS_INTERVAL`: how often an idle runner reports its health.
/// Five minutes (it was 30 s: 2,880 event rows a day per runner, each a lake snapshot on
/// the lake backends; see `docs/notes/discovered/2026-10-16-events-table-read-in-full-on-attached-postgres.md`).
pub const DEFAULT_STATUS_INTERVAL: Duration = Duration::from_secs(5 * 60);

/// How often the schedule loop looks for a due window (#819): the worst-case
/// lateness of a scheduled trigger.
pub const DEFAULT_SCHEDULE_TICK: Duration = Duration::from_secs(30);

/// How long after it opens a schedule window may still fire (#819): the
/// catch-up a restart or deploy gets, never a late run hours after the fact.
pub const DEFAULT_SCHEDULE_GRACE: Duration = Duration::from_secs(15 * 60);

/// Default SIGTERM drain timeout (#158): on shutdown the runner stops
/// accepting new triggers and lets in-flight runs finish, bounded by this
/// deadline before it exits anyway (a still-pending run is recovered on the
/// next start by read-back).
pub const DEFAULT_DRAIN_TIMEOUT: Duration = Duration::from_secs(30);

/// Default path of the runner-local durable run ledger (its own SQLite
/// file, *never* the tenant store). Relative to the process CWD so a dev
/// run drops it in place; deployments set [`crate::RunnerConfig::ledger_path`]
/// to a host-volume path under `/data` (see the substrate contract).
pub const DEFAULT_LEDGER_PATH: &str = "./escurel-runner-ledger.duckdb";

/// Errors raised while loading [`RunnerConfig`] from the environment.
#[derive(Debug, thiserror::Error)]
pub enum ConfigError {
    /// `ESCUREL_RUNNER_LISTEN` was set but is not a valid socket address.
    #[error("invalid ESCUREL_RUNNER_LISTEN {value:?}: {source}")]
    InvalidListen {
        /// The offending value.
        value: String,
        /// The underlying parse error.
        #[source]
        source: std::net::AddrParseError,
    },
    /// A `usize`-valued env var (`ESCUREL_RUNNER_QUEUE_CAP` /
    /// `ESCUREL_RUNNER_SEEN_CAP`) was set but is not a valid integer.
    #[error("invalid {key} {value:?}: expected a non-negative integer")]
    InvalidUsize {
        /// The offending env var name.
        key: String,
        /// The offending value.
        value: String,
    },
    /// `ESCUREL_RUNNER_DISPATCH` was set to a policy the runner does not know.
    #[error("invalid ESCUREL_RUNNER_DISPATCH {value:?}: expected all or agent")]
    InvalidDispatch {
        /// The offending value.
        value: String,
    },
    /// `ESCUREL_RUNNER_POLL_INTERVAL` was set but is not a valid duration
    /// (`30s`, `1500ms`, `2m`, or a bare integer of seconds).
    #[error("invalid ESCUREL_RUNNER_POLL_INTERVAL {value:?}: expected e.g. 30s, 1500ms, 2m")]
    InvalidPollInterval {
        /// The offending value.
        value: String,
    },
    /// `ESCUREL_RUNNER_MAX_ATTEMPTS` was set but is not a positive integer
    /// (the cap must be at least `1` — one attempt is always made).
    #[error("invalid ESCUREL_RUNNER_MAX_ATTEMPTS {value:?}: expected a positive integer")]
    InvalidMaxAttempts {
        /// The offending value.
        value: String,
    },
    /// `ESCUREL_RUNNER_RETRY_BACKOFF` was set but is not a valid duration.
    #[error("invalid ESCUREL_RUNNER_RETRY_BACKOFF {value:?}: expected e.g. 500ms, 2s")]
    InvalidRetryBackoff {
        /// The offending value.
        value: String,
    },
    /// `ESCUREL_RUNNER_UNAVAILABLE_GRACE` was set but is not a valid duration.
    #[error("invalid ESCUREL_RUNNER_UNAVAILABLE_GRACE {value:?}: expected e.g. 30m, 900s")]
    InvalidUnavailableGrace {
        /// The offending value.
        value: String,
    },
    /// `ESCUREL_RUNNER_RUN_TIMEOUT` was set but is not a valid duration.
    #[error("invalid ESCUREL_RUNNER_RUN_TIMEOUT {value:?}: expected e.g. 300s, 5m")]
    InvalidRunTimeout {
        /// The offending value.
        value: String,
    },
    /// `ESCUREL_RUNNER_MAX_DEPTH` was set but is not a valid integer.
    #[error("invalid ESCUREL_RUNNER_MAX_DEPTH {value:?}: expected a non-negative integer")]
    InvalidMaxDepth {
        /// The offending value.
        value: String,
    },
    /// `ESCUREL_RUNNER_MAX_RUNS_PER_ROOT` was set but is not a positive
    /// integer (the budget must be at least `1`).
    #[error("invalid ESCUREL_RUNNER_MAX_RUNS_PER_ROOT {value:?}: expected a positive integer")]
    InvalidMaxRunsPerRoot {
        /// The offending value.
        value: String,
    },
    /// A positive-`u64` quota env var was set but is not a positive integer.
    #[error("invalid {key} {value:?}: expected a positive integer")]
    InvalidQuotaU64 {
        /// The offending env var name.
        key: String,
        /// The offending value.
        value: String,
    },
    /// `ESCUREL_RUNNER_MAX_HARNESS_PROCS` was set but is not a positive integer.
    #[error("invalid ESCUREL_RUNNER_MAX_HARNESS_PROCS {value:?}: expected a positive integer")]
    InvalidMaxHarnessProcs {
        /// The offending value.
        value: String,
    },
    /// A provider setting (`ESCUREL_RUNNER_<PRESET>_*`, `ESCUREL_RUNNER_CHAT_COMPLETIONS_*`)
    /// was set to a value it cannot take.
    #[error("invalid {key} {value:?}: expected {expected}")]
    InvalidProviderSetting {
        /// The offending env var name.
        key: &'static str,
        /// The offending value.
        value: String,
        /// What the variable takes.
        expected: &'static str,
    },
    /// A distributed-runtime setting (#818: `ESCUREL_RUNNER_LABELS`,
    /// `ESCUREL_RUNNER_PROBE_INTERVAL`, `ESCUREL_RUNNER_CLAIM_LEASE`) was set
    /// to a value it cannot take.
    #[error("invalid {key} {value:?}: {reason}")]
    InvalidRuntimeSetting {
        /// The offending env var name.
        key: &'static str,
        /// The offending value.
        value: String,
        /// Why it was refused.
        reason: String,
    },
    /// `ESCUREL_RUNNER_DRAIN_TIMEOUT` was set but is not a valid duration.
    #[error("invalid ESCUREL_RUNNER_DRAIN_TIMEOUT {value:?}: expected e.g. 30s, 1500ms")]
    InvalidDrainTimeout {
        /// The offending value.
        value: String,
    },
}

/// Whether an OpenAI-compatible provider's tool calling is taken as given or
/// verified first (`ESCUREL_RUNNER_<PRESET>_TOOLS`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ToolSupport {
    /// The provider documents tool calling; no probe.
    Native,
    /// Verify with a probe request before a run; refuse without.
    Probe,
}

impl ToolSupport {
    /// Parse `native` / `probe` (case-insensitive).
    #[must_use]
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "native" => Some(Self::Native),
            "probe" => Some(Self::Probe),
            _ => None,
        }
    }
}

/// What a deployment configured for one OpenAI-compatible preset
/// (`alibaba`, `hetzner`, `openai-compatible`), read from
/// `ESCUREL_RUNNER_<PRESET>_*`. Every `None` takes the preset's default in
/// `escurel-runner-harness`. The API KEY is not a field: only the path to the
/// file holding it is, so the key can never reach a log through the derived
/// `Debug` — the runner reads the file where the harness is built.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct OpenAiProviderConfig {
    /// `…_BASE_URL`: the `/v1`-style base `/chat/completions` hangs off.
    pub base_url: Option<String>,
    /// `…_API_KEY_FILE`: a file holding the key (a mounted secret).
    pub api_key_file: Option<String>,
    /// `…_MODEL`: the model for ordinary runs (event, chat, manual).
    pub model: Option<String>,
    /// `…_LONG_MODEL`: the model for long, multi-step runs — workflow steps.
    pub long_model: Option<String>,
    /// `…_STREAM`: `true`/`false`; unset takes the preset's default.
    pub stream: Option<bool>,
    /// `…_TOOLS`: `native` (documented tool calling) or `probe` (verify first).
    pub tools: Option<ToolSupport>,
    /// `…_REASONING_EFFORT`: passed through as `reasoning_effort`.
    pub reasoning_effort: Option<String>,
    /// `…_MAX_TOTAL_TOKENS`: cumulative provider-reported token cap per run.
    pub max_total_tokens: Option<u64>,
}

/// The variable names of one preset, spelled out so a grep for any of them
/// lands here (and the config-key registry's source scan sees them).
struct ProviderKeys {
    base_url: &'static str,
    api_key_file: &'static str,
    model: &'static str,
    long_model: &'static str,
    stream: &'static str,
    tools: &'static str,
    reasoning_effort: &'static str,
    max_total_tokens: &'static str,
}

const ALIBABA_KEYS: ProviderKeys = ProviderKeys {
    base_url: "ESCUREL_RUNNER_ALIBABA_BASE_URL",
    api_key_file: "ESCUREL_RUNNER_ALIBABA_API_KEY_FILE",
    model: "ESCUREL_RUNNER_ALIBABA_MODEL",
    long_model: "ESCUREL_RUNNER_ALIBABA_LONG_MODEL",
    stream: "ESCUREL_RUNNER_ALIBABA_STREAM",
    tools: "ESCUREL_RUNNER_ALIBABA_TOOLS",
    reasoning_effort: "ESCUREL_RUNNER_ALIBABA_REASONING_EFFORT",
    max_total_tokens: "ESCUREL_RUNNER_ALIBABA_MAX_TOTAL_TOKENS",
};
const HETZNER_KEYS: ProviderKeys = ProviderKeys {
    base_url: "ESCUREL_RUNNER_HETZNER_BASE_URL",
    api_key_file: "ESCUREL_RUNNER_HETZNER_API_KEY_FILE",
    model: "ESCUREL_RUNNER_HETZNER_MODEL",
    long_model: "ESCUREL_RUNNER_HETZNER_LONG_MODEL",
    stream: "ESCUREL_RUNNER_HETZNER_STREAM",
    tools: "ESCUREL_RUNNER_HETZNER_TOOLS",
    reasoning_effort: "ESCUREL_RUNNER_HETZNER_REASONING_EFFORT",
    max_total_tokens: "ESCUREL_RUNNER_HETZNER_MAX_TOTAL_TOKENS",
};
const OPENAI_KEYS: ProviderKeys = ProviderKeys {
    base_url: "ESCUREL_RUNNER_OPENAI_BASE_URL",
    api_key_file: "ESCUREL_RUNNER_OPENAI_API_KEY_FILE",
    model: "ESCUREL_RUNNER_OPENAI_MODEL",
    long_model: "ESCUREL_RUNNER_OPENAI_LONG_MODEL",
    stream: "ESCUREL_RUNNER_OPENAI_STREAM",
    tools: "ESCUREL_RUNNER_OPENAI_TOOLS",
    reasoning_effort: "ESCUREL_RUNNER_OPENAI_REASONING_EFFORT",
    max_total_tokens: "ESCUREL_RUNNER_OPENAI_MAX_TOTAL_TOKENS",
};

fn parse_provider<F>(keys: &ProviderKeys, lookup: &F) -> Result<OpenAiProviderConfig, ConfigError>
where
    F: Fn(&str) -> Option<String>,
{
    let get = |k: &str| {
        lookup(k)
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
    };
    let stream = match get(keys.stream) {
        None => None,
        Some(v) => match v.to_ascii_lowercase().as_str() {
            "1" | "true" | "on" | "yes" => Some(true),
            "0" | "false" | "off" | "no" => Some(false),
            _ => {
                return Err(ConfigError::InvalidProviderSetting {
                    key: keys.stream,
                    value: v,
                    expected: "true or false",
                });
            }
        },
    };
    let tools = match get(keys.tools) {
        None => None,
        Some(v) => Some(
            ToolSupport::parse(&v).ok_or(ConfigError::InvalidProviderSetting {
                key: keys.tools,
                value: v,
                expected: "native or probe",
            })?,
        ),
    };
    let max_total_tokens = match get(keys.max_total_tokens) {
        None => None,
        Some(v) => match v.parse::<u64>() {
            Ok(n) if n > 0 => Some(n),
            _ => {
                return Err(ConfigError::InvalidProviderSetting {
                    key: keys.max_total_tokens,
                    value: v,
                    expected: "a positive integer",
                });
            }
        },
    };
    Ok(OpenAiProviderConfig {
        base_url: get(keys.base_url),
        api_key_file: get(keys.api_key_file),
        model: get(keys.model),
        long_model: get(keys.long_model),
        stream,
        tools,
        reasoning_effort: get(keys.reasoning_effort),
        max_total_tokens,
    })
}

/// Runtime configuration for the runner process.
///
/// Construct it with [`RunnerConfig::from_env`]; every field has a sane
/// default so an unconfigured `escurel-runner` starts in dev mode.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RunnerConfig {
    /// Address the runner's own HTTP server binds to.
    /// Source: `ESCUREL_RUNNER_LISTEN` (default [`DEFAULT_LISTEN`]).
    pub listen: SocketAddr,
    /// Base URL of the escurel gateway exposing `/mcp`. Unused this
    /// issue, wired for later work-items.
    /// Source: `ESCUREL_RUNNER_GATEWAY_URL` (default
    /// [`DEFAULT_GATEWAY_URL`]).
    pub gateway_url: String,
    /// Deployment environment for the log/telemetry contract.
    /// Source: `ESCUREL_RUNNER_ENV` (default [`DEFAULT_ENV`]).
    pub env: String,
    /// Build version string, taken from `CARGO_PKG_VERSION` at compile
    /// time. Stamped on every log record per the substrate contract.
    pub version: String,
    /// Optional shared secret the webhook listener requires on inbound
    /// `POST /trigger` requests. When set, the request must carry a valid
    /// HMAC-SHA256 signature of the raw body in the header
    /// `X-Escurel-Webhook-Signature: sha256=<hex>` (#147); an unsigned or
    /// mismatched request is rejected `401`. `None` leaves the endpoint
    /// open (dev mode).
    /// Source: `ESCUREL_WEBHOOK_SECRET` (unset → `None`).
    pub webhook_secret: Option<String>,
    /// The channel courier's proactive-delivery endpoint (async-ops Phase 3).
    /// When set, the runner POSTs a terminal operation's result here — keyed on
    /// the `conversation_ref` the caller stored at `start_operation` — so the
    /// agent's `/v1/outbound` seam can deliver it to the originating chat
    /// channel. Delivery is at-least-once (the courier dedups on
    /// `operation_id`). `None` disables outbound delivery (e.g. an A2A/pull
    /// deployment where callers poll `get_operation`/`tasks/get`).
    /// Source: `ESCUREL_RUNNER_OUTBOUND_URL` (unset → `None`).
    pub outbound_url: Option<String>,
    /// Shared server-to-server bearer presented on the outbound delivery POST
    /// (async-ops Phase 3). The agent's delivery receiver
    /// (`AGENT_ASYNC_CALLBACK_BEARER`) requires it — the callback carries a
    /// delivery instruction, not an end-user identity, so a static shared secret
    /// between the runner deploy and the agent is the whole auth. `None` sends no
    /// `Authorization` header (a sink that does not require one, e.g. a pull-only
    /// deployment or a test stub).
    /// Source: `ESCUREL_RUNNER_OUTBOUND_BEARER` (unset → `None`).
    pub outbound_bearer: Option<String>,
    /// Tenant the runner polls and stamps onto every normalised
    /// [`crate::Trigger`]. The gateway is single-tenant per indexer, so
    /// this is the tenant whose inbox the poller drains.
    /// Source: `ESCUREL_RUNNER_TENANT` (unset → `None`; the poller is
    /// disabled when either this or [`Self::token`] is absent).
    pub tenant: Option<String>,
    /// Tenant-scoped bearer the runner presents to the gateway's `/mcp`
    /// when polling `list_inbox`. Held opaque; never logged.
    /// Source: `ESCUREL_RUNNER_TOKEN` (unset → `None`; the poller is
    /// disabled when either this or [`Self::tenant`] is absent).
    pub token: Option<String>,
    /// A file holding the bearer, kept fresh by a sidecar (a laptop or
    /// on-prem runner on a short-lived service credential): re-read whenever
    /// it changes, so a rotation needs no restart. Used when
    /// [`Self::token`] is unset. Source: `ESCUREL_RUNNER_TOKEN_FILE`.
    pub token_file: Option<String>,
    /// Channel capacity (bound) of the dispatch queue.
    /// Source: `ESCUREL_RUNNER_QUEUE_CAP` (default [`DEFAULT_QUEUE_CAP`]).
    pub queue_cap: usize,
    /// Bound on the dedup seen-set.
    /// Source: `ESCUREL_RUNNER_SEEN_CAP` (default [`DEFAULT_SEEN_CAP`]).
    pub seen_cap: usize,
    /// Interval between inbox polls. Accepts a humantime-style duration
    /// (`30s`, `1500ms`, `2m`); tests use a small value (`1s`) to keep the
    /// loop fast.
    /// Source: `ESCUREL_RUNNER_POLL_INTERVAL` (default
    /// [`DEFAULT_POLL_INTERVAL`]).
    pub poll_interval: Duration,
    /// How old a request on a tailed label may be and still be acted on
    /// after a restart (hardening H2): the tails resume from their persisted
    /// cursor, and anything older than this is skipped rather than replayed
    /// (a week-old `cancel` must not fire). Same duration grammar as
    /// `poll_interval`. Source: `ESCUREL_RUNNER_TAIL_MAX_AGE` (default 10m).
    pub tail_max_age: Duration,
    /// How often the runner refreshes its own status record
    /// (`runner-status:<runner_id>`, one overwritten row) when nothing
    /// changed (workbench backend P2-4); a change is reported at once. The
    /// interval travels in the record, so a reader derives staleness from
    /// it. Same duration grammar as `poll_interval`. Source:
    /// `ESCUREL_RUNNER_STATUS_INTERVAL` (default 5m; the readiness window
    /// follows it, twice the interval).
    pub status_interval: Duration,
    /// The harnesses a manual start may ask for by name (workbench backend
    /// P2-5). A request outside the list fails the run closed. Source:
    /// `ESCUREL_RUNNER_HARNESS_ALLOW` (comma-separated; default = the
    /// configured harness alone).
    pub harness_allow: Vec<String>,
    /// The models a skill page's `model:` may pick in place of the runner's
    /// configured one. A model outside the list fails the run closed; the
    /// configured model itself needs no entry. Source:
    /// `ESCUREL_RUNNER_MODEL_ALLOW` (comma-separated; default empty).
    pub model_allow: Vec<String>,
    /// The model chat-lane runs use in place of the configured one, unless the
    /// skill page names its own `model:`. Set by the operator, so it needs no
    /// allow-list entry. Source: `ESCUREL_RUNNER_CHAT_MODEL` (default unset).
    pub chat_model: Option<String>,
    /// This runner's name in its status reports. Source:
    /// `ESCUREL_RUNNER_ID` (default `<HOSTNAME>:<pid>`, or `runner:<pid>`).
    pub runner_id: String,
    /// Optional human-friendly display name advertised on `escurel-runtime`
    /// (`display_name`). Source: `ESCUREL_RUNNER_NAME` (default unset).
    pub runner_name: Option<String>,
    /// Optional default thinking level applied to thinking-capable harnesses
    /// (`low` | `medium` | `high` | `max`). Ignored on non-thinking harnesses.
    /// Source: `ESCUREL_RUNNER_THINKING` (default unset).
    pub thinking: Option<escurel_types::runtime::ThinkingLevel>,
    /// What this runner carries for `requires: {labels}` routing (#818), e.g.
    /// `site:muc`, `has:sap-gui`. Advertised on its `runtime` page. Source:
    /// `ESCUREL_RUNNER_LABELS` (comma-separated; default none).
    pub labels: Vec<String>,
    /// Take only work whose skill's `requires:` names one of [`Self::labels`]
    /// or a non-default harness (#818). Source: `ESCUREL_RUNNER_EXCLUSIVE`
    /// (default off). Recommended for laptop and on-prem runners.
    pub exclusive: bool,
    /// Which inbox events are this runner's work at all. Source:
    /// `ESCUREL_RUNNER_DISPATCH`: `all` (default) dispatches every `user`
    /// event; `agent` only those an agent profile is declared for (the
    /// skill's `agent:` default, or an event's request for an agent that
    /// lists the skill), plus chat turns, workflow steps and manual starts.
    /// Under `agent` every other event stays in the inbox, unprocessed, for
    /// its own consumer, and a requeue of it does not run it either.
    pub dispatch: crate::runtime::DispatchPolicy,
    /// How often the runner re-probes its harness CLIs' versions and
    /// rewrites its `runtime` page when they changed (#818). Zero is refused.
    /// Source: `ESCUREL_RUNNER_PROBE_INTERVAL` (default 10m).
    pub probe_interval: Duration,
    /// How long a `claim_event` lease on an inbox event lasts (#818); a
    /// renewal task renews held leases every third of it. 1s..=1h (the
    /// gateway's bound) and at least two poll intervals, else a named config
    /// error. Source: `ESCUREL_RUNNER_CLAIM_LEASE` (default the larger of 60s
    /// and four poll intervals, capped at 1h).
    pub claim_lease: Duration,
    /// How many inbox events one poll admits at once (#828): routing plus the
    /// `claim_event` call each, `buffered` so the inbox order is kept. 1..=64,
    /// else a named config error. Source: `ESCUREL_RUNNER_ADMIT_CONCURRENCY`
    /// (default [`DEFAULT_ADMIT_CONCURRENCY`]).
    pub admit_concurrency: usize,
    /// How long a cancelled run's harness subprocess gets between SIGTERM
    /// and SIGKILL (workbench backend P2-3a). Same duration grammar as
    /// `poll_interval`. Source: `ESCUREL_RUNNER_CANCEL_GRACE` (default
    /// [`crate::DEFAULT_CANCEL_GRACE`], 5s).
    pub cancel_grace: Duration,
    /// How often the runner synthesizes a `lint` invocation (compile-first-wiki
    /// G2): each tick it `capture_event`s a `label_skill: lint` event with a
    /// deterministic per-window id, so the reactive loop drives the scheduled
    /// semantic-health pass. `None` ⇒ disabled (the default) — a markdown-only
    /// tenant never lints and behaves exactly as before.
    /// Source: `ESCUREL_RUNNER_LINT_INTERVAL` (default: unset/disabled).
    pub lint_interval: Option<Duration>,
    /// How often the schedule loop re-reads the skill catalogue and fires
    /// any skill whose `schedule:` window has opened (#819) — the worst-case
    /// lateness of a scheduled trigger. Same duration grammar as
    /// `poll_interval`; zero is refused. Source:
    /// `ESCUREL_RUNNER_SCHEDULE_TICK` (default [`DEFAULT_SCHEDULE_TICK`], 30s).
    pub schedule_tick: Duration,
    /// How long after its start a `schedule:` window may still fire; an
    /// older latest window is not run late (#819). Zero is refused; the
    /// runner raises a value below `schedule_tick` to the tick (a window
    /// must survive at least one tick to be seen). Source:
    /// `ESCUREL_RUNNER_SCHEDULE_GRACE` (default [`DEFAULT_SCHEDULE_GRACE`], 15m).
    pub schedule_grace: Duration,
    /// Filesystem path of the runner-local durable run ledger (its own
    /// DuckDB file — the idempotency authority that survives a restart; a
    /// SQLite-era file at the path, or at the old `.sqlite` default beside a
    /// new default, is imported once on boot).
    /// Source: `ESCUREL_RUNNER_LEDGER_PATH` (default
    /// [`DEFAULT_LEDGER_PATH`]).
    pub ledger_path: String,
    /// Which harness adapter dispatches each packaged trigger (`echo` /
    /// `claude` / `codex` / `agy` / `gemini`). Data-driven selection so a new
    /// adapter arrives without touching the dispatch path.
    /// Source: `ESCUREL_RUNNER_HARNESS` (default [`DEFAULT_HARNESS`]).
    pub harness: String,
    /// Path to the `claude` binary the Claude Code adapter (#152) spawns.
    /// Source: `ESCUREL_RUNNER_CLAUDE_BIN` (default [`DEFAULT_CLAUDE_BIN`]).
    pub claude_bin: String,
    /// Optional `--model` the Claude Code adapter passes to `claude` (an
    /// alias like `opus`/`sonnet` or a full model id); `None` lets `claude`
    /// pick its configured default.
    /// Source: `ESCUREL_RUNNER_CLAUDE_MODEL` (unset → `None`).
    pub claude_model: Option<String>,
    /// Path to the `codex` binary the Codex adapter (#153) spawns.
    /// Source: `ESCUREL_RUNNER_CODEX_BIN` (default [`DEFAULT_CODEX_BIN`]).
    pub codex_bin: String,
    /// Optional `-m/--model` the Codex adapter passes to `codex` (a model
    /// id like `o3`/`gpt-5-codex`); `None` lets `codex` pick its configured
    /// default.
    /// Source: `ESCUREL_RUNNER_CODEX_MODEL` (unset → `None`).
    pub codex_model: Option<String>,
    /// Path to the `agy` binary the Antigravity adapter spawns.
    /// Source: `ESCUREL_RUNNER_AGY_BIN` (default [`DEFAULT_AGY_BIN`]).
    pub agy_bin: String,
    /// Optional `--model` the agy adapter passes to `agy`. Worth setting:
    /// without it `agy` follows whatever `/model` last selected
    /// interactively, which is not a property a deployment should inherit.
    /// Source: `ESCUREL_RUNNER_AGY_MODEL` (unset → `None`).
    pub agy_model: Option<String>,
    /// The home directory holding `agy`'s credentials (`~/.gemini`). Each
    /// run gets a private `HOME` linked over this one so the scoped bearer
    /// never lands in the operator's own MCP config.
    /// Source: `ESCUREL_RUNNER_AGY_HOME` (unset → the process's `HOME`).
    pub agy_home: Option<String>,
    /// Path to the `muse` binary the Muse Code adapter spawns (#451).
    /// Source: `ESCUREL_RUNNER_MUSE_BIN` (default [`DEFAULT_MUSE_BIN`]).
    pub muse_bin: String,
    /// Optional `--model` the muse adapter passes to `muse exec`; `None`
    /// lets `muse` use the model its settings configure.
    /// Source: `ESCUREL_RUNNER_MUSE_MODEL` (unset → `None`).
    pub muse_model: Option<String>,
    /// The config directory holding `muse`'s provider credentials
    /// (`~/.config`). Each run gets a private `XDG_CONFIG_HOME` linked over
    /// this one, so the scoped bearer never lands in the operator's own
    /// `settings.json` and the operator's MCP servers never reach the run.
    /// Source: `ESCUREL_RUNNER_MUSE_CONFIG_HOME` (unset → `$XDG_CONFIG_HOME`,
    /// else `$HOME/.config`).
    pub muse_config_home: Option<String>,
    /// Issuer for a bearer the runner MINTS for itself, instead of holding
    /// a static one. Absent means "not configured", never "guess": an issuer
    /// the gateway does not trust mints tokens that are silently rejected,
    /// which presents as an empty inbox rather than as a misconfiguration.
    /// Source: `ESCUREL_RUNNER_AUTH_ISSUER` (unset → `None`).
    pub auth_issuer: Option<String>,
    /// Audience for minted bearers.
    /// Source: `ESCUREL_RUNNER_AUTH_AUDIENCE` (default `escurel`).
    pub auth_audience: String,
    /// `kid` for minted bearers; derived from the key when absent, which is
    /// what keeps a rotation from stranding the identifier.
    /// Source: `ESCUREL_RUNNER_AUTH_KID` (unset → `None`).
    pub auth_kid: Option<String>,
    /// The deployment's role values (`ESCUREL_AUTH_{ADMIN,OPERATOR,RUNNER,BRIDGE}_ROLE_VALUE`,
    /// shared with the gateway), never carried by a token this runner mints for a person: a
    /// custom admin value in a bridge turn's `captured_groups` is dropped like `escurel:admin`
    /// (crew Q-F10). The `escurel:` defaults are stripped regardless.
    pub reserved_role_values: Vec<String>,
    /// `sub` claim for minted bearers — a SERVICE principal, since the
    /// runner acts on events whose author has gone home.
    /// Source: `ESCUREL_RUNNER_AUTH_SUBJECT` (default `escurel-runner`).
    pub auth_subject: String,

    /// How long each minted gateway bearer lives, in seconds.
    ///
    /// Source: `ESCUREL_RUNNER_AUTH_TTL_SECS` (default 30 minutes). Exists so
    /// a test can outlive a bearer in seconds and prove the long-running
    /// loops re-mint rather than freezing one at boot.
    pub auth_ttl_secs: u64,

    /// Model-turn bound for the harness, when the deployment sets one.
    ///
    /// Source: `ESCUREL_RUNNER_MAX_TURNS` (unset → the harness's own
    /// default). A knob rather than a raised default: a run that stops short
    /// is usually looping, and buying it more turns buys more looping. Raise
    /// it against a measurement, not a hunch.
    pub harness_max_turns: Option<u32>,
    /// API key for the Gemini adapter — the one harness that needs no CLI,
    /// no node runtime and no interactive login, which is what makes it the
    /// harness a container can actually run.
    /// Source: `ESCUREL_GEMINI_API_KEY` (unset → `None`; selecting the
    /// `gemini` harness without it is a startup refusal, not a silent
    /// fallback to a harness that does nothing).
    pub gemini_api_key: Option<String>,
    /// Optional model id for the Gemini adapter; `None` uses the adapter's
    /// default.
    /// Source: `ESCUREL_RUNNER_GEMINI_MODEL` (unset → `None`).
    pub gemini_model: Option<String>,
    /// Optional Generative Language API base for the Gemini adapter. Exists
    /// so a deterministic test can point the adapter at a real local server
    /// that speaks the wire shape.
    /// Source: `ESCUREL_RUNNER_GEMINI_BASE_URL` (unset → `None`).
    pub gemini_base_url: Option<String>,
    /// GCP project used by the Vertex Gemini route.
    pub gemini_vertex_project: Option<String>,
    /// Vertex model location.
    pub gemini_vertex_location: Option<String>,
    /// Local integration test override for the metadata endpoint.
    pub gemini_metadata_url: Option<String>,
    /// Cumulative provider reported token cap for a Gemini run.
    pub gemini_max_total_tokens: Option<u64>,
    /// The `alibaba` preset (Model Studio). Source: `ESCUREL_RUNNER_ALIBABA_*`.
    pub alibaba: OpenAiProviderConfig,
    /// The `hetzner` preset (Hetzner Inference API). Source: `ESCUREL_RUNNER_HETZNER_*`.
    pub hetzner: OpenAiProviderConfig,
    /// The `openai-compatible` preset (any endpoint). Source: `ESCUREL_RUNNER_OPENAI_*`.
    pub openai_compatible: OpenAiProviderConfig,
    /// Bound on one model HTTP request of an OpenAI-compatible preset.
    /// Source: `ESCUREL_RUNNER_CHAT_COMPLETIONS_REQUEST_TIMEOUT` (unset → the harness default, 180s).
    pub chat_completions_request_timeout: Option<Duration>,
    /// Retries of a 429/5xx model response. Source:
    /// `ESCUREL_RUNNER_CHAT_COMPLETIONS_MAX_RETRIES` (unset → the harness default, 3).
    pub chat_completions_max_retries: Option<u32>,
    /// First retry wait, doubled per retry (a `Retry-After` wins). Source:
    /// `ESCUREL_RUNNER_CHAT_COMPLETIONS_RETRY_BACKOFF` (unset → the harness default, 1s).
    pub chat_completions_retry_backoff: Option<Duration>,
    /// The agent's A2A endpoint the `delegate` harness POSTs `message/send` /
    /// `tasks/get` to (async-ops Phase 4 slice 3c). escurel is the orchestrator;
    /// a `harness: delegate` step hands the domain work to the agent here.
    /// `None` disables delegation — a delegate step then fails closed (the
    /// harness gets no delegation parameters). Required for a delegate deploy.
    /// Source: `ESCUREL_RUNNER_AGENT_A2A_URL` (unset → `None`).
    pub agent_a2a_url: Option<String>,
    /// The `aud` the runner→agent delegation token is minted for (the AGENT's
    /// audience, never escurel's own — an escurel token and a delegation token
    /// must never be interchangeable). Paired with [`Self::agent_a2a_url`];
    /// without it a delegate step cannot be authenticated and fails closed.
    /// Source: `ESCUREL_RUNNER_AGENT_A2A_AUDIENCE` (unset → `None`).
    pub agent_a2a_audience: Option<String>,
    /// Cap on reconciler attempts per run before recording `failed` (#155).
    /// Always at least `1` (one attempt is made even with retries disabled).
    /// Source: `ESCUREL_RUNNER_MAX_ATTEMPTS` (default [`DEFAULT_MAX_ATTEMPTS`]).
    pub max_attempts: u32,

    /// Wall-clock bound on one run attempt.
    ///
    /// Source: `ESCUREL_RUNNER_RUN_TIMEOUT` (default
    /// [`DEFAULT_RUN_TIMEOUT`]). On expiry subprocess attempts are transient.
    /// Gemini attempts stop permanently because model usage may be unknown.
    pub run_timeout: Duration,
    /// Chat lane (governed chat agent): how many chat runs may run at once,
    /// beside — never behind — the serial lane.
    /// Source: `ESCUREL_RUNNER_CHAT_CONCURRENCY` (default 2).
    pub chat_concurrency: usize,
    /// A chat run's attempt bound. Source: `ESCUREL_RUNNER_CHAT_TIMEOUT`
    /// (default 120 s).
    pub chat_timeout: Duration,
    /// A chat run's attempts cap. Source: `ESCUREL_RUNNER_CHAT_MAX_ATTEMPTS`
    /// (default 1: a person is waiting, and a retry repeats the whole answer).
    pub chat_max_attempts: u32,
    /// How many recent turns a chat run is shown.
    /// Source: `ESCUREL_RUNNER_CHAT_HISTORY_TURNS` (default 20).
    pub chat_history_turns: u32,
    /// Base backoff before the first reconciler retry; grows per attempt.
    /// Source: `ESCUREL_RUNNER_RETRY_BACKOFF` (default
    /// [`DEFAULT_RETRY_BACKOFF`]).
    pub retry_backoff: Duration,
    /// How long to keep waiting on a gateway that is not answering at all
    /// before giving up on the run.
    ///
    /// Separate from `max_attempts` on purpose: that one bounds how often a
    /// RUN is worth trying, and a refused connection is not a fact about the
    /// run. See [`escurel_runner_core::ReconcileError::Unavailable`].
    /// Source: `ESCUREL_RUNNER_UNAVAILABLE_GRACE` (default
    /// [`DEFAULT_UNAVAILABLE_GRACE`]).
    pub unavailable_grace: Duration,
    /// Cascade depth cap; a trigger deeper than this is dead-lettered
    /// `depth_exceeded` at the dispatch gate (#157).
    /// Source: `ESCUREL_RUNNER_MAX_DEPTH` (default [`DEFAULT_MAX_DEPTH`]).
    pub max_depth: u32,
    /// Per-root run budget; runs sharing a `root_event_id` beyond this are
    /// dead-lettered `budget_exceeded` (#157).
    /// Source: `ESCUREL_RUNNER_MAX_RUNS_PER_ROOT` (default
    /// [`DEFAULT_MAX_RUNS_PER_ROOT`]).
    pub max_runs_per_root: u64,
    /// Per-tenant runs/min quota; over-budget triggers are throttled (#158).
    /// Source: `ESCUREL_RUNNER_TENANT_RUNS_PER_MIN` (default
    /// [`DEFAULT_TENANT_RUNS_PER_MIN`]).
    pub tenant_runs_per_min: u64,
    /// Per-tenant max concurrent in-flight runs; over-limit triggers are
    /// throttled (#158).
    /// Source: `ESCUREL_RUNNER_TENANT_MAX_CONCURRENT` (default
    /// [`DEFAULT_TENANT_MAX_CONCURRENT`]).
    pub tenant_max_concurrent: u64,
    /// Global cap on concurrent harness subprocesses across all tenants (#158).
    /// Source: `ESCUREL_RUNNER_MAX_HARNESS_PROCS` (default
    /// [`DEFAULT_MAX_HARNESS_PROCS`]).
    pub max_harness_procs: usize,
    /// Write a run's lifecycle (`run-started` / `run-attempt` /
    /// `run-finished`) as `escurel:run` system events on the gateway
    /// (`ESCUREL_RUNNER_EMIT_EVENTS`, default on). Best-effort either way;
    /// off means the workbench sees events and drafts but no runs.
    pub emit_run_events: bool,
    /// Narrow each run's agent token to its target skill (#510 step 2,
    /// workbench P3-6): `escurel:agent` + the skill's `acl.create` /
    /// `acl.update` groups instead of `escurel:admin`, so the harness may
    /// write that skill's instances and nothing else
    /// (`ESCUREL_RUNNER_AGENT_NARROW`, default off until a corpus's write-ACL
    /// model is verified — a skill with no write grant then runs an agent
    /// that can write nothing). The runner's own bookkeeping keeps admin.
    pub agent_narrow: bool,
    /// SIGTERM drain timeout: how long shutdown lets in-flight runs finish
    /// before exiting anyway (#158).
    /// Source: `ESCUREL_RUNNER_DRAIN_TIMEOUT` (default
    /// [`DEFAULT_DRAIN_TIMEOUT`]).
    pub drain_timeout: Duration,
}

impl RunnerConfig {
    /// Whether `model` is permitted by `ESCUREL_RUNNER_MODEL_ALLOW`.
    /// Supports wildcard `"*"` alongside exact model ids; an empty list fails closed.
    #[must_use]
    pub fn allows_model(&self, model: &str) -> bool {
        self.model_allow.iter().any(|a| a == "*" || a == model)
    }

    /// The runner's gateway credential, however this deployment supplies it.
    ///
    /// A static `ESCUREL_RUNNER_TOKEN` wins when set, so an existing
    /// deployment is unaffected; then `ESCUREL_RUNNER_TOKEN_FILE` (read now,
    /// re-read when it changes). Otherwise, with an issuer and a signing key,
    /// the runner mints its own — which is the shape a cluster wants: a
    /// pasted bearer expires silently, and a runner whose token has lapsed
    /// still answers `/healthz` and simply stops filing anything.
    ///
    /// `None` means no credential at all; the poller and dispatch loop stay
    /// disabled, as they already do without a token.
    ///
    /// # Errors
    /// When a signing key is present but unusable.
    pub fn token_source(
        &self,
        signing_key_pem: Option<&str>,
    ) -> Option<Result<crate::TokenSource, crate::AuthError>> {
        // A supplied bearer and no key: the runner cannot sign, so its runs get their tokens from
        // the gateway (`mint_run_token`, #828) — the out-of-cluster runner on `escurel:runner`.
        if let Some(token) = &self.token {
            return Some(Ok(crate::TokenSource::via_gateway(
                crate::TokenSource::Static(token.clone()),
            )));
        }
        if let Some(path) = &self.token_file {
            return Some(
                crate::TokenFile::open(path)
                    .map(|file| crate::TokenSource::via_gateway(crate::TokenSource::File(file))),
            );
        }
        let issuer = self.auth_issuer.clone()?;
        let key = signing_key_pem.filter(|k| !k.trim().is_empty())?;
        let tenant = self.tenant.clone().unwrap_or_else(|| "default".to_owned());
        Some(
            crate::Signer::build(
                issuer,
                self.auth_audience.clone(),
                tenant,
                self.auth_kid.clone(),
                key,
            )
            .map_err(crate::AuthError::from)
            .map(|signer| crate::TokenSource::Minted {
                signer: signer.with_reserved_groups(self.reserved_role_values.clone()),
                subject: self.auth_subject.clone(),
                ttl_secs: self.auth_ttl_secs,
                cached: std::sync::Mutex::new(None),
            }),
        )
    }

    /// Load configuration from `ESCUREL_RUNNER_*` environment variables,
    /// falling back to the documented defaults.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_env_with(|key| std::env::var(key).ok())
    }

    /// Load configuration using an explicit lookup closure. Exposed so
    /// unit tests can exercise parsing/defaults without mutating the
    /// process-global environment (which would race other tests).
    pub fn from_env_with<F>(lookup: F) -> Result<Self, ConfigError>
    where
        F: Fn(&str) -> Option<String>,
    {
        let listen_raw =
            lookup("ESCUREL_RUNNER_LISTEN").unwrap_or_else(|| DEFAULT_LISTEN.to_owned());
        let listen =
            listen_raw
                .parse::<SocketAddr>()
                .map_err(|source| ConfigError::InvalidListen {
                    value: listen_raw,
                    source,
                })?;

        let gateway_url =
            lookup("ESCUREL_RUNNER_GATEWAY_URL").unwrap_or_else(|| DEFAULT_GATEWAY_URL.to_owned());
        let env = lookup("ESCUREL_RUNNER_ENV").unwrap_or_else(|| DEFAULT_ENV.to_owned());
        let webhook_secret = lookup("ESCUREL_WEBHOOK_SECRET").filter(|s| !s.is_empty());
        // Trim both: a secret piped from `openssl rand -base64 32 | ...` carries a
        // trailing newline, and a newline in the URL or in the `Bearer` header value
        // makes reqwest's request builder fail ("builder error") so no delivery is
        // ever sent. Whitespace is never meaningful in either of these.
        let outbound_url = lookup("ESCUREL_RUNNER_OUTBOUND_URL")
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        let outbound_bearer = lookup("ESCUREL_RUNNER_OUTBOUND_BEARER")
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());

        let tenant = lookup("ESCUREL_RUNNER_TENANT").filter(|s| !s.is_empty());
        let token = lookup("ESCUREL_RUNNER_TOKEN").filter(|s| !s.is_empty());
        let token_file = lookup("ESCUREL_RUNNER_TOKEN_FILE")
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());

        let queue_cap = parse_usize("ESCUREL_RUNNER_QUEUE_CAP", &lookup, DEFAULT_QUEUE_CAP)?;
        let seen_cap = parse_usize("ESCUREL_RUNNER_SEEN_CAP", &lookup, DEFAULT_SEEN_CAP)?;

        let poll_interval = match lookup("ESCUREL_RUNNER_POLL_INTERVAL") {
            Some(raw) if !raw.is_empty() => {
                parse_duration(&raw).ok_or(ConfigError::InvalidPollInterval { value: raw })?
            }
            _ => DEFAULT_POLL_INTERVAL,
        };

        let tail_max_age = match lookup("ESCUREL_RUNNER_TAIL_MAX_AGE") {
            Some(raw) if !raw.is_empty() => {
                parse_duration(&raw).ok_or(ConfigError::InvalidPollInterval { value: raw })?
            }
            _ => Duration::from_secs(10 * 60),
        };
        let status_interval = match lookup("ESCUREL_RUNNER_STATUS_INTERVAL") {
            Some(raw) if !raw.is_empty() => {
                parse_duration(&raw).ok_or(ConfigError::InvalidPollInterval { value: raw })?
            }
            _ => DEFAULT_STATUS_INTERVAL,
        };
        let runner_id = match lookup("ESCUREL_RUNNER_ID") {
            Some(raw) if !raw.is_empty() => raw,
            _ => format!(
                "{}:{}",
                lookup("HOSTNAME")
                    .filter(|h| !h.is_empty())
                    .unwrap_or_else(|| "runner".to_owned()),
                std::process::id()
            ),
        };
        let runner_name = lookup("ESCUREL_RUNNER_NAME")
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        let thinking = match lookup("ESCUREL_RUNNER_THINKING")
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
        {
            None => None,
            Some(raw) => Some(
                escurel_types::runtime::ThinkingLevel::parse(&raw).ok_or_else(|| {
                    ConfigError::InvalidRuntimeSetting {
                        key: "ESCUREL_RUNNER_THINKING",
                        value: raw,
                        reason: "expected low, medium, high, or max".to_owned(),
                    }
                })?,
            ),
        };
        let cancel_grace = match lookup("ESCUREL_RUNNER_CANCEL_GRACE") {
            Some(raw) if !raw.is_empty() => {
                parse_duration(&raw).ok_or(ConfigError::InvalidPollInterval { value: raw })?
            }
            _ => crate::DEFAULT_CANCEL_GRACE,
        };

        // Opt-in lint schedule: unset ⇒ disabled. Reuses the poll-interval
        // duration grammar/error (both are "how often to tick").
        let lint_interval = match lookup("ESCUREL_RUNNER_LINT_INTERVAL") {
            Some(raw) if !raw.is_empty() => {
                Some(parse_duration(&raw).ok_or(ConfigError::InvalidPollInterval { value: raw })?)
            }
            _ => None,
        };

        let schedule_tick = match lookup("ESCUREL_RUNNER_SCHEDULE_TICK") {
            Some(raw) if !raw.is_empty() => parse_duration(&raw)
                .filter(|d| !d.is_zero())
                .ok_or(ConfigError::InvalidPollInterval { value: raw })?,
            _ => DEFAULT_SCHEDULE_TICK,
        };
        let schedule_grace = match lookup("ESCUREL_RUNNER_SCHEDULE_GRACE") {
            Some(raw) if !raw.is_empty() => parse_duration(&raw)
                .filter(|d| !d.is_zero())
                .ok_or(ConfigError::InvalidPollInterval { value: raw })?,
            _ => DEFAULT_SCHEDULE_GRACE,
        };

        let ledger_path = lookup("ESCUREL_RUNNER_LEDGER_PATH")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| DEFAULT_LEDGER_PATH.to_owned());

        let harness = lookup("ESCUREL_RUNNER_HARNESS")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| DEFAULT_HARNESS.to_owned());

        let claude_bin = lookup("ESCUREL_RUNNER_CLAUDE_BIN")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| DEFAULT_CLAUDE_BIN.to_owned());
        let claude_model = lookup("ESCUREL_RUNNER_CLAUDE_MODEL").filter(|s| !s.is_empty());

        let codex_bin = lookup("ESCUREL_RUNNER_CODEX_BIN")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| DEFAULT_CODEX_BIN.to_owned());
        let codex_model = lookup("ESCUREL_RUNNER_CODEX_MODEL").filter(|s| !s.is_empty());

        let agy_bin = lookup("ESCUREL_RUNNER_AGY_BIN")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| DEFAULT_AGY_BIN.to_owned());
        let agy_model = lookup("ESCUREL_RUNNER_AGY_MODEL").filter(|s| !s.is_empty());
        let agy_home = lookup("ESCUREL_RUNNER_AGY_HOME").filter(|s| !s.is_empty());

        let muse_bin = lookup("ESCUREL_RUNNER_MUSE_BIN")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| DEFAULT_MUSE_BIN.to_owned());
        let muse_model = lookup("ESCUREL_RUNNER_MUSE_MODEL").filter(|s| !s.is_empty());
        let muse_config_home = lookup("ESCUREL_RUNNER_MUSE_CONFIG_HOME").filter(|s| !s.is_empty());

        // `ESCUREL_GEMINI_API_KEY` (not `ESCUREL_RUNNER_…`) is the name the
        // deployment already binds from Secret Manager for `heron-escurel`;
        // inventing a runner-prefixed twin would mean two names for one
        // secret and a rotation that updates one of them.
        // The SIGNING KEY is deliberately not a field on this struct: it is
        // read where the token source is built, so a secret can never reach
        // a log through the derived `Debug`.
        let auth_issuer = lookup("ESCUREL_RUNNER_AUTH_ISSUER").filter(|s| !s.is_empty());
        let auth_audience = lookup("ESCUREL_RUNNER_AUTH_AUDIENCE")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "escurel".to_owned());
        let auth_kid = lookup("ESCUREL_RUNNER_AUTH_KID").filter(|s| !s.is_empty());
        let reserved_role_values: Vec<String> = [
            "ESCUREL_AUTH_ADMIN_ROLE_VALUE",
            "ESCUREL_AUTH_OPERATOR_ROLE_VALUE",
            "ESCUREL_AUTH_RUNNER_ROLE_VALUE",
            "ESCUREL_AUTH_BRIDGE_ROLE_VALUE",
        ]
        .iter()
        .filter_map(|k| lookup(k))
        .map(|v| v.trim().to_owned())
        .filter(|v| !v.is_empty())
        .collect();
        let harness_max_turns = lookup("ESCUREL_RUNNER_MAX_TURNS")
            .and_then(|v| v.parse::<u32>().ok())
            .filter(|v| *v > 0);
        let auth_ttl_secs = lookup("ESCUREL_RUNNER_AUTH_TTL_SECS")
            .and_then(|v| v.parse::<u64>().ok())
            .filter(|v| *v > 0)
            .unwrap_or(crate::auth::TTL_SECS);
        let auth_subject = lookup("ESCUREL_RUNNER_AUTH_SUBJECT")
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "escurel-runner".to_owned());

        let gemini_api_key = lookup("ESCUREL_GEMINI_API_KEY").filter(|s| !s.is_empty());
        let gemini_model = lookup("ESCUREL_RUNNER_GEMINI_MODEL").filter(|s| !s.is_empty());
        let gemini_base_url = lookup("ESCUREL_RUNNER_GEMINI_BASE_URL").filter(|s| !s.is_empty());
        let gemini_vertex_project = lookup("GOOGLE_CLOUD_PROJECT").filter(|s| !s.is_empty());
        let gemini_vertex_location = lookup("ESCUREL_RUNNER_GEMINI_VERTEX_LOCATION")
            .filter(|s| !s.is_empty())
            .or_else(|| Some("eu".to_owned()));
        let gemini_metadata_url =
            lookup("ESCUREL_RUNNER_GEMINI_METADATA_URL").filter(|s| !s.is_empty());
        let gemini_max_total_tokens = match lookup("ESCUREL_RUNNER_GEMINI_MAX_TOTAL_TOKENS") {
            Some(raw) => match raw.parse::<u64>() {
                Ok(n) if n > 0 => Some(n),
                _ => {
                    return Err(ConfigError::InvalidQuotaU64 {
                        key: "ESCUREL_RUNNER_GEMINI_MAX_TOTAL_TOKENS".to_owned(),
                        value: raw,
                    });
                }
            },
            None => None,
        };
        let alibaba = parse_provider(&ALIBABA_KEYS, &lookup)?;
        let hetzner = parse_provider(&HETZNER_KEYS, &lookup)?;
        let openai_compatible = parse_provider(&OPENAI_KEYS, &lookup)?;
        let cc_duration = |key: &'static str| match lookup(key).filter(|v| !v.trim().is_empty()) {
            None => Ok(None),
            Some(v) => {
                parse_duration(v.trim())
                    .map(Some)
                    .ok_or(ConfigError::InvalidProviderSetting {
                        key,
                        value: v,
                        expected: "a duration, e.g. 500ms, 30s, 2m",
                    })
            }
        };
        let chat_completions_request_timeout =
            cc_duration("ESCUREL_RUNNER_CHAT_COMPLETIONS_REQUEST_TIMEOUT")?;
        let chat_completions_retry_backoff =
            cc_duration("ESCUREL_RUNNER_CHAT_COMPLETIONS_RETRY_BACKOFF")?;
        let chat_completions_max_retries =
            match lookup("ESCUREL_RUNNER_CHAT_COMPLETIONS_MAX_RETRIES")
                .filter(|v| !v.trim().is_empty())
            {
                None => None,
                Some(v) => Some(v.trim().parse::<u32>().map_err(|_| {
                    ConfigError::InvalidProviderSetting {
                        key: "ESCUREL_RUNNER_CHAT_COMPLETIONS_MAX_RETRIES",
                        value: v.clone(),
                        expected: "a non-negative integer",
                    }
                })?),
            };
        let agent_a2a_url = lookup("ESCUREL_RUNNER_AGENT_A2A_URL").filter(|s| !s.is_empty());
        let agent_a2a_audience =
            lookup("ESCUREL_RUNNER_AGENT_A2A_AUDIENCE").filter(|s| !s.is_empty());

        let run_timeout = match lookup("ESCUREL_RUNNER_RUN_TIMEOUT") {
            Some(v) => parse_duration(&v).ok_or(ConfigError::InvalidRunTimeout { value: v })?,
            None => DEFAULT_RUN_TIMEOUT,
        };
        let chat_concurrency =
            parse_positive_u64("ESCUREL_RUNNER_CHAT_CONCURRENCY", &lookup, 2)? as usize;
        let chat_timeout = match lookup("ESCUREL_RUNNER_CHAT_TIMEOUT") {
            Some(v) if !v.is_empty() => {
                parse_duration(&v).ok_or(ConfigError::InvalidRunTimeout { value: v })?
            }
            _ => Duration::from_secs(120),
        };
        let chat_max_attempts = match lookup("ESCUREL_RUNNER_CHAT_MAX_ATTEMPTS") {
            Some(raw) if !raw.is_empty() => match raw.parse::<u32>() {
                Ok(n) if n >= 1 => n,
                _ => return Err(ConfigError::InvalidMaxAttempts { value: raw }),
            },
            _ => 1,
        };
        let chat_history_turns =
            parse_positive_u64("ESCUREL_RUNNER_CHAT_HISTORY_TURNS", &lookup, 20)?.min(1000) as u32;
        let max_attempts = match lookup("ESCUREL_RUNNER_MAX_ATTEMPTS") {
            Some(raw) if !raw.is_empty() => match raw.parse::<u32>() {
                Ok(n) if n >= 1 => n,
                _ => return Err(ConfigError::InvalidMaxAttempts { value: raw }),
            },
            _ => DEFAULT_MAX_ATTEMPTS,
        };
        let retry_backoff = match lookup("ESCUREL_RUNNER_RETRY_BACKOFF") {
            Some(raw) if !raw.is_empty() => {
                parse_duration(&raw).ok_or(ConfigError::InvalidRetryBackoff { value: raw })?
            }
            _ => DEFAULT_RETRY_BACKOFF,
        };

        let unavailable_grace = match lookup("ESCUREL_RUNNER_UNAVAILABLE_GRACE") {
            Some(raw) if !raw.is_empty() => {
                parse_duration(&raw).ok_or(ConfigError::InvalidUnavailableGrace { value: raw })?
            }
            _ => DEFAULT_UNAVAILABLE_GRACE,
        };

        let max_depth = match lookup("ESCUREL_RUNNER_MAX_DEPTH") {
            Some(raw) if !raw.is_empty() => raw
                .parse::<u32>()
                .map_err(|_| ConfigError::InvalidMaxDepth { value: raw })?,
            _ => DEFAULT_MAX_DEPTH,
        };
        let max_runs_per_root = match lookup("ESCUREL_RUNNER_MAX_RUNS_PER_ROOT") {
            Some(raw) if !raw.is_empty() => match raw.parse::<u64>() {
                Ok(n) if n >= 1 => n,
                _ => return Err(ConfigError::InvalidMaxRunsPerRoot { value: raw }),
            },
            _ => DEFAULT_MAX_RUNS_PER_ROOT,
        };

        let tenant_runs_per_min = parse_positive_u64(
            "ESCUREL_RUNNER_TENANT_RUNS_PER_MIN",
            &lookup,
            DEFAULT_TENANT_RUNS_PER_MIN,
        )?;
        let tenant_max_concurrent = parse_positive_u64(
            "ESCUREL_RUNNER_TENANT_MAX_CONCURRENT",
            &lookup,
            DEFAULT_TENANT_MAX_CONCURRENT,
        )?;
        let emit_run_events = !matches!(
            lookup("ESCUREL_RUNNER_EMIT_EVENTS")
                .map(|v| v.trim().to_ascii_lowercase())
                .as_deref(),
            Some("0" | "false" | "off" | "no")
        );
        let exclusive = matches!(
            lookup("ESCUREL_RUNNER_EXCLUSIVE")
                .map(|v| v.trim().to_ascii_lowercase())
                .as_deref(),
            Some("1" | "true" | "on" | "yes")
        );
        let dispatch = match lookup("ESCUREL_RUNNER_DISPATCH") {
            None => crate::runtime::DispatchPolicy::All,
            Some(raw) => crate::runtime::DispatchPolicy::parse(&raw)
                .ok_or(ConfigError::InvalidDispatch { value: raw })?,
        };
        let agent_narrow = matches!(
            lookup("ESCUREL_RUNNER_AGENT_NARROW")
                .map(|v| v.trim().to_ascii_lowercase())
                .as_deref(),
            Some("1" | "true" | "on" | "yes")
        );

        let max_harness_procs = match lookup("ESCUREL_RUNNER_MAX_HARNESS_PROCS") {
            Some(raw) if !raw.is_empty() => match raw.parse::<usize>() {
                Ok(n) if n >= 1 => n,
                _ => return Err(ConfigError::InvalidMaxHarnessProcs { value: raw }),
            },
            _ => DEFAULT_MAX_HARNESS_PROCS,
        };
        let drain_timeout = match lookup("ESCUREL_RUNNER_DRAIN_TIMEOUT") {
            Some(raw) if !raw.is_empty() => {
                parse_duration(&raw).ok_or(ConfigError::InvalidDrainTimeout { value: raw })?
            }
            _ => DEFAULT_DRAIN_TIMEOUT,
        };

        let model_allow: Vec<String> = lookup("ESCUREL_RUNNER_MODEL_ALLOW")
            .unwrap_or_default()
            .split(',')
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        let chat_model = lookup("ESCUREL_RUNNER_CHAT_MODEL")
            .map(|m| m.trim().to_owned())
            .filter(|m| !m.is_empty());
        let labels = match lookup("ESCUREL_RUNNER_LABELS") {
            Some(raw) => escurel_types::runtime::parse_label_list(&raw).map_err(|reason| {
                ConfigError::InvalidRuntimeSetting {
                    key: "ESCUREL_RUNNER_LABELS",
                    value: raw.clone(),
                    reason,
                }
            })?,
            None => Vec::new(),
        };
        let runtime_duration = |key: &'static str, default: Duration| match lookup(key) {
            Some(raw) if !raw.is_empty() => match parse_duration(&raw) {
                Some(d) if !d.is_zero() => Ok(d),
                _ => Err(ConfigError::InvalidRuntimeSetting {
                    key,
                    value: raw,
                    reason: "expected a positive duration, e.g. 10m, 90s".to_owned(),
                }),
            },
            _ => Ok(default),
        };
        let probe_interval =
            runtime_duration("ESCUREL_RUNNER_PROBE_INTERVAL", DEFAULT_PROBE_INTERVAL)?;
        let claim_lease = claim_lease(&lookup, poll_interval)?;
        let admit_concurrency = match lookup("ESCUREL_RUNNER_ADMIT_CONCURRENCY") {
            Some(raw) if !raw.trim().is_empty() => match raw.trim().parse::<usize>() {
                Ok(n) if (1..=MAX_ADMIT_CONCURRENCY).contains(&n) => n,
                _ => {
                    return Err(ConfigError::InvalidRuntimeSetting {
                        key: "ESCUREL_RUNNER_ADMIT_CONCURRENCY",
                        value: raw,
                        reason: "expected a whole number 1..=64".to_owned(),
                    });
                }
            },
            _ => DEFAULT_ADMIT_CONCURRENCY,
        };
        let harness_allow: Vec<String> = match lookup("ESCUREL_RUNNER_HARNESS_ALLOW") {
            Some(raw) if !raw.trim().is_empty() => raw
                .split(',')
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
                .collect(),
            _ => vec![harness.clone()],
        };
        Ok(Self {
            listen,
            gateway_url,
            env,
            version: env!("CARGO_PKG_VERSION").to_owned(),
            webhook_secret,
            outbound_url,
            outbound_bearer,
            tenant,
            token,
            token_file,
            queue_cap,
            seen_cap,
            poll_interval,
            status_interval,
            tail_max_age,
            harness_allow,
            model_allow,
            chat_model,
            agent_narrow,
            runner_id,
            runner_name,
            thinking,
            labels,
            exclusive,
            dispatch,
            probe_interval,
            claim_lease,
            admit_concurrency,
            cancel_grace,
            lint_interval,
            schedule_tick,
            schedule_grace,
            ledger_path,
            harness,
            claude_bin,
            claude_model,
            auth_issuer,
            auth_audience,
            auth_kid,
            reserved_role_values,
            auth_subject,
            auth_ttl_secs,
            harness_max_turns,
            gemini_api_key,
            gemini_model,
            gemini_base_url,
            gemini_vertex_project,
            gemini_vertex_location,
            gemini_metadata_url,
            gemini_max_total_tokens,
            alibaba,
            hetzner,
            openai_compatible,
            chat_completions_request_timeout,
            chat_completions_max_retries,
            chat_completions_retry_backoff,
            agent_a2a_url,
            agent_a2a_audience,
            agy_bin,
            muse_bin,
            muse_model,
            muse_config_home,
            agy_model,
            agy_home,
            codex_bin,
            codex_model,
            max_attempts,
            run_timeout,
            chat_concurrency,
            chat_timeout,
            chat_max_attempts,
            chat_history_turns,
            retry_backoff,
            unavailable_grace,
            max_depth,
            max_runs_per_root,
            tenant_runs_per_min,
            tenant_max_concurrent,
            max_harness_procs,
            emit_run_events,
            drain_timeout,
        })
    }
}

/// `ESCUREL_RUNNER_CLAIM_LEASE`, bounded (crew C-F1, C-F2). The gateway
/// refuses a lease above [`MAX_CLAIM_LEASE`], and a refused claim must never
/// be mistaken for "no other runner": an out-of-range value is a named
/// config error, and the derived default (four poll intervals, at least 60s)
/// is capped. A lease shorter than two poll intervals is refused too: the
/// poller would see its own running events with their lease lapsed.
fn claim_lease<F>(lookup: &F, poll_interval: Duration) -> Result<Duration, ConfigError>
where
    F: Fn(&str) -> Option<String>,
{
    const KEY: &str = "ESCUREL_RUNNER_CLAIM_LEASE";
    let explicit = lookup(KEY).filter(|raw| !raw.trim().is_empty());
    let lease = match &explicit {
        Some(raw) => match parse_duration(raw) {
            Some(d) if !d.is_zero() && d <= MAX_CLAIM_LEASE => d,
            _ => {
                return Err(ConfigError::InvalidRuntimeSetting {
                    key: KEY,
                    value: raw.clone(),
                    reason: "expected a duration from 1s to 60m (the gateway's lease bound), \
                             e.g. 2m"
                        .to_owned(),
                });
            }
        },
        None => DEFAULT_CLAIM_LEASE
            .max(poll_interval.saturating_mul(4))
            .min(MAX_CLAIM_LEASE),
    };
    if lease < poll_interval.saturating_mul(2) {
        return Err(match explicit {
            Some(raw) => ConfigError::InvalidRuntimeSetting {
                key: KEY,
                value: raw,
                reason: format!(
                    "a claim lease must cover at least two poll intervals \
                     (ESCUREL_RUNNER_POLL_INTERVAL is {}s)",
                    poll_interval.as_secs_f64()
                ),
            },
            None => ConfigError::InvalidRuntimeSetting {
                key: "ESCUREL_RUNNER_POLL_INTERVAL",
                value: format!("{}s", poll_interval.as_secs_f64()),
                reason: "a poll interval above 30m leaves no valid claim lease (at most 1h, \
                         at least two poll intervals)"
                    .to_owned(),
            },
        });
    }
    Ok(lease)
}

/// Parse a positive-`u64` quota env var (must be ≥ 1), falling back to
/// `default` when unset/empty.
fn parse_positive_u64<F>(key: &str, lookup: &F, default: u64) -> Result<u64, ConfigError>
where
    F: Fn(&str) -> Option<String>,
{
    match lookup(key) {
        Some(raw) if !raw.is_empty() => match raw.parse::<u64>() {
            Ok(n) if n >= 1 => Ok(n),
            _ => Err(ConfigError::InvalidQuotaU64 {
                key: key.to_owned(),
                value: raw,
            }),
        },
        _ => Ok(default),
    }
}

/// Parse a `usize` env var, falling back to `default` when unset/empty.
fn parse_usize<F>(key: &str, lookup: &F, default: usize) -> Result<usize, ConfigError>
where
    F: Fn(&str) -> Option<String>,
{
    match lookup(key) {
        Some(raw) if !raw.is_empty() => {
            raw.parse::<usize>().map_err(|_| ConfigError::InvalidUsize {
                key: key.to_owned(),
                value: raw,
            })
        }
        _ => Ok(default),
    }
}

/// Parse a humantime-lite duration: a non-negative integer with a unit
/// suffix `ms`, `s`, or `m` (e.g. `30s`, `1500ms`, `2m`). A bare integer is
/// treated as seconds. Returns `None` for anything unparseable.
fn parse_duration(raw: &str) -> Option<Duration> {
    let s = raw.trim();
    if let Some(num) = s.strip_suffix("ms") {
        return num.trim().parse::<u64>().ok().map(Duration::from_millis);
    }
    if let Some(num) = s.strip_suffix('s') {
        return num.trim().parse::<u64>().ok().map(Duration::from_secs);
    }
    if let Some(num) = s.strip_suffix('m') {
        return num
            .trim()
            .parse::<u64>()
            .ok()
            .map(|m| Duration::from_secs(m * 60));
    }
    s.parse::<u64>().ok().map(Duration::from_secs)
}

#[cfg(test)]
mod tests {
    /// Crew Q-F10: the deployment's own role values never ride a person's run
    /// token, even when they arrive as a bridge turn's `captured_groups`.
    #[test]
    fn a_configured_role_value_is_never_minted_into_a_persons_run_token() {
        use base64::Engine as _;
        use rsa::pkcs8::EncodePrivateKey;
        let key = rsa::RsaPrivateKey::new(&mut rand::thread_rng(), 2048)
            .unwrap()
            .to_pkcs8_pem(rsa::pkcs8::LineEnding::LF)
            .unwrap()
            .to_string();
        let cfg = RunnerConfig::from_env_with(|k| match k {
            "ESCUREL_RUNNER_AUTH_ISSUER" => Some("https://issuer".into()),
            "ESCUREL_AUTH_ADMIN_ROLE_VALUE" => Some("kb-admins".into()),
            "ESCUREL_AUTH_BRIDGE_ROLE_VALUE" => Some("chat-bridges".into()),
            _ => None,
        })
        .unwrap();
        let tokens = cfg.token_source(Some(&key)).unwrap().unwrap();
        let token = tokens
            .mint_scoped(
                "user:alice",
                &["sales".into(), "kb-admins".into(), "chat-bridges".into()],
                None,
            )
            .unwrap()
            .unwrap();
        let payload = token.split('.').nth(1).unwrap();
        let claims: serde_json::Value = serde_json::from_slice(
            &base64::engine::general_purpose::URL_SAFE_NO_PAD
                .decode(payload)
                .unwrap(),
        )
        .unwrap();
        assert_eq!(claims["roles"], serde_json::json!(["sales"]));
    }

    use super::*;

    #[test]
    fn model_allow_is_empty_by_default_and_parses_a_comma_list() {
        let unset = RunnerConfig::from_env_with(|_| None).expect("defaults");
        assert!(
            unset.model_allow.is_empty(),
            "no model is allowed by default"
        );
        assert!(!unset.allows_model("opus"));
        let set = RunnerConfig::from_env_with(|k| {
            (k == "ESCUREL_RUNNER_MODEL_ALLOW").then(|| " a , ,b ".to_owned())
        })
        .expect("parses");
        assert_eq!(set.model_allow, vec!["a".to_owned(), "b".to_owned()]);
        assert!(set.allows_model("a"));
        assert!(!set.allows_model("opus"));
        let wildcard = RunnerConfig::from_env_with(|k| {
            (k == "ESCUREL_RUNNER_MODEL_ALLOW").then(|| "*".to_owned())
        })
        .expect("wildcard parses");
        assert_eq!(wildcard.model_allow, vec!["*".to_owned()]);
        assert!(wildcard.allows_model("opus"));
        assert!(wildcard.allows_model("anything"));
    }

    #[test]
    fn runner_name_thinking_and_reserved_labels_parse_and_validate() {
        use escurel_types::runtime::ThinkingLevel;
        let default = RunnerConfig::from_env_with(|_| None).expect("defaults");
        assert_eq!(default.runner_name, None);
        assert_eq!(default.thinking, None);

        let set = RunnerConfig::from_env_with(|k| match k {
            "ESCUREL_RUNNER_NAME" => Some(" MacBook Air ".to_owned()),
            "ESCUREL_RUNNER_THINKING" => Some(" High ".to_owned()),
            _ => None,
        })
        .expect("parses");
        assert_eq!(set.runner_name.as_deref(), Some("MacBook Air"));
        assert_eq!(set.thinking, Some(ThinkingLevel::High));

        let err = RunnerConfig::from_env_with(|k| {
            (k == "ESCUREL_RUNNER_THINKING").then(|| "off".to_owned())
        })
        .expect_err("invalid thinking must fail");
        assert!(
            matches!(
                err,
                ConfigError::InvalidRuntimeSetting {
                    key: "ESCUREL_RUNNER_THINKING",
                    ..
                }
            ),
            "{err:?}"
        );

        for reserved in ["runner:other", "ledger:abc"] {
            let err = RunnerConfig::from_env_with(|k| {
                (k == "ESCUREL_RUNNER_LABELS").then(|| reserved.to_owned())
            })
            .expect_err("reserved prefix must fail");
            assert!(
                matches!(
                    err,
                    ConfigError::InvalidRuntimeSetting {
                        key: "ESCUREL_RUNNER_LABELS",
                        ..
                    }
                ),
                "{err:?}"
            );
        }
    }

    #[test]
    fn chat_model_is_unset_by_default_and_blank_means_unset() {
        let unset = RunnerConfig::from_env_with(|_| None).expect("defaults");
        assert_eq!(unset.chat_model, None);
        let blank = RunnerConfig::from_env_with(|k| {
            (k == "ESCUREL_RUNNER_CHAT_MODEL").then(|| "  ".to_owned())
        })
        .expect("parses");
        assert_eq!(blank.chat_model, None);
        let set = RunnerConfig::from_env_with(|k| {
            (k == "ESCUREL_RUNNER_CHAT_MODEL").then(|| " gemini-3.5-flash-lite ".to_owned())
        })
        .expect("parses");
        assert_eq!(set.chat_model.as_deref(), Some("gemini-3.5-flash-lite"));
    }

    #[test]
    fn openai_presets_are_configured_independently_and_validated() {
        let unset = RunnerConfig::from_env_with(|_| None).expect("defaults");
        assert_eq!(unset.alibaba, OpenAiProviderConfig::default());
        let env = |k: &str| {
            match k {
                "ESCUREL_RUNNER_ALIBABA_BASE_URL" => Some(" https://ws.example/v1 "),
                "ESCUREL_RUNNER_ALIBABA_API_KEY_FILE" => Some("/run/secrets/alibaba"),
                "ESCUREL_RUNNER_ALIBABA_LONG_MODEL" => Some("qwen3.8-max"),
                "ESCUREL_RUNNER_ALIBABA_STREAM" => Some("false"),
                "ESCUREL_RUNNER_HETZNER_TOOLS" => Some("Native"),
                "ESCUREL_RUNNER_CHAT_COMPLETIONS_RETRY_BACKOFF" => Some("250ms"),
                "ESCUREL_RUNNER_CHAT_COMPLETIONS_MAX_RETRIES" => Some("0"),
                _ => None,
            }
            .map(str::to_owned)
        };
        let c = RunnerConfig::from_env_with(env).expect("parses");
        assert_eq!(c.alibaba.base_url.as_deref(), Some("https://ws.example/v1"));
        assert_eq!(
            c.alibaba.api_key_file.as_deref(),
            Some("/run/secrets/alibaba")
        );
        assert_eq!(c.alibaba.long_model.as_deref(), Some("qwen3.8-max"));
        assert_eq!(c.alibaba.stream, Some(false));
        assert_eq!(c.hetzner.tools, Some(ToolSupport::Native));
        assert_eq!(c.hetzner.base_url, None, "presets do not share settings");
        assert_eq!(
            c.chat_completions_retry_backoff,
            Some(Duration::from_millis(250))
        );
        assert_eq!(c.chat_completions_max_retries, Some(0));

        for (key, bad) in [
            ("ESCUREL_RUNNER_OPENAI_STREAM", "maybe"),
            ("ESCUREL_RUNNER_HETZNER_TOOLS", "assume"),
            ("ESCUREL_RUNNER_ALIBABA_MAX_TOTAL_TOKENS", "0"),
            ("ESCUREL_RUNNER_CHAT_COMPLETIONS_REQUEST_TIMEOUT", "soon"),
        ] {
            let err =
                RunnerConfig::from_env_with(|k| (k == key).then(|| bad.to_owned())).expect_err(key);
            assert!(err.to_string().contains(key), "{err}");
        }
    }

    #[test]
    fn defaults_apply_when_env_is_empty() {
        let cfg = RunnerConfig::from_env_with(|_| None).expect("defaults must parse");
        assert_eq!(cfg.listen, DEFAULT_LISTEN.parse::<SocketAddr>().unwrap());
        assert_eq!(cfg.gateway_url, DEFAULT_GATEWAY_URL);
        assert_eq!(cfg.env, DEFAULT_ENV);
        assert_eq!(cfg.version, env!("CARGO_PKG_VERSION"));
        assert_eq!(cfg.webhook_secret, None);
        assert_eq!(cfg.tenant, None);
        assert_eq!(cfg.token, None);
        assert_eq!(cfg.queue_cap, DEFAULT_QUEUE_CAP);
        assert_eq!(cfg.seen_cap, DEFAULT_SEEN_CAP);
        assert_eq!(cfg.poll_interval, DEFAULT_POLL_INTERVAL);
        assert_eq!(cfg.ledger_path, DEFAULT_LEDGER_PATH);
        assert_eq!(cfg.harness, DEFAULT_HARNESS);
        assert_eq!(cfg.claude_bin, DEFAULT_CLAUDE_BIN);
        assert_eq!(cfg.claude_model, None);
        assert_eq!(cfg.codex_bin, DEFAULT_CODEX_BIN);
        assert_eq!(cfg.codex_model, None);
        assert_eq!(cfg.max_attempts, DEFAULT_MAX_ATTEMPTS);
        assert_eq!(cfg.retry_backoff, DEFAULT_RETRY_BACKOFF);
        assert_eq!(cfg.max_depth, DEFAULT_MAX_DEPTH);
        assert_eq!(cfg.max_runs_per_root, DEFAULT_MAX_RUNS_PER_ROOT);
        assert_eq!(cfg.tenant_runs_per_min, DEFAULT_TENANT_RUNS_PER_MIN);
        assert_eq!(cfg.tenant_max_concurrent, DEFAULT_TENANT_MAX_CONCURRENT);
        assert_eq!(cfg.max_harness_procs, DEFAULT_MAX_HARNESS_PROCS);
        assert_eq!(cfg.drain_timeout, DEFAULT_DRAIN_TIMEOUT);
        assert_eq!(cfg.status_interval, DEFAULT_STATUS_INTERVAL);
        assert_eq!(
            DEFAULT_STATUS_INTERVAL,
            Duration::from_secs(300),
            "five minutes: every heartbeat is an event row (and, on a lake, a snapshot), so 30 s was 2,880 rows a day per runner"
        );
    }

    #[test]
    fn outbound_url_and_bearer_are_trimmed() {
        // A secret produced by `openssl rand -base64 32 | gcloud secrets create`
        // carries a trailing newline. Left in the `Bearer` header value (or the
        // URL), reqwest's request builder fails ("builder error") and no delivery
        // is ever sent. The config must strip surrounding whitespace.
        let cfg = RunnerConfig::from_env_with(|key| match key {
            "ESCUREL_RUNNER_OUTBOUND_URL" => {
                Some("https://agent.example/async/outbound\n".to_owned())
            }
            "ESCUREL_RUNNER_OUTBOUND_BEARER" => Some("c2VjcmV0LXRva2Vu\n".to_owned()),
            _ => None,
        })
        .expect("config must parse");
        assert_eq!(
            cfg.outbound_url.as_deref(),
            Some("https://agent.example/async/outbound")
        );
        assert_eq!(cfg.outbound_bearer.as_deref(), Some("c2VjcmV0LXRva2Vu"));

        // Whitespace-only collapses to None (same as empty), not a blank header.
        let blank = RunnerConfig::from_env_with(|key| {
            (key == "ESCUREL_RUNNER_OUTBOUND_BEARER").then(|| "   \n".to_owned())
        })
        .expect("config must parse");
        assert_eq!(blank.outbound_bearer, None);
    }

    #[test]
    fn quota_config_loads_and_validates() {
        let set = RunnerConfig::from_env_with(|key| match key {
            "ESCUREL_RUNNER_TENANT_RUNS_PER_MIN" => Some("5".to_owned()),
            "ESCUREL_RUNNER_TENANT_MAX_CONCURRENT" => Some("3".to_owned()),
            "ESCUREL_RUNNER_MAX_HARNESS_PROCS" => Some("4".to_owned()),
            "ESCUREL_RUNNER_DRAIN_TIMEOUT" => Some("10s".to_owned()),
            _ => None,
        })
        .expect("quota config must parse");
        assert_eq!(set.tenant_runs_per_min, 5);
        assert_eq!(set.tenant_max_concurrent, 3);
        assert_eq!(set.max_harness_procs, 4);
        assert_eq!(set.drain_timeout, Duration::from_secs(10));

        let zero = RunnerConfig::from_env_with(|key| {
            (key == "ESCUREL_RUNNER_TENANT_RUNS_PER_MIN").then(|| "0".to_owned())
        })
        .expect_err("runs_per_min=0 must fail");
        assert!(matches!(zero, ConfigError::InvalidQuotaU64 { .. }));

        let bad_procs = RunnerConfig::from_env_with(|key| {
            (key == "ESCUREL_RUNNER_MAX_HARNESS_PROCS").then(|| "lots".to_owned())
        })
        .expect_err("a bad harness-proc cap must fail");
        assert!(matches!(
            bad_procs,
            ConfigError::InvalidMaxHarnessProcs { .. }
        ));
    }

    #[test]
    fn loop_control_config_loads_and_validates() {
        let set = RunnerConfig::from_env_with(|key| match key {
            "ESCUREL_RUNNER_MAX_DEPTH" => Some("3".to_owned()),
            "ESCUREL_RUNNER_MAX_RUNS_PER_ROOT" => Some("16".to_owned()),
            _ => None,
        })
        .expect("loop-control config must parse");
        assert_eq!(set.max_depth, 3);
        assert_eq!(set.max_runs_per_root, 16);

        let bad_depth = RunnerConfig::from_env_with(|key| {
            (key == "ESCUREL_RUNNER_MAX_DEPTH").then(|| "deep".to_owned())
        })
        .expect_err("a bad max depth must fail");
        assert!(matches!(bad_depth, ConfigError::InvalidMaxDepth { .. }));

        let zero_budget = RunnerConfig::from_env_with(|key| {
            (key == "ESCUREL_RUNNER_MAX_RUNS_PER_ROOT").then(|| "0".to_owned())
        })
        .expect_err("a zero per-root budget must fail");
        assert!(matches!(
            zero_budget,
            ConfigError::InvalidMaxRunsPerRoot { .. }
        ));
    }

    #[test]
    fn retry_config_loads_and_validates() {
        let set = RunnerConfig::from_env_with(|key| match key {
            "ESCUREL_RUNNER_MAX_ATTEMPTS" => Some("5".to_owned()),
            "ESCUREL_RUNNER_RETRY_BACKOFF" => Some("250ms".to_owned()),
            _ => None,
        })
        .expect("retry config must parse");
        assert_eq!(set.max_attempts, 5);
        assert_eq!(set.retry_backoff, Duration::from_millis(250));

        let zero = RunnerConfig::from_env_with(|key| {
            (key == "ESCUREL_RUNNER_MAX_ATTEMPTS").then(|| "0".to_owned())
        })
        .expect_err("max_attempts=0 must fail (at least one attempt is made)");
        assert!(matches!(zero, ConfigError::InvalidMaxAttempts { .. }));

        let bad_backoff = RunnerConfig::from_env_with(|key| {
            (key == "ESCUREL_RUNNER_RETRY_BACKOFF").then(|| "soon".to_owned())
        })
        .expect_err("a bad backoff must fail");
        assert!(matches!(
            bad_backoff,
            ConfigError::InvalidRetryBackoff { .. }
        ));
    }

    #[test]
    fn gemini_token_budget_loads_and_rejects_zero() {
        let configured = RunnerConfig::from_env_with(|key| {
            (key == "ESCUREL_RUNNER_GEMINI_MAX_TOTAL_TOKENS").then(|| "120000".to_owned())
        })
        .expect("positive token budget");
        assert_eq!(configured.gemini_max_total_tokens, Some(120_000));
        let invalid = RunnerConfig::from_env_with(|key| {
            (key == "ESCUREL_RUNNER_GEMINI_MAX_TOTAL_TOKENS").then(|| "0".to_owned())
        })
        .expect_err("zero token budget must fail startup");
        assert!(matches!(invalid, ConfigError::InvalidQuotaU64 { .. }));
    }

    #[test]
    fn codex_bin_and_model_load_when_set_and_ignore_empty() {
        let set = RunnerConfig::from_env_with(|key| match key {
            "ESCUREL_RUNNER_CODEX_BIN" => Some("/usr/local/bin/codex".to_owned()),
            "ESCUREL_RUNNER_CODEX_MODEL" => Some("o3".to_owned()),
            _ => None,
        })
        .expect("codex config must parse");
        assert_eq!(set.codex_bin, "/usr/local/bin/codex");
        assert_eq!(set.codex_model, Some("o3".to_owned()));

        let empty = RunnerConfig::from_env_with(|key| match key {
            "ESCUREL_RUNNER_CODEX_BIN" => Some(String::new()),
            "ESCUREL_RUNNER_CODEX_MODEL" => Some(String::new()),
            _ => None,
        })
        .expect("empty codex config must parse");
        assert_eq!(
            empty.codex_bin, DEFAULT_CODEX_BIN,
            "empty codex bin falls back to the default"
        );
        assert_eq!(empty.codex_model, None, "empty model is treated as unset");
    }

    #[test]
    fn claude_bin_and_model_load_when_set_and_ignore_empty() {
        let set = RunnerConfig::from_env_with(|key| match key {
            "ESCUREL_RUNNER_CLAUDE_BIN" => Some("/usr/local/bin/claude".to_owned()),
            "ESCUREL_RUNNER_CLAUDE_MODEL" => Some("opus".to_owned()),
            _ => None,
        })
        .expect("claude config must parse");
        assert_eq!(set.claude_bin, "/usr/local/bin/claude");
        assert_eq!(set.claude_model, Some("opus".to_owned()));

        let empty = RunnerConfig::from_env_with(|key| match key {
            "ESCUREL_RUNNER_CLAUDE_BIN" => Some(String::new()),
            "ESCUREL_RUNNER_CLAUDE_MODEL" => Some(String::new()),
            _ => None,
        })
        .expect("empty claude config must parse");
        assert_eq!(
            empty.claude_bin, DEFAULT_CLAUDE_BIN,
            "empty claude bin falls back to the default"
        );
        assert_eq!(empty.claude_model, None, "empty model is treated as unset");
    }

    #[test]
    fn harness_loads_when_set_and_ignores_empty() {
        let set = RunnerConfig::from_env_with(|key| {
            (key == "ESCUREL_RUNNER_HARNESS").then(|| "codex".to_owned())
        })
        .expect("a harness selector must parse");
        assert_eq!(set.harness, "codex");

        let empty =
            RunnerConfig::from_env_with(|key| (key == "ESCUREL_RUNNER_HARNESS").then(String::new))
                .expect("an empty harness selector must parse");
        assert_eq!(
            empty.harness, DEFAULT_HARNESS,
            "empty harness falls back to the default"
        );
    }

    #[test]
    fn ledger_path_loads_when_set_and_ignores_empty() {
        let set = RunnerConfig::from_env_with(|key| {
            (key == "ESCUREL_RUNNER_LEDGER_PATH").then(|| "/data/runner.sqlite".to_owned())
        })
        .expect("a ledger path must parse");
        assert_eq!(set.ledger_path, "/data/runner.sqlite");

        let empty = RunnerConfig::from_env_with(|key| {
            (key == "ESCUREL_RUNNER_LEDGER_PATH").then(String::new)
        })
        .expect("an empty ledger path must parse");
        assert_eq!(
            empty.ledger_path, DEFAULT_LEDGER_PATH,
            "empty ledger path falls back to the default"
        );
    }

    fn lease_with(pairs: &[(&str, &str)]) -> Result<Duration, ConfigError> {
        RunnerConfig::from_env_with(|key| {
            pairs
                .iter()
                .find(|(k, _)| *k == key)
                .map(|(_, v)| (*v).to_owned())
        })
        .map(|c| c.claim_lease)
    }

    #[test]
    fn admit_concurrency_defaults_to_eight_and_is_bounded() {
        let with = |v: Option<&str>| {
            RunnerConfig::from_env_with(|key| {
                (key == "ESCUREL_RUNNER_ADMIT_CONCURRENCY")
                    .then(|| v.map(str::to_owned))
                    .flatten()
            })
            .map(|c| c.admit_concurrency)
        };
        assert_eq!(with(None).unwrap(), DEFAULT_ADMIT_CONCURRENCY);
        assert_eq!(with(Some("1")).unwrap(), 1);
        assert_eq!(with(Some("64")).unwrap(), 64);
        for bad in ["0", "65", "many", "-1"] {
            assert!(
                matches!(
                    with(Some(bad)),
                    Err(ConfigError::InvalidRuntimeSetting {
                        key: "ESCUREL_RUNNER_ADMIT_CONCURRENCY",
                        ..
                    })
                ),
                "{bad}"
            );
        }
    }

    /// The gateway grants 1s..=1h; a runner configured past that would have
    /// every claim refused, and a refused claim is never "no other runner"
    /// (crew C-F1). A lease shorter than two polls lapses under its own
    /// poller (crew C-F2).
    #[test]
    fn the_claim_lease_is_bounded_by_the_gateway_and_the_poll() {
        assert_eq!(lease_with(&[]).unwrap(), Duration::from_secs(120));
        assert_eq!(
            lease_with(&[("ESCUREL_RUNNER_POLL_INTERVAL", "20m")]).unwrap(),
            MAX_CLAIM_LEASE,
            "the derived default is capped"
        );
        assert_eq!(
            lease_with(&[("ESCUREL_RUNNER_CLAIM_LEASE", "60m")]).unwrap(),
            MAX_CLAIM_LEASE
        );
        for (pairs, key) in [
            (
                vec![("ESCUREL_RUNNER_CLAIM_LEASE", "7200")],
                "ESCUREL_RUNNER_CLAIM_LEASE",
            ),
            (
                vec![("ESCUREL_RUNNER_CLAIM_LEASE", "0s")],
                "ESCUREL_RUNNER_CLAIM_LEASE",
            ),
            (
                vec![
                    ("ESCUREL_RUNNER_CLAIM_LEASE", "30s"),
                    ("ESCUREL_RUNNER_POLL_INTERVAL", "60s"),
                ],
                "ESCUREL_RUNNER_CLAIM_LEASE",
            ),
            (
                vec![("ESCUREL_RUNNER_POLL_INTERVAL", "40m")],
                "ESCUREL_RUNNER_POLL_INTERVAL",
            ),
        ] {
            match lease_with(&pairs) {
                Err(ConfigError::InvalidRuntimeSetting { key: k, .. }) => {
                    assert_eq!(k, key, "{pairs:?}");
                }
                other => panic!("{pairs:?} must be refused, got {other:?}"),
            }
        }
    }

    #[test]
    fn poller_config_loads_when_set() {
        let cfg = RunnerConfig::from_env_with(|key| match key {
            "ESCUREL_RUNNER_TENANT" => Some("carl".to_owned()),
            "ESCUREL_RUNNER_TOKEN" => Some("tok".to_owned()),
            "ESCUREL_RUNNER_QUEUE_CAP" => Some("8".to_owned()),
            "ESCUREL_RUNNER_SEEN_CAP" => Some("16".to_owned()),
            "ESCUREL_RUNNER_POLL_INTERVAL" => Some("250ms".to_owned()),
            _ => None,
        })
        .expect("poller config must parse");
        assert_eq!(cfg.tenant, Some("carl".to_owned()));
        assert_eq!(cfg.token, Some("tok".to_owned()));
        assert_eq!(cfg.queue_cap, 8);
        assert_eq!(cfg.seen_cap, 16);
        assert_eq!(cfg.poll_interval, Duration::from_millis(250));
    }

    #[test]
    fn lint_interval_is_disabled_by_default_and_parses_when_set() {
        // Default: unset ⇒ disabled ⇒ markdown-only tenants never lint.
        let off = RunnerConfig::from_env_with(|_| None).expect("defaults");
        assert_eq!(off.lint_interval, None);
        // Set ⇒ parsed with the same duration grammar as the poller.
        let on = RunnerConfig::from_env_with(|key| {
            (key == "ESCUREL_RUNNER_LINT_INTERVAL").then(|| "30m".to_owned())
        })
        .expect("lint interval must parse");
        assert_eq!(on.lint_interval, Some(Duration::from_secs(1800)));
    }

    #[test]
    fn schedule_tick_defaults_to_30s_parses_and_refuses_zero() {
        let off = RunnerConfig::from_env_with(|_| None).expect("defaults");
        assert_eq!(off.schedule_tick, DEFAULT_SCHEDULE_TICK);
        let fast = RunnerConfig::from_env_with(|key| {
            (key == "ESCUREL_RUNNER_SCHEDULE_TICK").then(|| "250ms".to_owned())
        })
        .expect("schedule tick must parse");
        assert_eq!(fast.schedule_tick, Duration::from_millis(250));
        let zero = RunnerConfig::from_env_with(|key| {
            (key == "ESCUREL_RUNNER_SCHEDULE_TICK").then(|| "0".to_owned())
        });
        assert!(matches!(zero, Err(ConfigError::InvalidPollInterval { .. })));
    }

    #[test]
    fn schedule_grace_defaults_to_15m_parses_and_refuses_zero() {
        let def = RunnerConfig::from_env_with(|_| None).expect("defaults");
        assert_eq!(def.schedule_grace, DEFAULT_SCHEDULE_GRACE);
        let set = RunnerConfig::from_env_with(|key| {
            (key == "ESCUREL_RUNNER_SCHEDULE_GRACE").then(|| "2s".to_owned())
        })
        .expect("schedule grace must parse");
        assert_eq!(set.schedule_grace, Duration::from_secs(2));
        let zero = RunnerConfig::from_env_with(|key| {
            (key == "ESCUREL_RUNNER_SCHEDULE_GRACE").then(|| "0s".to_owned())
        });
        assert!(matches!(zero, Err(ConfigError::InvalidPollInterval { .. })));
    }

    #[test]
    fn poll_interval_accepts_units_and_bare_seconds() {
        assert_eq!(parse_duration("30s"), Some(Duration::from_secs(30)));
        assert_eq!(parse_duration("1500ms"), Some(Duration::from_millis(1500)));
        assert_eq!(parse_duration("2m"), Some(Duration::from_secs(120)));
        assert_eq!(parse_duration("5"), Some(Duration::from_secs(5)));
        assert_eq!(parse_duration("nope"), None);
    }

    #[test]
    fn invalid_poll_interval_is_an_error() {
        let err = RunnerConfig::from_env_with(|key| {
            (key == "ESCUREL_RUNNER_POLL_INTERVAL").then(|| "soon".to_owned())
        })
        .expect_err("a bad poll interval must fail");
        assert!(matches!(err, ConfigError::InvalidPollInterval { .. }));
    }

    #[test]
    fn the_dispatch_policy_defaults_to_all_and_refuses_an_unknown_value() {
        use crate::runtime::DispatchPolicy;
        let default = RunnerConfig::from_env_with(|_| None).expect("defaults");
        assert_eq!(default.dispatch, DispatchPolicy::All);
        let agent = RunnerConfig::from_env_with(|key| {
            (key == "ESCUREL_RUNNER_DISPATCH").then(|| "agent".to_owned())
        })
        .expect("agent");
        assert_eq!(agent.dispatch, DispatchPolicy::AgentDeclared);
        let err = RunnerConfig::from_env_with(|key| {
            (key == "ESCUREL_RUNNER_DISPATCH").then(|| "some".to_owned())
        })
        .expect_err("an unknown policy must fail");
        assert!(matches!(err, ConfigError::InvalidDispatch { .. }));
    }

    #[test]
    fn invalid_queue_cap_is_an_error() {
        let err = RunnerConfig::from_env_with(|key| {
            (key == "ESCUREL_RUNNER_QUEUE_CAP").then(|| "lots".to_owned())
        })
        .expect_err("a bad queue cap must fail");
        assert!(matches!(err, ConfigError::InvalidUsize { .. }));
    }

    #[test]
    fn webhook_secret_loads_when_set_and_ignores_empty() {
        let set = RunnerConfig::from_env_with(|key| {
            (key == "ESCUREL_WEBHOOK_SECRET").then(|| "s3cret".to_owned())
        })
        .expect("a webhook secret must parse");
        assert_eq!(set.webhook_secret, Some("s3cret".to_owned()));

        let empty =
            RunnerConfig::from_env_with(|key| (key == "ESCUREL_WEBHOOK_SECRET").then(String::new))
                .expect("an empty webhook secret must parse");
        assert_eq!(
            empty.webhook_secret, None,
            "empty secret is treated as unset"
        );
    }

    #[test]
    fn env_vars_override_defaults() {
        let cfg = RunnerConfig::from_env_with(|key| match key {
            "ESCUREL_RUNNER_LISTEN" => Some("127.0.0.1:9099".to_owned()),
            "ESCUREL_RUNNER_GATEWAY_URL" => Some("https://gw.example:8443".to_owned()),
            "ESCUREL_RUNNER_ENV" => Some("prod".to_owned()),
            _ => None,
        })
        .expect("explicit values must parse");
        assert_eq!(cfg.listen, "127.0.0.1:9099".parse::<SocketAddr>().unwrap());
        assert_eq!(cfg.gateway_url, "https://gw.example:8443");
        assert_eq!(cfg.env, "prod");
    }

    #[test]
    fn invalid_listen_is_an_error() {
        let err = RunnerConfig::from_env_with(|key| {
            (key == "ESCUREL_RUNNER_LISTEN").then(|| "not-an-addr".to_owned())
        })
        .expect_err("a bad listen address must fail");
        assert!(matches!(err, ConfigError::InvalidListen { .. }));
    }

    #[test]
    fn chat_lane_settings_default_and_validate() {
        let cfg = RunnerConfig::from_env_with(|_| None).expect("defaults");
        assert_eq!(cfg.chat_concurrency, 2);
        assert_eq!(cfg.chat_timeout, Duration::from_secs(120));
        assert_eq!(cfg.chat_max_attempts, 1);
        assert_eq!(cfg.chat_history_turns, 20);
        let set = RunnerConfig::from_env_with(|k| match k {
            "ESCUREL_RUNNER_CHAT_CONCURRENCY" => Some("4".into()),
            "ESCUREL_RUNNER_CHAT_TIMEOUT" => Some("30s".into()),
            _ => None,
        })
        .expect("valid");
        assert_eq!(
            (set.chat_concurrency, set.chat_timeout),
            (4, Duration::from_secs(30))
        );
        for (key, bad) in [
            ("ESCUREL_RUNNER_CHAT_CONCURRENCY", "0"),
            ("ESCUREL_RUNNER_CHAT_TIMEOUT", "soon"),
            ("ESCUREL_RUNNER_CHAT_MAX_ATTEMPTS", "0"),
            ("ESCUREL_RUNNER_CHAT_HISTORY_TURNS", "x"),
        ] {
            assert!(
                RunnerConfig::from_env_with(|k| (k == key).then(|| bad.to_owned())).is_err(),
                "{key}={bad} must be refused"
            );
        }
    }
}
