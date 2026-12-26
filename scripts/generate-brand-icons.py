#!/usr/bin/env python3
"""Generate Escurel brand icons from the canonical escurel.io landingpage logo.

Canonical source: https://escurel.io/_astro/logo.DmruEFLG.svg
Outputs:
  - apps/escurel-desktop/ui/favicon.svg
  - apps/escurel-desktop/icons/icon.png (512x512 RGBA)
  - apps/escurel-desktop/icons/128x128@2x.png (256x256 RGBA)
  - apps/escurel-desktop/icons/128x128.png (128x128 RGBA)
  - apps/escurel-desktop/icons/32x32.png (32x32 RGBA, compact padding)
  - apps/escurel-desktop/icons/icon.ico (16, 32, 48, 256 multi-size ICO)
  - apps/escurel-desktop/icons/icon.icns (ic07, ic08, ic09, ic10 macOS ICNS)
  - apps/escurel-desktop/icons/tray-running.png (32x32 RGBA)
  - apps/escurel-desktop/icons/tray-warning.png (32x32 RGBA)
  - apps/escurel-desktop/icons/tray-stopped.png (32x32 RGBA)
  - apps/escurel-desktop/icons/tray-template.png (32x32 RGBA monochrome alpha)
  - packaging/mcpb/icon.png (256x256 RGBA)
  - plugins/escurel/.claude-plugin/icon.png (256x256 RGBA)
"""

from __future__ import annotations

import io
import shutil
import struct
import subprocess
import tempfile
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
DESKTOP_ICONS = ROOT / "apps" / "escurel-desktop" / "icons"
DESKTOP_UI = ROOT / "apps" / "escurel-desktop" / "ui"
MCPB_ICON = ROOT / "packaging" / "mcpb" / "icon.png"
PLUGIN_ICON = ROOT / "plugins" / "escurel" / ".claude-plugin" / "icon.png"

# Exact canonical SVG from https://escurel.io/_astro/logo.DmruEFLG.svg
CANONICAL_LOGO_ELEMENTS = """
  <rect x="2" y="2" width="13" height="13" rx="3" fill="#003a42"/>
  <rect x="17" y="2" width="13" height="13" rx="3" fill="#0a5c63"/>
  <rect x="2" y="17" width="13" height="13" rx="3" fill="#1b8a86"/>
  <rect x="17" y="17" width="13" height="13" rx="3" fill="#003a42"/>
  <path d="M12.5 8.5h7M8.5 12.5v7M23.5 12.5v7M12.5 23.5h7" stroke="#bfe9ee" stroke-width="1.6" stroke-linecap="round"/>
  <circle cx="23.5" cy="23.5" r="3" fill="#8fe3d8"/>
""".strip()

STOPPED_LOGO_ELEMENTS = """
  <rect x="2" y="2" width="13" height="13" rx="3" fill="#4a5d61"/>
  <rect x="17" y="2" width="13" height="13" rx="3" fill="#647a7e"/>
  <rect x="2" y="17" width="13" height="13" rx="3" fill="#7e9498"/>
  <rect x="17" y="17" width="13" height="13" rx="3" fill="#4a5d61"/>
  <path d="M12.5 8.5h7M8.5 12.5v7M23.5 12.5v7M12.5 23.5h7" stroke="#d3e0e2" stroke-width="1.6" stroke-linecap="round"/>
  <circle cx="23.5" cy="23.5" r="3" fill="#b9cdd0"/>
""".strip()

CANONICAL_FAVICON_SVG = f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" width="32" height="32" role="img" aria-label="Escurel">
  {CANONICAL_LOGO_ELEMENTS}
</svg>
"""

SQUIRCLE_APP_SVG = f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">
  <defs>
    <linearGradient id="plate" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#f8fcfc"/>
      <stop offset="100%" stop-color="#e7f4f5"/>
    </linearGradient>
    <filter id="plateShadow" x="-10%" y="-10%" width="120%" height="120%">
      <feDropShadow dx="0" dy="14" stdDeviation="20" flood-color="#003a42" flood-opacity="0.16"/>
    </filter>
  </defs>
  <rect x="76" y="76" width="872" height="872" rx="196" fill="url(#plate)" stroke="#bbd9dc" stroke-width="10" filter="url(#plateShadow)"/>
  <g transform="translate(184 184) scale(20.5)">
    {CANONICAL_LOGO_ELEMENTS}
  </g>
</svg>
"""

COMPACT_SQUIRCLE_SVG = f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" width="32" height="32">
  <defs>
    <linearGradient id="plate" x1="0" y1="0" x2="0" y2="1">
      <stop offset="0%" stop-color="#f8fcfc"/>
      <stop offset="100%" stop-color="#e7f4f5"/>
    </linearGradient>
  </defs>
  <rect x="1" y="1" width="30" height="30" rx="6.5" fill="url(#plate)" stroke="#bbd9dc" stroke-width="0.9"/>
  <g transform="translate(3.2 3.2) scale(0.80)">
    {CANONICAL_LOGO_ELEMENTS}
  </g>
