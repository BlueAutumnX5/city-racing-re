"""Bug 1 numbers on the player's world (Editor copy, read only).
A. How much land tool 8 refuses today: terrain_guard = samples under ANY Roads/RoadsSectoring/SideWalks triangle (samples_under port),
   plus route kind 2 cells (indexed by the SAMPLE index, as terraintool.rs:58 does), weight 0 on them and on the next 4 m, 1 at 12 m.
B. Simulated fix on the bumpiest placed roads: Smooth brush (terrain.rs dab Smooth, no guard) held along the road, then the road
   re-seated three ways: (1) delta rule y += land change, (2) build rule y = max5 + 0.2 (road() lift_y) then seat, (3) (2) + nothing.
   Crown second difference per 4 m row before / after.
C. Shipped vertices / route cells a 16 m brush would move under shipped roads (how many shipped meshes become editor-saved)."""
import os, sys, struct, collections, math
import numpy as np
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "inv_survey"))
from common import *
import mesh as M

W = pmap(ED, "World")
H0 = np.frombuffer(W["Data/Landscape/AltitudeMap.dat"], "<f4").reshape(600, 600).astype(np.float32).copy()
GR = W["Data/Landscape/GlobalRoute.dat"]
KIND = np.frombuffer(GR, np.uint8)[0::48][:360000]
LAYERS = ("Roads.msh", "RoadsSectoring.msh", "SideWalks.msh")
meshes = {}
for n in W:
    for L in LAYERS:
        if n.endswith("/" + L):
            meshes[n] = M.parse(W[n])


def samples_under(V, T):
    out = set()
    for t in T:
        a, b, c = V[t[0]][0], V[t[1]][0], V[t[2]][0]
        x0, x1 = min(a[0], b[0], c[0]), max(a[0], b[0], c[0])
        z0, z1 = min(a[2], b[2], c[2]), max(a[2], b[2], c[2])
        c0, c1 = max(int(math.floor((x0 + 1200) / 4)), 0), min(int(math.ceil((x1 + 1200) / 4)), 599)
        r0, r1 = max(int(math.floor((1200 - z1) / 4)), 0), min(int(math.ceil((1200 - z0) / 4)), 599)
        ax, az, bx, bz = b[0] - a[0], b[2] - a[2], c[0] - a[0], c[2] - a[2]
        det = ax * bz - bx * az
        if abs(det) < 1e-6:
            continue
        for r in range(r0, r1 + 1):
            for col in range(c0, c1 + 1):
                x, z = col * 4 - 1200, 1200 - r * 4
                px, pz = x - a[0], z - a[2]
                s, u = (px * bz - bx * pz) / det, (ax * pz - px * az) / det
                if s >= -1e-4 and u >= -1e-4 and s + u <= 1.0001:
                    out.add(r * 600 + col)
    return out


prot_mesh = set()
per_layer = collections.Counter()
placed_samples = set()
for n, (V, T) in meshes.items():
    s = samples_under(V, T)
    prot_mesh |= s
    per_layer[n.rsplit("/", 1)[1]] += len(s)
    if n.endswith("/Roads.msh"):
        PT = [t for t in T if all(M.placed_look(V[k][4]) for k in t)]
        placed_samples |= samples_under(V, PT)
prot = np.zeros(360000, bool)
prot[list(prot_mesh)] = True
prot_k2 = (KIND == 2)
prot_all = prot | prot_k2
# distance field (8-neighbour chamfer like Guard::new) over the whole map
big = 1e6
d = np.where(prot_all.reshape(600, 600), 0.0, big).astype(np.float64)
s_, g_ = 4.0, 4.0 * math.sqrt(2)
for r in range(600):
    row = d[r]
    if r > 0:
        up = d[r - 1]
        row = np.minimum(row, up + s_)
        row[1:] = np.minimum(row[1:], up[:-1] + g_)
        row[:-1] = np.minimum(row[:-1], up[1:] + g_)
    for c in range(1, 600):
        row[c] = min(row[c], row[c - 1] + s_)
    d[r] = row
for r in range(599, -1, -1):
    row = d[r]
    if r < 599:
        dn = d[r + 1]
        row = np.minimum(row, dn + s_)
        row[:-1] = np.minimum(row[:-1], dn[1:] + g_)
        row[1:] = np.minimum(row[1:], dn[:-1] + g_)
    for c in range(598, -1, -1):
        row[c] = min(row[c], row[c + 1] + s_)
    d[r] = row
