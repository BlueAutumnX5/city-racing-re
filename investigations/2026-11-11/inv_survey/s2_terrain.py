"""terrain diff: Editor AltitudeMap (World.pak latest index) vs Edits\\AltitudeMap-factory.dat and vs the factory pak"""
import math
from array import array
from common import *

ed = pmap(ED, "World")["Data/Landscape/AltitudeMap.dat"]
st = pmap(ST, "World")["Data/Landscape/AltitudeMap.dat"]
fac = open(os.path.join(os.path.dirname(ED), "Edits", "AltitudeMap-factory.dat"), "rb").read()
print("Edits factory == factory pak AltitudeMap:", fac == st, sha(fac), sha(st))
A = array("f"); A.frombytes(st)
B = array("f"); B.frombytes(ed)
S = 600
pos = lambda i: ((i % S) * 4.0 - 1200.0, 1200.0 - (i // S) * 4.0)
ch = [i for i in range(S * S) if abs(A[i] - B[i]) > 1e-5]
print("changed samples:", len(ch))
print(f"map max before {max(A):.3f} at {pos(max(range(S*S), key=lambda i: A[i]))}, after {max(B):.3f} at {pos(max(range(S*S), key=lambda i: B[i]))}")
print(f"map min before {min(A):.3f}, after {min(B):.3f}")

def steepest(H, cells):
    best = (0, None, None)
    for i in cells:
        r, c = divmod(i, S)
        for dr, dc in ((0, 1), (1, 0), (0, -1), (-1, 0)):
            rr, cc = r + dr, c + dc
            if 0 <= rr < S and 0 <= cc < S:
                d = abs(H[i] - H[rr * S + cc])
                if d > best[0]:
                    best = (d, i, rr * S + cc)
    return best

# clusters, 8-connected, allowing gaps of 1 sample (dilate)
chs = set(ch)
seen = set(); clusters = []
for i in ch:
    if i in seen:
        continue
    q = [i]; seen.add(i); comp = []
    while q:
        j = q.pop(); comp.append(j)
        r, c = divmod(j, S)
        for dr in range(-2, 3):
            for dc in range(-2, 3):
                k = (r + dr) * S + (c + dc)
                if 0 <= r + dr < S and 0 <= c + dc < S and k in chs and k not in seen:
                    seen.add(k); q.append(k)
    clusters.append(comp)
clusters.sort(key=len, reverse=True)
print("clusters:", len(clusters))
for n, comp in enumerate(clusters):
    xs = [pos(i)[0] for i in comp]; zs = [pos(i)[1] for i in comp]
    d = [B[i] - A[i] for i in comp]
    up = sum(1 for v in d if v > 0); dn = len(d) - up
    # weighted centre of raised part
    cxm = sum(xs) / len(xs); czm = sum(zs) / len(zs)
    rad = max(math.hypot(x - cxm, z - czm) for x, z in zip(xs, zs))
    # ring: cells within cluster bbox +3 samples
    r0 = min(i // S for i in comp) - 3; r1 = max(i // S for i in comp) + 3
    c0 = min(i % S for i in comp) - 3; c1 = max(i % S for i in comp) + 3
    box = [r * S + c for r in range(max(r0, 0), min(r1, S - 1) + 1) for c in range(max(c0, 0), min(c1, S - 1) + 1)]
    sa = steepest(A, box); sb = steepest(B, box)
    print(f"#{n}: {len(comp)} samples ({up} up, {dn} down), x {min(xs):.0f}..{max(xs):.0f} z {min(zs):.0f}..{max(zs):.0f}, centroid ({cxm:.1f},{czm:.1f}) r_max {rad:.1f}")
    print(f"    delta {min(d):+.2f}..{max(d):+.2f}; before {min(A[i] for i in comp):.2f}..{max(A[i] for i in comp):.2f}; after {min(B[i] for i in comp):.2f}..{max(B[i] for i in comp):.2f}")
    print(f"    steepest 4 m step in box: before {sa[0]:.2f} m, after {sb[0]:.2f} m at {pos(sb[1])}->{pos(sb[2])} ({B[sb[1]]:.2f} vs {B[sb[2]]:.2f})")
    # height histogram of after values
    hv = sorted(round(B[i], 1) for i in comp)
    from collections import Counter
    print("    most common after heights:", Counter(hv).most_common(6))

# dump for later scripts
with open(os.path.join(OUT, "terrain_clusters.txt"), "w") as f:
    for n, comp in enumerate(clusters):
        f.write(f"{n} " + " ".join(map(str, comp)) + "\n")
