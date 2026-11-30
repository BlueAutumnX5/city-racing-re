"""Do the 2008 and 2011 exes read the serialized btOptimizedBvh (MeshShape.dat) with the same layout?
Finds each exe's MeshShape loader by its '%s/MeshShape.dat' push, the deSerializeInPlace call after it, and prints
that function's field offsets. READ ONLY."""
import struct, capstone
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32); md.skipdata = True
def load(p):
    b = open(p, "rb").read(); pe = struct.unpack_from("<I", b, 0x3c)[0]; n = struct.unpack_from("<H", b, pe + 6)[0]
    opt = struct.unpack_from("<H", b, pe + 20)[0]; base = struct.unpack_from("<I", b, pe + 24 + 28)[0]
    secs = [struct.unpack_from("<8sIIII", b, pe + 24 + opt + 40 * i) for i in range(n)]
    return b, secs, base
def v2o(secs, base, va):
    for nm, vs, va0, rs, ro in secs:
        if base + va0 <= va < base + va0 + rs: return ro + va - base - va0
def o2v(secs, base, o):
    for nm, vs, va0, rs, ro in secs:
        if ro <= o < ro + rs: return base + va0 + o - ro
def dis(b, secs, base, va, n):
    o = v2o(secs, base, va); return list(md.disasm(b[o:o + n], va))
for tag, p, s in (("2008", r"D:\Projects Overflow\City Racing 2008\CityRacing.exe", 0x5aedd4),
                  ("2011", r"C:\Program Files (x86)\GameTop.com\City Racing\game.exe", 0x569590)):
    b, secs, base = load(p)
    o = b.find(b"\x68" + struct.pack("<I", s)); va = o2v(secs, base, o)
    print(f"== {tag}: MeshShape loader pushes the name at {va:#x}")
    calls = [i for i in dis(b, secs, base, va, 0x200) if i.mnemonic == "call"]
    # deSerializeInPlace = the call right after 'push 0' with 3 args (add esp, 0xc follows)
    ins = dis(b, secs, base, va, 0x200)
    for k, i in enumerate(ins):
        if i.mnemonic == "call" and k + 1 < len(ins) and ins[k + 1].op_str == "esp, 0xc" and ins[k - 3].op_str == "0":
            tgt = int(i.op_str, 16)
            print(f"   deSerializeInPlace call at {i.address:#x} -> {tgt:#x}")
            offs = set()
            for j in dis(b, secs, base, tgt, 0x180):
                for m in __import__("re").findall(r"\[(e\w\w) \+ (0x[0-9a-f]+)\]", j.op_str):
                    offs.add(int(m[1], 16))
                if j.mnemonic == "ret": break
            print("   field offsets used:", sorted(hex(x) for x in offs))
            break
