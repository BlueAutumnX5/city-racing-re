"""Scan (2026-11-13): every instruction that may touch the traffic manager's 64-slot car list (0x02649368: list +0x28,
count +0x128, target +0x12c)."""
import sys, struct, capstone
from capstone.x86 import X86_OP_MEM, X86_OP_IMM
sys.path.insert(0, r"D:/Projects Overflow/City Racing Work")
import racemod
b = open(racemod.BACKUP, "rb").read()
pe = struct.unpack_from("<I", b, 0x3c)[0]; opt = struct.unpack_from("<H", b, pe+20)[0]
name, vs, va, rs, ro = struct.unpack_from("<8sIIII", b, pe+24+opt)
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32); md.detail = True; md.skipdata = True
MGR = 0x02649368
absr, rel_list, rel_cnt, imm_mgr, cmp40 = [], [], [], [], []
for i in md.disasm(b[ro:ro+rs], 0x400000+va):
    if i.mnemonic == ".byte":
        continue
    for op in i.operands:
        if op.type == X86_OP_MEM:
            d = op.mem.disp & 0xFFFFFFFF
            if MGR <= d < MGR + 0x140 and op.mem.base == 0:
                absr.append(i)
            elif d == 0x28 and op.mem.index != 0 and op.mem.scale == 4:
                rel_list.append(i)
            elif d in (0x128, 0x12c) and op.mem.base != 0:
                rel_cnt.append(i)
        elif op.type == X86_OP_IMM and MGR <= (op.imm & 0xFFFFFFFF) < MGR + 0x140:
            imm_mgr.append(i)
    if i.mnemonic == "cmp" and i.op_str.endswith(", 0x40"):
        cmp40.append(i)
pr = lambda t, L: (print(f"--- {t}: {len(L)}"), [print(f"  {x.address:08x} {x.mnemonic} {x.op_str}") for x in L])
pr("absolute into the manager", absr); pr("imm = manager address", imm_mgr)
pr("[r + i*4 + 0x28]", rel_list); pr("[r + 0x128/0x12c]", rel_cnt)
