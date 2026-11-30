"""Why is a placed road bumpy? For every placed road (Editor copy) walk its crown line (segments of 10 vertices, crown = +2 / +7,
roadmesh.rs road()/strip()) and compare, at each 4 m row:
  y_road            the crown vertex
  land+0.2          what road() would give from the land under the crown alone (LIFT 0.2)
  land_max5+0.2     what road() really samples: highest of centre and +-1 m (CLEAR)
Roughness = |y[i-1] - 2 y[i] + y[i+1]| (second difference per 4 m row). Also the land's own roughness at sample scale under the road.
Also: how much of each road the terrain guard would lock (samples_under + one ring + an 8 m fade): the second-pass smoothing the
player cannot do."""
import os, sys, struct, collections
import numpy as np
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "inv_survey"))
from common import *
import mesh as M

W = pmap(ED, "World")
H = np.frombuffer(W["Data/Landscape/AltitudeMap.dat"], "<f4").reshape(600, 600).astype(np.float64)


def land(x, z):
    fx, fz = min(max((x + 1200) / 4, 0), 598.999), min(max((1200 - z) / 4, 0), 598.999)
    c, r = int(fx), int(fz)
    u, v = fx - c, fz - r
    y00, y01, y10, y11 = H[r, c], H[r, c + 1], H[r + 1, c], H[r + 1, c + 1]
    if u + v <= 1:
        return y00 + (y01 - y00) * u + (y10 - y00) * v
    return y11 + (y10 - y11) * (1 - u) + (y01 - y11) * (1 - v)


def bil(x, z):
    fx, fz = min(max((x + 1200) / 4, 0), 598.999), min(max((1200 - z) / 4, 0), 598.999)
    c, r = int(fx), int(fz)
    u, v = fx - c, fz - r
    a = H[r, c] * (1 - u) + H[r, c + 1] * u
    b = H[r + 1, c] * (1 - u) + H[r + 1, c + 1] * u
    return a * (1 - v) + b * v


def max5(x, z):
    return max(bil(x + dx, z + dz) for dx, dz in ((0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)))


out = []
allr = collections.defaultdict(list)
for n in sorted(W):
    if not n.endswith("/Roads.msh"):
        continue
    V, T = M.parse(W[n])
    segs = []
    k = 0
    # placed segments are appended as blocks of 10 vertices (2 rows of 5) after the shipped prefix
    first = next((i for i, v in enumerate(V) if M.placed_look(v[4])), None)
    if first is None:
        continue
    for b in range(first, len(V) - 9, 10):
        a, c = V[b + 2], V[b + 7]
        if not (M.placed_look(a[4]) and abs(a[3][0]) < 1e-6 and abs(c[3][0]) < 1e-6):
            continue
        segs.append((a[0], c[0]))
    # chain segments: end of one == start of the next
    by_start = {tuple(np.round(s[0], 3)): i for i, s in enumerate(segs)}
    used = set()
    chains = []
    for i in range(len(segs)):
        if i in used:
            continue
        # walk back to the chain's start
        ch = [i]
        used.add(i)
        j = i
        while True:
            nxt = by_start.get(tuple(np.round(segs[j][1], 3)))
            if nxt is None or nxt in used:
                break
            ch.append(nxt)
            used.add(nxt)
            j = nxt
        chains.append(ch)
    for ch in chains:
        pts = [segs[ch[0]][0]] + [segs[j][1] for j in ch]
        if len(pts) < 5:
            continue
        y = np.array([p[1] for p in pts])
        l = np.array([land(p[0], p[2]) for p in pts])
        m5 = np.array([max5(p[0], p[2]) for p in pts])
        d2 = lambda a: np.abs(a[:-2] - 2 * a[1:-1] + a[2:])
        r_road, r_land, r_m5 = d2(y), d2(l + 0.2), d2(m5 + 0.2)
        over = y - l
        out.append((n.split("/")[2], len(pts), float(np.median(r_road)), float(r_road.max()), float(np.median(r_land)), float(r_land.max()), float(np.median(r_m5)),
                    float(np.median(over)), float(over.max()), float(np.median(y - (m5 + 0.2))), float((y - (m5 + 0.2)).max())))
        allr["road"] += r_road.tolist()
        allr["land"] += r_land.tolist()
        allr["m5"] += r_m5.tolist()
        allr["over"] += over.tolist()
        allr["seatlift"] += (y - (m5 + 0.2)).tolist()
print("part   rows  road d2 med/max   land d2 med/max   max5 d2 med   road-land med/max   road-(max5+.2) med/max")
for o in out:
    print("%s %4d   %.3f / %.3f     %.3f / %.3f     %.3f        %.2f / %.2f          %.3f / %.3f" % o)
q = lambda a: np.percentile(a, [50, 90, 99, 100]).round(3).tolist()
print("ALL crown rows:", len(allr["road"]))
print(" road 2nd diff p50/90/99/max", q(allr["road"]))
print(" land+.2 2nd diff            ", q(allr["land"]))
print(" max5+.2 2nd diff            ", q(allr["m5"]))
print(" road over land              ", q(allr["over"]))
print(" road over max5+.2 (seat lift)", q(allr["seatlift"]))
