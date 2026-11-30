import os, sys
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import sys, racemod
from capstone import Cs, CS_ARCH_X86, CS_MODE_32
exe = open(racemod.BACKUP, "rb").read()
secs = racemod.sections(exe)
def rd(va, n):
    for b, v, r, rs in secs:
        if b <= va < b + v: return exe[r + va - b:r + va - b + n]
md = Cs(CS_ARCH_X86, CS_MODE_32)
a, n = int(sys.argv[1], 16), int(sys.argv[2], 16)
for i in md.disasm(rd(a, n), a): print(f"{i.address:08x} {i.mnemonic} {i.op_str}")

