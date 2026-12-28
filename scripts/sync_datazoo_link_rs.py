#!/usr/bin/env python3
"""Deterministic copy/verify script syncing ONLY the client-side Rust crates from
datazoo-link into third_party/datazoo-link-rs.

Vendored files:
  Cargo.toml (verified to list only datazoo-link-core, datazoo-link-os-proxy, and datazoo-link-node)
  crates/datazoo-link-core/Cargo.toml + src/**
  crates/datazoo-link-os-proxy/Cargo.toml + src/**
  crates/datazoo-link-node/Cargo.toml + src/**
  MANIFEST.sha256 (sorted lowercase SHA-256 of every vendored file)

Usage:
  scripts/sync_datazoo_link_rs.py [--source-root PATH] [--dest PATH] [--check | --check-manifest] [--dry-run]
"""

from __future__ import annotations

import argparse
import hashlib
import os
from pathlib import Path, PurePosixPath
import re
import sys
import tempfile
import tomllib
from typing import Dict, List, Set, Tuple

CLIENT_CRATES: Tuple[str, ...] = (
    "datazoo-link-core",
    "datazoo-link-os-proxy",
    "datazoo-link-node",
)
EXPECTED_WORKSPACE_MEMBERS: Tuple[str, ...] = tuple(
    f"crates/{name}" for name in CLIENT_CRATES
)

DEFAULT_SOURCE_ROOT = Path("/home/jr/Projects/datazoo/datazoo-link")
MANIFEST_NAME = "MANIFEST.sha256"
SHA256_HEX_RE = re.compile(r"^[0-9a-f]{64}$")
IGNORED_DIR_NAMES = {".git", "__pycache__", "target"}
IGNORED_FILE_SUFFIXES = {".pyc", ".tmp"}


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        while True:
            chunk = f.read(65536)
            if not chunk:
                break
            h.update(chunk)
    return h.hexdigest()


def ensure_no_symlink_components(path: Path, label: str) -> None:
    cur = Path(path.anchor) if path.is_absolute() else Path(".")
    for part in path.parts[1:] if path.is_absolute() else path.parts:
        cur = cur / part
        if cur.is_symlink():
            raise RuntimeError(f"Refusing symlink component in {label}: {cur}")


def validate_safe_rel_posix(rel_str: str) -> str:
    p = PurePosixPath(rel_str)
    if not rel_str or p.is_absolute() or ".." in p.parts or "." in p.parts:
        raise RuntimeError(f"Unsafe relative path: {rel_str!r}")
    if any("\\" in part for part in p.parts):
        raise RuntimeError(f"Backslash forbidden in relative path: {rel_str!r}")
    return p.as_posix()


def validate_roots(source_root_raw: Path, dest_root_raw: Path) -> Tuple[Path, Path]:
    ensure_no_symlink_components(source_root_raw, "source-root")
    ensure_no_symlink_components(dest_root_raw, "dest")

    source_root = source_root_raw.resolve()
    dest_root = dest_root_raw.resolve()

    if dest_root == Path(dest_root.anchor) or len(dest_root.parts) < 2:
        raise RuntimeError(f"Refusing unsafe destination root: {dest_root}")
    if source_root == dest_root:
        raise RuntimeError("Source and destination roots must not be identical")
    if source_root in dest_root.parents:
        raise RuntimeError("Destination must not reside inside source root")
    if dest_root in source_root.parents:
        raise RuntimeError("Destination must not be a parent of source root")
    return source_root, dest_root


def should_ignore(rel_parts: Tuple[str, ...]) -> bool:
    for part in rel_parts[:-1]:
        if part in IGNORED_DIR_NAMES:
            return True
    name = rel_parts[-1]
    if len(rel_parts) == 1 and name == MANIFEST_NAME:
        return True
    if name.startswith("."):
        return True
    if any(name.endswith(suf) for suf in IGNORED_FILE_SUFFIXES):
        return True
    return False


