from jlib import *
import numpy as np
W=world("ST")
L=[];Wd=[]
for part,(V,T) in W['sect'].items():
    for t in T:
        P=[np.array(V[k][0]) for k in t]
        e=[np.linalg.norm((P[i]-P[(i+1)%3])[[0,2]]) for i in range(3)]
        L.append(max(e)); Wd.append(min(e))
L=np.array(L); Wd=np.array(Wd)
print('shipped paint tris',len(L),'longest edge p10/50/90/max %.2f %.2f %.2f %.2f'%(*np.percentile(L,[10,50,90]),L.max()))
print('shortest edge p50 %.2f'%np.median(Wd))
# road tris too
L=[]
for part,(V,T) in W['roads'].items():
    for t in T:
        P=[np.array(V[k][0]) for k in t]
        L.append(max(np.linalg.norm((P[i]-P[(i+1)%3])[[0,2]]) for i in range(3)))
L=np.array(L); print('shipped road tris',len(L),'longest edge p50/90 %.2f %.2f'%tuple(np.percentile(L,[50,90])))
# sample one paint strip near 4-way
V,T=W['sect']['11_12']
for t in T[:6]:
    print([ (round(V[k][0][0],2),round(V[k][0][2],2),round(V[k][3][0],2),round(V[k][3][1],2),V[k][2]>>24) for k in t])
# shipped sectoring uv1 vs uv0
same=sum(1 for part,(V,T) in W['sect'].items() for v in V if abs(v[3][0]-v[4][0])<1e-6 and abs(v[3][1]-v[4][1])<1e-6)
print('shipped sect verts with uv1==uv0', same, 'of', sum(len(V) for V,T in W['sect'].values()))
