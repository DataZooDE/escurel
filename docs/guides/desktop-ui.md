# Escurel Desktop UI

A visual tour of every Escurel UI surface: what each view shows, which files or processes stand
behind it, and what it does when you click. To install Escurel first, see
[Getting Started](getting-started.md).

The screenshots show a Solo workspace named `personal`. It holds the five `personal-kb` starter
skills plus four demo skills (`Calibration Proposal`, `SKU`, `Supplier`, `Supply Disruption`), so
your own workspace starts smaller. Paths under `/tmp/escurel-ui-docs-capture/` come from the capture
environment.

| View | Purpose | Available |
|---|---|---|
| [Overview](#overview) | Daemon status, workspace figures, quick actions | Always |
| [Explore](#knowledge-explorer) | Browse skills and pages, follow links, [review drafts](#draft-review) | Always |
| [Ingest](#document-ingestion) | Add PDF, Office, Markdown, and text files | Always |
| [AI Clients](#ai-clients) | Wire Claude Desktop, Claude Code, Codex, VS Code | Always |
| [Search & Models](#search--models) | Offline keyword search or hosted embeddings | Always |
| Backups & Health | Backup archives, diagnostics, conflict checks | Always |
| [Runtime Details](#runtime-details) | Processes, databases, MCP tools, logs | Click the `Running` pill |
| [Inbox & Events, Runs & Harnesses](#local-workbench) | Event-driven agent runs | While `escurel-runner` runs |

---

## Architecture & Window Model

Escurel Desktop is a thin shell around the same daemon and files the CLI uses. It has no store of
its own.

| Layer | Location | Responsibility |
|---|---|---|
| Native shell | `apps/escurel-desktop/` (Tauri 2) | Menu-bar / tray icon, window, process control, MCP calls to the daemon |
| Component kit | `packages/escurel-ui/` (Lit 3.2) | Explorer, page, draft diff, runs, and inbox components |
| Daemon | `escurel-server --local` | Index, search, drafts, MCP endpoints |

The component kit also powers the VS Code webviews and the seven offline `ui://` MCP Apps, so a page
or a draft diff looks the same in all three hosts.

- **Window:** opens at `1220×780`; the minimum size is `900×640`.
- **Bearer tokens stay in Rust.** The web view asks the shell to make a call; the shell adds the
  token. The token never reaches page JavaScript.
- **Files stay where they are:**

| What | Where |
|---|---|
| Canonical content (`markdown/`, `blobs/`) | `~/Escurel/<workspace>/` or your sync folder |
| `config.toml` | `~/.config/escurel/` (`%APPDATA%\escurel\` on Windows) |
| Token, lock files, DuckDB index, logs, API keys | OS app data ([paths per platform](getting-started.md#2-verify-the-daemon-and-workspace-layout)) |

---

## Overview

![Overview with daemon status, workspace figures, runner bar, quick actions, and starter prompts](../assets/ui/desktop-overview.png)
*Overview of the `personal` workspace: 9 skills, 28 pages, offline keyword search, no sync conflicts.*

| Element | Behaviour |
|---|---|
| `Running` pill | Shows the daemon state. Click it to open [Runtime Details](#runtime-details). |
| URL and PID | The bound address. If `127.0.0.1:8080` is taken, the daemon picks a free port in `18420..=18499`; here it is `18477`. |
| `personal-kb` badge | The starter pack this workspace was seeded from. |
| `Offline keyword` badge | The active retrieval mode (see [Search & Models](#search--models)). |
| `Runner On` bar | State and harness of the optional runner (see [Local Workbench](#local-workbench)). |
| Quick Actions | `Ingest Files…`, `Connect AI Client`, `Create Backup`, `Run Health Check`. |
| Try Asking Claude | Starter prompts to copy into a connected AI client. |
| Workspaces | Switches between named workspaces served by the same daemon; `+` adds one. |

`escurel-server` embeds the `personal-kb` pack, so a first local boot seeds the workspace without a
checkout of this repository. The pack defines five skills: `Note`, `Project`, `Decision`, `Person`,
and `Document`.

---

## Knowledge Explorer

![Three-column Explorer with skill tree, the SUP-05 Motors page, and the provenance and backlinks rail](../assets/ui/desktop-explore.png)
*Explore: skill tree on the left, the rendered page in the middle, its context on the right.*

**Left: navigation.** A search box, then every skill with its instance count. Built-in skills are
collapsed under `System skills`. `PENDING DRAFTS` lists held writes, marked `Update` for a change to
an existing page or `New` for a page that does not exist yet.

**Center: the page.** The skill's typed `fields:` become a field grid; the Markdown body follows.

- `Raw Markdown` switches from the rendered page to the source. The form is read-only; you edit in
  Markdown.
- The pill at the top states the skill's review policy. `Agent changes apply without review` means
  `autonomy: auto`.
- `Runs for this record` lists the agent runs that touched the page. `Run with Harness…` starts one.

**Right: context.** `PROVENANCE` shows skill, review policy, and the content's SHA-256.
`BACKLINKS` lists pages that link here, `OUTBOUND LINKS` the pages this one links to. Both come from
typed `[[skill::slug]]` wikilinks.

### Compact windows

![Explorer in a 900×680 window with the Backlinks & Context drawer open over the page](../assets/ui/desktop-explore-drawer.png)
*The same page at `900×680`. The `Context` button opens the right rail as a drawer.*

When the Explorer itself is at most 860 px wide, the right rail becomes a slide-over
**Backlinks & Context** drawer. The rule is a container query
(`@container (max-width: 860px)`), so it also applies in a narrow VS Code panel, whatever the size
of the window around it.

### Walkthrough

![Animated walkthrough from Overview through Explore and draft review to approval](../assets/ui/walkthrough-explore-review.gif)
*Overview → Explore → draft diff → approval, then the compact drawer. After approval, the pending
count drops from 2 to 1.*

---

## Draft Review

![Draft diff with review summary, frontmatter changes, body changes, and Approve and Discard buttons](../assets/ui/desktop-draft-diff.png)
*A held change to an existing page: four frontmatter fields and one body block.*

| Section | Content |
|---|---|
| Review summary | Target page, author, status, and base SHA: the version the draft was written against |
| `FRONTMATTER CHANGES` | One line per changed field, `old → new` |
| `BODY CHANGES` | One entry per changed block |
| `RAW PROPOSED MARKDOWN` | The complete proposed page, collapsed by default |

`Approve` lands the draft against its base SHA (compare-and-swap). If the page changed in the
meantime, approval reports a conflict and the draft stays open; the newer version is not
overwritten. `Discard` refuses the draft and leaves the page untouched.

### When a write is held

A skill declares its review policy in frontmatter:

```yaml
autonomy: review   # auto | review | confirm
```

In Solo local mode (`ESCUREL_MODE=local`):

- `update_page` on an **instance** of a `review` or `confirm` skill creates an open draft, whoever
  calls it. The page itself does not change.
- **Skill pages** stay directly editable, so you can change the policy itself.
- `promote_draft` is the approval step and is not held again.
- `list_skills` returns `open_draft_count` whenever at least one draft is open. This includes the
  `personal` profile, so an AI client can tell you about waiting drafts although it has no draft
  tools.

You can also review drafts in VS Code, with `escurel draft list` and its `diff`, `promote`, and
`discard` siblings, or over MCP with the `knowledge` profile.

---

## Document Ingestion

![Ingest view with drop zone, file and folder pickers, and recent activity](../assets/ui/desktop-ingest.png)
*Ingest: drop files or folders, or choose them. Folders are scanned recursively.*

Escurel accepts PDF, DOCX, PPTX, XLSX, Markdown, and plain text. Each file becomes an instance of
the `document` skill, chunked for search.

- The original stays unchanged in `blobs/`.
- Its Markdown overlay (metadata, notes, and links) lives in `markdown/`.

`Or paste a path manually` takes a typed path. `Recent Ingest Activity` lists the files of this
session. The CLI equivalent is `escurel ingest`.

---

## AI Clients

![Four client cards for Claude Desktop, Claude Code, Codex, and VS Code with connection status](../assets/ui/desktop-ai-clients.png)
*Two of four clients connected. `Technical details` expands each card.*

`Connect` wires Claude Desktop, Claude Code, Codex, or VS Code to your workspace without editing a
configuration file by hand. MCP clients get the `personal` profile by default: 18 tools with
`< 16 KB` of schema. [Claude & MCP](claude-and-mcp.md) describes the other profiles.

The connection also works in the other direction. The Claude Code and Codex plugins, and
`escurel mcp --autostart --auto-init`, start the local daemon on demand. They open Escurel Desktop
as well, but only if it is already installed and a display is present. Set `ESCUREL_NO_TRAY=1` to
keep it closed.

---

## Search & Models

![Search and Models view with offline and hybrid modes, provider selector, and key import](../assets/ui/desktop-search-models.png)
*Hybrid search selected but not yet saved; the workspace still runs offline keyword search.*

| Mode | Provider | Ranking | Network |
|---|---|---|---|
| **Offline Keyword Search** *(default)* | `zero` | BM25 | None, `$0` |
| **Hybrid Semantic Search** | `gemini` (default model `gemini-embedding-001`), `openai`, `openrouter` | Vector + BM25 | Sends text to the provider |

**API keys.** If a standard variable such as `GEMINI_API_KEY` is set, Desktop proposes it and shows
only a masked preview. You can decline it, paste another key, or choose a key file. On save, the key
is stored as a `0600` file in OS app data, never inside `~/Escurel/`. `Save & Restart Daemon`
applies the change.

**When the provider fails.** On local boot, the daemon makes one short test call before it indexes
anything. If the provider rejects the key or cannot be reached, the workspace starts in `fts_only`
mode and `/readyz` reports `components.embedding_diagnostic`:

```json
{
  "components": {
    "embedding_diagnostic": {
      "code": "embedding_auth_failed",
      "provider": "gemini",
      "http_status": 401
    }
  }
}
```

The other code is `embedding_unavailable`; `http_status` is absent if the provider never answered.
The diagnostic contains neither the key nor the provider's response body. For providers, key
variables, and re-embedding costs, see [Embeddings & Search](embeddings-and-search.md).

---

## Runtime Details

Click `Running` in the header or at the bottom of the sidebar. Four tabs show what is actually
running on your machine.

### Processes & Databases

![Runtime Details with escurel-server and escurel-runner cards and the storage table](../assets/ui/desktop-runtime-processes.png)
*One card per process, then every file Escurel keeps on this machine.*

- **Process cards:** PID, bound URL, binary, and lock file for `escurel-server` and
  `escurel-runner`, plus the embedding provider or the allowed harnesses.
- **Databases & Storage:** `config.toml`, `escurel.duckdb` and its write-ahead log,
  `runner-ledger.sqlite`, and the Markdown folder, each with its size and a `Reveal` button.

Of these, only the Markdown folder holds canonical content. `escurel.duckdb` is a derived index that
Escurel rebuilds from it.

### MCP Tools & Apps

![MCP endpoints, seven ui:// apps, and the tool table with profile filters](../assets/ui/desktop-runtime-tools.png)
*The endpoints to copy, the seven MCP Apps, and the tools of each profile.*

| Filter | Tools | Meaning |
|---|---|---|
| `Personal (18)` | 18, `< 16 KB` of schema | Default for AI clients (incl. inbox & draft review) |
| `Knowledge (22)` | 22 | Adds `fetch_blob`, `validate`, `list_events`, and `query_instance` |
| `All (76)` | 76 | Everything available in Solo local mode |

Server mode has 110 tools. The other 34 concern tenants, RBAC, quotas, and remote stores. Solo local
mode omits them from `tools/list` and refuses calls to them with `-32001`.

### Server Log & Runner Log

![Server log tail with refresh, auto-refresh, copy, and reveal controls](../assets/ui/desktop-runtime-logs.png)
*The tail of `server.log` as plain text.*

Both tabs show the tail of the log file, with ANSI codes stripped and tokens and secrets redacted.
A log opens at its latest entry; if you scroll up, a refresh keeps your position.
`Auto-refresh (3s)` follows the file, `Copy` takes the redacted text, and `Reveal File` opens its
folder.

### Walkthrough

![Animated walkthrough of Runtime Details tabs and the local workbench](../assets/ui/walkthrough-runtime-workbench.gif)
*Processes → MCP Tools & Apps → Server Log → run transcript → thread graph.*

---

## Local Workbench

`escurel-runner` executes agent runs in response to events. It is bundled but **off by default**.
Start it from the Overview or the CLI:

```sh
escurel runner detect                    # which harnesses are installed
escurel runner up --harness claude       # binds a free port in 127.0.0.1:18520..=18599
escurel runner status
escurel runner down
escurel-runner --version                 # prints the version; opens no ledger, binds no port
```

| Harness | How it runs |
|---|---|
| `claude`, `codex`, `agy` | The installed CLI |
| `gemini` | In process, inside the runner; needs an API key, not the CLI |
| `echo` | Deterministic test harness; writes stand-in content |
| `pi` | Detected only; the runner cannot use it |

While the runner is on, the sidebar gains a `WORKBENCH` section with **Inbox & Events** and
**Runs & Harnesses**. When it stops, they disappear.

### Detail & Transcript

![Run detail with attempts, plan, numbered steps with timing bars, and summary](../assets/ui/desktop-runs.png)
*A completed run on the `echo` harness: one attempt, seven steps, 2.2 seconds.*

| Section | Shows |
|---|---|
| `Attempts` | Start, end, duration, and outcome of each attempt |
| `Plan` | The plan the agent recorded, if any |
| `What the agent did` | Numbered steps with result, duration, start offset, and a timing bar |
| `Summary` | The run's closing statement |

Open a step to see its shortened request and response, with credentials removed. Desktop and VS Code
derive this view from the same `runModel.ts`, so both tell the same story about a run.
`+ Trigger Run`, `Pause Runner`, and `Resume Runner` sit above the list of recent runs.

### Thread Graph

![Thread graph linking a CUSUM alarm event to the run it triggered](../assets/ui/desktop-thread-graph.png)
*An alarm event and the run it triggered.*

The thread graph answers *why does this page say that?* It traces lineage from the event to the run
and on to the drafts and pages the run produced. Zoom, `Fit`, and `Expand all` control the canvas.

### Other optional views

- **Inspector:** turn it on under **Settings → Developer Inspector**.
- **Chat:** available only when connected to a remote Team or Organisation gateway that offers it.

---

## Companion Interfaces

| Interface | Use it for | Start it |
|---|---|---|
| **VS Code extension** | Editing pages next to code, drafts, runs, sync conflicts | `escurel connect vscode` |
| **MCP Apps** (`ui://`) | Views inside an AI client that supports MCP Apps | Served by `escurel-server` |
| **Terminal UI** | Headless Linux, WSL, SSH | `escurel ui` |

**VS Code.** Release builds of `escurel` embed the matching `.vsix`, so installation works offline.
The extension ships its own copy of `loro-crdt` for live co-editing. Focus Mode reduces the window to
the essentials and applies the "Escurel Calm" theme. See the
[extension README](../../editors/vscode/README.md).

**MCP Apps.** `ui://escurel/{explorer,page,skill,review,inspector,run,inbox}.html` are seven
self-contained HTML files, served as `text/html;profile=mcp-app`. Their CSP arrays are empty, so they
load nothing from the network. [Claude & MCP](claude-and-mcp.md#mcp-apps-ui-sep-1865) lists the tools
each one calls.

**Terminal UI.** `escurel ui` drills down from skill to instance to page, and covers search, workspace
switching, retrieval status, and sync conflicts. Press `/` to filter, `?` for help, `q` to quit.

---

## Cloud Gateway & Mobile Companion

Escurel Desktop supports two ways to connect mobile devices and remote AI clients — both keep your
plain Markdown files on your own computer:

1. **Direct pairing (`escurel://pair?...`):** Run `escurel mobile pair` (or click **Pair Device**
   inside Desktop) to show a single-use QR code over HTTPS / Tailscale Serve. Scan it from the
   Android companion app; pairing pins your desktop's Ed25519 receipt-signing key so every capture
   shows **On your laptop ✓** only after a signed receipt is verified.
2. **Cloud Gateway (`escurel-pair://v2?...`):** Open **Settings → Cloud Gateway**, paste the
   `escurel-pair://v2?...` link from your `escurel-gateway` Console, and click **Pair**. Compare
   the **6-digit SAS code** shown in Desktop with the Console, confirm in both places, and start the
   outbound WSS relay. When your desktop goes offline (`503 NODE_OFFLINE`), the Android app seals
   notes and files client-side with **RFC 9180 HPKE** and queues them at the gateway until your
   desktop reconnects, runs a revocation-first check, decrypts, ingests once, and posts a signed
   receipt.
   - CLI equivalents: `escurel gateway pair <uri>`, `escurel gateway link`,
     `escurel gateway status`, `escurel gateway unpair`.
   - On Android (alongside direct pairing), use **Settings → Cloud Gateway → Sign in via Cloud
     Gateway (OAuth 2.1)** with your gateway URL and workspace name (uses OAuth 2.1 PKCE `S256`
     over a local loopback redirect).

---

## Next Steps

- [Getting Started](getting-started.md)
- [Claude & MCP](claude-and-mcp.md)
- [Embeddings & Search](embeddings-and-search.md)
- [Workspaces & Sync](workspaces-and-sync.md)
