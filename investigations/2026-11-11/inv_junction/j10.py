from render import *
W=world("ED")
def ends(cx_,cz_,R=40):
    out=[]
    for part in parts_near(cx_,cz_,R):
        if part not in W['roads']: continue
        V,Tr=W['roads'][part]
        # placed crown vertices with alpha 0 = end rows; find their row partners
        for i,(p,n,col,uv0,uv1) in enumerate(V):
            if placed_look(uv1) and abs(uv0[0])<1e-3 and (col>>24)==0 and abs(p[0]-cx_)<R and abs(p[2]-cz_)<R:
                out.append((part,i,round(p[0],1),round(p[2],1),round(uv0[1],2)))
    # dedupe by position
    seen={}
    for o in out: seen.setdefault((o[2],o[3]),o)
    for o in sorted(seen.values(),key=lambda o:(o[2],o[3])): print('  end crown',o)
for s in [(908,827),(-849,-1054),(691,1054),(736,1063)]:
    print(s); ends(*s)
