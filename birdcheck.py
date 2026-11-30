r"""birdcheck.py - racemod `birdcam` v2 (2026-11-12) executed in Unicorn, on the game's REAL code.

The C-key cave at 0x00402ee8 (with the real 0x004025c0 / 0x00402530 / 0x00401710), the chase camera 0x004018c0 with
its new entry / exit caves (built like the player's game: panini + camfix + birdcam), and the stamped water call.
Checks: C goes 1 -> 2 -> 3 -> bird (still view 3, so the HUD stays) -> 1; the bird view's eye / aim are the panel's
height and tilt, behind the car along its heading (no spin), level even on a hill; outside the bird view the chase
camera gives exactly what it gave without birdcam; a stale flag never changes view 1 / 2 / 3; a car pointing straight
up keeps the game's view; registers / stack as the callers expect; the water view and cutscenes as before.
"""
import math
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import racemod
import racesim
from unicorn import UC_PROT_ALL
from unicorn.x86_const import (UC_X86_REG_EBP, UC_X86_REG_EBX, UC_X86_REG_ECX, UC_X86_REG_EDI, UC_X86_REG_ESI,
                               UC_X86_REG_ESP)

BASE = racemod.LEVELS[7][1] + ["slack", "dataslack", "rdataslack", "rdataexec", "glow", "racerfree", "fadein",
                               "spawnreach", "view", "overlay", "racers", "shadows", "modsect", "panini", "hlsect",
                               "camfix"]
CAM, CAR, OUT = 0x05800000, 0x05A00000, 0x05C00000
KEY, PLAYER, DEBUG, CAMPTR, CLOCK = 0x012D0C6C, 0x012D0C88, 0x012D0C90, 0x02610010, 0x012D04B4
RET = 0x0BADF00D
OK = []


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


class W:
    def __init__(self, bird=True):
        self.s = racesim.Sim(BASE + (["birdcam"] if bird else []))
        self.mu = mu = self.s.mu
        for a in (CAM, CAR, OUT):
            mu.mem_map(a, 0x20000, UC_PROT_ALL)
        mu.mem_map(RET & ~0xFFF, 0x1000, UC_PROT_ALL)
        self.w(CAMPTR, CAM)
        self.w(PLAYER, CAR)
        self.w(CAM + 0x9EF0, CAR)
        mu.mem_write(CAR + 0xA18, struct.pack("<3f", 100.0, 20.0, 300.0))
        mu.mem_write(CAR + 0x1E84, struct.pack("<3f", 100.0, 20.0, 300.0))
        mu.mem_write(CAR + 0x8B4, struct.pack("<f", 6.0))
        mu.mem_write(CLOCK, struct.pack("<f", 5000.0))
        self.car()
        self.mode(1)

    def w(self, a, v):
        self.mu.mem_write(a, struct.pack("<I", v))

    def r(self, a):
        return struct.unpack("<I", self.mu.mem_read(a, 4))[0]

    def mode(self, m=None):
        if m is not None:
            self.w(CAM + 0x9ED0, m)
        return self.r(CAM + 0x9ED0)

    def car(self, fwd=(0.0, 0.0, 1.0), up=(0.0, 1.0, 0.0), speed=0.0):
        self.mu.mem_write(CAR + 0x10, struct.pack("<3f", *up))
        self.mu.mem_write(CAR + 0x20, struct.pack("<3f", *fwd))
        self.mu.mem_write(CAR + 0x7F70, struct.pack("<f", speed))

    def tick(self, ms):
        self.mu.mem_write(CLOCK, struct.pack("<f", ms))

    def press(self):
        """the camera update's own C-key test, at the patched check"""
        mu = self.mu
        self.w(KEY, 1)
        regs = {UC_X86_REG_ESI: CAM, UC_X86_REG_EBX: 0, UC_X86_REG_ESP: racesim.STACK + 0xF0000}
        for r, v in regs.items():
            mu.reg_write(r, v)
        mu.emu_start(0x00402EE8, 0x00402EFE, count=20000)
        return all(mu.reg_read(r) == v for r, v in regs.items())

    def chase(self):
        """the chase camera 0x004018c0(eye, aim, up) as its callers call it: returns eye, aim, up, regs kept"""
        mu = self.mu
        esp = racesim.STACK + 0xF0000
        mu.mem_write(OUT, bytes(0x30))
        mu.mem_write(esp, struct.pack("<4I", RET, OUT, OUT + 0x10, OUT + 0x20))
        keep = {UC_X86_REG_ESI: 0x1234, UC_X86_REG_EDI: 0x5678, UC_X86_REG_EBX: 0x9ABC, UC_X86_REG_EBP: 0xDEF0}
        for r, v in keep.items():
            mu.reg_write(r, v)
        mu.reg_write(UC_X86_REG_ESP, esp)
        mu.reg_write(UC_X86_REG_ECX, CAM)
        mu.emu_start(0x004018C0, RET, count=5000)
        vec = lambda a: struct.unpack("<3f", mu.mem_read(a, 12))
        ok = mu.reg_read(UC_X86_REG_ESP) == esp + 0x10 and all(mu.reg_read(r) == v for r, v in keep.items())
        return vec(OUT), vec(OUT + 0x10), vec(OUT + 0x20), ok

    def water(self):
        """the stock under-water call with its real arguments, entered at the patched call"""
        mu = self.mu
        esp = racesim.STACK + 0xF0000
        d = racesim.STACK + 0xE0000
        mu.mem_write(d, struct.pack("<6f", 7.5, 15.0, 7.5, 0.0, 1.0, 0.0))
        for v in (1, 0xBF000000, d + 12, 0, CAR + 0xA18, d):
            esp -= 4
            self.w(esp, v)
        mu.reg_write(UC_X86_REG_ESP, esp)
        mu.reg_write(UC_X86_REG_ECX, CAM)
        mu.reg_write(UC_X86_REG_EDI, CAR)
        mu.emu_start(0x00439A22, 0x00439A27, count=20000)
        return mu.reg_read(UC_X86_REG_ESP) == racesim.STACK + 0xF0000

    def cutscene(self):
        """a cutscene's mode 4 through the real 0x00401710: the same follow + rate as the water view"""
        mu = self.mu
        esp = racesim.STACK + 0xF0000
        d = racesim.STACK + 0xE0000
        mu.mem_write(d, struct.pack("<6f", 1.0, 2.0, 3.0, 0.0, 1.0, 0.0))
        for v in (1, struct.unpack("<I", struct.pack("<f", 0.5))[0], d + 12, 0, CAR + 0xA18, d, 0x00439A27):
            esp -= 4
            self.w(esp, v)
        mu.reg_write(UC_X86_REG_ESP, esp)
        mu.reg_write(UC_X86_REG_ECX, CAM)
        mu.emu_start(0x00401710, 0x00439A27, count=20000)


