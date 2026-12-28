"""Tests for the thin PyPI `escurel` launcher (Red -> Green TDD)."""

from __future__ import annotations

import functools
import hashlib
import http.server
import io
import os
import platform
import stat
import subprocess
import sys
import tarfile
import tempfile
import threading
import tomllib
import unittest
import zipfile
from pathlib import Path

PYPI_ROOT = Path(__file__).resolve().parents[1]
SRC_DIR = PYPI_ROOT / "src"
if str(SRC_DIR) not in sys.path:
    sys.path.insert(0, str(SRC_DIR))

from escurel_launcher import resolve_cache_dir


def _make_fake_cli_script(marker: str = "fake-escurel") -> bytes:
    return (
        "#!/bin/sh\n"
        f'printf "%s|" "{marker}"\n'
        'printf "%s\\n" "$*"\n'
        'if [ -f "$(dirname "$0")/escurel-server" ]; then\n'
        '  echo "server-colocated=yes" >&2\n'
        "fi\n"
        'if [ -f "$(dirname "$0")/packs/personal-kb/skills/document.md" ]; then\n'
        '  echo "packs-colocated=yes" >&2\n'
        "fi\n"
    ).encode("utf-8")


def _build_tar_gz(
    dest: Path,
    version: str,
    target: str,
    *,
    marker: str = "fake-escurel",
    with_prefix: bool = True,
    lib_name: str = "libduckdb.so",
) -> bytes:
    prefix = f"escurel-{version}-{target}/" if with_prefix else ""
    with tarfile.open(dest, "w:gz") as tf:
        def add_file(rel: str, data: bytes, mode: int = 0o644) -> None:
            info = tarfile.TarInfo(name=prefix + rel)
            info.size = len(data)
            info.mode = mode
            tf.addfile(info, io.BytesIO(data))

        add_file("escurel", _make_fake_cli_script(marker), 0o755)
        add_file("escurel-server", b"#!/bin/sh\necho fake-server\n", 0o755)
        add_file(lib_name, b"fake-libduckdb-bytes", 0o644)
        add_file("packs/personal-kb/skills/document.md", b"# Document skill\n", 0o644)
    return dest.read_bytes()


def _build_zip(
    dest: Path,
    version: str,
    target: str,
    *,
    marker: str = "fake-escurel",
    with_prefix: bool = True,
) -> bytes:
    prefix = f"escurel-{version}-{target}/" if with_prefix else ""
    with zipfile.ZipFile(dest, "w", compression=zipfile.ZIP_DEFLATED) as zf:
        zf.writestr(prefix + "escurel.exe", f"fake-win-escurel:{marker}".encode("utf-8"))
        zf.writestr(prefix + "escurel-server.exe", b"fake-win-server")
        zf.writestr(prefix + "packs/personal-kb/skills/document.md", b"# Document\n")
    return dest.read_bytes()


def _build_evil_tar_gz(dest: Path) -> bytes:
    with tarfile.open(dest, "w:gz") as tf:
        data = b"pwned"
        info = tarfile.TarInfo(name="../escaped.txt")
        info.size = len(data)
        info.mode = 0o644
        tf.addfile(info, io.BytesIO(data))
    return dest.read_bytes()


class _CountingHandler(http.server.SimpleHTTPRequestHandler):
    hits: list[str] = []

    def do_GET(self) -> None:  # noqa: N802
        self.__class__.hits.append(self.path)
        super().do_GET()

    def log_message(self, format: str, *args: object) -> None:  # noqa: A002
        pass