def _raise_walk_error(err: OSError) -> None:
    raise err


def validate_workspace_cargo_toml(cargo_toml: Path) -> None:
    if not cargo_toml.is_file() or cargo_toml.is_symlink():
        raise FileNotFoundError(f"Missing or symlinked workspace Cargo.toml: {cargo_toml}")
    with cargo_toml.open("rb") as f:
        parsed = tomllib.load(f)
    members = parsed.get("workspace", {}).get("members")
    if not isinstance(members, list) or tuple(members) != EXPECTED_WORKSPACE_MEMBERS:
        raise RuntimeError(
            f"Unexpected workspace.members in {cargo_toml}: {members!r}; "
            f"expected {list(EXPECTED_WORKSPACE_MEMBERS)!r}"
        )


def collect_source_files(source_root: Path) -> Dict[str, Path]:
    files: Dict[str, Path] = {}

    root_cargo = source_root / "Cargo.toml"
    ensure_no_symlink_components(root_cargo, "workspace Cargo.toml")
    validate_workspace_cargo_toml(root_cargo)
    files["Cargo.toml"] = root_cargo

    for crate_name in CLIENT_CRATES:
        crate_dir = source_root / "crates" / crate_name
        ensure_no_symlink_components(crate_dir, f"crate '{crate_name}'")
        if not crate_dir.is_dir() or crate_dir.is_symlink():
            raise FileNotFoundError(f"Missing or symlinked crate directory: {crate_dir}")

        crate_cargo = crate_dir / "Cargo.toml"
        ensure_no_symlink_components(crate_cargo, f"crate '{crate_name}' Cargo.toml")
        if not crate_cargo.is_file() or crate_cargo.is_symlink():
            raise FileNotFoundError(f"Missing or symlinked crate Cargo.toml: {crate_cargo}")
        files[validate_safe_rel_posix(f"crates/{crate_name}/Cargo.toml")] = crate_cargo

        src_dir = crate_dir / "src"
        ensure_no_symlink_components(src_dir, f"crate '{crate_name}' src")
        if not src_dir.is_dir() or src_dir.is_symlink():
            raise FileNotFoundError(f"Missing or symlinked src directory: {src_dir}")

        src_count = 0
        for root, dirs, filenames in os.walk(src_dir, followlinks=False, onerror=_raise_walk_error):
            root_path = Path(root)
            for d in list(dirs):
                if (root_path / d).is_symlink():
                    raise RuntimeError(f"Refusing to sync symlink directory: {root_path / d}")
            dirs[:] = sorted(d for d in dirs if d not in IGNORED_DIR_NAMES)
            for fname in sorted(filenames):
                full_path = root_path / fname
                if full_path.is_symlink():
                    raise RuntimeError(f"Refusing to sync symlink: {full_path}")
                rel = full_path.relative_to(source_root)
                if should_ignore(rel.parts):
                    continue
                files[validate_safe_rel_posix(rel.as_posix())] = full_path
                src_count += 1
        if src_count == 0:
            raise RuntimeError(f"Crate '{crate_name}' src/ yielded 0 files in {source_root}")

    return dict(sorted(files.items()))


def collect_dest_files(dest_root: Path, include_ignored: bool = False) -> Dict[str, Path]:
    files: Dict[str, Path] = {}
    if not dest_root.exists():
        return files
    if dest_root.is_symlink() or not dest_root.is_dir():
        raise RuntimeError(f"Destination must be a real directory (not symlink/file): {dest_root}")
    for root, dirs, filenames in os.walk(dest_root, followlinks=False, onerror=_raise_walk_error):
        root_path = Path(root)
        for d in dirs:
            if (root_path / d).is_symlink():
                raise RuntimeError(f"Refusing symlink directory in destination: {root_path / d}")
        if not include_ignored:
            dirs[:] = sorted(d for d in dirs if d not in IGNORED_DIR_NAMES)
        else:
            dirs[:] = sorted(dirs)
        for fname in sorted(filenames):
            full_path = root_path / fname
            if full_path.is_symlink():
                raise RuntimeError(f"Refusing symlink file in destination: {full_path}")
            rel = full_path.relative_to(dest_root)
            if len(rel.parts) == 1 and rel.parts[0] == MANIFEST_NAME:
                continue
            files[validate_safe_rel_posix(rel.as_posix())] = full_path
    return dict(sorted(files.items()))


