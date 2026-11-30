r"""echoscan.py - READ-ONLY: which objects round the camera the echo system uses as walls, and why the others are not
(2026-11-22, the player: "the tunnel road that we build using buildings placed many times, I hear no echoes in there").
The same reads as crdrive echo.rs glue::gather: the land parts within 200 m of the camera, each part's object list
(+0x324, count +0x5324), an object counts if type +0x9d0 == 0x100 (building), active +0xa34, model +0x8a4 with its box
(min +0x25c, size +0x29c), axes sane, UP axis upright (|up.y| >= 0.9), half height >= 1 m. Its 4 SIDE faces reflect;
tops / bottoms never do.

    echoscan.py [radius m, default 40]"""
import math
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from livewatch import Proc, find_pid  # noqa: E402

MAP = 0x012D0CE0
PART_N, PART_TABLE = MAP + 0x10C, MAP + 0x158
CAMERA, CAM_EYE = 0x02610010, 0x70
P_ON, P_LIST, P_COUNT, LIST_CAP = 0x114, 0x324, 0x5324, 0x1400
O_MODEL, O_TYPE, O_ACTIVE = 0x8A4, 0x9D0, 0xA34
M_MIN, M_SIZE = 0x25C, 0x29C
T_BUILDING = 0x100


def main():
    radius = float(sys.argv[1]) if len(sys.argv) > 1 else 40.0
    p = Proc(find_pid())
    f3 = lambda a: struct.unpack("<3f", p.read(a, 12))
    cam = p.u32(CAMERA)
    l = f3(cam + CAM_EYE)
    parts = p.u32(PART_N)
    print(f"camera (listener) at ({l[0]:.1f}, {l[1]:.1f}, {l[2]:.1f}); {parts} x {parts} land parts")
    px, pz = int((l[0] + 1200) / 120), int((1200 - l[2]) / 120)
    used_200 = 0
    near = []
    types = {}
    for zz in range(max(0, pz - 2), min(parts, pz + 3)):
        for xx in range(max(0, px - 2), min(parts, px + 3)):
            part = p.u32(PART_TABLE + 4 * (zz * parts + xx))
            if not part or not p.u32(part + P_ON):
                continue
            n = min(p.u32(part + P_COUNT), LIST_CAP)
            for k in range(n):
                o = p.u32(part + P_LIST + 4 * k)
                if not o:
                    continue
                typ, act, m = p.u32(o + O_TYPE), p.u32(o + O_ACTIVE), p.u32(o + O_MODEL)
                ax = [f3(o), f3(o + 0x10), f3(o + 0x20)]
                org = f3(o + 0x30)
                why, box = [], None
                if not m:
                    why.append("no model")
                else:
                    pa, ps = p.u32(m + M_MIN), p.u32(m + M_SIZE)
                    if not pa or not ps:
                        why.append("model has no box")
                    else:
                        mn, sz = f3(pa), f3(ps)
                        c = list(org)
                        h = []
                        bad = False
                        for i in range(3):
                            al = math.sqrt(sum(x * x for x in ax[i]))
                            if not (0.01 < al < 100) or not (0 <= sz[i] < 2000):
                                bad = True
                                break
                            for j in range(3):
                                c[j] += ax[i][j] * (mn[i] + 0.5 * sz[i])
                            h.append(0.5 * sz[i] * al)
                        if bad:
                            why.append("box axes / size out of range")
                        else:
                            up_y = ax[1][1] / math.sqrt(sum(x * x for x in ax[1]))
                            box = (c, h, up_y)
                            if abs(up_y) < 0.9:
                                why.append(f"TILTED (up.y {up_y:+.2f}: only upright boxes count)")
                            if h[1] < 1.0:
                                why.append(f"too flat (half height {h[1]:.2f} m < 1)")
                if typ != T_BUILDING:
                    why.append(f"not a building (type {typ:#x})")
                if not act:
                    why.append("inactive")
                pos = box[0] if box else org
                d = math.dist((pos[0], pos[2]), (l[0], l[2]))
                if not why and d < 200:
                    used_200 += 1
                if d <= radius:
                    near.append((d, o, typ, why, box))
                types[typ] = types.get(typ, 0) + 1
    near.sort()
    print(f"buildings the echo system can use within 200 m: {used_200} (it keeps the nearest 256)")
    print(f"objects within {radius:g} m (nearest first):")
    for d, o, typ, why, box in near:
        size = f"{2 * box[1][0]:.1f} x {2 * box[1][1]:.1f} x {2 * box[1][2]:.1f} m" if box else "?"
        print(f"  {d:5.1f} m  {o:#010x}  type {typ:#06x}  {size:24s} {'USED (4 side walls)' if not why else 'skipped: ' + '; '.join(why)}")
    print("object types in the nearby parts: " + ", ".join(f"{t:#x} x{n}" for t, n in sorted(types.items())))


if __name__ == "__main__":
    main()
