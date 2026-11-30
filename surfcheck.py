r"""surfaces extra: the real cave from racemod.py run in Unicorn, with the game's fopen / malloc / fread / fclose answered here.
Each case starts a fresh game: a good file, no file, a short file, a wrong magic, wheels off the map."""
import os, struct, sys
from unicorn import Uc, UC_ARCH_X86, UC_MODE_32, UC_HOOK_CODE
from unicorn.x86_const import *

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import racemod

INFO, STACK, HEAP = 0x00100000, 0x00200000, 0x01000000
FOPEN, MALLOC, FREAD, FCLOSE = 0x0054BC7C, 0x0054A90C, 0x0054C164, 0x0054BB3C
RET = 0x00439BA7
HOOK = 0x00439B9F
PAGE = lambda a: a & ~0xFFF


def good_file(grip=0.25, surface=9):
    t = [1.0] * 16
    t[surface] = grip
    g = bytearray(360000)
    g[300 * 600 + 325] = surface        # x 100..104, z 0..-4 below
    return b"CRSF" + struct.pack("<I", 1) + struct.pack("<16f", *t) + bytes(g)


def run(file, wheels):
    p = {va: new for va, orig, new, why in racemod.PATCHES["surfaces"]}
    mu = Uc(UC_ARCH_X86, UC_MODE_32)
    mu.mem_map(0x00100000, 0x00300000)
    mu.mem_map(HEAP, 0x00100000)
    mu.mem_map(0x00439000, 0x1000)
    mu.mem_map(0x0054A000, 0x3000)
    cave_base = PAGE(racemod.SF_CAVE)
    mu.mem_map(cave_base, 0x3000)
    for va, b in p.items():
        if va != HOOK:
            mu.mem_write(va, bytes(b))
    calls = {"open": 0, "read": 0, "close": 0}
    for a in (FOPEN, MALLOC, FREAD, FCLOSE, RET):
        mu.mem_write(a, b"\xc3")

    def stub(uc, addr, size, _):
        esp = uc.reg_read(UC_X86_REG_ESP)
        arg = lambda i: struct.unpack("<I", uc.mem_read(esp + 4 + 4 * i, 4))[0]
        if addr == FOPEN:
            calls["open"] += 1
            name = bytes(uc.mem_read(arg(0), 13))
            assert name == b"crsurface.dat", name
            uc.reg_write(UC_X86_REG_EAX, 0x1234 if file is not None else 0)
        elif addr == MALLOC:
            uc.reg_write(UC_X86_REG_EAX, HEAP)
        elif addr == FREAD:
            calls["read"] += 1
            n = min(arg(1) * arg(2), len(file))
            uc.mem_write(arg(0), file[:n])
            uc.reg_write(UC_X86_REG_EAX, n)
        elif addr == FCLOSE:
            calls["close"] += 1

    for a in (FOPEN, MALLOC, FREAD, FCLOSE):
        mu.hook_add(UC_HOOK_CODE, stub, begin=a, end=a)
    out = []
    for x, z, fr in wheels:
        mu.mem_write(INFO + 0x10, struct.pack("<3f", x, 10.0, z))
        mu.reg_write(UC_X86_REG_EAX, INFO)
        mu.reg_write(UC_X86_REG_ESP, STACK + 0x10000)
        mu.mem_write(STACK + 0x10000, struct.pack("<I", 0))
        mu.reg_write(UC_X86_REG_XMM0, struct.unpack("<I", struct.pack("<f", fr))[0])
        mu.emu_start(racemod.SF_CAVE, RET)
        out.append((round(struct.unpack("<f", mu.mem_read(INFO + 0xE4, 4))[0], 4), mu.reg_read(UC_X86_REG_EAX) == INFO))
    return out, calls


bad = 0


def check(name, got, want):
    global bad
    ok = got == want
    bad += not ok
    print(("ok   " if ok else "FAIL ") + f"{name}: {got}" + ("" if ok else f" wanted {want}"))


x, z = -1200 + 325 * 4 + 2.0, 1200 - 300 * 4 - 2.0
two = [(x, z, 2.0), (x + 8, z, 2.0)]
o, c = run(good_file(), two)
check("good file: painted cell x 0.25, the next cell stock", [v[0] for v in o], [0.5, 2.0])
check("file read once, closed once, eax kept", (c["open"], c["read"], c["close"], all(v[1] for v in o)), (1, 1, 1, True))
o, c = run(None, two)
check("no file: stock friction", [v[0] for v in o], [2.0, 2.0])
check("no file: asked only once", c["open"], 1)
o, _ = run(good_file()[:1000], two)
check("short file: stock friction", [v[0] for v in o], [2.0, 2.0])
o, _ = run(b"XXXX" + good_file()[4:], two)
check("wrong magic: stock friction", [v[0] for v in o], [2.0, 2.0])
o, _ = run(good_file(), [(-1300.0, 0.0, 2.0), (1300.0, 0.0, 2.0), (0.0, 1300.0, 2.0), (0.0, -1300.0, 2.0), (float("nan"), 0.0, 2.0)])
check("wheels off the map: stock friction", [v[0] for v in o], [2.0] * 5)
print("ALL GOOD" if not bad else f"{bad} FAILED")
sys.exit(bad != 0)