def parse_manifest(manifest_path: Path, require_all_crates: bool = True) -> Dict[str, str]:
    if manifest_path.is_symlink():
        raise RuntimeError(f"Refusing symlinked manifest: {manifest_path}")
    if not manifest_path.is_file():
        raise FileNotFoundError(f"Missing manifest: {manifest_path}")
    entries: Dict[str, str] = {}
    for line in manifest_path.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        parts = line.split("  ", 1)
        if len(parts) != 2 or not SHA256_HEX_RE.match(parts[0]):
            raise RuntimeError(f"Malformed manifest line in {manifest_path}")
        rel = validate_safe_rel_posix(parts[1])
        if rel in entries:
            raise RuntimeError(f"Duplicate manifest entry in {manifest_path}: {rel}")
        entries[rel] = parts[0]
    if require_all_crates:
        for crate_name in CLIENT_CRATES:
            prefix = f"crates/{crate_name}/src/"
            if not any(p.startswith(prefix) for p in entries):
                raise RuntimeError(
                    f"Destination manifest missing {prefix}* entries: {manifest_path}"
                )
    if "Cargo.toml" not in entries:
        raise RuntimeError(f"Destination manifest missing root Cargo.toml: {manifest_path}")
    return entries


def build_manifest(file_hashes: Dict[str, str]) -> str:
    lines = [f"{file_hashes[rel]}  {rel}" for rel in sorted(file_hashes)]
    return "\n".join(lines) + "\n"


def write_file_atomic(dst_path: Path, data: bytes, mode: int = 0o644) -> None:
    if dst_path.is_symlink():
        raise RuntimeError(f"Refusing to overwrite symlink: {dst_path}")
    dst_path.parent.mkdir(parents=True, exist_ok=True)
    ensure_no_symlink_components(dst_path.parent, "dest parent")
    fd, tmp_name = tempfile.mkstemp(prefix=".sync.", suffix=".tmp", dir=str(dst_path.parent))
    tmp_path = Path(tmp_name)
    try:
        with os.fdopen(fd, "wb") as f:
            f.write(data)
            f.flush()
            os.fsync(f.fileno())
        os.chmod(tmp_path, mode)
        os.replace(tmp_path, dst_path)
    except Exception:
        try:
            tmp_path.unlink(missing_ok=True)
        except OSError:
            pass
        raise


def check_manifest_only(dest_root_raw: Path) -> int:
    ensure_no_symlink_components(dest_root_raw, "dest")
    dest_root = dest_root_raw.resolve()
    manifest_path = dest_root / MANIFEST_NAME
    expected = parse_manifest(manifest_path)
    dst_files = collect_dest_files(dest_root, include_ignored=True)

    missing = [rel for rel in expected if rel not in dst_files]
    extra = [rel for rel in dst_files if rel not in expected]
    modified = [
        rel
        for rel, digest in expected.items()
        if rel in dst_files and sha256_file(dst_files[rel]) != digest
    ]
    if not missing and not extra and not modified:
        validate_workspace_cargo_toml(dest_root / "Cargo.toml")
        print(f"OK: {dest_root} matches {MANIFEST_NAME} ({len(expected)} files)")
        return 0

    print(f"DRIFT: {dest_root} does not match {MANIFEST_NAME}", file=sys.stderr)
    for rel in missing:
        print(f"  + missing in dest: {rel}", file=sys.stderr)
    for rel in modified:
        print(f"  ~ modified:        {rel}", file=sys.stderr)
    for rel in extra:
        print(f"  - extra in dest:   {rel}", file=sys.stderr)
    return 1


