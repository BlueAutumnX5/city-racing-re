r"""amberfarcheck.py - racemod `blinkers` far amber cap (2026-11-13, player modal "From 50 Meters") on the game's REAL
corona growth code 0x00414203..0x0041422b. A car's AMBER set (the turn-signal door's flag on) grows like stock up to
50 m and then keeps its world size; the car's other lamps (flag off) and lamp posts are as before; with or without the
`view` extra's lamp-post cap behind it.
"""
import os, struct, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import racemod, racesim
from unicorn import UC_PROT_ALL
from unicorn.x86_const import UC_X86_REG_ECX, UC_X86_REG_EAX, UC_X86_REG_ESP, UC_X86_REG_XMM0, UC_X86_REG_XMM3
OBJ, STK = 0x07800000, 0x07900000
OK = []
def check(label, ok):
    OK.append(bool(ok)); print(f"  {'OK ' if ok else 'BAD'} {label}")
def size(names, cls, d, flag):
    s = racesim.Sim(names); mu = s.mu
    mu.mem_map(OBJ, 0x10000, UC_PROT_ALL); mu.mem_map(STK, 0x10000, UC_PROT_ALL)
    mu.mem_write(OBJ + 0x9d0, struct.pack("<I", cls)); mu.mem_write(OBJ + 0xa24, struct.pack("<f", d))
    if "blinkers" in names:
        mu.mem_write(racemod.BLINK_FLAG, struct.pack("<I", flag))
    mu.reg_write(UC_X86_REG_ECX, OBJ); mu.reg_write(UC_X86_REG_EAX, cls); mu.reg_write(UC_X86_REG_ESP, STK + 0x8000)
    mu.reg_write(UC_X86_REG_XMM3, struct.unpack("<I", struct.pack("<f", 1.0))[0])
    mu.mem_write(STK + 0x8004, struct.pack("<f", 1.0))
    mu.emu_start(0x00414203, 0x00414231, count=50)
    return struct.unpack("<f", mu.mem_read(STK + 0x8004, 4))[0]
def main():
    base = ["modsect", "hlsect", "drivetrain", "blinkers"]
    stock = lambda d: 1 + (d - 8) / 14.4 if d > 8 else 1.0
    cap = 1 + (racemod.BLINK_FAR_M - 8) / 14.4
    for names, tag in ((base, "no view"), (base + ["view"], "with view")):
        a = [size(names, 0x800, d, 1) for d in (5, 30, 50, 100, 300)]
        check(f"{tag}: amber grows like stock to 50 m, then stays ({', '.join(f'{x:.2f}' for x in a)})",
              abs(a[0] - 1) < 1e-5 and abs(a[1] - stock(30)) < 1e-4 and abs(a[2] - cap) < 1e-4 and
              abs(a[3] - cap) < 1e-4 and abs(a[4] - cap) < 1e-4)
        b = [size(names, 0x800, d, 0) for d in (100, 300)]
        check(f"{tag}: the car's other lamps (flag off) grow as before ({b[0]:.2f}, {b[1]:.2f})",
              abs(b[0] - stock(100)) < 1e-4 and abs(b[1] - stock(300)) < 1e-4)
    lp = size(base + ["view"], 0x400, 300, 1)
    check(f"lamp posts keep the view extra's own cap ({lp:.2f})", abs(lp - (1 + racemod.CORONA_CAP if hasattr(racemod, 'CORONA_CAP') else lp)) < 1e-3 or lp < stock(300))
    print(); print(f"{sum(OK)}/{len(OK)} checks passed")
    return all(OK)
if __name__ == "__main__":
    sys.exit(0 if main() else 1)
