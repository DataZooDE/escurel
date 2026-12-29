#!/usr/bin/env bash
# Automated verification for cross-platform packaging (Phase 4B):
#   1. .github/workflows/release.yml YAML validity, job graph (build needs vsix + gate),
#      ESCUREL_EMBED_VSIX wiring, starter packs on all 3 OSes, gated macOS signing/notarization,
#      and release smoke assertions.
#   2. deploy/homebrew/escurel.rb Ruby syntax + required formula structure.
#   3. deploy/scoop/escurel.json strict JSON validity + required Scoop keys.
#   4. docs/deploy/README.md desktop packaging documentation.
#   5. Real dry-run archive staging + tar.gz pack/unpack + secret-free pack check.
#
# Run: bash scripts/test-packaging.sh
set -uo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"

pass=0
fail=0
skip=0
ok()   { pass=$((pass + 1)); echo "ok: $1"; }
bad()  { fail=$((fail + 1)); echo "FAIL: $1" >&2; }
note_skip() { skip=$((skip + 1)); echo "SKIP: $1"; }

RELEASE_YML="$ROOT/.github/workflows/release.yml"
CI_YML="$ROOT/.github/workflows/ci.yml"
BREW_RB="$ROOT/deploy/homebrew/escurel.rb"
BREW_CASK="$ROOT/deploy/homebrew/Casks/escurel.rb"
SCOOP_JSON="$ROOT/deploy/scoop/escurel.json"
WINGET_YAML="$ROOT/deploy/winget/DataZoo.Escurel.yaml"
DEPLOY_DOC="$ROOT/docs/deploy/README.md"

echo "=== 0. .github/workflows/ci.yml checks ==="
if python3 - "$CI_YML" <<'PY'
import sys, yaml

path = sys.argv[1]
with open(path, encoding="utf-8") as f:
    doc = yaml.safe_load(f)

errors = []
if not isinstance(doc, dict) or "jobs" not in doc:
    sys.exit("ci.yml missing top-level jobs mapping")

jobs = doc["jobs"]
on_cfg = doc.get("on") if "on" in doc else doc.get(True, {})
if not isinstance(on_cfg, dict):
    errors.append("ci.yml missing valid `on` trigger mapping")
else:
    for trig in ("push", "pull_request"):
        if "editors/vscode/**" not in (on_cfg.get(trig, {}) or {}).get("paths-ignore", []):
            errors.append(f"ci.yml {trig}.paths-ignore must keep editors/vscode/**")

if "concurrency" not in doc:
    errors.append("ci.yml missing concurrency configuration")

# Linux ci job must run test-mcpb.mjs and packaging/pypi/tests after test-packaging.sh
ci_steps = (jobs.get("ci") or {}).get("steps", [])
ci_runs = [s.get("run") or "" for s in ci_steps]
pkg_idx = next((i for i, r in enumerate(ci_runs) if "scripts/test-packaging.sh" in r), None)
mcpb_idx = next((i for i, r in enumerate(ci_runs) if "node scripts/test-mcpb.mjs" in r), None)
pypi_idx = next((i for i, r in enumerate(ci_runs) if "packaging/pypi/tests" in r), None)
if pkg_idx is None:
    errors.append("ci job missing scripts/test-packaging.sh")
if mcpb_idx is None:
    errors.append("ci job missing node scripts/test-mcpb.mjs")
elif pkg_idx is not None and mcpb_idx <= pkg_idx:
    errors.append("ci job must run node scripts/test-mcpb.mjs after scripts/test-packaging.sh")
if pypi_idx is None:
    errors.append("ci job missing packaging/pypi/tests unittest run")
elif pkg_idx is not None and pypi_idx <= pkg_idx:
    errors.append("ci job must run packaging/pypi/tests after scripts/test-packaging.sh")

# desktop-linux job
dl = jobs.get("desktop-linux")
if not isinstance(dl, dict):
    errors.append("ci.yml missing desktop-linux job")
else:
    if dl.get("runs-on") != "ubuntu-latest":
        errors.append(f"desktop-linux must run on ubuntu-latest, got {dl.get('runs-on')!r}")
    dl_run = "\n".join(s.get("run") or "" for s in dl.get("steps", []))
    for pkg in (
        "libgtk-3-dev",
        "libwebkit2gtk-4.1-dev",
        "libayatana-appindicator3-dev",
        "librsvg2-dev",
        "patchelf",
    ):
        if pkg not in dl_run:
            errors.append(f"desktop-linux missing apt dependency {pkg!r}")
    for cmd in (
        "cargo test --manifest-path apps/escurel-desktop/Cargo.toml",
        "cargo build --manifest-path apps/escurel-desktop/Cargo.toml",
        "env -u DISPLAY -u WAYLAND_DISPLAY ./apps/escurel-desktop/target/debug/escurel-desktop",
    ):
        if cmd not in dl_run:
            errors.append(f"desktop-linux missing command {cmd!r}")

# windows-solo-smoke job
ws = jobs.get("windows-solo-smoke")
if not isinstance(ws, dict):
    errors.append("ci.yml missing windows-solo-smoke job")
else:
    if ws.get("runs-on") != "windows-latest":
        errors.append(f"windows-solo-smoke must run on windows-latest, got {ws.get('runs-on')!r}")
    ws_run = "\n".join(s.get("run") or "" for s in ws.get("steps", []))
    for cmd in (
        "node scripts/test-mcpb.mjs",
        "packaging/pypi/tests",
        "cargo test -p escurel-local",
        "cargo test -p escurel-runner-harness --lib",
        "cargo test --manifest-path apps/escurel-desktop/Cargo.toml",
    ):
        if cmd not in ws_run:
            errors.append(f"windows-solo-smoke missing command {cmd!r}")
    if "duckdb.dll" in ws_run:
        errors.append("windows-solo-smoke must not require duckdb.dll (Windows links DuckDB statically)")

if errors:
    for e in errors:
        print("ERROR:", e, file=sys.stderr)
    sys.exit(1)
PY
then
  ok "ci.yml YAML, mcpb/pypi steps, desktop-linux, and windows-solo-smoke jobs"
else
  bad "ci.yml validation failed"
fi

