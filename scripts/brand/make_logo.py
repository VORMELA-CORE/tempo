#!/usr/bin/env python3
"""Writes every Tempo logo file from one set of coordinates.

    pnpm install
    python3 scripts/brand/make_logo.py

Vector masters go to design/logo/, app and tray icons to apps/desktop/src-tauri/icons/.
"""

import pathlib
import shutil
import struct
import subprocess
import tempfile

ROOT = pathlib.Path(__file__).resolve().parents[2]
LOGO = ROOT / "design/logo"
ICONS = ROOT / "apps/desktop/src-tauri/icons"

# The mark on a 216 x 150 grid. Every slanted edge falls 1 across for 1.43 down (0.7:1).
WIDTH, HEIGHT = 216, 150
V = "M0 0H40L104 91.4V148.6Z"
T = "M57 0H216L193.6 32H142V105.7L111 150V32H79.4Z"
FACET = "M149 40H188L149 95.7Z"
# Below 32px the gaps and the facet would blur, so the strokes are heavier and the facet goes.
SMALL_V = "M0 0H50L98 68.6V140Z"
SMALL_T = "M68 0H216L188 40H156V85.7L111 150V40H96Z"

# Malachite colourways: V stroke, T, facet. Lime is for dark grounds only.
ON_DARK = ("#34C489", "#EEF3EC", "#C6F04E")
ON_LIGHT = ("#1E9E6A", "#0B1A14", "#0F6B45")
PAUSED = ("#64776D", "#A3B1A9", "#64776D")
NIGHT, WARN = "#07110D", "#E6C66A"


def paths(colours, small=False):
    shapes = (SMALL_V, SMALL_T) if small else (V, T, FACET)
    return "".join(f'<path fill="{colour}" d="{d}"/>' for d, colour in zip(shapes, colours))


def mark(colours):
    return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {WIDTH} {HEIGHT}" width="{WIDTH}" height="{HEIGHT}">{paths(colours)}</svg>\n'


def tile(colours, share, radius, small=False, badge=""):
    """The mark centred on a Night square of 1024. `share` is the mark's part of the width."""
    scale = 1024 * share / WIDTH
    left = (1024 - WIDTH * scale) / 2
    top = (1024 - HEIGHT * scale) / 2
    return (
        '<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 1024 1024" width="1024" height="1024">'
        f'<rect width="1024" height="1024" rx="{radius}" fill="{NIGHT}"/>'
        f'<g transform="translate({left:.1f} {top:.1f}) scale({scale:.4f})">{paths(colours, small)}</g>{badge}</svg>\n'
    )


PAUSE_BADGE = (
    f'<circle cx="760" cy="760" r="250" fill="{NIGHT}"/>'
    f'<path fill="{WARN}" d="M640 610h90v300h-90zM790 610h90v300h-90z"/>'
)

SOURCES = {
    "tempo-mark-on-dark.svg": mark(ON_DARK),
    "tempo-mark-on-light.svg": mark(ON_LIGHT),
    "tempo-mark-mono.svg": mark(("currentColor",) * 3),
    "tempo-app-icon.svg": tile(ON_DARK, 0.72, 224),
    "tempo-app-icon-small.svg": tile(ON_DARK, 0.86, 180, small=True),
    "tempo-tray-recording.svg": tile(ON_DARK, 0.88, 200),
    "tempo-tray-paused.svg": tile(PAUSED, 0.88, 200, badge=PAUSE_BADGE),
}


def render(source, out, sizes=()):
    command = ["pnpm", "--dir", str(ROOT / "apps/desktop"), "tauri", "icon", str(LOGO / source), "-o", str(out)]
    if sizes:
        command += ["--png", ",".join(map(str, sizes))]
    subprocess.run(command, check=True, capture_output=True)


def write_ico(path, pngs):
    """An .ico is a directory of PNG files, so the small sizes can use their own drawing."""
    header = struct.pack("<HHH", 0, 1, len(pngs))
    offset = len(header) + 16 * len(pngs)
    entries, data = b"", b""
    for size, png in pngs:
        blob = png.read_bytes()
        entries += struct.pack("<BBBBHHII", size % 256, size % 256, 0, 0, 1, 32, len(blob), offset + len(data))
        data += blob
    path.write_bytes(header + entries + data)


def main():
    LOGO.mkdir(parents=True, exist_ok=True)
    for name, svg in SOURCES.items():
        (LOGO / name).write_text(svg)
    public = ROOT / "apps/desktop/public"
    public.mkdir(exist_ok=True)
    shutil.copy(LOGO / "tempo-app-icon.svg", public / "favicon.svg")

    with tempfile.TemporaryDirectory() as temporary:
        work = pathlib.Path(temporary)
        render("tempo-app-icon.svg", work / "all")
        for name in (p.name for p in ICONS.glob("*.png") if not p.name.startswith("tray-")):
            shutil.copy(work / "all" / name, ICONS / name)
        shutil.copy(work / "all/icon.icns", ICONS / "icon.icns")

        render("tempo-app-icon-small.svg", work / "small", (16, 24))
        render("tempo-app-icon.svg", work / "large", (32, 48, 64, 256))
        layers = [(s, work / "small" / f"{s}x{s}.png") for s in (16, 24)]
        layers += [(s, work / "large" / f"{s}x{s}.png") for s in (32, 48, 64, 256)]
        write_ico(ICONS / "icon.ico", layers)

        for state in ("recording", "paused"):
            render(f"tempo-tray-{state}.svg", work / state, (64,))
            shutil.copy(work / state / "64x64.png", ICONS / f"tray-{state}.png")


if __name__ == "__main__":
    main()
