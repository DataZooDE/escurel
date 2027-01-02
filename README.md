<h1 align="center">Escurel</h1>
<p align="center"><strong>Persistent, typed, token-efficient Markdown knowledge base &amp; MCP memory for AI agents</strong></p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-BSL%201.1-blue.svg" alt="License: BSL 1.1"></a>
  <a href="https://duckdb.org"><img src="https://img.shields.io/badge/DuckDB-2.0.1-green.svg" alt="DuckDB 2.0.1"></a>
  <a href="https://github.com/DataZooDE/escurel/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/DataZooDE/escurel/ci.yml?branch=main&label=CI" alt="CI"></a>
  <a href="#-claude-code--codex-plugins"><img src="https://img.shields.io/badge/Claude_Code_&_Codex-plugins-8A2BE2.svg" alt="Claude Code and Codex plugins"></a>
  <a href="https://escurel.io/"><img src="https://img.shields.io/badge/Docs-escurel.io-0EA5E9.svg" alt="Docs at escurel.io"></a>
</p>

> *Escurel* — Old French for *squirrel*.

Stop re-pasting the same context into every AI session. **Escurel** keeps your notes, decisions,
projects, and documents (PDF, DOCX, PPTX, XLSX, Markdown) as plain canonical files in
`~/Escurel/<workspace>/` (`markdown/` and `blobs/` only), indexes them in a local **DuckDB 2.0.1**
store (**DuckIR** vector + **BM25** full-text) inside OS app data, and exposes a lean **`< 8 KB`
10-tool MCP profile** so AI assistants retrieve only the exact blocks they need.

It runs the same binary from a **solo laptop** (macOS, Windows, Linux — zero Docker, zero OIDC,
native **Escurel Desktop** tray app) to **small teams (2–25 co-workers)** syncing via OneDrive,
Google Drive, or Hosted Escurel Cloud, all the way up to a **multi-tenant enterprise gateway** with
OIDC RBAC, Loro CRDT live co-editing, and approval queues.

