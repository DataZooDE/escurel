//! `escurel-echo-harness` — the deterministic real harness for #151.
//!
//! This is a **real harness subprocess**, not a mock: it is the test
//! stand-in for an LLM agent, but every escurel effect it has is 100% real,
//! performed through the gateway's own `/mcp` tool calls under the scoped
//! agent token the runner packaged.
//!
//! Wire contract (the same JSON every [`escurel_runner_harness::Harness`]
//! adapter hands every harness):
//!
//! - **stdin**: a JSON [`escurel_runner_harness::HarnessTask`]
//!   (`instructions`, `input`, `mcp_endpoint`, `allowed_tools`, `token`).
//!   With [`ECHO_STDIN_TURNS_ENV`] set, stdin is a conversation instead
//!   (#820): the task on the first line, then one JSON string per message a
//!   human injected into the run; the fold note carries them.
//! - **stdout**: one `{"transcript": …}` line per step (each `/mcp` call, its
//!   answer, a closing message), then on the LAST line a JSON
//!   [`escurel_runner_harness::HarnessOutcome`]
//!   (`{ ok, status, summary, tool_calls, produced_instance? }`).
//! - exit `0` on a clean run; non-zero with a stderr message on failure.
//!
//! What it does — the minimal real "fold the event into the instance":
//! 1. `list_inbox` over `/mcp` → take the oldest unprocessed event.
//! 2. Resolve its target instance (`instance_page_id`; the packaged trigger
//!    pre-flagged it). `expand` that instance's current body.
//! 3. `update_page` appending a short event note under the existing body
//!    (append, never clobber — the baseline content survives).
//! 4. `assign_event` to mark the event `processed` + bound to the instance.
//!
//! A real LLM harness would read `instructions`/`input` to *decide* these
//! steps; the echo harness performs them deterministically. The escurel
//! writes are identical real `/mcp` calls either way.

#[path = "../echo_support/analysis.rs"]
mod analysis;

use std::io::{BufRead, Read};
use std::process::ExitCode;
use std::sync::Mutex;

use escurel_runner_harness::{
    ECHO_STDIN_TURNS_ENV, ECHO_TRANSCRIPT_ENV, HarnessOutcome, HarnessStatus, HarnessTask, Usage,
};
use escurel_types::redact::scrub;
use serde_json::{Value, json};

/// The messages injected into this run so far, in arrival order.
static INJECTED: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// Read the task line, then collect injected turns in the background for as
/// long as the run lasts; the runner closes stdin, or the process exits.
fn read_conversation() -> std::io::Result<String> {
    let mut stdin = std::io::BufReader::new(std::io::stdin());
    let mut task = String::new();
    stdin.read_line(&mut task)?;
    std::thread::spawn(move || {
        for line in stdin.lines() {
            let Ok(line) = line else { break };
            if let Ok(text) = serde_json::from_str::<String>(&line)
                && let Ok(mut injected) = INJECTED.lock()
            {
                injected.push(text);
            }
        }
    });
    Ok(task)
}

/// What the human steered the run with, for the fold note.
fn steered() -> String {
    let injected = INJECTED.lock().map(|v| v.clone()).unwrap_or_default();
    if injected.is_empty() {
        String::new()
    } else {
        format!(" (steered: {})", injected.join("; "))
    }
}

