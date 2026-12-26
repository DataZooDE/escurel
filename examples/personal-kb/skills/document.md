---
kind: skill
id: document
title: Document
summary: Uploaded PDF, Office, Markdown, or text file extracted and chunked for search.
description: An uploaded PDF, Word, PowerPoint, Excel, Markdown, or plain-text file extracted and chunked for search.
acl:
  read: [public]
  create: [public]
backend:
  kind: document
  accepts:
    - application/pdf
    - application/vnd.openxmlformats-officedocument.wordprocessingml.document
    - application/vnd.openxmlformats-officedocument.presentationml.presentation
    - application/vnd.openxmlformats-officedocument.spreadsheetml.sheet
    - text/markdown
    - text/plain
  chunk:
    max_chars: 800
    overlap: 80
optional_frontmatter: [title, source, project, about, author, tags]
fields:
  - {name: title, kind: string}
  - {name: source, kind: string}
  - {name: project, kind: link, to: project}
  - {name: about, kind: link, to: [person, decision, note, project]}
  - {name: author, kind: string}
  - {name: tags, kind: string}
---

# document

A **document-backed** skill for uploaded files. Deposit files via `ingest_upload` (or `POST /ingest/upload`); escurel extracts text in-process (PDF, DOCX, PPTX, XLSX, Markdown, plain text), chunks it for hybrid search, and retains the original bytes.

Document instances are read-only projections of their uploaded original bytes; use `update_page` on a `[[note::*]]` or `[[decision::*]]` that links to `[[document::<id>]]` when adding commentary.

## Optional fields

- `title` — human title carried from the upload
- `source` — file path, folder, or origin
- `project` — `[[project::*]]` this document belongs to
- `about` — related `[[person::*]]` or `[[decision::*]]`
- `author` — `[[person::*]]` or author name
- `tags` — topic labels
