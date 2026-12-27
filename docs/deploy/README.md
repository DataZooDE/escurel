# Deploying escurel

This directory holds the deployment artefacts for `escurel-server`.
The core spec under [`../spec/`](../spec/) is deployment-target-
agnostic; the files here bind it to concrete targets.

| File | What it is |
|---|---|
| [`substrate.md`](substrate.md) | The DataZoo Hetzner substrate binding (Kamal/ghcr/OpenTofu/GCP) — naming, identity, secrets, storage-as-a-pet, exposure, backup. Read this for the substrate target. |
| [`../../Dockerfile`](../../Dockerfile) | The `escurel-server` container image (build → slim runtime). Published to private ghcr by [`../../.github/workflows/publish-image.yml`](../../.github/workflows/publish-image.yml). |
| [`web-workbench.md`](web-workbench.md) | VS Code in the browser (code-server) with the Escurel extension, locked down behind a password, plus a one-command demo stack. |
| [`chat-bridge.md`](chat-bridge.md) | `escurel-chat-bridge`: answer 1:1 Microsoft Teams chats from escurel — Entra app + Azure Bot registration, the messaging endpoint, the `ESCUREL_BRIDGE_*` env. |
| [`../../deny.toml`](../../deny.toml) | `cargo-deny` config — the machine-enforced license + advisory + source gate. See [§ License + advisory audit](#license--advisory-audit-cargo-deny). |
| [`../../deploy/homebrew/escurel.rb`](../../deploy/homebrew/escurel.rb) | Homebrew formula for macOS (`arm64`) and Linux (`amd64`), including a `brew services` entry for `escurel-server --local`. |
| [`../../deploy/scoop/escurel.json`](../../deploy/scoop/escurel.json) | Windows Scoop manifest pointing at the `windows-amd64.zip` GitHub Release archive. |

> **Deployment is the DataZoo substrate (ADR-0013): Kamal on Hetzner cattle
> hosts + OpenTofu + private ghcr + a GCP backplane**, two-actor PR model. The
> per-app **Kamal deploy contract (`kamal/dz-escurel/deploy.yml`) and registry
> row (`apps/registry.yml`) live in the substrate repo**, not here — see
> [`substrate.md`](substrate.md) and the `substrate-platform` skill. The old
> Nomad jobspecs, Packer golden-image fragment, and per-app Tailscale ACL were
> removed (the HashiCorp stack is retired).

> **Two naming surfaces.** The **binary surface** keeps the project
> name: `ESCUREL_*` env vars, `escurel.toml`. The **substrate surface**
> uses the shared `dz-escurel` / `datazoo-substrate-app-<env>/dz/escurel/`
> convention so substrate tooling sees one product. See
> [`substrate.md § Naming convention`](substrate.md).

## Configuration surface

One TOML file (`${ESCUREL_CONFIG:-/etc/escurel/server.toml}`), with
`ESCUREL_<UPPER_SNAKE>` env overrides for any field (the env name is
the TOML key path upper-snake-cased: `[server] data_dir` →
`ESCUREL_SERVER_DATA_DIR`). The full table of every variable the binaries
read — generated from the code, so it cannot drift — is
[`env.md`](env.md) (`escurel-server --print-config-keys`); the TOML shape
is in [`../spec/README.md § Configuration`](../spec/README.md#configuration).
Everything below is expressed as env vars so each target is copy-paste
runnable.

### Operational endpoints (what an operator can rely on)

| endpoint | meaning |
|---|---|
| `GET /healthz` | liveness, dependency-free, always `200 OK` |
| `GET /version` | the build version (`ESCUREL_VERSION`) |
| `GET /readyz` | **503** + `{"ready":false,"components":{…}}` when the lane store, indexer, embedder or index snapshot is down. **200** + `{"ready":true,"notices":[…],"components":{…}}` otherwise; `components.embedding_provider` names the active provider (`"openai"`, `"openrouter"`, `"gemini"`, `"alibaba"`, `"openai-compatible"`, `"embeddinggemma"`, or `"zero"`). A **quarantined** tenant (legacy `type:` pages) is *ready* — the one-shot migration must be able to run against it — and says so with the notice `quarantined`, `components.quarantined: true` and the header `x-escurel-quarantined: 1`. `semantic_search_disabled` is the notice for the zero-vector embedder (`ESCUREL_EMBEDDING_PROVIDER=zero`, or `gemini` without `ESCUREL_GEMINI_API_KEY` / `GEMINI_API_KEY`, where `components.embedding_provider` reports `"zero"`). `unauthenticated_exposed` means **no OIDC issuer is configured and the listener is not loopback**: every caller who can reach the port is a tenant admin (the boot log carries the same WARN); set `ESCUREL_AUTH_OIDC_ISSUER`, or bind `127.0.0.1` behind an authenticating proxy. `pages_skipped` lists pages a boot-time index rebuild could not parse (left untouched in the lane, not served); fix or remove them and run `escurel admin rebuild`. |
| `GET /metrics` (dedicated listener, `ESCUREL_OBSERVABILITY_METRICS_LISTEN`, default `:9090`) | `escurel_up`, `escurel_requests_total`, `escurel_tool_calls`, … plus the operator gauges `escurel_tenant_quarantined{tenant}` (0 or 1), `escurel_migration_pending`, `escurel_semantic_search_enabled`, and the connector counters `escurel_egress_total{outcome}`, `escurel_write_back_total{outcome}`, `escurel_source_unavailable_total{kind}` |

> **Gate on the body, not just the status code.** A proxy or readiness probe that only looks at `/readyz`'s status
> code will route traffic to a quarantined tenant, which answers every call with `tenant_quarantined`. Either alert
> on `escurel_tenant_quarantined == 1`, or deploy stop-first with the migration before the swap (below).

### Connectors: outbound egress and secrets

REST (`openapi`) and MCP rows call out to services an *admin* registered. That outbound path is policed by the
operator, not by the tenant:

| var | default | meaning |
|---|---|---|
| `ESCUREL_EGRESS_ALLOW_LOOPBACK` | `false` | allow calls to `127.0.0.1`. **Dev/tests only — never in production** (it widens the SSRF guard). Accepts `1`/`true`/`0`/`false`; anything else fails the boot |
| `ESCUREL_EGRESS_MAX_RESPONSE_BYTES` | `4194304` | cap on one response |
| `ESCUREL_EGRESS_TIMEOUT_MS` | `10000` | total per-call timeout (clamped to 30000) |
| `ESCUREL_EGRESS_MAX_CONCURRENCY` | `8` | simultaneous calls per endpoint |
| `ESCUREL_EGRESS_RATE_PER_SEC` | `50` | calls per second per endpoint |
| `ESCUREL_EGRESS_WRITE_RETRY_BACKOFF_MS` | `500` | write-back retry backoff (test knob) |
| `ESCUREL_SECRET_<TENANT>__<NAME>` | — | a TENANT's credential, referenced as `secret_ref: gsm:<name>` or `env:ESCUREL_SECRET_<TENANT>__<NAME>` (injected from GCP Secret Manager). `<TENANT>` is the tenant id upper-cased, non-alphanumerics as `_` (`stuttgart-ai` → `STUTTGART_AI`); `<NAME>` holds no `__`, an id whose token holds `__` (`a--b`) has no env namespace, and two tenants may not share a token (`a-b` / `a_b`: refused at tenant creation). The namespace used to be global (`ESCUREL_SECRET_<NAME>`), so one tenant's admin could name another's secret |
| `ESCUREL_SECRET_ENV_ALLOW` | — | extra env var names a tenant may name as `env:NAME`: `tenant:NAME` for one tenant, a bare `NAME` for EVERY tenant (an explicit operator choice) |
| `ESCUREL_SECRET_FILE_DIRS` | `/run/secrets` | directories whose `<dir>/<tenant>/` sub-directory a tenant may name as `file:/path` (a tenant cannot read `<dir>/<other-tenant>/…`) |
| `ESCUREL_SQL_FILE_DIRS` | — | directories a `sqlite` credential's database file, and every `json_dir` / `parquet_dir` source's files, may live under (canonicalised; `..`, a symlink out and a glob reaching outside are refused). Unset refuses file databases AND directory sources. Postgres/MySQL credentials are checked like an endpoint: the connection string is parsed with libpq's grammar, only `host`, `hostaddr`, `port`, `dbname`, `user`, `password`, `sslmode`, `options`, `application_name`, `connect_timeout` are accepted (`service=`, `passfile=`, `sslrootcert=` … are refused), EVERY host/`hostaddr` must resolve to public addresses (loopback only with `ESCUREL_EGRESS_ALLOW_LOOPBACK`), and a host named by NAME is pinned to the address that was checked |
| `ESCUREL_SQL_OBJECT_PREFIXES` | — | comma-separated `s3://` / `gs://` directory prefixes allowed for `json_dir` / `parquet_dir`; unset refuses object-store directory sources. Set `s3://bucket/demo/` for sources under that directory. This authorizes paths only: DuckDB needs httpfs credentials and endpoint access. With DuckLake on the same index connection, `ESCUREL_DUCKLAKE_S3_*` / GCS secret supplies these; `ESCUREL_STORAGE_S3_*` configures the lane store, not DuckDB. Without DuckLake, configure DuckDB's credential chain separately. |
| `ESCUREL_CURSOR_KEY` | random per process | signing key of the list cursors (`next_cursor`), at least 32 bytes (`openssl rand -hex 32`); a shorter one stops the server at boot. A cursor the server did not issue (forged, edited, issued before a restart) or issued for another tenant, skill or list answers `invalid_cursor`. Set the SAME value on every replica (writer + readers) of one deployment so a client may page across them |
| `ESCUREL_SHUTDOWN_DRAIN_SECS` | `25` | how long a graceful stop (SIGTERM) waits for in-flight requests (a long write-back, an open stream) before aborting them, so a stuck request cannot hold the host past the orchestrator's kill timeout |

**SQL row connectors (Postgres / SQLite).** A `sql_view` credential is registered as a **reference**
(`register_credential {name, connector, secret_ref}`; an inline `secret` still works but is deprecated and flagged),
resolved by the same allow-list as endpoint secrets and checked against the egress policy before any connection
(a private/metadata host, an unlisted file directory, a unix socket: refused by name). **Rotation:** re-registering an existing credential NAME with a new secret does not re-point a source that is already attached: reads keep using the old connection string until the server restarts (a deleted credential is effective at once: the source answers `backend_unavailable`). Rotate by restarting the gateway (or register under a new name and rebind the skill). Network connects are bounded by `ESCUREL_SQL_CONNECT_TIMEOUT_SECS` (default 5) and a source query by `ESCUREL_ROWS_QUERY_TIMEOUT_SECS` (default 30). The image bakes the
`postgres` and `sqlite` DuckDB extensions (build-time assertion; `mysql` / `mariadb` are REFUSED (`connector_not_supported`): untested and not baked). **Write-back to a database uses the
SAME credential**, opened read-write on a short-lived connection only when a human promotes a draft: grant that
database user `UPDATE` on the writable columns of the tables you expose and nothing else. Postgres attaches carry
the server-side `statement_timeout`; watch `escurel_write_back_total{outcome}` (`dead_letter`, `conflict`).

A value that does not parse (`ESCUREL_EGRESS_TIMEOUT_MS=5s`, `…ALLOW_LOOPBACK=yes`) or a zero limit **fails the
boot** with the variable named; it is never silently ignored. Secrets live in env or mounted files, never in
pages. The authoritative table of every variable is the module doc of `crates/escurel-server/src/config.rs`.

### Upgrading across a BREAKING release

The single-writer pet means an upgrade is **stop-first**. For a release that changes the stored format (the
`type:` → `kind:` release, escurel skill 0.8.0) do it in this order, per tenant:

1. **Stop** the old container and **back up** the tenant directory (`tar -C /data -czf … tenants/<t>`).
2. Run the **migration as a one-shot job** from the new image (it ships the `escurel` CLI) *before* any traffic
   goes to it — nothing routes to a quarantined tenant, and no admin token is needed.
3. Verify (`/readyz` has no `x-escurel-quarantined`, `escurel_tenant_quarantined 0`), then start the new
   container and swap traffic.
4. Rollback = restore the tarball and run the previous image.

This release also changes **behaviour agents and integrations rely on**, so roll those out in the same window
(full list: [`CHANGELOG`](../../CHANGELOG.md), BREAKING): `resume_cursor` is gone (`next_cursor` + `has_more`),
MCP `content[0].text` is only a summary (read `structuredContent`), `autonomy: review|confirm` is enforced for
machine tokens (`held_for_review` / `review_required`), write-back drafts need a non-agent promoter
(`promote_requires_human`), and `secret_ref` is allow-listed (`ESCUREL_SECRET_ENV_ALLOW`,
`ESCUREL_SECRET_FILE_DIRS`; set them before a connector that used `env:`/`file:` references is expected to work
again). New operator knobs: `ESCUREL_SHUTDOWN_DRAIN_SECS`, the `ESCUREL_EGRESS_*` family (never enable
`ALLOW_LOOPBACK` in production). New metrics to alert on: `escurel_tenant_quarantined`,
`escurel_migration_pending`, `escurel_egress_total{outcome="refused"}`, `escurel_write_back_total{outcome="dead_letter"}`,
`escurel_source_unavailable_total`.

The full, command-verified procedure, the dry-run report, timing (the rebuild dominates: a real embedder
re-embeds the corpus) and rollback are in [`kind-migration.md`](kind-migration.md). The order for the repositories and services that depend on the engine (prepare on branches, then one stop-first window) is [`consumer-rollout.md`](consumer-rollout.md). Consumers (agents that write
pages, other repos' skill pages) must change in the same release: see the [`CHANGELOG`](../../CHANGELOG.md).

---

## Deploy targets

The same binary runs in several shapes, from a laptop up to the
substrate. Each target lists the exact `ESCUREL_*` env set and the
command.

### Target 0 — Docker Compose (generic cloud VM / bare metal)

The substrate-free container baseline: one `escurel-server` container +
a named `/data` volume, driven entirely by `ESCUREL_*` env. Works on any
Docker host — a cloud VM, bare metal, or a laptop — with no Kamal, no
GCP, no Tailscale. See [`../../deploy/compose/`](../../deploy/compose/).

```sh
cd deploy/compose
cp .env.example .env          # edit auth / embedding / ports
docker compose up -d --build
curl -fsS localhost:8080/healthz     # -> OK
./smoke.sh                            # optional: build + up + restart, exit-code gated
```

One replica, STOP-FIRST (single-writer DuckDB — no scaling, no rolling
restart). State is the `escurel-data` volume; back it up by snapshotting
the volume (stop first: DuckDB is single-writer; a restore point of the tenant is
`tar -C /data -czf … tenants/<t>` with the server stopped). The logical `tenant_export` admin tool is
refused while a tenant is quarantined — see [Upgrading across a BREAKING release](#upgrading-across-a-breaking-release).

### Target A — single binary on a laptop (local mode or manual server mode)

> **Personal / small-team laptop users:** use local multi-workspace mode (`escurel init --pack personal-kb && escurel up`) instead of hand-exporting server env vars — it manages `config.toml`, a `0600` local bearer token, `/w/<name>/mcp`, OneDrive/Google Drive sync, and clean FTS-only / hosted embeddings automatically. See [`../guides/getting-started.md`](../guides/getting-started.md) and Target D below.

To run `escurel-server` directly in **server mode** (`ESCUREL_MODE=server`) for local operator testing: Local filesystem LaneStore, no
observability backend, no auth issuer (use the test issuer or a local
OIDC stub; for a no-auth smoke run, point at a dev issuer). The model
loads from the HuggingFace cache on first start (the one target where
network egress is acceptable).

```sh
export ESCUREL_SERVER_DATA_DIR=$HOME/.local/share/escurel
export ESCUREL_SERVER_LISTEN_HTTP=127.0.0.1:8080

# Filesystem LaneStore — no S3, no spool-to-cloud.
export ESCUREL_STORAGE_BACKEND=fs

# BUILD REQUIREMENT: `embeddinggemma` (the local candle embedder) is only in a binary
# built with `cargo build --release -p escurel-server --features embeddinggemma`.
# The default build and the published image do NOT have it and refuse to boot
# with `ESCUREL_EMBEDDING_PROVIDER=embeddinggemma` ("requires the embeddinggemma
# cargo feature"); use `gemini` (needs ESCUREL_GEMINI_API_KEY) or `zero` (FTS-only)
# with those.
# A BERT-family sentence-transformer via candle; on a laptop, let it
# fetch to the HF cache under $ESCUREL_SERVER_DATA_DIR/cache/models/ on
# first start. NOTE: the candle backend is BERT-only today — it cannot
# load `google/embeddinggemma-300m` (a gemma3 model), so use a BERT
# sentence-transformer such as BAAI/bge-base-en-v1.5 (768d). EmbeddingGemma
# returns once gemma3 lands in candle-transformers (#299).
export ESCUREL_EMBEDDING_PROVIDER=embeddinggemma
export ESCUREL_EMBEDDING_MODEL=BAAI/bge-base-en-v1.5
export ESCUREL_EMBEDDING_DEVICE=cpu
export ESCUREL_EMBEDDING_DIM=768
# Optional: refuse to boot on a degraded (zero-vector) embedder instead of
# silently falling back to FTS-only retrieval.
export ESCUREL_EMBEDDER_REQUIRED=1

# Auth: point at whatever issuer you run locally. For test-issuer
# integration runs see crates/escurel-test-support (AuthMode::TestIssuer).
export ESCUREL_AUTH_OIDC_ISSUER=http://127.0.0.1:9000/
export ESCUREL_AUTH_OIDC_AUDIENCE=escurel

# No OTLP: leave ESCUREL_OBSERVABILITY_OTLP_ENDPOINT unset → tracing is
# a no-op. (Bare ESCUREL_OTLP_ENDPOINT is a deprecated alias, still
# honoured as a fallback.) Logs still go to stdout as JSON.
# Logs are always JSON on stdout (there is no log-format switch).

mkdir -p "$ESCUREL_SERVER_DATA_DIR"
escurel-server
```

Drive it with the `escurel` CLI (`ESCUREL_SERVER=http://127.0.0.1:8080`,
`ESCUREL_TOKEN=<test-token>`).

### Target B — systemd unit on a VM (FS, OTLP to local Tempo/Prometheus)

A single VM that you own. FS LaneStore on the VM's disk; traces +
metrics to a co-located OTel collector / Tempo / Prometheus. The model
is staged onto the VM once (no per-start egress).

Stage the model once, then drop the unit below at
`/etc/systemd/system/escurel.service`:

```ini
[Unit]
Description=escurel knowledge-base server
After=network-online.target
Wants=network-online.target

[Service]
Type=exec
User=escurel
Group=escurel
# All config via env; no /etc/escurel/server.toml needed (env overrides
# every field). Put the env in a root-only file.
EnvironmentFile=/etc/escurel/escurel.env
ExecStart=/usr/local/bin/escurel-server
# 12-factor / graceful SIGTERM: flush the S3 spool (n/a on fs), release
# write locks, close DuckDB cleanly.
KillSignal=SIGTERM
TimeoutStopSec=30
Restart=on-failure
RestartSec=5
# Hardening.
NoNewPrivileges=true
ProtectSystem=strict
ProtectHome=true
ReadWritePaths=/var/lib/escurel
StateDirectory=escurel

[Install]
WantedBy=multi-user.target
```

`/etc/escurel/escurel.env` (root-only, `chmod 600`):

```sh
ESCUREL_SERVER_DATA_DIR=/var/lib/escurel
ESCUREL_SERVER_LISTEN_HTTP=0.0.0.0:8080

ESCUREL_STORAGE_BACKEND=fs

# Needs a binary built with `--features embeddinggemma` (NOT the default build or the
# published image: they refuse to boot with this value). Otherwise use `gemini` or `zero`.
ESCUREL_EMBEDDING_PROVIDER=embeddinggemma
# Staged onto the VM once — absolute local path, loaded via from_local
# (no egress). Must be a BERT-family sentence-transformer (candle is
# BERT-only today; see #299) — e.g. a locally-baked BAAI/bge-base-en-v1.5.
ESCUREL_EMBEDDING_MODEL=/opt/escurel/models/bge-base-en-v1.5
ESCUREL_EMBEDDING_DEVICE=cpu
ESCUREL_EMBEDDING_DIM=768
# Air-gapped: fail closed rather than serve zero-vector retrieval.
ESCUREL_EMBEDDER_REQUIRED=1

ESCUREL_AUTH_OIDC_ISSUER=https://auth.example.com/realms/main
ESCUREL_AUTH_OIDC_AUDIENCE=escurel
ESCUREL_AUTH_TENANT_CLAIM=tenant
ESCUREL_AUTH_ADMIN_ROLE_CLAIM=roles
ESCUREL_AUTH_ADMIN_ROLE_VALUE=escurel:admin

# OTLP to a co-located collector; Prometheus scrapes :9090/metrics.
# (Bare ESCUREL_OTLP_ENDPOINT is a deprecated alias for the OTLP endpoint.)
ESCUREL_OBSERVABILITY_OTLP_ENDPOINT=http://127.0.0.1:4317
ESCUREL_OBSERVABILITY_METRICS_LISTEN=0.0.0.0:9090
# Logs are always JSON on stdout (there is no log-format switch).
```

```sh
sudo systemctl daemon-reload
sudo systemctl enable --now escurel.service
sudo systemctl status escurel.service
journalctl -u escurel.service -f      # JSON lines on stdout
```

### Target C — the DataZoo substrate (Kamal, stateful pet)

The production shape. **Not** a hand-run binary and **not** in this repo's
artefacts: escurel deploys as a Kamal app from the **substrate repo** under the
two-actor model (a PR adds `kamal/dz-escurel/deploy.yml` + an `apps/registry.yml`
row; a GitHub Action runs `kamal deploy`). The full binding — host-1 data
Volume + FsStore, STOP-FIRST deploys, Secret Manager secrets, internal exposure,
restic→GCS Volume backups, cattle-node-loss auto-rebuild — is in
[`substrate.md`](substrate.md). The image is this repo's
[`Dockerfile`](../../Dockerfile) → private ghcr.

Distinctive behaviours of this target (vs A/B):

- **Stateful pet on the host-1 Volume.** `ESCUREL_SERVER_DATA_DIR=/data` bind-
  mounts the Hetzner data Volume; DuckDB + markdown + blobs live there, single-
  writer, **STOP-FIRST** deploys (DuckDB's exclusive lock). (Hetzner Object
  Storage / `STORAGE_BACKEND=s3` is available for blob offload but not required.)
- **Secrets from GCP Secret Manager** → env at deploy (no Vault). Rotation =
  redeploy.
- **Logs → Cloud Logging, `/metrics` → Managed Prometheus** (no per-app
  collector job).
- **Cattle-node-loss → auto-rebuild.** Volume auto-reattaches to a survivor;
  escurel reconstructs `escurel.duckdb` from canonical markdown on first boot,
  no operator action (storage.md crash-recovery; substrate.md §7).
- **Backups** are the substrate's Volume backup (`backup-data.yml`, restic→GCS)
  with a verified `restore-dryrun`; escurel's `tenant_export` remains the
  logical per-tenant export.

### Target D — Desktop / Local-Mode Releases (Homebrew, Scoop, Cross-Platform Archives)

[`.github/workflows/release.yml`](../../.github/workflows/release.yml) builds self-contained desktop release archives for `linux-amd64` (`.tar.gz`), `windows-amd64` (`.zip`), and `macos-arm64` (`.tar.gz` — macOS Apple Silicon only; Intel macOS and Linux `arm64` are not prebuilt):

- **Embedded VS Code extension:** `vsix` runs before `build` and passes the built `escurel-<ver>.vsix` via `ESCUREL_EMBED_VSIX` on all three platforms so `escurel connect vscode` works offline without a separate download.
- **Bundled starter packs & DuckDB:** Every platform archive (including macOS, packed with `COPYFILE_DISABLE=1`) ships `escurel`, `escurel-server`, `escurel-runner`, `escurel-echo-harness`, and plain data directories `packs/personal-kb/` and `packs/project-memory/`. Linux and macOS archives also bundle the shared `libduckdb` (`libduckdb.so` / `libduckdb.dylib` with `@rpath` / `$ORIGIN` configured); Windows binaries link DuckDB statically (`bundled` + `json`, `parquet`, `bundled-icu`) so no `duckdb.dll` is shipped or required.
- **Gated macOS signing & notarization:** Tagged releases (`refs/tags/v*`) **fail** unless `APPLE_SIGNING_CERT_B64` and `APPLE_ID` / `APPLE_APP_PASSWORD` / `APPLE_TEAM_ID` are configured and `xcrun notarytool submit --wait` returns `Accepted`; `release.yml` signs `libduckdb.dylib`, `escurel`, and `escurel-server` with hardened runtime (`codesign --options runtime --timestamp`). Only `workflow_dispatch` dry-runs may skip signing/notarization when secrets are absent.
- **Homebrew (`macOS arm64` / `Linux amd64`):** [`deploy/homebrew/escurel.rb`](../../deploy/homebrew/escurel.rb) is the formula template (`macos-arm64` + `linux-amd64` only) installing binaries and `libduckdb` into `libexec`, starter packs into `pkgshare/packs` (symlinked into `libexec/packs`), wrapper scripts into `bin/`, and a `brew services` unit (`escurel-server --local`).
- **Scoop (`Windows amd64`):** [`deploy/scoop/escurel.json`](../../deploy/scoop/escurel.json) is the Scoop manifest template for `windows-amd64.zip` with `checkver` and `autoupdate`.
- **Rendered release manifests:** `create-release` invokes `scripts/render-package-manifests.sh` against the release `VERSION` and `SHA256SUMS` (rejecting any `0000...0` placeholders) and attaches the populated `escurel.rb` and `escurel.json` directly to the GitHub Release.

Validate the workflow, manifests, and dry-run starter-pack archive staging locally with `bash scripts/test-packaging.sh`.

## License + advisory audit (`cargo deny`)

The dependency tree is gated by [`cargo-deny`](https://embarkstudios.github.io/cargo-deny/)
against the root [`deny.toml`](../../deny.toml). The allow-list there is
the machine-enforced form of [`../spec/roadmap.md § Licenses`](../spec/roadmap.md#licenses)
("Permissive across the board. No GPL surface."). M5 re-runs this audit and
freezes the dep set.

```sh
# One-time: install the tool.
cargo install cargo-deny --locked

# Run all four checks (licenses, advisories, bans, sources).
cargo deny check

# Or scope to one section while iterating.
cargo deny check licenses
cargo deny check advisories
```

What each section enforces:

- **`licenses`** — every crate's SPDX license must be on the permissive
  allow-list (MIT / Apache-2.0 / BSD / ISC / Unicode / Zlib / MPL-2.0,
  plus the workspace's own `BUSL-1.1`). A new dep with a copyleft or
  unknown license fails here.
- **`advisories`** — checks the RustSec DB; **yanked crates are denied**.
  `unmaintained` advisories are scoped to direct workspace deps
  (`unmaintained = "workspace"`) so deep-transitive maintenance noise
  doesn't block. Four advisories are explicitly ignored with dated
  rationales in `deny.toml` (see the `[advisories].ignore` comments): the
  three `rustls-webpki 0.101.7` issues (RUSTSEC-2026-0098/0099/0104) sit on
  the legacy `rustls 0.21` feature path that escurel never compiles — the
  shipped binary uses the patched `rustls 0.23` / `webpki 0.103.13` — and
  the rsa Marvin sidechannel (RUSTSEC-2023-0071) is dev-dependency-only.
  None has an in-semver upgrade path. A *new* vuln with a fix should be
  bumped, not ignored.
- **`bans`** — duplicate versions **warn** (native deps pull in dupes);
  wildcard (`*`) version requirements **warn** today. The only wildcards in
  the tree are the workspace's own intra-workspace path deps; there are
  zero external wildcards. To flip this back to `deny` (the intended
  setting), mark each workspace member `publish = false` so
  `allow-wildcard-paths` exempts the path deps — tracked as a follow-up.
- **`sources`** — only crates.io; unknown registries and git deps are
  **denied**.

Deps are frozen via the committed `Cargo.lock` (a locked decision in
`CLAUDE.md`). Do not run a blanket `cargo update`; if the audit forces a
specific bump, change that one crate in `Cargo.toml` and `cargo update -p
<crate>` only.

## Placeholders the operator supplies (all via substrate-repo PRs)

| Placeholder | Who supplies it | Where |
|---|---|---|
| `<env>` / internal hostname (`dz-escurel.<env>.int`) | operator (substrate DNS) | `apps/registry.yml` exposure |
| image tag (`ghcr.io/datazoode/escurel:<tag>`) | this repo's `publish-image.yml` build | `apps/registry.yml` / `deploy.yml` |
| `ghcr-pull-token` | operator (Secret Manager) | substrate host pull auth |
| `/data` Volume subdir on host-1 | operator (substrate PR) | `kamal/dz-escurel/deploy.yml` `volumes:` |
| Gemini key / webhook secret / (optional) S3 keys | operator (Secret Manager) | `deploy.yml` `env.secret` |
| OIDC issuer(s) + audience | operator (substrate auth) | `deploy.yml` `env.clear` |

None of these are invented here; each resolves to a **substrate-repo PR** (a
deploy/registry change or a Secret Manager entry) — see
[`substrate.md §6`](substrate.md) dependency matrix and the `substrate-platform`
skill.
