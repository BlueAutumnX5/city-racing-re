"""Damaged-engine smoke behind a MOVING car, side view (2026-11-20; player: "a bit sparse now ... I hate when I see a
black blob separated when the damaged car is in fast pace").

The puff rules are the installed ones (racemod linger part 3, 0x00434a08..0x00434b45 + 0x0041cb30): a puff when the
car's timer passes (0.3 - 0.25 d) x 3 s (the timer counts whole frames, 60 fps here), born at the engine 1.1 m up,
size (radius here) 0.5 d growing 0.35 m/s, thrown with HALF the car's velocity + 1 m/s up (0x00434a8f: +0xc20 = the
body's linear velocity, 0x004536bf), no drag (0x0041cc17: pos += vel x dt), alpha 0.65 (d - 0.25) / 0.75 x
min(1.186, 1.872 - 1.372 d), fades in over the first 20 % of its life, full for 1 s, then fades over 5 s (life 6 s).
So two puffs in a row land 0.5 x v x interval apart. The options only change WHEN a puff is born and how dark it is.
A sketch for comparing options, not a screenshot.
Usage: trail_preview.py [out.png]"""
import os
import sys

import numpy as np
from PIL import Image, ImageDraw, ImageFont

OUT = sys.argv[1] if len(sys.argv) > 1 else os.path.join(os.path.dirname(os.path.abspath(__file__)), "trail_options.png")
W_M, H_M, PX = 48.0, 11.0, 19          # 48 m of road behind the car, 11 m up
FPS = 60.0
LIFE, FULL, FADEW = 6.0, 1.0, 5.0
GROW, RISE, ENGINE_X, ENGINE_Y = 0.35, 1.0, 1.4, 1.1
SPACING_M = 1.0                        # the new rule: a puff at least every SPACING_M between puffs
MAX_RATE = 20.0                        # and at most 20 puffs a second per car (the pool holds 256 for everything)


def every_time(d):
    return (0.3 - 0.25 * d) * 3.0


def alpha0(d):
    return 0.65 * (d - 0.25) / 0.75 * min(1.186, 1.872 - 1.372 * d)


def births(opt, d, v):
    """ages of the puffs alive now (newest first) and each one's alpha at birth"""
    t_time = every_time(d)
    if opt == "now":
        t = t_time
    else:
        t_space = 2.0 * SPACING_M / max(v, 1e-6)       # gap = 0.5 v t
        t = max(min(t_time, t_space), 1.0 / MAX_RATE)
    frames = int(np.ceil(t * FPS - 1e-9))              # the timer fires on the first frame past the interval
    step = frames / FPS
    a0 = alpha0(d)
    if opt == "light":                                 # same smoke per second: lighter puffs when they come oftener
        a0 *= min(1.0, step / t_time)
    out, age = [], 0.0
    while age < LIFE:
        out.append((age, a0))
        age += step
    return out, step


def render(opt, d, v):
    w, h = int(W_M * PX), int(H_M * PX)
    yy, xx = np.mgrid[0:h, 0:w]
    xm = (xx + 0.5) / PX - (W_M - 4.0)                 # car centre 4 m from the right edge, x < 0 = behind it
    ym = (h - yy - 0.5) / PX
    img = np.zeros((h, w, 3))
    img[:] = np.array([0.46, 0.49, 0.56]) + (ym[..., None] / H_M) * np.array([-0.10, -0.10, -0.08])
    img[ym < 0.4] = (0.26, 0.25, 0.24)
    for k in range(-60, 8):                            # lane marks, 3 m dash / 6 m gap, so the speed reads
        x0 = k * 9.0
        img[(ym < 0.4) & (ym > 0.3) & (xm > x0) & (xm < x0 + 3.0)] = (0.85, 0.85, 0.8)
    img[(np.abs(xm) < 2.25) & (ym >= 0.4) & (ym < 1.5)] = (0.55, 0.12, 0.10)
    ps, step = births(opt, d, v)
    k = 0
    for age, a0 in sorted(ps, key=lambda p: -p[0]):    # oldest first
        x = ENGINE_X - 0.5 * v * age
        y = ENGINE_Y + RISE * age
        s = 0.5 * d + GROW * age
        fin = age / (0.2 * LIFE) if age < 0.2 * LIFE else 1.0
        fo = 1.0 if age <= FULL else max(0.0, 1.0 - (age - FULL) / FADEW)
        a = a0 * fin * fo
        grey = 0.085 + 0.06 * np.sin(k * 2.3)
        k += 1
        r2 = ((xm - x) ** 2 + (ym - y) ** 2) / max(s, 0.05) ** 2
        cov = a * np.exp(-2.2 * r2)
        img = img * (1 - cov[..., None]) + grey * cov[..., None]
    rate = 1.0 / step
    return (np.clip(img, 0, 1) * 255).astype(np.uint8), len(ps), rate, 0.5 * v * step


OPTIONS = [("now", "Now (installed): a puff on a timer only"),
           ("light", "A: a puff every 1 m, each lighter - same smoke per second (recommended)"),
           ("dark", "B: a puff every 1 m, each as dark as now")]


def main():
    font = ImageFont.load_default(size=17)
    small = ImageFont.load_default(size=13)
    v = 100.0 / 3.6
    cols = []
    for d in (0.6, 1.0):
        tiles = []
        for key, title in OPTIONS:
            a, n, rate, gap = render(key, d, v)
            im = Image.fromarray(a)
            dr = ImageDraw.Draw(im)
            dr.text((8, 6), title, fill=(255, 255, 255), font=font)
            dr.text((8, 28), f"100 km/h, engine damage {d:.0%}: {rate:.1f} puffs/s, {gap:.1f} m apart, {n} alive",
                    fill=(225, 225, 225), font=small)
            tiles.append(im)
        cols.append(tiles)
    tw, th = cols[0][0].size
    sheet = Image.new("RGB", (tw * 2 + 6, th * len(OPTIONS) + 4 * (len(OPTIONS) - 1)), (40, 40, 40))
    for c, tiles in enumerate(cols):
        for r, im in enumerate(tiles):
            sheet.paste(im, (c * (tw + 6), r * (th + 4)))
    sheet.save(OUT)
    print(OUT, sheet.size)
    # the numbers for the modal
    for kmh in (0.0, 60.0, 100.0, 150.0):
        vv = kmh / 3.6
        for d in (0.3, 0.6, 1.0):
            row = []
            for key, _ in OPTIONS:
                ps, step = births(key, d, vv)
                row.append(f"{key}: {1 / step:4.1f}/s gap {0.5 * vv * step:4.1f} m a {ps[0][1]:.3f} alive {len(ps):3d}")
            print(f"{kmh:5.0f} km/h d {d:.1f} | " + " | ".join(row))


if __name__ == "__main__":
    main()
