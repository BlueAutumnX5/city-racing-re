r"""blinkcheck.py - racemod `blinkers` (Milestone 3 #9 turn signals) executed in Unicorn on the full build.

1. the brightness cave 0x004145ec (inside the glow-sprite draw 0x00414080, after its colour loop): with the
   door's flag on, the amber lamps IN the mask get colour x BLINK_FLASH on all 4 vertices, the others x
   BLINK_IDLE (each channel capped at 255, alpha kept); flag off (every other glow set: headlights, tail lamps,
   coronas) = untouched; eax / ecx = what the stock bytes load, ebx / edi / ebp / esp / xmm0..2 kept.
2. the door 0x004155bd: first call resolves cr_lamps through the REAL LoadLibraryA / GetProcAddress IAT
   (stubbed), calls it with the DirectLights object, keeps the mask, raises the flag only around the amber
   set's draw (0x00414080 with ecx = obj + 0xdc), returns to 0x004155c8 with the registers the stock code
   leaves; xmm0..7 survive a DLL that trashes them. Fallbacks: drivetrain DLL not loaded / no cr_lamps in it
   (an old crdrive.dll) -> the stock draw, flag never raised.
The decision itself is lamps.rs (cargo test: == blinksim.py on 509 real-route steps).
"""
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import racemod
import racesim
from unicorn import UC_PROT_ALL, UC_HOOK_CODE
from unicorn.x86_const import (UC_X86_REG_EAX, UC_X86_REG_EBX, UC_X86_REG_ECX, UC_X86_REG_EDI, UC_X86_REG_EDX,
                               UC_X86_REG_EBP, UC_X86_REG_EIP, UC_X86_REG_ESI, UC_X86_REG_ESP, UC_X86_REG_XMM0,
                               UC_X86_REG_XMM1, UC_X86_REG_XMM2, UC_X86_REG_XMM3, UC_X86_REG_XMM4, UC_X86_REG_XMM5,
                               UC_X86_REG_XMM6, UC_X86_REG_XMM7)

NAMES = ["modsect", "hlsect", "drivetrain", "blinkers", "revlights"]
SET, VB, OBJ, STUBS, DONE = 0x05800000, 0x05900000, 0x05A00000, 0x05B00000, 0x0BADF00D
OK = []
XMMS = (UC_X86_REG_XMM0, UC_X86_REG_XMM1, UC_X86_REG_XMM2, UC_X86_REG_XMM3, UC_X86_REG_XMM4, UC_X86_REG_XMM5,
        UC_X86_REG_XMM6, UC_X86_REG_XMM7)


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


def sim():
    s = racesim.Sim(NAMES)
    for a in (SET, VB, OBJ, STUBS):
        s.mu.mem_map(a, 0x10000, UC_PROT_ALL)
    s.mu.mem_map(DONE & ~0xFFF, 0x1000, UC_PROT_ALL)
    return s


def scale(c, f):
    """the cave's colour: each of B, G, R x round(f x 256) / 256, floored, capped at 255; alpha kept"""
    k = round(f * 256)
    out = c & 0xFF000000
    for sh in (0, 8, 16):
        out |= min(255, ((c >> sh) & 0xFF) * k >> 8) << sh
    return out


def colour_cave(n, mask, flag, colour=0xFF96320A):
    s = sim()
    mu = s.mu
    mu.mem_write(SET + 8, struct.pack("<I", n))
    mu.mem_write(SET + 0x3C, struct.pack("<I", VB))
    mu.mem_write(SET + 0x40, struct.pack("<I", 0x1234ABCD))
    for j in range(n):
        for v in range(4):
            mu.mem_write(VB + j * 0xC0 + v * 0x30, bytes(range(v, v + 0x30)))
            mu.mem_write(VB + j * 0xC0 + v * 0x30 + 0xC, struct.pack("<I", colour))
    mu.mem_write(racemod.BLINK_MASK, struct.pack("<I", mask))
    mu.mem_write(racemod.BLINK_FLAG, struct.pack("<I", flag))
    esp = racesim.STACK + 0xF0000
    regs = {UC_X86_REG_ESI: SET, UC_X86_REG_EBX: 0x1111, UC_X86_REG_EDI: 0x2222, UC_X86_REG_EBP: 0x3333,
            UC_X86_REG_ESP: esp}
    for r, v in regs.items():
        mu.reg_write(r, v)
    xin = {r: 0x0123456789ABCDEF0FEDCBA987654321 + i for i, r in enumerate(XMMS[:3])}
    for r, v in xin.items():
        mu.reg_write(r, v)
    mu.emu_start(0x004145EC, 0x004145F2, count=10000)
    got = [[struct.unpack("<I", mu.mem_read(VB + j * 0xC0 + v * 0x30 + 0xC, 4))[0] for v in range(4)]
           for j in range(n)]
    rest = all(bytes(mu.mem_read(VB + j * 0xC0 + v * 0x30, 0xC)) == bytes(range(v, v + 0xC)) and
               bytes(mu.mem_read(VB + j * 0xC0 + v * 0x30 + 0x10, 0x20)) == bytes(range(v + 0x10, v + 0x30))
               for j in range(n) for v in range(4))
    kept = all(mu.reg_read(r) == v for r, v in regs.items() if r != UC_X86_REG_ESI) and \
        mu.reg_read(UC_X86_REG_EAX) == n and mu.reg_read(UC_X86_REG_ECX) == 0x1234ABCD and         all(mu.reg_read(r) == v for r, v in xin.items())
    return got, rest, kept


