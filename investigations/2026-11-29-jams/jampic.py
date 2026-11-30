r"""jampic.py - READ-ONLY: a top-down picture of one jam moment from a drive log, on the AI road cells of the player's
world (RE install World.pak, GlobalRoute kind-3 cells and their links: the road centre lines the routes follow).
Each car is a box with its nose marked; standing traffic is coloured by why it stands (drive-log flags), a thin line
joins each standing car to the car it queues behind (jams.py leader rule).
USAGE  jampic.py log.jsonl <time s> <x0> <z0> <x1> <z1> out.png [title]"""
import math
import os
import sys

from PIL import Image, ImageDraw, ImageFont

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, os.path.join(os.path.dirname(os.path.dirname(os.path.abspath(__file__))), "2026-11-28-hairpin"))
from jams import load, leader, heading_diff, ahead, stood_times  # noqa: E402
import geom  # noqa: E402

PX = 5.0
COL = {
    "face": (220, 40, 40), "knot": (245, 140, 20), "body": (150, 30, 30), "giveway": (235, 200, 0),
    "escape": (150, 70, 200), "around": (40, 110, 230), "wedged": (20, 20, 20), "moving": (185, 185, 185),
    "you": (20, 170, 60), "other": (90, 160, 200),
}
LABEL = [("face", "nose to nose (holds for a car facing it)"), ("knot", "holds for a car standing ACROSS its path"),
         ("body", "holds for a car / thing in its lane"), ("giveway", "giving way by the rules"),
         ("escape", "trying to escape (planner / unstick)"), ("around", "going round"),
         ("wedged", "wants to go, does not move"), ("moving", "moving traffic"), ("other", "police / racer"),
         ("you", "you")]


def kind(c, cars):
    if c["role"] == "you":
        return "you"
    if c["role"] != "traffic":
        return "other"
    if abs(c["v"]) >= 2:
        return "moving"
    td = c.get("td")
    if not td:
        return "moving"
    f = td["flags"]
    if f & 16 or c.get("st") == 5:
        return "escape"
    if f & 4:
        return "around"
    if f & 8:
        why = (f >> 8) & 0xFF
        if why == 1:
            return "giveway"
        best = None
        for o in cars:
            if o["id"] == c["id"]:
                continue
            al, sd = ahead(c, o)
            if 0 < al < 10 and abs(sd) < 4.5 and (best is None or math.hypot(al, sd) < best[0]):
                best = (math.hypot(al, sd), o)
        if best:
            hd = heading_diff(c, best[1])
            return "face" if hd > 150 else "knot" if hd > 30 else "body"
        return "body"
    return "wedged"


def main():
    path, t = sys.argv[1], float(sys.argv[2])
    x0, z0, x1, z1 = (float(v) for v in sys.argv[3:7])
    out = sys.argv[7]
    title = sys.argv[8] if len(sys.argv) > 8 else ""
    rows = load(path)
    k = min(range(len(rows)), key=lambda i: abs(rows[i]["t"] - t))
    r = rows[k]
    st = stood_times(rows)[k]
    W, H = int((x1 - x0) * PX), int((z1 - z0) * PX)
    LEG = 330
    img = Image.new("RGB", (W + LEG, max(H, 420)), (250, 250, 247))
    d = ImageDraw.Draw(img)
    try:
        font = ImageFont.truetype("segoeui.ttf", 13)
        bold = ImageFont.truetype("segoeuib.ttf", 14)
    except OSError:
        font = bold = ImageFont.load_default()

    def P(x, z):
        return ((x - x0) * PX, (z1 - z) * PX)      # north up

    # the AI road centre lines
    b, road, pts, links = geom.graph(geom.RE_DATA)
    for i in road:
        xi, _, zi = pts[i]
        if not (x0 - 10 < xi < x1 + 10 and z0 - 10 < zi < z1 + 10):
            continue
        for j in links[i]:
            if j > i:
                xj, _, zj = pts[j]
                d.line([P(xi, zi), P(xj, zj)], fill=(205, 205, 200), width=int(7.2 * PX))
    for i in road:
        xi, _, zi = pts[i]
        if x0 - 10 < xi < x1 + 10 and z0 - 10 < zi < z1 + 10:
            for j in links[i]:
                if j > i:
                    xj, _, zj = pts[j]
                    d.line([P(xi, zi), P(xj, zj)], fill=(255, 255, 255), width=1)
    you = dict(r["you"], role="you", st=-1, td=None)
    cars = [c for c in r["cars"] + [you] if x0 - 5 < c["x"] < x1 + 5 and z0 - 5 < c["z"] < z1 + 5]
    allc = r["cars"] + [you]
    # queue lines first
    for c in cars:
        if c["role"] == "traffic" and abs(c["v"]) < 2:
            L = leader(c, allc)
            if L:
                d.line([P(c["x"], c["z"]), P(L[1]["x"], L[1]["z"])], fill=(60, 60, 60), width=1)
    for c in cars:
        fx, fz = c["f"]
        n = math.hypot(fx, fz) or 1.0
        fx, fz = fx / n, fz / n
        rx, rz = fz, -fx
        hl, hw = 2.1, 0.9
        corners = [(c["x"] + fx * a + rx * s, c["z"] + fz * a + rz * s) for a, s in ((hl, hw), (hl, -hw), (-hl, -hw),
                                                                                     (-hl, hw))]
        kd = kind(c, allc)
        d.polygon([P(*q) for q in corners], fill=COL[kd], outline=(0, 0, 0))
        nose = (c["x"] + fx * hl, c["z"] + fz * hl)
        d.ellipse([P(*nose)[0] - 3, P(*nose)[1] - 3, P(*nose)[0] + 3, P(*nose)[1] + 3], fill=(255, 255, 255),
                  outline=(0, 0, 0))
        s = st.get(c["id"], 0)
        if s >= 20 and c["role"] == "traffic":
            px, pz = P(c["x"], c["z"])
            d.text((px + 8, pz - 7), f"{s:.0f}s", fill=(0, 0, 0), font=font)
    # legend
    lx = W + 14
    d.text((lx, 10), title, fill=(0, 0, 0), font=bold)
    d.text((lx, 30), f"drive log {os.path.basename(path)[9:24]} at {r['t']:.0f} s", fill=(60, 60, 60), font=font)
    d.text((lx, 48), f"area x {x0:.0f}..{x1:.0f}, z {z0:.0f}..{z1:.0f} (north up, 10 m bar below)", fill=(60, 60, 60),
           font=font)
    y = 76
    for key, text in LABEL:
        d.rectangle([lx, y + 2, lx + 22, y + 12], fill=COL[key], outline=(0, 0, 0))
        d.text((lx + 30, y - 2), text, fill=(0, 0, 0), font=font)
        y += 20
    d.text((lx, y + 6), "white dot = the car's nose; grey line = queues behind;", fill=(60, 60, 60), font=font)
    d.text((lx, y + 24), "'Ns' = standing that long; grey band = AI road", fill=(60, 60, 60), font=font)
    d.line([(lx, y + 52), (lx + 10 * PX, y + 52)], fill=(0, 0, 0), width=3)
    d.text((lx + 10 * PX + 6, y + 44), "10 m", fill=(0, 0, 0), font=font)
    img.save(out)
    print(f"saved {out} ({img.size[0]}x{img.size[1]}), {len(cars)} cars")


if __name__ == "__main__":
    main()
