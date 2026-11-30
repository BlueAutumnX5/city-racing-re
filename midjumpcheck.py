r"""midjumpcheck.py - no patch may be jumped INTO (2026-11-13: the player's crash at world load, game.exe 0x00442b9d:
carlimit's `jmp cave` at 0x00442b93 covered a loop head, the loop's back-edge 0x00442bb1 -> 0x00442b96 ran the
middle of our jmp as code).

Every direct jump / call / jcc / loop in game.exe's original code (capstone with skipdata: a plain linear disassembly
stops at the first data byte and misses most targets - that is how the bug got past gen_sites.py), and every patch of
EVERY extra in the original code range: a target strictly inside bytes a patch changed is a failure, except
  * the jump comes from inside the same patched range (those instructions were replaced along with it), or
  * the patch takes the whole function over at its ENTRY (a jmp at the function's first byte, after the int3
    padding) and the jump comes from inside that function (dead code: markskeep 0x0041bad0).
"""
import os
import struct
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import capstone
from capstone.x86 import X86_OP_IMM

import racemod

TEXT0, TEXT1 = 0x00401000, 0x00568000
OK = []


def check(label, ok):
    OK.append(bool(ok))
    print(f"  {'OK ' if ok else 'BAD'} {label}")


def main():
    st = open(racemod.STOCK, "rb").read()
    md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
    md.detail = True
    md.skipdata = True
    o = racemod.va2raw(st, TEXT0)
    targets, n_ins = {}, 0
    for i in md.disasm(st[o:o + (TEXT1 - TEXT0)], TEXT0):
        if i.id == 0:
            continue
        n_ins += 1
        if (i.mnemonic.startswith("j") or i.mnemonic in ("call", "loop", "jecxz")) and i.operands \
                and i.operands[0].type == X86_OP_IMM:
            targets.setdefault(i.operands[0].imm, []).append(i.address)

    def entry_of(a):
        """the function start before a (after >= 2 int3)"""
        q = racemod.va2raw(st, a)
        while not (st[q - 1] == 0xCC and st[q - 2] == 0xCC):
            q -= 1
        return a - (racemod.va2raw(st, a) - q)

    def next_entry(a):
        q = racemod.va2raw(st, a) + 1
        while not (st[q - 1] == 0xCC and st[q - 2] == 0xCC and st[q] != 0xCC):
            q += 1
        return a + (q - racemod.va2raw(st, a))

    bad, benign, n_patches = [], 0, 0
    for name, pl in racemod.PATCHES.items():
        if not isinstance(pl, list):
            continue
        for e in pl:
            try:
                a, orig, new, d = e
            except (TypeError, ValueError):
                continue
            if not TEXT0 <= a < TEXT1:
                continue
            n_patches += 1
            for t in range(a + 1, a + len(new)):
                if t not in targets or new[t - a:] == orig[t - a:]:
                    continue
                for src in targets[t]:
                    if a <= src < a + len(new):
                        benign += 1
                        continue
                    if entry_of(a) == a and new[:1] == b"\xe9" and a <= src < next_entry(a):
                        benign += 1
                        continue
                    bad.append(f"{name} patch {a:#010x} (+{len(new)}): {src:#010x} jumps to {t:#010x}  ({d[:50]})")
    print(f"{n_ins} instructions, {len(targets)} branch targets; {n_patches} patches in the original code of "
          f"{len(racemod.PATCHES)} extras")
    check(f"no jump lands inside a patch ({benign} harmless: from inside the replaced bytes, or into a function "
          f"taken over at its entry)", not bad)
    for b in bad[:20]:
        print("     ", b)
    print()
    print(f"{sum(OK)}/{len(OK)} checks passed")
    return all(OK)


if __name__ == "__main__":
    sys.exit(0 if main() else 1)
