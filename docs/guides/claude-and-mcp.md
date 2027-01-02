# Connecting Claude Desktop, Claude Code, Codex, VS Code & MCP Clients

Escurel is designed to keep your AI assistant's context window lean: instead of stuffing dozens of
files or up to 112 tool schemas (78 in Solo local mode) into every prompt, you expose a compact
**19-tool (`< 16 KB`)** MCP surface covering knowledge CRUD, export, search, inbox triage, and draft review,
and retrieve only the exact blocks and pages needed. Online docs:
[escurel.io/guides/claude-code-plugin/](https://escurel.io/guides/claude-code-plugin/).

---

## 1. MCP Tool Profiles (Why Escurel Saves Tokens)

| Profile | Tools | Schema size | Included tools |
|---|---|---|---|
| `personal` *(default for `escurel mcp`, `.mcpb`, plugins, and `connect`)* | **19** | **`< 16 KB`** (`< 16,384` bytes) | `list_skills`, `list_instances`, `search`, `resolve`, `expand`, `export_page`, `neighbours`, `update_page`, `delete_page`, `ingest_upload`, `provenance_ancestry`, `capture_event`, `list_inbox`, `assign_event`, `dismiss_event`, `list_drafts`, `diff_draft`, `promote_draft`, `discard_draft` |
| `knowledge` | **23** | Compact | `personal` + `fetch_blob`, `validate`, `list_events`, `query_instance` |
| `agent` | **49** (Solo) / **52** (server) | Medium | Adds drafts (`create_draft`), sessions, chat, and run tools |
| `full` | **76** (Solo) / **110** (server) | Reduced / Full | In `ESCUREL_MODE=local`, excludes 34 cloud/multi-tenant tools (`tenant_*`, `mint_user_token`, `mint_agent_token`, `issue_agent_token`, `revoke_agent_tokens`, RBAC group tools, `admin_quota`, `admin_audit`, `admin_webhook_deliveries`, `admin_index_query`, `admin_delete_chat_history`, `admin_purge_events`, `admin_list_lanes`, `admin_lane_keys`, `admin_lane_blob`, `publish_snapshot`, and owned remote store-mirror tools) on both `tools/list` and `tools/call` (`-32001` / `local_mode_restricted`). |

Profiles are **strictly non-widening**: a client requesting `?profile=full` (or header
`X-Escurel-Profile: full`) against a server started with `ESCUREL_MCP_TOOL_PROFILE=personal` stays
capped at `personal`.

### Held writes in Solo local mode (`autonomy: review`)

In `ESCUREL_MODE=local`, `update_page` on an instance of an `autonomy: review | confirm` skill does
not change the page: it stages the write as an open draft, whoever calls it. Skill pages stay
directly editable. `list_skills` returns `open_draft_count` whenever it is `> 0`, so even a
`personal` client can tell you that drafts are waiting. To review and promote them, use the
`knowledge` profile, [Escurel Desktop](desktop-ui.md#draft-review), VS Code, or `escurel draft`.

### MCP Apps (`ui://`, SEP-1865)

`escurel-server` embeds **7 offline single-file HTML MCP App views** (`ui://escurel/{explorer,page,skill,review,inspector,run,inbox}.html`, built from `packages/escurel-ui/dist/mcp-apps/`) served via `resources/list` and `resources/read` (`mimeType: "text/html;profile=mcp-app"`, empty CSP arrays `connectDomains: []` and `resourceDomains: []`). Adding these resources does not enlarge `tools/list`: `?profile=personal` remains 19 tools (`< 16 KB`). The same views run in Escurel Desktop — see [Escurel Desktop UI](desktop-ui.md).

- `explorer.html`: `search`, `list_skills`, `list_instances`
- `page.html`: `expand`
- `skill.html`: skill schema & instances view
- `review.html`: `update_page`, `get_draft`, `list_drafts`, `diff_draft`, `promote_draft`, `discard_draft`
- `inspector.html`: `list_runtimes`, `validate_bindings`, `validate_endpoints`, `list_credentials`, `list_endpoints`, `admin_webhook_deliveries`
- `run.html`: `get_run_tool_calls`, `list_lineage`, `list_events`
- `inbox.html`: `list_inbox`, `capture_event`, `assign_event`, `dismiss_event`, `ingest_upload`

### Artifact & VFS Ingestion (`ingest_upload` & `escurel ingest`)

`ingest_upload` (and `POST /ingest/upload`) accepts **exactly one** source per call:

1. **Plain UTF-8 artifact forwarding (`content` + `filename`):** Send `.md`, `.html`, `.csv`, `.json`, `.svg`, or plain text directly in `content` with no base64 encoding. MIME type is inferred from `filename`, magic bytes, or defaults to `text/plain`.
2. **Client-local file upload (`file_path` — stdio bridge only):** `escurel mcp` injects `file_path` into `ingest_upload`'s schema client-side, reads the regular file asynchronously up to `ESCUREL_MCP_MAX_FILE_BYTES` (default `32 MiB`), base64-encodes it into `bytes_b64`, sets `filename` from the basename when omitted, and forwards it to the gateway. Remote servers never accept `file_path`.
3. **DuckDB VFS / remote URIs (`source_uri`):** Server-side fetch via `escurel-server`'s `vfs_ingest` module supporting `file://`, `http://`, `https://`, `s3://`, `gs://`, `r2://`, `hf://`, `az://`, `gdrive://`, `sharepoint://`, `onedrive://`, and custom extensions. Configure via:
   - `ESCUREL_INGEST_VFS_ALLOWED_PREFIXES` (comma-separated `scheme://...` allowlist)
   - `ESCUREL_INGEST_VFS_ALLOW_UNSIGNED` (`true`/`false` for unsigned extensions)
   - `ESCUREL_INGEST_VFS_EXTENSION_REPO` (extension install repository)
   - `ESCUREL_INGEST_VFS_GDRIVE_EXTENSION_PATH`, `ESCUREL_INGEST_VFS_SHAREPOINT_EXTENSION_PATH`
   - `ESCUREL_INGEST_VFS_EXTENSIONS` (JSON array of `{ scheme, extension, repo?, path? }`)
   - In `ESCUREL_MODE=local`, the workspace sync directory is added to `allowed_file_dirs` and any existing workspace OneDrive OAuth token is wired automatically.
4. **Legacy base64 (`bytes_b64`):** Fully supported; if `content_type` is omitted it is inferred from `filename` or sniffed from magic bytes (returns `422 missing_content_type` when uninferrable).

Pass `park_in_inbox: true` (or `escurel ingest --park-in-inbox` / `escurel ingest --uri <URI>`) to retain the blob and park an unassigned inbox event (`status: "inbox"`) for triage instead of immediately materialising a document page.

### Real-time Resource Subscriptions & Scheduled Triage

Subscribable resources (`escurel://inbox/pending`, `escurel://inbox/drafts`) push ACL-filtered `notifications/resources/updated` frames over Streamable-HTTP `GET /mcp` SSE. The `escurel mcp` stdio bridge captures `Mcp-Session-Id` on `initialize`, opens a single background SSE stream on `resources/subscribe`, forwards `notifications/*` JSON-RPC lines to `stdout` with bounded reconnect backoff, and aborts cleanly when the last URI is unsubscribed.

For scheduled polling (e.g. every 5 minutes in Claude Cowork or an external agent):

```text
Call `list_inbox` with `{ "include_drafts": true, "since": "<previous checked_at>" }`.
If `summary.total_pending == 0`, stop silently.
Otherwise:
- Review each new inbox event (`events[]`), assign matching items with `assign_event` or dismiss noise with `dismiss_event`.
- Inspect each pending draft (`drafts[]`) with `diff_draft`; promote clean updates via `promote_draft` or reject via `discard_draft` with a short reason.
- Persist the returned `checked_at` timestamp for the next run.
```

From the CLI, pass the same filters directly:

```sh
escurel event inbox --since 2026-12-26T12:00:00Z --label note --source gmail --oldest-first --include-drafts --include-summary
```

---

## 2. Claude Code & Codex — Official Plugins (Recommended)

Escurel ships official self-bootstrapping plugins for both [Claude Code](https://claude.com/claude-code)
and **Codex** (CLI & Desktop app) directly from `DataZooDE/escurel`:

```text
# Claude Code
/plugin marketplace add DataZooDE/escurel
/plugin install escurel@escurel
```

```sh
# Codex (CLI & Desktop app)
codex plugin marketplace add DataZooDE/escurel
codex plugin add escurel
```

### How self-bootstrapping works

1. **Pre-warm hook:** `plugins/escurel/hooks/hooks.json` invokes
   `"${CLAUDE_PLUGIN_ROOT}/bin/escurel-launcher" --prewarm` on `SessionStart` with zero `stdout`.
2. **Verified binary download:** `escurel-launcher` (`.cmd` on Windows) fetches the latest
   matching release archive (`macos-arm64`, `macos-amd64`, `linux-amd64`, `linux-arm64`,
   `windows-amd64`) from `ESCUREL_RELEASE_BASE_URL` (default GitHub Releases `/latest/download`),
   verifies `SHA256SUMS` strictly before extraction, and caches it under OS app data. Pin a version
   with `ESCUREL_VERSION=<ver>`, override the binary with `ESCUREL_BIN`, or force a fresh download
   with `ESCUREL_FORCE_DOWNLOAD=1` (launcher-only env vars, not server keys in
   [`docs/deploy/env.md`](../deploy/env.md); `ESCUREL_VERSION` pins the launcher release here).
3. **Workspace auto-init & Escurel Desktop:** Creates `~/Escurel/personal/` (`markdown/` + `blobs/`
   only), keeps `config.toml` in your OS config directory (`~/.config/escurel/`, or
   `%APPDATA%\escurel\` on Windows) and the `0600` bearer token, `server.lock`, and
   `escurel.duckdb` in OS app data, and starts the local daemon on demand (and opens
   **Escurel Desktop** if already installed; set `ESCUREL_NO_TRAY=1` to prevent that).

### Bundled plugin skills (6)

| Skill | Covers |
|---|---|
| `escurel-setup` | 3-step setup check, cloud sync & AI client detection, `init`, `up`/`down`/`status`/`doctor`, embedding presets, `connect`, backups |
| `escurel-knowledge` | Token-efficient recall (`search` → `resolve` → `expand`), quoted YAML wikilinks, `base_sha256` CAS edits |
| `escurel-ingest` | `escurel ingest` (PDF/DOCX/PPTX/XLSX/MD/folders), `ingest_upload`, MIME inference |
| `escurel-modeling` | Authoring custom skills, typed `fields:`, `acl:`, `autonomy: review`, `personal-kb` vs `project-memory` |
| `escurel-sync` | Named workspaces (`/w/<name>/mcp`), clean synced folders, ownerless OneDrive/Google Drive peer sync, conflict resolution |
| `escurel-operate` | `doctor`, `/readyz` notices & `retrieval_mode`, DuckDB self-heal, `--confirm-reembed`, server mode |

### Bundled slash commands (6)

| Command | Does |
|---|---|
| `/escurel:setup` | Runs the 3-step setup check (detect sync folders, wire AI clients, `escurel doctor` + sample ingest) |
| `/escurel:remember` | Checks for duplicates via `search` and saves a typed note/decision/project/person with wikilinks |
| `/escurel:recall` | Runs targeted `search` + selective `expand`/`neighbours` and answers with `[[wikilink]]` citations |
| `/escurel:ingest` | Ingests files or folders into `document` and verifies searchability |
| `/escurel:sync-check` | Inspects workspaces, `/readyz`, sync mode, and guides safe conflict resolution |
| `/escurel:diagnose` | Triages local or remote daemon, auth, retrieval mode, or index issues with concrete fix commands |

### Dual-mode `.mcp.json` (local & remote)

```json
{
  "mcpServers": {
    "escurel": {
      "type": "stdio",
      "command": "${CLAUDE_PLUGIN_ROOT}/bin/escurel-launcher",
      "args": [
        "mcp",
        "--autostart",
        "--auto-init"
      ]
    }
  }
}
```

- **Local mode (default, zero env vars):** Reads your OS `config.toml`, loads the `0600` local
  bearer token, starts `escurel-server --local` on demand, and routes to
  `/w/<active_workspace>/mcp?profile=personal`. Switch workspaces with `ESCUREL_WORKSPACE=<name>`,
  `escurel workspace use <name>`, or Escurel Desktop; widen the profile with
  `ESCUREL_MCP_TOOL_PROFILE=knowledge`.
- **Remote / team server:** Export `ESCUREL_SERVER=https://<gateway>` and `ESCUREL_TOKEN=<token>`
  before launching Claude Code or Codex. `escurel mcp` detects the remote URL, skips `--autostart`,
  probes `/healthz`, and sends `Authorization: Bearer $ESCUREL_TOKEN`.
- **No local binary (remote HTTP only):**
  ```sh
  claude mcp add --transport http escurel https://<gateway>/mcp \
    --header "Authorization: Bearer $ESCUREL_TOKEN"
  ```

### Alternative: `escurel connect claude-code` (per-workspace MCP entries)

If you already installed the `escurel` CLI and want separate named MCP entries per workspace
(`escurel-personal`, `escurel-work`) or project-scoped `.mcp.json`:

```sh
escurel connect claude-code                          # user scope (~/.claude.json), personal profile
escurel connect claude-code --scope project          # writes ./.mcp.json + project skill
escurel --workspace work connect claude-code --profile knowledge
escurel connect claude-code --dry-run                # preview without editing files
```

Pass `--no-skill` to skip writing the companion `escurel-kb` skill snippet.

---

## 3. Claude Desktop (`escurel.mcpb` or `escurel connect`)

### Recommended: One-click `escurel.mcpb` extension

Download `escurel.mcpb` from [GitHub Releases](https://github.com/DataZooDE/escurel/releases),
double-click it (or drag into **Settings → Extensions**), and confirm `~/Escurel` in the native
folder picker.

The zero-dependency Node bootstrapper (`packaging/mcpb/server/index.mjs`) fetches the latest
matching release archive (`macos-arm64`, `macos-amd64`, `linux-amd64`, `linux-arm64`,
`windows-amd64`), verifies `SHA256SUMS`, caches the binary in OS app data, and spawns
`escurel mcp --profile personal --autostart --auto-init` with `ESCUREL_WORKSPACE_ROOT` set to your
chosen folder (default `~/Escurel`).

### Alternative: CLI wiring (`escurel connect claude-desktop`)

```sh
escurel connect claude-desktop                       # backs up & merges into claude_desktop_config.json
escurel --workspace work connect claude-desktop --profile personal
escurel connect claude-desktop --dry-run
```

`escurel connect claude-desktop` locates `claude_desktop_config.json` on macOS, Windows, and Linux,
creates a `.bak` backup before editing, and registers `escurel mcp --profile personal --autostart`
(or wire it with 1 click from [**Escurel Desktop**](desktop-ui.md#ai-clients)).

---

## 4. VS Code (One-Command Embedded `.vsix`)

Release builds of `escurel` embed the matching VS Code extension `.vsix` directly inside the binary:

```sh
escurel connect vscode                               # installs embedded .vsix + configures settings.json
escurel connect vscode --code-bin cursor             # or code-insiders / custom path
escurel connect vscode --dry-run
```

What it configures in your VS Code **user** `settings.json`:
- `escurel.gatewayUrl` pointing at your local daemon (`http://127.0.0.1:8080/w/<workspace>`) or
  remote `--server` URL.
- `escurel.auth.localTokenFile` **only** when targeting loopback (`127.0.0.1` / `localhost` /
  `[::1]`) — remote servers omit and remove `localTokenFile` so local tokens never leave localhost.

Inside VS Code you get the Knowledge browser, Markdown/form editor, **Workspace Switcher**, and the
**Sync Conflicts** tree view. See [`editors/vscode/README.md`](../../editors/vscode/README.md) and
[escurel.io/deploy/vscode-and-tui/](https://escurel.io/deploy/vscode-and-tui/).

---

## 5. Codex CLI, Antigravity, AGY CLI, ChatGPT Desktop & Any Other MCP Client

- **Codex CLI wiring:** Alongside the Codex marketplace plugin above, you can wire a specific
  workspace with `escurel connect codex` (or via 1-click setup in **Escurel Desktop**).
- **Antigravity Desktop:**
  ```sh
  escurel connect antigravity-desktop                # merges ~/.gemini/config/mcp_config.json
  escurel connect antigravity-desktop --dry-run
  ```
  Preserves existing MCP servers (creating a `.bak` backup once). Before migration
  (`~/.gemini/config/.migrated` absent), also merges into a valid, non-empty legacy
  `~/.gemini/antigravity/mcp_config.json` without overwriting empty or invalid legacy files.
- **AGY CLI:**
  ```sh
  escurel connect agy-cli                            # merges mcp_config.json + escurel-kb skill
  escurel connect agy-cli --no-skill                 # skip ~/.gemini/config/skills/escurel-kb/SKILL.md
  ```
- **ChatGPT Desktop:**
  ```sh
  escurel connect chatgpt-desktop                    # merges ~/.codex/config.toml + prints STDIO snippet
  escurel connect chatgpt-desktop --dry-run
  ```
  Writes `[mcp_servers.escurel-<workspace>]` to `$CODEX_HOME/config.toml` (or
  `~/.codex/config.toml`) and returns a `manual_setup` STDIO payload for
  **Settings → MCP Servers → Add server (STDIO)** as a fallback.
- **Stdio bridge (`escurel mcp`):** Speaks concurrent JSON-RPC 2.0 over `stdin`/`stdout`
  (diagnostics go to `stderr` only):
  ```sh
  escurel mcp --profile personal --autostart --auto-init
  escurel --workspace work mcp --profile knowledge --no-autostart
  ```
- **Direct HTTP MCP:** `POST http://127.0.0.1:8080/w/<workspace>/mcp?profile=personal` (or the
  active fallback port in `18420..=18499` when `8080` is occupied) with header
  `Authorization: Bearer <token>`.
- **Remote MCP through `escurel-gateway`:** After pairing your desktop (`escurel gateway pair` and
  `escurel gateway link`), point any OAuth 2.1 MCP client (Claude, ChatGPT, Codex, or custom) at:
  ```text
  https://<gateway-origin>/w/<workspace>/mcp
  ```
  The gateway handles OAuth 2.1 DCR/PKCE sign-in and forwards MCP requests over your desktop's
  outbound WSS relay with zero open inbound ports. For **team workspaces (`team-ops`)**, skills
  marked `autonomy: review` hold edits as drafts and enforce **two-person approval**: the author
  receives a `self_review` refusal if they call `promote_draft` on their own draft, while a
  distinct signed-in teammate succeeds.

---

## 6. Working on the Plugin & `.mcpb` Locally

The plugin lives in [`plugins/escurel/`](../../plugins/escurel/) and the Claude Desktop extension
source lives in [`packaging/mcpb/`](../../packaging/mcpb/).

```sh
claude --plugin-dir ./plugins/escurel
claude plugin validate ./plugins/escurel
bash scripts/test-plugin.sh
node scripts/test-mcpb.mjs
```
