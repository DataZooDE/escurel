# 09 — Local iteration: getting a gateway to develop against

## Three ways to get a gateway

`escurel-server` **is a binary** (`crates/escurel-server`, declared
`[[bin]]`), and running it directly is the ordinary local loop. It is
*also* still a library, consumed in-process by `escurel-test-support`; and
in production the same binary ships in the repo's container image
(`Dockerfile` → ghcr) that the substrate Kamal deploy launches
(`docs/deploy/substrate.md`).

Pick by what you are doing: **C** to have a gateway up and poke at it by
hand, **A** for the automated test loop, **B** to work against real data.

### A. In-process via `EscurelProcess` (the default, Rust)

For a Rust app, you almost never need a separately-running gateway: your
integration tests spawn one in-process (`references/06`). This is the
fastest, most hermetic loop and matches Escurel's own no-mock discipline.
Red→green:

```sh
cargo test -p <your-crate> <test_name>     # spawns escurel + your backend, asserts
```

To poke at a gateway *interactively*, prefer **C** below — it is a plain
binary now, so a throwaway `EscurelProcess::spawn` harness that parks until
Ctrl-C is no longer worth writing.

### B. Point at a deployed instance (any language)

For non-Rust apps, or to develop against real data, point your app/CLI at
a deployed `nonprod` gateway:

```sh
export ESCUREL_SERVER="http://<host>:8080"     # CLI (HTTP MCP)
export ESCUREL_TOKEN="<bearer from the real issuer>"   # references/08
# or for your app's own client: ESCUREL_ENDPOINT / your app's bearer
```

### C. Run `escurel-server` locally (any language)

The simplest way to have a real gateway on `:8080`:

```sh
cargo build -p escurel-server
ESCUREL_SERVER_DATA_DIR=/tmp/escurel-data \
ESCUREL_SERVER_LISTEN_HTTP=127.0.0.1:8080 \
ESCUREL_TENANT=default \
ESCUREL_EMBEDDING_PROVIDER=zero \
ESCUREL_SEED_DIR=examples/crm-demo \
  ./target/debug/escurel-server

# another shell
curl -s localhost:8080/healthz     # OK
escurel skill list                  # ESCUREL_SERVER defaults to :8080
```

Leaving `ESCUREL_AUTH_OIDC_ISSUER` unset runs the gateway **unauthenticated**
— no bearer needed, admin tools open. That is the point for local dev; see
`references/08` before exposing it anywhere.

Three traps worth knowing up front:

- **`ESCUREL_EMBEDDING_PROVIDER=zero` runs clean FTS-only fallback (no semantic search).**
  The vector RRF arm is skipped completely (pure BM25 lexical ranking with
  zero constant-vector pollution), and `search` surfaces
  `retrieval_mode: "fts_only"` (vs `"hybrid"` when a real embedder is active).
  Fine for a keyless first boot (`/readyz` reports `semantic_search_disabled`
  and `components.embedding_provider: "zero"`); set `gemini`
  (+ `ESCUREL_GEMINI_API_KEY` / `GEMINI_API_KEY`), `openai`
  (+ `ESCUREL_OPENAI_API_KEY` / `OPENAI_API_KEY` or `ESCUREL_EMBEDDING_OPENAI_API_KEY_FILE`,
  default `text-embedding-3-small`), `openrouter`
  (+ `ESCUREL_OPENROUTER_API_KEY` / `OPENROUTER_API_KEY` or `ESCUREL_EMBEDDING_OPENAI_API_KEY_FILE`,
  default `openai/text-embedding-3-small`), `alibaba`
  (+ `ESCUREL_EMBEDDING_OPENAI_API_KEY_FILE`, model `text-embedding-v4`),
  `openai-compatible` (+ `ESCUREL_EMBEDDING_OPENAI_BASE_URL`, `…_API_KEY_FILE`,
  `ESCUREL_EMBEDDING_MODEL`) or `embeddinggemma` the moment you care about
  search. The index records the embedding model it was built with; **a boot
  under a different provider or model re-embeds the corpus** (a full pass
  over the provider — plan for its cost) and clears local chat vectors,
  rather than mixing vectors from two models. A degraded boot (zero
  placeholder) keeps the recorded vectors. `hetzner` has no embeddings
  endpoint and is refused here, even where the runner uses it.
- **`search` scores are reciprocal-rank fusion, not similarity.** The top
  hit is ~0.0164 (= 1/(60+1)) for every query. Rank carries the signal; the
  magnitude does not. Don't threshold on it.
