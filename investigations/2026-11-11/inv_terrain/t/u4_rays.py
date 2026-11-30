exec(open("u1_bvhgame.py").read().split("W = pmap")[0])
W = pmap(ST, "World")
names = sorted(n for n in W if n.lower().endswith("meshshape.dat"))
def rays(blob, V, nt, step=4):
    mu.mem_write(BUF, b"\0"*(len(blob)+0x40)); mu.mem_write(BUF, blob)
    bvh = call(0x524EF0, [BUF, len(blob)+0x20, 0])
    q = hit = bad = 0
    for c in V[::step, :3]:
        mu.mem_write(DATA+0x200, struct.pack("<4f", c[0]+0.05, c[1]+3, c[2]+0.05, 0) + struct.pack("<4f", c[0]+0.05, c[1]-3, c[2]+0.05, 0))
        hits.clear(); call(0x523E60, [DATA, DATA+0x200, DATA+0x210], ecx=bvh); q += 1; hit += bool(hits)
        bad += sum(1 for p, t in hits if not (p == 0 and 0 <= t < nt))
    return q, hit, bad
tot = [0]*6
for n in names:
    b = W[n]; size = struct.unpack_from("<I", b, 0)[0]; blob = b[4:4+size]; p = 4+size
    nv, ni = struct.unpack_from("<II", b, p); V = np.frombuffer(b, "<f4", nv*4, p+8).reshape(nv, 4); nt = ni//3
    a = rays(blob, V, nt); f = rays(blob[:0xA8] + b"\0"*8 + blob[0xA8:], V, nt)
    for k in range(3): tot[k] += a[k]; tot[3+k] += f[k]
print("vertical rays (6 m) through MeshShape vertices, game's reportRayOverlappingNodex 0x523e60")
print(" shipped blobs: rays", tot[0], "with callbacks", tot[1], "invalid", tot[2])
print(" nodes at +0xB0: rays", tot[3], "with callbacks", tot[4], "invalid", tot[5])
