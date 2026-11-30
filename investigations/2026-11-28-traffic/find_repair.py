r"""find_repair.py - READ the factory exe: every instruction that writes the damage fields (engine +0x7fd8, wheels
+0x818c..+0x8198) or calls the perf recompute 0x004353f0, and the function each sits in (nearest 'push ebp'-style
prologue above is not reliable in this exe, so print 40 bytes of context): where does the Workshop repair live?"""
import struct
import sys

from capstone import CS_ARCH_X86, CS_MODE_32, Cs

EXE = r"C:\Users\USER\AppData\Local\Packages\Claude_pzs8sxrjxfjjc\LocalCache\Local\CityRacing-analysis\game-factory.exe"
data = open(EXE, "rb").read()
pe = struct.unpack_from("<I", data, 0x3C)[0]
nsec = struct.unpack_from("<H", data, pe + 6)[0]
opt = struct.unpack_from("<H", data, pe + 20)[0]
base = struct.unpack_from("<I", data, pe + 24 + 28)[0]
secs = []
for i in range(nsec):
    o = pe + 24 + opt + 40 * i
    name = data[o:o + 8].rstrip(b"\0").decode()
    vsz, va, rsz, roff, ch = struct.unpack_from("<IIII", data, o + 8) + (struct.unpack_from("<I", data, o + 36)[0],)
    secs.append((name, base + va, vsz, roff, rsz, ch))
md = Cs(CS_ARCH_X86, CS_MODE_32)
md.skipdata = True
WANT = ("0x7fd8", "0x818c", "0x8190", "0x8194", "0x8198")
lo, hi = (int(sys.argv[1], 16), int(sys.argv[2], 16)) if len(sys.argv) > 2 else (0, 1 << 32)
for name, va, vsz, roff, rsz, ch in secs:
    if not ch & 0x20000000:
        continue
    code = data[roff:roff + rsz]
    for ins in md.disasm(code, va):
        if not lo <= ins.address < hi:
            continue
        txt = f"{ins.mnemonic} {ins.op_str}"
        hit = any(w in ins.op_str for w in WANT) and ins.mnemonic in ("mov", "movss", "fstp", "fst", "and", "xor") \
            and ins.op_str.split(",")[0].strip().startswith(("dword ptr [", "word ptr ["))
        call = ins.mnemonic == "call" and ins.op_str in ("0x4353f0", "0x4353b0")
        if hit or call:
            print(f"{ins.address:#010x}  {txt}")