echo "=== 1. .github/workflows/release.yml checks ==="
if python3 - "$RELEASE_YML" <<'PY'
import sys, yaml

path = sys.argv[1]
with open(path, encoding="utf-8") as f:
    doc = yaml.safe_load(f)

errors = []
if not isinstance(doc, dict) or "jobs" not in doc:
    sys.exit("release.yml missing top-level jobs mapping")

jobs = doc["jobs"]
for name in ("gate", "vsix", "build", "create-release"):
    if name not in jobs:
        errors.append(f"missing job: {name}")

build = jobs.get("build", {})
needs = build.get("needs", [])
if isinstance(needs, str):
    needs = [needs]
if not {"gate", "vsix"}.issubset(set(needs)):
    errors.append(f"build.needs must include gate and vsix, got: {needs!r}")

steps = build.get("steps", [])
raw_text = open(path, encoding="utf-8").read()

has_download_vsix = any(
    (s.get("uses", "").startswith("actions/download-artifact") and
     (s.get("with") or {}).get("name") == "escurel-vsix")
    for s in steps
)
if not has_download_vsix:
    errors.append("build job must download escurel-vsix artifact")

has_embed_env = False
for s in steps:
    env = s.get("env") or {}
    if "ESCUREL_EMBED_VSIX" in env and "cargo build" in (s.get("run") or ""):
        has_embed_env = True
if not has_embed_env:
    errors.append("build job must pass ESCUREL_EMBED_VSIX into cargo build step")

# Starter packs must be staged inside Stage + bundle for ALL 3 OSes (no macOS skip)
stage_steps = [s for s in steps if s.get("id") == "stage"]
if not stage_steps:
    errors.append("missing stage step (id: stage)")
else:
    stage_step = stage_steps[0]
    if stage_step.get("if") is not None:
        errors.append(f"stage step must run on all 3 OSes (unexpected if: {stage_step.get('if')!r})")
    stage_run = stage_step.get("run") or ""
    for required in ("examples/personal-kb", "packs/personal-kb", "examples/project-memory", "packs/project-memory"):
        if required not in stage_run:
            errors.append(f"stage step missing {required!r}")
    if 'cp "$lib" "$STAGE/"' not in stage_run or 'RUNNER_OS" != "Windows"' not in stage_run:
        errors.append("stage step must only bundle shared libduckdb on non-Windows targets")
    if 'test ! -e "$STAGE/duckdb.dll"' not in stage_run or 'pe_imports' not in stage_run:
        errors.append("stage step must reject staged or imported duckdb.dll on Windows")

# Gated macOS codesign + notarytool
sign_steps = [
    s for s in steps
    if "codesign" in (s.get("run") or "") or "notarytool" in (s.get("run") or "")
]
if not sign_steps:
    errors.append("missing macOS codesign / notarytool step(s)")
else:
    combined_sign_run = "\n".join(s.get("run") or "" for s in sign_steps)
    for token in (
        "codesign",
        "--options runtime",
        "--timestamp",
        "libduckdb.dylib",
        "escurel-server",
        "escurel-runner",
        "xcrun notarytool submit",
        "APPLE_SIGNING_CERT_B64",
        "APPLE_ID",
    ):
        if token not in combined_sign_run:
            errors.append(f"macOS signing/notarization step missing {token!r}")
    # Ensure secrets are gated so fork/dry-run builds skip cleanly
    has_macos_guard = any("macOS" in str(s.get("if") or "") for s in sign_steps)
    if not has_macos_guard:
        errors.append("macOS signing step(s) must be guarded with runner.os == 'macOS'")
    if "Skipping" not in combined_sign_run and "skipping" not in combined_sign_run:
        errors.append("macOS signing/notarization must log a clear skip message when secrets are absent")
    if "refs/tags/v*" not in combined_sign_run:
        errors.append("macOS signing/notarization must fail on refs/tags/v* when secrets are missing")
    if "Accepted" not in combined_sign_run:
        errors.append("macOS notarization must assert Accepted status from notarytool --wait")
    if "unsigned_cli" not in combined_sign_run and "UNSIGNED_CLI" not in combined_sign_run:
        errors.append("build macOS signing step must handle explicit matrix.unsigned_cli opt-in")
    if 'if [[ "${UNSIGNED_CLI}" == "true" ]]; then' not in combined_sign_run:
        errors.append("build macOS signing step must only bypass missing cert when UNSIGNED_CLI is explicitly true")

# Gate job must fail fast on missing Apple signing secrets when signed macOS targets are enabled
gate_run = "\n".join(s.get("run") or "" for s in (jobs.get("gate") or {}).get("steps", []))
for tok in ("APPLE_SIGNING_CERT_B64", "APPLE_ID", "APPLE_APP_PASSWORD", "APPLE_TEAM_ID", "unsigned_cli"):
    if tok not in gate_run:
        errors.append(f"gate job missing fail-fast Apple secrets check token {tok!r}")

# macOS tar must disable AppleDouble metadata files
archive_steps = [s for s in steps if s.get("id") in ("archive", "archive_pm")]
if not archive_steps or not any("COPYFILE_DISABLE=1" in (s.get("run") or "") for s in archive_steps):
    errors.append("archive step must set COPYFILE_DISABLE=1 before tar")

# create-release must render and attach escurel.rb, Casks/escurel.rb, escurel.json, and DataZoo.Escurel.yaml
create_release = jobs.get("create-release", {})
cr_run = "\n".join(s.get("run") or "" for s in create_release.get("steps", []))
for required_cr in (
    "render-package-manifests.sh",
    "escurel.rb",
    "escurel.json",
    "DataZoo.Escurel.yaml",
):
    if required_cr not in cr_run:
        errors.append(f"create-release job missing {required_cr!r}")

# New Slice 6 jobs: mcpb, pypi, desktop, publish-pypi, publish-taps
for extra_job in ("mcpb", "pypi", "desktop", "publish-pypi", "publish-taps"):
    if extra_job not in jobs:
        errors.append(f"missing job: {extra_job}")

