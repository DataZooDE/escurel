# personal-kb — Personal & Small-Team Knowledge Base Starter Pack

A minimal, general-purpose five-skill ontology for personal second brains and small teams:

- [`note`](skills/note.md) — freeform or topical notes, meeting takeaways, and reference snippets.
- [`project`](skills/project.md) — active, paused, or completed initiatives that group notes, decisions, people, and documents.
- [`decision`](skills/decision.md) — committed choices with rationale and links to supporting evidence or people.
- [`person`](skills/person.md) — colleagues, contacts, and collaborators referenced across projects and decisions.
- [`document`](skills/document.md) — uploaded PDF, DOCX, PPTX, XLSX, Markdown, and plain-text files extracted and chunked for hybrid search (`ingest_upload` / `/ingest`).

## Usage

Seed `examples/personal-kb/` into a tenant via `ESCUREL_SEED_DIR=examples/personal-kb` (or `update_page` for each file under `skills/`). Pair with `ESCUREL_MCP_TOOL_PROFILE=personal` (or `POST /mcp?profile=personal`) to keep the MCP tool surface under 8 KB (~10 core tools).
