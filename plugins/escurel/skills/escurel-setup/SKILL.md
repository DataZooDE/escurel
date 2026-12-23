---
name: escurel-setup
description: >
  Self-bootstrapping Escurel setup across Claude Code, Codex, Claude Desktop, and VS Code.
  Runs the 3-step setup check (detecting OneDrive, Google Drive, iCloud, Dropbox, and Obsidian
  folders; detecting installed AI clients; running `escurel doctor` and a sample ingest),
  plus CLI install, workspace initialization (`~/Escurel/personal/`), daemon lifecycle
  (`escurel up`, `escurel down`, `escurel status`, `escurel doctor`), embedding presets,
  client wiring (`escurel connect`), and canonical backups (`escurel backup`, `escurel restore`).
version: 2026.12.19
user-invocable: true
---

# Escurel Setup & 3-Step Check

**See also:** `escurel-knowledge`, `escurel-ingest`, `escurel-sync`, `escurel-operate`

## Self-bootstrapping inside AI clients (zero pre-install)

- **Claude Code:**
  ```text
  /plugin marketplace add DataZooDE/escurel
  /plugin install escurel@escurel
  ```
- **Codex (CLI & Desktop app):**
  ```sh
  codex plugin marketplace add DataZooDE/escurel
  codex plugin add escurel
  ```
