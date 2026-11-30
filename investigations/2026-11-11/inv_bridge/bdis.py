import sys, struct
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod
from capstone import Cs, CS_ARCH_X86, CS_MODE_32
exe = open(racemod.BACKUP, "rb").read()
secs = racemod.sections(exe)
def rd(va, n):
    for b, v, r, rs in secs:
        if b <= va < b + v: return exe[r + va - b:r + va - b + n]
def f32(va): return struct.unpack('<f', rd(va,4))[0]
def f64(va): return struct.unpack('<d', rd(va,8))[0]
md = Cs(CS_ARCH_X86, CS_MODE_32)
if __name__ == "__main__":
    a, n = int(sys.argv[1], 16), int(sys.argv[2], 16)
    import re
    for i in md.disasm(rd(a, n), a):
        s = f"{i.address:08x} {i.mnemonic} {i.op_str}"
        m = re.search(r'(ss|sd|word) ptr \[(0x[0-9a-f]{6,8})\]', i.op_str)
        if m:
            va=int(m.group(2),16)
            try:
                s += f"   ; f32={f32(va):.6g}" if 'qword' not in i.op_str else f"   ; f64={f64(va):.6g}"
                if 'qword' in i.op_str: pass
            except Exception: pass
        print(s)
