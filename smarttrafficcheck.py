r"""smarttrafficcheck.py - racemod `smarttraffic` executed in Unicorn on the built exe: the door at 0x0043cc08 (state 2,
the traffic brain) with a stub cr_traffic standing in for crdrive.dll (the decisions themselves are traffic.rs,
cargo test: traffic_tests - standoff, 4-way, queue, racers, poles, pile, cost).

  1. a TRAFFIC car ([esi+0xc8c] == 3): cr_traffic(car, the manager's list, its count) asked once; its answer
     2 -> the stuck timer [esi+0x1eb0] zeroed, on at 0x0043cc6b (no honk, no stock check)
     1 -> on at 0x0043cd43 (the stock "something ahead" path: it zeroes the timer and honks if slow)
     0 -> the stock call 0x00434170(0) runs and the code goes on at 0x0043cc11 with its answer
     ebx / esi / edi / ebp / esp kept (the DLL may trash eax / ecx / edx / SSE: so does the stock call)
  2. racers / police / the player: the stock call, never the DLL
  3. the first frame: cr_traffic resolved through the real import table, once
  4. no crdrive.dll / an old one without cr_traffic: the stock call every frame, never a call
"""
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import racemod
import racesim
from unicorn import UC_PROT_ALL, UC_HOOK_CODE
from unicorn.x86_const import (UC_X86_REG_EAX, UC_X86_REG_EBP, UC_X86_REG_EBX, UC_X86_REG_EDI, UC_X86_REG_EIP,
                               UC_X86_REG_ESI, UC_X86_REG_ESP)

NAMES = ["modsect", "hlsect", "drivetrain", "smarttraffic"]
CAR, STUBS = 0x05800000, 0x05900000
DOOR, AFTER_CALL, HONK_PATH, SILENT_ON, STOCK_FN = 0x0043CC08, 0x0043CC11, 0x0043CD43, 0x0043CC6B, 0x00434170
OK = []


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


class Door:
    def __init__(self, answer=2, state=1, dll_loaded=1, has_fn=True, role=3):
        s = self.s = racesim.Sim(NAMES)
        mu = self.mu = s.mu
        mu.mem_map(STUBS, 0x10000, UC_PROT_ALL)
        mu.mem_map(CAR, 0x10000, UC_PROT_ALL)
        self.calls, self.loads, self.names, self.stock = [], 0, [], 0
        FN, LL, GPA = STUBS, STUBS + 0x100, STUBS + 0x200
        mu.mem_write(FN, b"\xc3")                      # cdecl: the caller pops (car, list, count)
        mu.mem_write(LL, b"\xc2\x04\x00")
        mu.mem_write(GPA, b"\xc2\x08\x00")
        mu.mem_write(racemod.IAT_LOADLIBRARYA, struct.pack("<I", LL))
        mu.mem_write(racemod.IAT_GETPROCADDRESS, struct.pack("<I", GPA))
        mu.mem_write(racemod.DT_LOADED, struct.pack("<i", dll_loaded))
        mu.mem_write(racemod.ST_STATE, struct.pack("<i", state))
        if state == 1:
            mu.mem_write(racemod.ST_FN, struct.pack("<I", FN))
        mu.mem_write(CAR + 0xC8C, struct.pack("<I", role))
        mu.mem_write(CAR + 0x1EB0, struct.pack("<f", 0.75))           # a running stuck timer
        mu.mem_write(racemod.TRAFFIC_MGR + 0x128, struct.pack("<I", 37))

        def hook(uc, a, size, u):
            esp = uc.reg_read(UC_X86_REG_ESP)
            if a == FN:
                self.calls.append(struct.unpack("<3I", uc.mem_read(esp + 4, 12)))
                uc.reg_write(UC_X86_REG_EAX, answer)
            elif a == LL:
                self.loads += 1
                uc.reg_write(UC_X86_REG_EAX, 0x6F000000)
            elif a == GPA:
                name = bytes(uc.mem_read(struct.unpack("<I", uc.mem_read(esp + 8, 4))[0], 16)).split(b"\0")[0]
                self.names.append(name)
                uc.reg_write(UC_X86_REG_EAX, FN if (name == b"cr_traffic" and has_fn) else 0)
        mu.hook_add(UC_HOOK_CODE, hook, begin=FN, end=GPA)

        def stock(uc, a, size, u):
            # the stock check (thiscall, one argument, ret 4): its answer 0x77
            esp = uc.reg_read(UC_X86_REG_ESP)
            ret, arg = struct.unpack("<II", uc.mem_read(esp, 8))
            self.stock += 1
            self.stock_arg = arg
            uc.reg_write(UC_X86_REG_EAX, 0x77)
            uc.reg_write(UC_X86_REG_ESP, esp + 8)
            uc.reg_write(UC_X86_REG_EIP, ret)
        mu.hook_add(UC_HOOK_CODE, stock, begin=STOCK_FN, end=STOCK_FN)

    def run(self):
        mu = self.mu
        esp = racesim.STACK + 0xF0000
        regs = {UC_X86_REG_EBX: 0x1111, UC_X86_REG_ESI: CAR, UC_X86_REG_EDI: 0x3333, UC_X86_REG_EBP: 0x4444,
                UC_X86_REG_ESP: esp}
        for r, v in regs.items():
            mu.reg_write(r, v)
        stop = []

        def at(uc, a, size, u):
            if a in (AFTER_CALL, HONK_PATH, SILENT_ON):
                stop.append(a)
                uc.emu_stop()
        h = mu.hook_add(UC_HOOK_CODE, at)
        mu.emu_start(DOOR, 0xFFFFFFF0, count=200000)
        mu.hook_del(h)
        timer = struct.unpack("<f", mu.mem_read(CAR + 0x1EB0, 4))[0]
        return (stop[0] if stop else None, all(mu.reg_read(r) == v for r, v in regs.items()), timer,
                mu.reg_read(UC_X86_REG_EAX))


