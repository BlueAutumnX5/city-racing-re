r"""trafficdllcheck.py - the REAL crdrive.dll cr_traffic in Unicorn on the built exe (modsect, hlsect, drivetrain,
smarttraffic), on fake car records with exactly the fields lib.rs reads (position +0xa18, forward +0x20, speed +0x7f70,
role +0xc8c, physics +0x8040, body +0xc0c -> velocity +0x118, model +0x8a4 -> +0x2cc -> width / height / length,
route +0x1ecc / +0x7f44 / +0x7f48, controls +0x7f8c / +0x7f94 / +0x7fa0 / +0x7f98, obstacle flag +0x1eb8).
The decisions themselves are proven in cargo (traffic_tests); this proves the DLL reads / writes the game's memory and
calls the game's castRay (thiscall 0x00538400, slot 1 of the raycaster at [0x0261002C]) correctly.

  1. free road: the stock controls untouched, answer 2
  2. the player's standoff (left-turner from the south vs right-turner from the north, both 5 m/s into the same lane):
     exactly one holds (handbrake, throttle 0, obstacle flag), the other keeps the stock throttle
  3. the same through carlimit's list (.crhl +0x153000) with the manager's list empty
  4. rays: a pole 10 m ahead (castRay hit, normal sideways) -> brakes / holds before it; a hit on a car body or with
     an upward normal (ground) -> ignored; castRay got this = the raycaster, from / to at the car's height, and popped
     its 3 arguments (thiscall)
  5. a racer / police car at 144 km/h head-on 120 m off is seen (lib.rs near_key: fast cars count DODGE_HORIZON s
     nearer) and the car moves over to the right, rolling on (throttle raised to 1600 when slower than 7 m/s); a
     traffic car at that speed / a slow racer at 120 m are not neighbours (45 m)
  6. the player head-on, curving (body angular velocity y) to pass on the traffic car's right / left: it moves to the
     other side (the installed build read only the current straight line and always went right)
  7. cr_racer: a racer behind a slow traffic car steers round it (Reckless and Aware), behind the PLAYER it is left
     alone (it fights you), mode 0 does nothing
  8. your car standing in a traffic car's lane, the other lane free: it steers LEFT round you (no hold); you driving
     away: untouched
  9. esp / ebx / esi / edi / ebp kept across every call
"""
import math
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import racemod
import drivesim
import drivesim2
from unicorn import UC_PROT_ALL, UC_HOOK_CODE
from unicorn.x86_const import (UC_X86_REG_EAX, UC_X86_REG_EBP, UC_X86_REG_EBX, UC_X86_REG_EDI, UC_X86_REG_EIP,
                               UC_X86_REG_ESI, UC_X86_REG_ESP, UC_X86_REG_ECX)

AREA = 0x08000000
LIST = AREA + 0x0FF000
RC, RC_VT_SLOT, WORLDP = AREA + 0x0FE000, 0x00538400, AREA + 0x0FD000
CL_LIST = racemod.CL_LIST
OK = []


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


def line(a, b):
    n = max(1, math.ceil(math.dist(a, b) / 4.0))
    return [(a[0] + (b[0] - a[0]) * i / n, a[1] + (b[1] - a[1]) * i / n) for i in range(n + 1)]


def bend(a, c, b):
    out = []
    for i in range(1, 7):
        t = i / 6
        u = 1 - t
        out.append((u * u * a[0] + 2 * u * t * c[0] + t * t * b[0], u * u * a[1] + 2 * u * t * c[1] + t * t * b[1]))
    return out


L = 1.8
SOUTH_LEFT = line((L, -70), (L, -5)) + bend((L, -5), (L, L), (-5, L)) + line((-5, L), (-70, L))[1:]
NORTH_RIGHT = line((-L, 70), (-L, 5)) + bend((-L, 5), (-L, L), (-5, L)) + line((-5, L), (-70, L))[1:]