- **Optional storage backends are cargo features.** `--features s3` / `gcs`
  / `duckvfs` (the DuckDB-VFS backend, e.g. a `gdrive://` corpus). A plain
  `cargo build`/`cargo test` overwrites the binary with one that lacks them,
  and you find out at boot: *"ESCUREL_STORAGE_BACKEND=… requires the `…`
  cargo feature; this binary was built without it."*

### D. Multi-workspace local daemon (`ESCUREL_MODE=local` / `--local`)

For a local personal or small-team multi-workspace setup (isolating
multiple workspaces such as `personal` and `acme-team` on one machine
while keeping `escurel.duckdb` strictly in OS-local app-data directories
and out of any synced folder):

```sh
escurel init --workspace personal --provider zero --pack project-memory
escurel workspace add acme-team --pack project-memory
escurel up                 # spawns escurel-server --local --config <os-config>
escurel status
escurel doctor
escurel --workspace acme-team skill list
escurel down
```

In `ESCUREL_MODE=local` (or `escurel-server --local [--config <path>]`):
- `listen_http` defaults to `127.0.0.1:8080`, `/metrics` is disabled by
  default, `ESCUREL_FTS_REFRESH_SECS` defaults to `2`, and
  `ESCUREL_LOG_FORMAT=auto` selects `pretty` logs (override with
  `ESCUREL_LOG_FORMAT=json|pretty`).
- When `ESCUREL_AUTH_OIDC_ISSUER` is unset, requests require the `0600`
  local shared bearer token (`ESCUREL_LOCAL_TOKEN_FILE`, default
  `<data_dir>/token`).
- An exclusive advisory `<data_dir>/server.lock` prevents duplicate
  daemon starts against the same data directory.
- Named workspaces are mounted at `/w/<name>/mcp`, `/w/<name>/readyz`,
  `/w/<name>/ingest/upload`, `/w/<name>/ingest`, `/w/<name>/blob/*`, and
  `/w/<name>/ws`, with root `/mcp` aliasing `default_workspace`. Default
  `ESCUREL_MODE=server` refuses multi-workspace configs and leaves `/w/*`
  unmounted.
- `ESCUREL_MIRROR_MODE=four-eyes|peer` (or `[mirror] mode = "peer"` in
  `config.toml`, default `four-eyes`): `peer` enables ownerless multi-peer
  cloud sync (`escurel_mirror::peer::PeerMirror`, optimistic CAS without an
  exclusive remote owner marker, keeping `peer-state.json` strictly local
  and surfacing concurrent edits as `<kind>/<id>.conflict-<device>-<ts>.md`).
  `ESCUREL_MIRROR_MODE=peer` is **only** permitted when `ESCUREL_MODE=local`
  and is strictly refused at boot when `ESCUREL_MODE=server`.

## The routes (once a gateway is up)

| route | port | purpose |
|---|---|---|
| `POST /mcp` | 8080 | MCP-over-HTTP tool calls (`references/03`) |
| `/ws` | 8080 | live CRDT + presence |
| `/healthz` | 8080 | liveness (dependency-free) |
| `/readyz` | 8080 | readiness (dependencies up) |
| `/version` | 8080 | build version |
| `/metrics` | 9090 | Prometheus/OTel metrics, on a dedicated listener (`ESCUREL_OBSERVABILITY_METRICS_LISTEN`, default `0.0.0.0:9090`; never on 8080) |

Quick liveness check while iterating: `curl -s localhost:8080/healthz`.

`/metrics` worth knowing while iterating:
`escurel_writes_total{tenant,origin}` counts confirmed page writes by
origin `human` | `runner` — a write counts as `runner` when its
`update_page` `provenance` carries a `runner` or `workflow` key, else
`human`. Watch it to confirm your app's writes actually land, and stamp
provenance on your automated writers so the human/runner split stays
honest. Also there: `escurel_tool_calls`, `escurel_tool_latency_ms`,
`escurel_requests_total{route,status}`.

## The three env-var namespaces (don't mix them up)

