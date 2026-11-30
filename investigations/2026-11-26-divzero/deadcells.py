r"""deadcells.py - 2026-11-26: find driving-line cells (kind 3/4) with 0 links (degree byte +0x20 == 0).
The 11-22 00:33 crash: "put my car back on the road" (0x43df30) picked the nearest kind-3 cell within 200 cells
and did rand() % degree -> degree 0 -> INTEGER DIVIDE BY ZERO at 0x43e0f7.
Compares the crashed game's memory (route_dump.bin, written from game.exe.21228.dmp) with the installed (live) and the
factory (stock) GlobalRoute.dat.  Read-only.
"""
import os
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.join(HERE, "..", ".."))
import assets  # noqa: E402
import trafficmod  # noqa: E402

SIDE, REC = 600, 48


def dead(buf):
    out = []
    for i in range(SIDE * SIDE):
        o = i * REC
        k = buf[o]
        if k in (3, 4) and buf[o + 0x20] == 0:
            col, row = struct.unpack_from("<2H", buf, o + 0x24)
            x, y, z = struct.unpack_from("<3f", buf, o + 4)
            out.append((i, k, col, row, round(x, 1), round(y, 1), round(z, 1)))
    return out


def kinds(buf):
    d = {}
    for i in range(SIDE * SIDE):
        d[buf[i * REC]] = d.get(buf[i * REC], 0) + 1
    return d


dump = open(os.path.join(HERE, "route_dump.bin"), "rb").read()
live = trafficmod.load(assets.LIVE, trafficmod.ROUTE)
stock = trafficmod.load(assets.STOCK, trafficmod.ROUTE)
for name, b in (("crash memory", dump), ("installed (live)", live), ("factory (stock)", stock)):
    d = dead(b)
    print(f"== {name}: {len(b):,} bytes, kinds {sorted(kinds(b).items())}, dead line cells: {len(d)}")
    for c in d[:40]:
        print("   idx %d kind %d col %d row %d  pos (%s, %s, %s)" % c)
# the crash cell itself in each source
i = 514 * 600 + 517
for name, b in (("crash memory", dump), ("installed (live)", live), ("factory (stock)", stock)):
    o = i * REC
    print(f"cell 517,514 in {name}: kind {b[o]} degree {b[o+0x20]} ptrs {[hex(p) for p in struct.unpack_from('<4I', b, o+0x10)]}"
          f" pos {struct.unpack_from('<3f', b, o+4)}")
