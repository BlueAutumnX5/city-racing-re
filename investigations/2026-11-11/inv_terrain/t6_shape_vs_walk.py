"""MeshShape.dat vertices against SideWalks.msh / Roads.msh vertices of the same part, and against the land (factory)."""
import os, sys, struct
import numpy as np
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "inv_survey"))
from common import *
import mesh as M

W = pmap(ST, "World")
H = np.frombuffer(W["Data/Landscape/AltitudeMap.dat"], "<f4").reshape(600, 600)


def land(x, z):
    fx, fz = min(max((x + 1200) / 4, 0), 598.999), min(max((1200 - z) / 4, 0), 598.999)
    c, r = int(fx), int(fz)
    u, v = fx - c, fz - r
    y00, y01, y10, y11 = H[r, c], H[r, c + 1], H[r + 1, c], H[r + 1, c + 1]
    if u + v <= 1:
        return y00 + (y01 - y00) * u + (y10 - y00) * v
    return y11 + (y10 - y11) * (1 - u) + (y01 - y11) * (1 - v)


names = sorted(n for n in W if n.lower().endswith("meshshape.dat"))
d_walk, d_road, dy_land, dy_walk = [], [], [], []
parts_with_walk = 0
for n in names:
    b = W[n]
    size = struct.unpack_from("<I", b, 0)[0]
    p = 4 + size
    nv, ni = struct.unpack_from("<II", b, p)
    V = np.frombuffer(b, "<f4", nv * 4, p + 8).reshape(nv, 4)[:, :3]
    folder = n.rsplit("/", 1)[0]
    wk = folder + "/SideWalks.msh"
    rd = folder + "/Roads.msh"
    if wk in W:
        parts_with_walk += 1
        WV = np.array([v[0] for v in M.parse(W[wk])[0]])
        dd = np.sqrt(((V[:, None, [0, 2]] - WV[None, :, [0, 2]]) ** 2).sum(-1))
        k = dd.argmin(1)
        d_walk += dd.min(1).tolist()
        dy_walk += (V[:, 1] - WV[k, 1]).tolist()
    if rd in W:
        RV = np.array([v[0] for v in M.parse(W[rd])[0]])
        dd = np.sqrt(((V[:, None, [0, 2]] - RV[None, :, [0, 2]]) ** 2).sum(-1))
        d_road += dd.min(1).tolist()
    dy_land += [float(v[1] - land(v[0], v[2])) for v in V]
q = lambda a: np.percentile(a, [0, 10, 50, 90, 100]).round(3).tolist()
print("MeshShape parts", len(names), "with SideWalks.msh", parts_with_walk)
print("xz distance to nearest SideWalks vertex p0/10/50/90/100", q(d_walk))
print("y minus that sidewalk vertex", q(dy_walk))
print("xz distance to nearest Roads vertex", q(d_road))
print("y minus land", q(dy_land))
walkparts = sum(1 for n in W if n.endswith("SideWalks.msh"))
print("parts with SideWalks.msh", walkparts)
