r"""sirendoorcheck.py - racemod `sirens` (each police car its own siren, audio Stage 3, 2026-11-28): the door at the
chase brain's siren request on the REAL exe bytes in Unicorn, old (no sirens) vs now. The brain's code runs from
0x0043d5b2 (`cmp [esi+0x7ff8], ebx`) to 0x0043d5ce (after it stores the handle). A stand-in for crdrive's cr_siren
counts its calls, keeps its argument and clobbers eax / ecx / edx and every xmm register; a stand-in for the game's
PlayHorn 0x0046d3f0 (thiscall, ret 4) checks its stack and ecx and answers a handle.
  1 the bytes: factory `call 0x0046d3f0`; now `call SR_CAVE`; SETTINGS +80 = 1
  2 DLL there: cr_siren called once with the car; the handle stored = 0 (the brain asks again next frame); ebx esi edi
    ebp esp ecx edx kept; xmm0 + xmm2..7 kept (xmm1 the brain's own xorps); the game's PlayHorn never reached
  3 no DLL (state -1): PlayHorn reached with the old stack ([esp] = 0x0043d5c5, [esp+4] = the car) and ecx = the audio
    manager; afterwards exactly the old run (registers, xmm, the stored handle)
  4 the loader: resolves cr_siren once (state 1, then called); drivetrain's DLL failed / an older crdrive.dll without
    cr_siren -> state -1 and the game's PlayHorn"""
import struct
import sys

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod  # noqa: E402
import tallcheck  # noqa: E402
from unicorn import UC_HOOK_CODE  # noqa: E402
from unicorn.x86_const import (UC_X86_REG_EAX, UC_X86_REG_EBP, UC_X86_REG_EBX, UC_X86_REG_ECX,  # noqa: E402
                               UC_X86_REG_EDI, UC_X86_REG_EDX, UC_X86_REG_EIP, UC_X86_REG_ESI, UC_X86_REG_ESP,
                               UC_X86_REG_XMM0)

H = tallcheck.HEAP
CAR = H + 0x200000
STUB, CNT, ARG = H + 0x300000, H + 0x301000, H + 0x301004
LL_STUB, GPA_STUB = H + 0x302000, H + 0x302010
MGR = 0x026B70B8
HANDLE = 0x5A5A1234
XMM = [UC_X86_REG_XMM0 + i for i in range(8)]
OK = []


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


def image(with_sirens):
    buf = bytearray(open(racemod.BACKUP, "rb").read())
    for n in ("modsect", "hlsect", "drivetrain") + (("sirens",) if with_sirens else ()):
        for va, orig, new, why in racemod.PATCHES[n]:
            assert racemod.put(buf, va, orig, new) is None, (n, hex(va))
    return bytes(buf)


def asm(src):
    from keystone import Ks, KS_ARCH_X86, KS_MODE_32
    return bytes(Ks(KS_ARCH_X86, KS_MODE_32).asm(src, 0)[0])


CLOBBER = ("mov eax, 0x13579bdf; movd xmm0, eax; "
           + "".join(f"pshufd xmm{i}, xmm0, {i * 37 % 256}; paddd xmm{i}, xmm{i}; " for i in range(1, 8))
           + "pshufd xmm0, xmm0, 0x1b; mov eax, 0xdeadbeef; mov ecx, 0xdeadbeef; mov edx, 0xdeadbeef; ")


def emu(exe):
    E = tallcheck.Emu(exe)
    # cr_siren stand-in (cdecl): count, keep the arg, clobber, answer junk (the door must answer 0 itself)
    E.mu.mem_write(STUB, asm(f"inc dword ptr [{CNT:#x}]; mov eax, [esp+4]; mov [{ARG:#x}], eax; " + CLOBBER + "ret"))
    E.horn = []

    def horn(uc, a, s, _):
        sp = uc.reg_read(UC_X86_REG_ESP)
        E.horn.append((struct.unpack("<I", uc.mem_read(sp, 4))[0], struct.unpack("<I", uc.mem_read(sp + 4, 4))[0],
                       uc.reg_read(UC_X86_REG_ECX), sp))
        uc.reg_write(UC_X86_REG_EAX, HANDLE)
        uc.reg_write(UC_X86_REG_ECX, 0x0C0C0C0C)          # PlayHorn leaves junk in ecx / edx
        uc.reg_write(UC_X86_REG_EDX, 0x0D0D0D0D)
        uc.reg_write(UC_X86_REG_ESP, sp + 8)              # ret 4
        uc.reg_write(UC_X86_REG_EIP, struct.unpack("<I", uc.mem_read(sp, 4))[0])
    E.mu.hook_add(UC_HOOK_CODE, horn, begin=0x0046D3F0, end=0x0046D3F0)
    return E


