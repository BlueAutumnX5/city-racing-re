r"""echocheck.py - racemod `echoes` (player 2026-11-08: real echoes of the engine sounds) executed in Unicorn on the full
build, a stub crdrive.dll standing in (the DLL side is echo.rs: cargo test + rust/echotest on real DirectSound).

  1. the audio frame door 0x0046e709: cr_echo_frame(CAudioManager) asked once, then the game's own `mov ecx,esi; call
     0x46e1e0` (ecx = the manager) and on at 0x0046e710; ebx/esi/edi/ebp/esp + every SSE register kept;
  2. the first frame: crdrive.dll, cr_echo_frame and cr_echo_pause resolved through the real import table, once;
  3. an old crdrive.dll without the exports / the gearbox DLL not loaded: never a call, the game's call still made;
  4. the pause door 0x0046c458: cr_echo_pause() asked, [ebx+0x4048] = 1, on at 0x0046c462; without the DLL: no call,
     the flag still set;
  5. engines heard to 100 m: the five engine sites read the new 100.0, the shared 50.0 and its other readers untouched;
     the game's own voice hand-out 0x0046d660 run on the build: a car 80 m away gets an engine voice, 101 m does not
     (stock: 50 m);
  6. the settings: on, strength 1.0.
"""
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import racemod
import racesim
from unicorn import UC_PROT_ALL, UC_HOOK_CODE
from unicorn.x86_const import (UC_X86_REG_EAX, UC_X86_REG_EBP, UC_X86_REG_EBX, UC_X86_REG_ECX, UC_X86_REG_EDI,
                               UC_X86_REG_EIP, UC_X86_REG_ESI, UC_X86_REG_ESP, UC_X86_REG_XMM0, UC_X86_REG_XMM1,
                               UC_X86_REG_XMM4, UC_X86_REG_XMM7)

NAMES = ["modsect", "hlsect", "drivetrain", "engineloop", "echoes"]
MGR = 0x026B70B8
STUBS = 0x05900000
MUSIC = 0x0046E1E0          # the call the frame door replays
OK = []


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