CAR, MODEL, PTS, TAILPTS = STUBS + 0x2000, STUBS + 0x4000, STUBS + 0x6000, 0x12345678


def door(state, dll_loaded=1, has_fn=True, mask=0b0110, rev_on=None, night=0.0, pts=PTS):
    s = sim()
    mu = s.mu
    mu.mem_write(OBJ, struct.pack("<I", CAR))
    mu.mem_write(CAR + 0x8A4, struct.pack("<I", MODEL))
    mu.mem_write(MODEL + 0x3D8, struct.pack("<I", TAILPTS))
    mu.mem_write(racemod.REV_PTS, struct.pack("<I", pts))
    if rev_on is not None:
        mu.mem_write(racemod.REV_ON, struct.pack("<I", rev_on))
    mu.mem_write(0x0264832C, struct.pack("<f", night))
    mu.mem_write(OBJ + 0xB0, struct.pack("<4f", 0.6, 0.0, 0.0, 0.8))     # the red tail colour 0x00415260 left
    calls = {"lamps": [], "draw": [], "loadlib": 0, "gpa": []}
    # stubs: cr_lamps (cdecl, trashes eax/ecx/edx + xmm0..7), LoadLibraryA / GetProcAddress (stdcall)
    LAMPS, LL, GPA = STUBS, STUBS + 0x100, STUBS + 0x200
    mu.mem_write(LAMPS, b"\xc3")
    mu.mem_write(LL, b"\xc2\x04\x00")
    mu.mem_write(GPA, b"\xc2\x08\x00")
    mu.mem_write(racemod.IAT_LOADLIBRARYA, struct.pack("<I", LL))
    mu.mem_write(racemod.IAT_GETPROCADDRESS, struct.pack("<I", GPA))
    mu.mem_write(racemod.DT_LOADED, struct.pack("<i", dll_loaded))
    mu.mem_write(racemod.BLINK_STATE, struct.pack("<i", state))
    if state == 1:
        mu.mem_write(racemod.BLINK_FN, struct.pack("<I", LAMPS))

    def hook(uc, a, size, u):
        esp = uc.reg_read(UC_X86_REG_ESP)
        if a == LAMPS:
            calls["lamps"].append(struct.unpack("<I", uc.mem_read(esp + 4, 4))[0])
            for r in (UC_X86_REG_ECX, UC_X86_REG_EDX):
                uc.reg_write(r, 0xDEAD)
            for r in XMMS:
                uc.reg_write(r, 0xFFFFFFFF)
            uc.reg_write(UC_X86_REG_EAX, mask)
        elif a == LL:
            calls["loadlib"] += 1
            name = bytes(uc.mem_read(struct.unpack("<I", uc.mem_read(esp + 4, 4))[0], 16)).split(b"\0")[0]
            uc.reg_write(UC_X86_REG_EAX, 0x6F000000 if name == b"crdrive.dll" else 0)
        elif a == GPA:
            name = bytes(uc.mem_read(struct.unpack("<I", uc.mem_read(esp + 8, 4))[0], 16)).split(b"\0")[0]
            calls["gpa"].append(name)
            uc.reg_write(UC_X86_REG_EAX, LAMPS if (name == b"cr_lamps" and has_fn) else 0)
        elif a == 0x00414080:
            flag = struct.unpack("<I", uc.mem_read(racemod.BLINK_FLAG, 4))[0]
            ecx = uc.reg_read(UC_X86_REG_ECX)
            calls["draw"].append((ecx, flag, uc.reg_read(UC_X86_REG_XMM5) & 0xFFFFFFFF))
            calls.setdefault("colour", []).append(tuple(round(v, 4) for v in
                                                        struct.unpack("<4f", uc.mem_read(ecx + 0x1C, 16))))
            calls.setdefault("points", []).append(struct.unpack("<I", uc.mem_read(MODEL + 0x3D8, 4))[0])
            uc.reg_write(UC_X86_REG_ESP, esp + 4)                  # ret (thiscall, no args)
            uc.reg_write(UC_X86_REG_EAX, 0x5555)
            uc.reg_write(UC_X86_REG_EIP, struct.unpack("<I", uc.mem_read(esp, 4))[0])
    mu.hook_add(UC_HOOK_CODE, hook, begin=LAMPS, end=GPA)
    mu.hook_add(UC_HOOK_CODE, hook, begin=0x00414080, end=0x00414080)
    esp = racesim.STACK + 0xF0000
    regs = {UC_X86_REG_ESI: OBJ, UC_X86_REG_EBX: 0x1111, UC_X86_REG_EDI: 0x2222, UC_X86_REG_EBP: 0x3333,
            UC_X86_REG_ESP: esp}
    for r, v in regs.items():
        mu.reg_write(r, v)
    mu.reg_write(UC_X86_REG_XMM5, 0x3F800000)
    mu.emu_start(0x004155BD, 0x004155C8, count=100000)
    kept = all(mu.reg_read(r) == v for r, v in regs.items())
    after = struct.unpack("<iIII", mu.mem_read(racemod.BLINK_STATE, 16))   # state is signed (-1 = failed)
    calls["points_after"] = struct.unpack("<I", mu.mem_read(MODEL + 0x3D8, 4))[0]
    return calls, kept, after


