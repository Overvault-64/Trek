#!/usr/bin/env python3
"""Import Catppuccin's file icons (https://github.com/catppuccin/zed-icons, MIT) for Trek.

    git clone --depth 1 https://github.com/catppuccin/zed-icons /tmp/catppuccin-zed-icons
    script/file-icons.py /tmp/catppuccin-zed-icons

Writes, for the Mac, crates/trek-assets/assets/file-icons/{mocha,latte}/<icon>.svg and map.json; for
the iPhone, ios/Trek/FileIcons.xcassets (one image set per icon, Latte for light and Mocha for
dark) and ios/Trek/Resources/file-icons.json; for Android, vector drawables named
`fi_<icon>` (lower case, `_` for anything else) in android/app/src/main/res/drawable (Latte) and
drawable-night (Mocha), and android/app/src/main/assets/file-icons.json. Mocha goes with Night
and Latte with Paper.

The SVGs are drawn at 16 points; their width and height are raised to 64 (the view box stays) so
the Mac, which rasterises an SVG once at its own size, has enough pixels for Retina.

Android's drawables are converted with svg2vectordrawable (npm, run through npx, so Node is
needed). It leaves out circles, ellipses and rounded rectangles and doesn't always apply
transforms, so this script first turns those shapes into paths and draws every transform into the
path data, with stroke widths scaled to match.
"""

import json
import math
import os
import re
import shutil
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
MAC = os.path.join(ROOT, "crates/trek-assets/assets/file-icons")
IOS_ASSETS = os.path.join(ROOT, "ios/Trek/FileIcons.xcassets")
IOS_MAP = os.path.join(ROOT, "ios/Trek/Resources/file-icons.json")
ANDROID_RES = os.path.join(ROOT, "android/app/src/main/res")
ANDROID_MAP = os.path.join(ROOT, "android/app/src/main/assets/file-icons.json")
ANDROID_LICENSE = os.path.join(ROOT, "android/LICENSE-Catppuccin.txt")
# Latte in the default drawables, Mocha in the night ones.
ANDROID_DIRS = {"latte": "drawable", "mocha": "drawable-night"}
S2V = ["npx", "--yes", "--package=svg2vectordrawable@2.9.1", "s2v"]
FLAVOURS = {"mocha": "dark", "latte": "light"}
SIZE = 64


def android_name(icon):
    """`folder_azure-devops` -> `fi_folder_azure_devops`: a name Android resources take."""
    return "fi_" + re.sub(r"[^a-z0-9_]", "_", icon.lower())


SVG_NS = "http://www.w3.org/2000/svg"
IDENTITY = (1.0, 0.0, 0.0, 1.0, 0.0, 0.0)


def multiply(m, n):
    """The affine matrix (a, b, c, d, e, f) that applies n, then m."""
    a, b, c, d, e, f = m
    p, q, r, s, t, u = n
    return (a * p + c * q, b * p + d * q, a * r + c * s, b * r + d * s, a * t + c * u + e, b * t + d * u + f)


def matrix(transform):
    """An SVG transform list as one affine matrix."""
    m = IDENTITY
    for kind, args in re.findall(r"([a-zA-Z]+)\s*\(([^)]*)\)", transform or ""):
        n = [float(v) for v in re.findall(r"[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?", args)]
        if kind == "matrix":
            step = tuple(n[:6])
        elif kind == "translate":
            step = (1, 0, 0, 1, n[0], n[1] if len(n) > 1 else 0)
        elif kind == "scale":
            step = (n[0], 0, 0, n[1] if len(n) > 1 else n[0], 0, 0)
        elif kind == "rotate":
            r = math.radians(n[0])
            cx, cy = (n[1], n[2]) if len(n) > 2 else (0, 0)
            cos, sin = math.cos(r), math.sin(r)
            step = (cos, sin, -sin, cos, cx - cos * cx + sin * cy, cy - sin * cx - cos * cy)
        elif kind == "skewX":
            step = (1, 0, math.tan(math.radians(n[0])), 1, 0, 0)
        elif kind == "skewY":
            step = (1, math.tan(math.radians(n[0])), 0, 1, 0, 0)
        else:
            sys.exit(f"transform {kind} isn't handled")
        m = multiply(m, step)
    return m


