r"""carlimitcheck.py - racemod `carlimit` (2026-11-13: the 64-slot car list -> CL_N, audit in
investigations\2026-11-13-carlimit\AUDIT.txt) executed in Unicorn on the game's REAL code.

1. every one of the 34 relocated sites, DIFFERENTIALLY: the stock bytes (site -> its end) on the stock build with the
   cars in the old list vs the patched path (site -> cave -> back) on the carlimit build with the same cars in the new
   list, same registers (the manager in the site's base register, random slot numbers in index registers): every
   register, flag-free, and every stack / manager / list write must agree - a list ADDRESS may only differ by the move;
   the old in-object slots (poisoned) are never read or written by the patched path
2. the cap: create refuses at CL_N (63 / 64 / CL_N-1 pass, CL_N refuses)
3. the constructor clears CL_N slots of the NEW list; the old slots untouched
4. racerfree on the new list: counts race opponents in all CL_N slots, clamps the target at CL_N
5. clpolice: police counted in all CL_N slots against the morepolice max
6. the 3 absolute readers (after-load, minimap) now name the new list
"""
import os
import random
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import racemod
import racesim
from unicorn import UC_HOOK_MEM_READ, UC_HOOK_MEM_WRITE, UC_PROT_ALL
from unicorn.x86_const import (UC_X86_REG_EAX, UC_X86_REG_EBP, UC_X86_REG_EBX, UC_X86_REG_ECX, UC_X86_REG_EDI,
                               UC_X86_REG_EDX, UC_X86_REG_EIP, UC_X86_REG_ESI, UC_X86_REG_ESP)
import capstone

BASE = ["modsect", "hlsect", "slack", "rdataslack", "rdataexec", "glow", "racerfree", "fadein", "view"]
MGR, N = racemod.TRAFFIC_MGR, racemod.CL_N
OLD, NEW = MGR + 0x28, racemod.CL_LIST
STK, CARS = 0x07900000, 0x08000000
REGS = {"eax": UC_X86_REG_EAX, "ebx": UC_X86_REG_EBX, "ecx": UC_X86_REG_ECX, "edx": UC_X86_REG_EDX,
        "esi": UC_X86_REG_ESI, "edi": UC_X86_REG_EDI, "ebp": UC_X86_REG_EBP}
OK = []


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


def sim(names):
    s = racesim.Sim(names)
    s.mu.mem_map(STK, 0x10000, UC_PROT_ALL)
    s.mu.mem_map(CARS, 0x400000, UC_PROT_ALL)
    return s.mu


def w32(mu, a, v):
    mu.mem_write(a, struct.pack("<I", v & 0xFFFFFFFF))


def r32(mu, a):
    return struct.unpack("<I", mu.mem_read(a, 4))[0]


md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
md.detail = True


def site_regs(site, orig):
    """the base register of the LIST operand and the index register (if any) - the list instruction is not always the
    window's first: a site on a loop head moves the instructions before it (gen_sites2, 2026-11-13 evening)"""
    import re
    lines = next(ls for s0, _, _, ls in racemod.CL_SITES if s0 == site)
    m = re.search(r"\[(\w+) \+ (?:(\w+)\*4 \+ )?\{D4?\}\]", next(l for l in lines if "{D" in l))
    return m.group(1), m.group(2)