# Multi-arch build matrix: linux-amd64, linux-arm64, windows-amd64, macos-arm64 (Intel Macs excluded)
build_matrix = ((build.get("strategy") or {}).get("matrix") or {}).get("include") or []
build_targets = {row.get("target_name"): row for row in build_matrix}
for expected_target, expected_os in (
    ("linux-amd64", "ubuntu-latest"),
    ("linux-arm64", "ubuntu-24.04-arm"),
    ("windows-amd64", "windows-latest"),
    ("macos-arm64", "macos-latest"),
):
    row = build_targets.get(expected_target)
    if not row:
        errors.append(f"build matrix missing target {expected_target!r}")
    elif row.get("os") != expected_os:
        errors.append(f"build matrix {expected_target!r} expected os={expected_os!r}, got {row.get('os')!r}")
if build_targets.get("macos-arm64", {}).get("unsigned_cli") is not True:
    errors.append("build matrix macos-arm64 (Variant A) must explicitly set unsigned_cli: true")
if "macos-amd64" in build_targets or any(r.get("os") == "macos-15-intel" for r in build_matrix):
    errors.append("build matrix must not include macos-amd64 / macos-15-intel")

if "publish-taps" in jobs:
    pt = jobs["publish-taps"]
    pt_needs = pt.get("needs", [])
    if isinstance(pt_needs, str):
        pt_needs = [pt_needs]
    if "create-release" not in pt_needs:
        errors.append(f"publish-taps.needs must include 'create-release', got: {pt_needs!r}")
    if "secrets." in str(pt.get("if") or ""):
        errors.append("publish-taps job-level `if` must not reference secrets directly (use step env gate)")
    pt_if = str(pt.get("if") or "")
    for pre in ("-rc", "-alpha", "-beta"):
        if pre not in pt_if or "!" not in pt_if:
            errors.append(f"publish-taps job-level `if` must exclude pre-release tags containing {pre!r}")
    pt_text = str(pt)
    for tok in (
        "TAP_PUBLISH_TOKEN",
        "DataZooDE/homebrew-tap",
        "Formula/escurel.rb",
        "Casks/escurel.rb",
        "DataZooDE/scoop-bucket",
        "bucket/escurel.json",
    ):
        if tok not in pt_text:
            errors.append(f"publish-taps job missing {tok!r}")

if "mcpb" in jobs:
    mcpb_run = "\n".join(s.get("run") or "" for s in jobs["mcpb"].get("steps", []))
    for tok in ("build-mcpb.sh --version", "--out-dir dist-mcpb", "test-mcpb.mjs"):
        if tok not in mcpb_run:
            errors.append(f"mcpb job missing {tok!r}")

if "pypi" in jobs:
    pypi_steps = jobs["pypi"].get("steps", [])
    pypi_run = "\n".join(s.get("run") or "" for s in pypi_steps)
    for tok in ("packaging/pypi/tests", "packaging/pypi", "re.fullmatch"):
        if tok not in pypi_run:
            errors.append(f"pypi job missing {tok!r}")
    if any("gh-action-pypi-publish" in str(s.get("uses") or "") for s in pypi_steps):
        errors.append("pypi job must NOT publish before create-release; use publish-pypi job")

if "publish-pypi" in jobs:
    pp = jobs["publish-pypi"]
    pp_needs = pp.get("needs", [])
    if isinstance(pp_needs, str):
        pp_needs = [pp_needs]
    if "create-release" not in pp_needs:
        errors.append(f"publish-pypi.needs must include 'create-release', got: {pp_needs!r}")
    if not any("gh-action-pypi-publish" in str(s.get("uses") or "") for s in pp.get("steps", [])):
        errors.append("publish-pypi job missing pypa/gh-action-pypi-publish step")

if "desktop" in jobs:
    desktop_job = jobs["desktop"]
    desktop_matrix = ((desktop_job.get("strategy") or {}).get("matrix") or {}).get("include") or []
    desktop_targets = {row.get("target_name"): row for row in desktop_matrix}
    for expected_target, expected_os in (
        ("linux-amd64", "ubuntu-latest"),
        ("windows-amd64", "windows-latest"),
    ):
        row = desktop_targets.get(expected_target)
        if not row:
            errors.append(f"desktop matrix missing target {expected_target!r}")
        elif row.get("os") != expected_os:
            errors.append(f"desktop matrix {expected_target!r} expected os={expected_os!r}, got {row.get('os')!r}")
    if "macos-amd64" in desktop_targets or "macos-arm64" in desktop_targets or any(str(r.get("os", "")).startswith("macos-") for r in desktop_matrix):
        errors.append("desktop matrix (Variant A) must omit macOS Desktop DMG until Apple signing secrets are configured")
    desktop_steps = desktop_job.get("steps", [])
    desktop_run = "\n".join(s.get("run") or "" for s in desktop_steps)
    if "APPLE_SIGNING_CERT_B64 secret is required for tagged releases" not in desktop_run or "UNSIGNED_CLI" in desktop_run:
        errors.append("desktop macOS signing step must stay strictly required for tagged releases")
    if "scripts/release-msi-version.sh" not in desktop_run or '("wix", {})["version"]' not in desktop_run:
        errors.append("desktop version injection must derive bundle.windows.wix.version via scripts/release-msi-version.sh")
    if "cp -R packs " in desktop_run or "examples/personal-kb" not in desktop_run or "examples/project-memory" not in desktop_run:
        errors.append("desktop_smoke_only must stage packs from examples/personal-kb and examples/project-memory")
    on_block = doc.get("on") if "on" in doc else doc.get(True, {})
    wd_inputs = ((on_block or {}).get("workflow_dispatch") or {}).get("inputs") or {}
    if "dry_run_version" not in wd_inputs or "desktop_smoke_only" not in wd_inputs:
        errors.append("release.yml workflow_dispatch must expose dry_run_version and desktop_smoke_only inputs")
    has_dl_cli = any(
        (s.get("uses", "").startswith("actions/download-artifact") and
         "escurel-" in str((s.get("with") or {}).get("name") or ""))
        for s in desktop_steps
    )
    if not has_dl_cli:
        errors.append("desktop job must download the matching build artifact from `build`")
    if 'DMG="dist-desktop/escurel-${VERSION}-macos-arm64.dmg"' in desktop_run:
        errors.append("desktop job must not hardcode macos-arm64.dmg; use ${TARGET_NAME}.dmg")
    if "${TARGET_NAME}.dmg" not in desktop_run:
        errors.append("desktop job must name macOS DMG with ${TARGET_NAME}.dmg")
    for tok in (
        "apps/escurel-desktop",
        "escurel-server",
        "escurel-runner",
        "ci-sidecars/escurel-runner",
        "packs",
        ".dmg",
        ".AppImage",
        ".deb",
        ".msi",
        "Escurel.app/Contents/Helpers",
        "hdiutil create",
    ):
        if tok not in desktop_run:
            errors.append(f"desktop job missing {tok!r}")
    if 'cp "$SRC/duckdb.dll"' in desktop_run:
        errors.append("desktop job must not copy duckdb.dll into Windows sidecars (static link)")
    if 'test ! -e "$SRC/duckdb.dll"' not in desktop_run:
        errors.append("desktop job must assert Windows CLI archive omits duckdb.dll")

