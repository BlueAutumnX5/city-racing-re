import os, sys, struct
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work")
sys.path.insert(0, r"D:\Projects Overflow\City Racing Work\investigations\2026-11-11\inv_survey")
import common as C
import numpy as np

for lab, d in (("factory", C.ST), ("RE", C.RE)):
    m = C.pmap(d, "World")
    names = [n for n in m if "GlobalRoute" in n or "WayPoints" in n]
    print(lab, names)
    b = m[[n for n in names if "GlobalRoute" in n][0]]
    print(len(b), 600 * 600 * 48)
    a = np.frombuffer(b, dtype=np.uint8).reshape(600, 600, 48)
    kind = a[:, :, 0]
    xyz = np.frombuffer(b, dtype=np.float32).reshape(600, 600, 12)[:, :, 1:4]
    for k in range(5):
        sel = kind == k
        ys = xyz[:, :, 1][sel]
        print(f"  kind {k}: {sel.sum()} cells, y min {ys.min() if ys.size else 0:.2f} max {ys.max() if ys.size else 0:.2f}  zero-y {(ys == 0).sum()}")
    # max dy between touching cells, by pair of kinds
    y = xyz[:, :, 1]
    res = {}
    for dr in (-1, 0, 1):
        for dc in (-1, 0, 1):
            if dr == 0 and dc == 0:
                continue
            r0, r1 = max(0, -dr), 600 - max(0, dr)
            c0, c1 = max(0, -dc), 600 - max(0, dc)
            ka = kind[r0:r1, c0:c1]
            kb = kind[r0 + dr:r1 + dr, c0 + dc:c1 + dc]
            dy = np.abs(y[r0:r1, c0:c1] - y[r0 + dr:r1 + dr, c0 + dc:c1 + dc])
            for i in range(5):
                for j in range(5):
                    s = (ka == i) & (kb == j)
                    if s.any():
                        m_ = float(dy[s].max())
                        n10 = int((dy[s] > 10).sum())
                        p = res.get((i, j), (0, 0))
                        res[(i, j)] = (max(p[0], m_), p[1] + n10)
    for k_, v in sorted(res.items()):
        print(f"  touching kinds {k_}: max dy {v[0]:.2f}, pairs > 10 m: {v[1]}")
