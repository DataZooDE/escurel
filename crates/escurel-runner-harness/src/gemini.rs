//! The Gemini harness adapter — an in-process agent loop over HTTP.
//!
//! Every other adapter in this crate drives a *CLI* as a subprocess. That
//! works on a laptop, where `claude` or `codex` is already logged in, and it
//! does not work where the runner is actually deployed: a container has no
//! interactive auth, no node runtime, and nothing to log in with. The
//! harness a cluster can run speaks HTTP using an API key or a workload identity.
//!
//! So [`GeminiHarness`] runs the loop itself:
//!
//! 1. ask the gateway `tools/list` for the schemas of the tools this run is
//!    allowed to call, and hand them to Gemini as `functionDeclarations`;
//! 2. send the packaged skill body as the system instruction and the event
//!    as the user turn;
//! 3. for every `functionCall` the model returns, make the real `/mcp` call
//!    under the packaged scoped token and feed the result back;
//! 4. stop when the model answers without calling a tool.
//!
//! The [`crate::Harness`] contract still holds, and holds more visibly here
//! than in the subprocess adapters: the adapter makes **no escurel decision
//! of its own**. Every escurel effect is a tool the model chose, from the
//! narrowed surface the packager allowed, under the scoped token — this code
//! is transport, and its `/mcp` call is the model's call, not its own.
//!
//! The tool surface is taken from `allowed_tools` and intersected with what
//! the gateway actually advertises. A name the packager allows but the
//! gateway does not serve is dropped rather than declared: a model told a
//! tool exists will call it, and a `method not found` mid-run is a wasted
//! turn and a confusing transcript.
//!
//! `base_url` is configurable so a deterministic test can point the adapter
//! at a real local HTTP server that speaks the Gemini wire shape — the same
//! technique the `claude` adapter's test uses with a stub executable,
//! exercising the whole build-request/parse-response path without burning
//! quota. The live test against real Gemini lives in `escurel-runner` behind
//! `#[ignore]`.

use std::time::Duration;

use async_trait::async_trait;
use escurel_runner_core::{TaskContext, TranscriptEntry, TranscriptKind};
use serde_json::{Value, json};

use crate::harness::{Harness, HarnessError, HarnessOutcome, HarnessStatus, Usage};

/// The adapter's stable name — the `ESCUREL_RUNNER_HARNESS=gemini` selector.
const NAME: &str = "gemini";

/// Default Generative Language API base. Overridable
/// (`ESCUREL_RUNNER_GEMINI_BASE_URL`) for the deterministic test.
pub const DEFAULT_BASE_URL: &str = "https://generativelanguage.googleapis.com/v1beta";

/// Default model. Overridable (`ESCUREL_RUNNER_GEMINI_MODEL`).
pub const DEFAULT_MODEL: &str = "gemini-3.8-flash";
/// Model qualified for the regional Vertex route.
pub const VERTEX_MODEL: &str = "gemini-3.5-flash";

/// Default per-run wall clock, covering every model turn and tool call.
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(300);

/// How many model turns one run may take before the adapter stops it.
///
/// A bound, not a tuning knob: without one, a model that keeps calling a
/// failing tool loops until the timeout, and the run's cost is then a
/// function of the model's mood. Reaching it is a `Failed` outcome the
/// reconciler can retry — never a silent truncation reported as success.
/// 24, not 12: at 12 a three-tool chat question on `gemini-3.8-flash` ran out
/// on 3 of 5 runs (docs/notes/discovered/2026-10-27-chat-latency.md).
const DEFAULT_MAX_TURNS: u32 = 24;
/// Cap reported token consumption across model turns in one invocation.
const DEFAULT_MAX_TOTAL_TOKENS: u64 = 250_000;
const MAX_OUTPUT_TOKENS_PER_TURN: u64 = 8_192;
/// Per-HTTP-request timeout ceiling for individual Gemini/MCP turns.
const DEFAULT_REQUEST_TIMEOUT: Duration = Duration::from_secs(180);
/// Largest Gemini JSON turn response read into memory (16 MiB).
const MAX_RESPONSE_BYTES: usize = 16 * 1024 * 1024;
/// Largest GCE metadata token response read into memory (64 KiB).
const MAX_METADATA_RESPONSE_BYTES: usize = 64 * 1024;

