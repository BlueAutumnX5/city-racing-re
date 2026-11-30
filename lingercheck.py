r"""lingercheck.py - racemod `linger` (2026-11-13: dust / tyre smoke 12 s, evening 6 s, own fade windows, pool 256 -> 2048) executed in
Unicorn on the game's REAL particle code (manager 0x026c3500).

Checks: the real add 0x0041d650 fills the NEW pool (.crhl tail) up to 2048 - the old in-object records stay untouched -
and then re-uses slots in turn (count stays 2048); each record gets the life it was given; the real update loop
0x0041f791.. (the per-particle update stubbed: it kills every other record) compacts the new pool exactly like the
stock code and hands the update the NEW visible list; the fade cave gives alpha 1 before the window and a linear fall
inside it - smoke over its last 4 s, dust over its last 11 s, any other life as stock (second half) - and copies the
colour like the stock code; the stock dust call now passes 12 s.
"""
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import racemod
import racesim
from unicorn import UC_HOOK_CODE, UC_PROT_ALL
from unicorn.x86_const import (UC_X86_REG_EAX, UC_X86_REG_EBX, UC_X86_REG_ECX, UC_X86_REG_EDX, UC_X86_REG_EIP,
                               UC_X86_REG_ESI, UC_X86_REG_ESP)

BASE = racemod.LEVELS[7][1] + ["slack", "dataslack", "rdataslack", "rdataexec", "glow", "racerfree", "fadein",
                               "spawnreach", "view", "racers", "shadows", "modsect", "hlsect", "linger", "tyresmoke"]
MGR = 0x026C3500
RET, STK, ARGS = 0x0BADF000, 0x0BB00000, 0x0BC00000
OK = []


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


