"""soundplay.py - the sound inventory, part 2 (2026-11-22): for a code address, its function start (the nearest
`sub esp, N` / `push ebp; mov ebp, esp` prologue after a ret/int3 gap above it) and every direct CALL to that start,
each caller shown with the instructions just before the call (the arguments it pushes).

    soundplay.py <hex addr> [<hex addr> ...]"""
import struct
import sys

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod  # noqa: E402
from capstone import Cs, CS_ARCH_X86, CS_MODE_32  # noqa: E402

ex = open(racemod.BACKUP, "rb").read()
secs = racemod.sections(ex)
b, v, r, rs = [s for s in secs if s[0] == 0x401000][0]
code = ex[r:r + rs]
md = Cs(CS_ARCH_X86, CS_MODE_32)


def start_of(va):
    """walk back to a byte after a ret (c3 / c2 xx xx) or int3/nop padding, followed by a plausible prologue"""
    o = va - b
    while o > 0:
        o -= 1
        if code[o] in (0xCC, 0x90) and code[o + 1] not in (0xCC, 0x90):
            return b + o + 1
        if code[o] == 0xC3 and code[o + 1] in (0x55, 0x83, 0x81, 0x6A, 0x56, 0x53, 0x57, 0x8B, 0x51, 0x64, 0xA1):
            return b + o + 1
        if code[o] == 0xC2 and o + 3 < len(code) and code[o + 2] == 0 and code[o + 3] in (0x55, 0x83, 0x81, 0x6A, 0x56,
                                                                                         0x53, 0x57, 0x8B, 0x51, 0x64):
            return b + o + 3
    return None


def callers(target):
    out = []
    for o in range(len(code) - 5):
        if code[o] == 0xE8 and b + o + 5 + struct.unpack_from("<i", code, o + 1)[0] == target:
            out.append(b + o)
    return out


for a in sys.argv[1:]:
    va = int(a, 16)
    f = start_of(va)
    print(f"== {va:#x}: function starts at {f:#x}")
    for c in callers(f):
        fs = start_of(c)
        print(f"   called from {c:#x} (in {fs:#x}):")
        ins = list(md.disasm(code[c - b - 40: c - b + 5], c - 40))
        # resync: keep only the instructions that line up with the call
        ins = [i for i in ins if i.address <= c]
        for i in ins[-8:]:
            print(f"      {i.address:#x}  {i.mnemonic} {i.op_str}")
