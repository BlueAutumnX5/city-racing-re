import json, math, pickle
from collections import Counter, defaultdict
from common import *

REC, CELLS = 48, 360000
BASE = 0x01967A20
LAYER = os.path.join(WORK, "World edits")
gr_e = pmap(ED, "World")["Data/Landscape/GlobalRoute.dat"]
gr_f = pmap(ST, "World")["Data/Landscape/GlobalRoute.dat"]
wp_e = pmap(ED, "World")["Data/Landscape/WayPointsMap.dat"]
wp_f = pmap(ST, "World")["Data/Landscape/WayPointsMap.dat"]
orig = open(os.path.join(LAYER, "routes-original.bin"), "rb").read()
appl = open(os.path.join(LAYER, "routes-applied.bin"), "rb").read()
gr_o, wp_o = orig[:CELLS * REC], orig[CELLS * REC:]
gr_a = appl[:CELLS * REC]
print("routes-original.bin == factory GR:", gr_o == gr_f, " WP:", wp_o == wp_f)
print("routes-applied.bin GR == editor GR:", gr_a == gr_e)


def rec(g, i):
    return g[i * REC:(i + 1) * REC]


def dec(b):
    kind = b[0]
    x, y, z = struct.unpack_from("<3f", b, 4)
    ptr = struct.unpack_from("<4I", b, 0x10)
    deg = b[0x20]
    links = [(p - BASE) // REC for p in ptr[:min(deg, 4)]]
    return dict(kind=kind, k123=b[1:4].hex(), x=x, y=y, z=z, links=links, deg=deg, way=b[0x21], lane=b[0x22], b23=b[0x23],
                col=struct.unpack_from("<H", b, 0x24)[0], row=struct.unpack_from("<H", b, 0x26)[0], tail=b[0x28:0x30].hex(),
                ptr_tail=[hex(p) for p in ptr[min(deg, 4):]])


def cr(i):
    return i % 600, i // 600


def diffcells(a, b):
    out = []
    for i in range(CELLS):
        o = i * REC
        if a[o:o + REC] != b[o:o + REC]:
            out.append(i)
    return out


# factory-wide facts for comparison
fk = Counter(gr_f[i * REC] for i in range(CELLS))
ek = Counter(gr_e[i * REC] for i in range(CELLS))
print("kinds factory:", sorted(fk.items()), "\nkinds editor: ", sorted(ek.items()))
# does the factory store col/row at +0x24/+0x26 everywhere? and what's in +1..3 / tail
bad_cr = sum(1 for i in range(CELLS) if struct.unpack_from("<HH", gr_f, i * REC + 0x24) != cr(i))
print("factory cells whose +0x24/+0x26 != (col,row):", bad_cr)
print("factory +1..+3 values:", Counter(gr_f[i * REC + 1:i * REC + 4].hex() for i in range(CELLS)).most_common(4))
print("factory +0x23 values:", Counter(gr_f[i * REC + 0x23] for i in range(CELLS)).most_common(4))
print("factory +0x28..2F values:", Counter(gr_f[i * REC + 0x28:i * REC + 0x30].hex() for i in range(CELLS)).most_common(4))
k3 = [i for i in range(CELLS) if gr_f[i * REC] == 3]
print("factory kind-3 +0x21:", Counter(gr_f[i * REC + 0x21] for i in k3).most_common(5), " +0x22 top:", Counter(gr_f[i * REC + 0x22] for i in k3).most_common(5))
# factory kind-3 links: non-adjacent ever?
na = 0
for i in k3:
    d = dec(rec(gr_f, i))
    for j in d["links"]:
        (c, r), (c2, r2) = cr(i), cr(j)
        if max(abs(c - c2), abs(r - r2)) > 1:
            na += 1
print("factory kind-3 links to non-touching cells:", na)
fy_off = [abs(dec(rec(gr_f, i))["x"] - cx(cr(i)[0])) for i in k3]
print("factory kind-3 |x - cell centre| median", sorted(fy_off)[len(fy_off) // 2])

ch = diffcells(gr_f, gr_e)
print("\ncells differing editor vs factory:", len(ch))
trans = Counter((gr_f[i * REC], gr_e[i * REC]) for i in ch)
print("kind transitions (factory -> editor):", sorted(trans.items()))
wpch = [i for i in range(CELLS) if wp_e[i] != wp_f[i]]
print("WayPointsMap cells differing:", len(wpch), Counter((wp_f[i], wp_e[i]) for i in wpch).most_common(8))
json.dump(ch, open(os.path.join(OUT, "route_changed.json"), "w"))
