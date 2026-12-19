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
description: Structured notes and action items from a call or workshop.
fields:
  date:
    kind: date
    required: true
  project:
    kind: link
    target: project
  attendees:
    kind: list
    items:
      kind: link
      target: person
  status:
    kind: enum
    values: [draft, shared, archived]
acl:
  read: [public]
  create: [public]
  update: [public]
  delete: [owner]
---

Capture decisions with links to `[[decision::...]]` and follow-up tasks clearly.
```

## Key modeling rules

- **Always quote wikilinks in YAML frontmatter:** Write `project: "[[project::atlas]]"`, never `project: [[project::atlas]]`.
- **Keep `id` stable and kebab-case:** `page_id` is `markdown/skills/<id>.md` for skills and `markdown/instances/<skill>/<id>.md` for instances.
- **Tighten `acl:` when moving from solo to team:** Starter packs ship with `public` read/create for zero-friction local onboarding. On shared OIDC servers, restrict sensitive skills to named groups (e.g., `read: [owner, engineering]`).
- **Human-in-the-loop review (`autonomy: review`):** Add `autonomy: review` to high-stakes skills (e.g. `decision`) when autonomous agents should submit held writes via `create_draft` and humans approve via `escurel draft promote` or VS Code Review. (Switch reviewing clients from `--profile personal` to `--profile knowledge` or `--profile agent` when using drafts.)
- **Validate before promoting:** In `knowledge`/`agent` profiles (or via `escurel page validate`), check frontmatter types and link targets before writing.
