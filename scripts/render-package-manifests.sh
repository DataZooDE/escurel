#!/usr/bin/env bash
# Render release-ready Homebrew formula (`escurel.rb`), Homebrew cask
# (`Casks/escurel.rb`), Scoop (`escurel.json`), and WinGet
# (`DataZoo.Escurel.yaml`) manifests from the checked-in templates using a real
# release VERSION and SHA256SUMS file. Refuses missing or all-zero placeholder
# hashes.
#
# Usage:
#   scripts/render-package-manifests.sh --version <VERSION> --checksums <SHA256SUMS> --out-dir <DIR>
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"

VERSION=""
CHECKSUMS=""
OUT_DIR=""
ALLOW_MISSING_MACOS_DMG="0"
UNSIGNED_MACOS_CLI="0"

while [ "$#" -gt 0 ]; do
  case "$1" in
    --version)
      VERSION="${2:-}"
      shift 2
      ;;
    --checksums)
      CHECKSUMS="${2:-}"
      shift 2
      ;;
    --out-dir)
      OUT_DIR="${2:-}"
      shift 2
      ;;
    --allow-missing-macos-dmg)
      ALLOW_MISSING_MACOS_DMG="1"
      shift
      ;;
    --unsigned-macos-cli)
      UNSIGNED_MACOS_CLI="1"
      shift
      ;;
    -h|--help)
      echo "Usage: $0 --version <VERSION> --checksums <SHA256SUMS> --out-dir <DIR> [--allow-missing-macos-dmg] [--unsigned-macos-cli]"
      exit 0
      ;;
    *)
      echo "ERROR: unknown argument: $1" >&2
      exit 2
      ;;
  esac
done

if [ -z "$VERSION" ] || [ -z "$CHECKSUMS" ] || [ -z "$OUT_DIR" ]; then
  echo "ERROR: --version, --checksums, and --out-dir are required" >&2
  exit 2
fi

if [ ! -f "$CHECKSUMS" ]; then
  echo "ERROR: checksums file not found: $CHECKSUMS" >&2
  exit 1
fi

mkdir -p "$OUT_DIR" "$OUT_DIR/Casks"

python3 - "$ROOT" "$VERSION" "$CHECKSUMS" "$OUT_DIR" "$ALLOW_MISSING_MACOS_DMG" "$UNSIGNED_MACOS_CLI" <<'PY'
import json
import os
import re
import sys

root, version, sums_path, out_dir, allow_missing_dmg_raw, unsigned_mac_cli_raw = sys.argv[1:7]
allow_missing_dmg = allow_missing_dmg_raw == "1"
unsigned_mac_cli = unsigned_mac_cli_raw == "1"
zero_hash = "0" * 64
sha_re = re.compile(r"^[0-9a-f]{64}$")

sums = {}
with open(sums_path, encoding="utf-8") as f:
    for raw_line in f:
        line = raw_line.strip()
        if not line:
            continue
        parts = line.split(None, 1)
        if len(parts) != 2:
            continue
        digest, name = parts[0].lower(), parts[1].strip()
        if name.startswith("*"):
            name = name[1:]
        if name.startswith("./"):
            name = name[2:]
        sums[os.path.basename(name)] = digest

mac_asset = f"escurel-{version}-macos-arm64.tar.gz"
mac_intel_asset = f"escurel-{version}-macos-amd64.tar.gz"
lin_asset = f"escurel-{version}-linux-amd64.tar.gz"
lin_arm_asset = f"escurel-{version}-linux-arm64.tar.gz"
win_asset = f"escurel-{version}-windows-amd64.zip"
dmg_asset = f"escurel-{version}-macos-arm64.dmg"
dmg_intel_asset = f"escurel-{version}-macos-amd64.dmg"
msi_asset = f"escurel-{version}-windows-amd64.msi"

def validate_sha(asset: str, digest: str) -> str:
    if not sha_re.fullmatch(digest):
        sys.exit(f"ERROR: invalid sha256 digest for {asset}: {digest!r}")
    if digest == zero_hash:
        sys.exit(f"ERROR: placeholder zero hash is forbidden for {asset}")
    return digest

def require_sha(asset: str) -> str:
    digest = sums.get(asset)
    if not digest:
        sys.exit(f"ERROR: missing checksum for {asset} in {sums_path}")
    return validate_sha(asset, digest)

def optional_sha(asset: str) -> str | None:
    digest = sums.get(asset)
    if digest is None:
        return None
    return validate_sha(asset, digest)

mac_sha = require_sha(mac_asset)
mac_intel_sha = optional_sha(mac_intel_asset)
lin_sha = require_sha(lin_asset)
lin_arm_sha = optional_sha(lin_arm_asset)
win_sha = require_sha(win_asset)
dmg_sha = optional_sha(dmg_asset) if allow_missing_dmg else require_sha(dmg_asset)
dmg_intel_sha = optional_sha(dmg_intel_asset)
msi_sha = require_sha(msi_asset)

