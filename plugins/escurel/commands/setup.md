---
description: Initialize a local Escurel knowledge base, start the daemon, and verify health and client wiring
argument-hint: "[workspace-name] [--provider zero|gemini|openai|openrouter] [--sync-dir <path>]"
---

Set up a local Escurel workspace for the user. Arguments: $ARGUMENTS

Use the `escurel-setup` skill for exact flags and defaults.

1. Check that `escurel` is installed (`escurel --version`). If missing, show the exact install command for their OS (`brew install datazoode/tap/escurel`, `scoop install escurel`, or GitHub Release archive) and stop until installed.
2. Check if local config already exists via `escurel status`.
   - If not initialized, infer or ask only for what is missing: workspace name (default `personal`), starter pack (`personal-kb` default or `project-memory`), embedding provider (`zero` default for free instant BM25 FTS, or `gemini` / `openai` / `openrouter`), and optional `--sync-dir` (OneDrive / Google Drive / Obsidian folder).
   - Run `escurel init --workspace <name> --pack <pack> --provider <provider>` (plus `--sync-dir <path>` if requested).
   - If already initialized and the user asked for a new workspace, run `escurel workspace add <name> --pack <pack>` (plus `--sync-dir <path>` if requested) and `escurel workspace use <name>`.
3. Start the daemon (`escurel up`) if not running. Never pass `--confirm-reembed` without asking the user first.
4. Verify health with `escurel doctor --format table` and `escurel status --format table`.
5. Remind the user of optional companion wiring (`escurel connect claude-desktop`, `escurel connect vscode`, or `escurel connect claude-code` if they want per-workspace entries) and next slash commands (`/escurel:remember`, `/escurel:recall`, `/escurel:ingest`, `/escurel:sync-check`).
