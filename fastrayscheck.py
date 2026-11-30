r"""fastrayscheck.py - the `fastrays` extra (racemod) + crdrive.dll cr_raytest (raygrid.rs) inside the REAL game code
in Unicorn (2026-11-15). The real built exe (drivesim.build, as Apply builds it), the real 32-bit DLL and its loader
path (drivesim2.DCar). A fake Bullet world lives in emulator memory; Python stands in for two leaf functions:
  - shape getAabb (vtable slot 1, thiscall shape, transform, min, max; ret 0xc): each object's box
  - rayTestSingle 0x0051dc50 (cdecl 7 args): RECORDS which object got the exact test, in order, and acts like the
    game's ClosestRayResultCallback (a hit closer than [cb+4] -> fraction and object)
For every ray: the ORIGINAL rayTest 0x0051e8f0 over the whole world vs the door (FR_CAVE, as called from castRay
0x00538489): the same exact-test sequence, the same 0x48 result bytes, esp back by 4 + 0x10, ebx/esi/edi/ebp kept.

USAGE  py fastrayscheck.py
"""
import random
import struct
import sys

import racemod
import drivesim
import drivesim2
from unicorn import UC_HOOK_CODE, UC_PROT_ALL
from unicorn.x86_const import (UC_X86_REG_EAX, UC_X86_REG_EBP, UC_X86_REG_EBX, UC_X86_REG_ECX, UC_X86_REG_EDI,
                               UC_X86_REG_ESI, UC_X86_REG_ESP)

OK = []
WORLD_MEM = 0x08000000
RAYTEST = 0x0051E8F0
RTS = 0x0051DC50
OBJ_SIZE = 0x100
CB_SIZE = 0x48


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK  ' if ok else 'FAIL'}  {label}")


def slab(a, b, lo, hi):
    """the entry fraction of segment a->b into box lo..hi (3-D), or None"""
    t0, t1 = 0.0, 1.0
    for k in range(3):
        d = b[k] - a[k]
        if abs(d) < 1e-12:
            if a[k] < lo[k] or a[k] > hi[k]:
                return None
        else:
            u, v = (lo[k] - a[k]) / d, (hi[k] - a[k]) / d
            if u > v:
                u, v = v, u
            t0, t1 = max(t0, u), min(v, t1)
            if t0 > t1:
                return None
    return t0