def run_site(mu, site, end, base, index, regs, cars, new):
    """cars in the list (old or new place), registers set, run site -> end (or a jmp's target), return the state"""
    lst = NEW if new else OLD
    for k in range(64):
        w32(mu, OLD + 4 * k, 0x0DEAD000 + k if new else (cars[k] if k < len(cars) else 0))
    for k in range(N):
        w32(mu, NEW + 4 * k, (cars[k] if k < len(cars) else 0) if new else 0x0BAD0000 + k)
    w32(mu, MGR + 0x128, len(cars))
    for r, v in regs.items():
        mu.reg_write(REGS[r], v)
    mu.reg_write(REGS[base], MGR)
    sp = STK + 0x8000
    mu.mem_write(STK, bytes(0x10000))
    mu.reg_write(UC_X86_REG_ESP, sp)
    touched = []
    if new:
        h = mu.hook_add(UC_HOOK_MEM_READ | UC_HOOK_MEM_WRITE, lambda m, acc, a, sz, v, _: touched.append(a) or True,
                        begin=OLD, end=OLD + 0xFF)
    stops = {end}
    i = next(md.disasm(bytes(mu.mem_read(site, 16)), site)) if not new else None
    # a moved `jmp X` ends the group at X
    for site_, orig, end_, lines in racemod.CL_SITES:
        if site_ == site:
            for l in lines:
                if l.startswith("j") and " 0x" in l:          # a moved jmp / jcc leaves the window at its target
                    stops.add(int(l.split()[1], 16))
    eip = site
    for _ in range(20):
        mu.emu_start(eip, 0, count=1)
        eip = mu.reg_read(UC_X86_REG_EIP)
        if eip in stops:
            break
    if new:
        mu.hook_del(h)
    out = {r: mu.reg_read(REGS[r]) for r in REGS}
    out["esp"] = mu.reg_read(UC_X86_REG_ESP) - sp
    out["eip"] = eip
    out["stack"] = bytes(mu.mem_read(sp - 0x40, 0x80))
    out["count"] = r32(mu, MGR + 0x128)
    out["list"] = [r32(mu, lst + 4 * k) for k in range(64)]
    return out, touched


def norm(v):
    """a pointer into the old list -> the same slot in the new list"""
    return NEW + (v - OLD) if OLD <= v < OLD + 0x104 else v


