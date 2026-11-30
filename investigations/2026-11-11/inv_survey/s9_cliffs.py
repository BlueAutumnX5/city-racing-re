import math, json
from array import array
from collections import Counter
from common import *
from objs import deck_at, frame

ed = pmap(ED, "World")["Data/Landscape/AltitudeMap.dat"]
st = pmap(ST, "World")["Data/Landscape/AltitudeMap.dat"]
A = array("f"); A.frombytes(st)
B = array("f"); B.frombytes(ed)
S = 600
pos = lambda i: ((i % S) * 4.0 - 1200.0, 1200.0 - (i // S) * 4.0)
cl = {int(l.split()[0]): list(map(int, l.split()[1:])) for l in open(os.path.join(OUT, "terrain_clusters.txt"))}
for n in (0, 1, 8, 2, 3, 5):
    comp = cl[n]
    top = max(B[i] for i in comp)
    plat = [i for i in comp if B[i] >= top - 1.0]
    px = sum(pos(i)[0] for i in plat) / len(plat); pz = sum(pos(i)[1] for i in plat) / len(plat)
    req = math.sqrt(len(plat) * 16 / math.pi)
    rmax = max(math.hypot(pos(i)[0] - px, pos(i)[1] - pz) for i in plat)
    print(f"\ncluster #{n}: top {top:.2f}; plateau (within 1 m of top) {len(plat)} samples, centre ({px:.1f},{pz:.1f}), equal-area radius {req:.1f} m, farthest plateau sample {rmax:.1f} m")
    # all changed: equal-area radius of the raised footprint (delta > 1 m)
    big = [i for i in comp if B[i] - A[i] > 1.0]
    print(f"   samples raised > 1 m: {len(big)}, equal-area radius {math.sqrt(len(big)*16/math.pi):.1f} m; lowered > 1 m: {sum(1 for i in comp if A[i]-B[i] > 1)}")
    hist = Counter(round(B[i]) for i in plat)
    print("   plateau heights (rounded):", sorted(hist.items()))
    # radial profile in 8 directions
    for ang in range(0, 360, 45):
        prof = []
        for d in range(0, 140, 4):
            x = px + d * math.cos(math.radians(ang)); z = pz + d * math.sin(math.radians(ang))
            c = round((x + 1200) / 4); r = round((1200 - z) / 4)
            if 0 <= c < S and 0 <= r < S:
                prof.append(f"{B[r*S+c]:.0f}")
        print(f"   dir {ang:3d} deg (every 4 m from centre): {' '.join(prof)}")
    # steps
    steps = []
    cs = set(comp)
    for i in comp:
        r, c = divmod(i, S)
        for dr, dc in ((0, 1), (1, 0)):
            j = (r + dr) * S + c + dc
            steps.append((abs(B[i] - B[j]), i, j))
    steps.sort(reverse=True)
    big_steps = [s for s in steps if s[0] > 10]
    print(f"   4 m steps > 10 m: {len(big_steps)}; > 20 m: {sum(1 for s in steps if s[0] > 20)}; > 40 m: {sum(1 for s in steps if s[0] > 40)}; steepest {steps[0][0]:.2f} m = {math.degrees(math.atan(steps[0][0]/4)):.1f} deg at {pos(steps[0][1])}-{pos(steps[0][2])}")

# gap between the two cliffs along the Type_04 axis and ground around the long bridge top end
print("\nground profile x 900..1000 at z 825 (between the cliffs):", [(x, round(B[round((1200-825)/4)*S + round((x+1200)/4)], 1)) for x in range(896, 1004, 8)])
print("ground near the long bridge top end (1046.3,784): ", [((x, z), round(B[round((1200-z)/4)*S + round((x+1200)/4)], 2)) for x, z in [(1046, 800), (1046, 792), (1046, 784), (1046, 776), (1046, 768), (1046, 760), (1040, 784), (1052, 784), (1060, 784)]])

# where the ground pokes through each deck
bridges = json.load(open(os.path.join(OUT, "bridges.json")))
def height(h, x, z):
    fx = min(max((x + 1200) / 4, 0), 598.999); fz = min(max((1200 - z) / 4, 0), 598.999)
    c, r = int(fx), int(fz); u_, v = fx - c, fz - r
    a = h[r * S + c] * (1 - u_) + h[r * S + c + 1] * u_
    b = h[(r + 1) * S + c] * (1 - u_) + h[(r + 1) * S + c + 1] * u_
    return a * (1 - v) + b * v
for br in bridges:
    r, up, f = frame(br["P"], br["O"]); P = br["P"]
    bins = Counter(); worst = {}
    z = br["z0"]
    while z <= br["z1"]:
        for k in range(-int(br["half"]), int(br["half"]) + 1):
            ly = deck_at(br, z)
            w = [P[q] + r[q] * k + up[q] * ly + f[q] * z for q in range(3)]
            c_ = w[1] - height(B, w[0], w[2])
            if c_ < 0:
                b_ = int(z // 10) * 10
                bins[b_] += 1
                worst[b_] = min(worst.get(b_, 0), c_)
        z += 1
    print(f"\n{br['name'].split('/')[-1]}: ground above deck by along-bin (m): {[(b_, n, round(worst[b_], 2)) for b_, n in sorted(bins.items())]}")
    # steepest deck grade along the axis every 4 m
    ys = []
    z = br["z0"]
    while z <= br["z1"] + 1e-6:
        w = [P[q] + up[q] * deck_at(br, z) + f[q] * z for q in range(3)]
        ys.append((z, w[1])); z += 4
    gr = [((ys[k+1][1]-ys[k][1]) / 4, ys[k][0]) for k in range(len(ys)-1)]
    mx = max(gr, key=lambda g: abs(g[0]))
    print(f"   deck grade per 4 m: steepest {mx[0]*100:+.1f} % ({math.degrees(math.atan(abs(mx[0]))):.1f} deg) at along {mx[1]:.0f} m; flattest {min(abs(g[0]) for g in gr)*100:.1f} %; end-to-end {(ys[-1][1]-ys[0][1])/(ys[-1][0]-ys[0][0])*100:+.1f} %")
