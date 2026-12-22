#!/usr/bin/env -S uv run --script
# /// script
# requires-python = ">=3.10"
# dependencies = ["pillow>=11", "numpy", "opencv-python-headless"]
# ///
"""Bake each character's eyes for the puppets on the empty Bots page (crates/trek-puppet).

    uv run script/bots/eyes.py <folder of <character>-<outfit>-<pose>.png> [<character>-<outfit> ...]

Without names it bakes the dressed eight, the ones that page shows. From a picture's full-size
`open` and `blink` frames this finds each eye: the ball, the iris and
where it can go, the white behind the iris, and the line the lids meet on. It writes them at the
app's 256 px to crates/trek-assets/assets/bots/<character>-<outfit>.eyes: a few numbers and the
three lid curves for each eye, then its pixels as one lossless WebP (`unpack` in
crates/trek-app/src/bots/cast.rs reads it back into what `trek_puppet::Eyes` takes).
"""
import io
import struct
import sys
from pathlib import Path

import cv2
import numpy as np
from PIL import Image

CHARACTERS = "kitten bunny bear axolotl dragon yeti fox frog".split()
OUT = Path(__file__).resolve().parents[2] / "crates/trek-assets/assets/bots"
# An iris is the big dark blob in the eye: darker than this. The yeti's has a lighter ring.
DARK = {"yeti": 0.46}
# Glasses whose frame crosses the eye itself.
FRAME_OVER_THE_EYE = {"frog-dressed"}


def ell(k):
    return cv2.getStructuringElement(cv2.MORPH_ELLIPSE, (k, k))


def blur(a, sigma):
    return cv2.GaussianBlur(a, (0, 0), sigma)


