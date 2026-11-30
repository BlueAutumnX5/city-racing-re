import sys
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod
from capstone import Cs, CS_ARCH_X86, CS_MODE_32
exe = open(racemod.BACKUP, "rb").read()
secs = racemod.sections(exe)
b, v, r, rs = secs[0][:4]
md = Cs(CS_ARCH_X86, CS_MODE_32)
md.skipdata = True
ins = list(md.disasm(exe[r:r + rs], b))
print("instructions", len(ins), hex(ins[-1].address))
idx = {x.address: i for i, x in enumerate(ins)}
def show(a, before=6, after=4):
    i = idx.get(a)
    if i is None: print("no", hex(a)); return
    for y in ins[i - before:i + after]: print(f"   {y.address:08x} {y.mnemonic} {y.op_str}")
# slot-11 shadow list +0x1b8 / count +0x178 readers
for x in ins:
    if ("+ 0x1b8]" in x.op_str or "+ 0x178]" in x.op_str) and x.mnemonic in ("mov", "cmp"):
        print("slot11 ref", hex(x.address), x.mnemonic, x.op_str)
# SetTransform world sites
st = []
for i, x in enumerate(ins):
    if x.mnemonic == "push" and x.op_str == "0x100" and any("+ 0xb0]" in y.op_str for y in ins[max(0, i-6):i+6]):
        st.append(x.address)
print("SetTransform(WORLD)", [hex(a) for a in st])
for a in st:
    print(hex(a)); show(a, 4, 3)
nn = [x.address for i, x in enumerate(ins) if x.mnemonic == "push" and x.op_str == "0x8f" and any("+ 0xe4]" in y.op_str for y in ins[max(0, i-6):i+6])]
print("NORMALIZENORMALS", [hex(a) for a in nn])
for a in nn: show(a, 2, 2)
# writes into an object's matrix from a Bullet motion state: look for getWorldTransform-like copies into [reg+0x30] near +0xc0c
syncs = [x.address for i, x in enumerate(ins) if "+ 0xc0c]" in x.op_str]
print("body +0xc0c refs", len(syncs), [hex(a) for a in syncs][:80])
# mouse wheel in game wndproc
mw = [hex(x.address) for x in ins if x.mnemonic == "cmp" and x.op_str.endswith(", 0x20a")]
print("cmp 0x20a", mw)
