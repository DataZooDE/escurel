"""Console script entry point for `escurel` (`uvx escurel ...`)."""

from __future__ import annotations

import os
import subprocess
import sys
from collections.abc import Sequence

from escurel_launcher import LauncherError, resolve_binary


def main(argv: Sequence[str] | None = None) -> int:
    args = list(sys.argv[1:] if argv is None else argv)
    try:
        binary = resolve_binary()
    except LauncherError as exc:
        sys.stderr.write(f"escurel: error: {exc}\n")
        return 1

    if os.name == "nt":
        return subprocess.call([str(binary), *args])

    os.execv(str(binary), [str(binary), *args])
    return 0  # pragma: no cover (unreachable after execv)


if __name__ == "__main__":
    raise SystemExit(main())
