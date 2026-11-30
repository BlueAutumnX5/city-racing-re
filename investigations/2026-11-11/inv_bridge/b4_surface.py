"""Port of 0x0042c890 (road surface under a car, read every physics step via 0x0043a405 -> car+0x81c0): nearest kind-3 box
in the 7x7 cells round the car's cell by 3D distance; s = 0 beyond (6 + 0.09 v) * 0.75, else (0.95 - min(d/reach, .95)) * v/100 + .05.
Evaluated along the long bridge's deck line at deck + 0.5 m, every 1 m, on the Editor (= RE) route grid."""
import sys, os, math, struct, json
sys.path.insert(0, r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_survey")
import common, objs
N = 600
g = common.pmap(common.ED, "World")["Data/Landscape/GlobalRoute.dat"]
kind = lambda i: struct.unpack_from("<I", g, i * 48)[0]
pt = lambda i: struct.unpack_from("<3f", g, i * 48 + 4)
lane = lambda i: g[i * 48 + 0x22]
br = json.load(open(os.path.join(common.OUT, "bridges.json")))
B = [b for b in br if "04197" in b["name"]][0]
fr = objs.frame(B["P"], B["O"])


def surface(x, y, z):
    c, r = int(math.floor((x + 1200) / 4)), int(math.floor((1200 - z) / 4))
    best = None
    for rr in range(r - 3, r + 4):
        for cc in range(c - 3, c + 4):
            i = rr * N + cc
            if kind(i) == 3:
                d = math.dist((x, y, z), pt(i))
                if best is None or d < best[0]:
                    best = (d, i)
    if best is None:
        return 0.0, None
    d, i = best
    v = lane(i)
    reach = (6 + 0.09 * v) * 0.75
    if d > reach:
        return 0.0, (i, d)
    return (0.95 - min(d / reach, 0.95)) * v / 100 + 0.05, (i, d)


L = B["z1"] - B["z0"]
zero = []
rows = []
for k in range(int(L) + 1):
    lz = B["z0"] + k
    w = objs.to_world(fr, B["P"], [0.0, objs.deck_at(B, lz) + 0.5, lz])
    s, hit = surface(*w)
    rows.append((k, s, hit))
    if s == 0:
        zero.append(k)
# group runs
runs = []
for k in zero:
    if runs and k == runs[-1][1] + 1:
        runs[-1][1] = k
    else:
        runs.append([k, k])
out = [f"deck metres with s = 0 (no road: half grip, no dust): {len(zero)} of {int(L)+1}", "runs (along m from top end): " + ", ".join(f"{a}..{b}" for a, b in runs)]
for k, s, hit in rows:
    if k % 10 == 0:
        if hit:
            i, d = hit
            out.append(f"along {k:3d}: s {s:.2f}  nearest box ({i % N},{i // N}) y {pt(i)[1]:.1f} at {d:.1f} m")
        else:
            out.append(f"along {k:3d}: s {s:.2f}  no box in 7x7")
print("\n".join(out))
open(r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_bridge\b4_surface.txt", "w").write("\n".join(out))
