# Getting Started with Escurel

Get a local, persistent, token-efficient Markdown knowledge base running on macOS, Windows, or Linux
in under three minutes — with zero Docker and zero server boilerplate.

---

## 1. Install

### macOS (Apple Silicon) & Linux (amd64) — Homebrew

```sh
brew install datazoode/tap/escurel
```

Optional background service (runs `escurel-server --local`):

```sh
brew services start escurel
```

### Windows (amd64) — Scoop

```powershell
scoop bucket add datazoode https://github.com/DataZooDE/scoop-bucket
scoop install escurel
```

### GitHub Release Archives (macOS arm64, Linux amd64, Windows amd64)

Download the matching archive from [GitHub Releases](https://github.com/DataZooDE/escurel/releases)
and unpack it. Each archive is self-contained and ships `escurel`, `escurel-server`, `libduckdb`
(`.dylib` / `.so` / `.dll`), and the bundled starter packs under `packs/`. Keep the unpacked
directory intact and put it on your `PATH`.

> **Platform note:** Prebuilt desktop archives cover `macos-arm64`, `linux-amd64`, and
> `windows-amd64`. On Intel macOS or Linux `arm64`, build from source (`cargo build --release -p escurel-cli -p escurel-server`).

---

## 2. Initialize Your First Workspace

```sh
escurel init --pack personal-kb
```

This creates:

- **OS-local configuration (`config.toml`)** and a **`0600` local bearer token** (`token`):
  - **Linux:** `~/.config/escurel/config.toml` and `~/.local/share/escurel/`
  - **macOS:** `~/Library/Application Support/escurel/`
  - **Windows:** `%APPDATA%\escurel\config.toml` and `%LOCALAPPDATA%\escurel\`
- **A `personal` workspace** seeded with the [`personal-kb`](../../examples/personal-kb/README.md)
  5-skill starter pack (`note`, `project`, `decision`, `person`, and `document`).
- Want data-science provenance tracking instead? Pass `--pack project-memory`.
- Want semantic embeddings right away? Pass `--provider gemini` (or `openai` / `openrouter`) and
  export the matching API key; otherwise `--provider zero` (the default) gives instant, `$0` BM25
  full-text search with zero network egress. See [Embeddings & Search](embeddings-and-search.md).
- Want to keep your notes in OneDrive, Google Drive, or an Obsidian vault? Pass
  `--sync-dir ~/OneDrive/Escurel`. See [Workspaces & Sync](workspaces-and-sync.md).

---

## 3. Start the Local Daemon & Verify Health

```sh
escurel up
escurel status --format table
escurel doctor --format table
```

- `escurel up` launches `escurel-server --local` on loopback (`127.0.0.1:8080`), binds every
  configured workspace at `/w/<name>/mcp`, and writes a PID lock (`server.lock`) in the OS-local
  data directory.
- `escurel doctor` verifies binary resolution, config validity, `0600` token permissions,
  `/readyz` health, active retrieval mode (`fts_only` vs `hybrid`), and any sync conflict files.
- Stop cleanly anytime with `escurel down` (authenticated loopback `POST /shutdown`; pass `--force`
  only if a wedged process ignores graceful stop).

---

## 4. Add Knowledge & Search

### Ingest documents and folders (PDF, DOCX, PPTX, XLSX, Markdown, text)

```sh
# Single file (MIME type inferred automatically from extension)
escurel ingest ./reports/q4-review.pdf

# Whole folder trees recursively
escurel ingest ./notes/ ./specs/ --recursive

# Fail-fast batch mode for scripts
escurel ingest ./docs/ --recursive --fail-on-error
```

Plain `.md` files saved directly inside your workspace's `markdown/` folder (or `--sync-dir`) are
also picked up and re-indexed automatically by the cross-platform folder watcher.

### Search and browse

```sh
escurel search "renewal pricing" --k 5 --format table
escurel resolve '[[project::atlas-kb]]'
escurel page expand markdown/instances/project/atlas-kb.md
```

Or open the interactive **k9s-style terminal browser**:

```sh
escurel ui
```

In `escurel ui`: drill down through skills → instances → pages, inspect links and backlinks, switch
workspaces, check health & sync conflicts, filter with `/`, press `?` for help, and quit with `q` or
`Ctrl-C`.

---

## 5. Backups & Self-Healing Index

Only `markdown/` and `blobs/` are canonical. Your local `escurel.duckdb` is a pure derived index
that self-heals automatically on boot if corrupted or deleted.

```sh
# Snapshot canonical markdown/, blobs/, and config.toml (never secrets or .duckdb)
escurel backup --keep 7

# Restore canonical files from a backup archive (DuckDB rebuilds cleanly on next boot)
escurel restore /path/to/escurel-personal-2026-12-19.tar.gz --force
```

---

## Next Steps

- **Connect Claude Code, Claude Desktop, or VS Code:** [Claude & MCP Guide](claude-and-mcp.md)
- **Sync across devices or a small team (2–15 people):** [Workspaces & Sync Guide](workspaces-and-sync.md)
- **Turn on hybrid semantic search (Gemini / OpenAI / OpenRouter):** [Embeddings & Search Guide](embeddings-and-search.md)
