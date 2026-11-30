import sys, struct
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod
from capstone import Cs, CS_ARCH_X86, CS_MODE_32
exe = open(racemod.BACKUP, "rb").read()
secs = racemod.sections(exe)
def rd(va, n):
    for b, v, r, rs in secs:
        if b <= va < b + v: return exe[r + va - b:r + va - b + n]
def f32(va): return struct.unpack('<f', rd(va, 4))[0]
def u32(va): return struct.unpack('<I', rd(va, 4))[0]
md = Cs(CS_ARCH_X86, CS_MODE_32)
def dis(a, n):
    for i in md.disasm(rd(a, n), a): print(f"{i.address:08x} {i.mnemonic} {i.op_str}")
def text():
    b, v, r, rs = secs[0]
    return b, exe[r:r+rs]
def calls_to(t):
    b, d = text(); out = []
    for i in range(len(d)-5):
        if d[i] in (0xe8, 0xe9):
            rel = struct.unpack('<i', d[i+1:i+5])[0]
            if b + i + 5 + rel == t: out.append((b+i, d[i]))
    return out
def imm_refs(val):
    b, d = text(); pat = struct.pack('<I', val); out = []; i = d.find(pat)
    while i >= 0: out.append(b+i); i = d.find(pat, i+1)
    return out
if __name__ == '__main__':
    cmd = sys.argv[1]
    if cmd == 'dis': dis(int(sys.argv[2], 16), int(sys.argv[3], 16))
    elif cmd == 'calls':
        for a, k in calls_to(int(sys.argv[2], 16)): print(hex(a), 'call' if k == 0xe8 else 'jmp')
    elif cmd == 'refs':
        for a in imm_refs(int(sys.argv[2], 16)): print(hex(a))
    elif cmd == 'f32':
        for s in sys.argv[2:]: print(s, f32(int(s, 16)))
    elif cmd == 'secs':
        for s in secs: print([hex(x) for x in s])