ARGS = {"M": 2, "L": 2, "H": 1, "V": 1, "C": 6, "S": 4, "Q": 4, "T": 2, "A": 7, "Z": 0}


def path_commands(d):
    """Path data as (command, numbers) pairs, an arc's flags read even when written together."""
    out, cmd = [], None
    for part in re.findall(r"[MmLlHhVvCcSsQqTtAaZz]|[^MmLlHhVvCcSsQqTtAaZz]+", d):
        if part.isalpha():
            cmd = part
            if cmd in "Zz":
                out.append((cmd, []))
            continue
        if cmd is None or cmd in "Zz":
            continue
        nums = []
        rest = part
        count = ARGS[cmd.upper()]
        while True:
            rest = rest.lstrip(" ,\t\n\r")
            if not rest:
                break
            if cmd in "Aa" and len(nums) % 7 in (3, 4):
                nums.append(float(rest[0]))  # A flag is one character: 0 or 1.
                rest = rest[1:]
                continue
            m = re.match(r"[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?", rest)
            if not m:
                sys.exit(f"can't read path data near {rest[:20]!r}")
            nums.append(float(m.group(0)))
            rest = rest[m.end():]
        for k in range(0, len(nums), count):
            out.append((cmd, nums[k:k + count]))
            if cmd == "M":
                cmd = "L"
            elif cmd == "m":
                cmd = "l"
    return out


def arc_curves(x1, y1, rx, ry, phi, large, sweep, x2, y2):
    """An elliptical arc as cubic curves (each control point list ends at the arc's end)."""
    if rx == 0 or ry == 0 or (x1 == x2 and y1 == y2):
        return [] if (x1 == x2 and y1 == y2) else [(x1, y1, x2, y2, x2, y2)]
    rx, ry = abs(rx), abs(ry)
    phi = math.radians(phi)
    cos, sin = math.cos(phi), math.sin(phi)
    dx, dy = (x1 - x2) / 2, (y1 - y2) / 2
    x1p, y1p = cos * dx + sin * dy, -sin * dx + cos * dy
    grow = x1p * x1p / (rx * rx) + y1p * y1p / (ry * ry)
    if grow > 1:
        rx, ry = rx * math.sqrt(grow), ry * math.sqrt(grow)
    num = rx * rx * ry * ry - rx * rx * y1p * y1p - ry * ry * x1p * x1p
    den = rx * rx * y1p * y1p + ry * ry * x1p * x1p
    k = math.sqrt(max(num / den, 0)) * (-1 if large == sweep else 1)
    cxp, cyp = k * rx * y1p / ry, -k * ry * x1p / rx
    cx = cos * cxp - sin * cyp + (x1 + x2) / 2
    cy = sin * cxp + cos * cyp + (y1 + y2) / 2
    angle = lambda ux, uy, vx, vy: math.atan2(ux * vy - uy * vx, ux * vx + uy * vy)
    t1 = angle(1, 0, (x1p - cxp) / rx, (y1p - cyp) / ry)
    dt = angle((x1p - cxp) / rx, (y1p - cyp) / ry, (-x1p - cxp) / rx, (-y1p - cyp) / ry)
    if not sweep and dt > 0:
        dt -= 2 * math.pi
    elif sweep and dt < 0:
        dt += 2 * math.pi
    pieces = max(1, math.ceil(abs(dt) / (math.pi / 2) - 1e-9))
    step = dt / pieces
    h = 4 / 3 * math.tan(step / 4)
    point = lambda t: (cx + rx * math.cos(t) * cos - ry * math.sin(t) * sin, cy + rx * math.cos(t) * sin + ry * math.sin(t) * cos)
    slope = lambda t: (-rx * math.sin(t) * cos - ry * math.cos(t) * sin, -rx * math.sin(t) * sin + ry * math.cos(t) * cos)
    curves, t = [], t1
    for _ in range(pieces):
        (ax, ay), (bx, by) = point(t), point(t + step)
        (sx, sy), (ex, ey) = slope(t), slope(t + step)
        curves.append((ax + h * sx, ay + h * sy, bx - h * ex, by - h * ey, bx, by))
        t += step
    curves[-1] = curves[-1][:4] + (x2, y2)
    return curves


