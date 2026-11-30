r"""After the player's crash (2026-11-13 17:03, 0x00442b9d, a loop's back-edge into our `jmp`): the car-list sites run
the way the game runs them - LOOPS INCLUDED - stock vs carlimit, in Unicorn.

For every manager function with a site: runs from the FUNCTION start (arguments: a car in the list, a car outside,
small numbers) and from every site's WINDOW start (the base register = the manager, others = car pointers / small
counts), until the function returns (the stack is filled with a sentinel return address), with 0, 1, 2, 5, 40, 63, 64
cars. Callees (direct and virtual) are stubbed the same on both sides: logged (address, ecx, 4 stack words), they
return a scratch pointer and pop what the callee's own `ret N` pops. Stock (cars in the 64 slots at +0x28) and
carlimit (the same cars in CL_LIST, the old slots POISONED and watched) must make the same writes, the same calls and
end with the same registers - every list address mapped old -> new. And every loop whose head we moved round must
actually have gone round: its back-edge executed in the carlimit run (else the test proved nothing)."""
import os
import random
import re
import struct
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, os.path.abspath(os.path.join(HERE, "..", "..")))
import capstone
from capstone.x86 import X86_OP_IMM
from unicorn import UC_HOOK_CODE, UC_HOOK_MEM_READ, UC_HOOK_MEM_WRITE, UC_PROT_ALL, UcError
from unicorn.x86_const import (UC_X86_REG_EAX, UC_X86_REG_EBP, UC_X86_REG_EBX, UC_X86_REG_ECX, UC_X86_REG_EDI,
                               UC_X86_REG_EDX, UC_X86_REG_EIP, UC_X86_REG_ESI, UC_X86_REG_ESP)

import racemod
import racesim

BASE = ["modsect", "hlsect", "slack", "rdataslack", "rdataexec", "glow", "racerfree", "fadein", "view"]
MGR, NCL = racemod.TRAFFIC_MGR, racemod.CL_N
OLD, NEW = MGR + 0x28, racemod.CL_LIST
STK, CARS, SCR, STUB = 0x07900000, 0x08000000, 0x09000000, 0x09800000
RET = 0x0A000000
REGS = {"eax": UC_X86_REG_EAX, "ebx": UC_X86_REG_EBX, "ecx": UC_X86_REG_ECX, "edx": UC_X86_REG_EDX,
        "esi": UC_X86_REG_ESI, "edi": UC_X86_REG_EDI, "ebp": UC_X86_REG_EBP}
st = open(racemod.STOCK, "rb").read()
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
md.detail = True
OK = []


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


def ins_at(a):
    o = racemod.va2raw(st, a)
    return next(md.disasm(st[o:o + 16], a))


_METHODS = [int(x, 16) for x in open(os.path.join(HERE, "audit3.txt"), encoding="utf-8").readline()
            .split(": ", 1)[1].split(", ")]


def fstart(a):
    """the manager method holding a (audit3's 32 entry points: 0x00442010 follows 0x00441fb0's ret with no int3
    padding, so a padding scan put its loop in the wrong function and the run never reached it)"""
    return max(m for m in _METHODS if m <= a)


def body(f0):
    seen, todo = set(), [f0]
    while todo:
        a = todo.pop()
        while a not in seen:
            seen.add(a)
            i = ins_at(a)
            if i.mnemonic == "ret":
                break
            if i.mnemonic.startswith("j") and i.operands[0].type == X86_OP_IMM:
                todo.append(i.operands[0].imm)
                if i.mnemonic == "jmp":
                    break
            elif i.mnemonic == "jmp":
                break
            a += i.size
    return seen


_retn = {}


def ret_n(callee):
    """what the callee's first `ret` pops (0 for a stub address outside the exe)"""
    if callee in _retn:
        return _retn[callee]
    n = 0
    if 0x00401000 <= callee < 0x00568000:
        a = callee
        for _ in range(4000):
            i = ins_at(a)
            if i.mnemonic == "ret":
                n = int(i.op_str, 16) if i.op_str else 0
                break
            a += i.size
    _retn[callee] = n
    return n


