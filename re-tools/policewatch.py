"""policewatch.py - READ-ONLY look at racemod `racerchase` in the running game (2026-11-22): the doors' state block
(PC_STATE: 1 = crdrive.dll / cr_police loaded, -1 = failed), the settings crdrive reads, and every car in the list
(role 1 racer / 2 police / 3 traffic, state, km/h, distance to you). Usage: policewatch.py [seconds=0 = one look]"""
import ctypes
import math
import os
import struct
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
import cpuprofile as cp  # noqa: E402

MGR, PLAYER = 0x02649368, 0x012D0C88
PC_STATE = 0x02711000 + 0x158000
SETTINGS = 0x02706300
pid = cp.find_process()
if not pid:
    sys.exit("game not running")
h = cp.k32.OpenProcess(0x0010, False, pid)


def rd(a, n):
    b = ctypes.create_string_buffer(n)
    got = ctypes.c_size_t()
    cp.k32.ReadProcessMemory(h, ctypes.c_void_p(a), b, n, ctypes.byref(got))
    return b.raw[:got.value]


u32 = lambda a: struct.unpack("<I", rd(a, 4))[0]
f32 = lambda a: struct.unpack("<f", rd(a, 4))[0]
ROLE = {0: "you?", 1: "racer", 2: "police", 3: "traffic"}


def look():
    st, fn, t, t2 = struct.unpack("<iIII", rd(PC_STATE, 16))
    heat = f32(PC_STATE + 16)
    print(f"PC_STATE {st} (1 = loaded)  cr_police {fn:#x}  last target {t:#x}  heat {heat:.2f}")
    print(f"settings: racers {u32(SETTINGS + 48)} traffic {u32(SETTINGS + 52)} never-you {u32(SETTINGS + 56)} "
          f"sight {f32(SETTINGS + 60):g} evade {f32(SETTINGS + 72):g}   your wanted {f32(0x012D044C):.2f}")
    me = u32(PLAYER)
    mx, _, mz = struct.unpack("<3f", rd(me + 0xa18, 12)) if me else (0, 0, 0)
    cl = u32(0x02711000 + 0x153000)
    lst = 0x02711000 + 0x153000 if cl else MGR + 0x28
    n = u32(MGR + 0x128)
    rows = []
    for i in range(min(n, 256)):
        c = u32(lst + 4 * i)
        if not c or len(rd(c + 0x1e74, 4)) < 4:
            continue
        role, state = u32(c + 0xc8c), u32(c + 0x1e74)
        x, _, z = struct.unpack("<3f", rd(c + 0xa18, 12))
        rows.append((role, c, state, u32(c + 0x1e78), f32(c + 0x7f70), math.hypot(x - mx, z - mz)))
    print(f"{n} cars:", {ROLE.get(r, r): sum(1 for x in rows if x[0] == r) for r in sorted({x[0] for x in rows})})
    for role, c, state, prev, v, d in sorted(rows):
        if role in (1, 2) or c == me:
            print(f"  {'YOU ' if c == me else '    '}{ROLE.get(role, role):7s} {c:08x} state {state} (was {prev}) "
                  f"{v:6.1f} km/h  {d:6.0f} m")


secs = float(sys.argv[1]) if len(sys.argv) > 1 else 0
end = time.time() + secs
while True:
    look()
    if time.time() >= end:
        break
    time.sleep(1.0)
    print()
