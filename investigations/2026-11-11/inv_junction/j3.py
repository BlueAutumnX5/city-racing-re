from jlib import *
W=world("ST")
print({k:len(v) for k,v in W.items() if isinstance(v,dict)}, W.get('grname'), len(W['gr']))
gr=W['gr']
import collections
deg=collections.Counter(); j=[]
for i in range(360000):
    c=gr[i*48:i*48+48]
    if c[0]==3:
        deg[c[0x20]]+=1
        if c[0x20]>=3: j.append((i, c[0x20], struct.unpack_from('<3f',c,4)))
print(deg); print(len(j)); print(j[:5])
pickle.dump(j,open('junc_cells.pkl','wb'))
# uv0 stats of shipped roads
U=collections.Counter(); A=collections.Counter()
for part,(V,T) in W['roads'].items():
    for p,n,col,uv0,uv1 in V:
        U[round(uv0[0],2)]+=1; A[col>>24]+=1
print('road u', U.most_common(15)); print('road alpha', A.most_common(10))
U=collections.Counter(); A=collections.Counter()
for part,(V,T) in W['sect'].items():
    for p,n,col,uv0,uv1 in V:
        U[round(uv0[0],2)]+=1; A[col>>24]+=1
print('sect u', U.most_common(15)); print('sect alpha', A.most_common(10))
