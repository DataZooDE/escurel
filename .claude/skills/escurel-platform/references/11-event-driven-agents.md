# 11 — Event-driven agents (`escurel-runner`)

The other three references answer *"how does my app call escurel?"*. This
one answers the inverse: **how does escurel call an agent?**

`escurel-runner` (`crates/escurel-runner`) is a real, shipped binary that
turns a captured event into an autonomous agent run. It is what lets a
locally-running assistant — Claude Code, an IDE assistant, a CLI worker —
act on the knowledge base without you driving it by hand.

Canonical design: `docs/contract/agent-orchestration.md`.

## What it actually does

```
capture_event ─▶ gateway fires the HMAC webhook
                       │
                       ▼
              runner  POST /trigger          (poller is the backstop)
                       │
                       ▼
              loop-control gate (the run ledger)
                       │
                       ▼
              context packaging → TaskContext
                       │
                       ▼
              harness adapter spawns `claude -p`
                       │  the agent autonomously search/expand/update_page
                       │  /assign_event over /mcp under a scoped token
                       ▼
              reconcile ─▶ cascade: capture_event for the next hop
```

The crucial design point, and the reason this is not "escurel shelling out
to an LLM": **the adapter performs no escurel writes.** It is process
management, invocation construction and outcome capture, nothing more.
Every effect flows through the agent's own `/mcp` tool calls under a
freshly minted, tenant-scoped, short-TTL `Role::Agent` JWT.

## Skills as instructions, `/mcp` as tools

This is the part worth internalising if you author skills:

- **Instructions** = the triggering event's `label_skill` **page body**,
  fetched with `resolve` → `expand`. The packager frames it ("A new event
  of type X arrived… fold it into the appropriate instance per the skill
  below"), then appends the event payload, current instance state and
  `list_events` history.
- **Tools** = the gateway's `/mcp`, declared as an MCP server in the
  harness's native config, with `allowedTools` narrowed to the read tools
  plus `validate` / `update_page` / `assign_event` / `capture_event` —
  and `report_progress` on every packaging (review runs and workflow
  steps too). When the run's token can report — a **minted**, run-bound
  bearer, i.e. every production run — the instructions end with a
  paragraph telling the agent to report its whole plan up front and on
  every step change, which the gateway files as `run-progress` events for
  the humans watching the run. A static-bearer dev runner packages without
  the paragraph: `report_progress` refuses a token with no run claim, and a
  model told to call a tool that always refuses burns its turns on it.

**Consequence for skill authors:** any skill that can be event-triggered
is read by a machine as its system prompt. Write those skill bodies as a
**procedure for an agent**, not as reference documentation for a human. A
skill body that merely describes a type produces an agent with no idea
what to do.

No new escurel surface is involved — it is `expand` plus each harness's
existing MCP-config mechanism.

## Harness adapters

`crates/escurel-runner-harness/` implements the `Harness` trait once per
CLI:

| adapter | selector | drives |
|---|---|---|
| `claude.rs` | `ESCUREL_RUNNER_HARNESS=claude` | `claude -p` headless CLI (#152) |
| `codex.rs` | `…=codex` | OpenAI Codex CLI |
| `adk.rs` | `…=adk` | Google ADK |
| `echo.rs` | `…=echo` (**default**) | deterministic no-LLM stub |

The Claude adapter runs `claude -p` as an isolated, timed, kill-on-drop
subprocess: registers the gateway via `--mcp-config`, narrows the surface
with `--allowedTools mcp__escurel__<tool>`, injects the skill body as the
appended system prompt, and speaks stream-json both ways
(`--input-format stream-json --output-format stream-json --verbose`): the
prompt is a user message on stdin, stdin closes once each turn's `result`
line is out, and the last `result` envelope is the outcome.
Default per-run timeout 300 s.

`ESCUREL_RUNNER_CLAUDE_BIN` (default `claude`) exists so a deterministic
test can point at a stub executable that mimics the CLI's I/O contract —
exercising invocation-build and parse without burning quota.

### What a run cost

Each adapter parses what its harness reports into the outcome's `usage`
(`{input_tokens, output_tokens, cost_usd, model}`); the runner sums it over
the run's attempts, writes it as `run-finished.body.usage` (and so onto the
lineage's `run` node), and meters it as
`escurel_runner_tokens_total{tenant,skill,model,kind=input|output}` and
`escurel_runner_cost_usd_total{tenant,skill,model}` on its `/metrics`
(`skill` = the triggering event's label, `model` = the reported model, else
the one the runner chose, else `unknown`). `run-finished.provenance.runner.skill`
names the skill too, and the admin tool `usage_report` (CLI `escurel run usage`)
rolls those rows up by skill, agent, page, model or day over a time window —
"what did skill X cost this month" without a metrics stack.

| adapter | `input_tokens` | `output_tokens` | `cost_usd` | `model` |
|---|---|---|---|---|
| claude | `usage.input_tokens` + cache-read + cache-creation | `usage.output_tokens` | `total_cost_usd` | first key of `modelUsage` |
| gemini | `usageMetadata.promptTokenCount`, summed over turns | `candidatesTokenCount`, summed | — | the configured model |
| codex | `turn.completed.usage.input_tokens`, summed (`cached_input_tokens` is a subset of it, not added) | `output_tokens`, summed | — | — |
| echo, agy, muse, delegate | — | — | — | — (`usage: null`) |

A harness that reports nothing leaves `usage` `null` and adds nothing to the
counters; a cost is only ever what the harness priced itself at, never an
estimate. The echo takes `ESCUREL_ECHO_USAGE=<input>,<output>[,<cost>]`
(test knob) to report a synthetic usage under model `echo`.

## Running it locally

```sh
cargo build -p escurel-runner

ESCUREL_RUNNER_GATEWAY_URL=http://127.0.0.1:8080 \
ESCUREL_RUNNER_TENANT=<tenant> \
ESCUREL_RUNNER_TOKEN=<escurel:runner (or escurel:admin) runner credential (references/08), or omit against an unauthenticated dev gateway> \
ESCUREL_RUNNER_HARNESS=claude \
  ./target/debug/escurel-runner
```

Then capture an event and watch it drive a run:

```sh
escurel event capture --source local --mime text/plain \
  --label-skill note --title "something happened"
```

Key settings (full list in `crates/escurel-runner-core/src/config.rs`):

| var | default | meaning |
|---|---|---|
| `ESCUREL_RUNNER_LISTEN` | `0.0.0.0:8088` | its own HTTP surface |
| `ESCUREL_RUNNER_GATEWAY_URL` | `http://127.0.0.1:8080` | the escurel gateway |
| `ESCUREL_RUNNER_HARNESS` | `echo` | **`echo` is the default — set `claude`, `gemini`, `alibaba`, … or nothing runs an LLM** |
| `ESCUREL_RUNNER_CLAUDE_BIN` | `claude` | binary path (or a test stub) |
| `ESCUREL_RUNNER_POLL_INTERVAL` | `30s` | inbox-poll backstop |
| `ESCUREL_RUNNER_LEDGER_PATH` | `./escurel-runner-ledger.duckdb` | the runner's durable DuckDB ledger (SQLite-era files are imported once). Unix parent must be owner-only (0700), protecting captured instructions and WAL; new parents are created privately. Use a dedicated runner-private directory, preserving the existing ledger and WAL during migration |
| `ESCUREL_RUNNER_TAIL_MAX_AGE` | `10m` | how old a review / run-control request may be and still be acted on after a restart; older ones are skipped, not replayed |
| `ESCUREL_RUNNER_CANCEL_GRACE` | `5s` | on cancel, the wait between SIGTERM and SIGKILL for the harness subprocess |
| `ESCUREL_RUNNER_HARNESS_ALLOW` | the configured harness | the harness names a manual start may ask for (comma-separated); anything else fails the run closed |
| `ESCUREL_RUNNER_MODEL_ALLOW` | empty | the models a skill's `model:` may pick (comma-separated); anything else fails the run closed. The runner's own configured model needs no entry |
| `ESCUREL_RUNNER_CHAT_MODEL` | unset | the model chat runs use in place of the configured one (a person is waiting, so a fast one), unless the skill page names its own `model:`. Operator-set, so no allow-list entry. A harness without a model slot (`echo`, `gemini-vertex`) fails a chat run closed when it is set |
| `ESCUREL_RUNNER_GEMINI_MODEL` | `gemini-3.8-flash` | the `gemini` adapter's model |
| `ESCUREL_RUNNER_HARNESS=alibaba` / `hetzner` / `openai-compatible` | — | the OpenAI-compatible presets (Model Studio Qwen, Hetzner Inference, any endpoint); each reads `ESCUREL_RUNNER_<ALIBABA\|HETZNER\|OPENAI>_{BASE_URL,API_KEY_FILE,MODEL,LONG_MODEL,STREAM,TOOLS,REASONING_EFFORT,MAX_TOTAL_TOKENS}`. The key comes from a **file**; a missing one refuses to start. `_LONG_MODEL` (alibaba default `qwen3.8-max`) runs workflow steps, `_MODEL` (alibaba `qwen3.8-flash`) everything else. `_TOOLS=probe` (hetzner, generic) verifies tool calling once and fails the run permanently without it. See `docs/deploy/llm-providers.md` |
| `ESCUREL_RUNNER_STATUS_INTERVAL` | `5m` | heartbeat cadence of the runner's `escurel:runner-status` report (a change is reported at once) |
| `ESCUREL_RUNNER_ID` | `<HOSTNAME>:<pid>` | how this runner names itself in its status reports and its `runtime` page — set a stable one when several runners share a tenant |
| `ESCUREL_RUNNER_LABELS` | none | what this runner carries for `requires: {labels}` routing, comma-separated (`site:muc,has:sap-gui`) — see *Several runners on one tenant* |
| `ESCUREL_RUNNER_EXCLUSIVE` | off | take only work whose SKILL page's `requires:` names one of this runner's labels or a harness it offers besides its default; recommended for laptop and on-prem runners — see *Several runners on one tenant* |
| `ESCUREL_RUNNER_DISPATCH` | `all` | which inbox events are this runner's work: `all` = every `user` event; `agent` = only those an agent profile is declared for (the skill's `agent:` default, or `provenance.agent` naming an agent that lists the skill), plus chat turns, workflow steps and manual starts. Every other event stays in the inbox, unclaimed and unprocessed, for its own consumer (`/debug/admission` says `no_agent`); a requeue does not run it either — see *Agent profiles* |
| `ESCUREL_RUNNER_PROBE_INTERVAL` | `10m` | re-probe the harness CLIs' `--version` and rewrite the `runtime` page when a version or availability changed; a CLI whose probe fails gets no `requires:` work |
| `ESCUREL_RUNNER_CLAIM_LEASE` | max(60s, 4 x poll), at most 60m | the `claim_event` lease on an inbox event this runner takes; 1s..60m and at least two poll intervals, else the runner refuses to start; renewed every third of the lease by its own task |
| `ESCUREL_RUNNER_TOKEN_FILE` | — | the bearer in a file a sidecar keeps fresh; used when `ESCUREL_RUNNER_TOKEN` is unset, re-read whenever it changes (no restart after a rotation) |
| `ESCUREL_RUNNER_EMIT_EVENTS` | `true` | write each run's lifecycle as `escurel:run` system events (see *Run lifecycle events*); `false` = the workbench sees events and drafts but no runs |
| `ESCUREL_RUNNER_AGENT_NARROW` | off | narrow each run's agent token to its target skill: `escurel:agent` + the skill's `acl.create` / `acl.update` groups instead of `escurel:admin` (see references/08 § per-run agent token); a skill with no write grant then runs an agent that can write nothing under `ESCUREL_WRITE_ACL=enforce` |
| `ESCUREL_RUNNER_MAX_DEPTH` | `8` | cascade depth budget |
| `ESCUREL_RUNNER_TENANT_MAX_CONCURRENT`, `…_RUNS_PER_MIN` | — | per-tenant limits |

Its routes: `/healthz`, `/version`, `/metrics`, `POST /trigger`, `/dlq`,
`/dlq/requeue`, and `/debug/{seen,ledger,run,control}` (`/debug/control?request_event_id=`
is this runner's decision on a run-control request: `deferred`, `left_to_holder`,
`already_answered` or `answered:<outcome>`).

`POST /trigger` takes an **optional shared secret**; when set, the request
must carry a valid HMAC-SHA256 signature of the body — the same signature
the gateway's outbound webhook produces.

## Two ingress paths, one queue

Webhook **and** poller converge on one dedup queue, so neither duplicates
the other's work. With several runners on the tenant both paths first route
and claim the event (*Several runners on one tenant*, below). The **run ledger** is the idempotency authority: it drops
an `event_id` already terminal, drops an in-flight or identical
`(instance, content-hash)`, and dead-letters anything past the depth budget
or closing a cycle. That is what makes cascades safe — a run emits a
`capture_event` for the next hop, which re-enters at the same gate.

## Event kinds and lineage

Every event carries three more fields on the wire: `kind`, `root_event_id`,
`run_id`.

- **`kind: user`** (the default) is work — something happened that a skill
  should fold into an instance. Everything above is about user events.
- **`kind: system`** is bookkeeping ABOUT a run, written by the runner and
  the gateway under the reserved `escurel:` labels (`escurel:run` for a
  run's lifecycle, `escurel:review` for draft transitions,
  `escurel:run-control` for a human's control requests, `escurel:runner-status`
  for runner health; the pre-existing `escurel:run-status` is a workflow
  *operation's* status and stays as it is). Admin-only to capture — a forged
  `run-finished` would be a forged run — with three carve-outs,
  `escurel:run-control` (below), `escurel:review-comment` and
  `escurel:thread-closed` (both below). A system event captured with an
  `instance_page_id` is stored `processed` on that page at once (no
  `assign_event`: it was never inbox work); without one it sits unassigned.
  **The runner never dispatches a system event, nor anything under an
  `escurel:` label** — its gate drops both before a ledger row exists, on
  the webhook path as well as the poll path — and `list_inbox` /
  `list_events` hide them unless you pass `include_system: true`, so a
  consumer that never asks sees exactly what it saw before.
- **`root_event_id`** is the lineage root. A user event that names none is
  its own root; a cascade hop and a run event inherit it from
  `provenance.runner.root_event_id` at capture (server-side — there is no
  argument for it). `list_events { root_event_id }` is therefore the whole
  thread under a root: the root itself, its cascade hops, and — with
  `include_system` — its runs, any status, in ingestion order. A capture
  made with a **per-run token** takes its lineage from the run, not from
  what the agent wrote: the root is the token's, and when the run's
  `run:<run_id>:started` was filed by the token's runner (`act.sub`), the
  gateway rebuilds `provenance.runner` from it on `capture_event`,
  `start_operation` and `/ingest` (`depth` = the run's + 1, `lineage_path`
  plus the event id, `instance_path` plus the run's own target,
  `parent_run_id`, `trace_id`), whatever the agent sent, so an agent cannot
  reset the depth budget or the cycle check. `run-started` records the
  trigger's `instance_path` for that.
- **`run_id`** is the run a system event belongs to (from
  `provenance.runner.run_id`). A cascade hop is *emitted by* a run and names
  it as `provenance.runner.parent_run_id`; it does not carry the run's id
  itself. `list_events { run_id }` is one run's own events and implies
  `include_system`.

## Run lifecycle events (`escurel:run`)

Every run the runner admits is written back to the gateway as three kinds
of `kind: system` events under `label_skill: escurel:run`, attached to the
run's target page (`processed`, never inbox work) and readable with
`list_events { run_id }` or `list_events { root_event_id, include_system }`:

| title | when | body |
|---|---|---|
| `run-started` | the ledger admitted the run and a harness is about to run it | `{}` |
| `run-attempt` | each try ends | `{attempt, started_at, ended_at, outcome: ok \| converged \| failed \| timeout, error?}` |
| `run-finished` | the ledger reached its terminal | `{status: processed \| failed \| dead_letter \| cancelled \| planned, reason?, error?, attempts, held, summary, tool_calls, produced_instance, produced_version, plan, usage, transcript}` — a run that reached a verdict never ends `failed`: a permanent failure (a non-zero harness exit, a refused write, a harness outside the allow-list) dead-letters with `reason: permanent` and the attempt's `error`, as do `retries_exhausted` and `bad_output`, so one refused event costs one run and waits in the DLQ for a `requeue` / `retry`; `plan` is the newest `run-progress` snapshot the agent reported; `usage` is `{input_tokens, output_tokens, cost_usd, model}` summed over the attempts, `null` when no attempt reported any (see *What a run cost*); `transcript` is `{records, bytes, sha256}` of the stored run transcript (informational: read it by run id), `null` when none was stored (see *Run transcripts*) |

`provenance.runner` on each carries `run_id`, `root_event_id`, `event_id`
(the trigger), `parent_run_id` (a cascade hop's emitting run), `depth`,
`lineage_path`, `trace_id`, `harness`, `max_attempts`, `attempt`,
`target_page_id`, `skill`, `agent` (the agent profile the run executed as,
when it had one — what `usage_report {group_by: [agent]}` groups by, as
`agent:<id>`; without one it groups as `agent:<skill>`) and, on
`run-finished`, `autonomy`. Event ids are
deterministic (`run:<run_id>:started` / `:attempt:<n>` / `:finished`), so a
re-emission is idempotent. **The ledger stays the source of truth**: these
are its projection and are best-effort — a gateway that refuses them (a
non-admin runner bearer cannot write the `escurel:` namespace) is logged
and counted (`escurel_runner_run_events_failed_total{kind}`), and the run
lands regardless. A run whose process died before recording its terminal
is reconciled on the next boot, and its `run-finished` is written then
(`provenance.runner.harness: recovery`, `attempts: 0`) — so a terminal the
ledger reached is never missing from the projection.

## Review events (`escurel:review`)

Every held-write transition is a `kind: system` event under
`label_skill: escurel:review` on the draft's target page, so a review queue
and a lineage tree update live from the bus instead of polling
`list_drafts`:

| title | when |
|---|---|
| `draft-created` | `create_draft` held a write (also for the runner's per-run agent) |
| `draft-promoted` | `promote_draft` landed it (`already_decided: true` when the bytes had already landed and the decision merely completed) |
| `draft-discarded` | `discard_draft`, or a stale predecessor superseded by a re-draft (`body.reason` says which) |
| `changeset-promoted` / `changeset-discarded` | the whole-changeset decision, after its per-member events |
| `changeset-already_decided` | a retried decision on a changeset already decided |

`provenance.review` carries `{draft_id, changeset_id, run_id,
root_event_id, event_id, decided_by, already_decided}` — `event_id` being
the draft's trigger event, which is how the runner finds the run. The run lineage comes from
the draft ROW (what the runner signed into it), never from the caller.
Best-effort: a decision never fails because the bus could not be told.
Hidden from the default list surfaces like every system event; pushed to
`event_subscribe` subscribers like every event.

**A promotion cascades.** The runner tails this label and, on
`draft-promoted`, emits from the promoted page the cascade the drafting run
could not (a held write cascades nothing): the trigger event is the parent,
`provenance.runner.parent_run_id` names the run, and the cascade id is one
per draft, so a retried decision or a changeset's paired event cascades
once. The runner catches up to the end of the label on boot without acting
— a promotion made while no runner was listening is cascaded after the
restart if younger than `ESCUREL_RUNNER_TAIL_MAX_AGE`, else skipped.

## Controls as events (`escurel:run-control`)

A human cancels, retries, steers, pauses, resumes or requeues by capturing an event
— there is no control tool, and the gateway does nothing itself; the
runner's subscriber acts and answers under `escurel:run-control-result`.

```json
{ "label_skill": "escurel:run-control", "title": "cancel",
  "source": "workbench", "mime": "application/json",
  "body": "{\"action\":\"cancel\",\"run_id\":\"01H…\",\"reason\":\"wrong document\"}" }
```

The body is JSON `{action, run_id?, event_id?, reason?, text?}`:

| action | names | who may ask |
|---|---|---|
| `cancel`, `retry` | `run_id` | anyone allowed to **write the run's target page** (the page its `run-started` names) — the same `ESCUREL_WRITE_ACL` gate as `update_page`; admin always |
| `inject` | `run_id`, `text` (non-blank, at most 8 KiB) | a PERSON allowed to write the run's target page (as for `cancel`, in the `ESCUREL_WRITE_ACL` mode); a person's admin token always. Never a machine caller (agent-profile, narrowed or run-bound token, admin or not: `agent_scope_denied`) |
| `pause`, `resume` | — (the caller's tenant) | admin |
| `requeue` | `event_id` (the dead-lettered event) | admin |

The runner tails the label and answers every request once under
`escurel:run-control-result` — `kind: system`, on the page the request was
filed on, in the run's own record (`list_events { run_id }`), with
`provenance.control.request_event_id` naming the request and
`body { action, run_id, outcome, detail?, new_run_id? }`:

| action | outcome | meaning |
|---|---|---|
| `cancel` | `cancelled` | the run was live and is being stopped (see below) |
| `cancel` | `not_live` | nothing to stop; `detail` says the run's status (or `unknown run`) |
| `inject` | `injected` | the run was live and its harness takes messages: `text` was queued for the live session (`detail: "injection <n>"`) and recorded as `run:<run_id>:inject:<n>` |
| `inject` | `unsupported` | the run is live but its harness cannot take a message mid-run (`detail` names the harness; today only `claude` and `echo` can). Read it before offering a steer: the runtime holding the run says so per harness in `list_runtimes` `harnesses[].supports_inject` |
| `inject` | `not_live` | nothing to steer; `detail` says the run's status (or `unknown run`). Also the answer while the run is still `pending` but its session is ending — the harness's last turn is out and its stdin closed — so a message is never answered `injected` and then dropped |
| `retry` | `requeued` | a `failed` / `cancelled` / `dead_letter` run is re-driven now as `new_run_id` |
| `pause` / `resume` | `paused` / `resumed` | the tenant admits nothing / admits again; held events stay in the inbox meanwhile |
| `requeue` | `requeued` | the dead-lettered event is re-driven as `new_run_id` |
| `retry` / `requeue` | `not_run` | nothing is run: `detail` is `event_processed` (the gateway already records the event processed; the row is settled `processed`) or `no_agent` (`ESCUREL_RUNNER_DISPATCH=agent` and no agent profile is declared for the skill). `/dlq/requeue` answers `{requeued: false, reason}` for the same cases |
| any | `refused` | not actionable; `detail` says why (`not dead-lettered: …`, `not retriable: …`) |

With several runners on one tenant every runner reads every request, and
the result is first-writer-wins. The runner that holds the run (live, or in
its ledger) answers a `cancel` / `retry` / `inject` at once; a runner that
has never heard of the run waits a grace (3 control ticks, at least 2 s) and
answers `not_live` / `refused` only if no result exists by then. So with one
runner, a run it never held is still answered — just ~2 s later.

The runner keeps its place on the label in its ledger: a request filed
while no runner was listening is acted on after the restart if it is
younger than `ESCUREL_RUNNER_TAIL_MAX_AGE` (default 10 minutes); an older
one is skipped with a warning, never replayed. Only a first boot (no
cursor yet) starts from the end of the label.

A denied request and an unknown run both fail with `event_not_found` (no
existence oracle for runs on pages you may not write). A malformed one —
no action, an unknown action, `cancel` without a run, an `inject` without
a `text` or over 8 KiB, a body that is not JSON — is a plain
`invalid_params`. The stored event is `kind: system`
(whatever you passed), on the run's target page for `cancel`/`retry` and
unassigned for the tenant-wide actions, with `provenance.control =
{action, run_id?, event_id?, reason?, text?, requested_by}` written from your
token (a block you supply is replaced). It therefore never shows as inbox
work; find it under `list_events { run_id }` or
`list_events { label_skill: "escurel:run-control" }`.

**What an inject does (#820).** The message goes into the run's live
harness session as one more user turn — `claude` gets a stream-json user
message, the `echo` harness reads it off its stdin — instead of a cancel and
a re-trigger that would lose the run's context and spend. It rides the
run's existing token and tool surface; nothing about the run's authority
changes. Why the page writer is the bound: they could already capture an
event that steers a run on that page, so `inject` grants them nothing new.
It follows `ESCUREL_WRITE_ACL` like `cancel` (under `off` / `log` every
caller may write the page, so may steer it), and a machine caller never sends
one, in any mode — an agent steered by injected text must not steer another run. Every queued message is recorded in the run's own record as an
`escurel:run` system event, `event_id: run:<run_id>:inject:<n>` (n counts
from 1 per run), `title: run-inject`, `body {n, text, bytes,
requested_by}` — the text whole, since it is the requester's own message.
A message that arrives between attempts is read by the next attempt.

**What a cancel does.** The runner stops the harness subprocess (SIGTERM,
`ESCUREL_RUNNER_CANCEL_GRACE`, SIGKILL; the in-process Gemini loop stops
between turns), records the run `cancelled` in its ledger, and writes
`run-finished { status: "cancelled", reason }` with the requester's reason.
Nothing lands: the page is untouched, the trigger event stays `inbox`, no
cascade is emitted, and open drafts stay open. `cancelled` is terminal for
the poller — the event is not re-run on the next poll; a `retry` control
re-drives it. A cancel for a run that is not live (unknown, or already at a
terminal) is refused, and the terminal stands.

## Review comments (`escurel:review-comment`)

A reviewer says something about a draft by capturing an event under the
reserved `escurel:review-comment` label, naming the draft in
`provenance.review.draft_id` (and a `line` when the remark hangs on one):

```json
{ "label_skill": "escurel:review-comment", "mime": "text/plain",
  "body": "the second line reads oddly",
  "provenance": { "review": { "draft_id": "<draft>", "line": 3 } } }
```

Like `escurel:run-control`, this is a carve-out of the reserved `escurel:`
namespace: a NON-admin may write it, authorised by the draft's own
visibility (a draft you may not see is refused as `event_not_found`, the
same answer a missing one gives, so the surface confirms no draft's
existence). The gateway resolves the target page from the draft row and
stamps `commented_by`; a caller cannot choose either, nor the `kind`.

It is stored `kind: system` on the draft's **target page** — a comment is
not inbox work — so it is read back with `list_events { instance_page_id,
include_system: true }` beside the `escurel:review` transitions, and it
reaches an `event_subscribe` filtered on that page or lineage. The
reserved prefix is also what keeps the runner out: every
`escurel:`-prefixed event is dropped at its gate, whereas a plain
`review-comment` label names no skill and its run would dead-letter.

## Closing a thread (`escurel:thread-closed`)

A human dismisses a thread by capturing an event under the reserved
`escurel:thread-closed` label, with a JSON body naming the thread's root:

```json
{ "label_skill": "escurel:thread-closed", "title": "close",
  "source": "workbench", "mime": "application/json",
  "body": "{\"action\":\"close\",\"root_event_id\":\"01H…\",\"reason\":\"done\"}" }
```

The body is JSON `{action: close|reopen, root_event_id, reason?}`. Like
`escurel:run-control`, this is a carve-out of the reserved `escurel:`
namespace: a NON-admin may write it, authorised by the root's own
readability (whoever may see a thread may close or reopen it; an unknown
or unreadable root is refused as `event_not_found`, the same answer
either way, so the surface confirms no thread's existence). A run-bound
machine token is refused the same way. A malformed request is a plain
`invalid_params`. Re-asking for the state the thread already has is a
no-op answer (`already: true`), not an error.

It is stored `kind: system` on the root's page — a close is not inbox
work — with `provenance.thread = {action, root_event_id, root_title,
reason?, requested_by}` stamped from the token (a block you supply is
replaced). Read which threads are closed with
`list_events { label_skill: "escurel:thread-closed" }` (an `escurel:`
label implies `include_system`); the latest mark per root wins, so a
reopen removes the thread from the closed set. Closing writes nothing to
the thread's pages, and a closed thread still opens normally.
Closing is shared and visible: it hides the thread from the Threads list of
everyone who can see it, the Closed group shows who closed it and when, and
anyone who can read the thread can reopen it. `reason` is at most 200
characters; the stored `root_title` is cut to 200; every other `provenance`
key the caller sends is dropped (only the server's own `thread` block is kept).

## What the runner reads off a skill page

Besides `autonomy` (`auto` — also when the key is absent — lands, `review` and
`confirm` hold a draft, and so does a value the runner does not recognise —
`confirm` additionally marks the run's events `autonomy: confirm` so the
workbench asks the human explicitly), the runner honours the contract keys
of references/01: `harness:` (like a manual start's ask, within
`ESCUREL_RUNNER_HARNESS_ALLOW`; a workflow step's declaration wins; outside
the list the run fails closed), `model:` (the model the run uses in place
of the runner's configured one, within `ESCUREL_RUNNER_MODEL_ALLOW`; outside
the list — or with the list unset — the run fails closed: `dead_letter`, with
`run-finished.error` naming the model and the env var, and no model is called;
the effective model is recorded as `provenance.runner.model` on the run's
events), `actions:` (a confirmed cross-skill write
cascades only to the `event` skill of a listed `kind: event` action; undeclared = any;
`kind: prompt` actions restrict nothing), `cascade.target`
(where the hop is pre-flagged; `produced` = the page just written) and
`cascade.max_depth` (the deepest hop this skill's chains reach; the
runner's global `ESCUREL_RUNNER_MAX_DEPTH` still caps everything).

## Scheduled triggers (`schedule:`)

A skill page that declares `schedule:` (references/01) is fired by the
runner itself. Every `ESCUREL_RUNNER_SCHEDULE_TICK` (default 30s — the
worst-case lateness) the runner re-reads `list_skills`, takes each
schedule's **latest** window start at or before now, and captures one
event for it:

- id `sched:<skill>:<window start, RFC 3339 UTC>` (e.g.
  `sched:digest:2026-11-13T06:15:00Z`), `label_skill: <skill>`,
  `source: runner-schedule`, `provenance.schedule: {expr, window_start}`;
- a workflow skill (`backend: {kind: workflow}`) is bound to its run page
  `markdown/instances/workflow-run/<skill>-<YYYYMMDDTHHMMSSZ>.md` and
  carries `provenance.workflow: {run, wf_skill, phase: invoke}`; any other
  skill's trigger is unassigned (the harness picks the page).

**Zones and daylight saving.** A `CRON_TZ=<zone>` schedule is matched in
that zone's wall-clock time, but its id is always the window's **UTC**
instant (`sched:digest:2026-11-13T06:15:00Z` for `CRON_TZ=Europe/Berlin 15
7 * * 1-5`). It fires **once per local wall-clock time**: when the clocks
fall back and 02:30 happens twice, only the first 02:30 is a window; when
they spring forward and 02:30 does not exist, that day's window is the first
instant after the gap (03:00 local). A schedule that must never shift should
be written in UTC.

The id is the whole idempotency story: a restart, an overlapping tick or a
second runner computes the same id, and `capture_event` keeps the first.
**No backfill, bounded catch-up**: a runner that was down for several
windows fires at most the latest one when it returns, and only while that
window is younger than `ESCUREL_RUNNER_SCHEDULE_GRACE` (default 15m; raised
to the tick if set below it). A restart or deploy that spans a window still
catches it; a 07:15 job does **not** run at 15:00 because the runner booted
or the page was written then — it waits for tomorrow's 07:15.

**Budget.** With `schedule_budget: {runs_per_day: N}`, before firing a
window the runner counts the skill's other `sched:<skill>:` triggers
(`source: runner-schedule`) whose window starts on the same UTC day,
reading only events captured that day (`list_events { label_skill, since:
<day start>, until: <next day start + grace> }`) — ordinary events under the
label, however many, never spend the budget, and `sched:` ids are reserved
for the runner's own identity, so nobody else can file one. At `N`
it fires nothing and files instead an `escurel:run` `kind: system` event
titled `run-skipped`, id `<trigger id>:skipped`, body `{reason: "budget",
runs_per_day, skill, trigger_event_id, window_start}` — an exhausted
budget is visible, never silence. A malformed budget (`runs_per_day: 0`, a
string, no count) fails closed: no window fires, each files the same
record with `reason: "invalid_budget"`. Several runners on one tenant each check
and then capture, so on a boundary they can overshoot the cap by up to one
trigger each: the budget is a cost guard, not an exact quota (accepted).

**An unreadable `schedule:`** (a non-string, an unknown `CRON_TZ=` zone, a
malformed cron such as `15 7 * * Mo-Fr`) is never silent: `list_skills`
carries it as written with `schedule_invalid: true`, no window fires, and
the runner files one `escurel:run` `run-skipped` with id
`sched:<skill>:invalid:<16 hex of sha256(expr)>` and body `{reason:
"invalid_schedule", skill, schedule, error}` — one per expression, however
many ticks, restarts or runners; fixing the expression stops it.

`ESCUREL_RUNNER_LINT_INTERVAL` still works: it adds a synthetic `lint`
entry (epoch-aligned windows of that length) to the same loop, keeping the
old lint tick's ids (`lint-<tenant>-<window>`), run page
(`workflow-run/lint-<window>`) and `source: runner-lint-tick`, so an
upgrade does not fire the current window twice. Its grace is its interval,
so every lint window fires, as before.

### Webhook triggers (`schedule_webhook: true`, #827)

A skill that opts in with `schedule_webhook: true` can also be fired by a
webhook (a CI job, a GitHub push, another system), at the GATEWAY:

```
POST /hooks/schedule/<skill>
X-Escurel-Delivery: <1-128 of A-Z a-z 0-9 . _ ->
X-Escurel-Timestamp: <Unix seconds, when you send it>
X-Escurel-Webhook-Signature: sha256=<hex HMAC-SHA256 under ESCUREL_SCHEDULE_WEBHOOK_SECRET of
    "escurel-schedule-v1\n<skill>\n<delivery>\n<timestamp>\n" followed by the raw body>
<body, at most 64 KiB of UTF-8; it becomes the event body>
```

The endpoint exists only when `ESCUREL_SCHEDULE_WEBHOOK_SECRET` (or
`_FILE`) is set (otherwise a plain 404). The signature binds the skill, the
delivery id and the send time, so a captured request cannot be replayed under
a new delivery id, against another skill, or after five minutes
(`escurel_types::webhook_signature::schedule_message` builds the message; it
is NOT the body-only scheme of the runner's `/trigger`). Answers, in the order
they are checked: `413 bad_body` (over 64 KiB — before the signature, which a
cut body cannot carry), `401 bad_signature` (missing timestamp or a signature
that does not verify — so a caller without the secret learns nothing about
which skills exist), `401 stale_timestamp` (more than 5 minutes from the
gateway's clock), `400 bad_delivery` / `bad_body` (not UTF-8), `404
skill_not_triggerable` (no such skill, or it did not opt in — one answer),
`422 workflow_not_supported` (a workflow skill: its `schedule:` still fires
it), then:

- `202 {event_id}` — captured `hook:<skill>:<delivery>`, `label_skill:
  <skill>`, `source: schedule-webhook`, `provenance.webhook: {delivery}`; the
  runner takes it from the inbox like any event;
- `200 {event_id, replayed: true}` — that delivery was already captured
  (first writer wins: a redelivery never runs the skill twice);
- `200 {event_id, skipped: true, replayed: true, record}` — that delivery was
  already skipped for the budget: it stays skipped, even after midnight or a
  raised budget;
- `200 {event_id, skipped: true, reason, record}` — past the budget. The
  day's first skipped delivery files the same `escurel:run` `run-skipped`
  record the schedule loop files, id `hook:<skill>:<delivery>:skipped`, body
  `{reason: "budget" | "invalid_budget", runs_per_day, skill,
  trigger_event_id, delivery}`; later over-budget deliveries that UTC day are
  answered with `record: null` and nothing is stored (so a flood cannot grow
  the event table — and such a delivery, unrecorded, is judged afresh if it
  is redelivered).

`schedule_budget.runs_per_day` counts cron windows and webhook deliveries
together (a delivery counts on the UTC day it was captured), at both the
runner and the gateway; the gateway serialises count and capture per skill,
so concurrent deliveries cannot overshoot it. `hook:` ids, like `sched:`, are reserved: no
caller can pre-file one through `capture_event`.


## Several runners on one tenant (`requires:`, claims, runtimes)

Any number of runners may serve one tenant (#818) — a central one in the
cluster, a developer's laptop with an authenticated CLI, an on-prem host with
a SAP GUI session. Each one:

1. **registers** a `runtime` page (references/01 *Runtimes*): its harnesses
   with CLI versions and whether each CLI's probe succeeded (`available`; a
   harness whose CLI is missing or fails `--version` is `available: false`,
   with `probe_error` for an admin, and the runner takes no work that
   `requires:` that harness), its `ESCUREL_RUNNER_LABELS`, its capacity. Read them
   with `list_runtimes` / `escurel runtime list` — `online`, `stale`,
   `stopped` or `unknown`, derived from the runner's status record (it is not
   rewritten per heartbeat);
2. **routes**: an inbox event is taken only when the runner satisfies its
   skill page's `requires:` AND the event's `provenance.requires` (harness
   offered, every label carried). The event's requirement can only **narrow**
   the skill's — labels add up, two different harnesses match nobody — never
   loosen it. A capturer can still narrow work onto a host that runs that
   skill anyway (name a label only that host carries); the protection is
   `ESCUREL_RUNNER_EXCLUSIVE=true` on such a host, which then takes only work
   whose **skill** names one of its labels or a non-default harness, and
   ignores unconstrained work and work an event alone points at it. Anything else is skipped BEFORE claiming —
   it stays in the inbox, visible and unclaimed, for a runner that can; no
   runner dead-letters work it cannot take. Nothing runs it until such a
   runner comes up: watch `list_runtimes` and the inbox. A runner that has
   not yet read the skill catalogue (`list_skills` failing since it started)
   does not know what a skill requires and takes nothing until it has; once
   read, a failed re-read routes on the last catalogue;
3. **claims**: for an event it can take, the runner calls `claim_event`
   (references/02) and starts it only on `claimed: true`. A renewal task
   renews every lease the runner holds every third of the lease, independent
   of the inbox poll (a run keeps its event in the inbox until it is
   assigned), and `assign_event` releases it. A lease of its own that has
   already lapsed is never renewed: the runner claims it afresh, which a live
   holder wins. `ESCUREL_RUNNER_CLAIM_LEASE` must be 1s..60m (the gateway's
   bound) and at least two poll intervals, or the runner refuses to start
   naming the key. A runner that dies mid-run
   lets the lease lapse (`ESCUREL_RUNNER_CLAIM_LEASE`); then any runner that
   satisfies the event may claim it, and one that does not leaves it in the
   inbox. A run that fails keeps its lease on the runner that ran it, so that
   runner's ledger (retry, dead-letter, `/dlq/requeue`) still owns it.

The runner's own **ledger** stays the local idempotency authority; the lease
only decides which runner starts. The holder is the runner's identity plus
its ledger's stable id, so a restart on the same ledger keeps its leases,
while a fresh ledger waits out the old lease. A **gateway** restart forgets
every lease; for its boot grace (`ESCUREL_EVENT_CLAIM_BOOT_GRACE_SECS`,
default one maximum lease) an event captured before the restart with no lease
answers `claimed: false` (`holder: "(recovering)"`) to everyone, and the
runner still running it re-takes it with its next renew (every third of its
lease). The gateway lets `renew_claim` re-create a missing pre-boot row for
**any** non-machine admin identity, not only the old holder — it cannot know
who held a lease it forgot — so the runner itself only renews leases it holds
and that have not lapsed.
So an unheld backlog from before a deploy waits out the grace; set it to your
longest `ESCUREL_RUNNER_CLAIM_LEASE` to shorten that. Events captured after
the restart are claimable at once. A **scheduled window** is
therefore executed by exactly one runner, and a **run-control** request for a
run is answered by the runner holding that run's claim: another runner that
does not know the run stays silent while the holder's lease is live, and
answers `not_live` only once nobody holds it. Only two claim answers let the
runner admit the event as a lone runner would (the ledger alone decides): a
gateway older than the tool (`-32601`), and an event it does not store
(`-32602` `event_not_found`, a synthetic webhook event). An **identity
refusal** (`-32001` / `-32003` / `401` / `403` / `-32602` `forbidden`, e.g. a
non-admin runner token) takes **nothing**, on every runner — lone or in a
fleet, since a runner cannot know it is alone — and logs an error naming the
fix (*the runner credential needs escurel:runner or escurel:admin to claim
events*). Every runner also checks `whoami` at boot and logs that error when
it is neither (its status record then carries `role: admin | runner`, shown by
`list_runtimes`); it keeps serving `/healthz`, so the operator sees the error
rather than a crash loop. **Give every runner a runner-capable credential**:
the narrow `escurel:runner` role (references/08, *Built-in service roles*), an
`escurel:admin` token, or minting mode. A runner with a static or file
credential and **no signing key** asks the gateway for each run's token
(`mint_run_token`, a fresh one per attempt): the same claims a minting runner signs,
narrowed to the skill's write groups (or the agent profile), never the wide
admin shape for a runner credential. A gateway without a signing key (or an
image without the tool) answers `unsupported` / `-32601`: only then do the
runner's **ordinary** runs use its own credential as before, and its agent runs
fail with a reason naming `ESCUREL_AUTH_SIGNING_KEY`. The runner believes that
answer for 5 minutes, then asks again, so a gateway that gains its key later
is picked up without a restart. Any **other** mint failure (a timeout, a 5xx, a
refusal such as `run_unknown`) fails the attempt, retryably — the harness is
never handed the runner's own bearer because the gateway blinked.
Admission claims up to `ESCUREL_RUNNER_ADMIT_CONCURRENCY` (default 8) inbox
events at once per poll, in inbox order. Any
other claim error — another `-32602`, a timeout (2 s), a transport failure, a
`5xx`, a `429` — is **not taken**: the event stays unclaimed and the next poll
asks again (a run could not progress without the gateway anyway). So a slow
gateway does not let two runners start one event. That holds for the
**poller**, whose inbox is the durable hold. A **webhook** trigger
(`POST /trigger`) was already acknowledged; when its admission cannot be
decided (no answer, catalogue not read yet) a **lone** runner (no labels, not
exclusive) keeps it on the ledger and its run waits for the gateway (#440). A
**fleet member** (labels or exclusive) does not: the event is still in the
gateway's inbox, and its poller routes and claims it there. It logs a warning
at boot when it has both labels/exclusive and a webhook secret. Feed a fleet
through the poller. `GET /debug/admission?event_id=` on a runner shows its
last decision on an event (`take`, `unroutable`, `elsewhere`, `done`,
`retry`, `refused`, `webhook-held`, `webhook-skipped`) as `decision`, and
what the webhook path did with it as `webhook` (the poller's next tick
replaces `decision`, never `webhook`).

A runner **outside the cluster** needs no signing key: references/08
*Runners outside the cluster*.

## Agent profiles: who a run executes as

An ordinary event run (not a workflow step, not a chat turn) may run as an
**agent profile** (references/01, *Agent profiles*). The runner picks it:

1. the event's `provenance.agent: "[[escurel-agent::x]]"`, when `x` lists the run's
   skill (otherwise the request is ignored, logged);
2. else the skill page's `agent: "[[escurel-agent::x]]"` default — when that agent
   is missing or does not list the skill the run is **refused** (a permanent
   failure, `dead_letter`, `run-finished.error` naming the agent), never run
   with the runner's own token in its place;
3. else no agent: unchanged behaviour (`agent:<skill>`, admin unless
   `ESCUREL_RUNNER_AGENT_NARROW=1`) — unless the runner runs with
   `ESCUREL_RUNNER_DISPATCH=agent`: then such an event is not dispatched at
   all. It stays in the inbox, unclaimed and unprocessed, for whichever
   consumer it is meant for (an audit record, a receipt, a request another
   worker answers). Chat turns, workflow steps and manual starts are not
   affected. An event's own consumer takes it out of the inbox with
   `assign_event`.

A page that could not be READ (the gateway did not answer, refused the
runner's bearer, …) is not a missing one: the runner retries the read with
the run's backoff up to its attempts cap, and if the skill or agent page
stays unreadable the run ends `failed` with `reason: agent_unreadable`
(retriable — the poller re-drives the event) before any token is minted. It
never runs without the skill's default agent, and never dead-letters
claiming the agent does not exist.

With an agent, its `harness:` / `model:` stand in for the skill page's (same
allow-lists — an agent naming a harness outside `ESCUREL_RUNNER_HARNESS_ALLOW`
is a refused run), its `max_concurrent` caps how many of its runs this runner
executes at once (a run waiting for its agent's slot holds no global
`ESCUREL_RUNNER_MAX_HARNESS_PROCS` permit — it takes that only once the agent
admits it), the harness is offered only the tools in its
`scopes.tools`, and the run's token is minted as the agent — `escurel:agent`
plus the skill's write groups, never admin, with the `agent` claim the
gateway enforces (references/08). A run whose write falls outside the
agent's `scopes.write` sees it refused with `agent_scope_denied`; the call is
on `get_run_tool_calls` as `rejected`, and the echo harness fails the run on
it. A runner on a static `ESCUREL_RUNNER_TOKEN` cannot mint itself: it asks
the gateway (`mint_run_token`), and where the gateway has no signing key the
agent run fails (its `run-finished.error` names the missing key) rather than
writing as the runner. Crash recovery resolves the
agent through the same function as a fresh run (`resolve_run_agent`: the
event's `provenance.agent`, then the skill's default): a reconciled run's
`run-finished` names that agent and skill, and a reset run is re-driven from
the event by the poller like any other.

### Operator walkthrough: a weekday digest that runs as its own agent

The path a first operator takes, in order — each step is where it usually
goes wrong.

1. **A runner that can get agent tokens.** Agent runs are minted as the
   agent: either the runner holds the signing identity
   (`ESCUREL_RUNNER_AUTH_ISSUER`, `ESCUREL_RUNNER_AUTH_SIGNING_KEY`,
   `ESCUREL_RUNNER_AUTH_KID`, and **no** `ESCUREL_RUNNER_TOKEN`, which would
   win), or it runs on an `escurel:runner` credential and the **gateway**
   has `ESCUREL_AUTH_SIGNING_KEY` (it mints each run's token,
   `mint_run_token`). With neither, every agent run dead-letters. Put the agent's harness in
   `ESCUREL_RUNNER_HARNESS_ALLOW` and its model in `ESCUREL_RUNNER_MODEL_ALLOW`
   (docs/deploy/env.md); outside them the run is refused, not substituted.
2. **The agent page, as an admin** (only `escurel:admin` may write one):
   `markdown/instances/escurel-agent/digest-bot.md` with `harness: claude`,
   `model: <id>`, `skills: ["[[skill::digest]]"]`, and the narrowest
   `scopes.tools` / `scopes.write` that do the job (references/01).
3. **The skill page.** `agent: "[[escurel-agent::digest-bot]]"`, an `acl:` that
   grants `create` / `update` to the groups the run writes as (the run's
   token carries the skill's write groups — not admin), and
   `schedule: "CRON_TZ=Europe/Berlin 15 7 * * 1-5"` with
   `schedule_budget: {runs_per_day: 1}`.
4. **`validate` both pages** before writing them: `schedule_invalid`,
   `schedule_budget_invalid` and the agent codes are errors there, but a
   write is not refused for them. `list_skills` then shows the schedule —
   with no `schedule_invalid` beside it.
5. **Check the first run** after 07:15 Berlin: the trigger is
   `sched:digest:<the UTC instant>` under `label_skill: digest`; its
   `run-finished` (`list_events {label_skill: "escurel:run"}`) has
   `provenance.runner.agent: "digest-bot"` and `body.status: processed`. No
   run, but an `escurel:run` `run-skipped`? Its `reason` says why
   (`budget`, `invalid_budget`, `invalid_schedule`). A `dead_letter` naming
   the agent means step 1 or 2.

## Chat runs (`provenance.chat_group_id`)

A question in a page-bound chat is answered by a run. The person:

1. appends their turn: `append_message(chat_group_id: "page-chat:v1:…", role: "user", msg_id: <uuid>, content)`;
   (into a `conversation` from the chat corpus — references/01 — or any page-bound record)
2. captures the turn: `capture_event(label_skill: "chat", instance_page_id: <the conversation or record page>,
   provenance: {chat_group_id, user_msg_id: <that msg_id>, focus?: [page_id…]})`, as themselves.

The runner treats an event whose `provenance.chat_group_id` is a `page-chat:` group and that names a
`user_msg_id` as a **chat run**:

- It runs **as the asker**: the run token is minted for the event's `captured_by` (with the run
  claims), so the run reads at most what that person may read — by ownership and
  public ACLs, and through their `group_members` groups, but **not through groups that exist only as a token claim**
  (the event carries no verified group list): a page shared with a group the asker holds only in their token is
  invisible to the run (references/08 § groups). An event captured on someone's
  behalf (`captured_via`) is refused, except a turn a chat bridge relayed
  (`captured_via: bridge:<channel>`, which only a gateway-restricted bridge token
  produces — references/08 § chat bridge). The run needs a **minting runner**
  (`ESCUREL_RUNNER_AUTH_ISSUER` + `ESCUREL_RUNNER_AUTH_SIGNING_KEY`); a static
  `ESCUREL_RUNNER_TOKEN` cannot mint the token the reply rule needs.
- The harness gets the chat skill's body plus a chat framing, and as input the last 20 turns, the
  bound page (the one in the group id), the focus pages (at most 10; unreadable ones are left out)
  and the question, each inside an `<untrusted kind="…">` block. Its tools are the review surface
  **without `append_message`**: reads (plus `query_instance`, `provenance_ancestry`,
  `provenance_report`), `create_draft`, `report_progress`. No `update_page`,
  `capture_event` or `assign_event`.
- The model is the skill page's `model:` when it names one, else `ESCUREL_RUNNER_CHAT_MODEL` when the
  runner sets it, else the runner's configured model. The gemini adapter stops a run after 24 model
  turns (`ESCUREL_RUNNER_MAX_TURNS` overrides).
- The **runner** posts exactly one `assistant` turn, with the run token, for every terminal:
  `msg_id: "run:<run_id>:reply"` (a retry echoes it), `content` = the harness's final answer (or one
  sentence saying why there is none), `metadata: {status: ok|failed|cancelled, drafts: [draft_id…],
  cited: [page_id…], user_msg_id, reason?}` plus the server-stamped `run_id`, `event_id`, `actor`;
  `author` is the asker.
- Once its turn is posted, the chat event is assigned to the page it is about, so an answered question
  leaves the inbox. A question no runner has answered stays there and is answered when one starts.
- A run that fails, times out or is cancelled still gets its one turn: `status: failed` (with `reason`:
  `harness_error`, `timeout` or `budget`) or `status: cancelled`, and a one-sentence `content` — never a
  partial answer, and one turn however many attempts ran.
- A runner on a static `ESCUREL_RUNNER_TOKEN` refuses chat runs without starting a harness: the run
  dead-letters after one attempt with `run-finished { reason: "chat_requires_run_tokens" }`, and no
  turn is posted (the runner's own identity never writes into a person's chat). It logs a WARN once at
  startup.
- Chat runs have their **own lane**: `ESCUREL_RUNNER_CHAT_CONCURRENCY` (default 2) loops beside the
  serial one, so a question never waits behind a long workflow run. Their limits are separate:
  `ESCUREL_RUNNER_CHAT_TIMEOUT` (120s per attempt), `ESCUREL_RUNNER_CHAT_MAX_ATTEMPTS` (1),
  `ESCUREL_RUNNER_CHAT_HISTORY_TURNS` (20). Metrics: `escurel_runner_chat_turns_total{status}` and
  `escurel_runner_chat_turn_seconds{status}` (runner received the turn → reply appended). Configure the
  gateway webhook to the runner for chat; the poll interval is only the fallback.
- Dedup is per turn, not per content: the same words twice are two runs, while a second event for the
  same `(chat_group_id, user_msg_id)` dead-letters as `duplicate_content`.

Watch the answer arrive with `event_subscribe {filters: {chat_group_id}}` (references/02).

## Manual start (`provenance.manual`)

A human starts a run by hand by capturing an ordinary event — any label,
any page — with a `provenance.manual` block:

```json
{ "label_skill": "renewal", "instance_page_id": "markdown/instances/renewal/c1.md",
  "title": "renew now", "body": "…",
  "provenance": { "manual": { "harness": "claude", "mode": "run" } } }
```

- `harness?` — which adapter to run on. The runner honours it only within
  `ESCUREL_RUNNER_HARNESS_ALLOW`; a name outside the list fails the run
  closed (`dead_letter`, reason `permanent`) with `run-finished.error`
  naming the harness and the env var — it never runs the default in its
  place.
- `mode?` — `run` (the default) or `plan`. Anything else is refused at
  capture (`-32602`). **Plan mode** runs the harness on a no-write surface
  (reads + `report_progress`, nothing else) and tells it to report the
  whole plan once, every step `pending`, and stop. The run ends `planned`
  — nothing landed, the event stays in the inbox and is not re-run — and
  `run-finished { status: "planned", plan }` carries the plan (`null` on a
  static-bearer runner, whose token cannot report). claude plans natively
  (`--permission-mode plan`); gemini and echo work on the narrowed
  surface; codex, agy, muse and delegate refuse and the run dead-letters
  with `error` saying so.
- `approved_plan_run_id?` — the plan run a human approved: its plan is
  injected at the top of the new run's input as `## Approved plan (run …)`
  followed by the steps, and the run executes on its ordinary surface.
- `requested_by` — written by the gateway from your token; a value you
  send is replaced.

The run's `run-started` carries the block as `provenance.runner.manual`, so
a lineage shows who asked and for what. Everything else about the run is
ordinary: the same gate, the same ledger, the same lifecycle events.

## Runner status (`escurel:runner-status`)

The runner reports its own health as ONE overwritten record: the
`kind: system` row `runner-status:<runner_id>` under `escurel:runner-status`,
written through `report_runner_status` (not `capture_event`). Its title is
the runner's state — `started` on boot, `changed` the moment what it
reports changes (a run starts or ends, a tenant is paused), `heartbeat`
every `ESCUREL_RUNNER_STATUS_INTERVAL` while nothing does, `stopping` on
drain — and each report replaces the last, so the table holds one row per
runner however long it runs. Read the latest:

```json
{ "label_skill": "escurel:runner-status", "newest_first": true, "limit": 1 }
```

A pod that is replaced never reports again, so every report also deletes the
records of runners that have been silent for longer than
`max(10 x their own status_interval_s, 1 h)` (judged by the reporting runner's
own report time). A record you still see after a redeploy is therefore at most
about an hour old and disappears with the next live runner's report; there is
no need to pin `ESCUREL_RUNNER_ID` to keep the table tidy.

(The record's `at` is its last report, so it sorts first. With several
runners in a tenant, take the newest row per `body.runner_id`.) A runner
whose gateway predates the tool (`-32601`) falls back to the old heartbeat
*events*, which the gateway prunes to the newest 50; a reader that takes the
newest row per `runner_id` handles both.

The body: `runner_id`, `version`, `harness` (the default), `harness_allow`
(the published allow-list: the harness names a manual start may ask for,
sorted, names only), `tenant`, `live_runs`
(`[{run_id, event_id, instance_page_id}]`), `paused_tenants`, `runs`
(`{pending, processed, failed, dead_letter, cancelled, total}` from the
ledger), `throttled` (`{runs_per_min, max_concurrent, paused}` counters),
`harness_permits_available`, `draining`, `uptime_s`, `last_poll_age_ms`
(`null` until the first poll), and, set by the gateway from the report,
`state`, `status_interval_s` (how often it reports), `started_at` and
`last_change_at`. A runner that has gone quiet is one whose record's `at` is
older than a few `status_interval_s` (the workbench uses 3x). The first
report of a runner also deletes its older heartbeat rows. A workbench with no `harness`
configured offers `harness_allow` as a picker when it holds more than one
name (`Use default` first, nothing remembered) and never sends a name
outside it (a configured name that is not on the list gets a warning and a
choice: start with the runner default, open the setting, or cancel); with no
published list it sends none.

### Tails page by ingestion order

A listing by `label_skill`, `root_event_id` or `run_id` is a **tail**: it
is ordered and resumed by the ingestion position (`events.seq`), never by
`at`, so an event captured after your poll with an earlier `at` — a
backdated import, a caller's clock — still follows the cursor you hold.
A page's own history and the inbox stay chronological by `at`. A cursor
is opaque and bound to the listing that issued it; one from a different
kind of listing is refused as invalid.

## A run's tool calls

Every `/mcp` call made with a run-bound bearer — the runner's per-run
agent token, or one from `mint_agent_token` — is recorded on the gateway
in `run_tool_calls`: the tool, its status — `ok`, `rejected` (the gateway
answered `ok: false`, e.g. a refused write; `error_code` is its first
issue's code, such as `agent_scope_denied` or `forbidden`) or `error` (a
JSON-RPC error, with its `data.code` as `error_code`) — duration, request and response sizes in bytes, the subject
and the time, plus (`ESCUREL_TOOLCALL_DETAIL=summary`, the default) `args_summary` and
`result_summary`: a bounded (2 KB), redacted summary of what was asked and what came
back or why it failed — identifying values (page ids, skills, filters) are kept,
content bodies are reduced to a size, and credentials are removed by key name
(`*token*`, `*secret*`, `*password*`, `authorization`, …) and by pattern (`Bearer …`,
JWTs). `ESCUREL_TOOLCALL_DETAIL=off` records sizes only. Whoever may read the run may
read its summaries. An ordinary bearer records nothing.
Rows live as long as the run's record does. Read them with
`get_run_tool_calls { run_id, limit?, after? }` — oldest first, `after` =
the last `seq` seen; a run you may not read (its `run-started` is the
gate) or one that does not exist answers an empty page; a run's own bearer
may read its calls, and that read is recorded like any other. Ask
`list_lineage` for `include: ["tool_calls"]` and every run node carries
`tool_call_summary { count, failed, duration_ms }`.

With `ESCUREL_OBSERVABILITY_OTLP_ENDPOINT` set on the gateway, the same
calls are exported as OpenInference `TOOL` spans on the run's own trace:
the runner mints one `trace_id` per lineage and puts it on the per-run
token, the gateway makes each call's `mcp.request` span a child of it
(`openinference.span.kind = TOOL`, `escurel.run_id`,
`escurel.root_event_id`, `input.size` / `output.size` — sizes, never
payloads), so a collector shows one trace per run.

Independently of the token, the runner tags the client it builds for a
run (`Client::with_run_id`, #533): every call then carries
`X-Escurel-Run-Id: <run_id>` and `X-Request-Id: <run_id>.<seq>`, and the
gateway's JSON log line for the call records `run_id` and mirrors that
request id, so one `run_id=<ulid>` query over the logs returns the
runner's lines for a run and every gateway line it caused — including
the runner's own bookkeeping calls, which carry no run claim. The header
is log correlation only: authorisation, lineage stamping and
`run_tool_calls` read the token's `run_id` claim, never the header.

## Run transcripts

What the agent itself did — every tool call, its result, what it said, what
went wrong — is kept per run (#822), so "why did the agent set this field?"
is answered by replaying the run, not by reading runner logs. Each harness
adapter normalises its own stream into records:

| harness | source |
|---|---|
| `claude` | stream-json: `tool_use` → `tool_call`, `tool_result` → `tool_result` (`error` when `is_error`), assistant text → `message`, a failed `result` → `error` |
| `codex` | `--json` events: MCP tool-call items → `tool_call` (+ `tool_result` / `error` from the item), `agent_message` → `message`, a completed `command_execution` → `command` (`<command> (exit <code>)`, scrubbed like every summary; not a tool call), error events → `error` |
| `gemini`, `gemini-vertex` | its in-process turns: each function call, its gateway answer, the model's text, and a call refused before the wire |
| `echo` | the lines of `ESCUREL_ECHO_TRANSCRIPT` (tests script the stream with it) |
| `agy`, `muse`, `delegate`, `alibaba`, `hetzner`, `openai-compatible` | none yet — `run-finished.transcript` stays `null` |

A record is `{ts, attempt, kind, name?, args_digest?, summary}`: `kind` is
`tool_call` / `tool_result` / `message` / `error` / `command`; arguments are never
stored, only `args_digest` (`sha256:` of the canonical, key-sorted args
JSON — the same arguments always digest the same); `summary` is at most 200
characters, scrubbed of credentials before it is cut: `Bearer …`, JWTs,
vendor keys (`sk-…`, `AKIA…`/`ASIA…`, `ghp_…`/`github_pat_…`, `AIza…`,
`xoxb-…`, `AccountKey=…`), every secret-ish `key=value` / `key: value` /
`"key":"value"` anywhere in the text (compact JSON included; a JSON summary
is scrubbed by key), DSN passwords, private-key blocks, and the run's own
bearer. Every attempt's records are kept, in order, each with its `attempt`;
a run keeps at most 4000 (a final `error` record says how many it dropped).

After the last attempt the runner stores them as JSONL with
`put_run_transcript` — with a token for exactly that run when it mints, its
own admin bearer when it runs on a static one — and records
`run-finished.transcript {records, bytes, sha256}`. The gateway keys the
bytes by the run (`transcripts/<run_id>.jsonl` in the tenant's lane store,
never the content-addressed `blobs/` that documents use), and a run's
transcript is written ONCE: the same bytes again are a no-op, different
bytes are refused `transcript_exists`. A failed upload never
fails the run: it is logged and counted
(`escurel_runner_run_events_failed_total{kind="transcript"}`), and
`transcript` is `null`. A runner on a static **agent** bearer cannot store
transcripts (the gateway accepts only the run's own bearer or a non-run admin one).

Replay with `fetch_blob { run_id }` (or `escurel run transcript --run <id>`):
whoever may read the run's `run-finished` event may read its transcript. The
bytes come from the run's own key, never from anything the event body
names; `run:<id>:*` event ids are reserved for the runner's own identity
(admin, not a machine caller), so a member or a harness cannot pre-file a
run's `run-finished`.
Transcripts are deleted `ESCUREL_RUN_TRANSCRIPT_RETENTION_DAYS` after they
were stored (gateway, default 90; `0` keeps them forever); after that the read
answers `transcript_expired`. A tenant sets its own with the operator
`tenant_update{transcript_retention_days}` (CLI `escurel admin tenant update
--id <t> --transcript-retention-days <n>`, `0` = forever); it wins over the
gateway's value and applies on the next sweep, without a restart;
`--clear-transcript-retention` (`null`) hands the tenant back to the gateway's
value. Retention
deletes transcript keys and nothing else. The retention clock lives in the
tenant's DuckDB; after an index rebuild the sweep adopts each transcript key
it finds unregistered as stored at that moment, so it expires one window
later rather than never.

## Reading a lineage: `list_lineage`

`list_lineage { root_event_id }` returns the whole thread under a root
event as a flat list of nodes for you to fold into a tree:

| type | id | parent | state | carries |
|---|---|---|---|---|
| `event` | the event id | the run that emitted it (`provenance.runner.parent_run_id`); `null` for the root | `inbox` / `processed` | `label_skill`, `title`, `at`, `kind`, `instance_page_id`, `parent_event_id`, `depth` |
| `run` | the run id | the event that triggered it | `running` until its `run-finished`, then `processed` / `failed` / `dead_letter` | `harness`, `attempt`, `max_attempts`, `started_at`, `finished_at`, `summary`, `produced_instance`, `plan` (newest `run-progress`), `usage`, `autonomy`, `target_page_id` |
| `changeset` | the changeset id | the run that proposed it | `open` / `promoted` / `discarded` / `mixed` | `drafts`, `author` |
| `draft` | the draft id | its changeset, else its run | `open` / `promoted` / `discarded` | `target_page_id`, `author`, `decided_by`, `event_id` |

Runs are folded from their `escurel:run` rows; `escurel:review` rows are
not nodes (the drafts carry that state). A draft whose run wrote no events
(a static-bearer dev runner) hangs off the root, its `run_id` still set.
ACL fails closed per node: an unreadable node is absent with its subtree,
and an unreadable or unknown root is an empty tree — never an error. The
events half is paged (`limit`, default 500; `next_cursor`), the drafts half
is not; nodes are keyed by id, so merge pages by id. Then subscribe with
`event_subscribe { filters: { root_event_id } }` for the deltas.

## Watching the bus from an open session: `event_subscribe`

An agent that cannot host the HTTP webhook (a locally-running assistant,
an IDE process behind NAT) subscribes over the WebSocket instead of
polling (#333, shipped):

1. `GET /ws` with the bearer, hello `{ "type": "hello", "presence_only": true }`;
2. send `{ "type": "event_subscribe", "subscription_id": "<yours>" }`,
   await `{ "type": "event_subscribe_ack", ... }`;
3. every event captured from then on that THIS caller may read arrives as
   `{ "type": "event", "subscription_id": ..., "event": { ...same shape
   as list_inbox rows... } }`. Filtering follows `ESCUREL_EVENT_ACL`
   exactly like the polling surfaces (`off` = open bus, `enforce` = only
   events `may_read_event` allows you).
4. on `{ "type": "event_lagged", "skipped": n }` the push stream has
   gaps — poll `list_inbox` once to catch up, keep the subscription.

**Filters.** `{ "type": "event_subscribe", "subscription_id": …,
"filters": { "root_event_id": "<root>" } }` narrows the push server-side
(before the per-event ACL) to one lineage; `run_id`, `label_skill`,
`kind` (`user` | `system`) and `instance_page_id` work the same way and
combine. A workbench watching a thread therefore gets exactly that
thread — its cascades, its runs' `escurel:run` rows, its `escurel:review`
transitions — and nothing else. A malformed filter answers
`{ "type": "error", "code": "invalid_subscription" }` and subscribes
nothing.

**Resume.** With a `root_event_id` or `run_id` filter, `since_event_id`
replays from the lineage's own event log — any status, system rows
included — so a run event stored `processed` while you were away is
replayed too (gap-free for the thread). It resumes by log position:
everything after the row you named, everything if that row is unknown;
dedupe by `event_id`. A malformed re-subscribe drops the previous
subscription too (it subscribes nothing). Without a lineage filter,
pass `since_event_id` (the last event id you processed) on the
subscribe frame to resume: the still-**inbox** events after that id
replay oldest-first with `replayed: true` before the live stream —
dedupe by `event_id`, an overlap event can arrive twice. This resume is
**best-effort and inbox-only, NOT gap-free**: the replay reads
`list_inbox`, so an event that was assigned/processed while you were
disconnected has left the inbox and is not replayed — reconcile
terminal transitions via `list_events` if you must not miss them.
Without `since_event_id` the subscription starts at now (no replay).
`escurel event inbox --limit 50` poll for anything captured before the
ack. The runner path is unchanged — **runner = event starts a new agent
run**; **event_subscribe = an open session watching the bus live**.
`search_subscribe` remains a stub (ACKs `hits: []`; live search push is
still v1-deferred, issue #355).

#### Captured skill revisions (#888)

A skill run captures its instructions/autonomy together with its execution settings
before starting. Its automatic attempts use that captured policy; edits apply to
new runs. Lifecycle provenance optionally carries `runner.skill_revision`
(`page_id`, `version?`, `sha256`, `hash_kind`) and `runner.predecessor_run_id`. These are metadata,
not a public prompt: the protected runner ledger retains the body for its lifetime,
including after explicit retry/requeue. No credentials are retained. Current gateway
authorization still governs every call. Explicit retry and restart re-drive create
new run IDs with current behavior; recovery never silently labels old runs pinned.
VS Code shows the revision and current-skill drift, with retained-body unavailability
explicit until an authorized exact-revision gateway API exists.

## Governed instruction improvement

A curator can request a bounded experiment from a recorded run using the existing
`capture_event` tool with label `escurel-skill-improvement`, the skill's page id
as `instance_page_id`, and `provenance.skill_improvement` containing `source_run_id`,
`suite_page_id`, and `max_attempts` (1–3). `list_skills.skill_improvement.version = 1`
advertises support; older gateways cannot safely execute this workflow.

The source must record an explicit model, harness, stored-markdown skill revision,
and runner ledger identity; the live skill must still match that revision. The
request uses the existing runtime requirements to reach a compatible runner with
the retained baseline. Missing history or unsupported harnesses are unavailable.
The proposer receives the selected correction and source outcome categories, not
private acceptance cases. The curated, owner-scoped `escurel-evaluation-suite`
instance holds 1–20 text cases (`id`, `input`, `contains`) and fixed acceptance
flags `candidate_passes_all: true` and `no_regressions: true`.

The runner proposes instruction text only, preserving the skill's frontmatter,
then evaluates baseline and candidate using the same bound settings. Evaluation
has no tools or gateway credentials. Results are case ids and pass/fail flags,
usage, hashes and a bounded rationale; they are not proof of general model quality.
Requests and their descendant events stay private even when general event ACLs
are in Off or Log mode.

The workflow reuses held drafts and Review. A distinct human must approve, and
promotion requires a passing result for the exact current candidate, baseline,
suite and configuration. Changes or unavailable/failed results refuse promotion.
A request has one immutable evaluation result: repeating the same source/base/suite
returns the recorded experiment, rather than granting more attempts against the
same holdout. A changed source, base or curated suite defines a new experiment.
This is a supervised improvement loop, not unattended skill replacement.
