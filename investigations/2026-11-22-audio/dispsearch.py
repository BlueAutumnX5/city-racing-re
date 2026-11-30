"""dispsearch.py - code that touches given CAudioManager table offsets (a 32-bit displacement in an instruction),
shown with the function it sits in and a few instructions around it. 2026-11-22: who plays the MS/FS screams.

    dispsearch.py <hex disp> [...]"""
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
for a in sys.argv[1:]:
    d = int(a, 16)
    print(f"== displacement {d:#x}")
    for m in re.finditer(re.escape(struct.pack("<I", d)), code):
        hit = b + m.start()
        # find an instruction boundary that contains the hit: try starts 1..7 bytes before
        for back in range(2, 8):
            ins = list(md.disasm(code[m.start() - back: m.start() + 8], hit - back, count=1))
            if ins and ins[0].address + ins[0].size >= hit + 4 and f"{d:#x}" in ins[0].op_str:
                print(f"   {ins[0].address:#x}  {ins[0].mnemonic} {ins[0].op_str}")
                break
