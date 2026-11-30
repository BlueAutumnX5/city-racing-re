r"""tvolcano.py - pictures of the volcano at a few pitches (scratch copy), to frame the view-box test.
USAGE  py tvolcano.py new|old"""
import math
import os
import struct
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import tbatch1 as B  # noqa: E402

T = B.T
MODE = sys.argv[1]
B.MODE = MODE
B.setup()
g = T.Game()
try:
    for _ in range(240):
        if g.h and g.u(B.SHAPE_AT) and g.u(T.CAMERA):
            break
        time.sleep(0.5)
    time.sleep(8.0)
    g.front()
    H = B.heights(g)
    px, pz = 624.0, -532.0
    cx, cy, cz = px, 100.0, pz - 118.0
    yaw, dot = B.yaw_toward(g, cx, cy, cz, 0.0, 1.0)
    print(f"yaw {yaw:.2f} dot {dot:.2f}; ground under the camera {B.ground(H, cx, cz):.1f}, peak {B.ground(H, px, pz):.1f}")
    for pitch in (0.0, 0.3, 0.6, 0.9):
        B.put_cam(g, cx, cy, cz, yaw, pitch)
        time.sleep(1.5)
        c = g.u(T.CAMERA)
        e = struct.unpack("<3f", g.rd(c + 0x70, 12))
        a = struct.unpack("<3f", g.rd(c + 0x7C, 12))
        f = [a[i] - e[i] for i in range(3)]
        elev = math.degrees(math.atan2(f[1], math.hypot(f[0], f[2])))
        n = g.u(B.LAND_N)
        flag = None
        for p in struct.unpack(f"<{n}I", g.rd(B.LAND_LIST, 4 * n)):
            if struct.unpack("<II", g.rd(p, 8)) == (15, 14):
                flag = g.u(p + 0x110)
        print(f"pitch {pitch}: eye ({e[0]:.1f}, {e[1]:.1f}, {e[2]:.1f}) forward elevation {elev:.1f} deg; part 15_14 flag {flag}")
        g.shot(f"v_{MODE}_pitch{int(pitch * 10)}.png")
finally:
    g.end()
