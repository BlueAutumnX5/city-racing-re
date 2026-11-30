r"""enginesmokecheck.py - racemod `linger` part 3 (2026-11-13 evening, player: the damaged-engine smoke "behave like the
other smokes": 6 s, full for 1 s, a 5 s fade; modal "Keep the game's growth") executed in Unicorn on the game's REAL
code, against the STOCK build where it must not change anything.

1. the engine-smoke call 0x00434afc..0x00434b0e: the life argument is ES_LIFE (6 s, engine smoke's own key bits) for
   any engine damage; the size argument (0.5 d) untouched
2. the per-puff alpha 0x0041cd97..0x0041cdc6 (flag 0): engine smoke full until 1 s, then a straight fall to 0 at 6 s;
   every OTHER life gives exactly the stock build's alpha (the half-life rule) - 300 random lives / ages / k
3. the new-puff function 0x0041d6b0: below 256 puffs the patched build writes the same record and count as the stock
   build; at 256 the count stays 256 and the slots are re-used in turn (0, 1, 2 .. 255, 0), each record written as a
   fresh puff with its own life
"""
import os
import random
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import racemod
import racesim
from unicorn import UC_PROT_ALL
from unicorn.x86_const import UC_X86_REG_XMM2, UC_X86_REG_XMM4, UC_X86_REG_XMM5
from unicorn.x86_const import (UC_X86_REG_ECX, UC_X86_REG_ESI, UC_X86_REG_ESP, UC_X86_REG_XMM0, UC_X86_REG_XMM1, UC_X86_REG_XMM3,
                               UC_X86_REG_XMM6, UC_X86_REG_EAX, UC_X86_REG_EIP)

BASE = ["modsect", "hlsect"]
MGR = 0x026C3500
RET, STK, ARGS, REC = 0x0BADF000, 0x0BB00000, 0x0BC00000, 0x0BD00000
OK = []


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


def fb(x):
    return struct.unpack("<I", struct.pack("<f", x))[0]


def bf(u):
    return struct.unpack("<f", struct.pack("<I", u))[0]