- **SQL databases as rows** (`sql_view` + `instances: rows` over `sqlite` / `postgres`; `mysql` / `mariadb` are refused: `connector_not_supported`): the credential is a
  secret reference (per tenant: a file under `<ESCUREL_SECRET_FILE_DIRS>/<tenant>/`, or `ESCUREL_SECRET_<TENANT>__<NAME>`);
  a SQLite file and local `json_dir` / `parquet_dir` source must live under `ESCUREL_SQL_FILE_DIRS`
  (a gateway with it unset serves no local file sources; `escurel-test-support` gateways expose the temp dir).
  Remote `s3://` / `gs://` directory sources need `ESCUREL_SQL_OBJECT_PREFIXES`, for example
  `ESCUREL_SQL_OBJECT_PREFIXES=s3://bucket/demo/`. DuckDB must also have httpfs credentials and
  endpoint access: DuckLake configures them on its index connection; the storage backend's S3
  settings alone do not configure DuckDB,
  a Postgres host must be public
  unless `ESCUREL_EGRESS_ALLOW_LOOPBACK=1` (local dev only). Tests that need Postgres run a real container
  (`--features live-postgres`).
- **Outbound calls to REST / MCP sources** (`openapi` / `mcp` skills; `ESCUREL_EGRESS_*`): the gateway
  refuses plain http and any loopback / private address by default. For a LOCAL outside system (a mock,
  a service on `127.0.0.1`) start the gateway with `ESCUREL_EGRESS_ALLOW_LOOPBACK=1`; never in
  production. The same flag is the only way a group directory or Teams URL
  (`ESCUREL_AUTH_{GRAPH,GOOGLE,OKTA,TEAMS}_*_URL`) may be plain http to a local stand-in; otherwise boot
  refuses it. Tunables: `ESCUREL_EGRESS_MAX_RESPONSE_BYTES` (4 MiB), `_TIMEOUT_MS` (10 000, max 30 000),
  `_MAX_CONCURRENCY` (8), `_RATE_PER_SEC` (50, per tenant+endpoint), `_WRITE_RETRY_BACKOFF_MS` (500).
  Secrets for an endpoint are referenced (`secret_ref`), e.g. `gsm:CRM_TOKEN` reads
  `ESCUREL_SECRET_<TENANT>__CRM_TOKEN` (tenant `acme` → `ESCUREL_SECRET_ACME__CRM_TOKEN`). In Rust tests, `escurel_test_support::ConfigOverrides.egress` takes an
  `EgressPolicy` (set `allow_loopback`).
- **The VS Code demo launcher** (`editors/vscode/demo/run.sh`, `ESCUREL_DEMO_*`): a self-contained
  gateway + runner + signed-in window for a consumer to look at the workbench. `ESCUREL_DEMO_HOME`
  (one demo per home), `ESCUREL_DEMO_CDP_PORT` (screenshots), `ESCUREL_DEMO_FOCUS=0` (classic IDE look),
  `ESCUREL_DEMO_S2D=0` (skip the Source-to-Deliver stories), `ESCUREL_DEMO_CODE_ARGS` (`--disable-gpu`).
  The full table is `editors/vscode/demo/README.md`. **Naming trap:** the Evolve agent's
  `ESCUREL_OIDC_ISSUER` / `_AUDIENCE` / `_JWKS_URI` are the AGENT's verifier settings, not gateway keys
  (those are `ESCUREL_AUTH_OIDC_*`); they become `ESCUREL_EVOLVE_OIDC_*` in 0.19.0 with the old names as a
  deprecated alias for one release.
- **CLI** (`crates/escurel-cli`): `ESCUREL_SERVER` (HTTP MCP URL, default
  `http://127.0.0.1:8080`), `ESCUREL_TOKEN`.
- **Your app's client** (your choice; the example uses):
  `ESCUREL_ENDPOINT`, `ESCUREL_TOKEN` (`examples/echo-app/src/lib.rs`).