def main():
    s = racesim.Sim(BASE)
    mu = s.mu
    for a in (RET, STK, ARGS):
        mu.mem_map(a, 0x10000, UC_PROT_ALL)
    w = lambda a, v: mu.mem_write(a, struct.pack("<I", v))
    r = lambda a: struct.unpack("<I", mu.mem_read(a, 4))[0]
    f = lambda a: struct.unpack("<f", mu.mem_read(a, 4))[0]
    N, POOL, VIS = racemod.LG_N, racemod.LG_POOL, racemod.LG_VIS
    print(f"linger: pool {N} at {POOL:#x}, visible list {VIS:#x}")
    w(MGR + 0xC628, 0)
    mu.mem_write(ARGS, struct.pack("<3f", 1.0, 2.0, 3.0) + struct.pack("<3f", 0, 0, 0) + struct.pack("<4f", .5, .5, .5, .4))
    old_before = bytes(mu.mem_read(MGR + 0x6628, 0x6000))

    def add(life):
        sp = STK + 0x8000
        mu.mem_write(sp, struct.pack("<I2If f f I", RET, ARGS, ARGS + 12, 1.5, life, 0.7, ARGS + 24))
        mu.reg_write(UC_X86_REG_ESP, sp)
        mu.reg_write(UC_X86_REG_ECX, MGR)
        mu.emu_start(0x0041D650, RET, count=2000)
        return mu.reg_read(UC_X86_REG_ESP) - sp

    dsp = add(12.0)
    check(f"one puff: count 1, record 0 in the new pool alive with life 12 (ret 0x18: stack +{dsp:#x})",
          r(MGR + 0xC628) == 1 and r(POOL) == 1 and f(POOL + 0x2C) == 12.0 and dsp == 0x1C)
    for k in range(1, N):
        add(7.0 if k == N - 1 else 12.0)
    check(f"{N} puffs: count {r(MGR + 0xC628)}, the last record at the pool's end", r(MGR + 0xC628) == N and
          r(POOL + (N - 1) * 0x60) == 1 and f(POOL + (N - 1) * 0x60 + 0x2C) == 7.0)
    rr0 = r(racemod.LG_RR)
    for k in range(10):
        add(3.0)
    check(f"full: 10 more re-use slots {rr0 + 1}..{rr0 + 10} in turn, count stays {N}",
          r(MGR + 0xC628) == N and r(racemod.LG_RR) == rr0 + 10 and
          all(f(POOL + ((rr0 + 1 + k) % N) * 0x60 + 0x2C) == 3.0 for k in range(10)))
    check("the old in-object records are never touched", bytes(mu.mem_read(MGR + 0x6628, 0x6000)) == old_before)

    # the update loop with the per-particle update stubbed: kill odd-numbered (by a tag) records, note the list it gets
    for i in range(N):
        w(POOL + i * 0x60 + 0x58, i)  # tag (the colour slot, rewritten each frame anyway)
    seen = {}

    def upd(m, a, sz, _):
        rec = m.reg_read(UC_X86_REG_ECX)
        sp = m.reg_read(UC_X86_REG_ESP)
        seen["list"] = struct.unpack("<I", m.mem_read(sp + 4, 4))[0]
        tag = struct.unpack("<I", m.mem_read(rec + 0x58, 4))[0]
        if tag % 2:
            m.mem_write(rec, struct.pack("<I", 0))
        m.reg_write(UC_X86_REG_ESP, sp + 12)
        m.reg_write(UC_X86_REG_EIP, struct.unpack("<I", m.mem_read(sp, 4))[0])
    h = mu.hook_add(UC_HOOK_CODE, upd, begin=0x0041C580, end=0x0041C580)
    mu.reg_write(UC_X86_REG_EBX, MGR)
    mu.reg_write(UC_X86_REG_ESP, STK + 0x8000)
    mu.emu_start(0x0041F791, 0x0041F812, count=2_000_000)
    mu.hook_del(h)
    tags = sorted(r(POOL + i * 0x60 + 0x58) for i in range(r(MGR + 0xC628)))
    check(f"update: count {r(MGR + 0xC628)} = {N // 2}, every survivor alive and even, none lost",
          r(MGR + 0xC628) == N // 2 and tags == list(range(0, N, 2)) and
          all(r(POOL + i * 0x60) == 1 for i in range(N // 2)))
    check(f"update: the particles get the NEW visible list ({seen.get('list', 0):#x})", seen.get("list") == VIS)

    # the fade cave on one record: life, age -> alpha factor at [esp+8]
    rec = POOL

    def alpha(life_bits, age):
        mu.mem_write(rec + 0x2C, struct.pack("<I", life_bits))
        mu.mem_write(rec + 0x30, struct.pack("<f", age))
        mu.mem_write(rec + 0x40, struct.pack("<4f", .1, .2, .3, .4))
        mu.reg_write(UC_X86_REG_ESI, rec)
        mu.reg_write(UC_X86_REG_ESP, STK + 0x8000)
        mu.reg_write(UC_X86_REG_EAX, r(rec + 0x40))
        mu.reg_write(UC_X86_REG_ECX, r(rec + 0x44))
        mu.reg_write(UC_X86_REG_EDX, r(rec + 0x48))
        mu.emu_start(0x0041C68B, 0x0041C6D4, count=100)
        col = struct.unpack("<4f", mu.mem_read(rec + 0x50, 16))
        assert col == (.1, .2, .3, .4) or max(abs(a - b) for a, b in zip(col, (.1, .2, .3, .4))) < 1e-6, col
        return f(STK + 0x8000 + 8)

    fb = lambda x: struct.unpack("<I", struct.pack("<f", x))[0]
    smoke, dust = racemod.LG_SMOKE_BITS, fb(racemod.LG_DUST_S)
    # from racemod's own numbers (2026-11-13 evening: both 6 s, fading over the last 5 s; were 12 / 4 and 12 / 11)
    for name, bits, L, F in (("smoke", smoke, racemod.LG_SMOKE_S, racemod.LG_SMOKE_FADE),
                             ("dust", dust, racemod.LG_DUST_S, racemod.LG_DUST_FADE)):
        ts = (0.5 * (L - F), L - F - 0.01, L - F, L - F / 2, L - 0.1)
        a = [alpha(bits, t) for t in ts]
        check(f"{name} {L:g} s: full until {L - F:g} s, then falls over {F:g} s "
              f"({', '.join(f'{x:.3f}' for x in a)})",
              a[0] == 1 and a[1] == 1 and abs(a[2] - 1) < 1e-5 and abs(a[3] - 0.5) < 1e-5 and abs(a[4] - 0.1 / F) < 1e-4)
    a = [alpha(fb(2.0), t) for t in (0.9, 1.5)]
    check(f"any other life: stock second-half fade ({a[0]:.2f}, {a[1]:.2f})", a[0] == 1 and abs(a[1] - 0.5) < 1e-5)
    check("the colour is copied as the stock code did (asserted in every fade run)", True)

    b = bytes(mu.mem_read(0x004394ED, 6))
    check(f"the stock dust call passes LG_DUST_LIFE ({racemod.LG_DUST_S:g} s)", b[:2] == b"\xd9\x05" and
          struct.unpack("<I", b[2:])[0] == racemod.LG_DUST_LIFE and f(racemod.LG_DUST_LIFE) == racemod.LG_DUST_S)
    print()
    print(f"{sum(OK)}/{len(OK)} checks passed")
    return all(OK)


if __name__ == "__main__":
    sys.exit(0 if main() else 1)