def compute_diff(
    source_files: Dict[str, Path], dest_root: Path, include_ignored: bool
) -> Tuple[Dict[str, str], List[str], List[str], List[str], bool]:
    src_hashes = {rel: sha256_file(p) for rel, p in source_files.items()}
    dst_files = collect_dest_files(dest_root, include_ignored=include_ignored)

    added: List[str] = []
    modified: List[str] = []
    removed: List[str] = []

    for rel, src_hash in src_hashes.items():
        dst_path = dest_root / rel
        if rel not in dst_files:
            added.append(rel)
        elif sha256_file(dst_path) != src_hash:
            modified.append(rel)

    for rel in dst_files:
        if rel not in src_hashes:
            removed.append(rel)

    expected_manifest = build_manifest(src_hashes)
    manifest_path = dest_root / MANIFEST_NAME
    manifest_matches = (
        manifest_path.is_file()
        and not manifest_path.is_symlink()
        and manifest_path.read_text(encoding="utf-8") == expected_manifest
    )

    return src_hashes, added, modified, removed, manifest_matches


def sync_files(
    source_root_raw: Path,
    dest_root_raw: Path,
    check: bool,
    dry_run: bool,
) -> int:
    source_root, dest_root = validate_roots(source_root_raw, dest_root_raw)
    source_files = collect_source_files(source_root)
    src_hashes, added, modified, removed, manifest_matches = compute_diff(
        source_files, dest_root, include_ignored=check
    )

    manifest_path = dest_root / MANIFEST_NAME
    in_sync = not added and not modified and not removed and manifest_matches
    if check:
        if in_sync:
            print(
                f"OK: {dest_root} matches {source_root} "
                f"(crates={','.join(CLIENT_CRATES)}, {len(src_hashes)} files)"
            )
            return 0
        print(f"DRIFT: {dest_root} is out of sync with {source_root}", file=sys.stderr)
        for rel in added:
            print(f"  + missing in dest: {rel}", file=sys.stderr)
        for rel in modified:
            print(f"  ~ modified:        {rel}", file=sys.stderr)
        for rel in removed:
            print(f"  - extra in dest:   {rel}", file=sys.stderr)
        if not manifest_matches:
            print(f"  ~ manifest mismatch: {MANIFEST_NAME}", file=sys.stderr)
        return 1

    def is_stale_tmp(rel: str) -> bool:
        name = PurePosixPath(rel).name
        return name.startswith(".sync.") and name.endswith(".tmp")

    previously_manifested: Set[str] = set()
    if manifest_path.exists():
        previously_manifested = set(parse_manifest(manifest_path, require_all_crates=False))
    elif dest_root.exists():
        non_stale_entries: List[str] = []
        for root, dirs, filenames in os.walk(dest_root, followlinks=False, onerror=_raise_walk_error):
            root_path = Path(root)
            for fname in filenames:
                fp = root_path / fname
                rel = fp.relative_to(dest_root).as_posix()
                if fp.is_symlink() or not fp.is_file() or not is_stale_tmp(rel):
                    non_stale_entries.append(rel)
            for d in dirs:
                dp = root_path / d
                rel_d = dp.relative_to(dest_root).as_posix()
                if d in IGNORED_DIR_NAMES or dp.is_symlink() or not any(dp.iterdir()):
                    non_stale_entries.append(rel_d)
        if non_stale_entries:
            raise RuntimeError(
                f"Refusing to overwrite non-empty destination without {MANIFEST_NAME}: {dest_root}"
            )

    untracked_extras = [
        rel for rel in removed if rel not in previously_manifested and not is_stale_tmp(rel)
    ]
    if untracked_extras:
        raise RuntimeError(
            f"Refusing to delete untracked files not in {MANIFEST_NAME}: {untracked_extras[:5]}"
        )

    if dry_run:
        for rel in added:
            print(f"[dry-run] COPY {rel}")
        for rel in modified:
            print(f"[dry-run] UPDATE {rel}")
        for rel in removed:
            print(f"[dry-run] REMOVE {rel}")
        if not manifest_matches:
            print(f"[dry-run] WRITE {MANIFEST_NAME}")
        if in_sync:
            print(f"[dry-run] Already in sync ({len(src_hashes)} files)")
        return 0

    dest_root.mkdir(parents=True, exist_ok=True)
    for rel in added + modified:
        src_path = source_files[rel]
        dst_path = dest_root / rel
        mode = src_path.stat().st_mode & 0o777
        write_file_atomic(dst_path, src_path.read_bytes(), mode=mode)

    prune_list = [rel for rel in removed if rel in previously_manifested or is_stale_tmp(rel)]
    for rel in prune_list:
        dst_path = dest_root / rel
        if dst_path.is_symlink():
            raise RuntimeError(f"Refusing to delete symlink in dest: {dst_path}")
        if dst_path.is_file():
            dst_path.unlink()
        parent = dst_path.parent
        while parent != dest_root and parent.exists():
            try:
                parent.rmdir()
            except OSError:
                break
            parent = parent.parent

    write_file_atomic(manifest_path, build_manifest(src_hashes).encode("utf-8"), mode=0o644)
    for root, _dirs, filenames in os.walk(dest_root, followlinks=False, onerror=_raise_walk_error):
        for fname in filenames:
            if fname.startswith(".sync.") and fname.endswith(".tmp"):
                stale = Path(root) / fname
                if stale.is_file() and not stale.is_symlink():
                    try:
                        stale.unlink()
                    except OSError:
                        pass
    print(
        f"SYNCED: {len(src_hashes)} files to {dest_root} "
        f"(crates={','.join(CLIENT_CRATES)}, added={len(added)}, "
        f"updated={len(modified)}, removed={len(prune_list)})"
    )
    return 0


