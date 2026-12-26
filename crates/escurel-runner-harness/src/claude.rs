//! The Claude Code CLI harness adapter (#152).
//!
//! [`ClaudeHarness`] is a real [`crate::Harness`]: it drives the `claude`
//! headless CLI (`claude -p`) as an isolated, timed, kill-on-drop
//! subprocess, registering the escurel gateway as an **HTTP MCP server**
//! (`--mcp-config`) with the packaged scoped bearer, narrowing the tool
//! surface (`--allowedTools mcp__escurel__<tool>`), injecting the skill body
//! as the appended system prompt, and capturing the final `result` envelope
//! of its `--output-format stream-json` output into a [`HarnessOutcome`].
//!
//! The session is stream-json both ways (`--input-format stream-json`): the
//! prompt is the first user message on stdin, and stdin stays open until
//! every user turn has produced its `result` line, so a further turn can be
//! written into the live session.
//!
//! Per the contract, the adapter performs **no** escurel writes — every
//! escurel effect flows through the LLM's own `/mcp` tool calls under the
//! scoped token. The adapter is process management + invocation construction
//! + outcome capture, nothing more.
//!
//! The `claude` binary path is configurable (`ESCUREL_RUNNER_CLAUDE_BIN`,
//! default `claude`) so a deterministic test can point it at a real stub
//! executable that mimics the CLI's I/O contract — exercising the whole
//! invocation-build + parse path without burning LLM quota. The live
//! end-to-end test (real `claude` against a real `/mcp`) runs on demand
//! behind `#[ignore]`.

use std::collections::HashMap;
use std::time::Duration;

use async_trait::async_trait;
use escurel_runner_core::{TaskContext, TranscriptEntry, TranscriptKind};

use crate::harness::{Harness, HarnessError, HarnessOutcome, HarnessStatus, Usage};

/// The adapter's stable name — the `ESCUREL_RUNNER_HARNESS=claude` selector
/// and the value reported by [`Harness::name`].
const NAME: &str = "claude";

/// The MCP server name the gateway is registered under in the `--mcp-config`.
/// Claude exposes each of its tools as `mcp__<server>__<tool>`, so this name
/// is the prefix the `--allowedTools` entries are built from.
const MCP_SERVER_NAME: &str = "escurel";

/// Default per-run timeout. A real LLM run makes several `/mcp` round-trips
/// and one or more model turns, so this is generous; deployments may tune it.
const DEFAULT_TIMEOUT: Duration = Duration::from_secs(300);

/// Adapter that drives the real `claude` headless CLI as a subprocess.
#[derive(Debug, Clone)]
pub struct ClaudeHarness {
    /// Path to the `claude` binary to spawn (default `claude`; a test points
    /// this at a stub via `ESCUREL_RUNNER_CLAUDE_BIN`).
    bin_path: String,
    /// Optional model alias/name passed as `--model` (config
    /// `ESCUREL_RUNNER_CLAUDE_MODEL`); `None` lets `claude` pick its default.
    model: Option<String>,
    /// Optional canonical thinking level passed as `--effort`.
    thinking: Option<escurel_types::runtime::ThinkingLevel>,
    /// Per-run timeout; the child is killed (kill-on-drop) if it overruns.
    timeout: Duration,
}

impl ClaudeHarness {
    /// Build an adapter that launches the `claude` binary at `bin_path`.
    pub fn new(bin_path: impl Into<String>) -> Self {
        Self {
            bin_path: bin_path.into(),
            model: None,
            thinking: None,
            timeout: DEFAULT_TIMEOUT,
        }
    }

    /// Set the `--model` passed to `claude` (config
    /// `ESCUREL_RUNNER_CLAUDE_MODEL`). An empty/absent value is ignored.
    pub fn with_model(mut self, model: Option<String>) -> Self {
        self.model = model.filter(|m| !m.is_empty());
        self
    }

    /// Set the `--effort` passed to `claude` (`low` | `medium` | `high` | `max`).
    pub fn with_thinking(
        mut self,
        thinking: Option<escurel_types::runtime::ThinkingLevel>,
    ) -> Self {
        self.thinking = thinking;
        self
    }

    /// Override the per-run timeout (tests use a small value).
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Build the escurel HTTP MCP-server config JSON `claude` consumes via
    /// `--mcp-config`. The gateway is an `http` server at the packaged
    /// `/mcp` endpoint, authenticated with the scoped bearer.
    fn mcp_config_json(task: &TaskContext) -> String {
        serde_json::json!({
            "mcpServers": {
                MCP_SERVER_NAME: {
                    "type": "http",
                    "url": task.mcp_endpoint,
                    "headers": {
                        "Authorization": format!("Bearer {}", task.token_str()),
                    },
                },
            },
        })
        .to_string()
    }

    /// Map the packaged `allowed_tools` (bare escurel tool names) onto the
    /// fully-qualified Claude tool ids (`mcp__escurel__<tool>`) that
    /// `--allowedTools` expects for an MCP-server tool.
    fn allowed_tool_ids(task: &TaskContext) -> Vec<String> {
        task.allowed_tools
            .iter()
            .map(|t| format!("mcp__{MCP_SERVER_NAME}__{t}"))
            .collect()
    }

