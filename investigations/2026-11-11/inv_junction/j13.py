from render import *
WS=world("ST"); WE=world("ED")
se=tex('tex_Sectoring.dds.png')
def cover(cx_,cz_,half,layer,sel,px=0.1,want="alpha"):
    """raster: for triangles chosen by sel(part, tri_vertex_indices, nfactory) -> coverage maps"""
    n=int(2*half/px)
    xs=cx_-half+(np.arange(n)+.5)*px; zs=cz_+half-(np.arange(n)+.5)*px
    X,Z=np.meshgrid(xs,zs); out=np.zeros((n,n),np.float32); U=np.full((n,n),9.0,np.float32)
    for part in parts_near(cx_,cz_,half):
        if part not in WE[layer]: continue
        V,Tr=WE[layer][part]; nf=len(WS[layer][part][0]) if part in WS[layer] else 0
        P=np.array([v[0] for v in V],np.float32); Al=np.array([(v[2]>>24)/255 for v in V],np.float32); U0=np.array([v[3] for v in V],np.float32)
        for t in Tr:
            if not sel(t,nf): continue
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
            u=l0*U0[a,0]+l1*U0[b,0]+l2*U0[c,0]; v=l0*U0[a,1]+l1*U0[b,1]+l2*U0[c,1]
            al=l0*Al[a]+l1*Al[b]+l2*Al[c]
            if layer=="sect": al=al*samp(se,u,v)[...,3]
            sub=out[r0:r1,c0:c1]; out[r0:r1,c0:c1]=np.where(ins,1-(1-sub)*(1-al),sub)
            su=U[r0:r1,c0:c1]; U[r0:r1,c0:c1]=np.where(ins,np.minimum(su,np.abs(u)),su)
    return out,U
placed=lambda t,nf: min(t)>=nf
shipped=lambda t,nf: max(t)<nf
spots={"ps_182":(182,-180),"ps_826":(826,-501),"ps_636":(636,-322),"ps_-66_605":(-66,605),"ps_-68_553":(-68,553),"ps_-846":(-846,-968),"ps_772":(772,943),"ps_226":(226,-107),"ps_969":(969,356),"pp_T_910":(910,830.7)}
for nm,(x,z) in spots.items():
    h=16
    rp,ru=cover(x,z,h,"roads",placed); rs,rsu=cover(x,z,h,"roads",shipped)
    pp,_=cover(x,z,h,"sect",placed); ps,_=cover(x,z,h,"sect",shipped)
    a=0.01
    on_ship=(rsu<=0.7)   # inside shipped road shoulders
    in_mouth=(ru<=0.7)&(rsu<=1.0)   # inside placed road shoulders and on shipped road
    print(f"{nm:12s} placed paint ON shipped road (|u_s|<=.7): {((pp>0.3)&on_ship).sum()*a:5.1f} m2 | shipped paint inside the placed road's mouth: {((ps>0.3)&(ru<=0.7)).sum()*a:5.1f} m2 | both paints overlapping: {((ps>0.3)&(pp>0.3)).sum()*a:4.1f} m2 | placed road area on shipped road {((rp>0.05)&on_ship).sum()*a:6.1f} m2")
    if nm=="pp_T_910":
        pass
    img=np.zeros((rp.shape[0],rp.shape[1],3),np.float32)
    img[...,1]=rs*0.5; img[...,2]=rp*0.5; img[...,0]=np.maximum(pp,0)
    img[...,1]=np.maximum(img[...,1],ps)
    Image.fromarray((np.clip(img,0,1)*255).astype(np.uint8)).resize((480,480)).save(f"paint_{nm}.png")
