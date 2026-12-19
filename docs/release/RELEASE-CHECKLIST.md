# Release checklist (engine `vYYYY.MM.DD` + skill + VSIX)

Escurel releases are cut by pushing an **annotated** `v*` tag. `release.yml` then builds `escurel` +
`escurel-server` for linux-amd64 / windows-amd64 / macos-arm64 (smoke-tested, libduckdb bundled), the
project-memory variants (linux + windows), the VS Code VSIX, and publishes the GitHub Release with
`SHA256SUMS`. `publish-image.yml` builds `ghcr.io/datazoode/escurel:<tag>` and
`ghcr.io/datazoode/escurel-runner:<tag>` from the same tag (the server image with `REQUIRE_GDRIVE=1`: a
missing gdrive artifact on the mirror fails the release instead of dropping the extension).
**Nothing here is automatic until the tag exists: tagging and VSIX publication are an explicit owner decision.**

Versions follow `vYYYY.MM.DD` (the date of the cut; a same-day re-cut appends `.N`). Cargo and the VSIX get
the SemVer-normalised number (`2026.10.14` → `2026.10.14`; leading zeros stripped per component).

## 1. Before the tag

1. **main is green**: the `CI` workflow run of the `push` event on `main` for the commit you will tag has
   succeeded (its `fmt + clippy + test` job included) and no must-fix PR is open.
   `git fetch && git log --oneline origin/main -5`, then check it yourself before tagging:
   `GITHUB_REPOSITORY=DataZooDE/escurel scripts/release-gate.sh "$(git rev-parse origin/main)"` (read-only; it
   is the same script the release uses). The release workflow runs it as its **first** job (`gate`), before any
   build, so a red or missing result fails the release within minutes: the tag must be an ancestor of
   `origin/main`, and the main push run of exactly that commit must be green (a run still in progress is
   waited for, up to 30 minutes, then the job fails: re-run it when CI has finished). Emergency escape (loud
   warning in the log): set the repository variable `RELEASE_SKIP_CI_GATE=1`, re-run, and unset it
   afterwards. The decision logic is tested offline by `scripts/test-release-gate.sh` (runs in CI).
2. **Skill and CHANGELOG final**: `.claude/skills/escurel-platform/VERSION` and its `CHANGELOG.md` say what
   shipped; in the root `CHANGELOG.md` rename `## Unreleased — BREAKING (…)` to `## vYYYY.MM.DD — BREAKING (…)`
   (the release job fails if the CHANGELOG has no `## <tag>` section) and open a new empty `## Unreleased`.
   Merge that as a docs PR (title `docs: CHANGELOG vYYYY.MM.DD`).
3. **Dry run** the build on `main`: `gh workflow run release.yml --ref main`, then `gh run watch`. A
   `workflow_dispatch` run builds, smoke-tests and packages only (artifacts, **no Release**). All three
   platforms plus `build vsix` must be green. (`create-release` only runs on tags.)
4. **Migration runbook still true**: `docs/deploy/kind-migration.md` (stop-first upgrade, backup, rollback) and
   `scripts/migrate-kind-job.sh`.

## 2. The tag (owner go required)

The tag name must be a plain version: `vYYYY.MM.DD`, a same-day re-cut `vYYYY.MM.DD.N`, or a pre-release such
as `vYYYY.MM.DD-rc1`. `scripts/release-version.sh` (tested by `scripts/test-release-version.sh`) refuses anything
else before it reaches a shell step.

Draft the annotated tag message from the CHANGELOG section. It MUST contain the word `BREAKING` when the
section does (the release job checks it). Suggested opening paragraph for the first release after the
`kind:` cut:

> **BREAKING.** Page frontmatter `type: skill|instance` is now `kind:` (wire `page_type` → `page_kind`); existing
> tenants boot quarantined until `escurel admin migrate-kind` has run (see docs/deploy/kind-migration.md; on a
> DuckLake writer the apply publishes the lake, and a lake manifest one compatible schema version behind (9 → 10)
> is re-pinned by `escurel-server lake-upgrade` or adopted at boot). `ESCUREL_WRITE_ACL` now defaults to enforce.
> MCP `tools/list` moves `execution` to `_meta.escurel.execution`. `ESCUREL_CURSOR_KEY` must be at least 32 bytes.
> Secrets are per tenant (`ESCUREL_SECRET_<TENANT>__NAME`). MySQL is not supported (refused, not advertised).
> DuckDB is 2.0.1: every DuckDB extension must be a v2.0.1 build (`anofox_optimize` and `gdrive` are published on
> get.erpl.io under `v2.0.1/linux_amd64/`, and `duckir` comes from the DuckDB community repository). A runner's health is now ONE overwritten record
> (`report_runner_status`, 88 tools; the heartbeat default is 5 minutes; a gateway older than this release makes
> the runner fall back to heartbeat events) and `escurel admin purge-events` clears an old heartbeat backlog.

