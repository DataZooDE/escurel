//! Harness, model, and thinking selection plus pooled gateway HTTP clients.
//!
//! Owns adapter construction, `ESCUREL_RUNNER_HARNESS_ALLOW` /
//! `ESCUREL_RUNNER_MODEL_ALLOW` / `ESCUREL_RUNNER_THINKING` precedence, CLI
//! capability specs for runtime registration, and the process-wide pooled
//! gateway client cache ([`connect_now`] / [`pooled_client_with_token`]).

use std::sync::Arc;

use escurel_client::{Client, SecretString};
use escurel_runner_core::{RunnerConfig, Trigger};
use escurel_runner_harness::{
    AgyHarness, ClaudeHarness, CodexHarness, DelegateHarness, EchoHarness, GeminiHarness, Harness,
    MuseHarness, OpenAiCompatHarness, OpenAiPreset, RefusingHarness,
};

/// Process-wide pooled client map keyed by `(endpoint/origin, ESCUREL_CONFIG)`.
pub(crate) type PooledClientMap<T> =
    std::sync::Mutex<std::collections::HashMap<(String, Option<String>), T>>;

/// Resolve the absolute path of the `escurel-echo-harness` sibling binary.
/// Deployments ship both binaries side by side, so it lives next to the
/// running `escurel-runner`; fall back to a bare name (`PATH` lookup) if the
/// current-exe directory can't be determined.
fn echo_harness_path() -> String {
    std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("escurel-echo-harness")))
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "escurel-echo-harness".to_owned())
}

/// An OpenAI-compatible preset that cannot run is a refusal to START, not a
/// run that dead-letters later: checked at boot — before the gateway is
/// needed — for the configured harness and for every preset a manual start or
/// a skill may ask for, so a missing key file shows at deploy time rather
/// than on the first request that needs it.
pub(crate) fn refuse_misconfigured_presets(config: &RunnerConfig) {
    for name in std::iter::once(&config.harness).chain(&config.harness_allow) {
        if let Some(preset) = OpenAiPreset::from_name(name)
            && let Err(error) = build_openai(config, preset)
        {
            tracing::error!(
                target: "escurel_runner",
                harness = %name,
                %error,
                "the OpenAI-compatible harness is misconfigured; refusing to start rather than \
                 falling back to the echo harness, which would write stand-in content into a \
                 real corpus"
            );
            // Also to stderr, synchronously: the JSON log writer is buffered,
            // and `exit` does not wait for it — the reason must not be lost.
            eprintln!("escurel-runner: harness {name} is misconfigured: {error}");
            std::process::exit(2);
        }
    }
}

/// Build the configured harness adapter. `echo` is the deterministic real
/// harness (#151); `claude` drives the real Claude Code CLI (#152); `codex`
/// drives the real Codex CLI (#153); `agy` drives the Antigravity CLI for
/// `autonomy: auto` runs; `gemini` drives Gemini over HTTP in process — the
/// one a container can run. An unknown selector REFUSES TO START rather than
/// falling back to `echo`: a typo'd `ESCUREL_RUNNER_HARNESS` that quietly became
/// `echo` would dispatch — writing echo's deterministic stand-in text into the
/// tenant's knowledge base and marking real events processed. Refusing to boot
/// is the recoverable failure (the same posture the `gemini` arm takes for a
/// missing key).
pub(crate) fn build_harness(config: &RunnerConfig) -> Arc<dyn Harness> {
    match build_harness_named(config, &config.harness) {
        Some(h) => h,
        None => {
            tracing::error!(
                target: "escurel_runner",
                selector = %config.harness,
                "unknown ESCUREL_RUNNER_HARNESS; refusing to start rather than falling back to \
                 the echo harness, which would write stand-in content into a real corpus"
            );
            std::process::exit(2);
        }
    }
}

