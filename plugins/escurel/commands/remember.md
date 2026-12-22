---
description: Save a structured note, decision, project, or person into Escurel with typed frontmatter and wikilinks
argument-hint: "<what to remember (note, decision, project, person, or context)>"
---

Capture structured knowledge into Escurel cleanly and without duplicates. Arguments: $ARGUMENTS

Use the `escurel-knowledge` and `escurel-modeling` skills.

1. Call `list_skills` (unless already known in this session) to check the available skills and their `fields:` schemas in the active workspace.
2. Call `search` with key terms from the user's request (`k=5`) to check if an existing page should be updated instead of creating a duplicate.
3. If updating an existing page:
   - Call `expand` on that `page_id` to read its current content and `content_sha256`.
   - Preserve existing content and links; merge the new information cleanly.
   - Pass `base_sha256` to `update_page` so concurrent edits are never silently overwritten.
4. If creating a new page:
   - Choose the best matching skill (`note`, `decision`, `project`, `person`, or custom skill) and a clear lowercase kebab-case slug (`markdown/instances/<skill>/<slug>.md`).
   - Include valid YAML frontmatter matching the skill's `fields:` and **always quote wikilinks in frontmatter** (e.g. `project: "[[project::atlas]]"`).
   - Link related entities discovered during step 2 with `[[skill::slug]]` wikilinks.
   - Write via `update_page` with `base_sha256=""` (create-only: it fails with a conflict instead of overwriting an existing page with the same slug).
5. Report the created/updated `page_id`, its `[[skill::slug]]` wikilink, and any linked pages concisely.
