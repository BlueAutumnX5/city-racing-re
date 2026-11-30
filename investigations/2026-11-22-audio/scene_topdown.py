"""scene_topdown.py <scene.txt> <out.png> - top-down render of a meshdump scene (sanity check of the transforms):
every world triangle filled, shaded by height; the listener (red) and the player's car (blue); the 200 m ring.
Also overlays the game's own GlobalRoute road cells? no - kept simple: buildings should line up along streets."""
import sys

import numpy as np
from PIL import Image, ImageDraw

path, out = sys.argv[1], sys.argv[2]
L = S = None
meshes, cur, inst = {}, None, []
for line in open(path):
    k, *f = line.split()
    if k == "L":
        L = tuple(map(float, f))
    elif k == "S":
        S = tuple(map(float, f))
    elif k == "M":
        cur = int(f[0])
        meshes[cur] = ([], [])
    elif k == "v":
        meshes[cur][0].append(tuple(map(float, f)))
    elif k == "t":
        meshes[cur][1].append(tuple(map(int, f)))
    elif k == "I":
        v = list(map(float, f[1:]))
        inst.append((int(f[0]), np.array(v[:9]).reshape(3, 3), np.array(v[9:12])))
R, PX = 220.0, 900
sc = PX / (2 * R)
img = Image.new("RGB", (PX, PX), (24, 24, 28))
d = ImageDraw.Draw(img)
to_px = lambda x, z: ((x - L[0]) * sc + PX / 2, (L[2] - z) * sc + PX / 2)
tris = 0
ys = []
for mid, rot, org in inst:
    vs, ts = meshes[mid]
    w = np.array(vs) @ rot.T + org
    for a, b, c in ts:
        y = (w[a][1] + w[b][1] + w[c][1]) / 3
        ys.append(y)
ylo, yhi = (min(ys), max(ys)) if ys else (0, 1)
for mid, rot, org in inst:
    vs, ts = meshes[mid]
    w = np.array(vs) @ rot.T + org
    for a, b, c in ts:
        y = (w[a][1] + w[b][1] + w[c][1]) / 3
        g = int(70 + 170 * (y - ylo) / max(1e-3, yhi - ylo))
        d.polygon([to_px(w[i][0], w[i][2]) for i in (a, b, c)], fill=(g, g, int(g * 0.9)), outline=(110, 110, 120))
        tris += 1
cx, cy = to_px(L[0], L[2])
d.ellipse([cx - 200 * sc, cy - 200 * sc, cx + 200 * sc, cy + 200 * sc], outline=(70, 70, 90))
d.ellipse([cx - 6, cy - 6, cx + 6, cy + 6], fill=(230, 60, 60))
sx, sy = to_px(S[0], S[2])
d.ellipse([sx - 4, sy - 4, sx + 4, sy + 4], fill=(70, 130, 240))
img.save(out)
print(f"{len(inst)} instances, {tris:,} triangles drawn, heights {ylo:.1f}..{yhi:.1f} m -> {out}")