def norm(v):
    return NEW + (v - OLD) if OLD <= v <= OLD + 0x100 else v      # the end pointer (64 cars) too


class Machine:
    def __init__(self, patched):
        self.patched = patched
        s = racesim.Sim(BASE + (["carlimit"] if patched else []))
        self.mu = mu = s.mu
        for a, n in ((STK, 0x20000), (CARS, 0x400000), (SCR, 0x100000), (STUB, 0x10000), (RET, 0x1000)):
            mu.mem_map(a, n, UC_PROT_ALL)
        # hooks ONCE (adding / removing them per run corrupted Unicorn's own memory after ~1000 runs); per-run
        # state in self.ctx
        self.ctx = None
        mu.hook_add(UC_HOOK_CODE, self._code)
        mu.hook_add(UC_HOOK_MEM_WRITE, self._write)
        if patched:
            mu.hook_add(UC_HOOK_MEM_READ | UC_HOOK_MEM_WRITE, self._old, begin=OLD, end=OLD + 0xFF)

    def _code(self, m, a, size, _):
        c = self.ctx
        if c is None:
            return
        if a in c["edges"]:
            c["edges"][a] += 1
        if a == RET or (c["stop_ret"] and a in self.rets):
            m.emu_stop()
            return
        stub = STUB <= a < STUB + 0x10000
        if not stub and 0x00401000 <= a < 0x00568000 and a not in self.func:
            stub = True                         # left the function: a callee of a direct call
        if stub:
            esp = m.reg_read(UC_X86_REG_ESP)
            ra = struct.unpack("<I", m.mem_read(esp, 4))[0]
            words = struct.unpack("<4I", m.mem_read(esp + 4, 16))
            c["calls"].append((a, norm(m.reg_read(UC_X86_REG_ECX)), tuple(norm(w) for w in words)))
            n = 0 if a >= STUB else ret_n(a)
            m.reg_write(UC_X86_REG_EAX, SCR + 0x40000)
            m.reg_write(UC_X86_REG_ESP, esp + 4 + n)
            m.reg_write(UC_X86_REG_EIP, ra)

    def _write(self, m, acc, a, sz, v, _):
        c = self.ctx
        if c is None or STK <= a < STK + 0x20000:
            return
        c["log"].append((norm(a), sz, norm(v & 0xFFFFFFFF)))

    def _old(self, m, acc, a, sz, v, _):
        if self.ctx is not None:
            self.ctx["old"].append((m.reg_read(UC_X86_REG_EIP), a, acc))

    def setup(self, cars, rnd_seed):
        mu = self.mu
        rnd = random.Random(rnd_seed)
        mu.mem_write(SCR, bytes(0x100000))
        mu.mem_write(STUB, b"\xcc" * 0x10000)
        mu.mem_write(STK, struct.pack("<I", RET) * (0x20000 // 4))
        # car objects: zero, a vtable of stubs at +0, a type at +0xc8c, a pointer at +0xc08 for some
        vt = SCR + 0x80000
        mu.mem_write(vt, b"".join(struct.pack("<I", STUB + 16 * k) for k in range(256)))
        for j in range(256):
            c = CARS + 0x4000 * j
            mu.mem_write(c, bytes(0x4000))
            mu.mem_write(c, struct.pack("<I", vt))
            mu.mem_write(c + 0xC8C, struct.pack("<I", rnd.choice((0, 0, 1, 2))))
            mu.mem_write(c + 0xC08, struct.pack("<I", SCR + 0x1000 * rnd.randint(1, 60) if rnd.random() < 0.6 else 0))
        for k in range(64):
            v = (cars[k] if k < len(cars) else 0) if not self.patched else 0x0DEAD000 + k * 4
            mu.mem_write(OLD + 4 * k, struct.pack("<I", v))
        for k in range(NCL):
            v = (cars[k] if k < len(cars) else 0) if self.patched else 0
            mu.mem_write(NEW + 4 * k, struct.pack("<I", v))
        mu.mem_write(MGR + 0x128, struct.pack("<II", len(cars), len(cars)))

    def run(self, start, regs, args, watch_edges=(), stop_ret=False):
        mu = self.mu
        sp = STK + 0x10000
        mu.mem_write(sp, struct.pack("<I", RET) + b"".join(struct.pack("<I", a) for a in args))
        for r, v in regs.items():
            mu.reg_write(REGS[r], v)
        mu.reg_write(UC_X86_REG_ESP, sp)
        self.ctx = c = dict(log=[], calls=[], old=[], edges={e: 0 for e in watch_edges}, stop_ret=stop_ret)
        fault = None
        try:
            mu.emu_start(start, RET, count=400000)
        except UcError as e:
            fault = (str(e), mu.reg_read(UC_X86_REG_EIP))
        self.ctx = None
        log, calls, old_touch, edges = c["log"], c["calls"], c["old"], c["edges"]
        out = {r: norm(mu.reg_read(REGS[r])) for r in REGS}
        out["esp"] = mu.reg_read(UC_X86_REG_ESP) - sp
        out["eip"] = mu.reg_read(UC_X86_REG_EIP)
        return out, log, calls, fault, old_touch, edges


def use_old_table():
    """LOOPCHECK_OLD=1: the site table the player crashed with (backups\\carlimit-loopfix-2026-11-13\\racemod.py) - the
    test must FAIL on it, or it proves nothing"""
    import ast
    src = open(os.path.join(HERE, "..", "..", "backups", "carlimit-loopfix-2026-11-13", "racemod.py"),
               encoding="utf-8").read()
    a = src.index("CL_SITES = [")
    b = src.index("]\nCL_N_RANGE") + 1
    racemod.CL_SITES = ast.literal_eval(src[a + len("CL_SITES = "):b])
    racemod.PATCHES["carlimit"] = racemod._carlimit()
    print(f"OLD table: {len(racemod.CL_SITES)} sites (the build the player crashed with)")


def main():
    if os.environ.get("LOOPCHECK_OLD") == "1":
        use_old_table()
    t2 = open(os.path.join(HERE, "sites_table2.txt"), encoding="utf-8").read()
    back = {}                                   # window start -> (loop head, its back-edge sources)
    for line in t2.splitlines():
        if line.startswith("# 0x") and "backward to the loop head" in line:
            lo = int(line.split(": ")[2].split("..")[0], 16)
            T = int(line.split("loop head ")[1].split(":")[0], 16)
            back[lo] = T
    sites = [s for s, _, _, _ in racemod.CL_SITES]
    stock, patched = Machine(False), Machine(True)
    funcs = sorted({fstart(s) for s in sites})
    every = set()
    for f in _METHODS:
        every |= body(f)
    rets = {a for a in every if ins_at(a).mnemonic == "ret"}
    for m in (stock, patched):
        m.bodies = {f: body(f) for f in funcs}
        m.every, m.rets = every, rets
    rnd = random.Random(20261113)
    n_runs, n_same, diffs, faults_only_one, old_hits, tally64 = 0, 0, [], [], 0, []
    cave_faults, covered = [], set()
    edge_seen = {lo: 0 for lo in back}
    # the back-edge source of each moved loop head: the branches that target it, within its function
    tgt_src = {}
    for lo, T in back.items():
        f = fstart(lo)
        tgt_src[lo] = [a for a in stock.bodies[f] if (lambda i: i.mnemonic.startswith("j") and i.operands
                                                       and i.operands[0].type == X86_OP_IMM
                                                       and i.operands[0].imm == T)(ins_at(a))]
    for f in funcs:
        f_sites = [s for s in sites if fstart(s) == f]
        # compared with stock for 0..63 cars. At 64 the STOCK code itself runs past its 64 slots wherever it touches
        # list[count] or list[i + 1] (add, create past its cap, remove's shift): it reads / writes its own count field
        # +0x128 - those runs are tallied, not compared; 64 / 100 / 127 cars are checked on carlimit alone below
        for k in (0, 1, 2, 5, 40, 62, 63, 64):
            cars = [CARS + 0x4000 * j for j in range(k)]
            starts = [("function", f, None)] + [("window", s, s) for s in f_sites]
            for trial in range(3):
                for how, start, site in starts:
                    seed = rnd.randrange(1 << 30)
                    r2 = random.Random(seed)
                    regs = {r: rnd.choice(cars + [CARS + 0x4000 * 200]) if cars else CARS + 0x4000 * 200 for r in REGS}
                    if how == "window":
                        # the manager goes in the base register of the LIST instruction in the window (the first
                        # instruction of a backward window may be e.g. `mov ebx, [esp + 0x10]`)
                        lines = next(ls for s0, _, _, ls in racemod.CL_SITES if s0 == site)
                        lst = next(l for l in lines if "{D" in l)
                        mm = re.search(r"\[(\w+) \+ (?:(\w+)\*4 \+ )?\{D4?\}\]", lst)
                        regs[mm.group(1)] = MGR
                        if mm.group(2):
                            regs[mm.group(2)] = r2.randint(0, max(0, k - 1))
                    else:
                        regs["ecx"] = MGR
                    args = [rnd.choice(cars) if cars else CARS + 0x4000 * 201, CARS + 0x4000 * 201,
                            r2.randint(0, 3), r2.randint(0, 3)]
                    res = []
                    for m in (stock, patched):
                        # the manager's own methods run for real (a stubbed remove() never empties the list: "remove
                        # every car" looped to the instruction limit); everything else is stubbed
                        m.func = m.every
                        m.setup(cars, seed)
                        res.append(m.run(start, dict(regs), args,
                                         watch_edges=([a for lo in back for a in tgt_src[lo]] + sites) if m.patched
                                         else (), stop_ret=(how == "window")))
                    (oa, la, ca, fa, _, _), (ob, lb, cb, fb, touch, edges) = res
                    # a cave fault counts in ENTRY runs (real state); a window run's made-up registers (e.g. a loop
                    # index set before the window) fault the same instruction in stock and carlimit alike
                    if how == "function" and fb and racemod.CL_CAVES <= fb[1] < racemod.CL_CAVES_END:
                        cave_faults.append((hex(f), how, hex(start), k, fb))
                    for s0 in sites:
                        if edges.get(s0) and how == "function":
                            covered.add(s0)
                    if how == "window":
                        # a window run starts mid-function with made-up registers: judged on its loops going round,
                        # the old slots and our caves only (below), not compared whole
                        old_hits += len(touch)
                        for lo in back:
                            if any(edges.get(a, 0) for a in tgt_src[lo]) and k >= 2:
                                edge_seen[lo] += 1
                        continue
                    if k == 64:
                        if not (oa == ob and la == lb and ca == cb):
                            tally64.append(hex(f))
                        continue
                    n_runs += 1
                    same = oa == ob and la == lb and ca == cb and (fa is None) == (fb is None) \
                        and (fa is None or fa[1] == fb[1] or racemod.CL_CAVES <= fb[1] < racemod.CL_CAVES_END)
                    if same:
                        n_same += 1
                    else:
                        diffs.append((hex(f), how, hex(start), k, fa, fb,
                                      [x for x in REGS if oa[x] != ob[x]], len(la), len(lb), len(ca), len(cb)))
                    old_hits += len(touch)
                    for lo in back:
                        if any(edges.get(a, 0) for a in tgt_src[lo]) and k >= 2:
                            edge_seen[lo] += 1
    print(f"{len(funcs)} methods with sites, {len(sites)} sites; {n_runs} runs from the method's entry (0..63 cars), "
          f"manager methods run for real, the rest stubbed")
    check(f"carlimit == stock in every entry run: same writes, calls (with their arguments), registers "
          f"({n_same}/{n_runs})", n_same == n_runs)
    check(f"no fault inside a carlimit cave in any entry run ({len(cave_faults)})" +
          (f" - {cave_faults[:3]}" if cave_faults else ""), not cave_faults)
    print(f"     sites reached from a method's entry: {len(covered)}/{len(sites)}; the rest run from their window "
          f"(loops below) and in carlimitcheck: {[hex(s) for s in sites if s not in covered]}")
    import collections
    tally = collections.Counter((d[0], d[3]) for d in diffs)
    print("     differences by (method, cars):", dict(sorted(tally.items())))
    for d in diffs[:8]:
        print("     differs:", d)
    import collections as _c
    print(f"     at 64 cars (the stock code runs past its own 64 slots there): {len(tally64)} runs differ, in "
          f"{dict(_c.Counter(tally64))}")
    # carlimit alone past 64: no fault inside our windows / caves, every list write inside the first k + 1 slots
    windows = [(s0, e0) for s0, _, e0, _ in racemod.CL_SITES]
    bad_hi, n_hi = [], 0
    for f in funcs:
        f_sites = [s for s in sites if fstart(s) == f]
        for k in (64, 100, 127):
            cars = [CARS + 0x4000 * j for j in range(k)]
            for how, start, site in [("function", f, None)] * 3:      # entry runs: the state is real
                seed = rnd.randrange(1 << 30)
                r2 = random.Random(seed)
                regs = {r: rnd.choice(cars) for r in REGS}
                if how == "window":
                    lines = next(ls for s0, _, _, ls in racemod.CL_SITES if s0 == site)
                    lst = next(l for l in lines if "{D" in l)
                    mm = re.search(r"\[(\w+) \+ (?:(\w+)\*4 \+ )?\{D4?\}\]", lst)
                    regs[mm.group(1)] = MGR
                    if mm.group(2):
                        regs[mm.group(2)] = r2.randint(0, k - 1)
                else:
                    regs["ecx"] = MGR
                patched.func = patched.every
                patched.setup(cars, seed)
                o, log, calls, fault, touch, _ = patched.run(start, dict(regs), [rnd.choice(cars), CARS + 0x4000 * 201,
                                                                              r2.randint(0, 3), r2.randint(0, 3)],
                                                             stop_ret=(how == "window"))
                n_hi += 1
                old_hits += len(touch)
                if fault and racemod.CL_CAVES <= fault[1] < racemod.CL_CAVES_END:
                    bad_hi.append((hex(f), how, k, "fault in our code", hex(fault[1])))
                over = [a for a, _, _ in log if NEW + 4 * (k + 1) <= a < NEW + 4 * NCL + 0x400]
                if over:
                    bad_hi.append((hex(f), how, k, "list write past slot k", hex(over[0])))
    check(f"carlimit alone at 64 / 100 / 127 cars ({n_hi} entry runs): no fault in a cave, no list write past "
          f"slot k", not bad_hi)
    for b in bad_hi[:6]:
        print("     ", b)
    check(f"the old 64 slots never read or written by the carlimit build ({old_hits} touches)", old_hits == 0)
    never = [hex(lo) for lo, n in edge_seen.items() if n == 0]
    check(f"every one of the {len(back)} moved-round loops went round with >= 2 cars (back-edge executed)"
          + (f" - NEVER: {never}" if never else ""), not never)
    print()
    print(f"{sum(OK)}/{len(OK)} checks passed")
    return all(OK)


if __name__ == "__main__":
    sys.exit(0 if main() else 1)