# vsix job must install and build packages/escurel-ui before editors/vscode builds
vsix_steps = (jobs.get("vsix") or {}).get("steps", [])
ui_build_idx = next(
    (
        i for i, s in enumerate(vsix_steps)
        if s.get("working-directory") == "packages/escurel-ui"
        and "npm ci" in (s.get("run") or "")
        and "npm run build" in (s.get("run") or "")
    ),
    None,
)
vscode_build_idx = next(
    (
        i for i, s in enumerate(vsix_steps)
        if (s.get("working-directory") or "editors/vscode") == "editors/vscode"
        and "npm run build" in (s.get("run") or "")
    ),
    None,
)
if ui_build_idx is None:
    errors.append("vsix job must run npm ci and npm run build in packages/escurel-ui")
elif vscode_build_idx is None or ui_build_idx >= vscode_build_idx:
    errors.append("vsix job must build packages/escurel-ui before editors/vscode runs npm run build")

if "create-release" in jobs:
    cr_needs = jobs["create-release"].get("needs", [])
    if isinstance(cr_needs, str):
        cr_needs = [cr_needs]
    for dep in ("build", "vsix", "mcpb", "pypi", "desktop"):
        if dep not in cr_needs:
            errors.append(f"create-release.needs missing {dep!r}")
    for ext_glob in ("*.mcpb", "*.dmg", "*.AppImage", "*.deb", "*.msi", "*.whl"):
        if ext_glob not in cr_run:
            errors.append(f"create-release missing asset glob {ext_glob!r}")

# Smoke-test assertions for starter pack + embedded VSIX CLI check
smoke_steps = [s for s in steps if "Smoke test" in (s.get("name") or "") and "project-memory" not in (s.get("name") or "")]
if not smoke_steps:
    errors.append("missing primary Smoke test step")
else:
    smoke_run = "\n".join(s.get("run") or "" for s in smoke_steps)
    if "packs/personal-kb/skills/document.md" not in smoke_run:
        errors.append("smoke test must verify packs/personal-kb/skills/document.md in staged archive")
    if "connect vscode --dry-run" not in smoke_run:
        errors.append("smoke test must verify `escurel connect vscode --dry-run` on staged binary")

if errors:
    for e in errors:
        print("ERROR:", e, file=sys.stderr)
    sys.exit(1)
PY
then
  ok "release.yml YAML, job graph, VSIX embed, starter packs, macOS signing, and smoke checks"
else
  bad "release.yml validation failed"
fi

echo "=== 2. deploy/homebrew/escurel.rb checks ==="
if [ -f "$BREW_RB" ]; then
  ok "deploy/homebrew/escurel.rb exists"
  if command -v ruby >/dev/null 2>&1; then
    if ruby -c "$BREW_RB" >/dev/null 2>&1; then
      ok "ruby -c deploy/homebrew/escurel.rb"
    else
      bad "ruby -c failed on deploy/homebrew/escurel.rb"
    fi
  else
    note_skip "ruby not installed (skipped ruby -c)"
  fi

  if python3 - "$BREW_RB" <<'PY'
import sys
txt = open(sys.argv[1], encoding="utf-8").read()
required = [
    "class Escurel < Formula",
    "service do",
    'opt_bin/"escurel-server"',
    '"--local"',
    "keep_alive true",
    "log_path",
    "macos-arm64",
    "macos-amd64",
    "linux-amd64",
    "linux-arm64",
    "libduckdb",
    "packs",
    "libexec",
    "pkgshare",
    "arm64",
]
missing = [r for r in required if r not in txt]
if missing:
    print("Missing in Homebrew formula:", missing, file=sys.stderr)
    sys.exit(1)
caveats_block = txt.split("def caveats", 1)[1] if "def caveats" in txt else ""
if "arm64" not in caveats_block:
    print("Homebrew caveats must clearly document macOS arm64 target", file=sys.stderr)
    sys.exit(1)
for tok in ("~/Escurel/personal/", "escurel doctor"):
    if tok not in caveats_block:
        print(f"Homebrew formula caveats missing {tok!r}", file=sys.stderr)
        sys.exit(1)
PY
  then
    ok "deploy/homebrew/escurel.rb structure (service, macos-arm64/amd64, linux-amd64/arm64, libduckdb, packs, caveats)"
  else
    bad "deploy/homebrew/escurel.rb missing required structure"
  fi
else
  bad "deploy/homebrew/escurel.rb missing"
fi

echo "=== 2b. deploy/homebrew/Casks/escurel.rb checks ==="
if [ -f "$BREW_CASK" ]; then
  ok "deploy/homebrew/Casks/escurel.rb exists"
  if command -v ruby >/dev/null 2>&1; then
    if ruby -c "$BREW_CASK" >/dev/null 2>&1; then
      ok "ruby -c deploy/homebrew/Casks/escurel.rb"
    else
      bad "ruby -c failed on deploy/homebrew/Casks/escurel.rb"
    fi
  else
    note_skip "ruby not installed (skipped ruby -c on cask)"
  fi

  if python3 - "$BREW_CASK" <<'PY'
import sys
txt = open(sys.argv[1], encoding="utf-8").read()
required = [
    'cask "escurel"',
    'arch arm: "arm64", intel: "amd64"',
    "arm:",
    "intel:",
    "macos-#{arch}.dmg",
    'app "Escurel.app"',
    "binary ",
    "Contents/Helpers/escurel",
    "Contents/Helpers/escurel-server",
    "Contents/Helpers/escurel-runner",
    "~/Escurel/personal/",
    "escurel doctor",
]
missing = [r for r in required if r not in txt]
if missing:
    print("Missing in Homebrew cask:", missing, file=sys.stderr)
    sys.exit(1)
