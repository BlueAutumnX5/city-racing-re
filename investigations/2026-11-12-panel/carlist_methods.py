"""Inventory (2026-11-13): the traffic manager's methods and every access they make in the car-list range
(+0x28..+0x12c), following thiscall calls made on `this` one level deep."""
import sys, struct, capstone
from capstone.x86 import X86_OP_MEM, X86_OP_IMM, X86_OP_REG
sys.path.insert(0, r"D:/Projects Overflow/City Racing Work")
import racemod
b = open(racemod.BACKUP, "rb").read()
pe = struct.unpack_from("<I", b, 0x3c)[0]; opt = struct.unpack_from("<H", b, pe+20)[0]
name, vs, va, rs, ro = struct.unpack_from("<8sIIII", b, pe+24+opt)
TEXT = 0x400000 + va
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32); md.detail = True
def body(f):
    out = []
    o = ro + f - TEXT
    for i in md.disasm(b[o:o+0x3000], f):
        out.append(i)
        if i.mnemonic == "ret" and b[ro + i.address + i.size - TEXT] == 0xCC:
            break
        if i.mnemonic == "int3":
            break
    return out
MGR = 0x02649368
methods = set()
for i in md.disasm(b[ro:ro+rs], TEXT):
    pass
# call targets after mov ecx, MGR
code = b[ro:ro+rs]
pat = b"\xb9" + struct.pack("<I", MGR)
k = code.find(pat)
while k >= 0:
    for j, i in enumerate(md.disasm(code[k:k+60], TEXT + k)):
        if i.mnemonic == "call" and i.operands[0].type == X86_OP_IMM:
            methods.add(i.operands[0].imm); break
        if j > 8: break
    k = code.find(pat, k + 1)
seen = set()
todo = sorted(methods)
report = {}
while todo:
    f = todo.pop(0)
    if f in seen or not (TEXT <= f < TEXT + rs): continue
    seen.add(f)
    hits = []
    for i in body(f):
        for op in i.operands:
            if op.type == X86_OP_MEM and op.mem.base not in (0,) and i.reg_name(op.mem.base) not in ("esp",):
                d = op.mem.disp
                if 0x28 <= d <= 0x12c:
                    hits.append(f"{i.address:08x} {i.mnemonic} {i.op_str}")
        if i.mnemonic == "call" and i.operands[0].type == X86_OP_IMM and f in methods:
            t = i.operands[0].imm
            if t not in seen and t not in todo and TEXT <= t < 0x00540000:
                todo.append(t)
    if hits:
        report[f] = hits
for f in sorted(report):
    tag = "METHOD" if f in methods else "callee"
    print(f"{tag} {f:08x}: {len(report[f])}")
    for h in report[f][:40]:
        print("    ", h)
print("methods:", " ".join(f"{m:08x}" for m in sorted(methods)))
