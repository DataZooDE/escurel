# apps/

Top-level home for companion apps that live alongside the escurel server
and CLI. Each subdirectory is one independent application with its own
manifest and build configuration.

**Rule:** apps talk to escurel through its documented CLI/HTTP/MCP
boundaries rather than coupling directly to server internals.

## Inhabitants

| dir | what it is |
|---|---|
| [`escurel-desktop/`](escurel-desktop/) | Tauri 2 desktop tray companion app for managing local Escurel workspaces, keys, diagnostics, and embedded UI views. |
