r"""resetguardcheck.py - keeplinks' reset guard (2026-11-22) on the game's REAL reset code 0x0043e0f2..0x0043e141 in
Unicorn: keeplinks before the guard vs now. A traffic box (pos, links, count) and a car (forward at +0x20 / +0x28)
go in; the two points handed to the placement 0x0043c280 ([esp+0x14..] the box + 2 m up, [esp+0x8..] the point to
face + 2 m up) come out.
  - a box WITH links: the very same points as before, for every rand value
  - a box with NO links: before = integer divide by zero (the player's crash), now = the box, facing 4 m along the
    car's own heading (+ 1 cm); upside-down / nose-up cars too"""
import math
import struct
import sys

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod  # noqa: E402
import tallcheck  # noqa: E402
from unicorn import UcError  # noqa: E402
from unicorn.x86_const import UC_X86_REG_EAX, UC_X86_REG_EDI, UC_X86_REG_ESI, UC_X86_REG_ESP, UC_X86_REG_XMM1  # noqa: E402

H = tallcheck.HEAP
CAR, BOX, NB = H + 0x200000, H + 0x210000, H + 0x211000
OK = []


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


def image(guard):
    buf = bytearray(open(racemod.BACKUP, "rb").read())
    for n in ("modsect", "hlsect", "keeplinks"):
        for va, orig, new, why in racemod.PATCHES[n]:
            if not guard and (va == 0x0043E0F2 or racemod.RS_CAVE <= va < racemod.RS_K + 8):
                continue
            assert racemod.put(buf, va, orig, new) is None, (n, hex(va))
    return bytes(buf)


def f32(x):
    return struct.unpack("<f", struct.pack("<f", x))[0]


def run(E, box_pos, links, rnd, fwd):
    """-> (A, B) or 'divide by zero'"""
    mu = E.mu
    mu.mem_write(CAR, bytes(0x100))
    mu.mem_write(CAR + 0x20, struct.pack("<3f", *fwd))
    mu.mem_write(BOX, bytes(0x30))
    mu.mem_write(BOX + 4, struct.pack("<3f", *box_pos))
    for k, p in enumerate(links):
        nb = NB + 0x40 * k
        mu.mem_write(nb, bytes(0x30))
        mu.mem_write(nb + 4, struct.pack("<3f", *p))
        mu.mem_write(BOX + 0x10 + 4 * k, struct.pack("<I", nb))
    mu.mem_write(BOX + 0x20, bytes([len(links)]))
    sp = H + 0x100000 - 0x100
    mu.mem_write(sp, bytes(0x40))
    mu.mem_write(sp + 0x14, struct.pack("<3f", box_pos[0], f32(box_pos[1] + 2.0), box_pos[2]))   # as 0x0043e0e1.. wrote
    mu.reg_write(UC_X86_REG_ESP, sp)
    mu.reg_write(UC_X86_REG_ESI, CAR)
    mu.reg_write(UC_X86_REG_EDI, BOX)
    mu.reg_write(UC_X86_REG_EAX, rnd)
    mu.reg_write(UC_X86_REG_XMM1, 0x11112222333344445555666677778888)
    try:
        mu.emu_start(0x0043E0F2, 0x0043E141, count=100)
    except UcError as e:
        return f"stopped: {e}"
    if mu.reg_read(UC_X86_REG_ESP) != sp or mu.reg_read(UC_X86_REG_XMM1) != 0x11112222333344445555666677778888:
        return "stack / xmm1 changed"
    a = struct.unpack("<3f", mu.mem_read(sp + 0x14, 12))
    b = struct.unpack("<3f", mu.mem_read(sp + 0x8, 12))
    return a, b


def main():
    old, new = tallcheck.Emu(image(False)), tallcheck.Emu(image(True))
    print(f"reset guard: site 0x0043e0f2 -> {racemod.RS_CAVE:#x}, stand-in box {racemod.RS_NODE:#x}")
    box = (871.5, 20.5, -857.8)                      # the player's lone box (cell 308917)
    links = [(875.5, 20.5, -857.8), (871.5, 20.6, -853.8), (867.5, 20.4, -861.8), (871.0, 20.5, -861.8)]
    same = True
    for n in range(1, 5):
        for rnd in (0, 1, 2, 3, 7, 12345, 32767):
            o, w = run(old, box, links[:n], rnd, (0.6, 0.0, -0.75)), run(new, box, links[:n], rnd, (0.6, 0.0, -0.75))
            L = [f32(c) for c in links[rnd % n]]                     # the game holds float32
            same &= isinstance(o, tuple) and o == w and o[1] == (L[0], f32(L[1] + 2.0), L[2])
    check("a box with 1..4 links, 7 rand values each: the same two points as before (a random link, 2 m up)", same)
    crash = run(old, box, [], 5, (0.6, 0.0, -0.75))
    check(f"a box with NO links, before the guard: {crash} (the player's crash)",
          isinstance(crash, str) and "UC_ERR_EXCEPTION" in crash or "DIV" in str(crash).upper())
    good = True
    rows = []
    for fwd, what in (((0.606, 0.0, -0.745), "level, the player's heading"), ((0.606, 0.5, -0.745), "nose up 30 deg"),
                      ((-0.606, 0.0, 0.745), "the other way"), ((0.0, 1.0, 0.0), "nose straight up"),
                      ((0.0, -1.0, 0.0), "nose straight down")):
        r = run(new, box, [], 5, fwd)
        if not isinstance(r, tuple):
            good = False
            rows.append(f"{what}: {r}")
            continue
        a, b = r
        B = [f32(c) for c in box]
        want = (B[0] + 4.0 * f32(fwd[0]), f32(B[1] + 2.0), B[2] + 4.0 * f32(fwd[2]) + 0.01)
        d = (b[0] - a[0], b[2] - a[2])
        ok = a == (B[0], f32(B[1] + 2.0), B[2]) and all(abs(b[i] - want[i]) < 1e-3 for i in range(3)) \
            and math.hypot(*d) > 0.005
        good &= ok
        rows.append(f"{what}: faces ({d[0]:+.2f}, {d[1]:+.2f})")
    check("a box with NO links, now: the car goes on the box, facing 4 m along its own heading; never the same point "
          "[" + "; ".join(rows) + "]", good)
    print(f"\n{sum(OK)}/{len(OK)} checks passed")
    return all(OK)


if __name__ == "__main__":
    sys.exit(0 if main() else 1)