fn main() -> ExitCode {
    // The runtime probe (#818) reads `<cli> --version`, as it does for the real CLIs.
    // `ESCUREL_ECHO_VERSION_FILE` lets a test change the answer under a live runner.
    if std::env::args().nth(1).as_deref() == Some("--version") {
        let version = std::env::var("ESCUREL_ECHO_VERSION_FILE")
            .ok()
            .and_then(|p| std::fs::read_to_string(p).ok())
            .map(|v| v.trim().to_owned())
            .filter(|v| !v.is_empty())
            .unwrap_or_else(|| env!("CARGO_PKG_VERSION").to_owned());
        println!("escurel-echo-harness {version}");
        return ExitCode::SUCCESS;
    }
    // Read the packaged task from stdin.
    let read = if std::env::var_os(ECHO_STDIN_TURNS_ENV).is_some() {
        read_conversation()
    } else {
        let mut buf = String::new();
        std::io::stdin().read_to_string(&mut buf).map(|_| buf)
    };
    let buf = match read {
        Ok(buf) => buf,
        Err(e) => {
            eprintln!("echo-harness: could not read task from stdin: {e}");
            return ExitCode::FAILURE;
        }
    };
    let task: HarnessTask = match serde_json::from_str(&buf) {
        Ok(task) => task,
        Err(e) => {
            eprintln!("echo-harness: malformed task on stdin: {e}");
            return ExitCode::FAILURE;
        }
    };

    if let Err(e) = print_scripted_transcript(&task) {
        eprintln!("echo-harness: {e}");
        return ExitCode::FAILURE;
    }
    let result = run(&task);
    match &result {
        Ok(outcome) => transcribe(&task.token, "message", None, None, &outcome.summary),
        Err(e) => transcribe(&task.token, "error", None, None, e),
    }
    match result {
        Ok(outcome) => match serde_json::to_string(&outcome) {
            // The outcome is the LAST line: the adapter reads it there.
            Ok(s) => {
                println!("{s}");
                ExitCode::SUCCESS
            }
            Err(e) => {
                eprintln!("echo-harness: could not serialize outcome: {e}");
                ExitCode::FAILURE
            }
        },
        Err(e) => {
            eprintln!("echo-harness: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Test knob (#822): with [`ECHO_TRANSCRIPT_ENV`] naming a JSONL file,
/// print each of its lines to stdout first — the stream the adapter builds
/// the run's transcript from. `{token}` in a line becomes this run's bearer,
/// so a test can prove the transcript never carries it.
fn print_scripted_transcript(task: &HarnessTask) -> Result<(), String> {
    let Some(path) = std::env::var_os(ECHO_TRANSCRIPT_ENV) else {
        return Ok(());
    };
    let script = std::fs::read_to_string(&path)
        .map_err(|e| format!("could not read {ECHO_TRANSCRIPT_ENV} {path:?}: {e}"))?;
    for line in script.lines().filter(|l| !l.trim().is_empty()) {
        println!("{}", line.replace("{token}", &task.token));
    }
    Ok(())
}

/// The most text one transcript line carries.
const TRANSCRIPT_TEXT_CHARS: usize = 2000;

/// Print one step of the run as a `{"transcript": …}` line, which the adapter
/// turns into the run's stored transcript. A scripted run
/// ([`ECHO_TRANSCRIPT_ENV`]) prints its script and nothing else.
fn transcribe(token: &str, kind: &str, name: Option<&str>, args: Option<&Value>, text: &str) {
    if std::env::var_os(ECHO_TRANSCRIPT_ENV).is_some() {
        return;
    }
    println!("{}", transcript_line(token, kind, name, args, text));
}

fn transcript_line(
    token: &str,
    kind: &str,
    name: Option<&str>,
    args: Option<&Value>,
    text: &str,
) -> String {
    let text: String = scrub(text, &[token])
        .chars()
        .take(TRANSCRIPT_TEXT_CHARS)
        .collect();
    let mut entry = json!({ "kind": kind, "text": text });
    if let Some(name) = name {
        entry["name"] = json!(name);
    }
    if let Some(args) = args {
        entry["args"] = args.clone();
    }
    // Once more over the whole line, for the arguments.
    scrub(&json!({ "transcript": entry }).to_string(), &[token])
}

/// A blocking MCP-over-HTTP tool call against the packaged endpoint.
struct Mcp {
    endpoint: String,
    token: String,
    http: reqwest::blocking::Client,
}

impl Mcp {
    fn new(endpoint: &str, token: &str) -> Self {
        Self {
            endpoint: endpoint.to_owned(),
            token: token.to_owned(),
            http: reqwest::blocking::Client::new(),
        }
    }

    /// Call one tool, returning its `result` object (or a flattened error).
    fn call(&self, name: &str, args: Value) -> Result<Value, String> {
        transcribe(&self.token, "tool_call", Some(name), Some(&args), "");
        let result = self.request(name, args);
        match &result {
            Ok(v) => transcribe(&self.token, "tool_result", Some(name), None, &v.to_string()),
            Err(e) => transcribe(&self.token, "error", Some(name), None, e),
        }
        result
    }

    fn request(&self, name: &str, args: Value) -> Result<Value, String> {
        let resp = self
            .http
            .post(&self.endpoint)
            .header("authorization", format!("Bearer {}", self.token))
            .json(&json!({
                "jsonrpc": "2.0",
                "id": 1,
                "method": "tools/call",
                "params": { "name": name, "arguments": args },
            }))
            .send()
            .map_err(|e| format!("/mcp {name} transport error: {e}"))?;
        let status = resp.status();
        let body: Value = resp
            .json()
            .map_err(|e| format!("/mcp {name} bad JSON (http {status}): {e}"))?;
        if let Some(err) = body.get("error") {
            return Err(format!("/mcp {name} tool error: {err}"));
        }
        let result = body.get("result").cloned().unwrap_or(Value::Null);
        // The gateway MCP-shapes a `tools/call` result into a `CallToolResult`
        // (content, the structured payload, isError). Open it through the ONE shared reader so a
        // REFUSED call (`isError`, `ok: false`) is an error here, never a payload the fold below
        // would read `events` / `body` / `frontmatter` out of as if it had succeeded.
        escurel_types::call_result::unwrap_call_result(result)
            .map_err(|refusal| format!("/mcp {name} refused: {refusal}"))
    }
}

/// Reconstruct a YAML frontmatter block (`---\n…\n---\n`) from the JSON
/// object `expand` returned. `update_page` requires the full markdown
/// (frontmatter + body); `expand` hands them apart, so the harness re-emits
/// the frontmatter. Scalar values are emitted as-is; the instance pages the
/// echo harness folds into carry only scalar frontmatter (`type`, `id`,
/// `skill`). A missing/empty object yields an empty string (the page then has
/// no frontmatter — and `update_page` will reject it, surfacing as a failed
/// run rather than silent corruption).
fn render_frontmatter(value: Option<&Value>) -> String {
    let Some(obj) = value.and_then(Value::as_object) else {
        return String::new();
    };
    if obj.is_empty() {
        return String::new();
    }
    let mut out = String::from("---\n");
    for (key, val) in obj {
        let rendered = match val {
            Value::String(s) => {
                if needs_yaml_quoting(s) {
                    yaml_quote(s)
                } else {
                    s.clone()
                }
            }
            Value::Bool(b) => b.to_string(),
            Value::Number(n) => n.to_string(),
            Value::Null => String::new(),
            // Nested structures are out of scope for the echo harness; emit
            // their compact JSON so the value at least round-trips.
            other => other.to_string(),
        };
        out.push_str(&format!("{key}: {rendered}\n"));
    }
    out.push_str("---\n");
    out
}

/// Whether a string frontmatter value must be double-quoted so YAML parsers
/// and Escurel's `frontmatter_wikilink_unquoted` lint preserve it as a string.
fn needs_yaml_quoting(s: &str) -> bool {
    if s.is_empty() || s.starts_with(char::is_whitespace) || s.ends_with(char::is_whitespace) {
        return true;
    }
    if s.contains("[[") || s.contains("]]") || s.contains(": ") || s.contains(" #") {
        return true;
    }
    if s.chars().any(|c| {
        matches!(
            c,
            '\n' | '\r'
                | '\t'
                | '"'
                | '\\'
                | '{'
                | '}'
                | '['
                | ']'
                | ','
                | '&'
                | '*'
                | '!'
                | '|'
                | '>'
                | '\''
                | '%'
                | '@'
                | '`'
        )
    }) {
        return true;
    }
    if s.starts_with(['-', '?', ':']) {
        return true;
    }
    if matches!(
        s.to_ascii_lowercase().as_str(),
        "true" | "false" | "null" | "~" | "yes" | "no" | "on" | "off"
    ) {
        return true;
    }
    s.parse::<f64>().is_ok()
}

/// The page's frontmatter without the row's source columns: for a `rows` instance, `expand` merges
/// the row's projected columns (`backend_projection.source`) over the linked markdown's frontmatter,
/// and only the markdown side may be written. Any other page is returned unchanged.
fn without_source_columns(expanded: &Value) -> Option<Value> {
    let mut fm = expanded.get("frontmatter")?.clone();
    let projection = expanded
        .get("backend_projection")
        .cloned()
        .unwrap_or(Value::Null);
    if projection.get("instances").and_then(Value::as_str) == Some("rows")
        && let (Some(map), Some(source)) = (
            fm.as_object_mut(),
            projection.get("source").and_then(Value::as_object),
        )
    {
        for key in source.keys() {
            map.remove(key);
        }
    }
    Some(fm)
}

/// Upsert a scalar `key: value` into a rendered frontmatter block
/// (`---\n…\n---\n`). Replaces the line if the key is already present,
/// otherwise inserts it just before the closing `---`. A block with no
/// closing fence (or an empty string) is returned unchanged — the caller only
/// stamps blocks it just rendered, which always have the fence.
fn stamp_frontmatter(frontmatter: &str, key: &str, value: &str) -> String {
    let line = format!("{key}: {value}");
    let mut lines: Vec<String> = frontmatter.lines().map(str::to_owned).collect();
    if let Some(existing) = lines
        .iter_mut()
        .find(|l| l.trim_start().starts_with(&format!("{key}:")))
    {
        *existing = line;
        return format!("{}\n", lines.join("\n"));
    }
    // Insert before the closing fence (the last `---`).
    if let Some(close) = lines.iter().rposition(|l| l.trim_end() == "---") {
        lines.insert(close, line);
        return format!("{}\n", lines.join("\n"));
    }
    frontmatter.to_owned()
}

/// The coordinates a barrier (`verify`) step must stamp into the
/// `verify-vote` instance it produces, recovered from the step event's
/// `provenance.workflow` (`§3.5`). The barrier tally counts `COUNT(DISTINCT
/// vote_index)` grouped by `claim`, so a harness that omits these collapses
/// every skeptic onto one slot and wedges the barrier open forever.
struct VoteStamp {
    /// The element the vote is about — `provenance.workflow.over`, the
    /// upstream instance page id this skeptic reviews. The barrier groups on
    /// its [`element_slug`], not the raw page id (see `derive_instance_frontmatter`).
    over: String,
    /// The distinct skeptic slot — `provenance.workflow.vote_index`.
    vote_index: u64,
    /// The run board this vote belongs to — `provenance.workflow.run` (scopes
    /// the operator verify-tally inspection query).
    run: String,
}

/// Read a [`VoteStamp`] out of an inbox event's `provenance.workflow`, but
/// only for a **barrier** step — one carrying a `vote_index`. A non-barrier
/// step (no `vote_index`) yields `None`, leaving its produced instance's
/// minimal frontmatter untouched.
fn vote_stamp(event: &Value) -> Option<VoteStamp> {
    let wf = event.get("provenance")?.get("workflow")?;
    let vote_index = wf.get("vote_index")?.as_u64()?;
    Some(VoteStamp {
        over: wf
            .get("over")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
        vote_index,
        run: wf
            .get("run")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned(),
    })
}

/// The barrier's `claim` grouping key for an upstream page id — its last path
/// segment sans `.md`. Mirrors `escurel_runner_workflow::reduce::element_slug`
/// (and the Gemini runner's `element_slug`), so an echo-authored vote's
/// `claim` matches exactly what the reducer's tally compares against.
fn element_slug(page_id: &str) -> String {
    let seg = page_id.rsplit('/').next().unwrap_or(page_id);
    seg.strip_suffix(".md").unwrap_or(seg).to_owned()
}

/// Emit a YAML value double-quoted (escaping `"` and `\`), so a page-id ref
/// carrying no YAML-special quoting still round-trips as a plain scalar.
fn yaml_quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

/// Derive minimal instance frontmatter from a
/// `markdown/instances/<skill>/<id>.md` page id, so a missing target can be
/// *created* rather than rejected. Returns `None` when the path is not an
/// instance path (leaving the existing "no frontmatter → update_page
/// rejects" behaviour for a genuinely malformed target).
///
/// When `vote` is set (a barrier `verify` step), the vote coordinates the
/// tally reads are stamped alongside the type fields — `claim`, `vote_index`,
/// a non-refuting `verdict: valid` (the echo harness is a deterministic
/// stand-in, never a real skeptic), and the `workflow_run` scope.
fn derive_instance_frontmatter(page_id: &str, vote: Option<&VoteStamp>) -> Option<String> {
    let rest = page_id.strip_prefix("markdown/instances/")?;
    let (skill, file) = rest.split_once('/')?;
    let id = file.strip_suffix(".md").unwrap_or(file);
    if skill.is_empty() || id.is_empty() {
        return None;
    }
    let mut fm = format!("---\nkind: instance\nskill: {skill}\nid: {id}\n");
    if let Some(v) = vote {
        // `claim` is the upstream item's slug (the tally's grouping key), or
        // the vote's own id when no `over` was routed — mirrors the Gemini
        // runner's `claim = element_slug(over) if over else inst_id`.
        let claim = if v.over.is_empty() {
            id.to_owned()
        } else {
            element_slug(&v.over)
        };
        fm.push_str(&format!("claim: {}\n", yaml_quote(&claim)));
        fm.push_str(&format!("vote_index: {}\n", v.vote_index));
        fm.push_str("verdict: valid\n");
        if !v.run.is_empty() {
            fm.push_str(&format!("workflow_run: {}\n", yaml_quote(&v.run)));
        }
    }
    fm.push_str("---\n");
    Some(fm)
}

/// The id of the event this run was triggered for: the `event_id:` line the packager renders at the
/// start of the task input (under "## Triggering event"). `None` when the input names none.
fn trigger_event_id(input: &str) -> Option<&str> {
    input
        .lines()
        .find_map(|l| l.strip_prefix("event_id: "))
        .map(str::trim)
        .filter(|id| !id.is_empty())
}

/// The inbox event to fold. When the run names its trigger, THAT event (and nothing else: if it is
/// no longer in the inbox, or has no target instance, there is nothing to fold). Only a task that
/// names none falls back to the oldest event that has a target.
///
/// The fallback used to be the only rule, and it made a run fold whatever sat longest in the inbox:
/// an event waiting on a human's promotion, a plan's event, a dead-lettered one. A run started for a
/// NEWER event then either did nothing for its own (a clean no-op) or tried to draft on a page that
/// already held an open draft and dead-lettered.
fn pick_event<'a>(events: &'a [Value], trigger: Option<&str>) -> Option<&'a Value> {
    let has_target = |e: &&Value| {
        e.get("instance_page_id")
            .and_then(Value::as_str)
            .is_some_and(|s| !s.is_empty())
    };
    match trigger {
        Some(id) => events
            .iter()
            .find(|e| e.get("event_id").and_then(Value::as_str) == Some(id))
            .filter(|e| has_target(e)),
        // list_inbox returns newest-first, so `rev` is oldest-first.
        None => events.iter().rev().find(has_target),
    }
}

/// The last path segment of an instance page id, sans `.md` and any `<skill>__` prefix.
fn instance_id(page_id: &str) -> String {
    let file = page_id.rsplit('/').next().unwrap_or(page_id);
    let file = file.strip_suffix(".md").unwrap_or(file);
    file.split_once("__").map_or(file, |(_, id)| id).to_owned()
}

/// The supplier-risk analysis for a signal, worked out from the gateway's own data: the supplier
/// (by vendor number) and the customer orders whose items use the signal's material. Best effort:
/// any lookup that fails or finds nothing means NO analysis, and the fold still happens.
fn analyse(mcp: &Mcp, event: &Value, event_id: &str) -> Option<analysis::Built> {
    let title = event
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let body = event
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or_default();
    let signal = analysis::parse_signal(title, body)?;
    let material = signal.material.clone()?;
    let suppliers = mcp
        .call(
            "list_instances",
            json!({ "skill_id": "supplier", "frontmatter_key": "vendor", "frontmatter_value": signal.vendor }),
        )
        .ok()?;
    let sup = suppliers
        .get("instances")
        .or_else(|| suppliers.get("items"))?
        .as_array()?
        .first()?;
    let supplier = analysis::Supplier {
        id: instance_id(sup.get("page_id")?.as_str()?),
        name: sup
            .get("frontmatter")
            .and_then(|f| f.get("name"))
            .and_then(Value::as_str)
            .unwrap_or("supplier")
            .to_owned(),
        vendor: signal.vendor.clone(),
    };
    let orders = mcp
        .call("list_instances", json!({ "skill_id": "customer-order" }))
        .ok()?;
    let mut lines = Vec::new();
    for o in orders
        .get("instances")
        .or_else(|| orders.get("items"))?
        .as_array()?
    {
        let page = o.get("page_id")?.as_str()?;
        let fm = o.get("frontmatter");
        let text = |k: &str, d: &str| {
            fm.and_then(|f| f.get(k))
                .and_then(Value::as_str)
                .unwrap_or(d)
                .to_owned()
        };
        let expanded = mcp.call("expand", json!({ "page_id": page })).ok()?;
        let order_body = expanded
            .get("body")
            .and_then(Value::as_str)
            .unwrap_or_default();
        lines.extend(analysis::order_lines(
            &instance_id(page),
            &text("sold_to_name", "customer"),
            &text("currency", "EUR"),
            order_body,
            &material,
        ));
    }
    lines.sort_by(|a, b| a.order_id.cmp(&b.order_id));
    if lines.is_empty() {
        return None;
    }
    // A human id: supplier and day, with a counter when that day already has an analysis.
    // An id is also TAKEN while an earlier analysis is still an open DRAFT (no stored page holds it
    // yet): two runs for one supplier on one day must not both claim it, or the second dead-letters on
    // "a draft is already open for this page".
    let drafted: Vec<String> = mcp
        .call("list_drafts", json!({}))
        .ok()
        .and_then(|d| d.get("drafts").and_then(Value::as_array).cloned())
        .unwrap_or_default()
        .iter()
        .filter(|d| d.get("status").and_then(Value::as_str) == Some("open"))
        .filter_map(|d| {
            d.get("target_page_id")
                .and_then(Value::as_str)
                .map(str::to_owned)
        })
        .collect();
    let id = analysis::analysis_id(&supplier.id, event_id, |candidate| {
        let page = format!("markdown/instances/supplier-risk-analysis__{candidate}.md");
        drafted.contains(&page)
            || mcp
                .call("expand", json!({ "page_id": page }))
                .ok()
                .is_some_and(|r| r.get("page").is_some_and(|p| !p.is_null()))
    });
    Some(analysis::build_analysis(
        &supplier, &signal, &lines, event_id, &id, title,
    ))
}

/// The text of the first `<untrusted kind="{kind}" …>` block in a chat input.
fn untrusted_block<'a>(input: &'a str, kind: &str) -> Option<&'a str> {
    let open = format!("<untrusted kind=\"{kind}\"");
    let start = input.find(&open)?;
    let body = input[start..].split_once(">\n")?.1;
    body.split_once("\n</untrusted>").map(|(text, _)| text)
}

