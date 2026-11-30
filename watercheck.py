r"""watercheck.py - racemod `water` (Milestone 3 #3) executed in Unicorn on the full build: the two hooks in the car update
(once per drawn frame, every car) with a stub cr_water standing in for crdrive.dll (the physics itself is water.rs,
cargo test: drag by depth at any frame rate, top speeds by depth on the real drive code, floats then sinks nose first).

  1. 0x00439732 with crdrive loaded: cr_water(car) asked once with the car (edi), then on at 0x00439a29 (the stock hull
     water and its rotating camera skipped); ebx/esi/edi/ebp/esp and every SSE register kept (the DLL may use them);
  2. the first time: cr_water resolved through the real import table, once;
  3. an old crdrive.dll without cr_water / the gearbox DLL not loaded: the stock hull code runs (xmm1 = the Max
     altitude read the hook replaced, on at 0x0043973a), never a call;
  4. 0x0043952e (a wheel under the water line): with cr_water the per-frame wheel kick is skipped to the splash
     (0x0043965e); without it the stock code runs (edx = [car+0x8a4], on at 0x00439534).
"""
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import racemod
import racesim
from unicorn import UC_PROT_ALL, UC_HOOK_CODE
from unicorn.x86_const import (UC_X86_REG_EAX, UC_X86_REG_EBP, UC_X86_REG_EBX, UC_X86_REG_EDI, UC_X86_REG_EDX,
                               UC_X86_REG_ESI, UC_X86_REG_ESP, UC_X86_REG_XMM0, UC_X86_REG_XMM1, UC_X86_REG_XMM4,
                               UC_X86_REG_XMM7)

NAMES = ["modsect", "hlsect", "drivetrain", "water"]
CAR, STUBS = 0x05800000, 0x05900000
OK = []


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


class Cave:
    def __init__(self, state=1, dll_loaded=1, has_fn=True):
        s = self.s = racesim.Sim(NAMES)
        mu = self.mu = s.mu
        mu.mem_map(STUBS, 0x10000, UC_PROT_ALL)
        mu.mem_map(CAR, 0x10000, UC_PROT_ALL)
        self.calls, self.loads = [], 0
        FN, LL, GPA = STUBS, STUBS + 0x100, STUBS + 0x200
        mu.mem_write(FN, b"\xc3")                      # cdecl: the caller pops the car
        mu.mem_write(LL, b"\xc2\x04\x00")
        mu.mem_write(GPA, b"\xc2\x08\x00")
        mu.mem_write(racemod.IAT_LOADLIBRARYA, struct.pack("<I", LL))
        mu.mem_write(racemod.IAT_GETPROCADDRESS, struct.pack("<I", GPA))
        mu.mem_write(racemod.DT_LOADED, struct.pack("<i", dll_loaded))
        mu.mem_write(racemod.WT_STATE, struct.pack("<i", state))
        if state == 1:
            mu.mem_write(racemod.WT_FN, struct.pack("<I", FN))
        mu.mem_write(CAR + 0x8A4, struct.pack("<I", 0xABCD1234))

        def hook(uc, a, size, u):
            esp = uc.reg_read(UC_X86_REG_ESP)
            if a == FN:
                self.calls.append(struct.unpack("<I", uc.mem_read(esp + 4, 4))[0])
                for r in (UC_X86_REG_XMM0, UC_X86_REG_XMM1, UC_X86_REG_XMM4, UC_X86_REG_XMM7):
                    uc.reg_write(r, 0xDEADBEEF_DEADBEEF_DEADBEEF_DEADBEEF)   # the DLL trashes SSE + eax/ecx/edx
                uc.reg_write(UC_X86_REG_EAX, 0x55555555)
            elif a == LL:
                self.loads += 1
                uc.reg_write(UC_X86_REG_EAX, 0x6F000000)
            elif a == GPA:
                name = bytes(uc.mem_read(struct.unpack("<I", uc.mem_read(esp + 8, 4))[0], 16)).split(b"\0")[0]
                uc.reg_write(UC_X86_REG_EAX, FN if (name == b"cr_water" and has_fn) else 0)
        mu.hook_add(UC_HOOK_CODE, hook, begin=FN, end=GPA)

    def run(self, start, ends):
        """run from `start` until one of `ends`: (where it stopped, GPRs kept, SSE kept)"""
        mu = self.mu
        esp = racesim.STACK + 0xF0000
        regs = {UC_X86_REG_EBX: 0x1111, UC_X86_REG_ESI: 0x2222, UC_X86_REG_EDI: CAR, UC_X86_REG_EBP: 0,
                UC_X86_REG_ESP: esp}
        for r, v in regs.items():
            mu.reg_write(r, v)
        sse = {UC_X86_REG_XMM0: 0x11, UC_X86_REG_XMM1: 0x22, UC_X86_REG_XMM4: 0, UC_X86_REG_XMM7: 0x77}
        for r, v in sse.items():
            mu.reg_write(r, v)
        stop = []

        def at(uc, a, size, u):
            if a in ends:
                stop.append(a)
                uc.emu_stop()
        h = mu.hook_add(UC_HOOK_CODE, at)
        mu.emu_start(start, 0xFFFFFFF0, count=200000)
        mu.hook_del(h)
        return (stop[0] if stop else None, all(mu.reg_read(r) == v for r, v in regs.items()),
                all(mu.reg_read(r) == v for r, v in sse.items()))