def assert_no_zero_placeholder(label: str, text: str) -> None:
    if zero_hash in text:
        sys.exit(f"ERROR: rendered {label} still contains 0000...0 placeholder")

# 1. Render Homebrew formula
rb_template_path = os.path.join(root, "deploy", "homebrew", "escurel.rb")
with open(rb_template_path, encoding="utf-8") as f:
    rb = f.read()

rb, n_ver = re.subn(r'(?m)^(\s*version\s+)"[^"]*"', rf'\1"{version}"', rb, count=1)
if n_ver != 1:
    sys.exit("ERROR: failed to update version in escurel.rb template")

def replace_platform_sha(text: str, asset_suffix: str, digest: str) -> str:
    pattern = re.compile(
        rf'({re.escape(asset_suffix)}"\s*\n\s*sha256\s+)"[0-9a-fA-F]{{64}}"'
    )
    updated, count = pattern.subn(rf'\1"{digest}"', text, count=1)
    if count != 1:
        sys.exit(f"ERROR: failed to update sha256 for {asset_suffix} in escurel.rb template")
    return updated

def omit_optional_arch_block(text: str, arch_block: str, asset_suffix: str) -> str:
    pattern = re.compile(
        rf'\n[ \t]*{re.escape(arch_block)} do\n'
        rf'[ \t]*url "[^"]*{re.escape(asset_suffix)}"\n'
        rf'[ \t]*sha256 "[0-9a-fA-F]{{64}}"\n'
        rf'[ \t]*end'
    )
    updated, count = pattern.subn("", text, count=1)
    if count != 1:
        sys.exit(f"ERROR: failed to omit optional {arch_block} block for {asset_suffix} in escurel.rb template")
    return updated

rb = replace_platform_sha(rb, "macos-arm64.tar.gz", mac_sha)
if mac_intel_sha is not None:
    rb = replace_platform_sha(rb, "macos-amd64.tar.gz", mac_intel_sha)
else:
    rb = omit_optional_arch_block(rb, "on_intel", "macos-amd64.tar.gz")
    rb, n_mac_dep = re.subn(
        r'(?m)^([ \t]*on_macos do\n)',
        r'\1    depends_on arch: :arm64\n',
        rb,
        count=1,
    )
    if n_mac_dep != 1:
        sys.exit("ERROR: failed to insert depends_on arch: :arm64 inside on_macos in escurel.rb template")
    rb = rb.replace(
        "macOS (arm64, Intel/amd64)",
        "macOS (Apple Silicon / arm64; Intel Macs are not included in this release)",
    )

rb = replace_platform_sha(rb, "linux-amd64.tar.gz", lin_sha)
if lin_arm_sha is not None:
    rb = replace_platform_sha(rb, "linux-arm64.tar.gz", lin_arm_sha)
else:
    rb = omit_optional_arch_block(rb, "on_arm", "linux-arm64.tar.gz")

if dmg_sha is None:
    rb = rb.replace(
        "\n      On macOS, prefer the Desktop cask:\n        brew install --cask datazoode/tap/escurel\n",
        "\n",
    )
if unsigned_mac_cli:
    rb = rb.replace(
        "macOS (Apple Silicon / arm64; Intel Macs are not included in this release).",
        "macOS (Apple Silicon / arm64, UNSIGNED — no Apple Developer ID signature or notarization; Intel Macs are not included in this release).",
    )
    rb = rb.replace(
        "macOS (arm64, Intel/amd64).",
        "macOS (arm64, Intel/amd64, UNSIGNED — no Apple Developer ID signature or notarization).",
    )

assert_no_zero_placeholder("escurel.rb", rb)

rb_out = os.path.join(out_dir, "escurel.rb")
with open(rb_out, "w", encoding="utf-8") as f:
    f.write(rb)

rendered_files = [rb_out]

