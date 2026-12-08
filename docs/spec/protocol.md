# Protocol — MCP/HTTP, WebSocket

HTTP is the sole transport surface. Both transports expose the same
logical surface — the agent tools and the admin endpoints. They
differ only in framing and streaming model. The tool
*semantics* are the contract in
[`../contract/agent-interface.md`](../contract/agent-interface.md);
this doc specifies the *wire shapes*.

## Transport summary

| transport | mount | what it carries | streaming | default for |
|---|---|---|---|---|
| MCP-over-HTTP | `/mcp` | JSON-RPC 2.0 framed as MCP method calls; one HTTP request per call; long-running calls block until done and return the final result | none (blocking) | agents, MCP clients, CLI/TUI, admin/operator tools |
| WebSocket | `/ws` | Bidirectional. Used for live CRDT op streams, presence pings, and search-result streaming | full-duplex | live mode, web client |

Alongside the two tool transports the server also mounts a set of
plain HTTP endpoints (no JSON-RPC framing): `GET /openapi.json`
(an OpenAPI 3.1 document generated from the same `tools/list`
payload, for non-MCP HTTP clients), the liveness/readiness probes
`GET /healthz` + `GET /readyz`, `GET /version`, `GET /metrics` (a
Prometheus scrape, optionally on a dedicated listener), and the
two document-ingest routes `POST /ingest` + `POST /ingest/upload`
(see [Instance backends](#instance-backends)).

**Execution labels (WI-8 / REQ-LABEL-01).** Every `tools/list` entry
carries an additive execution label, `_meta.escurel.execution`:
`"deterministic" | "orchestration"` (not the top-level `execution` field: the MCP spec
defines that as an object, and the official SDK's `listTools()` rejects a string there). `deterministic` = the result is a pure function of KB state +
arguments (reads, queries, validation, bundle builds); `orchestration`
= the call advances loop state (writes, events, sessions, lifecycle).
The default for a new tool is `orchestration` (fail-closed: nothing
masquerades as deterministic compute by omission). This makes the
interlocked-loops "deterministic-first" invariant machine-visible: a
per-phase tool surface can hand a compute step deterministic tools
only.

Auth is the same on both (OIDC Bearer in `Authorization`
header; see [`platform.md`](platform.md#auth)). Tenant resolution
is the same (one tenant per token claim). Quotas apply uniformly.

**Default exposure.** MCP/HTTP and WebSocket are designed for
ingress behind a reverse proxy + authentication terminator
(the proxy may also terminate TLS). The choice of which transports
a particular deployment exposes is per-target; see
[`../deploy/substrate.md §5`](../deploy/substrate.md#5--exposure)
for the substrate-target binding (typically internal/tailnet-only
via kamal-proxy, declared in `apps/registry.yml`).

## Shared types

These are referenced from every tool, expressed as JSON Schema.

### `PageRef`

```ts
{
  page_id: string,        // ULID, canonical id
  slug:    string | null, // mutable human-friendly slug
  skill:   string,        // the skill id this page declares or is an instance of
  page_kind: "skill" | "instance"
}
```

### `Hit`

```ts
{
  page_id: string,
  slug:    string | null,
  skill:   string,
  page_kind: "skill" | "instance",
  anchor?: string,        // only for granularity=block
  snippet: string,
  score:   number,        // RRF-fused (or rerank score when reranking is on)
  similarity: number,     // raw vector cosine similarity of the hit
  frontmatter_excerpt: { [key: string]: any }   // includes description and at if present
}
```

### `WikilinkParsed`

```ts
{
  skill:   string | null,  // null for bare [[id]]
  id:      string | null,  // null for bare [[skill]]
  anchor:  string | null,
  version: string | null,
  alias:   string | null
}
```

### `Issue` (the `validate` / `apply_op` / `update_page` shared shape)

```ts
{
  severity: "error" | "warning",
  code:     string,        // e.g. "unknown_skill", "anchor_missing", "frontmatter_required_key_missing"
  family?:  string,        // stable rule family, see below; absent outside the field-check vocabulary
  location: string,        // e.g. "line:32 col:8" or "frontmatter.at"
  message:  string,
  suggestion?: string
}
```

`family` is a second, additive name for the same finding. `code` never
changes, so clients that match on it keep working; a client that wants one
vocabulary for the field and relation rules switches on `family` instead:

| `code` | `family` |
|---|---|
| `frontmatter_enum_value` | `field_enum_invalid` |
| `frontmatter_field_type` (a date, timestamp or `format: date` value) | `field_date_invalid` |
| `frontmatter_field_type` (any other kind) | `field_type_invalid` |
| `frontmatter_field_range` | `field_range_invalid` |
| `frontmatter_required_key_missing`, `frontmatter_required_key_missing_strict` | `field_required_missing` |
| `field_required_when`, `field_blank`, `field_immutable`, `instance_immutable`, `instance_frozen`, `instance_protected`, `identity_duplicate` | the same name |
| `relation_invalid`, `relation_unresolved`, `relation_cycle` | the same name |

`validate` reports every finding it has. `update_page` refuses a write only
for a deliberately narrow subset — link integrity and page identity — so
that seeding and forward references keep working; see the filter in
`tool_update_page`.

`frontmatter_autonomy_unknown` (error, `frontmatter.autonomy`, skill pages
only) is the one code whose *blocking* is operator-controlled, via
`ESCUREL_AUTONOMY_LINT` = `off` (default) | `log` | `enforce`. `autonomy:`
was unvalidated free-form frontmatter before it was recognised, so blocking
on it by default would make a page that already carries a junk value
unwritable — for *any* edit, not only an edit to that field. `validate`
reports it in all three modes; `log` additionally warns to the operator log
while writing, and leaves the response identical to `off`.

#### Rules a skill declares as data

A skill page can declare validators in its frontmatter; `validate` applies
them to every instance of that skill (and, through `validate_with_pending`,
to instances in a staged batch). Every one is opt-in per skill and blocks
`update_page` once declared, like the typed `fields:` checks. Skills that
declare none are unchanged.

| Declaration | Meaning | Issue code (error) |
|-------------|---------|--------------------|
| `fields[].kind: enum`, `values` | closed value set | `frontmatter_enum_value` |
| `fields[].kind: date`, or `kind: string` + `format: date` | `YYYY-MM-DD` | `frontmatter_field_type` |
| `fields[].min` / `max` | inclusive number bounds | `frontmatter_field_range` |
| `fields[].non_blank: true` | present value not empty or whitespace | `field_blank` |
| `fields[].required_when: {other: value}` or `{other: [v1, v2]}` | required while `other` equals the value, or any one of the listed values (compared as text); the list must be non-empty and hold plain values, else `fields_malformed` | `field_required_when` |
| `fields[].immutable: true` | key cannot change (or be added or dropped) after the page exists | `field_immutable` |
| skill `immutable: true` | page bytes cannot change after the page exists, and the page cannot be archived (`delete_page`) or renamed (`move_page`); the rule follows the page path and the stored page's skill, not only the draft's `skill:` | `instance_immutable` |
| `fields[].kind: link`, `to: <skill>` or `to: [<skill>, ...]` | value is one quoted `[[<skill>::<id>]]` link (or a list of them) to a live instance of `<skill>` (of any listed skill), saved or in the pending batch | `relation_invalid`, `relation_unresolved` |
| `fields[].acyclic: true` (link to the field's own skill) | following the link never returns to a visited instance | `relation_cycle` |
| `fields[].max_items: <n>` (mainly on `kind: link`, any kind accepted) | the value holds at most `n` entries: a list counts its entries, a scalar (one link) counts as one; `n` must be a positive whole number, else `fields_malformed` on the skill page; `list_skills` publishes it as `fields[].max_items` | `field_max_items` |
| skill `freeze_when: {field: value}` or `{field: [v1, v2]}` | while the *stored* page's `field` equals the value (or any listed value, compared as text) the page is frozen; the list must be non-empty and hold plain values | `skill_rule_malformed` if ill-formed; `instance_frozen` on a refused write |
| `fields[].frozen_by_parent: true` (on a `kind: link` field) | an instance whose link points at a frozen page is frozen too; resolved from the stored page, at most 4 links deep | `fields_malformed` if not a boolean or not a link; `instance_frozen` |
| skill `protected: [delete, move]` | `delete_page` / archive and `move_page` of its instances are refused; updates stay allowed; a non-empty list drawn from `delete` and `move` | `skill_rule_malformed` if ill-formed; `instance_protected` on a refused removal |
| skill `unique: [[a, b]]`, or `{keys: [[a, b]], scope: accepted}` | the composite key identifies at most one instance, excluding the page itself; `scope: accepted` counts only instances with `status: accepted` | `identity_duplicate` |
| skill `relation_guard: false` | opt the skill's instances out of the in-use guard on archive and rename | `skill_rule_malformed` if not a boolean |
| skill `lease: {holder, expires, while?}` | its instances are leases: `holder` names the field with the current holder, `expires` the field with the expiry in Unix seconds, `while: {field: value}` the state in which it is live | `skill_rule_malformed` if ill-formed; `lease_fence` on a refused write |
| skill `strict_required_frontmatter: true` | `required_frontmatter` and `required: true` fields must also be non-blank | `frontmatter_required_key_missing_strict`, `frontmatter_required_key_blank_strict` |
| skill `pack: {id, version, sha256}` (or a list) | declares an approved release | `skill_rule_malformed` if ill-formed |
| skill `search: {hidden: true, exact: [field, ...]}` | the skill's instances are left out of a default `search` and found there only by an exact id or `exact` field value (see `search`); `hidden` is a boolean, `exact` a list of field names (a letter or `_`, then letters, digits, `_`, `-`), no other key | `search_invalid` if ill-formed; warnings: `search_exact_unknown` for an `exact` field the skill does not declare (only when it declares any field), `search_hidden_rows` for a hidden `instances: rows` skill |
| instance `pack_id`, `pack_version`, `pack_sha256` | the page claims a release; the hash must equal the declared one | `pack_malformed`, `pack_unknown`, `pack_hash_mismatch` |

**Immutable instances and removal.** An instance of a skill declared
`immutable: true` is never changed, archived or renamed. `delete_page` and
`move_page` refuse it with `instance_immutable` (family `instance_immutable`) for
every role, before the in-use guard runs. An archive that arrives as an
`update_page` with `archived: true`, as a draft, or as a changeset member is a
byte change and is refused the same way; a changeset that carries one lands
nothing. A field-level `immutable: true` is not affected: it freezes one key,
not the page's existence. `purge_page` remains the operator's erasure act and
only acts on a page that is already archived.

**Frozen instances.** `freeze_when` makes a page read-only by data. While the stored page's
field holds a declared value, `update_page`, `delete_page`, `move_page`, an archive through
`update_page`, `create_draft` for it, and a changeset member for it are refused with
`instance_frozen` (family `instance_frozen`), for every role including admin and operator. The
check reads the stored page, so the write that sets the freezing value is allowed and the next one
is not, and a write cannot lift its own freeze: reopening a frozen page is refused too. A freeze
answers before `instance_immutable`, `instance_protected` and `relation_in_use`, and a lease fence
(`lease_fence`) is judged before a draft's content is. With `frozen_by_parent: true` on a link field,
the children of a frozen page are frozen through that link: a stored child whose link points at a
frozen page is refused, and so is a new child created under one, or an existing child re-pointed at
one. A chain is followed at most 4 links (a page 5 or more links below a frozen page is not frozen
by it); a link cycle ends at that bound. Each check reads the page and walks its parents by id, at
most one page read per link and level, never a scan: O(links x 4). In a changeset the pending
parent pages count, so a batch cannot create a frozen parent and a child under it. A freeze ends by
editing the skill page (`freeze_when` removed or changed, subject to the skill page's own
write rights) or by an operator-level restore of the page (`tenant_import`); there is deliberately no
instance-level override, and `purge_page` does not apply because a frozen page cannot be archived.
Session edits (`open_session`/`apply_op`) and branch overlays are not covered.

**Protected instances.** `protected: [delete, move]` refuses removal of a skill's instances while
leaving updates alone. `delete` covers `delete_page` and an archive that arrives as `update_page`
with `archived: true` (a page that is already archived, or is created archived, is not an archive),
as a draft or as a changeset member; `move` covers `move_page`. The refusal is `instance_protected`
(family `instance_protected`), for every role including admin and operator. It is the same check
as the immutable removal check, and the order of refusals is `instance_frozen`, `instance_immutable`,
`instance_protected`, then `relation_in_use`. A changeset drafted before the skill began to protect
its instances lands nothing. `purge_page` is not covered (it only acts on an archived page).

**In-use guard.** A link field declared with `to: <skill>` (every skill of a `to:` list) also protects its
target. `delete_page` (archive) and `move_page` (rename) refuse with
`relation_in_use` while another live instance holds such a link to the page;
the result carries `referrers` (up to 20 `{page_id, field}`, sorted) and
`referrers_total`. Only declared fields count: a wikilink in the body or in an
undeclared field is not guarded. The target's skill opts out with
`relation_guard: false` (a non-boolean value is `skill_rule_malformed`). Archived
instances, other scenarios and the page itself do not count. A draft whose
content sets `archived: true` is judged the same way when promoted, and a
changeset is judged as a batch: a referrer the same changeset archives or
re-points does not block, one it creates does. A blocked changeset lands
nothing. A direct `update_page` with `archived: true` on a live page is guarded the same way,
judged against the saved corpus (another staged draft is not a referrer) under the page-write gate;
a page that is already archived, a page created archived and a branch overlay write are not
archives of a live page. Changeset members are not re-judged one by one when they land (the
pre-flight judged the batch), and neither are the pages a branch merge writes. Order of refusals
on a write: `instance_frozen`, `instance_immutable`, `instance_protected`, then `relation_in_use`.

**Lease fence.** `create_draft` and `discard_changeset` accept `lease:
{page_id, holder}`. The write is stored only while the page at `page_id`
belongs to a skill that declares `lease:` and names `holder` in its holder
field, is unexpired and, if declared, in its live state; otherwise it is refused
with `lease_fence` and nothing is written. The check and the write share the
page-write gate, so a takeover that updates the lease page cannot interleave.
It is a single-gateway guard, not a distributed lock. A worker that may have
been replaced sends its fence with each write.

Malformed declarations are reported on the skill page: `skill_rule_malformed`
(`immutable`, `freeze_when`, `protected`, `strict_required_frontmatter`, `unique`, `pack`) and
`fields_malformed` (per-field attributes), both blocking; `unique_field_unknown`,
`field_required_when_unknown` and `field_format_unknown` are warnings.

`validate_with_pending(page_id, content, pending)` takes `pending`, a map of
page id to content for the other staged pages. A link may resolve to one of
them and an identity may collide with one; the caller validates each staged
member and orders promotion so dependencies land first.

### `FilterClause` (used by `search`)

```ts
type FilterValue =
  | string | number | boolean | null
  | { ">=" : any }   // operator-wrapped value
  | { "<=" : any }
  | { ">"  : any }
  | { "<"  : any }
  | { "in" : any[] }
  | { "not": any }   // value-level negation

type Filter = { [frontmatter_key: string]: FilterValue }
```

This filter syntax is intentionally minimal — agents express
date-range queries (`{at: {">=" : "2026-04-01"}}`),
enumerations (`{status: {in: ["open", "in_review"]}}`), and
null-checks (`{prev_review: null}`) without learning SQL. The
dispatcher translates the filter to a DuckDB prepared statement;
unknown keys, unknown operators, or type-mismatched values
return `Issue` rows rather than dispatching.

## Agent surface

The agent tools, grouped by axis. Inputs and outputs given as JSON
Schema. (The full non-admin agent surface is ~22 tools — the read /
write / event / session tools below plus `fetch_blob`, `query_instance`,
`write_instance`, `list_snapshots`, `append_message`, `list_messages`;
admin/operator tools are in [Admin surface](#admin-surface).)

### Read tools

Several read tools share two optional overlay/time-travel params:

- **`scenario`** *(string)* — a **what-if overlay**. Absent/null reads
  the base corpus only; a named scenario reads `base ∪ overlay`, the
  overlay winning per slug. Accepted by `expand`, `resolve`,
  `neighbours`, `search`, and `list_instances`.
- **`as_of`** *(RFC 3339 string)* — a time-travel cut; state/edges/
  blocks born after it are excluded (see the M7 note under `expand`).
  Accepted by `expand`, `neighbours`, `search`, and `list_instances`.

#### `search`

```jsonc
// request
{
  "q": "Acme renewal risk",          // single query; provide this OR `queries`
  "queries": ["Acme renewal", "Acme churn risk"],  // optional; 2–8 phrasings
                                     // fused (RRF) into one ranking
  "k": 10,
  "granularity": "block",            // "block" | "page", default "block"
  "page_kind": "any",                // "skill" | "instance" | "any"
  "skill": "customer",               // optional filter; pushes link_skill predicate to DuckDB
  "filter": { "at": { ">=": "2026-04-01" } },  // optional frontmatter filter (FilterClause)
                                               // (events use this to time-window)
  "page_id": null,                   // optional; restrict search to one page's blocks
  "as_of": null,                     // optional RFC 3339 time-travel cut
  "scenario": null                   // optional what-if overlay
}
// response
{ "hits": [Hit, ...], "granularity": "block" }
```

Provide exactly one of `q` / `queries` (at least one non-empty string).
`filter` is the `FilterClause` shape. It is
applied **after** vector + FTS retrieval as a metadata
post-filter, so it doesn't degrade recall; only the response is
narrowed. Useful for "find recent meetings about Acme":
`search(q='Acme', skill='meeting', filter={at: {">=":
"2026-04-01"}})`.

**System skills are left out by default (#845).** The skills escurel seeds
into every tenant (`escurel`, `escurel-agent`, `escurel-runtime`,
`escurel-chat-channel`) are excluded from a search that names no `skill` and
no `page_id`, before the top-`k` cut, so the hits are tenant content. Name
one with `skill` (for its skill page, with `page_kind: "skill"`) to search
it; `resolve`, `expand` and `list_skills` always reach them.
The `escurel-` skill-id prefix is reserved for them: a tenant skill page with
such an id is refused on write with `skill_id_reserved` (#857).

**A skill may hide its instances from default search.** A skill page that
declares `search: {hidden: true}` keeps its *instances* out of a search that
names no `skill` and no `page_id`: out of the native lane (both arms, before
the top-`k` cut) and out of the SQL-view and rows lanes, so the top `k` is filled
with other content. The skill page itself is catalogue and stays searchable.
Such a search still returns a hidden instance when a query variant, trimmed
and compared case-insensitively, **equals**

- its page id (`markdown/instances/<skill>/<id>.md`),
- its slug or frontmatter `id`, or
- the value of one of the fields listed in the skill's `search.exact`, when
  that value is a scalar (string, number or boolean, compared as text).
  List and mapping values never match.

These exact hits come first, ahead of the fused ranking (their `score` is set
above the best fused score), and count towards `k`. They are page-grain (no
`anchor`, no `similarity`, whatever the `granularity`). They are read with one
query over the stored pages, bounded at 200 rows with identity matches (page id,
slug, `id`) read first, then pass the same per-instance read ACL as every lane
(INV-ACL-FUSION) before the cut to `k`, and honour `page_kind` (none for
`skill`), `filter`, `as_of` and `scenario` as the native lane does. A substring
or a non-`exact` field does not reveal a hidden instance. The lookup covers
page-backed instances (markdown, `sql_view`); the rows of an `instances: rows`
skill are not pages, so a hidden rows skill is reached only with `skill:` or
`list_instances` (declaring it is the warning `search_hidden_rows`). `hidden` is
about ranking, not access: the instances stay readable through `skill:`,
`resolve`, `expand` and `list_instances` by whoever may read them. `search` with
`skill: <hidden skill>` searches its instances as before; `resolve`, `expand`,
`list_instances` and `query_instance` are unaffected. `list_skills` publishes
the setting as `search_hidden: true` and `search_exact` (omitted when unset).

**The SQL lane matches literally (#856).** A `sql_view` instance is a
candidate when one of its `search_text` columns contains `q`
(case-insensitive); `%` and `_` in `q` are ordinary characters.

#### `resolve`

```jsonc
// request
{ "wikilink": "[[customer::acme-corp]]", "scenario": null }
// response
{
  "parsed": WikilinkParsed,
  "page": PageRef,         // or null if not found (or ACL-denied)
  "exists": true
}
```

Returns the parsed link plus the resolved page metadata.
`resolve` does NOT fetch the body — that's `expand`.

#### `expand`

```jsonc
// request
{ "page_id": "01HXMQ...", "as_of": null, "scenario": null, "full": false }
// response
{
  "page": PageRef,
  "frontmatter": { ... },         // full frontmatter
  "body":   "...markdown body...",
  "blocks": [ { "anchor": "blk-acme-signals", "content": "..." }, ... ],
  "wikilinks_out": [ WikilinkParsed, ... ],
  // external-backend instances only (see Instance backends):
  "backend_projection": null,      // sql_view: { view, rows, source, truncated, issue? }
  "chunks_total": null,            // document: total chunk count
  "chunks_truncated": false        // document: blocks are a bounded lead of chunks_total
}
```

`scenario` is the what-if overlay and `as_of` the time-travel cut
(shared read-tool params, above). `full` *(bool, default false)*
is a `document`-instance knob: when true `expand` returns **every**
chunk block (the single-document detail / heatmap view) instead of
the bounded lead — `chunks_truncated` is then always false.

**Not yet implemented.** An earlier draft returned a
`snapshot_version` field (the replayed CRDT snapshot marker); the
current builder never emits it. Use `list_snapshots` to enumerate an
instance's replayable `taken_at` points.

**Historical state (M7).** `as_of = T` (RFC 3339) reconstructs the
instance **as it was at T**: when the page has a CRDT snapshot taken
at-or-before T, that snapshot is materialized + re-parsed (so the
returned `frontmatter`/`body` are the historical values — the
projection of its events up to T). A page with no snapshot history at-
or-before T falls through to the `at_ts` birth filter (returns the page
when born, `null` when not). This extends the v1 rule that markdown
instances ignore `@version` silently — markdown instances with a
seeded snapshot history now honour the time cut.

- **`list_snapshots`** *(read)* — `{page_id}` → `{snapshots: [taken_at,
  …]}`, the RFC-3339 timestamps of an instance's snapshot history,
  oldest first. These are the discrete points `expand(as_of=T)` can
  replay — the "state over time" version markers in the instance view.
  Follows the page's own read ACL, exactly like `list_op_authors`:
  denial is absence, not error — a page you may not read reports the
  same empty history as a page that does not exist (no existence
  oracle).

- **`list_op_authors`** *(read)* — `{page_id}` → `{page_id, ops:
  [{op_id, hlc, applied_at, principal}, …]}`, oldest first: who wrote
  each live-editing op on the page (escurel#357 / CR-6). `principal` is
  the subject the gateway verified for the `apply_op` (or WS `op` frame)
  that carried it — **not** the Loro peer id in the op payload, which
  identifies a device rather than a person. `null` for ops applied before
  the gateway recorded a principal. Ops already subsumed by a snapshot
  and swept by `compact_lanes` are gone, so this is the retained tail of
  the history. Returns no op bytes.

  Gated on the page's own read ACL (`may_read_instance`, the predicate
  `expand`/`search`/`list_instances` share): authorship is metadata about
  the page, and in a shared tenant "who touched this instance" is exactly
  what an instance `acl:` block exists to keep inside its engagement.
  Denial is **absence, not error** — a denied caller gets the empty
  history a page with no ops returns, so the refusal is not an existence
  oracle.

  The page-level counterpart is `expand`'s `page.last_written_by`: the
  verified principal behind the page's most recent whole-page write.
  `null` on an `as_of` read — a CRDT snapshot stores document bytes, not
  an author, and reporting the current writer against a past state would
  be a plausible-looking lie.

For events: `expand` returns the full body of an event instance
including any narrative text and follow-up links. Anchor support
is the same as any other instance.

#### `fetch_blob`

```jsonc
// request
{ "page_id": "01HXMQ..." }
// response
{
  "blob": {                        // or null (see below)
    "page_id":      "01HXMQ...",
    "content_type": "application/pdf",   // sniffed (pdf / docx / pptx / xlsx / text)
    "size":         104857,
    "bytes_base64": "JVBERi0x..."        // the original retained file bytes
  }
}
```

Returns the **original retained file** behind a `document`-backed
instance (the blob named by `backend_ref.blob_id`), base64-encoded with
a sniffed content type, for a faithful client-side preview of the
source document. `blob` is `null` for a non-document page, a missing
page, or an instance the caller may not read (ACL-mirrored on `expand`;
existence is not leaked). The transfer is capped at 25 MiB.

#### `neighbours`

```jsonc
// request
{
  "page_id":  "01HXMQ...",
  "direction": "both",             // "in" | "out" | "both"
  "link_skill": null,              // optional single skill filter
  "as_of": null,                   // optional RFC 3339 time-travel cut
  "scenario": null                 // optional what-if overlay
}
// response
{
  "edges": [
    {
      "src_page": "01HX...",       // source page id
      "dst_page": "01HY...",       // destination page id
      "link_skill": "meeting",
      "link_version": null,
      "dst_anchor": null           // anchor on the destination, if the link targets one
    },
    ...
  ]
}
```

Edges whose other endpoint is an owner-private instance the caller
cannot read are dropped (fail-closed ACL).

**Not yet implemented.** The request keys `link_skill_in` (a
multi-skill array) and `order_by` (a `<field> <asc|desc>` sort on the
target's frontmatter), and the edge fields `anchor` /
`src_anchor` / `target_frontmatter_excerpt`, are not accepted/emitted
by the current dispatcher — a caller that sends the extra request keys
has them silently ignored.

#### Provenance graph (`provenance_ancestry` / `provenance_report`)

Bounded, read-only traversals over the provenance graph
([ADR-0010](../adr/0010-project-memory-provenance-graph.md)). Where
`neighbours` is one-hop, these walk multi-hop paths over the derived
`resolved_links` view (which resolves each wikilink's slug to a real
`page_id` and exposes the relation *kind* — the frontmatter field name,
e.g. `derived_from`, `motivated_by`). They are **parameterized and
bounded** — the agent supplies named scalars and an allow-listed
`relations` filter, never SQL — and every returned instance is
ACL-filtered fail-closed (a hop/row that crosses an owner-private page
the caller can't read is dropped; a path query through a private
node reports `reachable: false` with no path, never leaking existence).
`max_hops` is clamped server-side (≤ 12). The engine runs on stock
DuckDB recursive CTEs; a DuckPGQ `MATCH` backend sits behind a reserved
seam, gated on the extension becoming available for the pinned DuckDB
(currently unavailable — see the discovered note).

```jsonc
// provenance_ancestry — "everything this rests on" (up) / "…derived from it" (down)
// request
{ "page_id": "markdown/instances/result/gbm-auc.md",
                                     // aliases: from_page / from_page_id
  "direction": "up",                 // "up" (default) | "down"
  "relations": ["produced_by","uses"], // optional allow-list; empty = all kinds
  "max_hops": 5,                     // optional, default 5, capped at 12
  "as_of": null,                     // optional RFC 3339 source-birth cut
  "to_page": null }                  // optional destination (alias: to_page_id)
// response (no to_page — the classic walk)
{ "hops": [ { "page_id": "…/analysis/gbm-run.md", "skill": "analysis",
             "relation": "produced_by", "depth": 1 }, ... ] }

// provenance_ancestry with to_page — shortest path / reachability between two pages
// request
{ "page_id": "…/result/r.md", "to_page": "…/dataset/d.md",
  "direction": "up", "relations": ["derived_from"], "max_hops": 5 }
// response
{ "reachable": true, "path": ["…/result/r.md", "…/analysis/a.md", "…/dataset/d.md"], "depth": 2 }

// provenance_report — cross-graph reports; kind selects the report
// request:  { "kind": "drift", "skill": null }  // kind: "drift" | "abandoned"
//                                               // (unknown kind → -32602);
//                                               // skill optionally restricts
// response (kind = "drift") — decisions resting on a since-superseded expectation
{ "kind": "drift",
  "rows": [ { "decision_page_id": "…/decision/ship.md", "decision_skill": "decision",
             "expectation_page_id": "…/expectation/churn-v1.md",
             "superseding_page_id": "…/expectation/churn-v2.md",
             "decided_at": "2026-02-06T09:00:00Z",
             "superseded_at": "2026-03-02T10:00:00Z" }, ... ] }

// response (kind = "abandoned") — nodes retired by supersession/abandonment
// { "kind": "abandoned",
//   "rows": [ { "page_id": "…/expectation/churn-v1.md",
//               "skill": "expectation", "via": "supersedes" }, ... ] }
```

(Before the 2026-08-14 surface consolidation these were four tools:
`provenance_path` is now `provenance_ancestry` + `to_page`, and
`expectation_drift` / `abandoned_paths` are `provenance_report` kinds —
note the abandoned rows moved from a `nodes` key to `rows`.)

`provenance_report(kind: "drift")` is the cross-graph "lost context" query: a
`decision` whose `motivated_by`/`addresses` expectation was later
replaced by a `supersedes` revision authored *after* the decision
(`superseded_at > decided_at`). These tools are available for any tenant;
they read whatever provenance relations exist and are most meaningful
with the `project-memory` skill pack subscribed.

#### `whoami`

No arguments. Returns `{subject, tenant, is_admin}`: the verified token subject (the
dev subject on a gateway with no verifier), the gateway's tenant and the admin flag. It is
how a client without an OIDC session of its own learns the subject its page chats are
named by (`page-chat:v1:<sha256(subject)>:<page_id>`).

#### `list_skills`

```jsonc
// request: {}
// response
{
  "skills": [
    {
      "id": "customer",
      "description": "...",
      "required_frontmatter": ["tier", "opened", "status"],
      "optional_frontmatter": ["mrr_band", "owner", ...],
      "is_event_typed": false,      // true iff `at` is in required_frontmatter
      "autonomy": "review",         // "auto" when undeclared; omitted when unrecognised
      "params": [                   // omitted entirely when none are declared
        { "name": "window", "kind": "string", "required": true,
          "label": "Window", "description": "e.g. 30d" },
        { "name": "depth",  "kind": "integer", "required": false }
      ],
      "backend": { "kind": "markdown" },
      "capabilities": { "writable": true, "granularity": "block",
                        "search": "hybrid", "supports_crdt": true }
    },
    {
      "id": "erp_customer",
      "description": "...",
      "required_frontmatter": [...],
      "optional_frontmatter": [...],
      "is_event_typed": false,
      "backend": { "kind": "sql_view" },        // or "document"
      "capabilities": { "writable": false, "granularity": "page",
                        "search": "late_materialized", "supports_crdt": false }
    },
    ...
  ]
}
```

`is_event_typed` is a derived convenience flag (true iff `at` is
in `required_frontmatter`); the agent does not need to compute
it from the field list.

**The catalogue is caller-scoped, and the `acl` block is admin-only**
(#374). Like every other read verb, `list_skills` filters: a skill whose
declared `acl.read` does not intersect the caller's effective groups is
**absent** from the response — denial as absence, never an error, so a
client can trust the catalogue instead of re-filtering it. Two narrowings
keep this from making skills into access-control containers: a skill with
no `acl:` block falls through to the tenant default (`read: [public]` as
shipped) and stays visible to everyone, and the structural `owner` group is
treated as satisfied, so the legacy `visibility: owner` mapping
(`acl.read: [owner]`) never hides a *type* whose *instances* are private.
The admin role bypasses, as everywhere.

The `acl` object itself is projected **only to an admin caller**. Group
names are authorisation metadata, not schema: in a shared tenant they are
named per engagement, so handing every token holder the grant list would
disclose the customer roster and the authorisation topology. A non-admin
row omits `acl` entirely — indistinguishable from a skill that declares no
block. `visibility` and `owner_field` are retained for every caller: they
describe how instances behave and name no group.

`autonomy` reports the human-in-the-loop policy the skill page declares via
its `autonomy:` frontmatter key — `auto` (a write derived from this skill
commits directly), `review` (held for human approval), or `confirm` (as
review, plus an out-of-band notification). Escurel does not enforce the
policy; the gateway stays automation-free. It recognises the key so a
consumer has one declared place to read it from, and so `validate` can
object to a typo at authoring time.

**A skill with no `autonomy:` key is reported as `auto`; the field is
omitted only when the key is present but its value is not one of the
three.** Absent means auto everywhere — the gateway's write gate, the runner
and every client share that one default (owner decision 2026-10-25), so the
gateway says so rather than leave a client to guess. An unrecognised value
must never be reported as `auto`, because a consumer reading `auto` switches
a human gate off — `autonmy: review` silently meaning "commit ungated" is a
data-governance incident rather than a bug. A client treats an omitted
`autonomy` as "hold for review"; `validate` names the unrecognised value. Case and surrounding whitespace are
normalised, so `Auto` and `"  auto "` are both `auto`.

##### Invocation parameters (`params`)

`required_frontmatter` is the shape of the instances a skill **produces**.
`params` is the shape of what one **run** of the skill takes. For an
instance-creating skill the two nearly coincide, which is why the
distinction went unremarked for so long; they part company as soon as the
skill's job is not "make one instance shaped like this" — a report skill
parameterised by window and grouping, a workflow skill taking a target and a
depth budget, an analysis skill taking two instances to compare.

Escurel does not execute skills and never binds these values. It reports
what the page declares, so a client can build an input form from the
catalogue alone without expanding every page.

A skill page declares them either as a **sequence** (the `params:` idiom
query pages already use, and the only form that preserves the author's field
order):

```yaml
params:
  - {name: window,   kind: string,  required: true, label: Window,
     description: 'e.g. 30d'}
  - {name: grouping, kind: string}
  - {name: depth,    kind: integer}
```

or as a **mapping** of name to attributes, whose order is the frontmatter's
key order rather than the author's:

```yaml
params:
  window: {kind: string, required: true, description: 'e.g. 30d'}
```

`kind` is reported as one of `string` | `integer` | `boolean` — deliberately
exactly the A2UI `form` field kinds, so the catalogue renders with no mapping
layer at the consumer. `text` / `int` / `bool` are accepted as synonyms in
frontmatter (that is the spelling authors arrive with from the query-page
`params:` block, where `type:` names a richer, SQL-bound vocabulary), as is
`type:` in place of `kind:`. Case and surrounding whitespace are normalised.
`required:` defaults to `false`; `label` and `description` are omitted rather
than emptied when undeclared, so a client falls back to `name`.

**A `kind:` the server cannot read degrades to `string`; the parameter is
still reported.** This is the opposite of the `autonomy:` rule above, and
deliberately so. There, dropping the value is the safe direction — only an
explicit `auto` may switch a human gate off. Here, dropping the parameter
would delete a possibly-*required* field from a generated form; the run would
then be invoked without it and fail with nothing on the page to explain why.
An over-permissive text box under-validates, a missing box loses data.
`validate` reports the mis-declaration as a **warning**
(`frontmatter_param_kind_unknown`) so the author still learns, without
failing a write for a key that has never been validated. A `params:` block
that is neither shape, or an entry with no `name:`, is an
**error** (`frontmatter_params_malformed`) — there is nothing to degrade to
when a parameter has no name to be passed under.

`params` is **omitted from the response entirely** when a skill declares
none, so every skill page written before this key existed has a
byte-identical row. The key is read on SKILL pages only: on an instance page
`params:` is already taken by `[[query::*]]` pages and is untouched.

`backend.kind` (`markdown` | `sql_view` | `document`) and the
`capabilities` object tell the agent *where* a skill's instances live and
what may be done with them — see [Instance backends](#instance-backends).
A skill that declares no `backend:` block is `markdown` with the writable,
block-grain, CRDT capabilities above (the historical default, so existing
clients are unaffected).

##### Per-instance access control (`visibility` / `owner_field`)

A skill page MAY declare a read policy for its instances:

```yaml
visibility: owner        # public | owner   (default: public)
owner_field: credential  # frontmatter field naming the owning principal
```

- `visibility: public` (the default, and the only behaviour before this
  field existed) — any authenticated caller in the tenant may read an
  instance of this skill.
- `visibility: owner` — an instance is readable only by its **owning
  principal** or the **admin role**. The owner is the verified token
  `sub` that equals the instance's `owner_field` value: either a direct
  value (e.g. `credential` carries the platform `sub`) or a `[[skill::id]]`
  wikilink, resolved to the linked instance's `credential`.

Enforcement is **deterministic** and applied on every read path:
`expand` of a non-owned owner-instance returns `{"page": null}` (absence,
not an error — existence is not leaked); `list_instances` and `search`
**filter out** non-owned owner-instances; the admin role bypasses. The
decision is a pure comparison on the request path — never an LLM, agent,
or classifier. Owner-visibility is reported back on `list_skills` as
`"visibility"` + `"owner_field"`.

Two optional skill declarations refine this:

- `instance_acl: false` makes the skill's own `acl:` authoritative; an `acl:`
  block stored on an instance of the skill is ignored for read and write.
- `chat: {page_bound: true}` lets a chat group named
  `page-chat:v1:<owner_sha256>:<page_id>` be bound to a page of the skill.
  The caller must be admin or hold the SHA-256 (hex) of their own subject as
  `<owner_sha256>`, the page must exist, and the caller must be allowed to
  read it under the skill's ACL. Every other shape of such a group id is
  refused. A write bound to a page revision that finds the page changed
  returns the domain error code `revision_changed`.

  `append_message` on such a group:

  - **Author.** The server stamps `author` with the verified caller subject
    and ignores a client-supplied value. The metadata keys `run_id`,
    `event_id` and `actor` are server-owned: for a run token they carry the
    token's `run_id`, `root_event_id` and `act.sub`; otherwise they are
    removed. Other metadata keys are stored as sent.
  - **Revision guard.** Optional `page_revision_sha256` (SHA-256 hex of the
    page's stored markdown as the caller read it). The check and the append
    run under the tenant write lock; a changed or missing page is
    `-32602` with `data.code = "revision_changed"` (`retryable: false`).
    The argument on a group that is not page-bound is `-32602`.
  - **Run replies.** A run token (`run_id` and `root_event_id` claims) does
    not get the owner or admin rule for page-bound groups. It may append
    only `role: "assistant"`, and only into the group named by its root
    event's `provenance.chat_group_id`, when that event's server-stamped
    `captured_by` hashes to the group's `<owner_sha256>` and the event
    carries no `captured_via` (the person captured it as themselves). The
    caller is either the runner's per-run `agent:<skill>` subject or — for
    a gateway-minted token, whose verified subject is the person who minted
    it — that person. The page must still exist under a page-bound skill and
    be readable by the caller or the person. Everything else is `-32003`.

###### Group ACL (`acl:` block, group ACL v1)

A skill MAY instead declare a **per-CRUD group ACL** — a superset of
`visibility`/`owner_field` (see
[ADR-0004](../adr/0004-rbac-groups.md)):

```yaml
owner_field: author       # still drives the `owner` group
acl:
  read:   [public]
  create: [owner]
  update: [owner, moderator]
  delete: [admin]
```

Each verb lists **group names**. `public` / `owner` / `admin` are
**reserved** special groups (always-present / structural-owner /
verified-admin respectively, and never grantable via a token claim or a
membership row); any other name is a **custom group**, satisfied when it
is present in the caller's `groups_claim` JWT array **or** in the
DuckDB-canonical `group_members` table. An action is allowed iff the
caller's effective group set intersects the verb's list (admin always
bypasses); empty intersection → deny (fail-closed, no deny rules in v1).

A verb omitted from the block, or a skill with neither `acl:` nor
`visibility:`, falls through to the **tenant default** — the
`acl_defaults:` block on the `escurel` meta-skill page, or, when unset,
the shipped default (`read:[public]`, writes `[admin]`) that reproduces
the pre-RBAC behaviour. A legacy `visibility:` field with no `acl:` block
maps deterministically (`public` → open read + admin writes; `owner` →
owner-all), so existing pages are unchanged. **`delete` is enforced as
`update` in v1** (there is no distinct delete operation at the write
boundary). Membership is mutated by the admin-only `add_group_member` /
`remove_group_member` / `list_group_members` tools. `list_skills` reports
the resolved block as `"acl"` **to an admin caller only**, and filters the
catalogue by the skill's `acl.read` for everyone else (#374 — see
[`list_skills`](#list_skills)); `visibility`/`owner_field` are retained for
every caller. *(Capability-tool RBAC is phase 2.)*

Three further keys grant a group more than the CRUD verbs, for a service worker acting on others' requests. They
are read from the skill's block only (no tenant default, no instance override) and never narrow:

- `propose: [groups]` — may `create_draft` an instance of this skill without `create`/`update`. The target must be an
  instance page whose path, incoming `skill:` and stored page agree. Validation and promotion are unchanged.
- `read_events: [groups]` — on the skill a `label_skill` names: may read every event under that label in the tenant
  (objectless, filed, any capturer; under every `ESCUREL_EVENT_ACL` mode), and may `assign_event` such an unassigned
  event into an existing instance it can read, without write on the target.
- `read_referenced: [groups]` — may read an instance of this skill when an event it reads through `read_events`
  names the instance as `[[skill::id]]` in its body (newest 50 mentions are inspected) and the event's capturer may
  read the instance by the ordinary rules (subject and stored membership).
- `reply_into: [groups]` — a role-restricted holder may capture a reply under this skill's label into a root event of
  another label it can read (otherwise a restricted reply keeps the root's label).

The matching gateway restriction is `ESCUREL_AUTH_ROLE_TOOLS` (a role's tool allow-list, refused tools answer `-32001`
`role_restricted`); see `docs/design/service-role-gate.md`.

###### Instance-level `acl:` overrides

An **instance** page MAY carry its own `acl:` block, in exactly the same
shape. It is resolved **per verb, most specific first**: the instance's
block → the skill's block → the tenant default → deny.

```yaml
# markdown/instances/customer_note/hoffmann-1.md
kind: instance
skill: customer_note
id: hoffmann-1
acl:
  read:   [engagement-hoffmann]
  update: [engagement-hoffmann]
```

This is what lets two instances of one shared skill be readable by two
different groups — the account/engagement shape, where the unit of access
is the record and not its author (which is all `owner_field` could
express). Enforcement is the same fail-closed predicate on the same
paths: `expand`, `search`, `list_instances`, `resolve`, `neighbours`,
`query_instance`, the WebSocket attach, and the event bus (a filed event
is exactly as visible as its instance). Denial is **absence**, never a
distinguishable error.

Two deliberate limits:

- An instance block is consulted **per verb**. Declaring only `read:`
  narrows reads and leaves `update`/`create` falling through to the
  skill. Narrowing a write means declaring the write verb too.
- On a **write**, the block that decides is the one on the **stored**
  page, not the one in the incoming content — otherwise a caller could
  authorise its own write by shipping a block that grants itself. A
  `create` has no stored page and therefore stays skill-grained: the
  `create` grant is "may add instances of this type", a skill-level
  claim. (A caller who may `update` a page may, as everywhere, rewrite
  its `acl:` block.)

An instance with **no** `acl:` block resolves exactly as before, so every
page authored before this existed is unaffected and the change needs no
rollout flag of its own. The write half is gated by
`ESCUREL_WRITE_ACL`, which defaults to `enforce`.

A **skill page** (`markdown/skills/*`, or any page whose stored or incoming
frontmatter says `kind: skill`) is outside the instance ACL above: writing
one, or promoting a draft of one, needs `escurel:admin` or a person in a
group named by `ESCUREL_SKILL_ADMIN_GROUPS` (`*` = every writer). Proposing
(`create_draft`) stays open. A refusal is the issue code
`skill_page_needs_admin`; a changeset or branch holding such a page is refused
as a whole. A person in such a group also changes a skill's authority keys
(`acl`, `autonomy`, …; refused otherwise with `authority_keys_need_admin`),
so a new skill that sets them is theirs as well as an admin's; `*` names no
administrators and grants no authority keys.

#### `list_instances`

```jsonc
// request
{
  "skill_id": "meeting",
  "frontmatter_key":   "source",    // optional single-field equality filter…
  "frontmatter_value": "gmail",     // …both must be present to apply
  "order_by": "at desc",            // optional; "at asc" | "at desc" only
  "limit":    50,
  "as_of":    null,                 // optional RFC 3339 time-travel cut
  "scenario": null                  // optional what-if overlay
}
// response
{
  "instances": [
    { "page_id": "01HX...", "skill": "meeting",
      "frontmatter": { "at": "...", "with": "...", ... },
      "at": "2026-04-12T10:00:00+02:00" },   // the typed `at`, or null
    ...
  ],
  "next_cursor": null               // string = more rows; null = done
}
```

`next_cursor` is an opaque resume cursor: a string when rows lie past
the page — pass it back as `cursor` to continue — and `null` on the
final page. **Only `null` means done**; the ACL filter runs after
`limit` and can shorten any page. An undecodable cursor is `-32602`.

This is the event-log primitive. Unlike `search`, `list_instances`
does **not** accept the operator-wrapped `FilterClause` object — its
only filter is the single `frontmatter_key` = `frontmatter_value`
string-equality pair. `order_by` is restricted to `at asc` / `at desc`.
Owner-private instances the caller cannot read are filtered out.

#### `query_instance`

The **one query surface**. (The legacy admin-gated `run_stored_query`
tool — pre-declared arbitrary SQL over the whole corpus, with no
per-row owner to ACL against — was removed in the 2026-08-14 surface
consolidation; `query_instance` accepts `query_id` as an alias for
`ref`, so old callers keep their argument spelling. For event-volume
queries that exceed the markdown-friendly scale (~1 M), operators move
the event records to an external DuckLake table and the agent reaches
them through a `[[query::*]]` page via `query_instance` instead of
`list_instances` — see
[`storage.md`](storage.md#event-volume--scaling-beyond-1-m-events).)

A parameterised, full-result-set read over **one `sql_view` instance's**
view. The query page
(a `[[query::*]]` instance) declares a `target: [[skill::id]]` naming the
`sql_view` instance and references its view via the `{{target}}` placeholder:

```yaml
# markdown/instances/query/sales-by-category.md
kind: instance
skill: query
id: sales-by-category
target: "[[sales::eu-2026]]"        # the sql_view instance to read
params:
  - {name: min, type: number, required: true}
sql: "SELECT category, SUM(amount)::BIGINT AS total
      FROM {{target}} WHERE amount >= :min GROUP BY category"
```

```jsonc
// request                          // response
{                                   {
  "ref":    "sales-by-category",      "rows":      [ { "category": "hw", "total": 50 } ],
  "params": { "min": 10 }             "schema":    [ { "name": "total", "type": "BIGINT" } ],
}                                     "truncated": false
                                    }
```

`ref` is the query id or its `[[query::id]]` wikilink. Two trust boundaries
are kept separate by construction:

- **Value position** — every `:param` runtime value is bound as a positional
  DuckDB prepared-statement parameter, so
  injection through a param value is impossible and it never flows through the
  `sql_view` filter-interpolation path.
- **Identifier position** — `{{target}}` resolves to the target's managed
  `vw_…` view name, allow-listed through the same `vw_`-prefix guard the
  projection path uses (never a bound value).
- **Relation position** — the statement may read **only** its target. Before it
  is prepared, DuckDB's own parse tree (`json_serialize_sql`) is walked
  default-deny: exactly one `SELECT`; every table reference is the target view,
  a CTE in scope at that point, a join, a subquery, `VALUES`, or a pure
  generator (`range`, `generate_series`, `unnest`); no function that reads
  process or engine state (`getenv`, `current_setting`, `getvariable`, the
  `duckdb_*` / `read_*` / `pragma_*` families) and no function qualified with a
  catalog other than the built-in `system.main`. Anything else — another
  `vw_` view, `pages`, `external_credentials`, a file path, `PIVOT`,
  `SUMMARIZE`, `COPY`, DML, several statements — is refused with
  the domain error `sql_not_allowed`, naming the reason (#854). The read runs on
  the indexer's own connection, so this rule, not the target ACL, is what keeps
  the rest of the tenant out of reach.

**Access:** `query_instance` is an **agent tool**
gated by the **per-instance read ACL on the target instance**
(`may_read_instance`, fail-closed): the caller must be allowed to read the
underlying data, not merely the query template. Admin bypasses; a denied
caller gets an authorisation error. The result set is capped at
`MAX_RESULT_ROWS` (10 000) with `truncated` set when the cap clipped the tail.

### Write tools

#### `validate`

```jsonc
// request
{ "content": "---\nskill: meeting\n...\n---\n# ...", "as_page_id": null }
// response
{ "ok": true, "issues": [Issue, ...] }
```

`ok` is `false` iff any `Issue` is error-severity (warnings do not fail
a draft); the full `issues` list is always returned.

#### `open_session` / `apply_op` / `close_session` (live CRDT)

```jsonc
// open_session request:  { "page_id": "01HX..." }
// open_session response: { "session": "sess_...", "head_version": "v42",
//                          "ws_url": "/ws" }
//
// apply_op request:  { "session": "sess_...", "op": "<base64 Loro op bytes>" }
// apply_op response: { "ok": true, "merged_version": "v43" }
//
// close_session request:  { "session": "sess_...", "commit": true }
// close_session response: { "ok": true, "final_version": "v50", "issues": [] }
```

`op` is base64-encoded Loro op bytes. `ws_url` is the relative `/ws`
path (the gateway does not know its public origin, so it never emits a
full `wss://` URL). **Not yet implemented:** `open_session` does not
return the page `content`, and `apply_op` returns neither `content`,
`conflicts`, nor `issues` — a client reads the merged document over the
WS channel or via `expand`.

The `ws_url` returned by `open_session` is the recommended
channel for `apply_op` — the WS path delivers ops with lower
overhead than HTTP. MCP-over-HTTP clients without WS may
continue calling `apply_op` over HTTP.

**Write ACL.** The session surface enforces the same write policy as
`update_page` (`ESCUREL_WRITE_ACL`): `open_session` refuses a caller
who may not write the page (JSON-RPC `-32000`, data code `forbidden` —
a session's op stream would edit the page byte by byte), and
`close_session` **re-checks** that policy at commit time, since the ACL
can change while a session is open. A refused commit returns
`update_page`'s denial shape (`{ok: false, issues: [{code:
"forbidden", …}]}`) and leaves the session open, so the caller can
still discard with `commit: false`. `apply_op` itself stays keyed by
session possession (session ids are unguessable); the open and close
gates are what hold.

**Base check.** A page session's commit writes the whole merged body,
so it is conditioned on the page it started from: `open_session`
records the SHA-256 of the page's stored bytes (`""` when no page
exists), and `close_session {commit: true}` refuses when the page no
longer hashes to that, decided under the same gate as the write. Ops
from any number of peers inside the session are not a conflict; only a
write to the page from outside the session (`update_page`, a promoted
draft, a merge) is. The refusal has `update_page`'s stale-`base_sha256`
shape: `{ok: false, issues: [{code: "conflict", location: "session",
…}], head_sha256, head_content}`. The session stays open; discard it
with `commit: false` and reopen on the current page. A draft session
commits to its draft, not the page, and carries no base.

#### `update_page` (whole-page fallback)

```jsonc
// request
{
  "page_id":     "01HX...",
  "content":     "---\n...\n---\n# ...",
  "base_version": "v42"            // optional; required only if the client knows it
}
// response
{
  "ok":          true,
  "new_version": "v43",
  "auto_merged": true,             // true iff a stale base_version was three-way-merged
  "issues":      [Issue, ...]
}
```

If `base_version` is supplied and the head has advanced, the
server attempts a CRDT-aware three-way merge (Loro): it
reconstructs the base snapshot the client branched from, forks
it into the head and incoming edits as concurrent Loro branches,
and unions them. A clean merge is persisted and the response
carries `auto_merged: true`. The server refuses to persist a
merge that no longer parses or whose frontmatter matches neither
side (both sides changed the same key) — that is an unresolvable
conflict: `{ok: false, issues: [{code: "conflict", ...}],
head_content: "..."}`, and the client re-drafts against
`head_content`. (Auto-merge needs the base snapshot; a
`base_version` older than the first `update_page` snapshot, or a
bare session op-count with no snapshot, always conflicts.)

`update_page` (and `apply_op`) against an instance whose skill is a
**non-writable backend** (`sql_view`, `document`) is rejected with
`{ok: false, issues: [{code: "backend_read_only", ...}]}` — the external
source/blob is canonical and is never written back through the page API.
See [Instance backends](#instance-backends).

`update_page` against a **base-layer page** — one whose stored
frontmatter carries `layer: base@<pack>@<version>`, i.e. it was imported
from a subscribed skill pack — is rejected with `{ok: false, issues:
[{code: "layer_read_only", location: "frontmatter.layer", ...}]}`
(REQ-LAYER-02). The guard keys off the *stored* page's layer, so
stripping the `layer:` field from the draft is not an unlock; a draft
*declaring* `layer: base@…` is rejected the same way (base pages are
created by pack import only, never by `update_page`). `open_session` on
a base-layer page fails with a JSON-RPC `-32000` error whose message
starts `layer_read_only:` — live CRDT co-authoring must not bypass the
guard. Pages without a `layer:` field (every pre-layer page) and pages
declaring `layer: overlay` are unaffected. `list_skills` reports each
skill's `layer` (`"overlay"` default, or the `base@<pack>@<version>`
pin) so agents and operators can tell stable from editable.

**Shadowing (REQ-LAYER-03).** A tenant overlay skill page MAY declare
the same skill id as an imported base page — that is how a tenant
specialises pack content without forking it. Page-level precedence
with drift visibility: `resolve` prefers the overlay; `list_skills`
reports ONE entry per skill id (the overlay) with an additive
`shadows: "base@<pack>@<version>"` pin; `expand` of the shadowing
overlay carries an additive `shadow` object —
`{base_page_id, pack, base: {…the base page's frontmatter…}}` — so the
base values stay visible, never silently masked (the same namespacing
discipline as the sql_view `source` object). The base page itself is
untouched (INV-SHADOW): expanding it directly returns the pack's
pristine content, and a future pack upgrade rebases against it.
`import_pack` therefore lands a base skill beneath an existing tenant
skill of the same id (the overlay direction of `pack_skill_collision`
no longer refuses; two BASE pages with one id still do — no precedence
exists between packs).

### Held writes: reading a draft

`list_drafts` returns the open drafts the caller may see, newest first, paged
by `limit` + `cursor` (`next_cursor` null means done). `get_draft` reads one
draft by id, open or decided.

```
get_draft({draft_id}) -> {draft: {draft_id, target_page_id, content,
  content_sha256, base_sha256, author, event_id, status, reason, decided_by,
  created_at, run_id, root_event_id, origin, editors, editors_complete,
  filed_by, authors, notices, on_discard?, ...}}
                      | {ok: false, issues: [{code: "not_found", ...}]}
```

`origin` is `member` (a draft a person or an agent filed) or `store` (a
**store proposal**, below); `editors`, `editors_complete`, `filed_by` (a list),
`authors` (a list) and `notices` (a list of sentences: what decoding the
remote file did that a reviewer should know, e.g. a changed field block
replaced by the accepted fields, or a file deleted in the store) are set on a
store proposal only, by the gateway; a member's draft answers empty lists.

`status` is `open`, `promoted` or `discarded`. A promoted draft returns the
bytes that were approved, so a client can check them against the page's
`content_sha256`. The read gate is the one `list_drafts` and `diff_draft`
use: the author, or a caller with read rights on the target instance. After a
draft is decided, a non-admin may read it only while they can still read the
target page as it is now, so a change of owner closes the former owner's view
of the history. A hidden draft is indistinguishable from an absent one
(`not_found`).

### Store proposals (remote store mirror)

On a gateway that mirrors pages to a remote store (`ESCUREL_MIRROR_REMOTE`,
`docs/spec/storage.md` §"Store proposals"), an edit someone made directly in
the remote store is a draft of `origin: store`: its `content` is the edited
file, its `author` is `escurel:remote-store` (nobody's subject), its
`base_sha256` the accepted page, and its `editors` are the remote store's
account ids of every version since the accepted one; `editors_complete` is
true only when every one of those versions names who saved it. There is at
most one open draft per origin and page, so a member's draft and a store
proposal stay open side by side. While the store proposal is undecided, every
write of its page answers `store_changed`.

- **Identities.** The reviewer's verified identities come in a signed claim
  (named by `ESCUREL_AUTH_IDENTITIES_CLAIM`, default `verified_identities`):
  an array of identities `<namespace>:<value>`, compared in canonical form
  (namespace lowercased; value lowercased unless the namespace is declared
  case-sensitive). The primary issuer may assert it, an additional issuer only
  when listed in `ESCUREL_AUTH_IDENTITIES_ISSUERS`. An entry that is not an
  identity drops the whole claim. `whoami` answers them in canonical form.
- **Accept** (`promote_draft`). One four-eyes rule: the token must carry a
  verified identity in the remote store's namespace
  (`ESCUREL_MIRROR_IDENTITY_NAMESPACE`) — otherwise `identities_required`;
  none of its identities may be one of the `editors` (`store_editor`); nobody
  in `filed_by` or `authors` (or the usual author, minter, requester) may
  accept it (`self_review`); and while `editors_complete` is false and nobody
  filed it, nobody may accept it (`store_editors_incomplete`). `decided_by`
  may name only the caller (`decided_by_not_caller`), except for a service
  credential, whose verified identities must then be those of the person it
  names. With an identity directory configured
  (`ESCUREL_MIRROR_DIRECTORY_URL`), a proposal nobody filed is accepted only
  when the directory answers that every editor is a member: an editor who is
  not refuses it (`store_editor_not_member`; a member files it, another
  accepts), a directory that cannot answer for every editor refuses it as
  `store_directory_unavailable` (retryable, also for a redirect, which is
  never followed), and a proposal that names no editor at all refuses it as
  `store_editors_incomplete` (nobody can be confirmed). The rule is checked
  again under the write gate. A store proposal is decided on its own:
  `promote_changeset` and `discard_changeset` refuse a changeset that holds
  an open one (`store_proposal_in_changeset`); once it is decided alone, the
  changeset goes through. (No tool files a store proposal into a changeset;
  the refusal guards the draft table.) On a mirrored
  page, a promotion whose page and decision landed but whose review event or
  inbox assignment could not be stored yet answers `ok: true` with
  `announced: false`; the gateway announces it later. Accepted unchanged, the working copy
  takes the edit over and nothing is written to the remote store; with
  `content` (accept with changes), the correction is written back,
  conditional on the version the reviewer saw. A newer version found instead
  answers `store_changed` and replaces the proposal.
- **File** (`file_store_proposal {draft_id, decided_by?}` →
  `{ok, draft}`). A member who may review the page takes the edit on under
  their own name: their verified identities join `editors` and they join
  `filed_by` (nobody is removed from either). It needs a verified identity in
  the store's namespace (`identities_required`); `decided_by` as for
  accepting. Then another member may accept it; nobody who filed it may
  (`self_review` / `store_editor`).
- **Reject** (`discard_draft`). Not a local discard: the accepted version is
  written back to the remote store over the edit, conditional on the version
  the reviewer saw, then the proposal is closed `discarded` and the page
  unlocked (`{ok, draft_id, rejected: true, written_back: true,
  file_archived: false}`). The draft
  says so before (`on_discard`); tell the reviewer. Rejecting needs review
  authority on the page, the write ACL on the page as it stands
  (`not_reviewer`): anyone who may review the page may restore its accepted
  version, an editor too. `decided_by` as for accepting. If the write back
  fails the proposal stays open.
- **Changed again before review**: the newer version replaces the proposal
  (the old one is closed `discarded`, "superseded"); the editors of every
  version are kept, also when the same bytes are saved again by someone new
  or without an author. Whoever filed the old proposal stays in `filed_by` if
  the bytes are the same, and moves to `authors` if they changed.
- **Who sees it**: whoever may read the accepted page (not the edit).
- A refused draft whose write lands late is a store proposal whose `authors`
  are the refused draft's people; its editors are never complete.
- A draft session on a store proposal is refused (`open_session` answers
  `store_proposal`); a correction is an acceptance with changes.
- **Deleted or moved out** in the store: once the gateway's sync job has
  confirmed it (a full listing and a lookup agree), the store proposal holds
  the accepted page with `archived: true` and a notice. Accepting it archives
  the page and writes nothing to the store; rejecting it writes the accepted
  page back as a new file. Its editors are never complete.
- **New files** (a proposal for a new object): a file that appears in the
  remote folder at a page path (`<kind>/<name>.md` of a mirrored kind) is a
  store proposal whose `base_sha256` is `""` (the create sentinel) and whose
  `editors` are the editors of every version of the file. The same four-eyes
  rule decides it. There is no accepted page, so it is seen and decided by
  whoever may review pages of its kind: the kind's write grant by group
  (`acl.update` and `acl.create` on the skill page), judged without the proposed bytes' owner field or
  `acl:` block, and an admin (author decision 2026-12-05). The kind is the
  one the path names; a file that declares another is never filed. Accepting
  it creates the page, and the gateway adopts the existing remote file (no
  second file). Rejecting it (`discard_draft`) moves the file to `archive/`
  in the remote store (trashes it where the store cannot move files),
  conditional on the version the reviewer saw, and answers
  `{ok, draft_id, rejected: true, written_back: false, file_archived: true}`;
  `on_discard` says so before. A later edit of the rejected file is proposed
  again. A file whose header `id` is not its file name, whose header names a kind that
  is not mirrored (or not its folder's), or that has no readable header, is
  on the status's problem list instead. A file removed before a decision
  withdraws its proposal (closed `discarded`).
- **Found by the sync job**: a version is filed once it has stood still for a
  while (default five minutes); its page is locked (`store_changed`) from the
  moment it was seen. A version with the accepted page's content (a
  reformatting, a metadata edit, an edit undone) is no proposal.

`whoami` answers the token's `verified_identities` when it carries them.

### Events / inbox (M7 — Event-sourcing surface)

Events are the dynamic input of the memory triad (Events · Skills ·
Instances). They live in a dedicated `events` store (not pages); each
event's `label_skill` links to the skill that knows how to process it,
and `instance_page_id` links to the instance it belongs to once
processed. The inbox is the `status = 'inbox'` view. All four tools are
MCP tools over `POST /mcp` with the usual quota debits
(`capture_event`/`assign_event` = Writes; `list_inbox`/`list_events` =
Queries).

- **`capture_event`** *(write)* — append an event to the inbox.
  Input: `{event_id?, at?, source?, mime?, label_skill?,
  instance_page_id?, title?, body?, provenance?}` (`event_id` is a
  server ULID when absent; `instance_page_id` only *pre-flags* a
  candidate — the event stays in the inbox until `assign_event`).
  Returns the stored event (`{event_id, at, status: "inbox", …}`).
- **`list_inbox`** *(read)* — `{limit?, cursor?}` →
  `{events: [Event, …], next_cursor?}`, unprocessed events, newest
  first.
- **`list_events`** *(read)* — `{instance_page_id, limit?, cursor?}` →
  `{events: [Event, …], next_cursor?}`, that instance's processed event
  history, oldest first (the sequence whose projection is its state).

Both listings paginate with an opaque cursor: `next_cursor` is present
**iff** rows lie past the page — pass it back as `cursor` to continue.
Only its absence means the listing is complete; a short page never does
(the per-event ACL filter runs after `limit` and legitimately shortens
pages). An undecodable cursor is `-32602 invalid_params`.
- **`assign_event`** *(write)* — `{event_id, instance_page_id}` →
  marks the event `processed` and bound to the instance. This is the
  (external) agent's act of folding the event into state.

An `Event` is `{event_id, at, source, mime, label_skill,
instance_page_id, status, title, body, provenance}`.

**Per-event ACL (`ESCUREL_EVENT_ACL`: `off` | `log` | `enforce`,
default `off`).** An inbox event is unreviewed third-party text, so on a
shared tenant the event surface is scoped per caller, not just per
tenant. The rule: *an event's visibility follows the record it belongs
to; until it belongs to one, it follows the person who captured it.*

- `capture_event` stamps the verified caller subject into the stored
  event as `provenance.captured_by`, overwriting any caller-supplied
  value under that key. This happens in **every** mode, `off` included —
  the stamp is data, not a decision, and it is what makes a later switch
  to `enforce` meaningful.
- An event whose `instance_page_id` is set is exactly as visible as that
  instance (the same per-instance read ACL `expand`/`list_instances`
  apply). An un-triaged event is visible only to the subject that
  captured it. The subject that captured a lineage's root event also
  reads every `user` event in that lineage (`root_event_id`), filed or not and
  whoever captured it: a reply reaches the person who asked. Admin
  bypasses. An event captured before the stamp
  existed carries none and stays ungated, the same compat fallback the
  chat ACL takes for an unresolvable owner.
- `capture_event` is idempotent on `event_id` and returns the STORED
  first-writer row, which makes a guessed id a read. When the caller may
  not see that row it gets its OWN submission back instead, wearing the
  stored `event_id` — indistinguishable from a first capture, disclosing
  neither the stored content nor that the id was taken. The rightful
  owner's retry still reads back the authoritative stored event, so
  retry convergence is unchanged. The capture webhook always carries the
  stored event, never the echo.
- `list_inbox` / `list_events` drop the events the caller may not see,
  post-query, so a page may be shorter than `limit`. `assign_event`
  refuses a claim of an event the caller may not see as **not found**,
  byte-identical to a claim of an event that does not exist — an error
  that distinguished them would be an existence oracle. The
  compare-and-set is unchanged behind it.

The knob is separate from `ESCUREL_WRITE_ACL` on purpose. The inbox is a
*work queue*: a drain loop under a non-admin agent token legitimately
reads events it did not capture, and enabling this would blind it. Run
`log` first to find those callers (they are warned, not denied), then
`enforce`. On a gateway with no verifier wired every caller is admin and
this gate is inert, exactly like the instance ACL.

**Capture webhook (opt-in).** When `ESCUREL_WEBHOOK_URL` is set, each
`capture_event` fires a **fire-and-forget** HTTP `POST` of the stored
event's JSON to that URL — the notification an external processing agent
subscribes to. Delivery never blocks or fails the capture (a down sink is
logged and dropped); the agent may also poll `list_inbox`, so a missed
POST self-heals. The fold event→state remains the external agent's job
(via `assign_event` + `update_page`); the server stays automation-free.

The delivered payload always carries an additional `tenant_id` field — the
gateway's authoritative tenant (single-tenant per indexer) — so the
receiver knows which tenant the event belongs to without a side channel.

When `ESCUREL_WEBHOOK_SECRET` is also set, the gateway authenticates the
POST: it serializes the body once, computes **HMAC-SHA256 over those exact
body bytes** under the secret, and sends it as the header
`X-Escurel-Webhook-Signature: sha256=<hex>` (lowercase hex of the 32-byte
digest), POSTing the same bytes with `content-type: application/json`. The
receiver recomputes the HMAC over the raw request body and rejects a
missing/mismatched signature (a constant-time compare). With no secret
configured the POST is unsigned (dev). This is the only ingress trust
anchor between the gateway and the external runner.

## Instance backends

By default an instance's data is native **markdown** (writable, block-grain,
CRDT-backed). **External backends** let an instance's data live elsewhere
while every escurel invariant holds — single referent space, markdown-canonical,
derivable index, fail-closed ACL, single-writer:

- **`sql_view`** — a read-only DuckDB `VIEW` over an external relational source
  (postgres / sqlite / erpl / json_dir / parquet_dir; `mysql` / `mariadb` are refused: `connector_not_supported`).
- **`document`** — an uploaded file (PDF / DOCX / PPTX / XLSX, or text)
  extracted, chunked, and embedded into one page-with-blocks.
- **`openapi`** / **`mcp`** — *live remote (proxy)* instances: the body/data is
  fetched **live on `expand`** from a REST/OpenAPI endpoint (`openapi`) or an
  upstream MCP server (`mcp`), with optional **write-back**. Nothing is
  materialised in DuckDB. See [Remote backends](#remote-backends-openapi--mcp).

The unifying idea: **every external instance keeps a markdown overlay page** —
the page *is* the instance in the referent space (identity, links, ACL, history
all reuse the existing machinery), and a `backend_ref` frontmatter block binds
it to the external data. All novelty is confined to *where the body/data comes
from*, so `resolve` / `expand` / `neighbours` / `list_*` / `search` route
through the backend transparently and no dispatcher or wire change is needed to
add one. A skill selects its backend in frontmatter:

```yaml
backend:
  kind: sql_view            # markdown (default) | sql_view | document | openapi | mcp
  # …kind-specific config (see below)…
```

`list_skills` reports each skill's `backend.kind` + a `capabilities` object
(`writable`, `granularity`, `search`, `supports_crdt`); `sql_view`,
`document`, `openapi`, and `mcp` are all `writable: false`, so `update_page` /
`apply_op` against them return `backend_read_only` (the overlay/source is not
editable through the page API — remote backends accept write-back only through
the explicit `write_instance` tool). Remote backends additionally report
`search: "none"` — their live data is never indexed, so it feeds no search
lane (the overlay page itself is still indexed and searchable like any page).

### `sql_view`

Skill frontmatter declares the source, a projection, and the columns that feed
search:

```yaml
backend:
  kind: sql_view
  source: { connector: postgres, attach: crm_pg, relation: public.customers,
            filter: "region = 'EU'" }      # filter is optional, injection-guarded
  project: { customer_id: id, display_name: name }   # source col → overlay field
  search_text: [name, notes]               # columns that enter late FTS
  projection_limit: 50                     # optional; rows expand renders (default 50)
```

`search_text`, `project` and `projection_limit` belong **inside** `backend:`.
A `sql_view` skill page that puts one beside it is refused on write with
`misplaced_backend_key` (#861): the binding never reads it there.

- **Secrets never live in markdown.** `source.attach` names a credential
  registered out-of-band via `register_credential` (admin), realised as a
  DuckDB `CREATE SECRET`. `list_credentials` returns names only.
- **`create_sql_instance`** `{skill, id, overlay_body?}` materialises the
  instance under the write lock: it `ATTACH`es the source `READ_ONLY`, creates a
  managed `vw_<…>` view, captures a `source_schema_fingerprint`, and writes the
  overlay page with `backend_ref { kind: "sql_view", view, binding_hash,
  source_schema_fingerprint }`.
- **Reads** (`expand`) merge the overlay (which wins) with a **bounded**
  projection of the view (`expand.backend_projection = {view, rows, source,
  truncated, issue?}`); a colliding source field is exposed under
  `source.<field>`. Never an unbounded dump.
- **`validate_bindings`** (admin) re-probes each view and compares the stored
  fingerprint; on drift the binding is marked `binding_degraded` and that view's
  reads **fail closed** (an `Issue`, not wrong rows).
- **Search** contributes *candidates only* (late-materialised FTS over
  `search_text`); the dispatcher applies the fail-closed ACL predicate to every
  lane **before** RRF fusion (INV-ACL-FUSION), and a view whose owner can't be
  resolved denies non-admins. See [storage.md](storage.md).

### `document`

Skill frontmatter declares accepted MIME types and chunking:

```yaml
backend:
  kind: document
  accepts: [application/pdf, text/plain]
  chunk: { max_chars: 800, overlap: 80 }
  lead_chunks: 8                           # optional; chunk lead expand returns (default 8)
```

Optional intake declarations, all off by default:

```yaml
  retain: [application/vnd.openxmlformats-officedocument.spreadsheetml.sheet]
  event_kind: system     # kind of the ingest event (default user)
  settle_event: true     # assign the ingest event to the document once it exists
```

`retain:` lists MIME types (exact or `type/*`) kept as original bytes with no
extraction and no chunks, for formats a consumer reads itself. `text/*`,
`application/xml` and `application/json` are extracted as UTF-8 text; XML with
NUL bytes and syntactically invalid JSON keep their original and report
`extraction_failed`. Uploading the same bytes again after a failed extraction
reprocesses the retained original under its first title and owner. A replay
under `text/xml`/`application/xml`, or `text/plain`/`application/json` for valid
JSON, is the same document; any other MIME difference is `document_mime_conflict`.
`ingest_upload` is also an MCP tool with the same semantics as
`POST /ingest/upload`; refusals come back as `ok: false` with an issue that
carries `http_status`.

With a remote store mirror and the skill listed in
`ESCUREL_MIRROR_ORIGINAL_KINDS`, the uploaded file is written to the remote
store's `originals/` folder before the document is kept
(`docs/spec/storage.md` §"Original files"). An upload the store cannot take is
refused before its ingest event is recorded and no document is kept: 413 `store_file_too_large` (plus
`max_bytes`, the store's limit `ESCUREL_MIRROR_MAX_FILE_BYTES`), 503
`store_unavailable` (`retryable: true`; the store is unreachable, or the
mirror is not writable: seeding, detached, not the owner), 409 `store_changed`
(the name and its second name are taken by other files, or a write of the
page is in flight), 500 `store_original_failed`. The same bytes uploaded again
for the same page write no second file. A reused `event_id` is checked before
the original is written, so a refused reuse writes nothing; a document that
already exists (uploaded before the switch) gets no original.

An `accepts:` entry is an exact MIME or a **type wildcard** (`audio/*`),
claiming every subtype of that type. `*/*` is not a wildcard — an unhandled
MIME must still park rather than be swallowed. An exact claim always beats a
wildcard one, so a broad collection cannot divert an upload from a skill that
named the MIME; within a tier the first skill by id order wins.

Ingestion is **event-driven**, deposited-before-processed (an upload is never
lost), and runs the extractor off the per-tenant write lock:

1. An external client deposits a blob and notifies escurel via one of two
   authenticated HTTP endpoints (see below).
2. The MIME is routed to a `document` skill whose `accepts:` lists it; an
   unmatched MIME is parked with `Issue(no_handler_skill)` and the inbox blob is
   retained.
3. escurel records an **immutable ingest `Event`** (auditable; same event log as
   `capture_event`).
4. A deterministic worker **extracts** (kreuzberg for PDF/DOCX/PPTX/XLSX — on by
   default; plain-text for `text/*`) → **chunks** → **embeds** → **materialises**
   one instance = one page with N chunk blocks, under a brief write lock. The
   blob is canonical (content-addressed, retained); chunks are derivable
   (`rebuild` re-extracts).

`audio/*` takes the **retain-only** path (CR-4): escurel does not transcribe,
so the recording materialises as `status: ok` with `chunk_count: 0` — an
instance with ordinary identity, links, ACL and history whose value is its
retained bytes, with the transcript supplied separately by the caller as its
own content. `backend_ref.extracted` then carries `bytes`, `codec` and (where
the container states it exactly, i.e. WAV) `duration_ms`. Like every other
document instance, a recording is managed by the ingest pipeline: `update_page`
against it is refused with `backend_read_only`.

`expand` returns the overlay + the **top-k relevant chunks** (`chunks_total`,
`chunks_truncated`), never the full text. `backend_ref` carries
`{ kind: "document", blob_id, content_type, extract_engine, chunk_count,
status }` (`content_type` is the MIME the upload declared; `fetch_blob`
prefers it over sniffing the bytes). Document
chunks are ordinary `blocks`, so search rides the same ACL-before-fusion path as
markdown.

#### Ingest endpoints

Two authenticated HTTP routes (not MCP tools), rate-limited per tenant as
Writes:

| route | body | purpose |
|---|---|---|
| `POST /ingest` | `{ blob_id, content_type, title?, skill?, event_id? }` | ingest a blob already deposited in the tenant's `blobs/inbox/` area |
| `POST /ingest/upload` | `{ content_type, bytes_b64, title?, skill?, event_id? }` | deposit (base64) **and** ingest in one call |

`skill` explicitly targets a document-backend skill that `accepts` the
MIME (422 otherwise, create-ACL enforced); absent, the skill is resolved
from the MIME (REQ-DOC-06). `event_id` is the caller's **idempotency
key**, fed to `capture_event`'s dedup: a redelivery with the same key is
acknowledged `{ status: "duplicate", event_id, blob_id }` without a
second inbox event and without re-running the extraction worker
(escurel#382). Absent, the server mints a ULID per request.

The download twin is **`GET /blob/{page_id}`** (bearer-authed): the
retained original bytes verbatim, with the declared (or sniffed)
`Content-Type` and an honest `Content-Length` — no base64 detour and no
25 MiB cap, unlike the `fetch_blob` tool it shares its ACL with. An
absent page, a hidden page and a page with no retained blob are one
indistinguishable `404` (no existence oracle).

Both ingest routes sit behind the same cross-cutting gates as MCP dispatch: a
suspended tenant refuses agent tokens (`403 tenant_suspended`), a
ducklake reader refuses outright (`503 read_only_replica` — retry
against the writer), and the per-tenant Writes budget applies (`429`).

Both return the pipeline outcome:
`{ status, event_id, blob_id, page_id?, handler_skill?, chunk_count?, issue? }`
where `status` ∈ `materialised` | `extraction_failed` | `no_handler` |
`duplicate`. On
extraction failure the inbox blob is retained and the instance is marked
`extraction_failed` (the upload is never lost).

### Remote backends (`openapi` / `mcp`)

Unlike `sql_view` / `document` (materialised, read-only), the two **remote
(proxy)** backends keep **no local copy**: an instance is a live window onto a
remote object. Its identity, links, ACL, and history are the ordinary overlay
page, but its body/data is fetched **live on `expand`**, and — because these
backends declare a `write` op — edits are forwarded **upstream** via the
explicit `write_instance` tool (never `update_page`; the remote source is
canonical). `openapi` proxies a REST/HTTP endpoint; `mcp` proxies an upstream
MCP server (escurel is the MCP client, calling a tool or reading a resource).

Four invariants that these backends deliberately revise vs. the materialised
external backends, and how each is kept safe:

1. **Read-only → write-back.** Remote instances are `writable: false` w.r.t.
   `update_page`/CRDT (the overlay body is a live projection, not co-authored),
   but accept write-back through `write_instance`, gated by the target
   instance's `acl.update`. The remote op is value-bound (payload + id map),
   never string-spliced.
2. **No search lane.** Live data is never indexed → `capabilities.search:
   "none"`. The overlay page's own metadata/body stays indexed and searchable.
3. **SSRF / secrets-in-markdown.** A skill's `backend.endpoint` names an
   **admin-registered endpoint** (base URL + auth held server-side in the
   `external_endpoints` registry), never a raw URL — so tenant markdown can
   never make the server fetch an arbitrary host, and no secret enters the
   corpus.
4. **Live-read failure.** A read that times out / errors returns the overlay
   page + `backend_projection.issue` — never a partial or fabricated body (the
   `binding_degraded` policy).

Skill frontmatter declares the endpoint, the `read`/`write` ops, and a
`project` map (response JSON `$.a.b` path or bare key → overlay field):

```yaml
# openapi — read + write
backend:
  kind: openapi
  endpoint: crm_rest                 # admin-registered (URL + auth server-side)
  read:  { operationId: getCustomer, path: /customers/{id} }   # method defaults GET
  write:                             # omit ⇒ read-only
    method: POST
    path: /customers/{id}/orders/{order_id}   # {order_id} from the payload
    body: { sku: "{sku}", qty: "{qty}", via: "escurel" }   # optional template
  project: { display_name: $.name, tier: $.account_tier }
```
```yaml
# mcp — read-only resource
backend:
  kind: mcp
  endpoint: upstream_kb              # points at the upstream server's /mcp
  read:  { resource: "kb://article/{id}" }   # or { tool: getArticle }
  project: { title: $.title }
```

`{name}` placeholders in a `path` / `resource` / body template are filled from
the overlay instance id (`{id}`) and, on a write, the payload's **scalar**
fields — flattened to dotted keys, so `{order_id}` and `{customer.tier}` both
resolve. A placeholder that cannot be resolved fails the call closed
(`unfilled path/body placeholders`), never sending a literal `{x}`. For an
OpenAPI write, an optional `body:` template reshapes the payload: an **exact**
`"{name}"` leaf keeps its JSON type (a number stays a number, an object stays
an object), while embedded `{name}` interpolates as a string; omit `body:` to
send the payload verbatim. For an MCP write, the payload's fields are merged
into the tool-call arguments. A read/write is also refused (fail-closed) when
the skill's backend `kind` does not match the `kind` its `endpoint` was
registered under. `expand` returns the overlay merged with the live projection
under `backend_projection = { source, fields, issue? }`; `backend_ref` carries
just `{ kind, endpoint }` — the `read`/`write` ops are re-derived from the
skill's `backend:` block on each call, never persisted per-instance. In a
`read:`/`write:` op only `path` + `method` (`operationId` is accepted but
ignored) drive the OpenAPI call.

New MCP tools:

- **`write_instance`** *(write)* — `{ ref, payload }` → forwards a write to the
  target remote instance's upstream `write` op and returns the re-projected
  instance. `ref` is the instance id or `[[skill::id]]`. Gated by the target's
  `acl.update` (fail-closed; admin bypasses). A skill whose binding declares no
  `write` op is refused (`backend_read_only`).
- **`create_remote_instance`** *(admin)* — `{ skill, id, overlay_body? }`
  materialises the overlay page + `backend_ref` for an `openapi`/`mcp` skill
  (the binding comes from the skill's `backend:` block, never the caller — the
  `create_sql_instance` pattern).

New admin endpoint-registry tools (mirror `register_credential` &c.):
`register_endpoint` `{ name, kind, base_url, auth, secret? }`,
`list_endpoints` `{}` (names/URLs only, secret never echoed),
`delete_endpoint` `{ name }`, `validate_endpoints` `{}` (probe each registered
endpoint's reachability; unreachable ⇒ that skill's reads fail closed).

## Admin surface

The admin/operator capabilities are exposed as admin-role-gated MCP
tools over `POST /mcp` — there is no separate admin service. Each
requires the admin role on the OIDC token (configurable; see
[`platform.md`](platform.md#auth)); a call from a token without the
required role yields JSON-RPC error code `-32001`. The noun-first `tenant_*` family and `embedding_reload` also accept
verb-first dispatch ALIASES (`create_tenant`, `list_tenants`,
`get_tenant`, `update_tenant`, `delete_tenant`, `export_tenant`,
`import_tenant`, `reload_embedding`) — resolved to the canonical name
before quota, metrics, gating and dispatch, and never advertised in
`tools/list`. Admin-scope tools are exempt from the tenant's *agent*
rate budget, keyed on the same `scope` label discovery filters by.

The gate is enforced at
**dispatch** (`-32001`), and since the scope label landed, discovery
matches it: every `tools/list` entry carries `scope: "agent" | "admin"`,
and an **agent-role** token receives only the `scope: "agent"` subset —
the tools it can actually call. Admin tokens (and verifier-less dev
mode) receive the whole surface (see
[MCP-over-HTTP framing](#mcp-over-http-framing)).
Tenant resolution rules are *different* on admin tools — the tenant is
named explicitly (`tenant_id`) rather than taken from the token's claim
— but because a gateway is single-tenant, a `tenant_id` that names a
tenant other than the one this gateway serves is refused (`-32002`); an
empty value means "this gateway's tenant". The tools that act on a tenant's
data (`tenant_export`, `tenant_import`, `compact_lanes`, `rebuild`, pack and
audit tools) compare it with the tenant of the caller's credential. Only an **operator**
credential (role value `escurel:operator`, `ESCUREL_AUTH_OPERATOR_ROLE_VALUE`)
may name another tenant, and only in the tools that work on the tenant store
(`tenant_export`, `tenant_import`); tools bound to this gateway's own index or
lanes refuse a foreign tenant for every caller. The tenant registry tools
(`tenant_create`, `tenant_list`, `tenant_get`, `tenant_update`, `tenant_delete`)
require an operator (`-32001`, `data.code: operator_required`). See
[`docs/design/operator-credential.md`](../design/operator-credential.md).

| tool | inputs | outputs | purpose |
|---|---|---|---|
| `tenant_create` | `{tenant_id, display_name?}` | `{spec: {tenant_id, display_name}}` | provision a new tenant (no `quotas` input) |
| `tenant_list` | `{}` | `{tenants: [{tenant_id, display_name}]}` | enumerate tenants |
| `tenant_get` | `{tenant_id}` | `{spec: {tenant_id, display_name}}` | fetch one |
| `tenant_update` | `{tenant_id, display_name?, status?, quotas?, embedding_provider?}` | `{spec, rebuild_required}` | **partial** update: rename, suspend/resume (`status: active\|suspended` — a suspended tenant rejects non-admin calls), per-tenant `quotas`, and `embedding_provider` (`zero\|gemini\|embeddinggemma`; changing it moves the vector space → `rebuild_required: true`, run `rebuild`). Live suspend/quota apply to the served tenant; embedding takes effect on next boot/rebuild (#247) |
| `tenant_delete` | `{tenant_id, confirm}` (`confirm` must equal `tenant_id`) | `{deleted}` | hard-delete a tenant + its on-disk state |
| `tenant_export` | `{tenant_id}` | `{format_version, tarball_b64, bytes, sha256}` (tarball: canonical **markdown only**, gzip'd; `sha256` = hex of the tarball body) | export (blocking) |
| `tenant_import` | `{tenant_id, tarball_b64}` | `{bytes_imported}` | restore markdown into an existing tenant (blocking) |
| `export_pack` | `{tenant_id, id, version, vertical, publisher, skills, include_instances?}` | `{manifest, tarball_b64, bytes}` | build a **skill pack**: a deterministic tar+gz of the named skills' pages (+ instances when `include_instances`) with an HMAC-signed `manifest` (`{format_version, id, version, vertical, publisher, page_count, content_hash, signature}`). Requires `ESCUREL_PACK_SECRET` (refuses unsigned, `pack_secret_not_configured`); fails closed on credential-shaped page content (`pack_secret_detected`). See ADR-0006 |
| `import_pack` | `{tenant_id, manifest, tarball_b64, allow_vertical_mismatch?}` | `{pack, version, vertical, pages_imported, layer}` | import a signed pack as the tenant's pinned, **read-only base layer**: signature + `content_hash` verify fail-closed **before** unpacking (`pack_signature_invalid`); unsafe pack ids refuse (`pack_id_invalid`); unsafe entry paths / malformed pages refuse (`pack_malformed`) with the WHOLE pack validated before the first page lands (a bad page ⇒ zero landed pages); pages land under the reserved `markdown/base/<pack>/` namespace stamped `layer: base@<id>@v<version>`; the pin is recorded in `pack_subscriptions` (a canonical input, like the credential registry). A version change on a subscribed pack refuses (`pack_version_pinned`), a same-version re-publish with different bytes refuses (`pack_content_mismatch`) — upgrades are an explicit future `rebase`; an unrelated vertical refuses (`vertical_mismatch`) unless `allow_vertical_mismatch`; a skill id another indexed skill page already declares refuses (`pack_skill_collision` — explicit shadowing is a future feature). Transport-neutral: an air-gapped tarball and a live pull are the same call. See ADR-0007 |
| `unsubscribe_pack` | `{tenant_id, pack_id}` | `{pack, pages_removed}` | drop a subscription cleanly: every base page the pack landed is removed (so `rebuild` cannot resurrect orphaned base content), then the pin; tenant overlays survive (a shadow simply stops shadowing); a later `import_pack` starts from zero. Refuses unknown packs (`pack_not_subscribed`) |
| `list_packs` | `{}` | `{packs: [{pack_id, version, vertical, publisher, content_hash}]}` | the subscribed packs and their pins |
| `rebase_pack` | `{tenant_id, manifest, tarball_b64, acknowledge_conflicts?, dry_run?}` | `{ok, issues, pack, from_version, to_version, pages_imported, pages_removed, conflicts_acknowledged}`; with `dry_run`: `{ok, dry_run: true, issues, pack, from_version, to_version, would_import, would_remove}` | the **reviewed upgrade** of a subscribed pack (REQ-REBASE-01/02) — the only operation that moves a version pin. Validates like `import_pack` (verify before unpack, whole pack before the first write); a field the tenant's shadow overrides AND the new version changes surfaces as a `rebase_conflict` Issue (`skill <id> · <field>`, body included) and blocks until `acknowledge_conflicts=true` — never auto-resolved; orphaned base pages the new version no longer ships are removed; the pin moves last. `dry_run=true` runs the full validation + conflict scan, applies **nothing**, and reports the plan (`ok` = a real run with the same arguments would apply: no conflicts, or conflicts with `acknowledge_conflicts=true`; issues stay listed either way). Refuses non-subscribed packs (`pack_not_subscribed`) and non-upgrades (`pack_rebase_not_an_upgrade`) |
| `submit_promotion` | `{tenant_id, candidate_id, vertical, skills}` | `{manifest, tarball_b64, bytes, event_id}` | the L2→L3 **harvest**: propose a scrubbed, signed pack candidate from this node's own skills. **Default-deny** (REQ-PROMO-01): every id must be a tenant-authored SKILL page carrying the curator-set `promotable: true` marker — instances never promote, base-layer pages are the hub's; one ineligible id refuses the whole request (`promotion_not_eligible`). The deterministic scrubber (the export deny set) fails the submission closed on credential-shaped content (`pack_secret_detected`). Setting `promotable: true` via `update_page` is itself curator-gated (`promotable_requires_curator` for non-admin callers). Every submission emits an immutable audit event (`source: "promotion"`, what/when/by-whom). Maker/checker: the candidate carries `version: 0`; a hub curator reviews and publishes deliberately. See ADR-0008 |
| `admin_audit` | `{tenant_id}` | `{markdown_not_in_duckdb: [...], indexed_but_no_markdown: [...]}` | drift detection (two-way diff) |
| `rebuild` | `{tenant_id}` | `{done, total, current_page}` | recover the index from canonical markdown (blocking) |
| `attach_external` | `{tenant_id, source_url}` | `{source_id}` (derived catalog alias) | attach an external read-only DuckDB source |
| `register_credential` | `{name, connector, secret}` | `{ok}` | register a named external-source credential (server-side; secret never echoed) — see [Instance backends](#instance-backends) |
| `list_credentials` | `{}` | `{credentials: [{name, connector, created_at, created_by}]}` | enumerate registered credentials (names only) |
| `delete_credential` | `{name}` | `{ok}` | remove a credential |
| `create_sql_instance` | `{skill, id, overlay_body?}` | `{page_id, view}` | materialise a read-only `sql_view` instance from a `sql_view` skill |
| `validate_bindings` | `{}` | `{bindings: [{page_id, view, status, detail?}]}` | re-probe every `sql_view`; `binding_degraded` ⇒ that view reads fail closed |
| `register_endpoint` / `list_endpoints` / `delete_endpoint` / `validate_endpoints` | see [Remote backends](#remote-backends-openapi--mcp) | — | remote-backend endpoint registry |
| `create_remote_instance` | `{skill, id, overlay_body?}` | `{page_id, kind, endpoint}` | materialise an `openapi`/`mcp` overlay instance |
| `admin_index_query` | `{table, limit?}` | `{rows, schema}` | read up to `limit` rows from an allow-listed index table (pages/blocks/links/crdt_ops/crdt_snapshots/chat_messages) |
| `admin_list_lanes` | `{}` | `{lanes: [{name, backend, tenants_present}]}` | enumerate configured LaneStores |
| `admin_lane_keys` | `{lane?, prefix?, limit?}` | `{keys: [{key, size_bytes}]}` | list lane keys under a prefix |
| `admin_lane_blob` | `{lane?, key}` | `{bytes_base64, content_type}` | fetch one lane blob (≤ 1 MiB) |
| `admin_webhook_deliveries` | `{limit?}` | `{configured, deliveries: [...]}` | recent outbound capture-webhook delivery outcomes |
| `add_group_member` | `{group_id, subject}` | `{ok}` | add a principal to a custom RBAC group |
| `remove_group_member` | `{group_id, subject}` | `{ok}` | remove a principal from a group |
| `list_group_members` | `{group_id}` | `{members: [{group_id, subject, added_at, added_by}]}` | list a group's members (audit) |
| `embedding_reload` | `{}` | `{model_revision}` | hot-reload the embedding model after a degraded start |
| `compact_lanes` | `{tenant_id}` | `{ops_compacted, bytes_reclaimed}` | compact CRDT op lanes (`CHECKPOINT` + `VACUUM` + `PRAGMA hnsw_compact_index`, blocking) |
| `admin_quota` | `{tenant_id}` | `{queries_remaining, writes_remaining, embeds_remaining, concurrent_sessions}` | inspect the per-tenant quota snapshot |
| `admin_delete_chat_history` | `{chat_group_id?, before_ts?, author?}` | `{deleted}` | destructive purge of the conversation log |
| `store_status` | `{}` | `{mirrored, backend, target, access, reason?, reachable, claimed, generation?, last_sync_ms?, paused?, halted?, waiting: [{page_id, proposal?, editors, editors_complete, since_ms, new_object}], problems: [{page_id, state, reason?, proposal?}], seeding?: {done, total, stopped?}, ignored: {native, other_types, unlisted, originals, archive}, notices, folder_problems, pending_writes, in_step, originals: {files, changed, deleted, moved, notices: [{page_id, remote_path, notice, path?, since_ms}]}}` (`{mirrored: false}` without a mirror) | the remote store mirror's status (see below) |
| `store_sync` | `{}` | `{full_listing, checked, observed, filed, in_step, missing, renamed, problems, ignored, notices, paused?, deferred, originals}` | run the mirror's sync job once now (`originals`: the document pages whose original got a notice in this run) |
| `store_resume` | `{accept_deletions?}` | `{resumed_sync, resumed_writes}` | after looking: let a paused sync run again (with `accept_deletions: true` it files the archive proposals it paused on, once) and a halted store client write again |
| `store_seed` | `{}` | `{finished, in_progress, done, total, copied, recorded, stopped?, skipped?}` | resume the first copy of the pages into an empty folder now, or start one owed to a folder claimed empty before (`finished: true` when none is unfinished; `skipped` says why nothing was copied; `in_progress` when a copy or sync run holds it) |
| `store_adopt` | `{}` | the sync report | attach a folder that already holds files at a first start |
| `store_take_over` | `{confirm_stopped: true}` | `{access, notices}` | claim a folder another deployment owns (that deployment must be stopped) |
| `store_detach` | `{confirm: "detach"}` | `{detached}` | release the folder once nothing is undecided; changes of mirrored pages are refused until a restart without the mirror |
| `store_original_ack` | `{page_id}` | `{page_id, acknowledged, notice?}` | acknowledge the notice on a document's original file in the remote store (`changed`, `deleted`, `moved`): a deleted or moved-out original is no longer tracked, a moved one is tracked at its new path, a changed one at its newest version, read again from the store (`store_unavailable` when it cannot be read); `acknowledged: false` when there was no notice |

**Remote store mirror status.** `access` is `writable`, `unavailable` (the
store did not answer: changes are refused at once until a sync run reaches
it), `not_owner` (the folder's ownership marker names another deployment, or
is gone: a restored copy stays read only until `store_take_over`),
`unclaimed` (a first start found files in the folder: `store_adopt`),
`seeding` (the first copy of the pages into an empty folder runs or stopped:
the `seeding` object shows how far, `stopped` why; every sync run or
`store_seed` resumes it, `store_adopt` does not apply; `store_detach` is
allowed and leaves the folder partly copied, to be emptied or adopted before
the next attach) or `detached`; `reason`
says why. `paused`: the sync job stopped filing because
an unusual share of files is gone at once (access revoked, or a mass
deletion). `halted`: the store client stopped writing after a version slipped
in before one of its writes. `waiting` are the direct edits awaiting a
decision, `problems` the pages whose file cannot be read as a page or is
gone. `originals` counts the original files of document instances the mirror
wrote (`ESCUREL_MIRROR_ORIGINAL_KINDS`) and the notices on them: a file
edited, deleted, renamed or moved in the store (`notice` `changed`,
`deleted`, `moved`; `path` the new path of a moved file still in the folder),
at most 50 listed. A notice never becomes a proposal and nothing is written
back; it clears when the file is back to the recorded bytes, or with
`store_original_ack`. These tools answer `store_not_configured` without a mirror and
`store_refused` when a start condition does not hold (another target, a
ledger that exists already, something undecided). See `docs/spec/storage.md`
§"The sync job" and §"Ownership, start check, adopt, take over, detach".

`store_restore_page` (`{page_id}` → `{page_id, restored}`) is an **agent**
tool: it writes the accepted version of a page on the problem list back to
the remote store and closes its open store proposal. An administrator may
call it, and so may anyone who may review the page (its write ACL as it
stands, as for rejecting a store proposal); anyone else is refused
`forbidden`. Before a deployment switches to a remote folder, `escurel-server
store-check` checks it without claiming it (`docs/spec/storage.md`
§"Checking a folder before switching to it").

`write_instance` (`{ref, payload}` → the re-projected instance) is an
**agent** tool, not admin-gated — it is authorised by the target
instance's `acl.update`; see [Remote backends](#remote-backends-openapi--mcp).

There is no `health` MCP tool. Liveness/version are the plain HTTP
endpoints `GET /healthz` + `GET /readyz` + `GET /version` (see the
[Transport summary](#transport-summary)).

The `admin_audit` and `rebuild` tools are the operational
recovery path. The cost is ~32 ms/page; a 1000-page tenant
rebuilds in ~32 s.

### Long-running operations

`rebuild`, `compact_lanes`, `tenant_export`, and `tenant_import`
take a while. They are ordinary blocking `tools/call` requests over
`POST /mcp`: the call holds the connection open until the operation
finishes and returns the final result in the JSON-RPC result (shapes
in the table above). There is no streaming or SSE. SSE/streaming for
progress is a possible future enhancement, not current behaviour.

### `tenant_export` as the backup-contract producer

`tenant_export` is the **only** backup hook exposed by
`escurel-server`. The server never writes to a backup bucket
itself; external backup orchestrators (e.g. the substrate's
tenant-export shipper named in
[`../deploy/substrate.md §4`](../deploy/substrate.md#4--backup-shipper-contract))
call this endpoint on a schedule and ship the bytes to a
durable target.

Contract relied on by orchestrators:

- **Read-only**. Does not hold the tenant write lock;
  concurrent exports are allowed and foreground writes
  proceed normally during export.
- **Read-snapshots**. Exports may include a small lag (one
  write transaction worst case) relative to the latest
  committed write.
- **Deterministic tarball**. **Canonical markdown only** — the
  gzip'd tar contains the tenant's `markdown/` tree and nothing else
  (the derivable DuckDB index, `cache/`, and `spool/` are excluded;
  `rebuild` reconstructs the index from this markdown). See
  [`storage.md`](storage.md#per-tenant-directory-layout).
- **Blocking result**. The call returns
  `{format_version, tarball_b64, bytes, sha256}` once the whole export
  is assembled: `format_version` is the export-format version (int) and
  `sha256` is the hex digest of the tarball body, so consumers verify
  before treating the tarball as durable.
- **Failures**. Surface as a JSON-RPC `error` object whose `data`
  carries `retryable: bool` (see §Error `data`). Retryable errors invite the consumer to
  re-issue the call; non-retryable errors indicate corruption and
  require operator intervention.
- **Idempotency is the consumer's responsibility**. Re-running
  an export produces a new tarball with potentially different
  bytes (if writes happened in between); consumers key
  snapshots by `{tenant_id, started_at}`, not by content hash.

## MCP-over-HTTP framing

Standard JSON-RPC 2.0 envelope wrapping each tool call.
Tool-name mapping is:

```
search           → method = "tools/call", name = "search"
resolve          → method = "tools/call", name = "resolve"
...
update_page      → method = "tools/call", name = "update_page"
```

Tool discovery is the usual MCP `tools/list` response; every entry
carries its JSON Schema input definition plus two additive labels:
`_meta.escurel.execution: "deterministic" | "orchestration"` and
`scope: "agent" | "admin"`. **`tools/list` is role-scoped**: an
agent-role token receives only the `scope: "agent"` subset (28 tools it
can actually call); an admin token — and verifier-less dev mode —
receives the whole surface. The admin role is still enforced at
`tools/call` dispatch (`-32001`); the scope label is ratcheted against
the dispatch arms by `tool_registry_conformance`, so the two cannot
drift. The full (unfiltered) payload is also published as an OpenAPI
3.1 document at `GET /openapi.json` for non-MCP HTTP clients.

Long-running tools (`rebuild`, `compact_lanes`, `tenant_export`,
`tenant_import`) block until done and return their final result in
the JSON-RPC result. There is no SSE; live op streams use the
WebSocket transport (`/ws`).

### Error `data` (machine-readable refusals)

JSON-RPC refusals carry an additive
`error.data: { code, retryable, … }` object. `error.code` /
`error.message` are the frozen wire contract (never branch on message
wording); `data.code` is the stable string a client branches on, and
`data.retryable` tells it whether re-issuing the same call can ever
succeed. Codes in use:

| data.code | numeric | retryable | meaning |
|---|---|---|---|
| `admin_required` | `-32001` | no | admin-gated tool, agent token |
| `operator_required` | `-32001` | no | tenant registry tool, admin token that is not an operator |
| `failed_precondition` | `-32002` | no | e.g. foreign `tenant_id` on a single-tenant gateway |
| `forbidden` | `-32003` | no | authenticated but not permitted (ACL) |
| `tenant_suspended` | `-32003` | no | suspend gate; admin can `resume` |
| `read_only_replica` | `-32004` | **yes** | retry the same call against the writer |
| `unsupported_on_replica` | `-32005` | no | surface not wired on this replica |
| `publish_unavailable` | `-32006` | no | not a ducklake writer |
| `quota_exhausted` | `-32000` | **yes** | plus `dimension`, `retry_after_ms` |
| `layer_read_only` | `-32000` | no | pack-managed base page |
| `session_cap_reached` | `-32000` | yes | concurrent-sessions cap; retry later |
| `unknown_session` | `-32603` | no | session never opened / already closed — reopen |
| `event_not_found` | `-32602` | no | absent OR hidden by the event ACL (no existence oracle) |
| `already_assigned` | `-32602` | no | another worker won the `assign_event` CAS |
| `store_changed` | `-32000` | no | a page write's lane store refused a conditional write because the stored value moved, the remote store mirror holds a newer or undecided version of the page (an open store proposal locks it), or another write of the page is in flight to it (the message names the pending operation); read again and decide again |
| `store_unsequenced` | `-32000` | no | the page is mirrored to a remote store and this operation does not yet write through the mirror's write sequence; nothing was written |
| `store_codec` | `-32000` | no | the page cannot be held in the remote store's form (for a store that keeps a page's fields in a field block: the page has no front matter); nothing was reserved or written. Fix the bytes |
| `store_refused` | `-32000` | no | a remote store mirror operator tool refused: a start condition does not hold (another target than the ledger's, a ledger that exists already, something still undecided, another deployment owns the folder) |
| `store_file_too_large` | `-32000` | no | an upload's original is larger than the remote store mirror accepts (`ESCUREL_MIRROR_MAX_FILE_BYTES`, in `max_bytes`); nothing was deposited or written |
| `store_original_failed` | `-32000` | no | writing an upload's original to the remote store failed for a reason other than the store being unreachable or changed; the document was not kept |
| `store_not_configured` | `-32000` | no | a remote store mirror operator tool on a gateway that mirrors nothing |
| `store_unavailable` | `-32000` | **yes** | a page write's lane store (or the remote store a mirrored page is written to) could not be reached (a transient failure outlasted the retry budget); the working copy and the index were not written. For a page mirrored to a remote store the write **may still land**: the remote store may have applied it without answering, or apply it late, and the gateway then finishes it (the page shows the new bytes). Read the page again before retrying: if it already holds your bytes, the write landed; a retry on the old base then answers `store_changed` |

Errors without `data` are unclassified internal faults; treat as
non-retryable server errors. New codes are additive.

## WebSocket framing

Single endpoint, `/ws`. Connection auth in the upgrade request
(`Authorization: Bearer ...`). The upgrade applies the same tenant
suspend gate as `POST /mcp` (#247): a suspended tenant refuses
non-admin bearers with HTTP `403` (`tenant_suspended`) **before** the
socket opens; an admin still connects (to `resume`). Once connected,
the client sends a hello frame:

```jsonc
{ "type": "hello", "session": "sess_xyz" }    // attaches to an open CRDT session
// or
{ "type": "hello", "presence_only": true }    // presence + search subscriptions only
```

Message types:

| `type` | direction | payload |
|---|---|---|
| `op` | C→S | `{ session, op: <Loro op> }` |
| `op_ack` | S→C | `{ session, merged_version, content, conflicts, issues }` — to the **originator** |
| `peer_op` | S→C | `{ session, merged_version, content, op }` — to the **other** attached peers |
| `presence` | bidi | `{ session, user, anchor }` (heartbeat every 10 s) |
| `resync_required` | S→C | `{ session, skipped, message }` — this peer fell behind |
| `search_subscribe` | C→S | `{ subscription_id, q, k?, filter? }` — live search: runs the real ACL-fused search now (the initial `search_event` is the ack) and re-runs it on every index mutation, pushing updated hits; a missing/empty `q` answers `{type:"error", code:"invalid_subscription"}`; presence-only connections |
| `search_event` | S→C | `{ subscription_id, hits: [...] }` — the **current results** for the subscribed query, never a delta. A reconnecting client therefore needs no replay: it re-sends `search_subscribe` and the initial frame already carries whatever changed while it was away (asserted by `a_resubscribe_carries_what_changed_while_the_client_was_gone`). Subscriptions do not survive the socket, and are ACL-fused on every re-run, not only at subscribe time (`a_subscription_is_not_a_side_channel_around_the_acl`) |
| `event_subscribe` | C→S | `{ subscription_id, since_event_id?, filters? }` — push freshly captured bus events (#333); presence-only connections. `filters: { root_event_id?, run_id?, label_skill?, kind?, instance_page_id? }` narrows the push server-side (before the per-event ACL); a malformed filter answers `{type:"error", code:"invalid_subscription"}` and subscribes nothing. `filters: { chat_group_id }` makes it a **chat subscription** instead: `chat_message` frames (no `event` frames, no `since_event_id` replay — reconcile with `list_messages`) for that one group. It is exclusive (combined with any event filter → `invalid_subscription`) and gated by the same chat ACL as `list_messages` — at subscribe time and again for every message pushed, so access lost while the socket is open stops the push (`ESCUREL_WRITE_ACL`; refused → `{type:"error", code:"forbidden"}`, nothing subscribed) |
| `event_subscribe_ack` | S→C | `{ subscription_id }` — subscription is live |
| `event` | S→C | `{ subscription_id, event: <Event>, replayed? }` — one captured event this caller may read (`ESCUREL_EVENT_ACL` filtered, same rule as `list_inbox`); `replayed: true` marks catch-up frames |
| `event_assigned` | S→C | `{ subscription_id, event_id, instance_page_id, status }` — an event this subscription can see was just filed into an instance by `assign_event` (directly, or by a draft promotion), so it has left the inbox. Same filter and per-event ACL as `event`, checked on the event as it now stands. A separate frame because `event` means a new capture and clients dedupe it by `event_id`; an idempotent re-assign may announce again. Not sent to chat subscriptions |
| `chat_message` | S→C | `{ subscription_id, chat_group_id, msg: <ChatMessage> }` — one message `append_message` just **inserted** into the subscribed group (`msg` has the `list_messages` row shape: `msg_id, ts, role, content, embedded, author?, metadata?`). An idempotent `msg_id` retry inserts nothing and is not pushed again |
| `event_lagged` | S→C | `{ subscription_id, skipped, message }` — push stream has gaps; poll `list_inbox` (chat: `list_messages`) to catch up |
| `close` | C→S | `{ session, commit: bool }` |
| `error` | S→C | `{ code, message }` |

### The two connection modes (a state machine, not a flat table)

The `hello` frame chooses one of two modes **irrevocably** for the
socket's lifetime:

- **session mode** (`{hello, session}`) — the live-CRDT surface: `op` /
  `op_ack` / `peer_op` / `presence` (server-rebuilt, broadcast) /
  `resync_required` / `close`. `event_subscribe` is NOT available here
  and answers `unknown_frame`.
- **presence-only mode** (`{hello, presence_only: true}`) — the
  subscription surface: `event_subscribe` (+ ack/`event`/
  `event_lagged`), `search_subscribe`, and `presence` (echoed to the
  sender only, not broadcast).

A client that wants live co-editing AND event push holds two sockets.

### Resume (`since_event_id`)

Two shapes, chosen by the filter. A subscription scoped to a lineage
(`filters.root_event_id` or `filters.run_id`) resumes from that lineage's
own **event log**, any status — gap-free for the thread: a run event
stored `processed` while the socket was down is replayed, which the inbox
resume below could never do. This resume is by **log position**, not by
id order: everything after the row `since_event_id` names, in the log's
time order, and everything when that row is unknown to the lineage
(run events carry deterministic non-ULID ids, so an id compare would
skip a run's terminal). Dedupe by `event_id`. The bound is the list cap
(10 000 rows).

Otherwise, a reconnecting subscriber passes the last event id it
processed as `since_event_id`: after the ack, the **still-inbox** events captured
after that id are replayed oldest-first, marked `replayed: true`,
before the live stream. This is a **best-effort, inbox-only** resume,
not a gap-free one: the replay reads `list_inbox`, which is a queue,
not an event log — an event that was assigned or processed while the
subscriber was disconnected has left the inbox and is **not**
replayed. A consumer that must not miss terminal transitions
reconciles those via `list_events` on the instances it cares about.
The server subscribes to the live bus *before* the replay query, so an
event landing in between may arrive twice; **dedupe by `event_id`**
(duplicates are recoverable). Ordering rides the event-id sort — exact
for server-minted ULIDs; a caller-supplied id scheme must be monotonic
to resume on. The replay window is the most recent 10 000 inbox rows;
further behind than that, rebuild via `list_inbox` pagination.

### Token lifetime

Auth happens once, at the upgrade. The server does NOT re-verify the
bearer mid-connection: a socket outlives its token's `exp`, and an ACL
revocation bites at the next attach (documented above), not
immediately. Deployments that need a hard bound put an idle/lifetime
limit on the proxy in front (`kamal-proxy`), or the consumer reconnects
periodically — `since_event_id` replays what is still in the inbox
across the reconnect (best-effort; see Resume above).

### Multi-peer sessions

A session fans out. An `op` applied by one attached client is delivered to
every other client attached to the same session as a `peer_op`, and a
`presence` frame reaches the other peers (this is what makes live cursors
possible). The originator receives `op_ack` and **not** `peer_op` — it has
already been told its write landed, and applying its own edit twice is the
bug a naive echo introduces.

`peer_op` carries the merged `content` as well as the raw `op`, so a peer can
either apply the op to its local replica or render the merged text directly.

**Attaching is a read, and is ACL-gated.** A principal who may not read the
page — the same `may_read_instance` decision `expand` applies — is refused
the attach with `{ "type": "error", "code": "forbidden" }`. Without this a
session would be a side channel around the instance ACL, since a session's
live content is exactly the material being edited.

Two properties a client must design for:

- **ACL is evaluated at attach, not per frame.** Evaluating per frame would
  put a database round trip in front of every keystroke. The consequence is
  that an ACL revoked mid-session takes effect when that peer next attaches,
  not immediately. Disconnect a peer explicitly if you need revocation to
  bite at once.
- **Presence fields are server-rebuilt.** The server emits the `session` it
  knows the sender is attached to and copies through only `cursor`, `anchor`
  and `user`. A peer cannot make another peer see a frame that claims a
  different session, and unrecognised keys are dropped rather than relayed.
- **There is no replay of missed frames.** A peer that disconnects, or that
  falls far enough behind the per-session broadcast buffer to receive
  `resync_required`, must re-read the page (`expand`) and re-attach. The
  session's CRDT state is authoritative and lossless — what is not retained
  is the *delivery* history, so reconciliation is a re-read rather than a
  catch-up stream.

Live search subscriptions are the WS-only feature where the
server pushes new hits as new pages are indexed (useful for
agents watching for new events in a stream). Not v1; placeholder
in the schema, off behind a feature flag.

## Versioning

The MCP `initialize` handshake echoes the client's requested
`protocolVersion` when present (default `2025-06-18`) and reports
`serverInfo = { name: "escurel", version }`, where `version` is the
`escurel-server` crate semver (`CARGO_PKG_VERSION`) — not a bare `1`.

There is **no** separate WebSocket protocol-version string
(`escurel-ws/1` is **not implemented** — the `/ws` upgrade performs no
version negotiation).

The MCP tool JSON Schemas are served via the `tools/list` handshake so
client implementations can pin to a version.
