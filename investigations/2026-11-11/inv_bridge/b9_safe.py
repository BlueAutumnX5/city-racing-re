"""Which cells along the long bridge's plan line can hold a deck box without sharing or touching a box of the street below."""
import sys, struct, math
sys.path.insert(0, r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_survey")
import common
F = common.pmap(common.ST, "World")['Data/Landscape/GlobalRoute.dat']
E = common.pmap(common.ED, "World")['Data/Landscape/GlobalRoute.dat']
N=600
kind=lambda G,i: G[i*48]
a=(1030.67,371.11); b=(1046.29,783.96)  # bottom, top ends in plan
cells=[]
L=math.dist(a,b)
for k in range(int(L*4)+1):
    t=k/(L*4); x=a[0]+(b[0]-a[0])*t; z=a[1]+(b[1]-a[1])*t
    c=(int((x+1200)//4), int((1200-z)//4))
    if not cells or cells[-1]!=c: cells.append(c)
print('plan line cells',len(cells))
line=''
blocked=[]
for c,r in cells:
    i=r*N+c
    fk=kind(F,i)
    occ = fk in (3,4)
    touch = any(kind(F,(r+dr)*N+c+dc)==3 for dr in (-1,0,1) for dc in (-1,0,1))
    s = 'X' if fk==3 else ('p' if fk==4 else ('t' if touch else '.'))
    line+=s
    if s!='.': blocked.append((c,r,s))
print('top->bottom along rows (X = street box in the cell, p = pavement, t = touches a street box, . = free):')
# rows ascending = north to south; print with row numbers
for j in range(0,len(cells),40):
    print(f'{cells[j][1]:4d}-{cells[min(j+39,len(cells)-1)][1]:4d} {line[j:j+40]}')
# runs of blocked
runs=[];cur=None
for j,ch in enumerate(line):
    if ch!='.':
        if cur is None: cur=[j,j]
        else: cur[1]=j
    elif cur is not None: runs.append(cur); cur=None
if cur: runs.append(cur)
for s,e in runs:
    c0,r0=cells[s]; c1,r1=cells[e]
    # gap a chain must link over: from cell s-1 to e+1
    if s>0 and e+1<len(cells):
        p=cells[s-1]; q=cells[e+1]
        g=math.dist(((p[0]+.5)*4,(p[1]+.5)*4),((q[0]+.5)*4,(q[1]+.5)*4))
    else: g=None
    print(f'blocked run cells {e-s+1}: ({c0},{r0})..({c1},{r1})  link needed over it {g and round(g,1)} m  kinds {line[s:e+1]}')
# compare with player's current deck boxes
cur_deck=[(c,r) for r in range(95,215) for c in range(550,570) if kind(E,r*N+c)==3 and kind(F,r*N+c)!=3 and struct.unpack_from('<f',E,(r*N+c)*48+8)[0]>22]
print('player deck boxes now',len(cur_deck))