/// The harness a workflow step declared, or the runner's own when it declared
/// none — the `harness:` key parsed at plan and phase level since the workflow
/// spec landed and, until now, propagated by nobody.
///
/// **An unbuildable declared harness FAILS CLOSED — it does not fall back to
/// the default.** A plan naming a harness this runner cannot build
/// (`build_harness_named` → `None`, e.g. `delegate` on a runner without it) must
/// NOT silently run the default: the default is a DIFFERENT harness, and running
/// `echo`/`gemini` for a step that asked for `delegate` would write a fabricated
/// stand-in result into a real corpus and mark the event processed. Instead the
/// step gets a [`RefusingHarness`] whose refusal maps to a PERMANENT reconcile
/// failure, so it dead-letters with a reason naming the harness the deployment
/// lacks — the operator fixes the selector, not the retry budget (the same
/// posture the `gemini` arm takes when its key is missing). A blank declaration,
/// or one equal to the runner's own harness, still resolves to the default.
pub(crate) fn resolve_harness(
    config: &RunnerConfig,
    default: &Arc<dyn Harness>,
    trigger: &Trigger,
    skill_harness: Option<&str>,
) -> Arc<dyn Harness> {
    let declared = trigger
        .workflow
        .as_ref()
        .map(|wf| wf.harness.as_str())
        .filter(|h| !h.is_empty());
    if let Some(name) = declared {
        if name == default.name() {
            return Arc::clone(default);
        }
        return match build_harness_named(config, name) {
            Some(h) => h,
            None => {
                tracing::error!(
                    target: "escurel_runner",
                    event_id = %trigger.event_id,
                    declared = %name,
                    "the workflow declares a harness this runner cannot build; failing the step \
                     closed rather than running the default harness, which would fabricate a result"
                );
                Arc::new(RefusingHarness::new(name))
            }
        };
    }
    // A manual start's ask (workbench backend P2-5), honoured only within
    // the allow-list: a name outside it fails the run closed — running the
    // default in its place would do something the requester did not ask.
    // Priority: a workflow step's declaration, then the manual ask, then
    // the agent/skill page's own `harness:` (P2-7) — the last two within the
    // allow-list.
    let manual = trigger
        .manual
        .as_ref()
        .and_then(|m| m.harness.as_deref())
        .filter(|h| !h.is_empty())
        .or(skill_harness.filter(|h| !h.is_empty()));
    if let Some(name) = manual {
        if !config.harness_allow.iter().any(|a| a == name) {
            tracing::warn!(
                target: "escurel_runner",
                event_id = %trigger.event_id,
                asked = %name,
                allow = ?config.harness_allow,
                "manual start asks for a harness outside ESCUREL_RUNNER_HARNESS_ALLOW; refusing"
            );
            return Arc::new(RefusingHarness::not_allowed(name));
        }
        if name == default.name() {
            return Arc::clone(default);
        }
        return match build_harness_named(config, name) {
            Some(h) => h,
            None => Arc::new(RefusingHarness::new(name)),
        };
    }
    Arc::clone(default)
}

/// The model the runner itself configures for harness `name` — what a skill
/// may name without an allow-list entry; `None` for a harness without one.
fn configured_model(config: &RunnerConfig, name: &str) -> Option<String> {
    match name {
        "claude" => config.claude_model.clone(),
        "codex" => config.codex_model.clone(),
        "agy" => config.agy_model.clone(),
        "muse" => config.muse_model.clone(),
        "gemini" => Some(
            config
                .gemini_model
                .clone()
                .unwrap_or_else(|| escurel_runner_harness::GEMINI_DEFAULT_MODEL.to_owned()),
        ),
        // The only model `build_harness_named` lets the Vertex arm run.
        "gemini-vertex" => Some("gemini-3.5-flash".to_owned()),
        n => OpenAiPreset::from_name(n).and_then(|p| {
            openai_settings(config, p)
                .model
                .clone()
                .or_else(|| p.default_model().map(str::to_owned))
        }),
    }
}

/// An in-process HTTP harness that meters the model against a token budget.
/// A failed or abandoned attempt of one leaves the provider's usage unknown,
/// so it is not retried: a retry could overrun the run's budget.
pub(crate) fn meters_model(name: &str) -> bool {
    matches!(name, "gemini" | "gemini-vertex") || OpenAiPreset::from_name(name).is_some()
}

/// The settings block of an OpenAI-compatible preset.
fn openai_settings(
    config: &RunnerConfig,
    preset: OpenAiPreset,
) -> &escurel_runner_core::OpenAiProviderConfig {
    match preset {
        OpenAiPreset::Alibaba => &config.alibaba,
        OpenAiPreset::Hetzner => &config.hetzner,
        OpenAiPreset::Generic => &config.openai_compatible,
    }
}