def flattened(d, m):
    """Path data drawn through the matrix m, in absolute moves, lines and curves only."""
    a, b, c, dd, e, f = m
    at = lambda x, y: (a * x + c * y + e, b * x + dd * y + f)
    fmt = lambda *v: " ".join(f"{round(n, 4):g}" for n in v)
    out = []
    x = y = sx = sy = 0.0
    last_c = last_q = None
    for cmd, n in path_commands(d):
        rel = cmd.islower()
        up = cmd.upper()
        ox, oy = (x, y) if rel else (0.0, 0.0)
        cc = qq = None
        if up == "Z":
            out.append("Z")
            x, y = sx, sy
        elif up == "M":
            x, y = n[0] + ox, n[1] + oy
            sx, sy = x, y
            out.append("M" + fmt(*at(x, y)))
        elif up in "LHV":
            if up == "H":
                x = n[0] + (x if rel else 0)
            elif up == "V":
                y = n[0] + (y if rel else 0)
            else:
                x, y = n[0] + ox, n[1] + oy
            out.append("L" + fmt(*at(x, y)))
        elif up in "CS":
            if up == "C":
                x1, y1 = n[0] + ox, n[1] + oy
                rest = n[2:]
            else:
                x1, y1 = (2 * x - last_c[0], 2 * y - last_c[1]) if last_c else (x, y)
                rest = n
            x2, y2, x, y = rest[0] + ox, rest[1] + oy, rest[2] + ox, rest[3] + oy
            cc = (x2, y2)
            out.append("C" + fmt(*at(x1, y1), *at(x2, y2), *at(x, y)))
        elif up in "QT":
            if up == "Q":
                x1, y1 = n[0] + ox, n[1] + oy
                x, y = n[2] + ox, n[3] + oy
            else:
                x1, y1 = (2 * x - last_q[0], 2 * y - last_q[1]) if last_q else (x, y)
                x, y = n[0] + ox, n[1] + oy
            qq = (x1, y1)
            out.append("Q" + fmt(*at(x1, y1), *at(x, y)))
        elif up == "A":
            ex, ey = n[5] + ox, n[6] + oy
            for p in arc_curves(x, y, n[0], n[1], n[2], int(n[3]), int(n[4]), ex, ey):
                out.append("C" + fmt(*at(p[0], p[1]), *at(p[2], p[3]), *at(p[4], p[5])))
            x, y = ex, ey
        last_c, last_q = cc, qq
    return "".join(out)


def shape_d(tag, a):
    """A circle's, ellipse's or rectangle's outline as path data."""
    num = lambda k: float(a.pop(k, 0) or 0)
    if tag == "rect":
        x, y, w, h = num("x"), num("y"), num("width"), num("height")
        rx, ry = a.pop("rx", None), a.pop("ry", None)
        rx, ry = rx if rx is not None else ry, ry if ry is not None else rx
        rx, ry = min(float(rx or 0), w / 2), min(float(ry or 0), h / 2)
        if rx == 0 or ry == 0:
            return f"M{x} {y}h{w}v{h}h{-w}z"
        return (f"M{x + rx} {y}h{w - 2 * rx}a{rx} {ry} 0 0 1 {rx} {ry}v{h - 2 * ry}a{rx} {ry} 0 0 1 {-rx} {ry}"
                f"h{-(w - 2 * rx)}a{rx} {ry} 0 0 1 {-rx} {-ry}v{-(h - 2 * ry)}a{rx} {ry} 0 0 1 {rx} {-ry}z")
    cx, cy = num("cx"), num("cy")
    if tag == "circle":
        rx = ry = num("r")
    else:
        rx, ry = num("rx"), num("ry")
    return f"M{cx - rx} {cy}a{rx} {ry} 0 1 0 {2 * rx} 0a{rx} {ry} 0 1 0 {-2 * rx} 0z"


