"""READ-ONLY (2026-11-13 night): why did a race billboard stand beside the Type-05 S160 bridge at (872, 17, -834)
with `boardbridge` (margin 15 m) installed? Player's pictures: Eye X868 Y30 Z-829 (on the deck), X878 Y12 Z-821.

Reads from the running game, nothing is written:
  * every BRIDGE (GTYPE 0x80) in the static manager 0x026b1aa0 (list +0, count +0x5000): position, matrix rows,
    model +0x8a4, its box pointers *[model+0x25c] (min) / *[model+0x29c] (size) and their values, ball +0xa18 / +0x8b4
  * the current race board [0x02649368+0x13d98] and the course start (the board spot) [0x02649368+0xdd88]
  * for the board spot: the distance outside each nearby bridge's footprint exactly as BB_CAVE measures it, and the
    margin installed in BB_DATA (.crhl +0x1DD80)
Usage: bridgeboard.py [R=400]   (bridges within R m of the camera)
"""
import math
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
from livewatch import Proc, find_pid, CAMERA

SMGR = 0x026B1AA0
TMGR = 0x02649368
BB_DATA = 0x02711000 + 0x1DD80
R = float(sys.argv[1]) if len(sys.argv) > 1 else 400.0
p = Proc(find_pid())
f = lambda a: struct.unpack("<f", p.read(a, 4))[0]
v3 = lambda a: struct.unpack("<3f", p.read(a, 12))


def cave_dist(o, pt):
    """BB_CAVE's footprint distance (m) of point pt from bridge object o, or None (-> the ball test)"""
    model = p.u32(o + 0x8A4)
    if not model:
        return None, "no model"
    pmin, psz = p.u32(model + 0x25C), p.u32(model + 0x29C)
    if not pmin or not psz:
        return None, f"box ptrs {pmin:#x} {psz:#x}"
    mn, sz = v3(pmin), v3(psz)
    right, fwd, pos = v3(o), v3(o + 0x20), v3(o + 0x30)
    d = [pt[k] - pos[k] for k in range(3)]
    lx = sum(d[k] * right[k] for k in range(3))
    lz = sum(d[k] * fwd[k] for k in range(3))
    ox = max(0.0, abs(lx - (mn[0] + sz[0] / 2)) - sz[0] / 2)
    oz = max(0.0, abs(lz - (mn[2] + sz[2] / 2)) - sz[2] / 2)
    return math.hypot(ox, oz), (f"min {tuple(round(x, 2) for x in mn)} size {tuple(round(x, 2) for x in sz)} "
                                f"|right| {math.hypot(*right):.3f} |fwd| {math.hypot(*fwd):.3f} local x {lx:.1f} z {lz:.1f}")


def main():
    eye = v3(p.u32(CAMERA) + 0x70)
    margin = f(BB_DATA)
    print(f"camera {tuple(round(x, 1) for x in eye)}; BB_DATA margin {margin:g} m (margin^2 {f(BB_DATA + 4):g})")
    call = p.read(0x004406B8, 5)
    print(f"0x004406b8: {call.hex()} -> {0x004406B8 + 5 + struct.unpack('<i', call[1:])[0]:#x} (BB_CAVE 0x272ec00)")
    board = p.u32(TMGR + 0x13D98)
    spot = v3(TMGR + 0xDD88)
    n = p.u32(TMGR + 0x13D88)
    print(f"race board object {board:#x}" + (f" at {tuple(round(x, 1) for x in v3(board + 0x30))}" if board else "")
          + f"; course points {n}, start (board spot) {tuple(round(x, 1) for x in spot)}")
    count = p.u32(SMGR + 0x5000)
    objs = struct.unpack(f"<{count}I", p.read(SMGR, 4 * count))
    nb = 0
    for o in objs:
        if p.u32(o + 0x9D0) & 0x80 == 0:
            continue
        nb += 1
        pos = v3(o + 0x30)
        if math.dist((pos[0], pos[2]), (eye[0], eye[2])) > R:
            continue
        ball = v3(o + 0xA18)
        print(f"\nbridge {o:#x} pos {tuple(round(x, 1) for x in pos)} ball {tuple(round(x, 1) for x in ball)} "
              f"r {f(o + 0x8B4):.1f}")
        for name, pt in (("camera", eye), ("board spot", spot)) + ((("board obj", v3(board + 0x30)),) if board else ()):
            d, why = cave_dist(o, pt)
            print(f"   {name:<10} footprint distance {('%.1f m' % d) if d is not None else '-'}  "
                  f"({'REFUSED' if d is not None and d <= margin else 'allowed'})  {why}")
    print(f"\n{nb} bridges in the manager ({count} objects)")


if __name__ == "__main__":
    main()