class M:
    def __init__(self, patched):
        self.sim = racesim.Sim(BASE + (["linger"] if patched else []))
        self.mu = mu = self.sim.mu
        for a in (RET, STK, ARGS, REC):
            mu.mem_map(a, 0x10000, UC_PROT_ALL)
        # a new puff draws its drift and colour from rand() 0x0054aba3, which racesim runs as its own LCG with the
        # seed in Sim.seed: `self.seq = 0` puts both builds on the same sequence, so records compare field by field
        # the emitter's two exits, hooked BEFORE anything runs: a hook added later misses code Unicorn already
        # translated (the first emit() then ran past both exits - found 2026-11-13 night)
        self._hits = []
        mu.hook_add(1 << 2, lambda uc, addr, size, ud: (self._hits.append(addr), uc.emu_stop())
                    if addr in (0x00434B45, 0x00434B55) else None)   # UC_HOOK_CODE, once per machine

    @property
    def seq(self):
        return self.sim.seed

    @seq.setter
    def seq(self, v):
        self.sim.seed = v + 1

    def w(self, a, v):
        self.mu.mem_write(a, struct.pack("<I", v))

    def r(self, a):
        return struct.unpack("<I", self.mu.mem_read(a, 4))[0]

    def alpha(self, life_bits, age, k0):
        """the flag-0 fade on one record: [esp+0x10] = k0, xmm6 = 1 as the stock code has it -> k"""
        mu = self.mu
        mu.mem_write(REC, bytes(0x74))
        self.w(REC + 0x3C, life_bits)
        mu.mem_write(REC + 0x40, struct.pack("<f", age))
        sp = STK + 0x8000
        mu.mem_write(sp, bytes(0x40))
        mu.mem_write(sp + 0x10, struct.pack("<f", k0))
        mu.reg_write(UC_X86_REG_ESI, REC)
        mu.reg_write(UC_X86_REG_ESP, sp)
        mu.reg_write(UC_X86_REG_XMM6, fb(1.0))
        mu.emu_start(0x0041CD97, 0x0041CDC6, count=200)
        assert mu.reg_read(UC_X86_REG_ESP) == sp
        return struct.unpack("<f", mu.mem_read(sp + 0x10, 4))[0]

    def emit(self, d, timer, dt=0.02, vel=(3.0, -0.5, 4.0)):
        """the whole emitter 0x00434a08..: car record REC (matrix identity at +0, damage +0x7fd8, velocity +0xc20,
        model +0x8a4 with an engine point), the timer in xmm0 as the game has it -> None (no puff) or the arguments
        handed to the new-puff call 0x0041d6b0 (pos, vel, size, life bits, growth, rgba)"""
        mu = self.mu
        car, model, pt = REC, ARGS + 0x1000, ARGS + 0x2000
        mu.mem_write(car, struct.pack("<16f", 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 10.0, 2.0, -5.0, 1))
        mu.mem_write(car + 0x7FD8, struct.pack("<f", d))
        mu.mem_write(car + 0xC20, struct.pack("<3f", *vel))
        mu.mem_write(car + 0x8A4, struct.pack("<I", model))
        mu.mem_write(model + 0x3A0, struct.pack("<I", 1))
        mu.mem_write(model + 0x3E0, struct.pack("<I", pt))
        mu.mem_write(pt, struct.pack("<3f", 0.0, 0.8, 1.6))
        mu.mem_write(0x012D04A8, struct.pack("<f", dt))
        sp = STK + 0x8000
        mu.mem_write(sp - 0x100, bytes(0x200))
        mu.reg_write(UC_X86_REG_ESI, car)
        mu.reg_write(UC_X86_REG_ESP, sp)
        mu.reg_write(UC_X86_REG_XMM0, fb(timer))
        self._hits.clear()
        if not getattr(self, "_warm", False):
            # the FIRST D3DX transform (0x00479367) runs a one-time CPU-dispatch set-up that wanders off under
            # racesim; every later call works (same in both builds): one throw-away run per machine
            self._warm = True
            try:
                mu.emu_start(0x00434A08, 0, count=20000)
            except Exception:
                pass
            return self.emit(d, timer, dt, vel)
        mu.emu_start(0x00434A08, 0, count=20000)
        if not self._hits or self._hits[0] != 0x00434B45:
            return None
        esp = mu.reg_read(UC_X86_REG_ESP)
        a = struct.unpack("<II3fII", mu.mem_read(esp, 28))
        pos = struct.unpack("<3f", mu.mem_read(a[0], 12))
        v = struct.unpack("<3f", mu.mem_read(a[1], 12))
        rgba = struct.unpack("<4f", mu.mem_read(a[5], 16))      # (pos*, vel*, size, life, growth, rgba*, flag)
        return dict(pos=pos, vel=v, size=a[2], life=fb(a[3]), growth=a[4], rgba=rgba)

    def add(self, life):
        """0x0041d6b0(pos*, vel*, size, life, growth, rgba*, flag, attach), thiscall manager, ret 0x20"""
        mu = self.mu
        sp = STK + 0x8000
        mu.mem_write(sp, struct.pack("<III3fIII", RET, ARGS, ARGS + 12, 0.4, life, 1.0, ARGS + 24, 0, 0))
        mu.reg_write(UC_X86_REG_ECX, MGR)
        mu.reg_write(UC_X86_REG_ESP, sp)
        mu.emu_start(0x0041D6B0, RET, count=4000)
        return mu.reg_read(UC_X86_REG_ESP) - sp


def f32(x):
    return struct.unpack("<f", struct.pack("<f", x))[0]


def dark(stock_a, d):
    """the darkness the patched alpha cave gives (float32 as the game): min(stock x 1.186, A + B d) (player 11-20)"""
    a1 = f32(stock_a * f32(racemod.ES_K_HALF))
    a2 = f32(f32(f32(racemod.ES_DARK_B) * f32(d)) + f32(racemod.ES_DARK_A))
    return min(a1, a2)


def stock_alpha(d):
    return f32(f32(f32(f32(d) - 0.25) * f32(4.0 / 3.0)) * f32(0.65))


