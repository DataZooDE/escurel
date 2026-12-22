---
description: Diagnose local or remote Escurel issues (daemon, auth, retrieval mode, DuckDB, sync) and recommend exact fixes
argument-hint: "[symptom or error message]"
---

Diagnose an Escurel issue from live state and give a concrete, verified fix. Arguments: $ARGUMENTS

Use the `escurel-operate` and `escurel-setup` skills.

1. Determine whether the user is targeting a **local** workspace or a **remote** server (`ESCUREL_SERVER` set).
2. For local mode, run read-only diagnostics first (invoke `"${CLAUDE_PLUGIN_ROOT}/bin/escurel-launcher"` in plugin mode, or fall back to `escurel` if on `PATH`):
   - `escurel --version`
   - `escurel status --format table`
   - `escurel doctor --format table`
   - Check recent lines of the local server log if the daemon failed to start or is unhealthy.
3. For remote mode, run:
   - `escurel whoami`
   - `escurel admin health` (or curl `/healthz` and `/readyz`)
4. Identify the root cause cleanly — e.g.:
   - Daemon stopped or stale `server.lock` -> `escurel up` (or `escurel down --force && escurel up`).
   - `semantic_search_disabled` / `fts_only` -> missing `GEMINI_API_KEY` / `OPENAI_API_KEY` / `OPENROUTER_API_KEY` in the daemon environment, or `provider = "zero"`.
   - Re-embed cost guard triggered -> explain why and ask before running `escurel up --confirm-reembed`.
   - Loose token permissions -> fix to `0600` (`chmod 600` on Unix).
   - `quarantined` tenant on remote server -> `escurel admin migrate-kind`.
   - `pages_skipped` -> inspect malformed frontmatter (often unquoted `[[wikilinks]]` in YAML), fix, and re-index.
5. Present the root cause, the exact command(s) to fix it, and offer to apply & re-verify with `escurel doctor`.
