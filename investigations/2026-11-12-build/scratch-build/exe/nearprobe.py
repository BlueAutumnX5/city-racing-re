"""the 3 'road' queries where 0x42d850 kinds 1..4 rings 0x14 differs on the FACTORY map: what each exe answers, and why"""
import random
import struct
import sys

sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
import linkpathcheck as L

route, way, alt = L.world(L.FACTORY_DATA)
A, B = L.Game(L.SETS["factory"], route, way), L.Game(L.SETS["link"], route, way)
H = struct.unpack("<360000f", alt)
kmin, kmax, rings, n, seed = 1, 4, 0x14, 3000, 4000 + 1 * 10 + 4 + 0x14
kinds = A.mem[::L.REC]
rnd = random.Random(seed)
cells = [i for i in range(L.SIDE * L.SIDE) if kmin <= kinds[i] <= kmax]
for k in range(n):
    if k % 2 == 0:
        i = rnd.choice(cells)
        x, y, z = struct.unpack_from("<3f", A.mem, i * L.REC + 4)
        q = (x + rnd.uniform(-12, 12), y + rnd.uniform(-0.5, 2.5), z + rnd.uniform(-12, 12))
        cls = "road"
    else:
        x, z = rnd.uniform(-1196, 1196), rnd.uniform(-1196, 1196)
        c, r = min(599, int((x + 1200) / 4)), min(599, int((1200 - z) / 4))
        q = (x, H[r * L.SIDE + c] + rnd.uniform(0, 2), z)
        cls = "land"
    ref = q if k % 3 else (q[0] + rnd.uniform(-30, 30), q[1], q[2] + rnd.uniform(-30, 30))
    ra, rb = A.nearest(q, ref, kmin, kmax, rings), B.nearest(q, ref, kmin, kmax, rings)
    if ra != rb:
        src = (i % L.SIDE, i // L.SIDE) if cls == "road" else None
        fa = struct.unpack("<3f", ra[1]) if ra[0] else None
        fb = struct.unpack("<3f", rb[1]) if rb[0] else None
        qc, qr = min(599, int((q[0] + 1200) / 4)), min(599, int((1200 - q[2]) / 4))
        print(f"{cls}: src cell {src} kind {kinds[i] if src else '-'} y {y:.2f}; query {tuple(round(v, 2) for v in q)} "
              f"in cell ({qc},{qr}) kind {kinds[qr * L.SIDE + qc]} y {A.y(qc, qr):.2f} land {H[qr * L.SIDE + qc]:.2f}\n"
              f"      factory -> {ra[0]} {fa and tuple(round(v, 2) for v in fa)} (dy {fa and abs(fa[1] - q[1]):.2f})\n"
              f"      linkpath -> {rb[0]} {fb and tuple(round(v, 2) for v in fb)}"
              + (f" (dy {abs(fb[1] - q[1]):.2f}, horizontal {((fb[0]-q[0])**2+(fb[2]-q[2])**2)**.5:.1f} m vs factory "
                 f"{((fa[0]-q[0])**2+(fa[2]-q[2])**2)**.5:.1f} m)" if fb and fa else ""))
