r"""dis.py <from hex> <to hex> - disassemble the factory exe between two addresses (read only)."""
import struct
import sys

from capstone import CS_ARCH_X86, CS_MODE_32, Cs

EXE = r"C:\Users\USER\AppData\Local\Packages\Claude_pzs8sxrjxfjjc\LocalCache\Local\CityRacing-analysis\game-factory.exe"
data = open(EXE, "rb").read()
pe = struct.unpack_from("<I", data, 0x3C)[0]
nsec = struct.unpack_from("<H", data, pe + 6)[0]
opt = struct.unpack_from("<H", data, pe + 20)[0]
base = struct.unpack_from("<I", data, pe + 24 + 28)[0]
lo, hi = int(sys.argv[1], 16), int(sys.argv[2], 16)
for i in range(nsec):
    o = pe + 24 + opt + 40 * i
    vsz, va, rsz, roff = struct.unpack_from("<IIII", data, o + 8)
    if base + va <= lo < base + va + rsz:
        off = roff + lo - (base + va)
        md = Cs(CS_ARCH_X86, CS_MODE_32)
        for ins in md.disasm(data[off:off + (hi - lo)], lo):
            print(f"{ins.address:#010x}  {ins.mnemonic:6} {ins.op_str}")
        break
