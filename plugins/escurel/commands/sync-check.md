---
description: Inspect workspaces, cloud sync status, and sync conflict copies, and guide safe conflict resolution
argument-hint: "[workspace-name]"
---

Check workspace sync health and resolve any OS or peer sync conflicts safely. Arguments: $ARGUMENTS

Use the `escurel-sync` and `escurel-operate` skills.

1. Run `"${CLAUDE_PLUGIN_ROOT}/bin/escurel-launcher" workspace list --format table`, `status --format table`, and `doctor --format table` (falling back to `escurel` if on `PATH`; scoping with `--workspace <name>` if provided).
2. Summarize for the active/requested workspace:
   - Daemon & readiness state (`retrieval_mode`, `embedding_provider`, any `/readyz` notices).
   - Configured sync mode (local only, local `--sync-dir` watcher, or ownerless `PeerMirror` via OneDrive/Google Drive).
   - Any detected sync conflict files (`*.conflict-*.md` or OS conflict copies).
3. If conflicts exist:
   - List each conflict file alongside its canonical page.
   - Do **not** delete any conflict copy automatically. Offer to inspect and diff each conflict against the canonical page, merge needed changes via `update_page` (with `base_sha256`), and only remove the conflict copy after the user confirms.
4. If no conflicts exist and backups haven't been run recently, remind the user they can run `escurel backup --keep 7`.
