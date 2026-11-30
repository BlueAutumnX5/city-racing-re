r"""bridgecheck.py - racemod `bridgemarks` (Milestone 3 #5: tyre marks on bridges) executed in Unicorn.

1. the point cave 0x00439372 (the car's wheel loop, just before the add-point): the point handed on is a COPY
   (x, the tyre's contact height m_contactPointWS.y = btWheelInfo +0x14, z) - the car's wheel record (the wheel
   matrix the game draws) unchanged; the intensity on the stack as stock; ecx (the strip) / edx kept.
2. the REAL add-point 0x0041b040 from its entry to the point's store (0x0041b082), only the heightmap lookup
   0x0042b9c0 stubbed to return the terrain height h: y = h + 0.1 as before on the ground (contact within 0.5 m
   of h, or below it), contact + 0.1 on a bridge / ramp (> 0.5 m above); the x87 stack balanced afterwards.
"""
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import racemod
import racesim
from unicorn import UC_PROT_ALL, UC_HOOK_CODE
from unicorn.x86_const import (UC_X86_REG_EAX, UC_X86_REG_EBP, UC_X86_REG_EBX, UC_X86_REG_ECX, UC_X86_REG_EDI,
                               UC_X86_REG_EDX, UC_X86_REG_EIP, UC_X86_REG_ESI, UC_X86_REG_ESP, UC_X86_REG_FPSW,
                               UC_X86_REG_XMM1)

NAMES = ["modsect", "hlsect", "tmsect", "markskeep", "bridgemarks"]
CAR, INFO, STRIP, PT = 0x07800000, 0x07900000, 0x07A00000, 0x07B00000   # above the image (16384-strip .crtm ends ~0x05D9xxxx)
OK = []


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


def point_cave():
    s = racesim.Sim(NAMES)
    mu = s.mu
    for a in (CAR, INFO):
        mu.mem_map(a, 0x10000, UC_PROT_ALL)
    rec = CAR + 0x8100                                     # where eax + edi + 0x807c points (a wheel matrix's +0x28)
    mu.mem_write(rec, struct.pack("<3f", 101.5, 12.4, -33.25))
    mu.mem_write(INFO + 0x10, struct.pack("<3f", 101.0, 11.95, -33.0))   # contactPointWS
    esp = racesim.STACK + 0xF0000
    mu.mem_write(esp, struct.pack("<I", 0xAAAAAAAA))
    regs = {UC_X86_REG_EAX: rec - CAR - 0x807C, UC_X86_REG_EDI: CAR, UC_X86_REG_EDX: INFO, UC_X86_REG_ECX: 0x7777,
            UC_X86_REG_EBX: 0x1111, UC_X86_REG_ESI: 0x2222, UC_X86_REG_EBP: 0x3333, UC_X86_REG_ESP: esp}
    for r, v in regs.items():
        mu.reg_write(r, v)
    mu.reg_write(UC_X86_REG_XMM1, struct.unpack("<I", struct.pack("<f", 0.625))[0])
    mu.emu_start(0x00439372, 0x0043937F, count=1000)
    sp = mu.reg_read(UC_X86_REG_ESP)
    pushed, inten = struct.unpack("<If", mu.mem_read(sp, 8))
    pt = struct.unpack("<3f", mu.mem_read(pushed, 12))
    recnow = struct.unpack("<3f", mu.mem_read(rec, 12))
    kept = all(mu.reg_read(r) == v for r, v in regs.items() if r not in (UC_X86_REG_EAX, UC_X86_REG_ESP))
    check(f"point handed on = a copy at {pushed:#x} {tuple(round(v, 3) for v in pt)} (x, contact y 11.95, z), "
          f"the wheel record still {recnow}, intensity {inten} on the stack, esp - 4, registers kept",
          pushed == racemod.BR_PT and pt == (101.5, 11.949999809265137, -33.25) and recnow == (101.5, 12.399999618530273, -33.25)
          and inten == 0.625 and sp == esp - 4 and kept)


def add_point(h, y):
    """the real add-point to the point's store with the heightmap returning h; -> (stored y, x87 stack balanced)"""
    s = racesim.Sim(NAMES)
    mu = s.mu
    for a in (STRIP, PT):
        mu.mem_map(a, 0x10000, UC_PROT_ALL)
    mu.mem_write(STRIP + 0xD08, struct.pack("<I", 0))          # an empty strip
    mu.mem_write(PT, struct.pack("<3f", 50.0, y, 60.0))
    H = PT + 0x100
    mu.mem_write(H, struct.pack("<f", h))
    stub = PT + 0x200                                          # the heightmap: fld [H]; ret 4 (thiscall, 1 arg)
    mu.mem_write(stub, b"\xd9\x05" + struct.pack("<I", H) + b"\xc2\x04\x00")

    def hook(uc, a, size, u):
        uc.reg_write(UC_X86_REG_EIP, stub)
    mu.hook_add(UC_HOOK_CODE, hook, begin=0x0042B9C0, end=0x0042B9C0)
    esp = racesim.STACK + 0xF0000
    mu.mem_write(esp, struct.pack("<IIf", 0x0BADF00D, PT, 0.8))
    mu.reg_write(UC_X86_REG_ESP, esp)
    mu.reg_write(UC_X86_REG_ECX, STRIP)
    top0 = (mu.reg_read(UC_X86_REG_FPSW) >> 11) & 7
    mu.emu_start(0x0041B040, 0x0041B082, count=10000)
    top1 = (mu.reg_read(UC_X86_REG_FPSW) >> 11) & 7
    return struct.unpack("<f", mu.mem_read(PT + 4, 4))[0], top0 == top1


def main():
    print("1. the point the car hands to the add-point")
    point_cave()
    print(f"2. the real add-point: ground keeps the terrain + 0.1, more than {racemod.BR_ABOVE:g} m above it = the tyre's")
    for h, y, want, what in ((10.0, 10.02, 10.1, "on the ground (contact at the terrain)"),
                             (10.0, 10.45, 10.1, "a road / kerb a little above the heightmap"),
                             (10.0, 9.3, 10.1, "contact BELOW the heightmap (its coarse grid)"),
                             (-4.0, 6.0, 6.1, "a bridge deck 10 m over the sea floor"),
                             (10.0, 13.2, 13.3, "a ramp / roof 3.2 m up")):
        got, bal = add_point(h, y)
        check(f"{what}: terrain {h:g}, tyre {y:g} -> mark at {got:.3f} (want {want:g}); x87 stack balanced",
              abs(got - want) < 1e-4 and bal)
    s0 = racesim.Sim(["modsect", "hlsect", "tmsect", "markskeep"])
    print("3. without bridgemarks the stock bytes are untouched (markskeep's own hook at 0x0043937f stays)")
    check("0x00439372 / 0x0041b068 stock",
          bytes(s0.mu.mem_read(0x00439372, 12)) == bytes.fromhex("8d84387c800000f30f110c24")
          and bytes(s0.mu.mem_read(0x0041B068, 6)) == bytes.fromhex("d80548855600"))
    print(f"\n{sum(OK)}/{len(OK)} checks passed")
    return 0 if all(OK) else 1


if __name__ == "__main__":
    sys.exit(main())
