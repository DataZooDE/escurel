# Homebrew Cask for Escurel Desktop + CLI (macOS arm64 + Intel/amd64).
# Update `version` and `sha256` from the GitHub Release `SHA256SUMS` asset on each release.
cask "escurel" do
  arch arm: "arm64", intel: "amd64"

  version "2026.12.19"
  sha256 arm:   "0000000000000000000000000000000000000000000000000000000000000000",
         intel: "0000000000000000000000000000000000000000000000000000000000000000"

  url "https://github.com/DataZooDE/escurel/releases/download/v#{version}/escurel-#{version}-macos-#{arch}.dmg"
  name "Escurel"
  desc "Local-first Markdown + DuckDB knowledge base and MCP gateway"
  homepage "https://github.com/DataZooDE/escurel"

  app "Escurel.app"
  binary "#{appdir}/Escurel.app/Contents/Helpers/escurel"
  binary "#{appdir}/Escurel.app/Contents/Helpers/escurel-server"
  binary "#{appdir}/Escurel.app/Contents/Helpers/escurel-runner"

  caveats <<~EOS
    Escurel Desktop targets macOS arm64 (Apple Silicon) and macOS amd64 (Intel).

    Initialize your Solo workspace (~/Escurel/personal/) and start the daemon:
      escurel init --pack personal-kb
      escurel up
      escurel doctor --format table

    Runtime state (config.toml, 0600 bearer token, server.lock, and escurel.duckdb)
    stays in ~/Library/Application Support/escurel/ while ~/Escurel/personal/
    contains only markdown/ and blobs/.
  EOS
end
