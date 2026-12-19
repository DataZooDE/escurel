---
name: escurel-setup
description: >
  Installing Escurel (Homebrew, Scoop, GitHub Release archives, source), initializing
  a local multi-workspace knowledge base with `escurel init`, starting and stopping
  the local daemon (`escurel up`, `escurel down`, `escurel status`, `escurel doctor`),
  choosing an embedding preset (`zero`, `gemini`, `openai`, `openrouter`), connecting
  Claude Code / Claude Desktop / VS Code (`escurel connect`), and taking canonical
  backups (`escurel backup`, `escurel restore`). Use when setting up Escurel or fixing
  installation and connection issues.
version: 2026.12.19
user-invocable: false
---

# Escurel Setup Cheat Sheet

**See also:** `escurel-knowledge`, `escurel-ingest`, `escurel-sync`, `escurel-operate`

## Install

- **macOS (Apple Silicon) / Linux (amd64):**
  ```sh
  brew install datazoode/tap/escurel
  ```
- **Windows (amd64):**
  ```powershell
  scoop install escurel
  ```
- **GitHub Releases:** Download the platform archive (`macos-arm64.tar.gz`, `linux-amd64.tar.gz`, or `windows-amd64.zip`). Keep `escurel`, `escurel-server`, `libduckdb.*`, and `packs/` together in the same directory.

## First workspace (3 minutes, zero Docker)

```sh
# 1. Initialize OS-local config, 0600 bearer token, and starter pack
escurel init --pack personal-kb          # or --pack project-memory
# Optional: enable hosted embeddings (default is `zero` = free instant BM25 FTS)
# escurel init --pack personal-kb --provider gemini --sync-dir ~/OneDrive/Escurel

# 2. Start the local daemon on 127.0.0.1:8080
escurel up

# 3. Verify health, retrieval mode, and token permissions
escurel status --format table
escurel doctor --format table
```

## Connecting clients

| Client | Command | What it writes |
|---|---|---|
| **Claude Code** | `escurel connect claude-code` | Adds `escurel-<workspace>` stdio entry to `~/.claude.json` (or `./.mcp.json` with `--scope project`) + optional `escurel-kb` skill (`--no-skill` to skip) |
| **Claude Desktop** | `escurel connect claude-desktop` | Backs up and merges `escurel-<workspace>` into `claude_desktop_config.json` |
| **VS Code** | `escurel connect vscode` | Installs the embedded `.vsix` offline and configures `escurel.gatewayUrl` + loopback-only `escurel.auth.localTokenFile` |

All `connect` subcommands support `--dry-run`. For Claude Code/Desktop, `--profile` defaults to `personal` (10 tools, `< 8 KB` schema payload); pass `--profile knowledge`, `agent`, or `full` if you need drafts, events, or admin tools.

## Embedding presets & API keys

| `--provider` | Env vars checked | Retrieval mode |
|---|---|---|
| `zero` (default) | none | `fts_only` (BM25 full-text, $0, zero egress) |
| `gemini` | `ESCUREL_GEMINI_API_KEY` or `GEMINI_API_KEY` | `hybrid` (DuckIR vector + BM25 RRF) |
| `openai` | `ESCUREL_OPENAI_API_KEY` or `OPENAI_API_KEY` | `hybrid` |
| `openrouter` | `ESCUREL_OPENROUTER_API_KEY` or `OPENROUTER_API_KEY` | `hybrid` |

If a hosted provider is selected without its API key, local mode falls back cleanly to `fts_only` and surfaces `semantic_search_disabled` on `/readyz` and in `escurel doctor`.

## Backups & restore

```sh
escurel backup --keep 7                  # archives markdown/, blobs/, config.toml (never secrets or .duckdb)
escurel restore <archive.tar.gz>         # use --force to overwrite existing files; DuckDB rebuilds on next boot
```

## Critical gotchas

- **Canonical files vs. derived cache:** Only `markdown/` and `blobs/` are canonical. `escurel.duckdb` is a local derived index that rebuilds automatically on boot — never put `.duckdb`, `server.lock`, or bearer tokens inside a cloud-synced folder.
- **Loopback security:** Local mode refuses non-loopback `--listen` unless `--allow-non-loopback` is passed explicitly, and `escurel connect vscode` refuses to wire `localTokenFile` to non-loopback servers.
- **Switching embedding models:** Changing models above `reembed_confirm_threshold` pauses startup until you pass `escurel up --confirm-reembed` to avoid accidental API spend.
