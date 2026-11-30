import sys, re
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod, capstone
exe = open(racemod.BACKUP, "rb").read()
t = [s for s in racemod.sections(exe) if s[0] == 0x00401000][0]
code = exe[t[2]:t[2] + t[1]]
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32); md.skipdata = True
want = [int(x, 16) for x in sys.argv[1:]]
for i in md.disasm(code, 0x00401000):
    for m in re.finditer(r"0x[0-9a-f]+", i.op_str):
        if int(m.group(), 16) in want:
            print(f"{i.address:#x} {i.mnemonic} {i.op_str}")
