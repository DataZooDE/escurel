---
kind: skill
id: document
title: Document
summary: Uploaded SLA contracts, German/English quality reports, and PDFs extracted for hybrid search.
description: Document-backed skill accepting plain text, Markdown, PDF, DOCX, PPTX, and XLSX uploads.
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
optional_frontmatter: [title, source, supplier, author, tags]
fields:
  - {name: title, kind: string}
  - {name: source, kind: string}
  - {name: supplier, kind: link, to: supplier}
  - {name: author, kind: string}
  - {name: tags, kind: string}
---

# document

Document-backed skill for supplier SLA agreements, German quality notices (`Prüfberichte`), and
logistics advisories. Supports UTF-8, UTF-8 BOM, and Windows-1252 German umlaut decoding.