/// The JSON-Schema keys Gemini's `functionDeclarations` accepts.
///
/// escurel's `inputSchema`s carry keys Gemini rejects outright
/// (`additionalProperties`, `$schema`, `default`), and a rejected schema
/// fails the WHOLE request — one unusable tool would take the run with it.
/// So the schema is copied through this allowlist rather than filtered by a
/// denylist, which would need updating every time either side grows a key.
const SCHEMA_KEYS: [&str; 7] = [
    "type",
    "description",
    "properties",
    "required",
    "items",
    "enum",
    "format",
];

/// Adapter that drives Gemini over HTTP, in process.
#[derive(Clone)]
pub struct GeminiHarness {
    auth: GeminiAuth,
    model: String,
    thinking: Option<escurel_types::runtime::ThinkingLevel>,
    base_url: String,
    timeout: Duration,
    max_turns: u32,
    max_total_tokens: u64,
}

#[derive(Clone)]
enum GeminiAuth {
    ApiKey(String),
    Metadata { url: String },
}

impl std::fmt::Debug for GeminiHarness {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GeminiHarness")
            .field(
                "auth",
                &match self.auth {
                    GeminiAuth::ApiKey(_) => "api-key",
                    GeminiAuth::Metadata { .. } => "workload-metadata",
                },
            )
            .field("model", &self.model)
            .field("thinking", &self.thinking)
            .field("base_url", &self.base_url)
            .field("timeout", &self.timeout)
            .field("max_turns", &self.max_turns)
            .field("max_total_tokens", &self.max_total_tokens)
            .finish()
    }
}

impl GeminiHarness {
    /// Build an adapter authenticating with `api_key`.
    #[must_use]
    pub fn new(api_key: impl Into<String>) -> Self {
        Self {
            auth: GeminiAuth::ApiKey(api_key.into()),
            model: DEFAULT_MODEL.to_owned(),
            thinking: None,
            base_url: DEFAULT_BASE_URL.to_owned(),
            timeout: DEFAULT_TIMEOUT,
            max_turns: DEFAULT_MAX_TURNS,
            max_total_tokens: DEFAULT_MAX_TOTAL_TOKENS,
        }
    }

    /// Use the regional Vertex endpoint with the attached workload identity.
    pub fn vertex(project: &str, location: &str) -> Result<Self, HarnessError> {
        if project.is_empty()
            || !project
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            || location != "eu"
        {
            return Err(Self::upstream(
                "Vertex requires a valid project and EU location",
            ));
        }
        Ok(Self {
            auth: GeminiAuth::Metadata {
                url: "http://metadata.google.internal/computeMetadata/v1/instance/service-accounts/default/token".to_owned(),
            },
            model: VERTEX_MODEL.to_owned(),
            thinking: None,
            base_url: format!("https://aiplatform.eu.rep.googleapis.com/v1/projects/{project}/locations/{location}/publishers/google"),
            timeout: DEFAULT_TIMEOUT,
            max_turns: DEFAULT_MAX_TURNS,
            max_total_tokens: DEFAULT_MAX_TOTAL_TOKENS,
        })
    }

    /// Replace the metadata endpoint for local integration tests.
    #[must_use]
    pub fn with_metadata_url(mut self, url: String) -> Self {
        if let GeminiAuth::Metadata { url: target } = &mut self.auth {
            *target = url;
        }
        self
    }

    fn model_url(&self) -> String {
        format!("{}/models/{}:generateContent", self.base_url, self.model)
    }