/// The model a LONG run — a workflow step, the runner's multi-step kind —
/// uses on harness `name`, when it differs from the ordinary one: the
/// preset's `…_LONG_MODEL`, else its default long model. `None` for every
/// other harness and when the long model is the ordinary one.
fn long_model(config: &RunnerConfig, name: &str) -> Option<String> {
    let preset = OpenAiPreset::from_name(name)?;
    let long = openai_settings(config, preset)
        .long_model
        .clone()
        .or_else(|| preset.default_long_model().map(str::to_owned))?;
    (Some(&long) != configured_model(config, name).as_ref()).then_some(long)
}

/// Which model a run uses, by priority:
/// `manual.model` > `agent.model` > `skill.model` (all within
/// `ESCUREL_RUNNER_MODEL_ALLOW`), else — for a chat run —
/// `ESCUREL_RUNNER_CHAT_MODEL`, else — for a workflow step — the harness's
/// long model, else the harness's configured one. The last two are the
/// operator's own settings, so they need no allow-list entry.
pub(crate) fn select_model(
    config: &RunnerConfig,
    harness: Arc<dyn Harness>,
    skill_model: Option<&str>,
    trigger: &Trigger,
) -> (Arc<dyn Harness>, Option<String>) {
    let requested_model = trigger
        .manual
        .as_ref()
        .and_then(|m| m.model.as_deref())
        .map(str::trim)
        .filter(|m| !m.is_empty())
        .or_else(|| skill_model.map(str::trim).filter(|m| !m.is_empty()));
    if requested_model.is_none() {
        if let Some(model) = trigger.chat.as_ref().and(config.chat_model.as_deref()) {
            return override_model(config, harness, model);
        }
        if trigger.workflow.is_some()
            && let Some(model) = long_model(config, harness.name())
        {
            return override_model(config, harness, &model);
        }
    }
    apply_skill_model(config, harness, requested_model)
}

/// Build an OpenAI-compatible preset from the runner's configuration: the API
/// key is read from its file HERE, so it is never a config field.
fn build_openai(
    config: &RunnerConfig,
    preset: OpenAiPreset,
) -> Result<OpenAiCompatHarness, escurel_runner_harness::HarnessError> {
    let c = openai_settings(config, preset);
    let key_var = match preset {
        OpenAiPreset::Alibaba => "ESCUREL_RUNNER_ALIBABA_API_KEY_FILE",
        OpenAiPreset::Hetzner => "ESCUREL_RUNNER_HETZNER_API_KEY_FILE",
        OpenAiPreset::Generic => "ESCUREL_RUNNER_OPENAI_API_KEY_FILE",
    };
    let Some(path) = c.api_key_file.as_deref() else {
        return Err(escurel_runner_harness::HarnessError::Unsupported {
            harness: preset.name(),
            reason: format!("{key_var} is not set"),
        });
    };
    let api_key = escurel_runner_harness::read_api_key_file(preset.name(), path)?;
    OpenAiCompatHarness::new(
        preset,
        escurel_runner_harness::ProviderSettings {
            base_url: c.base_url.clone(),
            api_key,
            model: c.model.clone(),
            stream: c.stream,
            tools: c.tools,
            reasoning_effort: c.reasoning_effort.clone(),
            max_turns: config.harness_max_turns,
            max_total_tokens: c.max_total_tokens,
            // The runner's own bound is the one that matters; the adapter's
            // must not cut a long-model workflow step short of it.
            timeout: Some(config.run_timeout.max(config.chat_timeout)),
            request_timeout: config.chat_completions_request_timeout,
            max_retries: config.chat_completions_max_retries,
            retry_backoff: config.chat_completions_retry_backoff,
        },
    )
}

