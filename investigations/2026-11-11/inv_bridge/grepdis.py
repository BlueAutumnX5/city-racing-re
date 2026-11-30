import sys,re
from bdis import exe, secs, md
pat=re.compile(sys.argv[1]); lo=int(sys.argv[2],16); hi=int(sys.argv[3],16)
for b,v,r,rs in secs:
    if b<=lo<b+v:
        code=exe[r+lo-b:r+hi-b]
        for i in md.disasm(code, lo):
            s=f"{i.address:08x} {i.mnemonic} {i.op_str}"
            if pat.search(s): print(s)