def main():
    rnd = random.Random(1113)
    stock = sim(BASE)
    patched = sim(BASE + ["carlimit"])
    print(f"carlimit: {N} cars, new list {NEW:#x}")
    print("1. the 34 relocated sites, stock vs patched")
    all_same, untouched, n_runs = True, True, 0
    bad = []
    for site, orig, end, lines in racemod.CL_SITES:
        base, index = site_regs(site, orig)
        for trial in range(12):
            k = rnd.randint(1, 63)
            cars = [CARS + 0x1000 * (j + 1) for j in range(k)]
            regs = {r: CARS + 0x100 * rnd.randint(1, 255) for r in REGS}       # valid pointers for any deref
            if index:
                regs[index] = rnd.randint(0, k - 1)
            a, _ = run_site(stock, site, end, base, index, regs, cars, new=False)
            b, touched = run_site(patched, site, end, base, index, regs, cars, new=True)
            n_runs += 1
            same = all(norm(a[r]) == b[r] for r in REGS) and a["esp"] == b["esp"] and a["eip"] == b["eip"] \
                and a["count"] == b["count"] and a["list"] == b["list"]
            # stack words that are list addresses are normalised too
            sa = [norm(x) for x in struct.unpack("<32I", a["stack"])]
            sb = list(struct.unpack("<32I", b["stack"]))
            same = same and sa == sb
            if not same:
                bad.append((site, trial, {r: (hex(a[r]), hex(b[r])) for r in REGS if norm(a[r]) != b[r]}))
            all_same &= same
            untouched &= not touched
    check(f"{n_runs} runs over {len(racemod.CL_SITES)} sites: patched == stock (list addresses moved)", all_same)
    for x in bad[:5]:
        print("     differs:", hex(x[0]), x[1], x[2])
    check("the patched path never reads or writes the old in-object slots", untouched)

    print("2. the cap in create (0x004400f4)")
    res = {}
    for count in (63, 64, N - 1, N):
        w32(patched, MGR + 0x128, count)
        patched.reg_write(UC_X86_REG_ESI, MGR)
        eip = 0x004400F4
        for _ in range(6):
            patched.emu_start(eip, 0, count=1)
            eip = patched.reg_read(UC_X86_REG_EIP)
            if eip in (0x00440112, 0x004400FD):
                break
        res[count] = eip == 0x00440112
    check(f"room up to {N}: 63 {res[63]}, 64 {res[64]}, {N - 1} {res[N - 1]}, full at {N} {not res[N]}",
          res[63] and res[64] and res[N - 1] and not res[N])

    print("3. the constructor's clear (0x0043ff39 .. the memset)")
    for k in range(N):
        w32(patched, NEW + 4 * k, 0x12345678)
    for k in range(64):
        w32(patched, OLD + 4 * k, 0x0DEAD000)
    patched.reg_write(UC_X86_REG_ESI, MGR)
    patched.reg_write(UC_X86_REG_ESP, STK + 0x8000)
    patched.emu_start(0x0043FF39, 0x0043FF49, count=100000)
    check(f"{N} new slots cleared, the old ones untouched",
          all(r32(patched, NEW + 4 * k) == 0 for k in range(N))
          and all(r32(patched, OLD + 4 * k) == 0x0DEAD000 for k in range(64)))

    print("4. racerfree on the new list (0x00442de2)")
    def target(cars, racers, want):
        for k in range(N):
            w32(patched, NEW + 4 * k, 0)
        for j in range(cars):
            c = CARS + 0x1000 * (j + 1)
            w32(patched, NEW + 4 * j, c)
            w32(patched, c + 0xC8C, 1 if j < racers else 3)
        w32(patched, MGR + 0x128, cars)
        patched.reg_write(UC_X86_REG_EDI, MGR)
        patched.reg_write(UC_X86_REG_EAX, want)
        patched.reg_write(UC_X86_REG_ESP, STK + 0x8000)
        eip = 0x00442DE2
        for _ in range(4000):
            patched.emu_start(eip, 0, count=1)
            eip = patched.reg_read(UC_X86_REG_EIP)
            if eip in (0x004431B3, 0x00442DEE):
                break
        return r32(patched, MGR + 0x12C), eip == 0x00442DEE, patched.reg_read(UC_X86_REG_ESP) - (STK + 0x8000)
    t1 = target(N - 20, 12, 100)
    t2 = target(N - 2, 12, N)
    t3 = target(90, 0, 120)
    check(f"{N - 20} cars, 12 racers, target 100 -> {t1[0]} (100 + 12), spawn allowed {t1[1]}, stack {t1[2]}",
          t1[0] == min(112, N) and t1[1] == (min(112, N) > N - 20) and t1[2] == 0)
    check(f"target {N} + 12 racers clamps at {N} ({t2[0]})", t2[0] == N)
    check(f"90 cars counted past slot 64 (no racers: target {t3[0]} = 120, room: {t3[1]})",
          t3[0] == min(120, N) and t3[1] == (min(120, N) > 90))

    print("5. clpolice (morepolice on the new list)")
    pol = sim(BASE + ["morepolice", "carlimit", "clpolice"])
    def police(n_police_at):
        for k in range(N):
            w32(pol, NEW + 4 * k, 0)
        for j in range(N - 1):
            c = CARS + 0x1000 * (j + 1)
            w32(pol, NEW + 4 * j, c)
            w32(pol, c + 0xC8C, 2 if j in n_police_at else 3)
        w32(pol, MGR + 0x128, N - 1)
        pol.reg_write(UC_X86_REG_EDI, MGR)
        pol.reg_write(UC_X86_REG_ESP, STK + 0x8000)
        eip = 0x00442E3C
        for _ in range(20000):
            pol.emu_start(eip, 0, count=1)
            eip = pol.reg_read(UC_X86_REG_EIP)
            if eip in (0x00442E47, 0x00442E7C):
                break
        return eip == 0x00442E47
    m = racemod.POLICE_MAX
    far = [N - 2 - k for k in range(m)]            # all of them beyond slot 64
    check(f"{m - 1} police beyond slot 64: room for one more", police(far[:m - 1]))
    check(f"{m} police beyond slot 64: full", not police(far))

    print("6. absolute readers")
    for a in (0x004671CD, 0x00469753, 0x0046979B):
        check(f"{a - 1:#x}.. reads the new list ({r32(patched, a):#x})", r32(patched, a) == NEW)
    print()
    print(f"{sum(OK)}/{len(OK)} checks passed")
    return all(OK)


if __name__ == "__main__":
    sys.exit(0 if main() else 1)