def main():
    list_ = racemod.TRAFFIC_MGR + 0x28
    print("1. a traffic car: cr_traffic decides")
    for answer, want, label in ((2, SILENT_ON, "2 = handled: timer zeroed, no honk"),
                                (1, HONK_PATH, "1 = something ahead: the stock honk path"),
                                (0, AFTER_CALL, "0 = the stock check runs")):
        d = Door(answer=answer)
        where, kept, timer, eax = d.run()
        args_ok = d.calls == [(CAR, list_, 37)]
        extra = ""
        ok = where == want and kept and args_ok
        if answer == 2:
            ok = ok and timer == 0.0 and d.stock == 0
            extra = f", timer {timer}"
        elif answer == 1:
            ok = ok and d.stock == 0
        else:
            ok = ok and d.stock == 1 and d.stock_arg == 0 and eax == 0x77
            extra = f", stock check asked once with 0, its answer {eax:#x} carried on"
        check(f"{label}: cr_traffic{[tuple(hex(x) for x in c) for c in d.calls]}, on at {where and hex(where)}"
              f"{extra}, ebx esi edi ebp esp kept {kept}", ok)
    print("2. racers, police, the player: never the DLL")
    for role in (0, 1, 2):
        d = Door(role=role)
        where, kept, _, eax = d.run()
        check(f"role {role}: stock check {d.stock}x, DLL calls {d.calls}, on at {where and hex(where)} with {eax:#x}",
              d.calls == [] and d.stock == 1 and where == AFTER_CALL and eax == 0x77 and kept)
    print("3. the first frame: resolved once")
    d = Door(state=0)
    w1 = d.run()[0]
    w2 = d.run()[0]
    st = struct.unpack("<i", d.mu.mem_read(racemod.ST_STATE, 4))[0]
    check(f"state {st}, LoadLibrary {d.loads}x, names {d.names}, asked both frames {len(d.calls)}",
          st == 1 and d.loads == 1 and d.names == [b"cr_traffic"] and len(d.calls) == 2 and w1 == w2 == SILENT_ON)
    print("4. no cr_traffic: the stock check every frame")
    for label, kw in (("an old crdrive.dll without cr_traffic", dict(state=0, has_fn=False)),
                      ("the gearbox DLL failed to load", dict(state=0, dll_loaded=-1))):
        d = Door(**kw)
        w1, kept, _, eax = d.run()
        w2 = d.run()[0]
        check(f"{label}: on at {w1 and hex(w1)} with {eax:#x} twice, DLL calls {d.calls}, stock {d.stock}x, "
              f"loads {d.loads}",
              w1 == w2 == AFTER_CALL and eax == 0x77 and d.calls == [] and d.stock == 2 and kept
              and d.loads == (1 if kw.get("dll_loaded", 1) == 1 else 0))
    print(f"\n{sum(OK)}/{len(OK)} checks passed")
    return 0 if all(OK) else 1


if __name__ == "__main__":
    sys.exit(main())