</svg>
"""

TRAY_TEMPLATE_SVG = """<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" width="32" height="32">
  <defs>
    <mask id="cutout">
      <rect x="0" y="0" width="32" height="32" fill="#ffffff"/>
      <circle cx="23.25" cy="23.25" r="3.0" fill="#000000"/>
    </mask>
  </defs>
  <g mask="url(#cutout)">
    <rect x="3" y="3" width="11.5" height="11.5" rx="2.6" fill="#000000"/>
    <rect x="17.5" y="3" width="11.5" height="11.5" rx="2.6" fill="#000000"/>
    <rect x="3" y="17.5" width="11.5" height="11.5" rx="2.6" fill="#000000"/>
    <rect x="17.5" y="17.5" width="11.5" height="11.5" rx="2.6" fill="#000000"/>
    <path d="M13.5 8.75h5M8.75 13.5v5M23.25 13.5v5M13.5 23.25h5" stroke="#000000" stroke-width="2.0" stroke-linecap="round"/>
  </g>
</svg>
"""


def tray_color_svg(badge_color: str, logo_elements: str) -> str:
    return f"""<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 32 32" width="32" height="32">
  <rect x="1" y="1" width="28" height="28" rx="6" fill="#f7fbfb" stroke="#bbd9dc" stroke-width="0.9"/>
  <g transform="translate(2.6 2.6) scale(0.775)">
    {logo_elements}
  </g>
  <circle cx="25.5" cy="25.5" r="5.2" fill="{badge_color}" stroke="#ffffff" stroke-width="1.8"/>
