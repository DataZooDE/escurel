"""Thin stdlib-only launcher for the native Escurel CLI release binaries."""

from __future__ import annotations

import hashlib
import os
import platform
import re
import shutil
import stat
import sys
import tarfile
import tempfile
import urllib.error
import urllib.parse
import urllib.request
import zipfile
from pathlib import Path
from typing import Mapping

DEFAULT_RELEASE_BASE_URL = "https://github.com/DataZooDE/escurel/releases"
_ZERO_SHA256 = "0" * 64
_SHA256_RE = re.compile(r"^[0-9a-f]{64}$")
_VERSION_RE = re.compile(r"^[0-9]+(?:\.[0-9]+)*(?:-[0-9A-Za-z.]+)?(?:\+[0-9A-Za-z.]+)?$")


class LauncherError(RuntimeError):
    """Actionable failure during binary resolution, verification, or extraction."""


def _log(msg: str) -> None:
    """Emit diagnostic messages strictly to stderr (never pollute stdout)."""
    sys.stderr.write(f"escurel-launcher: {msg}\n")
    sys.stderr.flush()


def resolve_platform(system: str, machine: str) -> tuple[str, str, str]:
    """Map (platform.system(), platform.machine()) to (target, ext, exe_name)."""
    sys_norm = system.strip().lower()
    mach_norm = machine.strip().lower()

    if sys_norm == "darwin" and mach_norm in ("arm64", "aarch64"):
        return ("macos-arm64", "tar.gz", "escurel")
    if sys_norm == "darwin" and mach_norm in ("x86_64", "amd64"):
        return ("macos-amd64", "tar.gz", "escurel")
    if sys_norm == "linux" and mach_norm in ("x86_64", "amd64"):
        return ("linux-amd64", "tar.gz", "escurel")
    if sys_norm == "linux" and mach_norm in ("aarch64", "arm64"):
        return ("linux-arm64", "tar.gz", "escurel")
    if sys_norm == "windows" and mach_norm in ("amd64", "x86_64"):
        return ("windows-amd64", "zip", "escurel.exe")

    raise LauncherError(
        f"Unsupported platform {system}/{machine}. "
        "Prebuilt Escurel binaries are published for: "
        "macos-arm64, macos-amd64, linux-amd64, linux-arm64, windows-amd64. "
        "Set ESCUREL_BIN to a locally built escurel binary or build from source."
    )


def current_target() -> tuple[str, str, str]:
    """Return (target, ext, exe_name) for the running host."""
    return resolve_platform(platform.system(), platform.machine())


def resolve_cache_dir(
    system: str,
    env: Mapping[str, str],
    home: Path | None = None,
) -> Path:
    """Resolve the OS app-data cache directory for Escurel binaries."""
    home_dir = home if home is not None else Path.home()
    sys_norm = system.strip().lower()

    if sys_norm == "darwin":
        return home_dir / "Library" / "Application Support" / "escurel" / "bin"
    if sys_norm == "windows":
        local_app_data = env.get("LOCALAPPDATA", "").strip()
        if local_app_data:
            return Path(local_app_data) / "escurel" / "bin"
        return home_dir / "AppData" / "Local" / "escurel" / "bin"

    # Linux and other POSIX systems follow XDG Base Directory Specification.
    xdg_data = env.get("XDG_DATA_HOME", "").strip()
    if xdg_data and (os.path.isabs(xdg_data) or xdg_data.startswith("/")):
        return Path(xdg_data) / "escurel" / "bin"
    return home_dir / ".local" / "share" / "escurel" / "bin"


def parse_sha256sums(text: str) -> dict[str, str]:
    """Parse standard sha256sum / shasum output into {basename: lowercase_hex}."""
    sums: dict[str, str] = {}
    for raw_line in text.splitlines():
        line = raw_line.strip()
        if not line or line.startswith("#"):
            continue
        parts = line.split(None, 1)
        if len(parts) != 2:
            continue
        digest, name = parts[0].lower(), parts[1].strip()
        if name.startswith("*"):
            name = name[1:]
        if name.startswith("./"):
            name = name[2:]
        sums[os.path.basename(name)] = digest
    return sums