class World:
    def __init__(self):
        exe = drivesim.build(["drivetrain", "smarttraffic"])
        self.d = drivesim2.DCar(exe)
        mu = self.mu = self.d.mu
        mu.mem_map(AREA, 0x100000, UC_PROT_ALL)
        self.cars = []
        self.w32(racemod.TRAFFIC_MGR + 0x128, 0)
        self.wf(0x012D04A8, 1.0 / 60.0)
        self.ray_calls = []
        self.ray_answer = None
        self.count_next, self.counted = False, 0
        mu.hook_add(UC_HOOK_CODE, self._castray, begin=RC_VT_SLOT, end=RC_VT_SLOT)

    def w32(self, a, v):
        self.mu.mem_write(a, struct.pack("<I", v))

    def wf(self, a, *v):
        self.mu.mem_write(a, struct.pack("<" + "f" * len(v), *v))

    def rf(self, a):
        return struct.unpack("<f", self.mu.mem_read(a, 4))[0]

    def r32(self, a):
        return struct.unpack("<I", self.mu.mem_read(a, 4))[0]

    def add_car(self, route, at, speed, role=3, physics=1, y=0.6, yaw=0.0):
        c = AREA + 0x10000 * len(self.cars)
        mu = self.mu
        mu.mem_write(c, bytes(0x9000))
        pos = route[at]
        nxt = route[min(at + 1, len(route) - 1)]
        f = (nxt[0] - pos[0], nxt[1] - pos[1])
        fl = math.hypot(*f)
        f = (f[0] / fl, f[1] / fl)
        self.wf(c + 0xA18, pos[0], y, pos[1])
        self.wf(c + 0x20, f[0], 0.0, f[1])
        self.wf(c + 0x7F70, speed * 3.6)
        self.w32(c + 0xC8C, role)
        self.w32(c + 0x8040, physics)
        body = c + 0x9000 - 0x400
        self.w32(c + 0xC0C, body)
        self.wf(body + 0x34, pos[0], y + 0.40, pos[1])     # centre of mass 0.40 over +0xa18
        self.wf(body + 0x118, f[0] * speed, 0.0, f[1] * speed)
        self.wf(body + 0x128, 0.0, yaw, 0.0)                 # angular velocity: y = turning rate (+ = right)
        model = c + 0x9000 - 0x800
        self.w32(c + 0x8A4, model)
        self.w32(model + 0x2CC, model + 0x300)
        self.wf(model + 0x300, 1.8, 1.4, 4.2)
        for i, p in enumerate(route):
            self.wf(c + 0x1ECC + 12 * i, p[0], y, p[1])
        self.w32(c + 0x7F44, len(route))
        self.w32(c + 0x7F48, at)
        self.cars.append(c)
        return c

    def set_stock(self, c, throttle=2000.0, pedal=0.0, steer=0.0, hb=0):
        self.wf(c + 0x7F8C, throttle)
        self.wf(c + 0x7F94, pedal)
        self.wf(c + 0x7FA0, steer)
        self.w32(c + 0x7F98, hb)

    def publish(self, where="mgr"):
        if where == "mgr":
            for i, c in enumerate(self.cars):
                self.w32(racemod.TRAFFIC_MGR + 0x28 + 4 * i, c)
        else:
            for i, c in enumerate(self.cars):
                self.w32(CL_LIST + 4 * i, c)
                self.w32(racemod.TRAFFIC_MGR + 0x28 + 4 * i, 0)
        self.w32(racemod.TRAFFIC_MGR + 0x128, len(self.cars))

    def _castray(self, uc, a, size, u):
        esp = uc.reg_read(UC_X86_REG_ESP)
        ret, pf, pt, pr = struct.unpack("<4I", uc.mem_read(esp, 16))
        frm = struct.unpack("<4f", uc.mem_read(pf, 16))
        to = struct.unpack("<4f", uc.mem_read(pt, 16))
        self.ray_calls.append((uc.reg_read(UC_X86_REG_ECX), frm, to))
        hit = 0
        if self.ray_answer:
            body, frac, ny = self.ray_answer
            # only a ray that reaches the "pole" hits it
            if to[2] - frm[2] > 0 and frm[2] < 10.0 <= to[2] + 0.01 and abs(frm[0] - L) < 1.0:
                hit = body
                frac = (10.0 - frm[2]) / (to[2] - frm[2])
                uc.mem_write(pr, struct.pack("<4f4ff", 10.0, frm[1], 10.0, 0, 0.0, ny, -1.0, 0, frac))
        uc.reg_write(UC_X86_REG_EAX, hit)
        uc.reg_write(UC_X86_REG_ESP, esp + 16)            # thiscall: ret 0xc pops from, to, result
        uc.reg_write(UC_X86_REG_EIP, ret)

    def call(self, car):
        mu = self.mu
        regs = {UC_X86_REG_EBX: 0x1111, UC_X86_REG_ESI: 0x2222, UC_X86_REG_EDI: 0x3333, UC_X86_REG_EBP: 0x4444}
        for r, v in regs.items():
            mu.reg_write(r, v)
        esp0 = self.d.STACK + 0x9000 - 12        # call() pushed ret + 3 args; ret popped the return address
        ans = self.d.call("cr_traffic", car, racemod.TRAFFIC_MGR + 0x28, self.r32(racemod.TRAFFIC_MGR + 0x128))
        kept = all(mu.reg_read(r) == v for r, v in regs.items()) and mu.reg_read(UC_X86_REG_ESP) == esp0
        return ans, kept

    def call_racer(self, car, mode):
        mu = self.mu
        regs = {UC_X86_REG_EBX: 0x1111, UC_X86_REG_ESI: 0x2222, UC_X86_REG_EDI: 0x3333, UC_X86_REG_EBP: 0x4444}
        for r, v in regs.items():
            mu.reg_write(r, v)
        esp0 = self.d.STACK + 0x9000 - 16        # call() pushed ret + 4 args; ret popped the return address
        n = [0]
        h = mu.hook_add(UC_HOOK_CODE, lambda *a: n.__setitem__(0, n[0] + 1)) if self.count_next else None
        ans = self.d.call("cr_racer", car, racemod.TRAFFIC_MGR + 0x28, self.r32(racemod.TRAFFIC_MGR + 0x128), mode,
                          count=50_000_000)
        if h is not None:
            mu.hook_del(h)
            self.counted = max(self.counted, n[0])
        kept = all(mu.reg_read(r) == v for r, v in regs.items()) and mu.reg_read(UC_X86_REG_ESP) == esp0
        return ans, kept

    def ctrl(self, c):
        return (round(self.rf(c + 0x7F8C), 1), round(self.rf(c + 0x7F94), 1), round(self.rf(c + 0x7FA0), 3),
                self.r32(c + 0x7F98), self.r32(c + 0x1EB8))