- **The server** (`docs/deploy/`, and option C above):
  `ESCUREL_SERVER_DATA_DIR`, `ESCUREL_SERVER_LISTEN_HTTP`, `ESCUREL_CONFIG`,
  `ESCUREL_TENANT`, `ESCUREL_SEED_DIR` (e.g. `examples/personal-kb` or
  `examples/crm-demo`), `ESCUREL_MCP_TOOL_PROFILE` (`full` \| `agent` \|
  `knowledge` \| `personal`), `ESCUREL_AUTH_*`,
  `ESCUREL_EMBEDDING_*`, `ESCUREL_STORAGE_*` (`_S3_*` / `_GCS_*` /
  `_DUCKVFS_*`; a `sharepoint://` root adds `_DUCKVFS_SHAREPOINT_*`, see
  `docs/deploy/sharepoint-lanes.md`), `ESCUREL_INDEX_BACKEND` + `ESCUREL_DUCKLAKE_*`. In
  production your app doesn't set these — the deployment does; locally you
  set them yourself. The authoritative list is the generated table
  `docs/deploy/env.md` (`escurel-server --print-config-keys`, from
  `crates/escurel-server/src/config_keys.rs`, the parser's own registry).

## Make your test suite fast

`EscurelProcess::spawn` with `AuthMode::TestIssuer` mints a 2048-bit RSA
keypair for the in-process OIDC issuer. Your tests build with the `dev`
profile, where dependencies are unoptimized by default — and unoptimized,
that keygen measures a **mean of 4.88s** (median 3.01s, max 9.73s). One
spawn per test makes it the most expensive thing your suite does.

Put this in your workspace's root `Cargo.toml`:

```toml
[profile.dev.package.rsa]
opt-level = 3

[profile.dev.package.num-bigint-dig]
opt-level = 3
```

That is a ~21x cut on the keygen (4.88s -> 0.23s), and it costs you a
one-off compile of two pure-computation crates well outside your own code.
In escurel's own suite it took the whole workspace from 54 to 14 CPU-minutes.
A spawn then costs ~0.31s with the test issuer, ~0.10s without it.

`cargo nextest run` schedules across test binaries rather than running them
one at a time, which is worth having locally once you have more than a
couple. Measure before you put it in CI, though: it runs each test in its
own process, so a per-process setup cost (the test issuer's keypair, for
one) is paid per *test* rather than per binary. On escurel's own 2-core CI
runner that made it slower than plain `cargo test`, and faster only on a
many-core workstation.

### A2. A verifying gateway for a non-Rust harness: `escurel-test-gateway`

A TypeScript (or any non-Rust) integration suite cannot call `EscurelProcess`. When it needs a
gateway that **checks tokens** — to run a minted-mode runner, or to prove an editor against real
auth — start the binary the test-support crate ships:

```sh
cargo build --release -p escurel-test-support --bin escurel-test-gateway
escurel-test-gateway --tenant vsx --seed path/to/seed [--subject alice]
# stdout, ONE line, then it stays up until SIGTERM:
# {"gateway_url":"http://127.0.0.1:…","issuer_url":"http://127.0.0.1:…","kid":"…",
#  "signing_key":"-----BEGIN RSA PRIVATE KEY-----…","bearer":"eyJ…","admin_bearer":"eyJ…","reviewer_bearer":"eyJ…","reviewer_admin_bearer":"eyJ…","tenant":"vsx"}
```

The seed holds `skills/*.md` and `instances/*.md` (a FLAT page id, `markdown/instances/<name>.md`) and, one level
down, `instances/<skill>/<id>.md`, which becomes the NESTED page id `markdown/instances/<skill>/<id>.md` — the
id of a row of an `instances: rows` skill and of its linked markdown.

It is the same in-process gateway and OIDC issuer the Rust suites use, so the claims cannot
drift from what the gateway expects. `--seed` is a directory of `skills/*.md` and
`instances/*.md`; each becomes `markdown/skills/<name>.md` / `markdown/instances/<name>.md`
(flat, so an instance is `<skill>__<id>.md`, as the shipped corpora lay them out). The `bearer`
is a human's (role `agent`, subject `--subject`): it can read, draft and promote. The
`admin_bearer` is the same subject with the admin role, for what only an admin may do (requeue,
pause and resume the runner). The `reviewer_bearer` is another person (`<subject>-reviewer`, same
groups; `reviewer_admin_bearer` with the admin role): nobody accepts their own proposal, so what
`bearer` drafts, `reviewer_bearer` promotes. All
expire in ten minutes like every token this issuer mints.

A demo outlasts a ten-minute token. `--bearer-file <path>` writes `{"bearer", "admin_bearer", "reviewer_bearer", "reviewer_admin_bearer"}`
there before the line is printed and replaces it (by rename; a reader never sees half a file) with
fresh ones every `--bearer-refresh-secs` (default 240), so whoever is signed in with it stays
signed in. Nothing else is written.

**Production enforcement.** The event ACL is off unless asked for: pass `--event-acl-enforce` (or set
`ESCUREL_EVENT_ACL=enforce`) to test visibility as production enforces it (`--write-acl-enforce` does the same for the
write ACL). `ESCUREL_AUTH_ROLE_TOOLS` configures the service-role gate (references/08). `--service-subject <sub>` with
`--service-group <name>`... adds a `service_bearer` for a worker identity (role `agent`, those groups) to the line and
to `--bearer-file`.

The gateway also holds a signing identity on the issuer's own key, so `mint_agent_token` works
against it (starting a skill in a terminal under a governed run needs that); a gateway without one
answers it `unsupported`.

Why a verifying gateway matters, and a verifier-less one cannot stand in for it: **only a token
can prove which run wrote something.** With no verifier the gateway has no claims at all, so a
runner's per-run token is ignored, an agent's draft carries no `run_id`, `list_lineage` shows
the event and the run but never the changeset, and promoting it never cascades. Give a
minted-mode runner `ESCUREL_RUNNER_AUTH_ISSUER=<issuer_url>`, `ESCUREL_RUNNER_AUTH_KID=<kid>`
and `ESCUREL_RUNNER_AUTH_SIGNING_KEY=<signing_key>` and leave `ESCUREL_RUNNER_TOKEN` unset.
**Chat runs require minted mode**: a chat turn is answered as the asker, with a run token only a
signing runner can mint (references/11, *Chat runs*).

## A second runner on your laptop, against a shared gateway

To take work that needs YOUR machine (a checkout, an authenticated CLI) from
a tenant whose central runner lives elsewhere (#818):

```sh
ESCUREL_RUNNER_GATEWAY_URL=https://escurel.example \
ESCUREL_RUNNER_TENANT=<tenant> \
ESCUREL_RUNNER_TOKEN=<operator-issued runner credential, see references/08> \
ESCUREL_RUNNER_ID=laptop-$USER \
ESCUREL_RUNNER_LABELS=site:home,repo:escurel \
ESCUREL_RUNNER_EXCLUSIVE=true \
ESCUREL_RUNNER_HARNESS=claude ESCUREL_RUNNER_HARNESS_ALLOW=claude,codex \
ESCUREL_RUNNER_LEDGER_PATH=$HOME/.escurel/runner-private/ledger.duckdb \
ESCUREL_RUNNER_LISTEN=127.0.0.1:8089 \
  ./target/debug/escurel-runner
escurel runtime list     # your laptop shows up: harnesses + versions, labels, online
```

Then route work to it: a skill page declares `requires: {labels:
["repo:escurel"]}` or `requires: {harness: codex}`; only a runner that
satisfies it claims it (references/11 *Several runners on one tenant*).
**Keep `ESCUREL_RUNNER_EXCLUSIVE=true` on a laptop or on-prem runner**: without
it the runner races the central one for every unconstrained event in the
inbox, which then runs on your machine under your local CLI credentials, and an
event's `provenance.requires` naming your label can steer any skill onto it.
Exclusive, it takes only work whose **skill** names one of its labels or a
harness it offers besides its default. Keep the ledger path and `ESCUREL_RUNNER_ID` stable: the ledger's
identity is what lets a restarted runner keep the leases it held, and a new
id registers a second `runtime` page while the old one reads `stale`. Two
runners on one machine need two ledgers and two listen ports. Stopping the
laptop leaves its unfinished events in the inbox once their lease lapses
(`ESCUREL_RUNNER_CLAIM_LEASE`); work only it can take waits there for it.
**Every runner needs an `escurel:runner` or `escurel:admin` credential** (a
static or file token with one of those roles, or a minting runner, whose own
token is admin): without one it logs *the runner credential needs
escurel:runner or escurel:admin to claim events* at boot and takes no inbox
work — lone or labelled, it keeps serving `/healthz` so the error is what you
see. **An out-of-cluster runner** (a laptop, an on-prem host) needs only the
narrow `escurel:runner` role and **no signing key**: it gets each run's token
from the gateway (`mint_run_token`; the gateway must have
`ESCUREL_AUTH_SIGNING_KEY`), so agent-profile skills run there too, confined
by the agent's scopes. `escurel runtime list` shows its `role`. A dev gateway without OIDC treats every caller
as admin, so any bearer works there. On a short-lived service credential, point
`ESCUREL_RUNNER_TOKEN_FILE` at a file a sidecar refreshes instead of pasting
`ESCUREL_RUNNER_TOKEN`: the runner re-reads it whenever it changes, so a
rotation needs no restart (a pasted token that expires shows only as `401`s
in the runner log and the runtime going `stale`). A harness whose CLI is not
installed shows `available: false` in `escurel runtime list` and gets no work
that `requires:` it.

### Teams chat: `escurel-chat-bridge`

A separate binary answers Microsoft Teams from escurel: 1:1 chats, and @mentions in group chats and
channel threads an admin mapped to a group (`chat-channel` pages, references/01). A Teams message
becomes a page-chat turn plus a `chat` event, and the runner's reply goes back once. Run it next to
a verifying gateway that can mint (`ESCUREL_AUTH_SIGNING_KEY`), knows how to name a Teams user
(`ESCUREL_AUTH_BRIDGE_PRINCIPAL_TEMPLATE='user:{aadObjectId}'`) and where their groups live
(`ESCUREL_AUTH_GROUP_DIRECTORIES=graph|google|okta` plus that provider's keys, `docs/deploy/env.md`;
leave it unset for a 1:1-only bot with no groups), and a minted-mode runner. The bridge holds **no signing key**: it gets each turn's token from the
gateway (`mint_user_token`) on its own `escurel:bridge` credential (references/08):

```sh
cargo build -p escurel-chat-bridge
ESCUREL_BRIDGE_GATEWAY_URL=<gateway_url> ESCUREL_BRIDGE_TENANT=<tenant> \
ESCUREL_BRIDGE_GATEWAY_TOKEN=<token with roles [escurel:bridge]> \
ESCUREL_BRIDGE_TEAMS_APP_ID=<bot app id> ESCUREL_BRIDGE_TEAMS_APP_PASSWORD=<secret> \
ESCUREL_BRIDGE_TEAMS_ALLOWED_TENANTS=<entra tenant id> ESCUREL_BRIDGE_STATE_PATH=./bridge.duckdb \
  target/debug/escurel-chat-bridge          # POST /api/messages on :3978
```

`ESCUREL_BRIDGE_GATEWAY_TOKEN_FILE` instead of the value is re-read when the file changes and on a
`401`, so a rotated credential needs no restart.

The tenant needs the chat corpus (`conversation` + `chat`), shipped as files in
`examples/chat/seed/skills/` (`escurel page update markdown/skills/<s>.md < examples/chat/seed/skills/<s>.md`
as an admin, or `ESCUREL_SEED_DIR=examples/chat/seed` on a dev gateway). A gateway outage mid-turn is
retried with capped backoff until the turn's reply deadline (arrival + `ESCUREL_BRIDGE_REPLY_TIMEOUT`),
then the person gets one timeout notice. A shared chat the gateway declines (unmapped, the sender
not in its group, the directory unreachable) gets one polite reply and no run. A real Teams tenant
needs an Entra app and an Azure Bot pointing at a public `https://…/api/messages`. A test replaces
the outside world with local HTTP stand-ins, as `crates/escurel-chat-bridge/tests/teams_roundtrip.rs`
does: Microsoft's OpenID metadata + JWKS (`ESCUREL_BRIDGE_TEAMS_OPENID_METADATA_URL`), token endpoint
(`ESCUREL_BRIDGE_TEAMS_TOKEN_URL`), members API and connector at the activity's `serviceUrl`
(`ExtraIssuer::sign` signs the channel token), and the group directories
(`escurel_test_support::DirectoryStandIn::{graph,google,okta}` with `member_of`, `down` /
`answer_with(<status>)`; the gateway's `ConfigOverrides { signing: true, bridge_mint:
Some(bridge_mint(template, vec![stand_in.config("escurel-")], cache)) }`); `RunnerProcess` starts
the runner (references/06). The deprecated self-signed bridge (`ESCUREL_BRIDGE_AUTH_*` +
`ESCUREL_BRIDGE_PRINCIPAL_TEMPLATE`, gateway `ESCUREL_AUTH_BRIDGE_ISSUER` / `_KID` / `_TENANT`)
still runs for this release, 1:1 only and without groups. Setup and the full env:
`docs/deploy/chat-bridge.md`.

## The iterate loop

1. Author/adjust seed pages (`references/07`) and your data model
   (`references/01`).
2. Write the failing test first (red), against the real gateway via
   `EscurelProcess` (`references/06`).
3. Implement the minimum to pass (green); rerun `cargo test`.
4. Poke ad-hoc with the CLI (`references/04`) when you want to *see* a
   tenant's state: `escurel skill list`, `escurel page expand <id>`,
   `escurel search "…"`.
5. Recovery when an index looks wrong: that's the operator-side `rebuild`
   tool (CLI-only ops surface), not an app concern — `references/10`.

The runner ledger now retains private skill instructions. Its Unix parent directory
must be owner-only (0700); the runner creates a missing parent privately and refuses
to capture snapshots in an existing shared directory. If migrating the old
`$HOME/.escurel/runner-ledger.duckdb` path, stop the runner and move the database and
its `.wal` together into the private directory before restarting. Do not discard
admission history or chmod a shared directory just to enable capture.