    /// Assemble the full `claude` argv (excluding the binary itself) for the
    /// packaged task. Split out so the deterministic test can assert the
    /// invocation shape without spawning.
    fn build_args(&self, task: &TaskContext, mcp_config_path: &str) -> Vec<String> {
        let mut args: Vec<String> = vec![
            // `-p` with no inline value: the prompt is written to the child's
            // stdin instead, as a stream-json user message. Linux caps a SINGLE argv string at 32 pages
            // (MAX_ARG_STRLEN), independently of the 2 MB total ARG_MAX, so a
            // packaged transcript over ~128 KB made spawn fail with E2BIG and
            // the event permanently undispatchable. stdin has no such limit.
            "-p".to_owned(),
            "--append-system-prompt".to_owned(),
            task.instructions.clone(),
            "--mcp-config".to_owned(),
            mcp_config_path.to_owned(),
            // Only the escurel MCP server should be visible — never the
            // ambient user/project MCP config of whatever host runs the
            // runner.
            "--strict-mcp-config".to_owned(),
            // stream-json both ways: one JSON object per line, a user turn
            // in, the session's events and one `result` per turn out.
            // `-p` refuses stream-json output without `--verbose`.
            "--input-format".to_owned(),
            "stream-json".to_owned(),
            "--output-format".to_owned(),
            "stream-json".to_owned(),
            "--verbose".to_owned(),
            // Unattended runner: no interactive permission prompts.
            // In plan mode, disable all built-in local tools (`--tools ""`) so
            // Claude can only invoke the read-only MCP `plan_tools()` plus
            // `report_progress`. Do NOT pass `--permission-mode plan` because
            // Claude Code's built-in plan mode blocks non-readOnlyHint MCP
            // callbacks such as `report_progress`.
            "--permission-mode".to_owned(),
            "bypassPermissions".to_owned(),
        ];
        if task.plan_mode {
            args.push("--tools".to_owned());
            args.push(String::new());
        }
        // `--allowedTools` takes a space/comma-separated list; pass each id as
        // its own token so tool names never need escaping.
        args.push("--allowedTools".to_owned());
        for id in Self::allowed_tool_ids(task) {
            args.push(id);
        }
        if let Some(model) = &self.model {
            args.push("--model".to_owned());
            args.push(model.clone());
        }
        if let Some(thinking) = self.thinking {
            args.push("--effort".to_owned());
            args.push(thinking.as_str().to_owned());
        }
        args
    }
}

#[async_trait]
impl Harness for ClaudeHarness {
    fn name(&self) -> &str {
        NAME
    }

    /// Each injected message is one more stream-json user turn.
    fn supports_inject(&self) -> bool {
        true
    }

    async fn run(&self, task: &TaskContext) -> Result<HarnessOutcome, HarnessError> {
        // Write the MCP-server config to a per-run tempfile. Passing it as a
        // path (rather than inline) keeps the scoped bearer out of the argv /
        // process table; `tempfile` removes it on drop at the end of the run.
        let mut mcp_config = tempfile::Builder::new()
            .prefix("escurel-claude-mcp-")
            .suffix(".json")
            .tempfile()
            .map_err(|source| HarnessError::Io {
                harness: NAME,
                source,
            })?;
        std::io::Write::write_all(&mut mcp_config, Self::mcp_config_json(task).as_bytes())
            .map_err(|source| HarnessError::Io {
                harness: NAME,
                source,
            })?;
        let mcp_config_path = mcp_config.path().to_string_lossy().into_owned();

        let args = self.build_args(task, &mcp_config_path);
        // Held for the attempt: a message sent between attempts waits for
        // the next one rather than being lost.
        let mut inbox = match &task.inject {
            Some(i) => Some(i.open_session().await),
            None => None,
        };

        let lines = crate::harness::LineLog::new();
        let stderr_lines = crate::harness::LineLog::new();
        let output = crate::harness::run_capture(crate::harness::Spawn {
            harness: NAME,
            bin: &self.bin_path,
            args: &args,
            envs: Vec::new(),
            stdin: Some(&user_message(&task.input)),
            stdout_lines: Some(lines.sender()),
            stderr_lines: Some(stderr_lines.sender()),
            // Stdin stays open while a turn is in flight; claude exits at
            // the EOF sent once the last turn's `result` is out.
            turns: Some(crate::harness::Turns {
                inbox: inbox.as_mut(),
                encode: user_message,
                turn_ended: is_result_line,
            }),
            secret: task.token_str(),
            timeout: self.timeout,
            cancel: task.cancel.as_ref(),
        })
        .await;
        let mut parser = ClaudeStreamParser::default();
        let entries = lines.transcribe_and_collect(task, |l| parser.parse_line(l));
        stderr_lines.transcribe_stderr(task);

        let output = match output {
            Ok(out) => out,
            Err(HarnessError::NonZeroExit {
                harness,
                code,
                stderr,
            }) if stderr.trim().is_empty() => {
                // Claude Code writes auth/runtime failures (e.g. "Not logged in · Please run /login")
                // to stdout as stream-json and leaves stderr empty.
                let fallback = entries
                    .iter()
                    .rev()
                    .find(|e| e.kind == TranscriptKind::Error && !e.text.trim().is_empty())
                    .or_else(|| {
                        entries.iter().rev().find(|e| {
                            e.kind == TranscriptKind::Message && !e.text.trim().is_empty()
                        })
                    })
                    .map(|e| {
                        escurel_types::redact::scrub(e.text.trim(), &[task.token_str()])
                            .chars()
                            .take(500)
                            .collect::<String>()
                    })
                    .unwrap_or_default();
                return Err(HarnessError::NonZeroExit {
                    harness,
                    code,
                    stderr: fallback,
                });
            }
            Err(err) => return Err(err),
        };
        parse_outcome(&output.stdout)
    }
}

/// Stateful Claude stream-json parser that correlates `tool_use.id` ->
/// `tool_use.name` so every `tool_result` (and tool error) carries the name of
/// the tool it answered.
#[derive(Default)]
struct ClaudeStreamParser {
    tool_names: HashMap<String, String>,
}

