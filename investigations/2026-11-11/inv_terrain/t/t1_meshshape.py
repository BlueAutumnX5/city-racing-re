"""Dump MeshShape.dat structure (btQuantizedBvh in-place blob + verts + indices) from the factory World.pak."""
import os, sys, struct
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "inv_survey"))
from common import *

W = pmap(ST, "World")
names = sorted(n for n in W if n.lower().endswith("meshshape.dat"))
print("MeshShape files:", len(names))
n0 = names[0]
for n in names[:1] + [x for x in names if "11_10" in x][:1]:
    b = W[n]
    size = struct.unpack_from("<I", b, 0)[0]
    blob = b[4:4 + size]
    print(n, "total", len(b), "bvh blob", size)
    for o in range(0, min(size, 0xC0), 16):
        row = blob[o:o + 16]
        print("  %04x %s  %s" % (o, row.hex(" "), " ".join("%10.3f" % v for v in struct.unpack_from("<4f", row))))
    p = 4 + size
    nv, ni = struct.unpack_from("<II", b, p)
    print("  numVerts", nv, "numIndices", ni, "rest", len(b) - (p + 8 + nv * 16 + ni * 4))