    async fn metadata_token(client: &reqwest::Client, url: &str) -> Result<String, HarnessError> {
        let response = client
            .get(url)
            .header("Metadata-Flavor", "Google")
            .timeout(Duration::from_secs(5))
            .send()
            .await
            .map_err(|e| Self::upstream(format!("workload token request failed: {e}")))?;
        if !response.status().is_success() {
            return Err(Self::upstream(format!(
                "workload token HTTP {}",
                response.status()
            )));
        }
        let raw = escurel_net::read_body_limited(response, MAX_METADATA_RESPONSE_BYTES)
            .await
            .map_err(|e| Self::upstream(format!("workload token read failed: {e}")))?;
        let body: Value = serde_json::from_slice(&raw)
            .map_err(|e| Self::upstream(format!("workload token was not JSON: {e}")))?;
        if body["token_type"] != "Bearer" {
            return Err(Self::upstream("workload token was not a Bearer token"));
        }
        body["access_token"]
            .as_str()
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| Self::upstream("workload token response had no access token"))
    }

    /// Set the model (`ESCUREL_RUNNER_GEMINI_MODEL`). An empty value keeps
    /// the default.
    #[must_use]
    pub fn with_model(mut self, model: Option<String>) -> Self {
        if let Some(m) = model.filter(|m| !m.is_empty()) {
            self.model = m;
        }
        self
    }

    /// Set the canonical thinking level mapped to `generationConfig.thinkingConfig`.
    #[must_use]
    pub fn with_thinking(
        mut self,
        thinking: Option<escurel_types::runtime::ThinkingLevel>,
    ) -> Self {
        self.thinking = thinking;
        self
    }

    /// Whether `model` supports `generationConfig.thinkingConfig` (`gemini-3*` or `gemini-2.5*`).
    #[must_use]
    pub fn model_supports_thinking(model: &str) -> bool {
        let m = model
            .strip_prefix("models/")
            .unwrap_or(model)
            .to_ascii_lowercase();
        m.starts_with("gemini-3") || m.starts_with("gemini-2.5")
    }

    /// Build the Gemini `generationConfig.thinkingConfig` payload for `(model, level)`.
    ///
    /// - `gemini-3*`: `{"thinkingLevel": "LOW" | "MEDIUM" | "HIGH"}` (`Max -> "HIGH"`)
    /// - `gemini-2.5*`: `{"thinkingBudget": 1024 | 8192 | 24576}` (`Max -> 24576`)
    /// - Older non-thinking models: returns `Err(HarnessError::Unsupported)`.
    pub fn thinking_config_for(
        model: &str,
        level: escurel_types::runtime::ThinkingLevel,
    ) -> Result<Value, HarnessError> {
        use escurel_types::runtime::ThinkingLevel;
        let m = model
            .strip_prefix("models/")
            .unwrap_or(model)
            .to_ascii_lowercase();
        if m.starts_with("gemini-3") {
            let wire = match level {
                ThinkingLevel::Low => "LOW",
                ThinkingLevel::Medium => "MEDIUM",
                ThinkingLevel::High | ThinkingLevel::Max => "HIGH",
            };
            Ok(json!({ "thinkingLevel": wire }))
        } else if m.starts_with("gemini-2.5") {
            let budget = match level {
                ThinkingLevel::Low => 1024,
                ThinkingLevel::Medium => 8192,
                ThinkingLevel::High | ThinkingLevel::Max => 24576,
            };
            Ok(json!({ "thinkingBudget": budget }))
        } else {
            Err(HarnessError::Unsupported {
                harness: NAME,
                reason: format!(
                    "model `{model}` does not support thinkingConfig (requested thinking `{level}`)"
                ),
            })
        }
    }

    /// Point the adapter at a different API base
    /// (`ESCUREL_RUNNER_GEMINI_BASE_URL`). An empty value keeps the default.
    #[must_use]
    pub fn with_base_url(mut self, base: Option<String>) -> Self {
        if let Some(b) = base.filter(|b| !b.is_empty()) {
            self.base_url = b.trim_end_matches('/').to_owned();
        }
        self
    }

    /// Override the per-run wall clock.
    #[must_use]
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Override the model-turn bound.
    #[must_use]
    pub fn with_max_turns(mut self, turns: u32) -> Self {
        if turns > 0 {
            self.max_turns = turns;
        }
        self
    }

    /// Set the maximum reported tokens consumed in one invocation.
    #[must_use]
    pub fn with_max_total_tokens(mut self, tokens: u64) -> Self {
        if tokens > 0 {
            self.max_total_tokens = tokens;
        }
        self
    }

    fn upstream(message: impl Into<String>) -> HarnessError {
        HarnessError::Upstream {
            harness: NAME,
            message: message.into(),
        }
    }

    /// One JSON-RPC call against the gateway, as the packaged agent.
    async fn mcp(
        client: &reqwest::Client,
        task: &TaskContext,
        method: &str,
        params: Value,
    ) -> Result<Value, HarnessError> {
        crate::mcp::call(client, task, method, params, NAME).await
    }

    /// One turn's `usageMetadata` (`promptTokenCount` / `candidatesTokenCount`),
    /// or `None` when the response carries none. Gemini does not price
    /// itself, so `cost_usd` stays `None`; the model is the configured one.
    fn turn_usage(body: &Value, model: &str) -> Option<Usage> {
        let meta = body.get("usageMetadata")?.as_object()?;
        let input_tokens = meta.get("promptTokenCount").and_then(Value::as_u64)?;
        let output_tokens = meta
            .get("candidatesTokenCount")
            .and_then(Value::as_u64)
            .unwrap_or(0);
        Some(Usage {
            input_tokens,
            output_tokens,
            billed_tokens: Some(
                meta.get("totalTokenCount")
                    .and_then(Value::as_u64)
                    .unwrap_or(0)
                    .max(input_tokens.saturating_add(output_tokens)),
            ),
            cost_usd: None,
            model: Some(model.to_owned()),
        })
    }

    /// Copy a JSON schema through [`SCHEMA_KEYS`], recursively.
    fn sanitize_schema(schema: &Value) -> Value {
        let Some(obj) = schema.as_object() else {
            return json!({ "type": "string" });
        };
        let mut out = serde_json::Map::new();
        for key in SCHEMA_KEYS {
            let Some(v) = obj.get(key) else { continue };
            let cleaned = match key {
                "properties" => {
                    let mut props = serde_json::Map::new();
                    for (name, sub) in v.as_object().into_iter().flatten() {
                        props.insert(name.clone(), Self::sanitize_schema(sub));
                    }
                    Value::Object(props)
                }
                "items" => Self::sanitize_schema(v),
                _ => v.clone(),
            };
            out.insert(key.to_owned(), cleaned);
        }
        // Gemini requires an object schema to declare `type`; escurel's do,
        // but a tool that ever omits it must not fail the whole request.
        out.entry("type".to_owned())
            .or_insert_with(|| json!("object"));
        Value::Object(out)
    }

    /// The `functionDeclarations` for this run: the gateway's own schemas for
    /// exactly the tools the packager allowed.
    async fn function_declarations(
        client: &reqwest::Client,
        task: &TaskContext,
    ) -> Result<Vec<Value>, HarnessError> {
        let decls: Vec<Value> = crate::mcp::allowed_tools(client, task, NAME)
            .await?
            .iter()
            .map(|t| {
                json!({
                    "name": t["name"],
                    "description": t["description"],
                    "parameters": Self::sanitize_schema(&t["inputSchema"]),
                })
            })
            .collect();
        Ok(decls)
    }

    /// The whole run, minus the timeout wrapper.
    async fn converse(
        &self,
        task: &TaskContext,
        isolated: bool,
    ) -> Result<HarnessOutcome, HarnessError> {
        let thinking_config = match (isolated, self.thinking) {
            (false, Some(level)) => Some(Self::thinking_config_for(&self.model, level)?),
            _ => None,
        };
        let opts = escurel_net::OutboundClientOptions::from_effective_config(None)
            .map_err(|e| Self::upstream(format!("proxy config: {e}")))?
            .with_timeout(Some(self.timeout.min(DEFAULT_REQUEST_TIMEOUT)));
        let client = escurel_net::build_outbound_client(None, opts)
            .map_err(|e| Self::upstream(format!("HTTP client: {e}")))?;
        let decls = if isolated {
            Vec::new()
        } else {
            Self::function_declarations(&client, task).await?
        };

        let mut contents = vec![json!({
            "role": "user",
            "parts": [{ "text": task.input }],
        })];
        let url = self.model_url();

        let mut tool_calls: u32 = 0;
        let mut produced_instance: Option<String> = None;
        let mut summary = String::new();
        // The text of the turn being read; on the final turn (no tool
        // calls) it is the model's answer — `summary` keeps every turn's.
        let mut turn_text = String::new();
        // Every turn is one `generateContent` call with its own
        // `usageMetadata`; the run's usage is their sum.
        let mut usage: Option<Usage> = None;
        // This invocation reports only its own usage. The cap also includes
        // provider-reported tokens from earlier attempts of the same run.
        let mut billed_tokens = task.prior_model_tokens;

        for _turn in 0..self.max_turns {
            if billed_tokens >= self.max_total_tokens {
                return Ok(HarnessOutcome {
                    reply: None,
                    result_ref: None,
                    usage,
                    ok: false,
                    status: HarnessStatus::Failed,
                    summary: format!(
                        "Gemini run token budget exhausted: {billed_tokens} >= {}",
                        self.max_total_tokens
                    ),
                    tool_calls,
                    produced_instance,
                });
            }
            // In-process, so no child to signal: the cancel lands between
            // turns (a turn in flight finishes its HTTP call first).
            if task.cancel.as_ref().is_some_and(|c| c.is_cancelled()) {
                return Err(HarnessError::Cancelled { harness: NAME });
            }
            let mut request = json!({
                "systemInstruction": { "parts": [{ "text": task.instructions }] },
                "contents": contents,
                "tools": [{ "functionDeclarations": decls }],
                "generationConfig": { "maxOutputTokens":
                    MAX_OUTPUT_TOKENS_PER_TURN.min(self.max_total_tokens - billed_tokens) },
            });
            if let Some(cfg) = &thinking_config {
                request["generationConfig"]["thinkingConfig"] = cfg.clone();
            }
            if isolated {
                request
                    .as_object_mut()
                    .expect("request object")
                    .remove("tools");
                request["generationConfig"]["maxOutputTokens"] =
                    json!(escurel_types::skill_improvement::MAX_OUTPUT_TOKENS);
            }
            let model_call = match &self.auth {
                GeminiAuth::ApiKey(key) => client.post(&url).header("x-goog-api-key", key),
                GeminiAuth::Metadata { url: metadata_url } => client
                    .post(&url)
                    .bearer_auth(Self::metadata_token(&client, metadata_url).await?),
            };
            let resp = model_call
                .json(&request)
                .send()
                .await
                .map_err(|e| Self::upstream(format!("generateContent: {e}")))?;
            let status = resp.status();
            let raw = escurel_net::read_body_limited(resp, MAX_RESPONSE_BYTES)
                .await
                .map_err(|e| Self::upstream(format!("generateContent read: {e}")))?;
            let body: Value = serde_json::from_slice(&raw)
                .map_err(|e| Self::upstream(format!("generateContent: not JSON: {e}")))?;
            if !status.is_success() {
                // Carry the upstream's own message: "429" alone has cost real
                // debugging time on this project.
                return Err(Self::upstream(format!(
                    "generateContent {status}: {}",
                    body["error"]["message"].as_str().unwrap_or("no message")
                )));
            }

            let parts = body["candidates"][0]["content"]["parts"]
                .as_array()
                .cloned()
                .unwrap_or_default();
            if let Some(turn) = Self::turn_usage(&body, &self.model) {
                billed_tokens = billed_tokens.saturating_add(turn.billed_tokens.unwrap_or(0));
                usage.get_or_insert_with(Usage::default).accumulate(&turn);
                if billed_tokens > self.max_total_tokens {
                    return Ok(HarnessOutcome {
                        reply: None,
                        result_ref: None,
                        usage,
                        ok: false,
                        status: HarnessStatus::Failed,
                        summary: format!(
                            "Gemini run token budget exceeded: {billed_tokens} > {}",
                            self.max_total_tokens
                        ),
                        tool_calls,
                        produced_instance,
                    });
                }
            } else {
                return Ok(HarnessOutcome {
                    reply: None,
                    result_ref: None,
                    usage,
                    ok: false,
                    status: HarnessStatus::Failed,
                    summary:
                        "Gemini response has no usage metadata; token budget cannot be checked"
                            .into(),
                    tool_calls,
                    produced_instance,
                });
            }
            if isolated
                && (parts.iter().any(|p| p.get("functionCall").is_some())
                    || body["candidates"][0]["finishReason"] != "STOP")
            {
                return Err(Self::upstream(
                    "isolated evaluation refused tool call or incomplete answer",
                ));
            }
            if parts.is_empty() {
                // A MALFORMED function call is the model's mistake to
                // correct, not the run's to fail. Seen live the moment the
                // packager asked for a plan: `gemini-2.5-flash` answered
                // with Python-style pseudo-code for the nested `plan` array,
                // the API returned this finish reason with no parts, and a
                // whole attempt was lost to one bad turn. Tell the model what
                // went wrong — appended to the LAST user turn, so the
                // user/model alternation the API expects holds — and let it
                // try again within the same turn budget. A model that never
                // recovers runs out of turns below, as a FAILED outcome the
                // reconciler can retry.
                if body["candidates"][0]["finishReason"] == "MALFORMED_FUNCTION_CALL" {
                    let detail = body["candidates"][0]["finishMessage"]
                        .as_str()
                        .unwrap_or("no detail")
                        .to_owned();
                    let correction = json!({ "text": format!(
                        "Your previous function call was malformed and was NOT executed \
                         ({detail}). Call the function again with its arguments as plain \
                         JSON matching the declared parameters — for example an array of \
                         objects — never as code."
                    ) });
                    match contents.last_mut() {
                        Some(last) if last["role"] == "user" => {
                            if let Some(parts) = last["parts"].as_array_mut() {
                                parts.push(correction);
                            }
                        }
                        _ => contents.push(json!({ "role": "user", "parts": [correction] })),
                    }
                    continue;
                }
                return Err(Self::upstream(format!(
                    "generateContent returned no parts: {body}"
                )));
            }

            let mut responses = Vec::new();
            turn_text.clear();
            for part in &parts {
                if let Some(text) = part["text"].as_str() {
                    summary.push_str(text);
                    turn_text.push_str(text);
                    if !text.trim().is_empty() {
                        task.transcribe(TranscriptEntry::new(TranscriptKind::Message, text));
                    }
                }
                let Some(call) = part.get("functionCall") else {
                    continue;
                };
                let name = call["name"].as_str().unwrap_or_default().to_owned();
                let args = call.get("args").cloned().unwrap_or_else(|| json!({}));
                task.transcribe(TranscriptEntry::tool_call(name.clone(), args.clone()));

                // The narrowed surface is enforced HERE too, not only by
                // declaring it: the declarations are a prompt, and a prompt is
                // not a control. The gateway would refuse an out-of-surface
                // call anyway; refusing it before the wire keeps the scoped
                // token off a call the packager never allowed.
                if !task.allowed_tools.contains(&name) {
                    task.transcribe(
                        TranscriptEntry::new(
                            TranscriptKind::Error,
                            "refused before the wire: not on this run's tool surface",
                        )
                        .named(name.clone()),
                    );
                    // Name what IS available: a model that only hears "not
                    // allowed" retries the same name until its turns run out.
                    responses.push(json!({
                        "functionResponse": {
                            "name": name,
                            "response": { "error": format!(
                                "tool `{name}` is not available for this run; call one of: {}",
                                task.allowed_tools.join(", ")
                            ) },
                        }
                    }));
                    continue;
                }

                tool_calls += 1;
                let result = Self::mcp(
                    &client,
                    task,
                    "tools/call",
                    json!({ "name": name, "arguments": args }),
                )
                .await?;
                let payload = result["result"]["structuredContent"].clone();
                task.transcribe(if crate::mcp::landed(&result) {
                    TranscriptEntry::new(TranscriptKind::ToolResult, payload.to_string())
                        .named(name.clone())
                } else {
                    let why = result.get("error").unwrap_or(&result["result"]);
                    TranscriptEntry::new(TranscriptKind::Error, why.to_string()).named(name.clone())
                });
                // A call landed unless the gateway refused it: `isError`, `ok: false`, or a
                // JSON-RPC error. (`isError` alone, with no payload flag, used to count as landed.)
                if crate::mcp::landed(&result)
                    && let Some(page) = crate::mcp::written_page(&args)
                {
                    produced_instance = Some(page);
                }
                responses.push(json!({
                    "functionResponse": {
                        "name": name,
                        // The model sees the error envelope too when there is
                        // one: a refused write it cannot read is a write it
                        // will repeat verbatim.
                        "response": if result.get("error").is_some() {
                            result["error"].clone()
                        } else {
                            payload
                        },
                    }
                }));
            }

            if responses.is_empty() {
                // No tool calls this turn: the model is done talking.
                let answer = turn_text.trim();
                return Ok(HarnessOutcome {
                    reply: (!answer.is_empty()).then(|| answer.to_owned()),
                    result_ref: None,
                    usage: usage.clone(),
                    ok: true,
                    status: HarnessStatus::Ok,
                    summary: summary.trim().to_owned(),
                    tool_calls,
                    produced_instance,
                });
            }
            contents.push(json!({ "role": "model", "parts": parts }));
            contents.push(json!({ "role": "user", "parts": responses }));
        }

        // Out of turns. Reported as a run that FAILED, with what it did get
        // done — the reconciler decides retry-vs-dead, and it can only do
        // that if this is not dressed up as success.
        Ok(HarnessOutcome {
            reply: None,
            result_ref: None,
            usage,
            ok: false,
            status: HarnessStatus::Failed,
            summary: format!(
                "stopped after {} model turns without a final answer: {}",
                self.max_turns,
                summary.trim()
            ),
            tool_calls,
            produced_instance,
        })
    }
}

