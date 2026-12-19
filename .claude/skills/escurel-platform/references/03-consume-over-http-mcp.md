# 03 — Consume over HTTP (MCP)

The language-agnostic path. Any runtime (Python, TS, Go, …) talks to a
tenant over **MCP-over-HTTP** — the tool surface from `references/02`.
Canonical wire spec: `docs/spec/protocol.md`
(§MCP-over-HTTP framing, §Shared types).

## MCP-over-HTTP (`POST /mcp` on `:8080`)

Standard **JSON-RPC 2.0** envelope; each tool call is `tools/call`:

```jsonc
// → POST /mcp   (Authorization: Bearer <token>)
{
  "jsonrpc": "2.0",
  "id": 1,
  "method": "tools/call",
  "params": {
    "name": "search",
    "arguments": { "q": "acme churn", "k": 5, "page_kind": "instance" }
  }
}
```

```jsonc
// ← 200 OK
{ "jsonrpc": "2.0", "id": 1, "result": {
    "content": [ { "type": "text", "text": "10 hits for \"acme churn\" …" } ],   // short human summary
    "structuredContent": { "hits": [ … ], "granularity": "block" },               // the typed payload
    "isError": false } }
```

Read **`result.structuredContent`**: it is the tool's typed payload; `content[0].text` is only a short
summary for text-only clients. A refusal answers `isError: true` with `structuredContent.issues[]`
(`code`, `message`, `suggestion?`) — never an empty success.

- **Discovery:** `tools/list` is **role-scoped**. Every entry carries a
  `scope: "agent" | "admin"` label; an agent-role token receives only
  the `scope: "agent"` subset (52 tools — the ones it can actually
  call), while an admin token sees the whole surface (the total is pinned
  in references/02). Calling an
  admin tool without the role is still refused at dispatch (`-32001`).
- **Tool profiles (`ESCUREL_MCP_TOOL_PROFILE`, `?profile=`, `X-Escurel-Profile`):**
  Set `ESCUREL_MCP_TOOL_PROFILE` (`full` \| `agent` \| `knowledge` \| `personal`,
  default `full`) or pass `POST /mcp?profile=<name>` / `X-Escurel-Profile: <name>`
  to narrow the advertised and callable tool surface (`personal` = 10 core tools
  with compact descriptions in < 8 KB; `knowledge` = 15; `agent` = all
  `scope: "agent"` tools). Per-request overrides may only **narrow**, never
  widen, the server baseline or caller role; out-of-profile `tools/call`
  requests fail closed with `-32001` (`profile_restricted`). Note that `?profile=`
  (and `X-Escurel-Profile`) scopes only the `/mcp` JSON-RPC tool surface, whereas
  REST endpoints (`/ingest`, `/ingest/upload`, `/blob/{page_id}`, `/openapi.json`)
  are governed by bearer auth and per-instance ACLs.
- **Errors:** JSON-RPC error envelope
  (`error: {code, message, data?}`). Branch on `error.data.code`
  (stable strings: `admin_required`, `unknown_session`,
  `event_not_found`, `already_assigned`, `read_only_replica`,
  `quota_exhausted`, `store_unavailable` (retryable), `store_changed`, `store_unsequenced`, `store_codec`, …) and honour `error.data.retryable` — never parse
  `message` wording.
