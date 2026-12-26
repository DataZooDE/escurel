# personal-kb — Personal & Small-Team Knowledge Base Starter Pack

A minimal, general-purpose five-skill ontology for personal second brains and small teams:

- [`note`](skills/note.md) — freeform or topical notes, meeting takeaways, and reference snippets.
- [`project`](skills/project.md) — active, paused, or completed initiatives that group notes, decisions, people, and documents.
- [`decision`](skills/decision.md) — committed choices with rationale and links to supporting evidence or people.
- [`person`](skills/person.md) — colleagues, contacts, and collaborators referenced across projects and decisions.
- [`document`](skills/document.md) — uploaded PDF, DOCX, PPTX, XLSX, Markdown, and plain-text files extracted and chunked for hybrid search (`ingest_upload` / `/ingest`).

Each skill declares structured `fields:` constraints (enums, ISO dates/timestamps, and typed `kind: link` targets) so `list_skills` exposes typed field shapes and `validate` / `update_page` catch typos or broken references at write time. Always quote wikilinks inside YAML frontmatter (e.g. `project: "[[project::atlas-kb]]"`) so YAML parses them as strings rather than nested lists.

## Quickstart (local CLI + MCP)

1. **Initialize a local workspace** with the `personal-kb` starter pack and start the background gateway:

   ```sh
   escurel init --pack personal-kb
   escurel up
   ```

2. **Connect your AI client** (defaults to `--profile personal`, exposing the 10 core tools under 8 KB):

   ```sh
   escurel connect claude-code
   # or: escurel connect claude-desktop
   # or: escurel connect vscode
   ```

3. **Ingest documents** (PDF, DOCX, PPTX, XLSX, Markdown, plain text) into the `document` skill:

   ```sh
   escurel ingest ./notes/ ./reports/quartalsbericht.pdf --recursive
   ```

4. **Server / CI seeding:** You can also seed directly into a gateway tenant via `ESCUREL_SEED_DIR=examples/personal-kb` and pair with `ESCUREL_MCP_TOOL_PROFILE=personal` (or `POST /mcp?profile=personal`).

## Multi-device & small-team guidance

- **Syncing across devices:** Configure a synced folder (`escurel init --pack personal-kb --sync-dir ~/OneDrive/Escurel` or `escurel mirror login onedrive|gdrive`) so canonical Markdown and uploaded blobs stay portable across machines.
- **Team ACLs (`acl:`):** The starter skills ship with `acl: { read: [public], create: [public], ... }` for frictionless single-user use. When sharing a workspace with a team, tighten `acl:` on sensitive skills or instances to named groups/owners (e.g. `read: [owner, engineering]`) and run with OIDC auth enabled.
- **Human-in-the-loop review (`autonomy: review`):** Add `autonomy: review` to skills (such as `decision` or `project`) when autonomous agents should stage writes as drafts (`create_draft` / `escurel draft promote`) for human approval instead of landing directly on the base timeline. Note that `?profile=personal` omits `create_draft`/`validate`; switch clients that review held drafts to `--profile knowledge` or `--profile agent`.