PY
  then
    ok "deploy/homebrew/Casks/escurel.rb structure (multi-arch arm64/amd64 .dmg, Escurel.app, binaries, caveats)"
  else
    bad "deploy/homebrew/Casks/escurel.rb missing required structure"
  fi
else
  bad "deploy/homebrew/Casks/escurel.rb missing"
fi

echo "=== 3. deploy/scoop/escurel.json checks ==="
if [ -f "$SCOOP_JSON" ]; then
  ok "deploy/scoop/escurel.json exists"
  if python3 - "$SCOOP_JSON" <<'PY'
import json, sys
with open(sys.argv[1], encoding="utf-8") as f:
    data = json.load(f)

errors = []
for k in ("version", "architecture", "bin", "autoupdate", "checkver"):
    if k not in data:
        errors.append(f"missing top-level key: {k}")

arch64 = (data.get("architecture") or {}).get("64bit") or {}
if not arch64.get("url", "").endswith("windows-amd64.zip"):
    errors.append(f"architecture.64bit.url must end with windows-amd64.zip, got {arch64.get('url')!r}")

bins = data.get("bin") or []
for b in ("escurel.exe", "escurel-server.exe"):
    if b not in bins:
        errors.append(f"bin missing {b!r}")

auto64 = ((data.get("autoupdate") or {}).get("architecture") or {}).get("64bit") or {}
if "windows-amd64.zip" not in auto64.get("url", ""):
    errors.append("autoupdate.architecture.64bit.url must reference windows-amd64.zip")

notes = "\n".join(data.get("notes") or [])
for tok in ("~/Escurel/personal/", "escurel doctor"):
    if tok not in notes:
        errors.append(f"notes missing {tok!r}")

if errors:
    for e in errors:
        print("ERROR:", e, file=sys.stderr)
    sys.exit(1)
PY
  then
    ok "deploy/scoop/escurel.json strict JSON, Scoop schema keys, and updated notes"
  else
    bad "deploy/scoop/escurel.json validation failed"
  fi
else
  bad "deploy/scoop/escurel.json missing"
fi

echo "=== 3b. deploy/winget/DataZoo.Escurel.yaml checks ==="
if [ -f "$WINGET_YAML" ]; then
  ok "deploy/winget/DataZoo.Escurel.yaml exists"
  if python3 - "$WINGET_YAML" <<'PY'
import sys, yaml
with open(sys.argv[1], encoding="utf-8") as f:
    data = yaml.safe_load(f)

errors = []
if data.get("PackageIdentifier") != "DataZoo.Escurel":
    errors.append(f"unexpected PackageIdentifier: {data.get('PackageIdentifier')!r}")
for k in ("PackageVersion", "PackageName", "Publisher", "License", "ShortDescription", "Installers", "ManifestType", "ManifestVersion"):
    if k not in data:
        errors.append(f"missing key: {k}")

installers = data.get("Installers") or []
if not installers:
    errors.append("Installers must be non-empty")
else:
    inst = installers[0]
    url = inst.get("InstallerUrl", "")
    if not url.endswith("windows-amd64.msi"):
        errors.append(f"InstallerUrl must end with windows-amd64.msi, got {url!r}")
    if inst.get("Architecture") != "x64":
        errors.append(f"expected Architecture x64, got {inst.get('Architecture')!r}")
    if "InstallerSha256" not in inst:
        errors.append("missing InstallerSha256")

notes = data.get("InstallationNotes") or ""
for tok in ("~/Escurel/personal/", "escurel doctor"):
    if tok not in notes:
        errors.append(f"InstallationNotes missing {tok!r}")

if errors:
    for e in errors:
        print("ERROR:", e, file=sys.stderr)
    sys.exit(1)
PY
  then
    ok "deploy/winget/DataZoo.Escurel.yaml valid WinGet manifest template"
  else
    bad "deploy/winget/DataZoo.Escurel.yaml validation failed"
  fi
else
  bad "deploy/winget/DataZoo.Escurel.yaml missing"
fi

echo "=== 4. docs/deploy/README.md checks ==="
if python3 - "$DEPLOY_DOC" <<'PY'
import sys
txt = open(sys.argv[1], encoding="utf-8").read()
for token in (
    "deploy/homebrew/escurel.rb",
    "deploy/scoop/escurel.json",
    "packs/personal-kb",
    "ESCUREL_EMBED_VSIX",
    "scripts/render-package-manifests.sh",
    "macos-arm64",
):
    if token not in txt:
        print(f"docs/deploy/README.md missing {token!r}", file=sys.stderr)
        sys.exit(1)
PY
then
  ok "docs/deploy/README.md documents Homebrew, Scoop, and desktop release archives"
else
  bad "docs/deploy/README.md missing desktop packaging documentation"
fi

echo "=== 5. Dry-run archive staging & secret-free starter pack check ==="
TMP_STAGE="$(mktemp -d)"
trap 'rm -rf "$TMP_STAGE"' EXIT

STAGE_NAME="escurel-0.0.0-dev-linux-amd64"
STAGE_DIR="$TMP_STAGE/$STAGE_NAME"
mkdir -p "$STAGE_DIR/packs"
cp -R "$ROOT/examples/personal-kb" "$STAGE_DIR/packs/personal-kb"
cp -R "$ROOT/examples/project-memory" "$STAGE_DIR/packs/project-memory"

tar -C "$TMP_STAGE" -czf "$TMP_STAGE/${STAGE_NAME}.tar.gz" "$STAGE_NAME"
mkdir -p "$TMP_STAGE/unpacked"
tar -C "$TMP_STAGE/unpacked" -xzf "$TMP_STAGE/${STAGE_NAME}.tar.gz"