/// A chat-mode run (governed chat agent): answer `echo: <the question>`, and
/// name the focus pages the run was shown, so a test can see what the asker's
/// token let it read. Never writes — the runner appends the reply.
///
/// Test knobs: `ESCUREL_ECHO_SLEEP_MS` idles first (so a cancel can land
/// mid-run) unless `ESCUREL_ECHO_SLEEP_SKILL` narrows the idle to another
/// label; `ESCUREL_ECHO_FAIL_CHAT` fails every chat run; `ESCUREL_ECHO_CHAT_DRAFT`
/// (or a question starting `propose:`) proposes a change to the bound page as a
/// draft, the way a real agent is told to; a question `read: <page_id>` names
/// the run's subject and whether its token reads that page.
fn run_chat(task: &HarnessTask, question: &str) -> Result<HarnessOutcome, String> {
    if let Some(ms) = std::env::var("ESCUREL_ECHO_SLEEP_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|ms| *ms > 0)
        && std::env::var("ESCUREL_ECHO_SLEEP_SKILL").is_err()
    {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
    if std::env::var("ESCUREL_ECHO_FAIL_CHAT").is_ok_and(|v| !v.is_empty()) {
        return Err("echo: injected chat failure (ESCUREL_ECHO_FAIL_CHAT)".to_owned());
    }
    let mcp = Mcp::new(&task.mcp_endpoint, &task.token);
    let mut tool_calls = 0u32;
    if task.allowed_tools.iter().any(|t| t == "report_progress") {
        let _ = mcp.call(
            "report_progress",
            json!({ "plan": [{ "step": "answer the question", "status": "completed" }],
                    "current": "answer the question" }),
        );
        tool_calls += 1;
    }
    let focus: Vec<&str> = task
        .input
        .match_indices("<untrusted kind=\"focus\" page_id=\"")
        .filter_map(|(i, m)| task.input[i + m.len()..].split('"').next())
        .collect();
    let mut reply = format!("echo: {question}");
    // `read: <page_id>` reports who the run is and whether its token reads the page, so a test can
    // see the authority a chat run was handed (a bridge turn's directory groups, #830).
    if let Some(page) = question.trim().strip_prefix("read:").map(str::trim) {
        let who = mcp.call("whoami", json!({}))?;
        let readable = mcp
            .call("expand", json!({ "page_id": page }))
            .is_ok_and(|r| r["page"].is_object());
        tool_calls += 2;
        reply.push_str(&format!(
            "\n\nas {}: read {page} {}",
            who["subject"].as_str().unwrap_or("?"),
            if readable { "ok" } else { "refused" }
        ));
    }
    if !focus.is_empty() {
        reply.push_str(&format!("\n\nfocus: {}", focus.join(", ")));
    }
    // A question starting `propose:` drafts too, so a UI test can ask for a draft on a stack it
    // does not configure.
    if (std::env::var("ESCUREL_ECHO_CHAT_DRAFT").is_ok_and(|v| !v.is_empty())
        || question.trim_start().starts_with("propose:"))
        && task.allowed_tools.iter().any(|t| t == "create_draft")
        && let Some(page) = task
            .input
            .split_once("<untrusted kind=\"bound\" page_id=\"")
            .and_then(|(_, rest)| rest.split('"').next())
    {
        let read = mcp.call("expand", json!({ "page_id": page, "raw": true }))?;
        let content = read["content"].as_str().unwrap_or_default();
        let drafted = mcp.call(
            "create_draft",
            json!({ "target_page_id": page,
                    "content": format!("{}\n- {question}\n", content.trim_end()),
                    "base_sha256": read["content_sha256"].as_str().unwrap_or_default() }),
        )?;
        tool_calls += 2;
        if drafted.get("ok").and_then(Value::as_bool) != Some(true) {
            return Err(format!("echo: create_draft refused: {drafted}"));
        }
        reply.push_str("\n\nA draft is waiting for your review.");
    }
    Ok(HarnessOutcome {
        reply: Some(reply),
        result_ref: None,
        usage: knob_usage(),
        ok: true,
        status: HarnessStatus::Ok,
        summary: "answered the chat turn".to_owned(),
        tool_calls,
        produced_instance: None,
    })
}

/// Perform the deterministic fold; returns the structured outcome.
fn run(task: &HarnessTask) -> Result<HarnessOutcome, String> {
    if let Some(question) = untrusted_block(&task.input, "question") {
        return run_chat(task, question);
    }
    let mcp = Mcp::new(&task.mcp_endpoint, &task.token);
    let mut tool_calls = 0u32;

    // 1. Read the inbox; take the oldest unprocessed event that carries a
    //    target instance (the packaged trigger pre-flagged it).
    let inbox = mcp.call("list_inbox", json!({}))?;
    tool_calls += 1;
    let events = inbox
        .get("events")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let target = pick_event(&events, trigger_event_id(&task.input));
    let event = match target {
        Some(e) => e,
        None => {
            // Nothing to fold — a clean no-op pass.
            return Ok(HarnessOutcome {
                reply: None,
                result_ref: None,
                usage: None,
                ok: true,
                status: HarnessStatus::Ok,
                summary: "no unassigned inbox event with a target instance".to_owned(),
                tool_calls,
                produced_instance: None,
            });
        }
    };
    let event_id = event
        .get("event_id")
        .and_then(Value::as_str)
        .ok_or("inbox event missing event_id")?
        .to_owned();
    let instance_page_id = event
        .get("instance_page_id")
        .and_then(Value::as_str)
        .unwrap()
        .to_owned();
    let title = event
        .get("title")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    // Test-only idle (workbench backend P2-3a): `ESCUREL_ECHO_SLEEP_MS`
    // holds the harness before it acts, so a test can cancel a run that is
    // genuinely in flight. Off unless set.
    // `ESCUREL_ECHO_SLEEP_SKILL` narrows the idle to one label's runs;
    // `ESCUREL_ECHO_SLEEP_ONCE` (a path) to the first attempt that creates
    // the file, so a test can time out one attempt and let the retry finish.
    if let Some(ms) = std::env::var("ESCUREL_ECHO_SLEEP_MS")
        .ok()
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|ms| *ms > 0)
        && std::env::var("ESCUREL_ECHO_SLEEP_SKILL").map_or(true, |only| {
            event.get("label_skill").and_then(Value::as_str) == Some(only.as_str())
        })
        && std::env::var("ESCUREL_ECHO_SLEEP_ONCE").map_or(true, |marker| {
            std::fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(marker)
                .is_ok()
        })
    {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
    // Test-only failure injection (async-ops Phase 0.3 DoD): when
    // `ESCUREL_ECHO_FAIL_SKILL` matches this event's `label_skill`, fail
    // deterministically. The run then exhausts its retries and dead-letters —
    // the terminal a failing workflow step must propagate to its parent
    // operation. Off unless the env var is set, so production is unaffected.
    if let Ok(fail_skill) = std::env::var("ESCUREL_ECHO_FAIL_SKILL") {
        let label = event
            .get("label_skill")
            .and_then(Value::as_str)
            .unwrap_or_default();
        if !fail_skill.is_empty() && label == fail_skill {
            return Err(format!(
                "echo: injected failure for label_skill `{label}` (ESCUREL_ECHO_FAIL_SKILL)"
            ));
        }
    }
    // A workflow step carries a `provenance.workflow` block. For those, the
    // harness stamps `source_event: <event_id>` on the instance it writes — the
    // freshness/provenance field (compile-first-wiki G3) and, for a durable
    // `writes: existing` weave, the reducer's completion signal (a durable page
    // already exists, so the reducer detects the weave landed by this stamp).
    // A real agent stamps the same field; the echo does it deterministically.
    let workflow = event.get("provenance").and_then(|p| p.get("workflow"));
    let is_workflow_step = workflow.is_some_and(|w| w.is_object());

    // The `lint` workflow's scan step (compile-first-wiki G2): perform a real,
    // deterministic structural health pass over the pages named by the run
    // board and record each finding as an `issue` — reading the scanned pages
    // only, never rewriting them. A semantic LLM harness would additionally
    // find nuanced contradictions; the echo does the structural tier.
    let wf_skill = workflow
        .and_then(|w| w.get("wf_skill"))
        .and_then(Value::as_str)
        .unwrap_or_default();
    // Route only the lint *scan step* (which targets an `issue` page) here; the
    // lint *invocation* (which targets the run board) folds normally so the
    // reducer then emits the scan step.
    if wf_skill == "lint" && instance_page_id.starts_with("markdown/instances/issue/") {
        let run = workflow
            .and_then(|w| w.get("run"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        return lint_scan(&mcp, &event_id, &instance_page_id, &run, tool_calls);
    }
    // The `curate` workflow's curate step regenerates the by-category index
    // (compile-first-wiki G3) — a pure function of the corpus.
    if wf_skill == "curate" && instance_page_id.starts_with("markdown/instances/index/") {
        let run = workflow
            .and_then(|w| w.get("run"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let at = event
            .get("at")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map_or_else(now_rfc3339, str::to_owned);
        return curate_index(&mcp, &event_id, &instance_page_id, &run, &at, tool_calls);
    }
    // The `eval` workflow (compile-first-wiki G4): the `score` step (targets an
    // eval-result) checks one task; the `apply` step (a durable-target weave,
    // targets the implicated page/skill) merges the fix.
    if wf_skill == "eval" && instance_page_id.starts_with("markdown/instances/eval-result/") {
        let task_page = workflow
            .and_then(|w| w.get("over"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        return eval_score(&mcp, &event_id, &instance_page_id, &task_page, tool_calls);
    }
    if wf_skill == "eval" && !instance_page_id.contains("/workflow-run/") {
        let run = workflow
            .and_then(|w| w.get("run"))
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let at = now_rfc3339();
        return improve_apply(&mcp, &event_id, &instance_page_id, &run, &at, tool_calls);
    }

    // 2. Read the instance's current state so we append rather than clobber.
    //    `expand` splits the page into a `frontmatter` object + a `body`;
    //    `update_page` needs the full markdown (frontmatter block + body), so
    //    we reconstruct it.
    let expanded = mcp.call("expand", json!({ "page_id": instance_page_id }))?;
    tool_calls += 1;
    let current_body = expanded
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    // An existing instance's frontmatter is folded verbatim; a MISSING target
    // (empty frontmatter) is *created* with minimal frontmatter derived from
    // its `markdown/instances/<skill>/<id>.md` path. This lets the echo
    // harness stand in for a phase that produces a fresh typed instance (a
    // dynamic-workflow step), not only one that appends to an existing page.
    // A ROW instance (`instances: rows`) reads as the row's source columns MERGED with its linked
    // markdown's own frontmatter. The write goes to the markdown side only, so the source columns are
    // dropped before the page is written back (the gateway refuses a write that carries one).
    let writable_frontmatter = without_source_columns(&expanded);
    let mut frontmatter = render_frontmatter(writable_frontmatter.as_ref());
    if frontmatter.is_empty() {
        // A missing target is *created*. If the driving step is a barrier
        // vote, stamp the tally's coordinates (`§3.5`) so distinct skeptics
        // count as distinct votes rather than collapsing onto one slot.
        let stamp = vote_stamp(event);
        frontmatter =
            derive_instance_frontmatter(&instance_page_id, stamp.as_ref()).ok_or_else(|| {
                format!("target {instance_page_id} is missing and is not an instance path")
            })?;
    }
    if is_workflow_step {
        frontmatter = stamp_frontmatter(&frontmatter, "source_event", &event_id);
        // Freshness (compile-first-wiki G3): stamp when this fact was last
        // (re-)verified. Reducer-emitted step events carry no `at`, so fall back
        // to now (RFC 3339, so lint's lexical staleness compare works). Lint's
        // `stale` check reads this field.
        let verified_at = event
            .get("at")
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map_or_else(now_rfc3339, str::to_owned);
        frontmatter = stamp_frontmatter(&frontmatter, "last_verified", &verified_at);
    }

    // A PLANNING packaging (workbench backend P2-5b — the tool list carries
    // neither `update_page` nor `create_draft`) reports a plan and stops:
    // nothing is written, nothing assigned, and the run ends `planned`.
    let allowed = |t: &str| task.allowed_tools.iter().any(|x| x == t);
    if !allowed("update_page") && !allowed("create_draft") {
        if allowed("report_progress") {
            let _ = mcp.call(
                "report_progress",
                json!({
                    "plan": [
                        { "step": "read the target page", "status": "pending" },
                        { "step": format!("fold event {event_id} into {instance_page_id}"), "status": "pending" },
                        { "step": "mark the event processed", "status": "pending" }
                    ],
                }),
            );
            tool_calls += 1;
        }
        return Ok(HarnessOutcome {
            reply: None,
            result_ref: knob_result_ref(),
            usage: None,
            ok: true,
            status: HarnessStatus::Ok,
            summary: format!(
                "planned the fold of event {event_id} into {instance_page_id}; nothing written"
            ),
            tool_calls,
            produced_instance: None,
        });
    }

    // 3. Append a short event note and write the full page back. An
    //    approved plan in the input (P2-5b) is acknowledged in the note by
    //    its first step, so a test can see the plan reached the harness.
    let approved_step = task
        .input
        .split_once("## Approved plan")
        .and_then(|(_, rest)| rest.lines().find(|l| l.starts_with("- ")))
        .map(|l| l.trim_start_matches("- ").to_owned());
    // A supplier-risk run under review also persists its ANALYSIS as an instance of its own, in the
    // same changeset as the fold, and the fold's note links to it.
    let reviewing = task.allowed_tools.iter().any(|t| t == "create_draft")
        && !task.allowed_tools.iter().any(|t| t == "update_page");
    let analysis = if reviewing && instance_page_id.contains("customer-order") {
        analyse(&mcp, event, &event_id)
    } else {
        None
    };
    let link = analysis
        .as_ref()
        .map(|a| format!(" — analysis [[supplier-risk-analysis::{}]]", a.id))
        .unwrap_or_default();
    let steer = steered();
    let note = match approved_step {
        Some(step) => format!(
            "\n- folded event `{event_id}`: {title} (per approved plan: {step}){steer}{link}\n"
        ),
        None => format!("\n- folded event `{event_id}`: {title}{steer}{link}\n"),
    };
    let new_body = format!("{}{}", current_body.trim_end_matches('\n'), note);
    let new_content = format!("{frontmatter}{new_body}");

    // A REVIEW packaging (`autonomy: review` — the tool list says so: it
    // carries `create_draft` and no `update_page`) holds the write for a
    // human instead of landing it. The echo then does what a real agent is
    // told to: report its plan, draft against the head it read, and stop —
    // no `assign_event`, because nothing has landed (workbench backend P1,
    // PR11). `report_progress` is best-effort here as it is for every
    // agent: a static-bearer runner's token cannot report, and the gateway
    // says so without the run being any worse for it.
    if task.allowed_tools.iter().any(|t| t == "create_draft")
        && !task.allowed_tools.iter().any(|t| t == "update_page")
    {
        if task.allowed_tools.iter().any(|t| t == "report_progress") {
            let _ = mcp.call(
                "report_progress",
                json!({
                    "plan": [
                        { "step": "read the target page", "status": "completed" },
                        { "step": "draft the fold for review", "status": "in_progress" }
                    ],
                    "current": "draft the fold for review",
                }),
            );
            tool_calls += 1;
        }
        let base_sha256 = expanded
            .get("content_sha256")
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned();
        let mut args = json!({
            "target_page_id": instance_page_id,
            "content": new_content,
            "event_id": event_id,
            "new_changeset": true,
        });
        if !base_sha256.is_empty() {
            args["base_sha256"] = json!(base_sha256);
        }
        let drafted = mcp.call("create_draft", args)?;
        tool_calls += 1;
        if drafted.get("ok").and_then(Value::as_bool) != Some(true) {
            return Err(format!("echo: create_draft refused: {drafted}"));
        }
        let draft_id = drafted["draft"]["draft_id"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        // The analysis joins the fold's changeset, so one promotion publishes both.
        if let (Some(a), Some(changeset)) = (&analysis, drafted["draft"]["changeset_id"].as_str()) {
            let second = mcp.call(
                "create_draft",
                json!({
                    "target_page_id": a.page_id,
                    "content": a.content,
                    "event_id": event_id,
                    "changeset_id": changeset,
                }),
            )?;
            tool_calls += 1;
            if second.get("ok").and_then(Value::as_bool) != Some(true) {
                return Err(format!(
                    "echo: create_draft refused for the analysis: {second}"
                ));
            }
        }
        return Ok(HarnessOutcome {
            reply: None,
            result_ref: knob_result_ref(),
            usage: None,
            ok: true,
            status: HarnessStatus::Ok,
            summary: format!(
                "drafted the fold of event {event_id} for {instance_page_id} (draft {draft_id}); \
                 awaiting a human"
            ),
            tool_calls,
            produced_instance: Some(instance_page_id),
        });
    }

    let updated = mcp.call(
        "update_page",
        json!({ "page_id": instance_page_id, "content": new_content }),
    )?;
    tool_calls += 1;
    // A write the gateway refused (`ok: false` — a write-ACL denial, a
    // validation error) is not a fold: stop here rather than mark the event
    // processed on a page that did not change, as a real agent would.
    if updated.get("ok").is_some_and(|ok| ok == false) {
        return Err(format!(
            "echo: update_page refused for {instance_page_id}: {}",
            updated.get("issues").cloned().unwrap_or_default()
        ));
    }
    // A write the gateway HELD (`held_for_review`: the skill's autonomy changed under the run, or the
    // page configures agents) did not land: `ok` is true but nothing moved. Marking the event processed
    // would tell the inbox it was folded when it is waiting for a person; report it as drafted and stop,
    // as the review path above does.
    if let Some(draft_id) = held_draft(&updated) {
        return Ok(HarnessOutcome {
            reply: None,
            result_ref: knob_result_ref(),
            usage: None,
            ok: true,
            status: HarnessStatus::Ok,
            summary: format!(
                "the gateway held the fold of event {event_id} for {instance_page_id} \
                 (draft {draft_id}); awaiting a human"
            ),
            tool_calls,
            produced_instance: Some(instance_page_id),
        });
    }
    let new_version = updated
        .get("new_version")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();

    // 4. Mark the event processed + bound to the instance. Test-only knob
    //    `ESCUREL_ECHO_SKIP_ASSIGN=1`: leave it out, as an LLM harness that
    //    "forgets" the completion step does, so the runner's own filing
    //    (`assign_confirmed_write`) is what lands it.
    if std::env::var("ESCUREL_ECHO_SKIP_ASSIGN").as_deref() != Ok("1") {
        mcp.call(
            "assign_event",
            json!({ "event_id": event_id, "instance_page_id": instance_page_id }),
        )?;
        tool_calls += 1;
    }

    Ok(HarnessOutcome {
        reply: None,
        result_ref: knob_result_ref(),
        usage: knob_usage(),
        ok: true,
        status: HarnessStatus::Ok,
        summary: format!(
            "folded event {event_id} into {instance_page_id} (new_version {new_version})"
        ),
        tool_calls,
        produced_instance: Some(instance_page_id),
    })
}

/// The draft an `update_page` answer says it was HELD in (`held_for_review: true`), `None` when the
/// write landed.
fn held_draft(updated: &Value) -> Option<String> {
    (updated.get("held_for_review") == Some(&json!(true))).then(|| {
        updated["draft"]["draft_id"]
            .as_str()
            .unwrap_or_default()
            .to_owned()
    })
}

/// Test-only knob: when `ESCUREL_ECHO_RESULT_REF` names a scenario id, the echo
/// harness reports a `ScenarioParquet` result_ref on its write outcome. This lets
/// the async-ops Phase-4 producing-side threading (harness outcome → confirmed
/// effect → terminal status event → `get_operation`) be exercised end to end
/// without a real scenario producer. Unset (the default) ⇒ `None`, so no other
/// test or production run is affected.
fn knob_result_ref() -> Option<serde_json::Value> {
    let scenario_id = std::env::var("ESCUREL_ECHO_RESULT_REF")
        .ok()
        .filter(|s| !s.is_empty())?;
    Some(serde_json::json!({ "kind": "scenario_parquet", "scenario_id": scenario_id }))
}

/// Test-only knob: `ESCUREL_ECHO_USAGE=<input>,<output>[,<cost_usd>]` makes
/// the echo report that token usage (model `echo`) on its fold outcome, so the
/// runner's usage path (sum across attempts → `run-finished.body.usage` →
/// metrics) is exercised end to end without a paid harness. Unset or
/// malformed ⇒ `None`, what a harness that reports nothing looks like.
fn knob_usage() -> Option<Usage> {
    let raw = std::env::var("ESCUREL_ECHO_USAGE").ok()?;
    let mut parts = raw.split(',');
    let input_tokens = parts.next()?.trim().parse().ok()?;
    let output_tokens = parts.next()?.trim().parse().ok()?;
    let cost_usd = parts.next().and_then(|c| c.trim().parse().ok());
    Some(Usage {
        input_tokens,
        output_tokens,
        billed_tokens: None,
        cost_usd,
        model: Some("echo".to_owned()),
    })
}

/// The current time as an RFC 3339 string (UTC, second precision) — the
/// freshness/generation stamp when the event carries no timestamp of its own.
fn now_rfc3339() -> String {
    chrono::Utc::now().to_rfc3339_opts(chrono::SecondsFormat::Secs, true)
}

/// The `run_slug`: the last path segment of a page id, sans `.md`.
fn run_slug(page_id: &str) -> &str {
    page_id
        .rsplit('/')
        .next()
        .unwrap_or(page_id)
        .strip_suffix(".md")
        .unwrap_or(page_id)
}

/// Read `scan_skills` off the run board frontmatter — a YAML list (JSON array)
/// or a comma-separated string.
fn scan_skills(fm: &Value) -> Vec<String> {
    match fm.get("scan_skills") {
        Some(Value::Array(a)) => a
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        Some(Value::String(s)) => s.split(',').map(|p| p.trim().to_owned()).collect(),
        _ => Vec::new(),
    }
}

/// Build one `issue` instance's markdown.
fn issue_md(
    kind: &str,
    severity: &str,
    subject: &str,
    message: &str,
    run: &str,
    id: &str,
) -> String {
    format!(
        "---\nkind: instance\nskill: issue\nid: {id}\nissue_kind: {kind}\nseverity: {severity}\n\
         subject_page: {subject}\nmessage: {message}\nsource_run: {run}\n---\n# {kind} issue\n\n{message}\n"
    )
}

/// The deterministic **structural** lint scan (compile-first-wiki G2). Reads the
/// pages named by the run board's `scan_skills`, flags `orphan` / `stale` /
/// `contradiction`, and writes one `issue` per finding. The scanned pages are
/// only *read* — lint proposes, it never rewrites.
fn lint_scan(
    mcp: &Mcp,
    event_id: &str,
    summary_page: &str,
    run: &str,
    mut tool_calls: u32,
) -> Result<HarnessOutcome, String> {
    let board = mcp.call("expand", json!({ "page_id": run }))?;
    tool_calls += 1;
    let fm = board.get("frontmatter").cloned().unwrap_or(Value::Null);
    let mut skills = scan_skills(&fm);
    // Fallback (tick-driven runs whose board carries no scan config): scan every
    // content skill, minus the system/workflow skills that would only produce
    // noise.
    if skills.is_empty() {
        let listed = mcp.call("list_skills", json!({}))?;
        tool_calls += 1;
        const DENY: &[&str] = &[
            "issue",
            "workflow-run",
            "lint",
            "distill",
            "distill-claim",
            "weave",
            "distill-report",
            "deep-research",
            "escurel",
        ];
        skills = listed
            .get("skills")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|s| s.get("id").and_then(Value::as_str))
                    .filter(|id| !DENY.contains(id))
                    .map(str::to_owned)
                    .collect()
            })
            .unwrap_or_default();
    }
    let stale_before = fm
        .get("stale_before")
        .and_then(Value::as_str)
        .unwrap_or("")
        .to_owned();
    let slug = run_slug(run);

    // (kind, subject_page, message) findings, plus fact rows for contradiction.
    let mut findings: Vec<(String, String, String)> = Vec::new();
    // fact_key -> list of (page_id, value)
    let mut facts: std::collections::BTreeMap<String, Vec<(String, String)>> =
        std::collections::BTreeMap::new();

    for skill in &skills {
        let listed = mcp.call("list_instances", json!({ "skill_id": skill }))?;
        tool_calls += 1;
        let instances = listed
            .get("instances")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        for inst in &instances {
            let Some(page_id) = inst.get("page_id").and_then(Value::as_str) else {
                continue;
            };
            let ifm = inst.get("frontmatter").cloned().unwrap_or(Value::Null);

            // orphan: no inbound links.
            let nbrs = mcp.call(
                "neighbours",
                json!({ "page_id": page_id, "direction": "in" }),
            )?;
            tool_calls += 1;
            let inbound = nbrs
                .get("edges")
                .and_then(Value::as_array)
                .map_or(0, Vec::len);
            if inbound == 0 {
                findings.push((
                    "orphan".to_owned(),
                    page_id.to_owned(),
                    format!("{page_id} has no inbound links — it is unreachable by navigation"),
                ));
            }

            // stale: last_verified older than the review cutoff (RFC 3339
            // sorts lexically = chronologically).
            if let Some(lv) = ifm.get("last_verified").and_then(Value::as_str)
                && !stale_before.is_empty()
                && lv < stale_before.as_str()
            {
                findings.push((
                    "stale".to_owned(),
                    page_id.to_owned(),
                    format!("last_verified {lv} predates the review cutoff {stale_before}"),
                ));
            }

            // contradiction inputs: a (fact_key, fact_value) pair.
            if let (Some(k), Some(v)) = (
                ifm.get("fact_key").and_then(Value::as_str),
                ifm.get("fact_value").and_then(Value::as_str),
            ) {
                facts
                    .entry(k.to_owned())
                    .or_default()
                    .push((page_id.to_owned(), v.to_owned()));
            }
        }
    }

    // contradiction: a fact_key asserted with two different values.
    for (key, rows) in &facts {
        let distinct: std::collections::BTreeSet<&str> =
            rows.iter().map(|(_, v)| v.as_str()).collect();
        if distinct.len() > 1 {
            for (page_id, value) in rows {
                findings.push((
                    "contradiction".to_owned(),
                    page_id.to_owned(),
                    format!("fact `{key}` = `{value}` conflicts with another page's value"),
                ));
            }
        }
    }

    // Write one issue instance per finding (create-only; never touches the
    // scanned pages).
    for (i, (kind, subject, message)) in findings.iter().enumerate() {
        let id = format!("{slug}-{kind}-{i}");
        let page_id = format!("markdown/instances/issue/{id}.md");
        let severity = if kind == "contradiction" {
            "error"
        } else {
            "warning"
        };
        let content = issue_md(kind, severity, subject, message, run, &id);
        mcp.call(
            "update_page",
            json!({ "page_id": page_id, "content": content }),
        )?;
        tool_calls += 1;
    }

    // Write the pre-flagged summary issue so the scan phase completes, and
    // assign the triggering event to it.
    let summary_id = run_slug(summary_page);
    let summary = issue_md(
        "lint_summary",
        "info",
        run,
        &format!("lint scan recorded {} issue(s)", findings.len()),
        run,
        summary_id,
    );
    mcp.call(
        "update_page",
        json!({ "page_id": summary_page, "content": summary }),
    )?;
    tool_calls += 1;
    mcp.call(
        "assign_event",
        json!({ "event_id": event_id, "instance_page_id": summary_page }),
    )?;
    tool_calls += 1;

    Ok(HarnessOutcome {
        reply: None,
        result_ref: None,
        usage: None,
        ok: true,
        status: HarnessStatus::Ok,
        summary: format!("lint scan recorded {} issue(s)", findings.len()),
        tool_calls,
        produced_instance: Some(summary_page.to_owned()),
    })
}

/// Regenerate the curated by-category **index** (compile-first-wiki G3). Reads
/// every content skill and its instances and writes a single `index` instance
/// grouping the corpus by category. Deterministic: sorted skills and instances
/// ⇒ the same corpus yields byte-identical output (derivable).
fn curate_index(
    mcp: &Mcp,
    event_id: &str,
    index_page: &str,
    run: &str,
    at: &str,
    mut tool_calls: u32,
) -> Result<HarnessOutcome, String> {
    const DENY: &[&str] = &[
        "index",
        "issue",
        "workflow-run",
        "curate",
        "lint",
        "distill",
        "distill-claim",
        "weave",
        "distill-report",
        "escurel",
    ];
    let listed = mcp.call("list_skills", json!({}))?;
    tool_calls += 1;
    let mut skills: Vec<(String, String)> = listed
        .get("skills")
        .and_then(Value::as_array)
        .map(|a| {
            a.iter()
                .filter_map(|s| {
                    let id = s.get("id").and_then(Value::as_str)?;
                    if DENY.contains(&id) {
                        return None;
                    }
                    let desc = s
                        .get("description")
                        .and_then(Value::as_str)
                        .unwrap_or_default();
                    Some((id.to_owned(), desc.to_owned()))
                })
                .collect()
        })
        .unwrap_or_default();
    skills.sort();

    let mut body = String::from("# Knowledge Base Index\n\nA map of the territory by category.\n");
    for (skill, desc) in &skills {
        let listed = mcp.call("list_instances", json!({ "skill_id": skill }))?;
        tool_calls += 1;
        let mut ids: Vec<String> = listed
            .get("instances")
            .and_then(Value::as_array)
            .map(|a| {
                a.iter()
                    .filter_map(|i| i.get("page_id").and_then(Value::as_str))
                    .map(|p| run_slug(p).to_owned())
                    .collect()
            })
            .unwrap_or_default();
        ids.sort();
        if desc.is_empty() {
            body.push_str(&format!("\n## {skill}\n"));
        } else {
            body.push_str(&format!("\n## {skill} — {desc}\n"));
        }
        for id in &ids {
            body.push_str(&format!("- [[{skill}::{id}]]\n"));
        }
    }

    let index_id = run_slug(index_page);
    let content = format!(
        "---\nkind: instance\nskill: index\nid: {index_id}\ngenerated_at: {at}\nsource_run: {run}\n---\n{body}"
    );
    mcp.call(
        "update_page",
        json!({ "page_id": index_page, "content": content }),
    )?;
    tool_calls += 1;
    mcp.call(
        "assign_event",
        json!({ "event_id": event_id, "instance_page_id": index_page }),
    )?;
    tool_calls += 1;

    Ok(HarnessOutcome {
        reply: None,
        result_ref: None,
        usage: None,
        ok: true,
        status: HarnessStatus::Ok,
        summary: format!("curated index over {} categories", skills.len()),
        tool_calls,
        produced_instance: Some(index_page.to_owned()),
    })
}

/// The `eval` score step (compile-first-wiki G4): check whether the task's
/// implicated page contains the expected content, and record an `eval-result`.
/// A failure names `target_page` + `fix` so `improve` can act.
fn eval_score(
    mcp: &Mcp,
    event_id: &str,
    result_page: &str,
    task_page: &str,
    mut tool_calls: u32,
) -> Result<HarnessOutcome, String> {
    let task = mcp.call("expand", json!({ "page_id": task_page }))?;
    tool_calls += 1;
    let tfm = task.get("frontmatter").cloned().unwrap_or(Value::Null);
    let implicated = tfm
        .get("implicated_page")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let expect = tfm
        .get("expect")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let fix = tfm
        .get("fix")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    let task_id = run_slug(task_page).to_owned();

    // Answer the task from the KB: does the implicated page contain the
    // expected content?
    let page = mcp.call("expand", json!({ "page_id": implicated }))?;
    tool_calls += 1;
    let body = page.get("body").and_then(Value::as_str).unwrap_or_default();
    let passed = body.contains(&expect);

    // Regression guard (bounded loop): a task that fails on a page that was
    // ALREADY improved (carries `source_event`) means the fix did not hold —
    // raise an `eval_regression` issue for human review rather than looping.
    let already_improved = page
        .get("frontmatter")
        .and_then(|f| f.get("source_event"))
        .is_some();
    if !passed && already_improved {
        let issue_id = format!("{task_id}-eval-regression");
        let issue_page = format!("markdown/instances/issue/{issue_id}.md");
        let content = issue_md(
            "eval_regression",
            "error",
            &implicated,
            &format!("task `{task_id}` still fails after an improvement to {implicated}"),
            "eval",
            &issue_id,
        );
        mcp.call(
            "update_page",
            json!({ "page_id": issue_page, "content": content }),
        )?;
        tool_calls += 1;
    }

    let result_id = run_slug(result_page);
    let content = if passed {
        format!(
            "---\nkind: instance\nskill: eval-result\nid: {result_id}\ntask: {task_id}\nverdict: pass\n---\n# eval-result\n\nPASS: {implicated} answers the task.\n"
        )
    } else {
        format!(
            "---\nkind: instance\nskill: eval-result\nid: {result_id}\ntask: {task_id}\nverdict: fail\n\
             target_page: {implicated}\nfix: {fix}\n---\n# eval-result\n\nFAIL: {implicated} is missing the expected content.\n"
        )
    };
    mcp.call(
        "update_page",
        json!({ "page_id": result_page, "content": content }),
    )?;
    tool_calls += 1;
    mcp.call(
        "assign_event",
        json!({ "event_id": event_id, "instance_page_id": result_page }),
    )?;
    tool_calls += 1;

    Ok(HarnessOutcome {
        reply: None,
        result_ref: None,
        usage: None,
        ok: true,
        status: HarnessStatus::Ok,
        summary: format!("eval {}: {}", task_id, if passed { "pass" } else { "fail" }),
        tool_calls,
        produced_instance: Some(result_page.to_owned()),
    })
}

/// The `improve` apply step (compile-first-wiki G4): weave the fix from the
/// failing eval-result into the implicated durable page (a document *or a
/// skill*), stamping freshness. Reuses the G1 durable-target path — the event
/// is pre-flagged onto `target_page`, so reconciliation confirms on it.
fn improve_apply(
    mcp: &Mcp,
    event_id: &str,
    target_page: &str,
    run: &str,
    at: &str,
    mut tool_calls: u32,
) -> Result<HarnessOutcome, String> {
    // Find THIS run's failing eval-result for this target and its fix. Results
    // accumulate across runs, so scope to the current run (run-scoped page-id
    // prefix) — never apply a stale fix from an earlier run.
    let run_prefix = format!("markdown/instances/eval-result/{}-", run_slug(run));
    let listed = mcp.call("list_instances", json!({ "skill_id": "eval-result" }))?;
    tool_calls += 1;
    let fix = listed
        .get("instances")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find(|r| {
            r["page_id"]
                .as_str()
                .is_some_and(|p| p.starts_with(&run_prefix))
                && r["frontmatter"]["verdict"].as_str() == Some("fail")
                && r["frontmatter"]["target_page"].as_str() == Some(target_page)
        })
        .and_then(|r| r["frontmatter"]["fix"].as_str())
        .unwrap_or_default()
        .to_owned();

    let expanded = mcp.call("expand", json!({ "page_id": target_page }))?;
    tool_calls += 1;
    let current_body = expanded
        .get("body")
        .and_then(Value::as_str)
        .unwrap_or_default();
    // Reconstruct the target's frontmatter (it already exists) so update_page
    // gets the full markdown; stamp provenance + freshness onto it.
    let mut frontmatter = render_frontmatter(expanded.get("frontmatter"));
    frontmatter = stamp_frontmatter(&frontmatter, "source_event", event_id);
    frontmatter = stamp_frontmatter(&frontmatter, "last_verified", at);

    let note = if fix.is_empty() {
        format!("\n- improved via {event_id}\n")
    } else {
        format!("\n{fix}\n")
    };
    let new_body = format!("{}{}", current_body.trim_end_matches('\n'), note);
    let content = format!("{frontmatter}{new_body}");
    mcp.call(
        "update_page",
        json!({ "page_id": target_page, "content": content }),
    )?;
    tool_calls += 1;
    mcp.call(
        "assign_event",
        json!({ "event_id": event_id, "instance_page_id": target_page }),
    )?;
    tool_calls += 1;

    Ok(HarnessOutcome {
        reply: None,
        result_ref: None,
        usage: None,
        ok: true,
        status: HarnessStatus::Ok,
        summary: format!("improved {target_page}"),
        tool_calls,
        produced_instance: Some(target_page.to_owned()),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ev(id: &str, page: Option<&str>) -> Value {
        match page {
            Some(p) => json!({ "event_id": id, "instance_page_id": p }),
            None => json!({ "event_id": id }),
        }
    }

    #[test]
    fn the_trigger_is_the_event_id_line_of_the_task_input() {
        let input =
            "event_id: 01EV2\nlabel_skill: supplier-risk\nsource: workbench\ntitle: t\nbody\n";
        assert_eq!(trigger_event_id(input), Some("01EV2"));
        assert_eq!(trigger_event_id("no id here"), None);
        // Only a line that STARTS with it: an `event_id:` inside the body does not count.
        assert_eq!(trigger_event_id("title: x\n  event_id: nope\n"), None);
    }

    #[test]
    fn folds_the_event_it_was_triggered_for_not_the_oldest() {
        // list_inbox is newest-first. The OLDER event (waiting on a human, say) is still in the
        // inbox; a run triggered for the newer one must fold the newer one. Folding the oldest made
        // that run a no-op for its own event, or a draft conflict dead-lettering it.
        let inbox = vec![
            ev("NEW", Some("markdown/instances/a__b.md")),
            ev("OLD", Some("markdown/instances/c__d.md")),
        ];
        let picked = pick_event(&inbox, Some("NEW")).expect("an event");
        assert_eq!(picked["event_id"], "NEW");
    }

    #[test]
    fn render_frontmatter_quotes_wikilinks_and_yaml_specials() {
        let fm = json!({
            "kind": "instance",
            "skill": "claim",
            "id": "fnol-24902",
            "policy": "[[triage-policy::fnol-default]]",
            "note": "has: colon",
            "flag": "true"
        });
        let rendered = render_frontmatter(Some(&fm));
        assert!(
            rendered.contains("policy: \"[[triage-policy::fnol-default]]\"\n"),
            "wikilink must be double-quoted to avoid frontmatter_wikilink_unquoted:\n{rendered}"
        );
        assert!(
            rendered.contains("note: \"has: colon\"\n"),
            "colon-space scalar must be quoted:\n{rendered}"
        );
        assert!(
            rendered.contains("flag: \"true\"\n"),
            "boolean-like string must be quoted:\n{rendered}"
        );
        assert!(
            rendered.contains("kind: instance\n"),
            "plain scalar stays unquoted:\n{rendered}"
        );
    }

    #[test]
    fn falls_back_to_the_oldest_when_no_trigger_is_named() {
        let inbox = vec![
            ev("NEW", Some("markdown/instances/a__b.md")),
            ev("OLD", Some("markdown/instances/c__d.md")),
        ];
        assert_eq!(pick_event(&inbox, None).unwrap()["event_id"], "OLD");
    }

    #[test]
    fn does_nothing_when_the_trigger_is_not_in_the_inbox_or_has_no_target() {
        let inbox = vec![
            ev("OTHER", Some("markdown/instances/c__d.md")),
            ev("NOTARGET", None),
        ];
        // Not there (already processed): a clean no-op, not somebody else's event.
        assert!(pick_event(&inbox, Some("GONE")).is_none());
        // There, but nothing to fold it into.
        assert!(pick_event(&inbox, Some("NOTARGET")).is_none());
    }

    #[test]
    fn stamp_inserts_a_new_key_before_the_closing_fence() {
        let fm = "---\nkind: instance\nskill: entity\nid: acme\n---\n";
        let out = stamp_frontmatter(fm, "source_event", "EV1");
        assert!(out.contains("source_event: EV1\n"));
        assert!(out.contains("skill: entity\n"));
        // Still a well-formed block: last line before body is the closing ---.
        assert!(out.trim_end().ends_with("---"));
    }

    #[test]
    fn stamp_replaces_an_existing_key() {
        let fm = "---\nkind: instance\nsource_event: OLD\nid: acme\n---\n";
        let out = stamp_frontmatter(fm, "source_event", "NEW");
        assert!(out.contains("source_event: NEW\n"));
        assert!(!out.contains("OLD"));
        assert_eq!(out.matches("source_event:").count(), 1, "no duplicate key");
    }

    #[test]
    fn element_slug_is_the_basename_sans_md() {
        // Must mirror reduce::element_slug exactly — the barrier's grouping key.
        assert_eq!(
            element_slug("markdown/instances/claims/r1-extract-abc123.md"),
            "r1-extract-abc123"
        );
        assert_eq!(element_slug("bare-slug"), "bare-slug");
        assert_eq!(element_slug("no/dir/x.md"), "x");
    }

    #[test]
    fn non_barrier_step_stamps_only_type_fields() {
        // No vote_index in provenance ⇒ no VoteStamp ⇒ minimal frontmatter,
        // unchanged from the pre-barrier behaviour.
        let event = json!({ "provenance": { "workflow": { "over": "x", "run": "r" } } });
        assert!(vote_stamp(&event).is_none());
        let fm =
            derive_instance_frontmatter("markdown/instances/risk-signal/r1-signals-9.md", None)
                .expect("instance path");
        assert_eq!(
            fm,
            "---\nkind: instance\nskill: risk-signal\nid: r1-signals-9\n---\n"
        );
    }

    #[test]
    fn barrier_step_stamps_claim_as_upstream_slug_plus_slot() {
        // A verify (barrier) step: claim = element_slug(over), the distinct
        // vote_index slot, a non-refuting verdict, and the run scope — exactly
        // the fields `vote_from_instance` + the tally read.
        let event = json!({ "provenance": { "workflow": {
            "over": "markdown/instances/claims/r1-extract-abc.md",
            "vote_index": 2,
            "run": "markdown/instances/workflow-run/r1.md",
        }}});
        let stamp = vote_stamp(&event).expect("barrier step yields a stamp");
        let fm = derive_instance_frontmatter(
            "markdown/instances/verify-vote/r1-verify-ff.md",
            Some(&stamp),
        )
        .expect("instance path");
        assert!(
            fm.contains("claim: \"r1-extract-abc\"\n"),
            "claim is the upstream slug: {fm}"
        );
        assert!(fm.contains("vote_index: 2\n"), "distinct slot: {fm}");
        assert!(
            fm.contains("verdict: valid\n"),
            "non-refuting stand-in: {fm}"
        );
        assert!(
            fm.contains("workflow_run: \"markdown/instances/workflow-run/r1.md\"\n"),
            "run scope: {fm}"
        );
    }

    #[test]
    fn barrier_step_without_over_falls_back_to_instance_id() {
        let event = json!({ "provenance": { "workflow": { "vote_index": 0 } } });
        let stamp = vote_stamp(&event).expect("vote_index present");
        let fm = derive_instance_frontmatter(
            "markdown/instances/verify-vote/r1-verify-01.md",
            Some(&stamp),
        )
        .expect("instance path");
        assert!(
            fm.contains("claim: \"r1-verify-01\"\n"),
            "fallback to id: {fm}"
        );
    }
}

#[cfg(test)]
mod held_tests {
    use super::*;

    #[test]
    fn a_held_update_is_not_a_landed_one() {
        let held = json!({ "ok": true, "held_for_review": true, "draft": { "draft_id": "d1" } });
        assert_eq!(held_draft(&held).as_deref(), Some("d1"));
        let landed = json!({ "ok": true, "new_version": "v3" });
        assert_eq!(held_draft(&landed), None);
    }
}
