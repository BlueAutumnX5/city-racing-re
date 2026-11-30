r"""wallcheck2.py - READ-ONLY (audio Stage 1, 2026-11-22): for buildings round the camera, the WORLD corners of their mesh
two ways - (a) as crdrive's glue will place them: game object origin +0x30 + rows transposed (MATRIX_TRANSPOSED),
(b) Bullet's own: collision object origin +0x34, basis rows +0x04.. - and the largest difference. 0 = the glue puts
every wall exactly where the physics has it."""
import math
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from livewatch import Proc, find_pid  # noqa: E402

MAP = 0x012D0CE0
PART_N, PART_TABLE = MAP + 0x10C, MAP + 0x158
CAMERA, CAM_EYE, WORLD = 0x02610010, 0x70, 0x02610028


def main():
    radius = float(sys.argv[1]) if len(sys.argv) > 1 else 200.0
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
    worst, count, org_worst, unmatched = 0.0, 0, 0.0, 0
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
                m = p.u32(o + 0x8A4)
                sh = p.u32(m + 0x410)
                if p.u32(sh) != 0x5805FC or sh not in bullet:
                    unmatched += 1
                    continue
                bo = min(bullet[sh], key=lambda b: math.dist(f3(b + 0x34), org))
                borg = f3(bo + 0x34)
                org_worst = max(org_worst, math.dist(borg, org))
                R = [f3(o), f3(o + 0x10), f3(o + 0x20)]
                B = [f3(bo + 4), f3(bo + 0x14), f3(bo + 0x24)]
                mi = p.u32(sh + 0x30)
                im = p.u32(mi + 0x20)
                nv, vb, vs = p.u32(im + 12), p.u32(im + 16), p.u32(im + 20)
                sc = f3(mi + 4)
                for vi in range(0, nv, max(1, nv // 16)):
                    v = f3(vb + vi * vs)
                    v = (v[0] * sc[0], v[1] * sc[1], v[2] * sc[2])
                    a = tuple(org[kk] + sum(v[j] * R[j][kk] for j in range(3)) for kk in range(3))
                    b = tuple(borg[kk] + sum(B[kk][j] * v[j] for j in range(3)) for kk in range(3))
                    worst = max(worst, math.dist(a, b))
                    count += 1
    print(f"camera {tuple(round(x, 1) for x in l)}, {radius:g} m: {count} mesh corners compared; largest difference "
          f"{worst * 1000:.2f} mm; object origins differ by at most {org_worst * 1000:.2f} mm; "
          f"{unmatched} building(s) without a matching mesh")


if __name__ == "__main__":
    main()
