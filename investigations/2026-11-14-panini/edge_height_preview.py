r"""edge_height_preview.py - "keep this change, but make the buildings on the edges not tall, and the middle not squished"
(player 2026-11-14). The control panel's street (crpanel._scene: buildings both sides, lamp posts, a building ahead) plus a
box for the player's car rear (lines ACROSS the view) at the bottom centre, through:
  hard   - installed: output height = the flat render's y/z (across lines straight everywhere)
  blendS - hard in the middle; from AZ0 on, the height fades toward plain Panini's S y / rho at strength S at the edge
  plain  - plain Panini (across lines bend; the edges show 1.84x more height)
Every candidate keeps the same horizontal Panini x, so the middle is identical (not squished).
"""
import math
import os
import sys

from PIL import Image, ImageDraw

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import crpanel
import panini

FOV, VFOV = 160.0, 120.0
D = panini.d_for_vertical(FOV, VFOV)
P = panini.params(FOV, D)
W, H = 960, 540
SC = (W / 2) / P["xe"]
AZ0 = math.radians(30.0)
EDGE = P["phi"]
OUT = os.path.dirname(os.path.abspath(__file__))


def weight(az, s):
    a = min(max((abs(az) - AZ0) / (EDGE - AZ0), 0.0), 1.0)
    return s * a * a * (3 - 2 * a)


def make_proj(mode, s=0.0):
    def proj(x, y, z):
        z = max(z, 0.05)
        az = math.atan2(x, z)
        c = math.cos(az)
        S = (D + 1) / (D + c)
        rho = math.hypot(x, z)
        hard, plain = y / z, S * y / rho
        if mode == "hard":
            yy = hard
        elif mode == "plain":
            yy = plain
        else:
            w = weight(az, s)
            yy = hard * (1 - w) + plain * w
        return W / 2 + S * math.sin(az) * SC, H / 2 - yy * SC
    return proj


def draw(mode, s, label):
    img = Image.new("RGB", (W, H), "#1d2430")
    dr = ImageDraw.Draw(img)
    proj = make_proj(mode, s)

    def outline(pts, n=24):
        out = []
        for i in range(len(pts)):
            a, b = pts[i], pts[(i + 1) % len(pts)]
            for k in range(n):
                t = k / n
                out.append(proj(*(a[j] + (b[j] - a[j]) * t for j in range(3))))
        return out

    def line(a, b, n=40):
        return [proj(*(a[j] + (b[j] - a[j]) * k / n for j in range(3))) for k in range(n + 1)]
    for i in range(12):
        t = i / 11
        dr.rectangle((0, H / 2 * i / 12, W, H / 2 * (i + 1) / 12 + 1), fill=(int(28 + 70 * t), int(44 + 80 * t), int(74 + 100 * t)))
    dr.rectangle((0, H / 2, W, H), fill="#35412f")
    ground, solid = crpanel.Panel._scene(None)
    for pts, col in ground:
        dr.polygon(outline(pts), fill=col)
    for depth, kind, data, col in solid:
        if kind == "quad":
            dr.polygon(outline(data), fill=col)
        elif kind == "bld":
            face, floors = data
            dr.polygon(outline(face), fill=col, outline="#5a4a36")
            for a, b in floors:
                dr.line(line(a, b), fill="#6d5c45", width=1)
        else:
            a, b = data
            dr.line(line(a, b, 8), fill=col, width=2)
    # the player's car rear: 1.8 m wide box, 0.25..1.0 m above the road, 3.2 m ahead, a light bar across it
    g = -1.4
    rear = [(-0.9, g + 0.25, 3.2), (-0.9, g + 1.0, 3.2), (0.9, g + 1.0, 3.2), (0.9, g + 0.25, 3.2)]
    dr.polygon(outline(rear), fill="#d8c8d8", outline="#6a5a6a")
    dr.line(line((-0.8, g + 0.72, 3.19), (0.8, g + 0.72, 3.19)), fill="#e03030", width=4)
    dr.line(line((-0.9, g + 0.25, 3.19), (0.9, g + 0.25, 3.19)), fill="#202020", width=2)
    dr.rectangle((0, 0, 560, 18), fill="#000000")
    dr.text((6, 3), label, fill="#ffff00")
    return img


def main():
    cands = [("hard", 0.0, "NOW: straight across lines everywhere (edges show +-17 deg of height)"),
             ("blend", 0.5, "BLEND 0.5: hard in the middle, half-way to plain Panini at the edges"),
             ("blend", 1.0, "BLEND 1.0: hard in the middle, plain Panini at the edges"),
             ("plain", 0.0, "PLAIN Panini (reference: across lines bend everywhere)")]
    sheet = Image.new("RGB", (W * 2 + 10, H * 2 + 10), "#000000")
    for i, (m, s, lab) in enumerate(cands):
        sheet.paste(draw(m, s, lab), ((i % 2) * (W + 10), (i // 2) * (H + 10)))
    sheet.save(os.path.join(OUT, "edge_height_preview.png"))
    # numbers: visible height at the edge column, and the car light bar's bend
    for m, s, lab in cands:
        proj = make_proj(m, s)
        # elevation range shown at the far edge column: find el where the projected y hits the screen top
        az = EDGE * 0.999
        lo, hi = 0.0, math.radians(89)
        for _ in range(60):
            el = (lo + hi) / 2
            x, z = math.sin(az), math.cos(az)
            y = math.tan(el)
            _, sy = proj(x, y, z)
            lo, hi = (el, hi) if sy > 0 else (lo, el)
        _, ym = proj(0, -1.4 + 0.72, 3.19)
        _, ye = proj(0.8, -1.4 + 0.72, 3.19)
        mid = make_proj(m, s)
        # shape at the edge on the eye line: width / height scale
        e, a2 = 1e-4, EDGE * 0.95
        x0, y0 = mid(math.sin(a2), 0, math.cos(a2))
        x1, _ = mid(math.sin(a2 + e), 0, math.cos(a2 + e))
        _, y1 = mid(math.sin(a2), math.tan(e) * 1.0, math.cos(a2))
        wide = abs(x1 - x0) / abs(y1 - y0) * (1.0 / 1.0)
        print(f"{lab[:9]:<9}: edge column shows +-{math.degrees(lo):4.1f} deg of height | car light bar ends "
              f"{(ye - ym) * 2:+5.1f} px (1080p, + = lower) | things at 76 deg on the eye line {wide:.2f}x wider than tall")


if __name__ == "__main__":
    main()