class Bench:
    def __init__(self, mode, with_dll=True):
        racemod.set_fastrays_mode(mode)
        exe = drivesim.build(["drivetrain", "fastrays"])
        self.d = drivesim2.DCar(exe, with_dll=with_dll)
        mu = self.d.mu
        mu.mem_map(WORLD_MEM, 0x400000, UC_PROT_ALL)
        self.world = WORLD_MEM                     # +8 count, +0x10 array
        self.arr = WORLD_MEM + 0x100
        self.vt = WORLD_MEM + 0x8000               # the shapes' vtable: slot 1 = the getAabb stub
        self.stub = WORLD_MEM + 0x8100
        self.objs = WORLD_MEM + 0x10000
        self.vecs = WORLD_MEM + 0x3F0000           # from, to, callback
        mu.mem_write(self.stub, b"\xc2\x0c\x00")   # ret 0xc
        mu.mem_write(self.vt + 4, struct.pack("<I", self.stub))
        mu.mem_write(RTS, b"\xc3")                 # rayTestSingle: Python does its work, then ret (cdecl)
        mu.hook_add(UC_HOOK_CODE, self._aabb, begin=self.stub, end=self.stub)
        mu.hook_add(UC_HOOK_CODE, self._rts, begin=RTS, end=RTS)
        self.box = {}                              # shape -> (lo, hi)
        self.seq = []
        self.ray = None

    def w32(self, a, v):
        self.d.mu.mem_write(a, struct.pack("<I", v & 0xFFFFFFFF))

    def place(self, objs):
        """objs: list of dicts (slot, group, flags, act, lo, hi); the world's array in list order"""
        mu = self.d.mu
        self.box = {}
        self.w32(self.world + 8, len(objs))
        self.w32(self.world + 0x10, self.arr)
        for i, o in enumerate(objs):
            a = self.objs + o["slot"] * OBJ_SIZE
            proxy, shape = a + 0xE0, a + 0xF0
            mu.mem_write(a, bytes(OBJ_SIZE))
            cx = [(o["lo"][k] + o["hi"][k]) / 2 for k in range(3)]
            mu.mem_write(a + 4, struct.pack("<12f", 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0))
            mu.mem_write(a + 0x34, struct.pack("<3f", *cx))
            self.w32(a + 0xA4, proxy)
            self.w32(a + 0xA8, shape)
            self.w32(a + 0xAC, o["flags"])
            self.w32(a + 0xB8, o["act"])
            mu.mem_write(proxy + 4, struct.pack("<hh", o["group"], -1))
            self.w32(shape, self.vt)
            self.box[shape] = (o["lo"], o["hi"])
            self.w32(self.arr + 4 * i, a)

    def _aabb(self, uc, addr, size, _):
        shape = uc.reg_read(UC_X86_REG_ECX)
        esp = uc.reg_read(UC_X86_REG_ESP)
        _, _t, mn, mx = struct.unpack("<IIII", uc.mem_read(esp, 16))
        lo, hi = self.box[shape]
        uc.mem_write(mn, struct.pack("<4f", *lo, 0.0))
        uc.mem_write(mx, struct.pack("<4f", *hi, 0.0))

    def _rts(self, uc, addr, size, _):
        esp = uc.reg_read(UC_X86_REG_ESP)
        _, _f, _t, obj, shape, _tr, cb, _m = struct.unpack("<8I", uc.mem_read(esp, 32))
        self.seq.append(obj)
        lo, hi = self.box[shape]
        a, b = self.ray
        t = slab(a, b, lo, hi)
        cur = struct.unpack("<f", uc.mem_read(cb + 4, 4))[0]
        if t is not None and t < cur:
            uc.mem_write(cb + 4, struct.pack("<f", t))
            self.w32(cb + 8, obj)
            uc.mem_write(cb + 0x3C, struct.pack("<3f", *[a[k] + (b[k] - a[k]) * t for k in range(3)]))

    def cast(self, a, b, door, wheel=False):
        """one ray: the door (as castRay calls it) or the original; (result bytes, exact-test sequence, abi ok)"""
        mu = self.d.mu
        self.ray = (a, b)
        frm, to, cb = self.vecs, self.vecs + 0x10, self.vecs + 0x20
        mu.mem_write(frm, struct.pack("<4f", *a, 0.0))
        mu.mem_write(to, struct.pack("<4f", *b, 0.0))
        cbv = struct.pack("<If", 0x568EA0, 1.0) + bytes(CB_SIZE - 8)
        mu.mem_write(cb, cbv)
        esp = self.d.STACK + 0x8000
        mu.mem_write(esp, struct.pack("<5I", self.d.RET, frm, to, cb, 0xFFFFFFFF))
        # castRay's own return address sits at [door esp + 0x70]: the vehicle's wheel-ray site, or anything else
        mu.mem_write(esp + 0x70, struct.pack("<I", 0x00538AFA if wheel else 0x6F001234))
        mu.reg_write(UC_X86_REG_ESP, esp)
        mu.reg_write(UC_X86_REG_ECX, self.world)
        sentinels = {UC_X86_REG_EBX: 0x11111111, UC_X86_REG_ESI: 0x22222222, UC_X86_REG_EDI: 0x33333333,
                     UC_X86_REG_EBP: 0x44444444}
        for r, v in sentinels.items():
            mu.reg_write(r, v)
        self.seq = []
        mu.emu_start(racemod.FR_CAVE if door else RAYTEST, self.d.RET, count=20_000_000)
        abi = mu.reg_read(UC_X86_REG_ESP) == esp + 4 + 0x10 and all(mu.reg_read(r) == v for r, v in sentinels.items())
        return bytes(mu.mem_read(cb, CB_SIZE)), list(self.seq), abi

    def step(self):
        """the physics step through the patched vtable slot: the counter cave, stopped where it jumps to the step"""
        slot = struct.unpack("<I", self.d.mu.mem_read(racemod.FR_STEP_SLOT, 4))[0]
        esp = self.d.STACK + 0x8000
        self.d.mu.mem_write(esp, struct.pack("<I", self.d.RET))
        self.d.mu.reg_write(UC_X86_REG_ESP, esp)
        self.d.mu.emu_start(slot, 0x0053FB40, count=100)

    def stats(self):
        return struct.unpack("<32I", self.d.mu.mem_read(racemod.FR_STATS, 128))


