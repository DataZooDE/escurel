---
name: escurel-knowledge
description: >
  Token-efficient reading, searching, exporting, linking, and writing in an Escurel knowledge
  base via MCP tools (`search`, `resolve`, `expand`, `export_page`, `neighbours`, `list_skills`,
  `list_instances`, `update_page`, `delete_page`, `ingest_upload`, `provenance_ancestry`, `validate`,
  `capture_event`, `list_events`, `list_inbox`, `assign_event`, `dismiss_event`, `query_instance`,
  `fetch_blob`, `list_drafts`, `diff_draft`, `promote_draft`, `discard_draft`) and
  the `escurel` CLI. Use whenever recalling context, saving notes/decisions/projects/people,
  updating pages safely with CAS, or traversing wikilinks and provenance.
version: 2026.12.19
user-invocable: false
---

# Escurel Knowledge Workflow (Token-Efficient)

**See also:** `escurel-setup`, `escurel-ingest`, `escurel-modeling`

## Golden rules (minimize tokens, prevent data loss)

1. **Always `search` before `expand` or `update_page`.** Never dump whole directories or call `list_instances` blindly when a targeted `search(q=..., k=5)` returns the exact blocks you need.
2. **Discover types once with `list_skills`.** Check each skill's `fields:` schema and required enums before creating or editing an instance page.
3. **Quote wikilinks in YAML frontmatter.** Always write `"[[project::atlas-kb]]"` in frontmatter — unquoted `[[...]]` parses as nested YAML arrays instead of a string.
4. **Use optimistic locking (`base_sha256`) on edits.** Call `expand(page_id=...)` first to get `content_sha256`, then pass `base_sha256` to `update_page` so concurrent edits from another device or teammate fail cleanly instead of being overwritten.
5. **Cite sources with `[[skill::slug]]` wikilinks** when answering the user so they can click straight to the canonical Markdown page in VS Code or `escurel ui`.

## MCP tool profiles

| Profile | Tools | Schema size | When to use |
|---|---|---|---|
| `personal` (default) | 19: `list_skills`, `list_instances`, `search`, `resolve`, `expand`, `export_page`, `neighbours`, `update_page`, `delete_page`, `ingest_upload`, `provenance_ancestry`, `capture_event`, `list_inbox`, `assign_event`, `dismiss_event`, `list_drafts`, `diff_draft`, `promote_draft`, `discard_draft` | `< 16 KB` | Daily Claude Code & Claude Desktop use (KB CRUD, export, inbox triage, draft review) |
| `knowledge` | 23 (`personal` + `fetch_blob`, `validate`, `list_events`, `query_instance`) | Compact | Workflows needing original blobs, validation, event history, or stored queries |
| `agent` | All non-admin agent tools | Larger | Team agents using drafts (`create_draft`), sessions, or chat |
| `full` | All tools including admin | Largest | Server operators & administrators |

Per-request narrowing (`?profile=` or `X-Escurel-Profile`) can only narrow — never widen — the server's configured profile.

**Held writes in `personal`:** when `list_skills` returns `open_draft_count`, that many visible drafts await review (the field is omitted when the count is zero). Inspect them directly with `list_drafts` / `diff_draft` and promote or reject them with `promote_draft` / `discard_draft` (or `escurel draft list`).

## Recall loop

1. `search(q="...", k=5)` — optionally filter with `skill="decision"` or `page_kind="instance"`.
2. `resolve(wikilink="[[decision::duckir-migration]]")` -> `expand(page_id=...)` only for the 1–3 pages needed to answer accurately.
3. Use `neighbours(page_id=...)` for direct incoming/outgoing links, or `provenance_ancestry(page_id=..., direction="up")` to trace what a decision rests on.

## Write loop

1. Call `list_skills` (if you don't know the skill's `fields:` yet) and `search` to avoid creating duplicates.
2. Page IDs follow `markdown/instances/<skill>/<slug>.md` (lowercase kebab-case slug).
3. Author valid Markdown with YAML frontmatter:
   ```markdown
   ---
   kind: instance
   skill: decision
   id: adopt-duckir
   at: 2026-12-19T10:00:00Z
   title: Adopt DuckIR vector index on DuckDB 2.0.1
   status: active
   project: "[[project::escurel-local]]"
   decided_by: "[[person::alex]]"
   ---

   ## Context
   ...
   ```
   Typed links must point at existing pages: create the linked `project` and `person` first (or leave the field out), otherwise the write fails with `relation_unresolved`.
4. Write via `update_page(page_id="markdown/instances/decision/adopt-duckir.md", content=..., base_sha256="")` when creating a brand-new page: the empty string means create-only, so an existing page with that slug is reported as a conflict instead of overwritten. When editing, pass the `content_sha256` from `expand`. Never omit `base_sha256` — omitting it skips overwrite protection entirely.
5. On a team server with `autonomy: review`, prefer `capture_event` (`knowledge`/`agent`/`full`) or `create_draft` (`agent`/`full`) so a human reviews and promotes the change.

## CLI equivalents (JSON default, `--format table` for humans)

In zero-pre-install plugin mode, invoke `"${CLAUDE_PLUGIN_ROOT}/bin/escurel-launcher"` (or fall back to `escurel` if it is on `PATH`):

```sh
escurel search "migration plan" --k 5 --format table
escurel resolve '[[project::escurel-local]]'
escurel page expand markdown/instances/project/escurel-local.md
escurel link neighbours markdown/instances/project/escurel-local.md --direction in
escurel provenance ancestry markdown/instances/decision/adopt-duckir.md --direction up
```