impl ClaudeStreamParser {
    fn parse_line(&mut self, line: &str) -> Vec<TranscriptEntry> {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else {
            return Vec::new();
        };
        let at = v
            .get("timestamp")
            .and_then(serde_json::Value::as_str)
            .and_then(escurel_runner_core::parse_rfc3339);
        let content = || {
            v["message"]["content"]
                .as_array()
                .cloned()
                .unwrap_or_default()
        };
        let mut out = Vec::new();
        match v.get("type").and_then(serde_json::Value::as_str) {
            Some("system") => {
                let subtype = v["subtype"].as_str().unwrap_or("");
                if !subtype.is_empty() && subtype != "init" {
                    let progress = v["description"]
                        .as_str()
                        .or_else(|| v["message"].as_str())
                        .or_else(|| v["status"].as_str())
                        .map(str::trim)
                        .filter(|s| !s.is_empty());
                    if let Some(text) = progress {
                        out.push(
                            TranscriptEntry::new(TranscriptKind::Message, text).named("progress"),
                        );
                    }
                }
            }
            Some("assistant") => {
                for item in content() {
                    match item["type"].as_str() {
                        Some("tool_use") => {
                            let name = item["name"].as_str().unwrap_or("unknown");
                            if let Some(id) = item["id"].as_str().filter(|id| !id.is_empty()) {
                                self.tool_names.insert(id.to_owned(), name.to_owned());
                            }
                            out.push(TranscriptEntry::tool_call(
                                name,
                                item.get("input").cloned().unwrap_or_default(),
                            ));
                        }
                        Some("thinking") => {
                            let text = item["thinking"]
                                .as_str()
                                .or_else(|| item["text"].as_str())
                                .unwrap_or("")
                                .trim();
                            if !text.is_empty() {
                                out.push(
                                    TranscriptEntry::new(TranscriptKind::Message, text)
                                        .named("thinking"),
                                );
                            }
                        }
                        Some("text") => {
                            let text = item["text"].as_str().unwrap_or("").trim();
                            if !text.is_empty() {
                                out.push(TranscriptEntry::new(TranscriptKind::Message, text));
                            }
                        }
                        _ => {}
                    }
                }
            }
            Some("user") => {
                for item in content() {
                    if item["type"] != "tool_result" {
                        continue;
                    }
                    let kind = if item["is_error"].as_bool() == Some(true) {
                        TranscriptKind::Error
                    } else {
                        TranscriptKind::ToolResult
                    };
                    let mut text = result_text(&item["content"]);
                    if text.trim().is_empty()
                        && let Some(fallback) = v.get("tool_use_result")
                    {
                        text = result_text(fallback);
                    }
                    let mut entry = TranscriptEntry::new(kind, text);
                    let tool_name = item["tool_use_id"]
                        .as_str()
                        .and_then(|id| self.tool_names.get(id))
                        .cloned()
                        .or_else(|| {
                            item["name"]
                                .as_str()
                                .filter(|s| !s.is_empty())
                                .map(str::to_owned)
                        });
                    if let Some(name) = tool_name {
                        entry = entry.named(name);
                    }
                    out.push(entry);
                }
            }
            Some("result") => {
                let subtype = v["subtype"].as_str().unwrap_or("");
                if v["is_error"].as_bool() == Some(true) || subtype.starts_with("error") {
                    let text = v["result"]
                        .as_str()
                        .filter(|r| !r.trim().is_empty())
                        .unwrap_or(subtype);
                    out.push(TranscriptEntry::new(TranscriptKind::Error, text));
                } else {
                    let text = v["result"]
                        .as_str()
                        .map(str::trim)
                        .filter(|r| !r.is_empty())
                        .map(str::to_owned)
                        .unwrap_or_else(|| {
                            if subtype.is_empty() {
                                "claude run completed".to_owned()
                            } else {
                                format!("claude run: {subtype}")
                            }
                        });
                    out.push(TranscriptEntry::new(TranscriptKind::Message, text).named("result"));
                }
            }
            _ => {}
        }
        if let Some(at) = at {
            out = out.into_iter().map(|e| e.at(at)).collect();
        }
        out
    }
}

/// One stream-json output line as transcript entries — the one parser of
/// the claude stream: the outcome's `tool_calls` counts its `tool_use`s.
///
/// - `system` (non-`init`): progress/status description as a `message` named
///   `"progress"`;
/// - `assistant`: each `tool_use` is a tool call (name, input), each
///   `thinking` a `message` named `"thinking"`, each `text` a `message`;
/// - `user`: each `tool_result` is a tool result, or an error when
///   `is_error`;
/// - `result`: an error when the turn failed (`is_error`, `error_*`), or a
///   final `message` named `"result"` when it succeeded.
///
/// A line's own `timestamp` dates its entries.
pub(crate) fn transcript_entries(line: &str) -> Vec<TranscriptEntry> {
    ClaudeStreamParser::default().parse_line(line)
}

