import os, sys, struct, math
sys.path.insert(0, r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_survey")
import common
W = common.pmap(common.ED, "World")
alt = struct.unpack('<360000f', W['Data/Landscape/AltitudeMap.dat'])
def H(x,z):
    c=(x+1200)/4; r=(1200-z)/4
    c0=max(0,min(598,int(math.floor(c)))); r0=max(0,min(598,int(math.floor(r))))
    fc=c-c0; fr=r-r0
    h=lambda cc,rr: alt[rr*600+cc]
    return (h(c0,r0)*(1-fc)+h(c0+1,r0)*fc)*(1-fr)+(h(c0,r0+1)*(1-fc)+h(c0+1,r0+1)*fc)*fr
def u(b,o): return struct.unpack_from('<I',b,o)[0]
def f(b,o): return struct.unpack_from('<f',b,o)[0]
b=W['Data/Static/Bridges/Custom/Type_03_S200_04197_100.msh']
used=[i for i in range(16) if u(b,0x40+i*4)]
o=0xC0+len(used)*40; slots={}
for i in used:
    nv,nt=u(b,0x40+i*4),u(b,0x80+i*4); slots[i]=(o,nv,o+nv*32,nt); o+=nv*32+nt*6
pos=(1046.291,84.854,783.959); look=(1042.569,67.268,685.588)
v=[look[k]-pos[k] for k in range(3)]; L=math.sqrt(sum(a*a for a in v)); fw=[a/L for a in v]
s=math.hypot(fw[0],fw[2]); r=[fw[2]/s,0,-fw[0]/s]
up=[fw[1]*r[2]-fw[2]*r[1], fw[2]*r[0]-fw[0]*r[2], fw[0]*r[1]-fw[1]*r[0]]
def world(p): return [pos[k]+r[k]*p[0]+up[k]*p[1]+fw[k]*p[2] for k in range(3)]
for sl in (0,12):
    at,nv,ix,nt=slots[sl]
    P=[(f(b,at+j*32),f(b,at+j*32+4),f(b,at+j*32+8)) for j in range(nv)]
    low=[p for p in P if p[1]<-1]
    zs=sorted(set(round(p[2]) for p in low))
    print('slot',sl,'verts below local y-1:',len(low),'at local z (rounded):',zs[:80])
    high=[p for p in P if p[1]>5]
    print('  verts above local y 5:',len(high),'z:',sorted(set(round(p[2]) for p in high))[:80])
    # world: lowest clearance of any vertex vs terrain
    worst=[]
    for p in P:
        w=world(p); g=H(w[0],w[2]); worst.append((w[1]-g,p,w))
    worst.sort()
    print('  lowest vertex-above-ground:',[(round(a,2),tuple(round(x,1) for x in p),tuple(round(x,1) for x in w)) for a,p,w in worst[:8]])
    under=[x for x in worst if x[0]<0]
    print('  vertices under ground:',len(under))
    # vertices below ground in middle (not near ends)
    mid=[x for x in under if 20<x[1][2]<400]
    print('  under ground away from ends:',len(mid),[(round(a,2),tuple(round(x,1) for x in p)) for a,p,w in mid[:10]])
# piers: list distinct local z with y < -10 and their world foot vs ground
at,nv,ix,nt=slots[12]
P=[(f(b,at+j*32),f(b,at+j*32+4),f(b,at+j*32+8)) for j in range(nv)]
for zz in sorted(set(round(p[2]) for p in P if p[1]<-10)):
    pts=[p for p in P if round(p[2])==zz and p[1]<-10]
    p=min(pts,key=lambda q:q[1]); w=world(p)
    print('  pier-ish foot local z',zz,'local y',round(p[1],1),'world',[round(x,1) for x in w],'ground',round(H(w[0],w[2]),1))
