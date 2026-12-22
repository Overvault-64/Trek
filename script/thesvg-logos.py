#!/usr/bin/env python3
"""Builds Trek's third-party logos from thesvg (https://github.com/glincker/thesvg).

    script/thesvg-logos.py --thesvg <checkout of glincker/thesvg> [--only integrations|logos] [--report]

Reads `crates/trek-assets/thesvg.json` (which of Trek's entries take which thesvg icon, and
which stay as they are and why), checks each icon's own `license` field in thesvg's
`src/data/icons.json`, and writes:

* `crates/trek-assets/assets/integrations/<id>.svg`: one tile per MCP server in
  `trek_core::mcp_catalog` (the brand's own mark on a white or near-black tile, or the mark itself
  where it is a tile already), the same on every theme;
* `crates/trek-assets/assets/logos/{light,dark}/<name>.svg`: agents and providers, one file for
  each theme, picked from the icon's variants so the mark reads on that theme;
* `crates/trek-assets/LOGOS.md`: where each file came from, under which licence, and what was left as it was.

Standard library only, plus `resvg` (https://github.com/linebender/resvg, `brew install resvg`) to
look at what each variant draws. Nothing is downloaded: it reads the checkout it is given.
"""

from __future__ import annotations

import argparse
import json
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
ASSETS = ROOT / "crates/trek-assets/assets"
CRATE = ROOT / "crates/trek-assets"
CONFIG = CRATE / "thesvg.json"
CATALOG = ROOT / "crates/trek-core/src/mcp_catalog.rs"

# Licences that let Trek redistribute the file in an Apache-2.0 app. Everything else (brand-use,
# Trademark, Fair Use, Custom, Proprietary, Unknown, any CC BY-ND / BY-SA / BY-NC, GPL, AGPL, LGPL,
# MPL) is left out and listed: a trademark or a brand guideline is not a licence to copy the file,
# and a no-derivatives or copyleft licence can't cover a mark set on Trek's tile.
ALLOWED = {
    "CC0-1.0",
    "MIT",
    "Apache-2.0",
    "BSD-2-Clause",
    "BSD-3-Clause",
    "ISC",
    "Unlicense",
    "CC-BY-4.0",
}

TILE = 128
# The mark's share of a tile it sits on: as much room round it as Simple Icons' glyphs had.
MARK_BOX = 0.62
WHITE = "#FFFFFF"
NEAR_BLACK = "#111113"


# --------------------------------------------------------------------------------------------
# Looking at an SVG: rendered by resvg, read back as pixels


def render(svg: Path, size: int = 128) -> tuple[int, int, bytes]:
    """The icon as RGBA pixels, `size` on its longer side."""
    with tempfile.TemporaryDirectory() as tmp:
        out = Path(tmp) / "r.png"
        subprocess.run(
            ["resvg", "-w", str(size), "-h", str(size), str(svg), str(out)],
            check=True,
            capture_output=True,
        )
        return read_png(out.read_bytes())


