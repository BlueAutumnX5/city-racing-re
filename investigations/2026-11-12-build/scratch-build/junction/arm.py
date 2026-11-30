import sys, math
sys.path.insert(0, r"C:\Users\USER\AppData\Local\Temp\claude\edb940833d5774f6\8212d435-5434-47d3-9691-446265fb6b51\scratchpad\inv_junction")
from jlib import *
W = world("ST")
V, T = W["roads"]["11_12"]
cx, cz = 178.1, -326.2
pts = []
for i, (p, n, col, uv0, uv1) in enumerate(V):
    if abs(uv0[0]) < 1e-3:
        d = math.hypot(p[0] - cx, p[2] - cz)
        if 15 < d < 60:
            pts.append((d, p[0], p[2], col >> 24, uv1))
pts.sort()
for q in pts[:60]:
    print("%.1f  (%.2f, %.2f) a=%d uv1=(%.3f,%.3f)" % (q[0], q[1], q[2], q[3], q[4][0], q[4][1]))
# part bounds
xs = [p[0] for p, *_ in V]; zs = [p[2] for p, *_ in V]
print("part x", min(xs), max(xs), "z", min(zs), max(zs), "verts", len(V))