def find(o, b, dark, frame):
    """The eyes of a picture: `o` open and `b` shut, both RGBA floats, 512 px. Left one first."""
    d = (np.abs(o - b).max(-1) > 0.05).astype(np.uint8)
    d = cv2.morphologyEx(d, cv2.MORPH_OPEN, np.ones((3, 3), np.uint8))
    n, lab, st, cen = cv2.connectedComponentsWithStats(d)
    comps = sorted([i for i in range(1, n) if st[i, 4] > 1500], key=lambda i: cen[i][0])
    assert len(comps) == 2, [st[i] for i in range(1, n)]
    hsv = cv2.cvtColor((o[..., :3] * 255).astype(np.uint8), cv2.COLOR_RGB2HSV).astype(np.float32) / 255
    sat, val = hsv[..., 1], hsv[..., 2]
    eyes = []
    for i in comps:
        x0, y0, w, h, _ = st[i]
        X0, Y0, X1, Y1 = x0 - 8, y0 - 8, x0 + w + 8, y0 + h + 8
        D = cv2.dilate((lab[Y0:Y1, X0:X1] == i).astype(np.uint8), np.ones((5, 5), np.uint8))
        D = cv2.morphologyEx(D, cv2.MORPH_CLOSE, np.ones((9, 9), np.uint8))
        sv, vv = sat[Y0:Y1, X0:X1], val[Y0:Y1, X0:X1]
        yy, xx = np.mgrid[0 : Y1 - Y0, 0 : X1 - X0].astype(np.float32)
        # The iris: the big dark blob (the rim around the eye is dark too, and thin).
        blob = ((vv < dark) & (D > 0)).astype(np.uint8)
        blob = cv2.morphologyEx(blob, cv2.MORPH_OPEN, ell(11))
        _, ll, ss, _ = cv2.connectedComponentsWithStats(blob)
        blob = (ll == 1 + np.argmax(ss[1:, 4])).astype(np.uint8)
        irf = np.zeros_like(blob)
        cv2.fillConvexPoly(irf, cv2.convexHull(np.argwhere(blob > 0)[:, ::-1].astype(np.int32)), 1)
        # The white of the eye, next to it.
        near = cv2.dilate(irf, ell(61))
        white = ((sv < 0.13) & (vv > 0.5) & (D > 0) & (near > 0) & (irf == 0)).astype(np.uint8)
        white = cv2.morphologyEx(white, cv2.MORPH_OPEN, ell(3))
        nn, ll, ss, _ = cv2.connectedComponentsWithStats(white)
        white = np.isin(ll, [j for j in range(1, nn) if ss[j, 4] > 40]).astype(np.uint8)
        # Its true edge is where dark meets white; where it meets the rim it is cut off.
        edge = (cv2.dilate(irf, ell(3)) - irf > 0) & (cv2.dilate(white, ell(5)) > 0)
        py, px = np.where(edge)
        sol = np.linalg.lstsq(np.c_[2 * px, 2 * py, np.ones(len(px))], px**2 + py**2, rcond=None)[0]
        icx, icy = sol[0], sol[1]
        ir = float(np.sqrt(sol[2] + icx * icx + icy * icy)) - 0.8
        ball = np.zeros_like(white)
        cv2.fillConvexPoly(ball, cv2.convexHull(np.argwhere((white > 0) | (irf > 0))[:, ::-1].astype(np.int32)), 1)
        E = blur(ball.astype(np.float32), 0.8)
        ys, xs = np.where(ball > 0)
        ecx, ecy, er = xs.mean(), ys.mean(), np.sqrt(len(xs) / np.pi)
        dist = np.hypot(xx - icx, yy - icy)
        ia = np.clip(ir + 0.2 - dist, 0, 1)
        # How far the iris can go each way before the rim: left, right, up, down.
        room = (
            max(icx - ir - xs.min(), 0.0),
            max(xs.max() - icx - ir, 0.0),
            max(icy - ir - ys.min(), 0.0),
            max(ys.max() - icy - ir, 0.0),
        )
        sub = o[Y0:Y1, X0:X1, :3].copy()
        # The white behind the iris: spread from the white there is, never from fur.
        known = ((white > 0) & (dist > ir + 4.5) & (cv2.erode(ball, ell(5)) > 0)).astype(np.float32)
        fill, got = np.zeros_like(sub), np.zeros(known.shape, np.float32)
        for sigma in (5.0, 10.0, 20.0, 40.0):
            num, den = blur(sub * known[..., None], sigma), blur(known, sigma)
            w = np.clip(den / 0.08, 0, 1) * (1 - got)
            fill += w[..., None] * num / np.maximum(den, 1e-5)[..., None]
            got += w
        fill = blur(fill, 2.0)
        soft = (np.clip((blur(known, 3.0) - 0.5) * 2, 0, 1) * known)[..., None]
        scl = sub * soft + fill * (1 - soft)
        # The part of the iris the rim hides has no pixels of its own: carry its edge colour out.
        seen = ((cv2.erode(ball, ell(5)) > 0) & (dist < ir + 0.5)).astype(np.float32)
        n2, d2 = blur(sub * seen[..., None], 3.0), blur(seen, 3.0)
        sub = np.where(seen[..., None] > 0, sub, n2 / np.maximum(d2, 1e-4)[..., None])
        # Lids, from the shut picture.
        bl, front = b[Y0:Y1, X0:X1, :3], np.zeros(D.shape, np.float32)
        if frame:
            # What is the same open and shut stays where it is, in front, and the lid that
            # slides behind it has no frame of its own.
            f = ((np.abs(o - b).max(-1)[Y0:Y1, X0:X1] < 0.05) & (D > 0)).astype(np.uint8)
            f = cv2.morphologyEx(f, cv2.MORPH_OPEN, ell(3))
            front = np.clip(blur(cv2.dilate(f, ell(3)).astype(np.float32), 0.8) * 1.5, 0, 1)
            bl = cv2.inpaint((bl * 255).astype(np.uint8), cv2.dilate(f, ell(7)), 5, cv2.INPAINT_TELEA)
            bl = bl.astype(np.float32) / 255
            E = E * (1 - front)
        cols, lash, lum = np.arange(X1 - X0), np.full(X1 - X0, np.nan), bl.mean(-1)
        # The lash is a thin dark line across the lower part of the shut eye. The rim round the
        # eye is dark too, but broad and soft, so look for what is darker than its surroundings.
        ridge = blur(lum, 5.0) - blur(lum, 1.3)
        for c in cols:
            r = np.where(D[:, c] > 0)[0]
            if len(r) < 6:
                continue
            r0 = max(r[0], int(ecy - 0.3 * er))
            seg = ridge[r0 : r[-1] + 1, c]
            if len(seg) >= 4 and seg.max() > 0.012:
                lash[c] = r0 + int(np.argmax(seg))
        ok = ~np.isnan(lash)
        sel = ok & (cols >= cols[ok][0] + 3) & (cols <= cols[ok][-1] - 3)
        # A crease or a frame is dark in some columns too: the lash is the gentle curve most
        # columns agree on.
        cx, cy = cols[sel].astype(np.float64), lash[sel].astype(np.float64)
        rng, best = np.random.RandomState(7), (-1, None)
        for _ in range(400):
            pick = rng.choice(len(cx), 3, replace=False)
            if np.ptp(cx[pick]) < 0.3 * np.ptp(cx):
                continue
            curve = np.polyfit(cx[pick], cy[pick], 2)
            if abs(curve[0]) > 0.6 / er:
                continue
            hits = int((np.abs(np.polyval(curve, cx) - cy) < 1.6).sum())
            if hits > best[0]:
                best = (hits, curve)
        keep = np.abs(np.polyval(best[1], cx) - cy) < 2.2
        lash = np.polyval(np.polyfit(cx[keep], cy[keep], 2), cols).astype(np.float32)
        big, top, bottom = cv2.dilate(ball, ell(7)), lash.copy(), lash.copy()
        for c in cols:
            r = np.where(big[:, c] > 0)[0]
            if len(r):
                top[c], bottom[c] = min(r[0], lash[c]), max(r[-1], lash[c])
        top, bottom = (blur(a.reshape(1, -1), 2.5).ravel() for a in (top, bottom))
        eyes.append(
            dict(
                box=(X0, Y0, X1, Y1), c=(ecx, ecy), r=er, ic=(icx, icy), ir=ir, room=room,
                top=top, bottom=bottom, lash=lash, iris=sub, ia=ia, white=scl, ball=E,
                eye=blur(D.astype(np.float32), 1.6) * (1 - front),
                inside=blur(big.astype(np.float32), 1.5), shut=bl,
            )
        )  # fmt: skip
    return eyes


