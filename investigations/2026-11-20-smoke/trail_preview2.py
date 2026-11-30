import sys, os
sys.path.insert(0, os.path.dirname(os.path.abspath(sys.argv[0])) if sys.argv[0] else ".")
import numpy as np
import trail_preview as T
from PIL import Image, ImageDraw, ImageFont

TOUCH = 0.8   # birth size >= 0.8 x the gap to the previous puff (soft disc: visibly touching)

def births(opt, d, v):
    t_time = T.every_time(d)
    if opt == "now":
        t = t_time
    else:
        t = max(min(t_time, 2.0 * T.SPACING_M / max(v, 1e-6)), 1.0 / T.MAX_RATE)
    frames = int(np.ceil(t * T.FPS - 1e-9)); step = frames / T.FPS
    a0 = T.alpha0(d); ratio = min(1.0, step / t_time)
    a0 *= {"now": 1.0, "real": ratio, "half": ratio ** 0.5, "dark": 1.0}[opt]
    gap = 0.5 * v * step
    s0 = 0.5 * d if opt == "now" else max(0.5 * d, TOUCH * gap)
    out, age = [], 0.0
    while age < T.LIFE:
        out.append((age, a0, s0)); age += step
    return out, step, gap

def render(opt, d, v):
    w, h = int(T.W_M * T.PX), int(T.H_M * T.PX)
    yy, xx = np.mgrid[0:h, 0:w]
    xm = (xx + 0.5) / T.PX - (T.W_M - 4.0); ym = (h - yy - 0.5) / T.PX
    img = np.zeros((h, w, 3))
    img[:] = np.array([0.46, 0.49, 0.56]) + (ym[..., None] / T.H_M) * np.array([-0.10, -0.10, -0.08])
    img[ym < 0.4] = (0.26, 0.25, 0.24)
    for k in range(-60, 8):
        x0 = k * 9.0
        img[(ym < 0.4) & (ym > 0.3) & (xm > x0) & (xm < x0 + 3.0)] = (0.85, 0.85, 0.8)
    img[(np.abs(xm) < 2.25) & (ym >= 0.4) & (ym < 1.5)] = (0.55, 0.12, 0.10)
    ps, step, gap = births(opt, d, v)
    for k, (age, a0, s0) in enumerate(sorted(ps, key=lambda p: -p[0])):
        x = T.ENGINE_X - 0.5 * v * age; y = T.ENGINE_Y + T.RISE * age; s = s0 + T.GROW * age
        fin = age / (0.2 * T.LIFE) if age < 0.2 * T.LIFE else 1.0
        fo = 1.0 if age <= T.FULL else max(0.0, 1.0 - (age - T.FULL) / T.FADEW)
        a = a0 * fin * fo; grey = 0.085 + 0.06 * np.sin(k * 2.3)
        cov = a * np.exp(-2.2 * ((xm - x) ** 2 + (ym - y) ** 2) / max(s, 0.05) ** 2)
        img = img * (1 - cov[..., None]) + grey * cov[..., None]
    return (np.clip(img, 0, 1) * 255).astype(np.uint8), len(ps), 1 / step, gap, a0

OPTS = [("now", "Now (installed): timer only - blobs"),
        ("half", "A: joined trail, medium (recommended)"),
        ("real", "B: joined trail, light (same smoke per second as now)"),
        ("dark", "C: joined trail, each puff as dark as now")]
font = ImageFont.load_default(size=17); small = ImageFont.load_default(size=13)
for kmh, name in ((100.0, "trail_options_100.png"), (60.0, "trail_options_60.png")):
    v = kmh / 3.6; cols = []
    for d in (0.6, 1.0):
        tiles = []
        for key, title in OPTS:
            a, n, rate, gap, a0 = render(key, d, v)
            im = Image.fromarray(a); dr = ImageDraw.Draw(im)
            dr.text((8, 6), title, fill=(255, 255, 255), font=font)
            dr.text((8, 28), f"{kmh:.0f} km/h, engine damage {d:.0%}: {rate:.1f} puffs/s, {gap:.1f} m apart, darkness {a0:.2f}, {n} alive", fill=(225, 225, 225), font=small)
            tiles.append(im)
        cols.append(tiles)
    tw, th = cols[0][0].size
    sheet = Image.new("RGB", (tw * 2 + 6, th * len(OPTS) + 4 * (len(OPTS) - 1)), (40, 40, 40))
    for c, tiles in enumerate(cols):
        for r, im in enumerate(tiles): sheet.paste(im, (c * (tw + 6), r * (th + 4)))
    sheet.save(name); print(name, sheet.size)
