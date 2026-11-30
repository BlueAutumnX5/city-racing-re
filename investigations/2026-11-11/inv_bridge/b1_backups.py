import struct, sys, os
N=600; REC=48; BASE=0x01967A20
ED=r"D:\Projects Overflow\City Racing Editor\Edits"
def load_gr(path):
    b=open(path,'rb').read()
    return b[:N*N*REC]
def rec(g,i): return g[i*REC:(i+1)*REC]
def info(g,i):
    r=rec(g,i); k=r[0]; x,y,z=struct.unpack_from('<3f',r,4)
    deg=r[0x20]; links=[(struct.unpack_from('<I',r,0x10+4*s)[0]-BASE)//REC for s in range(min(deg,4))]
    return k,x,y,z,deg,links,r[0x21],r[0x22]
def cr(i): return (i%N, i//N)
srcs=[(f'backup-{n}', os.path.join(ED,f'routes-backup-{n}.bin')) for n in (5,4,3,2,1)]
# current editor GR from pak via survey common? use applied bin
srcs.append(('applied', r"D:\Projects Overflow\City Racing Work\World edits\routes-applied.bin"))
for name,p in srcs:
    if not os.path.exists(p): print(name,'missing',p); continue
    g=load_gr(p)
    print('=====',name,os.path.getmtime(p))
    # kind map cols 554..566 rows 98..215, 3=deck/ground decided by y
    bad=[]
    for row in range(98,216):
        line=''
        for col in range(553,567):
            i=row*N+col; k,x,y,z,deg,links,w,l=info(g,i)
            if k==3: ch='D' if y>25 else 'g'
            elif k==4: ch='p'
            elif k==2: ch='.'
            else: ch=' '
            line+=ch
            if k==3:
                for j in links:
                    if 0<=j<N*N:
                        kj,xj,yj,zj,*_=info(g,j)
                        d=((xj-x)**2+(zj-z)**2)**.5
                        if abs(yj-y)>3 or d>6: bad.append((cr(i),round(y,2),cr(j),round(yj,2),round(d,1)))
        print(f'{row:3d} {line}')
    seen=set()
    for b in bad:
        key=tuple(sorted([b[0],b[2]]))
        if key in seen: continue
        seen.add(key); print('  odd link',b)
