r"""rechudcheck.py - racemod `rechud` (the debug recorder's on-screen line, 2026-11-26): the door at the developer
overlay's end 0x00402e5d on the REAL exe bytes in Unicorn, old (no rechud) vs now. A stand-in cr_overlay (counts its
calls, keeps its argument, clobbers eax / ecx / edx like any cdecl function may) sits in drivetrain's 9th export slot.
  - old: 0x00402e5d is the factory `mov ecx, [esp+0x13c]` (the cookie), nothing called
  - now, overlay drawn + DLL loaded + cr_overlay there: called ONCE with edi (the HUD); then ecx = the cookie, esp /
    ebx / esi / edi / ebp as before, on at 0x00402e64
  - G hid the overlay (OV_SHOW 0), the stock 2nd gate [0x012d0c98] set, the DLL not loaded / failed, no cr_overlay
    (an older crdrive.dll): never called, same exit
  - the 9th export slot is drivetrain's spare dword (before the tach colour) and the loader resolves "cr_overlay"
"""
import struct
import sys

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod  # noqa: E402
import tallcheck  # noqa: E402
from unicorn.x86_const import (UC_X86_REG_EBP, UC_X86_REG_EBX, UC_X86_REG_ECX, UC_X86_REG_EDI, UC_X86_REG_EIP,  # noqa: E402
                               UC_X86_REG_ESI, UC_X86_REG_ESP)

H = tallcheck.HEAP
STUB, CNT, ARG = H + 0x300000, H + 0x301000, H + 0x301004
COOKIE, HUD = 0xC00C1E55, 0x01234560
OK = []


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


def image(with_rechud):
    buf = bytearray(open(racemod.BACKUP, "rb").read())
    for n in ("modsect", "hlsect", "overlay") + (("rechud",) if with_rechud else ()):
        for va, orig, new, why in racemod.PATCHES[n]:
            assert racemod.put(buf, va, orig, new) is None, (n, hex(va))
    return bytes(buf)


def emu(exe):
    E = tallcheck.Emu(exe)
    stub = bytes.fromhex("ff05" + struct.pack("<I", CNT).hex() + "8b442404" + "a3" + struct.pack("<I", ARG).hex()
                         + "b9efbeadde" + "baefbeadde" + "b8efbeadde" + "c3")
    E.mu.mem_write(STUB, stub)
    return E


def run(E, show=1, gate2=0, loaded=1, fn=STUB):
    mu = E.mu
    mu.mem_write(racemod.OV_SHOW, struct.pack("<I", show))
    mu.mem_write(0x012D0C98, struct.pack("<I", gate2))
    mu.mem_write(racemod.DT_LOADED, struct.pack("<i", loaded))
    mu.mem_write(racemod.DT_F["cr_overlay"], struct.pack("<I", fn))
    mu.mem_write(CNT, bytes(8))
    sp = H + 0x100000 - 0x400
    mu.mem_write(sp, bytes(0x200))
    mu.mem_write(sp + 0x13C, struct.pack("<I", COOKIE))
    regs = {UC_X86_REG_ESP: sp, UC_X86_REG_EDI: HUD, UC_X86_REG_ESI: 0x5E5E5E5E, UC_X86_REG_EBX: 0xB0B0B0B0,
            UC_X86_REG_EBP: 0xEBEBEBEB, UC_X86_REG_ECX: 0}
    for r, v in regs.items():
        mu.reg_write(r, v)
    mu.emu_start(0x00402E5D, 0x00402E64, count=200)
    same = all(mu.reg_read(r) == v for r, v in regs.items() if r != UC_X86_REG_ECX)
    return (struct.unpack("<I", mu.mem_read(CNT, 4))[0], struct.unpack("<I", mu.mem_read(ARG, 4))[0],
            mu.reg_read(UC_X86_REG_ECX) == COOKIE and same and mu.reg_read(UC_X86_REG_EIP) == 0x00402E64)


def main():
    old, new = emu(image(False)), emu(image(True))
    print(f"rechud: door 0x00402e5d -> {racemod.RH_CAVE:#x}, cr_overlay slot {racemod.DT_F['cr_overlay']:#x}")
    o = bytes(old.mu.mem_read(0x00402E5D, 7))
    n = bytes(new.mu.mem_read(0x00402E5D, 7))
    check(f"old: the factory epilogue {o.hex(' ')}; now a jmp to the cave {n.hex(' ')}",
          o == bytes.fromhex("8b8c243c010000") and n[0] == 0xE9)
    c, a, fine = run(old)
    check(f"old: nothing called ({c}), ecx = the cookie, registers kept, on at 0x00402e64", c == 0 and fine)
    c, a, fine = run(new)
    check(f"now, overlay drawn + DLL loaded: cr_overlay called {c}x with the HUD {a:#x}; ecx = the cookie, esp / ebx "
          f"/ esi / edi / ebp kept, on at 0x00402e64", c == 1 and a == HUD and fine)
    rows = []
    for what, kw in (("G hid the overlay (OV_SHOW 0)", dict(show=0)), ("the stock 2nd gate set", dict(gate2=1)),
                     ("DLL not tried yet", dict(loaded=0)), ("DLL failed (-1)", dict(loaded=-1)),
                     ("no cr_overlay (older DLL)", dict(fn=0))):
        c, a, fine = run(new, **kw)
        rows.append((what, c == 0 and fine))
    check("never called, same clean exit: " + "; ".join(f"{w} {'ok' if k else 'BAD'}" for w, k in rows),
          all(k for _, k in rows))
    slot = racemod.DT_F["cr_overlay"]
    check(f"the 9th export slot {slot:#x} = DT_BASE+0x24, before the tach colour {racemod.DT_TCOL:#x}; the loader's "
          f"names include cr_overlay", slot == racemod.DT_BASE + 0x24 and slot + 4 <= racemod.DT_TCOL
          and any(va == racemod.DT_STR and b"cr_overlay\0" in new_ for va, _, new_, _ in racemod.PATCHES["drivetrain"]))
    print(f"\n{sum(OK)}/{len(OK)} checks passed")
    return all(OK)


if __name__ == "__main__":
    sys.exit(0 if main() else 1)
