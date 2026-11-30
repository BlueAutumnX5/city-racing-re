from render import *
from PIL import ImageDraw
def comps(Tr, nv):
    par=list(range(nv))
    def f(a):
        while par[a]!=a: par[a]=par[par[a]]; a=par[a]
        return a
    for a,b,c in Tr:
        par[f(a)]=f(b); par[f(b)]=f(c)
    return [f(i) for i in range(nv)]
PAL=[(255,0,0),(0,200,255),(255,255,0),(0,255,0),(255,0,255),(255,128,0),(128,128,255),(255,255,255)]
def wire(W, cx_, cz_, half, src, out, layers=("roads",), px=0.1):
    im=Image.open(os.path.join(HERE,src)).convert('RGB'); d=ImageDraw.Draw(im)
    n=int(2*half/px)
    tp=lambda p:((p[0]-(cx_-half))/px, ((cz_+half)-p[2])/px)
    info=[]
    for layer in layers:
        for part in parts_near(cx_,cz_,half):
            if part not in W[layer]: continue
            V,Tr=W[layer][part]; cp=comps(Tr,len(V)); cmap={}
            for t in Tr:
                ps=[V[k][0] for k in t]
                if max(p[0] for p in ps)<cx_-half or min(p[0] for p in ps)>cx_+half or max(p[2] for p in ps)<cz_-half or min(p[2] for p in ps)>cz_+half: continue
                key=(layer,part,cp[t[0]]); cmap.setdefault(key,len(info)+len(cmap)); 
                col=PAL[cmap[key]%len(PAL)] if layer=="roads" else (255,255,255)
                pts=[tp(p) for p in ps]
                d.line(pts+[pts[0]],fill=col,width=1)
            info+=list(cmap)
    im.save(os.path.join(HERE,out)); return info
