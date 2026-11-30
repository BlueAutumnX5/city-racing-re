import os, sys, struct
sys.path.insert(0, r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8629baed-11bf-4652-b87b-a57d671eefc0\scratchpad\inv_survey")
import common
W = common.pmap(common.ED, "World")
O = common.pmap(common.ED, "Objects")
def u(b,o): return struct.unpack_from('<I',b,o)[0]
def f(b,o): return struct.unpack_from('<f',b,o)[0]
def layout(b):
    used=[i for i in range(16) if u(b,0x40+i*4)]
    o=0xC0+len(used)*40; slots=[]
    for k,i in enumerate(used):
        nv,nt=u(b,0x40+i*4),u(b,0x80+i*4)
        slots.append((i,o,nv,o+nv*32,nt,0xC0+k*40)); o+=nv*32+nt*6
    return slots,o
def show(name):
    b=W[name]; slots,table=layout(b)
    print('==',name,len(b),'bytes')
    for i,at,nv,ix,nt,bo in slots:
        ys=[f(b,at+j*32+4) for j in range(nv)]; zs=[f(b,at+j*32+8) for j in range(nv)]; xs=[f(b,at+j*32) for j in range(nv)]
        mx=max(struct.unpack_from('<H',b,ix+k*2)[0] for k in range(nt*3)) if nt else -1
        bnd=struct.unpack_from('<10f',b,bo)
        print(f' slot {i:2d} nv {nv:5d} nt {nt:5d} maxidx {mx} x {min(xs):.1f}..{max(xs):.1f} y {min(ys):.2f}..{max(ys):.2f} z {min(zs):.1f}..{max(zs):.1f} bounds lo {bnd[0]:.1f},{bnd[1]:.1f},{bnd[2]:.1f} hi {bnd[3]:.1f},{bnd[4]:.1f},{bnd[5]:.1f} c {bnd[6]:.1f},{bnd[7]:.1f},{bnd[8]:.1f} r {bnd[9]:.1f}')
    counts=[u(b,table+k*4) for k in range(16)]
    print(' marker counts',counts)
    o=table+64
    for k in range(16):
        for j in range(counts[k]):
            if k==8: print('  deck mark',struct.unpack_from('<3f',b,o))
            o+=12
for n in sorted(W):
    if n.startswith('Data/Static/Bridges/') and n.endswith('.msh') and ('Type-03' in n or 'Type_03_S200_04197_100' in n or 'Type-04' in n): show(n)
print(O.get('Data/Static/Bridges/Custom/Type_03_S200_04197_100.obj',b'')[:0])
t=bytes(c^0x80 for c in O['Data/Static/Bridges/Custom/Type_03_S200_04197_100.obj'])
print(t.decode('latin1'))