UNPACKED="$TMP_STAGE/unpacked/$STAGE_NAME"
for rel in \
  "packs/personal-kb/README.md" \
  "packs/personal-kb/skills/document.md" \
  "packs/personal-kb/skills/note.md" \
  "packs/personal-kb/skills/project.md" \
  "packs/personal-kb/skills/decision.md" \
  "packs/personal-kb/skills/person.md" \
  "packs/project-memory/README.md" \
  "packs/project-memory/skills/project.md"; do
  if [ -f "$UNPACKED/$rel" ]; then
    ok "unpacked archive contains $rel"
  else
    bad "unpacked archive missing $rel"
  fi
done

if python3 - "$UNPACKED/packs" <<'PY'
import os, re, sys

packs_dir = sys.argv[1]
bad_names = {".env", "token", "secrets.toml"}
secret_re = re.compile(r"(BEGIN [A-Z ]*PRIVATE KEY|AIza[0-9A-Za-z_-]{20,}|sk-[0-9A-Za-z]{20,}|ghp_[0-9A-Za-z]{20,})")

for root, dirs, files in os.walk(packs_dir):
    for d in dirs:
        p = os.path.join(root, d)
        if os.path.islink(p):
            sys.exit(f"unexpected symlink dir in packs: {p}")
    for fn in files:
        p = os.path.join(root, fn)
        if os.path.islink(p):
            sys.exit(f"unexpected symlink file in packs: {p}")
        if fn in bad_names or fn.endswith(".duckdb") or fn.endswith(".wal"):
            sys.exit(f"forbidden file in packs: {p}")
        data = open(p, encoding="utf-8", errors="replace").read()
        if secret_re.search(data):
            sys.exit(f"secret-like pattern found in {p}")
PY
then
  ok "staged starter packs are symlink-free, DB-free, and secret-free"
else
  bad "staged starter pack hygiene check failed"
fi

echo "=== 6. End-to-end package manifest rendering (zero-placeholder rejection) ==="
RENDER_SCRIPT="$ROOT/scripts/render-package-manifests.sh"
if [ ! -x "$RENDER_SCRIPT" ]; then
  bad "scripts/render-package-manifests.sh missing or not executable"
else
  ok "scripts/render-package-manifests.sh exists and is executable"
  MANIFEST_OUT="$TMP_STAGE/manifests"
  VER="2026.12.19"
  MAC_ARCHIVE="$TMP_STAGE/escurel-${VER}-macos-arm64.tar.gz"
  LIN_ARCHIVE="$TMP_STAGE/escurel-${VER}-linux-amd64.tar.gz"
  WIN_ARCHIVE="$TMP_STAGE/escurel-${VER}-windows-amd64.zip"
  DMG_ARCHIVE="$TMP_STAGE/escurel-${VER}-macos-arm64.dmg"
  MSI_ARCHIVE="$TMP_STAGE/escurel-${VER}-windows-amd64.msi"
  cp "$TMP_STAGE/${STAGE_NAME}.tar.gz" "$MAC_ARCHIVE"
  cp "$TMP_STAGE/${STAGE_NAME}.tar.gz" "$LIN_ARCHIVE"
  printf 'fake-zip-bytes' > "$WIN_ARCHIVE"
  printf 'fake-dmg-bytes' > "$DMG_ARCHIVE"
  printf 'fake-msi-bytes' > "$MSI_ARCHIVE"
  (
    cd "$TMP_STAGE"
    sha256sum \
      "escurel-${VER}-macos-arm64.tar.gz" \
      "escurel-${VER}-linux-amd64.tar.gz" \
      "escurel-${VER}-windows-amd64.zip" \
      "escurel-${VER}-macos-arm64.dmg" \
      "escurel-${VER}-windows-amd64.msi" > SHA256SUMS
  )
  if bash "$RENDER_SCRIPT" --version "$VER" --checksums "$TMP_STAGE/SHA256SUMS" --out-dir "$MANIFEST_OUT"; then
    ok "render-package-manifests.sh generated formula, cask, scoop, and winget manifests"
    if python3 - "$MANIFEST_OUT/escurel.rb" "$MANIFEST_OUT/Casks/escurel.rb" "$MANIFEST_OUT/escurel.json" "$MANIFEST_OUT/DataZoo.Escurel.yaml" "$TMP_STAGE/SHA256SUMS" "$VER" <<'PY'
import json, re, sys, yaml

rb_path, cask_path, json_path, wg_path, sums_path, ver = sys.argv[1:7]
rb = open(rb_path, encoding="utf-8").read()
cask = open(cask_path, encoding="utf-8").read()
sc_raw = open(json_path, encoding="utf-8").read()
sc = json.loads(sc_raw)
wg_raw = open(wg_path, encoding="utf-8").read()
wg = yaml.safe_load(wg_raw)

zero_hash = "0" * 64
for label, raw in (
    ("escurel.rb", rb),
    ("Casks/escurel.rb", cask),
    ("escurel.json", sc_raw),
    ("DataZoo.Escurel.yaml", wg_raw),
):
    if zero_hash in raw:
        sys.exit(f"generated {label} still contains 0000...0 placeholder")

sums = {}
for line in open(sums_path, encoding="utf-8"):
    digest, name = line.strip().split(None, 1)
    sums[name] = digest

mac_sha = sums[f"escurel-{ver}-macos-arm64.tar.gz"]
lin_sha = sums[f"escurel-{ver}-linux-amd64.tar.gz"]
win_sha = sums[f"escurel-{ver}-windows-amd64.zip"]
dmg_sha = sums[f"escurel-{ver}-macos-arm64.dmg"]
msi_sha = sums[f"escurel-{ver}-windows-amd64.msi"]

if f'version "{ver}"' not in rb:
    sys.exit("generated escurel.rb missing version")
if mac_sha not in rb or lin_sha not in rb:
    sys.exit("generated escurel.rb missing real platform SHA-256")
if f'version "{ver}"' not in cask:
    sys.exit("generated Casks/escurel.rb missing version")
if dmg_sha not in cask:
    sys.exit("generated Casks/escurel.rb missing real DMG SHA-256")
if sc.get("version") != ver:
    sys.exit(f"generated escurel.json version mismatch: {sc.get('version')!r}")
if sc["architecture"]["64bit"]["hash"] != win_sha:
    sys.exit("generated escurel.json hash mismatch")
if not re.fullmatch(r"[0-9a-f]{64}", sc["architecture"]["64bit"]["hash"]):
    sys.exit("generated escurel.json hash is not valid sha256")