def main():
    HULL, AFTER, STOCK_HULL = 0x00439732, 0x00439A29, 0x0043973A
    KICK, SPLASH, STOCK_KICK = 0x0043952E, 0x0043965E, 0x00439534
    print("1. crdrive loaded: every car's hull goes to cr_water, the stock hull water + camera are skipped")
    c = Cave()
    where, gpr, sse = c.run(HULL, (AFTER, STOCK_HULL))
    check(f"cr_water asked once with the car {[hex(x) for x in c.calls]}, on at {where and hex(where)} "
          f"(after the stock water and its camera)", c.calls == [CAR] and where == AFTER)
    check("ebx esi edi ebp (= 0, the code after it relies on it) esp kept; every SSE register kept although the DLL "
          "trashed them", gpr and sse)
    print("2. the first frame: resolved through the real import table, once")
    c = Cave(state=0)
    w1 = c.run(HULL, (AFTER, STOCK_HULL))[0]
    w2 = c.run(HULL, (AFTER, STOCK_HULL))[0]
    st = struct.unpack("<i", c.mu.mem_read(racemod.WT_STATE, 4))[0]
    check(f"state {st}, one LoadLibrary ({c.loads}), asked both frames {len(c.calls)}",
          st == 1 and c.loads == 1 and c.calls == [CAR, CAR] and w1 == w2 == AFTER)
    print("3. without cr_water: the stock hull code, never a call")
    for label, kw in (("an old crdrive.dll without cr_water", dict(state=0, has_fn=False)),
                      ("the gearbox DLL failed to load", dict(state=0, dll_loaded=-1))):
        c = Cave(**kw)
        c.mu.mem_write(0x012D0DF4, struct.pack("<f", 80.0))
        where, gpr, _ = c.run(HULL, (AFTER, STOCK_HULL))
        x1 = struct.unpack("<f", struct.pack("<I", c.mu.reg_read(UC_X86_REG_XMM1) & 0xFFFFFFFF))[0]
        where2 = c.run(HULL, (AFTER, STOCK_HULL))[0]
        check(f"{label}: on at {where and hex(where)} with xmm1 = Max altitude {x1}, again next frame, "
              f"calls {c.calls}, loads {c.loads}",
              where == where2 == STOCK_HULL and x1 == 80.0 and c.calls == [] and gpr
              and c.loads == (1 if kw.get("dll_loaded", 1) == 1 else 0))
    print("4. a wheel under the water line")
    c = Cave()
    where, gpr, sse = c.run(KICK, (SPLASH, STOCK_KICK))
    check(f"with cr_water: the per-frame wheel kick skipped, on at the splash {where and hex(where)}, registers kept",
          where == SPLASH and gpr and sse and c.calls == [])
    c = Cave(state=-1)
    where, gpr, _ = c.run(KICK, (SPLASH, STOCK_KICK))
    edx = c.mu.reg_read(UC_X86_REG_EDX)
    check(f"without: the stock kick, edx = [car+0x8a4] {edx:#x}, on at {where and hex(where)}",
          where == STOCK_KICK and edx == 0xABCD1234 and gpr)
    print(f"\n{sum(OK)}/{len(OK)} checks passed")
    return 0 if all(OK) else 1


if __name__ == "__main__":
    sys.exit(main())
