# Connecting Claude Code, Claude Desktop, VS Code & MCP Clients

Escurel is designed to keep your AI assistant's context window lean: instead of stuffing dozens of
files or 60+ tool schemas into every prompt, you expose a compact **10-tool (`< 8 KB`)** MCP surface
and retrieve only the exact blocks and pages needed.

---

## 1. MCP Tool Profiles (Why Escurel Saves Tokens)

| Profile | Tools | Schema size | Included tools |
|---|---|---|---|
| `personal` *(default for `escurel mcp` and `connect`)* | **10** | **`< 8 KB`** | `list_skills`, `list_instances`, `search`, `resolve`, `expand`, `neighbours`, `update_page`, `delete_page`, `ingest_upload`, `provenance_ancestry` |
| `knowledge` | **15** | Compact | `personal` + `fetch_blob`, `validate`, `capture_event`, `list_events`, `query_instance` |
| `agent` | All non-admin | Medium | Adds drafts (`create_draft`), sessions, chat, and run tools |
| `full` | All (60+) | Full | Includes admin/operator tools (requires admin role when auth is enabled) |

Profiles are **strictly non-widening**: a client requesting `?profile=full` (or header
`X-Escurel-Profile: full`) against a server started with `ESCUREL_MCP_TOOL_PROFILE=personal` stays
capped at `personal`.

---

## 2. Claude Code — Official Plugin (Recommended)

Escurel ships a first-class [Claude Code](https://claude.com/claude-code) plugin in this repository:

```
/plugin marketplace add DataZooDE/escurel
/plugin install escurel@escurel
```

### What the plugin includes

**Skills** (loaded automatically when your request matches):

| Skill | Covers |
|---|---|
| `escurel-setup` | Install, `init`, `up`/`down`/`status`/`doctor`, embedding presets, `connect`, backups |
| `escurel-knowledge` | Token-efficient recall (`search` → `resolve` → `expand`), quoted YAML wikilinks, `base_sha256` CAS edits |
| `escurel-ingest` | `escurel ingest` (PDF/DOCX/PPTX/XLSX/MD/folders), `ingest_upload`, MIME inference |
| `escurel-modeling` | Authoring custom skills, typed `fields:`, `acl:`, `autonomy: review`, `personal-kb` vs `project-memory` |
| `escurel-sync` | Named workspaces (`/w/<name>/mcp`), clean synced folders, ownerless OneDrive/Google Drive peer sync, conflict resolution |
| `escurel-operate` | `doctor`, `/readyz` notices & `retrieval_mode`, DuckDB self-heal, `--confirm-reembed`, server mode |

**Slash commands:**

| Command | Does |
|---|---|
| `/escurel:setup` | Guided local workspace setup, startup, and health check |
| `/escurel:remember` | Checks for duplicates via `search` and saves a typed note/decision/project/person with wikilinks |
| `/escurel:recall` | Runs targeted `search` + selective `expand`/`neighbours` and answers with `[[wikilink]]` citations |
| `/escurel:ingest` | Ingests files or folders into `document` and verifies searchability |
| `/escurel:sync-check` | Inspects workspaces, `/readyz`, sync mode, and guides safe conflict resolution |
| `/escurel:diagnose` | Triages local or remote daemon, auth, retrieval mode, or index issues with concrete fix commands |

**Dual-mode `.mcp.json` (works for both local and remote servers):**

The plugin registers a stdio MCP server:

```json
{
  "mcpServers": {
    "escurel": {
      "type": "stdio",
      "command": "escurel",
      "args": ["mcp", "--profile", "${ESCUREL_MCP_TOOL_PROFILE:-personal}", "--autostart"]
    }
  }
}
```

- **Local mode (default, zero env vars):** `escurel mcp` reads your OS `config.toml`, loads the
  `0600` local bearer token, starts `escurel-server --local` automatically if stopped, and routes to
  `/w/<active_workspace>/mcp?profile=personal`. Switch workspaces with `ESCUREL_WORKSPACE=<name>` or
  `escurel workspace use <name>`, and widen the profile with `ESCUREL_MCP_TOOL_PROFILE=knowledge`.
- **Remote / team server:** Export `ESCUREL_SERVER=https://<gateway>` and `ESCUREL_TOKEN=<token>`
  before launching Claude Code. `escurel mcp` detects the non-local target, skips `--autostart`,
  probes `/healthz`, and sends `Authorization: Bearer $ESCUREL_TOKEN`.
- **No `escurel` CLI installed (remote HTTP only):**
  ```sh
  claude mcp add --transport http escurel https://<gateway>/mcp \
    --header "Authorization: Bearer $ESCUREL_TOKEN"
  ```

### Alternative: `escurel connect claude-code` (per-workspace MCP entries)

If you want separate named MCP entries per workspace (`escurel-personal`, `escurel-work`) or project-scoped `.mcp.json` without installing the marketplace plugin:

```sh
escurel connect claude-code                          # user scope (~/.claude.json), personal profile
escurel connect claude-code --scope project          # writes ./.mcp.json + project skill
escurel --workspace work connect claude-code --profile knowledge
escurel connect claude-code --dry-run                # preview without editing files
```

Pass `--no-skill` to skip writing the companion `escurel-kb` skill snippet.

---

## 3. Claude Desktop

```sh
escurel connect claude-desktop                       # backs up & merges into claude_desktop_config.json
escurel --workspace work connect claude-desktop --profile personal
escurel connect claude-desktop --dry-run
```

`escurel connect claude-desktop` automatically locates `claude_desktop_config.json` on macOS,
Windows, and Linux, creates a `.bak` backup before editing, and registers `escurel mcp --profile
personal --autostart` so Claude Desktop boots the local daemon transparently on first tool call.

---

## 4. VS Code (One-Command Embedded `.vsix`)

Release builds of `escurel` embed the matching VS Code extension `.vsix` directly inside the binary:

```sh
escurel connect vscode                               # installs embedded .vsix + configures settings.json
escurel connect vscode --code-bin cursor             # or code-insiders / custom path
escurel connect vscode --dry-run
```

What it configures in your VS Code **user** `settings.json`:
- `escurel.gatewayUrl` pointing at your local daemon (`http://127.0.0.1:8080/w/<workspace>`) or remote `--server` URL.
- `escurel.auth.localTokenFile` **only** when targeting loopback (`127.0.0.1` / `localhost` / `[::1]`) — remote servers omit and remove `localTokenFile` so local tokens never leave localhost.

Inside VS Code you get the Knowledge browser, Markdown/form editor, **Workspace Switcher**, and the
**Sync Conflicts** tree view. See [`editors/vscode/README.md`](../../editors/vscode/README.md).

---

## 5. Any Other MCP Client (Codex, Cursor, Custom Tools)

- **Stdio bridge (`escurel mcp`):** Speaks concurrent JSON-RPC 2.0 over `stdin`/`stdout` (diagnostics
  go to `stderr` only):
  ```sh
  escurel mcp --profile personal --autostart
  escurel --workspace work mcp --profile knowledge --no-autostart
  ```
- **Direct HTTP MCP:** `POST http://127.0.0.1:8080/w/<workspace>/mcp?profile=personal` with header
  `Authorization: Bearer <token>`.

---

## 6. Working on the Claude Code Plugin Locally

The plugin lives in [`plugins/escurel/`](../../plugins/escurel/). Test local edits directly:

```sh
claude --plugin-dir ./plugins/escurel
```

Run the mechanical verification suite (manifests, frontmatter, CLI subcommands, MCP tool names, and
relative Markdown links):

```sh
bash scripts/test-plugin.sh
```