class Doors:
    def __init__(self, state=1, dll_loaded=1, has_fn=True):
        s = self.s = racesim.Sim(NAMES)
        mu = self.mu = s.mu
        mu.mem_map(STUBS, 0x10000, UC_PROT_ALL)
        self.frames, self.pauses, self.music, self.loads, self.asked = [], 0, [], 0, []
        FN, FN2, LL, GPA = STUBS, STUBS + 0x80, STUBS + 0x100, STUBS + 0x200
        mu.mem_write(FN, b"\xc3")                      # cdecl: the caller pops the manager
        mu.mem_write(FN2, b"\xc3")
        mu.mem_write(LL, b"\xc2\x04\x00")
        mu.mem_write(GPA, b"\xc2\x08\x00")
        mu.mem_write(racemod.IAT_LOADLIBRARYA, struct.pack("<I", LL))
        mu.mem_write(racemod.IAT_GETPROCADDRESS, struct.pack("<I", GPA))
        mu.mem_write(racemod.DT_LOADED, struct.pack("<i", dll_loaded))
        mu.mem_write(racemod.EC_STATE, struct.pack("<i", state))
        if state == 1:
            mu.mem_write(racemod.EC_FN, struct.pack("<I", FN))
            mu.mem_write(racemod.EC_FN2, struct.pack("<I", FN2))

        def trash(uc):
            for r in (UC_X86_REG_XMM0, UC_X86_REG_XMM1, UC_X86_REG_XMM4, UC_X86_REG_XMM7):
                uc.reg_write(r, 0xDEADBEEF_DEADBEEF_DEADBEEF_DEADBEEF)   # the DLL trashes SSE + eax/ecx/edx
            uc.reg_write(UC_X86_REG_EAX, 0x55555555)
            uc.reg_write(UC_X86_REG_ECX, 0x66666666)

        def hook(uc, a, size, u):
            esp = uc.reg_read(UC_X86_REG_ESP)
            if a == FN:
                self.frames.append(struct.unpack("<I", uc.mem_read(esp + 4, 4))[0])
                trash(uc)
            elif a == FN2:
                self.pauses += 1
                trash(uc)
            elif a == LL:
                self.loads += 1
                uc.reg_write(UC_X86_REG_EAX, 0x6F000000)
            elif a == GPA:
                name = bytes(uc.mem_read(struct.unpack("<I", uc.mem_read(esp + 8, 4))[0], 20)).split(b"\0")[0]
                self.asked.append(name)
                fn = {b"cr_echo_frame": FN, b"cr_echo_pause": FN2}.get(name, 0)
                uc.reg_write(UC_X86_REG_EAX, fn if has_fn else 0)
        mu.hook_add(UC_HOOK_CODE, hook, begin=FN, end=GPA)

        def music(uc, a, size, u):
            # the game's own next call: note ecx, return to the caller
            self.music.append(uc.reg_read(UC_X86_REG_ECX))
            esp = uc.reg_read(UC_X86_REG_ESP)
            uc.reg_write(UC_X86_REG_EIP, struct.unpack("<I", uc.mem_read(esp, 4))[0])
            uc.reg_write(UC_X86_REG_ESP, esp + 4)
        mu.hook_add(UC_HOOK_CODE, music, begin=MUSIC, end=MUSIC)

    def run(self, start, ends, regs):
        """run from `start` until one of `ends`: (where it stopped, GPRs kept, SSE kept)"""
        mu = self.mu
        esp = racesim.STACK + 0xF0000
        regs = {**regs, UC_X86_REG_ESP: esp}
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
    FRAME, AFTER = 0x0046E709, 0x0046E710
    PAUSE, P_AFTER = 0x0046C458, 0x0046C462
    fregs = {UC_X86_REG_EBX: 0x1111, UC_X86_REG_ESI: MGR, UC_X86_REG_EDI: 0x3333, UC_X86_REG_EBP: 0x4444}
    print("1. the audio frame: the echoes, then the game's own call")
    d = Doors()
    where, gpr, sse = d.run(FRAME, (AFTER,), fregs)
    check(f"cr_echo_frame asked once with the manager {[hex(x) for x in d.frames]}, the game's call made with ecx = "
          f"{[hex(x) for x in d.music]}, on at {where and hex(where)}",
          d.frames == [MGR] and d.music == [MGR] and where == AFTER)
    check("ebx esi edi ebp esp kept; every SSE register kept although the DLL trashed them", gpr and sse)
    print("2. the first frame: resolved through the real import table, once")
    d = Doors(state=0)
    w1 = d.run(FRAME, (AFTER,), fregs)[0]
    w2 = d.run(FRAME, (AFTER,), fregs)[0]
    st = struct.unpack("<i", d.mu.mem_read(racemod.EC_STATE, 4))[0]
    check(f"state {st}, one LoadLibrary ({d.loads}), asked for {d.asked}, echoes both frames ({len(d.frames)}), the "
          f"game's call both frames ({len(d.music)})",
          st == 1 and d.loads == 1 and d.asked == [b"cr_echo_frame", b"cr_echo_pause"] and len(d.frames) == 2
          and len(d.music) == 2 and w1 == w2 == AFTER)
    print("3. no echoes in the DLL: never a call, the game's own call still made")
    for label, kw in (("an old crdrive.dll without the exports", dict(state=0, has_fn=False)),
                      ("the gearbox DLL failed to load", dict(state=0, dll_loaded=-1))):
        d = Doors(**kw)
        where, gpr, _ = d.run(FRAME, (AFTER,), fregs)
        where2 = d.run(FRAME, (AFTER,), fregs)[0]
        st = struct.unpack("<i", d.mu.mem_read(racemod.EC_STATE, 4))[0]
        check(f"{label}: state {st}, calls {d.frames}, game's call {len(d.music)}x, on at {where and hex(where)}",
              where == where2 == AFTER and d.frames == [] and len(d.music) == 2 and st == -1 and gpr)
    print("4. pausing the sounds")
    pregs = {UC_X86_REG_EBX: MGR, UC_X86_REG_ESI: 0x2222, UC_X86_REG_EDI: 0x3333, UC_X86_REG_EBP: 0x4444}
    d = Doors()
    d.mu.mem_write(MGR + 0x4048, struct.pack("<I", 0))
    where, gpr, sse = d.run(PAUSE, (P_AFTER,), pregs)
    flag = struct.unpack("<I", d.mu.mem_read(MGR + 0x4048, 4))[0]
    check(f"cr_echo_pause asked ({d.pauses}), paused flag {flag}, on at {where and hex(where)}, registers kept",
          d.pauses == 1 and flag == 1 and where == P_AFTER and gpr and sse)
    d = Doors(state=0)
    d.mu.mem_write(MGR + 0x4048, struct.pack("<I", 0))
    where, gpr, _ = d.run(PAUSE, (P_AFTER,), pregs)
    flag = struct.unpack("<I", d.mu.mem_read(MGR + 0x4048, 4))[0]
    check(f"before the DLL was ever asked: no call ({d.pauses}), flag {flag}, on at {where and hex(where)}",
          d.pauses == 0 and flag == 1 and where == P_AFTER and gpr)
    print("5. engines heard to 100 m")
    d = Doors()
    mu = d.mu
    rd = lambda a, n: bytes(mu.mem_read(a, n))
    rng = struct.unpack("<f", rd(racemod.EC_RANGE, 4))[0]
    reads = [struct.unpack("<I", rd(a + off, 4))[0] for a, off, _ in racemod.EC_RANGE_SITES]
    check(f"the five engine sites read {[hex(x) for x in reads]} = {rng} m", all(x == racemod.EC_RANGE for x in reads)
          and rng == 100.0)
    shared = struct.unpack("<f", rd(0x00568F58, 4))[0]
    others = [a for a in (0x0046CD8D, 0x0046CDE6, 0x0046CE4E, 0x0046CEA4, 0x0046D02F)
              if struct.unpack("<I", rd(a + (4 if rd(a, 1) == b"\xf3" else 3), 4))[0] == 0x00568F58]
    check(f"the shared 50.0 stays ({shared}), other sounds still read it ({len(others)} of 5 sampled)",
          shared == 50.0 and len(others) == 5)
    # the game's own voice hand-out on the build
    mu.mem_write(0x012D041C, struct.pack("<I", 1))      # sound on
    car = 0x05A00000
    mu.mem_map(car, 0x10000, UC_PROT_ALL)
    got = {}
    for dist in (30.0, 80.0, 99.0, 101.0):
        for k in range(10):
            mu.mem_write(MGR + 0x4204 + 8 * k, struct.pack("<II", 0x0A000000 + k, 0))
        mu.mem_write(car + 0xA24, struct.pack("<f", dist))
        esp = racesim.STACK + 0xF0000
        mu.mem_write(esp, struct.pack("<III", 0x0BADF00D, 0, car))     # return, engine 0, the car
        mu.reg_write(UC_X86_REG_ESP, esp)
        mu.reg_write(UC_X86_REG_ECX, MGR)
        stop = []

        def ret(uc, a, size, u):
            if a == 0x0BADF00D:
                stop.append(uc.reg_read(UC_X86_REG_EAX))
                uc.emu_stop()
        mu.mem_map(0x0BAD0000, 0x10000, UC_PROT_ALL) if dist == 30.0 else None
        mu.mem_write(0x0BADF00D, b"\x90")
        h = mu.hook_add(UC_HOOK_CODE, ret)
        mu.emu_start(0x0046D660, 0xFFFFFFF0, count=10000)
        mu.hook_del(h)
        got[dist] = stop[0] if stop else None
    check(f"the game's voice hand-out 0x0046d660: 30 m -> {got[30.0]:#x}, 80 m -> {got[80.0]:#x}, 99 m -> "
          f"{got[99.0]:#x}, 101 m -> {got[101.0]:#x} (stock gave nothing past 50 m)",
          got[30.0] == got[80.0] == got[99.0] == 0x0A000000 and got[101.0] == 0)
    # the same hand-out on a build WITHOUT echoes: 50 m as the game shipped
    st = racesim.Sim(["modsect", "hlsect", "drivetrain", "engineloop"]).mu
    st.mem_write(0x012D041C, struct.pack("<I", 1))
    st.mem_map(car, 0x10000, UC_PROT_ALL)
    st.mem_map(0x0BAD0000, 0x10000, UC_PROT_ALL)
    st.mem_write(0x0BADF00D, b"\x90")
    stock = {}
    for dist in (30.0, 80.0):
        for k in range(10):
            st.mem_write(MGR + 0x4204 + 8 * k, struct.pack("<II", 0x0A000000 + k, 0))
        st.mem_write(car + 0xA24, struct.pack("<f", dist))
        esp = racesim.STACK + 0xF0000
        st.mem_write(esp, struct.pack("<III", 0x0BADF00D, 0, car))
        st.reg_write(UC_X86_REG_ESP, esp)
        st.reg_write(UC_X86_REG_ECX, MGR)
        out = []

        def ret2(uc, a, size, u):
            if a == 0x0BADF00D:
                out.append(uc.reg_read(UC_X86_REG_EAX))
                uc.emu_stop()
        h = st.hook_add(UC_HOOK_CODE, ret2)
        st.emu_start(0x0046D660, 0xFFFFFFF0, count=10000)
        st.hook_del(h)
        stock[dist] = out[0] if out else None
    check(f"the same on a build without echoes: 30 m -> {stock[30.0]:#x}, 80 m -> {stock[80.0]:#x}",
          stock[30.0] == 0x0A000000 and stock[80.0] == 0)
    print("6. settings")
    on = struct.unpack("<I", rd(racemod.DT_SETTINGS + 32, 4))[0]
    k = struct.unpack("<f", rd(racemod.DT_SETTINGS + 36, 4))[0]
    check(f"echoes on = {on}, strength {k} (100 %)", on == 1 and k == racemod.ECHO_PCT / 100.0)
    print(f"\n{sum(OK)}/{len(OK)} checks passed")
    return 0 if all(OK) else 1


if __name__ == "__main__":
    sys.exit(main())