def near(a, b, tol=1e-3):
    return all(abs(x - y) < tol for x, y in zip(a, b))


def r3(v):
    return tuple(round(x, 2) for x in v)


def main():
    back, high, lead = racemod.bird_geometry()
    print(f"bird's-eye setting: height {racemod.BIRD_H:g} m, tilt {racemod.BIRD_TILT:g} deg -> "
          f"{back:.2f} m back, aim {lead:.2f} m ahead")

    print("1. the order on the C key (the bird view stays view 3: the HUD draws in views 1..3)")
    g = W()
    seq, kept = [], True
    for _ in range(4):
        kept = g.press() and kept
        seq.append((g.mode(), g.r(racemod.BC_ON)))
    check(f"1 -> {seq} (key flag cleared, registers kept)",
          seq == [(2, 0), (3, 0), (3, 1), (1, 0)] and kept and g.r(KEY) == 0)
    g = W()
    g.w(racemod.BC_ON, 1)
    g.mode(2)
    g.press()
    check(f"a stale flag: 2 -> view {g.mode()}, flag {g.r(racemod.BC_ON)} (the plain view 3 is never skipped)",
          g.mode() == 3 and g.r(racemod.BC_ON) == 0)

    print("2. the bird view's camera (the real chase camera, built like the player's game)")
    for fwd, what in (((0.0, 0.0, 1.0), "heading north"), ((math.sin(1.0), 0.0, math.cos(1.0)), "heading 57 deg"),
                      ((0.0, math.sin(0.3), math.cos(0.3)), "17 deg up a hill")):
        for speed in (0.0, 150.0):
            g = W()
            g.car(fwd, speed=speed)
            g.mode(3)
            g.w(racemod.BC_ON, 1)
            e, a, u, ok = g.chase()
            lv = math.hypot(fwd[0], fwd[2])
            fx, fz = fwd[0] / lv, fwd[2] / lv
            want_e, want_a = (-fx * back, high, -fz * back), (fx * lead, 0.0, fz * lead)
            g2 = W(bird=False)
            g2.car(fwd, speed=speed)
            g2.mode(3)
            _, _, u2, _ = g2.chase()
            tilt = math.degrees(math.atan2(e[1] - a[1], math.hypot(a[0] - e[0], a[2] - e[2])))
            check(f"{what} @ {speed:g}: eye {r3(e)} aim {r3(a)} = look-down {tilt:.1f} deg, up vector as the game's, "
                  f"registers + stack kept",
                  near(e, want_e) and near(a, want_a) and abs(tilt - racemod.BIRD_TILT) < 0.05 and u == u2 and ok)

    print("3. outside the bird view the chase camera is exactly the game's (+ camfix)")
    for view, on in ((1, 0), (2, 0), (3, 0), (1, 1), (2, 1)):
        for speed in (0.0, 150.0):
            g, g2 = W(), W(bird=False)
            for x in (g, g2):
                x.car((0.3, 0.1, 0.95), speed=speed)
                x.mode(view)
            g.w(racemod.BC_ON, on)
            got, want = g.chase(), g2.chase()
            check(f"view {view}, flag {on}, {speed:g} km/h: eye {r3(got[0])} aim {r3(got[1])}",
                  got[:3] == want[:3] and got[3] and want[3])
    g, g2 = W(), W(bird=False)
    for x in (g, g2):
        x.car((0.0, 1.0, 0.0), up=(0.0, 0.0, -1.0))
        x.mode(3)
    g.w(racemod.BC_ON, 1)
    got, want = g.chase(), g2.chase()
    check("a car pointing straight up (no level heading): the game's own view, no NaN",
          got[:3] == want[:3] and not any(math.isnan(v) for v in got[0] + got[1]))
    g = W()
    g.w(CAM + 0x9EF0, 0)
    g.mode(3)
    g.w(racemod.BC_ON, 1)
    check("no car on the camera: returns cleanly", g.chase()[3])

    print("4. C leaves the car-under-water view (as v1)")
    g = W()
    g.tick(7000.0)
    ok = g.water()
    check("the stock call still gives mode 4, stack balanced, stamped",
          ok and g.mode() == 4 and g.r(racemod.BC_STAMP) == g.r(CAM + 0x9FE4) and g.r(racemod.BC_STAMP) != 0)
    g.tick(7100.0)
    g.press()
    check(f"C -> view {g.mode()}", g.mode() == 1 and g.r(KEY) == 0)

    print("5. cutscenes and the stock order where it must stay")
    g = W()
    g.tick(7000.0)
    g.water()
    g.tick(9000.0)
    g.cutscene()
    g.press()
    check("a cutscene after a water view: C does nothing", g.mode() == 4)
    g = W()
    g.tick(8000.0)
    g.cutscene()
    g.press()
    check("a cutscene with no water view before it: C does nothing", g.mode() == 4)
    g = W()
    g.mode(5)
    g.press()
    check("mode 5: C does nothing", g.mode() == 5)
    g = W()
    g.w(DEBUG, 1)
    g.mode(3)
    g.press()
    check(f"Debug out: 3 -> {g.mode()} (the fly camera), no bird", g.mode() == 0 and g.r(racemod.BC_ON) == 0)
    g = W()
    g.w(PLAYER, 0)
    g.mode(3)
    g.press()
    check(f"no player car: 3 -> {g.mode()}, no bird", g.mode() == 1 and g.r(racemod.BC_ON) == 0)

    print("6. the panel's sliders")
    for h, t in ((5.0, 20.0), (50.0, 85.0), (15.0, 47.0)):
        b, hh, l = racemod.bird_geometry(h, t)
        check(f"height {h:g} tilt {t:g}: {b:.2f} back, {l:.2f} ahead, tilt {math.degrees(math.atan2(hh, b + l)):.2f}",
              abs(math.degrees(math.atan2(hh, b + l)) - t) < 1e-6 and abs(b / (b + l) - 8 / 14) < 1e-9)

    print(f"\n{sum(OK)}/{len(OK)} checks passed")
    sys.exit(0 if all(OK) else 1)


if __name__ == "__main__":
    main()
