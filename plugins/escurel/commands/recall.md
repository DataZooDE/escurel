---
description: Search Escurel token-efficiently and answer with cited [[wikilink]] references
argument-hint: "<question or topic to recall>"
---

Answer the user's question from Escurel using minimal context tokens. Arguments: $ARGUMENTS

Use the `escurel-knowledge` skill.

1. Start with a focused `search(q=..., k=5)` (optionally filtered by `skill` or `page_kind` if the query names a specific type such as `decision` or `project`).
2. Inspect the returned snippets first. Call `expand(page_id=...)` **only** on the 1–3 highest-relevance pages needed to answer completely.
3. If the question asks *why* a decision was made, what depends on it, or how entities connect:
   - Follow `resolve(wikilink=...)` on referenced `[[skill::slug]]` links, or
   - Call `neighbours(page_id=...)` / `provenance_ancestry(page_id=..., direction="up")`.
4. Synthesize a concise, grounded answer citing every source with its `[[skill::slug]]` wikilink. If nothing relevant exists in the KB, state that clearly instead of guessing, and offer `/escurel:remember` or `/escurel:ingest`.
