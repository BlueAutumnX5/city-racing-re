r"""lightprobe.py - READ-ONLY (2026-11-19): why a rock taken into the object list changes colour (player: "rocks is
normal, but changing colors" - when picked, maybe when moved). The object draw 0x00410bd0 first calls 0x00405890 on
the object's LIGHT SET at +0xa3c: count +0x1a4, entries +0x68 (0x34 apart, light index at +0), each enabled with the
device's LightEnable. This prints, for every rock OBJECT in the static-object manager (0x026b1aa0) and for the nearest
GENERATED rocks: the light set, alpha +0x86c, texture slot +0x838, type +0x9d0. Run it, move the rock, run it again.
USAGE  py re-tools\lightprobe.py"""
import math
import os
import struct
import sys

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from livewatch import Proc, find_pid  # noqa: E402

MGR = 0x026B1AA0
FIELD = 0x0263F328
P_ON = 0x114


def lightset(p, o):
    base = o + 0xA3C
    n = struct.unpack("<i", p.read(base + 0x1A4, 4))[0]
    idx = [struct.unpack("<i", p.read(base + 0x68 + 0x34 * k, 4))[0] for k in range(max(0, min(n, 8)))]
    return n, idx


def name_of(p, o):
    raw = p.read(o + 0x8C8, 96)
    return raw.split(b"\0")[0].decode("latin-1", "replace")


def main():
    p = Proc(find_pid())
    n = p.u32(MGR + 0x5000)
    rocks = []
    for i in range(min(n, 0x1400)):
        o = p.u32(MGR + 4 * i)
        if not o:
            continue
        t = p.u32(o + 0x9D0)
        if t in (0x20, 0x40):
            rocks.append(o)
    print(f"manager: {n} objects, {len(rocks)} rock / tree OBJECTS")
    for o in rocks:
        pos = struct.unpack("<3f", p.read(o + 0x30, 12))
        cnt, idx = lightset(p, o)
        print(f"  OBJECT {o:#x} type {p.u32(o + 0x9D0):#x} {name_of(p, o)!r} at ({pos[0]:.1f}, {pos[1]:.1f}, {pos[2]:.1f}) "
              f"lights {cnt} {idx} alpha {struct.unpack('<f', p.read(o + 0x86C, 4))[0]:.2f} tex {p.u32(o + 0x838)} "
              f"active {p.u32(o + 0xA34)} visible {p.u32(o + 0xA28)}")
        # the generated rocks near it, for comparison
        near = []
        for g in range(min(p.u32(FIELD + 0x25B0), 400)):
            lst = p.u32(FIELD + 0x1930 + 4 * g)
            if not lst:
                continue
            part = p.u32(lst + 8)
            if part in (0, 0xFFFFFFFF) or p.u32(part + P_ON) == 0:
                continue
            arr, m = p.u32(lst), p.u32(lst + 4)
            for k in range(min(m, 200)):
                s = p.u32(arr + 4 * k)
                if s:
                    q = struct.unpack("<3f", p.read(s + 0x30, 12))
                    near.append((math.dist(q, pos), s, q))
        for d, s, q in sorted(near)[:3]:
            cnt, idx = lightset(p, s)
            print(f"      generated {s:#x} {d:5.1f} m away: lights {cnt} {idx} alpha "
                  f"{struct.unpack('<f', p.read(s + 0x86C, 4))[0]:.2f} tex {p.u32(s + 0x838)}")


if __name__ == "__main__":
    main()
