# 04 — Consume via the `escurel` CLI

The `escurel` binary (`crates/escurel-cli`) is a **thin MCP-over-HTTP client** for
the agent surface — one subcommand per read/write tool, JSON on stdout.
Ideal for shells, scripts, Makefiles/justfiles, CI smoke checks, and
non-Rust apps that prefer to shell out rather than embed a client.

## Connecting

```sh
export ESCUREL_SERVER="http://127.0.0.1:8080"   # HTTP MCP endpoint; this is the default
export ESCUREL_TOKEN="<bearer>"                 # omit only if the server runs unauthenticated
```

Both also have flags: `--server <url>` and `--token <jwt>`. In local
multi-workspace mode (`ESCUREL_MODE=local`), pass `--workspace <name>`
(`ESCUREL_WORKSPACE`) and optionally `--config <path>` (`ESCUREL_CONFIG`);
the CLI resolves the active daemon URL from `server.lock`, appends
`/w/<name>`, and loads the `0600` local bearer token automatically when
`--token` is unset. With no token against an unauthenticated dev gateway,
the CLI sends RPCs without an `authorization` header and lets the server
enforce its own policy. Auth details: `references/08`.

`--format json` (default) emits the stable JSON contract on stdout;
`--format table` renders a human table. It's global — put it anywhere.
Errors go to **stderr** as JSON with a non-zero exit, so a calling agent
can branch on them. A **refused** call (an access denial, `invalid_limit`, `query_not_found`, …) is an
error too: stderr carries `{"error": "refused: <code> at <location>: <message> (<suggestion>)"}` and the
exit is non-zero. It is never an empty list on exit 0, so `escurel … || handle` is safe; check the exit
status, not only whether stdout is empty (`references/03` § Errors).

## Command shape

Commands are grouped **gh/aws-style by resource noun** (`escurel <noun>
<verb>`), plus three bare top-level verbs (`search`, `resolve`, `whoami`). Each maps
1:1 to a tool in `references/02`:

```sh
# search + resolve (top-level verbs)
escurel search "acme churn" --k 5 --page-kind instance --skill customer
escurel resolve '[[customer::acme-corp]]'
escurel whoami                      # {subject, tenant, is_admin}

# local lifecycle, stdio MCP bridge, client wiring, sync & backups
escurel init --pack personal-kb [--provider gemini] [--sync-dir ~/OneDrive/Escurel]
escurel workspace list | add <name> | use <name> | remove <name>
escurel up | down | status | doctor
escurel backup --keep 7 | restore <archive.tar.gz>
escurel mirror login onedrive|gdrive --folder "Escurel/KB" --client-id <id>
escurel mcp --profile personal --autostart           # JSON-RPC 2.0 stdio bridge (local or remote via ESCUREL_SERVER)
escurel connect claude-code | claude-desktop | vscode [--dry-run]
escurel ingest ./notes/ ./report.pdf --recursive [--fail-on-error]

# skills + instances
escurel skill list
escurel instance list --skill customer --order-by-at desc --limit 20

# skills as Anthropic-style SKILL.md (#825; references/12)
escurel skill export triage customer --out .claude/skills   # <out>/<skill>/SKILL.md each; never clobbers a local edit
escurel skill export triage --out .claude/skills --force    # replace files that differ
escurel skill export triage customer --pack --out dist      # one deterministic dist/escurel-skills.tar.gz
escurel skill import ./pdf-tools                            # <dir>/SKILL.md → a DRAFT, never a direct write

# pages
escurel page expand    markdown/instances/customer/acme-corp.md
escurel page validate  markdown/instances/customer/acme-corp.md   # body on stdin, commits nothing
escurel page update    markdown/instances/customer/acme-corp.md   # body on stdin, upserts
escurel page delete    <page_id> [--base-version <v>]             # SOFT-delete — see below
escurel page blob      <page_id>                                  # original bytes of a document instance
escurel page snapshots <page_id>                                  # CRDT snapshot timestamps (time-travel cuts)

# link graph
escurel link neighbours <page_id> --direction both --link-skill meeting --limit 50

# provenance graph (ADR-0010)
escurel provenance ancestry  <page_id>      # bounded multi-hop ancestry
escurel provenance path      <src> <dst>    # shortest path / reachability (ancestry with to_page)
escurel provenance drift                    # decisions resting on a since-superseded expectation
escurel provenance abandoned                # nodes retired by supersession/abandonment ({rows}, was {nodes})

# workflows (against a `kind: workflow` plan skill)
escurel workflow run    <skill>             # create the run board + capture the run event
escurel workflow status <run>               # per-phase progress (produced instances)
escurel workflow stop   <run>               # mark the board `run_status: stopped`

# interactive
escurel ui                                  # k9s-style terminal browser

# local multi-workspace lifecycle (`ESCUREL_MODE=local`)
escurel init --workspace personal --provider zero --pack project-memory [--sync-dir <path>]
escurel workspace list
escurel workspace add acme-team --pack project-memory [--sync-dir <path>]
escurel workspace use acme-team
escurel workspace remove acme-team [--purge]
escurel up [--foreground] [--confirm-reembed]
escurel status
escurel doctor
escurel down [--force]
escurel backup [--workspace personal] [--out <dir>] [--keep 7]
escurel restore <archive> [--workspace personal] [--force]
escurel mirror login <onedrive|gdrive> [--workspace personal] [--folder <path>] [--client-id <id>] [--dry-run]

# stdio MCP bridge & one-command client integration (`ESCUREL_MODE=local`)
escurel mcp [--workspace personal] [--profile personal] [--autostart]   # JSON-RPC 2.0 MCP over stdin/stdout (auto-starts local server)
escurel connect claude-code [--workspace personal] [--scope user|project] [--profile personal] [--dry-run]
escurel connect claude-desktop [--workspace personal] [--profile personal] [--config-path <path>]
escurel connect vscode [--code-bin code] [--vsix <path>] [--settings-path <path>]   # installs embedded/local .vsix + configures settings.json

# query pages
escurel query instance '[[query::pipeline-by-stage]]' --params '{"from":"2026-01-01"}'

# the event bus (M7)
escurel event capture --source gmail --mime message/rfc822 --label-skill meeting \
                      --title "Kickoff" --instance <page_id>       # body on stdin unless --body
escurel event inbox  --limit 50
escurel event list   --instance <page_id> --limit 50
escurel event list   --label escurel:run --since 2026-10-01T00:00:00Z --until 2026-11-01T00:00:00Z   # a time window on `at`
escurel run usage    --since 2026-10-01T00:00:00Z --group-by skill,model   # admin: usage + cost rolled up from run-finished
escurel runtime list                                                         # registered runners: harnesses, labels, online/stale, role (list_runtimes)
escurel agent token issue scribe --ttl 30d                                   # admin: an external agent's token, printed ONCE (issue_agent_token)
escurel agent token revoke scribe                                            # admin: refuse every token issued so far (revoke_agent_tokens)
escurel event assign --event <event_id> --instance <page_id>

# per-chat-group conversation history
escurel chat append -g <chat_group_id> --role user                 # content on stdin unless --content; --page-revision-sha256 for page chats
escurel chat list   -g <chat_group_id> --since <rfc3339> --limit 100 --direction desc

# live CRDT co-editing session (raw op passthrough)
escurel session open  <page_id>                                    # → {session, head_version, ws_url}
escurel session apply <session> --op <base64>                      # op on stdin unless --op
escurel session close <session> [--no-commit]                      # snapshots the doc unless --no-commit

# document ingestion (POST /ingest/upload, not an MCP tool)
escurel ingest ./memo.txt --content-type text/plain                # skill resolved from the MIME
escurel ingest ./deck.pdf --content-type application/pdf --title "Q3 deck" --skill fraktion-a

# operator surface (admin-role token; `health` needs none)
escurel admin health
escurel admin tenant create --id acme --name "Acme Corp"
escurel admin tenant update --id acme --transcript-retention-days 30   # this tenant's run transcripts, over ESCUREL_RUN_TRANSCRIPT_RETENTION_DAYS (0 = forever)
escurel admin tenant update --id acme --clear-transcript-retention    # back to the gateway's retention
escurel admin quota  --tenant acme
escurel admin purge-events --tenant acme --label escurel:runner-status --keep-latest 50   # event-bus retention: DRY RUN (counts); add --apply to delete; --before <RFC3339> bounds by age; audit labels need --allow-protected
escurel admin rebuild --tenant acme                  # index-only (no lane writes); no default deadline; --timeout-secs N opts in (the rebuild continues server-side)
escurel admin migrate-kind --tenant acme            # DRY RUN: rewrite legacy `type:` -> `kind:` (references/01)
escurel admin migrate-kind --tenant acme --apply    # write; refuses while a page has a live CRDT session; on a DuckLake writer it also publishes the migrated corpus (`lake_published` in the report)
escurel admin migrate-kind --tenant acme --rename-field kind=system_kind   # repeatable OLD=NEW: rename a tenant's OWN top-level field that collides with the page-kind key, INSIDE the migration (dry run first; report keys `fields_renamed`, `skill_declarations_renamed`, `rename_collisions`, `rename_warnings`)
escurel admin migrate-kind-files --path ./repo          # OFFLINE, no gateway: the same rewrite over a directory of page files (DRY RUN; --apply, --allow-dirty; references/07)

# skill packs (admin-role token; references/02 §Skill packs)
escurel admin pack export --tenant hub --id logistics --version 3 \
       --vertical logistics --publisher hub.firm --skill pallet-consolidation \
       --out logistics.tgz                  # manifest → logistics.tgz.manifest.json (--manifest-out to override)
escurel admin pack import --tenant acme --in logistics.tgz    # --manifest defaults to <in>.manifest.json
escurel admin pack list   --tenant acme
escurel admin pack rebase --tenant acme --in logistics-v4.tgz # add --acknowledge-conflicts after human review
escurel admin pack unsubscribe --tenant acme --id logistics
escurel admin pack submit-promotion --tenant acme --candidate-id acme-candidate \
       --vertical logistics --skill my-refined-skill --out candidate.tgz
       # writes a version-0 candidate tarball + manifest for hub review
```

