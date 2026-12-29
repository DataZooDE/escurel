#!/usr/bin/env bash
# scripts/check.sh — Escurel's local gate, shared by CI and the pre-push hook.
#
#   scripts/check.sh              # the pre-push set (below)
#   scripts/check.sh fmt clippy   # named steps, in the order given
#   scripts/check.sh --list
#
# CI (.github/workflows/ci.yml, vscode.yml) calls the same
# steps, so a command changes here or nowhere. CI-only tuning (caches,
# CARGO_BUILD_JOBS, RUSTFLAGS) stays in the workflows. Offline apart from
# dependency and libduckdb downloads: the container-backed storage tests
# (live.yml) and anything that deploys are not here.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.."

# Formatting first: it is the cheapest failure and the most common one.
# The pre-push hook appends `ui` / `vscode` when the pushed commits touch
# those trees — the same path filters vscode.yml uses.
PRE_PUSH=(fmt clippy clippy-features test)
# `release` is CI's build job.
EXTRA=(ui vscode release test-store-features)

step_fmt() {
  local -a pkg_args=()
  while IFS= read -r name; do
    pkg_args+=(-p "$name")
  done < <(cargo metadata --no-deps --format-version 1 | python3 -c 'import json,sys; [print(p["name"]) for p in json.load(sys.stdin)["packages"]]')
  cargo fmt "${pkg_args[@]}" -- --check || { echo "fix with: cargo fmt" >&2; return 1; }
  python3 scripts/sync_datazoo_link_rs.py --check-manifest
}

step_clippy() {
  cargo clippy --workspace --all-targets -- -D warnings
}

# The SHIPPED feature set: s3.rs / gcs.rs are otherwise never compiled.
# No --all-targets: those backends' tests need containers (live.yml).
# graph-store, drive-store: the server's wiring of the remote store clients.
step_clippy_features() {
  cargo clippy -p escurel-server -p escurel-storage --features s3,gcs,graph-store,drive-store -- -D warnings
}

# Full-stack integration suites (e.g. `escurel-chat-bridge::teams_roundtrip`,
# ~65-70 FDs/test with no sequential leak) run up to `num_cpus` tests in
# parallel and exceed the common default soft `ulimit -Sn 1024`. Raise the
# soft limit up to 8192 when the hard limit permits.
raise_nofile_soft_limit() {
  local want=8192 soft hard target
  soft="$(ulimit -Sn)"
  hard="$(ulimit -Hn)"
  if [ "$soft" = unlimited ]; then
    return 0
  fi
  if [ "$hard" = unlimited ] || [ "$hard" -ge "$want" ]; then
    target="$want"
  else
    target="$hard"
  fi
  if [ "$soft" -lt "$target" ]; then
    ulimit -Sn "$target" 2>/dev/null || true
  fi
}

step_test() {
  raise_nofile_soft_limit
  cargo test --workspace --all-targets
}

# The server's remote store tests with the store clients compiled in: the
# `store-check` subcommand's Graph and shared-drive paths only exist under
# these features, and the mirror suites run against the same build. CI runs
# it in the shipped-features job.
step_test_store_features() {
  cargo test -p escurel-server --features graph-store,drive-store --test suite -- \
    store_check mirror_sync:: mirror_sigkill:: mirror_originals::
}

step_release() {
  cargo build --workspace --release
}

# Shared Lit UI kit (`packages/escurel-ui`): tests + bundle builds.
step_ui() {
  if [ ! -f packages/escurel-ui/package.json ]; then
    echo "note: packages/escurel-ui not present; skipping ui" >&2
    return 0
  fi
  (cd packages/escurel-ui && npm ci && npm test && npm run build)
}

# typecheck + lint + unit + component tests (`npm test`). The Playwright
# visual baselines, build and VSIX packaging stay in vscode.yml.
step_vscode() {
  if [ -f packages/escurel-ui/package.json ] && [ ! -d packages/escurel-ui/dist/esm ]; then
    (cd packages/escurel-ui && npm ci && npm run build)
  fi
  (cd editors/vscode && npm ci && npm test)
}

usage() {
  echo "usage: $0 [--list | step...]"
  echo "  pre-push (default): ${PRE_PUSH[*]}"
  echo "  also available:     ${EXTRA[*]}"
}

steps=()
case "${1:-pre-push}" in
  --list | -h | --help) usage; exit 0 ;;
esac
for arg in "${@:-pre-push}"; do
  if [ "$arg" = pre-push ]; then
    steps+=("${PRE_PUSH[@]}")
  elif declare -F "step_${arg//-/_}" >/dev/null; then
    steps+=("$arg")
  else
    echo "unknown step: $arg" >&2; usage >&2; exit 2
  fi
done

start=$SECONDS
for s in "${steps[@]}"; do
  t=$SECONDS
  echo "==> check: $s"
  "step_${s//-/_}"
  echo "<== check: $s ok ($((SECONDS - t))s)"
done
echo "check: ${#steps[@]} step(s) passed in $((SECONDS - start))s"
