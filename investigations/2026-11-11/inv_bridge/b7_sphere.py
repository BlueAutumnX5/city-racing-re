import os, sys, struct, math
sys.path.insert(0, r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_survey")
import common
sys.path.insert(0, r'D:\Projects Overflow\City Racing Work'); import racemod
exe=open(racemod.BACKUP,'rb').read(); secs=racemod.sections(exe)
def rdx(va,n):
    for b,v,r,rs in secs:
        if b<=va<b+v: return exe[r+va-b:r+va-b+n]
print('0x568ec4 =',struct.unpack('<f',rdx(0x568ec4,4))[0])
W = common.pmap(common.ED, "World")
G = W['Data/Landscape/GlobalRoute.dat']
red=[(i%600,i//600,struct.unpack_from('<3f',G,i*48+4)) for i in range(360000) if G[i*48]==3]
def frame(pos,look):
    v=[look[k]-pos[k] for k in range(3)]; L=math.sqrt(sum(a*a for a in v)); fw=[a/L for a in v]
    s=math.hypot(fw[0],fw[2]); r=[fw[2]/s,0,-fw[0]/s]
    up=[fw[1]*r[2]-fw[2]*r[1], fw[2]*r[0]-fw[0]*r[2], fw[0]*r[1]-fw[1]*r[0]]
    return lambda p:[pos[k]+r[k]*p[0]+up[k]*p[1]+fw[k]*p[2] for k in range(3)]
def sphere(mesh):
    b=W[mesh]; bo=0xC0  # first used slot = slot 0
    return struct.unpack_from('<4f',b,bo+24)
bridges={'LONG':('Data/Static/Bridges/Custom/Type_03_S200_04197_100.msh',(1046.291,84.854,783.959),(1042.569,67.268,685.588)),
         'MID T04':('Data/Static/Bridges/Custom/Type_04_S090_00652_100.msh',(985.787,86.361,820.473),(886.743,90.507,833.629)),
         'SOUTH T05':('Data/Static/Bridges/Custom/Type_05_S120_01238_100.msh',(-846.592,12.614,-1065.96),(-852.581,10.147,-1165.75))}
for k,(m,pos,look) in bridges.items():
    cx,cy,cz,r=sphere(m); c=frame(pos,look)((cx,cy,cz))
    n10=sum(1 for col,row,p in red if math.dist(p,c)<r+10)
    n50=sum(1 for col,row,p in red if math.dist(p,c)<r+50)
    print(k,'sphere centre',[round(x,1) for x in c],'r',round(r,1),'red boxes with no spawns (r+10):',n10,' lookahead-2 zone (r+50):',n50)
# shipped bridge radii
for n in sorted(W):
    if n.startswith('Data/Static/Bridges/Type') and n.endswith('.msh'):
        print('  shipped',n,'r',round(sphere(n)[3],1))
