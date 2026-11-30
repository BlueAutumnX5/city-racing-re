r"""airwheelcheck.py - racemod `airwheels` (Milestone 3 #1) executed in Unicorn on the full build.

The cave replaces Bullet's per-STEP x0.99 on m_deltaRotation (0x00539cb6, the wheel loop of every car's
btRaycastVehicle::updateVehicle) with:
  1. a free wheel in the air: half its spin every 3 s, measured at 30 / 60 / 144 / 288 Hz physics;
  2. on the ground: the same per-second rule (the value Bullet just computed from the road; it only matters for
     the first step after lift-off);
  3. a wheel in the air of ANY car: crdrive's cr_wheel_air(vehicle, wheel, info, dt) is asked (stub: the real
     IAT path on the first call); 1 = it set the engine-driven spin -> kept exactly; 0 = free spin-down;
  4. no crdrive / no cr_wheel_air in it -> free spin-down, never a call again;
  registers the loop keeps (eax = the wheel, ebx = its index, esi, edi, ebp, esp) unchanged.
The engine link itself is drive.rs air_wheel_kmh (cargo test: every model, player and AI).
"""
import math
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import racemod
import racesim
from unicorn import UC_PROT_ALL, UC_HOOK_CODE
from unicorn.x86_const import (UC_X86_REG_EAX, UC_X86_REG_EBP, UC_X86_REG_EBX, UC_X86_REG_EDI, UC_X86_REG_ESI,
                               UC_X86_REG_ESP, UC_X86_REG_XMM0)

NAMES = ["modsect", "hlsect", "drivetrain", "airwheels"]
INFO, STUBS = 0x05800000, 0x05900000
OK = []


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


class Cave:
    def __init__(self, state=1, dll_loaded=1, has_fn=True, writes=None):
        """writes = {vehicle: spin}: the stub cr_wheel_air sets that spin for those vehicles (returns 1)"""
        s = self.s = racesim.Sim(NAMES)
        mu = self.mu = s.mu
        for a in (INFO, STUBS):
            mu.mem_map(a, 0x10000, UC_PROT_ALL)
        self.calls, self.loads = [], 0
        FN, LL, GPA = STUBS, STUBS + 0x100, STUBS + 0x200
        mu.mem_write(FN, b"\xc3")
        mu.mem_write(LL, b"\xc2\x04\x00")
        mu.mem_write(GPA, b"\xc2\x08\x00")
        mu.mem_write(racemod.IAT_LOADLIBRARYA, struct.pack("<I", LL))
        mu.mem_write(racemod.IAT_GETPROCADDRESS, struct.pack("<I", GPA))
        mu.mem_write(racemod.DT_LOADED, struct.pack("<i", dll_loaded))
        mu.mem_write(racemod.AW_STATE, struct.pack("<i", state))
        if state == 1:
            mu.mem_write(racemod.AW_FN, struct.pack("<I", FN))
        writes = writes or {}

        def hook(uc, a, size, u):
            esp = uc.reg_read(UC_X86_REG_ESP)
            if a == FN:
                veh, wheel, info, dt = struct.unpack("<IIIf", uc.mem_read(esp + 4, 16))
                self.calls.append((veh, wheel, info, round(dt, 6)))
                uc.reg_write(UC_X86_REG_XMM0, 0xFFFFFFFF)          # the DLL trashes SSE + eax/ecx/edx
                if veh in writes:
                    uc.mem_write(info + 0xF0, struct.pack("<f", writes[veh]))
                    uc.reg_write(UC_X86_REG_EAX, 1)
                else:
                    uc.reg_write(UC_X86_REG_EAX, 0)
            elif a == LL:
                self.loads += 1
                uc.reg_write(UC_X86_REG_EAX, 0x6F000000)
            elif a == GPA:
                name = bytes(uc.mem_read(struct.unpack("<I", uc.mem_read(esp + 8, 4))[0], 16)).split(b"\0")[0]
                uc.reg_write(UC_X86_REG_EAX, FN if (name == b"cr_wheel_air" and has_fn) else 0)
        mu.hook_add(UC_HOOK_CODE, hook, begin=FN, end=GPA)

    def step(self, spin, contact, dt, veh=0x7000, wheel=2):
        """one pass of the hooked bytes for one wheel -> (the spin stored back, registers kept)"""
        mu = self.mu
        mu.mem_write(INFO + 0x54, bytes([1 if contact else 0]))
        mu.mem_write(INFO + 0xF0, struct.pack("<f", spin))
        esp = racesim.STACK + 0xF0000
        mu.mem_write(esp + 0x34, struct.pack("<f", dt))
        regs = {UC_X86_REG_EAX: INFO, UC_X86_REG_EBX: wheel, UC_X86_REG_ESI: veh, UC_X86_REG_EDI: 0x2222,
                UC_X86_REG_EBP: 0x3333, UC_X86_REG_ESP: esp}
        for r, v in regs.items():
            mu.reg_write(r, v)
        mu.emu_start(0x00539CB6, 0x00539CC6, count=100000)
        out = struct.unpack("<f", struct.pack("<I", mu.reg_read(UC_X86_REG_XMM0) & 0xFFFFFFFF))[0]
        return out, all(mu.reg_read(r) == v for r, v in regs.items())


