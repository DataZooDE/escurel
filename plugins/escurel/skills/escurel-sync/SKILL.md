---
name: escurel-sync
description: >
  Managing multiple named workspaces (`/w/<name>/mcp`, `escurel workspace`), syncing
  across macOS/Windows/Linux devices or a small team via clean OneDrive / Google Drive
  local folders (`--sync-dir`) or ownerless multi-peer Cloud API sync (`escurel mirror
  login onedrive|gdrive`), and resolving OS or peer sync conflicts surfaced in
  `/readyz`, `escurel doctor`, `escurel ui`, and VS Code. Use when configuring
  multi-workspace or multi-device/team sync or resolving conflicts.
version: 2026.12.19
user-invocable: false
---

# Escurel Multi-Workspace & Multi-Device / Team Sync

**See also:** `escurel-setup`, `escurel-operate`

## Managing named workspaces

One local daemon serves all workspaces under `/w/<name>/mcp` (in zero-pre-install plugin mode, invoke `"${CLAUDE_PLUGIN_ROOT}/bin/escurel-launcher"` or fall back to `escurel` if on `PATH`):

```sh
escurel workspace list
escurel workspace add work --pack personal-kb --sync-dir ~/OneDrive/Escurel-Work
escurel workspace use work
escurel workspace remove scratch          # add --purge to also delete local files
```

Target a non-default workspace per command with `--workspace <name>` or `ESCUREL_WORKSPACE=<name>`, or switch interactively in `escurel ui` and the VS Code workspace switcher.

## Two ways to sync across devices & small teams (2–15 people)

| Mode | Command | How it works | Best for |
|---|---|---|---|
| **1. Local synced folder** | `escurel init --sync-dir <path>` or `escurel workspace add <name> --sync-dir <path>` | Your OS OneDrive / Google Drive / Dropbox / Obsidian Sync client syncs `markdown/` and `blobs/`. Escurel's `notify` watcher re-indexes edits automatically and writes **zero** hidden `.duckdb`/lock/token clutter inside the synced folder. | Users who already run OneDrive or Google Drive Desktop |
| **2. Ownerless Cloud API (`PeerMirror`)** | `escurel mirror login onedrive` or `escurel mirror login gdrive` | RFC 8628 device-code OAuth directly against personal OneDrive or Google Drive My Drive. Periodic SHA-256 push/pull/delete sync with no central server and no desktop sync client. | Linux / headless devices, or teams without desktop sync clients |

Example peer cloud sync setup:

```sh
escurel mirror login onedrive --folder "Escurel/TeamKB" --client-id "<app-client-id>" --device-name "laptop-mac" --sync-secs 30
# or:
escurel mirror login gdrive --folder "Escurel/TeamKB" --client-id "<oauth-client-id>" --device-name "workstation-linux"
```

## Sync conflict handling

Neither sync mode silently overwrites concurrent edits:
- **Local synced folder:** OneDrive/Google Drive/Dropbox create OS conflict copies (e.g., `note-LAPTOP.md` or `note (conflicted copy ...).md`). Escurel detects them and lists them under `/w/<name>/readyz` (`watch.conflicts`), `escurel doctor` (the `workspace:<name>:sync_conflicts` check), `escurel ui`, and VS Code's **Sync Conflicts** tree.
- **PeerMirror:** Concurrent cloud edits are saved alongside the canonical file as `*.conflict-<device>-<timestamp>.md` and surfaced the same way (`peer_sync.conflicts` on `/readyz`).

**Resolution workflow:**
1. With the daemon running, inspect conflicts via `escurel doctor --format table`, `escurel ui`, or VS Code Sync Conflicts.
2. Diff the conflict copy against the canonical page, merge any needed content into the canonical page via `update_page` (with `base_sha256`), and delete the conflict copy once merged.

## Enterprise guardrail

`ESCUREL_MIRROR_MODE=peer` is strictly a local-mode multi-peer feature. Enterprise `ESCUREL_MODE=server` deployments refuse `ESCUREL_MIRROR_MODE=peer` at boot (server mode uses single-owner `StoreMirror` with OIDC + DuckLake/S3/GCS).
