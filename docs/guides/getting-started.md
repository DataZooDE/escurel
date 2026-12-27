# Getting Started with Escurel

Initialize a local Solo workspace (`~/Escurel/personal/`) seeded with the 5-skill `personal-kb` pack
and offline BM25 full-text search (`--provider zero`, no Docker, no API key required). Matches the
live guide at [escurel.io/start/quickstart/](https://escurel.io/start/quickstart/).

---

## 1. Install and Initialize

### Option A — Inside your AI client (no separate install)

- **Claude Desktop:** Download `escurel.mcpb` from
  [GitHub Releases](https://github.com/DataZooDE/escurel/releases), double-click it (or drag into
  **Settings → Extensions**), and confirm `~/Escurel` in the native folder picker.
- **Claude Code:**
  ```text
  /plugin marketplace add DataZooDE/escurel
  /plugin install escurel@escurel
  ```
- **Codex (CLI & Desktop):**
  ```sh
  codex plugin marketplace add DataZooDE/escurel
  codex plugin add escurel
  ```

On first use, both plugins invoke `escurel-launcher` to fetch the latest release binary, verify
`SHA256SUMS`, initialize `~/Escurel/personal/`, and start the local daemon (opening **Escurel
Desktop** too if already installed). Ask your AI client to set up Escurel or run `/escurel:setup`
(`escurel-setup` plugin skill) to detect sync folders and wire other clients — see
[Claude & MCP](claude-and-mcp.md).

### Option B — Escurel Desktop & CLI

```sh
# macOS (Apple Silicon)
brew install --cask datazoode/tap/escurel

# Windows (amd64)
winget install DataZoo.Escurel

# Linux (amd64)
brew install datazoode/tap/escurel

# Ephemeral CLI (no permanent install)
uvx escurel init --pack personal-kb
```

If you prefer alternate OS installers:
- **macOS:** Signed, notarized `.dmg` or `.tar.gz` from [GitHub Releases](https://github.com/DataZooDE/escurel/releases).
- **Windows:** Signed `.msi` / `.zip` from GitHub Releases, or Scoop bucket fallback:
  ```powershell
  scoop bucket add datazoode https://github.com/DataZooDE/scoop-bucket
  scoop install escurel
  ```
- **Linux:** `.AppImage` / `.deb` (`amd64`) or `.tar.gz` (`amd64` / `arm64`) from GitHub Releases. On headless Linux, WSL, or
  SSH sessions without a display server, Escurel runs `escurel-server --local` and `escurel ui`
  directly.

Prebuilt launchers and release archives target `macos-arm64`, `macos-amd64`, `linux-amd64`,
`linux-arm64`, and `windows-amd64`. To build from source (Rust ≥ 1.91; `libduckdb` downloads
automatically): `cargo build --release -p escurel-cli -p escurel-server`. See
[escurel.io/start/install/](https://escurel.io/start/install/).

If you installed via the CLI rather than finishing inside Escurel Desktop, initialize the default
workspace and start the local daemon:

```sh
escurel init --pack personal-kb
escurel up
```

The `personal-kb` pack is embedded in `escurel-server` and seeds the workspace automatically on first
local boot. It defines five skills: `Note`, `Project`, `Decision`, `Person`, and `Document`.

Pass `--workspace`, `--pack project-memory`, `--provider`, or `--sync-dir` to customize
initialization (see [Workspaces & Sync](workspaces-and-sync.md) and
[Embeddings & Search](embeddings-and-search.md)).

---

## 2. Verify the Daemon and Workspace Layout

```sh
escurel status --format table
escurel doctor --format table
ls ~/Escurel/personal/
```

- `escurel status` reports the loopback daemon (`127.0.0.1:8080`, automatically falling back to a
  free port in `18420..=18499` if occupied) and the `personal` workspace as ready.
- `escurel doctor` verifies the `0600` bearer token, `server.lock` / `server.lock.guard`, active
  retrieval mode (`fts_only` vs `hybrid`), optional Solo runner status, and zero sync conflicts.
- **Visible workspace folder vs. OS app data:**

| Platform | Visible Workspace *(plain `.md` + `blobs/` only)* | Default `config.toml` | OS App Data (`token`, `server.lock`, `workspaces/<name>/escurel.duckdb`, cached binaries) |
|---|---|---|---|
| **macOS** | `~/Escurel/<workspace>/` | `~/.config/escurel/config.toml` | `~/Library/Application Support/escurel/` |
| **Linux** | `~/Escurel/<workspace>/` | `~/.config/escurel/config.toml` | `~/.local/share/escurel/` (or `$XDG_DATA_HOME/escurel/`) |
| **Windows** | `%USERPROFILE%\Escurel\<workspace>\` | `%APPDATA%\escurel\config.toml` | `%LOCALAPPDATA%\escurel\` |

Runtime state, derived DuckDB indexes, bearer tokens, and cached binaries never enter
`~/Escurel/<workspace>/` or any `--sync-dir` cloud folder. See
[escurel.io/deploy/local-mode/](https://escurel.io/deploy/local-mode/).

---

## 3. Add Knowledge and Run `search → resolve → expand`

### Write a typed decision page

```sh
escurel page update markdown/instances/decision/use-offline-bm25.md <<'EOF'
---
kind: instance
skill: decision
id: use-offline-bm25
at: 2026-10-14T09:30:00Z
title: Start with offline BM25 search
status: active
tags: "retrieval, local"
---

Use --provider zero for Solo laptops so full-text search runs offline with no API key.
EOF
```

### Ingest documents and folders (PDF, DOCX, PPTX, XLSX, Markdown, text)

```sh
escurel ingest ./reports/q4-review.pdf
escurel ingest ./notes/ ./specs/ --recursive
escurel ingest ./docs/ --recursive --fail-on-error
```

Plain `.md` files saved directly under `~/Escurel/personal/markdown/` (or `--sync-dir`) are also
picked up and re-indexed automatically by the cross-platform folder watcher.

### Recall and browse

```sh
escurel search "offline BM25" --k 5 --format table
escurel resolve '[[decision::use-offline-bm25]]'
escurel page expand markdown/instances/decision/use-offline-bm25.md
```

Open **Escurel Desktop** for menu-bar status, the built-in **Knowledge Explorer (`Explore`)**
(shared Lit UI kit with VS Code and the 7 `ui://` MCP Apps), clickable **`Running` → Runtime
Details** (live processes, DuckDB sizes, MCP endpoints/apps/tools with `Personal (18)` /
`Knowledge (22)` / `All` pills, and ANSI-stripped redacted logs), workspace switching, 1-click AI
client connectors, and conflict badges. See [Escurel Desktop UI](desktop-ui.md) for screenshots and
walkthroughs of Explore, Draft Review, Runtime Details, and the Workbench. The bundled **`escurel-runner`** stays off by default;
start it on demand when you want local event-driven runs:

```sh
escurel runner detect                    # discovers claude, codex, gemini, agy, plus pi (detect-only) and echo
escurel runner up --harness claude       # binds 127.0.0.1:18520..=18599; unlocks Inbox & Runs in Desktop
escurel runner status
escurel runner down
```

`escurel-runner --version` checks the bundled runner binary without creating a ledger or binding a
port.

Use `escurel connect vscode` for deep Markdown/diff editing and `Escurel: Open inbox` /
`Escurel: Open inspector`, or open the interactive **k9s-style terminal browser**:

```sh
escurel ui
```

In `escurel ui`: filter with `/`, press `?` for help, and quit with `q` or `Ctrl-C`. Stop the local
daemon cleanly anytime from Escurel Desktop or with `escurel down` (add `--force` only if a wedged
process ignores graceful stop).

---

## 4. Backups & Self-Healing Index

Only `markdown/` and `blobs/` are canonical. Your local `escurel.duckdb` is a pure derived index
that self-heals automatically on boot if corrupted or deleted.

```sh
# Snapshot canonical markdown/, blobs/, and config.toml (never secrets or .duckdb)
escurel backup --keep 7

# Restore canonical files from a backup archive (DuckDB rebuilds cleanly on next boot).
# Real archive names carry an extra nanosecond suffix after the timestamp.
escurel restore /path/to/escurel-personal-20261219T120000Z.tar.gz --force
```

---

## 5. Pair Mobile Companion & Optional Cloud Gateway

- **Direct LAN / Tailscale pairing:** Generate a single-use QR code with `escurel mobile pair`
  (add `--url https://<host>` when exposing via Tailscale Serve) and scan it in the Android
  companion app (`escurel mobile status`, `escurel mobile unpair`).
- **Cloud Gateway pairing (zero inbound ports):** Open your `escurel-gateway` Console, create a
  pairing link (`escurel-pair://v2?...`), and run:
  ```sh
  escurel gateway pair "escurel-pair://v2?..." --workspace personal
  escurel gateway link          # maintains outbound WSS relay + automatic HPKE offline-drop drain
  escurel gateway status
  escurel gateway unpair
  ```
  Verify the **6-digit SAS code** matches between your terminal (or **Desktop Settings → Cloud
  Gateway**) and the Console before confirming. For a self-hosted gateway with a custom root CA,
  pass `--ca-bundle /path/to/ca.crt` (TLS verification is never disabled).
- **Team workspaces & two-person approval:** Add a team workspace (`escurel workspace add
  team-ops`) and pair with `--workspace team-ops --approval-mode team-four-eyes`. Verified gateway
  assertions propagate each member's subject (`sub`) and tenant (`tenant_id`) into `escurel-server`
  so skills configured with `autonomy: review` refuse self-approval (`self_review`) and require a
  distinct reviewer to run `promote_draft`.

---

## Next Steps

- **Tour every view of the desktop app:** [Escurel Desktop UI](desktop-ui.md)
- **Connect Claude Desktop, Claude Code, Codex, or VS Code:** [Claude & MCP Guide](claude-and-mcp.md)
- **Sync across devices or a small team (2–15 people):** [Workspaces & Sync Guide](workspaces-and-sync.md)
- **Turn on hybrid semantic search (Gemini / OpenAI / OpenRouter):** [Embeddings & Search Guide](embeddings-and-search.md)
- **Compare Escurel Desktop, VS Code, and `escurel ui`:** [escurel.io/deploy/vscode-and-tui/](https://escurel.io/deploy/vscode-and-tui/)
