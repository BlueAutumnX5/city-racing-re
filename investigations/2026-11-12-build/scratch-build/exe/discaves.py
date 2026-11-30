"""Disassemble the three new extras' caves and list every branch target that leaves its cave."""
import sys
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod as R
from capstone import Cs, CS_ARCH_X86, CS_MODE_32
md = Cs(CS_ARCH_X86, CS_MODE_32)
show = len(sys.argv) > 1
for n in ("tallland", "linkpath", "objup"):
    for va, o, nw, w in R.PATCHES[n]:
        if va < R.HL_VA or "data" in w or "K =" in w or "limits" in w or "+-10" in w:
            continue
        print(f"== {n} {va:#x} {w}")
        ins = list(md.disasm(nw, va))
        assert sum(i.size for i in ins) == len(nw), "undecodable tail"
        for i in ins:
            if show:
                print(f"   {i.address:08x} {i.mnemonic} {i.op_str}")
            if i.mnemonic.startswith("j") or i.mnemonic == "call":
                try:
                    t = int(i.op_str, 16)
                except ValueError:
                    continue
                if not (va <= t < va + len(nw)):
                    print(f"   leaves: {i.address:#x} {i.mnemonic} {t:#x}")