w = np.where(d <= 0, 0.0, np.clip((d - 4.0) / 8.0, 0, 1))
print("A. GUARD TODAY (Editor copy world)")
print("  samples under a mesh triangle:", len(prot_mesh), " by layer (with overlaps):", dict(per_layer))
print("  route kind-2 cells used as samples:", int(prot_k2.sum()), " of them not under a mesh:", int((prot_k2 & ~prot).sum()))
print("  weight 0 (tool 8 cannot move at all):", int((w == 0).sum()), " partial 0<w<1:", int(((w > 0) & (w < 1)).sum()), " of 360000")
pl = np.array(sorted(placed_samples))
print("  samples under the player's PLACED roads:", len(pl), " weight 0 there:", int((w.ravel()[pl] == 0).sum()))
# a 12 m band round placed roads: how much of it is locked
band = np.zeros(360000, bool)
for i in pl:
    r, c = divmod(int(i), 600)
    band[max(r - 3, 0) * 600:(min(r + 3, 599) + 1) * 600] |= False
    for rr in range(max(r - 3, 0), min(r + 3, 599) + 1):
        band[rr * 600 + max(c - 3, 0): rr * 600 + min(c + 3, 599) + 1] = True
print("  samples within 12 m of a placed road:", int(band.sum()), " locked (w=0):", int((w.ravel()[band] == 0).sum()), " partial:", int(((w.ravel()[band] > 0) & (w.ravel()[band] < 1)).sum()))


def bil(H, x, z):
    fx, fz = min(max((x + 1200) / 4, 0), 598.999), min(max((1200 - z) / 4, 0), 598.999)
    c, r = int(fx), int(fz)
    u, v = fx - c, fz - r
    a = H[r, c] * (1 - u) + H[r, c + 1] * u
    b = H[r + 1, c] * (1 - u) + H[r + 1, c + 1] * u
    return a * (1 - v) + b * v


def land(H, x, z):
    fx, fz = min(max((x + 1200) / 4, 0), 598.999), min(max((1200 - z) / 4, 0), 598.999)
    c, r = int(fx), int(fz)
    u, v = fx - c, fz - r
    y00, y01, y10, y11 = H[r, c], H[r, c + 1], H[r + 1, c], H[r + 1, c + 1]
    if u + v <= 1:
        return y00 + (y01 - y00) * u + (y10 - y00) * v
    return y11 + (y10 - y11) * (1 - u) + (y01 - y11) * (1 - v)


def max5(H, x, z):
    return max(bil(H, x + dx, z + dz) for dx, dz in ((0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)))