/// A `tool_result`'s content: a string, the text of its text blocks (falling
/// back to compact JSON for structured blocks), or compact JSON for an object.
fn result_text(content: &serde_json::Value) -> String {
    match content {
        serde_json::Value::String(s) => s.clone(),
        serde_json::Value::Array(items) => {
            let parts: Vec<String> = items
                .iter()
                .filter_map(|i| {
                    if let Some(s) = i.as_str() {
                        Some(s.to_owned())
                    } else if let Some(t) = i["text"].as_str() {
                        Some(t.to_owned())
                    } else if !i.is_null() {
                        Some(i.to_string())
                    } else {
                        None
                    }
                })
                .collect();
            parts.join(" ")
        }
        serde_json::Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// One user turn as a stream-json input line.
fn user_message(text: &str) -> Vec<u8> {
    let mut line = serde_json::json!({
        "type": "user",
        "message": { "role": "user", "content": [{ "type": "text", "text": text }] },
    })
    .to_string()
    .into_bytes();
    line.push(b'\n');
    line
}

/// Whether a stream-json output line is a turn's `result` envelope.
fn is_result_line(line: &str) -> bool {
    // Cheap prefilter: most lines are assistant/tool events.
    line.contains("\"result\"")
        && serde_json::from_str::<serde_json::Value>(line)
            .is_ok_and(|v| v.get("type").and_then(serde_json::Value::as_str) == Some("result"))
}

/// Every turn's `result` envelope out of the stream-json output, in order.
/// A stdout that is one bare envelope (the `--output-format json` shape) is
/// read as-is, so a parse error still names what was wrong.
fn result_envelopes(stdout: &[u8]) -> Result<Vec<serde_json::Value>, HarnessError> {
    let text = String::from_utf8_lossy(stdout);
    let lines: Vec<&str> = text.lines().filter(|l| is_result_line(l)).collect();
    if lines.is_empty() {
        return serde_json::from_slice(stdout)
            .map(|v| vec![v])
            .map_err(|source| HarnessError::BadOutcome {
                harness: NAME,
                source,
            });
    }
    lines
        .into_iter()
        .map(|l| {
            serde_json::from_str(l).map_err(|source| HarnessError::BadOutcome {
                harness: NAME,
                source,
            })
        })
        .collect()
}

fn parse_outcome(stdout: &[u8]) -> Result<HarnessOutcome, HarnessError> {
    let envelopes = result_envelopes(stdout)?;
    let envelope = envelopes.last().expect("at least one envelope");

    let is_error = envelope
        .get("is_error")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let subtype = envelope
        .get("subtype")
        .and_then(serde_json::Value::as_str)
        .unwrap_or("");
    let ok = !is_error && subtype != "error";

    // The final assistant message, whole: a chat run's answer. The summary
    // below is the same text cut for the Runs view.
    let reply = envelope
        .get("result")
        .and_then(serde_json::Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned);
    let summary = reply
        .as_deref()
        .map(|s| s.chars().take(2000).collect::<String>())
        .unwrap_or_else(|| {
            if subtype.is_empty() {
                "claude run completed".to_owned()
            } else {
                format!("claude run: {subtype}")
            }
        });

    // The model's own tool calls, from the same parser as the transcript
    // (`num_turns` counts model turns, which is not the same thing).
    let tool_calls = String::from_utf8_lossy(stdout)
        .lines()
        .flat_map(transcript_entries)
        .filter(|e| e.kind == TranscriptKind::ToolCall)
        .count() as u32;

    Ok(HarnessOutcome {
        reply: reply.filter(|_| ok),
        result_ref: None,
        usage: session_usage(&envelopes),
        ok,
        status: if ok {
            HarnessStatus::Ok
        } else {
            HarnessStatus::Failed
        },
        summary,
        tool_calls,
        produced_instance: None,
    })
}

/// A session's usage over its turns' `result` envelopes, or `None` when no
/// turn reported any. Each envelope's `usage` is that turn's alone, so the
/// tokens add up; `total_cost_usd` and `modelUsage` are the session's
/// running totals, so they come from the last envelope that has them.
/// (Verified against a real two-turn stream-json session; see the test
/// `a_multi_turn_session_sums_per_turn_tokens_and_takes_the_running_cost`.)
fn session_usage(envelopes: &[serde_json::Value]) -> Option<Usage> {
    let mut total: Option<Usage> = None;
    for envelope in envelopes {
        let Some(usage) = envelope.get("usage").and_then(serde_json::Value::as_object) else {
            continue;
        };
        let count = |k: &str| {
            usage
                .get(k)
                .and_then(serde_json::Value::as_u64)
                .unwrap_or(0)
        };
        let t = total.get_or_insert_with(Usage::default);
        t.input_tokens += count("input_tokens")
            + count("cache_read_input_tokens")
            + count("cache_creation_input_tokens");
        t.output_tokens += count("output_tokens");
        if let Some(cost) = envelope
            .get("total_cost_usd")
            .and_then(serde_json::Value::as_f64)
        {
            t.cost_usd = Some(cost);
        }
        if let Some(model) = envelope
            .get("modelUsage")
            .and_then(serde_json::Value::as_object)
            .and_then(|m| m.keys().next().cloned())
        {
            t.model = Some(model);
        }
    }
    total
}

#[cfg(test)]
mod tests {
    use super::*;
    use escurel_runner_core::SecretString;

    /// Build a `TaskContext` for unit assertions. `TaskContext`'s fields are
    /// crate-private to `escurel-runner-core`, but its public constructor
    /// path is `package(...)`; for a pure unit test of the argv/config shape
    /// we reach for the test-only constructor the core crate exposes.
    fn task() -> TaskContext {
        TaskContext::for_test(
            "INSTRUCTMARK skill body".to_owned(),
            "INPUTMARK fold this".to_owned(),
            "http://127.0.0.1:8080/mcp".to_owned(),
            vec!["update_page".to_owned(), "assign_event".to_owned()],
            SecretString::from("scoped-bearer-XYZ".to_owned()),
        )
    }

    #[test]
    fn name_is_claude() {
        assert_eq!(ClaudeHarness::new("claude").name(), "claude");
    }

    #[test]
    fn mcp_config_declares_escurel_http_server_with_bearer() {
        let json = ClaudeHarness::mcp_config_json(&task());
        let v: serde_json::Value = serde_json::from_str(&json).unwrap();
        let server = &v["mcpServers"]["escurel"];
        assert_eq!(server["type"], "http");
        assert_eq!(server["url"], "http://127.0.0.1:8080/mcp");
        assert_eq!(
            server["headers"]["Authorization"], "Bearer scoped-bearer-XYZ",
            "the scoped bearer rides in the Authorization header"
        );
    }

    #[test]
    fn allowed_tools_are_namespaced_to_the_escurel_server() {
        let ids = ClaudeHarness::allowed_tool_ids(&task());
        assert_eq!(
            ids,
            vec![
                "mcp__escurel__update_page".to_owned(),
                "mcp__escurel__assign_event".to_owned()
            ]
        );
    }

    /// A `TaskContext` whose packaged input is larger than a single argv
    /// string may be on Linux. A two-hour meeting transcript is 150-220 KB.
    fn big_task(input_bytes: usize) -> TaskContext {
        TaskContext::for_test(
            "INSTRUCTMARK skill body".to_owned(),
            "x".repeat(input_bytes),
            "http://127.0.0.1:8080/mcp".to_owned(),
            vec!["update_page".to_owned()],
            SecretString::from("scoped-bearer-XYZ".to_owned()),
        )
    }

    /// Linux caps a SINGLE argv string at 32 pages, independently of the 2 MB
    /// total `ARG_MAX`. Passing the packaged input as an argument therefore
    /// made every event with a body over ~128 KB permanently undispatchable:
    /// `spawn` failed with E2BIG, all three attempts, straight to the DLQ.
    /// Observed against a real 220 KB meeting transcript.
    const MAX_ARG_STRLEN: usize = 32 * 4096;

    #[test]
    fn a_prompt_too_large_for_argv_is_not_placed_in_argv() {
        let h = ClaudeHarness::new("claude");
        let big = big_task(220 * 1024);
        let args = h.build_args(&big, "/tmp/mcp.json");

        for (i, a) in args.iter().enumerate() {
            assert!(
                a.len() < MAX_ARG_STRLEN,
                "argv[{i}] is {} bytes, over the {MAX_ARG_STRLEN}-byte per-argument \
                 limit; spawn would fail with E2BIG",
                a.len()
            );
        }
    }

    #[test]
    fn argv_carries_print_prompt_system_prompt_and_json_output() {
        let h = ClaudeHarness::new("claude").with_model(Some("opus".to_owned()));
        let args = h.build_args(&task(), "/tmp/mcp.json");

        // Headless print mode. The prompt itself goes on stdin, not argv —
        // see `a_prompt_too_large_for_argv_is_not_placed_in_argv`.
        assert!(args.iter().any(|a| a == "-p"), "-p present");
        assert!(
            !args.iter().any(|a| a == "INPUTMARK fold this"),
            "the input must NOT be an argv element"
        );

        // skill body in the appended system prompt
        let sp = args
            .iter()
            .position(|a| a == "--append-system-prompt")
            .expect("--append-system-prompt present");
        assert_eq!(args[sp + 1], "INSTRUCTMARK skill body");

        // mcp config path + strict + json output + non-interactive perms
        let mc = args
            .iter()
            .position(|a| a == "--mcp-config")
            .expect("--mcp-config present");
        assert_eq!(args[mc + 1], "/tmp/mcp.json");
        assert!(args.iter().any(|a| a == "--strict-mcp-config"));
        let of = args
            .iter()
            .position(|a| a == "--output-format")
            .expect("--output-format present");
        assert_eq!(args[of + 1], "stream-json");
        let inf = args
            .iter()
            .position(|a| a == "--input-format")
            .expect("--input-format present");
        assert_eq!(args[inf + 1], "stream-json");
        assert!(
            args.iter().any(|a| a == "--verbose"),
            "-p needs it for stream-json"
        );
        let pm = args
            .iter()
            .position(|a| a == "--permission-mode")
            .expect("--permission-mode present");
        assert_eq!(args[pm + 1], "bypassPermissions");

        // model, when configured
        let m = args.iter().position(|a| a == "--model").expect("--model");
        assert_eq!(args[m + 1], "opus");

        // namespaced allowed tools
        assert!(args.iter().any(|a| a == "mcp__escurel__update_page"));
        assert!(args.iter().any(|a| a == "mcp__escurel__assign_event"));
    }

    #[test]
    fn model_is_omitted_when_unset() {
        let args = ClaudeHarness::new("claude").build_args(&task(), "/tmp/mcp.json");
        assert!(!args.iter().any(|a| a == "--model"));
    }

    #[test]
    fn thinking_passes_effort_flag_and_omits_when_unset() {
        use escurel_types::runtime::ThinkingLevel;
        let default_args = ClaudeHarness::new("claude").build_args(&task(), "/tmp/mcp.json");
        assert!(!default_args.iter().any(|a| a == "--effort"));
        for (level, want) in [
            (ThinkingLevel::Low, "low"),
            (ThinkingLevel::Medium, "medium"),
            (ThinkingLevel::High, "high"),
            (ThinkingLevel::Max, "max"),
        ] {
            let args = ClaudeHarness::new("claude")
                .with_thinking(Some(level))
                .build_args(&task(), "/tmp/mcp.json");
            let idx = args
                .iter()
                .position(|a| a == "--effort")
                .expect("--effort present");
            assert_eq!(args[idx + 1], want);
        }
    }

    #[test]
    fn plan_mode_disables_builtin_tools_and_allows_report_progress() {
        let mut t = task();
        t.plan_mode = true;
        t.allowed_tools = escurel_runner_core::plan_tools()
            .into_iter()
            .map(str::to_owned)
            .collect();
        let args = ClaudeHarness::new("claude").build_args(&t, "/tmp/mcp.json");
        let tools_idx = args
            .iter()
            .position(|a| a == "--tools")
            .expect("--tools present in plan mode");
        assert_eq!(args[tools_idx + 1], "");
        let pm = args
            .iter()
            .position(|a| a == "--permission-mode")
            .expect("--permission-mode present");
        assert_eq!(
            args[pm + 1],
            "bypassPermissions",
            "Claude plan mode blocks report_progress MCP callbacks"
        );
        assert!(args.iter().any(|a| a == "mcp__escurel__report_progress"));
        for forbidden in [
            "mcp__escurel__update_page",
            "mcp__escurel__create_draft",
            "mcp__escurel__assign_event",
            "mcp__escurel__delete_page",
        ] {
            assert!(
                !args.iter().any(|a| a == forbidden),
                "unexpected {forbidden}"
            );
        }
    }

    #[test]
    fn parses_success_envelope_into_ok_outcome() {
        let stdout = br#"{"type":"result","subtype":"success","is_error":false,
            "result":"folded the event","num_turns":4,"session_id":"s1"}"#;
        let outcome = parse_outcome(stdout).expect("parse success envelope");
        assert!(outcome.ok);
        assert_eq!(outcome.status, HarnessStatus::Ok);
        assert_eq!(outcome.summary, "folded the event");
        assert_eq!(outcome.tool_calls, 0, "a bare envelope shows no tool_use");
    }

    #[test]
    fn parses_usage_cost_and_model_off_the_envelope() {
        let stdout = br#"{"type":"result","subtype":"success","is_error":false,
            "result":"done","num_turns":2,"total_cost_usd":0.0412,
            "usage":{"input_tokens":12,"cache_creation_input_tokens":300,
                     "cache_read_input_tokens":1000,"output_tokens":88},
            "modelUsage":{"claude-sonnet-5":{"inputTokens":12,"outputTokens":88}}}"#;
        let usage = parse_outcome(stdout).expect("parse").usage.expect("usage");
        assert_eq!(
            usage.input_tokens, 1312,
            "fresh + cache-read + cache-creation"
        );
        assert_eq!(usage.output_tokens, 88);
        assert_eq!(usage.cost_usd, Some(0.0412));
        assert_eq!(usage.model.as_deref(), Some("claude-sonnet-5"));
    }

    #[test]
    fn an_envelope_without_usage_reports_none() {
        let stdout = br#"{"type":"result","subtype":"success","is_error":false,
            "result":"done","num_turns":1}"#;
        assert_eq!(parse_outcome(stdout).expect("parse").usage, None);
    }

    #[test]
    fn parses_error_envelope_into_failed_outcome() {
        let stdout = br#"{"type":"result","subtype":"error_during_execution",
            "is_error":true,"result":"","num_turns":1}"#;
        let outcome = parse_outcome(stdout).expect("parse error envelope");
        assert!(!outcome.ok);
        assert_eq!(outcome.status, HarnessStatus::Failed);
    }

    #[test]
    fn the_last_result_line_of_a_stream_is_the_outcome() {
        let stdout = br#"{"type":"system","subtype":"init","session_id":"s1"}
{"type":"assistant","message":{"content":[{"type":"text","text":"first"}]}}
{"type":"result","subtype":"success","is_error":false,"result":"first","num_turns":1}
{"type":"assistant","message":{"content":[{"type":"text","text":"steered"}]}}
{"type":"result","subtype":"success","is_error":false,"result":"steered answer","num_turns":3,"usage":{"input_tokens":5,"output_tokens":7}}
"#;
        let outcome = parse_outcome(stdout).expect("parse stream");
        assert!(outcome.ok);
        assert_eq!(outcome.summary, "steered answer");
        assert_eq!(outcome.tool_calls, 0, "num_turns is not a tool-call count");
        assert_eq!(outcome.usage.expect("usage").output_tokens, 7);
    }

    /// Recorded from a real two-turn `claude -p --input-format stream-json`
    /// session (claude-code 2.x, 2026-11): each turn's `result` carries that
    /// turn's `usage` (turn 2's output 49 is its own message, not 80 + 49),
    /// while `total_cost_usd` and `modelUsage` are the session's running
    /// totals. Tokens add up across the results; the cost is the last one.
    #[test]
    fn a_multi_turn_session_sums_per_turn_tokens_and_takes_the_running_cost() {
        let stdout = br#"{"type":"system","subtype":"init","session_id":"s1","model":"claude-haiku-5-5"}
{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t1","name":"Bash","input":{"command":"echo hi"}}]}}
{"type":"user","message":{"content":[{"tool_use_id":"t1","type":"tool_result","content":"hi","is_error":false}]}}
{"type":"assistant","message":{"content":[{"type":"text","text":"one"}]}}
{"type":"result","subtype":"success","is_error":false,"result":"one","num_turns":2,"total_cost_usd":0.20389395,"usage":{"input_tokens":4,"cache_creation_input_tokens":195273,"cache_read_input_tokens":168379,"output_tokens":80},"modelUsage":{"claude-haiku-5-5":{"inputTokens":4,"outputTokens":80,"costUSD":0.20389395}}}
{"type":"system","subtype":"init","session_id":"s1","model":"claude-haiku-5-5"}
{"type":"assistant","message":{"content":[{"type":"text","text":"Two is prime."}]}}
{"type":"result","subtype":"success","is_error":false,"result":"Two is prime.","num_turns":1,"total_cost_usd":0.2136006,"usage":{"input_tokens":2,"cache_creation_input_tokens":60,"cache_read_input_tokens":190463,"output_tokens":49},"modelUsage":{"claude-haiku-5-5":{"inputTokens":6,"outputTokens":129,"costUSD":0.2136006}}}
"#;
        let usage = parse_outcome(stdout).expect("parse").usage.expect("usage");
        assert_eq!(
            usage.input_tokens,
            (4 + 195_273 + 168_379) + (2 + 60 + 190_463)
        );
        assert_eq!(usage.output_tokens, 80 + 49);
        assert_eq!(usage.cost_usd, Some(0.2136006), "the running total, once");
        assert_eq!(usage.model.as_deref(), Some("claude-haiku-5-5"));
    }

    /// Lines recorded from a real `claude -p --output-format stream-json`
    /// session (2026-11), trimmed: a tool call, its result, the answer, plus
    /// a failed tool result and an error result.
    #[test]
    fn the_stream_normalises_to_calls_results_messages_and_errors() {
        let lines = [
            r#"{"type":"system","subtype":"init","session_id":"s1","tools":["Bash"]}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"tool_use","id":"toolu_1","name":"Bash","input":{"command":"echo hi","description":"Print hi"}}]},"timestamp":"2026-11-13T04:25:54.583Z"}"#,
            r#"{"type":"user","message":{"content":[{"tool_use_id":"toolu_1","type":"tool_result","content":"hi","is_error":false}]},"timestamp":"2026-11-13T04:25:54.659Z"}"#,
            r#"{"type":"rate_limit_event","rate_limit_info":{}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"one"}]}}"#,
            r#"{"type":"user","message":{"content":[{"tool_use_id":"toolu_2","type":"tool_result","content":[{"type":"text","text":"permission denied"}],"is_error":true}]}}"#,
            r#"{"type":"result","subtype":"error_max_turns","is_error":true,"result":""}"#,
            "not json at all",
        ];
        let entries: Vec<TranscriptEntry> =
            lines.iter().flat_map(|l| transcript_entries(l)).collect();
        let kinds: Vec<TranscriptKind> = entries.iter().map(|e| e.kind).collect();
        assert_eq!(
            kinds,
            [
                TranscriptKind::ToolCall,
                TranscriptKind::ToolResult,
                TranscriptKind::Message,
                TranscriptKind::Error,
                TranscriptKind::Error,
            ]
        );
        assert_eq!(entries[0].name.as_deref(), Some("Bash"));
        assert_eq!(
            entries[0].args,
            Some(serde_json::json!({"command":"echo hi","description":"Print hi"}))
        );
        assert_eq!(
            entries[0].at,
            escurel_runner_core::parse_rfc3339("2026-11-13T04:25:54.583Z"),
            "the stream's own timestamp dates the entry"
        );
        assert_eq!(entries[1].text, "hi");
        assert_eq!(entries[2].text, "one");
        assert_eq!(entries[3].text, "permission denied");
        assert_eq!(entries[4].text, "error_max_turns");
        let stdout = lines.join("\n");
        assert_eq!(
            parse_outcome(format!("{stdout}\n").as_bytes())
                .expect("parse")
                .tool_calls,
            1,
            "tool_calls is the stream's tool_use count"
        );
    }

    #[test]
    fn a_turn_is_a_stream_json_user_message_line() {
        let line = user_message("fold \"this\"\nplease");
        assert_eq!(line.last(), Some(&b'\n'), "newline-terminated");
        let v: serde_json::Value = serde_json::from_slice(&line).unwrap();
        assert_eq!(v["type"], "user");
        assert_eq!(v["message"]["role"], "user");
        assert_eq!(v["message"]["content"][0]["text"], "fold \"this\"\nplease");
        assert!(is_result_line(r#"{"type":"result","result":"x"}"#));
        assert!(!is_result_line(
            r#"{"type":"assistant","message":{"content":"the \"result\" is"}}"#
        ));
    }

    #[test]
    fn unparseable_stdout_is_a_bad_outcome_error() {
        let err = parse_outcome(b"not json at all").expect_err("must be BadOutcome");
        assert!(matches!(err, HarnessError::BadOutcome { .. }));
    }

    #[test]
    fn successful_bare_result_envelope_records_result_entry() {
        let line = r#"{"type":"result","subtype":"success","is_error":false,"result":"Plan drafted for renewal","num_turns":2,"timestamp":"2026-12-26T05:00:00Z"}"#;
        let entries = transcript_entries(line);
        assert_eq!(entries.len(), 1, "{entries:?}");
        assert_eq!(entries[0].kind, TranscriptKind::Message);
        assert_eq!(entries[0].name.as_deref(), Some("result"));
        assert_eq!(entries[0].text, "Plan drafted for renewal");
        assert_eq!(
            entries[0].at,
            escurel_runner_core::parse_rfc3339("2026-12-26T05:00:00Z")
        );
    }

    #[test]
    fn thinking_progress_and_structured_tool_results_are_captured() {
        let lines = [
            r#"{"type":"system","subtype":"task_progress","description":"Reading renewal history"}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"thinking","thinking":"First inspect the customer page before writing."},{"type":"tool_use","id":"toolu_1","name":"mcp__escurel__expand","input":{"page_id":"markdown/instances/renewal/c1.md"}}]}}"#,
            r#"{"type":"user","message":{"content":[{"tool_use_id":"toolu_1","type":"tool_result","content":{"ok":true,"title":"C1"},"is_error":false}]}}"#,
            r#"{"type":"assistant","message":{"content":[{"type":"text","text":"All done."}]}}"#,
            r#"{"type":"result","subtype":"success","is_error":false,"result":"All done.","num_turns":2}"#,
        ];
        let entries: Vec<TranscriptEntry> =
            lines.iter().flat_map(|l| transcript_entries(l)).collect();
        let summary_shape: Vec<(TranscriptKind, Option<String>)> =
            entries.iter().map(|e| (e.kind, e.name.clone())).collect();
        assert_eq!(
            summary_shape,
            vec![
                (TranscriptKind::Message, Some("progress".to_owned())),
                (TranscriptKind::Message, Some("thinking".to_owned())),
                (
                    TranscriptKind::ToolCall,
                    Some("mcp__escurel__expand".to_owned())
                ),
                (TranscriptKind::ToolResult, None),
                (TranscriptKind::Message, None),
                (TranscriptKind::Message, Some("result".to_owned())),
            ],
            "{entries:?}"
        );
        assert!(
            entries[3].text.contains("\"ok\":true"),
            "object tool_result content must not be dropped: {:?}",
            entries[3]
        );
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn successful_claude_run_captures_named_tool_results_full_text_result_and_scrubbed_stderr()
     {
        use std::os::unix::fs::PermissionsExt;

        let dir = tempfile::tempdir().unwrap();
        let token = "scoped-bearer-CLAUDE-SECRET-98765";
        let long_assistant_text = format!(
            "Step 1: expanded the page.\nStep 2: updated with token Bearer {token} redacted.\nStep 3: {}",
            "verified renewal terms ".repeat(20)
        );
        let stream = [
            serde_json::json!({"type":"system","subtype":"init","session_id":"s1","model":"claude-sonnet-5"}),
            serde_json::json!({"type":"assistant","message":{"content":[
                {"type":"thinking","thinking":"Checking customer page first."},
                {"type":"tool_use","id":"toolu_abc","name":"mcp__escurel__update_page","input":{"page_id":"markdown/instances/renewal/c1.md","secret":"ARG_SECRET_VALUE"}}
            ]}}),
            serde_json::json!({"type":"user","message":{"content":[
                {"tool_use_id":"toolu_abc","type":"tool_result","content":[{"type":"text","text":format!("updated ok with {token}")}],"is_error":false}
            ]}}),
            serde_json::json!({"type":"assistant","message":{"content":[
                {"type":"text","text":long_assistant_text}
            ]}}),
            serde_json::json!({"type":"result","subtype":"success","is_error":false,"result":"Folded renewal cleanly.","num_turns":2}),
        ]
        .iter()
        .map(serde_json::Value::to_string)
        .collect::<Vec<_>>()
        .join("\n");

        let stream_file = dir.path().join("stream.jsonl");
        std::fs::write(&stream_file, format!("{stream}\n")).unwrap();
        let bin = dir.path().join("claude-stub");
        std::fs::write(
            &bin,
            format!(
                "#!/bin/sh\n\
                 read _first_turn\n\
                 echo 'mcp warning: Authorization: Bearer {token} sk-ant-api03-LEAKEDKEY1234567890' >&2\n\
                 cat '{}'\n",
                stream_file.display()
            ),
        )
        .unwrap();
        std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();

        let sink = escurel_runner_core::TranscriptSink::new(1);
        let mut t = TaskContext::for_test(
            "INSTRUCT".to_owned(),
            "INPUT".to_owned(),
            "http://127.0.0.1:8080/mcp".to_owned(),
            vec!["update_page".to_owned()],
            SecretString::from(token.to_owned()),
        );
        t.transcript = Some(sink.clone());

        let outcome = ClaudeHarness::new(bin.to_string_lossy().into_owned())
            .with_timeout(Duration::from_secs(10))
            .run(&t)
            .await
            .expect("claude stub succeeds");
        assert!(outcome.ok);
        assert_eq!(outcome.tool_calls, 1);

        let records = sink.take();
        let jsonl = serde_json::to_string(&records).unwrap();
        assert!(!jsonl.contains(token), "bearer leaked: {jsonl}");
        assert!(!jsonl.contains("LEAKEDKEY"), "api key leaked: {jsonl}");
        assert!(
            !jsonl.contains("ARG_SECRET_VALUE"),
            "raw arg leaked: {jsonl}"
        );

        assert!(
            records
                .iter()
                .any(|r| r.kind == TranscriptKind::Message && r.name.as_deref() == Some("thinking")),
            "thinking missing: {records:?}"
        );
        assert!(
            records.iter().any(|r| r.kind == TranscriptKind::ToolCall
                && r.name.as_deref() == Some("mcp__escurel__update_page")
                && r.args_digest
                    .as_deref()
                    .is_some_and(|d| d.starts_with("sha256:"))),
            "tool_call missing: {records:?}"
        );
        assert!(
            records.iter().any(|r| r.kind == TranscriptKind::ToolResult
                && r.name.as_deref() == Some("mcp__escurel__update_page")
                && r.summary.contains("updated ok with [redacted]")),
            "correlated named tool_result missing: {records:?}"
        );
        let assistant = records
            .iter()
            .find(|r| r.kind == TranscriptKind::Message && r.name.is_none())
            .expect("assistant message record");
        let assistant_json = serde_json::to_value(assistant).unwrap();
        assert!(
            assistant_json["text"]
                .as_str()
                .is_some_and(|txt| txt.contains("Step 3: verified renewal terms")),
            "full multi-line assistant text missing: {assistant_json}"
        );
        assert!(
            records.iter().any(|r| r.kind == TranscriptKind::Message
                && r.name.as_deref() == Some("result")
                && r.summary.contains("Folded renewal cleanly.")),
            "final result record missing: {records:?}"
        );
        assert!(
            records.iter().any(|r| r.kind == TranscriptKind::Error
                && r.name.as_deref() == Some("stderr")
                && r.summary.contains("mcp warning:")),
            "scrubbed stderr record missing on exit 0: {records:?}"
        );
    }
}
