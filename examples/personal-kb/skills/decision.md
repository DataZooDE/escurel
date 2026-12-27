---
kind: skill
id: decision
title: Decision
summary: Recorded decision with status, rationale, and provenance links.
description: A recorded choice with rationale, alternatives considered, and links to supporting notes, projects, or people.
acl:
  read: [public]
  create: [public]
  update: [public]
  delete: [public]
required_frontmatter: [at, title, status]
optional_frontmatter: [decided_by, project, motivated_by, justified_by, supersedes, abandons, tags]
fields:
  - {name: at, kind: datetime, required: true}
  - {name: title, kind: string, required: true, non_blank: true}
  - {name: status, kind: enum, values: [active, superseded, reversed], required: true}
  - {name: decided_by, kind: link, to: person}
  - {name: project, kind: link, to: project}
  - {name: motivated_by, kind: link, to: [note, project]}
  - {name: justified_by, kind: link, to: [document, note]}
  - {name: supersedes, kind: link, to: decision, acyclic: true}
  - {name: abandons, kind: string}
  - {name: tags, kind: string}
---

# decision

A committed choice — capturing *what* was decided and *why*, linked to the `[[project::*]]` it shapes, the `[[person::*]]` who made it, and any `[[note::*]]` or `[[document::*]]` evidence behind it. Use `supersedes: "[[decision::*]]"` in frontmatter (quoted so YAML parses it as a string rather than a nested list) when reversing or replacing an earlier choice so `provenance_ancestry` traces the history.

## Required fields

- `at` — when the decision was made (ISO-8601)
- `title` — concise summary of the choice
- `status` — `active` | `superseded` | `reversed`

## Optional fields

- `decided_by` — `[[person::*]]`
- `project` — `[[project::*]]`
- `motivated_by` — goal or problem statement (`[[note::*]]` / `[[project::*]]`)
- `justified_by` — supporting evidence (`[[document::*]]` / `[[note::*]]`)
- `supersedes` — earlier `[[decision::*]]` replaced by this one
- `abandons` — alternative or path explicitly dropped
- `tags` — topic labels
