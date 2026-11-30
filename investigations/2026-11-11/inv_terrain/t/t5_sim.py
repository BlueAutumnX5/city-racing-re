import os, sys, struct
exec(open("t4_gameview.py").read().split("# simulate one query")[0].replace("print(tot)", ""))
import numpy as np
res = dict(queries=0, file_hits=0, game_calls=0, game_iters_max=0)
for n in names:
    blob, verts, idx, h, nodes, subs, tail = parse(W[n])
    B = Bvh(verts, idx)
    g = [struct.unpack_from("<6Hi", blob, 0xB0 + k * 16) for k in range(h["cur"])]
    for c in verts[::3, :3]:
        for half in (1.0, 2.5, 6.0):
            qlo, qhi = B.qz(c - half, False, True), B.qz(c + half, True, True)
            def walk(nodes):
                cur, hits, it = 0, 0, 0
                while cur < len(nodes) and it < 100000:
                    it += 1
                    nd = nodes[cur]
                    ov = all(qlo[k] <= nd[3 + k] and qhi[k] >= nd[k] for k in range(3))
                    leaf = nd[6] >= 0
                    if leaf and ov: hits += 1
                    cur += 1 if (ov or leaf) else -nd[6]
                return hits, it
            fh, _ = walk(nodes); gh, gi = walk(g)
            res["queries"] += 1; res["file_hits"] += fh > 0; res["game_calls"] += gh > 0
            res["game_iters_max"] = max(res["game_iters_max"], gi)
print(res)
