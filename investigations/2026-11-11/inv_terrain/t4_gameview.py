"""What the game's deSerializeInPlace (0x524ef0, non-swap path 0x525199) sees: nodes at blob+0xB0 (lea ebp,[esi+0xb0] at 0x5251d4),
subtree headers right after. The file's writer put them at +0xA8 (t3: byte-exact rebuild). Read both views and simulate the
game's stackless traversal over a few query boxes, counting leaf callbacks with a bad part / triangle index."""
import os, sys, struct
exec(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "t3_bvh_old.py")).read().split("W = pmap")[0])

W = pmap(ST, "World")
names = sorted(n for n in W if n.lower().endswith("meshshape.dat"))
tot = dict(files=0, fake_leaves=0, bad_part=0, bad_tri=0, ok_leaf=0, sizecheck_fail=0)
for n in names:
    blob, verts, idx, h, nodes, subs, tail = parse(W[n])
    nt = len(idx) // 3
    cur = h["cur"]
    need = 0xD0 + cur * 16 + h["nsub"] * 32
    if need > len(blob) + 0x20:
        tot["sizecheck_fail"] += 1
    g = [struct.unpack_from("<6Hi", blob, 0xB0 + k * 16) for k in range(cur)]
    tot["files"] += 1
    for nd in g:
        e = nd[6]
        if e >= 0:
            tot["fake_leaves"] += 1
            part, tri = e >> 21, e & 0x1FFFFF
            if part != 0:
                tot["bad_part"] += 1
            elif tri >= nt:
                tot["bad_tri"] += 1
            else:
                tot["ok_leaf"] += 1
print(tot)
# simulate one query in one part: a car-sized box over the middle of the sidewalk mesh, both views
n = "Data/Landscape/11_10/MeshShape.dat" if "Data/Landscape/11_10/MeshShape.dat" in W else names[40]
blob, verts, idx, h, nodes, subs, tail = parse(W[n])
B = Bvh(verts, idx)
c = verts[len(verts) // 2, :3]
lo, hi = c - 3, c + 3
qlo, qhi = B.qz(lo, False, True), B.qz(hi, True, True)


def walk(nodes):
    cur, hits, it = 0, [], 0
    while cur < len(nodes) and it < 100000:
        it += 1
        nd = nodes[cur]
        ov = all(qlo[k] <= nd[3 + k] and qhi[k] >= nd[k] for k in range(3))
        leaf = nd[6] >= 0
        if leaf and ov:
            hits.append(nd[6])
        if ov or leaf:
            cur += 1
        else:
            cur += -nd[6]
    return hits, it


print(n, "query at", c)
print(" file view hits", walk(nodes))
g = [struct.unpack_from("<6Hi", blob, 0xB0 + k * 16) for k in range(h["cur"])]
print(" game view hits", walk(g))
