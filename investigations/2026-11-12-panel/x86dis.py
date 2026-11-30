import sys, struct, capstone
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod
b = open(racemod.BACKUP, "rb").read()
pe = struct.unpack_from("<I", b, 0x3c)[0]
n = struct.unpack_from("<H", b, pe + 6)[0]
opt = struct.unpack_from("<H", b, pe + 20)[0]
secs = [struct.unpack_from("<8sIIII", b, pe + 24 + opt + 40 * i) for i in range(n)]
def off(va):
    rva = va - 0x400000
    for name, vs, va_, rs, ro in secs:
        if va_ <= rva < va_ + max(vs, rs):
            return rva - va_ + ro
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
a, e = int(sys.argv[1], 16), int(sys.argv[2], 16)
for i in md.disasm(b[off(a):off(e)], a):
    print(f"{i.address:08x}  {i.bytes.hex():24} {i.mnemonic} {i.op_str}")
