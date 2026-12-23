"""The window's three title-bar buttons, as an active window has them.

lights.py ACTIVE OUT_DIR PICTURE...

The test window is never the key window, so macOS draws its three buttons grey. Each PICTURE (a
2x capture of the whole window) is written to OUT_DIR with the buttons of ACTIVE, a capture of an
active Trek window in the same theme, at the same place. Nothing else in the picture changes: it
is the one retouch in the home page's pictures.
"""
import os
import sys
from PIL import Image

# The buttons in 2x pixels from the window's top-left corner: 28 wide, at x 18, 64 and 110, y 18
# (as compose3.py measured them), with a margin of title bar around them.
BOX = (14, 14, 142, 50)

active, out, pictures = sys.argv[1], sys.argv[2], sys.argv[3:]
lights = Image.open(active).convert("RGB").crop(BOX)
os.makedirs(out, exist_ok=True)
for path in pictures:
    im = Image.open(path).convert("RGB")
    here = im.crop(BOX)
    # The title bar around the buttons must be the same in both, or the patch would show.
    w, h = here.size
    edge = [(x, y) for x in range(w) for y in (0, h - 1)] + [(x, y) for y in range(h) for x in (0, w - 1)]
    off = max(abs(a - b) for p in edge for a, b in zip(here.getpixel(p), lights.getpixel(p)))
    if off > 6:
        sys.exit(f"{path}: its title bar differs from {active} by {off}; take ACTIVE again in this theme")
    im.paste(lights, BOX[:2])
    im.save(os.path.join(out, os.path.basename(path)))
