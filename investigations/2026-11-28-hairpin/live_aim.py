r"""live_aim.py - READ ONLY (2026-11-28): one snapshot of every AI car's steering inputs in the running game.
role, speed +0x7f70, top +0x7f74, the racer look divisor +0x7fa4, width +0x8b4, route count +0x7f44 / target +0x7f48,
aim +0x1e90 and how many route points ahead of `target` the aim sits (nearest point to the aim)."""
import math
import os
import struct
import sys

WORK = r"D:\Projects Overflow\City Racing Work"
sys.path.insert(0, WORK)
sys.path.insert(0, os.path.join(WORK, "re-tools"))
from livewatch import Proc, find_pid  # noqa: E402

PLAYER, MGR, CL_LIST = 0x012D0C88, 0x02649368, 0x02711000 + 0x153000
ROLES = {0: "you", 1: "racer", 2: "police", 3: "traffic"}


def f(p, a):
    return struct.unpack("<f", p.read(a, 4))[0]


def main():
    pid = find_pid()
    if not pid:
        print("game.exe not running")
        return 1
    p = Proc(pid)
    me = p.u32(PLAYER)
    n = p.u32(MGR + 0x128)
    try:
        lst = CL_LIST if p.u32(CL_LIST) else MGR + 0x28
    except OSError:
        lst = MGR + 0x28  # this build has no long car list
    print(f"cars {n}, player {me:#x}")
    for i in range(min(n, 1024)):
        c = p.u32(lst + 4 * i)
        if not c or c == me:
            continue
        role = ROLES.get(p.u32(c + 0xC8C) & 0xFF, "?")
        x, y, z = struct.unpack("<3f", p.read(c + 0xA18, 12))
        cnt, tgt = p.u32(c + 0x7F44), p.u32(c + 0x7F48)
        aim = struct.unpack("<3f", p.read(c + 0x1E90, 12))
        st = p.u32(c + 0x1E74)
        ahead = "-"
        if 0 < cnt <= 2000 and tgt < cnt:
            pts = [struct.unpack("<3f", p.read(c + 0x1ECC + 12 * k, 12)) for k in range(tgt, min(cnt, tgt + 8))]
            d = [math.hypot(q[0] - aim[0], q[2] - aim[2]) for q in pts]
            k = min(range(len(d)), key=d.__getitem__)
            ahead = f"+{k} ({d[k]:.1f} m)"
        print(f"  {c:#010x} {role:7} state {st} v {f(p, c + 0x7F70):6.1f} top {f(p, c + 0x7F74):6.1f} "
              f"7fa4 {f(p, c + 0x7FA4):7.2f} w {f(p, c + 0x8B4):4.2f} route {tgt}/{cnt} aim {ahead} "
              f"at ({x:.0f},{z:.0f})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
