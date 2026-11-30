r"""echodump.py - READ-ONLY: the building boxes the echo system would use round the camera (exactly as echo.rs gather
builds them: centre, unit axes, half sizes), the camera eye and the player's car position + velocity, as a text file for
crdrive's test replay_echo_scene (echo_proto.rs). 2026-11-22: the player's tunnel.

    echodump.py <out.txt> [radius m, default 200]"""
import math
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from livewatch import Proc, find_pid  # noqa: E402

MAP = 0x012D0CE0
PART_N, PART_TABLE = MAP + 0x10C, MAP + 0x158
CAMERA, CAM_EYE, PLAYER = 0x02610010, 0x70, 0x012D0C88


def main():
    out, radius = sys.argv[1], float(sys.argv[2]) if len(sys.argv) > 2 else 200.0
    p = Proc(find_pid())
    f3 = lambda a: struct.unpack("<3f", p.read(a, 12))
    l = f3(p.u32(CAMERA) + CAM_EYE)
    car = p.u32(PLAYER)
    s, vel = f3(car + 0xA18), f3(car + 0xC20)
    parts = p.u32(PART_N)
    px, pz = int((l[0] + 1200) / 120), int((1200 - l[2]) / 120)
    lines = [f"L {l[0]} {l[1]} {l[2]}", f"S {s[0]} {s[1]} {s[2]} {vel[0]} {vel[1]} {vel[2]}"]
    n = 0
    for zz in range(max(0, pz - 2), min(parts, pz + 3)):
        for xx in range(max(0, px - 2), min(parts, px + 3)):
            part = p.u32(PART_TABLE + 4 * (zz * parts + xx))
            if not part or not p.u32(part + 0x114):
                continue
            for k in range(min(p.u32(part + 0x5324), 0x1400)):
                o = p.u32(part + 0x324 + 4 * k)
                if not o or p.u32(o + 0x9D0) != 0x100 or not p.u32(o + 0xA34):
                    continue
                m = p.u32(o + 0x8A4)
                pa, ps = (p.u32(m + 0x25C), p.u32(m + 0x29C)) if m else (0, 0)
                if not pa or not ps:
                    continue
                mn, sz = f3(pa), f3(ps)
                ax = [f3(o), f3(o + 0x10), f3(o + 0x20)]
                c = list(f3(o + 0x30))
                h, u = [], []
                ok = True
                for i in range(3):
                    al = math.sqrt(sum(x * x for x in ax[i]))
                    if not (0.01 < al < 100) or not (0 <= sz[i] < 2000):
                        ok = False
                        break
                    u.append([x / al for x in ax[i]])
                    h.append(0.5 * sz[i] * al)
                    for j in range(3):
                        c[j] += ax[i][j] * (mn[i] + 0.5 * sz[i])
                if not ok or abs(u[1][1]) < 0.9 or h[1] < 1.0:
                    continue
                if math.dist((c[0], c[2]), (l[0], l[2])) - math.hypot(h[0], h[2]) > radius:
                    continue
                lines.append("B " + " ".join(str(x) for x in c + u[0] + u[1] + u[2] + h) + f" {o}")
                n += 1
    open(out, "w").write("\n".join(lines) + "\n")
    print(f"listener {l}, car {s} at {math.hypot(vel[0], vel[2]) * 3.6:.0f} km/h, {n} buildings -> {out}")


if __name__ == "__main__":
    main()
