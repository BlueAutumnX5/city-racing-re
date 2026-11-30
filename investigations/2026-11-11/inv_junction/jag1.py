"""The jagged dirt road the player saw (live picture g3_twisting, camera over 257,-150): is the sawtooth in the saved mesh?"""
import os, sys
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from render import *
import numpy as np

W = world("ED")
out = r"D:\Projects Overflow\City Racing Work\investigations\2026-11-12-build\livetest"
render(W, 215.0, -125.0, half=45, px=0.1, out=os.path.join(out, "jag_offline.png"), mark_placed=True)
# the road vertices round there: alpha and u per row, to see the edge pattern
for part in parts_near(215.0, -125.0, 45):
    if part not in W["roads"]:
        continue
    V, Tr = W["roads"][part]
    near = [v for v in V if 180 <= v[0][0] <= 250 and -170 <= v[0][2] <= -90 and placed_look(v[4])]
    if not near:
        continue
    print(part, len(near), "placed vertices; first 15 (x, z, y, alpha, u0):")
    for v in near[:15]:
        print("   %.2f %.2f %.2f a=%d u=%.2f" % (v[0][0], v[0][2], v[0][1], v[2] >> 24, v[3][0]))
    # land height vs vertex height at the edge vertices (alpha 0) and the solid ones
    import collections
    alphas = collections.Counter(v[2] >> 24 for v in near)
    print("   alphas:", dict(alphas))
