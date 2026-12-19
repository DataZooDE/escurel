#!/usr/bin/env bash
# Render release-ready Homebrew (`escurel.rb`) and Scoop (`escurel.json`)
# manifests from the checked-in templates using a real release VERSION and
# SHA256SUMS file. Refuses missing or all-zero placeholder hashes.
#
# Usage:
#   scripts/render-package-manifests.sh --version <VERSION> --checksums <SHA256SUMS> --out-dir <DIR>
set -euo pipefail

HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
ROOT="$(cd "$HERE/.." && pwd)"

VERSION=""
CHECKSUMS=""
OUT_DIR=""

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
    -h|--help)
      echo "Usage: $0 --version <VERSION> --checksums <SHA256SUMS> --out-dir <DIR>"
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

mkdir -p "$OUT_DIR"

python3 - "$ROOT" "$VERSION" "$CHECKSUMS" "$OUT_DIR" <<'PY'
import json
import os
import re
import sys

root, version, sums_path, out_dir = sys.argv[1:5]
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
        if name.startswith("./"):
            name = name[2:]
        sums[os.path.basename(name)] = digest

mac_asset = f"escurel-{version}-macos-arm64.tar.gz"
lin_asset = f"escurel-{version}-linux-amd64.tar.gz"
win_asset = f"escurel-{version}-windows-amd64.zip"

def require_sha(asset: str) -> str:
    digest = sums.get(asset)
    if not digest:
        sys.exit(f"ERROR: missing checksum for {asset} in {sums_path}")
    if not sha_re.fullmatch(digest):
        sys.exit(f"ERROR: invalid sha256 digest for {asset}: {digest!r}")
    if digest == zero_hash:
        sys.exit(f"ERROR: placeholder zero hash is forbidden for {asset}")
    return digest

mac_sha = require_sha(mac_asset)
lin_sha = require_sha(lin_asset)
win_sha = require_sha(win_asset)

# Render Homebrew formula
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

rb = replace_platform_sha(rb, "macos-arm64.tar.gz", mac_sha)
rb = replace_platform_sha(rb, "linux-amd64.tar.gz", lin_sha)

if zero_hash in rb:
    sys.exit("ERROR: rendered escurel.rb still contains 0000...0 placeholder")

rb_out = os.path.join(out_dir, "escurel.rb")
with open(rb_out, "w", encoding="utf-8") as f:
    f.write(rb)

# Render Scoop manifest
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
if zero_hash in scoop_rendered:
    sys.exit("ERROR: rendered escurel.json still contains 0000...0 placeholder")

scoop_out = os.path.join(out_dir, "escurel.json")
with open(scoop_out, "w", encoding="utf-8") as f:
    f.write(scoop_rendered)

print(f"Rendered {rb_out} and {scoop_out} for version {version}")
PY