/// Apply a skill page's `model:` to the harness [`resolve_harness`] chose,
/// returning the harness to run and the model it runs (for the run's events).
///
/// The same posture as a skill `harness:`: a model outside
/// `ESCUREL_RUNNER_MODEL_ALLOW` **fails the run closed** — running the
/// runner's own model in its place would quietly change what the skill
/// asked for — and so does a model the chosen harness cannot take. A blank
/// declaration, or one equal to the runner's configured model, needs no
/// entry. The override is a config clone with that harness's model field
/// replaced, so the adapter is built exactly as the runner-wide one is.
fn apply_skill_model(
    config: &RunnerConfig,
    harness: Arc<dyn Harness>,
    skill_model: Option<&str>,
) -> (Arc<dyn Harness>, Option<String>) {
    let name = harness.name().to_owned();
    let configured = configured_model(config, &name);
    let Some(model) = skill_model
        .map(str::trim)
        .filter(|m| !m.is_empty() && Some(*m) != configured.as_deref())
        .filter(|_| name != "refusing")
    else {
        return (harness, configured);
    };
    if !config.allows_model(model) {
        tracing::warn!(
            target: "escurel_runner",
            asked = %model,
            allow = ?config.model_allow,
            "the run asks for a model outside ESCUREL_RUNNER_MODEL_ALLOW; refusing"
        );
        return (Arc::new(RefusingHarness::model_not_allowed(model)), None);
    }
    override_model(config, harness, model)
}

/// Clone `config` with harness `name`'s model slot overridden to `model`.
/// Returns `None` for harnesses without a configurable model slot (`echo`,
/// `delegate`, `gemini-vertex`).
fn config_with_model(config: &RunnerConfig, name: &str, model: &str) -> Option<RunnerConfig> {
    let mut overridden = config.clone();
    let slot = match name {
        "claude" => &mut overridden.claude_model,
        "codex" => &mut overridden.codex_model,
        "agy" => &mut overridden.agy_model,
        "muse" => &mut overridden.muse_model,
        "gemini" => &mut overridden.gemini_model,
        "alibaba" => &mut overridden.alibaba.model,
        "hetzner" => &mut overridden.hetzner.model,
        "openai-compatible" => &mut overridden.openai_compatible.model,
        _ => return None,
    };
    *slot = Some(model.to_owned());
    Some(overridden)
}

/// Rebuild `harness` with `model` in its model slot. A harness with no slot
/// (echo, gemini-vertex) cannot honour it and fails the run closed.
fn override_model(
    config: &RunnerConfig,
    harness: Arc<dyn Harness>,
    model: &str,
) -> (Arc<dyn Harness>, Option<String>) {
    let name = harness.name().to_owned();
    let configured = configured_model(config, &name);
    if name == "refusing" || configured.as_deref() == Some(model) {
        return (harness, configured);
    }
    let Some(overridden) = config_with_model(config, &name, model) else {
        return (
            Arc::new(RefusingHarness::model_unsupported(&name, model)),
            None,
        );
    };
    if let Some(preset) = OpenAiPreset::from_name(&name) {
        // Rebuilt (the key file is re-read, so a rotated key is picked up);
        // a failure is reported as what it is, not as an unsupported model.
        return match build_openai(&overridden, preset) {
            Ok(h) => (Arc::new(h), Some(model.to_owned())),
            Err(error) => (
                Arc::new(RefusingHarness::unbuildable(&name, error.to_string())),
                None,
            ),
        };
    }
    match build_harness_named(&overridden, &name) {
        Some(h) => (h, Some(model.to_owned())),
        None => (
            Arc::new(RefusingHarness::model_unsupported(&name, model)),
            None,
        ),
    }
}

/// Resolve the explicit thinking override by strict precedence:
/// `provenance.manual.thinking` > `agent.thinking` > `skill.thinking`.
pub(crate) fn resolve_explicit_thinking(
    trigger: &Trigger,
    agent_thinking: Option<escurel_types::runtime::ThinkingLevel>,
    skill_thinking: Option<escurel_types::runtime::ThinkingLevel>,
) -> Option<escurel_types::runtime::ThinkingLevel> {
    trigger
        .manual
        .as_ref()
        .and_then(|m| m.thinking)
        .or(agent_thinking)
        .or(skill_thinking)
}

