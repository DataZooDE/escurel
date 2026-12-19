# Homebrew formula for escurel (macOS arm64 + Linux amd64).
# Update `version` and `sha256` from the GitHub Release `SHA256SUMS` asset on each release.
class Escurel < Formula
  desc "Local-first Markdown + DuckDB knowledge base and MCP gateway"
  homepage "https://github.com/DataZooDE/escurel"
  version "2026.12.19"
  license "BUSL-1.1"

  on_macos do
    on_arm do
      url "https://github.com/DataZooDE/escurel/releases/download/v#{version}/escurel-#{version}-macos-arm64.tar.gz"
      sha256 "0000000000000000000000000000000000000000000000000000000000000000"
    end
  end

  on_linux do
    on_intel do
      url "https://github.com/DataZooDE/escurel/releases/download/v#{version}/escurel-#{version}-linux-amd64.tar.gz"
      sha256 "0000000000000000000000000000000000000000000000000000000000000000"
    end
  end

  def install
    # Keep binaries and libduckdb co-located in libexec so @rpath/@executable_path
    # (macOS) and $ORIGIN (Linux) resolve without altering code signatures.
    libexec.install "escurel", "escurel-server"
    if OS.mac?
      libexec.install "libduckdb.dylib"
    elsif OS.linux?
      libexec.install "libduckdb.so"
    end

    pkgshare.install "packs"
    # `escurel-server` checks `<exe_dir>/packs/<pack>` for starter packs.
    libexec.install_symlink pkgshare/"packs"

    bin.write_exec_script libexec/"escurel"
    bin.write_exec_script libexec/"escurel-server"
  end

  def post_install
    (var/"escurel").mkpath
    (var/"log").mkpath
  end

  def caveats
    <<~EOS
      Prebuilt Homebrew binaries target macOS arm64 (Apple Silicon) and Linux amd64 only.
      (Intel macOS and Linux arm64 binaries are not prebuilt in release archives.)

      Initialize your local multi-workspace config and start the daemon:
        escurel init
        escurel up

      Or manage the background daemon via Homebrew services:
        brew services start escurel

      Starter packs are installed in:
        #{pkgshare}/packs
    EOS
  end

  service do
    run [opt_bin/"escurel-server", "--local"]
    keep_alive true
    working_dir var/"escurel"
    log_path var/"log/escurel-server.log"
    error_log_path var/"log/escurel-server.log"
  end

  test do
    assert_match "escurel", shell_output("#{bin}/escurel --version")
    assert_path_exists pkgshare/"packs/personal-kb/skills/document.md"
    assert_path_exists libexec/"packs/personal-kb/skills/document.md"
  end
end
