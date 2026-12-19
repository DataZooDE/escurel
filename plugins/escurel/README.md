# Escurel plugin for Claude Code

Teaches Claude how to set up, query, update, ingest documents into, sync, and operate an
[Escurel](https://github.com/DataZooDE/escurel) knowledge base — keeping context small with the
lean `personal` MCP profile (10 tools, `< 8 KB` schema payload) while supporting remote multi-tenant
servers when `ESCUREL_SERVER` and `ESCUREL_TOKEN` are set.

```
/plugin marketplace add DataZooDE/escurel
/plugin install escurel@escurel
```

| Part | What it is |
|---|---|
| `skills/` | 6 skills Claude loads automatically when your task matches: `escurel-setup`, `escurel-knowledge`, `escurel-ingest`, `escurel-modeling`, `escurel-sync`, `escurel-operate` |
| `commands/` | `/escurel:setup`, `/escurel:remember`, `/escurel:recall`, `/escurel:ingest`, `/escurel:sync-check`, `/escurel:diagnose` |
| `.mcp.json` | Dual-mode stdio MCP entry (`escurel mcp --profile ${ESCUREL_MCP_TOOL_PROFILE:-personal} --autostart`) that works for both local workspaces and remote servers |

## Local vs. remote servers

- **Local mode (default, zero env vars):** `escurel mcp` reads your OS `config.toml`, loads the
  `0600` local bearer token, starts `escurel-server --local` on demand, and targets your active
  workspace (`/w/<workspace>/mcp`). Override the workspace with `ESCUREL_WORKSPACE` or the tool
  profile with `ESCUREL_MCP_TOOL_PROFILE` (`personal`, `knowledge`, `agent`, `full`).
- **Remote / team server:** Export `ESCUREL_SERVER=https://<gateway>` and
  `ESCUREL_TOKEN=<token>` (and optionally `ESCUREL_MCP_TOOL_PROFILE=knowledge` or `agent`, plus
  `ESCUREL_WORKSPACE=<name>` if multi-workspace). `escurel mcp` skips `--autostart` and forwards
  authenticated JSON-RPC requests to the remote gateway.
- **Without the `escurel` CLI installed (remote HTTP only):**
  ```sh
  claude mcp add --transport http escurel https://<gateway>/mcp \
    --header "Authorization: Bearer $ESCUREL_TOKEN"
  ```

Full guide: [docs/guides/claude-and-mcp.md](../../docs/guides/claude-and-mcp.md).
Local development: `claude --plugin-dir ./plugins/escurel`; `bash scripts/test-plugin.sh` verifies
manifests, frontmatter, CLI subcommands, MCP tool names, and relative links against the repository.

## Privacy

The plugin collects and sends nothing by itself. Its MCP entry runs your local `escurel` binary and
talks only to your loopback local daemon (default `http://127.0.0.1:8080`) or the remote
`ESCUREL_SERVER` you explicitly configure, using your own local bearer token or `ESCUREL_TOKEN`.
