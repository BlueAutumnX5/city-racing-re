import sys; sys.path.insert(0,'.')
from scan import *; from groups import comps
from spawnsim_lib import ring, pt
from collections import Counter
b=open(r'D:\Projects Overflow\City Racing Editor\Edits\routes-backup-4.bin','rb').read()
A=comps(b,False); ca=Counter(A.values()); big=ca.most_common(1)[0][0]
isl=[i for i in A if A[i]!=big]
for D in (140.0,280.0):
    ok=tot=0
    for p1 in isl:
        x,_,z=pt(b,p1); r2=ring(b,x,z,D); tot+=len(r2); ok+=sum(1 for j in r2 if A[j]==A[p1])
    print(f'backup-4 (11-08 22:55), D {D:g}: {len(isl)} tool-9 island cells, p2 candidates {tot}, same adjacency comp {ok} -> spawn route possible {ok/max(tot,1):.1%}')
