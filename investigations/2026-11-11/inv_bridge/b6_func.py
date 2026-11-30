import sys, struct
sys.path.insert(0, r'D:\Projects Overflow\City Racing Work'); import racemod
exe=open(racemod.BACKUP,'rb').read(); secs=racemod.sections(exe)
b,v,r,rs=[s for s in secs if s[0]==0x401000][0]
code=exe[r:r+rs]
def start(va):
    o=va-b
    while o>0:
        if code[o-1]==0xCC and code[o]!=0xCC: return b+o
        o-=1
def callers(t):
    out=[]
    for o in range(len(code)-5):
        if code[o]==0xE8 and (b+o+5+struct.unpack_from('<i',code,o+1)[0])&0xffffffff==t: out.append(b+o)
    return out
for a in sys.argv[1:]:
    va=int(a,16); s=start(va)
    print(hex(va),'in func',hex(s),'callers',[hex(c) for c in callers(s)],'callers-of-callers:',[(hex(c),hex(start(c))) for c in callers(s)])
