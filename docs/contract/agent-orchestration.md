# Agent-harness orchestration design

**Date:** 2026-06-07. **Shipped and deployed 2026-09-06.**
**Status:** Implemented. Every item in the §"Work-item breakdown" below
shipped; the component is called `escurel-runner`, not the working name
`escurel-agent-runner` used throughout this document. It runs in the lab
cluster, taking a webhook from `heron-escurel` with the inbox poller as
its self-heal.

What the deployment changed about this design, recorded here because a
contract that outlives its code is how compensations accumulate:

- **`autonomy:` is honoured.** A skill declaring `review` (or anything
  unrecognised, or nothing at all) is packaged with a toolset whose write
  verb produces a **draft** — escurel's own held write — instead of
  committing. A draft is a confirmed effect for the reconciler but does
  **not** cascade; cascade fires on promotion, because until a human
  promotes it nothing has landed.
- **The `gemini` harness** was added for the cluster: a container has no
  interactive auth and no node runtime, so the CLI-driving adapters
  (`claude`, `codex`, `adk`) cannot run there.
- **The `agy` and `muse` harnesses run `autonomy: auto` skills only.**
  Neither CLI can enforce a narrowed MCP tool surface — `agy` routes every
  tool through `call_mcp_tool` with no allow-list, and `muse exec`'s
  `--permission-profile` selects a named profile from settings rather than an
  ad-hoc tool list — so both adapters REFUSE a task packaged under
  `REVIEW_TOOLS` rather than pretending to enforce one. A review run there
  would commit instead of drafting. Use `gemini` or `claude` for those.
  (`muse` became possible at Muse Code 1.1.1, which is an MCP client;
  escurel#451 recorded the 1.0.1 negative, and escurel#450 recorded the agy
  interop stall that agy 1.2.1 fixed — both are verified by the `#[ignore]`d
  live tests, which are the things that say when an upstream changes.)
