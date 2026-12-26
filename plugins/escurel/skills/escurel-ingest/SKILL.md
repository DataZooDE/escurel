---
name: escurel-ingest
description: >
  Ingesting PDF, DOCX, PPTX, XLSX, Markdown, and plain-text files or whole folder
  trees into Escurel via `escurel ingest` and the `ingest_upload` MCP tool, how
  `document`-backend skills extract and chunk binaries, MIME type inference, batch
  flags (`--recursive`, `--fail-on-error`), and verifying searchability. Use when
  importing documents or folders into a knowledge base.
version: 2026.12.19
user-invocable: false
---

# Escurel Document Ingestion Cheat Sheet

**See also:** `escurel-knowledge`, `escurel-modeling`, `escurel-sync`

## How document ingestion works

A skill declaring an external `document` backend (such as `document` in `examples/personal-kb`) accepts binary and text files, stores the original blob under `blobs/`, creates a canonical Markdown overlay page under `markdown/instances/<skill>/`, and extracts + chunks the text into DuckDB for hybrid vector + BM25 search.

**Formats the shipped `document` skill accepts:** PDF (`.pdf`), Word (`.docx`), PowerPoint (`.pptx`), Excel (`.xlsx`), Markdown (`.md`), and plain text (`.txt`).

**Types the CLI only infers:** without `--content-type`, `escurel ingest` also recognizes `.csv`, `.json`, `.html`, and `.xml`. The shipped `document` skill does **not** accept those types, so they end as `no_handler_skill` until you add a custom `document`-backend skill whose accepted MIME types include them.

**Titles:** for Markdown, `--title` wins, then the frontmatter `title:`; batch ingest falls back to the filename.

## CLI ingestion (single file, multi-file, recursive folder)

In zero-pre-install plugin mode, invoke `"${CLAUDE_PLUGIN_ROOT}/bin/escurel-launcher"` (or fall back to `escurel` if it is on `PATH`).

```sh
# Single file (MIME inferred from extension)
escurel ingest ./reports/q4-review.pdf

# Multiple files and directories recursively
escurel ingest ./notes/ ./reports/q4-review.pdf --recursive

# Script / CI mode: exit non-zero if any file in the batch fails (still emits summary)
escurel ingest ./archive/ --recursive --fail-on-error

# Override MIME type, title, or target document skill
escurel ingest ./export.dat --content-type text/plain --title "Q4 Export" --skill document
```

## MCP ingestion (`ingest_upload`)

When a file is already available in context or small enough to upload directly over MCP (included in the default `personal` profile), call `ingest_upload` and then verify indexing with `search`. For large local PDFs/Office trees, prefer running `escurel ingest` via shell so file bytes stream directly over HTTP without bloating the LLM context window.

## Gotchas

- **Requires a `document`-backend skill:** Workspaces initialized with `--pack personal-kb` already include `markdown/skills/document.md`. If ingest returns `no_handler_skill`, verify `escurel skill list` includes a skill whose backend is `document` and whose accepted MIME types match the file.
- **Symlinks & ignored files:** Recursive `escurel ingest` skips ignored system junk (`.DS_Store`, `Thumbs.db`, temporary Office `~$*` lock files, `.git/`) and guards against symlink escapes.
- **Synced folders:** Plain `.md` files dropped directly into a workspace's `markdown/` folder (or `--sync-dir`) are picked up automatically by the local folder watcher in local mode — you only need `escurel ingest` for binary documents (PDF/DOCX/PPTX/XLSX) or when pushing to a remote server.
