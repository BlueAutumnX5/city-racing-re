"""shapelink.py - static: where game.exe makes btBvhTriangleMeshShape (vtable 0x5805fc) and btTriangleIndexVertexArray
(vtable 0x580684), and what the game stores the results in (the model? the object?). 2026-11-22, Stage 1 real walls."""
import re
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
md.skipdata = True


def start_of(va):
    o = va - b
    while o > 0:
        o -= 1
        if code[o] == 0xCC and code[o + 1] != 0xCC:
            return b + o + 1
    return None


def callers(t):
    return [b + o for o in range(len(code) - 5)
            if code[o] == 0xE8 and b + o + 5 + struct.unpack_from("<i", code, o + 1)[0] == t]


def show(a, before=10, after=14):
    ins = list(md.disasm(code[a - b - 60: a - b + 80], a - 60))
    ins = [i for i in ins if i.address >= a - 60]
    k = next((j for j, i in enumerate(ins) if i.address == a), None)
    if k is None:
        print("      (no sync)")
        return
    for i in ins[max(0, k - before): k + after]:
        mark = "  <==" if i.address == a else ""
        print(f"      {i.address:#x}  {i.mnemonic} {i.op_str}{mark}")


for vt, name in ((0x5805FC, "btBvhTriangleMeshShape"), (0x580684, "btTriangleIndexVertexArray")):
    print(f"== {name} vtable {vt:#x}: stores")
    for m in re.finditer(re.escape(struct.pack("<I", vt)), code):
        a = b + m.start()
        f = start_of(a)
        print(f"   {a:#x} in function {f:#x}; callers {[hex(c) for c in callers(f)][:6]}")
        for c in callers(f)[:3]:
            print(f"   -- caller {c:#x}:")
            show(c)
