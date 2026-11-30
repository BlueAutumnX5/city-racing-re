r"""realtimecheck.py - proves realtime.py (the panel's "Real-Time" tab: Repair my car) against the game's own code in
Unicorn (2026-11-28). Exit 0 = all passed.
  1 the installed game.exe has the factory bytes in every function the repair relies on (the state switch 0x004363d0,
    the repair state 0x0043d740, the repair 0x0043b570, the recompute 0x004353f0, the dispatch 0x0043fa90 + its table,
    the Workshop's repair call 0x004665d1)
  2 the game's 0x004363d0(6) + the Workshop's [car+0x1ea0] = 1.0 leave the car record exactly as realtime.state_writes
    does (every byte of the record compared), from 50 random records
  3 the game's 0x004353f0(1, 1) on a car with NO damage = realtime.perf_as_new, bit for bit, on 400 random cars (levels
    0..9, random bases); and with damage the game's values differ (the recompute does depend on the damage)
  4 the live constants realtime.K are the factory .rdata values"""
import os
import random
import struct
import sys

from unicorn import UC_ARCH_X86, UC_MODE_32, UC_PROT_ALL, Uc
from unicorn.x86_const import UC_X86_REG_ECX, UC_X86_REG_ESP

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import realtime  # noqa: E402

FACTORY = r"C:\Users\USER\AppData\Local\Packages\Claude_pzs8sxrjxfjjc\LocalCache\Local\CityRacing-analysis\game-factory.exe"
INSTALLED = r"C:\Program Files (x86)\GameTop.com\City Racing RE\game.exe"
OK = []


def check(label, cond, extra=""):
    OK.append(bool(cond))
    print(("  PASS  " if cond else "  FAIL  ") + label + (("  " + str(extra)) if extra else ""), flush=True)


def sections(data):
    pe = struct.unpack_from("<I", data, 0x3C)[0]
    n = struct.unpack_from("<H", data, pe + 6)[0]
    o0 = pe + 24 + struct.unpack_from("<H", data, pe + 20)[0]
    base = struct.unpack_from("<I", data, pe + 24 + 28)[0]
    size = struct.unpack_from("<I", data, pe + 24 + 56)[0]
    out = []
    for i in range(n):
        vs, va, rs, ro = struct.unpack_from("<IIII", data, o0 + 40 * i + 8)
        out.append((base + va, vs, ro, rs))
    return base, size, out


def file_bytes(data, va, n):
    _, _, secs = sections(data)
    for sva, vs, ro, rs in secs:
        if sva <= va < sva + rs:
            return data[ro + va - sva: ro + va - sva + n]
    return None


fac = open(FACTORY, "rb").read()
ins = open(INSTALLED, "rb").read()

# 1 ------------------------------------------------------------------ the installed exe runs the same code
for name, va, n in (("state switch 0x004363d0", 0x004363D0, 0x56), ("repair state 0x0043d740", 0x0043D740, 0x2E0),
                    ("repair 0x0043b570", 0x0043B570, 0x6B8), ("recompute 0x004353f0", 0x004353F0, 0x1B0),
                    ("state dispatch 0x0043fa90 (but the police door)", 0x0043FA90, 0x11),
                    ("state dispatch: the jump through the table 0x0043faa7", 0x0043FAA7, 0x0F),
                    ("state dispatch: state 6 -> call 0x0043d740 (0x0043fada)", 0x0043FADA, 0x09),
                    ("dispatch table 0x0043fbbc", 0x0043FBBC, 24),
                    ("Workshop repair call 0x004665d1", 0x004665D1, 0x21)):
    a, b = file_bytes(fac, va, n), file_bytes(ins, va, n)
    check(f"installed game.exe = factory bytes: {name}", a is not None and a == b)
# racemod racerchase's door at 0x0043faa1 (when installed): every AI car asks crdrive's police code first, then the
# state is read as before - crdrive's police.rs ai() returns at once for the player's car (never in its wanted list)
door = file_bytes(ins, 0x0043FAA1, 6)
check("0x0043faa1 = the stock state read, or racerchase's door (jmp + nop)",
      door == bytes.fromhex("8b86741e0000") or (door[0] == 0xE9 and door[5] == 0x90), door.hex())
check("the Workshop's repair is state 6 + [car+0x1ea0] = share (push ebx; call 0x4363d0; ... movss [eax+0x1ea0])",
      file_bytes(fac, 0x004665D7, 1) == b"\x53" and file_bytes(fac, 0x004665EA, 8) == bytes.fromhex("f30f1180a01e0000"))

