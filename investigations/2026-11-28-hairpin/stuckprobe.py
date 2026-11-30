r"""stuckprobe.py - READ ONLY: every racer now: position, speed, AI state, route count/target, engine damage, throttle,
pedal, the aim's local direction, its distance to the route target point; plus the hairpins state words (HP_STATE)."""
import os
import struct
import sys

WORK = r"D:\Projects Overflow\City Racing Work"
sys.path.insert(0, WORK)
sys.path.insert(0, os.path.join(WORK, "re-tools"))
from livewatch import Proc, find_pid  # noqa: E402
import racemod  # noqa: E402

PLAYER, MGR = 0x012D0C88, 0x02649368
p = Proc(find_pid())
me = p.u32(PLAYER)
st_va = racemod.HP_STATE
print("HP_STATE words", [hex(p.u32(st_va + 4 * i)) for i in range(3)])
n = p.u32(MGR + 0x128)
CL_LIST = 0x02711000 + 0x153000
try:
    LST = CL_LIST if p.u32(CL_LIST) else MGR + 0x28
except OSError:
    LST = MGR + 0x28
print('cars', n)
for i in range(min(n, 1024)):
    c = p.u32(LST + 4 * i)
    if not c or c == me:
        continue
    role = p.u32(c + 0xC8C) & 0xFF
    if role != 1:
        continue
    x, y, z = struct.unpack("<3f", p.read(c + 0xA18, 12))
    st = p.u32(c + 0x1E74)
    cnt, tgt = p.u32(c + 0x7F44), p.u32(c + 0x7F48)
    dmg = struct.unpack("<f", p.read(c + 0x7FD8, 4))[0]
    thr = struct.unpack("<f", p.read(c + 0x7F8C, 4))[0]
    ped = struct.unpack("<f", p.read(c + 0x7F94, 4))[0]
    lx = struct.unpack("<f", p.read(c + 0x7F4C, 4))[0]
    lz = struct.unpack("<f", p.read(c + 0x7F54, 4))[0]
    vt = struct.unpack("<f", p.read(c + 0x7F74, 4))[0]
    tp = struct.unpack("<3f", p.read(c + 0x1ECC + 12 * min(tgt, max(cnt - 1, 0)), 12)) if cnt else (0, 0, 0)
    d = ((tp[0] - x) ** 2 + (tp[2] - z) ** 2) ** 0.5
    print(f"car {c:#x} ({x:7.1f},{y:5.1f},{z:7.1f}) st {st} cnt {cnt} tgt {tgt} dist-to-target {d:6.1f}  "
          f"dmg {dmg:.3f} thr {thr:8.1f} pedal {ped:7.1f} ldir ({lx:+.2f},{lz:+.2f}) top {vt:.1f}")