> **Docs:** Full documentation lives at **[https://escurel.io/](https://escurel.io/)**.
>
> **Using Claude Desktop, Claude Code, or Codex?** Install `escurel.mcpb` in Claude Desktop, or
> install the official plugin with `/plugin marketplace add DataZooDE/escurel` (Claude Code) or
> `codex plugin marketplace add DataZooDE/escurel` (Codex). Both self-bootstrap the verified release
> binary, initialize `~/Escurel/personal/`, and start the local daemon on demand (opening Escurel
> Desktop too if it is already installed) — see
> [Claude Code & Codex Plugins](#-claude-code--codex-plugins).

![Escurel Desktop Overview showing daemon status, workspace figures, quick actions, and starter prompts](docs/assets/ui/desktop-overview.png)
*Escurel Desktop, Solo mode: daemon status, workspace figures, and quick actions. See every view in
the [Escurel Desktop UI Tour](docs/guides/desktop-ui.md).*

---

## Table of Contents

- [Quick Start](#-quick-start)
- [Key Capabilities](#-key-capabilities)
- [Claude Code & Codex Plugins](#-claude-code--codex-plugins)
- [Installation](#-installation)
- [CLI, Escurel Desktop, TUI & VS Code](#-cli-escurel-desktop-tui--vs-code)
- [Project Memory (Optional Vertical)](#-project-memory-optional-vertical)
- [Documentation](#-documentation)
- [Development & Local Checks](#-development--local-checks)
- [License & Contact](#-license--contact)

---

## 🚀 Quick Start

No Docker, no database server, and no API key required to start (free offline BM25 full-text search
works out of the box with `--provider zero`; turn on hosted embeddings with
`--provider gemini|openai|openrouter` anytime). Full walkthrough:
[escurel.io/start/quickstart/](https://escurel.io/start/quickstart/).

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

On first use, the plugins fetch the latest release binary, verify `SHA256SUMS`, initialize
`~/Escurel/personal/`, and start the local daemon on demand — opening **Escurel Desktop** too if it
is already installed. Ask your AI client to set up Escurel or run `/escurel:setup` (`escurel-setup`
plugin skill) to detect sync folders and wire other clients.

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

If you installed via the CLI rather than finishing inside Escurel Desktop, initialize the default
workspace, start the local daemon, verify health, and connect your AI clients:

```sh
escurel init --pack personal-kb
escurel up
escurel status --format table
escurel doctor --format table
escurel connect claude-code        # or: claude-desktop | codex | vscode
```

`escurel-server` embeds the `personal-kb` starter pack (`Note`, `Project`, `Decision`, `Person`,
`Document`), so local workspaces seed cleanly outside this repository.

Visible workspace content stays strictly plain Markdown and `blobs/` under
`~/Escurel/<workspace>/` (`markdown/` + `blobs/` only). `config.toml` lives in `~/.config/escurel/`
(`%APPDATA%\escurel\` on Windows). Runtime state (`0600` bearer token, `server.lock`,
`workspaces/<name>/escurel.duckdb`, and cached binaries) stays strictly in OS app data
(`~/Library/Application Support/escurel/`, `~/.local/share/escurel/`, or
`%LOCALAPPDATA%\escurel\`) — never inside `~/Escurel/` or any synced cloud folder.

**Next:** [escurel.io](https://escurel.io/) ·
[Getting Started](docs/guides/getting-started.md) ·
[Escurel Desktop UI](docs/guides/desktop-ui.md) ·
[Claude & MCP](docs/guides/claude-and-mcp.md) ·
[Workspaces & Cloud Sync](docs/guides/workspaces-and-sync.md)

---

## ✨ Key Capabilities

### 🎯 Token-efficient MCP & Tool Profiles
*Guide: [Connecting Claude Code, Claude Desktop, VS Code & MCP](docs/guides/claude-and-mcp.md)*

- **Lean by default:** `personal` exposes **19 core tools** (`list_skills`, `list_instances`,
  `search`, `resolve`, `expand`, `export_page`, `neighbours`, `update_page`, `delete_page`,
  `ingest_upload`, `provenance_ancestry`, `capture_event`, `list_inbox`, `assign_event`,
  `dismiss_event`, `list_drafts`, `diff_draft`, `promote_draft`, `discard_draft`) so tool
  definitions don't eat your prompt budget.
- **Local review gate:** In Solo local mode, `update_page` on instances of `autonomy: review` skills
  holds the write as an open draft for every caller, and `list_skills` returns `open_draft_count`
  whenever drafts are open.
- **Scale up as needed (trimmed in Solo):** `knowledge` (23 tools), `agent` (49 in Solo local mode /
  52 in server mode), and `full` (**76 tools in Solo local mode**, excluding 34 cloud/multi-tenant
  tools like `tenant_*`, `mint_user_token`, `mint_agent_token`, `admin_quota`,
  `admin_webhook_deliveries`, and remote store-mirror controls on both `tools/list` and `tools/call`
  with `-32001` / `local_mode_restricted`; **110 tools** in server mode). Per-request `?profile=` /
  `X-Escurel-Profile` can only narrow, never widen, the server's configured profile.
- **7 offline MCP Apps (`ui://`, SEP-1865):** `escurel-server` embeds self-contained single-file
  HTML views (`explorer`, `page`, `skill`, `review`, `inspector`, `run`, `inbox`) with empty CSP
  arrays (`connectDomains: []`, `resourceDomains: []`) served via `resources/list` and
  `resources/read` (`text/html;profile=mcp-app`) without enlarging `?profile=personal`.
- **Zero-friction stdio bridge:** `escurel mcp --autostart` speaks concurrent JSON-RPC 2.0 over
  `stdin`/`stdout`, starts `escurel-server --local` on demand, and switches seamlessly to remote
  servers when `ESCUREL_SERVER` and `ESCUREL_TOKEN` are set.

### 📄 Canonical Markdown + Document Ingestion on DuckDB 2.0.1
*Guide: [Embeddings, DuckIR & Hybrid Search](docs/guides/embeddings-and-search.md)*

- **Plain files are the source of truth:** Every skill (type definition) and instance (memory) is a
  readable Markdown file with YAML frontmatter and typed `[[skill::slug]]` wikilinks.
- **Ingest Office & PDF files:** `escurel ingest` (single files, multi-file, or `--recursive`
  folders) and `ingest_upload` extract and chunk PDF, DOCX, PPTX, XLSX, Markdown, and text into
  searchable `document`-backend instances while retaining originals under `blobs/`.
- **DuckDB 2.0.1 + DuckIR (`DUCKIR_VSS`) + BM25 FTS:** Transactional vector + full-text hybrid
  search with predicate pushdown, clean FTS-only fallback (`--provider zero`, `$0`, zero egress),
  hosted embedding presets (`gemini`, `openai`, `openrouter`), and a re-embed cost guard
  (`--confirm-reembed`). If a hosted provider rejects the key or is unreachable at local boot,
  search degrades to `fts_only` and `/readyz` reports an `embedding_diagnostic` — never the key or
  the raw provider response.
- **Self-healing index & canonical backups:** `escurel.duckdb` is purely derived and rebuilds
  automatically from `markdown/` + `blobs/` if damaged; `escurel backup` / `escurel restore` archive
  only canonical inputs (never tokens or `.duckdb`).

### 🔄 Multi-Workspace, Multi-Device & Small-Team Sync
*Guide: [Workspaces, Multi-Device & Small-Team Sync](docs/guides/workspaces-and-sync.md)*

- **Named workspaces on one daemon:** Run `personal`, `work`, and `team` side by side on
  `/w/<name>/mcp` (`escurel workspace add|use|list|remove`).
- **Clean local synced folders:** Point `--sync-dir` at OneDrive, Google Drive Desktop, Dropbox, or
  an Obsidian vault. Only `markdown/` and `blobs/` live in the synced folder — zero `.duckdb`, lock,
  or token clutter — while a native cross-platform watcher (`notify`) re-indexes edits live.
- **Ownerless multi-peer Cloud API sync (`PeerMirror`):** No desktop sync client or central server?
  Run `escurel mirror login onedrive` or `escurel mirror login gdrive` (RFC 8628 device-code OAuth)
  on each device to sync directly via personal OneDrive or Google Drive My Drive.
- **Visible conflict safety:** OS and peer conflict copies are never silently overwritten — they
  surface in `/readyz`, `escurel doctor`, `escurel ui`, and VS Code's **Sync Conflicts** view.

### 🏢 Enterprise & Team Server Mode (`ESCUREL_MODE=server`)
*Guides: [Deploying Escurel](docs/deploy/README.md) · [Environment Reference](docs/deploy/env.md)*

- **Multi-tenant gateway:** OIDC authentication and group-based RBAC, role-scoped agent tokens
  (`escurel agent token issue|revoke`), and per-run delegated tokens (`escurel run mint-token`).
- **Governed collaboration:** Loro CRDT live co-editing sessions, `autonomy: review` drafts and
  changesets with human promotion, external `sql_view` / REST / MCP row backends with human-gated
  write-back, and signed skill pack publish/subscribe.
- **Event-driven automation:** Event bus + HMAC webhooks (`capture_event` / `list_inbox`),
  `escurel-runner` agent orchestration, Microsoft Teams `escurel-chat-bridge`, DuckLake/Postgres,
  and S3/GCS/SharePoint/Google Drive storage backends.

---

## 🤖 Claude Code & Codex Plugins

This repository is an official plugin marketplace for both [Claude Code](https://claude.com/claude-code)
and Codex (CLI & Desktop app). Full guide:
[escurel.io/guides/claude-code-plugin/](https://escurel.io/guides/claude-code-plugin/).

```text
# Claude Code
/plugin marketplace add DataZooDE/escurel
/plugin install escurel@escurel
```

```sh
# Codex (CLI & Desktop)
codex plugin marketplace add DataZooDE/escurel
codex plugin add escurel
```

| Skill | Covers |
|---|---|
| `escurel-setup` | 3-step setup check, cloud sync & AI client detection, `escurel init`, `up`/`down`/`status`/`doctor`, embedding presets, `connect`, `backup`/`restore` |
| `escurel-knowledge` | Token-efficient recall (`search` → `resolve` → `expand`), quoted YAML wikilinks, `base_sha256` CAS edits, provenance |
| `escurel-ingest` | `escurel ingest` (PDF/DOCX/PPTX/XLSX/MD/folders), `ingest_upload`, MIME inference |
| `escurel-modeling` | Custom skills, typed `fields:`, `acl:`, `autonomy: review` drafts, `personal-kb` vs `project-memory` |
| `escurel-sync` | Named workspaces (`/w/<name>/mcp`), clean synced folders, ownerless OneDrive/Google Drive peer sync, conflict resolution |
| `escurel-operate` | `doctor`, `/readyz` notices & `retrieval_mode`, self-healing DuckDB, `--confirm-reembed`, server mode |

| Command | Does |
|---|---|
| `/escurel:setup` | Runs the 3-step setup check (detect sync folders, wire AI clients, `escurel doctor` + sample ingest) |
| `/escurel:remember` | Checks for duplicates via `search` and saves a typed note/decision/project/person with wikilinks |
| `/escurel:recall` | Runs targeted `search` + selective `expand`/`neighbours` and answers with `[[wikilink]]` citations |
| `/escurel:ingest` | Ingests files or folders into `document` and verifies searchability |
| `/escurel:sync-check` | Inspects workspaces, `/readyz`, sync status, and guides safe conflict resolution |
| `/escurel:diagnose` | Triages local or remote daemon, auth, retrieval mode, or index issues with concrete fixes |

The plugin bundles `.mcp.json` running `${CLAUDE_PLUGIN_ROOT}/bin/escurel-launcher` with
`--autostart --auto-init` and a `SessionStart` pre-warm hook (`--prewarm`). On first use it fetches
the latest matching release archive (default `latest`; pin with `ESCUREL_VERSION`), verifies
`SHA256SUMS`, caches the binary in OS app data, initializes `~/Escurel/personal/`, and works for both
local workspaces and remote servers (`ESCUREL_SERVER` + `ESCUREL_TOKEN`). See
[docs/guides/claude-and-mcp.md](docs/guides/claude-and-mcp.md) and
[plugins/escurel/README.md](plugins/escurel/README.md). To test local plugin changes:
`claude --plugin-dir ./plugins/escurel`.

---

## 📥 Installation

Full package matrix and compatibility notes: [escurel.io/start/install/](https://escurel.io/start/install/).

| Platform / target | Primary channel | Alternate / notes |
|---|---|---|
| **Claude Desktop** | `escurel.mcpb` ([GitHub Releases](https://github.com/DataZooDE/escurel/releases)) | Native folder picker for `~/Escurel`; `SHA256SUMS`-verified bootstrapper |
| **Claude Code & Codex** | Official marketplace plugins | Self-bootstrapping via `escurel-launcher` + `SHA256SUMS` |
| **macOS** (`arm64` / `amd64`) | `brew install --cask datazoode/tap/escurel` | Signed, notarized `.dmg` / `.tar.gz` on GitHub Releases |
| **Windows** (`amd64`) | `winget install DataZoo.Escurel` | Signed `.msi` / `.zip` on GitHub Releases; Scoop bucket fallback |
| **Linux** (`amd64` / `arm64`) | `brew install datazoode/tap/escurel` | `.AppImage` / `.deb` (`amd64`) or `.tar.gz` (`amd64` / `arm64`); headless daemon + `escurel ui` fallback |
| **Ephemeral CLI** | `uvx escurel --version` | No permanent package install |
| **Docker** | `cd deploy/compose && docker compose up -d --build` | Team / Organisation server mode ([docs/deploy/README.md](docs/deploy/README.md)) |
| **Source** | `cargo build --release -p escurel-cli -p escurel-server` | Rust ≥ 1.91; `libduckdb` downloads automatically |

Every desktop release archive bundles `escurel`, `escurel-server`, `escurel-runner`, `libduckdb`,
the `personal-kb` and `project-memory` starter packs (inside `Escurel.app/Contents/Helpers/` on
macOS for strict `codesign` compliance), and embeds the matching VS Code `.vsix` inside `escurel`
so `escurel connect vscode` works offline. `escurel-runner --version` checks the bundled runner
without creating a ledger or binding a port.

---

## 💻 CLI, Escurel Desktop, TUI & VS Code

The `escurel` binary (`crates/escurel-cli`) emits stable JSON by default for scripts and agents;
pass `--format table` for human output. Errors are emitted as JSON on stderr with a non-zero exit.

```sh
# Local lifecycle, workspaces, sync, and backups
escurel init --pack personal-kb [--provider gemini] [--sync-dir ~/OneDrive/Escurel]
escurel workspace list | add <name> | use <name> | remove <name>
escurel up | down | status | doctor
escurel runner detect | up [--harness claude] | status | down
escurel embedding status | set --provider <p> --api-key-file <path>
escurel backup --keep 7 | restore <archive.tar.gz>
escurel mirror login onedrive|gdrive --folder "Escurel/KB" --client-id <id>
escurel connect claude-code | claude-desktop | codex | vscode
escurel uninstall [--dry-run] [--yes] [--remove-workspaces]

# Knowledge, search, ingestion, and provenance
escurel skill list
escurel instance list --skill project
escurel page expand markdown/instances/project/atlas.md
escurel search "renewal" --k 5 --format table
escurel resolve '[[project::atlas]]'
escurel link neighbours <page_id> --direction in
escurel provenance ancestry <page_id> --direction up
escurel ingest ./notes/ ./report.pdf --recursive

# Team & server surfaces (OIDC / agent tokens)
escurel event capture --title "Renewal call" --body "…"
escurel event inbox
escurel draft list
escurel query instance '[[query::<query_id>]]' --params '{"skill":"customer"}'
escurel agent token issue scribe --ttl 30d
escurel admin tenant list
```

- **Escurel Desktop:** Native menu-bar / system-tray app (`apps/escurel-desktop/`) with a
  `1220×780` default window and a built-in **Knowledge Explorer (`Explore`)** sharing Lit 3.2
  components (`packages/escurel-ui/`) with VS Code and the 7 `ui://` MCP Apps: collapsed
  `System skills`, structured **Draft Diff** review, and a slide-over `Backlinks & Context` drawer
  in compact `900×680` windows. It also offers a clickable **`Running` → Runtime Details** inspector
  (live `escurel-server` / `escurel-runner` processes, DuckDB/ledger sizes, MCP endpoints/apps/tools
  with **`Personal (10)` | `Knowledge (21)` | `All`** filter pills, and ANSI-stripped redacted
  `server.log` / `runner.log` tails), self-healing local ports (`127.0.0.1:8080` → `18420..=18499`;
  runner `18520..=18599`), safe `0600` OS app-data API key detection (proposing `GEMINI_API_KEY`,
  `GOOGLE_API_KEY`, `OPENAI_API_KEY`, `OPENROUTER_API_KEY`, or overrides), workspace switching, 1-click AI client connectors,
  sync-conflict badges, backups, and login autostart. The bundled **`escurel-runner`** stays off
  by default; starting it (`escurel runner up` or the Desktop toggle) unlocks **Inbox & Events**,
  **Runs & Harnesses**, **Run with Harness…**, and live run controls (**Pause/Resume**, **Cancel**,
  **Retry**, **Steer**). **Inspector** in Solo mode is toggled under **Settings → Developer
  Inspector**; **Chat** unlocks on remote Team/Organisation gateways. On headless Linux / WSL / SSH,
  Escurel runs `escurel-server --local` directly with the CLI and `escurel ui`. Full visual tour:
  [Escurel Desktop UI](docs/guides/desktop-ui.md).

  ![Animated walkthrough of Overview, Explore, structured draft review, and approval](docs/assets/ui/walkthrough-explore-review.gif)

- **Terminal UI (`escurel ui`):** Interactive k9s-style browser (`crates/escurel-tui`) with skill →
  instance → page drilldown, search, workspace switcher, health/retrieval status, and sync
  conflicts (`/` filter, `?` help, `q` / `Ctrl-C` quit).
- **VS Code extension (`editors/vscode`):** Run `escurel connect vscode` for one-command offline
  installation. Browse & edit typed Markdown pages, switch `/w/<name>/mcp` workspaces, review
  drafts/runs, and resolve sync conflicts. See [editors/vscode/README.md](editors/vscode/README.md)
  and [escurel.io/deploy/vscode-and-tui/](https://escurel.io/deploy/vscode-and-tui/).

---

## 🧠 Project Memory (Optional Vertical)

On top of the generic KB, Escurel includes a subscribable **`project-memory`** starter pack
([`examples/project-memory/`](examples/project-memory/README.md),
[ADR-0010](docs/adr/0010-project-memory-provenance-graph.md)) for data scientists and analysts. It
connects a *knowledge graph* (Dataset → Analysis → Result → Hypothesis → Decision) with an
*expectation graph* (Stakeholder → Goal → Priority → Constraint → Success Criterion) and exposes
four bounded read-only provenance queries over stock DuckDB via two MCP tools —
`provenance_ancestry` (upstream/downstream traversal and `to_page` path checks) and
`provenance_report` (`drift` and `abandoned`) — plus four `escurel provenance` CLI subcommands.

![Escurel project-memory provenance graph](docs/project-memory-infographic.svg)

---

## 📚 Documentation

**Online documentation:** [https://escurel.io/](https://escurel.io/) · **In-repo index:** [docs/README.md](docs/README.md)

| I want to… | Guide |
|---|---|
| Install and launch my first Solo workspace in 3 minutes | [Getting Started](docs/guides/getting-started.md) · [escurel.io/start/quickstart/](https://escurel.io/start/quickstart/) |
| Tour the UI: Explore, Draft Diff, Runtime Details, Workbench, VS Code & MCP Apps | [Escurel Desktop UI](docs/guides/desktop-ui.md) |
| Connect Claude Desktop (`escurel.mcpb`), Claude Code, Codex, or VS Code | [Claude & MCP](docs/guides/claude-and-mcp.md) · [escurel.io/guides/claude-code-plugin/](https://escurel.io/guides/claude-code-plugin/) |
| Compare Escurel Desktop, VS Code Extension, and `escurel ui` | [escurel.io/deploy/vscode-and-tui/](https://escurel.io/deploy/vscode-and-tui/) |
| Manage multiple workspaces and sync via OneDrive / Google Drive | [Workspaces & Sync](docs/guides/workspaces-and-sync.md) |
| Choose `$0` FTS-only vs Gemini / OpenAI / OpenRouter embeddings | [Embeddings & Search](docs/guides/embeddings-and-search.md) |
| Build an app that consumes Escurel (`escurel-client`, HTTP MCP, tests) | [Platform Consumer Skill](.claude/skills/escurel-platform/SKILL.md) · [DX Spec](docs/spec/dx.md) |
| Deploy a team / enterprise server (Docker, systemd, DataZoo substrate) | [Deploying Escurel](docs/deploy/README.md) · [Env Reference](docs/deploy/env.md) |
| Read the architecture, wire protocol, storage spec, and ADRs | [Spec Index](docs/spec/README.md) · [ADRs](docs/adr/README.md) |

---

## 🛠 Development & Local Checks

```sh
scripts/install-hooks.sh       # once per clone: enables .githooks/pre-push
scripts/check.sh               # fmt, clippy (+ shipped features), workspace tests
scripts/check.sh --list        # all steps, including ui / vscode / release / test-store-features
bash scripts/test-packaging.sh # verify release workflow, Homebrew/Scoop manifests & starter packs
bash scripts/test-plugin.sh    # verify Claude Code plugin, CLI/MCP parity & relative doc links
```

See [`CLAUDE.md`](CLAUDE.md) for the contributor workflow and TDD policy.

---

## 📄 License & Contact

Source-available under the [Business Source License 1.1](LICENSE), converting to MPL 2.0 five years
after first publication. Production use is permitted; offering Escurel to third parties on a hosted
or embedded basis requires a commercial license.

Maintained by [DataZoo GmbH](https://data-zoo.de). Open an issue on
[GitHub](https://github.com/DataZooDE/escurel/issues) for questions, bug reports, or commercial
licensing inquiries.