def moving(stock, pat):
    """1c (player 2026-11-20, modal C + darkness 0.30 / 0.35): a puff at least every ES_SPACE_M between puffs (they
    land 0.5 |v| x interval apart), at most ES_RATE_MAX a second, born wide enough to touch the last one"""
    import math
    print("1c. a MOVING car: the timer OR the distance, the birth width")
    S, RMAX, TOUCH, BMAX = racemod.ES_SPACE_M, racemod.ES_RATE_MAX, racemod.ES_TOUCH, racemod.ES_BORN_MAX
    ok_t = ok_w = ok_rest = True
    bad = []
    for kmh in (2.0, 5.0, 30.0, 60.0, 100.0, 150.0, 250.0):
        for head in (0.0, 1.1, 2.7, 4.4):
            v = kmh / 3.6
            vel = (f32(v * math.cos(head)), -0.3, f32(v * math.sin(head)))
            vh = math.hypot(vel[0], vel[2])
            for d in (0.3, 0.6, 1.0):
                t_time = racemod.ES_EVERY_X * (0.3 - 0.25 * d)
                T = max(min(t_time, 2.0 * S / vh), 1.0 / RMAX)
                lo, hi = T * 0.995 - 1e-4, T * 1.005 + 1e-4
                below, at = pat.emit(d, lo, dt=0.0, vel=vel), pat.emit(d, hi, dt=0.0, vel=vel)
                if below is not None or at is None:
                    ok_t = False
                    bad.append(f"{kmh:g} km/h d {d}: interval")
                    continue
                want = max(0.5 * d, min(0.5 * TOUCH * vh * hi, BMAX))
                if abs(at["size"] - want) > 1e-4 * max(1.0, want):
                    ok_w = False
                    bad.append(f"{kmh:g} km/h d {d}: size {at['size']:.4f} want {want:.4f}")
                a_want = dark(stock_alpha(d), d)
                ok_rest &= (at["life"] == racemod.ES_BITS and abs(at["growth"] - racemod.ES_GROW_MS) < 1e-6
                            and abs(at["vel"][0] - 0.5 * vel[0]) < 1e-4 and abs(at["vel"][2] - 0.5 * vel[2]) < 1e-4
                            and abs(at["rgba"][3] - a_want) < 2e-5)
    check("2..250 km/h, 4 headings, damage 30 / 60 / 100 %: the next puff comes at max(min(the timer, "
          f"{2 * S:g} / |v|), {1 / RMAX:g}) s - never early, never late" + (f" {bad[:4]}" if not ok_t else ""), ok_t)
    check(f"born max(0.5 d, {TOUCH:g} x the gap) wide, at most {BMAX:g} m" + (f" {bad[:4]}" if not ok_w else ""), ok_w)
    check("life 6 s, growth 0.35 m/s, half the car's speed, the darkness line - as for a parked car", ok_rest)
    dk = [pat.emit(d, 5.0, dt=0.0, vel=PARK)["rgba"][3] for d, PARK in ((0.6, (0.0, -0.5, 0.0)), (1.0, (0.0, -0.5, 0.0)))]
    check(f"the player's darkness: 60 % damage {dk[0]:.4f} (0.30), 100 % {dk[1]:.4f} (0.35)",
          abs(dk[0] - 0.30) < 2e-4 and abs(dk[1] - 0.35) < 2e-4)
    falling = [(pat.emit(1.0, 0.15 * 0.99, dt=0.0, vel=(0.0, -15.0, 0.0)), pat.emit(1.0, 0.151, dt=0.0, vel=(0.0, -15.0, 0.0)))]
    check("a car only moving up / down (falling 15 m/s): the timer alone, the stock size",
          falling[0][0] is None and falling[0][1] is not None and abs(falling[0][1]["size"] - 0.5) < 1e-6)
    first = pat.emit(1.0, 40.0, dt=0.0, vel=(27.8, 0.0, 0.0))
    check(f"the first puff after a long healthy drive (timer 40 s, 100 km/h): {first and first['size']:.3f} m wide "
          f"(at most {BMAX:g})", first is not None and abs(first["size"] - BMAX) < 1e-6)
    # darkness over the whole damage range (parked): never falls, unchanged up to 50 %
    PARKV = (0.0, -0.5, 0.0)
    ds = [0.26 + 0.01 * k for k in range(75)]
    al = [pat.emit(d, 5.0, dt=0.0, vel=PARKV)["rgba"][3] for d in ds]
    rises = all(b >= a for a, b in zip(al, al[1:]))
    same_low = all(abs(a - f32(stock_alpha(d) * f32(racemod.ES_K_HALF))) < 1e-6 for d, a in zip(ds, al) if d <= 0.5)
    check(f"darkness 26 .. 100 % damage never falls as the damage grows ({al[0]:.3f} .. {max(al):.3f}); up to 50 % "
          "exactly the 11-13 values", rises and same_low and max(al) == al[-1])
    # the registers the game has after the two caves - on FRESH machines: code translated by the emit() runs above
    # lets a later emu_start run past its stop address (the 11-13 note in M); xmm1 / xmm3 as stock, esp balanced
    stock, pat = M(False), M(True)
    rnd = random.Random(1120)
    reg_ok = True
    for _ in range(40):
        d = rnd.uniform(0.26, 1.0)
        junk3 = rnd.getrandbits(128)
        vel = (rnd.uniform(-60, 60), rnd.uniform(-5, 5), rnd.uniform(-60, 60))
        out = []
        for m in (stock, pat):
            mu = m.mu
            mu.mem_write(REC + 0xC20, struct.pack("<3f", *vel))
            sp = STK + 0x8000
            mu.reg_write(UC_X86_REG_ESI, REC)
            mu.reg_write(UC_X86_REG_ESP, sp)
            mu.reg_write(UC_X86_REG_XMM1, fb(d))
            mu.reg_write(UC_X86_REG_XMM2, fb(0.25))
            mu.reg_write(UC_X86_REG_XMM3, junk3)
            mu.emu_start(0x00434A31, 0x00434A41, count=200)
            out.append((mu.reg_read(UC_X86_REG_XMM1), mu.reg_read(UC_X86_REG_XMM3), mu.reg_read(UC_X86_REG_ESP)))
        reg_ok &= out[0] == out[1] and out[1][2] == STK + 0x8000
    check("40 random cars: after the interval cave xmm1 and xmm3 are exactly the stock build's, the stack balanced",
          reg_ok)
    size_ok = True
    for _ in range(40):
        d, timer = rnd.uniform(0.26, 1.0), rnd.uniform(0.0, 1.0)
        junk2 = rnd.getrandbits(128)
        vel = (rnd.uniform(-60, 60), rnd.uniform(-5, 5), rnd.uniform(-60, 60))
        mu = pat.mu
        mu.mem_write(REC + 0xC20, struct.pack("<3f", *vel))
        mu.mem_write(REC + 0x1EAC, struct.pack("<f", timer))
        sp = STK + 0x8000
        mu.reg_write(UC_X86_REG_ESI, REC)
        mu.reg_write(UC_X86_REG_ESP, sp)
        mu.reg_write(UC_X86_REG_XMM1, fb(d))
        mu.reg_write(UC_X86_REG_XMM2, junk2)
        mu.reg_write(UC_X86_REG_XMM3, fb(0.5))
        mu.emu_start(0x00434B0E, 0x00434B17, count=200)
        got = struct.unpack("<f", mu.mem_read(sp, 4))[0]
        want = max(f32(0.5 * d), min(0.4 * math.hypot(f32(vel[0]), f32(vel[2])) * f32(timer), BMAX))
        size_ok &= (abs(got - want) < 2e-5 * max(1.0, want) and mu.reg_read(UC_X86_REG_XMM2) == junk2
                    and mu.reg_read(UC_X86_REG_XMM3) == fb(0.5) and mu.reg_read(UC_X86_REG_ESP) == sp)
    check("40 random cars: the width cave writes the size argument only (xmm2 = the car's z drift and xmm3 kept, "
          "stack balanced)", size_ok)
    # a 60 fps drive, the emitter's own clock: what a player sees
    for kmh, d in ((100.0, 0.6), (150.0, 1.0), (0.0, 0.6)):
        v = kmh / 3.6
        timer, n, sizes, t = 0.0, 0, [], 0.0
        while t < 3.0:
            p = pat.emit(d, timer, dt=1 / 60, vel=(v, 0.0, 0.0))
            timer = 0.0 if p else timer + 1 / 60
            if p:
                n += 1
                sizes.append(p["size"])
            t += 1 / 60
        rate = n / 3.0
        print(f"     60 fps, {kmh:g} km/h, damage {d:.0%}: {rate:.1f} puffs/s, {0.5 * v / rate if rate else 0:.2f} m apart, "
              f"born {min(sizes):.2f}..{max(sizes):.2f} m wide, {rate * 6:.0f} alive")


