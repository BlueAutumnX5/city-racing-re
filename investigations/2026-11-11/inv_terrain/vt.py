import sys, struct
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import racemod
exe = open(racemod.BACKUP, "rb").read()
secs = racemod.sections(exe)
def rd(va, n):
    for b, v, r, rs in secs:
        if b <= va < b + v: return exe[r + va - b:r + va - b + n]
for va in [int(a,16) for a in sys.argv[1:]]:
    print(hex(va), [hex(x) for x in struct.unpack("<8I", rd(va, 32))])
