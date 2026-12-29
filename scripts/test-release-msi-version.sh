#!/usr/bin/env bash
# Tests for scripts/release-msi-version.sh: Windows Installer (MSI) ProductVersion
# requires major<=255, minor<=255, patch<=65535 and ignores a fourth field for
# upgrades. CalVer tags like 2026.12.29 must map monotonically above 1.0.0:
#   2026.12.29       -> 26.12.2900
#   2026.12.29.1     -> 26.12.2901
#   2026.08.02-rc1   -> 26.8.200
#   1.0.0            -> 1.0.0
# Run: bash scripts/test-release-msi-version.sh
set -uo pipefail
HERE="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
S="$HERE/release-msi-version.sh"
pass=0; fail=0
ok()  { pass=$((pass + 1)); echo "ok: $1"; }
bad() { fail=$((fail + 1)); echo "FAIL: $1" >&2; }

is() { # input expected
  local out; out="$("$S" "$1" 2>&1)" && [ "$out" = "$2" ] && ok "$1 -> $2" || bad "$1: wanted $2, got: $out"
}

fails() { # input
  local out
  if out="$("$S" "$1" 2>&1)"; then
    bad "$1: expected failure, got: $out"
  else
    ok "$1 rejected"
  fi
}

# Valid CalVer mappings (incl. leading zeros, .N re-cuts, prerelease/build stripping, upper bound)
is 2026.12.29 26.12.2900
is 2026.08.02 26.8.200
is 2026.01.01 26.1.100
is 2026.12.29.1 26.12.2901
is 2026.12.31.99 26.12.3199
is 2255.12.31.99 255.12.3199
is 2026.12.29-rc1 26.12.2900
is 2026.12.29.2-rc1+meta 26.12.2902
is 2002.01.01 2.1.100

# Valid SemVer < 2000 pass-through
is 1.0.0 1.0.0
is 1.2.3-rc1 1.2.3
is 0.0.0-dev 0.0.0

# Enforce MSI numeric limits (major<=255, minor<=255, patch<=65535) on every valid output
for v in 2026.12.29 2026.08.02 2026.01.01 2026.12.29.1 2026.12.31.99 2255.12.31.99 1.0.0 1.2.3-rc1 0.0.0-dev; do
  out="$("$S" "$v" 2>&1)" || { bad "$v failed during limit check: $out"; continue; }
  if python3 - "$out" <<'PY'
import re, sys
s = sys.argv[1]
m = re.fullmatch(r"(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)\.(0|[1-9][0-9]*)", s)
assert m, f"bad format: {s!r}"
maj, min_, pat = (int(x) for x in m.groups())
assert 0 <= maj <= 255, f"major out of range: {maj}"
assert 0 <= min_ <= 255, f"minor out of range: {min_}"
assert 0 <= pat <= 65535, f"patch out of range: {pat}"
PY
  then
    ok "$v within MSI bounds: $out"
  else
    bad "$v out of MSI bounds: $out"
  fi
done

# Strict monotonic ordering (must be > 1.0.0 and rise on every .N re-cut and date bump)
seq_list=(
  1.0.0
  2026.01.01
  2026.01.01.1
  2026.01.02
  2026.12.28
  2026.12.28.1
  2026.12.29
  2026.12.29.1
  2026.12.31.99
  2027.01.01
)
prev_tuple=""
prev_in=""
for v in "${seq_list[@]}"; do
  out="$("$S" "$v" 2>&1)" || { bad "ordering failed on $v: $out"; continue; }
  if [ -n "$prev_tuple" ]; then
    if python3 - "$prev_tuple" "$out" <<'PY'
import sys
a = tuple(int(x) for x in sys.argv[1].split("."))
b = tuple(int(x) for x in sys.argv[2].split("."))
assert a < b, f"{a} is not < {b}"
PY
    then
      ok "order: $prev_in ($prev_tuple) < $v ($out)"
    else
      bad "order: $prev_in ($prev_tuple) >= $v ($out)"
    fi
  fi
  prev_tuple="$out"
  prev_in="$v"
done

# Invalid / out-of-range inputs must fail cleanly
for bad_in in 2256.01.01 2001.12.31 2026.13.01 2026.00.01 2026.12.32 2026.12.00 2026.12.29.100 2026.12 2026.12.29.1.2 256.0.0 1.256.0 1.0.65536 1.2.3.4 not-a-version ""; do
  fails "$bad_in"
done

echo "release-msi-version: $pass passed, $fail failed"
[ "$fail" -eq 0 ]