- **A refused tool call is `isError: true`, not a transport error — check it before you read anything.**
  A domain refusal (an ACL denial, `invalid_limit`, `field_not_filterable`, `query_not_found`,
  `endpoint_not_registered`, a write that fails validation, …) is a normal `result`:
  `{content: [<short summary>], structuredContent: {ok: false, issues: [{severity, code, location,
  message, suggestion?}]}, isError: true}`. **Never read `structuredContent` fields blindly.** On a
  refusal they are NOT the tool's answer, and a client that decodes the payload into its response type
  gets an EMPTY SUCCESS (no instances, no rows) that looks exactly like "there is nothing there": a
  silent partial read after a denial. Open every `tools/call` result in one place: if `isError` (or
  `ok === false`) → raise the `issues`; else use `structuredContent`. The write tools (`update_page`,
  `create_draft`, `promote_*`, …) and `validate` put `ok`/`issues` in their own typed answer, so for
  those `ok: false` IS the result to branch on. The Rust client raises `Error::Refused` for a refused
  read and returns the typed answer for those; the VS Code client throws `EscurelError` (`refused`,
  `forbidden`, …); the Dart client throws `EscurelToolException`; the CLI prints the issue and exits
  non-zero. The Rust helpers live in `escurel_types::call_result`.
- **Streaming:** there is none — no SSE, no chunking, no `GET /mcp` event
  stream. Every response is a single JSON body; large blobs come back
  base64 in `fetch_blob`, capped at 25 MiB. Poll, or use the WS
  `event_subscribe` push (`references/11`) for event-driven wake-ups.
- **Auth:** `Authorization: Bearer <token>` on every call (`references/08`).
  Argument names match `protocol.md` exactly; note the wire field names
  differ slightly from the contract's prose (e.g. `q`/`k` not
  `query`/`top_k`) — trust `protocol.md`.

JSON-bearing fields (`frontmatter`, `rows`, `params`) are **real JSON
objects/arrays on the wire**, not encoded strings. (Early versions carried
`frontmatter_json`-style string fields; that era is over — nothing needs a
second parse.)

A minimal client is just an HTTP client that POSTs that envelope and reads
`result.structuredContent`. If your runtime has an MCP SDK, point it at `/mcp` and call the
tools by name (stock SDKs' `listTools()` work since skill 0.19.0; against an older gateway the
`execution` string on each tool fails the SDK's validation — hand-roll the POST there). For an agent harness, this is the surface the in-tenant
`escurel` meta-skill (`references/01`) describes to the model.

## Which surface?

- **HTTP/MCP** — smallest dependency footprint; works from anything that
  can POST JSON; the natural choice for agent harnesses and non-Rust apps.
  It is the sole wire transport; the Rust `escurel-client`
  (`references/05`) is a typed wrapper over it.

For a Rust backend, prefer `escurel-client`. For everything else, HTTP/MCP
or the CLI (`references/04`) is the least-friction path.

`get_run_tool_calls` can include optional structured `output` on each row:
`{disposition: committed|proposed|discarded|unconfirmed, page_id?, version?, draft_id?, branch?, base_page_id?, current_unavailable?}`.
References are recorded even with `ESCUREL_TOOLCALL_DETAIL=off`, separately from optional summaries for `update_page`, `create_draft`,
`promote_draft`, and `discard_draft`; held writes carry their draft reference. The gateway
filters references by current page/draft ACL and refreshes successful draft outcomes from
Review state. An unsuccessful call remains unconfirmed even if its draft changed later.
Walk `next_after` with bounded pagination to see multi-page work. `coverage: "partial"`
means missing records never prove no changes (historical calls, unsupported tools, best-effort
recording, index rebuilds). Do not infer external commits from transcripts. Failed or cancelled
runs may have committed outputs. Open existing page/Review paths for corrections; no rollback
or exactly-once guarantee is implied.
`delete_page` also records a committed reference; branch writes name the actual overlay.
A changeset's member `create_draft` calls reflect their current review status. Direct changeset
promotion/discard without those creation records, session edits, moves, branch merges, and
external write-back have no structured references yet: inspect their call rows and existing
Review/page views, and keep outcome coverage unknown. No evidence means an unknown headline,
not a zero-change claim. The recorded version and the link to the current page are distinct.

Branch outputs retain the overlay page id, branch and recorded version. The fallback
“Open current base page” opens only a separately ACL-checked current base page; it does
not show historical overlay bytes or imply that the base changed. Missing or inaccessible current
pages/drafts retain the recorded disposition without identifiers or a navigation link.
