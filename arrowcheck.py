r"""arrowcheck.py - birdcam's race-arrow cave (2026-11-12, player modal "Like in the other views") in Unicorn.

The arrow draw 0x0045ea60 aims the arrow with 0x00454df0(pos edx; target, up) -> rows right +0x00, up +0x10,
forward +0x20, position +0x30 of the arrow object. In the bird view (camera view 3 + BC_ON) the call goes through
BA_CAVE. Checks, with a camera looking 47 deg down at several headings and route points (ahead, left, right, behind,
up a hill): the arrow's rows SEEN IN THE BIRD CAMERA'S FRAME equal the rows the game's own 0x00454df0 makes for the same
route seen from a LEVEL camera, with the height difference taken from the car's height; the arrow stays at its place;
outside the bird view (other views, flag off) and with a camera looking straight down it is exactly the stock call;
registers and stack as the caller expects (ret 8).
"""
import math
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import racemod
import racesim
from unicorn import UC_PROT_ALL
from unicorn.x86_const import (UC_X86_REG_EBP, UC_X86_REG_EBX, UC_X86_REG_ECX, UC_X86_REG_EDI, UC_X86_REG_EDX,
                               UC_X86_REG_ESI, UC_X86_REG_ESP)

BASE = racemod.LEVELS[7][1] + ["slack", "dataslack", "rdataslack", "rdataexec", "glow", "racerfree", "fadein",
                               "spawnreach", "view", "overlay", "racers", "shadows", "modsect", "panini", "hlsect",
                               "camfix", "birdcam"]
CAM, OBJ, D = 0x05800000, 0x05A00000, 0x05C00000
CAMPTR, RET = 0x02610010, 0x0BADF00D
OK = []


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def add(*vs):
    return tuple(sum(c) for c in zip(*vs))


def mul(v, k):
    return tuple(x * k for x in v)


def frame(yaw, pitch):
    """camera right, up, forward for a heading and a look-down angle (D3D left-handed, as the inverse view rows)"""
    sy, cy, sp, cp = math.sin(yaw), math.cos(yaw), math.sin(pitch), math.cos(pitch)
    return (cy, 0.0, -sy), (sy * sp, cp, cy * sp), (sy * cp, -sp, cy * cp)


class W:
    def __init__(self):
        self.s = racesim.Sim(BASE)
        self.mu = mu = self.s.mu
        for a in (CAM, OBJ, D):
            mu.mem_map(a, 0x20000, UC_PROT_ALL)
        mu.mem_map(RET & ~0xFFF, 0x1000, UC_PROT_ALL)
        mu.mem_write(CAMPTR, struct.pack("<I", CAM))

    def setup(self, view, on, right, up, fwd, eye):
        mu = self.mu
        mu.mem_write(CAM + 0x9ED0, struct.pack("<I", view))
        mu.mem_write(racemod.BC_ON, struct.pack("<I", on))
        mu.mem_write(CAM + 0xD4, struct.pack("<16f", *right, 0, *up, 0, *fwd, 0, *eye, 1))

    def call(self, at, pos, target, up=(0.0, 1.0, 0.0)):
        """at(pos edx; target, up) as 0x0045ed3c calls it: returns the arrow's 4 rows, regs + stack kept"""
        mu = self.mu
        mu.mem_write(OBJ, bytes(0x40))
        mu.mem_write(D, struct.pack("<3f", *pos))
        mu.mem_write(D + 0x10, struct.pack("<3f", *target))
        mu.mem_write(D + 0x20, struct.pack("<3f", *up))
        esp = racesim.STACK + 0xF0000
        mu.mem_write(esp, struct.pack("<3I", RET, D + 0x10, D + 0x20))
        keep = {UC_X86_REG_ESI: 0x1234, UC_X86_REG_EDI: 0x5678, UC_X86_REG_EBX: 0x9ABC, UC_X86_REG_EBP: 0xDEF0}
        for r, v in keep.items():
            mu.reg_write(r, v)
        mu.reg_write(UC_X86_REG_ESP, esp)
        mu.reg_write(UC_X86_REG_ECX, OBJ)
        mu.reg_write(UC_X86_REG_EDX, D)
        mu.emu_start(at, RET, count=10000)
        ok = mu.reg_read(UC_X86_REG_ESP) == esp + 0xC and all(mu.reg_read(r) == v for r, v in keep.items())
        m = mu.mem_read(OBJ, 0x40)
        return [struct.unpack_from("<3f", m, o) for o in (0, 0x10, 0x20, 0x30)], ok


