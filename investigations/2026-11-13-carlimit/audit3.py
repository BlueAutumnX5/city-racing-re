"""Car limit, audit 3 (2026-11-13 evening): loopcheck found 0x00442005 / 0x0044206e `mov eax, [ebx + edi*4 + 0x28]`
(the found car of the two "a car near this point?" functions, out-of-line blocks after the ret) - list reads the
first audit never saw. So: the whole audit again, independent of the first one.

1. methods: every function called with ecx = the manager - `mov ecx, 0x02649368` (any form) then a call; then,
   inside each method, calls whose ecx is the method's `this` (a register copied from ecx at entry, still unchanged)
   - to a fixed point
2. each method traced COMPLETELY (recursive descent over every jcc / jmp target, every out-of-line block)
3. every instruction with a memory operand displacement 0x28 .. 0x127 (the 64 slots, + any i*4) on ANY base
   register in a method - listed, and checked against CL_SITES
4. every absolute address MGR + 0x28 .. MGR + 0x127 anywhere in .text (skipdata sweep)
"""
import struct
import sys

import capstone
from capstone.x86 import X86_OP_IMM, X86_OP_MEM, X86_OP_REG

sys.path.insert(0, r"D:/Projects Overflow/City Racing Work")
import racemod

MGR = racemod.TRAFFIC_MGR
st = open(racemod.STOCK, "rb").read()
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
md.detail = True
TEXT0, TEXT1 = 0x00401000, 0x00568000


def ins_at(a):
    o = racemod.va2raw(st, a)
    return next(md.disasm(st[o:o + 16], a))


def trace(f0):
    seen, todo = {}, [f0]
    while todo:
        a = todo.pop()
        while a not in seen and TEXT0 <= a < TEXT1:
            i = ins_at(a)
            seen[a] = i
            if i.mnemonic in ("ret", "int3"):
                break
            if i.mnemonic.startswith("j") or i.mnemonic in ("loop", "jecxz"):
                if i.operands and i.operands[0].type == X86_OP_IMM:
                    todo.append(i.operands[0].imm)
                if i.mnemonic == "jmp":
                    break
            a += i.size
    return seen


# 1a: direct method calls: `mov ecx, MGR` ... call (within a few instructions, ecx unchanged)
sweep = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
sweep.detail = True
sweep.skipdata = True
o = racemod.va2raw(st, TEXT0)
code = list(sweep.disasm(st[o:o + (TEXT1 - TEXT0)], TEXT0))
methods, absolute = set(), []
for k, i in enumerate(code):
    if i.id == 0:
        continue
    if i.mnemonic == "mov" and i.op_str.startswith("ecx, ") and i.op_str.endswith(f"{MGR:#x}"):
        for j in code[k + 1:k + 12]:
            if j.id == 0:
                break
            if j.mnemonic == "call":
                if j.operands[0].type == X86_OP_IMM:
                    methods.add(j.operands[0].imm)
                break
            if "ecx" in j.op_str.split(",")[0] and j.mnemonic not in ("push", "cmp", "test"):
                break
    for op in i.operands:
        if op.type == X86_OP_MEM and op.mem.base == 0 and op.mem.index == 0:
            d = op.mem.disp & 0xFFFFFFFF
            if MGR + 0x28 <= d < MGR + 0x128:
                absolute.append((i.address, f"{i.mnemonic} {i.op_str}"))
        if op.type == X86_OP_IMM and MGR + 0x28 <= (op.imm & 0xFFFFFFFF) < MGR + 0x128:
            absolute.append((i.address, f"{i.mnemonic} {i.op_str}"))

# 1b: methods calling methods with this
changed = True
while changed:
    changed = False
    for m in list(methods):
        body = trace(m)
        this = {"ecx"}
        for a in sorted(body):
            i = body[a]
            if i.mnemonic == "mov" and len(i.operands) == 2 and i.operands[0].type == X86_OP_REG \
                    and i.operands[1].type == X86_OP_REG and i.reg_name(i.operands[1].reg) in this:
                this.add(i.reg_name(i.operands[0].reg))
        for a in sorted(body):
            i = body[a]
            if i.mnemonic == "call" and i.operands[0].type == X86_OP_IMM:
                # the instruction before sets ecx from a this-register?
                prev = [body[p] for p in sorted(body) if p < a][-3:]
                for p in reversed(prev):
                    if p.mnemonic == "mov" and p.op_str.startswith("ecx, ") and p.op_str[5:] in this:
                        t = i.operands[0].imm
                        if t not in methods:
                            methods.add(t)
                            changed = True
                        break
                    if p.op_str.startswith("ecx"):
                        break

listed = {s for s0, _, _, lines in racemod.CL_SITES for s in [s0]}
covered = set()
for s0, orig, end, lines in racemod.CL_SITES:
    a = s0
    while a < end:
        i = ins_at(a)
        covered.add(a)
        a += i.size
covered |= {0x004400F4, 0x0043FF39, 0x00442DE2, 0x00442E3C}

hits = []
for m in sorted(methods):
    for a, i in sorted(trace(m).items()):
        for op in i.operands:
            if op.type == X86_OP_MEM and op.mem.base != 0:
                d = op.mem.disp & 0xFFFFFFFF
                if 0x28 <= d < 0x128 and i.reg_name(op.mem.base) not in ("esp", "ebp") or \
                        (0x28 <= d < 0x128 and i.reg_name(op.mem.base) == "ebp"):
                    hits.append((m, a, f"{i.mnemonic} {i.op_str}", a in covered))
print(f"{len(methods)} manager methods: " + ", ".join(hex(m) for m in sorted(methods)))
print(f"\nmemory operands +0x28..+0x127 in methods ({len(hits)}), [covered by a carlimit site?]:")
for m, a, t, c in hits:
    print(f"  {'site' if c else 'NOT ':4s} {m:#010x} {a:#010x}  {t}")
print(f"\nabsolute MGR+0x28..+0x127 anywhere: {len(absolute)}")
for a, t in absolute:
    print(f"  {a:#010x}  {t}")
