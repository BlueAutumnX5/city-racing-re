r"""smartracerscheck.py - racemod `smartracers` executed in Unicorn on the built exe: the door at 0x0043f217 in the racer
brain (state 3) with a stub cr_racer standing in for crdrive.dll (the decisions are racer.rs, cargo test: traffic_tests
racer_*). 2026-11-14 evening.

  1. a RACER ([esi+0xc8c] == 1), both modes: cr_racer(car, the manager's list, its count, mode) asked once, then on at
     0x0043f21d with the flags of `cmp [esi+0x7f98], ebp` (handbrake 0 -> ZF set, 1 -> ZF clear: the jne after it
     goes the shipped way), ebx / esi / edi / ebp / esp kept, xmm0 = 0 (the code after it stores it as 0.0)
  2. the player / police / traffic: never the DLL, the same flags
  3. the first frame: cr_racer resolved through the real import table, once
  4. no crdrive.dll / an old one without cr_racer: never a call, the shipped compare every frame
  5. the door sits after the reflector cookie and before the section's end marker; the cookie is unchanged
"""
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import racemod
import racesim
from unicorn import UC_PROT_ALL, UC_HOOK_CODE
from unicorn.x86_const import (UC_X86_REG_EAX, UC_X86_REG_EBP, UC_X86_REG_EBX, UC_X86_REG_EDI, UC_X86_REG_EFLAGS,
                               UC_X86_REG_ESI, UC_X86_REG_ESP, UC_X86_REG_XMM0)

NAMES = ["modsect", "hlsect", "drivetrain", "smartracers"]
CAR, STUBS = 0x05800000, 0x05900000
DOOR, AFTER = 0x0043F217, 0x0043F21D
OK = []


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


class Door:
    def __init__(self, mode=2, state=1, dll_loaded=1, has_fn=True, role=1, handbrake=0):
        racemod.set_racer_mode(mode)
        s = self.s = racesim.Sim(NAMES)
        mu = self.mu = s.mu
        mu.mem_map(STUBS, 0x10000, UC_PROT_ALL)
        mu.mem_map(CAR, 0x10000, UC_PROT_ALL)
        self.calls, self.loads, self.names = [], 0, []
        FN, LL, GPA = STUBS, STUBS + 0x100, STUBS + 0x200
        mu.mem_write(FN, b"\xc3")                      # cdecl: the caller pops (car, list, count, mode)
        mu.mem_write(LL, b"\xc2\x04\x00")
        mu.mem_write(GPA, b"\xc2\x08\x00")
        mu.mem_write(racemod.IAT_LOADLIBRARYA, struct.pack("<I", LL))
        mu.mem_write(racemod.IAT_GETPROCADDRESS, struct.pack("<I", GPA))
        mu.mem_write(racemod.DT_LOADED, struct.pack("<i", dll_loaded))
        mu.mem_write(racemod.RC_STATE, struct.pack("<i", state))
        if state == 1:
            mu.mem_write(racemod.RC_FN, struct.pack("<I", FN))
        mu.mem_write(CAR + 0xC8C, struct.pack("<I", role))
        mu.mem_write(CAR + 0x7F98, struct.pack("<I", handbrake))
        mu.mem_write(racemod.TRAFFIC_MGR + 0x128, struct.pack("<I", 23))

        def hook(uc, a, size, u):
            esp = uc.reg_read(UC_X86_REG_ESP)
            if a == FN:
                self.calls.append(struct.unpack("<4I", uc.mem_read(esp + 4, 16)))
                # the DLL may trash the scratch registers and SSE: do it
                uc.reg_write(UC_X86_REG_EAX, 0xDEAD)
                uc.reg_write(UC_X86_REG_XMM0, 0x3F800000)
            elif a == LL:
                self.loads += 1
                uc.reg_write(UC_X86_REG_EAX, 0x6F000000)
            elif a == GPA:
                name = bytes(uc.mem_read(struct.unpack("<I", uc.mem_read(esp + 8, 4))[0], 16)).split(b"\0")[0]
                self.names.append(name)
                uc.reg_write(UC_X86_REG_EAX, FN if (name == b"cr_racer" and has_fn) else 0)
        mu.hook_add(UC_HOOK_CODE, hook, begin=FN, end=GPA)

    def run(self):
        mu = self.mu
        esp = racesim.STACK + 0xF0000
        regs = {UC_X86_REG_EBX: 0x1111, UC_X86_REG_ESI: CAR, UC_X86_REG_EDI: 0x3333, UC_X86_REG_EBP: 0,
                UC_X86_REG_ESP: esp}
        for r, v in regs.items():
            mu.reg_write(r, v)
        mu.reg_write(UC_X86_REG_XMM0, 0)
        stop = []

        def at(uc, a, size, u):
            if a == AFTER:
                stop.append(a)
                uc.emu_stop()
        h = mu.hook_add(UC_HOOK_CODE, at)
        mu.emu_start(DOOR, 0xFFFFFFF0, count=200000)
        mu.hook_del(h)
        zf = bool(mu.reg_read(UC_X86_REG_EFLAGS) & 0x40)
        return (stop[0] if stop else None, all(mu.reg_read(r) == v for r, v in regs.items()), zf,
                mu.reg_read(UC_X86_REG_XMM0) == 0)


