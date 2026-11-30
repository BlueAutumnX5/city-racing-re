"""Car limit, build step 2 (2026-11-13): generate the 37 list-site caves ONCE from the stock exe and print them as a
Python table for racemod (racemod then needs only keystone, like every other extra).

Per site: the instructions from the site until >= 5 bytes are covered (a jmp rel32 goes there); REFUSED if any branch
of the function (or any function) lands inside those bytes after the first, if the function has an indirect jump
(jump table), or if a moved instruction is a relative branch/call whose target is inside the moved bytes. Only the
audited list operands are rewritten: `[r + 0x28]` -> `[r + {D}]`, `[r + 0x2c]` -> `[r + {D4}]`, `[r + i*4 + 0x28]` ->
`[r + i*4 + {D}]` with D = LIST - MANAGER (r is the manager at every site: audit2). Everything else is copied by its
text (capstone -> keystone; jcc / call keep their absolute targets)."""
import sys, struct, re, capstone
from capstone.x86 import X86_OP_MEM, X86_OP_IMM
sys.path.insert(0, r"D:/Projects Overflow/City Racing Work")
import racemod

b = open(racemod.BACKUP, "rb").read()
pe = struct.unpack_from("<I", b, 0x3c)[0]; opt = struct.unpack_from("<H", b, pe + 20)[0]
name, vs, va, rs, ro = struct.unpack_from("<8sIIII", b, pe + 24 + opt)
TEXT, TEND = 0x400000 + va, 0x400000 + va + rs
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32); md.detail = True

SITES = [0x0043ff3e, 0x00440144, 0x0044014e, 0x00440166, 0x004401a3, 0x004401cf, 0x004401d3, 0x0044024a, 0x00440272,
         0x0044028c, 0x004402d6, 0x00440532, 0x00440f75, 0x00441ad3, 0x00441aef, 0x00441b97, 0x00441c49, 0x00441d2a,
         0x00441fc4, 0x00442024, 0x004422f3, 0x004424c0, 0x004424f4, 0x00442671, 0x00442873, 0x004429c1, 0x00442a9b,
         0x00442b11, 0x00442b93, 0x00442bcf, 0x00442bff, 0x00442c51, 0x004434a7, 0x00443a9f, 0x00443bbb]
assert len(SITES) == 35  # + the cap 0x004400f4 and the memset size 0x0043ff39: 37

# every relative branch target in .text (any function may jump into another's middle in theory)
targets = set()
indirect = []
for i in md.disasm(b[ro:ro + rs], TEXT):
    if (i.mnemonic.startswith("j") or i.mnemonic == "call") and i.operands and i.operands[0].type == X86_OP_IMM:
        targets.add(i.operands[0].imm)
    elif i.mnemonic == "jmp" and i.operands and i.operands[0].type == X86_OP_MEM:
        indirect.append(i.address)


def at(a, n=16):
    o = ro + a - TEXT
    return next(md.disasm(b[o:o + n], a))


def rewrite(i):
    t = f"{i.mnemonic} {i.op_str}"
    if i.address not in SITES:
        return t, False
    new = re.sub(r"\+ 0x28\]", "+ {D}]", t)
    new = re.sub(r"\+ 0x2c\]", "+ {D4}]", new)
    assert new != t, f"site {i.address:#x} has no list operand: {t}"
    return new, True


groups, refused, covered = [], [], set()
for s in SITES:
    if s in covered:
        continue
    seq, n = [], 0
    a = s
    while n < 5:
        i = at(a)
        seq.append(i)
        n += i.size
        a += i.size
    end = a
    why = []
    for i in seq[1:]:
        if i.address in targets:
            why.append(f"a branch lands on {i.address:#x}")
    for i in seq:
        if i.mnemonic in ("ret",) or (i.mnemonic == "jmp" and i.operands[0].type == X86_OP_MEM):
            why.append(f"moves {i.mnemonic} at {i.address:#x}")
        if (i.mnemonic.startswith("j") or i.mnemonic == "call") and i.operands[0].type == X86_OP_IMM:
            if s < i.operands[0].imm < end:
                why.append(f"branch at {i.address:#x} into the moved bytes")
    near_ind = [x for x in indirect if s - 0x400 < x < s + 0x400]
    if why:
        refused.append((s, why))
        continue
    lines = []
    for i in seq:
        t, is_site = rewrite(i)
        covered.add(i.address) if is_site else None
        lines.append(t)
    groups.append((s, bytes(b[ro + s - TEXT:ro + end - TEXT]), end, lines, near_ind))

print(f"# {len(groups)} caves for {len(covered)} list instructions; refused: {len(refused)}")
for s, why in refused:
    print(f"# REFUSED {s:#010x}: {why}")
print("CL_SITES = [")
for s, orig, end, lines, near in groups:
    print(f"    ({s:#010x}, \"{orig.hex()}\", {end:#010x}, {lines!r}),")
print("]")
missing = [hex(s) for s in SITES if s not in covered]
print("# not covered:", missing)
