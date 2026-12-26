# Workspaces, Multi-Device & Small-Team Sync

Escurel supports multiple isolated workspaces on one machine and lets solo power users (across
macOS, Windows, and Linux) and small teams (2–15 co-workers) sync canonical Markdown + uploaded
documents **without running a central server** and **without polluting synced folders**.

---

## 1. Multiple Named Workspaces

A single local daemon (`escurel-server --local`) serves all configured workspaces on distinct URL
prefixes (`/w/<name>/mcp` and `/w/<name>/readyz`):

```sh
# List configured workspaces
escurel workspace list --format table

# Add a second workspace (e.g., team KB in OneDrive)
escurel workspace add team --pack personal-kb --sync-dir ~/OneDrive/Escurel-Team

# Switch the default active workspace
escurel workspace use team

# Remove a workspace from config.toml (add --purge to also delete local files)
escurel workspace remove scratch
```

Any CLI command can target a specific workspace without switching the default:

```sh
escurel --workspace personal search "tax receipts"
ESCUREL_WORKSPACE=team escurel search "Q4 roadmap"
```

---

## 2. Choosing a Sync Strategy

| Strategy | Setup | Central server? | Best for |
|---|---|---|---|
| **Local synced folder** (`--sync-dir`) | OneDrive, Google Drive Desktop, Dropbox, or Obsidian Sync + `escurel init --sync-dir <path>` | None | Devices that already run a desktop sync client |
| **Ownerless Cloud API (`PeerMirror`)** | `escurel mirror login onedrive` or `escurel mirror login gdrive` | None | Linux / headless machines, or teams without desktop sync clients |
| **Team Server (`ESCUREL_MODE=server`)** | Docker / systemd / DataZoo substrate (`docs/deploy/`) | Yes | Teams > 15 people; adds multi-user OIDC RBAC, real-time CRDT co-editing, and shared team approval queues (Solo local mode already supports local `autonomy: review` drafts) |

---

## 3. Strategy A — Local Synced Folder (OneDrive / Google Drive / Obsidian)

Point a workspace at any folder synced by your OS cloud drive client:

```sh
escurel init --workspace personal --pack personal-kb --sync-dir ~/OneDrive/Escurel
# or add a shared team folder:
escurel workspace add team --pack personal-kb --sync-dir ~/OneDrive/Shared/TeamKB
```

**Why this stays clean and reliable:**
- **Zero hidden clutter:** Inside `--sync-dir`, Escurel writes **only** canonical `markdown/` and
  `blobs/`. All derived indexes (`escurel.duckdb`, WAL files), `server.lock`, bearer tokens, and
  OAuth credentials live strictly in your OS-local app data directory (`~/.local/share/escurel/`,
  `~/Library/Application Support/escurel/`, or `%LOCALAPPDATA%\escurel\`). `config.toml` lives in
  your OS config directory (`~/.config/escurel/` or `%APPDATA%\escurel\`).
- **Live cross-platform folder watcher:** In `local` mode, Escurel watches `--sync-dir` using native
  OS file events (`notify`), debounces bursts, and automatically re-indexes changes synced down from
  your other devices or teammates.
- **No DuckDB corruption:** Because `.duckdb` is never synced across machines, two laptops can never
  corrupt each other's database.

---

## 4. Strategy B — Ownerless Multi-Peer Cloud API Sync (`PeerMirror`)

If you don't want a desktop sync client (for example on Linux or a headless workstation), Escurel
speaks directly to **personal OneDrive** (Microsoft Graph) and **Google Drive My Drive** using
RFC 8628 device-code OAuth:

```sh
# Personal OneDrive
escurel mirror login onedrive \
  --folder "Escurel/PersonalKB" \
  --client-id "<azure-public-client-id>" \
  --device-name "macbook-pro" \
  --sync-secs 30

# Google Drive (My Drive)
escurel mirror login gdrive \
  --folder "Escurel/TeamKB" \
  --client-id "<google-oauth-client-id>" \
  --device-name "linux-desktop" \
  --sync-secs 30
```

Run `escurel mirror login` on each device pointing at the same cloud folder (with a distinct
`--device-name` per device):

- OAuth tokens are stored strictly in OS-local `0700` / `0600` storage — never inside the synced
  folder or `escurel backup` archives.
- Every local write pushes its SHA-256 content hash to the remote folder; deletions propagate via
  `push_delete`; periodic background pulls fetch peer updates every `--sync-secs` seconds (default
  30 s).
- **Enterprise safety boundary:** `ESCUREL_MIRROR_MODE=peer` is allowed only in `ESCUREL_MODE=local`.
  Enterprise `ESCUREL_MODE=server` deployments refuse `peer` mirror mode at boot to preserve
  single-owner `StoreMirror` invariants.

---

## 5. Handling Sync Conflicts

Neither sync mode silently drops a concurrent edit:

- **OS desktop sync clients** create conflict copies (e.g., `note-LAPTOP-A.md` or
  `note (conflicted copy ...).md`).
- **`PeerMirror`** saves concurrent remote revisions alongside the canonical page as
  `<name>.conflict-<device>-<timestamp>.md`.

Escurel surfaces all detected conflicts in five places:
1. `GET /w/<name>/readyz` (`watch.conflicts`, `peer_sync.conflicts`, and `watch_conflicts` /
   `peer_conflicts` notices)
2. `escurel doctor --format table`
3. `escurel ui` (Conflicts view)
4. VS Code (**Sync Conflicts** tree view)
5. [**Escurel Desktop**](desktop-ui.md#overview) (sync-conflict badges)

**To resolve a conflict:**
1. Inspect the conflict file alongside its canonical page (in VS Code, `escurel ui`, or via
   `/escurel:sync-check` in Claude Code).
2. Merge any needed changes into the canonical page (using `update_page` with `base_sha256` or your
   editor).
3. Delete the conflict copy once merged; the watcher clears the conflict notice automatically.
