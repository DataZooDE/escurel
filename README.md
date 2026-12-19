<h1 align="center">Escurel</h1>
<p align="center"><strong>Persistent, typed, token-efficient Markdown knowledge base &amp; MCP memory for AI agents</strong></p>

<p align="center">
  <a href="LICENSE"><img src="https://img.shields.io/badge/License-BSL%201.1-blue.svg" alt="License: BSL 1.1"></a>
  <a href="https://duckdb.org"><img src="https://img.shields.io/badge/DuckDB-2.0.1-green.svg" alt="DuckDB 2.0.1"></a>
  <a href="https://github.com/DataZooDE/escurel/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/DataZooDE/escurel/ci.yml?branch=main&label=CI" alt="CI"></a>
  <a href="#-claude-code-plugin"><img src="https://img.shields.io/badge/Claude_Code-plugin-8A2BE2.svg" alt="Claude Code plugin"></a>
</p>

> *Escurel* — Old French for *squirrel*.

Stop re-pasting the same context into every Claude session. **Escurel** keeps your notes, decisions,
projects, and documents (PDF, DOCX, PPTX, XLSX, Markdown) as plain canonical files in a `markdown/`
folder, indexes them in a local **DuckDB 2.0.1** store (**DuckIR** vector + **BM25** full-text),
and exposes a lean **`< 8 KB` 10-tool MCP profile** so AI assistants retrieve only the exact blocks
they need.

It runs the same binary from a **solo laptop** (macOS, Windows, Linux — zero Docker, zero OIDC) to
**small teams (2–15 co-workers)** syncing via OneDrive or Google Drive, all the way up to a
**multi-tenant enterprise gateway** with OIDC RBAC, Loro CRDT live co-editing, and approval queues.