# 2. Render Homebrew cask (omitted only when --allow-missing-macos-dmg and DMG absent)
if dmg_sha is not None:
    cask_template_path = os.path.join(root, "deploy", "homebrew", "Casks", "escurel.rb")
    with open(cask_template_path, encoding="utf-8") as f:
        cask = f.read()

    cask, n_cver = re.subn(r'(?m)^(\s*version\s+)"[^"]*"', rf'\1"{version}"', cask, count=1)
    if n_cver != 1:
        sys.exit("ERROR: failed to update version in Casks/escurel.rb template")

    if dmg_intel_sha is not None:
        cask, n_arm = re.subn(
            r'(?m)^(\s*sha256\s+arm:\s+)"[0-9a-fA-F]{64}"',
            rf'\1"{dmg_sha}"',
            cask,
            count=1,
        )
        cask, n_intel = re.subn(
            r'(?m)^(\s*intel:\s+)"[0-9a-fA-F]{64}"',
            rf'\1"{dmg_intel_sha}"',
            cask,
            count=1,
        )
        if n_arm != 1 or n_intel != 1:
            sys.exit("ERROR: failed to update arm/intel sha256 in Casks/escurel.rb template")
    else:
        cask, n_arch = re.subn(r'(?m)^\s*arch arm: "arm64", intel: "amd64"\n\n', "", cask, count=1)
        cask, n_sha_block = re.subn(
            r'(?ms)^  sha256 arm:\s+"[0-9a-fA-F]{64}",\n\s+intel:\s+"[0-9a-fA-F]{64}"$',
            f'  sha256 "{dmg_sha}"',
            cask,
            count=1,
        )
        cask, n_url = re.subn(
            r'macos-#\{arch\}\.dmg',
            'macos-arm64.dmg',
            cask,
            count=1,
        )
        cask, n_dep = re.subn(
            r'(?m)^(  homepage "[^"]+"\n)',
            r'\1\n  depends_on arch: :arm64\n',
            cask,
            count=1,
        )
        cask = cask.replace(
            "macOS arm64 (Apple Silicon) and macOS amd64 (Intel)",
            "macOS arm64 (Apple Silicon, M1 or later; Intel Macs are not included in this release)",
        )
        if n_arch != 1 or n_sha_block != 1 or n_url != 1 or n_dep != 1:
            sys.exit("ERROR: failed to render arm64-only Casks/escurel.rb template")

    assert_no_zero_placeholder("Casks/escurel.rb", cask)

    cask_out = os.path.join(out_dir, "Casks", "escurel.rb")
    with open(cask_out, "w", encoding="utf-8") as f:
        f.write(cask)
    rendered_files.append(cask_out)
else:
    casks_dir = os.path.join(out_dir, "Casks")
    if os.path.isdir(casks_dir) and not os.listdir(casks_dir):
        os.rmdir(casks_dir)

# 3. Render Scoop manifest
scoop_template_path = os.path.join(root, "deploy", "scoop", "escurel.json")
with open(scoop_template_path, encoding="utf-8") as f:
    scoop = json.load(f)

scoop["version"] = version
arch64 = scoop.get("architecture", {}).get("64bit")
if not isinstance(arch64, dict):
    sys.exit("ERROR: deploy/scoop/escurel.json missing architecture.64bit")
arch64["url"] = (
    f"https://github.com/DataZooDE/escurel/releases/download/v{version}/{win_asset}"
)
arch64["hash"] = win_sha
arch64["extract_dir"] = f"escurel-{version}-windows-amd64"

scoop_rendered = json.dumps(scoop, indent=2) + "\n"
assert_no_zero_placeholder("escurel.json", scoop_rendered)

scoop_out = os.path.join(out_dir, "escurel.json")
with open(scoop_out, "w", encoding="utf-8") as f:
    f.write(scoop_rendered)

# 4. Render WinGet manifest
winget_template_path = os.path.join(root, "deploy", "winget", "DataZoo.Escurel.yaml")
with open(winget_template_path, encoding="utf-8") as f:
    wg = f.read()

msi_url = f"https://github.com/DataZooDE/escurel/releases/download/v{version}/{msi_asset}"
release_notes_url = f"https://github.com/DataZooDE/escurel/releases/tag/v{version}"

wg, n_wver = re.subn(r'(?m)^(PackageVersion:\s*).*$', rf'\g<1>{version}', wg, count=1)
if n_wver != 1:
    sys.exit("ERROR: failed to update PackageVersion in DataZoo.Escurel.yaml template")
wg, n_rn = re.subn(r'(?m)^(ReleaseNotesUrl:\s*).*$', rf'\g<1>{release_notes_url}', wg, count=1)
if n_rn != 1:
    sys.exit("ERROR: failed to update ReleaseNotesUrl in DataZoo.Escurel.yaml template")
wg, n_wurl = re.subn(r'(?m)^(\s*InstallerUrl:\s*).*$', rf'\g<1>{msi_url}', wg, count=1)
if n_wurl != 1:
    sys.exit("ERROR: failed to update InstallerUrl in DataZoo.Escurel.yaml template")
wg, n_wsha = re.subn(r'(?m)^(\s*InstallerSha256:\s*)[0-9a-fA-F]{64}$', rf'\g<1>{msi_sha.upper()}', wg, count=1)
if n_wsha != 1:
    sys.exit("ERROR: failed to update InstallerSha256 in DataZoo.Escurel.yaml template")
assert_no_zero_placeholder("DataZoo.Escurel.yaml", wg)

wg_out = os.path.join(out_dir, "DataZoo.Escurel.yaml")
with open(wg_out, "w", encoding="utf-8") as f:
    f.write(wg)

rendered_files.extend([scoop_out, wg_out])
print(f"Rendered {', '.join(rendered_files)} for version {version}")
PY