class _MockReleaseServer:
    def __init__(self, root: Path) -> None:
        self.root = root
        self.handler = type(
            "ScopedCountingHandler",
            (_CountingHandler,),
            {"hits": []},
        )
        factory = functools.partial(self.handler, directory=str(root))
        self.httpd = http.server.ThreadingHTTPServer(("127.0.0.1", 0), factory)
        self.port = self.httpd.server_address[1]
        self.base_url = f"http://127.0.0.1:{self.port}"
        self._thread = threading.Thread(target=self.httpd.serve_forever, daemon=True)

    @property
    def hits(self) -> list[str]:
        return list(self.handler.hits)

    def clear_hits(self) -> None:
        self.handler.hits.clear()

    def __enter__(self) -> _MockReleaseServer:
        self._thread.start()
        return self

    def __exit__(self, *args: object) -> None:
        self.httpd.shutdown()
        self.httpd.server_close()
        self._thread.join(timeout=5)


class TestPyProjectMetadata(unittest.TestCase):
    def test_pyproject_defines_zero_dep_escurel_script(self) -> None:
        pyproject = PYPI_ROOT / "pyproject.toml"
        self.assertTrue(pyproject.is_file(), f"missing {pyproject}")
        data = tomllib.loads(pyproject.read_text(encoding="utf-8"))
        project = data["project"]
        self.assertEqual(project["name"], "escurel")
        self.assertEqual(project.get("dependencies", []), [])
        self.assertEqual(
            project["scripts"]["escurel"],
            "escurel_launcher.__main__:main",
        )


class TestPlatformAndCacheResolution(unittest.TestCase):
    def test_resolve_supported_platforms(self) -> None:
        from escurel_launcher import resolve_platform

        self.assertEqual(resolve_platform("Darwin", "arm64"), ("macos-arm64", "tar.gz", "escurel"))
        self.assertEqual(resolve_platform("Darwin", "aarch64"), ("macos-arm64", "tar.gz", "escurel"))
        self.assertEqual(resolve_platform("Darwin", "x86_64"), ("macos-amd64", "tar.gz", "escurel"))
        self.assertEqual(resolve_platform("Darwin", "amd64"), ("macos-amd64", "tar.gz", "escurel"))
        self.assertEqual(resolve_platform("Linux", "x86_64"), ("linux-amd64", "tar.gz", "escurel"))
        self.assertEqual(resolve_platform("Linux", "amd64"), ("linux-amd64", "tar.gz", "escurel"))
        self.assertEqual(resolve_platform("Linux", "aarch64"), ("linux-arm64", "tar.gz", "escurel"))
        self.assertEqual(resolve_platform("Linux", "arm64"), ("linux-arm64", "tar.gz", "escurel"))
        self.assertEqual(resolve_platform("Windows", "AMD64"), ("windows-amd64", "zip", "escurel.exe"))
        self.assertEqual(resolve_platform("Windows", "x86_64"), ("windows-amd64", "zip", "escurel.exe"))

    def test_resolve_unsupported_platforms_raise_actionable_error(self) -> None:
        from escurel_launcher import LauncherError, resolve_platform

        for system, machine in (
            ("Linux", "riscv64"),
            ("Windows", "ARM64"),
            ("FreeBSD", "amd64"),
        ):
            with self.subTest(system=system, machine=machine):
                with self.assertRaises(LauncherError) as ctx:
                    resolve_platform(system, machine)
                msg = str(ctx.exception)
                for target in (
                    "macos-arm64",
                    "macos-amd64",
                    "linux-amd64",
                    "linux-arm64",
                    "windows-amd64",
                ):
                    self.assertIn(target, msg)

    def test_intel_mac_missing_from_sums_reports_clear_apple_silicon_error(self) -> None:
        from escurel_launcher import LauncherError, _resolve_asset_from_sums

        arm_only_sums = {
            "escurel-2026.12.28-macos-arm64.tar.gz": "a" * 64,
            "escurel-2026.12.28-linux-amd64.tar.gz": "b" * 64,
        }
        with self.assertRaises(LauncherError) as ctx:
            _resolve_asset_from_sums(arm_only_sums, "macos-amd64", "tar.gz", None)
        msg = str(ctx.exception)
        self.assertIn("Apple Silicon", msg)
        self.assertIn("Intel Macs", msg)
        self.assertIn("ESCUREL_BIN", msg)

    def test_resolve_cache_dir_all_os_conventions(self) -> None:
        from escurel_launcher import resolve_cache_dir

        home = Path("/home/alice")
        self.assertEqual(
            resolve_cache_dir("Darwin", {}, home),
            home / "Library" / "Application Support" / "escurel" / "bin",
        )
        self.assertEqual(
            resolve_cache_dir("Linux", {"XDG_DATA_HOME": "/custom/data"}, home),
            Path("/custom/data/escurel/bin"),
        )
        self.assertEqual(
            resolve_cache_dir("Linux", {}, home),
            home / ".local" / "share" / "escurel" / "bin",
        )
        self.assertEqual(
            resolve_cache_dir("Linux", {"XDG_DATA_HOME": "relative/path"}, home),
            home / ".local" / "share" / "escurel" / "bin",
        )
        self.assertEqual(
            resolve_cache_dir("Windows", {"LOCALAPPDATA": r"C:\Users\Alice\AppData\Local"}, home),
            Path(r"C:\Users\Alice\AppData\Local") / "escurel" / "bin",
        )


