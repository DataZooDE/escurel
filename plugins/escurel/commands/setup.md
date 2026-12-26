---
description: Run the 3-step Escurel setup check (sync folders, AI clients, doctor & sample ingest)
argument-hint: "[workspace-name] [--provider zero|gemini|openai|openrouter] [--sync-dir <path>]"
---

Run the Escurel 3-step setup check for the user. Arguments: $ARGUMENTS

Use the `escurel-setup` skill for exact flags, OS paths, and package commands.

1. **Check installation & workspace state:**
   - The plugin self-bootstraps via `"${CLAUDE_PLUGIN_ROOT}/bin/escurel-launcher"` (verifying `SHA256SUMS` and initializing `~/Escurel/personal/` with `--auto-init`).
   - In zero-pre-install plugin mode, `escurel` may not be on `PATH`. Invoke `"${CLAUDE_PLUGIN_ROOT}/bin/escurel-launcher"` (or fall back to `escurel` if on `PATH`) for all CLI commands below (`--version`, `status --format table`, `doctor --format table`, `init`, `workspace`, `up`, `ingest`, `search`).
   - Run `"${CLAUDE_PLUGIN_ROOT}/bin/escurel-launcher" --version` and `"${CLAUDE_PLUGIN_ROOT}/bin/escurel-launcher" status --format table` (falling back to `escurel` if on `PATH`). If `escurel` is not yet on `PATH` and the user wants the standalone CLI or Escurel Desktop, point them to `brew install --cask datazoode/tap/escurel` (macOS), `winget install DataZoo.Escurel` (Windows), `brew install datazoode/tap/escurel` (Linux), `uvx escurel init --pack personal-kb`, or GitHub Releases.
   - If local config is not yet initialized, run `escurel init --workspace <name> --pack <pack> --provider <provider>` (defaulting to `personal`, `personal-kb`, and `zero` offline BM25 FTS; pass `--sync-dir <path>` if requested). If adding a second workspace, run `escurel workspace add <name> --pack <pack>` and `escurel workspace use <name>`.
2. **Step 1 — Detect cloud sync & vault folders:**
   - Check for existing **OneDrive**, **Google Drive**, **iCloud**, **Dropbox**, and **Obsidian** folders (ask before moving or linking any folder).
   - Confirm `~/Escurel/personal/` contains only `markdown/` and `blobs/` while `config.toml`, the `0600` bearer token, `server.lock`, and `escurel.duckdb` remain in OS app data.
3. **Step 2 — Detect & offer to wire AI clients:**
   - Check for **Claude Desktop**, **Claude Code**, **Codex**, and **VS Code**.
   - Offer the matching connector (`escurel.mcpb` or `escurel connect claude-desktop`, `escurel connect claude-code`, `codex plugin marketplace add DataZooDE/escurel && codex plugin add escurel`, `escurel connect vscode`). Preview with `--dry-run` before editing client configs.
   - After wiring Claude Desktop, explicitly remind the user to **quit and reopen Claude Desktop** so it reloads `claude_desktop_config.json` and exposes the Escurel tools.
4. **Step 3 — Check health & run a sample ingest:**
   - Start the daemon (`escurel up`) if stopped. Never pass `--confirm-reembed` without asking the user first.
   - Run `escurel doctor --format table` and `escurel status --format table`.
   - Offer to ingest a small sample folder (`escurel ingest <folder> --recursive --fail-on-error`) and verify search immediately with `escurel search "<query>" --k 5 --format table`.
5. Finish with **3 copyable starter prompts** so the user knows what to ask right away:
   - `"Save a decision note about why we chose local-first Markdown for our notes."`
   - `"Search my Escurel knowledge base for decisions made this week."`
   - `"Ingest ./notes/ into my personal workspace and summarize the key themes."`
   Also list the slash commands (`/escurel:remember`, `/escurel:recall`, `/escurel:ingest`, `/escurel:sync-check`, `/escurel:diagnose`).
