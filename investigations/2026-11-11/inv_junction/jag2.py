"""Is the land above the road's see-through edge band (alpha < 0.5) on the player's placed roads? Sample every placed triangle."""
import os, sys, struct
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from jlib import *
import numpy as np

W = world("ED")
alt = np.frombuffer(W["alt"], dtype="<f4").reshape(600, 600) if "alt" in W else None
if alt is None:
    m = pmap(ED, "World")
    alt = np.frombuffer(m["Data/Landscape/AltitudeMap.dat"], dtype="<f4").reshape(600, 600)


def land(x, z):
    # the game's land triangles: samples at x = 4c - 1200, z = 1200 - 4r, split (r+1, c)-(r, c+1)
    fc, fr = (x + 1200) / 4.0, (1200 - z) / 4.0
    c, r = int(np.floor(fc)), int(np.floor(fr))
    c, r = min(max(c, 0), 598), min(max(r, 0), 598)
    u, v = fc - c, fr - r
    h00, h01, h10, h11 = alt[r, c], alt[r, c + 1], alt[r + 1, c], alt[r + 1, c + 1]
    if u + v <= 1:
        return h00 + (h01 - h00) * u + (h10 - h00) * v
    return h11 + (h10 - h11) * (1 - u) + (h01 - h11) * (1 - v)


tot = {"edge": [0, 0, 0.0], "solid": [0, 0, 0.0]}
worst = []
for part, (V, Tr) in W["roads"].items():
    for t in Tr:
        vs = [V[i] for i in t]
        if not all(placed_look(v[4]) for v in vs):
            continue
        for i in range(7):
            for j in range(7 - i):
                s1, s2 = i / 6, j / 6
                s0 = 1 - s1 - s2
                p = [vs[0][0][k] * s0 + vs[1][0][k] * s1 + vs[2][0][k] * s2 for k in range(3)]
                a = ((vs[0][2] >> 24) * s0 + (vs[1][2] >> 24) * s1 + (vs[2][2] >> 24) * s2) / 255
                if a < 0.02:
                    continue
                band = "edge" if a < 0.5 else "solid"
                d = land(p[0], p[2]) - p[1]
                tot[band][0] += 1
                if d > 0.0:
                    tot[band][1] += 1
                    tot[band][2] = max(tot[band][2], d)
                    if band == "edge":
                        worst.append((d, part, round(p[0], 1), round(p[2], 1)))
for b, (n, under, mx) in tot.items():
    print(f"{b}: {under} of {n} samples under the land ({100 * under / max(n, 1):.1f} %), worst {mx:.2f} m")
worst.sort(reverse=True)
print("worst edge spots:", worst[:8])
near = [w for w in worst if 170 <= w[2] <= 260 and -190 <= w[3] <= -90]
print("round the picture's spot:", len(near), near[:5])
