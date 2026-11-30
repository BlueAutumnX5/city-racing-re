r"""meshdump.py - READ-ONLY: the static triangle meshes round the camera as a text scene for the sound-ray benchmark
(2026-11-22, audio design step 3). Same reads as meshprobe.py (btBvhTriangleMeshShape vtable 0x5805fc, mesh
interface +0x30, scaling +0x04, btIndexedMesh array at +0x18: {size, capacity, data}, mesh = numTriangles, indexBase,
indexStride 12, numVertices, vertexBase, vertexStride 16) - every unique mesh ONCE in its local space, plus one
instance line per object (basis rows at +0x04/+0x14/+0x24, origin +0x34).

    L x y z                       listener (camera eye)
    S x y z                       the player's car
    M id nv nt / v x y z ... / t a b c ...
    I id r00 r01 r02 r10 r11 r12 r20 r21 r22 ox oy oz

    meshdump.py <out.txt> [radius m, default 200]"""
import math
import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from livewatch import Proc, find_pid  # noqa: E402

WORLD, CAMERA, CAM_EYE, PLAYER = 0x02610028, 0x02610010, 0x70, 0x012D0C88
VT_BVH = 0x5805FC


def main():
    out = sys.argv[1]
    radius = float(sys.argv[2]) if len(sys.argv) > 2 else 200.0
    p = Proc(find_pid())
    f3 = lambda a: struct.unpack("<3f", p.read(a, 12))
    l = f3(p.u32(CAMERA) + CAM_EYE)
    car = p.u32(PLAYER)
    s = f3(car + 0xA18) if car else l
    world = p.u32(WORLD)
    n, arr = p.u32(world + 8), p.u32(world + 0x10)
    objs = struct.unpack(f"<{n}I", p.read(arr, 4 * n))
    meshes, inst = {}, []
    for o in objs:
        try:
            sh = p.u32(o + 0xA8)
            if p.u32(sh) != VT_BVH:
                continue
            org = f3(o + 0x34)
            if math.dist((org[0], org[2]), (l[0], l[2])) > radius:
                continue
            if sh not in meshes:
                mi = p.u32(sh + 0x30)
                scale = f3(mi + 4)
                size, cap, data = struct.unpack("<3I", p.read(mi + 0x18, 12))
                vs, ts = [], []
                for j in range(size):
                    nt, ib, istr, nv, vb, vstr = struct.unpack("<6I", p.read(data + 32 * j, 24))
                    base = len(vs)
                    vraw = p.read(vb, vstr * nv)
                    for k in range(nv):
                        x, y, z = struct.unpack_from("<3f", vraw, k * vstr)
                        vs.append((x * scale[0], y * scale[1], z * scale[2]))
                    iraw = p.read(ib, istr * nt)
                    for k in range(nt):
                        a, b, c = struct.unpack_from("<3i", iraw, k * istr)
                        ts.append((a + base, b + base, c + base))
                meshes[sh] = (len(meshes), vs, ts)
            rows = [f3(o + 4), f3(o + 0x14), f3(o + 0x24)]
            inst.append((meshes[sh][0], rows, org))
        except OSError:
            continue
    with open(out, "w") as f:
        f.write(f"L {l[0]} {l[1]} {l[2]}\nS {s[0]} {s[1]} {s[2]}\n")
        for mid, vs, ts in sorted(meshes.values()):
            f.write(f"M {mid} {len(vs)} {len(ts)}\n")
            f.writelines(f"v {x} {y} {z}\n" for x, y, z in vs)
            f.writelines(f"t {a} {b} {c}\n" for a, b, c in ts)
        for mid, rows, org in inst:
            f.write(f"I {mid} " + " ".join(str(x) for r in rows for x in r) + f" {org[0]} {org[1]} {org[2]}\n")
    tri = sum(len(meshes_by[2]) for meshes_by in meshes.values())
    wt = sum(len([m for m in meshes.values() if m[0] == mid][0][2]) for mid, _, _ in inst)
    print(f"listener {tuple(round(x, 1) for x in l)}: {len(meshes)} unique meshes ({tri:,} triangles), "
          f"{len(inst)} instances ({wt:,} world triangles) -> {out}")


if __name__ == "__main__":
    main()
