import sys
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod
from capstone import Cs, CS_ARCH_X86, CS_MODE_32
exe = open(racemod.BACKUP, "rb").read()
secs = racemod.sections(exe)
def rd(va, n):
    for b, v, r, rs in secs:
        if b <= va < b + v: return exe[r + va - b:r + va - b + n]
md = Cs(CS_ARCH_X86, CS_MODE_32)
def window(call, back=0x30):
    ins = list(md.disasm(rd(call - back, back + 5), call - back))
    return [f"{i.address:08x} {i.mnemonic} {i.op_str}" for i in ins][-7:]
for c in [0x4111de, 0x412063, 0x412593, 0x412b19, 0x412fed]:
    print(hex(c)); [print("   ", l) for l in window(c)]
# what reads the 4th line buffer after 0x42968e? print parser 0x4296a3..0x4296e2 already known. Also the first lines
ins = list(md.disasm(rd(0x429470, 0xe0), 0x429470))
for i in ins: print(f"{i.address:08x} {i.mnemonic} {i.op_str}")
# 0x40f5c4 context: which function
ins = list(md.disasm(rd(0x40f560, 0x80), 0x40f560))
for i in ins: print(f"{i.address:08x} {i.mnemonic} {i.op_str}")
import struct
for a in (0x5682c4, 0x56831c, 0x5682e8, 0x5682f8, 0x5682e4):
    print(hex(a), struct.unpack("<f", rd(a, 4))[0])
