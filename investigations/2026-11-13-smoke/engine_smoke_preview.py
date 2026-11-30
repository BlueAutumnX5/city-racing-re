"""Damaged-engine smoke, side-view preview of the options (2026-11-13 night; player's picture: a broken-down car under
a black 12 m column - "a vapor chamber leaking ... Reactor 4 meltdown").

The puff rules are the game's (0x00434a08..0x00434b45 emits, 0x0041cb30 moves): one puff every 0.3 - 0.25 d s, size
0.5 d growing `growth` m/s, velocity car x 0.5 + 2 m/s up (a parked wreck: straight up), black (+ rand 0..0.17 grey),
alpha 0.65 (d - 0.25) / 0.75; the first 20 % of a puff's life fades in (0x0041cd5e). The fade after that is RUN
through the game's own code in Unicorn: the stock half-life rule (stock build) and the linger rule (patched build),
via enginesmokecheck.M. Puffs are drawn as soft discs, radius = size, blended over each other like the game's
alpha blend. A sketch for comparing options, not a screenshot.
Usage: engine_smoke_preview.py [out.png]
"""
import os
import struct
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFont

WORK = r"D:\Projects Overflow\City Racing Work"
sys.path.insert(0, WORK)
import enginesmokecheck as esc  # noqa: E402

W_M, H_M, PX = 16.0, 16.0, 30          # view 16 m x 16 m, 30 px per metre
OUT = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(os.path.abspath(__file__)),
                                                           "engine_smoke_options.png")


def fb(x):
    return struct.unpack("<I", struct.pack("<f", x))[0]


STOCK, PAT = esc.M(False), esc.M(True)


def fade(opt, age, life):
    """the game's own alpha factor at this age (after the 20 % fade-in, which the caller applies)"""
    if opt["rule"] == "stock":
        return STOCK.alpha(fb(life), age, 1.0)
    full, fw = opt["full"], opt["fadew"]
    return 1.0 if age <= full else max(0.0, 1.0 - (age - full) / fw)


def puffs(opt, d):
    life = opt["life"](d)
    every = (0.3 - 0.25 * d) * opt["every_x"]
    out = []
    a = 0.0
    k = 0
    while a < life:
        k0 = a / (0.2 * life) if a < 0.2 * life else 1.0
        ax = opt["alpha_x"](d) if callable(opt["alpha_x"]) else opt["alpha_x"]
        alpha = 0.65 * (d - 0.25) / 0.75 * ax * k0 * fade(opt, a, life)
        size = 0.5 * d + opt["growth"] * a
        y = 1.1 + opt["rise"] * a
        grey = 0.085 + 0.06 * np.sin(k * 2.3)   # the game's rand 0..0.17 on the colour
        out.append((y, size, alpha, grey))
        a += every
        k += 1
    return out, life, every


def render(opt, d):
    w, h = int(W_M * PX), int(H_M * PX)
    yy, xx = np.mgrid[0:h, 0:w]
    xm = (xx + 0.5) / PX - W_M / 2
    ym = (h - yy - 0.5) / PX
    # dusk sky (black smoke shows), darker ground
    img = np.zeros((h, w, 3))
    img[:] = np.array([0.42, 0.45, 0.52]) + (ym[..., None] / H_M) * np.array([-0.12, -0.12, -0.10])   # dusk
    ground = ym < 0.4
    img[ground] = (0.25, 0.23, 0.20)
    # the car (4.5 m x 1.4 m) and a 1.8 m person for scale
    car = (np.abs(xm) < 2.25) & (ym >= 0.4) & (ym < 1.5)
    img[car] = (0.55, 0.12, 0.10)
    man = (np.abs(xm - 4.2) < 0.25) & (ym >= 0.4) & (ym < 2.2)
    img[man] = (0.75, 0.70, 0.60)
    ps, life, every = puffs(opt, d)
    for y, s, a, g in sorted(ps, key=lambda p: -p[0]):     # far / old first is irrelevant side-on; draw old first
        r2 = (xm ** 2 + (ym - y) ** 2) / max(s, 0.05) ** 2
        cov = a * np.exp(-2.2 * r2)                          # soft round puff
        img = img * (1 - cov[..., None]) + g * cov[..., None]
    return (np.clip(img, 0, 1) * 255).astype(np.uint8), len(ps), life, every


OPTIONS = [
    dict(key="stock", title="Original game", rule="stock", life=lambda d: 1.5 - d, growth=1.0, rise=2.0,
         alpha_x=1.0, every_x=1.0),
    dict(key="now", title="Now (installed): 6 s, 20 puffs/s", rule="linger", life=lambda d: 6.0, full=1.0, fadew=5.0,
         growth=1.0, rise=2.0, alpha_x=1.0, every_x=1.0),
    dict(key="A", title="A: 6 s, thin trail", rule="linger", life=lambda d: 6.0, full=1.0, fadew=5.0,
         growth=0.35, rise=1.0, alpha_x=0.5, every_x=3.0),
    dict(key="B", title="B: 6 s, game's growth, sparse", rule="linger", life=lambda d: 6.0, full=1.0, fadew=5.0,
         growth=1.0, rise=2.0, alpha_x=0.3, every_x=4.0),
    dict(key="final", title="Built: A, 50 % as dark as the original", rule="linger", life=lambda d: 6.0, full=1.0,
         fadew=5.0, growth=0.35, rise=1.0, alpha_x=lambda d: min(1.186, 1.872 - 1.372 * d), every_x=3.0),
    dict(key="C", title="C: 3 s, light", rule="linger", life=lambda d: 3.0, full=0.5, fadew=2.5,
         growth=0.5, rise=1.5, alpha_x=0.6, every_x=2.0),
]


SHOW = sys.argv[2].split(',') if len(sys.argv) > 2 else ['stock', 'now', 'A', 'B', 'C']


def main():
    font = ImageFont.load_default(size=18)
    small = ImageFont.load_default(size=14)
    rows = []
    for d in (1.0, 0.5):
        tiles = []
        for opt in [o for o in OPTIONS if o['key'] in SHOW]:
            a, n, life, every = render(opt, d)
            im = Image.fromarray(a)
            dr = ImageDraw.Draw(im)
            dr.text((8, 6), opt["title"], fill=(255, 255, 255), font=font)
            dr.text((8, 30), f"engine damage {d:.0%}: {n} puffs alive, 1 every {every:.2f} s, life {life:g} s",
                    fill=(210, 210, 210), font=small)
            tiles.append(im)
        rows.append(tiles)
    tw, th = rows[0][0].size
    sheet = Image.new("RGB", (tw * len(tiles) + 4 * (len(tiles) - 1), th * 2 + 4), (60, 60, 60))
    for r, tiles in enumerate(rows):
        for c, im in enumerate(tiles):
            sheet.paste(im, (c * (tw + 4), r * (th + 4)))
    sheet.save(OUT)
    print(OUT, sheet.size)


if __name__ == "__main__":
    main()
