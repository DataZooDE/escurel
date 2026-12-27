---
kind: skill
id: project
title: Project
summary: Bounded project or workstream with status, owner, and linked notes/decisions.
description: A personal or team project with a status, owner, and linked notes, decisions, and documents.
acl:
  read: [public]
  create: [public]
  update: [public]
  delete: [public]
required_frontmatter: [title, status]
optional_frontmatter: [at, owner, part_of, tags, summary]
fields:
  - {name: title, kind: string, required: true, non_blank: true}
  - {name: status, kind: enum, values: [active, paused, completed, archived], required: true}
  - {name: at, kind: datetime}
  - {name: owner, kind: link, to: person}
  - {name: part_of, kind: link, to: project, acyclic: true}
  - {name: tags, kind: string}
  - {name: summary, kind: string}
---

# project

A bounded initiative or workstream. Notes, decisions, and documents link to a project (`project: "[[project::<id>]]"` in frontmatter or inline `[[project::<id>]]` wikilinks) so `neighbours` gathers everything connected to it in one traversal.

## Required fields

- `title` — project name
- `status` — `active` | `paused` | `completed` | `archived`

## Optional fields

- `at` — when the project started (ISO-8601)
- `owner` — `[[person::*]]` leading the project
- `part_of` — parent `[[project::*]]` for nested sub-projects
- `tags` — topic labels
- `summary` — short status overview
