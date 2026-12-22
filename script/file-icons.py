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
needed). It moves transforms into the path data; this script first turns circles, ellipses and
rectangles into paths and scales stroke widths by their transforms, which the converter misses.
"""

import json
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


def shape_path(m):
    """A circle, ellipse or rectangle as the same `<path>`: svg2vectordrawable leaves circles,
    ellipses and rounded rectangles out of what it draws."""
    tag, attrs = m.group(1), m.group(2)
    a = dict(re.findall(r'([a-zA-Z-]+)="([^"]*)"', attrs))
    num = lambda k, d=0.0: float(a.pop(k, d))
    if tag == "rect":
        x, y, w, h = num("x"), num("y"), num("width"), num("height")
        rx = a.get("rx", a.get("ry"))
        ry = a.get("ry", a.get("rx"))
        a.pop("rx", None), a.pop("ry", None)
        rx, ry = min(float(rx or 0), w / 2), min(float(ry or 0), h / 2)
        if rx == 0 or ry == 0:
            d = f"M{x} {y}h{w}v{h}h{-w}z"
        else:
            d = (f"M{x + rx} {y}h{w - 2 * rx}a{rx} {ry} 0 0 1 {rx} {ry}v{h - 2 * ry}a{rx} {ry} 0 0 1 {-rx} {ry}"
                 f"h{-(w - 2 * rx)}a{rx} {ry} 0 0 1 {-rx} {-ry}v{-(h - 2 * ry)}a{rx} {ry} 0 0 1 {rx} {-ry}z")
    else:
        cx, cy = num("cx"), num("cy")
        if tag == "circle":
            rx = ry = num("r")
        else:
            rx, ry = num("rx"), num("ry")
        d = f"M{cx - rx} {cy}a{rx} {ry} 0 1 0 {2 * rx} 0a{rx} {ry} 0 1 0 {-2 * rx} 0z"
    rest = "".join(f' {k}="{v}"' for k, v in a.items())
    return f'<path d="{d}"{rest}'


def transform_scale(transform):
    """How much a transform list scales lengths: the root of its matrix's determinant."""
    scale = 1.0
    for kind, args in re.findall(r"(\w+)\s*\(([^)]*)\)", transform or ""):
        n = [float(v) for v in re.split(r"[\s,]+", args.strip()) if v]
        if kind == "matrix" and len(n) == 6:
            scale *= abs(n[0] * n[3] - n[1] * n[2]) ** 0.5
        elif kind == "scale" and n:
            scale *= abs(n[0] * (n[1] if len(n) > 1 else n[0])) ** 0.5
    return scale


SVG_NS = "http://www.w3.org/2000/svg"
DRAWN = {f"{{{SVG_NS}}}{tag}" for tag in ("path", "line", "polyline", "polygon")}


def scaled_strokes(svg):
    """svg2vectordrawable moves a transform into the path data but keeps the stroke width as
    written, so a stroke under a scaling transform comes out too wide. Each drawn element gets the
    stroke width it has on screen instead."""
    if "transform=" not in svg or "stroke" not in svg:
        return svg
    ET.register_namespace("", SVG_NS)
    ET.register_namespace("xlink", "http://www.w3.org/1999/xlink")
    root = ET.fromstring(svg)
    changed = False

    def walk(node, width, scale):
        nonlocal changed
        width = float(node.get("stroke-width", width))
        scale *= transform_scale(node.get("transform"))
        if node.tag in DRAWN and abs(scale - 1) > 1e-6:
            node.set("stroke-width", f"{width * scale:.4g}")
            changed = True
        for child in node:
            walk(child, width, scale)

    walk(root, 1.0, 1.0)
    return ET.tostring(root, encoding="unicode") if changed else svg


def for_android(svg):
    """The SVG as svg2vectordrawable takes it: its circles, ellipses and rectangles as paths, and
    stroke widths as drawn."""
    return scaled_strokes(re.sub(r"<(circle|ellipse|rect)\b([^>]*?)(?=\s*/?>)", shape_path, svg))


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
