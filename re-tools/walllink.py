r"""walllink.py - READ-ONLY (audio Stage 1, 2026-11-22): does a BUILDING's model hold its collision mesh at model+0x410
(static: 0x00407373 stores the new btBvhTriangleMeshShape there), and which way round is the game object's matrix?

For the building objects (type 0x100, active) in the land parts round the camera (the echo system's own walk): model
[o+0x8a4], shape [m+0x410] -> vtable 0x5805fc? Then the Bullet collision object using that same shape whose origin
(+0x34) is nearest the game object's origin (+0x30): its basis rows (+0x04/+0x14/+0x24) vs the game matrix rows
(o+0/+0x10/+0x20). Bullet: world_k = o_k + row_k . local. If the game matrix is D3D-style (world = O + sum l_j R_j),
the Bullet rows equal the game matrix TRANSPOSED.

    walllink.py [radius m, default 120]"""
import math
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from livewatch import Proc, find_pid  # noqa: E402

MAP = 0x012D0CE0
PART_N, PART_TABLE = MAP + 0x10C, MAP + 0x158
CAMERA, CAM_EYE, WORLD = 0x02610010, 0x70, 0x02610028
VT_BVH = 0x5805FC


def main():
    radius = float(sys.argv[1]) if len(sys.argv) > 1 else 120.0
    p = Proc(find_pid())
    f3 = lambda a: struct.unpack("<3f", p.read(a, 12))
    l = f3(p.u32(CAMERA) + CAM_EYE)
    world = p.u32(WORLD)
    n, arr = p.u32(world + 8), p.u32(world + 0x10)
    bullet = {}
    for o in struct.unpack(f"<{n}I", p.read(arr, 4 * n)):
        try:
            bullet.setdefault(p.u32(o + 0xA8), []).append(o)
        except OSError:
            pass
    parts = p.u32(PART_N)
    px, pz = int((l[0] + 1200) / 120), int((1200 - l[2]) / 120)
    stats = {"buildings": 0, "shape is BVH": 0, "shape in Bullet": 0, "transposed": 0, "same rows": 0, "neither": 0,
             "scaled": 0}
    shown = 0
    for zz in range(max(0, pz - 2), min(parts, pz + 3)):
        for xx in range(max(0, px - 2), min(parts, px + 3)):
            part = p.u32(PART_TABLE + 4 * (zz * parts + xx))
            if not part or not p.u32(part + 0x114):
                continue
            for k in range(min(p.u32(part + 0x5324), 0x1400)):
                o = p.u32(part + 0x324 + 4 * k)
                if not o or p.u32(o + 0x9D0) != 0x100 or not p.u32(o + 0xA34):
                    continue
                org = f3(o + 0x30)
                if math.dist((org[0], org[2]), (l[0], l[2])) > radius:
                    continue
                stats["buildings"] += 1
                m = p.u32(o + 0x8A4)
                sh = p.u32(m + 0x410) if m else 0
                if not sh or p.u32(sh) != VT_BVH:
                    if shown < 3:
                        print(f"  object {o:#x}: model {m:#x} +0x410 = {sh:#x} (vtable {p.u32(sh) if sh else 0:#x})")
                        shown += 1
                    continue
                stats["shape is BVH"] += 1
                cands = bullet.get(sh, [])
                if not cands:
                    continue
                stats["shape in Bullet"] += 1
                bo = min(cands, key=lambda b: math.dist(f3(b + 0x34), org))
                R = [f3(o), f3(o + 0x10), f3(o + 0x20)]
                B = [f3(bo + 4), f3(bo + 0x14), f3(bo + 0x24)]
                RT = [[R[j][k] for j in range(3)] for k in range(3)]
                err_t = max(abs(B[i][j] - RT[i][j]) for i in range(3) for j in range(3))
                err_s = max(abs(B[i][j] - R[i][j]) for i in range(3) for j in range(3))
                if any(abs(math.sqrt(sum(x * x for x in r)) - 1) > 0.01 for r in R):
                    stats["scaled"] += 1
                if err_t < 1e-3:
                    stats["transposed"] += 1
                elif err_s < 1e-3:
                    stats["same rows"] += 1
                else:
                    stats["neither"] += 1
                    if shown < 6:
                        print(f"  object {o:#x}: game rows {R}, bullet rows {B}, origin game {org} bullet {f3(bo + 0x34)}")
                        shown += 1
    print(f"camera {tuple(round(x, 1) for x in l)}, within {radius:g} m:")
    for k, v in stats.items():
        print(f"  {k:16s} {v}")


if __name__ == "__main__":
    main()
