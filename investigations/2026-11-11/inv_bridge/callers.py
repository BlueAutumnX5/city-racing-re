import sys, struct
from bdis import exe, secs, rd, md
targets=[int(a,16) for a in sys.argv[1:]]
for b,v,r,rs in secs:
    data=exe[r:r+min(v,rs)]
    for i in range(len(data)-5):
        if data[i]==0xE8 or data[i]==0xE9:
            t=b+i+5+struct.unpack('<i',data[i+1:i+5])[0]
            if t in targets: print(hex(t), hex(b+i), 'call' if data[i]==0xE8 else 'jmp')
