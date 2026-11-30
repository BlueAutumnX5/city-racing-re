from render import *
W=world("ED")
for part in ["17_02","17_03"]:
    V,Tr=W['roads'][part]
    first=None
    seq=[(i,v) for i,v in enumerate(V) if placed_look(v[4]) and abs(v[3][0])<1e-3]
    print(part,'placed crown verts',len(seq),'of',len(V))
    prev=None
    for i,(p,n,col,uv0,uv1) in seq:
        key=(round(p[0],1),round(p[2],1))
        if key==prev: continue
        print(f"  {i:4d} ({p[0]:7.1f},{p[2]:7.1f}) y={p[1]:6.2f} v={uv0[1]:5.2f} a={col>>24}")
        prev=key