def for_android(svg):
    """The SVG as svg2vectordrawable draws it right. The converter leaves out circles, ellipses
    and rounded rectangles, and doesn't always apply transforms, so shapes become paths and every
    transform is drawn into the path data, with stroke widths scaled to match."""
    ET.register_namespace("", SVG_NS)
    ET.register_namespace("xlink", "http://www.w3.org/1999/xlink")
    root = ET.fromstring(svg)
    shapes = {f"{{{SVG_NS}}}{t}": t for t in ("circle", "ellipse", "rect")}
    path = f"{{{SVG_NS}}}path"

    def walk(node, width, m):
        if node.tag.endswith("}mask") or node.tag.endswith("}clipPath") or node.tag.endswith("}use"):
            if m != IDENTITY or node.get("transform"):
                sys.exit("a transform over a mask, clip path or use isn't handled")
        width = float(node.get("stroke-width", width))
        m = multiply(m, matrix(node.attrib.pop("transform", None)))
        if node.tag in shapes:
            attrs = dict(node.attrib)
            d = shape_d(shapes[node.tag], attrs)
            node.tag = path
            node.attrib.clear()
            node.attrib.update(attrs)
            node.set("d", d)
        if node.tag == path and m != IDENTITY:
            node.set("d", flattened(node.get("d", ""), m))
            scale = abs(m[0] * m[3] - m[1] * m[2]) ** 0.5
            if abs(scale - 1) > 1e-6:
                node.set("stroke-width", f"{width * scale:.4g}")
        for child in node:
            walk(child, width, m)

    walk(root, 1.0, IDENTITY)
    return ET.tostring(root, encoding="unicode")


def write_android(src, icons):
    """Each icon as a vector drawable, for both flavours, through svg2vectordrawable."""
    names = {}
    for icon in icons:
        name = android_name(icon)
        if name in names:
            sys.exit(f"{icon} and {names[name]} are both {name} on Android")
        names[name] = icon
    for flavour, folder in ANDROID_DIRS.items():
        out = os.path.join(ANDROID_RES, folder)
        os.makedirs(out, exist_ok=True)
        for old in os.listdir(out):
            if old.startswith("fi_") and old.endswith(".xml"):
                os.remove(os.path.join(out, old))
        with tempfile.TemporaryDirectory() as tmp:
            svgs = os.path.join(tmp, "svg")
            xmls = os.path.join(tmp, "xml")
            os.makedirs(svgs)
            os.makedirs(xmls)
            for name, icon in names.items():
                svg = open(os.path.join(src, "icons", flavour, icon + ".svg")).read()
                open(os.path.join(svgs, name + ".svg"), "w").write(for_android(svg))
            subprocess.run(S2V + ["-f", svgs, "-o", xmls, "-p", "3"], check=True, stdout=subprocess.DEVNULL)
            for name in names:
                made = os.path.join(xmls, name + ".xml")
                text = open(made).read()
                ET.fromstring(text)  # It reads as XML, or the import stops here.
                if "pathData" not in text:
                    sys.exit(f"{name} ({flavour}) came out with nothing to draw")
                credit = f"<!-- Catppuccin Icons ({flavour.capitalize()}), MIT: android/LICENSE-Catppuccin.txt. Made by script/file-icons.py. -->\n"
                open(os.path.join(out, name + ".xml"), "w").write(credit + text.strip() + "\n")


def icon_name(path):
    """`./icons/latte/folder_src.svg` -> `folder_src`."""
    return os.path.splitext(os.path.basename(path))[0]