def main():
    list_ = racemod.TRAFFIC_MGR + 0x28
    print("1. a racer: cr_racer decides, then the shipped compare")
    for mode in (1, 2):
        for hb in (0, 1):
            d = Door(mode=mode, handbrake=hb)
            where, kept, zf, x0 = d.run()
            check(f"mode {mode} ({racemod.RACER_MODE_NAMES[mode]}), handbrake {hb}: cr_racer"
                  f"{[tuple(hex(x) for x in c) for c in d.calls]}, on at {where and hex(where)}, ZF {zf} "
                  f"(want {hb == 0}), xmm0 = 0 {x0}, ebx esi edi ebp esp kept {kept}",
                  d.calls == [(CAR, list_, 23, mode)] and where == AFTER and zf == (hb == 0) and x0 and kept)
    print("2. the player, police, traffic: never the DLL")
    for role in (0, 2, 3):
        d = Door(role=role, handbrake=1)
        where, kept, zf, x0 = d.run()
        check(f"role {role}: DLL calls {d.calls}, on at {where and hex(where)}, ZF {zf} (want False), kept {kept}",
              d.calls == [] and where == AFTER and zf is False and x0 and kept)
    print("3. the first frame: resolved once")
    d = Door(state=0)
    w1 = d.run()[0]
    w2 = d.run()[0]
    st = struct.unpack("<i", d.mu.mem_read(racemod.RC_STATE, 4))[0]
    check(f"state {st}, LoadLibrary {d.loads}x, names {d.names}, asked both frames {len(d.calls)}",
          st == 1 and d.loads == 1 and d.names == [b"cr_racer"] and len(d.calls) == 2 and w1 == w2 == AFTER)
    print("4. no cr_racer: the shipped compare every frame")
    for label, kw in (("an old crdrive.dll without cr_racer", dict(state=0, has_fn=False)),
                      ("the gearbox DLL failed to load", dict(state=0, dll_loaded=-1))):
        d = Door(**kw)
        w1, kept, zf, x0 = d.run()
        w2 = d.run()[0]
        check(f"{label}: on at {w1 and hex(w1)} twice, ZF {zf}, DLL calls {d.calls}, loads {d.loads}",
              w1 == w2 == AFTER and zf and d.calls == [] and kept and x0
              and d.loads == (1 if kw.get("dll_loaded", 1) == 1 else 0))
    print("5. where the door sits")
    dds = racemod._hl_cookie()
    p = racemod.PATCHES["smartracers"]
    end = p[1][0] + len(p[1][2])
    check(f"cookie {racemod.HL_DDS:#x} + {len(dds):,} = {racemod.HL_DDS + len(dds):#x} <= door {racemod.RC_CAVE:#x}, "
          f"door ends {end:#x} <= end marker {racemod.RC_END:#x}",
          racemod.HL_DDS + len(dds) <= racemod.RC_CAVE and end <= racemod.RC_END)
    racemod.set_racer_mode(racemod._saved("racer_mode", racemod.RACER_MODE_DEFAULT))
    print(f"\n{sum(OK)}/{len(OK)} checks passed")
    return 0 if all(OK) else 1


if __name__ == "__main__":
    sys.exit(main())
