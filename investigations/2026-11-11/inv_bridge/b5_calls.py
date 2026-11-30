import sys, struct
sys.path.insert(0, r'D:\Projects Overflow\City Racing Work'); import racemod
exe=open(racemod.BACKUP,'rb').read(); secs=racemod.sections(exe)
def rd(va,n):
    for b,v,r,rs in secs:
        if b<=va<b+v: return exe[r+va-b:r+va-b+n]
targets=[int(a,16) for a in sys.argv[1:]]
for b,v,r,rs in secs:
    if b!=0x401000: continue
    code=exe[r:r+rs]
    for o in range(len(code)-5):
        if code[o]==0xE8:
            t=(b+o+5+struct.unpack_from('<i',code,o+1)[0])&0xffffffff
            if t in targets: print(hex(t),'called from',hex(b+o))
for a in (0x568540,0x568f58,0x5682c4):
    print(hex(a), struct.unpack('<f',rd(a,4))[0])