def main(src):
    themes = json.load(open(os.path.join(src, "icon_themes/catppuccin-icons.json")))["themes"]
    latte = next(t for t in themes if t["name"] == "Catppuccin Latte")
    icons = {k: icon_name(v["path"]) for k, v in latte["file_icons"].items()}
    folders = {name: icon_name(v["collapsed"]) for name, v in latte["named_directory_icons"].items()}
    mapping = {
        # Matched against a file's whole name first, then its suffixes, longest first
        # (`a.component.ts`: `component.ts`, then `ts`).
        "names": {k: icons[v] for k, v in latte["file_stems"].items() if v in icons},
        "suffixes": {k: icons[v] for k, v in latte["file_suffixes"].items() if v in icons},
        # A folder's name -> its icon; `<icon>_open` is the open one.
        "folders": folders,
    }
    used = set(mapping["names"].values()) | set(mapping["suffixes"].values())
    used |= set(folders.values()) | {f + "_open" for f in folders.values()}
    used |= {"_file", "_folder", "_folder_open"}

    shutil.rmtree(MAC, ignore_errors=True)
    shutil.rmtree(IOS_ASSETS, ignore_errors=True)
    os.makedirs(IOS_ASSETS)
    json.dump({"info": {"author": "xcode", "version": 1}}, open(os.path.join(IOS_ASSETS, "Contents.json"), "w"), indent=2)
    missing = []
    for name in sorted(used):
        sources = {f: os.path.join(src, "icons", f, name + ".svg") for f in FLAVOURS}
        if not all(os.path.exists(p) for p in sources.values()):
            missing.append(name)
            continue
        imageset = os.path.join(IOS_ASSETS, f"fi-{name}.imageset")
        os.makedirs(imageset)
        images = []
        for flavour, appearance in FLAVOURS.items():
            svg = open(sources[flavour]).read()
            big = re.sub(r'(<svg[^>]*?)\swidth="16"\sheight="16"', rf'\1 width="{SIZE}" height="{SIZE}"', svg, count=1)
            os.makedirs(os.path.join(MAC, flavour), exist_ok=True)
            open(os.path.join(MAC, flavour, name + ".svg"), "w").write(big)
            # iOS keeps the 16-point original: the asset catalog scales vectors itself.
            open(os.path.join(imageset, f"{flavour}.svg"), "w").write(svg)
            image = {"filename": f"{flavour}.svg", "idiom": "universal"}
            if appearance == "dark":
                image["appearances"] = [{"appearance": "luminosity", "value": "dark"}]
            images.append(image)
        json.dump(
            {"images": images, "info": {"author": "xcode", "version": 1}, "properties": {"preserves-vector-representation": True}},
            open(os.path.join(imageset, "Contents.json"), "w"),
            indent=2,
        )
    known = used - set(missing)
    for key in ("names", "suffixes"):
        mapping[key] = {k: v for k, v in mapping[key].items() if v in known}
    mapping["folders"] = {k: v for k, v in mapping["folders"].items() if v in known and v + "_open" in known}
    text = json.dumps(mapping, separators=(",", ":"), sort_keys=True)
    open(os.path.join(MAC, "map.json"), "w").write(text)
    os.makedirs(os.path.dirname(IOS_MAP), exist_ok=True)
    open(IOS_MAP, "w").write(text)
    shutil.copy(os.path.join(src, "LICENSE"), os.path.join(MAC, "LICENSE"))
    write_android(src, sorted(known))
    os.makedirs(os.path.dirname(ANDROID_MAP), exist_ok=True)
    open(ANDROID_MAP, "w").write(text)
    shutil.copy(os.path.join(src, "LICENSE"), ANDROID_LICENSE)
    print(f"{len(known)} icons, {len(mapping['names'])} names, {len(mapping['suffixes'])} suffixes, {len(mapping['folders'])} folders")
    if missing:
        print("missing:", ", ".join(missing))


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(sys.argv[1])
