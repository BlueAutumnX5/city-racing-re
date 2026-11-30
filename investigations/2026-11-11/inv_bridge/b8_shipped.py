"""Shipped bridges that cross over route lines: how the factory GlobalRoute handles two levels in one 2-D grid."""
import os, sys, struct, math
sys.path.insert(0, r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_survey")
from objs import *
import common
L, OM = lists(common.ST)
W = common.pmap(common.ST, "World")
G = W['Data/Landscape/GlobalRoute.dat']
N=600; BASE=0x01967A20
def rec(i):
    r=G[i*48:(i+1)*48]; k=r[0]; x,y,z=struct.unpack_from('<3f',r,4); deg=r[0x20]
    links=[(struct.unpack_from('<I',r,0x10+4*s)[0]-BASE)//48 for s in range(min(deg,4))]
    return k,(x,y,z),links,r[0x22]
decks={}
def deck_of(objname):
    if objname in decks: return decks[objname]
    t=crpak.xor80(OM[objname]).decode('latin-1')
    mesh=[l for l in t.splitlines() if l.startswith('Mesh File Name:')][0].split(':',1)[1].strip()
    d=deck(W[mesh]); decks[objname]=d; return d
out=[]
for part,objs in sorted(L.items()):
    for name,P,O in objs:
        if '/Bridges/' not in name: continue
        d=deck_of(name)
        v=[O[k]-P[k] for k in range(3)]; l=math.sqrt(sum(a*a for a in v)); fw=[a/l for a in v]
        s=math.hypot(fw[0],fw[2]); r=[fw[2]/s,0,-fw[0]/s]
        up=[fw[1]*r[2]-fw[2]*r[1], fw[2]*r[0]-fw[0]*r[2], fw[0]*r[1]-fw[1]*r[0]]
        # bbox cells
        ends=[[P[k]+fw[k]*d['z0'] for k in range(3)],[P[k]+fw[k]*d['z1'] for k in range(3)]]
        xs=[e[0] for e in ends]; zs=[e[2] for e in ends]
        c0=int((min(xs)-20+1200)//4); c1=int((max(xs)+20+1200)//4); r0=int((1200-max(zs)-20)//4); r1=int((1200-min(zs)+20)//4)
        on=[];under=[]
        for row in range(max(r0,0),min(r1,599)+1):
            for col in range(max(c0,0),min(c1,599)+1):
                i=row*N+col; k,p,links,lane=rec(i)
                if k!=3: continue
                q=[p[k2]-P[k2] for k2 in range(3)]
                lz=sum(fw[k2]*q[k2] for k2 in range(3)); lx=sum(r[k2]*q[k2] for k2 in range(3)); ly=sum(up[k2]*q[k2] for k2 in range(3))
                if d['z0']-1<lz<d['z1']+1 and abs(lx)<d['half']+1:
                    off=ly-deck_at(d,lz)
                    (on if abs(off)<4 else under).append((col,row,round(p[1],2),round(off,1),links))
        if under:
            out.append((name,part,P,O,d,on,under))
print('shipped bridges with route boxes far off the deck inside its footprint:',len(out))
for name,part,P,O,d,on,under in out:
    print('==',name,part,'pos',P,'span',round(d['z1']-d['z0'],1),'deck boxes',len(on),'boxes under/over',len(under))
    onset={(c,r):y for c,r,y,_,_ in on}; unset={(c,r):y for c,r,y,_,_ in under}
    for c,r,y,off,links in under:
        touch=[(cc,rr) for cc in range(c-1,c+2) for rr in range(r-1,r+2) if (cc,rr) in onset]
        lk=[(j%N,j//N) for j in links]
        print(f'   under ({c},{r}) y {y} off {off}  links {lk}  touching deck boxes {touch}')
    # cells of the deck line near the crossing: are there gaps?
    rows=sorted(onset)
    print('   deck boxes:',[(c,r,onset[(c,r)]) for c,r in rows][:80])
    for c,r,y,off,links in on:
        bad=[(j%N,j//N) for j in links if (j%N,j//N) in unset]
        if bad: print('   DECK BOX LINKED TO LOWER LEVEL',(c,r),bad)
