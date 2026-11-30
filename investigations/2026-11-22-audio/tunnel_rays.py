"""tunnel_rays.py <scene.txt> - from the listener: 26 directions (up, down, 8 around x 3 elevations) -> the distance
to the first REAL triangle (meshdump scene), and how many triangles lie within 30 m. Is the listener enclosed?"""
import math
import sys

import numpy as np

L, meshes, cur, tris = None, {}, None, []
for line in open(sys.argv[1]):
    k, *f = line.split()
    if k == "L":
        L = np.array(list(map(float, f)))
    elif k == "M":
        cur = int(f[0]); meshes[cur] = ([], [])
    elif k == "v":
        meshes[cur][0].append(list(map(float, f)))
    elif k == "t":
        meshes[cur][1].append(list(map(int, f)))
    elif k == "I":
        v = list(map(float, f[1:]))
        rot, org = np.array(v[:9]).reshape(3, 3), np.array(v[9:12])
        vs = np.array(meshes[int(f[0])][0]) @ rot.T + org
        for a, b, c in meshes[int(f[0])][1]:
            tris.append((vs[a], vs[b], vs[c]))
T = np.array(tris)
near = T[np.min(np.linalg.norm(T - L, axis=2), axis=1) < 30]
print(f"listener {L.round(1)}: {len(T):,} triangles, {len(near)} with a corner within 30 m")
v0, e1, e2 = near[:, 0], near[:, 1] - near[:, 0], near[:, 2] - near[:, 0]


def cast(d):
    p = np.cross(d, e2); det = np.einsum("ij,ij->i", e1, p)
    ok = np.abs(det) > 1e-9; inv = np.where(ok, 1 / np.where(ok, det, 1), 0)
    s = L - v0; u = np.einsum("ij,ij->i", s, p) * inv
    q = np.cross(s, e1); w = (q @ d) * inv; t = np.einsum("ij,ij->i", e2, q) * inv
    hit = ok & (u >= 0) & (u <= 1) & (w >= 0) & (u + w <= 1) & (t > 1e-3)
    return t[hit].min() if hit.any() else None


rows = [("up", (0, 1, 0)), ("down", (0, -1, 0))]
for el in (-30, 0, 30):
    for az in range(0, 360, 45):
        a, e = math.radians(az), math.radians(el)
        rows.append((f"az {az:3d} el {el:+d}", (math.cos(e) * math.cos(a), math.sin(e), math.cos(e) * math.sin(a))))
hits = 0
for name, d in rows:
    t = cast(np.array(d, dtype=float))
    hits += t is not None and t < 30
    print(f"  {name:14s} -> " + (f"{t:6.1f} m" if t is not None and t < 30 else "open (nothing within 30 m)"))
print(f"{hits}/{len(rows)} directions closed within 30 m")
