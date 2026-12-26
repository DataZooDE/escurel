---
name: escurel-operate
description: >
  Operating and troubleshooting Escurel in both local mode (`escurel doctor`,
  `escurel status`, `/readyz` components & notices, `retrieval_mode`, DuckDB
  self-healing rebuilds, `--confirm-reembed` cost guard, `server.lock`, clean
  shutdown) and server mode (`ESCUREL_MODE=server`, OIDC auth, agent tokens,
  `/metrics`, DuckDB 2.0.1 + DuckIR). Use when diagnosing errors, degraded search,
  startup failures, or operating a gateway.
version: 2026.12.19
user-invocable: false
---

# Escurel Diagnostics & Operations

**See also:** `escurel-setup`, `escurel-sync`

## First-line local triage

In zero-pre-install plugin mode, invoke `"${CLAUDE_PLUGIN_ROOT}/bin/escurel-launcher"` (or fall back to `escurel` if it is on `PATH`).

```sh
escurel status --format table
escurel doctor --format table
```

Check these signals first:
- **Daemon not running / stale lock:** `escurel status` reads `server.lock` metadata and decides liveness from the OS advisory lock the daemon holds (not from the PID), so a lock left by a crash is reported as `stale_lock`. Restart with `escurel up` (or `escurel down --force` if a wedged process ignores graceful loopback `POST /shutdown`).
- **Retrieval mode (`fts_only` vs `hybrid`):** `escurel status` reports `retrieval_mode` per workspace, derived from `components.semantic_search` on `/readyz` (`true` → `hybrid`, `false` → `fts_only`). `escurel doctor` reports a workspace as `degraded`, with a `fix_hint`, when a hosted provider is configured but semantic search is off. When the mode is `fts_only`, either `provider = "zero"` is selected or the hosted API key env var (`GEMINI_API_KEY` / `OPENAI_API_KEY` / `OPENROUTER_API_KEY`) is missing from the daemon's environment.
- **Re-embed cost guard:** If `escurel up` refuses to start after you changed embedding models across a large corpus, re-run with `escurel up --confirm-reembed` once you're ready to re-embed.
- **Corrupt or missing `escurel.duckdb`:** DuckDB is a derived cache. Local mode detects corruption on boot (read-only integrity check), quarantines the damaged file, and rebuilds cleanly from canonical `markdown/` + `blobs/`.
- **Token permissions:** Local bearer tokens and OAuth token files must be `0600` (inside `0700` dirs on Unix). `escurel doctor` flags loose permissions.

## Remote / enterprise server mode (`ESCUREL_MODE=server`)

- **Check identity & reachability:**
  ```sh
  ESCUREL_SERVER=https://<gateway> ESCUREL_TOKEN=<token> escurel whoami
  ESCUREL_SERVER=https://<gateway> escurel admin health
  ```
- **Readiness notices on `GET /readyz`:**
  - `quarantined` (`x-escurel-quarantined: 1`): legacy `type:` pages need one-shot `escurel admin migrate-kind`.
  - `unauthenticated_exposed`: no OIDC issuer configured on a non-loopback bind.
  - `pages_skipped`: malformed Markdown pages skipped during rebuild — fix and run `escurel admin rebuild`.
- **External agent tokens (never give an agent an admin token):**
  - Long-lived agent profile token: `escurel agent token issue <agent> --ttl 30d` / `escurel agent token revoke <agent>`.
  - Short-lived per-person delegated token: `escurel run mint-token --skill <skill>`.
- **Vector index backend:** DuckDB `2.0.1` + DuckIR (`ESCUREL_INDEX_VECTOR=duckir` default; set `none` for pure FTS). Legacy `ESCUREL_INDEX_HNSW` is deprecated and logs a boot warning.