def main():
    print("1. a free wheel in the air: half its spin every 3 s, whatever the physics rate")
    for hz in (30, 60, 144, 288):
        c = Cave(writes={})
        spin0 = 50 / 3.6 / 0.35 / hz                          # 50 km/h on a 0.35 m wheel, rad a step
        spin, kept = spin0, True
        for _ in range(3 * hz):
            spin, k = c.step(spin, False, 1.0 / hz)
            kept &= k
        left = spin / spin0
        stock = 0.99 ** (3 * hz)
        check(f"{hz:>3} Hz: after 3 s {100 * left:.1f} % left (stock x0.99 a step: {100 * stock:.1f} %); "
              f"registers kept", abs(left - 0.5) < 0.01 and kept)
    print("2. on the ground: Bullet's own value, the same per-second rule (not the per-step 0.99)")
    c = Cave(writes={0x7000: 9.0})
    out, kept = c.step(0.1, True, 1 / 144)
    check(f"contact: 0.1 -> {out:.6f} (= 0.1 x (1 - dt ln2 / 3)), cr_wheel_air NOT asked {c.calls}",
          abs(out - 0.1 * (1 - (1 / 144) * math.log(2) / 3)) < 1e-7 and c.calls == [] and kept)
    print("3. every car's wheels in the air go through crdrive")
    c = Cave(writes={0x7000: 0.25, 0x7100: -0.125})
    res = [c.step(0.05, False, 1 / 144, veh=v, wheel=w) for v, w in ((0x7000, 2), (0x7100, 0), (0x7200, 3))]
    check(f"three cars' wheels: asked with (vehicle, wheel, info, dt) {[(hex(a), b, hex(i), d) for a, b, i, d in c.calls]}",
          [(a, b) for a, b, _, _ in c.calls] == [(0x7000, 2), (0x7100, 0), (0x7200, 3)]
          and all(i == INFO and abs(d - 1 / 144) < 1e-6 for _, _, i, d in c.calls))
    check(f"engine-driven (1): its spin kept exactly {res[0][0]}, {res[1][0]} (reverse); not driven (0): free "
          f"spin-down {res[2][0]:.6f}; registers kept",
          res[0][0] == 0.25 and res[1][0] == -0.125 and abs(res[2][0] - 0.05 * (1 - math.log(2) / 3 / 144)) < 1e-7
          and all(k for _, k in res))
    print("4. without the DLL function")
    c = Cave(state=0, writes={0x7000: 0.25})
    out, kept = c.step(0.05, False, 1 / 144)
    check(f"first air step resolves cr_wheel_air through the real IAT, then asks it: {out}",
          out == 0.25 and c.loads == 1 and len(c.calls) == 1 and kept)
    c = Cave(state=0, has_fn=False, writes={0x7000: 0.25})
    out1, k1 = c.step(0.05, False, 1 / 144)
    out2, k2 = c.step(0.05, False, 1 / 144)
    st = struct.unpack("<i", c.mu.mem_read(racemod.AW_STATE, 4))[0]
    check(f"an old crdrive.dll without it: state {st}, free spin-down, one lookup only",
          st == -1 and c.calls == [] and c.loads == 1 and abs(out1 - 0.05 * (1 - math.log(2) / 3 / 144)) < 1e-7
          and k1 and k2)
    c = Cave(state=0, dll_loaded=-1, writes={0x7000: 0.25})
    out, kept = c.step(0.05, False, 1 / 144)
    check("the drivetrain DLL failed to load: free spin-down, nothing loaded",
          c.loads == 0 and c.calls == [] and abs(out - 0.05 * (1 - math.log(2) / 3 / 144)) < 1e-7 and kept)
    print(f"\n{sum(OK)}/{len(OK)} checks passed")
    return 0 if all(OK) else 1


if __name__ == "__main__":
    sys.exit(main())