def _sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        while True:
            chunk = f.read(65536)
            if not chunk:
                break
            h.update(chunk)
    return h.hexdigest()


def verify_sha256(path: Path, expected_hex: str) -> None:
    """Verify a file's SHA-256 digest strictly; raise LauncherError on mismatch."""
    expected = expected_hex.strip().lower()
    if not _SHA256_RE.fullmatch(expected) or expected == _ZERO_SHA256:
        raise LauncherError(f"Invalid expected SHA-256 digest: {expected_hex!r}")
    actual = _sha256_file(path)
    if actual != expected:
        raise LauncherError(
            f"SHA-256 verification failed for {path.name}: expected {expected}, got {actual}"
        )


def _validate_member_path(dest_root: Path, member_name: str) -> Path:
    if not member_name:
        raise LauncherError("Archive contains an empty member path")
    # Reject absolute paths and Windows drive-letter paths.
    if os.path.isabs(member_name) or member_name.startswith(("/", "\\")):
        raise LauncherError(f"Archive contains unsafe absolute path: {member_name!r}")
    if re.match(r"^[A-Za-z]:", member_name):
        raise LauncherError(f"Archive contains unsafe drive path: {member_name!r}")
    dest_resolved = dest_root.resolve()
    target = (dest_resolved / member_name).resolve()
    try:
        target.relative_to(dest_resolved)
    except ValueError as exc:
        raise LauncherError(
            f"Archive contains path traversal entry: {member_name!r}"
        ) from exc
    return target


def _find_extracted_root(dest_dir: Path, target_ext: str) -> Path:
    exe_names = ("escurel.exe", "escurel") if target_ext == "zip" else ("escurel", "escurel.exe")
    for exe in exe_names:
        if (dest_dir / exe).is_file():
            return dest_dir
    entries = [p for p in dest_dir.iterdir() if p.is_dir()]
    if len(entries) == 1:
        sub = entries[0]
        for exe in exe_names:
            if (sub / exe).is_file():
                return sub
    raise LauncherError(
        f"Extracted archive did not contain an escurel binary under {dest_dir}"
    )


def extract_archive(archive_path: Path, dest_dir: Path, ext: str) -> Path:
    """Safely extract a .tar.gz or .zip release archive and return the binary root."""
    if ext == "tar.gz":
        with tarfile.open(archive_path, mode="r:gz") as tf:
            members = tf.getmembers()
            for member in members:
                target_path = _validate_member_path(dest_dir, member.name)
                if member.issym() or member.islnk():
                    link_base = target_path.parent
                    resolved_link = (link_base / member.linkname).resolve()
                    try:
                        resolved_link.relative_to(dest_dir.resolve())
                    except ValueError as exc:
                        raise LauncherError(
                            f"Archive contains unsafe link {member.name!r} -> {member.linkname!r}"
                        ) from exc
                elif not (member.isdir() or member.isfile()):
                    raise LauncherError(
                        f"Archive contains unsupported special entry: {member.name!r}"
                    )
            if hasattr(tarfile, "data_filter"):
                tf.extractall(path=dest_dir, members=members, filter="data")
            else:
                tf.extractall(path=dest_dir, members=members)
    elif ext == "zip":
        with zipfile.ZipFile(archive_path, mode="r") as zf:
            for info in zf.infolist():
                _validate_member_path(dest_dir, info.filename)
                # Reject symlinks embedded in ZIP external attributes.
                unix_mode = info.external_attr >> 16
                if unix_mode and stat.S_ISLNK(unix_mode):
                    raise LauncherError(
                        f"ZIP archive contains unsafe symlink entry: {info.filename!r}"
                    )
            zf.extractall(path=dest_dir)
    else:
        raise LauncherError(f"Unsupported archive extension: {ext!r}")

    return _find_extracted_root(dest_dir, ext)


