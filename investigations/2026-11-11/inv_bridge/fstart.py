import sys
from bdis import rd
for a in sys.argv[1:]:
    va=int(a,16)
    b=rd(va-0x3000,0x3000)
    # last occurrence of CC CC followed by non-CC
    i=len(b)-1
    while i>1:
        if b[i-1]==0xCC and b[i-2]==0xCC and b[i]!=0xCC and (va-0x3000+i)%16==0: break
        i-=1
    print(a, hex(va-0x3000+i))