/// Apply canonical thinking effort to the chosen `(harness, step_model)`:
/// `explicit_thinking` (`manual > agent > skill`) > `ESCUREL_RUNNER_THINKING`
/// (thinking-capable harnesses/models only, when `apply_runner_default` is true)
/// > CLI default.
///
/// Non-thinking harnesses (`echo`, `muse`, `delegate`) ignore the runner
/// default and fail closed via [`RefusingHarness::thinking_unsupported`] when
/// an explicit override is requested.
pub(crate) fn select_thinking(
    config: &RunnerConfig,
    harness: Arc<dyn Harness>,
    step_model: Option<&str>,
    explicit_thinking: Option<escurel_types::runtime::ThinkingLevel>,
    apply_runner_default: bool,
) -> (
    Arc<dyn Harness>,
    Option<escurel_types::runtime::ThinkingLevel>,
) {
    let name = harness.name().to_owned();
    if name == "refusing" {
        return (harness, None);
    }
    let supported = !escurel_types::runtime::harness_thinking_levels(&name).is_empty();
    if !supported {
        if let Some(level) = explicit_thinking {
            tracing::warn!(
                target: "escurel_runner",
                harness = %name,
                thinking = %level,
                "explicit thinking override requested on harness without thinking support; refusing"
            );
            return (
                Arc::new(RefusingHarness::thinking_unsupported(&name, level)),
                None,
            );
        }
        return (harness, None);
    }
    let resolved = if let Some(level) = explicit_thinking {
        Some(level)
    } else if apply_runner_default {
        if matches!(name.as_str(), "gemini" | "gemini-vertex")
            && step_model.is_some_and(|m| !GeminiHarness::model_supports_thinking(m))
        {
            None
        } else {
            config.thinking
        }
    } else {
        None
    };
    let Some(level) = resolved else {
        return (harness, None);
    };
    let effective_config = match step_model {
        Some(model) if configured_model(config, &name).as_deref() != Some(model) => {
            match config_with_model(config, &name, model) {
                Some(overridden) => std::borrow::Cow::Owned(overridden),
                None => std::borrow::Cow::Borrowed(config),
            }
        }
        _ => std::borrow::Cow::Borrowed(config),
    };
    if let Some(preset) = OpenAiPreset::from_name(&name) {
        return match build_openai(&effective_config, preset) {
            Ok(h) => (Arc::new(h.with_thinking(Some(level))), Some(level)),
            Err(error) => (
                Arc::new(RefusingHarness::unbuildable(&name, error.to_string())),
                None,
            ),
        };
    }
    match build_harness_named_with_thinking(&effective_config, &name, Some(level)) {
        Some(h) => (h, Some(level)),
        None => (
            Arc::new(RefusingHarness::thinking_unsupported(&name, level)),
            None,
        ),
    }
}

/// Build one adapter by name, or `None` when the name is unknown.
pub(crate) fn build_harness_named(config: &RunnerConfig, name: &str) -> Option<Arc<dyn Harness>> {
    build_harness_named_with_thinking(config, name, None)
}

