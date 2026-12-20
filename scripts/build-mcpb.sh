#!/usr/bin/env bash
# scripts/build-mcpb.sh — Package packaging/mcpb/ into Claude Desktop Desktop
# Extension archives: escurel-<version>.mcpb and escurel.mcpb.
#
# Usage:
#   bash scripts/build-mcpb.sh [--version <ver>] [--out-dir <dir>]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SRC_DIR="${ROOT}/packaging/mcpb"
OUT_DIR="${ROOT}/dist"
VERSION=""

while [[ $# -gt 0 ]]; do
  case "$1" in
    --version)
      VERSION="${2:?--version requires a value}"
      shift 2
      ;;
    --out-dir)
      OUT_DIR="${2:?--out-dir requires a value}"
      shift 2
      ;;
    -h|--help)
      echo "Usage: bash scripts/build-mcpb.sh [--version <ver>] [--out-dir <dir>]"
      exit 0
      ;;
    *)
      echo "build-mcpb: unknown argument: $1" >&2
      exit 1
      ;;
  esac
done

for required in manifest.json server/index.mjs icon.png; do
  if [[ ! -f "${SRC_DIR}/${required}" ]]; then
    echo "build-mcpb: missing required file: packaging/mcpb/${required}" >&2
    exit 1
  fi
done

if [[ -z "$VERSION" ]]; then
  VERSION="$(python3 -c 'import json, sys; print(json.load(open(sys.argv[1], encoding="utf-8"))["version"])' "${SRC_DIR}/manifest.json")"
fi

if ! [[ "$VERSION" =~ ^[0-9]+(\.[0-9]+)*(-[0-9A-Za-z.]+)?(\+[0-9A-Za-z.]+)?$ ]]; then
  echo "build-mcpb: invalid version '${VERSION}'" >&2
  exit 1
fi

mkdir -p "$OUT_DIR"
OUT_DIR_ABS="$(cd "$OUT_DIR" && pwd)"
TMP_DIR="$(mktemp -d)"
trap 'rm -rf "$TMP_DIR"' EXIT

cp -R "${SRC_DIR}/." "${TMP_DIR}/bundle/"

python3 - "${TMP_DIR}/bundle/manifest.json" "$VERSION" <<'PY'
import json, sys
p, v = sys.argv[1], sys.argv[2]
with open(p, encoding="utf-8") as fh:
    data = json.load(fh)
data["version"] = v
with open(p, "w", encoding="utf-8") as fh:
    json.dump(data, fh, indent=2)
    fh.write("\n")
PY

VERSIONED="${OUT_DIR_ABS}/escurel-${VERSION}.mcpb"
ALIAS="${OUT_DIR_ABS}/escurel.mcpb"
rm -f "$VERSIONED" "$ALIAS"

if command -v zip >/dev/null 2>&1; then
  (cd "${TMP_DIR}/bundle" && zip -q -r "$VERSIONED" manifest.json server/index.mjs icon.png)
else
  python3 - "${TMP_DIR}/bundle" "$VERSIONED" <<'PY'
import sys, zipfile
from pathlib import Path
src, out = Path(sys.argv[1]), Path(sys.argv[2])
with zipfile.ZipFile(out, "w", compression=zipfile.ZIP_DEFLATED) as zf:
    for rel in ("manifest.json", "server/index.mjs", "icon.png"):
        zf.write(src / rel, arcname=rel)
PY
fi

cp "$VERSIONED" "$ALIAS"
echo "built ${VERSIONED}"
echo "built ${ALIAS}"