# Unicorn: the factory image
base, size, secs = sections(fac)
mu = Uc(UC_ARCH_X86, UC_MODE_32)
mu.mem_map(base, (size + 0xFFF) & ~0xFFF, UC_PROT_ALL)
for sva, vs, ro, rs in secs:
    mu.mem_write(sva, fac[ro:ro + min(rs, vs if vs else rs)])
STACK, CAR, RET = 0x30000000, 0x31000000, 0x32000000
mu.mem_map(STACK, 0x10000, UC_PROT_ALL)
mu.mem_map(CAR, 0x10000, UC_PROT_ALL)
mu.mem_map(RET, 0x1000, UC_PROT_ALL)
mu.mem_write(RET, b"\xcc")


def call(fn, args):
    sp = STACK + 0x8000
    for a in reversed(args):
        sp -= 4
        mu.mem_write(sp, struct.pack("<I", a))
    sp -= 4
    mu.mem_write(sp, struct.pack("<I", RET))
    mu.reg_write(UC_X86_REG_ESP, sp)
    mu.reg_write(UC_X86_REG_ECX, CAR)
    mu.emu_start(fn, RET, count=200000)


rng = random.Random(1128)

# 2 ------------------------------------------------------------------ the state switch
same = 0
for case in range(50):
    rec = bytearray(rng.getrandbits(8) for _ in range(0x9000))
    struct.pack_into("<I", rec, realtime.STATE, realtime.DRIVING)
    mu.mem_write(CAR, bytes(rec))
    call(0x004363D0, [6])
    mu.mem_write(CAR + realtime.SHARE, struct.pack("<f", 1.0))       # the Workshop, 0x004665ea (share 1.0 = all)
    game = mu.mem_read(CAR, 0x9000)
    mine = bytearray(rec)
    for off, kind, v in realtime.state_writes(realtime.DRIVING):
        struct.pack_into("<" + kind, mine, off, v)
    same += bytes(game) == bytes(mine)
check("0x004363d0(6) + share 1.0 = realtime.state_writes, every byte of the record (50 random records)", same == 50,
      f"{same}/50")

# 3 ------------------------------------------------------------------ the recompute, undamaged
k = {a: struct.unpack("<f", file_bytes(fac, a, 4))[0] for a in realtime.K}
match, differs = 0, 0
for case in range(400):
    rec = bytearray(0x9000)
    lv = [rng.randint(0, 9) for _ in range(4)]
    for off, v in zip((0x7FDC, 0x7FE0, 0x7FE4, 0x7FE8), lv):
        struct.pack_into("<I", rec, off, v)
    base_v = {0x7FA8: rng.uniform(0.5, 4.0), 0x7F7C: rng.uniform(1.0, 4.0), 0x7FC4: rng.uniform(0.0, 3.0),
              0x7FBC: rng.uniform(0.0, 3.0), 0x7F88: rng.uniform(2000.0, 8000.0)}
    for off, v in base_v.items():
        struct.pack_into("<f", rec, off, v)
    struct.pack_into("<I", rec, 0x7FB4, rng.randint(0, 1))         # driven wheel pair index
    mu.mem_write(CAR, bytes(rec))
    call(0x004353F0, [1, 1])
    got = mu.mem_read(CAR, 0x9000)
    base_f = {o: struct.unpack_from("<f", rec, o)[0] for o in base_v}
    want = realtime.perf_as_new(lv, base_f, k)
    if all(struct.unpack_from("<f", got, o)[0] == v for o, v in want.items()):
        match += 1
    # the same car damaged: the game's numbers must change (so writing as-new after a repair matters)
    struct.pack_into("<f", rec, realtime.ENGINE, 0.6)
    for o in realtime.WHEELS:
        struct.pack_into("<f", rec, o, 0.4)
    mu.mem_write(CAR, bytes(rec))
    call(0x004353F0, [1, 1])
    dam = mu.mem_read(CAR, 0x9000)
    differs += struct.unpack_from("<f", dam, 0x7F84)[0] < struct.unpack_from("<f", got, 0x7F84)[0]
check("0x004353f0(1, 1) undamaged = realtime.perf_as_new bit for bit (7 fields, 400 random cars)", match == 400,
      f"{match}/400")
check("damaged, the game's engine force is lower (the as-new write after a repair is needed)", differs == 400,
      f"{differs}/400")

# 4 ------------------------------------------------------------------ constants
check("realtime.K holds the factory .rdata constants (0.1 checked live; the others read live)",
      abs(k[0x568548] - 0.1) < 1e-7 and all(v is not None for v in k.values()),
      {hex(a): round(v, 6) for a, v in k.items()})

print(f"{sum(OK)}/{len(OK)} passed")
sys.exit(0 if all(OK) else 1)
