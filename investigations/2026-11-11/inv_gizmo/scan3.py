import sys, re
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod
from capstone import Cs, CS_ARCH_X86, CS_MODE_32
exe = open(racemod.BACKUP, "rb").read()
print(exe[0x16ea00:0x16ea40])
secs = racemod.sections(exe)
print([tuple(hex(x) for x in s[:4]) for s in secs])
md = Cs(CS_ARCH_X86, CS_MODE_32)
b, v, r, rs = secs[0][:4]
ins = list(md.disasm(exe[r:r + rs], b))
print("instructions", len(ins), hex(ins[-1].address))
def near(i, pat, w=8):
    return any(pat in y.op_str for y in ins[max(0, i - w):i + w])
nn = [hex(x.address) for i, x in enumerate(ins) if x.mnemonic == "push" and x.op_str == "0x8f" and near(i, "+ 0xe4]")]
print("SetRenderState(NORMALIZENORMALS?) sites", nn)
for a in nn:
    k = [i for i, x in enumerate(ins) if hex(x.address) == a][0]
    print("  ", [f"{y.mnemonic} {y.op_str}" for y in ins[k - 2:k + 6]])
st = [hex(x.address) for i, x in enumerate(ins) if x.mnemonic == "push" and x.op_str == "0x100" and near(i, "+ 0xb0]", 6)]
print("SetTransform(WORLD) sites", len(st), st)
# effect SetMatrix usage: ID3DXEffect::SetMatrix vtable offset 0x58? just list calls to 0x408b40
calls = [hex(x.address) for x in ins if x.mnemonic == "call" and x.op_str == "0x408b40"]
print("callers of 0x408b40 (mesh draw)", len(calls), calls)
w = [hex(x.address) for x in ins if x.mnemonic in ("rep movsd",) ]