> **🤖 Using Claude Code?** Escurel ships a [Claude Code plugin](#-claude-code-plugin) with skills,
> slash commands (`/escurel:setup`, `/escurel:remember`, `/escurel:recall`, `/escurel:ingest`,
> `/escurel:sync-check`, `/escurel:diagnose`), and a dual-mode MCP server entry that works for both
> local workspaces and remote servers.
>
> Install with `/plugin marketplace add DataZooDE/escurel`, then `/plugin install escurel@escurel`.

---

## Table of Contents

- [Quick Start (3 Minutes)](#-quick-start-3-minutes)
- [Key Capabilities](#-key-capabilities)
- [Claude Code Plugin](#-claude-code-plugin)
- [Installation](#-installation)
- [CLI, TUI & VS Code](#-cli-tui--vs-code)
- [Project Memory (Optional Vertical)](#-project-memory-optional-vertical)
- [Documentation](#-documentation)
- [Development & Local Checks](#-development--local-checks)
- [License & Contact](#-license--contact)

---

## 🚀 Quick Start (3 Minutes)

No Docker, no database server, and no API key required to start (free offline BM25 full-text search
works out of the box; turn on hosted embeddings with `--provider gemini|openai|openrouter` anytime).

```sh
# 1. Install (macOS Apple Silicon / Linux amd64; on Windows use: scoop install escurel)
brew install datazoode/tap/escurel

# 2. Initialize a personal workspace with the 5-skill starter pack and start the local daemon
escurel init --pack personal-kb
escurel up

# 3. Connect your AI client or editor (defaults to the lean 10-tool / < 8 KB `personal` profile)
escurel connect claude-code        # or: escurel connect claude-desktop / escurel connect vscode

# 4. Ingest files or folders (PDF, DOCX, PPTX, XLSX, Markdown, text) and search
escurel ingest ./notes/ ./reports/q4-review.pdf --recursive
escurel search "renewal pricing" --k 5 --format table

# 5. Browse interactively in the k9s-style TUI
escurel ui
```

**Next:** [Getting Started](docs/guides/getting-started.md) ·
[Claude & MCP](docs/guides/claude-and-mcp.md) ·
[Workspaces & Cloud Sync](docs/guides/workspaces-and-sync.md)

---

## ✨ Key Capabilities

### 🎯 Token-efficient MCP & Tool Profiles
*Guide: [Connecting Claude Code, Claude Desktop, VS Code & MCP](docs/guides/claude-and-mcp.md)*

- **Lean by default:** `personal` exposes **10 core tools under `< 8 KB`** (`list_skills`,
  `list_instances`, `search`, `resolve`, `expand`, `neighbours`, `update_page`, `delete_page`,
  `ingest_upload`, `provenance_ancestry`) so tool definitions don't eat your prompt budget.
- **Scale up as needed:** `knowledge` (15 tools), `agent` (all non-admin agent tools), and `full`
  (all 60+ tools including admin). Per-request `?profile=` / `X-Escurel-Profile` can only narrow,
  never widen, the server's configured profile.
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
  (`--confirm-reembed`).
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

## 🤖 Claude Code Plugin

This repository is a [Claude Code](https://claude.com/claude-code) plugin marketplace:

```
/plugin marketplace add DataZooDE/escurel
/plugin install escurel@escurel
```

| Skill | Covers |
|---|---|
| `escurel-setup` | Installing, `escurel init`, `up`/`down`/`status`/`doctor`, embedding presets, `connect`, `backup`/`restore` |
| `escurel-knowledge` | Token-efficient recall (`search` → `resolve` → `expand`), quoted YAML wikilinks, `base_sha256` CAS edits, provenance |
| `escurel-ingest` | `escurel ingest` (PDF/DOCX/PPTX/XLSX/MD/folders), `ingest_upload`, MIME inference |
| `escurel-modeling` | Custom skills, typed `fields:`, `acl:`, `autonomy: review` drafts, `personal-kb` vs `project-memory` |
| `escurel-sync` | Named workspaces (`/w/<name>/mcp`), clean synced folders, ownerless OneDrive/Google Drive peer sync, conflict resolution |
| `escurel-operate` | `doctor`, `/readyz` notices & `retrieval_mode`, self-healing DuckDB, `--confirm-reembed`, server mode |

| Command | Does |
|---|---|
| `/escurel:setup` | Guided local workspace setup, daemon startup, and health check |
| `/escurel:remember` | Checks for duplicates via `search` and saves a typed note/decision/project/person with wikilinks |
| `/escurel:recall` | Runs targeted `search` + selective `expand`/`neighbours` and answers with `[[wikilink]]` citations |
| `/escurel:ingest` | Ingests files or folders into `document` and verifies searchability |
| `/escurel:sync-check` | Inspects workspaces, `/readyz`, sync status, and guides safe conflict resolution |
| `/escurel:diagnose` | Triages local or remote daemon, auth, retrieval mode, or index issues with concrete fixes |

The plugin also bundles `.mcp.json` (`escurel mcp --profile ${ESCUREL_MCP_TOOL_PROFILE:-personal} --autostart`),
which works out of the box for both local workspaces and remote servers (`ESCUREL_SERVER` +
`ESCUREL_TOKEN`). See [docs/guides/claude-and-mcp.md](docs/guides/claude-and-mcp.md) and
[plugins/escurel/README.md](plugins/escurel/README.md). To test local plugin changes:
`claude --plugin-dir ./plugins/escurel`.

---

## 📥 Installation

| Platform | Architecture | Install |
|---|---|---|
| **macOS** | Apple Silicon (`arm64`) | `brew install datazoode/tap/escurel` or [GitHub Releases](https://github.com/DataZooDE/escurel/releases) (`macos-arm64.tar.gz`, signed & notarized) |
| **Linux** | `amd64` | `brew install datazoode/tap/escurel` or [GitHub Releases](https://github.com/DataZooDE/escurel/releases) (`linux-amd64.tar.gz`) |
| **Windows** | `amd64` | `scoop install escurel` or [GitHub Releases](https://github.com/DataZooDE/escurel/releases) (`windows-amd64.zip`) |
| **Docker** | `amd64` | `cd deploy/compose && docker compose up -d --build` (see [docs/deploy/README.md](docs/deploy/README.md)) |
| **Source** | Any supported Rust target | `cargo build --release -p escurel-cli -p escurel-server` (Rust ≥ 1.91; `libduckdb` downloads automatically) |

Every desktop release archive bundles `escurel`, `escurel-server`, `libduckdb`, the `personal-kb`
and `project-memory` starter packs, and embeds the matching VS Code `.vsix` inside `escurel` so
`escurel connect vscode` works offline.

---

## 💻 CLI, TUI & VS Code

The `escurel` binary (`crates/escurel-cli`) emits stable JSON by default for scripts and agents;
pass `--format table` for human output. Errors are emitted as JSON on stderr with a non-zero exit.

```sh
# Local lifecycle, workspaces, sync, and backups
escurel init --pack personal-kb [--provider gemini] [--sync-dir ~/OneDrive/Escurel]
escurel workspace list | add <name> | use <name> | remove <name>
escurel up | down | status | doctor
escurel backup --keep 7 | restore <archive.tar.gz>
escurel mirror login onedrive|gdrive --folder "Escurel/KB" --client-id <id>
escurel connect claude-code | claude-desktop | vscode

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
escurel query run <query_id> --params '{"skill":"customer"}'
escurel agent token issue scribe --ttl 30d
escurel admin tenant list
```

- **Terminal UI (`escurel ui`):** Interactive k9s-style browser (`crates/escurel-tui`) with skill →
  instance → page drilldown, search, workspace switcher, health/retrieval status, and sync
  conflicts (`/` filter, `?` help, `q` / `Ctrl-C` quit).
- **VS Code extension (`editors/vscode`):** Run `escurel connect vscode` for one-command offline
  installation. Browse & edit typed Markdown pages, switch `/w/<name>/mcp` workspaces, review
  drafts/runs, and resolve sync conflicts. See [editors/vscode/README.md](editors/vscode/README.md).

---

## 🧠 Project Memory (Optional Vertical)

On top of the generic KB, Escurel includes a subscribable **`project-memory`** starter pack
([`examples/project-memory/`](examples/project-memory/README.md),
[ADR-0010](docs/adr/0010-project-memory-provenance-graph.md)) for data scientists and analysts. It
connects a *knowledge graph* (Dataset → Analysis → Result → Hypothesis → Decision) with an
*expectation graph* (Stakeholder → Goal → Priority → Constraint → Success Criterion) and exposes
four bounded read-only provenance tools over stock DuckDB: `provenance_ancestry`,
`provenance_path`, `expectation_drift`, and `abandoned_paths`.

![Escurel project-memory provenance graph](docs/project-memory-infographic.svg)

---

## 📚 Documentation

**Start at the [documentation index](docs/README.md).**

| I want to… | Guide |
|---|---|
| Install and launch my first local workspace in 3 minutes | [Getting Started](docs/guides/getting-started.md) |
| Connect Claude Code (plugin or CLI), Claude Desktop, VS Code, or Codex | [Claude & MCP](docs/guides/claude-and-mcp.md) |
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
scripts/check.sh --list        # all steps, including explore / vscode / release / test-store-features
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