if wg.get("PackageVersion") != ver:
    sys.exit(f"generated DataZoo.Escurel.yaml version mismatch: {wg.get('PackageVersion')!r}")
if wg["Installers"][0]["InstallerUrl"] != f"https://github.com/DataZooDE/escurel/releases/download/v{ver}/escurel-{ver}-windows-amd64.msi":
    sys.exit("generated DataZoo.Escurel.yaml InstallerUrl mismatch")
if wg["Installers"][0]["InstallerSha256"].lower() != msi_sha:
    sys.exit("generated DataZoo.Escurel.yaml InstallerSha256 mismatch")
PY
    then
      ok "generated manifests (formula, cask, scoop, winget) contain real SHA-256 hashes and zero 0000...0 placeholders"
    else
      bad "generated manifests failed real SHA-256 / zero-placeholder validation"
    fi

    if command -v ruby >/dev/null 2>&1; then
      if ruby -c "$MANIFEST_OUT/escurel.rb" >/dev/null 2>&1 && ruby -c "$MANIFEST_OUT/Casks/escurel.rb" >/dev/null 2>&1; then
        ok "ruby -c generated escurel.rb and Casks/escurel.rb"
      else
        bad "ruby -c failed on generated formula or cask"
      fi
    else
      note_skip "ruby not installed (skipped ruby -c on generated escurel.rb)"
    fi
  else
    bad "render-package-manifests.sh failed on valid SHA256SUMS"
  fi

  # Also prove render-package-manifests.sh renders a FULL 5-target (8-asset) SHA256SUMS.
  FULL_MANIFEST_OUT="$TMP_STAGE/full_manifests"
  MAC_AMD64_ARCHIVE="$TMP_STAGE/escurel-${VER}-macos-amd64.tar.gz"
  LIN_ARM64_ARCHIVE="$TMP_STAGE/escurel-${VER}-linux-arm64.tar.gz"
  DMG_AMD64_ARCHIVE="$TMP_STAGE/escurel-${VER}-macos-amd64.dmg"
  cp "$TMP_STAGE/${STAGE_NAME}.tar.gz" "$MAC_AMD64_ARCHIVE"
  cp "$TMP_STAGE/${STAGE_NAME}.tar.gz" "$LIN_ARM64_ARCHIVE"
  printf 'fake-intel-dmg-bytes' > "$DMG_AMD64_ARCHIVE"
  (
    cd "$TMP_STAGE"
    sha256sum \
      "escurel-${VER}-macos-arm64.tar.gz" \
      "escurel-${VER}-macos-amd64.tar.gz" \
      "escurel-${VER}-linux-amd64.tar.gz" \
      "escurel-${VER}-linux-arm64.tar.gz" \
      "escurel-${VER}-windows-amd64.zip" \
      "escurel-${VER}-macos-arm64.dmg" \
      "escurel-${VER}-macos-amd64.dmg" \
      "escurel-${VER}-windows-amd64.msi" > FULL_SHA256SUMS
  )
  if bash "$RENDER_SCRIPT" --version "$VER" --checksums "$TMP_STAGE/FULL_SHA256SUMS" --out-dir "$FULL_MANIFEST_OUT"; then
    ok "render-package-manifests.sh generated full 5-target manifests"
    if python3 - "$FULL_MANIFEST_OUT/escurel.rb" "$FULL_MANIFEST_OUT/Casks/escurel.rb" "$TMP_STAGE/FULL_SHA256SUMS" "$VER" <<'PY'
import sys

rb_path, cask_path, sums_path, ver = sys.argv[1:5]
rb = open(rb_path, encoding="utf-8").read()
cask = open(cask_path, encoding="utf-8").read()
zero_hash = "0" * 64
if zero_hash in rb or zero_hash in cask:
    sys.exit("full rendered formula/cask still contains 0000...0 placeholder")

sums = {}
for line in open(sums_path, encoding="utf-8"):
    digest, name = line.strip().split(None, 1)
    sums[name] = digest

for asset in (
    f"escurel-{ver}-macos-arm64.tar.gz",
    f"escurel-{ver}-macos-amd64.tar.gz",
    f"escurel-{ver}-linux-amd64.tar.gz",
    f"escurel-{ver}-linux-arm64.tar.gz",
):
    if sums[asset] not in rb:
        sys.exit(f"full formula missing sha256 for {asset}")
    if asset.replace(f"escurel-{ver}-", "") not in rb:
        sys.exit(f"full formula missing asset {asset}")

for arch_key, asset in (
    ("arm:", f"escurel-{ver}-macos-arm64.dmg"),
    ("intel:", f"escurel-{ver}-macos-amd64.dmg"),
):
    if arch_key not in cask or sums[asset] not in cask:
        sys.exit(f"full cask missing {arch_key} digest for {asset}")
PY
    then
      ok "full 5-target rendered formula and cask contain all real SHA-256 hashes and zero placeholders"
    else
      bad "full 5-target rendered formula/cask validation failed"
    fi
    if command -v ruby >/dev/null 2>&1; then
      if ruby -c "$FULL_MANIFEST_OUT/escurel.rb" >/dev/null 2>&1 && ruby -c "$FULL_MANIFEST_OUT/Casks/escurel.rb" >/dev/null 2>&1; then
        ok "ruby -c full 5-target escurel.rb and Casks/escurel.rb"
      else
        bad "ruby -c failed on full 5-target formula or cask"
      fi
    else
      note_skip "ruby not installed (skipped ruby -c on full 5-target formula/cask)"
    fi
  else
    bad "render-package-manifests.sh failed on full 5-target SHA256SUMS"
  fi

  # Minimal 5-asset fixture must omit optional macos-amd64 / linux-arm64 blocks cleanly.
  if python3 - "$MANIFEST_OUT/escurel.rb" "$MANIFEST_OUT/Casks/escurel.rb" <<'PY'
import sys
rb = open(sys.argv[1], encoding="utf-8").read()
cask = open(sys.argv[2], encoding="utf-8").read()
for omitted in ("macos-amd64.tar.gz", "linux-arm64.tar.gz"):
    if omitted in rb:
        sys.exit(f"minimal rendered formula must omit absent optional asset {omitted}")
