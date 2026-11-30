r"""heightprobe.py - READ-ONLY: the player's car height (car+0xa18 y) vs the height map under it, twice a second
(2026-11-16: traffic's 'room to the side must be road-level ground' rule needs the real ride height and the bridge case).
USAGE  py re-tools\heightprobe.py [seconds]"""
import os
import struct
import sys
import time

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
from livewatch import Proc, find_pid  # noqa: E402

PLAYER = 0x012D0C88
HEIGHTS = 0x012D0CE0 + 0x215C


def ground(p, x, z):
    fx = min(max((x + 1200.0) * 0.25, 0.0), 598.999)
    fz = min(max((1200.0 - z) * 0.25, 0.0), 598.999)
    c, r = int(fx), int(fz)
    u, v = fx - c, fz - r
    at = lambda rr, cc: struct.unpack("<f", p.read(HEIGHTS + 4 * (rr * 600 + cc), 4))[0]
    a = at(r, c) * (1 - u) + at(r, c + 1) * u
    b = at(r + 1, c) * (1 - u) + at(r + 1, c + 1) * u
    return a * (1 - v) + b * v


def main():
    secs = float(sys.argv[1]) if len(sys.argv) > 1 else 20.0
    p = Proc(find_pid())
    t0 = time.time()
    while time.time() - t0 < secs:
        car = p.u32(PLAYER)
        x, y, z = struct.unpack("<3f", p.read(car + 0xA18, 12))
        g = ground(p, x, z)
        print(f"x {x:8.1f} z {z:8.1f}  car y {y:7.2f}  ground {g:7.2f}  car above ground {y - g:6.2f} m", flush=True)
        time.sleep(0.5)


if __name__ == "__main__":
    main()
