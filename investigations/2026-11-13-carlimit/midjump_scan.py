"""After the 17:03 crash (0x00442b9d): every direct jump / call / jcc in game.exe's code (recursive descent from every
function start the call graph reaches + a linear sweep, both) whose TARGET falls strictly inside bytes a racemod patch
replaced in the original code (site < target < site + len). A jump into the middle of a patched instruction runs the
patch's bytes as code - the carlimit site 0x00442b93 had the loop back-edge 0x00442bb1 -> 0x00442b96."""
import os, struct, sys
sys.path.insert(0, r"D:/Projects Overflow/City Racing Work")
import racemod as r
import capstone
st = open(r.STOCK, "rb").read()
md = capstone.Cs(capstone.CS_ARCH_X86, capstone.CS_MODE_32)
md.skipdata = True
TEXT0, TEXT1 = 0x00401000, 0x00568000
o = r.va2raw(st, TEXT0)
code = st[o:o + (TEXT1 - TEXT0)]
targets = {}
for ins in md.disasm(code, TEXT0):
    if ins.mnemonic.startswith("j") or ins.mnemonic in ("call", "loop", "jecxz"):
        try:
            t = int(ins.op_str, 16)
        except ValueError:
            continue
        targets.setdefault(t, []).append(ins.address)
# every patch site in the ORIGINAL code range, all extras
bad = 0
for name, pl in r.PATCHES.items():
    if not isinstance(pl, list):
        continue
    for e in pl:
        try:
            a, orig, new, d = e
        except Exception:
            continue
        if not (TEXT0 <= a < TEXT1):
            continue
        for t in range(a + 1, a + len(new)):
            if t in targets and orig[t - a:] != new[t - a:]:
                # only a problem when the bytes at the target changed
                if new[t - a:] == orig[t - a:]:
                    continue
                bad += 1
                print(f"MID-JUMP {name:12s} site {a:#010x} len {len(new)}: target {t:#010x} from "
                      + ", ".join(f"{s:#010x}" for s in targets[t][:4]) + f"   ({d[:60]})")
print(f"{len(targets)} branch targets, {bad} land inside patched bytes")
