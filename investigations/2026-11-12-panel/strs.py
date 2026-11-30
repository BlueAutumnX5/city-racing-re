import sys, struct, capstone, re
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod
b = open(racemod.BACKUP, "rb").read()
pe = struct.unpack_from("<I", b, 0x3c)[0]; n = struct.unpack_from("<H", b, pe + 6)[0]; opt = struct.unpack_from("<H", b, pe + 20)[0]
secs = [struct.unpack_from("<8sIIII", b, pe + 24 + opt + 40 * i) for i in range(n)]
def off(va):
    r = va - 0x400000
    for nm, vs, v, rs, ro in secs:
        if v <= r < v + max(vs, rs): return r - v + ro
def cstr(va):
    o = off(va)
    if o is None: return None
    e = b.find(b"\0", o, o + 120)
    s = b[o:e]
    return s.decode("latin-1") if e > o and all(32 <= c < 127 for c in s) else None
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32); md.skipdata = True
a, e = int(sys.argv[1], 16), int(sys.argv[2], 16)
for i in md.disasm(b[off(a):off(e)], a):
    for h in re.findall(r"0x[0-9a-f]{6,7}", i.op_str):
        s = cstr(int(h, 16))
        if s and len(s) > 3: print(f"{i.address:08x} {i.mnemonic} {i.op_str[:40]:40} '{s}'")
    if "esi + 0x" in i.op_str and i.mnemonic == "mov" and i.op_str.startswith("dword ptr [esi"):
        print(f"{i.address:08x} {i.mnemonic} {i.op_str}")
