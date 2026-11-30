r"""velprobe.py - READ-ONLY: is car+0xc20..+0xc28 the car's velocity in m/s? (2026-11-20, engine smoke spacing)
Prints, for the moving cars, the game's speed (+0x7f70, km/h) against |(+0xc20, +0xc28)| x 3.6 and the y part."""
import math
import os
import struct
import sys

HERE = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
sys.path.insert(0, HERE)
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import racemod  # noqa: E402
from livewatch import Proc, find_pid  # noqa: E402

MGR = 0x02649368
CL_LIST = 0x02711000 + 0x153000

p = Proc(find_pid())
n = p.u32(MGR + 0x128)
lst = CL_LIST if p.u32(CL_LIST) else MGR + 0x28
rows = []
for i in range(min(n, 1024)):
    c = p.u32(lst + 4 * i)
    if not c:
        continue
    kmh = struct.unpack("<f", p.read(c + 0x7F70, 4))[0]
    vx, vy, vz = struct.unpack("<3f", p.read(c + 0xC20, 12))
    rows.append((abs(kmh), kmh, math.hypot(vx, vz) * 3.6, vy, p.u32(c + 0xC8C) & 0xFF))
rows.sort(reverse=True)
print(f"{len(rows)} cars; the 12 fastest: game km/h | |c20,c28| x 3.6 | c24 (m/s up) | role")
for _, kmh, v, vy, role in rows[:12]:
    print(f"  {kmh:8.2f} | {v:8.2f} | {vy:6.2f} | {role}")
