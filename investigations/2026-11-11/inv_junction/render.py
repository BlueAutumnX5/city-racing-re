from jlib import *
import numpy as np
from PIL import Image
T={}
LANDSRC=ST
def tex(name):
    if name not in T:
        T[name]=np.asarray(Image.open(os.path.join(HERE,name)).convert('RGBA')).astype(np.float32)/255
    return T[name]
def land_tex():
    if 'land' not in T:
        m=pmap(LANDSRC,"Textures"); b=m["Data/Landscape/LandscapeTex.jpg"]
        T['land']=np.asarray(Image.open(io.BytesIO(b)).convert('RGB')).astype(np.float32)/255
    return T['land']
def samp(t, u, v):
    h,w=t.shape[:2]
    x=(np.floor(u*w).astype(np.int64))%w; y=(np.floor(v*h).astype(np.int64))%h
    return t[y,x]
def parts_near(cx_,cz_,r):
    out=[]
    for xx in range(20):
        for zz in range(20):
            x0=-1200+120*xx; z1=1200-120*zz
            if x0-r<=cx_<=x0+120+r and z1-120-r<=cz_<=z1+r: out.append(f"{xx:02d}_{zz:02d}")
    return out
RA="tex_RoadsAlpha.jpg.png"
def render(W, cx_, cz_, half=40, px=0.1, layers=("roads","sect","walk"), out="o.png", mark_placed=False, hilite=None):
    n=int(2*half/px)
    xs=cx_-half+(np.arange(n)+.5)*px; zs=cz_+half-(np.arange(n)+.5)*px
    X,Z=np.meshgrid(xs,zs)
    L=land_tex()
    img=samp(L, X/2400+.5, -Z/2400+.5)[...,:3].copy()
    r01=tex('tex_Roads01.jpg.png'); r02=tex('tex_Roads02.jpg.png'); ra=tex(RA); se=tex('tex_Sectoring.dds.png'); sw=tex('tex_SideWalks.jpg.png')
    parts=parts_near(cx_,cz_,half)
    for layer in layers:
        for part in parts:
            if part not in W[layer]: continue
            V,Tr=W[layer][part]
            P=np.array([v[0] for v in V],np.float32); U0=np.array([v[3] for v in V],np.float32); U1=np.array([v[4] for v in V],np.float32)
            Al=np.array([(v[2]>>24)/255 for v in V],np.float32)
            Pl=np.array([placed_look(v[4]) for v in V])
            for t in Tr:
                a,b,c=t
                xa=P[[a,b,c],0]; za=P[[a,b,c],2]
                if xa.max()<cx_-half or xa.min()>cx_+half or za.max()<cz_-half or za.min()>cz_+half: continue
                c0=max(int((xa.min()-(cx_-half))/px),0); c1=min(int((xa.max()-(cx_-half))/px)+1,n)
                r0=max(int(((cz_+half)-za.max())/px),0); r1=min(int(((cz_+half)-za.min())/px)+1,n)
                if c0>=c1 or r0>=r1: continue
                x=X[r0:r1,c0:c1]; z=Z[r0:r1,c0:c1]
                d=(za[1]-za[2])*(xa[0]-xa[2])+(xa[2]-xa[1])*(za[0]-za[2])
                if abs(d)<1e-9: continue
                l0=((za[1]-za[2])*(x-xa[2])+(xa[2]-xa[1])*(z-za[2]))/d
                l1=((za[2]-za[0])*(x-xa[2])+(xa[0]-xa[2])*(z-za[2]))/d
                l2=1-l0-l1
                ins=(l0>=0)&(l1>=0)&(l2>=0)
                if not ins.any(): continue
                lam=[l0,l1,l2]; idx=[a,b,c]
                u=sum(lam[k]*U0[idx[k],0] for k in range(3)); v=sum(lam[k]*U0[idx[k],1] for k in range(3))
                al=sum(lam[k]*Al[idx[k]] for k in range(3))
                if layer=="roads":
                    mu=sum(lam[k]*U1[idx[k],0] for k in range(3)); mv=sum(lam[k]*U1[idx[k],1] for k in range(3))
                    m=samp(ra,mu,mv)[...,0:1]
                    col=samp(r01,u,v)[...,:3]*(1-m)+samp(r02,u,v)[...,:3]*m
                    A=al
                elif layer=="sect":
                    s=samp(se,u,v); col=s[...,:3]; A=al*s[...,3]
                else:
                    s=samp(sw,u,v); col=s[...,:3]; A=al
                if hilite is not None and layer=="roads" and Pl[[a,b,c]].all():
                    col=col*0.6+np.array(hilite)*0.4
                A=np.where(ins,A,0)[...,None]
                img[r0:r1,c0:c1]=img[r0:r1,c0:c1]*(1-A)+col*A
    im=Image.fromarray((np.clip(img,0,1)*255).astype(np.uint8))
    im.save(os.path.join(HERE,out)); return im
