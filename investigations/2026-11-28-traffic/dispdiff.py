import struct
from capstone import CS_ARCH_X86, CS_MODE_32, Cs
def fb(path, va, n):
    d = open(path, "rb").read()
    pe = struct.unpack_from("<I", d, 0x3C)[0]; k = struct.unpack_from("<H", d, pe + 6)[0]; o0 = pe + 24 + struct.unpack_from("<H", d, pe + 20)[0]
    for i in range(k):
        vs, sva, rs, ro = struct.unpack_from("<IIII", d, o0 + 40 * i + 8)
        if 0x400000 + sva <= va < 0x400000 + sva + rs:
            return d[ro + va - 0x400000 - sva: ro + va - 0x400000 - sva + n]
md = Cs(CS_ARCH_X86, CS_MODE_32)
for p in (r"C:\Users\USER\AppData\Local\Packages\Claude_pzs8sxrjxfjjc\LocalCache\Local\CityRacing-analysis\game-factory.exe", r"C:\Program Files (x86)\GameTop.com\City Racing RE\game.exe"):
    print("==", p[-30:])
    for i in md.disasm(fb(p, 0x43FA90, 0x26), 0x43FA90):
        print(f"  {i.address:#x} {i.mnemonic} {i.op_str}")
