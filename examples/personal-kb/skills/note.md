---
kind: skill
id: note
description: A freeform or topical note capturing ideas, meeting takeaways, or reference material.
acl:
  read: [public]
  create: [public]
  update: [public]
  delete: [public]
required_frontmatter: [title]
optional_frontmatter: [at, tags, project, about, related, source, author]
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
