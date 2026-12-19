---
kind: skill
id: project
description: A personal or team project with a status, owner, and linked notes, decisions, and documents.
acl:
  read: [public]
  create: [public]
  update: [public]
  delete: [public]
required_frontmatter: [title, status]
optional_frontmatter: [at, owner, part_of, tags, summary]
---

# project

A bounded initiative or workstream. Notes, decisions, and documents link to a project (`project: [[project::<id>]]` or inline `[[project::<id>]]` wikilinks) so `neighbours` gathers everything connected to it in one traversal.

## Required fields

- `title` — project name
- `status` — `active` | `paused` | `completed` | `archived`

## Optional fields

- `at` — when the project started (ISO-8601)
- `owner` — `[[person::*]]` leading the project
- `part_of` — parent `[[project::*]]` for nested sub-projects
- `tags` — topic labels
- `summary` — short status overview
