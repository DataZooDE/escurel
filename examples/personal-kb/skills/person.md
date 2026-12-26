---
kind: skill
id: person
title: Person
summary: Contact, colleague, or collaborator referenced across projects and decisions.
description: A person, colleague, contact, or collaborator referenced across notes, projects, and decisions.
acl:
  read: [public]
  create: [public]
  update: [public]
  delete: [public]
required_frontmatter: [name]
optional_frontmatter: [role, org, email, tags, notes]
fields:
  - {name: name, kind: string, required: true, non_blank: true}
  - {name: role, kind: string}
  - {name: org, kind: string}
  - {name: email, kind: string}
  - {name: tags, kind: string}
  - {name: notes, kind: string}
---

# person

A human contact or collaborator. Referenced via `[[person::<id>]]` from projects (`owner:`), decisions (`decided_by:`), notes (`author:` / `about:`), and documents.

## Required fields

- `name` — display name

## Optional fields

- `role` — role or relationship
- `org` — team, company, or organisation
- `email` — contact address
- `tags` — topic or group labels
- `notes` — brief context
