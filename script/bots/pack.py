#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.10"
# dependencies = ["pillow>=11", "numpy"]
# ///
"""Pack the bots' frames into Trek's assets.

    uv run script/bots/pack.py <folder of <character>-<outfit>-<pose>.png>

Each frame becomes a 256 px WebP in crates/trek-assets/assets/bots/. `blink`, `left` and `right`
are `open` with other eyes, so only the eyes are kept: a patch with soft edges on an empty picture,
laid over `open`. A character with a frame missing is left as it is.
"""
import sys
from pathlib import Path

import numpy as np
from PIL import Image, ImageFilter

SIDE, QUALITY = 256, 82
CHARACTERS = "kitten bunny bear axolotl dragon yeti fox frog".split()
POSES = "open happy asleep busy needs-you thinking sad patted delivering".split()
EYES = "blink left right".split()
OUT = Path(__file__).resolve().parents[2] / "crates/trek-assets/assets/bots"


def small(path):
    # Premultiplied, so the edge of the fur doesn't pick up the colour behind it.
    a = np.asarray(Image.open(path).convert("RGBA")).astype(np.float32) / 255
    a = np.dstack([a[..., :3] * a[..., 3:], a[..., 3]])
    planes = [Image.fromarray(a[..., i]).resize((SIDE, SIDE), Image.LANCZOS) for i in range(4)]
    a = np.clip(np.dstack([np.asarray(p) for p in planes]), 0, 1)
    rgb = np.clip(a[..., :3] / np.maximum(a[..., 3:], 1 / 255), 0, 1)
    return np.dstack([rgb, a[..., 3]])


def picture(a):
    return Image.fromarray((a * 255).round().astype("uint8"))


def patch(frame, base):
    """The part of `frame` that differs from `base`, on an empty picture."""
    moved = np.abs(frame[..., :3] * frame[..., 3:] - base[..., :3] * base[..., 3:]).max(-1) > 0.02
    mask = Image.fromarray((moved * 255).astype("uint8")).filter(ImageFilter.MedianFilter(3))
    mask = mask.filter(ImageFilter.MaxFilter(9)).filter(ImageFilter.GaussianBlur(1.5))
    soft = np.asarray(mask).astype(np.float32) / 255
    soft = np.where(soft < 1 / 64, 0, soft * frame[..., 3])
    return np.dstack([frame[..., :3] * (soft > 0)[..., None], soft])


def main(source):
    OUT.mkdir(parents=True, exist_ok=True)
    total = 0
    for name in (f"{c}-{o}" for c in CHARACTERS for o in ("plain", "dressed")):
        missing = [p for p in POSES + EYES if not (source / f"{name}-{p}.png").exists()]
        if missing:
            print(f"{name}: not packed, missing {', '.join(missing)}")
            continue
        for old in OUT.glob(f"{name}-*.webp"):
            old.unlink()
        base = small(source / f"{name}-open.png")
        size = 0
        for pose in POSES + EYES:
            image = small(source / f"{name}-{pose}.png")
            if pose in EYES:
                image = patch(image, base)
            path = OUT / f"{name}-{pose}.webp"
            picture(image).save(path, "WEBP", quality=QUALITY, alpha_quality=90, method=6)
            size += path.stat().st_size
        total += size
        print(f"{name}: {size / 1024:.0f} KB")
    print(f"all: {total / 1e6:.2f} MB")


if __name__ == "__main__":
    if len(sys.argv) != 2:
        sys.exit(__doc__)
    main(Path(sys.argv[1]).expanduser())
