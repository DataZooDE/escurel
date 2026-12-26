# Escurel Documentation

Escurel is a persistent, typed, token-efficient Markdown knowledge base and MCP memory server —
running identically from a solo laptop (`ESCUREL_MODE=local`) up to a multi-tenant team gateway
(`ESCUREL_MODE=server`). These docs are organized by **what you are trying to do**.

New to Escurel? Start with [Getting Started](guides/getting-started.md).

---

## I want to…

### Get started & use Escurel every day

| Goal | Start here |
|---|---|
| Install Escurel and launch my first local workspace in 3 minutes | [guides/getting-started.md](guides/getting-started.md) |
| Tour Escurel Desktop: Knowledge Explorer, Draft Diff, Runtime Details & Local Workbench | [guides/desktop-ui.md](guides/desktop-ui.md) |
| Connect Claude Code (plugin or CLI), Claude Desktop, VS Code, or Codex | [guides/claude-and-mcp.md](guides/claude-and-mcp.md) |
| Sync across multiple devices or a small team (OneDrive / Google Drive) | [guides/workspaces-and-sync.md](guides/workspaces-and-sync.md) |
| Enable semantic search (Gemini / OpenAI / OpenRouter) or stay `$0` FTS-only | [guides/embeddings-and-search.md](guides/embeddings-and-search.md) |
| Start from the 5-skill personal/team starter pack | [../examples/personal-kb/README.md](../examples/personal-kb/README.md) |
| Use the hypothesis & provenance graph pack (`project-memory`) | [../examples/project-memory/README.md](../examples/project-memory/README.md) · [adr/0010-project-memory-provenance-graph.md](adr/0010-project-memory-provenance-graph.md) |
| Browse, review drafts, and resolve sync conflicts in VS Code | [../editors/vscode/README.md](../editors/vscode/README.md) |

### Build on top of Escurel

| Goal | Start here |
|---|---|
| Understand the agent ↔ KB contract (skills, instances, wikilinks, tools) | [contract/agent-interface.md](contract/agent-interface.md) |
| Consume Escurel from a Rust or HTTP app (`escurel-client`, `EscurelProcess`) | [../.claude/skills/escurel-platform/SKILL.md](../.claude/skills/escurel-platform/SKILL.md) · [spec/dx.md](spec/dx.md) |
| Build a companion VS Code extension (`EscurelExtensionApi`) | [design/extension-api.md](design/extension-api.md) |
| Run event-driven agents on captured inbox events (`escurel-runner`) | [contract/agent-orchestration.md](contract/agent-orchestration.md) · [contract/dynamic-workflows.md](contract/dynamic-workflows.md) |

### Deploy & operate a team / enterprise server

| Goal | Start here |
|---|---|
| Deploy via Docker Compose, systemd, Homebrew/Scoop, or the DataZoo substrate | [deploy/README.md](deploy/README.md) |
| Look up every `ESCUREL_*` environment variable (generated from code) | [deploy/env.md](deploy/env.md) |
| Bind Escurel to the DataZoo Hetzner substrate (Kamal + ghcr + GCP) | [deploy/substrate.md](deploy/substrate.md) |
| Connect Microsoft Teams via `escurel-chat-bridge` | [deploy/chat-bridge.md](deploy/chat-bridge.md) |
| Run VS Code in the browser (web workbench + demo stack) | [deploy/web-workbench.md](deploy/web-workbench.md) |
| Configure SharePoint / Google Drive enterprise lanes or DuckLake | [deploy/sharepoint-lanes.md](deploy/sharepoint-lanes.md) · [deploy/lake-on-drive.md](deploy/lake-on-drive.md) |
| Operate, monitor, migrate, and release | [operations.md](operations.md) · [deploy/kind-migration.md](deploy/kind-migration.md) · [release/RELEASE-CHECKLIST.md](release/RELEASE-CHECKLIST.md) |

---

## Architecture & Internal Specification

Deep dives for contributors and platform engineers.

| Document | Covers |
|---|---|
| [spec/README.md](spec/README.md) | Architecture overview, crate layout, configuration surface, local vs. server mode |
| [spec/protocol.md](spec/protocol.md) | Wire protocols (MCP-over-HTTP, WebSocket), tool profiles & schemas, instance backends, admin API |
| [spec/storage.md](spec/storage.md) | Per-tenant filesystem layout, DuckDB 2.0.1 (`duckir` + `fts` + CRDT op log), canonical Markdown, S3/GCS, rebuild |
| [spec/platform.md](spec/platform.md) | OIDC auth, tenancy resolution, admin & lifecycle API, quotas, observability |
| [spec/roadmap.md](spec/roadmap.md) | Milestones, dependency license audit (`deny.toml`) |
| [adr/README.md](adr/README.md) | Architecture Decision Records (`ADR-0001` through `ADR-0012`) |
| [eval/README.md](eval/README.md) | Retrieval evaluation baselines and rerank latency budgets |

---

## Elsewhere

- [../README.md](../README.md) — overview, 3-minute quickstart, and Claude Code & Codex plugins
- [../plugins/escurel/README.md](../plugins/escurel/README.md) — Claude Code & Codex plugins: details and privacy note
- [../CHANGELOG.md](../CHANGELOG.md) — release history and breaking changes
- [notes/README.md](notes/README.md) — engineering notes and discovered gotchas