def city(rng, n):
    objs = []
    for i in range(n):
        if i in (5, 200):                          # ground bodies: 250 m, always tested
            c = (rng.uniform(0, 900), -1.0, rng.uniform(-1100, 0))
            lo, hi = (c[0] - 125, -2.0, c[2] - 125), (c[0] + 125, 0.0, c[2] + 125)
        else:
            c = (rng.uniform(0, 900), rng.uniform(0, 4), rng.uniform(-1100, 0))
            h = (rng.uniform(0.2, 8), rng.uniform(0.2, 6), rng.uniform(0.2, 8))
            lo, hi = tuple(c[k] - h[k] for k in range(3)), tuple(c[k] + h[k] for k in range(3))
        kind = 0.0 if i in (5, 200) else rng.random()   # ground bodies are static, as in the game
        flags, act = (1, 2) if kind < 0.45 else ((0, 2) if kind < 0.8 else (0, 4))
        objs.append(dict(slot=i, group=0 if rng.random() < 0.03 else (2 if flags else 1), flags=flags, act=act,
                         lo=lo, hi=hi))
    return objs


def rays(rng, objs, n):
    out = []
    for k in range(n):
        o = rng.choice(objs)
        c = [(o["lo"][j] + o["hi"][j]) / 2 for j in range(3)]
        if k % 3 == 0:                             # a wheel ray: down through something
            a = (c[0] + rng.uniform(-1, 1), c[1] + 3.0, c[2] + rng.uniform(-1, 1))
            b = (a[0], a[1] - rng.uniform(2, 8), a[2])
        elif k % 3 == 1:                           # an AI ray: long, flat, aimed at something
            a = (c[0] + rng.uniform(-90, 90), rng.uniform(0.3, 2.5), c[2] + rng.uniform(-90, 90))
            b = (c[0], a[1], c[2])
        else:                                      # anything
            a = (rng.uniform(-50, 950), rng.uniform(-1, 5), rng.uniform(-1150, 50))
            b = (a[0] + rng.uniform(-110, 110), a[1] + rng.uniform(-3, 3), a[2] + rng.uniform(-110, 110))
        out.append((a, b))
    return out


def compare(bench, objs, rs, label, twice=False, wheel=False, quiet=False):
    """twice: CHECK mode - the door runs the original, then the fast path on a copy: its sequence must be the
    original's, twice over"""
    same = seq_same = abi_all = 0
    hits = 0
    for a, b in rs:
        r0, s0, abi0 = bench.cast(a, b, door=False)
        r1, s1, abi1 = bench.cast(a, b, door=True, wheel=wheel)
        same += r0 == r1
        seq_same += s1 == (s0 + s0 if twice else s0)
        abi_all += abi0 and abi1
        hits += struct.unpack("<I", r0[8:12])[0] != 0
    n = len(rs)
    if quiet:
        return same, seq_same, n
    check(f"{label}: {n} rays ({hits} hit something): result bytes identical {same}/{n}, exact-test sequence "
          f"identical {seq_same}/{n}, stack + ebx/esi/edi/ebp kept {abi_all}/{n}", same == n and seq_same == n and abi_all == n)


