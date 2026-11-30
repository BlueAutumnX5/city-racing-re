from wire import *
W=world("ST")
def arms(cx_,cz_,R=30):
    print("== junction",cx_,cz_)
    for part in parts_near(cx_,cz_,R):
        if part not in W['roads']: continue
        V,Tr=W['roads'][part]; cp=comps(Tr,len(V))
        groups={}
        for i,v in enumerate(V):
            p=v[0]
            if abs(p[0]-cx_)<R and abs(p[2]-cz_)<R: groups.setdefault(cp[i],[]).append(i)
        for g,ix in groups.items():
            # nearest vertices to centre
            ix.sort(key=lambda i:(V[i][0][0]-cx_)**2+(V[i][0][2]-cz_)**2)
            near=ix[:12]
            print(' arm',part,g,'nverts',len(ix))
            for i in near:
                p,n,col,uv0,uv1=V[i]
                print('   d=%.1f u=%.1f v=%.2f a=%d mask=(%.3f,%.3f) y=%.2f'%(((p[0]-cx_)**2+(p[2]-cz_)**2)**.5,uv0[0],uv0[1],col>>24,uv1[0],uv1[1],p[1]))
    # sectoring nearest vertices
    best=[]
    for part in parts_near(cx_,cz_,R):
        if part not in W['sect']: continue
        V,Tr=W['sect'][part]
        for p,n,col,uv0,uv1 in V:
            d=((p[0]-cx_)**2+(p[2]-cz_)**2)**.5
            if d<R: best.append((round(d,1),round(uv0[0],2),col>>24))
    best.sort(); print(' sect nearest',best[:16])
arms(178.1,-326.2)
arms(212.1,940.1)
