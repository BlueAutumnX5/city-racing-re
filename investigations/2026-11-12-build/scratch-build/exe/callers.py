import sys
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import struct
import racemod
from capstone import Cs, CS_ARCH_X86, CS_MODE_32

exe = open(racemod.BACKUP, "rb").read()
b, v, r, rs = racemod.sections(exe)[0]
text = exe[r:r + rs]
md = Cs(CS_ARCH_X86, CS_MODE_32)
for target in (0x0042D850, 0x0042D260):
    print(f"== callers of {target:#x}")
    for i in range(len(text) - 5):
        if text[i] == 0xE8 and b + i + 5 + struct.unpack_from("<i", text, i + 1)[0] == target:
            va = b + i
            ins = list(md.disasm(text[i - 0x40:i + 5], va - 0x40))
            # keep the last ~12 instructions before the call
            tail = [x for x in ins if x.address <= va][-13:]
            print(f"  call at {va:#x}: " + " | ".join(f"{x.mnemonic} {x.op_str}" for x in tail))
