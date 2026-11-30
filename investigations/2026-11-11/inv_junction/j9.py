import render as R
from opac import *
from PIL import Image
def report(W,name,x,z,half=15):
    op,ex=opacity(W,x,z,half)
    a=0.01 # m2 per px
    print(f"{name:28s} ({x},{z}) inside-shoulders area {ex.sum()*a:6.1f} m2: opacity<0.5 {((op<0.5)&ex).sum()*a:5.1f} m2, <0.9 {((op<0.9)&ex).sum()*a:5.1f} m2, overlap>=2 layers n/a")
    img=np.dstack([op,op,op]); img[...,0]=np.where(ex&(op<0.9),1,img[...,0])
    Image.fromarray((img*255).astype(np.uint8)).save(f"op_{name}.png")
WS=world("ST"); WE=world("ED")
report(WS,"st_4way",178.1,-326.2); report(WS,"st_T",212.1,940.1); report(WS,"st_dirtX",-80.0,-477.6)
for nm,(x,z) in {"pp_cliffA":(908,827),"pp_loop1":(-849,-1054),"pp_loop2":(-848,-1033),"pp_spur":(691,1054),"pp_hilltop":(736,1063),
                 "ps_182":(182,-180),"ps_826":(826,-501),"ps_636":(636,-322),"ps_-66":(-66,605),"ps_-846":(-846,-968),"ps_772":(772,943)}.items():
    report(WE,nm,x,z)
