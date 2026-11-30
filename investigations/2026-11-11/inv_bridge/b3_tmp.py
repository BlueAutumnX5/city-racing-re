"""Where do the long-bridge deck route points end up after the game's route post-processing?
0x00432a9e lane offset (approx: sideways 2.98 m for lane 99, right of travel), then 0x00432aa8..0x00432b08:
two in-place passes p[i].xz = (p[i-1] + p[i] + p[i+1]) / 3 for i = 1..n-2 (y untouched).
A re-plan (0x0043c7e9) anchors on point[count-2]; 0x0042d850 then takes the CELL under that point's x,z if it is kind 3,
ignoring y. Report every processed deck point whose cell holds a box more than 5 m below/above it."""
import sys, os, math, struct
sys.path.insert(0, r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_survey")
import common
N = 600
BASE = 0x01967A20
g = common.pmap(common.ED, "World")["Data/Landscape/GlobalRoute.dat"]
rec = lambda i: g[i * 48:(i + 1) * 48]
kind = lambda i: struct.unpack_from("<I", g, i * 48)[0]
pt = lambda i: struct.unpack_from("<3f", g, i * 48 + 4)
def links(i):
    r = rec(i); d = min(r[0x20], 4)
    return [(p - BASE) // 48 for p in struct.unpack_from("<4I", r, 0x10)[:d]]
def cell(x, z):
    return int(math.floor((x + 1200) / 4)), int(math.floor((1200 - z) / 4))

# walk the chain from (561,104) down to (557,206)
start = 104 * N + 561
chain = [start]
prev = None
while True:
    nxt = [j for j in links(chain[-1]) if j != prev and j not in chain]
    if not nxt:
        break
    prev = chain[-1]
    chain.append(nxt[0])
    if chain[-1] == 206 * N + 557:
        break
print("chain", len(chain), "boxes")
P = [list(pt(i)) for i in chain]
out = []
for direction in (1, -1):
    pts = [p[:] for p in (P if direction == 1 else P[::-1])]
    # lane offset: right of travel, 2.98 m
    lp = []
    for k, p in enumerate(pts):
        q = pts[min(k + 1, len(pts) - 1)] if k + 1 < len(pts) else pts[k]
        a = pts[k - 1] if k + 1 >= len(pts) else p
        dx, dz = (q[0] - a[0]), (q[2] - a[2])
        l = math.hypot(dx, dz) or 1
        rx, rz = dz / l, -dx / l
        lp.append([p[0] + rx * (1.5), p[1], p[2] + rz * (1.5)])
    for _ in range(2):
        for k in range(1, len(lp) - 1):
            lp[k][0] = (lp[k - 1][0] + lp[k][0] + lp[k + 1][0]) / 3
            lp[k][2] = (lp[k - 1][2] + lp[k][2] + lp[k + 1][2]) / 3
    for k, p in enumerate(lp):
        c, r = cell(p[0], p[2])
        i = r * N + c
        if kind(i) == 3 and abs(pt(i)[1] - p[1]) > 5:
            out.append(f"dir {direction:+d} point {k} ({p[0]:.1f},{p[1]:.1f},{p[2]:.1f}) lies in cell ({c},{r}) = kind-3 box at y {pt(i)[1]:.2f} ({p[1]-pt(i)[1]:+.1f} m)")
    # how far did the points next to the long links move along?
    for k in range(1, len(lp) - 1):
        o = pts[k]
        mv = math.hypot(lp[k][0] - o[0], lp[k][2] - o[2])
        if mv > 5:
            out.append(f"dir {direction:+d} point {k} moved {mv:.1f} m from its box ({chain[k if direction==1 else len(chain)-1-k] % N},{chain[k if direction==1 else len(chain)-1-k] // N})")
print("\n".join(out) if out else "no hazard")
open(r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_bridge\b3_smooth.txt", "w").write("\n".join(out))
