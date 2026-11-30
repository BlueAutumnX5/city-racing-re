r"""revneedlecheck.py - rpmdial's reverse fix (2026-11-21) on the game's REAL needle code 0x0046813e..0x00468160 in
Unicorn: stock (rpmdial before 11-21) vs now. The car's speed [car+0x7f70] goes in, the needle's km/h (xmm0 at the
0x00468160 mulss) comes out: forward unchanged, reverse = |v| (was 0), clamped at 235 both ways; the bytes after
the clamp run as before."""
import struct
import sys

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod  # noqa: E402
import tallcheck  # noqa: E402
from unicorn.x86_const import UC_X86_REG_XMM0, UC_X86_REG_XMM1, UC_X86_REG_ESP  # noqa: E402

PLAYER, CAR = 0x012D0C88, tallcheck.HEAP + 0x200000
OK = []


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


def image(skip_rev):
    buf = bytearray(open(racemod.BACKUP, "rb").read())
    for n in ("modsect", "hlsect", "drivetrain", "hudfix", "rpmdial"):
        for va, orig, new, why in racemod.PATCHES[n]:
            if skip_rev and va == 0x0046814B:
                continue
            assert racemod.put(buf, va, orig, new) is None, (n, hex(va))
    return bytes(buf)


def needle(E, v):
    mu = E.mu
    mu.mem_write(PLAYER, struct.pack("<I", CAR))
    mu.mem_write(CAR + 0x7F70, struct.pack("<f", v))
    mu.reg_write(UC_X86_REG_ESP, tallcheck.HEAP + 0x100000)
    mu.reg_write(UC_X86_REG_XMM1, 0x12345678)
    mu.emu_start(0x00468131, 0x00468160, count=40)
    return struct.unpack("<f", struct.pack("<I", mu.reg_read(UC_X86_REG_XMM0) & 0xFFFFFFFF))[0]


def main():
    old, new = tallcheck.Emu(image(True)), tallcheck.Emu(image(False))
    speeds = [0.0, 0.4, 12.0, 100.0, 180.0, 234.9, 235.0, 300.0, -0.4, -5.0, -27.5, -60.0, -235.0, -400.0]
    rows, fwd, rev = [], True, True
    for v in speeds:
        o, n = needle(old, v), needle(new, v)
        rows.append(f"{v:g} -> {o:g} / {n:g}")
        f = lambda x: struct.unpack("<f", struct.pack("<f", x))[0]       # the game works in float32
        if v >= 0:
            fwd &= o == n == f(min(v, 235.0))
        else:
            rev &= o == 0.0 and n == f(min(-v, 235.0))
    print("  speed -> needle km/h (before / now): " + "; ".join(rows))
    check("forward: exactly as before (0 .. 235, clamped at 235)", fwd)
    check("reverse: the needle shows the speed (was stuck at 0), clamped at 235", rev)
    print(f"\n{sum(OK)}/{len(OK)} checks passed")
    return all(OK)


if __name__ == "__main__":
    sys.exit(0 if main() else 1)