#[async_trait]
impl Harness for GeminiHarness {
    async fn run_isolated_text(
        &self,
        instructions: &str,
        input: &str,
        cancel: Option<escurel_runner_core::Cancel>,
    ) -> Result<HarnessOutcome, HarnessError> {
        let task = crate::harness::isolated_context(instructions, input, cancel)?;
        let mut fixed = self.clone();
        fixed.max_turns = 1;
        fixed.max_total_tokens = (escurel_types::skill_improvement::MAX_INPUT_BYTES as u64)
            + escurel_types::skill_improvement::MAX_OUTPUT_TOKENS;
        crate::harness::isolated_run(&task, fixed.converse(&task, true)).await
    }

    fn name(&self) -> &str {
        match self.auth {
            GeminiAuth::ApiKey(_) => NAME,
            GeminiAuth::Metadata { .. } => "gemini-vertex",
        }
    }

    async fn run(&self, task: &TaskContext) -> Result<HarnessOutcome, HarnessError> {
        match tokio::time::timeout(self.timeout, self.converse(task, false)).await {
            Ok(result) => result,
            Err(_) => Err(HarnessError::Timeout {
                harness: NAME,
                timeout_ms: u64::try_from(self.timeout.as_millis()).unwrap_or(u64::MAX),
            }),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The keys Gemini rejects must not survive, and the ones it needs must.
    #[test]
    fn schema_sanitisation_keeps_the_contract_and_drops_the_rest() {
        let escurel_shaped = json!({
            "type": "object",
            "additionalProperties": true,
            "$schema": "https://json-schema.org/draft/2020-12/schema",
            "required": ["page_id"],
            "properties": {
                "page_id": { "type": "string", "description": "the page", "default": "x" },
                "tags": { "type": "array", "items": { "type": "string", "default": "y" } },
            },
        });
        let out = GeminiHarness::sanitize_schema(&escurel_shaped);
        assert_eq!(out["type"], json!("object"));
        assert_eq!(out["required"], json!(["page_id"]));
        assert_eq!(
            out["properties"]["page_id"]["description"],
            json!("the page")
        );
        assert_eq!(out["properties"]["tags"]["items"]["type"], json!("string"));
        assert!(out.get("additionalProperties").is_none());
        assert!(out.get("$schema").is_none());
        assert!(out["properties"]["page_id"].get("default").is_none());
        assert!(out["properties"]["tags"]["items"].get("default").is_none());
    }

    #[test]
    fn a_turns_usage_metadata_is_read_and_absent_metadata_is_none() {
        let body = json!({ "candidates": [], "usageMetadata": {
            "promptTokenCount": 640, "candidatesTokenCount": 57, "totalTokenCount": 697 } });
        let usage = GeminiHarness::turn_usage(&body, "gemini-2.5-flash").expect("usage");
        assert_eq!(usage.input_tokens, 640);
        assert_eq!(usage.output_tokens, 57);
        assert_eq!(usage.billed_tokens, Some(697));
        assert_eq!(usage.cost_usd, None);
        assert_eq!(usage.model.as_deref(), Some("gemini-2.5-flash"));
        assert_eq!(
            GeminiHarness::turn_usage(&json!({ "candidates": [] }), "m"),
            None
        );
    }

    /// A schema that is not an object at all must still produce something
    /// declarable — one odd tool must not fail the whole request.
    #[test]
    fn vertex_uses_a_regional_project_endpoint_and_metadata_auth() {
        let harness = GeminiHarness::vertex("example-project", "eu").unwrap();
        assert_eq!(
            harness.model_url(),
            "https://aiplatform.eu.rep.googleapis.com/v1/projects/example-project/locations/eu/publishers/google/models/gemini-3.5-flash:generateContent"
        );
        assert!(matches!(harness.auth, GeminiAuth::Metadata { .. }));
        assert!(GeminiHarness::vertex("example-project", "global").is_err());
        assert!(GeminiHarness::vertex("example-project", "europe-west2").is_err());
    }

    #[test]
    fn a_non_object_schema_degrades_instead_of_failing() {
        assert_eq!(
            GeminiHarness::sanitize_schema(&json!("nonsense")),
            json!({ "type": "string" })
        );
        assert_eq!(
            GeminiHarness::sanitize_schema(&json!({ "properties": {} }))["type"],
            json!("object")
        );
    }

    #[test]
    fn thinking_config_maps_gemini_3_and_2_5_and_rejects_older_models() {
        use escurel_types::runtime::ThinkingLevel;
        for (level, want) in [
            (ThinkingLevel::Low, json!({"thinkingLevel": "LOW"})),
            (ThinkingLevel::Medium, json!({"thinkingLevel": "MEDIUM"})),
            (ThinkingLevel::High, json!({"thinkingLevel": "HIGH"})),
            (ThinkingLevel::Max, json!({"thinkingLevel": "HIGH"})),
        ] {
            assert_eq!(
                GeminiHarness::thinking_config_for("gemini-3.8-flash", level).unwrap(),
                want
            );
            assert_eq!(
                GeminiHarness::thinking_config_for("gemini-3.5-flash", level).unwrap(),
                want
            );
        }
        for (level, want) in [
            (ThinkingLevel::Low, json!({"thinkingBudget": 1024})),
            (ThinkingLevel::Medium, json!({"thinkingBudget": 8192})),
            (ThinkingLevel::High, json!({"thinkingBudget": 24576})),
            (ThinkingLevel::Max, json!({"thinkingBudget": 24576})),
        ] {
            assert_eq!(
                GeminiHarness::thinking_config_for("gemini-2.5-pro", level).unwrap(),
                want
            );
        }
        assert!(
            GeminiHarness::thinking_config_for("gemini-2.0-flash", ThinkingLevel::High).is_err()
        );
        assert!(GeminiHarness::thinking_config_for("gemini-1.5-pro", ThinkingLevel::Low).is_err());
    }

    #[tokio::test]
    async fn older_gemini_model_fails_closed_with_unsupported_on_explicit_thinking() {
        use escurel_types::runtime::ThinkingLevel;
        let h = GeminiHarness::new("k")
            .with_model(Some("gemini-2.0-flash".into()))
            .with_thinking(Some(ThinkingLevel::High));
        let task = TaskContext::for_test(
            "inst".into(),
            "in".into(),
            "http://127.0.0.1:1/mcp".into(),
            vec![],
            escurel_runner_core::SecretString::from("tok".to_owned()),
        );
        let err = h
            .run(&task)
            .await
            .expect_err("older model must fail closed");
        assert!(matches!(err, HarnessError::Unsupported { .. }), "{err:?}");
    }
}
