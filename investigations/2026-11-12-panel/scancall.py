import sys, struct, capstone
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod
b = open(racemod.BACKUP, "rb").read()
pe = struct.unpack_from("<I", b, 0x3c)[0]
opt = struct.unpack_from("<H", b, pe + 20)[0]
name, vs, va, rs, ro = struct.unpack_from("<8sIIII", b, pe + 24 + opt)
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32); md.skipdata = True
want = [int(x, 16) for x in sys.argv[1:]]
for i in md.disasm(b[ro:ro + rs], 0x400000 + va):
    if i.mnemonic in ("call", "jmp") and i.op_str.startswith("0x") and int(i.op_str, 16) in want:
        print(f"{i.address:08x} {i.mnemonic} {i.op_str}")
