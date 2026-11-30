import sys, struct, capstone
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod
b = open(racemod.BACKUP, "rb").read()
pe = struct.unpack_from("<I", b, 0x3c)[0]
n = struct.unpack_from("<H", b, pe + 6)[0]
opt = struct.unpack_from("<H", b, pe + 20)[0]
name, vs, va, rs, ro = struct.unpack_from("<8sIIII", b, pe + 24 + opt)
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
md.skipdata = True
code = b[ro:ro + rs]
for i in md.disasm(code, 0x400000 + va):
    s = i.op_str
    if "0x9ed0" in s or "0x4018c0" in s and i.mnemonic == "call":
        print(f"{i.address:08x}  {i.mnemonic} {s}")
