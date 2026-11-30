r"""powerprobe.py - READ ONLY: engine force / design speed / accel / upgrade levels of your car and every racer, to see
whether racers copy your car (your temporary Uber Atom acceleration)."""
import os
import struct
import sys

WORK = r"D:\Projects Overflow\City Racing Work"
sys.path.insert(0, WORK)
sys.path.insert(0, os.path.join(WORK, "re-tools"))
from livewatch import Proc, find_pid  # noqa: E402

PLAYER, MGR, CL_LIST = 0x012D0C88, 0x02649368, 0x02711000 + 0x153000
p = Proc(find_pid())
me = p.u32(PLAYER)


def f(c, o):
    return struct.unpack("<f", p.read(c + o, 4))[0]


def show(tag, c):
    print(f"{tag:8} {c:#x}  Fmax {f(c, 0x7F84):8.1f} fbase {f(c, 0x7F88):8.1f}  Vd(+7f74) {f(c, 0x7F74):6.1f}"
          f"  accel {f(c, 0x7F78):6.3f} base {f(c, 0x7F7C):6.3f}  lvls {p.u32(c + 0x7FDC)},{p.u32(c + 0x7FE0)},"
          f"{p.u32(c + 0x7FE4)},{p.u32(c + 0x7FE8)}  grip {f(c, 0x7FA4):.2f}")


show("YOU", me)
try:
    lst = CL_LIST if p.u32(CL_LIST) else MGR + 0x28
except OSError:
    lst = MGR + 0x28
for i in range(min(p.u32(MGR + 0x128), 1024)):
    c = p.u32(lst + 4 * i)
    if c and c != me and p.u32(c + 0xC8C) & 0xFF == 1:
        show("racer", c)
