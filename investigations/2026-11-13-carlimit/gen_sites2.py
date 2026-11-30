"""Car limit, the site table REBUILT after the player's crash (2026-11-13 17:03, game.exe 0x00442b9d).

gen_sites.py collected the game's branch targets with capstone WITHOUT skipdata: the linear disassembly stopped at
the first undecodable byte, so most targets were never seen and 20 sites whose 5 moved bytes held a LOOP HEAD passed
(the loop's back-edge then jumped into the middle of our `jmp cave`: 0x00442bb1 -> 0x00442b96 at world load).

Now:
  * every direct branch / call target in .text, skipdata on (and the moved bytes are checked against all of them)
  * per site, FORWARD window as before (site .. >= 5 bytes) if no target lands strictly inside it; otherwise a
    BACKWARD window that ENDS at the first such target T (the loop head stays where it is, original bytes) and starts
    at an earlier instruction boundary so that it covers >= 5 bytes: the loop set-up before the list `lea`. The
    window's start may itself be a target (our jmp sits there); nothing strictly inside may be
  * refused: ret, indirect jmp, CALL (a moved call returns into the cave: refused, not reasoned about), a relative
    branch whose target is strictly inside the window, a window that would reach back past the function's start
  * instruction boundaries before a site come from decoding the function from its start (after the 0xCC padding),
    checked to land exactly on the site
Output: the CL_SITES table (start, original bytes, end, instruction texts) for racemod, and a report.
"""
import re
import struct
import sys

import capstone
from capstone.x86 import X86_OP_IMM, X86_OP_MEM

sys.path.insert(0, r"D:/Projects Overflow/City Racing Work")
import racemod

b = open(racemod.STOCK, "rb").read()
pe = struct.unpack_from("<I", b, 0x3c)[0]
opt = struct.unpack_from("<H", b, pe + 20)[0]
_, vs, va, rs, ro = struct.unpack_from("<8sIIII", b, pe + 24 + opt)
TEXT, TEND = 0x400000 + va, 0x400000 + va + rs
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
md.detail = True
md.skipdata = True

SITES = [0x0043ff3e, 0x00440144, 0x0044014e, 0x00440166, 0x004401a3, 0x004401cf, 0x004401d3, 0x0044024a, 0x00440272,
         0x0044028c, 0x004402d6, 0x00440532, 0x00440f75, 0x00441ad3, 0x00441aef, 0x00441b97, 0x00441c49, 0x00441d2a,
         0x00441fc4, 0x00442024, 0x004422f3, 0x004424c0, 0x004424f4, 0x00442671, 0x00442873, 0x004429c1, 0x00442a9b,
         0x00442b11, 0x00442b93, 0x00442bcf, 0x00442bff, 0x00442c51, 0x004434a7, 0x00443a9f, 0x00443bbb,
         0x00442005, 0x0044206e]   # + audit3 (11-13 evening): the found car of the two 'a car near this point?' methods

targets = {}
for i in md.disasm(b[ro:ro + rs], TEXT):
    if i.id == 0:          # skipped data
        continue
    if (i.mnemonic.startswith("j") or i.mnemonic in ("call", "loop", "jecxz")) and i.operands \
            and i.operands[0].type == X86_OP_IMM:
        targets.setdefault(i.operands[0].imm, []).append(i.address)


def func_start(a):
    """after the nearest run of >= 2 int3 (MSVC's padding) before a"""
    o = ro + a - TEXT
    while o > ro + 1:
        if b[o - 1] == 0xCC and b[o - 2] == 0xCC:
            return TEXT + o - ro
        o -= 1
    raise RuntimeError(hex(a))


def decode_from(start, upto):
    out, a = [], start
    while a < upto + 32:
        o = ro + a - TEXT
        i = next(md.disasm(b[o:o + 16], a))
        out.append(i)
        a += i.size
    return out


def rewrite(i):
    t = f"{i.mnemonic} {i.op_str}"
    if i.address not in SITES:
        return t, False
    new = re.sub(r"\+ 0x28\]", "+ {D}]", t)
    new = re.sub(r"\+ 0x2c\]", "+ {D4}]", new)
    assert new != t, f"site {i.address:#x} has no list operand: {t}"
    return new, True


def problems(seq, lo, hi):
    why = []
    for i in seq:
        if lo < i.address < hi and i.address in targets:
            why.append(f"a branch lands on {i.address:#x} (from {', '.join(hex(s) for s in targets[i.address][:3])})")
        if i.mnemonic in ("ret", "call") or (i.mnemonic == "jmp" and i.operands[0].type == X86_OP_MEM):
            why.append(f"moves {i.mnemonic} at {i.address:#x}")
        if (i.mnemonic.startswith("j") or i.mnemonic == "loop") and i.operands and i.operands[0].type == X86_OP_IMM:
            if lo < i.operands[0].imm < hi:
                why.append(f"branch at {i.address:#x} into the moved bytes")
    return why


groups, refused, covered = [], [], set()
for s in SITES:
    if s in covered:
        continue
    f0 = func_start(s)
    code = decode_from(f0, s + 32)
    idx = {i.address: k for k, i in enumerate(code)}
    assert s in idx, f"{s:#x}: the decode from {f0:#x} does not land on the site"
    k = idx[s]
    # forward
    seq, n = [], 0
    while n < 5:
        seq.append(code[k + len(seq)])
        n += seq[-1].size
    lo, hi = s, seq[-1].address + seq[-1].size
    inside = [i.address for i in seq if lo < i.address < hi and i.address in targets]
    kind = "forward"
    if inside:
        T = min(inside)
        kind = f"backward to the loop head {T:#x}"
        kt = idx[T]
        j = kt
        while code[kt].address - code[j].address < 5:
            j -= 1
            if j < 0:
                break
        if j < 0:
            refused.append((s, ["no room before the loop head in this function"]))
            continue
        seq = code[j:kt]
        lo, hi = code[j].address, T
        assert any(i.address == s for i in seq)
    why = problems(seq, lo, hi)
    if why:
        refused.append((s, [kind] + why))
        continue
    lines = []
    for i in seq:
        t, is_site = rewrite(i)
        if is_site:
            covered.add(i.address)
        lines.append(t)
    groups.append((lo, bytes(b[ro + lo - TEXT:ro + hi - TEXT]), hi, lines, kind, s))

print(f"# {len(targets)} branch targets in .text (skipdata); {len(groups)} caves for {len(covered)} list "
      f"instructions; refused: {len(refused)}")
for s, why in refused:
    print(f"# REFUSED {s:#010x}: {why}")
for lo, orig, hi, lines, kind, s in groups:
    if kind != "forward":
        print(f"# {s:#010x}: {kind}: {lo:#010x}..{hi:#010x}  {' ; '.join(lines)}")
print("CL_SITES = [")
for lo, orig, hi, lines, kind, s in groups:
    print(f"    ({lo:#010x}, \"{orig.hex()}\", {hi:#010x}, {lines!r}),")
print("]")
print("# not covered:", [hex(s) for s in SITES if s not in covered])