def corona(size):
    """the amber lamps' size at car load (0x00414e0f in the DirectLights load) -> xmm0, esi kept"""
    s = sim()
    mu = s.mu
    mu.mem_write(OBJ + 0x15C, struct.pack("<f", size))
    mu.reg_write(UC_X86_REG_ESI, OBJ)
    mu.emu_start(0x00414E0F, 0x00414E17, count=100)
    return struct.unpack("<f", struct.pack("<I", mu.reg_read(UC_X86_REG_XMM0) & 0xFFFFFFFF))[0], mu.reg_read(UC_X86_REG_ESI) == OBJ


def main():
    fi, ff = racemod.BLINK_IDLE, racemod.BLINK_FLASH
    print(f"1. the brightness cave (x{ff:g} blinking / x{fi:g} otherwise): only the amber set")
    # stock amber 150,50,0: by day x0.5 (75,25,0 - the game's own day factor), at night full; a white-ish test
    # colour checks every channel and the cap at 255
    for c in (0xFF4B1900, 0xFF963200, 0x80F0C8A0):
        for n, mask in ((4, 0b0101), (4, 0b1010), (6, 0b010101), (4, 0), (4, 0b1111), (1, 0)):
            got, rest, kept = colour_cave(n, mask, 1, c)
            want = [[scale(c, ff) if mask >> j & 1 else scale(c, fi)] * 4 for j in range(n)]
            check(f"{c:#010x}: {n} lamps, mask {mask:0{n}b} -> {[hex(g[0]) for g in got]}; nothing else touched, "
                  f"registers + xmm0..2 kept", got == want and rest and kept)
    print(f"   e.g. night amber {0xFF963200:#010x}: blinking {scale(0xFF963200, ff):#010x}, idle "
          f"{scale(0xFF963200, fi):#010x}; {0x80F0C8A0:#010x} blinking {scale(0x80F0C8A0, ff):#010x} (capped)")
    got, rest, kept = colour_cave(4, 0, 0, 0xFF963200)
    check("flag off (headlights, tail lamps, any other glow set): all 4 lamps untouched",
          got == [[0xFF963200] * 4] * 4 and rest and kept)
    got, rest, kept = colour_cave(0, 0, 1, 0xFF963200)
    check("an empty set with the flag on: no read of its (missing) vertices", got == [] and kept)
    for idle, flash in ((0.0, 1.0), (1.0, 2.5), (0.5, 1.25)):
        racemod.set_blinkers(idle, flash)
        got, rest, kept = colour_cave(4, 0b0011, 1, 0xFF963200)
        want = [[scale(0xFF963200, flash)] * 4] * 2 + [[scale(0xFF963200, idle)] * 4] * 2
        check(f"slider values x{idle:g} / x{flash:g}: {[hex(g[0]) for g in got]}", got == want and rest and kept)
    racemod.set_blinkers(fi, ff)

    print("2. the door before the amber set's draw")
    calls, kept, after = door(state=1)
    check(f"loaded: cr_lamps(obj) called once with the DirectLights object {calls['lamps']}, mask kept "
          f"({after[2]:#06b}), the draw with ecx = obj + 0xdc and the flag UP, flag down after "
          f"({calls['draw']})", calls["lamps"] == [OBJ] and after[2] == 0b0110 and after[3] == 0
          and [(e, f) for e, f, _ in calls["draw"]] == [(OBJ + 0xDC, 1)])
    check("esi / ebx / edi / ebp / esp kept; xmm5 is the caller's again at the draw (the DLL trashed xmm0..7)",
          kept and calls["draw"][0][2] == 0x3F800000)
    calls, kept, after = door(state=0)
    check(f"first frame: crdrive.dll + cr_lamps resolved through the real IAT ({calls['gpa']}), state 1, "
          f"then the same as above", after[0] == 1 and calls["gpa"] == [b"cr_lamps"] and calls["lamps"] == [OBJ]
          and [(e, f) for e, f, _ in calls["draw"]] == [(OBJ + 0xDC, 1)] and kept)
    calls, kept, after = door(state=0, has_fn=False)
    check("an old crdrive.dll without cr_lamps: state -1, the STOCK draw (flag never up), no call",
          after[0] == -1 and calls["lamps"] == [] and [(e, f) for e, f, _ in calls["draw"]] == [(OBJ + 0xDC, 0)]
          and kept)
    calls, kept, after = door(state=0, dll_loaded=-1)
    check("the drivetrain DLL failed to load: state -1, nothing loaded, the stock draw",
          after[0] == -1 and calls["loadlib"] == 0 and calls["lamps"] == []
          and [(e, f) for e, f, _ in calls["draw"]] == [(OBJ + 0xDC, 0)] and kept)
    calls, kept, after = door(state=-1)
    check("later frames after a failure: straight to the stock draw, no retry",
          calls["loadlib"] == 0 and calls["gpa"] == [] and [(e, f) for e, f, _ in calls["draw"]] == [(OBJ + 0xDC, 0)])
    print(f"3. reverse lamps (revlights, white x{racemod.REV_WHITE:g}): bit 31 of cr_lamps' answer")
    for night, f in ((0.0, 0.5), (0.3, 0.8), (0.9, 1.0)):
        calls, kept, after = door(state=1, mask=0x80000005, night=night)
        w = round(racemod.REV_WHITE * f, 4)
        check(f"reversing, night factor {night:g}: amber set, then the TAIL set (obj + 0x94) again in white "
              f"{calls['colour'][1][:3]} (= {racemod.REV_WHITE:g} x min(1, night + 0.5)), alpha kept, flag down; "
              f"registers kept", [(e, fl) for e, fl, _ in calls["draw"]] == [(OBJ + 0xDC, 1), (OBJ + 0x94, 0)]
              and calls["colour"][1] == (w, w, w, 0.8) and calls["draw"][1][2] == 0x3F800000 and kept
              and calls["points"] == [TAILPTS, PTS] and calls["points_after"] == TAILPTS)
    print(f"   the white draw reads its OWN lamp points {PTS:#x}; the model's tail pointer is back after it")
    calls, kept, after = door(state=1, mask=0x80000005, pts=0)
    check("no reverse points from the DLL: no white draw (never at the tail lamps)",
          [(e, fl) for e, fl, _ in calls["draw"]] == [(OBJ + 0xDC, 1)] and kept)
    calls, kept, after = door(state=1, mask=0x00000005)
    check("not reversing: only the amber set", [(e, fl) for e, fl, _ in calls["draw"]] == [(OBJ + 0xDC, 1)] and kept)
    calls, kept, after = door(state=1, mask=0x80000005, rev_on=0)
    check("reversing but `revlights` unticked (turn signals alone): only the amber set",
          [(e, fl) for e, fl, _ in calls["draw"]] == [(OBJ + 0xDC, 1)] and kept)
    calls, kept, after = door(state=-1, mask=0x80000005)
    check("no DLL (stock path): no reverse pass", [(e, fl) for e, fl, _ in calls["draw"]] == [(OBJ + 0xDC, 0)])
    print(f"4. corona size x{racemod.BLINK_SIZE:g} at car load")
    got, kept = corona(0.15)
    check(f"Effect Addon Size 0.15 -> {got:.4f}", abs(got - 0.15 * racemod.BLINK_SIZE) < 1e-5 and kept)
    print(f"\n{sum(OK)}/{len(OK)} checks passed")
    return 0 if all(OK) else 1


if __name__ == "__main__":
    sys.exit(main())
