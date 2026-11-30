import sys, os, re, struct, collections
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod, crpak
from capstone import Cs, CS_ARCH_X86, CS_MODE_32
exe = open(racemod.BACKUP, "rb").read()
print("BACKUP", racemod.BACKUP)
for s in [b"Scaled", b"btScaled", b"LocalScaling", b"Bvh", b"btBvhTriangleMeshShape", b"btCompoundShape", b"btConvexHull", b"BVHTRIANGLEMESH", b"SCALED"]:
    print(s, [hex(m.start()) for m in re.finditer(re.escape(s), exe)][:6])

secs = racemod.sections(exe)
md = Cs(CS_ARCH_X86, CS_MODE_32)
# find SetRenderState(D3DRS_NORMALIZENORMALS=0x8f) : push imm; push 0x8f; ... call [reg+0xe4]
text = [s for s in secs if s[0] == 0x401000] or secs[:1]
b, v, r, rs = text[0]
code = exe[r:r + rs]
ins = list(md.disasm(code, b))
hits = []
for i, x in enumerate(ins):
    if x.mnemonic == "push" and x.op_str in ("0x8f",):
        for y in ins[i:i + 8]:
            if y.mnemonic == "call" and "0xe4]" in y.op_str:
                hits.append((hex(x.address), ins[i - 1].op_str if i else "", hex(y.address)))
                break
print("NORMALIZENORMALS sites", hits)
# SetTransform(WORLD) sites: push 0x100 then call [reg+0xb0]
st = []
for i, x in enumerate(ins):
    if x.mnemonic == "push" and x.op_str == "0x100":
        for y in ins[i:i + 6]:
            if y.mnemonic == "call" and "0xb0]" in y.op_str:
                st.append(hex(x.address)); break
print("SetTransform(WORLD) sites", len(st), st[:40])

# mesh sizes of models placed
FACT = r"D:\Projects Overflow\City Racing RE backups\2026-09-20_original-native\Data"
ents, _ = crpak.read_index(os.path.join(FACT, "World.hdr"))
ws = {n.replace("\\", "/").lower(): s for n, s, o in ents}
oents, _ = crpak.read_index(os.path.join(FACT, "Objects.hdr"))
blob = open(os.path.join(FACT, "Objects.pak"), "rb").read()
objs = {n: crpak.xor80(blob[o:o+s]).decode("latin-1") for n, s, o in oents}
fam = collections.defaultdict(list)
for n, t in objs.items():
    if not n.startswith("Data/Static/"): continue
    meshes = re.findall(r"(?:Mesh File Name:|Add Mesh Data:)\s+(?:\d+\s+)?(\S.*?\.msh)", t)
    tot = sum(ws.get(m.replace("\\", "/").lower(), 0) for m in meshes)
    fam[n.split("/")[2]].append((tot, n, len(meshes)))
for k, lst in sorted(fam.items()):
    lst.sort()
    print(f"{k:12s} models {len(lst):3d} mesh bytes min {lst[0][0]:8d} median {lst[len(lst)//2][0]:8d} max {lst[-1][0]:8d} ({lst[-1][1]})  parts max {max(x[2] for x in lst)}")
