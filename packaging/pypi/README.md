# escurel (PyPI thin launcher)

Zero-dependency Python launcher for running the native **Escurel** CLI via `uvx` without a permanent system install:

```sh
uvx escurel --version
uvx escurel init --pack personal-kb
uvx escurel doctor --format table
```

On first run, the launcher downloads the matching release archive (`macos-arm64`, `macos-amd64`, `linux-amd64`, `linux-arm64`, or `windows-amd64`), verifies its SHA-256 digest against the release `SHA256SUMS`, caches the co-located `escurel`, `escurel-server`, `libduckdb.{so,dylib}` (Linux/macOS; Windows links DuckDB statically with no `duckdb.dll`), and `packs/` directory in OS app data, and executes `escurel` with your arguments forwarded verbatim.

## Environment variables

| Variable | Purpose |
|---|---|
| `ESCUREL_BIN` | Override binary path directly (skips cache and network). |
| `ESCUREL_VERSION` | Pin a specific release version (e.g. `2026.12.19`) instead of `latest`. |
| `ESCUREL_RELEASE_BASE_URL` | Alternate release base URL (mirrors/airgapped/tests). `SHA256SUMS` verification is always enforced. |
| `ESCUREL_FORCE_DOWNLOAD` | Set to `1` to bypass the cached binary and re-download. |

## Cache paths

- **macOS:** `~/Library/Application Support/escurel/bin/`
- **Linux:** `$XDG_DATA_HOME/escurel/bin/` (default `~/.local/share/escurel/bin/`)
- **Windows:** `%LOCALAPPDATA%\escurel\bin\`
