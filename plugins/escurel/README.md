# Escurel Plugin for Claude Code & Codex

Official self-bootstrapping plugin for [Claude Code](https://claude.com/claude-code) and **Codex**
(CLI & Desktop app) from the [`DataZooDE/escurel`](https://github.com/DataZooDE/escurel) repository.
Full online guide: [escurel.io/guides/claude-code-plugin/](https://escurel.io/guides/claude-code-plugin/).

Teaches your AI assistant how to set up, query, update, ingest documents into, sync, and operate an
Escurel knowledge base — keeping context small with the lean `personal` MCP profile (10 tools,
`< 8 KB` schema payload) while supporting remote multi-tenant servers when `ESCUREL_SERVER` and
`ESCUREL_TOKEN` are set.

## Install

### Claude Code

```text
/plugin marketplace add DataZooDE/escurel
/plugin install escurel@escurel
```

### Codex (CLI & Desktop app)

```sh
codex plugin marketplace add DataZooDE/escurel
codex plugin add escurel
```

Both clients share the same plugin payload under `plugins/escurel/` (referenced by
`.claude-plugin/marketplace.json`, `.codex-plugin/plugin.json`, and
`.agents/plugins/marketplace.json`).

## What is bundled

| Part | What it is |
|---|---|
| `bin/escurel-launcher` (`.cmd` on Windows) | Cross-platform self-bootstrapping launcher with `SHA256SUMS` verification and OS app-data caching |
| `hooks/hooks.json` | `SessionStart` pre-warm hook invoking `"${CLAUDE_PLUGIN_ROOT}/bin/escurel-launcher" --prewarm` |
| `skills/` | 6 plugin skills loaded automatically when your task matches: `escurel-setup`, `escurel-knowledge`, `escurel-ingest`, `escurel-modeling`, `escurel-sync`, `escurel-operate` |
| `commands/` | `/escurel:setup`, `/escurel:remember`, `/escurel:recall`, `/escurel:ingest`, `/escurel:sync-check`, `/escurel:diagnose` |
| `.mcp.json` | Dual-mode stdio MCP entry running `${CLAUDE_PLUGIN_ROOT}/bin/escurel-launcher` with `["mcp", "--autostart", "--auto-init"]` (`ESCUREL_MCP_TOOL_PROFILE` is read natively by `escurel mcp`, defaulting to `personal`) |

## Self-bootstrapping (`escurel-launcher` & `SHA256SUMS`)

Neither plugin requires Homebrew, WinGet, or Docker ahead of time:

1. **Pre-warm on session start:** `hooks/hooks.json` runs
   `"${CLAUDE_PLUGIN_ROOT}/bin/escurel-launcher" --prewarm` on `SessionStart`, keeping `stdout`
   completely empty while ensuring the binary is cached in OS app data.
2. **Resolution order:**
   1. `ESCUREL_BIN` override (explicit user/test binary).
   2. Cached verified binary at `<data_dir>/escurel/bin/current/escurel` (or
      `<data_dir>/escurel/bin/<ESCUREL_VERSION>/escurel` when pinned).
   3. Existing `escurel` on `PATH` (unless `ESCUREL_VERSION` is pinned or
      `ESCUREL_FORCE_DOWNLOAD=1`).
   4. Download from `ESCUREL_RELEASE_BASE_URL` (default
      `https://github.com/DataZooDE/escurel/releases`). When `ESCUREL_VERSION` is unset or empty,
      the launcher fetches `${BASE_URL}/latest/download/SHA256SUMS`, discovers the actual release
      version from the matching platform archive line (`macos-arm64`, `macos-amd64`, `linux-amd64`,
      `linux-arm64`, or `windows-amd64`), verifies SHA-256 strictly before extraction, caches under
      `<data_dir>/escurel/bin/<version>/`, and updates `current`.

   `ESCUREL_BIN`, `ESCUREL_FORCE_DOWNLOAD`, and `ESCUREL_RELEASE_BASE_URL` are **launcher-only**
   environment variables, not `escurel-server` keys in
   [`docs/deploy/env.md`](../../docs/deploy/env.md).
3. **Workspace auto-init & daemon autostart:** `.mcp.json` invokes `escurel-launcher` with
   `mcp --autostart --auto-init` (reading `ESCUREL_MCP_TOOL_PROFILE` natively from the environment,
   defaulting to `personal`). `--auto-init` initializes `~/Escurel/personal/` (`markdown/` +
   `blobs/` only) and starts the local daemon on demand; it opens Escurel Desktop too if already
   installed (`ESCUREL_NO_TRAY=1` prevents that). `config.toml` stays in your OS config directory
   (`~/.config/escurel/`, or `%APPDATA%\escurel\` on Windows); your `0600` bearer token,
   `server.lock`, and `escurel.duckdb` stay strictly in OS app data.

All diagnostic logs go strictly to `stderr`; `stdout` is reserved exclusively for JSON-RPC 2.0.

## Agent-native setup (`/escurel:setup` 3-step flow)

After installing, tell Claude Code or Codex **"Set up Escurel for me"** or run `/escurel:setup`:

1. Detects existing cloud sync folders (OneDrive, Google Drive, iCloud, Dropbox, Obsidian) if you
   want multi-device sync.
2. Detects other installed AI clients (Claude Desktop, Claude Code, Codex, VS Code) and wires them
   to the same `~/Escurel/personal/` workspace.
3. Checks daemon health with `escurel doctor` and ingests a sample folder so you can verify search
   immediately.

## Local vs. remote servers

- **Solo local mode (default, zero env vars):** Reads your OS `config.toml`, loads the `0600`
  local bearer token, starts `escurel-server --local` on demand, and targets your active workspace
  (`/w/<workspace>/mcp`). Override the workspace with `ESCUREL_WORKSPACE` or the tool profile with
  `ESCUREL_MCP_TOOL_PROFILE` (`personal`, `knowledge`, `agent`, `full`).
- **Remote / team server:** Export `ESCUREL_SERVER=https://<gateway>` and `ESCUREL_TOKEN=<token>`
  (and optionally `ESCUREL_MCP_TOOL_PROFILE=knowledge` or `agent`, plus `ESCUREL_WORKSPACE=<name>`
  if multi-workspace). `escurel mcp` skips `--autostart` and forwards authenticated JSON-RPC
  requests to the remote gateway.
- **Direct remote HTTP MCP (no local binary):**
  ```sh
  claude mcp add --transport http escurel https://<gateway>/mcp \
    --header "Authorization: Bearer $ESCUREL_TOKEN"
  ```

## Troubleshooting upgrades & cached binaries

If you installed or upgraded `escurel` via Homebrew after the plugin already cached a binary in OS
app data, the launcher prefers its cached `<data_dir>/escurel/bin/current/escurel` first:

- Set `ESCUREL_BIN=/opt/homebrew/bin/escurel` (or the path returned by `command -v escurel`) to
  force the plugin to execute your Homebrew binary.
- Or run `ESCUREL_FORCE_DOWNLOAD=1 "${CLAUDE_PLUGIN_ROOT}/bin/escurel-launcher" --prewarm` to refresh
  the plugin's cached release binary atomically.

Both variables are read by the launcher only; setting them for `escurel-server` has no effect.

## Development & verification

- Full guide: [docs/guides/claude-and-mcp.md](../../docs/guides/claude-and-mcp.md)
- Load local edits in Claude Code: `claude --plugin-dir ./plugins/escurel`
- Validate plugin directory & manifests: `claude plugin validate ./plugins/escurel`
- Run offline plugin & launcher e2e tests: `bash scripts/test-plugin.sh`

## Privacy

The plugin collects no telemetry. When no `escurel` binary is cached or on `PATH`, the
launcher downloads one from GitHub Releases (or `ESCUREL_RELEASE_BASE_URL`) and verifies it against
`SHA256SUMS`. Apart from that download, the plugin talks only to your loopback local daemon (default
`http://127.0.0.1:8080`) or the remote `ESCUREL_SERVER` you explicitly configure, using your own
local bearer token or `ESCUREL_TOKEN`.