- **Claude Desktop:** Download `escurel.mcpb` from [GitHub Releases](https://github.com/DataZooDE/escurel/releases), double-click it (or drag into **Settings → Extensions**), and confirm `~/Escurel` in the native folder picker.

On first use, `escurel-launcher` downloads the matching release archive (`macos-arm64.tar.gz`, `linux-amd64.tar.gz`, or `windows-amd64.zip`), verifies its digest against `SHA256SUMS`, caches `escurel`, `escurel-server`, `libduckdb.{so,dylib}` (Linux/macOS; Windows links DuckDB statically with no `duckdb.dll`), and `packs/` in OS app data, initializes `~/Escurel/personal/`, and starts the local daemon.

## Escurel Desktop & CLI packages

- **macOS (Apple Silicon):**
  ```sh
  brew install --cask datazoode/tap/escurel
  ```
- **Windows (amd64):**
  ```powershell
  winget install DataZoo.Escurel
  ```
- **Linux (amd64):**
  ```sh
  brew install datazoode/tap/escurel
  ```
- **Ephemeral CLI (no permanent install):**
  ```sh
  uvx escurel init --pack personal-kb
  ```
- **GitHub Releases:** Download the platform archive and verify `SHA256SUMS` (`sha256sum -c SHA256SUMS --ignore-missing` on Linux, `shasum -a 256 -c SHA256SUMS` on macOS). Keep `escurel`, `escurel-server`, `packs/`, and (on Linux/macOS) `libduckdb.{so,dylib}` together in one directory; Windows binaries are self-contained with DuckDB linked statically (no `duckdb.dll`).

## 3-Step Setup Check

Run this sequence whenever the user asks to set up Escurel or invokes `/escurel:setup`:

### Step 1 — Detect cloud sync & vault folders

Check for existing local folders before choosing a sync directory:

- **OneDrive** (`~/OneDrive`, `~/Library/CloudStorage/OneDrive-*`, `%USERPROFILE%\OneDrive`)
- **Google Drive** (`~/Google Drive`, `~/Library/CloudStorage/GoogleDrive-*`)
- **iCloud** (`~/Library/Mobile Documents/com~apple~CloudDocs`)
- **Dropbox** (`~/Dropbox`, `~/Library/CloudStorage/Dropbox`)
- **Obsidian** (directories containing `.obsidian/`)

Keep the default workspace at `~/Escurel/personal/` (containing only `markdown/` and `blobs/`). If the user wants multi-device sync, pass `--sync-dir <path>` on `escurel init` or add a dedicated workspace with `escurel workspace add work --pack personal-kb --sync-dir <path>`.

### Step 2 — Detect & wire AI clients

Detect installed clients and offer to connect them to the same workspace:

| Client | How to wire | What it configures |
|---|---|---|
| **Claude Desktop** | `escurel.mcpb` or `escurel connect claude-desktop` | Native folder picker extension, or backs up and merges `escurel-<workspace>` into `claude_desktop_config.json` |
| **Claude Code** | Official plugin or `escurel connect claude-code` | Self-bootstrapping plugin, or per-workspace entries in `~/.claude.json` (`--scope project` for `./.mcp.json`) |
| **Codex** | `codex plugin marketplace add DataZooDE/escurel && codex plugin add escurel` | Shared skills, slash commands, and verified `escurel-launcher` MCP server |
| **VS Code** | `escurel connect vscode` | Installs the embedded `.vsix` offline and sets `escurel.gatewayUrl` + loopback-only `escurel.auth.localTokenFile` |

All `connect` subcommands support `--dry-run` and default to the `< 8 KB` 10-tool `personal` MCP profile (`--profile knowledge`, `agent`, or `full` to widen).

After wiring Claude Desktop (via `escurel.mcpb` or `escurel connect claude-desktop`), always remind the user to **quit and reopen Claude Desktop** so it reloads `claude_desktop_config.json` and exposes the Escurel tools.

### Step 3 — Verify daemon health & run a sample ingest

In zero-pre-install plugin mode, `escurel` may not be on `PATH`. Always invoke `"${CLAUDE_PLUGIN_ROOT}/bin/escurel-launcher"` (or fall back to `escurel` if on `PATH`):

```sh
ESCUREL="${CLAUDE_PLUGIN_ROOT}/bin/escurel-launcher"
if [ ! -x "$ESCUREL" ]; then ESCUREL="$(command -v escurel)"; fi

"$ESCUREL" status --format table          # check status first: init and up both error when already done
"$ESCUREL" init --pack personal-kb        # only if no config.toml exists yet
"$ESCUREL" up                             # only if status shows the daemon is not running
"$ESCUREL" doctor --format table
```

Offer to ingest a small sample folder (PDF, DOCX, PPTX, XLSX, or Markdown) and verify recall immediately:

```sh
"$ESCUREL" ingest <sample-folder> --recursive --fail-on-error
"$ESCUREL" search "<query from sample>" --k 5 --format table
```

(When running outside a plugin session with standalone CLI installed, the same commands are available as `escurel doctor`, `escurel status`, `escurel ingest`, etc.)

Confirm that `~/Escurel/personal/` contains only `markdown/` and `blobs/`, while `config.toml`, the `0600` bearer token, `server.lock`, and `escurel.duckdb` remain in OS app data.

### Starter prompts to try right away

Share these 3 copyable starter prompts once setup succeeds:

1. `"Save a decision note about why we chose local-first Markdown for our notes."`
2. `"Search my Escurel knowledge base for decisions made this week."`
3. `"Ingest ./notes/ into my personal workspace and summarize the key themes."`

## Embedding presets & API keys

| `--provider` | Env vars checked | Retrieval mode |
|---|---|---|
| `zero` (default) | none | `fts_only` (BM25 full-text, $0, zero egress) |
| `gemini` | `ESCUREL_GEMINI_API_KEY` or `GEMINI_API_KEY` | `hybrid` (DuckIR vector + BM25 RRF) |
| `openai` | `ESCUREL_OPENAI_API_KEY` or `OPENAI_API_KEY` | `hybrid` |
| `openrouter` | `ESCUREL_OPENROUTER_API_KEY` or `OPENROUTER_API_KEY` | `hybrid` |

If a hosted provider is selected without its API key, local mode falls back cleanly to `fts_only`; `escurel status` shows `retrieval_mode: fts_only` and `escurel doctor` reports the workspace as `degraded` with a `fix_hint`.

## Backups & restore

```sh
escurel backup --keep 7                  # archives markdown/, blobs/, config.toml (never secrets or .duckdb)
escurel restore <archive.tar.gz>         # use --force to overwrite existing files; DuckDB rebuilds on next boot
```

## Critical gotchas

- **Canonical files vs. derived cache:** Only `markdown/` and `blobs/` belong in `~/Escurel/personal/` or a cloud-synced folder. `escurel.duckdb` is a local derived index that rebuilds automatically on boot — never sync `.duckdb`, `server.lock`, or bearer tokens.
- **Loopback security:** Local mode refuses non-loopback `--listen` unless `--allow-non-loopback` is passed explicitly, and `escurel connect vscode` against a remote server omits `escurel.auth.localTokenFile` (removing any stale value) so the local token is never sent there.
- **Switching embedding models:** Changing models above `reembed_confirm_threshold` pauses startup until you pass `escurel up --confirm-reembed` to avoid accidental API spend.
