r"""meshprobe.py - READ-ONLY: the triangles of the static BVH triangle-mesh shapes round the camera (2026-11-22, audio
design step 2). btBvhTriangleMeshShape (vtable 0x5805fc): +0x0c margin, +0x10 local AABB min, +0x20 max, +0x30 the
mesh interface. Bullet 2.6x btTriangleIndexVertexArray, read from a raw dump first (printed) and then parsed:
    +0x00 vtable, scaling (vec3, at +0x04 or +0x10), then btAlignedObjectArray<btIndexedMesh>{size, capacity, data}
    btIndexedMesh: numTriangles, indexBase, indexStride, numVertices, vertexBase, vertexStride (6 dwords, maybe more)
Prints the dump of one mesh interface, then for every BVH shape within the radius: triangle / vertex counts, and the
total - what a sound-ray snapshot would have to copy.

    meshprobe.py [radius m, default 200] [--dump]"""
import math
import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from livewatch import Proc, find_pid  # noqa: E402

WORLD, CAMERA, CAM_EYE = 0x02610028, 0x02610010, 0x70
VT_BVH = 0x5805FC


def main():
    radius = float(sys.argv[1]) if len(sys.argv) > 1 and not sys.argv[1].startswith("-") else 200.0
    p = Proc(find_pid())
    f3 = lambda a: struct.unpack("<3f", p.read(a, 12))
    l = f3(p.u32(CAMERA) + CAM_EYE)
    world = p.u32(WORLD)
    n, arr = p.u32(world + 8), p.u32(world + 0x10)
    objs = struct.unpack(f"<{n}I", p.read(arr, 4 * n))
    shown = False
    tot_t = tot_v = 0
    rows = []
    shapes_seen = set()
    for o in objs:
        try:
            sh = p.u32(o + 0xa8)
            if p.u32(sh) != VT_BVH:
                continue
            org = f3(o + 0x34)
            d = math.dist((org[0], org[2]), (l[0], l[2]))
            if d > radius:
                continue
            mi = p.u32(sh + 0x30)
            raw = struct.unpack("<16I", p.read(mi, 64))
            if not shown or "--dump" in sys.argv:
                print(f"mesh interface {mi:#x} (shape {sh:#x}): " + " ".join(f"{x:08x}" for x in raw))
                shown = True
            # find the indexed-mesh array: a (size, capacity, pointer) triple with 1 <= size <= capacity < 1000
            parsed = None
            for k in range(1, 12):
                size, cap, ptr = raw[k], raw[k + 1], raw[k + 2]
                if 1 <= size <= cap < 1000 and ptr > 0x10000:
                    parsed = (k, size, ptr)
                    break
            if not parsed:
                rows.append((d, o, sh, "no indexed-mesh array found"))
                continue
            k, size, ptr = parsed
            tri = ver = 0
            sub = []
            for j in range(size):
                im = struct.unpack("<8I", p.read(ptr + 32 * j, 32))
                tri += im[0]
                ver += im[3]
                sub.append(im)
            tot_t += tri
            tot_v += ver
            shared = "shared" if sh in shapes_seen else ""
            shapes_seen.add(sh)
            rows.append((d, o, sh, f"array at +{4 * k:#x}: {size} part(s), {tri} triangles, {ver} vertices "
                                    f"(first: idx stride {sub[0][2]}, vtx stride {sub[0][5]}, raw "
                                    + " ".join(f"{x:x}" for x in sub[0]) + f") {shared}"))
        except OSError as e:
            rows.append((0, o, 0, f"read failed {e}"))
    rows.sort()
    for d, o, sh, txt in rows:
        print(f"  {d:6.1f} m  obj {o:#x} shape {sh:#x}: {txt}")
    print(f"\n{len(rows)} static triangle meshes within {radius:g} m: {tot_t:,} triangles, {tot_v:,} vertices "
          f"(~{tot_t * 36 / 1e6:.1f} MB as world-space float triangles)")


if __name__ == "__main__":
    main()
