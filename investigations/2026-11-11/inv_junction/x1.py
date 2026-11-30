import sys
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod
from capstone import Cs, CS_ARCH_X86, CS_MODE_32
exe = open(racemod.BACKUP, "rb").read()
secs = racemod.sections(exe)
md = Cs(CS_ARCH_X86, CS_MODE_32)
md.skipdata = True
targets = [int(a, 16) for a in sys.argv[1:]]
for b, v, r, rs in secs:
    data = exe[r:r + min(v, rs)]
    for i in md.disasm(data, b):
        s = i.op_str
        for t in targets:
            if hex(t) in s:
                print(f"{i.address:08x} {i.mnemonic} {s}")
    break