```sh
TAG=vYYYY.MM.DD
git fetch origin && git checkout --detach origin/main      # the commit that passed the dry run
scripts/release-tag.sh "$TAG"   # local only; annotated tag from the CHANGELOG section, then verifies BREAKING survived
git for-each-ref "refs/tags/$TAG" --format='%(contents)' | grep -c BREAKING     # must print >= 1 for a BREAKING section
git push origin "$TAG"          # if SSH is unavailable: git push https://github.com/DataZooDE/escurel.git "$TAG"
```

Do not build the message with a bare `git tag -a "$TAG" -m "$(sed ...)"`: git strips every line starting with `#`
(the section's markdown headings, which carry `BREAKING`) and the release job then refuses the tag
(`docs/notes/discovered/2026-10-17-git-tag-strips-markdown-headings.md`). `scripts/release-tag.sh` writes it with
`--cleanup=whitespace`; it is tested by `scripts/test-release-tag.sh` (CI).

## 3. After the tag

1. Watch both workflows: `gh run list --limit 5` (`release`, `publish-image`).
2. `gh release view "$TAG"` lists: 3 platform archives, 2 project-memory archives (linux, windows), the
   `escurel-<ver>.vsix`, and `SHA256SUMS` (`sha256sum -c SHA256SUMS` on the downloaded files).
3. Image: `docker manifest inspect ghcr.io/datazoode/escurel:$TAG` and `…/escurel-runner:$TAG`; the server image
   contains gdrive (build log has no `gdrive … WITHOUT` warning block).
4. **VSIX**: the GitHub Release carries the file. Publishing it to a marketplace (VS Marketplace / Open VSX)
   needs the owner's explicit go and a publisher token; it is not part of `release.yml`.
5. **Consumers** (each moves in the same window as the engine; see `docs/deploy/consumer-rollout.md`):
   - (State on 2026-10-18: per the hetzner lab, `dz-escurel`, `escurel-runner` and `escurel-async-runner` run escurel
     `07ca8c19cb97`, plus agent-template #359 (`fa6548854003`); `heron-escurel` was migrated on 2026-10-17 with
     `migrate-kind-job` and runs `069f63f22c2a` (the `v2026.10.17` build): apply 49.6 min, rehearsed on a copy at 67 min,
     `ESCUREL_MIGRATE_KIND_RENAME=kind=system_kind`. The lab move that proved `kind-migration.md` is
     `docs/notes/discovered/2026-10-15-lab-cutover-lessons.md`. The tag window re-pins the lab values to `:$TAG`.)
   - hetzner lab: escurel image `:$TAG` with anofox_optimize + gdrive 2.0.1 + duckir, agent-template (PR #359, writes
     `kind:` pages) in the same window, then `escurel admin migrate-kind` per tenant
     (`docs/deploy/kind-migration.md`); the lab owns its values PR (ADR-0016).
   - heron (pins agent-template), anofox-evolve (Cargo `rev` → the release commit), datazoo-ai-engineering
     (follows the checkout; push its pending commits).
6. Update the memory notes and close the release PR train.

## Known deltas and decisions

- Before cutting a tag, run `bash scripts/test-packaging.sh` and `bash scripts/test-plugin.sh` alongside `scripts/check.sh`.
- Shipped binaries and the container image carry the same optional backends: `--features s3,gcs,duckvfs`
  on top of the default features (`kreuzberg`, `gemini`). Keep the two lists in step
  (`.github/workflows/release.yml` and `Dockerfile`).
- No `libduckdb`/extension signing: extensions from the erpl mirror load unsigned
  (`ESCUREL_ALLOW_UNSIGNED_EXTENSIONS`), as today.
