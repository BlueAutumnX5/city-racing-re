import sys
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import struct
import racemod
from capstone import Cs, CS_ARCH_X86, CS_MODE_32

exe = open(racemod.BACKUP, "rb").read()
b, v, r, rs = racemod.sections(exe)[0]
text = exe[r:r + rs]
md = Cs(CS_ARCH_X86, CS_MODE_32)
for target in [int(a, 16) for a in sys.argv[1:]]:
    print(f"== callers of {target:#x}")
    for i in range(len(text) - 5):
        if text[i] == 0xE8 and b + i + 5 + struct.unpack_from("<i", text, i + 1)[0] == target:
            va = b + i
            best = None
            for back in range(0x60, 0x10, -1):
                ins = list(md.disasm(text[i - back:i + 5], va - back))
                if ins and ins[-1].address == va:
                    best = ins
                    break
            tail = [x for x in (best or []) if x.address <= va][-16:]
            print(f"  call at {va:#x}: " + " | ".join(f"{x.mnemonic} {x.op_str}" for x in tail))