</svg>
"""


def pick_renderer() -> str:
    if shutil.which("resvg"):
        return "resvg"
    if shutil.which("rsvg-convert"):
        return "rsvg-convert"
    raise RuntimeError("Neither resvg nor rsvg-convert found on PATH")


def render_svg_to_png(svg_text: str, out_path: Path, size: int, renderer: str) -> None:
    out_path.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.NamedTemporaryFile("w", suffix=".svg", delete=False, encoding="utf-8") as tmp:
        tmp.write(svg_text)
        svg_path = Path(tmp.name)
    try:
        if renderer == "resvg":
            cmd = ["resvg", "-w", str(size), "-h", str(size), str(svg_path), str(out_path)]
        else:
            cmd = ["rsvg-convert", "-w", str(size), "-h", str(size), "-o", str(out_path), str(svg_path)]
        subprocess.run(cmd, check=True)
    finally:
        svg_path.unlink(missing_ok=True)


def write_icns(out_path: Path, chunks: list[tuple[bytes, Path]]) -> None:
    body = bytearray()
    for ostype, png_path in chunks:
        data = png_path.read_bytes()
        assert data.startswith(b"\x89PNG\r\n\x1a\n"), f"Not a PNG: {png_path}"
        body.extend(ostype)
        body.extend(struct.pack(">I", len(data) + 8))
        body.extend(data)
    header = b"icns" + struct.pack(">I", len(body) + 8)
    out_path.write_bytes(header + body)


def write_ico(out_path: Path, png_by_size: dict[int, Path]) -> None:
    """Write a multi-size Windows ICO using embedded PNG entries (supported Vista+)."""
    sizes = sorted(png_by_size.keys())
    entries = []
    blobs = []
    for sz in sizes:
        data = png_by_size[sz].read_bytes()
        assert data.startswith(b"\x89PNG\r\n\x1a\n"), f"Not a PNG: {png_by_size[sz]}"
        blobs.append(data)
        dim_byte = 0 if sz >= 256 else sz
        entries.append((dim_byte, dim_byte, 0, 0, 1, 32, len(data)))

    header = struct.pack("<HHH", 0, 1, len(entries))
    offset = len(header) + 16 * len(entries)
    directory = bytearray()
    for entry in entries:
        w, h, palette, reserved, planes, bpp, length = entry
        directory.extend(struct.pack("<BBBBHHII", w, h, palette, reserved, planes, bpp, length, offset))
        offset += length

    out_path.write_bytes(header + bytes(directory) + b"".join(blobs))


def verify_outputs() -> None:
    for p in (
        DESKTOP_ICONS / "icon.png",
        DESKTOP_ICONS / "128x128@2x.png",
        DESKTOP_ICONS / "128x128.png",
        DESKTOP_ICONS / "32x32.png",
        DESKTOP_ICONS / "tray-running.png",
        DESKTOP_ICONS / "tray-warning.png",
        DESKTOP_ICONS / "tray-stopped.png",
        DESKTOP_ICONS / "tray-template.png",
        MCPB_ICON,
        PLUGIN_ICON,
    ):
        with Image.open(p) as im:
            assert im.mode == "RGBA", f"{p} mode={im.mode}"
            print(f"  {p.relative_to(ROOT)}: {im.size[0]}x{im.size[1]} {im.mode} ({p.stat().st_size} B)")

    ico_path = DESKTOP_ICONS / "icon.ico"
    with Image.open(ico_path) as ico:
        sizes = ico.info.get("sizes")
        print(f"  {ico_path.relative_to(ROOT)}: sizes={sorted(sizes) if sizes else None} ({ico_path.stat().st_size} B)")
        assert sizes and {(16, 16), (32, 32), (48, 48), (256, 256)}.issubset(sizes), f"Unexpected ICO sizes: {sizes}"

    icns_path = DESKTOP_ICONS / "icon.icns"
    raw = icns_path.read_bytes()
    assert raw[:4] == b"icns"
    off = 8
    tags = []
    while off < len(raw):
        tag = raw[off : off + 4].decode("ascii")
        ln = struct.unpack(">I", raw[off + 4 : off + 8])[0]
        tags.append((tag, ln))
        off += ln
    print(f"  {icns_path.relative_to(ROOT)}: chunks={tags} ({len(raw)} B)")
    assert [t for t, _ in tags] == ["ic07", "ic08", "ic09", "ic10"]


def main() -> None:
    renderer = pick_renderer()
    print(f"Using SVG renderer: {renderer}")

    DESKTOP_UI.mkdir(parents=True, exist_ok=True)
    DESKTOP_ICONS.mkdir(parents=True, exist_ok=True)

    # 1. In-app favicon (exact canonical SVG)
    (DESKTOP_UI / "favicon.svg").write_text(CANONICAL_FAVICON_SVG, encoding="utf-8")

    # 2. App bundle icons (standard squircle for >=128px, compact for <=48px)
    with tempfile.TemporaryDirectory() as tmpdir:
        tmp = Path(tmpdir)
        app_1024 = tmp / "app-1024.png"
        app_512 = DESKTOP_ICONS / "icon.png"
        app_256 = DESKTOP_ICONS / "128x128@2x.png"
        app_128 = DESKTOP_ICONS / "128x128.png"
        compact_48 = tmp / "compact-48.png"
        compact_32 = DESKTOP_ICONS / "32x32.png"
        compact_16 = tmp / "compact-16.png"

        render_svg_to_png(SQUIRCLE_APP_SVG, app_1024, 1024, renderer)
        render_svg_to_png(SQUIRCLE_APP_SVG, app_512, 512, renderer)
        render_svg_to_png(SQUIRCLE_APP_SVG, app_256, 256, renderer)
        render_svg_to_png(SQUIRCLE_APP_SVG, app_128, 128, renderer)

        render_svg_to_png(COMPACT_SQUIRCLE_SVG, compact_48, 48, renderer)
        render_svg_to_png(COMPACT_SQUIRCLE_SVG, compact_32, 32, renderer)
        render_svg_to_png(COMPACT_SQUIRCLE_SVG, compact_16, 16, renderer)

        # Copy 256x256 icon to MCPB and Claude plugin bundles
        for target in (MCPB_ICON, PLUGIN_ICON):
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.copyfile(app_256, target)

        # Build ICNS (ic07=128, ic08=256, ic09=512, ic10=1024)
        write_icns(
            DESKTOP_ICONS / "icon.icns",
            [
                (b"ic07", app_128),
                (b"ic08", app_256),
                (b"ic09", app_512),
                (b"ic10", app_1024),
            ],
        )

        # Build ICO (16, 32, 48 compact + 256 full)
        write_ico(
            DESKTOP_ICONS / "icon.ico",
            {
                16: compact_16,
                32: compact_32,
                48: compact_48,
                256: app_256,
            },
        )

    # 3. Tray / menu-bar icons (32x32 RGBA)
    render_svg_to_png(TRAY_TEMPLATE_SVG, DESKTOP_ICONS / "tray-template.png", 32, renderer)
    render_svg_to_png(
        tray_color_svg("#10b981", CANONICAL_LOGO_ELEMENTS),
        DESKTOP_ICONS / "tray-running.png",
        32,
        renderer,
    )
    render_svg_to_png(
        tray_color_svg("#f59e0b", CANONICAL_LOGO_ELEMENTS),
        DESKTOP_ICONS / "tray-warning.png",
        32,
        renderer,
    )
    render_svg_to_png(
        tray_color_svg("#64748b", STOPPED_LOGO_ELEMENTS),
        DESKTOP_ICONS / "tray-stopped.png",
        32,
        renderer,
    )

    print("Generated brand icons:")
    verify_outputs()


if __name__ == "__main__":
    main()
