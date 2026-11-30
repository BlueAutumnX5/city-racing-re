"""Car-limit audit step 1 (2026-11-13): every function that runs with `this` = the traffic manager 0x02649368, found
from the `mov ecx, 0x2649368; ... call` sites and followed through thiscall calls made on `this`; inside each one the
registers holding `this` are tracked linearly (mov r, <this reg>; ecx at entry), and every memory access
[this + disp] with disp in +0x28..+0x12f (the car list, count +0x128, target +0x12c) is listed, plus any lea of such
an address and any use of `this` with an index register in that range."""
import sys, struct, capstone
from capstone.x86 import X86_OP_MEM, X86_OP_IMM, X86_OP_REG
sys.path.insert(0, r"D:/Projects Overflow/City Racing Work")
import racemod

b = open(racemod.BACKUP, "rb").read()
pe = struct.unpack_from("<I", b, 0x3c)[0]; opt = struct.unpack_from("<H", b, pe + 20)[0]
name, vs, va, rs, ro = struct.unpack_from("<8sIIII", b, pe + 24 + opt)
TEXT, TEND = 0x400000 + va, 0x400000 + va + rs
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32); md.detail = True
MGR = 0x02649368
LO, HI = 0x28, 0x130
CLOBBER = {"eax", "ecx", "edx"}


def insns(f, limit=0x4000):
    o = ro + f - TEXT
    out = []
    for i in md.disasm(b[o:o + limit], f):
        out.append(i)
        nxt = ro + i.address + i.size - TEXT
        if i.mnemonic in ("ret", "jmp") and (b[nxt] == 0xCC or b[nxt:nxt + 2] == b"\x8d\x49"):
            # a function usually ends at ret/jmp followed by int3 padding (a jmp table may follow: stop anyway)
            if i.mnemonic == "ret" or b[nxt] == 0xCC:
                break
    return out


def writes(i):
    """registers this instruction writes (approx.: first operand if reg, for most data instructions)"""
    w = set()
    if i.mnemonic in ("cmp", "test", "push", "jmp", "ret") or i.mnemonic.startswith("j"):
        return w
    if i.operands and i.operands[0].type == X86_OP_REG:
        w.add(i.reg_name(i.operands[0].reg))
    if i.mnemonic in ("rep stosd", "rep movsd", "pop"):
        pass
    if i.mnemonic == "pop" and i.operands:
        w.add(i.reg_name(i.operands[0].reg))
    return w


methods = {}
code = b[ro:ro + rs]
pat = b"\xb9" + struct.pack("<I", MGR)
k = code.find(pat)
while k >= 0:
    for j, i in enumerate(md.disasm(code[k:k + 80], TEXT + k)):
        if i.mnemonic == "call" and i.operands[0].type == X86_OP_IMM:
            methods.setdefault(i.operands[0].imm, set()).add(TEXT + k)
            break
        if i.mnemonic in ("ret", "jmp") or (j and i.mnemonic == "mov" and i.op_str.startswith("ecx,")):
            break
    k = code.find(pat, k + 1)

todo = sorted(methods)
done, report, internal = set(), {}, {}
while todo:
    f = todo.pop(0)
    if f in done or not (TEXT <= f < TEND):
        continue
    done.add(f)
    this = {"ecx"}
    hits = []
    for i in insns(f):
        # accesses through a this register
        for op in i.operands:
            if op.type == X86_OP_MEM and op.mem.base and i.reg_name(op.mem.base) in this:
                d = op.mem.disp
                if LO <= d < HI or (op.mem.index and d < HI and d >= 0):
                    hits.append(f"{i.address:08x}  {i.mnemonic} {i.op_str}")
            if op.type == X86_OP_MEM and op.mem.base == 0 and MGR + LO <= (op.mem.disp & 0xFFFFFFFF) < MGR + HI:
                hits.append(f"{i.address:08x}  {i.mnemonic} {i.op_str}   (absolute)")
        if i.mnemonic == "call":
            if "ecx" in this and i.operands[0].type == X86_OP_IMM:
                t = i.operands[0].imm
                internal.setdefault(t, set()).add(f)
                if t not in done:
                    todo.append(t)
            this -= CLOBBER
            continue
        # track this
        if i.mnemonic == "mov" and len(i.operands) == 2 and i.operands[0].type == X86_OP_REG:
            dst = i.reg_name(i.operands[0].reg)
            src = i.operands[1]
            if src.type == X86_OP_REG and i.reg_name(src.reg) in this:
                this.add(dst)
                continue
            if src.type == X86_OP_IMM and src.imm == MGR:
                this.add(dst)
                continue
            this.discard(dst)
            continue
        for r in writes(i):
            this.discard(r)
    if hits:
        report[f] = hits

for f in sorted(report):
    how = "method (called with ecx = manager from " + ", ".join(f"{a:08x}" for a in sorted(methods[f])[:4]) + \
        (" ..." if len(methods[f]) > 4 else "") + ")" if f in methods else \
        "called on this from " + ", ".join(f"{a:08x}" for a in sorted(internal.get(f, ())))
    print(f"\n{f:08x}  {how}")
    for h in report[f]:
        print("   ", h)
print(f"\nfunctions with `this` = manager: {len(done)}; with list/count accesses: {len(report)}")
print("all:", " ".join(f"{x:08x}" for x in sorted(done)))