def run(E, state, fn=STUB):
    mu = E.mu
    if racemod.SR_STATE:
        mu.mem_write(racemod.SR_STATE, struct.pack("<iI", state, fn))
    mu.mem_write(CNT, bytes(8))
    mu.mem_write(CAR, bytes(0x8200))
    E.horn.clear()
    sp = H + 0x100000 - 0x400
    mu.mem_write(sp - 0x300, bytes(0x600))
    regs = {UC_X86_REG_EAX: 0xA0A0A0A0, UC_X86_REG_EBX: 0, UC_X86_REG_ECX: 0xC1C1C1C1, UC_X86_REG_EDX: 0xD0D0D0D0,
            UC_X86_REG_ESI: CAR, UC_X86_REG_EDI: 0xE0E0E0E0, UC_X86_REG_EBP: 0xB0B0B0B0, UC_X86_REG_ESP: sp}
    for r, v in regs.items():
        mu.reg_write(r, v)
    for i, r in enumerate(XMM):
        mu.reg_write(r, int.from_bytes(bytes([0x11 * (i + 1)]) * 16, "little"))
    mu.emu_start(0x0043D5B2, 0x0043D5CE, count=2000)
    g = {r: mu.reg_read(r) for r in (UC_X86_REG_EAX, UC_X86_REG_EBX, UC_X86_REG_ECX, UC_X86_REG_EDX, UC_X86_REG_ESI,
                                     UC_X86_REG_EDI, UC_X86_REG_EBP, UC_X86_REG_ESP)}
    x = [mu.reg_read(r) for r in XMM]
    handle = struct.unpack("<I", mu.mem_read(CAR + 0x7FF8, 4))[0]
    return g, x, handle, struct.unpack("<II", mu.mem_read(CNT, 8)), list(E.horn), sp