def read_png(data: bytes) -> tuple[int, int, bytes]:
    """Decodes the 8-bit RGBA PNG resvg writes (no interlace, filters 0-4)."""
    assert data[:8] == b"\x89PNG\r\n\x1a\n"
    pos, idat, w, h, ct = 8, b"", 0, 0, 6
    while pos < len(data):
        (n,) = struct.unpack(">I", data[pos : pos + 4])
        kind = data[pos + 4 : pos + 8]
        body = data[pos + 8 : pos + 8 + n]
        if kind == b"IHDR":
            w, h, depth, ct = struct.unpack(">IIBB", body[:10])
            assert depth == 8 and ct == 6, (depth, ct)
        elif kind == b"IDAT":
            idat += body
        pos += 12 + n
    raw, bpp, stride = zlib.decompress(idat), 4, w * 4
    out, prev = bytearray(), bytearray(stride)
    for y in range(h):
        f = raw[y * (stride + 1)]
        line = bytearray(raw[y * (stride + 1) + 1 : (y + 1) * (stride + 1)])
        for i in range(stride):
            a = line[i - bpp] if i >= bpp else 0
            b = prev[i]
            c = prev[i - bpp] if i >= bpp else 0
            if f == 1:
                line[i] = (line[i] + a) & 255
            elif f == 2:
                line[i] = (line[i] + b) & 255
            elif f == 3:
                line[i] = (line[i] + (a + b) // 2) & 255
            elif f == 4:
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pr = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
                line[i] = (line[i] + pr) & 255
        out += line
        prev = line
    return w, h, bytes(out)


def luminance(r: int, g: int, b: int) -> float:
    return (0.2126 * r + 0.7152 * g + 0.0722 * b) / 255


class Look:
    """What an icon draws: how much of it is too pale for white, too dark for black, and whether it
    is a tile already (opaque to its edges)."""

    def __init__(self, svg: Path):
        w, h, px = render(svg)
        opaque = pale = dark = 0
        minx, miny, maxx, maxy = w, h, 0, 0
        for y in range(h):
            for x in range(w):
                r, g, b, a = px[(y * w + x) * 4 : (y * w + x) * 4 + 4]
                if a < 40:
                    continue
                opaque += 1
                minx, maxx = min(minx, x), max(maxx, x)
                miny, maxy = min(miny, y), max(maxy, y)
                lum = luminance(r, g, b)
                if lum > 0.82:
                    pale += 1
                if lum < 0.18:
                    dark += 1
        self.empty = opaque == 0
        self.opaque = opaque / (w * h)
        self.pale = pale / opaque if opaque else 1.0
        self.dark = dark / opaque if opaque else 1.0
        self.wide = (maxx - minx + 1) / (maxy - miny + 1) if opaque else 1.0

        # A tile already: its four corners and four edge midpoints are drawn, in one colour.
        def at(x: int, y: int) -> tuple[int, int, int, int]:
            i = (y * w + x) * 4
            return tuple(px[i : i + 4])  # type: ignore[return-value]

        m = 3
        spots = [
            at(m, m),
            at(w - 1 - m, m),
            at(m, h - 1 - m),
            at(w - 1 - m, h - 1 - m),
            at(w // 2, m),
            at(w // 2, h - 1 - m),
            at(m, h // 2),
            at(w - 1 - m, h // 2),
        ]
        self.tile = (
            all(s[3] > 240 for s in spots)
            and len({(s[0] // 24, s[1] // 24, s[2] // 24) for s in spots}) <= 2
        )
        # The tile's own colour, when it is one, for the corners the app rounds.
        self.edge = spots[0][:3] if self.tile else None


# --------------------------------------------------------------------------------------------
# Cleaning and framing an SVG

ROOT_TAG = re.compile(r"<svg\b([^>]*)>", re.S)


def srgb_from_p3(r: float, g: float, b: float) -> str:
    """`color(display-p3 r g b)` as the sRGB hex an SVG renderer without CSS colour 4 can read."""

    def lin(c: float) -> float:
        return c / 12.92 if c <= 0.04045 else ((c + 0.055) / 1.055) ** 2.4

    def enc(c: float) -> float:
        c = min(1.0, max(0.0, c))
        return 12.92 * c if c <= 0.0031308 else 1.055 * c ** (1 / 2.4) - 0.055

    r, g, b = lin(r), lin(g), lin(b)
    rr = 1.2249401 * r - 0.2249404 * g
    gg = -0.0420569 * r + 1.0420571 * g
    bb = -0.0196376 * r - 0.0786361 * g + 1.0982735 * b
    return "#%02x%02x%02x" % tuple(round(enc(c) * 255) for c in (rr, gg, bb))


def shrink(svg: str) -> str:
    """Smaller, drawing the same: no titles, no indentation, coordinates to three decimals."""
    svg = re.sub(r"<(title|desc|metadata)\b[^>]*>.*?</\1>", "", svg, flags=re.S)
    svg = re.sub(r"\s*\n\s*", " ", svg)
    svg = re.sub(r">\s+<", "><", svg)
    svg = re.sub(r"\s{2,}", " ", svg)
    vb = re.search(r'viewBox="([^"]*)"', svg)
    if vb:
        parts = re.split(r"[ ,]+", vb.group(1).strip())
        if len(parts) == 4 and float(parts[2]) >= 10:
            svg = re.sub(r"(\d+\.\d{3})\d+", r"\1", svg)
    return svg.strip()


def clean(svg: str, current: str = "#000000") -> str:
    svg = re.sub(r"<\?xml[^>]*\?>", "", svg)
    svg = re.sub(r"<!DOCTYPE[^>]*>", "", svg)
    svg = re.sub(r"<!--.*?-->", "", svg, flags=re.S)
    # `#rgba` and `#rrggbbaa` with a full alpha: older parsers read them as no colour.
    svg = re.sub(r"#([0-9a-fA-F]{3})[fF]\b", r"#\1", svg)
    svg = re.sub(r"#([0-9a-fA-F]{6})[fF][fF]\b", r"#\1", svg)
    svg = re.sub(
        r"color\(\s*display-p3\s+([\d.]+)\s+([\d.]+)\s+([\d.]+)\s*\)",
        lambda m: srgb_from_p3(*(float(v) for v in m.groups())),
        svg,
    )
    svg = re.sub(r"currentColor", current, svg, flags=re.I)
    return shrink(svg)


def single_ink(svg: str) -> bool:
    """Whether the icon is drawn in one colour (so it can be set in another)."""
    colours = set(re.findall(r'(?:fill|stroke)="(?!none|url)([^"]*)"', svg))
    colours |= {c for c in re.findall(r"(?:fill|stroke):\s*([^;\"}]+)", svg) if c.strip() != "none"}
    return len({c.lower() for c in colours}) <= 1 and "<linearGradient" not in svg and "<radialGradient" not in svg


def recolour(svg: str, ink: str) -> str:
    svg = re.sub(r'(fill|stroke)="(?!none|url)[^"]*"', rf'\1="{ink}"', svg)
    # A one-colour path with no fill of its own is filled by the root's, or black.
    m = ROOT_TAG.search(svg)
    if m and 'fill="' not in m.group(0):
        svg = svg.replace(m.group(0), m.group(0)[:-1] + f' fill="{ink}">', 1)
    return svg


def attr(tag: str, name: str) -> str | None:
    m = re.search(rf'\b{name}\s*=\s*"([^"]*)"', tag)
    return m.group(1) if m else None


def view_box(tag: str) -> tuple[float, float, float, float]:
    vb = attr(tag, "viewBox")
    if vb:
        a = [float(v) for v in re.split(r"[ ,]+", vb.strip())]
        if len(a) == 4:
            return a[0], a[1], a[2], a[3]
    w = float(re.sub(r"[a-z%]+$", "", attr(tag, "width") or "24"))
    h = float(re.sub(r"[a-z%]+$", "", attr(tag, "height") or "24"))
    return 0.0, 0.0, w, h


def inner(svg: str) -> tuple[str, str, tuple[float, float, float, float]]:
    """(the root's presentation attributes, what's inside the root, its view box)"""
    m = ROOT_TAG.search(svg)
    assert m, "no <svg>"
    tag = m.group(0)
    body = svg[m.end() : svg.rindex("</svg>")]
    keep = []
    for name in ("fill", "stroke", "stroke-width", "stroke-linecap", "stroke-linejoin", "fill-rule", "clip-rule", "style"):
        v = attr(tag, name)
        if v is not None:
            keep.append(f'{name}="{v}"')
    return " ".join(keep), body, view_box(tag)


def fmt(v: float) -> str:
    return f"{v:.3f}".rstrip("0").rstrip(".")


def square(svg: str, current: str = "#000000", ink: str | None = None) -> str:
    """The icon in a square of its own, centred, so a non-square mark sits the same as a square one."""
    svg = clean(svg, current)
    if ink:
        svg = recolour(svg, ink)
    keep, body, (x, y, w, h) = inner(svg)
    side = max(w, h)
    ox, oy = x - (side - w) / 2, y - (side - h) / 2
    xlink = ' xmlns:xlink="http://www.w3.org/1999/xlink"' if "xlink:" in body else ""
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg"{xlink} viewBox="{fmt(ox)} {fmt(oy)} {fmt(side)} {fmt(side)}" '
        f'width="128" height="128" {keep}>{body}</svg>\n'
    )


def tile(svg: str, bg: str | None, look: Look, ink: str | None = None) -> str:
    """The icon as a tile: on `bg` with room round it, or as it is where it is a tile already."""
    svg = clean(svg, ink or ("#FFFFFF" if bg and bg != WHITE else "#000000"))
    if ink:
        svg = recolour(svg, ink)
    keep, body, (x, y, w, h) = inner(svg)
    xlink = ' xmlns:xlink="http://www.w3.org/1999/xlink"' if "xlink:" in body else ""
    if bg is None:
        return square(svg, "#000000")
    # A wide mark gets more of the tile, so its height isn't a sliver.
    share = MARK_BOX + (0.80 - MARK_BOX) * min(1.0, max(0.0, (look.wide - 1.2) / 1.3))
    box = TILE * share
    off = (TILE - box) / 2
    return (
        f'<svg xmlns="http://www.w3.org/2000/svg"{xlink} width="{TILE}" height="{TILE}" viewBox="0 0 {TILE} {TILE}">'
        f'<rect width="{TILE}" height="{TILE}" fill="{bg}"/>'
        f'<svg x="{fmt(off)}" y="{fmt(off)}" width="{fmt(box)}" height="{fmt(box)}" '
        f'viewBox="{fmt(x)} {fmt(y)} {fmt(w)} {fmt(h)}" {keep}>{body}</svg></svg>\n'
    )


# --------------------------------------------------------------------------------------------
# Choosing among an icon's variants

# Variant names by how likely each is to be the brand's own full mark. `mono` and `mono-lobe` are
# one-colour cuts, taken only when nothing else reads; wordmarks are never taken.
ORDER = ["default", "color", "light", "dark", "mono"]
# The brand's mark without its name, where thesvg keeps one beside a wordmark.
SYMBOL = ["icon", "square"]


def variants(icons: Path, ic: dict) -> dict[str, Path]:
    """The icon's variants that are files, by the name thesvg gives each."""
    out: dict[str, Path] = {}
    for v in ORDER + SYMBOL:
        rel = ic.get("variants", {}).get(v)
        if rel:
            p = icons / Path(rel).relative_to("/icons")
            if p.exists():
                out[v] = p
    return out


def pick(looks: dict[str, Look], on: str) -> str | None:
    """The first variant, in ORDER, that reads on `on` ('white' or 'black'): not more than three
    fifths of what it draws is too close to the background. One that is a tile already always does."""
    key = "pale" if on == "white" else "dark"
    for v in ORDER:
        lk = looks.get(v)
        if lk and not lk.empty and (lk.tile or getattr(lk, key) < 0.6):
            return v
    # Nothing reads well: the one that comes nearest.
    return min(
        (v for v, lk in looks.items() if not lk.empty),
        key=lambda v: getattr(looks[v], key),
        default=None,
    )


def hex_luminance(hex_: str) -> float:
    h = hex_.lstrip("#")
    if len(h) != 6:
        return 1.0
    return luminance(int(h[0:2], 16), int(h[2:4], 16), int(h[4:6], 16))


def plan_tile(looks: dict[str, Look], hex_: str) -> tuple[str | None, str | None, str | None]:
    """Which variant, on which background and in which ink, for an integration's tile:

    1. a variant in the brand's own colours (or a tile already), on white;
    2. else the brand's white mark on the brand's own colour, where that colour is dark enough;
    3. else its one-colour dark mark, in white, on the brand's own colour (as the brand does where
       it sets its mark on its colour), or in its own ink on white;
    4. else its white mark on near-black.

    A name set beside the mark (a lockup too wide for a tile) gives way to the mark alone where
    thesvg has one; where it has none, there is no tile: the name would be too small to read.
    Returns (variant, background or None for a tile already, ink or None for as drawn)."""
    usable = {v: lk for v, lk in looks.items() if not lk.empty}
    brand = "#" + hex_.lstrip("#") if hex_ and hex_.lstrip("#").lower() not in ("000000", "ffffff") else None
    on_brand = brand is not None and hex_luminance(brand) < 0.6
    coloured = lambda lk: lk.tile or (lk.pale < 0.6 and lk.dark < 0.6)  # noqa: E731

    def mark_alone(order: list[str]) -> tuple[str | None, str | None, str | None] | None:
        for v in order:
            lk = usable.get(v)
            if not lk:
                continue
            if coloured(lk):
                return v, (None if lk.tile else WHITE), None
        for v in order:
            lk = usable.get(v)
            if lk and lk.pale >= 0.9 and on_brand:
                return v, brand, None
        for v in order:
            lk = usable.get(v)
            if lk and lk.dark >= 0.9 and on_brand:
                return v, brand, "#FFFFFF"
        return None

    default = usable.get("default")
    if default and default.wide > 3.0:
        got = mark_alone([v for v in SYMBOL if v in usable] + ["mono"])
        return got if got else (None, None, None)
    if default and default.wide > 1.5:
        got = mark_alone([v for v in SYMBOL if v in usable])
        if got:
            return got
    got = mark_alone([v for v in ("default", "color", "light", "dark") if v in usable])
    if got:
        return got
    v = pick({k: lk for k, lk in looks.items() if k != "mono"} or looks, "white")
    if v and looks[v].pale < 0.6:
        return v, WHITE, None
    v = pick(looks, "black")
    return v, (None if v and looks[v].tile else NEAR_BLACK), None


# --------------------------------------------------------------------------------------------


def load(thesvg: Path) -> dict[str, dict]:
    icons = json.loads((thesvg / "src/data/icons.json").read_text())
    return {i["slug"]: i for i in icons}


def catalog_ids() -> list[tuple[str, str]]:
    src = CATALOG.read_text()
    return re.findall(r'^\s*id:\s*"([^"]+)",\s*name:\s*"([^"]+)"', src, re.M)


def sources_page(cfg: dict, registry: dict, written: list[dict], problems: list[str]) -> str:
    """LOGOS.md: what was taken from thesvg and under which licence, and what was left as it was."""
    out = [
        "# Where Trek's third-party logos come from",
        "",
        "Generated by `script/thesvg-logos.py` from `thesvg.json`; do not edit by hand.",
        "",
        f"Source: [thesvg](https://github.com/glincker/thesvg) (thesvg.org), commit `{cfg['thesvg_commit']}`,",
        "whose code and icon library are MIT (Copyright (c) 2025 thesvg.org). Each icon also carries a licence of",
        "its own in thesvg's `src/data/icons.json`; only icons whose own licence lets Trek pass the file on",
        "(" + ", ".join(sorted(ALLOWED)) + ") are used. The brands' marks remain their owners' trademarks;",
        "see `assets/logos/README.md`.",
        "",
        "thesvg's registry names a licence for each icon but no separate copyright holder, so the notice",
        "Trek keeps is thesvg's own MIT notice (in `assets/logos/README.md`), and the licence of each file is below.",
        "",
    ]
    by_file = {w["file"]: w for w in written}
    for title, prefix in (("Integrations (`assets/integrations`)", "integrations/"), ("Agents and providers (`assets/logos`)", "logos/")):
        rows = [w for w in written if w["file"].startswith(prefix)]
        out += [f"## {title}: {len(rows)} files", "", "| File | thesvg icon | Variant | Licence | Drawn |", "|---|---|---|---|---|"]
        for w in sorted(rows, key=lambda r: r["file"]):
            drawn = w.get("tile") or w.get("ink", "as drawn")
            if w.get("tile"):
                drawn = f"tile {w['tile']}" + ("" if w["ink"] == "as drawn" else f", mark {w['ink']}")
            elif w.get("ink") not in (None, "as drawn"):
                drawn = f"mark {w['ink']}"
            out.append(f"| `{w['file']}` | [{w['slug']}](https://thesvg.org/icon/{w['slug']}) | {w['variant']} | {w['license']} | {drawn} |")
        out.append("")
    taken = {Path(w["file"]).stem for w in written if w["file"].startswith("integrations/")}
    why: dict[str, str] = {}
    for line in problems:
        m = re.match(r"integrations/(\S+): (.*)", line)
        if m:
            why[m.group(1)] = m.group(2)
    kept = [(i, n) for i, n in catalog_ids() if i not in taken]
    out += [
        f"## Left as they were: {len(kept)} catalogue entries",
        "",
        "Their tile (or, where there is none, the server's first letter) is not from thesvg.",
        "",
        "| Server | Why |",
        "|---|---|",
    ]
    for i, n in kept:
        reason = why.get(i)
        if reason is None and i in cfg.get("outdated_in_thesvg", {}):
            reason = cfg["outdated_in_thesvg"][i]
        if reason is None:
            reason = "thesvg has no icon for it" if i not in cfg["integrations"] else "not taken"
        out.append(f"| {n} (`{i}`) | {reason} |")
    out += ["", "## Agents and providers left as they were", "", "| Logo | Why |", "|---|---|"]
    notes = cfg.get("kept_logos", {})
    for name in sorted(notes):
        out.append(f"| `{name}` | {notes[name]} |")
    out.append("")
    return "\n".join(out)


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--thesvg", required=True, type=Path, help="a checkout of glincker/thesvg")
    ap.add_argument("--only", choices=["integrations", "logos"])
    ap.add_argument("--report", action="store_true", help="say what would be written, write nothing")
    ap.add_argument("--out", type=Path, default=ASSETS, help="where to write (the assets folder, by default)")
    args = ap.parse_args()
    if not shutil.which("resvg"):
        sys.exit("resvg is needed (brew install resvg)")

    cfg = json.loads(CONFIG.read_text())
    registry = load(args.thesvg)
    icons = args.thesvg / "public/icons"
    commit = subprocess.run(
        ["git", "-C", str(args.thesvg), "rev-parse", "HEAD"], capture_output=True, text=True
    ).stdout.strip()
    if commit != cfg["thesvg_commit"]:
        print(f"note: thesvg is at {commit[:9]}, thesvg.json says {cfg['thesvg_commit'][:9]}", file=sys.stderr)

    written: list[dict] = []
    problems: list[str] = []

    def source(slug: str, what: str) -> dict | None:
        ic = registry.get(slug)
        if not ic:
            problems.append(f"{what}: thesvg has no '{slug}'")
            return None
        if ic.get("license", "Unknown") not in ALLOWED:
            problems.append(f"{what}: '{slug}' is {ic['license']!r}, not a licence Trek can pass on")
            return None
        return ic

    if args.only in (None, "integrations"):
        out = args.out / "integrations"
        out.mkdir(parents=True, exist_ok=True)
        for id_, entry in sorted(cfg["integrations"].items()):
            slug = entry["slug"]
            ic = source(slug, f"integrations/{id_}")
            if not ic:
                continue
            vs = variants(icons, ic)
            looks = {v: Look(p) for v, p in vs.items()}
            if entry.get("variant"):
                v, bg, ink = entry["variant"], entry.get("bg", WHITE), entry.get("ink")
                bg = None if bg == "own" else bg
            else:
                v, bg, ink = plan_tile(looks, ic.get("hex", ""))
            if v is None or v not in vs:
                problems.append(
                    f"integrations/{id_}: '{slug}' has only a wordmark or nothing that reads on a tile"
                )
                continue
            lk = looks[v]
            if entry.get("framed") and bg is None:
                bg = WHITE
            svg = tile(vs[v].read_text(), bg, lk, ink)
            written.append(
                {
                    "file": f"integrations/{id_}.svg",
                    "slug": slug,
                    "variant": v,
                    "license": ic.get("license", "Unknown"),
                    "tile": "its own" if bg is None else bg,
                    "ink": ink or "as drawn",
                    "wide": round(lk.wide, 2),
                }
            )
            if not args.report:
                (out / f"{id_}.svg").write_text(svg)
                png = out / f"{id_}.png"
                if png.exists():
                    png.unlink()

    if args.only in (None, "logos"):
        for name, entry in sorted(cfg["logos"].items()):
            slug = entry["slug"]
            ic = source(slug, f"logos/{name}")
            if not ic:
                continue
            vs = variants(icons, ic)
            looks = {v: Look(p) for v, p in vs.items()}
            for theme, on in (("light", "white"), ("dark", "black")):
                v = entry.get(theme) or pick(looks, on)
                if v is None or v not in vs:
                    problems.append(f"logos/{theme}/{name}: no usable variant of '{slug}'")
                    continue
                key = "pale" if on == "white" else "dark"
                ink = None
                text = vs[v].read_text()
                if getattr(looks[v], key) >= 0.6 and not looks[v].tile and single_ink(clean(text)):
                    # Only one-colour marks that don't read on this theme: set in the theme's ink.
                    ink = "#111111" if theme == "light" else "#FFFFFF"
                written.append(
                    {
                        "file": f"logos/{theme}/{name}.svg",
                        "slug": slug,
                        "variant": v,
                        "license": ic.get("license", "Unknown"),
                        "ink": ink or "as drawn",
                        "wide": round(looks[v].wide, 2),
                    }
                )
                if not args.report:
                    d = args.out / "logos" / theme
                    d.mkdir(parents=True, exist_ok=True)
                    (d / f"{name}.svg").write_text(square(text, ink or "#000000", ink))
                    png = d / f"{name}.png"
                    if png.exists():
                        png.unlink()

    for line in problems:
        print("skipped:", line)
    print(json.dumps(written, indent=1) if args.report else f"wrote {len(written)} files")
    if not args.report and args.out == ASSETS and args.only is None:
        (CRATE / "LOGOS.md").write_text(sources_page(cfg, registry, written, problems))
    return 0


if __name__ == "__main__":
    sys.exit(main())
