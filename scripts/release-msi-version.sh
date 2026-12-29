#!/usr/bin/env bash
# Prints the Windows Installer (MSI) ProductVersion derived from a release version.
# Windows Installer limits major<=255, minor<=255, patch<=65535 and ignores a fourth
# component during upgrades, so CalVer tags map monotonically above 1.0.0:
#   2026.12.29        -> 26.12.2900
#   2026.08.02        -> 26.8.200
#   2026.12.29.1      -> 26.12.2901      (same-day re-cut encoded in patch: DD*100 + N)
#   2026.12.29-rc1    -> 26.12.2900      (prerelease/build metadata stripped)
#   1.0.0             -> 1.0.0           (SemVer < 2000 passed through within bounds)
# Tested by scripts/test-release-msi-version.sh.
set -euo pipefail
python3 - "${1:-}" <<'PY'
import re, sys

v = sys.argv[1]
m = re.fullmatch(r"([0-9]+(?:\.[0-9]+)*)(?:-[0-9A-Za-z.-]+)?(?:\+[0-9A-Za-z.-]+)?", v)
if not m:
    sys.exit(f"release-msi-version: not a release version: {v!r}")

parts = [int(p) for p in m.group(1).split(".")]
if parts[0] >= 2000:
    if len(parts) not in (3, 4):
        sys.exit(f"release-msi-version: CalVer version must have 3 or 4 numeric parts (YYYY.MM.DD[.N]): {v!r}")
    year, month, day = parts[0], parts[1], parts[2]
    recut = parts[3] if len(parts) == 4 else 0
    if not (2002 <= year <= 2255):
        sys.exit(f"release-msi-version: CalVer year must be in 2002..=2255 (MSI major 2..=255, above 1.0.0): {year}")
    if not (1 <= month <= 12):
        sys.exit(f"release-msi-version: month must be in 1..=12: {month}")
    if not (1 <= day <= 31):
        sys.exit(f"release-msi-version: day must be in 1..=31: {day}")
    if not (0 <= recut <= 99):
        sys.exit(f"release-msi-version: same-day re-cut number must be in 0..=99: {recut}")
    maj, min_, pat = year - 2000, month, day * 100 + recut
else:
    if len(parts) > 3:
        sys.exit(f"release-msi-version: SemVer version may have at most 3 numeric parts for MSI: {v!r}")
    while len(parts) < 3:
        parts.append(0)
    maj, min_, pat = parts[0], parts[1], parts[2]

if not (0 <= maj <= 255 and 0 <= min_ <= 255 and 0 <= pat <= 65535):
    sys.exit(f"release-msi-version: MSI bounds exceeded (max 255.255.65535): {maj}.{min_}.{pat}")

print(f"{maj}.{min_}.{pat}")
PY