def main():
    old, new = emu(image(False)), emu(image(True))
    o = bytes(old.mu.mem_read(0x0043D5C0, 5))
    n = bytes(new.mu.mem_read(0x0043D5C0, 5))
    tgt = 0x0043D5C5 + struct.unpack("<i", n[1:5])[0]
    on = struct.unpack("<I", bytes(new.mu.mem_read(racemod.DT_SETTINGS + 80, 4)))[0]
    check(f"bytes: old {o.hex()} (call PlayHorn), now call {tgt:#x} (SR_CAVE {racemod.SR_CAVE:#x}); SETTINGS +80 = {on}",
          o == bytes.fromhex("e82bfe0200") and n[0] == 0xE8 and tgt == racemod.SR_CAVE and on == 1)

    # old: the game's PlayHorn, its handle stored
    g_o, x_o, h_o, _, horn_o, sp = run(old, 0)
    check(f"old: PlayHorn reached once (ret to {horn_o[0][0]:#x}, car {horn_o[0][1]:#x}, ecx {horn_o[0][2]:#x}), "
          f"handle {h_o:#x} stored", len(horn_o) == 1 and horn_o[0][:3] == (0x0043D5C5, CAR, MGR) and h_o == HANDLE)

    # 2 DLL there
    g, x, h, (cnt, arg), horn, sp = run(new, 1)
    kept = all(g[r] == v for r, v in ((UC_X86_REG_EBX, 0), (UC_X86_REG_ESI, CAR), (UC_X86_REG_EDI, 0xE0E0E0E0),
                                      (UC_X86_REG_EBP, 0xB0B0B0B0), (UC_X86_REG_ESP, sp), (UC_X86_REG_ECX, MGR),
                                      (UC_X86_REG_EDX, 0xD0D0D0D0)))
    xm = all(x[i] == int.from_bytes(bytes([0x11 * (i + 1)]) * 16, "little") for i in (0, 2, 3, 4, 5, 6, 7)) and x[1] == 0
    check(f"DLL there: cr_siren called {cnt}x with the car {arg:#x}; handle stored {h:#x} (0 = ask again); ebx esi edi "
          f"ebp esp ecx edx kept {kept}; xmm0 / xmm2-7 kept, xmm1 = 0 {xm}; PlayHorn reached {len(horn)}x",
          cnt == 1 and arg == CAR and h == 0 and g[UC_X86_REG_EAX] == 0 and kept and xm and not horn)

    # 3 no DLL
    g3, x3, h3, (c3, _), horn3, sp3 = run(new, -1)
    check(f"no DLL (state -1): cr_siren never called ({c3}); PlayHorn reached with the old stack + ecx "
          f"{[hex(v) for v in horn3[0][:3]] if horn3 else None}; afterwards = the old run",
          c3 == 0 and len(horn3) == 1 and horn3[0][:3] == (0x0043D5C5, CAR, MGR) and horn3[0][3] == horn_o[0][3]
          and (g3, x3, h3) == (g_o, x_o, h_o))

    # 4 the loader
    mu = new.mu
    names, missing = [], []

    def ll(uc, a, s, _):
        sp_ = uc.reg_read(UC_X86_REG_ESP)
        uc.reg_write(UC_X86_REG_EAX, 0x6E000000)
        uc.reg_write(UC_X86_REG_ESP, sp_ + 8)
        uc.reg_write(UC_X86_REG_EIP, struct.unpack("<I", uc.mem_read(sp_, 4))[0])

    def gpa(uc, a, s, _):
        sp_ = uc.reg_read(UC_X86_REG_ESP)
        p = struct.unpack("<I", uc.mem_read(sp_ + 8, 4))[0]
        name = bytes(uc.mem_read(p, 32)).split(b"\0")[0].decode()
        names.append(name)
        uc.reg_write(UC_X86_REG_EAX, 0 if name in missing else STUB)
        uc.reg_write(UC_X86_REG_ESP, sp_ + 12)
        uc.reg_write(UC_X86_REG_EIP, struct.unpack("<I", uc.mem_read(sp_, 4))[0])
    mu.mem_write(LL_STUB, b"\xcc")
    mu.mem_write(GPA_STUB, b"\xcc")
    mu.hook_add(UC_HOOK_CODE, ll, begin=LL_STUB, end=LL_STUB)
    mu.hook_add(UC_HOOK_CODE, gpa, begin=GPA_STUB, end=GPA_STUB)
    mu.mem_write(racemod.IAT_LOADLIBRARYA, struct.pack("<I", LL_STUB))
    mu.mem_write(racemod.IAT_GETPROCADDRESS, struct.pack("<I", GPA_STUB))
    mu.mem_write(racemod.DT_LOADER, b"\xc3")              # drivetrain's own loader: done (DT_LOADED preset)

    def loader_run(dt_loaded, miss):
        missing[:] = miss
        names.clear()
        mu.mem_write(racemod.DT_LOADED, struct.pack("<i", dt_loaded))
        g_, x_, h_, (c_, a_), horn_, _ = run(new, 0, fn=0)
        st = struct.unpack("<iI", mu.mem_read(racemod.SR_STATE, 8))
        return st, c_, list(names), len(horn_), h_
    st, c, nm, hn, h = loader_run(1, [])
    check(f"loader: DLL there -> state {st[0]}, cr_siren {st[1]:#x} (asked {nm}), called {c}x, PlayHorn {hn}x, "
          f"handle {h:#x}", st == (1, STUB) and nm == ["cr_siren"] and c == 1 and hn == 0 and h == 0)
    st, c, nm, hn, h = loader_run(-1, [])
    check(f"loader: drivetrain's DLL failed -> state {st[0]}, never asked {nm}, the game's PlayHorn ({hn}x, handle "
          f"{h:#x})", st[0] == -1 and nm == [] and c == 0 and hn == 1 and h == HANDLE)
    st, c, nm, hn, h = loader_run(1, ["cr_siren"])
    check(f"loader: an older crdrive.dll without cr_siren -> state {st[0]}, the game's PlayHorn ({hn}x)",
          st[0] == -1 and c == 0 and hn == 1 and h == HANDLE)
    print(f"\n{sum(OK)}/{len(OK)} checks passed")
    return all(OK)


if __name__ == "__main__":
    sys.exit(0 if main() else 1)
