import struct
from capstone import CS_ARCH_X86, CS_MODE_32, Cs
EXE = r"C:\Users\USER\AppData\Local\Packages\Claude_pzs8sxrjxfjjc\LocalCache\Local\CityRacing-analysis\game-factory.exe"
d = open(EXE, "rb").read()
pe = struct.unpack_from("<I", d, 0x3C)[0]; n = struct.unpack_from("<H", d, pe + 6)[0]; o0 = pe + 24 + struct.unpack_from("<H", d, pe + 20)[0]
md = Cs(CS_ARCH_X86, CS_MODE_32)
md.skipdata = True
for i in range(n):
    vs, va, rs, ro, = struct.unpack_from("<IIII", d, o0 + 40 * i + 8)
    if not struct.unpack_from("<I", d, o0 + 40 * i + 36)[0] & 0x20000000: continue
    for ins in md.disasm(d[ro:ro + rs], 0x400000 + va):
        if "0x1ea0]" in ins.op_str or ins.op_str == "0x4363d0":
            print(hex(ins.address), ins.mnemonic, ins.op_str)

