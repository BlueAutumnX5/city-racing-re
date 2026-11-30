"""Decode every factory MeshShape.dat: btQuantizedBvh in-place blob (layout read from game.exe 0x524ef0 / 0x42e440),
then try to REBUILD the blob from the verts + indices with a port of Bullet 2.7x btOptimizedBvh::build (float32 maths),
and compare byte for byte (ignoring the header fields the game overwrites: vptr, array headers)."""
import os, sys, struct
import numpy as np
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "inv_survey"))
from common import *

F = np.float32
HDR = 0xA8


def parse(b):
    size = struct.unpack_from("<I", b, 0)[0]
    blob = b[4:4 + size]
    p = 4 + size
    nv, ni = struct.unpack_from("<II", b, p)
    verts = np.frombuffer(b, "<f4", nv * 4, p + 8).reshape(nv, 4)
    idx = np.frombuffer(b, "<u4", ni, p + 8 + nv * 16)
    assert p + 8 + nv * 16 + ni * 4 == len(b)
    h = {}
    h["cur"] = struct.unpack_from("<i", blob, 0x54)[0]
    h["quant"] = blob[0x58]
    h["min"] = np.frombuffer(blob, "<f4", 4, 0x5C)
    h["max"] = np.frombuffer(blob, "<f4", 4, 0x6C)
    h["q"] = np.frombuffer(blob, "<f4", 4, 0x7C)
    h["trav"] = struct.unpack_from("<i", blob, 0x8C)[0]
    h["nsub"] = struct.unpack_from("<i", blob, 0xA4)[0]
    h["qn_size"] = struct.unpack_from("<i", blob, 0x44)[0]
    nodes = [struct.unpack_from("<6Hi", blob, HDR + k * 16) for k in range(h["cur"])]
    so = HDR + h["cur"] * 16
    subs = [struct.unpack_from("<6Hii3i", blob, so + k * 32) for k in range(h["nsub"])]
    tail = blob[so + h["nsub"] * 32:]
    return blob, verts, idx, h, nodes, subs, tail