def main():
    rng = random.Random(20261115)
    print("1. On (mode 1): 400 objects (static / asleep / live, 3% filtered out, two 250 m ground bodies)")
    b = Bench(1)
    objs = city(rng, 400)
    b.place(objs)
    rs = rays(rng, objs, 300)
    compare(b, objs, rs, "first look")
    st = b.stats()
    check(f"served by the grid {st[0]}, fallbacks {st[1]}, rebuilds {st[2]}; objects {st[7]}, live {st[8]}, always "
          f"{st[9]}; {st[5] / max(st[0], 1):.1f} handed to the original per ray (max {st[6]}) instead of 400",
          st[0] == 300 and st[1] == 0 and st[2] == 1 and st[9] == 2)

    print("2. physics steps (the patched vtable slot) and list changes between rays")
    b.step()
    b.step()
    gen = struct.unpack("<I", b.d.mu.mem_read(racemod.FR_GEN, 4))[0]
    check(f"two steps through the slot: the counter is {gen}", gen == 2)
    compare(b, objs, rs[:60], "after two steps")
    check(f"rebuilt once for the new step: rebuilds {b.stats()[2]}", b.stats()[2] == 2)
    # streaming: remove 40, add 60 new, shuffle positions (as the live game does, 2,835 adds / min)
    objs2 = [o for i, o in enumerate(objs) if i % 10 != 3]
    objs2 += city(rng, 60)
    for k, o in enumerate(objs2[-60:]):
        o["slot"] = 400 + k
    rng.shuffle(objs2)
    b.place(objs2)
    rs2 = rays(rng, objs2, 200)
    compare(b, objs2, rs2, "objects added / removed / reordered, NO step")
    # a live object moves between rays without a step (a car teleported by game code)
    live = [o for o in objs2 if o["act"] == 4 and o["group"]]
    o = live[0]
    o["lo"] = (o["lo"][0] + 50, o["lo"][1], o["lo"][2] + 50)
    o["hi"] = (o["hi"][0] + 50, o["hi"][1], o["hi"][2] + 50)
    b.place(objs2)
    c = [(o["lo"][j] + o["hi"][j]) / 2 for j in range(3)]
    compare(b, objs2, [((c[0], c[1] + 3, c[2]), (c[0], c[1] - 5, c[2]))] + rays(rng, objs2, 40),
            "a LIVE object moved without a step")

    print("3. Check (mode 2): the original answers, the fast path runs beside it")
    b2 = Bench(2)
    b2.place(objs)
    compare(b2, objs, rs[:150], "check mode (sequence = the original's, then the fast copy's, identical)", twice=True)
    st = b2.stats()
    co, cf = st[10] | st[11] << 32, st[12] | st[13] << 32
    check(f"checked {st[3]}, MISMATCHES {st[4]}, fallbacks {st[1]} (emulated cycles: original {co}, fast {cf})",
          st[3] == 150 and st[4] == 0 and st[1] == 0)

    print("5. WHEEL rays (castRay called from 0x00538afa): live objects (cars) from their own grid, built per step")
    b5 = Bench(1)
    objs5 = city(rng, 400)
    b5.place(objs5)
    live5 = [o for o in objs5 if o["act"] == 4]
    rs5 = rays(rng, objs5, 200)
    compare(b5, objs5, rs5, "wheel rays, first step", wheel=True)
    st = b5.stats()
    check(f"wheel rays served with the live grid {st[16]}, {st[17] / max(st[16], 1):.1f} objects each "
          f"(other rays take every live object: {st[8]} live here)", st[16] == 200 and st[17] / 200 < st[8])
    for step_no in range(3):
        b5.step()                                  # the step begins (counter) ...
        for o in live5:                            # ... integrate moves the cars ...
            dx, dz = rng.uniform(-3, 3), rng.uniform(-3, 3)
            o["lo"] = (o["lo"][0] + dx, o["lo"][1], o["lo"][2] + dz)
            o["hi"] = (o["hi"][0] + dx, o["hi"][1], o["hi"][2] + dz)
        b5.place(objs5)
        aim = [((o["lo"][0] + o["hi"][0]) / 2, (o["lo"][2] + o["hi"][2]) / 2) for o in live5[:30]]
        rs_w = [((x + 0.3, 3.0, z), (x + 0.3, -3.0, z)) for x, z in aim] + rays(rng, objs5, 50)
        compare(b5, objs5, rs_w, f"step {step_no + 1}: every car moved, then wheel rays (30 straight down onto cars)",
                wheel=True)
        compare(b5, objs5, rays(rng, objs5, 40), f"step {step_no + 1}: other rays (all live objects)", wheel=False)
    # INFORMATION: the one assumption - cars do not move between a step's integrate and its wheel rays. Move them
    # WITHOUT a step: wheel rays may now miss a car (this cannot happen in the game: wheel rays run only right after
    # integrate inside the step), other rays stay exact
    for o in live5:
        o["lo"] = (o["lo"][0] + 40, o["lo"][1], o["lo"][2])
        o["hi"] = (o["hi"][0] + 40, o["hi"][1], o["hi"][2])
    b5.place(objs5)
    aim = [((o["lo"][0] + o["hi"][0]) / 2, (o["lo"][2] + o["hi"][2]) / 2) for o in live5[:30]]
    rs_i = [((x + 0.3, 3.0, z), (x + 0.3, -3.0, z)) for x, z in aim]
    w_same, _, n = compare(b5, objs5, rs_i, "", wheel=True, quiet=True)
    o_same, _, _ = compare(b5, objs5, rs_i, "", wheel=False, quiet=True)
    print(f"  info  cars moved 40 m WITHOUT a step (impossible in the game for wheel rays): wheel rays identical "
          f"{w_same}/{n}, other rays identical {o_same}/{n} - the speedup rests on 'no move after integrate'")
    check("other rays stay exact even then", o_same == n)

    print("4. no crdrive.dll: the door falls back to the original loop")
    b3 = Bench(1, with_dll=False)
    b3.place(objs)
    compare(b3, objs, rs[:40], "DLL missing")
    state = struct.unpack("<i", b3.d.mu.mem_read(racemod.FR_STATE, 4))[0]
    check(f"door state {state} (-1 = tried once, gave up)", state == -1)

    print(f"\n{sum(OK)}/{len(OK)} checks passed")
    return 0 if all(OK) else 1


if __name__ == "__main__":
    sys.exit(main())
