from render import *
def opacity(W, cx_, cz_, half=20, px=0.1, layer="roads"):
    n=int(2*half/px)
    xs=cx_-half+(np.arange(n)+.5)*px; zs=cz_+half-(np.arange(n)+.5)*px
    X,Z=np.meshgrid(xs,zs)
    T_=np.ones((n,n),np.float32)  # transmittance
    expect=np.zeros((n,n),bool)
    for part in parts_near(cx_,cz_,half):
        if part not in W[layer]: continue
        V,Tr=W[layer][part]
        P=np.array([v[0] for v in V],np.float32); Al=np.array([(v[2]>>24)/255 for v in V],np.float32)
        U0=np.array([v[3][0] for v in V],np.float32)
        for t in Tr:
            a,b,c=t; xa=P[[a,b,c],0]; za=P[[a,b,c],2]
            if xa.max()<cx_-half or xa.min()>cx_+half or za.max()<cz_-half or za.min()>cz_+half: continue
            c0=max(int((xa.min()-(cx_-half))/px),0); c1=min(int((xa.max()-(cx_-half))/px)+1,n)
            r0=max(int(((cz_+half)-za.max())/px),0); r1=min(int(((cz_+half)-za.min())/px)+1,n)
            if c0>=c1 or r0>=r1: continue
            x=X[r0:r1,c0:c1]; z=Z[r0:r1,c0:c1]
            d=(za[1]-za[2])*(xa[0]-xa[2])+(xa[2]-xa[1])*(za[0]-za[2])
            if abs(d)<1e-9: continue
            l0=((za[1]-za[2])*(x-xa[2])+(xa[2]-xa[1])*(z-za[2]))/d
            l1=((za[2]-za[0])*(x-xa[2])+(xa[0]-xa[2])*(z-za[2]))/d
            l2=1-l0-l1; ins=(l0>=0)&(l1>=0)&(l2>=0)
            al=l0*Al[a]+l1*Al[b]+l2*Al[c]
            T_[r0:r1,c0:c1]*=np.where(ins,1-al,1)
            # expected road: |u| <= 0.7 (between the shoulders)
            u=l0*U0[a]+l1*U0[b]+l2*U0[c]
            expect[r0:r1,c0:c1]|=ins&(np.abs(u)<=0.7)
    return 1-T_, expect