def main():
    stock, pat = M(False), M(True)
    print(f"engine smoke: life {bf(racemod.ES_BITS)!r} s (bits {racemod.ES_BITS:#x}), full until "
          f"{racemod.LG_SMOKE_S - racemod.LG_SMOKE_FADE:g} s, fade {racemod.LG_SMOKE_FADE:g} s")

    print("1. the engine-smoke call's life argument")
    mu = pat.mu
    ok = True
    for d in (0.26, 0.5, 0.75, 1.0):
        sp = STK + 0x8000
        mu.reg_write(UC_X86_REG_ESP, sp)
        mu.reg_write(UC_X86_REG_XMM1, fb(d))
        mu.reg_write(UC_X86_REG_XMM3, fb(0.5))      # the game sets it at 0x00434a87, before this stretch
        mu.reg_write(UC_X86_REG_ESI, REC)            # the car (11-20: the width cave reads its velocity + timer)
        mu.mem_write(REC + 0xC20, bytes(12))         # parked
        mu.mem_write(REC + 0x1EAC, struct.pack("<f", 0.3))
        mu.emu_start(0x00434AFC, 0x00434B17, count=40)
        life, size = pat.r(sp + 4), struct.unpack("<f", mu.mem_read(sp, 4))[0]
        ok &= life == racemod.ES_BITS and abs(size - 0.5 * d) < 1e-6
    check("for engine damage 0.26 .. 1.0: life = 6 s (its own key), size 0.5 d as stock", ok)

    print("1b. the whole emitter 0x00434a08..0x00434b45, a PARKED car (11-13 night modal A; darkness 11-20: 0.30 at 60 %, "
          "0.35 at 100 %)")
    PARK = (0.0, -0.5, 0.0)          # no sideways speed: the 11-13 timer alone (a moving car: 1c)
    ok_args, ok_gap, rows = True, True, []
    for d in (0.26, 0.4, 0.5, 0.6, 0.75, 0.9, 1.0):
        gap = 0.3 - 0.25 * d
        s, q = stock.emit(d, gap + 0.001, vel=PARK), pat.emit(d, racemod.ES_EVERY_X * gap + 0.001, vel=PARK)
        if s is None or q is None:
            ok_args = False
            rows.append(f"d {d}: no puff")
            continue
        ok_args &= (q["pos"] == s["pos"] and q["size"] == s["size"] and q["rgba"][:3] == s["rgba"][:3]
                    and q["life"] == racemod.ES_BITS and abs(q["growth"] - racemod.ES_GROW_MS) < 1e-6
                    and abs(q["vel"][0] - s["vel"][0]) < 1e-6 and abs(q["vel"][2] - s["vel"][2]) < 1e-6
                    and abs(q["vel"][1] - (s["vel"][1] - 2.0 + racemod.ES_RISE_MS)) < 1e-5
                    and abs(q["rgba"][3] - dark(s["rgba"][3], d)) < 2e-6)
        rows.append(f"{d:.2f}: alpha {s['rgba'][3]:.3f} -> {q['rgba'][3]:.3f}")
        # the interval: the patched build waits ES_EVERY_X x as long (just under: no puff; stock already puffs there)
        ok_gap &= stock.emit(d, gap - 0.03, vel=PARK) is None \
            and pat.emit(d, racemod.ES_EVERY_X * gap - 0.03, vel=PARK) is None \
            and stock.emit(d, racemod.ES_EVERY_X * gap - 0.03, vel=PARK) is not None
    check("every damage 0.26 .. 1.0: same spot, size, colour as stock; life 6 s; growth 0.35; rise 1 m/s (car's "
          f"drift kept); darkness min(stock x {racemod.ES_K_HALF:g}, {racemod.ES_DARK_A:g} + {racemod.ES_DARK_B:g} d)  ["
          + "; ".join(rows) + "]", ok_args)
    check(f"a puff every {racemod.ES_EVERY_X:g} x (0.3 - 0.25 d) s instead of (0.3 - 0.25 d)", ok_gap)
    check("below 0.25 damage: no smoke in either build",
          stock.emit(0.25, 5.0) is None and pat.emit(0.25, 5.0) is None and pat.emit(0.1, 5.0) is None)

    moving(stock, pat)

    print("2. the fade")
    E = racemod.ES_BITS
    a = [pat.alpha(E, t, 1.0) for t in (0.0, 0.5, 1.0, 1.0001, 3.5, 5.9)]
    check(f"engine smoke: full until 1 s, half at 3.5 s, 0.02 at 5.9 s ({', '.join(f'{x:.3f}' for x in a)})",
          a[0] == 1 and a[1] == 1 and a[2] == 1 and a[3] < 1 and abs(a[4] - 0.5) < 1e-5 and abs(a[5] - 0.02) < 1e-4)
    check("a puff already dimmed by the game (k = 0.6) is dimmed further in the same proportion",
          abs(pat.alpha(E, 3.5, 0.6) - 0.3) < 1e-5)
    rnd = random.Random(1113)
    same, n = True, 0
    for _ in range(300):
        life = rnd.choice((1.5, 1.25, 0.5, 2.0, rnd.uniform(0.1, 8.0)))
        bits = fb(life)
        if bits in (E, racemod.LG_SMOKE_BITS):
            continue
        age, k0 = rnd.uniform(0, life), rnd.uniform(0, 1)
        same &= pat.alpha(bits, age, k0) == stock.alpha(bits, age, k0)
        n += 1
    check(f"{n} other smokes (random lives, ages, k): exactly the stock build's alpha", same)

    print("3. the pool")
    for m in (stock, pat):
        m.w(MGR + 0x13E30, 0)
    m_ok = True
    for k in range(5):
        stock.seq = pat.seq = 0
        da, db = stock.add(1.5), pat.add(1.5)
        recs = [bytes(m.mu.mem_read(MGR + 0xCA30 + 0x74 * k, 0x74)) for m in (stock, pat)]
        m_ok &= da == db == 0x24 and recs[0] == recs[1] and stock.r(MGR + 0x13E30) == pat.r(MGR + 0x13E30) == k + 1
    check("below 256: the same record and count as the stock build (ret 0x20)", m_ok)
    pat.w(MGR + 0x13E30, 256)
    stock.w(MGR + 0x13E30, 256)
    pat.mu.mem_write(MGR + 0xCA30, bytes(0x74 * 256))
    stock_before = bytes(stock.mu.mem_read(MGR + 0xCA30, 0x74 * 256))
    stock.add(6.0)
    check("stock at 256: the new puff is dropped (nothing written)",
          bytes(stock.mu.mem_read(MGR + 0xCA30, 0x74 * 256)) == stock_before and stock.r(MGR + 0x13E30) == 256)
    pat.w(racemod.ES_RR, 0)
    order, lives = [], []
    for k in range(258):
        pat.add(2.0 + k * 0.01)
        hit = [s for s in range(256) if pat.r(MGR + 0xCA30 + 0x74 * s + 0x3C) == fb(2.0 + k * 0.01)]
        order.append(hit[0] if len(hit) == 1 else None)
    check(f"full: count stays 256 ({pat.r(MGR + 0x13E30)}), slots re-used in turn 0, 1 .. 255, 0, 1 "
          f"(got {order[:3]} .. {order[-3:]})",
          pat.r(MGR + 0x13E30) == 256 and order == list(range(256)) + [0, 1])
    rec = bytes(pat.mu.mem_read(MGR + 0xCA30, 0x74))
    stock.w(MGR + 0x13E30, 0)
    stock.mu.mem_write(MGR + 0xCA30, bytes(0x74))   # both from a clean slot (the init leaves some fields as they were)
    pat.mu.mem_write(MGR + 0xCA30, bytes(0x74))
    pat.w(racemod.ES_RR, 0)
    pat.seq = stock.seq = 0
    pat.add(2.0 + 256 * 0.01)
    rec = bytes(pat.mu.mem_read(MGR + 0xCA30, 0x74))
    stock.add(2.0 + 256 * 0.01)
    ref = bytes(stock.mu.mem_read(MGR + 0xCA30, 0x74))
    diff = [f"+{k:#x}: {struct.unpack('<f', rec[k:k + 4])[0]:.4g} vs {struct.unpack('<f', ref[k:k + 4])[0]:.4g}"
            for k in range(0, 0x74, 4) if rec[k:k + 4] != ref[k:k + 4]]
    check("a re-used slot is written exactly as the stock build writes a new puff" + (f" - {diff}" if diff else ""),
          not diff)
    print()
    print(f"{sum(OK)}/{len(OK)} checks passed")
    return all(OK)


if __name__ == "__main__":
    sys.exit(0 if main() else 1)
