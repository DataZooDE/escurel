---
name: escurel-modeling
description: >
  Designing Escurel knowledge-base ontologies: authoring skill pages (`kind: skill`),
  typed `fields:` schemas (enums, dates, `kind: link` wikilink targets), starter
  packs (`personal-kb` vs `project-memory`), `acl:` permissions for small teams,
  `autonomy: review` draft workflows, and provenance links. Use when adding new
  entity types, tightening validation, or evolving a workspace schema.
version: 2026.12.19
user-invocable: false
---

# Escurel Ontology & Skill Modeling

**See also:** `escurel-knowledge`, `escurel-ingest`, `escurel-sync`

## Starter packs

- **`personal-kb`** (5 skills): `note`, `project`, `decision`, `person`, `document`. Best default for solo power users and general small-team knowledge bases.
- **`project-memory`** (15 skills): `stakeholder`, `goal`, `expectation`, `constraint`, `hypothesis`, `analysis`, `result`, `decision`, `conclusion`, `dataset`, `priority`, `project`, `success_criterion`, plus helper skills. Built for data science / research teams tracking provenance and expectation drift (`provenance_ancestry`, `provenance_path`, `expectation_drift`, `abandoned_paths`).

## Anatomy of a skill page (`markdown/skills/<name>.md`)

```markdown
---
kind: skill
id: meeting
title: Meeting Note
summary: Structured notes, decisions, and follow-ups from a call or workshop.
description: Structured notes and action items from a call or workshop.
fields:
  - name: date
    kind: date
    required: true
  - name: duration_minutes
    kind: int
  - name: confidence
    kind: float
    min: 0
    max: 1
  - name: shared_externally
    kind: bool
  - name: project
    kind: link
    target_skill: project
  - name: related
    kind: link
    target_skill: [person, note]
  - name: status
    kind: enum
    values: [draft, shared, archived]
  - name: tags
    kind: string
actions:
  - name: capture-decision
    kind: event
    label: Capture decision
    event: decision
acl:
  read: [public]
  create: [public]
  update: [public]
  delete: [owner]
---

Capture decisions with links to `[[decision::...]]` and follow-up tasks clearly.
```

### Valid `fields:` kinds & syntax

- Prefer YAML sequence syntax (`- name: ... / kind: ...`), which preserves field order for generated forms.
- Valid `kind:` values are strictly: `string`, `int`, `float`, `bool`, `date`, `datetime`, `enum`, `link`. (There is **no** `kind: list`; use `kind: string` for freeform lists/tags or `kind: link` with `target_skill: [skill_a, skill_b]`.)
- For `kind: link`, specify the target skill(s) using `target_skill:` (or its alias `to:` / `skill:`). Never use `target:` — the parser ignores it.
- Always include a concise `summary:` (under 200 chars) in addition to `description:` to avoid `summary_missing` validation warnings.
- Optional `actions:` entries declare buttons/follow-on actions as a YAML sequence of objects with `name`, `kind` (`event` or `prompt`), and `label`, plus `event: <skill-id>` (for `kind: event`) or `prompt: <text>` (for `kind: prompt`).

## Key modeling rules

- **Always quote wikilinks in YAML frontmatter:** Write `project: "[[project::atlas]]"`, never `project: [[project::atlas]]`.
- **Keep `id` stable and kebab-case:** `page_id` is `markdown/skills/<id>.md` for skills and `markdown/instances/<skill>/<id>.md` for instances.
- **Tighten `acl:` when moving from solo to team:** Starter packs ship with `public` read/create for zero-friction local onboarding. On shared OIDC servers, restrict sensitive skills to named groups (e.g., `read: [owner, engineering]`).
- **Human-in-the-loop review (`autonomy: review`):** Add `autonomy: review` to high-stakes skills (e.g. `decision`) when autonomous agents should hold writes as drafts and humans approve via `escurel draft promote` or VS Code/Desktop Review. Note which MCP profile exposes each tool:
  - `personal` (10 tools): core read/search/write/ingest/provenance only — **no** draft or inbox tools. With `?profile=personal`, `list_skills` returns `open_draft_count` when drafts are waiting (omitted when zero); point the user to `escurel draft list` or `?profile=knowledge`.
  - `knowledge` (21 tools): adds `fetch_blob`, `validate`, `capture_event`, `list_events`, `list_inbox`, `assign_event`, `query_instance`, `list_drafts`, `diff_draft`, `promote_draft`, `discard_draft` — **no** `create_draft`.
  - `agent` / `full`: additionally include `create_draft`, sessions, chat, and run tools.
- **Validate before promoting:** In `knowledge`/`agent` profiles (or via `escurel page validate`), check frontmatter types and link targets before writing.
