import pickle
from array import array
from collections import Counter, defaultdict
from common import *
print("\n######## s13")
grid, comps, root = pickle.load(open(os.path.join(OUT, "roadgrid.pkl"), "rb"))
A = array("f"); A.frombytes(pmap(ST, "World")["Data/Landscape/AltitudeMap.dat"])
B = array("f"); B.frombytes(pmap(ED, "World")["Data/Landscape/AltitudeMap.dat"])
S = 600
def land(h, x, z):
    # the game's land triangles split (r+1,c)-(r,c+1)
    fx = (x + 1200) / 4; fz = (1200 - z) / 4
    c, r = int(fx), int(fz); u, v = fx - c, fz - r
    y00, y01, y10, y11 = h[r*S+c], h[r*S+c+1], h[(r+1)*S+c], h[(r+1)*S+c+1]
    return y00 + (y01-y00)*u + (y10-y00)*v if u + v <= 1 else y11 + (y10-y11)*(1-u) + (y01-y11)*(1-v)
stat = defaultdict(Counter); worst = {}
for (gx, gz), lst in grid.items():
    x, z = float(gx), float(gz)
    la, lb = land(A, x, z), land(B, x, z)
    for tag, y in lst:
        k = "placed" if tag.startswith("P") else "shipped"
        stat[k]["points"] += 1
        if abs(la - lb) > 1e-3: stat[k]["land changed under it"] += 1
        if lb > y: stat[k]["land above surface now"] += 1
        if la > y: stat[k]["land above surface with factory land"] += 1
        if lb - y > worst.get(k, (0,))[0]: worst[k] = (lb - y, x, z, tag)
        if abs(la - lb) > 1e-3: stat[k]["max dland cm"] = max(stat[k]["max dland cm"], round(abs(la - lb) * 100))
for k, c in stat.items():
    print(k, dict(c), "worst poke", worst.get(k))
# changed land samples: how many lie under a shipped / placed road surface (1 m raster within 2 m of the sample)
ch = [i for i in range(S*S) if abs(A[i]-B[i]) > 1e-5]
cnt = Counter()
for i in ch:
    x, z = (i % S) * 4 - 1200, 1200 - (i // S) * 4
    tags = set()
    for dx in (-1, 0, 1):
        for dz in (-1, 0, 1):
            tags |= {t[0][0] for t in grid.get((x+dx, z+dz), [])}
    cnt["under placed" if "P" in tags else ("under shipped" if "S" in tags else "open land")] += 1
print("changed land samples:", dict(cnt))