def smooth_stroke(H, pts, radius=16.0, strength=0.5, secs=3.0, dt=1 / 60):
    H = H.copy()
    rate = min(strength * dt * 4, 1.0)
    nd = int(secs / dt)
    for k in range(nd):
        x, z = pts[int(k / nd * len(pts)) % len(pts)]
        c0, c1 = int((x - radius + 1200) // 4), int((x + radius + 1200) // 4) + 1
        r0, r1 = int((1200 - z - radius) // 4), int((1200 - z + radius) // 4) + 1
        new = {}
        for r in range(max(r0, 1), min(r1, 598) + 1):
            for c in range(max(c0, 1), min(c1, 598) + 1):
                px, pz = c * 4 - 1200, 1200 - r * 4
                t = math.hypot(px - x, pz - z) / radius
                if t >= 1:
                    continue
                wt = (1 - t * t) ** 2
                avg = (H[r - 1, c - 1] + H[r - 1, c] + H[r - 1, c + 1] + H[r, c - 1] + H[r, c + 1] + H[r + 1, c - 1] + H[r + 1, c] + H[r + 1, c + 1]) / 8
                new[(r, c)] = H[r, c] + (avg - H[r, c]) * min(rate * 2 * wt, 1)
        for (r, c), v in new.items():
            H[r, c] = v
    return H


def crown_chains(V):
    first = next((i for i, v in enumerate(V) if M.placed_look(v[4])), None)
    segs = []
    if first is None:
        return []
    for b in range(first, len(V) - 9, 10):
        a, c = V[b + 2], V[b + 7]
        if M.placed_look(a[4]) and abs(a[3][0]) < 1e-6 and abs(c[3][0]) < 1e-6:
            segs.append((a[0], c[0]))
    by_start = {tuple(np.round(s[0], 3)): i for i, s in enumerate(segs)}
    used, chains = set(), []
    for i in range(len(segs)):
        if i in used:
            continue
        ch, j = [i], i
        used.add(i)
        while True:
            nx = by_start.get(tuple(np.round(segs[j][1], 3)))
            if nx is None or nx in used:
                break
            ch.append(nx)
            used.add(nx)
            j = nx
        pts = [segs[ch[0]][0]] + [segs[k][1] for k in ch]
        if len(pts) >= 5:
            chains.append(pts)
    return chains


d2 = lambda a: np.abs(a[:-2] - 2 * a[1:-1] + a[2:])
print("\nB. SMOOTH UNDER A PLACED ROAD, THEN THE ROAD FOLLOWS (crown 2nd difference per 4 m row, metres)")
print("  part  rows | road now med/max | land now | after smoothing: land+.2 | delta rule | build rule (max5+.2)")
for part in ("15_01", "16_02", "18_07", "16_01", "02_18"):
    n = "Data/Landscape/%s/Roads.msh" % part
    V, T = meshes[n]
    for pts in crown_chains(V)[:2]:
        xz = [(p[0], p[2]) for p in pts]
        # brush along the road and back, 3 passes
        H1 = smooth_stroke(H0, xz + xz[::-1], radius=16, strength=0.5, secs=6.0)
        y = np.array([p[1] for p in pts])
        l0 = np.array([land(H0, x, z) for x, z in xz])
        l1 = np.array([land(H1, x, z) for x, z in xz])
        delta = y + (l1 - l0)
        build = np.array([max5(H1, x, z) + 0.2 for x, z in xz])
        f = lambda a: "%.3f/%.3f" % (np.median(d2(a)), d2(a).max())
        print("  %s %4d | %s | %s | %s | %s | %s   (land moved up to %.2f m)" % (part, len(pts), f(y), f(l0 + .2), f(l1 + .2), f(delta), f(build), np.abs(l1 - l0).max()))

print("\nC. A 16 m smooth brush on SHIPPED roads (what would turn shipped meshes into editor-saved ones)")
G = M  # placeholder
# pick shipped asphalt spot from notes: x 178, z -402 (straight shipped asphalt), and a shipped junction (182,-180)
for (x, z) in ((178.0, -402.0), (182.0, -180.0), (-66.0, 605.0)):
    H1 = smooth_stroke(H0, [(x, z)], radius=16, strength=0.5, secs=3.0)
    moved = np.argwhere(np.abs(H1 - H0) > 1e-4)
    ms = set(int(r) * 600 + int(c) for r, c in moved)
    xs = [c * 4 - 1200 for r, c in moved]
    zs = [1200 - r * 4 for r, c in moved]
    # vertices of all layers in parts round it whose land changed
    cnt = collections.Counter()
    parts = set()
    for n, (V, T) in meshes.items():
        pxz = n.split("/")[2]
        xx, zz = int(pxz[:2]), int(pxz[3:])
        if abs((-1200 + 120 * xx + 60) - x) > 200 or abs((1200 - 120 * zz - 60) - z) > 200:
            continue
        k = 0
        for p, *_ in V:
            if abs(land(H1, p[0], p[2]) - land(H0, p[0], p[2])) > 1e-4:
                k += 1
        if k:
            cnt[n.rsplit("/", 1)[1]] += k
            parts.add(n)
    cells = [i for i in range(360000) if KIND[i] in (2, 3, 4)]
    near = 0
    for i in ms:
        r, c = divmod(i, 600)
        for rr in (r - 1, r, r + 1):
            for cc in (c - 1, c, c + 1):
                if 0 <= rr < 600 and 0 <= cc < 600 and KIND[rr * 600 + cc] in (3, 4):
                    near += 1
    print("  at (%g,%g): %d samples moved (max %.2f m); mesh vertices that would follow: %s in %d mesh files; route kind 3/4 cells by the samples: ~%d"
          % (x, z, len(ms), np.abs(H1 - H0).max(), dict(cnt), len(parts), near))
