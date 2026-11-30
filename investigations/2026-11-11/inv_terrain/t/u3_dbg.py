exec(open("u1_bvhgame.py").read().split("W = pmap")[0])
exec(open("t3_bvh_old.py").read().split("W = pmap")[0].split('OLD = True')[1])
W = pmap(ST, "World")
n = "Data/Landscape/05_14/MeshShape.dat"
b = W[n]; blob, verts, idx, h, nodes, subs, tail = parse(b); nt = len(idx)//3
fixed = blob[:0xA8] + b"\0"*8 + blob[0xA8:]
mu.mem_write(BUF, b"\0"*(len(fixed)+0x40)); mu.mem_write(BUF, fixed)
bvh = call(0x524EF0, [BUF, len(fixed)+0x20, 0])
mn, q = h["min"][:3].astype(np.float32), h["q"][:3].astype(np.float32)
for c in verts[:12, :3]:
    lo, hi = c-2.5, c+2.5
    mu.mem_write(DATA+0x200, struct.pack("<4f", *lo, 0)+struct.pack("<4f", *hi, 0)); hits.clear()
    call(0x523C10, [DATA, DATA+0x200, DATA+0x210], ecx=bvh)
    ql = [int(np.float32((max(lo[k],mn[k])-mn[k])*q[k])) & 0xfffe for k in range(3)]
    qh = [int(np.float32((hi[k]-mn[k])*q[k])) | 1 for k in range(3)]
    py = [nd[6] for nd in nodes if nd[6]>=0 and all(ql[k] <= nd[3+k] and qh[k] >= nd[k] for k in range(3))]
    print(np.round(c,2), "game", sorted(t for p,t in hits), "brute", sorted(py), "q", ql, qh)
print("hdr max", h["max"][:3], "min", mn)