def near(a, b, tol=1e-3):
    return all(abs(x - y) < tol for x, y in zip(a, b))


def main():
    g = W()
    high = racemod.bird_geometry()[1]
    tilt = math.radians(racemod.BIRD_TILT)
    print(f"1. bird view ({racemod.BIRD_TILT:g} deg down, {high:g} m up): the arrow as a level camera shows it")
    for yaw in (0.0, 1.1, -2.5):
        right, up, fwd = frame(yaw, tilt)
        eye = (300.0, 40.0, -200.0)
        pos = add(eye, mul(up, 0.375), mul(fwd, 0.5))         # where 0x0045ea60 puts the arrow
        car = add(eye, (0.0, -high, 0.0))
        lr, lu, lf = frame(yaw, 0.0)                           # the level camera frame
        for turn, rise, what in ((0.0, 0.0, "ahead"), (1.0, 0.0, "57 deg right"), (-1.2, 0.0, "69 deg left"),
                                 (3.0, 0.0, "behind"), (0.2, 6.0, "up a hill")):
            tdir = add(mul(lf, 40.0 * math.cos(turn)), mul(lr, 40.0 * math.sin(turn)))
            target = add(car, tdir, (0.0, rise, 0.0))
            g.setup(3, 1, right, up, fwd, eye)
            rows, ok = g.call(racemod.BA_CAVE, pos, target)
            d = tuple(t - p for t, p in zip(target, pos))
            dl = (dot(d, right), d[1] + high, dot(d, lf))      # the route in the level frame, from the car's height
            ref, ok2 = g.call(0x00454DF0, (0.0, 0.0, 0.0), add(mul(lr, dl[0]), mul(lu, dl[1]), mul(lf, dl[2])))
            seen = [(dot(r, right), dot(r, up), dot(r, fwd)) for r in rows[:3]]
            want = [(dot(r, lr), dot(r, lu), dot(r, lf)) for r in ref[:3]]
            check(f"yaw {yaw:+.1f}, route {what}: arrow forward in the camera {tuple(round(x, 3) for x in seen[2])}"
                  f" = level view {tuple(round(x, 3) for x in want[2])}; place kept",
                  all(near(a, b) for a, b in zip(seen, want)) and near(rows[3], pos) and ok and ok2)

    print("2. everywhere else: exactly the game's own call")
    right, up, fwd = frame(0.7, tilt)
    eye = (10.0, 20.0, 30.0)
    pos = add(eye, mul(up, 0.375), mul(fwd, 0.5))
    target = (50.0, 3.0, 70.0)
    for view, on, what in ((1, 1, "view 1, flag on"), (2, 1, "view 2, flag on"), (3, 0, "view 3, flag off"),
                           (4, 1, "view 4 (cutscene), flag on")):
        g.setup(view, on, right, up, fwd, eye)
        got, ok = g.call(racemod.BA_CAVE, pos, target)
        want, _ = g.call(0x00454DF0, pos, target)
        check(f"{what}: identical", got == want and ok)
    r2, u2, f2 = (1.0, 0.0, 0.0), (0.0, 0.0, 1.0), (0.0, -1.0, 0.0)
    g.setup(3, 1, r2, u2, f2, eye)
    got, ok = g.call(racemod.BA_CAVE, pos, target)
    want, _ = g.call(0x00454DF0, pos, target)
    check("a camera looking straight down: the game's own call, no NaN",
          got == want and ok and not any(math.isnan(x) for r in got for x in r))
    g.mu.mem_write(CAMPTR, struct.pack("<I", 0))
    got, ok = g.call(racemod.BA_CAVE, pos, target)
    check("no camera: the game's own call", got == want and ok)

    print(f"\n{sum(OK)}/{len(OK)} checks passed")
    sys.exit(0 if all(OK) else 1)


if __name__ == "__main__":
    main()
