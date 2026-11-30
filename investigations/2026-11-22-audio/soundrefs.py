"""soundrefs.py - which game code loads each sound family (file-name format strings in game.exe and the code that uses
them: the CAudioManager table offset each family lands in). 2026-11-22, the sound inventory."""
import re
import struct
import sys

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod  # noqa: E402
from capstone import Cs, CS_ARCH_X86, CS_MODE_32  # noqa: E402

ex = open(racemod.BACKUP, "rb").read()
secs = racemod.sections(ex)


def va_of(off):
    for b, v, r, rs in secs:
        if r <= off < r + rs:
            return b + off - r
    return None


def rd(va, n):
    for b, v, r, rs in secs:
        if b <= va < b + v:
            return ex[r + va - b: r + va - b + n]
    return b""


md = Cs(CS_ARCH_X86, CS_MODE_32)
b, v, r, rs = [s for s in secs if s[0] == 0x401000][0]
code = ex[r:r + rs]
pats = [p.encode() for p in sys.argv[1:]] or [b"Plc", b"MS%", b"FS%", b"Imp%", b"WhS%", b"Hrn%", b"Foo", b"Yea", b"App",
                                             b"GetInCar"]
for pat in pats:
    for m in re.finditer(re.escape(pat), ex):
        st = m.start()
        while st > 0 and ex[st - 1] != 0:
            st -= 1
        s_va = va_of(st)
        if s_va is None or s_va < 0x560000:
            continue
        s = ex[st:st + 60].split(b"\0")[0].decode("latin-1")
        refs = [b + k.start() for k in re.finditer(re.escape(struct.pack("<I", s_va)), code)]
        print(f"{s:30s} @ {s_va:#x}  used at {[hex(x) for x in refs[:4]]}")
        for ref in refs[:2]:
            ins = list(md.disasm(rd(ref - 48, 110), ref - 48))
            for i in ins:
                if any(f"0x4{d}" in i.op_str for d in "0123") and i.mnemonic in ("lea", "mov", "add", "push", "cmp"):
                    print(f"      {i.address:#x} {i.mnemonic} {i.op_str}")
        break