class TestExtractionSafety(unittest.TestCase):
    def test_extract_zip_archive_colocates_files(self) -> None:
        from escurel_launcher import extract_archive

        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            archive = tmp_path / "escurel-2026.12.19-windows-amd64.zip"
            _build_zip(archive, "2026.12.19", "windows-amd64")
            dest = tmp_path / "out"
            dest.mkdir()
            root = extract_archive(archive, dest, "zip")
            self.assertTrue((root / "escurel.exe").is_file())
            self.assertTrue((root / "escurel-server.exe").is_file())
            self.assertFalse((root / "duckdb.dll").exists())
            self.assertTrue((root / "packs" / "personal-kb" / "skills" / "document.md").is_file())

    def test_extract_tar_rejects_path_traversal(self) -> None:
        from escurel_launcher import LauncherError, extract_archive

        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            archive = tmp_path / "evil.tar.gz"
            _build_evil_tar_gz(archive)
            dest = tmp_path / "out"
            dest.mkdir()
            with self.assertRaises(LauncherError):
                extract_archive(archive, dest, "tar.gz")
            self.assertFalse((tmp_path / "escaped.txt").exists())


class TestLauncherEndToEnd(unittest.TestCase):
    def _run_launcher(self, args: list[str], env: dict[str, str]) -> subprocess.CompletedProcess[str]:
        full_env = dict(os.environ)
        full_env.pop("ESCUREL_BIN", None)
        full_env.pop("ESCUREL_RELEASE_BASE_URL", None)
        full_env.pop("ESCUREL_VERSION", None)
        full_env.pop("ESCUREL_FORCE_DOWNLOAD", None)
        full_env["PYTHONPATH"] = str(SRC_DIR)
        full_env.update(env)
        return subprocess.run(
            [sys.executable, "-m", "escurel_launcher", *args],
            env=full_env,
            capture_output=True,
            text=True,
            timeout=30,
        )

    def _base_env(self, tmp_path: Path, **extra: str) -> dict[str, str]:
        return {
            "HOME": str(tmp_path / "home"),
            "XDG_DATA_HOME": str(tmp_path / "xdg-data"),
            "LOCALAPPDATA": str(tmp_path / "localappdata"),
            **extra,
        }

    def _prepare_mock_release(
        self,
        server_root: Path,
        version: str = "2026.12.19",
        *,
        latest: bool = True,
        tamper_archive: bool = False,
        omit_from_sums: bool = False,
        marker: str = "ok-bin",
    ) -> tuple[str, str]:
        from escurel_launcher import current_target

        target, ext, _ = current_target()
        asset = f"escurel-{version}-{target}.{ext}"
        rel_dir = server_root / ("latest/download" if latest else f"download/v{version}")
        rel_dir.mkdir(parents=True, exist_ok=True)
        archive_path = rel_dir / asset
        if ext == "zip":
            raw = _build_zip(archive_path, version, target, marker=marker)
        else:
            lib_name = "libduckdb.dylib" if target.startswith("macos-") else "libduckdb.so"
            raw = _build_tar_gz(archive_path, version, target, marker=marker, lib_name=lib_name)
        digest = hashlib.sha256(raw).hexdigest()
        if tamper_archive:
            archive_path.write_bytes(raw + b"CORRUPTED")
        sums_path = rel_dir / "SHA256SUMS"
        if omit_from_sums:
            sums_path.write_text("a" * 64 + "  some-other-file.tar.gz\n", encoding="utf-8")
        else:
            sums_path.write_text(
                f"{digest}  {asset}\n"
                f"{'b' * 64}  escurel-{version}-{target}-project-memory.{ext}\n",
                encoding="utf-8",
            )
        return asset, digest

    def test_valid_download_verifies_caches_and_forwards_args_cleanly(self) -> None:
        from escurel_launcher import resolve_binary

        is_win = os.name == "nt"
        exe_name = "escurel.exe" if is_win else "escurel"
        server_name = "escurel-server.exe" if is_win else "escurel-server"
        ptr_name = "current.txt" if is_win else "current"

        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            server_root = tmp_path / "server"
            self._prepare_mock_release(server_root, version="2026.12.19", latest=True, marker="v1-ok")

            with _MockReleaseServer(server_root) as srv:
                env = self._base_env(tmp_path, ESCUREL_RELEASE_BASE_URL=srv.base_url)
                bin_dir = resolve_cache_dir(platform.system(), env, home=tmp_path / "home")
                cache_bin = bin_dir / "2026.12.19"

                if is_win:
                    binary = resolve_binary(env=env, home=tmp_path / "home")
                    self.assertEqual(binary, cache_bin / exe_name)
                    self.assertIn(b"v1-ok", binary.read_bytes())
                    self.assertEqual((bin_dir / ptr_name).read_text(encoding="utf-8").strip(), "2026.12.19")
                else:
                    res = self._run_launcher(["--version", "extra-arg"], env)
                    self.assertEqual(res.returncode, 0, f"stderr={res.stderr}")
                    # Strict stdout purity: only the forwarded binary output may appear on stdout
                    self.assertEqual(res.stdout, "v1-ok|--version extra-arg\n")
                    self.assertIn("server-colocated=yes", res.stderr)
                    self.assertIn("packs-colocated=yes", res.stderr)
                    self.assertTrue(os.access(cache_bin / exe_name, os.X_OK))

                self.assertTrue(any("SHA256SUMS" in p for p in srv.hits))
                self.assertTrue((cache_bin / exe_name).is_file())
                self.assertTrue((cache_bin / server_name).is_file())
                self.assertTrue((cache_bin / "packs" / "personal-kb" / "skills" / "document.md").is_file())
                self.assertTrue((bin_dir / ptr_name).exists())

                # Second run must hit cache offline with zero HTTP requests
                srv.clear_hits()
                if is_win:
                    binary2 = resolve_binary(env=env, home=tmp_path / "home")
                    self.assertEqual(binary2, cache_bin / exe_name)
                else:
                    res2 = self._run_launcher(["doctor", "--format", "table"], env)
                    self.assertEqual(res2.returncode, 0, f"stderr={res2.stderr}")
                    self.assertEqual(res2.stdout, "v1-ok|doctor --format table\n")
                self.assertEqual(srv.hits, [], f"expected offline cache hit, got HTTP hits: {srv.hits}")

    def test_force_download_replaces_existing_cached_version(self) -> None:
        from escurel_launcher import resolve_binary

        is_win = os.name == "nt"
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            server_root = tmp_path / "server"
            self._prepare_mock_release(server_root, version="2026.12.19", latest=True, marker="v1-old")

            with _MockReleaseServer(server_root) as srv:
                base_env = self._base_env(tmp_path, ESCUREL_RELEASE_BASE_URL=srv.base_url)
                if is_win:
                    b1 = resolve_binary(env=base_env, home=tmp_path / "home")
                    self.assertIn(b"v1-old", b1.read_bytes())
                else:
                    res1 = self._run_launcher(["--version"], base_env)
                    self.assertEqual(res1.returncode, 0, f"stderr={res1.stderr}")
                    self.assertEqual(res1.stdout, "v1-old|--version\n")

                # Replace the served archive for the same version with v2-new
                self._prepare_mock_release(server_root, version="2026.12.19", latest=True, marker="v2-new")
                srv.clear_hits()

                # ESCUREL_FORCE_DOWNLOAD=1 must download and replace the cached version_dir
                force_env = {**base_env, "ESCUREL_FORCE_DOWNLOAD": "1"}
                if is_win:
                    b2 = resolve_binary(env=force_env, home=tmp_path / "home")
                    self.assertIn(b"v2-new", b2.read_bytes())
                else:
                    res2 = self._run_launcher(["--version"], force_env)
                    self.assertEqual(res2.returncode, 0, f"stderr={res2.stderr}")
                    self.assertEqual(res2.stdout, "v2-new|--version\n")
                self.assertTrue(any("SHA256SUMS" in p for p in srv.hits))

                # Subsequent normal run must serve the newly replaced v2-new from cache
                srv.clear_hits()
                if is_win:
                    b3 = resolve_binary(env=base_env, home=tmp_path / "home")
                    self.assertIn(b"v2-new", b3.read_bytes())
                else:
                    res3 = self._run_launcher(["--version"], base_env)
                    self.assertEqual(res3.returncode, 0, f"stderr={res3.stderr}")
                    self.assertEqual(res3.stdout, "v2-new|--version\n")
                self.assertEqual(srv.hits, [])

    def test_default_resolves_latest_not_package_version(self) -> None:
        from escurel_launcher import resolve_binary

        is_win = os.name == "nt"
        exe_name = "escurel.exe" if is_win else "escurel"
        ptr_name = "current.txt" if is_win else "current"
        pkg_ver = tomllib.loads((PYPI_ROOT / "pyproject.toml").read_text(encoding="utf-8"))["project"]["version"]
        remote_ver = "2099.01.15"
        self.assertNotEqual(pkg_ver, remote_ver)

        for label, extra_env in (
            ("unset", {}),
            ("empty", {"ESCUREL_VERSION": ""}),
            ("explicit-latest", {"ESCUREL_VERSION": "latest"}),
            ("uppercase-latest", {"ESCUREL_VERSION": " LATEST "}),
        ):
            with self.subTest(mode=label), tempfile.TemporaryDirectory() as tmp:
                tmp_path = Path(tmp)
                server_root = tmp_path / "server"
                self._prepare_mock_release(server_root, version=remote_ver, latest=True, marker=f"latest-{label}")

                with _MockReleaseServer(server_root) as srv:
                    env = self._base_env(
                        tmp_path,
                        ESCUREL_RELEASE_BASE_URL=srv.base_url,
                        **extra_env,
                    )
                    if is_win:
                        binary = resolve_binary(env=env, home=tmp_path / "home")
                        self.assertIn(f"latest-{label}".encode("utf-8"), binary.read_bytes())
                    else:
                        res = self._run_launcher(["--version"], env)
                        self.assertEqual(res.returncode, 0, f"stderr={res.stderr}")
                        self.assertEqual(res.stdout, f"latest-{label}|--version\n")
                    self.assertTrue(
                        any(p == "/latest/download/SHA256SUMS" for p in srv.hits),
                        f"expected /latest/download/SHA256SUMS hit, got {srv.hits}",
                    )
                    self.assertFalse(
                        any(f"/download/v{pkg_ver}/" in p for p in srv.hits),
                        f"must not fall back to hardcoded package version {pkg_ver}: {srv.hits}",
                    )
                    bin_dir = resolve_cache_dir(platform.system(), env, home=tmp_path / "home")
                    self.assertTrue((bin_dir / remote_ver / exe_name).is_file())
                    self.assertTrue((bin_dir / ptr_name).exists())

    def test_pinned_version_uses_tag_download_path(self) -> None:
        from escurel_launcher import resolve_binary

        is_win = os.name == "nt"
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            server_root = tmp_path / "server"
            self._prepare_mock_release(server_root, version="2026.11.01", latest=False, marker="pinned-ok")

            with _MockReleaseServer(server_root) as srv:
                env = self._base_env(
                    tmp_path,
                    ESCUREL_RELEASE_BASE_URL=srv.base_url,
                    ESCUREL_VERSION="2026.11.01",
                )
                if is_win:
                    binary = resolve_binary(env=env, home=tmp_path / "home")
                    self.assertIn(b"pinned-ok", binary.read_bytes())
                else:
                    res = self._run_launcher(["--version"], env)
                    self.assertEqual(res.returncode, 0, f"stderr={res.stderr}")
                    self.assertEqual(res.stdout, "pinned-ok|--version\n")
                self.assertTrue(any("/download/v2026.11.01/" in p for p in srv.hits))

    def test_tampered_archive_fails_and_does_not_pollute_cache(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            server_root = tmp_path / "server"
            self._prepare_mock_release(server_root, version="2026.12.19", tamper_archive=True)

            with _MockReleaseServer(server_root) as srv:
                env = self._base_env(tmp_path, ESCUREL_RELEASE_BASE_URL=srv.base_url)
                res = self._run_launcher(["--version"], env)
                self.assertNotEqual(res.returncode, 0)
                self.assertEqual(res.stdout, "")
                self.assertIn("sha", res.stderr.lower())

                bin_dir = resolve_cache_dir(platform.system(), env, home=tmp_path / "home")
                if bin_dir.exists():
                    self.assertEqual(list(bin_dir.iterdir()), [], f"cache polluted: {list(bin_dir.iterdir())}")

    def test_missing_checksum_entry_fails_and_does_not_pollute_cache(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            server_root = tmp_path / "server"
            self._prepare_mock_release(server_root, version="2026.12.19", omit_from_sums=True)

            with _MockReleaseServer(server_root) as srv:
                env = self._base_env(tmp_path, ESCUREL_RELEASE_BASE_URL=srv.base_url)
                res = self._run_launcher(["--version"], env)
                self.assertNotEqual(res.returncode, 0)
                self.assertEqual(res.stdout, "")
                bin_dir = resolve_cache_dir(platform.system(), env, home=tmp_path / "home")
                if bin_dir.exists():
                    self.assertEqual(list(bin_dir.iterdir()), [])

    def test_escurel_bin_override_skips_network_and_cache(self) -> None:
        from escurel_launcher import resolve_binary

        is_win = os.name == "nt"
        with tempfile.TemporaryDirectory() as tmp:
            tmp_path = Path(tmp)
            custom_bin = tmp_path / ("custom-escurel.exe" if is_win else "custom-escurel")
            custom_bin.write_bytes(b"override-ok" if is_win else _make_fake_cli_script("override-ok"))
            if not is_win:
                custom_bin.chmod(custom_bin.stat().st_mode | stat.S_IXUSR)

            env = self._base_env(
                tmp_path,
                ESCUREL_BIN=str(custom_bin),
                ESCUREL_RELEASE_BASE_URL="http://127.0.0.1:1",
            )
            if is_win:
                self.assertEqual(resolve_binary(env=env, home=tmp_path / "home"), custom_bin)
            else:
                res = self._run_launcher(["init", "--pack", "personal-kb"], env)
                self.assertEqual(res.returncode, 0, f"stderr={res.stderr}")
                self.assertEqual(res.stdout, "override-ok|init --pack personal-kb\n")
            bin_dir = resolve_cache_dir(platform.system(), env, home=tmp_path / "home")
            self.assertFalse(bin_dir.exists())


if __name__ == "__main__":
    unittest.main()