### CLI command → tool map

| CLI | Tool (`references/02`) |
|---|---|
| `search` / `resolve` | `search` / `resolve` |
| `whoami` | `whoami` |
| `skill list` / `instance list` | `list_skills` / `list_instances` |
| `skill export` | `expand` (`raw: true`, the stored markdown) per skill; the SKILL.md rendering is client-side |
| `skill import` | `expand` (`raw: true`, for the stored page's `content_sha256`) then `create_draft` |
| `page expand` / `page validate` / `page update` | `expand` / `validate` / `update_page` |
| `page delete` | `delete_page` |
| `page blob` / `page snapshots` | `fetch_blob` / `list_snapshots` |
| `link neighbours` | `neighbours` |
| `provenance ancestry\|path` | `provenance_ancestry` (`path` passes `to_page` for the reachability shape) |
| `provenance drift\|abandoned` | `provenance_report` (`kind: "drift"` / `"abandoned"`; both return `{kind, rows}` — the abandoned key changed from `nodes` to `rows`) |
| `ui` | — (client-side TUI over the read tools) |
| `query instance` | `query_instance` (accepts `query_id` as an alias for `ref`; `query run` and its `run_stored_query` tool are gone) |
| `event capture\|inbox\|list\|assign` | `capture_event` / `list_inbox` / `list_events` / `assign_event` (`event list --instance \| --root-event \| --run \| --label`, `--include-system` on `inbox`/`list`, `list --newest-first`, `list --since/--until <RFC3339>`, `capture --kind`) |
| `run progress` | `report_progress` (needs a run-bound bearer; `--step <step>=<status>`, repeatable) |
| `run mint-token` | `mint_agent_token` (`--skill`, `--root-event`, `--target`, `--ttl-secs`) |
| `run tool-calls` | `get_run_tool_calls` (`--run`, `--limit`, `--after <seq>`) |
| `run transcript` | `fetch_blob {run_id}` (`--run`) — the run's transcript, decoded: `{run_id, records:[…]}` |
| `run usage` | `usage_report` (admin bearer; `--group-by skill,agent,page,model,day`, `--since`, `--until`, `--skill`) |
| `runtime list` | `list_runtimes` (`claim_event` / `renew_claim` / `mint_run_token` are runner coordination, not in the CLI) |
| `agent token issue` | `issue_agent_token` (admin bearer; `<agent>`, `--ttl <secs \| 12h \| 30d>`) |
| `agent token revoke` | `revoke_agent_tokens` (admin bearer; `<agent>`; the gateway moves `token_epoch` forward) |
| `run lineage` | `list_lineage` (`--root-event <id> [--include events|runs|drafts|tool_calls]… [--limit N] [--cursor]`) |
| `chat append` / `chat list` | `append_message` / `list_messages` |
| `session open [<page>] [--draft <id>]\|apply\|close` | `open_session` / `apply_op` / `close_session` |
| `ingest` | `POST /ingest/upload` (HTTP endpoint) |
| `admin pack export\|import\|list\|rebase\|unsubscribe\|submit-promotion` | `export_pack` / `import_pack` / `list_packs` / `rebase_pack` / `unsubscribe_pack` / `submit_promotion` (admin-gated) |
| `admin …` | the EscurelAdmin surface |

The mapping is enforced by a **parity guard test**
(`crates/escurel-cli/tests/suite/cli_parity.rs`): every agent-role tool the
gateway advertises in `tools/list` must have a CLI command, so this table
can't silently drift as new tools land. The admin/ops *provisioning*
MCP-twins (credential/endpoint/group management, `create_sql_instance`,
`write_instance`, lane/index introspection) are deliberately CLI-less —
drive them over MCP/gRPC or the BFF.

## Notes on shape + switches

- Every command prints a JSON object to stdout — pipe to `jq`.
  `skill list` → `{ "skills": [ … ] }`; `resolve` →
  `{ "exists": …, "parsed": …, "page": … }`; `page expand` →
  `{ "page", …, "body", "blocks", "wikilinks_out", "snapshot_version" }`;
  `page blob` → `{ "blob": { "page_id", "content_type", "size",
  "bytes_base64" } }` (null blob for a non-document page).
- **stdin-body** commands: `page validate`, `page update` (markdown body),
  `event capture` (event body, unless `--body`), `chat append` (content,
  unless `--content`), `session apply` (base64 op, unless `--op`):
  ```sh
  escurel page update markdown/instances/customer/acme-corp.md < acme-corp.md
  ```
- `--params` for `query instance` is a JSON object string
  (default `{}`).
- `--page-kind` is `skill` | `instance` | `any` (default `any`);
  `--direction` is `in` | `out` | `both` (default `both`); `limit 0`
  means no limit.
- `skill export` / `skill import` speak Anthropic's `SKILL.md`: `name` is the
  skill id, `description` the description, the body the skill's
  instructions. Every other escurel key (`acl`, `schedule`, `agent`,
  `fields`, …) rides in `metadata.escurel`, and SKILL.md keys escurel does
  not use (`license`, `allowed-tools`, other `metadata`) ride back in the
  page's `skill_md:` key, so a round trip gives back the same page. The
  body's `[[…]]` links stay as written; the export appends an
  `<!-- escurel:resolve-hints -->` section listing each one for the MCP
  `resolve` tool, and the import strips exactly that section. The export
  flag is `--as skill-md` (the default; `--format` is the global output
  switch). A skill with no `description` exports its `summary` instead,
  and importing that back adds it — the one lossy direction. The pack
  importer's `layer:` stamp is dropped.
  `skill import` refuses a `name` that is not a skill id (letters, digits,
  `_`, `-`, `.`, at most 128) and writes nothing: it holds the page as a
  draft (`{ok, skill, target_page_id, draft, issues}`) against the stored
  page's `content_sha256` (`""` for a new skill), for a person to `draft
  promote`. Other files in the directory (scripts, assets) are listed in
  `extra_files` and **not uploaded** — an escurel skill is one page.
  When the bundle's `metadata.escurel` sets authority (`acl`, `visibility`,
  `owner_field`, `agent`, `autonomy`, `schedule`, `requires`, `harness`,
  `model`, `cascade`, `backend`, `promotable`, …) the output names them in
  `authority_keys` with an `authority_note`, and a warning goes to stderr:
  review those before promoting a third-party playbook. (A draft has no
  description field, so the review queue itself shows them only in the
  draft's content.) The other direction matters as much: importing over an
  **existing** skill that carries authority keys the bundle does not (a plain
  community SKILL.md over a skill with `acl.read: [finance]` or an `agent:`)
  names them in `removed_authority_keys` with a `removed_authority_note`, and
  warns on stderr — promoting that draft removes them. Anyone may import (a
  draft is a proposal), but the gateway judges the **promoter**: a draft that
  adds, removes or changes an authority key lands only for an `escurel:admin`,
  a member of an `ESCUREL_SKILL_ADMIN_GROUPS` group, or a member of the
  **stored** skill's `acl.update` groups (never the draft's
  own `acl:`). Anyone else's `draft promote` is refused with `-32003`
  `data.code: authority_keys_need_admin`, `data.keys` naming the keys, and
  nothing lands (see references/08 § Skill authority keys). A draft that
  changes only `description`, the body or other free keys promotes under the
  ordinary rule. A SKILL.md body keeps its line endings both ways.
- `skill export` never clobbers a local edit: a file that already holds
  exactly the export is left alone (listed under `unchanged`), and a file with
  different content makes the export refuse — naming it, writing nothing at
  all — unless `--force` is given. Output: `{skills, written, unchanged}`.
- `ingest --skill <id>` pins a specific `document`-backend skill and
  triggers that skill's **create-ACL** (a 403 if the caller can't create
  there); omit it to resolve the handling skill from the MIME.
- `session` commands need the gateway booted with a CRDT backend, else
  they return a JSON-RPC error explaining live mode is disabled. The raw
  base64 op is the wire contract — a browser/editor peer is the real
  driver; the CLI is for scripted open/apply/close.

## Building / running it

It's the workspace's one binary, named `escurel`:

```sh
cargo build -p escurel-cli            # produces target/debug/escurel
cargo run  -p escurel-cli -- skill list
```

Most RPC commands expect a **running gateway** (`escurel up`, or see
`references/09` for how to start `escurel-server` directly); `escurel mcp`
auto-starts `escurel-server --local` on demand when `--autostart` is enabled
(the default). The CLI also ships `escurel ui`, an interactive k9s-style
terminal browser over the same agent surface.

## When to prefer the CLI

- Non-Rust apps that want a stable, language-neutral entry point without
  embedding an HTTP/MCP client of their own.
- Scripted seeding/inspection in dev and CI (`escurel page update` in a
  loop is exactly how fixtures get in — `references/07`).
- Quick interactive poking while iterating (`references/09`).

For programmatic Rust, use `escurel-client` (`references/05`) instead of
shelling out.
