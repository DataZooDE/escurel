---
kind: skill
id: note
title: Note
summary: Freeform or topical note with optional project, person, and document links.
description: A freeform or topical note capturing ideas, meeting takeaways, or reference material.
acl:
  read: [public]
  create: [public]
  update: [public]
  delete: [public]
required_frontmatter: [title]
optional_frontmatter: [at, tags, project, about, related, source, author]
fields:
  - {name: title, kind: string, required: true, non_blank: true}
  - {name: at, kind: datetime}
  - {name: tags, kind: string}
  - {name: project, kind: link, to: project}
  - {name: about, kind: link, to: [person, document, project, decision, note]}
  - {name: related, kind: link, to: [note, decision]}
  - {name: source, kind: string}
  - {name: author, kind: string}
---

# note

A lightweight Markdown note — meeting minutes, reading takeaways, how-to snippets, or scratch thoughts. Link to related `[[project::*]]`, `[[person::*]]`, `[[decision::*]]`, or `[[document::*]]` pages so `neighbours` and `provenance_ancestry` connect ideas across time.

## Required fields

- `title` — short human title

## Optional fields

- `at` — ISO-8601 timestamp or date (`YYYY-MM-DD` / RFC 3339)
- `tags` — list of short topic tags
- `project` — `[[project::*]]` this note belongs to
- `about` — `[[person::*]]`, `[[document::*]]`, or other referent
- `related` — related `[[note::*]]` or `[[decision::*]]` links
- `source` — URL or origin reference
- `author` — `[[person::*]]` or name
