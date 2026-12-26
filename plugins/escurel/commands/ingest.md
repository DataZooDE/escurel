---
description: Ingest PDF, DOCX, PPTX, XLSX, Markdown, or folders into Escurel and verify searchability
argument-hint: "<file-or-folder paths...> [--skill document]"
---

Ingest files or directories into Escurel's `document`-backend skill. Arguments: $ARGUMENTS

Use the `escurel-ingest` skill.

1. Verify the target path(s) exist locally and confirm a `document`-backend skill is available (`list_skills` or `escurel skill list`).
2. Run `"${CLAUDE_PLUGIN_ROOT}/bin/escurel-launcher" ingest <paths...> --recursive --fail-on-error` (falling back to `escurel` if on `PATH`; add `--skill <name>` or `--content-type <mime>` only if specified by the user; omit `--recursive` for a single file if preferred, though `--recursive` handles mixed file + directory lists safely).
3. Inspect the JSON summary: report how many files succeeded, any skipped/ignored files, and any errors.
4. Run a quick `search` on a distinctive term from the ingested document(s) to verify extraction and indexing succeeded, and report the resulting `[[document::...]]` wikilink(s).