class Bvh:
    def __init__(s, verts, idx):
        s.v = verts[:, :3].astype(F)
        s.idx = idx
        lo = s.v.min(0)
        hi = s.v.max(0)
        s.setq(lo, hi)
        s.leaves = []
        nt = len(idx) // 3
        for t in range(nt):
            a, b_, c = (s.v[idx[3 * t + k]] for k in range(3))
            mn = np.minimum(np.minimum(a, b_), c).astype(F)
            mx = np.maximum(np.maximum(a, b_), c).astype(F)
            for k in range(3):
                if F(mx[k] - mn[k]) < F(0.002):
                    mx[k] = F(mx[k] + F(0.001))
                    mn[k] = F(mn[k] - F(0.001))
            qmin = s.qz(mn, False, True)
            qmax = s.qz(mx, True, True)
            s.leaves.append([qmin, qmax, t])
        s.nodes = [None] * (2 * nt)
        s.cur = 0
        s.subs = []
        s.build(0, nt)
        n0 = s.nodes[0]
        if not s.subs:
            s.subs.append((n0[0], n0[1], 0, 1 if n0[2] >= 0 else -n0[2]))

    def setq(s, lo, hi, margin=F(1.0)):
        s.mn = (lo - margin).astype(F)
        s.mx = (hi + margin).astype(F)
        size = (s.mx - s.mn).astype(F)
        s.q = (F(65533.0) / size).astype(F)

    def qz(s, p, ismax, clamp=False):
        p = np.asarray(p, F)
        if clamp:
            p = np.minimum(np.maximum(p, s.mn), s.mx)
        v = ((p - s.mn) * s.q).astype(F)
        if ismax:
            return tuple(int((int(F(x + F(1.0))) & 0xFFFF) | 1) for x in v)
        return tuple(int(int(x) & 0xFFFE) for x in v)

    def unq(s, qv):
        return (np.array(qv, F) / s.q + s.mn).astype(F)

    def build(s, a, e):
        n = e - a
        ci = s.cur
        if n == 1:
            L = s.leaves[a]
            s.nodes[s.cur] = (L[0], L[1], L[2])
            s.cur += 1
            return
        axis = s.axis(a, e)
        split = s.split(a, e, axis)
        me = s.cur
        qmin = list(s.qz(s.mx, False))
        qmax = list(s.qz(s.mn, True))
        for i in range(a, e):
            lmn = s.qz(s.unq(s.leaves[i][0]), False)
            lmx = s.qz(s.unq(s.leaves[i][1]), True)
            for k in range(3):
                qmin[k] = min(qmin[k], lmn[k])
                qmax[k] = max(qmax[k], lmx[k])
        s.nodes[me] = [tuple(qmin), tuple(qmax), 0]
        s.cur += 1
        left = s.cur
        s.build(a, split)
        right = s.cur
        s.build(split, e)
        esc = s.cur - ci
        if esc * 16 > 2048:
            for ch in (left, right):
                nd = s.nodes[ch]
                size = 1 if nd[2] >= 0 else -nd[2]
                if size * 16 <= 2048:
                    s.subs.append((nd[0], nd[1], ch, size))
        s.nodes[me][2] = -esc
        s.nodes[me] = tuple(s.nodes[me])

    def centre(s, i):
        return (F(0.5) * (s.unq(s.leaves[i][1]) + s.unq(s.leaves[i][0]))).astype(F)

    def axis(s, a, e):
        n = e - a
        means = np.zeros(3, F)
        for i in range(a, e):
            means = (means + s.centre(i)).astype(F)
        means = (means * F(1.0 / n)).astype(F)
        var = np.zeros(3, F)
        for i in range(a, e):
            d = (s.centre(i) - means).astype(F)
            var = (var + d * d).astype(F)
        var = (var * F(1.0 / (n - 1))).astype(F)
        # btVector3::maxAxis: x<y ? (y<z ? 2 : 1) : (x<z ? 2 : 0)
        x, y, z = var
        return (2 if y < z else 1) if x < y else (2 if x < z else 0)

    def split(s, a, e, axis):
        n = e - a
        means = np.zeros(3, F)
        for i in range(a, e):
            means = (means + s.centre(i)).astype(F)
        means = (means * F(1.0 / n)).astype(F)
        sv = means[axis]
        si = a
        for i in range(a, e):
            if s.centre(i)[axis] > sv:
                s.leaves[i], s.leaves[si] = s.leaves[si], s.leaves[i]
                si += 1
        rb = n // 3
        if si <= a + rb or si >= e - 1 - rb:
            si = a + (n >> 1)
        return si


W = pmap(ST, "World")
names = sorted(n for n in W if n.lower().endswith("meshshape.dat"))
stats = dict(files=0, exact_nodes=0, exact_hdr=0, exact_subs=0, tris=0)
bad = []
for n in names:
    blob, verts, idx, h, nodes, subs, tail = parse(W[n])
    stats["files"] += 1
    nt = len(idx) // 3
    stats["tris"] += nt
    leaves = sorted(x[6] for x in nodes if x[6] >= 0)
    assert leaves == list(range(nt)), n
    assert h["cur"] == 2 * nt - 1 and h["quant"] == 1 and h["qn_size"] == h["cur"]
    assert len(tail) == 32
    B = Bvh(verts, idx)
    ok_h = np.array_equal(B.mn, h["min"][:3]) and np.array_equal(B.mx, h["max"][:3]) and np.array_equal(B.q, h["q"][:3])
    mine = [(*nd[0], *nd[1], nd[2]) for nd in B.nodes[:B.cur]]
    ok_n = mine == [tuple(x) for x in nodes]
    ok_s = [(*a, *b_, c, d) for a, b_, c, d in B.subs] == [x[:8] for x in subs]
    stats["exact_hdr"] += ok_h
    stats["exact_nodes"] += ok_n
    stats["exact_subs"] += ok_s
    if not (ok_h and ok_n and ok_s):
        diff = sum(1 for a, b_ in zip(mine, nodes) if a != tuple(b_))
        bad.append((n, ok_h, ok_n, ok_s, diff, len(nodes), h["min"][:3].tolist(), B.mn.tolist()))
print(stats)
for x in bad[:12]:
    print(x)
