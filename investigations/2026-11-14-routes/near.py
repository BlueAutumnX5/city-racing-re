r"""near.py - for points of interest: route height, ground now / factory, and the objects (bridges) placed near them.
Usage: near.py x,z [x,z ...]"""
import os
import re
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import buried as b  # noqa: E402
import worldlayer  # noqa: E402  (buried put the work folder on sys.path)
import crpak  # noqa: E402

g, A = b.world(b.EDITOR)
go, Ao = b.world(b.STOCK)
objs = worldlayer.payload_map(b.EDITOR, "Objects")
placed = []
for n, p in objs.items():
    t = crpak.xor80(p).decode("latin-1", "replace")
    for line in t.splitlines():
        nums = re.findall(r"-?\d+\.?\d*", line)
        if ("Bridge" in line or "bridge" in line) and len(nums) >= 3:
            placed.append((n, line.strip()[:160]))
print(f"{len(placed)} bridge lines in the Editor copy's object lists (first 5):")
for n, l in placed[:5]:
    print("  ", n, "|", l)
for a in sys.argv[1:]:
    x, z = map(float, a.split(","))
    col, row = int((x + 1200) / 4 + 0.5), int((1200 - z) / 4 + 0.5)
    print(f"\n({x}, {z}): ground now {b.ground(A, x, z):.2f}, factory {b.ground(Ao, x, z):.2f}")
    for rr in range(row - 3, row + 4):
        cells = []
        for cc in range(col - 3, col + 4):
            i = rr * b.S + cc
            k = struct.unpack_from("<I", g, i * 48)[0]
            if k in (3, 4):
                px, h, pz = struct.unpack_from("<3f", g, i * 48 + 4)
                cells.append(f"{k}:{h - b.ground(A, px, pz):+6.2f}")
            else:
                cells.append(f"{k}:  ----")
        print("   " + " ".join(cells))