def parse_args(argv: List[str]) -> argparse.Namespace:
    repo_root = Path(__file__).resolve().parent.parent
    env_src = os.environ.get("DATAZOO_LINK_SRC")
    default_src = Path(env_src) if env_src else DEFAULT_SOURCE_ROOT

    p = argparse.ArgumentParser(
        description="Sync/verify client-side Rust crates from datazoo-link into third_party/datazoo-link-rs."
    )
    p.add_argument(
        "--source-root",
        "--src",
        dest="source_root",
        type=Path,
        default=default_src,
        help="Path to datazoo-link checkout (env: DATAZOO_LINK_SRC)",
    )
    p.add_argument(
        "--dest",
        type=Path,
        default=repo_root / "third_party" / "datazoo-link-rs",
        help="Destination directory (default: <repo>/third_party/datazoo-link-rs)",
    )
    mode = p.add_mutually_exclusive_group()
    mode.add_argument(
        "--check",
        action="store_true",
        help="Verify byte-for-byte + manifest match against --source-root without writing",
    )
    mode.add_argument(
        "--check-manifest",
        action="store_true",
        help="Verify vendored tree self-consistency against MANIFEST.sha256 without source checkout",
    )
    p.add_argument("--dry-run", action="store_true", help="Print planned changes without writing")
    return p.parse_args(argv)


def main(argv: List[str] | None = None) -> int:
    args = parse_args(sys.argv[1:] if argv is None else argv)
    try:
        if args.check_manifest:
            return check_manifest_only(args.dest)
        return sync_files(
            source_root_raw=args.source_root,
            dest_root_raw=args.dest,
            check=args.check,
            dry_run=args.dry_run,
        )
    except Exception as exc:
        print(f"ERROR: {exc}", file=sys.stderr)
        return 2


if __name__ == "__main__":
    raise SystemExit(main())
