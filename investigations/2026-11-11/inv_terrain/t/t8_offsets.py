"""Shipped offsets over the land (factory data): Roads vertices, RoadsSectoring vertices, SideWalks vertices (top / kerb low by alpha),
and route cells kind 3 / kind 4 (y at +8) against the bilinear land the game's 0x42b9c0 gives."""
import os, sys, struct
import numpy as np
sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "inv_survey"))
from common import *
import mesh as M

W = pmap(ST, "World")
H = np.frombuffer(W["Data/Landscape/AltitudeMap.dat"], "<f4").reshape(600, 600).astype(np.float64)


def land(x, z):
    fx, fz = min(max((x + 1200) / 4, 0), 598.999), min(max((1200 - z) / 4, 0), 598.999)
    c, r = int(fx), int(fz)
    u, v = fx - c, fz - r
    y00, y01, y10, y11 = H[r, c], H[r, c + 1], H[r + 1, c], H[r + 1, c + 1]
    if u + v <= 1:
        return y00 + (y01 - y00) * u + (y10 - y00) * v
    return y11 + (y10 - y11) * (1 - u) + (y01 - y11) * (1 - v)


def bil(x, z):
    fx, fz = min(max((x + 1200) / 4, 0), 598.999), min(max((1200 - z) / 4, 0), 598.999)
    c, r = int(fx), int(fz)
    u, v = fx - c, fz - r
    a = H[r, c] * (1 - u) + H[r, c + 1] * u
    b = H[r + 1, c] * (1 - u) + H[r + 1, c + 1] * u
    return a * (1 - v) + b * v


q = lambda a: np.percentile(a, [1, 10, 50, 90, 99]).round(3).tolist()
res = {}
for layer in ("Roads.msh", "RoadsSectoring.msh", "SideWalks.msh"):
    d, dlow = [], []
    for n in W:
        if not n.endswith("/" + layer):
            continue
        V, T = M.parse(W[n])
        for p, nrm, col, uv0, uv1 in V:
            off = p[1] - land(p[0], p[2])
            if layer == "SideWalks.msh" and abs(nrm[1]) < 0.5:
                dlow.append(off)
            else:
                d.append(off)
    print(layer, "vertices", len(d), "offset over land p1/10/50/90/99", q(d))
    if dlow:
        print("   kerb-face vertices (normal.y < .5)", len(dlow), q(dlow))
GR = W["Data/Landscape/GlobalRoute.dat"]
for kind in (3, 4):
    offs = []
    for i in range(360000):
        o = i * 48
        if GR[o] != kind:
            continue
        x, y, z = struct.unpack_from("<3f", GR, o + 4)
        offs.append(y - bil(x, z))
    print("route kind", kind, "cells", len(offs), "y - land p1/10/50/90/99", q(offs))