def frames(w, cars, n=40, stock=None):
    kept_all, answers = True, set()
    for _ in range(n):
        for c in cars:
            w.set_stock(c, **(stock or {}))
            ans, kept = w.call(c)
            kept_all &= kept
            answers.add(ans)
    return kept_all, answers


def main():
    print("1. free road")
    w = World()
    a = w.add_car(line((L, -70), (L, 70)), 5, 8.0)
    w.publish()
    kept, ans = frames(w, [a], 20, dict(throttle=1200.0, steer=0.05))
    c = w.ctrl(a)
    check(f"answer {ans}, controls (throttle, pedal, steer, handbrake, flag) {c}: the stock 1200 / 0.05 kept, regs kept {kept}",
          ans == {2} and c[0] == 1200.0 and c[1] == 0.0 and abs(c[2] - 0.05) < 1e-6 and c[3] == 0 and c[4] == 0 and kept)

    for where in ("mgr", "carlimit"):
        print(f"2/3. the left / right standoff ({'the manager list' if where == 'mgr' else 'carlimit list only'})")
        w = World()
        a = w.add_car(SOUTH_LEFT, 17, 5.0)        # at its arc: both ~9 m from the merge, arriving together
        b = w.add_car(NORTH_RIGHT, 16, 5.0)
        w.publish(where)
        kept, ans = frames(w, [a, b], 30)
        ca, cb = w.ctrl(a), w.ctrl(b)
        gives = [x[0] == 0.0 and (x[1] > 0.0 or x[3] == 1) for x in (ca, cb)]
        goes = [x[3] == 0 and x[0] > 0.0 and x[1] == 0.0 for x in (ca, cb)]
        check(f"left-turner {ca}, right-turner {cb}: the left-turner gives way {gives}, the right-turner goes {goes}, "
              f"answers {ans}, regs kept {kept}", gives == [True, False] and goes == [False, True] and ans <= {1, 2} and kept)

    print("4. rays through the game's raycaster (the exe's own raycaster vtable 0x569110, slot 1 = castRay 0x538400)")
    for label, which, want_react in (("a pole (static, sideways normal)", "static", True),
                                     ("a car body", "car", False),
                                     ("the ground (normal up)", "ground", False)):
        w = World()
        a = w.add_car(line((L, -70), (L, 70)), 15, 8.0, y=0.62)    # z = -10: the pole 20 m ahead, the ray 21 m
        other = w.add_car(line((40, -70), (40, 70)), 2, 0.0)         # far away: only its body pointer matters
        w.publish()
        w.w32(0x0261002C, RC)
        w.w32(RC, 0x00569110)
        w.ray_answer = {"static": (0x0BADBEEF, 0.5, 0.0), "car": (w.r32(other + 0xC0C), 0.5, 0.0),
                        "ground": (0x0BADBEEF, 0.5, 0.95)}[which]
        kept, ans = frames(w, [a], 30, dict(throttle=1500.0))
        c = w.ctrl(a)
        stopped = c[0] < 1500.0 or c[1] > 0.0 or c[3] == 1 or abs(c[2]) > 0.01   # slows, holds or steers around
        rc_ok = all(r[0] == RC and abs(r[1][1] - 1.17) < 1e-4 and abs(r[2][1] - 1.17) < 1e-4 for r in w.ray_calls)
        check(f"{label}: {len(w.ray_calls)} castRay calls (this = the raycaster, y = COM 1.02 + 0.15: {rc_ok}), "
              f"controls {c} -> {'reacts (around / slows)' if stopped else 'drives on untouched'}, regs kept {kept}",
              stopped == want_react and len(w.ray_calls) > 0 and rc_ok and kept)
    print("5. a fast car is SEEN DODGE_HORIZON s out (lib.rs near_key) but acted on only within DODGE_REACT 2.5 s")
    print("   (2026-11-16: 'their reaction reacting from too far away'): head-on in my lane; fast = over 60 km/h")
    for label, role, speed, my_v, at, want_react in (
            ("a racer at 144 km/h, me at 8 m/s, 120 m (2.5 s)", 1, 40.0, 8.0, 0, True),
            ("a police car at 144 km/h, me at 8 m/s, 120 m (2.5 s)", 2, 40.0, 8.0, 0, True),
            ("a racer at 144 km/h, me crawling at 3 m/s, 120 m (2.8 s: not yet)", 1, 40.0, 3.0, 0, False),
            ("the same, 100 m (2.3 s)", 1, 40.0, 3.0, 5, True),
            ("a TRAFFIC car at 144 km/h (only 45 m counts)", 3, 40.0, 8.0, 0, False),
            ("a racer at 50 km/h (not 'fast': under 60 km/h)", 1, 13.9, 3.0, 5, False)):
        w = World()
        a = w.add_car(line((L, -70), (L, 70)), 5, my_v)              # z = -50
        w.add_car(line((L, 70), (L, -70)), at, speed, role=role)   # z = +70 (or +50), coming south at me
        w.publish()
        kept, ans = frames(w, [a], 30, dict(throttle=1200.0))
        c = w.ctrl(a)
        # steers right and rolls on: the stock 1200 kept, raised to DODGE_THROTTLE 1600 below DODGE_V 7 m/s
        reacts = c[2] > 0.1 and c[0] == (1600.0 if my_v < 7.0 else 1200.0) and c[1] == 0.0 and c[3] == 0
        untouched = c == (1200.0, 0.0, 0.0, 0, 0)
        check(f"{label}: controls {c} -> {'moves over to the right, throttle on' if reacts else 'untouched' if untouched else 'OTHER'}"
              f", regs kept {kept}", (reacts if want_react else untouched) and kept)
    print("6. where you pass (2026-11-16: the ROAD-following view - your drift across the road, not your turning rate):")
    print("   you come head-on 100 m off at 144 km/h, in my lane")
    for label, drift, yaw, want in (("drifting to pass on its RIGHT (+1 m/s across)", 1.0, 0.0, "left"),
                                    ("drifting to pass on its LEFT (-1 m/s across)", -1.0, 0.0, "right"),
                                    ("turning only, no drift yet: in line -> its shoulder", 0.0, -0.012, "right"),
                                    ("turning the other way, no drift yet: in line -> its shoulder", 0.0, 0.012, "right")):
        w = World()
        a = w.add_car(line((L, -70), (L, 70)), 5, 8.0)
        you = w.add_car(line((L, 70), (L, -70)), 5, 40.0, role=0, yaw=yaw)
        body = you + 0x9000 - 0x400
        w.wf(body + 0x118, drift, 0.0, -40.0)
        w.publish()
        kept, ans = frames(w, [a], 30, dict(throttle=1200.0))
        c = w.ctrl(a)
        went = "left" if c[2] < -0.1 else "right" if c[2] > 0.1 else "holds"
        check(f"{label}: controls {c} -> it moves {went}, regs kept {kept}", went == want and kept)
    print("7. cr_racer (smartracers, racer.rs): a racer at 30 m/s, 45 m behind a car at 8 m/s in its lane")
    for label, role, mode, want in (("a traffic car ahead, Reckless", 3, 1, "around"),
                                    ("a traffic car ahead, Aware", 3, 2, "around"),
                                    ("YOU ahead, Aware (it still fights you)", 0, 2, "untouched"),
                                    ("a traffic car ahead, mode 0", 3, 0, "untouched")):
        w = World()
        r = w.add_car(line((L, -70), (L, 70)), 2, 30.0, role=1)          # z = -62
        w.add_car(line((L, -17), (L, 70)), 0, 8.0, role=role)            # z = -17, 45 m ahead
        w.publish()
        kept_all = True
        for k in range(30):
            w.set_stock(r, throttle=1500.0)
            w.count_next = k < 12            # the planning frames (every 0.1 s) are the heavy ones
            ans, kept = w.call_racer(r, mode)
            kept_all &= kept
        c = w.ctrl(r)
        if w.counted:
            print(f"      the heaviest call: {w.counted:,} x86 instructions")
        got = "untouched" if c == (1500.0, 0.0, 0.0, 0, 0) else "around" if abs(c[2]) > 0.05 and c[1] == 0.0 else "OTHER"
        check(f"{label}: controls {c} -> {got}, regs kept {kept_all}", got == want and kept_all)
    print("8. go round your standing car (2026-11-14 night; route points idx-1 / idx read from +0x1ecc / +0x7f48):")
    print("   a traffic car at 6 m/s, your car standing in its lane 12 m ahead, the other lane free")
    for label, your_v, want in (("you standing", 0.0, "round"), ("you driving away at 9 m/s", 9.0, "untouched")):
        w = World()
        a = w.add_car(line((L, -70), (L, 70)), 12, 6.0)            # z = -22
        w.add_car(line((L, -8), (L, 70)), 0, your_v, role=0)          # z = -8, 14 m on (12 m bumper to bumper)
        w.publish()
        kept, ans = frames(w, [a], 40, dict(throttle=1200.0))
        c = w.ctrl(a)
        went = "round" if c[2] < -0.05 and c[3] == 0 else "untouched" if c == (1200.0, 0.0, 0.0, 0, 0) else "OTHER"
        check(f"{label}: controls {c} -> {went} (want {want}: steer left round you, no hold), regs kept {kept}",
              went == want and kept)
    print(f"\n{sum(OK)}/{len(OK)} checks passed")
    return 0 if all(OK) else 1


if __name__ == "__main__":
    sys.exit(main())
