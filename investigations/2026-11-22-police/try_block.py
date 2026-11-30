"""try_block.py - the racerchase block run INSIDE a loaded racemod (nothing written to racemod.py): assembles, fits,
and every hook lands on its door's first instruction."""
import sys

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod  # noqa: E402
from capstone import Cs, CS_ARCH_X86, CS_MODE_32  # noqa: E402

src = open(r"D:\Projects Overflow\City Racing Work\investigations\2026-11-22-police\racerchase_block.py").read()
exec(compile(src, "racerchase_block", "exec"), racemod.__dict__)
pl = racemod.PATCHES["racerchase"]
md = Cs(CS_ARCH_X86, CS_MODE_32)
cave_at, _, blob, desc = pl[0]
print(f"{desc}: cave {cave_at:#x}, {len(blob)} bytes (gap {racemod.PC_END - cave_at})")
want_first = {0x0043FAA1: "call", 0x0043FACA: "call", 0x00441BB7: "cmp", 0x0043A851: "cmp", 0x00421387: "cmp",
              0x0042139C: "cmp", 0x0043CCBF: "cmp", 0x00423346: "cmp"}
ok = True
for site, orig, new, d in pl[1:]:
    ins = next(md.disasm(new, site))
    line = f"  {site:#x} {orig.hex():20s} -> {new.hex():20s} {ins.mnemonic} {ins.op_str}"
    if ins.mnemonic in ("jmp", "call") and site in want_first:
        tgt = int(ins.op_str, 16)
        door = next(md.disasm(blob[tgt - cave_at:tgt - cave_at + 16], tgt))
        line += f"   door: {door.mnemonic} {door.op_str}"
        if not door.mnemonic.startswith(want_first[site]):
            ok = False
            line += "   <-- WRONG"
        assert len(new) == len(orig), "same length"
    print(line)
print("all doors land right" if ok else "SOMETHING IS OFF")