def _download_url(url: str, dest: Path) -> None:
    parsed = urllib.parse.urlparse(url)
    if parsed.scheme not in ("https", "http"):
        raise LauncherError(f"Unsupported URL scheme for {url!r} (expected https or http)")
    req = urllib.request.Request(url, headers={"User-Agent": "escurel-pypi-launcher"})
    try:
        with urllib.request.urlopen(req, timeout=120) as resp:
            status = getattr(resp, "status", 200)
            if status != 200:
                raise LauncherError(f"Download failed with HTTP {status}: {url}")
            with dest.open("wb") as out:
                shutil.copyfileobj(resp, out)
    except urllib.error.HTTPError as exc:
        raise LauncherError(f"Download failed with HTTP {exc.code}: {url}") from exc
    except urllib.error.URLError as exc:
        raise LauncherError(f"Download failed for {url}: {exc.reason}") from exc


def _resolve_asset_from_sums(
    sums: Mapping[str, str],
    target: str,
    ext: str,
    pinned_version: str | None,
) -> tuple[str, str, str]:
    if pinned_version:
        if not _VERSION_RE.fullmatch(pinned_version):
            raise LauncherError(f"Invalid ESCUREL_VERSION: {pinned_version!r}")
        asset = f"escurel-{pinned_version}-{target}.{ext}"
        digest = sums.get(asset)
        if not digest:
            raise LauncherError(f"Missing checksum entry for {asset} in SHA256SUMS")
        return pinned_version, asset, digest

    pat = re.compile(
        rf"^escurel-(?P<version>\d+(?:\.\d+)*(?:-[0-9A-Za-z.]+)?)-{re.escape(target)}\.{re.escape(ext)}$"
    )
    matches: list[tuple[str, str, str]] = []
    for name, digest in sums.items():
        m = pat.fullmatch(name)
        if m:
            matches.append((m.group("version"), name, digest))
    if not matches:
        if target == "macos-amd64":
            raise LauncherError(
                "Prebuilt macOS binaries in this release require Apple Silicon (M1 or later, macos-arm64). "
                "Intel Macs (macos-amd64) are not included; stay on an existing install, set ESCUREL_BIN, or build from source."
            )
        raise LauncherError(
            f"No release archive matching escurel-*-{target}.{ext} found in SHA256SUMS"
        )
    matches.sort(key=lambda item: item[0], reverse=True)
    return matches[0]


def _set_executable(path: Path) -> None:
    if path.is_file() and os.name != "nt":
        path.chmod(path.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)


def _update_current_pointer(cache_dir: Path, version: str) -> None:
    if os.name == "nt":
        ptr = cache_dir / "current.txt"
        tmp = cache_dir / f".current.{os.getpid()}.tmp"
        tmp.write_text(version, encoding="utf-8")
        os.replace(tmp, ptr)
        return

    current_link = cache_dir / "current"
    tmp_link = cache_dir / f".current.{os.getpid()}"
    if tmp_link.exists() or tmp_link.is_symlink():
        tmp_link.unlink()
    os.symlink(version, tmp_link)
    os.replace(tmp_link, current_link)


def resolve_cached_binary(cache_dir: Path, version: str | None, exe_name: str) -> Path | None:
    """Return a cached executable binary path if present, else None."""
    if version:
        candidate = cache_dir / version / exe_name
        if candidate.is_file() and (os.name == "nt" or os.access(candidate, os.X_OK)):
            return candidate
        return None

    current_dir = cache_dir / "current"
    candidate = current_dir / exe_name
    if candidate.is_file() and (os.name == "nt" or os.access(candidate, os.X_OK)):
        return candidate

    ptr = cache_dir / "current.txt"
    if ptr.is_file():
        ver = ptr.read_text(encoding="utf-8").strip()
        if ver:
            candidate = cache_dir / ver / exe_name
            if candidate.is_file() and (os.name == "nt" or os.access(candidate, os.X_OK)):
                return candidate
    return None