/// Build one adapter by name with an optional canonical thinking override.
fn build_harness_named_with_thinking(
    config: &RunnerConfig,
    name: &str,
    thinking: Option<escurel_types::runtime::ThinkingLevel>,
) -> Option<Arc<dyn Harness>> {
    let built: Arc<dyn Harness> = match name {
        "echo" => Arc::new(EchoHarness::new(echo_harness_path())),
        // The A2A delegate harness (async-ops Phase 4 slice 3c): stateless —
        // the agent endpoint + capability + per-requester delegation token ride
        // on the TaskContext the packager builds. A delegate step with no
        // delegation params (unconfigured deploy / static-bearer runner) fails
        // closed at the harness, never delegating with the runner's identity.
        n if n == escurel_runner_core::DELEGATE_HARNESS => Arc::new(DelegateHarness::new()),
        "claude" => Arc::new(
            ClaudeHarness::new(config.claude_bin.clone())
                .with_model(config.claude_model.clone())
                .with_thinking(thinking),
        ),
        "codex" => Arc::new(
            CodexHarness::new(config.codex_bin.clone())
                .with_model(config.codex_model.clone())
                .with_thinking(thinking),
        ),
        // A CLI harness for a HOST with agy installed and logged in — not for
        // the cluster, which has neither. It runs `autonomy: auto` skills
        // only: see `AgyHarness`, which refuses a narrowed surface rather
        // than pretending to enforce one.
        "agy" => Arc::new(
            AgyHarness::new(config.agy_bin.clone())
                .with_model(config.agy_model.clone())
                .with_thinking(thinking)
                .with_home(config.agy_home.clone()),
        ),
        // Muse Code, on a HOST with `muse` installed and logged in. Like
        // `agy` it runs `autonomy: auto` skills only: `muse exec` has no MCP
        // tool allow-list, so `MuseHarness` refuses a narrowed surface rather
        // than pretending to enforce one. Buildable since Muse 1.1.1 became
        // an MCP client (#451 recorded the 1.0.1 negative).
        "muse" => Arc::new(
            MuseHarness::new(config.muse_bin.clone())
                .with_model(config.muse_model.clone())
                .with_real_config_home(
                    config
                        .muse_config_home
                        .clone()
                        .map(std::path::PathBuf::from)
                        .or_else(|| {
                            std::env::var_os("XDG_CONFIG_HOME")
                                .map(std::path::PathBuf::from)
                                .or_else(|| {
                                    std::env::var_os("HOME")
                                        .map(|h| std::path::PathBuf::from(h).join(".config"))
                                })
                        }),
                ),
        ),
        // The one harness a container can run: HTTP to the model, no CLI, no
        // node runtime, no interactive login.
        "gemini" => match config.gemini_api_key.clone() {
            Some(key) => {
                let mut h = GeminiHarness::new(key)
                    .with_model(config.gemini_model.clone())
                    .with_thinking(thinking)
                    .with_base_url(config.gemini_base_url.clone());
                if let Some(turns) = config.harness_max_turns {
                    h = h.with_max_turns(turns);
                }
                if let Some(tokens) = config.gemini_max_total_tokens {
                    h = h.with_max_total_tokens(tokens);
                }
                Arc::new(h)
            }
            // Deliberately NOT the echo fallback below. A misconfigured
            // `gemini` selector that quietly became `echo` would keep
            // dispatching — writing echo's deterministic stand-in text into
            // the tenant's knowledge base and marking real events processed.
            // Refusing to start is the recoverable failure.
            None => {
                tracing::error!(
                    target: "escurel_runner",
                    "ESCUREL_RUNNER_HARNESS=gemini needs ESCUREL_GEMINI_API_KEY; refusing to \
                     start rather than falling back to the echo harness, which would write \
                     stand-in content into a real corpus"
                );
                std::process::exit(2);
            }
        },
        "gemini-vertex" => {
            let (Some(project), Some(location)) = (
                config.gemini_vertex_project.as_deref(),
                config.gemini_vertex_location.as_deref(),
            ) else {
                tracing::error!(target: "escurel_runner", "gemini-vertex needs GOOGLE_CLOUD_PROJECT and a model location");
                std::process::exit(2);
            };
            let mut h = match GeminiHarness::vertex(project, location) {
                Ok(h) => h,
                Err(error) => {
                    tracing::error!(target: "escurel_runner", %error, "invalid Vertex configuration");
                    std::process::exit(2);
                }
            };
            if config
                .gemini_model
                .as_deref()
                .is_some_and(|model| model != "gemini-3.5-flash")
            {
                tracing::error!(target: "escurel_runner", "gemini-vertex requires gemini-3.5-flash");
                std::process::exit(2);
            }
            if !cfg!(feature = "vertex-test-endpoints")
                && (config.gemini_base_url.is_some() || config.gemini_metadata_url.is_some())
            {
                tracing::error!(target: "escurel_runner", "Vertex endpoint overrides require vertex-test-endpoints");
                std::process::exit(2);
            }
            for override_url in [
                config.gemini_base_url.as_deref(),
                config.gemini_metadata_url.as_deref(),
            ]
            .into_iter()
            .flatten()
            {
                let loopback = reqwest::Url::parse(override_url).ok().is_some_and(|url| {
                    url.scheme() == "http"
                        && matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "::1"))
                });
                if !loopback {
                    tracing::error!(target: "escurel_runner", "Vertex endpoint overrides require local HTTP");
                    std::process::exit(2);
                }
            }
            h = h
                .with_thinking(thinking)
                .with_base_url(config.gemini_base_url.clone());
            if let Some(url) = config.gemini_metadata_url.clone() {
                h = h.with_metadata_url(url);
            }
            if let Some(turns) = config.harness_max_turns {
                h = h.with_max_turns(turns);
            }
            if let Some(tokens) = config.gemini_max_total_tokens {
                h = h.with_max_total_tokens(tokens);
            }
            Arc::new(h)
        }
        // A misconfigured preset was refused at boot (`build_harness`); one
        // that still fails here — a model override, a key file gone since —
        // is `None`, which fails the run closed rather than running another.
        n => match OpenAiPreset::from_name(n)
            .map(|p| build_openai(config, p).map(|h| h.with_thinking(thinking)))
        {
            Some(Ok(h)) => Arc::new(h),
            Some(Err(error)) => {
                tracing::error!(target: "escurel_runner", harness = %n, %error, "cannot build the OpenAI-compatible harness");
                return None;
            }
            None => return None,
        },
    };
    Some(built)
}

