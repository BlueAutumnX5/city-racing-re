import struct
N=600; REC=48; BASE=0x01967A20
g=open(r"D:\Projects Overflow\City Racing Work\World edits\routes-applied.bin",'rb').read()[:N*N*REC]
def info(i):
    r=g[i*REC:(i+1)*REC]; k=r[0]; x,y,z=struct.unpack_from('<3f',r,4); deg=r[0x20]
    links=[(struct.unpack_from('<I',r,0x10+4*s)[0]-BASE)//REC for s in range(min(deg,4))]
    return k,x,y,z,deg,links,r[0x21],r[0x22]
# find all kind3 cells in box; classify deck (y>25) vs ground
deck=[];ground=[]
for row in range(95,215):
    for col in range(545,575):
        i=row*N+col; k,x,y,z,*_=info(i)
        if k==3: (deck if y>22 else ground).append((col,row,y))
print('deck boxes',len(deck),'ground boxes',len(ground))
gs={(c,r):y for c,r,y in ground}
for c,r,y in deck:
    near=[(cc,rr,round(gs[(cc,rr)],2)) for cc in range(c-1,c+2) for rr in range(r-1,r+2) if (cc,rr) in gs]
    if near: print('TOUCH deck',(c,r,round(y,2)),'ground',near)
mind=min(max(abs(c-cc),abs(r-rr)) for c,r,_ in deck for cc,rr,_ in ground)
print('min chebyshev deck-ground',mind)
for c,r,y in deck:
    d=min(max(abs(c-cc),abs(r-rr)) for cc,rr,_ in ground)
    if d<=3: print(' deck',(c,r,round(y,2)),'cheb to ground',d)
print('ground col/row/y:')
for c,r,y in sorted(ground,key=lambda t:(t[1],t[0])):
    if 120<=r<=170: print('  ',c,r,round(y,2))