def download_and_install(
    cache_dir: Path,
    base_url: str,
    target: str,
    ext: str,
    exe_name: str,
    pinned_version: str | None = None,
    force_download: bool = False,
) -> Path:
    """Download, SHA-256 verify, extract, and atomically cache a release archive."""
    base = base_url.rstrip("/")
    if pinned_version:
        download_base = f"{base}/download/v{pinned_version}"
    else:
        download_base = f"{base}/latest/download"

    cache_dir.mkdir(parents=True, exist_ok=True)
    tmp_dir = Path(tempfile.mkdtemp(prefix=".tmp-escurel-", dir=str(cache_dir)))
    try:
        sums_path = tmp_dir / "SHA256SUMS"
        sums_url = f"{download_base}/SHA256SUMS"
        _log(f"downloading checksums from {sums_url}")
        _download_url(sums_url, sums_path)
        sums = parse_sha256sums(sums_path.read_text(encoding="utf-8"))

        version, asset_name, expected_sha = _resolve_asset_from_sums(
            sums, target, ext, pinned_version
        )
        archive_path = tmp_dir / asset_name
        archive_url = f"{download_base}/{asset_name}"
        _log(f"downloading {asset_name}")
        _download_url(archive_url, archive_path)

        verify_sha256(archive_path, expected_sha)
        _log(f"SHA-256 verified for {asset_name}")

        extract_dir = tmp_dir / "extract"
        extract_dir.mkdir()
        extracted_root = extract_archive(archive_path, extract_dir, ext)

        _set_executable(extracted_root / exe_name)
        server_name = "escurel-server.exe" if ext == "zip" else "escurel-server"
        _set_executable(extracted_root / server_name)

        version_dir = cache_dir / version
        if version_dir.exists():
            if force_download:
                backup_dir = tmp_dir / f"old-{version}"
                os.replace(version_dir, backup_dir)
                try:
                    os.replace(extracted_root, version_dir)
                except Exception:
                    os.replace(backup_dir, version_dir)
                    raise
        else:
            os.replace(extracted_root, version_dir)
        _update_current_pointer(cache_dir, version)

        binary = version_dir / exe_name
        if not binary.is_file():
            raise LauncherError(f"Expected binary missing after install: {binary}")
        return binary
    finally:
        shutil.rmtree(tmp_dir, ignore_errors=True)


def resolve_binary(
    env: Mapping[str, str] | None = None,
    home: Path | None = None,
) -> Path:
    """Resolve the Escurel CLI binary via ESCUREL_BIN, cache, or verified download."""
    environ = os.environ if env is None else env

    override = environ.get("ESCUREL_BIN", "").strip()
    if override:
        override_path = Path(override)
        if not override_path.is_file() or (os.name != "nt" and not os.access(override_path, os.X_OK)):
            raise LauncherError(f"ESCUREL_BIN is not an executable file: {override}")
        return override_path

    target, ext, exe_name = current_target()
    cache_dir = resolve_cache_dir(platform.system(), environ, home=home)
    pinned_version = environ.get("ESCUREL_VERSION", "").strip() or None
    if pinned_version and pinned_version.lower() == "latest":
        pinned_version = None
    force_download = environ.get("ESCUREL_FORCE_DOWNLOAD", "").strip() == "1"

    if not force_download:
        cached = resolve_cached_binary(cache_dir, pinned_version, exe_name)
        if cached is not None:
            return cached

    base_url = environ.get("ESCUREL_RELEASE_BASE_URL", "").strip() or DEFAULT_RELEASE_BASE_URL
    return download_and_install(
        cache_dir=cache_dir,
        base_url=base_url,
        target=target,
        ext=ext,
        exe_name=exe_name,
        pinned_version=pinned_version,
        force_download=force_download,
    )