/// Process-wide pooled base gateway clients keyed by `(normalized_url, ESCUREL_CONFIG)`.
///
/// The cached entry holds an empty sentinel token (zero credential stored in
/// the cache) and a single pooled `reqwest::Client` (shared TCP keep-alive pool,
/// TLS roots, and resolved `[network.proxy]`). Every tick/run derives a client
/// carrying its current or minted bearer via [`Client::with_bearer`], avoiding
/// per-tick disk config reloads and `reqwest::Client` pool teardown.
static POOLED_GATEWAY_CLIENTS: std::sync::OnceLock<PooledClientMap<Client>> =
    std::sync::OnceLock::new();

pub(crate) async fn pooled_client_with_token(
    gateway_url: &str,
    token: SecretString,
) -> Result<Client, escurel_client::Error> {
    let key = (
        gateway_url.trim_end_matches('/').to_owned(),
        std::env::var("ESCUREL_CONFIG").ok(),
    );
    let cache = POOLED_GATEWAY_CLIENTS
        .get_or_init(|| std::sync::Mutex::new(std::collections::HashMap::new()));
    let cached = cache
        .lock()
        .expect("pooled gateway clients mutex")
        .get(&key)
        .cloned();
    if let Some(base) = cached {
        return base.with_bearer(token);
    }
    let base = Client::connect(gateway_url, SecretString::from(String::new())).await?;
    let client = base.with_bearer(token)?;
    cache
        .lock()
        .expect("pooled gateway clients mutex")
        .insert(key, base);
    Ok(client)
}

/// A gateway client carrying a CURRENT bearer on a pooled HTTP transport.
///
/// Called wherever a loop is about to use its client, not once at boot: a
/// minted token is re-minted before it lapses, and a client holding an
/// expired one fails every call while the process stays healthy. Reusing the
/// pooled base [`Client`] via [`Client::with_bearer`] keeps the TCP keep-alive
/// pool and TLS roots warm with zero disk config reloads per tick.
pub(crate) async fn connect_now(
    gateway_url: &str,
    tokens: &escurel_runner_core::TokenSource,
) -> Option<Client> {
    let token = match tokens.current() {
        Ok(t) => t,
        Err(e) => {
            tracing::error!(target: "escurel_runner", error = %e, "could not mint a gateway bearer");
            return None;
        }
    };
    match pooled_client_with_token(gateway_url, SecretString::from(token)).await {
        Ok(client) => Some(client),
        Err(e) => {
            tracing::error!(target: "escurel_runner", error = %e, "could not build a gateway client");
            None
        }
    }
}

/// What the runtime page says about harness `name`. Its inject support is
/// asked of the harness itself, built the way a run builds it, for the CLI
/// harnesses only: building an in-process one (gemini without its key) can
/// end the process, and none of them holds a live session to inject into.
pub(crate) fn harness_spec(
    config: &RunnerConfig,
    name: String,
) -> escurel_runner_core::runtime::HarnessSpec {
    let cli = harness_cli(config, &name);
    let supports_inject =
        cli.is_some() && build_harness_named(config, &name).is_some_and(|h| h.supports_inject());
    let default_model = configured_model(config, &name);
    let thinking_levels = escurel_types::runtime::harness_thinking_levels(&name).to_vec();
    escurel_runner_core::runtime::HarnessSpec {
        name,
        cli,
        supports_inject,
        default_model,
        thinking_levels,
    }
}

/// The CLI a harness runs, for its `--version` probe; `None` for one that
/// runs in process (gemini, the OpenAI-compatible presets, delegate).
fn harness_cli(config: &RunnerConfig, name: &str) -> Option<String> {
    match name {
        "echo" => Some(echo_harness_path()),
        "claude" => Some(config.claude_bin.clone()),
        "codex" => Some(config.codex_bin.clone()),
        "agy" => Some(config.agy_bin.clone()),
        "muse" => Some(config.muse_bin.clone()),
        _ => None,
    }
}

#[cfg(test)]
#[path = "harness_select_tests.rs"]
mod tests;