def half(a):
    """2x2 area average of an (H, W[, C]) array with even sides."""
    a = a.astype(np.float32)
    return (a[0::2, 0::2] + a[1::2, 0::2] + a[0::2, 1::2] + a[1::2, 1::2]) / 4


def u8(a):
    return (np.clip(a, 0, 1) * 255 + 0.5).astype(np.uint8)


def bake(eyes):
    """The eyes at half size, as the file's bytes."""
    blob = [b"TPE2", struct.pack("<I", len(eyes))]
    for e in eyes:
        X0, Y0, X1, Y1 = e["box"]
        # Grow the box to even corners, so two pixels of the frame are one of the app's.
        sx, sy = X0 % 2, Y0 % 2
        X0, Y0 = X0 - sx, Y0 - sy
        ex, ey = (X1 - X0) % 2, (Y1 - Y0) % 2
        w, h = (X1 + ex - X0) // 2, (Y1 + ey - Y0) // 2

        def pad(a):
            return np.pad(a, ((sy, ey), (sx, ex)) + ((0, 0),) * (a.ndim - 2), mode="edge")

        def pos(v, shift):
            return (v + shift - 0.5) / 2

        def curve(c):
            return pos(half(np.repeat(np.pad(c, (sx, ex), mode="edge")[None, :], 2, 0))[0], sy)

        rl, rr, ru, rd = e["room"]
        blob.append(struct.pack("<4i", X0 // 2, Y0 // 2, w, h))
        blob.append(
            struct.pack(
                "<10f", pos(e["c"][0], sx), pos(e["c"][1], sy), e["r"] / 2,
                pos(e["ic"][0], sx), pos(e["ic"][1], sy), e["ir"] / 2, rl / 2, rr / 2, ru / 2, rd / 2,
            )
        )  # fmt: skip
        for c in (e["top"], e["bottom"], e["lash"]):
            blob.append(curve(c).astype("<f4").tobytes())
        plane = lambda k: u8(half(pad(e[k])))  # noqa: E731
        # Four pictures, one under the other: the iris and how much of it, the white and how
        # much ball, the shut eye and how much eye at all, and what is inside the ball.
        rows = [
            np.dstack([plane("iris"), plane("ia")]),
            np.dstack([plane("white"), plane("ball")]),
            np.dstack([plane("shut"), plane("eye")]),
            np.dstack([plane("inside")] * 3 + [np.full((h, w), 255, np.uint8)]),
        ]
        packed = io.BytesIO()
        Image.fromarray(np.vstack(rows), "RGBA").save(packed, "WEBP", lossless=True, quality=100, method=6, exact=True)
        back = np.asarray(Image.open(io.BytesIO(packed.getvalue())).convert("RGBA"))
        assert (back == np.vstack(rows)).all()
        # The sum of what a reader should get, so a reader that gets something else knows.
        plain = np.concatenate([rows[0], rows[1], rows[2][..., 3:], rows[3][..., :1], rows[2][..., :3]], -1)
        blob.append(struct.pack("<II", int(plain.astype(np.uint64).sum()) & 0xFFFFFFFF, len(packed.getvalue())))
        blob.append(packed.getvalue())
    return b"".join(blob)


def main():
    frames = Path(sys.argv[1])
    names = sys.argv[2:] or [f"{c}-dressed" for c in CHARACTERS]
    for name in names:
        read = lambda pose: np.asarray(Image.open(frames / f"{name}-{pose}.png").convert("RGBA")).astype(np.float32) / 255  # noqa: E731
        o, b = read("open"), read("blink")
        assert o.shape == (512, 512, 4), o.shape
        eyes = find(o, b, DARK.get(name.split("-")[0], 0.36), name in FRAME_OVER_THE_EYE)
        blob = bake(eyes)
        (OUT / f"{name}.eyes").write_bytes(blob)
        print(name, len(blob), "bytes;", "; ".join(f"ball r {e['r'] / 2:.1f}, iris r {e['ir'] / 2:.1f}" for e in eyes))


if __name__ == "__main__":
    main()