- **The runner mints its own gateway bearer** rather than carrying a
  pasted `ESCUREL_RUNNER_TOKEN`, borrowing the platform's existing
  signing identity. Two defects found by deploying it are worth knowing
  about, both fixed: a client built once outside a loop freezes that
  bearer for the life of the process (#442), and `/dlq/requeue` cleared
  the ledger but not the in-memory seen-set, so a requeue could not
  re-dispatch in the same process (#441).

The per-run short-TTL token described below is **implemented** (#510).
A minting runner packages every ordinary run with a bearer of its own:
`sub` = `agent:<label_skill>`, the runner kept as the delegating actor in
the RFC 8693 `act.sub` claim, and `exp` bounded by the run budget rather
than the process lifetime. The gateway verifies it like any other token,
stamps the agent into `pages.last_written_by` / `crdt_ops.principal`, and
records the chain as `provenance.captured_via` — so "who set this to
cold?" answers with the agent, and "acting for whom?" still answers with
the runner. The runner's own cascade-lineage guard trusts either half of
that chain, so a hop written by a delegated agent is still recognised as
the runner's own (`trigger.rs`).

The run's **authority** is now least privilege wherever an agent profile
applies (#823). An `agent` instance page (admin-write-only system skill)
names a harness, model, the skills it may run, `scopes.tools`,
`scopes.write` page-id globs and `max_concurrent`; a skill names its default
with `agent: "[[escurel-agent::x]]"` and an event may request one via
`provenance.agent` (honoured only when the agent lists the skill). With an
agent the run's token is `sub: agent:<agent id>`, `roles: [escurel:agent,
<the skill's write groups>]` — never `escurel:admin` — plus the `skill`
claim and an `agent` claim; the `act` chain is unchanged. The gateway is
authoritative: it reads the agent page itself on every call (never scopes
from the token), refuses every tool with `agent_unknown` when the page is
missing, intersects `scopes.tools` with the role gate and bounds every
write — and every `capture_event` / `assign_event` target — by
`scopes.write` (`agent_scope_denied`), on top of the skill confinement and
the group ACL. A skill whose default agent cannot run it is refused, not
run wide. Without an agent the earlier limit still holds: the token carries
the runner's `escurel:admin` (attribution only) unless
`ESCUREL_RUNNER_AGENT_NARROW=1` narrows it to the skill's write groups.
A **static-bearer** runner (`ESCUREL_RUNNER_TOKEN`, dev-only) cannot mint,
so it keeps writing as itself and cannot run an agent at all; production
runs minted (ADR-0012).

A **workflow** run is scoped differently and unchanged: it executes as its
REQUESTER (async-ops Phase 2c-i), which is a narrowing of authority, not
just of name.
**Scope:** A new standalone component — working name
`escurel-agent-runner` — that turns escurel's M7 inbox into a cascading,
**agent-harness-driven** event→instance projection loop. It triggers a
real agent harness (Claude Code, Codex, Google ADK) on each new inbox
element; the harness files the new information into a new or existing
instance document; that change cascades to trigger further agents, under
explicit loop/safety controls. The harness receives the event's
`label_skill` page as its **instructions** and escurel's `/mcp` surface as
its **toolset** — no bespoke per-harness escurel client.

This is a design proposal, not a spec. It extends the
[`agent-interface.md`](agent-interface.md) contract and the M7
event-sourcing surface ([`../spec/roadmap.md` §M7](../spec/roadmap.md)).

## Why this change

escurel models memory as a triad — **Events · Skills · Instances** — where
an instance's state is the *projection of its event sequence, mediated by
the skills* that describe how to process each event. The M7 surface ships
the plumbing (`events`/inbox table, `capture_event` / `list_inbox` /
`list_events` / `assign_event`, an opt-in outbound capture webhook), but the
*projection* is deliberately left to an external processor —
[`escurel-runner`](../../crates/escurel-runner/), which materialises
instance state, honours each skill's `autonomy:` and cascades under a
durable ledger. The locked spec principle is **the gateway stays
automation-free**; "event-derived state projection" is explicitly deferred
to v1.5 (roadmap §"Notes on deferred items").

We want: when a new inbox element arrives, escurel triggers a real agent
harness whose task is to file the new information into an instance document;
that write is itself a change that can cascade — re-triggering other agents
to update the same or new documents — until the cascade quiesces. The agent
receives its task as ordinary escurel material: the `label_skill` page is
its instructions, `/mcp` is its toolset.

The outcome is a cascading, harness-driven projection loop with strong
loop/safety controls, **while keeping the gateway automation-free** — all
automation lives in the separate runner.

## Confirmed decisions

1. **Separate runner service** (`escurel-agent-runner`), *not* in-server.
   The gateway stays automation-free; the runner subscribes to the existing
   outbound webhook and/or polls `list_inbox`.
2. **All three harnesses** — Claude Code, Codex, Google ADK — via one
   harness-adapter trait + three concrete adapters.
3. **Cascading is in scope**, with loop controls: idempotency, dedup,
   depth/budget limits, cycle prevention.

## Architecture

New crates, depending only on `escurel-client` + `escurel-types`
(**never** on `escurel-server`/`escurel-index`, so the runner deploys as an
independent process):

| crate | concern |
|---|---|
| `escurel-runner-core` | trigger lifecycle, dispatch queue, cascade emitter, loop-control/ledger, context packager — harness-agnostic engine |
| `escurel-runner-harness` | the `Harness` adapter trait + the Claude Code / Codex / Google ADK / agy / muse / gemini / echo / delegate adapters |
| `escurel-runner` (bin) | deployable process: webhook listener + poller, config (`ESCUREL_RUNNER_*`), graceful shutdown, observability |

Core internal pieces:

1. **Webhook listener** — small axum `POST /trigger` receiving the
   gateway's fire-and-forget event POST; validates a shared secret; returns
   `202` immediately (never blocks the gateway's 5 s timeout); normalises to
   an internal `Trigger`.
2. **Inbox poller** — periodic per-tenant `list_inbox`, the self-healing
   fallback for missed webhooks. Converges with the webhook on one queue;
   dedup collapses the overlap.
3. **Dispatch queue** — bounded per-tenant work queue (backpressure +
   fairness + the natural quota-gating point).
4. **Run ledger** — runner-local durable store (its own DuckDB file — DuckDB is the only embedded store in escurel; a SQLite-era ledger is imported once on boot —
   *not* the tenant store). One row per run; the basis of all loop controls.
5. **Skill/context packager** — turns a `Trigger` into a `TaskContext`:
   `label_skill` → skill page body via `resolve` + `expand` (instructions)
   + event payload + the target instance's current `expand` + `list_events`
   history (input) + the `/mcp` endpoint and a scoped token (toolset
   pointer).
6. **Harness adapters** — spawn the chosen harness with instructions + MCP
   tool config; capture a structured outcome. Adapters do **not** write to
   escurel themselves — writes flow through the harness's own MCP tool
   calls.
7. **Outcome reconciler** — read back to confirm the expected effect (event
   now `processed`, instance version advanced); record the outcome; decide
   retry vs. dead-letter.
8. **Cascade emitter** — after a confirmed successful write, emit a
   follow-on `capture_event` describing the change (the "change → event"
   bridge), tagged with lineage so the next hop is governed.
9. **Observability** — JSON logs + OTel spans, **one trace per cascade
   lineage**; metrics for runs / queue depth / cascade depth. Reuses
   `escurel-obs` patterns.

## Lifecycle (trigger → agent → instance → cascade)

1. External source `capture_event` → inbox (`status=inbox`).
2. Gateway fires the webhook → runner `POST /trigger` (the poller is the
   backstop).
3. Listener normalises → `Trigger { tenant, event_id, label_skill,
   instance_page_id?, lineage }` → enqueue.
4. **Loop-control gate** (ledger): drop if `event_id` already terminal
   (idempotency); drop if in-flight or identical `(instance, content-hash)`
   (dedup); dead-letter if depth ≥ budget or the candidate closes a cycle;
   else create `run_id`, write `pending`, debit the per-tenant run budget.
5. **Context packaging** → `TaskContext` (skill body = instructions, `/mcp`
   + scoped JWT = tools, event + instance state = input).
6. **Harness dispatch** — the adapter spawns the harness; it autonomously
   `search`/`expand`s, drafts, and calls `update_page` + `assign_event`
   through `/mcp`.
7. **Reconciliation** — confirm `processed` + version bump; record outcome.
8. **Cascade emission** — on success, `capture_event` describing the change
   (`source="escurel-runner"`, downstream `label_skill`, lineage in
   `provenance`).
9. The new event re-enters at step 2; the loop-control gate bounds the
   recursion.
10. Terminal: the cascade quiesces, hits the depth budget, or dead-letters.
    The full lineage is one OTel trace.

### Scheduled triggers (#819)

Step 1 has a second source besides external callers: the runner's
**schedule loop**. A skill declaring `schedule:` (cron, optional
`CRON_TZ=` prefix, UTC otherwise) gets one `capture_event` per window, id
`sched:<skill>:<window-start RFC 3339 UTC>`, `source: runner-schedule`;
first-writer-wins on that id makes restarts and multiple runners safe. Only
the latest window fires (no backfill), and only within
`ESCUREL_RUNNER_SCHEDULE_GRACE` (default 15m) of its start — never late. `schedule_budget.runs_per_day` caps
a UTC day; a window past the cap is recorded as an `escurel:run`
`run-skipped` system event (`<trigger id>:skipped`, reason `budget`)
instead of firing. The legacy lint tick (`ESCUREL_RUNNER_LINT_INTERVAL`) is
a synthetic entry in the same loop that keeps its `lint-<tenant>-<window>`
ids. The gateway stays automation-free: the runner owns the decision to
act. Code: `escurel-runner-core/src/schedule.rs` (grammar in
`escurel-types/src/schedule.rs`); test:
`escurel-runner/tests/suite/schedule_trigger.rs`.

A third source (#827): a skill with `schedule_webhook: true` is fired by a
signed `POST /hooks/schedule/<skill>` at the gateway (mounted only when
`ESCUREL_SCHEDULE_WEBHOOK_SECRET` is set), captured as
`hook:<skill>:<delivery-id>`, `source: schedule-webhook`. The gateway only
captures the trigger, as it captures any event; its deliveries and the cron
windows share one `schedule_budget`. Code:
`escurel-server/src/schedule_hook.rs`; test:
`escurel-runner/tests/suite/schedule_webhook.rs`.

## "Skills as instructions + tools" delivery

- **Instructions** = the `label_skill` page body, fetched via
  `resolve("[[<label_skill>]]")` → `expand` over `/mcp` — the same surface
  agents already use. The packager prepends a short task framing ("A new
  event of type X arrived: <title/body>. Fold it into the appropriate
  instance per the skill below.") and appends the event payload + current
  instance state + `list_events` history. Optionally it prepends the
  mandatory `escurel` meta-skill for navigation conventions.
- **Toolset** = the gateway `/mcp` endpoint declared as an MCP server in the
  harness's native MCP config, authenticated with a freshly minted
  tenant-scoped, short-TTL JWT (`Role::Agent`). `allowedTools` is narrowed
  to the read tools +
  `validate`/`update_page`/`assign_event`/`capture_event`.

No new escurel surface is needed for delivery — it is `expand` plus each
harness's existing MCP-config mechanism.

## Harness-adapter trait

One async trait in `escurel-runner-harness`: `name()` + `run(&self, task:
&TaskContext) -> Result<HarnessOutcome, HarnessError>`. The adapter must
(1) spawn the harness as a subprocess (isolated per-run dir, timeout,
kill-on-drop), (2) inject the skill markdown as system/instructions,
(3) point the harness at `/mcp` with the bearer header, (4) capture
`HarnessOutcome { status, summary, tool_calls, produced_instance? }`.

The trait deliberately does **not** perform escurel writes itself — writes
flow through the harness's MCP tool calls, keeping "skills as instructions +
tools" honest and the adapter a thin process-management shell.

- **Claude Code CLI** — `claude -p` with `--system-prompt`/`CLAUDE.md`,
  `--mcp-config` (HTTP MCP server → `<gateway>/mcp` + auth header),
  `--allowedTools`, `--input-format stream-json --output-format
  stream-json --verbose` (the prompt is a user message on stdin, which stays
  open while a turn is in flight; the outcome is the last `result` line).
- **Codex CLI** — `codex exec` in an isolated dir (mind the full-auto-writes
  gotcha,
  [`../notes/discovered/2026-05-24-codex-full-auto-writes.md`](../notes/discovered/2026-05-24-codex-full-auto-writes.md));
  MCP server via Codex config; coarser tool-call structure → lean on
  read-back.
- **Google ADK** — a thin Python ADK runner script (shipped with the crate)
  building an `Agent` whose instruction is the skill body and whose toolset
  is the escurel MCP server via ADK's `MCPToolset` (streamable-HTTP) →
  `/mcp`; emits a JSON outcome on stdout. The heaviest adapter → behind a
  feature flag.

**Steering a live run (#820).** Beside `cancel`, the `escurel:run-control`
label takes `{action: "inject", run_id, text}` — a human's message for the
run's live harness session, authorised like `cancel` (whoever may write the
run's target page; admin always) and capped at 8 KiB of `text`. The trait's
`supports_inject()` (default `false`) says whether a harness can take one:
`claude` writes it as one more stream-json user turn and closes stdin only
once every turn's `result` is out; the `echo` harness reads it off a
still-open stdin and folds it into its note; `codex exec` reads one prompt
and offers no follow-up turn into a live session, so it stays `false`.
The runner's live-run registry holds, per run, the cancel handle and the
inject sender; each queued message is recorded as an `escurel:run` system
event `run:<run_id>:inject:<n>` (`title: run-inject`, body `{n, text,
bytes, requested_by}`) and answered `injected`, `unsupported` or
`not_live` under `escurel:run-control-result`. The inbox stops accepting
the moment an attempt's last turn ends (before stdin closes); a message
accepted just before that is still written as one more turn, and one sent
after it is answered `not_live` even though the run has not reached its
terminal yet. A retry's attempt opens the inbox again. An injection never
changes the run's token or tool surface — it is text into the same session.

Adapter selection is per-`label_skill` (a skill may declare its preferred
harness in frontmatter) with a runner-level default — data-driven and
in-corpus, not hardcoded.

## Cascade + loop control (the run ledger)

- **Promotion retires the draft's event.** A `review` run leaves its event in
  the inbox deliberately: the run produced no state, so the event is still
  waiting on a human. Promotion IS that human, so `promote_draft` assigns the
  draft's `event_id` onto the page it just wrote. Without it the event stayed
  unassigned for ever and any runner with an ephemeral ledger re-dispatched it
  on restart, drafting the same page again — a review queue that refills
  itself with work already approved. Best-effort by design: the write has
  landed and the draft is closed, so a failure to retire the event is logged
  rather than turned into an error the reviewer sees.
- **Binding is the runner's, not the agent's.** When a trigger names its
  target instance and the gateway confirms that page was written (its
  content-addressed version advanced), the runner calls `assign_event` itself
  if the agent did not. The page was chosen by the runner before the agent
  ran, so which event a page absorbed is bookkeeping rather than judgement —
  the same reasoning that makes cascade the runner's decision. It is narrow by
  construction: never for an unflagged trigger (only `assign_event` records
  where the agent put anything), never without a version advance (an unchanged
  instance means nothing happened), never over an assignment the agent already
  made. This is the ONE escurel effect the runner performs on an agent's
  behalf; every other one is still a tool the model chose. Without it a real
  harness that wrote the right page and stopped had its work dead-lettered as
  unfinished.
- **Change → event bridge.** `update_page` emits no event, so the cascade
  emitter calls `capture_event` after a confirmed write. The *runner*, not
  the server, decides a write should cascade → the gateway stays
  automation-free, and hop N+1 reuses the exact hop-0 path.
- **Lineage in `provenance`** (no schema migration needed initially):
  `provenance.runner = { root_event_id, parent_event_id, parent_run_id,
  depth, lineage_path: [...], cause, changed_instance, changed_version }`.
- **Run ledger row:** `run_id, tenant, trigger_event_id, content_hash,
  harness, status (pending|running|succeeded|failed|dead_letter), depth,
  root_event_id, parent_run_id, produced_instance, produced_version,
  attempts, created_at, finished_at, reason`.
- **Controls at the dispatch gate:** idempotency (unique `(tenant,
  trigger_event_id)`); dedup (in-flight + `(instance, content_hash)`, where
  the hash covers what the event SAYS — `label_skill`, title, body — and
  suppresses only against a run that reached `processed`, so a failed twin
  still retries);
  depth/budget (`ESCUREL_RUNNER_MAX_DEPTH`, per-root run budget →
  dead-letter `depth_exceeded`); cycle prevention (candidate instance
  already in `lineage_path` → stop `cycle`); per-tenant rate/concurrency
  budget.

## Gateway-side additions (minimal, spec-aligned)

Almost everything is runner-only. The one gateway change needed:

- **Webhook authenticity + tenant identity** *(implemented, #147)*
  ([`../../crates/escurel-server/src/webhook.rs`](../../crates/escurel-server/src/webhook.rs)):
  the POST now (a) carries the gateway's authoritative `tenant_id` in the
  JSON payload (the gateway is single-tenant per indexer, so
  `indexer.tenant()` is the source of truth — the runner reads this for
  `Trigger.tenant`), and (b) when `ESCUREL_WEBHOOK_SECRET` is set, is
  signed with **HMAC-SHA256 over the exact serialized body bytes**, sent as
  the header `X-Escurel-Webhook-Signature: sha256=<hex>`. The body is
  serialized once, those bytes are signed, and those exact bytes are
  POSTed (`content-type: application/json`) so the signature matches what
  the receiver verifies over the raw request body. The runner
  ([`POST /trigger`](../../crates/escurel-runner/src/main.rs)) verifies the
  signature on the raw bytes (constant-time compare) **before** parsing
  the event, returning `401` on a missing/invalid signature when a secret
  is configured; the unsigned dev path stays open when no secret is set.
  Shipped with this spec/contract/ADR update per M7's "deliberately
  extending the contract" rule (see
  [`../adr/0003-capture-webhook-hmac-auth.md`](../adr/0003-capture-webhook-hmac-auth.md)).

Since promoted (workbench backend P1, 2026-09-22): `root_event_id` and
`run_id` are indexed `events` columns the gateway fills from
`provenance.runner` at capture, and every event carries `kind: user |
system`; the runner writes each run's lifecycle back as `escurel:run`
system events (`run-started` / `run-attempt` / `run-finished`, a
best-effort projection of the ledger — see the consumer skill's
`11-event-driven-agents.md`). Still deferred: a gateway change-feed for
`update_page` commits (more automation surface — keep the cascade bridge
in the runner).

**Run transcripts (#822).** Each harness adapter normalises its own
structured stream (claude stream-json, codex `--json` events, gemini's
in-process turns, the echo harness's scripted lines) into transcript
records `{ts, attempt, kind: tool_call|tool_result|message|error|command, name?,
args_digest?, summary}` — one parser per harness: the outcome's `tool_calls`
count is derived from the same records (for claude that replaces the old
`num_turns`, which counted model turns, not calls). Arguments never leave
the runner: `args_digest` is the SHA-256 of the canonical args JSON. Every
`summary` and `name` goes through `escurel_types::redact::scrub` (the one
credential-shape module the pack gate and the gateway's tool-call summaries
share), with the run's own bearer passed as a literal, then is cut to 200
characters. The runner concatenates every attempt's records, uploads the
JSONL with the agent-scope tool `put_run_transcript` (only the run's own
bearer, or a runner's own `escurel:runner` / admin credential; 2 MiB cap; content-addressed
via `LaneStore::put_blob`), and names the blob on `run-finished.transcript`.
`fetch_blob {run_id}` reads it back through the `run-finished` event's ACL.
The gateway tracks transcript blobs in a `run_transcripts` table so its
periodic sweep deletes transcripts and never a document blob. Retention is
the tenant's `transcript_retention_days` (`tenant_update`, `escurel admin
tenant update --transcript-retention-days <n>`) where set — it takes
precedence over the gateway's `ESCUREL_RUN_TRANSCRIPT_RETENTION_DAYS`
(default 90), and `0` means forever in either — and a tenant cleared back to
inherit (`--clear-transcript-retention`, or `null`) uses the gateway's again.
Not yet: transcripts for `agy` / `muse` / `openai` / `delegate`.

The gateway stays automation-free: it still only *notifies*; the runner
still owns every decision to *act*.

## Chat runs (governed chat agent)

A chat turn is an ordinary event — no new event kind, no server-side
execution path. Its `provenance` names a page-bound group
(`chat_group_id: "page-chat:v1:…"`) and the person's turn (`user_msg_id`,
optional `focus` page ids). The runner, not the server, makes it a chat
run:

- **Identity.** The run token is minted for the asker (the event's
  server-stamped `captured_by`, captured as themselves) with the run claims,
  never as `agent:<skill>` with the runner's grant: a chat run reads exactly
  what the asker may read. A static-bearer runner cannot mint it; chat runs
  then fail with `chat_requires_run_tokens`.
- **Corpus.** `chat_corpus()` ships the owner-only, page-bound
  `conversation` skill and the `chat` skill whose body is the agent's
  instructions (`autonomy: review`); `examples/chat/seed/` is the same pages
  for `ESCUREL_SEED_DIR`.
- **Packaging.** Chat mode replaces "fold the event into the instance": the
  chat skill's body plus a chat framing, and as input the recent turns, the
  bound page and the focus pages — all read with the run token, all wrapped
  as `<untrusted>` data. Tools: `REVIEW_TOOLS` minus `append_message`, so
  writes are drafts and the harness cannot post.
- **The reply.** The runner appends one `assistant` turn per run with the run
  token, which the gateway's reply rule (#785) accepts unchanged:
  `msg_id = run:<run_id>:reply`, metadata `{status, drafts, cited,
  user_msg_id}`. Every terminal — answered, failed, cancelled — gets a turn.
- **Lane.** Chat triggers dispatch on a separate bounded lane
  (`ESCUREL_RUNNER_CHAT_CONCURRENCY` loops of the same dispatch path, with
  `CHAT_TIMEOUT` / `CHAT_MAX_ATTEMPTS`), so a question is never queued behind
  a long run. Admission (ledger, depth, cycle, budget, quota) is the same
  gate; the serial lane and its workflow semantics are untouched.
- **Dedup.** The ledger keys a chat run on `(chat_group_id, user_msg_id)`
  instead of the content hash: identical words are two turns; a second event
  for the same turn is refused.

## Concurrency / safety / failure model

- **At-least-once delivery, effectively-once processing** via the ledger's
  unique key + content-hash dedup. No exactly-once pretence (it is not
  achievable across an unreliable webhook + an autonomous harness).
- **Retries** with backoff up to an attempts cap; `assign_event` /
  `update_page` are idempotent enough to converge after a partial success.
- **Dead-letter** for exhausted retries / depth / cycle / unparseable
  output, or a permanent failure; the originating event is left in the inbox, and only an operator `requeue` / `retry` re-drives it;
  a DLQ list/requeue path on the runner.
- **Quotas:** per-tenant runs/min + max concurrent runs; a global harness
  subprocess cap (subprocesses are heavy).
- **Auth & tenancy:** a fresh per-run tenant-scoped short-TTL JWT (one
  tenant per token claim, per [`../spec/protocol.md`](../spec/protocol.md));
  an isolated per-run working dir (mandatory for Codex's full-auto write
  behaviour); the webhook secret is the only ingress trust anchor.
- **Graceful shutdown** (SIGTERM drain) + **crash recovery** (durable
  ledger; on restart reconcile `pending`/`running` by read-back against the
  gateway; the poller backstops anything lost).

## Definition of Done (binding on every work-item)

Red → green → refactor, in that order (CLAUDE.md principles 1 + 2):

1. **Red** — write the work-item's real integration test *first*; confirm it
   fails for the named behaviour (not a compile error, not a missing
   fixture).
2. **Green** — implement the minimum to pass.
3. **Refactor** — tidy with the test green.

The **only** accepted Definition of Done is a **real, no-mock integration
test** exercising the **real escurel interface, real data, and real
requests**: a real `escurel-test-support::EscurelProcess` gateway, a real
DuckDB file, real `/mcp` JSON-RPC over the wire, real `FixtureBuilder` data,
and — for harness work-items — a **real harness subprocess** (the
echo-harness is a real binary; the real-LLM adapters drive the real `/mcp`,
and a skip-only env-guarded run does not satisfy DoD). **No `mockall`, no
test doubles, no stubbed transport** at the boundary a work-item covers. If
the real component cannot be exercised from a test, the work-item is not
done. The named test ships in the same PR as the code, and all four local
gates are green (`cargo fmt --check`; `cargo clippy --workspace
--all-targets -- -D warnings`; `cargo test --workspace --all-targets`;
`cargo build --workspace --release`).

## Work-item breakdown (proto-epic → future sub-issues)

Each item is a future sub-issue with a one-line scope + the no-mock
integration test that proves it (real `EscurelProcess` + real DuckDB + real
`/mcp`, per [`../../CLAUDE.md`](../../CLAUDE.md) principle 2; a tiny real
"echo harness" stub binary stands in for a live LLM at the boundary — still
no `mockall`).

1. **Runner skeleton + crates** — scaffold the three crates. *Test:*
   release build green; bin starts, binds, answers `/healthz`.
2. **Webhook listener + Trigger** — `POST /trigger`, `202`. *Test:*
   `EscurelProcess` with `ESCUREL_WEBHOOK_URL` → runner; `capture_event`;
   assert the normalised trigger is received.
3. **Gateway webhook auth + tenant identity** (gateway PR, **done #147**) —
   HMAC-SHA256 signature (`X-Escurel-Webhook-Signature: sha256=<hex>`) over
   the body + `tenant_id` in the payload. *Test:* the gateway delivers a
   payload with the right `tenant_id` and a valid signature
   (`escurel-server/tests/webhook.rs`); the runner rejects a wrong /
   tampered / missing signature with `401` and accepts a valid one with
   `202`, reading the tenant from the payload
   (`escurel-runner/tests/trigger.rs`).
4. **Inbox poller + convergence/dedup** — periodic `list_inbox`. *Test:*
   webhook unset → the poller drives it; both on → exactly one run.
5. **Run ledger + idempotency** — durable ledger; unique `(tenant,
   event_id)`. *Test:* deliver the same event twice → exactly one terminal
   run.
6. **Context packager** — skill-as-instructions assembly. *Test:* seed a
   skill via `FixtureBuilder`; capture a labelled event; assert the
   `TaskContext` has the skill body + event payload + scoped token.
7. **Harness trait + echo adapter** — the `Harness` trait + a real stub
   harness that does a deterministic `update_page` + `assign_event`.
   *Test:* the first true end-to-end — event → instance materialised + event
   `processed`.
8. **Claude Code adapter** — `claude -p` + `--mcp-config` +
   stream-json in and out. *Test:* env-guarded; assert the expected `/mcp`
   tool calls against the real gateway.
9. **Codex adapter** — `codex exec` in an isolated dir. *Test:* env-guarded;
   instance materialised; no stray files outside the run dir.
10. **Google ADK adapter** — Python ADK runner + `MCPToolset` → `/mcp`,
    feature-flagged. *Test:* env-guarded; fold via real `/mcp`.
11. **Outcome reconciler + read-back + retry** — confirm the effect; retry
    on transient failure. *Test:* inject a transient `/mcp` failure → retry
    then success in the ledger.
12. **Cascade emitter + lineage** — `capture_event` on success with
    lineage. *Test:* a meeting → decision-record chain; assert a second run
    fires with `provenance.runner.depth == 1` + the correct `root_event_id`.
13. **Loop controls (depth/budget/cycle)** — enforce at the dispatch gate.
    *Test:* an A→B→A cascade → stops at the depth limit / cycle detection;
    lands in `dead_letter` with the correct reason.
14. **DLQ + quotas + observability + graceful shutdown** — hardening.
    *Test:* exceed runs/min → throttled; one cascade → a single OTel trace
    across hops; SIGTERM mid-run → drain + ledger consistency on restart.

**Sequencing:** 1→2→3→4→5 (ingest + dedup foundation) → 6→7 (core fold,
first green) → 8/9/10 in parallel (the three real adapters) → 11→12→13
(cascade + safety) → 14 (hardening).

## Critical files (for the implementer)

  — the `McpClient` + `process_inbox_once` pattern the runner core extends
  (fold-only → harness materialisation).
- [`../../crates/escurel-server/src/webhook.rs`](../../crates/escurel-server/src/webhook.rs)
  — the trigger source; needs the auth + tenant-identity addition (item 3).
- `../../crates/escurel-index/src/events.rs` —
  `capture_event`/`assign_event`/`list_inbox`/`list_events`; `provenance` is
  the lineage carrier.
- `../../crates/escurel-types/src/events.rs` — the `Event` /
  `CaptureEventRequest` wire types the runner (de)serialises.
- `../../crates/escurel-test-support/src/lib.rs` — the no-mock harness every
  acceptance test builds on.
- [`../spec/roadmap.md`](../spec/roadmap.md),
  [`agent-interface.md`](agent-interface.md) — the spec/contract to extend.

## Open follow-up

**Promotion cascades since the workbench backend's P2-1 (2026-09-22):**
the runner tails `escurel:review` and cascades a `draft-promoted` event
from the promoted page under the drafting run's lineage, one cascade per
draft. The gap below is kept as the record of why. Still open: a durable
tail cursor (a promotion made while no runner listened is not replayed on
the next boot).

**Open follow-ups from the P2 second-opinion review (2026-09-22).**
(1) Done (H3, 2026-09-22): `events.seq` is the ingestion position; label,
lineage and run listings order and resume by it. (2) Done (H2, 2026-09-22): the tails keep their cursor in the run
ledger and skip requests older than `ESCUREL_RUNNER_TAIL_MAX_AGE`. (3) Done (H4, 2026-09-22): the expiry sweep derives the open
gateway-minted runs from the events; a restart forgets nothing.

*Original finding.* **Promotion did not cascade (found 2026-09-22 by the
workbench backend's end-to-end test).** The header above says "cascade fires on
promotion, because until a human promotes it nothing has landed" — the
first half is implemented (a held write never cascades), the second is
not: `emit_cascade` runs only in the dispatch loop, after a run the
runner itself landed. A human's `promote_draft` / `promote_changeset`
re-enters `update_page` and, since the workbench backend P1, publishes an
`escurel:review` `draft-promoted` event — but no process turns that into
the next hop. The fix is a runner subscriber on those review events
(`event_subscribe { filters: { label_skill: "escurel:review" } }`, with
the poller as backstop) that runs `emit_cascade` for the promoted draft's
page under the original run's lineage; it belongs with the `run-control`
subscriber (workbench backend P2). Until then a review-gated chain stops
at the first human approval.

~~This design introduces orchestration automation that the current spec
explicitly defers to v1.5 ("event-derived state projection"). We keep the
**gateway** automation-free by housing all automation in the separate
runner, but the roadmap/contract should be updated to record that the
projection now exists *as an external runner* (one small doc PR alongside
item 3), so the spec and the code don't diverge.~~

**Done 2026-09-06** — the roadmap's §M7 now names `escurel-runner` as the
projection processor. The invariant this worried about still holds and is
worth restating: the **gateway** remains automation-free. Every decision to
act lives in the runner, which is a separate process with its own
credential; the gateway only ever answers calls.

### Captured skill policy (#888)

Before executing a skill run, dispatch resolves its instructions, autonomy and
skill execution settings in one expansion and persists the captured policy in
`run_policies` in the existing runner ledger. Harness/model selection is recorded
with that policy. Automatic attempts use the captured body and autonomy while
minting fresh credentials and enforcing current gateway authorization on each call.
A skill edit governs subsequent runs, never an in-flight run's automatic attempts.

Run lifecycle events optionally project `provenance.runner.skill_revision`
(`page_id`, `version?`, `sha256`) and `predecessor_run_id`. They never carry the
captured prompt. Failed event delivery does not lose the durable policy. Legacy
runs have no snapshot and must not be labelled pinned.

The existing explicit retry and DLQ requeue controls still create a new run ID
using current behavior, with a durable predecessor link. Restart recovery still
reconciles the orphan and either closes it or leaves it failed for a **new** poller
run; it does not resume the old harness. Recovered completion events use retained
revision metadata where available. This preserves the existing retry policy.

Retention is the lifetime of the runner ledger: captured policies survive terminal
states and admission-row replacement on retry. The ledger is runner-private,
contains no token or provider credentials, and is owner-readable/writable on Unix.
Deploy its directory on a protected owner-only volume (including DuckDB WAL and
backups); removing the ledger also removes retained instruction history. Do not
serve or copy its snapshots into run events. Page history currently exposes time
snapshots rather than an exact revision lookup, so the VS Code view reports retained
instructions as unavailable and keeps current-skill navigation separate.

On Unix, snapshot capture refuses a ledger whose **parent directory** permits group
or other access, protecting both the database and its WAL. New runner-created
parent directories use mode 0700; shared existing directories are never chmodded.
For development in a shared/readable repository, set
`ESCUREL_RUNNER_LEDGER_PATH=./.runner-private/ledger.duckdb`. For containers, use
`/data/runner-private/ledger.duckdb` or provision the existing ledger directory as
owner-only. Move an existing ledger and its WAL together while the runner is stopped;
never discard admission history to change paths. The error identifies the directory.
Hashes include `hash_kind` (`stored_markdown` or legacy-gateway `effective_skill`),
so clients never compare a canonical expanded-content hash with stored Markdown bytes.

### Governed instruction experiments

`escurel-skill-improvement` is an ordinary captured request routed with runtime
requirements to the source runner's existing ledger identity. Its gateway binding
fixes the source run, unchanged stored skill hash, owner-reviewed acceptance suite,
harness/model and bounded attempt configuration. The runner retains proposal
attempt reservations and the first valid proposal in its existing private policy
ledger so recovery cannot silently spend another proposal budget or revise a
candidate after seeing acceptance cases. Completed evaluation receipts are retained
before publication; a publication retry reuses the same result without rerunning
the model. Proposal and receipt immutability apply across runs of the same request.

The first implementation evaluates text-only instruction changes. In-process
harness adapters opt into a single-turn, bounded, tool-free call; subprocess
harnesses are unavailable. The model receives neither MCP credentials nor tools.
Baseline and candidate use the same bound fixtures/settings; case assertions are
deterministic string checks, while model outputs remain stochastic. Results report
samples and available usage, without statistical quality claims. Provider failures
can leave usage unknown.

Candidates use existing held drafts, preserve all frontmatter, and retain the
original requester for separation of duties. The source runner's service records
one immutable `escurel:skill-evaluation` event per request. A passing result is
necessary for human promotion, not authorization to self-promote. The gateway
rechecks exact candidate/base/suite/configuration identity under the ordinary page
write gate; it does not automatically merge evaluated instruction changes. A
changeset containing an unevaluated candidate is refused before any member lands.
Request, result and descendant bookkeeping inherit the request's private boundary.
An exact repeated experiment returns the existing result; new evidence or a
changed curated suite/base defines another experiment. There is no automatic
publication, new-skill synthesis, or separate learning scheduler.