on_macos_block = rb.split("on_macos do", 1)[1].split("end\n\n  on_linux", 1)[0]
if "depends_on arch: :arm64" not in on_macos_block:
    sys.exit("minimal rendered formula must declare depends_on arch: :arm64 inside on_macos")
if "Intel Macs are not included" not in rb:
    sys.exit("minimal rendered formula caveats must note Intel Macs are excluded")
if "intel:" in cask or "macos-#{arch}.dmg" in cask:
    sys.exit("minimal rendered cask must be arm64-only when macos-amd64.dmg is absent")
if "depends_on arch: :arm64" not in cask:
    sys.exit("minimal rendered cask must declare depends_on arch: :arm64")
if "macos-arm64.dmg" not in cask:
    sys.exit("minimal rendered cask must target macos-arm64.dmg")
if "Intel Macs are not included" not in cask:
    sys.exit("minimal rendered cask caveats must note Intel Macs are excluded")
PY
  then
    ok "minimal 3-target render cleanly omits absent optional arch blocks"
  else
    bad "minimal 3-target render did not omit absent optional arch blocks"
  fi

  # Also prove render-package-manifests.sh rejects zero placeholder hashes on optional assets.
  {
    cat "$TMP_STAGE/SHA256SUMS"
    echo "0000000000000000000000000000000000000000000000000000000000000000  escurel-${VER}-linux-arm64.tar.gz"
  } > "$TMP_STAGE/BAD_OPTIONAL_SHA256SUMS"
  if bash "$RENDER_SCRIPT" --version "$VER" --checksums "$TMP_STAGE/BAD_OPTIONAL_SHA256SUMS" --out-dir "$TMP_STAGE/bad_opt_manifests" >/dev/null 2>&1; then
    bad "render-package-manifests.sh must reject 0000...0 hashes on optional assets"
  else
    ok "render-package-manifests.sh rejects 0000...0 hashes on optional assets"
  fi

  # Also prove render-package-manifests.sh rejects zero placeholder hashes in SHA256SUMS.
  cat > "$TMP_STAGE/BAD_SHA256SUMS" <<EOF
0000000000000000000000000000000000000000000000000000000000000000  escurel-${VER}-macos-arm64.tar.gz
$(cut -d' ' -f1 "$TMP_STAGE/SHA256SUMS" | sed -n '2p')  escurel-${VER}-linux-amd64.tar.gz
$(cut -d' ' -f1 "$TMP_STAGE/SHA256SUMS" | sed -n '3p')  escurel-${VER}-windows-amd64.zip
$(cut -d' ' -f1 "$TMP_STAGE/SHA256SUMS" | sed -n '4p')  escurel-${VER}-macos-arm64.dmg
$(cut -d' ' -f1 "$TMP_STAGE/SHA256SUMS" | sed -n '5p')  escurel-${VER}-windows-amd64.msi
EOF
  if bash "$RENDER_SCRIPT" --version "$VER" --checksums "$TMP_STAGE/BAD_SHA256SUMS" --out-dir "$TMP_STAGE/bad_manifests" >/dev/null 2>&1; then
    bad "render-package-manifests.sh must reject 0000...0 hashes"
  else
    ok "render-package-manifests.sh rejects 0000...0 hashes"
  fi

  # Also prove render-package-manifests.sh rejects missing DMG or MSI checksums.
  grep -v "macos-arm64.dmg" "$TMP_STAGE/SHA256SUMS" > "$TMP_STAGE/MISSING_DMG_SUMS"
  if bash "$RENDER_SCRIPT" --version "$VER" --checksums "$TMP_STAGE/MISSING_DMG_SUMS" --out-dir "$TMP_STAGE/missing_dmg" >/dev/null 2>&1; then
    bad "render-package-manifests.sh must reject missing DMG checksum"
  else
    ok "render-package-manifests.sh rejects missing DMG checksum"
  fi

  grep -v "windows-amd64.msi" "$TMP_STAGE/SHA256SUMS" > "$TMP_STAGE/MISSING_MSI_SUMS"
  if bash "$RENDER_SCRIPT" --version "$VER" --checksums "$TMP_STAGE/MISSING_MSI_SUMS" --out-dir "$TMP_STAGE/missing_msi" >/dev/null 2>&1; then
    bad "render-package-manifests.sh must reject missing MSI checksum"
  else
    ok "render-package-manifests.sh rejects missing MSI checksum"
  fi

  # Variant A: --allow-missing-macos-dmg --unsigned-macos-cli omits Casks/escurel.rb and marks CLI unsigned.
  VARA_OUT="$TMP_STAGE/variant_a_manifests"
  if bash "$RENDER_SCRIPT" --version "$VER" --checksums "$TMP_STAGE/MISSING_DMG_SUMS" --out-dir "$VARA_OUT" --allow-missing-macos-dmg --unsigned-macos-cli; then
    if [ -e "$VARA_OUT/Casks/escurel.rb" ] || [ -e "$VARA_OUT/Casks" ]; then
      bad "Variant A manifest render must omit Casks/escurel.rb when DMG is absent"
    elif python3 - "$VARA_OUT/escurel.rb" <<'PY'
import sys
rb = open(sys.argv[1], encoding="utf-8").read()
assert "depends_on arch: :arm64" in rb, "missing depends_on arch: :arm64"
assert "UNSIGNED" in rb, "missing UNSIGNED note in caveats"
assert "brew install --cask" not in rb, "must not recommend Desktop cask when no cask rendered"
assert "macos-amd64.tar.gz" not in rb, "must omit Intel Mac tarball"
PY
    then
      if command -v ruby >/dev/null 2>&1 && ruby -c "$VARA_OUT/escurel.rb" >/dev/null 2>&1; then
        ok "Variant A manifest render omits cask, marks macOS CLI unsigned, and passes ruby -c"
      elif ! command -v ruby >/dev/null 2>&1; then
        ok "Variant A manifest render omits cask and marks macOS CLI unsigned"
      else
        bad "ruby -c failed on Variant A escurel.rb"
      fi
    else
      bad "Variant A escurel.rb assertions failed"
    fi
  else
    bad "render-package-manifests.sh failed for Variant A flags"
  fi
fi

echo "packaging-tests: $pass passed, $fail failed, $skip skipped"
[ "$fail" -eq 0 ]
